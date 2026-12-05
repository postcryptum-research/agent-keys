// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {ISecondCheck} from "../src/ISecondCheck.sol";

/// @notice A STAND-IN for the second scheme, for the tests of the mechanism.
/// NOT post-quantum: it is ECDSA on secp256k1, the one other scheme the test
/// framework can sign with. It stands where the post-quantum check will,
/// behind the same interface: a public key and a signature in the scheme's
/// own encoding, checked without state.
/// The key is `abi.encode(address)`, the signature `abi.encode(r, s, v)`.
contract StandInCheck is ISecondCheck {
    function verify(bytes32 hash, bytes calldata publicKey, bytes calldata signature) external pure returns (bool) {
        if (publicKey.length != 32 || signature.length != 96) return false;
        address signer = address(uint160(uint256(bytes32(publicKey))));
        (bytes32 r, bytes32 s, uint256 v) = abi.decode(signature, (bytes32, bytes32, uint256));
        if (v != 27 && v != 28) return false;
        address recovered = ecrecover(hash, uint8(v), r, s);
        return recovered != address(0) && recovered == signer;
    }
}

/// @notice A second check that fails in the ways a faulty one could: by reverting, or by
/// answering with something that is not a bool.
contract FaultyCheck is ISecondCheck {
    bool public immutable REVERTS;

    constructor(bool reverts) {
        REVERTS = reverts;
    }

    function verify(bytes32, bytes calldata, bytes calldata) external view returns (bool) {
        if (REVERTS) revert("faulty");
        assembly {
            mstore(0, 2)
            return(0, 32)
        }
    }
}
