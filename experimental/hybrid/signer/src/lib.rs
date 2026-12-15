//! A signer of leanSPHINCS outside the EVM: key generation and signing as the
//! `Cryptography/Sphincs` module of `ethereum/EthLib` defines them (commit
//! f0e41b61ed6349f7ae35e8a4528c7da847bf27a8), the scheme `LeanSphincsCheck`
//! verifies on chain. The specification's known answers hold it to the scheme
//! byte for byte (`tests/known_answers.rs`).
//!
//! An experiment, like the folder it is in: not audited, in no tool. The
//! secret is the 32-byte seed, which the caller holds; nothing here stores it.
//! One key must never sign more than 2^30 messages.
//!
//! Every hash is `Th(PK.seed, ADRS, M)`, the first 16 bytes of
//! `keccak256(PK.seed ‖ ADRS ‖ M)`. An address is 32 bytes:
//! `layer(4) ‖ tree(12) ‖ type(4) ‖ key(4) ‖ word(4) ‖ word(4)`, big-endian.
//!
//! A message picks one FORS instance of 24 trees of 1024 leaves. Three layers
//! of one-time keys (WOTS+C: 64 chains of four positions, the digits summing
//! to 128) sign upwards: the bottom key signs the FORS key, the middle key the
//! bottom tree's root, the top key the middle tree's root. The top tree's
//! root is the public key's. The layers' trees have heights 8, 8 and 10.

use sha3::{Digest, Keccak256};

pub mod slh_dsa;

/// The secret seed `SK.seed`, the whole secret key.
pub const SEED_BYTES: usize = 32;
/// What is signed: 32 bytes.
pub const MESSAGE_BYTES: usize = 32;
/// The public key: `PK.seed(16) ‖ PK.root(16)`.
pub const PUBLIC_KEY_BYTES: usize = 32;
/// The signature: `randomizer(16) ‖ FORS(4224) ‖ bottom(1156) ‖ middle(1156) ‖ top(1188)`.
pub const SIGNATURE_BYTES: usize = 7740;

const N: usize = 16;
type Node = [u8; N];

/// Hashed before the seed, so no other scheme derives from the same bytes.
const TAG: &[u8] = b"leanSPHINCS";

// The types of an address.
const WOTS_HASH: u32 = 0;
const WOTS_PK: u32 = 1;
const TREE: u32 = 2;
const FORS_TREE: u32 = 3;
const FORS_ROOTS: u32 = 4;
const WOTS_PRF: u32 = 5;
const FORS_PRF: u32 = 6;
const WOTS_ENC: u32 = 7;

const FORS_HEIGHT: u32 = 10;
const FORS_LEAVES: u32 = 1 << FORS_HEIGHT;
const CHAINS: u32 = 64;
/// A chain has four positions: three steps from its start to its end.
const CHAIN_STEPS: u32 = 3;
/// What the 64 digits of a codeword sum to.
const DIGIT_SUM: u32 = 128;
/// The heights of the bottom, the middle and the top layer's trees.
const HEIGHTS: [u32; 3] = [8, 8, 10];

/// Why nothing was signed or derived.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// The seed is not 32 bytes: its length.
    SeedLength(usize),
    /// The message is not 32 bytes: its length.
    MessageLength(usize),
    /// No counter of four bytes gives a codeword. Not expected of any input:
    /// about one encoding in eleven is a codeword.
    NoCodeword,
    /// The SLH-DSA library refused to sign: only a context over 255 bytes
    /// makes it refuse, and none is given, so not expected either.
    Library,
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refusal::SeedLength(n) => write!(f, "the seed must be {SEED_BYTES} bytes, not {n}"),
            Refusal::MessageLength(n) => {
                write!(f, "the message must be {MESSAGE_BYTES} bytes, not {n}")
            }
            Refusal::NoCodeword => write!(f, "no counter gives a codeword"),
            Refusal::Library => write!(f, "the SLH-DSA library refused to sign"),
        }
    }
}

impl std::error::Error for Refusal {}

/// The public key of a seed: `PK.seed ‖ PK.root`.
pub fn public_key(seed: &[u8]) -> Result<[u8; PUBLIC_KEY_BYTES], Refusal> {
    let key = Secret::expand(seed)?;
    let top = key.layer_tree(2, 0, HEIGHTS[2]);
    let mut out = [0u8; PUBLIC_KEY_BYTES];
    out[..N].copy_from_slice(&key.pk_seed);
    out[N..].copy_from_slice(&top.root);
    Ok(out)
}

/// The signature of a 32-byte message: 7740 bytes. Deterministic: the same
/// seed and message give the same bytes.
pub fn sign(seed: &[u8], message: &[u8]) -> Result<Vec<u8>, Refusal> {
    let key = Secret::expand(seed)?;
    let message: &[u8; MESSAGE_BYTES] = message
        .try_into()
        .map_err(|_| Refusal::MessageLength(message.len()))?;
    let top = key.layer_tree(2, 0, HEIGHTS[2]);

    // The randomizer, then the digest: 24 FORS leaves, and which bottom key signs.
    let randomizer = first(&keccak(&[
        &key.sk_prf,
        &key.pk_seed,
        &[0x00, 0x0b],
        TAG,
        message,
    ]));
    let head = keccak(&[
        &randomizer,
        &key.pk_seed,
        &top.root,
        message,
        &0u32.to_be_bytes(),
    ]);
    let tail = keccak(&[
        &randomizer,
        &key.pk_seed,
        &top.root,
        message,
        &1u32.to_be_bytes(),
    ]);
    // The instance's index is 26 bits: 10, 8 and 8, from the 31st byte of the digest on.
    let upper = (u16::from(head[30] & 0x03) << 8) | u16::from(head[31]);
    let (mid, low) = (tail[0], tail[1]);
    let bottom = OneTimeKey {
        layer: 0,
        tree: (u32::from(upper) << 8) | u32::from(mid),
        leaf: u16::from(low),
    };
    let middle = OneTimeKey {
        layer: 1,
        tree: u32::from(upper),
        leaf: u16::from(mid),
    };
    let top_key = OneTimeKey {
        layer: 2,
        tree: 0,
        leaf: upper,
    };

    let mut out = Vec::with_capacity(SIGNATURE_BYTES);
    out.extend_from_slice(&randomizer);
    let fors_key = key.fors(bottom, &head, &mut out);
    let bottom_tree = key.layer_tree(bottom.layer, bottom.tree, HEIGHTS[0]);
    key.sign_layer(bottom, &fors_key, &bottom_tree, &mut out)?;
    let middle_tree = key.layer_tree(middle.layer, middle.tree, HEIGHTS[1]);
    key.sign_layer(middle, &bottom_tree.root, &middle_tree, &mut out)?;
    key.sign_layer(top_key, &middle_tree.root, &top, &mut out)?;
    debug_assert_eq!(out.len(), SIGNATURE_BYTES);
    Ok(out)
}

/// A one-time key's place: its layer, its tree on the layer, its leaf in the tree.
#[derive(Clone, Copy)]
struct OneTimeKey {
    layer: u32,
    tree: u32,
    leaf: u16,
}

/// A hash tree, from the leaves up: `levels[z][j]` is the node of height `z` and index `j`.
struct Tree {
    levels: Vec<Vec<Node>>,
    root: Node,
}

impl Tree {
    /// Appends the siblings on the way from a leaf to the root, from the bottom up.
    fn path(&self, leaf: u16, out: &mut Vec<u8>) {
        let mut j = usize::from(leaf);
        for level in &self.levels {
            out.extend_from_slice(&level[j ^ 1]);
            j >>= 1;
        }
    }
}

/// The seed with what key generation derives from it.
struct Secret<'a> {
    seed: &'a [u8; SEED_BYTES],
    pk_seed: Node,
    sk_prf: [u8; 32],
}

impl<'a> Secret<'a> {
    fn expand(seed: &'a [u8]) -> Result<Self, Refusal> {
        let seed: &[u8; SEED_BYTES] = seed
            .try_into()
            .map_err(|_| Refusal::SeedLength(seed.len()))?;
        Ok(Secret {
            seed,
            pk_seed: first(&keccak(&[TAG, seed, &[0x00]])),
            sk_prf: keccak(&[TAG, seed, &[0x01]]),
        })
    }

    fn th(&self, address: [u8; 32], parts: &[&[u8]]) -> Node {
        let mut hasher = Keccak256::new();
        hasher.update(self.pk_seed);
        hasher.update(address);
        for part in parts {
            hasher.update(part);
        }
        first(&hasher.finalize().into())
    }

    /// A chain's start: a secret derived from the seed (type 5).
    fn chain_start(&self, key: OneTimeKey, chain: u32) -> Node {
        self.th(
            adrs(key.layer, key.tree, WOTS_PRF, u32::from(key.leaf), chain, 0),
            &[self.seed],
        )
    }

    /// One step of a chain, from position `position` to the next (type 0).
    fn chain_step(&self, key: OneTimeKey, chain: u32, position: u32, value: &Node) -> Node {
        self.th(
            adrs(
                key.layer,
                key.tree,
                WOTS_HASH,
                u32::from(key.leaf),
                chain,
                position,
            ),
            &[value],
        )
    }

    /// A leaf of a layer's tree: the hash of the 64 chain ends of its key (type 1).
    fn one_time_public_key(&self, key: OneTimeKey) -> Node {
        let mut ends = Vec::with_capacity(1024);
        for chain in 0..CHAINS {
            let mut value = self.chain_start(key, chain);
            for position in 0..CHAIN_STEPS {
                value = self.chain_step(key, chain, position, &value);
            }
            ends.extend_from_slice(&value);
        }
        self.th(
            adrs(key.layer, key.tree, WOTS_PK, u32::from(key.leaf), 0, 0),
            &[&ends],
        )
    }

    /// The parents of a row of leaves, up to the root. `address` gives the
    /// address of the node of a height and an index.
    fn tree(&self, leaves: Vec<Node>, height: u32, address: impl Fn(u32, u32) -> [u8; 32]) -> Tree {
        let mut levels = Vec::new();
        let mut row = leaves;
        for z in 1..=height {
            let above = (0u32..)
                .zip(row.chunks_exact(2))
                .map(|(j, pair)| self.th(address(z, j), &[&pair[0], &pair[1]]))
                .collect();
            levels.push(std::mem::replace(&mut row, above));
        }
        Tree {
            levels,
            root: row[0],
        }
    }

    /// A layer's tree of one-time keys (its nodes are of type 2).
    fn layer_tree(&self, layer: u32, tree: u32, height: u32) -> Tree {
        let leaves = (0u16..(1u16 << height))
            .map(|leaf| self.one_time_public_key(OneTimeKey { layer, tree, leaf }))
            .collect();
        self.tree(leaves, height, |z, j| adrs(layer, tree, TREE, 0, z, j))
    }

    /// Appends the 24 openings (the leaf's secret, then its ten siblings) and
    /// answers the FORS key. The trees are under the bottom key's address; a
    /// node's index counts across the 24 trees.
    fn fors(&self, bottom: OneTimeKey, digest: &[u8; 32], out: &mut Vec<u8>) -> Node {
        let place = |kind: u32, z: u32, index: u32| {
            adrs(0, bottom.tree, kind, u32::from(bottom.leaf), z, index)
        };
        let mut roots = Vec::with_capacity(384);
        for (kappa, leaf) in (0u32..).zip(fors_leaves(digest)) {
            let first_index = kappa << FORS_HEIGHT;
            let secret = |j: u32| self.th(place(FORS_PRF, 0, first_index | j), &[self.seed]);
            let leaves = (0..FORS_LEAVES)
                .map(|j| self.th(place(FORS_TREE, 0, first_index | j), &[&secret(j)]))
                .collect();
            let tree = self.tree(leaves, FORS_HEIGHT, |z, j| {
                place(FORS_TREE, z, (first_index >> z) | j)
            });
            out.extend_from_slice(&secret(u32::from(leaf)));
            tree.path(leaf, out);
            roots.extend_from_slice(&tree.root);
        }
        self.th(place(FORS_ROOTS, 0, 0), &[&roots])
    }

    /// Appends `counter(4) ‖ 64 chain values ‖ the key's path`: the one-time
    /// signature of `node` and the way from the key to its tree's root. The
    /// counter is the least whose encoding (type 7) is a codeword; chain `i`
    /// is then advanced from its start by its digit.
    fn sign_layer(
        &self,
        key: OneTimeKey,
        node: &Node,
        tree: &Tree,
        out: &mut Vec<u8>,
    ) -> Result<(), Refusal> {
        let address = adrs(key.layer, key.tree, WOTS_ENC, u32::from(key.leaf), 0, 0);
        let (counter, encoding) = (0..=u32::MAX)
            .map(|counter| (counter, self.th(address, &[node, &counter.to_be_bytes()])))
            .find(|(_, encoding)| digits(encoding).map(u32::from).sum::<u32>() == DIGIT_SUM)
            .ok_or(Refusal::NoCodeword)?;
        out.extend_from_slice(&counter.to_be_bytes());
        for (chain, digit) in (0u32..).zip(digits(&encoding)) {
            let mut value = self.chain_start(key, chain);
            for position in 0..u32::from(digit) {
                value = self.chain_step(key, chain, position, &value);
            }
            out.extend_from_slice(&value);
        }
        tree.path(key.leaf, out);
        Ok(())
    }
}

/// `layer(4) ‖ tree(12) ‖ type(4) ‖ key(4) ‖ word(4) ‖ word(4)`. A tree's
/// index is at most 18 bits, so the upper eight bytes of its field are zero.
fn adrs(layer: u32, tree: u32, kind: u32, key: u32, a: u32, b: u32) -> [u8; 32] {
    let mut out = [0u8; 32];
    out[0..4].copy_from_slice(&layer.to_be_bytes());
    out[12..16].copy_from_slice(&tree.to_be_bytes());
    out[16..20].copy_from_slice(&kind.to_be_bytes());
    out[20..24].copy_from_slice(&key.to_be_bytes());
    out[24..28].copy_from_slice(&a.to_be_bytes());
    out[28..32].copy_from_slice(&b.to_be_bytes());
    out
}

fn keccak(parts: &[&[u8]]) -> [u8; 32] {
    let mut hasher = Keccak256::new();
    for part in parts {
        hasher.update(part);
    }
    hasher.finalize().into()
}

fn first(word: &[u8; 32]) -> Node {
    let mut node = [0u8; N];
    node.copy_from_slice(&word[..N]);
    node
}

/// The 64 digits of two bits of an encoding, the most significant first.
fn digits(encoding: &Node) -> impl Iterator<Item = u8> + '_ {
    encoding
        .iter()
        .flat_map(|byte| [byte >> 6, (byte >> 4) & 3, (byte >> 2) & 3, byte & 3])
}

/// The leaf opened in each of the 24 FORS trees: ten bits each, the most
/// significant first, from the first 30 bytes of the digest. Five bytes hold
/// four of them.
fn fors_leaves(digest: &[u8; 32]) -> impl Iterator<Item = u16> + '_ {
    digest[..30].chunks_exact(5).flat_map(|c| {
        [
            (u16::from(c[0]) << 2) | u16::from(c[1] >> 6),
            (u16::from(c[1] & 0x3f) << 4) | u16::from(c[2] >> 4),
            (u16::from(c[2] & 0x0f) << 6) | u16::from(c[3] >> 2),
            (u16::from(c[3] & 0x03) << 8) | u16::from(c[4]),
        ]
    })
}
