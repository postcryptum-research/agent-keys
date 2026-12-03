//! The phone's review of a venue of rules (`CallRulesDecoder`) says which
//! functions charge nothing (#282): a function with no charged word is one
//! whose calls count against no budget. The row is in bold and the verdict
//! carries a warning, so the owner sees that the mandate does not bound it.
//! A function that charges a token gets neither.

use std::collections::BTreeMap;

use alloy_primitives::{address, keccak256, Address, Bytes, FixedBytes, B256, U256};
use hw_signer::PublicKey;
use owner_core::kernel::{self, PolicyParams, Trading, WordRule};
use owner_core::request::{commitment, SignRequest};
use owner_core::review::{open_request, EnrolledAccount, Facts, Review, Venue, VenueKind, Verdict};
use owner_core::user_op::PackedUserOp;

const ENTRY: Address = address!("0000000071727De22E5E9d8BAf0edAc6f37da032");
const ACCOUNT: Address = address!("D62Dd4afD4e77cDFA6f8eaD1D2655745cF5af628");
const VALIDATOR: Address = address!("2000000000000000000000000000000000000002");
const POLICY: Address = address!("4000000000000000000000000000000000000004");
const SIGNER: Address = address!("5000000000000000000000000000000000000005");
const USD: Address = address!("7000000000000000000000000000000000000007");
const POOL_DECODER: Address = address!("9a0000000000000000000000000000000000009a");
const POOL: Address = address!("9b0000000000000000000000000000000000009b");
const POOL_CODE: B256 = B256::repeat_byte(0x9a);
const SUPPLY: [u8; 4] = [0x61, 0x7b, 0xa0, 0x37];
const WITHDRAW: [u8; 4] = [0x69, 0x32, 0x8d, 0xec];
const NOW: u64 = 1_800_000_000;

const ROW: &str = "! Charged: nothing — this call counts against no budget";
const WARNING: &str = "some calls at Lending pool are charged to no budget";

fn key(n: u8) -> PublicKey {
    let sk = p256::ecdsa::SigningKey::from_bytes(&[n; 32].into()).unwrap();
    let p = sk.verifying_key().to_sec1_point(false);
    PublicKey { x: p.x().unwrap().as_slice().try_into().unwrap(), y: p.y().unwrap().as_slice().try_into().unwrap() }
}

/// A build that knows the policy, the dollar token and one venue of rules:
/// calls at a lending pool, which is the venue's contract and the spender.
fn facts() -> Facts {
    let mut names = BTreeMap::new();
    names.insert(VALIDATOR, "P256Validator".to_string());
    names.insert(POLICY, "AgentPolicy".to_string());
    names.insert(SIGNER, "P256Signer".to_string());
    names.insert(USD, "USDC".to_string());
    names.insert(POOL, "Lending pool".to_string());
    let mut venues = BTreeMap::new();
    venues.insert(
        POOL_DECODER,
        Venue { name: "Lending pool".into(), kind: VenueKind::CallRules, code_hash: POOL_CODE, place: POOL, spender: POOL },
    );
    Facts {
        names,
        venues,
        policy_modules: vec![POLICY],
        payee_policy_modules: vec![POLICY],
        signer_modules: vec![SIGNER],
        trading_policy_modules: vec![POLICY],
        ..Facts::default()
    }
}

/// The policy's own registration function allowed, and a limit on the dollar token.
fn params() -> PolicyParams {
    PolicyParams {
        targets: vec![POLICY],
        selectors: vec![FixedBytes::from([0x27, 0xdd, 0xae, 0x76])],
        max_value_per_op: 0,
        budget: 10u128.pow(16),
        valid_until: NOW + 30 * 86_400,
        tokens: vec![(USD, 200_000_000, 1_000_000_000, B256::ZERO)],
        valid_after: 0,
        payees: vec![],
    }
}

fn word(a: Address) -> U256 {
    U256::from_be_slice(a.as_slice())
}

/// A supply of the dollar token for the account, charged to its budget.
fn supply() -> kernel::RuledFunction {
    (FixedBytes::from(SUPPLY), vec![WordRule::IsValue(word(USD)), WordRule::Charged(USD), WordRule::IsAccount, WordRule::IsValue(U256::ZERO)])
}

/// A withdrawal of the dollar token to the account, of a fixed amount: every
/// word is pinned, and none is charged.
fn withdrawal() -> kernel::RuledFunction {
    (FixedBytes::from(WITHDRAW), vec![WordRule::IsValue(word(USD)), WordRule::AtMost(U256::from(1_000_000u64)), WordRule::IsAccount])
}

/// The owner's operation that installs a mandate with the pool as its one
/// venue under `config`, as the phone opens it with the config beside it.
fn open(functions: &[kernel::RuledFunction]) -> Review {
    let config = kernel::call_rules_config(functions);
    let trading = Trading { period: 86_400, venues: vec![(POOL_DECODER, POOL_CODE, keccak256(&config))], ids: vec![] };
    let perm = FixedBytes::from([0x72, 0x75, 0x6c, 0x65]);
    let pdata = kernel::permission_data_with_trading(POLICY, &params(), &trading, SIGNER, &key(2));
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
    let bytes = SignRequest::new(&op, ENTRY, 31337, NOW + 120, None, BTreeMap::new(), None).with_venue_configs(vec![config]).to_bytes();
    let mut enrolled = EnrolledAccount::new(31337, ENTRY, ACCOUNT);
    enrolled.validator = Some(VALIDATOR);
    open_request(&bytes, &commitment(&bytes), NOW, &[enrolled], &facts())
}

/// A rule set whose every function charges a token: no row, no warning.
#[test]
fn a_function_that_charges_a_token_is_not_warned_about() {
    let r = open(&[supply()]);
    let t = r.text();
    assert_eq!(r.verdict, Verdict::Sign, "{t}");
    assert!(t.contains("Argument 2: an amount of"), "{t}");
    assert!(!t.contains(ROW), "{t}");
}

/// A function with no charged word: the row in bold under that function, and
/// a warning in the verdict.
#[test]
fn a_function_that_charges_nothing_is_shown_and_warned_about() {
    let r = open(&[withdrawal()]);
    let t = r.text();
    assert_eq!(r.verdict, Verdict::SignWithWarnings(vec![WARNING.to_string()]), "{t}");
    assert_eq!(t.matches(ROW).count(), 1, "{t}");
    // nothing is charged at this venue, so the rows of a charge are absent
    assert!(!t.contains("A call is charged") && !t.contains("Tokens are taken by"), "{t}");
}

/// Both in one rule set: the row follows the function that charges nothing
/// and not the one that charges, and the venue is warned about once.
#[test]
fn only_the_function_that_charges_nothing_carries_the_row() {
    let r = open(&[supply(), withdrawal()]);
    let t = r.text();
    assert_eq!(r.verdict, Verdict::SignWithWarnings(vec![WARNING.to_string()]), "{t}");
    assert_eq!(t.matches(ROW).count(), 1, "{t}");
    let (of_supply, of_withdrawal) = t.split_at(t.find("May call: 0x69328dec").expect("the withdrawal's row"));
    assert!(!of_supply.contains(ROW), "{t}");
    assert!(of_withdrawal.contains(ROW), "{t}");
    assert!(t.contains("A call is charged"), "{t}");
}
