// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {P256RecoveryProof} from "./P256RecoveryProof.t.sol";
import {P256ProofBase} from "./P256ProofBase.sol";
import {P256MockedPrecompile} from "./P256MockedPrecompile.sol";

/// The statements `P256RecoveryProof` adds or states anew, run on sample
/// values by `forge test`, which does not prove them: the provers do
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

    /// As root: a signature the precompile accepts and one it refuses, s in the lower half and above it.
    function test_samples_validate() public {
        uint256 s = vm.snapshotState();
        for (uint256 i; i < 8; i++) {
            check_validate(i < 4 ? GX : bytes32(0), GY, HASH, R, bytes32(i % 4 < 2 ? HALF_N : HALF_N + 1), i % 2 == 1);
            s = _fresh(s);
        }
        check_isolation(address(this), HASH, R, bytes32(HALF_N));
        s = _fresh(s);
        check_isolation(address(other), HASH, R, bytes32(HALF_N + 1));
    }

    /// Before it is root: the takeover, under no root, the owner's, and a validator that is not this one.
    function test_samples_takeover() public {
        bytes21[3] memory roots = [bytes21(0), bytes21(abi.encodePacked(bytes1(0x01), address(this))), bytes21(uint168(1))];
        uint256 s = vm.snapshotState();
        for (uint256 i; i < 12; i++) {
            check_takeover(GX, GY, roots[i % 3], HASH, R, bytes32(i < 6 ? HALF_N : HALF_N + 1), i % 2 == 1);
            s = _fresh(s);
        }
    }

    /// Before it is root: the takeover with one of its words changed, its selector changed, and
    /// another selector over the takeover's own words, under no root and under another's.
    function test_samples_takeover_otherCall() public {
        bytes memory takeover = _takeover();
        uint256 s = vm.snapshotState();
        for (uint256 i; i < 8; i++) {
            bytes32[6] memory w;
            for (uint256 k; k < 6; k++) {
                assembly ("memory-safe") {
                    mstore(add(w, mul(k, 0x20)), mload(add(add(takeover, 0x24), mul(k, 0x20))))
                }
            }
            if (i < 6) w[i] = bytes32(uint256(w[i]) ^ 1); // one word of the takeover changed: the first is the validator
            bytes4 selector = i == 6 ? bytes4(0x12345678) : bytes4(takeover);
            // the eighth is the takeover itself, of which nothing is asserted here
            this.check_takeover_otherCall(
                Other(selector, w[0], w[1], w[2], w[3], w[4], w[5], i % 2 == 0 ? bytes21(0) : bytes21(uint168(1)), HASH)
            );
            s = _fresh(s);
        }
    }

    /// A key is taken; before the validator is root the takeover under it is accepted and another
    /// call is not; as root an operation is accepted; and a message is still not vouched for.
    function test_theCasesAreReached() public {
        assert(_install(account, abi.encode(GX, GY)));
        _precompileAccepts(true, HASH, R, bytes32(HALF_N), GX, GY);
        bytes memory sig = abi.encodePacked(R, HALF_N);
        assert(account.validate(validator, _call(_takeover(), sig), HASH) == 0);
        assert(account.validate(validator, _op(address(account), sig), HASH) == 1);
        account.setRoot(_id());
        assert(account.validate(validator, _op(address(account), sig), HASH) == 0);
        assert(account.ask(validator, address(0), HASH, sig) == bytes4(0xffffffff));
    }
}
