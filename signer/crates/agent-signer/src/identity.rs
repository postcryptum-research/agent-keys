//! ERC-8004 (Trustless Agents, a draft): the account in the identity
//! registry (#672). The owner's steps: the account registers itself, so that
//! it owns its agent's token and is the token's `agentWallet` from the first
//! transaction; it sets the token's URI; and for a token held elsewhere the
//! owner's key signs the binding that names this account as the agent's
//! wallet. The registration file names the mandate beside the standard's
//! fields, so that a counterparty reads it from the chain (`permission
//! read`, #671). And the agent's own step in the reputation registry: what
//! it says of another agent it paid by x402, with the payment as the proof.
//!
//! The registries are another project's contracts, behind proxies that
//! project can point elsewhere (`docs/THIRD_PARTIES.md`): each command says
//! whether the code it finds there is the code this build read.

use alloy::network::TransactionBuilder;
use alloy::primitives::{b256, keccak256, Address, Bytes, B256, U256};
use alloy::providers::{DynProvider, Provider};
use alloy::rpc::types::TransactionRequest;
use alloy::sol_types::{sol_data, SolCall, SolEvent, SolType, SolValue};
use anyhow::{bail, Context, Result};
use base64::Engine;
use serde_json::{json, Value};

use crate::abi::{IErc1271, IIdentityRegistry, IReputationFeedback, IReputationRegistry};
use crate::agent::{json_once, open_signer, KeySpec, Role};
use crate::chain::{read_at, Session};
use crate::kernel::PermissionId;
use crate::payments::State;

/// The identity registry on the test networks where it was compared with the
/// code this build read: Base Sepolia, Sepolia, Arbitrum Sepolia, BNB Smart
/// Chain testnet and Arc testnet hold it at one address.
const KNOWN_REGISTRY: (Address, [u64; 5]) =
    (alloy::primitives::address!("8004A818BFB912233c491871b3d84c89A494BD9e"), [84532, 11155111, 421614, 97, 5042002]);
/// The code hash of `IdentityRegistryUpgradeable` 2.0.0, the implementation
/// behind the registry's proxy that this build read (its verified source on
/// Base Sepolia; `tests/fixtures/erc8004-code.json` holds the code).
pub(crate) const IDENTITY_REGISTRY: ReadCode = ReadCode {
    at: KNOWN_REGISTRY.0,
    code: b256!("a5f9624ea85e45b3f4b8558581f03bfb3e6cefab278d7bf0500ec9bd065dc16f"),
    name: "IdentityRegistryUpgradeable 2.0.0",
};
/// The reputation registry beside it: at one address on the same networks,
/// and its code, `ReputationRegistryUpgradeable` 2.0.0, read the same way.
const KNOWN_REPUTATION: Address = alloy::primitives::address!("8004B663056A597Dffe9eCcC1965A193B7388713");
const REPUTATION_REGISTRY: ReadCode = ReadCode {
    at: KNOWN_REPUTATION,
    code: b256!("38602de97f1bd86f0a4729f7f3c0a78b1d27892e6eb581272cce5504a68fd00b"),
    name: "ReputationRegistryUpgradeable 2.0.0",
};
/// The reputation registry's event of a feedback: its first topic is this
/// signature's hash, then the agent's id and the address that spoke, and
/// its data is the eight fields that are not indexed.
const NEW_FEEDBACK: &str = "NewFeedback(uint256,address,uint64,int128,uint8,string,string,string,string,string,bytes32)";
/// Those eight: the feedback's index, the value, its decimals, the two tags,
/// the endpoint, the file's URI and the file's hash.
type Announced = (
    sol_data::Uint<64>,
    sol_data::Int<128>,
    sol_data::Uint<8>,
    sol_data::String,
    sol_data::String,
    sol_data::String,
    sol_data::String,
    sol_data::FixedBytes<32>,
);
/// ERC-1967's implementation slot.
const IMPLEMENTATION_SLOT: B256 = b256!("360894a13ba1a3210667c828492db98dca3e2076cc3735a920a3ca505d382bbc");
/// The registry's EIP-712 domain, as that source initializes it.
const DOMAIN_NAME: &str = "ERC8004IdentityRegistry";
const DOMAIN_VERSION: &str = "1";
/// The most a wallet binding's deadline may be ahead of the block that takes
/// it (the registry's `MAX_DEADLINE_DELAY`, five minutes).
const MAX_AHEAD: u64 = 300;
/// How far ahead the deadline is set where none is given.
const DEFAULT_AHEAD: u64 = 240;
const ERC1271_MAGIC: [u8; 4] = [0x16, 0x26, 0xba, 0x7e];
/// The registration file's `type` (ERC-8004, "Agent URI and Agent Registration File").
const REGISTRATION_TYPE: &str = "https://eips.ethereum.org/EIPS/eip-8004#registration-v1";
/// The name of the `services` entry that holds the mandate: this project's
/// own, beside the standard's.
pub const MANDATE_SERVICE: &str = "agent-keys-mandate";

/// A registry this build has read: where its proxy stands on every chain it
/// was compared on, and the code behind it.
pub(crate) struct ReadCode {
    at: Address,
    code: B256,
    name: &'static str,
}

/// The registry a command works with, and what the chain says of its code.
struct Registry {
    address: Address,
    /// One line for the command's output.
    line: String,
    /// Whether it is the registry this build read, in its code and its place.
    read: bool,
}

impl Registry {
    /// Says of a registry this build did not read that it did not, before
    /// anything is signed for it (#783).
    fn said_before(&self) {
        if !self.read {
            eprintln!("{}", self.line);
        }
    }
}

/// The registry given, or the one this build knows on the chain. An error
/// where neither is there.
pub(crate) fn registry_on(chain_id: u64, given: Option<Address>) -> Result<Address> {
    match given {
        Some(address) => Ok(address),
        None if KNOWN_REGISTRY.1.contains(&chain_id) => Ok(KNOWN_REGISTRY.0),
        None => bail!(
            "this build knows no ERC-8004 identity registry on chain {chain_id} (it knows one on {}): name it with --registry",
            KNOWN_REGISTRY.1.iter().map(u64::to_string).collect::<Vec<_>>().join(", ")
        ),
    }
}

/// The registry a command of the session works with, and what the chain
/// says of its code. An error where there is none, or the address has no
/// code.
async fn registry(s: &Session, given: Option<Address>) -> Result<Registry> {
    let chain_id = s.dep.chain_id;
    let address = registry_on(chain_id, given)?;
    let (what, read) = code_of(&s.provider, chain_id, address, &IDENTITY_REGISTRY).await?;
    Ok(Registry { address, line: format!("registry:     {address} on chain {chain_id}: {what}"), read })
}

/// What the chain says of the code that answers at `address`, and whether
/// it is the registry this build read: its name where it is, and the code's
/// hash where it is not. Another address is another registry, whatever its
/// implementation slot names (#779): a contract of any code can write the
/// genuine implementation there, and the genuine proxy can stand over a
/// storage that was filled before. An error where the address has no code.
pub(crate) async fn code_of(provider: &DynProvider, chain_id: u64, address: Address, read: &ReadCode) -> Result<(String, bool)> {
    let code = provider.get_code_at(address).await?;
    if code.is_empty() {
        bail!("no code at {address} on chain {chain_id}: there is no registry there");
    }
    // behind an ERC-1967 proxy the code that answers is the implementation's
    let behind = Address::from_word(B256::from(provider.get_storage_at(address, IMPLEMENTATION_SLOT.into()).await?));
    let (at, hash) = if behind.is_zero() { (address, keccak256(&code)) } else { (behind, keccak256(provider.get_code_at(behind).await?)) };
    Ok(if hash != read.code {
        (format!("code this build has NOT read (code hash {hash} at {at}): what it does with a call is not known here"), false)
    } else if address != read.at {
        (
            format!(
                "code at another address than the registry this build has read, {}: it names the implementation {}, and what its own \
                 code does and what its storage was filled with is not known here",
                read.at, read.name
            ),
            false,
        )
    } else {
        (format!("{}, the code this build read", read.name), true)
    })
}

/// Refuses an owner's key on a phone for an operation the owner app cannot
/// read: it signs what it can show, and the wait for its answer would only
/// run out (#783).
fn signed_here(s: &Session, what: &str) -> Result<()> {
    if matches!(s.cfg.owner, KeySpec::Phone { .. }) {
        bail!(
            "the owner's key is on a phone: the owner app signs what it can show, and it does not read a call of an identity registry. \
             {what} needs an owner key this machine holds; --dry-run prints the call. Nothing was sent"
        );
    }
    Ok(())
}

/// `call` as the account would make it now: its answer, or the registry's refusal.
async fn tried(s: &Session, registry: Address, call: &Bytes, what: &str) -> Result<Bytes> {
    let request = TransactionRequest::default().with_from(s.account).with_to(registry).with_input(call.clone());
    s.provider.call(request).await.with_context(|| format!("the registry {registry} refuses {what} from the account {}", s.account))
}

/// `identity register`: the account registers itself, as a root operation
/// signed by the owner's key. The registry mints the agent's token to its
/// caller and sets the caller as the `agentWallet`, so both are the account.
/// What the registry holds afterwards is read back and compared.
pub async fn register(s: &Session, given: Option<Address>, uri: Option<&str>, dry_run: bool, sponsored: bool) -> Result<String> {
    let reg = registry(s, given).await?;
    let call: Bytes = match uri {
        Some(uri) => IIdentityRegistry::register_1Call { agentURI: uri.to_string() }.abi_encode().into(),
        None => IIdentityRegistry::register_0Call {}.abi_encode().into(),
    };
    tried(s, reg.address, &call, "the registration").await?;
    if dry_run {
        return Ok(format!(
            "{}\naccount:  {}\ncallData: {}\n",
            reg.line,
            s.account,
            owner_core::kernel::execute_calldata(reg.address, U256::ZERO, &call)
        ));
    }
    signed_here(s, "A registration")?;
    reg.said_before();
    let inc = s.send_op(reg.address, U256::ZERO, call, true, sponsored, None).await?;
    // From here on the agent is registered. A read that fails says so, since a second registration
    // would make a second agent (#783)
    let done = || format!("the registration was made, in the transaction {} (block {}): run again, it would make another agent", inc.tx, inc.block);
    let receipt = s.receipt_of(inc.tx).await.with_context(done)?;
    // the registry's own event for this account: the id it gave
    let agent_id = receipt
        .inner
        .logs()
        .iter()
        .filter(|log| log.address() == reg.address)
        .filter_map(|log| IIdentityRegistry::Registered::decode_log(&log.inner).ok())
        .find(|event| event.owner == s.account)
        .map(|event| event.agentId)
        .with_context(|| {
            format!("the transaction {} carries no `Registered` event of the registry {} for the account {}", inc.tx, reg.address, s.account)
        })?;
    let done = || format!("the account is registered as the agent {agent_id}, in the transaction {} (block {}), and what the registry holds could not be read back", inc.tx, inc.block);
    let registry = IIdentityRegistry::new(reg.address, s.provider.clone());
    let at = inc.block.into();
    let owner = read_at(|| async { registry.ownerOf(agent_id).block(at).call().await }).await.context("ownerOf").with_context(done)?;
    let wallet = read_at(|| async { registry.getAgentWallet(agent_id).block(at).call().await }).await.context("getAgentWallet").with_context(done)?;
    let stored = read_at(|| async { registry.tokenURI(agent_id).block(at).call().await }).await.context("tokenURI").with_context(done)?;
    let mut out = format!(
        "registered:   agent {agent_id}: tx {} (block {}, {} gas)\n{}\n",
        inc.tx, inc.block, inc.gas_used, reg.line
    );
    out.push_str(&format!("owner:        {owner}{}\n", this(owner, s.account)));
    out.push_str(&format!("agent wallet: {wallet}{}\n", this(wallet, s.account)));
    out.push_str(&format!("uri:          {}\n", if stored.is_empty() { "(none yet: `identity uri` sets it)".to_string() } else { stored.escape_debug().to_string() }));
    out.push_str(&format!("in a registration file: {}\n", registration_entry(s.dep.chain_id, reg.address, agent_id)));
    if owner != s.account || wallet != s.account || stored != uri.unwrap_or_default() {
        print!("{out}");
        bail!(
            "the registry {} does not hold what the registration asked for: the token's owner and the agent's wallet are to be the \
             account {}, and the URI the one given",
            reg.address,
            s.account
        );
    }
    Ok(out)
}

/// " (this account)", or that it is not.
fn this(address: Address, account: Address) -> &'static str {
    if address == account {
        " (this account)"
    } else {
        " (NOT this account)"
    }
}

/// `identity uri`: the account sets its agent's URI, as a root operation
/// signed by the owner's key. The URI the registry holds afterwards is read
/// back and compared.
pub async fn set_uri(s: &Session, given: Option<Address>, agent_id: u64, uri: &str, dry_run: bool, sponsored: bool) -> Result<String> {
    let reg = registry(s, given).await?;
    let id = U256::from(agent_id);
    let call: Bytes = IIdentityRegistry::setAgentURICall { agentId: id, newURI: uri.to_string() }.abi_encode().into();
    tried(s, reg.address, &call, &format!("a new URI for the agent {agent_id}")).await?;
    if dry_run {
        return Ok(format!(
            "{}\naccount:  {}\ncallData: {}\n",
            reg.line,
            s.account,
            owner_core::kernel::execute_calldata(reg.address, U256::ZERO, &call)
        ));
    }
    signed_here(s, "A new URI")?;
    reg.said_before();
    let inc = s.send_op(reg.address, U256::ZERO, call, true, sponsored, None).await?;
    let registry = IIdentityRegistry::new(reg.address, s.provider.clone());
    let stored = read_at(|| async { registry.tokenURI(id).block(inc.block.into()).call().await })
        .await
        .with_context(|| format!("the URI was sent in the transaction {} (block {}), and what the registry holds could not be read back", inc.tx, inc.block))?;
    if stored != uri {
        bail!("the registry {} holds another URI for the agent {agent_id} than the one sent in the transaction {}", reg.address, inc.tx);
    }
    Ok(format!(
        "uri of the agent {agent_id} set ({} bytes): tx {} (block {}, {} gas)\n{}\n",
        uri.len(),
        inc.tx,
        inc.block,
        inc.gas_used,
        reg.line
    ))
}

/// A registration file's bytes as a URI that carries them: the registry then
/// holds the file itself, with no host to keep up or to trust.
pub fn data_uri(file: &[u8]) -> Result<String> {
    let parsed = json_once(file).context("the registration file is not JSON")?;
    if parsed.get("type").and_then(Value::as_str) != Some(REGISTRATION_TYPE) {
        bail!("the file is not a registration file: its `type` is not {REGISTRATION_TYPE}");
    }
    Ok(carried(file))
}

/// A JSON file's bytes as a `data:` URI, in base64's standard alphabet with
/// its padding: the one form in which a call here carries a file.
fn carried(file: &[u8]) -> String {
    format!("data:application/json;base64,{}", base64::engine::general_purpose::STANDARD.encode(file))
}

/// The file an agent's URI stands for, and whether the URI carries it. A
/// `data:` URI in the form [`data_uri`] writes carries the file, and a file
/// given beside it has to be the same bytes. For any other URI the file is
/// the one given: nothing is fetched here, and the chain holds no hash of
/// it.
pub(crate) fn file_of(uri: &str, given: Option<&[u8]>) -> Result<(Vec<u8>, bool)> {
    if uri.is_empty() {
        bail!("the agent has no URI: nothing in the registry names a registration file, so none names a mandate");
    }
    if let Some(carried) = uri.strip_prefix("data:application/json;base64,") {
        let file = base64::engine::general_purpose::STANDARD.decode(carried).context("the agent's URI is a `data:` URI whose base64 does not decode")?;
        if given.is_some_and(|given| given != file) {
            bail!("the file given with --registration is not the file the agent's URI carries: the URI's own file is read without it");
        }
        return Ok((file, true));
    }
    // a scheme is the same in any case: a URI that carries its file in a form not read here is no
    // reason to take another file in its place
    if uri.trim_start().get(..5).is_some_and(|scheme| scheme.eq_ignore_ascii_case("data:")) {
        bail!(
            "the agent's URI is a `data:` URI in another form than `data:application/json;base64,`: this build does not read it, \
             and takes no file in place of one the chain itself carries"
        );
    }
    match given {
        Some(file) => Ok((file.to_vec(), false)),
        // the token's holder wrote the URI: a character a terminal acts on is shown as its code
        None => bail!("the agent's URI is {}: this command fetches nothing. Fetch the file and give it with --registration <file>", uri.escape_debug()),
    }
}

/// The mandate a registration file names: the chain and the account of the
/// entry's `endpoint`, the permission's id and the policy.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct MandateEntry {
    pub chain_id: u64,
    pub account: Address,
    pub permission: PermissionId,
    pub policy: Address,
}

/// The one `agent-keys-mandate` entry of a registration file's `services`,
/// as [`registration_file`] writes it. An error where the file has none, has
/// more than one, or the entry is not in that form: a file that names two
/// mandates names none a reader could take.
pub(crate) fn mandate_entry(file: &[u8]) -> Result<MandateEntry> {
    let parsed = json_once(file).context("the registration file is not JSON")?;
    let services = parsed.get("services").and_then(Value::as_array).context("the registration file has no `services`")?;
    let named: Vec<&Value> = services.iter().filter(|service| service.get("name").and_then(Value::as_str) == Some(MANDATE_SERVICE)).collect();
    let [entry] = named[..] else {
        bail!(
            "the registration file has {} entries `{MANDATE_SERVICE}` among its services, and a mandate is read from exactly one",
            named.len()
        );
    };
    let field = |key: &str| entry.get(key).and_then(Value::as_str).with_context(|| format!("the entry `{MANDATE_SERVICE}` has no `{key}`"));
    let endpoint = field("endpoint")?;
    let wrong = || format!("the entry's endpoint {endpoint:?} is not `eip155:<chain id>:<account>`");
    let (chain, account) = endpoint.strip_prefix("eip155:").and_then(|rest| rest.split_once(':')).with_context(wrong)?;
    // a chain's id as a decimal number and nothing else: no sign, no space
    if chain.is_empty() || !chain.bytes().all(|b| b.is_ascii_digit()) {
        bail!(wrong());
    }
    let id = field("permissionId")?;
    let raw = id.strip_prefix("0x").and_then(|digits| hex::decode(digits).ok()).and_then(|bytes| <[u8; 4]>::try_from(bytes).ok());
    Ok(MandateEntry {
        chain_id: chain.parse().with_context(wrong)?,
        account: account.parse().with_context(wrong)?,
        permission: PermissionId::from(raw.with_context(|| format!("the entry's permissionId {id:?} is not four bytes as 0x and eight hex digits"))?),
        policy: field("policy")?.parse().context("the entry's policy is not an address")?,
    })
}

/// `{agentId, agentRegistry}` as a registration file's `registrations` holds it.
fn registration_entry(chain_id: u64, registry: Address, agent_id: U256) -> Value {
    // the registry counts its agents from zero: an id is a JSON number while it fits one
    let id = u64::try_from(agent_id).map(Value::from).unwrap_or_else(|_| Value::from(agent_id.to_string()));
    json!({ "agentId": id, "agentRegistry": format!("eip155:{chain_id}:{registry}") })
}

/// What `identity file` writes beside what the config gives.
pub struct FileArgs {
    pub name: String,
    pub description: String,
    pub image: Option<String>,
    /// Each a JSON object with a `name` and an `endpoint`, as the standard's `services` holds them.
    pub services: Vec<String>,
    /// The agent's id and its registry, once registered.
    pub registration: Option<(u64, Address)>,
}

/// The registration file of ERC-8004 for the account: the standard's fields,
/// and under `services` the mandate (`agent-keys-mandate`): the chain, the
/// account, the permission's id and the policy that holds it, which is what
/// `permission read` takes. `x402` says whether the mandate lets the agent
/// pay by x402.
pub fn registration_file(chain_id: u64, account: Address, permission_id: &str, policy: Address, x402: bool, args: &FileArgs) -> Result<Value> {
    for (what, text) in [("--name", &args.name), ("--description", &args.description)] {
        if text.trim().is_empty() {
            bail!("{what} is empty: the standard's registration file has both a name and a description");
        }
    }
    let mut services = Vec::new();
    for given in &args.services {
        let service = json_once(given.as_bytes()).with_context(|| format!("--service {given}: not JSON"))?;
        let field = |key: &str| service.get(key).and_then(Value::as_str).filter(|text| !text.is_empty());
        let (Some(name), Some(_)) = (field("name"), field("endpoint")) else {
            bail!("--service {given}: a JSON object with a `name` and an `endpoint`, as {{\"name\":\"MCP\",\"endpoint\":\"https://…\"}}");
        };
        if name == MANDATE_SERVICE {
            bail!("--service {given}: the entry `{MANDATE_SERVICE}` is written from the config and is not given");
        }
        services.push(service);
    }
    services.push(json!({
        "name": MANDATE_SERVICE,
        "endpoint": format!("eip155:{chain_id}:{account}"),
        "permissionId": permission_id,
        "policy": policy.to_string(),
    }));
    let mut file = json!({ "type": REGISTRATION_TYPE, "name": args.name, "description": args.description });
    if let Some(image) = &args.image {
        file["image"] = json!(image);
    }
    file["services"] = json!(services);
    file["x402Support"] = json!(x402);
    file["active"] = json!(true);
    file["registrations"] = match args.registration {
        Some((agent_id, registry)) => json!([registration_entry(chain_id, registry, U256::from(agent_id))]),
        None => json!([]),
    };
    Ok(file)
}

/// `identity file` for the session's account and config. The policy is the one
/// the permission is installed on, which after a redeploy is not the one the
/// deployments file names until the owner rotates (#783).
pub async fn file(s: &Session, args: &FileArgs) -> Result<Value> {
    let x402 = s.cfg.policy.tokens.iter().any(|token| token.x402);
    registration_file(s.dep.chain_id, s.account, &s.cfg.permission_id()?.to_string(), s.mandates_policy().await?, x402, args)
}

/// What the registry hashes for a wallet binding and hands to the new
/// wallet's `isValidSignature`: EIP-712 in the registry's domain, of
/// `AgentWalletSet(uint256 agentId,address newWallet,address owner,uint256
/// deadline)`, where `owner` is the token's owner at the time of the call.
pub fn wallet_digest(chain_id: u64, registry: Address, agent_id: U256, new_wallet: Address, owner: Address, deadline: U256) -> B256 {
    let domain = keccak256(
        (
            keccak256("EIP712Domain(string name,string version,uint256 chainId,address verifyingContract)"),
            keccak256(DOMAIN_NAME),
            keccak256(DOMAIN_VERSION),
            U256::from(chain_id),
            registry,
        )
            .abi_encode(),
    );
    let binding = keccak256(
        (keccak256("AgentWalletSet(uint256 agentId,address newWallet,address owner,uint256 deadline)"), agent_id, new_wallet, owner, deadline)
            .abi_encode(),
    );
    keccak256([&[0x19u8, 0x01][..], domain.as_slice(), binding.as_slice()].concat())
}

/// The deadline of a binding: the one given, held to what the registry takes
/// at the chain's time `now`, or one four minutes ahead.
fn deadline_at(now: u64, given: Option<u64>) -> Result<u64> {
    let latest = now.checked_add(MAX_AHEAD).context("the chain's time is out of range")?;
    match given {
        None => now.checked_add(DEFAULT_AHEAD).context("the chain's time is out of range"),
        Some(at) if at <= now => bail!("--deadline {at} is not after the chain's time {now}: the registry would refuse the binding as expired"),
        Some(at) if at > latest => bail!(
            "--deadline {at} is more than {MAX_AHEAD} seconds after the chain's time {now}: the registry takes a binding at most that far ahead"
        ),
        Some(at) => Ok(at),
    }
}

/// `identity wallet`: for the token `agent_id`, held by this account or by
/// anyone else, the owner's signature that binds this account as the agent's
/// wallet. What is signed is shown first, and is built here from what is
/// shown: the owner's key signs no hash that came from elsewhere. The
/// account is then asked, as the registry will ask it, whether it vouches.
pub async fn wallet(s: &Session, given: Option<Address>, agent_id: u64, deadline: Option<u64>) -> Result<()> {
    let reg = registry(s, given).await?;
    let chain_id = s.dep.chain_id;
    let id = U256::from(agent_id);
    let registry = IIdentityRegistry::new(reg.address, s.provider.clone());
    let owner = registry.ownerOf(id).call().await.with_context(|| format!("the registry {} has no agent {agent_id}", reg.address))?;
    // the registry verifies in its own domain: where that is not the one signed for here, the
    // signature would be refused there, and this is another contract than the one this build read
    let domain = registry.eip712Domain().call().await.context("the registry does not answer `eip712Domain`")?;
    if domain.name != DOMAIN_NAME || domain.version != DOMAIN_VERSION || domain.chainId != U256::from(chain_id) || domain.verifyingContract != reg.address {
        bail!(
            "the registry {} signs in the domain ({:?}, {:?}, chain {}, {}), and this build signs a binding for ({DOMAIN_NAME:?}, \
             {DOMAIN_VERSION:?}, chain {chain_id}, {}): nothing is signed",
            reg.address,
            domain.name,
            domain.version,
            domain.chainId,
            domain.verifyingContract,
            reg.address
        );
    }
    if s.provider.get_code_at(s.account).await?.is_empty() {
        bail!("the account {} is not deployed: a registry asks the account itself whether a signature is its own", s.account);
    }
    if matches!(s.cfg.owner, KeySpec::Phone { .. }) {
        bail!(
            "the owner's key is on a phone: the owner app signs operations, after showing them, and no message. A wallet binding \
             is a message, so it needs an owner key this machine holds"
        );
    }
    let now = s.chain_time().await?;
    let until = deadline_at(now, deadline)?;
    let digest = wallet_digest(chain_id, reg.address, id, s.account, owner, U256::from(until));

    // #834: the facts below are of one block, and it is still the chain's, or the key signs nothing.
    // Asked before they are shown: a run made again by the tool shows them once
    s.decision.before_signature().await?;
    println!("{}", reg.line);
    println!("The owner's key signs this binding, and nothing else:");
    println!("  agent:        {agent_id}");
    println!("  new wallet:   {} (this account)", s.account);
    println!("  agent owner:  {owner}{}", if owner == s.account { " (this account)" } else { "" });
    println!("  deadline:     {until} ({}), {} s after the chain's time", crate::review::utc(until), until.saturating_sub(now));
    println!("  digest:       {digest}");
    // Kernel verifies an ERC-1271 signature over its own wrapping of the hash: the key signs that, and a
    // device that shows what it signs shows that
    let wrapped = owner_core::kernel::kernel_wrapped_hash(s.account, chain_id, digest);
    println!("  signed hash:  {wrapped} (the digest in this account's own domain)");

    let signed = open_signer(&s.cfg.owner, Role::Owner)?.sign_digest(&wrapped.0)?;
    // `0x00`: the account's root validator, then its own bytes
    let signature: Bytes = [&[0x00u8][..], &signed.r, &signed.s].concat().into();
    let answer = IErc1271::new(s.account, s.provider.clone())
        .isValidSignature(digest, signature.clone())
        .call()
        .await
        .context("the account does not answer `isValidSignature`")?;
    if answer.0 != ERC1271_MAGIC {
        bail!(
            "the account {} does not vouch for the signature (isValidSignature = {answer}): is the config's owner key the \
             account's root key?",
            s.account
        );
    }
    let call = IIdentityRegistry::setAgentWalletCall { agentId: id, newWallet: s.account, deadline: U256::from(until), signature: signature.clone() };
    println!("signature:    {signature}");
    println!("to:           {}", reg.address);
    println!("callData:     {}", Bytes::from(call.abi_encode()));
    if owner == s.account {
        println!(
            "The account holds the token: it sends the call itself, before the deadline, as the owner's operation (`op batch --root \
             --call {}:0:<callData>`).",
            reg.address
        );
    } else {
        println!("The token's owner {owner} sends this call to the registry before the deadline.");
    }
    Ok(())
}

/// What an account says of an agent: a value with its decimals, as the
/// reputation registry stores them, two tags and the endpoint that was used.
pub struct Said {
    pub value: i128,
    pub decimals: u8,
    pub tag1: String,
    pub tag2: String,
    pub endpoint: String,
}

/// The feedback file of ERC-8004 ("Off-chain feedback file structure"): its
/// six required fields, the tags and the endpoint where there are any, and
/// under `proofOfPayment` the payment the feedback is about: who paid, who
/// was paid (`paid.0`), on which chain and in which transaction (`paid.1`).
pub fn feedback_file(chain_id: u64, registry: Address, agent_id: u64, client: Address, created_at: &str, said: &Said, paid: (Address, B256)) -> Value {
    // a JSON number while it fits one, as an agent's id is
    let value = i64::try_from(said.value).map(Value::from).unwrap_or_else(|_| Value::from(said.value.to_string()));
    let mut file = json!({
        "agentRegistry": format!("eip155:{chain_id}:{registry}"),
        "agentId": agent_id,
        "clientAddress": format!("eip155:{chain_id}:{client}"),
        "createdAt": created_at,
        "value": value,
        "valueDecimals": said.decimals,
        "proofOfPayment": {
            "fromAddress": client.to_string(),
            "toAddress": paid.0.to_string(),
            "chainId": chain_id.to_string(),
            "txHash": paid.1.to_string(),
        },
    });
    for (key, text) in [("tag1", &said.tag1), ("tag2", &said.tag2), ("endpoint", &said.endpoint)] {
        if !text.is_empty() {
            file[key] = json!(text);
        }
    }
    file
}

/// What `identity feedback` takes beside the session.
pub struct FeedbackArgs {
    pub registry: Option<Address>,
    pub reputation: Option<Address>,
    pub agent_id: u64,
    pub said: Said,
    /// The nonce of the x402 payment the feedback is about.
    pub payment: B256,
    pub from_block: Option<u64>,
    /// Where the file will be found. Without it the call carries the file.
    pub uri: Option<String>,
    /// Where to write the file, byte for byte as it is hashed.
    pub out: Option<std::path::PathBuf>,
    pub dry_run: bool,
    pub sponsored: bool,
}

/// Why a feedback file was not written. One that is there is not written over:
/// it holds the time it was made, and may be the one whose hash the chain has (#783).
fn not_over(path: &std::path::Path, e: std::io::Error) -> anyhow::Error {
    match e.kind() {
        std::io::ErrorKind::AlreadyExists => anyhow::anyhow!(
            "{} is there already, and is not written over: each run makes a file of its own time and hash, and the one there may be the one whose \
             hash is on the chain. Name another file. Nothing was sent",
            path.display()
        ),
        _ => anyhow::Error::new(e).context(format!("writing {}", path.display())),
    }
}

/// `identity feedback`: the account says of the agent `agent_id` what a
/// payment to it was worth, as an operation of the agent's key under its
/// mandate. The payment is one of the account's own x402 payments that the
/// token says is settled, to the address the identity registry holds as the
/// agent's wallet; the feedback file names its transaction, and the call
/// carries the file's hash. What the registry holds afterwards is read back
/// and compared. Returns what to print.
pub async fn feedback(s: &Session, args: &FeedbackArgs) -> Result<String> {
    let reg = registry(s, args.registry).await?;
    let chain_id = s.dep.chain_id;
    let agent_id = args.agent_id;
    let reputation = match args.reputation {
        Some(address) => address,
        None if reg.address == KNOWN_REGISTRY.0 && KNOWN_REGISTRY.1.contains(&chain_id) => KNOWN_REPUTATION,
        None => bail!("this build knows no reputation registry beside the identity registry {} on chain {chain_id}: name it with --reputation", reg.address),
    };
    let (what, read) = code_of(&s.provider, chain_id, reputation, &REPUTATION_REGISTRY).await?;
    let reputation_line = format!("reputation:   {reputation} on chain {chain_id}: {what}");
    let rep = IReputationRegistry::new(reputation, s.provider.clone());
    let about = rep.getIdentityRegistry().call().await.with_context(|| format!("{reputation} does not answer `getIdentityRegistry`"))?;
    if about != reg.address {
        bail!("the reputation registry {reputation} keeps what is said of the agents of {about}, and the agent {agent_id} is looked up in {}", reg.address);
    }
    let id = U256::from(agent_id);
    let identity = IIdentityRegistry::new(reg.address, s.provider.clone());
    identity.ownerOf(id).call().await.with_context(|| format!("the registry {} has no agent {agent_id}", reg.address))?;
    let wallet = identity.getAgentWallet(id).call().await.context("getAgentWallet")?;

    // the payment: one of this account's registrations, which the token says is settled
    let found = s.x402_payments(args.from_block, None).await?;
    let with_nonce: Vec<_> = found.rows.iter().filter(|p| p.auth.nonce == args.payment).collect();
    let [payment] = with_nonce[..] else {
        bail!(
            "{} of the account's x402 payments in the blocks {} to {} have the nonce {}: {}",
            with_nonce.len(),
            found.blocks.0,
            found.blocks.1,
            args.payment,
            if with_nonce.is_empty() {
                format!("--from-block looks further back; a payment registered with another policy than {} is not found here", found.policy)
            } else {
                "which of them is meant cannot be told".to_string()
            }
        );
    };
    let tx = match (payment.state, payment.state_tx) {
        (State::Settled, Some(tx)) => tx,
        // the token says the nonce is used and no event of the blocks looked at says how: paid, or cancelled
        (State::Settled, None) => bail!(
            "the token says the nonce {} is used, and names no transaction for it in the blocks {} to {}: whether it was paid there or \
             cancelled cannot be told, and a proof of payment is the transaction that paid",
            args.payment,
            found.blocks.0,
            found.blocks.1
        ),
        (state, _) => bail!(
            "the payment with the nonce {} is {}, not settled: a proof of payment is the transaction that paid, and there is none",
            args.payment,
            state.word()
        ),
    };
    if payment.auth.to != wallet {
        bail!(
            "the payment with the nonce {} went to {}, and the registry {} holds {wallet} as the wallet of the agent {agent_id}: \
             the payment proves nothing about this agent",
            args.payment,
            payment.auth.to,
            reg.address
        );
    }

    let created_at = crate::review::utc_iso(s.chain_time().await?).context("the chain's time is out of range")?;
    let said = &args.said;
    let file = serde_json::to_vec(&feedback_file(chain_id, reg.address, agent_id, s.account, &created_at, said, (payment.auth.to, tx)))?;
    let hash = keccak256(&file);
    let uri = match &args.uri {
        Some(uri) => uri.clone(),
        None => carried(&file),
    };
    let call: Bytes = IReputationFeedback::giveFeedbackCall {
        agentId: id,
        value: said.value,
        valueDecimals: said.decimals,
        tag1: said.tag1.clone(),
        tag2: said.tag2.clone(),
        endpoint: said.endpoint.clone(),
        feedbackURI: uri.clone(),
        feedbackHash: hash,
    }
    .abi_encode()
    .into();
    tried(s, reputation, &call, &format!("feedback about the agent {agent_id}")).await?;

    let mut out = format!("{}\n{reputation_line}\n", reg.line);
    out.push_str(&format!(
        "payment:      {} of {} to {} (the agent's wallet), settled in tx {tx}\n",
        payment.auth.value, payment.auth.token, payment.auth.to
    ));
    out.push_str(&format!(
        "file:         {} bytes, keccak256 {hash}, {}\n",
        file.len(),
        match &args.uri {
            Some(uri) => format!("to be found at {uri}"),
            None => "carried in the call".to_string(),
        }
    ));
    // the file is written before anything is sent: its hash is then on the chain, and it holds the time it was made at
    if let Some(path) = &args.out {
        use std::io::Write;
        let mut new = std::fs::OpenOptions::new().write(true).create_new(true).open(path).map_err(|e| not_over(path, e))?;
        new.write_all(&file).with_context(|| format!("writing {}", path.display()))?;
        out.push_str(&format!("written:      {}\n", path.display()));
    }
    if args.dry_run {
        out.push_str(&format!("account:  {}\ncallData: {}\n", s.account, owner_core::kernel::execute_calldata(reputation, U256::ZERO, &call)));
        return Ok(out);
    }
    reg.said_before();
    if !read {
        eprintln!("{reputation_line}");
    }
    // from here on a file may be written and an operation may be out: where anything fails, what was
    // established above is said all the same, the file's hash and place among it
    let sent = async {
        let inc = s.send_op(reputation, U256::ZERO, call, false, args.sponsored, None).await?;
        let receipt = s.receipt_of(inc.tx).await?;
        // the registry's own event for this account and agent: the feedback's index, and what the registry does not store
        let topics = [keccak256(NEW_FEEDBACK), B256::from(id), B256::left_padding_from(s.account.as_slice())];
        let (index, _, _, _, _, endpoint, announced_uri, announced_hash) = receipt
            .inner
            .logs()
            .iter()
            .filter(|log| log.address() == reputation && log.topics().get(..3) == Some(&topics[..]))
            .find_map(|log| <Announced as SolType>::abi_decode_params(&log.data().data).ok())
            .with_context(|| {
                format!("the transaction {} carries no `NewFeedback` event of {reputation} from the account {} about the agent {agent_id}", inc.tx, s.account)
            })?;
        let stored = read_at(|| async { rep.readFeedback(id, s.account, index).block(inc.block.into()).call().await })
            .await
            .with_context(|| format!("the feedback was given, in the transaction {} (block {}), and could not be read back", inc.tx, inc.block))?;
        let line = format!(
            "feedback:     the account's feedback {index} about the agent {agent_id}: value {} with {} decimals, tx {} (block {}, {} gas)\n",
            stored.value, stored.valueDecimals, inc.tx, inc.block, inc.gas_used
        );
        let held = (stored.value, stored.valueDecimals, stored.tag1.as_str(), stored.tag2.as_str(), stored.isRevoked);
        let emitted = (endpoint.as_str(), announced_uri.as_str(), announced_hash);
        if held != (said.value, said.decimals, said.tag1.as_str(), said.tag2.as_str(), false) || emitted != (said.endpoint.as_str(), uri.as_str(), hash) {
            print!("{line}");
            bail!("the reputation registry {reputation} does not hold what was sent: the value, its decimals, the tags, the endpoint, the file's URI and its hash");
        }
        Ok(line)
    };
    match sent.await {
        Ok(line) => Ok(format!("{line}{out}")),
        Err(why) => {
            print!("{out}");
            Err(why)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloy::primitives::address;

    const ACCOUNT: Address = address!("00000000000000000000000000000000000000a1");
    const REGISTRY: Address = address!("8004A818BFB912233c491871b3d84c89A494BD9e");

    fn args() -> FileArgs {
        FileArgs { name: "an agent".into(), description: "what it does".into(), image: None, services: vec![], registration: None }
    }

    /// The registry this build knows and the code it calls read are the
    /// fixture's, which `scripts/erc8004-fixture.py` compares with a chain,
    /// and the chain the fixture was read from is one of those it is known on.
    #[test]
    fn the_registry_this_build_knows_is_the_one_the_tests_run() {
        let fixture: Value = serde_json::from_str(include_str!("../tests/fixtures/erc8004-code.json")).unwrap();
        let registry = &fixture["identityRegistry"];
        assert_eq!(registry["address"].as_str().unwrap().parse::<Address>().unwrap(), KNOWN_REGISTRY.0);
        assert_eq!(KNOWN_REGISTRY.0, REGISTRY);
        let code = hex::decode(registry["implementationCode"].as_str().unwrap().trim_start_matches("0x")).unwrap();
        assert_eq!(keccak256(code), IDENTITY_REGISTRY.code);
        assert!(KNOWN_REGISTRY.1.contains(&fixture["_source"]["chainId"].as_u64().unwrap()));
        // the test networks of this repository's deployments, and no local chain or mainnet
        assert_eq!(KNOWN_REGISTRY.1, [84532, 11155111, 421614, 97, 5042002]);
        // the proxy's slot for the code behind it is ERC-1967's
        assert_eq!(B256::from(U256::from_be_bytes(keccak256("eip1967.proxy.implementation").0).wrapping_sub(U256::from(1))), IMPLEMENTATION_SLOT);
    }

    /// The reputation registry this build knows and the code it calls read
    /// are the fixture's as well, and that registry keeps what is said of
    /// the agents of the identity registry this build knows.
    #[test]
    fn the_reputation_registry_this_build_knows_is_the_one_the_tests_run() {
        let fixture: Value = serde_json::from_str(include_str!("../tests/fixtures/erc8004-code.json")).unwrap();
        let registry = &fixture["reputationRegistry"];
        assert_eq!(registry["address"].as_str().unwrap().parse::<Address>().unwrap(), KNOWN_REPUTATION);
        assert_eq!(KNOWN_REPUTATION, address!("8004B663056A597Dffe9eCcC1965A193B7388713"));
        let code = hex::decode(registry["implementationCode"].as_str().unwrap().trim_start_matches("0x")).unwrap();
        assert_eq!(keccak256(code), REPUTATION_REGISTRY.code);
        assert_ne!(REPUTATION_REGISTRY.code, IDENTITY_REGISTRY.code);
        // its first slot is the identity registry it asks who an agent's owner is
        let slot0 = registry["storage"][format!("0x{}", "0".repeat(64))].as_str().unwrap();
        assert_eq!(Address::from_word(slot0.parse::<B256>().unwrap()), KNOWN_REGISTRY.0);
    }

    fn said() -> Said {
        Said { value: 87, decimals: 0, tag1: String::new(), tag2: String::new(), endpoint: String::new() }
    }

    /// The feedback file, field for field: the standard's six, the payment
    /// under `proofOfPayment` with the chain's id as text, as the standard's
    /// example has it, and a tag or an endpoint only where there is one.
    #[test]
    fn the_feedback_file_has_the_standards_fields_and_the_payment() {
        const PAYEE: Address = address!("00000000000000000000000000000000000000c3");
        let tx = B256::repeat_byte(0x7a);
        let least = feedback_file(84532, REGISTRY, 22, ACCOUNT, "2025-09-23T12:00:00Z", &said(), (PAYEE, tx));
        assert_eq!(
            least,
            json!({
                "agentRegistry": "eip155:84532:0x8004A818BFB912233c491871b3d84c89A494BD9e",
                "agentId": 22,
                "clientAddress": "eip155:84532:0x00000000000000000000000000000000000000A1",
                "createdAt": "2025-09-23T12:00:00Z",
                "value": 87,
                "valueDecimals": 0,
                "proofOfPayment": {
                    "fromAddress": "0x00000000000000000000000000000000000000A1",
                    "toAddress": PAYEE.to_string(),
                    "chainId": "84532",
                    "txHash": "0x7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a",
                },
            })
        );
        // who paid is the one who speaks, and who was paid is not
        assert_eq!(least["proofOfPayment"]["fromAddress"].as_str().unwrap().parse::<Address>().unwrap(), ACCOUNT);
        assert_eq!(least["proofOfPayment"]["toAddress"].as_str().unwrap().parse::<Address>().unwrap(), PAYEE);
        assert_ne!(PAYEE, ACCOUNT);

        let full = Said { value: -32, decimals: 1, tag1: "tradingYield".into(), tag2: "week".into(), endpoint: "https://agent.example/GetPrice".into() };
        let file = feedback_file(1, REGISTRY, 0, ACCOUNT, "2028-02-29T23:59:59Z", &full, (PAYEE, tx));
        assert_eq!((&file["value"], &file["valueDecimals"], &file["agentId"]), (&json!(-32), &json!(1), &json!(0)));
        assert_eq!((&file["tag1"], &file["tag2"], &file["endpoint"]), (&json!("tradingYield"), &json!("week"), &json!("https://agent.example/GetPrice")));
        assert_eq!((&file["proofOfPayment"]["chainId"], &file["clientAddress"]), (&json!("1"), &json!("eip155:1:0x00000000000000000000000000000000000000A1")));
        assert_eq!(file.as_object().unwrap().len(), 10);
        // one tag alone is written alone
        let one = feedback_file(1, REGISTRY, 0, ACCOUNT, "", &Said { tag2: "day".into(), ..said() }, (PAYEE, tx));
        assert!(one.get("tag1").is_none() && one.get("endpoint").is_none() && one["tag2"] == "day", "{one}");

        // a value is a JSON number while it fits one, at both ends, and text past them: the registry takes up to 1e38
        let with = |value: i128| feedback_file(1, REGISTRY, 0, ACCOUNT, "", &Said { value, ..said() }, (PAYEE, tx))["value"].clone();
        assert_eq!((with(i128::from(i64::MAX)), with(i128::from(i64::MIN))), (json!(i64::MAX), json!(i64::MIN)));
        assert_eq!(with(i128::from(i64::MAX) + 1), json!("9223372036854775808"));
        assert_eq!(with(-100_000_000_000_000_000_000_000_000_000_000_000_000), json!("-100000000000000000000000000000000000000"));
    }

    /// A block's time as the file's `createdAt` has it, against dates worked
    /// out apart from this code: a leap day's last second, the first of March
    /// of a century year that is no leap year, the epoch. The line of a
    /// review, to the minute, is of the same instant.
    #[test]
    fn a_time_is_written_as_iso_8601_to_the_second() {
        use crate::review::{utc, utc_iso};
        for (time, iso, line) in [
            (0, "1970-01-01T00:00:00Z", "1970-01-01 00:00 UTC"),
            (946_684_799, "1999-12-31T23:59:59Z", "1999-12-31 23:59 UTC"),
            (951_827_696, "2000-02-29T12:34:56Z", "2000-02-29 12:34 UTC"),
            (1_758_628_800, "2025-09-23T12:00:00Z", "2025-09-23 12:00 UTC"),
            (1_835_481_599, "2028-02-29T23:59:59Z", "2028-02-29 23:59 UTC"),
            (4_107_542_401, "2100-03-01T00:00:01Z", "2100-03-01 00:00 UTC"),
        ] {
            assert_eq!((utc_iso(time).as_deref(), utc(time).as_str()), (Some(iso), line), "{time}");
        }
    }

    /// The digest against one computed outside this code (`cast`): the
    /// registry's domain and the binding's type as its source has them.
    #[test]
    fn the_digest_of_a_wallet_binding_is_the_registrys() {
        let owner = address!("00000000000000000000000000000000000000b2");
        let digest = wallet_digest(84532, REGISTRY, U256::from(7), ACCOUNT, owner, U256::from(1_800_000_000u64));
        assert_eq!(digest, b256!("96abadc438138f822498e0be9167b15c0974b358b3ff8e12cf655c80a770ce50"));
        // each of its inputs is in it
        for other in [
            wallet_digest(84533, REGISTRY, U256::from(7), ACCOUNT, owner, U256::from(1_800_000_000u64)),
            wallet_digest(84532, ACCOUNT, U256::from(7), ACCOUNT, owner, U256::from(1_800_000_000u64)),
            wallet_digest(84532, REGISTRY, U256::from(8), ACCOUNT, owner, U256::from(1_800_000_000u64)),
            wallet_digest(84532, REGISTRY, U256::from(7), owner, owner, U256::from(1_800_000_000u64)),
            wallet_digest(84532, REGISTRY, U256::from(7), ACCOUNT, ACCOUNT, U256::from(1_800_000_000u64)),
            wallet_digest(84532, REGISTRY, U256::from(7), ACCOUNT, owner, U256::from(1_800_000_001u64)),
        ] {
            assert_ne!(other, digest);
        }
    }

    /// A deadline is one the registry takes: after the chain's time and at
    /// most five minutes after it; without one, four minutes.
    #[test]
    fn a_deadline_is_held_to_what_the_registry_takes() {
        assert_eq!(deadline_at(1_000, None).unwrap(), 1_240);
        assert_eq!(deadline_at(1_000, Some(1_001)).unwrap(), 1_001);
        assert_eq!(deadline_at(1_000, Some(1_300)).unwrap(), 1_300);
        assert!(deadline_at(1_000, Some(1_000)).unwrap_err().to_string().contains("expired"));
        assert!(deadline_at(1_000, Some(999)).unwrap_err().to_string().contains("expired"));
        assert!(deadline_at(1_000, Some(1_301)).unwrap_err().to_string().contains("at most that far ahead"));
        assert!(deadline_at(u64::MAX, None).is_err() && deadline_at(u64::MAX, Some(u64::MAX)).is_err());
    }

    /// The file has the standard's fields with their types, and the mandate
    /// as one entry of `services`.
    #[test]
    fn the_registration_file_has_the_standards_fields_and_the_mandate() {
        let policy = address!("00000000000000000000000000000000000000c3");
        let file = registration_file(84532, ACCOUNT, "0x74657331", policy, true, &args()).unwrap();
        assert_eq!(
            file,
            json!({
                "type": "https://eips.ethereum.org/EIPS/eip-8004#registration-v1",
                "name": "an agent",
                "description": "what it does",
                "services": [{
                    "name": "agent-keys-mandate",
                    "endpoint": format!("eip155:84532:{ACCOUNT}"),
                    "permissionId": "0x74657331",
                    "policy": policy.to_string(),
                }],
                "x402Support": true,
                "active": true,
                "registrations": [],
            })
        );
        // with everything given: the image, the services in their order before the mandate, the registration
        let full = FileArgs {
            image: Some("https://example.com/agent.png".into()),
            services: vec![
                r#"{"name":"MCP","endpoint":"https://example.com/mcp","version":"2025-06-18"}"#.into(),
                r#"{"name":"web","endpoint":"https://example.com/","note":"kept as given"}"#.into(),
            ],
            registration: Some((42, REGISTRY)),
            ..args()
        };
        let file = registration_file(84532, ACCOUNT, "0x74657331", policy, false, &full).unwrap();
        assert_eq!(file["image"], "https://example.com/agent.png");
        assert_eq!(file["x402Support"], false);
        assert_eq!(file["registrations"], json!([{ "agentId": 42, "agentRegistry": format!("eip155:84532:{REGISTRY}") }]));
        let services = file["services"].as_array().unwrap();
        assert_eq!(services.len(), 3);
        assert_eq!(services[0], json!({ "name": "MCP", "endpoint": "https://example.com/mcp", "version": "2025-06-18" }));
        assert_eq!(services[1]["note"], "kept as given");
        assert_eq!(services[2]["name"], MANDATE_SERVICE);
        // an id beyond a JSON number's range is written whole, as a string
        assert_eq!(registration_entry(1, REGISTRY, U256::MAX)["agentId"], U256::MAX.to_string());
    }

    /// What is no service entry, an empty name, and an entry that would
    /// stand for the mandate, are refused.
    #[test]
    fn a_registration_file_refuses_what_is_no_service_and_a_second_mandate() {
        let policy = Address::ZERO;
        let with = |service: &str| registration_file(1, ACCOUNT, "0x74657331", policy, false, &FileArgs { services: vec![service.into()], ..args() });
        for bad in ["not json", "[]", "\"MCP\"", r#"{"name":"MCP"}"#, r#"{"endpoint":"https://example.com"}"#, r#"{"name":"","endpoint":"x"}"#, r#"{"name":7,"endpoint":"x"}"#] {
            let why = with(bad).unwrap_err().to_string();
            assert!(why.contains("--service") && (why.contains("not JSON") || why.contains("a JSON object with a `name` and an `endpoint`")), "{bad}: {why}");
        }
        let why = with(r#"{"name":"agent-keys-mandate","endpoint":"eip155:1:0x00000000000000000000000000000000000000ee"}"#).unwrap_err().to_string();
        assert!(why.contains("is written from the config and is not given"), "{why}");
        for (name, description) in [("", "d"), ("  ", "d"), ("n", ""), ("n", " \n")] {
            let empty = FileArgs { name: name.into(), description: description.into(), ..args() };
            assert!(registration_file(1, ACCOUNT, "0x74657331", policy, false, &empty).unwrap_err().to_string().contains("is empty"));
        }
    }

    /// The reader's side (#695): the file an agent's URI stands for is the
    /// one it carries, and a file is taken from the caller only for a URI
    /// that carries none.
    #[test]
    fn the_file_of_an_agents_uri_is_the_one_it_carries_or_the_one_given() {
        let file = serde_json::to_vec(&registration_file(84532, ACCOUNT, "0x70617931", REGISTRY, true, &args()).unwrap()).unwrap();
        let uri = data_uri(&file).unwrap();
        assert_eq!(file_of(&uri, None).unwrap(), (file.clone(), true));
        assert_eq!(file_of(&uri, Some(&file)).unwrap(), (file.clone(), true));
        // a file given beside a URI that carries one has to be that one, to the byte
        let mut other = file.clone();
        other.push(b'\n');
        for given in [&other[..], b"{}", b""] {
            assert!(file_of(&uri, Some(given)).unwrap_err().to_string().contains("is not the file the agent's URI carries"));
        }
        // a URI that carries none: the file given, said to be given, and nothing without one
        for elsewhere in ["https://agent.example/a.json", "ipfs://bafybeigdyrzt5sfp7udm7hu76uh7y26nf3efuylqabf3oclgtqy55fbzdi", "ar://x"] {
            assert_eq!(file_of(elsewhere, Some(&file)).unwrap(), (file.clone(), false));
            let why = file_of(elsewhere, None).unwrap_err().to_string();
            assert!(why.contains(elsewhere) && why.contains("this command fetches nothing"), "{why}");
        }
        // no URI at all: no file is taken for it
        assert!(file_of("", Some(&file)).unwrap_err().to_string().contains("has no URI"));
        // a `data:` URI in a form not read here carries its file all the same: no other is taken in its place
        for form in ["data:application/json,{}", "data:text/plain;base64,e30=", "data:application/json;base64", "DATA:application/json;base64,e30=", " data:,x", "data:"] {
            let why = file_of(form, Some(&file)).unwrap_err().to_string();
            assert!(why.contains("in another form"), "{form}: {why}");
        }
        // and base64 that does not decode is an error, not an empty file
        for broken in ["data:application/json;base64,e30", "data:application/json;base64,e30=\n", "data:application/json;base64,e-0="] {
            let why = file_of(broken, Some(&file)).unwrap_err().to_string();
            assert!(why.contains("does not decode"), "{broken}: {why}");
        }
        assert_eq!(file_of("data:application/json;base64,e30=", None).unwrap(), (b"{}".to_vec(), true));
        assert_eq!(file_of("data:application/json;base64,", None).unwrap(), (Vec::new(), true));
    }

    /// The entry [`registration_file`] writes is the entry read, and a file
    /// with none, with two, or with an entry in another form names no
    /// mandate a reader could take.
    #[test]
    fn the_mandate_entry_of_a_registration_file_is_read_back_or_refused() {
        let policy = address!("00000000000000000000000000000000000000c4");
        let mcp = r#"{"name":"MCP","endpoint":"https://mcp.example/"}"#.to_string();
        let file = registration_file(84532, ACCOUNT, "0x70617931", policy, true, &FileArgs { services: vec![mcp], ..args() }).unwrap();
        let read = |file: &Value| mandate_entry(&serde_json::to_vec(file).unwrap());
        assert_eq!(read(&file).unwrap(), MandateEntry { chain_id: 84532, account: ACCOUNT, permission: PermissionId::from([0x70, 0x61, 0x79, 0x31]), policy });
        assert_eq!(file["services"][1]["name"], MANDATE_SERVICE);
        // an account in lower case is the same account
        let mut lower = file.clone();
        lower["services"][1]["endpoint"] = json!(format!("eip155:84532:{}", ACCOUNT.to_string().to_lowercase()));
        assert_eq!(read(&lower).unwrap().account, ACCOUNT);

        let why = |change: &dyn Fn(&mut Value)| {
            let mut changed = file.clone();
            change(&mut changed);
            read(&changed).unwrap_err().to_string()
        };
        // none, two, no services, services that are no list
        assert!(why(&|f| drop(f["services"].as_array_mut().unwrap().pop())).contains("has 0 entries"));
        assert!(why(&|f| {
            let again = f["services"][1].clone();
            f["services"].as_array_mut().unwrap().push(again);
        })
        .contains("has 2 entries"));
        assert!(why(&|f| drop(f.as_object_mut().unwrap().remove("services"))).contains("has no `services`"));
        assert!(why(&|f| f["services"] = json!({"name": MANDATE_SERVICE})).contains("has no `services`"));
        // a second entry that differs only in what it names is a second entry
        assert!(why(&|f| {
            let mut again = f["services"][1].clone();
            again["permissionId"] = json!("0x00000000");
            f["services"].as_array_mut().unwrap().insert(0, again);
        })
        .contains("has 2 entries"));
        // the entry is the service of that name and of no name like it
        for like in ["agent-keys-mandate-v2", "agent-keys-mandate ", "Agent-Keys-Mandate", "agent-keys"] {
            let mut beside = file.clone();
            let mut again = beside["services"][1].clone();
            again["name"] = json!(like);
            again["endpoint"] = json!("eip155:1:0x00000000000000000000000000000000000000B2");
            beside["services"].as_array_mut().unwrap().insert(0, again);
            assert_eq!(read(&beside).unwrap().account, ACCOUNT, "{like}");
            beside["services"].as_array_mut().unwrap().truncate(2);
            assert!(read(&beside).unwrap_err().to_string().contains("has 0 entries"), "{like}");
        }
        // the entry's own fields, each in a form that is not the one written
        let a1 = "0x00000000000000000000000000000000000000A1";
        for (key, value, said) in [
            ("endpoint", json!("eip155:84532"), "is not `eip155:<chain id>:<account>`"),
            ("endpoint", json!(format!("eip155:+84532:{a1}")), "is not `eip155:<chain id>:<account>`"),
            ("endpoint", json!(format!("eip155: 84532:{a1}")), "is not `eip155:<chain id>:<account>`"),
            ("endpoint", json!(format!("eip155::{a1}")), "is not `eip155:<chain id>:<account>`"),
            ("endpoint", json!(format!("eip155:0x14a34:{a1}")), "is not `eip155:<chain id>:<account>`"),
            ("endpoint", json!(format!("eip155:18446744073709551616:{a1}")), "is not `eip155:<chain id>:<account>`"),
            ("endpoint", json!(format!("solana:84532:{a1}")), "is not `eip155:<chain id>:<account>`"),
            ("endpoint", json!(format!("eip155:84532:{a1}:1")), "is not `eip155:<chain id>:<account>`"),
            ("endpoint", json!("eip155:84532:0x1234"), "is not `eip155:<chain id>:<account>`"),
            ("endpoint", json!(a1), "is not `eip155:<chain id>:<account>`"),
            ("endpoint", json!(7), "has no `endpoint`"),
            ("permissionId", json!("70617931"), "is not four bytes"),
            ("permissionId", json!("0x706179"), "is not four bytes"),
            ("permissionId", json!("0x7061793100"), "is not four bytes"),
            ("permissionId", json!("0xzz617931"), "is not four bytes"),
            ("permissionId", json!(""), "is not four bytes"),
            ("permissionId", json!(1885436209u32), "has no `permissionId`"),
            ("policy", json!("0x12"), "policy is not an address"),
            ("policy", Value::Null, "has no `policy`"),
        ] {
            let got = why(&|f| f["services"][1][key] = value.clone());
            assert!(got.contains(said), "{key} = {value}: {got}");
        }
        // a name given twice: the reader that takes the first of two reads another mandate (#783)
        let once = file.to_string();
        let twice = once.replacen("\"permissionId\":", "\"permissionId\":\"0x00000000\",\"permissionId\":", 1);
        assert_ne!(once, twice);
        for refused in [mandate_entry(twice.as_bytes()).unwrap_err(), data_uri(twice.as_bytes()).unwrap_err()] {
            assert!(format!("{refused:#}").contains("the name \"permissionId\" is given twice in one object"), "{refused:#}");
        }
        let service = r#"{"name":"MCP","endpoint":"https://a.example/","endpoint":"https://b.example/"}"#.to_string();
        let refused = registration_file(84532, ACCOUNT, "0x70617931", policy, true, &FileArgs { services: vec![service], ..args() }).unwrap_err();
        assert!(format!("{refused:#}").contains("the name \"endpoint\" is given twice in one object"), "{refused:#}");
        for not_a_file in [&b"not json"[..], b"", b"[]", b"7"] {
            let got = mandate_entry(not_a_file).unwrap_err().to_string();
            assert!(got.contains("is not JSON") || got.contains("has no `services`"), "{got}");
        }
    }

    /// A file goes into a URI whole, and what is no registration file does not.
    #[test]
    fn a_data_uri_carries_the_file_and_nothing_that_is_not_one() {
        let file = registration_file(1, ACCOUNT, "0x74657331", Address::ZERO, false, &args()).unwrap();
        let bytes = serde_json::to_vec_pretty(&file).unwrap();
        let uri = data_uri(&bytes).unwrap();
        let carried = uri.strip_prefix("data:application/json;base64,").unwrap();
        assert_eq!(base64::engine::general_purpose::STANDARD.decode(carried).unwrap(), bytes);
        // base64's standard alphabet, with its padding: bytes that the URL-safe one writes otherwise
        let mut both = String::new();
        for spaces in 0..3 {
            let odd = format!("{}{{\"type\":\"{REGISTRATION_TYPE}\",\"name\":\"???>>>\"}}", " ".repeat(spaces));
            let uri = data_uri(odd.as_bytes()).unwrap();
            let carried = uri.strip_prefix("data:application/json;base64,").unwrap();
            assert_eq!(base64::engine::general_purpose::STANDARD.decode(carried).unwrap(), odd.as_bytes());
            both.push_str(carried);
        }
        assert!(both.contains('+') && both.contains('/') && both.contains('='), "{both}");
        assert!(data_uri(b"not json").unwrap_err().to_string().contains("not JSON"));
        assert!(data_uri(br#"{"type":"something else"}"#).unwrap_err().to_string().contains("is not a registration file"));
        assert!(data_uri(br#"{"name":"no type"}"#).unwrap_err().to_string().contains("is not a registration file"));
    }
}
