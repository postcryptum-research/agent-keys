//! The phone's review of a mandate with a venue of transfers at Circle's
//! Gateway (`GatewayIntentDecoder`): each route with its destination, its
//! recipient (in bold where it is not the account) and Circle's fee cap, the
//! deposits and their allowance, and what Circle's way of asking means for
//! the owner. Refused: a minter or a destination this build does not know, a
//! fee cap above the token's cap on an operation, a token the mandate does
//! not limit or limits with a payee list, and a config the decoder's
//! `checkConfig` refuses as far as bytes show.

use std::collections::BTreeMap;

use alloy_primitives::{address, b256, keccak256, Address, Bytes, FixedBytes, B256, U256};
use alloy_sol_types::SolValue;
use hw_signer::PublicKey;
use owner_core::kernel::{self, GatewayRoute, PolicyParams, Trading};
use owner_core::request::{commitment, SignRequest};
use owner_core::review::{gateway_terms, open_request, EnrolledAccount, Facts, Review, Token, Venue, VenueKind, Verdict};
use owner_core::user_op::PackedUserOp;

const ENTRY: Address = address!("0000000071727De22E5E9d8BAf0edAc6f37da032");
const ACCOUNT: Address = address!("D62Dd4afD4e77cDFA6f8eaD1D2655745cF5af628");
const VALIDATOR: Address = address!("2000000000000000000000000000000000000002");
const POLICY: Address = address!("4000000000000000000000000000000000000004");
const SIGNER: Address = address!("5000000000000000000000000000000000000005");
const USD: Address = address!("7000000000000000000000000000000000000007");
const USD_THERE: Address = address!("7100000000000000000000000000000000000071");
const DECODER: Address = address!("9000000000000000000000000000000000000009");
const WALLET: Address = address!("0077777d7EBA4688BDeF3E311b846F25870A19B9");
const MINTER: Address = address!("0022222ABE238Cc2C7Bb1f21003F0a260052475B");
const LISTED: Address = address!("52370eE170c0E2767B32687166791973a0dE7966");
const CODE: B256 = B256::repeat_byte(0xc6);
const NOW: u64 = 1_800_000_000;
const ORDER_REGISTER: [u8; 4] = [0x27, 0xdd, 0xae, 0x76];
const APPROVE: [u8; 4] = [0x09, 0x5e, 0xa7, 0xb3];

fn key(n: u8) -> PublicKey {
    let sk = p256::ecdsa::SigningKey::from_bytes(&[n; 32].into()).unwrap();
    let p = sk.verifying_key().to_sec1_point(false);
    PublicKey { x: p.x().unwrap().as_slice().try_into().unwrap(), y: p.y().unwrap().as_slice().try_into().unwrap() }
}

/// A build that knows the policy, USDC, the decoder at its wallet, Gateway's minter and two destinations.
fn facts() -> Facts {
    let mut names = BTreeMap::new();
    names.insert(VALIDATOR, "P256Validator".to_string());
    names.insert(POLICY, "AgentPolicy".to_string());
    names.insert(SIGNER, "P256Signer".to_string());
    names.insert(USD, "USDC".to_string());
    names.insert(WALLET, "Circle Gateway wallet".to_string());
    names.insert(MINTER, "Circle Gateway minter".to_string());
    let mut f = Facts {
        names,
        validator_modules: vec![VALIDATOR],
        policy_modules: vec![POLICY],
        payee_policy_modules: vec![POLICY],
        signer_modules: vec![SIGNER],
        trading_policy_modules: vec![POLICY],
        gateway_minters: vec![MINTER],
        gateway_domains: BTreeMap::from([(6, "Base Sepolia".to_string()), (26, "Arc testnet".to_string())]),
        ..Facts::default()
    };
    f.tokens.insert(USD, Token { symbol: "USDC".into(), decimals: 6, domain: B256::repeat_byte(9) });
    f.venues.insert(DECODER, Venue { name: "Circle Gateway".into(), kind: VenueKind::GatewayIntent, code_hash: CODE, place: WALLET, spender: WALLET });
    f
}

fn route(recipient: Address) -> GatewayRoute {
    GatewayRoute { source_token: USD, destination_domain: 6, destination_contract: MINTER, destination_token: USD_THERE, recipient, max_fee: U256::from(2_010_000) }
}

/// To the account itself and to one listed recipient, at most 2.01 USDC of fee, an hour's vouching, deposits.
fn config() -> Bytes {
    kernel::gateway_config(3600, true, &[route(Address::ZERO), route(LISTED)])
}

/// 4 USDC an operation, 10 a period.
fn params() -> PolicyParams {
    PolicyParams {
        targets: vec![POLICY],
        selectors: vec![FixedBytes::from(ORDER_REGISTER)],
        max_value_per_op: 0,
        budget: 10u128.pow(16),
        valid_until: NOW + 30 * 86_400,
        tokens: vec![(USD, 4_000_000, 10_000_000, B256::ZERO)],
        valid_after: 0,
        payees: vec![],
    }
}

fn approve(spender: Address, amount: u64) -> (Address, U256, Bytes) {
    (USD, U256::ZERO, [&APPROVE[..], &(spender, U256::from(amount)).abi_encode()].concat().into())
}

/// The owner's operation that installs the mandate with `config` pinned (the laptop sends `sent` beside it), and `more` calls after it.
fn open_with(p: &PolicyParams, config: &Bytes, sent: Bytes, more: Vec<(Address, U256, Bytes)>, f: &Facts) -> Review {
    let perm = FixedBytes::from([0x67, 0x77, 0x70, 0x31]);
    let trading = Trading { period: 86_400, venues: vec![(DECODER, CODE, keccak256(config))], ids: vec![] };
    let pdata = kernel::permission_data_with_trading(POLICY, p, &trading, SIGNER, &key(2));
    let mut calls = vec![
        (ACCOUNT, U256::ZERO, kernel::install_permission_calldata(perm, pdata, 1)),
        (ACCOUNT, U256::ZERO, kernel::grant_execute_calldata(perm)),
    ];
    calls.extend(more);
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
    let bytes = SignRequest::new(&op, ENTRY, 31337, NOW + 120, None, BTreeMap::new(), None).with_venue_configs(vec![sent]).to_bytes();
    let mut enrolled = EnrolledAccount::new(31337, ENTRY, ACCOUNT);
    enrolled.validator = Some(VALIDATOR);
    open_request(&bytes, &commitment(&bytes), NOW, &[enrolled], f)
}

fn open(config: Bytes) -> Review {
    open_with(&params(), &config, config.clone(), vec![approve(WALLET, 10_000_000)], &facts())
}

fn refused(r: &Review, why: &str) {
    assert!(matches!(&r.verdict, Verdict::Refuse(m) if m.contains(why)), "{why}: {:?}", r.verdict);
}

/// Each route with its destination by name, its recipient, Circle's fee cap;
/// the account's word for an hour at most, the charge, the deposits with
/// their allowance to the wallet, and the two facts of Circle's side in bold.
#[test]
fn a_gateway_mandate_is_shown_route_by_route() {
    let r = open(config());
    let t = r.text();
    let Verdict::SignWithWarnings(warnings) = &r.verdict else { panic!("{:?}\n{t}", r.verdict) };
    assert!(t.contains(&format!("Transfers at: Circle Gateway (decoder {} verified in this build)", DECODER.to_checksum(None))), "{t}");
    let there = format!(
        "{} — USDC (verified in this build) to Base Sepolia (Circle's domain 6), as {} there",
        USD.to_checksum(None),
        USD_THERE.to_checksum(None)
    );
    assert!(t.contains(&format!("May transfer: {there}, to this account's own address there")), "{t}");
    assert!(t.contains(&format!("! May transfer: {there}, to {}", LISTED.to_checksum(None))), "the listed recipient in bold: {t}");
    assert!(t.contains("Circle's fee: at most 2.01 USDC a transfer"), "{t}");
    assert!(t.contains("Vouches: for a transfer at most 60 minutes after it is registered"), "{t}");
    assert!(t.contains("A transfer is charged: its amount and its fee cap when it is registered"), "{t}");
    assert!(t.contains("Deposits: the agent may deposit the tokens above into"), "{t}");
    assert!(t.contains("Allowance to the venue") && t.contains("may take 10 USDC for deposits at Circle Gateway: at most one budget"), "{t}");
    assert!(t.contains("! Circle asks once: Circle asks this account once, when the agent asks for a transfer, and may read the chain up to 5 minutes late. A transfer Circle has accepted completes even if you revoke or pause this mandate"), "{t}");
    assert!(t.contains("! Money in Gateway: comes back by a Gateway transfer or by a withdrawal that waits about 7 days"), "{t}");
    assert!(warnings.iter().any(|w| w == "a transfer to Base Sepolia reaches this account only if the account exists there with your key as its root"), "{warnings:?}");
    assert!(warnings.iter().any(|w| w.contains("completes even if this mandate is revoked or paused")), "{warnings:?}");

    // without deposits the agent puts nothing into the wallet, and an allowance to it is no venue's
    let none = kernel::gateway_config(3600, false, &[route(Address::ZERO)]);
    let t = open(none).text();
    assert!(t.contains("Deposits: none by the agent"), "{t}");
    assert!(!t.contains("Allowance to the venue") && t.contains("ERC-20 approve"), "{t}");
}

/// A route to a minter or a chain this build does not know, a fee cap above
/// what one operation may spend of the token, a token the mandate does not
/// limit or limits with a payee list: each refused.
#[test]
fn a_route_the_build_cannot_vouch_for_is_refused() {
    let with = |r: GatewayRoute| kernel::gateway_config(3600, true, &[r]);
    refused(&open(with(GatewayRoute { destination_contract: USD_THERE, ..route(Address::ZERO) })), "which this build does not know");
    refused(&open(with(GatewayRoute { destination_domain: 7, ..route(Address::ZERO) })), "sends to Circle's domain 7, which this build cannot name");
    refused(&open(with(GatewayRoute { max_fee: U256::from(4_000_001), ..route(Address::ZERO) })), "more fee on one transfer");
    // at the cap it passes
    let at_cap = open(with(GatewayRoute { max_fee: U256::from(4_000_000), ..route(Address::ZERO) }));
    assert!(!matches!(at_cap.verdict, Verdict::Refuse(_)), "{:?}", at_cap.verdict);
    let mut p = params();
    p.tokens = vec![];
    refused(&open_with(&p, &config(), config(), vec![], &facts()), "spends a token this mandate does not limit");
    let mut p = params();
    p.payees = vec![(USD, vec![LISTED])];
    refused(&open_with(&p, &config(), config(), vec![], &facts()), "spends a token whose payees this mandate lists");
}

/// The config's bytes as the decoder's `checkConfig` takes them: canonical,
/// an hour at most, one to sixteen routes, each once, each with a minter and
/// a token on its destination.
#[test]
fn a_config_the_decoder_refuses_is_refused() {
    let ok = gateway_terms(&config()).unwrap();
    assert_eq!((ok.max_life, ok.deposits, ok.routes.len()), (3600, true, 2));
    let err = |c: Bytes| gateway_terms(&c).unwrap_err();
    assert!(err(kernel::gateway_config(3601, true, &[route(Address::ZERO)])).contains("more than an hour"));
    assert!(err(kernel::gateway_config(0, true, &[route(Address::ZERO)])).contains("for no time"));
    assert!(err(kernel::gateway_config(3600, true, &[])).contains("no route or more than sixteen"));
    let many: Vec<GatewayRoute> = (1..=17u8).map(|n| route(Address::repeat_byte(n))).collect();
    assert!(err(kernel::gateway_config(3600, true, &many)).contains("no route or more than sixteen"));
    assert!(gateway_terms(&kernel::gateway_config(3600, true, &many[..16])).is_ok(), "sixteen pass");
    assert!(err(kernel::gateway_config(3600, true, &[route(LISTED), GatewayRoute { max_fee: U256::from(1), ..route(LISTED) }])).contains("lists a route twice"));
    assert!(err(kernel::gateway_config(3600, true, &[GatewayRoute { destination_token: Address::ZERO, ..route(LISTED) }])).contains("without a minter or a token"));
    assert!(err(kernel::gateway_config(3600, true, &[GatewayRoute { destination_contract: Address::ZERO, ..route(LISTED) }])).contains("without a minter or a token"));
    let mut longer = config().to_vec();
    longer.push(0);
    let e = err(longer.into());
    assert!(e.contains("is not canonical") || e.contains("does not decode"), "{e}");
    // and on the screen: the review refuses what the reader refuses
    let bad = kernel::gateway_config(3601, true, &[route(Address::ZERO)]);
    refused(&open(bad), "more than an hour");
}

/// The deployed decoder, read from the build's facts (`facts.rs`, the
/// deployments files): on Base Sepolia the mandate the owner installed there
/// on 2026-12-19 for transfers into Arc testnet (permission 0x67777031), and
/// on Arc testnet the same terms the other way, into Base Sepolia, which the
/// phone approves there; on Arbitrum Sepolia a route into Base Sepolia, and
/// on Base Sepolia one into Arbitrum Sepolia (Circle's domain 3). Shown and
/// signable with the code read from each chain; with another code hash for
/// the decoder, refused.
#[test]
fn the_deployed_decoder_is_read_from_the_build_facts() {
    use owner_core::review::open_request_with_build_facts;
    let decoder = address!("2404898Ca32b6c05EB3F0f33cA6a034F69661099");
    let (base_usdc, arc_usdc) = (address!("036CbD53842c5426634e7929541eC2318f3dCF7e"), address!("3600000000000000000000000000000000000000"));
    let arbitrum_usdc = address!("75faf114eafb1BDbe2F0316DF893fd58CE46AA4d");
    let (base_code, arbitrum_code) =
        (b256!("4377ac63cec36dd886588beee0a02e3614e9651a5816516128913df2df27ffee"), b256!("5f80091121e6d6d26b3e567f89870ea3a509fc38ea8f4b15a9d374f9265a3484"));
    let (sepolia_usdc, sepolia_code) =
        (address!("1c7D4B196Cb0C7B01d743Fbc6116a902379C7238"), b256!("ed6dd477a88ebdfa69280b3bcfb3b165ff186aba1d871b5dd484c3b3ce6de75f"));
    // and Arbitrum Sepolia, deployed on 2026-12-19 (Circle's domain 3), and Sepolia, deployed on
    // 2026-12-22 (domain 0): for each a route out of it, and one into it
    for (chain, usdc, there, there_usdc, there_name, code) in [
        (84532, base_usdc, 26, arc_usdc, "Arc testnet", base_code),
        (5042002, arc_usdc, 6, base_usdc, "Base Sepolia", b256!("448d9a0e21013426322fbc6f370705c15c9174e2950b92a767f32e9b45d5f457")),
        (421614, arbitrum_usdc, 6, base_usdc, "Base Sepolia", arbitrum_code),
        (84532, base_usdc, 3, arbitrum_usdc, "Arbitrum Sepolia", base_code),
        (11155111, sepolia_usdc, 6, base_usdc, "Base Sepolia", sepolia_code),
        (84532, base_usdc, 0, sepolia_usdc, "Sepolia", base_code),
    ] {
        let f = owner_core::facts::for_chain(chain);
        let (policy, signer) = (f.trading_policy_modules[0], f.signer_modules[0]);
        assert_eq!(policy, address!("6C7D35414A2A3Fa1e7C3aa2AeB8f060bed52FF37"));
        let r = GatewayRoute { source_token: usdc, destination_domain: there, destination_contract: MINTER, destination_token: there_usdc, recipient: Address::ZERO, max_fee: U256::from(2_010_000) };
        let config = kernel::gateway_config(3600, true, &[r]);
        let show = |code_hash: B256| {
            let p = PolicyParams { targets: vec![policy], budget: 10u128.pow(15), tokens: vec![(usdc, 4_000_000, 10_000_000, B256::ZERO)], ..params() };
            let trading = Trading { period: 86_400, venues: vec![(decoder, code_hash, keccak256(&config))], ids: vec![] };
            let totals = kernel::Totals { native: 3 * 10u128.pow(15), tokens: vec![(usdc, 20_000_000)], ids: vec![] };
            let pdata = kernel::permission_data_totaled(policy, &p, &trading, &[], None, None, &totals, signer, &key(2));
            let perm = FixedBytes::from([0x67, 0x77, 0x70, 0x31]);
            let approve = (usdc, U256::ZERO, [&APPROVE[..], &(WALLET, U256::from(10_000_000u64)).abi_encode()].concat().into());
            let op = PackedUserOp {
                sender: ACCOUNT,
                nonce: U256::from(7),
                init_code: Bytes::new(),
                call_data: kernel::execute_batch_calldata(vec![
                    (ACCOUNT, U256::ZERO, kernel::install_permission_calldata(perm, pdata, 1)),
                    (ACCOUNT, U256::ZERO, kernel::grant_execute_calldata(perm)),
                    approve,
                ]),
                account_gas_limits: kernel::pack_gas(300_000, 150_000),
                pre_verification_gas: U256::from(60_000),
                gas_fees: kernel::pack_gas(1, 1),
                paymaster_and_data: Bytes::new(),
            };
            let bytes = SignRequest::new(&op, ENTRY, chain, NOW + 120, None, BTreeMap::new(), None).with_venue_configs(vec![config.clone()]).to_bytes();
            open_request_with_build_facts(&bytes, &commitment(&bytes), NOW, &[EnrolledAccount::new(chain, ENTRY, ACCOUNT)])
        };
        let r = show(code);
        let t = r.text();
        assert!(matches!(r.verdict, Verdict::Sign | Verdict::SignWithWarnings(_)), "{chain}: {:?}\n{t}", r.verdict);
        for line in [
            format!("Transfers at: Circle Gateway (decoder {} verified in this build)", decoder.to_checksum(None)),
            format!("May transfer: {} — USDC (verified in this build) to {there_name} (Circle's domain {there}), as {} there, to this account's own address there", usdc.to_checksum(None), there_usdc.to_checksum(None)),
            format!("{} — Circle Gateway wallet (verified in this build) may take 10 USDC for deposits at Circle Gateway", WALLET.to_checksum(None)),
        ] {
            assert!(t.contains(&line), "{chain}: {line}\n{t}");
        }
        refused(&show(B256::repeat_byte(7)), "pins other code");
    }
}
