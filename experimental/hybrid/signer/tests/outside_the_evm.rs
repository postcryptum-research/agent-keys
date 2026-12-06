//! A key and a signature of this signer, kept as files the EVM tests read
//! (`test/vectors/leansphincs/`, `test/LeanSphincs.t.sol`): the check on
//! chain accepts them, and the tests' own signer makes the same bytes. This
//! test holds the files to the signer. `LEANSPHINCS_WRITE=1 cargo test`
//! writes them again.

use leansphincs_signer::{public_key, sign, SIGNATURE_BYTES};
use sha3::{Digest, Keccak256};
use std::{fs, path::PathBuf, time::Instant};

mod common;
use common::hex;

/// The bytes 1 to 32: a seed for this test, the same in `LeanSphincs.t.sol`.
const SEED: [u8; 32] = [
    1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26,
    27, 28, 29, 30, 31, 32,
];

#[test]
fn the_files_the_evm_tests_read_are_this_signers() {
    let message = Keccak256::digest(b"a message signed outside the EVM");

    let started = Instant::now();
    let key = public_key(&SEED).unwrap();
    let key_took = started.elapsed();
    let started = Instant::now();
    let signature = sign(&SEED, &message).unwrap();
    // shown with `cargo test -- --nocapture`
    eprintln!(
        "key generation: {key_took:?}; one signature: {:?}",
        started.elapsed()
    );
    assert_eq!(signature.len(), SIGNATURE_BYTES);

    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../test/vectors/leansphincs");
    let files = [("outside.pub", hex(&key)), ("outside.sig", hex(&signature))];
    for (name, made) in &files {
        if std::env::var_os("LEANSPHINCS_WRITE").is_some() {
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join(name), format!("{made}\n")).unwrap();
        }
        let kept =
            fs::read_to_string(dir.join(name)).unwrap_or_else(|_| panic!("{name} is not there"));
        assert!(kept.trim() == made, "{name} is not what this signer makes");
    }
}
