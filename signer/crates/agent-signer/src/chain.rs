//! Talking to the chain: the account's address, its funding, and sending a
//! UserOperation. We bundle ourselves — `EntryPoint.handleOps` from the gas
//! wallet — so no third party sits between the agent and the chain.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use alloy::eips::BlockId;
use alloy::network::{Ethereum, TransactionBuilder};
use alloy::primitives::{Address, Bytes, B256, U256};
use alloy::providers::fillers::{FillerControlFlow, GasFillable, GasFiller, TxFiller};
use alloy::providers::utils::{eip1559_default_estimator, Eip1559Estimation, Eip1559Estimator};
use alloy::providers::{DynProvider, Provider, ProviderBuilder, SendableTx};
use alloy::rpc::types::TransactionRequest;
use alloy::signers::local::PrivateKeySigner;
use alloy::sol_types::{SolCall, SolEvent};
use alloy::transports::http::reqwest;
use alloy::transports::TransportResult;
use anyhow::{anyhow, bail, Context, Result};

use crate::abi::{
    IDemoCounter, IEntryPoint, IKernel, IKernelFactory, IP256ValidatorView, ISafeNonceAssert, IWhitelistPaymaster,
};
use crate::agent::{open_signer, parse32, AgentConfig, Deployments, KeySpec, Role, VenueKind};
use crate::bundler::Bundler;
use crate::kernel::{self, PermissionId};
use crate::recovery::NO_RECOVERY_KEY;

/// Why an allow-list entry can never be installed: the agent would reach the
/// account's own administration, its EntryPoint deposit, the project's
/// modules, the policy itself or Permit2. `AgentPolicy` refuses the account,
/// the EntryPoint, the policy and Permit2 on chain as well (`ForbiddenTarget`); the CLI refuses them all
/// before anything is signed, with the reason.
/// Uniswap's Permit2 at its usual CREATE2 address (Ethereum, Base and their
/// testnets among others; not zkSync-style chains). The same constant as in
/// `AgentPolicy`: check it before supporting a new chain.
pub const PERMIT2: Address = alloy::primitives::address!("000000000022D473030F116dDEE9F6B43aC78BA3");

pub fn forbidden_target(dep: &Deployments, account: Address, target: Address, selector: [u8; 4]) -> Option<String> {
    use crate::abi::IAgentPolicyRefunds::venueReclaimCall;
    use crate::abi::IAgentPolicyTrading::orderRegisterCall;
    use crate::abi::IAgentPolicyX402::{x402AuthorizeCall, x402ReclaimCall};
    // a module's install hooks, on any target: a module keys what they do on
    // `msg.sender`, the account, so through them the account's own modules
    // would take a new key or lose theirs (`AgentPolicy` refuses them too)
    if selector == MODULE_ON_INSTALL || selector == MODULE_ON_UNINSTALL {
        return Some("a module's install hook (`onInstall`/`onUninstall`): through it the account's own modules would take a new key or lose theirs".into());
    }
    let mut modules: Vec<(Option<Address>, &str)> = vec![
        (Some(dep.p256_validator), "the root validator: the agent could replace the owner key"),
        (dep.p256_recovery_validator, "the recovery validator: the agent could replace the recovery key"),
        (dep.timelocked_recovery_validator, "the recovery validator with a delay: the agent could replace the recovery key"),
        (Some(dep.p256_signer), "the permission signer: the agent could swap its own key"),
        (Some(dep.kernel), "the Kernel implementation"),
        (Some(dep.kernel_factory), "the account factory"),
        (dep.kernel_factory_staker, "the account factory's staker"),
    ];
    // the hybrid experiment's signers, one per scheme, where the deployments file names them (#374)
    #[cfg(feature = "hybrid-experimental")]
    modules.extend(crate::hybrid::Scheme::ALL.iter().map(|scheme| {
        (
            dep.other.get(scheme.signer_key()).and_then(|v| v.as_str()).and_then(|s| s.parse().ok()),
            "the hybrid permission signer: the agent could swap its own keys",
        )
    }));
    // earlier instances keep the keys of the accounts and permissions not moved yet
    for (name, why) in [
        ("p256Validator", "an earlier root validator: the agent could replace the owner key"),
        ("p256RecoveryValidator", "an earlier recovery validator: the agent could replace the recovery key"),
        ("timelockedP256RecoveryValidator", "an earlier recovery validator: the agent could replace the recovery key"),
        ("p256Signer", "an earlier permission signer: the agent could swap the key of a permission on it"),
        ("kernelFactoryStaker", "an earlier staker of the account factory"),
    ] {
        modules.extend(dep.superseded(name).into_iter().map(|a| (Some(a), why)));
    }
    if target == account {
        return Some("the account itself: the agent could grant itself access, replace the root key or execute as root".into());
    }
    if target == dep.entry_point {
        return Some("the EntryPoint: the agent could withdraw the account's deposit".into());
    }
    if target == PERMIT2 {
        return Some("Permit2: through its own `approve` the agent could hand a token's allowance to any address, past the token's limits and payee list; the policy does not meter Permit2 yet".into());
    }
    if target == dep.agent_policy {
        let own = selector == x402AuthorizeCall::SELECTOR
            || selector == x402ReclaimCall::SELECTOR
            || selector == orderRegisterCall::SELECTOR
            || selector == venueReclaimCall::SELECTOR;
        return (!own).then(|| "the policy itself, outside its x402, order and refund entry points".to_string());
    }
    modules.iter().find(|(a, _)| *a == Some(target)).map(|(_, why)| why.to_string())
}

/// `onInstall(bytes)` and `onUninstall(bytes)` of an ERC-7579 module.
pub const MODULE_ON_INSTALL: [u8; 4] = [0x6d, 0x61, 0xfe, 0x70];
pub const MODULE_ON_UNINSTALL: [u8; 4] = [0x8a, 0x91, 0xb0, 0xe3];

/// Why an allow-list entry is a place of one of the config's venues: the
/// venue's own contract or its decoder (there the agent could sign any
/// order, past the decoder) or its spender (it holds the owner's allowance
/// of the sold tokens). `AgentPolicy` refuses all three on chain as well,
/// under every mandate of the account (`venuePlace`).
pub fn venue_target(venues: &std::collections::HashMap<Address, VenueOnChain>, target: Address) -> Option<String> {
    if let Some((decoder, v)) = venues.iter().find(|(d, v)| **d == target || v.place == target) {
        return Some(format!("the venue of decoder {decoder} itself ({}): there the agent could sign any order, past the decoder; it places orders through the policy's `orderRegister` only", v.place));
    }
    venues.iter().find(|(_, v)| v.spender == target).map(|(decoder, _)| {
        format!("the spender of the venue of decoder {decoder}: it holds the owner's allowance of the tokens sold there, and through it they would leave past their limits and payee lists")
    })
}

/// Stands in for the real signature while a bundler estimates gas: the same
/// length, plausible non-zero scalars, never valid. Our validators report a
/// wrong signature as failed instead of reverting, so the simulation runs to
/// the end and the hardware signs only once, over the final gas fields.
const PLACEHOLDER_SIGNATURE: hw_signer::Signature = hw_signer::Signature { r: [0x11; 32], s: [0x22; 32] };

/// The verification gas sent with a token paymaster: its price read and the
/// token's `transferFrom` (Circle's guide uses the same figure).
const TOKEN_PAYMASTER_VERIFICATION_GAS: u128 = 200_000;
/// Added to a token paymaster's own `additionalGasCharge` for its `postOp`.
const TOKEN_PAYMASTER_POST_OP_MARGIN: u128 = 15_000;


/// Secrets come from the environment (optionally a `.env` file), never from
/// the agent config: `BASE_SEPOLIA_RPC_URL` (or `RPC_URL`) and, optionally,
/// `GAS_WALLET_KEYFILE`, a file holding the hex key of a small hot wallet that
/// submits `handleOps` itself and funds things. Without it, operations go
/// through a bundler and the wallet-paid commands are unavailable.
pub struct Env {
    pub rpc_url: String,
    pub gas_key: Option<[u8; 32]>,
    /// `BUNDLER_URL`: when set (or overridden by `--bundler`), operations go
    /// through an ERC-4337 bundler instead of our own `handleOps`.
    pub bundler_url: Option<String>,
    /// `GAS_TOKEN_PAYMASTER`: another party's paymaster that takes a token
    /// from the account for its gas, through an allowance the owner gave it
    /// (Circle Paymaster). When set, the agent's operations go with it.
    pub token_paymaster: Option<Address>,
    /// `RPC_TIMEOUT_SECS`: the most one request to the chain's RPC or to the
    /// bundler may take (issue #370). Past it the request is an error, so an
    /// endpoint that accepts and never answers ends a command, or a call of
    /// the MCP server, which nobody can interrupt, instead of hanging it.
    pub rpc_timeout: Duration,
    /// `TX_WAIT_SECS`: the most a command waits for a transaction it sent
    /// from the gas wallet to be in a block (issue #840). `RPC_TIMEOUT_SECS`
    /// bounds one request and not this wait: a node that takes a transaction
    /// and does not mine it answers every request. Past it the command ends
    /// with what is still out ([`NotMined`]).
    pub tx_wait: Duration,
}

/// The default of `RPC_TIMEOUT_SECS`: generous, so that one chunk of a slow
/// public RPC's `eth_getLogs` (`x402 reclaim`) still fits.
const DEFAULT_RPC_TIMEOUT: Duration = Duration::from_secs(120);

/// The default of `TX_WAIT_SECS`: many blocks of the slowest chain the tool
/// is used on, so that a fee the market passes for a minute still lands.
const DEFAULT_TX_WAIT: Duration = Duration::from_secs(300);

/// A setting that is a whole number of seconds, at least 1, or its default.
fn seconds_of(name: &str, default: Duration) -> Result<Duration> {
    match std::env::var(name) {
        Ok(s) => match s.trim().parse::<u64>() {
            Ok(secs) if secs >= 1 => Ok(Duration::from_secs(secs)),
            _ => bail!("{name} {s:?}: a whole number of seconds, at least 1"),
        },
        Err(_) => Ok(default),
    }
}

impl Env {
    /// The RPC alone, for a command that only reads the chain: no gas wallet's
    /// key is read, and none has to be configured.
    pub fn chain_only(env_file: Option<&Path>) -> Result<Self> {
        if let Some(path) = env_file {
            dotenvy::from_path(path).with_context(|| format!("loading {}", path.display()))?;
        }
        let rpc_url = std::env::var("BASE_SEPOLIA_RPC_URL")
            .or_else(|_| std::env::var("RPC_URL"))
            .context("set BASE_SEPOLIA_RPC_URL or RPC_URL")?;
        Self::of_rpc(rpc_url, None)
    }

    /// The same with the RPC's URL given by the caller (`permission read
    /// --rpc`): the env file, if any, still gives `RPC_TIMEOUT_SECS`.
    pub fn of_rpc(rpc_url: String, env_file: Option<&Path>) -> Result<Self> {
        if let Some(path) = env_file {
            dotenvy::from_path(path).with_context(|| format!("loading {}", path.display()))?;
        }
        let rpc_timeout = seconds_of("RPC_TIMEOUT_SECS", DEFAULT_RPC_TIMEOUT)?;
        let tx_wait = seconds_of("TX_WAIT_SECS", DEFAULT_TX_WAIT)?;
        Ok(Self { rpc_url, gas_key: None, bundler_url: None, token_paymaster: None, rpc_timeout, tx_wait })
    }

    /// A provider for reads alone, with no wallet and no session: each
    /// request ends after `RPC_TIMEOUT_SECS`, as a session's do (#370).
    pub fn reader(&self) -> Result<DynProvider> {
        let http = reqwest::Client::builder().timeout(self.rpc_timeout).build().context("building the RPC's HTTP client")?;
        let rpc_url: reqwest::Url = self.rpc_url.parse().context("the RPC URL is not a URL")?;
        // what it reads behind one answer is of one block (#834); the end of the run holds it against the chain
        let one_block = crate::decision::OneBlock::default();
        let provider = ProviderBuilder::new().layer(one_block.clone()).connect_reqwest(http, rpc_url).erased();
        one_block.over(&provider);
        Ok(provider)
    }

    pub fn load(env_file: Option<&Path>, bundler_override: Option<&str>) -> Result<Self> {
        let chain = Self::chain_only(env_file)?;
        let gas_key = match std::env::var("GAS_WALLET_KEYFILE") {
            Ok(keyfile) => {
                let hex = std::fs::read_to_string(&keyfile).with_context(|| format!("reading {keyfile}"))?;
                Some(parse32(hex.trim())?)
            }
            Err(_) => None,
        };
        let bundler_url = bundler_override.map(str::to_owned).or_else(|| std::env::var("BUNDLER_URL").ok());
        if gas_key.is_none() && bundler_url.is_none() {
            bail!("set BUNDLER_URL (operations go through a bundler) or GAS_WALLET_KEYFILE (submit them ourselves)");
        }
        let token_paymaster = match std::env::var("GAS_TOKEN_PAYMASTER") {
            Ok(a) => Some(a.trim().parse::<Address>().with_context(|| format!("GAS_TOKEN_PAYMASTER {a:?} is not an address"))?),
            Err(_) => None,
        };
        Ok(Self { gas_key, bundler_url, token_paymaster, ..chain })
    }
}

/// The permission the config describes and, when the owner's public key is
/// configured, the account's `initialize` data. Only public keys are needed —
/// and the owner's comes from the config, never from opening the owner's key:
/// the agent's operations must run where that key cannot be reached
/// (docs/KEY_POLICY.md rule 3). Root operations open it, in `send_raw_at`.
pub fn account_material(
    cfg: &AgentConfig,
    dep: &Deployments,
    domains: &std::collections::HashMap<Address, B256>,
    trading: &kernel::Trading,
    shapes: &[(Address, B256)],
    carry: Option<&kernel::Carry>,
    gas: Option<&kernel::Gas>,
) -> Result<(Bytes, Option<Bytes>)> {
    let agent_key = match &cfg.agent_public_key {
        Some(pk) => pk.parse("agentPublicKey")?,
        None => open_signer(&cfg.agent, Role::Agent)?.public_key()?,
    };
    let perm = cfg.permission_id()?;
    let face = cfg.policy.native_face.map(|f| (f.token, f.decimals));
    let params = cfg.policy_params(domains)?;
    // `carry`: a rotation that continues the old permission's spent amounts (#287); with a
    // total over the mandate's life the twenty-one-word form (#470), with a gas price ceiling
    // the twenty-two-word one (#514), and without either the bytes of the earlier forms
    let permission_data = kernel::permission_data_gassed(
        dep.agent_policy,
        &params,
        trading,
        shapes,
        face,
        carry,
        &cfg.totals()?,
        gas,
        dep.p256_signer,
        &agent_key,
    );
    // The hybrid experiment: the signer's entry is the pair's, with the second key's
    // proof that it can sign (`crate::hybrid`). The proof names the account.
    #[cfg(feature = "hybrid-experimental")]
    let permission_data = match &cfg.second_key {
        None => permission_data,
        Some(spec) => {
            let account = cfg.account.context(
                "a permission with a second key goes to an existing account (`permission add` or `rotate`, with \"account\" pinned in the config): \
                 the second key signs the account's address before it is installed, so an account is created as today and then given the pair",
            )?;
            let signer = cfg.signer_module(dep)?;
            let second = crate::hybrid::SecondKey::open(spec)?;
            let second_public = second.public_key()?;
            let proof = second.sign(&crate::hybrid::install_digest(dep.chain_id, signer, account, perm, &agent_key, &second_public))?;
            kernel::with_signer(&permission_data, signer, &crate::hybrid::install_data(&agent_key, &second_public, &proof))
                .context("the permission's data holds no signer's entry")?
        }
    };
    let owner_key = cfg.owner_public_key.as_ref().map(|pk| pk.parse("ownerPublicKey")).transpose()?;
    // #647: the quick start has the owner key's halves pasted by hand after two `key create`;
    // the agent key's pasted there would make the agent's key the account's root key
    if owner_key == Some(agent_key) {
        anyhow::bail!("{}", crate::agent::OWNER_KEY_IS_THE_AGENTS);
    }
    let init_data = match owner_key {
        Some(key) if cfg.owner_key_only() => Some(kernel::init_data_owner_key_only(dep.p256_validator, &key)),
        Some(key) => Some(kernel::init_data(dep.p256_validator, &key, perm, permission_data.clone())),
        None => None,
    };
    Ok((permission_data, init_data))
}

impl Session {
    /// The agent's public key as the config gives it: `agentPublicKey`, or the
    /// key itself opened for its public half. `None` where neither is at hand
    /// on this machine; the caller says so. A session comes up through
    /// [`account_material`], which takes the key the same way, so a session
    /// that exists has it.
    pub fn agent_key_if_readable(&self) -> Result<Option<hw_signer::PublicKey>> {
        Ok(match &self.cfg.agent_public_key {
            Some(pk) => Some(pk.parse("agentPublicKey")?),
            None => open_signer(&self.cfg.agent, Role::Agent).and_then(|s| Ok(s.public_key()?)).ok(),
        })
    }

    /// #653: a root change to the agent's key hands the account to it, as
    /// creating the account with that key would (#647): the mandate bounds
    /// nothing when its agent holds the root. The proof of possession does
    /// not catch it, since the agent's key can sign. Compared before the
    /// challenge is printed, so nothing is asked of any key for it.
    pub fn new_root_stands_apart(&self, key: &hw_signer::PublicKey) -> Result<()> {
        match self.agent_key_if_readable()? {
            Some(agent) if agent == *key => bail!(
                "the new root key is the agent's key: the account would answer to the agent alone, and the mandate would bound \
                 nothing. The root goes to a key of the owner's; check what was given as --public-key or --new-key. Nothing sent\n  {}",
                key_text(key, "  ")
            ),
            Some(_) => Ok(()),
            None => {
                eprintln!("the agent's key could not be opened here; the new root key is not compared with it");
                Ok(())
            }
        }
    }
}

/// Which key signs an operation, and on which validation path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignAs {
    /// The agent key under its permission (the mandate applies).
    Agent,
    /// The owner key on the root path.
    Owner,
    /// The recovery key on its own validator, named here: `changeRootValidator`
    /// only. The validator is chosen once, and that choice serves the call,
    /// the nonce key and the check of the key (#816).
    Recovery(Address),
    /// The recovery key on the root path, after it took root over.
    RecoveryAsRoot,
}

impl SignAs {
    fn from_root(as_root: bool) -> Self {
        if as_root {
            SignAs::Owner
        } else {
            SignAs::Agent
        }
    }
}

/// One entry of an install, with what the chain says of it now: a line of
/// `permission show --installed` and of `permission read`.
pub(crate) struct Entry {
    pub key: EntryKey,
    pub label: &'static str,
    pub what: String,
    /// `None` where the policy has no view to ask.
    pub held: Option<bool>,
}

/// What an entry is, for a reader that holds it to something else: the
/// config, or a list of its own.
pub(crate) enum EntryKey {
    Allow(Address, alloy::primitives::FixedBytes<4>),
    Token(Address),
    /// A payee of a token's list, or of an id's under its `idAsset`.
    Payee(Address, Address),
    /// A token, or an id of an ERC-6909 contract, installed without a payee
    /// list: `open` where the install allows a transfer of it (or x402 in
    /// it), and paid to nobody otherwise (#514).
    NoPayees { token: Address, id: Option<U256>, open: bool },
    Period(u32),
    Venue(Address),
    TokenId(Address, U256),
    ShapeJudge(Address),
    Paymaster(Address, Address, u128),
    MaxFeePerGas(u64),
    NativeFace(Address, u8),
    Total,
    TokenTotal(Address),
    IdTotal(Address, U256),
}

/// The closing note of a list of an install's entries: what it rests on
/// that the install read is the permission's last.
pub(crate) fn install_note(from_block: Option<u64>, (start, end): (u64, u64)) -> String {
    format!(
        "(every entry of that install is listed, and the policy adds none after an install. That it is the permission's \
         last install rests on the RPC: {})",
        if from_block.is_some() {
            format!("its logs for the blocks {start}..{end}")
        } else {
            format!("the policy's state at earlier blocks, which puts the install in block {start}, and that block's logs")
        }
    )
}

/// The line that says `module` is paused for the permission `id32` of
/// `account` on `policy`, and by whom (#264); `None` where it is not.
pub(crate) async fn pause_line(provider: &DynProvider, policy: Address, account: Address, id32: B256, module: Address) -> Result<Option<String>> {
    let guard = crate::abi::IAgentPolicyGuardian::new(policy, provider.clone());
    // a policy from before pauses, or from before the second view, answers nothing
    if answer(guard.paused(account, id32, module).call().await)? != Some(true) {
        return Ok(None);
    }
    let by = match answer(guard.pauseFlags(account, id32, module).call().await)? {
        Some(f) if f.byOwner && f.byGuardian => " (paused by the owner and the guardian)",
        Some(f) if f.byOwner => " (paused by the owner: the guardian cannot lift it)",
        Some(f) if f.byGuardian => " (paused by the guardian)",
        _ => "",
    };
    Ok(Some(format!("PAUSE module          {module}: the policy refuses its calls until the pause is lifted{by}")))
}

/// What reads an account's installs from a chain: a provider, the account
/// and the chain's EntryPoint. No config and no deployments file, so that
/// `permission read` (#671) reads another account's mandate the way
/// `permission show --installed` reads this one's; a [`Session`] has one for
/// its own account ([`Session::reader`]).
pub(crate) struct Reader {
    pub provider: DynProvider,
    pub chain_id: u64,
    pub account: Address,
    pub entry_point: Address,
    /// The account factory and its stakers as a deployments file at hand
    /// names them, beside those of the build's own.
    pub factories: Vec<Address>,
}

impl Reader {
    /// Whether `address` is the account factory or a staker of it.
    fn is_factory(&self, address: Address) -> bool {
        self.factories.contains(&address)
            || owner_core::facts::recorded_as(self.chain_id, address).is_some_and(|key| key.starts_with("kernelFactory"))
    }

    /// The calls this account was created with by the call `input` of `to`:
    /// none where `to` is not the factory or a staker of it, or where the
    /// data creates another account. Any contract can be called with input
    /// that reads as a creation (#779).
    async fn created_with(&self, to: Address, input: &[u8]) -> Result<Vec<Bytes>> {
        let Some((factory, data, salt)) = creation(to, input) else { return Ok(Vec::new()) };
        if !self.is_factory(to) || !self.is_factory(factory) {
            return Ok(Vec::new());
        }
        let made = IKernelFactory::new(factory, self.provider.clone()).getAddress(data.clone(), salt).call().await?;
        Ok(if made == self.account { init_config(&data) } else { Vec::new() })
    }

    /// The topics of the policy's event of an installation of `id32` for this account.
    fn install_topics(&self, id32: B256) -> [B256; 3] {
        [crate::abi::IAgentPolicyEvents::AgentPolicySet::SIGNATURE_HASH, B256::left_padding_from(self.account.as_slice()), id32]
    }

    /// The signing domain a token's limit holds on chain: zero when x402 is
    /// off for the token. `tokenLimit` returns it as its last word, after
    /// `set` and, since payee lists, `payeesOnly`; the typed call above reads
    /// the first four words only.
    pub(crate) async fn token_limit_domain(&self, policy: Address, id32: B256, token: Address) -> Result<B256> {
        let mut call = Vec::with_capacity(100);
        call.extend_from_slice(&alloy::primitives::keccak256("tokenLimit(address,bytes32,address)")[..4]);
        call.extend_from_slice(&B256::left_padding_from(self.account.as_slice()).0);
        call.extend_from_slice(&id32.0);
        call.extend_from_slice(&B256::left_padding_from(token.as_slice()).0);
        let raw = self.provider.call(TransactionRequest::default().with_to(policy).with_input(Bytes::from(call))).await?;
        // the fifth word before payee lists, the sixth since (PolicyStorage.sol, `TokenLimit`)
        let word = |i: usize| raw.chunks_exact(32).nth(i).map(B256::from_slice);
        Ok(match raw.chunks_exact(32).count() {
            5 => word(4),
            n if n >= 6 => word(5),
            _ => None,
        }
        .unwrap_or_default())
    }

    /// `configs(account, id)` on a policy: `validUntil`, `epoch`,
    /// `maxValuePerOp`, `budget`, `spent` and, since #287, `validAfter`, a
    /// word each. Sent raw, since the versions differ in the words they
    /// return.
    pub(crate) fn configs_request(&self, policy: Address, id32: B256) -> TransactionRequest {
        let mut call = Vec::with_capacity(68);
        call.extend_from_slice(&alloy::primitives::keccak256("configs(address,bytes32)")[..4]);
        call.extend_from_slice(&B256::left_padding_from(self.account.as_slice()).0);
        call.extend_from_slice(&id32.0);
        TransactionRequest::default().with_to(policy).with_input(Bytes::from(call))
    }

    /// The block the permission's installation of now was made in: the first
    /// where the policy holds it. An id's `epoch` counts its uninstalls and
    /// its `validUntil` is zero from an uninstall to the next install
    /// (`AgentPolicy.onUninstall`), so "this epoch, and installed" is false
    /// before that block and true from it on. The search steps back from the
    /// latest block by steps that double until it is false, then halves the
    /// last step: about twice the logarithm of how far back the install is
    /// (some thirty reads for one a day old on a chain of two-second blocks),
    /// and only of blocks from shortly before the install on, which a node
    /// that keeps recent state alone still serves (#405: Sepolia's public
    /// RPC). A step that lands before the oldest block the RPC serves is
    /// taken back by halves; an install from before that block is an error
    /// that names `--from-block`.
    pub(crate) async fn install_block(&self, policy: Address, id32: B256, latest: u64) -> Result<u64> {
        let request = self.configs_request(policy, id32);
        // (validUntil, epoch); zero where the policy has no code yet
        let at = |n: u64| {
            let request = request.clone();
            async move {
                let raw = self.provider.call(request).block(BlockId::number(n)).await.with_context(|| {
                    format!(
                        "the block of the permission's install is found from the chain's earlier state, and the RPC did not answer \
                         for block {n}. `--from-block` with the block of the transaction that installed it, or an earlier one, reads \
                         the policy's logs from there instead"
                    )
                })?;
                let word = |i: usize| raw.chunks_exact(32).nth(i).map(U256::from_be_slice).unwrap_or_default();
                Ok::<_, anyhow::Error>((word(0), word(1)))
            }
        };
        let (until, epoch) = at(latest).await?;
        if until.is_zero() {
            bail!("the policy {policy} holds no installation of this permission at block {latest}");
        }
        // Back from the latest block, by steps that double, to a block before the install. A
        // step can overshoot past the oldest block the RPC serves while the install is inside
        // what it serves (a node keeping recent state alone): a block it does not answer for
        // halves the distance back to the last block known in force, until a block before the
        // install is answered, or no block between the two is left.
        let (mut lo, mut hi, mut step) = (0u64, latest, 1u64);
        // the newest block the RPC did not answer for, with its error
        let mut unserved: Option<(u64, anyhow::Error)> = None;
        loop {
            let floor = unserved.as_ref().map_or(0, |(b, _)| b.saturating_add(1));
            let probe = hi.saturating_sub(step).max(floor);
            if probe == hi {
                match unserved {
                    Some((_, e)) => return Err(e),
                    None => break,
                }
            }
            match at(probe).await {
                Ok((until, then)) if !until.is_zero() && then == epoch => {
                    hi = probe;
                    step = step.saturating_mul(2);
                }
                Ok(_) => {
                    lo = probe.checked_add(1).context("the block number is at its largest")?;
                    break;
                }
                Err(e) => {
                    step = hi.abs_diff(probe).checked_div(2).unwrap_or(0).max(1);
                    unserved = Some((probe, e));
                }
            }
        }
        while lo < hi {
            let mid = lo.midpoint(hi);
            let (until, then) = at(mid).await?;
            if !until.is_zero() && then == epoch {
                hi = mid;
            } else {
                lo = mid.checked_add(1).context("the block number is at its largest")?;
            }
        }
        Ok(hi)
    }

    /// Where the permission `id` was last installed: its policy, the
    /// transaction, that transaction's block, and the blocks whose logs were
    /// read for it; `None` when it is not installed.
    pub(crate) async fn find_install(&self, id: PermissionId, from_block: Option<u64>) -> Result<Option<(Address, B256, u64, (u64, u64))>> {
        let id32 = B256::right_padding_from(id.as_slice());
        let pc = IKernel::new(self.account, self.provider.clone()).permissionConfig(id).call().await?;
        let policy = match pc.policyData.as_slice() {
            [] => return Ok(None),
            [one] => Address::from_slice(&one[2..]),
            more => bail!("the permission {id} has {} policy modules: `--installed` reads a permission with one", more.len()),
        };

        // The last install of this id on this policy for this account: in the block the policy's
        // state puts it in, or, with `--from-block`, in the logs from that block on
        let latest = self.provider.get_block_number().await?;
        let (start, end) = match from_block {
            Some(from) => (from, latest),
            None => {
                let at = self.install_block(policy, id32, latest).await?;
                (at, at)
            }
        };
        let Some((hash, block)) = self.last_install(policy, id32, start, end).await? else {
            bail!(
                "no install of the permission {id} on the policy {policy} in the logs of the blocks {start}..{end}: its entries \
                 cannot be listed{}",
                if from_block.is_some() {
                    ". `--from-block` with the block of the transaction that installed it, or an earlier one, reads further back"
                } else {
                    ", though the policy's state puts its install in that block"
                }
            );
        };
        Ok(Some((policy, hash, block, (start, end))))
    }

    /// The last install of the permission `id32` on `policy` for this account
    /// in the policy's logs of the blocks `start..=end`: its transaction and
    /// its block. `None` when those logs hold none; a log read that fails is
    /// an error, never `None`.
    pub(crate) async fn last_install(&self, policy: Address, id32: B256, start: u64, end: u64) -> Result<Option<(B256, u64)>> {
        let topics = self.install_topics(id32);
        let base = alloy::rpc::types::Filter::new().address(policy).event_signature(topics[0]).topic1(topics[1]).topic2(topics[2]);
        let (logs, _) = crate::x402::scan_in_chunks(start, end, |lo, hi| {
            let filter = base.clone().from_block(lo).to_block(hi);
            async move { Ok(self.provider.get_logs(&filter).await?) }
        })
        .await?;
        // the RPC's answer is held to the question asked
        Ok(logs
            .iter()
            .filter(|l| l.address() == policy && l.topics().get(..3) == Some(&topics[..]))
            .max_by_key(|l| (l.block_number, l.log_index))
            .and_then(|l| Some((l.transaction_hash?, l.block_number?))))
    }

    /// The account's calls of itself in an operation: the self-calls of its
    /// `execute` (or its call itself), and those of the account's creation,
    /// which Kernel's `initialize` runs from `initConfig`.
    pub(crate) fn self_calls(&self, init_code: &[u8], call_data: &Bytes) -> Vec<Bytes> {
        let mut calls = self.calls_of_itself(call_data);
        if let Some((_, data, _)) = creation(Address::ZERO, init_code.get(20..).unwrap_or_default()) {
            calls.extend(init_config(&data));
        }
        calls
    }

    /// The account's calls of itself in an operation's `callData`.
    fn calls_of_itself(&self, call_data: &Bytes) -> Vec<Bytes> {
        match kernel::decode_execute(call_data) {
            Some(batch) => batch.into_iter().filter(|c| c.0 == self.account).map(|c| c.2).collect(),
            None => vec![call_data.clone()],
        }
    }

    /// The permission data `id` was installed with on `policy` by the
    /// transaction `hash` of the block `block`, every policy entry and the
    /// signer entry, as `installValidations` carried it. Only where that
    /// transaction made one installation of it, in a call that is known to
    /// have run: of an operation that succeeded, or of this account's creation.
    /// A second one beside it, tried and refused, would be a decoy (#779).
    pub(crate) async fn installed_data(&self, id: PermissionId, policy: Address, hash: B256, block: u64) -> Result<Bytes> {
        use alloy::consensus::Transaction as _;
        let tx = self
            .provider
            .get_transaction_by_hash(hash)
            .await?
            .with_context(|| format!("the RPC has the event of the permission's install and not its transaction {hash}"))?;
        let receipt = self
            .provider
            .get_transaction_receipt(hash)
            .await?
            .with_context(|| format!("the RPC has the event of the permission's install and not the receipt of its transaction {hash}"))?;
        let logs = receipt.inner.logs();
        let topics = self.install_topics(B256::right_padding_from(id.as_slice()));
        let made = logs.iter().filter(|l| l.address() == policy && l.topics().get(..3) == Some(&topics[..])).count();
        let mut calls: Vec<Bytes> = Vec::new();
        if tx.to() == Some(self.entry_point) {
            let succeeded: Vec<B256> = logs
                .iter()
                .filter(|l| l.address() == self.entry_point)
                .filter_map(|l| IEntryPoint::UserOperationEvent::decode_log(&l.inner).ok())
                .filter(|ev| ev.success)
                .map(|ev| ev.userOpHash)
                .collect();
            for op in handed_operations(tx.to(), tx.input(), self.entry_point).iter().filter(|op| op.sender == self.account) {
                // the account's creation stands whatever becomes of the operation's own calls
                if let (Some(to), Some(input)) = (op.initCode.get(..20), op.initCode.get(20..)) {
                    calls.extend(self.created_with(Address::from_slice(to), input).await?);
                }
                if succeeded.contains(&owner_core::user_op::user_op_hash(&Session::packed(op), self.entry_point, self.chain_id)) {
                    calls.extend(self.calls_of_itself(&op.callData));
                }
            }
        } else if let Some(to) = tx.to() {
            // the account's creation by a plain call of the factory or of the staked factory (`account create`)
            calls = self.created_with(to, tx.input()).await?;
        }
        let mut found: Vec<Bytes> = permission_installs(&calls).into_iter().filter(|(of, _)| *of == id).map(|(_, data)| data).collect();
        match (found.pop(), found.len(), made) {
            (Some(data), 0, 1) => Ok(data),
            (None, ..) => bail!(
                "the permission {id} was last installed by the transaction {hash} (block {block}), which is neither an operation of \
                 the account through the EntryPoint {} that names the install among its own calls nor the account's creation by the \
                 factory: its entries cannot be read from it, and nothing is listed",
                self.entry_point
            ),
            (Some(_), others, _) => bail!(
                "the permission {id} was last installed by the transaction {hash} (block {block}), which installs it {made} time(s) by the \
                 policy's events and {} time(s) in the calls it carries: which of them is in force cannot be told, and nothing is listed",
                others.saturating_add(1)
            ),
        }
    }

    /// The mandate the config's permission was installed with on `policy` by
    /// the transaction `hash` of the block `block`, read from that
    /// transaction; `scanned` are the blocks whose logs gave the install.
    pub(crate) async fn read_install(&self, id: PermissionId, policy: Address, hash: B256, block: u64, scanned: (u64, u64)) -> Result<Installed> {
        use alloy::sol_types::SolValue as _;
        use owner_core::review::{mandate_terms, MandatePlace};
        let data = self.installed_data(id, policy, hash, block).await?;
        let found_in = format!("the permission {id} was last installed by the transaction {hash} (block {block})");
        // Kernel's permission data: `flag(2) ‖ module(20) ‖ initData` for each module, the policy's among them
        let entries = Vec::<Bytes>::abi_decode(&data).unwrap_or_default();
        let Some(init) = entries.iter().find(|e| e.get(2..22) == Some(policy.as_slice())).and_then(|e| e.get(22..)) else {
            bail!("{found_in}, and its data has no entry for the policy {policy}: nothing is listed");
        };
        // every form the policy takes: what it does not enforce is not confirmed below
        let place = MandatePlace {
            account: self.account,
            entry_point: self.entry_point,
            policy,
            payees_enforced: true,
            trading_enforced: true,
            ids_enforced: true,
            shapes_enforced: true,
            face_enforced: true,
            carry_enforced: true,
        };
        let terms = mandate_terms(init, &place, &|a| a.to_string())
            .map_err(|why| anyhow!("{found_in}, and the policy's parameters in it are not read as a mandate: {why}"))?;
        Ok(Installed { policy, hash, block, terms, scanned })
    }

    /// Every entry of the mandate `terms` that `policy` holds for the
    /// permission `id`, each read back from the chain as it stands now, in
    /// the order `permission show --installed` lists them. `held` is `None`
    /// where the policy has no view to ask.
    pub(crate) async fn entries(&self, id: PermissionId, policy: Address, terms: &owner_core::review::MandateTerms) -> Result<Vec<Entry>> {
        use crate::abi::IAgentPolicyView;
        let id32 = B256::right_padding_from(id.as_slice());
        let mut out = Vec::new();
        let view = IAgentPolicyView::new(policy, self.provider.clone());
        for (target, selector) in &terms.allow {
            let held = view.isAllowed(self.account, id32, *target, *selector).call().await?;
            out.push(Entry { key: EntryKey::Allow(*target, *selector), label: "allow", what: format!("{target} {selector}"), held: Some(held) });
        }
        for (token, max, budget, domain) in &terms.tokens {
            let held = match answer(view.tokenLimit(self.account, id32, *token).call().await)? {
                Some(l) => {
                    l.set
                        && U256::from(l.maxPerOp) == *max
                        && U256::from(l.budget) == *budget
                        && self.token_limit_domain(policy, id32, *token).await? == *domain
                }
                None => false,
            };
            let what = format!("{token} {max} per operation, {budget} budget, x402 {}", if domain.is_zero() { "off" } else { "on" });
            out.push(Entry { key: EntryKey::Token(*token), label: "token", what, held: Some(held) });
        }
        // a list is in force when an address nobody listed is refused
        let probe = Address::from_slice(&alloy::primitives::keccak256(b"agent-keys: not a payee")[12..]);
        for (token, list) in &terms.payees {
            let closed = answer(view.payeeAllowed(self.account, id32, *token, probe).call().await)? == Some(false);
            // an id's list is under its `idAsset` (#514): named by its contract and id
            let named = match terms.ids.iter().find(|i| owner_core::kernel::id_asset(i.0, i.1) == *token) {
                Some((contract, of, ..)) => format!("{contract} id {of}"),
                None => token.to_string(),
            };
            for payee in list {
                let held = closed && answer(view.payeeAllowed(self.account, id32, *token, *payee).call().await)? == Some(true);
                out.push(Entry { key: EntryKey::Payee(*token, *payee), label: "payee", what: format!("{named} -> {payee}"), held: Some(held) });
            }
        }
        // an id installed without a list: paid to nobody, or open where its contract's transfer is allowed (#514)
        for (contract, of, ..) in &terms.ids {
            if terms.payees.iter().any(|p| p.0 == owner_core::kernel::id_asset(*contract, *of)) {
                continue;
            }
            let open = terms.allow.iter().any(|(t, s)| t == contract && ID_TRANSFERS.contains(&s.0));
            let what = if open {
                format!("{contract} id {of}: installed open, anyone the agent picks may receive it")
            } else {
                format!("{contract} id {of}: none, paid to nobody: the install lists no transfer of its contract")
            };
            out.push(Entry { key: EntryKey::NoPayees { token: *contract, id: Some(*of), open }, label: "payees", what, held: None });
        }
        // a token installed without a list: paid to nobody, or open where a transfer of it or x402 is allowed (#514)
        for (token, _, _, domain) in &terms.tokens {
            if terms.payees.iter().any(|p| p.0 == *token) {
                continue;
            }
            let open = !domain.is_zero() || terms.allow.iter().any(|(t, s)| t == token && TRANSFERS.contains(&s.0));
            let what = if open {
                format!("{token}: installed open, anyone the agent picks may be paid")
            } else {
                format!("{token}: none, paid to nobody: the install lists no transfer of it and no x402 in it")
            };
            out.push(Entry { key: EntryKey::NoPayees { token: *token, id: None, open }, label: "payees", what, held: None });
        }
        if let Some((period, venues)) = &terms.trading {
            let trading = crate::abi::IAgentPolicyTrading::new(policy, self.provider.clone());
            let held = answer(trading.period(self.account, id32).call().await)?.is_some_and(|on| on.seconds_ == *period);
            out.push(Entry { key: EntryKey::Period(*period), label: "period", what: format!("{period} s"), held: Some(held) });
            for (decoder, code, config) in venues {
                let held = answer(trading.venue(self.account, id32, *decoder).call().await)?
                    .is_some_and(|pin| pin.codeHash == *code && pin.configHash == *config);
                let what = format!("{decoder} code {code} config {config}");
                out.push(Entry { key: EntryKey::Venue(*decoder), label: "venue", what, held: Some(held) });
            }
        }
        let ids = crate::abi::IAgentPolicyIds::new(policy, self.provider.clone());
        for (token, of, max, budget) in &terms.ids {
            // an id's limit is a token's limit under the id's key
            let held = match answer(ids.idAsset(*token, *of).call().await)? {
                Some(key) => answer(view.tokenLimit(self.account, id32, key).call().await)?
                    .is_some_and(|l| l.set && U256::from(l.maxPerOp) == *max && U256::from(l.budget) == *budget),
                None => false,
            };
            let what = format!("{token} id {of} {max} per operation, {budget} budget");
            out.push(Entry { key: EntryKey::TokenId(*token, *of), label: "token id", what, held: Some(held) });
        }
        for (judge, code) in &terms.shapes {
            // the policy has no view of a judge's pin
            out.push(Entry { key: EntryKey::ShapeJudge(*judge), label: "shape judge", what: format!("{judge} code {code}"), held: None });
        }
        // the paymasters the install named (#514)
        let gas = crate::abi::IAgentPolicyGas::new(policy, self.provider.clone());
        for (pm, token, price) in &terms.paymasters {
            let held = answer(gas.paymaster(self.account, id32, *pm).call().await)?
                .is_some_and(|pin| pin.named && pin.token == *token && u128::try_from(pin.price).ok() == Some(*price));
            let what = format!("{pm} {}", paymaster_text(*token, *price));
            out.push(Entry { key: EntryKey::Paymaster(*pm, *token, *price), label: "paymaster", what, held: Some(held) });
        }
        // the gas price ceiling the install named (#514)
        if terms.max_fee_per_gas != 0 {
            let held = answer(gas.maxFeePerGas(self.account, id32).call().await)?.is_some_and(|c| c == terms.max_fee_per_gas);
            let what = format!("{} wei", terms.max_fee_per_gas);
            out.push(Entry { key: EntryKey::MaxFeePerGas(terms.max_fee_per_gas), label: "maxFeePerGas", what, held: Some(held) });
        }
        if let Some((token, decimals)) = terms.native_face {
            let guard = crate::abi::IAgentPolicyGuardian::new(policy, self.provider.clone());
            let held = answer(guard.nativeFace(self.account, id32).call().await)?.is_some_and(|f| f.token == token && f.decimals == decimals);
            let what = format!("{token} ({decimals} decimals)");
            out.push(Entry { key: EntryKey::NativeFace(token, decimals), label: "nativeFace", what, held: Some(held) });
        }
        // the totals over the mandate's life (#470), each read back through its view
        let on = crate::abi::IAgentPolicyTotals::new(policy, self.provider.clone());
        let totals = &terms.totals;
        if totals.native != 0 {
            let held = answer(on.total(self.account, id32).call().await)?.is_some_and(|t| t.limit == totals.native);
            out.push(Entry { key: EntryKey::Total, label: "total", what: format!("{} wei", totals.native), held: Some(held) });
        }
        for (token, total) in &totals.tokens {
            let held = answer(on.tokenTotal(self.account, id32, *token).call().await)?.is_some_and(|t| t.limit == *total);
            out.push(Entry { key: EntryKey::TokenTotal(*token), label: "token total", what: format!("{token} {total}"), held: Some(held) });
        }
        for (token, of, total) in &totals.ids {
            let held = answer(on.idTotal(self.account, id32, *token, *of).call().await)?.is_some_and(|t| t.limit == *total);
            let what = format!("{token} id {of} {total}");
            out.push(Entry { key: EntryKey::IdTotal(*token, *of), label: "token id total", what, held: Some(held) });
        }
        Ok(out)
    }
}

pub struct Session {
    pub provider: DynProvider,
    /// The one block this session's reads of state are of, until something
    /// is signed and sent on them (#834).
    pub decision: crate::decision::Decision,
    /// The hot wallet that submits `handleOps` and pays for funding, if any.
    pub gas_wallet: Option<Address>,
    /// Set when operations are delivered through a bundler RPC.
    pub bundler: Option<Bundler>,
    /// A paymaster that takes a token from the account for the gas of the
    /// agent's operations (`GAS_TOKEN_PAYMASTER`).
    pub token_paymaster: Option<Address>,
    /// The most a sent transaction is waited for (`TX_WAIT_SECS`, #840).
    pub(crate) tx_wait: Duration,
    pub cfg: AgentConfig,
    pub dep: Deployments,
    /// Kernel `initialize` data, known only when the config carries the
    /// owner's public key. Needed to derive an unpinned account and to
    /// deploy one; never obtained by opening the owner's key.
    init_data: Option<Bytes>,
    /// The agent permission described by the config (installed at creation,
    /// or the next one for a rotation).
    pub permission_data: Bytes,
    pub account: Address,
    /// `account` came from the config rather than from the factory.
    pub pinned: bool,
    /// The RPC's host and port when it is on this machine (#405): a chain
    /// read there has the public network's id and may be a fork of it or a
    /// local chain. Never the URL: an RPC's URL can carry a key.
    rpc_on_this_machine: Option<String>,
    /// What a text handed on from this session must not carry: the env's
    /// URLs and their parts that can hold a key ([`secrets_of`], #680).
    pub(crate) secrets: Vec<String>,
    /// EIP-712 domain separators of the mandate's x402 tokens.
    pub token_domains: std::collections::HashMap<Address, B256>,
    /// What the chain says of the config's venue decoders.
    pub venues: std::collections::HashMap<Address, VenueOnChain>,
    /// Why the config's Safe transaction or batch has no shape judge to pin,
    /// on a policy that takes judges (#251), or why its mandate would
    /// install and never validate (a period of one second, #568): the
    /// operations that install the mandate are refused for it, the others run.
    install_refusal: Option<String>,
    /// The notice of a withdrawn module among those the config's mandate
    /// would be installed with (#316): what installs the mandate is refused
    /// with it, the others run, a rotation off it among them.
    withdrawn_install: Option<String>,
    /// What `permission_data` was built from beyond the config: the period,
    /// venues and id limits, and the shape judges pinned. A rotation that
    /// carries the spent amounts over builds it again with them (#287).
    trading: kernel::Trading,
    shapes: Vec<(Address, B256)>,
    /// The gas terms the mandate is built with (#514), on a policy that takes
    /// them, and where the ceiling was proposed from the chain's fees rather
    /// than stated, the figure and the fee it was proposed from.
    gas: Option<kernel::Gas>,
    gas_proposed: Option<(u64, u128)>,
    /// The recovery validator `owner recover --validator` names (#812).
    pub recovery_validator: Option<Address>,
    /// The config's file, as the owner's commands a refusal prints name it
    /// (`--agent`).
    pub config_file: PathBuf,
}

/// A venue decoder as read from the chain when the session opens.
#[derive(Clone, Debug)]
pub struct VenueOnChain {
    pub code_hash: B256,
    /// The venue's own contract (CoW: the settlement).
    pub place: Address,
    /// Who takes the sell token (CoW: the vault relayer).
    pub spender: Address,
    /// The EIP-712 domain the venue's orders are signed in; zero for a
    /// venue of swaps, which signs nothing.
    pub domain: B256,
}

/// The calls of `op batch`, in the order they execute. Each `--allow
/// <token>:<spender>:<amount>` opens the batch with `approve(spender,
/// amount)` and closes it with `approve(spender, 0)`, the allowances closed
/// in the reverse of the order they were opened in; the `--call
/// <target>:<wei>:<calldata>` entries run between them, as given.
pub fn batch_calls(calls: &[String], allowances: &[String]) -> Result<Vec<(Address, U256, Bytes)>> {
    let (mut batch, closing) = allowance_legs(allowances)?;
    for entry in calls {
        let (target, wei, data) = three_parts(entry, "<target>:<wei>:<0x calldata>")?;
        let target: Address = target.parse().with_context(|| format!("the target of --call {entry}"))?;
        let wei: U256 = wei.parse().with_context(|| format!("the wei of --call {entry}"))?;
        let data = hex::decode(data.trim_start_matches("0x")).with_context(|| format!("the calldata of --call {entry}"))?;
        batch.push((target, wei, data.into()));
    }
    batch.extend(closing);
    Ok(batch)
}

/// `a:b:c`, each part trimmed; anything else is not `what`.
fn three_parts(entry: &str, what: &str) -> Result<(String, String, String)> {
    let parts: Vec<&str> = entry.split(':').collect();
    match parts.as_slice() {
        [a, b, c] => Ok((a.trim().to_string(), b.trim().to_string(), c.trim().to_string())),
        _ => bail!("`{entry}` is not {what}"),
    }
}

/// The legs each `--allow <token>:<spender>:<amount>` adds to an operation:
/// those that open it, `approve(spender, amount)` in the order given, and
/// those that close it, `approve(spender, 0)` in the reverse order. The
/// mandate accepts an approval only with its withdrawal in the same
/// operation, and charges it under the token's own limit. `op batch` and
/// `order call` put their calls between the two.
pub fn allowance_legs(allowances: &[String]) -> Result<(Vec<(Address, U256, Bytes)>, Vec<(Address, U256, Bytes)>)> {
    const APPROVE: [u8; 4] = [0x09, 0x5e, 0xa7, 0xb3];
    let approve = |spender: Address, amount: U256| -> Bytes {
        let mut data = APPROVE.to_vec();
        data.extend_from_slice(B256::left_padding_from(spender.as_slice()).as_slice());
        data.extend_from_slice(&amount.to_be_bytes::<32>());
        data.into()
    };
    let mut opened = Vec::new();
    for entry in allowances {
        let (token, spender, amount) = three_parts(entry, "<token>:<spender>:<amount>")?;
        let token: Address = token.parse().with_context(|| format!("the token of --allow {entry}"))?;
        let spender: Address = spender.parse().with_context(|| format!("the spender of --allow {entry}"))?;
        let amount: U256 = amount.parse().with_context(|| format!("the amount of --allow {entry}"))?;
        if amount.is_zero() {
            bail!("--allow {entry}: an allowance of zero opens nothing");
        }
        opened.push((token, spender, amount));
    }
    let opening = opened.iter().map(|(token, spender, amount)| (*token, U256::ZERO, approve(*spender, *amount))).collect();
    let closing = opened.iter().rev().map(|(token, spender, _)| (*token, U256::ZERO, approve(*spender, U256::ZERO))).collect();
    Ok((opening, closing))
}

/// A public key as every command shows it: the fingerprint, then `x` and
/// `y` in full on their own lines behind `indent`. Never cut: eight digits
/// of `x` can be neither looked up nor told from another key's (issue #115).
pub fn key_text(key: &hw_signer::PublicKey, indent: &str) -> String {
    format!(
        "fingerprint {}\n{indent}x = 0x{}\n{indent}y = 0x{}",
        owner_core::fingerprint::fingerprint(key),
        hex::encode(key.x),
        hex::encode(key.y)
    )
}

/// The ERC-20 face of the native token where a chain has one (#251): Arc
/// testnet's USDC, the native balance's ERC-20 at 6 decimals. The local test
/// chain (31337) takes any of a mandate's tokens, for tests.
pub fn known_native_face(chain_id: u64) -> Option<(Address, u8)> {
    match chain_id {
        5042002 => Some((alloy::primitives::address!("3600000000000000000000000000000000000000"), 6)),
        _ => None,
    }
}

/// A configured native face checked against the chain's own, as the owner's
/// phone checks it: another token or other decimals would add a limit the
/// owner does not mean.
pub fn native_face_for_chain(chain_id: u64, face: (Address, u8)) -> Result<()> {
    match (known_native_face(chain_id), chain_id) {
        (Some(known), _) if known != face => {
            bail!("policy.nativeFace on chain {chain_id} is {} with {} decimals, the native token's ERC-20 there", known.0, known.1)
        }
        (Some(_), _) | (None, 31337) => Ok(()),
        (None, chain) => bail!("chain {chain}'s native token has no ERC-20 face this CLI knows: leave policy.nativeFace out"),
    }
}

/// `transfer` and `transferFrom`: the functions of a token in which the agent
/// names the recipient. Without a payee list, either, or x402 in the token,
/// leaves the token open to anyone the agent picks (#514).
pub(crate) const TRANSFERS: [[u8; 4]; 2] = [[0xa9, 0x05, 0x9c, 0xbb], [0x23, 0xb8, 0x72, 0xdd]];
/// ERC-6909's `transfer` and `transferFrom`: the two that name an id's receiver (#514).
pub(crate) const ID_TRANSFERS: [[u8; 4]; 2] = [[0x09, 0x5b, 0xcd, 0xb6], [0xfe, 0x99, 0x04, 0x9a]];

/// The two options every rotation is given (#838), as a command the tool
/// prints for the owner writes them: the owner's word on what the new
/// permission keeps of the old one's guardian and pauses, which the tool
/// cannot fill in from a node.
pub(crate) const ROTATE_BRAKES: &str = "--guardian <address or none> --paused <modules or none>";

/// What `permission show` says of a token installed open (#514): who may be
/// paid, and the owner's two ways to close it.
fn open_payees(token: Address, config: &Path, id: impl std::fmt::Display) -> String {
    format!(
        "payees of {token}: installed open, anyone the agent picks may be paid. It keeps working, and no new mandate says so \
         (#514). To close it: `agent-signer permission review --agent {config} --out <file> --close-payees` writes the config with \
         the addresses the agent paid as the list (\"none\" where it paid nobody), to rotate to with `agent-signer permission rotate \
         --agent <file> --old-id {id} {ROTATE_BRAKES}`; or `agent-signer permission rotate --agent {config} --old-id {id} \
         {ROTATE_BRAKES} --add-payee {token} <address>` closes it to that address",
        config = config.display()
    )
}

/// What `permission show` says of an ERC-6909 id installed open (#514): an
/// id's list is the config's, so the owner gives it one and rotates.
fn open_id_payees(token: Address, of: U256, config: &Path, id: impl std::fmt::Display) -> String {
    format!(
        "payees of {token} id {of}: installed open, anyone the agent picks may receive it. It keeps working, and no new mandate \
         says so (#514). To close it: give the id `payees` in the config, a list or \"none\" with neither transfer of its \
         contract on the allow-list, and rotate to it with `agent-signer permission rotate --agent {config} --old-id {id} \
         {ROTATE_BRAKES}`",
        config = config.display()
    )
}

/// A line's mark in `permission show`: `ok`, or `DIFF` with one more counted
/// in `differ`.
fn mark(differ: &mut usize, same: bool) -> &'static str {
    if same {
        "  ok "
    } else {
        *differ = differ.saturating_add(1);
        "DIFF "
    }
}

/// One entry of an install in `permission show --installed`: `held` is what
/// the chain says of it now (`None` where the policy has no view to ask), and
/// `named` whether the config names it. `ok` when it is not denied by the
/// chain and the config names it.
fn installed_line(out: &mut String, differ: &mut usize, label: &str, what: String, held: Option<bool>, named: bool) -> std::fmt::Result {
    let note = match (held, named) {
        (Some(false), _) => "  — in the install, NOT confirmed on chain now",
        (Some(true), false) => "  — on chain, NOT in the config",
        (None, false) => "  — in the install (the policy has no view to read it back), NOT in the config",
        (None, true) => "  (from the install: the policy has no view to read it back)",
        (Some(true), true) => "",
    };
    writeln!(out, "{}{label:<16}{what}{note}", mark(differ, held != Some(false) && named))
}

/// A total over the mandate's life in `permission show` (#470): the chain's
/// `(total, spent)`, `None` where the policy has no view of totals, beside
/// the config's, 0 for none. No line where neither has one.
fn total_line(
    out: &mut String,
    differ: &mut usize,
    label: &str,
    what: &str,
    chain: Option<(u128, u128)>,
    config: u128,
    unit: &str,
) -> std::fmt::Result {
    let text = |v: u128| if v == 0 { "none".to_string() } else { format!("{v}{unit}") };
    match chain {
        None | Some((0, _)) if config == 0 => Ok(()),
        None => writeln!(out, "{}{label:<16}{what}this policy version has no totals", mark(differ, false)),
        Some((total, spent)) => writeln!(
            out,
            "{}{label:<16}{what}chain {} (spent {spent}{unit}) / config {}",
            mark(differ, total == config),
            text(total),
            text(config)
        ),
    }
}

/// A mandate's paymasters, each with the tokens an allowance to it is looked
/// for in, and whether it bills one: the one it bills, or for a sponsor every
/// token the mandate limits.
fn billed(named: Vec<(Address, Address, u128)>, limited: Vec<Address>) -> Vec<(Address, Vec<Address>, bool)> {
    named.into_iter().map(|(paymaster, token, _)| (paymaster, if token.is_zero() { limited.clone() } else { vec![token] }, !token.is_zero())).collect()
}

/// A view's answer: `Some` when the contract answers, `None` when it does not
/// have the view (the call reverts, or no data comes back). A failure to ask
/// (the connection, the node) is an error, never `None`.
pub(crate) fn answer<T>(result: std::result::Result<T, alloy::contract::Error>) -> Result<Option<T>> {
    match result {
        Ok(v) => Ok(Some(v)),
        Err(e) if answered_no(&e) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// Whether a failed call is the contract's own word (it reverted, or gave no
/// data) and not a failure to ask it.
fn answered_no(e: &alloy::contract::Error) -> bool {
    match e {
        alloy::contract::Error::ZeroData(..) => true,
        alloy::contract::Error::TransportError(e) => e.as_error_resp().is_some_and(|r| crate::decision::contract_said(r.code, &r.message)),
        _ => false,
    }
}

/// The RPC's host and port when the URL points at this machine: `localhost`,
/// a loopback address, or the unspecified address (`0.0.0.0`, `::`), which a
/// client reaches this machine by. Nothing else of the URL is kept.
pub(crate) fn on_this_machine(url: &reqwest::Url) -> Option<String> {
    let host = url.host_str()?;
    // an IPv6 host is written in brackets
    let ip = host.trim_start_matches('[').trim_end_matches(']').parse::<std::net::IpAddr>();
    let local = host.eq_ignore_ascii_case("localhost") || ip.is_ok_and(|ip| ip.is_loopback() || ip.is_unspecified());
    local.then(|| match url.port_or_known_default() {
        Some(port) => format!("{host}:{port}"),
        None => host.to_string(),
    })
}

/// alloy's fee estimate, never under the node's own price (`eth_gasPrice`).
/// alloy offers twice the base fee plus the median of the last ten blocks'
/// 20th-percentile tips above zero, and at least 1 wei. On a chain whose base
/// fee is 0 and most of whose blocks carry only unpaid system transactions,
/// BNB Smart Chain testnet, that came out at 1 wei over about a quarter of
/// the ten-block windows of the 1024 blocks before 2026-12-20, and no
/// transaction at 1 wei is seen mined there.
/// The tip is raised to the node's price less the base fee and the fee cap to
/// the node's price, so that at this base fee the gas is paid at least at the
/// node's price; an estimate above it stays as it is.
///
/// `blocks_paid`, where given, takes what the last blocks paid per gas by
/// the same history, the base fee and alloy's tip (#615). Not where the
/// tip is alloy's floor of 1 wei: no paid transaction was seen in those
/// blocks, and nothing says what one would pay.
fn at_node_price(gas_price: u128, blocks_paid: Option<std::sync::Arc<std::sync::OnceLock<u128>>>) -> Eip1559Estimator {
    Eip1559Estimator::new(move |base_fee, rewards| {
        let alloy = eip1559_default_estimator(base_fee, rewards);
        if let Some(paid) = blocks_paid.as_ref().filter(|_| alloy.max_priority_fee_per_gas > 1) {
            let _ = paid.set(base_fee.saturating_add(alloy.max_priority_fee_per_gas));
        }
        Eip1559Estimation {
            max_fee_per_gas: alloy.max_fee_per_gas.max(gas_price),
            // no tip to add where the base fee alone reaches the node's price
            max_priority_fee_per_gas: alloy.max_priority_fee_per_gas.max(gas_price.saturating_sub(base_fee)),
        }
    })
}

/// The fees of an operation, and the node's figure a bundler's are bounded
/// by: as the CLI's own transactions are priced (`at_node_price`).
///
/// With them, a line to say where the node names more than twice what the
/// last blocks paid (#615). An operation offers no less than the node's
/// price, and the mandate's native budget is charged at the price offered:
/// on such a node a budget that the chain's own prices leave room in can
/// refuse an operation. A note and no refusal: on a busy chain the two
/// differ for good reasons.
async fn node_fees(provider: &DynProvider) -> Result<(Eip1559Estimation, Option<String>)> {
    let gas_price = provider.get_gas_price().await.context("reading the node's gas price (eth_gasPrice)")?;
    let blocks_paid = std::sync::Arc::new(std::sync::OnceLock::new());
    let fees = provider.estimate_eip1559_fees_with(at_node_price(gas_price, Some(blocks_paid.clone()))).await?;
    let note = blocks_paid.get().filter(|paid| paid.checked_mul(2).is_some_and(|twice| gas_price > twice)).map(|paid| {
        format!(
            "gas prices:     the node names {gas_price} wei per gas (eth_gasPrice), more than twice the {paid} wei the last blocks \
             paid; no less than the node's price is offered"
        )
    });
    Ok((fees, note))
}

/// alloy's gas filler with the fees of `at_node_price`, for every
/// transaction the CLI sends: `account fund`, `account create`, `handleOps`
/// without a bundler, the paymaster's.
#[derive(Clone, Debug, Default)]
struct NodePricedGas;

impl TxFiller<Ethereum> for NodePricedGas {
    type Fillable = GasFillable;

    fn status(&self, tx: &TransactionRequest) -> FillerControlFlow {
        TxFiller::<Ethereum>::status(&GasFiller::default(), tx)
    }

    fn fill_sync(&self, _tx: &mut SendableTx<Ethereum>) {}

    async fn prepare<P: Provider<Ethereum>>(&self, provider: &P, tx: &TransactionRequest) -> TransportResult<GasFillable> {
        let mut gas = GasFiller::default();
        gas.estimator = at_node_price(provider.get_gas_price().await?, None);
        TxFiller::<Ethereum>::prepare(&gas, provider, tx).await
    }

    async fn fill(&self, fillable: GasFillable, tx: SendableTx<Ethereum>) -> TransportResult<SendableTx<Ethereum>> {
        TxFiller::<Ethereum>::fill(&GasFiller::default(), fillable, tx).await
    }
}

/// A chain's id with its name, for the chains `contracts/deployments/` holds
/// and the local test chain: the id alone sends a reader to look it up.
pub(crate) fn chain_text(id: u64) -> String {
    let name = match id {
        84532 => "Base Sepolia",
        11155111 => "Sepolia",
        5042002 => "Arc testnet",
        97 => "BNB Smart Chain testnet",
        421614 => "Arbitrum Sepolia",
        31337 => "a local test chain",
        _ => return id.to_string(),
    };
    format!("{id} ({name})")
}

/// Whether nothing of value is on this chain: the test networks of
/// `contracts/deployments/` and the local one.
pub(crate) fn is_test_network(id: u64) -> bool {
    matches!(id, 84532 | 11155111 | 5042002 | 97 | 421614 | 31337)
}

/// A paymaster's terms as `permission show` says them (#514).
fn paymaster_text(token: Address, price: u128) -> String {
    if token.is_zero() {
        "a sponsor, billing nothing".to_string()
    } else {
        format!("billing {token} at {price} per native coin")
    }
}

/// The gas price ceiling `permission add` and `rotate` propose where the
/// config states none (#514): ten times the chain's fee estimate now, room
/// for its fees to rise over the mandate's life, and at least the config's
/// `bundlerFeeFloorWei`, which the agent's operations may pay; within 64
/// bits and never 0. The owner raises it by a rotation.
pub fn propose_gas_ceiling(now: u128, floor: u128) -> u64 {
    let proposed = now.saturating_mul(10).max(floor).max(1);
    u64::try_from(proposed).unwrap_or(u64::MAX)
}

/// What a node says its client is (`web3_clientVersion`), as a line can
/// carry it: the node's text is not ours, so only printable ASCII is kept
/// and at most 80 characters of it. `None` when nothing is left.
fn node_client(said: &str) -> Option<String> {
    let kept: String = said.chars().filter(|c| c.is_ascii_graphic() || *c == ' ').take(80).collect();
    let kept = kept.trim();
    (!kept.is_empty()).then(|| kept.to_string())
}

impl Session {
    /// A session on `cfg`, read from `file` (or to be written there), whose
    /// paths are read against the file's folder.
    pub async fn open(env: &Env, cfg: AgentConfig, file: &Path) -> Result<Self> {
        let base = file.parent().unwrap_or(Path::new(""));
        // each request to the RPC and to the bundler ends after `RPC_TIMEOUT_SECS` (issue #370)
        let http = reqwest::Client::builder().timeout(env.rpc_timeout).build().context("building the RPC's HTTP client")?;
        let rpc_url: reqwest::Url = env.rpc_url.parse().context("the RPC URL is not a URL")?;
        let rpc_on_this_machine = on_this_machine(&rpc_url);
        let secrets = secrets_of([Some(env.rpc_url.as_str()), env.bundler_url.as_deref()]);
        // every read of state behind a decision is of one block, named by its hash (#834)
        let one_block = crate::decision::OneBlock::default();
        // alloy's recommended fillers, with its gas filler replaced by `NodePricedGas`
        let builder = || {
            ProviderBuilder::new()
                .disable_recommended_fillers()
                .filler(NodePricedGas)
                .with_blob_gas_estimation()
                .with_cached_nonce_management()
                .fetch_chain_id()
                .layer(one_block.clone())
        };
        let (provider, gas_wallet) = match &env.gas_key {
            Some(key) => {
                let signer = PrivateKeySigner::from_slice(key).context("gas wallet key")?;
                let address = signer.address();
                let provider = builder().wallet(signer).connect_reqwest(http.clone(), rpc_url).erased();
                (provider, Some(address))
            }
            None => (builder().connect_reqwest(http.clone(), rpc_url).erased(), None),
        };
        let decision = one_block.over(&provider);

        let dep = cfg.load_deployments(base)?;
        let chain_id = provider.get_chain_id().await?;
        if chain_id != dep.chain_id {
            bail!("RPC is chain {chain_id} but deployments are for {}", dep.chain_id);
        }
        let bundler = match &env.bundler_url {
            Some(url) => {
                let url: reqwest::Url = url.parse().context("the bundler URL is not a URL")?;
                let rpc = ProviderBuilder::new().connect_reqwest(http.clone(), url).erased();
                let bundler = Bundler::new(rpc, dep.entry_point, cfg.pre_verification_factor()?, cfg.bundler_fee_floor()?);
                bundler.check_entry_point().await?;
                Some(bundler)
            }
            None => None,
        };

        // EIP-712 domains of the tokens this mandate may pay x402 in: part of
        // the mandate, read here because the policy cannot read them itself.
        let mut token_domains = std::collections::HashMap::new();
        for token in cfg.x402_tokens() {
            let ds = crate::abi::IEip3009Token::new(token, provider.clone())
                .DOMAIN_SEPARATOR()
                .call()
                .await
                .with_context(|| format!("reading DOMAIN_SEPARATOR() of x402 token {token}"))?;
            token_domains.insert(token, ds);
        }
        // A mandate with payee lists must go to a policy that enforces them:
        // an earlier AgentPolicy decodes the rest and ignores the lists.
        if let Some((token, list)) = cfg.payees()?.first() {
            let view = crate::abi::IAgentPolicyView::new(dep.agent_policy, provider.clone());
            if let Err(e) = view.payeeAllowed(Address::ZERO, B256::ZERO, *token, list[0]).call().await {
                bail!(
                    "the config lists payees for {token}, and the AgentPolicy at {} (deployments.agentPolicy) did not answer `payeeAllowed`: either it predates payee lists, and would install the mandate and ignore them, or the call itself failed ({e})",
                    dep.agent_policy
                );
            }
        }
        // The venues: the mandate pins each decoder's code as it is now, and
        // the decoder says where the venue is and who takes the tokens.
        let mut venues = std::collections::HashMap::new();
        let mut install_refusal = None;
        for v in &cfg.policy.venues {
            let code = provider.get_code_at(v.decoder).await?;
            if code.is_empty() {
                bail!("the config names the venue decoder {}, and nothing is deployed there", v.decoder);
            }
            let code_hash = alloy::primitives::keccak256(&code);
            match v.code_hash {
                Some(stated) if stated != code_hash => {
                    bail!("the venue decoder {} has code {code_hash} on this chain; the config states {stated}", v.decoder)
                }
                Some(_) => {}
                // The mandate pins the decoder's code and the owner approves a
                // budget to whatever spender that code names: a decoder the
                // deployments file does not list is taken only with its code
                // hash stated, so that somebody has looked at it.
                None if v.listed(&dep) != Some(v.decoder) => bail!(
                    "the venue decoder {} is not the one the deployments file names for this chain ({}): state its `codeHash` in the config ({code_hash} is at that address now) once you have checked that code",
                    v.decoder,
                    v.kind.deployments_key()
                ),
                None => {}
            }
            let d = crate::abi::IVenueDecoder::new(v.decoder, provider.clone());
            // The decoder's own word on the owner's terms, before any mandate
            // is made from them. For 1inch it also asks for code at every
            // token: the router takes a transfer at an address without code
            // for done, so an order that buys such a "token" gives the sold
            // amount away.
            if let Err(e) = d.checkConfig(v.config()?).call().await {
                if !answered_no(&e) {
                    return Err(anyhow::Error::from(e).context(format!("asking the venue decoder {} about this config's terms (`checkConfig`)", v.decoder)));
                }
                let what = match v.kind {
                    VenueKind::Rules => "no function or more than eight, a function twice, more than sixteen words, a rule it does not know, two charged words, or a charged token address without code",
                    VenueKind::Cowswap | VenueKind::OneInch | VenueKind::Uniswap => "a pair without two tokens or a price, a pair twice, no order lifetime, or a token address without code",
                    VenueKind::Seaport => "a pair without a token, a collection or a price, a pair twice, no order lifetime, a token address without code, or a collection that does not say it is an ERC-721",
                    VenueKind::Gateway => "no lifetime or one above an hour, no route or more than sixteen, a route twice, a route without a minter or a token there, or a token the Gateway wallet does not take",
                    VenueKind::Jobs => "a life of five minutes or less, no provider or no evaluator, more than sixteen of either, a zero address or one twice in its list, or an escrow now paid in another token",
                    VenueKind::Channels => "no time for a deposit to be taken in, a withdrawal delay outside the escrow's 15 minutes to 30 days, no receiver or more than sixteen, or a zero address or one twice among them",
                };
                // Said on every command, and refused where it would be installed. The rest runs: terms
                // the decoder took once can stop holding (a job escrow's admin changes its token), and
                // the owner has to be able to remove that mandate, and to take a job's price back (#780)
                let why = format!("the venue decoder {} refuses this config's terms for it (`checkConfig`): {what} ({e})", v.decoder);
                eprintln!("venue:          {why}");
                install_refusal = Some(why);
            }
            let ctx = |what: &str| format!("reading {what}() of the venue decoder {}", v.decoder);
            venues.insert(
                v.decoder,
                VenueOnChain {
                    code_hash,
                    place: d.venue().call().await.with_context(|| ctx("venue"))?,
                    spender: d.spender().call().await.with_context(|| ctx("spender"))?,
                    // a venue of swaps, of rules or of jobs signs nothing: it has no domain; Gateway's decoder and the channels' answer each digest themselves
                    domain: match v.kind {
                        VenueKind::Uniswap | VenueKind::Rules | VenueKind::Gateway | VenueKind::Jobs | VenueKind::Channels => B256::ZERO,
                        VenueKind::Cowswap | VenueKind::OneInch | VenueKind::Seaport => d.domainSeparator().call().await.with_context(|| ctx("domainSeparator"))?,
                    },
                },
            );
        }
        let trading = cfg.trading(&venues.iter().map(|(a, v)| (*a, v.code_hash)).collect())?;
        if !trading.is_none() {
            // an earlier AgentPolicy refuses such a mandate at install; say so before any signature
            let view = crate::abi::IAgentPolicyTrading::new(dep.agent_policy, provider.clone());
            if let Err(e) = view.period(Address::ZERO, B256::ZERO).call().await {
                bail!(
                    "the config sets a budget period or venues, and the AgentPolicy at {} (deployments.agentPolicy) did not answer `period`: either it predates them or the call itself failed ({e})",
                    dep.agent_policy
                );
            }
            if !cfg.policy.venues.is_empty() && cfg.account.is_none() {
                bail!("a mandate with venues goes to an existing account (`permission add` or `rotate`, with \"account\" pinned in the config): the owner's allowance to the venue is given in the same operation");
            }
        }
        if !trading.ids.is_empty() {
            // an earlier AgentPolicy refuses such a mandate at install; say so before any signature
            let view = crate::abi::IAgentPolicyIds::new(dep.agent_policy, provider.clone());
            if let Err(e) = view.idAsset(Address::ZERO, U256::ZERO).call().await {
                bail!(
                    "the config sets limits per token id (`policy.tokenIds`), and the AgentPolicy at {} (deployments.agentPolicy) did not answer `idAsset`: either it predates them or the call itself failed ({e:#})",
                    dep.agent_policy
                );
            }
        }
        // A Safe transaction or a batch on the allow-list needs the shape judge
        // that reads it, on a policy that takes judges (#251): the one the
        // deployments file names, at the code the chain holds now, which can no
        // longer change (EIP-6780). A policy from before the division has no
        // guardian, and installs such a mandate without a judge.
        let mut judge_missing = None;
        // A period of one second has no window (#568): the policy cuts an operation's window to
        // the period's first and last second and refuses one whose first second is its last, so
        // the mandate would install and never validate. What installs it is refused; the other
        // operations run, the removal of such a mandate among them
        if trading.period == 1 {
            install_refusal = Some(
                "the config's budget period (`policy.period`) is 1 second: the policy takes an operation only in a window of two seconds or more, \
                 so a mandate of this period installs and never validates. Give a period of at least 2 seconds"
                    .to_string(),
            );
        }
        let mut shapes = vec![];
        if cfg.allows_safe() {
            let guard = crate::abi::IAgentPolicyGuardian::new(dep.agent_policy, provider.clone());
            if answer(guard.guardian(Address::ZERO, B256::ZERO).call().await)?.is_some() {
                match dep.safe_shapes {
                    None => judge_missing = Some("the deployments file names no safeShapes".to_string()),
                    Some(judge) => {
                        let code = provider.get_code_at(judge).await?;
                        if code.is_empty() {
                            judge_missing = Some(format!("the shape judge {judge} (deployments.safeShapes) has no code on this chain"));
                        } else {
                            shapes.push((judge, alloy::primitives::keccak256(&code)));
                        }
                    }
                }
            }
        }
        if let Some(why) = judge_missing {
            install_refusal = Some(format!(
                "the config allows a Safe transaction or a batch, and {why}: the policy installs such a mandate only with the shape judge that reads it"
            ));
        }
        // The native token's ERC-20 face (#251): one of the mandate's limited
        // tokens, on a policy that takes one; otherwise what would install it is refused
        if let Some(face) = cfg.policy.native_face {
            if !cfg.policy.tokens.iter().any(|t| t.token == face.token) || face.decimals > 18 {
                bail!("policy.nativeFace {} must be one of policy.tokens, of at most 18 decimals", face.token);
            }
            native_face_for_chain(dep.chain_id, (face.token, face.decimals))?;
            let view = crate::abi::IAgentPolicyGuardian::new(dep.agent_policy, provider.clone());
            if answer(view.nativeFace(Address::ZERO, B256::ZERO).call().await)?.is_none() {
                install_refusal = Some(format!(
                    "the config names the native token's ERC-20 face (policy.nativeFace), and the AgentPolicy at {} (deployments.agentPolicy) does not take one",
                    dep.agent_policy
                ));
            }
        }
        // A payee list for a token id (#514), on a policy known to take one: an earlier one refuses it
        // at install. The policy has no view that tells, so the build's facts for the chain say, as
        // they say it to the phone
        if cfg.policy.token_ids.iter().any(|t| matches!(t.payees, Some(crate::agent::Payees::Only(_))))
            && !owner_core::facts::for_chain(dep.chain_id).id_payee_policy_modules.contains(&dep.agent_policy)
        {
            install_refusal = Some(format!(
                "the config gives a token id a payee list (policy.tokenIds[].payees), and the AgentPolicy at {} (deployments.agentPolicy) is \
                 not one this build knows to take one (#514): an earlier instance refuses it at install, and the owner's phone refuses the mandate",
                dep.agent_policy
            ));
        }
        // Totals over the mandate's life (#470), on a policy that takes them: an earlier one
        // refuses the form at install, so what would install the mandate is refused here
        if !cfg.totals()?.is_none() {
            let view = crate::abi::IAgentPolicyTotals::new(dep.agent_policy, provider.clone());
            if answer(view.total(Address::ZERO, B256::ZERO).call().await)?.is_none() {
                install_refusal = Some(format!(
                    "the config sets a total over the mandate's life (policy.total, tokens[].total or tokenIds[].total), and the AgentPolicy at {} \
                     (deployments.agentPolicy) does not answer `total`: it predates totals (#470) and refuses such a mandate at install. \
                     Without the totals the mandate installs there",
                    dep.agent_policy
                ));
            }
        }
        // The gas price ceiling (#514), on a policy that takes it: the config's, or one proposed
        // from the chain's fees. An earlier policy refuses the form at install
        let takes_gas = answer(crate::abi::IAgentPolicyGas::new(dep.agent_policy, provider.clone()).maxFeePerGas(Address::ZERO, B256::ZERO).call().await)?
            .is_some();
        let mut gas_proposed = None;
        let paymasters = cfg.paymasters()?;
        let gas = match (takes_gas, cfg.max_fee_per_gas()?) {
            (true, Some(stated)) => Some(kernel::Gas { max_fee_per_gas: stated, paymasters }),
            (true, None) => {
                // as the agent's operations are priced, never under the node's own price: on a
                // chain without a base fee or tips alloy's estimate alone is 1 wei (AK8-12)
                let now = node_fees(&provider).await?.0.max_fee_per_gas;
                let proposed = propose_gas_ceiling(now, cfg.bundler_fee_floor()?);
                // an account created with its first mandate has its address from that mandate:
                // a figure read from the chain would move it from one command to the next
                if cfg.account.is_none() && !cfg.owner_key_only() {
                    bail!(
                        "the config names no `account`. If the account exists, pin its address as `account`: a ceiling stated now \
                         would give another address. If this mandate is to create it, state policy.maxFeePerGas in the config, the \
                         most an operation of the agent's may offer per gas (#514): the account's address follows from its first \
                         mandate, which holds it, so it is not proposed here. The chain's fee estimate is {now} wei per gas now; \
                         ten times it, {proposed}, is what `permission add` would propose"
                    );
                }
                gas_proposed = Some((proposed, now));
                Some(kernel::Gas { max_fee_per_gas: proposed, paymasters })
            }
            (false, stated) if stated.is_some() || !paymasters.is_empty() => {
                install_refusal = Some(format!(
                    "the config sets a gas price ceiling or names paymasters (policy.maxFeePerGas, policy.paymasters), and the \
                     AgentPolicy at {} (deployments.agentPolicy) does not answer `maxFeePerGas`: it predates them (#514) and refuses \
                     such a mandate at install. Without them the mandate installs there, with no ceiling, and that policy takes any \
                     paymaster but the account",
                    dep.agent_policy
                ));
                None
            }
            (false, _) => None,
        };
        let (permission_data, init_data) = account_material(&cfg, &dep, &token_domains, &trading, &shapes, None, gas.as_ref())?;
        // #316: nothing is installed with a withdrawn module; the judge is named here, the others by the config
        let withdrawn_install = cfg
            .modules_named(&dep)
            .into_iter()
            .chain(shapes.iter().map(|(judge, _)| ("shape judge", *judge)))
            .find_map(|(what, module)| dep.withdrawn.get(&module).map(|why| crate::agent::withdrawn_notice(what, module, why)));

        let (account, pinned) = match cfg.account {
            Some(pinned) => {
                if provider.get_code_at(pinned).await?.is_empty() {
                    bail!("config pins account {pinned} but nothing is deployed there");
                }
                (pinned, true)
            }
            None => {
                let Some(init_data) = &init_data else {
                    bail!("the config neither pins `account` nor gives `ownerPublicKey`: cannot derive the account");
                };
                let factory = IKernelFactory::new(dep.kernel_factory, provider.clone());
                let account = factory.getAddress(init_data.clone(), cfg.salt()?).call().await?;
                // The account's address follows from its first mandate: one that cannot be installed
                // creates no account. One that is there was created with it, and is read and revoked
                if let Some(why) = &install_refusal {
                    if provider.get_code_at(account).await?.is_empty() {
                        bail!("{why}");
                    }
                }
                (account, false)
            }
        };

        let token_paymaster = env.token_paymaster;
        let session = Self {
            provider,
            decision,
            gas_wallet,
            bundler,
            token_paymaster,
            tx_wait: env.tx_wait,
            cfg,
            dep,
            init_data,
            permission_data,
            account,
            pinned,
            rpc_on_this_machine,
            secrets,
            token_domains,
            venues,
            install_refusal,
            withdrawn_install,
            trading,
            shapes,
            gas,
            gas_proposed,
            recovery_validator: None,
            config_file: file.to_path_buf(),
        };
        // #316, the notice at every command: the modules the config names were said when the file
        // was read; here those the account has installed for the permission, where they are others
        // (a mandate not yet rotated off a module that a later file or build withdraws), and the judge
        if !session.dep.withdrawn.is_empty() {
            let named = session.cfg.modules_named(&session.dep);
            for (what, module) in session.modules_in_use().await? {
                match session.dep.withdrawn.get(&module) {
                    Some(why) if !named.contains(&(what, module)) => eprintln!("{}", crate::agent::withdrawn_notice(what, module, why)),
                    _ => {}
                }
            }
            for validator in session.voucher_validators() {
                if let Some(why) = session.dep.withdrawn.get(&validator) {
                    if session.is_deployed().await? && session.is_installed(validator).await? {
                        eprintln!("{}", crate::agent::withdrawn_vouchers_notice(validator, why));
                    }
                }
            }
        }
        Ok(session)
    }

    /// The modules the agent's use of its permission passes through (#316):
    /// those the account has installed for it, the policy and the signer,
    /// or the config's where it is not installed yet; and the decoders and
    /// the judge the config's mandate pins.
    async fn modules_in_use(&self) -> Result<Vec<(&'static str, Address)>> {
        let mut modules = self.cfg.modules_named(&self.dep);
        if self.is_deployed().await? {
            let installed = IKernel::new(self.account, self.provider.clone()).permissionConfig(self.cfg.permission_id()?).call().await?;
            if installed.signer != Address::ZERO {
                modules[1].1 = installed.signer;
                // the first entry: a permission of this project is installed with one policy
                if let Some(policy) = installed.policyData.first() {
                    modules[0].1 = Address::from_slice(&policy[2..]);
                }
            }
        }
        modules.extend(self.shapes.iter().map(|(judge, _)| ("shape judge", *judge)));
        Ok(modules)
    }

    /// Refuses the agent's use of a mandate that has a withdrawn module
    /// (#316), before the agent key signs an operation. That is the one
    /// place it is asked (`send_raw_at`), and it holds the agent's signed
    /// messages too: an x402 authorization is signed after the operation
    /// that registers it, and an order's signature is returned only after
    /// the operation that registers the order. A new command that gave a
    /// signature under the permission without an operation has to ask here
    /// itself: `channel pay` does, for its vouchers. The owner's operations are not held by it: the
    /// rotation off the module is one of them.
    pub(crate) async fn agent_may_use(&self) -> Result<()> {
        if self.dep.withdrawn.is_empty() {
            return Ok(());
        }
        for (what, module) in self.modules_in_use().await? {
            if let Some(why) = self.dep.withdrawn.get(&module) {
                bail!("{}", crate::agent::withdrawn_notice(what, module, why));
            }
        }
        Ok(())
    }

    /// Refuses an operation that installs the config's mandate when its Safe
    /// transaction or batch has no judge to pin, or when one of its modules
    /// is withdrawn (#316).
    fn judge_for_install(&self) -> Result<()> {
        match self.install_refusal.as_ref().or(self.withdrawn_install.as_ref()) {
            Some(why) => bail!("{why}"),
            None => Ok(()),
        }
    }

    /// Refuses the creation of the account with a withdrawn module (#316):
    /// the validator its owner key is installed on, and, where the first
    /// mandate goes in with the creation, that mandate's modules.
    fn creation_allowed(&self) -> Result<()> {
        if let Some(why) = self.dep.withdrawn.get(&self.dep.p256_validator) {
            bail!("{}", crate::agent::withdrawn_notice("owner validator", self.dep.p256_validator, why));
        }
        match &self.withdrawn_install {
            Some(why) if !self.cfg.owner_key_only() => bail!("{why}"),
            _ => Ok(()),
        }
    }

    /// Kernel `initialize` data for this account (needs `ownerPublicKey`).
    pub fn init_data(&self) -> Result<&Bytes> {
        self.init_data
            .as_ref()
            .context("deploying the account needs the owner's public key: set `ownerPublicKey` in the config")
    }

    pub async fn is_deployed(&self) -> Result<bool> {
        Ok(!self.provider.get_code_at(self.account).await?.is_empty())
    }

    /// What `account status` prints, and the MCP server's `account_status` returns.
    pub async fn status(&self) -> Result<String> {
        let mut out = String::new();
        let ep = IEntryPoint::new(self.dep.entry_point, self.provider.clone());
        let deployed = self.is_deployed().await?;
        writeln!(out, "chain:          {}", chain_text(self.dep.chain_id))?;
        // which node answered (#405): a fork of a public network has that network's id, so the id
        // alone does not say whether this is the network or a copy of it on this machine
        let client = match self.provider.get_client_version().await {
            Ok(v) => node_client(&v),
            Err(_) => None,
        };
        let client = client.as_deref().unwrap_or("(the RPC does not name its client)");
        match &self.rpc_on_this_machine {
            Some(at) => writeln!(
                out,
                "node:           {client} (at {at}, on this machine: it may be a local chain or a fork, not the public network {})",
                self.dep.chain_id
            )?,
            None => writeln!(out, "node:           {client}")?,
        }
        writeln!(out, "kernel impl:    {}", self.dep.kernel)?;
        writeln!(out, "account:        {} ({})", self.account, if self.pinned { "pinned in config" } else { "derived from keys + mandate" })?;
        writeln!(out, "deployed:       {deployed}")?;
        // the kind of each key, so that a reader who never opens the config sees a test key or an
        // owner key on this machine
        writeln!(out, "agent key:      {}", self.cfg.agent.kind())?;
        writeln!(out, "owner key:      {}", self.cfg.owner.kind())?;
        if let Some(r) = &self.cfg.recovery {
            writeln!(out, "recovery key:   {}", r.kind())?;
        }
        let id = self.cfg.permission_id()?;
        // an account with no code has no permission to read
        let installed = deployed && IKernel::new(self.account, self.provider.clone()).permissionConfig(id).call().await?.signer != Address::ZERO;
        writeln!(out, "permission:     {id} {}", if installed { "installed" } else { "not installed" })?;
        writeln!(out, "balance:        {} wei", self.provider.get_balance(self.account).await?)?;
        writeln!(out, "ep deposit:     {} wei", ep.balanceOf(self.account).call().await?)?;
        // where the gas goes (#405): after an operation the balance has fallen by the value sent only
        writeln!(
            out,
            "                an operation the account pays for takes its gas from the deposit at the EntryPoint, not from the balance;\n                the balance is drawn on only when the deposit is short, to refill it"
        )?;
        match self.gas_wallet {
            Some(w) => {
                writeln!(out, "gas wallet:     {w}")?;
                writeln!(out, "gas balance:    {} wei", self.provider.get_balance(w).await?)?;
            }
            None => writeln!(out, "gas wallet:     (none — operations go through the bundler)")?,
        }
        match self.dep.whitelist_paymaster {
            Some(pm) => {
                let paymaster = IWhitelistPaymaster::new(pm, self.provider.clone());
                // A paymaster deployed before per-account limits has no
                // `sponsorships`; fall back to its plain whitelist flag.
                let sponsorship = match paymaster.sponsorships(self.account).call().await {
                    Ok(s) => format!("gas budget left = {} wei, max per op = {} wei", s.remaining, s.maxPerOp),
                    Err(_) => format!("sponsored = {}, no per-account limits", paymaster.sponsored(self.account).call().await?),
                };
                writeln!(
                    out,
                    "paymaster:      {pm} ({sponsorship}, deposit = {} wei, owner = {})",
                    paymaster.getDeposit().call().await?,
                    self.dep.paymaster_owner.map(|o| o.to_string()).unwrap_or_else(|| "?".into())
                )?;
            }
            None => writeln!(out, "paymaster:      (not in deployments)")?,
        }
        writeln!(out, "demo counter:   {} (count = {})", self.dep.demo_counter, self.counter().await?)?;
        Ok(out)
    }

    fn paymaster(&self) -> Result<Address> {
        self.dep
            .whitelist_paymaster
            .context("no whitelistPaymaster in deployments; run script/Deploy.s.sol")
    }

    /// The gas wallet, for commands that send a transaction from it.
    pub(crate) fn require_gas_wallet(&self, what: &str) -> Result<Address> {
        self.gas_wallet
            .with_context(|| format!("{what} sends a transaction from the gas wallet: set GAS_WALLET_KEYFILE"))
    }

    /// Top up the paymaster's EntryPoint deposit from the gas wallet.
    pub async fn paymaster_deposit(&self, amount: U256) -> Result<B256> {
        self.require_gas_wallet("paymaster deposit")?;
        let paymaster = IWhitelistPaymaster::new(self.paymaster()?, self.provider.clone());
        let nonce = self.gas_nonce().await?;
        self.decision.before_send().await?;
        done("paymaster deposit", &self.mined(paymaster.deposit().value(amount).nonce(nonce).send().await?, nonce).await?)
    }

    /// List (or delist) this account for sponsorship. Only the paymaster's
    /// owner — the gas wallet that deployed it — may do this.
    pub async fn sponsor(&self, budget: u128, max_per_op: u128) -> Result<B256> {
        self.require_gas_wallet("paymaster sponsor")?;
        let paymaster = IWhitelistPaymaster::new(self.paymaster()?, self.provider.clone());
        let nonce = self.gas_nonce().await?;
        self.decision.before_send().await?;
        done(
            "paymaster sponsor",
            &self.mined(paymaster.setSponsored(self.account, budget, max_per_op).nonce(nonce).send().await?, nonce).await?,
        )
    }

    /// Stake the paymaster in the EntryPoint so public bundlers relay its
    /// operations (owner only).
    pub async fn paymaster_stake(&self, amount: U256, unstake_delay_sec: u32) -> Result<B256> {
        self.require_gas_wallet("paymaster stake")?;
        let paymaster = IWhitelistPaymaster::new(self.paymaster()?, self.provider.clone());
        let nonce = self.gas_nonce().await?;
        self.decision.before_send().await?;
        done(
            "paymaster stake",
            &self.mined(paymaster.addStake(unstake_delay_sec).value(amount).nonce(nonce).send().await?, nonce).await?,
        )
    }

    pub async fn counter(&self) -> Result<U256> {
        Ok(IDemoCounter::new(self.dep.demo_counter, self.provider.clone()).count().call().await?)
    }

    /// Read the counter as of `block`. Public RPC endpoints load-balance over
    /// replicas that can lag a block or two behind the one that returned our
    /// receipt, so pin the read and retry until a replica has the block.
    pub async fn counter_at(&self, block: u64) -> Result<U256> {
        let counter = IDemoCounter::new(self.dep.demo_counter, self.provider.clone());
        for _ in 0..15 {
            if let Ok(v) = counter.count().block(BlockId::number(block)).call().await {
                return Ok(v);
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        bail!("no replica served block {block} within 15s")
    }

    /// The staked factory an account is created through (issue #102): the
    /// deployments file's `kernelFactoryStaker`, when it has code and still
    /// approves Kernel's factory. Otherwise `None`, with a line saying why:
    /// the staker's owner, not the account's, can withdraw the approval.
    pub async fn factory_staker(&self) -> Result<Option<Address>> {
        let Some(staker) = self.dep.kernel_factory_staker else { return Ok(None) };
        if self.provider.get_code_at(staker).await?.is_empty() {
            eprintln!("factory:        no code at kernelFactoryStaker {staker}; naming Kernel's factory itself");
            return Ok(None);
        }
        let approved = crate::abi::IFactoryStaker::new(staker, self.provider.clone())
            .approved(self.dep.kernel_factory)
            .call()
            .await
            .context("reading the factory staker's approval")?;
        if !approved {
            eprintln!(
                "factory:        the staker {staker} no longer approves Kernel's factory {}; naming the factory itself",
                self.dep.kernel_factory
            );
            return Ok(None);
        }
        Ok(Some(staker))
    }

    /// The `initCode` of the account's first operation. Through the staker
    /// it names a staked factory, as ERC-7562 asks of an operation that
    /// creates an account whose modules write their slots (STO-022); the
    /// account and its address are the same either way.
    pub async fn init_code(&self) -> Result<Bytes> {
        let (data, salt) = (self.init_data()?, self.cfg.salt()?);
        let Some(staker) = self.factory_staker().await? else {
            return Ok(kernel::init_code(self.dep.kernel_factory, data, salt));
        };
        let info = crate::abi::IEntryPointStake::new(self.dep.entry_point, self.provider.clone())
            .getDepositInfo(staker)
            .call()
            .await
            .context("reading the factory staker's stake")?;
        if !info.staked {
            eprintln!("factory:        the staker {staker} holds no stake at the EntryPoint now: a bundler that enforces ERC-7562 will refuse this first operation");
        }
        Ok(kernel::init_code_staked(staker, self.dep.kernel_factory, data, salt))
    }

    /// For an account created from the owner's key alone (`ownerKeyOnly`):
    /// refuses until it exists, and names the two owner steps that come first.
    async fn require_created(&self) -> Result<()> {
        if self.cfg.owner_key_only() && !self.is_deployed().await? {
            bail!(
                "the account {} does not exist yet, and it is created from the owner's key alone (ownerKeyOnly): \
                 create it (`account create`), then the owner installs the first mandate (`permission add`)",
                self.account
            );
        }
        Ok(())
    }

    /// Create the account the config describes with a plain call of Kernel's
    /// factory, from the gas wallet. Anyone may make this call: the address
    /// commits to the init data, so it creates nothing but what the config
    /// describes. For an account made from the owner's key alone
    /// (`ownerKeyOnly`) the owner then installs the first mandate (`permission
    /// add`), from the phone too, which signs for existing accounts only.
    pub async fn create(&self) -> Result<B256> {
        self.require_gas_wallet("account create")?;
        if self.is_deployed().await? {
            bail!("the account {} exists already", self.account);
        }
        self.creation_allowed()?;
        let factory = IKernelFactory::new(self.dep.kernel_factory, self.provider.clone());
        let create = factory.createAccount(self.init_data()?.clone(), self.cfg.salt()?);
        let simulated = create.call().await.context("createAccount simulation reverted: the account cannot be created")?;
        if simulated != self.account {
            bail!("the account-creation simulation returned {simulated}, expected {}", self.account);
        }
        let nonce = self.gas_nonce().await?;
        self.decision.before_send().await?;
        let created = done("account create", &self.mined(create.nonce(nonce).send().await?, nonce).await?)?;
        for owed in self.creation_allowances().await? {
            eprintln!("allowances:     {owed}");
        }
        Ok(created)
    }

    /// Send ETH from the gas wallet to the (possibly counterfactual) account.
    /// Before funding an undeployed address, simulate `createAccount` with
    /// our init data: ETH sent to an address that can never be deployed is
    /// gone for good.
    pub async fn fund(&self, amount: U256) -> Result<B256> {
        self.require_gas_wallet("account fund")?;
        if !self.is_deployed().await? {
            // the way the first operation will create it: through the staker when there is one
            let simulated = match self.factory_staker().await? {
                Some(staker) => crate::abi::IFactoryStaker::new(staker, self.provider.clone())
                    .deployWithFactory(self.dep.kernel_factory, self.init_data()?.clone(), self.cfg.salt()?)
                    .call()
                    .await
                    .context("deployWithFactory simulation reverted; refusing to fund an address that cannot be deployed")?,
                None => IKernelFactory::new(self.dep.kernel_factory, self.provider.clone())
                    .createAccount(self.init_data()?.clone(), self.cfg.salt()?)
                    .call()
                    .await
                    .context("createAccount simulation reverted; refusing to fund an address that cannot be deployed")?,
            };
            if simulated != self.account {
                bail!("the account-creation simulation returned {simulated}, expected {}", self.account);
            }
        }
        let tx = TransactionRequest::default().with_to(self.account).with_value(amount);
        let nonce = self.gas_nonce().await?;
        self.decision.before_send().await?;
        done("account fund", &self.mined(self.provider.send_transaction(tx.nonce(nonce)).await?, nonce).await?)
    }

    /// Build, sign in hardware, and submit one `execute(single)` operation.
    ///
    /// `pinned` fixes the EntryPoint nonce instead of taking the next free
    /// one. A caller that may resend the *same* logical action (a retry after
    /// a timeout) pins the nonce of its first attempt: at most one of the
    /// copies can ever be included, and a resend after inclusion fails fast.
    pub async fn send_op(
        &self,
        target: Address,
        value: U256,
        data: Bytes,
        as_root: bool,
        sponsored: bool,
        pinned: Option<U256>,
    ) -> Result<Included> {
        self.send_raw_at(kernel::execute_calldata(target, value, &data), SignAs::from_root(as_root), sponsored, pinned).await
    }

    /// Several calls as one `execute(batch)` operation: the mandate judges
    /// each, and they execute together or not at all.
    pub async fn send_batch(
        &self,
        calls: Vec<(Address, U256, Bytes)>,
        as_root: bool,
        sponsored: bool,
        pinned: Option<U256>,
    ) -> Result<Included> {
        if calls.is_empty() {
            bail!("a batch needs at least one call (--call or --allow)");
        }
        self.send_raw_at(kernel::execute_batch_calldata(calls), SignAs::from_root(as_root), sponsored, pinned).await
    }

    /// A Safe transaction (`execTransaction` calldata for `safe`) as the only
    /// shape AgentPolicy admits: a batch whose first call asserts that the
    /// Safe's nonce is `safe_nonce`. A replay — a retry after the first copy
    /// went through — then reverts on-chain instead of executing twice.
    pub async fn send_safe_guarded(
        &self,
        safe: Address,
        value: U256,
        exec_transaction: Bytes,
        safe_nonce: U256,
        as_root: bool,
        sponsored: bool,
        pinned: Option<U256>,
    ) -> Result<Included> {
        if !as_root {
            safe_gas_words_are_zero(&exec_transaction)?;
        }
        let assert = self
            .dep
            .safe_nonce_assert
            .context("no safeNonceAssert in deployments; run script/Deploy.s.sol")?;
        let check: Bytes = ISafeNonceAssert::checkCall { safe, expected: safe_nonce }.abi_encode().into();
        let calls = vec![(assert, U256::ZERO, check), (safe, value, exec_transaction)];
        self.send_raw_at(kernel::execute_batch_calldata(calls), SignAs::from_root(as_root), sponsored, pinned).await
    }

    /// Whether `validator` is installed on the account (Kernel keeps its
    /// first key: re-pointing root at an installed validator keeps that key).
    pub async fn is_installed(&self, validator: Address) -> Result<bool> {
        let kernel = IKernel::new(self.account, self.provider.clone());
        let cfg = kernel.validationConfig(kernel::validator_id(validator)).call().await?;
        Ok(cfg.hook != Address::ZERO)
    }

    /// The operation's hash, computed locally by `owner-core` and checked
    /// against `EntryPoint.getUserOpHash`. A difference means the shared
    /// formula — the one the phone will trust — disagrees with the chain,
    /// and nothing is signed (docs/MOBILE_OWNER_DESIGN.md §8.3).
    async fn user_op_hash_checked<P: alloy::providers::Provider + Clone>(
        &self,
        ep: &IEntryPoint::IEntryPointInstance<P>,
        op: &IEntryPoint::PackedUserOperation,
    ) -> Result<B256> {
        let local = owner_core::user_op::user_op_hash(&Self::packed(op), self.dep.entry_point, self.dep.chain_id);
        let on_chain = ep.getUserOpHash(op.clone()).call().await?;
        if local != on_chain {
            bail!("userOpHash mismatch: computed {local}, EntryPoint says {on_chain}; not signing");
        }
        Ok(local)
    }

    /// Sign through the hardware signer's operation hook: chips sign the
    /// hash; a phone owner gets the whole operation as a sign request
    /// (owner-core's wire format), shows it, and signs only what it showed
    /// (docs/MOBILE_OWNER_DESIGN.md §8.3).
    fn sign_op(
        &self,
        signer: &dyn hw_signer::HardwareSigner,
        op: &IEntryPoint::PackedUserOperation,
        user_op_hash: B256,
        sign_as: SignAs,
        beside: &BesideRequest,
    ) -> Result<hw_signer::Signature> {
        if !signer.needs_request() {
            // a chip: the hash alone, exactly as before the phone existed
            return Ok(signer.sign_user_op(&hw_signer::UserOpContext { user_op_hash: user_op_hash.0, request: None })?);
        }
        let packed = Self::packed(op);
        let mut labels = std::collections::BTreeMap::new();
        labels.insert(self.dep.demo_counter, "demo counter".to_string());
        let expires = crate::phone::expiry(
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0),
        )
        .map_err(|e| anyhow::anyhow!("{e}"))?;
        let command = match sign_as {
            SignAs::Agent => "agent operation",
            SignAs::Owner => "owner operation (root)",
            SignAs::Recovery(_) => "recovery: take root",
            SignAs::RecoveryAsRoot => "owner operation (recovery key as root)",
        };
        let mut request = owner_core::request::SignRequest::new(
            &packed,
            self.dep.entry_point,
            self.dep.chain_id,
            expires,
            Some(command.to_string()),
            labels,
            Some(env!("CARGO_PKG_VERSION").to_string()),
        )
        // a mandate holds only the hash of each venue's config: the phone needs the config,
        // and for a CoW Swap venue's `appData` the document it is the hash of (#670)
        .with_venue_configs(self.cfg.venue_configs().unwrap_or_default())
        .with_app_data(self.cfg.app_data_documents());
        if let Some(epoch) = beside.epoch {
            request = request.with_epoch(epoch);
        }
        let request = request.to_bytes();
        // The owner app refuses a longer request before it reviews anything. Said here, where
        // what fills the request is known: the venues' configs and their documents (#670)
        if request.len() > owner_core::request::MAX_REQUEST_BYTES {
            bail!(
                "the request to the phone is {} bytes, and the owner app reads at most {}. It carries the config of each venue \
                 and the document of each CoW Swap venue's `appData`, which are {} bytes of this config: with a shorter document, \
                 or with the hash alone in the config (the phone then says that the document was not shown), it fits",
                request.len(),
                owner_core::request::MAX_REQUEST_BYTES,
                self.cfg.app_data_documents().iter().map(String::len).fold(0usize, usize::saturating_add),
            );
        }
        self.preview_review(&request, beside);
        debug_assert_eq!(owner_core::user_op::user_op_hash(&packed, self.dep.entry_point, self.dep.chain_id), user_op_hash);
        let ctx = hw_signer::UserOpContext { user_op_hash: user_op_hash.0, request: Some(&request) };
        Ok(signer.sign_user_op(&ctx)?)
    }

    /// What an operation that installs a mandate brings the phone, and the
    /// print of its review here (#514, item 2), read from the chain:
    ///
    /// - the installation number the mandate will get on its policy: the
    ///   policy counts an id's uninstalls, one of which this operation may
    ///   hold;
    /// - the mandates it ends, each as the transaction that installed it
    ///   carried it. Not rebuilt from `--old-config`: a config edited since
    ///   describes terms that never were. One that cannot be read leaves the
    ///   section uncompared here, with the reason; the phone reads its own
    ///   records and nothing of these. `from_block` is the command's
    ///   `--from-block`: the install is looked for as the rotation's own
    ///   reads look for it (#611).
    async fn beside_request(&self, op: &IEntryPoint::PackedUserOperation, from_block: Option<u64>) -> Result<BesideRequest> {
        let calls = self.self_calls(&op.initCode, &op.callData);
        let Some((new, data)) = permission_installs(&calls).pop() else { return Ok(BesideRequest::default()) };
        let ended: Vec<PermissionId> = calls
            .iter()
            .filter_map(|call| IKernel::uninstallValidationCall::abi_decode(call).ok())
            .filter_map(|c| permission_of(c.vId))
            .collect();
        let mut beside = BesideRequest::default();
        // (validUntil, epoch); zero on a policy that never held the id
        let configs = |policy: Address, id: PermissionId| async move {
            let raw = self.provider.call(self.configs_request(policy, B256::right_padding_from(id.as_slice()))).await?;
            let word = |i: usize| raw.chunks_exact(32).nth(i).map(U256::from_be_slice).unwrap_or_default();
            Ok::<_, anyhow::Error>((!word(0).is_zero(), u32::try_from(word(1)).context("the policy's count of the id's uninstalls")?))
        };
        if let Some(policy) = first_module(&data) {
            let (installed, epoch) = configs(policy, new).await?;
            let ends_here = u32::from(installed && ended.contains(&new));
            beside.epoch = Some(epoch.checked_add(ends_here).context("the policy's count of the id's uninstalls is at its largest")?);
        }
        for old in ended {
            let read = async {
                let (policy, hash, block, _) = self.find_install(old, from_block).await?.with_context(|| format!("{old} is not installed"))?;
                let permission_data = self.installed_data(old, policy, hash, block).await?;
                let (_, epoch) = configs(policy, old).await?;
                Ok::<_, anyhow::Error>(owner_core::review::MandateRecord {
                    chain_id: self.dep.chain_id,
                    account: self.account,
                    policy,
                    permission_id: B256::right_padding_from(old.as_slice()),
                    epoch: Some(epoch),
                    permission_data,
                })
            };
            match read.await {
                Ok(record) => beside.ended.push(record),
                Err(why) => beside.unread.push(format!("{old}: {why:#}")),
            }
        }
        Ok(beside)
    }

    pub(crate) fn packed(op: &IEntryPoint::PackedUserOperation) -> owner_core::user_op::PackedUserOp {
        owner_core::user_op::PackedUserOp {
            sender: op.sender,
            nonce: op.nonce,
            init_code: op.initCode.clone(),
            call_data: op.callData.clone(),
            account_gas_limits: op.accountGasLimits,
            pre_verification_gas: op.preVerificationGas,
            gas_fees: op.gasFees,
            paymaster_and_data: op.paymasterAndData.clone(),
        }
    }

    /// The hybrid experiment: the owner's one operation that moves the owner's
    /// and the recovery key to pairs, as `HybridMigration` orders it (steps 1
    /// to 4 of experimental/hybrid/MIGRATION.md): the next recovery installed
    /// and given its one right; every other validator the account's events
    /// show taken off with its right, and every other grant of
    /// `changeRootValidator` withdrawn ([`Session::validators_off`]); the next
    /// root installed and made root; the present root taken off. Signed by the
    /// present root key alone, the last thing it does alone. The agent's
    /// permission moves after it by `permission rotate` with the agent's
    /// `secondKey`, signed by the owner's pair (step 5).
    #[cfg(feature = "hybrid-experimental")]
    pub async fn owner_hybrid(&self, sponsored: bool) -> Result<Included> {
        let owner_second = self.cfg.owner_second_key.as_ref().context("the config names no `ownerSecondKey`")?;
        let recovery_second = self.cfg.recovery_second_key.as_ref().context(
            "the config names no `recoverySecondKey`: the recovery moves with the owner's key, or the recovery key alone could take the account (MIGRATION.md)",
        )?;
        self.no_delay_with_a_pair()?;
        let root_module = self.cfg.hybrid_validator(&self.dep)?.context("no owner validator")?;
        let recovery_module = self.cfg.hybrid_recovery_validator(&self.dep)?.context("no recovery validator")?;
        if self.root_is(root_module).await? {
            bail!("the account's root is already the hybrid validator {root_module}");
        }
        let kernel_view = IKernel::new(self.account, self.provider.clone());
        let root = kernel_view.rootValidator().call().await?;
        let present_root = Address::from_slice(&root[1..21]);
        // read before any key signs: an account whose validators cannot all be read is refused here (#378)
        let off = self.validators_off(recovery_module, [present_root, root_module]).await?;
        let owner_key: hw_signer::PublicKey = match &self.cfg.owner_public_key {
            Some(pk) => pk.parse("ownerPublicKey")?,
            None => open_signer(&self.cfg.owner, Role::Owner)?.public_key()?,
        };
        let recovery_key = match self.cfg.recovery.as_ref().context("the config has no `recovery` key: its P-256 half goes into the recovery pair")? {
            KeySpec::Keyfile(path) => crate::keyfile::public_key(path)?,
            other => open_signer(other, Role::Recovery)?.public_key()?,
        };
        // each second key signs its module's install digest: the module installs nothing without it
        let pair = |module: Address, key: &hw_signer::PublicKey, spec: &crate::hybrid::SecondKeySpec| -> Result<Bytes> {
            let second = crate::hybrid::SecondKey::open(spec)?;
            let public = second.public_key()?;
            let proof = second.sign(&crate::hybrid::validator_install_digest(self.dep.chain_id, module, self.account, key, &public))?;
            Ok(crate::hybrid::install_data(key, &public, &proof))
        };
        let recovery_data = pair(recovery_module, &recovery_key, recovery_second)?;
        let root_data = pair(root_module, &owner_key, owner_second)?;

        let mut nonce = kernel_view.currentNonce().call().await?;
        // Kernel's install nonce, as HybridMigration follows it: one more where the id was on the account at it
        let next = |stored: u32, nonce: u32| -> Result<u32> {
            if stored == nonce { nonce.checked_add(1).context("the account's validation nonce is at its largest") } else { Ok(nonce) }
        };
        let mut calls = Vec::new();
        // 1. the next recovery, with its one right
        let recovery_vid = kernel::validator_id(recovery_module);
        nonce = next(kernel_view.validationConfig(recovery_vid).call().await?.nonce, nonce)?;
        calls.push(kernel::install_validation_call(recovery_vid, recovery_data, nonce));
        calls.push(kernel::grant_change_root_call(recovery_vid));
        // 2. every other validator the account's events show off, and every other grant to change the root (#373, #378)
        calls.extend(off);
        // 3. the root: installed, then made root
        let root_vid = kernel::validator_id(root_module);
        nonce = next(kernel_view.validationConfig(root_vid).call().await?.nonce, nonce)?;
        calls.push(kernel::install_validation_call(root_vid, root_data, nonce));
        calls.push(kernel::change_root_calldata(root_module, None));
        // 4. the present root off: left on, its one key alone still signs messages for the account
        calls.push(kernel::uninstall_validator_call(present_root));
        let batch = kernel::execute_batch_calldata(calls.into_iter().map(|c| (self.account, U256::ZERO, c)).collect());
        self.send_raw_at(batch, SignAs::Owner, sponsored, None).await
    }

    /// The experiment's recovery pair takes root at once, and the way back
    /// installs the P-256 key that does: a config that states a delay asks for
    /// what neither move gives (#557).
    #[cfg(feature = "hybrid-experimental")]
    fn no_delay_with_a_pair(&self) -> Result<()> {
        if self.cfg.recovery_delay.is_some() && self.cfg.recovery_delay()?.is_some() {
            bail!("the config's `recoveryDelay` asks for a delay, and `owner hybrid` leaves a recovery key that takes over at once: say \"none\" to accept that");
        }
        Ok(())
    }

    /// The hybrid experiment's way back (MIGRATION.md, "On to another scheme,
    /// and back"): the owner's pair moves the owner's and the recovery key back
    /// to the P-256 validators, in the order `owner hybrid` keeps: the P-256
    /// recovery installed with its one right, the recovery pair off, the P-256
    /// root installed (at Kernel's install nonce: the account had it before)
    /// and made root, the owner's pair off. Signed by the owner's pair, so one
    /// key cannot undo the move. The agent moves back by `permission rotate`
    /// with a config without `secondKey`. Only the current P-256 validators
    /// come back: the earlier instances `owner hybrid` took off stay off.
    #[cfg(feature = "hybrid-experimental")]
    pub async fn owner_hybrid_back(&self, sponsored: bool) -> Result<Included> {
        let root_module = self.cfg.hybrid_validator(&self.dep)?.context("the config names no `ownerSecondKey`: the owner's pair signs the way back")?;
        if !self.root_is(root_module).await? {
            bail!("the account's root is not the owner's pair ({root_module}): there is nothing to move back");
        }
        self.no_delay_with_a_pair()?;
        let p256_root = self.dep.p256_validator;
        let p256_recovery = self.recovery_validator_for(None)?;
        let owner_key: hw_signer::PublicKey = match &self.cfg.owner_public_key {
            Some(pk) => pk.parse("ownerPublicKey")?,
            None => open_signer(&self.cfg.owner, Role::Owner)?.public_key()?,
        };
        let recovery_key = match self.cfg.recovery.as_ref().context("the config has no `recovery` key: the P-256 recovery comes back with the root")? {
            KeySpec::Keyfile(path) => crate::keyfile::public_key(path)?,
            other => open_signer(other, Role::Recovery)?.public_key()?,
        };
        let kernel_view = IKernel::new(self.account, self.provider.clone());
        let mut nonce = kernel_view.currentNonce().call().await?;
        let next = |stored: u32, nonce: u32| -> Result<u32> {
            if stored == nonce { nonce.checked_add(1).context("the account's validation nonce is at its largest") } else { Ok(nonce) }
        };
        let mut calls = Vec::new();
        // 1. the P-256 recovery, with its one right
        let recovery_vid = kernel::validator_id(p256_recovery);
        nonce = next(kernel_view.validationConfig(recovery_vid).call().await?.nonce, nonce)?;
        calls.push(kernel::install_validator_call(recovery_vid, &recovery_key, nonce));
        calls.push(kernel::grant_change_root_call(recovery_vid));
        // 2. the recovery pair off, and its right withdrawn: Kernel keeps a grant past the uninstall
        if let Some(pair) = self.hybrid_recovery_in_use().await? {
            let pair_vid = kernel::validator_id(pair);
            calls.push(
                IKernel::grantAccessCall { vId: pair_vid, selector: IKernel::changeRootValidatorCall::SELECTOR.into(), allow: false }
                    .abi_encode()
                    .into(),
            );
            calls.push(kernel::uninstall_validator_call(pair));
        }
        // 3. the P-256 root: installed, then made root
        let root_vid = kernel::validator_id(p256_root);
        nonce = next(kernel_view.validationConfig(root_vid).call().await?.nonce, nonce)?;
        calls.push(kernel::install_validator_call(root_vid, &owner_key, nonce));
        calls.push(kernel::change_root_calldata(p256_root, None));
        // 4. the owner's pair off
        calls.push(kernel::uninstall_validator_call(root_module));
        let batch = kernel::execute_batch_calldata(calls.into_iter().map(|c| (self.account, U256::ZERO, c)).collect());
        self.send_raw_at(batch, SignAs::Owner, sponsored, None).await
    }

    /// The hybrid experiment: after `owner recover` made the recovery pair root
    /// (the owner's pair lost), the recovery pair hands the account to the
    /// config's owner key and owner second key, a new device's pair, on the
    /// owner's hybrid validator, and takes the lost pair off: the lost pair off,
    /// every other validator the account's events show taken off with its
    /// right, and every grant of `changeRootValidator` but the recovery pair's
    /// withdrawn ([`Session::validators_off`]: an account moved by an earlier
    /// build may still have one), the new pair installed (at Kernel's install
    /// nonce), made root. Signed by the recovery pair as root.
    #[cfg(feature = "hybrid-experimental")]
    pub async fn owner_hybrid_handover(&self, sponsored: bool) -> Result<Included> {
        let owner_second = self.cfg.owner_second_key.as_ref().context("the config names no `ownerSecondKey`: the new device's second key")?;
        let root_module = self.cfg.hybrid_validator(&self.dep)?.context("no owner validator")?;
        let recovery_module = self.cfg.hybrid_recovery_validator(&self.dep)?.context("the config names no `recoverySecondKey`")?;
        if !self.root_is(recovery_module).await? {
            bail!("the account's root is not the recovery pair ({recovery_module}): `owner recover` first, signed by the recovery pair");
        }
        // read before any key signs: an account whose validators cannot all be read is refused here (#378)
        let off = self.validators_off(recovery_module, [recovery_module, root_module]).await?;
        let owner_key: hw_signer::PublicKey = match &self.cfg.owner_public_key {
            Some(pk) => pk.parse("ownerPublicKey")?,
            None => open_signer(&self.cfg.owner, Role::Owner)?.public_key()?,
        };
        let second = crate::hybrid::SecondKey::open(owner_second)?;
        let public = second.public_key()?;
        let proof = second.sign(&crate::hybrid::validator_install_digest(self.dep.chain_id, root_module, self.account, &owner_key, &public))?;
        let data = crate::hybrid::install_data(&owner_key, &public, &proof);
        let kernel_view = IKernel::new(self.account, self.provider.clone());
        let vid = kernel::validator_id(root_module);
        let mut calls = Vec::new();
        // the lost pair off first: then the module takes the new one
        if self.is_installed(root_module).await? {
            calls.push(kernel::uninstall_validator_call(root_module));
        }
        calls.extend(off);
        let current = kernel_view.currentNonce().call().await?;
        let stored = kernel_view.validationConfig(vid).call().await?.nonce;
        let nonce = if stored == current { current.checked_add(1).context("the account's validation nonce is at its largest")? } else { current };
        calls.push(kernel::install_validation_call(vid, data, nonce));
        calls.push(kernel::change_root_calldata(root_module, None));
        let batch = kernel::execute_batch_calldata(calls.into_iter().map(|c| (self.account, U256::ZERO, c)).collect());
        self.send_raw_at(batch, SignAs::RecoveryAsRoot, sponsored, None).await
    }

    /// Owner operation: install the cold recovery key and grant it only
    /// `changeRootValidator`.
    pub async fn add_recovery(&self, key: &hw_signer::PublicKey, sponsored: bool) -> Result<Included> {
        let delay = self.cfg.recovery_delay()?;
        let validator = self.recovery_validator_for(delay)?;
        if let Some(on) = self.recovery_installed().await?.first() {
            bail!("a recovery key is already installed ({on}); `owner replace-recovery` installs the config's key in its place");
        }
        self.recovery_key_stands_apart(key).await?;
        self.say_recovery_delay(validator, delay).await?;
        let nonce = self.install_nonce_for(kernel::validator_id(validator)).await?;
        let call = kernel::add_recovery_calldata(self.account, validator, kernel::recovery_install_data(key, delay), nonce);
        self.send_raw_at(call, SignAs::Owner, sponsored, None).await
    }

    /// Owner operation (#673): the validator that answers for the agent's
    /// vouchers on payment channels is installed on the account, once. It
    /// holds no key and lets no operation through; which vouchers it answers
    /// for is each mandate's to say.
    pub async fn add_vouchers(&self, sponsored: bool) -> Result<Included> {
        let validator = self.voucher_validator()?;
        if self.answers_for_vouchers(validator).await? {
            bail!("the validator of vouchers {validator} is installed already");
        }
        let vid = kernel::validator_id(validator);
        let call = kernel::install_validation_call(vid, Bytes::new(), self.install_nonce_for(vid).await?);
        self.send_raw_at(kernel::execute_calldata(self.account, U256::ZERO, &call), SignAs::Owner, sponsored, None).await
    }

    /// Owner operation: it is taken off again, and with it every earlier
    /// instance the account still has, a withdrawn one included: that is the
    /// one an owner most wants off. No voucher given before is good after it.
    pub async fn remove_vouchers(&self, sponsored: bool) -> Result<Included> {
        let mut calls = Vec::new();
        for validator in self.voucher_validators() {
            if self.is_installed(validator).await? {
                eprintln!("taking off:     the validator of vouchers {validator}");
                calls.push((self.account, U256::ZERO, kernel::uninstall_validator_call(validator)));
            }
        }
        if calls.is_empty() {
            bail!("no validator of vouchers that the deployments file names, an earlier one included, is installed on this account");
        }
        self.send_raw_at(kernel::execute_batch_calldata(calls), SignAs::Owner, sponsored, None).await
    }

    /// Whether the account takes `validator`'s word for a voucher, as the
    /// validator reads the account: installed, and not ended since by an
    /// `invalidateNonce`, which leaves the installation in Kernel's record.
    pub(crate) async fn answers_for_vouchers(&self, validator: Address) -> Result<bool> {
        crate::abi::IVoucherValidator::new(validator, self.provider.clone())
            .isInitialized(self.account)
            .call()
            .await
            .with_context(|| format!("asking the validator of vouchers {validator} whether this account has it"))
    }

    /// Every validator of vouchers the deployments file has for this chain:
    /// the current one, and the earlier ones, which stay on an account until
    /// its owner takes them off.
    fn voucher_validators(&self) -> Vec<Address> {
        self.dep.voucher_validator.into_iter().chain(self.dep.superseded("voucherValidator")).collect()
    }

    /// The chain's validator of vouchers, as the deployments file names it.
    pub(crate) fn voucher_validator(&self) -> Result<Address> {
        let validator = self.dep.voucher_validator.context("the deployments file names no `voucherValidator` for this chain: payment channels are not available on it")?;
        match self.dep.withdrawn.get(&validator) {
            Some(why) => bail!("{}", crate::agent::withdrawn_vouchers_notice(validator, why)),
            None => Ok(validator),
        }
    }

    /// A recovery key is a third key. One that is the owner key recovers
    /// nothing when that key is lost; one that is the agent's key sits on
    /// the agent's machine and could make itself root from there. All three
    /// are key specs of the same shape in the config, so the mistake is
    /// easy to make.
    async fn recovery_key_stands_apart(&self, key: &hw_signer::PublicKey) -> Result<()> {
        let same = |other: &hw_signer::PublicKey| other.x == key.x && other.y == key.y;
        let root = IKernel::new(self.account, self.provider.clone()).rootValidator().call().await?;
        let validator = Address::from_slice(&root[1..21]);
        if root[0] == 0x01 && self.known_validators().contains(&validator) {
            let k = IP256ValidatorView::new(validator, self.provider.clone()).publicKeys(self.account).call().await?;
            if same(&hw_signer::PublicKey { x: k.x.0, y: k.y.0 }) {
                bail!(
                    "the config's recovery key is the account's root key: it would recover nothing when that key is lost. \
                     The recovery key is a separate key, kept apart from the owner's\n  {}",
                    key_text(key, "  ")
                );
            }
        } else {
            eprintln!("root validator {validator} is not one of this repository's P-256 validators; the recovery key is not compared with the root key");
        }
        match self.agent_key_if_readable()? {
            Some(agent) if same(&agent) => bail!(
                "the config's recovery key is the agent's key: it sits on the agent's machine, and from there it could make itself root. \
                 The recovery key is a separate key, kept cold\n  {}",
                key_text(key, "  ")
            ),
            Some(_) => {}
            None => eprintln!("the agent's key could not be opened here; the recovery key is not compared with it"),
        }
        Ok(())
    }

    /// The current recovery validators with a key installed that the owner
    /// key may change: installed, and not root at the moment (Kernel does not
    /// uninstall the root validator; after `owner recover` the handover is
    /// finished first). One, unless an account was given both kinds.
    async fn recovery_to_change(&self) -> Result<Vec<(Address, hw_signer::PublicKey)>> {
        let mut on = Vec::new();
        for validator in self.recovery_installed().await? {
            on.push(self.recovery_to_change_at(validator).await?);
        }
        if on.is_empty() {
            bail!("{NO_RECOVERY_KEY}");
        }
        Ok(on)
    }

    /// [`Session::recovery_to_change`] for a given recovery validator: a
    /// current one, or an earlier one the deployments file keeps.
    async fn recovery_to_change_at(&self, validator: Address) -> Result<(Address, hw_signer::PublicKey)> {
        if !self.is_installed(validator).await? {
            bail!("{NO_RECOVERY_KEY} ({validator})");
        }
        let root = IKernel::new(self.account, self.provider.clone()).rootValidator().call().await?;
        if root == kernel::validator_id(validator) {
            bail!(
                "the recovery key is root now (after `owner recover`): finish the handover first with \
                 `owner set-root --as-recovery`, then change the recovery key with the new owner key"
            );
        }
        let k = IP256ValidatorView::new(validator, self.provider.clone()).publicKeys(self.account).call().await?;
        Ok((validator, hw_signer::PublicKey { x: k.x.0, y: k.y.0 }))
    }

    /// Owner operation: the installed recovery key is replaced by `key`,
    /// with the config's `recoveryDelay` (issues #114 and #557). For a
    /// recovery file that was stolen, lost, or is to change hands, for a
    /// recovery that is on record and not the owner's, and for another delay.
    /// One operation; the old key can sign nothing after it.
    pub async fn replace_recovery(&self, key: &hw_signer::PublicKey, sponsored: bool) -> Result<Included> {
        let on = self.recovery_to_change().await?;
        let delay = self.cfg.recovery_delay()?;
        let validator = self.recovery_validator_for(delay)?;
        if let [(at, installed)] = on.as_slice() {
            let state = self.recovery_state(*at).await?;
            // the same key installed afresh is a change where the one installed can sign nothing (#818)
            let unchanged = installed == key && state.as_ref().map(|s| s.delay) == delay && !state.is_some_and(|s| s.ready_at != 0);
            if unchanged && self.recovery_cannot_sign(*at).await?.is_none() {
                bail!("the config's recovery key is the one installed already, with the same `recoveryDelay`: {}", key_text(key, "  "));
            }
        }
        self.recovery_key_stands_apart(key).await?;
        self.say_recovery_delay(validator, delay).await?;
        let nonce = self.install_nonce_for(kernel::validator_id(validator)).await?;
        let on: Vec<Address> = on.into_iter().map(|(at, _)| at).collect();
        let call = kernel::replace_recovery_calldata(self.account, &on, validator, kernel::recovery_install_data(key, delay), nonce);
        self.send_raw_at(call, SignAs::Owner, sponsored, None).await
    }

    /// Owner operation: the recovery key is removed and none takes its place.
    pub async fn remove_recovery(&self, sponsored: bool) -> Result<Included> {
        let on: Vec<Address> = self.recovery_to_change().await?.into_iter().map(|(at, _)| at).collect();
        let call = kernel::remove_recovery_calldata(self.account, &on);
        self.send_raw_at(call, SignAs::Owner, sponsored, None).await
    }

    /// Recovery operation: the recovery key makes itself root (the owner's
    /// device is lost or broken).
    /// Owner operation after a redeploy (docs/REDEPLOY.md): the recovery key
    /// on an earlier recovery validator the deployments file keeps
    /// (`p256RecoveryValidatorV<n>`) is removed, its grant of
    /// `changeRootValidator` withdrawn. Until then that key can still take
    /// root through it. Refused while the current recovery validator holds no
    /// key, which would leave the account without one, unless
    /// `leave_no_recovery`.
    pub async fn remove_earlier_recovery(&self, earlier: Address, leave_no_recovery: bool, sponsored: bool) -> Result<Included> {
        if !self.earlier_recovery_validators().contains(&earlier) {
            bail!(
                "{earlier} is not an earlier recovery validator of the deployments file (p256RecoveryValidatorV<n> or \
                 timelockedP256RecoveryValidatorV<n>)"
            );
        }
        // a current one that holds a key and can sign nothing is no recovery key to be left with (#818)
        let mut cannot = String::new();
        if !leave_no_recovery && self.recovery_able(&self.current_recovery_validators(), &mut cannot).await?.is_empty() {
            if !cannot.is_empty() {
                bail!(
                    "the current recovery validator holds a key on this account and can sign no recovery with it:\n{cannot}\
                     `owner replace-recovery` installs it afresh first, so that removing the earlier one does not leave the account \
                     without a recovery key (or add --leave-no-recovery)"
                );
            }
            bail!(
                "the current recovery validator holds no key on this account: `owner add-recovery` installs one first, \
                 so that removing the earlier one does not leave the account without a recovery key (or add --leave-no-recovery)"
            );
        }
        let (validator, _) = self.recovery_to_change_at(earlier).await?;
        let call = kernel::remove_recovery_calldata(self.account, &[validator]);
        self.send_raw_at(call, SignAs::Owner, sponsored, None).await
    }

    pub async fn recover(&self, sponsored: bool) -> Result<Included> {
        // no key installed is said here, for every kind of key: without this a removed
        // recovery key shows as a revert at estimation
        let validator = self.recovery_in_use().await?;
        self.say_recovery_from_earlier(validator);
        // with a delay: only while a start on record is due
        self.recovery_is_due(validator).await?;
        // the one choice above is the call's, the nonce key's and the key check's (#816): the
        // validator that checks the signature is the one the call makes the root
        let call = kernel::change_root_calldata(validator, None);
        self.send_raw_at(call, SignAs::Recovery(validator), sponsored, None).await
    }

    /// Root operation: hand root to `validator` holding `key`, and retire
    /// the validator of a lost (or replaced) owner key so it can sign
    /// nothing any more — not even an ERC-1271 message. `validator` may be
    /// the retired one itself: it is then uninstalled and reinstalled with
    /// the new key. Signed by the current root: the owner key, or the
    /// recovery key after `recover`.
    pub async fn set_root(
        &self,
        validator: Address,
        key: &hw_signer::PublicKey,
        retire: Option<Address>,
        signed_by_recovery: bool,
        sponsored: bool,
    ) -> Result<Included> {
        let reinstall = retire == Some(validator);
        if !reinstall && self.is_installed(validator).await? {
            bail!(
                "{validator} is already installed on this account: Kernel would keep its old key; \
                 pick another validator, or `--retire {validator}` to replace its key"
            );
        }
        if signed_by_recovery && retire.is_none() {
            bail!("after a recovery, retire the lost owner's validator: --retire <its address>");
        }
        let vid = kernel::validator_id(validator);
        // Kernel refuses an install under the nonce the id was installed with
        // before; after an uninstall, the stored nonce is still there.
        let nonce = self.install_nonce_for(vid).await?;
        let install = kernel::install_validator_call(vid, key, nonce);
        let change = kernel::change_root_calldata(validator, None);
        let me = self.account;
        let root_now = IKernel::new(me, self.provider.clone()).rootValidator().call().await?;
        let calls = match retire {
            // the same contract while it is root (a new key on the same
            // device, or a new device on the same validator): Kernel refuses
            // to uninstall the root validator (RootValidatorCannotBeRemoved),
            // so root pivots onto the installed recovery validator for the
            // length of this batch — atomically, under the current owner's
            // signature — and comes back on the new key.
            Some(old) if reinstall && root_now == vid => {
                let Some(&pivot) = self.recovery_installed().await?.first() else {
                    bail!(
                        "replacing the key of the root validator {validator} needs a place for root to stand \
                         meanwhile: install the recovery key first (`owner add-recovery`), or hand over to another \
                         validator instance and retire this one"
                    );
                };
                vec![
                    (me, U256::ZERO, kernel::change_root_calldata(pivot, None)),
                    (me, U256::ZERO, kernel::uninstall_validator_call(old)),
                    (me, U256::ZERO, install),
                    (me, U256::ZERO, change),
                ]
            }
            // the same contract, not root at the moment (after `recover`):
            // free it first, then install the new key
            Some(old) if reinstall => vec![
                (me, U256::ZERO, kernel::uninstall_validator_call(old)),
                (me, U256::ZERO, install),
                (me, U256::ZERO, change),
            ],
            // another contract: the old one can go once it is not root
            Some(old) => vec![
                (me, U256::ZERO, install),
                (me, U256::ZERO, change),
                (me, U256::ZERO, kernel::uninstall_validator_call(old)),
            ],
            None => vec![(me, U256::ZERO, install), (me, U256::ZERO, change)],
        };
        let sign_as = if signed_by_recovery { SignAs::RecoveryAsRoot } else { SignAs::Owner };
        self.send_raw_at(kernel::execute_batch_calldata(calls), sign_as, sponsored, None).await
    }

    /// [`Reader::token_limit_domain`], for this session's account.
    async fn token_limit_domain(&self, policy: Address, id32: B256, token: Address) -> Result<B256> {
        self.reader().token_limit_domain(policy, id32, token).await
    }

    /// What the chain holds for the config's permission, next to what the
    /// config says. The config is only the owner's *intent*: the chain changes
    /// when the owner signs a root operation (rotate / add / revoke), never
    /// because the file changed. What `permission show` prints, and the MCP
    /// server's `mandate_show` returns.
    ///
    /// Answers with the text and the number of its lines where the chain is
    /// not as the config says (a `DIFF`, or the permission not installed),
    /// counted where each is written: what `--check` goes by (#405). With
    /// `installed_follows` the caller prints `installed_text` after it, and
    /// the closing line that points there is left out.
    pub async fn permission_text(&self, installed_follows: bool) -> Result<(String, usize)> {
        use crate::abi::{IAgentPolicyView, IP256SignerView};
        let mut out = String::new();
        let id = self.cfg.permission_id()?;
        let id32 = B256::right_padding_from(id.as_slice());
        // the lines where the chain is not as the config says, counted as they are written
        let mut differ = 0usize;
        let kernel_account = IKernel::new(self.account, self.provider.clone());
        let pc = kernel_account.permissionConfig(id).call().await?;
        writeln!(out, "account:        {}", self.account)?;
        writeln!(out, "permission:     {id}")?;
        if pc.signer == Address::ZERO {
            writeln!(out, "on chain:       NOT INSTALLED — the config describes nothing the account enforces")?;
            return Ok((out, 1));
        }
        if let Some(why) = self.dep.withdrawn.get(&pc.signer) {
            writeln!(out, "signer module:  {}", pc.signer)?;
            writeln!(out, "  WITHDRAWN       {why}: the owner moves the mandate off this signer (`permission rotate`); until then the agent's operations are refused here")?;
        }
        // The permission as Kernel holds it (AK8-05). Kernel takes a permission of a signer alone and
        // then checks the agent's signature and nothing else, and it passes over a policy whose entry
        // carries a flag: neither is a mandate, whatever the lines below would read. A module the
        // deployments file does not name answers the views as it likes
        #[cfg(not(feature = "hybrid-experimental"))]
        let signer_now = self.dep.p256_signer;
        #[cfg(feature = "hybrid-experimental")]
        let signer_now = self.cfg.signer_module(&self.dep)?;
        if pc.signer != signer_now && !self.dep.superseded("p256Signer").contains(&pc.signer) {
            writeln!(
                out,
                "{}signer module   {}: not the signer module the deployments file names ({signer_now}), nor an earlier one it keeps: \
                 what checks the agent's signature there is not known here",
                mark(&mut differ, false),
                pc.signer
            )?;
        }
        if !pc.permissionFlag.is_zero() {
            writeln!(
                out,
                "{}permission flag {}: Kernel refuses the permission where the flag says to pass over it (0x0001 user operations, \
                 0x0002 signatures); this CLI installs none",
                mark(&mut differ, false),
                pc.permissionFlag
            )?;
        }
        if pc.policyData.is_empty() {
            writeln!(
                out,
                "{}policy module   NONE: the permission holds the agent key and no policy. Nothing of the config's terms is enforced: \
                 the agent key signs any call of the account",
                mark(&mut differ, false)
            )?;
        }
        // signer key
        #[cfg(not(feature = "hybrid-experimental"))]
        let on_key = IP256SignerView::new(pc.signer, self.provider.clone()).publicKeys(id32, self.account).call().await?;
        // the hybrid experiment's signer keeps the P-256 key with the hash of the second
        #[cfg(feature = "hybrid-experimental")]
        let (on_key, on_second) = match &self.cfg.second_key {
            None => (IP256SignerView::new(pc.signer, self.provider.clone()).publicKeys(id32, self.account).call().await?, None),
            Some(_) => {
                let keys = crate::abi::IHybridSignerView::new(pc.signer, self.provider.clone()).keys(id32, self.account).call().await.with_context(|| {
                    format!("the config names a `secondKey`, and the signer module on chain, {}, does not answer as a hybrid signer", pc.signer)
                })?;
                (IP256SignerView::publicKeysReturn { x: keys.x, y: keys.y }, Some(keys.second))
            }
        };
        let cfg_key = match &self.cfg.agent_public_key {
            Some(pk) => pk.parse("agentPublicKey")?,
            None => open_signer(&self.cfg.agent, Role::Agent)?.public_key()?,
        };
        let same_key = on_key.x.0 == cfg_key.x && on_key.y.0 == cfg_key.y;
        // in full, with the fingerprint: a cut key can be neither looked up nor told from another (issue #115)
        let on_key = hw_signer::PublicKey { x: on_key.x.0, y: on_key.y.0 };
        if same_key {
            writeln!(out, "{}agent key       chain and config: {}", mark(&mut differ, true), key_text(&on_key, "                  "))?;
        } else {
            writeln!(out, "{}agent key       chain:  {}", mark(&mut differ, false), key_text(&on_key, "                  "))?;
            writeln!(out, "                  config: {}", key_text(&cfg_key, "                  "))?;
        }
        #[cfg(feature = "hybrid-experimental")]
        if let (Some(on_second), Some(spec)) = (on_second, &self.cfg.second_key) {
            let cfg_second = alloy::primitives::keccak256(crate::hybrid::SecondKey::open(spec)?.public_key()?);
            if on_second == cfg_second {
                writeln!(out, "{}second key      chain and config: the key whose hash is {on_second}", mark(&mut differ, true))?;
            } else {
                writeln!(out, "{}second key      chain:  the key whose hash is {on_second}", mark(&mut differ, false))?;
                writeln!(out, "                  config: the key whose hash is {cfg_second}")?;
            }
        }
        // policies
        for data in &pc.policyData {
            let policy = Address::from_slice(&data[2..]);
            let earlier = self.dep.superseded("agentPolicy").contains(&policy);
            writeln!(out, "policy module:  {policy}{}", if earlier { " (an older AgentPolicy than deployments.agentPolicy)" } else { "" })?;
            if policy != self.dep.agent_policy && !earlier {
                writeln!(
                    out,
                    "{}policy module   {policy}: not the AgentPolicy the deployments file names ({}), nor an earlier one it keeps: \
                     what it enforces is not known here, and the lines below are its own answers",
                    mark(&mut differ, false),
                    self.dep.agent_policy
                )?;
            }
            if data[..2] != [0, 0] {
                writeln!(
                    out,
                    "{}policy flag     0x{}: Kernel passes over this policy where the flag says so (0x0001 user operations, 0x0002 \
                     signatures): the terms below are not enforced there",
                    mark(&mut differ, false),
                    hex::encode(&data[..2])
                )?;
            }
            if let Some(why) = self.dep.withdrawn.get(&policy) {
                writeln!(out, "  WITHDRAWN       {why}: the owner moves the mandate off this policy (`permission rotate`); until then the agent's operations are refused here")?;
            }
            // configs(account, id): validUntil, epoch, maxValuePerOp, budget, spent[, validAfter]
            let raw = self.provider.call(self.configs_request(policy, id32)).await?;
            let word = |i: usize| raw.chunks_exact(32).nth(i).map(U256::from_be_slice).unwrap_or_default();
            let (until, max, budget, spent, after) = (word(0), word(2), word(3), word(4), word(5));
            let p = &self.cfg.policy;
            // the number a rotation's review names the mandate by (#514, item 2)
            writeln!(out, "      installation    {} of this id on this policy", word(1))?;
            writeln!(out, "{}validUntil      chain {until} / config {}", mark(&mut differ, until == U256::from(p.valid_until)), p.valid_until)?;
            writeln!(out, "{}validAfter      chain {after} / config {}", mark(&mut differ, after == U256::from(p.valid_after)), p.valid_after)?;
            // the native amounts are in wei, and say so (#405)
            writeln!(out, "{}maxValuePerOp   chain {max} wei / config {} wei", mark(&mut differ, max.to_string() == p.max_value_per_op), p.max_value_per_op)?;
            writeln!(out, "{}budget          chain {budget} wei / config {} wei", mark(&mut differ, budget.to_string() == p.budget), p.budget)?;
            writeln!(out, "      spent           chain {spent} wei")?;
            // the totals over the mandate's life (#470); a policy from before them answers nothing
            let totals = crate::abi::IAgentPolicyTotals::new(policy, self.provider.clone());
            let in_config = self.cfg.totals()?;
            let native_total = answer(totals.total(self.account, id32).call().await)?.map(|t| (t.limit, t.spent));
            total_line(&mut out, &mut differ, "total", "", native_total, in_config.native, " wei")?;
            // the gas price ceiling (#514); a policy from before it answers nothing
            let gas = crate::abi::IAgentPolicyGas::new(policy, self.provider.clone());
            let stated = self.cfg.max_fee_per_gas()?;
            match (answer(gas.maxFeePerGas(self.account, id32).call().await)?, stated) {
                (Some(0), Some(config)) => writeln!(out, "{}maxFeePerGas    chain none / config {config} wei", mark(&mut differ, false))?,
                (Some(chain), Some(config)) => {
                    writeln!(out, "{}maxFeePerGas    chain {chain} wei / config {config} wei", mark(&mut differ, chain == config))?
                }
                (Some(0), None) => writeln!(out, "      maxFeePerGas    chain none / config not stated")?,
                (Some(chain), None) => {
                    writeln!(out, "      maxFeePerGas    chain {chain} wei / config not stated (proposed at the install)")?
                }
                (None, Some(_)) => {
                    writeln!(out, "{}maxFeePerGas    this policy version has no gas price ceiling", mark(&mut differ, false))?
                }
                (None, None) => {}
            }
            // the paymasters the config names (#514), each as the chain holds it
            for (pm, token, price) in self.cfg.paymasters()? {
                let config = paymaster_text(token, price);
                match answer(gas.paymaster(self.account, id32, pm).call().await)? {
                    Some(pin) if pin.named => {
                        let chain = paymaster_text(pin.token, u128::try_from(pin.price).unwrap_or(u128::MAX));
                        writeln!(out, "{}paymaster       {pm} chain {chain} / config {config}", mark(&mut differ, chain == config))?
                    }
                    Some(_) => writeln!(out, "{}paymaster       {pm} chain not named / config {config}", mark(&mut differ, false))?,
                    None => writeln!(out, "{}paymaster       {pm}: this policy version names no paymasters", mark(&mut differ, false))?,
                }
            }
            let view = IAgentPolicyView::new(policy, self.provider.clone());
            let params = self.cfg.policy_params(&self.token_domains)?;
            for (target, selector) in params.targets.iter().zip(&params.selectors) {
                let allowed = view.isAllowed(self.account, id32, *target, *selector).call().await?;
                writeln!(out, "{}allow           {target} {selector}{}", mark(&mut differ, allowed), if allowed { "" } else { "  — in the config, NOT allowed on chain" })?;
            }
            for (token, max, budget, domain) in &params.tokens {
                // a view the policy lacks is said; a read that failed is an error, never a line (AK8-05)
                let limit = answer(view.tokenLimit(self.account, id32, *token).call().await)?;
                match limit {
                    Some(l) => {
                        // x402 is on for a token when its limit holds the token's signing domain (#405):
                        // the separator is the last word `tokenLimit` returns, the sixth since payee
                        // lists and the fifth before them; a policy from before x402 returns four
                        let on_chain = self.token_limit_domain(policy, id32, *token).await?;
                        let x402 = |d: &B256| if d.is_zero() { "off" } else { "on" };
                        let other_domain = !on_chain.is_zero() && !domain.is_zero() && on_chain != *domain;
                        writeln!(
                            out,
                            "{}token           {token} chain {} per operation, {} budget (spent {}), x402 {} / config {max} per operation, {budget} budget, x402 {}{}",
                            mark(&mut differ, l.set && l.maxPerOp == *max && l.budget == *budget && on_chain == *domain),
                            l.maxPerOp,
                            l.budget,
                            l.spent,
                            x402(&on_chain),
                            x402(domain),
                            if other_domain { "  — x402 is on for another signing domain than the token's now" } else { "" }
                        )?
                    }
                    None => writeln!(out, "{}token           {token}: this policy version has no token limits", mark(&mut differ, false))?,
                }
                let chain = match native_total {
                    Some(_) => answer(totals.tokenTotal(self.account, id32, *token).call().await)?.map(|t| (t.limit, t.spent)),
                    None => None,
                };
                let config = in_config.tokens.iter().find(|t| t.0 == *token).map_or(0, |t| t.1);
                total_line(&mut out, &mut differ, "token total", &format!("{token} "), chain, config, "")?;
            }
            if !params.tokens.is_empty() {
                writeln!(out, "      units           a token's amounts are in its smallest units (for a token of 6 decimals, 1000000 is one)")?;
            }
            // the limits per token id: each is a token's limit under the id's key
            let ids = crate::abi::IAgentPolicyIds::new(policy, self.provider.clone());
            for (token, id, max, budget) in self.cfg.token_ids()? {
                let limit = match answer(ids.idAsset(token, id).call().await)? {
                    Some(key) => answer(view.tokenLimit(self.account, id32, key).call().await)?,
                    None => None,
                };
                match limit {
                    Some(l) => writeln!(
                        out,
                        "{}token id        {token} id {id} chain {} per operation, {} budget (spent {}) / config {max} per operation, {budget} budget",
                        mark(&mut differ, l.set && l.maxPerOp == max && l.budget == budget),
                        l.maxPerOp,
                        l.budget,
                        l.spent
                    )?,
                    None => {
                        writeln!(out, "{}token id        {token} id {id}: this policy version has no limits per token id", mark(&mut differ, false))?
                    }
                }
                let chain = match native_total {
                    Some(_) => answer(totals.idTotal(self.account, id32, token, id).call().await)?.map(|t| (t.limit, t.spent)),
                    None => None,
                };
                let config = in_config.ids.iter().find(|i| i.0 == token && i.1 == id).map_or(0, |i| i.2);
                total_line(&mut out, &mut differ, "token id total", &format!("{token} id {id} "), chain, config, "")?;
            }
            // the period and the venues, on a policy that has them
            let trading = crate::abi::IAgentPolicyTrading::new(policy, self.provider.clone());
            match answer(trading.period(self.account, id32).call().await)? {
                Some(on) => {
                    writeln!(out, "{}period          chain {} s / config {} s", mark(&mut differ, on.seconds_ == p.period), on.seconds_, p.period)?;
                    for v in &p.venues {
                        let pin = trading.venue(self.account, id32, v.decoder).call().await?;
                        let ours = self.venues.get(&v.decoder).map(|o| o.code_hash).unwrap_or_default();
                        let config = alloy::primitives::keccak256(v.config()?);
                        writeln!(
                            out,
                            "{}venue           {} code {} config {}",
                            mark(&mut differ, pin.codeHash == ours && pin.configHash == config),
                            v.decoder,
                            if pin.codeHash == ours { "as on chain now" } else { "NOT the pinned code" },
                            if pin.configHash == config { "as in the config" } else { "NOT the config's" },
                        )?;
                        // what a CoW Swap venue's orders commit to beyond their signed fields (#670)
                        if let Some(said) = v.order_data()? {
                            writeln!(out, "     {:<16}{said}", "order data")?;
                        }
                    }
                }
                None if p.period != 0 || !p.venues.is_empty() => {
                    writeln!(out, "{}period/venues  this policy version has neither", mark(&mut differ, false))?
                }
                None => {}
            }
            // payees: each listed one must be allowed, and an address nobody listed must not be
            let probe = Address::from_slice(&alloy::primitives::keccak256(b"agent-keys: not a payee")[12..]);
            for (token, ..) in &params.tokens {
                let list = params.payees.iter().find(|p| p.0 == *token).map(|p| p.1.as_slice()).unwrap_or(&[]);
                let Some(open) = answer(view.payeeAllowed(self.account, id32, *token, probe).call().await)? else {
                    if !list.is_empty() {
                        writeln!(out, "{}payees          {token}: this policy version has no payee lists — anyone can be paid", mark(&mut differ, false))?;
                    }
                    continue;
                };
                if list.is_empty() {
                    // Without a list a token is paid to nobody while the agent names no recipient of it,
                    // and to anyone the agent picks once a transfer of it is allowed or x402 is on (#514)
                    let mut reached = open && !self.token_limit_domain(policy, id32, *token).await?.is_zero();
                    for selector in TRANSFERS {
                        reached = reached || (open && view.isAllowed(self.account, id32, *token, selector.into()).call().await?);
                    }
                    let chain = if !open {
                        "a list"
                    } else if reached {
                        "anyone"
                    } else {
                        "none"
                    };
                    let config = match self.cfg.policy.tokens.iter().find(|t| t.token == *token).and_then(|t| t.payees.as_ref()) {
                        Some(crate::agent::Payees::Word(crate::agent::PayeeWord::None)) => "none",
                        Some(crate::agent::Payees::Word(crate::agent::PayeeWord::Anyone)) => "anyone",
                        _ => "not stated",
                    };
                    // "none" is paid to nobody: a chain that pays anyone is not it (AK8-05)
                    writeln!(out, "{}payees          {token} chain {chain} / config {config}", mark(&mut differ, open && !(reached && config == "none")))?;
                    if reached {
                        writeln!(out, "  OPEN            {}", open_payees(*token, &self.config_file, id))?;
                    }
                }
                for payee in list {
                    let listed = view.payeeAllowed(self.account, id32, *token, *payee).call().await?;
                    writeln!(
                        out,
                        "{}payee           {token} -> {payee}{}",
                        mark(&mut differ, listed && !open),
                        match (listed, open) {
                            (_, true) => "  — in the config, but the chain allows anyone",
                            (false, _) => "  — in the config, NOT a payee on chain",
                            _ => "",
                        }
                    )?;
                }
            }
            // the ids, each under its `idAsset` as a token (#514): open on chain where its
            // contract's transfer or transferFrom is allowed and it has no list
            for (contract, of, ..) in self.cfg.token_ids()? {
                let asset = owner_core::kernel::id_asset(contract, of);
                let list = params.payees.iter().find(|p| p.0 == asset).map(|p| p.1.as_slice()).unwrap_or(&[]);
                let Some(open) = answer(view.payeeAllowed(self.account, id32, asset, probe).call().await)? else { continue };
                if list.is_empty() {
                    let mut reached = false;
                    for selector in ID_TRANSFERS {
                        reached = reached || (open && view.isAllowed(self.account, id32, contract, selector.into()).call().await?);
                    }
                    let chain = if !open {
                        "a list"
                    } else if reached {
                        "anyone"
                    } else {
                        "none"
                    };
                    let entry = self.cfg.policy.token_ids.iter().find(|t| t.token == contract && t.id.parse::<U256>().ok() == Some(of));
                    let config = match entry.and_then(|t| t.payees.as_ref()) {
                        Some(crate::agent::Payees::Word(crate::agent::PayeeWord::None)) => "none",
                        Some(crate::agent::Payees::Word(crate::agent::PayeeWord::Anyone)) => "anyone",
                        _ => "not stated",
                    };
                    writeln!(
                        out,
                        "{}payees          {contract} id {of} chain {chain} / config {config}",
                        mark(&mut differ, open && !(reached && config == "none"))
                    )?;
                    if reached {
                        writeln!(out, "  OPEN            {}", open_id_payees(contract, of, &self.config_file, id))?;
                    }
                }
                for payee in list {
                    let listed = view.payeeAllowed(self.account, id32, asset, *payee).call().await?;
                    writeln!(
                        out,
                        "{}payee           {contract} id {of} -> {payee}{}",
                        mark(&mut differ, listed && !open),
                        match (listed, open) {
                            (_, true) => "  — in the config, but the chain allows anyone",
                            (false, _) => "  — in the config, NOT a payee on chain",
                            _ => "",
                        }
                    )?;
                }
            }
            // the guardian and what is paused (#251); a policy from before them answers nothing
            let guard = crate::abi::IAgentPolicyGuardian::new(policy, self.provider.clone());
            if let Some(face) = answer(guard.nativeFace(self.account, id32).call().await)? {
                let chain = (!face.token.is_zero()).then_some((face.token, face.decimals));
                let config = self.cfg.policy.native_face.map(|f| (f.token, f.decimals));
                let text = |f: Option<(Address, u8)>| f.map_or("none".to_string(), |(t, d)| format!("{t} ({d} decimals)"));
                writeln!(out, "{}nativeFace      chain {} / config {}", mark(&mut differ, chain == config), text(chain), text(config))?;
            }
            if let Some(g) = answer(guard.guardian(self.account, id32).call().await)? {
                writeln!(out, "      guardian        {}", if g.is_zero() { "none".to_string() } else { g.to_string() })?;
                let mut modules: Vec<Address> = self.cfg.policy.venues.iter().map(|v| v.decoder).collect();
                modules.extend(self.dep.safe_shapes.filter(|_| self.cfg.allows_safe()));
                for module in modules {
                    if let Some(line) = pause_line(&self.provider, policy, self.account, id32, module).await? {
                        writeln!(out, "{line}")?;
                    }
                }
            }
        }
        if !installed_follows {
            writeln!(
                out,
                "(entries allowed on chain but absent from the config are not listed here: the chain keeps no list of them; \
                 `permission show --installed` reads them from the transaction that installed the permission)"
            )?;
        }
        Ok((out, differ))
    }

    /// The reader of this session's account.
    pub(crate) fn reader(&self) -> Reader {
        let stakers = self.dep.kernel_factory_staker.into_iter().chain(self.dep.superseded("kernelFactoryStaker"));
        Reader {
            provider: self.provider.clone(),
            chain_id: self.dep.chain_id,
            account: self.account,
            entry_point: self.dep.entry_point,
            factories: std::iter::once(self.dep.kernel_factory).chain(stakers).collect(),
        }
    }

    /// [`Reader::configs_request`], for this session's account.
    fn configs_request(&self, policy: Address, id32: B256) -> TransactionRequest {
        self.reader().configs_request(policy, id32)
    }

    /// Whether the policy held the permission's installation `epoch` at the
    /// block `block` ("this epoch, and installed", as [`Session::install_block`]
    /// reads it); `None` where the node does not answer for that block's
    /// state. For `permission spent` (#497): an installation that was there
    /// before a window began carried nothing into it.
    pub(crate) async fn installed_at(&self, policy: Address, id32: B256, epoch: u32, block: u64) -> Option<bool> {
        let raw = self.provider.call(self.configs_request(policy, id32)).block(BlockId::number(block)).await.ok()?;
        let word = |i: usize| raw.chunks_exact(32).nth(i).map(U256::from_be_slice).unwrap_or_default();
        Some(!word(0).is_zero() && word(1) == U256::from(epoch))
    }

    /// The mandate the permission was last installed with, read from the
    /// transaction that installed it, as [`Session::installed_text`] says
    /// how; `None` when the permission is not installed. What `permission
    /// show --installed` lists and `permission review` holds the agent's
    /// operations to.
    pub async fn installed_terms(&self, from_block: Option<u64>) -> Result<Option<Installed>> {
        let id = self.cfg.permission_id()?;
        let Some((policy, hash, block, scanned)) = self.find_install(id, from_block).await? else {
            return Ok(None);
        };
        Ok(Some(self.read_install(id, policy, hash, block, scanned).await?))
    }

    /// [`Reader::find_install`], for this session's account.
    async fn find_install(&self, id: PermissionId, from_block: Option<u64>) -> Result<Option<(Address, B256, u64, (u64, u64))>> {
        self.reader().find_install(id, from_block).await
    }

    /// [`Reader::last_install`], for this session's account.
    pub(crate) async fn last_install(&self, policy: Address, id32: B256, start: u64, end: u64) -> Result<Option<(B256, u64)>> {
        self.reader().last_install(policy, id32, start, end).await
    }

    /// [`Reader::self_calls`], for this session's account.
    fn self_calls(&self, init_code: &[u8], call_data: &Bytes) -> Vec<Bytes> {
        self.reader().self_calls(init_code, call_data)
    }

    /// [`Reader::installed_data`], for this session's account.
    async fn installed_data(&self, id: PermissionId, policy: Address, hash: B256, block: u64) -> Result<Bytes> {
        self.reader().installed_data(id, policy, hash, block).await
    }

    /// [`Reader::read_install`], for this session's account.
    pub(crate) async fn read_install(&self, id: PermissionId, policy: Address, hash: B256, block: u64, scanned: (u64, u64)) -> Result<Installed> {
        self.reader().read_install(id, policy, hash, block, scanned).await
    }

    /// The entries the permission was installed with, read from the
    /// transaction that installed it (#405): what `permission show
    /// --installed` adds. The policy emits one event at an install,
    /// `AgentPolicySet`, and none for the entries, which are in the install's
    /// calldata and nowhere else on chain. So: the last such event for this
    /// account and id, its transaction, the account's `installValidations`
    /// in it, and the policy's parameters as the phone's review reads them.
    /// The event is looked for in the block the policy's state puts the
    /// install in ([`Session::install_block`]), or, with `from_block`, in the
    /// logs from that block on: a public RPC serves logs a few blocks a
    /// request, so a scan of even a day's blocks takes minutes there.
    ///
    /// Each entry is read back from the chain before it is printed. A line
    /// is `ok` when the chain holds the entry now and the config names it,
    /// and a `DIFF` when the config does not name it or the chain does not
    /// confirm it. A permission installed in a way this does not read is an
    /// error, and nothing of it is listed: a list that may not be whole would
    /// read as whole. Answers with the text and the number of its `DIFF`
    /// lines.
    pub async fn installed_text(&self, from_block: Option<u64>) -> Result<(String, usize)> {
        let mut out = String::new();
        let mut differ = 0usize;
        let id = self.cfg.permission_id()?;
        let Some(Installed { policy, hash, block, terms, scanned: (start, end) }) = self.installed_terms(from_block).await? else {
            // said above, and counted there
            writeln!(out, "installed:      nothing: the permission is not installed")?;
            return Ok((out, differ));
        };

        writeln!(out, "installed:      by the transaction {hash} (block {block}); each entry of it is read back from the chain")?;
        let params = self.cfg.policy_params(&self.token_domains)?;
        let (token_ids, paymasters, totals) = (self.cfg.token_ids()?, self.cfg.paymasters()?, self.cfg.totals()?);
        for entry in self.reader().entries(id, policy, &terms).await? {
            // whether the config names the entry
            let named = match &entry.key {
                EntryKey::Allow(target, selector) => params.targets.iter().zip(&params.selectors).any(|(t, s)| t == target && s == selector),
                EntryKey::Token(token) => params.tokens.iter().any(|t| t.0 == *token),
                EntryKey::Payee(asset, payee) => params.payees.iter().find(|p| p.0 == *asset).is_some_and(|p| p.1.contains(payee)),
                // nothing of the config to hold it to: said, and with the owner's ways to close one that is open
                EntryKey::NoPayees { token, id: of, open } => {
                    match (open, of) {
                        (true, Some(of)) => writeln!(out, "  OPEN            {}", open_id_payees(*token, *of, &self.config_file, id))?,
                        (true, None) => writeln!(out, "  OPEN            {}", open_payees(*token, &self.config_file, id))?,
                        (false, _) => writeln!(out, "     {:<16}{}", entry.label, entry.what)?,
                    }
                    continue;
                }
                EntryKey::Period(period) => self.cfg.policy.period == *period,
                EntryKey::Venue(decoder) => self.cfg.policy.venues.iter().any(|v| v.decoder == *decoder),
                EntryKey::TokenId(token, of) => token_ids.iter().any(|i| i.0 == *token && i.1 == *of),
                EntryKey::ShapeJudge(judge) => self.shapes.iter().any(|s| s.0 == *judge),
                EntryKey::Paymaster(pm, token, price) => paymasters.contains(&(*pm, *token, *price)),
                EntryKey::MaxFeePerGas(ceiling) => self.cfg.max_fee_per_gas()?.is_none_or(|c| c == *ceiling),
                EntryKey::NativeFace(token, decimals) => self.cfg.policy.native_face.is_some_and(|f| f.token == *token && f.decimals == *decimals),
                EntryKey::Total => totals.native != 0,
                EntryKey::TokenTotal(token) => totals.tokens.iter().any(|t| t.0 == *token),
                EntryKey::IdTotal(token, of) => totals.ids.iter().any(|i| i.0 == *token && i.1 == *of),
            };
            installed_line(&mut out, &mut differ, entry.label, entry.what, entry.held, named)?;
        }
        if let Some(carry) = terms.carry {
            writeln!(
                out,
                // the install names the predecessor; the policy carries its counts per period only
                // under the same period, and its totals under any (#487)
                "      continues       the permission {} on the policy {} (epoch {}), as the install names it: \
                 its spent amounts where the budget period is the same, its totals whatever the period",
                carry.id, carry.policy, carry.epoch
            )?;
        }
        writeln!(out, "{}", install_note(from_block, (start, end)))?;
        Ok((out, differ))
    }

    /// This repository's P-256 validators on this chain: the only root
    /// validators whose key the CLI knows how to read.
    pub(crate) fn known_validators(&self) -> Vec<Address> {
        [Some(self.dep.p256_validator), self.dep.p256_recovery_validator, self.dep.timelocked_recovery_validator]
            .into_iter()
            .flatten()
            .chain(self.dep.superseded("p256Validator"))
            .chain(self.earlier_recovery_validators())
            .collect()
    }

    /// The hybrid experiment (#373, #378): the calls that take off the account
    /// every validator but `recovery` and `roots`, and every grant of
    /// `changeRootValidator` but `recovery`'s, the validators the deployments
    /// file does not name included. A recovery validator left on changes the
    /// root with its one key; a root validator left on vouches for a message
    /// signed with its one key. Kernel keeps no list of an account's
    /// validators, but the account's events are the list
    /// ([`Session::validators_from_events`]): they give the candidates, and the
    /// chain as it is now gives the state. A grant Kernel still records is
    /// withdrawn wherever it is, installed or not: Kernel keeps a grant across
    /// an uninstall, so "off" is "has no right". An installed validator is
    /// uninstalled. `recovery` is installed with its right by the same
    /// operation; `roots` are the present root (Kernel does not uninstall the
    /// root: the caller takes it off after the root has changed) and the next.
    /// A validator the deployments file names, or a root, that the chain shows
    /// installed or granted and the events do not show means the logs were cut
    /// short: refused, with nothing sent.
    #[cfg(feature = "hybrid-experimental")]
    async fn validators_off(&self, recovery: Address, roots: [Address; 2]) -> Result<Vec<Bytes>> {
        let (installed, granted) = self.validators_from_events().await?;
        let kernel_view = IKernel::new(self.account, self.provider.clone());
        let change_root = IKernel::changeRootValidatorCall::SELECTOR.into();
        for validator in self.known_validators().into_iter().chain(roots) {
            let vid = kernel::validator_id(validator);
            let unseen = (self.is_installed(validator).await? && !installed.contains(&validator))
                || (kernel_view.isAllowedSelector(vid, change_root).call().await? && !granted.contains(&vid));
            if unseen {
                bail!(
                    "the chain shows the validator {validator} installed or allowed to change the root, and the account's events do not: \
                     the RPC's logs are incomplete. Nothing was sent; an RPC that serves the account's whole history can"
                );
            }
        }
        let recovery_vid = kernel::validator_id(recovery);
        let mut calls = Vec::new();
        for vid in granted {
            if vid != recovery_vid && kernel_view.isAllowedSelector(vid, change_root).call().await? {
                calls.push(IKernel::grantAccessCall { vId: vid, selector: change_root, allow: false }.abi_encode().into());
            }
        }
        for validator in installed {
            if validator != recovery && !roots.contains(&validator) && self.is_installed(validator).await? {
                calls.push(kernel::uninstall_validator_call(validator));
            }
        }
        Ok(calls)
    }

    /// The hybrid experiment (#378): the account's candidates from its events,
    /// from the block it was created in to the latest: the validators ever
    /// installed (`ModuleInstalled` of module type 1) and the validations ever
    /// granted `changeRootValidator` (`SelectorSet` with `allowed`). Read in
    /// chunks within the RPC's range limit. An RPC that does not serve the
    /// account's history, or answers with an error, ends it in an error, and
    /// the caller sends nothing. So does one that answers a pruned range with
    /// no logs and no error (#382): Kernel's `initialize` installs the first
    /// root with a `ModuleInstalled` in the block the account is created in,
    /// so an answer without it in that block is a history cut short.
    ///
    /// The same events show the account's executors and fallback handlers
    /// (#381), module types the migration does not handle: an executor makes
    /// the account act through `executeFromExecutor`, and a fallback handler
    /// answers calls to it, neither with the pair's signatures. Each one ever
    /// installed is confirmed against the chain as it is now
    /// ([`Session::no_executor_or_fallback`]), and one still installed is
    /// refused.
    #[cfg(feature = "hybrid-experimental")]
    async fn validators_from_events(&self) -> Result<(Vec<Address>, Vec<alloy::primitives::FixedBytes<21>>)> {
        use crate::abi::IKernelEvents::{ModuleInstalled, SelectorSet};
        let refused = "the account's validators and grants cannot be read from its events, so `owner hybrid` cannot take them all off: \
                       nothing was sent. An RPC that serves the account's whole history (eth_getCode at earlier blocks, eth_getLogs) can";
        let latest = self.provider.get_block_number().await.context(refused)?;
        let first = self.first_block(latest).await.context(refused)?;
        let base = alloy::rpc::types::Filter::new()
            .address(self.account)
            .event_signature(vec![ModuleInstalled::SIGNATURE_HASH, SelectorSet::SIGNATURE_HASH]);
        let (logs, _) = crate::x402::scan_in_chunks(first, latest, |lo, hi| {
            let filter = base.clone().from_block(lo).to_block(hi);
            async move { Ok(self.provider.get_logs(&filter).await?) }
        })
        .await
        .context(refused)?;
        let change_root: alloy::primitives::FixedBytes<4> = IKernel::changeRootValidatorCall::SELECTOR.into();
        let (mut installed, mut granted) = (Vec::new(), Vec::new());
        // module types 2 and 3 (#381): the executors, the fallback handlers with their transactions, every selector set
        let (mut executors, mut fallbacks, mut selectors) = (Vec::new(), Vec::new(), Vec::new());
        let mut root_at_creation = false;
        for log in logs {
            if log.address() != self.account {
                bail!("the RPC answered eth_getLogs for the account with a log of {}: {refused}", log.address());
            }
            match log.topic0() {
                Some(&ModuleInstalled::SIGNATURE_HASH) => {
                    let ev = ModuleInstalled::decode_log_data(log.data()).context(refused)?;
                    if ev.moduleTypeId == U256::from(1u8) {
                        root_at_creation |= log.block_number == Some(first);
                        installed.push(ev.module);
                    } else if ev.moduleTypeId == U256::from(2u8) {
                        executors.push(ev.module);
                    } else if ev.moduleTypeId == U256::from(3u8) {
                        fallbacks.push((ev.module, log.transaction_hash));
                    }
                }
                Some(&SelectorSet::SIGNATURE_HASH) => {
                    let ev = SelectorSet::decode_log_data(log.data()).context(refused)?;
                    if ev.selector == change_root && ev.allowed {
                        granted.push(ev.vId);
                    }
                    selectors.push(ev.selector);
                }
                _ => {}
            }
        }
        // #382: an RPC that answers a pruned range with no logs and no error leaves out the oldest
        if !root_at_creation {
            bail!(
                "the account's first event, its root's install by `initialize` in block {first} where it was created, is not in the RPC's logs: \
                 the account's history was cut, and a validator installed before the cut would be missed. {refused}"
            );
        }
        self.no_executor_or_fallback(executors, fallbacks, selectors).await?;
        installed.sort();
        installed.dedup();
        granted.sort();
        granted.dedup();
        Ok((installed, granted))
    }

    /// The hybrid experiment (#381): refused when an executor or a fallback
    /// handler the account's events show is installed now. An executor is
    /// asked by `isModuleInstalled`. A fallback handler is routed by a
    /// selector, which its `ModuleInstalled` does not carry: it is read from
    /// the `installModule` calls the transaction that installed it made, in
    /// its trace ([`Session::traced_fallbacks`], #385: a transaction that
    /// cannot be traced is refused), and from that transaction's input as a
    /// cross-check ([`fallback_selectors`]). Every selector a `SelectorSet`
    /// names is asked too: enable mode routes a selector with no
    /// `installModule` call, so no trace shows it, and grants that selector
    /// (one of call type delegatecall emits no `ModuleInstalled` either). A
    /// fallback handler whose selector neither gives is refused: whether it
    /// is still installed cannot be told. Only the transactions of a
    /// `ModuleInstalled(3)` are traced, since every `installModule(3, …)`
    /// call emits one: an account without them needs no tracing.
    #[cfg(feature = "hybrid-experimental")]
    async fn no_executor_or_fallback(
        &self,
        mut executors: Vec<Address>,
        mut fallbacks: Vec<(Address, Option<B256>)>,
        mut selectors: Vec<alloy::primitives::FixedBytes<4>>,
    ) -> Result<()> {
        use alloy::consensus::Transaction as _;
        let unhandled = "a module type the hybrid migration does not handle: it acts for the account without the pair's signatures. \
                         Nothing was sent; a root operation that uninstalls it first can";
        let modules = crate::abi::IKernelModules::new(self.account, self.provider.clone());
        executors.sort();
        executors.dedup();
        for executor in executors {
            if modules.isModuleInstalled(U256::from(2u8), executor, Bytes::new()).call().await? {
                bail!("the executor {executor} (module type 2) is installed on the account, {unhandled} (`uninstallModule(2, {executor}, 0x)`)");
            }
        }
        fallbacks.sort();
        fallbacks.dedup();
        for (module, tx) in fallbacks {
            let mut found = Vec::new();
            if let Some(hash) = tx {
                found.extend(self.traced_fallbacks(hash).await?.into_iter().filter(|(m, _)| *m == module).map(|(_, s)| s));
                if let Some(t) = self.provider.get_transaction_by_hash(hash).await? {
                    found.extend(fallback_selectors(t.input(), module));
                }
            }
            if found.is_empty() {
                let tx = tx.map_or_else(|| "a transaction the RPC does not name".to_string(), |h| format!("the transaction {h}"));
                bail!(
                    "the account's events show the fallback handler {module} (module type 3) installed by {tx}, and the selector it routes \
                     cannot be read from it, so whether it is still installed cannot be told: {unhandled}"
                );
            }
            selectors.extend(found);
        }
        selectors.sort();
        selectors.dedup();
        for selector in selectors {
            let target = modules.selectorConfig(selector).call().await?.target;
            if target != Address::ZERO {
                bail!(
                    "the fallback handler {target} (module type 3) is installed on the account for the selector {selector}, {unhandled} \
                     (`uninstallModule(3, {target}, {selector})`)"
                );
            }
        }
        Ok(())
    }

    /// The hybrid experiment (#385): the fallback handlers the transaction
    /// `tx` installs by `installModule(3, module, initData)`, each with the
    /// selector it routes (`initData[0..4]`), read from its call tree:
    /// `debug_traceTransaction` with the call tracer, or `trace_transaction`
    /// where that is not served. Every frame whose input is such a call
    /// counts, at any depth and whatever its target: the account calling
    /// itself from a helper it delegatecalls into, or a delegatecall that runs
    /// Kernel's `installModule` in the account's storage from another
    /// address. A decoy in the transaction's input is no frame. A transaction
    /// that cannot be traced, or whose trace holds no frame, is refused.
    #[cfg(feature = "hybrid-experimental")]
    async fn traced_fallbacks(&self, tx: B256) -> Result<Vec<(Address, alloy::primitives::FixedBytes<4>)>> {
        use crate::abi::IKernelModules::installModuleCall;
        let untraced = |why: &str| {
            format!(
                "the account's history holds a transaction that may install a fallback handler ({tx}), and this RPC {why}: \
                 nothing was sent; run it through an RPC that serves tracing"
            )
        };
        let tracer = serde_json::json!({"tracer": "callTracer"});
        let tree: serde_json::Value = match self.provider.raw_request("debug_traceTransaction".into(), (tx, tracer)).await {
            Ok(tree) => tree,
            Err(_) => self
                .provider
                .raw_request("trace_transaction".into(), (tx,))
                .await
                .context(untraced("does not serve tracing to read it (debug_traceTransaction, trace_transaction)"))?,
        };
        let mut inputs = Vec::new();
        frame_inputs(&tree, &mut inputs);
        if inputs.is_empty() {
            bail!(untraced("answers its trace with no call"));
        }
        Ok(inputs
            .iter()
            .filter_map(|input| installModuleCall::abi_decode_raw(input.strip_prefix(&installModuleCall::SELECTOR[..])?).ok())
            .filter(|call| call.moduleType == U256::from(3u8))
            .filter_map(|call| Some((call.module, alloy::primitives::FixedBytes::from_slice(call.initData.get(..4)?))))
            .collect())
    }

    /// The hybrid experiment (#378): the block the account was created in, the
    /// first that has its code: back from `latest` in doubling distances to a
    /// block without the code, then a binary search between the two. Most
    /// public nodes keep the state of their recent blocks only, so a block far
    /// older than the account is asked for only when the account is as old. A
    /// block whose state the node refuses bounds the search as one without the
    /// code does: the creation may still lie after it. The answer stands only
    /// on a block seen without the code right before it, or on block 0.
    #[cfg(feature = "hybrid-experimental")]
    async fn first_block(&self, latest: u64) -> Result<u64> {
        let has_code = |n: u64| async move {
            let code = self.provider.get_code_at(self.account).block_id(BlockId::number(n)).await;
            let refusal = code.as_ref().is_err_and(|e| e.is_error_resp());
            match code.with_context(|| format!("eth_getCode of the account at block {n}")) {
                Ok(code) => Ok(Ok(!code.is_empty())),
                // the node answered, and refused this block's state
                Err(e) if refusal && !crate::x402::rate_limited(&e) => Ok(Err(e)),
                // a rate limit, a timeout or a lost connection says nothing of the block
                Err(e) => Err(e),
            }
        };
        if !has_code(latest).await?? {
            bail!("the account {} has no code at block {latest}", self.account);
        }
        // `hi` has the code; `lo`, once there is one, does not, or its state was refused
        let (mut lo, mut hi, mut back, mut refused) = (None, latest, 1u64, None);
        loop {
            let n = match lo {
                None if hi == 0 => return Ok(0),
                None => latest.saturating_sub(back),
                Some(lo) if hi.checked_sub(1) == Some(lo) => break,
                Some(lo) => hi.midpoint(lo),
            };
            match has_code(n).await? {
                Ok(true) => (hi, back) = (n, back.saturating_mul(2)),
                Ok(false) => (lo, refused) = (Some(n), None),
                Err(e) => (lo, refused) = (Some(n), Some(e)),
            }
        }
        match refused {
            None => Ok(hi),
            Some(e) => Err(e.context(format!(
                "the account already had its code at block {hi}, the oldest block whose state this RPC serves: it does not keep state as \
                 old as the account. Finding the block the account was created in needs an RPC that keeps older state"
            ))),
        }
    }

    /// The hybrid recovery validator, when the config names a recovery second
    /// key and that validator is installed on the account.
    #[cfg(feature = "hybrid-experimental")]
    pub(crate) async fn hybrid_recovery_in_use(&self) -> Result<Option<Address>> {
        match self.cfg.hybrid_recovery_validator(&self.dep)? {
            Some(module) if self.is_installed(module).await? => Ok(Some(module)),
            _ => Ok(None),
        }
    }

    /// The keys a hybrid module holds for the account against the config's: the
    /// P-256 half and the second key's hash, before anything is signed.
    #[cfg(feature = "hybrid-experimental")]
    async fn check_hybrid_keys(
        &self,
        module: Address,
        ours: &hw_signer::PublicKey,
        second: Option<&crate::hybrid::SecondKeySpec>,
        whose: &str,
    ) -> Result<()> {
        let keys = crate::abi::IHybridValidatorView::new(module, self.provider.clone()).keys(self.account).call().await?;
        if keys.x.is_zero() {
            bail!("no {whose} pair is installed on this account ({module})");
        }
        if keys.x.0 != ours.x || keys.y.0 != ours.y {
            bail!("the {whose} P-256 key about to sign is not the one the account's pair holds ({module})\n  about to sign: {}", key_text(ours, "    "));
        }
        if let Some(spec) = second {
            let ours = alloy::primitives::keccak256(crate::hybrid::SecondKey::open(spec)?.public_key()?);
            if keys.second != ours {
                bail!("the config's {whose} second key is not the one the account's pair holds: its hash is {ours}, the pair holds {}", keys.second);
            }
        }
        Ok(())
    }

    /// Whether the account's root is the validator module `module`.
    #[cfg(feature = "hybrid-experimental")]
    async fn root_is(&self, module: Address) -> Result<bool> {
        let root = IKernel::new(self.account, self.provider.clone()).rootValidator().call().await?;
        Ok(root[0] == 0x01 && Address::from_slice(&root[1..21]) == module)
    }

    /// Before a root operation: the key about to sign must be the one the
    /// account's root validator holds, read from the chain. A config that
    /// still names a retired owner, or the wrong device in the port, is
    /// refused here instead of by the EntryPoint after the fact. A root
    /// validator that is not one of ours (a WebAuthn or ECDSA validator)
    /// has no key we know how to read, so the check steps aside.
    async fn check_root_key(&self, signer: &dyn hw_signer::HardwareSigner) -> Result<()> {
        let kernel = IKernel::new(self.account, self.provider.clone());
        let root = kernel.rootValidator().call().await?;
        if root[0] != 0x01 {
            eprintln!("root validator type 0x{:02x} is not a validator module; skipping the root-key check", root[0]);
            return Ok(());
        }
        let validator = Address::from_slice(&root[1..21]);
        #[cfg(feature = "hybrid-experimental")]
        {
            // the hybrid experiment's root after `owner recover`: the recovery pair
            if self.cfg.hybrid_recovery_validator(&self.dep).ok().flatten() == Some(validator) {
                return self.check_hybrid_keys(validator, &signer.public_key()?, self.cfg.recovery_second_key.as_ref(), "recovery").await;
            }
            // the hybrid experiment's root: the P-256 half is compared here, the second key's hash where it signs
            if self.cfg.hybrid_validator(&self.dep).ok().flatten() == Some(validator) {
                let keys = crate::abi::IHybridValidatorView::new(validator, self.provider.clone()).keys(self.account).call().await?;
                let ours = signer.public_key()?;
                if keys.x.0 != ours.x || keys.y.0 != ours.y {
                    bail!("the P-256 key about to sign is not the one the account's hybrid root holds ({validator})\n  about to sign: {}", key_text(&ours, "    "));
                }
                if let Some(spec) = &self.cfg.owner_second_key {
                    let ours = alloy::primitives::keccak256(crate::hybrid::SecondKey::open(spec)?.public_key()?);
                    if keys.second != ours {
                        bail!("the config's owner second key is not the one the account's hybrid root holds: its hash is {ours}, the root holds {}", keys.second);
                    }
                }
                return Ok(());
            }
        }
        if !self.known_validators().contains(&validator) {
            eprintln!("root validator {validator} is not one of this repository's P-256 validators; skipping the root-key check");
            return Ok(());
        }
        let on_chain = IP256ValidatorView::new(validator, self.provider.clone()).publicKeys(self.account).call().await?;
        let ours = signer.public_key()?;
        if on_chain.x.0 != ours.x || on_chain.y.0 != ours.y {
            let on_chain = hw_signer::PublicKey { x: on_chain.x.0, y: on_chain.y.0 };
            bail!(
                "the key about to sign is not the account's root key; after a handover, point the config's owner \
                 at the new device — `owner status` shows the root validator\n  about to sign: {}\n  root key in validator {validator}: {}",
                key_text(&ours, "    "),
                key_text(&on_chain, "    ")
            );
        }
        Ok(())
    }

    /// What the phone will show for this request: the same `owner-core`
    /// review with the facts that crate embeds (docs/MOBILE_OWNER_DESIGN.md
    /// §6, §6.7), printed on the laptop before the QR. The owner compares
    /// screens, and a refusal is known before the phone is asked. The pins
    /// are the ones `key create --phone` sends for this deployment; the
    /// phone's own enrollment may hold older ones. A rotation is compared
    /// here with the mandate as the chain holds it (`beside.ended`), on the
    /// phone with the phone's own record.
    fn preview_review(&self, request: &[u8], beside: &BesideRequest) {
        use owner_core::review::{open_request_with_records, EnrolledAccount, Verdict};
        let d = &self.dep;
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|t| t.as_secs()).unwrap_or(0);
        let mut enrolled = EnrolledAccount::new(d.chain_id, d.entry_point, self.account);
        enrolled.pins = crate::phone::laptop_pins(d);
        let review = open_request_with_records(request, &owner_core::request::commitment(request), now, &[enrolled], &beside.ended);
        eprintln!("\nwhat the phone will show (owner-core {}; pins as this config would send them now):\n{}", owner_core::version(), review.text());
        if !beside.ended.is_empty() {
            eprintln!(
                "the mandate it replaces is read here from the transaction that installed it; the phone compares with its own record of \
                 what it signed, and says so where it has none"
            );
        }
        for why in &beside.unread {
            eprintln!(
                "the mandate it replaces could not be read here, so it is not compared above; the phone compares with its own record. \
                 The reason, as `permission show --installed` gives it: {why}"
            );
        }
        if !owner_core::facts::chains().contains(&d.chain_id) {
            eprintln!(
                "owner-core has no facts for chain {}: the phone names nothing there and refuses what it cannot classify",
                d.chain_id
            );
        }
        match &review.verdict {
            Verdict::Sign => {}
            Verdict::SignWithWarnings(w) => eprintln!("the phone will warn: {}", w.join("; ")),
            Verdict::Refuse(why) => eprintln!("the phone will REFUSE this operation (default settings): {why}"),
        }
    }

    /// Before the recovery key signs on its own path (`owner recover`): it
    /// must be the key installed in `validator`, read from the chain, so a
    /// wrong recovery file is refused before its passphrase is typed.
    /// `validator` is the one the command chose, and is not chosen again
    /// here (#816).
    pub(crate) async fn check_recovery_key(&self, validator: Address, ours: &hw_signer::PublicKey) -> Result<()> {
        // the hybrid experiment: the recovery pair
        #[cfg(feature = "hybrid-experimental")]
        if self.cfg.hybrid_recovery_validator(&self.dep)? == Some(validator) {
            return self.check_hybrid_keys(validator, ours, self.cfg.recovery_second_key.as_ref(), "recovery").await;
        }
        let on_chain = IP256ValidatorView::new(validator, self.provider.clone()).publicKeys(self.account).call().await?;
        if on_chain.x.is_zero() {
            // no advice that needs the owner key: this is the recovery key's own path (#812)
            bail!("the recovery validator {validator} gives no key for this account");
        }
        if on_chain.x.0 != ours.x || on_chain.y.0 != ours.y {
            let on_chain = hw_signer::PublicKey { x: on_chain.x.0, y: on_chain.y.0 };
            bail!(
                "the recovery key about to sign is not the one installed on the account; check the config's `recovery` entry\n  \
                 about to sign: {}\n  installed in {validator}: {}",
                key_text(ours, "    "),
                key_text(&on_chain, "    ")
            );
        }
        Ok(())
    }

    /// Root validator and recovery state, for `owner status`.
    pub async fn owner_status(&self) -> Result<()> {
        // gathered, and printed once the block it was read at is known to have stayed (#834)
        let mut out = String::new();
        macro_rules! say {
            ($($line:tt)*) => {{
                out.push_str(&format!($($line)*));
                out.push('\n');
            }};
        }
        let kernel = IKernel::new(self.account, self.provider.clone());
        let root = kernel.rootValidator().call().await?;
        // checksummed, as the deployments file writes it, so the two compare as text
        let validator = Address::from_slice(&root[1..21]);
        say!("account:        {}", self.account);
        say!("root validator: {validator} (type 0x{:02x})", root[0]);
        // which key that is: what the owner compares with a phone's screen before a key is
        // deleted there (docs/MOBILE_OWNER_DESIGN.md §5.4)
        match root[0] {
            0x01 if self.known_validators().contains(&validator) => {
                let k = IP256ValidatorView::new(validator, self.provider.clone()).publicKeys(self.account).call().await?;
                let key = hw_signer::PublicKey { x: k.x.0, y: k.y.0 };
                say!("root key:       {}", key_text(&key, "                "));
            }
            // the hybrid experiment's root: a pair, the P-256 key and the second key's hash
            #[cfg(feature = "hybrid-experimental")]
            0x01 if [self.cfg.hybrid_validator(&self.dep)?, self.cfg.hybrid_recovery_validator(&self.dep)?].contains(&Some(validator)) => {
                let keys = crate::abi::IHybridValidatorView::new(validator, self.provider.clone()).keys(self.account).call().await?;
                let key = hw_signer::PublicKey { x: keys.x.0, y: keys.y.0 };
                say!("root key:       a pair (the hybrid experiment): {}", key_text(&key, "                "));
                say!("root second:    the key whose hash is {}", keys.second);
            }
            _ => say!("root key:       not readable here (the root validator is not one of this repository's P-256 validators)"),
        }
        // the recovery validators with a key on this account; with none, the one that would take it
        let mut recovery = self.recovery_installed().await?;
        if recovery.is_empty() {
            recovery.extend(self.dep.p256_recovery_validator);
        }
        if recovery.is_empty() {
            say!("recovery:       (no p256RecoveryValidator in deployments)");
        }
        // an earlier one that still holds a key of the account: a recovery runs from it while no current one does (#812)
        let earlier = self.earlier_recovery_validators();
        for &v in &earlier {
            if self.is_installed(v).await? {
                recovery.push(v);
            }
        }
        for v in recovery {
            let vid = kernel::validator_id(v);
            let installed = self.is_installed(v).await?;
            let may_take_root = kernel
                .isAllowedSelector(vid, IKernel::changeRootValidatorCall::SELECTOR.into())
                .call()
                .await?;
            let is_root = root == vid;
            say!(
                "recovery:       {v} (installed = {installed}, may take root = {may_take_root}, is root now = {is_root})"
            );
            if earlier.contains(&v) {
                say!(
                    "                an earlier recovery validator: `owner add-recovery` puts the key on the current one, and \
                     `owner remove-recovery --earlier {v}` takes it off this one"
                );
            }
            // installed, and Kernel would refuse what it signs (#818)
            if installed {
                if let Some(why) = self.recovery_cannot_sign(v).await? {
                    say!("                CAN SIGN NO RECOVERY: {why}");
                }
            }
            // what the three mean (#405)
            say!(
                "                installed: the module is on the account. may take root: the account allows it the one call that\n                makes it the root, which is how the recovery key replaces a lost owner key. is root now: it has made that call"
            );
            // which key that is, to compare with `key show --keyfile <the recovery file>` (issue #115)
            let k = IP256ValidatorView::new(v, self.provider.clone()).publicKeys(self.account).call().await?;
            if !k.x.is_zero() || !k.y.is_zero() {
                let key = hw_signer::PublicKey { x: k.x.0, y: k.y.0 };
                say!("recovery key:   {}", key_text(&key, "                "));
                for line in self.recovery_lines(v).await? {
                    say!("{line}");
                }
            }
        }
        // the hybrid experiment's recovery pair, when the config names a recovery second key
        #[cfg(feature = "hybrid-experimental")]
        if let Some(v) = self.cfg.hybrid_recovery_validator(&self.dep)? {
            let vid = kernel::validator_id(v);
            let installed = self.is_installed(v).await?;
            let may_take_root = kernel
                .isAllowedSelector(vid, IKernel::changeRootValidatorCall::SELECTOR.into())
                .call()
                .await?;
            let is_root = root == vid;
            say!(
                "recovery pair:  {v} (installed = {installed}, may take root = {may_take_root}, is root now = {is_root})"
            );
            let keys = crate::abi::IHybridValidatorView::new(v, self.provider.clone()).keys(self.account).call().await?;
            if !keys.x.is_zero() || !keys.y.is_zero() {
                let key = hw_signer::PublicKey { x: keys.x.0, y: keys.y.0 };
                say!("recovery key:   {}", key_text(&key, "                "));
                say!("recovery second: the key whose hash is {}", keys.second);
            }
        }
        crate::decision::all_stand().await?;
        print!("{out}");
        Ok(())
    }

    /// Root operation signed by the owner key: remove the agent permission.
    /// Its signer key and policy entries are uninstalled; its nonce space
    /// stays burned. `unread`: [`Unread`].
    pub async fn revoke_permission(&self, perm: PermissionId, old: Option<&AgentConfig>, sponsored: bool, unread: Unread) -> Result<Included> {
        self.send_raw(self.revoke_calldata(perm, old, unread).await?, true, sponsored).await
    }

    /// The call a revocation of `perm` makes on the account: the uninstall,
    /// alone or in a batch with the allowances its venues were given, taken
    /// back. What `permission revoke --dry-run` prints.
    pub async fn revoke_calldata(&self, perm: PermissionId, old: Option<&AgentConfig>, unread: Unread) -> Result<Bytes> {
        // with a permission go the allowances its venues were given; those the
        // config's own permission needs stay, when it is another one
        let keep = if perm == self.cfg.permission_id()? { Vec::new() } else { self.allowance_targets()? };
        // a revocation is not held up by a venue whose terms no config holds: it is the
        // owner's move when the agent's machine is lost, made from wherever the owner is.
        // Its paymasters are another matter (AK8-07): `Unread`
        let clear = self.stale_allowances(perm, old, &keep, false, unread).await?;
        if clear.is_empty() {
            return Ok(kernel::uninstall_permission_calldata(perm));
        }
        let mut calls = vec![(self.account, U256::ZERO, kernel::uninstall_permission_calldata(perm))];
        calls.extend(clear);
        Ok(kernel::execute_batch_calldata(calls))
    }

    /// The period an agent operation built now is to name. An operation is
    /// good in the period it names and in no other, so one built in a
    /// period's last seconds and included just after them fails, at the cost
    /// of its gas. Within `PERIOD_EDGE_SECS` of the end this waits for the
    /// next period and names that one.
    async fn period_to_name(&self) -> Result<u64> {
        const PERIOD_EDGE_SECS: u64 = 20;
        let period = u64::from(self.cfg.policy.period);
        let now = self.chain_time().await?;
        let index = |t: u64| t.checked_div(period).context("a mandate without a budget period names no period");
        let left = period.saturating_sub(now.checked_rem(period).context("a mandate without a budget period names no period")?);
        if left > PERIOD_EDGE_SECS || period <= PERIOD_EDGE_SECS.saturating_mul(2) {
            return index(now);
        }
        eprintln!("period:         this budget period ends in {left} s; waiting for the next one");
        let waited = std::time::Instant::now();
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            // The chain's clock as it moves, and not the decision's block, which stands still (#834).
            // The period named is a word on the block the operation lands in, as a fee is: the
            // policy holds the operation to it
            let t = self
                .decision
                .live()
                .get_block_by_number(alloy::eips::BlockNumberOrTag::Latest)
                .await?
                .context("no latest block")?
                .header
                .timestamp;
            // a chain that stands still (a local one) is not waited for past the edge
            if index(t)? > index(now)? || waited.elapsed().as_secs() > left.saturating_add(30) {
                return index(t);
            }
        }
    }

    /// The first second of the next budget period, when the mandate has one:
    /// what the agent registers (an order, an x402 authorization) must end
    /// with the period it is charged in.
    pub async fn period_next(&self) -> Result<Option<u64>> {
        let period = u64::from(self.cfg.policy.period);
        let Some(index) = self.chain_time().await?.checked_div(period) else {
            return Ok(None);
        };
        Ok(Some(index.checked_add(1).and_then(|next| next.checked_mul(period)).context("the next budget period starts beyond any timestamp")?))
    }

    /// The latest block's timestamp: the clock the contracts judge by.
    pub async fn chain_time(&self) -> Result<u64> {
        Ok(self
            .provider
            .get_block_by_number(alloy::eips::BlockNumberOrTag::Latest)
            .await?
            .context("no latest block")?
            .header
            .timestamp)
    }

    /// Root operation signed by the owner key: name the guardian of the
    /// permission's current mandate, or none with zero (#251, decision 2).
    /// The guardian may pause a module of that mandate and lift the pause.
    pub async fn set_guardian(&self, perm: PermissionId, guardian: Address, sponsored: bool) -> Result<Included> {
        let policy = self.policy_of(perm).await?;
        let id32 = B256::right_padding_from(perm.as_slice());
        let guard = crate::abi::IAgentPolicyGuardian::new(policy, self.provider.clone());
        let call = guard.setGuardian(id32, guardian);
        let data = call.calldata().clone();
        self.try_from_account(policy, call.from(self.account).call().await.map(|_| ()))?;
        self.send_raw(kernel::execute_calldata(policy, U256::ZERO, &data), true, sponsored).await
    }

    /// Root operation signed by the owner key: pause one module of the
    /// permission's current mandate, a shape judge or a venue decoder, or
    /// lift the pause. The guardian sends the same call from its own address.
    pub async fn pause_module(&self, perm: PermissionId, module: Address, paused: bool, sponsored: bool) -> Result<Included> {
        let policy = self.policy_of(perm).await?;
        let id32 = B256::right_padding_from(perm.as_slice());
        let guard = crate::abi::IAgentPolicyGuardian::new(policy, self.provider.clone());
        let call = guard.pause(self.account, id32, module, paused);
        let data = call.calldata().clone();
        self.try_from_account(policy, call.from(self.account).call().await.map(|_| ()))?;
        self.send_raw(kernel::execute_calldata(policy, U256::ZERO, &data), true, sponsored).await
    }

    /// The guardian and the pauses a rotation carries from the old
    /// permission to the new one (#251). Which they are is the owner's word,
    /// [`Brakes`], and not the node's (#838): the new mandate would take as its
    /// guardian any address the node named, and would lose a guardian or a
    /// pause the node answered "none" for, and nothing on the chain holds
    /// either, the install knowing no guardian and no pause. So both words
    /// are asked for at every rotation, and what the node shows is held
    /// against them:
    ///
    /// - `--guardian <address>` is carried where the node shows that address
    ///   for the old permission, and refused with both otherwise;
    ///   `--guardian none` rotates without one, whatever the node shows.
    /// - `--paused` names the modules of the new mandate whose pause is
    ///   carried, and the node must show exactly those paused: a pause is a
    ///   restriction somebody set, the guardian perhaps, and a rotation
    ///   neither drops one nor adds one. To rotate without it, it is lifted
    ///   first.
    ///
    /// A guardian or a pause the owner has not heard of and the node does not
    /// show is the case neither word reaches. There the policy carries both
    /// itself, as it carries the counts, where it holds the code for it
    /// (#846, `policy_carries_brakes`).
    ///
    /// Returns the guardian and the pauses to carry, and the guardian the
    /// node shows, which `--guardian none` leaves behind.
    async fn brakes_of(&self, old: PermissionId, old_policy: Address, brakes: &Brakes) -> Result<(Option<Address>, Vec<Address>, Option<Address>)> {
        let new = self.cfg.permission_id()?;
        let before = crate::abi::IAgentPolicyGuardian::new(old_policy, self.provider.clone());
        let old32 = B256::right_padding_from(old.as_slice());
        // a policy from before #251 answers neither view: it has no guardian and no pause
        let shown = answer(before.guardian(self.account, old32).call().await)?.filter(|g| !g.is_zero());
        let mut modules: Vec<Address> = self.cfg.policy.venues.iter().map(|v| v.decoder).collect();
        modules.extend(self.dep.safe_shapes.filter(|_| self.cfg.allows_safe()));
        modules.sort();
        let mut shown_paused = Vec::new();
        for module in &modules {
            if answer(before.paused(self.account, old32, *module).call().await)? == Some(true) {
                shown_paused.push(*module);
            }
        }
        let list = |l: &[Address]| if l.is_empty() { "none".to_string() } else { l.iter().map(|a| a.to_string()).collect::<Vec<_>>().join(",") };
        let named = |g: Option<Address>| g.map_or("none".to_string(), |g| g.to_string());
        let (Some(guardian), Some(paused)) = (&brakes.guardian, &brakes.paused) else {
            bail!(
                "a rotation names what the new permission keeps of the old one's guardian and pauses: `--guardian <address>` or \
                 `--guardian none`, and `--paused <module>[,<module>]` or `--paused none`. They are the owner's word and not the \
                 node's (#838): a node that answers \"none\" for a guardian or a pause that is there would have the rotation drop \
                 it, and one that names an address would give the new mandate a guardian nobody chose. This node says of {old}: \
                 guardian {}, paused {}. Pass what you know to be so; nothing is sent",
                named(shown),
                list(&shown_paused)
            );
        };
        match guardian {
            Some(g) if shown != Some(*g) => bail!(
                "--guardian {g}, and this node says the guardian of {old} is {}: the two must agree for it to be carried over. \
                 Nothing is sent. Where the node is wrong, ask another; where the guardian is another now, name that one, or \
                 `--guardian none` to rotate without one",
                named(shown)
            ),
            None => {
                if let Some(g) = shown {
                    eprintln!("guardian:       {g} of {old} is not carried over (--guardian none): {new} starts with none");
                }
            }
            Some(_) => {}
        }
        let mut wanted = paused.clone();
        wanted.sort();
        wanted.dedup();
        if let Some(module) = wanted.iter().find(|m| !modules.contains(m)) {
            bail!(
                "--paused {module}: it is no module of the new mandate (its shape judge and its venues' decoders: {}), and a \
                 pause is carried only for a module the new mandate pins too. Nothing is sent",
                list(&modules)
            );
        }
        if wanted != shown_paused {
            bail!(
                "--paused {}, and this node says that {old} has paused: {}. The two must agree: a pause is a restriction \
                 somebody set, and a rotation neither drops one nor adds one. Nothing is sent. Where the node is wrong, ask \
                 another; to rotate without a pause, lift it first (`permission pause --id {old} --module <module> --lift`)",
                list(&wanted),
                list(&shown_paused)
            );
        }
        Ok((*guardian, wanted, shown))
    }

    /// Whether the policy carries a guardian and the pauses itself (#846)
    /// from an installation on `old_policy` to one on this session's policy:
    /// both are instances this build knows to hold that code, the new one to
    /// ask and the old one to answer (one instance reads its own record).
    /// The build's record of the deployments says so and never the node: a
    /// wrong "yes" would leave out the calls that set them, on a policy that
    /// starts a mandate with neither. A wrong "no" sends those calls where
    /// the install has carried both already, which lifts nothing.
    fn policy_carries_brakes(&self, old_policy: Address) -> bool {
        let known = owner_core::facts::for_chain(self.dep.chain_id).brake_policy_modules;
        known.contains(&old_policy) && known.contains(&self.dep.agent_policy)
    }

    /// The policy a permission of this account is installed with.
    pub(crate) async fn policy_of(&self, perm: PermissionId) -> Result<Address> {
        match self.policy_if_installed(perm).await? {
            Some(policy) => Ok(policy),
            None => bail!("permission {perm} is not installed on {}", self.account),
        }
    }

    /// What is said where the node answers that a permission is installed
    /// (`validationConfig`) and names no policy for it (`permissionConfig`):
    /// of a permission this tool installed the two cannot both be true, and a
    /// removal follows neither (#841), as a recovery refuses when its reads
    /// disagree (#826).
    fn installed_without_a_policy(&self, perm: PermissionId) -> String {
        format!(
            "the node says that permission {perm} is installed on {} and names no policy for it. A permission this tool \
             installs has one, so either the node is wrong, and another one answers, or something else installed the \
             permission",
            self.account
        )
    }

    /// The policy a permission of this account is installed with, if it is.
    pub(crate) async fn policy_if_installed(&self, perm: PermissionId) -> Result<Option<Address>> {
        let pc = IKernel::new(self.account, self.provider.clone()).permissionConfig(perm).call().await?;
        Ok(pc.policyData.first().filter(|d| d.len() >= 22).map(|d| Address::from_slice(&d[2..22])))
    }

    /// The call tried from the account before the owner signs: what the
    /// policy refuses is said here, not after an operation that fails.
    fn try_from_account(&self, policy: Address, tried: Result<(), alloy::contract::Error>) -> Result<()> {
        use crate::abi::IAgentPolicyGuardian::IAgentPolicyGuardianErrors as E;
        let Err(e) = tried else { return Ok(()) };
        match e.as_decoded_interface_error::<E>() {
            Some(E::NotTheGuardian(_)) => bail!("the policy refuses it: only the mandate's guardian or the account may pause"),
            Some(E::NotAModule(_)) => bail!("the policy refuses it: the module is none of the mandate's shape judges or venue decoders"),
            Some(E::NotInitialized(_)) => bail!("the policy refuses it: the permission has no mandate installed"),
            None => Err(e).with_context(|| {
                format!("the policy {policy} refuses the call as sent from the account: a policy from before the guardian (#251) has none")
            }),
        }
    }

    /// The ended installation a rotation's new permission continues (#287):
    /// the old permission's, under its policy `policy`. The install that
    /// names it is what makes the policy carry its counts, and the policy
    /// cannot know that a plain install should have named one. So which of
    /// the two is sent is not left to the node (#837): a predecessor that
    /// cannot be read, in its installation or in either policy's answer for
    /// an ended one, refuses the rotation, and `--no-carry` (`None` here) is
    /// the one way to a start from zero. A policy from before #287 is
    /// rotated off that way. A failure to ask is an error, as it was.
    ///
    /// The budget period decides nothing here. Under another period the
    /// policy carries no count, since a count is of a window, and still
    /// carries a total, which is of the mandate's life (#487); it tells the
    /// two apart by its own record of both periods. What the node answers
    /// for the old period is the reason the rotation prints beside the
    /// predecessor, and nothing else.
    async fn predecessor(&self, old: PermissionId, policy: Address, wanted: bool) -> Result<Option<(kernel::Carry, Option<String>)>> {
        use crate::abi::IAgentPolicyCarry::IAgentPolicyCarryErrors as E;
        if !wanted {
            return Ok(None);
        }
        let new = self.cfg.permission_id()?;
        let refused = |why: String| {
            anyhow::anyhow!(
                "what {old} spent cannot be carried over to {new}: {why}. Nothing is sent: the rotation would start the new \
                 mandate's budgets and totals from zero, a refill within the period, and that is the owner's word alone (#837). \
                 `--no-carry` is that word, and the way off a policy from before #287; where the node is wrong, ask another"
            )
        };
        // A policy that answers for ended installations says of one still in
        // force that it has not ended; one from before #287 has no such view
        let ended = |e: &alloy::contract::Error| matches!(e.as_decoded_interface_error::<E>(), Some(E::NotEnded(_)));
        let before = crate::abi::IAgentPolicyCarry::new(policy, self.provider.clone());
        let old32 = B256::right_padding_from(old.as_slice());
        let Some(config) = answer(before.configs(self.account, old32).call().await)? else {
            return Err(refused(format!("the policy {policy} of {old} does not answer `configs`")));
        };
        // Only `NotEnded` says the policy answers; another revert, or no data,
        // is a policy from before #287; a failure to ask is an error (`answer`)
        let asked = before.spentBefore(self.account, old32, config.epoch).call().await;
        if !matches!(&asked, Err(e) if ended(e)) {
            answer(asked)?;
            return Err(refused(format!("the policy {policy} of {old} answers for no ended installation, as one from before #287 does")));
        }
        let after = crate::abi::IAgentPolicyCarry::new(self.dep.agent_policy, self.provider.clone());
        let asked = after.spentBefore(Address::ZERO, B256::ZERO, 0).call().await;
        if !matches!(&asked, Err(e) if ended(e)) {
            answer(asked)?;
            return Err(refused(format!(
                "the AgentPolicy at {} (deployments.agentPolicy) takes no install that carries them, as one from before #287 does",
                self.dep.agent_policy
            )));
        }
        // A count is of a window: under another period the policy carries
        // none, and a total alone (#487). The policy's to say: this names the
        // predecessor either way, and the node's answer is the line's reason
        let trading = crate::abi::IAgentPolicyTrading::new(policy, self.provider.clone());
        let mut counts = None;
        if let Some(p) = answer(trading.period(self.account, old32).call().await)? {
            if p.seconds_ != self.trading.period {
                counts = Some(format!(
                    "the budgets renew otherwise than before ({} s, now {} s), and the policy carries a count only within its window",
                    p.seconds_, self.trading.period
                ));
            }
        }
        let code = self.provider.get_code_at(policy).await?;
        Ok(Some((kernel::Carry { policy, code_hash: alloy::primitives::keccak256(&code), id: old32, epoch: config.epoch }, counts)))
    }

    /// Root operation signed by the owner key: replace permission `old` with
    /// the one the config describes (new agent key and/or mandate) in a
    /// single batch — uninstall, install, grant `execute` — with the old
    /// permission's guardian and pauses carried over.
    pub async fn rotate_permission(
        &self,
        old: PermissionId,
        old_cfg: Option<&AgentConfig>,
        carry: bool,
        brakes: &Brakes,
        sponsored: bool,
        unread: Unread,
    ) -> Result<Included> {
        let call_data = self.rotate_calldata(old, old_cfg, carry, brakes, unread).await?;
        self.send_raw_from(call_data, SignAs::Owner, sponsored, None, unread.from_block).await
    }

    /// The batch a rotation executes, for inspection (`--dry-run`).
    /// Root operation signed by the owner key: install the permission the
    /// config describes *next to* the existing ones (a schedule: each with
    /// its own window, budget and allow-list).
    pub async fn add_permission(&self, sponsored: bool) -> Result<Included> {
        let call = self.add_calldata().await?;
        self.send_raw(call, true, sponsored).await
    }

    /// Refuse a mandate whose allow-list names something the agent must never
    /// be able to call, before any signature (`forbidden_target`).
    async fn check_mandate_targets(&self) -> Result<()> {
        self.cfg.check_payees_stated()?;
        let params = self.cfg.policy_params(&self.token_domains)?;
        for (target, selector) in params.targets.iter().zip(&params.selectors) {
            if let Some(why) = forbidden_target(&self.dep, self.account, *target, selector.0) {
                bail!("allow-list entry {target} {selector} is never a valid target for the agent: {why}");
            }
            if let Some(why) = venue_target(&self.venues, *target) {
                bail!("allow-list entry {target} {selector} is {why}");
            }
        }
        self.allowance_targets()?;
        self.venues_can_pay().await
    }

    /// Refuses a mandate for jobs or channels that could never pay one. For
    /// the other venues a missing limit is refused with their allowances
    /// (`allowance_targets`), and these come with none (#785).
    async fn venues_can_pay(&self) -> Result<()> {
        for v in self.cfg.policy.venues.iter().filter(|v| v.kind.pays_within_an_operation()) {
            match v.kind {
                VenueKind::Jobs => self.job_token(v).await?,
                _ => self.token_paid_in(v).await?,
            };
            let register = crate::abi::IAgentPolicyTrading::orderRegisterCall::SELECTOR;
            if !self.allows(self.dep.agent_policy, register) {
                bail!(
                    "the venue of decoder {} is paid through `orderRegister`, and `policy.allow` has no entry {{\"target\": \"{}\", \"selector\": \"0x{}\"}}: \
                     under this mandate the agent could pay nothing there",
                    v.decoder,
                    self.dep.agent_policy,
                    hex::encode(register)
                );
            }
        }
        Ok(())
    }

    /// The owner's allowance of each sold token to each venue's spender, and
    /// of each billed token to its paymaster (#561), as calls of the account:
    /// given with the mandate, taken back with it (`stale_allowances`). The
    /// policy bounds what the agent can register and what it charges for the
    /// gas; this bounds what the spender or the paymaster can ever take,
    /// whatever the policy does, and that taking does not pass through the
    /// policy. So it is one budget and no more, also when the mandate has a
    /// period: the owner gives the next one (`permission allowance`) when
    /// this one is used.
    ///
    /// A sponsor is charged to nothing, so it is to hold no allowance: one it
    /// has of a token the mandate limits is set to zero.
    async fn mandate_allowances(&self) -> Result<Vec<(Address, U256, Bytes)>> {
        let mut calls: Vec<_> = self.allowance_targets()?.into_iter().map(|(token, spender, budget)| approve_call(token, spender, budget)).collect();
        for (sponsor, ..) in self.cfg.paymasters()?.iter().filter(|p| p.1.is_zero()) {
            for token in self.cfg.policy.tokens.iter().map(|t| t.token) {
                let left = self.allowance_left(token, *sponsor).await?;
                if !left.is_zero() {
                    eprintln!("allowances:     the sponsor {sponsor} holds an allowance of {left} of {token}, which no limit counts: set to zero in this operation");
                    calls.push(approve_call(token, *sponsor, U256::ZERO));
                }
            }
        }
        Ok(calls)
    }

    /// What `spender` may still take of the account's `token`; zero where the
    /// contract has no allowances.
    async fn allowance_left(&self, token: Address, spender: Address) -> Result<U256> {
        let on = crate::abi::IERC20Allowance::new(token, self.provider.clone());
        Ok(answer(on.allowance(self.account, spender).call().await)?.unwrap_or_default())
    }

    /// The allowances a permission being removed leaves behind: for each
    /// venue the chain pins for it, each sold token's allowance to that
    /// venue's spender, set to zero, unless `keep` still needs it. An
    /// allowance is what a fault at the venue could take without passing
    /// through any mandate, so it does not outlive the mandate it came with.
    ///
    /// The chain keeps only the hash of a venue's terms. The sold tokens are
    /// read from the config whose terms have that hash: this one, or the one
    /// the permission was installed from (`old`). When neither has them, a
    /// rotation (`strict`) is refused rather than done with the allowance
    /// left standing. A revocation is not: it removes the permission and
    /// zeroes what the chain shows for every token the installed mandate
    /// limits, and a venue can sell no other. Where that mandate could not be
    /// read, for the tokens the configs at hand name, and it says which
    /// venue's allowances it could not determine.
    ///
    /// A read that fails ends the removal: what was not read is not known to
    /// be nothing (#780).
    ///
    /// No allowance is left standing on one answer of the node (#841):
    ///
    /// - A permission that is installed and has no policy by the node's next
    ///   answer is a contradiction, and the removal is refused; on the
    ///   owner's word ([`Unread`]) it goes on with what the configs at hand
    ///   name.
    /// - A venue that a config at hand names for the mandate being removed
    ///   (`old`; this config too, where it is the one removed) has its
    ///   allowances taken back whatever the policy's pin says: setting to
    ///   zero an allowance that is zero already changes nothing.
    /// - The spender is the decoder's word, and the policy recorded it as one
    ///   of the account's venue places when the mandate was installed
    ///   (`venuePlace`): a spender it does not hold is refused.
    /// - An allowance the mandate came with, its venue's under terms at hand
    ///   or the one to a paymaster that bills a token, is taken back without
    ///   asking whether it is there. The node is asked only where the mandate
    ///   came with none and a leftover is looked for: a venue whose terms no
    ///   config holds, one paid within an operation, a sponsor.
    ///
    /// With them, what the removed mandate's paymasters hold of the tokens it
    /// limits (#561).
    ///
    /// Which venues and which paymasters: those of the transaction that
    /// installed the mandate ([`Session::removed_mandate`]), so a venue
    /// under a decoder no file names is found like any other (#579). Where
    /// that transaction cannot be read the removal is refused, a revocation
    /// too, unless the owner says to go on ([`Unread`]); then the decoders
    /// looked under are those of both configs and the deployments file's
    /// (AK8-02), the paymasters those of both configs, and a venue under
    /// another decoder is not found.
    async fn stale_allowances(
        &self,
        perm: PermissionId,
        old: Option<&AgentConfig>,
        keep: &[(Address, Address, U256)],
        strict: bool,
        unread: Unread,
    ) -> Result<Vec<(Address, U256, Bytes)>> {
        // the policy the permission being removed was installed with
        let kernel = IKernel::new(self.account, self.provider.clone());
        let pc = kernel.permissionConfig(perm).call().await?;
        let policy_at = pc.policyData.first().filter(|d| d.len() >= 22).map(|d| Address::from_slice(&d[2..22]));
        if policy_at.is_none() {
            // one that is not installed has left nothing, and the uninstall says so
            if kernel.validationConfig(kernel::permission_vid(perm)).call().await?.hook == Address::ZERO {
                return Ok(Vec::new());
            }
            let said = self.installed_without_a_policy(perm);
            if !unread.leave {
                bail!(
                    "{said}. Nothing is sent: which allowances the permission leaves behind is asked of its policy. \
                     `--leave-unread-allowances` goes on without it: the permission is removed, and the allowances taken back \
                     are those to the venues and the paymasters the configs at hand name"
                );
            }
            eprintln!("allowances:     {said}. Going on, on --leave-unread-allowances, with the venues and the paymasters the configs at hand name");
        }
        // the policy under its three faces; none where the node names none (the owner's word, above)
        let policy = policy_at.map(|at| crate::abi::IAgentPolicyTrading::new(at, self.provider.clone()));
        let id32 = B256::right_padding_from(perm.as_slice());
        let mut known: Vec<&crate::agent::VenueEntry> = self.cfg.policy.venues.iter().collect();
        known.extend(old.iter().flat_map(|c| c.policy.venues.iter()));
        // The venues a config at hand names for the mandate being removed: `old`'s, and this
        // config's where it is that mandate's (a revocation of its own permission; in a rotation
        // this config is the new mandate's, whose allowances `keep` holds)
        let own = !strict && self.cfg.permission_id()? == perm;
        let removed: Vec<&crate::agent::VenueEntry> =
            old.iter().flat_map(|c| c.policy.venues.iter()).chain(self.cfg.policy.venues.iter().filter(|_| own)).collect();
        // The policy answers for a decoder and for a paymaster it is asked about and lists
        // neither: the mandate's own are in the transaction that installed it. A policy from
        // before venues lacks the first view and one from before #514 the second; a mandate on
        // a policy with neither left nothing there to read
        let (names_paymasters, installed) = match &policy {
            Some(policy) => {
                let gas = crate::abi::IAgentPolicyGas::new(*policy.address(), self.provider.clone());
                let names_paymasters = answer(gas.paymaster(self.account, id32, Address::ZERO).call().await)?.is_some();
                let pins_venues = answer(policy.venue(self.account, id32, Address::ZERO).call().await)?.is_some();
                (names_paymasters, if pins_venues || names_paymasters { self.removed_mandate(perm, old, unread).await? } else { None })
            }
            // no policy to ask, on the owner's word: the paymasters of the configs at hand
            None => (true, None),
        };
        let mut decoders: Vec<Address> = match &installed {
            Some(terms) => terms.trading.iter().flat_map(|(_, venues)| venues.iter().map(|v| v.0)).collect(),
            // not read, on the owner's word: the configs' decoders and every one the deployments
            // file names, of every kind (AK8-02)
            None => known.iter().map(|v| v.decoder).chain(self.dep.venue_decoders()).collect(),
        };
        // a venue a config names for the mandate being removed is looked at whatever else says (#841)
        decoders.extend(removed.iter().map(|v| v.decoder));
        decoders.sort();
        decoders.dedup();
        let mut calls = Vec::new();
        for decoder in decoders {
            // a policy from before venues answers nothing: it pins none
            let pin = match &policy {
                Some(policy) => answer(policy.venue(self.account, id32, decoder).call().await)?.filter(|pin| !pin.configHash.is_zero()),
                None => None,
            };
            let named: Vec<&crate::agent::VenueEntry> = removed.iter().filter(|v| v.decoder == decoder).copied().collect();
            if pin.is_none() && named.is_empty() {
                continue;
            }
            let spender = match self.venues.get(&decoder) {
                Some(on) => on.spender,
                None => crate::abi::IVenueDecoder::new(decoder, self.provider.clone()).spender().call().await.context("reading the old venue's spender")?,
            };
            let taken = |calls: &Vec<(Address, U256, Bytes)>, token: Address| {
                keep.iter().any(|k| k.0 == token && k.1 == spender) || calls.iter().any(|c| c.0 == token && c.2[16..36] == *spender.as_slice())
            };
            let Some(pin) = pin else {
                // No pin, by the policy's answer, of a venue a config names for this mandate. Its
                // allowances are taken back all the same: where the answer is right, each is zero
                // already and setting it to zero changes nothing; where it is wrong, the allowance
                // would have outlived the mandate (#841)
                eprintln!(
                    "allowances:     the policy pins no venue of {perm} under the decoder {decoder}, and a config at hand names one \
                     there: the allowances its terms name to the spender {spender} are set to zero all the same"
                );
                for token in named.iter().flat_map(|v| v.sold_tokens()) {
                    if !taken(&calls, token) {
                        calls.push(approve_call(token, spender, U256::ZERO));
                    }
                }
                continue;
            };
            // The spender is the decoder's word, and the policy recorded the venue's spender among
            // the account's venue places when the mandate was installed: an address it does not
            // hold is not the one the allowance went to (#841). A policy from before that record
            // answers nothing, and the decoder's word stands alone there
            if let Some(policy) = &policy {
                if answer(policy.venuePlace(self.account, spender).call().await)? == Some(false) {
                    bail!(
                        "the venue decoder {decoder} is said to name the spender {spender}, and the policy {}, which recorded the \
                         venue's spender when permission {perm} was installed, does not hold that address among this account's \
                         venue places: two answers that cannot both be true. Nothing is sent: an allowance set to zero for another \
                         address would leave the venue's standing. Ask another node",
                        policy.address()
                    );
                }
            }
            let mut terms = None;
            for v in known.iter().filter(|v| v.decoder == decoder) {
                if alloy::primitives::keccak256(v.config()?) == pin.configHash {
                    terms = Some(*v);
                }
            }
            // a venue that comes with no allowance leaves none that its terms would name (#785)
            let comes_with_none = VenueKind::ALL.iter().any(|k| k.pays_within_an_operation() && k.listed(&self.dep) == Some(decoder))
                || self.cfg.policy.venues.iter().any(|v| v.decoder == decoder && v.kind.pays_within_an_operation());
            if terms.is_none() && (!strict || comes_with_none) {
                // The terms are not at hand, so which tokens are sold there is not known. The
                // removal goes ahead all the same: of the tokens the installed mandate limits and
                // those the configs at hand name, the ones with an allowance to the venue's
                // spender on the chain are zeroed. Where the install could not be read, the owner
                // is told what could not be looked at.
                let mut tokens: Vec<Address> = self.cfg.policy.tokens.iter().map(|t| t.token).collect();
                tokens.extend(old.iter().flat_map(|c| c.policy.tokens.iter().map(|t| t.token)));
                tokens.extend(known.iter().flat_map(|v| v.sold_tokens()));
                tokens.extend(installed.iter().flat_map(|terms| terms.tokens.iter().map(|t| t.0)));
                tokens.sort();
                tokens.dedup();
                for token in &tokens {
                    // A venue that takes an allowance came with one, of tokens among these: each is
                    // set to zero without asking whether it is there, since a "none" from the node
                    // would leave it standing (#841). One paid within an operation came with none:
                    // there a leftover is looked for, and the node is asked
                    if !taken(&calls, *token) && (!comes_with_none || !self.allowance_left(*token, spender).await?.is_zero()) {
                        calls.push(approve_call(*token, spender, U256::ZERO));
                    }
                }
                let checked = if tokens.is_empty() { "no token".to_string() } else { tokens.iter().map(|t| t.to_string()).collect::<Vec<_>>().join(", ") };
                eprintln!(
                    "allowances:     permission {perm} trades at the venue of decoder {decoder} under terms no config at hand holds. {}: {checked}. {}",
                    if comes_with_none {
                        format!("Checked for an allowance to its spender {spender}")
                    } else {
                        format!("The allowance to its spender {spender} is set to zero for")
                    },
                    if installed.is_some() {
                        "Every token the installed mandate limits is among them, and a venue sells no other".to_string()
                    } else {
                        format!(
                            "An allowance of any other token to {spender} is left standing: clear it with the owner key (`approve({spender}, 0)` on \
                             that token), or give the config the permission was installed from with --old-config"
                        )
                    }
                );
                continue;
            }
            let Some(terms) = terms else {
                bail!(
                    "permission {perm} trades at the venue of decoder {decoder} under terms this config does not hold (the chain pins their hash {}), so the tokens it sells there, and with them the allowances to take back, are not known: pass the config it was installed from with --old-config",
                    pin.configHash
                );
            };
            for token in terms.sold_tokens() {
                if taken(&calls, token) {
                    continue;
                }
                calls.push(approve_call(token, spender, U256::ZERO));
            }
        }
        let named = match &installed {
            Some(terms) => billed(terms.paymasters.clone(), terms.tokens.iter().map(|t| t.0).collect()),
            None if names_paymasters => self.paymasters_at_hand(old)?,
            // a policy from before #514: its mandates name no paymaster
            None => Vec::new(),
        };
        for (paymaster, tokens, bills) in named {
            for token in tokens {
                let zero = approve_call(token, paymaster, U256::ZERO);
                let kept = keep.iter().any(|k| k.0 == token && k.1 == paymaster) || calls.contains(&zero);
                // One that bills a token came with an allowance of it, set to zero without asking
                // whether it is there (#841); a sponsor came with none, and a leftover is looked for
                if !kept && (bills || !self.allowance_left(token, paymaster).await?.is_zero()) {
                    calls.push(zero);
                }
            }
        }
        Ok(calls)
    }

    /// The mandate a permission being removed was installed with, read from
    /// the transaction that installed it: its venues and its paymasters are
    /// listed there and nowhere else on chain.
    ///
    /// The policy keeps a venue under its decoder and a paymaster under the
    /// hash of its address, and answers for one that is asked about, so it
    /// cannot list either. Where that transaction cannot be read, nothing
    /// says which venue's spender or which paymaster still holds an
    /// allowance: a config at hand names those of its own mandate, which
    /// need not be the installed one, and the deployments file names the
    /// decoders it knows. So the removal is refused there (AK8-07 of the
    /// eighth audit, #566, for the paymasters; #579 for the venues): an
    /// allowance left standing outlives the mandate, and what it takes
    /// passes through no policy. [`Unread`] is the owner's way on, and
    /// `None` is the answer then.
    async fn removed_mandate(&self, perm: PermissionId, old: Option<&AgentConfig>, unread: Unread) -> Result<Option<owner_core::review::MandateTerms>> {
        let read = async {
            let (policy, hash, block, scanned) = self.find_install(perm, unread.from_block).await?.context("the permission is not installed")?;
            Ok::<_, anyhow::Error>(self.read_install(perm, policy, hash, block, scanned).await?.terms)
        };
        let why = match read.await {
            Ok(terms) => return Ok(Some(terms)),
            Err(why) => why,
        };
        let found = self.paymasters_at_hand(old)?;
        let at_hand = if found.is_empty() { "none".to_string() } else { found.iter().map(|f| f.0.to_string()).collect::<Vec<_>>().join(", ") };
        if !unread.leave {
            bail!(
                "the venues and the paymasters of permission {perm} are listed in the transaction that installed it and nowhere else \
                 on chain, and that could not be read ({why:#}). Nothing is sent: an allowance to a venue's spender or to a paymaster \
                 of that mandate would outlive it, and the configs at hand name the paymasters of their own mandates ({at_hand}), \
                 which need not be all of the installed one's. `--from-block` with the block of the transaction that installed the \
                 permission, or an earlier one, finds it in the policy's logs, for an RPC that does not serve the chain's earlier \
                 state. `--leave-unread-allowances` goes on without it: the allowances to the venues and the paymasters that the \
                 configs at hand and the deployments file name are taken back, and one to any other is left standing"
            );
        }
        eprintln!(
            "allowances:     the venues and the paymasters of permission {perm} could not be read from its install ({why:#}). \
             Looked for instead: its venues under the decoders the configs at hand and the deployments file name, and an allowance \
             to the paymasters the configs at hand name: {at_hand}. An allowance to another venue's spender or to another \
             paymaster is left standing (--leave-unread-allowances): clear it with the owner key (`approve(<spender>, 0)` on \
             that token)"
        );
        Ok(None)
    }

    /// The paymasters the configs at hand name, as [`billed`] pairs them
    /// with tokens: what a removal goes by where the install is not read.
    fn paymasters_at_hand(&self, old: Option<&AgentConfig>) -> Result<Vec<(Address, Vec<Address>, bool)>> {
        let mut found = Vec::new();
        for cfg in std::iter::once(&self.cfg).chain(old) {
            found.extend(billed(cfg.paymasters()?, cfg.policy.tokens.iter().map(|t| t.token).collect()));
        }
        Ok(found)
    }

    /// `(token, spender, one budget)` for each token each venue of the config
    /// sells and each token a paymaster it names bills.
    fn allowance_targets(&self) -> Result<Vec<(Address, Address, U256)>> {
        let mut legs: Vec<(Address, Address, U256)> = Vec::new();
        let p = &self.cfg.policy;
        for v in &p.venues {
            let spender = self.venues.get(&v.decoder).context("venue not read from the chain")?.spender;
            for token in v.sold_tokens() {
                if legs.iter().any(|l| l.0 == token && l.1 == spender) {
                    continue;
                }
                let budget = self.cfg.token_budget(token)?.with_context(|| {
                    format!("the venue sells or charges {token}, and `tokens` gives it no limit: the policy registers nothing for it")
                })?;
                legs.push((token, spender, budget));
            }
        }
        for (paymaster, token, _) in self.cfg.paymasters()? {
            if token.is_zero() || legs.iter().any(|l| l.0 == token && l.1 == paymaster) {
                continue;
            }
            let budget = self.cfg.token_budget(token)?.with_context(|| format!("the paymaster {paymaster} bills {token}, which `tokens` does not limit"))?;
            legs.push((token, paymaster, budget));
        }
        Ok(legs)
    }

    /// The allowances the config's mandate comes with that the account does
    /// not hold, a line each (the spender, the token, and the one budget
    /// `permission allowance` sets), and how many the mandate comes with.
    ///
    /// An account created with its mandate starts with every one of them
    /// owed (AK8-13 of the eighth audit, #566): in practice the paymasters',
    /// since a config with venues is taken only with its account pinned
    /// (`open`), and `permission add` gives a venue's. Its creation cannot
    /// give them. When an operation creates the account, `initialize` runs in
    /// that operation's validation, and an `approve` there writes the
    /// token's `allowance[account][spender]`: by ERC-7562 the spender's
    /// slot, not the account's, so a bundler that enforces the rules
    /// refuses the creation, with the factory staked too
    /// (`scripts/erc7562`). It stays the owner's step, as everywhere else,
    /// and what the CLI can do is say so: at the creation, and in `health`.
    pub(crate) async fn allowances_owed(&self) -> Result<(Vec<String>, usize)> {
        let (targets, paymasters) = (self.allowance_targets()?, self.cfg.paymasters()?);
        let mut owed = Vec::new();
        for (token, spender, budget) in &targets {
            if self.allowance_left(*token, *spender).await?.is_zero() {
                let who = if paymasters.iter().any(|p| p.0 == *spender) { "the paymaster" } else { "the venue's spender" };
                owed.push(format!("{who} {spender} may take 0 of {token}; one budget is {budget}"));
            }
        }
        Ok((owed, targets.len()))
    }

    /// What is said where an account is created with its mandate: `account
    /// init-data`, `account create`, and the agent's operation that creates
    /// it. Empty for a mandate that comes with no allowance.
    pub async fn creation_allowances(&self) -> Result<Vec<String>> {
        if self.cfg.owner_key_only() {
            // its mandate comes later, with `permission add`, which gives them
            return Ok(Vec::new());
        }
        let owed = self.allowances_owed().await?.0;
        Ok(owed.into_iter().map(|o| format!("{o}. An account's creation gives no allowance: the owner gives it with `permission allowance`")).collect())
    }

    /// Root operation signed by the owner key: set the allowance of each venue
    /// back to one budget of the token it sells, and of each paymaster to one
    /// budget of the token it bills.
    pub async fn renew_allowances(&self, sponsored: bool) -> Result<Included> {
        let calls = self.mandate_allowances().await?;
        if calls.is_empty() {
            bail!("the config's mandate has no venue that takes a token from an allowance of the owner's and no paymaster that bills a token: there is no allowance to give");
        }
        self.send_raw(kernel::execute_batch_calldata(calls), true, sponsored).await
    }

    pub async fn add_calldata(&self) -> Result<Bytes> {
        self.require_created().await?;
        self.check_mandate_targets().await?;
        self.judge_for_install()?;
        let new = self.cfg.permission_id()?;
        let kernel_account = IKernel::new(self.account, self.provider.clone());
        if kernel_account.validationConfig(kernel::permission_vid(new)).call().await?.hook != Address::ZERO {
            bail!("permission {new} is already installed: give the new window its own permissionId");
        }
        let nonce = self.install_nonce(new).await?;
        self.totals_notice(Err("`permission add` continues no earlier installation".into())).await?;
        self.gas_notice();
        let mut calls = vec![
            (self.account, U256::ZERO, kernel::install_permission_calldata(new, self.permission_data.clone(), nonce)),
            (self.account, U256::ZERO, kernel::grant_execute_calldata(new)),
        ];
        calls.extend(self.mandate_allowances().await?);
        Ok(kernel::execute_batch_calldata(calls))
    }

    /// Says the gas price ceiling proposed where the config states none (#514).
    fn gas_notice(&self) {
        match (&self.gas, self.gas_proposed) {
            (Some(gas), Some((_, now))) => eprintln!(
                "gas ceiling:    {} wei per gas, proposed: ten times the chain's fee estimate of {now} wei (policy.maxFeePerGas in the \
                 config sets it). An operation of the agent's that offers more is refused; a rotation raises it",
                gas.max_fee_per_gas
            ),
            (Some(gas), None) => eprintln!(
                "gas ceiling:    {} wei per gas (policy.maxFeePerGas): an operation of the agent's that offers more is refused",
                gas.max_fee_per_gas
            ),
            (None, _) => {}
        }
    }

    /// The policy that says what the config's mandate names: the one the
    /// permission is installed with. After a redeploy that is not
    /// `deployments.agentPolicy` until the owner rotates, and the new policy
    /// holds nothing of the account: asked, it answers "not named" and no
    /// ceiling for a mandate that has both (#602). `deployments.agentPolicy`
    /// where the permission is not installed.
    pub(crate) async fn mandates_policy(&self) -> Result<Address> {
        Ok(self.policy_if_installed(self.cfg.permission_id()?).await?.unwrap_or(self.dep.agent_policy))
    }

    /// A paymaster as the mandate installed under the config's permission
    /// names it (#514), on the word of the policy that holds the mandate
    /// (#602); `None` where that policy predates the names.
    async fn installed_paymaster(&self, pm: Address) -> Result<Option<crate::abi::IAgentPolicyGas::PaymasterPin>> {
        let id32 = B256::right_padding_from(self.cfg.permission_id()?.as_slice());
        let view = crate::abi::IAgentPolicyGas::new(self.mandates_policy().await?, self.provider.clone());
        answer(view.paymaster(self.account, id32, pm).call().await)
    }

    /// Refuses, with the figures, an operation of the agent's that the
    /// mandate's native budget or its native total does not cover (#615).
    ///
    /// The policy charges an operation whose gas the account pays the most
    /// that gas can cost at the price it offers, and the value its calls
    /// send (`AgentPolicy._maxGasCost`), and refuses one past either limit
    /// in validation, where the refusal names no limit: on a node that
    /// names a high price the owner was left to work out that it was the
    /// gas and not the call. Counted here is the least the policy charges
    /// (it adds what a native face's token moved), against the counts as
    /// the chain shows them now, which only grow within a period. So what
    /// is refused here the policy refuses, and the policy's check stays
    /// what decides.
    ///
    /// `period` is the budget period the operation names: under one the
    /// policy's count is of the period last charged, and an operation that
    /// names a later one starts from nothing.
    async fn native_budget_covers(&self, op: &IEntryPoint::PackedUserOperation, period: Option<u64>) -> Result<()> {
        let (verification, call) = crate::bundler::split_gas(op.accountGasLimits);
        let (_, max_fee) = crate::bundler::split_gas(op.gasFees);
        let gas = U256::from(verification)
            .checked_add(U256::from(call))
            .and_then(|gas| gas.checked_add(op.preVerificationGas))
            .context("the operation's gas limits do not add up")?;
        let cost = gas.checked_mul(U256::from(max_fee)).context("the operation's largest gas cost is past 2^256")?;
        let sent = kernel::decode_execute(&op.callData)
            .unwrap_or_default()
            .iter()
            .try_fold(U256::ZERO, |sum, call| sum.checked_add(call.1))
            .context("the value the operation's calls send is past 2^256")?;
        let charged = cost.checked_add(sent).context("what the operation is charged is past 2^256")?;
        let id = self.cfg.permission_id()?;
        // without the mandate there is no budget to speak of, and a rotation has nothing to replace
        let Some(policy) = self.policy_if_installed(id).await? else {
            bail!("the permission {id} is not installed on the account {}, and nothing is signed: the owner installs it with `permission add`", self.account);
        };
        let id32 = B256::right_padding_from(id.as_slice());
        // configs(account, id): validUntil, epoch, maxValuePerOp, budget, spent[, validAfter]
        let raw = self.provider.call(self.configs_request(policy, id32)).await?;
        let word = |i: usize| raw.chunks_exact(32).nth(i).map(U256::from_be_slice).unwrap_or_default();
        let (budget, counted) = (word(3), word(4));
        let spent = match period {
            Some(named) => {
                // the policy's marker is the period last charged, plus one
                let seen = answer(crate::abi::IAgentPolicyTrading::new(policy, self.provider.clone()).period(self.account, id32).call().await)?
                    .map(|p| u64::try_from(p.seen).context("a period marker past 64 bits"))
                    .transpose()?;
                if seen == named.checked_add(1) { counted } else { U256::ZERO }
            }
            None => counted,
        };
        let left = budget.saturating_sub(spent);
        // a policy from before totals answers nothing, and a total of 0 is none
        let total = answer(crate::abi::IAgentPolicyTotals::new(policy, self.provider.clone()).total(self.account, id32).call().await)?
            .filter(|t| t.limit != 0)
            .map(|t| (U256::from(t.limit), U256::from(t.limit).saturating_sub(U256::from(t.spent))));
        let past_total = total.is_some_and(|(_, left)| charged > left);
        if charged <= left && !past_total {
            return Ok(());
        }
        let which = if charged > left { "native budget" } else { "native total" };
        let sends = if sent.is_zero() { String::new() } else { format!(", and its calls send {sent} wei") };
        let in_period = if period.is_some() { " in this budget period" } else { "" };
        let of_total = total.map(|(total, left)| format!("; the native total has {left} wei left of {total}")).unwrap_or_default();
        bail!(
            "the mandate's {which} does not cover this operation, and nothing is signed. Its gas can cost {cost} wei, {gas} gas at the \
             {max_fee} wei per gas it offers{sends}. The native budget has {left} wei left of {budget}{in_period}{of_total}. The \
             policy charges an operation whose gas the account pays the most that gas can cost, and refuses one past the budget or \
             the total in validation, where the refusal names no limit. The price offered is the node's or the bundler's, at most \
             the mandate's maxFeePerGas: a node that names a lower price, a paymaster the mandate names, or a larger budget (the \
             owner's `permission rotate`) lets it through"
        );
    }

    /// The gas price ceiling of the mandate installed under the config's
    /// permission (#514), on the word of the policy that holds the mandate
    /// (#602); `None` where that policy predates it or the mandate names none.
    async fn installed_gas_ceiling(&self) -> Result<Option<u128>> {
        let id32 = B256::right_padding_from(self.cfg.permission_id()?.as_slice());
        let view = crate::abi::IAgentPolicyGas::new(self.mandates_policy().await?, self.provider.clone());
        Ok(answer(view.maxFeePerGas(self.account, id32).call().await)?.filter(|c| *c != 0).map(u128::from))
    }

    /// What a rotation or an add says of the new mandate's totals (#470)
    /// before the owner signs. A total counts from zero where the
    /// installation it continues kept none, or where it continues none (`Err`,
    /// with the reason): what was spent before is not counted then. A total
    /// that the count carried over already reaches installs a mandate that
    /// refuses every charge to it until the owner rotates again (the
    /// contract's way to stop a mandate in place). The count is read now,
    /// from the old installation still in force; the agent may add to it
    /// before the rotation runs.
    async fn totals_notice(&self, from: std::result::Result<(PermissionId, &kernel::Carry), String>) -> Result<()> {
        let totals = self.cfg.totals()?;
        if totals.is_none() {
            return Ok(());
        }
        let new = self.cfg.permission_id()?;
        let (old, c) = match from {
            Ok(from) => from,
            Err(why) => {
                eprintln!("totals:         every total of {new} counts from zero ({why}): what was spent before is not counted");
                return Ok(());
            }
        };
        // what the old installation charged to each total the new one sets; `None` where it kept none
        let before = crate::abi::IAgentPolicyTotals::new(c.policy, self.provider.clone());
        let mut named: Vec<(String, u128, Option<u128>)> = Vec::new();
        if totals.native != 0 {
            let kept = answer(before.total(self.account, c.id).call().await)?.filter(|t| t.limit != 0).map(|t| t.spent);
            named.push(("the native total".into(), totals.native, kept));
        }
        for (token, total) in &totals.tokens {
            let kept = answer(before.tokenTotal(self.account, c.id, *token).call().await)?.filter(|t| t.limit != 0).map(|t| t.spent);
            named.push((format!("the total of the token {token}"), *total, kept));
        }
        for (token, id, total) in &totals.ids {
            let kept = answer(before.idTotal(self.account, c.id, *token, *id).call().await)?.filter(|t| t.limit != 0).map(|t| t.spent);
            named.push((format!("the total of {token} id {id}"), *total, kept));
        }
        let from_zero: Vec<&str> = named.iter().filter(|n| n.2.is_none()).map(|n| n.0.as_str()).collect();
        if !from_zero.is_empty() {
            eprintln!(
                "totals:         {new} counts {} from zero: {old} kept no such total, so what the agent spent under it is not counted",
                from_zero.join(", ")
            );
        }
        for (what, total, kept) in &named {
            match kept {
                Some(spent) if spent >= total => eprintln!(
                    "totals:         {what} of {new} carries {spent} from {old}, which reaches its {total}: the mandate installs and refuses \
                     every charge to it until the owner rotates again"
                ),
                Some(spent) => eprintln!("totals:         {what} of {new} carries {spent} of its {total} from {old}"),
                None => {}
            }
        }
        Ok(())
    }

    pub async fn rotate_calldata(&self, old: PermissionId, old_cfg: Option<&AgentConfig>, carry: bool, brakes: &Brakes, unread: Unread) -> Result<Bytes> {
        self.check_mandate_targets().await?;
        self.judge_for_install()?;
        // a permission that is not installed has nothing to uninstall, and the account reverts the
        // whole batch: said here, with what to run, before the owner signs
        if IKernel::new(self.account, self.provider.clone()).validationConfig(kernel::permission_vid(old)).call().await?.hook == Address::ZERO {
            bail!(
                "permission {old} is not installed on this account (revoked, or never added), so there is nothing to replace: \
                 install the new one with `permission add`"
            );
        }
        // The old permission's policy, read once: what the permission spent, its guardian and its
        // pauses are asked of it. A permission that is installed has one, so an answer that names
        // none contradicts the answer above, and nothing is built on the weaker of the two (#841)
        let Some(old_policy) = self.policy_if_installed(old).await? else {
            bail!("{}. Nothing is sent", self.installed_without_a_policy(old));
        };
        // the owner's word on the guardian and the pauses, before anything else is read for it (#838)
        let (guardian, paused, shown) = self.brakes_of(old, old_policy, brakes).await?;
        // what the permission being replaced leaves behind and the new one does not take over
        let stale = self.stale_allowances(old, old_cfg, &self.allowance_targets()?, true, unread).await?;
        let new = self.cfg.permission_id()?;
        let nonce = self.install_nonce(new).await?;
        self.gas_notice();
        // The new permission starts from what the old one spent (#287), where
        // the old one's policy answers for an ended installation: the old one
        // ends in this batch, uninstalled before the install reads it
        let named = self.predecessor(old, old_policy, carry).await?;
        // An install that names its predecessor carries the guardian and the pauses too, on a
        // policy that does (#846)
        let carried_by_policy = named.is_some() && self.policy_carries_brakes(old_policy);
        let permission_data = match named {
            Some((c, counts)) => {
                match counts {
                    None => eprintln!("spent amounts:  carried over from {old} (its installation {} on {}) to {new}", c.epoch, c.policy),
                    // no total to carry either: the install names the predecessor all the same (#837)
                    Some(why) if self.cfg.totals()?.is_none() => eprintln!(
                        "spent amounts:  {new} starts each budget per period from zero: {why}. The install names {old} (its \
                         installation {} on {}) all the same: whether a count is carried is the policy's to say, by its own \
                         record of the two periods",
                        c.epoch, c.policy
                    ),
                    // the totals alone (#487): each `totals:` line below says what it starts from
                    Some(why) => eprintln!(
                        "spent amounts:  {new} starts each budget per period from zero: {why}; its totals continue from {old} \
                         (its installation {} on {}), a total being over the mandate's life",
                        c.epoch, c.policy
                    ),
                }
                self.totals_notice(Ok((old, &c))).await?;
                account_material(&self.cfg, &self.dep, &self.token_domains, &self.trading, &self.shapes, Some(&c), self.gas.as_ref())?.0
            }
            None => {
                eprintln!("spent amounts:  {new} starts from zero: --no-carry");
                self.totals_notice(Err("--no-carry".into())).await?;
                self.permission_data.clone()
            }
        };
        let mut calls = vec![
            (self.account, U256::ZERO, kernel::uninstall_permission_calldata(old)),
            (self.account, U256::ZERO, kernel::install_permission_calldata(new, permission_data, nonce)),
            (self.account, U256::ZERO, kernel::grant_execute_calldata(new)),
        ];
        // The old permission's guardian, and its pauses of the modules the new
        // mandate pins too, go on with the new one (#251). Where the policy
        // carries them itself (#846), the install has: it reads the old
        // installation's own record, so what the node hid goes on too, and a
        // pause stays whose it was, the guardian's still the guardian's to
        // lift. Nothing is sent for them, but for the owner's `--guardian
        // none` against a guardian the node shows: the install carries it,
        // and it is unset once the new permission is installed
        let policy = self.dep.agent_policy;
        let guard = crate::abi::IAgentPolicyGuardian::new(policy, self.provider.clone());
        let id32 = B256::right_padding_from(new.as_slice());
        if carried_by_policy {
            // What goes on is the old installation's record and not the owner's word, which by
            // now is the node's too (`brakes_of`): a node may show another guardian or pause
            // than the chain holds, so the lines name the record as what is carried, and the
            // word as what this node shows
            let by_policy = format!("carried over from {old} to {new} by the policy");
            match (guardian, shown) {
                (Some(g), _) => eprintln!("guardian:       the old installation's, {by_policy} (this node shows {g})"),
                (None, Some(_)) => calls.push((policy, U256::ZERO, guard.setGuardian(id32, Address::ZERO).calldata().clone())),
                (None, None) => {}
            }
            if !paused.is_empty() {
                let shows = paused.iter().map(|m| m.to_string()).collect::<Vec<_>>().join(", ");
                eprintln!("paused:         the old installation's pauses, {by_policy}, each as whose it was (this node shows {shows})");
            }
        } else if guardian.is_some() || !paused.is_empty() {
            // On any other pair of policies, and after `--no-carry`, the new
            // mandate starts with neither, and both are set once it is
            // installed, as the owner named them and the node showed them
            // (`brakes_of`). A pause carried over so is the owner's: the
            // account sets it
            if answer(guard.guardian(self.account, id32).call().await)?.is_none() {
                bail!(
                    "a guardian or a paused module is to be carried over from {old}, and the policy {policy} the new permission \
                     is installed with has neither: rotate with `--guardian none`, and lift the pauses first \
                     (`permission pause --id {old} --module <module> --lift`)"
                );
            }
            if let Some(g) = guardian {
                eprintln!("guardian:       {g}, carried over from {old} to {new}");
                calls.push((policy, U256::ZERO, guard.setGuardian(id32, g).calldata().clone()));
            }
            for module in paused {
                eprintln!("paused:         {module}, carried over from {old} to {new} as the owner's pause");
                calls.push((policy, U256::ZERO, guard.pause(self.account, id32, module, true).calldata().clone()));
            }
        }
        // one that billed a token before and is a sponsor now is in both
        let given = self.mandate_allowances().await?;
        calls.extend(stale.into_iter().filter(|c| !given.contains(c)));
        calls.extend(given);
        Ok(kernel::execute_batch_calldata(calls))
    }

    /// `callGasLimit` for the execution phase: what the calldata needs when
    /// the EntryPoint calls the account with it, plus a margin. A fixed limit
    /// is a trap — an execution that runs out of gas reverts with no data,
    /// the EntryPoint still charges for it, and nothing says why.
    async fn estimate_call_gas(&self, call_data: &Bytes, deployed: bool) -> Result<u128> {
        const FLOOR: u128 = 150_000;
        if !deployed {
            // No account code to simulate `execute` against yet: estimate each
            // inner call as sent from the account's address (an address without
            // code is a valid `from`, and callees see the same msg.sender), plus
            // Kernel's dispatch overhead per call.
            const PER_CALL_OVERHEAD: u128 = 40_000;
            const FIRST_FLOOR: u128 = FLOOR * 2;
            let Some(calls) = kernel::decode_execute(call_data) else {
                return Ok(FIRST_FLOOR);
            };
            let mut total: u128 = 0;
            for (target, value, data) in calls {
                let tx = TransactionRequest::default()
                    .with_from(self.account)
                    .with_to(target)
                    .with_value(value)
                    .with_input(data);
                let estimate = self
                    .provider
                    .estimate_gas(tx)
                    .await
                    .context("estimating the first operation's calls (one of them reverts as sent from the account)")?;
                total = total
                    .checked_add(u128::from(estimate))
                    .and_then(|t| t.checked_add(PER_CALL_OVERHEAD))
                    .context("the first operation's calls ask for more gas than any number holds")?;
            }
            return Ok(with_margin(total, 13)?.max(FIRST_FLOOR));
        }
        let tx = TransactionRequest::default()
            .with_from(self.dep.entry_point)
            .with_to(self.account)
            .with_input(call_data.clone());
        let estimate = self
            .provider
            .estimate_gas(tx)
            .await
            .context("estimating the execution phase (the call itself reverts; see the message above)")?;
        Ok(with_margin(u128::from(estimate), 13)?.max(FLOOR))
    }

    /// Kernel's rule for `installValidations`: the config nonce must equal
    /// `currentNonce()`, except that re-installing an id whose stored nonce
    /// already equals it bumps `currentNonce` first.
    async fn install_nonce(&self, perm: PermissionId) -> Result<u32> {
        self.install_nonce_for(kernel::permission_vid(perm)).await
    }

    async fn install_nonce_for(&self, vid: kernel::ValidationId) -> Result<u32> {
        let account = IKernel::new(self.account, self.provider.clone());
        let current = account.currentNonce().call().await?;
        let stored = account.validationConfig(vid).call().await?.nonce;
        Ok(if stored == current { current.checked_add(1).context("the account's validation nonce is at its largest")? } else { current })
    }

    /// What a token paymaster asks of an operation: its token, the allowance
    /// the account gave it, and the `postOp` gas limit to send. The paymaster
    /// refuses a limit under its own `additionalGasCharge`; the margin on top
    /// is for the refund it sends back.
    async fn token_paymaster_terms(&self, paymaster: Address) -> Result<(Address, U256, u128)> {
        let pm = crate::abi::ITokenPaymaster::new(paymaster, self.provider.clone());
        let token = pm.token().call().await.with_context(|| format!("{paymaster} does not answer token(): not a token paymaster"))?;
        let charge = pm.additionalGasCharge().call().await.with_context(|| format!("reading additionalGasCharge() of {paymaster}"))?;
        let charge = u128::try_from(charge).map_err(|_| anyhow::anyhow!("the paymaster's additionalGasCharge does not fit 128 bits"))?;
        let post_op_gas = charge.checked_add(TOKEN_PAYMASTER_POST_OP_MARGIN).context("the paymaster's postOp gas limit")?;
        Ok((token, self.allowance_left(token, paymaster).await?, post_op_gas))
    }

    /// Sign `call_data` in hardware and submit it through `handleOps`. The
    /// first operation carries `initCode` and deploys the account. With
    /// `sponsored`, the whitelist paymaster pays instead of the account.
    async fn send_raw(&self, call_data: Bytes, as_root: bool, sponsored: bool) -> Result<Included> {
        self.send_raw_at(call_data, SignAs::from_root(as_root), sponsored, None).await
    }

    async fn send_raw_at(&self, call_data: Bytes, sign_as: SignAs, sponsored: bool, pinned: Option<U256>) -> Result<Included> {
        self.send_raw_from(call_data, sign_as, sponsored, pinned, None).await
    }

    /// [`Session::send_raw_at`] for an operation that ends a mandate, with
    /// the command's `--from-block`: where the print of the review looks for
    /// the install of the mandate it compares with (#611).
    async fn send_raw_from(
        &self,
        call_data: Bytes,
        sign_as: SignAs,
        sponsored: bool,
        pinned: Option<U256>,
        from_block: Option<u64>,
    ) -> Result<Included> {
        // Without a bundler we submit handleOps ourselves: check that we can
        // before the hardware signs anything.
        let beneficiary = match &self.bundler {
            Some(_) => None,
            None => Some(self.require_gas_wallet("submitting without a bundler (no BUNDLER_URL)")?),
        };
        // #840: the gas wallet is settled before anything is signed, and its nonce is read again at the send
        if beneficiary.is_some() {
            self.gas_nonce().await?;
        }
        let ep = IEntryPoint::new(self.dep.entry_point, self.provider.clone());
        let deployed = self.is_deployed().await?;
        // #316: a withdrawn module is not used by the agent, and no account is created with one
        if sign_as == SignAs::Agent {
            self.agent_may_use().await?;
        }
        if !deployed {
            self.creation_allowed()?;
        }
        // Gas in a token: another party's paymaster takes it from the account
        // through an allowance the owner gave it. The agent's operations only:
        // the owner's phone accepts no paymaster it does not know. Nothing but
        // the two limits goes with it: no permit, which the agent's key cannot
        // sign, so the owner's allowance is all the paymaster can take.
        let token_paymaster = match (sponsored, sign_as) {
            (false, SignAs::Agent) => self.token_paymaster,
            _ => None,
        };
        if !deployed && !sponsored && token_paymaster.is_none() && self.provider.get_balance(self.account).await?.is_zero() {
            // the chain's gas token: ETH, or Arc's USDC
            let gas = owner_core::facts::for_chain(self.dep.chain_id).native_symbol().to_string();
            // any wallet can send it: `account fund` is the gas wallet's way, and a setup that delivers
            // through a bundler may have no gas wallet at all
            bail!(
                "account {} holds no {gas} to pay for its deployment: send some to that address from any wallet \
                 (`account fund` sends it from a gas wallet), then run this again",
                self.account
            );
        }
        // v0.7 layout: paymaster(20) ‖ verificationGasLimit(16) ‖ postOpGasLimit(16) ‖ data
        let paymaster_and_data = if sponsored {
            crate::bundler::paymaster_and_data(self.paymaster()?, 100_000, 0)
        } else if let Some(pm) = token_paymaster {
            let (token, allowance, post_op_gas) = self.token_paymaster_terms(pm).await?;
            if allowance.is_zero() {
                bail!(
                    "the paymaster {pm} takes the token {token} from the account for gas, through an allowance, and the \
                     owner has given it none, or it is used up: `permission allowance` gives it one budget of that token, where \
                     the config's mandate names the paymaster with it"
                );
            }
            eprintln!("gas in a token: the paymaster {pm} takes {token} from the account, inside the owner's allowance ({allowance} left)");
            crate::bundler::paymaster_and_data(pm, TOKEN_PAYMASTER_VERIFICATION_GAS, post_op_gas)
        } else {
            Bytes::new()
        };
        // The agent's operation through a paymaster: one the mandate names, which the policy holds
        // it to (#514), read from the chain once the mandate is installed and from the config's
        // mandate in the first operation that installs it. A policy from before it answers nothing
        if sign_as == SignAs::Agent && paymaster_and_data.len() >= 20 {
            let pm = Address::from_slice(&paymaster_and_data[..20]);
            let named = if deployed {
                self.installed_paymaster(pm).await?.map(|pin| pin.named)
            } else {
                self.gas.as_ref().map(|g| g.paymasters.iter().any(|p| p.0 == pm))
            };
            if named == Some(false) {
                bail!(
                    "the mandate does not name the paymaster {pm} (#514), and the policy refuses an agent's operation through any \
                     other: nothing is signed. The owner names it in policy.paymasters ({{\"paymaster\": \"{pm}\"}} for a sponsor, \
                     with \"token\" and \"price\" for one that bills a token) and rotates to the config"
                );
            }
        }
        let init_code = if deployed {
            Bytes::new()
        } else if self.cfg.owner_key_only() {
            // Created from the owner's key alone, it is created first, by
            // `account create`: an operation that also creates it could not
            // be estimated, since its calls go to the account itself
            self.require_created().await?;
            Bytes::new()
        } else {
            // the first operation installs the mandate: same rule as `permission add`
            self.check_mandate_targets().await?;
            // ... and gives no allowance with it (AK8-13). Said where no owner is at hand to
            // know it: an owner's own first operation may be the `permission allowance` itself
            if sign_as == SignAs::Agent {
                for owed in self.creation_allowances().await? {
                    eprintln!("allowances:     {owed}");
                }
            }
            self.init_code().await?
        };

        let key = match sign_as {
            SignAs::Owner | SignAs::RecoveryAsRoot => kernel::root_nonce_key(),
            SignAs::Agent => kernel::permission_nonce_key(self.cfg.permission_id()?),
            SignAs::Recovery(validator) => kernel::validator_nonce_key(validator),
        };
        let next = ep.getNonce(self.account, key).call().await?;
        // EntryPoint nonces are `key (192 bits) ‖ sequence (64 bits)`.
        let nonce = match pinned {
            None => next,
            Some(n) => {
                // the upper 192 bits; a shift below the word's width loses only the sequence
                if n.wrapping_shr(64) != next.wrapping_shr(64) {
                    bail!("--nonce {n:#x} is not in this path's nonce space (key {:#x})", next.wrapping_shr(64));
                }
                if n < next {
                    return Err(NonceUsed { nonce: n, next }.into());
                }
                n
            }
        };
        eprintln!("nonce:          {nonce:#x}");
        // Gas prices: the bundler's own when it publishes them (it enforces a
        // floor at submission that the node's estimate can fall under),
        // otherwise the node's, never under its eth_gasPrice (`node_fees`).
        // The node's maxFeePerGas bounds the bundler's fees, here and when it
        // names a higher floor below; for the agent's operations the config's
        // bundlerFeeFloorWei may lift that bound (#239).
        let bundler_price = match &self.bundler {
            Some(b) => b.gas_price().await,
            None => None,
        };
        let (fees, node_names_more) = node_fees(&self.provider).await?;
        let node_max_fee = fees.max_fee_per_gas;
        // Not under a paymaster, sponsored or paid in a token: there its
        // deposit pays, which the mandate's budget does not bound, so the
        // node's bound holds (#275's review)
        let paid_by_paymaster = sponsored || token_paymaster.is_some();
        let fee_floor = match &self.bundler {
            Some(b) => b.fee_floor_for(sign_as == SignAs::Agent && !paid_by_paymaster),
            None => 0,
        };
        // the config lifted what a bundler may ask here: said on every operation that takes it
        let floor_lifts = fee_floor > node_max_fee.saturating_mul(crate::bundler::FACTOR);
        let mut floor_said = false;
        let (max_priority_fee, max_fee) = match bundler_price {
            Some(p) => {
                eprintln!("gas prices:     from the bundler");
                if floor_lifts {
                    eprintln!("bundler:        fees are taken up to {fee_floor} wei (bundlerFeeFloorWei in the agent config)");
                    floor_said = true;
                }
                (
                    crate::bundler::bounded_fee("maxPriorityFeePerGas", p.max_priority_fee_per_gas, node_max_fee, fee_floor)?,
                    crate::bundler::bounded_fee("maxFeePerGas", p.max_fee_per_gas, node_max_fee, fee_floor)?,
                )
            }
            None => {
                // the node's price is what is offered here: said where it is far above the blocks' (#615)
                if let Some(note) = &node_names_more {
                    eprintln!("{note}");
                }
                (fees.max_priority_fee_per_gas, fees.max_fee_per_gas)
            }
        };
        // The agent's operation offers at most its mandate's ceiling (#514), which the policy
        // holds it to: a price above it is cut to it, the priority with it. The operation that
        // creates the account installs the config's mandate and is held to its ceiling too (#604)
        let ceiling = match sign_as {
            SignAs::Agent if deployed => self.installed_gas_ceiling().await?,
            SignAs::Agent => self.gas.as_ref().map(|g| u128::from(g.max_fee_per_gas)),
            _ => None,
        };
        let (max_priority_fee, max_fee) = match ceiling {
            Some(ceiling) if max_fee > ceiling => {
                eprintln!("gas prices:     {max_fee} wei per gas is above the mandate's ceiling: offered {ceiling}, its maxFeePerGas");
                (max_priority_fee.min(ceiling), ceiling)
            }
            _ => (max_priority_fee, max_fee),
        };
        let verification_gas: u128 = if deployed { 300_000 } else { 1_500_000 };
        // The hybrid experiment: once the root is the owner's hybrid validator the owner signs with
        // both keys, and so does the recovery once its pair is installed or root
        #[cfg(feature = "hybrid-experimental")]
        let (owner_pair, verification_gas) = {
            let owner_pair = match sign_as {
                SignAs::Owner if deployed => match (&self.cfg.owner_second_key, self.cfg.hybrid_validator(&self.dep)?) {
                    (Some(spec), Some(module)) if self.root_is(module).await? => Some(spec),
                    _ => None,
                },
                SignAs::Recovery(validator) if deployed => match (&self.cfg.recovery_second_key, self.cfg.hybrid_recovery_validator(&self.dep)?) {
                    (Some(spec), Some(module)) if module == validator => Some(spec),
                    _ => None,
                },
                SignAs::RecoveryAsRoot if deployed => {
                    match (&self.cfg.recovery_second_key, self.cfg.hybrid_recovery_validator(&self.dep)?) {
                        (Some(spec), Some(module)) if self.root_is(module).await? => Some(spec),
                        _ => None,
                    }
                }
                _ => None,
            };
            let verification_gas = match owner_pair {
                Some(spec) => verification_gas.checked_add(spec.scheme.verification_gas()).context("verification gas")?,
                None => verification_gas,
            };
            // the agent's second signature is checked in validation too
            let verification_gas = match (&self.cfg.second_key, sign_as) {
                (Some(second), SignAs::Agent) => verification_gas.checked_add(second.scheme.verification_gas()).context("verification gas")?,
                _ => verification_gas,
            };
            (owner_pair, verification_gas)
        };
        let call_gas = self.estimate_call_gas(&call_data, deployed).await?;
        eprintln!("gas limits:     verification {verification_gas}, call {call_gas}");

        let mut op = IEntryPoint::PackedUserOperation {
            sender: self.account,
            nonce,
            initCode: init_code,
            callData: call_data,
            accountGasLimits: kernel::pack_gas(verification_gas, call_gas),
            preVerificationGas: U256::from(100_000u64),
            gasFees: kernel::pack_gas(max_priority_fee, max_fee),
            paymasterAndData: paymaster_and_data,
            signature: Bytes::new(),
        };

        // A recovery key file's public half is readable without the
        // passphrase: check it against the chain before asking for one.
        if let (true, SignAs::Recovery(validator)) = (deployed, sign_as) {
            if let Some(KeySpec::Keyfile(path)) = &self.cfg.recovery {
                self.check_recovery_key(validator, &crate::keyfile::public_key(path)?).await?;
            }
        }
        // The only place the owner's (or the recovery) key is opened: an
        // owner operation, run where that key lives.
        let signer = match sign_as {
            SignAs::Owner => open_signer(&self.cfg.owner, Role::Owner)?,
            SignAs::Agent => open_signer(&self.cfg.agent, Role::Agent)?,
            SignAs::Recovery(_) | SignAs::RecoveryAsRoot => open_signer(
                self.cfg.recovery.as_ref().context("the config has no `recovery` key")?,
                Role::Recovery,
            )?,
        };
        // Make sure this is the key the chain expects before the device
        // spends a PIN try, a touch or a signature on it.
        if deployed {
            match sign_as {
                SignAs::Owner | SignAs::RecoveryAsRoot => self.check_root_key(signer.as_ref()).await?,
                // a key file was checked above, before its passphrase
                SignAs::Recovery(validator) if !matches!(self.cfg.recovery, Some(KeySpec::Keyfile(_))) => {
                    self.check_recovery_key(validator, &signer.public_key()?).await?
                }
                _ => {}
            }
        }
        // Under a mandate with a budget period the agent says which period
        // the operation is for; the policy holds it to that period's window.
        let period = match sign_as {
            SignAs::Agent if self.cfg.policy.period != 0 => Some(self.period_to_name().await?),
            _ => None,
        };
        // The hybrid experiment: the agent's second key signs the same hash, and the
        // signer module takes both signatures or nothing.
        #[cfg(feature = "hybrid-experimental")]
        let second = match (&self.cfg.second_key, sign_as, owner_pair) {
            (Some(spec), SignAs::Agent, _) | (_, SignAs::Owner | SignAs::Recovery(_) | SignAs::RecoveryAsRoot, Some(spec)) => {
                let key = crate::hybrid::SecondKey::open(spec)?;
                let public = key.public_key()?;
                Some((key, public))
            }
            _ => None,
        };
        // a P-256 signature, the placeholder's or the operation's, is framed by the path alone
        #[cfg(not(feature = "hybrid-experimental"))]
        let frame = |sig: &hw_signer::Signature, _: Option<B256>| -> Result<Bytes> {
            Ok(match sign_as {
                SignAs::Agent => kernel::permission_signature_of(period, &[sig.r, sig.s].concat()),
                SignAs::Owner | SignAs::Recovery(_) | SignAs::RecoveryAsRoot => kernel::root_signature(sig),
            })
        };
        // `hash` is the operation's; without one the signature is a placeholder of the real one's length
        #[cfg(feature = "hybrid-experimental")]
        let frame = |sig: &hw_signer::Signature, hash: Option<B256>| -> Result<Bytes> {
            Ok(match (sign_as, &second) {
                (SignAs::Agent, Some((key, public))) => {
                    let second_signature = match hash {
                        Some(hash) => key.sign(&hash)?,
                        None => vec![0u8; key.scheme.signature_bytes()],
                    };
                    kernel::permission_signature_of(period, &crate::hybrid::both_signatures(sig, public, &second_signature))
                }
                (SignAs::Agent, None) => kernel::permission_signature_of(period, &[sig.r, sig.s].concat()),
                // the root validator takes its own bytes: both signatures, as the hybrid modules take them
                (SignAs::Owner | SignAs::Recovery(_) | SignAs::RecoveryAsRoot, Some((key, public))) => {
                    let second_signature = match hash {
                        Some(hash) => key.sign(&hash)?,
                        None => vec![0u8; key.scheme.signature_bytes()],
                    };
                    crate::hybrid::both_signatures(sig, public, &second_signature)
                }
                _ => kernel::root_signature(sig),
            })
        };
        if let Some(bundler) = &self.bundler {
            // The bundler's estimate replaces ours. It simulates the operation
            // with a placeholder signature of the real one's length (our
            // validators answer "failed", they do not revert), so the hardware
            // signs once, after the gas fields are final: one touch, one
            // confirmation per operation. The placeholder's failed check may
            // cost less than a real one, hence the margin on verification.
            op.signature = frame(&PLACEHOLDER_SIGNATURE, None)?;
            // the config's factor on preVerificationGas is for the agent's operations only:
            // the mandate's budget caps those, and nothing caps the owner's or the recovery key's
            let est = bundler.estimate(&mut op, matches!(sign_as, SignAs::Agent)).await?;
            let (verification, call) = crate::bundler::split_gas(op.accountGasLimits);
            let verification = with_margin(verification, 12).context("the bundler's verificationGasLimit")?;
            // a pair's placeholder fails its P-256 half, so the bundler's simulation never ran
            // the second check: the CLI's own figure, which holds that check's gas, is the floor
            #[cfg(feature = "hybrid-experimental")]
            let verification = if second.is_some() { verification.max(verification_gas) } else { verification };
            op.accountGasLimits = kernel::pack_gas(verification, call);
            eprintln!(
                "bundler est.:   preVerification {}, verification {} (+20% margin), call {}",
                est.pre_verification_gas, est.verification_gas_limit, est.call_gas_limit
            );
        }
        // The reason, before the agent's key signs what the policy would refuse without one (#615).
        // An account not yet created has nothing spent and no count to read: its first operation
        // is the policy's to judge
        let budget_judged = deployed && sign_as == SignAs::Agent && op.paymasterAndData.is_empty();
        if budget_judged {
            self.native_budget_covers(&op, period).await?;
        }
        let mut user_op_hash = self.user_op_hash_checked(&ep, &op).await?;
        let beside = if signer.needs_request() { self.beside_request(&op, from_block).await? } else { BesideRequest::default() };
        // #834: what was read is still the chain's, or nothing is signed
        self.decision.before_signature().await?;
        op.signature = frame(&self.sign_op(signer.as_ref(), &op, user_op_hash, sign_as, &beside)?, Some(user_op_hash))?;
        eprintln!(
            "path:           {}",
            match sign_as {
                SignAs::Owner => "root (owner key)",
                SignAs::Agent => "permission (agent key)",
                SignAs::Recovery(_) => "recovery validator (changeRootValidator only)",
                SignAs::RecoveryAsRoot => "root (recovery key)",
            }
        );
        eprintln!(
            "gas paid by:    {}",
            match (sponsored, token_paymaster) {
                (true, _) => "paymaster",
                (false, Some(_)) => "the account, in a token through a paymaster",
                (false, None) => "the account",
            }
        );

        let sender = op.sender;
        if let Some(bundler) = &self.bundler {
            eprintln!("userOpHash:     {user_op_hash}");
            // where a search of the chain for the operation starts, and every signed form of it
            // the bundler is given: one nonce, so at most one of them runs (AK8-06)
            let from_block = self.provider.get_block_number().await.context("reading the chain's block number")?;
            // #834: the block the operation was prepared on, held against the chain once more
            self.decision.before_send().await?;
            let mut given = vec![user_op_hash];
            let sent = match bundler.send(&op, user_op_hash).await {
                Ok(hash) => Ok(hash),
                Err(e) => match Bundler::fee_floor(&e) {
                    // The bundler's floor moved under us (or it publishes no
                    // prices): lift both fees to it and sign once more. The
                    // one case that costs a second touch, and it says so.
                    Some(floor) => {
                        // what ends here ends after one signature, which the bundler holds
                        let held = || {
                            format!(
                                "the bundler refused operation {user_op_hash} for its price, and it is not signed again at a higher one. The \
                                 bundler was given the signed operation all the same: one that does not keep its word could still deliver it \
                                 while EntryPoint nonce {nonce:#x} is unused. A retry passes `--nonce {nonce:#x}` (op send, op batch, order \
                                 call), so that the two cannot both run"
                            )
                        };
                        // the bundler's word sets a field the agent signs: held to the
                        // same bound as any fee it names (#305)
                        let floor = crate::bundler::bounded_fee(
                            "maxPriorityFeePerGas floor",
                            U256::from(floor),
                            node_max_fee,
                            fee_floor,
                        )
                        .with_context(held)?;
                        let (priority, max_fee) = crate::bundler::split_gas(op.gasFees);
                        let bump = floor.saturating_sub(priority);
                        let max_fee = crate::bundler::bounded_fee(
                            "maxFeePerGas after its fee floor",
                            U256::from(max_fee.saturating_add(bump)),
                            node_max_fee,
                            fee_floor,
                        )
                        .with_context(held)?;
                        if let Some(ceiling) = ceiling.filter(|c| max_fee > *c) {
                            return Err(anyhow!(
                                "the bundler wants {max_fee} wei per gas, above the mandate's ceiling of {ceiling} (#514), which the policy \
                                 holds the agent's operations to: nothing is signed. The owner raises it with a rotation to a config \
                                 whose policy.maxFeePerGas is higher"
                            )
                            .context(held()));
                        }
                        op.gasFees = kernel::pack_gas(floor, max_fee);
                        if floor_lifts && !floor_said {
                            eprintln!("bundler:        fees are taken up to {fee_floor} wei (bundlerFeeFloorWei in the agent config)");
                        }
                        eprintln!("bundler wants maxPriorityFeePerGas ≥ {floor} wei: repricing and signing once more");
                        if signer.needs_request() {
                            eprintln!("the owner will see a second QR: the same operation with the higher fee, a new userOpHash");
                        }
                        // a higher price is a higher charge
                        if budget_judged {
                            self.native_budget_covers(&op, period).await.with_context(held)?;
                        }
                        // said with the first operation's hash, which the bundler holds
                        let first_held = held();
                        user_op_hash = self.user_op_hash_checked(&ep, &op).await?;
                        self.decision.before_signature().await.with_context(|| first_held.clone())?;
                        op.signature = frame(&self.sign_op(signer.as_ref(), &op, user_op_hash, sign_as, &beside)?, Some(user_op_hash))?;
                        eprintln!("userOpHash:     {user_op_hash}");
                        self.decision.before_send().await.with_context(|| first_held.clone())?;
                        given.push(user_op_hash);
                        bundler.send(&op, user_op_hash).await
                    }
                    None => Err(e),
                },
            };
            // from here a bundler was given a signed operation: a failure leaves its outcome open
            let went_out = MayBeIncluded { user_op_hash, nonce };
            let tx = match sent {
                Ok(sent) => {
                    if sent != user_op_hash {
                        return Err(anyhow!("bundler reports userOpHash {sent}, we computed {user_op_hash}").context(went_out));
                    }
                    eprintln!("delivery:       bundler accepted, waiting for inclusion");
                    bundler.wait(user_op_hash, Duration::from_secs(120)).await.context(went_out)?
                }
                // its answer never came, or was none: it may have taken the operation
                Err(e) if e.downcast_ref::<MayBeIncluded>().is_some() => return Err(e),
                // The bundler's own answer refuses it. That is its word, and it was given the
                // signed operation: whether the operation is on the chain is the chain's to say
                Err(e) => match self.find_operation(&given, from_block).await {
                    Ok((Some(tx), _)) => {
                        eprintln!("delivery:       the bundler refused the operation, and the chain holds it: tx {tx}");
                        tx
                    }
                    Ok((None, block)) => {
                        return Err(e.context(format!(
                            "the bundler refused operation {user_op_hash}, and the chain holds no such operation up to block {block}. \
                             The bundler was given the signed operation all the same: one that does not keep its word could still \
                             deliver it while EntryPoint nonce {nonce:#x} is unused. A retry passes `--nonce {nonce:#x}` (op send, \
                             op batch, order call), so that the two cannot both run"
                        )))
                    }
                    Err(unread) => {
                        return Err(e.context(format!("the bundler refused the operation, and the chain could not be asked whether it holds it: {unread:#}")).context(went_out))
                    }
                },
            };
            // The bundler names a transaction, and that is all it is believed for: how the
            // operation ended is in the chain's own receipt of it, by the EntryPoint's event
            let outcome = self.outcome_of(tx, &given, sender, nonce).await.context(went_out)?;
            // #834: whatever came of it, what is read from here on is of a block at or after its own
            self.decision.included(outcome.block);
            if !outcome.success {
                bail!(
                    "operation {} was included in tx {tx} but its execution reverted: 0x{}",
                    outcome.user_op_hash,
                    outcome.revert_reason.map(hex::encode).unwrap_or_default()
                );
            }
            let gas_used = u64::try_from(outcome.gas_used)
                .map_err(|_| anyhow!("the EntryPoint's event in tx {tx} gives actualGasUsed {}, wider than 64 bits", outcome.gas_used))
                .context(went_out)?;
            return Ok(Included { user_op_hash: outcome.user_op_hash, nonce, tx, block: outcome.block, gas_used });
        }
        eprintln!("userOpHash:     {user_op_hash}");
        eprintln!("delivery:       self-bundled via handleOps");

        let beneficiary = beneficiary.expect("checked before signing");
        let gas_nonce = self.gas_nonce().await?;
        self.decision.before_send().await?;
        let pending = match ep.handleOps(vec![op], beneficiary).nonce(gas_nonce).send().await {
            Ok(p) => p,
            Err(e) => {
                if let Some(decoded) = e.as_decoded_interface_error::<IEntryPoint::IEntryPointErrors>() {
                    // AA2x = account validation, AA1x = initCode, AA3x = paymaster.
                    let reason = match decoded {
                        IEntryPoint::IEntryPointErrors::FailedOp(f) => format!("{} (op {})", f.reason, f.opIndex),
                        IEntryPoint::IEntryPointErrors::FailedOpWithRevert(f) => {
                            format!("{} (op {}), inner revert 0x{}", f.reason, f.opIndex, hex::encode(&f.inner))
                        }
                    };
                    // #834: the nonce was free at the block this was prepared at, and the chain's latest has it used
                    if reason.starts_with("AA25") {
                        return Err(self.decision.overtaken(&format!("EntryPoint rejected the operation: {reason}")));
                    }
                    bail!("EntryPoint rejected the operation: {reason}");
                }
                // the node's own answer refused it; a failure of the transport may come after it was sent
                let answered = matches!(&e, alloy::contract::Error::TransportError(t) if t.is_error_resp());
                let failed = anyhow::Error::from(e).context("sending handleOps");
                return Err(if answered { failed } else { failed.context(MayBeIncluded { user_op_hash, nonce }) });
            }
        };
        let receipt = self.mined(pending, gas_nonce).await.context(MayBeIncluded { user_op_hash, nonce })?;
        if !receipt.status() {
            bail!("handleOps transaction {} reverted", receipt.transaction_hash);
        }
        // The outer transaction succeeds even when the operation's execution
        // phase reverts: the EntryPoint charges for it and reports through
        // events. Only UserOperationEvent.success == true means it ran.
        match outcome_in(&receipt, self.dep.entry_point, sender, &[user_op_hash], nonce) {
            Some(Outcome { success: true, .. }) => {}
            Some(outcome) => bail!(
                "operation {user_op_hash} was included in tx {} but its execution reverted: 0x{}",
                receipt.transaction_hash,
                outcome.revert_reason.map(hex::encode).unwrap_or_default()
            ),
            None => bail!("tx {} carries no UserOperationEvent for {user_op_hash}", receipt.transaction_hash),
        }
        Ok(Included {
            user_op_hash,
            nonce,
            tx: receipt.transaction_hash,
            block: receipt.block_number.unwrap_or_default(),
            gas_used: receipt.gas_used,
        })
    }
}

/// The operations a transaction handed the EntryPoint (#492): those of its
/// own call of `handleOps`, or of `handleAggregatedOps`, every group's in the
/// order they ran. EntryPoint v0.7 takes operations without an aggregator in
/// a group of the aggregator `address(0)`, so a bundler may deliver any
/// operation either way. None when the transaction is not a call of
/// `entry_point` itself, or is a call of neither function: an operation that
/// reached the EntryPoint through another contract is not read from the
/// transaction that carried it, whatever that transaction's input looks like.
/// The one reader of a carrying transaction, for `permission show
/// --installed`, `permission review` and `permission spent`.
pub(crate) fn handed_operations(to: Option<Address>, input: &[u8], entry_point: Address) -> Vec<IEntryPoint::PackedUserOperation> {
    if to != Some(entry_point) {
        return Vec::new();
    }
    if let Ok(call) = IEntryPoint::handleOpsCall::abi_decode(input) {
        return call.ops;
    }
    IEntryPoint::handleAggregatedOpsCall::abi_decode(input)
        .map(|call| call.opsPerAggregator.into_iter().flat_map(|group| group.userOps).collect())
        .unwrap_or_default()
}

/// The hybrid experiment (#381): the selectors the transaction input `input`
/// routes to `module` as a fallback handler. Each `installModule(3, module,
/// initData)` call in it gives `initData[0..4]`, at any depth: a call nested
/// in an operation's `callData`, a batch or `initialize`'s `initConfig` is
/// there byte for byte.
#[cfg(feature = "hybrid-experimental")]
fn fallback_selectors(input: &[u8], module: Address) -> Vec<alloy::primitives::FixedBytes<4>> {
    use crate::abi::IKernelModules::installModuleCall;
    let three = U256::from(3u8).to_be_bytes::<32>();
    let head = [&installModuleCall::SELECTOR[..], &three[..], B256::left_padding_from(module.as_slice()).as_slice()].concat();
    input
        .windows(head.len())
        .enumerate()
        .filter(|(_, window)| *window == head.as_slice())
        .filter_map(|(at, _)| installModuleCall::abi_decode_raw(input.get(at.checked_add(4)?..)?).ok())
        .filter_map(|call| call.initData.get(..4).map(alloy::primitives::FixedBytes::from_slice))
        .collect()
}

/// The hybrid experiment (#385): the input of every frame of the call tree
/// `trace`, at any depth: the call tracer's nested frames (`input`, `calls`)
/// or `trace_transaction`'s flat list (`action.input`).
#[cfg(feature = "hybrid-experimental")]
fn frame_inputs(trace: &serde_json::Value, out: &mut Vec<Bytes>) {
    match trace {
        serde_json::Value::Object(frame) => {
            if let Some(input) = frame.get("input").and_then(|i| i.as_str()).and_then(|i| i.parse::<Bytes>().ok()) {
                out.push(input);
            }
            frame.values().for_each(|v| frame_inputs(v, out));
        }
        serde_json::Value::Array(items) => items.iter().for_each(|v| frame_inputs(v, out)),
        _ => {}
    }
}

impl Session {
    /// The transaction that carries one of `hashes` at the EntryPoint, in the
    /// blocks from `from` on, and the block the chain was read up to: the
    /// chain's own word on an operation a bundler was given and says it
    /// refused (AK8-06).
    async fn find_operation(&self, hashes: &[B256], from: u64) -> Result<(Option<B256>, u64)> {
        // the chain as it moves (#834): the operation went out after the decision's block, and is looked for in what came since
        let to = self.decision.live().get_block_number().await.context("reading the chain's block number")?;
        if to < from {
            bail!("the chain's node answers at block {to}, behind block {from}, where it was when the operation went out");
        }
        let base = alloy::rpc::types::Filter::new()
            .address(self.dep.entry_point)
            .event_signature(IEntryPoint::UserOperationEvent::SIGNATURE_HASH)
            .topic1(hashes.to_vec());
        let (logs, _) = crate::x402::scan_in_chunks(from, to, |lo, hi| {
            let filter = base.clone().from_block(lo).to_block(hi);
            async move { Ok(self.provider.get_logs(&filter).await?) }
        })
        .await?;
        // the RPC's answer is held to the question asked: the EntryPoint's log, one of these hashes
        let carried = logs.into_iter().find(|l| {
            l.address() == self.dep.entry_point && IEntryPoint::UserOperationEvent::decode_log(&l.inner).is_ok_and(|ev| hashes.contains(&ev.userOpHash))
        });
        // a log of it that names no transaction is no "the chain holds none"
        let tx = carried.map(|l| l.transaction_hash.context("the node's log of the operation names no transaction")).transpose()?;
        Ok((tx, to))
    }

    /// The chain's own receipt of an operation's transaction. It is asked for
    /// again while the node has none: a bundler's node, or the one asked
    /// before, may be a block ahead of the one that answers here.
    pub(crate) async fn receipt_of(&self, tx: B256) -> Result<alloy::rpc::types::TransactionReceipt> {
        ask_again(|| self.provider.get_transaction_receipt(tx), |r| matches!(r, Ok(Some(_))), ASK_AGAIN, ASK_EVERY)
            .await
            .with_context(|| format!("reading the chain's receipt of tx {tx}"))?
            .with_context(|| format!("tx {tx} is said to be in a block, and the chain's node has no receipt of it"))
    }

    /// The gas wallet's next nonce, for a transaction about to be sent from
    /// it (#840). The node is asked twice, for its count in blocks and for its
    /// count with what it holds unmined, and the nonce is given only where the
    /// two agree: then no transaction of the wallet is ahead of the new one,
    /// and one wrong answer cannot put the new one behind a nonce nobody
    /// sent, where a node holds it for as long as it likes. Where they
    /// differ it is said once and asked again, since a transaction of
    /// another command lands in a block or two; past `TX_WAIT_SECS` it is a
    /// refusal, before anything is sent.
    pub(crate) async fn gas_nonce(&self) -> Result<u64> {
        let wallet = self.require_gas_wallet("sending a transaction")?;
        let started = std::time::Instant::now();
        let mut said = false;
        loop {
            // asked of the node as it moves: the wait is for these two to change, and the wallet's
            // next nonce is no fact a decision on the account rests on (#834)
            let live = self.decision.live();
            let in_blocks = live.get_transaction_count(wallet).latest().await.context("the gas wallet's count in blocks")?;
            let with_unmined = live.get_transaction_count(wallet).pending().await.context("the gas wallet's count with what is unmined")?;
            if in_blocks == with_unmined {
                return Ok(in_blocks);
            }
            if started.elapsed() > self.tx_wait {
                bail!(
                    "the gas wallet {wallet} is not settled: the node counts {in_blocks} of its transactions in blocks and \
                     {with_unmined} with those it holds unmined, and the two still differ after {} s (TX_WAIT_SECS). A new \
                     transaction would wait behind what is unmined, so nothing was sent. Wait for it, or replace it: a \
                     transaction of this wallet with nonce {in_blocks} at a higher fee",
                    self.tx_wait.as_secs()
                );
            }
            if !said {
                eprintln!(
                    "gas wallet:     {wallet}: the node counts {in_blocks} of its transactions in blocks and {with_unmined} with \
                     those it holds unmined; waiting for the two to agree, {} s at most (TX_WAIT_SECS)",
                    self.tx_wait.as_secs()
                );
                said = true;
            }
            tokio::time::sleep(ASK_EVERY).await;
        }
    }

    /// The receipt of a transaction this wallet sent with `nonce`, once it is
    /// in a block. Where one node has it and the next has not seen that
    /// block, alloy ends with an empty answer; the receipt is then asked for
    /// again (#783). The wait ends after `TX_WAIT_SECS` with what is still
    /// out ([`NotMined`], #840): a node that took a transaction and does not
    /// mine it answers every request, so no request's limit ends it.
    pub(crate) async fn mined(
        &self,
        pending: alloy::providers::PendingTransactionBuilder<alloy::network::Ethereum>,
        nonce: u64,
    ) -> Result<alloy::rpc::types::TransactionReceipt> {
        use alloy::providers::PendingTransactionError::{TransportError, TxWatcher};
        let tx = *pending.tx_hash();
        let receipt = match pending.with_timeout(Some(self.tx_wait)).get_receipt().await {
            Err(TransportError(alloy::transports::RpcError::NullResp)) => self.receipt_of(tx).await?,
            Err(TxWatcher(alloy::providers::WatchTxError::Timeout)) => {
                return Err(NotMined { tx, wallet: self.gas_wallet.unwrap_or_default(), nonce, waited: self.tx_wait }.into());
            }
            receipt => receipt?,
        };
        // What is read after it is of a block at or after the one it is in (#834), however the
        // receipt came: a node that withheld it at first is the one likely to be behind
        self.decision.included(receipt.block_number.unwrap_or_default());
        Ok(receipt)
    }

    /// How the operation ended in `tx`, by the chain's own receipt of it.
    async fn outcome_of(&self, tx: B256, hashes: &[B256], sender: Address, nonce: U256) -> Result<Outcome> {
        let receipt = self.receipt_of(tx).await?;
        outcome_in(&receipt, self.dep.entry_point, sender, hashes, nonce).with_context(|| {
            format!("the operation is said to be in tx {tx}, and the chain's receipt of it carries no UserOperationEvent of the EntryPoint for it")
        })
    }
}

/// How an operation ended, by the chain's receipt of the transaction that
/// carried it.
struct Outcome {
    /// Which signed form of the operation ran.
    user_op_hash: B256,
    block: u64,
    success: bool,
    /// The operation's own gas: the EntryPoint's `actualGasUsed`.
    gas_used: U256,
    revert_reason: Option<Bytes>,
}

/// The operation's end in `receipt`: the event the EntryPoint itself emitted
/// for one of `hashes` (the signed forms of one operation: one nonce, so at
/// most one ran), this sender and this nonce (AK8-06). A log of another
/// contract in the transaction that copies the event's form is not the
/// EntryPoint's and is passed over.
fn outcome_in(receipt: &alloy::rpc::types::TransactionReceipt, entry_point: Address, sender: Address, hashes: &[B256], nonce: U256) -> Option<Outcome> {
    let mut found = None;
    let mut revert_reason = None;
    for log in receipt.logs().iter().filter(|l| l.address() == entry_point) {
        if let Ok(ev) = IEntryPoint::UserOperationEvent::decode_log(&log.inner) {
            if hashes.contains(&ev.userOpHash) && ev.sender == sender && ev.nonce == nonce {
                found = Some((ev.userOpHash, ev.success, ev.actualGasUsed));
            }
        } else if let Ok(ev) = IEntryPoint::UserOperationRevertReason::decode_log(&log.inner) {
            if hashes.contains(&ev.userOpHash) {
                revert_reason = Some(ev.revertReason.clone());
            }
        }
    }
    let (user_op_hash, success, gas_used) = found?;
    Some(Outcome { user_op_hash, block: receipt.block_number.unwrap_or_default(), success, gas_used, revert_reason })
}

/// An operation's inclusion: its hash, the bundling transaction, its block,
/// and the gas used (the outer transaction's when self-bundled, the
/// operation's actual gas through a bundler).
pub struct Included {
    pub user_op_hash: B256,
    pub nonce: U256,
    pub tx: B256,
    pub block: u64,
    pub gas_used: u64,
}

/// A transaction of the gas wallet that the node took and that no block had
/// when `TX_WAIT_SECS` had passed (#840): it is still out, and the error
/// says all that is needed to find it or to end it.
#[derive(Debug, Clone, Copy)]
pub struct NotMined {
    pub tx: B256,
    pub wallet: Address,
    pub nonce: u64,
    pub waited: Duration,
}

impl std::fmt::Display for NotMined {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "transaction {} was sent and is in no block after {} s (TX_WAIT_SECS): the node holds it and may still mine \
             it. It is of the gas wallet {} and carries nonce {}. Read the chain for that hash before anything new is \
             tried. To end it instead, send a transaction of that wallet with nonce {} at a higher fee (a transfer of \
             nothing to itself will do). Until it is mined or replaced, a command that sends from this wallet waits for it",
            self.tx,
            self.waited.as_secs(),
            self.wallet,
            self.nonce,
            self.nonce
        )
    }
}

impl std::error::Error for NotMined {}

/// An operation that went out, taken by a bundler, given to one that did not
/// answer, or sent in `handleOps`, whose inclusion was not seen: it may still
/// be included. Set as the context of the error, so that a command can tell
/// it from a failure before anything left this machine (`order::not_made`).
#[derive(Debug, Clone, Copy)]
pub struct MayBeIncluded {
    pub user_op_hash: B256,
    pub nonce: U256,
}

impl std::fmt::Display for MayBeIncluded {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "operation {} (EntryPoint nonce {:#x}) went out and was not seen included: it may still be included. \
             Read whether it was before anything new is tried: the EntryPoint's UserOperationEvent for that hash \
             on the chain (a bundler's eth_getUserOperationReceipt names its transaction), or `permission review` \
             for the agent's operations. \
             A retry passes `--nonce {:#x}` (op send, op batch, order call), so that it cannot run twice",
            self.user_op_hash, self.nonce, self.nonce
        )
    }
}

/// A `--nonce` that an included operation used. For a retry this says that the
/// attempt before it ran, so a command does not call its step "not made"
/// (`order::not_made`, #783).
#[derive(Debug, Clone, Copy)]
pub struct NonceUsed {
    pub nonce: U256,
    pub next: U256,
}

impl std::fmt::Display for NonceUsed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "nonce {:#x} is already used: an operation with it was included (next is {:#x}). Nothing was sent now. Where this is a retry, \
             the attempt before it is the one that ran: `permission review` lists the agent's operations",
            self.nonce, self.next
        )
    }
}

impl std::error::Error for NonceUsed {}

/// What goes beside an operation on its way to a phone, where it installs a
/// mandate ([`Session::beside_request`]).
#[derive(Default)]
struct BesideRequest {
    /// The installation number the mandate will get: a hint the phone files
    /// its record under.
    epoch: Option<u32>,
    /// The mandates the operation ends, as installed: for the print here.
    ended: Vec<owner_core::review::MandateRecord>,
    /// Those that could not be read, each with the reason.
    unread: Vec<String>,
}

/// The factory, the account's data and its salt in the call `input` of `to`
/// that creates an account: `to` is the factory itself, or a staker that names it.
fn creation(to: Address, input: &[u8]) -> Option<(Address, Bytes, B256)> {
    IKernelFactory::createAccountCall::abi_decode(input)
        .map(|c| (to, c.data, c.salt))
        .or_else(|_| crate::abi::IFactoryStaker::deployWithFactoryCall::abi_decode(input).map(|c| (c.factory, c.createData, c.salt)))
        .ok()
}

/// The calls Kernel's `initialize` runs from `initConfig`, in the data an account is created with.
fn init_config(data: &[u8]) -> Vec<Bytes> {
    IKernel::initializeCall::abi_decode(data).map(|init| init.initConfig).unwrap_or_default()
}

/// The permission a Kernel validation id names, if it names one.
fn permission_of(vid: alloy::primitives::FixedBytes<21>) -> Option<PermissionId> {
    let id = PermissionId::from_slice(&vid[1..5]);
    (kernel::permission_vid(id) == vid).then_some(id)
}

/// The permissions these calls install, in order, each with its data.
fn permission_installs(calls: &[Bytes]) -> Vec<(PermissionId, Bytes)> {
    calls
        .iter()
        .filter_map(|call| IKernel::installValidationsCall::abi_decode(call).ok())
        .flat_map(|install| install.vIds.into_iter().zip(install.validationData))
        .filter_map(|(vid, data)| Some((permission_of(vid)?, data)))
        .collect()
}

/// The module of the first entry of a permission's data, its policy.
fn first_module(data: &[u8]) -> Option<Address> {
    use alloy::sol_types::SolValue as _;
    Vec::<Bytes>::abi_decode(data).ok()?.first()?.get(2..22).map(Address::from_slice)
}

/// What a removal does about the venues and the paymasters of the mandate
/// it removes (AK8-07 of the eighth audit, #566; #579), which are read from
/// the transaction that installed it: `permission revoke` and `permission
/// rotate` take both as options.
#[derive(Clone, Copy, Default)]
pub struct Unread {
    /// `--from-block`: look for the install in the policy's logs from this
    /// block on, where the RPC does not serve the chain's earlier state.
    pub from_block: Option<u64>,
    /// `--leave-unread-allowances`: where the install cannot be read, go on
    /// with the venues and the paymasters the configs at hand and the
    /// deployments file name. Without it the removal is refused there.
    pub leave: bool,
}

/// What a rotation keeps of the old permission's guardian and pauses (#251),
/// on the owner's word (#838): `permission rotate` takes both as options and
/// refuses without either. What the node shows is held against them
/// (`Session::brakes_of`). Where the policy carries both itself (#846) the
/// words are still asked and still held against the node: they are what the
/// owner expects the new permission to have, and the install's own reading
/// of the old one is what it gets.
#[derive(Clone, Debug, Default)]
pub struct Brakes {
    /// `--guardian`: the address carried over, or none (`--guardian none`).
    /// `None` where the option was not given.
    pub guardian: Option<Option<Address>>,
    /// `--paused`: the modules whose pause is carried over; empty for
    /// `--paused none`. `None` where the option was not given.
    pub paused: Option<Vec<Address>>,
}

impl Brakes {
    /// From the two options as typed: an address or `none`, and addresses
    /// separated by commas or `none`.
    pub fn parse(guardian: Option<&str>, paused: Option<&str>) -> Result<Self> {
        let guardian = match guardian {
            None => None,
            Some("none") => Some(None),
            Some(g) => Some(Some(g.parse().context("--guardian: an address or `none`")?)),
        };
        let paused = match paused {
            None => None,
            Some("none") => Some(Vec::new()),
            Some(list) => Some(
                list.split(',')
                    .map(|m| m.trim().parse().with_context(|| format!("--paused: addresses separated by commas, or `none` ({m:?} is neither)")))
                    .collect::<Result<Vec<Address>>>()?,
            ),
        };
        Ok(Self { guardian, paused })
    }
}

/// The mandate a permission was last installed with, and where: the
/// policy module, the transaction and its block.
pub struct Installed {
    pub policy: Address,
    pub hash: B256,
    pub block: u64,
    pub terms: owner_core::review::MandateTerms,
    /// The blocks whose logs were read for the install event.
    pub scanned: (u64, u64),
}

/// What AgentPolicy asks of a Safe transaction's gas words, said here with
/// the reason: `safeTxGas`, `baseGas` and `gasPrice` (head words 4 to 6 of
/// `execTransaction`) are 0. With a `safeTxGas` the Safe does not revert when
/// its inner call does, and with a `gasPrice` it pays a refund; the policy
/// refuses both in validation, where the agent would see a failed simulation
/// and no reason (#190).
pub fn safe_gas_words_are_zero(exec_transaction: &[u8]) -> Result<()> {
    let word = |i: usize| -> Option<&[u8]> {
        let start = i.checked_mul(32)?.checked_add(4)?;
        exec_transaction.get(start..start.checked_add(32)?)
    };
    for (i, name) in [(4, "safeTxGas"), (5, "baseGas"), (6, "gasPrice")] {
        let w = word(i).context("the Safe transaction's calldata is shorter than execTransaction's ten head words")?;
        if w.iter().any(|b| *b != 0) {
            bail!(
                "the Safe transaction's {name} is not 0: the agent's mandate admits a Safe transaction only with safeTxGas, baseGas and gasPrice of 0 \
                 (with a safeTxGas the Safe goes on when its inner call fails; with a gasPrice it pays a refund). Build the transaction with all three at 0"
            );
        }
    }
    Ok(())
}

/// How often, and how far apart, a chain read made right after an operation
/// is asked again before a refusal is believed (see [`ask_again`]).
pub(crate) const ASK_AGAIN: u32 = 10;
pub(crate) const ASK_EVERY: Duration = Duration::from_secs(3);

/// Asks until `stands` says the answer does, at most `again` more times,
/// `every` apart, and returns the last answer whatever it is.
///
/// For a read made right after an operation was included. An RPC endpoint
/// that spreads requests over several nodes may answer from one that has not
/// seen that block yet: the account then does not vouch for a digest the
/// operation registered, and the answer is a refusal that the next block
/// turns into the true one. Found on Sepolia on 2026-11-26: `order sell`
/// stopped at this, with its order registered and charged.
pub(crate) async fn ask_again<T, F, Fut>(mut ask: F, stands: impl Fn(&T) -> bool, again: u32, every: Duration) -> T
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = T>,
{
    let mut asked: u32 = 0;
    loop {
        let answer = ask().await;
        if stands(&answer) || asked >= again {
            return answer;
        }
        asked = asked.saturating_add(1);
        tokio::time::sleep(every).await;
    }
}

/// A view asked at the block an operation was included in, by `ask`. A node
/// that has not seen that block has no answer for it and is asked again; what
/// the contract itself answers there, a refusal among it, stands (#783).
pub(crate) async fn read_at<T, F, Fut>(ask: F) -> std::result::Result<T, alloy::contract::Error>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = std::result::Result<T, alloy::contract::Error>>,
{
    ask_again(ask, |said| said.as_ref().map_or_else(answered_no, |_| true), ASK_AGAIN, ASK_EVERY).await
}

/// The parts of the env's URLs that can carry a key: each whole URL, and
/// each part of its user, password, path and query long enough to be one,
/// but a test network's id. As the env gives them and as the HTTP client
/// prints them: it drops what stands around a URL and writes some characters
/// as their codes (#780). The longest first, so that a URL goes before its
/// parts.
pub(crate) fn secrets_of<'a>(urls: impl IntoIterator<Item = Option<&'a str>>) -> Vec<String> {
    let mut secrets = Vec::new();
    let forms = urls.into_iter().flatten().flat_map(|url| {
        let url = url.trim();
        [url.to_string(), url.parse::<reqwest::Url>().map(String::from).unwrap_or_default()]
    });
    // an empty text is in every other
    for url in forms.filter(|url| !url.is_empty()) {
        let url = url.as_str();
        secrets.push(url.to_string());
        let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
        let (authority, tail) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
        let user = authority.rsplit_once('@').map_or("", |(user, _)| user);
        let parts = user.split(':').chain(tail.split(['/', '?', '&', '=', '#', ';']));
        let names_a_network = |p: &str| p.parse().is_ok_and(is_test_network);
        secrets.extend(parts.filter(|p| p.len() >= 6 && !names_a_network(p)).map(str::to_string));
    }
    secrets.sort_by_key(|s| std::cmp::Reverse(s.len()));
    secrets.dedup();
    secrets
}

/// `text` with each of `secrets` replaced. An HTTP client's error can carry
/// the request's URL, and an RPC or bundler URL can carry a key: this goes
/// between such a text and whoever it is handed on to, a model's provider
/// through a tool's result or a bookkeeper through the payments' record.
pub(crate) fn redact(secrets: &[String], text: &str) -> String {
    secrets.iter().fold(text.to_string(), |out, secret| out.replace(secret.as_str(), "<redacted>"))
}

#[cfg(test)]
mod tests {
    /// #680: one rule for a tool's result and for the record of payments.
    #[test]
    fn a_nodes_url_and_its_parts_that_can_be_a_key_are_taken_out_of_a_text() {
        let node = "https://user:passw0rd@node.example/v2/0123456789abcdef?project=QUERY42&x=1&k=sixsix&f=fives";
        let secrets = super::secrets_of([Some(node), None, Some("http://127.0.0.1:4337/rpc/bundlerkey1")]);
        let redact = |text: &str| super::redact(&secrets, text);
        // the whole URL goes first, so that no part of it is left standing beside a mark
        assert_eq!(redact(&format!("error sending request for url ({node}): timed out")), "error sending request for url (<redacted>): timed out");
        // a part alone, as a provider's own error names it: the path's, the password, the query's, the second URL's
        assert_eq!(redact("invalid key 0123456789abcdef"), "invalid key <redacted>");
        assert_eq!(redact("passw0rd, QUERY42 and bundlerkey1"), "<redacted>, <redacted> and <redacted>");
        // a part under six characters is no key, and neither is a host: an error may name where it went
        let plain = "v2 of node.example as user, x=1, f=fives, rpc at 127.0.0.1:4337";
        assert_eq!(redact(plain), plain);
        assert_eq!(redact("sixsix is six characters long, fives five"), "<redacted> is six characters long, fives five");
        // no URL, nothing to take out; and an empty one is no URL
        assert_eq!(super::redact(&super::secrets_of([None, None]), node), node);
        assert_eq!(super::redact(&super::secrets_of([Some(""), Some(" \n")]), node), node);
        // a variable that holds spaces alone names nothing: the lines of a text stay as they are
        assert_eq!(super::redact(&super::secrets_of([Some(" \n")]), "one line \nand another"), "one line \nand another");
    }

    /// #780: the HTTP client prints a URL as it parsed it, and not as the env gave it.
    #[test]
    fn a_key_is_taken_out_of_a_url_the_client_wrote_anew() {
        for given in ["https://node.example/v2/0123456789abcdef\n", " https://node.example/v2/0123456789abcdef", "HTTPS://Node.Example/v2/0123456789abcdef"] {
            let printed = given.parse::<reqwest::Url>().unwrap();
            let said = super::redact(&super::secrets_of([Some(given)]), &format!("error sending request for url ({printed}): the key 0123456789abcdef"));
            assert_eq!(said, "error sending request for url (<redacted>): the key <redacted>", "{given:?}");
        }
        // a character the client writes as its code, and the same key as the provider names it
        let odd = "https://node.example/v2/0123\"456?key=abc def";
        let secrets = super::secrets_of([Some(odd)]);
        assert_eq!(super::redact(&secrets, "at 0123%22456 with abc%20def"), "at <redacted> with <redacted>");
        assert_eq!(super::redact(&secrets, "at 0123\"456 with abc def"), "at <redacted> with <redacted>");
        // a test network's id in a bundler's URL is no key; another number is
        let bundler = super::secrets_of([Some("https://bundler.example/v2/421614/rpc?apikey=1234567890&chain=11155111")]);
        let said = "chain: 421614 (Arbitrum Sepolia), eip155:11155111, 1234567890";
        assert_eq!(super::redact(&bundler, said), "chain: 421614 (Arbitrum Sepolia), eip155:11155111, <redacted>");
    }

    #[test]
    fn an_rpc_on_this_machine_is_named_by_host_and_port_only() {
        let at = |u: &str| on_this_machine(&u.parse().unwrap());
        assert_eq!(at("http://127.0.0.1:8545").as_deref(), Some("127.0.0.1:8545"));
        assert_eq!(at("http://LOCALHOST:8545/").as_deref(), Some("localhost:8545"));
        assert_eq!(at("http://[::1]:8545").as_deref(), Some("[::1]:8545"));
        // the unspecified address is this machine too
        assert_eq!(at("http://0.0.0.0:8545").as_deref(), Some("0.0.0.0:8545"));
        assert_eq!(at("http://[::]:8545").as_deref(), Some("[::]:8545"));
        // the default port is said; a key in the path or the query is not
        assert_eq!(at("http://localhost/v2/a-key?token=secret").as_deref(), Some("localhost:80"));
        // any other host is not on this machine, whatever it is called
        for u in ["https://sepolia.base.org", "http://10.0.0.5:8545", "http://192.168.1.2:8545", "https://localhost.example.org/key", "http://127.0.0.1.example.org"] {
            assert_eq!(at(u), None, "{u}");
        }
    }

    #[test]
    fn a_nodes_client_is_kept_to_what_a_line_can_carry() {
        assert_eq!(node_client("anvil/v1.10.0").as_deref(), Some("anvil/v1.10.0"));
        assert_eq!(node_client("Geth/v1.16.1-stable/linux-amd64/go1.24.4").as_deref(), Some("Geth/v1.16.1-stable/linux-amd64/go1.24.4"));
        // a line break, a control character and anything outside ASCII are dropped: one line stays one line
        assert_eq!(node_client("reth\nchain: 1\u{1b}[2J\u{202e}").as_deref(), Some("rethchain: 1[2J"));
        assert_eq!(node_client(&"x".repeat(200)).map(|v| v.len()), Some(80));
        assert_eq!(node_client(" \n\t"), None);
        assert_eq!(node_client(""), None);
    }

    use super::*;

    /// #251: a native face only as the chain's own (Arc testnet's USDC at 6
    /// decimals); none on a chain without one; any on the local test chain.
    #[test]
    fn a_native_face_is_the_chains_own() {
        let usdc = alloy::primitives::address!("3600000000000000000000000000000000000000");
        assert!(native_face_for_chain(5042002, (usdc, 6)).is_ok());
        let other = native_face_for_chain(5042002, (Address::repeat_byte(1), 6)).unwrap_err().to_string();
        assert!(other.contains("is 0x3600000000000000000000000000000000000000 with 6 decimals"), "{other}");
        assert!(native_face_for_chain(5042002, (usdc, 18)).is_err());
        let base = native_face_for_chain(84532, (usdc, 6)).unwrap_err().to_string();
        assert!(base.contains("has no ERC-20 face"), "{base}");
        assert!(native_face_for_chain(31337, (Address::repeat_byte(1), 6)).is_ok());
    }

    /// `op batch`: each allowance opens the batch and is taken back at its
    /// end, in the reverse order; the calls run between, as given.
    #[test]
    fn a_batchs_allowances_wrap_its_calls() {
        let (token, other) = ("0x00000000000000000000000000000000000000a1", "0x00000000000000000000000000000000000000a2");
        let (pool, vault) = ("0x00000000000000000000000000000000000000b1", "0x00000000000000000000000000000000000000b2");
        let approve = |spender: &str, amount: u64| -> Bytes {
            let mut data = vec![0x09, 0x5e, 0xa7, 0xb3];
            data.extend_from_slice(B256::left_padding_from(spender.parse::<Address>().unwrap().as_slice()).as_slice());
            data.extend_from_slice(&U256::from(amount).to_be_bytes::<32>());
            data.into()
        };
        let batch = batch_calls(
            &[format!("{pool}:0:0xf7a73840"), format!("{vault}:7:0x")],
            &[format!("{token}:{pool}:100"), format!("{other}:{vault}:5")],
        )
        .unwrap();
        let at = |a: &str| a.parse::<Address>().unwrap();
        assert_eq!(
            batch,
            vec![
                (at(token), U256::ZERO, approve(pool, 100)),
                (at(other), U256::ZERO, approve(vault, 5)),
                (at(pool), U256::ZERO, Bytes::from(vec![0xf7, 0xa7, 0x38, 0x40])),
                (at(vault), U256::from(7u8), Bytes::new()),
                (at(other), U256::ZERO, approve(vault, 0)),
                (at(token), U256::ZERO, approve(pool, 0)),
            ]
        );
        // calls alone, and an allowance alone (opened and closed, nothing between)
        assert_eq!(batch_calls(&[format!("{pool}:0:0x")], &[]).unwrap().len(), 1);
        assert_eq!(batch_calls(&[], &[format!("{token}:{pool}:1")]).unwrap().len(), 2);
        // what is not three parts, not an address, not a number, not hex; an allowance of zero
        for (calls, allowances) in [
            (vec![format!("{pool}:0x")], vec![]),
            (vec![format!("{pool}:0:0x:1")], vec![]),
            (vec!["0x12:0:0x".to_string()], vec![]),
            (vec![format!("{pool}:much:0x")], vec![]),
            (vec![format!("{pool}:0:0xzz")], vec![]),
            (vec![], vec![format!("{token}:{pool}")]),
            (vec![], vec![format!("{token}:{pool}:0")]),
            (vec![], vec![format!("{token}:nobody:1")]),
        ] {
            assert!(batch_calls(&calls, &allowances).is_err(), "{calls:?} {allowances:?}");
        }
    }

    /// A read made right after an operation is asked again while it refuses:
    /// the answer that stands is returned as soon as it comes, a refusal that
    /// stays is returned after the last try, and an answer that stands at
    /// once is asked once.
    #[tokio::test]
    async fn a_refusal_is_asked_again_until_the_answer_stands() {
        let asks = |answers: &'static [u8]| {
            let n = std::cell::Cell::new(0usize);
            async move {
                let got = ask_again(
                    || {
                        let i = n.get();
                        n.set(i + 1);
                        async move { answers[i.min(answers.len() - 1)] }
                    },
                    |a| *a == 1,
                    3,
                    Duration::ZERO,
                )
                .await;
                (got, n.get())
            }
        };
        // the node is two answers behind, then has the block
        assert_eq!(asks(&[0, 0, 1]).await, (1, 3));
        // it has it at once: asked once
        assert_eq!(asks(&[1]).await, (1, 1));
        // it never does: asked once and three more times, and the refusal is the answer
        assert_eq!(asks(&[0]).await, (0, 4));
    }

    /// #190: a Safe transaction for the agent has its three gas words at 0,
    /// and the CLI says which one is not.
    #[test]
    fn a_safe_transactions_gas_words_are_zero() {
        let exec = |words: [(usize, u8); 1]| -> Vec<u8> {
            let mut d = vec![0u8; 4 + 32 * 10];
            d[..4].copy_from_slice(&[0x6a, 0x76, 0x12, 0x02]);
            for (word, byte) in words {
                d[4 + 32 * word + 31] = byte;
            }
            d
        };
        safe_gas_words_are_zero(&exec([(4, 0)])).unwrap();
        // another word may be anything
        safe_gas_words_are_zero(&exec([(1, 7)])).unwrap();
        for (word, name) in [(4, "safeTxGas"), (5, "baseGas"), (6, "gasPrice")] {
            let said = safe_gas_words_are_zero(&exec([(word, 1)])).unwrap_err().to_string();
            assert!(said.contains(&format!("{name} is not 0")), "{said}");
        }
        // a high byte counts too
        let mut d = exec([(4, 0)]);
        d[4 + 32 * 4] = 0x80;
        assert!(safe_gas_words_are_zero(&d).is_err());
        assert!(safe_gas_words_are_zero(&exec([(4, 0)])[..200]).unwrap_err().to_string().contains("shorter"));
    }

    /// A margin on a gas figure is refused, not wrapped, when the product
    /// does not fit: a wrapped limit would be a small one, and signed.
    #[test]
    fn a_gas_margin_does_not_wrap() {
        assert_eq!(with_margin(100_000, 13).unwrap(), 130_000);
        assert_eq!(with_margin(u128::MAX / 12, 12).unwrap(), u128::MAX / 12 / 10 * 12 + (u128::MAX / 12 % 10 * 12) / 10);
        assert!(with_margin(u128::MAX / 12 + 1, 12).is_err());
    }

    const DEPLOYMENTS: &str = r#"{
        "chainId": 84532,
        "entryPoint": "0x0000000071727De22E5E9d8BAf0edAc6f37da032",
        "kernel": "0xd6CEDDe84be40893d153Be9d467CD6aD37875b28",
        "kernelFactory": "0x2577507b78c2008Ff367261CB6285d44ba5eF2E9",
        "p256Validator": "0x0000000000000000000000000000000000000001",
        "p256Signer": "0x0000000000000000000000000000000000000002",
        "agentPolicy": "0x0000000000000000000000000000000000000003",
        "demoCounter": "0x0000000000000000000000000000000000000004"
    }"#;

    /// A valid P-256 point (the key of `vector`'s test scalar is not needed:
    /// any on-curve coordinates do).
    const X: &str = "0x6b17d1f2e12c4247f8bce6e563a440f277037d812deb33a0f4a13945d898c296";
    const Y: &str = "0x4fe342e2fe1a7f9b8ee7eb4a7c0f9e162bce33576b315ececbb6406837bf51f5";

    fn config(owner: &str, extra: &str) -> AgentConfig {
        serde_json::from_str(&format!(
            r#"{{
                "deployments": "unused.json",
                "owner": {owner},
                "agent": {{"tpm": "0x81010012"}},
                "permissionId": "0x74727333",
                "agentPublicKey": {{"x": "{X}", "y": "{Y}"}},
                {extra}
                "policy": {{"allow": [], "maxValuePerOp": "0", "budget": "0", "validUntil": 1}}
            }}"#
        ))
        .unwrap()
    }

    #[test]
    fn the_pre_verification_factor_is_a_whole_number_from_1_to_the_maximum() {
        use crate::agent::MAX_PRE_VERIFICATION_FACTOR as MAX;
        let owner = r#"{"tpm": "0x81010010"}"#;
        assert_eq!(config(owner, "").pre_verification_factor().unwrap(), 1);
        for ok in [1, 5, MAX] {
            let cfg = config(owner, &format!(r#""bundlerPreVerificationFactor": {ok},"#));
            assert_eq!(cfg.pre_verification_factor().unwrap(), u128::from(ok));
        }
        for bad in [0, MAX + 1, u64::MAX] {
            let refused =
                config(owner, &format!(r#""bundlerPreVerificationFactor": {bad},"#)).pre_verification_factor().unwrap_err();
            assert!(refused.to_string().contains(&format!("is {bad}: it is a whole number from 1 to {MAX}")), "{refused}");
        }
        // a fraction, a negative number and a string are not the field's type
        for not_a_number in ["1.5", "-1", r#""2""#] {
            let text = format!(
                r#"{{"deployments": "d.json", "owner": {owner}, "agent": {owner}, "permissionId": "0x74727333",
                    "bundlerPreVerificationFactor": {not_a_number},
                    "policy": {{"allow": [], "maxValuePerOp": "0", "budget": "0", "validUntil": 1}}}}"#
            );
            assert!(serde_json::from_str::<AgentConfig>(&text).is_err(), "{not_a_number}");
        }
    }

    #[test]
    fn the_bundler_fee_floor_is_a_whole_number_of_wei_up_to_1000_gwei() {
        use crate::agent::MAX_BUNDLER_FEE_FLOOR_WEI as MAX;
        let owner = r#"{"tpm": "0x81010010"}"#;
        assert_eq!(config(owner, "").bundler_fee_floor().unwrap(), 0);
        for ok in [1, 2_000_000_000, MAX] {
            let cfg = config(owner, &format!(r#""bundlerFeeFloorWei": {ok},"#));
            assert_eq!(cfg.bundler_fee_floor().unwrap(), u128::from(ok));
        }
        for bad in [0, MAX + 1, u64::MAX] {
            let refused = config(owner, &format!(r#""bundlerFeeFloorWei": {bad},"#)).bundler_fee_floor().unwrap_err();
            assert!(refused.to_string().contains(&format!("is {bad}: it is a whole number of wei per gas from 1 to {MAX}")), "{refused}");
        }
    }

    /// The agent session's key material never opens the owner key. The owner
    /// here is a software key, which `open_signer` refuses outright for the
    /// owner role in a normal build — so success proves it was not opened.
    /// The owner's public key is a key of its own: the agent's written as the
    /// owner's is refused where the account is derived (#647).
    #[test]
    fn agent_session_never_opens_the_owner_key() {
        let dep: Deployments = serde_json::from_str(DEPLOYMENTS).unwrap();
        let owner = r#"{"software": "0x0000000000000000000000000000000000000000000000000000000000000001"}"#;
        let mut two = [0u8; 32];
        two[31] = 2;
        let point = p256::ecdsa::SigningKey::from_bytes(&two.into()).unwrap().verifying_key().to_sec1_point(false);
        let (ox, oy) = (format!("0x{}", hex::encode(point.x().unwrap())), format!("0x{}", hex::encode(point.y().unwrap())));
        let cfg = config(owner, &format!(r#""ownerPublicKey": {{"x": "{ox}", "y": "{oy}"}},"#));
        let none = std::collections::HashMap::new();
        let (_, init_data) = account_material(&cfg, &dep, &none, &kernel::Trading::default(), &[], None, None).unwrap();
        assert!(init_data.is_some(), "the owner's public key from the config derives initData");
        assert_eq!(open_signer(&cfg.owner, Role::Owner).is_err(), !cfg!(feature = "insecure-software-keys"));

        // #647: the agent's key (`config` writes it as `agentPublicKey`) pasted as the owner's
        let cfg = config(owner, &format!(r#""ownerPublicKey": {{"x": "{X}", "y": "{Y}"}},"#));
        let refused = account_material(&cfg, &dep, &none, &kernel::Trading::default(), &[], None, None).unwrap_err().to_string();
        assert!(refused.contains("ownerPublicKey is the agent's key"), "{refused}");

        // without the owner's public key there is simply no initData — not a
        // fallback to opening the owner's key
        let cfg = config(owner, "");
        let (_, init_data) = account_material(&cfg, &dep, &none, &kernel::Trading::default(), &[], None, None).unwrap();
        assert!(init_data.is_none());
    }

    #[test]
    fn software_keys_are_refused() {
        let key = r#"{"software": "0x0000000000000000000000000000000000000000000000000000000000000001"}"#;
        let spec: crate::agent::KeySpec = serde_json::from_str(key).unwrap();
        for role in [Role::Owner, Role::Recovery, Role::Agent] {
            assert_eq!(
                open_signer(&spec, role).is_ok(),
                cfg!(feature = "insecure-software-keys"),
                "{role:?}: only in a test build that opted in"
            );
        }
    }

    #[test]
    fn repository_configs_parse_and_typos_are_rejected() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for name in ["agent.base-sepolia.json", "agent.tropic01.base-sepolia.json", "agent.window-demo.base-sepolia.json"] {
            AgentConfig::load(&dir.join(name)).unwrap_or_else(|e| panic!("{name}: {e:#}"));
        }
        let typo = std::fs::read_to_string(dir.join("agent.window-demo.base-sepolia.json"))
            .unwrap()
            .replace("\"validAfter\"", "\"validafter\"");
        assert!(serde_json::from_str::<AgentConfig>(&typo).is_err(), "a misspelled field must be an error");
    }

    /// The tracked configs name the current instances: an allow-list target
    /// that its deployments file keeps as superseded is a config a redeploy
    /// left behind (docs/REDEPLOY.md).
    #[test]
    fn repository_configs_target_no_superseded_instance() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let names = [
            "agentPolicy", "p256Validator", "p256RecoveryValidator", "timelockedP256RecoveryValidator", "p256Signer", "safeNonceAssert", "whitelistPaymaster",
            "demoCounter", "cowSwapDecoder",
            "oneInchLimitOrderDecoder", "seaportBidDecoder",
        ];
        let mut checked = 0;
        for name in ["agent.base-sepolia.json", "agent.enclave.base-sepolia.json", "agent.tropic01.base-sepolia.json", "agent.window-demo.base-sepolia.json", "agent.x402.base-sepolia.json"] {
            let cfg: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir.join(name)).unwrap()).unwrap();
            let path = dir.join(cfg["deployments"].as_str().unwrap());
            let dep: Deployments = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
            let old: Vec<Address> = names.iter().flat_map(|n| dep.superseded(n)).collect();
            assert!(!old.is_empty(), "{name}: the file keeps earlier instances");
            for entry in cfg["policy"]["allow"].as_array().unwrap() {
                let target: Address = entry["target"].as_str().unwrap().parse().unwrap();
                assert!(!old.contains(&target), "{name}: {target} is superseded in {}", path.display());
                checked += 1;
            }
        }
        assert!(checked > 0);
    }

    #[test]
    fn protected_tpm_key_parses() {
        let spec: crate::agent::KeySpec =
            serde_json::from_str(r#"{"tpm": {"handle": "0x81010013", "authFile": "/etc/tpm_sign/owner.auth"}}"#).unwrap();
        assert!(matches!(
            spec,
            crate::agent::KeySpec::Tpm(crate::agent::TpmKey::Protected { ref auth_file, .. })
                if auth_file.to_str() == Some("/etc/tpm_sign/owner.auth")
        ));
    }

    /// #154: `pcrs` with `authFile` used to load as a sealed key, the auth
    /// file unread; it is refused now, as is any other unknown field, and the
    /// three forms still load.
    #[test]
    fn tpm_key_with_pcrs_and_auth_file_is_refused() {
        use crate::agent::{KeySpec, TpmKey};
        let parse = |s: &str| serde_json::from_str::<KeySpec>(s);
        assert!(matches!(parse(r#"{"tpm": "0x81010010"}"#).unwrap(), KeySpec::Tpm(TpmKey::Handle(_))));
        assert!(matches!(
            parse(r#"{"tpm": {"handle": "0x81010011", "pcrs": [0, 2, 4, 7]}}"#).unwrap(),
            KeySpec::Tpm(TpmKey::Sealed { .. })
        ));
        assert!(matches!(
            parse(r#"{"tpm": {"handle": "0x81010013", "authFile": "/etc/tpm_sign/owner.auth"}}"#).unwrap(),
            KeySpec::Tpm(TpmKey::Protected { .. })
        ));
        for bad in [
            r#"{"tpm": {"handle": "0x81010013", "pcrs": [0, 2, 4, 7], "authFile": "/etc/tpm_sign/owner.auth"}}"#,
            r#"{"tpm": {"handle": "0x81010013", "pcrs": [], "authFile": "/etc/tpm_sign/owner.auth"}}"#,
            r#"{"tpm": {"handle": "0x81010011", "pcrs": [7], "comment": "x"}}"#,
        ] {
            let refused = parse(bad).unwrap_err().to_string();
            assert!(refused.contains("pcrs and authFile do not combine"), "{bad}: {refused}");
        }
    }
}

#[cfg(test)]
mod forbidden_target_tests {
    use super::*;

    fn deployments() -> Deployments {
        serde_json::from_value(serde_json::json!({
            "chainId": 31337,
            "entryPoint": "0x0000000071727De22E5E9d8BAf0edAc6f37da032",
            "kernel": "0x1000000000000000000000000000000000000001",
            "kernelFactory": "0x1000000000000000000000000000000000000002",
            "p256Validator": "0x1000000000000000000000000000000000000003",
            "p256Signer": "0x1000000000000000000000000000000000000004",
            "agentPolicy": "0x1000000000000000000000000000000000000005",
            "demoCounter": "0x1000000000000000000000000000000000000006",
            "p256RecoveryValidator": "0x1000000000000000000000000000000000000007",
            "p256ValidatorV1": "0x1000000000000000000000000000000000000008",
            "p256ValidatorV2": "0x1000000000000000000000000000000000000009",
            "p256RecoveryValidatorV2": "0x100000000000000000000000000000000000000a",
            "timelockedP256RecoveryValidator": "0x100000000000000000000000000000000000000f",
            "timelockedP256RecoveryValidatorV1": "0x1000000000000000000000000000000000000010",
            "p256SignerV2": "0x100000000000000000000000000000000000000b",
            "agentPolicyV9": "0x100000000000000000000000000000000000000c",
            "kernelFactoryStaker": "0x100000000000000000000000000000000000000d",
            "kernelFactoryStakerV1": "0x100000000000000000000000000000000000000e",
            "solc": "0.8.38",
            "viaIR": true
        }))
        .unwrap()
    }

    /// The hybrid experiment's signer holds an agent's two keys: where the
    /// deployments file names one, of either scheme, no mandate may name it
    /// as a target (#374).
    #[cfg(feature = "hybrid-experimental")]
    #[test]
    fn the_hybrid_signer_is_no_target_of_a_mandate() {
        let account = "0x00000000000000000000000000000000000Acc01".to_lowercase().parse::<Address>().unwrap();
        let any = [0xd0, 0x9d, 0xe0, 0x8a];
        for (name, hybrid) in [
            ("hybridSignerLeanSphincs", "0x1000000000000000000000000000000000000b1d"),
            ("hybridSignerMlDsa65", "0x1000000000000000000000000000000000000b1e"),
        ] {
            let hybrid = hybrid.parse::<Address>().unwrap();
            // a file that does not name it: an address like any other
            assert!(forbidden_target(&deployments(), account, hybrid, any).is_none(), "{name}");
            let mut dep = deployments();
            dep.other.insert(name.into(), serde_json::json!(hybrid.to_string()));
            let why = forbidden_target(&dep, account, hybrid, any).expect(name);
            assert!(why.contains("the hybrid permission signer"), "{name}: {why}");
        }
    }

    /// What a redeploy keeps as `<name>V<n>` is read by its name, every
    /// version of it, and a versioned key that holds no address is refused.
    #[test]
    fn earlier_instances_are_read_by_their_versioned_names() {
        let dep = deployments();
        let at = |s: &str| s.parse::<Address>().unwrap();
        assert_eq!(
            dep.superseded("p256Validator"),
            vec![at("0x1000000000000000000000000000000000000008"), at("0x1000000000000000000000000000000000000009")]
        );
        assert_eq!(dep.superseded("p256RecoveryValidator"), vec![at("0x100000000000000000000000000000000000000a")]);
        assert_eq!(dep.superseded("p256Signer"), vec![at("0x100000000000000000000000000000000000000b")]);
        assert!(dep.superseded("demoCounter").is_empty() && dep.superseded("solc").is_empty());
        dep.check_superseded().unwrap();
        // what is no `<name>V<n>` is not read as one, whatever it holds
        for not_versioned in ["p256ValidatorV", "p256ValidatorV01", "V1", "evmVersion"] {
            let mut d = deployments();
            d.other.insert(not_versioned.into(), serde_json::json!("not an address"));
            d.check_superseded().unwrap();
            assert_eq!(d.superseded("p256Validator").len(), 2, "{not_versioned}");
        }
        let mut d = deployments();
        d.other.insert("p256ValidatorV3".into(), serde_json::json!("not an address"));
        assert!(d.check_superseded().unwrap_err().to_string().contains("p256ValidatorV3 is not an address"));
        // the newest first is by the number, not by the text: V10, then V3, then the file's V2 (#812)
        let mut d = deployments();
        d.other.insert("p256RecoveryValidatorV10".into(), serde_json::json!("0x100000000000000000000000000000000000001a"));
        d.other.insert("p256RecoveryValidatorV3".into(), serde_json::json!("0x100000000000000000000000000000000000002a"));
        assert_eq!(
            d.superseded_newest_first("p256RecoveryValidator"),
            vec![at("0x100000000000000000000000000000000000001a"), at("0x100000000000000000000000000000000000002a"), at("0x100000000000000000000000000000000000000a")]
        );
        assert!(d.superseded_newest_first("solc").is_empty());
    }

    #[test]
    fn the_agent_never_targets_its_own_account_or_the_modules() {
        use crate::abi::IAgentPolicyRefunds::venueReclaimCall;
        use crate::abi::IAgentPolicyTrading::orderRegisterCall;
        use crate::abi::IAgentPolicyX402::{x402AuthorizeCall, x402ReclaimCall};
        let dep = deployments();
        let account: Address = "0x2000000000000000000000000000000000000001".parse().unwrap();
        let any = [0x12, 0x34, 0x56, 0x78];
        assert!(forbidden_target(&dep, account, account, any).unwrap().contains("the account itself"));
        assert!(forbidden_target(&dep, account, dep.entry_point, any).unwrap().contains("EntryPoint"));
        assert!(forbidden_target(&dep, account, dep.p256_validator, any).unwrap().contains("root validator"));
        // every earlier validator, recovery validator and signer: accounts and permissions not moved yet use them;
        // and a staker the file replaced (ZeroDev's on Arc testnet), refused as the current one is
        for earlier in ["p256Validator", "p256RecoveryValidator", "timelockedP256RecoveryValidator", "p256Signer", "kernelFactoryStaker"] {
            let all = dep.superseded(earlier);
            assert!(!all.is_empty(), "{earlier}");
            for a in all {
                assert!(forbidden_target(&dep, account, a, any).unwrap().contains("earlier"), "{earlier} {a}");
            }
        }
        // an earlier policy is no module of the account's keys
        assert!(forbidden_target(&dep, account, dep.superseded("agentPolicy")[0], any).is_none());
        assert!(forbidden_target(&dep, account, dep.p256_recovery_validator.unwrap(), any).is_some());
        assert!(forbidden_target(&dep, account, dep.timelocked_recovery_validator.unwrap(), any).unwrap().contains("with a delay"));
        assert!(forbidden_target(&dep, account, dep.p256_signer, any).is_some());
        assert!(forbidden_target(&dep, account, dep.kernel, any).is_some());
        assert!(forbidden_target(&dep, account, dep.kernel_factory, any).is_some());
        assert!(forbidden_target(&dep, account, dep.kernel_factory_staker.unwrap(), any).unwrap().contains("staker"));
        // the policy: only the four entry points an account calls
        assert!(forbidden_target(&dep, account, dep.agent_policy, any).is_some());
        for own in [x402AuthorizeCall::SELECTOR, x402ReclaimCall::SELECTOR, orderRegisterCall::SELECTOR, venueReclaimCall::SELECTOR] {
            assert!(forbidden_target(&dep, account, dep.agent_policy, own).is_none(), "{own:02x?}");
        }
        // an ordinary contract is fine, but not a module's install hooks on it
        assert!(forbidden_target(&dep, account, dep.demo_counter, any).is_none());
        assert!(forbidden_target(&dep, account, dep.demo_counter, MODULE_ON_INSTALL).unwrap().contains("install hook"));
        assert!(forbidden_target(&dep, account, dep.demo_counter, MODULE_ON_UNINSTALL).unwrap().contains("install hook"));
    }

    #[test]
    fn the_agent_never_targets_a_place_of_its_venues() {
        let at = |n: u8| Address::repeat_byte(n);
        let (decoder, settlement, relayer) = (at(0xd0), at(0x5e), at(0x4e));
        let venues = std::collections::HashMap::from([(
            decoder,
            VenueOnChain { code_hash: B256::ZERO, place: settlement, spender: relayer, domain: B256::ZERO },
        )]);
        assert!(venue_target(&venues, settlement).unwrap().contains("could sign any order"));
        assert!(venue_target(&venues, decoder).unwrap().contains("could sign any order"));
        // the spender holds the allowance (issue #149)
        assert!(venue_target(&venues, relayer).unwrap().contains("holds the owner's allowance"));
        assert!(venue_target(&venues, at(0xc0)).is_none());
    }
}

/// The hash of a transaction that did what it was sent for, or the refusal:
/// a receipt says the transaction was included, not that it ran. One that
/// was included and reverted changed nothing but the gas wallet's balance
/// (its gas estimate passed and its execution did not: a gas rule the node's
/// estimate does not follow, a state that changed in between).
pub(crate) fn done(what: &str, receipt: &alloy::rpc::types::TransactionReceipt) -> Result<B256> {
    if !receipt.status() {
        bail!(
            "{what}: transaction {} was included{} and reverted: nothing was done, and its gas is spent",
            receipt.transaction_hash,
            receipt.block_number.map(|n| format!(" in block {n}")).unwrap_or_default()
        );
    }
    Ok(receipt.transaction_hash)
}

/// `gas` with a margin, as tenths: 13 gives 130%. Refused, not wrapped, when
/// the product does not fit.
fn with_margin(gas: u128, tenths: u128) -> Result<u128> {
    Ok(gas.checked_mul(tenths).context("a gas figure too large to add a margin to")? / 10)
}

/// `approve(spender, amount)` on `token`, as a call of the account.
fn approve_call(token: Address, spender: Address, amount: U256) -> (Address, U256, Bytes) {
    use alloy::sol_types::SolValue;
    (token, U256::ZERO, Bytes::from([&[0x09u8, 0x5e, 0xa7, 0xb3][..], &(spender, amount).abi_encode()].concat()))
}
