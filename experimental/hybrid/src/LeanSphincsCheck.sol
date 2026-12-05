// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {ISecondCheck} from "./ISecondCheck.sol";

/// @title LeanSphincsCheck - a hash-based signature as the hybrid's second scheme
/// @notice AN EXPERIMENT. Verifies leanSPHINCS, the stateless hash-based
/// scheme that the draft of EIP-8141 names for accounts, as the
/// `Cryptography/Sphincs` module of `ethereum/EthLib` fixes it at commit
/// `f0e41b61ed6349f7ae35e8a4528c7da847bf27a8`. The draft makes it a check
/// of the protocol itself; this is the same check as a contract, so that it
/// can stand behind the hybrid today.
/// @dev The scheme is SLH-DSA (FIPS 205) on Keccak-256 with these parts:
///  - every hash is `Th(PK.seed, ADRS, M)`: the first 16 bytes of
///    `keccak256(PK.seed ‖ ADRS ‖ M)`, with a 32-byte address
///    `layer(4) ‖ tree(12) ‖ type(4) ‖ key(4) ‖ word(4) ‖ word(4)`;
///  - the message's digest picks a bottom key (26 bits) and one leaf in each
///    of 24 FORS trees of 1024 leaves; the 24 openings give a FORS key;
///  - three layers of one-time keys, in trees of heights 8, 8 and 10: the
///    bottom key signs the FORS key, the middle one the bottom tree's root,
///    the top one the middle tree's root; the top tree's root is the key's;
///  - the one-time signature is WOTS+C: 64 chains of 4 positions, and a
///    counter in the signature in place of a checksum, such that the 64
///    digits of what is signed sum to 128.
/// A public key is `PK.seed(16) ‖ PK.root(16)`. A signature is 7740 bytes:
/// `randomizer(16) ‖ 24 × [secret(16) ‖ 10 siblings] ‖ bottom ‖ middle ‖
/// top`, a layer being `counter(4) ‖ 64 chain values ‖ its siblings`.
/// Verification makes 491 hash calls, whatever is signed. It reads no state.
contract LeanSphincsCheck is ISecondCheck {
    /// The length of a public key.
    uint256 public constant PUBLIC_KEY_BYTES = 32;
    /// The length of a signature.
    uint256 public constant SIGNATURE_BYTES = 7740;

    /// @inheritdoc ISecondCheck
    function verify(bytes32 hash, bytes calldata publicKey, bytes calldata signature)
        external
        pure
        override
        returns (bool ok)
    {
        if (publicKey.length != PUBLIC_KEY_BYTES || signature.length != SIGNATURE_BYTES) return false;
        assembly ("memory-safe") {
            // Up a tree from a node at index `j`: `height` siblings read from the signature at `at`.
            // `head` is the address without its last two words, which are the height and the index
            // of the node hashed: kappa * 2^(10 - height) + index for FORS tree `kappa`, the index
            // alone for a layer's tree (kappa 0).
            function climb(small, head, node, j, at, height, kappa) -> out {
                for { let z := 1 } iszero(gt(z, height)) { z := add(z, 1) } {
                    let sibling := shr(128, calldataload(at))
                    at := add(at, 16)
                    switch and(j, 1)
                    case 0 {
                        mstore(add(small, 48), shl(128, node))
                        mstore(add(small, 64), shl(128, sibling))
                    }
                    default {
                        mstore(add(small, 48), shl(128, sibling))
                        mstore(add(small, 64), shl(128, node))
                    }
                    j := shr(1, j)
                    mstore(add(small, 16), or(head, or(shl(32, z), add(shl(sub(10, z), kappa), j))))
                    node := shr(128, keccak256(small, 80))
                }
                out := node
            }

            // FORS, under the bottom key the digest picked (`base`): each opening's secret is a
            // leaf, ten siblings lead to its tree's root, and the 24 roots hash to the FORS key.
            function fors(small, base, sig, digest) -> out {
                for { let kappa := 0 } lt(kappa, 24) { kappa := add(kappa, 1) } {
                    let opening := add(add(sig, 16), mul(kappa, 176))
                    let j := and(shr(sub(246, mul(kappa, 10)), digest), 0x3ff)
                    // the leaf: type 3, height 0, index kappa * 1024 + j
                    mstore(add(small, 16), or(base, or(shl(96, 3), add(shl(10, kappa), j))))
                    calldatacopy(add(small, 48), opening, 16)
                    out := climb(
                        small,
                        or(base, shl(96, 3)),
                        shr(128, keccak256(small, 64)),
                        j,
                        add(opening, 16),
                        10,
                        kappa
                    )
                    mstore(add(add(small, 0xb0), shl(4, kappa)), shl(128, out))
                }
                // the FORS key: type 4, over the 24 roots
                mstore(add(small, 0x90), or(base, shl(96, 4)))
                out := shr(128, keccak256(add(small, 0x80), 432))
            }

            // The 64 chains of a one-time key, each from the signature's value at the position its
            // digit names to the chain's end (type 0). The ends go to the wide buffer; the digits'
            // sum comes back.
            function chains(small, base, at, digits) -> sum {
                for { let i := 0 } lt(i, 64) { i := add(i, 1) } {
                    let x := and(shr(sub(126, shl(1, i)), digits), 3)
                    sum := add(sum, x)
                    let value := shr(128, calldataload(add(add(at, 4), shl(4, i))))
                    for {} lt(x, 3) { x := add(x, 1) } {
                        mstore(add(small, 16), or(base, or(shl(32, i), x)))
                        mstore(add(small, 48), shl(128, value))
                        value := shr(128, keccak256(small, 64))
                    }
                    mstore(add(add(small, 0xb0), shl(4, i)), shl(128, value))
                }
            }

            // One layer: the key `base` names signs `node`. Answers its tree's root, and whether
            // the counter makes what is signed a codeword: 64 digits of two bits that sum to 128.
            function layerRoot(small, base, at, height, node) -> out, good {
                // the encoding: type 7, over what is signed and the counter
                mstore(add(small, 16), or(base, shl(96, 7)))
                mstore(add(small, 48), shl(128, node))
                calldatacopy(add(small, 64), at, 4)
                good := eq(chains(small, base, at, shr(128, keccak256(small, 68))), 128)
                // the one-time key: type 1, over the 64 chain ends
                mstore(add(small, 0x90), or(base, shl(96, 1)))
                out := shr(128, keccak256(add(small, 0x80), 1072))
                // up the layer's tree: type 2, with no key in the address
                out := climb(
                    small,
                    or(and(base, not(shl(64, 0xffffffff))), shl(96, 2)),
                    out,
                    and(shr(64, base), 0xffffffff),
                    add(at, 1028),
                    height,
                    0
                )
            }

            // Two buffers past the free memory pointer, used and not kept. `small` hashes a payload
            // of up to 32 bytes: PK.seed at 0, the address at 16, the payload at 48. The wide one,
            // 128 bytes on, has the same head and a payload of up to 1024 bytes at 0xb0: the 24
            // FORS roots, or the 64 chain ends.
            let small := mload(0x40)
            let key := calldataload(publicKey.offset)

            // The digest: the first 34 bytes of two hashes of
            // randomizer ‖ PK.seed ‖ PK.root ‖ message ‖ a 4-byte count
            calldatacopy(small, signature.offset, 16)
            mstore(add(small, 16), key)
            mstore(add(small, 48), hash)
            mstore(add(small, 80), 0)
            let digest := keccak256(small, 84)
            mstore8(add(small, 83), 1)
            let idx := keccak256(small, 84)
            // Bytes 30 to 32 are the bottom tree's index, 18 bits of them, and byte 33 is the leaf
            // in it: together the index of the bottom key, 26 bits
            idx := or(shl(8, and(or(shl(8, and(digest, 0xffff)), shr(248, idx)), 0x3ffff)), and(shr(240, idx), 0xff))

            // PK.seed heads both buffers from here on; the address is written before each hash
            mstore(small, and(key, not(0xffffffffffffffffffffffffffffffff)))
            mstore(add(small, 0x80), and(key, not(0xffffffffffffffffffffffffffffffff)))

            // The bottom key signs the FORS key, the middle key the bottom tree's root, the top key
            // the middle tree's root. A key on a layer: the tree is the index above the layer's own
            // bits, the leaf is those bits.
            let node := fors(small, or(shl(128, shr(8, idx)), shl(64, and(idx, 0xff))), signature.offset, digest)
            let good
            node, good :=
                layerRoot(
                small,
                or(shl(128, shr(8, idx)), shl(64, and(idx, 0xff))),
                add(signature.offset, 4240),
                8,
                node
            )
            ok := good
            node, good :=
                layerRoot(
                small,
                or(shl(224, 1), or(shl(128, shr(16, idx)), shl(64, and(shr(8, idx), 0xff)))),
                add(signature.offset, 5396),
                8,
                node
            )
            ok := and(ok, good)
            node, good :=
                layerRoot(small, or(shl(224, 2), shl(64, shr(16, idx))), add(signature.offset, 6552), 10, node)
            // the top tree's root is the key's
            ok := and(and(ok, good), eq(node, and(key, 0xffffffffffffffffffffffffffffffff)))
        }
    }
}
