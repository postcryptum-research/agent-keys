//! The container of a sealed secret (`hw_signer::sealed`): what `encode`
//! writes, `parts` reads back, and a file that is anything else is refused
//! with its reason before any system code sees it.
#![cfg(feature = "seal")]

use hw_signer::sealed::{encode, parts, Parts, MAX_SEALED};

#[test]
fn a_container_reads_back_as_its_three_parts() {
    let (blob, enc, ct) = (vec![0xb1u8; 320], vec![0xe2u8; 65], vec![0xc3u8; 48]);
    let file = encode(&blob, &enc, &ct).unwrap();
    assert_eq!(file.len(), 4 + 1 + 2 + 320 + 2 + 65 + 48);
    assert_eq!(parts(&file).unwrap(), Parts { blob: &blob, encapsulated: &enc, ciphertext: &ct });
    // a part that does not fit its two-byte length, an empty part, a file too large
    assert!(encode(&vec![0u8; 70_000], &enc, &ct).is_none());
    assert!(encode(&[], &enc, &ct).is_none());
    assert!(encode(&blob, &[], &ct).is_none());
    assert!(encode(&blob, &enc, &[]).is_none());
    assert!(encode(&blob, &enc, &vec![0u8; MAX_SEALED]).is_none());
}

#[test]
fn a_file_that_is_not_a_container_is_refused_with_its_reason() {
    let file = encode(&[0xb1; 320], &[0xe2; 65], &[0xc3; 48]).unwrap();
    let refused = |bytes: &[u8], why: &str| {
        let said = parts(bytes).unwrap_err();
        assert!(said.contains(why), "{said}");
    };
    refused(&[], "shorter than");
    refused(b"AKS", "shorter than");
    refused(b"NOPE\x01", "does not begin");
    refused(b"AKSE", "ends before its version");
    refused(b"AKSE\x02", "version 2");
    refused(b"AKSE\x01", "ends before a part's length");
    refused(b"AKSE\x01\x00", "ends before a part's length");
    refused(b"AKSE\x01\x00\x00", "a part is empty");
    refused(b"AKSE\x01\x00\x05abc", "longer than the file");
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
}
