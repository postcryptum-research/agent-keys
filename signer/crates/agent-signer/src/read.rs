//! `permission read` (#671): the mandate of an account's permission, read
//! from the chain with no config and no key.
//!
//! A mandate is public, and until this command only the holder of the
//! agent's config could read it: `permission show` and `permission review`
//! start from that file. Someone on the other side of an agent has the
//! account's address and nothing else. This reads, for that address and a
//! permission id:
//!
//! - the account's own code, held to the proxy Kernel's factory creates and
//!   to the Kernel implementation of this build's deployments. Nothing is
//!   asked of an account that is anything else: what it would answer is its
//!   own word;
//! - the permission as Kernel holds it: its signer, its one policy and their
//!   flags;
//! - the permission's last install, from the transaction that made it, as
//!   `permission show --installed` reads it ([`Reader`]), and every entry of
//!   it read back from the chain as it stands now;
//! - each module by address and code hash, held to this build's deployments
//!   for the chain (`owner_core::facts`): a limit that unknown code enforces
//!   is not a limit to rely on.
//!
//! What it cannot establish is listed, and the command then exits with 2.
//! The terms of a trading venue are among that: a mandate pins them as a
//! hash, and the terms themselves are in the owner's config and not on
//! chain.
//!
//! With an agent's id in an ERC-8004 identity registry in place of the
//! address and the permission id (#695), the same read starts one step
//! earlier ([`read_agent`]): the registry gives the agent's wallet and its
//! URI, the registration file names the mandate, and the entry is taken only
//! where it names that wallet on the chain read. A file can name any
//! account; the wallet is the one thing the registry sets only for the
//! address that registered the agent or with that address's own signature.

use std::fmt::Write as _;

use alloy::eips::BlockNumberOrTag;
use alloy::primitives::{b256, keccak256, Address, Bytes, B256, U256};
use alloy::providers::{DynProvider, Provider};
use alloy::sol_types::{SolCall as _, SolValue as _};
use anyhow::{bail, Context, Result};
use owner_core::review::{Facts, MandateTerms};
use serde_json::{json, Value};

use crate::abi::{IAgentPolicyGuardian, IIdentityRegistry, IKernel, IP256SignerView, IP256ValidatorView, ITokenName};
use crate::chain::{answer, install_note, key_text, pause_line, EntryKey, Installed, Reader, ID_TRANSFERS, TRANSFERS};
use crate::identity;
use crate::kernel::{self, PermissionId};
use crate::x402::eip712_domain;

/// The code hash of the proxy Kernel's factory creates an account as:
/// Solady's ERC-1967 proxy, `LibClone.ERC1967_CODE_HASH` in the library the
/// factory is built with (`contracts/lib/kernel/lib/solady`). The proxy
/// holds no address of its own: its implementation is in the ERC-1967 slot.
pub(crate) const ACCOUNT_PROXY_CODE: B256 = b256!("aaa52c8cc8a0e3fd27ce756cc6b4e70c51423e9b597b11f32d3e49f8b1fc890d");

/// The ERC-1967 implementation slot.
const IMPLEMENTATION_SLOT: B256 = b256!("360894a13ba1a3210667c828492db98dca3e2076cc3735a920a3ca505d382bbc");

/// What `permission read` found.
pub struct Read {
    pub text: String,
    pub json: Value,
    /// What the read could not establish. Empty: the mandate shown is the
    /// whole of what the permission allows, every entry of it confirmed by
    /// the chain now, through code this build's deployments record.
    pub not_established: Vec<(Kind, String)>,
}

/// Why a point is not established, as the JSON names it beside the sentence
/// (#693): a script that holds a venue's terms to their hash itself can
/// still require that nothing of another kind is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A venue's terms: the chain holds their hash.
    OffChain,
    /// The policy, the signer, a venue's decoder or a shape judge that is not
    /// what this build's deployments record, with the code recorded, pinned
    /// and on chain now.
    UnknownCode,
    /// An entry or a number of the install that the chain does not confirm
    /// now, the agent's key among them.
    NotConfirmed,
    /// A flag on the permission or on its policy's entry.
    Flag,
    /// A permission that holds no policy.
    NoPolicy,
    /// A permission the account no longer takes operations under: ended by its
    /// nonce or by the end of its window, or without the right to `execute`.
    NotInForce,
    /// The agent's key is the account's root key as well.
    Root,
    /// The identity registry an agent was looked up in runs code this build
    /// has not read: the wallet and the URI are that code's word.
    RegistryCode,
    /// The agent's registration file came from the caller: the chain holds
    /// its URI and no hash of it.
    RegistrationFile,
}

impl Kind {
    pub fn word(self) -> &'static str {
        match self {
            Kind::OffChain => "offChain",
            Kind::UnknownCode => "unknownCode",
            Kind::NotConfirmed => "notConfirmed",
            Kind::Flag => "flag",
            Kind::NoPolicy => "noPolicy",
            Kind::NotInForce => "notInForce",
            Kind::Root => "root",
            Kind::RegistryCode => "registryCode",
            Kind::RegistrationFile => "registrationFile",
        }
    }
}

/// A line's mark: `ok`, or `NOT` with the reason and its kind kept for the
/// closing list.
fn mark(missing: &mut Vec<(Kind, String)>, kind: Kind, why: Option<String>) -> &'static str {
    match why {
        None => "  ok ",
        Some(why) => {
            missing.push((kind, why));
            " NOT "
        }
    }
}

/// Where this build's deployments record `address` on the chain, said for a
/// reader: the key, or that no file has it.
fn recorded_text(chain_id: u64, address: Address) -> String {
    match owner_core::facts::recorded_as(chain_id, address) {
        Some(key) => format!("`{key}` in this build's deployments for chain {chain_id}"),
        None => format!("UNKNOWN code, in no deployments file of this build for chain {chain_id}"),
    }
}

/// The mandate `terms` in the form of a config's `policy` (docs/AGENT_CONFIG.md),
/// without its venues: a config holds a venue's terms, and an install only
/// their hash. Put in a config in place of its `policy`, it describes the
/// same mandate, which `permission show --check --installed` then confirms.
pub(crate) fn config_form(terms: &MandateTerms) -> Value {
    let allows = |token: &Address, selectors: &[[u8; 4]]| terms.allow.iter().any(|(t, s)| t == token && selectors.contains(&s.0));
    // a list, or the word for none: "anyone" where the install leaves the token open (#514)
    let payees = |asset: Address, open: bool| match terms.payees.iter().find(|p| p.0 == asset) {
        Some((_, list)) => json!(list.iter().map(Address::to_string).collect::<Vec<_>>()),
        None if open => json!("anyone"),
        None => json!("none"),
    };
    let mut policy = serde_json::Map::new();
    let allow: Vec<Value> = terms.allow.iter().map(|(target, selector)| json!({ "target": target.to_string(), "selector": selector })).collect();
    policy.insert("allow".into(), json!(allow));
    policy.insert("maxValuePerOp".into(), json!(terms.max_value.to_string()));
    policy.insert("budget".into(), json!(terms.budget.to_string()));
    if terms.totals.native != 0 {
        policy.insert("total".into(), json!(terms.totals.native.to_string()));
    }
    policy.insert("validUntil".into(), json!(terms.valid_until));
    policy.insert("validAfter".into(), json!(terms.valid_after));
    let tokens: Vec<Value> = terms
        .tokens
        .iter()
        .map(|(token, max, budget, domain)| {
            let mut entry = serde_json::Map::new();
            entry.insert("token".into(), json!(token.to_string()));
            entry.insert("maxPerOp".into(), json!(max.to_string()));
            entry.insert("budget".into(), json!(budget.to_string()));
            if let Some((_, total)) = terms.totals.tokens.iter().find(|t| t.0 == *token) {
                entry.insert("total".into(), json!(total.to_string()));
            }
            if !domain.is_zero() {
                entry.insert("x402".into(), json!(true));
            }
            entry.insert("payees".into(), payees(*token, !domain.is_zero() || allows(token, &TRANSFERS)));
            Value::Object(entry)
        })
        .collect();
    policy.insert("tokens".into(), json!(tokens));
    if let Some((period, _)) = terms.trading.as_ref().filter(|t| t.0 != 0) {
        policy.insert("period".into(), json!(period));
    }
    if !terms.ids.is_empty() {
        let ids: Vec<Value> = terms
            .ids
            .iter()
            .map(|(token, id, max, budget)| {
                let mut entry = serde_json::Map::new();
                entry.insert("token".into(), json!(token.to_string()));
                entry.insert("id".into(), json!(id.to_string()));
                entry.insert("maxPerOp".into(), json!(max.to_string()));
                entry.insert("budget".into(), json!(budget.to_string()));
                if let Some((_, _, total)) = terms.totals.ids.iter().find(|t| t.0 == *token && t.1 == *id) {
                    entry.insert("total".into(), json!(total.to_string()));
                }
                entry.insert("payees".into(), payees(kernel::id_asset(*token, *id), allows(token, &ID_TRANSFERS)));
                Value::Object(entry)
            })
            .collect();
        policy.insert("tokenIds".into(), json!(ids));
    }
    if let Some((token, decimals)) = terms.native_face {
        policy.insert("nativeFace".into(), json!({ "token": token.to_string(), "decimals": decimals }));
    }
    if terms.max_fee_per_gas != 0 {
        policy.insert("maxFeePerGas".into(), json!(terms.max_fee_per_gas.to_string()));
    }
    if !terms.paymasters.is_empty() {
        let paymasters: Vec<Value> = terms
            .paymasters
            .iter()
            .map(|(paymaster, token, price)| {
                if token.is_zero() {
                    json!({ "paymaster": paymaster.to_string() })
                } else {
                    json!({ "paymaster": paymaster.to_string(), "token": token.to_string(), "price": price.to_string() })
                }
            })
            .collect();
        policy.insert("paymasters".into(), json!(paymasters));
    }
    Value::Object(policy)
}

/// Why the signer module of a permission is not one to rely on; `None` for
/// this build's signer on the chain, the one whose key it reads.
fn signer_gap(facts: &Facts, signer: Address) -> Option<String> {
    match facts.withdrawn.get(&signer) {
        Some(reason) => Some(format!("the signer module {signer} is withdrawn ({reason})")),
        None if facts.signer_modules.contains(&signer) => None,
        None => Some(format!("what checks the agent's signature at the signer module {signer} is not known here: it is not this build's signer")),
    }
}

/// Why the policy of a permission is not one to rely on; `None` for a policy
/// whose install data this build reads, with the code the build recorded for
/// it where it recorded one. An earlier instance is not read: its form of
/// the data is another, and what it lacks is in `docs/DEPLOYMENTS.md`.
fn policy_gap(facts: &Facts, policy: Address, code: B256) -> Option<String> {
    match (facts.withdrawn.get(&policy), facts.policy_modules.contains(&policy), facts.carry_policy_modules.get(&policy)) {
        (Some(reason), _, _) => Some(format!("the policy {policy} is withdrawn ({reason})")),
        (None, false, _) => Some(format!("what the policy {policy} enforces is not known here: it is not the policy of this build's deployments")),
        (None, true, Some(Some(recorded))) if *recorded != code => {
            Some(format!("the code at the policy {policy} has the hash {code}, and this build recorded {recorded} for it"))
        }
        (None, true, _) => None,
    }
}

/// Why a module a mandate pins by code hash (a venue's decoder, a shape
/// judge) is not one to rely on; `None` where the build's deployments record
/// it with the code the mandate pins, and the chain holds that code now.
fn pinned_gap(chain_id: u64, what: &str, module: Address, recorded: Option<B256>, pinned: B256, now: B256, withdrawn: Option<&String>) -> Option<String> {
    match (withdrawn, recorded) {
        (Some(reason), _) => Some(format!("the {what} {module} is withdrawn ({reason})")),
        (None, None) => {
            let whose = match owner_core::facts::recorded_as(chain_id, module) {
                Some(key) => format!("this build's deployments have it as `{key}`, and the build reads the current {what} alone"),
                None => format!("this build's deployments record no such {what}"),
            };
            Some(format!("what the {what} {module} (code hash {pinned} pinned) reads is not known here: {whose}"))
        }
        (None, Some(recorded)) if recorded != pinned => {
            Some(format!("the mandate pins the {what} {module} with the code hash {pinned}, and this build recorded {recorded} for it"))
        }
        // the policy holds the pin at each call; said here, since the chain can be read now
        (None, Some(_)) if now != pinned => {
            Some(format!("the code at the {what} {module} has the hash {now} now, and the mandate pins {pinned}: the policy refuses its calls"))
        }
        (None, Some(_)) => None,
    }
}

/// The Keccak-256 hash of the code at `address` now.
async fn code_hash(provider: &DynProvider, address: Address) -> Result<B256> {
    Ok(keccak256(provider.get_code_at(address).await?))
}

/// Reads the mandate of the permission `id` of `account`. An error where
/// there is nothing to read as a mandate (no code, not a Kernel account of
/// this build's deployments, the permission not installed, its install not
/// found); otherwise the mandate with what could not be established.
/// `from_block` as `permission show --installed --from-block`.
pub async fn read(provider: &DynProvider, account: Address, id: PermissionId, from_block: Option<u64>) -> Result<Read> {
    read_led(provider, account, id, from_block, Lead::default()).await
}

/// What a read starts from where it came by an agent's id: the lines and
/// the open points of the registry's side, and the policy the agent's
/// registration file names for the permission.
#[derive(Default)]
struct Lead {
    text: String,
    missing: Vec<(Kind, String)>,
    policy: Option<Address>,
}

/// `permission read --agent-id`: the mandate of the agent `agent_id` of an
/// ERC-8004 identity registry. The registry gives the agent's wallet and
/// its URI; the registration file is the one the URI carries, or the one the
/// caller fetched (`given`: its place and its bytes), and its one mandate
/// entry has to name that wallet on this chain. Then the permission is read
/// as [`read`] reads it, with the policy the file names held against the
/// chain's.
pub async fn read_agent(provider: &DynProvider, registry: Option<Address>, agent_id: u64, given: Option<(&str, &[u8])>, from_block: Option<u64>) -> Result<Read> {
    let chain_id = provider.get_chain_id().await?;
    let registry = identity::registry_on(chain_id, registry)?;
    let (code, code_read) = identity::code_of(provider, chain_id, registry, &identity::IDENTITY_REGISTRY).await?;
    let id = U256::from(agent_id);
    let reg = IIdentityRegistry::new(registry, provider.clone());
    let owner = reg.ownerOf(id).call().await.with_context(|| format!("the registry {registry} has no agent {agent_id}"))?;
    let wallet = reg.getAgentWallet(id).call().await.context("getAgentWallet")?;
    if wallet.is_zero() {
        bail!(
            "the registry {registry} holds no wallet for the agent {agent_id}, whose token {owner} holds: none was set when it was \
             registered, or the token has moved since and its holder has bound none. Nothing ties the agent to an account, and no \
             mandate is read"
        );
    }
    let uri = reg.tokenURI(id).call().await.context("tokenURI")?;
    let (file, carried) = identity::file_of(&uri, given.map(|(_, bytes)| bytes))?;
    let entry = identity::mandate_entry(&file)?;
    // the one thing that ties a file to the agent: it names the account the registry holds as the wallet
    if entry.chain_id != chain_id || entry.account != wallet {
        bail!(
            "the agent's registration file names the mandate of {} on chain {}, and the registry holds {wallet} as the wallet of \
             the agent {agent_id} on chain {chain_id}: a file can name any account, and this one says nothing about the agent",
            entry.account,
            entry.chain_id
        );
    }

    let mut lead = Lead { policy: Some(entry.policy), ..Lead::default() };
    let out = &mut lead.text;
    writeln!(out, "agent:          {agent_id} in the identity registry {registry} on chain {chain_id}")?;
    let why = (!code_read).then(|| format!("the identity registry {registry} runs {code}: the agent's wallet and its URI are that code's word"));
    writeln!(out, "{}registry        {code}", mark(&mut lead.missing, Kind::RegistryCode, why))?;
    // the token's holder sets the URI: where that is not the wallet, the file is not the account's own word
    let whose = if owner == wallet {
        "the wallet itself"
    } else {
        "not the wallet: this address sets the agent's URI, and so which of the wallet's permissions the file names"
    };
    writeln!(out, "      owner           {owner}, {whose}")?;
    writeln!(out, "      wallet          {wallet}, the account read below")?;
    let hash = keccak256(&file);
    let why = match (carried, given) {
        (false, Some((place, _))) => Some(format!(
            "the agent's registration file was given ({place}): the registry holds its URI {} and no hash of the file, so that \
             this is the file at that URI is the caller's word",
            uri.escape_debug()
        )),
        _ => None,
    };
    let from = if carried { "carried by the agent's URI itself".to_string() } else { format!("given, for the URI {}", uri.escape_debug()) };
    writeln!(out, "{}file            {} bytes, keccak256 {hash}, {from}", mark(&mut lead.missing, Kind::RegistrationFile, why), file.len())?;
    writeln!(out, "      names           the permission {} under the policy {}", entry.permission, entry.policy)?;

    let agent = json!({
        "registry": registry.to_string(),
        "registryCodeRead": code_read,
        "agentId": agent_id,
        "owner": owner.to_string(),
        "wallet": wallet.to_string(),
        "uri": if carried { Value::Null } else { json!(uri) },
        "file": { "carriedByUri": carried, "bytes": file.len(), "keccak256": hash },
        "names": { "permissionId": entry.permission, "policy": entry.policy.to_string() },
    });
    let mut found = read_led(provider, wallet, entry.permission, from_block, lead).await?;
    if let Value::Object(map) = &mut found.json {
        map.insert("agent".into(), agent);
    }
    Ok(found)
}

async fn read_led(provider: &DynProvider, account: Address, id: PermissionId, from_block: Option<u64>, lead: Lead) -> Result<Read> {
    let chain_id = provider.get_chain_id().await?;
    let facts = owner_core::facts::for_chain(chain_id);
    let Some(entry_point) = facts.entry_point else {
        bail!(
            "this build has no deployments file for chain {chain_id} (it has: {}): it knows no code there, so nothing a mandate on \
             that chain names could be held to this repository's deployments",
            owner_core::facts::chains().iter().map(u64::to_string).collect::<Vec<_>>().join(", ")
        );
    };
    let id32 = B256::right_padding_from(id.as_slice());
    let Lead { text: mut out, mut missing, policy: named } = lead;

    // ---- the account's own code: nothing is asked of an account that is not Kernel's
    let code = provider.get_code_at(account).await?;
    if code.is_empty() {
        bail!(
            "no code at {account} on chain {chain_id}: there is no account there. An account's address is known before the \
             operation that creates it, so this can be one that was never used"
        );
    }
    if code.len() == 23 && code.starts_with(&[0xef, 0x01, 0x00]) {
        bail!(
            "{account} is a key's own address that runs the code of {} (EIP-7702): that key signs any transaction from it, \
             whatever a mandate on it says. Nothing is read",
            Address::from_slice(&code[3..])
        );
    }
    let proxy = keccak256(&code);
    if proxy != ACCOUNT_PROXY_CODE {
        bail!(
            "the code at {account} (code hash {proxy}) is not the proxy Kernel's factory creates an account as (code hash \
             {ACCOUNT_PROXY_CODE}): it is not read as a Kernel account, and what it would answer about a permission is not shown"
        );
    }
    let implementation = Address::from_word(B256::from(provider.get_storage_at(account, IMPLEMENTATION_SLOT.into()).await?));
    if owner_core::facts::recorded_as(chain_id, implementation).as_deref() != Some("kernel") {
        bail!(
            "the account {account} runs the code at {implementation}, which is not the Kernel implementation of this build's \
             deployments for chain {chain_id}: what that code does with a permission is not known here, and nothing is shown"
        );
    }
    writeln!(out, "account:        {account} on chain {chain_id}")?;
    writeln!(out, "  ok code            Kernel's account proxy (code hash {proxy}), running {implementation}: `kernel` in this build's deployments")?;
    writeln!(out, "permission:     {id}")?;

    // ---- the permission as Kernel holds it (AK8-05): a signer alone, or a flag, is not a mandate
    let pc = IKernel::new(account, provider.clone()).permissionConfig(id).call().await?;
    if pc.signer.is_zero() {
        bail!("the permission {id} is not installed on the account {account}: the account holds no agent key under that id");
    }
    if !pc.permissionFlag.is_zero() {
        // `ValidationManager`: `PermissionNotAlllowedForUserOp`, `PermissionNotAlllowedForSignature`
        let why = format!(
            "the permission's flag is {}: Kernel refuses the permission where the flag says so (0x0001 user operations, 0x0002 \
             signatures), so the agent's key does not act that way under it, whatever the terms allow",
            pc.permissionFlag
        );
        writeln!(out, "{}permission flag {}", mark(&mut missing, Kind::Flag, Some(why)), pc.permissionFlag)?;
    }
    // ended by its nonce (`invalidateNonce`) or by taking back the right to `execute`: Kernel's own
    // record of the permission stays as it was, and so does the policy's
    let kernel_view = IKernel::new(account, provider.clone());
    let vid = kernel::permission_vid(id);
    let (nonce, valid_from) = (kernel_view.validationConfig(vid).call().await?.nonce, kernel_view.validNonceFrom().call().await?);
    let ended = if nonce < valid_from {
        Some(format!(
            "the account's owner has ended the permission: it was installed at the account's nonce {nonce}, and the account takes nothing \
             from before {valid_from}. Kernel refuses every operation and every signature under it"
        ))
    } else if !kernel_view.isAllowedSelector(vid, IKernel::executeCall::SELECTOR.into()).call().await? {
        Some(
            "the permission has no right to the account's `execute`: Kernel refuses the agent's operations under it. A signature for \
             what was registered before still counts"
                .to_string(),
        )
    } else {
        None
    };
    if ended.is_some() {
        writeln!(out, "{}in force        no: what follows is what the permission held", mark(&mut missing, Kind::NotInForce, ended))?;
    }
    let policy = match pc.policyData.as_slice() {
        [] => None,
        [one] => Some((Address::from_slice(&one[2..]), [one[0], one[1]])),
        more => bail!("the permission {id} has {} policy modules: this reads a permission with one, as this repository installs it", more.len()),
    };

    // ---- the signer module and, where it is this build's, the key it holds
    let signer_code = code_hash(provider, pc.signer).await?;
    let why = signer_gap(&facts, pc.signer);
    let signer_known = why.is_none();
    writeln!(
        out,
        "{}signer          {} code hash {signer_code}: {}",
        mark(&mut missing, Kind::UnknownCode, why),
        pc.signer,
        recorded_text(chain_id, pc.signer)
    )?;
    // an unknown module answers a view as it likes: its key is not asked for
    let on_key = match signer_known {
        true => {
            let key = IP256SignerView::new(pc.signer, provider.clone()).publicKeys(id32, account).call().await?;
            Some(hw_signer::PublicKey { x: key.x.0, y: key.y.0 })
        }
        false => None,
    };

    // the account's root is bound by no mandate
    let root = kernel_view.rootValidator().call().await?;
    let root_module = Address::from_slice(&root[1..]);
    let why = if root == vid {
        Some("the permission is the account's root: Kernel holds the root to no list of functions, so the agent's key can do more than the terms say".to_string())
    } else if on_key.is_some()
        && root == kernel::validator_id(root_module)
        && owner_core::facts::recorded_as(chain_id, root_module).is_some_and(|key| key.starts_with("p256Validator"))
    {
        let held = IP256ValidatorView::new(root_module, provider.clone()).publicKeys(account).call().await?;
        (on_key == Some(hw_signer::PublicKey { x: held.x.0, y: held.y.0 }))
            .then(|| "the agent's key is the key of the account's root as well: with it any call of the account can be signed, whatever the terms say".to_string())
    } else {
        None
    };
    if why.is_some() {
        writeln!(out, "{}account's root  the agent's own key", mark(&mut missing, Kind::Root, why))?;
    }

    // Without a policy, or with one Kernel passes over (`ValidationManager`: a policy whose
    // flag says so is not asked), the install's terms are not what the account enforces: they
    // are not read, so that nothing below could be taken for a limit
    let unenforced = |mut out: String, missing: Vec<(Kind, String)>| {
        if let Some(key) = &on_key {
            let _ = writeln!(out, "      agent key       {}", key_text(key, "                      "));
        }
        out.push_str("The permission's terms are not read: whatever its install says, the account does not hold the agent's key to it.\n");
        finish(out, missing, false, json!({ "chainId": chain_id, "account": account.to_string(), "permissionId": id, "policy": null }))
    };
    let Some((policy, policy_flag)) = policy else {
        let why = "the permission has no policy: the agent's key signs any call of the account".to_string();
        writeln!(out, "{}policy          NONE: the permission holds an agent key and no policy. That key signs any call of the account", mark(&mut missing, Kind::NoPolicy, Some(why)))?;
        return Ok(unenforced(out, missing));
    };
    let policy_code = code_hash(provider, policy).await?;
    let why = policy_gap(&facts, policy, policy_code);
    writeln!(out, "{}policy          {policy} code hash {policy_code}: {}", mark(&mut missing, Kind::UnknownCode, why), recorded_text(chain_id, policy))?;
    // by an agent's id: the registration file named a policy for this permission
    if let Some(named) = named.filter(|named| *named != policy) {
        let why = format!(
            "the agent's registration file names the policy {named} for the permission {id}, and the account holds it under \
             {policy}: the file is of another install than the one read"
        );
        writeln!(out, "{}file's policy   {named}: not the policy above", mark(&mut missing, Kind::NotConfirmed, Some(why)))?;
    }
    if policy_flag != [0, 0] {
        let why = format!(
            "the policy's entry carries the flag 0x{}: Kernel passes over the policy where the flag says so (0x0001 user operations, 0x0002 signatures)",
            hex::encode(policy_flag)
        );
        writeln!(out, "{}policy flag     0x{}", mark(&mut missing, Kind::Flag, Some(why)), hex::encode(policy_flag))?;
        return Ok(unenforced(out, missing));
    }

    // ---- the last install, from the transaction that made it
    let reader = Reader { provider: provider.clone(), chain_id, account, entry_point, factories: Vec::new() };
    let Some((found, hash, block, scanned)) = reader.find_install(id, from_block).await? else {
        bail!("the permission {id} is not installed on the account {account}");
    };
    if found != policy {
        bail!("the permission's policy changed while it was read ({policy}, then {found}): read it again");
    }
    let data = reader.installed_data(id, policy, hash, block).await?;
    let Installed { terms, scanned, .. } = reader
        .read_install(id, policy, hash, block, scanned)
        .await
        .with_context(|| format!("the policy {policy} is {}", recorded_text(chain_id, policy)))?;
    writeln!(out, "installed:      by the transaction {hash} (block {block}); each entry of it is read back from the chain")?;

    // the agent's key: the one the install gave the signer, and the one the signer holds now
    let entries = Vec::<Bytes>::abi_decode(&data).unwrap_or_default();
    let installed_key = entries
        .iter()
        .find(|e| e.get(2..22) == Some(pc.signer.as_slice()))
        .and_then(|e| e.get(22..))
        .filter(|init| init.len() == 64)
        .map(|init| hw_signer::PublicKey { x: init[..32].try_into().unwrap_or_default(), y: init[32..].try_into().unwrap_or_default() });
    match (&on_key, &installed_key) {
        (Some(now), Some(then)) => {
            let why = (now != then).then(|| "the signer holds another key now than the install gave it".to_string());
            writeln!(out, "{}agent key       {}", mark(&mut missing, Kind::NotConfirmed, why), key_text(now, "                      "))?;
        }
        (Some(now), None) => {
            let why = "the install's entry for the signer is not a P-256 key, so the key the signer holds is not held to it".to_string();
            writeln!(out, "{}agent key       {}", mark(&mut missing, Kind::NotConfirmed, Some(why)), key_text(now, "                      "))?;
        }
        // said at the signer's line: nothing is asked of a module this build does not know
        (None, _) => writeln!(out, "      agent key       not read: the signer module is not this build's")?,
    }

    // ---- the mandate's own numbers: `configs(account, id)`, a word each
    let raw = provider.call(reader.configs_request(policy, id32)).await?;
    let word = |i: usize| raw.chunks_exact(32).nth(i).map(U256::from_be_slice).unwrap_or_default();
    let (until, epoch, max, budget, after) = (word(0), word(1), word(2), word(3), word(5));
    // as `permission show` says it: how many times the id was uninstalled on this policy before
    writeln!(out, "      installation    {epoch} of this id on this policy")?;
    let mut number = |label: &str, text: String, chain: U256, install: U256| {
        let why = (chain != install).then(|| format!("{label}: the install says {install} and the chain holds {chain} now"));
        writeln!(out, "{}{label:<16}{text}", mark(&mut missing, Kind::NotConfirmed, why))
    };
    number("validAfter", format!("{} ({})", terms.valid_after, when(terms.valid_after)), after, U256::from(terms.valid_after))?;
    number("validUntil", format!("{} ({})", terms.valid_until, when(terms.valid_until)), until, U256::from(terms.valid_until))?;
    number("maxValuePerOp", format!("{} wei of the native token in one operation", terms.max_value), max, terms.max_value)?;
    let per = match &terms.trading {
        Some((period, _)) if *period != 0 => format!("in each period of {period} s"),
        _ => "over the mandate's life".to_string(),
    };
    number("budget", format!("{} wei {per}: native value, and the gas of the operations the account pays for itself", terms.budget), budget, terms.budget)?;
    let now = provider.get_block_by_number(BlockNumberOrTag::Latest).await?.context("the RPC has no latest block")?.header.timestamp;
    if !until.is_zero() && until < U256::from(now) {
        let why = format!("the mandate's window ended on {}: the policy refuses every operation under it", when(terms.valid_until));
        writeln!(out, "{}in force        no: the window is over", mark(&mut missing, Kind::NotInForce, Some(why)))?;
    }

    // ---- every entry of the install, read back
    let mut domains = Vec::new();
    let mut venues = Vec::new();
    let mut judges = Vec::new();
    for entry in reader.entries(id, policy, &terms).await? {
        let mut why = (entry.held == Some(false)).then(|| format!("{} {}: in the install, and the chain does not confirm it now", entry.label, entry.what));
        // an entry the chain does not confirm is said as that, whatever its module's code is
        let kind = match (&why, &entry.key) {
            (None, EntryKey::Venue(_) | EntryKey::ShapeJudge(_)) => Kind::UnknownCode,
            _ => Kind::NotConfirmed,
        };
        let mut note = String::new();
        // what stays open after the line, whatever the line says
        let mut beyond = None;
        match &entry.key {
            EntryKey::NoPayees { open, .. } => {
                // the mandate's own content, whichever it is: said, with the weight an open one has
                writeln!(out, "{}{:<16}{}", if *open { " OPEN " } else { "      " }, entry.label, entry.what)?;
                continue;
            }
            EntryKey::Token(token) => {
                if let Some(domain) = terms.tokens.iter().find(|t| t.0 == *token).map(|t| t.3).filter(|domain| !domain.is_zero()) {
                    let gap = domain_gap(provider, chain_id, &facts, *token, domain).await?;
                    note = format!(", its payments under the signing domain {domain}, {}the token's own", if gap.is_some() { "NOT " } else { "" });
                    domains.push(json!({ "token": token.to_string(), "domain": domain, "tokensOwn": gap.is_none() }));
                    why = why.or(gap);
                }
            }
            EntryKey::Venue(decoder) => {
                let (pinned, config) = terms.trading.iter().flat_map(|t| &t.1).find(|v| v.0 == *decoder).map(|v| (v.1, v.2)).unwrap_or_default();
                let now = code_hash(provider, *decoder).await?;
                let known = facts.venues.get(decoder);
                note = format!(": {}{}", known.map(|v| format!("{}, ", v.name)).unwrap_or_default(), recorded_text(chain_id, *decoder));
                why = why.or_else(|| pinned_gap(chain_id, "venue decoder", *decoder, known.map(|v| v.code_hash), pinned, now, facts.withdrawn.get(decoder)));
                venues.push(json!({ "decoder": decoder.to_string(), "codeHash": pinned, "configHash": config, "recordedAs": owner_core::facts::recorded_as(chain_id, *decoder) }));
                // a venue's terms are in the owner's config: the chain has their hash
                beyond = Some(format!(
                    "what the agent may do at the venue {decoder}: its terms (tokens, prices, amounts, recipients) are on chain only as the hash \
                     {config}. The account's owner has them in the config, and `permission show` with that config holds them to this hash"
                ));
            }
            EntryKey::ShapeJudge(judge) => {
                let pinned = terms.shapes.iter().find(|s| s.0 == *judge).map(|s| s.1).unwrap_or_default();
                let now = code_hash(provider, *judge).await?;
                let known = facts.shape_judges.get(judge);
                note = format!(": {}{}", known.map(|j| format!("{}, ", j.name)).unwrap_or_default(), recorded_text(chain_id, *judge));
                why = why.or_else(|| pinned_gap(chain_id, "shape judge", *judge, known.map(|j| j.code_hash), pinned, now, facts.withdrawn.get(judge)));
                judges.push(json!({ "judge": judge.to_string(), "codeHash": pinned, "recordedAs": owner_core::facts::recorded_as(chain_id, *judge) }));
            }
            _ => {}
        }
        writeln!(out, "{}{:<16}{}{note}", mark(&mut missing, kind, why), entry.label, entry.what)?;
        missing.extend(beyond.map(|what| (Kind::OffChain, what)));
    }
    if let Some(carry) = terms.carry {
        writeln!(
            out,
            "      continues       the permission {} on the policy {} (its installation {}): its spent amounts where the budget \
             period is the same, its totals whatever the period. That policy is {}",
            PermissionId::from_slice(&carry.id[..4]),
            carry.policy,
            carry.epoch,
            recorded_text(chain_id, carry.policy)
        )?;
    }

    // ---- the guardian and what is paused: a pause refuses, it never allows
    let guard = IAgentPolicyGuardian::new(policy, provider.clone());
    let guardian = answer(guard.guardian(account, id32).call().await)?.filter(|g| !g.is_zero());
    writeln!(out, "      guardian        {}", guardian.map_or("none".to_string(), |g| format!("{g}: it may pause a venue or a shape judge of this mandate, and lift its own pause")))?;
    let mut paused = Vec::new();
    for module in terms.trading.iter().flat_map(|t| &t.1).map(|v| v.0).chain(terms.shapes.iter().map(|s| s.0)) {
        if let Some(line) = pause_line(provider, policy, account, id32, module).await? {
            writeln!(out, "{line}")?;
            paused.push(module);
        }
    }
    writeln!(out, "{}", install_note(from_block, scanned))?;

    let json = json!({
        "chainId": chain_id,
        "account": account.to_string(),
        "permissionId": id,
        "install": { "transaction": hash, "block": block, "installation": epoch.to_string() },
        "modules": {
            "account": { "implementation": implementation.to_string(), "recordedAs": "kernel" },
            "policy": { "address": policy.to_string(), "codeHash": policy_code, "recordedAs": owner_core::facts::recorded_as(chain_id, policy) },
            "signer": { "address": pc.signer.to_string(), "codeHash": signer_code, "recordedAs": owner_core::facts::recorded_as(chain_id, pc.signer) },
            "venues": venues,
            "shapeJudges": judges,
        },
        "agentPublicKey": on_key.map(|k| json!({ "x": format!("0x{}", hex::encode(k.x)), "y": format!("0x{}", hex::encode(k.y)) })),
        "x402Domains": domains,
        "policy": config_form(&terms),
        "guardian": guardian.map(|g| g.to_string()),
        "paused": paused.iter().map(Address::to_string).collect::<Vec<_>>(),
    });
    Ok(finish(out, missing, !terms.shapes.is_empty(), json))
}

/// Why the signing domain `domain` a mandate holds for the x402 payments of
/// `token` is not the token's own; `None` where it is: the one this build
/// has for the token, or the one its name, its version and its own address
/// give. The policy signs under the domain, so the domain and not the
/// token's address decides which token a payment moves (#779). The token's
/// `DOMAIN_SEPARATOR()` is not asked: it can answer with another's.
async fn domain_gap(provider: &DynProvider, chain_id: u64, facts: &Facts, token: Address, domain: B256) -> Result<Option<String>> {
    if facts.tokens.get(&token).is_some_and(|t| t.domain == domain) {
        return Ok(None);
    }
    let view = ITokenName::new(token, provider.clone());
    // an answer that is no text is no name
    let text = |said: std::result::Result<String, alloy::contract::Error>| match said {
        Err(alloy::contract::Error::AbiError(_)) => Ok(None),
        said => answer(said),
    };
    let (name, version) = (text(view.name().call().await)?, text(view.version().call().await)?);
    if let (Some(name), Some(version)) = (&name, &version) {
        if eip712_domain(name, version, chain_id, token) == domain {
            return Ok(None);
        }
    }
    Ok(Some(foreign_domain(facts, token, domain, name.is_some() && version.is_some())))
}

/// What is said of a signing domain that is not established to be the token's.
fn foreign_domain(facts: &Facts, token: Address, domain: B256, named: bool) -> String {
    let whose = match facts.tokens.iter().find(|(_, t)| t.domain == domain) {
        Some((other, t)) => format!("it is that of {} ({other})", t.symbol),
        None if named => "the token's name, version and address give another".to_string(),
        None => "the token does not say the name and the version its own is made of".to_string(),
    };
    format!(
        "the signing domain {domain} the mandate holds for x402 payments in {token} is not established to be that token's: {whose}. \
         A payment registered under this limit moves the token the domain belongs to"
    )
}

/// A time of a mandate as its number and in UTC; 0 is "no bound".
fn when(time: u64) -> String {
    match time {
        0 => "no bound".to_string(),
        t => crate::review::utc(t),
    }
}

/// The closing lines: what was not established, or that nothing was left
/// open; for a mandate with a shape judge, what its line rests on; and in
/// any case whom the mandate does not bind.
fn finish(mut text: String, not_established: Vec<(Kind, String)>, judged: bool, mut json: Value) -> Read {
    if not_established.is_empty() {
        text.push_str(
            "Every entry above is in the permission's last install, the chain confirms it now, and the account, the policy and the \
             signer are code of this build's deployments.\n",
        );
    } else {
        text.push_str(&format!("NOT ESTABLISHED ({}):\n", not_established.len()));
        for (_, why) in &not_established {
            text.push_str(&format!("  - {why}\n"));
        }
    }
    if judged {
        text.push_str("The policy has no view of the shape judges it holds: their lines rest on the install and on the code at their addresses now.\n");
    }
    text.push_str(
        "This is what the agent's key may do under this permission. The account's owner can change or end it at any time, and the \
         owner's own key and any other permission of the account are not bound by it.\n",
    );
    if let Value::Object(map) = &mut json {
        let items: Vec<Value> = not_established.iter().map(|(kind, what)| json!({ "kind": kind.word(), "what": what })).collect();
        map.insert("notEstablished".into(), json!(items));
    }
    Read { text, json, not_established }
}

#[cfg(test)]
mod tests {
    use alloy::primitives::{address, b256, Address, FixedBytes, U256};
    use owner_core::kernel::Totals;
    use owner_core::review::MandateTerms;
    use serde_json::json;

    use super::{config_form, foreign_domain, pinned_gap, policy_gap, signer_gap};

    const TOKEN: Address = address!("00000000000000000000000000000000000000a1");
    const OTHER: Address = address!("00000000000000000000000000000000000000a2");
    const THIRD: Address = address!("00000000000000000000000000000000000000a3");
    // (an address with letters in it: its checksum has both cases)
    const PAYEE: Address = address!("000000000000000000000000000000000000bEEF");
    const TRANSFER: FixedBytes<4> = FixedBytes([0xa9, 0x05, 0x9c, 0xbb]);
    const ID_TRANSFER: FixedBytes<4> = FixedBytes([0x09, 0x5b, 0xcd, 0xb6]);

    fn terms() -> MandateTerms {
        MandateTerms {
            allow: vec![],
            max_value: U256::from(7),
            budget: U256::from(70),
            valid_until: 2_000_000_000,
            valid_after: 0,
            tokens: vec![],
            payees: vec![],
            trading: None,
            ids: vec![],
            shapes: vec![],
            native_face: None,
            carry: None,
            totals: Totals::default(),
            max_fee_per_gas: 0,
            paymasters: vec![],
        }
    }

    /// The least mandate: the four numbers, and no key of a part it does not have.
    #[test]
    fn a_mandate_of_numbers_alone_has_the_configs_four_and_empty_lists() {
        assert_eq!(
            config_form(&terms()),
            json!({ "allow": [], "maxValuePerOp": "7", "budget": "70", "validUntil": 2_000_000_000u64, "validAfter": 0, "tokens": [] })
        );
    }

    /// Each part of a mandate in the form a config states it: amounts as
    /// decimal text, a selector as hex, a total beside the limit it belongs
    /// to, x402 only where the install has a signing domain.
    #[test]
    fn every_part_of_a_mandate_is_written_as_a_config_states_it() {
        let domain = b256!("71f17a3b2ff373b803d70a5a07c046c1a2bc8e89c09ef722fcb047abe94c9818");
        let id = U256::from(5);
        let read = config_form(&MandateTerms {
            allow: vec![(TOKEN, TRANSFER), (THIRD, ID_TRANSFER)],
            valid_after: 1_900_000_000,
            tokens: vec![(TOKEN, U256::from(1), U256::from(2), domain), (OTHER, U256::from(3), U256::from(4), Default::default())],
            payees: vec![(TOKEN, vec![PAYEE]), (owner_core::kernel::id_asset(THIRD, id), vec![PAYEE, OTHER])],
            trading: Some((604_800, vec![(OTHER, Default::default(), Default::default())])),
            ids: vec![(THIRD, id, U256::from(8), U256::from(9))],
            native_face: Some((TOKEN, 6)),
            totals: Totals { native: 700, tokens: vec![(TOKEN, 20)], ids: vec![(THIRD, id, 90)] },
            max_fee_per_gas: 100_000_000_000,
            paymasters: vec![(PAYEE, Address::ZERO, 0), (OTHER, TOKEN, 3_000_000_000)],
            ..terms()
        });
        assert_eq!(
            read,
            json!({
                "allow": [{ "target": TOKEN.to_string(), "selector": "0xa9059cbb" }, { "target": THIRD.to_string(), "selector": "0x095bcdb6" }],
                "maxValuePerOp": "7",
                "budget": "70",
                "total": "700",
                "validUntil": 2_000_000_000u64,
                "validAfter": 1_900_000_000u64,
                "tokens": [
                    { "token": TOKEN.to_string(), "maxPerOp": "1", "budget": "2", "total": "20", "x402": true, "payees": [PAYEE.to_string()] },
                    { "token": OTHER.to_string(), "maxPerOp": "3", "budget": "4", "payees": "none" },
                ],
                "period": 604_800,
                "tokenIds": [{ "token": THIRD.to_string(), "id": "5", "maxPerOp": "8", "budget": "9", "total": "90", "payees": [PAYEE.to_string(), OTHER.to_string()] }],
                "nativeFace": { "token": TOKEN.to_string(), "decimals": 6 },
                "maxFeePerGas": "100000000000",
                "paymasters": [{ "paymaster": PAYEE.to_string() }, { "paymaster": OTHER.to_string(), "token": TOKEN.to_string(), "price": "3000000000" }],
            })
        );
        // a venue is not in the form: a config holds its terms, and the install their hash
        assert!(read.get("venues").is_none());
        // an address is written checksummed, as the deployments files and the configs write it
        assert_eq!(read["paymasters"][0]["paymaster"], json!("0x000000000000000000000000000000000000bEEF"));
    }

    /// The policy of a permission against the build's deployments, on Base
    /// Sepolia: the current policy with the code recorded for it and with
    /// other code, an earlier instance, an address in no file, and a mark of
    /// withdrawal. Broken once on purpose (every address taken as known):
    /// this fails.
    #[test]
    fn a_policy_is_relied_on_only_as_the_builds_current_one_with_its_recorded_code() {
        let facts = owner_core::facts::for_chain(84532);
        let policy = address!("a644A43C5D1AdF2fa719A3eF4892751fFA8918f8");
        let recorded = facts.carry_policy_modules[&policy].expect("the current policy's code hash is recorded");
        assert_eq!(policy_gap(&facts, policy, recorded), None);
        let other = b256!("00000000000000000000000000000000000000000000000000000000000000c0");
        let why = policy_gap(&facts, policy, other).expect("other code at the policy's address");
        assert!(why.contains(&other.to_string()) && why.contains(&recorded.to_string()), "{why}");
        // the instance of the redeploy before: recorded under a versioned key, and not read
        let earlier = address!("1fCc37F0227046d939cccb04D7Fb89C1774603B4");
        assert_eq!(owner_core::facts::recorded_as(84532, earlier).as_deref(), Some("agentPolicyV17"));
        for unknown in [earlier, TOKEN, Address::ZERO] {
            let why = policy_gap(&facts, unknown, recorded).expect("not the build's policy");
            assert!(why.contains("not the policy of this build's deployments"), "{why}");
        }
        let mut marked = owner_core::facts::for_chain(84532);
        marked.withdrawn.insert(policy, "a finding".to_string());
        assert_eq!(policy_gap(&marked, policy, recorded), Some(format!("the policy {policy} is withdrawn (a finding)")));
        // a chain the build has no file of knows no policy
        assert!(policy_gap(&owner_core::facts::for_chain(1), policy, recorded).is_some());
    }

    /// #779: a signing domain that is not the token's own is said with the token it belongs to,
    /// where the build knows that token.
    #[test]
    fn a_foreign_signing_domain_is_said_with_the_token_it_belongs_to() {
        let facts = owner_core::facts::for_chain(84532);
        let (usdc, known) = facts.tokens.iter().find(|(_, t)| t.symbol == "USDC").expect("the build knows USDC on Base Sepolia");
        let said = foreign_domain(&facts, TOKEN, known.domain, true);
        assert!(said.contains(&format!("x402 payments in {TOKEN} is not established to be that token's: it is that of USDC ({usdc})")), "{said}");
        let other = b256!("00000000000000000000000000000000000000000000000000000000000000aa");
        assert!(foreign_domain(&facts, TOKEN, other, true).contains("name, version and address give another"));
        assert!(foreign_domain(&facts, TOKEN, other, false).contains("does not say the name and the version"));
    }

    /// The signer likewise: this build's, another module, a withdrawn one.
    #[test]
    fn a_signer_is_relied_on_only_as_the_builds_own() {
        let facts = owner_core::facts::for_chain(84532);
        let signer = address!("De183670683619450b54123e5E922a8A59750493");
        assert_eq!(signer_gap(&facts, signer), None);
        for unknown in [TOKEN, Address::ZERO, address!("a644A43C5D1AdF2fa719A3eF4892751fFA8918f8")] {
            assert!(signer_gap(&facts, unknown).expect("not the build's signer").contains("not this build's signer"));
        }
        let mut marked = owner_core::facts::for_chain(84532);
        marked.withdrawn.insert(signer, "a finding".to_string());
        assert!(signer_gap(&marked, signer).expect("withdrawn").contains("is withdrawn (a finding)"));
    }

    /// A module a mandate pins by its code hash: relied on where the build
    /// recorded that hash for it and the chain holds that code now; each of
    /// the other four states has its own reason.
    #[test]
    fn a_pinned_module_is_relied_on_only_with_the_code_recorded_pinned_and_on_chain() {
        let a = b256!("00000000000000000000000000000000000000000000000000000000000000aa");
        let b = b256!("00000000000000000000000000000000000000000000000000000000000000bb");
        assert_eq!(pinned_gap(1, "venue decoder", TOKEN, Some(a), a, a, None), None);
        let gap = |recorded, pinned, now, withdrawn: Option<&String>| pinned_gap(1, "venue decoder", TOKEN, recorded, pinned, now, withdrawn).expect("a gap");
        assert!(gap(None, a, a, None).contains("this build's deployments record no such venue decoder"));
        assert!(gap(Some(b), a, a, None).contains(&format!("pins the venue decoder {TOKEN} with the code hash {a}, and this build recorded {b}")));
        assert!(gap(Some(a), a, b, None).contains(&format!("has the hash {b} now, and the mandate pins {a}")));
        let reason = "a finding".to_string();
        assert_eq!(gap(Some(a), a, a, Some(&reason)), format!("the venue decoder {TOKEN} is withdrawn (a finding)"));
        // an earlier instance is named as the deployments file has it, and not said to be in none (#779)
        let earlier = pinned_gap(11155111, "venue decoder", address!("085883DD35e12d32de2F4f9d8CeFBE663ffa7cB0"), None, a, a, None).expect("a gap");
        assert!(earlier.contains("have it as `cowSwapDecoderV1`, and the build reads the current venue decoder alone") && !earlier.contains("record no such"), "{earlier}");
        // every venue decoder and shape judge of the build's deployments passes with its own hash
        let mut seen = 0;
        for chain in owner_core::facts::chains() {
            let facts = owner_core::facts::for_chain(chain);
            for (decoder, venue) in &facts.venues {
                let hash = venue.code_hash;
                assert_eq!(pinned_gap(chain, "venue decoder", *decoder, Some(hash), hash, hash, facts.withdrawn.get(decoder)), None, "{decoder} on {chain}");
                seen += 1;
            }
            for (judge, known) in &facts.shape_judges {
                let hash = known.code_hash;
                assert_eq!(pinned_gap(chain, "shape judge", *judge, Some(hash), hash, hash, facts.withdrawn.get(judge)), None, "{judge} on {chain}");
                seen += 1;
            }
        }
        assert!(seen > 0, "the build's deployments name venues and judges");
    }

    /// A token or an id without a payee list is "none" while the install
    /// names no recipient of it, and "anyone" where it does: a transfer of
    /// it on the allow-list, or x402 in the token (#514).
    #[test]
    fn a_token_without_a_list_is_none_or_anyone_by_what_the_install_allows() {
        let payees = |terms: &MandateTerms, list: &str| config_form(terms)[list][0]["payees"].clone();
        let token = |domain| MandateTerms { tokens: vec![(TOKEN, U256::from(1), U256::from(2), domain)], ..terms() };
        assert_eq!(payees(&token(Default::default()), "tokens"), json!("none"));
        // x402 in it: the seller is whoever the server names
        assert_eq!(payees(&token(b256!("0000000000000000000000000000000000000000000000000000000000000001")), "tokens"), json!("anyone"));
        // its transfer on the allow-list; another token's transfer leaves it closed
        let with = |target| MandateTerms { allow: vec![(target, TRANSFER)], ..token(Default::default()) };
        assert_eq!(payees(&with(TOKEN), "tokens"), json!("anyone"));
        assert_eq!(payees(&with(OTHER), "tokens"), json!("none"));
        // an id: ERC-6909's transfer of its contract opens it, an ERC-20 transfer's selector does not
        let of = |allow| MandateTerms { allow, ids: vec![(THIRD, U256::from(5), U256::from(8), U256::from(9))], ..terms() };
        assert_eq!(payees(&of(vec![]), "tokenIds"), json!("none"));
        assert_eq!(payees(&of(vec![(THIRD, ID_TRANSFER)]), "tokenIds"), json!("anyone"));
        assert_eq!(payees(&of(vec![(THIRD, TRANSFER)]), "tokenIds"), json!("none"));
        // a list wins over both
        let listed = MandateTerms { payees: vec![(TOKEN, vec![PAYEE])], ..with(TOKEN) };
        assert_eq!(payees(&listed, "tokens"), json!([PAYEE.to_string()]));
    }
}
