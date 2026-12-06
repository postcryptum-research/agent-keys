//! The hybrid experiment in the CLI (docs/POST_QUANTUM.md,
//! experimental/hybrid): an agent that signs with two keys, the P-256 key in
//! its chip and a second key of a post-quantum scheme, under a permission
//! whose signer module (`HybridSigner`) takes both signatures or nothing.
//!
//! An experiment: the modules are not audited and are on no test network,
//! and the signing half of this file is compiled only with the feature
//! `hybrid-experimental`. A build without it reads a config's `secondKey`
//! and refuses it with a reason.
//!
//! What a second key is here: for the one scheme known, a 32-byte seed. No
//! secure chip signs that scheme, so the seed is a secret of this program.
//! This build takes it from the config in the clear, which the test builds
//! alone allow (`insecure-software-keys`); sealing it by the machine's chip
//! is not built.

use alloy::primitives::{keccak256, Address, Bytes, B256, U256};
use alloy::sol_types::SolValue;
use anyhow::Result;
use hw_signer::{PublicKey, Signature};
use owner_core::kernel::PermissionId;
use serde::Deserialize;

/// The second scheme of a pair.
#[derive(Debug, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Scheme {
    /// The hash-based scheme of Ethereum's draft, checked on chain by
    /// `LeanSphincsCheck`: a key of 32 bytes, a signature of 7,740. One key
    /// signs at most 2^30 messages, and nothing counts them.
    Leansphincs,
}

impl Scheme {
    /// The deployments key of the permission signer that checks P-256 and
    /// this scheme: an instance of `HybridSigner` over the scheme's check.
    pub fn signer_key(self) -> &'static str {
        match self {
            Scheme::Leansphincs => "hybridSignerLeanSphincs",
        }
    }

    /// The length of this scheme's signature: a placeholder for a bundler's
    /// estimate has it.
    pub fn signature_bytes(self) -> usize {
        match self {
            Scheme::Leansphincs => 7740,
        }
    }

    /// What checking this scheme's signature adds to an operation's
    /// validation, with a margin: the check itself is 168,088 gas by the
    /// experiment's tests, and the signature's bytes are read and hashed.
    pub fn verification_gas(self) -> u128 {
        match self {
            Scheme::Leansphincs => 500_000,
        }
    }
}

/// The agent's second key, as the config names it (`secondKey`).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SecondKeySpec {
    pub scheme: Scheme,
    /// The key's 32-byte seed as hex in this file. **Insecure**: refused
    /// unless built with `--features insecure-software-keys` (tests only;
    /// docs/KEY_POLICY.md rule 5).
    #[serde(default)]
    pub software: Option<String>,
}

impl SecondKeySpec {
    /// Refuses what this build does not take, with the reason. Asked when
    /// the config is read, so that every command says it at once and
    /// nothing is asked of a chain first, and again where the key is opened.
    pub fn allowed(&self) -> Result<()> {
        if !cfg!(feature = "hybrid-experimental") {
            anyhow::bail!(
                "the config names a `secondKey` ({:?}), and this build has no `hybrid-experimental` feature: \
                 the hybrid of docs/POST_QUANTUM.md is an experiment and is in no regular build",
                self.scheme
            );
        }
        if self.software.is_some() && !cfg!(feature = "insecure-software-keys") {
            anyhow::bail!(
                "`secondKey.software` is a seed in the clear in the config: refused unless built with \
                 `--features insecure-software-keys` (tests only; docs/KEY_POLICY.md rule 5)"
            );
        }
        Ok(())
    }
}

/// An opened second key. Without the feature nothing opens one.
pub struct SecondKey {
    pub scheme: Scheme,
    #[cfg(feature = "hybrid-experimental")]
    seed: zeroize::Zeroizing<[u8; 32]>,
    #[cfg(not(feature = "hybrid-experimental"))]
    never: std::convert::Infallible,
}

impl SecondKey {
    #[cfg(not(feature = "hybrid-experimental"))]
    pub fn open(spec: &SecondKeySpec) -> Result<Self> {
        spec.allowed()?;
        anyhow::bail!("this build has no `hybrid-experimental` feature")
    }

    #[cfg(feature = "hybrid-experimental")]
    pub fn open(spec: &SecondKeySpec) -> Result<Self> {
        use anyhow::Context;
        spec.allowed()?;
        let Some(seed) = &spec.software else {
            anyhow::bail!("`secondKey` names no place for the key: this build knows `software` only (a seed in the config, for tests)");
        };
        let mut raw = zeroize::Zeroizing::new(hex::decode(seed.trim_start_matches("0x")).context("secondKey.software")?);
        let length = raw.len();
        let seed: [u8; 32] =
            raw.as_slice().try_into().map_err(|_| anyhow::anyhow!("secondKey.software is {length} bytes, not 32"))?;
        raw.iter_mut().for_each(|b| *b = 0);
        Ok(Self { scheme: spec.scheme, seed: zeroize::Zeroizing::new(seed) })
    }

    /// The public key, as the signer module stores its hash and the check reads it.
    pub fn public_key(&self) -> Result<Vec<u8>> {
        #[cfg(feature = "hybrid-experimental")]
        {
            match self.scheme {
                Scheme::Leansphincs => Ok(leansphincs_signer::public_key(self.seed.as_slice())?.to_vec()),
            }
        }
        #[cfg(not(feature = "hybrid-experimental"))]
        match self.never {}
    }

    /// The second signature of a 32-byte hash: of an operation's hash, or of
    /// the digest a second key signs once before it is installed.
    pub fn sign(&self, hash: &B256) -> Result<Vec<u8>> {
        #[cfg(feature = "hybrid-experimental")]
        {
            match self.scheme {
                Scheme::Leansphincs => Ok(leansphincs_signer::sign(self.seed.as_slice(), hash.as_slice())?),
            }
        }
        #[cfg(not(feature = "hybrid-experimental"))]
        {
            let _ = hash;
            match self.never {}
        }
    }
}

/// What a second key signs once before `HybridSigner` installs the pair: the
/// module's `installDigest`, which names the chain, the module, the account,
/// the permission and both keys. A second key that cannot sign would lock
/// the permission it is installed for.
pub fn install_digest(chain_id: u64, signer: Address, account: Address, permission: PermissionId, key: &PublicKey, second_key: &[u8]) -> B256 {
    keccak256(
        (
            "HybridSigner.install".to_string(),
            U256::from(chain_id),
            signer,
            account,
            B256::right_padding_from(permission.as_slice()),
            B256::from(key.x),
            B256::from(key.y),
            keccak256(second_key),
        )
            .abi_encode_params(),
    )
}

/// The install data of a pair at `HybridSigner`: `abi.encode(x, y, second key, proof)`.
pub fn install_data(key: &PublicKey, second_key: &[u8], proof: &[u8]) -> Bytes {
    (B256::from(key.x), B256::from(key.y), Bytes::copy_from_slice(second_key), Bytes::copy_from_slice(proof)).abi_encode_params().into()
}

/// The pair's two signatures of one hash, as the hybrid modules take them:
/// `abi.encode(r, s, second key, second signature)`.
pub fn both_signatures(signature: &Signature, second_key: &[u8], second_signature: &[u8]) -> Bytes {
    (B256::from(signature.r), B256::from(signature.s), Bytes::copy_from_slice(second_key), Bytes::copy_from_slice(second_signature))
        .abi_encode_params()
        .into()
}
