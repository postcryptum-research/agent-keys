//! The file of a secret sealed to a chip (the hybrid experiment,
//! docs/POST_QUANTUM.md): the chip's key blob, the encapsulated key of the
//! encryption and the ciphertext, in one container.
//!
//! ```text
//! "AKSE" | version 1 | u16 blob length | blob | u16 length | encapsulated key | ciphertext
//! ```
//!
//! A file that is not exactly this is refused here, with the reason, and
//! never reaches system code. The blob is checked where it is used: for the
//! Secure Enclave by `enclave_blob::check`, as a key file is (issue #78).
//!
//! Plain Rust with no platform code, so that its tests run anywhere.

const MAGIC: &[u8; 4] = b"AKSE";
const VERSION: u8 = 1;
/// The largest sealed file accepted: a key blob, an encapsulated key and a
/// secret of a few dozen bytes come to a few hundred.
pub const MAX_SEALED: usize = 8192;

/// The three parts of a sealed file.
#[derive(Debug, PartialEq, Eq)]
pub struct Parts<'a> {
    pub blob: &'a [u8],
    pub encapsulated: &'a [u8],
    pub ciphertext: &'a [u8],
}

/// The container of the three parts, or `None` when a part is too long for it.
pub fn encode(blob: &[u8], encapsulated: &[u8], ciphertext: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    out.extend_from_slice(MAGIC);
    out.push(VERSION);
    for part in [blob, encapsulated] {
        out.extend_from_slice(&u16::try_from(part.len()).ok()?.to_be_bytes());
        out.extend_from_slice(part);
    }
    out.extend_from_slice(ciphertext);
    (out.len() <= MAX_SEALED && !blob.is_empty() && !encapsulated.is_empty() && !ciphertext.is_empty()).then_some(out)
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
    if *version != VERSION {
        return Err(format!("it is of version {version}, which this build does not read"));
    }
    let (blob, rest) = part(rest)?;
    let (encapsulated, ciphertext) = part(rest)?;
    if ciphertext.is_empty() {
        return Err("it holds no ciphertext".into());
    }
    Ok(Parts { blob, encapsulated, ciphertext })
}
