//! The signing domain a mandate's token carries (#214, x402): the policy
//! builds a payment's digest from that domain, so the domain and not the
//! token's address decides which token an agent's signature moves. The phone
//! holds a token it knows to its own domain; here, what it says of a token it
//! does not know.

use std::collections::BTreeMap;

use alloy_primitives::{address, Address, Bytes, FixedBytes, B256, U256};
use hw_signer::PublicKey;
use owner_core::kernel::{self, PolicyParams};
use owner_core::request::{commitment, SignRequest};
use owner_core::review::{open_request, EnrolledAccount, Facts, Review, Token, Verdict};
use owner_core::user_op::PackedUserOp;

const ENTRY: Address = address!("0000000071727De22E5E9d8BAf0edAc6f37da032");
const ACCOUNT: Address = address!("D62Dd4afD4e77cDFA6f8eaD1D2655745cF5af628");
const VALIDATOR: Address = address!("2000000000000000000000000000000000000002");
const POLICY: Address = address!("4000000000000000000000000000000000000004");
const SIGNER: Address = address!("5000000000000000000000000000000000000005");
const USD: Address = address!("7000000000000000000000000000000000000007");
const EUR: Address = address!("7100000000000000000000000000000000000071");
const UNKNOWN: Address = address!("9999999999999999999999999999999999999999");
const SHOP: Address = address!("52370eE170c0E2767B32687166791973a0dE7966");
const USD_DOMAIN: B256 = B256::repeat_byte(0x71);
const EUR_DOMAIN: B256 = B256::repeat_byte(0xe0);
const NOW: u64 = 1_800_000_000;
const X402_AUTHORIZE: [u8; 4] = [0x49, 0x93, 0xd6, 0x16];

fn key(n: u8) -> PublicKey {
    let sk = p256::ecdsa::SigningKey::from_bytes(&[n; 32].into()).unwrap();
    let p = sk.verifying_key().to_sec1_point(false);
    PublicKey { x: p.x().unwrap().as_slice().try_into().unwrap(), y: p.y().unwrap().as_slice().try_into().unwrap() }
}

fn facts() -> Facts {
    let mut f = Facts {
        names: BTreeMap::from([(VALIDATOR, "P256Validator".to_string()), (POLICY, "AgentPolicy".into()), (SIGNER, "P256Signer".into()), (USD, "USDC".into()), (EUR, "EURC".into())]),
        validator_modules: vec![VALIDATOR],
        policy_modules: vec![POLICY],
        payee_policy_modules: vec![POLICY],
        signer_modules: vec![SIGNER],
        ..Facts::default()
    };
    f.tokens.insert(USD, Token { symbol: "USDC".into(), decimals: 6, domain: USD_DOMAIN });
    f.tokens.insert(EUR, Token { symbol: "EURC".into(), decimals: 6, domain: EUR_DOMAIN });
    f
}

/// The owner's operation that installs a mandate to pay SHOP in `token` over
/// x402, under the signing domain `domain`.
fn open(token: Address, domain: B256) -> Review {
    let p = PolicyParams {
        targets: vec![POLICY],
        selectors: vec![FixedBytes::from(X402_AUTHORIZE)],
        max_value_per_op: 0,
        budget: 10u128.pow(16),
        valid_until: NOW + 30 * 86_400,
        tokens: vec![(token, 5_000_000, 50_000_000, domain)],
        valid_after: 0,
        payees: vec![(token, vec![SHOP])],
    };
    let perm = FixedBytes::from([0x63, 0x68, 0x61, 0x6e]);
    let calls = vec![
        (ACCOUNT, U256::ZERO, kernel::install_permission_calldata(perm, kernel::permission_data(POLICY, &p, SIGNER, &key(2)), 1)),
        (ACCOUNT, U256::ZERO, kernel::grant_execute_calldata(perm)),
    ];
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
    open_request(&bytes, &commitment(&bytes), NOW, &[enrolled], &facts())
}

/// An unknown token under the domain of a token this build knows: the agent's
/// payments "in" the first would move the second, past the limits shown.
#[test]
fn an_unknown_token_under_another_tokens_domain_is_refused_with_that_tokens_name() {
    for (domain, symbol) in [(USD_DOMAIN, "USDC"), (EUR_DOMAIN, "EURC")] {
        let r = open(UNKNOWN, domain);
        assert!(matches!(&r.verdict, Verdict::Refuse(m) if m.contains(symbol) && m.contains(&UNKNOWN.to_checksum(None))), "{symbol}: {:?}\n{}", r.verdict, r.text());
    }
    // a token the build knows was held to its own domain already
    assert!(matches!(open(USD, EUR_DOMAIN).verdict, Verdict::Refuse(_)));
    assert!(matches!(open(USD, USD_DOMAIN).verdict, Verdict::Sign));
}

/// A domain the build cannot tie to any token: it is said in bold, and the
/// owner is warned that it decides which token is paid.
#[test]
fn a_domain_the_build_cannot_place_is_a_warning() {
    let domain = B256::repeat_byte(0x55);
    let r = open(UNKNOWN, domain);
    let t = r.text();
    assert!(matches!(&r.verdict, Verdict::SignWithWarnings(w) if w.iter().any(|w| w.contains("signing domain") && w.contains(&UNKNOWN.to_checksum(None)))), "{:?}\n{t}", r.verdict);
    assert!(t.lines().any(|l| l.trim().starts_with("! x402 signing domain: ") && l.contains(&domain.to_string())), "{t}");
    // without x402 there is no domain to say anything of
    let without = open(UNKNOWN, B256::ZERO);
    assert!(!without.text().contains("signing domain"), "{}", without.text());
}
