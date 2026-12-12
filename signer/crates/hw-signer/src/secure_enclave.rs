//! Apple Secure Enclave backend (macOS on Apple Silicon or a T2 Mac).
//!
//! The key is a CryptoKit `SecureEnclave.P256.Signing.PrivateKey`, reached
//! through a small Swift shim (`swift/SecureEnclaveShim.swift`, compiled by
//! build.rs). The enclave generates it and signs inside; what the host keeps
//! is CryptoKit's `dataRepresentation` — an opaque blob that only this
//! device's Secure Enclave can unwrap — in a file per label under
//! `~/Library/Application Support/tpm_sign/enclave/` (or `$TPM_SIGN_ENCLAVE_DIR`).
//!
//! Why not Security.framework keychain items: a Secure Enclave key can only
//! persist in the data-protection keychain, which requires keychain-access
//! entitlements that an ad-hoc signed command-line tool cannot have. The
//! CryptoKit blob needs no entitlements and no Apple developer account.
//!
//! Deleting the blob file destroys the key for good: nothing else refers to
//! it. Copying the file to another Mac is useless — its enclave cannot
//! unwrap it.
//!
//! See docs/SECURE_ENCLAVE.md for the build and test procedure.

use std::fs;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;

use crate::enclave_blob::{self, MAX_BLOB};
use crate::{normalize_low_s, HardwareSigner, PublicKey, Signature, SignerError};

// Status codes of the Swift shim.
/// What a key signs when its file is opened (#389). CryptoKit reads a restored
/// key's public key from the clear part of the file and asks the enclave
/// nothing, so a file whose public key was exchanged is restored as a key
/// that reports a public key it cannot sign for. So the key signs these 32
/// bytes, and the signature must verify under the public key the file holds.
/// On the device this was run on, the enclave refuses to sign with such a
/// file at all; the verification stands behind that. The signature goes
/// nowhere.
const PROBE: &[u8; 32] = b"agent-keys key file probe (#389)";

/// The refusal of a key file the enclave will not sign the probe with.
fn does_not_sign(path: &std::path::Path, why: SignerError) -> SignerError {
    SignerError::Key(format!(
        "{}: the enclave does not sign with the key in this file ({why}): the Mac is locked, or the file was altered, \
         was copied from another Mac, or was left by a reset. See docs/SECURE_ENCLAVE.md, troubleshooting",
        path.display()
    ))
}

const OK: i32 = 0;
const NOT_AVAILABLE: i32 = 1;
const BAD_KEY: i32 = 2;

const MSG_CAP: usize = 512;

extern "C" {
    fn tpmse_create(
        blob: *mut u8,
        blob_cap: usize,
        blob_len: *mut usize,
        public: *mut u8,
        msg: *mut u8,
        msg_cap: usize,
    ) -> i32;
    fn tpmse_public(blob: *const u8, blob_len: usize, public: *mut u8, msg: *mut u8, msg_cap: usize) -> i32;
    fn tpmse_sign(
        blob: *const u8,
        blob_len: usize,
        digest: *const u8,
        rs: *mut u8,
        msg: *mut u8,
        msg_cap: usize,
    ) -> i32;
}

#[cfg(feature = "seal")]
extern "C" {
    #[allow(clippy::too_many_arguments)]
    fn tpmse_seal(
        plain: *const u8,
        plain_len: usize,
        blob: *mut u8,
        blob_cap: usize,
        blob_len: *mut usize,
        kem_blob: *mut u8,
        kem_blob_cap: usize,
        kem_blob_len: *mut usize,
        enc: *mut u8,
        enc_cap: usize,
        enc_len: *mut usize,
        kem_enc: *mut u8,
        kem_enc_cap: usize,
        kem_enc_len: *mut usize,
        sealed: *mut u8,
        sealed_cap: usize,
        sealed_len: *mut usize,
        msg: *mut u8,
        msg_cap: usize,
    ) -> i32;
    #[allow(clippy::too_many_arguments)]
    fn tpmse_unseal2(
        blob: *const u8,
        blob_len: usize,
        kem_blob: *const u8,
        kem_blob_len: usize,
        enc: *const u8,
        enc_len: usize,
        kem_enc: *const u8,
        kem_enc_len: usize,
        sealed: *const u8,
        sealed_len: usize,
        plain: *mut u8,
        plain_cap: usize,
        plain_len: *mut usize,
        msg: *mut u8,
        msg_cap: usize,
    ) -> i32;
    #[allow(clippy::too_many_arguments)]
    fn tpmse_unseal(
        blob: *const u8,
        blob_len: usize,
        enc: *const u8,
        enc_len: usize,
        sealed: *const u8,
        sealed_len: usize,
        plain: *mut u8,
        plain_cap: usize,
        plain_len: *mut usize,
        msg: *mut u8,
        msg_cap: usize,
    ) -> i32;
}

/// The largest secret sealed here: a seed is 32 bytes.
#[cfg(feature = "seal")]
pub const MAX_SECRET: usize = 256;

/// Seals `secret` to this device's Secure Enclave (the hybrid experiment,
/// docs/POST_QUANTUM.md): the enclave makes a P-256 key-agreement key and an
/// ML-KEM-768 key, and the secret is encrypted so that opening it needs both
/// (HPKE in its PSK mode: P-256, HKDF-SHA256, AES-256-GCM, the pre-shared key
/// encapsulated by ML-KEM-768). A break of P-256 alone does not open a copy
/// of the file. Needs macOS 26. The answer is the file to keep
/// (`crate::sealed`, version 2); only this device's enclave opens it, and the
/// secret is then in the caller's memory.
#[cfg(feature = "seal")]
pub fn seal(secret: &[u8]) -> Result<Vec<u8>, SignerError> {
    if secret.is_empty() || secret.len() > MAX_SECRET {
        return Err(SignerError::Key(format!("a secret of {} bytes: 1 to {MAX_SECRET} are sealed", secret.len())));
    }
    let (mut blob, mut kem_blob) = (vec![0u8; MAX_BLOB], vec![0u8; MAX_BLOB]);
    let (mut enc, mut kem_enc, mut sealed) = (vec![0u8; 256], vec![0u8; 2048], vec![0u8; 512]);
    let (mut blob_len, mut kem_blob_len, mut enc_len, mut kem_enc_len, mut sealed_len) = (0usize, 0usize, 0usize, 0usize, 0usize);
    let mut msg = [0u8; MSG_CAP];
    // SAFETY: every pointer is valid for the capacity passed with it.
    let code = unsafe {
        tpmse_seal(
            secret.as_ptr(),
            secret.len(),
            blob.as_mut_ptr(),
            blob.len(),
            &mut blob_len,
            kem_blob.as_mut_ptr(),
            kem_blob.len(),
            &mut kem_blob_len,
            enc.as_mut_ptr(),
            enc.len(),
            &mut enc_len,
            kem_enc.as_mut_ptr(),
            kem_enc.len(),
            &mut kem_enc_len,
            sealed.as_mut_ptr(),
            sealed.len(),
            &mut sealed_len,
            msg.as_mut_ptr(),
            MSG_CAP,
        )
    };
    check(code, &msg)?;
    blob.truncate(blob_len);
    kem_blob.truncate(kem_blob_len);
    enc.truncate(enc_len);
    kem_enc.truncate(kem_enc_len);
    sealed.truncate(sealed_len);
    // as for a signing key: a system that writes another form of key is noticed now (#78)
    let unknown = |why: String| {
        SignerError::Backend(format!("the enclave returned a key in a form this build does not know ({why}); nothing was sealed: update agent-signer"))
    };
    enclave_blob::check(&blob).map_err(unknown)?;
    enclave_blob::check_mlkem768(&kem_blob).map_err(unknown)?;
    crate::sealed::encode(&blob, &kem_blob, &enc, &kem_enc, &sealed)
        .ok_or_else(|| SignerError::Backend("the sealed secret does not fit its file".into()))
}

/// Opens a file `seal` made, or a file of version 1 sealed before
/// 2026-12-13 to the P-256 key alone. The file and the key blobs in it are
/// checked before anything reaches the enclave. The secret comes back in a
/// buffer that is wiped when it is dropped.
#[cfg(feature = "seal")]
pub fn unseal(file: &[u8]) -> Result<zeroize::Zeroizing<Vec<u8>>, SignerError> {
    let parts = crate::sealed::parts(file).map_err(|why| SignerError::Key(format!("this is not a sealed secret: {why}")))?;
    enclave_blob::check(parts.blob).map_err(|why| SignerError::Key(format!("the sealed secret's key is not a Secure Enclave key: {why}")))?;
    let mut plain = zeroize::Zeroizing::new(vec![0u8; MAX_SECRET]);
    let mut plain_len = 0usize;
    let mut msg = [0u8; MSG_CAP];
    if let Some(kem) = &parts.kem {
        enclave_blob::check_mlkem768(kem.blob)
            .map_err(|why| SignerError::Key(format!("the sealed secret's ML-KEM key is not a Secure Enclave key: {why}")))?;
        // SAFETY: every pointer is valid for the length or capacity passed with it.
        let code = unsafe {
            tpmse_unseal2(
                parts.blob.as_ptr(),
                parts.blob.len(),
                kem.blob.as_ptr(),
                kem.blob.len(),
                parts.encapsulated.as_ptr(),
                parts.encapsulated.len(),
                kem.encapsulated.as_ptr(),
                kem.encapsulated.len(),
                parts.ciphertext.as_ptr(),
                parts.ciphertext.len(),
                plain.as_mut_ptr(),
                plain.len(),
                &mut plain_len,
                msg.as_mut_ptr(),
                MSG_CAP,
            )
        };
        check(code, &msg)?;
        plain.truncate(plain_len);
        return Ok(plain);
    }
    // SAFETY: every pointer is valid for the length or capacity passed with it.
    let code = unsafe {
        tpmse_unseal(
            parts.blob.as_ptr(),
            parts.blob.len(),
            parts.encapsulated.as_ptr(),
            parts.encapsulated.len(),
            parts.ciphertext.as_ptr(),
            parts.ciphertext.len(),
            plain.as_mut_ptr(),
            plain.len(),
            &mut plain_len,
            msg.as_mut_ptr(),
            MSG_CAP,
        )
    };
    check(code, &msg)?;
    // truncating keeps the same allocation, which is wiped on drop with its whole capacity
    plain.truncate(plain_len);
    Ok(plain)
}

#[cfg(feature = "mldsa65")]
extern "C" {
    fn tpmse_mldsa_create(blob: *mut u8, blob_cap: usize, blob_len: *mut usize, public: *mut u8, msg: *mut u8, msg_cap: usize) -> i32;
    fn tpmse_mldsa_public(blob: *const u8, blob_len: usize, public: *mut u8, msg: *mut u8, msg_cap: usize) -> i32;
    fn tpmse_mldsa_sign(blob: *const u8, blob_len: usize, message: *const u8, sig: *mut u8, msg: *mut u8, msg_cap: usize) -> i32;
    fn tpmse_mldsa_verify(public: *const u8, message: *const u8, sig: *const u8, msg: *mut u8, msg_cap: usize) -> i32;
}

/// The bytes of an ML-DSA-65 signature (FIPS 204).
#[cfg(feature = "mldsa65")]
pub const MLDSA65_SIGNATURE_BYTES: usize = 3309;

/// An ML-DSA-65 key the Secure Enclave makes and holds (the hybrid
/// experiment, docs/POST_QUANTUM.md): the owner's second key. Kept as the
/// P-256 key is, a CryptoKit blob only this device's enclave can use, in a
/// file per label (`<label>.mldsa65`) beside the P-256 keys. CryptoKit has
/// it from macOS 26. It signs a 32-byte message as pure ML-DSA with an empty
/// context, the form the experiment's on-chain check verifies.
#[cfg(feature = "mldsa65")]
pub struct MlDsa65Key {
    path: PathBuf,
    blob: Vec<u8>,
    public: Vec<u8>,
}

#[cfg(feature = "mldsa65")]
impl MlDsa65Key {
    /// Generate a new ML-DSA-65 key inside the enclave under `label`.
    /// Refuses to replace an existing key with that label.
    pub fn create(label: &str) -> Result<Self, SignerError> {
        let path = labelled_path(label, "mldsa65")?;
        if path.exists() {
            return Err(SignerError::Key(format!("an ML-DSA-65 key labelled {label} already exists ({})", path.display())));
        }
        let mut blob = vec![0u8; MAX_BLOB];
        let mut len = 0usize;
        let mut public = vec![0u8; enclave_blob::MLDSA65_PUBLIC_KEY_BYTES];
        let mut msg = [0u8; MSG_CAP];
        // SAFETY: every pointer is valid for the capacity passed with it, and `public` for 1952 bytes.
        let code = unsafe { tpmse_mldsa_create(blob.as_mut_ptr(), blob.len(), &mut len, public.as_mut_ptr(), msg.as_mut_ptr(), MSG_CAP) };
        check(code, &msg)?;
        blob.truncate(len);
        // as for a P-256 key: a system that writes another form is noticed now (#78)
        let stored = enclave_blob::check_mldsa65(&blob).map_err(|why| {
            SignerError::Backend(format!("the enclave returned an ML-DSA-65 key in a form this build does not know ({why}); nothing was stored"))
        })?;
        if stored != public {
            return Err(SignerError::Backend("the enclave's key file holds another public key than the key it made; nothing was stored".into()));
        }
        let dir = path.parent().expect("key path has a directory");
        fs::create_dir_all(dir).map_err(|e| io(dir, e))?;
        let mut file = fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path).map_err(|e| io(&path, e))?;
        file.write_all(&blob).map_err(|e| io(&path, e))?;
        Ok(Self { path, blob, public })
    }

    /// Open the ML-DSA-65 key labelled `label`. The file is checked before
    /// it reaches CryptoKit, and the key signs a probe that must verify under
    /// the public key the file holds (#389).
    pub fn open(label: &str) -> Result<Self, SignerError> {
        let path = labelled_path(label, "mldsa65")?;
        let blob = fs::read(&path).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => SignerError::Key(format!("no ML-DSA-65 key labelled {label} ({})", path.display())),
            _ => io(&path, e),
        })?;
        enclave_blob::check_mldsa65(&blob).map_err(|why| {
            SignerError::Key(format!("{}: not an ML-DSA-65 key file ({why}): it is damaged or was altered", path.display()))
        })?;
        let mut public = vec![0u8; enclave_blob::MLDSA65_PUBLIC_KEY_BYTES];
        let mut msg = [0u8; MSG_CAP];
        // SAFETY: `blob` is valid for its length; `public` for 1952 bytes.
        let code = unsafe { tpmse_mldsa_public(blob.as_ptr(), blob.len(), public.as_mut_ptr(), msg.as_mut_ptr(), MSG_CAP) };
        check(code, &msg)?;
        // CryptoKit reads `public` from the file's clear part: comparing it with the file tells nothing
        let key = Self { path, blob, public };
        let signature = key.sign(PROBE).map_err(|why| does_not_sign(&key.path, why))?;
        let mut msg = [0u8; MSG_CAP];
        // SAFETY: `public` is valid for 1952 bytes, `PROBE` for 32, `signature` for 3309.
        let code = unsafe { tpmse_mldsa_verify(key.public.as_ptr(), PROBE.as_ptr(), signature.as_ptr(), msg.as_mut_ptr(), MSG_CAP) };
        if code == BAD_KEY {
            return Err(SignerError::Key(format!(
                "{}: the public key in the file is not the key the enclave signs with: the file was altered",
                key.path.display()
            )));
        }
        check(code, &msg)?;
        Ok(key)
    }

    /// The public key: 1952 bytes.
    pub fn public_key(&self) -> &[u8] {
        &self.public
    }

    /// The signature of a 32-byte message: 3309 bytes.
    pub fn sign(&self, message: &[u8; 32]) -> Result<Vec<u8>, SignerError> {
        let mut signature = vec![0u8; MLDSA65_SIGNATURE_BYTES];
        let mut msg = [0u8; MSG_CAP];
        // SAFETY: `blob` is valid for its length, `message` for 32 bytes, `signature` for 3309.
        let code = unsafe {
            tpmse_mldsa_sign(self.blob.as_ptr(), self.blob.len(), message.as_ptr(), signature.as_mut_ptr(), msg.as_mut_ptr(), MSG_CAP)
        };
        check(code, &msg)?;
        Ok(signature)
    }

    /// Destroy the key: its blob is the only handle to it.
    pub fn delete(self) -> Result<(), SignerError> {
        fs::remove_file(&self.path).map_err(|e| io(&self.path, e))
    }
}

/// Turn a shim status and its message into a `SignerError`.
fn check(code: i32, msg: &[u8; MSG_CAP]) -> Result<(), SignerError> {
    if code == OK {
        return Ok(());
    }
    let end = msg.iter().position(|&b| b == 0).unwrap_or(MSG_CAP);
    let text = String::from_utf8_lossy(&msg[..end]).into_owned();
    Err(match code {
        NOT_AVAILABLE => SignerError::Backend(text),
        BAD_KEY => SignerError::Key(text),
        _ => SignerError::Sign(text),
    })
}

pub struct SecureEnclaveSigner {
    path: PathBuf,
    blob: Vec<u8>,
    public: PublicKey,
}

fn key_dir() -> Result<PathBuf, SignerError> {
    if let Some(dir) = std::env::var_os("TPM_SIGN_ENCLAVE_DIR") {
        return Ok(PathBuf::from(dir));
    }
    let home = std::env::var_os("HOME").ok_or_else(|| SignerError::Backend("HOME is not set".into()))?;
    Ok(PathBuf::from(home).join("Library/Application Support/tpm_sign/enclave"))
}

fn key_path(label: &str) -> Result<PathBuf, SignerError> {
    labelled_path(label, "se")
}

fn labelled_path(label: &str, extension: &str) -> Result<PathBuf, SignerError> {
    let valid = !label.is_empty()
        && label.len() <= 64
        && label.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        && !label.starts_with('.');
    if !valid {
        return Err(SignerError::Key(format!("label {label:?}: use 1-64 of [A-Za-z0-9._-], not starting with '.'")));
    }
    Ok(key_dir()?.join(format!("{label}.{extension}")))
}

fn io(path: &std::path::Path, e: std::io::Error) -> SignerError {
    SignerError::Backend(format!("{}: {e}", path.display()))
}

impl SecureEnclaveSigner {
    /// Generate a new P-256 key inside the enclave under `label`. Refuses to
    /// replace an existing key with that label.
    pub fn create(label: &str) -> Result<Self, SignerError> {
        let path = key_path(label)?;
        if path.exists() {
            return Err(SignerError::Key(format!("a key labelled {label} already exists ({})", path.display())));
        }
        let mut blob = vec![0u8; MAX_BLOB];
        let mut len = 0usize;
        let mut public = [0u8; 64];
        let mut msg = [0u8; MSG_CAP];
        // SAFETY: every pointer is valid for the capacity passed with it.
        let code = unsafe {
            tpmse_create(blob.as_mut_ptr(), blob.len(), &mut len, public.as_mut_ptr(), msg.as_mut_ptr(), MSG_CAP)
        };
        check(code, &msg)?;
        blob.truncate(len);
        // A system that writes another form of key file is noticed now, and
        // not when the key, by then enrolled somewhere, is needed (#78).
        enclave_blob::check(&blob).map_err(|why| {
            SignerError::Backend(format!("the enclave returned a key in a form this build does not know ({why}); nothing was stored: update agent-signer"))
        })?;

        let dir = path.parent().expect("key path has a directory");
        fs::create_dir_all(dir).map_err(|e| io(dir, e))?;
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
            .map_err(|e| io(&path, e))?;
        file.write_all(&blob).map_err(|e| io(&path, e))?;

        Ok(Self { path, blob, public: split(&public) })
    }

    /// Open the enclave key stored under `label`. The file is checked before
    /// it reaches CryptoKit, and the key signs a probe that must verify under
    /// the public key the file holds (#389).
    pub fn open(label: &str) -> Result<Self, SignerError> {
        let path = key_path(label)?;
        let blob = fs::read(&path).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => SignerError::Key(format!("no Secure Enclave key labelled {label} ({})", path.display())),
            _ => io(&path, e),
        })?;
        // A damaged file never reaches CryptoKit: damage in the stored public
        // key ends the process there with a fatal error and no message (#78).
        enclave_blob::check(&blob).map_err(|why| {
            SignerError::Key(format!(
                "{}: not a Secure Enclave key file ({why}): it is damaged or was altered. See docs/SECURE_ENCLAVE.md, troubleshooting",
                path.display()
            ))
        })?;
        let mut public = [0u8; 64];
        let mut msg = [0u8; MSG_CAP];
        // SAFETY: `blob` is valid for its length; the outputs for theirs.
        let code = unsafe { tpmse_public(blob.as_ptr(), blob.len(), public.as_mut_ptr(), msg.as_mut_ptr(), MSG_CAP) };
        check(code, &msg)?;
        let key = Self { path, blob, public: split(&public) };
        let signature = key.sign_digest(PROBE).map_err(|why| does_not_sign(&key.path, why))?;
        if !crate::verify_p256(PROBE, &signature, &key.public) {
            return Err(SignerError::Key(format!(
                "{}: the public key in the file is not the key the enclave signs with: the file was altered. See docs/SECURE_ENCLAVE.md, troubleshooting",
                key.path.display()
            )));
        }
        Ok(key)
    }

    /// Destroy the key: its blob is the only handle to it.
    pub fn delete(self) -> Result<(), SignerError> {
        fs::remove_file(&self.path).map_err(|e| io(&self.path, e))
    }

    /// The public key the file under `label` holds, read from the file alone:
    /// the enclave is not asked and nothing is signed. For removing a key
    /// file (`key evict`), whose target is the file, also one the enclave no
    /// longer signs with: altered, copied from another Mac, left by a reset.
    /// Not a key to sign with or to enroll: `open` gives that.
    pub fn stored_public_key(label: &str) -> Result<PublicKey, SignerError> {
        let path = key_path(label)?;
        let blob = fs::read(&path).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => SignerError::Key(format!("no Secure Enclave key labelled {label} ({})", path.display())),
            _ => io(&path, e),
        })?;
        enclave_blob::check(&blob).map_err(|why| {
            SignerError::Key(format!("{}: not a Secure Enclave key file ({why}): it is damaged or was altered", path.display()))
        })
    }

    /// Where the key file under `label` is, whether or not it exists.
    pub fn key_file(label: &str) -> Result<PathBuf, SignerError> {
        key_path(label)
    }

    /// Remove the key file under `label`, without opening the key.
    pub fn remove(label: &str) -> Result<(), SignerError> {
        let path = key_path(label)?;
        fs::remove_file(&path).map_err(|e| io(&path, e))
    }
}

fn split(xy: &[u8; 64]) -> PublicKey {
    let mut pk = PublicKey { x: [0; 32], y: [0; 32] };
    pk.x.copy_from_slice(&xy[..32]);
    pk.y.copy_from_slice(&xy[32..]);
    pk
}

impl HardwareSigner for SecureEnclaveSigner {
    fn public_key(&self) -> Result<PublicKey, SignerError> {
        Ok(self.public)
    }

    fn sign_digest(&self, digest: &[u8; 32]) -> Result<Signature, SignerError> {
        let mut rs = [0u8; 64];
        let mut msg = [0u8; MSG_CAP];
        // SAFETY: `blob` and `digest` are valid for their lengths, `rs` for 64 bytes.
        let code = unsafe {
            tpmse_sign(self.blob.as_ptr(), self.blob.len(), digest.as_ptr(), rs.as_mut_ptr(), msg.as_mut_ptr(), MSG_CAP)
        };
        check(code, &msg)?;
        let mut sig = Signature { r: [0; 32], s: [0; 32] };
        sig.r.copy_from_slice(&rs[..32]);
        sig.s.copy_from_slice(&rs[32..]);
        Ok(normalize_low_s(sig))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::verify_p256;

    /// Run: `cargo test -p hw-signer --features secure-enclave -- --ignored`
    #[test]
    #[ignore = "requires an Apple Secure Enclave"]
    fn enclave_key_signs_and_verifies() {
        let label = format!("tpm_sign-test-{}", std::process::id());
        let signer = SecureEnclaveSigner::create(&label).unwrap();
        let pk = signer.public_key().unwrap();

        // a digest is signed as is: the signature verifies over these bytes
        let digest = [0x42u8; 32];
        let sig = signer.sign_digest(&digest).unwrap();
        assert!(verify_p256(&digest, &sig, &pk));
        let mut tampered = digest;
        tampered[0] ^= 1;
        assert!(!verify_p256(&tampered, &sig, &pk));

        // the stored blob reopens the same enclave key, which still signs
        let reopened = SecureEnclaveSigner::open(&label).unwrap();
        assert_eq!(reopened.public_key().unwrap(), pk);
        assert!(verify_p256(&digest, &reopened.sign_digest(&digest).unwrap(), &pk));

        // a second key under the same label is refused
        assert!(matches!(SecureEnclaveSigner::create(&label), Err(SignerError::Key(_))));

        reopened.delete().unwrap();
        assert!(matches!(SecureEnclaveSigner::open(&label), Err(SignerError::Key(_))));
    }

    /// Run: `cargo test -p hw-signer --features secure-enclave,mldsa65 -- --ignored`
    /// Ordinary use only: a key is made, reopened from the file as written,
    /// used, and deleted.
    #[cfg(feature = "mldsa65")]
    #[test]
    #[ignore = "requires an Apple Secure Enclave and macOS 26"]
    fn an_ml_dsa_key_in_the_enclave_signs_and_reopens() {
        let label = format!("tpm_sign-mldsa-test-{}", std::process::id());
        let key = MlDsa65Key::create(&label).unwrap();
        assert_eq!(key.public_key().len(), 1952);
        let message = [0x42u8; 32];
        let first = key.sign(&message).unwrap();
        assert_eq!(first.len(), MLDSA65_SIGNATURE_BYTES);
        // the reopened key is the same key, and signs
        let reopened = MlDsa65Key::open(&label).unwrap();
        assert_eq!(reopened.public_key(), key.public_key());
        assert_eq!(reopened.sign(&message).unwrap().len(), MLDSA65_SIGNATURE_BYTES);
        // a second key under the same label is refused
        assert!(matches!(MlDsa65Key::create(&label), Err(SignerError::Key(_))));
        // a P-256 key's label is not an ML-DSA-65 key's
        assert!(matches!(MlDsa65Key::open(&format!("{label}-none")), Err(SignerError::Key(_))));
        reopened.delete().unwrap();
        assert!(matches!(MlDsa65Key::open(&label), Err(SignerError::Key(_))));
    }

    /// Run: `cargo test -p hw-signer --features secure-enclave,seal -- --ignored`
    /// Ordinary use only: a key is made, what it sealed is opened as it came,
    /// and no file is changed before it goes back to the enclave.
    #[cfg(feature = "seal")]
    #[test]
    #[ignore = "requires an Apple Secure Enclave"]
    fn a_secret_sealed_to_the_enclave_opens_as_it_was() {
        let secret = [0x5eu8; 32];
        let file = seal(&secret).unwrap();
        // the secret is not in the file in the clear
        assert!(!file.windows(8).any(|w| w == &secret[..8]));
        assert_eq!(unseal(&file).unwrap().as_slice(), secret);
        // a second sealing of the same secret is another key and another file
        let again = seal(&secret).unwrap();
        assert_ne!(again, file);
        assert_eq!(unseal(&again).unwrap().as_slice(), secret);
        // what is not a sealed secret never reaches the enclave
        assert!(matches!(unseal(b"not a sealed secret"), Err(SignerError::Key(_))));
        assert!(matches!(seal(&[]), Err(SignerError::Key(_))));
    }
}
