//! A CoW Swap order's `appData`: the document behind the 32 bytes that a
//! venue's config pins (#670). The hash is all the decoder and the order
//! hold; what CoW's order book does with an order (a partner fee and who
//! receives it, calls around the order) is in the document. The CLI and the
//! phone read it here, so both show the same words for the same bytes.
//!
//! The hash is Keccak-256 of the document's exact bytes, so a reader that
//! parses the document could show other terms than the order book takes
//! from those bytes: a name written twice, of which one reader takes the
//! first and another the last. [`read`] therefore takes only a document
//! that it writes back byte for byte, and of it only the fields it knows.
//! Any other document is not interpreted: it is shown as written and said
//! to be unread. A document comes from the laptop, so the text rules of
//! what the phone shows hold for it too: plain printable characters, and no
//! escape that would stand for another.

use alloy_primitives::{keccak256, Address, B256};
use serde_json::{Map, Value};

/// The version of CoW's appData schema that [`build`] writes.
pub const SCHEMA_VERSION: &str = "1.16.0";

/// The most and the least a partner fee may be, in basis points, by CoW's
/// schema. Its order book applies a cap of its own below this.
pub const MAX_FEE_BPS: u64 = 9999;

/// The digest of a document as CoW computes it, and as a `CowSwapDecoder`
/// config and an order carry it: Keccak-256 of its exact bytes.
pub fn hash(document: &str) -> B256 {
    keccak256(document.as_bytes())
}

/// What a partner fee is a share of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeeBase {
    /// The order's whole volume.
    Volume,
    /// What the order gets above its own limit price.
    Surplus { max_volume_bps: u64 },
    /// What the order gets above its reference quote.
    PriceImprovement { max_volume_bps: u64 },
}

/// One partner fee of a document: `bps` basis points of `base`, to
/// `recipient`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PartnerFee {
    pub bps: u64,
    pub base: FeeBase,
    pub recipient: Address,
}

impl PartnerFee {
    /// "0.5% of each order's volume, to 0x2222222222222222222222222222222222222222".
    pub fn text(&self) -> String {
        let of = match self.base {
            FeeBase::Volume => "each order's volume".to_string(),
            FeeBase::Surplus { max_volume_bps } => {
                format!("what an order gets above its own limit price, at most {} of its volume", percent(max_volume_bps))
            }
            FeeBase::PriceImprovement { max_volume_bps } => {
                format!("what an order gets above its quote, at most {} of its volume", percent(max_volume_bps))
            }
        };
        format!("{} of {of}, to {}", percent(self.bps), self.recipient.to_checksum(None))
    }
}

/// Basis points as a percentage: 50 is "0.5%", 1 is "0.01%", 100 is "1%".
fn percent(bps: u64) -> String {
    let (whole, part) = (bps / 100, bps % 100);
    match (part, part % 10) {
        (0, _) => format!("{whole}%"),
        (_, 0) => format!("{whole}.{}%", part / 10),
        _ => format!("{whole}.{part:02}%"),
    }
}

/// A call CoW's settlement makes before or after an order, as the document
/// writes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hook {
    pub target: Address,
    /// Hexadecimal with its `0x`.
    pub call_data: String,
    /// Decimal.
    pub gas_limit: String,
}

impl Hook {
    pub fn text(&self) -> String {
        format!("call {} with {}, gas {}", self.target.to_checksum(None), self.call_data, self.gas_limit)
    }
}

/// A document as far as this build reads one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AppData {
    pub version: Option<String>,
    pub app_code: Option<String>,
    pub environment: Option<String>,
    pub partner_fees: Vec<PartnerFee>,
    pub pre_hooks: Vec<Hook>,
    pub post_hooks: Vec<Hook>,
}

impl AppData {
    /// The application the document names, by the rules for a text the build
    /// does not vouch for (docs/MOBILE_OWNER_DESIGN.md, 6.3): in quotes,
    /// marked as unverified, at most 32 characters. No text of a document
    /// that is read holds a quote, so none can end its own.
    pub fn application(&self) -> String {
        let quoted = |name: &str| match crate::review::clean_label(name) {
            Some(name) => format!("\"{name}\""),
            None => format!("a name of {} characters, not shown", name.len()),
        };
        match (&self.app_code, &self.environment) {
            (Some(code), Some(environment)) => format!("{}, environment {} (from the document, unverified)", quoted(code), quoted(environment)),
            (Some(code), None) => format!("{} (from the document, unverified)", quoted(code)),
            (None, _) => "not named".into(),
        }
    }
}

/// A document as it is shown where it is not read: as written, its first
/// [`SHOWN`] characters. One with a character that is not plain text is not
/// shown at all.
pub fn as_written(document: &str) -> String {
    if !document.bytes().all(|b| (0x20..=0x7e).contains(&b)) {
        return format!("not shown, it holds characters that are not plain text ({} bytes)", document.len());
    }
    match document.len().checked_sub(SHOWN) {
        // plain text is one byte a character, so the cut falls between two
        Some(more) if more > 0 => format!("{} (and {more} more characters)", &document[..SHOWN]),
        _ => document.to_string(),
    }
}

/// The most of an unread document that is shown, in characters.
pub const SHOWN: usize = 600;

/// The most of a reason [`read`] gives, in characters: a reason names what
/// the document holds, and a name may be as long as the document.
pub const REASON: usize = 200;

/// Reads a document, or says why this build does not read it. It reads the
/// whole of a document or nothing of it: one with a field it does not know
/// is refused with that field's name, never read in part.
pub fn read(document: &str) -> Result<AppData, String> {
    whole(document).map_err(|why| match why.char_indices().nth(REASON) {
        Some((cut, _)) => format!("{} (and more)", &why[..cut]),
        None => why,
    })
}

fn whole(document: &str) -> Result<AppData, String> {
    // every text of the document is then the characters written for it
    if !document.bytes().all(|b| (0x20..=0x7e).contains(&b) && b != b'\\') {
        return Err("it holds a character that is not plain text, or an escape".into());
    }
    let value: Value = serde_json::from_str(document).map_err(|e| format!("it is not JSON: {e}"))?;
    // What was read, written again, must be the bytes that were hashed. A
    // name written twice, spacing, a number or an escape in another form
    // all fail here, so nothing below reads other terms than the bytes hold.
    if serde_json::to_string(&value).map_err(|e| e.to_string())? != document {
        return Err("it is not in the compact form this build reads: no spacing, no name twice, numbers and text written the plain way".into());
    }
    let root = value.as_object().ok_or("it is not a JSON object")?;
    let mut read = AppData::default();
    for (name, field) in root {
        match name.as_str() {
            "version" => read.version = Some(text(field, "version")?),
            "appCode" => read.app_code = Some(text(field, "appCode")?),
            "environment" => read.environment = Some(text(field, "environment")?),
            "metadata" => {
                for (name, field) in field.as_object().ok_or("its `metadata` is not an object")? {
                    match name.as_str() {
                        "partnerFee" => read.partner_fees = partner_fees(field)?,
                        "hooks" => (read.pre_hooks, read.post_hooks) = hooks(field)?,
                        other => return Err(format!("its metadata holds `{other}`, which this build does not read")),
                    }
                }
            }
            other => return Err(format!("it holds `{other}`, which this build does not read")),
        }
    }
    Ok(read)
}

fn text(field: &Value, name: &str) -> Result<String, String> {
    field.as_str().map(str::to_string).ok_or_else(|| format!("its `{name}` is not text"))
}

fn address(field: Option<&Value>, name: &str) -> Result<Address, String> {
    let written = field.and_then(Value::as_str).ok_or_else(|| format!("a `{name}` is missing or is not text"))?;
    if written.len() != 42 || !written.starts_with("0x") {
        return Err(format!("the `{name}` {written} is not an address"));
    }
    written.parse::<Address>().map_err(|_| format!("the `{name}` {written} is not an address"))
}

/// One fee object or a list of them, each in one of the forms CoW's order
/// book takes: `volumeBps` (or the earlier `bps`), or `surplusBps` or
/// `priceImprovementBps` with `maxVolumeBps`.
fn partner_fees(field: &Value) -> Result<Vec<PartnerFee>, String> {
    let one = |fee: &Value| -> Result<PartnerFee, String> {
        let fee = fee.as_object().ok_or("a partner fee is not an object")?;
        let bps = |name: &str| -> Result<Option<u64>, String> {
            match fee.get(name) {
                None => Ok(None),
                Some(v) => match v.as_u64() {
                    Some(bps) if (1..=MAX_FEE_BPS).contains(&bps) => Ok(Some(bps)),
                    _ => Err(format!("a partner fee's `{name}` is {v}: not a whole number from 1 to {MAX_FEE_BPS}")),
                },
            }
        };
        if let Some(other) = fee.keys().find(|k| !["recipient", "volumeBps", "bps", "surplusBps", "priceImprovementBps", "maxVolumeBps"].contains(&k.as_str())) {
            return Err(format!("a partner fee holds `{other}`, which this build does not read"));
        }
        let recipient = address(fee.get("recipient"), "recipient")?;
        let (bps, base) = match (bps("volumeBps")?, bps("bps")?, bps("surplusBps")?, bps("priceImprovementBps")?, bps("maxVolumeBps")?) {
            (Some(bps), None, None, None, None) | (None, Some(bps), None, None, None) => (bps, FeeBase::Volume),
            (None, None, Some(bps), None, Some(max_volume_bps)) => (bps, FeeBase::Surplus { max_volume_bps }),
            (None, None, None, Some(bps), Some(max_volume_bps)) => (bps, FeeBase::PriceImprovement { max_volume_bps }),
            _ => return Err("a partner fee is in none of the forms CoW's order book takes".into()),
        };
        Ok(PartnerFee { bps, base, recipient })
    };
    match field {
        Value::Array(fees) => fees.iter().map(one).collect(),
        fee => Ok(vec![one(fee)?]),
    }
}

fn hooks(field: &Value) -> Result<(Vec<Hook>, Vec<Hook>), String> {
    let field = field.as_object().ok_or("its `hooks` is not an object")?;
    let list = |name: &str| -> Result<Vec<Hook>, String> {
        let Some(list) = field.get(name) else { return Ok(vec![]) };
        list.as_array().ok_or_else(|| format!("its hooks' `{name}` is not a list"))?.iter().map(hook).collect()
    };
    if let Some(other) = field.keys().find(|k| !["pre", "post", "version"].contains(&k.as_str())) {
        return Err(format!("its hooks hold `{other}`, which this build does not read"));
    }
    if field.get("version").is_some_and(|v| !v.is_string()) {
        return Err("its hooks' `version` is not text".into());
    }
    Ok((list("pre")?, list("post")?))
}

fn hook(field: &Value) -> Result<Hook, String> {
    let field: &Map<String, Value> = field.as_object().ok_or("a hook is not an object")?;
    if let Some(other) = field.keys().find(|k| !["target", "callData", "gasLimit"].contains(&k.as_str())) {
        return Err(format!("a hook holds `{other}`, which this build does not read"));
    }
    let written = |name: &str| field.get(name).and_then(Value::as_str).ok_or_else(|| format!("a hook's `{name}` is missing or is not text"));
    let (call_data, gas_limit) = (written("callData")?, written("gasLimit")?);
    let hex = call_data.strip_prefix("0x").filter(|h| h.len() % 2 == 0 && h.bytes().all(|b| b.is_ascii_hexdigit()));
    if hex.is_none() {
        return Err(format!("a hook's `callData` {call_data} is not bytes in hexadecimal"));
    }
    if gas_limit.is_empty() || !gas_limit.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("a hook's `gasLimit` {gas_limit} is not a decimal number"));
    }
    Ok(Hook { target: address(field.get("target"), "target")?, call_data: call_data.to_string(), gas_limit: gas_limit.to_string() })
}

/// The document for an application's code and, where one is given, a
/// partner fee of `bps` basis points of each order's volume to `recipient`.
/// It is written the one way CoW's own library writes it (names in order,
/// no spacing), so the same fields give the same bytes and the same hash
/// every time, here and there.
pub fn build(app_code: &str, partner_fee: Option<(u64, Address)>) -> Result<String, String> {
    if !crate::review::plain_text(app_code) || app_code.contains(['"', '\\']) {
        return Err("the application's code is empty, or holds a character that is not plain text, a quote or a backslash".into());
    }
    let mut metadata = Map::new();
    if let Some((bps, recipient)) = partner_fee {
        if !(1..=MAX_FEE_BPS).contains(&bps) {
            return Err(format!("a partner fee is from 1 to {MAX_FEE_BPS} basis points, and {bps} is not"));
        }
        if recipient.is_zero() {
            return Err("the partner fee's recipient is the zero address: a fee paid there is lost".into());
        }
        let mut fee = Map::new();
        fee.insert("recipient".into(), Value::String(recipient.to_checksum(None)));
        fee.insert("volumeBps".into(), Value::from(bps));
        metadata.insert("partnerFee".into(), Value::Object(fee));
    }
    let mut root = Map::new();
    root.insert("appCode".into(), Value::String(app_code.into()));
    root.insert("metadata".into(), Value::Object(metadata));
    root.insert("version".into(), Value::String(SCHEMA_VERSION.into()));
    let document = serde_json::to_string(&Value::Object(root)).map_err(|e| e.to_string())?;
    // what is written is what the reader reads back, or it is not written
    let expected = AppData {
        version: Some(SCHEMA_VERSION.into()),
        app_code: Some(app_code.into()),
        partner_fees: partner_fee.iter().map(|(bps, recipient)| PartnerFee { bps: *bps, base: FeeBase::Volume, recipient: *recipient }).collect(),
        ..AppData::default()
    };
    match read(&document) {
        Ok(read) if read == expected => Ok(document),
        Ok(_) => Err("the document does not read back as it was built".into()),
        Err(why) => Err(format!("the document does not read back: {why}")),
    }
}
