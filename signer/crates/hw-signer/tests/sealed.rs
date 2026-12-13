//! The container of a sealed secret (`hw_signer::sealed`): what `encode`
//! writes, `parts` reads back, a file of version 1 (sealed to the P-256 key
//! alone, before 2026-12-12) is still read, and a file that is anything else
//! is refused with its reason before any system code sees it.
#![cfg(feature = "seal")]

use hw_signer::sealed::{encode, parts, KemParts, Parts, MAX_SEALED, MLKEM768_CIPHERTEXT_BYTES, P256_ENCAPSULATED_BYTES};

/// The sizes of a real file's parts on macOS 27.2.1: the P-256 key's blob, the ML-KEM-768
/// key's blob, HPKE's encapsulated key, ML-KEM's ciphertext, and a 32-byte seed sealed.
fn sample() -> (Vec<u8>, Vec<u8>, Vec<u8>, Vec<u8>, Vec<u8>) {
    (vec![0xb1; 284], vec![0xb2; 1449], vec![0xe1; 65], vec![0xe2; 1088], vec![0xc3; 48])
}

#[test]
fn a_container_reads_back_as_its_five_parts() {
    let (blob, kem_blob, enc, kem_enc, ct) = sample();
    let file = encode(&blob, &kem_blob, &enc, &kem_enc, &ct).unwrap();
    assert_eq!(file.len(), 4 + 1 + 2 + 284 + 2 + 1449 + 2 + 65 + 2 + 1088 + 48);
    assert_eq!(
        parts(&file).unwrap(),
        Parts { blob: &blob, encapsulated: &enc, kem: Some(KemParts { blob: &kem_blob, encapsulated: &kem_enc }), ciphertext: &ct }
    );
    // a part that does not fit its two-byte length, an empty part, a file too large
    assert!(encode(&vec![0u8; 70_000], &kem_blob, &enc, &kem_enc, &ct).is_none());
    assert!(encode(&[], &kem_blob, &enc, &kem_enc, &ct).is_none());
    assert!(encode(&blob, &[], &enc, &kem_enc, &ct).is_none());
    assert!(encode(&blob, &kem_blob, &[], &kem_enc, &ct).is_none());
    assert!(encode(&blob, &kem_blob, &enc, &[], &ct).is_none());
    assert!(encode(&blob, &kem_blob, &enc, &kem_enc, &[]).is_none());
    assert!(encode(&blob, &kem_blob, &enc, &kem_enc, &vec![0u8; MAX_SEALED]).is_none());
    // the encapsulated keys at any other length than their one
    assert!(encode(&blob, &kem_blob, &enc[1..], &kem_enc, &ct).is_none());
    assert!(encode(&blob, &kem_blob, &enc, &kem_enc[1..], &ct).is_none());
}

/// The file with its encapsulated keys at the given lengths, the rest as in a real one.
fn with_lengths(version: u8, enc: usize, kem_enc: usize) -> Vec<u8> {
    let (blob, kem_blob, ct) = (vec![0xb1u8; 284], vec![0xb2u8; 1449], vec![0xc3u8; 48]);
    let mut file = b"AKSE".to_vec();
    file.push(version);
    let parts: Vec<Vec<u8>> =
        if version == 2 { vec![blob, kem_blob, vec![0xe1; enc], vec![0xe2; kem_enc]] } else { vec![blob, vec![0xe1; enc]] };
    for part in &parts {
        file.extend_from_slice(&u16::try_from(part.len()).unwrap().to_be_bytes());
        file.extend_from_slice(part);
    }
    file.extend_from_slice(&ct);
    file
}

#[test]
fn an_encapsulated_key_of_another_length_never_reaches_the_enclave() {
    assert!(parts(&with_lengths(2, P256_ENCAPSULATED_BYTES, MLKEM768_CIPHERTEXT_BYTES)).is_ok());
    assert!(parts(&with_lengths(1, P256_ENCAPSULATED_BYTES, 0)).is_ok());
    for (version, enc, kem_enc, why) in [
        (2, 64, MLKEM768_CIPHERTEXT_BYTES, "encapsulated key is 64 bytes, not the 65"),
        (2, 66, MLKEM768_CIPHERTEXT_BYTES, "encapsulated key is 66 bytes"),
        (2, P256_ENCAPSULATED_BYTES, 1087, "ML-KEM ciphertext is 1087 bytes, not the 1088"),
        (2, P256_ENCAPSULATED_BYTES, 1568, "ML-KEM ciphertext is 1568 bytes"),
        (1, 33, 0, "encapsulated key is 33 bytes"),
    ] {
        let said = parts(&with_lengths(version, enc, kem_enc)).unwrap_err();
        assert!(said.contains(why), "{said}");
    }
}

#[test]
fn a_file_of_version_1_is_still_read_without_its_ml_kem_half() {
    let (blob, enc, ct) = (vec![0xb1u8; 284], vec![0xe1u8; 65], vec![0xc3u8; 48]);
    let mut file = b"AKSE\x01".to_vec();
    for part in [&blob, &enc] {
        file.extend_from_slice(&u16::try_from(part.len()).unwrap().to_be_bytes());
        file.extend_from_slice(part);
    }
    file.extend_from_slice(&ct);
    assert_eq!(parts(&file).unwrap(), Parts { blob: &blob, encapsulated: &enc, kem: None, ciphertext: &ct });
}

#[test]
fn a_file_that_is_not_a_container_is_refused_with_its_reason() {
    let (blob, kem_blob, enc, kem_enc, ct) = sample();
    let file = encode(&blob, &kem_blob, &enc, &kem_enc, &ct).unwrap();
    let refused = |bytes: &[u8], why: &str| {
        let said = parts(bytes).unwrap_err();
        assert!(said.contains(why), "{said}");
    };
    refused(&[], "shorter than");
    refused(b"AKS", "shorter than");
    refused(b"NOPE\x02", "does not begin");
    refused(b"AKSE", "ends before its version");
    refused(b"AKSE\x03", "version 3");
    refused(b"AKSE\x00", "version 0");
    refused(b"AKSE\x02", "ends before a part's length");
    refused(b"AKSE\x02\x00", "ends before a part's length");
    refused(b"AKSE\x02\x00\x00", "a part is empty");
    refused(b"AKSE\x02\x00\x05abc", "longer than the file");
    // cut anywhere before the ciphertext's first byte: never read as a container
    for cut in 0..(file.len() - 48) {
        assert!(parts(&file[..cut]).is_err(), "cut at {cut}");
    }
    refused(&file[..file.len() - 48], "holds no ciphertext");
    refused(&vec![0u8; MAX_SEALED + 1], "more than a sealed secret has");
    // the first part's length raised past the file's end
    let mut long = file.clone();
    long[5] = 0xff;
    refused(&long, "longer than the file");
    // a file of version 2 relabelled as version 1 is refused: its second part is no encapsulated key
    let mut relabelled = file.clone();
    relabelled[4] = 1;
    refused(&relabelled, "encapsulated key is 1449 bytes");
}
