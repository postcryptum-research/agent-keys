//! A Secure Enclave key file against the key the enclave signs with (#389):
//! a file whose public key is another key's, the wrapped key left as the
//! enclave wrote it, is refused on open. CryptoKit reads a restored key's
//! public key from the file, so only asking the key to sign tells the two
//! apart. On the device these were run on (2026-12-09), the enclave refuses
//! to sign with such a file; were it to sign, the signature would not verify
//! under the file's public key. Either way the probe refuses the file.
//!
//! These need the device, and they have the enclave open and sign with an
//! altered key file, so they run only by name and with
//! `AGENT_KEYS_ALTERED_KEY_FILE=1` (docs/SECURE_ENCLAVE.md, step 6):
//!
//! `AGENT_KEYS_ALTERED_KEY_FILE=1 cargo test -p hw-signer --features secure-enclave,mldsa65 --test secure_enclave -- --ignored --test-threads 1`
#![cfg(all(feature = "secure-enclave", target_os = "macos"))]

use hw_signer::secure_enclave::SecureEnclaveSigner;
use hw_signer::{HardwareSigner, SignerError};

/// Whether the altered-file tests were asked for; says so when they were not.
fn asked_for() -> bool {
    let asked = std::env::var_os("AGENT_KEYS_ALTERED_KEY_FILE").is_some();
    if !asked {
        eprintln!("not run: the enclave would open and sign with an altered key file; set AGENT_KEYS_ALTERED_KEY_FILE=1 to run it");
    }
    asked
}

/// A directory of its own for the test's keys, named to the backend.
fn key_dir(test: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("agent-keys-389-{test}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // run with --test-threads 1: the key directory is the process's
    std::env::set_var("TPM_SIGN_ENCLAVE_DIR", &dir);
    dir
}

/// Whether `why` is the probe's refusal: the enclave did not sign with the
/// file, or signed and the signature did not verify under the file's key.
fn refused_by_the_probe(why: &str) -> bool {
    why.contains("the enclave does not sign with the key in this file") || why.contains("is not the key the enclave signs with")
}

/// `file` with its one occurrence of `own` replaced by `other`.
fn with_another_public_key(file: &[u8], own: &[u8], other: &[u8]) -> Vec<u8> {
    let at: Vec<usize> = file.windows(own.len()).enumerate().filter(|(_, w)| *w == own).map(|(i, _)| i).collect();
    assert_eq!(at.len(), 1, "the key's public key appears once in its file");
    let mut altered = file.to_vec();
    altered[at[0]..at[0] + own.len()].copy_from_slice(other);
    altered
}

/// What `key evict` does: the file's key is read and the file removed, with
/// no key opened. A key file as the enclave wrote it; ordinary use.
#[test]
#[ignore = "requires an Apple Secure Enclave"]
fn a_key_file_is_read_and_removed_without_opening_the_key() {
    let dir = key_dir("evict");
    let key = SecureEnclaveSigner::create("e").unwrap();
    assert_eq!(SecureEnclaveSigner::stored_public_key("e").unwrap(), key.public_key().unwrap());
    SecureEnclaveSigner::remove("e").unwrap();
    assert!(matches!(SecureEnclaveSigner::open("e"), Err(SignerError::Key(_))));
    assert!(matches!(SecureEnclaveSigner::stored_public_key("e"), Err(SignerError::Key(_))));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
#[ignore = "requires an Apple Secure Enclave and AGENT_KEYS_ALTERED_KEY_FILE=1"]
fn a_p256_key_file_with_another_public_point_is_refused() {
    if !asked_for() {
        return;
    }
    let dir = key_dir("p256");
    let a = SecureEnclaveSigner::create("a").unwrap();
    let b = SecureEnclaveSigner::create("b").unwrap();
    let (pa, pb) = (a.public_key().unwrap(), b.public_key().unwrap());
    let point = |p: &hw_signer::PublicKey| [p.x, p.y].concat();

    // a's file with b's point in place of its own: the wrapped key is a's
    let altered = with_another_public_key(&std::fs::read(dir.join("a.se")).unwrap(), &point(&pa), &point(&pb));
    std::fs::write(dir.join("c.se"), altered).unwrap();
    match SecureEnclaveSigner::open("c") {
        Err(SignerError::Key(why)) => assert!(refused_by_the_probe(&why), "{why}"),
        Err(other) => panic!("refused for another reason: {other}"),
        Ok(opened) => panic!("opened with the public key {:?}", opened.public_key().unwrap()),
    }

    // `key evict` reads the file and removes it without opening the key: the altered file shows
    // the key it holds and goes
    assert_eq!(SecureEnclaveSigner::stored_public_key("c").unwrap(), pb);
    SecureEnclaveSigner::remove("c").unwrap();
    assert!(!dir.join("c.se").exists());

    // the files as the enclave wrote them still open
    assert_eq!(SecureEnclaveSigner::open("a").unwrap().public_key().unwrap(), pa);
    assert_eq!(SecureEnclaveSigner::open("b").unwrap().public_key().unwrap(), pb);
    a.delete().unwrap();
    b.delete().unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
}

#[cfg(feature = "mldsa65")]
#[test]
#[ignore = "requires an Apple Secure Enclave, macOS 26 and AGENT_KEYS_ALTERED_KEY_FILE=1"]
fn an_ml_dsa_key_file_with_another_public_key_is_refused() {
    use hw_signer::secure_enclave::MlDsa65Key;
    if !asked_for() {
        return;
    }
    let dir = key_dir("mldsa65");
    let a = MlDsa65Key::create("a").unwrap();
    let b = MlDsa65Key::create("b").unwrap();
    let (pa, pb) = (a.public_key().to_vec(), b.public_key().to_vec());

    let altered = with_another_public_key(&std::fs::read(dir.join("a.mldsa65")).unwrap(), &pa, &pb);
    std::fs::write(dir.join("c.mldsa65"), altered).unwrap();
    match MlDsa65Key::open("c") {
        Err(SignerError::Key(why)) => assert!(refused_by_the_probe(&why), "{why}"),
        Err(other) => panic!("refused for another reason: {other}"),
        Ok(_) => panic!("opened with another key's public key"),
    }

    assert_eq!(MlDsa65Key::open("a").unwrap().public_key(), &pa[..]);
    assert_eq!(MlDsa65Key::open("b").unwrap().public_key(), &pb[..]);
    a.delete().unwrap();
    b.delete().unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
}
