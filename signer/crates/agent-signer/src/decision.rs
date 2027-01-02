//! One block behind a decision (#834).
//!
//! What the tool decides (an operation to sign, a message to hand over, the
//! verdict of a report) rests on facts it reads from the chain. A node asked
//! for "the latest" state answers each request for itself: two answers can be
//! of two blocks, and through an address that stands for several machines, of
//! two forks. So every read of state behind one decision is of one block,
//! named by its hash with `requireCanonical` (EIP-1898), and the decision is
//! taken only if that block is still part of the chain after the last read.
//!
//! The rule lives in one place, the node's client: [`OneBlock`] is a layer of
//! the provider every session and every reader is built with. A read that
//! names no block, or the latest, is sent for the decision's block; so is the
//! chain's head and its clock. A read added later goes through the same
//! layer and cannot forget the block. What names a block of its own stays as
//! it is: a number (the walks of the history, a read at the block of an
//! inclusion), and `pending` (the gas wallet's next nonce). A wait for the
//! chain to move asks the node under the layer ([`Decision::live`]).
//!
//! The block is held against the chain before a signature is asked for and
//! before what was signed is handed over, before a report prints, and at the
//! end of every run. A run that decided nothing ends [`Indeterminate`], with
//! an exit code of its own ([`EXIT`]); while nothing was signed or sent, the
//! tool makes it once more by itself, from a fresh block.
//!
//! No block is read at from before one the process already knows of: the
//! block of an earlier decision, of an inclusion, or of a transaction the
//! account's records name. A process of this tool speaks to one chain's
//! node, so that block is one number for the process.
//!
//! What a command prints on its standard output before its last read or its
//! signature would be printed twice by a run made again: such a command
//! gathers its lines and prints them after [`all_stand`].

use std::future::Future;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use alloy::eips::{BlockId, BlockNumberOrTag, RpcBlockHash};
use alloy::network::Ethereum;
use alloy::primitives::{Address, BlockNumber, Bytes, StorageValue, B256, U256, U64};
use alloy::providers::{
    Caller, EthCall, EthCallManyParams, EthCallParams, EthGetBlock, Provider, ProviderCall, ProviderLayer, RootProvider, RpcWithBlock,
};
use alloy::rpc::client::NoParams;
use alloy::rpc::types::{Block, TransactionRequest};
use alloy::transports::{TransportError, TransportErrorKind, TransportResult};
use anyhow::Result;

/// The exit code of a run that decided nothing because the chain gave it no
/// one block to decide on: distinct from 0 (done, or a check that found
/// nothing), 1 (an error) and 2 (a check that found something).
pub const EXIT: i32 = 3;

/// The waits, in milliseconds, before a read that named the block by its
/// hash is asked again after the node's error, and after the last of them the
/// decision is given up. A machine behind the address may not have the block
/// yet: the waits add up to more than a block's time on the slowest chain the
/// deployments name (twelve seconds).
const READ_WAITS: [u64; 5] = [500, 1_000, 2_000, 4_000, 8_000];

/// How often, and how far apart, the node is asked for its latest block
/// again while it answers from before a block this run has already seen.
const BEHIND_AGAIN: u32 = 15;
const BEHIND_EVERY: Duration = Duration::from_secs(1);

/// Nothing was decided: the node gave no one block's answer to decide on.
/// The facts were read at a block that did not stay part of the chain, or the
/// node refused a read of that block.
#[derive(Debug, Clone)]
pub struct Indeterminate {
    pub why: String,
    /// Found at the end of a run, after its output: the run is not made again
    /// by the tool, since its output would be printed twice.
    pub after_output: bool,
}

impl std::fmt::Display for Indeterminate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "indeterminate: {}", self.why)
    }
}

impl std::error::Error for Indeterminate {}

/// The block a decision reads at.
#[derive(Clone, Copy, Debug)]
struct Held {
    number: u64,
    hash: B256,
    /// When it was taken: a node keeps the state of a block for a time of its own.
    taken: std::time::Instant,
}

#[derive(Default)]
struct State {
    held: Option<Held>,
    /// A read of the held block that the node refused, in its words. The
    /// caller may have taken the refusal for "no answer" and gone on: the
    /// decision does not stand whatever it made of it.
    spoiled: Option<String>,
    /// A read by the held block's hash was answered: the node takes a hash.
    answered: bool,
}

/// The layer: the provider it is put on reads state at one block a decision.
#[derive(Clone, Default)]
pub struct OneBlock(Arc<Mutex<State>>);

impl OneBlock {
    /// The decision of the provider built with this layer, for the checks
    /// before a signature and before a send. It is one of the run's: the end
    /// of the run holds every one of them against the chain ([`close`]).
    pub fn over(&self, provider: &impl Provider<Ethereum>) -> Decision {
        let decision = Decision { root: provider.root().clone(), state: self.0.clone() };
        all().push(decision.clone());
        decision
    }
}

impl<P: Provider<Ethereum>> ProviderLayer<P, Ethereum> for OneBlock {
    type Provider = Reads<P>;

    fn layer(&self, inner: P) -> Reads<P> {
        let at = Decision { root: inner.root().clone(), state: self.0.clone() };
        Reads { inner, at }
    }
}

/// One provider's decision: the block its reads are of, and the node under
/// the layer, which is asked for that block and held to it.
#[derive(Clone)]
pub struct Decision {
    root: RootProvider<Ethereum>,
    state: Arc<Mutex<State>>,
}

/// Whether anything was signed or sent in this run: then a run that ends
/// indeterminate is not made again by the tool.
static ACTED: AtomicBool = AtomicBool::new(false);

/// No block from before this one is read at, in this process: the last block
/// a decision read at, the block an operation of this run was included in, or
/// one this run knows a transaction of the account's in. The chain does not
/// go back, so a node whose latest block is before it is behind. It outlives
/// a run that is made again: the second run reads at or after it.
static FLOOR: AtomicU64 = AtomicU64::new(0);

/// The decisions of this run.
static ALL: Mutex<Vec<Decision>> = Mutex::new(Vec::new());

fn all() -> MutexGuard<'static, Vec<Decision>> {
    ALL.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Whether a failed read is the contract's own word (it reverted) and not the
/// node's about the block or the request.
pub(crate) fn contract_said(code: i64, message: &str) -> bool {
    code == 3 || message.contains("revert")
}

impl Decision {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The node under the layer: the chain as it moves. For a wait (the
    /// chain's clock at a period's edge, the gas wallet's counts, a payment's
    /// settlement) and for nothing a decision rests on.
    pub fn live(&self) -> &RootProvider<Ethereum> {
        &self.root
    }

    /// The decision is given up, with the reason kept for the checks.
    fn spoil(&self, why: String) -> TransportError {
        let mut state = self.state();
        let why = state.spoiled.get_or_insert(why).clone();
        TransportErrorKind::custom(Indeterminate { why, after_output: false })
    }

    /// The block this decision reads at: the node's latest at the first read.
    async fn held(&self) -> TransportResult<Held> {
        if let Some(held) = self.state().held {
            return Ok(held);
        }
        let floor = FLOOR.load(Ordering::SeqCst);
        let mut behind: u32 = 0;
        loop {
            let latest = self.root.get_block_by_number(BlockNumberOrTag::Latest).await?;
            let header = latest.ok_or_else(|| TransportErrorKind::custom_str("the node has no latest block"))?.header;
            if header.number >= floor {
                let taken = Held { number: header.number, hash: header.hash, taken: std::time::Instant::now() };
                // one block, whichever of two first reads of a decision got its answer first
                let held = *self.state().held.get_or_insert(taken);
                FLOOR.fetch_max(held.number, Ordering::SeqCst);
                return Ok(held);
            }
            if behind >= BEHIND_AGAIN {
                return Err(self.spoil(format!(
                    "the node's latest block is {}, before block {floor}, which this run already knows of (it read at it, an \
                     operation of its own is in it, or a transaction the account's records name is): the node is behind, and \
                     what it says now is of before that block",
                    header.number
                )));
            }
            behind = behind.saturating_add(1);
            tokio::time::sleep(BEHIND_EVERY).await;
        }
    }

    /// One read of state. `asked` is the block the caller named: the latest,
    /// or none, is this decision's block, by its hash; any other is the
    /// caller's own and goes as it is.
    async fn read<T, F, Fut>(&self, asked: BlockId, ask: F) -> TransportResult<T>
    where
        F: Fn(BlockId) -> Fut,
        Fut: Future<Output = TransportResult<T>>,
    {
        if asked != BlockId::Number(BlockNumberOrTag::Latest) {
            return ask(asked).await;
        }
        let held = self.held().await?;
        let at = BlockId::Hash(RpcBlockHash::from_hash(held.hash, Some(true)));
        let mut waits = READ_WAITS.iter();
        loop {
            let answer = ask(at).await;
            // The node's own error, whatever its text: nodes word an unknown block each in their
            // way. The contract's revert is an answer, of that block
            let refused = match &answer {
                Err(e) => e.as_error_resp().filter(|refusal| !contract_said(refusal.code, &refusal.message)).map(|refusal| refusal.message.to_string()),
                Ok(_) => None,
            };
            let Some(refusal) = refused else {
                if answer.as_ref().map_or_else(|e| e.as_error_resp().is_some(), |_| true) {
                    self.state().answered = true;
                }
                return answer;
            };
            // once a read of this decision was given up, no later one is waited for: the decision is not taken
            let given_up = self.state().spoiled.is_some();
            let Some(wait) = waits.next().filter(|_| !given_up) else {
                // two nodes that cannot serve the rule, each told by what it did before
                let cannot = if self.state().answered {
                    " It answered for this block before: a node that keeps the state of few blocks refuses a command that reads for \
                     longer than it keeps them, and one that keeps state longer (RPC_URL) serves it"
                } else {
                    " It answered no read that named a block by its hash: a node that takes no hash where a block is named \
                     (EIP-1898) cannot be used"
                };
                return Err(self.spoil(format!(
                    "the node did not answer for block {} ({}), the one block everything behind this is read at, {} s after that \
                     block was taken. It said: {}.{cannot}",
                    held.number,
                    held.hash,
                    held.taken.elapsed().as_secs(),
                    refusal.trim_end_matches('.')
                )));
            };
            tokio::time::sleep(Duration::from_millis(*wait)).await;
        }
    }

    /// The block everything was read at is still the chain's block of that
    /// number, and no read of it was refused: what was read can be decided on.
    pub async fn stands(&self) -> Result<()> {
        let (held, spoiled) = {
            let state = self.state();
            (state.held, state.spoiled.clone())
        };
        if let Some(why) = spoiled {
            return Err(Indeterminate { why, after_output: false }.into());
        }
        let Some(held) = held else { return Ok(()) };
        let mut waits = READ_WAITS.iter();
        loop {
            match self.root.get_block_by_number(held.number.into()).await? {
                Some(now) if now.header.hash == held.hash => return Ok(()),
                Some(now) => {
                    let why = format!(
                        "block {} was {} when the chain was read and is {} now: the chain reorganised in between, and what was read \
                         is of a block that is not part of it",
                        held.number, held.hash, now.header.hash
                    );
                    return Err(Indeterminate { why, after_output: false }.into());
                }
                // a machine behind the address that has not seen the block yet
                None => match waits.next() {
                    Some(wait) => tokio::time::sleep(Duration::from_millis(*wait)).await,
                    None => {
                        let why = format!(
                            "the node has no block {} now, which was {} when the chain was read: what was read cannot be held against the chain",
                            held.number, held.hash
                        );
                        return Err(Indeterminate { why, after_output: false }.into());
                    }
                },
            }
        }
    }

    /// Before a signature is asked for: what was read stands, or nothing is
    /// signed.
    pub async fn before_signature(&self) -> Result<()> {
        self.stands().await.map_err(|e| e.context("nothing was signed"))?;
        ACTED.store(true, Ordering::SeqCst);
        Ok(())
    }

    /// Before what was signed is handed over (an operation to a bundler or
    /// to the EntryPoint, a transaction to the node, a signed message to its
    /// receiver): the block it was prepared on is held against the chain once
    /// more. A block that is no longer the chain's is one whose state never
    /// was, and the operation rests on it.
    pub async fn before_send(&self) -> Result<()> {
        self.stands().await.map_err(|e| e.context("the chain changed since this was prepared. Nothing was sent: prepare it again"))?;
        ACTED.store(true, Ordering::SeqCst);
        Ok(())
    }

    /// Before a signed message is handed to its receiver (an x402 payment or
    /// a voucher to a server, a transfer to Circle): as before a send. What
    /// the receiver makes of it is in blocks to come, so what is read after
    /// the hand-over is of a block taken anew.
    pub async fn before_handover(&self) -> Result<()> {
        self.before_send().await?;
        self.state().held = None;
        Ok(())
    }

    /// An operation or a transaction of this run is in `block`: what is read
    /// from here on is of a block at or after it, taken anew at the next read.
    pub fn included(&self, block: u64) {
        self.state().held = None;
        FLOOR.fetch_max(block, Ordering::SeqCst);
    }

    /// The block this decision reads at is before one this run knows of: a
    /// transaction the account's own records name is in `known`, and the node
    /// answered from before it. What was read is of before that block and is
    /// decided on by nobody; the next block read at is at or after it.
    pub fn behind(&self, known: u64, why: String) -> anyhow::Error {
        FLOOR.fetch_max(known, Ordering::SeqCst);
        let mut state = self.state();
        let why = state.spoiled.get_or_insert(why).clone();
        Indeterminate { why, after_output: false }.into()
    }

    /// The chain, asked at the send, refuses what the block this decision
    /// read at allowed (`refusal`): a block after that one holds what the
    /// decision did not see. Nothing is sent, and the next block read at is
    /// after it.
    pub fn overtaken(&self, refusal: &str) -> anyhow::Error {
        let mut state = self.state();
        let at = match state.held {
            Some(held) => {
                FLOOR.fetch_max(held.number.saturating_add(1), Ordering::SeqCst);
                format!("block {}", held.number)
            }
            None => "the block this was prepared at".into(),
        };
        let why = format!(
            "the chain refuses at the send what it allowed at {at} ({refusal}): it has moved since this was prepared, or the node answered \
             from before it. Nothing was sent: run it again"
        );
        let why = state.spoiled.get_or_insert(why).clone();
        Indeterminate { why, after_output: false }.into()
    }
}

/// A provider whose reads of state are of its decision's block.
#[derive(Clone)]
pub struct Reads<P> {
    inner: P,
    at: Decision,
}

/// `eth_call` at the decision's block.
struct Calls(Decision);

impl Caller<Ethereum, Bytes> for Calls {
    fn call(&self, params: EthCallParams<Ethereum>) -> TransportResult<ProviderCall<EthCallParams<Ethereum>, Bytes>> {
        let at = self.0.clone();
        Ok(ProviderCall::BoxedFuture(Box::pin(async move {
            // alloy's own default for a call that names no block is `pending`: here it is the decision's
            let asked = params.block().unwrap_or_default();
            at.read(asked, |block| {
                let (root, params) = (at.root.clone(), params.clone().with_block(block));
                async move { root.client().request("eth_call", params).await }
            })
            .await
        })))
    }

    fn estimate_gas(&self, params: EthCallParams<Ethereum>) -> TransportResult<ProviderCall<EthCallParams<Ethereum>, Bytes>> {
        Caller::<Ethereum, Bytes>::estimate_gas(&self.0.root.weak_client(), params)
    }

    fn call_many(&self, params: EthCallManyParams<'_>) -> TransportResult<ProviderCall<EthCallManyParams<'static>, Bytes>> {
        Caller::<Ethereum, Bytes>::call_many(&self.0.root.weak_client(), params)
    }
}

/// A read with a block parameter, at the decision's block unless the caller names another.
macro_rules! held {
    ($self:ident, |$root:ident, $block:ident| $ask:expr) => {{
        let at = $self.at.clone();
        RpcWithBlock::new_provider(move |asked| {
            let at = at.clone();
            ProviderCall::BoxedFuture(Box::pin(async move {
                at.read(asked, |$block| {
                    let $root = at.root.clone();
                    async move { $ask.await }
                })
                .await
            }))
        })
    }};
}

impl<P: Provider<Ethereum>> Provider<Ethereum> for Reads<P> {
    fn root(&self) -> &RootProvider<Ethereum> {
        self.inner.root()
    }

    fn call(&self, tx: TransactionRequest) -> EthCall<Ethereum, Bytes> {
        EthCall::call(Calls(self.at.clone()), tx)
    }

    fn get_balance(&self, address: Address) -> RpcWithBlock<Address, U256, U256> {
        held!(self, |root, block| root.get_balance(address).block_id(block))
    }

    fn get_code_at(&self, address: Address) -> RpcWithBlock<Address, Bytes> {
        held!(self, |root, block| root.get_code_at(address).block_id(block))
    }

    fn get_storage_at(&self, address: Address, key: U256) -> RpcWithBlock<(Address, U256), StorageValue> {
        held!(self, |root, block| root.get_storage_at(address, key).block_id(block))
    }

    fn get_transaction_count(&self, address: Address) -> RpcWithBlock<Address, U64, u64, fn(U64) -> u64> {
        held!(self, |root, block| root.get_transaction_count(address).block_id(block))
    }

    /// The chain's head, as this decision sees it: its block.
    fn get_block_number(&self) -> ProviderCall<NoParams, U64, BlockNumber> {
        let at = self.at.clone();
        ProviderCall::BoxedFuture(Box::pin(async move { Ok(at.held().await?.number) }))
    }

    /// The latest block is the decision's, and its timestamp the clock the
    /// facts are judged by. A block named by its number is the caller's own.
    fn get_block_by_number(&self, number: BlockNumberOrTag) -> EthGetBlock<Block> {
        if number != BlockNumberOrTag::Latest {
            return self.inner.get_block_by_number(number);
        }
        let at = self.at.clone();
        EthGetBlock::new_provider(
            BlockId::latest(),
            Box::new(move |kind| {
                let at = at.clone();
                ProviderCall::BoxedFuture(Box::pin(async move {
                    let held = at.held().await?;
                    let mut waits = READ_WAITS.iter();
                    loop {
                        if let Some(block) = at.root.get_block_by_hash(held.hash).kind(kind).await? {
                            return Ok(Some(block));
                        }
                        let Some(wait) = waits.next() else {
                            return Err(at.spoil(format!(
                                "the node has no block of the hash {}, which was its block {} when the chain was read",
                                held.hash, held.number
                            )));
                        };
                        tokio::time::sleep(Duration::from_millis(*wait)).await;
                    }
                }))
            }),
        )
    }
}

/// The `Indeterminate` an error is, if it is one: the decision's own refusal,
/// or a read's that came up through the provider's errors.
pub fn of(e: &anyhow::Error) -> Option<&Indeterminate> {
    e.downcast_ref::<Indeterminate>().or_else(|| e.chain().find_map(|cause| cause.downcast_ref::<Indeterminate>()))
}

/// The error's words, each said once. A refusal of a read comes up through
/// the provider's errors, and each of them carries its text.
pub fn words(e: &anyhow::Error) -> String {
    let mut said: Vec<String> = Vec::new();
    for cause in e.chain() {
        let text = cause.to_string();
        if !said.iter().any(|before| before.contains(&text)) {
            said.push(text);
        }
    }
    said.join(": ")
}

/// Every block this run read at is still the chain's: for a report, before
/// its verdict is printed.
pub async fn all_stand() -> Result<()> {
    let decisions = all().clone();
    for decision in decisions {
        decision.stands().await?;
    }
    Ok(())
}

/// The end of a run. What it read is held against the chain once more, since
/// a block may have left the chain after the last check; and an error of a
/// run in which a read was refused is named for what it is, whatever the run
/// made of the missing answer. `printed`: the run's result is already on the
/// standard output (a command's), and not still in hand (a tool call's).
pub async fn close<T>(ended: Result<T>, printed: bool) -> Result<T> {
    match ended {
        Ok(done) => match all_stand().await {
            Ok(()) => Ok(done),
            Err(e) => Err(match of(&e).cloned() {
                Some(mut late) if printed => {
                    late.after_output = true;
                    // after a signature or a send, "again" would be a second one: the chain is looked at first
                    late.why.push_str(if ACTED.load(Ordering::SeqCst) {
                        ". What this run printed after it signed or sent is not to be relied on: see what the chain holds now \
                         (account status, permission spent) before anything is sent again"
                    } else {
                        ". What this run printed is not to be relied on: run it again"
                    });
                    late.into()
                }
                _ => e,
            }),
        },
        Err(e) if of(&e).is_some() => Err(e),
        Err(e) => {
            let refused = all().iter().find_map(|decision| decision.state().spoiled.clone());
            Err(match refused {
                // said once: an error that carries the refusal's words is named, and not given them again
                Some(why) if words(&e).contains(&why) => {
                    e.context(Indeterminate { why: "the node refused a read of the one block this was read at".into(), after_output: false })
                }
                Some(why) => e.context(Indeterminate { why, after_output: false }),
                None => e,
            })
        }
    }
}

/// Whether the tool makes the run once more by itself, from a fresh block:
/// it ended indeterminate before anything was signed, sent or printed as its
/// result. If so, that is said on the standard error, with the reason.
pub fn runs_again(e: &anyhow::Error) -> bool {
    let again = of(e).is_some_and(|indeterminate| !indeterminate.after_output) && !ACTED.load(Ordering::SeqCst);
    if again {
        let said = words(e);
        eprintln!("indeterminate:  {}", said.strip_prefix("indeterminate: ").unwrap_or(&said));
        eprintln!("indeterminate:  nothing was signed or sent: run once more, from a fresh block");
    }
    again
}

/// A new run in this process: the second of a command, or a tool call of the
/// MCP server.
pub fn reset() {
    all().clear();
    ACTED.store(false, Ordering::SeqCst);
}
