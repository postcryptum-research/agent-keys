// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {P256RecoveryProof} from "./P256RecoveryProof.t.sol";
import {P256ProofBase} from "./P256ProofBase.sol";
import {P256MockedPrecompile} from "./P256MockedPrecompile.sol";

/// The statement `P256RecoveryProof` adds, run on sample values by `forge
/// test`, which does not prove it: the provers do
/// (`.github/workflows/kontrol.yml`, `scripts/halmos.py`). The others' samples
/// are `P256ValidatorProofSamples.t.sol`'s.
contract P256RecoveryProofSamples is P256RecoveryProof, P256MockedPrecompile {
    bytes32 internal constant HASH = keccak256("an operation");
    bytes32 internal constant R = bytes32(uint256(5));

    function _placePrecompile() internal override(P256ProofBase, P256MockedPrecompile) {
        super._placePrecompile();
    }

    function _precompileAccepts(bool yes, bytes32 hash, bytes32 r, bytes32 s, bytes32 x, bytes32 y)
        internal
        override(P256ProofBase, P256MockedPrecompile)
    {
        super._precompileAccepts(yes, hash, r, s, x, y);
    }

    function _precompileAcceptsAnything() internal override(P256ProofBase, P256MockedPrecompile) {
        super._precompileAcceptsAnything();
    }

    function test_samples_erc1271() public {
        uint256 s = vm.snapshotState();
        for (uint256 i; i < 4; i++) {
            check_erc1271(i < 2 ? GX : bytes32(0), GY, address(this), HASH, R, bytes32(HALF_N), i % 2 == 1);
            s = _fresh(s);
        }
    }

    /// A key is taken and an operation under it accepted, and a message is still not vouched for.
    function test_theCasesAreReached() public {
        assert(_install(account, abi.encode(GX, GY)));
        _precompileAccepts(true, HASH, R, bytes32(HALF_N), GX, GY);
        bytes memory sig = abi.encodePacked(R, HALF_N);
        assert(account.validate(validator, _op(address(account), sig), HASH) == 0);
        assert(account.ask(validator, address(0), HASH, sig) == bytes4(0xffffffff));
    }
}
