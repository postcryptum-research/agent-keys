//! The tools' `withdrawn` mark on the phone (#316; #251, decision 2). A
//! deployments file marks a module as withdrawn, with a reason. The review
//! then installs nothing on it: a mandate on a withdrawn policy, signer,
//! venue decoder or shape judge is refused with the reason, and so is a key
//! on a withdrawn validator or a hand-over of the account to one. An
//! operation that calls a withdrawn module, or continues a mandate from it,
//! is shown with a warning: a rotation off it is the remedy and goes
//! through. The marks are read by one function, and the build script reads
//! them by the same rules before an app is built.

use std::collections::BTreeMap;

use alloy_primitives::{address, keccak256, Address, Bytes, FixedBytes, B256, U256};
use hw_signer::PublicKey;
use owner_core::facts::{for_chain, of_file, withdrawn_marks, withdrawn_with};
use owner_core::kernel::{self, Carry, PolicyParams, Trading, WordRule};
use owner_core::request::{commitment, SignRequest};
use owner_core::review::{open_request, EnrolledAccount, Facts, Review, ShapeJudge, Token, Venue, VenueKind, Verdict};
use owner_core::user_op::PackedUserOp;

/// The build script, as a module: its `check` is what refuses to build an app.
#[allow(dead_code)]
#[path = "../build.rs"]
mod build_script;

const ENTRY: Address = address!("0000000071727De22E5E9d8BAf0edAc6f37da032");
const ACCOUNT: Address = address!("D62Dd4afD4e77cDFA6f8eaD1D2655745cF5af628");
const COUNTER: Address = address!("1000000000000000000000000000000000000001");
const VALIDATOR: Address = address!("2000000000000000000000000000000000000002");
const RECOVERY: Address = address!("3000000000000000000000000000000000000003");
const POLICY: Address = address!("4000000000000000000000000000000000000004");
const SIGNER: Address = address!("5000000000000000000000000000000000000005");
/// An earlier policy this build still reads: the one a finding withdraws.
const EARLIER: Address = address!("6e0000000000000000000000000000000000006e");
const USD: Address = address!("7000000000000000000000000000000000000007");
const SAFE: Address = address!("8000000000000000000000000000000000000008");
const POOL_DECODER: Address = address!("9a0000000000000000000000000000000000009a");
const POOL: Address = address!("9b0000000000000000000000000000000000009b");
const POOL_CODE: B256 = B256::repeat_byte(0x9a);
const WETH: Address = address!("7e0000000000000000000000000000000000007e");
const SWAP_DECODER: Address = address!("5a0000000000000000000000000000000000005a");
const SWAP_ROUTER: Address = address!("5b0000000000000000000000000000000000005b");
const SWAP_CODE: B256 = B256::repeat_byte(0x5a);
const BID_DECODER: Address = address!("b1d00000000000000000000000000000000000b1");
const SEAPORT: Address = address!("5ea00000000000000000000000000000000005ea");
const CONDUIT: Address = address!("c0d00000000000000000000000000000000000c0");
const COLLECTION: Address = address!("c011ec7100000000000000000000000000000721");
const BID_CODE: B256 = B256::repeat_byte(0xb1);
const JUDGE: Address = address!("Ad000000000000000000000000000000000000aD");
const JUDGE_CODE: B256 = B256::repeat_byte(0xad);
const EARLIER_CODE: B256 = B256::repeat_byte(0xc0);
const SAFE_EXEC: [u8; 4] = [0x6a, 0x76, 0x12, 0x02];
const INCREMENT: [u8; 4] = [0xd0, 0x9d, 0xe0, 0x8a];
const SET_GUARDIAN: [u8; 4] = [0xd3, 0x67, 0x4b, 0x18];
const NOW: u64 = 1_800_000_000;
const OLD: [u8; 4] = [0x6f, 0x6c, 0x64, 0x31];
const NEW: [u8; 4] = [0x6e, 0x65, 0x77, 0x31];
/// The reason as a deployments file would give it.
const WHY: &str = "a budget can be passed (finding 7)";

fn key(n: u8) -> PublicKey {
    let sk = p256::ecdsa::SigningKey::from_bytes(&[n; 32].into()).unwrap();
    let p = sk.verifying_key().to_sec1_point(false);
    PublicKey { x: p.x().unwrap().as_slice().try_into().unwrap(), y: p.y().unwrap().as_slice().try_into().unwrap() }
}

/// A build that reads two policies, the current one and an earlier one, and
/// knows a signer, two validators, a venue of rules, a venue of swaps, a
/// venue of bids and a shape judge. No module is withdrawn.
fn facts() -> Facts {
    let names = BTreeMap::from(
        [
            (COUNTER, "demo counter"),
            (VALIDATOR, "P256Validator"),
            (RECOVERY, "P256RecoveryValidator"),
            (POLICY, "AgentPolicy"),
            (EARLIER, "AgentPolicy v1 (superseded)"),
            (SIGNER, "P256Signer"),
            (USD, "USDC"),
            (POOL, "Lending pool"),
            (WETH, "WETH"),
            (SWAP_ROUTER, "Uniswap router"),
            (SEAPORT, "Seaport"),
            (CONDUIT, "Seaport conduit"),
            (JUDGE, "SafeShapes"),
        ]
        .map(|(a, n)| (a, n.to_string())),
    );
    let both = vec![POLICY, EARLIER];
    Facts {
        names,
        demo_counter: Some(COUNTER),
        recovery_validators: vec![RECOVERY],
        policy_modules: both.clone(),
        payee_policy_modules: both.clone(),
        signer_modules: vec![SIGNER],
        trading_policy_modules: both.clone(),
        id_policy_modules: both.clone(),
        shape_policy_modules: both.clone(),
        guardian_policy_modules: both.clone(),
        face_policy_modules: both,
        carry_policy_modules: BTreeMap::from([(POLICY, Some(B256::repeat_byte(0xc1))), (EARLIER, Some(EARLIER_CODE))]),
        tokens: BTreeMap::from([
            (USD, Token { symbol: "USDC".into(), decimals: 6, domain: B256::ZERO }),
            (WETH, Token { symbol: "WETH".into(), decimals: 18, domain: B256::ZERO }),
        ]),
        venues: BTreeMap::from([
            (POOL_DECODER, Venue { name: "Lending pool".into(), kind: VenueKind::CallRules, code_hash: POOL_CODE, place: POOL, spender: POOL }),
            (
                SWAP_DECODER,
                Venue { name: "Uniswap".into(), kind: VenueKind::SwapRouter02, code_hash: SWAP_CODE, place: SWAP_ROUTER, spender: SWAP_ROUTER },
            ),
            (BID_DECODER, Venue { name: "Seaport".into(), kind: VenueKind::SeaportBid, code_hash: BID_CODE, place: SEAPORT, spender: CONDUIT }),
        ]),
        shape_judges: BTreeMap::from([(JUDGE, ShapeJudge { name: "SafeShapes".into(), code_hash: JUDGE_CODE, reads: vec![(SAFE_EXEC, 2)] })]),
        ..Facts::default()
    }
}

/// The same build after a release that marks `module` as withdrawn.
fn withdrawing(module: Address) -> Facts {
    let mut f = facts();
    f.withdrawn.insert(module, WHY.to_string());
    f
}

fn params(target: Address, selector: [u8; 4]) -> PolicyParams {
    PolicyParams {
        targets: vec![target],
        selectors: vec![FixedBytes::from(selector)],
        max_value_per_op: 0,
        budget: 10u128.pow(16),
        valid_until: NOW + 30 * 86_400,
        tokens: vec![],
        valid_after: 0,
        payees: vec![],
    }
}

/// The plain mandate: the demo counter, on `policy`.
fn plain(policy: Address) -> Bytes {
    kernel::permission_data(policy, &params(COUNTER, INCREMENT), SIGNER, &key(2))
}

/// The owner's operation of `calls`, as the phone opens it under `f`.
fn open(calls: Vec<(Address, U256, Bytes)>, venue_configs: Vec<Bytes>, f: &Facts) -> Review {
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
    let bytes = SignRequest::new(&op, ENTRY, 31337, NOW + 120, None, BTreeMap::new(), None).with_venue_configs(venue_configs).to_bytes();
    let mut enrolled = EnrolledAccount::new(31337, ENTRY, ACCOUNT);
    enrolled.validator = Some(VALIDATOR);
    open_request(&bytes, &commitment(&bytes), NOW, &[enrolled], f)
}

/// The two calls that install `pdata` as permission `NEW`.
fn install(pdata: Bytes) -> Vec<(Address, U256, Bytes)> {
    let perm = FixedBytes::from(NEW);
    vec![(ACCOUNT, U256::ZERO, kernel::install_permission_calldata(perm, pdata, 1)), (ACCOUNT, U256::ZERO, kernel::grant_execute_calldata(perm))]
}

/// Refused, for the withdrawn `what` at `module`, with the file's reason.
fn refused_as_withdrawn(r: &Review, what: &str, module: Address) {
    let expected = format!("the {what} {} is withdrawn: {WHY}. Nothing is installed on a withdrawn module; refused", module.to_checksum(None));
    assert!(matches!(&r.verdict, Verdict::Refuse(m) if *m == expected), "{what}: {:?}", r.verdict);
}

fn not_refused(r: &Review) {
    assert!(!matches!(r.verdict, Verdict::Refuse(_)), "{:?}", r.verdict);
}

/// A mandate on the earlier policy installs while that policy is only
/// superseded. Once the build marks it withdrawn the install is refused,
/// and the refusal is the file's reason. The same mandate on the current
/// policy is not touched by the mark.
#[test]
fn a_mandate_is_not_installed_on_a_withdrawn_policy() {
    assert_eq!(open(install(plain(EARLIER)), vec![], &facts()).verdict, Verdict::Sign);
    let marked = withdrawing(EARLIER);
    refused_as_withdrawn(&open(install(plain(EARLIER)), vec![], &marked), "policy module", EARLIER);
    assert_eq!(open(install(plain(POLICY)), vec![], &marked).verdict, Verdict::Sign);
}

/// The other modules a mandate pins: its signer, a venue's decoder (a venue
/// of rules and a venue of swaps are read by different code), a shape judge.
/// Each installs without the mark and is refused with it.
#[test]
fn nor_with_a_withdrawn_signer_decoder_or_judge() {
    // the signer
    refused_as_withdrawn(&open(install(plain(POLICY)), vec![], &withdrawing(SIGNER)), "signer module", SIGNER);

    // a venue of rules: a supply of the dollar token for the account, charged to its budget
    let word = |a: Address| U256::from_be_slice(a.as_slice());
    let supply = (
        FixedBytes::from([0x61, 0x7b, 0xa0, 0x37]),
        vec![WordRule::IsValue(word(USD)), WordRule::Charged(USD), WordRule::IsAccount, WordRule::IsValue(U256::ZERO)],
    );
    let config = kernel::call_rules_config(&[supply]);
    let trading = Trading { period: 86_400, venues: vec![(POOL_DECODER, POOL_CODE, keccak256(&config))], ids: vec![] };
    let mut with_token = params(POLICY, [0x27, 0xdd, 0xae, 0x76]);
    with_token.tokens = vec![(USD, 200_000_000, 1_000_000_000, B256::ZERO)];
    let at_venue = || install(kernel::permission_data_with_trading(POLICY, &with_token, &trading, SIGNER, &key(2)));
    not_refused(&open(at_venue(), vec![config.clone()], &facts()));
    refused_as_withdrawn(&open(at_venue(), vec![config], &withdrawing(POOL_DECODER)), "venue decoder", POOL_DECODER);

    // a venue of swaps: the dollar token for wrapped ether, never below a price
    let swaps = kernel::swap_config(&[(USD, WETH, U256::from(200_000_000_000_000u64), U256::from(1_000_000))]);
    let trading = Trading { period: 86_400, venues: vec![(SWAP_DECODER, SWAP_CODE, keccak256(&swaps))], ids: vec![] };
    let swapping = || install(kernel::permission_data_with_trading(POLICY, &with_token, &trading, SIGNER, &key(2)));
    not_refused(&open(swapping(), vec![swaps.clone()], &facts()));
    refused_as_withdrawn(&open(swapping(), vec![swaps], &withdrawing(SWAP_DECODER)), "venue decoder", SWAP_DECODER);

    // a venue of bids: one item of a collection for at most 25 of the dollar token. Its
    // rows are written by a function of their own, which asks about the mark itself
    let bids = kernel::seaport_config(1800, &[(USD, COLLECTION, U256::from(1u8), U256::from(25_000_000u64))]);
    let trading = Trading { period: 86_400, venues: vec![(BID_DECODER, BID_CODE, keccak256(&bids))], ids: vec![] };
    let bidding = || install(kernel::permission_data_with_trading(POLICY, &with_token, &trading, SIGNER, &key(2)));
    not_refused(&open(bidding(), vec![bids.clone()], &facts()));
    refused_as_withdrawn(&open(bidding(), vec![bids], &withdrawing(BID_DECODER)), "venue decoder", BID_DECODER);

    // a Safe's transaction on the allow-list, read by its judge
    let shaped = || install(kernel::permission_data_shaped(POLICY, &params(SAFE, SAFE_EXEC), &Trading::default(), &[(JUDGE, JUDGE_CODE)], SIGNER, &key(2)));
    not_refused(&open(shaped(), vec![], &facts()));
    refused_as_withdrawn(&open(shaped(), vec![], &withdrawing(JUDGE)), "shape judge", JUDGE);
}

/// A validator: no key is installed on a withdrawn one, and the account is
/// not handed to one.
#[test]
fn a_key_is_not_installed_on_a_withdrawn_validator_and_the_account_is_not_handed_to_one() {
    let add_key = || vec![(ACCOUNT, U256::ZERO, kernel::install_validator_call(kernel::validator_id(RECOVERY), &key(3), 1))];
    not_refused(&open(add_key(), vec![], &facts()));
    refused_as_withdrawn(&open(add_key(), vec![], &withdrawing(RECOVERY)), "validator", RECOVERY);

    let hand_over = || vec![(ACCOUNT, U256::ZERO, kernel::change_root_calldata(RECOVERY, None))];
    not_refused(&open(hand_over(), vec![], &facts()));
    refused_as_withdrawn(&open(hand_over(), vec![], &withdrawing(RECOVERY)), "validator", RECOVERY);
}

/// A mandate still installed on a withdrawn policy shows where the owner
/// acts on it: here the owner removes its guardian, a call to that policy.
/// The operation is not refused; the screen says, in bold, that the policy
/// is withdrawn and why, and the verdict carries the warning.
#[test]
fn a_call_to_a_withdrawn_policy_carries_the_warning() {
    let mut data = SET_GUARDIAN.to_vec();
    data.extend_from_slice(B256::right_padding_from(&OLD).as_slice());
    data.extend_from_slice(&[0u8; 32]);
    let call = || vec![(EARLIER, U256::ZERO, Bytes::from(data.clone()))];

    let before = open(call(), vec![], &facts());
    not_refused(&before);
    assert!(!before.text().contains("Withdrawn"), "{}", before.text());

    let r = open(call(), vec![], &withdrawing(EARLIER));
    let t = r.text();
    let warning = format!("this operation calls the withdrawn module {}", EARLIER.to_checksum(None));
    assert!(matches!(&r.verdict, Verdict::SignWithWarnings(w) if w.contains(&warning)), "{:?}\n{t}", r.verdict);
    let row = format!(
        "! Withdrawn: this operation calls {} — AgentPolicy v1 (superseded) (verified in this build), which is withdrawn: {WHY}. A mandate still installed on it is to be rotated off it",
        EARLIER.to_checksum(None)
    );
    assert!(t.contains(&row), "{t}");
}

/// The remedy: the owner's rotation off the withdrawn policy. The old
/// permission is removed and the new one installed on the current policy:
/// signed as any rotation. Where the new mandate continues the old one's
/// counts, the screen says whose word that count is.
#[test]
fn a_rotation_off_a_withdrawn_policy_goes_through() {
    let marked = withdrawing(EARLIER);
    let rotation = |pdata: Bytes| {
        let mut calls = vec![(ACCOUNT, U256::ZERO, kernel::uninstall_permission_calldata(FixedBytes::from(OLD)))];
        calls.extend(install(pdata));
        calls
    };
    // budgets from zero: nothing of the withdrawn policy is in the operation
    let fresh = open(rotation(plain(POLICY)), vec![], &marked);
    assert_eq!(fresh.verdict, Verdict::Sign, "{}", fresh.text());

    // carrying the counts: the predecessor is the withdrawn policy
    let predecessor = Carry { policy: EARLIER, code_hash: EARLIER_CODE, id: B256::right_padding_from(&OLD), epoch: 1 };
    let daily = Trading { period: 86_400, ..Trading::default() };
    let carrying = || rotation(kernel::permission_data_carrying(POLICY, &params(COUNTER, INCREMENT), &daily, &[], None, &predecessor, SIGNER, &key(2)));
    assert_eq!(open(carrying(), vec![], &facts()).verdict, Verdict::Sign);
    let r = open(carrying(), vec![], &marked);
    let warning = format!("this mandate continues the counts kept by the withdrawn module {}", EARLIER.to_checksum(None));
    assert!(matches!(&r.verdict, Verdict::SignWithWarnings(w) if w.contains(&warning)), "{:?}\n{}", r.verdict, r.text());
    assert!(r.text().contains(&format!("which is withdrawn: {WHY}")), "{}", r.text());
}

/// A deployments file with `marks` as its `withdrawn` value (none: no such key).
fn file(marks: Option<&str>) -> String {
    let marks = marks.map(|m| format!(r#", "withdrawn": {m}"#)).unwrap_or_default();
    format!(
        r#"{{"chainId": 84532, "solc": "0.8.38", "agentPolicy": "{}", "agentPolicyV1": "{}"{marks}}}"#,
        POLICY.to_checksum(None),
        EARLIER.to_checksum(None)
    )
}

/// What the build script says of the same file: it panics on a file it refuses.
fn builds(json: &str, name: &str) -> bool {
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("withdrawn-{name}.json"));
    std::fs::write(&path, json).unwrap();
    let path = path.to_str().unwrap().to_string();
    std::panic::catch_unwind(move || build_script::check(&path, 84532)).is_ok()
}

/// The compiler settings a file may record beside its addresses: the text of two, and whether
/// the contracts were compiled through the IR, a yes or a no. Another value stops the build.
#[test]
fn the_build_takes_the_compiler_mode_as_a_yes_or_a_no() {
    let with = |value: &str| file(None).replacen('{', &format!(r#"{{"viaIR": {value}, "#), 1);
    for (value, sound) in [("true", true), ("false", true), (r#""true""#, false), ("1", false), ("null", false)] {
        assert_eq!(builds(&with(value), "via-ir"), sound, "viaIR: {value}");
    }
}

/// The marks of a file: read where they are sound, and the whole file
/// refused where one is not. The reader the phone and the CLI use, and the
/// build script that guards the app's build, give the same answer for each.
#[test]
fn the_marks_are_read_and_a_file_with_a_bad_one_is_refused_by_the_reader_and_by_the_build() {
    let earlier = EARLIER.to_checksum(None);
    // sound
    assert_eq!(withdrawn_marks(&file(None)), Ok(BTreeMap::new()));
    assert!(builds(&file(None), "none"));
    let one = file(Some(&format!(r#"{{"{earlier}": "{WHY}"}}"#)));
    assert_eq!(withdrawn_marks(&one), Ok(BTreeMap::from([(EARLIER, WHY.to_string())])));
    assert!(builds(&one, "one"));
    let lower = file(Some(&format!(r#"{{"{}": "{WHY}"}}"#, earlier.to_lowercase())));
    assert_eq!(withdrawn_marks(&lower), Ok(BTreeMap::from([(EARLIER, WHY.to_string())])), "an address is the same in any case");
    assert!(builds(&lower, "lower"));

    // not sound: (the `withdrawn` value, what the reader says of it)
    let long = "x".repeat(201);
    let bad: Vec<(String, String, &str)> = vec![
        ("unrecorded".into(), format!(r#"{{"{}": "{WHY}"}}"#, COUNTER.to_checksum(None)), "is not an address this file records"),
        ("a-list".into(), format!(r#"["{earlier}"]"#), "is not an object"),
        ("a-string".into(), format!(r#""{earlier}""#), "is not an object"),
        ("by-name".into(), format!(r#"{{"agentPolicyV1": "{WHY}"}}"#), "is not an address"),
        ("no-prefix".into(), format!(r#"{{"{}": "{WHY}"}}"#, &earlier[2..]), "is not an address"),
        ("no-reason".into(), format!(r#"{{"{earlier}": ""}}"#), "the reason for"),
        ("not-text".into(), format!(r#"{{"{earlier}": 7}}"#), "is not a string"),
        ("two-lines".into(), format!(r#"{{"{earlier}": "one\ntwo"}}"#), "the reason for"),
        ("not-ascii".into(), format!(r#"{{"{earlier}": "café"}}"#), "the reason for"),
        ("too-long".into(), format!(r#"{{"{earlier}": "{long}"}}"#), "the reason for"),
        ("a-space-after".into(), format!(r#"{{"{earlier}": "{WHY} "}}"#), "the reason for"),
        ("twice".into(), format!(r#"{{"{earlier}": "{WHY}", "{}": "{WHY}"}}"#, earlier.to_lowercase()), "is marked twice"),
    ];
    for (name, marks, says) in bad {
        let json = file(Some(&marks));
        let answer = withdrawn_marks(&json);
        assert!(matches!(&answer, Err(e) if e.contains(says)), "{name}: {answer:?}");
        assert!(!builds(&json, &name), "{name}: the build script took a file the reader refuses");
    }
}

/// The marks a tool goes by are its build's and the file's, both. A mark of
/// the build alone holds where the file has none: an operator who updates
/// the tool and keeps an older file. A mark of the file alone holds for a
/// tool built before it. Each of the two refuses on the screen. A module
/// marked by both keeps the file's reason, and a file with a bad mark is
/// refused whatever the build says.
#[test]
fn the_tools_go_by_the_builds_marks_and_the_files() {
    const OF_THE_BUILD: &str = "the reason the release gives";
    let build = || BTreeMap::from([(EARLIER, OF_THE_BUILD.to_string())]);
    let earlier = EARLIER.to_checksum(None);
    let policy = POLICY.to_checksum(None);
    // the screen under the marks a tool ends up with
    let under = |marks: BTreeMap<Address, String>, on: Address| {
        let mut f = facts();
        f.withdrawn = marks;
        open(install(plain(on)), vec![], &f)
    };

    // the build alone: the file has no marks, and none at all
    for unmarked in [file(None), file(Some("{}"))] {
        let marks = withdrawn_with(build(), &unmarked).unwrap();
        assert_eq!(marks, build());
        assert!(matches!(&under(marks, EARLIER).verdict, Verdict::Refuse(m) if m.contains(OF_THE_BUILD)));
    }

    // the file alone: a tool built before the mark
    let marks = withdrawn_with(BTreeMap::new(), &file(Some(&format!(r#"{{"{earlier}": "{WHY}"}}"#)))).unwrap();
    assert_eq!(marks, BTreeMap::from([(EARLIER, WHY.to_string())]));
    refused_as_withdrawn(&under(marks, EARLIER), "policy module", EARLIER);

    // both, each its own module: the two marks hold
    let marks = withdrawn_with(build(), &file(Some(&format!(r#"{{"{policy}": "{WHY}"}}"#)))).unwrap();
    assert_eq!(marks, BTreeMap::from([(EARLIER, OF_THE_BUILD.to_string()), (POLICY, WHY.to_string())]));
    assert!(matches!(&under(marks.clone(), EARLIER).verdict, Verdict::Refuse(m) if m.contains(OF_THE_BUILD)));
    refused_as_withdrawn(&under(marks, POLICY), "policy module", POLICY);

    // both mark one module: one mark, with the file's reason
    let marks = withdrawn_with(build(), &file(Some(&format!(r#"{{"{earlier}": "{WHY}"}}"#)))).unwrap();
    assert_eq!(marks, BTreeMap::from([(EARLIER, WHY.to_string())]));

    // a file with a bad mark is refused, not passed over for the build's marks
    let slip = file(Some(&format!(r#"{{"{}": "{WHY}"}}"#, COUNTER.to_checksum(None))));
    assert!(matches!(withdrawn_with(build(), &slip), Err(e) if e.contains("is not an address this file records")));
}

/// From the file to the screen: the facts a build makes of a deployments
/// file hold its marks, and the review made with those facts refuses a
/// mandate on the marked policy. The same file without the mark installs it.
#[test]
fn a_mark_in_the_file_is_a_refusal_on_the_screen() {
    let deployments = |marks: &str| {
        format!(
            r#"{{"chainId": 84532, "p256Validator": "{}", "p256Signer": "{}", "agentPolicy": "{}", "demoCounter": "{}"{marks}}}"#,
            VALIDATOR.to_checksum(None),
            SIGNER.to_checksum(None),
            POLICY.to_checksum(None),
            COUNTER.to_checksum(None)
        )
    };
    let unmarked = of_file(&deployments(""), 84532);
    assert!(unmarked.withdrawn.is_empty());
    assert_eq!(open(install(plain(POLICY)), vec![], &unmarked).verdict, Verdict::Sign);

    let marked = of_file(&deployments(&format!(r#", "withdrawn": {{"{}": "{WHY}"}}"#, POLICY.to_checksum(None))), 84532);
    assert_eq!(marked.withdrawn, BTreeMap::from([(POLICY, WHY.to_string())]));
    refused_as_withdrawn(&open(install(plain(POLICY)), vec![], &marked), "policy module", POLICY);
}

/// The three files of the repository, as the app embeds them: their marks
/// parse, and the facts of each chain hold exactly those marks.
#[test]
fn the_repositorys_files_carry_marks_that_parse_and_the_build_holds_them() {
    for chain in [84532u64, 11155111, 5042002] {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../contracts/deployments/{chain}.json"));
        let marks = withdrawn_marks(&std::fs::read_to_string(&path).unwrap()).unwrap_or_else(|e| panic!("{chain}: {e}"));
        assert_eq!(for_chain(chain).withdrawn, marks, "{chain}");
    }
}
