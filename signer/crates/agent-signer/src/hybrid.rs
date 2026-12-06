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
//! secure chip signs that scheme, so the seed is a secret of this program:
//! sealed to the machine's chip while it rests (`secondKey.sealed`, a file
//! `key second` makes; an Apple Secure Enclave is the one chip built), in
//! this process's memory while it signs, wiped after. The test builds also
//! take it from the config in the clear (`insecure-software-keys`).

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
    /// The file `key second` made: the seed sealed to this machine's chip,
    /// which alone opens it.
    #[serde(default)]
    pub sealed: Option<std::path::PathBuf>,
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
        match (&self.software, &self.sealed) {
            (Some(_), Some(_)) => anyhow::bail!("`secondKey` names both `software` and `sealed`: a key is in one place"),
            (None, None) => anyhow::bail!("`secondKey` names no place for the key: `sealed`, the file `key second` made, or for tests `software`"),
            _ => {}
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
        let (raw, what) = match (&spec.software, &spec.sealed) {
            (Some(seed), _) => (zeroize::Zeroizing::new(hex::decode(seed.trim_start_matches("0x")).context("secondKey.software")?), "secondKey.software"),
            (None, Some(path)) => (unseal(path)?, "the key sealed in secondKey.sealed"),
            (None, None) => unreachable!("`allowed` refuses a `secondKey` without a place"),
        };
        let length = raw.len();
        let seed: [u8; 32] = raw.as_slice().try_into().map_err(|_| anyhow::anyhow!("{what} is {length} bytes, not 32"))?;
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

/// A sealed key's file, opened by this machine's chip. The file's form and
/// the key blob in it are checked before anything reaches the chip.
#[cfg(feature = "hybrid-experimental")]
fn unseal(path: &std::path::Path) -> Result<zeroize::Zeroizing<Vec<u8>>> {
    #[cfg(all(feature = "secure-enclave", target_os = "macos"))]
    {
        use anyhow::Context;
        let file = std::fs::read(path).with_context(|| format!("reading the sealed second key {}", path.display()))?;
        Ok(zeroize::Zeroizing::new(hw_signer::secure_enclave::unseal(&file).with_context(|| format!("opening the sealed second key {}", path.display()))?))
    }
    #[cfg(not(all(feature = "secure-enclave", target_os = "macos")))]
    {
        anyhow::bail!(
            "`secondKey.sealed` ({}) is a key sealed to an Apple Secure Enclave, the one chip this experiment seals to: \
             this build has no `secure-enclave` feature, or is not on macOS",
            path.display()
        )
    }
}

/// `key second`: makes a second key from the system's random source, seals
/// it to this machine's chip and writes the file. The seed is in no other
/// place, so a lost file or a lost machine is a lost key, and the owner
/// rotates the permission, as for a lost P-256 key.
pub fn create_sealed(scheme: &str, out: &std::path::Path) -> Result<()> {
    #[cfg(not(feature = "hybrid-experimental"))]
    {
        let _ = (scheme, out);
        anyhow::bail!("this build has no `hybrid-experimental` feature: the hybrid of docs/POST_QUANTUM.md is an experiment and is in no regular build")
    }
    #[cfg(feature = "hybrid-experimental")]
    {
        let scheme = match scheme {
            "leansphincs" => Scheme::Leansphincs,
            other => anyhow::bail!("the scheme {other:?} is not one this build knows: `leansphincs`"),
        };
        if out.exists() {
            anyhow::bail!("{} exists: a second key is not written over another", out.display());
        }
        #[cfg(all(feature = "secure-enclave", target_os = "macos"))]
        {
            use anyhow::Context;
            use rand_core::RngCore;
            use std::io::Write;
            use std::os::unix::fs::OpenOptionsExt;
            let mut seed = zeroize::Zeroizing::new([0u8; 32]);
            rand_core::OsRng.fill_bytes(seed.as_mut_slice());
            let file = hw_signer::secure_enclave::seal(seed.as_slice()).context("sealing the second key to the Secure Enclave")?;
            let key = SecondKey { scheme, seed };
            let public = key.public_key()?;
            let mut handle = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(out)
                .with_context(|| format!("writing {}", out.display()))?;
            handle.write_all(&file).with_context(|| format!("writing {}", out.display()))?;
            println!("second key:     0x{}", hex::encode(&public));
            println!("sealed in:      {}", out.display());
            println!("config:         \"secondKey\": {{\"scheme\": \"leansphincs\", \"sealed\": \"{}\"}}", out.display());
            eprintln!("The seed is in no other place: this file and this machine's Secure Enclave open it, while the machine is unlocked. One key signs at most 2^30 messages.");
            Ok(())
        }
        #[cfg(not(all(feature = "secure-enclave", target_os = "macos")))]
        {
            let _ = scheme;
            anyhow::bail!("a second key is sealed to an Apple Secure Enclave, the one chip this experiment seals to: this build has no `secure-enclave` feature, or is not on macOS")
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
