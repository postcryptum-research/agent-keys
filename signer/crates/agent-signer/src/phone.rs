//! The phone owner: an operation goes to the owner's phone over the local
//! network behind a QR code and comes back signed by the phone's secure
//! hardware (docs/MOBILE_OWNER_DESIGN.md §3, §4, §8).
//!
//! The QR is the trusted channel: it carries a SHA-256 commitment to the
//! exact request bytes and a secret that never travels over the network.
//! Plain HTTP on the LAN is then enough: the phone checks the request
//! against the commitment, and every answer carries a MAC under the secret,
//! so it comes from the device that scanned the QR — an attacker on the
//! network can only make the session fail. Every signature that comes back
//! is also verified here against the enrolled key over our own `userOpHash`
//! before it is used.

use std::io::Read;
use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use alloy::primitives::B256;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64URL;
use base64::Engine;
use alloy::primitives::Address;
use hw_signer::{HardwareSigner, PublicKey, Signature, SignerError, UserOpContext};

use crate::attestation::{self, Attested};
use owner_core::enroll::{EnrollRequest, EnrollResponse, Enrollment};
use owner_core::fingerprint::fingerprint;
use owner_core::health::{HealthRequest, HealthResponse};
use owner_core::request::{commitment, confirmation_mac, verify_answer_mac, QrPayload, RequestError, SignResponse, MAC_HEADER, SESSION_SECRET_BYTES};
use rand_core::{OsRng, RngCore};

/// Session settings, set once from the command line.
#[derive(Clone, Debug)]
pub struct PhoneOptions {
    pub listen: Option<SocketAddr>,
    /// The address the code names, where it is not the one bound: a link
    /// carries the phone's connection from there to the listener (#616,
    /// docs/PHONE_SESSION.md, "Through the USB debugging link").
    pub phone_host: Option<IpAddr>,
    pub timeout: Duration,
    pub qr_file: Option<PathBuf>,
    /// Draw the QR for a light terminal background (docs/PHONE_SESSION.md).
    pub qr_light: bool,
}

static OPTIONS: OnceLock<PhoneOptions> = OnceLock::new();

pub fn configure(opts: PhoneOptions) {
    let _ = OPTIONS.set(opts);
}

pub fn options() -> PhoneOptions {
    OPTIONS.get().cloned().unwrap_or(PhoneOptions { listen: None, phone_host: None, timeout: Duration::from_secs(120), qr_file: None, qr_light: false })
}

/// The enrolled phone key: signs operations, never bare digests.
pub struct PhoneSigner {
    label: String,
    public_key: PublicKey,
}

impl PhoneSigner {
    pub fn new(label: String, public_key: PublicKey) -> Self {
        Self { label, public_key }
    }
}

const MAX_WRONG_TOKENS: u32 = 20;
/// Answers without the session's MAC are ignored at no cost beyond reading
/// them, so they get their own, larger cap: a host on the network cannot
/// close the session by sending twenty of them.
const MAX_UNAUTHENTICATED: u32 = 200;
/// Answers being written at one time, each on a thread of its own. The server
/// writes an answer when the ones before it on its connection are read, so a
/// client that asks and never reads would leave threads without end (#785).
const MAX_ANSWERING: usize = 200;
/// A sign response is well under 4 KiB (§3.3); an enrollment answer carries
/// an attestation chain of a few certificates, so the cap is 64 KiB.
const MAX_RESPONSE_BYTES: usize = 64 * 1024;
/// How long the session's loop waits for a new request before it looks for
/// an answer whose body has arrived.
const POLL: Duration = Duration::from_millis(50);

/// When a request made at `now` stops being good: `--phone-timeout` later.
pub fn expiry(now: u64) -> Result<u64, SignerError> {
    now.checked_add(options().timeout.as_secs())
        .ok_or_else(|| SignerError::Backend("--phone-timeout is beyond any timestamp".into()))
}

impl HardwareSigner for PhoneSigner {
    fn public_key(&self) -> Result<PublicKey, SignerError> {
        Ok(self.public_key)
    }

    fn sign_digest(&self, _digest: &[u8; 32]) -> Result<Signature, SignerError> {
        Err(SignerError::Key(format!(
            "phone key {:?} signs operations, not bare digests: the phone must see what it signs",
            self.label
        )))
    }

    fn needs_request(&self) -> bool {
        true
    }

    fn sign_user_op(&self, ctx: &UserOpContext<'_>) -> Result<Signature, SignerError> {
        let request = ctx.request.ok_or_else(|| SignerError::Key("no sign request attached for the phone".into()))?;
        let hash = B256::from(ctx.user_op_hash);
        let headline = format!(
            "phone owner {:?}: scan this with the owner app, review the operation, confirm.\nkey fingerprint: {}   userOpHash: {hash}",
            self.label,
            fingerprint(&self.public_key)
        );
        let sig = lan_session(request, &headline, |body| Ok(SignResponse::verify(body, request, &self.public_key, hash)?))
            .map_err(|e| match e {
                SessionError::Refused(e) => SignerError::Key(format!("phone {:?}: {e}", self.label)),
                SessionError::Rejected(m) => SignerError::Key(format!("phone {:?}: {m}", self.label)),
                SessionError::Backend(m) => SignerError::Backend(m),
            })?;
        eprintln!("phone:          signed, signature verified against the owner key");
        Ok(sig)
    }
}

/// The owner's check of the fingerprint the phone shows at enrollment. The
/// answer is already authenticated by the session's secret (the MAC in
/// `lan_session`), which a host on the network does not have. Someone who
/// could read the QR — off the laptop's screen, a camera, a shared screen —
/// and is on the network within the session has it too; the comparison with
/// the phone's own screen is what stops that case. An enrollment is followed
/// by a root handover, so the check is the default.
pub enum FingerprintSource {
    /// Ask on the terminal when the answer arrives: the default.
    Prompt,
    /// Given up front (`--phone-fingerprint`): the answer must carry this key.
    Given(String),
    /// Not checked (`--phone-skip-fingerprint`): the session secret alone
    /// authenticates the answer.
    Skipped,
}

/// What the laptop asks of the phone's key attestation (design §5.2, §5.6).
pub struct AttestationPolicy {
    /// Accept an answer without evidence: a simulator, or a platform without it.
    pub allow_none: bool,
    /// The app's signing-certificate digests accepted here, beyond the pinned
    /// ones (`--android-app-digest`): always empty in a `distribution` build.
    pub signing_digests: Vec<[u8; 32]>,
    /// Refuse a key the attestation places in the TEE.
    pub require_strongbox: bool,
    /// Refuse when Google's revocation list cannot be fetched, instead of
    /// recording that it was not checked: anyone on the path can make the
    /// fetch fail.
    pub require_revocation_check: bool,
    /// Accept a key from a phone whose verified boot state is Unverified.
    pub allow_unverified_boot: bool,
}

/// What the laptop learned about the key from its attestation.
pub struct Evidence {
    pub attested: Attested,
    /// The revocation list: how many entries were checked, or why it was not.
    pub revocation: Result<usize, String>,
}

/// An enrolled key: the request served, the phone's answer as posted, its
/// parsed content, and the verified evidence when the answer carried any.
pub struct Enrolled {
    pub request: Vec<u8>,
    pub answer: Vec<u8>,
    pub enrollment: Enrollment,
    pub evidence: Option<Evidence>,
}

/// Enrollment (design §2.1): ask the phone to create a new owner key for
/// `account` and return it with its evidence, which is verified before the
/// answer is accepted. Nothing on-chain; the caller prints the fingerprint
/// and the config snippet, and the handover is the owner's next, separate
/// step.
#[allow(clippy::too_many_arguments)]
pub fn enroll(
    label: &str,
    chain_id: u64,
    entry_point: Address,
    account: Address,
    pins: std::collections::BTreeMap<Address, String>,
    policy: &AttestationPolicy,
    confirm: FingerprintSource,
) -> Result<Enrolled, SignerError> {
    let mut challenge = [0u8; 32];
    OsRng.fill_bytes(&mut challenge);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|e| SignerError::Backend(e.to_string()))?;
    let expires = expiry(now.as_secs())?;
    let request = EnrollRequest::new(chain_id, entry_point, account, label, B256::from(challenge), expires).with_pins(pins).to_bytes();
    let headline = format!(
        "enrolling phone owner key {label:?} for account {account} on chain {chain_id}: scan this with the owner app, \
         read the notice about this phone's key hardware, confirm. The phone then shows the new key's fingerprint{}",
        if matches!(confirm, FingerprintSource::Prompt) { "; you will be asked to type it here." } else { ", and so will this terminal." }
    );
    let mut typed: Option<String> = match &confirm {
        FingerprintSource::Given(fp) => Some(normalize_fingerprint(fp)?),
        FingerprintSource::Prompt | FingerprintSource::Skipped => None,
    };
    let roots = attestation::google_roots();
    let digests = attestation::accepted_digests(cfg!(feature = "distribution"), &policy.signing_digests);
    let (body, enrollment, evidence) = lan_session(&request, &headline, |body| {
        let e = EnrollResponse::verify(body, &request, policy.allow_none)?;
        // the evidence: where the key lives and which app made it (§5.2). The answer is the
        // phone's own (the session MAC), so a failure here ends the session with its reason.
        let evidence = if e.attestation.is_empty() {
            if policy.require_strongbox {
                return Err(Rejection::End("--require-strongbox needs a key attestation, and the answer carries none".into()));
            }
            None
        } else if e.app.as_ref().map(|a| a.platform.as_str()) != Some("android") {
            // the only evidence this CLI can read today is Android's key attestation
            return Err(Rejection::End(format!(
                "the key attestation was not accepted: evidence from platform {:?} is not something this version can verify",
                e.app.as_ref().map(|a| a.platform.as_str()).unwrap_or("unknown")
            )));
        } else {
            let attested = attestation::verify_android(
                &e.attestation,
                &roots,
                &attestation::Expect {
                    challenge: owner_core::enroll::attestation_challenge(&request),
                    public_key: e.public_key,
                    device_credential: e.device_credential,
                    now: now.as_secs(),
                    packages: attestation::ANDROID_PACKAGES,
                    signing_digests: &digests,
                    min_version_code: attestation::MIN_ANDROID_VERSION_CODE,
                    allow_unverified_boot: policy.allow_unverified_boot,
                },
            )
            .map_err(|why| Rejection::End(format!("the key attestation was not accepted: {why}")))?;
            if attested.tier.as_str() != e.security_level {
                return Err(Rejection::End(format!(
                    "the phone reports the key's security level as {:?}, its attestation says {:?}",
                    e.security_level,
                    attested.tier.as_str()
                )));
            }
            if policy.require_strongbox && attested.tier != attestation::Tier::StrongBox {
                return Err(Rejection::End(
                    "--require-strongbox: the attestation places this key in the processor's trusted mode (TEE), not in a StrongBox".into(),
                ));
            }
            let revocation = attestation::fetch_status_list().map(|list| (list.len(), list.listed(&attested.serials)));
            let revocation = match revocation {
                Ok((_, Some((serial, status)))) => {
                    return Err(Rejection::End(format!("a certificate of the attestation chain (serial {serial}) is on Google's revocation list: {status}")));
                }
                Ok((entries, None)) => Ok(entries),
                Err(why) if policy.require_revocation_check => {
                    return Err(Rejection::End(format!("--require-revocation-check: Google's revocation list could not be fetched ({why})")));
                }
                Err(why) => Err(why),
            };
            Some(Evidence { attested, revocation })
        };
        let actual = fingerprint(&e.public_key);
        let matches = match &typed {
            Some(t) => fingerprint_matches(t, &actual),
            None if matches!(confirm, FingerprintSource::Skipped) => true,
            None => {
                let mut t = prompt_fingerprint()?;
                // a typo and a foreign key look the same; one more try tells them apart before the value is kept
                if !fingerprint_matches(&t, &actual) {
                    eprintln!("that does not match the key in this answer. If you mistyped, type the fingerprint once more; otherwise press Enter to reject this answer.");
                    if let Ok(again) = prompt_fingerprint() {
                        t = again;
                    }
                }
                let ok = fingerprint_matches(&t, &actual);
                typed = Some(t);
                ok
            }
        };
        if !matches {
            eprintln!(
                "an answer arrived with a key whose fingerprint ({actual}) is not the one on the phone's screen; \
                 it is not the phone's key — refused, still waiting for the phone"
            );
            return Err(RequestError::Malformed("the key is not the one on the phone's screen".into()).into());
        }
        Ok((body.to_vec(), e, evidence))
    })
    .map_err(|e| match e {
        SessionError::Refused(e) => SignerError::Key(format!("enrollment of {label:?}: {e}")),
        SessionError::Rejected(m) => SignerError::Key(format!("enrollment of {label:?}: {m}")),
        SessionError::Backend(m) => SignerError::Backend(m),
    })?;
    Ok(Enrolled { request, answer: body, enrollment, evidence })
}

/// The health check (design §2.4), which is also the proof a handover waits
/// for (§2.2): the phone signs a digest it co-randomizes, with the key the
/// laptop names, and the laptop verifies it against that key. No
/// transaction. A phone that lost the key, or never kept it because the
/// laptop's confirmation of the enrollment did not reach it, fails here.
pub fn prove_possession(label: &str, chain_id: u64, account: Address, key: &PublicKey) -> Result<(), SignerError> {
    let mut nonce = [0u8; 32];
    OsRng.fill_bytes(&mut nonce);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|e| SignerError::Backend(e.to_string()))?;
    let request = HealthRequest::new(chain_id, account, key, B256::from(nonce), expiry(now.as_secs())?).to_bytes();
    let headline = format!(
        "phone key {label:?} for account {account} on chain {chain_id}: scan this with the owner app and confirm there. \
         The phone shows that it holds the key {}; nothing goes to the chain.",
        fingerprint(key)
    );
    lan_session(&request, &headline, |body| match HealthResponse::verify(body, &request) {
        // the answer is the phone's own (the session MAC): another answer would not differ
        Err(e @ RequestError::NotHeld) => Err(Rejection::End(e.to_string())),
        other => Ok(other?),
    })
    .map_err(|e| match e {
        SessionError::Refused(e) => SignerError::Key(format!("phone {label:?} did not show that it holds the key: {e}")),
        SessionError::Rejected(m) => SignerError::Key(format!("phone {label:?} did not show that it holds the key: {m}")),
        SessionError::Backend(m) => SignerError::Key(format!("phone {label:?} did not show that it holds the key: {m}")),
    })
}

/// Names from the laptop's deployments file for the addresses the phone's
/// build does not know (design §4.3, §6.7): a variant's paymaster, a chain
/// without embedded facts. The phone shows them as unverified labels and
/// reports any that its build names itself, so none are sent for those. The
/// labels say what the config uses an address for; they are never the names
/// the build gives to what it verifies, which the phone refuses in a pin.
pub fn laptop_pins(dep: &crate::agent::Deployments) -> std::collections::BTreeMap<Address, String> {
    let known = owner_core::facts::for_chain(dep.chain_id).names;
    [
        (Some(dep.p256_validator), "owner validator (config)"),
        (Some(dep.p256_signer), "signer module (config)"),
        (Some(dep.agent_policy), "policy module (config)"),
        (Some(dep.demo_counter), "counter (config)"),
        (dep.whitelist_paymaster, "paymaster (config)"),
        (dep.p256_recovery_validator, "recovery validator (config)"),
        (dep.timelocked_recovery_validator, "recovery with a delay (config)"),
        (dep.safe_nonce_assert, "safe nonce guard (config)"),
    ]
    .into_iter()
    .chain(dep.superseded("p256Validator").into_iter().map(|a| (Some(a), "old owner validator (config)")))
    .chain(dep.superseded("timelockedP256RecoveryValidator").into_iter().map(|a| (Some(a), "old recovery validator (config)")))
    .chain(dep.superseded("p256RecoveryValidator").into_iter().map(|a| (Some(a), "old recovery validator (config)")))
    .filter_map(|(a, name)| a.map(|a| (a, name.to_string())))
    .filter(|(a, _)| !known.contains_key(a))
    .collect()
}

/// `ABCDE-FGHIJ-KLMNO-PQRST` as the phone shows it, or at least its first
/// two groups; case and dashes do not matter. Why two: the phone's answer
/// travels in cleartext, so a host in the network path can hold it, read
/// the phone's key, and grind a key whose fingerprint starts the same way.
/// One group (25 bits) falls to that in minutes; two (50 bits) do not
/// within a session. All four is what to type when in doubt.
fn normalize_fingerprint(typed: &str) -> Result<String, SignerError> {
    let t: String = typed.trim().chars().filter(|c| *c != '-' && !c.is_whitespace()).collect::<String>().to_ascii_uppercase();
    if t.len() < 10 || t.len() > 20 || !t.bytes().all(|b| b.is_ascii_uppercase() || (b'2'..=b'7').contains(&b)) {
        return Err(SignerError::Key(
            "the fingerprint has four groups of five characters (A–Z, 2–7); type at least the first two groups".into(),
        ));
    }
    Ok(t)
}

fn fingerprint_matches(typed_normalized: &str, actual: &str) -> bool {
    let a: String = actual.chars().filter(|c| *c != '-').collect();
    a.starts_with(typed_normalized)
}

fn prompt_fingerprint() -> Result<String, RequestError> {
    use std::io::{BufRead, IsTerminal, Write};
    if !std::io::stdin().is_terminal() {
        return Err(RequestError::Malformed(
            "an answer arrived but there is no terminal to confirm the phone's fingerprint on; run interactively, or pass --phone-fingerprint or --phone-skip-fingerprint".into(),
        ));
    }
    eprint!("\nthe phone shows the new key's fingerprint. Type at least its first two groups (all four when in doubt): ");
    let _ = std::io::stderr().flush();
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line).map_err(|e| RequestError::Malformed(format!("reading the fingerprint: {e}")))?;
    normalize_fingerprint(&line).map_err(|e| RequestError::Malformed(e.to_string()))
}

enum SessionError {
    /// The phone said no, or its answer was not accepted.
    Refused(RequestError),
    /// The phone's authenticated answer fails a check no retry can fix.
    Rejected(String),
    Backend(String),
}

/// Why a verifier turns an authenticated answer down.
enum Rejection {
    /// Answer 400 and keep waiting: another answer may be the right one.
    Wait(RequestError),
    /// Answer 400 with this reason and end the session: the phone's answer
    /// itself is unacceptable (its attestation, say), so waiting is pointless.
    End(String),
}

impl From<RequestError> for Rejection {
    fn from(e: RequestError) -> Self {
        Rejection::Wait(e)
    }
}

/// One session: a random token and a random secret, the QR on the terminal
/// (and in the QR file, if configured), the request served to the phone, and
/// the first answer that carries the secret's MAC and that `verify` accepts.
/// The token travels in the phone's cleartext GET, so a host on the LAN can
/// post in the phone's place; the secret travels only in the QR, so such a
/// post has no valid MAC: it gets a 401 and the session keeps waiting,
/// whatever it says — a forged refusal included. An authenticated answer
/// that `verify` rejects gets a 400 and the session waits on; the phone's
/// own refusal ends it. Wrong tokens and rejected answers count against one
/// cap, unauthenticated answers against a larger one of their own. A body
/// is read apart from the loop, so an answer opened and never sent holds
/// its own connection and not the session; while it is being read it
/// counts against the cap of the unauthenticated ones. An
/// accepted answer is answered with `confirmation_mac`, which only the
/// laptop can produce: the phone takes nothing else as "the laptop has it".
fn lan_session<T>(
    request: &[u8],
    headline: &str,
    mut verify: impl FnMut(&[u8]) -> Result<T, Rejection>,
) -> Result<T, SessionError> {
    let opts = options();
    let mut token = [0u8; 16];
    OsRng.fill_bytes(&mut token);
    let token = B64URL.encode(token);
    let mut secret = [0u8; SESSION_SECRET_BYTES];
    OsRng.fill_bytes(&mut secret);
    let secret = B64URL.encode(secret);
    // A host named for the code: what the phone would refuse of it is
    // refused here, before anything binds
    if let Some(why) = opts.phone_host.and_then(phone_host_refusal) {
        return Err(SessionError::Backend(why));
    }
    let bind = match opts.listen {
        // Every interface, a public one included, while the code names one
        // address: refused before anything binds (#303)
        Some(addr) if binds_every_interface(addr.ip()) => return Err(SessionError::Backend(unspecified_listen(addr))),
        Some(addr) => addr,
        None => SocketAddr::new(default_route_ip().ok_or_else(no_network)?, 0),
    };
    // With a host named, the code does not name the address bound, so the
    // phone's refusal no longer holds that address to a local one. The
    // listener's own reason does (#303): it is not put where the internet
    // reaches it
    if let Some(why) = opts.phone_host.and_then(|_| linked_listen_refusal(bind)) {
        return Err(SessionError::Backend(why));
    }
    let server = tiny_http::Server::http(bind).map_err(|e| SessionError::Backend(format!("LAN session on {bind}: {e}")))?;
    let local = server.server_addr().to_ip().ok_or_else(|| SessionError::Backend("no socket address".into()))?;
    // The address bound is the one the code names, and the one checked. The
    // phone would refuse it after the scan: say so now, not after the timeout.
    // With a host named apart (#616) the code names that one, with the port
    // bound; the commitment and the secret are the same either way
    let host = match opts.phone_host {
        Some(named) => named,
        None => {
            let host = local.ip();
            if let Some(why) = session_host_refusal(host) {
                return Err(SessionError::Backend(why));
            }
            host
        }
    };
    let url = match host {
        IpAddr::V4(ip) => format!("http://{ip}:{}/s/{token}", local.port()),
        IpAddr::V6(ip) => format!("http://[{ip}]:{}/s/{token}", local.port()),
    };
    let qr = QrPayload { url: url.clone(), commitment: commitment(request), secret: secret.clone() };
    let uri = qr.to_uri();

    eprintln!();
    eprintln!("{headline}");
    eprintln!("{}", render_qr(&uri, opts.qr_light).map_err(|e| SessionError::Backend(e.to_string()))?);
    if !opts.qr_light {
        eprintln!("(drawn for a dark terminal background; on a light one add --qr-light)");
    }
    // the secret is in the QR, not in text: a terminal log or a pasted transcript travels further than a screen
    eprintln!("{}", uri.replace(&secret, "<in the QR only>"));
    if opts.phone_host.is_some() {
        eprintln!(
            "the code names {host}; this computer listens on {local}. The link that carries port {} from there to here is yours to \
             set, before the scan (docs/PHONE_SESSION.md)",
            local.port()
        );
    }
    eprintln!("waiting up to {}s for the phone…", opts.timeout.as_secs());
    if let Some(path) = &opts.qr_file {
        // the URI carries the session secret: owner-only, like the enrollment records (#154)
        crate::agent::write_private(path, uri.as_bytes()).map_err(|e| SessionError::Backend(format!("writing {}: {e:#}", path.display())))?;
    }

    let started = Instant::now();
    let path = format!("/s/{token}");
    let mut strikes = 0u32;
    let mut unauthenticated = 0u32;
    let strike = |strikes: &mut u32| -> Result<(), SessionError> {
        *strikes = strikes.saturating_add(1);
        if *strikes >= MAX_WRONG_TOKENS {
            return Err(SessionError::Backend("too many wrong or rejected requests; session closed".into()));
        }
        Ok(())
    };
    let remaining = || opts.timeout.checked_sub(started.elapsed());
    // Bodies are read off this loop, each on its own thread, and come back
    // here when whole: a client that opens an answer and sends nothing holds
    // one thread and nothing else, and the phone is served meanwhile (#178).
    let (read, bodies) = std::sync::mpsc::channel::<Answer>();
    let mut reading = 0u32;
    // each answer being written holds one of these
    let answering = std::sync::Arc::new(());
    loop {
        if std::sync::Arc::strong_count(&answering) > MAX_ANSWERING {
            return Err(SessionError::Backend("too many requests whose answers nobody reads; session closed".into()));
        }
        let Some(left) = remaining() else {
            return Err(SessionError::Backend(match opts.phone_host {
                Some(_) => no_answer_over_a_link(opts.timeout, host, local),
                None => no_answer(opts.timeout, host),
            }));
        };
        let (req, mac, body) = match bodies.try_recv() {
            Ok(answer) => {
                reading = reading.saturating_sub(1);
                answer
            }
            Err(_) => {
                let Some(req) = server.recv_timeout(left.min(POLL)).map_err(|e| SessionError::Backend(format!("session: {e}")))?
                else {
                    continue;
                };
                if !eq_ct(req.url().as_bytes(), path.as_bytes()) {
                    respond_apart(req, tiny_http::Response::empty(404), &answering);
                    strike(&mut strikes)?;
                    continue;
                }
                match req.method() {
                    tiny_http::Method::Get => {
                        let r = tiny_http::Response::from_data(request.to_vec())
                            .with_header(tiny_http::Header::from_bytes("Content-Type", "application/json").expect("header"));
                        respond_apart(req, r, &answering);
                    }
                    tiny_http::Method::Post => {
                        // an answer still being read has not shown this session's secret: it is
                        // held to the cap of the answers that never do
                        reading = reading.saturating_add(1);
                        if reading.saturating_add(unauthenticated) >= MAX_UNAUTHENTICATED {
                            return Err(SessionError::Backend(
                                "too many answers without this session's secret; session closed".into(),
                            ));
                        }
                        let mac =
                            req.headers().iter().find(|h| h.field.equiv(MAC_HEADER)).map(|h| h.value.as_str().to_string());
                        read_body(req, mac, read.clone());
                    }
                    _ => {
                        respond_apart(req, tiny_http::Response::empty(405), &answering);
                    }
                }
                continue;
            }
        };
        let body = match body {
            Ok(b) => b,
            Err(why) => {
                respond_apart(req, tiny_http::Response::from_string(why).with_status_code(400), &answering);
                strike(&mut strikes)?;
                continue;
            }
        };
        // not from the device that scanned the QR: whatever it says, it is not the phone's answer
        if !mac.is_some_and(|m| verify_answer_mac(&secret, &body, &m)) {
            eprintln!("an answer without this session's secret was ignored (not the phone that scanned the QR); still waiting for the phone");
            respond_apart(req, tiny_http::Response::from_string("no valid MAC for this session").with_status_code(401), &answering);
            unauthenticated = unauthenticated.saturating_add(1);
            if unauthenticated >= MAX_UNAUTHENTICATED {
                return Err(SessionError::Backend("too many answers without this session's secret; session closed".into()));
            }
            continue;
        }
        match verify(&body) {
            Ok(t) => {
                // the phone keeps its key only on this: a bare 200 could come from anyone in the path
                let confirmation = confirmation_mac(&secret, &body).map_err(|e| SessionError::Backend(e.to_string()))?;
                // a write the system reports as failed is one the phone did not get; a write it
                // reports as done may still not have arrived, which no side can see from here
                if let Err(e) = req.respond(tiny_http::Response::from_string(confirmation)) {
                    eprintln!("the answer was accepted, but the confirmation could not be written back to the phone ({e}): the phone will show it as not confirmed");
                }
                drop(server); // the port closes; later requests get nothing
                return Ok(t);
            }
            Err(Rejection::Wait(e @ RequestError::Refused { .. })) => {
                let _ = req.respond(tiny_http::Response::from_string("ok"));
                return Err(SessionError::Refused(e));
            }
            Err(Rejection::Wait(e)) => {
                eprintln!("an answer was rejected ({e}); still waiting for the phone");
                respond_apart(req, tiny_http::Response::from_string(e.to_string()).with_status_code(400), &answering);
                strike(&mut strikes)?;
            }
            Err(Rejection::End(why)) => {
                let _ = req.respond(tiny_http::Response::from_string(why.clone()).with_status_code(400));
                return Err(SessionError::Rejected(why));
            }
        }
    }
}

fn no_network() -> SessionError {
    SessionError::Backend("no network interface for the LAN session (no default route); give one with --listen <ip:port>".into())
}

/// A POST whose body has been read: the request to answer, its MAC header,
/// and the body or why it was not taken.
type Answer = (tiny_http::Request, Option<String>, Result<Vec<u8>, String>);

/// Reads a POST body, at most `MAX_RESPONSE_BYTES`, on a thread of its own,
/// and hands it to the session's loop over `done` when it is whole. The loop
/// never waits on a body: a client that opens the POST and stalls holds this
/// thread until it closes the connection or the process ends, and nothing
/// else. If the session ended meanwhile the body goes nowhere. The loop
/// counts a read in progress against `MAX_UNAUTHENTICATED`, so there are
/// never more than that many of these threads; each ends when its client
/// closes the connection or the CLI exits.
fn read_body(mut req: tiny_http::Request, mac: Option<String>, done: std::sync::mpsc::Sender<Answer>) {
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        let result = req
            .as_reader()
            .take((MAX_RESPONSE_BYTES as u64).saturating_add(1))
            .read_to_end(&mut buf)
            .map_err(|e| format!("reading the answer: {e}"))
            .and_then(|n| {
                if n > MAX_RESPONSE_BYTES {
                    Err(format!("the answer exceeds {} KiB", MAX_RESPONSE_BYTES / 1024))
                } else {
                    Ok(buf)
                }
            });
        let _ = done.send((req, mac, result));
    });
}

/// Answers a request after which the session goes on, on a thread of its own.
/// The HTTP server writes an answer when the earlier ones on the connection
/// are read, and reads what is left of a body the request announced: a client
/// that reads nothing, or sends none of that body, would hold the session's
/// loop, and the phone with it, until it closed the connection (#785). The
/// thread ends when that client does, or the CLI, and holds one of
/// `answering` until then, which the loop counts against `MAX_ANSWERING`.
fn respond_apart<R: Read + Send + 'static>(req: tiny_http::Request, response: tiny_http::Response<R>, answering: &std::sync::Arc<()>) {
    let one = answering.clone();
    std::thread::spawn(move || {
        let _ = req.respond(response);
        drop(one);
    });
}

/// The address of the interface that carries the default route — where a
/// phone on the same network reaches us. No packet is sent. `None` when
/// there is no route: a QR pointing at loopback would be accepted by the
/// phone and never reach us.
fn default_route_ip() -> Option<IpAddr> {
    let ip = UdpSocket::bind("0.0.0.0:0")
        .and_then(|s| s.connect("192.0.2.1:9").map(|_| s))
        .and_then(|s| s.local_addr())
        .map(|a| a.ip())
        .ok()?;
    (!ip.is_loopback() && !ip.is_unspecified()).then_some(ip)
}

/// Whether a listener bound to `ip` is open on every interface: the
/// unspecified addresses `0.0.0.0` and `::`, and the IPv4-mapped form
/// `::ffff:0.0.0.0`, which the standard library does not call unspecified and
/// which binds every IPv4 interface of a dual-stack host.
fn binds_every_interface(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_unspecified(),
        IpAddr::V6(v6) => v6.is_unspecified() || v6.to_ipv4_mapped().is_some_and(|v4| v4.is_unspecified()),
    }
}

/// Why an unspecified `--listen` (`0.0.0.0`, `::`, `::ffff:0.0.0.0`) is
/// refused: it would open the session on every interface of the computer, a
/// public one included, while the phone is shown one address (#303).
fn unspecified_listen(addr: SocketAddr) -> String {
    format!(
        "--listen {addr} would open the session on every interface of this computer, a public one included: \
         pass --listen <this computer's Wi-Fi or Ethernet address>:0; scripts/phone-reach.sh prints it (docs/PHONE_SESSION.md)"
    )
}

/// Why the phone would refuse a session on `host`, or `None`: it accepts a
/// private or link-local address only (`is_local_host`, which also keeps
/// loopback for the laptop's own tests). A VPN that tunnels everything can
/// make the default route's address the tunnel's.
fn session_host_refusal(host: IpAddr) -> Option<String> {
    (!owner_core::request::is_local_host(&host.to_string())).then(|| {
        format!(
            "{host} is not a local network address (a VPN's tunnel?), and the phone refuses a session there: \
             pass --listen <this computer's Wi-Fi or Ethernet address>:0; scripts/phone-reach.sh prints it (docs/PHONE_SESSION.md)"
        )
    })
}

/// Why a listener a link is to reach (`--phone-host`) is not opened on
/// `bind`, or `None`: the link ends at an address of this computer's own,
/// its loopback one or one of a local network, never at a public one.
fn linked_listen_refusal(bind: SocketAddr) -> Option<String> {
    (!owner_core::request::is_local_host(&bind.ip().to_string())).then(|| {
        format!(
            "--listen {bind}: with --phone-host the listener is reached through a link, and {} is not an address of this \
             computer's loopback or of a local network: a listener there would answer on a public interface. Through the USB \
             debugging link, pass --listen 127.0.0.1:<port> (docs/PHONE_SESSION.md)",
            bind.ip()
        )
    })
}

/// Why the phone would refuse a code that names `host` (`--phone-host`), or
/// `None`. It takes a private or link-local address, as `is_local_host`
/// says, and no loopback one: on a phone that is the phone itself
/// (`parse_qr` in owner-core), which only the laptop's own tests use.
fn phone_host_refusal(host: IpAddr) -> Option<String> {
    (host.is_loopback() || !owner_core::request::is_local_host(&host.to_string())).then(|| {
        format!(
            "--phone-host {host}: the phone takes a session at a private or link-local address alone, and its own loopback \
             address not at all. Through the USB debugging link, name an address of one of the phone's own network interfaces \
             (docs/PHONE_SESSION.md)"
        )
    })
}

/// The same end where the code named a host apart from the address bound:
/// the link is where to look.
fn no_answer_over_a_link(timeout: Duration, host: IpAddr, local: SocketAddr) -> String {
    format!(
        "no answer from the phone within {}s: the code named {host}, and nothing arrived at {local}. Check the link that \
         carries port {} from the phone to this computer (`adb reverse --list`), and that {host} is still an address of the \
         phone's (docs/PHONE_SESSION.md)",
        timeout.as_secs(),
        local.port()
    )
}

/// The end of a session the phone never answered, with where to look.
fn no_answer(timeout: Duration, host: IpAddr) -> String {
    format!(
        "no answer from the phone within {}s: check that the phone reaches this computer at {host} \
         (scripts/phone-reach.sh; a VPN or a sleeping phone are the usual causes, docs/PHONE_SESSION.md)",
        timeout.as_secs()
    )
}

/// The QR in half blocks. By default its light squares are the blocks, for a
/// dark terminal background; `light` draws its dark squares as the blocks.
fn render_qr(uri: &str, light: bool) -> Result<String, SignerError> {
    use qrcode::render::unicode;
    let code = qrcode::QrCode::new(uri.as_bytes()).map_err(|e| SignerError::Backend(format!("QR: {e}")))?;
    let (dark, bright) = if light { (unicode::Dense1x2::Dark, unicode::Dense1x2::Light) } else { (unicode::Dense1x2::Light, unicode::Dense1x2::Dark) };
    Ok(code.render::<unicode::Dense1x2>().dark_color(dark).light_color(bright).quiet_zone(true).build())
}

fn eq_ct(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The light drawing is the dark one with every square swapped: blocks
    /// for spaces and upper halves for lower ones. The last line holds half
    /// a row of quiet zone over the terminal's own background, which stays
    /// unpainted in both.
    #[test]
    fn the_light_qr_is_the_dark_one_inverted() {
        let uri = "tpmsign:1?u=http://192.168.1.2:4000/s/abc&h=xyz&k=secret";
        let dark = render_qr(uri, false).unwrap();
        let light = render_qr(uri, true).unwrap();
        assert_ne!(dark, light);
        let swap = |c: char| match c {
            '█' => ' ',
            ' ' => '█',
            '▀' => '▄',
            '▄' => '▀',
            other => other,
        };
        let (dark, light): (Vec<&str>, Vec<&str>) = (dark.lines().collect(), light.lines().collect());
        assert_eq!(dark.len(), light.len());
        let (dark_last, dark_code) = dark.split_last().unwrap();
        let (light_last, light_code) = light.split_last().unwrap();
        for (d, l) in dark_code.iter().zip(light_code) {
            assert_eq!(d.chars().map(swap).collect::<String>(), *l);
        }
        // the quiet zone's last half row: light squares over nothing
        assert!(dark_last.chars().all(|c| c == '▀') && light_last.chars().all(|c| c == ' '), "{dark_last:?} {light_last:?}");
    }

    /// An address the phone refuses is refused here, before the code is shown;
    /// the phone's own rule decides, loopback kept for the laptop's tests.
    #[test]
    fn an_address_the_phone_refuses_is_refused_before_the_code() {
        for refused in ["100.64.1.2", "8.8.8.8", "203.0.113.5"] {
            let why = session_host_refusal(refused.parse().unwrap()).expect(refused);
            assert!(why.contains("--listen") && why.contains("phone-reach.sh"), "{why}");
        }
        for taken in ["192.168.1.2", "10.0.0.7", "172.16.4.1", "169.254.3.3", "127.0.0.1", "fe80::1"] {
            assert_eq!(session_host_refusal(taken.parse().unwrap()), None, "{taken}");
        }
    }

    #[test]
    fn a_session_the_phone_never_answered_says_where_to_look() {
        let m = no_answer(Duration::from_secs(120), "192.168.1.2".parse().unwrap());
        assert!(m.starts_with("no answer from the phone within 120s"), "{m}");
        assert!(m.contains("192.168.1.2") && m.contains("scripts/phone-reach.sh") && m.contains("PHONE_SESSION.md"), "{m}");
    }

    #[test]
    fn a_phone_key_never_signs_a_bare_digest() {
        let s = PhoneSigner::new("p".into(), PublicKey { x: [1; 32], y: [2; 32] });
        assert!(s.sign_digest(&[0; 32]).is_err());
        assert!(s.sign_user_op(&UserOpContext { user_op_hash: [0; 32], request: None }).is_err());
    }

    #[test]
    fn fingerprints_are_typed_loosely_and_matched_as_a_prefix() {
        let fp = "ZOLH5-D2DIS-66ZBB-4T6NL";
        assert!(fingerprint_matches(&normalize_fingerprint("zolh5-d2dis").unwrap(), fp));
        assert!(fingerprint_matches(&normalize_fingerprint(" ZOLH5 D2DIS 66ZBB 4T6NL ").unwrap(), fp));
        assert!(!fingerprint_matches(&normalize_fingerprint("ZOLH5-D2DIT").unwrap(), fp));
        assert!(normalize_fingerprint("zolh5").is_err(), "one group can be ground by a host that read the phone's key");
        assert!(normalize_fingerprint("ZOLH5-D2DI").is_err(), "nine characters are not two groups");
        assert!(normalize_fingerprint("ZOLH5-D2DI1").is_err(), "1 is not base32");
        assert!(normalize_fingerprint("ZOLH5-D2DIS-66ZBB-4T6NL-X").is_err());
    }

    #[test]
    fn constant_time_compare() {
        assert!(eq_ct(b"abc", b"abc"));
        assert!(!eq_ct(b"abc", b"abd"));
        assert!(!eq_ct(b"abc", b"ab"));
    }
}
