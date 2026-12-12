//! The container of a sealed secret (`hw_signer::sealed`): what `encode`
//! writes, `parts` reads back, a file of version 1 (sealed to the P-256 key
//! alone, before 2026-12-13) is still read, and a file that is anything else
//! is refused with its reason before any system code sees it.
#![cfg(feature = "seal")]

use hw_signer::sealed::{encode, parts, KemParts, Parts, MAX_SEALED};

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
    // a file of version 2 read as version 1 is not mistaken for one: its version byte decides
    let mut relabelled = file.clone();
    relabelled[4] = 1;
    let read = parts(&relabelled).unwrap();
    assert!(read.kem.is_none() && read.blob == blob.as_slice() && read.encapsulated == kem_blob.as_slice());
}
