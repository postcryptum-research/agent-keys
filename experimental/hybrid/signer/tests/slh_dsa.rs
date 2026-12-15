//! The SLH-DSA module against the signatures the EVM tests read
//! (`test/vectors/slhdsa/`), which another library made (noble, through
//! `script/slhdsa-sign.mjs`) and which Arc testnet's precompile verified
//! (`script/slhdsa-arc.sh`): from the same three seeds, this module makes the
//! same public keys and, signing deterministically, the same signatures byte
//! for byte. So what it signs, Arc's precompile accepts.

use leansphincs_signer::slh_dsa::{
    public_key, public_key_of_seeds, sign, sign_with_seeds, PUBLIC_KEY_BYTES, SEEDS_BYTES, SIGNATURE_BYTES,
};
use sha2::{Digest, Sha512};
use slh_dsa::{Sha2_128s, VerifyingKey};
use std::{fs, path::PathBuf};

fn vectors() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../test/vectors/slhdsa")
}

fn unhex(text: &str) -> Vec<u8> {
    let text = text.trim().trim_start_matches("0x");
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

/// The three seeds of a test key, as `script/slhdsa-sign.mjs` derives them.
fn test_seeds(name: &str) -> [u8; SEEDS_BYTES] {
    let digest = Sha512::digest(format!("agent-keys hybrid test, SLH-DSA key: {name}").as_bytes());
    digest[..SEEDS_BYTES].try_into().unwrap()
}

#[test]
fn the_vectors_arcs_precompile_accepted_are_this_modules_too() {
    let mut keys = 0;
    let mut signatures = 0;
    for entry in fs::read_dir(vectors()).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "pub") {
            continue;
        }
        let name = path.file_stem().unwrap().to_str().unwrap().to_string();
        let seeds = test_seeds(&name);
        assert_eq!(public_key_of_seeds(&seeds).to_vec(), unhex(&fs::read_to_string(&path).unwrap()), "{name}'s public key");
        keys += 1;
        let Ok(signed) = fs::read_dir(vectors().join(&name)) else { continue };
        for sig in signed {
            let sig = sig.unwrap().path();
            let digest = unhex(sig.file_stem().unwrap().to_str().unwrap());
            let made = sign_with_seeds(&seeds, &digest).unwrap();
            assert_eq!(made.len(), SIGNATURE_BYTES);
            assert_eq!(made, unhex(&fs::read_to_string(&sig).unwrap()), "{name}'s signature of {}", sig.display());
            signatures += 1;
        }
    }
    assert!(keys >= 5 && signatures >= 10, "the vectors are there: {keys} keys, {signatures} signatures");
}

#[test]
fn a_seeds_signature_verifies_and_nothing_else_does() {
    let seed = [7u8; 32];
    let message = [9u8; 32];
    let key = public_key(&seed).unwrap();
    assert_eq!(key.len(), PUBLIC_KEY_BYTES);
    let signature = sign(&seed, &message).unwrap();
    assert_eq!(sign(&seed, &message).unwrap(), signature, "deterministic");
    let verifier = VerifyingKey::<Sha2_128s>::try_from(key.as_slice()).unwrap();
    let decoded = slh_dsa::Signature::<Sha2_128s>::try_from(signature.as_slice()).unwrap();
    assert!(verifier.try_verify_with_context(&message, &[], &decoded).is_ok(), "pure mode, empty context");
    assert!(verifier.try_verify_with_context(&[8u8; 32], &[], &decoded).is_err(), "another message");
    assert_ne!(public_key(&[6u8; 32]).unwrap(), key, "another seed, another key");
    // and the seed is not leanSPHINCS's key: the same 32 bytes give each scheme its own key
    assert_ne!(leansphincs_signer::public_key(&seed).unwrap(), key);
}

#[test]
fn malformed_inputs_are_refused() {
    assert!(public_key(&[0u8; 31]).is_err());
    assert!(sign(&[0u8; 33], &[0u8; 32]).is_err());
    assert!(sign(&[0u8; 32], &[0u8; 31]).is_err());
}
