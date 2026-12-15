//! SLH-DSA-SHA2-128s (FIPS 205), the scheme Arc's own precompile verifies
//! (`SlhDsaArcCheck`). Not written here: RustCrypto's `slh-dsa` crate signs,
//! in FIPS 205's pure mode with an empty context and without added randomness,
//! which is what the precompile checks. Its own tests hold it to NIST's known
//! answers; `tests/slh_dsa.rs` holds this module to the signatures the EVM
//! tests read, which Arc testnet's precompile accepted.
//!
//! The secret is the same 32-byte seed the leanSPHINCS signer takes. FIPS
//! 205's key generation asks for three seeds of 16 bytes (`SK.seed`, `SK.prf`,
//! `PK.seed`): they are the first 48 bytes of `SHA-512(TAG ‖ seed)`, the tag
//! naming the scheme, so that no two schemes derive their keys from the same
//! bytes. One key may sign up to 2^64 messages, the parameter set's bound:
//! nothing needs to count them.

use crate::{Refusal, MESSAGE_BYTES, SEED_BYTES};
use sha2::{Digest, Sha512};
use slh_dsa::{Sha2_128s, SigningKey};

/// The public key: `PK.seed(16) ‖ PK.root(16)`.
pub const PUBLIC_KEY_BYTES: usize = 32;
/// The signature: the randomizer, the FORS signature and the hypertree signature.
pub const SIGNATURE_BYTES: usize = 7856;
/// FIPS 205's three seeds, 16 bytes each.
pub const SEEDS_BYTES: usize = 48;

/// Hashed before the seed, so no other scheme derives from the same bytes.
const TAG: &[u8] = b"agent-keys hybrid, SLH-DSA-SHA2-128s";

/// FIPS 205's three seeds, from the 32-byte seed.
fn seeds(seed: &[u8]) -> Result<zeroize::Zeroizing<[u8; SEEDS_BYTES]>, Refusal> {
    if seed.len() != SEED_BYTES {
        return Err(Refusal::SeedLength(seed.len()));
    }
    let digest = zeroize::Zeroizing::new(Sha512::new().chain_update(TAG).chain_update(seed).finalize());
    let mut out = zeroize::Zeroizing::new([0u8; SEEDS_BYTES]);
    out.copy_from_slice(&digest[..SEEDS_BYTES]);
    Ok(out)
}

fn key(seeds: &[u8; SEEDS_BYTES]) -> SigningKey<Sha2_128s> {
    SigningKey::<Sha2_128s>::slh_keygen_internal(&seeds[..16], &seeds[16..32], &seeds[32..])
}

/// The public key of FIPS 205's three seeds, `SK.seed ‖ SK.prf ‖ PK.seed`.
pub fn public_key_of_seeds(seeds: &[u8; SEEDS_BYTES]) -> [u8; PUBLIC_KEY_BYTES] {
    let mut out = [0u8; PUBLIC_KEY_BYTES];
    out.copy_from_slice(&AsRef::<slh_dsa::VerifyingKey<Sha2_128s>>::as_ref(&key(seeds)).to_bytes());
    out
}

/// The signature of a 32-byte message by FIPS 205's three seeds: pure mode,
/// empty context, deterministic.
pub fn sign_with_seeds(seeds: &[u8; SEEDS_BYTES], message: &[u8]) -> Result<Vec<u8>, Refusal> {
    if message.len() != MESSAGE_BYTES {
        return Err(Refusal::MessageLength(message.len()));
    }
    let signature = key(seeds).try_sign_with_context(message, &[], None).map_err(|_| Refusal::Library)?;
    Ok(signature.to_vec())
}

/// The public key of a seed.
pub fn public_key(seed: &[u8]) -> Result<[u8; PUBLIC_KEY_BYTES], Refusal> {
    Ok(public_key_of_seeds(&*seeds(seed)?))
}

/// The signature of a 32-byte message: 7856 bytes. Deterministic: the same
/// seed and message give the same bytes.
pub fn sign(seed: &[u8], message: &[u8]) -> Result<Vec<u8>, Refusal> {
    sign_with_seeds(&*seeds(seed)?, message)
}
