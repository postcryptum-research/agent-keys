//! A mandate cannot say "pay anyone" (#514). A token without a payee list
//! is paid to nobody, and the phone shows it so, only while the agent names
//! no recipient of it: no `transfer` or `transferFrom` of it on the
//! allow-list and no x402 in it. With either, the agent would pick who is
//! paid, and the install is refused. An approval, which the policy has the
//! agent withdraw in the same operation, is said beside "none".

use std::collections::BTreeMap;

use alloy_primitives::{address, Address, Bytes, FixedBytes, B256, U256};
use hw_signer::PublicKey;
use owner_core::kernel::{self, PolicyParams};
use owner_core::request::{commitment, SignRequest};
use owner_core::review::{open_request, EnrolledAccount, Facts, Review, Token, Verdict};
use owner_core::user_op::PackedUserOp;

const ENTRY: Address = address!("0000000071727De22E5E9d8BAf0edAc6f37da032");
const ACCOUNT: Address = address!("D62Dd4afD4e77cDFA6f8eaD1D2655745cF5af628");
const COUNTER: Address = address!("1000000000000000000000000000000000000001");
const VALIDATOR: Address = address!("2000000000000000000000000000000000000002");
const POLICY: Address = address!("4000000000000000000000000000000000000004");
const SIGNER: Address = address!("5000000000000000000000000000000000000005");
const USD: Address = address!("7000000000000000000000000000000000000007");
const PAYEE: Address = address!("000000000000000000000000000000000000bEEF");
const NOW: u64 = 1_800_000_000;
const INCREMENT: [u8; 4] = [0xd0, 0x9d, 0xe0, 0x8a];
/// `transfer`, `transferFrom`: the agent names the recipient.
const TRANSFERS: [[u8; 4]; 2] = [[0xa9, 0x05, 0x9c, 0xbb], [0x23, 0xb8, 0x72, 0xdd]];
/// `approve`, `increaseAllowance`: the agent names a spender for one operation.
const ALLOWANCES: [[u8; 4]; 2] = [[0x09, 0x5e, 0xa7, 0xb3], [0x39, 0x50, 0x93, 0x51]];
const DOMAIN: B256 = B256::repeat_byte(9);

fn key(n: u8) -> PublicKey {
    let sk = p256::ecdsa::SigningKey::from_bytes(&[n; 32].into()).unwrap();
    let p = sk.verifying_key().to_sec1_point(false);
    PublicKey { x: p.x().unwrap().as_slice().try_into().unwrap(), y: p.y().unwrap().as_slice().try_into().unwrap() }
}

/// A build that knows `POLICY` as a policy taking payee lists, and USDC with its signing domain.
fn facts() -> Facts {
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
        signer_modules: vec![SIGNER],
        tokens: BTreeMap::from([(USD, Token { symbol: "USDC".into(), decimals: 6, domain: DOMAIN })]),
        ..Facts::default()
    }
}

/// The counter's `increment`, a limit on USDC, `function` of USDC on the
/// allow-list where one is given, x402 in it with `x402`, and `payees`.
fn params(function: Option<[u8; 4]>, x402: bool, payees: Vec<(Address, Vec<Address>)>) -> PolicyParams {
    let mut targets = vec![COUNTER];
    let mut selectors = vec![FixedBytes::from(INCREMENT)];
    if let Some(f) = function {
        targets.push(USD);
        selectors.push(FixedBytes::from(f));
    }
    PolicyParams {
        targets,
        selectors,
        max_value_per_op: 0,
        budget: 0,
        valid_until: NOW + 86_400,
        tokens: vec![(USD, 1_000_000, 10_000_000, if x402 { DOMAIN } else { B256::ZERO })],
        valid_after: 0,
        payees,
    }
}

fn open(p: &PolicyParams) -> Review {
    let perm = FixedBytes::from([0x6e, 0x6f, 0x6e, 0x65]);
    let pdata = kernel::permission_data(POLICY, p, SIGNER, &key(2));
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
    open_request(&bytes, &commitment(&bytes), NOW, &[enrolled], &facts())
}

fn refused(r: &Review, why: &[&str]) {
    match &r.verdict {
        Verdict::Refuse(m) => assert!(why.iter().all(|w| m.contains(w)), "{why:?}: {m}"),
        other => panic!("{why:?}: not refused, {other:?}\n{}", r.text()),
    }
}

fn payee_row(r: &Review) -> String {
    let t = r.text();
    assert!(!matches!(r.verdict, Verdict::Refuse(_)), "{t}");
    let rows: Vec<&str> = t.lines().filter(|l| l.contains("Token payee: ")).collect();
    assert_eq!(rows.len(), 1, "{t}");
    rows[0].to_string()
}

/// No list, and nothing of the agent's reaches the token: "none", paid to
/// nobody, the venue-only form of before #514. With an approval of it on the
/// allow-list it is "none" still, and the row says what an approval reaches.
#[test]
fn a_token_nothing_reaches_reads_as_paid_to_nobody() {
    let row = payee_row(&open(&params(None, false, vec![])));
    assert!(row.contains("none — paid to nobody: the mandate lists no function") && !row.contains("anyone"), "{row}");
    for f in ALLOWANCES {
        let row = payee_row(&open(&params(Some(f), false, vec![])));
        assert!(row.contains("none — paid to nobody") && row.contains("for one operation only, withdrawn in that operation"), "{row}");
    }
}

/// No list and `transfer` or `transferFrom` of the token on the allow-list:
/// the agent would name the recipient. Refused, naming the function and the
/// token; with a list the same mandate is shown.
#[test]
fn an_open_list_beside_a_transfer_of_the_token_is_refused() {
    for f in TRANSFERS {
        refused(&open(&params(Some(f), false, vec![])), &["lets the agent call", "on 0x7000000000000000000000000000000000000007", "without a payee list"]);
        let r = open(&params(Some(f), false, vec![(USD, vec![PAYEE])]));
        assert!(!matches!(r.verdict, Verdict::Refuse(_)), "{:?}", r.verdict);
        assert!(r.text().contains("only to 0x000000000000000000000000000000000000bEEF"), "{}", r.text());
    }
}

/// No list and x402 in the token: the agent would pay any seller a server
/// names. Refused; with the sellers listed the same mandate is shown.
#[test]
fn an_open_list_beside_x402_is_refused() {
    refused(&open(&params(None, true, vec![])), &["pay x402 in", "without a payee list"]);
    let r = open(&params(None, true, vec![(USD, vec![PAYEE])]));
    assert!(!matches!(r.verdict, Verdict::Refuse(_)), "{:?}", r.verdict);
    let t = r.text();
    assert!(t.contains("x402 payments allowed") && t.contains("only to 0x000000000000000000000000000000000000bEEF"), "{t}");
}
