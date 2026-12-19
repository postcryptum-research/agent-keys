//! A ceiling on the price per gas in the mandate (#514): the twenty-two-word
//! form, the twenty-one with `maxFeePerGas` after it. The review shows the
//! ceiling, takes it only to a policy module it knows to hold one, refuses a
//! ceiling of 0 or past 64 bits as the policy does, and says "no ceiling"
//! for a mandate of a shorter form.

use std::collections::BTreeMap;

use alloy_primitives::{address, Address, Bytes, FixedBytes, U256};
use alloy_sol_types::SolValue;
use hw_signer::PublicKey;
use owner_core::kernel::{self, Gas, PolicyParams, Totals, Trading};
use owner_core::request::{commitment, SignRequest};
use owner_core::review::{mandate_terms, open_request, EnrolledAccount, Facts, MandatePlace, Review, Verdict};
use owner_core::user_op::PackedUserOp;

const ENTRY: Address = address!("0000000071727De22E5E9d8BAf0edAc6f37da032");
const ACCOUNT: Address = address!("D62Dd4afD4e77cDFA6f8eaD1D2655745cF5af628");
const COUNTER: Address = address!("1000000000000000000000000000000000000001");
const VALIDATOR: Address = address!("2000000000000000000000000000000000000002");
const POLICY: Address = address!("4000000000000000000000000000000000000004");
const SIGNER: Address = address!("5000000000000000000000000000000000000005");
const NOW: u64 = 1_800_000_000;
const INCREMENT: [u8; 4] = [0xd0, 0x9d, 0xe0, 0x8a];

fn key(n: u8) -> PublicKey {
    let sk = p256::ecdsa::SigningKey::from_bytes(&[n; 32].into()).unwrap();
    let p = sk.verifying_key().to_sec1_point(false);
    PublicKey { x: p.x().unwrap().as_slice().try_into().unwrap(), y: p.y().unwrap().as_slice().try_into().unwrap() }
}

/// A build that knows `POLICY` as one taking every form, and, with `gas`,
/// the twenty-two-word one.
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
        ..Facts::default()
    }
}

fn params() -> PolicyParams {
    PolicyParams {
        targets: vec![COUNTER],
        selectors: vec![FixedBytes::from(INCREMENT)],
        max_value_per_op: 0,
        budget: 10u128.pow(16),
        valid_until: NOW + 86_400,
        tokens: vec![],
        valid_after: 0,
        payees: vec![],
    }
}

fn pdata(gas: Option<u64>, totals: &Totals, period: u32) -> Bytes {
    let trading = Trading { period, ..Trading::default() };
    let gas = gas.map(|max_fee_per_gas| Gas { max_fee_per_gas, paymasters: vec![] });
    kernel::permission_data_gassed(POLICY, &params(), &trading, &[], None, None, totals, gas.as_ref(), SIGNER, &key(2))
}

/// The policy entry's init bytes, behind `flag(2) ‖ module(20)`.
fn init_of(pdata: &Bytes) -> Vec<u8> {
    Vec::<Bytes>::abi_decode(pdata).unwrap()[0][22..].to_vec()
}

fn open(pdata: Bytes, gas_known: bool) -> Review {
    let perm = FixedBytes::from([0x67, 0x61, 0x73, 0x31]);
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

fn gas_row(r: &Review) -> String {
    let t = r.text();
    assert!(!matches!(r.verdict, Verdict::Refuse(_)), "{t}");
    let rows: Vec<&str> = t.lines().filter(|l| l.contains("Gas price: ")).collect();
    assert_eq!(rows.len(), 1, "{t}");
    rows[0].to_string()
}

fn refused(r: &Review, why: &str) {
    assert!(matches!(&r.verdict, Verdict::Refuse(m) if m.contains(why)), "{why}: {:?}", r.verdict);
}

/// The ceiling, in gwei and in wei, on a module that holds one; refused on a
/// module the build does not know to hold one, which refuses the form.
#[test]
fn the_ceiling_is_shown_and_goes_to_a_policy_that_holds_it() {
    let data = pdata(Some(2_000_000_000), &Totals::default(), 0);
    let row = gas_row(&open(data.clone(), true));
    assert!(row.contains("at most 2 gwei per gas (2000000000 wei)") && row.contains("offering more is refused"), "{row}");
    refused(&open(data, false), "ceiling on the price per gas");
}

/// A mandate of a shorter form names no ceiling, and the screen says so.
#[test]
fn a_shorter_form_says_no_ceiling() {
    let row = gas_row(&open(pdata(None, &Totals::default(), 0), true));
    assert!(row.contains("no ceiling"), "{row}");
}

/// What the policy refuses in the form, the review refuses: a ceiling of 0
/// or past 64 bits, a total without a period, bytes that are not the one
/// encoding. A total with a period, and none at all without one, read.
#[test]
fn what_the_policy_refuses_in_the_form_the_review_refuses() {
    let read = |init: &[u8]| mandate_terms(init, &place(), &|a| a.to_string());
    let good = init_of(&pdata(Some(7), &Totals::default(), 0));
    assert_eq!(read(&good).unwrap().max_fee_per_gas, 7);
    for word in [U256::ZERO, U256::from(u64::MAX) + U256::from(1)] {
        let mut bad = good.clone();
        bad[672..704].copy_from_slice(&word.to_be_bytes::<32>());
        assert!(read(&bad).unwrap_err().contains("gas price ceiling of 0 or past 64 bits"), "{word}");
    }
    let mut longer = good.clone();
    longer.push(0);
    assert!(read(&longer).unwrap_err().contains("not canonical"));
    let total = Totals { native: 10u128.pow(17), ..Totals::default() };
    assert!(read(&init_of(&pdata(Some(7), &total, 0))).unwrap_err().contains("no budget period"));
    let terms = read(&init_of(&pdata(Some(7), &total, 86_400))).unwrap();
    assert_eq!((terms.max_fee_per_gas, terms.totals.native), (7, 10u128.pow(17)));
    // and the head word says twenty-two
    assert_eq!(U256::from_be_slice(&good[..32]), U256::from(22 * 32));
}
