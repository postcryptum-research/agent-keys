//! The phone's review of a mandate for work paid through a job escrow of
//! ERC-8183 (`JobEscrowDecoder`): who may be hired and who judges the work,
//! each in bold; how long a job may run; what is charged; and that a job
//! already paid into the escrow goes on when the mandate ends. Refused: a
//! token the mandate does not limit or limits with a payee list, an
//! allowance to the escrow beside the mandate, the escrow as a target of the
//! agent, and a config the decoder's `checkConfig` refuses as far as bytes
//! show.

use std::collections::BTreeMap;

use alloy_primitives::{address, keccak256, Address, Bytes, FixedBytes, B256, U256};
use alloy_sol_types::SolValue;
use hw_signer::PublicKey;
use owner_core::kernel::{self, job_escrow_config, PolicyParams, Trading};
use owner_core::request::{commitment, SignRequest};
use owner_core::review::{job_terms, open_request, EnrolledAccount, Facts, Review, Token, Venue, VenueKind, Verdict};
use owner_core::user_op::PackedUserOp;

const ENTRY: Address = address!("0000000071727De22E5E9d8BAf0edAc6f37da032");
const ACCOUNT: Address = address!("D62Dd4afD4e77cDFA6f8eaD1D2655745cF5af628");
const VALIDATOR: Address = address!("2000000000000000000000000000000000000002");
const POLICY: Address = address!("4000000000000000000000000000000000000004");
const SIGNER: Address = address!("5000000000000000000000000000000000000005");
const USD: Address = address!("7000000000000000000000000000000000000007");
const OTHER_USD: Address = address!("7100000000000000000000000000000000000071");
const DECODER: Address = address!("9000000000000000000000000000000000000009");
const ESCROW: Address = address!("0747EEf0706327138c69792bF28Cd525089e4583");
const WRITER: Address = address!("52370eE170c0E2767B32687166791973a0dE7966");
const PAINTER: Address = address!("52370eE170c0E2767B32687166791973A0de7967");
const JUDGE: Address = address!("1d9e00000000000000000000000000000000001D");
const CODE: B256 = B256::repeat_byte(0xc6);
const NOW: u64 = 1_800_000_000;
const WEEK: u32 = 604_800;
const ORDER_REGISTER: [u8; 4] = [0x27, 0xdd, 0xae, 0x76];
const VENUE_RECLAIM: [u8; 4] = [0x92, 0x78, 0xfc, 0xc9];
const APPROVE: [u8; 4] = [0x09, 0x5e, 0xa7, 0xb3];
const JOBS: VenueKind = VenueKind::JobEscrow { paid_in: USD };

fn key(n: u8) -> PublicKey {
    let sk = p256::ecdsa::SigningKey::from_bytes(&[n; 32].into()).unwrap();
    let p = sk.verifying_key().to_sec1_point(false);
    PublicKey { x: p.x().unwrap().as_slice().try_into().unwrap(), y: p.y().unwrap().as_slice().try_into().unwrap() }
}

/// A build that knows the policy, two tokens and the decoder at its escrow, paid in the first token.
fn facts() -> Facts {
    let mut names = BTreeMap::new();
    names.insert(VALIDATOR, "P256Validator".to_string());
    names.insert(POLICY, "AgentPolicy".to_string());
    names.insert(SIGNER, "P256Signer".to_string());
    names.insert(USD, "USDC".to_string());
    names.insert(ESCROW, "job escrow contract".to_string());
    let mut f = Facts {
        names,
        validator_modules: vec![VALIDATOR],
        policy_modules: vec![POLICY],
        payee_policy_modules: vec![POLICY],
        signer_modules: vec![SIGNER],
        trading_policy_modules: vec![POLICY],
        ..Facts::default()
    };
    for token in [USD, OTHER_USD] {
        f.tokens.insert(token, Token { symbol: "USDC".into(), decimals: 6, domain: B256::repeat_byte(9) });
    }
    f.venues.insert(DECODER, Venue { name: "job escrow".into(), kind: JOBS, code_hash: CODE, place: ESCROW, spender: ESCROW });
    f
}

/// Two who may be hired, one who judges, a week at most.
fn config() -> Bytes {
    job_escrow_config(WEEK, &[WRITER, PAINTER], &[JUDGE])
}

/// 5 USDC an operation, 50 a period; the agent may approve the token, for the operation that pays a job.
fn params() -> PolicyParams {
    PolicyParams {
        targets: vec![POLICY, USD],
        selectors: vec![FixedBytes::from(ORDER_REGISTER), FixedBytes::from(APPROVE)],
        max_value_per_op: 0,
        budget: 10u128.pow(16),
        valid_until: NOW + 30 * 86_400,
        tokens: vec![(USD, 5_000_000, 50_000_000, B256::ZERO)],
        valid_after: 0,
        payees: vec![],
    }
}

fn approve(token: Address, spender: Address, amount: u64) -> (Address, U256, Bytes) {
    (token, U256::ZERO, [&APPROVE[..], &(spender, U256::from(amount)).abi_encode()].concat().into())
}

/// The owner's operation of these calls, on a phone that has the account.
fn open_calls(calls: Vec<(Address, U256, Bytes)>, sent: Vec<Bytes>, f: &Facts) -> Review {
    let op = PackedUserOp {
        sender: ACCOUNT,
        nonce: U256::from(7),
        init_code: Bytes::new(),
        call_data: kernel::execute_batch_calldata(calls),
        account_gas_limits: kernel::pack_gas(300_000, 150_000),
        pre_verification_gas: U256::from(60_000),
        gas_fees: kernel::pack_gas(1, 1),
        paymaster_and_data: Bytes::new(),
    };
    let bytes = SignRequest::new(&op, ENTRY, 31337, NOW + 120, None, BTreeMap::new(), None).with_venue_configs(sent).to_bytes();
    let mut enrolled = EnrolledAccount::new(31337, ENTRY, ACCOUNT);
    enrolled.validator = Some(VALIDATOR);
    open_request(&bytes, &commitment(&bytes), NOW, &[enrolled], f)
}

/// The operation that installs the mandate with `config` pinned, and `more` calls after it.
fn open_with(p: &PolicyParams, code: B256, config: &Bytes, more: Vec<(Address, U256, Bytes)>) -> Review {
    let perm = FixedBytes::from([0x6a, 0x6f, 0x62, 0x31]);
    let trading = Trading { period: 86_400, venues: vec![(DECODER, code, keccak256(config))], ids: vec![] };
    let pdata = kernel::permission_data_with_trading(POLICY, p, &trading, SIGNER, &key(2));
    let mut calls = vec![
        (ACCOUNT, U256::ZERO, kernel::install_permission_calldata(perm, pdata, 1)),
        (ACCOUNT, U256::ZERO, kernel::grant_execute_calldata(perm)),
    ];
    calls.extend(more);
    open_calls(calls, vec![config.clone()], &facts())
}

fn open(config: Bytes) -> Review {
    open_with(&params(), CODE, &config, vec![])
}

fn refused(r: &Review, why: &str) {
    assert!(matches!(&r.verdict, Verdict::Refuse(m) if m.contains(why)), "{why}: {:?}", r.verdict);
}

/// Everyone who may be hired and everyone who judges by address and in bold,
/// the budget a job can take, the longest life, the charge, and what a
/// revocation does not reach, in bold and as a warning.
#[test]
fn a_mandate_for_jobs_is_shown_with_everyone_it_pays_or_trusts() {
    let r = open(config());
    let t = r.text();
    let Verdict::SignWithWarnings(warnings) = &r.verdict else { panic!("{:?}\n{t}", r.verdict) };
    let line = |l: String| assert!(t.lines().any(|x| x.trim() == l), "{l}\n{t}");
    line(format!("Jobs at: job escrow (decoder {} verified in this build)", DECODER.to_checksum(None)));
    for who in [WRITER, PAINTER] {
        line(format!("! May hire: {}: a job the agent opens under this mandate can name it, and pay it up to the whole budget, 50 USDC", who.to_checksum(None)));
    }
    line(format!("! Judges the work: {}: a job opened under this mandate is paid on its word, or the money comes back", JUDGE.to_checksum(None)));
    line("A job ends: at most 7 days after it is opened; the money of a job nobody judged comes back after its end, when anyone asks the escrow for it".into());
    line(format!(
        "A job is charged: its price in {} — USDC (verified in this build), when the agent pays it into the escrow; the charge is not given back, also when the money comes back: a budget is whole again when it renews, and a total counts it for good",
        USD.to_checksum(None)
    ));
    line("What is asked: the agent writes what a job asks for, and nothing here reads it: a provider above can be paid for a job that asks for nothing".into());
    line("Earlier jobs: a job opened before, by you or under another mandate, can be paid under this one until it ends, whoever it names".into());
    line(format!(
        "Your allowance: none is needed: leave none to {} — job escrow contract (verified in this build), the agent approves each job's price itself",
        ESCROW.to_checksum(None)
    ));
    line(format!(
        "! Money in escrow: is held by {} — job escrow contract (verified in this build), whose administrator can replace its rules. Revoking or pausing this mandate stops the next job, not one already paid in",
        ESCROW.to_checksum(None)
    ));
    assert_eq!(warnings, &["a job paid into job escrow goes on even if this mandate is revoked or paused".to_string()]);
    // sixteen of each are all shown
    let many: Vec<Address> = (1..=16u8).map(Address::repeat_byte).collect();
    let judges: Vec<Address> = (0x81..=0x90u8).map(Address::repeat_byte).collect();
    let t = open(job_escrow_config(301, &many, &judges)).text();
    for (who, label) in many.iter().map(|a| (a, "May hire")).chain(judges.iter().map(|a| (a, "Judges the work"))) {
        assert!(t.contains(&format!("! {label}: {}: ", who.to_checksum(None))), "{label} {who}\n{t}");
    }
    assert!(t.contains("A job ends: at most 301 seconds after it is opened"), "{t}");
}

/// A mandate that lets the agent ask for a refund through the policy gives
/// the charge back, so the same budget can be paid again: the row says so.
/// The same function of any other contract gives nothing back.
#[test]
fn a_refund_the_policy_measures_is_said_to_return() {
    let with = |target: Address| {
        let mut p = params();
        p.targets.push(target);
        p.selectors.push(FixedBytes::from(VENUE_RECLAIM));
        open_with(&p, CODE, &config(), vec![])
    };
    let r = with(POLICY);
    let t = r.text();
    assert!(matches!(r.verdict, Verdict::SignWithWarnings(_)), "{:?}", r.verdict);
    assert!(t.contains("venueReclaim (0x9278fcc9)"), "{t}");
    assert!(
        t.contains("when the agent pays it into the escrow; when a job nobody judged has ended and the agent asks for its money, what comes back can be spent again; any other charge is not given back: a budget is whole again when it renews, and a total counts it for good"),
        "{t}"
    );
    assert!(with(WRITER).text().contains("the charge is not given back, also when the money comes back"));
}

/// The token is the decoder's own, not one the config names: the mandate
/// must limit that one, and may not give it a payee list.
#[test]
fn the_token_jobs_are_paid_in_is_held_to_the_mandate() {
    // no limit at all, and another dollar's, which does not stand for it
    for tokens in [vec![], vec![(OTHER_USD, 5_000_000, 50_000_000, B256::ZERO)]] {
        let p = PolicyParams { targets: vec![POLICY], selectors: vec![FixedBytes::from(ORDER_REGISTER)], tokens, ..params() };
        refused(&open_with(&p, CODE, &config(), vec![]), "job escrow is paid in a token this mandate does not limit");
    }
    let mut p = params();
    p.payees = vec![(USD, vec![WRITER])];
    refused(&open_with(&p, CODE, &config(), vec![]), "job escrow is paid in a token whose payees this mandate lists");
}

/// No job is paid from an allowance the owner left, and the escrow's
/// administrator could take it: the phone signs none beside the mandate, of
/// any token and whatever its size, and lets one be taken back. Without a mandate in the operation it is the
/// owner's own act, shown in bold with a warning.
#[test]
fn an_allowance_to_the_escrow_is_refused_beside_the_mandate() {
    for (token, amount) in [(USD, 1), (USD, 50_000_000), (USD, 50_000_001), (OTHER_USD, 1)] {
        let r = open_with(&params(), CODE, &config(), vec![approve(token, ESCROW, amount)]);
        refused(&r, "this operation installs a mandate for jobs, and gives an allowance of");
        refused(&r, "no job is paid from it");
    }
    // given and taken back in one operation is still given
    refused(&open_with(&params(), CODE, &config(), vec![approve(USD, ESCROW, 5), approve(USD, ESCROW, 0)]), "gives an allowance of");
    let r = open_with(&params(), CODE, &config(), vec![approve(USD, ESCROW, 0)]);
    assert!(matches!(&r.verdict, Verdict::SignWithWarnings(w) if w.len() == 1), "{:?}", r.verdict);

    // no mandate in the operation
    let r = open_calls(vec![approve(USD, ESCROW, 5_000_000)], vec![], &facts());
    let warned = |r: &Review| matches!(&r.verdict, Verdict::SignWithWarnings(w) if w.iter().any(|w| w.contains("no job is paid from it")));
    assert!(warned(&r) && r.text().contains("! ERC-20 approve: "), "{:?}\n{}", r.verdict, r.text());
    // to anyone else, or of nothing, there is no such warning
    for call in [approve(USD, WRITER, 5_000_000), approve(USD, ESCROW, 0)] {
        let r = open_calls(vec![call], vec![], &facts());
        assert!(!warned(&r) && !matches!(r.verdict, Verdict::Refuse(_)), "{:?}", r.verdict);
    }
}

/// The agent never calls the escrow or the decoder itself, under this
/// mandate or one without venues, and other code than the build knows at the
/// decoder's address is refused.
#[test]
fn the_escrow_is_no_target_and_the_decoder_is_the_builds() {
    for target in [ESCROW, DECODER] {
        let mut p = params();
        p.targets.push(target);
        p.selectors.push(FixedBytes::from([0xd2, 0xe1, 0x3f, 0x50]));
        refused(&open_with(&p, CODE, &config(), vec![]), "where it could hire anyone, with anyone to judge the work");
        let perm = FixedBytes::from([0x6a, 0x6f, 0x62, 0x31]);
        let none = Trading { period: 86_400, venues: vec![], ids: vec![] };
        let pdata = kernel::permission_data_with_trading(POLICY, &p, &none, SIGNER, &key(2));
        let calls = vec![(ACCOUNT, U256::ZERO, kernel::install_permission_calldata(perm, pdata, 1))];
        refused(&open_calls(calls, vec![], &facts()), "where it could hire anyone, with anyone to judge the work");
    }
    refused(&open_with(&params(), B256::repeat_byte(7), &config(), vec![]), "pins other code for job escrow");
}

/// The config's bytes as the decoder's `checkConfig` takes them: canonical,
/// more than five minutes, one to sixteen on each list, none zero and none
/// twice. An address on both lists passes, as there: the decoder refuses the
/// one job where it would judge its own work.
#[test]
fn a_config_the_decoder_refuses_is_refused() {
    let ok = job_terms(&config()).unwrap();
    assert_eq!((ok.max_life, ok.providers, ok.evaluators), (WEEK, vec![WRITER, PAINTER], vec![JUDGE]));
    let err = |c: Bytes| job_terms(&c).unwrap_err();
    assert!(err(job_escrow_config(300, &[WRITER], &[JUDGE])).contains("no more than five minutes"));
    assert!(job_terms(&job_escrow_config(301, &[WRITER], &[JUDGE])).is_ok());
    assert!(job_terms(&job_escrow_config(u32::MAX, &[WRITER], &[JUDGE])).is_ok());
    assert!(job_terms(&job_escrow_config(WEEK, &[WRITER, JUDGE], &[JUDGE, WRITER])).is_ok());
    let many: Vec<Address> = (1..=17u8).map(Address::repeat_byte).collect();
    let one = [JUDGE];
    for (list, why) in [
        (vec![], "lists no {} or more than sixteen"),
        (many.clone(), "lists no {} or more than sixteen"),
        (vec![WRITER, Address::ZERO], "lists the zero address as {}"),
        (vec![WRITER, PAINTER, WRITER], "lists one {} twice"),
    ] {
        assert!(err(job_escrow_config(WEEK, &list, &one)).contains(&why.replace("{}", "provider")), "{list:?}");
        assert!(err(job_escrow_config(WEEK, &one, &list)).contains(&why.replace("{}", "evaluator")), "{list:?}");
    }
    assert!(job_terms(&job_escrow_config(WEEK, &many[..16], &many[1..])).is_ok(), "sixteen of each pass");
    // no byte more, none less, and no other word for the same terms
    let bytes = config().to_vec();
    let mut longer = bytes.clone();
    longer.extend([0; 32]);
    assert!(job_terms(&longer).is_err() && job_terms(&bytes[..bytes.len() - 32]).is_err());
    for i in 0..bytes.len() {
        let mut other = bytes.clone();
        other[i] ^= 1;
        if let Ok(read) = job_terms(&other) {
            assert_eq!(job_escrow_config(read.max_life, &read.providers, &read.evaluators).to_vec(), other, "byte {i}");
            assert!((read.max_life, read.providers, read.evaluators) != (WEEK, vec![WRITER, PAINTER], vec![JUDGE]), "byte {i} changed and not the terms");
        }
    }
    // and on the screen: the review refuses what the reader refuses
    refused(&open(job_escrow_config(300, &[WRITER], &[JUDGE])), "the config for job escrow gives a job no more than five minutes");
}
