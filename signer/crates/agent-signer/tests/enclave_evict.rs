//! `key evict --enclave` removes a key file that no longer opens (#389): its
//! target is the file. No enclave is involved: a file that is not a key file
//! is refused by the file parser before CryptoKit, and the command opens no
//! key, so this runs on a machine without a Secure Enclave.
#![cfg(all(feature = "secure-enclave", target_os = "macos"))]

use std::process::Command;

/// `agent-signer key evict --enclave <label> [--yes]` over the key directory `dir`.
fn evict(dir: &std::path::Path, label: &str, yes: bool) -> (bool, String) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_agent-signer"));
    cmd.args(["key", "evict", "--enclave", label]).env("TPM_SIGN_ENCLAVE_DIR", dir);
    if yes {
        cmd.arg("--yes");
    }
    let out = cmd.output().expect("run agent-signer");
    (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

#[test]
fn a_key_file_that_does_not_open_is_evicted_with_yes_and_kept_without() {
    let dir = std::env::temp_dir().join(format!("agent-keys-evict-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("broken.se");
    std::fs::write(&file, b"not a Secure Enclave key file").unwrap();

    // without --yes: the file is named, nothing is removed
    let (ok, said) = evict(&dir, "broken", false);
    assert!(ok, "{said}");
    assert!(said.contains(file.to_str().unwrap()) && said.contains("it gives no public key"), "{said}");
    assert!(said.contains("nothing was removed"), "{said}");
    assert!(file.exists());

    // with --yes: removed, though it never opened
    let (ok, said) = evict(&dir, "broken", true);
    assert!(ok && said.contains("deleted broken"), "{said}");
    assert!(!file.exists());

    // a label with no file: an error, with or without --yes
    for yes in [false, true] {
        let (ok, said) = evict(&dir, "broken", yes);
        assert!(!ok && said.contains("no Secure Enclave key labelled broken"), "{said}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
