//! The paymasters a mandate accepts (#514): the twenty-three-word form, the
//! twenty-two with `GasPaymaster[] paymasters` after it. The review shows
//! each, a sponsor nothing is charged for or one that bills a limited token at
//! a price per native coin, holds the allowance it is given to one budget of
//! that token (#561), says "none" for a mandate that names none on a
//! module that holds the form, and refuses what the policy refuses at
//! install, and a list for a module not known to hold one.

use std::collections::BTreeMap;

use alloy_primitives::{address, Address, Bytes, FixedBytes, B256, U256};
use alloy_sol_types::SolValue;
use hw_signer::PublicKey;
use owner_core::kernel::{self, Gas, PolicyParams, Totals, Trading};
use owner_core::request::{commitment, SignRequest};
use owner_core::review::{mandate_terms, open_request, EnrolledAccount, Facts, MandatePlace, Native, Review, Token, Verdict};
use owner_core::user_op::PackedUserOp;

const ENTRY: Address = address!("0000000071727De22E5E9d8BAf0edAc6f37da032");
const ACCOUNT: Address = address!("D62Dd4afD4e77cDFA6f8eaD1D2655745cF5af628");
const COUNTER: Address = address!("1000000000000000000000000000000000000001");
const VALIDATOR: Address = address!("2000000000000000000000000000000000000002");
const POLICY: Address = address!("4000000000000000000000000000000000000004");
const SIGNER: Address = address!("5000000000000000000000000000000000000005");
const USD: Address = address!("7000000000000000000000000000000000000007");
const SPONSOR: Address = address!("3000000000000000000000000000000000000003");
const BILLER: Address = address!("31BE08D380A21fc740883c0BC434FcFc88740b58");
const NOW: u64 = 1_800_000_000;
const INCREMENT: [u8; 4] = [0xd0, 0x9d, 0xe0, 0x8a];

fn key(n: u8) -> PublicKey {
    let sk = p256::ecdsa::SigningKey::from_bytes(&[n; 32].into()).unwrap();
    let p = sk.verifying_key().to_sec1_point(false);
    PublicKey { x: p.x().unwrap().as_slice().try_into().unwrap(), y: p.y().unwrap().as_slice().try_into().unwrap() }
}

/// A build that knows `POLICY` as one taking every form and, with `gas`, the
/// twenty-two- and twenty-three-word ones; USDC of 6 decimals.
fn facts(gas: bool) -> Facts {
    let mut names = BTreeMap::new();
    names.insert(COUNTER, "demo counter".to_string());
    names.insert(VALIDATOR, "P256Validator".to_string());
    names.insert(POLICY, "AgentPolicy".to_string());
    names.insert(SIGNER, "P256Signer".to_string());
    Facts {
        names,
        demo_counter: Some(COUNTER),
        policy_modules: vec![POLICY],
        payee_policy_modules: vec![POLICY],
        trading_policy_modules: vec![POLICY],
        id_policy_modules: vec![POLICY],
        shape_policy_modules: vec![POLICY],
        face_policy_modules: vec![POLICY],
        carry_policy_modules: BTreeMap::from([(POLICY, None)]),
        total_policy_modules: vec![POLICY],
        id_payee_policy_modules: vec![POLICY],
        gas_policy_modules: if gas { vec![POLICY] } else { vec![] },
        signer_modules: vec![SIGNER],
        tokens: BTreeMap::from([(USD, Token { symbol: "USDC".into(), decimals: 6, domain: B256::repeat_byte(9) })]),
        ..Facts::default()
    }
}

/// The counter's `increment`, a limit on USDC paid to `usd_payees` (or to
/// nobody), and the paymasters `named`.
fn pdata(named: Vec<(Address, Address, u128)>, usd_payees: Option<Vec<Address>>) -> Bytes {
    pdata_of(10u128.pow(16), named, usd_payees, None, &Totals::default())
}

/// The same with its native budget, a token as the native one's ERC-20 face, and totals.
fn pdata_of(budget: u128, named: Vec<(Address, Address, u128)>, usd_payees: Option<Vec<Address>>, face: Option<(Address, u8)>, totals: &Totals) -> Bytes {
    let params = PolicyParams {
        targets: vec![COUNTER],
        selectors: vec![FixedBytes::from(INCREMENT)],
        max_value_per_op: 0,
        budget,
        valid_until: NOW + 86_400,
        tokens: vec![(USD, 5_000_000, 8_000_000, B256::ZERO)],
        valid_after: 0,
        payees: usd_payees.map(|l| vec![(USD, l)]).unwrap_or_default(),
    };
    let gas = Gas { max_fee_per_gas: 1_000_000_000_000, paymasters: named };
    // a total needs a period
    let trading = Trading { period: if totals.is_none() { 0 } else { 86_400 }, ..Default::default() };
    kernel::permission_data_gassed(POLICY, &params, &trading, &[], face, None, totals, Some(&gas), SIGNER, &key(2))
}

fn init_of(pdata: &Bytes) -> Vec<u8> {
    Vec::<Bytes>::abi_decode(pdata).unwrap()[0][22..].to_vec()
}

fn open(pdata: Bytes, gas_known: bool) -> Review {
    open_on(pdata, &facts(gas_known))
}

fn open_on(pdata: Bytes, f: &Facts) -> Review {
    open_with(pdata, vec![], f)
}

/// The operation that installs the mandate, with `approvals` after it:
/// `(token, spender, amount)`.
fn open_with(pdata: Bytes, approvals: Vec<(Address, Address, U256)>, f: &Facts) -> Review {
    let perm = FixedBytes::from([0x70, 0x6d, 0x73, 0x31]);
    let mut calls = vec![
        (ACCOUNT, U256::ZERO, kernel::install_permission_calldata(perm, pdata, 1)),
        (ACCOUNT, U256::ZERO, kernel::grant_execute_calldata(perm)),
    ];
    calls.extend(approvals.into_iter().map(|(token, spender, amount)| {
        (token, U256::ZERO, Bytes::from([&[0x09u8, 0x5e, 0xa7, 0xb3][..], &(spender, amount).abi_encode()].concat()))
    }));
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
    let bytes = SignRequest::new(&op, ENTRY, 31337, NOW + 120, None, BTreeMap::new(), None).to_bytes();
    let mut enrolled = EnrolledAccount::new(31337, ENTRY, ACCOUNT);
    enrolled.validator = Some(VALIDATOR);
    open_request(&bytes, &commitment(&bytes), NOW, &[enrolled], f)
}

fn place() -> MandatePlace {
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

fn paymaster_rows(r: &Review) -> Vec<String> {
    let t = r.text();
    assert!(!matches!(r.verdict, Verdict::Refuse(_)), "{t}");
    t.lines().filter(|l| l.contains("Paymaster: ")).map(str::to_string).collect()
}

fn refused(r: &Review, why: &str) {
    assert!(matches!(&r.verdict, Verdict::Refuse(m) if m.contains(why)), "{why}: {:?}", r.verdict);
}

/// A sponsor and a token paymaster: each shown with what it may bill.
#[test]
fn each_paymaster_is_shown_with_what_it_bills() {
    let review = open(pdata(vec![(SPONSOR, Address::ZERO, 0), (BILLER, USD, 4_000_000_000)], None), true);
    // the billed token is paid to nobody by the agent, and both rows say their part
    assert!(review.text().contains("none — paid to nobody"), "{}", review.text());
    let rows = paymaster_rows(&review);
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert!(rows[0].contains("a sponsor, for which this mandate charges nothing. It could still take a token the account gives it an allowance of"), "{rows:?}");
    assert!(rows[1].contains(" for gas. Each operation through it is charged") && rows[1].contains("at 4000 USDC per ETH"), "{rows:?}");
    assert!(rows[1].contains("bounded by the allowance the owner gives it"), "{rows:?}");
    // the same mandate on a module not known to take the form: refused
    refused(&open(pdata(vec![(SPONSOR, Address::ZERO, 0)], None), false), "not known to take");
}

/// What a paymaster takes goes through its allowance, past the mandate's
/// charge (#561): of the token it bills, one budget at most; of any other,
/// and to a sponsor, none. Taking one back is always fine.
#[test]
fn an_allowance_to_a_paymaster_is_one_budget_of_what_it_bills() {
    let other = Address::repeat_byte(0x77);
    let mandate = || pdata(vec![(SPONSOR, Address::ZERO, 0), (BILLER, USD, 4_000_000_000)], None);
    let with = |approvals: Vec<(Address, Address, U256)>| open_with(mandate(), approvals, &facts(true));
    let units = |n: u64| U256::from(n);
    // the budget is 8 USDC: that much is what goes with the mandate, and it is one plain row
    let r = with(vec![(USD, BILLER, units(8_000_000))]);
    let t = r.text();
    assert_eq!(r.verdict, Verdict::Sign, "{t}");
    let row = t.lines().find(|l| l.contains("Allowance to the paymaster: ")).unwrap_or_else(|| panic!("{t}"));
    assert!(row.contains("may take 8 USDC for gas: at most one budget of this token") && !row.contains('!'), "{row}");
    assert!(!t.contains("ERC-20 approve"), "{t}");
    // a unit more, no bound at all, another token, and any allowance to the sponsor
    for (approval, why) in [
        ((USD, BILLER, units(8_000_001)), "more than that token's budget"),
        ((USD, BILLER, U256::MAX), "more than that token's budget"),
        ((other, BILLER, units(1)), "and gives it an allowance of"),
        ((USD, SPONSOR, units(1)), "as a sponsor, for which nothing is charged"),
        ((other, SPONSOR, units(1)), "as a sponsor, for which nothing is charged"),
    ] {
        refused(&with(vec![approval]), why);
        // wherever in the batch it stands
        refused(&with(vec![(USD, BILLER, units(8_000_000)), approval]), why);
    }
    // taken back, from either
    let r = with(vec![(USD, SPONSOR, units(0)), (USD, BILLER, units(0))]);
    let t = r.text();
    assert_eq!(r.verdict, Verdict::Sign, "{t}");
    assert_eq!(t.lines().filter(|l| l.contains("Allowance to the paymaster: ") && l.contains("taken back")).count(), 2, "{t}");
    // an allowance to an address that is no paymaster of the mandate is what it was: shown in bold, not refused
    assert!(with(vec![(USD, other, units(1))]).text().contains("! ERC-20 approve: "));
}

/// The seven-word form, which no paymaster's place is in.
fn seven_words(budget: u128) -> Bytes {
    let params = PolicyParams {
        targets: vec![COUNTER],
        selectors: vec![FixedBytes::from(INCREMENT)],
        max_value_per_op: 0,
        budget,
        valid_until: NOW + 86_400,
        tokens: vec![],
        valid_after: 0,
        payees: vec![],
    };
    kernel::permission_data(POLICY, &params, SIGNER, &key(2))
}

/// A mandate that names no paymaster, on a module that holds the form: the
/// account pays its own gas, and the screen says so.
#[test]
fn none_named_reads_as_the_account_paying() {
    let rows = paymaster_rows(&open(seven_words(10u128.pow(16)), true));
    assert!(rows.len() == 1 && rows[0].contains("none: the account pays its own gas"), "{rows:?}");
}

const FREE: &str = "The one exception is an operation that offers a price of 0 per gas: whoever sends it pays for it";

/// The row under a budget of 0, which is the one after "Budget", from a review with no warning.
fn zero_row(r: &Review, native: &str) -> String {
    let t = r.text();
    assert_eq!(r.verdict, Verdict::Sign, "{t}");
    let mut lines = t.lines().skip_while(|l| !l.ends_with(&format!("Budget: 0 {native}")));
    assert!(lines.next().is_some(), "{t}");
    lines.next().unwrap().trim_start().to_string()
}

/// A native budget of 0: the gas the account pays itself is charged to it, so
/// the row under it says that the agent needs a paymaster, and which.
#[test]
fn a_zero_budget_says_what_pays_for_the_gas() {
    let none = Totals::default();
    let start = "the account pays no gas for the agent and sends no ETH as value,";
    // the mandate names paymasters: through one of them
    let named = pdata_of(0, vec![(SPONSOR, Address::ZERO, 0), (BILLER, USD, 4_000_000_000)], None, None, &none);
    let r = open(named, true);
    assert_eq!(zero_row(&r, "ETH"), format!("Zero budget: {start} so each operation of the agent must go through a paymaster named below. {FREE}"));
    assert_eq!(paymaster_rows(&r).len(), 2);
    // it names none, on a module that holds the list, in a form with a place for one before it and in the shortest:
    // the agent can do nothing. In bold, and signed without a warning
    for data in [pdata_of(0, vec![], None, None, &none), seven_words(0)] {
        let r = open(data, true);
        assert_eq!(zero_row(&r, "ETH"), format!("! Zero budget: {start} and this mandate names no paymaster, so the agent can do nothing. {FREE}"));
        assert!(paymaster_rows(&r)[0].ends_with("Paymaster: none: an operation through a paymaster is refused"), "{}", r.text());
    }
    // a module not known to hold the list: a paymaster, and which cannot be said
    let r = open(seven_words(0), false);
    assert_eq!(
        zero_row(&r, "ETH"),
        format!("Zero budget: {start} so each operation of the agent must go through a paymaster. This policy module is not known to hold a list of them, so this review cannot say which. {FREE}")
    );
    assert!(paymaster_rows(&r).is_empty());
}

/// Where the chain's gas token is an ERC-20 too and the mandate counts it as
/// one budget, a bill in it is charged to the budget of 0: such a paymaster is
/// no way out. The rows name the chain's own gas token.
#[test]
fn a_zero_budget_refuses_a_bill_in_the_native_token() {
    let chain = Facts { native: Some(Native { symbol: "USDC".into(), token: Some(USD) }), ..facts(true) };
    let start = "the account pays no gas for the agent and sends no USDC as value,";
    let row = |named, face| zero_row(&open_on(pdata_of(0, named, None, face, &Totals::default()), &chain), "USDC");
    let (sponsor, biller, face) = ((SPONSOR, Address::ZERO, 0), (BILLER, USD, 1_000_000), Some((USD, 6)));
    assert_eq!(
        row(vec![biller], face),
        format!("! Zero budget: {start} and each paymaster this mandate names bills USDC, which counts against this budget too, so the agent can do nothing. {FREE}")
    );
    assert_eq!(
        row(vec![sponsor, biller], face),
        format!("Zero budget: {start} so each operation of the agent must go through a paymaster named below, and not one that bills USDC, which counts against this budget too. {FREE}")
    );
    // only a sponsor, or a mandate that counts the token apart: any paymaster it names
    for (named, face) in [(vec![sponsor], face), (vec![biller], None)] {
        assert_eq!(row(named, face), format!("Zero budget: {start} so each operation of the agent must go through a paymaster named below. {FREE}"));
    }
}

/// AK8-09: the totals rules hold for the twenty-three-word form as for the twenty-one
/// (the policy holds them from that form on): what the policy refuses at install is
/// refused here, not shown as a mandate that installs.
#[test]
fn the_paymaster_form_is_held_to_the_totals_rules() {
    let with = |period: u32, totals: Totals| {
        let params = PolicyParams {
            targets: vec![COUNTER],
            selectors: vec![FixedBytes::from(INCREMENT)],
            max_value_per_op: 0,
            budget: 10u128.pow(16),
            valid_until: NOW + 86_400,
            tokens: vec![(USD, 5_000_000, 8_000_000, B256::ZERO)],
            valid_after: 0,
            payees: vec![],
        };
        let gas = Gas { max_fee_per_gas: 1_000_000_000_000, paymasters: vec![(SPONSOR, Address::ZERO, 0)] };
        let trading = Trading { period, ..Default::default() };
        open(kernel::permission_data_gassed(POLICY, &params, &trading, &[], None, None, &totals, Some(&gas), SIGNER, &key(2)), true)
    };
    let r = with(86_400, Totals { native: 10u128.pow(16), tokens: vec![(USD, 8_000_000)], ids: vec![] });
    assert!(!matches!(r.verdict, Verdict::Refuse(_)), "{:?}", r.verdict);
    assert!(r.text().contains("Token total"), "{}", r.text());
    refused(&with(0, Totals { native: 10u128.pow(16), tokens: vec![], ids: vec![] }), "no budget period");
    refused(&with(86_400, Totals { native: 10u128.pow(16) - 1, tokens: vec![], ids: vec![] }), "below its native budget");
    refused(&with(86_400, Totals { native: 0, tokens: vec![(USD, 7_999_999)], ids: vec![] }), "below its budget");
    refused(&with(86_400, Totals { native: 0, tokens: vec![(SPONSOR, 1)], ids: vec![] }), "no limit for it");
}

/// A native total does not change what a budget of 0 means: 0 in the install
/// data is no total, and one above 0 gives nothing past the budget.
#[test]
fn a_zero_budget_reads_the_same_under_a_total() {
    let under = |totals| open(pdata_of(0, vec![], None, None, &totals), true);
    let plain = zero_row(&under(Totals::default()), "ETH");
    let no_native = under(Totals { native: 0, tokens: vec![(USD, 9_000_000)], ids: vec![] });
    assert_eq!(zero_row(&no_native, "ETH"), plain);
    assert!(!no_native.text().contains(" Total: ") && no_native.text().contains("Token total: "), "{}", no_native.text());
    let native = under(Totals { native: 10u128.pow(18), tokens: vec![], ids: vec![] });
    assert_eq!(zero_row(&native, "ETH"), plain);
    assert!(native.text().contains("the native budget at most 0 ETH"), "{}", native.text());
}

/// A budget above 0, by one wei too: its row as it was, and none under it.
#[test]
fn a_budget_above_zero_has_no_such_row() {
    for (budget, shown) in [(1, "Budget: 0.000000000000000001 ETH"), (10u128.pow(16), "Budget: 0.01 ETH")] {
        for gas in [true, false] {
            let t = open(seven_words(budget), gas).text();
            let after = t.lines().skip_while(|l| l.trim_start() != shown).nth(1).unwrap_or_else(|| panic!("{t}"));
            assert!(after.trim_start().starts_with("Valid from: ") && !t.contains("Zero budget"), "{t}");
        }
    }
}

/// What the policy refuses at install, the review refuses: one case each.
#[test]
fn what_the_policy_refuses_the_review_refuses() {
    let read = |data: Bytes| mandate_terms(&init_of(&data), &place(), &|a| a.to_string());
    let terms = read(pdata(vec![(SPONSOR, Address::ZERO, 0), (BILLER, USD, 1)], None)).unwrap();
    assert_eq!(terms.paymasters, vec![(SPONSOR, Address::ZERO, 0), (BILLER, USD, 1)]);
    let five: Vec<_> = (1..=5u8).map(|i| (Address::repeat_byte(i), Address::ZERO, 0)).collect();
    for (named, payees, why) in [
        (five, None, "more than four"),
        (vec![(Address::ZERO, Address::ZERO, 0)], None, "the zero address, the account, the policy"),
        (vec![(ACCOUNT, Address::ZERO, 0)], None, "the zero address, the account, the policy"),
        (vec![(POLICY, Address::ZERO, 0)], None, "the zero address, the account, the policy"),
        (vec![(SPONSOR, Address::ZERO, 0), (SPONSOR, Address::ZERO, 0)], None, "named twice"),
        (vec![(SPONSOR, Address::ZERO, 1)], None, "a price without a token"),
        (vec![(BILLER, USD, 0)], None, "a token without a price"),
        (vec![(BILLER, COUNTER, 1)], None, "which this mandate does not limit"),
        (vec![(BILLER, USD, 1)], Some(vec![SPONSOR]), "whose payee list does not name it"),
    ] {
        assert!(read(pdata(named, payees)).unwrap_err().contains(why), "{why}");
    }
    // on the list it is read
    assert_eq!(read(pdata(vec![(BILLER, USD, 1)], Some(vec![BILLER]))).unwrap().paymasters.len(), 1);
    // a price past 88 bits, and the form with none
    let mut wide = init_of(&pdata(vec![(BILLER, USD, 1)], None));
    let at = wide.len() - 32;
    let past: U256 = U256::from(1u8) << 88usize;
    wide[at..].copy_from_slice(&past.to_be_bytes::<32>());
    assert!(mandate_terms(&wide, &place(), &|a| a.to_string()).unwrap_err().contains("past 88 bits"));
    // the form with its list emptied: its count 0, its one entry cut
    let mut none = init_of(&pdata(vec![(SPONSOR, Address::ZERO, 0)], None));
    let count = none.len() - 128;
    none[count..count + 32].copy_from_slice(&[0u8; 32]);
    none.truncate(count + 32);
    assert!(mandate_terms(&none, &place(), &|a| a.to_string()).is_err());
}
