// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {P256} from "solady/utils/P256.sol";
import {P256Point} from "agent-keys/P256Point.sol";
import {ISecondCheck} from "./ISecondCheck.sol";

/// @title HybridCheck - both signatures, or nothing
/// @notice AN EXPERIMENT. What the hybrid validator and the hybrid signer
/// share: a pair of keys (a P-256 point and the hash of a second scheme's
/// public key), the check that a hash carries the signatures of both, and
/// the check a pair passes before it is installed.
/// @dev The second scheme is fixed at deployment (`SECOND`). ERC-7562: the
/// account stores the second key's hash, never the key, which may be
/// thousands of bytes and could not live in the account's own storage; each
/// signature carries the key. `SECOND` is called by STATICCALL and keeps no
/// state.
abstract contract HybridCheck {
    /// @notice The second scheme's check.
    ISecondCheck public immutable SECOND;

    /// @dev `second` is `keccak256` of the second public key.
    struct Keys {
        bytes32 x;
        bytes32 y;
        bytes32 second;
    }

    error NoSecondCheck();
    error InvalidPublicKey();
    error InvalidSecondKey();
    /// @dev The second key did not sign the install digest: a key that
    /// cannot sign would lock what it is installed for.
    error SecondKeyDidNotSign();

    /// @param second The second scheme's check; it must hold code.
    constructor(ISecondCheck second) {
        if (address(second).code.length == 0) revert NoSecondCheck();
        SECOND = second;
    }

    /// @dev A pair before it is installed: the point on the curve, a second
    /// key that is there, and that key's signature of `digest`, which names
    /// where the pair is installed.
    /// @param digest What the second key signed for this install.
    /// @param x The P-256 key's x.
    /// @param y The P-256 key's y.
    /// @param secondKey The second public key.
    /// @param proof The second key's signature of `digest`.
    function _checkPair(bytes32 digest, bytes32 x, bytes32 y, bytes memory secondKey, bytes memory proof)
        internal
        view
    {
        if (!P256Point.isOnCurve(x, y)) revert InvalidPublicKey();
        if (secondKey.length == 0) revert InvalidSecondKey();
        if (!SECOND.verify(digest, secondKey, proof)) revert SecondKeyDidNotSign();
    }

    /// @dev Both, or nothing. `signature` is
    /// `abi.encode(r, s, secondKey, secondSignature)`. A signature that does
    /// not decode is a refusal, not a revert.
    /// @param hash What both keys signed.
    /// @param signature The two signatures and the second key.
    /// @param key The pair installed.
    /// @return Whether `hash` carries both signatures of the pair.
    function _both(bytes32 hash, bytes calldata signature, Keys memory key) internal view returns (bool) {
        if (key.x == 0) return false;
        (bool shaped, bytes32 r, bytes32 s, bytes calldata secondKey, bytes calldata secondSignature) =
            _split(signature);
        if (!shaped) return false;
        if (keccak256(secondKey) != key.second) return false;
        if (!P256.verifySignature(hash, r, s, key.x, key.y)) return false;
        // A check that reverts, or answers with anything but the one word `true`, refuses. Called
        // at the low level: decoding another answer as a bool would revert here.
        (bool answered, bytes memory answer) =
            address(SECOND).staticcall(abi.encodeCall(ISecondCheck.verify, (hash, secondKey, secondSignature)));
        return answered && answer.length == 32 && uint256(bytes32(answer)) == 1;
    }

    /// @dev `abi.encode(bytes32 r, bytes32 s, bytes secondKey, bytes secondSignature)`,
    /// read without `abi.decode`, which reverts on a malformed input: the two
    /// offsets must point inside the data and each length must fit.
    function _split(bytes calldata signature)
        internal
        pure
        returns (bool shaped, bytes32 r, bytes32 s, bytes calldata secondKey, bytes calldata secondSignature)
    {
        secondKey = signature[0:0];
        secondSignature = signature[0:0];
        if (signature.length < 192) return (false, 0, 0, secondKey, secondSignature);
        r = bytes32(signature[0:32]);
        s = bytes32(signature[32:64]);
        uint256 keyAt = uint256(bytes32(signature[64:96]));
        uint256 sigAt = uint256(bytes32(signature[96:128]));
        bool ok;
        (ok, secondKey) = _bytesAt(signature, keyAt);
        if (!ok) return (false, 0, 0, secondKey, secondSignature);
        (ok, secondSignature) = _bytesAt(signature, sigAt);
        if (!ok) return (false, 0, 0, secondKey, secondSignature);
        shaped = true;
    }

    /// @dev The `bytes` whose length word is at `offset` in `data`, if it lies inside.
    function _bytesAt(bytes calldata data, uint256 offset) internal pure returns (bool ok, bytes calldata value) {
        value = data[0:0];
        if (offset > data.length || data.length - offset < 32) return (false, value);
        uint256 length = uint256(bytes32(data[offset:offset + 32]));
        uint256 start = offset + 32;
        if (length > data.length - start) return (false, value);
        return (true, data[start:start + length]);
    }
}
