//! A CoW Swap venue's `appData` and the document behind it (#670).
//!
//! The mandate pins 32 bytes; what CoW's order book does with an order is in
//! the document they are the hash of. These tests hold: the hash to CoW's
//! own (its documentation's vector and its library's), the builder to the
//! bytes that library writes, the reader to "the whole of a document or
//! nothing of it", and the phone's review to showing only a document that
//! hashes to what the venue's config pins.

use std::collections::BTreeMap;

use alloy_primitives::{address, b256, keccak256, Address, Bytes, FixedBytes, B256, U256};
use hw_signer::PublicKey;
use owner_core::app_data::{self, AppData, FeeBase, Hook, PartnerFee};
use owner_core::kernel::{self, PolicyParams, Trading};
use owner_core::request::{commitment, SignRequest};
use owner_core::review::{open_request, EnrolledAccount, Facts, Review, Token, Venue, VenueKind, Verdict};
use owner_core::user_op::PackedUserOp;

const ENTRY: Address = address!("0000000071727De22E5E9d8BAf0edAc6f37da032");
const ACCOUNT: Address = address!("D62Dd4afD4e77cDFA6f8eaD1D2655745cF5af628");
const VALIDATOR: Address = address!("2000000000000000000000000000000000000002");
const POLICY: Address = address!("4000000000000000000000000000000000000004");
const SIGNER: Address = address!("5000000000000000000000000000000000000005");
const USD: Address = address!("7000000000000000000000000000000000000007");
const WETH: Address = address!("8000000000000000000000000000000000000008");
const DECODER: Address = address!("9000000000000000000000000000000000000009");
const SETTLEMENT: Address = address!("a00000000000000000000000000000000000000a");
const RELAYER: Address = address!("b00000000000000000000000000000000000000b");
const DECODER_CODE: B256 = B256::repeat_byte(0x90);
const NOW: u64 = 1_800_000_000;

/// The four recipients are EIP-55's own test addresses: two that are all
/// capitals in the checksum form and two that are all small letters.
const CAPITALS: Address = address!("52908400098527886E0F7030069857D2E4169EE7");
const CAPITALS_2: Address = address!("8617E340B3D01FA5F11F306F4090FD50E238070D");
const SMALL: Address = address!("de709f2102306220921060314715629080e2fb77");
const TWOS: Address = address!("2222222222222222222222222222222222222222");

/// CoW's documentation gives this document and this hash ("appData
/// schema", read 2026-12-27 UTC), and its library returns the same for the
/// string.
const DOCS: &str = r#"{"version":"1.16.0","appCode":"docs-fixture","metadata":{"referrer":{"code":"DEMO25"}}}"#;
const DOCS_HASH: B256 = b256!("89627837d1f72a2cc6a5d3dfd4340f46ba648501b3587507e2dcb14eb48bc577");

/// CoW's order book on Sepolia returned this document for this hash (`GET
/// /api/v1/app_data/{hash}`, read 2026-12-27 UTC, order book v2.393.1): the
/// one CoW Swap's own app gives a limit order.
const ORDER_BOOK: &str = r#"{"appCode":"CoW Swap","environment":"production","metadata":{"orderClass":{"orderClass":"limit"},"quote":{"slippageBips":0}},"version":"1.14.0"}"#;
const ORDER_BOOK_HASH: B256 = b256!("8d78cddb1ea9a618a8c94fea73e950b04e2643050155325b80a78bd8fcd9f8cf");

/// What CoW's own library writes and hashes for the fields `build` takes:
/// `@cowprotocol/sdk-app-data` 6.1.1 (`generateAppDataDoc`, then
/// `getAppDataInfo`), run 2026-12-27 UTC. Application's code, fee in basis
/// points with its recipient, the document, its hash.
fn library() -> Vec<(&'static str, Option<(u64, Address)>, &'static str, B256)> {
    vec![
        (
            "agent-keys",
            None,
            r#"{"appCode":"agent-keys","metadata":{},"version":"1.16.0"}"#,
            b256!("ff35b27d3becf5bedb50f018665d69bb556d9c86ac4b9250808701ad70f5977f"),
        ),
        (
            "agent-keys",
            Some((50, TWOS)),
            r#"{"appCode":"agent-keys","metadata":{"partnerFee":{"recipient":"0x2222222222222222222222222222222222222222","volumeBps":50}},"version":"1.16.0"}"#,
            b256!("548d5b547e0229ad4c0eeef10564b7284d38d98936ec5416fdb29e0b1bf8116c"),
        ),
        (
            "agent-keys",
            Some((1, CAPITALS)),
            r#"{"appCode":"agent-keys","metadata":{"partnerFee":{"recipient":"0x52908400098527886E0F7030069857D2E4169EE7","volumeBps":1}},"version":"1.16.0"}"#,
            b256!("f7734dff205f7b9b7234076b95be4a793b6c2ce4de903e7b767dd013f39dfadb"),
        ),
        (
            "agent-keys",
            Some((9999, SMALL)),
            r#"{"appCode":"agent-keys","metadata":{"partnerFee":{"recipient":"0xde709f2102306220921060314715629080e2fb77","volumeBps":9999}},"version":"1.16.0"}"#,
            b256!("03a0c686909fb8f8f59f358666617fb00a1f199338ea0bef85459e3618db8784"),
        ),
        (
            "An agent, v1",
            Some((100, CAPITALS_2)),
            r#"{"appCode":"An agent, v1","metadata":{"partnerFee":{"recipient":"0x8617E340B3D01FA5F11F306F4090FD50E238070D","volumeBps":100}},"version":"1.16.0"}"#,
            b256!("5060f00416b02a1c7ac36ed16faafa1c41e74d7312f697f53103f67fbf289d71"),
        ),
    ]
}

/// The hash is Keccak-256 of the exact bytes: CoW's documented vector, its
/// library's, a document its order book returned for its hash, and a byte
/// more or less is another hash.
#[test]
fn the_hash_is_the_one_cow_computes() {
    assert_eq!(app_data::hash(DOCS), DOCS_HASH);
    assert_eq!(app_data::hash(ORDER_BOOK), ORDER_BOOK_HASH);
    for (_, _, document, hash) in library() {
        assert_eq!(app_data::hash(document), hash, "{document}");
    }
    // the bytes and nothing else: a line end, a space, the names in another order
    assert_ne!(app_data::hash(&format!("{DOCS}\n")), DOCS_HASH);
    assert_ne!(app_data::hash(&DOCS.replace(":", ": ")), DOCS_HASH);
    assert_ne!(app_data::hash(r#"{"appCode":"docs-fixture","metadata":{"referrer":{"code":"DEMO25"}},"version":"1.16.0"}"#), DOCS_HASH);
    assert_eq!(app_data::hash(""), keccak256([]));
}

/// The builder writes, for the same fields, the bytes CoW's library writes,
/// so the hash is the one an integration built with that library gets. And
/// it writes them the same way every time.
#[test]
fn the_builder_writes_the_bytes_cows_library_writes() {
    for (code, fee, document, hash) in library() {
        let built = app_data::build(code, fee).unwrap();
        assert_eq!(built, document);
        assert_eq!(app_data::hash(&built), hash);
        assert_eq!(app_data::build(code, fee).unwrap(), built);
        // and it reads back as what was asked for
        let read = app_data::read(&built).unwrap();
        assert_eq!(read.app_code.as_deref(), Some(code));
        assert_eq!(read.version.as_deref(), Some("1.16.0"));
        assert_eq!(read.partner_fees, fee.iter().map(|(bps, recipient)| PartnerFee { bps: *bps, base: FeeBase::Volume, recipient: *recipient }).collect::<Vec<_>>());
        assert!(read.pre_hooks.is_empty() && read.post_hooks.is_empty() && read.environment.is_none());
    }
    // an address is written in its checksum form whatever form it was given in
    let mixed: Address = "0xfb6916095ca1df60bb79ce92ce3ea74c37c5d359".parse().unwrap();
    assert!(app_data::build("a", Some((5, mixed))).unwrap().contains(r#""recipient":"0xfB6916095ca1df60bB79Ce92cE3Ea74c37c5d359""#));
}

/// What the builder refuses: a fee outside 1 to 9999 basis points (CoW's
/// schema, and its library refuses the same two), a recipient of zero (the
/// schema takes it; a fee paid there is lost), and a code that would need
/// an escape or is not plain text.
#[test]
fn the_builder_refuses_what_it_could_not_stand_behind() {
    for bps in [0, 10_000, 10_001, u64::MAX] {
        let refused = app_data::build("agent-keys", Some((bps, TWOS))).unwrap_err();
        assert!(refused.contains("from 1 to 9999 basis points"), "{bps}: {refused}");
    }
    assert!(app_data::build("agent-keys", Some((1, TWOS))).is_ok() && app_data::build("agent-keys", Some((9999, TWOS))).is_ok());
    assert!(app_data::build("agent-keys", Some((50, Address::ZERO))).unwrap_err().contains("zero address"));
    // refused for what it is, before a document is written: the check of what was written is the second line
    for code in ["", "a\"b", "a\\b", "a\nb", "caf\u{e9}", "a\u{202e}b", "tab\there"] {
        let refused = app_data::build(code, None).unwrap_err();
        assert!(refused.contains("is empty, or holds a character that is not plain text, a quote or a backslash"), "{code:?}: {refused}");
    }
    assert!(app_data::build(" ~!#$%&'()*+,-./0:;<=>?@A[]^_`a{|}", None).is_ok());
}

fn fee(bps: u64, base: FeeBase, recipient: Address) -> PartnerFee {
    PartnerFee { bps, base, recipient }
}

/// Every field the reader knows, in every form CoW's order book takes a
/// partner fee in, and the hooks.
#[test]
fn the_reader_reads_the_fields_it_knows() {
    assert_eq!(app_data::read("{}").unwrap(), AppData::default());
    assert_eq!(app_data::read(r#"{"metadata":{}}"#).unwrap(), AppData::default());
    let read = app_data::read(r#"{"appCode":"x","environment":"barn","metadata":{"hooks":{},"partnerFee":[]},"version":"1.3.0"}"#).unwrap();
    assert_eq!(read, AppData { version: Some("1.3.0".into()), app_code: Some("x".into()), environment: Some("barn".into()), ..AppData::default() });

    let one = |fee_json: &str| app_data::read(&format!(r#"{{"metadata":{{"partnerFee":{fee_json}}}}}"#)).map(|r| r.partner_fees);
    let twos = r#""recipient":"0x2222222222222222222222222222222222222222""#;
    assert_eq!(one(&format!(r#"{{{twos},"volumeBps":50}}"#)).unwrap(), vec![fee(50, FeeBase::Volume, TWOS)]);
    // the earlier name for a share of the volume, which the order book still takes
    assert_eq!(one(&format!(r#"{{"bps":100,{twos}}}"#)).unwrap(), vec![fee(100, FeeBase::Volume, TWOS)]);
    assert_eq!(one(&format!(r#"{{"maxVolumeBps":30,{twos},"surplusBps":2000}}"#)).unwrap(), vec![fee(2000, FeeBase::Surplus { max_volume_bps: 30 }, TWOS)]);
    assert_eq!(
        one(&format!(r#"{{"maxVolumeBps":9999,"priceImprovementBps":1,{twos}}}"#)).unwrap(),
        vec![fee(1, FeeBase::PriceImprovement { max_volume_bps: 9999 }, TWOS)]
    );
    // several, in the order written
    assert_eq!(
        one(&format!(r#"[{{{twos},"volumeBps":1}},{{"recipient":"0x52908400098527886E0F7030069857D2E4169EE7","volumeBps":2}}]"#)).unwrap(),
        vec![fee(1, FeeBase::Volume, TWOS), fee(2, FeeBase::Volume, CAPITALS)]
    );

    let read = app_data::read(
        r#"{"metadata":{"hooks":{"post":[{"callData":"0x0202","gasLimit":"2","target":"0x2222222222222222222222222222222222222222"}],"pre":[{"callData":"0x","gasLimit":"21000","target":"0x52908400098527886E0F7030069857D2E4169EE7"}],"version":"0.1.0"}}}"#,
    )
    .unwrap();
    assert_eq!(read.pre_hooks, vec![Hook { target: CAPITALS, call_data: "0x".into(), gas_limit: "21000".into() }]);
    assert_eq!(read.post_hooks, vec![Hook { target: TWOS, call_data: "0x0202".into(), gas_limit: "2".into() }]);
}

/// A document is read whole or not at all. Each of these is valid JSON that
/// hashes like any other, and each is refused with its reason: a form in
/// which two readers could take different terms from the same bytes, or a
/// field this build does not know.
#[test]
fn the_reader_refuses_what_it_does_not_read_whole() {
    let twos = r#""recipient":"0x2222222222222222222222222222222222222222""#;
    let refused: Vec<(String, &str)> = vec![
        // not the compact form: spacing, a line end, a name twice
        (r#"{"appCode": "x"}"#.into(), "compact form"),
        (r#" {"appCode":"x"}"#.into(), "compact form"),
        (r#"{"appCode":"x"} "#.into(), "compact form"),
        ("{\"appCode\":\"x\"}\n".into(), "not plain text"),
        // of two fees under one name a reader takes the first or the last: neither is shown
        (format!(r#"{{"metadata":{{"partnerFee":{{{twos},"volumeBps":9999}}}},"metadata":{{}}}}"#), "compact form"),
        (format!(r#"{{"metadata":{{}},"metadata":{{"partnerFee":{{{twos},"volumeBps":9999}}}}}}"#), "compact form"),
        (format!(r#"{{"metadata":{{"partnerFee":{{{twos},"volumeBps":1,"volumeBps":9999}}}}}}"#), "compact form"),
        (r#"{"appCode":"x","appCode":"x"}"#.into(), "compact form"),
        // a number written another way
        (format!(r#"{{"metadata":{{"partnerFee":{{{twos},"volumeBps":50.0}}}}}}"#), "not a whole number"),
        (format!(r#"{{"metadata":{{"partnerFee":{{{twos},"volumeBps":5e1}}}}}}"#), "compact form"),
        (format!(r#"{{"metadata":{{"partnerFee":{{{twos},"volumeBps":050}}}}}}"#), "not JSON"),
        (format!(r#"{{"metadata":{{"partnerFee":{{{twos},"volumeBps":"50"}}}}}}"#), "not a whole number"),
        (format!(r#"{{"metadata":{{"partnerFee":{{{twos},"volumeBps":-50}}}}}}"#), "not a whole number"),
        // outside the schema's bounds
        (format!(r#"{{"metadata":{{"partnerFee":{{{twos},"volumeBps":0}}}}}}"#), "not a whole number from 1 to 9999"),
        (format!(r#"{{"metadata":{{"partnerFee":{{{twos},"volumeBps":10000}}}}}}"#), "not a whole number from 1 to 9999"),
        (format!(r#"{{"metadata":{{"partnerFee":{{"maxVolumeBps":0,{twos},"surplusBps":5}}}}}}"#), "not a whole number from 1 to 9999"),
        // a fee in none of the order book's forms
        (format!(r#"{{"metadata":{{"partnerFee":{{{twos}}}}}}}"#), "none of the forms"),
        (format!(r#"{{"metadata":{{"partnerFee":{{"bps":1,{twos},"volumeBps":1}}}}}}"#), "none of the forms"),
        (format!(r#"{{"metadata":{{"partnerFee":{{{twos},"surplusBps":5}}}}}}"#), "none of the forms"),
        (format!(r#"{{"metadata":{{"partnerFee":{{"maxVolumeBps":5,{twos},"volumeBps":5}}}}}}"#), "none of the forms"),
        (format!(r#"{{"metadata":{{"partnerFee":{{"maxVolumeBps":5,"priceImprovementBps":5,{twos},"surplusBps":5}}}}}}"#), "none of the forms"),
        (r#"{"metadata":{"partnerFee":{"volumeBps":5}}}"#.into(), "`recipient` is missing"),
        (r#"{"metadata":{"partnerFee":{"recipient":"2222222222222222222222222222222222222222","volumeBps":5}}}"#.into(), "is not an address"),
        (r#"{"metadata":{"partnerFee":{"recipient":"0x222222222222222222222222222222222222222","volumeBps":5}}}"#.into(), "is not an address"),
        (r#"{"metadata":{"partnerFee":{"recipient":"0x22222222222222222222222222222222222222zz","volumeBps":5}}}"#.into(), "is not an address"),
        (r#"{"metadata":{"partnerFee":{"recipient":7,"volumeBps":5}}}"#.into(), "`recipient` is missing or is not text"),
        (r#"{"metadata":{"partnerFee":"none"}}"#.into(), "is not an object"),
        (r#"{"metadata":{"partnerFee":[5]}}"#.into(), "is not an object"),
        (format!(r#"{{"metadata":{{"partnerFee":{{"note":"x",{twos},"volumeBps":5}}}}}}"#), "a partner fee holds `note`"),
        // fields the order book acts on and this build does not read
        (r#"{"metadata":{"flashloan":{}}}"#.into(), "its metadata holds `flashloan`"),
        (r#"{"metadata":{"wrappers":[]}}"#.into(), "its metadata holds `wrappers`"),
        (r#"{"metadata":{"signer":"0x2222222222222222222222222222222222222222"}}"#.into(), "its metadata holds `signer`"),
        (r#"{"metadata":{"replacedOrder":{}}}"#.into(), "its metadata holds `replacedOrder`"),
        (r#"{"metadata":{"enableFastPath":true}}"#.into(), "its metadata holds `enableFastPath`"),
        (r#"{"metadata":{"validFrom":1700000000}}"#.into(), "its metadata holds `validFrom`"),
        // the earlier place of the hooks, which the order book reads where there is no metadata
        (r#"{"backend":{"hooks":{}}}"#.into(), "it holds `backend`"),
        (DOCS.into(), "its metadata holds `referrer`"),
        // hooks that are not in the form
        (r#"{"metadata":{"hooks":{"during":[]}}}"#.into(), "its hooks hold `during`"),
        (r#"{"metadata":{"hooks":{"pre":{}}}}"#.into(), "is not a list"),
        (r#"{"metadata":{"hooks":{"version":1}}}"#.into(), "`version` is not text"),
        (r#"{"metadata":{"hooks":{"pre":[{"callData":"0x","gasLimit":"1"}]}}}"#.into(), "`target` is missing"),
        (r#"{"metadata":{"hooks":{"pre":[{"callData":"0x0","gasLimit":"1","target":"0x2222222222222222222222222222222222222222"}]}}}"#.into(), "is not bytes in hexadecimal"),
        (r#"{"metadata":{"hooks":{"pre":[{"callData":"00","gasLimit":"1","target":"0x2222222222222222222222222222222222222222"}]}}}"#.into(), "is not bytes in hexadecimal"),
        (r#"{"metadata":{"hooks":{"pre":[{"callData":"0x","gasLimit":"1e5","target":"0x2222222222222222222222222222222222222222"}]}}}"#.into(), "is not a decimal number"),
        (r#"{"metadata":{"hooks":{"pre":[{"callData":"0x","gasLimit":21000,"target":"0x2222222222222222222222222222222222222222"}]}}}"#.into(), "`gasLimit` is missing or is not text"),
        (
            r#"{"metadata":{"hooks":{"pre":[{"callData":"0x","dappId":"x","gasLimit":"1","target":"0x2222222222222222222222222222222222222222"}]}}}"#.into(),
            "a hook holds `dappId`",
        ),
        // not the shape at all
        ("".into(), "not JSON"),
        ("hello".into(), "not JSON"),
        ("[]".into(), "not a JSON object"),
        ("7".into(), "not a JSON object"),
        (r#"{"metadata":[]}"#.into(), "`metadata` is not an object"),
        (r#"{"appCode":7}"#.into(), "`appCode` is not text"),
        (r#"{"version":1.16}"#.into(), "`version` is not text"),
        (r#"{"environment":null}"#.into(), "`environment` is not text"),
        (r#"{"note":"x"}"#.into(), "it holds `note`"),
        // text that is not what it looks like: an escape, a letter outside plain text, a control
        (r#"{"appCode":"\u0041"}"#.into(), "not plain text, or an escape"),
        (r#"{"appCode":"a\nPartner fee: none"}"#.into(), "not plain text, or an escape"),
        (r#"{"appCode":"a\"b"}"#.into(), "not plain text, or an escape"),
        ("{\"appCode\":\"caf\u{e9}\"}".into(), "not plain text, or an escape"),
        ("{\"appCode\":\"a\u{202e}b\"}".into(), "not plain text, or an escape"),
        ("{\"appCode\":\"a\tb\"}".into(), "not plain text, or an escape"),
    ];
    for (document, why) in &refused {
        match app_data::read(document) {
            Err(said) => assert!(said.contains(why), "{document}\n  said: {said}\n  expected: {why}"),
            Ok(read) => panic!("read: {document}\n  as {read:?}"),
        }
    }
    // and whatever is read is the bytes that were hashed, written again: checked here on its own for the forms above
    for (_, _, document, _) in library() {
        let value: serde_json::Value = serde_json::from_str(document).unwrap();
        assert_eq!(serde_json::to_string(&value).unwrap(), document);
    }
}

/// How a fee and a hook are said, and how an unread document is shown.
#[test]
fn the_words_for_a_fee_a_hook_and_an_unread_document() {
    let twos = "0x2222222222222222222222222222222222222222";
    for (bps, said) in [(1, "0.01%"), (9, "0.09%"), (10, "0.1%"), (25, "0.25%"), (50, "0.5%"), (100, "1%"), (101, "1.01%"), (150, "1.5%"), (1000, "10%"), (9999, "99.99%")] {
        assert_eq!(fee(bps, FeeBase::Volume, TWOS).text(), format!("{said} of each order's volume, to {twos}"));
    }
    assert_eq!(
        fee(2000, FeeBase::Surplus { max_volume_bps: 30 }, TWOS).text(),
        format!("20% of what an order gets above its own limit price, at most 0.3% of its volume, to {twos}")
    );
    assert_eq!(
        fee(5000, FeeBase::PriceImprovement { max_volume_bps: 100 }, TWOS).text(),
        format!("50% of what an order gets above its quote, at most 1% of its volume, to {twos}")
    );
    assert_eq!(Hook { target: TWOS, call_data: "0x0202".into(), gas_limit: "2".into() }.text(), format!("call {twos} with 0x0202, gas 2"));

    // as written, whole when short
    assert_eq!(app_data::as_written(DOCS), DOCS);
    assert_eq!(app_data::as_written(&"a".repeat(app_data::SHOWN)), "a".repeat(app_data::SHOWN));
    // a long one: its beginning and how much more there is
    let long = format!("{}{}", "a".repeat(app_data::SHOWN), "b".repeat(41));
    assert_eq!(app_data::as_written(&long), format!("{} (and 41 more characters)", "a".repeat(app_data::SHOWN)));
    // a reason is whole when short, and cut where what it names is long
    assert_eq!(app_data::read(r#"{"note":1}"#).unwrap_err(), "it holds `note`, which this build does not read");
    let at_most = format!("it holds `{}`, which this build does not read", "a".repeat(app_data::REASON - 43));
    assert_eq!(at_most.len(), app_data::REASON);
    assert_eq!(app_data::read(&format!(r#"{{"{}":1}}"#, "a".repeat(app_data::REASON - 43))).unwrap_err(), at_most);
    assert_eq!(
        app_data::read(&format!(r#"{{"{}":1}}"#, "a".repeat(app_data::REASON - 42))).unwrap_err(),
        format!("{} (and more)", &format!("it holds `{}`, which this build does not read", "a".repeat(app_data::REASON - 42))[..app_data::REASON])
    );
    for (document, begins) in [
        (format!(r#"{{"metadata":{{"{}":1}}}}"#, "m".repeat(5000)), "its metadata holds `mmm"),
        (format!(r#"{{"metadata":{{"partnerFee":{{"recipient":"{}"}}}}}}"#, "r".repeat(5000)), "the `recipient` rrr"),
        (format!(r#"{{"metadata":{{"hooks":{{"pre":[{{"callData":"{}","gasLimit":"1","target":"0x2222222222222222222222222222222222222222"}}]}}}}}}"#, "z".repeat(5000)), "a hook's `callData` zzz"),
    ] {
        let why = app_data::read(&document).unwrap_err();
        assert!(why.starts_with(begins) && why.ends_with(" (and more)") && why.len() == app_data::REASON + " (and more)".len(), "{why}");
    }

    // one that is not plain text is not put on the screen
    for odd in ["{\"a\":\"\u{202e}\"}", "a\nb", "caf\u{e9}", "\u{0}"] {
        let shown = app_data::as_written(odd);
        assert!(shown.starts_with("not shown, it holds characters that are not plain text"), "{shown}");
        assert!(shown.bytes().all(|b| (0x20..=0x7e).contains(&b)), "{shown:?}");
    }
}

// ---- the phone's review ----

fn key(n: u8) -> PublicKey {
    let sk = p256::ecdsa::SigningKey::from_bytes(&[n; 32].into()).unwrap();
    let p = sk.verifying_key().to_sec1_point(false);
    PublicKey { x: p.x().unwrap().as_slice().try_into().unwrap(), y: p.y().unwrap().as_slice().try_into().unwrap() }
}

fn facts() -> Facts {
    let mut names = BTreeMap::new();
    for (address, name) in [(VALIDATOR, "P256Validator"), (POLICY, "AgentPolicy"), (SIGNER, "P256Signer"), (USD, "USDC"), (WETH, "WETH"), (RELAYER, "CoW Swap vault relayer")] {
        names.insert(address, name.to_string());
    }
    let mut tokens = BTreeMap::new();
    tokens.insert(USD, Token { symbol: "USDC".into(), decimals: 6, domain: B256::repeat_byte(9) });
    tokens.insert(WETH, Token { symbol: "WETH".into(), decimals: 18, domain: B256::repeat_byte(8) });
    let mut venues = BTreeMap::new();
    venues.insert(DECODER, Venue { name: "CoW Swap".into(), kind: VenueKind::CowSwap, code_hash: DECODER_CODE, place: SETTLEMENT, spender: RELAYER });
    Facts {
        names,
        tokens,
        venues,
        policy_modules: vec![POLICY],
        payee_policy_modules: vec![POLICY],
        signer_modules: vec![SIGNER],
        trading_policy_modules: vec![POLICY],
        ..Facts::default()
    }
}

/// The owner's operation that installs a mandate with one CoW Swap venue
/// whose orders carry `pinned`, as the phone opens it with `documents`
/// beside it.
fn open(pinned: B256, documents: &[&str]) -> Review {
    let config = kernel::cow_config(pinned, 1800, &[(USD, WETH, U256::from(200_000_000_000_000u64), U256::from(1_000_000u64))]);
    let trading = Trading { period: 86_400, venues: vec![(DECODER, DECODER_CODE, keccak256(&config))], ids: vec![] };
    let params = PolicyParams {
        targets: vec![POLICY],
        selectors: vec![FixedBytes::from([0x27, 0xdd, 0xae, 0x76])],
        max_value_per_op: 0,
        budget: 10u128.pow(16),
        valid_until: NOW + 30 * 86_400,
        tokens: vec![(USD, 200_000_000, 1_000_000_000, B256::ZERO)],
        valid_after: 0,
        payees: vec![],
    };
    let perm = FixedBytes::from([0x73, 0x65, 0x6c, 0x6c]);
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
    let bytes = SignRequest::new(&op, ENTRY, 31337, NOW + 120, None, BTreeMap::new(), None)
        .with_venue_configs(vec![config])
        .with_app_data(documents.iter().map(|d| d.to_string()).collect())
        .to_bytes();
    let mut enrolled = EnrolledAccount::new(31337, ENTRY, ACCOUNT);
    enrolled.validator = Some(VALIDATOR);
    open_request(&bytes, &commitment(&bytes), NOW, &[enrolled], &facts())
}

const WITH_FEE: &str = r#"{"appCode":"agent-keys","metadata":{"partnerFee":{"recipient":"0x2222222222222222222222222222222222222222","volumeBps":50}},"version":"1.16.0"}"#;
const PLAIN: &str = r#"{"appCode":"agent-keys","metadata":{},"version":"1.16.0"}"#;
const FEE_SAID: &str = "0.5% of each order's volume, to 0x2222222222222222222222222222222222222222";

/// No document behind the orders: the zero hash, as before.
#[test]
fn a_venue_whose_orders_carry_no_document_says_so() {
    let r = open(B256::ZERO, &[]);
    assert_eq!(r.verdict, Verdict::Sign, "{}", r.text());
    assert!(r.text().contains("Order data: none (appData is zero)"), "{}", r.text());
    // a document sent beside it changes nothing: nothing pins it
    let r = open(B256::ZERO, &[WITH_FEE]);
    assert_eq!(r.verdict, Verdict::Sign, "{}", r.text());
    assert!(!r.text().contains("Partner fee") && !r.text().contains("agent-keys"), "{}", r.text());
}

/// A hash and no document: the owner is told that what it stands for was
/// not shown, in bold and in the verdict.
#[test]
fn a_hash_without_its_document_is_said_to_be_unshown() {
    let pinned = app_data::hash(WITH_FEE);
    let r = open(pinned, &[]);
    let t = r.text();
    assert_eq!(r.verdict, Verdict::SignWithWarnings(vec!["the orders at CoW Swap carry appData whose document was not shown".into()]), "{t}");
    assert!(t.contains(&format!("! Order data: appData {pinned}: the document it is the hash of was not shown to this phone")), "{t}");
    assert!(!t.contains("Partner fee") && !t.contains("Application"), "{t}");
}

/// The document that hashes to what the venue pins is read and shown: the
/// application, the fee and who receives it, and that nothing is called
/// around an order.
#[test]
fn the_document_behind_the_hash_is_shown_with_its_fee() {
    let pinned = app_data::hash(WITH_FEE);
    let r = open(pinned, &[WITH_FEE]);
    let t = r.text();
    assert_eq!(r.verdict, Verdict::SignWithWarnings(vec![format!("the orders at CoW Swap pay a partner fee: {FEE_SAID}")]), "{t}");
    assert!(t.contains(&format!("Order data: appData {pinned}, the hash of the document that came with this request and says what follows")), "{t}");
    assert!(t.contains("Application: \"agent-keys\" (from the document, unverified)"), "{t}");
    assert!(t.contains(&format!("! Partner fee: {FEE_SAID}")), "{t}");
    assert!(t.contains("A fee is taken: from what an order gets above its own lowest price, never from that price"), "{t}");
    assert!(t.contains("Calls around an order: none"), "{t}");
    // the rest of the venue's terms stand as without a document
    assert!(t.contains("never for less than 0.0002 WETH per 1 USDC") && t.contains("Orders live: at most 30 minutes"), "{t}");

    // without a fee and without hooks there is nothing to warn of
    let r = open(app_data::hash(PLAIN), &[PLAIN]);
    let t = r.text();
    assert_eq!(r.verdict, Verdict::Sign, "{t}");
    assert!(t.contains("Application: \"agent-keys\" (from the document, unverified)") && t.contains("Partner fee: none") && t.contains("Calls around an order: none"), "{t}");
    assert!(!t.contains("A fee is taken"), "{t}");
}

/// A document may name several partner fees. Each is shown in bold and
/// warned of, in the document's order: one shown and the rest passed over
/// would hide who else is paid.
#[test]
fn every_partner_fee_of_a_document_is_shown_and_warned_of() {
    let document = r#"{"appCode":"x","metadata":{"partnerFee":[{"recipient":"0x2222222222222222222222222222222222222222","volumeBps":50},{"maxVolumeBps":30,"recipient":"0x52908400098527886E0F7030069857D2E4169EE7","surplusBps":2000},{"bps":1,"recipient":"0xde709f2102306220921060314715629080e2fb77"}]},"version":"1.16.0"}"#;
    let said = [
        FEE_SAID.to_string(),
        "20% of what an order gets above its own limit price, at most 0.3% of its volume, to 0x52908400098527886E0F7030069857D2E4169EE7".to_string(),
        "0.01% of each order's volume, to 0xde709f2102306220921060314715629080e2fb77".to_string(),
    ];
    let r = open(app_data::hash(document), &[document]);
    let t = r.text();
    assert_eq!(r.verdict, Verdict::SignWithWarnings(said.iter().map(|fee| format!("the orders at CoW Swap pay a partner fee: {fee}")).collect()), "{t}");
    let mut at = 0;
    for fee in &said {
        let row = format!("! Partner fee: {fee}");
        let found = t[at..].find(&row).unwrap_or_else(|| panic!("`{row}` is not shown, or not in the document's order:\n{t}"));
        at += found + row.len();
    }
    assert_eq!(t.matches("Partner fee:").count(), 3, "{t}");
    assert!(!t.contains("Partner fee: none"), "{t}");
    assert_eq!(t.matches("A fee is taken:").count(), 1, "{t}");
}

/// The rule the whole of this stands on: a document is shown only where it
/// hashes to what the venue's config pins. A laptop that sends a harmless
/// document beside a hash that commits to another gets "not shown", and
/// nothing of the harmless one reaches the screen.
#[test]
fn a_document_that_does_not_hash_to_the_pinned_value_is_not_shown() {
    let pinned = app_data::hash(WITH_FEE);
    for sent in [vec![PLAIN], vec![PLAIN, DOCS], vec![""], vec![&WITH_FEE[1..]]] {
        let r = open(pinned, &sent);
        let t = r.text();
        assert_eq!(r.verdict, Verdict::SignWithWarnings(vec!["the orders at CoW Swap carry appData whose document was not shown".into()]), "{t}");
        assert!(t.contains("the document it is the hash of was not shown to this phone"), "{t}");
        assert!(!t.contains("Application") && !t.contains("Partner fee") && !t.contains("agent-keys") && !t.contains("docs-fixture"), "{t}");
    }
    // the same bytes with a line end are another document
    let with_line_end = format!("{WITH_FEE}\n");
    let r = open(pinned, &[&with_line_end]);
    assert!(r.text().contains("was not shown to this phone"), "{}", r.text());
    // among several, the one that hashes to the pinned value is the one shown, wherever it stands
    for sent in [vec![PLAIN, WITH_FEE], vec![WITH_FEE, PLAIN], vec![DOCS, PLAIN, WITH_FEE]] {
        let r = open(pinned, &sent);
        let t = r.text();
        assert!(t.contains(&format!("! Partner fee: {FEE_SAID}")), "{t}");
        assert_eq!(t.matches("Partner fee").count(), 1, "one fee, said once: {t}");
        assert!(!t.contains("docs-fixture") && !t.contains("was not shown"), "{t}");
    }
}

/// Calls around an order are shown each, in bold, and warned of.
#[test]
fn hooks_are_shown_each_and_warned_of() {
    let document = r#"{"appCode":"x","metadata":{"hooks":{"post":[{"callData":"0x0202","gasLimit":"2","target":"0x2222222222222222222222222222222222222222"}],"pre":[{"callData":"0x","gasLimit":"21000","target":"0x52908400098527886E0F7030069857D2E4169EE7"}]}},"version":"1.16.0"}"#;
    let r = open(app_data::hash(document), &[document]);
    let t = r.text();
    assert_eq!(r.verdict, Verdict::SignWithWarnings(vec!["the orders at CoW Swap carry hooks: calls made around each order".into()]), "{t}");
    assert!(t.contains("! Before an order: call 0x52908400098527886E0F7030069857D2E4169EE7 with 0x, gas 21000"), "{t}");
    assert!(t.contains("! After an order: call 0x2222222222222222222222222222222222222222 with 0x0202, gas 2"), "{t}");
    assert!(t.contains("Those calls are: made by CoW's settlement through its hooks contract, not by the account"), "{t}");
    assert!(t.contains("Partner fee: none") && !t.contains("Calls around an order: none"), "{t}");
    assert!(t.find("! Before an order").unwrap() < t.find("! After an order").unwrap(), "{t}");

    // a hook as an order on a test network carried one (an earlier schema, one call after the order, its target in small letters)
    let document = r#"{"appCode":"x","metadata":{"hooks":{"post":[{"callData":"0xb9cde2ca0000000000000000000000000000000000000000000000000000000000000000","gasLimit":"400000","target":"0xde709f2102306220921060314715629080e2fb77"}]}},"version":"1.3.0"}"#;
    let r = open(app_data::hash(document), &[document]);
    let t = r.text();
    assert_eq!(r.verdict, Verdict::SignWithWarnings(vec!["the orders at CoW Swap carry hooks: calls made around each order".into()]), "{t}");
    assert!(t.contains("! After an order: call 0xde709f2102306220921060314715629080e2fb77 with 0xb9cde2ca0000000000000000000000000000000000000000000000000000000000000000, gas 400000"), "{t}");
    assert!(!t.contains("Before an order"), "{t}");
}

/// A document this build does not read is the pinned one all the same: it
/// is shown as written, with the reason, in bold and with a warning. One
/// that is not plain text is not put on the screen at all.
#[test]
fn a_document_this_build_does_not_read_is_shown_as_written() {
    let warning = Verdict::SignWithWarnings(vec!["the orders at CoW Swap carry appData this build cannot read".into()]);
    let r = open(DOCS_HASH, &[DOCS]);
    let t = r.text();
    assert_eq!(r.verdict, warning, "{t}");
    assert!(
        t.contains(&format!(
            "! Order data: appData {DOCS_HASH}: its document came with this request and this build does not read it: its metadata holds `referrer`, which this build does not read. As written: {DOCS}"
        )),
        "{t}"
    );
    assert!(!t.contains("Application") && !t.contains("Partner fee"), "{t}");

    // the document CoW Swap's own app gives a limit order, as CoW's order book returned it: it says more
    // than this build reads (the order's class, the quote's slippage), so nothing of it is said to be read
    let r = open(ORDER_BOOK_HASH, &[ORDER_BOOK]);
    let t = r.text();
    assert_eq!(r.verdict, warning, "{t}");
    assert!(
        t.contains(&format!(
            "! Order data: appData {ORDER_BOOK_HASH}: its document came with this request and this build does not read it: its metadata holds `orderClass`, which this build does not read. As written: {ORDER_BOOK}"
        )),
        "{t}"
    );
    assert!(!t.contains("Application") && !t.contains("Partner fee"), "{t}");

    // two fees under one name: not one of them is said to be the fee
    let twice = r#"{"metadata":{"partnerFee":{"recipient":"0x2222222222222222222222222222222222222222","volumeBps":9999}},"metadata":{}}"#;
    let r = open(app_data::hash(twice), &[twice]);
    let t = r.text();
    assert_eq!(r.verdict, warning, "{t}");
    assert!(t.contains("this build does not read it: it is not in the compact form") && t.contains(&format!("As written: {twice}")), "{t}");
    assert!(!t.contains("Partner fee: none") && !t.contains("! Partner fee"), "{t}");

    // a line of its own inside a document does not become a line of the review
    let forged = "{\"appCode\":\"x\"}\nPartner fee: none\nCalls around an order: none";
    let r = open(app_data::hash(forged), &[forged]);
    let t = r.text();
    assert_eq!(r.verdict, warning, "{t}");
    assert!(t.contains(&format!("As written: not shown, it holds characters that are not plain text ({} bytes)", forged.len())), "{t}");
    assert!(!t.contains("Partner fee: none") && !t.contains("Calls around an order: none"), "{t}");
    let escaped = r#"{"appCode":"x\nPartner fee: none"}"#;
    let r = open(app_data::hash(escaped), &[escaped]);
    let t = r.text();
    assert_eq!(r.verdict, warning, "{t}");
    assert!(!t.contains("\nPartner fee: none") && t.contains(r#"As written: {"appCode":"x\nPartner fee: none"}"#), "{t}");

    // a long one: its beginning, and how much more
    let long = format!(r#"{{"note":"{}"}}"#, "n".repeat(1000));
    let r = open(app_data::hash(&long), &[&long]);
    let t = r.text();
    assert_eq!(r.verdict, warning, "{t}");
    assert!(t.contains(&format!("As written: {} (and {} more characters)", &long[..app_data::SHOWN], long.len() - app_data::SHOWN)), "{t}");

    // and a long name in one: the reason names it as far as a reason goes, so the document does not fill the screen
    // through the reason either
    let named = format!(r#"{{"{}":1}}"#, "n".repeat(100_000));
    let r = open(app_data::hash(&named), &[&named]);
    let t = r.text();
    assert_eq!(r.verdict, warning, "{t}");
    let row = t.lines().find(|l| l.contains("Order data")).unwrap();
    assert!(row.contains(&format!("this build does not read it: it holds `{} (and more). As written: {{\"nnn", "n".repeat(app_data::REASON - 10))), "{row}");
    assert!(row.len() < 1100, "{} characters in one row", row.len());
}

/// The documents travel in the request as `laptop.appData`; a request
/// without them is the request of an earlier build, byte for byte.
/// The laptop holds a request to the size the owner apps read, and names
/// that size once for both: the number here is the one each app declares.
#[test]
fn the_requests_size_cap_is_the_one_both_apps_read_to() {
    assert_eq!(owner_core::request::MAX_REQUEST_BYTES, 64 * 1024);
    let android = include_str!("../../android/app/src/main/kotlin/dev/tpmsign/owner/spike/MainActivity.kt");
    let ios = include_str!("../../ios/OwnerApp/Http.swift");
    assert!(android.contains("const val MAX_REQUEST_BYTES = 64 * 1024") && android.contains("require(body.size <= MAX_REQUEST_BYTES)"));
    assert!(ios.contains("static let maxRequestBytes = 64 * 1024") && ios.contains("if body.count > maxRequestBytes { throw"));
}

#[test]
fn the_documents_travel_in_the_laptops_hints() {
    let op = PackedUserOp {
        sender: ACCOUNT,
        nonce: U256::from(7),
        init_code: Bytes::new(),
        call_data: Bytes::new(),
        account_gas_limits: kernel::pack_gas(1, 1),
        pre_verification_gas: U256::from(1),
        gas_fees: kernel::pack_gas(1, 1),
        paymaster_and_data: Bytes::new(),
    };
    let plain = SignRequest::new(&op, ENTRY, 31337, NOW + 120, None, BTreeMap::new(), None);
    assert!(!String::from_utf8(plain.to_bytes()).unwrap().contains("appData"));
    assert_eq!(plain.clone().with_app_data(vec![]).to_bytes(), plain.to_bytes());
    let with = plain.clone().with_app_data(vec![WITH_FEE.to_string(), PLAIN.to_string()]);
    let json: serde_json::Value = serde_json::from_slice(&with.to_bytes()).unwrap();
    assert_eq!(json["laptop"]["appData"], serde_json::json!([WITH_FEE, PLAIN]));
    let back = SignRequest::parse(&with.to_bytes(), NOW, 0).unwrap();
    assert_eq!(back.laptop.app_data, vec![WITH_FEE.to_string(), PLAIN.to_string()]);
    assert_eq!(SignRequest::parse(&plain.to_bytes(), NOW, 0).unwrap().laptop.app_data, Vec::<String>::new());
}

/// A document is the laptop's, and so are the names in it: they stand in
/// quotes and are marked as unverified, so that none reads as a name this
/// build vouches for, and one longer than any label is counted, not shown.
#[test]
fn a_documents_names_are_never_the_builds_own() {
    let shown = |code: &str, environment: Option<&str>| {
        let environment = environment.map(|e| format!(r#""environment":"{e}","#)).unwrap_or_default();
        let document = format!(r#"{{"appCode":"{code}",{environment}"metadata":{{}},"version":"1.16.0"}}"#);
        let t = open(app_data::hash(&document), &[&document]).text();
        t.lines().find(|l| l.trim().starts_with("Application: ")).unwrap_or_else(|| panic!("{t}")).trim().to_string()
    };
    assert_eq!(shown("CoW Swap", Some("verified in this build")), r#"Application: "CoW Swap", environment "verified in this build" (from the document, unverified)"#);
    let (longest, longer) = ("a".repeat(32), "a".repeat(33));
    assert_eq!(shown(&longest, None), format!(r#"Application: "{longest}" (from the document, unverified)"#));
    assert_eq!(shown(&longer, Some(&longer)), "Application: a name of 33 characters, not shown, environment a name of 33 characters, not shown (from the document, unverified)");
    assert_eq!(shown("", None), "Application: a name of 0 characters, not shown (from the document, unverified)");
}
