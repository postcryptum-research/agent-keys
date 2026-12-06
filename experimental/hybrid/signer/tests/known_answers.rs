//! The signer against the specification's own test vectors
//! (`third_party/ethereum-ethlib`): the same seed gives the same key, the
//! same message the same 7740 bytes, and an input of another length is
//! refused. The vectors are another implementation's known answers.

use leansphincs_signer::{public_key, sign};
use std::{fs, path::PathBuf};

mod common;
use common::unhex;

fn cases(group: &str) -> Vec<(String, String)> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../third_party/ethereum-ethlib/tests/cryptography/sphincs")
        .join(group);
    let mut found = Vec::new();
    for entry in fs::read_dir(&dir).expect("the vectors' folder") {
        let path = entry.unwrap().path();
        if path.is_dir() {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            found.push((
                name,
                fs::read_to_string(path.join("data.yaml")).expect("data.yaml"),
            ));
        }
    }
    found.sort();
    found
}

/// The value of the line `name: '0x…'`, as bytes; `None` for `null`.
fn field(file: &str, name: &str) -> Option<Vec<u8>> {
    let line = file
        .lines()
        .map(str::trim)
        .find_map(|line| line.strip_prefix(&format!("{name}:")))
        .unwrap_or_else(|| panic!("no line {name}:"));
    let value = line.trim().trim_matches('\'');
    (value != "null").then(|| unhex(value))
}

#[test]
fn key_generation_gives_the_specifications_keys() {
    let cases = cases("key_gen");
    assert_eq!(cases.len(), 4, "the cases of key generation");
    let mut made = 0;
    for (name, file) in &cases {
        let seed = field(file, "seed").unwrap();
        match field(file, "output") {
            Some(expected) => {
                assert_eq!(public_key(&seed).unwrap().to_vec(), expected, "{name}");
                made += 1;
            }
            None => assert!(public_key(&seed).is_err(), "{name}: to refuse"),
        }
    }
    assert_eq!(made, 2, "keys compared");
}

#[test]
fn signing_gives_the_specifications_signatures() {
    let cases = cases("sign");
    assert_eq!(cases.len(), 5, "the cases of signing");
    let mut made = 0;
    for (name, file) in &cases {
        let seed = field(file, "seed").unwrap();
        let message = field(file, "message").unwrap();
        match field(file, "output") {
            Some(expected) => {
                assert!(
                    sign(&seed, &message).unwrap() == expected,
                    "{name}: not the specification's bytes"
                );
                made += 1;
            }
            None => assert!(sign(&seed, &message).is_err(), "{name}: to refuse"),
        }
    }
    assert_eq!(made, 3, "signatures compared");
}
