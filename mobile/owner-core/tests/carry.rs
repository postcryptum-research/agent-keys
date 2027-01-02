//! The phone's review of a mandate that continues an ended installation
//! (#287): the eighteen-word install form, read as the policy installs it.
//! The review shows the predecessor, refuses a form the policy module is not
//! known to take, a predecessor this build does not know as a policy that
//! answers for its counts, and words out of their widths, as the policy does.

use std::collections::BTreeMap;

use alloy_primitives::{address, Address, Bytes, FixedBytes, B256, U256};
use alloy_sol_types::SolValue;
use hw_signer::PublicKey;
use owner_core::kernel::{self, Carry, PolicyParams, Trading};
use owner_core::request::{commitment, SignRequest};
use owner_core::review::{mandate_terms, open_request, EnrolledAccount, Facts, MandatePlace, Review, Verdict};
use owner_core::user_op::PackedUserOp;

const ENTRY: Address = address!("0000000071727De22E5E9d8BAf0edAc6f37da032");
const ACCOUNT: Address = address!("D62Dd4afD4e77cDFA6f8eaD1D2655745cF5af628");
const COUNTER: Address = address!("1000000000000000000000000000000000000001");
const VALIDATOR: Address = address!("2000000000000000000000000000000000000002");
const POLICY: Address = address!("4000000000000000000000000000000000000004");
const SIGNER: Address = address!("5000000000000000000000000000000000000005");
const EARLIER: Address = address!("6000000000000000000000000000000000000006");
const NOW: u64 = 1_800_000_000;
const OLD: [u8; 4] = [0x6f, 0x6c, 0x64, 0x31];
/// The code hash this build knows for `POLICY` as a predecessor
const KNOWN_CODE: B256 = B256::repeat_byte(0xc0);
const NEW: [u8; 4] = [0x6e, 0x65, 0x77, 0x31];

fn key(n: u8) -> PublicKey {
    let sk = p256::ecdsa::SigningKey::from_bytes(&[n; 32].into()).unwrap();
    let p = sk.verifying_key().to_sec1_point(false);
    PublicKey { x: p.x().unwrap().as_slice().try_into().unwrap(), y: p.y().unwrap().as_slice().try_into().unwrap() }
}

/// A build that knows `POLICY` as a policy taking every form, the carry included.
fn facts() -> Facts {
    let mut names = BTreeMap::new();
    names.insert(COUNTER, "demo counter".to_string());
    names.insert(VALIDATOR, "P256Validator".to_string());
    names.insert(POLICY, "AgentPolicy".to_string());
    names.insert(EARLIER, "AgentPolicy v1 (superseded)".to_string());
    names.insert(SIGNER, "P256Signer".to_string());
    Facts {
        names,
        demo_counter: Some(COUNTER),
        policy_modules: vec![POLICY],
        payee_policy_modules: vec![POLICY],
        signer_modules: vec![SIGNER],
        trading_policy_modules: vec![POLICY],
        id_policy_modules: vec![POLICY],
        shape_policy_modules: vec![POLICY],
        guardian_policy_modules: vec![POLICY],
        face_policy_modules: vec![POLICY],
        carry_policy_modules: BTreeMap::from([(POLICY, Some(KNOWN_CODE))]),
        ..Facts::default()
    }
}

fn params() -> PolicyParams {
    PolicyParams {
        targets: vec![COUNTER],
        selectors: vec![FixedBytes::from([0xd0, 0x9d, 0xe0, 0x8a])],
        max_value_per_op: 10u128.pow(15),
        budget: 10u128.pow(17),
        valid_until: NOW + 30 * 86_400,
        tokens: vec![],
        valid_after: 0,
        payees: vec![],
    }
}

fn carry_of(policy: Address) -> Carry {
    Carry { policy, code_hash: KNOWN_CODE, id: B256::right_padding_from(&OLD), epoch: 3 }
}

fn carrying(predecessor: &Carry) -> Bytes {
    let daily = Trading { period: 86_400, ..Trading::default() };
    kernel::permission_data_carrying(POLICY, &params(), &daily, &[], None, predecessor, SIGNER, &key(2))
}

/// The policy entry's init bytes, behind `flag(2) ‖ module(20)`.
fn policy_init(permission_data: &Bytes) -> Vec<u8> {
    let entries = Vec::<Bytes>::abi_decode(permission_data).unwrap();
    entries[0][22..].to_vec()
}

/// The owner's operation that installs `pdata` as permission `NEW`, as the phone opens it.
fn open_install(pdata: Bytes, f: &Facts) -> Review {
    let perm = FixedBytes::from(NEW);
    let op = PackedUserOp {
        sender: ACCOUNT,
        nonce: U256::from(7),
        init_code: Bytes::new(),
        call_data: kernel::execute_batch_calldata(vec![
            (ACCOUNT, U256::ZERO, kernel::install_permission_calldata(perm, pdata, 1)),
            (ACCOUNT, U256::ZERO, kernel::grant_execute_calldata(perm)),
        ]),
        account_gas_limits: kernel::pack_gas(300_000, 150_000),
        pre_verification_gas: U256::from(60_000),
        gas_fees: kernel::pack_gas(1, 1),
        paymaster_and_data: Bytes::new(),
    };
    let bytes = SignRequest::new(&op, ENTRY, 31337, NOW + 120, None, BTreeMap::new(), None).to_bytes();
    let mut enrolled = EnrolledAccount::new(31337, ENTRY, ACCOUNT);
    enrolled.validator = Some(VALIDATOR);
    open_request(&bytes, &commitment(&bytes), NOW, &[enrolled], f)
}

fn refused(r: &Review, why: &str) {
    assert!(matches!(&r.verdict, Verdict::Refuse(m) if m.contains(why)), "{why}: {:?}", r.verdict);
}

fn place(f: &Facts) -> MandatePlace {
    MandatePlace {
        account: ACCOUNT,
        entry_point: ENTRY,
        policy: POLICY,
        payees_enforced: true,
        trading_enforced: true,
        ids_enforced: true,
        shapes_enforced: true,
        face_enforced: true,
        carry_enforced: f.carry_policy_modules.contains_key(&POLICY),
    }
}

/// The form reads back as it was written: the mandate, its period, no face,
/// and the predecessor whole; then the screen names it.
#[test]
fn a_continued_mandate_is_shown_with_its_predecessor() {
    let predecessor = carry_of(POLICY);
    let pdata = carrying(&predecessor);
    let init = policy_init(&pdata);
    assert_eq!(U256::from_be_slice(&init[..32]), U256::from(18 * 32), "the eighteen-word form");
    let terms = mandate_terms(&init, &place(&facts()), &|a| a.to_string()).unwrap();
    assert_eq!(terms.carry, Some(predecessor));
    assert_eq!(terms.native_face, None);
    assert_eq!(terms.trading.map(|t| t.0), Some(86_400));
    assert_eq!(terms.allow, vec![(COUNTER, FixedBytes::from([0xd0, 0x9d, 0xe0, 0x8a]))]);

    let r = open_install(pdata, &facts());
    assert!(!matches!(r.verdict, Verdict::Refuse(_)), "{:?}", r.verdict);
    let t = r.text();
    assert!(
        t.contains(&format!(
            "Continues: permission 0x6f6c6431 on 0x4000000000000000000000000000000000000004 — AgentPolicy (verified in this build) (code hash {KNOWN_CODE}, the one this build knows), its installation 3, which must have ended"
        )),
        "{t}"
    );
    assert!(t.contains("Each count is cut to its budget here"), "{t}");
}

/// Whether the guardian and the pauses go on is the policy's doing (#846),
/// and the screen says which: they do where the policy being installed and
/// the one it continues both hold that code, and on any other pair the
/// mandate starts with neither. (House rule 2: a review that says "continue"
/// for a pair that does not carry them tells the owner of a brake that is
/// not there; one that says it for neither hides that a rotation lifts none.)
#[test]
fn the_screen_says_whether_the_guardian_and_the_pauses_continue() {
    let carried = "Guardian and pauses continue: this mandate starts with that installation's guardian, if it had one, and with each pause";
    let dropped = "Guardian and pauses: not continued by the policy: this mandate starts with no guardian and nothing paused";
    let mut f = facts();
    f.carry_policy_modules.insert(EARLIER, Some(KNOWN_CODE));
    // no policy of this build carries them: said so, on the same policy and from an earlier one
    for from in [POLICY, EARLIER] {
        let t = open_install(carrying(&carry_of(from)), &f).text();
        assert!(t.contains(dropped) && !t.contains(carried), "{from}: {t}");
    }
    // the policy being installed carries them, and the one it continues has no answer for them
    f.brake_policy_modules = vec![POLICY];
    let t = open_install(carrying(&carry_of(EARLIER)), &f).text();
    assert!(t.contains(dropped) && !t.contains(carried), "{t}");
    // on itself it does
    let t = open_install(carrying(&carry_of(POLICY)), &f).text();
    assert!(t.contains(carried) && !t.contains(dropped), "{t}");
    assert!(t.find("Continues").unwrap() < t.find("Guardian and pauses continue").unwrap(), "{t}");
    // and from another instance that answers for them; not the other way round
    f.brake_policy_modules = vec![POLICY, EARLIER];
    let t = open_install(carrying(&carry_of(EARLIER)), &f).text();
    assert!(t.contains(carried) && !t.contains(dropped), "{t}");
    f.brake_policy_modules = vec![EARLIER];
    let t = open_install(carrying(&carry_of(EARLIER)), &f).text();
    assert!(t.contains(dropped) && !t.contains(carried), "{t}");
    // a mandate that continues nothing has no such row
    let t = open_install(kernel::permission_data(POLICY, &params(), SIGNER, &key(2)), &f).text();
    assert!(!t.contains("Guardian and pauses"), "{t}");
}

/// With a face, as in the fourteen-word form: a limited token, read back.
#[test]
fn the_face_is_read_in_the_eighteen_word_form_too() {
    let usd = address!("7000000000000000000000000000000000000007");
    let mut p = params();
    p.targets.push(usd);
    p.selectors.push(FixedBytes::from([0xa9, 0x05, 0x9c, 0xbb]));
    p.tokens = vec![(usd, 1_000_000, 10_000_000, B256::ZERO)];
    let predecessor = carry_of(POLICY);
    let pdata = kernel::permission_data_carrying(POLICY, &p, &Trading::default(), &[], Some((usd, 6)), &predecessor, SIGNER, &key(2));
    let terms = mandate_terms(&policy_init(&pdata), &place(&facts()), &|a| a.to_string()).unwrap();
    assert_eq!(terms.native_face, Some((usd, 6)));
    assert_eq!(terms.carry, Some(predecessor));
    // a face that is none of the limited tokens, or the zero address with decimals, is refused
    let pdata = kernel::permission_data_carrying(POLICY, &p, &Trading::default(), &[], Some((COUNTER, 6)), &predecessor, SIGNER, &key(2));
    let err = mandate_terms(&policy_init(&pdata), &place(&facts()), &|a| a.to_string()).unwrap_err();
    assert!(err.contains("is not one of its limited tokens"), "{err}");
    let pdata = kernel::permission_data_carrying(POLICY, &p, &Trading::default(), &[], Some((Address::ZERO, 6)), &predecessor, SIGNER, &key(2));
    let err = mandate_terms(&policy_init(&pdata), &place(&facts()), &|a| a.to_string()).unwrap_err();
    assert!(err.contains("is not one of its limited tokens"), "{err}");
}

/// A policy module not known to take the form refuses it at install; so does
/// the review. (House rule 2: a review without this check shows a mandate
/// that would not install.)
#[test]
fn refused_where_the_module_does_not_take_the_form() {
    let mut older = facts();
    older.carry_policy_modules.clear();
    refused(&open_install(carrying(&carry_of(POLICY)), &older), "not known to take that form");
}

/// The predecessor must be a policy this build knows to answer for an ended
/// installation's counts. (House rule 2: a review without this check names
/// as the source of the counts a contract it knows nothing of.)
#[test]
fn refused_for_a_predecessor_the_build_does_not_know() {
    refused(&open_install(carrying(&carry_of(EARLIER)), &facts()), "does not know as a policy that answers for its spent amounts");
    refused(&open_install(carrying(&carry_of(COUNTER)), &facts()), "does not know as a policy that answers for its spent amounts");
}

/// The predecessor's address and epoch words within their types' widths, as
/// the policy reads them; a malformed form is refused before anything is shown.
#[test]
fn words_out_of_their_widths_are_refused() {
    let init = policy_init(&carrying(&carry_of(POLICY)));
    for byte in [448usize, 544, 384, 416] {
        let mut dirty = init.clone();
        dirty[byte] = 0x01;
        let err = mandate_terms(&dirty, &place(&facts()), &|a| a.to_string()).unwrap_err();
        assert!(err.contains("malformed"), "byte {byte}: {err}");
    }
    let err = mandate_terms(&init[..575], &place(&facts()), &|a| a.to_string()).unwrap_err();
    assert!(err.contains("malformed") || err.contains("policy parameters"), "{err}");
}

/// On the chains this build knows, the deployed policy takes the form, and
/// the review accepts six predecessors, each with the code hash read from
/// the chain: the deployed policy and the instances of 2026-12-31, of 2026-12-24, of
/// 2026-12-22, of 2026-12-18, of 2026-12-17 and of 2026-12-03 before it, which answer for an ended
/// installation too, so that a rotation off any of them carries its counts. A
/// mandate that continues an installation must pin the hash of the policy
/// it names (#304). The local test chain's policy takes the form too.
#[test]
fn the_deployed_policy_takes_the_form_with_its_code_hash() {
    let current = B256::from(alloy_primitives::hex!("1df307c45b3999d8e7e7726d5cc2ef85d4e37bc60711a655c6381f08e9473599"));
    let earlier = [
        (address!("21DD7663E60edbf40d8EE6C7c0f77F821F8174f3"), B256::from(alloy_primitives::hex!("4bbb5759e8abb8da14bfc985f01d7f56dab438b6c689e917f5f1135a6a65c3c5"))),
        (address!("6C7D35414A2A3Fa1e7C3aa2AeB8f060bed52FF37"), B256::from(alloy_primitives::hex!("c272c8f29659e782f17b8491e1f755b7000351073831ccd0ca7c68c7d6d05c54"))),
        (address!("7F6a41092352164d66F0be0D0a5Da7e8df56CD17"), B256::from(alloy_primitives::hex!("86b563c16ae26ccba9f340632a06e357a0e7e87e987950ecdbb42943146bc289"))),
        (address!("1fCc37F0227046d939cccb04D7Fb89C1774603B4"), B256::from(alloy_primitives::hex!("d5db1d6ce1ad43fef4de69de6074a064a8f2e53c216c3f23994acde5a11a2f73"))),
        (address!("0cE01e5dC94cCa22db64D9c846ccfb9a5F4B35Aa"), B256::from(alloy_primitives::hex!("d71d4d32001a03d77cadbb3884419a03584b92666f6d0ff9182114665cd584a2"))),
        (address!("A093527dD217A4BA397D611F3c3F161358fEEC9c"), B256::from(alloy_primitives::hex!("0216e9659b491254189203b180883fbeb70923758f428505aa9e8fe2e4dd73db"))),
    ];
    for chain in [84532, 11155111, 5042002] {
        let f = owner_core::facts::for_chain(chain);
        let policy = f.policy_modules[0];
        assert_eq!(f.policy_modules.len(), 1, "{chain}");
        assert_eq!(
            f.carry_policy_modules,
            earlier.iter().map(|(a, code)| (*a, Some(*code))).chain([(policy, Some(current))]).collect(),
            "{chain}"
        );
        // A rotation off any superseded policy onto the deployed one is shown with that
        // policy's own code hash, and refused where it pins another's
        for (predecessor, code) in earlier {
            assert_ne!(policy, predecessor, "{chain}: no mandate is read on a replaced policy");
            let carry = Carry { policy: predecessor, code_hash: code, ..carry_of(predecessor) };
            let onto = |c: &Carry| {
                let daily = Trading { period: 86_400, ..Trading::default() };
                kernel::permission_data_carrying(policy, &params(), &daily, &[], None, c, f.signer_modules[0], &key(2))
            };
            let r = open_install(onto(&carry), &f);
            assert!(!matches!(r.verdict, Verdict::Refuse(_)), "{chain}: {:?}", r.verdict);
            assert!(r.text().contains(&format!("(code hash {code}, the one this build knows)")), "{chain}: {}", r.text());
            for wrong in earlier.iter().map(|e| e.1).chain([current]).filter(|c| *c != code) {
                let other = Carry { code_hash: wrong, ..carry };
                refused(&open_install(onto(&other), &f), &format!("whose code this build knows as {code}"));
            }
        }
    }
    #[cfg(feature = "test-chains")]
    {
        let local = owner_core::facts::for_chain(31337);
        assert_eq!(local.carry_policy_modules.keys().copied().collect::<Vec<_>>(), local.policy_modules);
        // its code is the CLI's fixtures: the build holds no hash for it
        assert!(local.carry_policy_modules.values().all(Option::is_none));
    }
}

/// The code hash the owner pins for the predecessor must be the one this
/// build knows for that policy (#304): the policy refuses any other at
/// install, and the review says so first. (House rule 2: without the
/// comparison, a mandate pinning another hash is shown.)
#[test]
fn refused_for_a_predecessor_pinned_at_another_code() {
    let mut other = carry_of(POLICY);
    other.code_hash = B256::repeat_byte(0xc1);
    let r = open_install(carrying(&other), &facts());
    refused(&r, &format!("pins the code hash {} for the policy", other.code_hash));
    refused(&r, &format!("whose code this build knows as {KNOWN_CODE}"));
}

/// On the local test chain of a development build the hash is not held,
/// and the row says that it was not checked.
#[test]
fn a_development_build_says_the_hash_was_not_checked() {
    let mut dev = facts();
    dev.carry_policy_modules.insert(POLICY, None);
    let r = open_install(carrying(&carry_of(POLICY)), &dev);
    assert!(!matches!(r.verdict, Verdict::Refuse(_)), "{:?}", r.verdict);
    assert!(r.text().contains(&format!("(code hash {KNOWN_CODE}, not checked: a development build on the local test chain)")), "{}", r.text());
}

