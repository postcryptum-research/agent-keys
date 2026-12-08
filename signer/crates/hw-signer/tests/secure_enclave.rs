//! The P-256 key file against the enclave's answer (#389): a file whose
//! public point is another valid point of the curve, the wrapped key left as
//! the enclave wrote it, is refused on open.
//!
//! It needs the device, and it presents the enclave with an altered key file,
//! so it runs only by name and with `AGENT_KEYS_ALTERED_KEY_FILE=1`
//! (docs/SECURE_ENCLAVE.md, step 6):
//!
//! `AGENT_KEYS_ALTERED_KEY_FILE=1 cargo test -p hw-signer --features secure-enclave --test secure_enclave -- --ignored`
#![cfg(all(feature = "secure-enclave", target_os = "macos"))]

use hw_signer::secure_enclave::SecureEnclaveSigner;
use hw_signer::{HardwareSigner, SignerError};

#[test]
#[ignore = "requires an Apple Secure Enclave and AGENT_KEYS_ALTERED_KEY_FILE=1"]
fn a_key_file_with_another_public_point_is_refused() {
    if std::env::var_os("AGENT_KEYS_ALTERED_KEY_FILE").is_none() {
        eprintln!("not run: it presents the enclave with an altered key file; set AGENT_KEYS_ALTERED_KEY_FILE=1 to run it");
        return;
    }
    let dir = std::env::temp_dir().join(format!("agent-keys-389-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // the only test of this binary: the key directory is set before any key is made
    std::env::set_var("TPM_SIGN_ENCLAVE_DIR", &dir);

    let a = SecureEnclaveSigner::create("a").unwrap();
    let b = SecureEnclaveSigner::create("b").unwrap();
    let (pa, pb) = (a.public_key().unwrap(), b.public_key().unwrap());
    let point = |p: &hw_signer::PublicKey| [p.x, p.y].concat();

    // a's file with b's point in place of its own: the wrapped key is a's
    let mut blob = std::fs::read(dir.join("a.se")).unwrap();
    let at: Vec<usize> = blob.windows(64).enumerate().filter(|(_, w)| *w == point(&pa).as_slice()).map(|(i, _)| i).collect();
    assert_eq!(at.len(), 1, "a's point appears once in its file");
    blob[at[0]..at[0] + 64].copy_from_slice(&point(&pb));
    std::fs::write(dir.join("c.se"), &blob).unwrap();

    match SecureEnclaveSigner::open("c") {
        Err(SignerError::Key(why)) => assert!(why.contains("another public key than the enclave reads"), "{why}"),
        Err(other) => panic!("refused for another reason: {other}"),
        Ok(opened) => panic!("opened with the public key {:?}", opened.public_key().unwrap()),
    }

    // the file as the enclave wrote it still opens
    assert_eq!(SecureEnclaveSigner::open("a").unwrap().public_key().unwrap(), pa);
    a.delete().unwrap();
    b.delete().unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
}
