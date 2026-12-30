//! The phone's review of a mandate for x402's payment channels
//! (`X402ChannelDecoder`): each seller in bold; what a deposit charges; that
//! sellers can claim nothing once the mandate ends; how the money left comes
//! back. Refused: a token the mandate does not limit or limits with a payee
//! list, an allowance beside the mandate, the escrow as a target of the
//! agent, and a config the decoder's `checkConfig` refuses. And the owner's
//! one operation that installs the validator of vouchers, or takes it off.

use std::collections::BTreeMap;

use alloy_primitives::{address, keccak256, Address, Bytes, FixedBytes, B256, U256};
use alloy_sol_types::SolValue;
use hw_signer::PublicKey;
use owner_core::kernel::{self, channel_config, PolicyParams, Trading};
use owner_core::request::{commitment, SignRequest};
use owner_core::review::{channel_terms, open_request, EnrolledAccount, Facts, Review, Token, Venue, VenueKind, Verdict};
use owner_core::user_op::PackedUserOp;

const ENTRY: Address = address!("0000000071727De22E5E9d8BAf0edAc6f37da032");
const ACCOUNT: Address = address!("D62Dd4afD4e77cDFA6f8eaD1D2655745cF5af628");
const VALIDATOR: Address = address!("2000000000000000000000000000000000000002");
const POLICY: Address = address!("4000000000000000000000000000000000000004");
const SIGNER: Address = address!("5000000000000000000000000000000000000005");
const USD: Address = address!("7000000000000000000000000000000000000007");
const OTHER_USD: Address = address!("7100000000000000000000000000000000000071");
const DECODER: Address = address!("9000000000000000000000000000000000000009");
const ESCROW: Address = address!("4020074e9dF2ce1deE5A9C1b5c3f541D02a10003");
const COLLECTOR: Address = address!("4020806089470a89826cB9fB1f4059150b550004");
const VOUCHERS: Address = address!("6000000000000000000000000000000000000006");
const DATA: Address = address!("52370eE170c0E2767B32687166791973a0dE7966");
const MAPS: Address = address!("52370eE170c0E2767B32687166791973A0de7967");
const CODE: B256 = B256::repeat_byte(0xc6);
const NOW: u64 = 1_800_000_000;
const HOUR: u32 = 3_600;
const DAY: u32 = 86_400;
const ORDER_REGISTER: [u8; 4] = [0x27, 0xdd, 0xae, 0x76];
const APPROVE: [u8; 4] = [0x09, 0x5e, 0xa7, 0xb3];
const CHANNELS: VenueKind = VenueKind::X402Channels { paid_in: USD };

fn key(n: u8) -> PublicKey {
    let sk = p256::ecdsa::SigningKey::from_bytes(&[n; 32].into()).unwrap();
    let p = sk.verifying_key().to_sec1_point(false);
    PublicKey { x: p.x().unwrap().as_slice().try_into().unwrap(), y: p.y().unwrap().as_slice().try_into().unwrap() }
}

/// A build that knows the policy, the validator of vouchers, two tokens and the decoder at its
/// escrow, paid in the first token.
fn facts() -> Facts {
    let mut names = BTreeMap::new();
    names.insert(VALIDATOR, "P256Validator".to_string());
    names.insert(POLICY, "AgentPolicy".to_string());
    names.insert(SIGNER, "P256Signer".to_string());
    names.insert(USD, "USDC".to_string());
    names.insert(ESCROW, "x402 channels escrow".to_string());
    names.insert(COLLECTOR, "x402 channels collector".to_string());
    names.insert(VOUCHERS, "VoucherValidator".to_string());
    let mut f = Facts {
        names,
        validator_modules: vec![VALIDATOR],
        voucher_validators: vec![VOUCHERS],
        policy_modules: vec![POLICY],
        payee_policy_modules: vec![POLICY],
        signer_modules: vec![SIGNER],
        trading_policy_modules: vec![POLICY],
        ..Facts::default()
    };
    for token in [USD, OTHER_USD] {
        f.tokens.insert(token, Token { symbol: "USDC".into(), decimals: 6, domain: B256::repeat_byte(9) });
    }
    f.venues.insert(DECODER, Venue { name: "x402 channels".into(), kind: CHANNELS, code_hash: CODE, place: ESCROW, spender: COLLECTOR });
    f
}

/// Two sellers, an hour for a deposit to be taken, a day at most for a withdrawal.
fn config() -> Bytes {
    channel_config(HOUR, DAY, &[DATA, MAPS])
}

/// 5 USDC an operation, 50 a period.
fn params() -> PolicyParams {
    PolicyParams {
        targets: vec![POLICY],
        selectors: vec![FixedBytes::from(ORDER_REGISTER)],
        max_value_per_op: 0,
        budget: 10u128.pow(16),
        valid_until: NOW + 30 * 86_400,
        tokens: vec![(USD, 5_000_000, 50_000_000, B256::ZERO)],
        valid_after: 0,
        payees: vec![],
    }
}

fn approve(token: Address, spender: Address, amount: u64) -> (Address, U256, Bytes) {
    (token, U256::ZERO, [&APPROVE[..], &(spender, U256::from(amount)).abi_encode()].concat().into())
}

/// The owner's operation of these calls, on a phone that has the account.
fn open_calls(calls: Vec<(Address, U256, Bytes)>, sent: Vec<Bytes>, f: &Facts) -> Review {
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
    let bytes = SignRequest::new(&op, ENTRY, 31337, NOW + 120, None, BTreeMap::new(), None).with_venue_configs(sent).to_bytes();
    let mut enrolled = EnrolledAccount::new(31337, ENTRY, ACCOUNT);
    enrolled.validator = Some(VALIDATOR);
    open_request(&bytes, &commitment(&bytes), NOW, &[enrolled], f)
}

/// The operation that installs the mandate with `config` pinned, and `more` calls after it.
fn open_with(p: &PolicyParams, code: B256, config: &Bytes, more: Vec<(Address, U256, Bytes)>) -> Review {
    let perm = FixedBytes::from([0x63, 0x68, 0x61, 0x6e]);
    let trading = Trading { period: 86_400, venues: vec![(DECODER, code, keccak256(config))], ids: vec![] };
    let pdata = kernel::permission_data_with_trading(POLICY, p, &trading, SIGNER, &key(2));
    let mut calls = vec![
        (ACCOUNT, U256::ZERO, kernel::install_permission_calldata(perm, pdata, 1)),
        (ACCOUNT, U256::ZERO, kernel::grant_execute_calldata(perm)),
    ];
    calls.extend(more);
    open_calls(calls, vec![config.clone()], &facts())
}

fn open(config: Bytes) -> Review {
    open_with(&params(), CODE, &config, vec![])
}

fn refused(r: &Review, why: &str) {
    assert!(matches!(&r.verdict, Verdict::Refuse(m) if m.contains(why)), "{why}: {:?}", r.verdict);
}

/// Each seller by address and in bold with the budget it could be paid, the
/// charge, the end of what sellers may claim in bold, and the way back.
#[test]
fn a_mandate_for_channels_is_shown_with_everyone_it_pays() {
    let r = open(config());
    let t = r.text();
    assert!(matches!(r.verdict, Verdict::Sign), "{:?}\n{t}", r.verdict);
    let line = |l: String| assert!(t.lines().any(|x| x.trim() == l), "{l}\n{t}");
    line(format!("Channels at: x402 channels (decoder {} verified in this build)", DECODER.to_checksum(None)));
    for who in [DATA, MAPS] {
        line(format!("! May pay: {}: channels can pay it up to the whole budget, 50 USDC", who.to_checksum(None)));
    }
    line(format!(
        "A deposit is charged: its amount in {} — USDC (verified in this build), when the agent registers it, at most 1 hour before it is taken; the charge is not given back, also when the money comes back: a budget is whole again when it renews, and a total counts it for good",
        USD.to_checksum(None)
    ));
    line("Each request: is paid by a signature that charges nothing: together they are worth no more than the deposits charged".into());
    line("! When this mandate ends: or is revoked or paused, or its key is replaced, sellers can claim nothing more: what they earned and did not claim is lost to them".into());
    line(format!(
        "Money in channels: is held by {} — x402 channels escrow (verified in this build); what no seller claimed comes back to this account at most 1 day after it is asked for",
        ESCROW.to_checksum(None)
    ));
    line(format!("Your allowance: none is needed: leave none to {} — x402 channels collector (verified in this build)", COLLECTOR.to_checksum(None)));
    line("Channels need: the validator of vouchers on this account, which you install once in an operation of its own".into());
    // sixteen are all shown
    let many: Vec<Address> = (1..=16u8).map(Address::repeat_byte).collect();
    let t = open(channel_config(HOUR, DAY, &many)).text();
    for who in many {
        assert!(t.contains(&format!("! May pay: {}: ", who.to_checksum(None))), "{who}\n{t}");
    }
}

/// The token is the decoder's own, not one the config names: the mandate
/// must limit that one, and may not give it a payee list.
#[test]
fn the_token_channels_are_paid_in_is_held_to_the_mandate() {
    for tokens in [vec![], vec![(OTHER_USD, 5_000_000, 50_000_000, B256::ZERO)]] {
        let p = PolicyParams { tokens, ..params() };
        refused(&open_with(&p, CODE, &config(), vec![]), "x402 channels are paid in a token this mandate does not limit");
    }
    let mut p = params();
    p.payees = vec![(USD, vec![DATA])];
    refused(&open_with(&p, CODE, &config(), vec![]), "x402 channels are paid in a token whose payees this mandate lists");
}

/// A deposit is an authorization of its own, so an allowance to the collector
/// pays for nothing: none is signed beside the mandate, and one is taken back.
#[test]
fn an_allowance_to_the_collector_is_refused_beside_the_mandate() {
    for (token, amount) in [(USD, 1), (USD, 50_000_000), (OTHER_USD, 1)] {
        let r = open_with(&params(), CODE, &config(), vec![approve(token, COLLECTOR, amount)]);
        refused(&r, "this operation installs a mandate for channels, and gives an allowance of");
        refused(&r, "no deposit into a channel is paid from it");
    }
    let r = open_with(&params(), CODE, &config(), vec![approve(USD, COLLECTOR, 0)]);
    assert!(matches!(r.verdict, Verdict::Sign), "{:?}", r.verdict);
    // no mandate in the operation: the owner's own act, with a warning
    let r = open_calls(vec![approve(USD, COLLECTOR, 5_000_000)], vec![], &facts());
    assert!(matches!(&r.verdict, Verdict::SignWithWarnings(w) if w.iter().any(|w| w.contains("no deposit into a channel is paid from it"))), "{:?}", r.verdict);
}

/// The agent never calls the escrow or the decoder itself, and other code
/// than the build knows at the decoder's address is refused.
#[test]
fn the_escrow_is_no_target_and_the_decoder_is_the_builds() {
    for target in [ESCROW, DECODER] {
        let mut p = params();
        p.targets.push(target);
        p.selectors.push(FixedBytes::from([0xd2, 0xe1, 0x3f, 0x50]));
        refused(&open_with(&p, CODE, &config(), vec![]), "where it could make any call, past the decoder");
    }
    refused(&open_with(&params(), B256::repeat_byte(7), &config(), vec![]), "pins other code for x402 channels");
}

/// The config's bytes as the decoder's `checkConfig` takes them: canonical, a
/// life, a delay within the escrow's bounds, one to sixteen sellers, none
/// zero and none twice.
#[test]
fn a_config_the_decoder_refuses_is_refused() {
    let ok = channel_terms(&config()).unwrap();
    assert_eq!((ok.max_life, ok.max_withdraw_delay, ok.receivers), (HOUR, DAY, vec![DATA, MAPS]));
    let err = |c: Bytes| channel_terms(&c).unwrap_err();
    assert!(err(channel_config(0, DAY, &[DATA])).contains("no time to be taken in"));
    for delay in [0, 899, 2_592_001, u32::MAX] {
        assert!(err(channel_config(HOUR, delay, &[DATA])).contains("15 minutes to 30 days"), "{delay}");
    }
    for delay in [900, 2_592_000] {
        assert!(channel_terms(&channel_config(u32::MAX, delay, &[DATA])).is_ok(), "{delay}");
    }
    let many: Vec<Address> = (1..=17u8).map(Address::repeat_byte).collect();
    for (list, why) in [
        (vec![], "lists no seller or more than sixteen"),
        (many.clone(), "lists no seller or more than sixteen"),
        (vec![DATA, Address::ZERO], "lists the zero address as seller"),
        (vec![DATA, MAPS, DATA], "lists one seller twice"),
    ] {
        assert!(err(channel_config(HOUR, DAY, &list)).contains(why), "{list:?}");
    }
    assert!(channel_terms(&channel_config(HOUR, DAY, &many[..16])).is_ok(), "sixteen pass");
    // no byte more, none less, and no other word for the same terms
    let bytes = config().to_vec();
    let mut longer = bytes.clone();
    longer.extend([0; 32]);
    assert!(channel_terms(&longer).is_err() && channel_terms(&bytes[..bytes.len() - 32]).is_err());
    for i in 0..bytes.len() {
        let mut other = bytes.clone();
        other[i] ^= 1;
        if let Ok(read) = channel_terms(&other) {
            assert_eq!(channel_config(read.max_life, read.max_withdraw_delay, &read.receivers).to_vec(), other, "byte {i}");
            assert!((read.max_life, read.max_withdraw_delay, read.receivers) != (HOUR, DAY, vec![DATA, MAPS]), "byte {i} changed and not the terms");
        }
    }
    refused(&open(channel_config(HOUR, 899, &[DATA])), "the config for x402 channels bounds a channel's withdrawal delay outside");
}

/// The owner's one operation that installs the validator of vouchers is said
/// for what it is, not as a key on a validator; with any data it is refused.
/// Its removal says what sellers lose, and is not taken for the removal of
/// the validator that holds this phone's key.
#[test]
fn the_validator_of_vouchers_is_installed_and_removed_under_its_name() {
    let vid = kernel::validator_id(VOUCHERS);
    let own = |call: Bytes, f: &Facts| open_calls(vec![(ACCOUNT, U256::ZERO, call)], vec![], f);
    let r = own(kernel::install_validation_call(vid, Bytes::new(), 1), &facts());
    let t = r.text();
    assert!(matches!(r.verdict, Verdict::Sign), "{:?}\n{t}", r.verdict);
    assert!(t.contains("Install the validator of vouchers: ") && t.contains("It holds no key and passes no operation"), "{t}");
    refused(&own(kernel::install_validator_call(vid, &key(3), 1), &facts()), "the validator of vouchers takes no data");
    let r = own(kernel::uninstall_validator_call(VOUCHERS), &facts());
    let t = r.text();
    assert!(matches!(r.verdict, Verdict::Sign), "{:?}\n{t}", r.verdict);
    assert!(t.contains("Remove the validator of vouchers: ") && t.contains("sellers can claim nothing more"), "{t}");
    // one the build does not know is no validator of vouchers, and one withdrawn is not installed
    let unknown = Facts { voucher_validators: vec![], ..facts() };
    refused(&own(kernel::install_validation_call(vid, Bytes::new(), 1), &unknown), "validator data is not a P-256 key");
    let mut withdrawn = facts();
    withdrawn.withdrawn.insert(VOUCHERS, "a fault was found".into());
    refused(&own(kernel::install_validation_call(vid, Bytes::new(), 1), &withdrawn), "a fault was found");
    // the deployments file names it, an earlier instance included
    let file = format!(r#"{{"chainId": 84532, "voucherValidator": "{VOUCHERS}", "voucherValidatorV1": "{MAPS}"}}"#);
    let mut read = owner_core::facts::of_file(&file, 84532).voucher_validators;
    read.sort();
    assert_eq!(read, [MAPS, VOUCHERS]);
}

/// The validator of vouchers passes no operation, so an account whose root it
/// is takes no root operation again, the agent's revocation among them. The
/// same for every other contract the build knows and that holds no owner's
/// key: such a handover is refused, whatever name it carries. One to a
/// validator that holds a key is still signed.
#[test]
fn control_is_not_handed_to_a_module_that_holds_no_key() {
    let hand = |to: Address, f: &Facts| open_calls(vec![(ACCOUNT, U256::ZERO, kernel::change_root_calldata(to, None))], vec![], f);
    for to in [VOUCHERS, POLICY, SIGNER, USD, ESCROW, COLLECTOR] {
        refused(&hand(to, &facts()), "holds no owner's key");
    }
    let other = MAPS;
    let mut f = facts();
    f.names.insert(other, "P256RecoveryValidator".into());
    f.recovery_validators.push(other);
    for to in [VALIDATOR, other, DATA] {
        let r = hand(to, &f);
        assert!(!matches!(r.verdict, Verdict::Refuse(_)) && r.text().contains("! Hand control of this account to validator"), "{to}: {:?}\n{}", r.verdict, r.text());
    }
}

/// With the mandate gone the owner takes back what is in a channel, by two
/// calls at the escrow. Both are shown for what they do, with no expert mode:
/// the escrow pays the channel's payer, so one of another account is refused,
/// and so is a call with value, one with bytes beside its own, and any other
/// function of the escrow. An escrow this build does not know is a contract
/// like any other.
#[test]
fn the_owner_takes_back_what_is_in_a_channel() {
    let config = |payer: Address, token: Address| (payer, Address::ZERO, DATA, MAPS, token, U256::from(DAY), B256::repeat_byte(3));
    let ask = |payer: Address, token: Address, amount: u64| -> Bytes {
        let word = keccak256("initiateWithdraw((address,address,address,address,address,uint40,bytes32),uint128)");
        [&word[..4], &(config(payer, token), U256::from(amount)).abi_encode()].concat().into()
    };
    let bring = |payer: Address| -> Bytes {
        let word = keccak256("finalizeWithdraw((address,address,address,address,address,uint40,bytes32))");
        [&word[..4], &config(payer, USD).abi_encode()].concat().into()
    };
    let send = |to: Address, value: u64, call: Bytes| open_calls(vec![(to, U256::from(value), call)], vec![], &facts());
    let (usdc, seller) = (format!("{} — USDC (verified in this build)", USD.to_checksum(None)), DATA.to_checksum(None));

    let r = send(ESCROW, 0, ask(ACCOUNT, USD, 1_250_000));
    let t = r.text();
    assert!(matches!(r.verdict, Verdict::Sign), "{:?}\n{t}", r.verdict);
    assert!(t.contains(&format!("Ask back from a channel: 1.25 USDC of {usdc}, paid in for {seller}: it can be brought to this account 1 day from now")), "{t}");
    assert!(t.contains("Until then: the seller can still claim what it holds vouchers for"), "{t}");
    let r = send(ESCROW, 0, bring(ACCOUNT));
    let t = r.text();
    assert!(matches!(r.verdict, Verdict::Sign), "{:?}\n{t}", r.verdict);
    assert!(t.contains(&format!("Bring back from a channel: what was asked back of {usdc}, paid in for {seller}: to this account")), "{t}");
    // a token the build does not know: its amount in raw units, under its address
    let t = send(ESCROW, 0, ask(ACCOUNT, MAPS, 7)).text();
    assert!(t.contains(&format!("Ask back from a channel: 7 (raw units, unverified decimals) of {}, paid in for", MAPS.to_checksum(None))), "{t}");

    for call in [ask(MAPS, USD, 1), bring(MAPS)] {
        refused(&send(ESCROW, 0, call), "not of this account");
    }
    for call in [ask(ACCOUNT, USD, 1), bring(ACCOUNT)] {
        refused(&send(ESCROW, 1, call.clone()), "also sends value");
        refused(&send(ESCROW, 0, [&call[..], &[0; 32]].concat().into()), "is not canonical");
        assert!(matches!(send(ESCROW, 0, call.slice(..call.len() - 1)).verdict, Verdict::Refuse(_)));
        for elsewhere in [COLLECTOR, MAPS] {
            refused(&send(elsewhere, 0, call.clone()), "cannot decode");
        }
    }
    refused(&send(ESCROW, 0, Bytes::from_static(&[0xd2, 0xe1, 0x3f, 0x50])), "cannot decode");
}
