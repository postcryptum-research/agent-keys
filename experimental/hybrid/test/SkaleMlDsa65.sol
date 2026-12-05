// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {ISecondCheck} from "../src/ISecondCheck.sol";
import {MLDSA} from "../third_party/skale-mldsa-solidity/src/MLDSA.sol";
import {ML_DSA_65} from "../third_party/skale-mldsa-solidity/src/IMLDSAVerifier.sol";

/// The second verifier of ML-DSA-65, for comparison: the library of
/// `skalenetwork/mldsa-solidity`, with the key passed in the call and nothing
/// registered beforehand. As the hybrid's second check, and for any message.
contract SkaleMlDsa65 is ISecondCheck {
    function verify(bytes32 hash, bytes calldata publicKey, bytes calldata signature) external view returns (bool) {
        return MLDSA.verify(ML_DSA_65, publicKey, abi.encodePacked(hash), signature);
    }

    function verifyMessage(bytes calldata publicKey, bytes calldata message, bytes calldata signature)
        external
        view
        returns (bool)
    {
        return MLDSA.verify(ML_DSA_65, publicKey, message, signature);
    }

    /// The standard's internal form, which NIST's vectors are checked through: the message as
    /// the signer formats it, the context already inside.
    function verifyInternal(bytes calldata publicKey, bytes calldata formatted, bytes calldata signature)
        external
        view
        returns (bool)
    {
        return MLDSA.verifyInternal(ML_DSA_65, publicKey, formatted, signature);
    }
}
