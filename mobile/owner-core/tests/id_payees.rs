//! An ERC-6909 id is paid to a list or to nobody, as a token is (#514). Its
//! list is named by the id's `idAsset` in the payee lists. Beside ERC-6909's
//! `transfer` or `transferFrom` of its contract an id without a list is
//! refused, since the agent would name the receiver; with `approve` alone
//! it reads "none". A list goes only to a policy module known to take it.

use std::collections::BTreeMap;

use alloy_primitives::{address, Address, Bytes, FixedBytes, U256};
use hw_signer::PublicKey;
use owner_core::kernel::{self, PolicyParams, Trading};
use owner_core::request::{commitment, SignRequest};
use owner_core::review::{open_request, EnrolledAccount, Facts, Review, Verdict};
use owner_core::user_op::PackedUserOp;

const ENTRY: Address = address!("0000000071727De22E5E9d8BAf0edAc6f37da032");
const ACCOUNT: Address = address!("D62Dd4afD4e77cDFA6f8eaD1D2655745cF5af628");
const VALIDATOR: Address = address!("2000000000000000000000000000000000000002");
const POLICY: Address = address!("4000000000000000000000000000000000000004");
const SIGNER: Address = address!("5000000000000000000000000000000000000005");
const POOL: Address = address!("6909000000000000000000000000000000006909");
const PAYEE: Address = address!("000000000000000000000000000000000000bEEF");
const NOW: u64 = 1_800_000_000;
const TRANSFER: [u8; 4] = [0x09, 0x5b, 0xcd, 0xb6];
const TRANSFER_FROM: [u8; 4] = [0xfe, 0x99, 0x04, 0x9a];
const APPROVE: [u8; 4] = [0x42, 0x6a, 0x84, 0x93];

fn key(n: u8) -> PublicKey {
    let sk = p256::ecdsa::SigningKey::from_bytes(&[n; 32].into()).unwrap();
    let p = sk.verifying_key().to_sec1_point(false);
    PublicKey { x: p.x().unwrap().as_slice().try_into().unwrap(), y: p.y().unwrap().as_slice().try_into().unwrap() }
}

/// A build that knows `POLICY` as one with limits per id, and, with
/// `id_lists`, as one that takes a payee list for an id.
fn facts(id_lists: bool) -> Facts {
    let mut names = BTreeMap::new();
    names.insert(VALIDATOR, "P256Validator".to_string());
    names.insert(POLICY, "AgentPolicy".to_string());
    names.insert(SIGNER, "P256Signer".to_string());
    Facts {
        names,
        policy_modules: vec![POLICY],
        payee_policy_modules: vec![POLICY],
        trading_policy_modules: vec![POLICY],
        id_policy_modules: vec![POLICY],
        id_payee_policy_modules: if id_lists { vec![POLICY] } else { vec![] },
        signer_modules: vec![SIGNER],
        ..Facts::default()
    }
}

/// `function` of the pool on the allow-list, limits for ids 7 and 8, and the
/// lists `listed` gives: an id's own list of `PAYEE`.
fn open(function: [u8; 4], listed: &[u64], id_lists: bool) -> Review {
    let payees = listed.iter().map(|id| (kernel::id_asset(POOL, U256::from(*id)), vec![PAYEE])).collect();
    let params = PolicyParams {
        targets: vec![POOL],
        selectors: vec![FixedBytes::from(function)],
        max_value_per_op: 0,
        budget: 0,
        valid_until: NOW + 86_400,
        tokens: vec![],
        valid_after: 0,
        payees,
    };
    let trading = Trading { period: 0, venues: vec![], ids: vec![(POOL, U256::from(7), 5, 8), (POOL, U256::from(8), 5, 8)] };
    let perm = FixedBytes::from([0x69, 0x64, 0x70, 0x79]);
    let pdata = kernel::permission_data_with_trading(POLICY, &params, &trading, SIGNER, &key(2));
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
    open_request(&bytes, &commitment(&bytes), NOW, &[enrolled], &facts(id_lists))
}

fn refused(r: &Review, why: &[&str]) {
    match &r.verdict {
        Verdict::Refuse(m) => assert!(why.iter().all(|w| m.contains(w)), "{why:?}: {m}"),
        other => panic!("{why:?}: not refused, {other:?}\n{}", r.text()),
    }
}

fn id_payee_rows(r: &Review) -> Vec<String> {
    let t = r.text();
    assert!(!matches!(r.verdict, Verdict::Refuse(_)), "{t}");
    t.lines().filter(|l| l.contains("Token id payee: ")).map(str::to_string).collect()
}

/// `transfer` or `transferFrom` of the contract: each id with a list is shown
/// with it; an id without one is refused, naming the function, the contract
/// and the id.
#[test]
fn an_id_without_a_list_beside_its_contracts_transfer_is_refused() {
    for f in [TRANSFER, TRANSFER_FROM] {
        let rows = id_payee_rows(&open(f, &[7, 8], true));
        assert_eq!(rows.len(), 2, "{rows:?}");
        assert!(rows.iter().all(|r| r.contains("only to 0x000000000000000000000000000000000000bEEF")), "{rows:?}");
        assert!(rows[0].contains("id 7") && rows[1].contains("id 8"), "{rows:?}");
        refused(&open(f, &[7], true), &["lets the agent call", "without a payee list for id 8"]);
        refused(&open(f, &[], true), &["without a payee list for id 7"]);
    }
}

/// `approve` alone: no receiver the agent names. An id without a list is
/// "none", with what its approval reaches; one with a list is shown with it.
#[test]
fn an_id_beside_its_approve_alone_reads_as_paid_to_nobody() {
    let rows = id_payee_rows(&open(APPROVE, &[7], true));
    assert!(rows.iter().any(|r| r.contains("id 7: only to")), "{rows:?}");
    assert!(rows.iter().any(|r| r.contains("id 8: none — paid to nobody") && r.contains("withdrawn in that operation")), "{rows:?}");
    assert!(!rows.iter().any(|r| r.contains("anyone")), "{rows:?}");
}

/// A list for an id goes to a module known to take one: an earlier policy
/// refuses it at install.
#[test]
fn an_id_list_needs_a_policy_that_takes_it() {
    refused(&open(TRANSFER, &[7, 8], false), &["gives a token id a payee list", "not known to take one"]);
    // and without a list, the module's knowledge does not matter: approve alone is shown
    assert_eq!(id_payee_rows(&open(APPROVE, &[], false)).len(), 2);
}

/// A list for an id the mandate does not limit is refused, as the policy
/// refuses it at install: there is no limit to hold it to.
#[test]
fn a_list_for_an_id_without_a_limit_is_refused() {
    refused(&open(TRANSFER, &[7, 8, 9], true), &["payee list", "without a cap"]);
}
