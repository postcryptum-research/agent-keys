// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

/// @title ISecondCheck - the second signature check of a hybrid
/// @notice A hybrid validator accepts an operation only with two signatures
/// over the same hash: the hardware P-256 one, and one of a second scheme
/// that does not rest on that curve. This is the second scheme's check.
/// @dev A check holds no state and reads none: a validator calls it while an
/// operation is validated, where ERC-7562 allows no storage but the
/// account's own. It never reverts on a malformed key or signature: it
/// answers false.
interface ISecondCheck {
    /// @param hash What was signed.
    /// @param publicKey The signer's public key, in the scheme's own encoding.
    /// @param signature The signature, in the scheme's own encoding.
    /// @return ok Whether `signature` is `publicKey`'s signature of `hash`.
    function verify(bytes32 hash, bytes calldata publicKey, bytes calldata signature) external view returns (bool ok);
}
