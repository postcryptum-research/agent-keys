//! The recovery key behind a delay, and the command that notices a recovery
//! (#557; docs/RESILIENCE.md).
//!
//! An account has its recovery key on one of two validators:
//! `P256RecoveryValidator`, where the key takes root at once, or
//! `TimelockedP256RecoveryValidator`, where it takes root a delay after a
//! start that everybody can see. The config's `recoveryDelay` says which one
//! the next install goes to; which one an account is on is read from the
//! chain, so that a recovery works with a config that says nothing of it.

use std::fmt::Write as _;

use alloy::primitives::{Address, Bytes, B256, U256};
use alloy::sol_types::{SolCall, SolValue};
use anyhow::{bail, Context, Result};
use owner_core::fingerprint::fingerprint;
use owner_core::review::{span_text, SHORT_RECOVERY_DELAY};

use crate::abi::{IKernel, IP256ValidatorView, ITimelockedRecovery};
use crate::agent::{open_signer, KeySpec, Role};
use crate::chain::{chain_text, done, is_test_network, Session};
use crate::kernel;
use crate::review::utc;

/// What every recovery command says of an account without a recovery key.
pub const NO_RECOVERY_KEY: &str = "no recovery key is installed on this account: `owner add-recovery` installs one";
/// What the recovery key's own commands say: where the tool looked, and no advice that needs the
/// owner key, which may be the one that is lost (#812).
const NO_RECOVERY_KEY_ANYWHERE: &str = "no recovery key of this account is on the current recovery validators or on the earlier ones the \
                                        deployments file names. `agent-signer health` reads from the chain which keys the account has";

/// The least delay a recovery key is installed with (#588, after AK8-17 of the
/// eighth audit). It is the chain's recovery validator's own, fixed when that
/// instance was deployed and read from it, so that the refusal names what the
/// chain would hold, before anything is sent: one day where an account may
/// hold value, in which an owner can see a start that is not theirs and stop
/// it, and ten minutes on a test network's instance. Off the test networks it
/// is one day whatever the instance answers: the rule of AK8-17 stays, for an
/// instance that was not deployed as this project deploys.
pub(crate) fn delay_taken(instance_least: u64, chain_id: u64, delay: u64) -> Result<()> {
    let test_network = is_test_network(chain_id);
    let least = if test_network { instance_least } else { instance_least.max(SHORT_RECOVERY_DELAY) };
    if delay < least {
        bail!(
            "`recoveryDelay` is {delay} ({}): little time to see a recovery that is not yours, and to stop it. On chain {} the least is \
             {least} ({}); {}",
            span_text(delay),
            chain_text(chain_id),
            span_text(least),
            if test_network { "this chain's recovery validator takes no shorter one" } else { "a shorter delay is taken on a test network only" }
        );
    }
    Ok(())
}

/// Whether a delay that stands on an account is short where the account may
/// hold value: under one day, off the test networks (#584). An instance this
/// project deploys takes no such delay there (#588); `health` keeps the
/// question for an account on one that was deployed otherwise.
pub(crate) fn short_where_value_is(chain_id: u64, delay: u64) -> bool {
    delay < SHORT_RECOVERY_DELAY && !is_test_network(chain_id)
}

/// The delay of an account's recovery key and the start on record there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecoveryState {
    /// Seconds between a start and the takeover.
    pub delay: u64,
    /// From when the recovery on record can take root; 0 with none on record.
    pub ready_at: u64,
    /// Until when it can; 0 with none on record.
    pub expires_at: u64,
}

impl RecoveryState {
    /// The recovery on record at the chain's time `now`, or none.
    fn stage(&self, now: u64) -> Stage {
        match self.ready_at {
            0 => Stage::None,
            _ if now > self.expires_at => Stage::Expired,
            ready if now < ready => Stage::Waiting,
            _ => Stage::Due,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    None,
    Waiting,
    Due,
    Expired,
}

/// A start signed by the recovery key: sent, or for the owner to send.
pub struct Started {
    /// The transaction, when a gas wallet sent it.
    pub tx: Option<B256>,
    pub validator: Address,
    /// The call's data, to send from any wallet when none is configured here.
    pub data: Bytes,
    pub delay: u64,
}

/// The digest the recovery key signs to start a recovery, as the validator's
/// `startHash` computes it: the chain, the validator, the account and the
/// number of starts before it, behind a tag of its own.
fn start_digest(chain_id: u64, validator: Address, account: Address, starts: U256) -> B256 {
    let tag = alloy::primitives::keccak256("agent-keys.TimelockedP256RecoveryValidator.start");
    alloy::primitives::keccak256((tag, U256::from(chain_id), validator, account, starts).abi_encode())
}

/// The public half of a key a config names, where it is readable without
/// opening the key: a phone's, from the config, and a key file's.
fn public_half(spec: &KeySpec) -> Option<hw_signer::PublicKey> {
    match spec {
        KeySpec::Phone { public_key, .. } => public_key.parse("publicKey").ok(),
        KeySpec::Keyfile(path) => crate::keyfile::public_key(path).ok(),
        _ => None,
    }
}

/// What `health` leaves out of a pair of the hybrid experiment.
const PAIR: &str = "a pair (the hybrid experiment): the key above is its P-256 half, and the second key is not compared";

/// `health`'s report: what it read, and how many lines of it need the owner.
struct Report {
    text: String,
    findings: usize,
}

impl Report {
    fn ok(&mut self, what: &str, says: &str) {
        let _ = writeln!(self.text, "ok      {what:<10} {says}");
    }
    fn note(&mut self, what: &str, says: &str) {
        let _ = writeln!(self.text, "note    {what:<10} {says}");
    }
    fn alarm(&mut self, what: &str, says: &str) {
        self.findings = self.findings.saturating_add(1);
        let _ = writeln!(self.text, "ALARM   {what:<10} {says}");
    }
    /// A key read from the chain against the one expected there, by fingerprint.
    fn key(&mut self, what: &str, on_chain: &str, expected: Option<&str>, option: &str) {
        match expected {
            Some(e) if e.eq_ignore_ascii_case(on_chain) => self.ok(what, &format!("key {on_chain}, as expected")),
            Some(e) => self.alarm(what, &format!("key {on_chain}, and {e} was expected")),
            None => self.note(what, &format!("key {on_chain}, compared with nothing: give its fingerprint with {option}")),
        }
    }
}

impl Session {
    /// The recovery validator a key goes to with this delay: the one that
    /// holds a key behind a delay, or the one whose key takes over at once.
    pub(crate) fn recovery_validator_for(&self, delay: Option<u64>) -> Result<Address> {
        match delay {
            None => self.dep.p256_recovery_validator.context("no p256RecoveryValidator in deployments; run script/Deploy.s.sol"),
            Some(_) => self.dep.timelocked_recovery_validator.context(
                "the config asks for a recovery key with a delay, and the deployments file names no timelockedP256RecoveryValidator \
                 on this chain: run script/Deploy.s.sol, or say \"recoveryDelay\": \"none\" for a key that takes over at once",
            ),
        }
    }

    /// The recovery validators a redeploy left behind, of both kinds, each
    /// kind the newest first.
    pub(crate) fn earlier_recovery_validators(&self) -> Vec<Address> {
        let mut earlier = self.dep.superseded_newest_first("p256RecoveryValidator");
        earlier.extend(self.dep.superseded_newest_first("timelockedP256RecoveryValidator"));
        earlier
    }

    /// The current recovery validators of the deployments file, the one
    /// whose key takes over at once first.
    pub(crate) fn current_recovery_validators(&self) -> Vec<Address> {
        [self.dep.p256_recovery_validator, self.dep.timelocked_recovery_validator].into_iter().flatten().collect()
    }

    /// The current recovery validators installed on the account, the one
    /// whose key takes over at once first. One, unless an account was given both.
    pub(crate) async fn recovery_installed(&self) -> Result<Vec<Address>> {
        let mut on = Vec::new();
        for v in self.current_recovery_validators() {
            if self.is_installed(v).await? {
                on.push(v);
            }
        }
        Ok(on)
    }

    /// Why `validator`, installed on the account, can sign no recovery of
    /// it; `None` where it can (#818). Of a validator that is not the root
    /// Kernel asks two things beside the install: that the install is not
    /// older than the account's nonce floor, which `invalidateNonce` moves
    /// and which leaves the install in place, and the grant of the selector
    /// called.
    pub(crate) async fn recovery_cannot_sign(&self, validator: Address) -> Result<Option<&'static str>> {
        let kernel = IKernel::new(self.account, self.provider.clone());
        let id = kernel::validator_id(validator);
        if kernel.validationConfig(id).call().await?.nonce < kernel.validNonceFrom().call().await? {
            return Ok(Some("it was installed before the account's nonce floor, which `invalidateNonce` moved, and Kernel refuses what it signs"));
        }
        if !kernel.isAllowedSelector(id, IKernel::changeRootValidatorCall::SELECTOR.into()).call().await? {
            return Ok(Some("the account does not allow it `changeRootValidator`, the one call of a recovery"));
        }
        Ok(None)
    }

    /// Of `validators`, those installed on the account that can sign a
    /// recovery. One that is installed and cannot gets a line in `cannot`,
    /// with the reason.
    pub(crate) async fn recovery_able(&self, validators: &[Address], cannot: &mut String) -> Result<Vec<Address>> {
        let mut able = Vec::new();
        for &v in validators {
            if !self.is_installed(v).await? {
                continue;
            }
            match self.recovery_cannot_sign(v).await? {
                None => able.push(v),
                Some(why) => writeln!(cannot, "  {v}: {why}")?,
            }
        }
        Ok(able)
    }

    /// The recovery validator the account's recovery key signs through, in
    /// this order (#812):
    /// - the one `owner recover --validator` names, where it holds a key;
    /// - a current one. An account given both kinds uses the one without a
    ///   delay: it is the way that is open;
    /// - an earlier one that the deployments file keeps and the account
    ///   still has. After a redeploy the key is where it was on the chain,
    ///   and the day the owner key is lost the owner cannot move it. Where
    ///   more than one holds a key, none is guessed: they are listed.
    ///
    /// Only one that can sign a recovery is chosen (#818): a validator that
    /// holds a key and cannot is said with the reason, and is not in the way
    /// of one that can.
    ///
    /// A command asks this once and carries the answer into everything it
    /// builds: the call, the nonce key, the check of the key (#816). Asked
    /// again, the chain may answer another validator, and the operation would
    /// then name one and be signed through the other.
    ///
    /// The handover after a takeover does not come here: the recovery key
    /// then signs as the root, whichever validator that is.
    pub(crate) async fn recovery_in_use(&self) -> Result<Address> {
        let current = self.current_recovery_validators();
        let earlier = self.earlier_recovery_validators();
        // the hybrid experiment's recovery pair, which the config names
        #[cfg(feature = "hybrid-experimental")]
        let pair = self.cfg.hybrid_recovery_validator(&self.dep)?;
        #[cfg(not(feature = "hybrid-experimental"))]
        let pair: Option<Address> = None;
        // the one the command names, before anything else that is installed
        if let Some(named) = self.recovery_validator {
            if !current.contains(&named) && !earlier.contains(&named) && pair != Some(named) {
                bail!("--validator {named} is no recovery validator that the deployments file names, current or earlier");
            }
            if !self.is_installed(named).await? {
                bail!("--validator {named} holds no recovery key of this account");
            }
            if let Some(why) = self.recovery_cannot_sign(named).await? {
                bail!("--validator {named} holds a key of this account and can sign no recovery with it: {why}");
            }
            return Ok(named);
        }
        // the hybrid experiment: the recovery pair, once it is installed
        #[cfg(feature = "hybrid-experimental")]
        if let Some(module) = self.hybrid_recovery_in_use().await? {
            return Ok(module);
        }
        let mut cannot = String::new();
        let able = self.recovery_able(&current, &mut cannot).await?;
        let held = if able.is_empty() { self.recovery_able(&earlier, &mut cannot).await? } else { Vec::new() };
        if !cannot.is_empty() {
            cannot = format!("holding a key of this account and able to sign no recovery with it:\n{cannot}");
        }
        if let Some(&first) = able.first() {
            if !cannot.is_empty() {
                eprint!("recovery:       {cannot}");
            }
            return Ok(first);
        }
        match held[..] {
            [] if cannot.is_empty() => bail!(NO_RECOVERY_KEY_ANYWHERE),
            // no advice that needs the owner key: this is the recovery key's own path (#812)
            [] => bail!("no recovery validator can sign a recovery of this account. {cannot}`agent-signer health` reads from the chain which keys the account has"),
            [one] => {
                if !cannot.is_empty() {
                    eprint!("recovery:       {cannot}");
                }
                Ok(one)
            }
            _ => {
                let mut list = String::new();
                for v in held {
                    let k = IP256ValidatorView::new(v, self.provider.clone()).publicKeys(self.account).call().await?;
                    let takes_over = self.recovery_state(v).await?.map_or("at once".to_string(), |s| format!("after {}", span_text(s.delay)));
                    writeln!(list, "  {v}: key {}, takes the account over {takes_over}", fingerprint(&hw_signer::PublicKey { x: k.x.0, y: k.y.0 }))?;
                }
                bail!(
                    "more than one earlier recovery validator holds a key of this account, and no current one does:\n{list}\
                     say which one the recovery runs from: --validator <address>"
                )
            }
        }
    }

    /// Said once by a command of the recovery key that runs from an earlier validator (#812).
    pub(crate) fn say_recovery_from_earlier(&self, validator: Address) {
        if self.earlier_recovery_validators().contains(&validator) {
            eprintln!(
                "recovery:       the key is on an earlier recovery validator, {validator}, and the recovery runs from there. Once the \
                 account has an owner key again, `owner add-recovery` puts the recovery key on the current validator and `owner \
                 remove-recovery --earlier {validator}` takes it off this one"
            );
        }
    }

    /// The delay and the start on record at `validator`; `None` where the key takes over at once.
    pub(crate) async fn recovery_state(&self, validator: Address) -> Result<Option<RecoveryState>> {
        let timelocked = self.dep.timelocked_recovery_validator == Some(validator)
            || self.dep.superseded("timelockedP256RecoveryValidator").contains(&validator);
        if !timelocked {
            return Ok(None);
        }
        let r = ITimelockedRecovery::new(validator, self.provider.clone()).recovery(self.account).call().await?;
        let seconds = |t| u64::try_from(t).context("a time the recovery validator answered does not fit 64 bits");
        Ok(Some(RecoveryState { delay: seconds(r.delay)?, ready_at: seconds(r.readyAt)?, expires_at: seconds(r.expiresAt)? }))
    }

    async fn is_root(&self, validator: Address) -> Result<bool> {
        Ok(IKernel::new(self.account, self.provider.clone()).rootValidator().call().await? == kernel::validator_id(validator))
    }

    /// What an owner is told of the delay before the key is installed with
    /// it, and the refusal of a delay under the least `validator` takes, which
    /// is asked of it (#588), or under one day where the account may hold
    /// value (AK8-17).
    pub(crate) async fn say_recovery_delay(&self, validator: Address, delay: Option<u64>) -> Result<()> {
        match delay {
            None => eprintln!("recovery delay: none: whoever holds this key can take the account over at once"),
            Some(d) => {
                let least = ITimelockedRecovery::new(validator, self.provider.clone())
                    .MIN_DELAY()
                    .call()
                    .await
                    .with_context(|| format!("the recovery validator {validator} did not answer its least delay (MIN_DELAY)"))?;
                delay_taken(u64::try_from(least).context("the recovery validator's least delay does not fit 64 bits")?, self.dep.chain_id, d)?;
                eprintln!(
                    "recovery delay: {}: a recovery is seen on chain that long before it takes effect; `agent-signer health` notices one",
                    span_text(d)
                );
            }
        }
        Ok(())
    }

    /// Before the takeover is signed: a recovery key with a delay needs a
    /// start on record that is due. Where there is no delay there is nothing to wait for.
    pub(crate) async fn recovery_is_due(&self, validator: Address) -> Result<()> {
        let Some(state) = self.recovery_state(validator).await? else { return Ok(()) };
        if self.is_root(validator).await? {
            bail!("the recovery key is root already: finish the handover with `owner set-root --as-recovery`");
        }
        match state.stage(self.chain_time().await?) {
            Stage::Due => Ok(()),
            Stage::Waiting => bail!(
                "the recovery on record can take the account over from {} until {}: run `owner recover` then",
                utc(state.ready_at),
                utc(state.expires_at)
            ),
            Stage::Expired => bail!("the recovery on record expired at {}: start another with `owner recover --start`", utc(state.expires_at)),
            Stage::None => bail!(
                "this account's recovery key waits {}: start the recovery with `owner recover --start`, and run `owner recover` after that",
                span_text(state.delay)
            ),
        }
    }

    /// The first step of a recovery with a delay: the recovery key signs the
    /// start, and the gas wallet sends it. The recovery key can send no
    /// operation of the account before the delay is over, so this is a plain
    /// transaction, and any wallet can send it.
    pub async fn start_recovery(&self) -> Result<Started> {
        let validator = self.recovery_in_use().await?;
        self.say_recovery_from_earlier(validator);
        let Some(state) = self.recovery_state(validator).await? else {
            bail!("this account's recovery key has no delay: `owner recover` takes the account over at once");
        };
        if self.is_root(validator).await? {
            bail!("the recovery key is root already: finish the handover with `owner set-root --as-recovery`");
        }
        if matches!(state.stage(self.chain_time().await?), Stage::Waiting | Stage::Due) {
            bail!(
                "a recovery is on record already: it can take the account over from {} until {} (`owner recover`)",
                utc(state.ready_at),
                utc(state.expires_at)
            );
        }
        let module = ITimelockedRecovery::new(validator, self.provider.clone());
        let digest = start_digest(self.dep.chain_id, validator, self.account, module.starts(self.account).call().await?);
        // the right key, before a passphrase is typed for it
        let spec = self.cfg.recovery.as_ref().context("the config has no `recovery` key")?;
        if let KeySpec::Keyfile(path) = spec {
            self.check_recovery_key(validator, &crate::keyfile::public_key(path)?).await?;
        }
        let signer = open_signer(spec, Role::Recovery)?;
        self.check_recovery_key(validator, &signer.public_key()?).await?;
        self.decision.before_signature().await?;
        let signature = kernel::root_signature(&signer.sign_digest(&digest.0)?);
        let data: Bytes = ITimelockedRecovery::startCall { account: self.account, signature: signature.clone() }.abi_encode().into();
        let tx = match self.gas_wallet {
            None => None,
            Some(_) => {
                let nonce = self.gas_nonce().await?;
                self.decision.before_send().await?;
                let sent = module.start(self.account, signature).nonce(nonce).send().await?;
                Some(done("owner recover --start", &self.mined(sent, nonce).await?)?)
            }
        };
        Ok(Started { tx, validator, data, delay: state.delay })
    }

    /// `owner status`' lines on the delay of the key at `validator`.
    pub(crate) async fn recovery_lines(&self, validator: Address) -> Result<Vec<String>> {
        let Some(state) = self.recovery_state(validator).await? else {
            return Ok(vec!["recovery delay: none: the key can take the account over at once".into()]);
        };
        let (from, until) = (utc(state.ready_at), utc(state.expires_at));
        let start = match state.stage(self.chain_time().await?) {
            Stage::None => "none on record".to_string(),
            Stage::Expired => format!("one expired at {until}, unused"),
            Stage::Waiting | Stage::Due => format!(
                "STARTED: the recovery key can take the account over from {from} until {until}\n                \
                 if this is not yours, {}",
                self.ends_a_start(validator)
            ),
        };
        Ok(vec![format!("recovery delay: {}", span_text(state.delay)), format!("recovery start: {start}")])
    }

    /// What ends a recovery on record at `validator` that is not the
    /// owner's. The owner's commands on a recovery key work on the current
    /// validators; an earlier one is taken off the account (#821).
    fn ends_a_start(&self, validator: Address) -> String {
        if self.earlier_recovery_validators().contains(&validator) {
            format!(
                "`owner remove-recovery --earlier {validator}`, signed by the owner key, ends it, after `owner add-recovery` with \
                 another key where no current validator holds one"
            )
        } else {
            "`owner replace-recovery` with another key, signed by the owner key, ends it".to_string()
        }
    }

    /// `agent-signer health`: what the chain says of the account's keys and
    /// of the agent's mandate, against what is expected, and whether a
    /// recovery is on its way. It opens no key and signs nothing, so it can
    /// run on a timer on the agent's machine. Answers with the text and the
    /// number of its lines that need the owner.
    pub async fn health_text(&self, owner: Option<&str>, recovery: Option<&str>, from_block: Option<u64>) -> Result<(String, usize)> {
        let now = self.chain_time().await?;
        let mut r = Report { text: String::new(), findings: 0 };
        writeln!(r.text, "account {} at {}, by the chain's clock", self.account, utc(now))?;

        // the root: whose it is
        let root = IKernel::new(self.account, self.provider.clone()).rootValidator().call().await?;
        let validator = Address::from_slice(&root[1..21]);
        // the hybrid experiment's validators the config names, the owner's pair and the recovery's: a regular build knows none
        #[cfg(feature = "hybrid-experimental")]
        let (owner_pair, recovery_pair) = (self.cfg.hybrid_validator(&self.dep)?, self.cfg.hybrid_recovery_validator(&self.dep)?);
        #[cfg(not(feature = "hybrid-experimental"))]
        let (owner_pair, recovery_pair): (Option<Address>, Option<Address>) = (None, None);
        let recovery_validators: Vec<Address> = [self.dep.p256_recovery_validator, self.dep.timelocked_recovery_validator, recovery_pair]
            .into_iter()
            .flatten()
            .chain(self.earlier_recovery_validators())
            .collect();
        // of a pair, its P-256 half
        let fingerprint_at = async |v: Address| -> Result<String> {
            #[cfg(feature = "hybrid-experimental")]
            if [owner_pair, recovery_pair].contains(&Some(v)) {
                let k = crate::abi::IHybridValidatorView::new(v, self.provider.clone()).keys(self.account).call().await?;
                return Ok(fingerprint(&hw_signer::PublicKey { x: k.x.0, y: k.y.0 }));
            }
            let k = IP256ValidatorView::new(v, self.provider.clone()).publicKeys(self.account).call().await?;
            Ok(fingerprint(&hw_signer::PublicKey { x: k.x.0, y: k.y.0 }))
        };
        if root[0] == 0x01 && recovery_validators.contains(&validator) {
            r.alarm("owner", &format!("the recovery key {} is the account's root: it has taken the account over", fingerprint_at(validator).await?));
        } else if root[0] == 0x01 && self.known_validators().into_iter().chain(owner_pair).any(|v| v == validator) {
            let expected = owner.map(str::to_string).or_else(|| public_half(&self.cfg.owner).map(|k| fingerprint(&k)));
            r.key("owner", &fingerprint_at(validator).await?, expected.as_deref(), "--owner-key");
            if owner_pair == Some(validator) {
                r.note("owner", PAIR);
            }
        } else {
            r.alarm("owner", &format!("the account's root is {validator} (type 0x{:02x}), not one of this repository's P-256 validators", root[0]));
        }

        // the recovery key: which, how long it waits, and whether it has started
        let mut on = self.recovery_installed().await?;
        if let Some(pair) = recovery_pair {
            if self.is_installed(pair).await? {
                on.push(pair);
            }
        }
        // an earlier validator that still holds a key of the account: a recovery runs from it while no current one does (#812)
        let mut earlier_on = Vec::new();
        for v in self.earlier_recovery_validators() {
            if self.is_installed(v).await? {
                earlier_on.push(v);
            }
        }
        if on.is_empty() && earlier_on.is_empty() {
            let says = "none installed: losing the owner key loses the account";
            if self.cfg.recovery.is_some() || recovery.is_some() { r.alarm("recovery", says) } else { r.note("recovery", says) }
        }
        let mut longest = 0;
        // A validator that holds a key is read in full, a current one and an earlier one alike
        // (#821): which key, how long it waits, whether a recovery has started there
        let held = on.iter().map(|v| (*v, false)).chain(earlier_on.iter().map(|v| (*v, true)));
        for (v, is_earlier) in held {
            // of an earlier one, first which it is: the lines after are its own
            if is_earlier && on.is_empty() {
                r.alarm(
                    "recovery",
                    &format!(
                        "the key is on an earlier recovery validator, {v}, and no current one holds a key: a recovery runs from there. \
                         `owner add-recovery` puts the key on the current one, then `owner remove-recovery --earlier {v}`"
                    ),
                );
            } else if is_earlier {
                r.alarm("recovery", &format!("an earlier recovery validator, {v}, still holds a key of this account: `owner remove-recovery --earlier {v}`"));
            }
            // one that holds a key and can sign nothing is no recovery key (#818)
            if let Some(why) = self.recovery_cannot_sign(v).await? {
                let then = if is_earlier { "" } else { ". `owner replace-recovery` installs the key afresh" };
                r.alarm("recovery", &format!("the key at {v} can sign no recovery: {why}{then}"));
            }
            let expected = recovery.map(str::to_string).or_else(|| self.cfg.recovery.as_ref().and_then(public_half).map(|k| fingerprint(&k)));
            r.key("recovery", &fingerprint_at(v).await?, expected.as_deref(), "--recovery-key");
            if recovery_pair == Some(v) {
                r.note("recovery", PAIR);
            }
            let state = self.recovery_state(v).await?;
            let (waits, stated) = (state.map(|s| s.delay), self.cfg.recovery_delay.and_then(|_| self.cfg.recovery_delay().ok()));
            if stated.is_some_and(|d| d != waits) {
                let text = |d: Option<u64>| d.map_or("none".to_string(), span_text);
                r.alarm("recovery", &format!("the delay is {}, and the config's `recoveryDelay` is {}", text(waits), text(stated.flatten())));
            }
            let Some(state) = state else {
                r.note("recovery", "no delay: the key can take the account over at once, and nothing would show it before");
                continue;
            };
            longest = longest.max(state.delay);
            // AK8-17, #584: a delay the CLI installs nowhere but on a test network is named where it stands already
            if short_where_value_is(self.dep.chain_id, state.delay) {
                r.alarm(
                    "recovery",
                    &format!(
                        "the delay is {}: little time to see a recovery that is not yours, and to stop it. A day or more is for an account \
                         that holds value: `owner replace-recovery` with a `recoveryDelay` of {SHORT_RECOVERY_DELAY} or more",
                        span_text(state.delay)
                    ),
                );
            }
            let (from, until) = (utc(state.ready_at), utc(state.expires_at));
            match state.stage(now) {
                Stage::None => r.ok("recovery", &format!("no recovery on record; one waits {}", span_text(state.delay))),
                Stage::Expired => r.note("recovery", &format!("a recovery was started and expired unused at {until}: was it yours?")),
                Stage::Waiting | Stage::Due => r.alarm(
                    "recovery",
                    &format!(
                        "STARTED: the recovery key can take the account over from {from} until {until}. If this is not yours, {}",
                        self.ends_a_start(v)
                    ),
                ),
            }
        }

        // the mandate: as the config says, and for how long
        let (mut text, differ) = self.permission_text(true).await?;
        // The comparison above asks the chain for each entry the config names, and the chain keeps no
        // list of the others: what it holds beyond the config is in the transaction that installed
        // the permission, each entry of it read back (AK8-05). Read where the config's own entries
        // hold: a mandate that differs is said already. Where that transaction cannot be read the
        // check is not made, and nothing here says "ok" of half of it
        let beyond = if differ == 0 {
            let (installed, beyond) = self.installed_text(from_block).await.context(
                "`health` reads the transaction that installed the permission, to say that the chain holds no entry beyond the config's, \
                 and could not",
            )?;
            text.push_str(&installed);
            beyond
        } else {
            0
        };
        match (differ, beyond) {
            (0, 0) => r.ok("mandate", "installed, with the agent key and the terms the config says, and no entry beyond them"),
            (0, _) => r.alarm(
                "mandate",
                &format!("{beyond} entr(ies) of its install that the config does not say or the chain does not hold (`permission show --installed`):"),
            ),
            _ => r.alarm("mandate", &format!("{differ} line(s) where the chain is not as the config says (`permission show`):")),
        }
        for line in text.lines().filter(|l| ["DIFF", "PAUSE", "on chain:", "  WITHDRAWN"].iter().any(|m| l.starts_with(m))) {
            writeln!(r.text, "                   {}", line.trim())?;
        }
        if text.lines().any(|l| l.starts_with("  WITHDRAWN")) {
            r.alarm("mandate", "a module of it is withdrawn: `permission rotate` moves the mandate off it");
        }
        // a pause is the owner's or the guardian's, and not a difference from the config: said, since the agent is refused there
        let paused = text.lines().filter(|l| l.starts_with("PAUSE")).count();
        if paused != 0 {
            r.alarm("mandate", &format!("{paused} module(s) of it paused: the agent's calls there are refused until `permission pause --lift`"));
        }
        // the allowances the mandate comes with (AK8-13): one the account lacks stops the agent at
        // that venue or with that paymaster, and only the owner gives it. An account created with
        // its mandate starts so, and one whose budget is used up comes to it. Asked where the
        // mandate is on chain as the config says: a mandate that is revoked or differs is said
        // above, and its allowances are to be none
        if differ == 0 {
            let (owed, with) = self.allowances_owed().await?;
            for line in &owed {
                r.alarm("allowance", &format!("{line}. The agent is refused there until the owner gives it: `permission allowance`"));
            }
            if owed.is_empty() && with != 0 {
                r.ok("allowance", &format!("{with} given: each venue's spender and each paymaster that bills a token may take some of its token"));
            }
        }
        let (after, until) = (self.cfg.policy.valid_after, self.cfg.policy.valid_until);
        match until.checked_sub(now) {
            None | Some(0) => r.alarm("mandate", &format!("ended at {}", utc(until))),
            Some(_) if now < after => r.note("mandate", &format!("begins at {} and ends at {}", utc(after), utc(until))),
            Some(left) if left < longest => r.note(
                "mandate",
                &format!("ends at {}, sooner than a recovery started now could take effect: the agent would stop during one", utc(until)),
            ),
            Some(_) => r.ok("mandate", &format!("ends at {}", utc(until))),
        }
        Ok((r.text, r.findings))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_start_is_waiting_then_due_then_expired() {
        let none = RecoveryState { delay: 600, ready_at: 0, expires_at: 0 };
        assert_eq!(none.stage(1), Stage::None);
        let state = RecoveryState { delay: 600, ready_at: 1_000, expires_at: 2_000 };
        for (now, stage) in [(999, Stage::Waiting), (1_000, Stage::Due), (2_000, Stage::Due), (2_001, Stage::Expired)] {
            assert_eq!(state.stage(now), stage, "{now}");
        }
    }
}
