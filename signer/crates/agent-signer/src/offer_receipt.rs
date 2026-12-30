//! x402's `offer-receipt` extension, read from the buyer's side (#665).
//!
//! A seller may sign the terms it offers (`extensions["offer-receipt"].info.offers[]`
//! in the `402`) and sign a receipt once it has delivered
//! (`extensions["offer-receipt"].info.receipt` in the settlement response):
//! statements of the seller's that can be shown to a third party. This file
//! reads them and says who signed. It moves nothing: what an account pays is
//! the mandate's to hold, and whether a payment took place is the token's to
//! say (`x402.rs`).
//!
//! An artifact in the `eip712` format is checked here: the digest under the
//! extension's own domain (`x402 offer` or `x402 receipt`, version `1`,
//! chain id 1, no verifying contract), the signer recovered and compared
//! with the option's `payTo`. The extension lets a seller sign with a key of
//! its own, whose right to sign comes from a DID document or a DNS record;
//! this client resolves neither, so such a signer is named and not judged.
//! The `jws` format is read for its terms and its signature is not checked.
//!
//! What a payload says is the seller's text: on a line it is written with
//! `{:?}`, so that a line break or a terminal's control character in it
//! stays inside its quotes.

use alloy::primitives::{keccak256, Address, Signature, B256, U256};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use serde_json::{json, Map, Value};

/// The extension's name in a server's `extensions`.
const OFFER_RECEIPT: &str = "offer-receipt";
/// The one version of an offer's and a receipt's payload there is.
const VERSION: u64 = 1;

const OFFER_TYPE: &str =
    "Offer(uint256 version,string resourceUrl,string scheme,string network,string asset,string payTo,string amount,uint256 validUntil)";
const RECEIPT_TYPE: &str = "Receipt(uint256 version,string network,string resourceUrl,string payer,uint256 issuedAt,string transaction)";
/// How far from this machine's time a receipt's `issuedAt` may be and still
/// be taken as issued for the payment just made: an hour, as x402's own
/// client allows.
const RECEIPT_AGE_SECS: u64 = 3600;

/// Who signed an offer or a receipt, as far as this client can say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Signer {
    /// The key of the option's `payTo`: the seller's own statement.
    Payee(Address),
    /// A valid signature of another key. The extension allows a seller one;
    /// whether this key signs for the seller is not looked up here.
    Another(Address),
    /// No statement of anyone's: a payload that is not of the extension's
    /// form, or a signature that is none of the payload as it came.
    NotValid(String),
    /// The `jws` format: read, and its signature not checked.
    NotChecked,
}

impl Signer {
    /// One word for the record and for `pay_x402`.
    pub fn word(&self) -> &'static str {
        match self {
            Signer::Payee(_) => "payee",
            Signer::Another(_) => "another key",
            Signer::NotValid(_) => "not valid",
            Signer::NotChecked => "not checked",
        }
    }

    /// The key that signed, where a signature was checked and is one.
    pub fn address(&self) -> Option<Address> {
        match self {
            Signer::Payee(by) | Signer::Another(by) => Some(*by),
            Signer::NotValid(_) | Signer::NotChecked => None,
        }
    }

    fn says(&self) -> String {
        match self {
            Signer::Payee(by) => format!("signed by the payee, {by}"),
            Signer::Another(by) => {
                format!("signed by another key than the payee's, {by}: whether that key signs for the seller is not looked up here")
            }
            Signer::NotValid(why) => format!("not valid ({why}): it states nothing"),
            Signer::NotChecked => "in the jws format: read, its signature not checked".to_string(),
        }
    }

    fn json(&self) -> Value {
        let why = match self {
            Signer::Payee(_) | Signer::Another(_) => None,
            Signer::NotValid(why) => Some(why.as_str()),
            Signer::NotChecked => Some("the jws format's signature is not checked by this client"),
        };
        json!({"check": self.word(), "signer": self.address().map(|by| by.to_string()), "why": why})
    }
}

/// The signed offer of the option paid.
#[derive(Debug, Clone, PartialEq)]
pub struct Offer {
    /// As the server sent it.
    pub signed: Value,
    pub signer: Signer,
    /// The URL the offer is for, in the seller's words.
    pub resource_url: String,
    /// That URL is the one that answered `402`.
    pub for_url_asked: bool,
    /// When the offer ends, in seconds; 0 for one that names no end.
    pub valid_until: u64,
}

impl Offer {
    /// The offer ended before `now`: the server may refuse a payment of it.
    pub fn ended(&self, now: u64) -> bool {
        self.valid_until != 0 && self.valid_until < now
    }

    /// Why an option whose own offer has ended is passed over: the server may
    /// refuse a payment of it, and the amount would stay booked for nothing.
    /// An offer with no valid signature states nothing, its end included.
    pub fn over(&self, now: u64) -> Option<String> {
        (self.ended(now) && !matches!(self.signer, Signer::NotValid(_))).then(|| format!("its signed offer ended at {} ({} s ago)", self.valid_until, now.saturating_sub(self.valid_until)))
    }

    /// One line: who signed, for which URL, until when. `asked` is the URL
    /// that answered `402`, named where the offer is for another.
    pub fn line(&self, asked: &str) -> String {
        let mut line = format!("{}, for {:?}", self.signer.says(), self.resource_url);
        if !self.for_url_asked {
            line.push_str(&format!(" (the URL asked was {asked})"));
        }
        if self.valid_until != 0 {
            line.push_str(&format!(", valid until {}", self.valid_until));
        }
        line
    }

    pub fn json(&self) -> Value {
        let mut v = self.signer.json();
        v["forThisUrl"] = json!(self.for_url_asked);
        v["signed"] = self.signed.clone();
        v
    }
}

/// The seller's signed receipt.
#[derive(Debug, Clone, PartialEq)]
pub struct Receipt {
    /// As the server sent it.
    pub signed: Value,
    pub signer: Signer,
    /// Where the receipt is not of this payment: another payer, another
    /// network, a URL that is neither the one asked nor the offer's,
    /// another transaction than the settlement's, a time of issue more than
    /// an hour from now. Empty for a receipt of this payment.
    pub other: Vec<String>,
    /// When it was issued, in seconds, as the seller says.
    pub issued_at: u64,
    /// The transaction it names, where it names one.
    pub transaction: Option<String>,
}

impl Receipt {
    /// The seller's own statement of this payment: signed by the payee, and
    /// nothing in it of another payment.
    pub fn of_this_payment(&self) -> bool {
        matches!(self.signer, Signer::Payee(_)) && self.other.is_empty()
    }

    pub fn line(&self) -> String {
        let mut line = self.signer.says();
        if !matches!(self.signer, Signer::NotValid(_)) {
            line.push_str(&format!(", issued at {}", self.issued_at));
            if let Some(tx) = &self.transaction {
                line.push_str(&format!(", naming transaction {tx:?}"));
            }
            if !self.other.is_empty() {
                line.push_str(&format!("; not of this payment: {}", self.other.join("; ")));
            }
        }
        line
    }

    pub fn json(&self) -> Value {
        let mut v = self.signer.json();
        v["signed"] = self.signed.clone();
        v["ofThisPayment"] = json!(self.of_this_payment());
        v["other"] = json!(self.other);
        v
    }
}

/// Two URLs that name the same resource: equal once parsed (a host's case
/// and a default port aside), or equal as text where one does not parse.
fn same_url(a: &str, b: &str) -> bool {
    use alloy::transports::http::reqwest::Url;
    match (Url::parse(a), Url::parse(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

fn word(n: u64) -> B256 {
    B256::from(U256::from(n).to_be_bytes::<32>())
}

fn text(s: &str) -> B256 {
    keccak256(s.as_bytes())
}

/// EIP-712's `hashStruct`: the type's hash, then each field's word.
fn hash_struct(type_string: &str, fields: &[B256]) -> B256 {
    let mut encoded = keccak256(type_string.as_bytes()).to_vec();
    for field in fields {
        encoded.extend_from_slice(field.as_slice());
    }
    keccak256(&encoded)
}

/// The digest a seller signs: `struct_hash` under the extension's domain of
/// that `name`, version `1` and chain id 1, whatever network the payment is
/// on: the domain has no verifying contract, and nothing here goes on chain.
fn signing_digest(name: &str, struct_hash: B256) -> B256 {
    let domain = hash_struct("EIP712Domain(string name,string version,uint256 chainId)", &[text(name), text("1"), word(1)]);
    keccak256([&[0x19, 0x01][..], domain.as_slice(), struct_hash.as_slice()].concat())
}

/// A payload's field that must be a string.
fn string<'a>(payload: &'a Map<String, Value>, key: &str) -> Result<&'a str, String> {
    payload.get(key).and_then(Value::as_str).ok_or_else(|| format!("`{key}` is not a string"))
}

/// A payload's field that must be a whole number: `absent` where the field
/// may be left out.
fn whole(payload: &Map<String, Value>, key: &str, absent: Option<u64>) -> Result<u64, String> {
    match (payload.get(key), absent) {
        (None, Some(absent)) => Ok(absent),
        (Some(v), _) => v.as_u64().ok_or_else(|| format!("`{key}` is not a whole number")),
        (None, None) => Err(format!("`{key}` is missing")),
    }
}

fn version(payload: &Map<String, Value>) -> Result<(), String> {
    match whole(payload, "version", None)? {
        VERSION => Ok(()),
        other => Err(format!("version {other} of the payload is not one this client knows")),
    }
}

/// What an offer's payload says, and the digest its seller signs.
struct OfferTerms {
    resource_url: String,
    scheme: String,
    network: String,
    asset: String,
    pay_to: String,
    amount: String,
    valid_until: u64,
    digest: B256,
}

fn offer_terms(payload: &Map<String, Value>) -> Result<OfferTerms, String> {
    version(payload)?;
    let s = |key| string(payload, key).map(str::to_string);
    let (resource_url, scheme, network, asset, pay_to, amount) = (s("resourceUrl")?, s("scheme")?, s("network")?, s("asset")?, s("payTo")?, s("amount")?);
    // a field left out is signed as 0, and 0 says there is no end
    let valid_until = whole(payload, "validUntil", Some(0))?;
    let fields = [word(VERSION), text(&resource_url), text(&scheme), text(&network), text(&asset), text(&pay_to), text(&amount), word(valid_until)];
    let digest = signing_digest("x402 offer", hash_struct(OFFER_TYPE, &fields));
    Ok(OfferTerms { resource_url, scheme, network, asset, pay_to, amount, valid_until, digest })
}

/// What a receipt's payload says, and the digest its seller signs.
struct ReceiptTerms {
    network: String,
    resource_url: String,
    payer: String,
    issued_at: u64,
    transaction: String,
    digest: B256,
}

fn receipt_terms(payload: &Map<String, Value>) -> Result<ReceiptTerms, String> {
    version(payload)?;
    let s = |key| string(payload, key).map(str::to_string);
    let (network, resource_url, payer) = (s("network")?, s("resourceUrl")?, s("payer")?);
    let issued_at = whole(payload, "issuedAt", None)?;
    // a field left out is signed as the empty string, and that says no transaction is named
    let transaction = match payload.get("transaction") {
        None => String::new(),
        Some(_) => s("transaction")?,
    };
    let fields = [word(VERSION), text(&network), text(&resource_url), text(&payer), word(issued_at), text(&transaction)];
    let digest = signing_digest("x402 receipt", hash_struct(RECEIPT_TYPE, &fields));
    Ok(ReceiptTerms { network, resource_url, payer, issued_at, transaction, digest })
}

/// The address that signed `digest`: `signature` is 65 bytes of hexadecimal,
/// r, s and v.
fn recover(signature: Option<&Value>, digest: B256) -> Result<Address, String> {
    let hex_text = signature.and_then(Value::as_str).ok_or("`signature` is not a string")?;
    let raw = hex::decode(hex_text.strip_prefix("0x").unwrap_or(hex_text)).map_err(|_| "`signature` is not hexadecimal")?;
    if raw.len() != 65 {
        return Err(format!("`signature` is {} bytes, not 65", raw.len()));
    }
    let signature = Signature::from_raw(&raw).map_err(|e| format!("`signature` is no signature: {e}"))?;
    signature.recover_address_from_prehash(&digest).map_err(|e| format!("no key recovers from `signature`: {e}"))
}

/// The payload of an artifact and whether its signature can be checked here:
/// an `eip712` artifact's own `payload`, or the payload inside a `jws`
/// string, which is read for its terms only.
fn payload(artifact: &Value) -> Result<(Map<String, Value>, bool), String> {
    match artifact.get("format").and_then(Value::as_str) {
        Some("eip712") => {
            let payload = artifact.get("payload").and_then(Value::as_object).ok_or("`payload` is not an object")?;
            Ok((payload.clone(), true))
        }
        Some("jws") => {
            let compact = artifact.get("signature").and_then(Value::as_str).ok_or("`signature` is not a string")?;
            let mut parts = compact.split('.');
            let (Some(_), Some(body), Some(_), None) = (parts.next(), parts.next(), parts.next(), parts.next()) else {
                return Err("`signature` is not a JWS of three parts".to_string());
            };
            let raw = URL_SAFE_NO_PAD.decode(body).map_err(|_| "the JWS payload is not base64url")?;
            let payload: Value = serde_json::from_slice(&raw).map_err(|_| "the JWS payload is not JSON")?;
            Ok((payload.as_object().ok_or("the JWS payload is not an object")?.clone(), false))
        }
        Some(other) => Err(format!("the format {other:?} is neither eip712 nor jws")),
        None => Err("`format` is not a string".to_string()),
    }
}

/// The signer of an artifact whose terms were read: recovered and compared
/// with the payee for `eip712`, not checked for `jws`.
fn signer(artifact: &Value, checked: bool, digest: B256, payee: Option<Address>) -> Signer {
    if !checked {
        return Signer::NotChecked;
    }
    match recover(artifact.get("signature"), digest) {
        Ok(by) if Some(by) == payee => Signer::Payee(by),
        Ok(by) => Signer::Another(by),
        Err(why) => Signer::NotValid(why),
    }
}

/// The signed offers a `402` carries: `extensions["offer-receipt"].info.offers`,
/// where that is a list.
pub fn offers(required: &Value) -> &[Value] {
    required.get("extensions").and_then(|e| e.get(OFFER_RECEIPT)).and_then(|e| e.pointer("/info/offers")).and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default()
}

/// The signed offer of one option of the server's list, `accepted`: one
/// whose signed terms are that option's (`scheme`, `network` and `amount`,
/// each the same text; `asset` and `payTo`, each the same address), as the
/// extension has a client match them. `acceptIndex` decides nothing: it is
/// not signed. An offer that does not read (no payload of the extension's
/// form) is no option's. `asked` is the URL that answered `402`. Of several
/// the first in force at `now` is taken, else the first that has ended, and
/// one with no valid signature last: a seller may leave an old offer beside
/// its current one (#781).
pub fn offer_for(offers: &[Value], accepted: &Value, asked: &str, now: u64) -> Option<Offer> {
    let of_option = |key: &str| accepted.get(key).and_then(Value::as_str);
    let payee = of_option("payTo").and_then(|to| to.parse::<Address>().ok());
    // an address may be written in either case: the same one is the same term
    let same_address = |key: &str, signed: &str| match (of_option(key).map(str::parse::<Address>), signed.parse::<Address>()) {
        (Some(Ok(listed)), Ok(signed)) => listed == signed,
        _ => of_option(key) == Some(signed),
    };
    let of_the_terms = offers.iter().filter_map(|signed| {
        let (payload, checked) = payload(signed).ok()?;
        let terms = offer_terms(&payload).ok()?;
        let same = of_option("scheme") == Some(&terms.scheme)
            && of_option("network") == Some(&terms.network)
            && of_option("amount") == Some(&terms.amount)
            && same_address("asset", &terms.asset)
            && same_address("payTo", &terms.pay_to);
        same.then(|| Offer {
            signed: signed.clone(),
            signer: signer(signed, checked, terms.digest, payee),
            for_url_asked: same_url(asked, &terms.resource_url),
            resource_url: terms.resource_url,
            valid_until: terms.valid_until,
        })
    });
    // the first of the least
    of_the_terms.min_by_key(|offer| match offer.signer {
        Signer::NotValid(_) => 2,
        _ if offer.ended(now) => 1,
        _ => 0,
    })
}

/// The signed offers that name option `index` by `acceptIndex` and sign
/// other terms than that option's, or none that read: worth a line, since
/// such an offer says nothing of the option it points at.
pub fn misdirected(offers: &[Value], accepted: &Value, index: usize) -> usize {
    let points_here = |o: &&Value| o.get("acceptIndex").and_then(Value::as_u64).and_then(|i| usize::try_from(i).ok()) == Some(index);
    offers.iter().filter(points_here).filter(|o| offer_for(std::slice::from_ref(*o), accepted, "", 0).is_none()).count()
}

/// What a receipt is read against: the payment just made.
#[derive(Clone, Copy)]
pub struct Payment<'a> {
    pub payee: Address,
    pub payer: Address,
    /// `eip155:<chain id>`.
    pub network: &'a str,
    /// The URL that answered `402` and was paid.
    pub asked: &'a str,
    /// The signed offer of the option paid, where there was one.
    pub offer: Option<&'a Offer>,
    /// This machine's time, in seconds.
    pub now: u64,
}

/// The receipt a settlement response carries
/// (`extensions["offer-receipt"].info.receipt`), read against the payment:
/// its payee and payer, its network, its URL, the transaction the
/// settlement names, and the time. A receipt's URL is the payment's where it
/// is the URL asked or the signed offer's: a seller may sign the one in the
/// offer and the other in the receipt.
pub fn receipt(settlement: Option<&Value>, of: &Payment) -> Option<Receipt> {
    let Payment { payee, payer, network, asked, offer, now } = *of;
    let settlement = settlement?;
    let signed = settlement.get("extensions").and_then(|e| e.get(OFFER_RECEIPT)).and_then(|e| e.pointer("/info/receipt"))?;
    let not_valid = |why: String| Receipt { signed: signed.clone(), signer: Signer::NotValid(why), other: Vec::new(), issued_at: 0, transaction: None };
    let (payload, checked) = match payload(signed) {
        Ok(read) => read,
        Err(why) => return Some(not_valid(why)),
    };
    let terms = match receipt_terms(&payload) {
        Ok(terms) => terms,
        Err(why) => return Some(not_valid(why)),
    };
    let mut other = Vec::new();
    if terms.payer.parse::<Address>().ok() != Some(payer) {
        other.push(format!("its payer is {:?}", terms.payer));
    }
    if terms.network != network {
        other.push(format!("its network is {:?}", terms.network));
    }
    if !same_url(asked, &terms.resource_url) && !offer.is_some_and(|o| same_url(&o.resource_url, &terms.resource_url)) {
        let nor = if offer.is_some() { " nor the signed offer's" } else { "" };
        other.push(format!("it is for {:?}, which is not the URL asked{nor}", terms.resource_url));
    }
    let settled = settlement.get("transaction").and_then(Value::as_str);
    if let (false, Some(settled)) = (terms.transaction.is_empty(), settled) {
        if !terms.transaction.eq_ignore_ascii_case(settled) {
            other.push(format!("it names transaction {:?}, and the settlement {settled:?}", terms.transaction));
        }
    }
    if terms.issued_at.abs_diff(now) > RECEIPT_AGE_SECS {
        other.push(format!("it was issued at {}, more than an hour from this machine's time, {now}", terms.issued_at));
    }
    Some(Receipt {
        signed: signed.clone(),
        signer: signer(signed, checked, terms.digest, Some(payee)),
        other,
        issued_at: terms.issued_at,
        transaction: (!terms.transaction.is_empty()).then_some(terms.transaction),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Offers and receipts signed by x402's own package, with the digest
    /// and the signer that package gives for each
    /// (`tests/fixtures/x402-offer-receipt.mjs` writes the file).
    fn vectors() -> Value {
        serde_json::from_str(include_str!("../tests/fixtures/x402-offer-receipt.json")).unwrap()
    }

    fn address(v: &Value) -> Address {
        v.as_str().unwrap().parse().unwrap()
    }

    fn object(v: &Value) -> &Map<String, Value> {
        v.as_object().unwrap()
    }

    /// The option of a server's list that a signed offer's payload is of.
    fn option_of(payload: &Value) -> Value {
        json!({"scheme": payload["scheme"], "network": payload["network"], "asset": payload["asset"],
               "payTo": payload["payTo"], "amount": payload["amount"], "maxTimeoutSeconds": 60})
    }

    /// A settlement response that carries `receipt`.
    fn settlement(receipt: &Value) -> Value {
        json!({"success": true, "extensions": {"offer-receipt": {"info": {"receipt": receipt}}}})
    }

    /// The receipt read as the payment it is of: its own payer, network, URL and time.
    fn read(signed: &Value, payee: Address) -> Receipt {
        let p = &signed["payload"];
        let of = Payment {
            payee,
            payer: address(&p["payer"]),
            network: p["network"].as_str().unwrap(),
            asked: p["resourceUrl"].as_str().unwrap(),
            offer: None,
            now: p["issuedAt"].as_u64().unwrap(),
        };
        receipt(Some(&settlement(signed)), &of).unwrap()
    }

    /// The payload inside a `jws` artifact, as this client reads it.
    fn receipt_payload_of(jws: &Value) -> Value {
        Value::Object(payload(jws).unwrap().0)
    }

    /// A payment no receipt is of: what an artifact that does not read is read against.
    fn no_payment(payee: Address) -> Payment<'static> {
        Payment { payee, payer: Address::ZERO, network: "eip155:8453", asked: "", offer: None, now: 0 }
    }

    #[test]
    fn the_digests_and_the_signers_are_those_of_x402s_own_package() {
        let v = vectors();
        let payee = address(&v["payee"]);
        let (offers, receipts) = (v["offers"].as_array().unwrap(), v["receipts"].as_array().unwrap());
        assert_eq!((offers.len(), receipts.len()), (4, 3));
        for case in offers {
            let (what, signed) = (&case["what"], &case["signed"]);
            let terms = offer_terms(object(&signed["payload"])).unwrap();
            assert_eq!(terms.digest.to_string(), case["digest"].as_str().unwrap(), "{what}");
            assert_eq!(recover(signed.get("signature"), terms.digest).unwrap(), address(&case["signer"]), "{what}");
            let url = signed["payload"]["resourceUrl"].as_str().unwrap();
            let offer = offer_for(std::slice::from_ref(signed), &option_of(&signed["payload"]), url, 0).unwrap_or_else(|| panic!("{what}: not matched"));
            let by = address(&case["signer"]);
            assert_eq!(offer.signer, if by == payee { Signer::Payee(by) } else { Signer::Another(by) }, "{what}");
            assert_eq!((offer.for_url_asked, offer.valid_until), (true, signed["payload"]["validUntil"].as_u64().unwrap()), "{what}");
            assert_eq!(offer.signed, *signed, "{what}: kept as it came");
        }
        for case in receipts {
            let (what, signed) = (&case["what"], &case["signed"]);
            let terms = receipt_terms(object(&signed["payload"])).unwrap();
            assert_eq!(terms.digest.to_string(), case["digest"].as_str().unwrap(), "{what}");
            let got = read(signed, payee);
            let by = address(&case["signer"]);
            assert_eq!(got.signer, if by == payee { Signer::Payee(by) } else { Signer::Another(by) }, "{what}");
            assert_eq!(got.other, Vec::<String>::new(), "{what}");
            assert_eq!(got.of_this_payment(), by == payee, "{what}");
            let named = signed["payload"]["transaction"].as_str().filter(|t| !t.is_empty()).map(str::to_string);
            assert_eq!(got.transaction, named, "{what}");
        }
        // the two keys of the vectors are 1 and 2: the two signers differ, and both were seen
        assert_ne!(payee, address(&v["another"]));
        assert!(offers.iter().chain(receipts).any(|c| address(&c["signer"]) == address(&v["another"])));
    }

    #[test]
    fn a_field_left_out_is_signed_as_the_one_that_says_it_is_unused() {
        let v = vectors();
        // `validUntil` 0 and `transaction` "": the same digest with the field and without it
        let with = &v["offers"][1]["signed"]["payload"];
        assert_eq!(with["validUntil"], 0);
        let mut without = with.clone();
        without.as_object_mut().unwrap().remove("validUntil");
        assert_eq!(offer_terms(object(&without)).unwrap().digest, offer_terms(object(with)).unwrap().digest);
        let with = &v["receipts"][0]["signed"]["payload"];
        assert_eq!(with["transaction"], "");
        let mut without = with.clone();
        without.as_object_mut().unwrap().remove("transaction");
        assert_eq!(receipt_terms(object(&without)).unwrap().digest, receipt_terms(object(with)).unwrap().digest);
        // and an offer that names no end never ends
        let offer = offer_for(std::slice::from_ref(&v["offers"][1]["signed"]), &option_of(&v["offers"][1]["signed"]["payload"]), "", 0).unwrap();
        assert!(!offer.ended(u64::MAX));
    }

    #[test]
    fn a_field_changed_after_signing_is_no_longer_the_payees_statement() {
        let v = vectors();
        let payee = address(&v["payee"]);
        let signed = &v["offers"][0]["signed"];
        let changes: [(&str, Value); 8] = [
            ("resourceUrl", json!("https://api.example.com/premium-data2")),
            ("scheme", json!("upto")),
            ("network", json!("eip155:1")),
            ("asset", json!("0x833589fCD6eDb6E08f4c7C32D4f71b54bdA02914")),
            // the same address in the other case is another string, and the signature is of the string
            ("payTo", json!(v["payee"].as_str().unwrap().to_lowercase())),
            ("amount", json!("9999")),
            ("validUntil", json!(1703123517u64)),
            ("validUntil", json!(0)),
        ];
        for (field, to) in &changes {
            let mut changed = signed.clone();
            assert_ne!(&changed["payload"][*field], to);
            changed["payload"][*field] = to.clone();
            // matched against its own changed terms, so that the match is not what refuses it
            let offer = offer_for(std::slice::from_ref(&changed), &option_of(&changed["payload"]), "", 0).unwrap();
            assert!(matches!(offer.signer, Signer::Another(by) if by != payee), "{field}: {:?}", offer.signer);
        }
        let signed = &v["receipts"][1]["signed"];
        let changes: [(&str, Value); 5] = [
            ("network", json!("eip155:8453")),
            ("resourceUrl", json!("http://127.0.0.1:4021/quote2")),
            ("payer", json!("0x857b06519E91e3A54538791bDbb0E22373e36b67")),
            ("issuedAt", json!(1766793601u64)),
            ("transaction", json!("")),
        ];
        for (field, to) in &changes {
            let mut changed = signed.clone();
            assert_ne!(&changed["payload"][*field], to);
            changed["payload"][*field] = to.clone();
            let got = read(&changed, payee);
            assert!(matches!(got.signer, Signer::Another(by) if by != payee), "{field}: {:?}", got.signer);
            assert!(!got.of_this_payment(), "{field}");
        }
        // another receipt's signature under this one, and the two artifacts' domains differ
        let mut crossed = v["receipts"][0]["signed"].clone();
        crossed["signature"] = v["receipts"][1]["signed"]["signature"].clone();
        assert!(matches!(read(&crossed, payee).signer, Signer::Another(by) if by != payee));
        assert_ne!(signing_digest("x402 offer", B256::ZERO), signing_digest("x402 receipt", B256::ZERO));
    }

    #[test]
    fn a_signature_that_is_none_states_nothing() {
        let v = vectors();
        let payee = address(&v["payee"]);
        let good = v["receipts"][0]["signed"]["signature"].as_str().unwrap().to_string();
        let bad: Vec<Value> = vec![
            Value::Null,
            json!(7),
            json!(["0x00"]),
            json!(""),
            json!("0x"),
            json!("0xzz"),
            json!(good[..good.len() - 2]),
            json!(format!("{good}00")),
            json!(format!("0x{}", "00".repeat(65))),
            json!(format!("0x{}", "ff".repeat(65))),
            // r of 0 and a good s and v
            json!(format!("0x{}{}", "00".repeat(32), &good[66..])),
        ];
        for signature in &bad {
            let mut receipt = v["receipts"][0]["signed"].clone();
            receipt["signature"] = signature.clone();
            let got = read(&receipt, payee);
            assert!(matches!(got.signer, Signer::NotValid(_)), "{signature}: {:?}", got.signer);
            assert!(!got.of_this_payment());
            assert!(got.line().starts_with("not valid ("), "{}", got.line());
            let mut offer = v["offers"][0]["signed"].clone();
            offer["signature"] = signature.clone();
            let got = offer_for(std::slice::from_ref(&offer), &option_of(&offer["payload"]), "", 0).unwrap();
            assert!(matches!(got.signer, Signer::NotValid(_)), "{signature}: {:?}", got.signer);
        }
        // a signature with its v as 0 or 1 where the package writes 27 or 28 is the same signature
        let v_byte = u8::from_str_radix(&good[good.len() - 2..], 16).unwrap();
        assert!(v_byte == 27 || v_byte == 28);
        let mut receipt = v["receipts"][0]["signed"].clone();
        receipt["signature"] = json!(format!("{}{:02x}", &good[..good.len() - 2], v_byte.wrapping_sub(27)));
        assert_eq!(read(&receipt, payee).signer, Signer::Payee(payee));
        // and without the 0x
        receipt["signature"] = json!(good.trim_start_matches("0x"));
        assert_eq!(read(&receipt, payee).signer, Signer::Payee(payee));
    }

    #[test]
    fn what_is_not_of_the_extensions_form_is_no_offer_and_no_valid_receipt() {
        let v = vectors();
        let payee = address(&v["payee"]);
        let (offer, receipt) = (&v["offers"][0]["signed"], &v["receipts"][0]["signed"]);
        let with = |of: &Value, pointer: &str, to: Option<Value>| {
            let mut changed = of.clone();
            let (parent, key) = pointer.rsplit_once('/').unwrap();
            let parent = if parent.is_empty() { &mut changed } else { changed.pointer_mut(parent).unwrap() };
            match to {
                Some(to) => parent[key] = to,
                None => drop(parent.as_object_mut().unwrap().remove(key)),
            }
            changed
        };
        let mut not_offers = vec![Value::Null, json!(1), json!("offer"), json!([]), json!({}), json!({"format": "eip712"})];
        for (pointer, to) in [
            ("/format", Some(json!("EIP712"))),
            ("/format", Some(json!("ed25519"))),
            ("/format", Some(json!(712))),
            ("/format", None),
            ("/payload", None),
            ("/payload", Some(json!("{}"))),
            ("/payload", Some(json!([]))),
            ("/payload/version", None),
            ("/payload/version", Some(json!(2))),
            ("/payload/version", Some(json!(0))),
            ("/payload/version", Some(json!("1"))),
            ("/payload/version", Some(json!(1.5))),
            ("/payload/version", Some(json!(-1))),
            ("/payload/resourceUrl", None),
            ("/payload/resourceUrl", Some(json!(7))),
            ("/payload/scheme", None),
            ("/payload/network", Some(Value::Null)),
            ("/payload/asset", Some(json!({}))),
            ("/payload/payTo", None),
            ("/payload/amount", Some(json!(10000))),
            ("/payload/validUntil", Some(json!("1703123516"))),
            ("/payload/validUntil", Some(json!(-5))),
            ("/payload/validUntil", Some(json!(1.5))),
            ("/payload/validUntil", Some(Value::Null)),
        ] {
            not_offers.push(with(offer, pointer, to));
        }
        let option = option_of(&offer["payload"]);
        for odd in &not_offers {
            assert_eq!(offer_for(std::slice::from_ref(odd), &option, "", 0), None, "{odd}");
        }
        // among them, the good one is still found, wherever it stands
        let mut list = not_offers.clone();
        list.push(offer.clone());
        list.extend(not_offers.iter().cloned());
        assert_eq!(offer_for(&list, &option, "", 0).unwrap().signer, Signer::Payee(payee));

        for (pointer, to) in [
            ("/format", Some(json!("pgp"))),
            ("/format", None),
            ("/payload", None),
            ("/payload", Some(json!(3))),
            ("/payload/version", Some(json!(2))),
            ("/payload/version", None),
            ("/payload/network", None),
            ("/payload/resourceUrl", Some(json!([]))),
            ("/payload/payer", None),
            ("/payload/payer", Some(json!(0))),
            ("/payload/issuedAt", None),
            ("/payload/issuedAt", Some(json!("1703123456"))),
            ("/payload/issuedAt", Some(json!(-1))),
            ("/payload/transaction", Some(json!(0))),
            ("/payload/transaction", Some(Value::Null)),
        ] {
            let odd = with(receipt, pointer, to);
            let got = super::receipt(Some(&settlement(&odd)), &no_payment(payee)).unwrap();
            assert!(matches!(got.signer, Signer::NotValid(_)), "{pointer}: {:?}", got.signer);
            assert!(!got.of_this_payment() && got.signed == odd);
        }
        for odd in [Value::Null, json!(1), json!("receipt"), json!([]), json!({})] {
            let got = super::receipt(Some(&settlement(&odd)), &no_payment(payee)).unwrap();
            assert!(matches!(got.signer, Signer::NotValid(_)), "{odd}: {:?}", got.signer);
        }
        // no settlement, or one with no receipt in the extension's place: no receipt, and nothing said
        let no_receipt = |s: Value| super::receipt(Some(&s), &no_payment(payee));
        assert_eq!(super::receipt(None, &no_payment(payee)), None);
        for none in [
            json!({"success": true}),
            json!({"success": true, "extensions": null}),
            json!({"success": true, "extensions": []}),
            json!({"success": true, "extensions": {"offer-receipt": null}}),
            json!({"success": true, "extensions": {"offer-receipt": {"info": {}}}}),
            json!({"success": true, "extensions": {"offer-receipt": {"receipt": receipt}}}),
            json!({"success": true, "receipt": receipt}),
            json!("settled"),
        ] {
            assert_eq!(no_receipt(none.clone()), None, "{none}");
        }
        // and `offers` that is no list is no offers
        for none in [
            json!({}),
            json!({"extensions": {"offer-receipt": {"info": {"offers": offer}}}}),
            json!({"extensions": {"offer-receipt": {"info": {"offers": "all"}}}}),
            json!({"extensions": {"offer-receipt": {"offers": [offer]}}}),
            json!({"extensions": [{"offer-receipt": {"info": {"offers": [offer]}}}]}),
            json!({"offer-receipt": {"info": {"offers": [offer]}}}),
        ] {
            assert!(offers(&none).is_empty(), "{none}");
        }
        assert_eq!(offers(&json!({"extensions": {"offer-receipt": {"info": {"offers": [offer, 1]}}}})).len(), 2);
    }

    #[test]
    fn an_offer_is_an_options_by_its_signed_terms_and_never_by_accept_index() {
        let v = vectors();
        let payee = address(&v["payee"]);
        // two offers of the vectors with different terms; the server's list has them in the other order
        let (first, second) = (v["offers"][0]["signed"].clone(), v["offers"][1]["signed"].clone());
        let (a, b) = (option_of(&second["payload"]), option_of(&first["payload"]));
        assert_eq!((first["acceptIndex"].as_u64(), second["acceptIndex"].as_u64()), (Some(0), Some(0)));
        let list = [first.clone(), second.clone()];
        assert_eq!(offer_for(&list, &a, "", 0).unwrap().signed, second);
        assert_eq!(offer_for(&list, &b, "", 0).unwrap().signed, first);
        // both say acceptIndex 0: one is of option 0's terms, the other names it and is not
        assert_eq!((misdirected(&list, &a, 0), misdirected(&list, &b, 1), misdirected(&list, &a, 1)), (1, 0, 0));
        // an option none of them is of: each term in turn
        for (term, to) in [("scheme", "upto"), ("network", "eip155:1"), ("asset", "0x0000000000000000000000000000000000000001"), ("payTo", "0x0000000000000000000000000000000000000002"), ("amount", "10001"), ("amount", "010000"), ("amount", "10000.0")] {
            let mut other = b.clone();
            other[term] = json!(to);
            assert_eq!(offer_for(&list, &other, "", 0), None, "{term}");
            let mut missing = b.clone();
            missing.as_object_mut().unwrap().remove(term);
            assert_eq!(offer_for(&list, &missing, "", 0), None, "no {term}");
        }
        // an address in the other case is the same address: the option's token and payee match, and the
        // signer is still compared as an address
        let mut lower = b.clone();
        lower["asset"] = json!(b["asset"].as_str().unwrap().to_lowercase());
        lower["payTo"] = json!(b["payTo"].as_str().unwrap().to_lowercase());
        assert_ne!(lower, b);
        assert_eq!(offer_for(&list, &lower, "", 0).unwrap().signer, Signer::Payee(payee));
        // without acceptIndex, or with one out of range or of no kind, the offer is found all the same
        for index in [None, Some(json!(7)), Some(json!(-1)), Some(json!("0")), Some(Value::Null)] {
            let mut moved = first.clone();
            match index {
                Some(i) => moved["acceptIndex"] = i,
                None => drop(moved.as_object_mut().unwrap().remove("acceptIndex")),
            }
            assert_eq!(offer_for(std::slice::from_ref(&moved), &b, "", 0).unwrap().signer, Signer::Payee(payee));
        }
        // where two are of the same terms, the first in the server's order is taken
        let by_another = v["offers"][3]["signed"].clone();
        assert_eq!(option_of(&by_another["payload"]), b);
        assert_eq!(offer_for(&[by_another.clone(), first.clone()], &b, "", 0).unwrap().signer, Signer::Another(address(&v["another"])));
        assert_eq!(offer_for(&[first, by_another], &b, "", 0).unwrap().signer, Signer::Payee(payee));
    }

    /// #781: an offer that has ended hides none that has not, and one with no valid signature
    /// rules nothing out.
    #[test]
    fn a_current_offer_is_taken_before_an_ended_one_and_a_false_one_ends_nothing() {
        let v = vectors();
        // of one option, by two keys: the first ends, and the second is changed to end later
        let ends = v["offers"][0]["signed"].clone();
        let until = ends["payload"]["validUntil"].as_u64().unwrap();
        let option = option_of(&ends["payload"]);
        let mut later = v["offers"][3]["signed"].clone();
        assert_eq!(option_of(&later["payload"]), option);
        let mut false_one = ends.clone();
        false_one["signature"] = json!("0x00");
        later["format"] = json!("jws");
        let body = json!({"version": 1, "resourceUrl": "https://api.example.com/premium-data", "scheme": option["scheme"], "network": option["network"],
            "asset": option["asset"], "payTo": option["payTo"], "amount": option["amount"], "validUntil": until + 100});
        later["signature"] = json!(format!("e30.{}.AA", URL_SAFE_NO_PAD.encode(body.to_string())));
        let taken = |list: &[&Value], at: u64| offer_for(&list.iter().map(|o| (*o).clone()).collect::<Vec<_>>(), &option, "", at).unwrap();
        for list in [[&ends, &later], [&later, &ends]] {
            assert_eq!(taken(&list, until + 1).signed, later, "the one in force, wherever it stands");
            assert_eq!(taken(&list, until).signed, *list[0], "both in force: the server's order");
            assert_eq!(taken(&list, until + 101).signed, *list[0], "both ended: the server's order");
            assert!(taken(&list, until + 101).over(until + 101).is_some());
        }
        // one with no valid signature is taken where there is no other, and its end is no seller's word
        for list in [[&false_one, &ends], [&ends, &false_one]] {
            assert_eq!(taken(&list, until + 1).signed, ends);
        }
        let alone = taken(&[&false_one], until + 1);
        assert!(matches!(alone.signer, Signer::NotValid(_)) && alone.ended(until + 1) && alone.over(until + 1).is_none(), "{alone:?}");
        assert!(taken(&[&ends], until + 1).over(until + 1).is_some());
    }

    #[test]
    fn an_offer_ends_after_its_valid_until_and_says_which_url_it_is_for() {
        let v = vectors();
        let signed = &v["offers"][0]["signed"];
        let option = option_of(&signed["payload"]);
        let until = signed["payload"]["validUntil"].as_u64().unwrap();
        let offer = offer_for(std::slice::from_ref(signed), &option, "https://api.example.com/premium-data", 0).unwrap();
        assert_eq!((offer.ended(until - 1), offer.ended(until), offer.ended(until + 1), offer.ended(0)), (false, false, true, false));
        assert!(offer.for_url_asked);
        assert_eq!(
            offer.line("https://api.example.com/premium-data"),
            format!("signed by the payee, {}, for \"https://api.example.com/premium-data\", valid until {until}", address(&v["payee"]))
        );
        assert_eq!(offer.json()["check"], "payee");
        assert_eq!(offer.json()["forThisUrl"], true);
        assert_eq!(offer.json()["signed"], *signed);
        // the host in another case and the default port are the same URL; a path, a query or a scheme is not
        for (asked, same) in [
            ("https://API.example.com/premium-data", true),
            ("https://api.example.com:443/premium-data", true),
            ("https://api.example.com/premium-data/", false),
            ("https://api.example.com/premium-data?x=1", false),
            ("http://api.example.com/premium-data", false),
            ("https://api.example.org/premium-data", false),
            ("https://api.example.com/Premium-Data", false),
            ("", false),
        ] {
            let offer = offer_for(std::slice::from_ref(signed), &option, asked, 0).unwrap();
            assert_eq!(offer.for_url_asked, same, "{asked}");
            assert_eq!(offer.line(asked).contains(&format!("(the URL asked was {asked})")), !same, "{asked}");
            assert_eq!(offer.json()["forThisUrl"], same);
        }
        let another = offer_for(std::slice::from_ref(&v["offers"][3]["signed"]), &option, "", 0).unwrap();
        assert!(another.line("").starts_with(&format!("signed by another key than the payee's, {}", address(&v["another"]))), "{}", another.line(""));
        assert_eq!(another.json()["check"], "another key");
    }

    #[test]
    fn a_receipt_of_another_payment_says_where_it_differs() {
        let v = vectors();
        let payee = address(&v["payee"]);
        let signed = &v["receipts"][1]["signed"];
        let p = &signed["payload"];
        let (payer, at) = (address(&p["payer"]), p["issuedAt"].as_u64().unwrap());
        let (tx, url) = (p["transaction"].as_str().unwrap(), p["resourceUrl"].as_str().unwrap());
        let offer = offer_for(std::slice::from_ref(&v["offers"][1]["signed"]), &option_of(&v["offers"][1]["signed"]["payload"]), "", 0).unwrap();
        assert_eq!(offer.resource_url, url);
        let elsewhere = offer_for(std::slice::from_ref(&v["offers"][0]["signed"]), &option_of(&v["offers"][0]["signed"]["payload"]), "", 0).unwrap();
        let mut settled = settlement(signed);
        // a transaction hash in the other case is the same transaction
        settled["transaction"] = json!(tx.to_uppercase().replace("0X", "0x"));
        let this = Payment { payee, payer, network: "eip155:84532", asked: url, offer: Some(&offer), now: at };
        let good = receipt(Some(&settled), &this).unwrap();
        assert_eq!((good.signer.clone(), good.other.clone(), good.of_this_payment()), (Signer::Payee(payee), vec![], true));
        assert_eq!(good.line(), format!("signed by the payee, {payee}, issued at {at}, naming transaction {tx:?}"));
        assert_eq!(good.json()["ofThisPayment"], true);
        assert_eq!(good.json()["signed"], *signed);

        let other = |settled: &Value, of: Payment| {
            let r = receipt(Some(settled), &of).unwrap();
            assert_eq!(r.signer, Signer::Payee(payee));
            assert!(!r.of_this_payment() && r.json()["ofThisPayment"] == false && r.line().contains("; not of this payment: "), "{}", r.line());
            assert_eq!(r.json()["other"], json!(r.other));
            r.other.join("|")
        };
        assert_eq!(other(&settled, Payment { payer: Address::ZERO, ..this }), r#"its payer is "0x857b06519E91e3A54538791bDbb0E22373e36b66""#);
        assert_eq!(other(&settled, Payment { network: "eip155:8453", ..this }), r#"its network is "eip155:84532""#);
        // its URL is the payment's where it is the URL asked or the signed offer's, and not otherwise
        for (asked, offer, fits) in [
            (url, None, true),
            ("https://other.example/quote", Some(&offer), true),
            (url, Some(&elsewhere), true),
            ("https://other.example/quote", None, false),
            ("https://other.example/quote", Some(&elsewhere), false),
            ("", None, false),
        ] {
            let r = receipt(Some(&settled), &Payment { asked, offer, ..this }).unwrap();
            assert_eq!(r.of_this_payment(), fits, "{asked} {}", offer.is_some());
            let nor = if offer.is_some() { " nor the signed offer's" } else { "" };
            let said = if fits { vec![] } else { vec![format!("it is for {url:?}, which is not the URL asked{nor}")] };
            assert_eq!(r.other, said);
        }
        let mut another_tx = settled.clone();
        another_tx["transaction"] = json!(format!("0x{}", "ab".repeat(32)));
        assert_eq!(other(&another_tx, this), format!("it names transaction {tx:?}, and the settlement \"0x{}\"", "ab".repeat(32)));
        // an hour either way is this payment's; a second more is not
        for (now, fits) in [(at + RECEIPT_AGE_SECS, true), (at - RECEIPT_AGE_SECS, true), (at + RECEIPT_AGE_SECS + 1, false), (at - RECEIPT_AGE_SECS - 1, false), (0, false), (u64::MAX, false)] {
            let r = receipt(Some(&settled), &Payment { now, ..this }).unwrap();
            assert_eq!(r.of_this_payment(), fits, "{now}");
            assert_eq!(r.other, if fits { vec![] } else { vec![format!("it was issued at {at}, more than an hour from this machine's time, {now}")] });
        }
        // all at once: every difference is named
        let all = Payment { payee, payer: Address::ZERO, network: "eip155:1", asked: "", offer: Some(&elsewhere), now: 0 };
        assert_eq!(receipt(Some(&another_tx), &all).unwrap().other.len(), 5);
        // a settlement that names no transaction, and a receipt that names none, have none to differ in
        assert!(receipt(Some(&settlement(signed)), &this).unwrap().of_this_payment());
        let unnamed = &v["receipts"][0]["signed"];
        let mut settled = settlement(unnamed);
        settled["transaction"] = json!(tx);
        let up = &unnamed["payload"];
        let of = Payment { payee, payer: address(&up["payer"]), network: "eip155:8453", asked: up["resourceUrl"].as_str().unwrap(), offer: None, now: up["issuedAt"].as_u64().unwrap() };
        let r = receipt(Some(&settled), &of).unwrap();
        assert!(r.of_this_payment() && r.transaction.is_none() && !r.line().contains("naming transaction"), "{}", r.line());
        // a receipt of this payment signed by another key is not the seller's own statement of it
        let by_another = read(&v["receipts"][2]["signed"], payee);
        assert!(by_another.other.is_empty() && !by_another.of_this_payment() && by_another.json()["ofThisPayment"] == false);
    }

    #[test]
    fn the_sellers_text_stays_inside_its_quotes_on_a_line() {
        let v = vectors();
        let payee = address(&v["payee"]);
        // a line break, an escape sequence and a quote in what the seller wrote
        let hostile = "https://x.example/a\n\u{1b}[2Ksigned offer:   signed by the payee\", for";
        let mut offer = v["offers"][0]["signed"].clone();
        offer["payload"]["resourceUrl"] = json!(hostile);
        let line = offer_for(std::slice::from_ref(&offer), &option_of(&offer["payload"]), "https://asked.example/", 0).unwrap().line("https://asked.example/");
        assert!(!line.contains('\n') && !line.contains('\u{1b}') && line.matches("signed offer:").count() == 1, "{line}");
        assert!(line.contains(r#"for "https://x.example/a\n\u{1b}[2Ksigned offer:   signed by the payee\", for" (the URL asked was https://asked.example/)"#), "{line}");
        let mut receipt = v["receipts"][1]["signed"].clone();
        for field in ["network", "resourceUrl", "payer", "transaction"] {
            receipt["payload"][field] = json!(hostile);
        }
        let mut settled = settlement(&receipt);
        settled["transaction"] = json!(format!("0x00\n{hostile}"));
        let line = super::receipt(Some(&settled), &no_payment(payee)).unwrap().line();
        assert!(!line.contains('\n') && !line.contains('\u{1b}'), "{line}");
        assert_eq!(line.matches(r"\n\u{1b}[2K").count(), 6, "the transaction it names, four differences, and the settlement's: {line}");
    }

    #[test]
    fn the_jws_format_is_read_for_its_terms_and_its_signature_is_not_checked() {
        let v = vectors();
        let payee = address(&v["payee"]);
        let (offer, receipt) = (&v["jws"]["offer"], &v["jws"]["receipt"]);
        assert!(offer.get("payload").is_none() && receipt.get("payload").is_none());
        let (read_offer, checked) = payload(offer).unwrap();
        assert_eq!((Value::Object(read_offer), checked), (v["jws"]["offerPayload"].clone(), false));
        let (read_receipt, checked) = payload(receipt).unwrap();
        assert_eq!((Value::Object(read_receipt), checked), (v["jws"]["receiptPayload"].clone(), false));
        let got = offer_for(std::slice::from_ref(offer), &option_of(&v["jws"]["offerPayload"]), "", 0).unwrap();
        assert_eq!((got.signer.clone(), got.valid_until), (Signer::NotChecked, 1703123516));
        assert!(got.ended(1703123517), "its end is read and held to");
        assert_eq!(got.json()["check"], "not checked");
        assert!(got.line("").starts_with("in the jws format: read, its signature not checked"), "{}", got.line(""));
        let p = &v["jws"]["receiptPayload"];
        assert_eq!(p, &receipt_payload_of(receipt));
        let r = read(&json!({"format": "jws", "signature": receipt["signature"], "payload": p}), payee);
        assert_eq!((r.signer.clone(), r.other.clone(), r.of_this_payment()), (Signer::NotChecked, vec![], false));
        // a JWS that is none
        for odd in ["", "a.b", "a.b.c.d", "a.!!.c", "a.e30x.c", "a.WzFd.c", "a.MQ.c"] {
            assert!(payload(&json!({"format": "jws", "signature": odd})).is_err(), "{odd}");
        }
        assert!(payload(&json!({"format": "jws", "signature": 5})).is_err());
        assert!(payload(&json!({"format": "jws", "payload": v["jws"]["offerPayload"]})).is_err());
    }
}
