//! The recovery key behind a delay on the phone (#557). The owner who
//! installs one is told how long a recovery waits, and for a key that waits
//! for nothing, that it takes over at once. Install data the validator would
//! not take, and data of the other validator, is refused. The recovery
//! validator with a delay holds a key of the account like any other: no
//! mandate may name it as a target.

use std::collections::BTreeMap;

use alloy_primitives::{address, Address, Bytes, FixedBytes, U256};
use hw_signer::PublicKey;
use owner_core::facts::of_file;
use owner_core::fingerprint::fingerprint;
use owner_core::kernel::{self, recovery_install_data, PolicyParams};
use owner_core::request::{commitment, SignRequest};
use owner_core::review::{open_request, span_text, EnrolledAccount, Facts, Review, Verdict, SHORT_RECOVERY_DELAY};
use owner_core::user_op::PackedUserOp;

const ENTRY: Address = address!("0000000071727De22E5E9d8BAf0edAc6f37da032");
const ACCOUNT: Address = address!("D62Dd4afD4e77cDFA6f8eaD1D2655745cF5af628");
const VALIDATOR: Address = address!("2000000000000000000000000000000000000002");
const AT_ONCE: Address = address!("3000000000000000000000000000000000000003");
const DELAYED: Address = address!("3d0000000000000000000000000000000000003d");
const EARLIER: Address = address!("3e0000000000000000000000000000000000003e");
const POLICY: Address = address!("4000000000000000000000000000000000000004");
const SIGNER: Address = address!("5000000000000000000000000000000000000005");
const NOW: u64 = 1_800_000_000;

fn key(n: u8) -> PublicKey {
    let sk = p256::ecdsa::SigningKey::from_bytes(&[n; 32].into()).unwrap();
    let p = sk.verifying_key().to_sec1_point(false);
    PublicKey { x: p.x().unwrap().as_slice().try_into().unwrap(), y: p.y().unwrap().as_slice().try_into().unwrap() }
}

/// What a build knows from a deployments file that names both validators.
fn facts() -> Facts {
    let file = format!(
        r#"{{"entryPoint": "{ENTRY}", "p256Validator": "{VALIDATOR}", "p256RecoveryValidator": "{AT_ONCE}",
            "timelockedP256RecoveryValidator": "{DELAYED}", "timelockedP256RecoveryValidatorV1": "{EARLIER}",
            "agentPolicy": "{POLICY}", "p256Signer": "{SIGNER}"}}"#
    );
    of_file(&file, 31337)
}

fn open(call_data: Bytes) -> Review {
    let op = PackedUserOp {
        sender: ACCOUNT,
        nonce: U256::from(7),
        init_code: Bytes::new(),
        call_data,
        account_gas_limits: kernel::pack_gas(300_000, 150_000),
        pre_verification_gas: U256::from(60_000),
        gas_fees: kernel::pack_gas(1, 1),
        paymaster_and_data: Bytes::new(),
    };
    let bytes = SignRequest::new(&op, ENTRY, 31337, NOW + 120, None, BTreeMap::new(), None).to_bytes();
    let mut enrolled = EnrolledAccount::new(31337, ENTRY, ACCOUNT);
    enrolled.validator = Some(VALIDATOR);
    open_request(&bytes, &commitment(&bytes), NOW, &[enrolled], &facts())
}

fn add(validator: Address, data: Bytes) -> Review {
    open(kernel::add_recovery_calldata(ACCOUNT, validator, data, 2))
}

fn refused(r: &Review, why: &str) {
    assert!(matches!(&r.verdict, Verdict::Refuse(m) if m.contains(why)), "{why}: {:?}", r.verdict);
}

#[test]
fn a_recovery_key_is_shown_with_its_delay_or_without_one() {
    let r = add(DELAYED, recovery_install_data(&key(4), Some(3 * 86_400)));
    let t = r.text();
    assert_eq!(r.verdict, Verdict::Sign, "{t}");
    assert!(r.needs_second_confirmation());
    let row = format!("! Install a recovery key: {} — it will be able to take over this account 3 days after a start that is seen on chain", fingerprint(&key(4)));
    assert!(t.contains(&row), "{t}");
    assert!(t.contains("TimelockedP256RecoveryValidator") && !t.contains("at once"), "{t}");

    let t = add(AT_ONCE, recovery_install_data(&key(4), None)).text();
    assert!(t.contains("take over this account at once, with no delay"), "{t}");
}

/// AK8-17: a validator deployed for a test network takes a delay from ten
/// minutes, which a test needs (#588).
/// Under one day the review says what the number means in a bold row of its
/// own, on every network; from one day on, and for a key without a delay
/// (whose own row says "at once"), there is no such row.
#[test]
fn a_delay_under_one_day_gets_a_row_of_its_own() {
    for (seconds, span) in [(600, "10 minutes"), (3_600, "1 hour"), (86_399, "86399 seconds")] {
        let r = add(DELAYED, recovery_install_data(&key(4), Some(seconds)));
        let t = r.text();
        assert_eq!(r.verdict, Verdict::Sign, "{t}");
        assert!(r.needs_second_confirmation());
        let row = format!("! Short recovery delay: {span} is little time to see a recovery that is not yours, and to stop it");
        assert!(t.contains(&row), "{seconds}: {t}");
        assert!(t.contains(&format!("take over this account {span} after a start")), "{t}");
    }
    for seconds in [86_400, 86_401, 3 * 86_400, 2_592_000] {
        let t = add(DELAYED, recovery_install_data(&key(4), Some(seconds))).text();
        assert!(!t.contains("Short recovery delay"), "{seconds}: {t}");
    }
    let t = add(AT_ONCE, recovery_install_data(&key(4), None)).text();
    assert!(!t.contains("Short recovery delay") && t.contains("at once, with no delay"), "{t}");
    // a replacement is an install too
    let t = open(kernel::replace_recovery_calldata(ACCOUNT, &[AT_ONCE], DELAYED, recovery_install_data(&key(4), Some(600)), 3)).text();
    assert!(t.contains("! Short recovery delay: 10 minutes"), "{t}");
    assert_eq!(SHORT_RECOVERY_DELAY, 86_400);
}

/// `owner replace-recovery` from the one to the other: the old key goes with
/// its grant, the new one comes, each said as that.
#[test]
fn a_move_from_one_validator_to_the_other_is_read_whole() {
    let r = open(kernel::replace_recovery_calldata(ACCOUNT, &[AT_ONCE], DELAYED, recovery_install_data(&key(4), Some(600)), 3));
    let t = r.text();
    assert_eq!(r.verdict, Verdict::Sign, "{t}");
    assert!(t.contains("Forbid") && t.contains(&format!("! Remove the recovery key: {AT_ONCE} — P256RecoveryValidator")), "{t}");
    assert!(t.contains("take over this account 10 minutes after a start") && t.contains("Call 4 of 4"), "{t}");
    // on the same validator the grant is not withdrawn, since it comes back
    let r = open(kernel::replace_recovery_calldata(ACCOUNT, &[DELAYED], DELAYED, recovery_install_data(&key(5), Some(86_400)), 3));
    let t = r.text();
    assert_eq!(r.verdict, Verdict::Sign, "{t}");
    assert!(!t.contains("Forbid") && t.contains("1 day after a start") && t.contains("Call 3 of 3"), "{t}");
}

/// What the validator refuses, the phone does not sign: a delay out of its
/// bounds, no delay, more than a delay, and a delay the other one ignores.
#[test]
fn install_data_the_validator_would_not_take_is_refused() {
    for seconds in [0, 599, 2_592_001, u64::MAX] {
        refused(&add(DELAYED, recovery_install_data(&key(4), Some(seconds))), "delay is not between 10 minutes and 30 days");
    }
    for seconds in [600, 2_592_000] {
        assert_eq!(add(DELAYED, recovery_install_data(&key(4), Some(seconds))).verdict, Verdict::Sign);
    }
    let with = |tail: &[u8]| Bytes::from([recovery_install_data(&key(4), None).as_ref(), tail].concat());
    refused(&add(DELAYED, with(&[])), "delay is not between");
    refused(&add(DELAYED, with(&[0u8; 31])), "delay is not between");
    // past 64 bits, with bits that would read as three days if they were cut
    let mut wide = [0u8; 32];
    wide[0] = 1;
    wide[24..].copy_from_slice(&(3 * 86_400u64).to_be_bytes());
    refused(&add(DELAYED, with(&wide)), "delay is not between");
    let more = [U256::from(86_400).to_be_bytes::<32>().as_slice(), &[0]].concat();
    refused(&add(DELAYED, with(&more)), "delay is not between");
    refused(&add(DELAYED, Bytes::from(vec![0u8; 96])), "not a P-256 key");
    refused(&add(DELAYED, Bytes::from(vec![4u8; 10])), "not a P-256 key");
    // the validator that waits for nothing takes the key and nothing more
    refused(&add(AT_ONCE, recovery_install_data(&key(4), Some(86_400))), "not a P-256 key");
}

/// Current or superseded, it holds a key of the account: no mandate names it.
#[test]
fn no_mandate_names_the_validator_as_a_target() {
    for target in [DELAYED, EARLIER] {
        let params = PolicyParams {
            targets: vec![target],
            selectors: vec![FixedBytes::from([1, 2, 3, 4])],
            max_value_per_op: 0,
            budget: 0,
            valid_until: NOW + 86_400,
            tokens: vec![],
            valid_after: 0,
            payees: vec![],
        };
        let data = kernel::permission_data(POLICY, &params, SIGNER, &key(2));
        let id = FixedBytes::from([1, 2, 3, 4]);
        let install = kernel::execute_batch_calldata(vec![
            (ACCOUNT, U256::ZERO, kernel::install_permission_calldata(id, data, 1)),
            (ACCOUNT, U256::ZERO, kernel::grant_execute_calldata(id)),
        ]);
        refused(&open(install), "a module that holds a key of this account");
    }
}

#[test]
fn a_span_reads_in_its_largest_whole_unit() {
    for (seconds, text) in
        [(0, "0 seconds"), (1, "1 second"), (600, "10 minutes"), (601, "601 seconds"), (3_600, "1 hour"), (129_600, "36 hours"), (86_400, "1 day"), (2_592_000, "30 days")]
    {
        assert_eq!(span_text(seconds), text);
    }
}
