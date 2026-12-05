// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {ISecondCheck} from "./ISecondCheck.sol";

/// @title MlDsa65Check - ML-DSA-65 as the hybrid's second scheme
/// @notice AN EXPERIMENT. The second check of the hybrid for ML-DSA-65
/// (FIPS 204), the lattice scheme some hardware key stores sign. It checks
/// nothing itself: it hands the key, the signature and the hash to a
/// verifier and takes its one word.
/// @dev The verifier has the interface proposed for a built-in ML-DSA check
/// (EIP-8355): the call's data is `publicKey ‖ signature ‖ message`, the
/// answer one word, 1 for a valid signature. The message is the 32-byte
/// hash itself, signed as pure ML-DSA with an empty context, which is what
/// a standard signer does with those 32 bytes. Both lengths are held here:
/// the three parts are joined without lengths, so another length would move
/// the borders between them. It holds no state and reads none.
contract MlDsa65Check is ISecondCheck {
    error NoVerifier();

    /// The length of an ML-DSA-65 public key (FIPS 204, table 2).
    uint256 public constant PUBLIC_KEY_BYTES = 1952;
    /// The length of an ML-DSA-65 signature (FIPS 204, table 2).
    uint256 public constant SIGNATURE_BYTES = 3309;

    /// @notice The verifier asked: a contract. A built-in check would take the same call, but
    /// holds no code at its address, so the constructor's test would have to go for it.
    address public immutable VERIFIER;

    /// @param verifier The verifier; it must hold code.
    constructor(address verifier) {
        if (verifier.code.length == 0) revert NoVerifier();
        VERIFIER = verifier;
    }

    /// @inheritdoc ISecondCheck
    function verify(bytes32 hash, bytes calldata publicKey, bytes calldata signature)
        external
        view
        override
        returns (bool ok)
    {
        if (publicKey.length != PUBLIC_KEY_BYTES || signature.length != SIGNATURE_BYTES) return false;
        (bool called, bytes memory answer) = VERIFIER.staticcall(abi.encodePacked(publicKey, signature, hash));
        return called && answer.length == 32 && uint256(bytes32(answer)) == 1;
    }
}
