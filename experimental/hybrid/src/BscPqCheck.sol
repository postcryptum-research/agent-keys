// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {ISecondCheck} from "./ISecondCheck.sol";

/// @title BscPqCheck - ML-DSA-65 or SLH-DSA-SHA2-128s, through BNB Smart Chain's precompiles, as the hybrid's second scheme
/// @notice AN EXPERIMENT, for BNB Smart Chain from its Hooke hard fork (BEP-736; docs/POST_QUANTUM.md). The chain
/// verifies ML-DSA-65 (FIPS 204) at `0x0000000000000000000000000000000000000071` for 9,000 gas and SLH-DSA-SHA2-128s
/// (FIPS 205) at `0x0000000000000000000000000000000000000072` for 30,000, where the ML-DSA-65 check run as contract
/// code costs millions. One instance checks one scheme, chosen at construction by the precompile's address.
/// @dev BEP-736: the input is `publicKey ‖ message ‖ signature`, no selector, no lengths, no padding; the message is
/// the 32-byte hash, verified in the standard's pure mode with an empty context; the answer is one 32-byte word, 1 for
/// a valid signature and 0 otherwise, never a revert. Both lengths are held here: the parts are joined without
/// lengths, so another length would move the borders between them. Only one word that is exactly 1 is yes (BEP-736,
/// §4.5 and §7). Before Hooke, and on every other chain, the address holds no code and answers nothing: no. It holds
/// no state and reads none, and never reverts.
contract BscPqCheck is ISecondCheck {
    error NotAPrecompile(address precompile);

    /// BEP-736's ML-DSA-65 precompile, `MLDSA65VERIFY`.
    address public constant ML_DSA_65 = 0x0000000000000000000000000000000000000071;
    /// BEP-736's SLH-DSA-SHA2-128s precompile, `SLHDSASHA2128SVERIFY`.
    address public constant SLH_DSA_SHA2_128S = 0x0000000000000000000000000000000000000072;

    /// @notice The precompile asked: one of the two above.
    address public immutable PRECOMPILE;
    /// @notice The scheme's public key: 1,952 bytes for ML-DSA-65, 32 for SLH-DSA-SHA2-128s.
    uint256 public immutable PUBLIC_KEY_BYTES;
    /// @notice The scheme's signature: 3,309 bytes for ML-DSA-65, 7,856 for SLH-DSA-SHA2-128s.
    uint256 public immutable SIGNATURE_BYTES;

    /// @param precompile `ML_DSA_65` or `SLH_DSA_SHA2_128S`.
    constructor(address precompile) {
        if (precompile == ML_DSA_65) (PUBLIC_KEY_BYTES, SIGNATURE_BYTES) = (1952, 3309);
        else if (precompile == SLH_DSA_SHA2_128S) (PUBLIC_KEY_BYTES, SIGNATURE_BYTES) = (32, 7856);
        else revert NotAPrecompile(precompile);
        PRECOMPILE = precompile;
    }

    /// @inheritdoc ISecondCheck
    function verify(bytes32 hash, bytes calldata publicKey, bytes calldata signature)
        external
        view
        override
        returns (bool ok)
    {
        if (publicKey.length != PUBLIC_KEY_BYTES || signature.length != SIGNATURE_BYTES) return false;
        (bool called, bytes memory answer) = PRECOMPILE.staticcall(abi.encodePacked(publicKey, hash, signature));
        // exactly one word, and that word exactly 1: an empty answer, where no precompile is, is no
        return called && answer.length == 32 && uint256(bytes32(answer)) == 1;
    }
}
