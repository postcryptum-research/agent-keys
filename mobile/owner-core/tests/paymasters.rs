//! The paymasters a mandate accepts (#514): the twenty-three-word form, the
//! twenty-two with `GasPaymaster[] paymasters` after it. The review shows
//! each, a sponsor that bills nothing or one that bills a limited token at a
//! price per native coin, says "none" for a mandate that names none on a
//! module that holds the form, and refuses what the policy refuses at
//! install, and a list for a module not known to hold one.

use std::collections::BTreeMap;

use alloy_primitives::{address, Address, Bytes, FixedBytes, B256, U256};
use alloy_sol_types::SolValue;
use hw_signer::PublicKey;
use owner_core::kernel::{self, Gas, PolicyParams, Totals, Trading};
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
    let params = PolicyParams {
        targets: vec![COUNTER],
        selectors: vec![FixedBytes::from(INCREMENT)],
        max_value_per_op: 0,
        budget: 10u128.pow(16),
        valid_until: NOW + 86_400,
        tokens: vec![(USD, 5_000_000, 8_000_000, B256::ZERO)],
        valid_after: 0,
        payees: usd_payees.map(|l| vec![(USD, l)]).unwrap_or_default(),
    };
    let gas = Gas { max_fee_per_gas: 1_000_000_000_000, paymasters: named };
    kernel::permission_data_gassed(POLICY, &params, &Trading::default(), &[], None, None, &Totals::default(), Some(&gas), SIGNER, &key(2))
}

fn init_of(pdata: &Bytes) -> Vec<u8> {
    Vec::<Bytes>::abi_decode(pdata).unwrap()[0][22..].to_vec()
}

fn open(pdata: Bytes, gas_known: bool) -> Review {
    let perm = FixedBytes::from([0x70, 0x6d, 0x73, 0x31]);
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
    open_request(&bytes, &commitment(&bytes), NOW, &[enrolled], &facts(gas_known))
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
    let rows = paymaster_rows(&open(pdata(vec![(SPONSOR, Address::ZERO, 0), (BILLER, USD, 4_000_000_000)], None), true));
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert!(rows[0].contains("a sponsor, which bills the account nothing"), "{rows:?}");
    assert!(rows[1].contains(" for gas. Each operation through it is charged") && rows[1].contains("at 4000 USDC per ETH"), "{rows:?}");
    assert!(rows[1].contains("bounded by the allowance the owner gives it"), "{rows:?}");
    // the same mandate on a module not known to take the form: refused
    refused(&open(pdata(vec![(SPONSOR, Address::ZERO, 0)], None), false), "not known to take");
}

/// A mandate that names no paymaster, on a module that holds the form: the
/// account pays its own gas, and the screen says so.
#[test]
fn none_named_reads_as_the_account_paying() {
    let mut data = None;
    let params = PolicyParams {
        targets: vec![COUNTER],
        selectors: vec![FixedBytes::from(INCREMENT)],
        max_value_per_op: 0,
        budget: 10u128.pow(16),
        valid_until: NOW + 86_400,
        tokens: vec![],
        valid_after: 0,
        payees: vec![],
    };
    data.get_or_insert(kernel::permission_data(POLICY, &params, SIGNER, &key(2)));
    let rows = paymaster_rows(&open(data.unwrap(), true));
    assert!(rows.len() == 1 && rows[0].contains("none: the account pays its own gas"), "{rows:?}");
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
