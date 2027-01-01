//! The phone's review of a mandate with totals over its life (#470): the
//! twenty-one-word install form, read as the policy installs it. The review
//! shows each total and what it adds to the bound "At most in all", says
//! where a continued mandate's totals start from, and refuses what the
//! policy refuses at install, a form that is not canonical, and the form on
//! a policy module not known to take it.

use std::collections::BTreeMap;

use alloy_primitives::{address, Address, Bytes, FixedBytes, B256, U256};
use alloy_sol_types::SolValue;
use hw_signer::PublicKey;
use owner_core::kernel::{self, Carry, PolicyParams, Totals, Trading};
use owner_core::request::{commitment, SignRequest};
use owner_core::review::{mandate_terms, open_request, EnrolledAccount, Facts, MandatePlace, Review, Token, Verdict};
use owner_core::user_op::PackedUserOp;

const ENTRY: Address = address!("0000000071727De22E5E9d8BAf0edAc6f37da032");
const ACCOUNT: Address = address!("D62Dd4afD4e77cDFA6f8eaD1D2655745cF5af628");
const COUNTER: Address = address!("1000000000000000000000000000000000000001");
const VALIDATOR: Address = address!("2000000000000000000000000000000000000002");
const POLICY: Address = address!("4000000000000000000000000000000000000004");
const SIGNER: Address = address!("5000000000000000000000000000000000000005");
const USD: Address = address!("7000000000000000000000000000000000000007");
const WETH: Address = address!("8000000000000000000000000000000000000008");
const POOL: Address = address!("9000000000000000000000000000000000000009");
const PAYEE: Address = address!("000000000000000000000000000000000000bEEF");
const NOW: u64 = 1_800_000_000;
const KNOWN_CODE: B256 = B256::repeat_byte(0xc0);
const INCREMENT: [u8; 4] = [0xd0, 0x9d, 0xe0, 0x8a];
const TRANSFER: [u8; 4] = [0xa9, 0x05, 0x9c, 0xbb];
const ID_TRANSFER: [u8; 4] = [0x09, 0x5b, 0xcd, 0xb6];

fn key(n: u8) -> PublicKey {
    let sk = p256::ecdsa::SigningKey::from_bytes(&[n; 32].into()).unwrap();
    let p = sk.verifying_key().to_sec1_point(false);
    PublicKey { x: p.x().unwrap().as_slice().try_into().unwrap(), y: p.y().unwrap().as_slice().try_into().unwrap() }
}

/// A build that knows `POLICY` as a policy taking every form, totals included, and USDC.
fn facts() -> Facts {
    let mut names = BTreeMap::new();
    names.insert(COUNTER, "demo counter".to_string());
    names.insert(VALIDATOR, "P256Validator".to_string());
    names.insert(POLICY, "AgentPolicy".to_string());
    names.insert(SIGNER, "P256Signer".to_string());
    names.insert(USD, "USDC".to_string());
    Facts {
        names,
        demo_counter: Some(COUNTER),
        policy_modules: vec![POLICY],
        payee_policy_modules: vec![POLICY],
        signer_modules: vec![SIGNER],
        tokens: BTreeMap::from([(USD, Token { symbol: "USDC".into(), decimals: 6, domain: B256::repeat_byte(9) })]),
        trading_policy_modules: vec![POLICY],
        id_policy_modules: vec![POLICY],
        shape_policy_modules: vec![POLICY],
        guardian_policy_modules: vec![POLICY],
        face_policy_modules: vec![POLICY],
        carry_policy_modules: BTreeMap::from([(POLICY, Some(KNOWN_CODE))]),
        total_policy_modules: vec![POLICY],
        id_payee_policy_modules: vec![POLICY],
        ..Facts::default()
    }
}

/// Value to the counter, USDC's `transfer` to its one payee and an id's `transfer` to the same: 0.1 ETH,
/// 10 USDC and 8 of the id a day, for 30 days from `NOW`.
fn params() -> PolicyParams {
    PolicyParams {
        targets: vec![COUNTER, USD, POOL],
        selectors: vec![FixedBytes::from(INCREMENT), FixedBytes::from(TRANSFER), FixedBytes::from(ID_TRANSFER)],
        max_value_per_op: 10u128.pow(16),
        budget: 10u128.pow(17),
        valid_until: NOW + 30 * 86_400,
        tokens: vec![(USD, 1_000_000, 10_000_000, B256::ZERO)],
        valid_after: 0,
        // the id it transfers is paid to a list too (#514), under its `idAsset`
        payees: vec![(USD, vec![PAYEE]), (kernel::id_asset(POOL, U256::from(7)), vec![PAYEE])],
    }
}

fn daily() -> Trading {
    Trading { period: 86_400, venues: vec![], ids: vec![(POOL, U256::from(7), 5, 8)] }
}

/// 1 ETH, 50 USDC and 1000 of the id over the mandate's life.
fn all() -> Totals {
    Totals { native: 10u128.pow(18), tokens: vec![(USD, 50_000_000)], ids: vec![(POOL, U256::from(7), 1000)] }
}

fn carry_of(policy: Address) -> Carry {
    Carry { policy, code_hash: KNOWN_CODE, id: B256::right_padding_from(&[0x6f, 0x6c, 0x64, 0x31]), epoch: 3 }
}

fn totaled(trading: &Trading, carry: Option<&Carry>, totals: &Totals) -> Bytes {
    kernel::permission_data_totaled(POLICY, &params(), trading, &[], None, carry, totals, SIGNER, &key(2))
}

/// The policy entry's init bytes, behind `flag(2) ‖ module(20)`.
fn policy_init(permission_data: &Bytes) -> Vec<u8> {
    Vec::<Bytes>::abi_decode(permission_data).unwrap()[0][22..].to_vec()
}

/// The same permission data with the policy entry's init bytes replaced.
fn with_init(permission_data: &Bytes, init: Vec<u8>) -> Bytes {
    let mut entries = Vec::<Bytes>::abi_decode(permission_data).unwrap();
    entries[0] = [&entries[0][..22], &init[..]].concat().into();
    entries.abi_encode().into()
}

/// The owner's operation that installs `pdata`, as the phone opens it.
fn open_install(pdata: Bytes, f: &Facts) -> Review {
    let perm = FixedBytes::from([0x6e, 0x65, 0x77, 0x31]);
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

fn shown(r: &Review) -> String {
    assert!(!matches!(r.verdict, Verdict::Refuse(_)), "{:?}", r.verdict);
    r.text()
}

fn refused(r: &Review, why: &str) {
    assert!(matches!(&r.verdict, Verdict::Refuse(m) if m.contains(why)), "{why}: {:?}", r.verdict);
}

fn row<'a>(t: &'a str, label: &str) -> Option<&'a str> {
    t.lines().find_map(|l| l.strip_prefix(&format!("{label}: ")))
}

/// Every form the policy takes, as the CLI reads an installed mandate.
fn everywhere() -> MandatePlace {
    MandatePlace {
        account: ACCOUNT,
        entry_point: ENTRY,
        policy: POLICY,
        payees_enforced: true,
        trading_enforced: true,
        ids_enforced: true,
        shapes_enforced: true,
        face_enforced: true,
        carry_enforced: true,
    }
}

/// The form reads back as written, and the screen has one row per total,
/// in the token's units where the build knows the token, after the limit
/// it bounds. No predecessor, no sentence on where the totals start.
#[test]
fn each_total_is_shown_beside_its_budget() {
    let pdata = totaled(&daily(), None, &all());
    let init = policy_init(&pdata);
    assert_eq!(U256::from_be_slice(&init[..32]), U256::from(21 * 32), "the twenty-one-word form");
    let terms = mandate_terms(&init, &everywhere(), &|a| a.to_string()).unwrap();
    assert_eq!(terms.totals, all());
    assert_eq!(terms.carry, None);
    assert_eq!(terms.trading.map(|t| t.0), Some(86_400));

    let t = shown(&open_install(pdata, &facts()));
    assert_eq!(row(&t, "Total"), Some("1 ETH over the mandate's whole life, across its periods"), "{t}");
    assert_eq!(
        row(&t, "Token total"),
        Some("0x7000000000000000000000000000000000000007 — USDC (verified in this build): 50 USDC over the mandate's whole life, across its periods"),
        "{t}"
    );
    assert_eq!(
        row(&t, "Token id total"),
        Some("0x9000000000000000000000000000000000000009 id 7: 1000 over the mandate's whole life, across its periods (raw units, unverified decimals)"),
        "{t}"
    );
    assert!(t.find("Budget: 0.1 ETH").unwrap() < t.find("Total: 1 ETH").unwrap(), "{t}");
    assert!(t.find("Token cap").unwrap() < t.find("Token total").unwrap(), "{t}");
    assert!(t.find("Token id cap").unwrap() < t.find("Token id total").unwrap(), "{t}");
    assert!(row(&t, "Totals continue").is_none(), "{t}");
    // an unknown token's total in raw units, as its limit is
    let mut unknown = facts();
    unknown.tokens.clear();
    let t = shown(&open_install(totaled(&daily(), None, &all()), &unknown));
    assert!(t.contains("Token total: 0x7000000000000000000000000000000000000007 — USDC (verified in this build): 50000000 (raw units, unverified decimals) over"), "{t}");
    // a total alone, of the native budget only, is a form of its own
    let native = Totals { native: 10u128.pow(17), ..Totals::default() };
    let t = shown(&open_install(totaled(&daily(), None, &native), &facts()));
    assert_eq!(row(&t, "Total"), Some("0.1 ETH over the mandate's whole life, across its periods"), "{t}");
    assert!(row(&t, "Token total").is_none() && row(&t, "Token id total").is_none(), "{t}");
}

/// "At most in all" gives, per budget with a total, the smaller of the
/// total and the budgets over the periods left (review point 1): 31 days
/// of 0.1 ETH is more than the 1 ETH total, 31 of 10 USDC more than 50, and
/// 31 of 8 of the id is less than 1000.
#[test]
fn the_bound_is_the_smaller_of_a_total_and_the_budgets() {
    let t = shown(&open_install(totaled(&daily(), None, &all()), &facts()));
    let bound = row(&t, "At most in all").unwrap();
    assert!(bound.starts_with("each budget above at most 31 times over: 31 periods from "), "{bound}");
    assert!(
        bound.ends_with(
            ". Where a total is set, the smaller of what is left of it and those budgets: the native budget at most 1 ETH (its total); 0x7000000000000000000000000000000000000007 — USDC (verified in this build) at most 50 USDC (its total); 0x9000000000000000000000000000000000000009 id 7 at most 248 (raw units, unverified decimals) (31 budgets)"
        ),
        "{bound}"
    );
    // a total equal to the budgets: either way the same number
    let even = Totals { native: 31 * 10u128.pow(17), ..Totals::default() };
    let t = shown(&open_install(totaled(&daily(), None, &even), &facts()));
    assert!(row(&t, "At most in all").unwrap().ends_with("the native budget at most 3.1 ETH (its total)"), "{t}");
    // one more budget than the total holds: the budgets
    let more = Totals { native: 31 * 10u128.pow(17) + 1, ..Totals::default() };
    let t = shown(&open_install(totaled(&daily(), None, &more), &facts()));
    assert!(row(&t, "At most in all").unwrap().ends_with("the native budget at most 3.1 ETH (31 budgets)"), "{t}");
    // without a total the row is as it was
    let plain = kernel::permission_data_with_trading(POLICY, &params(), &daily(), SIGNER, &key(2));
    let t = shown(&open_install(plain, &facts()));
    assert!(row(&t, "At most in all").unwrap().ends_with("the first and the last included"), "{t}");
}

/// A mandate that continues an installation and has a total: one sentence
/// says where the totals start (review points 2 and 4), also where the
/// predecessor renewed its budgets by another period, whose counts per
/// period are not carried and its totals are (#487: the phone does not read
/// that period, so the row says both), and the bound says that what is left
/// is less what the predecessor spent of its total.
#[test]
fn a_continued_mandate_says_where_its_totals_start() {
    let predecessor = carry_of(POLICY);
    let pdata = totaled(&daily(), Some(&predecessor), &all());
    let terms = mandate_terms(&policy_init(&pdata), &everywhere(), &|a| a.to_string()).unwrap();
    assert_eq!(terms.carry, Some(predecessor));
    let t = shown(&open_install(pdata, &facts()));
    assert!(row(&t, "Continues").is_some(), "{t}");
    assert_eq!(
        row(&t, "Totals continue"),
        Some("each total here starts from what that installation spent of its own total, where it kept one, and from zero where it kept none: what was spent before a total existed is not counted. A total is of the mandate's life, so it continues also where that installation's budgets renewed by another period, where each budget per period here starts from zero. Where that count is at or above a total here, the mandate installs and refuses every charge to that total"),
        "{t}"
    );
    assert!(t.find("Continues").unwrap() < t.find("Totals continue").unwrap(), "{t}");
    assert!(
        row(&t, "At most in all").unwrap().ends_with(
            "(31 budgets); each total less what the installation this one continues spent of its own total, which this count starts from"
        ),
        "{t}"
    );
    // a continued mandate without a total: no sentence on totals
    let carrying = kernel::permission_data_carrying(POLICY, &params(), &daily(), &[], None, &predecessor, SIGNER, &key(2));
    let t = shown(&open_install(carrying, &facts()));
    assert!(row(&t, "Continues").is_some() && row(&t, "Totals continue").is_none(), "{t}");
    assert!(row(&t, "At most in all").unwrap().ends_with("the first and the last included"), "{t}");
}

/// The predecessor of the twenty-one-word form is none only with all four
/// words zero, as the policy reads it. One word set names a predecessor,
/// which the review checks as any other (the policy refuses this one: no
/// code at the zero address). On a module not known to take a predecessor,
/// one named is refused as in the eighteen-word form.
#[test]
fn a_predecessor_is_none_only_with_its_four_words_zero() {
    let half = Carry { policy: Address::ZERO, code_hash: B256::ZERO, id: B256::ZERO, epoch: 3 };
    refused(&open_install(totaled(&daily(), Some(&half), &all()), &facts()), "does not know as a policy that answers for its spent amounts");
    let mut no_carry = facts();
    no_carry.carry_policy_modules.clear();
    refused(&open_install(totaled(&daily(), Some(&carry_of(POLICY)), &all()), &no_carry), "not known to take that form");
    // with no predecessor the carry is not asked of the module
    shown(&open_install(totaled(&daily(), None, &all()), &no_carry));
}

/// A period of one second installs and never validates: the policy cuts an
/// operation's window to the period's first and last second and refuses a
/// window whose first second is its last (`checkUserOpPolicy`). The review
/// refuses the install, in the form with totals and in the one without, and
/// shows a period of two seconds. A mandate already on chain is still read:
/// what removes it has to name what it removes. (House rule 2: a review
/// without the rule shows a mandate that can never be used.)
#[test]
fn a_period_of_one_second_is_refused_at_install() {
    let f = facts();
    let second = Trading { period: 1, ..daily() };
    refused(&open_install(totaled(&second, None, &all()), &f), "budget period is one second");
    let none = Totals { native: 0, tokens: vec![], ids: vec![] };
    refused(&open_install(totaled(&second, None, &none), &f), "budget period is one second");
    shown(&open_install(totaled(&Trading { period: 2, ..daily() }, None, &all()), &f));
    let read = mandate_terms(&policy_init(&totaled(&second, None, &all())), &everywhere(), &|a| a.to_string());
    assert_eq!(read.unwrap().trading.map(|t| t.0), Some(1));
}

/// What the policy refuses at install, the review refuses, one case per rule
/// (`_installTotals`, `_installTotal`). (House rule 2: a review without the
/// rule shows a mandate that does not install.)
#[test]
fn what_the_policy_refuses_the_review_refuses() {
    let f = facts();
    let no = |trading: &Trading, totals: Totals, why: &str| refused(&open_install(totaled(trading, None, &totals), &f), why);
    // no period: each budget is for the mandate's life already
    no(&Trading { period: 0, ..daily() }, all(), "no budget period");
    // a total below its budget; equal is a total
    no(&daily(), Totals { native: 10u128.pow(17) - 1, ..all() }, "native total of this mandate is below its native budget");
    no(&daily(), Totals { tokens: vec![(USD, 9_999_999)], ..all() }, "is below its budget");
    no(&daily(), Totals { ids: vec![(POOL, U256::from(7), 7)], ..all() }, "id 7 in this mandate is below its budget");
    shown(&open_install(totaled(&daily(), None, &Totals { native: 10u128.pow(17), tokens: vec![(USD, 10_000_000)], ids: vec![(POOL, U256::from(7), 8)] }), &f));
    // a total of zero in a list, also where the budget is zero and no total is below it
    no(&daily(), Totals { tokens: vec![(USD, 0)], ..all() }, "a total of zero for");
    no(&daily(), Totals { ids: vec![(POOL, U256::from(7), 0)], ..all() }, "a total of zero for 0x9000000000000000000000000000000000000009 id 7");
    let nothing = PolicyParams { tokens: vec![(USD, 0, 0, B256::ZERO)], ..params() };
    let none_a_day = Trading { ids: vec![(POOL, U256::from(7), 0, 0)], ..daily() };
    for (totals, why) in [
        (Totals { tokens: vec![(USD, 0)], ..all() }, "a total of zero for 0x7000000000000000000000000000000000000007"),
        (Totals { ids: vec![(POOL, U256::from(7), 0)], ..all() }, "a total of zero for 0x9000000000000000000000000000000000000009 id 7"),
    ] {
        let pdata = kernel::permission_data_totaled(POLICY, &nothing, &none_a_day, &[], None, None, &totals, SIGNER, &key(2));
        refused(&open_install(pdata, &f), why);
    }
    // a total for a token or an id without its limit
    no(&daily(), Totals { tokens: vec![(WETH, 100_000_000)], ..all() }, "sets a total for 0x8000000000000000000000000000000000000008 and no limit for it");
    no(&daily(), Totals { ids: vec![(POOL, U256::from(8), 100)], ..all() }, "id 8 and no limit for it");
    no(&daily(), Totals { ids: vec![(USD, U256::from(7), 100)], ..all() }, "id 7 and no limit for it");
    // a token or an id named twice
    no(&daily(), Totals { tokens: vec![(USD, 50_000_000), (USD, 60_000_000)], ..all() }, "or two totals for it");
    no(&daily(), Totals { ids: vec![(POOL, U256::from(7), 1000), (POOL, U256::from(7), 1000)], ..all() }, "or two totals for it");

    // the form with no total at all: the native total's word set to zero by hand
    let pdata = totaled(&daily(), None, &Totals { native: 10u128.pow(18), ..Totals::default() });
    let mut init = policy_init(&pdata);
    init[576..608].fill(0);
    refused(&open_install(with_init(&pdata, init), &f), "in the form for totals without one");
}

/// Canonical encodings only, as for the other forms: a word past its type's
/// width, a list's offset that points elsewhere, a byte more.
#[test]
fn only_the_canonical_encoding_is_read() {
    let pdata = totaled(&daily(), None, &all());
    let init = policy_init(&pdata);
    // the native total past 128 bits; a token total's high bits; the token list's offset one word on
    let token_list = usize::try_from(U256::from_be_slice(&init[608..640])).unwrap();
    for (at, byte) in [(576usize, 1u8), (token_list + 64, 1), (639, 0x20)] {
        let mut dirty = init.clone();
        dirty[at] = dirty[at].wrapping_add(byte);
        let r = open_install(with_init(&pdata, dirty.clone()), &facts());
        assert!(matches!(&r.verdict, Verdict::Refuse(m) if m.contains("policy parameters")), "byte {at}: {:?}", r.verdict);
        assert!(mandate_terms(&dirty, &everywhere(), &|a| a.to_string()).is_err(), "byte {at}");
    }
    let longer = [init.as_slice(), &[0u8; 32]].concat();
    refused(&open_install(with_init(&pdata, longer), &facts()), "not canonical");
    let shorter = init[..init.len() - 32].to_vec();
    refused(&open_install(with_init(&pdata, shorter), &facts()), "policy parameters");
}

/// A policy module not known to take totals refuses the form at install;
/// so does the review, with the reason. `mandate_terms` reads the form
/// wherever every form is taken, as the CLI reads an installed mandate.
/// (House rule 2: a review without this check shows a mandate an earlier
/// policy does not install.)
#[test]
fn refused_where_the_module_does_not_take_totals() {
    let mut older = facts();
    older.total_policy_modules.clear();
    refused(
        &open_install(totaled(&daily(), None, &all()), &older),
        "this mandate sets totals over its life, and the policy module it goes to is not known to take them; refused",
    );
    // the same mandate without a total is shown there
    shown(&open_install(totaled(&daily(), None, &Totals::default()), &older));
}

/// The deployed policy takes totals: on the three chains the build knows it
/// as the one module that does. The instance it replaced, of 2026-12-31,
/// takes them too, as do those of 2026-12-24, of 2026-12-22 and of
/// 2026-12-18, and the one of 2026-12-17 took them first; all five are named
/// as superseded, and no
/// mandate is read on a superseded instance, so they are not among them.
/// Nor is the instance of 2026-12-03, which is from before totals. A
/// development build knows the local test chain's policy, the current
/// source, as taking them.
#[test]
fn the_deployed_policy_takes_totals_and_no_superseded_one_is_read_for_them() {
    let replaced = address!("21DD7663E60edbf40d8EE6C7c0f77F821F8174f3");
    let of_20261224 = address!("6C7D35414A2A3Fa1e7C3aa2AeB8f060bed52FF37");
    let of_20261222 = address!("7F6a41092352164d66F0be0D0a5Da7e8df56CD17");
    let of_20261218 = address!("1fCc37F0227046d939cccb04D7Fb89C1774603B4");
    let first_with_totals = address!("0cE01e5dC94cCa22db64D9c846ccfb9a5F4B35Aa");
    let before_totals = address!("A093527dD217A4BA397D611F3c3F161358fEEC9c");
    for chain in [84532, 11155111, 5042002] {
        let f = owner_core::facts::for_chain(chain);
        assert_eq!(f.policy_modules, vec![address!("a644A43C5D1AdF2fa719A3eF4892751fFA8918f8")], "{chain}");
        assert_eq!(f.total_policy_modules, f.policy_modules, "{chain}");
        for superseded in [replaced, of_20261224, of_20261222, of_20261218, first_with_totals, before_totals] {
            assert!(f.names[&superseded].ends_with("(superseded)"), "{chain}");
            assert!(!f.total_policy_modules.contains(&superseded), "{chain}");
        }
    }
    #[cfg(feature = "test-chains")]
    {
        let local = owner_core::facts::for_chain(31337);
        assert_eq!(local.total_policy_modules, local.policy_modules);
    }
}
