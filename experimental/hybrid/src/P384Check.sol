// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {ISecondCheck} from "./ISecondCheck.sol";
import {ECDSA384} from "../third_party/solarity-solidity-lib/contracts/libs/crypto/ECDSA384.sol";

/// @title P384Check - ECDSA on P-384 as the hybrid's second scheme
/// @notice AN EXPERIMENT, and a switch, not a default (docs/POST_QUANTUM.md). A second curve,
/// larger than P-256, which some hardware key stores sign (a YubiKey's PIV, many TPMs). It would
/// hold against a classical attack that breaks 256-bit curves and not 384-bit ones; it gives
/// nothing against a quantum computer, and if every curve is counted as broken it gives nothing
/// either. The check is the `ECDSA384` library of Solarity's solidity-lib (MIT; its audit does not
/// cover this file), about 8.8 million gas a call since Fusaka priced MODEXP higher.
/// @dev The key is `x ‖ y`, 48 bytes each; the signature `r ‖ s`, 48 bytes each, `s` in the lower
/// half of the order (the library refuses the upper half: a signer normalises, as for P-256). The
/// message is the 32-byte hash taken as the integer ECDSA takes when a hash is shorter than the
/// curve's order, which is what a standard signer does with a 32-byte prehashed digest. The curve's
/// parameters are constants: it holds no state and reads none.
contract P384Check is ISecondCheck {
    /// `x ‖ y`, 48 bytes each.
    uint256 public constant PUBLIC_KEY_BYTES = 96;
    /// `r ‖ s`, 48 bytes each.
    uint256 public constant SIGNATURE_BYTES = 96;

    /// @inheritdoc ISecondCheck
    function verify(bytes32 hash, bytes calldata publicKey, bytes calldata signature)
        external
        view
        override
        returns (bool ok)
    {
        if (publicKey.length != PUBLIC_KEY_BYTES || signature.length != SIGNATURE_BYTES) return false;
        return ECDSA384.verify(_curve(), abi.encodePacked(hash), signature, publicKey);
    }

    /// NIST P-384 (FIPS 186-5, SEC 2's secp384r1).
    function _curve() private pure returns (ECDSA384.Parameters memory) {
        return ECDSA384.Parameters({
            a: hex"fffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffeffffffff0000000000000000fffffffc",
            b: hex"b3312fa7e23ee7e4988e056be3f82d19181d9c6efe8141120314088f5013875ac656398d8a2ed19d2a85c8edd3ec2aef",
            gx: hex"aa87ca22be8b05378eb1c71ef320ad746e1d3b628ba79b9859f741e082542a385502f25dbf55296c3a545e3872760ab7",
            gy: hex"3617de4a96262c6f5d9e98bf9292dc29f8f41dbd289a147ce9da3113b5f0b8c00a60b1ce1d7e819d7a431d7c90ea0e5f",
            p: hex"fffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffeffffffff0000000000000000ffffffff",
            n: hex"ffffffffffffffffffffffffffffffffffffffffffffffffc7634d81f4372ddf581a0db248b0a77aecec196accc52973"
        });
    }
}
