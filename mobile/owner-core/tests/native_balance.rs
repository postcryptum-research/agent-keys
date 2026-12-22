//! Where the chain's gas token is also an ERC-20 (Arc's USDC), what the
//! phone says a payee list for that token does not hold (#283, item 4): the
//! gas, paid from the same balance to whoever bundles the operation, within
//! the native budget. And the gas token the CLI names in its messages.

use std::collections::BTreeMap;

use alloy_primitives::{address, Address, Bytes, FixedBytes, B256, U256};
use hw_signer::PublicKey;
use owner_core::kernel::{self, PolicyParams, Trading};
use owner_core::request::{commitment, SignRequest};
use owner_core::review::{open_request, EnrolledAccount, Facts, Native, Review, Verdict};
use owner_core::user_op::PackedUserOp;

const ENTRY: Address = address!("0000000071727De22E5E9d8BAf0edAc6f37da032");
const ACCOUNT: Address = address!("D62Dd4afD4e77cDFA6f8eaD1D2655745cF5af628");
const VALIDATOR: Address = address!("2000000000000000000000000000000000000002");
const POLICY: Address = address!("4000000000000000000000000000000000000004");
const SIGNER: Address = address!("5000000000000000000000000000000000000005");
const USD: Address = address!("7000000000000000000000000000000000000007");
const PAYEE: Address = address!("000000000000000000000000000000000000bEEF");
const OTHER: Address = address!("3000000000000000000000000000000000000003");
const NOW: u64 = 1_800_000_000;
const CLAUSE: &str = "The payee list for that token holds its transfers, approvals and x402 payments only: the gas is paid from the same balance to whoever bundles the operation, within the native budget above, and no payee list holds that";

fn key(n: u8) -> PublicKey {
    let sk = p256::ecdsa::SigningKey::from_bytes(&[n; 32].into()).unwrap();
    let p = sk.verifying_key().to_sec1_point(false);
    PublicKey { x: p.x().unwrap().as_slice().try_into().unwrap(), y: p.y().unwrap().as_slice().try_into().unwrap() }
}

/// A chain whose gas token is USDC, as Arc's, with a policy that takes payee lists and a face.
fn arc() -> Facts {
    let mut names = BTreeMap::new();
    names.insert(VALIDATOR, "P256Validator".to_string());
    names.insert(POLICY, "AgentPolicy".to_string());
    names.insert(SIGNER, "P256Signer".to_string());
    Facts {
        names,
        policy_modules: vec![POLICY],
        payee_policy_modules: vec![POLICY],
        signer_modules: vec![SIGNER],
        face_policy_modules: vec![POLICY],
        native: Some(Native { symbol: "USDC".into(), token: Some(USD) }),
        ..Facts::default()
    }
}

/// `transfer` of USD with its payee list; without a list, no function of it,
/// paid to nobody (#514), and a call of another contract.
fn params(payees: Vec<(Address, Vec<Address>)>) -> PolicyParams {
    let (target, selector) = if payees.is_empty() { (OTHER, [0xd0, 0x9d, 0xe0, 0x8a]) } else { (USD, [0xa9, 0x05, 0x9c, 0xbb]) };
    let (targets, selectors) = (vec![target], vec![FixedBytes::from(selector)]);
    PolicyParams {
        targets,
        selectors,
        max_value_per_op: 10u128.pow(17),
        budget: 10u128.pow(18),
        valid_until: NOW + 30 * 86_400,
        tokens: vec![(USD, 1_000_000, 10_000_000, B256::ZERO)],
        valid_after: 0,
        payees,
    }
}

fn open_install(pdata: Bytes, f: &Facts) -> Review {
    let perm = FixedBytes::from([0x61, 0x72, 0x63, 0x31]);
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
    let bytes = SignRequest::new(&op, ENTRY, 5042002, NOW + 120, None, BTreeMap::new(), None).to_bytes();
    let mut enrolled = EnrolledAccount::new(5042002, ENTRY, ACCOUNT);
    enrolled.validator = Some(VALIDATOR);
    open_request(&bytes, &commitment(&bytes), NOW, &[enrolled], f)
}

fn text(face: Option<(Address, u8)>, payees: Vec<(Address, Vec<Address>)>) -> String {
    let pdata = kernel::permission_data_faced(POLICY, &params(payees), &Trading::default(), &[], face, SIGNER, &key(2));
    let r = open_install(pdata, &arc());
    assert!(!matches!(r.verdict, Verdict::Refuse(_)), "{:?}", r.verdict);
    r.text()
}

/// A payee list for the gas token: both notes on the one balance say what
/// the list does not hold. (House rule 2: without the clause, both fail.)
#[test]
fn a_payee_list_for_the_gas_token_does_not_hold_the_gas() {
    let listed = vec![(USD, vec![PAYEE])];
    let t = text(None, listed.clone());
    assert!(t.contains("! One balance:") && t.contains(CLAUSE), "{t}");
    let t = text(Some((USD, 6)), listed);
    assert!(t.contains("! One budget:") && t.contains(CLAUSE), "{t}");
}

/// No list: nothing is said of one.
#[test]
fn without_a_list_nothing_is_said_of_one() {
    let t = text(None, vec![]);
    assert!(t.contains("! One balance:") && !t.contains("payee list for that token"), "{t}");
    let t = text(Some((USD, 6)), vec![]);
    assert!(t.contains("! One budget:") && !t.contains("payee list for that token"), "{t}");
}

/// The gas token the CLI names when an account cannot pay for its
/// deployment: USDC on Arc, tBNB on BNB Smart Chain testnet, ETH elsewhere.
#[test]
fn the_gas_token_is_named_by_chain() {
    assert_eq!(owner_core::facts::for_chain(5042002).native_symbol(), "USDC");
    assert_eq!(owner_core::facts::for_chain(97).native_symbol(), "tBNB");
    for chain in [84532, 11155111, 421614] {
        assert_eq!(owner_core::facts::for_chain(chain).native_symbol(), "ETH", "{chain}");
    }
}
