// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

/// A leanSPHINCS signer for the tests: key generation and signing as the `Cryptography/Sphincs`
/// module of `ethereum/EthLib` defines them (commit f0e41b61ed6349f7ae35e8a4528c7da847bf27a8),
/// so that the tests can sign what they need without a file or a program outside the EVM. It is
/// test code: it rebuilds every tree on each call, about half a million hashes a signature, and
/// the secret is its argument. The specification's known answers hold it to the scheme
/// (`LeanSphincs.t.sol`): the same seed gives the same key, and the same message the same bytes.
///
/// Every hash is `Th(PK.seed, ADRS, M)`, the first 16 bytes of `keccak256(PK.seed ‖ ADRS ‖ M)`.
/// An address is one word: `layer(4) ‖ tree(12) ‖ type(4) ‖ key(4) ‖ word(4) ‖ word(4)`.
/// A tree is kept as a heap: the root at 1, the children of `k` at `2k` and `2k + 1`, so the node
/// of height `z` and index `j` in a tree of height `h` is at `2^(h - z) + j`.
contract LeanSphincsSigner {
    uint256 private constant LOW = 0xffffffffffffffffffffffffffffffff;

    /// The public key of a seed: `PK.seed ‖ PK.root`.
    function publicKey(bytes32 seed) external pure returns (bytes32) {
        (uint256 head,) = _expand(seed);
        uint256[] memory top = _layerTree(head, seed, uint256(2) << 224, 10);
        return bytes32(head | top[1]);
    }

    /// The signature of a 32-byte message: 7740 bytes.
    function sign(bytes32 seed, bytes32 message) external pure returns (bytes memory) {
        return _sign(seed, message, 3, 0);
    }

    /// For a test of the verifier's codeword rule, NOT a signature: the same, but on layer `loose`
    /// (0 bottom, 1 middle, 2 top) the counter is the least whose encoding is not a codeword. All
    /// its hashes fit together, so only that rule refuses it.
    function signWithoutCodeword(bytes32 seed, bytes32 message, uint256 loose) external pure returns (bytes memory) {
        return _sign(seed, message, loose, 0);
    }

    /// For a test of the verifier's last comparison, NOT a signature of the seed's key: the same,
    /// but the digest is taken over a key whose root is the tree's own with the bits of `flip`
    /// changed. Under that claimed key every hash fits, and the trees still lead to their own
    /// root, so only the comparison of the root with the key's refuses it.
    function signUnderAnotherRoot(bytes32 seed, bytes32 message, uint256 flip) external pure returns (bytes memory) {
        return _sign(seed, message, 3, flip);
    }

    function _sign(bytes32 seed, bytes32 message, uint256 loose, uint256 flip)
        private
        pure
        returns (bytes memory signature)
    {
        (uint256 head, bytes32 skPrf) = _expand(seed);
        uint256[] memory top = _layerTree(head, seed, uint256(2) << 224, 10);

        // The randomizer, then the digest: which bottom key signs, and which leaf of each FORS tree
        uint256 rho = uint256(
            keccak256(abi.encodePacked(skPrf, bytes16(bytes32(head)), bytes2(0x000b), "leanSPHINCS", message))
        ) >> 128;
        bytes memory z = abi.encodePacked(bytes16(uint128(rho)), bytes32(head | (top[1] ^ flip)), message);
        uint256 digest = uint256(keccak256(abi.encodePacked(z, uint32(0))));
        uint256 tail = uint256(keccak256(abi.encodePacked(z, uint32(1))));
        uint256 idx = ((((digest & 0xffff) << 8) | (tail >> 248)) & 0x3ffff) << 8 | ((tail >> 240) & 0xff);

        // 7740 bytes, written from the front; each write is a word, so the buffer has one to spare
        signature = new bytes(7772);
        uint256 at;
        assembly ("memory-safe") {
            at := add(signature, 32)
            mstore(at, shl(128, rho))
            at := add(at, 16)
        }

        // FORS under the bottom key: for each of 24 trees the leaf's secret and its ten siblings
        uint256 bottom = ((idx >> 8) << 128) | ((idx & 0xff) << 64);
        uint256 node;
        (at, node) = _fors(head, seed, bottom, digest, at);

        // The three layers: the bottom key signs the FORS key, each next key the tree below it
        uint256[] memory tree = _layerTree(head, seed, (idx >> 8) << 128, 8);
        at = _signLayer(head, seed, bottom, node, tree, loose == 0 ? 0x108 : 8, at);
        node = tree[1];
        tree = _layerTree(head, seed, (uint256(1) << 224) | ((idx >> 16) << 128), 8);
        at = _signLayer(
            head,
            seed,
            (uint256(1) << 224) | ((idx >> 16) << 128) | (((idx >> 8) & 0xff) << 64),
            node,
            tree,
            loose == 1 ? 0x108 : 8,
            at
        );
        node = tree[1];
        _signLayer(head, seed, (uint256(2) << 224) | ((idx >> 16) << 64), node, top, loose == 2 ? 0x10a : 10, at);

        assembly ("memory-safe") {
            mstore(signature, 7740)
        }
    }

    // --- the key's expansion ---

    /// `PK.seed` in the upper half of a word, and `SK.prf`.
    function _expand(bytes32 seed) private pure returns (uint256 head, bytes32 skPrf) {
        head = uint256(keccak256(abi.encodePacked("leanSPHINCS", seed, bytes1(0x00)))) & ~LOW;
        skPrf = keccak256(abi.encodePacked("leanSPHINCS", seed, bytes1(0x01)));
    }

    // --- trees ---

    /// The parents of a heap whose leaves are set. `prefix` is the address of the tree's nodes
    /// without height and index; the index of a FORS tree's node counts across the 24 trees.
    function _parents(uint256[] memory heap, uint256 head, uint256 prefix, uint256 height, uint256 kappa) private pure {
        assembly ("memory-safe") {
            let m := mload(0x40)
            mstore(m, head)
            let slots := add(heap, 32)
            for { let level := 1 } iszero(gt(level, height)) { level := add(level, 1) } {
                let width := shl(sub(height, level), 1)
                for { let j := 0 } lt(j, width) { j := add(j, 1) } {
                    let child := add(slots, shl(5, shl(1, add(width, j))))
                    mstore(add(m, 16), or(prefix, or(shl(32, level), add(shl(sub(10, level), kappa), j))))
                    mstore(add(m, 48), shl(128, mload(child)))
                    mstore(add(m, 64), shl(128, mload(add(child, 32))))
                    mstore(add(slots, shl(5, add(width, j))), shr(128, keccak256(m, 80)))
                }
            }
        }
    }

    /// A layer's tree of one-time keys. `prefix` is the address's layer and tree. A leaf is the
    /// hash of the 64 chain ends of its key (type 1), each chain started from a derived secret
    /// (type 5) and hashed three times (type 0).
    function _layerTree(uint256 head, bytes32 seed, uint256 prefix, uint256 height)
        private
        pure
        returns (uint256[] memory heap)
    {
        uint256 width = 1 << height;
        heap = new uint256[](2 * width);
        assembly ("memory-safe") {
            let m := mload(0x40)
            mstore(m, head)
            mstore(add(m, 0x80), head)
            for { let e := 0 } lt(e, width) { e := add(e, 1) } {
                let base := or(prefix, shl(64, e))
                for { let i := 0 } lt(i, 64) { i := add(i, 1) } {
                    mstore(add(m, 16), or(base, or(shl(96, 5), shl(32, i))))
                    mstore(add(m, 48), seed)
                    let value := shr(128, keccak256(m, 80))
                    for { let mu := 0 } lt(mu, 3) { mu := add(mu, 1) } {
                        mstore(add(m, 16), or(base, or(shl(32, i), mu)))
                        mstore(add(m, 48), shl(128, value))
                        value := shr(128, keccak256(m, 64))
                    }
                    mstore(add(add(m, 0xb0), shl(4, i)), shl(128, value))
                }
                mstore(add(m, 0x90), or(base, shl(96, 1)))
                mstore(add(add(heap, 32), shl(5, add(width, e))), shr(128, keccak256(add(m, 0x80), 1072)))
            }
        }
        _parents(heap, head, prefix | (uint256(2) << 96), height, 0);
    }

    // --- FORS ---

    /// Writes the 24 openings at `at` and answers the FORS key. A leaf of tree `kappa` is the hash
    /// (type 3) of a derived secret (type 6); the leaf opened is the digest's 10 bits for the tree.
    function _fors(uint256 head, bytes32 seed, uint256 bottom, uint256 digest, uint256 at)
        private
        pure
        returns (uint256 next, uint256 key)
    {
        uint256[] memory heap = new uint256[](2048);
        uint256[] memory roots = new uint256[](24);
        for (uint256 kappa; kappa < 24; ++kappa) {
            uint256 leaf = (digest >> (246 - 10 * kappa)) & 0x3ff;
            uint256 secret;
            assembly ("memory-safe") {
                let m := mload(0x40)
                mstore(m, head)
                for { let j := 0 } lt(j, 1024) { j := add(j, 1) } {
                    let index := add(shl(10, kappa), j)
                    mstore(add(m, 16), or(bottom, or(shl(96, 6), index)))
                    mstore(add(m, 48), seed)
                    let value := shr(128, keccak256(m, 80))
                    if eq(j, leaf) { secret := value }
                    mstore(add(m, 16), or(bottom, or(shl(96, 3), index)))
                    mstore(add(m, 48), shl(128, value))
                    mstore(add(add(heap, 32), shl(5, add(1024, j))), shr(128, keccak256(m, 64)))
                }
            }
            _parents(heap, head, bottom | (uint256(3) << 96), 10, kappa);
            roots[kappa] = heap[1];
            assembly ("memory-safe") {
                mstore(at, shl(128, secret))
                at := add(at, 16)
            }
            at = _path(heap, 10, leaf, at);
        }
        assembly ("memory-safe") {
            let m := mload(0x40)
            mstore(m, head)
            mstore(add(m, 16), or(bottom, shl(96, 4)))
            for { let kappa := 0 } lt(kappa, 24) { kappa := add(kappa, 1) } {
                mstore(add(add(m, 48), shl(4, kappa)), shl(128, mload(add(add(roots, 32), shl(5, kappa)))))
            }
            key := shr(128, keccak256(m, 432))
        }
        next = at;
    }

    /// Writes the siblings on the way from leaf `leaf` to the root, from the bottom up.
    function _path(uint256[] memory heap, uint256 height, uint256 leaf, uint256 at) private pure returns (uint256) {
        uint256 k = (1 << height) + leaf;
        for (uint256 level; level < height; ++level) {
            uint256 sibling = heap[k ^ 1];
            assembly ("memory-safe") {
                mstore(at, shl(128, sibling))
                at := add(at, 16)
            }
            k >>= 1;
        }
        return at;
    }

    // --- one layer's signature ---

    /// Writes `counter ‖ 64 chain values ‖ the key's path` at `at`. `base` is the key's address
    /// (layer, tree and leaf); `node` is what it signs. The counter is the least whose encoding
    /// (type 7) is a codeword: 64 digits of two bits that sum to 128. Chain `i` is then advanced
    /// from its start by its digit. `height` is the tree's height, with bit 8 set for the test's
    /// signature without a codeword: then the least counter whose digits do not sum to 128.
    function _signLayer(
        uint256 head,
        bytes32 seed,
        uint256 base,
        uint256 node,
        uint256[] memory tree,
        uint256 height,
        uint256 at
    ) private pure returns (uint256) {
        assembly ("memory-safe") {
            let m := mload(0x40)
            mstore(m, head)
            let digits
            let counter := 0
            for {} 1 { counter := add(counter, 1) } {
                mstore(add(m, 16), or(base, shl(96, 7)))
                mstore(add(m, 48), shl(128, node))
                mstore(add(m, 64), shl(224, counter))
                digits := shr(128, keccak256(m, 68))
                // the sum of the 64 digits of two bits: pairs, then bytes, then all sixteen bytes
                let sum :=
                    add(
                        and(digits, 0x33333333333333333333333333333333),
                        and(shr(2, digits), 0x33333333333333333333333333333333)
                    )
                sum := add(
                    and(sum, 0x0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f),
                    and(shr(4, sum), 0x0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f)
                )
                sum := and(shr(120, mul(sum, 0x01010101010101010101010101010101)), 0xff)
                if xor(eq(sum, 128), shr(8, height)) { break }
            }
            mstore(at, shl(224, counter))
            at := add(at, 4)
            for { let i := 0 } lt(i, 64) { i := add(i, 1) } {
                mstore(add(m, 16), or(base, or(shl(96, 5), shl(32, i))))
                mstore(add(m, 48), seed)
                let value := shr(128, keccak256(m, 80))
                let x := and(shr(sub(126, shl(1, i)), digits), 3)
                for { let mu := 0 } lt(mu, x) { mu := add(mu, 1) } {
                    mstore(add(m, 16), or(base, or(shl(32, i), mu)))
                    mstore(add(m, 48), shl(128, value))
                    value := shr(128, keccak256(m, 64))
                }
                mstore(at, shl(128, value))
                at := add(at, 16)
            }
        }
        return _path(tree, height & 0xff, (base >> 64) & 0xffffffff, at);
    }
}
