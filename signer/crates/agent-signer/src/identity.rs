//! ERC-8004 (Trustless Agents, a draft): the account in the identity
//! registry (#672). The owner's steps: the account registers itself, so that
//! it owns its agent's token and is the token's `agentWallet` from the first
//! transaction; it sets the token's URI; and for a token held elsewhere the
//! owner's key signs the binding that names this account as the agent's
//! wallet. The registration file names the mandate beside the standard's
//! fields, so that a counterparty reads it from the chain (`permission
//! read`, #671).
//!
//! The registries are another project's contracts, behind proxies that
//! project can point elsewhere (`docs/THIRD_PARTIES.md`): each command says
//! whether the code it finds there is the code this build read.

use alloy::network::TransactionBuilder;
use alloy::primitives::{b256, keccak256, Address, Bytes, B256, U256};
use alloy::providers::Provider;
use alloy::rpc::types::TransactionRequest;
use alloy::sol_types::{SolCall, SolEvent, SolValue};
use anyhow::{bail, Context, Result};
use base64::Engine;
use serde_json::{json, Value};

use crate::abi::{IErc1271, IIdentityRegistry};
use crate::agent::{open_signer, KeySpec, Role};
use crate::chain::Session;

/// The identity registry on the test networks where it was compared with the
/// code this build read: Base Sepolia, Sepolia, Arbitrum Sepolia, BNB Smart
/// Chain testnet and Arc testnet hold it at one address.
const KNOWN_REGISTRY: (Address, [u64; 5]) =
    (alloy::primitives::address!("8004A818BFB912233c491871b3d84c89A494BD9e"), [84532, 11155111, 421614, 97, 5042002]);
/// The code hash of `IdentityRegistryUpgradeable` 2.0.0, the implementation
/// behind the registry's proxy that this build read (its verified source on
/// Base Sepolia; `tests/fixtures/erc8004-code.json` holds the code).
const REGISTRY_CODE: B256 = b256!("a5f9624ea85e45b3f4b8558581f03bfb3e6cefab278d7bf0500ec9bd065dc16f");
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

/// The registry a command works with, and what the chain says of its code.
struct Registry {
    address: Address,
    /// One line for the command's output.
    line: String,
}

/// The registry given, or the one this build knows on the session's chain.
/// An error where neither is there, or the address has no code.
async fn registry(s: &Session, given: Option<Address>) -> Result<Registry> {
    let chain_id = s.dep.chain_id;
    let address = match given {
        Some(address) => address,
        None if KNOWN_REGISTRY.1.contains(&chain_id) => KNOWN_REGISTRY.0,
        None => bail!(
            "this build knows no ERC-8004 identity registry on chain {chain_id} (it knows one on {}): name it with --registry",
            KNOWN_REGISTRY.1.iter().map(u64::to_string).collect::<Vec<_>>().join(", ")
        ),
    };
    let code = s.provider.get_code_at(address).await?;
    if code.is_empty() {
        bail!("no code at {address} on chain {chain_id}: there is no registry there");
    }
    // behind an ERC-1967 proxy the code that answers is the implementation's
    let behind = Address::from_word(B256::from(s.provider.get_storage_at(address, IMPLEMENTATION_SLOT.into()).await?));
    let (at, hash) = if behind.is_zero() { (address, keccak256(&code)) } else { (behind, keccak256(s.provider.get_code_at(behind).await?)) };
    let what = if hash == REGISTRY_CODE {
        "IdentityRegistryUpgradeable 2.0.0, the code this build read".to_string()
    } else {
        format!("code this build has NOT read (code hash {hash} at {at}): what it does with a call is not known here")
    };
    Ok(Registry { address, line: format!("registry:     {address} on chain {chain_id}: {what}") })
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
    let inc = s.send_op(reg.address, U256::ZERO, call, true, sponsored, None).await?;
    let receipt = s
        .provider
        .get_transaction_receipt(inc.tx)
        .await?
        .with_context(|| format!("the operation is in the transaction {} and the RPC has no receipt of it", inc.tx))?;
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
    let registry = IIdentityRegistry::new(reg.address, s.provider.clone());
    let owner = registry.ownerOf(agent_id).call().await.context("ownerOf")?;
    let wallet = registry.getAgentWallet(agent_id).call().await.context("getAgentWallet")?;
    let stored = registry.tokenURI(agent_id).call().await.context("tokenURI")?;
    let mut out = format!(
        "registered:   agent {agent_id}: tx {} (block {}, {} gas)\n{}\n",
        inc.tx, inc.block, inc.gas_used, reg.line
    );
    out.push_str(&format!("owner:        {owner}{}\n", this(owner, s.account)));
    out.push_str(&format!("agent wallet: {wallet}{}\n", this(wallet, s.account)));
    out.push_str(&format!("uri:          {}\n", if stored.is_empty() { "(none yet: `identity uri` sets it)" } else { stored.as_str() }));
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
    let inc = s.send_op(reg.address, U256::ZERO, call, true, sponsored, None).await?;
    let stored = IIdentityRegistry::new(reg.address, s.provider.clone()).tokenURI(id).call().await.context("tokenURI")?;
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
    let parsed: Value = serde_json::from_slice(file).context("the registration file is not JSON")?;
    if parsed.get("type").and_then(Value::as_str) != Some(REGISTRATION_TYPE) {
        bail!("the file is not a registration file: its `type` is not {REGISTRATION_TYPE}");
    }
    Ok(format!("data:application/json;base64,{}", base64::engine::general_purpose::STANDARD.encode(file)))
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
        let service: Value = serde_json::from_str(given).with_context(|| format!("--service {given}: not JSON"))?;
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

/// `identity file` for the session's account and config.
pub fn file(s: &Session, args: &FileArgs) -> Result<Value> {
    let x402 = s.cfg.policy.tokens.iter().any(|token| token.x402);
    registration_file(s.dep.chain_id, s.account, &s.cfg.permission_id, s.dep.agent_policy, x402, args)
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
        assert_eq!(keccak256(code), REGISTRY_CODE);
        assert!(KNOWN_REGISTRY.1.contains(&fixture["_source"]["chainId"].as_u64().unwrap()));
        // the test networks of this repository's deployments, and no local chain or mainnet
        assert_eq!(KNOWN_REGISTRY.1, [84532, 11155111, 421614, 97, 5042002]);
        // the proxy's slot for the code behind it is ERC-1967's
        assert_eq!(B256::from(U256::from_be_bytes(keccak256("eip1967.proxy.implementation").0).wrapping_sub(U256::from(1))), IMPLEMENTATION_SLOT);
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
