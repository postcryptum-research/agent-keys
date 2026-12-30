//! `x402 payments`: the account's x402 registrations, listed from the chain
//! (#666).
//!
//! `permission spent` gives a sum, and `x402 reclaim` names only what it
//! returns or leaves. This reads the chain and sends nothing: every
//! registration of the account at the policy now installed, in the blocks
//! looked at (the policy's `X402Authorized`), each with what became of it.
//!
//! - What says that a payment took place is the token (`authorizationState`).
//!   The token's own event names the transaction, where the token emits
//!   one, and tells a nonce used by a transfer from one its authorizer
//!   cancelled: both leave the state true, and only the first paid anybody.
//! - A reclaim is the policy's `X402Reclaimed`, of the registration of its
//!   digest that stands before it.
//! - The permission is read from the operation that carried the
//!   registration: the EntryPoint's event for it, in the same transaction,
//!   holds the operation's nonce, and a Kernel nonce names the permission
//!   that validated it. A registration's event that no permission's
//!   operation carried booked nothing: the policy charges in validation.
//! - For the same reason a registration can stand with no event (#679): an
//!   operation that passed validation and failed in execution is charged,
//!   and the event its call would have emitted went with the execution. It
//!   is read from what the chain keeps of such an operation: the
//!   EntryPoint's event for it, which says it failed, and its calls in the
//!   transaction that carried it.
//! - Both hold for a policy that announces in execution, as every instance
//!   before #702 does. One that announces where it books needs neither: its
//!   event is there for every registration and for nothing else. Which of the
//!   two a policy is, its code says (`announces_in_execution`).
//!
//! With a record (`x402 fetch --record`), a payment's line there is joined
//! to it by token and nonce: the URL asked, the seller's signed receipt. The
//! record is this machine's file and holds the seller's words: nothing in it
//! moves a state.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use alloy::consensus::Transaction as _;
use alloy::primitives::{Address, Bytes, B256, U256};
use alloy::providers::Provider;
use alloy::rpc::types::{Filter, TransactionReceipt};
use alloy::sol_types::{SolCall, SolEvent};
use anyhow::{Context, Result};
use serde_json::{json, Value};

use crate::abi::{Eip3009Events, IAgentPolicyX402, IEip3009Token, IEntryPoint, X402Events};
use crate::chain::{answer, ask_again, handed_operations, Session, ASK_AGAIN, ASK_EVERY};
use crate::kernel::{self, PermissionId};
use crate::x402::{scan_in_chunks, Authorization, RECLAIM_WINDOW};

/// What became of a registration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum State {
    /// The token says the nonce is used.
    Settled,
    /// The token says so because the authorizer cancelled it: nobody was
    /// paid, and the charge stays (`x402Reclaim` refuses a used nonce).
    Cancelled,
    /// Returned with `x402Reclaim`.
    Reclaimed,
    /// Not used, and the chain's time is before its `validBefore`: it may
    /// yet settle.
    Booked,
    /// Not used and past its `validBefore`, and not reclaimed in the blocks
    /// looked at.
    Expired,
    /// Not used, and no permission's operation carried its event: nothing
    /// was booked for it.
    NotBooked,
}

impl State {
    pub fn word(self) -> &'static str {
        match self {
            State::Settled => "settled",
            State::Cancelled => "cancelled",
            State::Reclaimed => "reclaimed",
            State::Booked => "booked",
            State::Expired => "expired",
            State::NotBooked => "not booked",
        }
    }
}

/// Where a log stands on the chain: its block and its index in the block.
type At = (u64, u64);

/// A registration, as the policy's event gives it, and the permission whose
/// operation carried the event. One with no event (`unannounced`) is as the
/// call of a failed operation gives it, and stands where the EntryPoint's
/// event for that operation stands.
struct Registered {
    auth: Authorization,
    /// None where its token gives no signing domain.
    digest: Option<B256>,
    at: At,
    tx: B256,
    permission: Option<PermissionId>,
    unannounced: bool,
    /// The policy booked it. False for an event of a policy that announces
    /// in execution where no permission's operation carried it.
    booked: bool,
}

/// A registration that no event announces (#679): the call of an operation
/// that failed in execution, under the permission that validated it.
pub(crate) struct Unannounced {
    pub auth: Authorization,
    /// The EntryPoint's event for the operation: its block and its index there.
    pub at: At,
    pub tx: B256,
    pub permission: PermissionId,
}

/// The operations each transaction handed the EntryPoint, as far as asked.
type Carried = HashMap<B256, Vec<IEntryPoint::PackedUserOperation>>;

/// The registrations the operations of a bundle call for and no event has taken yet, by the bundle's
/// transaction and its first operation of the account.
type Unmatched = HashMap<(B256, Option<B256>), Vec<(Authorization, PermissionId)>>;

/// What is said of a registration the policy announced where it booked it,
/// and whose operation could not be told from the others of its bundle.
const PERMISSION_UNKNOWN: &str = "the policy booked it, and the operations of its bundle do not say under which permission";

/// What is said of a registration read from a failed operation.
const UNANNOUNCED: &str =
    "no event of the policy names it: its operation failed in execution, after validation had booked it, and it is read from that operation's calls";

/// Whether a policy with this code announces an x402 registration in the
/// execution of its operation, as every instance before #702 does, or where
/// validation books it. The event's topic is a constant of the code that emits
/// it: `x402Authorize` in the policy's own code emitted it, and since #702
/// `PolicyRecords` does, which is a contract of its own.
pub(crate) fn announces_in_execution(policy_code: &[u8]) -> bool {
    let topic = X402Events::X402Authorized::SIGNATURE_HASH;
    policy_code.windows(topic.len()).any(|at| at == topic.as_slice())
}

/// The length of a call of `x402Authorize`: the selector and seven words.
const X402_AUTHORIZE_LEN: usize = 228;

/// The registrations among an operation's calls, by the policy's own rule
/// for one (`AgentPolicy._judge`, `PolicyRecords.registerX402`): a call of
/// the account to `policy` with no value, of `x402Authorize` with its seven
/// words exactly, in the account's own name. The policy books such a call
/// when it validates the operation, whatever the execution then does, and
/// refuses the operation for any other call of that function.
fn registrations_among(calls: &[(Address, U256, Bytes)], policy: Address, account: Address) -> Vec<Authorization> {
    calls
        .iter()
        .filter(|(target, _, _)| *target == policy)
        .filter(|(_, value, data)| value.is_zero() && data.len() == X402_AUTHORIZE_LEN)
        .filter_map(|(_, _, data)| IAgentPolicyX402::x402AuthorizeCall::abi_decode(data).ok())
        .filter(|call| call.from == account)
        .map(|call| Authorization {
            token: call.token,
            to: call.to,
            value: call.value,
            valid_after: call.validAfter,
            valid_before: call.validBefore,
            nonce: call.nonce,
        })
        .collect()
}

/// The permission a Kernel nonce names: a mode byte, the validation type,
/// then the validation's id, of which a permission's id is the first four
/// bytes. None for a plain validator's nonce (the owner's).
fn permission_of(nonce: U256) -> Option<PermissionId> {
    let nonce = nonce.to_be_bytes::<32>();
    let id = PermissionId::from_slice(&nonce[2..6]);
    (kernel::permission_nonce_key(id).to_be_bytes::<24>()[1..6] == nonce[1..6]).then_some(id)
}

/// A reclaim, as the policy's event gives it.
struct Reclaimed {
    digest: B256,
    permission: PermissionId,
    at: At,
    tx: B256,
}

/// What a token's own event says of a nonce, with its transaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mark {
    Used(B256),
    Cancelled(B256),
}

/// A registration's state as the chain's records give it, the transaction of
/// that state where one is named, and what a reader has to know beside it.
#[derive(Debug, PartialEq, Eq)]
struct Fate {
    state: State,
    tx: Option<B256>,
    note: Option<String>,
}

/// Each registration's fate, in the registrations' order. `regs` and
/// `reclaims` are in the chain's order; `used` is the token's answer for a
/// token and nonce, `marks` the token's event for it.
///
/// A reclaim is of the registration of its digest, under the permission it
/// names or under one that is not known, that stands before it and is not yet
/// reclaimed: the same terms registered again after a reclaim are
/// another registration, with its own fate. The token's state decides
/// whether a nonce is used; its event only names the transaction. A token
/// that has no answer (`None`), and an event the state contradicts, are said
/// in the note, since the state is not known then (#781). A digest that is
/// not known matches no reclaim. An event
/// that booked nothing (`Registered::booked`) has nothing to expire, and no
/// reclaim is its own.
fn fates(regs: &[Registered], reclaims: &[Reclaimed], used: &HashMap<(Address, B256), Option<bool>>, marks: &HashMap<(Address, B256), Mark>, chain_time: u64) -> Vec<Fate> {
    let mut reclaimed: Vec<Option<B256>> = vec![None; regs.len()];
    let mut open: HashMap<(B256, Option<PermissionId>), usize> = HashMap::new();
    let mut give_back = |open: &mut HashMap<_, _>, back: &Reclaimed| {
        // two permissions may have registered the same terms: the reclaim names its own
        let of = open.remove(&(back.digest, Some(back.permission))).or_else(|| open.remove(&(back.digest, None)));
        if let Some(slot) = of.and_then(|j: usize| reclaimed.get_mut(j)) {
            *slot = Some(back.tx);
        }
    };
    let mut later = reclaims.iter().peekable();
    for (i, reg) in regs.iter().enumerate() {
        while let Some(back) = later.next_if(|back| back.at < reg.at) {
            give_back(&mut open, back);
        }
        // a reclaim returns what was booked
        if let Some(digest) = reg.digest.filter(|_| reg.booked) {
            open.insert((digest, reg.permission), i);
        }
    }
    for back in later {
        give_back(&mut open, back);
    }
    // a token uses a nonce once: where several registrations that were not reclaimed share one,
    // its one mark is not any one registration's
    let mut sharing: HashMap<(Address, B256), usize> = HashMap::new();
    for (reg, back) in regs.iter().zip(&reclaimed) {
        if back.is_none() {
            let n = sharing.entry((reg.auth.token, reg.auth.nonce)).or_default();
            *n = n.saturating_add(1);
        }
    }
    regs.iter()
        .zip(reclaimed)
        .map(|(reg, back)| {
            let key = (reg.auth.token, reg.auth.nonce);
            if let Some(tx) = back {
                return Fate { state: State::Reclaimed, tx: Some(tx), note: None };
            }
            let said = used.get(&key).copied().flatten();
            if said != Some(true) {
                let state = if !reg.booked {
                    State::NotBooked
                // as the policy's reclaim judges it: still live while the chain's time is before `validBefore`
                } else if reg.auth.valid_before > U256::from(chain_time) {
                    State::Booked
                } else {
                    State::Expired
                };
                let unknown = [
                    (said.is_none() && reg.booked).then_some("the token does not say whether it was used"),
                    (said.is_some() && marks.contains_key(&key))
                        .then_some("the node has the token's event of its use, or cancellation, and answers that it is not used: ask it again, or another"),
                    (reg.digest.is_none() && reg.booked).then_some("the token does not give its signing domain: a reclaim of it is not found here"),
                ];
                let unknown: Vec<&str> = unknown.into_iter().flatten().collect();
                return Fate { state, tx: None, note: (!unknown.is_empty()).then(|| unknown.join("; ")) };
            }
            let shared = sharing.get(&key).copied().unwrap_or(0);
            let shared = (shared > 1)
                .then(|| format!("{shared} registrations in the blocks looked at share this nonce, and a token uses a nonce once: at most one of them was paid"));
            match marks.get(&key) {
                Some(Mark::Used(tx)) => Fate { state: State::Settled, tx: Some(*tx), note: shared },
                Some(Mark::Cancelled(tx)) => Fate { state: State::Cancelled, tx: Some(*tx), note: shared },
                None => {
                    let unnamed = "the token named no transaction for it in the blocks looked at: used, or cancelled, at the token";
                    Fate { state: State::Settled, tx: None, note: Some(shared.map_or(unnamed.to_string(), |s| format!("{unnamed}; {s}"))) }
                }
            }
        })
        .collect()
}

/// The permission whose operation carried the log at `index` of this
/// transaction: the EntryPoint emits an operation's event after the
/// operation's own logs, so it is the first such event after the log. None
/// where there is none, where it is another sender's, or where the nonce
/// names no permission (a plain validator's operation, the owner's).
fn carried_under(receipt: &TransactionReceipt, entry_point: Address, account: Address, index: u64) -> Option<PermissionId> {
    let ev = receipt
        .logs()
        .iter()
        .filter(|l| l.address() == entry_point && l.log_index.is_some_and(|i| i > index))
        .filter_map(|l| Some((l.log_index?, IEntryPoint::UserOperationEvent::decode_log(&l.inner).ok()?)))
        .min_by_key(|(i, _)| *i)?
        .1;
    permission_of(ev.nonce).filter(|_| ev.sender == account)
}

/// The account's operations under a permission in the bundle in whose
/// validation the log at `index` was emitted, each as its hash and its
/// permission, in the order the EntryPoint took them. One of the owner's is
/// left out: no policy judged it, so no policy's event is of it. The EntryPoint validates every operation of a
/// `handleOps`, emits `BeforeExecution`, and only then executes them, each
/// with its event at its end: so they are the events between the first
/// `BeforeExecution` after the log and the next one. Empty where an
/// operation's end comes before any `BeforeExecution`: the log is of an
/// execution then, and of no bundle's validation.
fn validated_with(receipt: &TransactionReceipt, entry_point: Address, account: Address, index: u64) -> Vec<(B256, PermissionId)> {
    let mut logs: Vec<_> = receipt.logs().iter().filter(|l| l.address() == entry_point && l.log_index.is_some_and(|i| i > index)).collect();
    logs.sort_by_key(|l| l.log_index);
    let (mut executing, mut operations) = (false, Vec::new());
    for log in logs {
        if log.topics().first() == Some(&IEntryPoint::BeforeExecution::SIGNATURE_HASH) {
            if executing {
                break;
            }
            executing = true;
        } else if let Ok(ev) = IEntryPoint::UserOperationEvent::decode_log(&log.inner) {
            if !executing {
                return Vec::new();
            }
            if let Some(permission) = permission_of(ev.nonce).filter(|_| ev.sender == account) {
                operations.push((ev.userOpHash, permission));
            }
        }
    }
    operations
}

/// The lines of an `x402 fetch --record` file that are of this account on
/// this chain, by token and nonce, and how many lines could not be read as a
/// payment's. A later line of the same token and nonce replaces an earlier
/// one. Lines of another account or chain are passed over: one file may hold
/// several agents' payments.
fn record_lines(text: &str, account: Address, chain_id: u64) -> (BTreeMap<(Address, B256), Value>, usize) {
    let mut lines = BTreeMap::new();
    let mut unread = 0usize;
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let read = serde_json::from_str::<Value>(line).ok().and_then(|v| {
            let of = v["account"].as_str()?.parse::<Address>().ok()?;
            let chain = v["chainId"].as_u64()?;
            let key = (v["token"].as_str()?.parse::<Address>().ok()?, v["nonce"].as_str()?.parse::<B256>().ok()?);
            Some((of, chain, key, v))
        });
        match read {
            Some((of, chain, key, v)) if of == account && chain == chain_id => {
                lines.insert(key, v);
            }
            Some(_) => {}
            None => unread = unread.saturating_add(1),
        }
    }
    (lines, unread)
}

/// One value of a CSV row. A value with a comma, a quote or a line break is
/// quoted, its quotes doubled, so that it stays one field. A value a
/// spreadsheet would run as a formula gets an apostrophe in front: a URL or
/// an id from the record is text, whatever it begins with.
fn csv_field(value: &str) -> String {
    let value = if value.starts_with(['=', '+', '-', '@', '\t', '\r']) { format!("'{value}") } else { value.to_string() };
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value
    }
}

const CSV_HEADER: &str =
    "state,token,payee,amount,nonce,validAfter,validBefore,permission,registeredTx,registeredBlock,registeredTime,stateTx,url,paymentId,receipt,note";

/// One x402 registration of the account, with what became of it.
pub struct Payment {
    pub auth: Authorization,
    /// The registration's transaction, its block and the block's time.
    pub tx: B256,
    pub block: u64,
    pub time: u64,
    /// The permission whose operation carried it.
    pub permission: Option<PermissionId>,
    pub state: State,
    /// The transaction of the state, where the chain names one: the
    /// settlement, the cancellation or the reclaim.
    pub state_tx: Option<B256>,
    pub note: Option<String>,
    /// Its line of the record, where a record was given and has one.
    pub record: Option<Value>,
}

impl Payment {
    fn recorded(&self, field: &str) -> Option<&str> {
        self.record.as_ref()?.get(field)?.as_str()
    }

    /// Who signed the receipt, as the record's line says, and where that line
    /// says that it is of another payment.
    fn receipt(&self) -> Option<String> {
        let receipt = self.record.as_ref()?.get("receipt")?;
        let check = receipt.get("check")?.as_str()?;
        let of_another = receipt.get("ofThisPayment").and_then(Value::as_bool) == Some(false);
        Some(if of_another { format!("{check} (not of this payment)") } else { check.to_string() })
    }

    /// One line of text. The URL comes from the record, which holds what a
    /// server answered: it is written in quotes, escaped.
    pub fn line(&self) -> String {
        let a = &self.auth;
        let permission = self.permission.map_or("no permission".to_string(), |id| format!("permission {id}"));
        let tx = |tx: Option<B256>| tx.map_or(String::new(), |tx| format!(" in tx {tx}"));
        let what = match self.state {
            State::Settled => format!("used at the token{}", tx(self.state_tx)),
            State::Cancelled => format!("cancelled at the token{}: nobody was paid, and the charge stays", tx(self.state_tx)),
            State::Reclaimed => format!("reclaimed{}", tx(self.state_tx)),
            State::Booked => "not used: it may settle until the chain's time passes its end".to_string(),
            State::Expired => "not used and ended: `x402 reclaim` returns what the mandate holds of it".to_string(),
            State::NotBooked => "not used, and no permission's operation carried it: the mandate booked nothing for it".to_string(),
        };
        let mut line = format!(
            "{:<16}{} of {} to {}, nonce {}, {permission}; registered in tx {} (block {}, at {}), valid before {}; {what}",
            format!("{}:", self.state.word()),
            a.value,
            a.token,
            a.to,
            a.nonce,
            self.tx,
            self.block,
            self.time,
            a.valid_before
        );
        if let Some(url) = self.recorded("url") {
            line.push_str(&format!("; asked at {url:?}"));
        }
        if let Some(note) = &self.note {
            line.push_str(&format!("; {note}"));
        }
        line
    }

    pub fn json(&self) -> Value {
        let a = &self.auth;
        json!({
            "state": self.state.word(),
            "token": a.token.to_string(),
            "payee": a.to.to_string(),
            "amount": a.value.to_string(),
            "nonce": a.nonce.to_string(),
            "validAfter": a.valid_after.to_string(),
            "validBefore": a.valid_before.to_string(),
            "permission": self.permission.map(|id| id.to_string()),
            "registration": {"tx": self.tx.to_string(), "block": self.block, "time": self.time},
            "stateTx": self.state_tx.map(|tx| tx.to_string()),
            "note": self.note,
            "record": self.record,
        })
    }

    fn csv_row(&self) -> String {
        let a = &self.auth;
        [
            self.state.word().to_string(),
            a.token.to_string(),
            a.to.to_string(),
            a.value.to_string(),
            a.nonce.to_string(),
            a.valid_after.to_string(),
            a.valid_before.to_string(),
            self.permission.map(|id| id.to_string()).unwrap_or_default(),
            self.tx.to_string(),
            self.block.to_string(),
            self.time.to_string(),
            self.state_tx.map(|tx| tx.to_string()).unwrap_or_default(),
            self.recorded("url").unwrap_or_default().to_string(),
            self.recorded("paymentId").unwrap_or_default().to_string(),
            self.receipt().unwrap_or_default(),
            self.note.clone().unwrap_or_default(),
        ]
        .iter()
        .map(|field| csv_field(field))
        .collect::<Vec<_>>()
        .join(",")
    }
}

/// The amounts by token and state, with the number of registrations in
/// each. A sum is checked: one that passes 256 bits is refused, not wrapped.
pub fn sums(rows: &[Payment]) -> Result<BTreeMap<(Address, State), (u64, U256)>> {
    let mut out: BTreeMap<(Address, State), (u64, U256)> = BTreeMap::new();
    for p in rows {
        let (count, amount) = out.entry((p.auth.token, p.state)).or_default();
        *count = count.saturating_add(1);
        *amount = amount
            .checked_add(p.auth.value)
            .with_context(|| format!("the {} amounts of {} do not sum within 256 bits: no sum is given", p.state.word(), p.auth.token))?;
    }
    Ok(out)
}

/// What is said of the failed operations whose calls could not be read.
pub(crate) fn unread_line(unread: &[B256]) -> String {
    format!(
        "{} operation(s) of the account that failed in execution could not be read from a call of the EntryPoint (`handleOps`, \
         `handleAggregatedOps`), or their calldata is not an `execute` this reads, or the node does not serve their transaction: a \
         registration one of them made is booked and not found here. \
         Their transactions: {}",
        unread.len(),
        unread.iter().map(|tx| tx.to_string()).collect::<Vec<_>>().join(", ")
    )
}

/// What `x402 payments` found.
pub struct Payments {
    pub rows: Vec<Payment>,
    pub policy: Address,
    /// The blocks looked at, so that an empty list is not read as "nothing
    /// was paid" (#116).
    pub blocks: (u64, u64),
    /// The latest block's time: expiry is judged by it, as the policy does.
    pub chain_time: u64,
    /// With a record: how many of its lines could not be read as a
    /// payment's, and this account's lines that name no registration in the
    /// blocks looked at.
    pub record: Option<(usize, Vec<Value>)>,
    /// The transactions of the account's failed operations whose calls
    /// could not be read: a registration one of them made is not listed.
    pub unread: Vec<B256>,
}

impl Payments {
    /// The rows as CSV, a header first.
    pub fn csv(&self) -> String {
        let mut out = format!("{CSV_HEADER}\n");
        for p in &self.rows {
            out.push_str(&p.csv_row());
            out.push('\n');
        }
        out
    }

    pub fn json(&self, account: Address, chain_id: u64) -> Result<Value> {
        let sums: Vec<Value> = sums(&self.rows)?
            .into_iter()
            .map(|((token, state), (count, amount))| json!({"token": token.to_string(), "state": state.word(), "count": count, "amount": amount.to_string()}))
            .collect();
        Ok(json!({
            "account": account.to_string(),
            "chainId": chain_id,
            "policy": self.policy.to_string(),
            "blocks": {"from": self.blocks.0, "to": self.blocks.1},
            "chainTime": self.chain_time,
            "payments": self.rows.iter().map(Payment::json).collect::<Vec<_>>(),
            "sums": sums,
            "record": self.record.as_ref().map(|(unread, alone)| json!({"linesNotRead": unread, "noRegistration": alone})),
            "failedOperationsNotRead": self.unread.iter().map(|tx| tx.to_string()).collect::<Vec<_>>(),
        }))
    }

    /// The lines after the list: the sums, the blocks looked at, and what
    /// of the record was not joined.
    pub fn summary(&self, account: Address, widened: bool) -> Result<Vec<String>> {
        let mut out: Vec<String> = sums(&self.rows)?
            .into_iter()
            .map(|((token, state), (count, amount))| format!("{:<16}{}: {count} of {token}, {amount} in all", "sum:", state.word()))
            .collect();
        let older = if widened { String::new() } else { format!(" (the last {RECLAIM_WINDOW}; an older registration needs --from-block)") };
        out.push(format!(
            "{} x402 registration(s) of {account} at the policy {}, looking at blocks {} to {}{older}",
            self.rows.len(),
            self.policy,
            self.blocks.0,
            self.blocks.1
        ));
        if !self.unread.is_empty() {
            out.push(format!("{:<16}{}", "not read:", unread_line(&self.unread)));
        }
        if let Some((unread, alone)) = &self.record {
            if *unread > 0 {
                out.push(format!("{:<16}{unread} line(s) of the record are not a payment's line and were not read", "record:"));
            }
            if !alone.is_empty() {
                out.push(format!("{:<16}{} line(s) of this account in the record name no registration in the blocks looked at", "record:", alone.len()));
            }
        }
        Ok(out)
    }
}

impl Session {
    /// The digest `auth` was signed under, which names it in the policy's
    /// events. A token of an earlier mandate is no longer in the config: its
    /// domain is the token's own answer, kept in `domains`. `None` where the
    /// token gives none.
    async fn x402_digest(&self, domains: &mut HashMap<Address, Option<B256>>, auth: &Authorization) -> Result<Option<B256>> {
        let domain = match domains.get(&auth.token) {
            Some(domain) => *domain,
            None => {
                let given = answer(IEip3009Token::new(auth.token, self.provider.clone()).DOMAIN_SEPARATOR().call().await)
                    .with_context(|| format!("asking the token {} for its signing domain", auth.token))?;
                domains.insert(auth.token, given);
                given
            }
        };
        Ok(domain.map(|domain| {
            kernel::transfer_with_authorization_digest(domain, self.account, auth.to, auth.value, auth.valid_after, auth.valid_before, auth.nonce)
        }))
    }

    /// The calls of the operation that hashes to `hash`, from the transaction
    /// `tx` that handed it to the EntryPoint, as `permission review` reads one
    /// (#492). None where they cannot be read there, or where the node does not
    /// serve the transaction. `carried` keeps what each transaction handed over.
    async fn calls_of(&self, carried: &mut Carried, tx: B256, hash: B256) -> Result<Option<Vec<(Address, U256, Bytes)>>> {
        if let std::collections::hash_map::Entry::Vacant(slot) = carried.entry(tx) {
            // a transaction the node does not serve is not kept: it is counted with those not read (#781)
            let Some(sent) = self.provider.get_transaction_by_hash(tx).await? else { return Ok(None) };
            slot.insert(handed_operations(sent.to(), sent.input(), self.dep.entry_point));
        }
        Ok(carried
            .get(&tx)
            .and_then(|ops| ops.iter().find(|op| owner_core::user_op::user_op_hash(&Self::packed(op), self.dep.entry_point, self.dep.chain_id) == hash))
            .and_then(|op| kernel::decode_execute(&op.callData)))
    }

    /// Whether `policy` announces a registration in execution
    /// (`announces_in_execution`), by its code on this chain.
    pub(crate) async fn policy_announces_in_execution(&self, policy: Address) -> Result<bool> {
        Ok(announces_in_execution(&self.provider.get_code_at(policy).await?))
    }

    /// The registrations of this account at `policy` that no event announces
    /// (#679), in the blocks `start..=latest`: those among the calls of each
    /// operation of the account that failed in execution and that a
    /// permission validated. With them, the transactions of such operations
    /// whose calls could not be read, and the node's range limit where it
    /// has one. Asked of a policy that announces in execution only: another's
    /// event is there whatever the execution did (#702).
    ///
    /// An operation of the owner's is passed over: no policy judged it, and
    /// nothing was booked.
    pub(crate) async fn x402_unannounced(&self, policy: Address, start: u64, latest: u64) -> Result<(Vec<Unannounced>, Vec<B256>, Option<u64>)> {
        use IEntryPoint::UserOperationEvent;
        let base = Filter::new()
            .address(self.dep.entry_point)
            .event_signature(UserOperationEvent::SIGNATURE_HASH)
            .topic2(B256::left_padding_from(self.account.as_slice()));
        let (mut logs, chunk) = scan_in_chunks(start, latest, |lo, hi| {
            let filter = base.clone().from_block(lo).to_block(hi);
            async move { Ok(self.provider.get_logs(&filter).await?) }
        })
        .await?;
        logs.sort_by_key(|l| (l.block_number, l.log_index));
        let mut carried = Carried::new();
        let (mut found, mut unread) = (Vec::new(), Vec::new());
        for log in &logs {
            // the node's answer is held to the question asked: the EntryPoint, this account
            if log.address() != self.dep.entry_point {
                continue;
            }
            let Ok(ev) = UserOperationEvent::decode_log(&log.inner) else { continue };
            // an operation that ran to its end emitted its events: those are the policy's own word
            if ev.sender != self.account || ev.success {
                continue;
            }
            let Some(permission) = permission_of(ev.nonce) else { continue };
            let (Some(tx), Some(block), Some(index)) = (log.transaction_hash, log.block_number, log.log_index) else { continue };
            match self.calls_of(&mut carried, tx, ev.userOpHash).await? {
                Some(calls) => found.extend(
                    registrations_among(&calls, policy, self.account).into_iter().map(|auth| Unannounced { auth, at: (block, index), tx, permission }),
                ),
                None => unread.push(tx),
            }
        }
        Ok((found, unread, chunk))
    }

    /// The account's x402 registrations at the installed policy (after a
    /// revocation at the one the deployments file names, #781) since
    /// `from_block` (default: the last `RECLAIM_WINDOW` blocks), each with
    /// its state. With `record`, each joined with its line there.
    pub async fn x402_payments(&self, from_block: Option<u64>, record: Option<&Path>) -> Result<Payments> {
        // a record that cannot be read is said before the chain is asked
        let mut lines = match record {
            Some(path) => {
                // a line cut inside a character costs that line alone (#781)
                let text = std::fs::read(path).with_context(|| format!("the record {} cannot be read", path.display()))?;
                Some(record_lines(&String::from_utf8_lossy(&text), self.account, self.dep.chain_id))
            }
            None => None,
        };
        let policy = match self.policy_if_installed(self.cfg.permission_id()?).await? {
            Some(policy) => policy,
            None => {
                eprintln!(
                    "payments:       the permission {} is not installed on the account: looking at the policy {} of the deployments file",
                    self.cfg.permission_id()?,
                    self.dep.agent_policy
                );
                self.dep.agent_policy
            }
        };
        let in_execution = self.policy_announces_in_execution(policy).await?;
        // one block gives both the last block looked at and the time expiry is judged by
        let head = self.provider.get_block_by_number(alloy::eips::BlockNumberOrTag::Latest).await?.context("no latest block")?.header;
        let (latest, chain_time) = (head.number, head.timestamp);
        let start = from_block.unwrap_or(latest.saturating_sub(RECLAIM_WINDOW));
        let account = B256::left_padding_from(self.account.as_slice());
        let narrowed = |chunk: Option<u64>| {
            if let Some(chunk) = chunk {
                eprintln!("payments:       this node answers eth_getLogs for at most {chunk} blocks a request; read in ranges of {chunk}");
            }
        };

        // 1. the policy's two events of this account: registrations and reclaims
        let base = Filter::new()
            .address(policy)
            .event_signature(vec![X402Events::X402Authorized::SIGNATURE_HASH, X402Events::X402Reclaimed::SIGNATURE_HASH])
            .topic1(account);
        let (logs, chunk) = scan_in_chunks(start, latest, |lo, hi| {
            let filter = base.clone().from_block(lo).to_block(hi);
            async move { Ok(self.provider.get_logs(&filter).await?) }
        })
        .await?;
        narrowed(chunk);
        let mut domains: HashMap<Address, Option<B256>> = self.token_domains.iter().map(|(token, domain)| (*token, Some(*domain))).collect();
        let (mut regs, mut reclaims) = (Vec::new(), Vec::new());
        for log in &logs {
            // the node's answer is held to the question asked: this policy, this account
            if log.address() != policy || log.topics().get(1) != Some(&account) {
                continue;
            }
            let (Some(tx), Some(block), Some(index)) = (log.transaction_hash, log.block_number, log.log_index) else { continue };
            if let Ok(ev) = X402Events::X402Authorized::decode_log(&log.inner) {
                let auth = Authorization {
                    token: ev.token,
                    to: ev.to,
                    value: ev.value,
                    valid_after: ev.validAfter,
                    valid_before: ev.validBefore,
                    nonce: ev.nonce,
                };
                let digest = self.x402_digest(&mut domains, &auth).await?;
                regs.push(Registered { auth, digest, at: (block, index), tx, permission: None, unannounced: false, booked: !in_execution });
            } else if let Ok(ev) = X402Events::X402Reclaimed::decode_log(&log.inner) {
                let [a, b, c, d, ..] = ev.id.0;
                reclaims.push(Reclaimed { digest: ev.digest, permission: PermissionId::from([a, b, c, d]), at: (block, index), tx });
            }
        }
        // 1b. of a policy that announces in execution, the registrations no event announces: those of
        //     the account's failed operations (#679)
        let (unannounced, unread, chunk) = if in_execution { self.x402_unannounced(policy, start, latest).await? } else { (vec![], vec![], None) };
        narrowed(chunk);
        for Unannounced { auth, at, tx, permission } in unannounced {
            let digest = self.x402_digest(&mut domains, &auth).await?;
            regs.push(Registered { auth, digest, at, tx, permission: Some(permission), unannounced: true, booked: true });
        }
        regs.sort_by_key(|r| r.at);
        reclaims.sort_by_key(|r| r.at);
        // the permission whose operation carried each registration, from its transaction's receipt
        let mut receipts: HashMap<B256, TransactionReceipt> = HashMap::new();
        let mut carried = Carried::new();
        let mut bundles = Unmatched::new();
        for reg in regs.iter_mut().filter(|reg| !reg.unannounced) {
            if let std::collections::hash_map::Entry::Vacant(slot) = receipts.entry(reg.tx) {
                let receipt = self
                    .provider
                    .get_transaction_receipt(reg.tx)
                    .await?
                    .with_context(|| format!("the RPC has a registration's event and not the receipt of its transaction {}", reg.tx))?;
                slot.insert(receipt);
            }
            let Some(receipt) = receipts.get(&reg.tx) else { continue };
            if in_execution {
                reg.permission = carried_under(receipt, self.dep.entry_point, self.account, reg.at.1);
                reg.booked = reg.permission.is_some();
                continue;
            }
            // announced in the validation of its bundle, which may hold several operations of the account
            let operations = validated_with(receipt, self.dep.entry_point, self.account, reg.at.1);
            reg.permission = operations.first().map(|(_, permission)| *permission);
            if operations.iter().all(|(_, permission)| Some(*permission) == reg.permission) {
                continue;
            }
            // of several permissions: the one whose calls hold it, each call for one event
            let of_bundle = match bundles.entry((reg.tx, operations.first().map(|(hash, _)| *hash))) {
                std::collections::hash_map::Entry::Occupied(known) => known.into_mut(),
                std::collections::hash_map::Entry::Vacant(slot) => {
                    let mut calls = Vec::new();
                    for (hash, permission) in &operations {
                        for auth in self.calls_of(&mut carried, reg.tx, *hash).await?.map(|calls| registrations_among(&calls, policy, self.account)).unwrap_or_default() {
                            calls.push((auth, *permission));
                        }
                    }
                    slot.insert(calls)
                }
            };
            reg.permission = of_bundle.iter().position(|(auth, _)| *auth == reg.auth).map(|at| of_bundle.remove(at).1);
        }

        // 2. the tokens' own events for this account's nonces, from the first registration on,
        //    and each token's answer for each nonce
        let mut marks: HashMap<(Address, B256), Mark> = HashMap::new();
        let mut used: HashMap<(Address, B256), Option<bool>> = HashMap::new();
        if let Some(first) = regs.first() {
            let mut tokens: Vec<Address> = regs.iter().map(|r| r.auth.token).collect();
            tokens.sort();
            tokens.dedup();
            let base = Filter::new()
                .address(tokens)
                .event_signature(vec![Eip3009Events::AuthorizationUsed::SIGNATURE_HASH, Eip3009Events::AuthorizationCanceled::SIGNATURE_HASH])
                .topic1(account);
            let (mut logs, chunk) = scan_in_chunks(first.at.0, latest, |lo, hi| {
                let filter = base.clone().from_block(lo).to_block(hi);
                async move { Ok(self.provider.get_logs(&filter).await?) }
            })
            .await?;
            narrowed(chunk);
            logs.sort_by_key(|l| (l.block_number, l.log_index));
            for log in &logs {
                let Some(tx) = log.transaction_hash else { continue };
                let (authorizer, nonce, mark) = if let Ok(ev) = Eip3009Events::AuthorizationUsed::decode_log(&log.inner) {
                    (ev.authorizer, ev.nonce, Mark::Used(tx))
                } else if let Ok(ev) = Eip3009Events::AuthorizationCanceled::decode_log(&log.inner) {
                    (ev.authorizer, ev.nonce, Mark::Cancelled(tx))
                } else {
                    continue;
                };
                // a token marks a nonce once: its first event for it. Kept under the address that
                // emitted it, so another contract's event is no token's word
                if authorizer == self.account {
                    marks.entry((log.address(), nonce)).or_insert(mark);
                }
            }
            for reg in &regs {
                let key = (reg.auth.token, reg.auth.nonce);
                if let std::collections::hash_map::Entry::Vacant(slot) = used.entry(key) {
                    // a node behind its own logs is given time to catch up (#781)
                    let marked = marks.contains_key(&key);
                    let said = ask_again(|| self.used_at_token(key.0, key.1), |said| !(marked && matches!(said, Ok(Some(false)))), ASK_AGAIN, ASK_EVERY);
                    slot.insert(said.await?);
                }
            }
        }

        // 3. each registration's fate, and its block's time
        let fates = fates(&regs, &reclaims, &used, &marks, chain_time);
        let mut times: HashMap<u64, u64> = HashMap::new();
        let mut rows = Vec::with_capacity(regs.len());
        for (reg, fate) in regs.into_iter().zip(fates) {
            let (block, _) = reg.at;
            let time = match times.get(&block) {
                Some(time) => *time,
                None => {
                    let time = self
                        .provider
                        .get_block_by_number(block.into())
                        .await?
                        .with_context(|| format!("the RPC does not serve block {block}"))?
                        .header
                        .timestamp;
                    times.insert(block, time);
                    time
                }
            };
            let record = lines.as_mut().and_then(|(lines, _)| lines.remove(&(reg.auth.token, reg.auth.nonce)));
            // said of a registration read from a failed operation, or of one whose permission is not known,
            // before what its fate adds
            let own = match (reg.unannounced, reg.booked && reg.permission.is_none()) {
                (true, _) => Some(UNANNOUNCED),
                (false, true) => Some(PERMISSION_UNKNOWN),
                (false, false) => None,
            };
            let note = match (own, fate.note) {
                (Some(own), Some(more)) => Some(format!("{own}; {more}")),
                (own, more) => own.map(str::to_string).or(more),
            };
            rows.push(Payment { auth: reg.auth, tx: reg.tx, block, time, permission: reg.permission, state: fate.state, state_tx: fate.tx, note, record });
        }
        Ok(Payments {
            rows,
            policy,
            blocks: (start, latest),
            chain_time,
            record: lines.map(|(alone, unread)| (unread, alone.into_values().collect())),
            unread,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloy::primitives::{address, b256};

    const TOKEN: Address = address!("0x00000000000000000000000000000000000000a1");
    const OTHER_TOKEN: Address = address!("0x00000000000000000000000000000000000000a2");
    const PAYEE: Address = address!("0x000000000000000000000000000000000000bEEF");
    const ACCOUNT: Address = address!("0x00000000000000000000000000000000000000ac");
    const ENTRY_POINT: Address = address!("0x0000000071727De22E5E9d8BAf0edAc6f37da032");
    const NOW: u64 = 1_000;

    fn h(n: u8) -> B256 {
        B256::repeat_byte(n)
    }

    fn auth(token: Address, nonce: u8, valid_before: u64) -> Authorization {
        Authorization { token, to: PAYEE, value: U256::from(250_000u64), valid_after: U256::ZERO, valid_before: U256::from(valid_before), nonce: h(nonce) }
    }

    const FIRST: PermissionId = PermissionId::new([0x74, 0x65, 0x73, 0x31]);

    /// A registration of `nonce` at `block` that a permission's operation carried, its digest
    /// `digest` and its transaction the block's number.
    fn reg(nonce: u8, digest: u8, block: u64, valid_before: u64) -> Registered {
        Registered {
            auth: auth(TOKEN, nonce, valid_before),
            digest: Some(h(digest)),
            at: (block, 0),
            tx: B256::with_last_byte(u8::try_from(block).unwrap()),
            permission: Some(FIRST),
            unannounced: false,
            booked: true,
        }
    }

    /// The same event of a policy that announces in execution, carried by no permission's operation.
    fn unowned(nonce: u8, digest: u8, block: u64, valid_before: u64) -> Registered {
        Registered { permission: None, booked: false, ..reg(nonce, digest, block, valid_before) }
    }

    fn back(digest: u8, block: u64) -> Reclaimed {
        Reclaimed { digest: h(digest), permission: FIRST, at: (block, 0), tx: B256::with_last_byte(u8::try_from(block).unwrap()) }
    }

    fn says(pairs: &[(u8, bool)]) -> HashMap<(Address, B256), Option<bool>> {
        pairs.iter().map(|(nonce, used)| ((TOKEN, h(*nonce)), Some(*used))).collect()
    }

    fn fate(state: State, tx: Option<B256>) -> Fate {
        Fate { state, tx, note: None }
    }

    #[test]
    fn a_state_is_the_tokens_word_with_the_transaction_its_event_names() {
        let (paid, cancel) = (b256!("0x00000000000000000000000000000000000000000000000000000000000000f1"), h(0xf2));
        let regs = [reg(1, 11, 10, NOW + 60), reg(2, 12, 11, NOW + 60), reg(3, 13, 12, NOW + 60), reg(4, 14, 13, NOW + 1), reg(5, 15, 14, NOW), reg(6, 16, 15, NOW - 1)];
        let used = says(&[(1, true), (2, true), (3, true), (4, false), (5, false), (6, false)]);
        let marks: HashMap<_, _> = [((TOKEN, h(1)), Mark::Used(paid)), ((TOKEN, h(2)), Mark::Cancelled(cancel)), ((TOKEN, h(4)), Mark::Used(paid))].into();
        let got = fates(&regs, &[], &used, &marks, NOW);
        // used, the token's event names the transaction; cancelled, the same, and it is not a payment
        assert_eq!(got[0], fate(State::Settled, Some(paid)));
        assert_eq!(got[1], fate(State::Cancelled, Some(cancel)));
        // used, and the token emitted nothing: settled, no transaction, and the reader is told
        assert_eq!(got[2].state, State::Settled);
        assert_eq!(got[2].tx, None);
        assert!(got[2].note.as_deref().unwrap().starts_with("the token named no transaction for it"), "{:?}", got[2].note);
        // an event without the token's own word moves nothing: the state is the token's answer, and
        // the reader is told that the two disagree (#781)
        assert_eq!((got[3].state, got[3].tx), (State::Booked, None));
        assert!(got[3].note.as_deref().unwrap().starts_with("the node has the token's event of its use"), "{:?}", got[3].note);
        // the end is the policy's: live while the chain's time is before `validBefore`, expired at it
        assert_eq!(got[4], fate(State::Expired, None));
        assert_eq!(got[5], fate(State::Expired, None));
        // a token that was not asked, or that has no answer, is not taken for one that said yes, and
        // the reader is told that it is not known; one registered for nothing needs no such word
        let unknown = Fate { note: Some("the token does not say whether it was used".into()), ..fate(State::Booked, None) };
        assert_eq!(fates(&[reg(7, 17, 10, NOW + 60)], &[], &HashMap::new(), &marks, NOW), [unknown]);
        let silent = HashMap::from([((TOKEN, h(7)), None), ((TOKEN, h(8)), None)]);
        let got = fates(&[reg(7, 17, 10, NOW - 1), unowned(8, 18, 11, NOW - 1)], &[], &silent, &marks, NOW);
        assert_eq!((got[0].state, got[0].note.as_deref()), (State::Expired, Some("the token does not say whether it was used")));
        assert_eq!(got[1], fate(State::NotBooked, None));
        // without its token's signing domain a registration's digest is not known: no reclaim is found for it
        let unnamed = Registered { digest: None, ..reg(9, 19, 10, NOW - 1) };
        let got = fates(&[unnamed], &[back(19, 20)], &says(&[(9, false)]), &HashMap::new(), NOW);
        assert_eq!((got[0].state, got[0].tx), (State::Expired, None));
        assert!(got[0].note.as_deref().unwrap().starts_with("the token does not give its signing domain"), "{:?}", got[0].note);
        // another token's event for the same nonce is not this token's
        let elsewhere: HashMap<_, _> = [((OTHER_TOKEN, h(3)), Mark::Used(paid))].into();
        assert_eq!(fates(&[reg(3, 13, 12, NOW + 60)], &[], &used, &elsewhere, NOW)[0].tx, None);
    }

    #[test]
    fn an_event_no_permissions_operation_carried_booked_nothing_and_no_reclaim_is_its_own() {
        // not used: nothing booked for it, whether its time runs or is over
        let got = fates(&[unowned(1, 11, 10, NOW + 60), unowned(2, 12, 11, NOW - 1)], &[], &says(&[(1, false), (2, false)]), &HashMap::new(), NOW);
        assert_eq!(got, [fate(State::NotBooked, None), fate(State::NotBooked, None)]);
        // used at the token: that is the token's word, whoever signed for it
        let marks: HashMap<_, _> = [((TOKEN, h(1)), Mark::Used(h(0xf1)))].into();
        assert_eq!(fates(&[unowned(1, 11, 10, NOW + 60)], &[], &says(&[(1, true)]), &marks, NOW), [fate(State::Settled, Some(h(0xf1)))]);
        // a reclaim returns what was booked: the same terms in such an event, after the
        // registration and before its reclaim, do not take the reclaim from it
        let got = fates(&[reg(1, 11, 10, NOW - 500), unowned(1, 11, 15, NOW - 500)], &[back(11, 20)], &says(&[(1, false)]), &HashMap::new(), NOW);
        assert_eq!(got, [fate(State::Reclaimed, Some(B256::with_last_byte(20))), fate(State::NotBooked, None)]);
        // and alone it has none: the reclaim is of a registration before the blocks looked at
        assert_eq!(fates(&[unowned(1, 11, 15, NOW - 500)], &[back(11, 20)], &says(&[(1, false)]), &HashMap::new(), NOW), [fate(State::NotBooked, None)]);
        // what a policy that announces where it books announced is booked, also where its permission is
        // not known: it may settle, it expires, and a reclaim after it is its own (#702)
        let announced = |nonce, digest, block, valid_before| Registered { permission: None, ..reg(nonce, digest, block, valid_before) };
        let regs = [announced(1, 11, 10, NOW + 60), announced(2, 12, 11, NOW - 1), announced(3, 13, 12, NOW - 1)];
        let got = fates(&regs, &[back(13, 20)], &says(&[(1, false), (2, false), (3, false)]), &HashMap::new(), NOW);
        assert_eq!(got, [fate(State::Booked, None), fate(State::Expired, None), fate(State::Reclaimed, Some(B256::with_last_byte(20)))]);
    }

    /// #702: which of the two a policy is, its code says: the topic of the event stands in the code
    /// that emits it, wherever in it.
    #[test]
    fn a_policy_that_announces_in_execution_has_the_events_topic_in_its_code() {
        let topic = X402Events::X402Authorized::SIGNATURE_HASH;
        for (before, after) in [(0usize, 0usize), (7, 0), (0, 9), (700, 900)] {
            let code = [&vec![0x5b; before][..], topic.as_slice(), &vec![0x5b; after][..]].concat();
            assert!(announces_in_execution(&code), "{before} bytes before it, {after} after");
        }
        assert!(!announces_in_execution(&[]));
        assert!(!announces_in_execution(&[0x5b; 900]));
        assert!(!announces_in_execution(&topic[..31]), "a part of the topic");
        assert!(!announces_in_execution(X402Events::X402Reclaimed::SIGNATURE_HASH.as_slice()), "another event's");
    }

    #[test]
    fn a_reclaim_is_of_the_registration_before_it_and_the_same_terms_again_are_another() {
        // registered, reclaimed, registered again with the same terms, and then used
        let regs = [reg(1, 11, 10, NOW - 500), reg(1, 11, 30, NOW - 500)];
        let used = says(&[(1, true)]);
        let marks: HashMap<_, _> = [((TOKEN, h(1)), Mark::Used(h(0xf1)))].into();
        let got = fates(&regs, &[back(11, 20)], &used, &marks, NOW);
        assert_eq!(got, [fate(State::Reclaimed, Some(B256::with_last_byte(20))), fate(State::Settled, Some(h(0xf1)))]);
        // reclaimed twice, each registration its own reclaim
        let got = fates(&regs, &[back(11, 20), back(11, 40)], &says(&[(1, false)]), &HashMap::new(), NOW);
        assert_eq!(got, [fate(State::Reclaimed, Some(B256::with_last_byte(20))), fate(State::Reclaimed, Some(B256::with_last_byte(40)))]);
        // a reclaim of a registration before the blocks looked at is nobody's here, and neither is
        // a second reclaim of one registration or a reclaim of another digest
        let got = fates(&regs, &[back(11, 5), back(12, 15), back(11, 20), back(11, 25)], &says(&[(1, false)]), &HashMap::new(), NOW);
        assert_eq!(got, [fate(State::Reclaimed, Some(B256::with_last_byte(20))), fate(State::Expired, None)]);
        // in one block the log's index orders them: a reclaim after the registration in the block is its own
        let mut same_block = [reg(1, 11, 10, NOW - 500), reg(2, 12, 10, NOW - 500)];
        same_block[1].at = (10, 5);
        let reclaims = [Reclaimed { at: (10, 3), tx: h(0xe1), ..back(12, 10) }, Reclaimed { at: (10, 4), tx: h(0xe2), ..back(11, 10) }];
        let got = fates(&same_block, &reclaims, &says(&[(1, false), (2, false)]), &HashMap::new(), NOW);
        assert_eq!(got, [fate(State::Reclaimed, Some(h(0xe2))), fate(State::Expired, None)], "a reclaim before its registration in the block is not of it");
        // two permissions registered the same terms: each reclaim is of the one it names, in either order,
        // and one of a permission that registered nothing here is nobody's
        const SECOND: PermissionId = PermissionId::new([0x32, 0x6e, 0x64, 0x21]);
        let both = [reg(1, 11, 10, NOW - 500), Registered { permission: Some(SECOND), ..reg(1, 11, 12, NOW - 500) }];
        let of_second = |block| Reclaimed { permission: SECOND, ..back(11, block) };
        let (first, second) = (Some(B256::with_last_byte(20)), Some(B256::with_last_byte(21)));
        let free = says(&[(1, false)]);
        assert_eq!(fates(&both, &[back(11, 20)], &free, &HashMap::new(), NOW), [fate(State::Reclaimed, first), fate(State::Expired, None)]);
        assert_eq!(fates(&both, &[back(11, 20), of_second(21)], &free, &HashMap::new(), NOW), [fate(State::Reclaimed, first), fate(State::Reclaimed, second)]);
        assert_eq!(fates(&both, &[of_second(20), back(11, 21)], &free, &HashMap::new(), NOW), [fate(State::Reclaimed, second), fate(State::Reclaimed, first)]);
        assert_eq!(fates(&both[..1], &[of_second(20)], &free, &HashMap::new(), NOW), [fate(State::Expired, None)]);
        // a reclaimed registration is reclaimed whatever the token says of its nonce since
        assert_eq!(fates(&regs[..1], &[back(11, 20)], &used, &marks, NOW), [fate(State::Reclaimed, Some(B256::with_last_byte(20)))]);
    }

    #[test]
    fn registrations_that_share_a_nonce_are_said_to() {
        // one nonce under two sets of terms: the token uses it once, for one of them
        let regs = [reg(1, 11, 10, NOW + 60), reg(1, 12, 11, NOW + 90), reg(2, 13, 12, NOW + 60)];
        let used = says(&[(1, true), (2, true)]);
        let marks: HashMap<_, _> = [((TOKEN, h(1)), Mark::Used(h(0xf1))), ((TOKEN, h(2)), Mark::Used(h(0xf2)))].into();
        let got = fates(&regs, &[], &used, &marks, NOW);
        for shared in &got[..2] {
            assert_eq!((shared.state, shared.tx), (State::Settled, Some(h(0xf1))));
            assert!(shared.note.as_deref().unwrap().starts_with("2 registrations in the blocks looked at share this nonce"), "{:?}", shared.note);
        }
        assert_eq!(got[2], fate(State::Settled, Some(h(0xf2))), "a nonce of its own carries no such note");
        // with no event both notes are said, the transaction's first
        let got = fates(&regs[..2], &[], &used, &HashMap::new(), NOW);
        let note = got[0].note.as_deref().unwrap();
        assert!(note.starts_with("the token named no transaction") && note.contains("; 2 registrations in the blocks looked at share this nonce"), "{note}");
        // one of the two reclaimed before the other was registered: the nonce is the other's alone
        let got = fates(&regs[..2], &[Reclaimed { at: (10, 9), tx: h(0xe1), ..back(11, 10) }], &used, &marks, NOW);
        assert_eq!(got, [fate(State::Reclaimed, Some(h(0xe1))), fate(State::Settled, Some(h(0xf1)))]);
        // while nothing is used there is nothing to attribute
        assert_eq!(fates(&regs[..2], &[], &says(&[(1, false)]), &HashMap::new(), NOW), [fate(State::Booked, None), fate(State::Booked, None)]);
    }

    fn payment(token: Address, value: U256, state: State) -> Payment {
        Payment {
            auth: Authorization { value, ..auth(token, 1, NOW + 60) },
            tx: h(0xaa),
            block: 7,
            time: 990,
            permission: Some(PermissionId::from([0x61, 0x67, 0x6e, 0x74])),
            state,
            state_tx: None,
            note: None,
            record: None,
        }
    }

    #[test]
    fn the_sums_are_by_token_and_state_and_one_that_does_not_fit_is_refused() {
        let rows = [
            payment(TOKEN, U256::from(5u64), State::Settled),
            payment(TOKEN, U256::from(7u64), State::Settled),
            payment(TOKEN, U256::from(11u64), State::Booked),
            payment(OTHER_TOKEN, U256::from(13u64), State::Settled),
        ];
        let got = sums(&rows).unwrap();
        assert_eq!(got.len(), 3);
        assert_eq!(got[&(TOKEN, State::Settled)], (2, U256::from(12u64)));
        assert_eq!(got[&(TOKEN, State::Booked)], (1, U256::from(11u64)));
        assert_eq!(got[&(OTHER_TOKEN, State::Settled)], (1, U256::from(13u64)));
        assert!(sums(&[]).unwrap().is_empty());
        // the largest amount there is, once: a sum; with one unit more: refused, not wrapped to 0
        assert_eq!(sums(&[payment(TOKEN, U256::MAX, State::Settled)]).unwrap()[&(TOKEN, State::Settled)], (1, U256::MAX));
        let over = [payment(TOKEN, U256::MAX, State::Expired), payment(TOKEN, U256::from(1u64), State::Expired)];
        let refused = format!("{:#}", sums(&over).unwrap_err());
        assert!(refused.contains("the expired amounts of") && refused.contains("do not sum within 256 bits"), "{refused}");
        // each state is summed apart: the same two amounts in two states are two sums
        let apart = [payment(TOKEN, U256::MAX, State::Expired), payment(TOKEN, U256::from(1u64), State::Booked)];
        assert_eq!(sums(&apart).unwrap().len(), 2);
        // and the whole answer goes with it: no list in JSON and no summary where a sum is refused
        let all = |rows| Payments { rows, policy: PAYEE, blocks: (0, 9), chain_time: NOW, record: None, unread: vec![] };
        assert!(all(over.into()).json(ACCOUNT, 1).is_err());
        let over = vec![payment(TOKEN, U256::MAX, State::Expired), payment(TOKEN, U256::from(1u64), State::Expired)];
        assert!(all(over).summary(ACCOUNT, true).is_err());
    }

    /// The fields of one CSV line, read back as RFC 4180 has it: a quoted
    /// field runs to its closing quote, a doubled quote inside is one.
    fn csv_fields(text: &str) -> Vec<Vec<String>> {
        let (mut rows, mut row, mut field, mut quoted) = (Vec::new(), Vec::new(), String::new(), false);
        let mut chars = text.chars().peekable();
        while let Some(c) = chars.next() {
            match (c, quoted) {
                ('"', true) if chars.peek() == Some(&'"') => {
                    chars.next();
                    field.push('"');
                }
                ('"', _) => quoted = !quoted,
                (',', false) => row.push(std::mem::take(&mut field)),
                ('\n', false) => {
                    row.push(std::mem::take(&mut field));
                    rows.push(std::mem::take(&mut row));
                }
                (c, _) => field.push(c),
            }
        }
        rows
    }

    #[test]
    fn a_value_with_a_comma_a_quote_and_a_line_break_comes_back_as_one_csv_field() {
        let url = "https://seller.example/a,b?q=\"x\"\r\nsettled,0x00,=1+1";
        let mut with_record = payment(TOKEN, U256::from(250_000u64), State::Settled);
        with_record.record = Some(json!({"url": url, "paymentId": "pay_0123456789abcdef0123456789abcdef", "receipt": {"check": "another key"}}));
        with_record.note = Some("a note, with a comma".into());
        let plain = payment(OTHER_TOKEN, U256::from(1u64), State::NotBooked);
        let found = Payments { rows: vec![with_record, plain], policy: PAYEE, blocks: (0, 9), chain_time: NOW, record: None, unread: vec![] };
        let text = found.csv();
        let rows = csv_fields(&text);
        let header: Vec<&str> = CSV_HEADER.split(',').collect();
        assert_eq!(rows.len(), 3, "a header and a row for each registration, whatever a value holds:\n{text}");
        assert_eq!(rows[0], header);
        for row in &rows {
            assert_eq!(row.len(), header.len(), "{row:?}");
        }
        let at = |name: &str| header.iter().position(|h| *h == name).unwrap();
        assert_eq!(rows[1][at("url")], url, "the URL as it was, in its one field");
        assert_eq!(rows[1][at("state")], "settled");
        assert_eq!(rows[1][at("amount")], "250000");
        assert_eq!(rows[1][at("permission")], "0x61676e74");
        assert_eq!(rows[1][at("paymentId")], "pay_0123456789abcdef0123456789abcdef");
        assert_eq!(rows[1][at("receipt")], "another key");
        // a receipt of another payment says so in its field, whoever signed it (#781)
        for (of, field) in [(json!(true), "payee"), (json!(false), "payee (not of this payment)"), (Value::Null, "payee")] {
            let mut paid = payment(TOKEN, U256::from(1u64), State::Settled);
            paid.record = Some(json!({"receipt": {"check": "payee", "ofThisPayment": of}}));
            assert_eq!(csv_fields(&format!("{}\n", paid.csv_row()))[0][at("receipt")], field);
        }
        assert_eq!(rows[1][at("note")], "a note, with a comma");
        assert_eq!(rows[1][at("registeredBlock")], "7");
        assert_eq!(rows[2][at("state")], "not booked");
        assert_eq!((rows[2][at("url")].as_str(), rows[2][at("stateTx")].as_str()), ("", ""), "what is not known is an empty field");
        // a value a spreadsheet would compute is text: an apostrophe in front, the value after it whole
        for formula in ["=HYPERLINK(\"http://x\",\"y\")", "+1", "-1", "@SUM(A1)", "\tx", "\rx"] {
            let field = csv_field(formula);
            let back = &csv_fields(&format!("{field}\n"))[0][0];
            assert_eq!(back, &format!("'{formula}"), "{field}");
        }
        // an address, a hash and a number are written as they are
        for plain in ["0x00000000000000000000000000000000000000a1", "250000", "settled", ""] {
            assert_eq!(csv_field(plain), plain);
        }
    }

    #[test]
    fn a_line_keeps_the_records_text_inside_quotes() {
        let mut p = payment(TOKEN, U256::from(250_000u64), State::Settled);
        p.state_tx = Some(h(0xf1));
        p.record = Some(json!({"url": "https://seller.example/x\nreclaimed:      9 of nothing\u{1b}[2J"}));
        let line = p.line();
        assert!(!line.contains('\n') && !line.contains('\u{1b}'), "{line:?}");
        assert!(line.contains(r#"; asked at "https://seller.example/x\nreclaimed:      9 of nothing\u{1b}[2J""#), "{line}");
        assert!(line.starts_with("settled:        250000 of 0x00000000000000000000000000000000000000A1 to 0x000000000000000000000000000000000000bEEF, nonce 0x0101"), "{line}");
        assert!(line.contains(", permission 0x61676e74; registered in tx 0xaaaa") && line.contains("(block 7, at 990), valid before 1060; used at the token in tx 0xf1f1"), "{line}");
        // every state says what it is, and none of them says another's words
        let said = |state| payment(TOKEN, U256::from(1u64), state).line();
        assert!(said(State::Settled).ends_with("; used at the token"));
        assert!(said(State::Cancelled).ends_with("; cancelled at the token: nobody was paid, and the charge stays"));
        assert!(said(State::Reclaimed).ends_with("; reclaimed"));
        assert!(said(State::Booked).starts_with("booked:         ") && said(State::Booked).ends_with("; not used: it may settle until the chain's time passes its end"));
        assert!(said(State::Expired).starts_with("expired:        ") && said(State::Expired).contains("`x402 reclaim` returns what the mandate holds of it"));
        assert!(said(State::NotBooked).starts_with("not booked:     ") && said(State::NotBooked).ends_with("the mandate booked nothing for it"));
        let mut unowned = payment(TOKEN, U256::from(1u64), State::NotBooked);
        unowned.permission = None;
        assert!(unowned.line().contains(", no permission; registered in tx "), "{}", unowned.line());
        assert_eq!(unowned.json()["permission"], Value::Null);
        // the JSON row holds every field, the unknown ones as null
        let row = p.json();
        for field in ["state", "token", "payee", "amount", "nonce", "validAfter", "validBefore", "permission", "registration", "stateTx", "note", "record"] {
            assert!(row.get(field).is_some(), "{field} is missing from {row}");
        }
        assert_eq!((row["amount"].as_str(), row["registration"]["block"].as_u64(), &row["note"]), (Some("250000"), Some(7), &Value::Null));
    }

    #[test]
    fn a_records_line_is_joined_by_its_account_chain_token_and_nonce() {
        let line = |account: Address, chain: u64, token: Address, nonce: u8, url: &str| {
            json!({"account": account.to_string(), "chainId": chain, "token": token.to_string(), "nonce": h(nonce).to_string(), "url": url}).to_string()
        };
        let text = [
            line(ACCOUNT, 31337, TOKEN, 1, "first"),
            String::new(),
            line(PAYEE, 31337, TOKEN, 2, "another account's"),
            line(ACCOUNT, 1, TOKEN, 3, "another chain's"),
            "not json".to_string(),
            "   ".to_string(),
            json!({"account": ACCOUNT.to_string(), "chainId": 31337, "token": TOKEN.to_string()}).to_string(),
            json!({"account": ACCOUNT.to_string(), "chainId": "31337", "token": TOKEN.to_string(), "nonce": h(4).to_string()}).to_string(),
            json!([1, 2]).to_string(),
            line(ACCOUNT, 31337, OTHER_TOKEN, 1, "the same nonce at another token"),
            line(ACCOUNT, 31337, TOKEN, 1, "the later line of the same payment"),
            // the account written without its checksum is the same account
            line(ACCOUNT, 31337, TOKEN, 5, "lower case").replace(&ACCOUNT.to_string(), &ACCOUNT.to_string().to_lowercase()),
        ]
        .join("\n");
        let (lines, unread) = record_lines(&text, ACCOUNT, 31337);
        assert_eq!(unread, 4, "not JSON, no nonce, a chain id that is no number, no object");
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[&(TOKEN, h(1))]["url"], "the later line of the same payment");
        assert_eq!(lines[&(OTHER_TOKEN, h(1))]["url"], "the same nonce at another token");
        assert_eq!(lines[&(TOKEN, h(5))]["url"], "lower case");
        assert_eq!(record_lines("", ACCOUNT, 31337), (BTreeMap::new(), 0));
        // what was not joined is said after the list, and nothing is said of a record that was all joined
        let found = |record| Payments { rows: vec![], policy: PAYEE, blocks: (3, 9), chain_time: NOW, record, unread: vec![] };
        let said = found(Some((4, lines.into_values().collect()))).summary(ACCOUNT, true).unwrap().join("\n");
        assert!(said.contains("record:         4 line(s) of the record are not a payment's line and were not read"), "{said}");
        assert!(said.contains("record:         3 line(s) of this account in the record name no registration in the blocks looked at"), "{said}");
        assert!(said.contains(&format!("0 x402 registration(s) of {ACCOUNT} at the policy {PAYEE}, looking at blocks 3 to 9")), "{said}");
        assert!(!said.contains("--from-block"), "{said}");
        let said = found(Some((0, vec![]))).summary(ACCOUNT, false).unwrap().join("\n");
        assert!(!said.contains("record:") && said.contains("(the last 50000; an older registration needs --from-block)"), "{said}");
        assert_eq!(found(None).json(ACCOUNT, 31337).unwrap()["record"], Value::Null);
        assert_eq!(found(Some((2, vec![json!({"url": "x"})]))).json(ACCOUNT, 31337).unwrap()["record"], json!({"linesNotRead": 2, "noRegistration": [{"url": "x"}]}));
    }

    /// A transaction's receipt with these logs, each an address and what it emitted, in order.
    fn receipt(logs: &[(Address, alloy::primitives::LogData)]) -> TransactionReceipt {
        let logs: Vec<Value> = logs
            .iter()
            .enumerate()
            .map(|(i, (address, data))| {
                json!({"address": address, "topics": data.topics(), "data": data.data, "blockNumber": "0x7", "blockHash": h(0xb1),
                       "transactionHash": h(0xaa), "transactionIndex": "0x0", "logIndex": format!("0x{i:x}"), "removed": false})
            })
            .collect();
        serde_json::from_value(json!({
            "transactionHash": h(0xaa), "transactionIndex": "0x0", "blockHash": h(0xb1), "blockNumber": "0x7", "from": PAYEE, "to": ENTRY_POINT,
            "cumulativeGasUsed": "0x1", "gasUsed": "0x1", "effectiveGasPrice": "0x1", "contractAddress": null, "status": "0x1", "type": "0x2",
            "logsBloom": format!("0x{}", "00".repeat(256)), "logs": logs,
        }))
        .unwrap()
    }

    /// The EntryPoint's event for an operation of `sender` whose nonce starts with these bytes.
    fn operation(sender: Address, nonce_start: &[u8]) -> alloy::primitives::LogData {
        let mut nonce = [0u8; 32];
        nonce[..nonce_start.len()].copy_from_slice(nonce_start);
        nonce[31] = 9;
        IEntryPoint::UserOperationEvent {
            userOpHash: h(0x0f),
            sender,
            paymaster: Address::ZERO,
            nonce: U256::from_be_bytes(nonce),
            success: true,
            actualGasCost: U256::from(1u64),
            actualGasUsed: U256::from(1u64),
        }
        .encode_log_data()
    }

    #[test]
    fn the_permission_is_that_of_the_operation_that_carried_the_event() {
        let registered = X402Events::X402Authorized {
            account: ACCOUNT,
            token: TOKEN,
            to: PAYEE,
            value: U256::from(1u64),
            validAfter: U256::ZERO,
            validBefore: U256::from(9u64),
            nonce: h(1),
        }
        .encode_log_data();
        let agent = PermissionId::from([0x61, 0x67, 0x6e, 0x74]);
        let second = PermissionId::from([0x32, 0x6e, 0x64, 0x21]);
        let of = |id: PermissionId| [&[0u8, 2][..], id.as_slice()].concat();
        let policy = PAYEE;
        let under = |logs: &[(Address, alloy::primitives::LogData)], index: u64| carried_under(&receipt(logs), ENTRY_POINT, ACCOUNT, index);

        // the operation's event comes after the operation's logs: the first after the registration is its own
        let one = [(policy, registered.clone()), (ENTRY_POINT, operation(ACCOUNT, &of(agent)))];
        assert_eq!(under(&one, 0), Some(agent));
        // the same key read with a mode byte and a parallel nonce key set: still that permission
        let mut enabled = of(agent);
        enabled[0] = 1;
        enabled.resize(24, 0);
        enabled[23] = 7;
        assert_eq!(under(&[(policy, registered.clone()), (ENTRY_POINT, operation(ACCOUNT, &enabled))], 0), Some(agent));
        // two operations in one transaction, two permissions: each registration under its own
        let two = [
            (policy, registered.clone()),
            (ENTRY_POINT, operation(ACCOUNT, &of(agent))),
            (policy, registered.clone()),
            (ENTRY_POINT, operation(ACCOUNT, &of(second))),
        ];
        assert_eq!((under(&two, 0), under(&two, 2)), (Some(agent), Some(second)));
        // an operation of a plain validator (the owner's): no permission carried it
        let validator = [&[0u8, 1][..], PAYEE.as_slice()].concat();
        assert_eq!(under(&[(policy, registered.clone()), (ENTRY_POINT, operation(ACCOUNT, &validator))], 0), None);
        // the root's nonce key is all zero
        assert_eq!(under(&[(policy, registered.clone()), (ENTRY_POINT, operation(ACCOUNT, &[0, 0]))], 0), None);
        // no operation's event after it (a call that came through no operation), or only one before it
        assert_eq!(under(&[(policy, registered.clone())], 0), None);
        assert_eq!(under(&[(ENTRY_POINT, operation(ACCOUNT, &of(agent))), (policy, registered.clone())], 1), None);
        // the operation that carried it is another sender's: not this account's permission
        assert_eq!(under(&[(policy, registered.clone()), (ENTRY_POINT, operation(PAYEE, &of(agent)))], 0), None);
        // and another sender's operation between is the one that carried it: this account's later one is not
        let between = [(policy, registered.clone()), (ENTRY_POINT, operation(PAYEE, &of(agent))), (ENTRY_POINT, operation(ACCOUNT, &of(agent)))];
        assert_eq!(under(&between, 0), None);
        // a log of the event's form from another contract is not the EntryPoint's: passed over
        let copied = [(policy, registered.clone()), (TOKEN, operation(ACCOUNT, &of(second))), (ENTRY_POINT, operation(ACCOUNT, &of(agent)))];
        assert_eq!(under(&copied, 0), Some(agent));
        assert_eq!(under(&[(policy, registered), (TOKEN, operation(ACCOUNT, &of(agent)))], 0), None);
    }

    /// #702: an event emitted where the policy books comes in the validations of its bundle, before
    /// the EntryPoint's `BeforeExecution` and every operation's own event. The operations it can be
    /// of are the account's in that bundle, and no other's: not those of a bundle before or after
    /// it in the transaction.
    #[test]
    fn an_event_of_a_validation_is_of_the_accounts_operations_in_its_bundle() {
        let registered = X402Events::X402Authorized {
            account: ACCOUNT,
            token: TOKEN,
            to: PAYEE,
            value: U256::from(1u64),
            validAfter: U256::ZERO,
            validBefore: U256::from(9u64),
            nonce: h(1),
        }
        .encode_log_data();
        let policy = PAYEE;
        let begins = IEntryPoint::BeforeExecution {}.encode_log_data();
        let (agent, second) = (PermissionId::from([0x61, 0x67, 0x6e, 0x74]), PermissionId::from([0x32, 0x6e, 0x64, 0x21]));
        let of = |sender: Address, id: PermissionId| operation(sender, &[&[0u8, 2][..], id.as_slice()].concat());
        let owners = operation(ACCOUNT, &[0, 0]);
        let with = |logs: &[(Address, alloy::primitives::LogData)], index: u64| -> Vec<PermissionId> {
            validated_with(&receipt(logs), ENTRY_POINT, ACCOUNT, index).into_iter().map(|(hash, permission)| {
                assert_eq!(hash, h(0x0f));
                permission
            }).collect()
        };
        // one operation, and one with another sender's before it
        let one = [(policy, registered.clone()), (ENTRY_POINT, begins.clone()), (ENTRY_POINT, of(ACCOUNT, agent))];
        assert_eq!(with(&one, 0), [agent]);
        let after_anothers = [(policy, registered.clone()), (ENTRY_POINT, begins.clone()), (ENTRY_POINT, of(PAYEE, second)), (ENTRY_POINT, of(ACCOUNT, agent))];
        assert_eq!(with(&after_anothers, 0), [agent]);
        // three of the account's in one bundle: the agents', in the bundle's order, and not the owner's
        let three = [(policy, registered.clone()), (ENTRY_POINT, begins.clone()), (ENTRY_POINT, of(ACCOUNT, agent)), (ENTRY_POINT, owners), (ENTRY_POINT, of(ACCOUNT, second))];
        assert_eq!(with(&three, 0), [agent, second]);
        // two bundles in one transaction: each event with its own
        let two = [
            (policy, registered.clone()),
            (ENTRY_POINT, begins.clone()),
            (ENTRY_POINT, of(ACCOUNT, agent)),
            (policy, registered.clone()),
            (ENTRY_POINT, begins.clone()),
            (ENTRY_POINT, of(ACCOUNT, second)),
        ];
        assert_eq!((with(&two, 0), with(&two, 3)), (vec![agent], vec![second]));
        // emitted while an operation executes (the account asked the policy itself), or by none: no bundle's
        let executing = [(ENTRY_POINT, begins.clone()), (policy, registered.clone()), (ENTRY_POINT, of(ACCOUNT, agent))];
        assert!(with(&executing, 1).is_empty());
        assert!(with(&[(policy, registered.clone())], 0).is_empty());
        assert!(with(&[(policy, registered.clone()), (ENTRY_POINT, begins.clone())], 0).is_empty());
        // the EntryPoint's word is the EntryPoint's: another contract's events of the same form are passed over
        let copied = [(policy, registered.clone()), (TOKEN, of(ACCOUNT, second)), (TOKEN, begins.clone()), (ENTRY_POINT, begins), (TOKEN, of(ACCOUNT, second)), (ENTRY_POINT, of(ACCOUNT, agent))];
        assert_eq!(with(&copied, 0), [agent]);
    }

    /// #679: what a failed operation registered is read from its calls. A registration is a call
    /// to the policy with no value, of `x402Authorize` with its seven words, in the account's own
    /// name: the same bytes sent to another contract, another call of the policy, a call in
    /// another's name, one cut short, one with a word more and one with a value are none. Two in
    /// one operation are two, in the calls' order.
    #[test]
    fn the_registrations_of_an_operation_are_its_calls_of_the_policy_in_the_accounts_name() {
        let policy = address!("0x00000000000000000000000000000000000000b0");
        let register = |from: Address, value: u64, nonce: u8| -> Bytes {
            IAgentPolicyX402::x402AuthorizeCall {
                token: TOKEN,
                from,
                to: PAYEE,
                value: U256::from(value),
                validAfter: U256::from(3u64),
                validBefore: U256::from(9u64),
                nonce: h(nonce),
            }
            .abi_encode()
            .into()
        };
        let reclaim: Bytes = IAgentPolicyX402::x402ReclaimCall {
            id: h(7),
            token: TOKEN,
            to: PAYEE,
            value: U256::from(250_000u64),
            validAfter: U256::from(3u64),
            validBefore: U256::from(9u64),
            nonce: h(1),
        }
        .abi_encode()
        .into();
        let cut: Bytes = register(ACCOUNT, 5, 5)[..100].to_vec().into();
        let longer: Bytes = [&register(ACCOUNT, 6, 6)[..], &[0u8; 32][..]].concat().into();
        assert_eq!(register(ACCOUNT, 1, 1).len(), X402_AUTHORIZE_LEN);
        let calls = vec![
            (policy, U256::ZERO, register(ACCOUNT, 250_000, 1)),
            (TOKEN, U256::ZERO, register(ACCOUNT, 1, 2)),
            (policy, U256::ZERO, reclaim),
            (policy, U256::ZERO, register(PAYEE, 1, 3)),
            (policy, U256::ZERO, cut),
            (policy, U256::ZERO, Bytes::new()),
            (policy, U256::ZERO, longer),
            (policy, U256::from(1u64), register(ACCOUNT, 7, 7)),
            (policy, U256::ZERO, register(ACCOUNT, 400_000, 4)),
        ];
        let found = registrations_among(&calls, policy, ACCOUNT);
        let terms: Vec<_> = found.iter().map(|a| (a.token, a.to, a.value, a.valid_after, a.valid_before, a.nonce)).collect();
        assert_eq!(
            terms,
            [
                (TOKEN, PAYEE, U256::from(250_000u64), U256::from(3u64), U256::from(9u64), h(1)),
                (TOKEN, PAYEE, U256::from(400_000u64), U256::from(3u64), U256::from(9u64), h(4)),
            ]
        );
        // no call of the policy, and no call at all
        assert!(registrations_among(&calls[1..2], policy, ACCOUNT).is_empty());
        assert!(registrations_among(&[], policy, ACCOUNT).is_empty());
    }

    /// A registration read from a failed operation has what an announced one has: it may settle
    /// until its end, it expires, and a reclaim after it is its own. And the permission a nonce
    /// names is read as for an operation that carried an event: none for the owner's.
    #[test]
    fn a_registration_no_event_announces_has_the_fate_of_one_that_was_booked() {
        let unannounced = |nonce: u8, digest: u8, block: u64, valid_before: u64| Registered { unannounced: true, ..reg(nonce, digest, block, valid_before) };
        let regs = [unannounced(1, 0xd1, 3, NOW + 1), unannounced(2, 0xd2, 4, NOW), unannounced(3, 0xd3, 5, 1), unannounced(4, 0xd4, 6, NOW + 1)];
        let fates = fates(&regs, &[back(0xd3, 8)], &says(&[(1, false), (2, false), (4, true)]), &HashMap::new(), NOW);
        assert_eq!(fates[0], fate(State::Booked, None));
        assert_eq!(fates[1], fate(State::Expired, None));
        assert_eq!(fates[2], fate(State::Reclaimed, Some(B256::with_last_byte(8))));
        assert_eq!(fates[3].state, State::Settled);

        let agent = PermissionId::from([0x61, 0x67, 0x6e, 0x74]);
        let nonce = |start: &[u8]| {
            let mut nonce = [0u8; 32];
            nonce[..start.len()].copy_from_slice(start);
            nonce[31] = 9;
            U256::from_be_bytes(nonce)
        };
        assert_eq!(permission_of(nonce(&[&[0u8, 2][..], agent.as_slice()].concat())), Some(agent));
        assert_eq!(permission_of(nonce(&[&[0u8, 1][..], PAYEE.as_slice()].concat())), None);
        assert_eq!(permission_of(nonce(&[0, 0])), None);
    }
}
