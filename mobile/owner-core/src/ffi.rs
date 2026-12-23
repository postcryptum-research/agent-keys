//! The `uniffi` surface for the phone apps (docs/MOBILE_OWNER_DESIGN.md §7.2):
//! the QR, the review, the response. Thin: every rule lives in the other
//! modules; this file converts types and nothing else. Built with
//! `--features ffi`; the Kotlin and Swift bindings are generated from the
//! compiled library (`mobile/android/build-core.sh`).

use std::sync::Arc;

use alloy_primitives::{Address, B256};
use hw_signer::{normalize_low_s, verify_p256, PublicKey, Signature};

use crate::enroll::{EnrollRequest, EnrollResponse};
use crate::health::{health_digest, HealthRequest, HealthResponse};
use crate::request::{AppInfo, QrPayload, SignResponse};
use crate::review::{self, EnrolledAccount, MandateRecord, Review, Verdict, CLOCK_TOLERANCE_SECS};

#[derive(Debug, uniffi::Error)]
#[uniffi(flat_error)]
pub enum CoreError {
    Failed(String),
}

impl std::fmt::Display for CoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CoreError::Failed(m) => f.write_str(m),
        }
    }
}

fn failed(e: impl std::fmt::Display) -> CoreError {
    CoreError::Failed(e.to_string())
}

#[derive(uniffi::Record)]
pub struct FfiQr {
    pub url: String,
    pub commitment: String,
    /// The session's secret, for [`answer_mac`]: never sent anywhere.
    pub secret: String,
}

/// §5.4, the part the review needs. Addresses as 0x-hex; the cap in wei as
/// a decimal string (Kotlin has no u128).
#[derive(uniffi::Record)]
pub struct FfiEnrolledAccount {
    pub chain_id: u64,
    pub entry_point: String,
    pub account: String,
    pub validator: Option<String>,
    pub gas_cap_wei: String,
    pub expert_mode: bool,
    /// The laptop's pins kept at enrollment (`open_enrollment`).
    pub pins: Vec<FfiPin>,
}

/// What the app keeps of a mandate this phone signed (#514, item 2), from
/// `ReviewHandle::mandate_record` once the signature is sent, and gives back
/// with every request: the review compares a rotation with the mandate it
/// replaces from these. Addresses as 0x-hex; `permission_id` the Kernel id
/// of four bytes as 0x-hex; `permission_data` the permission's validation
/// data as `installValidations` carried it, every policy entry and the
/// signer entry. Keyed by `(chain_id, account, policy, permission_id,
/// epoch)`; a re-install of the same id is a new record, not a replacement.
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct FfiMandateRecord {
    pub chain_id: u64,
    pub account: String,
    pub policy: String,
    pub permission_id: String,
    pub epoch: Option<u32>,
    pub permission_data: Vec<u8>,
}

impl FfiMandateRecord {
    fn parse(&self) -> Result<MandateRecord, CoreError> {
        Ok(MandateRecord {
            chain_id: self.chain_id,
            account: parse_address(&self.account)?,
            policy: parse_address(&self.policy)?,
            permission_id: B256::right_padding_from(&parse_hex(&self.permission_id, 4, "permissionId")?),
            epoch: self.epoch,
            permission_data: self.permission_data.clone().into(),
        })
    }

    fn of(r: &MandateRecord) -> Self {
        Self {
            chain_id: r.chain_id,
            account: r.account.to_checksum(None),
            policy: r.policy.to_checksum(None),
            permission_id: format!("0x{}", alloy_primitives::hex::encode(&r.permission_id[..4])),
            epoch: r.epoch,
            permission_data: r.permission_data.to_vec(),
        }
    }
}

/// A name the laptop gave to an address the build does not know (§4.3).
#[derive(uniffi::Record)]
pub struct FfiPin {
    pub address: String,
    pub label: String,
}

/// An enrollment request, checked (§2.1 step 3): what the phone shows before
/// the owner confirms, and what it keeps.
#[derive(uniffi::Record)]
pub struct FfiEnrollment {
    pub chain_id: u64,
    pub entry_point: String,
    pub account: String,
    pub label: String,
    /// To store with the enrollment and to show as "from the laptop — unverified".
    pub pins: Vec<FfiPin>,
    /// Pins not taken because this build names the address itself; one line each, to show.
    pub ignored_pins: Vec<String>,
    /// Whether this build has facts for the chain; if not, reviews name nothing.
    pub chain_known: bool,
    /// The key-attestation challenge bound to this request (§5.2).
    pub attestation_challenge: Vec<u8>,
}

#[derive(uniffi::Record)]
pub struct FfiRow {
    pub label: String,
    pub value: String,
    pub emphasis: bool,
}

#[derive(uniffi::Record)]
pub struct FfiSection {
    pub title: String,
    pub rows: Vec<FfiRow>,
}

#[derive(uniffi::Enum)]
pub enum FfiVerdict {
    Sign,
    SignWithWarnings { warnings: Vec<String> },
    Refuse { reason: String },
}

#[derive(uniffi::Record)]
pub struct FfiApp {
    pub platform: String,
    pub version: String,
}

/// A parsed request: the screen, the verdict and the digest, from one parse.
#[derive(uniffi::Object)]
pub struct ReviewHandle {
    review: Review,
    request_bytes: Vec<u8>,
}

#[uniffi::export]
impl ReviewHandle {
    pub fn verdict(&self) -> FfiVerdict {
        match &self.review.verdict {
            Verdict::Sign => FfiVerdict::Sign,
            Verdict::SignWithWarnings(w) => FfiVerdict::SignWithWarnings { warnings: w.clone() },
            Verdict::Refuse(r) => FfiVerdict::Refuse { reason: r.clone() },
        }
    }

    pub fn sections(&self) -> Vec<FfiSection> {
        self.review
            .sections
            .iter()
            .map(|s| FfiSection {
                title: s.title.clone(),
                rows: s.rows.iter().map(|r| FfiRow { label: r.label.clone(), value: r.value.clone(), emphasis: r.emphasis }).collect(),
            })
            .collect()
    }

    /// The screen as one text.
    pub fn text(&self) -> String {
        self.review.text()
    }

    pub fn needs_second_confirmation(&self) -> bool {
        self.review.needs_second_confirmation()
    }

    /// The bold rows, for the second confirmation (§6.6).
    pub fn effects(&self) -> Vec<String> {
        self.review
            .sections
            .iter()
            .flat_map(|s| s.rows.iter().filter(|r| r.emphasis).map(|r| format!("{}: {}", r.label, r.value)))
            .collect()
    }

    pub fn account(&self) -> String {
        self.review.account.to_checksum(None)
    }

    pub fn chain_id(&self) -> u64 {
        self.review.chain_id
    }

    /// The `userOpHash` this review recomputed — the only thing the key signs.
    pub fn digest_to_sign(&self) -> Result<Vec<u8>, CoreError> {
        Ok(self.review.digest_to_sign().map_err(failed)?.to_vec())
    }

    /// The signed response (§4.2) from the key's DER signature over
    /// `digest_to_sign()` and the 64-byte public key `x ‖ y`: converts to
    /// `r ‖ s`, normalizes low-s, verifies, and refuses anything else.
    pub fn finish(&self, der_signature: Vec<u8>, public_key: Vec<u8>, app: FfiApp) -> Result<Vec<u8>, CoreError> {
        let digest = self.review.digest_to_sign().map_err(failed)?;
        let pk = parse_key(&public_key)?;
        let (r, s) = der_to_rs(&der_signature).ok_or_else(|| CoreError::Failed("the signature is not DER ECDSA".into()))?;
        let sig = normalize_low_s(Signature { r, s });
        if !verify_p256(&digest.0, &sig, &pk) {
            return Err(CoreError::Failed("the signature does not verify against the key over the reviewed digest".into()));
        }
        Ok(SignResponse::signed(&self.review.request_commitment, digest, &sig, &pk, app_info(app)).to_bytes())
    }

    /// The refusal response (§4.2).
    pub fn refuse(&self, reason: String, detail: Option<String>, app: FfiApp) -> Vec<u8> {
        SignResponse::refused(&self.review.request_commitment, &reason, detail, app_info(app)).to_bytes()
    }

    /// The exact bytes the review was made from, for records.
    /// The mandate this operation installs, for the app to keep once the
    /// signature is sent (#514, item 2): none where it installs no mandate
    /// or is refused.
    pub fn mandate_record(&self) -> Option<FfiMandateRecord> {
        self.review.mandate_record.as_ref().map(FfiMandateRecord::of)
    }

    pub fn request_bytes(&self) -> Vec<u8> {
        self.request_bytes.clone()
    }
}

/// `tpmsign:1?u=…&h=…`; refuses a non-local host (§3.2). Loopback, which
/// `is_local_host` keeps for the laptop's own tests, is the phone itself here.
#[uniffi::export]
pub fn parse_qr(uri: String) -> Result<FfiQr, CoreError> {
    let q = QrPayload::parse(&uri).map_err(failed)?;
    let host = crate::request::session_host(&q.url).map_err(failed)?;
    let loopback = host.parse::<std::net::IpAddr>().map(|ip| ip.is_loopback()).unwrap_or(false);
    if loopback {
        return Err(CoreError::Failed("the session host is this phone itself; refused".into()));
    }
    Ok(FfiQr { url: q.url, commitment: q.commitment, secret: q.secret })
}

/// The value of the [`answer_mac_header`] header for a POST body (§3.3):
/// `HMAC-SHA256` under the secret the QR carried, so the laptop knows the
/// answer comes from the device that scanned it.
#[uniffi::export]
pub fn answer_mac(secret: String, body: Vec<u8>) -> Result<String, CoreError> {
    crate::request::answer_mac(&secret, &body).map_err(failed)
}

#[uniffi::export]
pub fn answer_mac_header() -> String {
    crate::request::MAC_HEADER.to_string()
}

/// Whether the laptop's reply to a POST is its confirmation of that answer
/// (§3.3). Only this means the laptop has the answer: any host in the path
/// can write a bare `200`.
#[uniffi::export]
pub fn verify_confirmation(secret: String, answer_body: Vec<u8>, reply: String) -> bool {
    crate::request::verify_confirmation_mac(&secret, &answer_body, &reply)
}

/// §2.1 step 3: the commitment, the type, the version, the expiry with the
/// clock tolerance, the label and the pins; the pins split by what this
/// build knows.
#[uniffi::export]
pub fn open_enrollment(bytes: Vec<u8>, commitment: String, now: u64) -> Result<FfiEnrollment, CoreError> {
    if crate::request::commitment(&bytes) != commitment {
        return Err(CoreError::Failed("the served request does not match the QR's commitment".into()));
    }
    let req = EnrollRequest::parse(&bytes, now, CLOCK_TOLERANCE_SECS).map_err(failed)?;
    let chain_id = req.chain_id().map_err(failed)?;
    let facts = crate::facts::for_chain(chain_id);
    if facts.entry_point.is_some_and(|known| known != req.entry_point) {
        return Err(CoreError::Failed(format!(
            "EntryPoint {} is not the one this build knows for chain {chain_id}; refusing the enrollment",
            req.entry_point.to_checksum(None)
        )));
    }
    let (kept, ignored) = req.split_pins(&facts);
    Ok(FfiEnrollment {
        chain_id,
        entry_point: req.entry_point.to_checksum(None),
        account: req.account.to_checksum(None),
        label: req.label.clone(),
        pins: kept.iter().map(|(a, l)| FfiPin { address: a.to_checksum(None), label: l.clone() }).collect(),
        ignored_pins: ignored
            .iter()
            .map(|p| format!("{}: the laptop says \"{}\" — {}", p.address.to_checksum(None), p.laptop_label, p.why))
            .collect(),
        chain_known: crate::facts::chains().contains(&chain_id),
        attestation_challenge: crate::enroll::attestation_challenge(&bytes).to_vec(),
    })
}

/// The phone's answer to an enrollment request (§4.3): the new key `x ‖ y`,
/// the tier the phone gave it, and the platform's evidence as DER
/// certificates, the key's first (empty where the platform has none).
#[uniffi::export]
pub fn enroll_answer(
    commitment: String,
    public_key: Vec<u8>,
    security_level: String,
    device_credential: bool,
    attestation: Vec<Vec<u8>>,
    app: FfiApp,
) -> Result<Vec<u8>, CoreError> {
    let pk = parse_key(&public_key)?;
    Ok(EnrollResponse::enrolled(&commitment, &pk, &security_level, device_credential, &attestation, app_info(app)).to_bytes())
}

/// The refusal of an enrollment request (§4.3).
#[uniffi::export]
pub fn enroll_refusal(commitment: String, reason: String, detail: Option<String>, app: FfiApp) -> Vec<u8> {
    EnrollResponse::refused(&commitment, &reason, detail, app_info(app)).to_bytes()
}

/// The words before a deliberate delete of an enrollment (§5.4).
#[derive(uniffi::Record)]
pub struct FfiDeletionPrompt {
    pub title: String,
    pub warning: String,
    pub second: String,
    pub reason: String,
}

/// What the phone asks before it deletes a key on the owner's word: once
/// with `warning`, once with `second`, then the biometric check with
/// `reason`. The same for a key the laptop confirmed and one it did not.
#[uniffi::export]
pub fn deletion_prompt(label: String, chain_id: u64, account: String, public_key: Vec<u8>) -> Result<FfiDeletionPrompt, CoreError> {
    let d = crate::enroll::deletion_prompt(&label, chain_id, parse_address(&account)?, &parse_key(&public_key)?);
    Ok(FfiDeletionPrompt { title: d.title, warning: d.warning, second: d.second, reason: d.reason })
}

/// A key this phone holds, confirmed by the laptop or not (§5.4).
#[derive(uniffi::Record)]
pub struct FfiHeldKey {
    pub chain_id: u64,
    pub account: String,
    /// `x ‖ y`.
    pub public_key: Vec<u8>,
}

/// A health request, opened (§2.4): whether this phone can prove the key the
/// laptop named, the digest to sign if so, and the answer either way.
#[derive(uniffi::Object)]
pub struct HealthHandle {
    request: HealthRequest,
    commitment: String,
    /// The phone's half of the digest, drawn here: the app never chooses it.
    phone_nonce: alloy_primitives::B256,
    /// Why this phone cannot prove the key: reason and detail of the refusal.
    cannot: Option<(String, String)>,
}

#[uniffi::export]
impl HealthHandle {
    /// `None` when the phone holds the key the laptop named; otherwise why
    /// not, to show and to answer with (`refuse_as_unable`).
    pub fn cannot(&self) -> Option<String> {
        self.cannot.as_ref().map(|(_, detail)| detail.clone())
    }

    pub fn account(&self) -> String {
        self.request.account.to_checksum(None)
    }

    pub fn chain_id(&self) -> Result<u64, CoreError> {
        self.request.chain_id().map_err(failed)
    }

    /// The fingerprint of the key the laptop asks about.
    pub fn fingerprint(&self) -> String {
        crate::fingerprint::fingerprint(&self.request.public_key.to_key())
    }

    /// `sha256("TPM_sign/v1/health" ‖ laptopNonce ‖ phoneNonce)`: the only
    /// thing the key signs for this request. Not available for a key this
    /// phone does not hold.
    pub fn digest_to_sign(&self) -> Result<Vec<u8>, CoreError> {
        if let Some((_, why)) = &self.cannot {
            return Err(CoreError::Failed(why.clone()));
        }
        Ok(health_digest(&self.request.nonce, &self.phone_nonce).to_vec())
    }

    /// The answer, from the key's DER signature over `digest_to_sign()`:
    /// verified here against the key the laptop named before it exists.
    pub fn finish(&self, der_signature: Vec<u8>, app: FfiApp) -> Result<Vec<u8>, CoreError> {
        let digest: [u8; 32] = self.digest_to_sign()?.try_into().expect("32");
        let (r, s) = der_to_rs(&der_signature).ok_or_else(|| CoreError::Failed("the signature is not DER ECDSA".into()))?;
        let sig = normalize_low_s(Signature { r, s });
        if !verify_p256(&digest, &sig, &self.request.public_key.to_key()) {
            return Err(CoreError::Failed("the signature does not verify against the key the laptop named".into()));
        }
        Ok(HealthResponse::signed(&self.commitment, self.phone_nonce, &sig, app_info(app)).to_bytes())
    }

    /// The refusal for a key this phone does not hold (`cannot()`).
    pub fn refuse_as_unable(&self, app: FfiApp) -> Vec<u8> {
        let (reason, detail) = self.cannot.clone().unwrap_or_else(|| ("user".into(), "declined on the phone".into()));
        HealthResponse::refused(&self.commitment, &reason, Some(detail), app_info(app)).to_bytes()
    }

    /// The owner's own refusal, or a failed biometric check.
    pub fn refuse(&self, detail: Option<String>, app: FfiApp) -> Vec<u8> {
        HealthResponse::refused(&self.commitment, "user", detail, app_info(app)).to_bytes()
    }
}

/// §2.4: the commitment, the type, the version, the expiry with the clock
/// tolerance, and which of the keys this phone holds the request is about.
#[uniffi::export]
pub fn open_health(bytes: Vec<u8>, commitment: String, now: u64, held: Vec<FfiHeldKey>) -> Result<Arc<HealthHandle>, CoreError> {
    if crate::request::commitment(&bytes) != commitment {
        return Err(CoreError::Failed("the served request does not match the QR's commitment".into()));
    }
    let request = HealthRequest::parse(&bytes, now, CLOCK_TOLERANCE_SECS).map_err(failed)?;
    let chain_id = request.chain_id().map_err(failed)?;
    let mut mine = None;
    for k in &held {
        if k.chain_id == chain_id && parse_address(&k.account)? == request.account {
            mine = Some(parse_key(&k.public_key)?);
        }
    }
    let cannot = request.held(mine.as_ref()).err().map(|(reason, detail)| (reason.to_string(), detail));
    let mut phone_nonce = [0u8; 32];
    getrandom::fill(&mut phone_nonce).map_err(|e| CoreError::Failed(format!("the phone's random source failed: {e}")))?;
    Ok(Arc::new(HealthHandle { request, commitment, phone_nonce: phone_nonce.into(), cannot }))
}

/// §6.1, with the facts this build embeds for the request's chain (§6.7),
/// and the records of the mandates this phone signed (#514, item 2).
#[uniffi::export]
pub fn open_request(
    bytes: Vec<u8>,
    commitment: String,
    now: u64,
    enrolled: Vec<FfiEnrolledAccount>,
    records: Vec<FfiMandateRecord>,
) -> Result<Arc<ReviewHandle>, CoreError> {
    let records = records.iter().map(FfiMandateRecord::parse).collect::<Result<Vec<_>, _>>()?;
    let mut accounts = Vec::with_capacity(enrolled.len());
    for e in enrolled {
        let mut a = EnrolledAccount::new(e.chain_id, parse_address(&e.entry_point)?, parse_address(&e.account)?);
        a.validator = e.validator.as_deref().map(parse_address).transpose()?;
        a.gas_cap_wei = e.gas_cap_wei.parse().map_err(|_| CoreError::Failed("gasCapWei: not a decimal integer".into()))?;
        a.expert_mode = e.expert_mode;
        for pin in e.pins {
            a.pins.insert(parse_address(&pin.address)?, pin.label);
        }
        accounts.push(a);
    }
    let review = review::open_request_with_records(&bytes, &commitment, now, &accounts, &records);
    Ok(Arc::new(ReviewHandle { review, request_bytes: bytes }))
}

/// `sha256(x ‖ y)`, 100 bits, four groups of five (§6.3).
#[uniffi::export]
pub fn fingerprint_of(public_key: Vec<u8>) -> Result<String, CoreError> {
    Ok(crate::fingerprint::fingerprint(&parse_key(&public_key)?))
}

/// The key-attestation challenge for an enrollment request (§5.2).
#[uniffi::export]
pub fn attestation_challenge(request_bytes: Vec<u8>) -> Vec<u8> {
    crate::enroll::attestation_challenge(&request_bytes).to_vec()
}

#[uniffi::export]
pub fn default_gas_cap_wei() -> String {
    review::DEFAULT_GAS_CAP_WEI.to_string()
}

/// The default cap on an owner operation's gas cost on `chain_id`, in the
/// chain's gas token: the one above wherever the build records no other.
#[uniffi::export]
pub fn default_gas_cap_wei_for(chain_id: u64) -> String {
    crate::facts::default_gas_cap_wei(chain_id).to_string()
}

/// The crate's version; a development build that knows the test chain says so.
#[uniffi::export]
pub fn core_version() -> String {
    crate::version().to_string()
}

fn app_info(app: FfiApp) -> AppInfo {
    AppInfo { platform: app.platform, version: app.version, core: crate::version().to_string() }
}

fn parse_address(s: &str) -> Result<Address, CoreError> {
    s.parse().map_err(|_| CoreError::Failed(format!("not an address: {s}")))
}

fn parse_hex(s: &str, len: usize, what: &str) -> Result<Vec<u8>, CoreError> {
    let bytes = alloy_primitives::hex::decode(s).map_err(|_| CoreError::Failed(format!("{what}: not hex")))?;
    if bytes.len() != len {
        return Err(CoreError::Failed(format!("{what}: {} bytes, not {len}", bytes.len())));
    }
    Ok(bytes)
}

fn parse_key(xy: &[u8]) -> Result<PublicKey, CoreError> {
    if xy.len() != 64 {
        return Err(CoreError::Failed(format!("the public key is {} bytes, not 64", xy.len())));
    }
    let pk = PublicKey { x: xy[..32].try_into().expect("32"), y: xy[32..].try_into().expect("32") };
    if !hw_signer::valid_public_key(&pk) {
        return Err(CoreError::Failed("the public key is not a point on P-256".into()));
    }
    Ok(pk)
}

/// `SEQUENCE { INTEGER r, INTEGER s }` as the platforms emit it, each integer
/// at most 33 bytes (a leading zero for a high bit), into two 32-byte words.
fn der_to_rs(der: &[u8]) -> Option<([u8; 32], [u8; 32])> {
    let mut i = 0;
    if der.get(i)? != &0x30 {
        return None;
    }
    i = i.checked_add(1)?;
    let seq_len = der_len(der, &mut i)?;
    if i.checked_add(seq_len)? != der.len() {
        return None;
    }
    let r = der_int(der, &mut i)?;
    let s = der_int(der, &mut i)?;
    (i == der.len()).then_some((r, s))
}

/// Strict: the short form below 128, the one-byte long form at or above it.
fn der_len(der: &[u8], i: &mut usize) -> Option<usize> {
    let b = *der.get(*i)?;
    *i = i.checked_add(1)?;
    if b < 0x80 {
        return Some(b as usize);
    }
    if b == 0x81 {
        let l = *der.get(*i)? as usize;
        *i = i.checked_add(1)?;
        return (l >= 0x80).then_some(l);
    }
    None
}

fn der_int(der: &[u8], i: &mut usize) -> Option<[u8; 32]> {
    if der.get(*i)? != &0x02 {
        return None;
    }
    *i = i.checked_add(1)?;
    let len = der_len(der, i)?;
    let end = i.checked_add(len)?;
    let bytes = der.get(*i..end)?;
    *i = end;
    // minimal: no leading zero unless the next byte needs it, never empty or negative
    let bytes = match bytes {
        [] => return None,
        [0x00, rest @ ..] if rest.first().map_or(false, |b| *b & 0x80 != 0) && rest.len() <= 32 => rest,
        [0x00, ..] => return None,
        [first, ..] if *first & 0x80 != 0 => return None,
        b if b.len() <= 32 => b,
        _ => return None,
    };
    let mut out = [0u8; 32];
    out.get_mut(32usize.checked_sub(bytes.len())?..)?.copy_from_slice(bytes);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn der_signatures_become_r_s() {
        // r with a high bit (33-byte integer), s short (31 bytes)
        let mut der = vec![0x30, 0x44, 0x02, 0x21, 0x00];
        der.extend_from_slice(&[0x80; 32]);
        der.extend_from_slice(&[0x02, 0x1f]);
        der.extend_from_slice(&[0x11; 31]);
        let (r, s) = der_to_rs(&der).unwrap();
        assert_eq!(r, [0x80; 32]);
        assert_eq!(s[0], 0);
        assert_eq!(&s[1..], &[0x11; 31]);
        assert!(der_to_rs(&der[..der.len() - 1]).is_none(), "truncated");
        // non-minimal encodings are refused
        assert!(der_to_rs(&[0x30, 0x81, 0x06, 0x02, 0x01, 0x01, 0x02, 0x01, 0x01]).is_none(), "long form for a short length");
        assert!(der_to_rs(&[0x30, 0x08, 0x02, 0x02, 0x00, 0x01, 0x02, 0x02, 0x00, 0x01]).is_none(), "a needless leading zero");
        assert!(der_to_rs(&[0x30, 0x06, 0x02, 0x01, 0x81, 0x02, 0x01, 0x01]).is_none(), "a negative integer");
        assert_eq!(der_to_rs(&[0x30, 0x06, 0x02, 0x01, 0x01, 0x02, 0x01, 0x7f]).unwrap().1[31], 0x7f);
        let mut trailing = der.clone();
        trailing.push(0);
        assert!(der_to_rs(&trailing).is_none(), "trailing byte");
        assert!(der_to_rs(&[0x31, 0x00]).is_none(), "not a sequence");
    }

    #[test]
    fn finish_round_trips_a_real_signature() {
        use p256::ecdsa::signature::hazmat::PrehashSigner;
        let sk = p256::ecdsa::SigningKey::from_bytes(&[5u8; 32].into()).unwrap();
        let p = sk.verifying_key().to_sec1_point(false);
        let xy = [p.x().unwrap().as_slice(), p.y().unwrap().as_slice()].concat();
        let digest = [7u8; 32];
        let sig: p256::ecdsa::Signature = sk.sign_prehash(&digest).unwrap();
        let (r, s) = der_to_rs(sig.to_der().as_bytes()).unwrap();
        let (er, es) = sig.split_bytes();
        assert_eq!(&r[..], er.as_slice());
        assert_eq!(&s[..], es.as_slice());
        assert_eq!(fingerprint_of(xy.clone()).unwrap().len(), 23);
        assert!(fingerprint_of(vec![1; 64]).is_err(), "off the curve");
    }

    #[test]
    fn enrollment_is_opened_with_the_builds_view_of_its_pins() {
        use alloy_primitives::{address, B256};
        let known = address!("7F6a41092352164d66F0be0D0a5Da7e8df56CD17");
        let unknown = address!("05a97329397200dF8795A882da0b5b1aD894EB97");
        let pins = [(known, "MyPolicy".to_string()), (unknown, "test paymaster".to_string())].into_iter().collect();
        let entry = address!("0000000071727De22E5E9d8BAf0edAc6f37da032");
        let pins2 = [(known, "MyPolicy".to_string())].into_iter().collect();
        // an enrollment for an EntryPoint other than the build's is refused
        let wrong_entry = EnrollRequest::new(84532, known, unknown, "owner-phone", B256::ZERO, 2_000_000_000).to_bytes();
        assert!(open_enrollment(wrong_entry.clone(), crate::request::commitment(&wrong_entry), 0).is_err());
        let bytes = EnrollRequest::new(84532, entry, unknown, "owner-phone", B256::ZERO, 2_000_000_000).with_pins(pins).to_bytes();
        let e = open_enrollment(bytes.clone(), crate::request::commitment(&bytes), 1_999_999_000).unwrap();
        assert!(e.chain_known && e.chain_id == 84532 && e.label == "owner-phone");
        assert_eq!(e.pins.len(), 1);
        assert_eq!((e.pins[0].address.as_str(), e.pins[0].label.as_str()), ("0x05a97329397200dF8795A882da0b5b1aD894EB97", "test paymaster"));
        assert_eq!(e.ignored_pins.len(), 1);
        assert!(e.ignored_pins[0].contains("the laptop says \"MyPolicy\" — this build knows the address as AgentPolicy"), "{}", e.ignored_pins[0]);
        assert_eq!(e.attestation_challenge, crate::enroll::attestation_challenge(&bytes).to_vec());
        // the answers the phone builds for this request are the ones the laptop reads
        let c = crate::request::commitment(&bytes);
        let app = || FfiApp { platform: "ios".into(), version: "0".into() };
        let sk = p256::ecdsa::SigningKey::from_bytes(&[5u8; 32].into()).unwrap();
        let p = sk.verifying_key().to_sec1_point(false);
        let xy = [p.x().unwrap().as_slice(), p.y().unwrap().as_slice()].concat();
        let answer = enroll_answer(c.clone(), xy.clone(), "secure-enclave".into(), false, vec![], app()).unwrap();
        let got = EnrollResponse::verify(&answer, &bytes, true).unwrap();
        assert_eq!([got.public_key.x, got.public_key.y].concat(), xy);
        assert_eq!((got.security_level.as_str(), got.device_credential, got.attestation.len()), ("secure-enclave", false, 0));
        assert_eq!(got.app.unwrap().platform, "ios");
        assert!(EnrollResponse::verify(&answer, &bytes, false).is_err(), "no evidence: only where the laptop allows that");
        assert!(enroll_answer(c.clone(), vec![1; 64], "secure-enclave".into(), false, vec![], app()).is_err(), "off the curve");
        let refusal = enroll_refusal(c, "user".into(), Some("declined on the phone".into()), app());
        assert!(matches!(EnrollResponse::verify(&refusal, &bytes, true), Err(crate::request::RequestError::Refused { .. })));
        // the commitment and the expiry are checked here, not in the app
        assert!(open_enrollment(bytes.clone(), "x".into(), 1_999_999_000).is_err());
        assert!(open_enrollment(bytes.clone(), crate::request::commitment(&bytes), 2_000_000_301).is_err());
        // a chain the build does not know: every pin is kept, and the phone can say so
        let other = EnrollRequest::new(1, known, unknown, "p", B256::ZERO, 2_000_000_000).with_pins(pins2).to_bytes();
        let e = open_enrollment(other.clone(), crate::request::commitment(&other), 0).unwrap();
        assert!(!e.chain_known && e.pins.len() == 1 && e.ignored_pins.is_empty());
    }

    /// A health request on the phone: the key it holds is proved with a
    /// digest the app does not choose; a key it does not hold is refused
    /// with the reason, and never signed for.
    #[test]
    fn health_is_proved_only_for_the_key_this_phone_holds() {
        use alloy_primitives::{address, B256};
        use p256::ecdsa::signature::hazmat::PrehashSigner;
        let account = address!("D62Dd4afD4e77cDFA6f8eaD1D2655745cF5af628");
        let key = |n: u8| {
            let sk = p256::ecdsa::SigningKey::from_bytes(&[n; 32].into()).unwrap();
            let p = sk.verifying_key().to_sec1_point(false);
            (sk, [p.x().unwrap().as_slice(), p.y().unwrap().as_slice()].concat())
        };
        let (sk, xy) = key(5);
        let (other_sk, other_xy) = key(6);
        let pk = parse_key(&xy).unwrap();
        let bytes = HealthRequest::new(31337, account, &pk, B256::repeat_byte(7), 2_000_000_000).to_bytes();
        let c = crate::request::commitment(&bytes);
        let app = || FfiApp { platform: "test".into(), version: "0".into() };
        let held = |xy: &[u8], chain_id: u64| vec![FfiHeldKey { chain_id, account: format!("{account}"), public_key: xy.to_vec() }];

        let h = open_health(bytes.clone(), c.clone(), 1_999_999_000, held(&xy, 31337)).unwrap();
        assert!(h.cannot().is_none() && h.chain_id().unwrap() == 31337 && h.fingerprint() == crate::fingerprint::fingerprint(&pk));
        let digest: [u8; 32] = h.digest_to_sign().unwrap().try_into().unwrap();
        let sig: p256::ecdsa::Signature = sk.sign_prehash(&digest).unwrap();
        let answer = h.finish(sig.to_der().as_bytes().to_vec(), app()).unwrap();
        assert!(HealthResponse::verify(&answer, &bytes).is_ok(), "the laptop accepts what finish built");
        // the phone's nonce is its own: two openings never sign the same digest
        let again = open_health(bytes.clone(), c.clone(), 1_999_999_000, held(&xy, 31337)).unwrap();
        assert_ne!(again.digest_to_sign().unwrap(), digest.to_vec());
        // a signature by another key is not turned into an answer
        let wrong: p256::ecdsa::Signature = other_sk.sign_prehash(&digest).unwrap();
        assert!(h.finish(wrong.to_der().as_bytes().to_vec(), app()).is_err());

        // another key for the account, a key for another chain, no key: no digest, a refusal that says why
        for (keys, reason) in [(held(&other_xy, 31337), "other-key"), (held(&xy, 1), "no-key"), (vec![], "no-key")] {
            let h = open_health(bytes.clone(), c.clone(), 1_999_999_000, keys).unwrap();
            assert!(h.cannot().is_some() && h.digest_to_sign().is_err());
            assert!(h.finish(sig.to_der().as_bytes().to_vec(), app()).is_err());
            let refusal = h.refuse_as_unable(app());
            assert!(matches!(HealthResponse::verify(&refusal, &bytes), Err(crate::request::RequestError::Refused { reason: r, .. }) if r == reason));
        }
        // the owner's own no
        assert!(matches!(HealthResponse::verify(&h.refuse(None, app()), &bytes), Err(crate::request::RequestError::Refused { reason, .. }) if reason == "user"));
        // the commitment and the expiry are checked here, not in the app
        assert!(open_health(bytes.clone(), "x".into(), 1_999_999_000, vec![]).is_err());
        assert!(open_health(bytes.clone(), c, 2_000_000_301, vec![]).is_err());
    }

    /// `finish` over a reviewed request: a good signature becomes a verified
    /// response; one over another digest, or by another key, is refused.
    #[test]
    /// The record the app keeps crosses the binding and comes back as the
    /// core wrote it (#514, item 2); a malformed one is refused with its field.
    #[test]
    fn a_mandate_record_round_trips_through_the_binding() {
        let r = MandateRecord {
            chain_id: 84532,
            account: "0xD62Dd4afD4e77cDFA6f8eaD1D2655745cF5af628".parse().unwrap(),
            policy: "0x7F6a41092352164d66F0be0D0a5Da7e8df56CD17".parse().unwrap(),
            permission_id: B256::right_padding_from(&[0x6f, 0x6c, 0x64, 0x31]),
            epoch: Some(3),
            permission_data: vec![1, 2, 3].into(),
        };
        let ffi = FfiMandateRecord::of(&r);
        assert_eq!(ffi.permission_id, "0x6f6c6431");
        assert_eq!(ffi.account, "0xD62Dd4afD4e77cDFA6f8eaD1D2655745cF5af628");
        assert_eq!(ffi.parse().unwrap(), r);
        let short = FfiMandateRecord { permission_id: "0x6f6c64".into(), ..ffi.clone() };
        assert!(matches!(short.parse(), Err(CoreError::Failed(m)) if m == "permissionId: 3 bytes, not 4"));
        let bad = FfiMandateRecord { account: "nobody".into(), ..ffi };
        assert!(matches!(bad.parse(), Err(CoreError::Failed(m)) if m.starts_with("not an address")));
    }

    fn finish_builds_a_verified_response_or_refuses() {
        use crate::kernel;
        use crate::request::{SignRequest, SignResponse};
        use crate::user_op::PackedUserOp;
        use alloy_primitives::{address, Bytes, U256};
        use p256::ecdsa::signature::hazmat::PrehashSigner;
        let entry = address!("0000000071727De22E5E9d8BAf0edAc6f37da032");
        let account = address!("D62Dd4afD4e77cDFA6f8eaD1D2655745cF5af628");
        let other = address!("7000000000000000000000000000000000000007");
        let op = PackedUserOp {
            sender: account,
            nonce: U256::from(1),
            init_code: Bytes::new(),
            call_data: kernel::execute_calldata(other, U256::from(1), &[]),
            account_gas_limits: kernel::pack_gas(300_000, 150_000),
            pre_verification_gas: U256::from(60_000),
            gas_fees: kernel::pack_gas(1, 1),
            paymaster_and_data: Bytes::new(),
        };
        let bytes = SignRequest::new(&op, entry, 31337, 2_000_000_000, None, Default::default(), None).to_bytes();
        let commitment = crate::request::commitment(&bytes);
        let enrolled = vec![FfiEnrolledAccount {
            chain_id: 31337,
            entry_point: format!("{entry}"),
            account: format!("{account}"),
            validator: None,
            gas_cap_wei: default_gas_cap_wei(),
            expert_mode: false,
            pins: vec![],
        }];
        let review = open_request(bytes.clone(), commitment, 1_999_999_000, enrolled, vec![]).unwrap();
        assert!(matches!(review.verdict(), FfiVerdict::Sign));
        assert!(review.needs_second_confirmation(), "value to an unknown address is an effect");
        let digest = review.digest_to_sign().unwrap();
        let key = |n: u8| {
            let sk = p256::ecdsa::SigningKey::from_bytes(&[n; 32].into()).unwrap();
            let p = sk.verifying_key().to_sec1_point(false);
            (sk, [p.x().unwrap().as_slice(), p.y().unwrap().as_slice()].concat())
        };
        let (sk, xy) = key(5);
        let app = || FfiApp { platform: "test".into(), version: "0".into() };
        let sig: p256::ecdsa::Signature = sk.sign_prehash(&digest).unwrap();
        let resp = review.finish(sig.to_der().as_bytes().to_vec(), xy.clone(), app()).unwrap();
        let pk = parse_key(&xy).unwrap();
        let expected = alloy_primitives::B256::from_slice(&digest);
        assert!(SignResponse::verify(&resp, &bytes, &pk, expected).is_ok(), "the laptop accepts what finish built");
        // a signature over another digest
        let wrong: p256::ecdsa::Signature = sk.sign_prehash(&[9u8; 32]).unwrap();
        assert!(review.finish(wrong.to_der().as_bytes().to_vec(), xy.clone(), app()).is_err());
        // the right digest, another key
        let (_, xy2) = key(6);
        assert!(review.finish(sig.to_der().as_bytes().to_vec(), xy2, app()).is_err());
        // a refusal names the request
        let refused = review.refuse("user".into(), None, app());
        assert!(matches!(SignResponse::verify(&refused, &bytes, &pk, expected), Err(crate::request::RequestError::Refused { .. })));
        // loopback is this phone
        let k = "BwcHBwcHBwcHBwcHBwcHBw"; // 16 bytes, base64url
        assert!(parse_qr(format!("tpmsign:1?u=http://127.0.0.1:1/s/x&h=AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA&k={k}")).is_err());
        let qr = parse_qr(format!("tpmsign:1?u=http://10.0.0.1:1/s/x&h=AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA&k={k}")).unwrap();
        // the phone's MAC over an answer is what the laptop verifies
        let mac = answer_mac(qr.secret.clone(), refused.clone()).unwrap();
        assert!(crate::request::verify_answer_mac(&qr.secret, &refused, &mac));
        assert_eq!(answer_mac_header(), "X-TpmSign-Mac");
        let confirmation = crate::request::confirmation_mac(&qr.secret, &refused).unwrap();
        assert!(verify_confirmation(qr.secret.clone(), refused.clone(), confirmation));
        assert!(!verify_confirmation(qr.secret.clone(), refused.clone(), "ok".into()));
    }
}
