//! x402's payment channels (its `batch-settlement` scheme) under the mandate
//! (docs/X402_CHANNELS.md).
//!
//! The account pays an amount into an escrow once, for one seller, and pays
//! each request after that with a voucher: a signature that says how much of
//! it the seller may have claimed so far. Two things are signed here:
//!
//! - **a deposit**, an EIP-3009 authorization registered with the policy as
//!   an order (`orderRegister` at the venue's `X402ChannelDecoder`): it is
//!   charged to the token's budget whole, before anything is sent;
//! - **a voucher**, which charges nothing. The account answers for it through
//!   `VoucherValidator`, up to the sum of the deposits the signature lists.
//!
//! What was signed and what the seller charged is kept in a file beside the
//! config. Losing it loses no money: the escrow's events name each channel's
//! terms (`--from-block`), and what no seller claimed can be withdrawn.
//!
//! A server's word moves nothing here by itself: its count of what was used
//! is taken only up to what this command signed before, and it never decides
//! how much is paid in (`--deposit`).

use std::path::{Path, PathBuf};

use alloy::eips::BlockId;
use alloy::primitives::aliases::{U40, U48};
use alloy::primitives::{keccak256, Address, Bytes, B256, U256};
use alloy::providers::Provider;
use alloy::rpc::types::Filter;
use alloy::sol_types::{SolCall, SolEvent, SolValue};
use alloy::transports::http::reqwest;
use anyhow::{bail, Context, Result};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use rand_core::{OsRng, RngCore};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::abi::{IEip3009Token, IEntryPoint, IErc20Allowance, IKernel, IVenueDecoder, IVoucherValidator, IX402ChannelDecoder, IX402Escrow};
use crate::agent::{open_signer, Role, VenueEntry, VenueKind};
use crate::chain::{ask_again, Session, VenueOnChain, ASK_AGAIN, ASK_EVERY};
use crate::kernel;
use crate::x402::{answered_extensions, body, eip712_domain, end_with_period, header_json, lifetime, now, reports_success, said, scan_in_chunks, Asked, Request};

/// The escrow's least `withdrawDelay` (`X402ChannelDecoder.SHORTEST_DELAY`).
const SHORTEST_DELAY_SECS: u32 = 900;
/// A deposit registered before and not taken yet is sent again only while it has this long left.
const LEAST_LEFT_SECS: u64 = 30;
/// The most deposits a voucher may rest on (`X402ChannelDecoder.MAX_DEPOSITS`).
const MAX_DEPOSITS: usize = 16;
/// The refusal after which the server's count is looked at (the scheme's "corrective 402").
const MISMATCH: &str = "invalid_batch_settlement_evm_cumulative_amount_mismatch";

/// A `u128` in the state file, as a decimal string: JSON's numbers lose what is above 2^53.
mod decimal {
    use serde::{Deserialize, Deserializer, Serializer};
    pub fn serialize<S: Serializer>(value: &u128, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(value)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<u128, D::Error> {
        String::deserialize(d)?.parse().map_err(serde::de::Error::custom)
    }
}

/// One deposit into a channel, as it was registered under the mandate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Deposit {
    #[serde(with = "decimal")]
    amount: u128,
    valid_before: u64,
    salt: B256,
    /// The transaction that registered it; none while that was not seen.
    tx: Option<B256>,
    /// The EntryPoint nonce its registration was signed for: one operation can use it (#798).
    /// None in a file of a version before it was kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    nonce: Option<U256>,
}

impl Deposit {
    /// What an error after its registration says of it.
    fn stands(&self) -> String {
        let by = self.tx.map(|tx| format!(", registered in tx {tx},")).unwrap_or_default();
        format!("the deposit of {}{by} stays charged, and until {} a payment it is enough for sends it again without a new charge", self.amount, self.valid_before)
    }
}

/// A channel this command opened: its terms, what was signed for it and what
/// its seller charged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Channel {
    id: B256,
    chain_id: u64,
    escrow: Address,
    account: Address,
    receiver: Address,
    receiver_authorizer: Address,
    token: Address,
    withdraw_delay: u32,
    salt: B256,
    /// What the seller charged so far, as this side counts it.
    #[serde(with = "decimal")]
    charged: u128,
    /// The highest voucher that left this machine: the seller may claim this much.
    #[serde(with = "decimal")]
    signed: u128,
    deposits: Vec<Deposit>,
}

/// The state file.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Book {
    channels: Vec<Channel>,
}

/// The state file, held for this process alone until it is dropped: two
/// payments at once would sign the same amount twice.
struct State {
    path: PathBuf,
    book: Book,
    _lock: std::fs::File,
}

impl State {
    /// `<config>.channels.json` beside the config.
    fn beside(config: &Path) -> PathBuf {
        config.with_extension("channels.json")
    }

    fn open(path: PathBuf) -> Result<Self> {
        let at = path.with_extension("lock");
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(false);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let lock = options.open(&at).with_context(|| format!("the lock of the channels' state {}", at.display()))?;
        lock.lock().with_context(|| format!("locking {}", at.display()))?;
        let book = match std::fs::read(&path) {
            Ok(raw) => serde_json::from_slice(&raw).with_context(|| format!("the channels' state {} is not what this command writes", path.display()))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Book::default(),
            Err(e) => return Err(e).with_context(|| format!("reading the channels' state {}", path.display())),
        };
        Ok(Self { path, book, _lock: lock })
    }

    /// Written whole beside the file and put in its place, so that a run cut short leaves the last state.
    fn save(&self) -> Result<()> {
        crate::agent::put_in_place(&self.path, &serde_json::to_vec_pretty(&self.book)?, None).context("the channels' state")
    }

    fn channel(&mut self, id: B256) -> Result<&mut Channel> {
        self.book.channels.iter_mut().find(|c| c.id == id).context("the channel is not in the state file")
    }
}

/// `keccak256(0x1901 ‖ domain ‖ struct)`.
fn typed(domain: B256, of: B256) -> B256 {
    keccak256([&[0x19u8, 0x01][..], domain.as_slice(), of.as_slice()].concat())
}

/// The escrow's signing domain.
fn escrow_domain(chain_id: u64, escrow: Address) -> B256 {
    eip712_domain("x402 Batch Settlement", "1", chain_id, escrow)
}

/// A channel's name: the hash of its terms in the escrow's domain.
fn channel_id(domain: B256, c: &IX402Escrow::ChannelConfig) -> B256 {
    let typehash = keccak256(
        "ChannelConfig(address payer,address payerAuthorizer,address receiver,address receiverAuthorizer,address token,uint40 withdrawDelay,bytes32 salt)",
    );
    typed(domain, keccak256([typehash.as_slice(), &c.abi_encode()].concat()))
}

/// What the key signs for "the seller may have claimed `amount` so far".
fn voucher_digest(domain: B256, channel: B256, amount: u128) -> B256 {
    let typehash = keccak256("Voucher(bytes32 channelId,uint128 maxClaimableAmount)");
    typed(domain, keccak256((typehash, channel, U256::from(amount)).abi_encode()))
}

impl Channel {
    fn config(&self) -> IX402Escrow::ChannelConfig {
        IX402Escrow::ChannelConfig {
            payer: self.account,
            payerAuthorizer: Address::ZERO,
            receiver: self.receiver,
            receiverAuthorizer: self.receiver_authorizer,
            token: self.token,
            withdrawDelay: U40::from(self.withdraw_delay),
            salt: self.salt,
        }
    }

    /// The nonce of a deposit's authorization, as the collector derives it.
    fn nonce(&self, d: &Deposit) -> B256 {
        keccak256((self.id, d.salt).abi_encode())
    }

    /// A deposit's hash in the token's domain: what the account vouches for.
    fn deposit_digest(&self, token_domain: B256, collector: Address, d: &Deposit) -> B256 {
        let typehash =
            keccak256("ReceiveWithAuthorization(address from,address to,uint256 value,uint256 validAfter,uint256 validBefore,bytes32 nonce)");
        let of = (typehash, self.account, collector, U256::from(d.amount), U256::ZERO, U256::from(d.valid_before), self.nonce(d)).abi_encode();
        typed(token_domain, keccak256(of))
    }

    /// A deposit as the policy registers it: `abi.encode(X402ChannelDecoder.Deposit)`.
    fn order(&self, d: &Deposit) -> Result<Bytes> {
        let order = IX402ChannelDecoder::Deposit {
            channel: self.config(),
            amount: d.amount,
            validBefore: U48::try_from(d.valid_before).context("the deposit's end does not fit the decoder's clock")?,
            salt: U256::from_be_bytes(d.salt.0),
        };
        Ok(order.abi_encode().into())
    }
}

/// The deposits a voucher of `amount` rests on, the fewest that cover it, in
/// the order the validator asks for (ascending by digest) and in the form the
/// decoder reads: each one's amount, `validBefore` and salt. `None` where all
/// of them together do not cover it.
fn listed(mut charged: Vec<(B256, Deposit)>, amount: u128) -> Option<Bytes> {
    charged.sort_by_key(|(_, d)| std::cmp::Reverse(d.amount));
    let (mut taken, mut sum) = (Vec::new(), 0u128);
    for one in charged {
        if !taken.is_empty() && sum >= amount {
            break;
        }
        sum = sum.saturating_add(one.1.amount);
        taken.push(one);
    }
    if taken.is_empty() || sum < amount {
        return None;
    }
    taken.sort_by_key(|(digest, _)| *digest);
    let mut out = Vec::new();
    for (_, d) in taken {
        out.extend_from_slice(&d.amount.to_be_bytes());
        out.extend_from_slice(&U48::try_from(d.valid_before).ok()?.to_be_bytes::<6>());
        out.extend_from_slice(d.salt.as_slice());
    }
    Some(out.into())
}

/// What a server's channel option asks.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Terms {
    receiver: Address,
    receiver_authorizer: Address,
    withdraw_delay: u32,
    amount: u128,
    min_deposit: Option<u128>,
    /// Where the facilitator keeps the vouchers and the seller signs its own
    /// refunds: the seller's key for that, which the channel's salt has to carry.
    refund_authorizer: Option<Address>,
}

/// What this mandate's venue takes.
struct Venue<'a> {
    network: String,
    token: Address,
    token_domain: B256,
    receivers: &'a [Address],
    max_withdraw_delay: u32,
}

/// A whole number of units, as the scheme writes one: a string of digits.
fn units(v: Option<&Value>) -> Option<u128> {
    let s = v?.as_str()?;
    (!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse().ok())?
}

/// The same where the scheme also allows a JSON number.
fn count(v: Option<&Value>) -> Option<u128> {
    v.and_then(Value::as_u64).map(u128::from).or_else(|| units(v))
}

/// A time or a delay as the escrow writes one.
fn seconds(v: U40) -> Result<u64> {
    u64::try_from(v).context("a time of the escrow's does not fit")
}

fn address(v: Option<&Value>) -> Option<Address> {
    v?.as_str()?.parse::<Address>().ok().filter(|a| !a.is_zero())
}

/// What an option of a server's list asks, where this mandate can pay it
/// through a channel, or why it cannot. The decoder and the policy hold the
/// same rules on chain; here they cost nothing.
fn channel_terms(offer: &Value, on: &Venue, chain_id: u64) -> Result<Terms, String> {
    if offer.get("scheme").and_then(Value::as_str) != Some("batch-settlement") {
        return Err("not the `batch-settlement` scheme".into());
    }
    if offer.get("network").and_then(Value::as_str) != Some(on.network.as_str()) {
        return Err(format!("not on {}", on.network));
    }
    if address(offer.get("asset")) != Some(on.token) {
        return Err(format!("not in {}, the token of this mandate's channels", on.token));
    }
    let extra = offer.get("extra").unwrap_or(&Value::Null);
    if let Some(method) = extra.get("assetTransferMethod") {
        if method.as_str() != Some("eip3009") {
            return Err(format!("transfer method {}; this account pays in by EIP-3009 only", said(method)));
        }
    }
    let (Some(name), Some(version)) = (extra.get("name").and_then(Value::as_str), extra.get("version").and_then(Value::as_str)) else {
        return Err("no signing domain of the token (`extra.name`, `extra.version`)".into());
    };
    if eip712_domain(name, version, chain_id, on.token) != on.token_domain {
        return Err(format!("its signing domain (name {name:?}, version {version:?}) is not the token's"));
    }
    let Some(receiver) = address(offer.get("payTo")) else { return Err("no payee address (`payTo`)".into()) };
    if !on.receivers.contains(&receiver) {
        return Err(format!("the seller {receiver} is not one of this mandate's channels (`receivers` of the venue); the owner adds it and rotates"));
    }
    let Some(receiver_authorizer) = address(extra.get("receiverAuthorizer")) else {
        return Err("no `receiverAuthorizer`".into());
    };
    let delay = extra.get("withdrawDelay").and_then(Value::as_u64).and_then(|d| u32::try_from(d).ok());
    let Some(withdraw_delay) = delay.filter(|d| (SHORTEST_DELAY_SECS..=on.max_withdraw_delay).contains(d)) else {
        return Err(format!(
            "its withdrawal delay ({}) is not within {SHORTEST_DELAY_SECS} s and the {} s of the mandate (`maxWithdrawDelay`)",
            said(extra.get("withdrawDelay").unwrap_or(&Value::Null)),
            on.max_withdraw_delay
        ));
    };
    let Some(amount) = units(offer.get("amount")).filter(|a| *a != 0) else {
        return Err(format!("its amount ({}) is not a whole number above 0", said(offer.get("amount").unwrap_or(&Value::Null))));
    };
    let refund_authorizer = match extra.get("voucherManager").map(|m| m.as_str()) {
        None | Some(Some("server")) => None,
        Some(Some("facilitator")) => match extra.get("refundAuthorizer") {
            None => None,
            Some(named) => match address(Some(named)) {
                Some(key) => Some(key),
                None => return Err(format!("its `refundAuthorizer` ({}) is no address", said(named))),
            },
        },
        _ => return Err(format!("an unknown keeper of the vouchers ({})", said(extra.get("voucherManager").unwrap_or(&Value::Null)))),
    };
    // one that breaks the scheme's own rule is no target
    let min_deposit = units(extra.get("minDeposit")).filter(|m| *m >= amount);
    Ok(Terms { receiver, receiver_authorizer, withdraw_delay, amount, min_deposit, refund_authorizer })
}

/// What the server says it has charged through this channel, from a refusal
/// for a count that differs. Its word is taken only within two bounds: no
/// more than the highest voucher signed here before this request, and no less
/// than what is claimed on chain, below which no voucher is good.
fn servers_count(required: &Value, channel: B256, signed: u128, claimed: u128) -> Result<u128> {
    if required.get("error").and_then(Value::as_str) != Some(MISMATCH) {
        bail!("the refusal is not about the channel's count");
    }
    let state = required
        .get("accepts")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|a| a.pointer("/extra/channelState"))
        .find(|s| s.get("channelId").and_then(Value::as_str).and_then(|i| i.parse::<B256>().ok()) == Some(channel))
        .context("the server refused the channel's count and named none of its own")?;
    let Some(count) = count(state.get("chargedCumulativeAmount")) else {
        bail!("the server's count ({}) is no whole number", said(state.get("chargedCumulativeAmount").unwrap_or(&Value::Null)));
    };
    if count > signed {
        bail!("the server counts {count} as used, and no voucher above {signed} was signed here before this request: its count is not taken");
    }
    if count < claimed {
        bail!("the server counts {count} as used, less than the {claimed} claimed on chain: no voucher from there is good");
    }
    Ok(count)
}

/// What the answer to a paid request charged, by the scheme's rule for a
/// client: the server's `chargedAmount`, none for 0, at most the price, and
/// only where the total it names is this side's own. Otherwise the count
/// stays, and the server's next refusal settles it.
fn charge_of(settlement: &Value, price: u128, before: u128) -> Option<u128> {
    let extra = settlement.get("extra").unwrap_or(&Value::Null);
    let charge = match extra.get("chargedAmount") {
        None => 0,
        named => count(named)?,
    };
    let after = before.checked_add(charge).filter(|_| charge <= price)?;
    match extra.pointer("/channelState/chargedCumulativeAmount") {
        None => Some(after),
        named => (count(named)? == after).then_some(after),
    }
}

/// What `channel pay` is asked for.
pub struct Paying {
    pub venue: Option<Address>,
    pub option: Option<usize>,
    pub max_amount: Option<u128>,
    /// What to pay in where the channel has no room for this request.
    pub deposit: Option<u128>,
    pub sponsored: bool,
}

/// What `channel withdraw` is asked for.
pub struct Withdrawing {
    pub venue: Option<Address>,
    pub channel: Option<B256>,
    pub amount: Option<u128>,
    pub from_block: Option<u64>,
    pub as_owner: bool,
    pub sponsored: bool,
}

/// One attempt at a payment, and what it left behind.
struct Attempt {
    channel: B256,
    /// What its voucher lets the seller claim.
    ceiling: u128,
    /// The deposit this run registered for it.
    registered: Option<Deposit>,
    status: u16,
    body: String,
    /// What a `402` says, where that reads.
    refusal: Option<Value>,
}

impl Attempt {
    /// What the next attempt's refusals say of this one.
    fn stands(&self) -> String {
        let voucher = format!("The server holds a voucher of {} on the channel {} from this run, and nothing more was registered or signed", self.ceiling, self.channel);
        self.registered.as_ref().map_or(voucher.clone(), |d| format!("{voucher}; {}", d.stands()))
    }
}

/// A channel at the escrow.
struct OnChain {
    balance: u128,
    claimed: u128,
    /// The amount asked back, and when: zero for none.
    asked_back: (u128, u64),
}

impl Session {
    /// The config's channels venue: the named one, or the only venue.
    fn channel_venue(&self, decoder: Option<Address>) -> Result<(&VenueEntry, &VenueOnChain)> {
        let (v, on) = self.venue(decoder)?;
        if v.kind != VenueKind::Channels {
            bail!("the venue {} takes no payment channels (kind `channels`)", v.decoder);
        }
        Ok((v, on))
    }

    async fn at_escrow(&self, escrow: Address, id: B256, at: BlockId) -> Result<OnChain> {
        let escrowed = IX402Escrow::new(escrow, self.provider.clone());
        let (held, asked) = (escrowed.channels(id).block(at), escrowed.pendingWithdrawals(id).block(at));
        let (held, asked) = tokio::try_join!(held.call(), asked.call()).with_context(|| format!("reading the channel {id} at the escrow {escrow}"))?;
        Ok(OnChain { balance: held.balance, claimed: held.totalClaimed, asked_back: (asked.amount, seconds(asked.initiatedAt)?) })
    }

    /// Whether the account can answer for a voucher at all, asked before a
    /// deposit is charged: the agent signs with one key, and the validator is
    /// installed and speaks for this permission's policy and signer.
    async fn vouchers_can_be_answered_for(&self, policy: Address) -> Result<Address> {
        if self.cfg.second_key.is_some() {
            bail!("a voucher carries one signature, of the agent's P-256 key: an agent with a second key pays through no channel. Nothing was registered or signed");
        }
        let validator = self.voucher_validator()?;
        if !self.answers_for_vouchers(validator).await? {
            bail!(
                "the account does not have the validator that answers for vouchers ({validator}): the owner installs it once, \
                 `agent-signer owner add-vouchers --agent {}`. Nothing was registered or signed",
                self.config_file.display()
            );
        }
        let v = IVoucherValidator::new(validator, self.provider.clone());
        let (its_policy, its_signer) = (v.POLICY(), v.SIGNER());
        let speaks_for =
            tokio::try_join!(its_policy.call(), its_signer.call()).with_context(|| format!("reading what the validator of vouchers {validator} speaks for"))?;
        // the signer the permission was installed with, which a later deployments file may not name
        let installed = IKernel::new(self.account, self.provider.clone()).permissionConfig(self.cfg.permission_id()?).call().await?;
        let ours = (policy, installed.signer);
        if speaks_for != ours {
            bail!(
                "the validator of vouchers {validator} speaks for permissions of the policy {} and the signer {}, and this one is of {} and {}: nothing was registered or signed",
                speaks_for.0, speaks_for.1, ours.0, ours.1
            );
        }
        Ok(validator)
    }

    /// The account's signature for a voucher: Kernel's mark of the validator,
    /// and what the validator reads (`VoucherValidator`, the contract's notice).
    /// What was read before it is held against the chain first (#834).
    async fn sign_voucher(&self, validator: Address, decoder: Address, channel: &Channel, amount: u128, deposits: &Bytes) -> Result<(B256, Bytes)> {
        self.decision.before_signature().await?;
        let digest = voucher_digest(escrow_domain(channel.chain_id, channel.escrow), channel.id, amount);
        let wrapped = kernel::kernel_wrapped_hash(self.account, self.dep.chain_id, digest);
        let sig = open_signer(&self.cfg.agent, Role::Agent)?.sign_digest(&wrapped.0)?;
        let signature = [
            &[0x01u8][..],
            validator.as_slice(),
            self.cfg.permission_id()?.as_slice(),
            decoder.as_slice(),
            channel.id.as_slice(),
            &amount.to_be_bytes(),
            &sig.r,
            &sig.s,
            deposits,
        ]
        .concat();
        Ok((digest, signature.into()))
    }

    /// Send `request`; where the server asks a price it takes through a
    /// channel, pay from the channel with that seller and send it again with
    /// the voucher. Where the channel has no room, or there is none, `deposit`
    /// is registered under the mandate and goes with the voucher. Answers with
    /// the paid request's status and body.
    pub async fn channel_pay(&self, http: &reqwest::Client, paid_http: &reqwest::Client, request: &Request, a: &Paying) -> Result<(u16, String)> {
        let (v, on) = self.channel_venue(a.venue)?;
        let (answered, required, signed) = match self.x402_ask(http, None, request, |_, _| Ok(())).await? {
            Asked::Answer { status, body, .. } => return Ok((status, body)),
            Asked::Price { answered, required, signed, .. } => (answered, required, signed),
        };
        let decoder = IX402ChannelDecoder::new(v.decoder, self.provider.clone());
        let token = decoder.token().call().await.with_context(|| format!("reading token() of the venue decoder {}", v.decoder))?;
        let token_domain = IEip3009Token::new(token, self.provider.clone()).DOMAIN_SEPARATOR().call().await.context("reading the token's signing domain")?;
        let takes = Venue {
            network: format!("eip155:{}", self.dep.chain_id),
            token,
            token_domain,
            receivers: &v.receivers,
            max_withdraw_delay: v.max_withdraw_delay,
        };
        let accepts = required.get("accepts").and_then(Value::as_array).context("402 without `accepts`")?;
        let judged: Vec<Result<Terms, String>> = accepts
            .iter()
            .zip(&signed)
            .map(|(offer, signed)| {
                let terms = channel_terms(offer, &takes, self.dep.chain_id)?;
                match a.max_amount {
                    Some(max) if terms.amount > max => Err(format!("the server asks {}, more than --max-amount {max}", terms.amount)),
                    // as for `x402 fetch`: the seller's own signed offer of the option
                    _ => signed.as_ref().and_then(|o| o.over(now())).map_or(Ok(terms), Err),
                }
            })
            .collect();
        let payable = judged.iter().enumerate().filter_map(|(i, t)| t.as_ref().ok().map(|t| (i, t.clone())));
        let (chosen, terms) = match a.option {
            Some(n) => match judged.get(n) {
                Some(Ok(t)) => (n, t.clone()),
                Some(Err(why)) => bail!("option {n}, the one named, cannot be paid: {why}; nothing was registered or signed"),
                None => bail!("there is no option {n}: the server lists {} option(s), counted from 0; nothing was registered or signed", accepts.len()),
            },
            None => payable.min_by_key(|(_, t)| t.amount).with_context(|| {
                let why: Vec<_> = judged.iter().enumerate().filter_map(|(i, j)| j.as_ref().err().map(|why| format!("option {i}: {why}"))).collect();
                format!("no option this mandate can pay through a channel; nothing was registered or signed ({})", why.join("; "))
            })?,
        };
        let accepted = accepts.get(chosen).cloned().context("the option chosen is not in the server's list")?;
        eprintln!("channel:        option {chosen} of {}: {} of {token} to {}", accepts.len(), terms.amount, terms.receiver);

        // a voucher is a signature without an operation, so the modules withdrawn are asked about here
        self.agent_may_use().await?;
        let policy = self.installed_policy().await?;
        let validator = self.vouchers_can_be_answered_for(policy).await?;
        let mut state = State::open(State::beside(&self.config_file))?;
        // the server's own count is taken once: a second refusal is the answer. It is held to what was
        // signed before this request, so that one request never signs for more than one price above that
        let before: Vec<(B256, u128)> = state.book.channels.iter().map(|c| (c.id, c.signed)).collect();
        let mut first: Option<Attempt> = None;
        loop {
            let paid = self.channel_payment(paid_http, request, &answered, &required, &accepted, &terms, v, on, (policy, validator, token_domain), &mut state, first.as_ref(), a);
            let one = Box::pin(paid).await?;
            let Some(refusal) = one.refusal.as_ref().filter(|_| first.is_none()) else { return Ok((one.status, one.body)) };
            let signed = before.iter().find(|(c, _)| *c == one.channel).map_or(0, |(_, signed)| *signed);
            match self.servers_count_kept(&mut state, on.place, one.channel, refusal, signed).await {
                Ok(count) => {
                    eprintln!("channel:        the server has charged {count} so far: paying again from there");
                    first = Some(one);
                }
                Err(why) => {
                    eprintln!("channel:        {why:#}");
                    return Ok((one.status, one.body));
                }
            }
        }
    }

    /// The server's own count from its refusal, where it is within the bounds, kept in the state file.
    async fn servers_count_kept(&self, state: &mut State, escrow: Address, id: B256, refusal: &Value, signed: u128) -> Result<u128> {
        let claimed = self.at_escrow(escrow, id, BlockId::latest()).await?.claimed;
        let count = servers_count(refusal, id, signed, claimed)?;
        state.channel(id)?.charged = count;
        state.save()?;
        Ok(count)
    }

    /// One attempt at a payment: the channel, a deposit where it needs one,
    /// the voucher, the request, and the seller's count of it. `first` is the
    /// attempt before it, where the server named its own count: a run
    /// registers one deposit at most.
    #[allow(clippy::too_many_arguments)]
    async fn channel_payment(
        &self,
        paid_http: &reqwest::Client,
        request: &Request,
        answered: &reqwest::Url,
        required: &Value,
        accepted: &Value,
        terms: &Terms,
        v: &VenueEntry,
        on: &VenueOnChain,
        (policy, validator, token_domain): (Address, Address, B256),
        state: &mut State,
        first: Option<&Attempt>,
        a: &Paying,
    ) -> Result<Attempt> {
        let token = v_token(accepted)?;
        let chain_now = self.chain_time().await?;
        let so_far = first.map_or("Nothing was registered or signed".into(), Attempt::stands);
        // 1. the channel with this seller, on these terms, under this installation of the mandate:
        // one with room for the request, or else the one it costs least to pay into
        let mut open: Option<((u128, u128), Channel, u128, Vec<(B256, Deposit, bool)>)> = None;
        // the nonce of a registration that was not seen, which the next one takes
        let mut pinned = None;
        for c in state.book.channels.iter().filter(|c| self.is_with(c, on.place, token, terms)) {
            // a node behind a deposit's registration ends the decision: what it does not have yet would be charged twice
            let (held, deposits, free) = self.channel_seen(c, on, policy, token_domain, chain_now).await.with_context(|| so_far.clone())?;
            pinned = pinned.or(free);
            // paid in under an earlier installation or another permission: no voucher of this one covers
            // what the seller counts there
            let Some(deposits) = deposits.filter(|_| held.asked_back.1 == 0) else { continue };
            let covered = covered_by(&deposits, &held);
            let least = c.charged.saturating_add(terms.amount).saturating_sub(covered);
            if least != 0 && deposits.iter().filter(|(_, _, taken)| *taken).count() >= MAX_DEPOSITS {
                continue;
            }
            let charge = if waiting(&deposits, least, terms, chain_now).is_some() { 0 } else { least };
            if open.as_ref().is_none_or(|(needs, ..)| (charge, least) < *needs) {
                open = Some(((charge, least), c.clone(), covered, deposits));
            }
            if least == 0 {
                break;
            }
        }
        let (mut channel, covered, deposits) = match open {
            Some((_, channel, covered, deposits)) => (channel, covered, deposits),
            None => (self.new_channel(on.place, token, terms), 0, Vec::new()),
        };
        let ceiling = channel.charged.checked_add(terms.amount).context("the channel's total does not fit")?;
        let least = ceiling.saturating_sub(covered);

        // 2. a deposit, where there is no room: one registered before and never taken, or a new one
        let mut fresh = false;
        let deposit = if least == 0 {
            None
        } else if let Some((digest, d, _)) = waiting(&deposits, least, terms, chain_now) {
            eprintln!("channel:        the deposit of {} registered before was never taken: it is sent again", d.amount);
            Some((*digest, d.clone()))
        } else {
            let at_least = terms.min_deposit.map_or(least, |m| m.max(least));
            if first.is_some_and(|one| one.registered.is_some()) {
                bail!(
                    "by the server's count this request takes {least} more than the channel holds, beside the deposit this run registered for it, and one run \
                     registers no second one: run it again with --deposit {at_least} or more. {so_far}"
                );
            }
            let Some(amount) = a.deposit else {
                bail!(
                    "the channel with {} has {} left, and this request costs {}: name what to pay in with --deposit, {at_least} or more. \
                     Whatever is paid in is charged to the token's budget at once. {so_far}",
                    terms.receiver,
                    covered.saturating_sub(channel.charged),
                    terms.amount
                );
            };
            if amount < least {
                bail!("--deposit {amount} is too little: this request takes {least} more than the channel holds. {so_far}");
            }
            if amount < at_least {
                bail!("--deposit {amount}: the server asks for a deposit of at least {at_least} and may refuse this one, which would stay charged. {so_far}");
            }
            fresh = true;
            Some(self.new_deposit(v, on, token_domain, &channel, amount, accepted, &so_far).await?)
        };

        // 3. both signatures, before anything is charged: a key that fails then has charged nothing
        let mut rests_on: Vec<(B256, Deposit)> = deposits.into_iter().filter(|(_, _, taken)| *taken).map(|(at, d, _)| (at, d)).collect();
        rests_on.extend(deposit.clone());
        let entries = listed(rests_on, ceiling).with_context(|| format!("no list of the deposits charged covers a voucher of {ceiling}"))?;
        let (digest, signature) = self.sign_voucher(validator, v.decoder, &channel, ceiling, &entries).await.with_context(|| so_far.clone())?;
        let mut deposit = match deposit {
            Some((digest, d)) => Some((digest, d, self.sign_for_account(digest).await.with_context(|| so_far.clone())?)),
            None => None,
        };
        if let Some((_, d, _)) = deposit.as_mut().filter(|_| fresh) {
            self.register_deposit(v, policy, &mut channel, d, state, a.sponsored, pinned).await?;
        }
        let standing = || deposit.as_ref().map_or("no deposit was charged for this request".into(), |(_, d, _)| d.stands());
        // both asked about on chain as the seller will ask
        if let Some((digest, _, signature)) = &deposit {
            if let Some(magic) = self.refused_by_account(*digest, signature).await.with_context(standing)? {
                bail!("the account does not vouch for the deposit (isValidSignature = {magic}), although it is registered: it was not sent; {}", standing());
            }
        }
        if let Some(magic) = self.refused_by_account(digest, &signature).await.with_context(standing)? {
            bail!("the account does not vouch for the voucher of {ceiling} on the channel {} (isValidSignature = {magic}): it was not sent; {}", channel.id, standing());
        }
        // counted as given before it goes: what the seller holds is known whatever becomes of the request
        channel.signed = channel.signed.max(ceiling);
        match state.book.channels.iter_mut().find(|c| c.id == channel.id) {
            Some(known) => known.signed = channel.signed,
            None => state.book.channels.push(channel.clone()),
        }
        state.save().with_context(standing)?;

        // 4. the same request again, with the payment
        let config = channel.config();
        let mut payment = json!({
            "type": if deposit.is_some() { "deposit" } else { "voucher" },
            "channelConfig": {
                "payer": config.payer.to_string(),
                "payerAuthorizer": config.payerAuthorizer.to_string(),
                "receiver": config.receiver.to_string(),
                "receiverAuthorizer": config.receiverAuthorizer.to_string(),
                "token": config.token.to_string(),
                "withdrawDelay": channel.withdraw_delay,
                "salt": config.salt.to_string(),
            },
            "voucher": {"channelId": channel.id.to_string(), "maxClaimableAmount": ceiling.to_string(), "signature": signature.to_string()},
        });
        if let Some((_, d, signature)) = &deposit {
            payment["deposit"] = json!({
                "amount": d.amount.to_string(),
                "authorization": {"erc3009Authorization": {
                    "validAfter": "0",
                    "validBefore": d.valid_before.to_string(),
                    "salt": d.salt.to_string(),
                    "signature": signature.to_string(),
                }},
            });
        }
        let mut payload = json!({"x402Version": 2, "resource": required.get("resource"), "accepted": accepted, "payload": payment});
        if let (Some(extensions), _) = answered_extensions(required) {
            payload["extensions"] = extensions;
        }
        let paying = || {
            format!(
                "{} {answered} with a voucher of {ceiling} on the channel {}: the server may have charged for it, and the next payment settles the count; {}",
                request.method,
                channel.id,
                standing()
            )
        };
        let header = B64.encode(serde_json::to_vec(&payload)?);
        // #834: the block the voucher was prepared on is held against the chain before the server is given it
        self.decision.before_handover().await.with_context(|| format!("the voucher of {ceiling} was not sent; {}", standing()))?;
        let resp = request.send(paid_http, answered.as_str()).header("PAYMENT-SIGNATURE", header).send().await.with_context(paying)?;
        let status = resp.status().as_u16();
        // a header that does not read says nothing: the answer paid for is given out all the same, and
        // the next payment settles the count
        let read = |name: &str| {
            header_json(&resp, name).unwrap_or_else(|e| {
                eprintln!("channel:        the server's answer is not read whole: {e:#}");
                None
            })
        };
        let settlement = read("PAYMENT-RESPONSE");
        let refusal = if status == 402 { read("PAYMENT-REQUIRED") } else { None };
        let (text, _) = body(resp, None).await.with_context(paying)?;
        // a price is taken from the body too where no header gives it, and so is a refusal
        let refusal = refusal.or_else(|| (status == 402).then(|| serde_json::from_str(&text).ok()).flatten());
        if let Some(why) = refusal.as_ref().and_then(|r| r.get("error")) {
            eprintln!("refused:        {}", said(why));
        }

        // 5. what the seller says it charged, within what it could charge
        let settled = settlement.as_ref().filter(|_| reports_success(&settlement));
        match settled.and_then(|s| charge_of(s, terms.amount, channel.charged)) {
            Some(total) => {
                let charge = total.saturating_sub(channel.charged);
                let kept = state.channel(channel.id).map(|c| c.charged = total).and_then(|()| state.save());
                eprintln!("charged:        {charge} by the server's word, {total} through this channel so far");
                if let Err(e) = kept {
                    eprintln!("charged:        this count was not kept, and the next payment settles it: {e:#}");
                }
            }
            None if (200..300).contains(&status) => {
                eprintln!("charged:        the server gave no count that fits this side's ({} before): the next payment settles it", channel.charged);
            }
            None => {}
        }
        if let Some((_, d, _)) = &deposit {
            let used = IEip3009Token::new(token, self.provider.clone()).authorizationState(self.account, channel.nonce(d)).call().await;
            match used {
                Ok(true) => eprintln!("paid in:        {} into the channel {}", d.amount, channel.id),
                _ => eprintln!("paid in:        the token does not show the deposit of {} as taken yet; it can be taken until {}", d.amount, d.valid_before),
            }
        }
        let registered = deposit.filter(|_| fresh).map(|(_, d, _)| d);
        Ok(Attempt { channel: channel.id, ceiling, registered, status, body: text, refusal })
    }

    /// The channel at the escrow, and its deposits that this installation of
    /// the mandate holds charged, each with its digest and whether the escrow
    /// took it; `None` where the escrow took one that it does not hold. All
    /// of one block: a deposit taken between two reads would look neither
    /// taken nor waiting. An error where the node has not seen the block of a
    /// deposit registered here that can still be taken.
    ///
    /// A deposit kept without its transaction (#798) was refused, or its run
    /// was cut short and the registration may still be included. The nonce it
    /// was signed for tells: used by then, it never will be; free, it is given
    /// back, for the next registration to take, so that one of the two can run.
    async fn channel_seen(
        &self,
        c: &Channel,
        on: &VenueOnChain,
        policy: Address,
        token_domain: B256,
        chain_now: u64,
    ) -> Result<(OnChain, Option<Vec<(B256, Deposit, bool)>>, Option<U256>)> {
        // the decision's block (#834): its number for what is said, and every read of it by its hash
        let block = self.provider.get_block_number().await?;
        let at = BlockId::latest();
        let held = self.at_escrow(on.place, c.id, at).await?;
        let token = IEip3009Token::new(c.token, self.provider.clone());
        let mut out = Vec::with_capacity(c.deposits.len());
        let mut free = None;
        for d in &c.deposits {
            let digest = c.deposit_digest(token_domain, on.spender, d);
            let taken = token.authorizationState(self.account, c.nonce(d)).block(at).call().await.context("asking the token whether a deposit was taken")?;
            match (self.registered_until(policy, digest, at).await?, d.tx) {
                (Some(_), _) => out.push((digest, d.clone(), taken)),
                (None, _) if taken => return Ok((held, None, None)),
                // of an earlier installation, or not there yet
                (None, Some(tx)) if d.valid_before > chain_now => {
                    // asked again while the node has none: the one that answers here may be behind the one the operation went through
                    let receipt = ask_again(|| self.provider.get_transaction_receipt(tx), |r| matches!(r, Ok(Some(_))), ASK_AGAIN, ASK_EVERY).await?;
                    let behind = format!(
                        "the node does not have the transaction {tx} at its block {block}, which registered a deposit of {} until {}: it would be charged a second time",
                        d.amount, d.valid_before
                    );
                    match receipt.and_then(|r| r.block_number) {
                        Some(of) if of <= block => {}
                        // the decision's block is before the registration's: nothing is decided on it, and the next one is at or after it
                        Some(of) => return Err(self.decision.behind(of, behind)),
                        None => bail!("{behind}. Run this again"),
                    }
                }
                (None, None) if d.valid_before > chain_now => {
                    let next = self.agent_nonce(at).await?;
                    match d.nonce {
                        // used by another operation, or of another permission: never to be charged here
                        Some(n) if n < next || n.wrapping_shr(64) != next.wrapping_shr(64) => {}
                        Some(n) if n == next => free = Some(n),
                        // the node is behind the block the nonce was read at, or the file does not say it
                        _ => bail!(
                            "the state file holds a deposit of {} into this channel until {}, whose registration was not seen, and the node does not show it at its block {block}: if it went through, a new deposit would be charged a second time. Run this again when the node has caught up, or after {}",
                            d.amount,
                            d.valid_before,
                            d.valid_before
                        ),
                    }
                }
                (None, _) => {}
            }
        }
        Ok((held, Some(out), free))
    }

    /// The nonce of the agent's next operation, as of the block `at`.
    async fn agent_nonce(&self, at: BlockId) -> Result<U256> {
        let key = kernel::permission_nonce_key(self.cfg.permission_id()?);
        Ok(IEntryPoint::new(self.dep.entry_point, self.provider.clone()).getNonce(self.account, key).block(at).call().await?)
    }

    /// Whether a channel of the state file is the account's with the seller, on the option's terms.
    /// Whose mandate its deposits are charged to is the policy's to say (`deposits_of`).
    fn is_with(&self, c: &Channel, escrow: Address, token: Address, terms: &Terms) -> bool {
        c.chain_id == self.dep.chain_id
            && c.escrow == escrow
            && c.account == self.account
            && c.token == token
            && (c.receiver, c.receiver_authorizer, c.withdraw_delay) == (terms.receiver, terms.receiver_authorizer, terms.withdraw_delay)
            && terms.refund_authorizer.is_none_or(|key| c.salt.get(12..) == Some(key.as_slice()))
    }

    /// A channel nobody paid into yet. Its salt is random, with the seller's
    /// key for refunds in it where the scheme asks for that.
    fn new_channel(&self, escrow: Address, token: Address, terms: &Terms) -> Channel {
        let mut entropy = [0u8; 32];
        OsRng.fill_bytes(&mut entropy);
        let salt = match terms.refund_authorizer {
            Some(key) => B256::from_slice(&[entropy.get(..12).unwrap_or_default(), key.as_slice()].concat()),
            None => B256::from(entropy),
        };
        let mut c = Channel {
            id: B256::ZERO,
            chain_id: self.dep.chain_id,
            escrow,
            account: self.account,
            receiver: terms.receiver,
            receiver_authorizer: terms.receiver_authorizer,
            token,
            withdraw_delay: terms.withdraw_delay,
            salt,
            charged: 0,
            signed: 0,
            deposits: Vec::new(),
        };
        c.id = channel_id(escrow_domain(c.chain_id, escrow), &c.config());
        c
    }

    /// A new deposit of `amount` into the channel with its digest, its end
    /// within every bound and its terms taken by the venue's decoder. Nothing
    /// is charged for it yet.
    #[allow(clippy::too_many_arguments)]
    async fn new_deposit(
        &self,
        v: &VenueEntry,
        on: &VenueOnChain,
        token_domain: B256,
        channel: &Channel,
        amount: u128,
        accepted: &Value,
        so_far: &str,
    ) -> Result<(B256, Deposit)> {
        let balance = IErc20Allowance::new(channel.token, self.provider.clone()).balanceOf(self.account).call().await.context("reading the account's balance")?;
        if balance < U256::from(amount) {
            bail!("the account holds {balance} of {}, less than the deposit of {amount}. {so_far}", channel.token);
        }
        // as for an x402 payment: the server's time within this tool's bounds, and no later than the
        // budget period it is charged in
        let life = lifetime(accepted.get("maxTimeoutSeconds").and_then(Value::as_u64).unwrap_or(0));
        let chain_now = self.chain_time().await?;
        let mut valid_before = deposit_end(life, v.max_life, chain_now, now())?;
        if let Some(next) = self.period_next().await? {
            valid_before = end_with_period(valid_before, next, chain_now)?.0;
        }
        let mut salt = [0u8; 32];
        OsRng.fill_bytes(&mut salt);
        let d = Deposit { amount, valid_before, salt: B256::from(salt), tx: None, nonce: None };
        let digest = channel.deposit_digest(token_domain, on.spender, &d);
        let judged = IVenueDecoder::new(v.decoder, self.provider.clone())
            .judge(self.account, v.config()?, channel.order(&d)?)
            .call()
            .await
            .with_context(|| format!("the venue's decoder {} refuses this deposit under the owner's terms: it was not registered", v.decoder))?;
        if judged.digest != digest {
            bail!("the venue's decoder {} hashes this deposit to {}, and this build to {digest}: it was not registered", v.decoder, judged.digest);
        }
        Ok((digest, d))
    }

    /// Registers the deposit under the mandate, which charges it to the
    /// token's budget, and keeps it in the state file. `pinned` is the nonce of
    /// a registration that was not seen: where that one was included after all,
    /// this one is refused and nothing is charged.
    #[allow(clippy::too_many_arguments)]
    async fn register_deposit(&self, v: &VenueEntry, policy: Address, channel: &mut Channel, d: &mut Deposit, state: &mut State, sponsored: bool, pinned: Option<U256>) -> Result<()> {
        let nonce = match pinned {
            Some(n) => n,
            None => self.agent_nonce(BlockId::latest()).await?,
        };
        d.nonce = Some(nonce);
        // kept before it is sent: a registration included after this run was cut short is charged all the same
        channel.deposits.push(d.clone());
        match state.book.channels.iter_mut().find(|c| c.id == channel.id) {
            Some(known) => known.deposits = channel.deposits.clone(),
            None => state.book.channels.push(channel.clone()),
        }
        state.save()?;
        let inc = self.send_op(policy, U256::ZERO, kernel::order_register_calldata(v.decoder, &v.config()?, &channel.order(d)?), false, sponsored, Some(nonce)).await?;
        eprintln!("registered:     a deposit of {} into the channel {}, charged to the budget; tx {} (block {})", d.amount, channel.id, inc.tx, inc.block);
        d.tx = Some(inc.tx);
        if let Some(last) = channel.deposits.last_mut() {
            last.tx = d.tx;
        }
        state.channel(channel.id)?.deposits = channel.deposits.clone();
        state.save().with_context(|| d.stands())
    }

    /// The channels this account opened at the escrow since `from_block`, from
    /// the chain alone: each first deposit is a transfer of the token from the
    /// account to the collector, whose transaction names the channel's terms.
    async fn channels_opened(&self, on: &VenueOnChain, token: Address, from_block: u64) -> Result<Vec<IX402Escrow::ChannelConfig>> {
        let latest = self.provider.get_block_number().await?;
        let base = Filter::new()
            .address(token)
            .event_signature(keccak256("Transfer(address,address,uint256)"))
            .topic1(B256::left_padding_from(self.account.as_slice()))
            .topic2(B256::left_padding_from(on.spender.as_slice()));
        let (logs, _) = scan_in_chunks(from_block, latest, |lo, hi| {
            let filter = base.clone().from_block(lo).to_block(hi);
            async move { Ok(self.provider.get_logs(&filter).await?) }
        })
        .await?;
        let mut out: Vec<IX402Escrow::ChannelConfig> = Vec::new();
        for tx in logs.iter().filter_map(|log| log.transaction_hash) {
            let receipt = self.provider.get_transaction_receipt(tx).await?.with_context(|| format!("the RPC has no receipt of {tx}"))?;
            let opened = receipt.inner.logs().iter().filter(|log| log.address() == on.place).filter_map(|log| IX402Escrow::ChannelCreated::decode_log(&log.inner).ok());
            for config in opened.map(|log| log.data.config) {
                if config.payer == self.account && !out.contains(&config) {
                    out.push(config);
                }
            }
        }
        Ok(out)
    }

    /// The channels known: those of the state file and, from `from_block`,
    /// those the chain shows. Each with its entry in the file, if any.
    async fn channels_known(
        &self,
        state: &State,
        v: &VenueEntry,
        on: &VenueOnChain,
        from_block: Option<u64>,
    ) -> Result<Vec<(B256, IX402Escrow::ChannelConfig, Option<Channel>)>> {
        let ours = |c: &&Channel| c.chain_id == self.dep.chain_id && c.escrow == on.place && c.account == self.account;
        let mut out: Vec<_> = state.book.channels.iter().filter(ours).map(|c| (c.id, c.config(), Some(c.clone()))).collect();
        if let Some(from) = from_block {
            let token = IX402ChannelDecoder::new(v.decoder, self.provider.clone()).token().call().await?;
            for config in self.channels_opened(on, token, from).await? {
                let id = channel_id(escrow_domain(self.dep.chain_id, on.place), &config);
                if !out.iter().any(|(known, ..)| *known == id) {
                    out.push((id, config, None));
                }
            }
        }
        Ok(out)
    }

    /// Each channel as the escrow holds it, with this side's count (read-only).
    pub async fn channel_show(&self, venue: Option<Address>, from_block: Option<u64>) -> Result<Value> {
        let (v, on) = self.channel_venue(venue)?;
        let mut out = Vec::new();
        let state = State::open(State::beside(&self.config_file))?;
        for (id, config, known) in self.channels_known(&state, v, on, from_block).await? {
            let held = self.at_escrow(on.place, id, BlockId::latest()).await?;
            let (asked, at) = held.asked_back;
            let delay = seconds(config.withdrawDelay)?;
            out.push(json!({
                "channel": id.to_string(),
                "seller": config.receiver.to_string(),
                "token": config.token.to_string(),
                "balance": held.balance.to_string(),
                "claimed": held.claimed.to_string(),
                "charged": known.as_ref().map(|c| c.charged.to_string()),
                "signed": known.as_ref().map(|c| c.signed.to_string()),
                "withdrawal": (at != 0).then(|| json!({"amount": asked.to_string(), "from": at.saturating_add(delay)})),
            }));
        }
        Ok(json!({"account": self.account.to_string(), "escrow": on.place.to_string(), "channels": out}))
    }

    /// Take back what no seller claimed, in two steps `withdrawDelay` apart:
    /// this asks for it, and asked again once the delay is over brings it. The
    /// agent's calls go through the mandate; the owner's need none, for a
    /// channel whose mandate is gone. The tokens return to the account and
    /// nothing returns to the budget.
    pub async fn channel_withdraw(&self, a: &Withdrawing) -> Result<Value> {
        let (v, on) = self.channel_venue(a.venue)?;
        // held to the end: a voucher signed meanwhile would promise what is asked back here
        let state = State::open(State::beside(&self.config_file))?;
        let known = self.channels_known(&state, v, on, a.from_block).await?;
        let (id, config, entry) = match (a.channel, known.as_slice()) {
            (Some(id), _) => known.iter().find(|(known, ..)| *known == id).with_context(|| {
                format!("the channel {id} is not in the state file; --from-block <a block before it was opened> finds it on the chain. Nothing was sent")
            })?,
            (None, [one]) => one,
            (None, []) => bail!("no channel is known: --from-block <a block before it was opened> finds one on the chain. Nothing was sent"),
            (None, many) => bail!("there are {} channels: name one with --channel (`channel show` lists them). Nothing was sent", many.len()),
        };
        let held = self.at_escrow(on.place, *id, BlockId::latest()).await?;
        let open = held.balance.saturating_sub(held.claimed);
        let delay = seconds(config.withdrawDelay)?;
        if held.asked_back.1 != 0 {
            if let Some(named) = a.amount.filter(|named| *named != held.asked_back.0) {
                bail!("{} were asked back from the channel {id} before, and one withdrawal waits at a time: --amount {named} can be asked for once that one came. Nothing was sent", held.asked_back.0);
            }
            let from = held.asked_back.1.saturating_add(delay);
            let at = self.chain_time().await?;
            if at < from {
                bail!("{} were asked back from the channel {id}, and come from {from} on (the chain's time is {at}): run this again then. Nothing was sent", held.asked_back.0);
            }
            let call: Bytes = IX402Escrow::finalizeWithdrawCall { config: config.clone() }.abi_encode().into();
            let inc = self.channel_call(v, on, call, a.as_owner, a.sponsored).await?;
            let came = self
                .said_at::<IX402Escrow::WithdrawFinalized>(on.place, &inc, |said| said.channelId == *id)
                .await?
                .with_context(|| format!("the transaction {} carries no `WithdrawFinalized` event of the escrow {}", inc.tx, on.place))?;
            return Ok(json!({"channel": id.to_string(), "returned": came.amount.to_string(), "tx": inc.tx.to_string(), "block": inc.block}));
        }
        // what the seller holds vouchers for stays unless an amount is named. More claimed than was
        // signed here is an old state file: what it promised since is not known
        let promised = entry.as_ref().and_then(|c| c.signed.checked_sub(held.claimed));
        let amount = a.amount.unwrap_or(open.saturating_sub(promised.unwrap_or(0)));
        if amount == 0 || amount > open {
            let under = promised.map_or("an amount not known here".into(), |p| p.to_string());
            bail!("the channel {id} holds {open} that nobody claimed, {under} of it under vouchers already given: {amount} cannot be asked back (--amount). Nothing was sent");
        }
        if promised.is_none() {
            let why = if entry.is_none() { "this channel is not in the state file" } else { "the seller claimed more than this state file knows of, which is an old one" };
            eprintln!("note:           {why}: what vouchers its seller holds is not known here");
        }
        let call: Bytes = IX402Escrow::initiateWithdrawCall { config: config.clone(), amount }.abi_encode().into();
        let inc = self.channel_call(v, on, call, a.as_owner, a.sponsored).await?;
        let asked = self
            .said_at::<IX402Escrow::WithdrawInitiated>(on.place, &inc, |said| said.channelId == *id)
            .await?
            .with_context(|| format!("the transaction {} carries no `WithdrawInitiated` event of the escrow {}", inc.tx, on.place))?;
        Ok(json!({
            "channel": id.to_string(),
            "asked": asked.amount.to_string(),
            "from": seconds(asked.finalizeAfter)?,
            "stillPromised": promised.map(|p| p.to_string()),
            "tx": inc.tx.to_string(),
            "block": inc.block,
        }))
    }

    /// A call at the escrow: registered with the policy by the agent, or the owner's own.
    async fn channel_call(&self, v: &VenueEntry, on: &VenueOnChain, call: Bytes, as_owner: bool, sponsored: bool) -> Result<crate::chain::Included> {
        if as_owner {
            return self.send_op(on.place, U256::ZERO, call, true, sponsored, None).await;
        }
        let legs = self.venue_legs(v, on, call).await?;
        self.send_batch(legs, false, sponsored, None).await
    }
}

/// What the channel's vouchers may name in all: the deposits the escrow took,
/// the largest [`MAX_DEPOSITS`] of them, or its balance where some of it went back.
fn covered_by(deposits: &[(B256, Deposit, bool)], held: &OnChain) -> u128 {
    let mut taken: Vec<u128> = deposits.iter().filter(|(_, _, taken)| *taken).map(|(_, d, _)| d.amount).collect();
    taken.sort_unstable_by_key(|amount| std::cmp::Reverse(*amount));
    taken.into_iter().take(MAX_DEPOSITS).fold(0u128, u128::saturating_add).min(held.balance)
}

/// When a deposit of that `life` ends: counted from the later of the chain's
/// time and this machine's (`clock`), since the last block of an idle chain can
/// be older than the deposit would live. The decoder counts the owner's
/// `maxLife` by the chain's time, so no later than that.
fn deposit_end(life: u64, max_life: u32, chain_now: u64, clock: u64) -> Result<u64> {
    let longest = chain_now.checked_add(u64::from(max_life)).context("the deposit's end does not fit a timestamp")?;
    Ok(clock.max(chain_now).saturating_add(life).min(longest))
}

/// A deposit registered before and never taken that this payment can send
/// again: enough for what it takes (`least`) and for the server's own least,
/// and not about to end.
fn waiting<'a>(deposits: &'a [(B256, Deposit, bool)], least: u128, terms: &Terms, chain_now: u64) -> Option<&'a (B256, Deposit, bool)> {
    let enough = least.max(terms.min_deposit.unwrap_or(0));
    deposits.iter().find(|(_, d, taken)| !*taken && d.amount >= enough && d.valid_before > chain_now.saturating_add(LEAST_LEFT_SECS))
}

/// The token of an option already judged.
fn v_token(accepted: &Value) -> Result<Address> {
    address(accepted.get("asset")).context("the option names no token")
}

#[cfg(test)]
mod tests {
    use super::*;

    const SELLER: Address = Address::repeat_byte(0x5e);
    const TOKEN: Address = Address::repeat_byte(0x70);
    const KEY: Address = Address::repeat_byte(0x4e);

    fn offer() -> Value {
        json!({
            "scheme": "batch-settlement", "network": "eip155:84532", "amount": "100", "asset": TOKEN.to_string(), "payTo": SELLER.to_string(),
            "extra": {"name": "USDC", "version": "2", "receiverAuthorizer": KEY.to_string(), "withdrawDelay": 86_400},
        })
    }

    fn judged(change: impl FnOnce(&mut Value)) -> Result<Terms, String> {
        let on = Venue {
            network: "eip155:84532".into(),
            token: TOKEN,
            token_domain: eip712_domain("USDC", "2", 84_532, TOKEN),
            receivers: &[SELLER],
            max_withdraw_delay: 86_400,
        };
        let mut o = offer();
        change(&mut o);
        channel_terms(&o, &on, 84_532)
    }

    /// Each thing an option may say, and what this mandate makes of it.
    #[test]
    fn an_option_is_read_within_the_mandate() {
        let plain = Terms { receiver: SELLER, receiver_authorizer: KEY, withdraw_delay: 86_400, amount: 100, min_deposit: None, refund_authorizer: None };
        assert_eq!(judged(|_| {}), Ok(plain.clone()));
        type Change = fn(&mut Value);
        let refused: [(Change, &str); 21] = [
            (|o| o["scheme"] = json!("exact"), "scheme"),
            (|o| o["scheme"] = json!(["batch-settlement"]), "scheme"),
            (|o| o["network"] = json!("eip155:8453"), "not on"),
            (|o| o["asset"] = json!(KEY.to_string()), "the token of this mandate's channels"),
            (|o| o["asset"] = Value::Null, "the token of this mandate's channels"),
            (|o| o["payTo"] = json!(KEY.to_string()), "is not one of this mandate's channels"),
            (|o| o["payTo"] = json!(Address::ZERO.to_string()), "no payee address"),
            (|o| o["amount"] = json!("0"), "its amount"),
            (|o| o["amount"] = json!(100), "its amount"),
            (|o| o["amount"] = json!("+100"), "its amount"),
            (|o| o["amount"] = json!("340282366920938463463374607431768211456"), "its amount"),
            (|o| o["extra"] = Value::Null, "no signing domain"),
            (|o| o["extra"]["name"] = json!("USD Coin"), "is not the token's"),
            (|o| o["extra"]["receiverAuthorizer"] = json!(Address::ZERO.to_string()), "no `receiverAuthorizer`"),
            (|o| o["extra"]["withdrawDelay"] = json!(899), "its withdrawal delay (899)"),
            (|o| o["extra"]["withdrawDelay"] = json!(86_401), "its withdrawal delay (86401)"),
            (|o| o["extra"]["withdrawDelay"] = json!(u64::from(u32::MAX) + 1 + 86_400), "its withdrawal delay"),
            (|o| o["extra"]["withdrawDelay"] = Value::Null, "its withdrawal delay"),
            (|o| o["extra"]["assetTransferMethod"] = json!("permit2"), "by EIP-3009 only"),
            (|o| o["extra"]["voucherManager"] = json!("anyone"), "an unknown keeper of the vouchers"),
            (|o| (o["extra"]["voucherManager"], o["extra"]["refundAuthorizer"]) = (json!("facilitator"), json!("me")), "is no address"),
        ];
        for (n, (change, why)) in refused.into_iter().enumerate() {
            let got = judged(change).expect_err(&format!("change {n}"));
            assert!(got.contains(why), "change {n}: {got}");
        }
        // the shortest delay, a least deposit and one that breaks the scheme's rule for it, a seller's key for refunds
        assert_eq!(judged(|o| o["extra"]["withdrawDelay"] = json!(900)), Ok(Terms { withdraw_delay: 900, ..plain.clone() }));
        assert_eq!(judged(|o| o["extra"]["minDeposit"] = json!("100")), Ok(Terms { min_deposit: Some(100), ..plain.clone() }));
        assert_eq!(judged(|o| o["extra"]["minDeposit"] = json!("99")), Ok(plain.clone()));
        let kept_by = |who: &'static str| judged(move |o| (o["extra"]["voucherManager"], o["extra"]["refundAuthorizer"]) = (json!(who), json!(KEY.to_string())));
        assert_eq!(kept_by("facilitator"), Ok(Terms { refund_authorizer: Some(KEY), ..plain.clone() }));
        assert_eq!(kept_by("server"), Ok(plain), "a server that keeps its own vouchers has no use for the key");
    }

    fn deposit(amount: u128, n: u8) -> (B256, Deposit) {
        (B256::repeat_byte(n), Deposit { amount, valid_before: 0x0102_0304_0506, salt: B256::repeat_byte(n), tx: None, nonce: None })
    }

    /// The fewest deposits that cover the voucher, ascending by digest, in the decoder's 54 bytes each.
    #[test]
    fn a_voucher_lists_the_fewest_deposits() {
        let one = |amount: u128, n: u8| [&amount.to_be_bytes()[..], &[1, 2, 3, 4, 5, 6], &[n; 32]].concat();
        let all = || vec![deposit(10, 3), deposit(40, 9), deposit(30, 1)];
        assert_eq!(listed(all(), 40), Some(one(40, 9).into()));
        assert_eq!(listed(all(), 0), Some(one(40, 9).into()), "the decoder takes no voucher without a deposit");
        assert_eq!(listed(all(), 41), Some([one(30, 1), one(40, 9)].concat().into()));
        assert_eq!(listed(all(), 70), Some([one(30, 1), one(40, 9)].concat().into()));
        assert_eq!(listed(all(), 80), Some([one(30, 1), one(10, 3), one(40, 9)].concat().into()));
        assert_eq!(listed(all(), 81), None);
        assert_eq!(listed(Vec::new(), 0), None);
        let full = vec![deposit(u128::MAX, 1), deposit(u128::MAX, 2)];
        assert_eq!(listed(full, u128::MAX).map(|b| b.len()), Some(54));
    }

    /// A deposit lives its time by the later clock, and never past the owner's `maxLife` by the chain's.
    #[test]
    fn a_deposit_ends_by_the_later_clock_within_the_owners_life() {
        let end = |life, clock| deposit_end(life, 600, 1_000, clock).unwrap();
        assert_eq!((end(60, 1_000), end(60, 900)), (1_060, 1_060), "this machine's clock is not ahead");
        assert_eq!(end(60, 1_050), 1_110, "the last block is 50 s old");
        assert_eq!((end(600, 1_050), end(60, 9_999)), (1_600, 1_600), "the decoder takes no later one");
        assert!(deposit_end(60, 600, u64::MAX, 0).is_err());
    }

    /// An end above 48 bits, the decoder's, is refused and not cut.
    #[test]
    fn a_deposits_end_is_never_cut() {
        let of = |valid_before| (B256::ZERO, Deposit { amount: 5, valid_before, salt: B256::ZERO, tx: None, nonce: None });
        const LAST: u64 = (1 << 48) - 1;
        assert!(listed(vec![of(LAST)], 5).is_some() && listed(vec![of(LAST + 1)], 5).is_none());
        let channel = Channel {
            id: B256::ZERO,
            chain_id: 1,
            escrow: KEY,
            account: KEY,
            receiver: SELLER,
            receiver_authorizer: KEY,
            token: TOKEN,
            withdraw_delay: 900,
            salt: B256::ZERO,
            charged: 0,
            signed: 0,
            deposits: Vec::new(),
        };
        assert!(channel.order(&of(LAST).1).is_ok() && channel.order(&of(LAST + 1).1).is_err());
    }

    /// A server's count is taken from the one refusal that is about it, for
    /// this channel, between what is claimed on chain and what was signed before.
    #[test]
    fn a_servers_count_is_taken_within_two_bounds() {
        let id = B256::repeat_byte(7);
        let refusal = |error: &str, channel: B256, count: Value| {
            json!({"error": error, "accepts": [{"scheme": "exact"}, {"extra": {"channelState": {"channelId": channel.to_string(), "chargedCumulativeAmount": count}}}]})
        };
        let count = |r: Value| servers_count(&r, id, 500, 200).map_err(|e| e.to_string());
        for (named, n) in [(json!("200"), 200), (json!("500"), 500), (json!(321), 321)] {
            assert_eq!(count(refusal(MISMATCH, id, named)), Ok(n));
        }
        for (r, why) in [
            (refusal(MISMATCH, id, json!("501")), "no voucher above 500"),
            (refusal(MISMATCH, id, json!("199")), "less than the 200 claimed"),
            (refusal(MISMATCH, id, json!("-1")), "is no whole number"),
            (refusal(MISMATCH, id, json!(300.5)), "is no whole number"),
            (refusal(MISMATCH, id, Value::Null), "is no whole number"),
            (refusal(MISMATCH, B256::repeat_byte(8), json!("300")), "named none of its own"),
            (refusal("insufficient_funds", id, json!("300")), "not about the channel's count"),
            (json!({"accepts": []}), "not about the channel's count"),
            (json!({"error": MISMATCH}), "named none of its own"),
        ] {
            let got = count(r).unwrap_err();
            assert!(got.contains(why), "{got}");
        }
    }

    /// What an answer charged: at most the price, and only where its total is this side's.
    #[test]
    fn a_charge_is_the_servers_word_within_the_price() {
        let said = |charged: Value, total: Value| {
            let mut extra = json!({});
            if !charged.is_null() {
                extra["chargedAmount"] = charged;
            }
            if !total.is_null() {
                extra["channelState"] = json!({"chargedCumulativeAmount": total});
            }
            charge_of(&json!({"extra": extra}), 100, 1_000)
        };
        assert_eq!(charge_of(&json!({}), 100, 1_000), Some(1_000), "a count not named is none, as the scheme has it");
        assert_eq!(said(json!("100"), json!("1100")), Some(1_100));
        assert_eq!(said(json!(40), json!(1_040)), Some(1_040));
        assert_eq!(said(json!("0"), Value::Null), Some(1_000));
        assert_eq!(said(Value::Null, json!("1000")), Some(1_000));
        assert_eq!(said(json!("101"), json!("1101")), None, "more than the price");
        assert_eq!(said(json!("100"), json!("1101")), None, "a total that is not this side's");
        assert_eq!(said(Value::Null, json!("1100")), None);
        assert_eq!(said(json!("-1"), Value::Null), None);
        assert_eq!(charge_of(&json!({"extra": {"chargedAmount": "1"}}), 100, u128::MAX), None);
    }

    /// The state file: amounts above 2^53 come back whole, one process holds
    /// it at a time, and what is not this command's is not written over.
    #[test]
    fn the_state_is_kept_whole() {
        let dir = std::env::temp_dir().join(format!("agent-signer-channels-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = State::beside(&dir.join("agent.json"));
        assert_eq!(path, dir.join("agent.channels.json"));
        let channel = Channel {
            id: B256::repeat_byte(1),
            chain_id: 84_532,
            escrow: KEY,
            account: KEY,
            receiver: SELLER,
            receiver_authorizer: KEY,
            token: TOKEN,
            withdraw_delay: 900,
            salt: B256::ZERO,
            charged: u128::MAX,
            signed: (1 << 53) + 1,
            deposits: vec![deposit(u128::MAX, 2).1],
        };
        let mut state = State::open(path.clone()).unwrap();
        state.book.channels.push(channel.clone());
        state.save().unwrap();
        let second = std::fs::OpenOptions::new().write(true).open(path.with_extension("lock")).unwrap();
        assert!(second.try_lock().is_err(), "held while a payment runs");
        drop(state);
        assert!(second.try_lock().is_ok());
        drop(second);
        assert_eq!(State::open(path.clone()).unwrap().book.channels, [channel]);
        #[cfg(unix)]
        assert_eq!(std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(&path).unwrap().permissions()) & 0o777, 0o600);
        std::fs::write(&path, r#"{"channels": [], "more": 1}"#).unwrap();
        assert!(State::open(path.clone()).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), r#"{"channels": [], "more": 1}"#);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
