//! What the phone shows, and what it refuses (docs/MOBILE_OWNER_DESIGN.md
//! §6): one parse of a sign request into a [`Review`] — the verdict, the
//! sections the screen renders, and the digest to sign, all from the same
//! object, so nothing is signed that was not shown. The native side renders
//! `sections` generically; every word comes from here.
//!
//! Facts come from the caller: which accounts this phone is enrolled for,
//! and which contracts the build knows (§6.7; `facts.rs` holds the embedded
//! table, and [`open_request_with_build_facts`] is what the phone and the
//! laptop's preview run). Nothing here touches the network.

use std::collections::BTreeMap;

use alloy_primitives::{Address, Bytes, FixedBytes, B256, U256};
use alloy_sol_types::{SolCall, SolValue};
use hw_signer::PublicKey;

use crate::abi::{IKernel, IX402Escrow};
use crate::fingerprint::fingerprint;
use crate::request::{commitment, RequestError, SignRequest};

/// The phone's clock gets this much tolerance on `expires` (§6.2).
pub const CLOCK_TOLERANCE_SECS: u64 = 300;
/// D8: the default cap on the maximum gas cost the account may be charged.
pub const DEFAULT_GAS_CAP_WEI: u128 = 5_000_000_000_000_000; // 0.005 ETH

const VALIDATION_TYPE_VALIDATOR: u8 = 0x01;
const VALIDATION_TYPE_PERMISSION: u8 = 0x02;
const SELECTOR_INCREMENT: [u8; 4] = [0xd0, 0x9d, 0xe0, 0x8a];
const SELECTOR_ERC20_TRANSFER: [u8; 4] = [0xa9, 0x05, 0x9c, 0xbb];
const SELECTOR_ERC20_APPROVE: [u8; 4] = [0x09, 0x5e, 0xa7, 0xb3];
const SELECTOR_ERC20_TRANSFER_FROM: [u8; 4] = [0x23, 0xb8, 0x72, 0xdd];
/// `increaseAllowance(address,uint256)`: names a spender as `approve` does, and the policy holds
/// it to the payee list as it holds `approve` (AK8-01).
const SELECTOR_ERC20_INCREASE_ALLOWANCE: [u8; 4] = [0x39, 0x50, 0x93, 0x51];
/// `permit(address,address,uint256,uint256,uint8,bytes32,bytes32)` of EIP-2612: a holder's signed
/// word that a spender may take its tokens, which anyone may send.
const SELECTOR_ERC20_PERMIT: [u8; 4] = [0xd5, 0x05, 0xac, 0xcf];
/// `deposit()` and `withdraw(uint256)` of wrapped ether (WETH9).
const SELECTOR_WETH_DEPOSIT: [u8; 4] = [0xd0, 0xe3, 0x0d, 0xb0];
const SELECTOR_WETH_WITHDRAW: [u8; 4] = [0x2e, 0x1a, 0x7d, 0x4d];

/// One account this phone holds a key for (§5.4), with the options chosen
/// at enrollment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnrolledAccount {
    pub chain_id: u64,
    pub entry_point: Address,
    pub account: Address,
    /// The validator this phone's key is installed on, once root was handed
    /// to it; removing that validator means this phone loses control.
    pub validator: Option<Address>,
    pub gas_cap_wei: u128,
    /// D4: unknown external calls are refused unless this is on.
    pub expert_mode: bool,
    /// Names the laptop gave at enrollment to addresses the build does not
    /// know (§4.3, §6.7). Labels only: shown as unverified, never a reason
    /// to accept, emphasise less or decode anything.
    pub pins: BTreeMap<Address, String>,
}

impl EnrolledAccount {
    pub fn new(chain_id: u64, entry_point: Address, account: Address) -> Self {
        Self {
            chain_id,
            entry_point,
            account,
            validator: None,
            gas_cap_wei: crate::facts::default_gas_cap_wei(chain_id),
            expert_mode: false,
            pins: BTreeMap::new(),
        }
    }
}

/// A token the build knows (§6.7): amounts are scaled only with these
/// decimals, and an x402 mandate must carry this signing domain.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Token {
    pub symbol: String,
    pub decimals: u8,
    /// The token's EIP-712 domain separator on its chain.
    pub domain: B256,
}

/// What the build knows (§6.7): names for the project's contracts, the
/// paymasters known to charge nothing, the recovery validators, the tokens.
/// `facts::for_chain` builds it from the embedded table; tests build their own.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    pub names: BTreeMap<Address, String>,
    /// Paymasters without a `postOp` (§6.4): the only ones accepted.
    pub sponsoring_paymasters: Vec<Address>,
    pub recovery_validators: Vec<Address>,
    /// The recovery validators among them whose key takes root only after a
    /// delay (#557): their install data is the key and that delay.
    pub timelocked_recovery_validators: Vec<Address>,
    /// `VoucherValidator`: answers for what a mandate's agent signs for
    /// payment channels (#673). It holds no key and passes no operation.
    pub voucher_validators: Vec<Address>,
    /// The project's root validators, current and superseded: a mandate may
    /// name none of them as a target, nor a recovery validator or a signer.
    pub validator_modules: Vec<Address>,
    /// The project's demo counter: `increment()` is recognised there only.
    pub demo_counter: Option<Address>,
    /// Policy modules whose init data this build can read, and signer
    /// modules likewise. Kept apart: an address is readable in its own slot
    /// only, never a signer where a policy belongs.
    pub policy_modules: Vec<Address>,
    /// The policy modules among them that enforce per-token payee lists.
    pub payee_policy_modules: Vec<Address>,
    pub signer_modules: Vec<Address>,
    pub tokens: BTreeMap<Address, Token>,
    /// The chain's EntryPoint, when the build knows it: a request or an
    /// enrollment naming another one is refused.
    pub entry_point: Option<Address>,
    /// The policy modules that hold a budget per period and venues (issue
    /// #80). An earlier instance refuses such a mandate at install.
    pub trading_policy_modules: Vec<Address>,
    /// `AgentPolicy` instances known to hold limits per id of an ERC-6909 contract.
    pub id_policy_modules: Vec<Address>,
    /// The tokens among `tokens` that wrap the chain's native currency
    /// (wrapped ether): `deposit()` and `withdraw(uint256)` are read there
    /// only (#213).
    pub wrapped_native: Vec<Address>,
    /// The venue decoders this build can read, by address.
    pub venues: BTreeMap<Address, Venue>,
    /// Circle's Gateway minters this build knows: a Gateway route must name one.
    pub gateway_minters: Vec<Address>,
    /// The chains a Gateway route may go to, by Circle's domain: a route to
    /// a domain this build cannot name is refused.
    pub gateway_domains: BTreeMap<u32, String>,
    /// The chain's gas token where it is not ether. `None`: ether.
    pub native: Option<Native>,
    /// The policy modules that take shape judges (#251): on their allow-lists
    /// a Safe transaction or a batch needs the judge for its selector.
    pub shape_policy_modules: Vec<Address>,
    /// The shape judges this build knows, by address.
    pub shape_judges: BTreeMap<Address, ShapeJudge>,
    /// The policy modules with a guardian per mandate (#251, decision 2):
    /// their `setGuardian` and `pause`, sent by the account, are read.
    pub guardian_policy_modules: Vec<Address>,
    /// The policy modules that take the native token's ERC-20 face (#251):
    /// on them a mandate may count that token's movements as native value.
    pub face_policy_modules: Vec<Address>,
    /// The policy modules that take the eighteen-word form and answer for an
    /// ended installation's counts (#287): a mandate installed on one may
    /// continue an installation on one. Each with the code hash it has on
    /// chain, which a mandate must pin for it (#304); `None` only on the
    /// local test chain of a development build, whose policy is the CLI's
    /// fixtures and whose hash this build does not hold.
    pub carry_policy_modules: BTreeMap<Address, Option<B256>>,
    /// The policy modules that take the twenty-one-word form, totals over a
    /// mandate's life beside its budgets per period (#470). An earlier
    /// instance refuses the form at install.
    pub total_policy_modules: Vec<Address>,
    /// The policy modules that carry a guardian and the pauses themselves
    /// (#846): a mandate installed on one, continuing an installation on
    /// one, starts with that installation's guardian and its pauses of the
    /// modules both pin. On any other pair the mandate starts with neither.
    pub brake_policy_modules: Vec<Address>,
    /// The policy modules that take a payee list for an ERC-6909 id, under
    /// its `idAsset`, and refuse an id without one beside its contract's
    /// `transfer` or `transferFrom` (#514). An earlier instance refuses such
    /// a list at install.
    pub id_payee_policy_modules: Vec<Address>,
    /// The policy modules that take the twenty-two-word form, a ceiling on
    /// the price per gas (#514). An earlier instance refuses the form at
    /// install.
    pub gas_policy_modules: Vec<Address>,
    /// The modules the project has withdrawn, each with the reason its
    /// deployments file gives (#316; #251, decision 2): a policy, a signer,
    /// a validator, a venue decoder or a shape judge found faulty. Nothing
    /// is installed on one: an operation that would is refused with the
    /// reason. An operation that calls one, or continues a mandate from
    /// one, carries a warning: that is where this phone, which reads no
    /// chain, meets a mandate still installed on it.
    pub withdrawn: BTreeMap<Address, String>,
}

/// A shape judge the build knows (#251): its code, and the selectors it
/// reads with their roles, facts of the build like its address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShapeJudge {
    pub name: String,
    /// `extcodehash` of the judge as deployed.
    pub code_hash: B256,
    /// What its code reads: `(selector, role)`, the role 2 for a wallet
    /// transaction and 3 for a batch, as `IShapeJudge.shapes()` answers.
    pub reads: Vec<([u8; 4], u8)>,
}

/// `Safe.execTransaction(...)` and `MultiSendCallOnly.multiSend(bytes)`: on a
/// policy that takes shape judges, never a plain call.
const SELECTOR_SAFE_EXEC: [u8; 4] = [0x6a, 0x76, 0x12, 0x02];
const SELECTOR_MULTI_SEND: [u8; 4] = [0x8d, 0x80, 0xff, 0x0a];

/// `AgentPolicy.setGuardian(bytes32,address)` and
/// `pause(address,bytes32,address,bool)` (#251, decision 2).
const SELECTOR_SET_GUARDIAN: [u8; 4] = [0xd3, 0x67, 0x4b, 0x18];
const SELECTOR_PAUSE: [u8; 4] = [0x55, 0xd1, 0xf0, 0x5f];
/// `venueReclaim(bytes32,address,bytes)` of `AgentPolicy`: a venue's refund, asked for and measured by the policy (#674).
const SELECTOR_VENUE_RECLAIM: [u8; 4] = [0x92, 0x78, 0xfc, 0xc9];

/// A gas token that is not ether: the symbol of the native balance (18
/// decimals: value sent and gas are counted in it), and the ERC-20 that
/// moves the same balance where the chain has one (Arc's USDC; none for
/// BNB Smart Chain's tBNB).
#[derive(Clone, Debug)]
pub struct Native {
    pub symbol: String,
    pub token: Option<Address>,
}

impl Facts {
    /// What a native amount is counted in on this chain: `ETH`, or the
    /// chain's own gas token.
    pub fn native_symbol(&self) -> &str {
        self.native.as_ref().map_or("ETH", |n| n.symbol.as_str())
    }
}

/// The decoders this build can read. Each has its own config encoding, read
/// by its own function below, and its own rows on the owner's screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VenueKind {
    /// `CowSwapDecoder`: CoW Protocol's orders, settled by its solvers.
    CowSwap,
    /// `OneInchLimitOrderDecoder`: a plain order of 1inch's Limit Order
    /// Protocol, filled at 1inch's router by whoever holds it.
    OneInchLimitOrder,
    /// `SwapRouter02Decoder`: a swap the account makes itself, at once, at
    /// Uniswap's SwapRouter02. A call, not an order: nothing is left to be
    /// filled later.
    SwapRouter02,
    /// `CallRulesDecoder`: calls the account makes itself at one contract,
    /// each argument word held to a rule the owner wrote.
    CallRules,
    /// `SeaportBidDecoder`: a bid at Seaport, an amount of one token offered
    /// for one item of a collection, filled by whoever holds such an item.
    SeaportBid,
    /// `GatewayIntentDecoder`: a transfer at Circle's Gateway, a burn intent
    /// the account vouches for once, along a route the owner listed; and the
    /// agent's deposit into Gateway's wallet, where the owner allows it.
    GatewayIntent,
    /// `JobEscrowDecoder`: work paid through a job escrow of ERC-8183, for
    /// the providers and the evaluators the owner listed. The config names
    /// no token: `paid_in` is the one in the decoder's own code (`token()`),
    /// and the code hash of the venue holds it.
    JobEscrow { paid_in: Address },
    /// `X402ChannelDecoder`: deposits into payment channels at x402's
    /// `batch-settlement` escrow, for the sellers the owner listed. As with
    /// a job escrow, the token is the decoder's own.
    X402Channels { paid_in: Address },
}

impl VenueKind {
    /// What the agent does at this kind of venue, for the row that says what
    /// the owner's allowance to the venue's spender is for.
    fn noun(self) -> &'static str {
        match self {
            VenueKind::CowSwap | VenueKind::OneInchLimitOrder => "orders",
            VenueKind::SwapRouter02 => "swaps",
            VenueKind::CallRules => "calls",
            VenueKind::SeaportBid => "bids",
            VenueKind::GatewayIntent => "deposits",
            VenueKind::JobEscrow { .. } => "jobs",
            VenueKind::X402Channels { .. } => "channels",
        }
    }

    /// What an agent could do at the venue's own contract, past the decoder:
    /// why a mandate that names that contract as a target is refused.
    fn past_its_terms(self) -> &'static str {
        match self {
            VenueKind::CowSwap | VenueKind::OneInchLimitOrder => "where it could sign any order",
            VenueKind::SwapRouter02 => "where it could swap at any price and send what it buys to anyone",
            VenueKind::CallRules => "where it could make any call, past the rule for each argument",
            VenueKind::SeaportBid => "where it could fill, validate or cancel any order",
            VenueKind::GatewayIntent => "where it could name a delegate who spends this account's balance there outside the mandate, or move that balance",
            VenueKind::JobEscrow { .. } => "where it could hire anyone, with anyone to judge the work",
            VenueKind::X402Channels { .. } => "where it could make any call, past the decoder",
        }
    }
}

/// A trading venue's decoder the build knows (§6.7, issue #80): its code is
/// a fact of the build, like its address, and so are the venue's own
/// contract and the address that takes the tokens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Venue {
    pub name: String,
    /// Which decoder this is: how its config is read and what its orders are.
    pub kind: VenueKind,
    /// `extcodehash` of the decoder as deployed.
    pub code_hash: B256,
    /// The venue's own contract (CoW: the settlement).
    pub place: Address,
    /// Who takes the sell token (CoW: the vault relayer).
    pub spender: Address,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    Sign,
    SignWithWarnings(Vec<String>),
    Refuse(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub label: String,
    pub value: String,
    /// Bold on the screen: an effect that needs the second confirmation (§6.6).
    pub emphasis: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    pub title: String,
    pub rows: Vec<Row>,
}

/// What this phone keeps of a mandate it signed (#514, item 2): the
/// permission's validation data as `installValidations` carried it, every
/// policy entry and the signer entry, so that a later rotation is compared
/// with the mandate it replaces from the phone's own record and nothing of
/// the old mandate has to come from the laptop. `epoch` is the laptop's
/// hint at the time, a key for the lookup and nothing more.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MandateRecord {
    pub chain_id: u64,
    pub account: Address,
    /// The policy module of its first policy entry.
    pub policy: Address,
    /// As the policy keys it: the Kernel id of four bytes, right-padded.
    pub permission_id: B256,
    pub epoch: Option<u32>,
    pub permission_data: Bytes,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Review {
    pub verdict: Verdict,
    pub sections: Vec<Section>,
    /// The mandate this operation installs, for the app to keep once it is
    /// signed (#514, item 2); none where the operation installs no mandate
    /// or is refused. An operation that installs more than one records the
    /// last.
    pub mandate_record: Option<MandateRecord>,
    /// The request's commitment, echoed in the response.
    pub request_commitment: String,
    /// The account and chain the request names (zero until parsed).
    pub account: Address,
    pub chain_id: u64,
    digest: Option<B256>,
}

impl Review {
    /// The `userOpHash` this review recomputed — never the laptop's number.
    /// `Err` when the verdict is a refusal: there is nothing to sign.
    pub fn digest_to_sign(&self) -> Result<B256, RequestError> {
        match (&self.verdict, self.digest) {
            (Verdict::Refuse(why), _) => Err(RequestError::Malformed(format!("refused: {why}"))),
            (_, None) => Err(RequestError::Malformed("refused: no digest".into())),
            (_, Some(d)) => Ok(d),
        }
    }

    pub fn needs_second_confirmation(&self) -> bool {
        self.sections.iter().any(|s| s.rows.iter().any(|r| r.emphasis))
    }

    /// The screen as one text, for tests and the CLI's dry run.
    pub fn text(&self) -> String {
        self.render(true)
    }

    /// The screen without the `userOpHash` row: what the tamper test
    /// compares, since that row changes with every mutation by definition.
    pub fn text_without_hash(&self) -> String {
        self.render(false)
    }

    fn render(&self, with_hash: bool) -> String {
        let mut out = String::new();
        for s in &self.sections {
            out.push_str(&format!("## {}\n", s.title));
            for r in &s.rows {
                if !with_hash && r.label == "userOpHash" {
                    continue;
                }
                out.push_str(&format!("{}{}: {}\n", if r.emphasis { "! " } else { "" }, r.label, r.value));
            }
        }
        out
    }

    /// A refusal. Its reason is shown on the owner's screen and can quote the
    /// laptop's bytes (a parser's error names the field it met), so it is
    /// held to the rule of everything else there: what is not printable
    /// ASCII or one of the marks the review writes itself becomes `?`. A
    /// line break or a direction mark in it could make the screen read as
    /// something else after "REFUSED".
    fn refused(request_commitment: String, sections: Vec<Section>, why: impl Into<String>) -> Self {
        let why: String = why
            .into()
            .chars()
            .map(|c| if (' '..='~').contains(&c) || ['\u{2014}', '\u{b7}', '\u{2192}', '\u{2016}'].contains(&c) { c } else { '?' })
            .collect();
        Self { verdict: Verdict::Refuse(why), sections, mandate_record: None, request_commitment, account: Address::ZERO, chain_id: 0, digest: None }
    }
}

struct Builder<'a> {
    facts: &'a Facts,
    /// The phone's clock when the request was opened: where the bound of a mandate whose
    /// budgets renew starts counting.
    now: u64,
    pins: &'a BTreeMap<Address, String>,
    /// From the laptop, unverified until matched to a hash in a mandate.
    venue_configs: &'a [Bytes],
    /// From the laptop: the documents behind the venues' `appData`, each
    /// unverified until matched to the hash a venue's config pins.
    app_data: &'a [String],
    /// The request's chain, for the record of a mandate installed here.
    chain_id: u64,
    /// What this phone kept of the mandates it signed (#514, item 2).
    records: &'a [MandateRecord],
    /// From the laptop: the epoch this install will get, for the record.
    epoch_hint: Option<u32>,
    /// The mandate this operation installs, for the app to keep (#514, item 2).
    mandate_record: Option<MandateRecord>,
    /// The mandate this operation installs, with the predecessor it carries,
    /// to be compared with the mandate it replaces once every call is shown
    /// (#514, item 2).
    installs: Option<(Option<crate::kernel::Carry>, Installed)>,
    /// The permissions this operation ends: a rotation is one that ends a
    /// permission and installs one.
    ended: Vec<FixedBytes<4>>,
    sections: Vec<Section>,
    warnings: Vec<String>,
    /// What the mandates installed in this operation sell at a venue:
    /// `(token, the venue's spender, the token's budget, the venue's name)`.
    sold: Vec<(Address, Address, U256, String, &'static str)>,
    /// The paymasters the mandate installed in this operation names (#561):
    /// `(paymaster, the token it bills, that token's budget)`, the last two
    /// zero for a sponsor.
    paymasters: Vec<(Address, Address, U256)>,
    /// What the mandates installed in this operation pay without an allowance: job escrows, and the collector of payment channels.
    given_none: Vec<Address>,
    /// Every ERC-20 `approve` of this operation: `(token, spender, amount)`.
    approvals: Vec<(Address, Address, U256)>,
}

impl Builder<'_> {
    /// The address in full, with the build's name, or else the laptop's pin
    /// marked as such. A pin never replaces a build name (§6.7).
    fn name(&self, a: Address) -> String {
        match (self.facts.names.get(&a), self.pins.get(&a)) {
            (Some(n), _) => format!("{} — {n} (verified in this build)", a.to_checksum(None)),
            (None, Some(p)) => format!("{} \"{p}\" (pinned by the laptop at enrollment — unverified)", a.to_checksum(None)),
            (None, None) => a.to_checksum(None),
        }
    }
    /// Scaled with the build's decimals, or raw units (§6.3).
    fn token_amount(&self, token: Address, amount: U256) -> String {
        match self.facts.tokens.get(&token) {
            Some(t) => format!("{} {}", format_units(amount, t.decimals), t.symbol),
            None => format!("{amount} (raw units, unverified decimals)"),
        }
    }
    /// The amount of an allowance: the largest number is "unlimited".
    fn allowance_amount(&self, token: Address, raw: U256) -> String {
        match (raw == U256::MAX, self.facts.tokens.get(&token)) {
            (true, Some(t)) => format!("unlimited {}", t.symbol),
            (true, None) => "unlimited".to_string(),
            (false, _) => self.token_amount(token, raw),
        }
    }
    fn section(&mut self, title: impl Into<String>) -> usize {
        self.sections.push(Section { title: title.into(), rows: Vec::new() });
        self.sections.len().saturating_sub(1)
    }
    fn row(&mut self, s: usize, label: impl Into<String>, value: impl Into<String>) {
        self.sections[s].rows.push(Row { label: label.into(), value: value.into(), emphasis: false });
    }
    fn bold(&mut self, s: usize, label: impl Into<String>, value: impl Into<String>) {
        self.sections[s].rows.push(Row { label: label.into(), value: value.into(), emphasis: true });
    }
    /// Refuses `module` in a place where the operation installs it (#316):
    /// a withdrawn module takes no new mandate, key or pin.
    fn not_withdrawn(&self, what: &str, module: Address) -> Result<(), String> {
        match self.facts.withdrawn.get(&module) {
            Some(why) => Err(format!(
                "the {what} {} is withdrawn: {why}. Nothing is installed on a withdrawn module; refused",
                module.to_checksum(None)
            )),
            None => Ok(()),
        }
    }
    /// The warning where an operation meets a withdrawn module without
    /// installing on it (#316): a call to it, or a mandate continued from
    /// it. `met` says how: "this operation calls".
    fn withdrawn_met(&mut self, s: usize, met: &str, module: Address) {
        if let Some(why) = self.facts.withdrawn.get(&module).cloned() {
            self.bold(
                s,
                "Withdrawn",
                format!("{met} {}, which is withdrawn: {why}. A mandate still installed on it is to be rotated off it", self.name(module)),
            );
            self.warnings.push(format!("{met} the withdrawn module {}", module.to_checksum(None)));
        }
    }
}

/// §6.1: the one parse. `expected_commitment` is what the QR carried.
pub fn open_request(
    bytes: &[u8],
    expected_commitment: &str,
    now: u64,
    enrolled: &[EnrolledAccount],
    facts: &Facts,
) -> Review {
    open_with(bytes, expected_commitment, now, enrolled, &[], |_| facts.clone())
}

/// The same, with the records of the mandates this phone signed (#514, item
/// 2): a rotation is then compared with the mandate it replaces.
pub fn open_request_recorded(
    bytes: &[u8],
    expected_commitment: &str,
    now: u64,
    enrolled: &[EnrolledAccount],
    facts: &Facts,
    records: &[MandateRecord],
) -> Review {
    open_with(bytes, expected_commitment, now, enrolled, records, |_| facts.clone())
}

/// The same parse with the facts this build embeds for the request's chain
/// (§6.7): what the phone runs, and what the laptop previews.
pub fn open_request_with_build_facts(bytes: &[u8], expected_commitment: &str, now: u64, enrolled: &[EnrolledAccount]) -> Review {
    open_request_with_records(bytes, expected_commitment, now, enrolled, &[])
}

/// What the phone runs (#514, item 2): the build's facts, and the records of
/// the mandates this phone signed, so that a rotation is compared with the
/// mandate it replaces.
pub fn open_request_with_records(
    bytes: &[u8],
    expected_commitment: &str,
    now: u64,
    enrolled: &[EnrolledAccount],
    records: &[MandateRecord],
) -> Review {
    open_with(bytes, expected_commitment, now, enrolled, records, crate::facts::for_chain)
}

fn open_with(
    bytes: &[u8],
    expected_commitment: &str,
    now: u64,
    enrolled: &[EnrolledAccount],
    records: &[MandateRecord],
    facts_for: impl FnOnce(u64) -> Facts,
) -> Review {
    let c = commitment(bytes);
    if c != expected_commitment {
        return Review::refused(c, vec![], "the served request does not match the QR's commitment");
    }
    let req = match SignRequest::parse(bytes, now, CLOCK_TOLERANCE_SECS) {
        Ok(r) => r,
        Err(e) => return Review::refused(c, vec![], e.to_string()),
    };
    let op = match req.user_op.to_packed() {
        Ok(op) => op,
        Err(e) => return Review::refused(c, vec![], e.to_string()),
    };
    let chain_id = match req.chain_id() {
        Ok(id) => id,
        Err(e) => return Review::refused(c, vec![], e.to_string()),
    };
    let Some(acct) = enrolled
        .iter()
        .find(|e| e.chain_id == chain_id && e.entry_point == req.entry_point && e.account == op.sender)
    else {
        return Review::refused(
            c,
            vec![],
            format!(
                "this phone is not enrolled for account {} on chain {chain_id} with EntryPoint {}",
                op.sender.to_checksum(None),
                req.entry_point.to_checksum(None)
            ),
        );
    };
    let refused = |c: String, sections: Vec<Section>, why: String| Review { account: op.sender, chain_id, ..Review::refused(c, sections, why) };
    if !op.init_code.is_empty() {
        return refused(c, vec![], "the operation carries initCode; v1 signs for existing accounts only".into());
    }
    if op.nonce.wrapping_shr(64) != U256::ZERO {
        return Review::refused(c, vec![], "the nonce key is not the root key; this phone signs root operations only");
    }
    // 6: SignRequest::parse refused a hint that differs; the digest is still the recomputed value
    let digest = match req.user_op_hash() {
        Ok(h) => h,
        Err(e) => return Review::refused(c, vec![], e.to_string()),
    };

    let facts = &facts_for(chain_id);
    if facts.entry_point.is_some_and(|known| known != req.entry_point) {
        return refused(
            c,
            vec![],
            format!("EntryPoint {} is not the one this build knows for chain {chain_id}", req.entry_point.to_checksum(None)),
        );
    }
    let mut b = Builder {
        facts,
        now,
        pins: &acct.pins,
        venue_configs: &req.laptop.venue_configs,
        app_data: &req.laptop.app_data,
        chain_id,
        records,
        epoch_hint: req.laptop.epoch,
        mandate_record: None,
        installs: None,
        ended: Vec::new(),
        sections: Vec::new(),
        warnings: Vec::new(),
        sold: Vec::new(),
        paymasters: Vec::new(),
        given_none: Vec::new(),
        approvals: Vec::new(),
    };
    let s = b.section("Operation");
    b.row(s, "Account", op.sender.to_checksum(None));
    b.row(s, "Chain", chain_id.to_string());
    if let Some(cmd) = &req.laptop.command {
        match clean_label(cmd) {
            Some(l) => b.row(s, "The laptop says", format!("\"{l}\" (from the laptop — unverified)")),
            None => return Review::refused(c, b.sections, "the laptop's command label is not plain text"),
        }
    }
    let mut labels = BTreeMap::new();
    for (a, l) in &req.laptop.labels {
        match clean_label(l) {
            Some(l) => {
                labels.insert(*a, l);
            }
            None => return Review::refused(c, b.sections, "a laptop label is not plain text"),
        }
    }

    // the calldata (§6.3)
    let calls = match top_level(&op.call_data, op.sender) {
        Ok(calls) => calls,
        Err(why) => return Review::refused(c, b.sections, why),
    };
    let installed_keys = keys_installed_in(&calls, op.sender);
    // A guardian call applies to the mandate installed when it runs: one
    // before a change of the account's validators could name a guardian for,
    // or pause, a mandate the same operation then replaces (#251)
    let mut guardian_called = false;
    for (i, (target, value, data)) in calls.iter().enumerate() {
        if *target == op.sender && guardian_called {
            return Review::refused(
                c,
                b.sections,
                "a call to the policy's guardian functions before a change of the account's validators in the same operation; refused: it would apply to the mandate the operation replaces",
            );
        }
        guardian_called |= b.facts.guardian_policy_modules.contains(target)
            && data.len() >= 4
            && (data[..4] == SELECTOR_SET_GUARDIAN || data[..4] == SELECTOR_PAUSE);
        let title = if calls.len() == 1 { "Call".to_string() } else { format!("Call {} of {}", i.saturating_add(1), calls.len()) };
        let s = b.section(title);
        let outcome = if *target == op.sender {
            if !value.is_zero() {
                Err("a self-call with value; refused".to_string())
            } else {
                self_call(&mut b, s, data, acct, &installed_keys)
            }
        } else {
            external_call(&mut b, s, *target, *value, data, acct, &labels)
        };
        if let Err(why) = outcome {
            return Review::refused(c, b.sections, why);
        }
    }
    // a rotation against the mandate it replaces (#514, item 2), after the calls it is read
    // from: the permissions the batch ends, and the one the new mandate carries, if any
    if let Some((carry, new)) = b.installs.take() {
        let mut ended: Vec<B256> = b.ended.iter().map(|id| B256::right_padding_from(id.as_slice())).collect();
        if let Some(c) = &carry {
            if !ended.contains(&c.id) {
                ended.push(c.id);
            }
        }
        for id in ended {
            replaces_rows(&mut b, acct, id, carry.as_ref().filter(|c| c.id == id), &new);
        }
    }
    // An operation that installs a trading mandate carries the allowance the
    // venue takes the sold tokens through. That allowance is spent past the
    // mandate, so it is held to the mandate here, wherever in the batch it
    // stands: of a token the mandate sells, only to that venue's spender, and
    // one budget at most. A laptop that put another spender there would get a
    // budget of the token outright.
    //
    // A paymaster takes tokens through its allowance too, past what the
    // mandate charges for the gas (#561): of the token it bills, one budget
    // at most, and none of any other. A sponsor bills no token and gets none.
    //
    // A job escrow is given none: the agent approves each job's price itself,
    // and the policy funds no job from any other allowance (#674). One left
    // there pays for nothing and is the escrow's to take. Payment channels
    // are given none either: a deposit is an authorization of its own (#673).
    for (token, who, amount) in &b.approvals {
        let none = |kind| match kind {
            VenueKind::JobEscrow { .. } => Some("no job is paid from it, and whoever administers the escrow could take that much"),
            VenueKind::X402Channels { .. } => Some("no deposit into a channel is paid from it"),
            _ => None,
        };
        let given = b.facts.venues.values().filter(|v| v.spender == *who).find_map(|v| Some((v, none(v.kind)?)));
        if let Some((v, why)) = given.filter(|_| !amount.is_zero()) {
            let what = format!("an allowance of {} to {}: {why}", b.name(*token), v.name);
            if b.given_none.contains(who) {
                return Review::refused(c, b.sections, format!("this operation installs a mandate for {}, and gives {what}; refused", v.kind.noun()));
            }
            b.warnings.push(what);
        }
        let bills = b.paymasters.iter().any(|p| p.0 == *who && p.1 == *token);
        let sells = b.sold.iter().any(|v| v.0 == *token && v.1 == *who);
        if let Some((_, billed, budget)) = b.paymasters.iter().find(|p| p.0 == *who && (p.1 == *token || !(bills || sells))) {
            if amount.is_zero() || (bills && amount <= budget) {
                continue;
            }
            let what = format!("this operation installs a mandate that names the paymaster {}", b.name(*who));
            let why = if bills {
                format!(
                    "{what}, and gives it an allowance of {} of {}, more than that token's budget; refused",
                    b.token_amount(*token, *amount),
                    b.name(*token)
                )
            } else if billed.is_zero() {
                format!("{what} as a sponsor, for which nothing is charged, and gives it an allowance of {}, which it could take; refused", b.name(*token))
            } else {
                format!("{what} to bill {}, and gives it an allowance of {}; refused", b.name(*billed), b.name(*token))
            };
            return Review::refused(c, b.sections, why);
        }
        let venues: Vec<&(Address, Address, U256, String, &'static str)> = b.sold.iter().filter(|v| v.0 == *token).collect();
        if venues.is_empty() {
            continue;
        }
        let Some(v) = venues.iter().find(|v| v.1 == *who) else {
            // An allowance of zero grants nothing: it takes back what the spender of a venue that
            // leaves the mandate held, and the laptop sends it with the mandate that follows.
            if amount.is_zero() {
                continue;
            }
            let why = format!(
                "this operation installs a mandate that sells {} at {}, and gives an allowance of that token to {}, which is not the venue's spender; refused",
                b.name(*token),
                venues[0].3,
                who.to_checksum(None)
            );
            return Review::refused(c, b.sections, why);
        };
        if *amount > v.2 {
            let why = format!("the allowance of {} to {} is {}, more than the token's budget; refused", b.name(*token), v.3, b.token_amount(*token, *amount));
            return Review::refused(c, b.sections, why);
        }
    }

    // cost and sponsorship (§6.4)
    let (verification_gas, call_gas) = split(op.account_gas_limits);
    let (max_priority, max_fee) = split(op.gas_fees);
    // the laptop's numbers: every sum and the product with the fee cap are
    // checked, and a cost that does not fit a word is refused rather than
    // shown wrong
    let mut pm_gas = Some(U256::ZERO);
    let s = b.section("Cost");
    if !op.paymaster_and_data.is_empty() {
        if op.paymaster_and_data.len() < 52 {
            return Review::refused(c, b.sections, "paymasterAndData is too short to name a paymaster");
        }
        let pm = Address::from_slice(&op.paymaster_and_data[..20]);
        let pm_verification = u128::from_be_bytes(op.paymaster_and_data[20..36].try_into().expect("16"));
        let pm_post_op = u128::from_be_bytes(op.paymaster_and_data[36..52].try_into().expect("16"));
        if !facts.sponsoring_paymasters.contains(&pm) {
            return Review::refused(
                c,
                b.sections,
                format!("paymaster {} is not one this build knows to charge nothing (T20)", pm.to_checksum(None)),
            );
        }
        pm_gas = U256::from(pm_verification).checked_add(U256::from(pm_post_op));
        b.row(s, "Gas", format!("sponsored by {}", b.name(pm)));
        b.row(s, "Paymaster gas limits", format!("verification {pm_verification}, postOp {pm_post_op}"));
    }
    let max_cost = U256::from(verification_gas)
        .checked_add(U256::from(call_gas))
        .and_then(|gas| gas.checked_add(pm_gas?))
        .and_then(|gas| gas.checked_add(op.pre_verification_gas))
        .and_then(|total_gas| total_gas.checked_mul(U256::from(max_fee)));
    let Some(max_cost) = max_cost else {
        return Review::refused(c, b.sections, "the operation's gas limits and fee cap give a maximum cost beyond 2^256 wei; refused");
    };
    let native = b.facts.native_symbol().to_string();
    b.row(s, "Maximum gas cost", format!("{} {native}", format_ether(max_cost)));
    if op.paymaster_and_data.is_empty() && max_cost > U256::from(acct.gas_cap_wei) {
        return Review::refused(
            c,
            b.sections,
            format!(
                "the maximum gas cost {} {native} exceeds this enrollment's cap of {} {native}",
                format_ether(max_cost),
                format_ether(U256::from(acct.gas_cap_wei))
            ),
        );
    }

    // every field the hash covers (§6.4)
    let s = b.section("Details");
    b.row(s, "nonce", format!("key 0 (root), sequence {}", op.nonce));
    b.row(s, "verificationGasLimit", verification_gas.to_string());
    b.row(s, "callGasLimit", call_gas.to_string());
    b.row(s, "preVerificationGas", op.pre_verification_gas.to_string());
    b.row(s, "maxFeePerGas", format!("{max_fee} wei"));
    b.row(s, "maxPriorityFeePerGas", format!("{max_priority} wei"));
    b.row(s, "EntryPoint", req.entry_point.to_checksum(None));
    b.row(s, "expires", format!("{} UTC ({})", utc(req.expires), req.expires));
    b.row(s, "userOpHash", format!("{digest}"));

    let verdict = if b.warnings.is_empty() { Verdict::Sign } else { Verdict::SignWithWarnings(b.warnings) };
    Review { verdict, sections: b.sections, mandate_record: b.mandate_record, request_commitment: c, account: op.sender, chain_id, digest: Some(digest) }
}

/// §6.3 top level: `execute` (single or batch, default exec type) or a direct
/// `uninstallValidation`. Returns the inner calls as (target, value, data).
fn top_level(call_data: &[u8], account: Address) -> Result<Vec<(Address, U256, Bytes)>, String> {
    if call_data.len() < 4 {
        return Err("callData has no selector".into());
    }
    let selector: [u8; 4] = call_data[..4].try_into().expect("4");
    if selector == IKernel::executeCall::SELECTOR {
        let exec = IKernel::executeCall::abi_decode_validate(call_data).map_err(|e| format!("execute: {e}"))?;
        if exec.abi_encode() != call_data {
            return Err("execute calldata is not canonical (trailing or misplaced bytes); refused".into());
        }
        let mode = exec.execMode.0;
        if mode[2..] != [0u8; 30] {
            return Err("execMode carries a selector or payload this version does not show; refused".into());
        }
        if mode[1] != 0x00 {
            return Err(format!("execute exec type 0x{:02x} (not revert-on-failure); refused", mode[1]));
        }
        match mode[0] {
            0x00 => {
                let d = &exec.executionCalldata;
                if d.len() < 52 {
                    return Err("single execution calldata is shorter than target ‖ value".into());
                }
                let target = Address::from_slice(&d[..20]);
                let value = U256::from_be_slice(&d[20..52]);
                Ok(vec![(target, value, Bytes::copy_from_slice(&d[52..]))])
            }
            0x01 => {
                let executions = Vec::<IKernel::Execution>::abi_decode_validate(&exec.executionCalldata)
                    .map_err(|e| format!("batch executions: {e}"))?;
                if executions.abi_encode() != exec.executionCalldata.as_ref() {
                    return Err("batch calldata is not canonical; refused".into());
                }
                if executions.is_empty() {
                    return Err("an empty batch".into());
                }
                Ok(executions.into_iter().map(|e| (e.target, e.value, e.callData)).collect())
            }
            0xff => Err("delegatecall is refused".into()),
            other => Err(format!("execute call type 0x{other:02x} is refused")),
        }
    } else if selector == IKernel::uninstallValidationCall::SELECTOR {
        Ok(vec![(account, U256::ZERO, Bytes::copy_from_slice(call_data))])
    } else {
        Err(format!("top-level call 0x{} is not execute or uninstallValidation; refused", hex(&selector)))
    }
}

/// Keys installed in this batch by validator id, so a `changeRootValidator`
/// to a validator installed in the same batch can name the key (§2.2). The
/// last install wins, as on chain: `P256Validator` refuses a second install
/// without an uninstall between.
fn keys_installed_in(calls: &[(Address, U256, Bytes)], account: Address) -> BTreeMap<FixedBytes<21>, PublicKey> {
    let mut keys = BTreeMap::new();
    for (target, _, data) in calls {
        if *target != account {
            continue;
        }
        if let Ok(c) = IKernel::installValidationsCall::abi_decode_validate(data) {
            for (vid, vdata) in c.vIds.iter().zip(&c.validationData) {
                if vid.0[0] == VALIDATION_TYPE_VALIDATOR {
                    if let Some(pk) = decode_pubkey(vdata) {
                        keys.insert(*vid, pk);
                    }
                }
            }
        }
    }
    keys
}

fn self_call(
    b: &mut Builder<'_>,
    s: usize,
    data: &[u8],
    acct: &EnrolledAccount,
    installed_keys: &BTreeMap<FixedBytes<21>, PublicKey>,
) -> Result<(), String> {
    if data.len() < 4 {
        return Err("a self-call without a selector; refused".into());
    }
    let selector: [u8; 4] = data[..4].try_into().expect("4");
    // the hook Kernel means by "none" (address(1)); any other hook runs code around the validator
    let no_hook = Address::with_last_byte(1);
    if selector == IKernel::installValidationsCall::SELECTOR {
        let c = IKernel::installValidationsCall::abi_decode_validate(data).map_err(|e| format!("installValidations: {e}"))?;
        if c.abi_encode() != data {
            return Err("installValidations calldata is not canonical; refused".into());
        }
        if c.vIds.len() != c.configs.len() || c.vIds.len() != c.validationData.len() || c.vIds.len() != c.hookData.len() {
            return Err("installValidations with mismatched arrays; refused".into());
        }
        for (((vid, cfg), vdata), hdata) in c.vIds.iter().zip(&c.configs).zip(&c.validationData).zip(&c.hookData) {
            clean_permission_vid(*vid)?;
            if cfg.hook != no_hook {
                return Err(format!("installValidations with hook {}; this version installs validations without hooks", cfg.hook.to_checksum(None)));
            }
            if !hdata.is_empty() {
                return Err("installValidations with hook data; refused".into());
            }
            match vid.0[0] {
                VALIDATION_TYPE_PERMISSION => {
                    let id = FixedBytes::<4>::from_slice(&vid.0[1..5]);
                    b.row(s, "Install agent permission", format!("0x{}", hex(id.as_slice())));
                    permission_rows(b, s, vdata, acct, id)?;
                    b.row(s, "Validation nonce", cfg.nonce.to_string());
                }
                VALIDATION_TYPE_VALIDATOR => {
                    let v = Address::from_slice(&vid.0[1..21]);
                    b.not_withdrawn("validator", v)?;
                    if b.facts.voucher_validators.contains(&v) {
                        if !vdata.is_empty() {
                            return Err("installValidations: the validator of vouchers takes no data; refused".into());
                        }
                        b.row(s, "Install the validator of vouchers", format!("{} — it answers for what your agent signs for payment channels, within the mandate. It holds no key and passes no operation", b.name(v)));
                        b.row(s, "Validation nonce", cfg.nonce.to_string());
                        continue;
                    }
                    let timelocked = b.facts.timelocked_recovery_validators.contains(&v);
                    let (key, delay) = if timelocked { vdata.split_at_checked(64).unwrap_or((vdata, &[])) } else { (vdata.as_ref(), &[][..]) };
                    let pk = decode_pubkey(key).ok_or("installValidations: validator data is not a P-256 key")?;
                    if b.facts.recovery_validators.contains(&v) {
                        let waits = if timelocked {
                            Some(recovery_delay(delay).ok_or(
                                "installValidations: the recovery key's delay is not between 10 minutes and 30 days, or there is more than a delay; refused",
                            )?)
                        } else {
                            None
                        };
                        let when = match waits {
                            Some(delay) => format!("{} after a start that is seen on chain", span_text(delay)),
                            None => "at once, with no delay".to_string(),
                        };
                        b.bold(
                            s,
                            "Install a recovery key",
                            format!("{} — it will be able to take over this account {when}", fingerprint(&pk)),
                        );
                        // An instance deployed for a test network takes a delay from ten minutes (#588).
                        // Under a day the owner has to be told what the number means, on every network (AK8-17)
                        if let Some(delay) = waits.filter(|d| *d < SHORT_RECOVERY_DELAY) {
                            b.bold(
                                s,
                                "Short recovery delay",
                                format!(
                                    "{} is little time to see a recovery that is not yours, and to stop it. A day or more is for an account that holds value",
                                    span_text(delay)
                                ),
                            );
                        }
                        b.row(s, "Recovery validator", b.name(v));
                    } else if b.facts.names.contains_key(&v) {
                        // v1 does not know which validators the account uses: a key on any of them is an
                        // owner-grade key, whether the validator is current or superseded
                        b.bold(
                            s,
                            "Install a key on a validator",
                            format!("{} — it controls this account once it is root or is granted access", fingerprint(&pk)),
                        );
                        b.row(s, "Validator", b.name(v));
                    } else {
                        // a validator the build cannot classify may be a recovery validator: say so
                        b.bold(s, "Install a key on a validator this build cannot classify", format!("{} — it may be able to take over this account", fingerprint(&pk)));
                        b.row(s, "Validator", v.to_checksum(None));
                    }
                    b.row(s, "Validation nonce", cfg.nonce.to_string());
                }
                other => return Err(format!("installValidations of validation type 0x{other:02x}; refused")),
            }
        }
        Ok(())
    } else if selector == IKernel::grantAccessCall::SELECTOR {
        let c = IKernel::grantAccessCall::abi_decode_validate(data).map_err(|e| format!("grantAccess: {e}"))?;
        if c.abi_encode() != data {
            return Err("grantAccess calldata is not canonical; refused".into());
        }
        clean_permission_vid(c.vId)?;
        let who = vid_text(c.vId);
        let what = selector_name(c.selector.0);
        let (is_validator, is_permission) = (c.vId.0[0] == VALIDATION_TYPE_VALIDATOR, c.vId.0[0] == VALIDATION_TYPE_PERMISSION);
        let (execute, change_root) = (c.selector.0 == IKernel::executeCall::SELECTOR, c.selector.0 == IKernel::changeRootValidatorCall::SELECTOR);
        // Kernel lets a non-root validation call a top-level selector only when it is granted
        // here. A permission's `execute` is bounded by its policy; nothing bounds a validator,
        // and nothing bounds anyone on Kernel's admin selectors.
        if !c.allow {
            b.row(s, format!("Forbid {who} to call"), what);
        } else if is_permission && execute {
            b.row(s, format!("Allow {who} to call"), what);
        } else if is_validator && change_root {
            b.bold(s, format!("Allow {who} to call"), format!("{what} — may take over this account"));
        } else if is_validator && execute {
            b.bold(s, format!("Allow {who} to call"), format!("{what} — this key will be able to do anything with this account"));
        } else if acct.expert_mode && (is_validator || is_permission) {
            b.bold(s, format!("Allow {who} to call"), format!("{what} — nothing bounds what this grant lets it do to the account"));
            b.warnings.push(format!("a grant of {what} to {who}, allowed by expert mode"));
        } else {
            return Err(format!(
                "a grant of {what} to {who}: this version signs a permission's execute, and a validator's execute or \
                 changeRootValidator, and no other grant (expert mode is off)"
            ));
        }
        Ok(())
    } else if selector == IKernel::changeRootValidatorCall::SELECTOR {
        let c = IKernel::changeRootValidatorCall::abi_decode_validate(data).map_err(|e| format!("changeRootValidator: {e}"))?;
        if c.abi_encode() != data {
            return Err("changeRootValidator calldata is not canonical; refused".into());
        }
        if c.rootValidator.0[0] != VALIDATION_TYPE_VALIDATOR {
            return Err("changeRootValidator to a non-validator id; refused".into());
        }
        if c.hook != no_hook || !c.hookData.is_empty() {
            return Err("changeRootValidator with a hook; refused".into());
        }
        // Kernel installs validatorData only when the validator is not installed yet, and ignores it
        // otherwise, an install earlier in this batch included (issue #147): the key the call carries
        // may not be the one that takes control, so the screen names only a key installed in the batch
        if !c.validatorData.is_empty() {
            return Err("changeRootValidator carries a key, which Kernel ignores when the validator is installed; refused".into());
        }
        let v = Address::from_slice(&c.rootValidator.0[1..21]);
        b.not_withdrawn("validator", v)?;
        // the build knows this contract, and it is none that checks an owner's key (the validator of
        // vouchers refuses every operation): with it as root no root operation passes again, the
        // agent's revocation included. One the build does not know is shown by its address, in bold
        let holds_a_key = acct.validator == Some(v) || b.facts.validator_modules.contains(&v) || b.facts.recovery_validators.contains(&v);
        if !holds_a_key && b.facts.names.contains_key(&v) {
            return Err(format!("changeRootValidator to {}, which holds no owner's key: nobody could act for this account again; refused", b.name(v)));
        }
        // a key is named only for a validator whose install this build knows to keep the key it is given
        // (this phone's validator, a known recovery validator, a P256Validator by name); a contract the
        // laptop picked may ignore it, so it is named by its address alone
        let known_p256 = acct.validator == Some(v)
            || b.facts.recovery_validators.contains(&v)
            || b.facts.names.get(&v).is_some_and(|n| n.starts_with("P256Validator"));
        match installed_keys.get(&c.rootValidator).filter(|_| known_p256) {
            Some(pk) => b.bold(s, "Hand control of this account to key", fingerprint(pk)),
            None => b.bold(s, "Hand control of this account to validator", b.name(v)),
        }
        b.row(s, "Root validator", b.name(v));
        Ok(())
    } else if selector == IKernel::uninstallValidationCall::SELECTOR {
        let c = IKernel::uninstallValidationCall::abi_decode_validate(data).map_err(|e| format!("uninstallValidation: {e}"))?;
        if c.abi_encode() != data {
            return Err("uninstallValidation calldata is not canonical; refused".into());
        }
        if !c.hookDeinitData.is_empty() {
            return Err("uninstallValidation with hook data; refused".into());
        }
        clean_permission_vid(c.vId)?;
        match c.vId.0[0] {
            VALIDATION_TYPE_PERMISSION => {
                // Kernel's PermissionDisableDataFormat: one entry per module; ours carry nothing
                let entries = Vec::<Bytes>::abi_decode_validate(&c.deinitData).map_err(|e| format!("permission deinit data: {e}"))?;
                if entries.abi_encode() != c.deinitData.as_ref() || entries.iter().any(|e| !e.is_empty()) {
                    return Err("uninstallValidation of a permission with module data; refused".into());
                }
                b.row(s, "Remove permission", format!("0x{}", hex(&c.vId.0[1..5])));
                b.ended.push(FixedBytes::<4>::from_slice(&c.vId.0[1..5]));
            }
            VALIDATION_TYPE_VALIDATOR => {
                if !c.deinitData.is_empty() {
                    return Err("uninstallValidation of a validator with data; refused".into());
                }
                let v = Address::from_slice(&c.vId.0[1..21]);
                if b.facts.recovery_validators.contains(&v) {
                    // the recovery key goes: said as that, whichever validator holds this phone's key
                    b.bold(s, "Remove the recovery key", format!("{} — unless another is installed, losing the owner key loses the account", b.name(v)));
                    return Ok(());
                }
                if b.facts.voucher_validators.contains(&v) {
                    b.row(s, "Remove the validator of vouchers", format!("{} — sellers can claim nothing more from this account's payment channels; what is left in them comes back by a withdrawal", b.name(v)));
                    return Ok(());
                }
                match acct.validator {
                    Some(mine) if mine == v => {
                        b.bold(s, "Remove validator", format!("{} — this phone will no longer control the account", b.name(v)))
                    }
                    Some(_) => b.row(s, "Remove validator", b.name(v)),
                    // not knowing which validator holds this phone's key, every removal may be that one
                    None => b.bold(s, "Remove validator", format!("{} — this may be the validator holding this phone's key", b.name(v))),
                }
            }
            other => return Err(format!("uninstallValidation of validation type 0x{other:02x}; refused")),
        }
        Ok(())
    } else {
        Err(format!("self-call 0x{} is not a Kernel admin call this version knows; refused", hex(&selector)))
    }
}

/// A mandate's venues: `(decoder, code hash, hash of the venue's terms)`.
pub type VenueTerms = Vec<(Address, B256, B256)>;

/// A mandate as the review reads it from a policy's install parameters:
/// what the owner is shown, and so what `AgentPolicy` has to enforce from
/// the same bytes (held together by the differential test
/// `the_phone_reads_a_mandate_as_the_policy_installs_it`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MandateTerms {
    pub allow: Vec<(Address, FixedBytes<4>)>,
    pub max_value: U256,
    pub budget: U256,
    pub valid_until: u64,
    pub valid_after: u64,
    /// `(token, maxPerOp, budget, x402 domain separator or zero)`
    pub tokens: Vec<(Address, U256, U256, B256)>,
    /// `(token, the only addresses it may be paid to)`
    pub payees: Vec<(Address, Vec<Address>)>,
    /// In the ten-word form: the budget period in seconds, never zero, and
    /// the venues as `(decoder, code hash, hash of the venue's terms)`.
    pub trading: Option<(u32, VenueTerms)>,
    /// In the eleven-word form: `(ERC-6909 contract, token id, maxPerOp,
    /// budget)`, at least one; in the twelve-word form, possibly none. Empty
    /// in the other forms.
    pub ids: Vec<(Address, U256, U256, U256)>,
    /// In the twelve-word form (#251): the shape judges, `(judge, code
    /// hash)`, at least one; in the fourteen-word form, possibly none. Empty
    /// in the other forms.
    pub shapes: Vec<(Address, B256)>,
    /// In the fourteen-word form (#251): the native token's ERC-20 face,
    /// `(token, decimals)`, one of the mandate's limited tokens; in the
    /// eighteen-word form, possibly none.
    pub native_face: Option<(Address, u8)>,
    /// In the eighteen-word form (#287): the ended installation whose counts
    /// the new one starts from; in the twenty-one-word form, possibly none.
    pub carry: Option<crate::kernel::Carry>,
    /// In the twenty-one-word form (#470): the totals over the mandate's
    /// life, one at least; in the twenty-two-word form, possibly none; none
    /// in the other forms.
    pub totals: crate::kernel::Totals,
    /// In the twenty-two-word form (#514): the most an operation may offer
    /// per gas, in wei, never 0; 0 in the other forms, which name none.
    pub max_fee_per_gas: u64,
    /// In the twenty-three-word form (#514): the paymasters the mandate
    /// accepts, `(paymaster, token or zero, price)`, one at least; none in
    /// the other forms, where an operation through any is refused.
    pub paymasters: Vec<(Address, Address, u128)>,
}

/// Where a mandate is being installed: what `mandate_terms` needs to refuse
/// what the policy refuses there.
#[derive(Debug, Clone, Copy)]
pub struct MandatePlace {
    pub account: Address,
    pub entry_point: Address,
    /// The policy module the mandate goes to.
    pub policy: Address,
    /// That module is known to enforce payee lists.
    pub payees_enforced: bool,
    /// That module is known to hold a budget period and venues.
    pub trading_enforced: bool,
    /// That module is known to hold limits per id of an ERC-6909 contract.
    pub ids_enforced: bool,
    /// That module is known to take shape judges (#251): a Safe transaction
    /// or a batch on its allow-list needs one.
    pub shapes_enforced: bool,
    /// That module is known to take the native token's ERC-20 face (#251).
    pub face_enforced: bool,
    /// That module is known to take the eighteen-word form (#287).
    pub carry_enforced: bool,
}

/// Reads `init`, a policy entry's bytes behind `flag ‖ module`, or says why
/// the mandate is refused. `name` names an address in a refusal.
///
/// With `shape_rows`, which checks the shape judges against the build's
/// facts (known, at the code pinned, once each), it refuses everything
/// `AgentPolicy.onInstall` refuses, so that a mandate the owner is shown is
/// one that installs: an install that fails on chain grants nothing, but the
/// owner would have signed for a screen that did not come true.
pub fn mandate_terms(init: &[u8], place: &MandatePlace, name: &dyn Fn(Address) -> String) -> Result<MandateTerms, String> {
    let payees_enforced = place.payees_enforced;
    type PolicyInit = (Vec<Address>, Vec<FixedBytes<4>>, U256, U256, U256, Vec<(Address, U256, U256, B256)>, U256);
    type PolicyInitPayees =
        (Vec<Address>, Vec<FixedBytes<4>>, U256, U256, U256, Vec<(Address, U256, U256, B256)>, U256, Vec<(Address, Vec<Address>)>);
    type Venues = Vec<(Address, B256, B256)>;
    type PolicyInitTrading = (
        Vec<Address>,
        Vec<FixedBytes<4>>,
        U256,
        U256,
        U256,
        Vec<(Address, U256, U256, B256)>,
        U256,
        Vec<(Address, Vec<Address>)>,
        u32,
        Venues,
    );
    type Ids = Vec<(Address, U256, U256, U256)>;
    type PolicyInitIds = (
        Vec<Address>,
        Vec<FixedBytes<4>>,
        U256,
        U256,
        U256,
        Vec<(Address, U256, U256, B256)>,
        U256,
        Vec<(Address, Vec<Address>)>,
        u32,
        Venues,
        Ids,
    );
    type Shapes = Vec<(Address, B256)>;
    type PolicyInitShapes = (
        Vec<Address>,
        Vec<FixedBytes<4>>,
        U256,
        U256,
        U256,
        Vec<(Address, U256, U256, B256)>,
        U256,
        Vec<(Address, Vec<Address>)>,
        u32,
        Venues,
        Ids,
        Shapes,
    );
    // Eight forms, told apart as the policy tells them: by the first head word, the offset of
    // `targets` behind seven, eight, ten, eleven, twelve, fourteen, eighteen or twenty-one head words.
    let head = init.get(..32).map(U256::from_be_slice).ok_or("policy parameters shorter than a word; refused")?;
    let mut trading: Option<(u32, Venues)> = None;
    let mut ids: Ids = Vec::new();
    let mut shapes: Shapes = Vec::new();
    let mut native_face: Option<(Address, u8)> = None;
    let mut carry: Option<crate::kernel::Carry> = None;
    let mut totals = crate::kernel::Totals::default();
    let mut max_fee_per_gas = 0u64;
    let mut paymasters: Vec<(Address, Address, u128)> = Vec::new();
    let (targets, selectors, max_value, budget, until, tokens, after, payees) = if head == U256::from(14 * 32)
        || head == U256::from(18 * 32)
        || head == U256::from(21 * 32)
        || head == U256::from(22 * 32)
        || head == U256::from(23 * 32)
    {
        // the twelve-word form with the face's two words after its head and,
        // in the eighteen-word form, the predecessor's four after them (#287),
        // and in the twenty-one-word form three more words after those (#470):
        // read as the twelve (the ABI decoders take twelve parameters at most)
        // the twenty-one-word form, or the twenty-two-word one with its gas word after it (#514)
        let with_paymasters = head == U256::from(23 * 32);
        let with_totals = head == U256::from(21 * 32) || head == U256::from(22 * 32) || with_paymasters;
        let with_gas = head == U256::from(22 * 32) || with_paymasters;
        let (twelve, face) = if head == U256::from(14 * 32) {
            let (twelve, face) = without_face(init).ok_or("policy parameters in the form for the native face, malformed; refused")?;
            (twelve, Some(face))
        } else {
            let head_bytes = if with_paymasters {
                23 * 32
            } else if with_gas {
                22 * 32
            } else if with_totals {
                21 * 32
            } else {
                18 * 32
            };
            let (twelve, face, predecessor) = without_carry(init, head_bytes)
                .ok_or("policy parameters in the form that continues an ended installation, malformed; refused")?;
            // the twenty-one-word form may name no predecessor: its four words zero
            let none = crate::kernel::Carry { policy: Address::ZERO, code_hash: B256::ZERO, id: B256::ZERO, epoch: 0 };
            if !with_totals || predecessor != none {
                // an earlier policy refuses these parameters at install
                if !place.carry_enforced {
                    return Err("this mandate continues an ended installation's spent amounts, and the policy module it goes to is not known to take that form; refused".into());
                }
                carry = Some(predecessor);
            }
            (twelve, face)
        };
        let d = PolicyInitShapes::abi_decode_params_validate(&twelve).map_err(|e| format!("policy parameters: {e}"))?;
        if with_totals {
            // the three words after the eighteen, as the policy decodes them
            type PolicyInitTotals = ([B256; 18], u128, Vec<(Address, u128)>, Vec<(Address, U256, u128)>);
            let (_, native, token_totals, id_totals) =
                PolicyInitTotals::abi_decode_params_validate(init).map_err(|e| format!("policy parameters: {e}"))?;
            totals = crate::kernel::Totals { native, tokens: token_totals, ids: id_totals };
            // the gas price ceiling (#514): a word within 64 bits, not 0, as the policy takes it
            let gas = if with_gas {
                let word = U256::from_be_slice(init.get(672..704).ok_or("policy parameters shorter than their form; refused")?);
                max_fee_per_gas = u64::try_from(word).ok().filter(|f| *f != 0).ok_or(
                    "a gas price ceiling of 0 or past 64 bits, which the policy does not install; refused",
                )?;
                // and the paymasters of the twenty-three-word form, its last head word their offset
                if with_paymasters {
                    type PolicyInitPaymasters = ([B256; 22], Vec<(Address, Address, U256)>);
                    let (_, named) = PolicyInitPaymasters::abi_decode_params_validate(init).map_err(|e| format!("policy parameters: {e}"))?;
                    for (pm, token, price) in named {
                        // the policy keeps a price in 88 bits
                        let price = u128::try_from(price).ok().filter(|p| *p < 1 << 88).ok_or(
                            "a paymaster's price past 88 bits, which the policy does not install; refused",
                        )?;
                        paymasters.push((pm, token, price));
                    }
                }
                Some(crate::kernel::Gas { max_fee_per_gas, paymasters: paymasters.clone() })
            } else {
                None
            };
            // canonical whole: the bytes this build writes for what was read
            if crate::kernel::long_form(&d.abi_encode_params(), face, carry.as_ref(), &totals, gas.as_ref()) != init {
                return Err("policy parameters are not canonical; refused".into());
            }
        } else if d.abi_encode_params() != twelve {
            return Err("policy parameters are not canonical; refused".into());
        }
        if let Some((face, decimals)) = face {
            // an earlier policy refuses these parameters at install
            if !place.face_enforced {
                return Err("this mandate names the native token's ERC-20 face, and the policy module it goes to is not known to take one; refused".into());
            }
            // the face: a token with a limit in this mandate, of at most 18 decimals
            if face.is_zero() || decimals > 18 || !d.5.iter().any(|t| t.0 == face) {
                return Err("the native token's ERC-20 face this mandate names is not one of its limited tokens of at most 18 decimals, and the policy does not install it; refused".into());
            }
        }
        if !d.11.is_empty() && !place.shapes_enforced {
            return Err("this mandate pins shape judges, and the policy module it goes to is not known to take them; refused".into());
        }
        if !d.10.is_empty() && !place.ids_enforced {
            return Err("this mandate carries limits per token id, and the policy module it goes to is not known to enforce them; refused".into());
        }
        if (d.8 != 0 || !d.9.is_empty()) && !place.trading_enforced {
            return Err("this mandate carries a budget period or trading venues, and the policy module it goes to is not known to enforce them; refused".into());
        }
        if d.8 == 0 && !d.9.is_empty() {
            return Err("this mandate names trading venues and no budget period: an order's charge would never come back, and the policy does not install it; refused".into());
        }
        if !d.7.is_empty() && !payees_enforced {
            return Err("this mandate carries payee lists, and the policy module it goes to is not known to enforce them; refused".into());
        }
        if d.8 != 0 {
            trading = Some((d.8, d.9));
        }
        ids = d.10;
        shapes = d.11;
        native_face = face;
        (d.0, d.1, d.2, d.3, d.4, d.5, d.6, d.7)
    } else if head == U256::from(12 * 32) {
        let d = PolicyInitShapes::abi_decode_params_validate(init).map_err(|e| format!("policy parameters: {e}"))?;
        if d.abi_encode_params() != init {
            return Err("policy parameters are not canonical; refused".into());
        }
        // an earlier policy refuses these parameters at install
        if !place.shapes_enforced {
            return Err("this mandate pins shape judges, and the policy module it goes to is not known to take them; refused".into());
        }
        // the form exists to carry a judge
        if d.11.is_empty() {
            return Err("policy parameters in the form for shape judges without one; refused".into());
        }
        if !d.10.is_empty() && !place.ids_enforced {
            return Err("this mandate carries limits per token id, and the policy module it goes to is not known to enforce them; refused".into());
        }
        if (d.8 != 0 || !d.9.is_empty()) && !place.trading_enforced {
            return Err("this mandate carries a budget period or trading venues, and the policy module it goes to is not known to enforce them; refused".into());
        }
        if d.8 == 0 && !d.9.is_empty() {
            return Err("this mandate names trading venues and no budget period: an order's charge would never come back, and the policy does not install it; refused".into());
        }
        if !d.7.is_empty() && !payees_enforced {
            return Err("this mandate carries payee lists, and the policy module it goes to is not known to enforce them; refused".into());
        }
        if d.8 != 0 {
            trading = Some((d.8, d.9));
        }
        ids = d.10;
        shapes = d.11;
        (d.0, d.1, d.2, d.3, d.4, d.5, d.6, d.7)
    } else if head == U256::from(11 * 32) {
        let d = PolicyInitIds::abi_decode_params_validate(init).map_err(|e| format!("policy parameters: {e}"))?;
        if d.abi_encode_params() != init {
            return Err("policy parameters are not canonical; refused".into());
        }
        // an earlier policy refuses these parameters at install; a module this build
        // does not know to hold limits per id is not shown as holding them
        if !place.ids_enforced {
            return Err("this mandate carries limits per token id, and the policy module it goes to is not known to enforce them; refused".into());
        }
        // the form exists to carry a limit per id
        if d.10.is_empty() {
            return Err("policy parameters in the form for limits per token id without one; refused".into());
        }
        // a period and venues as in the ten-word form; here there may be neither
        if (d.8 != 0 || !d.9.is_empty()) && !place.trading_enforced {
            return Err("this mandate carries a budget period or trading venues, and the policy module it goes to is not known to enforce them; refused".into());
        }
        if d.8 == 0 && !d.9.is_empty() {
            return Err("this mandate names trading venues and no budget period: an order's charge would never come back, and the policy does not install it; refused".into());
        }
        if !d.7.is_empty() && !payees_enforced {
            return Err("this mandate carries payee lists, and the policy module it goes to is not known to enforce them; refused".into());
        }
        if d.8 != 0 {
            trading = Some((d.8, d.9));
        }
        ids = d.10;
        (d.0, d.1, d.2, d.3, d.4, d.5, d.6, d.7)
    } else if head == U256::from(10 * 32) {
        let d = PolicyInitTrading::abi_decode_params_validate(init).map_err(|e| format!("policy parameters: {e}"))?;
        if d.abi_encode_params() != init {
            return Err("policy parameters are not canonical; refused".into());
        }
        // an earlier policy refuses these parameters at install; a module this build
        // does not know to hold a period and venues is not shown as holding them
        if !place.trading_enforced {
            return Err("this mandate carries a budget period or trading venues, and the policy module it goes to is not known to enforce them; refused".into());
        }
        // the policy installs this form only with a period: with venues, because an
        // order's charge is never given back and the period is what returns it
        if d.8 == 0 {
            return Err(if d.9.is_empty() {
                "policy parameters in the trading form with neither a period nor a venue; refused".into()
            } else {
                "this mandate names trading venues and no budget period: an order's charge would never come back, and the policy does not install it; refused".into()
            });
        }
        // this form may carry payee lists or none; an older module would ignore them
        if !d.7.is_empty() && !payees_enforced {
            return Err("this mandate carries payee lists, and the policy module it goes to is not known to enforce them; refused".into());
        }
        trading = Some((d.8, d.9));
        (d.0, d.1, d.2, d.3, d.4, d.5, d.6, d.7)
    } else if head == U256::from(8 * 32) {
        let d = PolicyInitPayees::abi_decode_params_validate(init).map_err(|e| format!("policy parameters: {e}"))?;
        if d.abi_encode_params() != init {
            return Err("policy parameters are not canonical; refused".into());
        }
        d
    } else {
        let d = PolicyInit::abi_decode_params_validate(init).map_err(|e| format!("policy parameters: {e}"))?;
        if d.abi_encode_params() != init {
            return Err("policy parameters are not canonical; refused".into());
        }
        (d.0, d.1, d.2, d.3, d.4, d.5, d.6, Vec::new())
    };
    if head == U256::from(8 * 32) {
        // an older policy would decode the first seven and ignore the lists:
        // the owner would see payees that nothing enforces
        if !payees_enforced {
            return Err("this mandate carries payee lists, and the policy module it goes to is not known to enforce them; refused".into());
        }
        if payees.is_empty() {
            return Err("policy parameters in the payee form without a payee list; refused".into());
        }
    }
    // a list is a token's, or an id's under its `idAsset` (#514), which needs the id's limit
    let limited = |token: &Address| tokens.iter().any(|t| t.0 == *token) || ids.iter().any(|i| crate::kernel::id_asset(i.0, i.1) == *token);
    for (i, (token, list)) in payees.iter().enumerate() {
        if list.is_empty() || !limited(token) || payees[..i].iter().any(|p| p.0 == *token) {
            return Err("a payee list that is empty, repeated or for a token or token id without a cap; refused".into());
        }
        if list.iter().any(|a| a.is_zero()) || (1..list.len()).any(|j| list[..j].contains(&list[j])) {
            return Err("a payee list with the zero address or the same address twice; refused".into());
        }
    }
    if targets.len() != selectors.len() {
        return Err("policy targets and selectors differ in length; refused".into());
    }
    // A token with a limit is callable through the four functions the
    // limit is checked on. Any other entry on it would move the token
    // past its caps and its payee list: AgentPolicy refuses such a
    // mandate at install, and an earlier AgentPolicy would let the
    // entry through unmetered, so it is refused here for either.
    const METERED: [[u8; 4]; 4] = [[0xa9, 0x05, 0x9c, 0xbb], [0x09, 0x5e, 0xa7, 0xb3], [0x39, 0x50, 0x93, 0x51], [0x23, 0xb8, 0x72, 0xdd]];
    // The same for an ERC-6909 contract with limits per id and its three
    // functions that carry an id and an amount (#186)
    const ID_METERED: [[u8; 4]; 3] = [SELECTOR_ERC6909_TRANSFER, SELECTOR_ERC6909_TRANSFER_FROM, SELECTOR_ERC6909_APPROVE];
    for (i, id) in ids.iter().enumerate() {
        if id.0.is_zero() || ids[..i].iter().any(|other| (other.0, other.1) == (id.0, id.1)) {
            return Err("a limit per token id for the zero address, or two for one id; refused".into());
        }
        if tokens.iter().any(|token| token.0 == id.0) {
            return Err(format!("{} has a token limit and limits per token id in one mandate; refused", name(id.0)));
        }
    }
    for (t, sel) in targets.iter().zip(&selectors) {
        let has_ids = ids.iter().any(|id| id.0 == *t);
        if has_ids && !ID_METERED.contains(&sel.0) {
            return Err(format!(
                "this mandate limits token ids of {} and also allows {} on it; a contract with limits per id may only be called through ERC-6909's transfer, transferFrom and approve, anything else (an operator among them) would move its tokens past the limits; refused",
                name(*t),
                selector_name(sel.0)
            ));
        }
        if !has_ids && ID_METERED.contains(&sel.0) {
            return Err(format!(
                "this mandate allows {} (ERC-6909) on {} but sets no limit per token id for it; AgentPolicy refuses the mandate at install; refused",
                selector_name(sel.0),
                name(*t)
            ));
        }
        // Permit2 at its usual address (the constant AgentPolicy carries): its own
        // `approve` names who may pull a token, and no policy reads that call
        if *t == alloy_primitives::address!("000000000022D473030F116dDEE9F6B43aC78BA3") {
            return Err("this mandate lets the agent call Permit2, through which a token's allowance can be handed to any address, past its limits and payee list; refused".into());
        }
        // ERC-777's authorizeOperator is withdrawn by another function, which
        // AgentPolicy does not pair with it: it refuses the mandate at install,
        // and an earlier AgentPolicy would let the grant stand
        if sel.0 == SELECTOR_AUTHORIZE_OPERATOR {
            return Err(format!(
                "this mandate allows authorizeOperator (ERC-777) on {}: an operator over all the account's tokens there, which no AgentPolicy makes the agent withdraw; AgentPolicy refuses the mandate at install; refused",
                name(*t)
            ));
        }
        // and the mirror: one of the four on a target the mandate sets no limit
        // for is refused at every operation, a mandate that cannot do what it
        // lists; AgentPolicy refuses it at install (#175)
        if METERED.contains(&sel.0) && !tokens.iter().any(|token| token.0 == *t) {
            return Err(format!(
                "this mandate allows {} on {} but sets no limit for it; such an entry is refused at every operation, and AgentPolicy refuses the mandate at install; refused",
                selector_name(sel.0),
                name(*t)
            ));
        }
        if tokens.iter().any(|token| token.0 == *t) && !METERED.contains(&sel.0) {
            return Err(format!(
                "this mandate limits the token {} and also allows {} on it; a limited token may only be called through transfer, transferFrom, approve and increaseAllowance, anything else would move it past its limits; refused",
                name(*t),
                selector_name(sel.0)
            ));
        }
    }
    // The policy keeps a time in 48 bits and an amount in 128; a larger word does not install.
    let secs = |v: U256, what: &str| {
        u64::try_from(v).ok().filter(|t| *t < 1 << 48).ok_or_else(|| format!("{what} does not fit a timestamp; refused"))
    };
    let (until, after) = (secs(until, "validUntil")?, secs(after, "validAfter")?);
    if until == 0 || after >= until {
        return Err("a mandate that is never valid (validUntil is zero, or not after validAfter); refused".into());
    }
    let fits = |v: &U256| *v <= U256::from(u128::MAX);
    if !fits(&max_value) || !fits(&budget) || tokens.iter().any(|t| !fits(&t.1) || !fits(&t.2)) || ids.iter().any(|i| !fits(&i.2) || !fits(&i.3)) {
        return Err("a limit larger than the policy can hold (128 bits); refused".into());
    }
    if targets.is_empty() {
        return Err("a mandate that allows no call; refused".into());
    }
    for (i, token) in tokens.iter().enumerate() {
        if token.0.is_zero() || tokens[..i].iter().any(|t| t.0 == token.0) {
            return Err("a token limit for the zero address, or two for one token; refused".into());
        }
    }
    // The totals of the twenty-one-word form (#470), held to the policy's rules: with a
    // period, since without one each budget is for the mandate's life already; one at
    // least; none below its budget, a smaller budget being the way to say less; and a
    // token's or an id's for one with a limit here, once, and not zero
    // the longer forms may carry none (#514), and the rules hold for any they carry, as the
    // policy holds them from the twenty-one-word form on (AK8-09): the form is not named here
    // again, so a longer one is held without another edit
    if head == U256::from(21 * 32) || !totals.is_none() {
        if trading.is_none() {
            return Err("this mandate sets totals over its life and no budget period: each budget is for its whole life already, and the policy does not install it; refused".into());
        }
        if totals.is_none() {
            return Err("policy parameters in the form for totals without one; refused".into());
        }
        if totals.native != 0 && U256::from(totals.native) < budget {
            return Err("the native total of this mandate is below its native budget, and the policy does not install it; refused".into());
        }
        for (i, (token, total)) in totals.tokens.iter().enumerate() {
            let Some(limit) = tokens.iter().find(|t| t.0 == *token) else {
                return Err(format!("this mandate sets a total for {} and no limit for it, and the policy does not install it; refused", name(*token)));
            };
            if *total == 0 || totals.tokens[..i].iter().any(|t| t.0 == *token) {
                return Err(format!("this mandate sets a total of zero for {}, or two totals for it, and the policy does not install it; refused", name(*token)));
            }
            if U256::from(*total) < limit.2 {
                return Err(format!("the total of {} in this mandate is below its budget, and the policy does not install it; refused", name(*token)));
            }
        }
        for (i, (token, id, total)) in totals.ids.iter().enumerate() {
            let Some(limit) = ids.iter().find(|l| (l.0, l.1) == (*token, *id)) else {
                return Err(format!("this mandate sets a total for {} id {id} and no limit for it, and the policy does not install it; refused", name(*token)));
            };
            if *total == 0 || totals.ids[..i].iter().any(|t| (t.0, t.1) == (*token, *id)) {
                return Err(format!("this mandate sets a total of zero for {} id {id}, or two totals for it, and the policy does not install it; refused", name(*token)));
            }
            if U256::from(*total) < limit.3 {
                return Err(format!("the total of {} id {id} in this mandate is below its budget, and the policy does not install it; refused", name(*token)));
            }
        }
    }
    // The paymasters of the twenty-three-word form (#514), held to the policy's rules: one to
    // four, each once, none the zero address, the account or the policy; a sponsor with no
    // token and no price, or a token with a limit here and a price; for a token with a payee
    // list, the paymaster on it, the bill being a payment to it
    if head == U256::from(23 * 32) {
        if paymasters.is_empty() || paymasters.len() > 4 {
            return Err("policy parameters in the form for paymasters with none, or more than four; refused".into());
        }
        for (i, (pm, token, price)) in paymasters.iter().enumerate() {
            if pm.is_zero() || *pm == place.account || *pm == place.policy || paymasters[..i].iter().any(|p| p.0 == *pm) {
                return Err(format!("a paymaster that is the zero address, the account, the policy, or named twice ({}); refused", name(*pm)));
            }
            if token.is_zero() != (*price == 0) {
                return Err(format!("the paymaster {} has a token without a price, or a price without a token; refused", name(*pm)));
            }
            if !token.is_zero() && !tokens.iter().any(|t| t.0 == *token) {
                return Err(format!("the paymaster {} bills {}, which this mandate does not limit; refused", name(*pm), name(*token)));
            }
            if payees.iter().any(|(t, list)| t == token && !list.contains(pm)) {
                return Err(format!(
                    "the paymaster {} bills {}, whose payee list does not name it: its bill is a payment to it; refused",
                    name(*pm),
                    name(*token)
                ));
            }
        }
    }
    // What the agent must never reach: the account (it could grant itself access or act as
    // root), its EntryPoint (the account's deposit), and the policy beyond its own entries:
    // the two of x402, and `orderRegister` and `venueReclaim` on a policy that holds venues.
    // One that holds venues and is from before `venueReclaim` refuses the install itself.
    let mut x402 = vec![
        alloy_primitives::keccak256("x402Authorize(address,address,address,uint256,uint256,uint256,bytes32)"),
        alloy_primitives::keccak256("x402Reclaim(bytes32,address,address,uint256,uint256,uint256,bytes32)"),
    ];
    if place.trading_enforced {
        x402.push(alloy_primitives::keccak256("orderRegister(address,bytes,bytes)"));
        x402.push(alloy_primitives::keccak256("venueReclaim(bytes32,address,bytes)"));
    }
    for (t, sel) in targets.iter().zip(&selectors) {
        if *t == place.account || *t == place.entry_point {
            return Err("this mandate lets the agent call the account itself or its EntryPoint; refused".into());
        }
        if *t == place.policy && !x402.iter().any(|s| s[..4] == sel.0) {
            return Err("this mandate lets the agent call the policy outside its x402 and order entries; refused".into());
        }
    }
    // On a policy that takes shape judges, a Safe transaction or a batch is
    // never a plain call: without a judge the policy refuses the mandate
    if place.shapes_enforced && shapes.is_empty() && selectors.iter().any(|s| s.0 == SELECTOR_SAFE_EXEC || s.0 == SELECTOR_MULTI_SEND) {
        return Err("this mandate lists a Safe transaction or a batch without the shape judge that reads it, and the policy does not install it; refused".into());
    }
    Ok(MandateTerms {
        allow: targets.into_iter().zip(selectors).collect(),
        max_value,
        budget,
        valid_until: until,
        valid_after: after,
        tokens,
        payees,
        trading,
        ids,
        shapes,
        native_face,
        carry,
        totals,
        max_fee_per_gas,
        paymasters,
    })
}

/// Where the chain's gas token has a payee list in the mandate (#283, item
/// 4): the list holds what the token's limit meters, and not the gas, which
/// the same balance pays to whoever bundles the operation, within the native
/// budget. Empty where the token has no list.
fn gas_beyond_payees(payees: &[(Address, Vec<Address>)], token: Address) -> &'static str {
    if payees.iter().any(|p| p.0 == token) {
        ". The payee list for that token holds its transfers, approvals and x402 payments only: the gas is paid from the same balance to whoever bundles the operation, within the native budget above, and no payee list holds that"
    } else {
        ""
    }
}

/// The fourteen-word form split into the twelve-word encoding and the face:
/// the face's two words taken out after the twelfth head word, and each offset
/// of a dynamic parameter 64 bytes back. `None` where the words are not in
/// that shape: the address word with high bits, the decimals past a byte, an
/// offset that does not point past the head.
fn without_face(init: &[u8]) -> Option<(Vec<u8>, (Address, u8))> {
    if init.len() < 448 {
        return None;
    }
    // the address word's twelve high bytes empty, the decimals within a byte
    let decimals = U256::from_be_slice(&init[416..448]);
    if init[384..396] != [0u8; 12] || decimals > U256::from(u8::MAX) {
        return None;
    }
    let face = (Address::from_slice(&init[396..416]), u8::try_from(decimals).ok()?);
    let mut twelve = Vec::with_capacity(init.len().checked_sub(64)?);
    for (i, word) in init[..384].chunks(32).enumerate() {
        let w = U256::from_be_slice(word);
        let w = if crate::kernel::TWELVE_OFFSETS.contains(&i) { w.checked_sub(U256::from(64))? } else { w };
        twelve.extend_from_slice(&w.to_be_bytes::<32>());
    }
    twelve.extend_from_slice(&init[448..]);
    Some((twelve, face))
}

/// What `without_carry` gives: the twelve-word encoding, the face, the predecessor.
type CarrySplit = (Vec<u8>, Option<(Address, u8)>, crate::kernel::Carry);

/// The eighteen-word form split into the twelve-word encoding, the face and
/// the predecessor (#287): their six words taken out after the twelfth head
/// word, and each offset of a dynamic parameter 192 bytes back. The face is
/// `None` where both its words are zero. `None` where the words are not in
/// that shape: an address word with high bits, the decimals past a byte, the
/// epoch past 32 bits, an offset that does not point past the head. The
/// twenty-one-word form likewise, `head` its 672 bytes (#470): its three
/// words after the eighteen are taken out too, each offset 288 bytes back,
/// and the totals' lists stay after the twelve's tails, where the decoder of
/// the twelve does not read.
fn without_carry(init: &[u8], head: usize) -> Option<CarrySplit> {
    if init.len() < head {
        return None;
    }
    let extra = U256::from(head.checked_sub(384)?);
    let decimals = U256::from_be_slice(&init[416..448]);
    let epoch = U256::from_be_slice(&init[544..576]);
    if init[384..396] != [0u8; 12] || decimals > U256::from(u8::MAX) || init[448..460] != [0u8; 12] || epoch > U256::from(u32::MAX) {
        return None;
    }
    let face = (Address::from_slice(&init[396..416]), u8::try_from(decimals).ok()?);
    let face = (!face.0.is_zero() || face.1 != 0).then_some(face);
    let predecessor = crate::kernel::Carry {
        policy: Address::from_slice(&init[460..480]),
        code_hash: B256::from_slice(&init[480..512]),
        id: B256::from_slice(&init[512..544]),
        epoch: u32::try_from(epoch).ok()?,
    };
    let mut twelve = Vec::with_capacity(init.len().checked_sub(192)?);
    for (i, word) in init[..384].chunks(32).enumerate() {
        let w = U256::from_be_slice(word);
        let w = if crate::kernel::TWELVE_OFFSETS.contains(&i) { w.checked_sub(extra)? } else { w };
        twelve.extend_from_slice(&w.to_be_bytes::<32>());
    }
    twelve.extend_from_slice(&init[head..]);
    Some((twelve, face, predecessor))
}

/// A permission id as the policy keys it: the Kernel id of four bytes,
/// right-padded, shown as those four; any other value whole.
fn permission_id_text(id: B256) -> String {
    if id[4..] == [0u8; 28] {
        format!("0x{}", hex(&id[..4]))
    } else {
        format!("{id}")
    }
}

/// Kernel's `PermissionEnableDataFormat` as `permission_data` builds it:
/// policies first, the signer last; each entry `flag(2) ‖ module(20) ‖ init`.
fn permission_rows(b: &mut Builder<'_>, s: usize, vdata: &[u8], acct: &EnrolledAccount, id: FixedBytes<4>) -> Result<(), String> {
    let (policies, signer) = permission_entries(vdata)?;
    // one mandate per operation: no command of this project installs two, and the comparison
    // with the mandate it replaces is of one (#514, item 2)
    if b.mandate_record.is_some() {
        return Err("an operation that installs two permissions; refused: no command of this project makes one, and the review compares one mandate with the one it replaces".into());
    }
    // what the phone keeps of this mandate once it is signed (#514, item 2): the
    // policy is filled in below, from the first entry
    b.mandate_record = Some(MandateRecord {
        chain_id: b.chain_id,
        account: acct.account,
        policy: Address::ZERO,
        permission_id: B256::right_padding_from(id.as_slice()),
        epoch: b.epoch_hint,
        permission_data: Bytes::copy_from_slice(vdata),
    });
    let mut installs: Option<(Option<crate::kernel::Carry>, MandateTerms)> = None;
    // the module the build can read, or expert mode: the mandate rows are this build's reading
    // of init data that the module interprets its own way
    let module_known = |b: &mut Builder<'_>, what: &str, module: Address| -> Result<(), String> {
        b.not_withdrawn(&format!("{what} module"), module)?;
        let readable = if what == "policy" { &b.facts.policy_modules } else { &b.facts.signer_modules };
        if readable.contains(&module) {
            return Ok(());
        }
        if !acct.expert_mode {
            return Err(format!(
                "{what} module {} is not known to this build, so the mandate shown could mean anything there (expert mode is off)",
                module.to_checksum(None)
            ));
        }
        b.bold(s, format!("Unknown {what} module"), format!("{} — this build cannot read what it enforces", module.to_checksum(None)));
        b.warnings.push(format!("{what} module {} is not known to this build", module.to_checksum(None)));
        Ok(())
    };
    let mut seen_modules: Vec<Address> = Vec::new();
    for p in policies {
        if p.len() < 22 {
            return Err("a policy entry shorter than flag ‖ module; refused".into());
        }
        // Kernel's PassFlag: a set bit skips the policy for user operations or the signature
        if p[..2] != [0, 0] {
            return Err(format!("a policy entry with flag 0x{}; a permission that skips its policy is refused", hex(&p[..2])));
        }
        let module = Address::from_slice(&p[2..22]);
        // Kernel installs each entry under the one permission id, and a policy holds one
        // mandate per id: the second install of the same module reverts, and with it the
        // whole operation. Two mandates on the screen would be a screen that does not come true.
        if seen_modules.contains(&module) {
            return Err(format!("the policy module {} appears twice in one permission, which does not install; refused", module.to_checksum(None)));
        }
        seen_modules.push(module);
        if let Some(r) = b.mandate_record.as_mut().filter(|r| r.policy.is_zero()) {
            r.policy = module;
        }
        b.row(s, "Policy module", b.name(module));
        module_known(b, "policy", module)?;
        let terms = {
            let place = MandatePlace {
                account: acct.account,
                entry_point: acct.entry_point,
                policy: module,
                payees_enforced: b.facts.payee_policy_modules.contains(&module),
                trading_enforced: b.facts.trading_policy_modules.contains(&module),
                ids_enforced: b.facts.id_policy_modules.contains(&module),
                shapes_enforced: b.facts.shape_policy_modules.contains(&module),
                face_enforced: b.facts.face_policy_modules.contains(&module),
                carry_enforced: b.facts.carry_policy_modules.contains_key(&module),
            };
            let b = &*b;
            mandate_terms(&p[22..], &place, &|a| b.name(a))?
        };
        // What installs and never validates (#568): the policy cuts an operation's window to the
        // period's first and last second and refuses one whose first second is its last, so a
        // period of one second has none. Refused here, where a mandate is installed, and not in
        // `mandate_terms`, which also reads the mandates already on chain
        if matches!(terms.trading, Some((1, _))) {
            return Err("this mandate's budget period is one second: the policy takes an operation only in a window of two seconds or more, so the mandate would install and never be used; refused".into());
        }
        if installs.is_none() {
            installs = Some((terms.carry, terms.clone()));
        }
        let MandateTerms {
            allow,
            max_value,
            budget,
            valid_until: until,
            valid_after: after,
            tokens,
            payees,
            trading,
            ids,
            shapes,
            native_face,
            carry,
            totals,
            max_fee_per_gas,
            paymasters,
        } = terms;
        // an earlier policy refuses the twenty-one-word form at install (#470)
        if !totals.is_none() && !b.facts.total_policy_modules.contains(&module) {
            return Err("this mandate sets totals over its life, and the policy module it goes to is not known to take them; refused".into());
        }
        // and the twenty-two-word form (#514)
        if max_fee_per_gas != 0 && !b.facts.gas_policy_modules.contains(&module) {
            return Err("this mandate sets a ceiling on the price per gas, and the policy module it goes to is not known to take one; refused".into());
        }
        let (targets, selectors): (Vec<Address>, Vec<FixedBytes<4>>) = allow.into_iter().unzip();
        // A module's install hooks on any target, and a module that holds a key of this
        // account under any function: through them the account's own modules would take a
        // new key or lose theirs. AgentPolicy refuses both at install, and an earlier
        // AgentPolicy would let them through, so they are refused here for either
        for (t, sel) in targets.iter().zip(&selectors) {
            if sel.0 == SELECTOR_MODULE_ON_INSTALL || sel.0 == SELECTOR_MODULE_ON_UNINSTALL {
                return Err(format!(
                    "this mandate allows {} on {}: a module's install hook, through which the account's own modules would take a new key or lose theirs; refused",
                    selector_name(sel.0),
                    b.name(*t)
                ));
            }
            let holds_a_key = Some(*t) == acct.validator
                || b.facts.validator_modules.contains(t)
                || b.facts.recovery_validators.contains(t)
                || b.facts.signer_modules.contains(t);
            if holds_a_key {
                return Err(format!("this mandate lets the agent call {}, a module that holds a key of this account; refused", b.name(*t)));
            }
        }
        for (t, sel) in targets.iter().zip(&selectors) {
            // with a judge, a batch is never the agent's own call, and a Safe
            // transaction is judged by the calls inside it: the row says so
            let how = match (shapes.is_empty(), sel.0) {
                (false, SELECTOR_MULTI_SEND) => " (only inside a Safe transaction, each leg read by its judge and held to this mandate)",
                (false, SELECTOR_SAFE_EXEC) => " (each call inside read by its judge and held to this mandate)",
                _ => "",
            };
            b.row(s, "Allow", format!("{} · {}{how}", b.name(*t), selector_name(sel.0)));
            if let Some(what) = operator_grant(sel.0) {
                b.bold(s, "Operator grant", format!("{} · {what}", b.name(*t)));
            }
        }
        shape_rows(b, s, &shapes, &selectors)?;
        let native = b.facts.native_symbol().to_string();
        b.row(s, "Max value per operation", format!("{} {native}", format_ether(max_value)));
        b.row(s, "Budget", format!("{} {native}", format_ether(budget)));
        if budget.is_zero() {
            zero_budget_row(b, s, b.facts.gas_policy_modules.contains(&module), &paymasters, native_face.map(|f| f.0));
        }
        if totals.native != 0 {
            b.row(s, "Total", format!("{} {native} over the mandate's whole life, across its periods", format_ether(U256::from(totals.native))));
        }
        if let Some((face, decimals)) = native_face {
            // One budget: the face's movements count against the native limits.
            // Only the token this build knows as the chain's native face, at its
            // decimals: any other would add a limit the owner does not mean
            let Some(token) = b.facts.native.as_ref().and_then(|n| n.token).filter(|t| *t == face) else {
                return Err(format!(
                    "this mandate counts {} as the native token's ERC-20 face, and this build knows no such face on this chain or another one; refused",
                    face.to_checksum(None)
                ));
            };
            if b.facts.tokens.get(&face).is_some_and(|t| t.decimals != decimals) {
                return Err(format!("this mandate scales the native token's ERC-20 face from {decimals} decimals, which is not what this build knows; refused"));
            }
            b.bold(
                s,
                "One budget",
                format!(
                    "{native} is this chain's gas token and also the token {}: what that token's limit charges (transfers, approvals, x402 payments, orders) counts against the two limits above as well, with the value sent and the gas, so the budget above bounds all of it together{}",
                    token.to_checksum(None),
                    gas_beyond_payees(&payees, token)
                ),
            );
        } else if let Some(token) = b.facts.native.as_ref().and_then(|n| n.token) {
            // one balance behind two doors: the owner sees that each limit holds its own door only
            b.bold(
                s,
                "One balance",
                format!(
                    "{native} is this chain's gas token and also the token {}: the two limits above hold what is sent as value and what is paid for gas, that token's own limit holds its transfers and approvals, and all of them spend the same balance{}",
                    token.to_checksum(None),
                    gas_beyond_payees(&payees, token)
                ),
            );
        }
        if let Some(c) = carry {
            // Only a policy this build knows to answer for an ended
            // installation's counts: the install asks it for them, and an
            // answer can only refuse more, but the screen names where it came from
            let Some(known) = b.facts.carry_policy_modules.get(&c.policy).copied() else {
                return Err(format!(
                    "this mandate continues an installation on {}, which this build does not know as a policy that answers for its spent amounts; refused",
                    c.policy.to_checksum(None)
                ));
            };
            // The code the owner pins by signing (#304): the policy refuses the
            // install for any other, and the screen says so first
            let code = match known {
                Some(hash) if hash != c.code_hash => {
                    return Err(format!(
                        "this mandate pins the code hash {} for the policy {} it continues, whose code this build knows as {hash}: the policy would refuse the install; refused",
                        c.code_hash,
                        c.policy.to_checksum(None)
                    ));
                }
                Some(_) => format!("code hash {}, the one this build knows", c.code_hash),
                None => format!("code hash {}, not checked: a development build on the local test chain", c.code_hash),
            };
            b.row(
                s,
                "Continues",
                format!(
                    "permission {} on {} ({code}), its installation {}, which must have ended (uninstalled before this install, as a rotation does): this mandate starts from what that one spent, the native budget and each token and token id limited here, where the budgets renew alike (and for the native budget, where the native token's ERC-20 face is the same); otherwise from zero. Each count is cut to its budget here",
                    permission_id_text(c.id),
                    b.name(c.policy),
                    c.epoch
                ),
            );
            // a rotation off a withdrawn policy is the remedy and is not refused: the screen says
            // whose count the new mandate starts from
            b.withdrawn_met(s, "this mandate continues the counts kept by", c.policy);
            // The guardian and the pauses (#846): the policy reads them itself where both instances
            // hold that code, and starts the mandate with neither otherwise. The phone reads neither
            // installation, so the row says what the install does and what would change it
            if b.facts.brake_policy_modules.contains(&module) && b.facts.brake_policy_modules.contains(&c.policy) {
                b.row(
                    s,
                    "Guardian and pauses continue",
                    "this mandate starts with that installation's guardian, if it had one, and with each pause that installation had of a shape judge or a venue this mandate pins too, paused by whoever had paused it: the policy reads them from its own record, and no rotation lifts one. Only a `setGuardian` or a `pause` shown below in this operation changes that",
                );
            } else {
                b.row(
                    s,
                    "Guardian and pauses",
                    "not continued by the policy: this mandate starts with no guardian and nothing paused, whatever that installation had. Only a `setGuardian` or a `pause` shown below in this operation gives it either",
                );
            }
            // a total is of the mandate's life: carried under any period, and from zero after none (#470);
            // the phone does not read the predecessor's period, so the row says both cases (#487)
            if !totals.is_none() {
                b.row(
                    s,
                    "Totals continue",
                    "each total here starts from what that installation spent of its own total, where it kept one, and from zero where it kept none: what was spent before a total existed is not counted. A total is of the mandate's life, so it continues also where that installation's budgets renewed by another period, where each budget per period here starts from zero. Where that count is at or above a total here, the mandate installs and refuses every charge to that total",
                );
            }
        }
        if let Some((period, _)) = &trading {
            b.row(s, "Budgets renew", period_text(*period));
            if let Some((n, bound)) = bound_text(b.now.max(after), until, *period) {
                let within = total_bounds(b, n, budget, &tokens, &ids, &totals, carry.is_some());
                b.row(s, "At most in all", format!("{bound}{within}"));
            }
        }
        b.row(s, "Valid from", if after == 0 { "now".to_string() } else { format!("{} UTC ({after})", utc(after)) });
        b.row(s, "Valid until", format!("{} UTC ({until})", utc(until)));
        // The paymasters the mandate accepts (#514): on a module that holds the form, none
        // means the account pays its own gas; an earlier module accepts any but the account.
        // A list goes with a ceiling, which a module not known to hold the form refused above
        if b.facts.gas_policy_modules.contains(&module) {
            if paymasters.is_empty() {
                let own = if budget.is_zero() { "" } else { "the account pays its own gas, and " };
                b.row(s, "Paymaster", format!("none: {own}an operation through a paymaster is refused"));
            }
            for (pm, token, price) in &paymasters {
                let budget = tokens.iter().find(|t| t.0 == *token).map(|t| t.2).unwrap_or_default();
                b.paymasters.push((*pm, *token, budget));
                if token.is_zero() {
                    b.row(
                        s,
                        "Paymaster",
                        format!(
                            "{}: a sponsor, for which this mandate charges nothing. It could still take a token the account gives it an allowance of, so an allowance to it in this operation is refused",
                            b.name(*pm)
                        ),
                    );
                } else {
                    let native = b.facts.native_symbol().to_string();
                    b.row(
                        s,
                        "Paymaster",
                        format!(
                            "{}: bills {} for gas. Each operation through it is charged, to that token's cap, budget and total, the most its gas can cost at {} per {native}; what it takes beyond that charge is bounded by the allowance the owner gives it",
                            b.name(*pm),
                            b.name(*token),
                            b.token_amount(*token, U256::from(*price))
                        ),
                    );
                }
            }
        }
        // The ceiling on the price per gas (#514): the most an operation may offer
        if max_fee_per_gas != 0 {
            b.row(
                s,
                "Gas price",
                format!(
                    "at most {} gwei per gas ({max_fee_per_gas} wei): an operation offering more is refused, and the gas the account pays itself is counted at the operation's own price",
                    format_units(U256::from(max_fee_per_gas), 9)
                ),
            );
        } else {
            b.row(s, "Gas price", "no ceiling: an operation may offer any price per gas, and the native budget bounds what the account pays itself");
        }
        // `transfer` or `transferFrom` of a token on the allow-list: the agent names the recipient (#514)
        let transfer_of = |token: Address| {
            targets.iter().zip(&selectors).find(|(t, s)| **t == token && [SELECTOR_ERC20_TRANSFER, SELECTOR_ERC20_TRANSFER_FROM].contains(&s.0)).map(|(_, s)| s.0)
        };
        for (token, max, budget, domain) in &tokens {
            let known = b.facts.tokens.get(token);
            let caps = match known {
                Some(t) => format!(
                    "max {} {sym} per operation, budget {} {sym}",
                    format_units(*max, t.decimals),
                    format_units(*budget, t.decimals),
                    sym = t.symbol
                ),
                None => format!("max {max} per operation, budget {budget} (raw units, unverified decimals)"),
            };
            let x402 = match (domain.is_zero(), known) {
                (true, _) => String::new(),
                // the policy checks payment signatures against this domain: for a token the
                // build knows it must be that token's own, or the cap would guard another contract
                (false, Some(t)) if t.domain == *domain => ", x402 payments allowed (the token's own signing domain)".to_string(),
                (false, Some(t)) => {
                    return Err(format!("the x402 signing domain in this mandate is not {}'s own; refused", t.symbol));
                }
                // the domain decides whose tokens a payment moves, not the address above it: under a
                // known token's domain the agent pays in that one, past what this screen would say
                (false, None) => match b.facts.tokens.values().find(|t| t.domain == *domain) {
                    Some(t) => {
                        return Err(format!(
                            "the x402 signing domain of {} in this mandate is {}'s: the agent would pay in {}, under limits shown for another token; refused",
                            b.name(*token),
                            t.symbol,
                            t.symbol
                        ));
                    }
                    None => ", x402 payments allowed".to_string(),
                },
            };
            b.row(s, "Token cap", format!("{}: {caps}{x402}", b.name(*token)));
            if known.is_none() && !domain.is_zero() {
                b.bold(
                    s,
                    "x402 signing domain",
                    format!("{domain} for {}: this build knows neither, and the domain decides which token a payment moves", token.to_checksum(None)),
                );
                b.warnings.push(format!("the x402 signing domain of the token {} is not known to this build: a payment moves the token the domain belongs to", token.to_checksum(None)));
            }
            if let Some((_, total)) = totals.tokens.iter().find(|t| t.0 == *token) {
                b.row(
                    s,
                    "Token total",
                    format!("{}: {} over the mandate's whole life, across its periods", b.name(*token), b.token_amount(*token, U256::from(*total))),
                );
            }
            match payees.iter().find(|p| p.0 == *token) {
                Some((_, list)) => {
                    for payee in list {
                        b.row(s, "Token payee", format!("{}: only to {}", b.name(*token), b.name(*payee)));
                    }
                }
                // No payee list (#214). An open list, under which the agent picks who
                // is paid, is refused (#514): a mandate names its payees, or pays the
                // token to nobody. `transfer` or `transferFrom` of the token on the
                // allow-list is called with the recipient the agent chooses.
                None if transfer_of(*token).is_some() => {
                    return Err(format!(
                        "this mandate lets the agent call {} on {} without a payee list: the agent would pick who gets it; a mandate names the token's payees, or pays it to nobody; refused",
                        selector_name(transfer_of(*token).unwrap_or_default()),
                        b.name(*token)
                    ));
                }
                // No function of the token, but a signing domain: the agent signs an
                // x402 payment to the seller the server names, and without a list the
                // policy binds no recipient for it.
                None if !domain.is_zero() => {
                    return Err(format!(
                        "this mandate lets the agent pay x402 in {} without a payee list: the agent would pay any seller a server names; a mandate lists the sellers; refused",
                        b.name(*token)
                    ));
                }
                // Neither, with the token's `approve` or `increaseAllowance`: "none". The
                // agent names no recipient; an allowance it gives is withdrawn in the same
                // operation, so only what that operation calls can take the token.
                None if targets.contains(token) => b.row(
                    s,
                    "Token payee",
                    format!(
                        "{}: none — paid to nobody: the mandate lists no transfer of this token and no x402 payment in it. The agent may approve it to a spender for one operation only, withdrawn in that operation, so that only what the operation calls can take it, within the cap",
                        b.name(*token)
                    ),
                ),
                // Neither: "none", paid to nobody. The agent has no recipient to pick:
                // the cap bounds what a venue takes, and an order pays only the
                // account, through the spender the owner approved.
                None => b.row(
                    s,
                    "Token payee",
                    format!(
                        "{}: none — paid to nobody: the mandate lists no function of this token and no x402 payment in it, so the agent cannot transfer or approve it, and the cap bounds what a venue takes",
                        b.name(*token)
                    ),
                ),
            }
        }
        // A payee list for an id, under its `idAsset` (#514): an earlier policy refuses it at install
        if ids.iter().any(|i| payees.iter().any(|p| p.0 == crate::kernel::id_asset(i.0, i.1))) && !b.facts.id_payee_policy_modules.contains(&module) {
            return Err("this mandate gives a token id a payee list, and the policy module it goes to is not known to take one; refused".into());
        }
        // Limits per id of an ERC-6909 contract. The amounts are raw: this build
        // knows no decimals of an id.
        for (token, id, max, budget) in &ids {
            b.row(s, "Token id cap", format!("{} id {id}: max {max} per operation, budget {budget} (raw units, unverified decimals)", b.name(*token)));
            if let Some((_, _, total)) = totals.ids.iter().find(|t| (t.0, t.1) == (*token, *id)) {
                b.row(
                    s,
                    "Token id total",
                    format!("{} id {id}: {total} over the mandate's whole life, across its periods (raw units, unverified decimals)", b.name(*token)),
                );
            }
        }
        // Who each id may be paid to, as a token (#514): a list, or nobody. ERC-6909's
        // `transfer` or `transferFrom` of its contract on the allow-list is called with the
        // receiver the agent chooses, so an id without a list beside either is refused
        let id_transfer_of = |token: Address| {
            targets.iter().zip(&selectors).find(|(t, s)| **t == token && [SELECTOR_ERC6909_TRANSFER, SELECTOR_ERC6909_TRANSFER_FROM].contains(&s.0)).map(|(_, s)| s.0)
        };
        for (token, id, _, _) in &ids {
            match payees.iter().find(|p| p.0 == crate::kernel::id_asset(*token, *id)) {
                Some((_, list)) => {
                    for payee in list {
                        b.row(s, "Token id payee", format!("{} id {id}: only to {}", b.name(*token), b.name(*payee)));
                    }
                }
                None if id_transfer_of(*token).is_some() => {
                    return Err(format!(
                        "this mandate lets the agent call {} on {} without a payee list for id {id}: the agent would pick who gets it; a mandate names an id's payees, or pays it to nobody; refused",
                        selector_name(id_transfer_of(*token).unwrap_or_default()),
                        b.name(*token)
                    ));
                }
                None => b.row(
                    s,
                    "Token id payee",
                    format!(
                        "{} id {id}: none — paid to nobody: the mandate lists no transfer of its contract. The agent may approve it to a spender for one operation only, withdrawn in that operation, within the cap",
                        b.name(*token)
                    ),
                ),
            }
        }
        // A venue's own contract, its decoder or its spender is no target under any
        // mandate, with venues of its own or without: at the venue an order can be
        // signed past the decoder, and the spender holds the owner's allowance.
        for t in &targets {
            if let Some((_, v)) = b.facts.venues.iter().find(|(d, v)| *d == t || v.place == *t) {
                return Err(format!("this mandate lets the agent call {}'s own contract, {}; refused", v.name, v.kind.past_its_terms()));
            }
            if let Some(v) = b.facts.venues.values().find(|v| v.spender == *t) {
                return Err(format!(
                    "this mandate lets the agent call {}'s spender, which holds this account's allowance for {} there; refused",
                    v.name,
                    v.kind.noun()
                ));
            }
        }
        if let Some((_, venues)) = &trading {
            let capped: Vec<(Address, U256)> = tokens.iter().map(|t| (t.0, t.2)).collect();
            let per_op: Vec<(Address, U256)> = tokens.iter().map(|t| (t.0, t.1)).collect();
            let listed: Vec<Address> = payees.iter().map(|p| p.0).collect();
            // whether the agent may ask a venue for a refund through the policy, which then gives the charge back
            let refunds = targets.iter().zip(&selectors).any(|(t, sel)| *t == module && sel.0 == SELECTOR_VENUE_RECLAIM);
            venue_rows(b, s, (venues, refunds), &targets, &capped, &per_op, &listed)?;
        }
    }
    if signer.len() < 22 {
        return Err("a signer entry shorter than flag ‖ module; refused".into());
    }
    if signer[..2] != [0, 0] {
        return Err(format!("a signer entry with flag 0x{}; a permission that skips its signature is refused", hex(&signer[..2])));
    }
    let module = Address::from_slice(&signer[2..22]);
    b.row(s, "Signer module", b.name(module));
    module_known(b, "signer", module)?;
    let pk = decode_pubkey(&signer[22..]).ok_or("signer data is not a P-256 key; refused")?;
    b.row(s, "Agent key", fingerprint(&pk));
    if let Some((carry, terms)) = installs {
        let policy = b.mandate_record.as_ref().map_or(Address::ZERO, |r| r.policy);
        b.installs = Some((carry, Installed { policy, signer: module, key: fingerprint(&pk), terms }));
    }
    Ok(())
}

/// A permission's validation data split as Kernel reads it: the policy
/// entries, then the signer entry, each `flag ‖ module ‖ data`.
fn permission_entries(vdata: &[u8]) -> Result<(Vec<Bytes>, Bytes), String> {
    let entries = Vec::<Bytes>::abi_decode_validate(vdata).map_err(|e| format!("permission data: {e}"))?;
    if entries.abi_encode() != vdata {
        return Err("permission data is not canonical; refused".into());
    }
    if entries.len() < 2 {
        return Err("permission data without a policy and a signer; refused".into());
    }
    let (signer, policies) = entries.split_last().expect("at least two");
    Ok((policies.to_vec(), signer.clone()))
}

/// A mandate as installed: its policy and signer modules, the agent key's
/// fingerprint and its terms.
struct Installed {
    policy: Address,
    signer: Address,
    key: String,
    terms: MandateTerms,
}

/// The section "Against the mandate it replaces" (#514, item 2). The phone
/// has no chain to read the old mandate from, and takes nothing of it from
/// the laptop: what it has is its own record of the mandates it signed. An
/// operation that ends a permission and installs one is a rotation, whatever
/// the laptop says; the ended permission's record is looked up, the one of
/// the installation the new mandate carries where it carries one, else the
/// newest this phone signed under that id. What loosens is marked and asks
/// the second confirmation, what tightens is listed, what is unchanged is
/// counted. No record, another installation than the one carried, a later
/// signing than the one named, and a rotation that carries no counts are
/// marked too: one tap only where the record is the one named and nothing
/// loosens or changes. The records come in the order the app signed them,
/// and "the newest" is the last of them: the laptop's epoch hint picks a
/// record and decides nothing else.
fn replaces_rows(b: &mut Builder<'_>, acct: &EnrolledAccount, id: B256, carry: Option<&crate::kernel::Carry>, new: &Installed) {
    let s = b.section("Against the mandate it replaces");
    match carry {
        Some(c) => b.row(s, "Replaces", format!("permission {}, installation {} on {}", permission_id_text(id), c.epoch, b.name(c.policy))),
        None => b.row(s, "Replaces", format!("permission {}, ended in this operation", permission_id_text(id))),
    }
    let mine: Vec<&MandateRecord> = b
        .records
        .iter()
        .filter(|r| r.chain_id == b.chain_id && r.account == acct.account && r.permission_id == id && carry.is_none_or(|c| r.policy == c.policy))
        .collect();
    if mine.is_empty() {
        b.bold(
            s,
            "Not one this phone signed",
            "this phone has no record of the mandate it replaces; nothing is compared, and the new mandate is reviewed whole, above",
        );
        return;
    }
    // the record of the installation the carry names, the last signed under that number; else the
    // last this phone signed under that id. A named record that is not the last signed, with other
    // terms than the last, is said: the hint picked it, and the hint is the laptop's
    let last = mine.len().saturating_sub(1);
    // the bold row that makes the baseline uncertain, named by the last row (AK8-03, #586)
    let mut uncertain: Option<&str> = None;
    let at = match carry {
        Some(c) => match mine.iter().rposition(|r| r.epoch == Some(c.epoch)) {
            Some(i) => {
                // A record is of a signature, not of an inclusion: a mandate signed for that
                // installation and never installed leaves one too. Where this phone signed
                // more than one set of terms for the installation named, the chain holds one
                // of them at most and this phone cannot tell which: said, and the owner taps
                // twice, whatever the comparison with the last of them shows (AK8-03)
                let differing = mine.iter().filter(|r| r.epoch == Some(c.epoch) && r.permission_data != mine[i].permission_data).count();
                if differing != 0 {
                    uncertain = Some("Signed more than once");
                    b.bold(
                        s,
                        "Signed more than once",
                        format!(
                            "this phone signed {} mandate(s) with other terms for installation {}, and the chain holds one of them at most, which this phone cannot tell; compared with the last signed, and the one installed may have allowed less",
                            differing, c.epoch
                        ),
                    );
                }
                if i != last && mine[i].permission_data != mine[last].permission_data {
                    b.bold(
                        s,
                        "Not the last signed",
                        format!("this phone signed another mandate for that permission after installation {}, which the rotation names; compared with the one named", c.epoch),
                    );
                }
                i
            }
            None => {
                // the named installation is not on record: the last signed is compared, and it may
                // not be the one installed, as where this phone signed more than once (#586)
                uncertain = Some("Installation differs");
                let recorded = mine[last].epoch.map_or("an installation the laptop gave no number for".to_string(), |e| format!("installation {e}"));
                b.bold(
                    s,
                    "Installation differs",
                    format!("this phone's last record of that permission is of {recorded}, and the rotation names installation {}; compared with that record", c.epoch),
                );
                last
            }
        },
        None => {
            // no installation named: the last signed is compared, and where this phone signed
            // other terms under the id too, the chain holds one of them at most (AK8-03)
            let differing = mine.iter().filter(|r| r.permission_data != mine[last].permission_data).count();
            if differing != 0 {
                uncertain = Some("Signed more than once");
                b.bold(
                    s,
                    "Signed more than once",
                    format!(
                        "this phone signed {} mandate(s) with other terms under that permission id, for this installation or earlier ones, and the chain holds one of them at most, which this phone cannot tell; compared with the last signed, and the one installed may have allowed less",
                        differing
                    ),
                );
            }
            last
        }
    };
    match installed_from(b, acct, &mine[at].permission_data) {
        Ok(old) => compare_installed(b, s, &old, new, uncertain),
        Err(why) => b.bold(
            s,
            "Not compared",
            format!("this phone's record of the mandate it replaces does not read under this build's rules ({why}); the new mandate is reviewed whole, above"),
        ),
    }
    if carry.is_none() {
        b.bold(
            s,
            "Counts not carried",
            "the new mandate starts its budgets and totals from zero: nothing of what the ended one spent counts against it",
        );
    }
}

/// A mandate as this phone recorded it, read from its permission data with
/// the rules of the policy it was installed on.
fn installed_from(b: &Builder<'_>, acct: &EnrolledAccount, vdata: &[u8]) -> Result<Installed, String> {
    let (policies, signer) = permission_entries(vdata)?;
    let p = policies.first().ok_or("no policy entry")?;
    if p.len() < 22 || p[..2] != [0, 0] {
        return Err("a policy entry this build does not read".into());
    }
    let policy = Address::from_slice(&p[2..22]);
    // the record was reviewed under the rules of its time, on a policy this build may since have
    // superseded and dropped from its lists: every form it holds is read
    let place = MandatePlace {
        account: acct.account,
        entry_point: acct.entry_point,
        policy,
        payees_enforced: true,
        trading_enforced: true,
        ids_enforced: true,
        shapes_enforced: true,
        face_enforced: true,
        carry_enforced: true,
    };
    let terms = mandate_terms(&p[22..], &place, &|a| b.name(a))?;
    if signer.len() < 22 || signer[..2] != [0, 0] {
        return Err("a signer entry this build does not read".into());
    }
    let pk = decode_pubkey(&signer[22..]).ok_or("the signer's key is not a P-256 key")?;
    Ok(Installed { policy, signer: Address::from_slice(&signer[2..22]), key: fingerprint(&pk), terms })
}

/// Field by field (#514, item 2, part 3): a row for each difference, in bold
/// where the new mandate lets the agent do more, plain where less; the
/// unchanged terms are counted. The order is the review's own, so that a row
/// here is found above.
fn compare_installed(b: &mut Builder<'_>, s: usize, old: &Installed, new: &Installed, uncertain: Option<&str>) {
    let native = b.facts.native_symbol().to_string();
    let mut unchanged: u32 = 0;
    let mut loosened: u32 = 0;
    let (o, n) = (&old.terms, &new.terms);
    // another policy module, signer module or agent key is neither looser nor tighter: it hands
    // the mandate to other code or to someone else, and is marked
    if old.policy != new.policy {
        b.bold(s, "Policy module changed", format!("from {} to {}", b.name(old.policy), b.name(new.policy)));
    } else {
        unchanged = unchanged.saturating_add(1);
    }
    if old.signer != new.signer {
        b.bold(s, "Signer module changed", format!("from {} to {}", b.name(old.signer), b.name(new.signer)));
    } else {
        unchanged = unchanged.saturating_add(1);
    }
    if old.key != new.key {
        b.bold(s, "Agent key changed", format!("from {} to {}: the mandate goes to another key", old.key, new.key));
    } else {
        unchanged = unchanged.saturating_add(1);
    }
    // the allow-list
    let mut same = true;
    for (t, sel) in &n.allow {
        if !o.allow.contains(&(*t, *sel)) {
            b.bold(s, "Allow added", format!("{} · {}", b.name(*t), selector_name(sel.0)));
            same = false;
            loosened = loosened.saturating_add(1);
        }
    }
    for (t, sel) in &o.allow {
        if !n.allow.contains(&(*t, *sel)) {
            b.row(s, "Allow removed", format!("{} · {}", b.name(*t), selector_name(sel.0)));
            same = false;
        }
    }
    if same {
        unchanged = unchanged.saturating_add(1);
    }
    // the native limits
    for (label, ov, nv) in [("Max value per operation", o.max_value, n.max_value), ("Budget", o.budget, n.budget)] {
        if ov == nv {
            unchanged = unchanged.saturating_add(1);
            continue;
        }
        let text = format!("from {} to {} {native}", format_ether(ov), format_ether(nv));
        if nv > ov {
            b.bold(s, format!("{label} raised"), text);
            loosened = loosened.saturating_add(1);
        } else {
            b.row(s, format!("{label} lowered"), text);
        }
    }
    // the times: a later `validUntil` and an earlier `validAfter` let the agent act longer
    if o.valid_until != n.valid_until {
        let text = format!("from {} UTC to {} UTC", utc(o.valid_until), utc(n.valid_until));
        if n.valid_until > o.valid_until {
            b.bold(s, "Valid until extended", text);
            loosened = loosened.saturating_add(1);
        } else {
            b.row(s, "Valid until shortened", text);
        }
    } else {
        unchanged = unchanged.saturating_add(1);
    }
    if o.valid_after != n.valid_after {
        let when = |t: u64| if t == 0 { "now".to_string() } else { format!("{} UTC", utc(t)) };
        let text = format!("from {} to {}", when(o.valid_after), when(n.valid_after));
        if n.valid_after < o.valid_after {
            b.bold(s, "Valid from moved earlier", text);
            loosened = loosened.saturating_add(1);
        } else {
            b.row(s, "Valid from moved later", text);
        }
    } else {
        unchanged = unchanged.saturating_add(1);
    }
    // the tokens: one added, its caps raised, x402 turned on
    let mut same = true;
    for (token, max, budget, domain) in &n.tokens {
        let name = b.name(*token);
        match o.tokens.iter().find(|t| t.0 == *token) {
            None => {
                let caps = format!("max {} per operation, budget {}", b.token_amount(*token, *max), b.token_amount(*token, *budget));
                b.bold(s, "Token added", format!("{name}: {caps}{}", if domain.is_zero() { "" } else { ", x402 on" }));
                same = false;
                loosened = loosened.saturating_add(1);
            }
            Some((_, omax, obudget, odomain)) => {
                for (label, ov, nv) in [("per-operation cap", omax, max), ("budget", obudget, budget)] {
                    if ov == nv {
                        continue;
                    }
                    same = false;
                    let text = format!("{name}: from {} to {}", b.token_amount(*token, *ov), b.token_amount(*token, *nv));
                    if nv > ov {
                        b.bold(s, format!("Token {label} raised"), text);
                        loosened = loosened.saturating_add(1);
                    } else {
                        b.row(s, format!("Token {label} lowered"), text);
                    }
                }
                if odomain != domain {
                    same = false;
                    match (odomain.is_zero(), domain.is_zero()) {
                        (true, false) => {
                            b.bold(s, "x402 turned on", name.clone());
                            loosened = loosened.saturating_add(1);
                        }
                        (false, true) => b.row(s, "x402 turned off", name.clone()),
                        _ => {
                            b.bold(s, "x402 domain changed", format!("{name}: its payments verify under another contract, {domain}"));
                            loosened = loosened.saturating_add(1);
                        }
                    }
                }
            }
        }
    }
    for (token, ..) in &o.tokens {
        if !n.tokens.iter().any(|t| t.0 == *token) {
            b.row(s, "Token removed", b.name(*token));
            same = false;
        }
    }
    if same {
        unchanged = unchanged.saturating_add(1);
    }
    // the payees: every list, keyed by the token or by an id's asset address; one added, or a list
    // dropped. A transfer or an x402 payment of a token without a list is refused above, so what a
    // dropped list frees is the spender of an allowance, where `approve` or `increaseAllowance` is on
    // the allow-list; an
    // id's list binds its transfers, and dropped it frees them
    let mut same = true;
    let mut keys: Vec<Address> = Vec::new();
    for (k, _) in o.payees.iter().chain(&n.payees) {
        if !keys.contains(k) {
            keys.push(*k);
        }
    }
    let limited_in = |t: &MandateTerms, k: &Address| t.tokens.iter().any(|x| x.0 == *k) || t.ids.iter().any(|i| crate::kernel::id_asset(i.0, i.1) == *k);
    for k in keys {
        let id_of = o.ids.iter().chain(&n.ids).find(|i| crate::kernel::id_asset(i.0, i.1) == k).map(|i| (i.0, i.1));
        let name = match id_of {
            Some((contract, id)) => format!("{} id {id}", b.name(contract)),
            None => b.name(k),
        };
        let olist = o.payees.iter().find(|p| p.0 == k).map(|p| &p.1);
        let nlist = n.payees.iter().find(|p| p.0 == k).map(|p| &p.1);
        match (olist, nlist) {
            (Some(ol), Some(nl)) => {
                for a in nl {
                    if !ol.contains(a) {
                        b.bold(s, "Payee added", format!("{name}: {}", b.name(*a)));
                        same = false;
                        loosened = loosened.saturating_add(1);
                    }
                }
                for a in ol {
                    if !nl.contains(a) {
                        b.row(s, "Payee removed", format!("{name}: {}", b.name(*a)));
                        same = false;
                    }
                }
            }
            (Some(_), None) if limited_in(n, &k) => {
                same = false;
                // an id's transfer without a list is refused above too; what remains on its contract is free of the list
                let (path_remains, what) = match id_of {
                    Some((contract, _)) => (n.allow.iter().any(|(t, _)| *t == contract), "a call on its contract remains and is no longer held to the list"),
                    None => (n.allow.iter().any(|(t, sel)| *t == k && (sel.0 == SELECTOR_ERC20_APPROVE || sel.0 == SELECTOR_ERC20_INCREASE_ALLOWANCE)), "the spender of its allowance is no longer held to the list"),
                };
                if path_remains {
                    b.bold(s, "Payee list dropped", format!("{name}: {what}"));
                    loosened = loosened.saturating_add(1);
                } else {
                    b.row(s, "Payee list dropped", format!("{name}: it is paid to nobody now; no transfer or payment of it is on the allow-list"));
                }
            }
            (None, Some(nl)) if limited_in(o, &k) => {
                b.row(s, "Payee list set", format!("{name}: {} payee(s), where it had none", nl.len()));
                same = false;
            }
            _ => {}
        }
    }
    if same {
        unchanged = unchanged.saturating_add(1);
    }
    // the budgets' period and the venues
    match (&o.trading, &n.trading) {
        (Some((op, ov)), Some((np, nv))) => {
            if op != np {
                // the first clause of each: the rest of `period_text` is the same for both
                let clause = |p: u32| period_text(p).split(". ").next().unwrap_or_default().to_string();
                let text = format!("from {} to {}", clause(*op), clause(*np));
                // the policy carries a count only under the same period, a count being of a
                // window: across a change the budgets start from zero, the full new one at hand
                // at once, whatever the ended installation spent in its window (AK8-04)
                if np < op {
                    b.bold(s, "Budget period shortened", format!("{text}: the budgets renew more often, and start full: what the ended installation spent is not carried across a change of period"));
                } else {
                    b.bold(s, "Budget period lengthened", format!("{text}: the budgets start full: what the ended installation spent is not carried across a change of period"));
                }
                loosened = loosened.saturating_add(1);
            } else {
                unchanged = unchanged.saturating_add(1);
            }
            let mut same = true;
            for (decoder, code, config) in nv {
                match ov.iter().find(|v| v.0 == *decoder) {
                    None => {
                        b.bold(s, "Venue added", b.name(*decoder));
                        same = false;
                        loosened = loosened.saturating_add(1);
                    }
                    Some((_, ocode, oconfig)) if ocode != code || oconfig != config => {
                        b.bold(s, "Venue changed", format!("{}: its code or its terms are not the ones signed before", b.name(*decoder)));
                        same = false;
                        loosened = loosened.saturating_add(1);
                    }
                    Some(_) => {}
                }
            }
            for (decoder, ..) in ov {
                if !nv.iter().any(|v| v.0 == *decoder) {
                    b.row(s, "Venue removed", b.name(*decoder));
                    same = false;
                }
            }
            if same {
                unchanged = unchanged.saturating_add(1);
            }
        }
        (None, Some((np, nv))) => {
            b.bold(s, "Budget period set", format!("the budgets renew {}, where they were for the mandate's whole life, and start full: what the ended installation spent is not carried across a change of period", period_text(*np)));
            loosened = loosened.saturating_add(1);
            if !nv.is_empty() {
                b.bold(s, "Venues added", format!("{} venue(s), where the mandate it replaces traded nowhere", nv.len()));
                loosened = loosened.saturating_add(1);
            }
        }
        (Some((_, ov)), None) => {
            b.bold(s, "Budget period removed", "each budget is for the mandate's whole life now, and starts full: what the ended installation spent is not carried across a change of period");
            loosened = loosened.saturating_add(1);
            if !ov.is_empty() {
                b.row(s, "Venues removed", "the new mandate trades nowhere");
            }
        }
        (None, None) => unchanged = unchanged.saturating_add(1),
    }
    // limits per id, shape judges, the native face
    let mut same = true;
    for (contract, id, max, budget) in &n.ids {
        let name = b.name(*contract);
        match o.ids.iter().find(|i| i.0 == *contract && i.1 == *id) {
            None => {
                b.bold(s, "Token id added", format!("{name} id {id}: max {max} per operation, budget {budget}"));
                same = false;
                loosened = loosened.saturating_add(1);
            }
            Some((_, _, omax, obudget)) if max > omax || budget > obudget => {
                b.bold(s, "Token id limits raised", format!("{name} id {id}: from {omax}/{obudget} to {max}/{budget}"));
                same = false;
                loosened = loosened.saturating_add(1);
            }
            Some((_, _, omax, obudget)) if max != omax || budget != obudget => {
                b.row(s, "Token id limits lowered", format!("{name} id {id}: from {omax}/{obudget} to {max}/{budget}"));
                same = false;
            }
            Some(_) => {}
        }
    }
    for (contract, id, ..) in &o.ids {
        if !n.ids.iter().any(|i| i.0 == *contract && i.1 == *id) {
            b.row(s, "Token id removed", format!("{} id {id}", b.name(*contract)));
            same = false;
        }
    }
    if same {
        unchanged = unchanged.saturating_add(1);
    }
    let mut same = true;
    for (judge, code) in &n.shapes {
        if !o.shapes.contains(&(*judge, *code)) {
            b.bold(s, "Shape judge added", b.name(*judge));
            same = false;
            loosened = loosened.saturating_add(1);
        }
    }
    for (judge, code) in &o.shapes {
        if !n.shapes.contains(&(*judge, *code)) {
            b.row(s, "Shape judge removed", b.name(*judge));
            same = false;
        }
    }
    if same {
        unchanged = unchanged.saturating_add(1);
    }
    // the native face: with it the token's charges count against the native limits too, one budget
    // for both; without it each limit holds its own, which is more. And the policy carries the
    // native count across installations only under the same face (`PolicyInstall._carryOver`),
    // so a face set, removed or changed starts the native budget full, whatever the ended
    // installation spent: each of the three is a refill, bold and counted (AK8-04)
    const AFRESH: &str = "the native budget starts full: what the ended installation spent in the native coin is not carried across a change of face";
    match (o.native_face, n.native_face) {
        (a, c) if a == c => unchanged = unchanged.saturating_add(1),
        (None, None) => unreachable!("equal, handled above"),
        (None, Some((face, _))) => {
            b.bold(s, "Native face set", format!("{}: its charges count against the native limits too, one budget for both; {AFRESH}", b.name(face)));
            loosened = loosened.saturating_add(1);
        }
        (Some((face, _)), None) => {
            b.bold(s, "Native face removed", format!("{}: its charges no longer count against the native limits; each limit holds its own; {AFRESH}", b.name(face)));
            loosened = loosened.saturating_add(1);
        }
        (Some((of, _)), Some((nf, _))) => {
            b.bold(s, "Native face changed", format!("from {} to {}; {AFRESH}", b.name(of), b.name(nf)));
            loosened = loosened.saturating_add(1);
        }
    }
    // the totals over the mandate's life: one raised or dropped is looser
    let mut totals: Vec<(String, Option<String>, Option<String>, bool)> = Vec::new();
    let ether = |v: u128| (v != 0).then(|| format!("{} {native}", format_ether(U256::from(v))));
    totals.push((native.clone(), ether(o.totals.native), ether(n.totals.native), n.totals.native > o.totals.native));
    let mut tokens: Vec<Address> = Vec::new();
    for t in o.totals.tokens.iter().chain(&n.totals.tokens) {
        if !tokens.contains(&t.0) {
            tokens.push(t.0);
        }
    }
    for token in tokens {
        let ot = o.totals.tokens.iter().find(|t| t.0 == token).map(|t| t.1);
        let nt = n.totals.tokens.iter().find(|t| t.0 == token).map(|t| t.1);
        let os = ot.map(|v| b.token_amount(token, U256::from(v)));
        let ns = nt.map(|v| b.token_amount(token, U256::from(v)));
        totals.push((b.name(token), os, ns, nt.unwrap_or(0) > ot.unwrap_or(0)));
    }
    let mut ids: Vec<(Address, U256)> = Vec::new();
    for t in o.totals.ids.iter().chain(&n.totals.ids) {
        if !ids.contains(&(t.0, t.1)) {
            ids.push((t.0, t.1));
        }
    }
    for (contract, id) in ids {
        let ot = o.totals.ids.iter().find(|t| t.0 == contract && t.1 == id).map(|t| t.2);
        let nt = n.totals.ids.iter().find(|t| t.0 == contract && t.1 == id).map(|t| t.2);
        totals.push((format!("{} id {id}", b.name(contract)), ot.map(|v| v.to_string()), nt.map(|v| v.to_string()), nt.unwrap_or(0) > ot.unwrap_or(0)));
    }
    for (label, os, ns, raised) in totals {
        match (os, ns) {
            (None, None) => unchanged = unchanged.saturating_add(1),
            (Some(a), Some(c)) if a == c => unchanged = unchanged.saturating_add(1),
            (Some(a), None) => {
                b.bold(s, format!("{label} total dropped"), format!("it was {a}; the new mandate keeps no total of it"));
                loosened = loosened.saturating_add(1);
            }
            (None, Some(c)) => b.row(s, format!("{label} total set"), format!("{c}, where the mandate it replaces kept none")),
            (Some(a), Some(c)) => {
                if raised {
                    b.bold(s, format!("{label} total raised"), format!("from {a} to {c}"));
                    loosened = loosened.saturating_add(1);
                } else {
                    b.row(s, format!("{label} total lowered"), format!("from {a} to {c}"));
                }
            }
        }
    }
    // the gas terms: a ceiling raised or dropped, a paymaster added
    let gwei = |v: u64| format_units(U256::from(v), 9);
    match (o.max_fee_per_gas, n.max_fee_per_gas) {
        (a, c) if a == c => unchanged = unchanged.saturating_add(1),
        (a, 0) => {
            b.bold(s, "Gas price ceiling dropped", format!("it was {} gwei per gas; the new mandate sets none", gwei(a)));
            loosened = loosened.saturating_add(1);
        }
        (0, c) => b.row(s, "Gas price ceiling set", format!("{} gwei per gas, where the mandate it replaces had none", gwei(c))),
        (a, c) => {
            let text = format!("from {} to {} gwei per gas", gwei(a), gwei(c));
            if c > a {
                b.bold(s, "Gas price ceiling raised", text);
                loosened = loosened.saturating_add(1);
            } else {
                b.row(s, "Gas price ceiling lowered", text);
            }
        }
    }
    let mut same = true;
    for (pm, token, price) in &n.paymasters {
        match o.paymasters.iter().find(|p| p.0 == *pm) {
            None => {
                b.bold(s, "Paymaster added", b.name(*pm));
                same = false;
                loosened = loosened.saturating_add(1);
            }
            Some((_, otoken, oprice)) if otoken != token || oprice != price => {
                b.bold(s, "Paymaster terms changed", format!("{}: its token or its price are not the ones signed before", b.name(*pm)));
                same = false;
                loosened = loosened.saturating_add(1);
            }
            Some(_) => {}
        }
    }
    for (pm, ..) in &o.paymasters {
        if !n.paymasters.iter().any(|p| p.0 == *pm) {
            b.row(s, "Paymaster removed", b.name(*pm));
            same = false;
        }
    }
    if same {
        unchanged = unchanged.saturating_add(1);
    }
    if let (0, Some(why)) = (loosened, uncertain) {
        // the baseline is one of several this phone signed for the installation, or not the
        // installation named (AK8-03, #586): the summary says against which, and not that nothing
        // loosens
        b.row(
            s,
            "Nothing loosens against the last signed",
            format!("the agent may do no more than under the last mandate this phone signed under that id, which may not be the one installed (\"{why}\", above); {unchanged} term(s) unchanged"),
        );
    } else if loosened == 0 {
        b.row(s, "Nothing loosens", format!("the agent may do no more than under the mandate this one replaces; {unchanged} term(s) unchanged"));
    } else {
        b.row(s, "Unchanged", format!("{unchanged} term(s); the rows in bold above let the agent do more than before"));
    }
}

/// What a native budget of 0 means for the agent. The policy charges the gas
/// the account pays itself to that budget, at the price the operation offers,
/// so each operation needs a paymaster: one of the mandate's on a policy that
/// holds their list (`listed`, whatever the mandate's form), any on an earlier
/// one. A bill in the native token's ERC-20 `face` counts against the same
/// budget, so a paymaster that bills it is no way out. A mandate left with no
/// way is in bold, and neither a warning nor refused: it installs, gives
/// nothing away, and an operation that offers a price of 0 still passes.
fn zero_budget_row(b: &mut Builder<'_>, s: usize, listed: bool, paymasters: &[(Address, Address, u128)], face: Option<Address>) {
    let native = b.facts.native_symbol();
    let in_face = paymasters.iter().filter(|p| Some(p.1) == face).count();
    let stuck = listed && in_face == paymasters.len();
    let way = if !listed {
        "so each operation of the agent must go through a paymaster. This policy module is not known to hold a list of them, so this review cannot say which".to_string()
    } else if paymasters.is_empty() {
        "and this mandate names no paymaster, so the agent can do nothing".to_string()
    } else if stuck {
        format!("and each paymaster this mandate names bills {native}, which counts against this budget too, so the agent can do nothing")
    } else if in_face != 0 {
        format!("so each operation of the agent must go through a paymaster named below, and not one that bills {native}, which counts against this budget too")
    } else {
        "so each operation of the agent must go through a paymaster named below".to_string()
    };
    let text = format!(
        "the account pays no gas for the agent and sends no {native} as value, {way}. The one exception is an operation that offers a price of 0 per gas: whoever sends it pays for it"
    );
    if stuck {
        b.bold(s, "Zero budget", text);
    } else {
        b.row(s, "Zero budget", text);
    }
}

/// How a budget period reads on the screen. The number an owner is told is
/// the adversarial one: across a renewal, about twice a budget.
fn period_text(period: u32) -> String {
    if period == 0 {
        return "never: each budget is for the mandate's whole life".to_string();
    }
    let every = match period {
        86_400 => "every day, from 00:00 UTC".to_string(),
        3_600 => "every hour".to_string(),
        604_800 => "every 7 days, counted from 1970-01-01 (a Thursday) 00:00 UTC".to_string(),
        p if p % 86_400 == 0 => format!("every {} days, counted from 1970-01-01 00:00 UTC", p / 86_400),
        // whole hours start at the same times each day only when they divide a day
        p if p % 3_600 == 0 && 86_400u32.checked_rem(p) == Some(0) => format!("every {} hours, counted from 00:00 UTC", p / 3_600),
        p if p % 3_600 == 0 => format!("every {} hours, counted from 1970-01-01 00:00 UTC", p / 3_600),
        p => format!("every {p} seconds, counted from 1970-01-01 00:00 UTC"),
    };
    format!("{every}. Each budget above is per period; across a renewal up to twice a budget can be spent in a short time, and no more: a payment or an order the agent registers ends with its period")
}

/// The bound `Valid until` sets on a mandate whose budgets renew: each budget at most once in
/// each period from `start` (now, or `Valid from` where that is later) to `until`, the first and
/// the last included. The CLI's `permission spent` and `review` print the same count. `None`
/// where the budgets do not renew, and each budget is the bound itself. With the count.
fn bound_text(start: u64, until: u64, period: u32) -> Option<(u64, String)> {
    let p = u64::from(period);
    let n = until.checked_div(p)?.checked_sub(start.checked_div(p)?)?.checked_add(1)?;
    Some((
        n,
        format!("each budget above at most {n} times over: {n} periods from {} UTC until Valid until, the first and the last included", utc(start)),
    ))
}

/// What the totals add to that bound (#470): for each budget with a total, the smaller of
/// what is left of the total and `n` budgets. Nothing is spent at approval, so what is left
/// is the total itself; where the mandate continues an installation, less what that one
/// spent of its own total, which this one's count starts from (`carried`), and which this
/// phone cannot read. Empty without a total.
fn total_bounds(
    b: &Builder<'_>,
    n: u64,
    budget: U256,
    tokens: &[(Address, U256, U256, B256)],
    ids: &[(Address, U256, U256, U256)],
    totals: &crate::kernel::Totals,
    carried: bool,
) -> String {
    if totals.is_none() {
        return String::new();
    }
    // `n` budgets past 256 bits are more than any total
    let smaller = |budget: Option<U256>, total: u128, amount: &dyn Fn(U256) -> String| match budget.and_then(|v| v.checked_mul(U256::from(n))) {
        Some(all) if all < U256::from(total) => format!("{} ({n} budgets)", amount(all)),
        _ => format!("{} (its total)", amount(U256::from(total))),
    };
    let mut parts = Vec::new();
    if totals.native != 0 {
        let native = b.facts.native_symbol();
        parts.push(format!("the native budget at most {}", smaller(Some(budget), totals.native, &|v| format!("{} {native}", format_ether(v)))));
    }
    for (token, total) in &totals.tokens {
        let budget = tokens.iter().find(|t| t.0 == *token).map(|t| t.2);
        parts.push(format!("{} at most {}", b.name(*token), smaller(budget, *total, &|v| b.token_amount(*token, v))));
    }
    for (token, id, total) in &totals.ids {
        let budget = ids.iter().find(|l| (l.0, l.1) == (*token, *id)).map(|l| l.3);
        parts.push(format!("{} id {id} at most {}", b.name(*token), smaller(budget, *total, &|v| format!("{v} (raw units, unverified decimals)"))));
    }
    let carried = if carried { "; each total less what the installation this one continues spent of its own total, which this count starts from" } else { "" };
    format!(". Where a total is set, the smaller of what is left of it and those budgets: {}{carried}", parts.join("; "))
}

/// The rows for a CoW Swap venue's `appData` that is not zero (#670). The
/// config pins the hash, and every order must carry it. The document is
/// found among what the laptop sent by that hash, so it is the one the
/// orders commit to or it is not shown; without it the owner is told that
/// what the hash stands for was not shown.
fn order_data(b: &mut Builder, s: usize, venue: &str, app_data: B256) {
    let Some(document) = b.app_data.iter().find(|d| crate::app_data::hash(d) == app_data) else {
        b.bold(s, "Order data", format!("appData {app_data}: the document it is the hash of was not shown to this phone"));
        b.warnings.push(format!("the orders at {venue} carry appData whose document was not shown"));
        return;
    };
    let read = match crate::app_data::read(document) {
        Ok(read) => read,
        Err(why) => {
            b.bold(
                s,
                "Order data",
                format!("appData {app_data}: its document came with this request and this build does not read it: {why}. As written: {}", crate::app_data::as_written(document)),
            );
            b.warnings.push(format!("the orders at {venue} carry appData this build cannot read"));
            return;
        }
    };
    b.row(s, "Order data", format!("appData {app_data}, the hash of the document that came with this request and says what follows"));
    b.row(s, "Application", read.application());
    if read.partner_fees.is_empty() {
        b.row(s, "Partner fee", "none");
    }
    for fee in &read.partner_fees {
        b.bold(s, "Partner fee", fee.text());
        b.warnings.push(format!("the orders at {venue} pay a partner fee: {}", fee.text()));
    }
    if !read.partner_fees.is_empty() {
        b.row(s, "A fee is taken", "from what an order gets above its own lowest price, never from that price: the order's signed limit holds on chain");
    }
    let hooks = read.pre_hooks.iter().map(|h| ("Before an order", h)).chain(read.post_hooks.iter().map(|h| ("After an order", h)));
    let mut any = false;
    for (when, hook) in hooks {
        b.bold(s, when, hook.text());
        any = true;
    }
    if any {
        b.row(s, "Those calls are", "made by CoW's settlement through its hooks contract, not by the account");
        b.warnings.push(format!("the orders at {venue} carry hooks: calls made around each order"));
    } else {
        b.row(s, "Calls around an order", "none");
    }
}

/// A CoW Swap venue's terms as the phone reads them from the config bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CowTerms {
    /// The only `appData` an order may carry.
    pub app_data: B256,
    /// The longest an order may live, seconds.
    pub max_life: u32,
    /// `(sell token, buy token, min buy, per sell)`: never less than `min
    /// buy` of the buy token for each `per sell` of the sell token.
    pub pairs: Vec<(Address, Address, U256, U256)>,
}

/// Reads a `CowSwapDecoder` config, or says what is wrong with it. The
/// phone shows these terms and the decoder on chain enforces what it reads
/// from the same bytes, so the two must read alike: this takes only bytes
/// that are the one canonical encoding of what it returns, and only a
/// config the decoder's own rules allow. It may refuse more than the
/// decoder; it must never read other terms than the decoder does
/// (`agent-signer/tests/anvil_cli.rs` holds it to the decoder).
pub fn cow_terms(config: &[u8]) -> Result<CowTerms, String> {
    type CowConfig = (B256, u32, Vec<(Address, Address, U256, U256)>);
    let (app_data, max_life, pairs) = CowConfig::abi_decode_validate(config).map_err(|e| format!("does not decode: {e}"))?;
    if (app_data, max_life, pairs.clone()).abi_encode() != config {
        return Err("is not canonical".into());
    }
    check_pairs(Some(max_life), &pairs)?;
    Ok(CowTerms { app_data, max_life, pairs })
}

/// The terms of a `OneInchLimitOrderDecoder` config.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OneInchTerms {
    pub max_life: u32,
    /// `(sellToken, buyToken, minBuy, perSell)`.
    pub pairs: Vec<(Address, Address, U256, U256)>,
}

/// Reads a `OneInchLimitOrderDecoder` config, or says what is wrong with it,
/// under the same rule as `cow_terms`: only bytes that are the one canonical
/// encoding of what it returns, and only a config the decoder's own
/// `checkConfig` allows as far as bytes can show (it also asks for code at
/// each token, which the phone cannot see: the laptop asks the chain).
pub fn one_inch_terms(config: &[u8]) -> Result<OneInchTerms, String> {
    type Config = (u32, Vec<(Address, Address, U256, U256)>);
    let (max_life, pairs) = Config::abi_decode_validate(config).map_err(|e| format!("does not decode: {e}"))?;
    if (max_life, pairs.clone()).abi_encode() != config {
        return Err("is not canonical".into());
    }
    check_pairs(Some(max_life), &pairs)?;
    Ok(OneInchTerms { max_life, pairs })
}

/// The terms of a `SeaportBidDecoder` config: what the agent may bid for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeaportTerms {
    /// The longest a bid may live, seconds.
    pub max_life: u32,
    /// `(the token paid, the collection, the most one item may cost)`, the
    /// price in the token's base units.
    pub bids: Vec<(Address, Address, U256)>,
}

/// Reads a `SeaportBidDecoder` config, or says what is wrong with it, under
/// the same rule as `cow_terms`. The bytes are those of a 1inch venue's
/// config and the list is held to the same rules; what differs is what a
/// pair says. Its sold token is the token paid, its bought token the
/// collection, and the decoder takes a bid of `offered` for one item when
/// `perSell >= offered * minBuy`: at most `perSell / minBuy`, rounded down.
/// A pair whose highest price is below one unit allows no bid; the decoder
/// takes such a config and this refuses it. The decoder's `checkConfig`
/// also asks each collection whether it is an ERC-721, which the phone
/// cannot see: the laptop asks the chain.
pub fn seaport_terms(config: &[u8]) -> Result<SeaportTerms, String> {
    let OneInchTerms { max_life, pairs } = one_inch_terms(config)?;
    let mut bids = Vec::with_capacity(pairs.len());
    for (token, collection, min_buy, per_sell) in pairs {
        match per_sell.checked_div(min_buy) {
            Some(most) if !most.is_zero() => bids.push((token, collection, most)),
            _ => return Err("has a collection whose highest price is below one unit of the token: no bid could be made for it".into()),
        }
    }
    Ok(SeaportTerms { max_life, bids })
}

/// The terms of a `GatewayIntentDecoder` config: the transfers the agent may make.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GatewayTerms {
    /// The longest the account vouches for one transfer, seconds.
    pub max_life: u32,
    /// Whether the agent may deposit a route's token into the wallet.
    pub deposits: bool,
    pub routes: Vec<crate::kernel::GatewayRoute>,
}

/// The longest a Gateway config may let the account vouch for a transfer:
/// the decoder's `MAX_LIFE`, one hour.
const GATEWAY_MAX_LIFE: u32 = 3600;
/// The most routes a Gateway config may list: the decoder's `MAX_ROUTES`.
const GATEWAY_MAX_ROUTES: usize = 16;

/// Reads a `GatewayIntentDecoder` config, or says what is wrong with it,
/// under the same rule as `cow_terms`: only bytes that are the one
/// canonical encoding of what it returns, and only a config the decoder's
/// own `checkConfig` allows as far as bytes can show (it also asks the
/// wallet whether it takes each token, which the phone cannot see: the
/// laptop asks the chain).
pub fn gateway_terms(config: &[u8]) -> Result<GatewayTerms, String> {
    type Config = (u32, bool, Vec<(Address, u32, Address, Address, Address, U256)>);
    let (max_life, deposits, raw) = Config::abi_decode_validate(config).map_err(|e| format!("does not decode: {e}"))?;
    if (max_life, deposits, raw.clone()).abi_encode() != config {
        return Err("is not canonical".into());
    }
    if max_life == 0 || max_life > GATEWAY_MAX_LIFE {
        return Err("lets the account vouch for a transfer for no time or for more than an hour".into());
    }
    if raw.is_empty() || raw.len() > GATEWAY_MAX_ROUTES {
        return Err("lists no route or more than sixteen".into());
    }
    let mut routes: Vec<crate::kernel::GatewayRoute> = Vec::with_capacity(raw.len());
    for (source_token, destination_domain, destination_contract, destination_token, recipient, max_fee) in raw {
        if destination_contract.is_zero() || destination_token.is_zero() {
            return Err("has a route without a minter or a token on its destination".into());
        }
        let route = crate::kernel::GatewayRoute { source_token, destination_domain, destination_contract, destination_token, recipient, max_fee };
        let key = |r: &crate::kernel::GatewayRoute| (r.source_token, r.destination_domain, r.destination_contract, r.destination_token, r.recipient);
        if routes.iter().any(|r| key(r) == key(&route)) {
            return Err("lists a route twice".into());
        }
        routes.push(route);
    }
    Ok(GatewayTerms { max_life, deposits, routes })
}

/// The terms of a `JobEscrowDecoder` config: whom the agent may hire, who
/// may judge the work, and how long a job may run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobTerms {
    pub max_life: u32,
    pub providers: Vec<Address>,
    pub evaluators: Vec<Address>,
}

/// The escrow opens a job only if it ends later than this many seconds from
/// now: the decoder's `SHORTEST_LIFE`.
const JOB_SHORTEST_LIFE: u32 = 300;
/// The most addresses either list may hold: the decoder's `MAX_LISTED`.
const JOB_MAX_LISTED: usize = 16;

/// Reads a `JobEscrowDecoder` config, or says what is wrong with it, under
/// the same rule as `cow_terms`: only bytes that are the one canonical
/// encoding of what it returns, and only a config the decoder's own
/// `checkConfig` allows as far as bytes can show (it also asks the escrow
/// which token it is paid in, which the phone cannot see: the laptop asks
/// the chain).
pub fn job_terms(config: &[u8]) -> Result<JobTerms, String> {
    type Config = (u32, Vec<Address>, Vec<Address>);
    let (max_life, providers, evaluators) = Config::abi_decode_validate(config).map_err(|e| format!("does not decode: {e}"))?;
    if (max_life, providers.clone(), evaluators.clone()).abi_encode() != config {
        return Err("is not canonical".into());
    }
    if max_life <= JOB_SHORTEST_LIFE {
        return Err("gives a job no more than five minutes, and the escrow opens none that short".into());
    }
    for (list, what) in [(&providers, "provider"), (&evaluators, "evaluator")] {
        if list.is_empty() || list.len() > JOB_MAX_LISTED {
            return Err(format!("lists no {what} or more than sixteen"));
        }
        if list.iter().any(|a| a.is_zero()) {
            return Err(format!("lists the zero address as {what}"));
        }
        if list.iter().enumerate().any(|(i, a)| list[..i].contains(a)) {
            return Err(format!("lists one {what} twice"));
        }
    }
    Ok(JobTerms { max_life, providers, evaluators })
}

/// The terms of an `X402ChannelDecoder` config: whom the agent may open
/// channels with, how long a registered deposit may still be taken, and how
/// long a channel may hold a withdrawal back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChannelTerms {
    pub max_life: u32,
    pub max_withdraw_delay: u32,
    pub receivers: Vec<Address>,
}

/// The escrow's bounds of a channel's `withdrawDelay`: the decoder's
/// `SHORTEST_DELAY` and `LONGEST_DELAY`.
const CHANNEL_DELAYS: std::ops::RangeInclusive<u32> = 900..=2_592_000;
/// The most sellers a config may list: the decoder's `MAX_LISTED`.
const CHANNEL_MAX_LISTED: usize = 16;

/// Reads an `X402ChannelDecoder` config, or says what is wrong with it,
/// under the same rule as `cow_terms`: only bytes that are the one canonical
/// encoding of what it returns, and only a config the decoder's own
/// `checkConfig` allows.
pub fn channel_terms(config: &[u8]) -> Result<ChannelTerms, String> {
    type Config = (u32, u32, Vec<Address>);
    let (max_life, max_withdraw_delay, receivers) = Config::abi_decode_validate(config).map_err(|e| format!("does not decode: {e}"))?;
    if (max_life, max_withdraw_delay, receivers.clone()).abi_encode() != config {
        return Err("is not canonical".into());
    }
    if max_life == 0 {
        return Err("gives a deposit no time to be taken in".into());
    }
    if !CHANNEL_DELAYS.contains(&max_withdraw_delay) {
        return Err("bounds a channel's withdrawal delay outside the escrow's 15 minutes to 30 days".into());
    }
    if receivers.is_empty() || receivers.len() > CHANNEL_MAX_LISTED {
        return Err("lists no seller or more than sixteen".into());
    }
    if receivers.iter().any(|a| a.is_zero()) {
        return Err("lists the zero address as seller".into());
    }
    if receivers.iter().enumerate().any(|(i, a)| receivers[..i].contains(a)) {
        return Err("lists one seller twice".into());
    }
    Ok(ChannelTerms { max_life, max_withdraw_delay, receivers })
}

/// The terms of a `SwapRouter02Decoder` config: the pairs alone. A swap is
/// made at once, so there is no lifetime to bound.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SwapTerms {
    /// `(sellToken, buyToken, minBuy, perSell)`.
    pub pairs: Vec<(Address, Address, U256, U256)>,
}

/// Reads a `SwapRouter02Decoder` config, or says what is wrong with it,
/// under the same rule as `cow_terms`: only bytes that are the one canonical
/// encoding of what it returns, and only a config the decoder's own
/// `checkConfig` allows as far as bytes can show (it also asks for code at
/// each token, which the phone cannot see: the laptop asks the chain).
pub fn swap_terms(config: &[u8]) -> Result<SwapTerms, String> {
    type Config = (Vec<(Address, Address, U256, U256)>,);
    let (pairs,) = Config::abi_decode_validate(config).map_err(|e| format!("does not decode: {e}"))?;
    if (pairs.clone(),).abi_encode() != config {
        return Err("is not canonical".into());
    }
    check_pairs(None, &pairs)?;
    Ok(SwapTerms { pairs })
}

/// The terms of a `CallRulesDecoder` config: the functions the agent may
/// call at the venue, and the rule for each argument word of each.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RulesTerms {
    pub functions: Vec<crate::kernel::RuledFunction>,
}

/// Reads a `CallRulesDecoder` config, or says what is wrong with it, under
/// the same rule as `cow_terms`: only bytes that are the one canonical
/// encoding of what it returns, and only a config the decoder's own
/// `checkConfig` allows as far as bytes can show (it also asks for code at
/// each charged token, which the phone cannot see: the laptop asks the
/// chain).
pub fn rules_terms(config: &[u8]) -> Result<RulesTerms, String> {
    use crate::kernel::WordRule;
    type Config = (Vec<(FixedBytes<4>, Vec<(U256, U256)>)>,);
    let (raw,) = Config::abi_decode_validate(config).map_err(|e| format!("does not decode: {e}"))?;
    if (raw.clone(),).abi_encode() != config {
        return Err("is not canonical".into());
    }
    if raw.is_empty() || raw.len() > 8 {
        return Err("has no function, or too many".into());
    }
    let mut functions = Vec::with_capacity(raw.len());
    for (j, (selector, words)) in raw.iter().enumerate() {
        if raw[..j].iter().any(|f| f.0 == *selector) {
            return Err("lists a function twice".into());
        }
        if words.len() > 16 {
            return Err("has a function with too many argument words".into());
        }
        let mut rules = Vec::with_capacity(words.len());
        let mut charged = false;
        for (kind, value) in words {
            // the kind is a `uint8` to the decoder: a word above four is a kind it does not know
            let kind = u8::try_from(*kind).unwrap_or(u8::MAX);
            rules.push(match (kind, value.is_zero()) {
                (0, true) => WordRule::IsAccount,
                (1, _) => WordRule::IsValue(*value),
                (2, _) => WordRule::AtMost(*value),
                // one charged word, in a token: an address, and not the zero one
                (3, false) if !charged && value.bit_len() <= 160 => {
                    charged = true;
                    WordRule::Charged(Address::from_word(B256::from(*value)))
                }
                (4, true) => WordRule::Any,
                _ => return Err("has a rule this build does not read, a value where none belongs, or two charged words".into()),
            });
        }
        functions.push((*selector, rules));
    }
    Ok(RulesTerms { functions })
}

/// A value word as the owner reads it: a small number in decimal, an
/// address in full with the build's name for it, anything wider as the
/// whole word.
fn word_shown(b: &Builder<'_>, v: U256) -> String {
    if v.bit_len() <= 64 {
        v.to_string()
    } else if v.bit_len() <= 160 {
        b.name(Address::from_word(B256::from(v)))
    } else {
        format!("{:#066x}", v)
    }
}

/// The rows of a venue of rules (`CallRulesDecoder`): each function the
/// agent may call there, and every argument word with its rule. A word the
/// agent may choose is shown in bold and counted as a warning. A charged
/// word's token is one the mandate limits and lists no payees for, as at
/// every venue: the policy charges no other. A function with no charged
/// word is shown as charged nothing, in bold, and counted as a warning
/// (#282): its calls count against no budget, so the owner has to see that
/// the mandate does not bound how often or how much the agent calls it.
fn rules_rows(
    b: &mut Builder<'_>,
    s: usize,
    venue: &Venue,
    decoder: &Address,
    terms: &RulesTerms,
    capped: &[(Address, U256)],
    listed: &[Address],
) -> Result<(), String> {
    use crate::kernel::WordRule;
    b.not_withdrawn("venue decoder", *decoder)?;
    b.row(s, "Calls at", format!("{} (decoder {} verified in this build)", venue.name, decoder.to_checksum(None)));
    b.row(s, "A call is", "made by the account itself, at once: only the functions below, with every argument as stated, and no native value");
    let (mut charges, mut free, mut uncharged) = (false, false, false);
    for (selector, words) in &terms.functions {
        let arguments = match words.len() {
            0 => "no arguments".to_string(),
            1 => "1 argument".to_string(),
            n => format!("{n} arguments"),
        };
        b.row(s, "May call", format!("{} with {arguments}", selector_name(selector.0)));
        let mut charged_here = false;
        for (i, rule) in words.iter().enumerate() {
            let label = format!("Argument {}", i.saturating_add(1));
            match rule {
                WordRule::IsAccount => b.row(s, label, "this account"),
                WordRule::IsValue(v) => {
                    let shown = word_shown(b, *v);
                    b.row(s, label, format!("exactly {shown}"));
                }
                WordRule::AtMost(v) => b.row(s, label, format!("at most {v}")),
                WordRule::Charged(token) => {
                    let Some((_, budget)) = capped.iter().find(|c| c.0 == *token) else {
                        return Err(format!("the config for {} charges a token this mandate does not limit; refused", venue.name));
                    };
                    if listed.contains(token) {
                        return Err(format!(
                            "the config for {} charges a token whose payees this mandate lists; what is charged goes to the venue; refused",
                            venue.name
                        ));
                    }
                    b.sold.push((*token, venue.spender, *budget, venue.name.clone(), venue.kind.noun()));
                    charges = true;
                    charged_here = true;
                    let token = b.name(*token);
                    b.row(s, label, format!("an amount of {token}, charged to its budget"));
                }
                WordRule::Any => {
                    free = true;
                    b.bold(s, label, "anything — the agent picks it");
                }
            }
        }
        if !charged_here {
            uncharged = true;
            b.bold(s, "Charged", "nothing — this call counts against no budget");
        }
    }
    if free {
        b.warnings.push(format!("the agent picks some arguments of its calls at {}", venue.name));
    }
    if uncharged {
        b.warnings.push(format!("some calls at {} are charged to no budget", venue.name));
    }
    if charges {
        b.row(s, "A call is charged", format!("to the budget when it is sent, whether it goes through or not; the charge is not given back: {RENEWS}"));
        b.row(s, "Tokens are taken by", b.name(venue.spender));
    }
    Ok(())
}

/// What every decoder's `checkConfig` asks of the pairs, and of the orders'
/// lifetime where the venue has orders (`None` for a venue of calls).
fn check_pairs(max_life: Option<u32>, pairs: &[(Address, Address, U256, U256)]) -> Result<(), String> {
    if pairs.is_empty() || pairs.len() > 16 || max_life == Some(0) {
        return Err("has no pair, too many, or no order lifetime".into());
    }
    for (j, (sell, buy, min_buy, per_sell)) in pairs.iter().enumerate() {
        if sell.is_zero() || buy.is_zero() || sell == buy || min_buy.is_zero() || per_sell.is_zero() {
            return Err("has a pair without two tokens or without a lowest price".into());
        }
        if pairs[..j].iter().any(|p| p.0 == *sell && p.1 == *buy) {
            return Err("lists a pair twice".into());
        }
    }
    Ok(())
}

/// The shape judges a mandate pins (#251): each one this build knows, with
/// the code it knows, once; and every Safe transaction or batch on the
/// allow-list read by one of them in the role the policy will give it.
fn shape_rows(b: &mut Builder<'_>, s: usize, shapes: &[(Address, B256)], selectors: &[FixedBytes<4>]) -> Result<(), String> {
    let mut reads: Vec<([u8; 4], u8)> = Vec::new();
    for (i, (judge, code_hash)) in shapes.iter().enumerate() {
        let Some(known) = b.facts.shape_judges.get(judge).cloned() else {
            return Err(format!("the shape judge {} is not one this build knows; refused", judge.to_checksum(None)));
        };
        if known.code_hash != *code_hash {
            return Err(format!("the mandate pins other code for {} than this build knows; refused", known.name));
        }
        if shapes[..i].iter().any(|v| v.0 == *judge) || known.reads.iter().any(|r| reads.iter().any(|seen| seen.0 == r.0)) {
            return Err("a shape judge twice, or two judges for one selector, in one mandate; refused".into());
        }
        reads.extend(known.reads.iter().copied());
        let what = known.reads.iter().map(|(sel, role)| format!("{} as a {}", selector_name(*sel), if *role == 2 { "wallet transaction" } else { "batch" })).collect::<Vec<_>>().join(", ");
        b.not_withdrawn("shape judge", *judge)?;
        b.row(s, "Shape judge", format!("{} (judge {} verified in this build): reads {what}", known.name, judge.to_checksum(None)));
    }
    for sel in selectors {
        if (sel.0 == SELECTOR_SAFE_EXEC || sel.0 == SELECTOR_MULTI_SEND) && !shapes.is_empty() && !reads.iter().any(|r| r.0 == sel.0) {
            return Err(format!("this mandate lists {} without a shape judge that reads it, and the policy does not install it; refused", selector_name(sel.0)));
        }
    }
    Ok(())
}

/// A venue of bids at Seaport (issue #322): what the agent may bid for and
/// the most it may pay, and what is Seaport's own. A bid's token is one the
/// mandate limits, as a sold token is at the other venues.
fn seaport_rows(
    b: &mut Builder<'_>,
    s: usize,
    venue: &Venue,
    decoder: &Address,
    terms: &SeaportTerms,
    capped: &[(Address, U256)],
    listed: &[Address],
) -> Result<(), String> {
    b.not_withdrawn("venue decoder", *decoder)?;
    b.row(s, "Bids at", format!("{} (decoder {} verified in this build)", venue.name, decoder.to_checksum(None)));
    b.row(s, "Items go to", "this account only");
    for (token, collection, most) in &terms.bids {
        let Some((_, budget)) = capped.iter().find(|c| c.0 == *token) else {
            return Err(format!("the config for {} pays in a token this mandate does not limit; refused", venue.name));
        };
        if listed.contains(token) {
            return Err(format!(
                "the config for {} pays in a token whose payees this mandate lists; what is paid goes to whoever fills the bid; refused",
                venue.name
            ));
        }
        b.sold.push((*token, venue.spender, *budget, venue.name.clone(), venue.kind.noun()));
        b.row(s, "May bid", format!("for one item of the collection {}: at most {} for it", b.name(*collection), b.token_amount(*token, *most)));
    }
    b.row(s, "Price", "not above the highest price above; below it the agent picks. At worst it pays all its budgets allow at the highest price");
    b.row(
        s,
        "Bids live",
        if terms.max_life % 60 == 0 { format!("at most {} minutes", terms.max_life / 60) } else { format!("at most {} seconds", terms.max_life) },
    );
    b.row(s, "A bid is charged", format!("to the budget when it is registered, filled or not; the charge is not given back: {RENEWS}"));
    b.row(s, "A bid is", "filled whole, once, or not at all; whatever else it asks for is in the token paid and comes out of its price");
    b.row(s, "Filled by", "anyone who holds an item of the collection; where the bid names no item, the one who fills it picks which");
    b.row(s, "Tokens are taken by", b.name(venue.spender));
    b.row(s, "The conduit", "moves tokens for whoever its owner opens it to; it can take no more than this account approves to it");
    b.bold(
        s,
        "Stopping a bid",
        format!("a bid {} has validated is filled without asking this account again, until the bid ends: removing this mandate does not stop it; taking the allowance back does", venue.name),
    );
    b.warnings.push(format!("a bid at {} can outlive this mandate: taking the allowance back stops it", venue.name));
    Ok(())
}

/// A venue of transfers at Circle's Gateway: each route, its recipient in
/// bold where it is not the account, Circle's fee cap, the deposits, and
/// what Circle's way of asking means for the owner. A route's token is one
/// the mandate limits without a payee list, its minter one this build knows,
/// its destination a chain this build can name, and its fee cap within the
/// token's cap on an operation.
fn gateway_rows(
    b: &mut Builder<'_>,
    s: usize,
    venue: &Venue,
    decoder: &Address,
    terms: &GatewayTerms,
    limits: &[(Address, U256, U256)],
    listed: &[Address],
) -> Result<(), String> {
    b.not_withdrawn("venue decoder", *decoder)?;
    b.row(s, "Transfers at", format!("{} (decoder {} verified in this build)", venue.name, decoder.to_checksum(None)));
    let mut deposited: Vec<Address> = Vec::new();
    for r in &terms.routes {
        let Some((_, per_op, budget)) = limits.iter().find(|l| l.0 == r.source_token) else {
            return Err(format!("the config for {} spends a token this mandate does not limit; refused", venue.name));
        };
        if listed.contains(&r.source_token) {
            return Err(format!("the config for {} spends a token whose payees this mandate lists; a transfer goes where its route says; refused", venue.name));
        }
        if !b.facts.gateway_minters.contains(&r.destination_contract) {
            return Err(format!(
                "the config for {} names {} as Gateway's minter on its destination, which this build does not know; refused",
                venue.name,
                r.destination_contract.to_checksum(None)
            ));
        }
        let Some(chain) = b.facts.gateway_domains.get(&r.destination_domain).cloned() else {
            return Err(format!("the config for {} sends to Circle's domain {}, which this build cannot name; refused", venue.name, r.destination_domain));
        };
        if r.max_fee > *per_op {
            return Err(format!(
                "the config for {} lets Circle take more fee on one transfer than this mandate lets one operation spend of the token; refused",
                venue.name
            ));
        }
        let what = format!("{} to {chain} (Circle's domain {}), as {} there", b.name(r.source_token), r.destination_domain, r.destination_token.to_checksum(None));
        if r.recipient.is_zero() {
            b.row(s, "May transfer", format!("{what}, to this account's own address there"));
            b.warnings.push(format!("a transfer to {chain} reaches this account only if the account exists there with your key as its root"));
        } else {
            b.bold(s, "May transfer", format!("{what}, to {}", b.name(r.recipient)));
        }
        b.row(s, "Circle's fee", format!("at most {} a transfer", b.token_amount(r.source_token, r.max_fee)));
        if terms.deposits && !deposited.contains(&r.source_token) {
            deposited.push(r.source_token);
            b.sold.push((r.source_token, venue.spender, *budget, venue.name.clone(), venue.kind.noun()));
        }
    }
    b.row(
        s,
        "Vouches",
        if terms.max_life.is_multiple_of(60) {
            format!("for a transfer at most {} minutes after it is registered", terms.max_life / 60)
        } else {
            format!("for a transfer at most {} seconds after it is registered", terms.max_life)
        },
    );
    b.row(s, "A transfer is charged", format!("its amount and its fee cap when it is registered; the charge is not given back: {RENEWS}"));
    if terms.deposits {
        b.row(
            s,
            "Deposits",
            format!(
                "the agent may deposit the tokens above into {}, up to the allowance below (one budget). A deposit is not charged: the funds stay this account's, held in Circle's wallet",
                b.name(venue.place)
            ),
        );
    } else {
        b.row(s, "Deposits", "none by the agent");
    }
    b.bold(
        s,
        "Circle asks once",
        "Circle asks this account once, when the agent asks for a transfer, and may read the chain up to 5 minutes late. A transfer Circle has accepted completes even if you revoke or pause this mandate",
    );
    b.bold(s, "Money in Gateway", "comes back by a Gateway transfer or by a withdrawal that waits about 7 days; the wallet is Circle's, and Circle can upgrade it");
    b.warnings.push(format!("a transfer {} has accepted completes even if this mandate is revoked or paused", venue.name));
    Ok(())
}

/// A venue of work paid through a job escrow: each address that may be hired
/// and each that may judge the work, in bold, since together they decide
/// where the money goes; how long a job may run; what is charged and what a
/// revocation does not reach. The token is the decoder's own, and the
/// mandate must limit it, without a payee list.
fn job_rows(
    b: &mut Builder<'_>,
    s: usize,
    venue: &Venue,
    decoder: &Address,
    (paid_in, terms, refunds): (Address, &JobTerms, bool),
    capped: &[(Address, U256)],
    listed: &[Address],
) -> Result<(), String> {
    b.not_withdrawn("venue decoder", *decoder)?;
    let Some((_, budget)) = capped.iter().find(|c| c.0 == paid_in) else {
        return Err(format!("{} is paid in a token this mandate does not limit; refused", venue.name));
    };
    if listed.contains(&paid_in) {
        return Err(format!("{} is paid in a token whose payees this mandate lists; a job pays the provider it names; refused", venue.name));
    }
    b.given_none.push(venue.spender);
    b.row(s, "Jobs at", format!("{} (decoder {} verified in this build)", venue.name, decoder.to_checksum(None)));
    let most = b.token_amount(paid_in, *budget);
    for provider in &terms.providers {
        b.bold(s, "May hire", format!("{}: a job the agent opens under this mandate can name it, and pay it up to the whole budget, {most}", b.name(*provider)));
    }
    for evaluator in &terms.evaluators {
        b.bold(s, "Judges the work", format!("{}: a job opened under this mandate is paid on its word, or the money comes back", b.name(*evaluator)));
    }
    b.row(s, "What is asked", "the agent writes what a job asks for, and nothing here reads it: a provider above can be paid for a job that asks for nothing");
    b.row(s, "A job ends", format!("at most {} after it is opened; the money of a job nobody judged comes back after its end, when anyone asks the escrow for it", span_text(u64::from(terms.max_life))));
    let back = if refunds {
        format!("when a job nobody judged has ended and the agent asks for its money, what comes back can be spent again; any other charge is not given back: {RENEWS}")
    } else {
        format!("the charge is not given back, also when the money comes back: {RENEWS}")
    };
    b.row(s, "A job is charged", format!("its price in {}, when the agent pays it into the escrow; {back}", b.name(paid_in)));
    b.row(s, "Earlier jobs", "a job opened before, by you or under another mandate, can be paid under this one until it ends, whoever it names");
    b.row(s, "Your allowance", format!("none is needed: leave none to {}, the agent approves each job's price itself", b.name(venue.spender)));
    b.bold(
        s,
        "Money in escrow",
        format!("is held by {}, whose administrator can replace its rules. Revoking or pausing this mandate stops the next job, not one already paid in", b.name(venue.place)),
    );
    b.warnings.push(format!("a job paid into {} goes on even if this mandate is revoked or paused", venue.name));
    Ok(())
}

/// What becomes of a venue's charge that is not given back. A budget without a period never renews,
/// and a total never does (#470).
pub const RENEWS: &str = "a budget is whole again when it renews, and a total counts it for good";

/// A venue of payment channels: each seller that may be paid, in bold; what
/// is charged and when; what a seller can still take, which ends with the
/// mandate; and how the rest comes back. The token is the decoder's own, and
/// the mandate must limit it, without a payee list.
fn channel_rows(
    b: &mut Builder<'_>,
    s: usize,
    venue: &Venue,
    decoder: &Address,
    (paid_in, terms): (Address, &ChannelTerms),
    capped: &[(Address, U256)],
    listed: &[Address],
) -> Result<(), String> {
    b.not_withdrawn("venue decoder", *decoder)?;
    let Some((_, budget)) = capped.iter().find(|c| c.0 == paid_in) else {
        return Err(format!("{} are paid in a token this mandate does not limit; refused", venue.name));
    };
    if listed.contains(&paid_in) {
        return Err(format!("{} are paid in a token whose payees this mandate lists; a channel pays the seller it names; refused", venue.name));
    }
    b.given_none.push(venue.spender);
    b.row(s, "Channels at", format!("{} (decoder {} verified in this build)", venue.name, decoder.to_checksum(None)));
    let most = b.token_amount(paid_in, *budget);
    for seller in &terms.receivers {
        b.bold(s, "May pay", format!("{}: channels can pay it up to the whole budget, {most}", b.name(*seller)));
    }
    b.row(
        s,
        "A deposit is charged",
        format!(
            "its amount in {}, when the agent registers it, at most {} before it is taken; the charge is not given back, also when the money comes back: {RENEWS}",
            b.name(paid_in),
            span_text(u64::from(terms.max_life))
        ),
    );
    b.row(s, "Each request", "is paid by a signature that charges nothing: together they are worth no more than the deposits charged");
    b.bold(
        s,
        "When this mandate ends",
        "or is revoked or paused, or its key is replaced, sellers can claim nothing more: what they earned and did not claim is lost to them",
    );
    b.row(
        s,
        "Money in channels",
        format!("is held by {}; what no seller claimed comes back to this account at most {} after it is asked for", b.name(venue.place), span_text(u64::from(terms.max_withdraw_delay))),
    );
    b.row(s, "Your allowance", format!("none is needed: leave none to {}", b.name(venue.spender)));
    b.row(s, "Channels need", "the validator of vouchers on this account, which you install once in an operation of its own");
    Ok(())
}

/// The venues of a trading mandate (issue #80), in the order of what can
/// hurt most. A venue is shown only when the build knows its decoder by
/// address and code, the laptop sent the config the mandate's hash names,
/// and that config is one the decoder allows and this code can read to the
/// last byte; anything else refuses the whole operation.
fn venue_rows(
    b: &mut Builder<'_>,
    s: usize,
    (venues, refunds): (&[(Address, B256, B256)], bool),
    targets: &[Address],
    capped: &[(Address, U256)],
    per_op: &[(Address, U256)],
    listed: &[Address],
) -> Result<(), String> {
    for (i, (decoder, code_hash, config_hash)) in venues.iter().enumerate() {
        let Some(venue) = b.facts.venues.get(decoder).cloned() else {
            return Err(format!("the trading venue {} is not one this build knows; refused", decoder.to_checksum(None)));
        };
        if venue.code_hash != *code_hash {
            return Err(format!("the mandate pins other code for {} than this build knows; refused", venue.name));
        }
        if venues[..i].iter().any(|v| v.0 == *decoder) {
            return Err("a trading venue twice in one mandate; refused".into());
        }
        if targets.iter().any(|t| *t == venue.place || *t == *decoder) {
            return Err(format!("this mandate lets the agent call {}'s own contract, {}; refused", venue.name, venue.kind.past_its_terms()));
        }
        let Some(config) = b.venue_configs.iter().find(|c| alloy_primitives::keccak256(c) == *config_hash) else {
            return Err(format!("the laptop did not send the config this mandate pins for {}; refused", venue.name));
        };
        // each kind's config in its own encoding; `app_data` is CoW's alone
        let refused = |e: String| format!("the config for {} {e}; refused", venue.name);
        let (app_data, max_life, pairs) = match venue.kind {
            VenueKind::CowSwap => {
                let CowTerms { app_data, max_life, pairs } = cow_terms(config).map_err(refused)?;
                (Some(app_data), Some(max_life), pairs)
            }
            VenueKind::OneInchLimitOrder => {
                let OneInchTerms { max_life, pairs } = one_inch_terms(config).map_err(refused)?;
                (None, Some(max_life), pairs)
            }
            // a swap is made at once: no lifetime
            VenueKind::SwapRouter02 => (None, None, swap_terms(config).map_err(refused)?.pairs),
            // no pairs and no prices: functions and their arguments, in rows of their own
            VenueKind::CallRules => {
                let terms = rules_terms(config).map_err(refused)?;
                rules_rows(b, s, &venue, decoder, &terms, capped, listed)?;
                continue;
            }
            // not a sale: a token paid for an item, in rows of their own
            VenueKind::SeaportBid => {
                let terms = seaport_terms(config).map_err(refused)?;
                seaport_rows(b, s, &venue, decoder, &terms, capped, listed)?;
                continue;
            }
            // transfers along routes, in rows of their own
            VenueKind::GatewayIntent => {
                let terms = gateway_terms(config).map_err(refused)?;
                let limits: Vec<(Address, U256, U256)> = capped
                    .iter()
                    .map(|(token, budget)| (*token, per_op.iter().find(|p| p.0 == *token).map_or(U256::ZERO, |p| p.1), *budget))
                    .collect();
                gateway_rows(b, s, &venue, decoder, &terms, &limits, listed)?;
                continue;
            }
            // work paid for, in rows of its own
            VenueKind::JobEscrow { paid_in } => {
                let terms = job_terms(config).map_err(refused)?;
                job_rows(b, s, &venue, decoder, (paid_in, &terms, refunds), capped, listed)?;
                continue;
            }
            // money paid in ahead, in rows of its own
            VenueKind::X402Channels { paid_in } => {
                let terms = channel_terms(config).map_err(refused)?;
                channel_rows(b, s, &venue, decoder, (paid_in, &terms), capped, listed)?;
                continue;
            }
        };
        b.not_withdrawn("venue decoder", *decoder)?;
        b.row(s, "Trading on", format!("{} (decoder {} verified in this build)", venue.name, decoder.to_checksum(None)));
        b.row(s, "Proceeds go to", "this account only");
        for (sell, buy, min_buy, per_sell) in pairs.iter() {
            // the policy registers an order only for a token it limits, and not for one
            // with a payee list: a pair it would never let through is not shown as allowed
            let Some((_, budget)) = capped.iter().find(|c| c.0 == *sell) else {
                return Err(format!("the config for {} sells a token this mandate does not limit; refused", venue.name));
            };
            b.sold.push((*sell, venue.spender, *budget, venue.name.clone(), venue.kind.noun()));
            if listed.contains(sell) {
                return Err(format!("the config for {} sells a token whose payees this mandate lists; what is sold goes to whoever fills the order; refused", venue.name));
            }
            let amount = |token: &Address, v: &U256| match b.facts.tokens.get(token) {
                Some(t) => format!("{} {}", format_units(*v, t.decimals), t.symbol),
                None => format!("{v} raw units of {} (unverified decimals)", token.to_checksum(None)),
            };
            b.row(
                s,
                "May sell",
                format!("{} for {}: never for less than {} per {}", b.name(*sell), b.name(*buy), amount(buy, min_buy), amount(sell, per_sell)),
            );
        }
        b.row(
            s,
            "Price",
            "not below the lowest price above; above it the agent picks. At worst it sells all its budgets allow at the lowest price",
        );
        match max_life {
            Some(max_life) => {
                b.row(
                    s,
                    "Orders live",
                    if max_life % 60 == 0 { format!("at most {} minutes", max_life / 60) } else { format!("at most {max_life} seconds") },
                );
                b.row(s, "An order is charged", format!("to the budget when it is registered, filled or not; the charge is not given back: {RENEWS}"));
            }
            None => {
                b.row(s, "A swap is", "made by the account itself, at once, through one pool of the pair that the agent picks; the agent calls nothing else there");
                b.row(s, "A swap is charged", format!("to the budget when it is sent, whether it goes through or not; the charge is not given back: {RENEWS}"));
            }
        }
        match app_data {
            Some(app_data) if app_data.is_zero() => b.row(s, "Order data", "none (appData is zero)"),
            Some(app_data) => order_data(b, s, &venue.name, app_data),
            None => {}
        }
        if venue.kind == VenueKind::OneInchLimitOrder {
            b.row(s, "An order is", "filled whole, once, or not at all; it carries no extension and calls nothing");
            b.row(s, "Filled by", "anyone who holds the order: at the lowest price above at worst");
        }
        b.row(s, "Tokens are taken by", b.name(venue.spender));
    }
    Ok(())
}

fn external_call(
    b: &mut Builder<'_>,
    s: usize,
    target: Address,
    value: U256,
    data: &[u8],
    acct: &EnrolledAccount,
    labels: &BTreeMap<Address, String>,
) -> Result<(), String> {
    let mut to = b.name(target);
    if let Some(l) = labels.get(&target) {
        to.push_str(&format!(" \"{l}\" (from the laptop — unverified)"));
    }
    b.row(s, "To", to);
    b.withdrawn_met(s, "this operation calls", target);
    if !value.is_zero() {
        // value to a contract the build knows is a parameter; to anything else it is a payment
        if b.facts.names.contains_key(&target) {
            b.row(s, "Send", format!("{} {}", format_ether(value), b.facts.native_symbol()));
        } else {
            b.bold(s, "Send", format!("{} {} to an address this build does not know", format_ether(value), b.facts.native_symbol()));
        }
    }
    if data.is_empty() {
        if value.is_zero() {
            b.row(s, "Call", "empty (no value, no data)");
        }
        return Ok(());
    }
    if data.len() < 4 {
        return Err("an external call with data shorter than a selector; refused".into());
    }
    let selector: [u8; 4] = data[..4].try_into().expect("4");
    if selector == SELECTOR_INCREMENT && data.len() == 4 && b.facts.demo_counter == Some(target) {
        b.row(s, "Call", "increment()");
        return Ok(());
    }
    if (selector == SELECTOR_ERC20_TRANSFER || selector == SELECTOR_ERC20_APPROVE) && data.len() == 68 {
        if data[4..16] != [0u8; 12] {
            return Err("an ERC-20 call with a non-canonical address word; refused".into());
        }
        let who = Address::from_slice(&data[16..36]);
        let raw = U256::from_be_slice(&data[36..68]);
        let amount = b.allowance_amount(target, raw);
        if selector == SELECTOR_ERC20_TRANSFER {
            // tokens are payments too: plain only to a contract the build knows
            if b.facts.names.contains_key(&who) {
                b.row(s, "Call", format!("ERC-20 transfer to {}: {amount}", b.name(who)));
            } else {
                b.bold(s, "ERC-20 transfer", format!("{amount} to {}, an address this build does not know", who.to_checksum(None)));
            }
        } else {
            b.approvals.push((target, who, raw));
            match b.sold.iter().find(|v| v.0 == target && v.1 == who && raw <= v.2) {
                // the allowance that goes with a trading mandate of this operation
                Some(v) => {
                    let text = if raw.is_zero() {
                        format!("{} — taken back", b.name(who))
                    } else {
                        format!("{} may take {amount} for {} at {}: at most one budget of this token", b.name(who), v.4, v.3)
                    };
                    b.row(s, "Allowance to the venue", text)
                }
                // the allowance a paymaster of this operation's mandate takes its bill through; one past
                // the budget, or of another token, is refused once every call is read
                None if b.paymasters.iter().any(|p| p.0 == who && (raw.is_zero() || (p.1 == target && raw <= p.2))) => {
                    let text = if raw.is_zero() {
                        format!("{} — taken back", b.name(who))
                    } else {
                        format!("{} may take {amount} for gas: at most one budget of this token, whatever the mandate charges", b.name(who))
                    };
                    b.row(s, "Allowance to the paymaster", text)
                }
                // an approval hands spending rights to a third party
                None => b.bold(s, "ERC-20 approve", format!("{} may spend {amount} of this token", b.name(who))),
            }
        }
        return Ok(());
    }
    // The guardian of a mandate, on a policy that has one (#251)
    if b.facts.guardian_policy_modules.contains(&target) && (selector == SELECTOR_SET_GUARDIAN || selector == SELECTOR_PAUSE) {
        return guardian_call(b, s, selector, value, data, acct);
    }
    // Wrapped ether, on the token the build knows as such and nowhere else
    // (#213): `deposit()` wraps the value sent with it, `withdraw(uint256)`
    // gives it back. Both move value between the account's own two forms of
    // it. The same selectors on any other address stay undecoded.
    if b.facts.wrapped_native.contains(&target) {
        let symbol = b.facts.tokens.get(&target).map_or_else(|| "the wrapped token".to_string(), |t| t.symbol.clone());
        if selector == SELECTOR_WETH_DEPOSIT && data.len() == 4 {
            if value.is_zero() {
                b.row(s, "Wrap", format!("nothing: deposit() with no value sent, the account's {symbol} does not change"));
            } else {
                b.row(s, "Wrap", format!("{} {} into {symbol}, kept by this account", format_ether(value), b.facts.native_symbol()));
            }
            return Ok(());
        }
        if selector == SELECTOR_WETH_WITHDRAW && data.len() == 36 {
            if !value.is_zero() {
                return Err(format!("a withdraw of {symbol} that also sends value; refused"));
            }
            let amount = b.token_amount(target, U256::from_be_slice(&data[4..36]));
            b.row(s, "Unwrap", format!("{amount} into {}, kept by this account", b.facts.native_symbol()));
            return Ok(());
        }
    }
    if b.facts.venues.values().any(|v| matches!(v.kind, VenueKind::X402Channels { .. }) && v.place == target)
        && channel_withdrawal(b, s, selector, value, data, acct.account)?
    {
        return Ok(());
    }
    // A direct `increaseAllowance` or `permit` gives a spender an allowance as `approve` does, and
    // is named as that (#589). What is signed does not change: this version holds no such
    // allowance to a mandate, so it is refused as a call it does not decode is, and expert mode
    // shows it in bold with a warning.
    let named = allowance_named(b, target, selector, data, acct.account);
    if !acct.expert_mode {
        return Err(match named {
            Some((call, gives)) => format!(
                "a call to {} is {call}: {gives}. This version signs an allowance given by `approve` only; refused (expert mode is off)",
                target.to_checksum(None)
            ),
            None => format!(
                "a call to {} with function 0x{} this version cannot decode; from the root key it can move everything the account holds (expert mode is off)",
                target.to_checksum(None),
                hex(&selector)
            ),
        });
    }
    if let Some((call, gives)) = named {
        b.bold(s, call, gives);
        b.warnings.push(format!("an {call}, which this version holds to no mandate, allowed by expert mode"));
        return Ok(());
    }
    b.bold(
        s,
        "Unknown call",
        format!("function 0x{}, {} bytes — this calls an unknown contract that can move everything this account holds", hex(&selector), data.len()),
    );
    b.warnings.push("an unknown external call, allowed by expert mode".into());
    Ok(())
}

/// The payer's two calls at the escrow of payment channels: ask back what no seller claimed, and
/// bring it once the channel's delay is over. The escrow pays the channel's payer and nobody else,
/// so only a channel of this account's is shown. `false`: another call.
fn channel_withdrawal(b: &mut Builder<'_>, s: usize, selector: [u8; 4], value: U256, data: &[u8], account: Address) -> Result<bool, String> {
    let canonical = |encoded: Vec<u8>| if encoded == data { Ok(()) } else { Err("a channel's withdrawal is not canonical; refused".to_string()) };
    let (config, amount) = match selector {
        IX402Escrow::initiateWithdrawCall::SELECTOR => {
            let c = IX402Escrow::initiateWithdrawCall::abi_decode_validate(data).map_err(|e| format!("initiateWithdraw: {e}"))?;
            canonical(c.abi_encode())?;
            (c.config, Some(U256::from(c.amount)))
        }
        IX402Escrow::finalizeWithdrawCall::SELECTOR => {
            let c = IX402Escrow::finalizeWithdrawCall::abi_decode_validate(data).map_err(|e| format!("finalizeWithdraw: {e}"))?;
            canonical(c.abi_encode())?;
            (c.config, None)
        }
        _ => return Ok(false),
    };
    if config.payer != account {
        return Err(format!("a withdrawal from a payment channel of {}, not of this account; refused", config.payer.to_checksum(None)));
    }
    if !value.is_zero() {
        return Err("a withdrawal from a payment channel that also sends value; refused".into());
    }
    let seller = b.name(config.receiver);
    match amount {
        Some(amount) => {
            let delay = span_text(u64::try_from(config.withdrawDelay).map_err(|e| format!("a channel's withdrawal delay: {e}"))?);
            let amount = b.token_amount(config.token, amount);
            b.row(s, "Ask back from a channel", format!("{amount} of {}, paid in for {seller}: it can be brought to this account {delay} from now", b.name(config.token)));
            b.row(s, "Until then", "the seller can still claim what it holds vouchers for, if this account still answers for them");
        }
        None => b.row(s, "Bring back from a channel", format!("what was asked back of {}, paid in for {seller}: to this account", b.name(config.token))),
    }
    Ok(true)
}

/// A direct `increaseAllowance(spender, added)` or EIP-2612 `permit(holder, spender, value,
/// deadline, v, r, s)` on `token`, in its canonical encoding: the row's name and what the call
/// gives (#589). Any other call, and either of the two in another shape, is `None`.
fn allowance_named(b: &Builder<'_>, token: Address, selector: [u8; 4], data: &[u8], account: Address) -> Option<(&'static str, String)> {
    let address = |word: &[u8]| (word[..12] == [0u8; 12]).then(|| Address::from_slice(&word[12..]));
    if selector == SELECTOR_ERC20_INCREASE_ALLOWANCE && data.len() == 68 {
        let who = address(&data[4..36])?;
        let added = b.allowance_amount(token, U256::from_be_slice(&data[36..68]));
        return Some(("ERC-20 increaseAllowance", format!("{} may spend {added} more of this token than it may now", b.name(who))));
    }
    if selector == SELECTOR_ERC20_PERMIT && data.len() == 228 {
        let (holder, who) = (address(&data[4..36])?, address(&data[36..68])?);
        let amount = b.allowance_amount(token, U256::from_be_slice(&data[68..100]));
        let whose = if holder == account { "this account".to_string() } else { format!("{}, not by this account", b.name(holder)) };
        return Some(("ERC-20 permit", format!("{} may spend {amount} of this token held by {whose}: the holder's signed word, sent here", b.name(who))));
    }
    None
}

/// `setGuardian(id, guardian)` and `pause(account, id, module, paused)` of a
/// policy with a guardian per mandate (#251, decision 2), sent by the
/// account: the owner names a mandate's guardian, or pauses one of its
/// modules, or lifts the pause. The canonical encoding only.
fn guardian_call(
    b: &mut Builder<'_>,
    s: usize,
    selector: [u8; 4],
    value: U256,
    data: &[u8],
    acct: &EnrolledAccount,
) -> Result<(), String> {
    if !value.is_zero() {
        return Err("a call to the policy's guardian functions that also sends value; refused".into());
    }
    let words: Vec<&[u8]> = data[4..].chunks(32).collect();
    let address = |w: &[u8]| (w[..12] == [0u8; 12]).then(|| Address::from_slice(&w[12..]));
    // a permission id is four bytes at the head of its word
    let permission = |w: &[u8]| (w[4..] == [0u8; 28]).then(|| hex(&w[..4]));
    let refused = || Err::<(), String>("a call to the policy's guardian functions not in its canonical encoding; refused".into());
    if selector == SELECTOR_SET_GUARDIAN {
        if data.len() != 4 + 64 {
            return refused();
        }
        let (Some(id), Some(guardian)) = (permission(words[0]), address(words[1])) else { return refused() };
        // removing the brake stands out as much as naming who holds it
        if guardian.is_zero() {
            b.bold(s, "Guardian", format!("none for permission 0x{id}: a guardian named before can no longer pause its modules"));
        } else {
            b.bold(
                s,
                "Guardian",
                format!(
                    "{} for permission 0x{id}: it may pause a shape judge or a venue of this mandate, which stops the agent's use of it, and lift its own pauses, never the owner's; it cannot widen the mandate or move funds",
                    b.name(guardian)
                ),
            );
        }
        return Ok(());
    }
    if data.len() != 4 + 128 {
        return refused();
    }
    let (Some(account), Some(id), Some(module)) = (address(words[0]), permission(words[1]), address(words[2])) else { return refused() };
    let pause = match (words[3][..31] == [0u8; 31], words[3][31]) {
        (true, 1) => true,
        (true, 0) => false,
        _ => return refused(),
    };
    let what = if pause { "the policy refuses its calls until the pause is lifted; the rest of the mandate runs" } else { "its calls are allowed again" };
    let label = if pause { "Pause" } else { "Lift pause" };
    if account == acct.account {
        // a lift lets the agent use the module again: it stands out
        let text = format!("{} in permission 0x{id}: {what}", b.name(module));
        if pause {
            b.row(s, label, text);
        } else {
            b.bold(s, label, text);
        }
    } else {
        // the account as the guardian another account's owner named
        b.bold(s, format!("{label}, as guardian"), format!("{} in permission 0x{id} of the account {}: {what}", b.name(module), account.to_checksum(None)));
    }
    Ok(())
}

/// The shortest and the longest delay `TimelockedP256RecoveryValidator` takes, in seconds.
pub const RECOVERY_DELAYS: std::ops::RangeInclusive<u64> = 600..=2_592_000;

/// One day. A recovery key's delay under it is too little time for an owner
/// to see a start that is not theirs and to stop it: this review says so in a
/// row of its own, and the CLI refuses to install one outside the test
/// networks (AK8-17 of the eighth audit). The contract's own least stays ten
/// minutes, which a test needs.
pub const SHORT_RECOVERY_DELAY: u64 = 86_400;

/// The delay behind the key in that validator's install data: one word, within its bounds.
fn recovery_delay(word: &[u8]) -> Option<u64> {
    let word: [u8; 32] = word.try_into().ok()?;
    u64::try_from(U256::from_be_bytes(word)).ok().filter(|d| RECOVERY_DELAYS.contains(d))
}

/// A span of time in the largest unit that holds it whole: `3 days`, `36 hours`, `90 minutes`, `601 seconds`.
pub fn span_text(seconds: u64) -> String {
    let (n, unit) = [(86_400, "day"), (3_600, "hour"), (60, "minute")]
        .into_iter()
        .find(|(size, _)| seconds != 0 && seconds.checked_rem(*size) == Some(0))
        .and_then(|(size, unit)| Some((seconds.checked_div(size)?, unit)))
        .unwrap_or((seconds, "second"));
    format!("{n} {unit}{}", if n == 1 { "" } else { "s" })
}

fn decode_pubkey(data: &[u8]) -> Option<PublicKey> {
    if data.len() != 64 {
        return None;
    }
    let pk = PublicKey { x: data[..32].try_into().ok()?, y: data[32..].try_into().ok()? };
    hw_signer::valid_public_key(&pk).then_some(pk)
}

/// `0x02 ‖ id ‖ 0×16`: the tail is not shown, so it must be zero.
fn clean_permission_vid(vid: FixedBytes<21>) -> Result<(), String> {
    if vid.0[0] == VALIDATION_TYPE_PERMISSION && vid.0[5..] != [0u8; 16] {
        return Err("a permission id with non-zero trailing bytes; refused".into());
    }
    Ok(())
}

fn vid_text(vid: FixedBytes<21>) -> String {
    match vid.0[0] {
        VALIDATION_TYPE_PERMISSION => format!("permission 0x{}", hex(&vid.0[1..5])),
        VALIDATION_TYPE_VALIDATOR => format!("validator {}", Address::from_slice(&vid.0[1..21]).to_checksum(None)),
        other => format!("validation type 0x{other:02x}"),
    }
}

/// What an allow-list entry for a known approval-like function lets the agent
/// grant (#176): rights another address keeps after the call, which a revoke
/// of the mandate does not end unless the policy reads the function.
fn operator_grant(sel: [u8; 4]) -> Option<&'static str> {
    match sel {
        SELECTOR_SET_APPROVAL_FOR_ALL => Some(
            "lets the agent make an address the operator of all its tokens there; the agent must withdraw it in the same operation (an AgentPolicy from before 2026-11-25 lets it stand)",
        ),
        SELECTOR_SET_OPERATOR => Some(
            "setOperator (ERC-6909): lets the agent make an address the operator of all its tokens there; the agent must withdraw it in the same operation (an AgentPolicy built before this rule lets it stand)",
        ),
        // Grants of lending protocols. The policy does not read them: one stands
        // until the owner withdraws it, and a revoke of the mandate does not end it.
        SELECTOR_SET_AUTHORIZATION => Some(
            "setAuthorization (Morpho Blue): lets the agent authorize an address to act on the account's positions there; the policy does not read this call, so the grant stands after the operation and after a revoke of the mandate",
        ),
        SELECTOR_COMET_ALLOW => Some(
            "allow (Compound III): lets the agent make an address a manager of the account's position in that market; the policy does not read this call, so the grant stands after the operation and after a revoke of the mandate",
        ),
        SELECTOR_APPROVE_DELEGATION => Some(
            "approveDelegation (Aave): lets the agent let an address borrow against the account's collateral, up to an amount the agent picks, and the debt is the account's; the policy does not read this call, so the grant stands after the operation and after a revoke of the mandate",
        ),
        _ => None,
    }
}

/// `setAuthorization(address,bool)` of Morpho Blue.
const SELECTOR_SET_AUTHORIZATION: [u8; 4] = [0xee, 0xce, 0xa0, 0x00];
/// `allow(address,bool)` of Compound III (Comet).
const SELECTOR_COMET_ALLOW: [u8; 4] = [0x11, 0x04, 0x96, 0xe5];
/// `approveDelegation(address,uint256)` of Aave's debt tokens.
const SELECTOR_APPROVE_DELEGATION: [u8; 4] = [0xc0, 0x4a, 0x8a, 0x10];

/// `setApprovalForAll(address,bool)` of ERC-721 and ERC-1155.
const SELECTOR_SET_APPROVAL_FOR_ALL: [u8; 4] = [0xa2, 0x2c, 0xb4, 0x65];
/// `setOperator(address,bool)` of ERC-6909.
const SELECTOR_SET_OPERATOR: [u8; 4] = [0x55, 0x8a, 0x72, 0x97];
/// `approve(address,uint256,uint256)` of ERC-6909.
const SELECTOR_ERC6909_APPROVE: [u8; 4] = [0x42, 0x6a, 0x84, 0x93];
/// `transfer(address,uint256,uint256)` of ERC-6909.
const SELECTOR_ERC6909_TRANSFER: [u8; 4] = [0x09, 0x5b, 0xcd, 0xb6];
/// `transferFrom(address,address,uint256,uint256)` of ERC-6909.
const SELECTOR_ERC6909_TRANSFER_FROM: [u8; 4] = [0xfe, 0x99, 0x04, 0x9a];
/// `authorizeOperator(address)` of ERC-777: no mandate lists it.
const SELECTOR_AUTHORIZE_OPERATOR: [u8; 4] = [0x95, 0x9b, 0x8c, 0x3f];
/// `onInstall(bytes)` and `onUninstall(bytes)` of an ERC-7579 module.
const SELECTOR_MODULE_ON_INSTALL: [u8; 4] = [0x6d, 0x61, 0xfe, 0x70];
const SELECTOR_MODULE_ON_UNINSTALL: [u8; 4] = [0x8a, 0x91, 0xb0, 0xe3];

fn selector_name(sel: [u8; 4]) -> String {
    let name = match sel {
        s if s == IKernel::executeCall::SELECTOR => Some("execute"),
        s if s == IKernel::changeRootValidatorCall::SELECTOR => Some("changeRootValidator"),
        s if s == IKernel::installValidationsCall::SELECTOR => Some("installValidations"),
        s if s == IKernel::uninstallValidationCall::SELECTOR => Some("uninstallValidation"),
        s if s == IKernel::grantAccessCall::SELECTOR => Some("grantAccess"),
        SELECTOR_MODULE_ON_INSTALL => Some("onInstall"),
        SELECTOR_MODULE_ON_UNINSTALL => Some("onUninstall"),
        SELECTOR_INCREMENT => Some("increment"),
        SELECTOR_ERC20_TRANSFER => Some("transfer"),
        SELECTOR_ERC20_APPROVE => Some("approve"),
        [0x39, 0x50, 0x93, 0x51] => Some("increaseAllowance"),
        [0x23, 0xb8, 0x72, 0xdd] => Some("transferFrom"),
        SELECTOR_SET_APPROVAL_FOR_ALL => Some("setApprovalForAll"),
        [0x95, 0x9b, 0x8c, 0x3f] => Some("authorizeOperator"),
        [0x55, 0x8a, 0x72, 0x97] => Some("setOperator"),
        [0x27, 0xdd, 0xae, 0x76] => Some("orderRegister"),
        SELECTOR_SAFE_EXEC => Some("execTransaction"),
        SELECTOR_MULTI_SEND => Some("multiSend"),
        // the policy's two calls for x402: a payment registered, an unused one given back
        [0x49, 0x93, 0xd6, 0x16] => Some("x402Authorize"),
        [0xf3, 0xea, 0x18, 0x3e] => Some("x402Reclaim"),
        // and one for a venue: what it gives back returns to the budget
        SELECTOR_VENUE_RECLAIM => Some("venueReclaim"),
        [0, 0, 0, 0] => Some("plain value transfer"),
        _ => None,
    };
    match name {
        Some(n) => format!("{n} (0x{})", hex(&sel)),
        None => format!("0x{}", hex(&sel)),
    }
}

/// §6.3 text rules: printable ASCII plus spaces, at most 32 characters.
pub(crate) fn clean_label(l: &str) -> Option<String> {
    (l.len() <= 32 && plain_text(l)).then(|| l.to_string())
}

/// Printable ASCII, not empty: no homoglyphs, no bidirectional controls.
pub(crate) fn plain_text(l: &str) -> bool {
    !l.is_empty() && l.bytes().all(|b| (0x20..=0x7e).contains(&b))
}

/// Wei as ETH, without trailing zeros: `0.00102 ETH`, `1 ETH`.
fn format_ether(wei: U256) -> String {
    format_units(wei, 18)
}

/// An integer amount with `decimals` decimal places, without trailing zeros.
fn format_units(amount: U256, decimals: u8) -> String {
    let d = decimals as usize;
    let digits = amount.to_string();
    let digits = if digits.len() <= d { format!("{}{digits}", "0".repeat(d.saturating_add(1).saturating_sub(digits.len()))) } else { digits };
    let (int, frac) = digits.split_at(digits.len().saturating_sub(d));
    let frac = frac.trim_end_matches('0');
    if frac.is_empty() { int.to_string() } else { format!("{int}.{frac}") }
}

fn split(word: B256) -> (u128, u128) {
    (u128::from_be_bytes(word.0[..16].try_into().expect("16")), u128::from_be_bytes(word.0[16..].try_into().expect("16")))
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// `YYYY-MM-DD HH:MM:SS` from unix seconds (proleptic Gregorian, no leap seconds).
fn utc(t: u64) -> String {
    let secs = t % 86_400;
    // Howard Hinnant's civil_from_days, every step checked
    let civil = || -> Option<(i64, i64, i64)> {
        let days = i64::try_from(t / 86_400).ok()?;
        let z = days.checked_add(719_468)?;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = doe.checked_sub(doe / 1460)?.checked_add(doe / 36_524)?.checked_sub(doe / 146_096)? / 365;
        let y = era.checked_mul(400)?.checked_add(yoe)?;
        let doy = doe.checked_sub(yoe.checked_mul(365)?.checked_add(yoe / 4)?.checked_sub(yoe / 100)?)?;
        let mp = doy.checked_mul(5)?.checked_add(2)? / 153;
        let d = doy.checked_sub(mp.checked_mul(153)?.checked_add(2)? / 5)?.checked_add(1)?;
        let m = if mp < 10 { mp.checked_add(3)? } else { mp.checked_sub(9)? };
        let y = if m <= 2 { y.checked_add(1)? } else { y };
        Some((y, m, d))
    };
    match civil() {
        Some((y, m, d)) => format!("{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02}", secs / 3600, secs % 3600 / 60, secs % 60),
        // no u64 of seconds gets here; a date is never shown wrong
        None => format!("second {t} of the unix era"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel;
    use crate::request::SignRequest;
    use crate::user_op::PackedUserOp;
    use alloy_primitives::address;

    type ValidationIdBytes = FixedBytes<21>;

    const ENTRY: Address = address!("0000000071727De22E5E9d8BAf0edAc6f37da032");
    const ACCOUNT: Address = address!("D62Dd4afD4e77cDFA6f8eaD1D2655745cF5af628");
    const COUNTER: Address = address!("1000000000000000000000000000000000000001");
    const VALIDATOR: Address = address!("2000000000000000000000000000000000000002");
    const RECOVERY: Address = address!("3000000000000000000000000000000000000003");
    const POLICY: Address = address!("4000000000000000000000000000000000000004");
    const SIGNER: Address = address!("5000000000000000000000000000000000000005");
    /// A stand-in ERC-20 for the tests that name a token on an allow-list.
    const TOKEN: Address = address!("7000000000000000000000000000000000000007");
    const PAYMASTER: Address = address!("6000000000000000000000000000000000000006");
    const NOW: u64 = 1_800_000_000;

    fn key(n: u8) -> PublicKey {
        let sk = p256::ecdsa::SigningKey::from_bytes(&[n; 32].into()).unwrap();
        let p = sk.verifying_key().to_sec1_point(false);
        PublicKey { x: p.x().unwrap().as_slice().try_into().unwrap(), y: p.y().unwrap().as_slice().try_into().unwrap() }
    }

    fn facts() -> Facts {
        let mut names = BTreeMap::new();
        names.insert(COUNTER, "demo counter".to_string());
        names.insert(VALIDATOR, "P256Validator".to_string());
        names.insert(RECOVERY, "P256RecoveryValidator".to_string());
        names.insert(POLICY, "AgentPolicy".to_string());
        names.insert(SIGNER, "P256Signer".to_string());
        names.insert(PAYMASTER, "WhitelistPaymaster".to_string());
        Facts {
            names,
            sponsoring_paymasters: vec![PAYMASTER],
            recovery_validators: vec![RECOVERY],
            timelocked_recovery_validators: vec![],
            voucher_validators: vec![],
            validator_modules: vec![VALIDATOR],
            demo_counter: Some(COUNTER),
            policy_modules: vec![POLICY],
            payee_policy_modules: vec![POLICY],
            signer_modules: vec![SIGNER],
            tokens: BTreeMap::new(),
            entry_point: None,
            trading_policy_modules: vec![POLICY],
            id_policy_modules: vec![POLICY],
            wrapped_native: vec![],
            venues: BTreeMap::new(),
            gateway_minters: vec![],
            gateway_domains: BTreeMap::new(),
            native: None,
            shape_policy_modules: vec![],
            shape_judges: BTreeMap::new(),
            guardian_policy_modules: vec![],
            face_policy_modules: vec![],
            carry_policy_modules: BTreeMap::new(),
            total_policy_modules: vec![],
            brake_policy_modules: vec![],
            id_payee_policy_modules: vec![],
            gas_policy_modules: vec![],
            withdrawn: BTreeMap::new(),
        }
    }

    fn enrolled() -> Vec<EnrolledAccount> {
        let mut e = EnrolledAccount::new(31337, ENTRY, ACCOUNT);
        e.validator = Some(VALIDATOR);
        vec![e]
    }

    fn op(call_data: Bytes) -> PackedUserOp {
        PackedUserOp {
            sender: ACCOUNT,
            nonce: U256::from(7),
            init_code: Bytes::new(),
            call_data,
            account_gas_limits: kernel::pack_gas(300_000, 150_000),
            pre_verification_gas: U256::from(60_000),
            gas_fees: kernel::pack_gas(1_000_000, 20_000_000_000), // 20 gwei max fee → 0.0102 ETH max cost
            paymaster_and_data: Bytes::new(),
        }
    }

    fn request(op: &PackedUserOp) -> (Vec<u8>, String) {
        let mut labels = BTreeMap::new();
        labels.insert(COUNTER, "demo counter".to_string());
        let bytes = SignRequest::new(op, ENTRY, 31337, NOW + 120, Some("owner operation (root)".into()), labels, None).to_bytes();
        let c = commitment(&bytes);
        (bytes, c)
    }

    fn open(op: &PackedUserOp) -> Review {
        let (bytes, c) = request(op);
        open_request(&bytes, &c, NOW, &enrolled(), &facts())
    }

    // --- a trading mandate (issue #80) ---

    const USD: Address = address!("7000000000000000000000000000000000000007");
    const WETH: Address = address!("8000000000000000000000000000000000000008");
    const DECODER: Address = address!("9000000000000000000000000000000000000009");
    const SETTLEMENT: Address = address!("a00000000000000000000000000000000000000a");
    const RELAYER: Address = address!("b00000000000000000000000000000000000000b");
    const DECODER_CODE: B256 = B256::repeat_byte(0xc0);

    fn trading_facts() -> Facts {
        let mut f = facts();
        f.tokens.insert(USD, Token { symbol: "USDC".into(), decimals: 6, domain: B256::repeat_byte(9) });
        f.tokens.insert(WETH, Token { symbol: "WETH".into(), decimals: 18, domain: B256::repeat_byte(8) });
        f.names.insert(USD, "USDC".into());
        f.names.insert(WETH, "WETH".into());
        f.names.insert(RELAYER, "CoW Swap vault relayer".into());
        f.venues.insert(
            DECODER,
            Venue { name: "CoW Swap".into(), kind: VenueKind::CowSwap, code_hash: DECODER_CODE, place: SETTLEMENT, spender: RELAYER },
        );
        f
    }

    /// At least 0.0002 WETH for each USDC, orders of 30 minutes at most.
    fn cow() -> Bytes {
        kernel::cow_config(B256::ZERO, 1800, &[(USD, WETH, U256::from(200_000_000_000_000u64), U256::from(1_000_000))])
    }

    fn trading_params() -> kernel::PolicyParams {
        kernel::PolicyParams {
            targets: vec![POLICY],
            selectors: vec![FixedBytes::from([0x27, 0xdd, 0xae, 0x76])],
            max_value_per_op: 0,
            budget: 10u128.pow(16),
            valid_until: NOW + 30 * 86_400,
            tokens: vec![(USD, 200_000_000, 1_000_000_000, B256::ZERO)],
            valid_after: 0,
            payees: vec![],
        }
    }

    /// The review of an operation that installs a trading mandate, with the
    /// configs the laptop sends beside it.
    fn open_trading(params: &kernel::PolicyParams, trading: &kernel::Trading, sent: Vec<Bytes>, f: &Facts) -> Review {
        let perm = FixedBytes::from([0x74, 0x72, 0x61, 0x64]);
        let pdata = kernel::permission_data_with_trading(POLICY, params, trading, SIGNER, &key(2));
        let mut o = op(kernel::execute_batch_calldata(vec![
            (ACCOUNT, U256::ZERO, kernel::install_permission_calldata(perm, pdata, 1)),
            (ACCOUNT, U256::ZERO, kernel::grant_execute_calldata(perm)),
        ]));
        o.gas_fees = kernel::pack_gas(1, 1);
        let bytes = SignRequest::new(&o, ENTRY, 31337, NOW + 120, None, BTreeMap::new(), None).with_venue_configs(sent).to_bytes();
        open_request(&bytes, &commitment(&bytes), NOW, &enrolled(), f)
    }

    /// #251: a mandate with shape judges pinned, opened as `open_trading` opens one.
    fn open_shaped(params: &kernel::PolicyParams, shapes: &[(Address, B256)], f: &Facts) -> Review {
        let perm = FixedBytes::from([0x73, 0x68, 0x70, 0x31]);
        let pdata = kernel::permission_data_shaped(POLICY, params, &kernel::Trading::default(), shapes, SIGNER, &key(2));
        let mut o = op(kernel::execute_batch_calldata(vec![
            (ACCOUNT, U256::ZERO, kernel::install_permission_calldata(perm, pdata, 1)),
            (ACCOUNT, U256::ZERO, kernel::grant_execute_calldata(perm)),
        ]));
        o.gas_fees = kernel::pack_gas(1, 1);
        let bytes = SignRequest::new(&o, ENTRY, 31337, NOW + 120, None, BTreeMap::new(), None).to_bytes();
        open_request(&bytes, &commitment(&bytes), NOW, &enrolled(), f)
    }

    fn open_faced(params: &kernel::PolicyParams, face: Option<(Address, u8)>, f: &Facts) -> Review {
        let perm = FixedBytes::from([0x66, 0x61, 0x63, 0x65]);
        let pdata = kernel::permission_data_faced(POLICY, params, &kernel::Trading::default(), &[], face, SIGNER, &key(2));
        open_install(perm, pdata, f)
    }

    fn open_install(perm: FixedBytes<4>, pdata: Bytes, f: &Facts) -> Review {
        let mut o = op(kernel::execute_batch_calldata(vec![
            (ACCOUNT, U256::ZERO, kernel::install_permission_calldata(perm, pdata, 1)),
            (ACCOUNT, U256::ZERO, kernel::grant_execute_calldata(perm)),
        ]));
        o.gas_fees = kernel::pack_gas(1, 1);
        let bytes = SignRequest::new(&o, ENTRY, 31337, NOW + 120, None, BTreeMap::new(), None).to_bytes();
        open_request(&bytes, &commitment(&bytes), NOW, &enrolled(), f)
    }

    /// #251, Arc: where USDC is the native token and an ERC-20 over one
    /// balance, a mandate may name that ERC-20 as the native face, and its
    /// limit's charges count against the native limits too: one budget, shown
    /// as such in place of the note on two doors. The face must be the one
    /// this build knows for the chain, at its decimals, one of the mandate's
    /// limited tokens, on a policy that takes a face; anything else is
    /// refused, as is a face whose two words are malformed.
    #[test]
    fn the_native_face_is_one_budget_where_the_build_knows_it() {
        let mut arc = trading_facts();
        arc.native = Some(Native { symbol: "USDC".into(), token: Some(USD) });
        arc.face_policy_modules.push(POLICY);
        // a token the agent transfers has a payee list (#514)
        let mk = |targets: Vec<Address>, selector: [u8; 4], tokens: Vec<(Address, u128, u128, B256)>| kernel::PolicyParams {
            selectors: vec![FixedBytes::from(selector); targets.len()],
            payees: tokens.iter().filter(|t| targets.contains(&t.0)).map(|t| (t.0, vec![COUNTER])).collect(),
            targets,
            max_value_per_op: 10u128.pow(17),
            budget: 10u128.pow(18),
            valid_until: NOW + 30 * 86_400,
            tokens,
            valid_after: 0,
        };
        let params = mk(vec![USD], SELECTOR_ERC20_TRANSFER, vec![(USD, 1_000_000, 10_000_000, B256::ZERO)]);
        let refused = |r: &Review, why: &str| assert!(matches!(&r.verdict, Verdict::Refuse(m) if m.contains(why)), "{why}: {:?}", r.verdict);

        let r = open_faced(&params, Some((USD, 6)), &arc);
        assert!(!matches!(r.verdict, Verdict::Refuse(_)), "{:?}", r.verdict);
        let t = r.text();
        assert!(t.contains("! One budget: USDC is this chain's gas token and also the token"), "{t}");
        assert!(!t.contains("One balance"), "{t}");
        // without the face: the note on two doors, as before
        assert!(open_faced(&params, None, &arc).text().contains("! One balance:"));

        // other decimals than the build knows; another token; a chain without a face
        refused(&open_faced(&params, Some((USD, 18)), &arc), "from 18 decimals");
        let weth_params = mk(vec![USD, WETH], SELECTOR_ERC20_TRANSFER, vec![(USD, 1_000_000, 10_000_000, B256::ZERO), (WETH, 1, 1, B256::ZERO)]);
        refused(&open_faced(&weth_params, Some((WETH, 18)), &arc), "knows no such face");
        let mut ether_chain = arc.clone();
        ether_chain.native = None;
        refused(&open_faced(&params, Some((USD, 6)), &ether_chain), "knows no such face");
        // a policy not known to take a face; a face that is not a limited token
        let mut older = arc.clone();
        older.face_policy_modules.clear();
        refused(&open_faced(&params, Some((USD, 6)), &older), "not known to take one");
        let unlimited = mk(vec![COUNTER], SELECTOR_INCREMENT, vec![]);
        refused(&open_faced(&unlimited, Some((USD, 6)), &arc), "not one of its limited tokens");
        // the face's words malformed: high bits on the address, decimals past a byte
        let pdata = kernel::permission_data_faced(POLICY, &params, &kernel::Trading::default(), &[], Some((USD, 6)), SIGNER, &key(2));
        let entries = Vec::<Bytes>::abi_decode(&pdata).unwrap();
        for (at, byte) in [(22 + 384, 1u8), (22 + 416 + 30, 1u8)] {
            let mut policy_entry = entries[0].to_vec();
            policy_entry[at] = byte;
            let damaged: Bytes = vec![Bytes::from(policy_entry), entries[1].clone()].abi_encode().into();
            refused(&open_install(FixedBytes::from([0x66, 0x61, 0x63, 0x65]), damaged, &arc), "malformed");
        }
    }

    /// #251: on a policy that takes shape judges, a Safe transaction or a
    /// batch on the allow-list needs the judge that reads it. The screen
    /// names each judge as verified in this build; an unknown judge, other
    /// code, a policy that does not take judges and a batch no pinned judge
    /// reads are each refused, as the policy refuses them at install.
    #[test]
    fn shape_judges_are_verified_and_a_safe_needs_one() {
        const SAFE: Address = Address::new([0x5a; 20]);
        const BATCH: Address = Address::new([0x5b; 20]);
        const JUDGE: Address = Address::new([0x5c; 20]);
        const JUDGE_CODE: B256 = B256::new([0x5d; 32]);
        let judge = |reads: Vec<([u8; 4], u8)>| ShapeJudge { name: "SafeShapes".into(), code_hash: JUDGE_CODE, reads };
        let mut f = facts();
        f.shape_policy_modules.push(POLICY);
        f.shape_judges.insert(JUDGE, judge(vec![(SELECTOR_SAFE_EXEC, 2), (SELECTOR_MULTI_SEND, 3)]));
        let params = kernel::PolicyParams {
            targets: vec![SAFE, BATCH],
            selectors: vec![FixedBytes::from(SELECTOR_SAFE_EXEC), FixedBytes::from(SELECTOR_MULTI_SEND)],
            max_value_per_op: 0,
            budget: 10u128.pow(16),
            valid_until: NOW + 30 * 86_400,
            tokens: vec![],
            valid_after: 0,
            payees: vec![],
        };
        let refused = |r: &Review, why: &str| assert!(matches!(&r.verdict, Verdict::Refuse(m) if m.contains(why)), "{:?}", r.verdict);

        // without a judge: refused, as install refuses it
        refused(&open_shaped(&params, &[], &f), "without the shape judge");
        // the judge as this build knows it: shown, and named
        let r = open_shaped(&params, &[(JUDGE, JUDGE_CODE)], &f);
        assert!(!matches!(r.verdict, Verdict::Refuse(_)), "{:?}", r.verdict);
        let t = r.text();
        assert!(t.contains(&format!("Shape judge: SafeShapes (judge {} verified in this build)", JUDGE.to_checksum(None))), "{t}");
        assert!(t.contains("as a wallet transaction") && t.contains("as a batch"), "{t}");
        assert!(t.contains("multiSend (0x8d80ff0a) (only inside a Safe transaction, each leg read by its judge"), "{t}");
        assert!(t.contains("(each call inside read by its judge and held to this mandate)"), "{t}");
        // the same judge twice, or two judges for one selector
        refused(&open_shaped(&params, &[(JUDGE, JUDGE_CODE), (JUDGE, JUDGE_CODE)], &f), "a shape judge twice");
        const OTHER: Address = Address::new([0x5f; 20]);
        let mut two = f.clone();
        two.shape_judges.insert(OTHER, judge(vec![(SELECTOR_SAFE_EXEC, 2)]));
        refused(&open_shaped(&params, &[(JUDGE, JUDGE_CODE), (OTHER, JUDGE_CODE)], &two), "two judges for one selector");
        // a judge this build does not know, or other code at it
        refused(&open_shaped(&params, &[(Address::with_last_byte(0x77), JUDGE_CODE)], &f), "not one this build knows");
        refused(&open_shaped(&params, &[(JUDGE, B256::new([0x5e; 32]))], &f), "other code");
        // a policy module not known to take judges
        let mut older = f.clone();
        older.shape_policy_modules.clear();
        refused(&open_shaped(&params, &[(JUDGE, JUDGE_CODE)], &older), "not known to take them");
        // a judge that reads the Safe's transaction only, while the batch is listed too
        let mut half = f.clone();
        half.shape_judges.insert(JUDGE, judge(vec![(SELECTOR_SAFE_EXEC, 2)]));
        refused(&open_shaped(&params, &[(JUDGE, JUDGE_CODE)], &half), "without a shape judge that reads it");
    }

    fn one_venue(config: &Bytes) -> kernel::Trading {
        kernel::Trading { period: 86_400, venues: vec![(DECODER, DECODER_CODE, alloy_primitives::keccak256(config))], ids: vec![] }
    }

    /// #186: limits per id of an ERC-6909 contract. The screen shows each
    /// limit and its payee list (#514); a mandate the policy would not
    /// install is refused, one case for each rule.
    #[test]
    fn limits_per_token_id_are_shown_and_held_to_the_policys_rules() {
        let mut f = facts();
        f.id_payee_policy_modules.push(POLICY);
        let pool = Address::with_last_byte(0x69);
        let (transfer, transfer_from, approve) = ([0x09, 0x5b, 0xcd, 0xb6], [0xfe, 0x99, 0x04, 0x9a], [0x42, 0x6a, 0x84, 0x93]);
        let params = |selectors: Vec<[u8; 4]>| kernel::PolicyParams {
            targets: vec![pool; selectors.len()],
            selectors: selectors.into_iter().map(FixedBytes::from).collect(),
            max_value_per_op: 0,
            budget: 10u128.pow(16),
            valid_until: NOW + 30 * 86_400,
            tokens: vec![],
            valid_after: 0,
            // the id the agent transfers is paid to a list (#514)
            payees: vec![(kernel::id_asset(pool, U256::from(7)), vec![COUNTER])],
        };
        let ids = |ids: Vec<(Address, U256, u128, u128)>| kernel::Trading { period: 0, venues: vec![], ids };
        let seven = ids(vec![(pool, U256::from(7), 5, 8)]);
        let all = vec![transfer, transfer_from, approve];

        let r = open_trading(&params(all.clone()), &seven, vec![], &f);
        assert!(!matches!(r.verdict, Verdict::Refuse(_)), "{:?}", r.verdict);
        let rows: Vec<(String, String, bool)> = r.sections.iter().flat_map(|s| &s.rows).map(|r| (r.label.clone(), r.value.clone(), r.emphasis)).collect();
        assert!(rows.iter().any(|(l, v, _)| l == "Token id cap" && v.contains("id 7: max 5 per operation, budget 8")), "{rows:?}");
        assert!(rows.iter().any(|(l, v, _)| l == "Token id payee" && v.contains("id 7: only to")), "{rows:?}");
        // approve is charged to the id's limit here: not an open grant
        assert!(!rows.iter().any(|(l, _, _)| l == "Operator grant"), "{rows:?}");
        // without a period nothing renews, and each budget is the bound itself
        assert!(!rows.iter().any(|(l, _, _)| l == "Budgets renew"), "{rows:?}");
        assert!(!rows.iter().any(|(l, _, _)| l == "At most in all"), "{rows:?}");
        // with one, the row is there
        let r = open_trading(&params(all.clone()), &kernel::Trading { period: 86_400, ..seven.clone() }, vec![], &f);
        assert!(r.sections.iter().flat_map(|s| &s.rows).any(|r| r.label == "Budgets renew"), "{:?}", r.verdict);

        let no = |r: Review, why: &str| match r.verdict {
            Verdict::Refuse(said) => assert!(said.contains(why), "{said}"),
            other => panic!("not refused ({why}): {other:?}"),
        };
        // a module not known to hold the limits
        let mut old = f.clone();
        old.id_policy_modules.clear();
        no(open_trading(&params(all.clone()), &seven, vec![], &old), "not known to enforce them");
        // any other function on the contract, an operator among them
        let mut more = all.clone();
        more.push([0x55, 0x8a, 0x72, 0x97]);
        no(open_trading(&params(more), &seven, vec![], &f), "may only be called through ERC-6909's transfer, transferFrom and approve");
        // one of the three on a contract without a limit per id
        let other = ids(vec![(Address::with_last_byte(0x70), U256::from(7), 5, 8)]);
        let mut p = params(all.clone());
        // (and without the list of an id this mandate does not limit)
        p.payees.clear();
        p.targets.push(Address::with_last_byte(0x70));
        p.selectors.push(FixedBytes::from(transfer));
        p.targets.swap(0, 3);
        p.targets.truncate(3);
        p.selectors.truncate(3);
        no(open_trading(&p, &other, vec![], &f), "sets no limit per token id");
        let mut p = params(vec![transfer]);
        p.payees.clear();
        no(open_trading(&p, &kernel::Trading::default(), vec![], &f), "sets no limit per token id");
        // the same id twice, the zero address, a contract that also has a token limit
        no(open_trading(&params(all.clone()), &ids(vec![(pool, U256::from(7), 5, 8), (pool, U256::from(7), 1, 1)]), vec![], &f), "two for one id");
        no(open_trading(&params(all.clone()), &ids(vec![(pool, U256::from(7), 5, 8), (Address::ZERO, U256::from(7), 1, 1)]), vec![], &f), "zero address");
        let mut capped = params(all.clone());
        capped.tokens = vec![(pool, 1, 1, B256::ZERO)];
        no(open_trading(&capped, &seven, vec![], &f), "a token limit and limits per token id");

        // What only raw bytes can say: the form without a limit, and a limit wider than 128 bits
        let place = MandatePlace { account: ACCOUNT, entry_point: ENTRY, policy: POLICY, payees_enforced: true, trading_enforced: true, ids_enforced: true, shapes_enforced: false, face_enforced: false, carry_enforced: false };
        type Init = (
            Vec<Address>,
            Vec<FixedBytes<4>>,
            U256,
            U256,
            U256,
            Vec<(Address, U256, U256, B256)>,
            U256,
            Vec<(Address, Vec<Address>)>,
            u32,
            Vec<(Address, B256, B256)>,
            Vec<(Address, U256, U256, U256)>,
        );
        let good = || -> Init {
            (
                vec![pool],
                vec![FixedBytes::from(transfer)],
                U256::ZERO,
                U256::from(1),
                U256::from(NOW + 3600),
                vec![],
                U256::ZERO,
                vec![],
                0,
                vec![],
                vec![(pool, U256::MAX, U256::from(u128::MAX), U256::from(u128::MAX))],
            )
        };
        let read = |m: Init| mandate_terms(&m.abi_encode_params(), &place, &|a| a.to_string());
        assert_eq!(read(good()).unwrap().ids, good().10);
        let mut m = good();
        m.10.clear();
        assert!(read(m).unwrap_err().contains("without one"));
        let mut m = good();
        m.10[0].3 = U256::from(u128::MAX) + U256::from(1);
        assert!(read(m).unwrap_err().contains("128 bits"));
        // venues without a period, as in the ten-word form
        let mut m = good();
        m.9 = vec![(DECODER, DECODER_CODE, B256::repeat_byte(1))];
        assert!(read(m).unwrap_err().contains("no budget period"));
        // a byte after the end is not canonical
        let mut bytes = good().abi_encode_params();
        bytes.push(0);
        assert!(mandate_terms(&bytes, &place, &|a| a.to_string()).unwrap_err().contains("not canonical"));
    }

    /// An entry for a known approval-like function is named for what it lets
    /// the agent grant (#176), beside the entry itself.
    #[test]
    fn an_operator_grant_is_named_on_the_screen() {
        let nft = Address::with_last_byte(0x71);
        for (sel, said) in [
            ([0xa2, 0x2c, 0xb4, 0x65], "must withdraw it in the same operation"),
            ([0x55, 0x8a, 0x72, 0x97], "setOperator (ERC-6909)"),
            ([0xee, 0xce, 0xa0, 0x00], "setAuthorization (Morpho Blue)"),
            ([0x11, 0x04, 0x96, 0xe5], "allow (Compound III)"),
            ([0xc0, 0x4a, 0x8a, 0x10], "approveDelegation (Aave)"),
        ] {
            let params = kernel::PolicyParams {
                targets: vec![COUNTER, nft],
                selectors: vec![FixedBytes::from(SELECTOR_INCREMENT), FixedBytes::from(sel)],
                max_value_per_op: 1000,
                budget: 10u128.pow(18),
                valid_until: NOW + 86_400,
                tokens: vec![],
                valid_after: 0,
                payees: vec![],
            };
            let perm = FixedBytes::from([0x6f, 0x70, 0x72, 0x73]);
            let pdata = kernel::permission_data(POLICY, &params, SIGNER, &key(2));
            let mut o = op(kernel::execute_batch_calldata(vec![
                (ACCOUNT, U256::ZERO, kernel::install_permission_calldata(perm, pdata, 1)),
                (ACCOUNT, U256::ZERO, kernel::grant_execute_calldata(perm)),
            ]));
            o.gas_fees = kernel::pack_gas(1, 1);
            let t = open(&o).text();
            assert!(t.contains("! Operator grant") && t.contains(said), "{t}");
        }
        // an ordinary entry carries no such line
        let params = kernel::PolicyParams {
            targets: vec![COUNTER],
            selectors: vec![FixedBytes::from(SELECTOR_INCREMENT)],
            max_value_per_op: 1000,
            budget: 10u128.pow(18),
            valid_until: NOW + 86_400,
            tokens: vec![],
            valid_after: 0,
            payees: vec![],
        };
        let perm = FixedBytes::from([0x6f, 0x70, 0x72, 0x74]);
        let mut o = op(kernel::execute_batch_calldata(vec![
            (ACCOUNT, U256::ZERO, kernel::install_permission_calldata(perm, kernel::permission_data(POLICY, &params, SIGNER, &key(2)), 1)),
            (ACCOUNT, U256::ZERO, kernel::grant_execute_calldata(perm)),
        ]));
        o.gas_fees = kernel::pack_gas(1, 1);
        assert!(!open(&o).text().contains("Operator grant"));
    }

    const LIMIT_DECODER: Address = address!("d00000000000000000000000000000000000000d");
    const ROUTER: Address = address!("e00000000000000000000000000000000000000e");
    const LIMIT_CODE: B256 = B256::repeat_byte(0xd0);

    /// The trading facts with a second venue: 1inch limit orders, whose
    /// router is the venue's contract and the spender at once.
    fn two_venue_facts() -> Facts {
        let mut f = trading_facts();
        f.names.insert(ROUTER, "1inch router".into());
        f.venues.insert(
            LIMIT_DECODER,
            Venue { name: "1inch".into(), kind: VenueKind::OneInchLimitOrder, code_hash: LIMIT_CODE, place: ROUTER, spender: ROUTER },
        );
        f
    }

    /// At least 0.0002 WETH for each USDC, orders of 30 minutes at most: the CoW terms, at 1inch.
    fn limit() -> Bytes {
        kernel::one_inch_config(1800, &[(USD, WETH, U256::from(200_000_000_000_000u64), U256::from(1_000_000))])
    }

    fn limit_venue(config: &Bytes) -> kernel::Trading {
        kernel::Trading { period: 86_400, venues: vec![(LIMIT_DECODER, LIMIT_CODE, alloy_primitives::keccak256(config))], ids: vec![] }
    }

    /// A mandate that trades by 1inch limit orders (issue #80): the same
    /// terms as at CoW Swap, and what is this venue's own. Its config is
    /// read by its own reader: another venue's bytes under it are refused.
    #[test]
    fn a_one_inch_mandate_is_shown_in_what_it_allows() {
        let f = two_venue_facts();
        let r = open_trading(&trading_params(), &limit_venue(&limit()), vec![limit()], &f);
        let t = r.text();
        assert_eq!(r.verdict, Verdict::Sign, "{t}");
        assert!(t.contains(&format!("Trading on: 1inch (decoder {} verified in this build)", LIMIT_DECODER.to_checksum(None))), "{t}");
        assert!(t.contains("Proceeds go to: this account only"), "{t}");
        assert!(t.contains("never for less than 0.0002 WETH per 1 USDC"), "{t}");
        assert!(t.contains("Orders live: at most 30 minutes"), "{t}");
        assert!(t.contains("An order is charged: to the budget when it is registered, filled or not"), "{t}");
        assert!(t.contains("An order is: filled whole, once, or not at all; it carries no extension and calls nothing"), "{t}");
        assert!(t.contains("Filled by: anyone who holds the order: at the lowest price above at worst"), "{t}");
        assert!(t.contains(&format!("Tokens are taken by: {} — 1inch router (verified in this build)", ROUTER.to_checksum(None))), "{t}");
        // CoW's row about an order's data is CoW's alone
        assert!(!t.contains("Order data"), "{t}");

        // both venues in one mandate, each read in its own encoding
        let both = kernel::Trading {
            period: 86_400,
            venues: vec![
                (DECODER, DECODER_CODE, alloy_primitives::keccak256(cow())),
                (LIMIT_DECODER, LIMIT_CODE, alloy_primitives::keccak256(limit())),
            ],
            ids: vec![],
        };
        let r = open_trading(&trading_params(), &both, vec![cow(), limit()], &f);
        let t = r.text();
        assert_eq!(r.verdict, Verdict::Sign, "{t}");
        assert!(t.contains("Trading on: CoW Swap") && t.contains("Trading on: 1inch"), "{t}");
        assert_eq!(t.matches("Order data: none").count(), 1, "{t}");
        assert_eq!(t.matches("Filled by: anyone who holds the order").count(), 1, "{t}");

        // CoW's config under the 1inch decoder, and the other way round: neither reads
        for (trading, sent) in [(limit_venue(&cow()), cow()), (one_venue(&limit()), limit())] {
            let r = open_trading(&trading_params(), &trading, vec![sent], &f);
            assert!(matches!(r.verdict, Verdict::Refuse(ref m) if m.contains("the config for")), "{}", r.text());
        }
        // the router among the mandate's targets: the agent could sign any order there
        let mut reaches = trading_params();
        reaches.targets.push(ROUTER);
        reaches.selectors.push(FixedBytes::from([0xb6, 0x8f, 0xb0, 0x20]));
        let r = open_trading(&reaches, &limit_venue(&limit()), vec![limit()], &f);
        assert!(matches!(r.verdict, Verdict::Refuse(ref m) if m.contains("1inch's own contract")), "{}", r.text());
        // a build that does not know the decoder
        let r = open_trading(&trading_params(), &limit_venue(&limit()), vec![limit()], &trading_facts());
        assert!(matches!(r.verdict, Verdict::Refuse(ref m) if m.contains("not one this build knows")), "{}", r.text());
    }

    const BID_DECODER: Address = address!("b1d00000000000000000000000000000000000b1");
    const SEAPORT: Address = address!("5ea00000000000000000000000000000000005ea");
    const CONDUIT: Address = address!("c0d00000000000000000000000000000000000c0");
    const COLLECTION: Address = address!("c011ec7100000000000000000000000000000721");
    const BID_CODE: B256 = B256::repeat_byte(0xb1);

    /// The trading facts with Seaport: the marketplace is the venue's
    /// contract, and a conduit, another address, takes the tokens.
    fn bid_facts() -> Facts {
        let mut f = trading_facts();
        f.names.insert(SEAPORT, "Seaport".into());
        f.names.insert(CONDUIT, "Seaport conduit".into());
        f.venues.insert(
            BID_DECODER,
            Venue { name: "Seaport".into(), kind: VenueKind::SeaportBid, code_hash: BID_CODE, place: SEAPORT, spender: CONDUIT },
        );
        f
    }

    /// One item of the collection for at most `per_sell / min_buy` of USDC, bids of 30 minutes at most.
    fn bids(min_buy: u64, per_sell: u64) -> Bytes {
        kernel::seaport_config(1800, &[(USD, COLLECTION, U256::from(min_buy), U256::from(per_sell))])
    }

    fn bid_venue(config: &Bytes) -> kernel::Trading {
        kernel::Trading { period: 86_400, venues: vec![(BID_DECODER, BID_CODE, alloy_primitives::keccak256(config))], ids: vec![] }
    }

    /// A mandate that bids at Seaport (issue #322): what the agent may bid
    /// for and the most it may pay, in the owner's terms, and the warning
    /// that is Seaport's own. Each refusal is one the other venues have too.
    #[test]
    fn a_seaport_mandate_is_shown_in_what_it_allows() {
        let f = bid_facts();
        let config = bids(1, 25_000_000);
        let r = open_trading(&trading_params(), &bid_venue(&config), vec![config.clone()], &f);
        let t = r.text();
        // a bid can outlive the mandate: the owner signs knowing it
        assert!(
            matches!(r.verdict, Verdict::SignWithWarnings(ref w) if w.iter().any(|w| w == "a bid at Seaport can outlive this mandate: taking the allowance back stops it")),
            "{t}"
        );
        assert!(t.contains(&format!("Bids at: Seaport (decoder {} verified in this build)", BID_DECODER.to_checksum(None))), "{t}");
        assert!(t.contains("Items go to: this account only"), "{t}");
        assert!(t.contains(&format!("May bid: for one item of the collection {}: at most 25 USDC for it", COLLECTION.to_checksum(None))), "{t}");
        assert!(t.contains("Price: not above the highest price above"), "{t}");
        assert!(t.contains("Bids live: at most 30 minutes"), "{t}");
        assert!(t.contains("A bid is charged: to the budget when it is registered, filled or not"), "{t}");
        assert!(t.contains("A bid is: filled whole, once, or not at all"), "{t}");
        assert!(t.contains("Filled by: anyone who holds an item of the collection"), "{t}");
        assert!(t.contains(&format!("Tokens are taken by: {} — Seaport conduit (verified in this build)", CONDUIT.to_checksum(None))), "{t}");
        // in bold: the review's text marks an emphasised row with "! "
        assert!(t.contains("! Stopping a bid: a bid Seaport has validated is filled without asking this account again, until the bid ends: removing this mandate does not stop it; taking the allowance back does"), "{t}");
        assert_eq!(t.matches("\n! ").count(), 1, "one row in bold, and no other: {t}");
        // nothing is sold here, and no order is of another venue's kind
        assert!(!t.contains("May sell") && !t.contains("Trading on") && !t.contains("Order data"), "{t}");

        // the highest price is `perSell / minBuy`, rounded down: three items for 100 USDC is 33.333333 each
        let thirds = bids(3, 100_000_000);
        let t = open_trading(&trading_params(), &bid_venue(&thirds), vec![thirds.clone()], &f).text();
        assert!(t.contains("at most 33.333333 USDC for it"), "{t}");
        // a price below one unit of the token allows no bid: refused, not shown as a price of nothing
        let nothing = bids(2, 1);
        let r = open_trading(&trading_params(), &bid_venue(&nothing), vec![nothing.clone()], &f);
        assert!(matches!(r.verdict, Verdict::Refuse(ref m) if m.contains("highest price is below one unit")), "{}", r.text());

        let refused = |r: Review, why: &str| assert!(matches!(r.verdict, Verdict::Refuse(ref m) if m.contains(why)), "{why}: {}", r.text());
        // CoW's config under this decoder does not read; under CoW's decoder a config of bids does not either
        refused(open_trading(&trading_params(), &bid_venue(&cow()), vec![cow()], &f), "the config for Seaport");
        refused(open_trading(&trading_params(), &one_venue(&config), vec![config.clone()], &f), "the config for CoW Swap");
        // a token the mandate does not limit, and one whose payees it lists
        let other = kernel::seaport_config(1800, &[(WETH, COLLECTION, U256::from(1u8), U256::from(10u64.pow(18)))]);
        refused(open_trading(&trading_params(), &bid_venue(&other), vec![other.clone()], &f), "pays in a token this mandate does not limit");
        let mut listed = trading_params();
        listed.payees = vec![(USD, vec![Address::with_last_byte(0x77)])];
        refused(open_trading(&listed, &bid_venue(&config), vec![config.clone()], &f), "pays in a token whose payees this mandate lists");
        // Seaport itself among the mandate's targets: past the decoder the agent could do anything there
        let mut reaches = trading_params();
        reaches.targets.push(SEAPORT);
        reaches.selectors.push(FixedBytes::from([0xb6, 0x8f, 0xb0, 0x20]));
        refused(open_trading(&reaches, &bid_venue(&config), vec![config.clone()], &f), "Seaport's own contract");
        // the conduit among the targets: it holds the allowance (issue #149), under this mandate or any other
        for trading in [bid_venue(&config), kernel::Trading::default()] {
            let mut reaches = trading_params();
            reaches.targets.push(CONDUIT);
            reaches.selectors.push(FixedBytes::from([0x4c, 0xe3, 0x4a, 0xa2]));
            let sent = if trading.venues.is_empty() { vec![] } else { vec![config.clone()] };
            refused(open_trading(&reaches, &trading, sent, &f), "Seaport's spender, which holds this account's allowance for bids there");
        }
        // the config the mandate pins was not sent, and a build that does not know the decoder
        refused(open_trading(&trading_params(), &bid_venue(&config), vec![], &f), "did not send the config");
        refused(open_trading(&trading_params(), &bid_venue(&config), vec![config.clone()], &trading_facts()), "not one this build knows");

        // beside another venue in one mandate, each in its own rows
        let both = kernel::Trading {
            period: 86_400,
            venues: vec![(DECODER, DECODER_CODE, alloy_primitives::keccak256(cow())), (BID_DECODER, BID_CODE, alloy_primitives::keccak256(&config))],
            ids: vec![],
        };
        let t = open_trading(&trading_params(), &both, vec![cow(), config.clone()], &f).text();
        assert!(t.contains("Trading on: CoW Swap") && t.contains("Bids at: Seaport"), "{t}");
        assert_eq!(t.matches("May sell").count(), 1, "{t}");
        assert_eq!(t.matches("May bid").count(), 1, "{t}");
    }

    const SWAP_DECODER: Address = address!("5a0000000000000000000000000000000000005a");
    const SWAP_ROUTER: Address = address!("5b0000000000000000000000000000000000005b");
    const SWAP_CODE: B256 = B256::repeat_byte(0x5a);

    /// The facts with a third venue: swaps at Uniswap's router, which is the
    /// venue's contract and the spender at once.
    fn three_venue_facts() -> Facts {
        let mut f = two_venue_facts();
        f.names.insert(SWAP_ROUTER, "Uniswap router".into());
        f.venues.insert(
            SWAP_DECODER,
            Venue { name: "Uniswap".into(), kind: VenueKind::SwapRouter02, code_hash: SWAP_CODE, place: SWAP_ROUTER, spender: SWAP_ROUTER },
        );
        f
    }

    /// At least 0.0002 WETH for each USDC: the CoW terms, for a swap. No lifetime.
    fn swaps() -> Bytes {
        kernel::swap_config(&[(USD, WETH, U256::from(200_000_000_000_000u64), U256::from(1_000_000))])
    }

    fn swap_venue(config: &Bytes) -> kernel::Trading {
        kernel::Trading { period: 86_400, venues: vec![(SWAP_DECODER, SWAP_CODE, alloy_primitives::keccak256(config))], ids: vec![] }
    }

    /// A mandate that swaps at Uniswap's router (issue #80): the pairs and
    /// their lowest prices as at the other venues, and what is a swap's own:
    /// made at once, no lifetime, charged when sent.
    #[test]
    fn a_swap_mandate_is_shown_in_what_it_allows() {
        let f = three_venue_facts();
        let r = open_trading(&trading_params(), &swap_venue(&swaps()), vec![swaps()], &f);
        let t = r.text();
        assert_eq!(r.verdict, Verdict::Sign, "{t}");
        assert!(t.contains(&format!("Trading on: Uniswap (decoder {} verified in this build)", SWAP_DECODER.to_checksum(None))), "{t}");
        assert!(t.contains("Proceeds go to: this account only"), "{t}");
        assert!(t.contains("never for less than 0.0002 WETH per 1 USDC"), "{t}");
        assert!(t.contains("Price: not below the lowest price above"), "{t}");
        assert!(t.contains("A swap is: made by the account itself, at once, through one pool of the pair that the agent picks"), "{t}");
        assert!(t.contains("A swap is charged: to the budget when it is sent, whether it goes through or not"), "{t}");
        assert!(t.contains(&format!("Tokens are taken by: {} — Uniswap router (verified in this build)", SWAP_ROUTER.to_checksum(None))), "{t}");
        // what belongs to orders is not said of a swap
        for of_orders in ["Orders live", "An order is charged", "An order is:", "Filled by", "Order data"] {
            assert!(!t.contains(of_orders), "{of_orders}: {t}");
        }

        // the three venues in one mandate, each read in its own encoding
        let all = kernel::Trading {
            period: 86_400,
            venues: vec![
                (DECODER, DECODER_CODE, alloy_primitives::keccak256(cow())),
                (LIMIT_DECODER, LIMIT_CODE, alloy_primitives::keccak256(limit())),
                (SWAP_DECODER, SWAP_CODE, alloy_primitives::keccak256(swaps())),
            ],
            ids: vec![],
        };
        let r = open_trading(&trading_params(), &all, vec![cow(), limit(), swaps()], &f);
        let t = r.text();
        assert_eq!(r.verdict, Verdict::Sign, "{t}");
        assert!(t.contains("Trading on: CoW Swap") && t.contains("Trading on: 1inch") && t.contains("Trading on: Uniswap"), "{t}");
        assert_eq!(t.matches("Orders live").count(), 2, "{t}");
        assert_eq!(t.matches("A swap is charged").count(), 1, "{t}");

        // another venue's config under the swap decoder, and a swap config under another's: none reads
        for (trading, sent) in [
            (swap_venue(&cow()), cow()),
            (swap_venue(&limit()), limit()),
            (limit_venue(&swaps()), swaps()),
            (one_venue(&swaps()), swaps()),
        ] {
            let r = open_trading(&trading_params(), &trading, vec![sent], &f);
            assert!(matches!(r.verdict, Verdict::Refuse(ref m) if m.contains("the config for")), "{}", r.text());
        }
        // the router among the mandate's targets: the agent could swap past the owner's terms there
        let mut reaches = trading_params();
        reaches.targets.push(SWAP_ROUTER);
        reaches.selectors.push(FixedBytes::from([0x04, 0xe4, 0x5a, 0xaf]));
        let r = open_trading(&reaches, &swap_venue(&swaps()), vec![swaps()], &f);
        assert!(
            matches!(r.verdict, Verdict::Refuse(ref m) if m.contains("Uniswap's own contract, where it could swap at any price")),
            "{:?} {}",
            r.verdict,
            r.text()
        );
        // a build that does not know the decoder
        let r = open_trading(&trading_params(), &swap_venue(&swaps()), vec![swaps()], &two_venue_facts());
        assert!(matches!(r.verdict, Verdict::Refuse(ref m) if m.contains("not one this build knows")), "{}", r.text());
    }

    const POOL_DECODER: Address = address!("9a0000000000000000000000000000000000009a");
    const POOL: Address = address!("9b0000000000000000000000000000000000009b");
    const POOL_CODE: B256 = B256::repeat_byte(0x9a);
    const SUPPLY: [u8; 4] = [0x61, 0x7b, 0xa0, 0x37];
    const WITHDRAW: [u8; 4] = [0x69, 0x32, 0x8d, 0xec];

    /// The facts with a fourth venue: calls at a lending pool, which is the
    /// venue's contract and the spender at once.
    fn four_venue_facts() -> Facts {
        let mut f = three_venue_facts();
        f.names.insert(POOL, "Aave V3 pool".into());
        f.venues.insert(
            POOL_DECODER,
            Venue { name: "Aave V3 pool".into(), kind: VenueKind::CallRules, code_hash: POOL_CODE, place: POOL, spender: POOL },
        );
        f
    }

    fn word(a: Address) -> U256 {
        U256::from_be_slice(a.as_slice())
    }

    /// A supply of the dollar token for the account, charged, with no
    /// referral; and nothing else.
    fn supply_only() -> Bytes {
        use kernel::WordRule::*;
        kernel::call_rules_config(&[(FixedBytes::from(SUPPLY), vec![IsValue(word(USD)), Charged(USD), IsAccount, IsValue(U256::ZERO)])])
    }

    /// The supply, and a withdrawal of the dollar token to the account, of any amount.
    fn pool_rules() -> Bytes {
        use kernel::WordRule::*;
        kernel::call_rules_config(&[
            (FixedBytes::from(SUPPLY), vec![IsValue(word(USD)), Charged(USD), IsAccount, IsValue(U256::ZERO)]),
            (FixedBytes::from(WITHDRAW), vec![IsValue(word(USD)), Any, IsAccount]),
        ])
    }

    fn rules_venue(config: &Bytes) -> kernel::Trading {
        kernel::Trading { period: 86_400, venues: vec![(POOL_DECODER, POOL_CODE, alloy_primitives::keccak256(config))], ids: vec![] }
    }

    /// A mandate with a venue of rules (issue #80): every function the agent
    /// may call there, and every argument with its rule. An argument the
    /// agent may choose is in bold and makes the verdict one with warnings.
    #[test]
    fn a_rules_mandate_is_shown_function_by_function() {
        let f = four_venue_facts();
        let usd = format!("{} — USDC (verified in this build)", USD.to_checksum(None));
        // every argument held: nothing for the agent to pick, no warning
        let r = open_trading(&trading_params(), &rules_venue(&supply_only()), vec![supply_only()], &f);
        let t = r.text();
        assert_eq!(r.verdict, Verdict::Sign, "{t}");
        assert!(t.contains(&format!("Calls at: Aave V3 pool (decoder {} verified in this build)", POOL_DECODER.to_checksum(None))), "{t}");
        assert!(t.contains("A call is: made by the account itself, at once: only the functions below, with every argument as stated, and no native value"), "{t}");
        assert!(t.contains("May call: 0x617ba037 with 4 arguments"), "{t}");
        assert!(t.contains(&format!("Argument 1: exactly {usd}")), "{t}");
        assert!(t.contains(&format!("Argument 2: an amount of {usd}, charged to its budget")), "{t}");
        assert!(t.contains("Argument 3: this account"), "{t}");
        assert!(t.contains("Argument 4: exactly 0"), "{t}");
        assert!(t.contains("A call is charged: to the budget when it is sent, whether it goes through or not"), "{t}");
        assert!(t.contains(&format!("Tokens are taken by: {} — Aave V3 pool (verified in this build)", POOL.to_checksum(None))), "{t}");
        // what belongs to pairs and orders is not said of calls
        for of_trading in ["Trading on", "May sell", "Price:", "Proceeds go to", "Orders live", "An order is charged", "A swap is"] {
            assert!(!t.contains(of_trading), "{of_trading}: {t}");
        }

        // with a withdrawal of any amount: the free argument is in bold, and the verdict warns of it
        let r = open_trading(&trading_params(), &rules_venue(&pool_rules()), vec![pool_rules()], &f);
        let t = r.text();
        assert!(
            matches!(r.verdict, Verdict::SignWithWarnings(ref w) if w.iter().any(|w| w == "the agent picks some arguments of its calls at Aave V3 pool")),
            "{:?} {t}",
            r.verdict
        );
        assert!(t.contains("May call: 0x69328dec with 3 arguments"), "{t}");
        assert!(t.contains("! Argument 2: anything — the agent picks it"), "{t}");
        assert_eq!(t.matches("this account").count(), 2, "{t}");

        // each way a word is shown, and a function without arguments
        use kernel::WordRule::*;
        let wide = U256::from_be_bytes([0xab; 32]);
        let shapes = kernel::call_rules_config(&[
            (FixedBytes::from([1, 2, 3, 4]), vec![]),
            (FixedBytes::from([5, 6, 7, 8]), vec![AtMost(U256::from(100u8)), IsValue(wide), IsValue(word(POOL)), IsValue(U256::from(u64::MAX))]),
            (FixedBytes::from([9, 9, 9, 9]), vec![IsAccount]),
        ]);
        let r = open_trading(&trading_params(), &rules_venue(&shapes), vec![shapes.clone()], &f);
        let t = r.text();
        // none of the three functions charges a token: one warning for the venue (#282)
        assert_eq!(r.verdict, Verdict::SignWithWarnings(vec!["some calls at Aave V3 pool are charged to no budget".to_string()]), "{t}");
        assert_eq!(t.matches("! Charged: nothing — this call counts against no budget").count(), 3, "{t}");
        assert!(t.contains("May call: 0x01020304 with no arguments"), "{t}");
        assert!(t.contains("May call: 0x09090909 with 1 argument\n"), "{t}");
        assert!(t.contains("Argument 1: at most 100"), "{t}");
        assert!(t.contains(&format!("Argument 2: exactly 0x{}", "ab".repeat(32))), "{t}");
        assert!(t.contains(&format!("Argument 3: exactly {} — Aave V3 pool (verified in this build)", POOL.to_checksum(None))), "{t}");
        assert!(t.contains(&format!("Argument 4: exactly {}", u64::MAX)), "{t}");
        // nothing is charged there: no charge row, no spender row
        assert!(!t.contains("A call is charged") && !t.contains("Tokens are taken by"), "{t}");

        // a charge in a token the mandate does not limit, and in one whose payees it lists
        let in_weth = kernel::call_rules_config(&[(FixedBytes::from(SUPPLY), vec![IsValue(word(WETH)), Charged(WETH), IsAccount, IsValue(U256::ZERO)])]);
        let r = open_trading(&trading_params(), &rules_venue(&in_weth), vec![in_weth.clone()], &f);
        assert!(matches!(r.verdict, Verdict::Refuse(ref m) if m.contains("charges a token this mandate does not limit")), "{}", r.text());
        let mut with_payees = trading_params();
        with_payees.payees = vec![(USD, vec![Address::repeat_byte(0x77)])];
        let r = open_trading(&with_payees, &rules_venue(&supply_only()), vec![supply_only()], &f);
        assert!(matches!(r.verdict, Verdict::Refuse(ref m) if m.contains("charges a token whose payees this mandate lists")), "{}", r.text());

        // another venue's config under the rules decoder, and a rules config under another's: none reads
        for (trading, sent) in [
            (rules_venue(&cow()), cow()),
            (rules_venue(&swaps()), swaps()),
            (swap_venue(&pool_rules()), pool_rules()),
            (one_venue(&pool_rules()), pool_rules()),
        ] {
            let r = open_trading(&trading_params(), &trading, vec![sent], &f);
            assert!(matches!(r.verdict, Verdict::Refuse(ref m) if m.contains("the config for")), "{}", r.text());
        }
        // the pool among the mandate's targets: the agent could call it past the rules
        let mut reaches = trading_params();
        reaches.targets.push(POOL);
        reaches.selectors.push(FixedBytes::from(SUPPLY));
        let r = open_trading(&reaches, &rules_venue(&supply_only()), vec![supply_only()], &f);
        assert!(
            matches!(r.verdict, Verdict::Refuse(ref m) if m.contains("Aave V3 pool's own contract, where it could make any call, past the rule for each argument")),
            "{:?}",
            r.verdict
        );
        // a build that does not know the decoder
        let r = open_trading(&trading_params(), &rules_venue(&supply_only()), vec![supply_only()], &three_venue_facts());
        assert!(matches!(r.verdict, Verdict::Refuse(ref m) if m.contains("not one this build knows")), "{}", r.text());
    }

    /// The owner's allowance that goes with a mandate of calls or of swaps is
    /// held to the mandate like an order venue's: only to the venue's
    /// spender, one budget at most, and named for what it is for.
    #[test]
    fn the_allowance_of_a_venue_of_calls_or_swaps_goes_to_its_spender() {
        let (p, f) = (trading_params(), four_venue_facts());
        let show = |trading: &kernel::Trading, config: &Bytes, spender: Address, amount: u64| {
            let perm = FixedBytes::from([0x74, 0x72, 0x61, 0x64]);
            let pdata = kernel::permission_data_with_trading(POLICY, &p, trading, SIGNER, &key(2));
            let mut approve = SELECTOR_ERC20_APPROVE.to_vec();
            approve.extend_from_slice(&[0u8; 12]);
            approve.extend_from_slice(spender.as_slice());
            approve.extend_from_slice(&U256::from(amount).to_be_bytes::<32>());
            let mut o = op(kernel::execute_batch_calldata(vec![
                (ACCOUNT, U256::ZERO, kernel::install_permission_calldata(perm, pdata, 1)),
                (ACCOUNT, U256::ZERO, kernel::grant_execute_calldata(perm)),
                (USD, U256::ZERO, approve.into()),
            ]));
            o.gas_fees = kernel::pack_gas(1, 1);
            let bytes = SignRequest::new(&o, ENTRY, 31337, NOW + 120, None, BTreeMap::new(), None)
                .with_venue_configs(vec![config.clone()])
                .to_bytes();
            open_request(&bytes, &commitment(&bytes), NOW, &enrolled(), &f)
        };
        // a venue of rules that charges the dollar token: the pool takes it
        let r = show(&rules_venue(&supply_only()), &supply_only(), POOL, 1_000_000_000);
        let t = r.text();
        assert_eq!(r.verdict, Verdict::Sign, "{t}");
        assert!(t.contains("Aave V3 pool (verified in this build) may take 1000 USDC for calls at Aave V3 pool: at most one budget"), "{t}");
        assert!(!t.contains("ERC-20 approve"), "{t}");
        // to anyone else, or more than a budget: refused
        let r = show(&rules_venue(&supply_only()), &supply_only(), SWAP_ROUTER, 1);
        assert!(matches!(r.verdict, Verdict::Refuse(ref m) if m.contains("not the venue's spender")), "{:?}", r.verdict);
        let r = show(&rules_venue(&supply_only()), &supply_only(), POOL, 1_000_000_001);
        assert!(matches!(r.verdict, Verdict::Refuse(ref m) if m.contains("more than the token's budget")), "{:?}", r.verdict);
        // an allowance of zero to anyone else grants nothing. It is how the allowance of a venue that leaves the
        // mandate is taken back, in the operation that installs the next one
        let r = show(&rules_venue(&supply_only()), &supply_only(), SWAP_ROUTER, 0);
        let t = r.text();
        assert_eq!(r.verdict, Verdict::Sign, "{t}");
        assert!(t.contains("may spend 0 USDC of this token"), "{t}");
        // a venue of swaps: the router takes it, for swaps
        let r = show(&swap_venue(&swaps()), &swaps(), SWAP_ROUTER, 1_000_000_000);
        let t = r.text();
        assert_eq!(r.verdict, Verdict::Sign, "{t}");
        assert!(t.contains("Uniswap router (verified in this build) may take 1000 USDC for swaps at Uniswap: at most one budget"), "{t}");
        let r = show(&swap_venue(&swaps()), &swaps(), POOL, 1);
        assert!(matches!(r.verdict, Verdict::Refuse(ref m) if m.contains("not the venue's spender")), "{:?}", r.verdict);
        // a function that charges nothing asks for no allowance: an approval beside it is the bold row, as for any token
        use kernel::WordRule::*;
        let free = kernel::call_rules_config(&[(FixedBytes::from(WITHDRAW), vec![IsValue(word(USD)), AtMost(U256::from(5u8)), IsAccount])]);
        let r = show(&rules_venue(&free), &free, POOL, 7);
        assert!(r.text().contains("ERC-20 approve"), "{}", r.text());
    }

    /// `rules_terms` reads what `CallRulesDecoder.checkConfig` allows, in its
    /// one canonical encoding, and nothing else.
    #[test]
    fn rules_terms_are_read_canonically_or_not_at_all() {
        use alloy_sol_types::SolValue;
        use kernel::WordRule::*;
        let supply = (FixedBytes::from(SUPPLY), vec![IsValue(word(USD)), Charged(USD), IsAccount, IsValue(U256::ZERO)]);
        let good = kernel::call_rules_config(std::slice::from_ref(&supply));
        assert_eq!(rules_terms(&good), Ok(RulesTerms { functions: vec![supply.clone()] }));
        // the decoder's own encoding, written by hand: a kind and a value for each word
        let raw = |functions: Vec<(FixedBytes<4>, Vec<(U256, U256)>)>| (functions,).abi_encode();
        let by_hand = raw(vec![(
            FixedBytes::from(SUPPLY),
            vec![(U256::from(1u8), word(USD)), (U256::from(3u8), word(USD)), (U256::ZERO, U256::ZERO), (U256::from(1u8), U256::ZERO)],
        )]);
        assert_eq!(by_hand, good.to_vec());
        // no function, nine functions; eight pass
        assert!(rules_terms(&kernel::call_rules_config(&[])).is_err());
        let many: Vec<kernel::RuledFunction> = (0u8..9).map(|i| (FixedBytes::from([i, 0, 0, 1]), vec![])).collect();
        assert!(rules_terms(&kernel::call_rules_config(&many)).is_err());
        assert!(rules_terms(&kernel::call_rules_config(&many[..8])).is_ok());
        // a function twice
        assert!(rules_terms(&kernel::call_rules_config(&[supply.clone(), supply.clone()])).is_err());
        // seventeen words; sixteen pass
        assert!(rules_terms(&kernel::call_rules_config(&[(FixedBytes::from(SUPPLY), vec![Any; 17])])).is_err());
        assert!(rules_terms(&kernel::call_rules_config(&[(FixedBytes::from(SUPPLY), vec![Any; 16])])).is_ok());
        // two charged words
        assert!(rules_terms(&kernel::call_rules_config(&[(FixedBytes::from(SUPPLY), vec![Charged(USD), Charged(USD)])])).is_err());
        // what only the raw bytes can say: a kind the decoder does not know, a value where
        // none belongs, a charge in no token and in a word wider than an address
        let one = |kind: u64, value: U256| raw(vec![(FixedBytes::from(SUPPLY), vec![(U256::from(kind), value)])]);
        for (kind, value) in [
            (5, U256::ZERO),
            (255, U256::ZERO),
            (256, U256::ZERO),
            (0, U256::from(1u8)),
            (4, U256::from(1u8)),
            (3, U256::ZERO),
            (3, word(USD) | (U256::from(1u8) << 160usize)),
        ] {
            assert!(rules_terms(&one(kind, value)).is_err(), "kind {kind}, value {value}");
        }
        // the same words within the rules read
        for (kind, value) in [(0, U256::ZERO), (1, U256::MAX), (2, U256::MAX), (3, word(USD)), (4, U256::ZERO)] {
            assert!(rules_terms(&one(kind, value)).is_ok(), "kind {kind}, value {value}");
        }
        // bytes after the config, a byte less, and the other venues' encodings
        assert!(rules_terms(&[good.as_ref(), &[0u8; 32][..]].concat()).is_err());
        assert!(rules_terms(&good[..good.len().saturating_sub(1)]).is_err());
        let pair = (USD, WETH, U256::from(3u8), U256::from(1u8));
        assert!(rules_terms(&kernel::swap_config(&[pair])).is_err());
        assert!(rules_terms(&kernel::one_inch_config(1800, &[pair])).is_err());
        assert!(swap_terms(&good).is_err() && one_inch_terms(&good).is_err() && cow_terms(&good).is_err());
    }

    /// `swap_terms` reads what `SwapRouter02Decoder.checkConfig` allows, in
    /// its one canonical encoding, and nothing else.
    #[test]
    fn swap_terms_are_read_canonically_or_not_at_all() {
        let pair = (USD, WETH, U256::from(3u8), U256::from(1u8));
        let good = kernel::swap_config(&[pair]);
        assert_eq!(swap_terms(&good), Ok(SwapTerms { pairs: vec![pair] }));
        // no pair, too many pairs
        assert!(swap_terms(&kernel::swap_config(&[])).is_err());
        let many: Vec<_> = (0u8..17).map(|i| (USD, Address::repeat_byte(i.saturating_add(1)), U256::from(1u8), U256::from(1u8))).collect();
        assert!(swap_terms(&kernel::swap_config(&many)).is_err());
        assert!(swap_terms(&kernel::swap_config(&many[..16])).is_ok());
        // a pair without two tokens, without a price, or twice
        for bad in [
            (Address::ZERO, WETH, U256::from(1u8), U256::from(1u8)),
            (USD, Address::ZERO, U256::from(1u8), U256::from(1u8)),
            (USD, USD, U256::from(1u8), U256::from(1u8)),
            (USD, WETH, U256::ZERO, U256::from(1u8)),
            (USD, WETH, U256::from(1u8), U256::ZERO),
        ] {
            assert!(swap_terms(&kernel::swap_config(&[bad])).is_err(), "{bad:?}");
        }
        assert!(swap_terms(&kernel::swap_config(&[pair, pair])).is_err());
        // both ways is two pairs
        assert!(swap_terms(&kernel::swap_config(&[pair, (WETH, USD, U256::from(1u8), U256::from(3u8))])).is_ok());
        // bytes after the config, a byte less, and the other venues' encodings of the same terms
        assert!(swap_terms(&[good.as_ref(), &[0u8; 32][..]].concat()).is_err());
        assert!(swap_terms(&good[..good.len().saturating_sub(1)]).is_err());
        assert!(swap_terms(&kernel::one_inch_config(1800, &[pair])).is_err());
        assert!(swap_terms(&kernel::cow_config(B256::ZERO, 1800, &[pair])).is_err());
        assert!(one_inch_terms(&good).is_err() && cow_terms(&good).is_err());
    }

    /// `one_inch_terms` reads what `OneInchLimitOrderDecoder.checkConfig`
    /// allows, in its one canonical encoding, and nothing else.
    #[test]
    fn one_inch_terms_are_read_canonically_or_not_at_all() {
        let pair = (USD, WETH, U256::from(3u8), U256::from(1u8));
        let good = kernel::one_inch_config(1800, &[pair]);
        assert_eq!(one_inch_terms(&good), Ok(OneInchTerms { max_life: 1800, pairs: vec![pair] }));
        // no lifetime, no pair, too many pairs
        assert!(one_inch_terms(&kernel::one_inch_config(0, &[pair])).is_err());
        assert!(one_inch_terms(&kernel::one_inch_config(1800, &[])).is_err());
        let many: Vec<_> = (0u8..17).map(|i| (USD, Address::repeat_byte(i.saturating_add(1)), U256::from(1u8), U256::from(1u8))).collect();
        assert!(one_inch_terms(&kernel::one_inch_config(1800, &many)).is_err());
        assert!(one_inch_terms(&kernel::one_inch_config(1800, &many[..16])).is_ok());
        // a pair without two tokens, without a price, or twice
        for bad in [
            (Address::ZERO, WETH, U256::from(1u8), U256::from(1u8)),
            (USD, Address::ZERO, U256::from(1u8), U256::from(1u8)),
            (USD, USD, U256::from(1u8), U256::from(1u8)),
            (USD, WETH, U256::ZERO, U256::from(1u8)),
            (USD, WETH, U256::from(1u8), U256::ZERO),
        ] {
            assert!(one_inch_terms(&kernel::one_inch_config(1800, &[bad])).is_err(), "{bad:?}");
        }
        assert!(one_inch_terms(&kernel::one_inch_config(1800, &[pair, pair])).is_err());
        // bytes after the config, a byte less, and CoW's encoding of the same terms
        assert!(one_inch_terms(&[good.as_ref(), &[0u8; 32][..]].concat()).is_err());
        assert!(one_inch_terms(&good[..good.len().saturating_sub(1)]).is_err());
        assert!(one_inch_terms(&kernel::cow_config(B256::ZERO, 1800, &[pair])).is_err());
        assert!(cow_terms(&good).is_err());
    }

    #[test]
    fn a_trading_mandate_is_shown_in_what_it_allows() {
        let r = open_trading(&trading_params(), &one_venue(&cow()), vec![cow()], &trading_facts());
        let t = r.text();
        assert_eq!(r.verdict, Verdict::Sign, "{t}");
        assert!(t.contains("Trading on: CoW Swap (decoder 0x9000000000000000000000000000000000000009 verified in this build)"), "{t}");
        assert!(t.contains("Proceeds go to: this account only"), "{t}");
        assert!(t.contains("never for less than 0.0002 WETH per 1 USDC"), "{t}");
        assert!(t.contains("Price: not below the lowest price above"), "{t}");
        assert!(t.contains("Orders live: at most 30 minutes"), "{t}");
        assert!(t.contains("An order is charged: to the budget when it is registered, filled or not; the charge is not given back"), "{t}");
        assert!(t.contains("Order data: none"), "{t}");
        assert!(t.contains(&format!("Tokens are taken by: {} — CoW Swap vault relayer (verified in this build)", RELAYER.to_checksum(None))), "{t}");
        assert!(t.contains("Budgets renew: every day, from 00:00 UTC"), "{t}");
        assert!(t.contains("up to twice a budget can be spent in a short time"), "{t}");
        // what Valid until bounds: a day's periods from now (1_800_000_000, in period 20833) to
        // NOW + 30 days (period 20863), both included
        assert!(t.contains(&format!("At most in all: each budget above at most 31 times over: 31 periods from {} UTC until Valid until", utc(NOW))), "{t}");
        assert!(t.contains("max 200 USDC per operation, budget 1000 USDC"), "{t}");
        assert!(t.contains("orderRegister (0x27ddae76)"), "{t}");
        // the order of the venue's lines: where the proceeds go comes before what may be sold
        assert!(t.find("Proceeds go to").unwrap() < t.find("May sell").unwrap());

        // a period alone, no venue: nothing of the laptop's is needed
        let r = open_trading(&trading_params(), &kernel::Trading { period: 3_600, venues: vec![], ids: vec![] }, vec![], &trading_facts());
        assert_eq!(r.verdict, Verdict::Sign, "{}", r.text());
        assert!(r.text().contains("Budgets renew: every hour"), "{}", r.text());
        assert!(r.text().contains("each budget above at most 721 times over: 721 periods"), "{}", r.text());
        assert!(!r.text().contains("Trading on"));
        // a mandate valid only from 10 days on counts from there: periods 20843 to 20863
        let later = kernel::PolicyParams { valid_after: NOW + 10 * 86_400, ..trading_params() };
        let r = open_trading(&later, &kernel::Trading { period: 86_400, venues: vec![], ids: vec![] }, vec![], &trading_facts());
        assert!(r.text().contains(&format!("at most 21 times over: 21 periods from {} UTC", utc(NOW + 10 * 86_400))), "{}", r.text());

        // appData whose document did not come with the request is shown as that, with a warning
        // (tests/app_data.rs holds what is shown where it did come)
        let odd = kernel::cow_config(B256::repeat_byte(7), 1800, &[(USD, WETH, U256::from(1), U256::from(1))]);
        let r = open_trading(&trading_params(), &one_venue(&odd), vec![odd.clone()], &trading_facts());
        assert!(r.text().contains("the document it is the hash of was not shown to this phone"), "{}", r.text());
        assert!(matches!(&r.verdict, Verdict::SignWithWarnings(w) if w.iter().any(|w| w.contains("appData"))), "{:?}", r.verdict);
        assert!(r.needs_second_confirmation());
    }

    /// The allowance that goes with a trading install is spent past the
    /// mandate, so the review holds it to the mandate: only the venue's
    /// spender, one budget at most, wherever in the batch it stands. A
    /// laptop that swapped the spender would otherwise get a budget of the
    /// token behind a screen that differs in one address.
    #[test]
    fn the_allowance_of_a_trading_install_goes_to_the_venue_and_is_one_budget() {
        let (p, f, c) = (trading_params(), trading_facts(), cow());
        let other = address!("d00000000000000000000000000000000000000d");
        let show = |token: Address, spender: Address, amount: u64, first: bool| {
            let perm = FixedBytes::from([0x74, 0x72, 0x61, 0x64]);
            let pdata = kernel::permission_data_with_trading(POLICY, &p, &one_venue(&c), SIGNER, &key(2));
            let mut approve = SELECTOR_ERC20_APPROVE.to_vec();
            approve.extend_from_slice(&[0u8; 12]);
            approve.extend_from_slice(spender.as_slice());
            approve.extend_from_slice(&U256::from(amount).to_be_bytes::<32>());
            let mut calls = vec![
                (ACCOUNT, U256::ZERO, kernel::install_permission_calldata(perm, pdata, 1)),
                (ACCOUNT, U256::ZERO, kernel::grant_execute_calldata(perm)),
            ];
            calls.insert(if first { 0 } else { 2 }, (token, U256::ZERO, approve.into()));
            let mut o = op(kernel::execute_batch_calldata(calls));
            o.gas_fees = kernel::pack_gas(1, 1);
            let bytes = SignRequest::new(&o, ENTRY, 31337, NOW + 120, None, BTreeMap::new(), None)
                .with_venue_configs(vec![c.clone()])
                .to_bytes();
            open_request(&bytes, &commitment(&bytes), NOW, &enrolled(), &f)
        };
        let refused = |r: Review, why: &str| match r.verdict {
            Verdict::Refuse(w) => assert!(w.contains(why), "{w}"),
            v => panic!("not refused: {v:?}"),
        };

        // to the venue's spender, one budget: a plain row that names it
        let r = show(USD, RELAYER, 1_000_000_000, false);
        assert_eq!(r.verdict, Verdict::Sign, "{}", r.text());
        let t = r.text();
        assert!(t.contains("Allowance to the venue") && t.contains("CoW Swap vault relayer (verified in this build) may take 1000 USDC for orders at CoW Swap: at most one budget"), "{t}");
        assert!(!t.contains("ERC-20 approve"), "{t}");
        // less than a budget, and none at all
        assert_eq!(show(USD, RELAYER, 5, false).verdict, Verdict::Sign);
        assert!(show(USD, RELAYER, 0, false).text().contains("taken back"));

        // to anyone else: refused, after the install or before it
        refused(show(USD, other, 1_000_000_000, false), "not the venue's spender");
        refused(show(USD, other, 1_000_000_000, true), "not the venue's spender");
        refused(show(USD, other, 1, false), "not the venue's spender");
        // more than one budget: refused
        refused(show(USD, RELAYER, 1_000_000_001, false), "more than the token's budget");
        refused(show(USD, RELAYER, 1_000_000_001, true), "more than the token's budget");
        // a token the mandate does not sell is not this rule's: the bold row, as before
        let r = show(COUNTER, other, 7, false);
        assert!(r.text().contains("ERC-20 approve"), "{}", r.text());
    }

    #[test]
    fn a_period_reads_as_it_is_counted() {
        assert!(period_text(6 * 3_600).starts_with("every 6 hours, counted from 00:00 UTC"));
        // five hours do not divide a day: the windows start at other hours each day
        assert!(period_text(5 * 3_600).starts_with("every 5 hours, counted from 1970-01-01 00:00 UTC"));
        assert!(period_text(86_400).contains("a payment or an order the agent registers ends with its period"));
    }

    #[test]
    fn a_trading_mandate_the_build_cannot_vouch_for_is_refused() {
        let refused = |r: Review, why: &str| {
            assert!(matches!(&r.verdict, Verdict::Refuse(m) if m.contains(why)), "{why}: {:?}\n{}", r.verdict, r.text());
            assert!(r.digest.is_none());
        };
        let (p, f, c) = (trading_params(), trading_facts(), cow());

        // venues and no period: an order's charge would never come back, and the policy does not install it
        refused(
            open_trading(&p, &kernel::Trading { period: 0, ..one_venue(&c) }, vec![c.clone()], &f),
            "trading venues and no budget period",
        );

        // the policy module is not known to hold periods and venues
        let mut old = trading_facts();
        old.trading_policy_modules.clear();
        refused(open_trading(&p, &one_venue(&c), vec![c.clone()], &old), "not known to enforce them");

        // a decoder the build does not know, and one whose code is pinned otherwise
        let mut unknown = one_venue(&c);
        unknown.venues[0].0 = COUNTER;
        refused(open_trading(&p, &unknown, vec![c.clone()], &f), "is not one this build knows");
        let mut other_code = one_venue(&c);
        other_code.venues[0].1 = B256::repeat_byte(1);
        refused(open_trading(&p, &other_code, vec![c.clone()], &f), "pins other code");

        // the laptop sends no config, or another one
        refused(open_trading(&p, &one_venue(&c), vec![], &f), "did not send the config");
        let lax = kernel::cow_config(B256::ZERO, 1800, &[(USD, WETH, U256::from(1), U256::from(1_000_000))]);
        refused(open_trading(&p, &one_venue(&c), vec![lax.clone()], &f), "did not send the config");

        // configs the decoder would refuse or that do not read to the last byte
        let bad = |pairs: &[(Address, Address, U256, U256)], life: u32, why: &str| {
            let config = kernel::cow_config(B256::ZERO, life, pairs);
            refused(open_trading(&p, &one_venue(&config), vec![config.clone()], &f), why);
        };
        let one = U256::from(1);
        bad(&[], 1800, "no pair");
        bad(&[(USD, WETH, one, one)], 0, "no order lifetime");
        bad(&[(USD, WETH, U256::ZERO, one)], 1800, "without a lowest price");
        bad(&[(USD, WETH, one, U256::ZERO)], 1800, "without a lowest price");
        bad(&[(USD, USD, one, one)], 1800, "without two tokens");
        bad(&[(USD, WETH, one, one), (USD, WETH, one, U256::from(2))], 1800, "lists a pair twice");
        bad(&[(WETH, USD, one, one)], 1800, "does not limit");
        bad(&vec![(USD, WETH, one, one); 17], 1800, "too many");
        let mut padded = c.to_vec();
        padded.extend_from_slice(&[0u8; 32]);
        let padded = Bytes::from(padded);
        refused(open_trading(&p, &one_venue(&padded), vec![padded.clone()], &f), "config for CoW Swap");

        // a sold token with a payee list
        let listed = kernel::PolicyParams { payees: vec![(USD, vec![COUNTER])], ..trading_params() };
        refused(open_trading(&listed, &one_venue(&c), vec![c.clone()], &f), "whose payees this mandate lists");

        // the settlement or the decoder among the targets
        for target in [SETTLEMENT, DECODER] {
            let mut reach = trading_params();
            reach.targets.push(target);
            reach.selectors.push(FixedBytes::from([0xec, 0x6c, 0xb1, 0x3f]));
            refused(open_trading(&reach, &one_venue(&c), vec![c.clone()], &f), "could sign any order");
        }
        // the venue's spender among the targets: through it the allowance would move (issue #149)
        let mut reach = trading_params();
        reach.targets.push(RELAYER);
        reach.selectors.push(FixedBytes::from([0xec, 0x6c, 0xb1, 0x3f]));
        refused(open_trading(&reach, &one_venue(&c), vec![c.clone()], &f), "CoW Swap's spender");

        // the same under a mandate with no venue of its own
        let mut plain = trading_params();
        plain.targets = vec![COUNTER, SETTLEMENT];
        plain.selectors = vec![FixedBytes::from(SELECTOR_INCREMENT), FixedBytes::from([0xec, 0x6c, 0xb1, 0x3f])];
        refused(open_trading(&plain, &kernel::Trading { period: 3_600, venues: vec![], ids: vec![] }, vec![], &f), "could sign any order");
        let spender = kernel::PolicyParams { targets: vec![COUNTER, RELAYER], ..clone_params(&plain) };
        refused(open_trading(&spender, &kernel::Trading { period: 3_600, venues: vec![], ids: vec![] }, vec![], &f), "CoW Swap's spender");
        refused(
            {
                let pdata = kernel::permission_data(POLICY, &plain, SIGNER, &key(2));
                let perm = FixedBytes::from([0x70, 0x6c, 0x61, 0x6e]);
                let mut o = op(kernel::execute_batch_calldata(vec![
                    (ACCOUNT, U256::ZERO, kernel::install_permission_calldata(perm, pdata, 1)),
                    (ACCOUNT, U256::ZERO, kernel::grant_execute_calldata(perm)),
                ]));
                o.gas_fees = kernel::pack_gas(1, 1);
                let bytes = SignRequest::new(&o, ENTRY, 31337, NOW + 120, None, BTreeMap::new(), None).to_bytes();
                open_request(&bytes, &commitment(&bytes), NOW, &enrolled(), &f)
            },
            "could sign any order",
        );

        // a venue twice
        let mut twice = one_venue(&c);
        twice.venues.push(twice.venues[0]);
        refused(open_trading(&p, &twice, vec![c.clone()], &f), "twice in one mandate");
    }

    fn clone_params(p: &kernel::PolicyParams) -> kernel::PolicyParams {
        kernel::PolicyParams {
            targets: p.targets.clone(),
            selectors: p.selectors.clone(),
            max_value_per_op: p.max_value_per_op,
            budget: p.budget,
            valid_until: p.valid_until,
            tokens: p.tokens.clone(),
            valid_after: p.valid_after,
            payees: p.payees.clone(),
        }
    }

    fn increment() -> PackedUserOp {
        let mut o = op(kernel::execute_calldata(COUNTER, U256::ZERO, &SELECTOR_INCREMENT));
        o.gas_fees = kernel::pack_gas(1_000_000, 2_000_000_000); // 2 gwei → 0.00102 ETH, under the cap
        o
    }

    #[test]
    fn a_counter_increment_is_shown_and_signable() {
        let r = open(&increment());
        assert_eq!(r.verdict, Verdict::Sign, "{}", r.text());
        let t = r.text();
        assert!(t.contains("increment()"), "{t}");
        assert!(t.contains("demo counter (verified in this build)"), "{t}");
        assert!(t.contains("\"demo counter\" (from the laptop — unverified)"), "{t}");
        assert!(t.contains("Maximum gas cost: 0.00102 ETH"), "{t}");
        assert!(t.contains("key 0 (root), sequence 7"), "{t}");
        assert!(!r.needs_second_confirmation());
        assert_eq!(r.digest_to_sign().unwrap(), SignRequest::parse(&request(&increment()).0, NOW, 0).unwrap().user_op_hash().unwrap());
    }

    #[test]
    fn the_checks_of_6_2() {
        let o = increment();
        let (bytes, c) = request(&o);
        let f = facts();
        // 1 commitment
        assert!(matches!(open_request(&bytes, "x", NOW, &enrolled(), &f).verdict, Verdict::Refuse(ref m) if m.contains("commitment")));
        // 2 expiry, with the 5-minute tolerance
        assert_eq!(open_request(&bytes, &c, NOW + 120 + 299, &enrolled(), &f).verdict, Verdict::Sign);
        assert!(matches!(open_request(&bytes, &c, NOW + 120 + 301, &enrolled(), &f).verdict, Verdict::Refuse(_)));
        // 3 enrollment
        assert!(matches!(open_request(&bytes, &c, NOW, &[], &f).verdict, Verdict::Refuse(ref m) if m.contains("not enrolled")));
        let other_chain = vec![EnrolledAccount::new(1, ENTRY, ACCOUNT)];
        assert!(matches!(open_request(&bytes, &c, NOW, &other_chain, &f).verdict, Verdict::Refuse(_)));
        // 4 initCode
        let mut o2 = o.clone();
        o2.init_code = Bytes::from(vec![1, 2, 3]);
        assert!(matches!(open(&o2).verdict, Verdict::Refuse(ref m) if m.contains("initCode")));
        // 5 nonce key
        let mut o3 = o.clone();
        o3.nonce = U256::from(1) << 64;
        assert!(matches!(open(&o3).verdict, Verdict::Refuse(ref m) if m.contains("nonce key")));
        // 6 hash: a request whose laptop hint lies is refused by the parser
        let mut v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        v["laptop"]["userOpHash"] = serde_json::json!(format!("{}", B256::repeat_byte(9)));
        let lying = serde_json::to_vec(&v).unwrap();
        let r = open_request(&lying, &commitment(&lying), NOW, &enrolled(), &f);
        assert!(matches!(r.verdict, Verdict::Refuse(ref m) if m.contains("differs from the recomputed")), "{:?}", r.verdict);
        assert!(r.digest_to_sign().is_err());
    }

    #[test]
    fn gas_cap_and_paymasters() {
        // 20 gwei × 510k gas = 0.0102 ETH > 0.005 ETH cap
        let r = open(&op(kernel::execute_calldata(COUNTER, U256::ZERO, &SELECTOR_INCREMENT)));
        assert!(matches!(r.verdict, Verdict::Refuse(ref m) if m.contains("exceeds this enrollment's cap")), "{:?}", r.verdict);
        // the known no-charge paymaster: shown, and the cap does not apply to the account
        let mut sponsored = op(kernel::execute_calldata(COUNTER, U256::ZERO, &SELECTOR_INCREMENT));
        let mut pm = PAYMASTER.to_vec();
        pm.extend_from_slice(&100_000u128.to_be_bytes());
        pm.extend_from_slice(&0u128.to_be_bytes());
        sponsored.paymaster_and_data = pm.into();
        let r = open(&sponsored);
        assert_eq!(r.verdict, Verdict::Sign, "{}", r.text());
        assert!(r.text().contains("sponsored by"), "{}", r.text());
        // any other paymaster is refused
        let mut other = sponsored.clone();
        let mut pm = SIGNER.to_vec();
        pm.extend_from_slice(&[0u8; 32]);
        other.paymaster_and_data = pm.into();
        assert!(matches!(open(&other).verdict, Verdict::Refuse(ref m) if m.contains("paymaster")));
    }

    /// The policy's own calls an allow-list may hold are named, not shown as bare selectors: a
    /// mandate with x402 payments lists two of them (seen as `0x4993d616` and `0xf3ea183e` on an
    /// owner's screen on 2026-11-27). The names are the ones the review checks them by.
    #[test]
    fn the_policys_x402_calls_are_named() {
        let sel = |signature: &str| -> [u8; 4] { alloy_primitives::keccak256(signature)[..4].try_into().unwrap() };
        assert_eq!(
            selector_name(sel("x402Authorize(address,address,address,uint256,uint256,uint256,bytes32)")),
            "x402Authorize (0x4993d616)"
        );
        assert_eq!(
            selector_name(sel("x402Reclaim(bytes32,address,address,uint256,uint256,uint256,bytes32)")),
            "x402Reclaim (0xf3ea183e)"
        );
        assert_eq!(selector_name(sel("orderRegister(address,bytes,bytes)")), "orderRegister (0x27ddae76)");
        assert_eq!(selector_name(sel("venueReclaim(bytes32,address,bytes)")), "venueReclaim (0x9278fcc9)");
    }

    /// A chain whose gas token is not ether (Arc testnet: USDC). Every
    /// native amount on the screen is named in that token, and a mandate's
    /// review says that its native limits and the token's own limit spend
    /// one balance. On a chain of ether neither changes.
    #[test]
    fn a_chain_with_its_own_gas_token_is_named_in_it() {
        let usdc = address!("3600000000000000000000000000000000000000");
        let with_usdc = |mut f: Facts| {
            f.native = Some(Native {
                symbol: "USDC".into(),
                token: Some(usdc),
            });
            f
        };
        // an operation over the cap: its cost and the cap are in the chain's token
        let (bytes, c) = request(&op(kernel::execute_calldata(
            COUNTER,
            U256::ZERO,
            &SELECTOR_INCREMENT,
        )));
        let r = open_request(&bytes, &c, NOW, &enrolled(), &with_usdc(facts()));
        assert!(
            matches!(r.verdict, Verdict::Refuse(ref m) if m.contains("0.0102 USDC exceeds this enrollment's cap of 0.005 USDC")),
            "{:?}",
            r.verdict
        );
        assert!(
            r.text().contains("Maximum gas cost: 0.0102 USDC"),
            "{}",
            r.text()
        );
        assert!(!r.text().contains("ETH"), "{}", r.text());
        // the same operation where the gas token is ether
        let r = open_request(&bytes, &c, NOW, &enrolled(), &facts());
        assert!(
            matches!(r.verdict, Verdict::Refuse(ref m) if m.contains("0.0102 ETH exceeds this enrollment's cap of 0.005 ETH"))
        );

        // a mandate: its two native limits in the token, and the note on the one balance
        let plain = kernel::Trading {
            period: 3_600,
            venues: vec![],
            ids: vec![],
        };
        let r = open_trading(
            &trading_params(),
            &plain,
            vec![],
            &with_usdc(trading_facts()),
        );
        assert_eq!(r.verdict, Verdict::Sign, "{}", r.text());
        let t = r.text();
        assert!(t.contains("Max value per operation: 0 USDC"), "{t}");
        assert!(t.contains("Budget: 0.01 USDC"), "{t}");
        assert!(
            t.contains("One balance: USDC is this chain's gas token and also the token 0x3600000000000000000000000000000000000000"),
            "{t}"
        );
        assert!(!t.contains(" ETH"), "{t}");
        let r = open_trading(&trading_params(), &plain, vec![], &trading_facts());
        assert!(
            r.text().contains("Budget: 0.01 ETH") && !r.text().contains("One balance"),
            "{}",
            r.text()
        );
    }

    /// Gas limits and fees are the laptop's numbers, up to 2^128 - 1 each
    /// (`preVerificationGas` up to 2^256 - 1): the cost shown is exact or the
    /// operation is refused, never a panic or a wrapped, smaller number.
    /// Found by the `operation` fuzz target (a sponsored operation whose two
    /// paymaster gas limits overflowed their u128 sum).
    #[test]
    fn the_largest_gas_numbers_neither_panic_nor_wrap() {
        let mut o = op(kernel::execute_calldata(COUNTER, U256::ZERO, &SELECTOR_INCREMENT));
        let mut pm = PAYMASTER.to_vec();
        pm.extend_from_slice(&u128::MAX.to_be_bytes());
        pm.extend_from_slice(&u128::MAX.to_be_bytes());
        o.paymaster_and_data = pm.into();
        // the paymaster's two limits alone at their largest: the cost is the exact 256-bit one
        let (vg, cg) = split(o.account_gas_limits);
        let (_, fee) = split(o.gas_fees);
        let exact = (U256::from(vg) + U256::from(cg) + U256::from(u128::MAX) * U256::from(2) + o.pre_verification_gas) * U256::from(fee);
        let r = open(&o);
        assert!(r.text().contains(&format!("Maximum gas cost: {} ETH", format_ether(exact))), "{}", r.text());
        // the four limits at their largest fit a word summed; times the largest fee they do not
        o.account_gas_limits = kernel::pack_gas(u128::MAX, u128::MAX);
        o.gas_fees = kernel::pack_gas(u128::MAX, u128::MAX);
        assert!(matches!(open(&o).verdict, Verdict::Refuse(ref m) if m.contains("beyond 2^256 wei")), "{:?}", open(&o).verdict);
        // every number at its largest: no word holds the sum either, and it is refused, sponsored or not
        o.pre_verification_gas = U256::MAX;
        assert!(matches!(open(&o).verdict, Verdict::Refuse(ref m) if m.contains("beyond 2^256 wei")), "{:?}", open(&o).verdict);
        o.paymaster_and_data = Bytes::new();
        assert!(matches!(open(&o).verdict, Verdict::Refuse(ref m) if m.contains("beyond 2^256 wei")), "{:?}", open(&o).verdict);
        // fits a word, but not the account's cap: refused by the cap
        o.pre_verification_gas = U256::from(50_000u64);
        o.gas_fees = kernel::pack_gas(1, 1u128 << 64);
        assert!(matches!(open(&o).verdict, Verdict::Refuse(ref m) if m.contains("exceeds this enrollment's cap")), "{:?}", open(&o).verdict);
    }

    #[test]
    fn admin_calls_are_decoded_with_their_effects() {
        let me = ACCOUNT;
        let phone_key = key(9);
        // the handover batch set_root builds with the recovery pivot
        let batch = kernel::execute_batch_calldata(vec![
            (me, U256::ZERO, kernel::change_root_calldata(RECOVERY, None)),
            (me, U256::ZERO, kernel::uninstall_validator_call(VALIDATOR)),
            (me, U256::ZERO, kernel::install_validator_call(kernel::validator_id(VALIDATOR), &phone_key, 3)),
            (me, U256::ZERO, kernel::change_root_calldata(VALIDATOR, None)),
        ]);
        let mut o = op(batch);
        o.gas_fees = kernel::pack_gas(1, 1);
        let r = open(&o);
        let t = r.text();
        assert_eq!(r.verdict, Verdict::Sign, "{t}");
        assert!(r.needs_second_confirmation());
        assert!(t.contains("! Hand control of this account to validator"), "{t}");
        assert!(t.contains("this phone will no longer control the account"), "{t}");
        assert!(t.contains(&format!("! Hand control of this account to key: {}", fingerprint(&phone_key))), "{t}");
        assert!(t.contains("Call 4 of 4"), "{t}");

        // add-recovery: install + grant changeRootValidator
        let mut o = op(kernel::add_recovery_calldata(me, RECOVERY, kernel::recovery_install_data(&key(4), None), 2));
        o.gas_fees = kernel::pack_gas(1, 1);
        let r = open(&o);
        let t = r.text();
        assert_eq!(r.verdict, Verdict::Sign, "{t}");
        assert!(t.contains("! Install a recovery key"), "{t}");
        assert!(t.contains("take over this account at once, with no delay"), "{t}");
        assert!(t.contains("may take over this account"), "{t}");

        // replace-recovery (issue #114): the old key goes and the new one comes, each said as that
        let mut o = op(kernel::replace_recovery_calldata(me, &[RECOVERY], RECOVERY, kernel::recovery_install_data(&key(5), None), 3));
        o.gas_fees = kernel::pack_gas(1, 1);
        let r = open(&o);
        let t = r.text();
        assert_eq!(r.verdict, Verdict::Sign, "{t}");
        assert!(t.contains("! Remove the recovery key"), "{t}");
        assert!(t.contains(&format!("! Install a recovery key: {}", fingerprint(&key(5)))), "{t}");
        assert!(t.contains("may take over this account") && t.contains("Call 3 of 3"), "{t}");
        // remove-recovery: the grant is withdrawn and the key removed, with what that costs
        let mut o = op(kernel::remove_recovery_calldata(me, &[RECOVERY]));
        o.gas_fees = kernel::pack_gas(1, 1);
        let r = open(&o);
        let t = r.text();
        assert_eq!(r.verdict, Verdict::Sign, "{t}");
        assert!(t.contains("! Remove the recovery key") && t.contains("losing the owner key loses the account"), "{t}");
        assert!(t.contains("Forbid") && !t.contains("Install a recovery key"), "{t}");

        // an agent permission with its mandate, then the revoke
        let params = kernel::PolicyParams {
            targets: vec![COUNTER],
            selectors: vec![FixedBytes::from(SELECTOR_INCREMENT)],
            max_value_per_op: 1000,
            budget: 10u128.pow(18),
            valid_until: NOW + 86_400,
            tokens: vec![(TOKEN, 5, 50, B256::repeat_byte(1))],
            valid_after: 0, payees: vec![(TOKEN, vec![RECOVERY])],
        };
        let perm = FixedBytes::from([0x74, 0x65, 0x73, 0x31]);
        let pdata = kernel::permission_data(POLICY, &params, SIGNER, &key(2));
        let mut o = op(kernel::execute_batch_calldata(vec![
            (me, U256::ZERO, kernel::install_permission_calldata(perm, pdata, 1)),
            (me, U256::ZERO, kernel::grant_execute_calldata(perm)),
        ]));
        o.gas_fees = kernel::pack_gas(1, 1);
        let r = open(&o);
        let t = r.text();
        assert!(matches!(&r.verdict, Verdict::SignWithWarnings(w) if w.len() == 1 && w[0].contains("x402 signing domain")), "{t}");
        assert!(t.contains("Install agent permission: 0x74657331"), "{t}");
        assert!(t.contains(&format!("Agent key: {}", fingerprint(&key(2)))), "{t}");
        assert!(t.contains("increment (0xd09de08a)"), "{t}");
        assert!(t.contains("Budget: 1 ETH"), "{t}");
        assert!(t.contains("x402 payments allowed"), "{t}");
        assert!(t.contains("Allow permission 0x74657331 to call: execute"), "{t}");
        assert!(r.needs_second_confirmation(), "the signing domain of a token this build does not know: {t}");
        // No payee list (#214). What the review does depends on what the mandate
        // gives the agent for this token: a function of it or x402 payments in
        // it, refused as an open list (#514), or neither, "none".
        let payee_row = |targets: Vec<Address>, domain: B256| {
            let p = kernel::PolicyParams {
                // one function for each target: the counter's increment(), the token's transfer
                selectors: targets.iter().map(|t| FixedBytes::from(if *t == COUNTER { SELECTOR_INCREMENT } else { [0xa9, 0x05, 0x9c, 0xbb] })).collect(),
                targets,
                max_value_per_op: 1000,
                budget: 10u128.pow(18),
                valid_until: NOW + 86_400,
                tokens: vec![(TOKEN, 5, 50, domain)],
                valid_after: 0,
                payees: vec![],
            };
            let pdata = kernel::permission_data(POLICY, &p, SIGNER, &key(2));
            let mut o = op(kernel::execute_batch_calldata(vec![
                (me, U256::ZERO, kernel::install_permission_calldata(perm, pdata, 1)),
                (me, U256::ZERO, kernel::grant_execute_calldata(perm)),
            ]));
            o.gas_fees = kernel::pack_gas(1, 1);
            let r = open(&o);
            let t = r.text();
            match r.verdict {
                Verdict::Refuse(why) => Err(why),
                _ => {
                    let rows: Vec<&str> = t.lines().filter(|l| l.contains("Token payee: ")).collect();
                    assert_eq!(rows.len(), 1, "{t}");
                    Ok(rows[0].to_string())
                }
            }
        };
        let x402 = B256::repeat_byte(1);
        // x402 payments in the token and no function of it: the agent would pay
        // any seller, refused
        let why = payee_row(vec![COUNTER], x402).unwrap_err();
        assert!(why.contains("pay x402 in") && why.contains("without a payee list"), "{why}");
        // neither a function of the token nor x402: no recipient for the agent to pick
        let row = payee_row(vec![COUNTER], B256::ZERO).unwrap();
        assert!(row.contains("none — paid to nobody") && !row.contains("anyone"), "{row}");
        // a function of the token on the allow-list, with x402 or without: the agent would pick, refused
        for domain in [x402, B256::ZERO] {
            let why = payee_row(vec![COUNTER, TOKEN], domain).unwrap_err();
            assert!(why.contains("call transfer (0xa9059cbb)") && why.contains("without a payee list"), "{why}");
        }

        // the same mandate with a payee list for its token
        let listed = kernel::PolicyParams { payees: vec![(TOKEN, vec![COUNTER, RECOVERY])], ..params };
        let install = |p: &kernel::PolicyParams, module_facts: &Facts| {
            let pdata = kernel::permission_data(POLICY, p, SIGNER, &key(2));
            let mut o = op(kernel::execute_batch_calldata(vec![
                (me, U256::ZERO, kernel::install_permission_calldata(perm, pdata, 1)),
                (me, U256::ZERO, kernel::grant_execute_calldata(perm)),
            ]));
            o.gas_fees = kernel::pack_gas(1, 1);
            let (bytes, c) = request(&o);
            open_request(&bytes, &c, NOW, &enrolled(), module_facts)
        };
        let r = install(&listed, &facts());
        let t = r.text();
        assert!(matches!(&r.verdict, Verdict::SignWithWarnings(w) if w.len() == 1 && w[0].contains("x402 signing domain")), "{t}");
        assert_eq!(t.matches("Token payee: ").count(), 2, "{t}");
        assert!(t.contains(&format!("only to {}", COUNTER.to_checksum(None))), "{t}");
        assert!(!t.contains("anyone — the agent picks"), "{t}");
        // a policy module that would ignore the lists: nothing is shown as if enforced
        let mut older = facts();
        older.payee_policy_modules.clear();
        assert!(matches!(install(&listed, &older).verdict, Verdict::Refuse(ref m) if m.contains("not known to enforce")));
        // lists the policy itself would refuse
        for bad in [
            vec![(TOKEN, vec![])],
            vec![(TOKEN, vec![COUNTER, COUNTER])],
            vec![(TOKEN, vec![Address::ZERO])],
            vec![(COUNTER, vec![RECOVERY])],
            vec![(TOKEN, vec![COUNTER]), (TOKEN, vec![RECOVERY])],
        ] {
            let p = kernel::PolicyParams { payees: bad, ..kernel::PolicyParams { payees: vec![], ..clone_params(&listed) } };
            assert!(matches!(install(&p, &facts()).verdict, Verdict::Refuse(_)));
        }
        // a limited token with an entry its limits are not checked on (permit, a plain
        // transfer to it): refused, with a payee list and without; `transfer` is fine
        for payees in [vec![], vec![(TOKEN, vec![COUNTER])]] {
            let with = |selector: [u8; 4]| kernel::PolicyParams {
                targets: vec![COUNTER, TOKEN],
                selectors: vec![FixedBytes::from(SELECTOR_INCREMENT), FixedBytes::from(selector)],
                payees: payees.clone(),
                ..clone_params(&listed)
            };
            for other in [[0xd5, 0x05, 0xac, 0xcf], [0, 0, 0, 0]] {
                let r = install(&with(other), &facts());
                assert!(matches!(r.verdict, Verdict::Refuse(ref m) if m.contains("past its limits")), "{}", r.text());
            }
            // `transfer` with a payee list; without one it is an open list (#514)
            let r = install(&with([0xa9, 0x05, 0x9c, 0xbb]), &facts());
            if payees.is_empty() {
                assert!(matches!(r.verdict, Verdict::Refuse(ref m) if m.contains("without a payee list")), "{}", r.text());
            } else {
                assert!(matches!(&r.verdict, Verdict::SignWithWarnings(w) if w.len() == 1 && w[0].contains("x402 signing domain")), "{}", r.text());
            }
        }
        // Permit2 as a target, whatever the function
        let permit2 = kernel::PolicyParams {
            targets: vec![COUNTER, alloy_primitives::address!("000000000022D473030F116dDEE9F6B43aC78BA3")],
            selectors: vec![FixedBytes::from(SELECTOR_INCREMENT), FixedBytes::from([0x87, 0x51, 0x7c, 0x45])],
            payees: vec![],
            ..clone_params(&listed)
        };
        let r = install(&permit2, &facts());
        assert!(matches!(r.verdict, Verdict::Refuse(ref m) if m.contains("Permit2")), "{}", r.text());
        // a module's install hooks on any target, and a module holding a key of the account under any function
        for hook in [SELECTOR_MODULE_ON_INSTALL, SELECTOR_MODULE_ON_UNINSTALL] {
            let hooked = kernel::PolicyParams {
                targets: vec![COUNTER],
                selectors: vec![FixedBytes::from(hook)],
                payees: vec![],
                ..clone_params(&listed)
            };
            let r = install(&hooked, &facts());
            assert!(matches!(r.verdict, Verdict::Refuse(ref m) if m.contains("install hook")), "{}", r.text());
        }
        for module in [VALIDATOR, RECOVERY, SIGNER] {
            let on_module = kernel::PolicyParams {
                targets: vec![module],
                selectors: vec![FixedBytes::from(SELECTOR_INCREMENT)],
                payees: vec![],
                ..clone_params(&listed)
            };
            let r = install(&on_module, &facts());
            assert!(matches!(r.verdict, Verdict::Refuse(ref m) if m.contains("holds a key of this account")), "{}", r.text());
        }
        let mut o = op(kernel::uninstall_permission_calldata(perm));
        o.gas_fees = kernel::pack_gas(1, 1);
        let r = open(&o);
        assert_eq!(r.verdict, Verdict::Sign, "{}", r.text());
        assert!(r.text().contains("Remove permission: 0x74657331"));
    }

    /// A root operation whose calls are all self-calls, in one batch.
    fn open_self_calls(calls: Vec<Bytes>) -> Review {
        let mut o = op(kernel::execute_batch_calldata(calls.into_iter().map(|c| (ACCOUNT, U256::ZERO, c)).collect()));
        o.gas_fees = kernel::pack_gas(1, 1);
        open(&o)
    }

    /// Kernel installs `changeRootValidator`'s validator data only when the
    /// validator is not installed yet, and ignores it otherwise, an install
    /// earlier in the same batch included (issue #147). A key carried there
    /// would be shown as the one taking control while another one does.
    #[test]
    fn a_root_change_that_carries_a_key_is_refused() {
        let (laptops, owners) = (key(11), key(12));
        // the issue's batch: root goes to the key of call 1, and call 2 names the owner's
        let r = open_self_calls(vec![
            kernel::install_validator_call(kernel::validator_id(RECOVERY), &laptops, 2),
            kernel::change_root_calldata(RECOVERY, Some(&owners)),
        ]);
        assert!(!r.text().contains(&fingerprint(&owners)) && !r.text().contains("Hand control"), "{}", r.text());
        assert!(matches!(r.verdict, Verdict::Refuse(ref m) if m.contains("carries a key")), "{:?}", r.verdict);
        // alone, for a validator installed or not, and whatever the bytes are
        let mut garbage = IKernel::changeRootValidatorCall::abi_decode(&kernel::change_root_calldata(VALIDATOR, None)).unwrap();
        garbage.validatorData = Bytes::from(vec![1]);
        for data in [kernel::change_root_calldata(RECOVERY, Some(&owners)), kernel::change_root_calldata(VALIDATOR, Some(&owners)), garbage.abi_encode().into()] {
            let r = open_self_calls(vec![data]);
            assert!(matches!(r.verdict, Verdict::Refuse(ref m) if m.contains("carries a key")), "{:?}", r.verdict);
            assert!(!r.text().contains("Hand control"), "{}", r.text());
        }
    }

    /// What the screen says of the new root is what Kernel does with a root
    /// change without validator data: the key installed in the batch, or the
    /// validator alone when its key was installed before.
    #[test]
    fn a_root_change_names_the_key_installed_in_the_batch() {
        let k = key(11);
        let r = open_self_calls(vec![
            kernel::install_validator_call(kernel::validator_id(RECOVERY), &k, 2),
            kernel::change_root_calldata(RECOVERY, None),
        ]);
        assert_eq!(r.verdict, Verdict::Sign, "{}", r.text());
        assert!(r.text().contains(&format!("! Hand control of this account to key: {}", fingerprint(&k))), "{}", r.text());
        let r = open_self_calls(vec![kernel::change_root_calldata(RECOVERY, None)]);
        let t = r.text();
        assert_eq!(r.verdict, Verdict::Sign, "{t}");
        assert!(t.contains("! Hand control of this account to validator: 0x3000000000000000000000000000000000000003") && !t.contains("to key"), "{t}");
    }

    /// #213: on the token the build knows as wrapped ether, and there only, a
    /// root call of `deposit()` or `withdraw(uint256)` is read as a wrap or
    /// an unwrap. Anywhere else, and in any other shape, it stays a call the
    /// phone cannot decode.
    #[test]
    fn wrapped_ether_is_wrapped_and_unwrapped_from_the_root_key() {
        let mut wraps = trading_facts();
        wraps.wrapped_native = vec![WETH];
        let ask = |facts: &Facts, target: Address, value: u64, data: &[u8]| {
            let mut o = op(kernel::execute_calldata(target, U256::from(value), data));
            o.gas_fees = kernel::pack_gas(1, 1);
            let (bytes, c) = request(&o);
            open_request(&bytes, &c, NOW, &enrolled(), facts)
        };
        let deposit = [0xd0, 0xe3, 0x0d, 0xb0];
        let withdraw = |amount: u64| [&[0x2e, 0x1a, 0x7d, 0x4d][..], &U256::from(amount).to_be_bytes::<32>()].concat();
        let two_finney = 2_000_000_000_000_000u64;

        // deposit() with value: a wrap of that much
        let r = ask(&wraps, WETH, two_finney, &deposit);
        assert_eq!(r.verdict, Verdict::Sign, "{}", r.text());
        assert!(r.text().contains("Wrap: 0.002 ETH into WETH, kept by this account"), "{}", r.text());
        // without value it wraps nothing, and the screen says so
        let r = ask(&wraps, WETH, 0, &deposit);
        assert_eq!(r.verdict, Verdict::Sign, "{}", r.text());
        assert!(r.text().contains("Wrap: nothing"), "{}", r.text());
        // withdraw(amount): an unwrap of that much, in the token's units
        let r = ask(&wraps, WETH, 0, &withdraw(two_finney));
        assert_eq!(r.verdict, Verdict::Sign, "{}", r.text());
        assert!(r.text().contains("Unwrap: 0.002 WETH into ETH, kept by this account"), "{}", r.text());

        // a withdraw that also sends value
        assert!(matches!(ask(&wraps, WETH, 1, &withdraw(two_finney)).verdict, Verdict::Refuse(ref m) if m.contains("also sends value")));
        // the same calls where the build does not know the token as wrapped ether:
        // the token without the fact, another token, an unknown address
        for (facts, target) in [(trading_facts(), WETH), (wraps.clone(), USD), (wraps.clone(), PAYMASTER)] {
            for data in [deposit.to_vec(), withdraw(two_finney)] {
                assert!(matches!(ask(&facts, target, 0, &data).verdict, Verdict::Refuse(ref m) if m.contains("cannot decode")), "{target} {data:02x?}");
            }
        }
        // another shape: bytes after deposit(), a short or long withdraw
        for data in [[&deposit[..], &[0u8; 32][..]].concat(), withdraw(two_finney)[..35].to_vec(), [&withdraw(two_finney)[..], &[0u8][..]].concat()] {
            assert!(matches!(ask(&wraps, WETH, 0, &data).verdict, Verdict::Refuse(ref m) if m.contains("cannot decode")), "{data:02x?}");
        }
    }

    /// #251, decision 2: on a policy the build knows to have a guardian per
    /// mandate, the account's `setGuardian` and `pause` are read, each in its
    /// canonical encoding only; a guardian named and a pause for another
    /// account stand out. On any other policy they stay calls the phone
    /// cannot decode.
    #[test]
    fn the_guardian_and_its_pause_are_read_on_a_policy_that_has_them() {
        let mut f = facts();
        f.guardian_policy_modules = vec![POLICY];
        let ask = |facts: &Facts, value: u64, data: &[u8]| {
            let mut o = op(kernel::execute_calldata(POLICY, U256::from(value), data));
            o.gas_fees = kernel::pack_gas(1, 1);
            let (bytes, c) = request(&o);
            open_request(&bytes, &c, NOW, &enrolled(), facts)
        };
        let id = |p: [u8; 4]| B256::right_padding_from(&p);
        let word = |a: Address| B256::left_padding_from(a.as_slice());
        let guardian = Address::repeat_byte(0x9a);
        let set = |id: B256, g: B256| [&SELECTOR_SET_GUARDIAN[..], &id[..], &g[..]].concat();
        let pause = |acct: Address, id: B256, module: Address, flag: u8| {
            let mut f = [0u8; 32];
            f[31] = flag;
            [&SELECTOR_PAUSE[..], &word(acct)[..], &id[..], &word(module)[..], &f[..]].concat()
        };
        let perm = id(*b"trad");

        let r = ask(&f, 0, &set(perm, word(guardian)));
        assert_eq!(r.verdict, Verdict::Sign, "{}", r.text());
        assert!(r.text().contains(&format!("! Guardian: {} for permission 0x74726164: it may pause", guardian.to_checksum(None))), "{}", r.text());
        let r = ask(&f, 0, &set(perm, B256::ZERO));
        assert_eq!(r.verdict, Verdict::Sign, "{}", r.text());
        assert!(r.text().contains("! Guardian: none for permission 0x74726164"), "{}", r.text());

        let r = ask(&f, 0, &pause(ACCOUNT, perm, COUNTER, 1));
        assert_eq!(r.verdict, Verdict::Sign, "{}", r.text());
        assert!(r.text().contains("Pause: 0x") && r.text().contains("in permission 0x74726164: the policy refuses its calls"), "{}", r.text());
        let r = ask(&f, 0, &pause(ACCOUNT, perm, COUNTER, 0));
        assert!(r.text().contains("! Lift pause: 0x") && r.text().contains("its calls are allowed again"), "{}", r.text());
        assert!(!ask(&f, 0, &pause(ACCOUNT, perm, COUNTER, 1)).text().contains("! Pause:"), "a pause is a plain row");
        let other = Address::repeat_byte(0x77);
        let r = ask(&f, 0, &pause(other, perm, COUNTER, 1));
        assert!(r.text().contains(&format!("! Pause, as guardian: ")) && r.text().contains(&other.to_checksum(None)), "{}", r.text());

        // value sent with it, or another encoding: refused
        assert!(matches!(ask(&f, 1, &set(perm, word(guardian))).verdict, Verdict::Refuse(ref m) if m.contains("also sends value")));
        let mut dirty_id = perm;
        dirty_id.0[31] = 1;
        let mut dirty_address = word(guardian);
        dirty_address.0[0] = 1;
        for data in [
            set(dirty_id, word(guardian)),
            set(perm, dirty_address),
            set(perm, word(guardian))[..67].to_vec(),
            [&set(perm, word(guardian))[..], &[0u8][..]].concat(),
            pause(ACCOUNT, perm, COUNTER, 2),
            pause(ACCOUNT, dirty_id, COUNTER, 1),
            pause(ACCOUNT, perm, COUNTER, 1)[..131].to_vec(),
        ] {
            assert!(matches!(ask(&f, 0, &data).verdict, Verdict::Refuse(ref m) if m.contains("canonical")), "{data:02x?}");
        }
        // a policy the build does not know to have a guardian: not decoded
        for data in [set(perm, word(guardian)), pause(ACCOUNT, perm, COUNTER, 1)] {
            assert!(matches!(ask(&facts(), 0, &data).verdict, Verdict::Refuse(ref m) if m.contains("cannot decode")), "{data:02x?}");
        }

        // In one operation, a guardian call before a change of the account's
        // validators would apply to the mandate the operation replaces:
        // refused. After it, as the CLI's rotation sends it: read
        let batch = |calls: Vec<(Address, U256, Bytes)>| {
            let mut o = op(kernel::execute_batch_calldata(calls));
            o.gas_fees = kernel::pack_gas(1, 1);
            let (bytes, c) = request(&o);
            open_request(&bytes, &c, NOW, &enrolled(), &f)
        };
        let id4 = kernel::PermissionId::from(*b"trad");
        let uninstall = (ACCOUNT, U256::ZERO, kernel::uninstall_permission_calldata(id4));
        let name = (POLICY, U256::ZERO, Bytes::from(set(perm, word(guardian))));
        let r = batch(vec![name.clone(), uninstall.clone()]);
        assert!(matches!(&r.verdict, Verdict::Refuse(m) if m.contains("before a change of the account's validators")), "{:?}", r.verdict);
        let r = batch(vec![uninstall, name]);
        assert!(!matches!(&r.verdict, Verdict::Refuse(m) if m.contains("before a change")), "{:?}", r.verdict);
    }

    #[test]
    fn what_is_never_signed_6_5() {
        let me = ACCOUNT;
        let mut o = op(kernel::execute_calldata(COUNTER, U256::ZERO, &[0xde, 0xad, 0xbe, 0xef]));
        o.gas_fees = kernel::pack_gas(1, 1);
        // an unknown external call: refused, allowed in expert mode with the bold warning
        assert!(matches!(open(&o).verdict, Verdict::Refuse(ref m) if m.contains("cannot decode")));
        // increment() is a selector, not a contract: on an unknown target it is an unknown call
        let mut inc_elsewhere = op(kernel::execute_calldata(PAYMASTER, U256::ZERO, &SELECTOR_INCREMENT));
        inc_elsewhere.gas_fees = kernel::pack_gas(1, 1);
        assert!(matches!(open(&inc_elsewhere).verdict, Verdict::Refuse(ref m) if m.contains("cannot decode")));
        let mut expert = enrolled();
        expert[0].expert_mode = true;
        let (bytes, c) = request(&o);
        let r = open_request(&bytes, &c, NOW, &expert, &facts());
        assert!(matches!(r.verdict, Verdict::SignWithWarnings(_)), "{:?}", r.verdict);
        assert!(r.needs_second_confirmation());
        // delegatecall
        let mut dc = kernel::execute_calldata(COUNTER, U256::ZERO, &SELECTOR_INCREMENT).to_vec();
        dc[4] = 0xff; // execMode's first byte
        let mut o = op(dc.into());
        o.gas_fees = kernel::pack_gas(1, 1);
        assert!(matches!(open(&o).verdict, Verdict::Refuse(ref m) if m.contains("delegatecall")));
        // an unknown self-call
        let mut o = op(kernel::execute_calldata(me, U256::ZERO, &[1, 2, 3, 4]));
        o.gas_fees = kernel::pack_gas(1, 1);
        assert!(matches!(open(&o).verdict, Verdict::Refuse(ref m) if m.contains("not a Kernel admin call")));
        // a top-level call that is neither execute nor uninstallValidation
        let mut o = op(Bytes::from(vec![9, 9, 9, 9]));
        o.gas_fees = kernel::pack_gas(1, 1);
        assert!(matches!(open(&o).verdict, Verdict::Refuse(_)));
        // a label that is not plain text
        let (bytes, _) = request(&increment());
        let mut v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        v["laptop"]["command"] = serde_json::json!("owner\u{202e}noitarepo");
        let b = serde_json::to_vec(&v).unwrap();
        assert!(matches!(open_request(&b, &commitment(&b), NOW, &enrolled(), &facts()).verdict, Verdict::Refuse(ref m) if m.contains("plain text")));
    }

    /// §9.2: every change that changes the hash must change the screen or be
    /// refused — the request's fields one by one, and every byte of the
    /// calldata.
    #[test]
    fn tamper_every_hash_covered_field() {
        // every decoder in one batch: an external call with value, an ERC-20 transfer, a
        // permission install with its mandate, a validator install, a grant, a root change
        let golden = {
            let me = ACCOUNT;
            let perm = FixedBytes::from([0x74, 0x65, 0x73, 0x31]);
            let params = kernel::PolicyParams {
                targets: vec![COUNTER], selectors: vec![FixedBytes::from(SELECTOR_INCREMENT)], max_value_per_op: 1000,
                budget: 10u128.pow(18), valid_until: NOW + 86_400, tokens: vec![(SIGNER, 5, 50, B256::repeat_byte(1))], valid_after: 0,
                payees: vec![(SIGNER, vec![PAYMASTER])],
            };
            let mut transfer = SELECTOR_ERC20_TRANSFER.to_vec();
            transfer.extend_from_slice(&[0u8; 12]);
            transfer.extend_from_slice(PAYMASTER.as_slice());
            transfer.extend_from_slice(&U256::from(5).to_be_bytes::<32>());
            let mut o = op(kernel::execute_batch_calldata(vec![
                (COUNTER, U256::from(5), Bytes::copy_from_slice(&SELECTOR_INCREMENT)),
                (SIGNER, U256::ZERO, transfer.into()),
                (me, U256::ZERO, kernel::install_permission_calldata(perm, kernel::permission_data(POLICY, &params, SIGNER, &key(2)), 1)),
                (me, U256::ZERO, kernel::grant_execute_calldata(perm)),
                (me, U256::ZERO, kernel::install_validator_call(kernel::validator_id(RECOVERY), &key(4), 2)),
                (me, U256::ZERO, kernel::change_root_calldata(RECOVERY, None)),
            ]));
            o.gas_fees = kernel::pack_gas(1, 1);
            o
        };
        let base = open(&golden);
        assert!(matches!(&base.verdict, Verdict::SignWithWarnings(w) if w.len() == 1 && w[0].contains("x402 signing domain")), "{}", base.text());
        let base_text = base.text_without_hash();
        let base_hash = base.digest_to_sign().unwrap();
        let mut refused = 0usize;
        let mut shown = 0usize;
        let mut check = |what: &str, o: &PackedUserOp| {
            let r = open(o);
            let hash = crate::user_op::user_op_hash(o, ENTRY, 31337);
            assert_ne!(hash, base_hash, "{what}: the mutation did not change the hash");
            if r.verdict != Verdict::Sign && !matches!(r.verdict, Verdict::SignWithWarnings(_)) {
                refused += 1;
                return;
            }
            // the hash row is excluded: it changes by definition and proves nothing
            assert_ne!(r.text_without_hash(), base_text, "{what}: the hash changed but the screen did not");
            shown += 1;
        };
        let mut o = golden.clone();
        o.nonce = U256::from(8);
        check("nonce", &o);
        let mut o = golden.clone();
        o.account_gas_limits = kernel::pack_gas(150_000, 300_000);
        check("swapped verification and call gas", &o);
        let mut o = golden.clone();
        o.pre_verification_gas = U256::from(60_001);
        check("preVerificationGas", &o);
        let mut o = golden.clone();
        o.gas_fees = kernel::pack_gas(2, 1);
        check("maxPriorityFeePerGas", &o);
        let mut o = golden.clone();
        o.gas_fees = kernel::pack_gas(1, 2);
        check("maxFeePerGas", &o);
        let mut o = golden.clone();
        let mut pm = PAYMASTER.to_vec();
        pm.extend_from_slice(&[0u8; 32]);
        o.paymaster_and_data = pm.into();
        check("paymasterAndData", &o);
        // every byte of the calldata, with two flips: the low bit and the high bit
        for i in 0..golden.call_data.len() {
            for mask in [0x01u8, 0x80] {
                let mut cd = golden.call_data.to_vec();
                cd[i] ^= mask;
                let mut o = golden.clone();
                o.call_data = cd.into();
                check(&format!("callData byte {i} ^ {mask:#04x}"), &o);
            }
        }
        assert!(shown > 100 && refused > 100, "both outcomes occur: shown {shown}, refused {refused}");
    }

    /// The review of PR #30: hash-covered fields the screen did not show must be
    /// refused — the permission's pass flags, hooks and hook data, deinit data,
    /// ERC-20 padding, trailing bytes — and an unknown module is not a warning.
    #[test]
    fn hidden_fields_are_refused() {
        let me = ACCOUNT;
        let quiet = |cd: Bytes| {
            let mut o = op(cd);
            o.gas_fees = kernel::pack_gas(1, 1);
            o
        };
        let perm = FixedBytes::from([0x74, 0x65, 0x73, 0x31]);
        let params = kernel::PolicyParams {
            targets: vec![COUNTER], selectors: vec![FixedBytes::from(SELECTOR_INCREMENT)], max_value_per_op: 1, budget: 2,
            valid_until: NOW + 10, tokens: vec![], valid_after: 0, payees: vec![],
        };
        let pdata = kernel::permission_data(POLICY, &params, SIGNER, &key(2));
        let install = |pdata: Bytes| quiet(kernel::execute_calldata(me, U256::ZERO, &kernel::install_permission_calldata(perm, pdata, 1)));
        assert_eq!(open(&install(pdata.clone())).verdict, Verdict::Sign);
        // the policy entry's flag: SKIP_USEROP means the mandate on screen is not enforced
        let entries = Vec::<Bytes>::abi_decode(&pdata).unwrap();
        let flip_flag = |i: usize, flag: [u8; 2]| {
            let mut e = entries.clone();
            let mut raw = e[i].to_vec();
            raw[..2].copy_from_slice(&flag);
            e[i] = raw.into();
            Bytes::from(e.abi_encode())
        };
        assert!(matches!(open(&install(flip_flag(0, [0, 1]))).verdict, Verdict::Refuse(ref m) if m.contains("skips its policy")));
        assert!(matches!(open(&install(flip_flag(1, [0, 2]))).verdict, Verdict::Refuse(ref m) if m.contains("skips its signature")));
        // the same policy module twice: Kernel installs both under the one id, the second
        // install reverts, and two mandates on the screen would not come true
        let twice = Bytes::from(vec![entries[0].clone(), entries[0].clone(), entries[1].clone()].abi_encode());
        assert!(matches!(open(&install(twice)).verdict, Verdict::Refuse(ref m) if m.contains("appears twice in one permission")));
        // a hook on an install
        let mut c = IKernel::installValidationsCall::abi_decode(&kernel::install_permission_calldata(perm, pdata.clone(), 1)).unwrap();
        c.configs[0].hook = PAYMASTER;
        assert!(matches!(open(&quiet(kernel::execute_calldata(me, U256::ZERO, &c.abi_encode()))).verdict, Verdict::Refuse(ref m) if m.contains("hook")));
        let mut c = IKernel::installValidationsCall::abi_decode(&kernel::install_permission_calldata(perm, pdata.clone(), 1)).unwrap();
        c.hookData[0] = Bytes::from(vec![1]);
        assert!(matches!(open(&quiet(kernel::execute_calldata(me, U256::ZERO, &c.abi_encode()))).verdict, Verdict::Refuse(ref m) if m.contains("hook data")));
        // a self-call with value, and a permission id with a dirty tail
        let r = open(&quiet(kernel::execute_batch_calldata(vec![(me, U256::from(1), kernel::grant_execute_calldata(perm))])));
        assert!(matches!(r.verdict, Verdict::Refuse(ref m) if m.contains("self-call with value")));
        let mut g = IKernel::grantAccessCall::abi_decode(&kernel::grant_execute_calldata(perm)).unwrap();
        g.vId.0[20] = 1;
        let r = open(&quiet(kernel::execute_calldata(me, U256::ZERO, &g.abi_encode())));
        assert!(matches!(r.verdict, Verdict::Refuse(ref m) if m.contains("trailing bytes")));
        // a hook on a root change
        let mut c = IKernel::changeRootValidatorCall::abi_decode(&kernel::change_root_calldata(VALIDATOR, None)).unwrap();
        c.hook = PAYMASTER;
        assert!(matches!(open(&quiet(kernel::execute_calldata(me, U256::ZERO, &c.abi_encode()))).verdict, Verdict::Refuse(ref m) if m.contains("hook")));
        // deinit data on an uninstall
        let mut c = IKernel::uninstallValidationCall::abi_decode(&kernel::uninstall_validator_call(VALIDATOR)).unwrap();
        c.deinitData = Bytes::from(vec![1]);
        assert!(matches!(open(&quiet(kernel::execute_calldata(me, U256::ZERO, &c.abi_encode()))).verdict, Verdict::Refuse(ref m) if m.contains("with data")));
        let mut c = IKernel::uninstallValidationCall::abi_decode(&kernel::uninstall_permission_calldata(perm)).unwrap();
        c.hookDeinitData = Bytes::from(vec![1]);
        assert!(matches!(open(&quiet(c.abi_encode().into())).verdict, Verdict::Refuse(ref m) if m.contains("hook data")));
        // trailing bytes after execute's calldata
        let mut cd = kernel::execute_calldata(COUNTER, U256::ZERO, &SELECTOR_INCREMENT).to_vec();
        cd.push(0);
        assert!(matches!(open(&quiet(cd.into())).verdict, Verdict::Refuse(ref m) if m.contains("canonical")));
        // ERC-20 padding bytes
        let mut transfer = SELECTOR_ERC20_TRANSFER.to_vec();
        transfer.extend_from_slice(&[0u8; 12]);
        transfer.extend_from_slice(PAYMASTER.as_slice());
        transfer.extend_from_slice(&U256::from(5).to_be_bytes::<32>());
        let r = open(&quiet(kernel::execute_calldata(SIGNER, U256::ZERO, &transfer)));
        assert_eq!(r.verdict, Verdict::Sign);
        assert!(r.text().contains("Call: ERC-20 transfer to 0x6000000000000000000000000000000000000006 — WhitelistPaymaster (verified in this build): 5"), "a known recipient stays plain: {}", r.text());
        let mut to_unknown = transfer.clone();
        to_unknown[16..36].copy_from_slice(address!("7000000000000000000000000000000000000007").as_slice());
        let r = open(&quiet(kernel::execute_calldata(SIGNER, U256::ZERO, &to_unknown)));
        assert!(r.needs_second_confirmation() && r.text().contains("! ERC-20 transfer: 5 (raw units, unverified decimals) to 0x7000000000000000000000000000000000000007, an address this build does not know"), "{}", r.text());
        let mut padded = transfer.clone();
        padded[4] = 1;
        assert!(matches!(open(&quiet(kernel::execute_calldata(SIGNER, U256::ZERO, &padded))).verdict, Verdict::Refuse(ref m) if m.contains("address word")));
        // approve is an effect; unlimited is named
        let mut approve = SELECTOR_ERC20_APPROVE.to_vec();
        approve.extend_from_slice(&transfer[4..36]);
        approve.extend_from_slice(&U256::MAX.to_be_bytes::<32>());
        let r = open(&quiet(kernel::execute_calldata(SIGNER, U256::ZERO, &approve)));
        assert_eq!(r.verdict, Verdict::Sign);
        assert!(r.needs_second_confirmation() && r.text().contains("may spend unlimited"), "{}", r.text());
        // value to an unknown address is an effect too
        let r = open(&quiet(kernel::execute_calldata(address!("7000000000000000000000000000000000000007"), U256::from(10u128.pow(18)), &[])));
        assert_eq!(r.verdict, Verdict::Sign, "{}", r.text());
        assert!(r.text().contains("! Send: 1 ETH to an address this build does not know"), "{}", r.text());
        // an unknown policy module: refused, bold in expert mode
        let foreign = kernel::permission_data(PAYMASTER, &params, SIGNER, &key(2));
        assert!(matches!(open(&install(foreign.clone())).verdict, Verdict::Refuse(ref m) if m.contains("not known to this build")));
        let (bytes, c) = request(&install(foreign));
        let mut expert = enrolled();
        expert[0].expert_mode = true;
        let r = open_request(&bytes, &c, NOW, &expert, &facts());
        assert!(matches!(r.verdict, Verdict::SignWithWarnings(_)) && r.text().contains("! Unknown policy module"), "{}", r.text());
    }

    /// The review of PR #31: on the phone the facts are empty and the enrollment
    /// does not know its validator until slice 3. When the review cannot tell,
    /// it emphasises.
    #[test]
    fn empty_facts_emphasise_what_cannot_be_classified() {
        let me = ACCOUNT;
        let bare = [EnrolledAccount::new(31337, ENTRY, ACCOUNT)];
        let quiet = |cd: Bytes| {
            let mut o = op(cd);
            o.gas_fees = kernel::pack_gas(1, 1);
            o
        };
        let open_bare = |o: &PackedUserOp| {
            let (bytes, c) = request(o);
            open_request(&bytes, &c, NOW, &bare, &Facts::default())
        };
        // the handover batch: the removal of the old validator and the root change are bold
        let r = open_bare(&quiet(kernel::execute_batch_calldata(vec![
            (me, U256::ZERO, kernel::change_root_calldata(RECOVERY, None)),
            (me, U256::ZERO, kernel::uninstall_validator_call(VALIDATOR)),
            (me, U256::ZERO, kernel::install_validator_call(kernel::validator_id(VALIDATOR), &key(9), 3)),
            (me, U256::ZERO, kernel::change_root_calldata(VALIDATOR, None)),
        ])));
        let t = r.text();
        assert_eq!(r.verdict, Verdict::Sign, "{t}");
        assert!(t.contains("! Remove validator: 0x2000000000000000000000000000000000000002 — this may be the validator holding this phone's key"), "{t}");
        assert!(t.contains("! Install a key on a validator this build cannot classify"), "{t}");
        // a validator the build cannot classify may ignore the key it is given: named by address only (#147)
        assert!(t.contains("! Hand control of this account to validator: 0x2000000000000000000000000000000000000002"), "{t}");
        assert!(!t.contains(&format!("Hand control of this account to key: {}", fingerprint(&key(9)))), "{t}");
        // add-recovery: the install is bold even without knowing the recovery validator
        let r = open_bare(&quiet(kernel::add_recovery_calldata(me, RECOVERY, kernel::recovery_install_data(&key(4), None), 2)));
        assert!(r.text().contains("! Install a key on a validator this build cannot classify") && r.text().contains("may take over this account"), "{}", r.text());
        // a permission install is unsignable without known modules (expert mode off)
        let params = kernel::PolicyParams { targets: vec![], selectors: vec![], max_value_per_op: 0, budget: 0, valid_until: NOW + 1, tokens: vec![], valid_after: 0, payees: vec![] };
        let pdata = kernel::permission_data(POLICY, &params, SIGNER, &key(2));
        let r = open_bare(&quiet(kernel::execute_calldata(me, U256::ZERO, &kernel::install_permission_calldata(FixedBytes::from([1, 2, 3, 4]), pdata, 1))));
        assert!(matches!(r.verdict, Verdict::Refuse(ref m) if m.contains("not known to this build")), "{:?}", r.verdict);
        // and a plain increment on an unknown counter is refused: the phone knows no contracts yet
        assert!(matches!(open_bare(&quiet(kernel::execute_calldata(COUNTER, U256::ZERO, &SELECTOR_INCREMENT))).verdict, Verdict::Refuse(_)));
    }

    /// §6.7: a token the build knows is scaled with the build's decimals and
    /// named; its x402 domain in a mandate must be the token's own.
    #[test]
    fn known_tokens_are_scaled_and_their_x402_domain_is_checked() {
        let me = ACCOUNT;
        let token = address!("8000000000000000000000000000000000000008");
        let domain = B256::repeat_byte(0xd0);
        let mut f = facts();
        f.names.insert(token, "USDC".into());
        f.tokens.insert(token, Token { symbol: "USDC".into(), decimals: 6, domain });
        let open_f = |cd: Bytes| {
            let mut o = op(cd);
            o.gas_fees = kernel::pack_gas(1, 1);
            let (bytes, c) = request(&o);
            open_request(&bytes, &c, NOW, &enrolled(), &f)
        };
        let erc20 = |on: Address, selector: [u8; 4], who: Address, amount: U256| {
            let mut d = selector.to_vec();
            d.extend_from_slice(&[0u8; 12]);
            d.extend_from_slice(who.as_slice());
            d.extend_from_slice(&amount.to_be_bytes::<32>());
            kernel::execute_calldata(on, U256::ZERO, &d)
        };
        let t = open_f(erc20(token, SELECTOR_ERC20_TRANSFER, PAYMASTER, U256::from(20_500_000))).text();
        assert!(t.contains("USDC (verified in this build)") && t.contains(": 20.5 USDC"), "{t}");
        let t = open_f(erc20(token, SELECTOR_ERC20_APPROVE, PAYMASTER, U256::MAX)).text();
        assert!(t.contains("may spend unlimited USDC of this token"), "{t}");
        // the same amount on a token the build does not know stays raw
        let t = open_f(erc20(SIGNER, SELECTOR_ERC20_TRANSFER, PAYMASTER, U256::from(20_500_000))).text();
        assert!(t.contains("20500000 (raw units, unverified decimals)"), "{t}");

        let mandate = |token_domain: B256| {
            let params = kernel::PolicyParams {
                targets: vec![COUNTER],
                selectors: vec![FixedBytes::from(SELECTOR_INCREMENT)],
                max_value_per_op: 0,
                budget: 0,
                valid_until: NOW + 10,
                tokens: vec![(token, 20_000_000, 100_000_000, token_domain)],
                valid_after: 0, payees: vec![(token, vec![PAYMASTER])],
            };
            let pdata = kernel::permission_data(POLICY, &params, SIGNER, &key(2));
            open_f(kernel::execute_calldata(me, U256::ZERO, &kernel::install_permission_calldata(FixedBytes::from([1, 2, 3, 4]), pdata, 1)))
        };
        let r = mandate(domain);
        assert_eq!(r.verdict, Verdict::Sign, "{}", r.text());
        assert!(
            r.text().contains("max 20 USDC per operation, budget 100 USDC, x402 payments allowed (the token's own signing domain)"),
            "{}",
            r.text()
        );
        let r = mandate(B256::ZERO);
        assert!(r.text().contains("budget 100 USDC\n"), "no x402 without a domain: {}", r.text());
        // a mandate whose x402 domain is another contract's would guard the wrong thing
        assert!(matches!(mandate(B256::repeat_byte(1)).verdict, Verdict::Refuse(ref m) if m.contains("not USDC's own")));
    }

    /// §4.3, §6.7: a laptop pin is a label, marked as such; it changes no verdict
    /// and no emphasis, and it never replaces a name the build has.
    #[test]
    fn laptop_pins_are_labels_only() {
        let vault = address!("7000000000000000000000000000000000000007");
        let fake_counter = address!("9000000000000000000000000000000000000009");
        let mut pinned = enrolled();
        pinned[0].pins.insert(vault, "my vault".into());
        pinned[0].pins.insert(fake_counter, "demo counter".into());
        pinned[0].pins.insert(COUNTER, "not the counter".into());
        let open_p = |cd: Bytes| {
            let mut o = op(cd);
            o.gas_fees = kernel::pack_gas(1, 1);
            let (bytes, c) = request(&o);
            open_request(&bytes, &c, NOW, &pinned, &facts())
        };
        let r = open_p(kernel::execute_calldata(vault, U256::from(10u128.pow(18)), &[]));
        let t = r.text();
        assert!(t.contains("To: 0x7000000000000000000000000000000000000007 \"my vault\" (pinned by the laptop at enrollment — unverified)"), "{t}");
        assert!(t.contains("! Send: 1 ETH to an address this build does not know") && r.needs_second_confirmation(), "a pin does not make a payment plain: {t}");
        // a pin named like a known contract does not make its calls known
        assert!(matches!(open_p(kernel::execute_calldata(fake_counter, U256::ZERO, &SELECTOR_INCREMENT)).verdict, Verdict::Refuse(ref m) if m.contains("cannot decode")));
        // and the build's name wins over a pin
        let t = open_p(kernel::execute_calldata(COUNTER, U256::ZERO, &SELECTOR_INCREMENT)).text();
        assert!(t.contains("demo counter (verified in this build)") && !t.contains("not the counter"), "{t}");
    }

    /// On Sepolia the build knows the trading policy, CoW's venue by its
    /// decoder's address and code, and the two tokens: a trading mandate there
    /// is shown in full and can be signed, with its allowance; the same
    /// mandate on the first policy instance, on Base Sepolia with Sepolia's
    /// decoder code, or with another decoder code is refused.
    #[test]
    fn a_trading_mandate_on_sepolia_is_read_from_the_build_facts() {
        let f = crate::facts::for_chain(11155111);
        let policy = f.trading_policy_modules[0];
        let signer = f.signer_modules[0];
        // CoW Swap's venue among those the build knows there
        let decoder = address!("1b002dBb3E58f00de2de635B4A79D0B339F8495a");
        let venue = f.venues[&decoder].clone();
        let usdc = address!("1c7D4B196Cb0C7B01d743Fbc6116a902379C7238");
        let weth = address!("fFf9976782d46CC05630D1f6eBAb18b2324d6B14");
        // never under 0.0002 WETH for a USDC, orders of 30 minutes at most
        let config = kernel::cow_config(B256::ZERO, 1800, &[(usdc, weth, U256::from(200_000_000_000_000u64), U256::from(1_000_000))]);
        let params = |policy: Address| kernel::PolicyParams {
            targets: vec![policy],
            selectors: vec![FixedBytes::from([0x27, 0xdd, 0xae, 0x76])],
            max_value_per_op: 0,
            budget: 10u128.pow(16),
            valid_until: NOW + 30 * 86_400,
            tokens: vec![(usdc, 20_000_000, 50_000_000, B256::ZERO)],
            valid_after: 0,
            payees: vec![],
        };
        let show = |chain: u64, policy: Address, code_hash: B256| {
            let trading = kernel::Trading { period: 86_400, venues: vec![(decoder, code_hash, alloy_primitives::keccak256(&config))], ids: vec![] };
            let perm = FixedBytes::from([0x74, 0x72, 0x64, 0x31]);
            let pdata = kernel::permission_data_with_trading(policy, &params(policy), &trading, signer, &key(2));
            let mut approve = SELECTOR_ERC20_APPROVE.to_vec();
            approve.extend_from_slice(&[0u8; 12]);
            approve.extend_from_slice(venue.spender.as_slice());
            approve.extend_from_slice(&U256::from(50_000_000u64).to_be_bytes::<32>());
            let mut o = op(kernel::execute_batch_calldata(vec![
                (ACCOUNT, U256::ZERO, kernel::install_permission_calldata(perm, pdata, 1)),
                (ACCOUNT, U256::ZERO, kernel::grant_execute_calldata(perm)),
                (usdc, U256::ZERO, approve.into()),
            ]));
            o.gas_fees = kernel::pack_gas(1, 1);
            let bytes = SignRequest::new(&o, ENTRY, chain, NOW + 120, None, BTreeMap::new(), None)
                .with_venue_configs(vec![config.clone()])
                .to_bytes();
            open_request_with_build_facts(&bytes, &commitment(&bytes), NOW, &[EnrolledAccount::new(chain, ENTRY, ACCOUNT)])
        };

        let r = show(11155111, policy, venue.code_hash);
        let t = r.text();
        assert_eq!(r.verdict, Verdict::Sign, "{t}");
        for needed in [
            "Trading on: CoW Swap (decoder 0x1b002dBb3E58f00de2de635B4A79D0B339F8495a verified in this build)",
            "never for less than 0.0002 WETH per 1 USDC",
            "Orders live: at most 30 minutes",
            "Tokens are taken by: 0xC92E8bdf79f0507f65a392b0ab4667716BFE0110 — CoW Swap vault relayer (verified in this build)",
            "Budgets renew: every day, from 00:00 UTC",
            "may take 50 USDC for orders at CoW Swap: at most one budget",
        ] {
            assert!(t.contains(needed), "{needed}\n{t}");
        }

        let refused = |r: Review, why: &str| assert!(matches!(&r.verdict, Verdict::Refuse(m) if m.contains(why)), "{why}: {:?}", r.verdict);
        // another code than the build knows for the decoder
        refused(show(11155111, policy, B256::repeat_byte(7)), "pins other code");
        // the first instance on Sepolia, which let a registration outlive its period
        let first = address!("5Cfa68d42e4245c9Ba71e6103D4E2D99F3E40b42");
        assert!(matches!(show(11155111, first, venue.code_hash).verdict, Verdict::Refuse(_)));
        // Base Sepolia: the decoder has the same address there, and other code,
        // since it keeps the settlement's domain separator, which names the chain
        let base = crate::facts::for_chain(84532);
        refused(show(84532, base.trading_policy_modules[0], venue.code_hash), "pins other code");
    }

    /// The venues on Base Sepolia under the current policy: a mandate with a swap venue at Uniswap's router,
    /// with 1inch's limit orders, or with rules for Aave's pool or for CCTP's
    /// messenger is shown from the build's facts and can be signed; with
    /// another code for the decoder it is refused, and so it is on the policy
    /// instance this one replaced, which the build no longer reads.
    #[test]
    fn the_venues_deployed_with_the_current_policy_are_read_from_the_build_facts() {
        let f = crate::facts::for_chain(84532);
        let policy = f.trading_policy_modules[0];
        assert_eq!(policy, address!("a644A43C5D1AdF2fa719A3eF4892751fFA8918f8"));
        let signer = f.signer_modules[0];
        let usdc = address!("036CbD53842c5426634e7929541eC2318f3dCF7e");
        let weth = address!("4200000000000000000000000000000000000006");
        let price = [(usdc, weth, U256::from(200_000_000_000_000u64), U256::from(1_000_000))];
        // Aave's supply for one asset and the account only, and its withdrawal to the account
        let pool_rules = kernel::call_rules_config(&[
            (
                FixedBytes::from([0x61, 0x7b, 0xa0, 0x37]),
                vec![
                    kernel::WordRule::IsValue(U256::from_be_slice(usdc.as_slice())),
                    kernel::WordRule::Charged(usdc),
                    kernel::WordRule::IsAccount,
                    kernel::WordRule::IsValue(U256::ZERO),
                ],
            ),
            (
                FixedBytes::from([0x69, 0x32, 0x8d, 0xec]),
                vec![kernel::WordRule::IsValue(U256::from_be_slice(usdc.as_slice())), kernel::WordRule::Any, kernel::WordRule::IsAccount],
            ),
        ]);
        // CCTP's `depositForBurn`: to the account's own address on the domain 0, no fee, standard finality
        let bridge_rules = kernel::call_rules_config(&[(
            FixedBytes::from([0x8e, 0x02, 0x50, 0xee]),
            vec![
                kernel::WordRule::Charged(usdc),
                kernel::WordRule::IsValue(U256::ZERO),
                kernel::WordRule::IsAccount,
                kernel::WordRule::IsValue(U256::from_be_slice(usdc.as_slice())),
                kernel::WordRule::IsValue(U256::ZERO),
                kernel::WordRule::AtMost(U256::ZERO),
                kernel::WordRule::IsValue(U256::from(2000)),
            ],
        )]);
        let show = |policy: Address, decoder: Address, code_hash: B256, config: &Bytes| {
            let venue = &f.venues[&decoder];
            let params = kernel::PolicyParams {
                targets: vec![policy],
                selectors: vec![FixedBytes::from([0x27, 0xdd, 0xae, 0x76])],
                max_value_per_op: 0,
                budget: 10u128.pow(16),
                valid_until: NOW + 30 * 86_400,
                tokens: vec![(usdc, 20_000_000, 50_000_000, B256::ZERO)],
                valid_after: 0,
                payees: vec![],
            };
            let trading = kernel::Trading { period: 86_400, venues: vec![(decoder, code_hash, alloy_primitives::keccak256(config))], ids: vec![] };
            let perm = FixedBytes::from([0x74, 0x72, 0x64, 0x31]);
            let pdata = kernel::permission_data_with_trading(policy, &params, &trading, signer, &key(2));
            let mut approve = SELECTOR_ERC20_APPROVE.to_vec();
            approve.extend_from_slice(&[0u8; 12]);
            approve.extend_from_slice(venue.spender.as_slice());
            approve.extend_from_slice(&U256::from(50_000_000u64).to_be_bytes::<32>());
            let mut o = op(kernel::execute_batch_calldata(vec![
                (ACCOUNT, U256::ZERO, kernel::install_permission_calldata(perm, pdata, 1)),
                (ACCOUNT, U256::ZERO, kernel::grant_execute_calldata(perm)),
                (usdc, U256::ZERO, approve.into()),
            ]));
            o.gas_fees = kernel::pack_gas(1, 1);
            let bytes = SignRequest::new(&o, ENTRY, 84532, NOW + 120, None, BTreeMap::new(), None)
                .with_venue_configs(vec![config.clone()])
                .to_bytes();
            open_request_with_build_facts(&bytes, &commitment(&bytes), NOW, &[EnrolledAccount::new(84532, ENTRY, ACCOUNT)])
        };
        let cases: [(Address, Bytes, &str, &[&str]); 5] = [
            (
                // one item of a collection for at most 20 USDC
                address!("D15ebf123367FCa1fdb97034d2f18E3DA5108DD7"),
                kernel::seaport_config(1800, &[(usdc, Address::with_last_byte(0x21), U256::from(1u8), U256::from(20_000_000u64))]),
                "Seaport",
                &[
                    "at most 20 USDC for it",
                    "Bids live: at most 30 minutes",
                    "0x1E0049783F008A0085193E00003D00cd54003c71 — Seaport conduit (verified in this build)",
                    "taking the allowance back does",
                ],
            ),
            (
                address!("6fcc3076ae3A61fD5861a286f922B2b44407eE98"),
                kernel::swap_config(&price),
                "Uniswap",
                &["A swap is: made by the account itself, at once", "0x94cC0AaC535CCDB3C01d6787D6413C739ae12bc4 — Uniswap router (verified in this build)"],
            ),
            (
                address!("9bDa51b71b09422521973d2cddaa1502871E4cFf"),
                kernel::one_inch_config(1800, &price),
                "1inch",
                &["Orders live: at most 30 minutes", "0x111111125421cA6dc452d289314280a0f8842A65 — 1inch router (verified in this build)"],
            ),
            (
                address!("14b82e2cBF35926B6221d008e5A89DB1BD5D4887"),
                pool_rules,
                "Aave V3 pool",
                &["0x8bAB6d1b75f19e9eD9fCe8b9BD338844fF79aE27 — Aave V3 pool (verified in this build)", "0x617ba037", "0x69328dec"],
            ),
            (
                address!("C5135aC6A911B692173F2626dD57ff1D80d16F62"),
                bridge_rules,
                "CCTP messenger",
                &["0x8FE6B999Dc680CcFDD5Bf7EB0974218be2542DAA — CCTP messenger (verified in this build)", "0x8e0250ee"],
            ),
        ];
        // the instance the current policy replaced: a name, and no module the build reads
        let replaced = address!("21DD7663E60edbf40d8EE6C7c0f77F821F8174f3");
        for (decoder, config, name, needed) in cases {
            let code = f.venues[&decoder].code_hash;
            let r = show(policy, decoder, code, &config);
            let t = r.text();
            assert!(matches!(r.verdict, Verdict::Sign | Verdict::SignWithWarnings(_)), "{name}: {:?}\n{t}", r.verdict);
            // a venue of rules is "Calls at", one of bids "Bids at", the others "Trading on"
            let said = match f.venues[&decoder].kind {
                VenueKind::CallRules => "Calls at",
                VenueKind::SeaportBid => "Bids at",
                _ => "Trading on",
            };
            assert!(t.contains(&format!("{said}: {name} (decoder {} verified in this build)", decoder.to_checksum(None))), "{name}\n{t}");
            for line in needed {
                assert!(t.contains(line), "{name}: {line}\n{t}");
            }
            let other = show(policy, decoder, B256::repeat_byte(7), &config);
            assert!(matches!(&other.verdict, Verdict::Refuse(m) if m.contains("pins other code")), "{name}: {:?}", other.verdict);
            assert!(matches!(show(replaced, decoder, code, &config).verdict, Verdict::Refuse(_)), "{name}: on the replaced policy");
        }
    }

    /// The USYC mandate of the Arc account (`permission add`, beside its
    /// payments mandate): calls at USYC's Teller by rules, read from the
    /// build's facts for Arc testnet, where its decoder was deployed on
    /// 2026-12-19. The deposit charged in USDC and held to the account, the
    /// redemption held to the account on both sides; USDC with a total, which
    /// the agent can pay to nobody (no transfer or approval of it on the
    /// allow-list, no x402), the token as the native token's face, and the
    /// owner's allowance of one budget to the Teller. Shown and signable;
    /// with another code for the decoder, refused.
    #[test]
    fn the_usyc_mandate_on_arc_is_read_from_the_build_facts() {
        let f = crate::facts::for_chain(5042002);
        let policy = f.trading_policy_modules[0];
        assert_eq!(policy, address!("a644A43C5D1AdF2fa719A3eF4892751fFA8918f8"));
        let signer = f.signer_modules[0];
        let usdc = address!("3600000000000000000000000000000000000000");
        let teller = address!("9fdF14c5B14173D74C08Af27AebFf39240dC105A");
        let decoder = address!("98E846cf22F0Cbe3485C633e44f0A04d67CC1438");
        // deposit(assets, receiver) and redeem(shares, receiver, account)
        let rules = kernel::call_rules_config(&[
            (FixedBytes::from([0x6e, 0x55, 0x3f, 0x65]), vec![kernel::WordRule::Charged(usdc), kernel::WordRule::IsAccount]),
            (
                FixedBytes::from([0xba, 0x08, 0x76, 0x52]),
                vec![kernel::WordRule::Any, kernel::WordRule::IsAccount, kernel::WordRule::IsAccount],
            ),
        ]);
        let show = |code_hash: B256| {
            let usdc_wei = 10u128.pow(18);
            let params = kernel::PolicyParams {
                targets: vec![policy],
                selectors: vec![FixedBytes::from([0x27, 0xdd, 0xae, 0x76])],
                max_value_per_op: usdc_wei,
                budget: 3 * usdc_wei,
                valid_until: NOW + 30 * 86_400,
                tokens: vec![(usdc, 1_000_000, 2_000_000, B256::ZERO)],
                valid_after: 0,
                payees: vec![],
            };
            let trading = kernel::Trading { period: 86_400, venues: vec![(decoder, code_hash, alloy_primitives::keccak256(&rules))], ids: vec![] };
            let totals = kernel::Totals { native: 10 * usdc_wei, tokens: vec![(usdc, 5_000_000)], ids: vec![] };
            let perm = FixedBytes::from([0x75, 0x73, 0x79, 0x63]);
            let pdata = kernel::permission_data_totaled(policy, &params, &trading, &[], Some((usdc, 6)), None, &totals, signer, &key(2));
            let mut approve = SELECTOR_ERC20_APPROVE.to_vec();
            approve.extend_from_slice(&[0u8; 12]);
            approve.extend_from_slice(teller.as_slice());
            approve.extend_from_slice(&U256::from(2_000_000u64).to_be_bytes::<32>());
            let mut o = op(kernel::execute_batch_calldata(vec![
                (ACCOUNT, U256::ZERO, kernel::install_permission_calldata(perm, pdata, 1)),
                (ACCOUNT, U256::ZERO, kernel::grant_execute_calldata(perm)),
                (usdc, U256::ZERO, approve.into()),
            ]));
            o.gas_fees = kernel::pack_gas(1, 1);
            let bytes = SignRequest::new(&o, ENTRY, 5042002, NOW + 120, None, BTreeMap::new(), None)
                .with_venue_configs(vec![rules.clone()])
                .to_bytes();
            open_request_with_build_facts(&bytes, &commitment(&bytes), NOW, &[EnrolledAccount::new(5042002, ENTRY, ACCOUNT)])
        };
        // the code read from the chain on 2026-12-19, as the deployments page records it
        let r = show(alloy_primitives::b256!("d493f0f8975180cd1db63eb7b55ae0369b2fb1976946b4b7914b0dfe4d3cad90"));
        let t = r.text();
        assert!(matches!(r.verdict, Verdict::Sign | Verdict::SignWithWarnings(_)), "{:?}\n{t}", r.verdict);
        for line in [
            "Calls at: USYC Teller (decoder 0x98E846cf22F0Cbe3485C633e44f0A04d67CC1438 verified in this build)",
            "0x9fdF14c5B14173D74C08Af27AebFf39240dC105A — USYC Teller (verified in this build)",
            "0x6e553f65",
            "0xba087652",
            "Allowance to the venue: 0x9fdF14c5B14173D74C08Af27AebFf39240dC105A — USYC Teller (verified in this build) may take 2 USDC for calls at USYC Teller",
            "! One budget: USDC is this chain's gas token",
            "Token total: 0x3600000000000000000000000000000000000000 — USDC (verified in this build): 5 USDC",
            "the agent cannot transfer or approve it",
        ] {
            assert!(t.contains(line), "{line}\n{t}");
        }
        // each function's rules, read under its own "May call" row: the receiver of a deposit,
        // and the receiver and the account of a redemption, are this account (#516's review)
        let under = |selector: &str| -> String {
            let at = t.find(&format!("May call: {selector}")).unwrap_or_else(|| panic!("May call: {selector}\n{t}"));
            let rest = &t[at..];
            let end = rest.get(1..).and_then(|r| r.find("May call: ")).map_or(rest.len(), |e| e.saturating_add(1));
            rest[..end].to_string()
        };
        let deposit = under("0x6e553f65");
        assert!(deposit.contains("Argument 2: this account"), "{deposit}");
        let redeem = under("0xba087652");
        assert!(redeem.contains("Argument 2: this account") && redeem.contains("Argument 3: this account"), "{redeem}");
        let other = show(B256::repeat_byte(7));
        assert!(matches!(&other.verdict, Verdict::Refuse(m) if m.contains("pins other code")), "{:?}", other.verdict);
    }

    /// What `AgentPolicy.onInstall` refuses, the review refuses first: a
    /// mandate the owner is shown is one that installs. One case for each
    /// rule; the differential test of the CLI's local-chain tests holds the
    /// two sides together over mandates from a seed.
    #[test]
    fn a_mandate_the_policy_would_not_install_is_not_shown() {
        let place = MandatePlace { account: ACCOUNT, entry_point: ENTRY, policy: POLICY, payees_enforced: true, trading_enforced: false, ids_enforced: false, shapes_enforced: false, face_enforced: false, carry_enforced: false };
        let token = address!("a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1");
        let transfer = FixedBytes::from([0xa9, 0x05, 0x9c, 0xbb]);
        type Init = (Vec<Address>, Vec<FixedBytes<4>>, U256, U256, U256, Vec<(Address, U256, U256, B256)>, U256);
        let good = || -> Init { (vec![COUNTER], vec![FixedBytes::from(SELECTOR_INCREMENT)], U256::from(1), U256::from(2), U256::from(NOW + 3600), vec![], U256::ZERO) };
        let read = |m: Init| mandate_terms(&m.abi_encode_params(), &place, &|a| a.to_string());
        let t = read(good()).unwrap();
        assert_eq!((t.allow.len(), t.max_value, t.budget, t.valid_until, t.valid_after), (1, U256::from(1), U256::from(2), NOW + 3600, 0));
        let over = U256::from(u128::MAX) + U256::from(1);
        let x402 = |name: &str| FixedBytes::<4>::from_slice(&alloy_primitives::keccak256(name)[..4]);
        let cases: Vec<(&str, Box<dyn Fn(&mut Init)>, &str)> = vec![
            ("no call", Box::new(|m| (m.0.clear(), m.1.clear()).0), "allows no call"),
            ("validUntil zero", Box::new(|m| m.4 = U256::ZERO), "never valid"),
            ("validAfter at validUntil", Box::new(|m| m.6 = m.4), "never valid"),
            ("validUntil past 48 bits", Box::new(|m| m.4 = U256::from(1u64 << 48)), "does not fit a timestamp"),
            ("a value cap past 128 bits", Box::new(move |m| m.2 = over), "128 bits"),
            ("a budget past 128 bits", Box::new(move |m| m.3 = over), "128 bits"),
            ("a token cap past 128 bits", Box::new(move |m| m.5.push((token, over, U256::from(1), B256::ZERO))), "128 bits"),
            ("a token budget past 128 bits", Box::new(move |m| m.5.push((token, U256::from(1), over, B256::ZERO))), "128 bits"),
            ("a token at the zero address", Box::new(|m| m.5.push((Address::ZERO, U256::from(1), U256::from(1), B256::ZERO))), "zero address"),
            ("a token twice", Box::new(move |m| m.5.extend([(token, U256::from(1), U256::from(1), B256::ZERO); 2])), "two for one token"),
            ("the account as a target", Box::new(|m| (m.0.push(ACCOUNT), m.1.push(FixedBytes::ZERO)).0), "the account itself"),
            ("the EntryPoint as a target", Box::new(|m| (m.0.push(ENTRY), m.1.push(FixedBytes::ZERO)).0), "EntryPoint"),
            ("the policy outside x402", Box::new(move |m| (m.0.push(POLICY), m.1.push(x402("pause()"))).0), "outside its x402 and order entries"),
            (
                "an ERC-777 operator grant",
                Box::new(|m| (m.0.push(Address::with_last_byte(0x78)), m.1.push(FixedBytes::from([0x95, 0x9b, 0x8c, 0x3f]))).0),
                "authorizeOperator (ERC-777)",
            ),
            (
                "a metered function without a limit",
                Box::new(move |m| (m.0.push(Address::with_last_byte(0x77)), m.1.push(transfer)).0),
                "sets no limit for it",
            ),
        ];
        for (what, change, why) in cases {
            let mut m = good();
            change(&mut m);
            let refused = read(m).expect_err(what);
            assert!(refused.contains(why), "{what}: {refused}");
        }
        // of the policy's four entries, the two x402 ones are open to any mandate (the venues' two below)
        for name in ["x402Authorize(address,address,address,uint256,uint256,uint256,bytes32)", "x402Reclaim(bytes32,address,address,uint256,uint256,uint256,bytes32)"] {
            let mut m = good();
            m.0.push(POLICY);
            m.1.push(x402(name));
            assert!(read(m).is_ok(), "{name}");
        }
        // `orderRegister` and `venueReclaim` are entries of a policy that holds venues, and of no other
        let trading = MandatePlace { trading_enforced: true, ..place };
        for name in ["orderRegister(address,bytes,bytes)", "venueReclaim(bytes32,address,bytes)"] {
            let mut m = good();
            m.0.push(POLICY);
            m.1.push(x402(name));
            assert!(read(m.clone()).unwrap_err().contains("outside its x402 and order entries"), "{name}");
            assert!(mandate_terms(&m.abi_encode_params(), &trading, &|a| a.to_string()).is_ok(), "{name}");
        }
        // the largest values the policy holds are read
        let mut m = good();
        (m.2, m.3, m.4) = (U256::from(u128::MAX), U256::from(u128::MAX), U256::from((1u64 << 48) - 1));
        assert!(read(m).is_ok());
    }

    /// A refusal's reason is on the screen too: a request whose field name
    /// carries a line break and a right-to-left override is refused, and the
    /// reason shows neither.
    #[test]
    fn a_refusal_does_not_carry_the_laptops_control_characters() {
        let bytes = "{\"userOp\":{\"zz\\n\u{202e}SIGNED OK\":1}}".as_bytes();
        let r = open_request_with_build_facts(bytes, &commitment(bytes), NOW, &[]);
        let Verdict::Refuse(why) = &r.verdict else { panic!("{:?}", r.verdict) };
        assert!(why.chars().all(|c| (' '..='~').contains(&c)), "{why:?}");
        assert!(why.contains("SIGNED OK") && why.contains('?'), "{why:?}");
    }

    /// The phone's path: the facts embedded for the request's chain. On Base
    /// Sepolia the project's own contracts are known, a variant's paymaster is not.
    #[test]
    fn build_facts_drive_the_review() {
        let me = ACCOUNT;
        let f = crate::facts::for_chain(84532);
        let (policy, signer) = (f.policy_modules[0], f.signer_modules[0]);
        let usdc = *f.tokens.keys().next().unwrap();
        let open_84532 = |o: &PackedUserOp| {
            let bytes = SignRequest::new(o, ENTRY, 84532, NOW + 120, None, BTreeMap::new(), None).to_bytes();
            open_request_with_build_facts(&bytes, &commitment(&bytes), NOW, &[EnrolledAccount::new(84532, ENTRY, ACCOUNT)])
        };
        let params = kernel::PolicyParams {
            targets: vec![f.demo_counter.unwrap()],
            selectors: vec![FixedBytes::from(SELECTOR_INCREMENT)],
            max_value_per_op: 0,
            budget: 0,
            valid_until: NOW + 10,
            tokens: vec![(usdc, 20_000_000, 100_000_000, f.tokens[&usdc].domain)],
            valid_after: 0, payees: vec![(usdc, vec![Address::repeat_byte(0x77)])],
        };
        let pdata = kernel::permission_data(policy, &params, signer, &key(2));
        let mut o = op(kernel::execute_calldata(me, U256::ZERO, &kernel::install_permission_calldata(FixedBytes::from([1, 2, 3, 4]), pdata, 1)));
        o.gas_fees = kernel::pack_gas(1, 1);
        let r = open_84532(&o);
        let t = r.text();
        assert_eq!(r.verdict, Verdict::Sign, "{t}");
        assert!(t.contains("AgentPolicy (verified in this build)") && t.contains("P256Signer (verified in this build)"), "{t}");
        assert!(t.contains("demo counter (verified in this build) · increment") && t.contains("max 20 USDC per operation"), "{t}");
        // sponsored by the canonical paymaster: accepted; by a variant's paymaster: refused
        let sponsored_by = |pm: Address| {
            let mut s = o.clone();
            let mut pd = pm.to_vec();
            pd.extend_from_slice(&[0u8; 32]);
            s.paymaster_and_data = pd.into();
            open_84532(&s)
        };
        assert!(sponsored_by(f.sponsoring_paymasters[0]).text().contains("sponsored by") );
        let enclave_paymaster = address!("05a97329397200dF8795A882da0b5b1aD894EB97");
        assert!(matches!(sponsored_by(enclave_paymaster).verdict, Verdict::Refuse(ref m) if m.contains("paymaster")));
        // the EntryPoint is a build fact: an enrollment made for another one signs nothing
        let other_entry = address!("0000000000000000000000000000000000000Ee1");
        let bytes = SignRequest::new(&o, other_entry, 84532, NOW + 120, None, BTreeMap::new(), None).to_bytes();
        let r = open_request_with_build_facts(&bytes, &commitment(&bytes), NOW, &[EnrolledAccount::new(84532, other_entry, ACCOUNT)]);
        assert!(matches!(r.verdict, Verdict::Refuse(ref m) if m.contains("EntryPoint")), "{:?}", r.verdict);
        // a chain the build does not know: the same request names nothing and is refused
        let bytes = SignRequest::new(&o, ENTRY, 1, NOW + 120, None, BTreeMap::new(), None).to_bytes();
        let r = open_request_with_build_facts(&bytes, &commitment(&bytes), NOW, &[EnrolledAccount::new(1, ENTRY, ACCOUNT)]);
        assert!(matches!(r.verdict, Verdict::Refuse(ref m) if m.contains("not known to this build")), "{:?}", r.verdict);
    }

    #[test]
    fn amounts_are_formatted_without_trailing_zeros() {
        assert_eq!(format_units(U256::ZERO, 6), "0");
        assert_eq!(format_units(U256::from(1), 18), "0.000000000000000001");
        assert_eq!(format_units(U256::from(1_500_000), 6), "1.5");
        assert_eq!(format_units(U256::from(20_000_000), 6), "20");
        assert_eq!(format_units(U256::from(5), 0), "5");
        assert_eq!(format_ether(U256::from(10u128.pow(18))), "1");
    }

    /// The review of PR #32: `grantAccess` is what lets a non-root key call a
    /// top-level selector, so a grant is an effect unless something bounds it,
    /// and a key on any validator is an owner-grade key.
    #[test]
    fn grants_and_validator_installs_are_effects() {
        let me = ACCOUNT;
        let perm = FixedBytes::from([0x74, 0x65, 0x73, 0x31]);
        let v1 = address!("a000000000000000000000000000000000000001");
        let mut f = facts();
        f.names.insert(v1, "P256Validator v1 (superseded)".into());
        let open_as = |calls: Vec<Bytes>, accounts: &[EnrolledAccount]| {
            let mut o = op(kernel::execute_batch_calldata(calls.into_iter().map(|c| (me, U256::ZERO, c)).collect()));
            o.gas_fees = kernel::pack_gas(1, 1);
            let (bytes, c) = request(&o);
            open_request(&bytes, &c, NOW, accounts, &f)
        };
        let open_calls = |calls: Vec<Bytes>| open_as(calls, &enrolled());
        let grant = |vid: ValidationIdBytes, selector: [u8; 4], allow: bool| -> Bytes {
            IKernel::grantAccessCall { vId: vid, selector: FixedBytes::from(selector), allow }.abi_encode().into()
        };
        let (execute, change_root) = (IKernel::executeCall::SELECTOR, IKernel::changeRootValidatorCall::SELECTOR);
        let (install, grant_sel) = (IKernel::installValidationsCall::SELECTOR, IKernel::grantAccessCall::SELECTOR);
        let validator = kernel::validator_id(v1);
        let permission = kernel::permission_vid(perm);

        // a second owner in two plain-looking steps: a key on a superseded validator, then execute for it
        let r = open_calls(vec![kernel::install_validator_call(validator, &key(6), 3), grant(validator, execute, true)]);
        let t = r.text();
        assert_eq!(r.verdict, Verdict::Sign, "{t}");
        assert!(r.needs_second_confirmation());
        assert!(t.contains("! Install a key on a validator:") && t.contains("P256Validator v1 (superseded)"), "{t}");
        assert!(t.contains("to call: execute (0xe9ae5c53) — this key will be able to do anything with this account"), "{t}");
        // the grant alone
        let r = open_calls(vec![grant(validator, execute, true)]);
        assert!(r.verdict == Verdict::Sign && r.needs_second_confirmation(), "{}", r.text());
        // the recovery grant stays as it was
        assert!(open_calls(vec![grant(validator, change_root, true)]).text().contains("changeRootValidator (0x") );
        assert!(open_calls(vec![grant(validator, change_root, true)]).needs_second_confirmation());
        // a permission's execute is bounded by its policy: plain
        let r = open_calls(vec![grant(permission, execute, true)]);
        assert!(r.verdict == Verdict::Sign && !r.needs_second_confirmation(), "{}", r.text());
        // every other grant is refused: admin selectors to a permission or a validator, a selector nobody can name
        for (vid, selector) in [(permission, install), (permission, grant_sel), (permission, change_root), (permission, [0xde, 0xad, 0xbe, 0xef]), (validator, install), (validator, grant_sel)] {
            let r = open_calls(vec![grant(vid, selector, true)]);
            assert!(matches!(r.verdict, Verdict::Refuse(ref m) if m.contains("no other grant")), "{:?}: {:?}", selector, r.verdict);
        }
        // taking access away is never a takeover
        for (vid, selector) in [(permission, execute), (validator, execute), (validator, change_root), (permission, install)] {
            let r = open_calls(vec![grant(vid, selector, false)]);
            assert!(r.verdict == Verdict::Sign && !r.needs_second_confirmation() && r.text().contains("Forbid"), "{}", r.text());
        }
        // expert mode turns the refusal into a bold row with a warning
        let mut expert = enrolled();
        expert[0].expert_mode = true;
        let r = open_as(vec![grant(permission, install, true)], &expert);
        assert!(matches!(r.verdict, Verdict::SignWithWarnings(_)) && r.needs_second_confirmation(), "{:?}", r.verdict);
        assert!(r.text().contains("nothing bounds what this grant"), "{}", r.text());
        // a signer module is readable as a signer only: in the policy's slot it is unknown
        let params = kernel::PolicyParams { targets: vec![], selectors: vec![], max_value_per_op: 0, budget: 0, valid_until: NOW + 1, tokens: vec![], valid_after: 0, payees: vec![] };
        let swapped = kernel::permission_data(SIGNER, &params, SIGNER, &key(2));
        let r = open_calls(vec![kernel::install_permission_calldata(perm, swapped, 1)]);
        assert!(matches!(r.verdict, Verdict::Refuse(ref m) if m.contains("policy module") && m.contains("not known to this build")), "{:?}", r.verdict);
    }

    #[test]
    fn utc_formatting() {
        assert_eq!(utc(0), "1970-01-01 00:00:00");
        assert_eq!(utc(1_800_000_000), "2027-01-15 08:00:00");
    }
}
