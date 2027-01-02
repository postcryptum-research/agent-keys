//! The hybrid experiment in the CLI (docs/POST_QUANTUM.md,
//! experimental/hybrid): an agent that signs with two keys, the P-256 key in
//! its chip and a second key of a post-quantum scheme, under a permission
//! whose signer module (`HybridSigner`) takes both signatures or nothing.
//!
//! An experiment: the modules are not audited, and everything in this file
//! but a config's form of a second key and its refusal is compiled only with
//! the feature `hybrid-experimental`. A build without it reads a config's
//! `secondKey`, `ownerSecondKey` or `recoverySecondKey` and refuses it with a
//! reason; it has none of the experiment's commands.
//!
//! What a second key is here: for the hash-based schemes, a 32-byte seed. No
//! secure chip signs them, so the seed is a secret of this program:
//! sealed to the machine's chip while it rests (`secondKey.sealed`, a file
//! `key second` makes; an Apple Secure Enclave is the one chip built), in
//! this process's memory while it signs, wiped after. The test builds also
//! take it from the config in the clear (`insecure-software-keys`).

use anyhow::Result;
use serde::Deserialize;
#[cfg(feature = "hybrid-experimental")]
use {
    alloy::primitives::{keccak256, Address, Bytes, B256, U256},
    alloy::sol_types::SolValue,
    hw_signer::{PublicKey, Signature},
    owner_core::kernel::PermissionId,
};

/// The second scheme of a pair.
#[derive(Debug, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Scheme {
    /// The hash-based scheme of Ethereum's draft, checked on chain by
    /// `LeanSphincsCheck`: a key of 32 bytes, a signature of 7,740. One key
    /// signs at most 2^30 messages, and nothing counts them.
    Leansphincs,
    /// ML-DSA-65 (FIPS 204), checked on chain by `MlDsa65Check`: a key of
    /// 1952 bytes, a signature of 3309. Held by an Apple Secure Enclave
    /// (macOS 26), as the owner's second key of the split.
    #[serde(rename = "mldsa65")]
    Mldsa65,
    /// SLH-DSA-SHA2-128s (FIPS 205), on Arc only: checked by
    /// `SlhDsaArcCheck` through Arc's own precompile, about 230,000 gas. A key
    /// of 32 bytes, a signature of 7856; a seed sealed to the chip, as
    /// `leansphincs`, since no chip here signs it. One key may sign up to
    /// 2^64 messages.
    #[serde(rename = "slhdsa")]
    Slhdsa,
}

#[cfg(feature = "hybrid-experimental")]
impl Scheme {
    /// The scheme's name in a config and on the command line.
    pub fn name(self) -> &'static str {
        match self {
            Scheme::Leansphincs => "leansphincs",
            Scheme::Mldsa65 => "mldsa65",
            Scheme::Slhdsa => "slhdsa",
        }
    }
}

#[cfg(feature = "hybrid-experimental")]
impl Scheme {
    /// Every scheme, once: what holds for all of them is read from here (no
    /// mandate targets the signer of any, #374), so a scheme added above is
    /// added here too.
    pub const ALL: [Scheme; 3] = [Scheme::Leansphincs, Scheme::Mldsa65, Scheme::Slhdsa];

    /// The deployments key of the permission signer that checks P-256 and
    /// this scheme: an instance of `HybridSigner` over the scheme's check.
    pub fn signer_key(self) -> &'static str {
        match self {
            Scheme::Leansphincs => "hybridSignerLeanSphincs",
            Scheme::Mldsa65 => "hybridSignerMlDsa65",
            Scheme::Slhdsa => "hybridSignerSlhDsaArc",
        }
    }

    /// The deployments key of the owner's validator over this scheme: an
    /// instance of `HybridValidator`.
    pub fn validator_key(self) -> &'static str {
        match self {
            Scheme::Leansphincs => "hybridValidatorLeanSphincs",
            Scheme::Mldsa65 => "hybridValidatorMlDsa65",
            Scheme::Slhdsa => "hybridValidatorSlhDsaArc",
        }
    }

    /// The deployments key of the recovery validator over this scheme: an
    /// instance of `HybridRecoveryValidator`.
    pub fn recovery_validator_key(self) -> &'static str {
        match self {
            Scheme::Leansphincs => "hybridRecoveryValidatorLeanSphincs",
            Scheme::Mldsa65 => "hybridRecoveryValidatorMlDsa65",
            Scheme::Slhdsa => "hybridRecoveryValidatorSlhDsaArc",
        }
    }

    /// The length of this scheme's signature: a placeholder for a bundler's
    /// estimate has it.
    pub fn signature_bytes(self) -> usize {
        match self {
            Scheme::Leansphincs => 7740,
            Scheme::Mldsa65 => 3309,
            Scheme::Slhdsa => 7856,
        }
    }

    /// What checking this scheme's signature adds to an operation's
    /// validation, with a margin: the checks themselves are 168,088 and
    /// 3,552,387 gas by the experiment's tests, and 230,006 for SLH-DSA by
    /// Arc's precompile; the signature's bytes are read and hashed.
    pub fn verification_gas(self) -> u128 {
        match self {
            Scheme::Leansphincs => 500_000,
            Scheme::Mldsa65 => 4_200_000,
            Scheme::Slhdsa => 400_000,
        }
    }
}

/// The agent's second key, as the config names it (`secondKey`). A build
/// without the feature reads its scheme alone, to name it in the refusal.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "hybrid-experimental", serde(deny_unknown_fields))]
pub struct SecondKeySpec {
    pub scheme: Scheme,
    /// The key's 32-byte seed as hex in this file. **Insecure**: refused
    /// unless built with `--features insecure-software-keys` (tests only;
    /// docs/KEY_POLICY.md rule 5).
    #[cfg(feature = "hybrid-experimental")]
    #[serde(default)]
    pub software: Option<String>,
    /// The file `key second` made: the seed sealed to this machine's chip,
    /// which alone opens it.
    #[cfg(feature = "hybrid-experimental")]
    #[serde(default)]
    pub sealed: Option<std::path::PathBuf>,
    /// `mldsa65`: the label of the ML-DSA-65 key the Secure Enclave holds
    /// (`key second --scheme mldsa65 --label <label>`).
    #[cfg(feature = "hybrid-experimental")]
    #[serde(default)]
    pub secure_enclave: Option<String>,
}

impl SecondKeySpec {
    /// Refuses what this build does not take, with the reason. Asked when
    /// the config is read, so that every command says it at once and
    /// nothing is asked of a chain first, and again where the key is opened.
    #[cfg(not(feature = "hybrid-experimental"))]
    pub fn allowed(&self) -> Result<()> {
        anyhow::bail!(
            "the config names a `secondKey` ({:?}), and this build has no `hybrid-experimental` feature: \
             the hybrid of docs/POST_QUANTUM.md is an experiment and is in no regular build",
            self.scheme
        )
    }

    #[cfg(feature = "hybrid-experimental")]
    pub fn allowed(&self) -> Result<()> {
        let places = [self.software.is_some(), self.sealed.is_some(), self.secure_enclave.is_some()].iter().filter(|p| **p).count();
        match (self.scheme, places) {
            (_, 0) => anyhow::bail!("`secondKey` names no place for the key: `sealed`, the file `key second` made, `secureEnclave` for `mldsa65`, or for tests `software`"),
            (_, 2..) if self.software.is_some() && self.sealed.is_some() => {
                anyhow::bail!("`secondKey` names both `software` and `sealed`: a key is in one place")
            }
            (_, 2..) => anyhow::bail!("`secondKey` names more than one place for the key: a key is in one place"),
            (Scheme::Mldsa65, _) if self.secure_enclave.is_none() => {
                anyhow::bail!("an `mldsa65` key is held by the Secure Enclave: name it with `secureEnclave`, its label")
            }
            (Scheme::Leansphincs | Scheme::Slhdsa, _) if self.secure_enclave.is_some() => {
                anyhow::bail!("a `{}` key is a seed no chip signs with: `sealed` or, for tests, `software`, not `secureEnclave`", self.scheme.name())
            }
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

/// Where an opened second key is: a seed in this process's memory, or an
/// ML-DSA-65 key the Secure Enclave holds.
#[cfg(feature = "hybrid-experimental")]
enum Held {
    Seed(zeroize::Zeroizing<[u8; 32]>),
    #[cfg(all(feature = "secure-enclave", target_os = "macos"))]
    Enclave(hw_signer::secure_enclave::MlDsa65Key),
}

/// An opened second key.
#[cfg(feature = "hybrid-experimental")]
pub struct SecondKey {
    pub scheme: Scheme,
    held: Held,
}

#[cfg(feature = "hybrid-experimental")]
impl SecondKey {
    pub fn open(spec: &SecondKeySpec) -> Result<Self> {
        use anyhow::Context;
        spec.allowed()?;
        if let Some(label) = &spec.secure_enclave {
            return Ok(Self { scheme: spec.scheme, held: open_enclave_key(label)? });
        }
        let (raw, what) = match (&spec.software, &spec.sealed) {
            (Some(seed), _) => (zeroize::Zeroizing::new(hex::decode(seed.trim_start_matches("0x")).context("secondKey.software")?), "secondKey.software"),
            (None, Some(path)) => (unseal(path)?, "the key sealed in secondKey.sealed"),
            (None, None) => unreachable!("`allowed` refuses a `secondKey` without a place"),
        };
        let length = raw.len();
        let seed: [u8; 32] = raw.as_slice().try_into().map_err(|_| anyhow::anyhow!("{what} is {length} bytes, not 32"))?;
        Ok(Self { scheme: spec.scheme, held: Held::Seed(zeroize::Zeroizing::new(seed)) })
    }

    /// The public key, as the signer module stores its hash and the check reads it.
    pub fn public_key(&self) -> Result<Vec<u8>> {
        match &self.held {
            Held::Seed(seed) if self.scheme == Scheme::Slhdsa => Ok(leansphincs_signer::slh_dsa::public_key(seed.as_slice())?.to_vec()),
            Held::Seed(seed) => Ok(leansphincs_signer::public_key(seed.as_slice())?.to_vec()),
            #[cfg(all(feature = "secure-enclave", target_os = "macos"))]
            Held::Enclave(key) => Ok(key.public_key().to_vec()),
        }
    }

    /// The second signature of a 32-byte hash: of an operation's hash, or of
    /// the digest a second key signs once before it is installed.
    pub fn sign(&self, hash: &B256) -> Result<Vec<u8>> {
        match &self.held {
            Held::Seed(seed) if self.scheme == Scheme::Slhdsa => Ok(leansphincs_signer::slh_dsa::sign(seed.as_slice(), hash.as_slice())?),
            Held::Seed(seed) => Ok(leansphincs_signer::sign(seed.as_slice(), hash.as_slice())?),
            #[cfg(all(feature = "secure-enclave", target_os = "macos"))]
            Held::Enclave(key) => Ok(key.sign(&hash.0)?),
        }
    }
}

/// The ML-DSA-65 key the Secure Enclave holds under `label`.
#[cfg(feature = "hybrid-experimental")]
fn open_enclave_key(label: &str) -> Result<Held> {
    #[cfg(all(feature = "secure-enclave", target_os = "macos"))]
    {
        use anyhow::Context;
        Ok(Held::Enclave(hw_signer::secure_enclave::MlDsa65Key::open(label).with_context(|| format!("opening the ML-DSA-65 key {label}"))?))
    }
    #[cfg(not(all(feature = "secure-enclave", target_os = "macos")))]
    {
        anyhow::bail!("`secureEnclave` ({label}) is an ML-DSA-65 key in an Apple Secure Enclave: this build has no `secure-enclave` feature, or is not on macOS")
    }
}

/// What a second key signs once before `HybridValidator` (and
/// `HybridRecoveryValidator`, which is one) installs the pair: the module's
/// `installDigest`, which names the chain, the module, the account and both
/// keys.
#[cfg(feature = "hybrid-experimental")]
pub fn validator_install_digest(chain_id: u64, module: Address, account: Address, key: &PublicKey, second_key: &[u8]) -> B256 {
    keccak256(
        ("HybridValidator.install".to_string(), U256::from(chain_id), module, account, B256::from(key.x), B256::from(key.y), keccak256(second_key))
            .abi_encode_params(),
    )
}

/// A sealed key's file, opened by this machine's chip. The file's form and
/// the key blob in it are checked before anything reaches the chip.
#[cfg(feature = "hybrid-experimental")]
fn unseal(path: &std::path::Path) -> Result<zeroize::Zeroizing<Vec<u8>>> {
    #[cfg(all(feature = "secure-enclave", target_os = "macos"))]
    {
        use anyhow::Context;
        let file = std::fs::read(path).with_context(|| format!("reading the sealed second key {}", path.display()))?;
        // a file sealed before 2026-12-12 rests on the enclave's P-256 key alone (#445): said each time it opens
        static WARNED: std::sync::Once = std::sync::Once::new();
        if hw_signer::sealed::parts(&file).is_ok_and(|p| p.kem.is_none()) {
            WARNED.call_once(|| eprintln!(
                "warning: {} is sealed to the enclave's P-256 key alone (a file made before 2026-12-12): on the day P-256 \
                 falls, a copy of it opens without the enclave. Replace the key: `key second` for a new one, then \
                 `permission rotate --old-id <this permission's id> {}` with it in the config (experimental/hybrid/MIGRATION.md)",
                path.display(),
                crate::chain::ROTATE_BRAKES
            ));
        }
        hw_signer::secure_enclave::unseal(&file).with_context(|| format!("opening the sealed second key {}", path.display()))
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
///
/// With `mldsa65` the Secure Enclave makes and holds the key itself, under
/// `label`: nothing leaves it but the public key.
#[cfg(feature = "hybrid-experimental")]
pub fn create_second(scheme: &str, out: Option<&std::path::Path>, label: Option<&str>) -> Result<()> {
    let scheme = match scheme {
        "leansphincs" => Scheme::Leansphincs,
        "mldsa65" => Scheme::Mldsa65,
        "slhdsa" => Scheme::Slhdsa,
        other => anyhow::bail!("the scheme {other:?} is not one this build knows: `leansphincs`, `mldsa65`, `slhdsa`"),
    };
    if scheme == Scheme::Mldsa65 {
        let Some(label) = label else { anyhow::bail!("an `mldsa65` key is made by the Secure Enclave under a label: `--label <label>`") };
        if out.is_some() {
            anyhow::bail!("an `mldsa65` key stays in the Secure Enclave: there is no file to write (`--out`)");
        }
        return create_enclave_key(label);
    }
    let Some(out) = out else { anyhow::bail!("a `{}` key is sealed into a file: `--out <file>`", scheme.name()) };
    if label.is_some() {
        anyhow::bail!("a `{}` key is sealed into a file (`--out`), not held under a label", scheme.name());
    }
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
        let key = SecondKey { scheme, held: Held::Seed(seed) };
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
        println!("config:         \"secondKey\": {{\"scheme\": \"{}\", \"sealed\": \"{}\"}}", scheme.name(), out.display());
        eprintln!("The seed is in no other place: this file and this machine's Secure Enclave open it, while the machine is unlocked.");
        eprintln!("{}", match scheme {
            Scheme::Slhdsa => "One key may sign up to 2^64 messages. Its signatures are checked on chain on Arc only, by Arc's own precompile (SlhDsaArcCheck).",
            _ => "One key signs at most 2^30 messages.",
        });
        Ok(())
    }
    #[cfg(not(all(feature = "secure-enclave", target_os = "macos")))]
    {
        let _ = scheme;
        anyhow::bail!("a second key is sealed to an Apple Secure Enclave, the one chip this experiment seals to: this build has no `secure-enclave` feature, or is not on macOS")
    }
}

/// `key second --scheme mldsa65 --label <label>`: the Secure Enclave makes an
/// ML-DSA-65 key and keeps it under the label.
#[cfg(feature = "hybrid-experimental")]
fn create_enclave_key(label: &str) -> Result<()> {
    #[cfg(all(feature = "secure-enclave", target_os = "macos"))]
    {
        use anyhow::Context;
        let key = hw_signer::secure_enclave::MlDsa65Key::create(label).context("making the ML-DSA-65 key in the Secure Enclave")?;
        println!("second key:     ML-DSA-65, {} bytes, keccak256 {}", key.public_key().len(), keccak256(key.public_key()));
        println!("held by:        this Mac's Secure Enclave, label {label}");
        println!("config:         {{\"scheme\": \"mldsa65\", \"secureEnclave\": \"{label}\"}}");
        eprintln!("The key never leaves the enclave; it signs while this Mac is unlocked.");
        Ok(())
    }
    #[cfg(not(all(feature = "secure-enclave", target_os = "macos")))]
    {
        anyhow::bail!(
            "an `mldsa65` key ({label}) is made by an Apple Secure Enclave: this build has no `secure-enclave` feature, or is not on macOS. \
             The other scheme, `--scheme leansphincs` (a seed, cheaper to check on chain), is sealed to a Secure Enclave too: \
             on a machine without one, only a test build takes a second key, as a seed in the config (`secondKey.software`)"
        )
    }
}

/// What a second key signs once before `HybridSigner` installs the pair: the
/// module's `installDigest`, which names the chain, the module, the account,
/// the permission and both keys. A second key that cannot sign would lock
/// the permission it is installed for.
#[cfg(feature = "hybrid-experimental")]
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
#[cfg(feature = "hybrid-experimental")]
pub fn install_data(key: &PublicKey, second_key: &[u8], proof: &[u8]) -> Bytes {
    (B256::from(key.x), B256::from(key.y), Bytes::copy_from_slice(second_key), Bytes::copy_from_slice(proof)).abi_encode_params().into()
}

/// The agent's ERC-1271 signature of a message for the account (an order, an
/// x402 payment) under its permission: with a second key, both signatures of
/// the Kernel-wrapped hash, as `HybridSigner.checkSignature` takes them.
#[cfg(feature = "hybrid-experimental")]
pub fn message_signature(second: Option<&SecondKeySpec>, perm: PermissionId, sig: &Signature, wrapped: &B256) -> Result<Bytes> {
    match second {
        None => Ok(owner_core::kernel::permission_1271_signature(perm, sig)),
        Some(spec) => {
            let key = SecondKey::open(spec)?;
            let public = key.public_key()?;
            let second_signature = key.sign(wrapped)?;
            Ok(owner_core::kernel::permission_1271_signature_of(perm, &both_signatures(sig, &public, &second_signature)))
        }
    }
}

/// The pair's two signatures of one hash, as the hybrid modules take them:
/// `abi.encode(r, s, second key, second signature)`.
#[cfg(feature = "hybrid-experimental")]
pub fn both_signatures(signature: &Signature, second_key: &[u8], second_signature: &[u8]) -> Bytes {
    (B256::from(signature.r), B256::from(signature.s), Bytes::copy_from_slice(second_key), Bytes::copy_from_slice(second_signature))
        .abi_encode_params()
        .into()
}
