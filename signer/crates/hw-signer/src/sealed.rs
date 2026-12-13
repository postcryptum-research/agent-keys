//! The file of a secret sealed to a chip (the hybrid experiment,
//! docs/POST_QUANTUM.md): the chip's key blobs, the encapsulated keys of the
//! encryption and the ciphertext, in one container.
//!
//! ```text
//! version 2: "AKSE" | 2 | u16 length | P-256 key blob | u16 length | ML-KEM-768 key blob
//!            | u16 length | HPKE encapsulated key | u16 length | ML-KEM ciphertext | ciphertext
//! version 1: "AKSE" | 1 | u16 length | P-256 key blob | u16 length | encapsulated key | ciphertext
//! ```
//!
//! Version 2 is what is sealed since 2026-12-12: opening it needs both keys,
//! so a break of P-256 alone does not open a copy of the file. Version 1,
//! sealed to the P-256 key alone, is still read, so that a file made before
//! opens and its key can be replaced.
//!
//! A file that is not exactly one of these is refused here, with the
//! reason, and never reaches system code. The blobs are checked where they
//! are used: for the Secure Enclave by `enclave_blob`, as a key file is
//! (issue #78).
//!
//! Plain Rust with no platform code, so that its tests run anywhere.

const MAGIC: &[u8; 4] = b"AKSE";
/// The version `encode` writes.
const VERSION: u8 = 2;
/// The version sealed to the P-256 key alone, read only.
const VERSION_P256_ALONE: u8 = 1;
/// The largest sealed file accepted: two key blobs, two encapsulated keys and
/// a secret of a few dozen bytes come to about three thousand.
pub const MAX_SEALED: usize = 8192;
/// HPKE's encapsulated key over P-256: an uncompressed point. Both versions.
pub const P256_ENCAPSULATED_BYTES: usize = 65;
/// An ML-KEM-768 ciphertext (FIPS 203). Version 2.
pub const MLKEM768_CIPHERTEXT_BYTES: usize = 1088;

/// The ML-KEM half of a version 2 file.
#[derive(Debug, PartialEq, Eq)]
pub struct KemParts<'a> {
    pub blob: &'a [u8],
    pub encapsulated: &'a [u8],
}

/// The parts of a sealed file. `kem` is `None` for a file of version 1.
#[derive(Debug, PartialEq, Eq)]
pub struct Parts<'a> {
    pub blob: &'a [u8],
    pub encapsulated: &'a [u8],
    pub kem: Option<KemParts<'a>>,
    pub ciphertext: &'a [u8],
}

/// The version 2 container of the parts, or `None` when a part is empty or
/// too long for it.
pub fn encode(blob: &[u8], kem_blob: &[u8], encapsulated: &[u8], kem_encapsulated: &[u8], ciphertext: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    out.extend_from_slice(MAGIC);
    out.push(VERSION);
    if encapsulated.len() != P256_ENCAPSULATED_BYTES || kem_encapsulated.len() != MLKEM768_CIPHERTEXT_BYTES {
        return None;
    }
    for part in [blob, kem_blob, encapsulated, kem_encapsulated] {
        if part.is_empty() {
            return None;
        }
        out.extend_from_slice(&u16::try_from(part.len()).ok()?.to_be_bytes());
        out.extend_from_slice(part);
    }
    out.extend_from_slice(ciphertext);
    (out.len() <= MAX_SEALED && !ciphertext.is_empty()).then_some(out)
}

/// One part with its two-byte length before it, and what follows.
fn part(bytes: &[u8]) -> Result<(&[u8], &[u8]), String> {
    let Some((length, rest)) = bytes.split_first_chunk::<2>() else {
        return Err("it ends before a part's length".into());
    };
    let length = usize::from(u16::from_be_bytes(*length));
    if length == 0 {
        return Err("a part is empty".into());
    }
    rest.split_at_checked(length).ok_or_else(|| "a part is longer than the file".to_string())
}

/// The parts of a sealed file, or what is wrong with it.
pub fn parts(file: &[u8]) -> Result<Parts<'_>, String> {
    if file.len() > MAX_SEALED {
        return Err(format!("it is {} bytes, more than a sealed secret has", file.len()));
    }
    let Some((magic, rest)) = file.split_first_chunk::<4>() else {
        return Err("it is shorter than a sealed secret's first bytes".into());
    };
    if magic != MAGIC {
        return Err("it does not begin as a sealed secret does".into());
    }
    let Some((version, rest)) = rest.split_first() else {
        return Err("it ends before its version".into());
    };
    let (blob, encapsulated, kem, ciphertext) = match *version {
        VERSION => {
            let (blob, rest) = part(rest)?;
            let (kem_blob, rest) = part(rest)?;
            let (encapsulated, rest) = part(rest)?;
            let (kem_encapsulated, ciphertext) = part(rest)?;
            (blob, encapsulated, Some(KemParts { blob: kem_blob, encapsulated: kem_encapsulated }), ciphertext)
        }
        VERSION_P256_ALONE => {
            let (blob, rest) = part(rest)?;
            let (encapsulated, ciphertext) = part(rest)?;
            (blob, encapsulated, None, ciphertext)
        }
        other => return Err(format!("it is of version {other}, which this build does not read")),
    };
    // the two encapsulated keys go into system code as they are: held to their one length here
    if encapsulated.len() != P256_ENCAPSULATED_BYTES {
        return Err(format!("its encapsulated key is {} bytes, not the {P256_ENCAPSULATED_BYTES} of a P-256 point", encapsulated.len()));
    }
    if let Some(k) = &kem {
        if k.encapsulated.len() != MLKEM768_CIPHERTEXT_BYTES {
            return Err(format!(
                "its ML-KEM ciphertext is {} bytes, not the {MLKEM768_CIPHERTEXT_BYTES} of ML-KEM-768",
                k.encapsulated.len()
            ));
        }
    }
    if ciphertext.is_empty() {
        return Err("it holds no ciphertext".into());
    }
    Ok(Parts { blob, encapsulated, kem, ciphertext })
}
