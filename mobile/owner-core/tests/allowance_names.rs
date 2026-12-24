//! A direct `increaseAllowance` or EIP-2612 `permit` from the root key gives a
//! spender an allowance as `approve` does, and the review names it as that
//! (#589). What is signed does not change with the name: either is refused
//! where expert mode is off, as a call the build does not decode is, and
//! shown in bold with a warning where it is on.

use std::collections::BTreeMap;

use alloy_primitives::{address, Address, Bytes, B256, U256};
use owner_core::kernel;
use owner_core::request::{commitment, SignRequest};
use owner_core::review::{open_request, EnrolledAccount, Facts, Review, Token, Verdict};
use owner_core::user_op::PackedUserOp;

const ENTRY: Address = address!("0000000071727De22E5E9d8BAf0edAc6f37da032");
const ACCOUNT: Address = address!("D62Dd4afD4e77cDFA6f8eaD1D2655745cF5af628");
const VALIDATOR: Address = address!("2000000000000000000000000000000000000002");
const USD: Address = address!("7000000000000000000000000000000000000007");
const UNKNOWN_TOKEN: Address = address!("8000000000000000000000000000000000000008");
const SPENDER: Address = address!("000000000000000000000000000000000000bEEF");
const HOLDER: Address = address!("3000000000000000000000000000000000000003");
const NOW: u64 = 1_800_000_000;
const INCREASE_ALLOWANCE: [u8; 4] = [0x39, 0x50, 0x93, 0x51];
const PERMIT: [u8; 4] = [0xd5, 0x05, 0xac, 0xcf];
const APPROVE: [u8; 4] = [0x09, 0x5e, 0xa7, 0xb3];
const FIVE_USD: u64 = 5_000_000;

fn facts() -> Facts {
    let mut f = Facts::default();
    f.names.insert(VALIDATOR, "P256Validator".to_string());
    f.tokens.insert(USD, Token { symbol: "USD".into(), decimals: 6, domain: B256::ZERO });
    f
}

fn word(a: Address) -> [u8; 32] {
    a.into_word().0
}

/// `increaseAllowance(spender, added)` or `approve(spender, amount)`.
fn two_words(selector: [u8; 4], spender: Address, amount: U256) -> Vec<u8> {
    [&selector[..], &word(spender), &amount.to_be_bytes::<32>()].concat()
}

/// `permit(holder, spender, value, deadline, v, r, s)`.
fn permit(holder: Address, spender: Address, value: U256) -> Vec<u8> {
    let deadline = U256::from(NOW + 3_600).to_be_bytes::<32>();
    let v = U256::from(27).to_be_bytes::<32>();
    [&PERMIT[..], &word(holder), &word(spender), &value.to_be_bytes::<32>(), &deadline, &v, &[0x11; 32], &[0x22; 32]].concat()
}

/// The root key's call of `token` with `data`, read with expert mode on or off.
fn open(token: Address, data: &[u8], expert_mode: bool) -> Review {
    let op = PackedUserOp {
        sender: ACCOUNT,
        nonce: U256::from(7),
        init_code: Bytes::new(),
        call_data: kernel::execute_calldata(token, U256::ZERO, data),
        account_gas_limits: kernel::pack_gas(300_000, 150_000),
        pre_verification_gas: U256::from(60_000),
        gas_fees: kernel::pack_gas(1, 1),
        paymaster_and_data: Bytes::new(),
    };
    let bytes = SignRequest::new(&op, ENTRY, 84532, NOW + 120, None, BTreeMap::new(), None).to_bytes();
    let mut enrolled = EnrolledAccount::new(84532, ENTRY, ACCOUNT);
    enrolled.validator = Some(VALIDATOR);
    enrolled.expert_mode = expert_mode;
    open_request(&bytes, &commitment(&bytes), NOW, &[enrolled], &facts())
}

fn refusal(r: &Review) -> String {
    match &r.verdict {
        Verdict::Refuse(why) => why.clone(),
        other => panic!("not refused: {other:?}\n{}", r.text()),
    }
}

fn warnings(r: &Review) -> Vec<String> {
    match &r.verdict {
        Verdict::SignWithWarnings(w) => w.clone(),
        other => panic!("no warning: {other:?}\n{}", r.text()),
    }
}

const SPENDER_TEXT: &str = "0x000000000000000000000000000000000000bEEF";

#[test]
fn a_direct_increase_allowance_is_named() {
    let data = two_words(INCREASE_ALLOWANCE, SPENDER, U256::from(FIVE_USD));
    let gives = format!("{SPENDER_TEXT} may spend 5 USD more of this token than it may now");

    // expert mode off: refused as before, and the refusal says what the call is
    let why = refusal(&open(USD, &data, false));
    assert!(why.contains(&format!("is ERC-20 increaseAllowance: {gives}")), "{why}");
    assert!(why.contains("refused (expert mode is off)") && !why.contains("cannot decode"), "{why}");

    // expert mode on: a bold row of its own in place of "Unknown call", and a warning as before
    let r = open(USD, &data, true);
    let t = r.text();
    assert!(t.contains(&format!("! ERC-20 increaseAllowance: {gives}\n")) && !t.contains("Unknown call"), "{t}");
    assert!(r.needs_second_confirmation());
    assert_eq!(warnings(&r), vec!["an ERC-20 increaseAllowance, which this version holds to no mandate, allowed by expert mode".to_string()]);

    // the largest number, and a token the build does not know
    let t = open(USD, &two_words(INCREASE_ALLOWANCE, SPENDER, U256::MAX), true).text();
    assert!(t.contains(&format!("! ERC-20 increaseAllowance: {SPENDER_TEXT} may spend unlimited USD more")), "{t}");
    let t = open(UNKNOWN_TOKEN, &data, true).text();
    assert!(t.contains("may spend 5000000 (raw units, unverified decimals) more of this token"), "{t}");
}

#[test]
fn a_direct_permit_is_named_with_its_holder() {
    // another holder's permit, sent from this account: the tokens are the holder's
    let data = permit(HOLDER, SPENDER, U256::from(FIVE_USD));
    let gives = format!(
        "{SPENDER_TEXT} may spend 5 USD of this token held by 0x3000000000000000000000000000000000000003, not by this account: the holder's signed word, sent here"
    );
    let why = refusal(&open(USD, &data, false));
    assert!(why.contains(&format!("is ERC-20 permit: {gives}")) && !why.contains("cannot decode"), "{why}");
    let r = open(USD, &data, true);
    let t = r.text();
    assert!(t.contains(&format!("! ERC-20 permit: {gives}\n")) && !t.contains("Unknown call"), "{t}");
    assert!(r.needs_second_confirmation());
    assert_eq!(warnings(&r), vec!["an ERC-20 permit, which this version holds to no mandate, allowed by expert mode".to_string()]);

    // this account as the holder: the tokens are this account's, and the row says so
    let t = open(USD, &permit(ACCOUNT, SPENDER, U256::MAX), true).text();
    assert!(t.contains(&format!("! ERC-20 permit: {SPENDER_TEXT} may spend unlimited USD of this token held by this account:")), "{t}");
    // holder and spender are not read the other way round
    let t = open(USD, &permit(SPENDER, HOLDER, U256::from(FIVE_USD)), true).text();
    assert!(t.contains("0x3000000000000000000000000000000000000003 may spend 5 USD of this token held by 0x000000000000000000000000000000000000bEEF"), "{t}");
}

/// Either call in another shape is not named: it stays a call the build
/// does not decode, refused, and "Unknown call" in expert mode.
#[test]
fn another_shape_is_not_named() {
    let increase = two_words(INCREASE_ALLOWANCE, SPENDER, U256::from(FIVE_USD));
    let signed = permit(HOLDER, SPENDER, U256::from(FIVE_USD));
    let mut dirty_spender = increase.clone();
    dirty_spender[4] = 1;
    let mut dirty_holder = signed.clone();
    dirty_holder[15] = 1;
    let mut dirty_permit_spender = signed.clone();
    dirty_permit_spender[36] = 0x80;
    let shapes = [
        dirty_spender,
        increase[..67].to_vec(),
        [&increase[..], &[0u8][..]].concat(),
        dirty_holder,
        dirty_permit_spender,
        signed[..227].to_vec(),
        [&signed[..], &[0u8; 32][..]].concat(),
    ];
    for data in shapes {
        let why = refusal(&open(USD, &data, false));
        assert!(why.contains("this version cannot decode"), "{data:02x?}: {why}");
        let r = open(USD, &data, true);
        let t = r.text();
        assert!(t.contains("! Unknown call:") && !t.contains("ERC-20"), "{data:02x?}: {t}");
        assert_eq!(warnings(&r), vec!["an unknown external call, allowed by expert mode".to_string()]);
    }
}

/// `approve` reads as it did: a bold row, signed without expert mode.
#[test]
fn approve_reads_as_before() {
    for (amount, text) in [(U256::from(FIVE_USD), "5 USD"), (U256::MAX, "unlimited USD")] {
        let r = open(USD, &two_words(APPROVE, SPENDER, amount), false);
        assert!(!matches!(r.verdict, Verdict::Refuse(_)), "{:?}", r.verdict);
        let t = r.text();
        assert!(t.contains(&format!("! ERC-20 approve: {SPENDER_TEXT} may spend {text} of this token\n")), "{t}");
    }
}
