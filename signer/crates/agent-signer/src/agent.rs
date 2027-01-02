//! The agent account as configuration: which hardware keys, which mandate,
//! which deployment. Nothing here is secret — handles and public addresses.

use std::path::{Path, PathBuf};

use alloy::primitives::{Address, FixedBytes, B256, U256};
use anyhow::{Context, Result};
#[cfg(feature = "insecure-software-keys")]
use hw_signer::software::SoftwareSigner;
use hw_signer::{HardwareSigner, PublicKey};
use serde::Deserialize;

use crate::kernel::{PermissionId, PolicyParams};

/// `contracts/deployments/<chainid>.json`, as written by `script/Deploy.s.sol`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Deployments {
    pub chain_id: u64,
    pub entry_point: Address,
    pub kernel: Address,
    pub kernel_factory: Address,
    /// A staked `FactoryStaker`, through which an account's first operation
    /// creates it (issue #102): ZeroDev's, and on Arc testnet this project's
    /// own instance of its source. Absent: Kernel's factory is named
    /// directly, which a bundler that enforces ERC-7562 refuses.
    #[serde(default)]
    pub kernel_factory_staker: Option<Address>,
    pub p256_validator: Address,
    pub p256_signer: Address,
    pub agent_policy: Address,
    pub demo_counter: Address,
    /// The chain's CoW Swap decoder, where CoW Protocol runs.
    #[serde(default)]
    pub cow_swap_decoder: Option<Address>,
    /// The chain's decoder of plain 1inch limit orders, where 1inch's router is.
    #[serde(default)]
    pub one_inch_limit_order_decoder: Option<Address>,
    /// The chain's decoder of swaps at Uniswap's SwapRouter02, where that router is.
    #[serde(default)]
    pub swap_router02_decoder: Option<Address>,
    /// The chain's decoder of bids at Seaport, where Seaport is.
    #[serde(default)]
    pub seaport_bid_decoder: Option<Address>,
    /// The chain's decoder of transfers at Circle's Gateway, where Gateway's wallet is.
    #[serde(default)]
    pub gateway_intent_decoder: Option<Address>,
    /// The chain's decoder of a client's calls at an ERC-8183 job escrow, where one is.
    #[serde(default)]
    pub job_escrow_decoder: Option<Address>,
    /// The chain's decoder of deposits into x402's payment channels, where their escrow is (#673).
    #[serde(default)]
    pub x402_channel_decoder: Option<Address>,
    /// The validator that answers for the agent's vouchers on such a channel:
    /// the owner installs it once on an account that uses channels (#673).
    #[serde(default)]
    pub voucher_validator: Option<Address>,
    /// Present once `Deploy.s.sol` has deployed the paymaster for this chain.
    #[serde(default)]
    pub whitelist_paymaster: Option<Address>,
    #[serde(default)]
    pub paymaster_owner: Option<Address>,
    /// The SafeNonceAssert AgentPolicy pairs every Safe transaction with.
    #[serde(default)]
    pub safe_nonce_assert: Option<Address>,
    /// The shape judge that reads a Safe's transactions and batches (#251):
    /// a mandate with either on its allow-list pins it.
    #[serde(default)]
    pub safe_shapes: Option<Address>,
    /// The P256Validator instance that holds a cold recovery key.
    #[serde(default)]
    pub p256_recovery_validator: Option<Address>,
    /// The one that holds it behind a delay (#557).
    #[serde(default, rename = "timelockedP256RecoveryValidator")]
    pub timelocked_recovery_validator: Option<Address>,
    /// The keys not named above: the compiler settings and the earlier
    /// instances a redeploy keeps as `<name>V<n>` (`p256ValidatorV2`, …),
    /// still in use on accounts until the owner moves them. Read through
    /// [`Deployments::superseded`].
    #[serde(flatten)]
    pub other: std::collections::BTreeMap<String, serde_json::Value>,
    /// The modules the project has withdrawn, each with its reason (#316;
    /// #251, decision 2): the file's own marks (`"withdrawn": {address:
    /// reason}`) and those of this build for the chain, so that a file older
    /// than the tool still gets the tool's. Filled by
    /// [`AgentConfig::load_deployments`]. No mandate is installed with one,
    /// and the agent's use of a mandate that has one is refused.
    #[serde(skip)]
    pub withdrawn: std::collections::BTreeMap<Address, String>,
}

impl Deployments {
    /// The venue decoders the file names, of every kind (AK8-02): where a
    /// removed mandate's venue allowances are looked for when no config at
    /// hand names its venue. `VenueKind::ALL` is walked, so a kind the file
    /// names a decoder for is not left out; with each kind's current
    /// decoder come the earlier instances the file keeps (`<key>V<n>`,
    /// [`Deployments::superseded`]), still on mandates until the owner moves
    /// them; and the decoders of rules, one a recipe under a `callRules…`
    /// key, earlier instances included. A decoder the owner deployed and no
    /// file names is not here: the transaction that installed the mandate
    /// names it, which is what a removal reads first (#579).
    pub fn venue_decoders(&self) -> Vec<Address> {
        let mut out: Vec<Address> = VenueKind::ALL.iter().filter_map(|k| k.listed(self)).collect();
        for k in VenueKind::ALL {
            if k != VenueKind::Rules {
                out.extend(self.superseded(k.deployments_key()));
            }
        }
        out.extend(
            self.other
                .iter()
                .filter(|(key, _)| key.starts_with("callRules"))
                .filter_map(|(_, v)| v.as_str()?.parse::<Address>().ok()),
        );
        out
    }
}

/// A module of the hybrid experiment, by its key in the deployments file.
#[cfg(feature = "hybrid-experimental")]
pub fn deployed(dep: &Deployments, key: &str) -> Result<Address> {
    dep.other
        .get(key)
        .and_then(|v| v.as_str())
        .and_then(|s| s.parse().ok())
        .with_context(|| format!("the deployments file names no `{key}`: the hybrid's modules are deployed on no network yet (experimental/hybrid)"))
}

/// The notice of a withdrawn module, as every command prints it and as a
/// refusal gives it (#316).
pub fn withdrawn_notice(what: &str, module: Address, why: &str) -> String {
    format!(
        "WITHDRAWN: the {what} {module} is withdrawn: {why}. No mandate is installed with it, and the agent's operations \
         under a mandate that has it are refused here. The owner moves the mandate off it: `permission rotate` with a \
         config for a current module, signed with the owner key (docs/DEPLOYMENTS.md)"
    )
}

/// The notice of a withdrawn validator of vouchers (#776). It is the
/// account's and no mandate's, so a rotation leaves it where it is: the owner
/// takes it off.
pub fn withdrawn_vouchers_notice(module: Address, why: &str) -> String {
    format!(
        "WITHDRAWN: the validator of vouchers {module} is withdrawn: {why}. It is installed on no account and no voucher is \
         signed for it here. An owner whose account has it takes it off: `owner remove-vouchers`, signed with the owner key \
         (docs/DEPLOYMENTS.md)"
    )
}

impl Deployments {
    /// Every earlier instance of `name` the file keeps (`<name>V<n>`): the
    /// CLI reads their keys for the pre-signature checks and refuses them as
    /// targets, but installs nothing new on them.
    pub fn superseded(&self, name: &str) -> Vec<Address> {
        self.other
            .iter()
            .filter(|(key, _)| version_of(key).is_some_and(|(base, _)| base == name))
            .filter_map(|(_, v)| v.as_str()?.parse().ok())
            .collect()
    }

    /// The same, the newest first: the highest `V<n>` leads (#812).
    pub(crate) fn superseded_newest_first(&self, name: &str) -> Vec<Address> {
        let mut all: Vec<(u64, Address)> = self
            .other
            .iter()
            .filter_map(|(key, v)| {
                let (base, n) = version_of(key)?;
                (base == name).then_some((n.parse().unwrap_or(u64::MAX), v.as_str()?.parse().ok()?))
            })
            .collect();
        all.sort_by_key(|(number, _)| std::cmp::Reverse(*number));
        all.into_iter().map(|(_, address)| address).collect()
    }

    /// A versioned key whose value is not an address would drop an earlier
    /// instance from the checks without a word: refused when the file is read.
    pub(crate) fn check_superseded(&self) -> Result<()> {
        for (key, value) in &self.other {
            if version_of(key).is_some() && value.as_str().and_then(|s| s.parse::<Address>().ok()).is_none() {
                anyhow::bail!("deployments: {key} is not an address");
            }
        }
        Ok(())
    }
}

/// `<name>V<n>` as the deploy script writes a superseded key: a name, `V`,
/// and a number without a leading zero (`Deploy.s.sol`, `versionOf`).
fn version_of(key: &str) -> Option<(&str, &str)> {
    let (base, n) = key.rsplit_once('V')?;
    (!base.is_empty() && !n.is_empty() && !n.starts_with('0') && n.bytes().all(|b| b.is_ascii_digit())).then_some((base, n))
}

/// A TPM key: `"0x81010010"`; `{"handle": "0x81010011", "pcrs": [0, 2, 4, 7]}`
/// for a key sealed to those PCRs (the selection is not stored in the TPM);
/// or `{"handle": "0x81010013", "authFile": "/etc/tpm_sign/owner.auth"}` for a
/// key protected by an authValue whose secret is that file — for the owner
/// key on the agent's chip, a file only root can read (docs/KEY_POLICY.md).
/// Unknown fields are an error: with `pcrs` and `authFile` both given, the
/// key would otherwise load as sealed and the `authFile` go unread (#154).
#[derive(Debug, Deserialize)]
#[serde(
    untagged,
    deny_unknown_fields,
    expecting = "a TPM key: a handle string, {\"handle\", \"pcrs\"} or {\"handle\", \"authFile\"} \
                 (pcrs and authFile do not combine; no other fields)"
)]
pub enum TpmKey {
    Handle(String),
    Sealed { handle: String, pcrs: Vec<u8> },
    Protected {
        handle: String,
        #[serde(rename = "authFile")]
        auth_file: PathBuf,
    },
}

/// Where a key lives.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum KeySpec {
    /// Persistent TPM handle, optionally sealed to PCRs.
    Tpm(TpmKey),
    /// Apple Secure Enclave key, addressed by its label (macOS).
    #[serde(rename = "secure-enclave")]
    SecureEnclave(String),
    /// TPM 2.0 key through CNG's Platform Crypto Provider, by key name (Windows).
    #[serde(rename = "windows-tpm")]
    WindowsTpm(String),
    /// Tropic Square TROPIC01 on its USB DevKit: serial port and ECC key slot.
    Tropic01 { port: String, slot: u16 },
    /// YubiKey 5 PIV slot (`"9c"`, `"9a"`, …, `"82"`–`"95"`); `serial` picks
    /// one of several YubiKeys. The PIN and touch policies are the slot's
    /// (docs/YUBIKEY.md); the PIN is asked at use.
    #[serde(rename = "yubikey")]
    YubiKey { slot: String, serial: Option<u32> },
    /// The owner's phone (docs/MOBILE_OWNER_DESIGN.md): its key never leaves
    /// the phone's secure hardware; an operation goes to it over the local
    /// network behind a QR code, and comes back signed. `publicKey` is the
    /// enrolled key, so read-only commands and the pre-signature root check
    /// need no session; `fingerprint` is the one the owner read on the
    /// phone's screen at enrollment (`key create --phone`), and the key is
    /// refused before any prompt when the two disagree. `attestation` is
    /// what the enrollment verified about the key's hardware (`strongbox`,
    /// `tee`, or `none`): a record for the reader, shown by `key show`.
    /// Owner role only.
    #[serde(rename = "phone")]
    Phone {
        label: String,
        #[serde(rename = "publicKey")]
        public_key: PublicKeyJson,
        fingerprint: String,
        #[serde(default)]
        attestation: Option<String>,
        /// Whether the attestation chain was checked against Google's
        /// revocation list at enrollment: `checked` or `not checked`.
        #[serde(default)]
        revocation: Option<String>,
        /// What the phone's verified boot said of its operating system at
        /// enrollment: `verified`, `self-signed`, `unverified`, or `none`
        /// without evidence.
        #[serde(default, rename = "bootState")]
        boot_state: Option<String>,
        /// Records of the enrollment, as `attestation`: the phone's platform,
        /// and whether the device PIN may unlock the key besides a biometric.
        #[serde(default)]
        platform: Option<String>,
        #[serde(default, rename = "deviceCredential")]
        device_credential: Option<bool>,
    },
    /// 32-byte hex scalar in this file. **Insecure**: refused in every role
    /// unless built with `--features insecure-software-keys` (tests only;
    /// docs/KEY_POLICY.md rule 5).
    Software(String),
    /// An encrypted key file on removable media (`crate::keyfile`), for the
    /// owner or the recovery key only; the passphrase is asked at use.
    Keyfile(PathBuf),
}

impl KeySpec {
    /// The kind of key, by the config's own name for it. `account status`
    /// prints it, so that an agent that never opens the config still sees a
    /// test key, or the owner's key on its own machine.
    pub fn kind(&self) -> &'static str {
        match self {
            KeySpec::Tpm(_) => "tpm",
            KeySpec::SecureEnclave(_) => "secure-enclave",
            KeySpec::WindowsTpm(_) => "windows-tpm",
            KeySpec::Tropic01 { .. } => "tropic01",
            KeySpec::YubiKey { .. } => "yubikey",
            KeySpec::Phone { .. } => "phone",
            KeySpec::Keyfile(_) => "keyfile (an encrypted file; its passphrase is asked at use)",
            KeySpec::Software(_) => "software (written in the config itself: insecure, tests only)",
        }
    }
}

/// Which role a key plays. The owner's key is never needed for the agent's
/// operations and never opened by them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Owner,
    Agent,
    /// The cold recovery key (P256RecoveryValidator): may only take over root.
    Recovery,
}

/// The refusal of a config whose `ownerPublicKey` is the agent's key (#647):
/// the account's root key would be the agent's, so whoever holds the agent's
/// key could revoke the mandate, install any other or move the root, and
/// the owner's own key would have no say. Said at the read of the file where
/// both keys are written, and where the account is derived otherwise.
pub const OWNER_KEY_IS_THE_AGENTS: &str =
    "ownerPublicKey is the agent's key: paste the x and y that `key create` printed for the owner key, not the agent key";

/// Public key coordinates in a config (`{"x": "0x…", "y": "0x…"}`), as
/// `key show` prints them.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublicKeyJson {
    pub x: String,
    pub y: String,
}

impl PublicKeyJson {
    /// The key as the file writes it, checked to be a point of P-256, with
    /// `field` (`ownerPublicKey`, `agentPublicKey`, a phone's `publicKey`)
    /// named in a refusal. A newcomer pastes the owner key's halves by hand
    /// (docs/GETTING_STARTED.md), and one digit wrong gives a pair that is
    /// no point of the curve: taken, it would name an address, and the
    /// account the agent's first operation creates there would have a root
    /// key nobody holds, which no one could rotate, revoke or recover (#644).
    pub fn parse(&self, field: &str) -> Result<PublicKey> {
        let half = |name: &str, text: &str| {
            parse32(text).with_context(|| format!("{field}.{name} is not 32 bytes of hex: paste the {name} that `key create` printed"))
        };
        let key = PublicKey { x: half("x", &self.x)?, y: half("y", &self.y)? };
        if !hw_signer::valid_public_key(&key) {
            anyhow::bail!("{field} is not a point of P-256: check the x and y that `key create` printed");
        }
        Ok(key)
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PolicyConfig {
    pub allow: Vec<AllowEntry>,
    /// wei, decimal string
    pub max_value_per_op: String,
    /// wei, decimal string
    pub budget: String,
    /// wei, decimal string: the most the native budget may give over the
    /// mandate's whole life, across its periods (#470). Needs a `period`,
    /// at least `budget`, and an `AgentPolicy` that takes totals.
    #[serde(default)]
    pub total: Option<String>,
    /// unix seconds
    pub valid_until: u64,
    /// unix seconds; the mandate takes effect only from then (0 = at once).
    /// Several permissions with their own windows make a schedule.
    #[serde(default)]
    pub valid_after: u64,
    /// Per-token limits for ERC-20 `transfer` / `transferFrom` / `approve` /
    /// `increaseAllowance`; an allow-listed token selector needs one.
    #[serde(default)]
    pub tokens: Vec<TokenEntry>,
    /// Seconds after which every budget starts afresh (86400: each UTC
    /// day); 0 or absent, a budget is for the mandate's whole life. Needs an
    /// `AgentPolicy` that knows periods.
    #[serde(default)]
    pub period: u32,
    /// Where the agent may place orders (issue #80), and on what terms.
    #[serde(default)]
    pub venues: Vec<VenueEntry>,
    /// Limits per token id of an ERC-6909 contract (issue #186), for its
    /// `transfer`, `transferFrom` and `approve`; an allow-listed one of the
    /// three needs a limit on its target, and that target may list nothing
    /// else. Needs an `AgentPolicy` that knows them.
    #[serde(default)]
    pub token_ids: Vec<TokenIdEntry>,
    /// The ERC-20 that moves the native balance, where there is one (Arc's
    /// USDC, #251): what its token limit charges counts against the native
    /// limits too, one budget for both. Must be one of `tokens`. Needs an
    /// `AgentPolicy` that takes it.
    #[serde(default)]
    pub native_face: Option<NativeFaceEntry>,
    /// wei per gas, decimal string: the most an operation of the agent's may
    /// offer per gas, its `maxFeePerGas` (#514). On a policy that takes it
    /// every new mandate has one: absent, `permission add` and `rotate`
    /// propose one from the chain's fees, and an account created with its
    /// first mandate needs it stated, its address following from the mandate.
    #[serde(default)]
    pub max_fee_per_gas: Option<String>,
    /// The paymasters the mandate accepts (#514): an operation of the
    /// agent's through any other is refused. A sponsor names no token; one
    /// that bills the account a token names the token, one of `tokens`, and
    /// its price: the most of the token, in its smallest units, it may bill
    /// for one native coin of gas. At most four. Needs a policy that takes
    /// the gas price ceiling.
    #[serde(default)]
    pub paymasters: Vec<PaymasterEntry>,
}

/// A paymaster a mandate accepts (#514).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PaymasterEntry {
    pub paymaster: Address,
    /// The token it bills the account in; absent for a sponsor.
    #[serde(default)]
    pub token: Option<Address>,
    /// The token's smallest units per native coin (10^18 wei) of gas,
    /// decimal string; with `token` only.
    #[serde(default)]
    pub price: Option<String>,
}

/// The native token's ERC-20 face: the token and its decimals.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NativeFaceEntry {
    pub token: Address,
    pub decimals: u8,
}

/// A limit for one id of an ERC-6909 contract, and who it may be paid to, as
/// a token's (#514). No x402.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TokenIdEntry {
    /// The ERC-6909 contract.
    pub token: Address,
    /// The token id: a decimal string, or hex with `0x`.
    pub id: String,
    /// The id's units, decimal string
    pub max_per_op: String,
    /// The id's units, decimal string
    pub budget: String,
    /// The id's units, decimal string: its total over the mandate's life
    /// (#470), as `policy.total` is the native one's
    #[serde(default)]
    pub total: Option<String>,
    /// Who the id may go to, as a token's `payees` (#514): a list of the
    /// only addresses its `transfer` and `transferFrom` may pay and its
    /// `approve` name, or `"none"`, paid to nobody, with neither transfer
    /// of the contract on the allow-list. Without the field the config
    /// loads, and no mandate is installed or rotated to from it.
    #[serde(default)]
    pub payees: Option<Payees>,
}

/// A trading venue of the mandate: its decoder contract and the terms the
/// decoder holds every order to.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VenueEntry {
    pub kind: VenueKind,
    /// The venue's decoder (`CowSwapDecoder`, `OneInchLimitOrderDecoder`,
    /// `SwapRouter02Decoder`, `SeaportBidDecoder`), as deployed.
    pub decoder: Address,
    /// The decoder's code hash. Absent, the CLI pins what the chain has
    /// there now; present, the chain must agree.
    #[serde(default)]
    pub code_hash: Option<alloy::primitives::B256>,
    /// CoW Swap: the only `appData` an order may carry. No other kind has one.
    #[serde(default)]
    pub app_data: Option<alloy::primitives::B256>,
    /// CoW Swap: the document `appData` is the hash of (#670), as
    /// `order app-data` prints it. With it the owner's review shows what the
    /// orders commit to (a partner fee and who receives it, calls around an
    /// order), and a printed order carries the document for an order book
    /// that has not seen it. It must hash to `appData`.
    #[serde(default)]
    pub app_data_document: Option<String>,
    /// The longest an order may live, seconds; at a job escrow, a job; of a
    /// channel's deposit, the time in which it may still be taken. A venue of swaps or of rules has none: a call is made at once.
    #[serde(default)]
    pub max_life: u32,
    /// The pairs the agent may trade, with their lowest prices. A venue of
    /// rules has none. At Seaport a pair is a bid the agent may make: its
    /// `sellToken` is the token paid, its `buyToken` the collection, and one
    /// item costs at most `perSell / minBuy`.
    #[serde(default)]
    pub pairs: Vec<PairEntry>,
    /// `rules` only: the functions the agent may call at the venue, each
    /// with a rule for every argument word.
    #[serde(default)]
    pub functions: Vec<FunctionEntry>,
    /// `gateway` only: whether the agent may deposit a route's token into
    /// Circle's Gateway wallet, out of the owner's allowance to it.
    #[serde(default)]
    pub deposits: bool,
    /// `gateway` only: the transfers the agent may make.
    #[serde(default)]
    pub routes: Vec<RouteEntry>,
    /// `jobs` only: who may be given a job and be paid for it.
    #[serde(default)]
    pub providers: Vec<Address>,
    /// `jobs` only: who may decide that a job is done, which pays its provider.
    #[serde(default)]
    pub evaluators: Vec<Address>,
    /// `channels` only: the sellers a channel may pay.
    #[serde(default)]
    pub receivers: Vec<Address>,
    /// `channels` only: the longest a channel may hold a withdrawal back, seconds.
    #[serde(default)]
    pub max_withdraw_delay: u32,
}

/// A transfer at Circle's Gateway the agent may make: from this chain's
/// wallet in `sourceToken`, to the minter `destinationContract` of Circle's
/// domain `destinationDomain`, as `destinationToken`, to `recipient`, with
/// at most `maxFee` for Circle (`GatewayIntentDecoder.Route`).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RouteEntry {
    pub source_token: Address,
    pub destination_domain: u32,
    pub destination_contract: Address,
    pub destination_token: Address,
    /// `"account"`: the account itself, at its own address on the
    /// destination; or exactly this address.
    pub recipient: Recipient,
    /// The source token's units, decimal string
    pub max_fee: String,
}

/// A route's recipient: the account itself, or one address.
#[derive(Debug, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(untagged)]
pub enum Recipient {
    Account(AccountWord),
    Only(Address),
}

#[derive(Debug, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum AccountWord {
    Account,
}

impl Recipient {
    /// The address the decoder's route holds: zero for the account itself.
    pub fn word(self) -> Address {
        match self {
            Recipient::Account(_) => Address::ZERO,
            Recipient::Only(a) => a,
        }
    }
}

/// A function the agent may call at a venue of rules, and the rule for each
/// of its argument words, in order: the call has exactly this many.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FunctionEntry {
    pub selector: alloy::primitives::FixedBytes<4>,
    pub words: Vec<WordEntry>,
}

/// The rule for one argument word: `"account"`, `"any"`, `{"is": value}`,
/// `{"atMost": bound}` or `{"charged": token}`. A value or a bound is a
/// decimal number or `0x` hex (an address is its own hex).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum WordEntry {
    /// The word is the account's address: a beneficiary held to the account.
    Account,
    /// The word is the agent's to choose.
    Any,
    /// The word is exactly this value.
    Is(String),
    /// The word, as an unsigned number, is at most this bound.
    AtMost(String),
    /// The word is an amount, charged in this token.
    Charged(Address),
}

#[derive(Debug, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum VenueKind {
    /// CoW Protocol's orders (`CowSwapDecoder`).
    Cowswap,
    /// A plain order of 1inch's Limit Order Protocol (`OneInchLimitOrderDecoder`).
    #[serde(rename = "1inch")]
    OneInch,
    /// A swap the account makes itself at Uniswap's SwapRouter02
    /// (`SwapRouter02Decoder`): a call, not an order.
    Uniswap,
    /// Calls the account makes itself at one contract, each argument word
    /// held to a rule (`CallRulesDecoder`). One decoder a contract: the
    /// deployments file names none, and the config states its `codeHash`.
    Rules,
    /// Bids at Seaport, each an amount of one token for one item of a
    /// listed collection (`SeaportBidDecoder`). The mandate can be made,
    /// reviewed and revoked here; the CLI builds no bid (#322).
    Seaport,
    /// Transfers at Circle's Gateway, each a burn intent the account vouches
    /// for once, to a route the owner listed (`GatewayIntentDecoder`), and
    /// the agent's deposits into Gateway's wallet where the owner allows them.
    Gateway,
    /// Jobs the account pays for as their client through an ERC-8183 escrow,
    /// with the providers and the evaluators the owner listed
    /// (`JobEscrowDecoder`): calls, not orders.
    Jobs,
    /// x402's payment channels (its `batch-settlement` scheme), each paying
    /// one seller the owner listed (`X402ChannelDecoder`): deposits the
    /// account vouches for, and the two calls of a withdrawal.
    Channels,
}

impl VenueKind {
    /// Every kind, in one place: a walk over the deployments file's decoders
    /// takes each (`Deployments::venue_decoders`).
    pub const ALL: [VenueKind; 8] = [
        VenueKind::Cowswap,
        VenueKind::OneInch,
        VenueKind::Uniswap,
        VenueKind::Rules,
        VenueKind::Seaport,
        VenueKind::Gateway,
        VenueKind::Jobs,
        VenueKind::Channels,
    ];

    /// Whether the venue is paid from within the agent's own operation, by an
    /// approval of that operation or by a signature: the owner's mandate then
    /// comes with no allowance for it.
    pub fn pays_within_an_operation(self) -> bool {
        matches!(self, VenueKind::Jobs | VenueKind::Channels)
    }

    /// The decoder the deployments file names for this kind of venue, if any.
    pub fn listed(self, dep: &Deployments) -> Option<Address> {
        match self {
            VenueKind::Cowswap => dep.cow_swap_decoder,
            VenueKind::OneInch => dep.one_inch_limit_order_decoder,
            VenueKind::Uniswap => dep.swap_router02_decoder,
            VenueKind::Seaport => dep.seaport_bid_decoder,
            VenueKind::Gateway => dep.gateway_intent_decoder,
            VenueKind::Jobs => dep.job_escrow_decoder,
            VenueKind::Channels => dep.x402_channel_decoder,
            // one decoder a recipe, under `callRules…` keys: none is the kind's own, and
            // `Deployments::venue_decoders` takes them all
            VenueKind::Rules => None,
        }
    }
}

impl VenueKind {
    /// The deployments key of this kind's decoder.
    pub fn deployments_key(self) -> &'static str {
        match self {
            VenueKind::Cowswap => "cowSwapDecoder",
            VenueKind::OneInch => "oneInchLimitOrderDecoder",
            VenueKind::Uniswap => "swapRouter02Decoder",
            VenueKind::Seaport => "seaportBidDecoder",
            VenueKind::Gateway => "gatewayIntentDecoder",
            VenueKind::Jobs => "jobEscrowDecoder",
            VenueKind::Channels => "x402ChannelDecoder",
            // one decoder a recipe, under `callRules…` keys (`callRulesAaveV3Pool`, …): the
            // config names one by its `codeHash`, and no single key is the kind's
            VenueKind::Rules => "no key of its own: a decoder of rules is named by its `codeHash`, the file's under `callRules…`",
        }
    }
}

/// A pair the agent may trade one way, and its lowest price: never less
/// than `minBuy` of the buy token for each `perSell` of the sell token.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PairEntry {
    pub sell_token: Address,
    pub buy_token: Address,
    /// base units, decimal string
    pub min_buy: String,
    /// base units, decimal string
    pub per_sell: String,
}

impl VenueEntry {
    /// The venue's `appDataDocument`, held to the hash its orders carry: a
    /// document that hashes to anything else is not what the orders commit
    /// to, and showing it would say other terms than the order book takes.
    pub fn document(&self) -> Result<Option<&str>> {
        let Some(document) = &self.app_data_document else { return Ok(None) };
        match (self.kind, self.app_data) {
            (VenueKind::Cowswap, Some(pinned)) => {
                let hash = owner_core::app_data::hash(document);
                if hash != pinned {
                    anyhow::bail!(
                        "the venue {}'s `appDataDocument` hashes to {hash} and its `appData` is {pinned}: an order carries `appData`, so this is not \
                         the document its orders commit to. `agent-signer order app-data` prints the two that belong together",
                        self.decoder
                    );
                }
                Ok(Some(document))
            }
            _ => anyhow::bail!("the venue {} names an `appDataDocument`: only a CoW Swap venue has one, beside its `appData`", self.decoder),
        }
    }

    /// What `permission show` says of a CoW Swap venue's `appData` that is
    /// not zero (#670): what its document says, read as the owner's phone
    /// reads it; that this build does not read the document, with the
    /// document as written; or that the config has no document for the
    /// hash. `None` for a venue whose orders carry no document.
    pub fn order_data(&self) -> Result<Option<String>> {
        use owner_core::app_data::{as_written, read};
        let Some(pinned) = self.app_data.filter(|hash| self.kind == VenueKind::Cowswap && !hash.is_zero()) else { return Ok(None) };
        let or_none = |list: Vec<String>| if list.is_empty() { "none".to_string() } else { list.join("; ") };
        Ok(Some(match self.document()? {
            None => format!("appData {pinned}: the config has no `appDataDocument` for it, so what the orders commit to is not shown, here or to the owner's phone"),
            Some(document) => match read(document) {
                Err(why) => format!("appData {pinned}: this build does not read its document: {why}. As written: {}", as_written(document)),
                Ok(read) => {
                    let before = read.pre_hooks.iter().map(|hook| format!("before an order, {}", hook.text()));
                    let after = read.post_hooks.iter().map(|hook| format!("after an order, {}", hook.text()));
                    format!(
                        "appData {pinned}: application {}; partner fee: {}; calls around an order: {}",
                        read.application(),
                        or_none(read.partner_fees.iter().map(|fee| fee.text()).collect()),
                        or_none(before.chain(after).collect())
                    )
                }
            },
        }))
    }

    /// The config as the decoder reads it; the mandate pins its hash.
    pub fn config(&self) -> Result<alloy::primitives::Bytes> {
        self.document()?;
        let pairs = self
            .pairs
            .iter()
            .map(|p| -> Result<_> {
                Ok((
                    p.sell_token,
                    p.buy_token,
                    p.min_buy.parse::<U256>().context("venues.pairs.minBuy")?,
                    p.per_sell.parse::<U256>().context("venues.pairs.perSell")?,
                ))
            })
            .collect::<Result<Vec<_>>>()?;
        if self.kind != VenueKind::Rules && !self.functions.is_empty() {
            anyhow::bail!("the venue {} names `functions`: only a venue of kind `rules` has them", self.decoder);
        }
        if self.kind != VenueKind::Gateway && (!self.routes.is_empty() || self.deposits) {
            anyhow::bail!("the venue {} names `routes` or `deposits`: only a venue of kind `gateway` has them", self.decoder);
        }
        if self.kind != VenueKind::Jobs && (!self.providers.is_empty() || !self.evaluators.is_empty()) {
            anyhow::bail!("the venue {} names `providers` or `evaluators`: only a venue of kind `jobs` has them", self.decoder);
        }
        if self.kind != VenueKind::Channels && (!self.receivers.is_empty() || self.max_withdraw_delay != 0) {
            anyhow::bail!("the venue {} names `receivers` or a `maxWithdrawDelay`: only a venue of kind `channels` has them", self.decoder);
        }
        match (self.kind, self.app_data) {
            (VenueKind::Channels, None) if self.max_life != 0 && self.max_withdraw_delay != 0 && self.pairs.is_empty() => {
                Ok(owner_core::kernel::channel_config(self.max_life, self.max_withdraw_delay, &self.receivers))
            }
            (VenueKind::Channels, _) => anyhow::bail!(
                "the channels venue {} names `pairs`, an `appData`, no `maxLife` or no `maxWithdrawDelay`: it has `receivers`, the time a deposit may be taken in (`maxLife`) and the longest a channel may hold a withdrawal back (`maxWithdrawDelay`), both in seconds",
                self.decoder
            ),
            (VenueKind::Jobs, None) if self.max_life != 0 && self.pairs.is_empty() => {
                Ok(owner_core::kernel::job_escrow_config(self.max_life, &self.providers, &self.evaluators))
            }
            (VenueKind::Jobs, _) => anyhow::bail!(
                "the job escrow venue {} names `pairs`, an `appData` or no `maxLife`: it has `providers`, `evaluators` and the longest a job may run (`maxLife`, seconds)",
                self.decoder
            ),
            (VenueKind::Gateway, None) if self.max_life != 0 && self.pairs.is_empty() => {
                Ok(owner_core::kernel::gateway_config(self.max_life, self.deposits, &self.gateway_routes()?))
            }
            (VenueKind::Gateway, _) => anyhow::bail!(
                "the Gateway venue {} names `pairs`, an `appData` or no `maxLife`: it has `routes`, `deposits` and the longest the account vouches for a transfer (`maxLife`, seconds)",
                self.decoder
            ),
            (VenueKind::Rules, None) if self.max_life == 0 && self.pairs.is_empty() => {
                Ok(owner_core::kernel::call_rules_config(&self.ruled_functions()?))
            }
            (VenueKind::Rules, _) => {
                anyhow::bail!("the venue of rules {} names `pairs`, a `maxLife` or an `appData`: it has `functions` and none of those", self.decoder)
            }
            (VenueKind::Cowswap | VenueKind::OneInch | VenueKind::Seaport, _) if self.max_life == 0 => {
                anyhow::bail!("the venue {} names no `maxLife`: the longest an order may live, in seconds", self.decoder)
            }
            (VenueKind::Uniswap, None) if self.max_life == 0 => Ok(owner_core::kernel::swap_config(&pairs)),
            (VenueKind::Uniswap, _) => {
                anyhow::bail!("the swap venue {} names a `maxLife` or an `appData`: a swap is made at once and has neither", self.decoder)
            }
            (VenueKind::Cowswap, Some(app_data)) => Ok(owner_core::kernel::cow_config(app_data, self.max_life, &pairs)),
            (VenueKind::Cowswap, None) => anyhow::bail!("the CoW Swap venue {} names no `appData`: the one `appData` its orders carry", self.decoder),
            (VenueKind::OneInch, None) => Ok(owner_core::kernel::one_inch_config(self.max_life, &pairs)),
            (VenueKind::OneInch, Some(_)) => anyhow::bail!("the 1inch venue {} names an `appData`: a 1inch order has none", self.decoder),
            (VenueKind::Seaport, None) => Ok(owner_core::kernel::seaport_config(self.max_life, &pairs)),
            (VenueKind::Seaport, Some(_)) => anyhow::bail!("the Seaport venue {} names an `appData`: a bid at Seaport has none", self.decoder),
        }
    }

    /// The decoder the deployments file names for this kind of venue, if any.
    pub fn listed(&self, dep: &Deployments) -> Option<Address> {
        self.kind.listed(dep)
    }

    /// The routes of a Gateway venue, as the decoder's config names them.
    pub fn gateway_routes(&self) -> Result<Vec<owner_core::kernel::GatewayRoute>> {
        self.routes
            .iter()
            .map(|r| {
                Ok(owner_core::kernel::GatewayRoute {
                    source_token: r.source_token,
                    destination_domain: r.destination_domain,
                    destination_contract: r.destination_contract,
                    destination_token: r.destination_token,
                    recipient: r.recipient.word(),
                    max_fee: r.max_fee.parse::<U256>().context("venues.routes.maxFee")?,
                })
            })
            .collect()
    }

    /// The functions of a venue of rules, as the decoder's config names them.
    fn ruled_functions(&self) -> Result<Vec<owner_core::kernel::RuledFunction>> {
        use owner_core::kernel::WordRule;
        let number = |s: &str, what: &str| s.parse::<U256>().with_context(|| format!("venues.functions.words.{what}: `{s}` is not a decimal number or 0x hex"));
        self.functions
            .iter()
            .map(|f| {
                let words = f
                    .words
                    .iter()
                    .map(|w| {
                        Ok(match w {
                            WordEntry::Account => WordRule::IsAccount,
                            WordEntry::Any => WordRule::Any,
                            WordEntry::Is(v) => WordRule::IsValue(number(v, "is")?),
                            WordEntry::AtMost(v) => WordRule::AtMost(number(v, "atMost")?),
                            WordEntry::Charged(token) => WordRule::Charged(*token),
                        })
                    })
                    .collect::<Result<Vec<_>>>()?;
                Ok((f.selector, words))
            })
            .collect()
    }

    /// The tokens the venue takes from the account, each once: what its
    /// pairs sell, or what its functions charge. The owner's allowance to
    /// the venue's spender is of these. A job escrow has none here: the
    /// policy pays a job only from an approval of the same operation, which
    /// the agent gives (#674).
    pub fn sold_tokens(&self) -> Vec<Address> {
        let mut tokens: Vec<Address> = self.pairs.iter().map(|p| p.sell_token).collect();
        // a Gateway venue takes a route's token by the agent's deposit into the wallet
        if self.deposits {
            tokens.extend(self.routes.iter().map(|r| r.source_token));
        }
        for f in &self.functions {
            tokens.extend(f.words.iter().filter_map(|w| match w {
                WordEntry::Charged(token) => Some(*token),
                _ => None,
            }));
        }
        let mut once = Vec::with_capacity(tokens.len());
        for t in tokens {
            if !once.contains(&t) {
                once.push(t);
            }
        }
        once
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TokenEntry {
    pub token: Address,
    /// token units, decimal string
    pub max_per_op: String,
    /// token units, decimal string
    pub budget: String,
    /// token units, decimal string: the token's total over the mandate's
    /// life (#470), as `policy.total` is the native one's
    #[serde(default)]
    pub total: Option<String>,
    /// Allow x402 / EIP-3009 payments in this token (the CLI reads the
    /// token's EIP-712 domain separator when installing the mandate).
    #[serde(default)]
    pub x402: bool,
    /// Who this token may go to: a list of the only addresses it may be
    /// transferred to, approved for, or pay through x402 (needs an
    /// `AgentPolicy` that knows payee lists), or the word `"none"`: paid to
    /// nobody, a token a venue may charge and the agent can neither transfer
    /// nor pay x402 in (#514). `"anyone"`, the agent
    /// picks, is still read, for a mandate installed so before #514, and a
    /// token without the field loads too; no mandate is installed or
    /// rotated to from either: the owner names the payees or says `"none"`.
    #[serde(default)]
    pub payees: Option<Payees>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum Payees {
    Word(PayeeWord),
    Only(Vec<Address>),
}

#[derive(Debug, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum PayeeWord {
    /// paid to nobody
    None,
    /// the agent picks: read, never installed (#514)
    Anyone,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AllowEntry {
    pub target: Address,
    /// 4-byte hex; `0x00000000` allows a plain value transfer
    pub selector: String,
}

#[derive(Debug, Deserialize)]
/// The agent config file (docs/AGENT_CONFIG.md). Unknown fields are an
/// error: a misspelled `validAfter` must not silently become 0.
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AgentConfig {
    /// Relative to this file.
    pub deployments: PathBuf,
    pub owner: KeySpec,
    pub agent: KeySpec,
    /// 4-byte hex, a clean literal (see docs/ARCHITECTURE.md).
    pub permission_id: String,
    #[serde(default)]
    pub salt: Option<String>,
    /// Pin the deployed account. Once set, keys and mandate in this file
    /// describe the *next* permission (rotation), not the account's address.
    #[serde(default)]
    pub account: Option<Address>,
    /// The owner's public key, to derive the account address and its
    /// initCode without opening the owner's key: the agent's operations must
    /// work on a host that cannot reach it (docs/KEY_POLICY.md rule 3).
    #[serde(default)]
    pub owner_public_key: Option<PublicKeyJson>,
    /// The agent's public key, so the owner can rotate to it from a host that
    /// cannot reach the agent's chip. Without it the agent key is opened for
    /// its public half.
    #[serde(default)]
    pub agent_public_key: Option<PublicKeyJson>,
    /// The cold recovery key (docs/RESILIENCE.md), usually
    /// `{"keyfile": "/media/…/recovery.json"}` on a USB drive.
    #[serde(default)]
    pub recovery: Option<KeySpec>,
    /// How long the recovery key waits between a start, which everybody can
    /// see, and the takeover (#557): seconds, or `"none"` for a key that
    /// takes over at once. `owner add-recovery` and `owner replace-recovery`
    /// need it; see [`AgentConfig::recovery_delay`].
    #[serde(default)]
    pub recovery_delay: Option<RecoveryDelay>,
    /// Widens the one bound on a bundler's `preVerificationGas` by this whole
    /// factor, for a chain whose bundlers fold the L1 data fee into that
    /// figure, for the agent's operations only. Absent is 1; see
    /// [`AgentConfig::pre_verification_factor`].
    #[serde(default)]
    pub bundler_pre_verification_factor: Option<u64>,
    /// The fee, in wei per gas, a bundler may ask for the agent's operations
    /// even where twice the node's `maxFeePerGas` is lower: for a chain whose
    /// base fee has fallen far under a bundler's fixed floor (#239). Absent
    /// is no floor; see [`AgentConfig::bundler_fee_floor`].
    #[serde(default)]
    pub bundler_fee_floor_wei: Option<u64>,
    /// `true`: the account is created from the owner's key alone, and its
    /// first mandate is the owner's first root operation (#251, decision 3).
    /// Its address then depends on the owner's key and the deployed contracts
    /// only, whatever its mandates. Absent or `false`: the account is created
    /// with this config's mandate already in it, as before, so that a config
    /// written earlier still derives the same address.
    pub owner_key_only: Option<bool>,
    /// The hybrid experiment (docs/POST_QUANTUM.md; `crate::hybrid`): a
    /// second key the agent signs with beside its P-256 key. With it, the
    /// permission's signer is the deployments file's hybrid signer for the
    /// key's scheme. A build without `hybrid-experimental` refuses it.
    #[serde(default)]
    pub second_key: Option<crate::hybrid::SecondKeySpec>,
    /// The hybrid experiment: the owner's second key. With it, `owner
    /// hybrid` moves the account's root to the deployments file's hybrid
    /// validator for the key's scheme, and once the root is there every
    /// owner operation is signed by both keys.
    #[serde(default)]
    pub owner_second_key: Option<crate::hybrid::SecondKeySpec>,
    /// The hybrid experiment: the recovery key's second key, installed by
    /// `owner hybrid` with the recovery key under the hybrid recovery
    /// validator.
    #[serde(default)]
    pub recovery_second_key: Option<crate::hybrid::SecondKeySpec>,
    pub policy: PolicyConfig,
}

/// Where the config holds a list, `[]` standing for an entry of one. A list
/// anywhere else stands where the config has an object, and serde's derived
/// reader takes a list for an object, its values by position: a token's cap
/// and its budget in whichever order they came, with no name beside either,
/// and `deny_unknown_fields` sees no field in it (#682). A list field added to
/// the config is added here, or every config that uses it is refused.
const LISTS: [&str; 17] = [
    "policy.allow",
    "policy.tokens",
    "policy.tokens[].payees",
    "policy.tokenIds",
    "policy.tokenIds[].payees",
    "policy.venues",
    "policy.venues[].pairs",
    "policy.venues[].functions",
    "policy.venues[].functions[].words",
    "policy.venues[].routes",
    "policy.venues[].providers",
    "policy.venues[].evaluators",
    "policy.venues[].receivers",
    "policy.paymasters",
    "owner.tpm.pcrs",
    "agent.tpm.pcrs",
    "recovery.tpm.pcrs",
];

/// Refuses a list where the config has an object, by its place: `shown` as a
/// reader counts it (`policy.tokens[0]`), `place` as [`LISTS`] writes it.
fn objects_by_name(value: &serde_json::Value, shown: &str, place: &str) -> Result<()> {
    match value {
        serde_json::Value::Array(entries) => {
            if !LISTS.contains(&place) {
                let what = if shown.is_empty() { "the config" } else { shown };
                anyhow::bail!("{what} is a list where the config has an object: each value is written with its name, never by position");
            }
            for (i, entry) in entries.iter().enumerate() {
                objects_by_name(entry, &format!("{shown}[{i}]"), &format!("{place}[]"))?;
            }
        }
        serde_json::Value::Object(fields) => {
            let dot = if shown.is_empty() { "" } else { "." };
            for (name, field) in fields {
                objects_by_name(field, &format!("{shown}{dot}{name}"), &format!("{place}{dot}{name}"))?;
            }
        }
        _ => {}
    }
    Ok(())
}

/// The places of a config where a placeholder still stands, each with the
/// placeholder, counted as a reader counts them (`policy.tokens[0].token is
/// <TOKEN>`). A placeholder is what a starter config writes where its
/// reader's own value goes (`examples/mandates/`, #669): a string that
/// begins with `<` and ends with `>`, which no value of a config does.
fn placeholders_left(value: &serde_json::Value, shown: &str, left: &mut Vec<String>) {
    match value {
        serde_json::Value::Array(entries) => {
            for (i, entry) in entries.iter().enumerate() {
                placeholders_left(entry, &format!("{shown}[{i}]"), left);
            }
        }
        serde_json::Value::Object(fields) => {
            let dot = if shown.is_empty() { "" } else { "." };
            for (name, field) in fields {
                placeholders_left(field, &format!("{shown}{dot}{name}"), left);
            }
        }
        serde_json::Value::String(text) if text.len() > 2 && text.starts_with('<') && text.ends_with('>') => {
            left.push(format!("{shown} is {text}"));
        }
        _ => {}
    }
}

/// The largest `bundlerFeeFloorWei` the CLI takes: 1000 gwei, far above any
/// floor seen, so that a figure written in the wrong unit is refused.
pub const MAX_BUNDLER_FEE_FLOOR_WEI: u64 = 1_000_000_000_000;

/// The largest `bundlerPreVerificationFactor` the CLI takes. With it a
/// bundler may be paid up to this many times the ordinary ceiling for an
/// operation's bytes, from the mandate's budget.
pub const MAX_PRE_VERIFICATION_FACTOR: u64 = 64;

/// `recoveryDelay` as the config writes it: a number of seconds, or `"none"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(untagged, expecting = "recoveryDelay is a number of seconds, or \"none\"")]
pub enum RecoveryDelay {
    Seconds(u64),
    Word(NoDelay),
}

/// The one word `recoveryDelay` takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NoDelay {
    None,
}

impl AgentConfig {
    pub fn load(path: &Path) -> Result<(Self, PathBuf)> {
        let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
        let base = path.parent().map(Path::to_path_buf).unwrap_or_default();
        Ok((Self::parse(&bytes)?, base))
    }

    /// The config from its file's bytes, checked as [`AgentConfig::load`]
    /// checks it. The MCP server keeps the bytes it read at its start and
    /// parses them at each tool call, so the file is read once.
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        // a list where the config has an object is refused first, with its place (#682)
        let raw: serde_json::Value = serde_json::from_slice(bytes).context("parsing agent config")?;
        objects_by_name(&raw, "", "")?;
        // a starter config's placeholder still in its place is refused next, every one named (#669)
        let mut left = Vec::new();
        placeholders_left(&raw, "", &mut left);
        if !left.is_empty() {
            let (places, hold) = if left.len() == 1 { ("one place".to_string(), "holds") } else { (format!("{} places", left.len()), "hold") };
            anyhow::bail!(
                "{places} of the config still {hold} a placeholder for a value: {}. Write each value in its place: the README beside the starter configs (examples/mandates/) says what each one stands for",
                left.join("; ")
            );
        }
        let cfg: Self = serde_json::from_slice(bytes).context("parsing agent config")?;
        // The hybrid experiment is in no regular build, and a seed in the clear is for the
        // test builds alone: a build that takes neither says so at once, on every command
        for second in [&cfg.second_key, &cfg.owner_second_key, &cfg.recovery_second_key].into_iter().flatten() {
            second.allowed()?;
        }
        cfg.check_public_keys()?;
        cfg.check_listed_once()?;
        // a document beside a venue's `appData` is the one that hashes to it (#670)
        for venue in &cfg.policy.venues {
            venue.document()?;
        }
        cfg.totals()?;
        cfg.pre_verification_factor()?;
        cfg.bundler_fee_floor()?;
        cfg.max_fee_per_gas()?;
        cfg.paymasters()?;
        if cfg.recovery_delay.is_some() {
            cfg.recovery_delay()?;
        }
        Ok(cfg)
    }

    /// `recoveryDelay` as `owner add-recovery` installs the key with it: a
    /// delay in seconds, or `None` for a key that takes over at once. Which
    /// of the two an owner gets is theirs to say, so a config without the
    /// field is refused here.
    pub fn recovery_delay(&self) -> Result<Option<u64>> {
        use owner_core::review::{span_text, RECOVERY_DELAYS};
        match self.recovery_delay {
            Some(RecoveryDelay::Word(NoDelay::None)) => Ok(None),
            Some(RecoveryDelay::Seconds(s)) if RECOVERY_DELAYS.contains(&s) => Ok(Some(s)),
            Some(RecoveryDelay::Seconds(s)) => anyhow::bail!(
                "recoveryDelay is {s}: from {} ({}) to {} ({}) seconds, or \"none\"",
                RECOVERY_DELAYS.start(),
                span_text(*RECOVERY_DELAYS.start()),
                RECOVERY_DELAYS.end(),
                span_text(*RECOVERY_DELAYS.end())
            ),
            None => anyhow::bail!(
                "the config has no `recoveryDelay`: write the seconds the recovery key waits before it can take the account over \
                 (\"recoveryDelay\": 259200 is three days, in which you can stop a recovery that is not yours), or \"none\" for a key \
                 that takes over at once (docs/RESILIENCE.md)"
            ),
        }
    }

    /// `policy.paymasters` (#514) as the policy takes them, `(paymaster,
    /// token or zero, price)`, checked as it checks them at install: four at
    /// most, each once, not the zero address or the account; a token with a
    /// price, or neither; the token one of `tokens`, and where it has a
    /// payee list, the paymaster on it, its bill being a payment to it.
    pub fn paymasters(&self) -> Result<Vec<(Address, Address, u128)>> {
        let p = &self.policy;
        if p.paymasters.len() > 4 {
            anyhow::bail!("policy.paymasters names {}: four at most", p.paymasters.len());
        }
        let mut out = Vec::with_capacity(p.paymasters.len());
        for (i, e) in p.paymasters.iter().enumerate() {
            let pm = e.paymaster;
            if pm.is_zero() || Some(pm) == self.account || p.paymasters[..i].iter().any(|o| o.paymaster == pm) {
                anyhow::bail!("policy.paymasters: {pm} is the zero address, the account, or named twice");
            }
            let (token, price) = match (e.token, &e.price) {
                (None, None) => (Address::ZERO, 0u128),
                (Some(token), Some(price)) => {
                    let price: u128 = price.parse().with_context(|| format!("policy.paymasters: the price of {pm}: {price}"))?;
                    if price == 0 || price >= 1 << 88 {
                        anyhow::bail!("policy.paymasters: the price of {pm} is {price}: from 1 to 2^88 - 1 of the token's smallest units per native coin");
                    }
                    let Some(entry) = p.tokens.iter().find(|t| t.token == token) else {
                        anyhow::bail!("policy.paymasters: {pm} bills {token}, which `tokens` does not limit: its bill is charged to that token's limits");
                    };
                    if let Some(Payees::Only(list)) = &entry.payees {
                        if !list.contains(&pm) {
                            anyhow::bail!(
                                "policy.paymasters: {pm} bills {token}, whose payee list does not name it: its bill is a payment to it, so \
                                 the list names it, or the token is paid to nobody (\"none\")"
                            );
                        }
                    }
                    (token, price)
                }
                _ => anyhow::bail!("policy.paymasters: {pm} has a token without a price, or a price without a token; a sponsor has neither"),
            };
            out.push((pm, token, price));
        }
        Ok(out)
    }

    /// `policy.maxFeePerGas` (#514), where the config states it: a whole
    /// number of wei per gas from 1 to 2^64 - 1, as the policy holds it.
    pub fn max_fee_per_gas(&self) -> Result<Option<u64>> {
        let Some(text) = &self.policy.max_fee_per_gas else { return Ok(None) };
        match text.parse::<u64>() {
            Ok(fee) if fee != 0 => Ok(Some(fee)),
            _ => anyhow::bail!(
                "policy.maxFeePerGas is {text:?}: a whole number of wei per gas from 1 to {} (docs/AGENT_CONFIG.md)",
                u64::MAX
            ),
        }
    }

    /// Every public key the file writes is a point of P-256, checked where
    /// the file is read and not where the key is first used, so that a digit
    /// wrong in a pasted key is refused, with the field named, before anything
    /// is read from a chain or derived from the key (#644).
    pub fn check_public_keys(&self) -> Result<()> {
        let owner = self.owner_public_key.as_ref().map(|pk| pk.parse("ownerPublicKey")).transpose()?;
        let agent = self.agent_public_key.as_ref().map(|pk| pk.parse("agentPublicKey")).transpose()?;
        // #647: one key written as both; where the agent's is not written, the derivation of
        // the account compares (`chain::account_material`)
        if owner.is_some() && owner == agent {
            anyhow::bail!("{OWNER_KEY_IS_THE_AGENTS}");
        }
        for (name, spec) in [("owner", Some(&self.owner)), ("agent", Some(&self.agent)), ("recovery", self.recovery.as_ref())] {
            if let Some(KeySpec::Phone { public_key, .. }) = spec {
                public_key.parse(&format!("{name}.publicKey"))?;
            }
        }
        Ok(())
    }

    /// A token or a venue listed twice is refused here. The phone's review
    /// refuses such a mandate and the policy reverts on it, so nothing wrong
    /// could be installed; without this the CLI read the first entry, sent
    /// both, and the mistake showed only at the install (#178).
    pub fn check_listed_once(&self) -> Result<()> {
        let mut tokens = std::collections::BTreeSet::new();
        for t in &self.policy.tokens {
            if !tokens.insert(t.token) {
                anyhow::bail!("policy.tokens lists {} twice: one entry per token", t.token);
            }
        }
        let mut venues = std::collections::BTreeSet::new();
        for v in &self.policy.venues {
            if !venues.insert(v.decoder) {
                anyhow::bail!("policy.venues lists the decoder {} twice: one entry per venue", v.decoder);
            }
        }
        Ok(())
    }

    /// `bundlerPreVerificationFactor`, 1 when the file does not set it.
    /// Refused outside 1..=[`MAX_PRE_VERIFICATION_FACTOR`]: zero would refuse
    /// every operation, and there is no fraction, since a factor below 1
    /// would only tighten a bound that honest bundlers already sit near.
    pub fn pre_verification_factor(&self) -> Result<u128> {
        match self.bundler_pre_verification_factor {
            None => Ok(1),
            Some(f) if (1..=MAX_PRE_VERIFICATION_FACTOR).contains(&f) => Ok(u128::from(f)),
            Some(f) => anyhow::bail!(
                "bundlerPreVerificationFactor is {f}: it is a whole number from 1 to {MAX_PRE_VERIFICATION_FACTOR} \
                 (docs/AGENT_CONFIG.md)"
            ),
        }
    }

    /// `bundlerFeeFloorWei`, 0 when the file does not set it. Refused at 0,
    /// which would allow nothing, and above [`MAX_BUNDLER_FEE_FLOOR_WEI`].
    pub fn bundler_fee_floor(&self) -> Result<u128> {
        match self.bundler_fee_floor_wei {
            None => Ok(0),
            Some(f) if (1..=MAX_BUNDLER_FEE_FLOOR_WEI).contains(&f) => Ok(u128::from(f)),
            Some(f) => anyhow::bail!(
                "bundlerFeeFloorWei is {f}: it is a whole number of wei per gas from 1 to {MAX_BUNDLER_FEE_FLOOR_WEI} \
                 (1000 gwei) (docs/AGENT_CONFIG.md)"
            ),
        }
    }

    pub fn load_deployments(&self, base: &Path) -> Result<Deployments> {
        let path = base.join(&self.deployments);
        let bytes = std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
        let mut dep: Deployments = serde_json::from_slice(&bytes).context("parsing deployments")?;
        dep.check_superseded()?;
        // the marks of withdrawn modules (#316): this build's for the chain, and the file's own
        let text = std::str::from_utf8(&bytes).context("parsing deployments")?;
        dep.withdrawn = owner_core::facts::withdrawn_with(owner_core::facts::for_chain(dep.chain_id).withdrawn, text)
            .map_err(anyhow::Error::msg)?;
        // said at every command that reads the file, whatever the command then does
        for (what, module) in self.modules_named(&dep) {
            if let Some(why) = dep.withdrawn.get(&module) {
                eprintln!("{}", withdrawn_notice(what, module, why));
            }
        }
        Ok(dep)
    }

    /// The modules a mandate from this config is installed with, as the
    /// deployments file and the config name them: the policy, the signer and
    /// each venue's decoder. The shape judge is known once the chain is read
    /// (`Session`).
    pub fn modules_named(&self, dep: &Deployments) -> Vec<(&'static str, Address)> {
        #[cfg(not(feature = "hybrid-experimental"))]
        let signer = dep.p256_signer;
        // a config with a second key whose signer the file does not name is refused where the permission is built
        #[cfg(feature = "hybrid-experimental")]
        let signer = self.signer_module(dep).unwrap_or(dep.p256_signer);
        let mut modules = vec![("policy module", dep.agent_policy), ("signer module", signer)];
        modules.extend(self.policy.venues.iter().map(|v| ("venue decoder", v.decoder)));
        modules
    }

    /// The signer module of this config's permission: `P256Signer`, or with
    /// a `secondKey` the hybrid signer the deployments file names for the
    /// key's scheme.
    #[cfg(feature = "hybrid-experimental")]
    pub fn signer_module(&self, dep: &Deployments) -> Result<Address> {
        let Some(second) = &self.second_key else { return Ok(dep.p256_signer) };
        let key = second.scheme.signer_key();
        dep.other
            .get(key)
            .and_then(|v| v.as_str())
            .and_then(|s| s.parse().ok())
            .with_context(|| format!("the config names a `secondKey`, and the deployments file names no `{key}`: the hybrid's signer module is deployed on no network yet (experimental/hybrid)"))
    }

    /// The hybrid experiment's owner validator for the config's owner second
    /// key: `None` without one.
    #[cfg(feature = "hybrid-experimental")]
    pub fn hybrid_validator(&self, dep: &Deployments) -> Result<Option<Address>> {
        self.owner_second_key.as_ref().map(|k| deployed(dep, k.scheme.validator_key())).transpose()
    }

    /// The same for the recovery's second key.
    #[cfg(feature = "hybrid-experimental")]
    pub fn hybrid_recovery_validator(&self, dep: &Deployments) -> Result<Option<Address>> {
        self.recovery_second_key.as_ref().map(|k| deployed(dep, k.scheme.recovery_validator_key())).transpose()
    }

    pub fn permission_id(&self) -> Result<PermissionId> {
        let raw = hex::decode(self.permission_id.trim_start_matches("0x")).context("permissionId")?;
        let arr: [u8; 4] = raw
            .as_slice()
            .try_into()
            .map_err(|_| anyhow::anyhow!("permissionId must be 4 bytes"))?;
        Ok(PermissionId::from(arr))
    }

    /// Hex number (`0x0`, `0x1`, …), right-aligned into 32 bytes.
    /// Whether the account is created from the owner's key alone (`ownerKeyOnly`).
    pub fn owner_key_only(&self) -> bool {
        self.owner_key_only.unwrap_or(false)
    }

    pub fn salt(&self) -> Result<B256> {
        match &self.salt {
            None => Ok(B256::ZERO),
            Some(s) => {
                let n = U256::from_str_radix(s.trim_start_matches("0x"), 16)
                    .with_context(|| format!("salt: {s}"))?;
                Ok(B256::from(n.to_be_bytes::<32>()))
            }
        }
    }

    /// The documents behind the venues' `appData` (#670), for the phone: it
    /// finds each by the hash a venue's config pins.
    pub fn app_data_documents(&self) -> Vec<String> {
        self.policy.venues.iter().filter_map(|v| v.document().ok().flatten().map(str::to_string)).collect()
    }

    /// The period and the venues as the policy takes them. `codes` holds
    /// each decoder's code hash, read from the chain by the caller.
    pub fn trading(&self, codes: &std::collections::HashMap<Address, alloy::primitives::B256>) -> Result<owner_core::kernel::Trading> {
        if self.policy.period == 0 && !self.policy.venues.is_empty() {
            anyhow::bail!(
                "the config names venues and no budget period (`policy.period`): the policy refuses such a mandate. \
                 An order's charge is not given back, so the period is what returns an unfilled order's part of the budget"
            );
        }
        let venues = self
            .policy
            .venues
            .iter()
            .map(|v| -> Result<_> {
                let code = *codes.get(&v.decoder).with_context(|| format!("no code hash read for the venue decoder {}", v.decoder))?;
                Ok((v.decoder, code, alloy::primitives::keccak256(v.config()?)))
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(owner_core::kernel::Trading { period: self.policy.period, venues, ids: self.token_ids()? })
    }

    /// Whether the mandate lists a Safe transaction or a batch, which the
    /// policy admits only with the shape judge that reads it pinned (#251).
    pub fn allows_safe(&self) -> bool {
        self.policy.allow.iter().any(|e| {
            // with or without `0x`, as the allow-list itself is read
            let s = e.selector.to_ascii_lowercase();
            let s = s.trim_start_matches("0x");
            s == "6a761202" || s == "8d80ff0a"
        })
    }

    /// The limits per token id as the policy takes them: `(contract, id,
    /// maxPerOp, budget)`.
    pub fn token_ids(&self) -> Result<Vec<(Address, U256, u128, u128)>> {
        self.policy
            .token_ids
            .iter()
            .map(|t| -> Result<_> {
                let id: U256 = t.id.parse().with_context(|| format!("tokenIds.id: {}", t.id))?;
                Ok((t.token, id, t.max_per_op.parse().context("tokenIds.maxPerOp")?, t.budget.parse().context("tokenIds.budget")?))
            })
            .collect()
    }

    /// The mandate's totals over its life (#470), checked as the policy
    /// checks them at install, so that a mistake is said when the file is
    /// read and not by a failed install: a total needs a period (without one
    /// a budget is for the whole life, a total already), is not 0 (0 is
    /// none: leave the field out) and is at least its budget (a smaller
    /// budget is the way to say less). A token's or an id's total is a field
    /// of its limit's entry, so it never lacks its limit.
    pub fn totals(&self) -> Result<owner_core::kernel::Totals> {
        let p = &self.policy;
        let check = |what: &str, total: &Option<String>, budget: &str| -> Result<u128> {
            let Some(total) = total else { return Ok(0) };
            let total: u128 = total.parse().with_context(|| format!("{what}: {total}"))?;
            let budget: u128 = budget.parse().with_context(|| format!("the budget beside {what}: {budget}"))?;
            if total == 0 {
                anyhow::bail!("{what} is 0: a total of 0 is none, and the policy refuses it; leave the field out");
            }
            if p.period == 0 {
                anyhow::bail!(
                    "{what} is set and policy.period is not: without a period a budget is for the mandate's whole life, a total already, \
                     and the policy refuses a total without one"
                );
            }
            if total < budget {
                anyhow::bail!("{what} is {total}, below its budget of {budget}: a total is at least one budget, and a smaller budget is the way to say less");
            }
            Ok(total)
        };
        let mut totals = owner_core::kernel::Totals { native: check("policy.total", &p.total, &p.budget)?, ..Default::default() };
        for t in &p.tokens {
            let total = check(&format!("the total of the token {}", t.token), &t.total, &t.budget)?;
            if total != 0 {
                totals.tokens.push((t.token, total));
            }
        }
        for t in &p.token_ids {
            let total = check(&format!("the total of {} id {}", t.token, t.id), &t.total, &t.budget)?;
            if total != 0 {
                totals.ids.push((t.token, t.id.parse().with_context(|| format!("tokenIds.id: {}", t.id))?, total));
            }
        }
        Ok(totals)
    }

    /// The venues' configs, for the phone: the mandate carries their hashes.
    pub fn venue_configs(&self) -> Result<Vec<alloy::primitives::Bytes>> {
        self.policy.venues.iter().map(|v| v.config()).collect()
    }

    /// The token budget the config gives `token`, if it limits it.
    pub fn token_budget(&self, token: Address) -> Result<Option<U256>> {
        self.policy.tokens.iter().find(|t| t.token == token).map(|t| t.budget.parse::<U256>().context("tokens.budget")).transpose()
    }

    /// Tokens whose x402 payments this mandate allows.
    pub fn x402_tokens(&self) -> Vec<Address> {
        self.policy.tokens.iter().filter(|t| t.x402).map(|t| t.token).collect()
    }

    /// The mandate as install parameters. `domains` holds the EIP-712 domain
    /// separators of the `x402` tokens (read from the chain by the caller).
    pub fn policy_params(&self, domains: &std::collections::HashMap<Address, alloy::primitives::B256>) -> Result<PolicyParams> {
        let mut targets = Vec::with_capacity(self.policy.allow.len());
        let mut selectors = Vec::with_capacity(self.policy.allow.len());
        for entry in &self.policy.allow {
            let raw = hex::decode(entry.selector.trim_start_matches("0x")).context("selector")?;
            let arr: [u8; 4] = raw
                .as_slice()
                .try_into()
                .map_err(|_| anyhow::anyhow!("selector must be 4 bytes: {}", entry.selector))?;
            targets.push(entry.target);
            selectors.push(FixedBytes::from(arr));
        }
        Ok(PolicyParams {
            targets,
            selectors,
            max_value_per_op: self.policy.max_value_per_op.parse().context("maxValuePerOp")?,
            budget: self.policy.budget.parse().context("budget")?,
            valid_until: self.policy.valid_until,
            valid_after: self.policy.valid_after,
            tokens: self
                .policy
                .tokens
                .iter()
                .map(|t| -> Result<(Address, u128, u128, alloy::primitives::B256)> {
                    let domain = if t.x402 {
                        *domains.get(&t.token).with_context(|| format!("no domain separator read for x402 token {}", t.token))?
                    } else {
                        alloy::primitives::B256::ZERO
                    };
                    Ok((
                        t.token,
                        t.max_per_op.parse().context("tokens.maxPerOp")?,
                        t.budget.parse().context("tokens.budget")?,
                        domain,
                    ))
                })
                .collect::<Result<_>>()?,
            payees: self.payees()?,
        })
    }

    /// The tokens bound to a payee list, as the policy takes them; then the
    /// ids, each under its `id_asset` (#514).
    pub fn payees(&self) -> Result<Vec<(Address, Vec<Address>)>> {
        let check = |what: String, list: &Vec<Address>| -> Result<()> {
            if list.is_empty() {
                anyhow::bail!("{what}: its payee list is empty; name the payees, or write \"payees\": \"none\" for one paid to nobody");
            }
            for (i, payee) in list.iter().enumerate() {
                if payee.is_zero() || list[..i].contains(payee) {
                    anyhow::bail!("{what}: its payee list has the zero address or {payee} twice");
                }
            }
            Ok(())
        };
        let mut lists = Vec::new();
        for t in &self.policy.tokens {
            let Some(Payees::Only(list)) = &t.payees else { continue };
            check(format!("tokens: {}", t.token), list)?;
            lists.push((t.token, list.clone()));
        }
        for t in &self.policy.token_ids {
            let Some(Payees::Only(list)) = &t.payees else { continue };
            check(format!("tokenIds: {} id {}", t.token, t.id), list)?;
            let id: U256 = t.id.parse().with_context(|| format!("tokenIds.id: {}", t.id))?;
            lists.push((owner_core::kernel::id_asset(t.token, id), list.clone()));
        }
        Ok(lists)
    }

    /// Before a mandate is installed or rotated to: every token in it says
    /// who may be paid, as a list or as `"none"` (#514). A cap without that
    /// reads as a bound and is not one, and `"anyone"` lets the agent pick
    /// the recipient, which no new mandate may say: one installed so before
    /// keeps working on chain until it is rotated. `"none"` is installed as
    /// the policy's token without a payee list, so it holds only while the
    /// agent names no recipient of the token: no `transfer` or
    /// `transferFrom` of it on the allow-list and no x402 in it. Its
    /// `approve` may stay: the policy has the agent withdraw an allowance in
    /// the operation that gives it, so only what that operation calls can
    /// take the token.
    pub fn check_payees_stated(&self) -> Result<()> {
        // An allow entry's selector among `list`. The functions that name a recipient are the
        // one list `permission show` and `permission review` read too (`chain::TRANSFERS`,
        // `chain::ID_TRANSFERS`): a copy here could fall behind it (#605)
        let among = |selector: &str, list: &[[u8; 4]]| {
            hex::decode(selector.trim_start_matches("0x")).is_ok_and(|s| list.iter().any(|l| l.as_slice() == s.as_slice()))
        };
        for t in &self.policy.tokens {
            match &t.payees {
                Some(Payees::Only(_)) => {}
                Some(Payees::Word(PayeeWord::None)) => {
                    if let Some(a) = self.policy.allow.iter().find(|a| a.target == t.token && among(&a.selector, &crate::chain::TRANSFERS)) {
                        anyhow::bail!(
                            "tokens: {} is paid to nobody (\"payees\": \"none\"), and `allow` lists {} on it, a transfer whose recipient the \
                             agent would name; remove the entry, or give the token a payee list (\"payees\": [\"<address>\", …])",
                            t.token,
                            a.selector
                        );
                    }
                    if t.x402 {
                        anyhow::bail!(
                            "tokens: {} is paid to nobody (\"payees\": \"none\") and pays x402 (\"x402\": true), whose seller the server \
                             names; give the token the list of the sellers it may pay (\"payees\": [\"<address>\", …]), or leave x402 out",
                            t.token
                        );
                    }
                }
                Some(Payees::Word(PayeeWord::Anyone)) => anyhow::bail!(
                    "tokens: {} says \"payees\": \"anyone\", under which the agent picks who is paid, and no new mandate says so (#514). {}",
                    t.token,
                    payee_forms(t.token)
                ),
                None => anyhow::bail!(
                    "tokens: {} has limits but does not say who may be paid; a token without `payees` was open before #514, and is \
                     not read as \"none\". {}",
                    t.token,
                    payee_forms(t.token)
                ),
            }
        }
        // The same for an id (#514): a list, or "none" with neither of ERC-6909's
        // `transfer` and `transferFrom` of its contract on the allow-list
        for t in &self.policy.token_ids {
            let what = format!("{} id {}", t.token, t.id);
            match &t.payees {
                Some(Payees::Only(_)) => {}
                Some(Payees::Word(PayeeWord::None)) => {
                    if let Some(a) = self.policy.allow.iter().find(|a| a.target == t.token && among(&a.selector, &crate::chain::ID_TRANSFERS)) {
                        anyhow::bail!(
                            "tokenIds: {what} is paid to nobody (\"payees\": \"none\"), and `allow` lists {} on its contract, a transfer \
                             whose receiver the agent would name; remove the entry, or give the id a payee list (\"payees\": [\"<address>\", …])",
                            a.selector
                        );
                    }
                }
                Some(Payees::Word(PayeeWord::Anyone)) | None => anyhow::bail!(
                    "tokenIds: {what} does not say who it may be paid to: an id is paid to a list or to nobody, as a token is (#514). Give \
                     it \"payees\": [\"<address>\", …], the only addresses its transfer and transferFrom may pay and its approve name, or \
                     \"payees\": \"none\", with neither transfer of its contract on the allow-list"
                ),
            }
        }
        // transfer, approve, increaseAllowance, transferFrom: what a token's
        // limits and payee list are checked on. Anything else on that token
        // would pass neither, and AgentPolicy refuses the mandate at install.
        const METERED: [&str; 4] = ["a9059cbb", "095ea7b3", "39509351", "23b872dd"];
        // ERC-777's authorizeOperator: AgentPolicy refuses a mandate that lists it
        if let Some(a) = self.policy.allow.iter().find(|a| a.selector.trim_start_matches("0x").eq_ignore_ascii_case("959b8c3f")) {
            anyhow::bail!(
                "allow: {} {} is refused: authorizeOperator (ERC-777) makes an address the operator of all the account's tokens there, \
                 and nothing makes the agent withdraw it; AgentPolicy refuses the mandate at install. If the grant is needed, it is the owner's to make",
                a.target,
                a.selector
            );
        }
        // and the mirror: one of the four on a target with no limit here is
        // refused at every operation, and AgentPolicy refuses it at install (#175)
        if let Some(a) = self.policy.allow.iter().find(|a| {
            METERED.contains(&a.selector.trim_start_matches("0x").to_lowercase().as_str())
                && !self.policy.tokens.iter().any(|t| t.token == a.target)
        }) {
            anyhow::bail!(
                "allow: {} {} is refused: transfer, transferFrom, approve and increaseAllowance are checked against a token's limits, and {} has none in `tokens`; add its limits, or remove the entry",
                a.target,
                a.selector,
                a.target
            );
        }
        // The same for an ERC-6909 contract with limits per id (#186), and its
        // transfer, transferFrom and approve
        const ID_METERED: [&str; 3] = ["095bcdb6", "fe99049a", "426a8493"];
        let ids = self.token_ids()?;
        for (i, id) in ids.iter().enumerate() {
            if id.0.is_zero() || ids.iter().take(i).any(|other| (other.0, other.1) == (id.0, id.1)) {
                anyhow::bail!("tokenIds: {} id {} is listed twice, or its contract is the zero address", id.0, id.1);
            }
            if self.policy.tokens.iter().any(|t| t.token == id.0) {
                anyhow::bail!("tokenIds: {} also has limits in `tokens`; a contract has a token limit or limits per id, not both", id.0);
            }
        }
        for a in self.policy.allow.iter() {
            let has_ids = ids.iter().any(|id| id.0 == a.target);
            let metered = ID_METERED.contains(&a.selector.trim_start_matches("0x").to_lowercase().as_str());
            if has_ids && !metered {
                anyhow::bail!(
                    "allow: {} {} is refused: {} has limits per id in `tokenIds`, and such a contract is callable only through ERC-6909's transfer, transferFrom and approve — \
                     anything else (setOperator among them) would move its tokens past the limits; AgentPolicy refuses the mandate at install",
                    a.target,
                    a.selector,
                    a.target
                );
            }
            if !has_ids && metered {
                anyhow::bail!(
                    "allow: {} {} is refused: ERC-6909's transfer, transferFrom and approve are checked against a limit per token id, and {} has none in `tokenIds`; \
                     add its limits, or remove the entry",
                    a.target,
                    a.selector,
                    a.target
                );
            }
        }
        for t in self.policy.tokens.iter() {
            if let Some(a) = self.policy.allow.iter().find(|a| {
                a.target == t.token && !METERED.contains(&a.selector.trim_start_matches("0x").to_lowercase().as_str())
            }) {
                anyhow::bail!(
                    "allow: {} {} is refused: {} has limits in `tokens`, and such a token is callable only through transfer, transferFrom, approve and increaseAllowance — through any other function it would move past its limits. Remove the entry",
                    a.target,
                    a.selector,
                    t.token
                );
            }
        }
        Ok(())
    }
}

/// The two forms a token's `payees` may take, and how a mandate installed
/// open is closed: what a refusal of `"anyone"` or of a missing field says.
fn payee_forms(token: Address) -> String {
    format!(
        "Give it \"payees\": [\"<address>\", …], the only addresses it may be transferred to, approved for or paid by x402, \
         or \"payees\": \"none\", paid to nobody: a venue may charge it, and the agent can neither transfer it nor pay x402 in \
         it. A mandate installed open stays so on chain until it is rotated: `permission review --out <file> \
         --close-payees` writes its config with the addresses the agent paid as the list, and `permission rotate --old-id <id> \
         {brakes} --add-payee {token} <address>` closes it to one",
        brakes = crate::chain::ROTATE_BRAKES
    )
}

/// `permission rotate --add-payee` (#514): the config's text with `payee`
/// added to `token`'s payee list, the rest as it was. A token the mandate
/// does not limit, or one paid to nobody, is refused: a payee there would
/// need a transfer of the token or x402 beside it, a new mandate's terms
/// rather than one more payee. An open token (`"anyone"`, or no field)
/// is closed to the one address.
pub fn with_payee(text: &[u8], token: Address, payee: Address) -> Result<Vec<u8>> {
    let cfg = AgentConfig::parse(text)?;
    if payee.is_zero() {
        anyhow::bail!("--add-payee: the zero address is no payee");
    }
    let Some(entry) = cfg.policy.tokens.iter().find(|t| t.token == token) else {
        anyhow::bail!("--add-payee: the mandate does not limit {token} (no entry in `policy.tokens`), so it has no payee list to add to");
    };
    let list = match &entry.payees {
        Some(Payees::Word(PayeeWord::None)) => anyhow::bail!(
            "--add-payee: {token} is paid to nobody (\"payees\": \"none\"); a payee there needs a transfer of the token or x402 in \
             the mandate as well: write the new terms in the config and rotate to it"
        ),
        Some(Payees::Only(list)) if list.contains(&payee) => {
            anyhow::bail!("--add-payee: {payee} is on the payee list of {token} already; nothing to rotate")
        }
        Some(Payees::Only(list)) => list.iter().chain([&payee]).map(|a| serde_json::Value::String(a.to_string())).collect(),
        Some(Payees::Word(PayeeWord::Anyone)) | None => vec![serde_json::Value::String(payee.to_string())],
    };
    let mut v: serde_json::Value = serde_json::from_slice(text).context("parsing agent config")?;
    let tokens = v.pointer_mut("/policy/tokens").and_then(serde_json::Value::as_array_mut).context("the config has no `policy.tokens`")?;
    let entry = tokens
        .iter_mut()
        .find(|e| e.get("token").and_then(serde_json::Value::as_str).and_then(|s| s.parse::<Address>().ok()) == Some(token))
        .context("the token's entry in `policy.tokens`")?;
    entry["payees"] = serde_json::Value::Array(list);
    let mut out = serde_json::to_vec_pretty(&v)?;
    out.push(b'\n');
    Ok(out)
}

/// One entry of `permission rotate --add-payees <file>` (#668). A `name` is
/// the file's word for the payee: it is shown to the owner as such and
/// checked against nothing.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewPayee {
    pub token: Address,
    pub payee: Address,
    #[serde(default)]
    pub name: Option<String>,
}

/// JSON in which no object gives a name twice. `serde_json` takes the last of
/// two and says nothing, and another reader may take the first: what such a
/// document says depends on who reads it (#783).
pub(crate) fn json_once(text: &[u8]) -> Result<serde_json::Value> {
    use serde::de::{Error, MapAccess, SeqAccess, Visitor};
    struct Once;
    impl<'de> Deserialize<'de> for Once {
        fn deserialize<D: serde::Deserializer<'de>>(from: D) -> std::result::Result<Self, D::Error> {
            from.deserialize_any(Once)
        }
    }
    impl<'de> Visitor<'de> for Once {
        type Value = Once;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("a JSON value")
        }
        fn visit_unit<E: Error>(self) -> std::result::Result<Once, E> {
            Ok(Once)
        }
        fn visit_bool<E: Error>(self, _: bool) -> std::result::Result<Once, E> {
            Ok(Once)
        }
        fn visit_i64<E: Error>(self, _: i64) -> std::result::Result<Once, E> {
            Ok(Once)
        }
        fn visit_u64<E: Error>(self, _: u64) -> std::result::Result<Once, E> {
            Ok(Once)
        }
        fn visit_f64<E: Error>(self, _: f64) -> std::result::Result<Once, E> {
            Ok(Once)
        }
        fn visit_str<E: Error>(self, _: &str) -> std::result::Result<Once, E> {
            Ok(Once)
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut list: A) -> std::result::Result<Once, A::Error> {
            while list.next_element::<Once>()?.is_some() {}
            Ok(Once)
        }
        fn visit_map<A: MapAccess<'de>>(self, mut object: A) -> std::result::Result<Once, A::Error> {
            let mut names = std::collections::HashSet::new();
            while let Some((name, _)) = object.next_entry::<String, Once>()? {
                if let Some(twice) = names.replace(name) {
                    return Err(A::Error::custom(format!("the name {twice:?} is given twice in one object")));
                }
            }
            Ok(Once)
        }
    }
    serde_json::from_slice::<Once>(text)?;
    Ok(serde_json::from_slice(text)?)
}

/// The entries of an `--add-payees` file: a JSON list of
/// `{"token": …, "payee": …, "name": …}`, the name optional. Anything else
/// is refused whole: a file half read would add half of what its owner
/// reviewed. An entry names its fields: a bare list of values, which the
/// derived reader would take by position, is refused, since nothing in it
/// says which address is the token.
pub fn new_payees(text: &[u8]) -> Result<Vec<NewPayee>> {
    const FORM: &str = "not a JSON list of {\"token\": \"0x…\", \"payee\": \"0x…\", \"name\": \"…\"} (the name may be left out)";
    let entries: Vec<serde_json::Value> = json_once(text).and_then(|list| Ok(serde_json::from_value(list)?)).context(FORM)?;
    if entries.is_empty() {
        anyhow::bail!("the list is empty: it names no payee to add");
    }
    entries
        .into_iter()
        .enumerate()
        .map(|(i, entry)| {
            if !entry.is_object() {
                anyhow::bail!("entry {i} is {entry}: {FORM}");
            }
            serde_json::from_value(entry).with_context(|| format!("entry {i}: {FORM}"))
        })
        .collect()
}

/// `permission rotate` with several payees (#668): `--add-payee` given more
/// than once, the entries of `--add-payees`, or both. Each is added as one
/// is (`with_payee`), with the same refusals, in the order given, so that
/// the whole list is one rotation and one approval of the owner's. A token
/// and address named twice among them is refused: one of the two lines is
/// a mistake, and which one is the owner's to say.
pub fn with_payees(text: &[u8], add: &[(Address, Address)]) -> Result<Vec<u8>> {
    let mut out = text.to_vec();
    for (i, (token, payee)) in add.iter().enumerate() {
        if add.iter().take(i).any(|earlier| earlier == &(*token, *payee)) {
            anyhow::bail!("--add-payee: {payee} is named twice for {token}; nothing was rotated");
        }
        out = with_payee(&out, *token, *payee)?;
    }
    Ok(out)
}

pub fn parse_hex_u32(s: &str) -> Result<u32> {
    u32::from_str_radix(s.trim_start_matches("0x"), 16).with_context(|| format!("bad u32 hex: {s}"))
}

pub fn parse32(s: &str) -> Result<[u8; 32]> {
    let raw = hex::decode(s.trim_start_matches("0x")).context("bad hex")?;
    raw.as_slice()
        .try_into()
        .map_err(|_| anyhow::anyhow!("expected 32 bytes, got {}", raw.len()))
}

/// Read a TPM key's authValue secret (`authFile`, `--auth-file`). On Unix a
/// file that group or others may use is refused: the owner key behind it is
/// out of the agent's reach only while root alone reads it (docs/KEY_POLICY.md
/// rule 3, mode 0600).
#[cfg_attr(not(feature = "tpm"), allow(dead_code))] // its callers are the TPM backend's
pub fn read_auth_file(path: &Path) -> Result<Vec<u8>> {
    use std::io::Read;
    let mut file = std::fs::File::open(path).with_context(|| format!("reading {}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = file.metadata().with_context(|| format!("reading {}", path.display()))?.permissions().mode() & 0o777;
        if mode & 0o077 != 0 {
            anyhow::bail!(
                "{} has mode {mode:03o}: an auth file must be readable by its owner only (docs/KEY_POLICY.md rule 3); \
                 run `chmod 600 {}`",
                path.display(),
                path.display()
            );
        }
    }
    let mut secret = Vec::new();
    file.read_to_end(&mut secret).with_context(|| format!("reading {}", path.display()))?;
    Ok(secret)
}

/// The config with payees added, in the place of the one a rotation read as
/// `was`. A file that says something else by now was edited while the owner
/// signed, and is left as it is (#785).
pub fn rewrite_config(path: &Path, was: &[u8], now: &[u8]) -> Result<()> {
    // the file itself, where the path is a link to it
    let file = path.canonicalize().with_context(|| format!("finding {}", path.display()))?;
    if std::fs::read(&file).with_context(|| format!("reading {}", path.display()))? != was {
        anyhow::bail!("{} was changed while the rotation ran, and is not written over", path.display());
    }
    let permissions = std::fs::metadata(&file).with_context(|| format!("reading {}", path.display()))?.permissions();
    put_in_place(&file, now, Some(permissions))
}

/// Writes a file whole beside `path` and puts it in its place, so that a run
/// cut short leaves what was there. Readable by its owner only, on Unix,
/// where no `permissions` are given.
pub fn put_in_place(path: &Path, bytes: &[u8], permissions: Option<std::fs::Permissions>) -> Result<()> {
    use std::io::Write;
    let fresh = path.with_extension("json.new");
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let written = (|| -> std::io::Result<()> {
        let mut file = options.open(&fresh)?;
        file.write_all(bytes)?;
        if let Some(permissions) = permissions {
            file.set_permissions(permissions)?;
        }
        file.sync_all()?;
        std::fs::rename(&fresh, path)
    })();
    written.with_context(|| format!("writing {}", path.display()))
}

/// Write a record that names a device (an enrollment, an attestation
/// certificate with its serial number) readable by its owner only: mode 0600
/// on Unix, a file already there included.
pub fn write_private(path: &Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write;
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(path).with_context(|| format!("writing {}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // the mode above applies to a new file only
        file.set_permissions(std::fs::Permissions::from_mode(0o600)).with_context(|| format!("writing {}", path.display()))?;
    }
    file.write_all(bytes).with_context(|| format!("writing {}", path.display()))
}

/// Open the signer a [`KeySpec`] points at, for `role`. The TPM variant needs
/// the `tpm` feature. A software key is refused in every role unless the
/// build opted into `insecure-software-keys` (tests only).
pub fn open_signer(spec: &KeySpec, role: Role) -> Result<Box<dyn HardwareSigner>> {
    match spec {
        KeySpec::Tpm(key) => {
            #[cfg(feature = "tpm")]
            {
                use hw_signer::tpm::TpmSigner;
                Ok(match key {
                    TpmKey::Handle(handle) => Box::new(TpmSigner::open_persistent(parse_hex_u32(handle)?)?),
                    TpmKey::Sealed { handle, pcrs } => {
                        Box::new(TpmSigner::open_persistent_sealed(parse_hex_u32(handle)?, pcrs)?)
                    }
                    TpmKey::Protected { handle, auth_file } => {
                        let secret = read_auth_file(auth_file).with_context(|| {
                            format!("the authValue secret {} (owner operations run as root)", auth_file.display())
                        })?;
                        Box::new(TpmSigner::open_persistent_protected(parse_hex_u32(handle)?, &secret)?)
                    }
                })
            }
            #[cfg(not(feature = "tpm"))]
            {
                anyhow::bail!("key {key:?} is a TPM key but this build has no `tpm` feature")
            }
        }
        KeySpec::SecureEnclave(label) => {
            #[cfg(all(feature = "secure-enclave", target_os = "macos"))]
            {
                Ok(Box::new(hw_signer::secure_enclave::SecureEnclaveSigner::open(label)?))
            }
            #[cfg(not(all(feature = "secure-enclave", target_os = "macos")))]
            {
                anyhow::bail!("key {label} is a Secure Enclave key: needs macOS and `--features secure-enclave`")
            }
        }
        KeySpec::WindowsTpm(name) => {
            #[cfg(all(feature = "windows-tpm", target_os = "windows"))]
            {
                Ok(Box::new(hw_signer::windows_tpm::CngSigner::open(name)?))
            }
            #[cfg(not(all(feature = "windows-tpm", target_os = "windows")))]
            {
                anyhow::bail!("key {name} is a Windows TPM key: needs Windows and `--features windows-tpm`")
            }
        }
        KeySpec::Tropic01 { port, slot } => {
            #[cfg(feature = "tropic01")]
            {
                Ok(Box::new(hw_signer::tropic01::Tropic01Signer::open(port, *slot)?))
            }
            #[cfg(not(feature = "tropic01"))]
            {
                anyhow::bail!("key in TROPIC01 slot {slot} on {port}: needs `--features tropic01`")
            }
        }
        KeySpec::YubiKey { slot, serial } => {
            #[cfg(feature = "yubikey")]
            {
                Ok(Box::new(open_yubikey(*serial, slot, role, true)?))
            }
            #[cfg(not(feature = "yubikey"))]
            {
                let _ = serial;
                anyhow::bail!("key in YubiKey PIV slot {slot}: needs `--features yubikey`")
            }
        }
        KeySpec::Phone { label, public_key, fingerprint, .. } => {
            if role != Role::Owner {
                anyhow::bail!(
                    "phone key {label:?}: a phone signs only owner operations (a human confirms each one); \
                     it cannot be the agent key, and recovery on a phone is not supported yet"
                );
            }
            let pk = public_key.parse("owner.publicKey")?;
            let actual = owner_core::fingerprint::fingerprint(&pk);
            if !fingerprint.eq_ignore_ascii_case(&actual) {
                anyhow::bail!(
                    "phone key {label:?}: the config's fingerprint {fingerprint} is not the fingerprint of its publicKey ({actual}); \
                     the key the phone showed at enrollment and the key in this file differ — fix the config before anything is signed"
                );
            }
            Ok(Box::new(crate::phone::PhoneSigner::new(label.clone(), pk)))
        }
        KeySpec::Keyfile(path) => {
            if role == Role::Agent {
                anyhow::bail!(
                    "refusing a key file for the agent: an encrypted file is allowed for the owner and \
                     recovery keys only (docs/KEY_POLICY.md rule 5)"
                );
            }
            eprintln!("opening the key file {} (decrypted in memory for this operation only)", path.display());
            let passphrase = crate::keyfile::prompt(false)?;
            Ok(Box::new(crate::keyfile::open(path, passphrase.as_bytes())?))
        }
        KeySpec::Software(hex) => {
            // A test build (`insecure-software-keys`, never a release) may use
            // software keys in every role -- the integration tests drive owner
            // and recovery operations on a local chain. Any other build refuses.
            #[cfg(feature = "insecure-software-keys")]
            {
                eprintln!("WARNING: using a software {role:?} key — insecure, tests only");
                Ok(Box::new(SoftwareSigner::from_bytes(&parse32(hex)?)?))
            }
            #[cfg(not(feature = "insecure-software-keys"))]
            {
                let _ = hex;
                if role != Role::Agent {
                    anyhow::bail!("refusing a software {role:?} key: the root of the account would be a plaintext file");
                }
                anyhow::bail!(
                    "refusing a software agent key: a plaintext key file defeats the hardware \
                     (tests only: build with --features insecure-software-keys)"
                )
            }
        }
    }
}

/// Open a YubiKey PIV slot for `role`. An agent key signs unattended, so a
/// slot whose policy needs a PIN or a touch is refused for that role. With
/// `ask_pin`, the PIN is prompted when the slot's policy needs one; without,
/// the signer can show its public key but not sign.
#[cfg(feature = "yubikey")]
pub fn open_yubikey(
    serial: Option<u32>,
    slot: &str,
    role: Role,
    ask_pin: bool,
) -> Result<hw_signer::yubikey_piv::YubiKeyPivSigner> {
    use hw_signer::yubikey_piv::{slot_name, PivSlot, YubiKeyPivSigner};
    use zeroize::Zeroizing;

    let slot_id: PivSlot = slot
        .parse()
        .map_err(|e| anyhow::anyhow!("YubiKey slot {slot:?}: {e} (9a, 9c, 9d, 9e or 82..95)"))?;
    let signer = YubiKeyPivSigner::open(serial, slot_id)?;
    let name = slot_name(slot_id);
    if role == Role::Agent && (signer.needs_pin() || signer.needs_touch()) {
        anyhow::bail!(
            "refusing YubiKey slot {name} as the agent key: PIN policy {:?} and touch policy {:?} need a human at \
             every signature. An unattended agent key needs PIN never and touch never (docs/YUBIKEY.md)",
            signer.pin_policy(),
            signer.touch_policy()
        );
    }
    let mut signer = signer.with_touch_notice(|| eprintln!("touch the YubiKey to sign…"));
    if ask_pin && signer.needs_pin() {
        // Asked at the first signature, not now: by then the CLI has checked
        // the key against the account's root (chain.rs), so a wrong device
        // or slot costs no PIN try and no touch.
        let label = format!("YubiKey PIV PIN (slot {name}): ");
        signer = signer.with_pin_provider(move || {
            crate::keyfile::prompt_secret(&label)
                .map(|pin| Zeroizing::new(pin.as_bytes().to_vec()))
                .map_err(|e| hw_signer::SignerError::Key(format!("PIN: {e}")))
        });
    }
    Ok(signer)
}

#[cfg(test)]
mod deployments_tests {
    use super::*;

    /// Every venue decoder the deployments files name is among the ones a
    /// removed mandate's allowances are looked for at (AK8-02): in each file
    /// under `contracts/deployments/`, a key ending in `Decoder`, an earlier
    /// instance kept as `…DecoderV<n>`, or a decoder of rules under
    /// `callRules…`, set to an address of its own, comes back from
    /// `venue_decoders`, and nothing else does. A kind added with a key of
    /// the file and without its arm in `VenueKind::listed`, or left out of
    /// `ALL`, fails here.
    #[test]
    fn every_decoder_the_deployments_files_name_is_walked() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../contracts/deployments");
        let mut files: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|x| x == "json")).collect();
        files.sort();
        assert!(files.len() >= 5, "{files:?}");
        let names = |k: &str| k.ends_with("Decoder") || version_of(k).is_some_and(|(base, _)| base.ends_with("Decoder")) || k.starts_with("callRules");
        let mut seen_rules = false;
        let mut seen_superseded = false;
        for file in &files {
            let text = std::fs::read_to_string(file).unwrap();
            let mut v: serde_json::Value = serde_json::from_str(&text).unwrap();
            let keys: Vec<String> = v.as_object().unwrap().keys().filter(|k| names(k)).cloned().collect();
            assert!(!keys.is_empty(), "{}: {keys:?}", file.display());
            seen_rules |= keys.iter().any(|k| k.starts_with("callRules"));
            seen_superseded |= keys.iter().any(|k| version_of(k).is_some());
            let mut named = Vec::new();
            for (i, k) in keys.iter().enumerate() {
                let a = Address::from_slice(&[&[0xd0u8; 19][..], &[0x10 + i as u8]].concat());
                v[k] = serde_json::json!(a.to_string());
                named.push(a);
            }
            let dep: Deployments = serde_json::from_value(v).unwrap();
            let walked = dep.venue_decoders();
            for (k, a) in keys.iter().zip(&named) {
                assert!(walked.contains(a), "{}: {k} is not walked: {walked:?}", file.display());
            }
            assert_eq!(walked.len(), named.len(), "{}: {walked:?}", file.display());
        }
        // the files exercise both of the walks beyond the kinds' own keys
        assert!(seen_rules && seen_superseded, "rules {seen_rules}, superseded {seen_superseded}");
    }
}

#[cfg(test)]
mod payee_tests {
    use super::*;

    /// The tracked x402 config with a transfer entry on its token, and the
    /// token's payee list another or the file's own.
    fn config_with(listed: bool, extra_allow: Option<&str>) -> AgentConfig {
        let text = include_str!("../../../agent.x402.base-sepolia.json");
        let mut v: serde_json::Value = serde_json::from_str(text).unwrap();
        let token = v["policy"]["tokens"][0]["token"].clone();
        if listed {
            v["policy"]["tokens"][0]["payees"] = serde_json::json!(["0x00000000000000000000000000000000000000d1"]);
        }
        let allow = v["policy"]["allow"].as_array_mut().unwrap();
        allow.push(serde_json::json!({"target": token, "selector": "0xA9059CBB"}));
        if let Some(selector) = extra_allow {
            allow.push(serde_json::json!({"target": token, "selector": selector}));
        }
        serde_json::from_value(v).unwrap()
    }

    /// #668: several payees in one rotation. Each is added as one is, in the order given, and
    /// one refusal refuses the whole list.
    #[test]
    fn several_payees_are_added_as_one_is_and_one_refusal_refuses_all() {
        use alloy::primitives::address;
        let text = include_str!("../../../agent.x402.base-sepolia.json").as_bytes();
        let cfg = AgentConfig::parse(text).unwrap();
        let token = cfg.policy.tokens[0].token;
        let listed = address!("0xDf52800CfeBc64951816F958c4E12fD68E4dCC22");
        let other_token = address!("0x00000000000000000000000000000000000000a2");
        let (a, b, c) = (address!("0x00000000000000000000000000000000000000a1"), address!("0x00000000000000000000000000000000000000b2"), address!("0x00000000000000000000000000000000000000c3"));
        let list_of = |text: &[u8]| AgentConfig::parse(text).unwrap().payees().unwrap();
        assert_eq!(list_of(text), [(token, vec![listed])]);

        let out = with_payees(text, &[(token, a), (token, b), (token, c)]).unwrap();
        assert_eq!(list_of(&out), [(token, vec![listed, a, b, c])], "what the file had, then the three in the order given");
        // the same text as three rotations of one payee would write
        let one_by_one = with_payee(&with_payee(&with_payee(text, token, a).unwrap(), token, b).unwrap(), token, c).unwrap();
        assert_eq!(out, one_by_one);
        // nothing else of the config moved
        let (mut before, mut after): (serde_json::Value, serde_json::Value) = (serde_json::from_slice(text).unwrap(), serde_json::from_slice(&out).unwrap());
        for v in [&mut before, &mut after] {
            v["policy"]["tokens"][0]["payees"] = serde_json::Value::Null;
        }
        assert_eq!(before, after);
        // none to add: the text as it was
        assert_eq!(with_payees(text, &[]).unwrap(), text);

        // each refusal of one payee refuses the list, wherever in it the entry stands
        for (add, why) in [
            (vec![(token, a), (token, b), (token, a)], "is named twice for"),
            (vec![(token, a), (token, a)], "is named twice for"),
            (vec![(token, a), (token, listed)], "is on the payee list of"),
            (vec![(token, Address::ZERO), (token, a)], "the zero address is no payee"),
            (vec![(token, a), (other_token, b)], "the mandate does not limit"),
        ] {
            let refused = with_payees(text, &add).unwrap_err().to_string();
            assert!(refused.contains(why), "{add:?}: {refused}");
        }
        // the same address for two tokens is two entries, not one named twice: refused here only
        // because the mandate does not limit the second token
        let two_tokens = with_payees(text, &[(token, a), (other_token, a)]).unwrap_err().to_string();
        assert!(two_tokens.contains("the mandate does not limit") && !two_tokens.contains("twice"), "{two_tokens}");

        // a token paid to nobody takes none, and an open one is closed to the first and takes the rest
        let mut v: serde_json::Value = serde_json::from_slice(text).unwrap();
        v["policy"]["tokens"][0]["payees"] = serde_json::json!("none");
        let nobody = with_payees(v.to_string().as_bytes(), &[(token, a), (token, b)]).unwrap_err().to_string();
        assert!(nobody.contains("is paid to nobody"), "{nobody}");
        v["policy"]["tokens"][0]["payees"] = serde_json::json!("anyone");
        let closed = with_payees(v.to_string().as_bytes(), &[(token, a), (token, b)]).unwrap();
        assert_eq!(list_of(&closed), [(token, vec![a, b])]);
    }

    /// #668: the file of `--add-payees` is a list of a token, a payee and a name that may be
    /// left out, and anything else is refused whole.
    #[test]
    fn a_payees_file_is_a_list_of_a_token_a_payee_and_a_name_that_may_be_left_out() {
        use alloy::primitives::address;
        let (token, payee) = (address!("0x036CbD53842c5426634e7929541eC2318f3dCF7e"), address!("0x00000000000000000000000000000000000000a1"));
        let read = new_payees(format!(r#"[{{"token": "{token}", "payee": "{payee}", "name": "a seller"}}, {{"payee": "{payee}", "token": "{token}"}}]"#).as_bytes()).unwrap();
        assert_eq!(read, [NewPayee { token, payee, name: Some("a seller".into()) }, NewPayee { token, payee, name: None }]);
        for (text, why) in [
            (format!(r#"{{"token": "{token}", "payee": "{payee}"}}"#), "not a JSON list"),
            (r#"[]"#.to_string(), "the list is empty"),
            (format!(r#"[{{"token": "{token}"}}]"#), "not a JSON list"),
            (format!(r#"[{{"token": "{token}", "payee": "{payee}", "maxPerOp": "1"}}]"#), "not a JSON list"),
            (format!(r#"[{{"token": "{token}", "payee": "0x1234"}}]"#), "not a JSON list"),
            (format!(r#"[{{"token": "{token}", "payee": "{payee}", "name": 7}}]"#), "not a JSON list"),
            (format!(r#"[["{token}", "{payee}"]]"#), "not a JSON list"),
            ("not json".to_string(), "not a JSON list"),
            (String::new(), "not a JSON list"),
        ] {
            let refused = format!("{:#}", new_payees(text.as_bytes()).unwrap_err());
            assert!(refused.contains(why), "{text}: {refused}");
        }
        // a name written twice: which of the two values counts depends on the reader (#783)
        let twice = format!("{:#}", new_payees(format!(r#"[{{"token": "{token}", "payee": "{payee}", "payee": "{token}"}}]"#).as_bytes()).unwrap_err());
        assert!(twice.contains(r#"the name "payee" is given twice in one object"#), "{twice}");
        // the entry at fault is counted, from 0
        let second = format!("{:#}", new_payees(format!(r#"[{{"token": "{token}", "payee": "{payee}"}}, ["{token}", "{payee}"]]"#).as_bytes()).unwrap_err());
        assert!(second.starts_with("entry 1 is ["), "{second}");
        // an unknown field is named, so that a misspelt one is found
        let unknown = format!("{:#}", new_payees(format!(r#"[{{"token": "{token}", "payee": "{payee}", "nmae": "x"}}]"#).as_bytes()).unwrap_err());
        assert!(unknown.contains("nmae"), "{unknown}");
    }

    /// #783: a name given twice in one object is refused wherever the object stands, however the
    /// name is written, and every other JSON is read as `serde_json` reads it.
    #[test]
    fn json_with_a_name_given_twice_in_one_object_is_refused() {
        for text in [
            r#"{"a": 1, "a": 1}"#,
            r#"{"a": 1, "b": 2, "a": 3}"#,
            r#"{"a": 1, "\u0061": 2}"#,
            r#"[{"x": {"a": 1, "a": 2}}]"#,
            r#"{"x": [[], [{"a": null, "a": null}]]}"#,
        ] {
            let why = format!("{:#}", json_once(text.as_bytes()).unwrap_err());
            assert!(why.contains(r#"the name "a" is given twice in one object"#), "{text}: {why}");
        }
        for text in [
            r#"{"a": {"a": {"a": 1}}, "A": [{"a": 1}, {"a": 2}]}"#,
            r#"[null, true, -1, 18446744073709551615, 1.5, "a", "a", [], {}]"#,
            r#""a""#,
        ] {
            assert_eq!(json_once(text.as_bytes()).unwrap(), serde_json::from_str::<serde_json::Value>(text).unwrap());
        }
        for text in ["", "{", r#"{"a": 1} {"a": 2}"#, "nope"] {
            assert!(json_once(text.as_bytes()).is_err(), "{text}");
        }
    }

    #[test]
    fn a_token_or_a_venue_listed_twice_is_refused_at_load() {
        let text = include_str!("../../../agent.x402.base-sepolia.json");
        let v: serde_json::Value = serde_json::from_str(text).unwrap();
        serde_json::from_value::<AgentConfig>(v.clone()).unwrap().check_listed_once().unwrap();

        let mut twice = v.clone();
        let token = twice["policy"]["tokens"][0].clone();
        twice["policy"]["tokens"].as_array_mut().unwrap().push(token);
        let refused = serde_json::from_value::<AgentConfig>(twice).unwrap().check_listed_once().unwrap_err().to_string();
        assert!(refused.contains("policy.tokens lists") && refused.contains("twice"), "{refused}");

        let venue = serde_json::json!({
            "kind": "cowswap", "decoder": "0x00000000000000000000000000000000000000c0",
            "appData": "0x0000000000000000000000000000000000000000000000000000000000000000", "maxLife": 600, "pairs": []
        });
        let mut twice = v;
        twice["policy"]["period"] = serde_json::json!(86400);
        twice["policy"]["venues"] = serde_json::json!([venue.clone(), venue]);
        match serde_json::from_value::<AgentConfig>(twice) {
            Ok(cfg) => {
                let refused = cfg.check_listed_once().unwrap_err().to_string();
                assert!(refused.contains("policy.venues lists the decoder") && refused.contains("twice"), "{refused}");
            }
            Err(e) => panic!("the venue of this test does not parse: {e}"),
        }
    }

    /// A CoW Swap venue's `appDataDocument` is the document its `appData` is
    /// the hash of (#670), or the config is refused: shown beside another
    /// hash it would say other terms than the orders commit to. No other
    /// kind of venue has one. The hashes are those CoW's own library gives
    /// for these documents (`mobile/owner-core/tests/app_data.rs`).
    #[test]
    fn a_venues_document_is_the_one_its_app_data_is_the_hash_of() {
        const PLAIN: &str = r#"{"appCode":"agent-keys","metadata":{},"version":"1.16.0"}"#;
        const PLAIN_HASH: &str = "0xff35b27d3becf5bedb50f018665d69bb556d9c86ac4b9250808701ad70f5977f";
        const WITH_FEE: &str = r#"{"appCode":"agent-keys","metadata":{"partnerFee":{"recipient":"0x2222222222222222222222222222222222222222","volumeBps":50}},"version":"1.16.0"}"#;
        const WITH_FEE_HASH: &str = "0x548d5b547e0229ad4c0eeef10564b7284d38d98936ec5416fdb29e0b1bf8116c";
        let pair = serde_json::json!({"sellToken": "0x00000000000000000000000000000000000000a1", "buyToken": "0x00000000000000000000000000000000000000b2", "minBuy": "3", "perSell": "1"});
        let venue = |kind: &str, app_data: Option<&str>, document: Option<&str>| {
            let mut v = serde_json::json!({"kind": kind, "decoder": "0x00000000000000000000000000000000000000c0", "maxLife": 600, "pairs": [pair.clone()]});
            if let Some(app_data) = app_data {
                v["appData"] = serde_json::json!(app_data);
            }
            if let Some(document) = document {
                v["appDataDocument"] = serde_json::json!(document);
            }
            serde_json::from_value::<VenueEntry>(v).unwrap()
        };
        // the document of its hash: taken, and the config's bytes are the hash's alone
        for (document, hash) in [(PLAIN, PLAIN_HASH), (WITH_FEE, WITH_FEE_HASH)] {
            let with = venue("cowswap", Some(hash), Some(document));
            assert_eq!(with.document().unwrap(), Some(document));
            assert_eq!(with.config().unwrap(), venue("cowswap", Some(hash), None).config().unwrap());
        }
        // no document: none, whatever the hash
        assert_eq!(venue("cowswap", Some(WITH_FEE_HASH), None).document().unwrap(), None);
        // a document of another hash, in the reading and in the encoding alike
        let zero = "0x0000000000000000000000000000000000000000000000000000000000000000";
        let with_line_end = format!("{WITH_FEE}\n");
        for (app_data, document) in [(WITH_FEE_HASH, PLAIN), (PLAIN_HASH, WITH_FEE), (zero, PLAIN), (WITH_FEE_HASH, with_line_end.as_str()), (WITH_FEE_HASH, ""), (WITH_FEE_HASH, &WITH_FEE[1..])] {
            let other = venue("cowswap", Some(app_data), Some(document));
            for refused in [other.document().unwrap_err().to_string(), other.config().unwrap_err().to_string()] {
                assert!(refused.contains("`appDataDocument` hashes to 0x") && refused.contains(&format!("and its `appData` is {app_data}")), "{refused}");
                assert!(refused.contains(&owner_core::app_data::hash(document).to_string()), "{refused}");
            }
        }
        // a document and no hash, and a document at a venue of another kind
        for other in [venue("cowswap", None, Some(PLAIN)), venue("1inch", None, Some(PLAIN)), venue("seaport", None, Some(PLAIN)), venue("uniswap", None, Some(PLAIN))] {
            let refused = other.document().unwrap_err().to_string();
            assert!(refused.contains("names an `appDataDocument`: only a CoW Swap venue has one, beside its `appData`"), "{refused}");
            assert!(other.config().is_err());
        }
    }

    /// #670: `permission show` says of a CoW Swap venue's `appData` what its
    /// document says, each fee and each call around an order; of a document
    /// this build does not read, that and the document as written; of a
    /// hash without a document, that what the orders commit to is not
    /// shown. A venue whose orders carry no document has no such line.
    #[test]
    fn a_venues_order_data_is_said_from_its_document_or_said_to_be_unshown() {
        const WITH_FEE: &str = r#"{"appCode":"agent-keys","metadata":{"partnerFee":{"recipient":"0x2222222222222222222222222222222222222222","volumeBps":50}},"version":"1.16.0"}"#;
        const PLAIN: &str = r#"{"appCode":"agent-keys","metadata":{},"version":"1.16.0"}"#;
        // the document CoW Swap's own app gives a limit order, as CoW's order book on Sepolia returned it (2026-12-27 UTC)
        const ORDER_BOOK: &str = r#"{"appCode":"CoW Swap","environment":"production","metadata":{"orderClass":{"orderClass":"limit"},"quote":{"slippageBips":0}},"version":"1.14.0"}"#;
        const CALLS: &str = r#"{"appCode":"x","environment":"staging","metadata":{"hooks":{"post":[{"callData":"0x0202","gasLimit":"2","target":"0x2222222222222222222222222222222222222222"}],"pre":[{"callData":"0x","gasLimit":"21000","target":"0x52908400098527886E0F7030069857D2E4169EE7"}]},"partnerFee":[{"recipient":"0x2222222222222222222222222222222222222222","volumeBps":50},{"maxVolumeBps":30,"recipient":"0x52908400098527886E0F7030069857D2E4169EE7","surplusBps":2000}]},"version":"1.16.0"}"#;
        let pair = serde_json::json!({"sellToken": "0x00000000000000000000000000000000000000a1", "buyToken": "0x00000000000000000000000000000000000000b2", "minBuy": "3", "perSell": "1"});
        let venue = |kind: &str, app_data: Option<String>, document: Option<&str>| {
            let mut v = serde_json::json!({"kind": kind, "decoder": "0x00000000000000000000000000000000000000c0", "maxLife": 600, "pairs": [pair.clone()]});
            if let Some(app_data) = app_data {
                v["appData"] = serde_json::json!(app_data);
            }
            if let Some(document) = document {
                v["appDataDocument"] = serde_json::json!(document);
            }
            serde_json::from_value::<VenueEntry>(v).unwrap()
        };
        let hash = |document: &str| owner_core::app_data::hash(document).to_string();
        let said = |document: &str| venue("cowswap", Some(hash(document)), Some(document)).order_data().unwrap().unwrap();
        assert_eq!(
            said(WITH_FEE),
            "appData 0x548d5b547e0229ad4c0eeef10564b7284d38d98936ec5416fdb29e0b1bf8116c: application \"agent-keys\" (from the document, unverified); \
             partner fee: 0.5% of each order's volume, to 0x2222222222222222222222222222222222222222; calls around an order: none"
        );
        assert_eq!(
            said(PLAIN),
            "appData 0xff35b27d3becf5bedb50f018665d69bb556d9c86ac4b9250808701ad70f5977f: application \"agent-keys\" (from the document, unverified); partner fee: none; calls around an order: none"
        );
        // every fee and every call, each as the phone says it, the calls before an order ahead of those after it
        assert_eq!(
            said(CALLS),
            format!(
                "appData {}: application \"x\", environment \"staging\" (from the document, unverified); partner fee: 0.5% of each order's volume, to 0x2222222222222222222222222222222222222222; \
                 20% of what an order gets above its own limit price, at most 0.3% of its volume, to 0x52908400098527886E0F7030069857D2E4169EE7; \
                 calls around an order: before an order, call 0x52908400098527886E0F7030069857D2E4169EE7 with 0x, gas 21000; \
                 after an order, call 0x2222222222222222222222222222222222222222 with 0x0202, gas 2",
                hash(CALLS)
            )
        );
        // a document this build does not read whole: nothing of it is said to be a fee or to be none
        assert_eq!(
            said(ORDER_BOOK),
            format!(
                "appData 0x8d78cddb1ea9a618a8c94fea73e950b04e2643050155325b80a78bd8fcd9f8cf: this build does not read its document: \
                 its metadata holds `orderClass`, which this build does not read. As written: {ORDER_BOOK}"
            )
        );
        // the hash alone
        assert_eq!(
            venue("cowswap", Some(hash(WITH_FEE)), None).order_data().unwrap().unwrap(),
            "appData 0x548d5b547e0229ad4c0eeef10564b7284d38d98936ec5416fdb29e0b1bf8116c: the config has no `appDataDocument` for it, \
             so what the orders commit to is not shown, here or to the owner's phone"
        );
        // no document behind the orders, and a venue of a kind that has none: no line
        let zero = "0x0000000000000000000000000000000000000000000000000000000000000000".to_string();
        assert_eq!(venue("cowswap", Some(zero), None).order_data().unwrap(), None);
        assert_eq!(venue("1inch", None, None).order_data().unwrap(), None);
        // a document of another hash is refused here as everywhere
        assert!(venue("cowswap", Some(hash(PLAIN)), Some(WITH_FEE)).order_data().unwrap_err().to_string().contains("`appDataDocument` hashes to"));
    }

    /// A venue's terms are encoded for its kind's decoder: CoW Swap's with the
    /// one `appData`, 1inch's without any, a swap venue's without a lifetime
    /// either. The other way round is refused, and so is a kind the CLI does
    /// not know.
    #[test]
    fn a_venues_terms_are_encoded_for_its_kind() {
        let pair = serde_json::json!({"sellToken": "0x00000000000000000000000000000000000000a1", "buyToken": "0x00000000000000000000000000000000000000b2", "minBuy": "3", "perSell": "1"});
        let venue = |kind: &str, app_data: bool| {
            let mut v = serde_json::json!({"kind": kind, "decoder": "0x00000000000000000000000000000000000000c0", "maxLife": 600, "pairs": [pair.clone()]});
            if app_data {
                v["appData"] = serde_json::json!("0x0000000000000000000000000000000000000000000000000000000000000000");
            }
            serde_json::from_value::<VenueEntry>(v)
        };
        let pairs = [(
            "0x00000000000000000000000000000000000000a1".parse().unwrap(),
            "0x00000000000000000000000000000000000000b2".parse().unwrap(),
            U256::from(3u8),
            U256::from(1u8),
        )];
        let cow = venue("cowswap", true).unwrap();
        assert_eq!(cow.kind.deployments_key(), "cowSwapDecoder");
        assert_eq!(cow.config().unwrap(), owner_core::kernel::cow_config(alloy::primitives::B256::ZERO, 600, &pairs));
        let limit = venue("1inch", false).unwrap();
        assert_eq!(limit.kind.deployments_key(), "oneInchLimitOrderDecoder");
        assert_eq!(limit.config().unwrap(), owner_core::kernel::one_inch_config(600, &pairs));
        // the two encodings are not each other's
        assert_ne!(cow.config().unwrap(), limit.config().unwrap());
        // a venue of bids at Seaport: a key of its own, the encoding of a 1inch venue's terms, no `appData`
        let bids = venue("seaport", false).unwrap();
        assert_eq!(bids.kind.deployments_key(), "seaportBidDecoder");
        assert_eq!(bids.config().unwrap(), owner_core::kernel::seaport_config(600, &pairs));
        assert!(venue("seaport", true).unwrap().config().unwrap_err().to_string().contains("a bid at Seaport has none"));
        let refused = venue("cowswap", false).unwrap().config().unwrap_err().to_string();
        assert!(refused.contains("names no `appData`"), "{refused}");
        let refused = venue("1inch", true).unwrap().config().unwrap_err().to_string();
        assert!(refused.contains("a 1inch order has none"), "{refused}");
        assert!(venue("uniswapx", false).is_err());

        // a venue of swaps: the pairs alone
        let swaps = |max_life: Option<u32>, app_data: bool| {
            let mut v = serde_json::json!({"kind": "uniswap", "decoder": "0x00000000000000000000000000000000000000c0", "pairs": [pair.clone()]});
            if let Some(l) = max_life {
                v["maxLife"] = serde_json::json!(l);
            }
            if app_data {
                v["appData"] = serde_json::json!("0x0000000000000000000000000000000000000000000000000000000000000000");
            }
            serde_json::from_value::<VenueEntry>(v).unwrap()
        };
        let swap = swaps(None, false);
        assert_eq!(swap.kind.deployments_key(), "swapRouter02Decoder");
        assert_eq!(swap.config().unwrap(), owner_core::kernel::swap_config(&pairs));
        assert_ne!(swap.config().unwrap(), limit.config().unwrap());
        assert_eq!(swaps(Some(0), false).config().unwrap(), swap.config().unwrap());
        for (max_life, app_data) in [(Some(600), false), (None, true), (Some(600), true)] {
            let refused = swaps(max_life, app_data).config().unwrap_err().to_string();
            assert!(refused.contains("a swap is made at once and has neither"), "{refused}");
        }
        // a venue of orders without a lifetime, left out or zero
        for kind in ["cowswap", "1inch"] {
            for max_life in [None, Some(0u32)] {
                let mut v = serde_json::json!({"kind": kind, "decoder": "0x00000000000000000000000000000000000000c0", "pairs": [pair.clone()]});
                if let Some(l) = max_life {
                    v["maxLife"] = serde_json::json!(l);
                }
                if kind == "cowswap" {
                    v["appData"] = serde_json::json!("0x0000000000000000000000000000000000000000000000000000000000000000");
                }
                let refused = serde_json::from_value::<VenueEntry>(v).unwrap().config().unwrap_err().to_string();
                assert!(refused.contains("names no `maxLife`"), "{kind} {max_life:?}: {refused}");
            }
        }
    }

    /// A venue of rules: its functions and the rule for each argument word,
    /// encoded as the decoder reads them; and what such a venue may not name.
    #[test]
    fn a_venue_of_rules_is_its_functions() {
        use owner_core::kernel::WordRule;
        let token = "0x00000000000000000000000000000000000000a1";
        let venue = |change: &dyn Fn(&mut serde_json::Value)| {
            let mut v = serde_json::json!({
                "kind": "rules", "decoder": "0x00000000000000000000000000000000000000c0",
                "functions": [
                    {"selector": "0x617ba037", "words": [{"is": token}, {"charged": token}, "account", {"is": "0"}]},
                    {"selector": "0x69328dec", "words": [{"is": token}, "any", "account"]},
                    {"selector": "0x01020304", "words": [{"atMost": "100"}, {"is": "0x10"}]},
                    {"selector": "0x4e71d92d", "words": []},
                ],
            });
            change(&mut v);
            serde_json::from_value::<VenueEntry>(v)
        };
        let v = venue(&|_| {}).unwrap();
        let asset: Address = token.parse().unwrap();
        let value = U256::from_be_slice(asset.as_slice());
        let expected = owner_core::kernel::call_rules_config(&[
            (FixedBytes::from([0x61, 0x7b, 0xa0, 0x37]), vec![WordRule::IsValue(value), WordRule::Charged(asset), WordRule::IsAccount, WordRule::IsValue(U256::ZERO)]),
            (FixedBytes::from([0x69, 0x32, 0x8d, 0xec]), vec![WordRule::IsValue(value), WordRule::Any, WordRule::IsAccount]),
            (FixedBytes::from([1, 2, 3, 4]), vec![WordRule::AtMost(U256::from(100u8)), WordRule::IsValue(U256::from(16u8))]),
            (FixedBytes::from([0x4e, 0x71, 0xd9, 0x2d]), vec![]),
        ]);
        assert_eq!(v.config().unwrap(), expected);
        // what the owner's allowance to the venue's spender is of: each charged token, once
        assert_eq!(v.sold_tokens(), vec![asset]);
        // a venue of rules has no pairs, no lifetime and no appData
        let pair = serde_json::json!({"sellToken": token, "buyToken": "0x00000000000000000000000000000000000000b2", "minBuy": "3", "perSell": "1"});
        for change in [
            &(|v: &mut serde_json::Value| v["pairs"] = serde_json::json!([pair.clone()])) as &dyn Fn(&mut serde_json::Value),
            &|v: &mut serde_json::Value| v["maxLife"] = serde_json::json!(600),
            &|v: &mut serde_json::Value| v["appData"] = serde_json::json!(format!("0x{}", "00".repeat(32))),
        ] {
            let refused = venue(change).unwrap().config().unwrap_err().to_string();
            assert!(refused.contains("it has `functions` and none of those"), "{refused}");
        }
        // a value that is no number; a rule the CLI does not know; a selector of another length
        let refused = venue(&|v| v["functions"][0]["words"][0] = serde_json::json!({"is": "usdc"})).unwrap().config().unwrap_err();
        assert!(format!("{refused:#}").contains("is not a decimal number or 0x hex"), "{refused:#}");
        assert!(venue(&|v| v["functions"][0]["words"][0] = serde_json::json!("anybody")).is_err());
        assert!(venue(&|v| v["functions"][0]["words"][0] = serde_json::json!({"is": "1", "atMost": "2"})).is_err());
        assert!(venue(&|v| v["functions"][0]["selector"] = serde_json::json!("0x617ba0")).is_err());
        // the other kinds have no functions
        let with_functions = serde_json::json!({
            "kind": "uniswap", "decoder": "0x00000000000000000000000000000000000000c0", "pairs": [pair.clone()],
            "functions": [{"selector": "0x617ba037", "words": []}],
        });
        let refused = serde_json::from_value::<VenueEntry>(with_functions).unwrap().config().unwrap_err().to_string();
        assert!(refused.contains("only a venue of kind `rules` has them"), "{refused}");
        // and a venue of pairs sells what its pairs sell
        let swaps = serde_json::json!({"kind": "uniswap", "decoder": "0x00000000000000000000000000000000000000c0", "pairs": [pair.clone(), pair]});
        assert_eq!(serde_json::from_value::<VenueEntry>(swaps).unwrap().sold_tokens(), vec![asset]);
    }

    #[test]
    fn a_capped_token_takes_only_the_four_functions() {
        for listed in [true, false] {
            config_with(listed, None).check_payees_stated().unwrap();
            config_with(listed, Some("0x23b872dd")).check_payees_stated().unwrap();
            // mint, permit, a plain transfer to the token
            for other in ["0x40c10f19", "0xd505accf", "0x00000000"] {
                let refused = config_with(listed, Some(other)).check_payees_stated().unwrap_err().to_string();
                assert!(refused.contains("callable only through"), "{refused}");
            }
        }
    }

    /// ERC-777's `authorizeOperator` in the allow-list is refused, as the
    /// policy refuses it at install.
    #[test]
    fn an_erc777_operator_grant_is_not_listed() {
        for selector in ["0x959b8c3f", "0x959B8C3F"] {
            let mut v: serde_json::Value = serde_json::from_str(include_str!("../../../agent.x402.base-sepolia.json")).unwrap();
            v["policy"]["allow"]
                .as_array_mut()
                .unwrap()
                .push(serde_json::json!({"target": "0x00000000000000000000000000000000000000e7", "selector": selector}));
            let cfg: AgentConfig = serde_json::from_value(v).unwrap();
            let refused = cfg.check_payees_stated().unwrap_err().to_string();
            assert!(refused.contains("authorizeOperator (ERC-777)"), "{selector}: {refused}");
        }
    }

    /// #186: limits per id of an ERC-6909 contract. The config gives them to
    /// the mandate, and is refused where the policy would refuse the install.
    #[test]
    fn limits_per_token_id_follow_the_policys_rules() {
        let pool = "0x0000000000000000000000000000000000006909";
        let with = |allow: &[&str], ids: serde_json::Value| -> AgentConfig {
            let mut v: serde_json::Value = serde_json::from_str(include_str!("../../../agent.x402.base-sepolia.json")).unwrap();
            for selector in allow {
                v["policy"]["allow"].as_array_mut().unwrap().push(serde_json::json!({"target": pool, "selector": selector}));
            }
            v["policy"]["tokenIds"] = ids;
            serde_json::from_value(v).unwrap()
        };
        let payee = "0x000000000000000000000000000000000000bEEF";
        let seven = serde_json::json!([
            {"token": pool, "id": "7", "maxPerOp": "5", "budget": "8", "payees": [payee]},
            {"token": pool, "id": "0x10", "maxPerOp": "1", "budget": "2", "payees": [payee]}
        ]);
        let cfg = with(&["0x095bcdb6", "0xfe99049a", "0x426a8493"], seven.clone());
        cfg.check_payees_stated().unwrap();
        let pool_address: Address = pool.parse().unwrap();
        assert_eq!(cfg.token_ids().unwrap(), vec![(pool_address, U256::from(7), 5, 8), (pool_address, U256::from(16), 1, 2)]);
        assert_eq!(cfg.trading(&Default::default()).unwrap().ids.len(), 2);
        // each id's list under its `idAsset` (#514)
        let lists = cfg.payees().unwrap();
        assert!(lists.contains(&(owner_core::kernel::id_asset(pool.parse().unwrap(), U256::from(16)), vec![payee.parse().unwrap()])), "{lists:?}");
        let refused = |cfg: AgentConfig, why: &str| {
            let said = cfg.check_payees_stated().unwrap_err().to_string();
            assert!(said.contains(why), "{said}");
        };
        // anything else on the contract, an operator among them
        refused(with(&["0x095bcdb6", "0x558a7297"], seven.clone()), "callable only through ERC-6909's transfer, transferFrom and approve");
        // one of the three without a limit per id
        for selector in ["0x095bcdb6", "0xFE99049A", "0x426a8493"] {
            refused(with(&[selector], serde_json::json!([])), "has none in `tokenIds`");
        }
        // the same id twice, in two spellings
        let twice = serde_json::json!([
            {"token": pool, "id": "16", "maxPerOp": "5", "budget": "8", "payees": [payee]},
            {"token": pool, "id": "0x10", "maxPerOp": "1", "budget": "2", "payees": [payee]}
        ]);
        refused(with(&["0x095bcdb6"], twice), "listed twice");
        // a contract with a token limit too
        let usdc = "0x036CbD53842c5426634e7929541eC2318f3dCF7e";
        refused(with(&[], serde_json::json!([{"token": usdc, "id": "7", "maxPerOp": "5", "budget": "8", "payees": "none"}])), "not both");
        // who an id may be paid to (#514): said, a list or "none", and "none" only without a
        // transfer of its contract on the allow-list
        let id_with = |payees: serde_json::Value| serde_json::json!([{"token": pool, "id": "7", "maxPerOp": "5", "budget": "8", "payees": payees}]);
        refused(with(&["0x426a8493"], serde_json::json!([{"token": pool, "id": "7", "maxPerOp": "5", "budget": "8"}])), "does not say who it may be paid to");
        refused(with(&["0x426a8493"], id_with(serde_json::json!("anyone"))), "does not say who it may be paid to");
        for selector in ["0x095bcdb6", "0xFE99049A"] {
            refused(with(&[selector], id_with(serde_json::json!("none"))), "is paid to nobody (\"payees\": \"none\"), and `allow` lists");
        }
        with(&["0x426a8493"], id_with(serde_json::json!("none"))).check_payees_stated().unwrap();
        // an id that is not a number
        assert!(with(&[], serde_json::json!([{"token": pool, "id": "seven", "maxPerOp": "5", "budget": "8"}])).check_payees_stated().is_err());
    }

    /// #175: one of the four metered functions on a target without a limit
    /// would be refused at every operation; the config is refused.
    #[test]
    fn a_metered_function_needs_a_limit_for_its_target() {
        for selector in ["0xa9059cbb", "0x095ea7b3", "0x39509351", "0x23b872dd"] {
            let mut v: serde_json::Value = serde_json::from_str(include_str!("../../../agent.x402.base-sepolia.json")).unwrap();
            v["policy"]["allow"]
                .as_array_mut()
                .unwrap()
                .push(serde_json::json!({"target": "0x00000000000000000000000000000000000000e1", "selector": selector}));
            let cfg: AgentConfig = serde_json::from_value(v).unwrap();
            let refused = cfg.check_payees_stated().unwrap_err().to_string();
            assert!(refused.contains("has none in `tokens`"), "{selector}: {refused}");
        }
        // the control: the same entry on the config's limited token
        config_with(false, Some("0x095ea7b3")).check_payees_stated().unwrap();
    }
}

#[cfg(all(test, unix))]
mod file_mode_tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// #154: an auth file is read only when group and others have no access
    /// to it (docs/KEY_POLICY.md rule 3); otherwise the refusal says how to fix it.
    #[test]
    fn an_auth_file_others_may_read_is_refused() {
        let dir = std::env::temp_dir().join(format!("agent-signer-authfile-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("owner.auth");
        std::fs::write(&path, b"a secret only root reads").unwrap();

        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(read_auth_file(&path).unwrap(), b"a secret only root reads");

        for mode in [0o644, 0o640, 0o604, 0o620] {
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
            let refused = read_auth_file(&path).unwrap_err().to_string();
            assert!(refused.contains(&format!("mode {mode:03o}")) && refused.contains("chmod 600"), "{mode:o}: {refused}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// #154: an enrollment record (it carries the device's serial number) is
    /// written 0600, also over a file that was there with a wider mode.
    #[test]
    fn an_enrollment_record_is_written_owner_only() {
        let dir = std::env::temp_dir().join(format!("agent-signer-record-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("enroll-response.json");
        let _ = std::fs::remove_file(&path);
        write_private(&path, b"{}").unwrap();
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);

        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        write_private(&path, b"{\"again\": true}").unwrap();
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(std::fs::read(&path).unwrap(), b"{\"again\": true}");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

#[cfg(test)]
mod public_key_tests {
    use super::*;

    /// The quick start's template with the owner key's halves pasted, as its
    /// page has a newcomer do.
    fn pasted(x: &str, y: &str) -> Vec<u8> {
        let mut v: serde_json::Value = serde_json::from_str(include_str!("../../../agent.quickstart.base-sepolia.json")).unwrap();
        v["ownerPublicKey"] = serde_json::json!({"x": x, "y": y});
        v.to_string().into_bytes()
    }

    /// A key of the kind `key create` prints.
    fn a_key() -> (String, String) {
        let point = p256::ecdsa::SigningKey::from_bytes(&[7u8; 32].into()).unwrap().verifying_key().to_sec1_point(false);
        (format!("0x{}", hex::encode(point.x().unwrap())), format!("0x{}", hex::encode(point.y().unwrap())))
    }

    /// The last digit of a hex string changed.
    fn one_digit_wrong(hex: &str) -> String {
        let mut s = hex.to_string();
        let last = s.pop().unwrap();
        s.push(if last == '0' { '1' } else { '0' });
        s
    }

    /// #644: the template as tracked, with prose in place of the key, is
    /// refused with the field and its half named; the key pasted as printed
    /// is taken; with one digit of it changed, or all zeros, it is a pair
    /// that is no point of the curve, refused with the field named. All at
    /// the read of the file: `AgentConfig::parse` has no chain.
    #[test]
    fn a_public_key_in_the_config_is_a_point_of_the_curve_or_the_file_is_refused() {
        let template = include_str!("../../../agent.quickstart.base-sepolia.json").as_bytes();
        let text = format!("{:#}", AgentConfig::parse(template).unwrap_err());
        assert!(text.contains("ownerPublicKey.x is not 32 bytes of hex") && text.contains("bad hex"), "{text}");

        let (x, y) = a_key();
        AgentConfig::parse(&pasted(&x, &y)).unwrap();

        let text = format!("{:#}", AgentConfig::parse(&pasted(&one_digit_wrong(&x), &y)).unwrap_err());
        assert!(text.contains("ownerPublicKey is not a point of P-256"), "{text}");
        let text = format!("{:#}", AgentConfig::parse(&pasted(&x, &one_digit_wrong(&y))).unwrap_err());
        assert!(text.contains("ownerPublicKey is not a point of P-256"), "{text}");

        let zero = format!("0x{}", "00".repeat(32));
        let text = format!("{:#}", AgentConfig::parse(&pasted(&zero, &zero)).unwrap_err());
        assert!(text.contains("ownerPublicKey is not a point of P-256"), "{text}");

        // a half short by a byte names the half
        let text = format!("{:#}", AgentConfig::parse(&pasted(&x, &y[..y.len() - 2])).unwrap_err());
        assert!(text.contains("ownerPublicKey.y is not 32 bytes of hex") && text.contains("expected 32 bytes, got 31"), "{text}");

        // the agent's key the same
        let mut v: serde_json::Value = serde_json::from_slice(&pasted(&x, &y)).unwrap();
        v["agentPublicKey"] = serde_json::json!({"x": one_digit_wrong(&x), "y": y});
        let text = format!("{:#}", AgentConfig::parse(v.to_string().as_bytes()).unwrap_err());
        assert!(text.contains("agentPublicKey is not a point of P-256"), "{text}");

        // and a phone's, under the owner
        let mut v: serde_json::Value = serde_json::from_slice(&pasted(&x, &y)).unwrap();
        v["owner"] = serde_json::json!({"phone": {"label": "owner-phone", "publicKey": {"x": x, "y": one_digit_wrong(&y)}, "fingerprint": "0000"}});
        let text = format!("{:#}", AgentConfig::parse(v.to_string().as_bytes()).unwrap_err());
        assert!(text.contains("owner.publicKey is not a point of P-256"), "{text}");
    }

    /// #647: the owner's key and the agent's written as one key is refused at
    /// the read; two keys are taken. The case where the agent's key is not
    /// written is the derivation's, in `anvil_cli`.
    #[test]
    fn one_key_written_as_the_owners_and_the_agents_is_refused() {
        let (x, y) = a_key();
        let mut v: serde_json::Value = serde_json::from_slice(&pasted(&x, &y)).unwrap();
        v["agentPublicKey"] = serde_json::json!({"x": x, "y": y});
        let text = format!("{:#}", AgentConfig::parse(v.to_string().as_bytes()).unwrap_err());
        assert!(text.contains("ownerPublicKey is the agent's key"), "{text}");

        let point = p256::ecdsa::SigningKey::from_bytes(&[8u8; 32].into()).unwrap().verifying_key().to_sec1_point(false);
        v["agentPublicKey"] = serde_json::json!({"x": format!("0x{}", hex::encode(point.x().unwrap())), "y": format!("0x{}", hex::encode(point.y().unwrap()))});
        AgentConfig::parse(v.to_string().as_bytes()).unwrap();
    }
}

#[cfg(test)]
mod by_name_tests {
    use super::*;
    use serde_json::{json, Value};

    const REFUSAL: &str = "is a list where the config has an object: each value is written with its name, never by position";

    /// `v` with its `n`th object, counted from the whole config down, written
    /// as the list of its values; and where that object was.
    fn nth_object_as_a_list(v: &mut Value, at: String, n: &mut usize) -> Option<String> {
        match v {
            Value::Object(fields) => {
                if *n == 0 {
                    let list = Value::Array(fields.values().cloned().collect());
                    *v = list;
                    return Some(at);
                }
                *n -= 1;
                fields.iter_mut().find_map(|(name, field)| nth_object_as_a_list(field, if at.is_empty() { name.clone() } else { format!("{at}.{name}") }, n))
            }
            Value::Array(entries) => entries.iter_mut().enumerate().find_map(|(i, entry)| nth_object_as_a_list(entry, format!("{at}[{i}]"), n)),
            _ => None,
        }
    }

    /// Each object of `whole` in turn written as a list: what `refuses` says of each, with its place.
    fn each_object_as_a_list(whole: &Value, refuses: impl Fn(&Value) -> String) -> Vec<(String, String)> {
        let mut said = Vec::new();
        for n in 0.. {
            let mut v = whole.clone();
            let Some(place) = nth_object_as_a_list(&mut v, String::new(), &mut { n }) else { break };
            said.push((if place.is_empty() { "the config".to_string() } else { place }, refuses(&v)));
        }
        said
    }

    /// #682: serde's derived reader takes a list for an object, its values
    /// by position. Each object of each tracked config, written as the list
    /// of its values, is refused with its place named, the whole config
    /// among them, and before anything else of the file is looked at; the
    /// files as they are pass the check.
    #[test]
    fn an_object_of_a_tracked_config_written_as_a_list_is_refused_with_its_place() {
        // by name: the folder may hold a developer's own configs too
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let files = ["", "enclave.", "quickstart.", "tropic01.", "window-demo.", "x402."].map(|of| dir.join(format!("agent.{of}base-sepolia.json")));
        let mut places = std::collections::BTreeSet::new();
        for file in &files {
            let text = std::fs::read_to_string(file).unwrap();
            // as it is, a file loads; the quickstart's has a placeholder where its reader pastes
            // the owner's key, and is refused for that and nothing before it
            match AgentConfig::parse(text.as_bytes()) {
                Ok(_) => assert!(!file.ends_with("agent.quickstart.base-sepolia.json")),
                Err(e) => {
                    assert!(file.ends_with("agent.quickstart.base-sepolia.json"), "{}: {e:#}", file.display());
                    assert!(format!("{e:#}").starts_with("ownerPublicKey.x is not 32 bytes of hex"), "{e:#}");
                }
            }
            let refuses = |v: &Value| format!("{:#}", AgentConfig::parse(v.to_string().as_bytes()).unwrap_err());
            for (place, said) in each_object_as_a_list(&serde_json::from_str(&text).unwrap(), refuses) {
                assert_eq!(said, format!("{place} {REFUSAL}"), "{}", file.display());
                places.insert(place);
            }
        }
        // the check was asked about the places a reader would look at first
        for place in ["the config", "policy", "policy.allow[0]", "policy.tokens[0]", "owner", "agent", "ownerPublicKey"] {
            assert!(places.contains(place), "{place} is in no tracked config: {places:?}");
        }
    }

    /// The case that was found: a token's entry written as its three values.
    /// serde's reader takes it either way round, the first number the cap
    /// and the second the budget, which is what the check is there for.
    #[test]
    fn a_tokens_entry_by_position_is_refused_whichever_number_comes_first() {
        let mut v: Value = serde_json::from_str(include_str!("../../../agent.x402.base-sepolia.json")).unwrap();
        let token = v["policy"]["tokens"][0]["token"].clone();
        for (first, second) in [("100000", "1000000"), ("1000000", "100000")] {
            v["policy"]["tokens"][0] = json!([token, first, second]);
            let by_position = serde_json::from_value::<AgentConfig>(v.clone()).unwrap();
            assert_eq!((by_position.policy.tokens[0].max_per_op.as_str(), by_position.policy.tokens[0].budget.as_str()), (first, second));
            let refused = format!("{:#}", AgentConfig::parse(v.to_string().as_bytes()).unwrap_err());
            assert_eq!(refused, format!("policy.tokens[0] {REFUSAL}"));
        }
        // a list in a list is an entry by position too, wherever the outer list is
        v["policy"]["tokens"][0] = json!({"token": token, "maxPerOp": "1", "budget": "2", "payees": [["0x00000000000000000000000000000000000000d1"]]});
        let refused = format!("{:#}", AgentConfig::parse(v.to_string().as_bytes()).unwrap_err());
        assert_eq!(refused, format!("policy.tokens[0].payees[0] {REFUSAL}"));
        // and a text that is no JSON is refused as before, by the reader
        assert!(format!("{:#}", AgentConfig::parse(b"[").unwrap_err()).starts_with("parsing agent config: "));
    }

    /// The deployments file needs no such check: one of its fields gathers
    /// the names the struct does not know, and serde's reader of a struct
    /// with such a field takes a map alone. Should that field go, this
    /// fails, and the file needs the check the config has.
    #[test]
    fn a_deployments_file_written_as_a_list_is_refused_by_its_own_reader() {
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../contracts/deployments/84532.json");
        let whole: Value = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
        serde_json::from_value::<Deployments>(whole.clone()).unwrap();
        let as_a_list = Value::Array(whole.as_object().unwrap().values().cloned().collect());
        let refused = serde_json::from_value::<Deployments>(as_a_list).unwrap_err().to_string();
        assert!(refused.contains("invalid type: sequence"), "{refused}");
    }

    /// The table against the config's own reader: a config with every kind
    /// of entry the config has is taken by the reader and by the check, every
    /// place of the table is a list in it, and each of its objects written
    /// as a list is refused with its place. A list field added to the config
    /// and not to the table is refused in the first config that uses it.
    #[test]
    fn the_table_of_lists_names_each_list_of_the_config_and_no_other_place() {
        let a = |n: u8| format!("0x{}", hex::encode([n; 20]));
        let sealed = |handle: &str| json!({"tpm": {"handle": handle, "pcrs": [0, 7]}});
        let full = json!({
            "deployments": "deployments.json",
            "owner": sealed("0x81010011"),
            "agent": sealed("0x81010012"),
            "recovery": sealed("0x81010013"),
            "permissionId": "0x00000001",
            "ownerPublicKey": {"x": "0x01", "y": "0x02"},
            "agentPublicKey": {"x": "0x03", "y": "0x04"},
            "policy": {
                "allow": [{"target": a(1), "selector": "0xa9059cbb"}],
                "maxValuePerOp": "0",
                "budget": "0",
                "validUntil": 1,
                "tokens": [{"token": a(2), "maxPerOp": "1", "budget": "2", "payees": [a(3)]}, {"token": a(12), "maxPerOp": "1", "budget": "2", "payees": "none"}],
                "tokenIds": [{"token": a(4), "id": "1", "maxPerOp": "1", "budget": "2", "payees": [a(3)]}],
                "venues": [{
                    "kind": "rules",
                    "decoder": a(5),
                    "pairs": [{"sellToken": a(6), "buyToken": a(7), "minBuy": "1", "perSell": "1"}],
                    "functions": [{"selector": "0x12345678", "words": ["account", {"is": "0x01"}, {"charged": a(2)}]}],
                    "routes": [{"sourceToken": a(2), "destinationDomain": 6, "destinationContract": a(8), "destinationToken": a(9), "recipient": "account", "maxFee": "1"}],
                    "providers": [a(13)],
                    "evaluators": [a(14)],
                    "receivers": [a(15)],
                }],
                "nativeFace": {"token": a(10), "decimals": 18},
                "paymasters": [{"paymaster": a(11)}],
            },
        });
        serde_json::from_value::<AgentConfig>(full.clone()).unwrap();
        objects_by_name(&full, "", "").unwrap();
        // every list of it, by its place as the table writes one
        fn lists(v: &Value, place: String, out: &mut std::collections::BTreeSet<String>) {
            match v {
                Value::Array(entries) => {
                    out.insert(place.clone());
                    entries.iter().for_each(|entry| lists(entry, format!("{place}[]"), out));
                }
                Value::Object(fields) => fields.iter().for_each(|(name, field)| lists(field, if place.is_empty() { name.clone() } else { format!("{place}.{name}") }, out)),
                _ => {}
            }
        }
        let mut found = std::collections::BTreeSet::new();
        lists(&full, String::new(), &mut found);
        assert_eq!(found, LISTS.iter().map(|place| place.to_string()).collect());
        // each object of it as a list
        let refused = each_object_as_a_list(&full, |v| format!("{:#}", objects_by_name(v, "", "").unwrap_err()));
        assert!(refused.len() >= 20, "{refused:?}");
        for (place, said) in &refused {
            assert_eq!(said, &format!("{place} {REFUSAL}"));
        }
        for place in ["owner.tpm", "policy.tokenIds[0]", "policy.venues[0]", "policy.venues[0].pairs[0]", "policy.venues[0].functions[0]", "policy.venues[0].functions[0].words[1]", "policy.venues[0].routes[0]", "policy.nativeFace", "policy.paymasters[0]"] {
            assert!(refused.iter().any(|(at, _)| at == place), "{place}: {refused:?}");
        }
    }
}

#[cfg(test)]
mod starter_tests {
    use super::*;
    use serde_json::{json, Value};

    /// The starter configs of `examples/mandates/` (#669), by file name.
    fn starters() -> Vec<(String, Value)> {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../examples/mandates");
        let mut all: Vec<(String, Value)> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|x| x == "json"))
            .map(|p| (p.file_name().unwrap().to_str().unwrap().to_string(), serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap()))
            .collect();
        all.sort_by(|a, b| a.0.cmp(&b.0));
        all
    }

    /// A value for a placeholder, of the form its place takes, and no two
    /// alike: an address of its own for each address, a sum of its own for
    /// each sum. A placeholder without a value here fails the test that
    /// meets it, so a new one comes with its value and its line in the page.
    fn value_for(placeholder: &str) -> Value {
        let sum = |n: u64| json!(n.to_string());
        match placeholder {
            "<DEPLOYMENTS_FILE>" => json!("../../contracts/deployments/84532.json"),
            "<OWNER_KEY>" => json!({"tpm": "0x81010010"}),
            "<AGENT_KEY>" => json!({"tpm": "0x81010011"}),
            "<VALID_UNTIL>" => json!(1_830_297_600u64),
            "<FUNCTION_SELECTOR>" => json!("0xd09de08a"),
            "<ACCOUNT>" | "<AGENT_POLICY>" | "<TOKEN>" | "<SELLER>" | "<PAYMASTER>" | "<SELL_TOKEN>" | "<BUY_TOKEN>" | "<COWSWAP_DECODER>" | "<CONTRACT>"
            | "<REPUTATION_REGISTRY>" | "<DEPOSIT_ADDRESS>" => {
                json!(Address::from_word(alloy::primitives::keccak256(placeholder)).to_string())
            }
            "<GAS_BUDGET>" => sum(3_000_000_000_000_000),
            "<GAS_BUDGET_PER_WEEK>" => sum(2_000_000_000_000_000),
            "<GAS_BUDGET_PER_DAY>" => sum(1_000_000_000_000_000),
            "<CAP_PER_PAYMENT>" => sum(100_000),
            "<CAP_PER_TRANSFER>" => sum(110_000),
            "<CAP_PER_PAYMENT_WITH_ITS_GAS>" => sum(150_000),
            "<BUDGET_PER_WEEK>" => sum(300_000),
            "<TOTAL>" => sum(500_000),
            "<TOKEN_PER_NATIVE_COIN>" => sum(5_000_000_000),
            "<CAP_PER_ORDER>" => sum(1_000_000_000_000_000),
            "<BUDGET_PER_DAY>" => sum(2_000_000_000_000_000),
            "<LEAST_BOUGHT>" => sum(20_000_000),
            "<FOR_EACH_SOLD>" => sum(1_000_000_000_000_001),
            other => panic!("no value for {other}: a new placeholder needs one here, and its line in examples/mandates/README.md"),
        }
    }

    /// Each place of `v` that holds a placeholder, as a reader counts it, with the placeholder.
    fn places(v: &Value, at: String, found: &mut Vec<(String, String)>) {
        match v {
            Value::Object(fields) => {
                for (name, field) in fields {
                    places(field, if at.is_empty() { name.clone() } else { format!("{at}.{name}") }, found);
                }
            }
            Value::Array(entries) => {
                for (i, entry) in entries.iter().enumerate() {
                    places(entry, format!("{at}[{i}]"), found);
                }
            }
            Value::String(s) if s.starts_with('<') => found.push((at, s.clone())),
            _ => {}
        }
    }

    /// `v` with every placeholder filled, but the one at `keep`.
    fn filled(v: &Value, at: String, keep: Option<&str>) -> Value {
        match v {
            Value::Object(fields) => Value::Object(
                fields.iter().map(|(name, field)| (name.clone(), filled(field, if at.is_empty() { name.clone() } else { format!("{at}.{name}") }, keep))).collect(),
            ),
            Value::Array(entries) => Value::Array(entries.iter().enumerate().map(|(i, entry)| filled(entry, format!("{at}[{i}]"), keep)).collect()),
            Value::String(s) if s.starts_with('<') && keep != Some(at.as_str()) => value_for(s),
            other => other.clone(),
        }
    }

    /// #669: each starter config, its placeholders filled, is a config the
    /// CLI loads, and the mandate in it is the one its page describes: what
    /// the agent may call, that no native value moves, and the limits by
    /// name. A file added to the folder without its case here fails.
    #[test]
    fn each_starter_config_loads_once_filled_and_is_the_mandate_its_page_says() {
        let all = starters();
        let names: Vec<&str> = all.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["calls-only.json", "capped-allowance.json", "sell-one-pair.json", "x402-sellers-feedback.json", "x402-sellers-gas-in-token.json", "x402-sellers.json"]);
        let address = |placeholder: &str| value_for(placeholder).as_str().unwrap().parse::<Address>().unwrap();
        let sum = |placeholder: &str| value_for(placeholder).as_str().unwrap().to_string();
        for (name, starter) in &all {
            let cfg = AgentConfig::parse(filled(starter, String::new(), None).to_string().as_bytes()).unwrap_or_else(|e| panic!("{name}: {e:#}"));
            let policy = &cfg.policy;
            // what every one of them says: a pinned account, an end, no native value, a ceiling the install proposes
            assert_eq!(cfg.account, Some(address("<ACCOUNT>")), "{name}");
            assert_eq!((policy.max_value_per_op.as_str(), policy.valid_until, policy.valid_after), ("0", 1_830_297_600, 0), "{name}");
            assert!(policy.max_fee_per_gas.is_none() && policy.total.is_none() && policy.token_ids.is_empty() && policy.native_face.is_none(), "{name}");
            cfg.check_payees_stated().unwrap_or_else(|e| panic!("{name}: {e:#}"));
            let allow: Vec<(Address, &str)> = policy.allow.iter().map(|a| (a.target, a.selector.as_str())).collect();
            let x402 = vec![(address("<AGENT_POLICY>"), "0x4993d616"), (address("<AGENT_POLICY>"), "0xf3ea183e")];
            match name.as_str() {
                "calls-only.json" => {
                    assert_eq!(allow, [(address("<CONTRACT>"), "0xd09de08a")]);
                    assert!(policy.tokens.is_empty() && policy.venues.is_empty() && policy.paymasters.is_empty());
                    assert_eq!((policy.budget.clone(), policy.period), (sum("<GAS_BUDGET>"), 0));
                }
                "capped-allowance.json" => {
                    // `transfer` of the one token and nothing else, to the one address
                    assert_eq!(allow, [(address("<TOKEN>"), "0xa9059cbb")]);
                    assert_eq!((policy.budget.clone(), policy.period), (sum("<GAS_BUDGET_PER_WEEK>"), 604_800));
                    let [token] = &policy.tokens[..] else { panic!("one token") };
                    assert!(token.token == address("<TOKEN>") && !token.x402);
                    assert_eq!((token.max_per_op.clone(), token.budget.clone(), token.total.clone()), (sum("<CAP_PER_TRANSFER>"), sum("<BUDGET_PER_WEEK>"), Some(sum("<TOTAL>"))));
                    let Some(Payees::Only(payees)) = &token.payees else { panic!("a list of payees") };
                    assert_eq!(payees, &[address("<DEPOSIT_ADDRESS>")]);
                    assert!(policy.venues.is_empty() && policy.paymasters.is_empty());
                }
                "sell-one-pair.json" => {
                    assert_eq!(allow, [(address("<AGENT_POLICY>"), "0x27ddae76")]);
                    assert_eq!((policy.budget.clone(), policy.period), (sum("<GAS_BUDGET_PER_DAY>"), 86_400));
                    let [token] = &policy.tokens[..] else { panic!("one token") };
                    assert_eq!((token.token, token.max_per_op.clone(), token.budget.clone()), (address("<SELL_TOKEN>"), sum("<CAP_PER_ORDER>"), sum("<BUDGET_PER_DAY>")));
                    assert!(matches!(token.payees, Some(Payees::Word(PayeeWord::None))) && !token.x402 && token.total.is_none());
                    let [venue] = &policy.venues[..] else { panic!("one venue") };
                    assert!(matches!(venue.kind, VenueKind::Cowswap) && venue.decoder == address("<COWSWAP_DECODER>") && venue.code_hash.is_none());
                    assert_eq!((venue.app_data, venue.max_life), (Some(alloy::primitives::B256::ZERO), 1800));
                    let [pair] = &venue.pairs[..] else { panic!("one pair") };
                    assert_eq!((pair.sell_token, pair.buy_token), (address("<SELL_TOKEN>"), address("<BUY_TOKEN>")));
                    assert_eq!((pair.min_buy.clone(), pair.per_sell.clone()), (sum("<LEAST_BOUGHT>"), sum("<FOR_EACH_SOLD>")));
                    assert!(policy.paymasters.is_empty());
                }
                "x402-sellers.json" | "x402-sellers-gas-in-token.json" | "x402-sellers-feedback.json" => {
                    if name == "x402-sellers-feedback.json" {
                        // one entry more: `giveFeedback` at the reputation registry, and no other function of it
                        let (feedback, paying) = allow.split_last().unwrap();
                        assert_eq!((paying, *feedback), (&x402[..], (address("<REPUTATION_REGISTRY>"), "0x3c036a7e")));
                        let selector = <crate::abi::IReputationFeedback::giveFeedbackCall as alloy::sol_types::SolCall>::SELECTOR;
                        assert_eq!(feedback.1, format!("0x{}", hex::encode(selector)));
                    } else {
                        assert_eq!(allow, x402);
                    }
                    assert_eq!(policy.period, 604_800);
                    let [token] = &policy.tokens[..] else { panic!("one token") };
                    assert!(token.token == address("<TOKEN>") && token.x402);
                    assert_eq!((token.budget.clone(), token.total.clone()), (sum("<BUDGET_PER_WEEK>"), Some(sum("<TOTAL>"))));
                    let Some(Payees::Only(payees)) = &token.payees else { panic!("a list of payees") };
                    assert!(policy.venues.is_empty());
                    if name != "x402-sellers-gas-in-token.json" {
                        assert_eq!((policy.budget.clone(), token.max_per_op.clone()), (sum("<GAS_BUDGET_PER_WEEK>"), sum("<CAP_PER_PAYMENT>")));
                        assert_eq!(payees, &[address("<SELLER>")]);
                        assert!(policy.paymasters.is_empty());
                    } else {
                        // the account pays for no gas itself: the paymaster bills the token, and is among its payees
                        assert_eq!((policy.budget.as_str(), token.max_per_op.clone()), ("0", sum("<CAP_PER_PAYMENT_WITH_ITS_GAS>")));
                        assert_eq!(payees, &[address("<SELLER>"), address("<PAYMASTER>")]);
                        let [paymaster] = &policy.paymasters[..] else { panic!("one paymaster") };
                        assert_eq!((paymaster.paymaster, paymaster.token, paymaster.price.clone()), (address("<PAYMASTER>"), Some(address("<TOKEN>")), Some(sum("<TOKEN_PER_NATIVE_COIN>"))));
                    }
                }
                other => panic!("{other} has no case here"),
            }
        }
    }

    /// #670: the sale's starter config with a document beside its `appData`.
    /// A config whose document is the one of its hash loads and hands the
    /// document on for the phone; one whose document is another is refused
    /// where the file is read, so by every command, and the starter as it
    /// stands (the zero hash, no document) hands on none.
    #[test]
    fn a_config_is_read_with_the_document_of_its_venues_app_data_or_not_at_all() {
        const WITH_FEE: &str = r#"{"appCode":"agent-keys","metadata":{"partnerFee":{"recipient":"0x2222222222222222222222222222222222222222","volumeBps":50}},"version":"1.16.0"}"#;
        const WITH_FEE_HASH: &str = "0x548d5b547e0229ad4c0eeef10564b7284d38d98936ec5416fdb29e0b1bf8116c";
        let (_, sale) = starters().into_iter().find(|(name, _)| name == "sell-one-pair.json").unwrap();
        let sale = filled(&sale, String::new(), None);
        let parse = |v: &Value| AgentConfig::parse(serde_json::to_string(v).unwrap().as_bytes());
        assert_eq!(parse(&sale).unwrap().app_data_documents(), Vec::<String>::new());

        let mut with = sale.clone();
        with["policy"]["venues"][0]["appData"] = json!(WITH_FEE_HASH);
        with["policy"]["venues"][0]["appDataDocument"] = json!(WITH_FEE);
        let cfg = parse(&with).unwrap();
        assert_eq!(cfg.app_data_documents(), vec![WITH_FEE.to_string()]);
        // the mandate is the hash's: the document changes nothing of what is installed
        let mut hash_alone = with.clone();
        hash_alone["policy"]["venues"][0].as_object_mut().unwrap().remove("appDataDocument");
        assert_eq!(cfg.venue_configs().unwrap(), parse(&hash_alone).unwrap().venue_configs().unwrap());
        assert_eq!(parse(&hash_alone).unwrap().app_data_documents(), Vec::<String>::new());

        // the document beside the starter's own zero hash, and beside a hash of another document
        let mut other = sale.clone();
        other["policy"]["venues"][0]["appDataDocument"] = json!(WITH_FEE);
        let refused = parse(&other).unwrap_err().to_string();
        assert!(refused.contains(&format!("`appDataDocument` hashes to {WITH_FEE_HASH} and its `appData` is 0x0000000000000000000000000000000000000000000000000000000000000000")), "{refused}");
        let mut other = with.clone();
        other["policy"]["venues"][0]["appDataDocument"] = json!(WITH_FEE.replace("50", "9999"));
        let refused = parse(&other).unwrap_err().to_string();
        assert!(refused.contains("`appDataDocument` hashes to 0x") && refused.contains(&format!("and its `appData` is {WITH_FEE_HASH}")), "{refused}");
        // a document is text: an object in its place is serde's to refuse
        let mut other = with.clone();
        other["policy"]["venues"][0]["appDataDocument"] = serde_json::from_str(WITH_FEE).unwrap();
        assert!(parse(&other).is_err());
    }

    /// #669: a placeholder left in is refused by its place, before serde's
    /// own word for it (a column and a type). Each starter config as it is
    /// names every one of its placeholders; with all but one filled, each
    /// in turn, the refusal names that place and that placeholder alone.
    #[test]
    fn a_placeholder_left_in_a_starter_config_is_refused_with_its_place() {
        const AFTER: &str = ". Write each value in its place: the README beside the starter configs (examples/mandates/) says what each one stands for";
        let refused = |v: &Value| format!("{:#}", AgentConfig::parse(v.to_string().as_bytes()).unwrap_err());
        let mut met = std::collections::BTreeSet::new();
        for (name, starter) in starters() {
            let mut found = Vec::new();
            places(&starter, String::new(), &mut found);
            assert!(found.len() >= 6, "{name}: {found:?}");
            let all: Vec<String> = found.iter().map(|(place, placeholder)| format!("{place} is {placeholder}")).collect();
            assert_eq!(refused(&starter), format!("{} places of the config still hold a placeholder for a value: {}{AFTER}", found.len(), all.join("; ")), "{name}");
            for (place, placeholder) in &found {
                let one = filled(&starter, String::new(), Some(place));
                assert_eq!(refused(&one), format!("one place of the config still holds a placeholder for a value: {place} is {placeholder}{AFTER}"), "{name}");
                met.insert(placeholder.clone());
            }
        }
        // a key spec, a path, a number, an address, a sum and a selector were each among them
        for placeholder in ["<OWNER_KEY>", "<DEPLOYMENTS_FILE>", "<VALID_UNTIL>", "<ACCOUNT>", "<TOTAL>", "<FUNCTION_SELECTOR>"] {
            assert!(met.contains(placeholder), "{placeholder} is in no starter config: {met:?}");
        }
    }

    /// The page's word on `calls-only.json` and a token: the file gives its
    /// contract no limit, so a token's `transfer`, `transferFrom`, `approve`
    /// and `increaseAllowance` are not taken as its listed function.
    #[test]
    fn the_calls_only_starter_does_not_take_a_tokens_metered_functions() {
        let (_, starter) = starters().into_iter().find(|(name, _)| name == "calls-only.json").unwrap();
        for selector in ["0xa9059cbb", "0x23b872dd", "0x095ea7b3", "0x39509351"] {
            let mut cfg = filled(&starter, String::new(), None);
            cfg["policy"]["allow"][0]["selector"] = json!(selector);
            let refused = AgentConfig::parse(cfg.to_string().as_bytes()).unwrap().check_payees_stated().unwrap_err().to_string();
            assert!(refused.contains("is refused: transfer, transferFrom, approve and increaseAllowance are checked against a token's limits"), "{selector}: {refused}");
        }
    }

    /// What counts as a placeholder: a whole string value from `<` to `>`
    /// with something between, wherever it stands. A string that only holds
    /// the two signs is a value, and a field's name is not looked at.
    #[test]
    fn a_placeholder_is_a_whole_string_value_between_angle_brackets() {
        let v = json!({
            "a": "<", "b": "<>", "c": "x<Y>", "d": "<Y>z", "e": ["0x00", "<IN_A_LIST>"], "f": {"g": "<deep, and not a name>"},
            "<A_NAME>": 1, "h": 2, "i": null, "j": true, "k": ">Y<", "l": " <Y>", "m": "<Y> ", "n": "<Y>",
        });
        let mut left = Vec::new();
        placeholders_left(&v, "", &mut left);
        // the shortest one is a single character between the signs (`n`); the two signs alone are none (`b`)
        assert_eq!(left, ["e[1] is <IN_A_LIST>", "f.g is <deep, and not a name>", "n is <Y>"]);
    }

    /// The page beside the starter configs names every placeholder the files
    /// hold, and no other: a reader told to look there finds each one.
    #[test]
    fn the_starter_page_names_every_placeholder_of_the_files_and_no_other() {
        let page = include_str!("../../../../examples/mandates/README.md");
        let mut in_files = std::collections::BTreeSet::new();
        for (_, starter) in starters() {
            let mut found = Vec::new();
            places(&starter, String::new(), &mut found);
            in_files.extend(found.into_iter().map(|(_, placeholder)| placeholder));
        }
        let mut in_page = std::collections::BTreeSet::new();
        let mut rest = page;
        while let Some(start) = rest.find("`<") {
            let from = &rest[start..];
            let end = from[1..].find('`').unwrap();
            let word = &from[1..=end];
            if word.ends_with('>') && word[1..word.len() - 1].chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_') {
                in_page.insert(word.to_string());
            }
            rest = &from[end + 2..];
        }
        assert_eq!(in_page, in_files);
        for (name, _) in starters() {
            assert!(page.contains(&format!("`{name}`")), "the page does not name {name}");
        }
    }
}
