// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {ISecondCheck} from "./ISecondCheck.sol";

/// @title SlhDsaArcCheck - SLH-DSA-SHA2-128s, through Arc's own precompile, as the hybrid's second scheme
/// @notice AN EXPERIMENT, for Arc only (docs/POST_QUANTUM.md). SLH-DSA (FIPS 205, SPHINCS+ as NIST
/// standardized it) is a hash-based scheme: it rests on SHA-256 and on no curve. Arc verifies it in a
/// precompile of its own, so a check costs about 230,000 gas where the ML-DSA-65 check, run as contract
/// code, costs millions. The precompile's interface in Circle's node calls it experimental and advises
/// pairing it with a classical signature, which is what the hybrid always does.
/// @dev The precompile and its interface: `verifySlhDsaSha2128s(bytes vk, bytes message, bytes sig)`
/// returns (bool), at `0x1800000000000000000000000000000000000004`, 230,000 gas plus 6 per 32-byte word of
/// message (`contracts/src/pq/IPQ.sol` of circlefin/arc-node at
/// 205c9f2ef05b809e8fbf0026fae990075b122043). The key is SLH-DSA's 32 bytes and the signature its 7,856.
/// The message is the 32-byte hash, signed in FIPS 205's pure mode with an empty context. On a chain
/// without the precompile the address answers nothing, so the check answers false: it never accepts
/// there. It holds no state and reads none of its own, and never reverts: a malformed key or signature,
/// a precompile that reverts or answers anything but a boolean, all answer false.
contract SlhDsaArcCheck is ISecondCheck {
    /// Arc's post-quantum signature precompile.
    address public constant PRECOMPILE = 0x1800000000000000000000000000000000000004;
    /// SLH-DSA-SHA2-128s: `PK.seed ‖ PK.root`, 16 bytes each.
    uint256 public constant PUBLIC_KEY_BYTES = 32;
    /// SLH-DSA-SHA2-128s: the randomizer, the FORS signature and the hypertree signature.
    uint256 public constant SIGNATURE_BYTES = 7856;

    /// `verifySlhDsaSha2128s(bytes,bytes,bytes)`, the precompile's only function.
    bytes4 internal constant VERIFY = bytes4(keccak256("verifySlhDsaSha2128s(bytes,bytes,bytes)"));

    /// @inheritdoc ISecondCheck
    function verify(bytes32 hash, bytes calldata publicKey, bytes calldata signature)
        external
        view
        override
        returns (bool ok)
    {
        if (publicKey.length != PUBLIC_KEY_BYTES || signature.length != SIGNATURE_BYTES) return false;
        (bool success, bytes memory answer) =
            PRECOMPILE.staticcall(abi.encodeWithSelector(VERIFY, publicKey, abi.encodePacked(hash), signature));
        // exactly one word, and that word exactly 1: no other answer counts as yes
        return success && answer.length == 32 && uint256(bytes32(answer)) == 1;
    }
}
