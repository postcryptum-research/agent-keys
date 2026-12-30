//! Work paid through a job escrow (ERC-8183, a draft) under the mandate
//! (docs/JOB_ESCROW.md).
//!
//! The account is a job's client. It opens a job for a provider and names an
//! evaluator, both from the owner's lists; the provider sets the price at the
//! escrow; the account pays it into the escrow; the evaluator's word releases
//! it to the provider or sends it back, and after the job's end anyone may
//! send it back. Each step here is one operation: the call's registration with
//! the policy (`orderRegister` at the venue's `JobEscrowDecoder`), then the
//! call.
//!
//! The deployed `fund` names no amount and takes whatever price the provider
//! set last. So `job fund` takes the price that was agreed, refuses a job that
//! asks for another, and opens an allowance of exactly that price for the
//! length of the operation: a price raised in between reverts, and the
//! allowance is what the mandate charges.
//!
//! A refund is the policy's to ask for (`venueReclaim`, #674): it calls the
//! escrow itself and returns to the budget what the account received. One the
//! account or anybody else asks for brings back the tokens alone.

use alloy::primitives::{Address, Bytes, B256, U256};
use alloy::sol_types::{SolCall, SolEvent};
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};

use crate::abi::{IAgentPolicyRefunds, IErc20Allowance, IJobEscrow, IJobEscrowDecoder, IVenueDecoder};
use crate::agent::{Payees, VenueEntry, VenueKind};
use crate::chain::{allowance_legs, answer, Included, Session, VenueOnChain};
use crate::kernel;
use crate::order::not_made;
use owner_core::review::RENEWS;

/// The escrow opens a job only where it ends later than this from the block
/// it is opened in (`JobEscrowDecoder.SHORTEST_LIFE`).
const SHORTEST_LIFE_SECS: u64 = 300;
/// The time an operation is given to land in a block, beside that.
const LANDS_WITHIN_SECS: u64 = 60;
/// A job's states, as the escrow numbers them.
const STATES: [&str; 6] = ["open", "funded", "submitted", "completed", "rejected", "expired"];
const OPEN: u8 = 0;
const FUNDED: u8 = 1;
const SUBMITTED: u8 = 2;
/// `approve(address,uint256)`: what the mandate must let the agent call on the escrow's token.
const APPROVE: [u8; 4] = [0x09, 0x5e, 0xa7, 0xb3];
/// What it must let the agent call on the policy for a refund to return to the budget.
const VENUE_RECLAIM: [u8; 4] = IAgentPolicyRefunds::venueReclaimCall::SELECTOR;

/// Why a refund returns no budget though the mandate paid the job.
const NO_RECLAIM: &str = "the mandate does not let the agent ask for a refund through the policy (`venueReclaim`, 0x9278fcc9, in `policy.allow`)";

/// What `job open` is asked for.
pub struct Opening {
    pub venue: Option<Address>,
    pub provider: Address,
    pub evaluator: Address,
    pub valid_for: u32,
    pub description: String,
    pub sponsored: bool,
    pub nonce: Option<U256>,
}

fn state(status: u8) -> &'static str {
    STATES.get(usize::from(status)).copied().unwrap_or("in a state this build does not know")
}

/// Text anyone may have written at the escrow, for a terminal: what is no
/// plain character (a control, a mark that turns the reading order) is
/// written as its code.
fn plain(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '\n' | '\t' | '"' | '\'' | '\\' => c.to_string(),
            _ if c.escape_debug().count() == 1 => c.to_string(),
            _ => c.escape_unicode().to_string(),
        })
        .collect()
}

impl Session {
    /// The config's job escrow venue: the named one, or the only venue.
    fn job_venue(&self, decoder: Option<Address>) -> Result<(&VenueEntry, &VenueOnChain)> {
        let (v, on) = self.venue(decoder)?;
        if v.kind != VenueKind::Jobs {
            bail!("the venue {} is not a job escrow (kind `jobs`)", v.decoder);
        }
        Ok((v, on))
    }

    /// A job as the escrow holds it now.
    async fn job(&self, on: &VenueOnChain, id: U256) -> Result<IJobEscrow::Job> {
        let job = IJobEscrow::new(on.place, self.provider.clone())
            .getJob(id)
            .call()
            .await
            .with_context(|| format!("reading the job {id} at the escrow {}", on.place))?;
        if job.id != id || id.is_zero() {
            bail!("the escrow {} has no job {id}", on.place);
        }
        Ok(job)
    }

    /// The same, where the account is its client: no other job is this account's to pay for or to take back.
    async fn own_job(&self, on: &VenueOnChain, id: U256) -> Result<IJobEscrow::Job> {
        let job = self.job(on, id).await?;
        if job.client != self.account {
            bail!("the job {id} is of the client {}, not of this account {}: nothing was sent", job.client, self.account);
        }
        Ok(job)
    }

    /// The two legs of a step at a venue's escrow: the call's registration with the
    /// policy and the call, which the policy admits only right after it. The
    /// decoder is asked first, so that a call it refuses costs nothing.
    pub(crate) async fn venue_legs(&self, v: &VenueEntry, on: &VenueOnChain, data: Bytes) -> Result<Vec<(Address, U256, Bytes)>> {
        let config = v.config()?;
        IVenueDecoder::new(v.decoder, self.provider.clone())
            .judge(self.account, config.clone(), data.clone())
            .call()
            .await
            .with_context(|| format!("the venue's decoder {} refuses this call under the owner's terms: nothing was sent", v.decoder))?;
        let policy = self.installed_policy().await?;
        Ok(vec![(policy, U256::ZERO, kernel::order_register_calldata(v.decoder, &config, &data)), (on.place, U256::ZERO, data)])
    }

    /// Whether `policy.allow` has this function of this contract.
    pub(crate) fn allows(&self, target: Address, function: [u8; 4]) -> bool {
        let named = |selector: &str| hex::decode(selector.trim_start_matches("0x")).is_ok_and(|s| s == function);
        self.cfg.policy.allow.iter().any(|a| a.target == target && named(&a.selector))
    }

    /// What the escrow said of a step, from the step's own transaction.
    async fn escrow_said<E: SolEvent>(&self, on: &VenueOnChain, inc: &Included, ours: impl Fn(&E) -> bool) -> Result<Option<E>> {
        self.said_at(on.place, inc, ours).await
    }

    /// The first event of its kind that `place` emitted in an operation's transaction and that is `ours`.
    pub(crate) async fn said_at<E: SolEvent>(&self, place: Address, inc: &Included, ours: impl Fn(&E) -> bool) -> Result<Option<E>> {
        let receipt = self.receipt_of(inc.tx).await?;
        Ok(receipt
            .inner
            .logs()
            .iter()
            .filter(|log| log.address() == place)
            .filter_map(|log| E::decode_log(&log.inner).ok())
            .map(|log| log.data)
            .find(|said| ours(said)))
    }

    /// Open a job for a listed provider, judged by a listed evaluator, that
    /// ends within the venue's `maxLife`. Nothing is paid and nothing is
    /// charged but the gas.
    pub async fn job_open(&self, a: Opening) -> Result<Value> {
        let (v, on) = self.job_venue(a.venue)?;
        if !v.providers.contains(&a.provider) {
            bail!("{} is no provider of this mandate (`providers` of the venue {}): nothing was sent", a.provider, v.decoder);
        }
        if !v.evaluators.contains(&a.evaluator) {
            bail!("{} is no evaluator of this mandate (`evaluators` of the venue {}): nothing was sent", a.evaluator, v.decoder);
        }
        if a.evaluator == a.provider || a.evaluator == self.account {
            bail!("{} would judge its own job: the evaluator is neither the provider nor this account. Nothing was sent", a.evaluator);
        }
        let shortest = SHORTEST_LIFE_SECS.saturating_add(LANDS_WITHIN_SECS);
        if u64::from(a.valid_for) < shortest || a.valid_for > v.max_life {
            bail!(
                "--valid-for {} s: the escrow opens a job that ends more than {SHORTEST_LIFE_SECS} s after the block it is opened in, so {shortest} s is the least here, and under this mandate a job may run at most {} s (`maxLife`). Nothing was sent",
                a.valid_for,
                v.max_life
            );
        }
        let expired_at = self.chain_time().await?.checked_add(u64::from(a.valid_for)).context("the job's end does not fit a timestamp")?;
        let call = IJobEscrow::createJobCall {
            provider: a.provider,
            evaluator: a.evaluator,
            expiredAt: U256::from(expired_at),
            description: a.description,
            hook: Address::ZERO,
        };
        let legs = self.venue_legs(v, on, call.abi_encode().into()).await?;
        let inc = self
            .send_batch(legs, false, a.sponsored, a.nonce)
            .await
            .map_err(|e| not_made(e, "no job was opened, and no token was charged"))?;
        let said = self
            .escrow_said::<IJobEscrow::JobCreated>(on, &inc, |job| {
                job.client == self.account && job.provider == a.provider && job.evaluator == a.evaluator && job.expiredAt == U256::from(expired_at)
            })
            .await?
            .with_context(|| format!("the transaction {} carries no `JobCreated` event of the escrow {} for this job", inc.tx, on.place))?;
        Ok(json!({
            "job": said.jobId.to_string(),
            "tx": inc.tx.to_string(),
            "block": inc.block,
            "escrow": on.place.to_string(),
            "provider": a.provider.to_string(),
            "evaluator": a.evaluator.to_string(),
            "expiredAt": expired_at,
            "nonce": format!("{:#x}", inc.nonce),
            "userOpHash": inc.user_op_hash.to_string(),
        }))
    }

    /// The token a venue of jobs or of channels is paid in, where this mandate
    /// can pay in it: a token it limits, without a payee list.
    pub(crate) async fn token_paid_in(&self, v: &VenueEntry) -> Result<Address> {
        // the channels' decoder answers the same `token()`
        let token = IJobEscrowDecoder::new(v.decoder, self.provider.clone())
            .token()
            .call()
            .await
            .with_context(|| format!("reading token() of the venue decoder {}", v.decoder))?;
        let what = if v.kind == VenueKind::Jobs { "jobs" } else { "channels" };
        let Some(entry) = self.cfg.policy.tokens.iter().find(|t| t.token == token) else {
            bail!("{what} at this escrow are paid in {token}, and the mandate sets no limit for it (`policy.tokens`), so it can fund none: the owner adds it and rotates");
        };
        if matches!(entry.payees, Some(Payees::Only(_))) {
            bail!("{what} at this escrow are paid in {token}, which this mandate pays to a list alone (`payees`), and a venue takes no such token: the owner gives {what} a permission of their own, with \"payees\": \"none\"");
        }
        Ok(token)
    }

    /// The escrow's token, where this mandate can pay a job in it
    /// ([`Session::token_paid_in`]) and the agent may approve it.
    pub(crate) async fn job_token(&self, v: &VenueEntry) -> Result<Address> {
        let token = self.token_paid_in(v).await?;
        if !self.allows(token, APPROVE) {
            bail!("a job is funded through an allowance the agent gives for one operation, and `policy.allow` has no entry {{\"target\": \"{token}\", \"selector\": \"0x{}\"}}: the owner adds it and rotates", hex::encode(APPROVE));
        }
        Ok(token)
    }

    /// Pay the price of an open job of this account into the escrow: one
    /// operation of four legs, an allowance of exactly `amount`, the call's
    /// registration, `fund`, and the allowance taken back. The allowance is
    /// what the mandate charges.
    ///
    /// What the decoder cannot read in validation is read here first: whose
    /// job it is, that its provider and its evaluator are on the lists of
    /// this mandate, that it has no hook, and that its price is the one
    /// agreed. Those hold this command, not the agent's key: the mandate
    /// holds the amount, and the lists where a job is opened.
    pub async fn job_fund(&self, venue: Option<Address>, id: U256, amount: U256, sponsored: bool, nonce: Option<U256>) -> Result<Value> {
        let (v, on) = self.job_venue(venue)?;
        let job = self.own_job(on, id).await?;
        if job.status != OPEN {
            bail!("the job {id} is {}, and only an open one is funded: nothing was sent", state(job.status));
        }
        if !v.providers.contains(&job.provider) || !v.evaluators.contains(&job.evaluator) {
            bail!(
                "the job {id} is for the provider {} and the evaluator {}, and this mandate does not list both: it was opened under other lists. Nothing was sent",
                job.provider,
                job.evaluator
            );
        }
        if job.evaluator == job.provider || job.evaluator == self.account {
            bail!("the evaluator {} of the job {id} would judge its own job: nothing was sent", job.evaluator);
        }
        if !job.hook.is_zero() {
            bail!("the job {id} calls the contract {} around each step, which this mandate knows nothing of: nothing was sent", job.hook);
        }
        if job.budget.is_zero() {
            bail!("the provider {} has set no price for the job {id} yet: nothing was sent", job.provider);
        }
        if job.budget != amount {
            bail!("the provider {} asks {} for the job {id}, not the {amount} of --amount: nothing was sent", job.provider, job.budget);
        }
        let now = self.chain_time().await?;
        if U256::from(now) >= job.expiredAt {
            bail!("the job {id} ended at {}, and the chain's time is {now}: nothing was sent", job.expiredAt);
        }
        let token = self.job_token(v).await?;
        if !self.allows(self.installed_policy().await?, VENUE_RECLAIM) {
            eprintln!("note: {NO_RECLAIM}, so a refund of this job will bring back the tokens and not the budget");
        }
        let balance =
            IErc20Allowance::new(token, self.provider.clone()).balanceOf(self.account).call().await.context("reading the account's balance")?;
        if balance < amount {
            bail!("the account holds {balance} of {token}, less than the job's {amount}: nothing was sent");
        }
        let data = IJobEscrow::fundCall { jobId: id, optParams: Bytes::new() }.abi_encode().into();
        let (mut legs, closing) = allowance_legs(&[format!("{token}:{}:{amount}", on.spender)])?;
        legs.extend(self.venue_legs(v, on, data).await?);
        legs.extend(closing);
        let inc = self.send_batch(legs, false, sponsored, nonce).await.map_err(|e| {
            not_made(e, format!("the job was not funded. If nothing was sent (the calls were run first and one reverted, or the mandate refused), nothing was charged. If the operation was included and its execution reverted (the provider raised the price in between), the allowance was charged to the token's budget all the same, and is not given back: {RENEWS}"))
        })?;
        let paid = self
            .escrow_said::<IJobEscrow::JobFunded>(on, &inc, |said| said.jobId == id)
            .await?
            .with_context(|| format!("the transaction {} carries no `JobFunded` event of the escrow {} for the job {id}", inc.tx, on.place))?
            .amount;
        Ok(json!({
            "job": id.to_string(),
            "tx": inc.tx.to_string(),
            "block": inc.block,
            "escrow": on.place.to_string(),
            "token": token.to_string(),
            "paid": paid.to_string(),
            "charged": amount.to_string(),
            "expiredAt": job.expiredAt.to_string(),
            "nonce": format!("{:#x}", inc.nonce),
            "userOpHash": inc.user_op_hash.to_string(),
        }))
    }

    /// Take back the price of a funded job of this account that has ended
    /// without the evaluator's word. Where this mandate paid it and may ask
    /// through the policy, the policy makes the call and what came back
    /// returns to the budget. Otherwise the account asks the escrow itself,
    /// and the tokens return alone.
    pub async fn job_refund(&self, venue: Option<Address>, id: U256, sponsored: bool) -> Result<Value> {
        let (v, on) = self.job_venue(venue)?;
        let job = self.own_job(on, id).await?;
        if job.status != FUNDED && job.status != SUBMITTED {
            bail!("the job {id} is {}: only what is in escrow is taken back, from a funded job. Nothing was sent", state(job.status));
        }
        let now = self.chain_time().await?;
        if U256::from(now) < job.expiredAt {
            bail!("the job {id} ends at {}, and the chain's time is {now}: until then only its evaluator can send the money back. Nothing was sent", job.expiredAt);
        }
        // what this mandate was charged for the job: nothing where another one, or the owner, paid it
        let policy = self.installed_policy().await?;
        let permission = B256::right_padding_from(self.cfg.permission_id()?.as_slice());
        let order: Bytes = IJobEscrow::fundCall { jobId: id, optParams: Bytes::new() }.abi_encode().into();
        let asked = IJobEscrowDecoder::new(v.decoder, self.provider.clone())
            .refund(order.clone())
            .call()
            .await
            .with_context(|| format!("asking the venue decoder {} how a job is refunded", v.decoder))?;
        // a policy from before refunds (#674) keeps no such record and returns nothing to a budget
        let paid = answer(
            IAgentPolicyRefunds::new(policy, self.provider.clone()).venuePaid(self.account, permission, on.place, asked.token, asked.name).call().await,
        )
        .context("reading what the mandate paid for the job")?;
        let charged = paid.as_ref().map(|paid| paid.sum).unwrap_or_default();
        let kept = if paid.is_none() {
            Some("the policy this mandate is installed on is from before refunds and keeps no record of what a job was paid")
        } else if charged == 0 {
            Some("this mandate paid nothing for the job")
        } else if !self.allows(policy, VENUE_RECLAIM) {
            Some(NO_RECLAIM)
        } else {
            None
        };
        let legs = if kept.is_none() {
            vec![(policy, U256::ZERO, IAgentPolicyRefunds::venueReclaimCall { id: permission, decoder: v.decoder, order }.abi_encode().into())]
        } else {
            self.venue_legs(v, on, asked.call).await?
        };
        let inc = self.send_batch(legs, false, sponsored, None).await.map_err(|e| not_made(e, "nothing was taken back, and no token was charged"))?;
        // no event where the job was funded with nothing
        let returned = self.escrow_said::<IJobEscrow::Refunded>(on, &inc, |said| said.jobId == id).await?.map(|said| said.amount).unwrap_or_default();
        let uncharged = self
            .said_at::<IAgentPolicyRefunds::VenueReclaimed>(policy, &inc, |said| said.account == self.account && said.name == asked.name)
            .await?
            .map(|said| said.value)
            .unwrap_or_default();
        Ok(json!({
            "job": id.to_string(),
            "tx": inc.tx.to_string(),
            "block": inc.block,
            "escrow": on.place.to_string(),
            "returned": returned.to_string(),
            "uncharged": uncharged.to_string(),
            "why": kept,
        }))
    }

    /// A job as the escrow holds it, and how it stands to this mandate.
    pub async fn job_show(&self, venue: Option<Address>, id: U256) -> Result<Value> {
        let (v, on) = self.job_venue(venue)?;
        let job = self.job(on, id).await?;
        let ended = U256::from(self.chain_time().await?) >= job.expiredAt;
        let ours = job.client == self.account;
        Ok(json!({
            "job": id.to_string(),
            "escrow": on.place.to_string(),
            "state": state(job.status),
            "client": job.client.to_string(),
            "ofThisAccount": ours,
            "provider": job.provider.to_string(),
            "providerListed": v.providers.contains(&job.provider),
            "evaluator": job.evaluator.to_string(),
            "evaluatorListed": v.evaluators.contains(&job.evaluator),
            "hook": job.hook.to_string(),
            "price": job.budget.to_string(),
            "expiredAt": job.expiredAt.to_string(),
            "ended": ended,
            "refundable": ours && ended && (job.status == FUNDED || job.status == SUBMITTED),
            "description": plain(&job.description),
        }))
    }
}
