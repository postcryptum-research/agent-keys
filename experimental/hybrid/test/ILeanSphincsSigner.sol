// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

/// The tests' signer (`test/LeanSphincsSigner.sol`), which is built through the IR pipeline and
/// so is deployed from its artifact, not imported.
interface ILeanSphincsSigner {
    function publicKey(bytes32 seed) external pure returns (bytes32);

    function sign(bytes32 seed, bytes32 message) external pure returns (bytes memory);

    function signWithoutCodeword(bytes32 seed, bytes32 message, uint256 loose) external pure returns (bytes memory);

    function signUnderAnotherRoot(bytes32 seed, bytes32 message, uint256 flip) external pure returns (bytes memory);
}
