//! `permission review` and `permission spent`: a mandate beside what its
//! agent did under it.
//!
//! A mandate is public on chain. Whatever it allows and the agent never does
//! is readable by anyone probing the agent, and of no use to the owner: the
//! gap between the two is attack surface. The review reads the agent's
//! operations under the permission since its last install (the EntryPoint's
//! `UserOperationEvent`s and the transactions that carried them, the calls
//! inside a Safe transaction as the judge the mandate pinned reads them) and
//! says, entry by entry, what was used and what was not. An operation is
//! read from its transaction's own call of the EntryPoint, `handleOps` or
//! `handleAggregatedOps`, and only where it hashes to the event's
//! `userOpHash`; one that is not read is named by its transaction and never
//! taken for an operation that did nothing (#492). With `--out` it
//! writes the config without what was not, for the owner to install in place
//! with `permission rotate --old-id <the same id>`. Nothing is signed or sent.
//!
//! `permission spent` says how much of each budget the current window has
//! used, for a script that tells the owner before a budget runs out: the
//! window the owner sets is worth as much as the time it takes to notice.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::path::Path;

use alloy::consensus::Transaction as _;
use alloy::primitives::{Address, Bytes, FixedBytes, B256, U256};
use alloy::providers::Provider;
use alloy::sol_types::{SolCall, SolEvent};
use anyhow::{bail, Context, Result};

use crate::abi::{IAgentPolicyCarry, IAgentPolicyTotals, IAgentPolicyTrading, IAgentPolicyView, IAgentPolicyX402, IEntryPoint, IShapeJudge};
use crate::agent::{PayeeWord, Payees};
use crate::chain::{answer, handed_operations, Installed, Session};
use crate::kernel::{self, PermissionId};

type Selector = FixedBytes<4>;

const TRANSFER: [u8; 4] = [0xa9, 0x05, 0x9c, 0xbb];
const TRANSFER_FROM: [u8; 4] = [0x23, 0xb8, 0x72, 0xdd];
const APPROVE: [u8; 4] = [0x09, 0x5e, 0xa7, 0xb3];
const INCREASE_ALLOWANCE: [u8; 4] = [0x39, 0x50, 0x93, 0x51];
/// ERC-6909's `transfer(receiver, id, amount)` and `transferFrom(sender, receiver, id, amount)`,
/// from the one list of them, and `approve(spender, id, amount)`.
const ID_TRANSFER: [u8; 4] = crate::chain::ID_TRANSFERS[0];
const ID_TRANSFER_FROM: [u8; 4] = crate::chain::ID_TRANSFERS[1];
const ID_APPROVE: [u8; 4] = [0x42, 0x6a, 0x84, 0x93];
/// `Safe.execTransaction(...)`: what a mandate's wallet entry admits.
const SAFE_EXEC: [u8; 4] = [0x6a, 0x76, 0x12, 0x02];
/// The roles a shape judge gives its selectors (`IShapeJudge.sol`).
const SHAPE_WALLET: u8 = 2;
const SHAPE_BATCH: u8 = 3;
/// Under thirty days of operations read, the review says that an action the
/// agent takes now and then may not be among them.
const SHORT_SPAN_SECS: u64 = 2_592_000;

/// One operation of the agent under the permission.
struct Op {
    /// The transaction that carried it.
    tx: B256,
    time: u64,
    success: bool,
    /// What the account paid for its gas; zero when a paymaster paid.
    gas: U256,
    /// Its calls, those inside a Safe transaction included, as `(target,
    /// value, calldata)`; `None` when it is not read: its transaction is not
    /// a call of the EntryPoint that hands it over
    /// ([`crate::chain::handed_operations`]), or its calldata is not an
    /// `execute` this reads.
    calls: Option<Vec<(Address, U256, Bytes)>>,
    /// A Safe transaction or batch in it that no pinned judge read.
    unread_inner: bool,
}

#[derive(Default, Clone, Copy)]
struct Seen {
    count: u32,
    last: u64,
}

impl Seen {
    fn note(&mut self, time: u64) {
        self.count = self.count.saturating_add(1);
        self.last = self.last.max(time);
    }
}

/// What the operations used, entry by entry, and what they moved per window.
#[derive(Default)]
struct Usage {
    entries: HashMap<(Address, Selector), Seen>,
    payees: HashMap<(Address, Address), Seen>,
    venues: HashMap<Address, Seen>,
    /// Who each token went to, payee list or not.
    recipients: BTreeMap<Address, BTreeSet<Address>>,
    /// The tokens paid to a recipient the agent named: by `transfer`,
    /// `transferFrom` or x402, not by an approval alone (#514).
    transferred: BTreeSet<Address>,
    /// Who each ERC-6909 id went to, by a transfer or an approval: what an
    /// open list of its is closed to (#605). Its amounts are not counted.
    id_recipients: BTreeMap<(Address, U256), BTreeSet<Address>>,
    /// A token's largest charge in one operation.
    token_op_max: HashMap<Address, U256>,
    /// A token's charges per window.
    token_window: HashMap<(Address, u64), U256>,
    /// Native value sent per window, inside a Safe transaction included.
    native_window: HashMap<u64, U256>,
    /// The gas the account paid per window, as the EntryPoint charged it.
    gas_window: HashMap<u64, U256>,
    ops: u32,
    reverted: u32,
    /// The transaction of each operation whose calls were not read: what it
    /// used or charged is not known, and is never taken for nothing (#492).
    unread: Vec<B256>,
    /// The transaction of each operation with a Safe transaction or batch
    /// in it that no pinned judge read.
    unread_inner: Vec<B256>,
    /// An operation with a Safe transaction or an order: what it charged a
    /// token is not read without the judge or the venue's decoder.
    opaque: bool,
    /// An order registered at a venue: the token it was charged to is not
    /// read, so no token is unused for sure.
    orders: bool,
    first: Option<u64>,
    last: Option<u64>,
}

fn add(map_value: &mut U256, amount: U256) -> Result<()> {
    *map_value = map_value.checked_add(amount).context("an amount past 2^256 in the operations read")?;
    Ok(())
}

/// The calldata's argument word `i`, after the selector.
fn word(data: &[u8], i: usize) -> Option<&[u8]> {
    let start = i.checked_mul(32)?.checked_add(4)?;
    data.get(start..start.checked_add(32)?)
}

fn word_address(data: &[u8], i: usize) -> Option<Address> {
    word(data, i).map(|w| Address::from_slice(&w[12..]))
}

fn selector_of(data: &[u8]) -> Selector {
    data.get(..4).map(Selector::from_slice).unwrap_or_default()
}

/// The window a time falls in: its index under a period, 0 for one budget
/// over the mandate's life.
fn window(time: u64, period: u64) -> u64 {
    time.checked_div(period).unwrap_or(0)
}

/// A time's date and time of day in UTC, as year, month, day, hour, minute
/// and second: the civil-from-days algorithm (days since 1970-01-01,
/// 400-year eras of 146,097 days). `None` for a time out of its range.
fn civil(time: u64) -> Option<[u64; 6]> {
    let (days, secs) = (time.checked_div(86_400)?, time.checked_rem(86_400)?);
    let z = days.checked_add(719_468)?;
    let era = z.checked_div(146_097)?;
    let doe = z.checked_sub(era.checked_mul(146_097)?)?;
    let yoe = doe
        .checked_sub(doe.checked_div(1_460)?)?
        .checked_add(doe.checked_div(36_524)?)?
        .checked_sub(doe.checked_div(146_096)?)?
        .checked_div(365)?;
    let doy = doe.checked_sub(yoe.checked_mul(365)?.checked_add(yoe.checked_div(4)?)?.checked_sub(yoe.checked_div(100)?)?)?;
    let mp = doy.checked_mul(5)?.checked_add(2)?.checked_div(153)?;
    let day = doy.checked_sub(mp.checked_mul(153)?.checked_add(2)?.checked_div(5)?)?.checked_add(1)?;
    let month = if mp < 10 { mp.checked_add(3)? } else { mp.checked_sub(9)? };
    let year = yoe.checked_add(era.checked_mul(400)?)?.checked_add(u64::from(month <= 2))?;
    Some([year, month, day, secs.checked_div(3_600)?, secs.checked_rem(3_600)?.checked_div(60)?, secs.checked_rem(60)?])
}

/// A block's time as a UTC date and minute.
pub(crate) fn utc(time: u64) -> String {
    match civil(time) {
        Some([year, month, day, hour, minute, _]) => format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02} UTC"),
        None => format!("{time} (unix)"),
    }
}

/// A block's time as ISO 8601 writes it, to the second: `2025-09-23T12:00:00Z`.
pub(crate) fn utc_iso(time: u64) -> Option<String> {
    civil(time).map(|[year, month, day, hour, minute, second]| format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z"))
}

/// How many windows a budget still starts afresh in until `valid_until`, the
/// current one included: what bounds a mandate with a window over its life
/// (budget times this). 1 without a period (one budget for the mandate's
/// life), 0 once the mandate has ended.
fn windows_left(now: u64, valid_until: u64, period: u64) -> Option<u64> {
    if valid_until < now {
        return Some(0);
    }
    if period == 0 {
        return Some(1);
    }
    window(valid_until, period).checked_sub(window(now, period))?.checked_add(1)
}

/// The bound in words, for a report's `bound:` line.
fn bound_line(windows: u64, valid_until: u64, period: u64) -> String {
    if period == 0 {
        format!("one budget over the mandate's life, until validUntil {}", utc(valid_until))
    } else {
        format!("{windows} window(s) left until validUntil {}, this one included: each budget at most {windows} times over", utc(valid_until))
    }
}

/// `part` as a whole percentage of `whole`, rounded down; `None` for a whole of 0.
fn percent(part: U256, whole: U256) -> Option<U256> {
    part.checked_mul(U256::from(100u8))?.checked_div(whole)
}

/// A share as `permission spent` writes it after the amounts, ` (p%)`, and
/// the whole percentage. A share rounded down to 0 reads as nothing spent:
/// below 1% it says so. Nothing for a whole of 0.
fn share_text(part: U256, whole: U256) -> (U256, String) {
    match percent(part, whole) {
        Some(p) if p.is_zero() && !part.is_zero() => (p, " (<1%)".to_string()),
        Some(p) => (p, format!(" ({p}%)")),
        None => (U256::ZERO, String::new()),
    }
}

/// The transactions of the operations a report did not read, each once and
/// in full, for the line that names them (#492).
fn transactions(of: &[B256]) -> String {
    let mut seen = BTreeSet::new();
    of.iter().filter(|hash| seen.insert(**hash)).map(B256::to_string).collect::<Vec<_>>().join(", ")
}

/// What the chain holds of a mandate's totals over its life (#470): `(total,
/// spent)` of each that is set. Empty on a policy from before totals.
#[derive(Default)]
struct ChainTotals {
    native: Option<(U256, U256)>,
    tokens: HashMap<Address, (U256, U256)>,
    ids: HashMap<(Address, U256), (U256, U256)>,
}

/// Where the counts the policy holds for a permission's installation of now
/// come from, as a window sees them (#497). An installation starts from the
/// counts of the one it continues (#287), each with the window it is of.
enum Carried {
    /// The installation was there before the window began: a count that no
    /// operation of the window made is an earlier window's.
    Earlier,
    /// It began in this window and continues none: all it counts was charged
    /// in this window.
    Nothing,
    /// It began in this window and continues this ended installation, which
    /// says for each token which window its count is of.
    From(kernel::Carry),
    /// It began in this window, or may have, and what it continues is not
    /// read: why.
    Unknown(String),
}

/// The most a budget can still give from now: a budget in each window left
/// (`by_budget`, #463), or what its total has left where that is less
/// (#470), and then which one binds.
fn bound(by_budget: U256, total: Option<&(U256, U256)>) -> String {
    match total {
        None => by_budget.to_string(),
        Some((total, spent)) if total.saturating_sub(*spent) < by_budget => {
            format!("{}: what its total of {total} has left, {spent} spent", total.saturating_sub(*spent))
        }
        Some((total, spent)) => format!("{by_budget}; its total of {total} has {} left", total.saturating_sub(*spent)),
    }
}

impl Usage {
    /// Counts one operation's calls against the mandate's entries. `tokens`
    /// are the mandate's limited tokens, `policy` the policy module.
    /// `id_contracts`: the ERC-6909 contracts the mandate limits ids of.
    fn tally(&mut self, op: &Op, tokens: &BTreeSet<Address>, id_contracts: &BTreeSet<Address>, policy: Address, period: u64) -> Result<()> {
        self.ops = self.ops.saturating_add(1);
        if !op.success {
            self.reverted = self.reverted.saturating_add(1);
        }
        if op.unread_inner {
            self.unread_inner.push(op.tx);
        }
        self.first = Some(self.first.map_or(op.time, |f| f.min(op.time)));
        self.last = Some(self.last.map_or(op.time, |l| l.max(op.time)));
        let w = window(op.time, period);
        add(self.gas_window.entry(w).or_default(), op.gas)?;
        let Some(calls) = &op.calls else {
            self.unread.push(op.tx);
            return Ok(());
        };
        // what each token was charged in this operation
        let mut charged: HashMap<Address, U256> = HashMap::new();
        for (target, value, data) in calls {
            let selector = selector_of(data);
            self.entries.entry((*target, selector)).or_default().note(op.time);
            add(self.native_window.entry(w).or_default(), *value)?;
            if selector.0 == SAFE_EXEC {
                self.opaque = true;
            }
            if tokens.contains(target) {
                let (who, amount) = match selector.0 {
                    TRANSFER | APPROVE | INCREASE_ALLOWANCE => (word_address(data, 0), word(data, 1)),
                    TRANSFER_FROM => (word_address(data, 1), word(data, 2)),
                    _ => (None, None),
                };
                if let (Some(who), Some(amount)) = (who, amount) {
                    self.payees.entry((*target, who)).or_default().note(op.time);
                    self.recipients.entry(*target).or_default().insert(who);
                    if matches!(selector.0, TRANSFER | TRANSFER_FROM) {
                        self.transferred.insert(*target);
                    }
                    add(charged.entry(*target).or_default(), U256::from_be_slice(amount))?;
                }
            }
            if id_contracts.contains(target) {
                let (who, of) = match selector.0 {
                    ID_TRANSFER | ID_APPROVE => (word_address(data, 0), word(data, 1)),
                    ID_TRANSFER_FROM => (word_address(data, 1), word(data, 2)),
                    _ => (None, None),
                };
                if let (Some(who), Some(of)) = (who, of) {
                    self.id_recipients.entry((*target, U256::from_be_slice(of))).or_default().insert(who);
                }
            }
            if *target == policy {
                if let Ok(a) = IAgentPolicyX402::x402AuthorizeCall::abi_decode(data) {
                    self.payees.entry((a.token, a.to)).or_default().note(op.time);
                    self.recipients.entry(a.token).or_default().insert(a.to);
                    self.transferred.insert(a.token);
                    add(charged.entry(a.token).or_default(), a.value)?;
                } else if let Ok(o) = IAgentPolicyTrading::orderRegisterCall::abi_decode(data) {
                    self.venues.entry(o.decoder).or_default().note(op.time);
                    self.opaque = true;
                    self.orders = true;
                }
            }
        }
        for (token, amount) in charged {
            let max = self.token_op_max.entry(token).or_default();
            *max = (*max).max(amount);
            add(self.token_window.entry((token, w)).or_default(), amount)?;
        }
        Ok(())
    }

    fn most_in_a_window<K: Copy>(map: &HashMap<K, U256>) -> U256 {
        map.values().copied().max().unwrap_or_default()
    }
}

impl Session {
    /// The agent's operations under the permission `id` in the blocks
    /// `from..=to`, in order. `judges` maps a selector to the shape judge the
    /// mandate pinned for it and its role; the calls inside a Safe
    /// transaction are read with it.
    async fn agent_operations(
        &self,
        id: PermissionId,
        from: u64,
        to: u64,
        judges: &HashMap<Selector, (Address, u8)>,
    ) -> Result<Vec<Op>> {
        use IEntryPoint::UserOperationEvent;
        let key = kernel::permission_nonce_key(id).to_be_bytes::<24>();
        let base = alloy::rpc::types::Filter::new()
            .address(self.dep.entry_point)
            .event_signature(UserOperationEvent::SIGNATURE_HASH)
            .topic2(B256::left_padding_from(self.account.as_slice()));
        let (logs, _) = crate::x402::scan_in_chunks(from, to, |lo, hi| {
            let filter = base.clone().from_block(lo).to_block(hi);
            async move { Ok(self.provider.get_logs(&filter).await?) }
        })
        .await?;
        let mut logs: Vec<_> = logs.into_iter().filter(|l| l.address() == self.dep.entry_point).collect();
        logs.sort_by_key(|l| (l.block_number, l.log_index));

        let mut txs: HashMap<B256, Vec<IEntryPoint::PackedUserOperation>> = HashMap::new();
        let mut times: HashMap<u64, u64> = HashMap::new();
        let mut ops = Vec::new();
        for log in logs {
            let Ok(ev) = UserOperationEvent::decode_log(&log.inner) else { continue };
            // the RPC's answer is held to the question asked: this account, this permission's key
            if ev.sender != self.account || ev.nonce.to_be_bytes::<32>()[..24] != key {
                continue;
            }
            let (Some(hash), Some(block)) = (log.transaction_hash, log.block_number) else { continue };
            if let std::collections::hash_map::Entry::Vacant(slot) = txs.entry(hash) {
                let tx = self
                    .provider
                    .get_transaction_by_hash(hash)
                    .await?
                    .with_context(|| format!("the RPC has an operation's event and not its transaction {hash}"))?;
                slot.insert(handed_operations(tx.to(), tx.input(), self.dep.entry_point));
            }
            let time = match times.get(&block) {
                Some(t) => *t,
                None => {
                    let t = self
                        .provider
                        .get_block_by_number(block.into())
                        .await?
                        .with_context(|| format!("the RPC does not serve block {block}"))?
                        .header
                        .timestamp;
                    times.insert(block, t);
                    t
                }
            };
            // The event's operation among those the transaction handed over: the one that hashes
            // to the event's `userOpHash`, which binds its sender, its nonce and its calldata. So
            // an operation of another sender, another of ours, or calldata that is not what the
            // EntryPoint ran is never read in its place (#492)
            let op = txs.get(&hash).and_then(|carried| {
                carried
                    .iter()
                    .find(|op| owner_core::user_op::user_op_hash(&Self::packed(op), self.dep.entry_point, self.dep.chain_id) == ev.userOpHash)
            });
            let (calls, unread_inner) = match op.and_then(|op| kernel::decode_execute(&op.callData)) {
                Some(calls) => {
                    let (calls, unread) = self.with_inner_calls(calls, judges).await?;
                    (Some(calls), unread)
                }
                None => (None, false),
            };
            let gas = if ev.paymaster.is_zero() { ev.actualGasCost } else { U256::ZERO };
            ops.push(Op { tx: hash, time, success: ev.success, gas, calls, unread_inner });
        }
        Ok(ops)
    }

    /// The calls with those inside each Safe transaction after it (and those
    /// inside a batch the Safe delegates to), as the pinned judges read
    /// them. Says whether a Safe transaction or batch was left unread.
    async fn with_inner_calls(
        &self,
        calls: Vec<(Address, U256, Bytes)>,
        judges: &HashMap<Selector, (Address, u8)>,
    ) -> Result<(Vec<(Address, U256, Bytes)>, bool)> {
        let mut out = Vec::new();
        let mut unread = false;
        for (target, value, data) in calls {
            let selector = selector_of(&data);
            let wallet = judges.get(&selector).filter(|(_, role)| *role == SHAPE_WALLET).map(|(j, _)| *j);
            out.push((target, value, data.clone()));
            let Some(judge) = wallet else {
                unread |= selector.0 == SAFE_EXEC;
                continue;
            };
            let Some(inner) = self.judge_read(judge, selector, &data).await? else {
                unread = true;
                continue;
            };
            for (to, v, d, delegate) in inner {
                let batch = judges.get(&selector_of(&d)).filter(|(_, role)| *role == SHAPE_BATCH).map(|(j, _)| *j);
                out.push((to, v, d.clone()));
                if !delegate {
                    continue;
                }
                match batch {
                    Some(judge) => match self.judge_read(judge, selector_of(&d), &d).await? {
                        Some(legs) => out.extend(legs.into_iter().map(|(t, v, d, _)| (t, v, d))),
                        None => unread = true,
                    },
                    None => unread = true,
                }
            }
        }
        Ok((out, unread))
    }

    /// What a shape judge reads inside `data`: `(to, value, calldata,
    /// delegate)` per call, or `None` when it does not read it.
    async fn judge_read(&self, judge: Address, selector: Selector, data: &Bytes) -> Result<Option<Vec<(Address, U256, Bytes, bool)>>> {
        let read = answer(IShapeJudge::new(judge, self.provider.clone()).read(selector, data.clone()).call().await)?;
        let Some(read) = read.filter(|r| r.ok) else { return Ok(None) };
        let mut out = Vec::new();
        for c in read.calls {
            let (Ok(start), Ok(end)) = (usize::try_from(c.start), usize::try_from(c.end)) else { return Ok(None) };
            let Some(slice) = data.get(start..end) else { return Ok(None) };
            out.push((c.to, c.value, Bytes::copy_from_slice(slice), c.delegate));
        }
        Ok(Some(out))
    }

    /// The totals the permission's mandate on `policy` holds (#470), for the
    /// native budget and for those of `tokens` and `ids` that have one.
    async fn chain_totals(&self, policy: Address, id32: B256, tokens: &[Address], ids: &[(Address, U256)]) -> Result<ChainTotals> {
        let view = IAgentPolicyTotals::new(policy, self.provider.clone());
        let set = |limit: u128, spent: u128| (limit != 0).then(|| (U256::from(limit), U256::from(spent)));
        let mut out = ChainTotals::default();
        // a policy from before totals answers nothing
        let Some(native) = answer(view.total(self.account, id32).call().await)? else { return Ok(out) };
        out.native = set(native.limit, native.spent);
        for token in tokens {
            if let Some(t) = answer(view.tokenTotal(self.account, id32, *token).call().await)?.and_then(|r| set(r.limit, r.spent)) {
                out.tokens.insert(*token, t);
            }
        }
        for (token, id) in ids {
            if let Some(t) = answer(view.idTotal(self.account, id32, *token, *id).call().await)?.and_then(|r| set(r.limit, r.spent)) {
                out.ids.insert((*token, *id), t);
            }
        }
        Ok(out)
    }

    /// Where the counts of the permission's installation `epoch` come from,
    /// for the window whose first block is `from` (#497).
    ///
    /// The policy keeps no time of an install. Whether the installation was
    /// there before the window is asked of the policy's state in the block
    /// before the window's first, which a node answers or refuses and cannot
    /// leave out. A node that says the same of the chain's first block does
    /// not read the block it is asked for (no installation is that old), and
    /// its word is not taken. Where that state does not hold the
    /// installation, or the node does not serve it, the install is looked
    /// for in the policy's logs of the window's blocks, and what it
    /// continues is read from its transaction. Logs that show no install are
    /// taken for "before the window" only where the state did not say
    /// otherwise; a log read that fails is an error.
    async fn carried_into(&self, policy: Address, id32: B256, epoch: u32, from: u64, latest: u64) -> Result<Carried> {
        let before = match from.checked_sub(1) {
            Some(block) => self.installed_at(policy, id32, epoch, block).await,
            None => None,
        };
        if before == Some(true) && self.installed_at(policy, id32, epoch, 0).await != Some(true) {
            return Ok(Carried::Earlier);
        }
        Ok(match self.last_install(policy, id32, from, latest).await? {
            Some((hash, block)) => match self.read_install(PermissionId::from_slice(&id32[..4]), policy, hash, block, (from, latest)).await {
                Ok(installed) => installed.terms.carry.map_or(Carried::Nothing, Carried::From),
                Err(why) => Carried::Unknown(format!(
                    "the permission was installed in this window by the transaction {hash}, and what that install continues is not read ({why:#})"
                )),
            },
            None if before == Some(false) => Carried::Unknown(format!(
                "the policy's state puts the permission's install in this window, and its logs of the blocks {from}..{latest} do not show it"
            )),
            None => Carried::Earlier,
        })
    }

    /// The selectors the mandate's pinned judges read, with each judge's role for it.
    async fn judges(&self, installed: &Installed) -> Result<HashMap<Selector, (Address, u8)>> {
        let mut out = HashMap::new();
        for (judge, _) in &installed.terms.shapes {
            if let Some(s) = answer(IShapeJudge::new(*judge, self.provider.clone()).shapes().call().await)? {
                for (selector, role) in s.selectors.into_iter().zip(s.roles) {
                    out.insert(selector, (*judge, role));
                }
            }
        }
        Ok(out)
    }

    /// `permission review`: the mandate as installed, beside what the agent
    /// did under it since. With `out`, the config at `config` without what
    /// it never used is written there (`close_payees`: and an open payee
    /// list closed to the addresses it paid).
    pub async fn review_text(
        &self,
        from_block: Option<u64>,
        config: &Path,
        out: Option<&Path>,
        close_payees: bool,
    ) -> Result<String> {
        let id = self.cfg.permission_id()?;
        let Some(installed) = self.installed_terms(from_block).await? else {
            bail!("the permission {id} is not installed on {}: nothing to review", self.account);
        };
        if let Some(path) = out {
            // the proposal is the config narrowed: the config must be the mandate on chain
            if path.exists() {
                bail!("{} exists: the proposal is written to a new file only", path.display());
            }
            let (_, differ) = self.permission_text(true).await?;
            let (_, more) = self.installed_text(from_block).await?;
            if differ.saturating_add(more) > 0 {
                bail!(
                    "the config is not the mandate on chain ({} line(s) differ: `permission show --installed --check`): \
                     a proposal made from it would not be the installed mandate narrowed",
                    differ.saturating_add(more)
                );
            }
        }
        let terms = &installed.terms;
        let period = terms.trading.as_ref().map_or(0, |(p, _)| u64::from(*p));
        let latest = self.provider.get_block_number().await?;
        let judges = self.judges(&installed).await?;
        let ops = self.agent_operations(id, installed.block, latest, &judges).await?;
        let tokens: BTreeSet<Address> = terms.tokens.iter().map(|t| t.0).collect();
        let id_contracts: BTreeSet<Address> = terms.ids.iter().map(|i| i.0).collect();
        let mut usage = Usage::default();
        for op in &ops {
            usage.tally(op, &tokens, &id_contracts, installed.policy, period)?;
        }

        let mut t = String::new();
        let install_time = self.provider.get_block_by_number(installed.block.into()).await?.map(|b| b.header.timestamp);
        writeln!(
            t,
            "review:         permission {id} on the policy {}: installed by the transaction {} (block {}{})",
            installed.policy,
            installed.hash,
            installed.block,
            install_time.map(|s| format!(", {}", utc(s))).unwrap_or_default()
        )?;
        let span = match (usage.first, usage.last) {
            (Some(f), Some(l)) => format!(", from {} to {}", utc(f), utc(l)),
            _ => String::new(),
        };
        writeln!(
            t,
            "read:           {} operation(s) of the agent under it, blocks {}..{latest}{span}; {} reverted after validation: charged all the \
             same, and what they asked for counts as used",
            usage.ops, installed.block, usage.reverted
        )?;
        let line = |t: &mut String, state: &str, what: String| writeln!(t, "  {state:<13} {what}");
        let seen = |s: Option<&Seen>| match s {
            Some(s) => format!("{} operation(s), last {}", s.count, utc(s.last)),
            None => String::new(),
        };
        let mut unused_entries = 0usize;
        for (target, selector) in &terms.allow {
            let s = usage.entries.get(&(*target, *selector));
            if s.is_none() {
                unused_entries = unused_entries.saturating_add(1);
            }
            line(&mut t, if s.is_some() { "used" } else { "UNUSED" }, format!("allow  {target} {selector}  {}", seen(s)))?;
        }
        for (token, max, budget, _) in &terms.tokens {
            let used = usage.recipients.contains_key(token) || terms.allow.iter().any(|(a, s)| a == token && usage.entries.contains_key(&(*a, *s)));
            let op_max = usage.token_op_max.get(token).copied().unwrap_or_default();
            let window_max = Usage::most_in_a_window(
                &usage.token_window.iter().filter(|((k, _), _)| k == token).map(|((_, w), v)| (*w, *v)).collect(),
            );
            let over = if period == 0 { "over the mandate's life" } else { "in one window" };
            line(
                &mut t,
                if used { "used" } else { "UNUSED" },
                format!("token  {token}: most in one operation {op_max} (cap {max}); most {over} {window_max} (budget {budget})"),
            )?;
        }
        let mut unused_payees = 0usize;
        for (token, list) in &terms.payees {
            for payee in list {
                let s = usage.payees.get(&(*token, *payee));
                if s.is_none() {
                    unused_payees = unused_payees.saturating_add(1);
                }
                line(&mut t, if s.is_some() { "used" } else { "UNUSED" }, format!("payee  {token} -> {payee}  {}", seen(s)))?;
            }
        }
        let mut open_lists = 0usize;
        for (token, _, _, domain) in &terms.tokens {
            if terms.payees.iter().any(|(k, _)| k == token) {
                continue;
            }
            // without a list, and with no transfer of it and no x402 in it, a token is paid to nobody (#514)
            if domain.is_zero() && !terms.allow.iter().any(|(a, s)| a == token && crate::chain::TRANSFERS.contains(&s.0)) {
                line(&mut t, "none", format!("payees {token}: paid to nobody; a venue may charge it"))?;
                continue;
            }
            let paid = usage.recipients.get(token).map(|r| r.iter().map(|a| a.to_string()).collect::<Vec<_>>()).unwrap_or_default();
            open_lists = open_lists.saturating_add(1);
            line(
                &mut t,
                "OPEN",
                format!(
                    "payees {token}: anyone may be paid or approved; {}",
                    if paid.is_empty() { "it went to nobody".to_string() } else { format!("it went to {}", paid.join(", ")) }
                ),
            )?;
        }
        // an id without a list: paid to nobody, or open where its contract's transfer is allowed (#514)
        for (contract, of, ..) in &terms.ids {
            if terms.payees.iter().any(|p| p.0 == owner_core::kernel::id_asset(*contract, *of)) {
                continue;
            }
            if !terms.allow.iter().any(|(t, s)| t == contract && crate::chain::ID_TRANSFERS.contains(&s.0)) {
                line(&mut t, "none", format!("payees {contract} id {of}: paid to nobody"))?;
                continue;
            }
            let went = usage.id_recipients.get(&(*contract, *of)).map(|r| r.iter().map(|a| a.to_string()).collect::<Vec<_>>()).unwrap_or_default();
            open_lists = open_lists.saturating_add(1);
            line(
                &mut t,
                "OPEN",
                format!(
                    "payees {contract} id {of}: anyone may receive it or be approved; {}",
                    if went.is_empty() { "it went to nobody".to_string() } else { format!("it went to {}", went.join(", ")) }
                ),
            )?;
        }
        let mut unused_venues = 0usize;
        if let Some((_, venues)) = &terms.trading {
            for (decoder, ..) in venues {
                let s = usage.venues.get(decoder);
                if s.is_none() {
                    unused_venues = unused_venues.saturating_add(1);
                }
                line(&mut t, if s.is_some() { "used" } else { "UNUSED" }, format!("venue  {decoder}  {}", seen(s)))?;
            }
        }
        if !terms.ids.is_empty() {
            line(&mut t, "not read", format!("{} limit(s) per ERC-6909 token id: the review does not count them, and keeps them", terms.ids.len()))?;
        }
        writeln!(
            t,
            "native:         value sent, most {over}: {} wei (budget {} wei); the account's gas, most {over}: {} wei (the budget \
             counts each operation's most gas, so more than this)",
            Usage::most_in_a_window(&usage.native_window),
            terms.budget,
            Usage::most_in_a_window(&usage.gas_window),
            over = if period == 0 { "over the mandate's life" } else { "in one window" }
        )?;
        if let Some((face, _)) = terms.native_face {
            writeln!(t, "                {face} is the native token's face: what it is charged counts against the native budget too")?;
        }
        writeln!(t, "window:         {}", if period == 0 { "none: each budget is for the mandate's whole life".to_string() } else { format!("{period} s") })?;
        let now = self.chain_time().await?;
        let windows = windows_left(now, terms.valid_until, period).context("the windows left past 64 bits")?;
        let times = |budget: U256| budget.checked_mul(U256::from(windows)).context("a bound past 2^256");
        writeln!(t, "bound:          {}", bound_line(windows, terms.valid_until, period))?;
        // each budget's bound is the smaller of it and what its total over the mandate's life has left (#470)
        let id32 = B256::right_padding_from(id.as_slice());
        let tokens: Vec<Address> = terms.tokens.iter().map(|t| t.0).collect();
        let ids: Vec<(Address, U256)> = terms.ids.iter().map(|i| (i.0, i.1)).collect();
        let totals = self.chain_totals(installed.policy, id32, &tokens, &ids).await?;
        let native = times(terms.budget)?;
        match totals.native {
            Some((total, spent)) if total.saturating_sub(spent) < native => writeln!(
                t,
                "                native up to {} wei from now: what its total of {total} wei has left, {spent} wei spent",
                total.saturating_sub(spent)
            )?,
            Some((total, spent)) => writeln!(
                t,
                "                native up to {native} wei from now (less what this window spent: `permission spent`); its total of {total} wei has {} wei left",
                total.saturating_sub(spent)
            )?,
            None => writeln!(t, "                native up to {native} wei from now (less what this window spent: `permission spent`)")?,
        }
        for (token, _, budget, _) in &terms.tokens {
            writeln!(t, "                token {token} up to {}", bound(times(*budget)?, totals.tokens.get(token)))?;
        }
        // a limit per id is not read here; its total, where it has one, is
        for (token, of, _, budget) in &terms.ids {
            if let Some(total) = totals.ids.get(&(*token, *of)) {
                writeln!(t, "                token {token} id {of} up to {}", bound(times(*budget)?, Some(total)))?;
            }
        }
        let not_read: Vec<B256> = usage.unread.iter().chain(&usage.unread_inner).copied().collect();
        if !not_read.is_empty() {
            writeln!(
                t,
                "not read:       {} operation(s) not read from a call of the EntryPoint (`handleOps`, `handleAggregatedOps`) or whose \
                 calldata is not an `execute` the review reads, {} with a Safe transaction or batch no pinned judge read: entries they \
                 used may show as UNUSED, and what they moved is not in the amounts above. Their transaction(s): {}",
                usage.unread.len(),
                usage.unread_inner.len(),
                transactions(&not_read)
            )?;
        }
        let span_secs = match (usage.first, usage.last) {
            (Some(f), Some(l)) => l.saturating_sub(f),
            _ => 0,
        };
        if span_secs < SHORT_SPAN_SECS {
            writeln!(
                t,
                "caution:        the operations read span {} day(s): an action the agent takes now and then (a monthly payment) may not be \
                 among them. Read over a span its whole cycle fits in before narrowing",
                span_secs.checked_div(86_400).unwrap_or(0)
            )?;
        }

        let Some(path) = out else {
            writeln!(
                t,
                "proposal:       unused: {unused_entries} allow entries, {unused_payees} payees, {unused_venues} venues{}; \
                 `--out <file>` writes the config without them",
                if open_lists > 0 {
                    format!(
                        "; {open_lists} open payee list(s), which no new install or rotation takes (#514) and `--close-payees` closes \
                         to who was paid, or to \"none\" where nobody was"
                    )
                } else {
                    String::new()
                }
            )?;
            return Ok(t);
        };
        // a proposal with an open list could not be rotated to (#514)
        if let Some(open) = self.cfg.policy.tokens.iter().find(|t| matches!(t.payees, None | Some(Payees::Word(PayeeWord::Anyone)))) {
            if !close_payees {
                bail!(
                    "the payees of {} are open in the config (\"anyone\", or not stated), and a config with an open list is installed \
                     and rotated to no more (#514): add `--close-payees`, which closes it to the addresses the agent paid",
                    open.token
                );
            }
        }
        // and an id's (#605): `permission rotate` refuses it as it refuses a token's
        if let Some(open) = self.cfg.policy.token_ids.iter().find(|t| matches!(t.payees, None | Some(Payees::Word(PayeeWord::Anyone)))) {
            if !close_payees {
                bail!(
                    "the payees of {} id {} are open in the config (\"anyone\", or not stated), and a config with an open list is \
                     installed and rotated to no more (#514): add `--close-payees`, which closes it to the addresses the id went to, \
                     or to \"none\" where no transfer of its contract stays on the allow-list",
                    open.token,
                    open.id
                );
            }
        }
        if !not_read.is_empty() {
            bail!(
                "{} operation(s), or a Safe transaction or batch in them, were not read (transaction(s) {}): what they used would \
                 show as UNUSED and be taken out, so no proposal is written",
                not_read.len(),
                transactions(&not_read)
            );
        }
        if usage.entries.is_empty() {
            bail!("the agent used nothing under the permission {id} in the blocks read: revoke it (`permission revoke`) rather than narrow it");
        }
        let text = std::fs::read_to_string(config).with_context(|| format!("reading {}", config.display()))?;
        let mut v: serde_json::Value = serde_json::from_str(&text).with_context(|| format!("parsing {}", config.display()))?;
        let changes = narrow(&mut v, &usage, terms, close_payees)?;
        let body = serde_json::to_string_pretty(&v)?;
        crate::agent::write_private(path, body.as_bytes())?;
        writeln!(t, "proposal:       written to {}: {changes}; caps, budgets, totals and the window as they are", path.display())?;
        if usage.orders {
            writeln!(t, "kept:           every token: the agent registered orders, and the token an order is charged to is not read")?;
        }
        writeln!(
            t,
            "apply:          agent-signer permission rotate --agent {} --old-id {id} (in place: the permission keeps its id and what it spent)",
            path.display()
        )?;
        Ok(t)
    }

    /// `permission spent`: how much of each budget the current window has
    /// used, and the largest share as a whole percentage.
    ///
    /// Every count is the policy's own. The native count carries the window
    /// it is of, and the totals have none. A token's count does not say its
    /// window: under a period it is taken as this window's when an operation
    /// read in this window charged the token, and as an earlier window's,
    /// so nothing spent in this one, when every operation of this window
    /// was read and none did, unless the installation of now began in this
    /// window: then the count is the one it started from, and the ended
    /// installation it continues says which window that count is of
    /// ([`Carried`], #497). Where an operation of this window holds a
    /// Safe transaction or an order, what it charged a token is not read,
    /// and each token's count is given as the policy's. Where one was not
    /// read at all, what it charged is not known either: the count of a
    /// token no read operation charged is then the policy's, written "up
    /// to", which is this window's or an earlier one's, so never less than
    /// what this window spent, and the operations not read are named
    /// (#492). The share `--alert-at` goes by is therefore never too low
    /// for an operation that was not read.
    pub async fn spent_text(&self) -> Result<(String, U256)> {
        let id = self.cfg.permission_id()?;
        let id32 = B256::right_padding_from(id.as_slice());
        let policy = self.policy_of(id).await?;
        let config = IAgentPolicyCarry::new(policy, self.provider.clone()).configs(self.account, id32).call().await?;
        let (period, seen) = answer(IAgentPolicyTrading::new(policy, self.provider.clone()).period(self.account, id32).call().await)?
            .map(|p| Ok::<_, anyhow::Error>((u64::from(p.seconds_), u64::try_from(p.seen).context("a window marker past 64 bits")?)))
            .transpose()?
            .unwrap_or((0, 0));
        let now = self.chain_time().await?;
        let mut t = String::new();
        let index = window(now, period);
        // under a period, the native count is this window's only when an operation was seen in it
        let current = period == 0 || index.checked_add(1) == Some(seen);
        let start = index.checked_mul(period).context("the window starts past any timestamp")?;
        if period == 0 {
            writeln!(t, "window:         none: each budget is for the mandate's whole life")?;
        } else {
            writeln!(t, "window:         {period} s; the current one from {} (the latest block's time)", utc(start))?;
        }
        let native = if current { U256::from(config.spent) } else { U256::ZERO };
        let valid_until = u64::try_from(config.validUntil).context("a validUntil past 64 bits")?;
        let windows = windows_left(now, valid_until, period).context("the windows left past 64 bits")?;
        writeln!(t, "bound:          {}", bound_line(windows, valid_until, period))?;
        // the totals over the mandate's life (#470): what each has left bounds its budget too
        let tokens: Vec<Address> = self.cfg.policy.tokens.iter().map(|t| t.token).collect();
        let ids: Vec<(Address, U256)> = self.cfg.token_ids()?.into_iter().map(|i| (i.0, i.1)).collect();
        let totals = self.chain_totals(policy, id32, &tokens, &ids).await?;
        let mut most = U256::ZERO;
        // a budget's line, where it has one, then its total's. `up_to`: `spent` is the most this
        // window can have spent, a count that may be an earlier window's
        let mut share = |t: &mut String, what: String, spent: U256, up_to: bool, budget: Option<U256>, total: Option<&(U256, U256)>| -> Result<()> {
            if let Some(budget) = budget {
                let (p, shown) = share_text(spent, budget);
                most = most.max(p);
                // what is spent can be no more than the bound: the clamped value is the answer. A
                // count that may be an earlier window's takes nothing from what is left
                let counted = if up_to { U256::ZERO } else { spent };
                let mut left = budget.checked_mul(U256::from(windows)).context("a bound past 2^256")?.saturating_sub(counted);
                if let Some((total, total_spent)) = total {
                    left = left.min(total.saturating_sub(*total_spent));
                }
                writeln!(t, "  {what}: spent {}{spent} of {budget}{shown}; at most {left} more", if up_to { "up to " } else { "" })?;
            }
            if let Some((total, total_spent)) = total {
                let (p, shown) = share_text(*total_spent, *total);
                most = most.max(p);
                writeln!(t, "  {what} total: spent {total_spent} of {total}{shown} over the mandate's life")?;
            }
            Ok(())
        };
        share(&mut t, "native".to_string(), native, false, Some(U256::from(config.budget)), totals.native.as_ref())?;

        // A token's count moves to a new window only when the token is next charged, and the
        // policy shows no marker of which window it counts: under a period it is taken as this
        // window's only if an operation read in this window charged the token. The tokens such
        // operations charged, whether one of them holds a Safe transaction or an order, and the
        // transactions of this window's operations that were not read.
        // the window's first block and the latest, once found
        let mut blocks: Option<(u64, u64)> = None;
        let charged: Option<(BTreeSet<Address>, bool, Vec<B256>)> = if period == 0 || !current {
            None
        } else {
            let latest = self.provider.get_block_number().await?;
            let from = self.first_block_at(start, latest).await?;
            blocks = Some((from, latest));
            let ops = self.agent_operations(id, from, latest, &HashMap::new()).await?;
            let mut usage = Usage::default();
            let set: BTreeSet<Address> = tokens.iter().copied().collect();
            for op in ops.iter().filter(|op| op.time >= start) {
                usage.tally(op, &set, &BTreeSet::new(), policy, period)?;
            }
            Some((usage.token_window.keys().map(|(k, _)| *k).collect(), usage.opaque, usage.unread))
        };
        let view = IAgentPolicyView::new(policy, self.provider.clone());
        let mut limits = Vec::new();
        for token in tokens {
            let l = view.tokenLimit(self.account, id32, token).call().await?;
            if l.set {
                limits.push((token, l));
            }
        }
        // What the window's operations settle of a token's count, as `(spent, up to)`. `None`
        // where they do not: no operation of this window charged the token and all were read (or
        // there was none), so its count is an earlier window's, unless the installation of now
        // began in this window and started from it (#497)
        let settled = |token: &Address, count: u128| match &charged {
            _ if period == 0 => Some((U256::from(count), false)),
            Some((set, ..)) if set.contains(token) => Some((U256::from(count), false)),
            // An operation of this window that was not read may have charged the token: never
            // taken for no charge (#492). The policy's count is this window's or an earlier one's
            Some((_, _, unread)) if !unread.is_empty() => Some((U256::from(count), true)),
            Some((_, opaque, _)) if *opaque => Some((U256::from(count), false)),
            // a count of 0 is nothing spent, whichever window it is of
            _ if count == 0 => Some((U256::ZERO, false)),
            _ => None,
        };
        // asked once, and only where a count depends on it
        let carried = if limits.iter().any(|(token, l)| settled(token, l.spent).is_none()) {
            let (from, latest) = match blocks {
                Some(found) => found,
                None => {
                    let latest = self.provider.get_block_number().await?;
                    (self.first_block_at(start, latest).await?, latest)
                }
            };
            self.carried_into(policy, id32, config.epoch, from, latest).await?
        } else {
            Carried::Earlier
        };
        // why a count the installation started from is written "up to"
        let mut not_told: Option<String> = None;
        for (token, l) in limits {
            let (spent, up_to) = match (settled(&token, l.spent), &carried) {
                (Some(known), _) => known,
                (None, Carried::Earlier) => (U256::ZERO, false),
                (None, Carried::Nothing) => (U256::from(l.spent), false),
                (None, Carried::From(before)) => {
                    let then = IAgentPolicyCarry::new(before.policy, self.provider.clone());
                    // the window the count it started from is of, plus one
                    match answer(then.tokenSpentBefore(self.account, before.id, before.epoch, token).call().await)? {
                        Some(was) if u64::try_from(was.seen).ok() == index.checked_add(1) => (U256::from(l.spent), false),
                        Some(_) => (U256::ZERO, false),
                        None => {
                            not_told = Some(format!(
                                "the permission began in this window from the counts of an installation on the policy {}, which does \
                                 not say which window they are of",
                                before.policy
                            ));
                            (U256::from(l.spent), true)
                        }
                    }
                }
                (None, Carried::Unknown(why)) => {
                    not_told = Some(why.clone());
                    (U256::from(l.spent), true)
                }
            };
            share(&mut t, format!("token {token}"), spent, up_to, Some(U256::from(l.budget)), totals.tokens.get(&token))?;
        }
        // a limit per id is not counted here (`permission review` says so); its total, where it has one, is
        for (token, id) in ids {
            if let Some(total) = totals.ids.get(&(token, id)) {
                share(&mut t, format!("token {token} id {id}"), U256::ZERO, false, None, Some(total))?;
            }
        }
        if let Some((_, opaque, unread)) = &charged {
            if *opaque {
                writeln!(
                    t,
                    "                (a Safe transaction or an order in this window: each token's count is taken as the policy's, which may \
                     include an earlier window's)"
                )?;
            }
            if !unread.is_empty() {
                writeln!(
                    t,
                    "not read:       {} operation(s) of this window, in the transaction(s) {}: not read from a call of the EntryPoint \
                     (`handleOps`, `handleAggregatedOps`), or their calldata is not an `execute` this reads. What they charged a token \
                     is not known, so a count written \"up to\" is the policy's own, which may be an earlier window's: never less than \
                     what this window spent. The native count and the totals are the policy's own",
                    unread.len(),
                    transactions(unread)
                )?;
            }
        }
        if let Some(why) = not_told {
            writeln!(
                t,
                "carried:        {why}. A count written \"up to\" is the policy's own, the one the permission started from: this \
                 window's or an earlier one's, never less than what this window spent"
            )?;
        }
        Ok((t, most))
    }

    /// The first block at or after `time`, by a binary search on the
    /// blocks' times. A node that does not serve its old blocks is asked for
    /// some of them on the way: it answers with no block, with error 4444
    /// (EIP-4444, "pruned history unavailable"), or with words of its own
    /// ("Archive requests require a personal token"). Whatever the words, a
    /// block the node refuses counts as before `time`; a rate limit or a lost
    /// connection says nothing of the block and ends the search. Where the
    /// search then ends at the first block the node serves and that block is
    /// after `time`, the node does not reach back to `time`: that is refused
    /// with the reason and the node's words, since what happened before that
    /// block cannot be read from it.
    async fn first_block_at(&self, time: u64, latest: u64) -> Result<u64> {
        // the inner error: the node answered, and does not serve the block
        let at = |n: u64| async move {
            let block = self.provider.get_block_by_number(n.into()).await;
            let refusal = block.as_ref().is_err_and(|e| e.is_error_resp());
            match block.with_context(|| format!("the RPC does not serve block {n}")) {
                Ok(Some(b)) => Ok(Ok(b.header.timestamp)),
                Ok(None) => Ok(Err(anyhow::anyhow!("the RPC does not serve block {n}"))),
                Err(e) if refusal && !crate::x402::rate_limited(&e) => Ok(Err(e)),
                Err(e) => Err(e),
            }
        };
        if at(latest).await?? < time {
            return Ok(latest);
        }
        let (mut lo, mut hi) = (0u64, latest);
        // the highest block the node refused, and its words
        let mut dropped: Option<(u64, anyhow::Error)> = None;
        while lo < hi {
            let mid = lo.midpoint(hi);
            let before = match at(mid).await? {
                Ok(t) => t < time,
                // `lo` moves past it, so a later one is higher
                Err(e) => {
                    dropped = Some((mid, e));
                    true
                }
            };
            if before {
                lo = mid.checked_add(1).context("the block number is at its largest")?;
            } else {
                hi = mid;
            }
        }
        // the block before the answer was refused, not read: the answer is only the first block the node serves
        match dropped {
            Some((n, e)) if n.checked_add(1) == Some(lo) => {
                let first = at(lo).await??;
                if first > time {
                    return Err(e.context(format!(
                        "this node keeps its blocks from {lo} on ({} UTC), and the budget's window began at {} UTC: what the agent did \
                         between the two cannot be read from it. Ask a node that keeps its history",
                        utc(first),
                        utc(time)
                    )));
                }
                Ok(lo)
            }
            _ => Ok(lo),
        }
    }
}

/// The config `v` without what the review saw unused: allow entries, payees
/// and venues, and tokens the agent never touched (never the native token's
/// face, which the mandate needs, and none at all once the agent registered
/// an order, whose token is not read). A payee list is never emptied, which
/// would open it; with `close_payees` an open one is closed to the addresses
/// the token went to, or to `"none"` where it went to nobody, and an id's
/// open list likewise where that can be said (#605). Says what it took out.
fn narrow(v: &mut serde_json::Value, usage: &Usage, terms: &owner_core::review::MandateTerms, close_payees: bool) -> Result<String> {
    let policy = v.get_mut("policy").context("the config has no `policy`")?;
    let parse_address = |x: &serde_json::Value| x.as_str().and_then(|s| s.parse::<Address>().ok());
    let mut taken = (0usize, 0usize, 0usize, 0usize, 0usize);

    if let Some(allow) = policy.get_mut("allow").and_then(|a| a.as_array_mut()) {
        let before = allow.len();
        allow.retain(|e| {
            let target = e.get("target").and_then(parse_address);
            let selector = e.get("selector").and_then(|s| s.as_str()).and_then(|s| s.parse::<Selector>().ok());
            match (target, selector) {
                (Some(t), Some(s)) => usage.entries.contains_key(&(t, s)),
                _ => true,
            }
        });
        taken.0 = before.saturating_sub(allow.len());
    }
    let face = terms.native_face.map(|(f, _)| f);
    if let Some(tokens) = policy.get_mut("tokens").and_then(|a| a.as_array_mut()) {
        let before = tokens.len();
        tokens.retain(|e| {
            let Some(token) = e.get("token").and_then(parse_address) else { return true };
            // an order's token is not read: under orders every token stays
            usage.orders || Some(token) == face || usage.recipients.contains_key(&token) || usage.entries.keys().any(|(a, _)| *a == token)
        });
        taken.1 = before.saturating_sub(tokens.len());
        for e in tokens.iter_mut() {
            let Some(token) = e.get("token").and_then(parse_address) else { continue };
            match e.get_mut("payees") {
                Some(serde_json::Value::Array(list)) => {
                    let kept: Vec<serde_json::Value> = list
                        .iter()
                        .filter(|p| parse_address(p).is_none_or(|p| usage.payees.contains_key(&(token, p))))
                        .cloned()
                        .collect();
                    // an empty list would let the token go to anyone
                    if !kept.is_empty() {
                        taken.2 = taken.2.saturating_add(list.len().saturating_sub(kept.len()));
                        *list = kept;
                    }
                }
                // open: "anyone", or no field, which was open before #514
                None if close_payees => close(e, usage, token, &mut taken.4),
                Some(serde_json::Value::String(s)) if s == "anyone" && close_payees => close(e, usage, token, &mut taken.4),
                _ => {}
            }
        }
    }
    // An id's open list (#605). On chain an id without a list is paid to nobody unless a
    // transfer of its contract is allowed, so: "none" where the allow-list as narrowed keeps
    // neither transfer of the contract; where one stays, the addresses the id went to. An id
    // that went to nobody beside a transfer that stays (another id's) has no list to take and
    // cannot say "none": it is left as it is and named, and `permission rotate` refuses it
    let mut left_open = Vec::new();
    if close_payees {
        let transfers_stay: Vec<Address> = policy
            .get("allow")
            .and_then(|a| a.as_array())
            .map(|allow| {
                let named = |e: &serde_json::Value| {
                    let selector = e.get("selector").and_then(|s| s.as_str()).and_then(|s| s.parse::<Selector>().ok())?;
                    crate::chain::ID_TRANSFERS.contains(&selector.0).then(|| e.get("target").and_then(parse_address)).flatten()
                };
                allow.iter().filter_map(named).collect()
            })
            .unwrap_or_default();
        for e in policy.get_mut("tokenIds").and_then(|a| a.as_array_mut()).into_iter().flatten() {
            let open = match e.get("payees") {
                None => true,
                Some(serde_json::Value::String(s)) => s == "anyone",
                _ => false,
            };
            let contract = e.get("token").and_then(parse_address);
            let of = e.get("id").and_then(|i| i.as_str()).and_then(|i| i.parse::<U256>().ok());
            let (true, Some(contract), Some(of)) = (open, contract, of) else { continue };
            let went = usage.id_recipients.get(&(contract, of));
            if !transfers_stay.contains(&contract) {
                e["payees"] = serde_json::Value::String("none".into());
            } else if let Some(went) = went {
                e["payees"] = serde_json::Value::Array(went.iter().map(|a| serde_json::Value::String(a.to_string())).collect());
            } else {
                left_open.push(format!("{contract} id {of}"));
                continue;
            }
            taken.4 = taken.4.saturating_add(1);
        }
    }
    if let Some(venues) = policy.get_mut("venues").and_then(|a| a.as_array_mut()) {
        let before = venues.len();
        venues.retain(|e| e.get("decoder").and_then(parse_address).is_none_or(|d| usage.venues.contains_key(&d)));
        taken.3 = before.saturating_sub(venues.len());
    }
    Ok(format!(
        "taken out: {} allow entries, {} tokens, {} payees, {} venues; open payee lists closed: {}{}",
        taken.0,
        taken.1,
        taken.2,
        taken.3,
        taken.4,
        if left_open.is_empty() {
            String::new()
        } else {
            format!(
                "; LEFT OPEN: the payees of {}, which went to nobody while a transfer of its contract stays on the allow-list: \
                 state its `payees` in the proposal before rotating to it, as `permission rotate` refuses it open",
                left_open.join(", ")
            )
        }
    ))
}

/// A token's open payee list closed (#514): where the agent paid it to a
/// recipient it named (a transfer, an x402 payment), to everyone it went to,
/// the spenders it approved among them, whom a list must name too; where it
/// paid nobody so, to `"none"`, beside which an approval may stay and x402
/// may not, as none was paid.
fn close(e: &mut serde_json::Value, usage: &Usage, token: Address, closed: &mut usize) {
    match usage.recipients.get(&token).filter(|_| usage.transferred.contains(&token)) {
        Some(paid) => e["payees"] = serde_json::Value::Array(paid.iter().map(|a| serde_json::Value::String(a.to_string())).collect()),
        None => {
            e["payees"] = serde_json::Value::String("none".into());
            if let Some(entry) = e.as_object_mut() {
                entry.remove("x402");
            }
        }
    }
    *closed = closed.saturating_add(1);
}
