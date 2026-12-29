// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {P256ValidatorProof} from "./P256ValidatorProof.t.sol";

/// The statements of `P256ValidatorProof` run on sample values by `forge test`,
/// which does not prove them: the provers do (`.github/workflows/kontrol.yml`,
/// `scripts/halmos.py`). What this holds is the harness itself: that it builds,
/// that each statement holds on values at and around the limits, and that the
/// cases a statement is about are reached: a key is taken, and a signature
/// accepted, by the validator's code that is deployed.
contract P256ValidatorProofSamples is P256ValidatorProof {
    bytes32 internal constant HASH = keccak256("an operation");
    bytes32 internal constant R = bytes32(uint256(5));

    /// Foundry does not let code be put at the address of a precompile it has, so its calls
    /// are answered here: the longer match is the one that counts.
    function _placePrecompile() internal override {}

    function _answer(bytes memory question, bool yes) internal {
        vm.mockCall(PRECOMPILE, question, yes ? abi.encode(uint256(1)) : bytes(""));
    }

    function _precompileAccepts(bool yes, bytes32 hash, bytes32 r, bytes32 s, bytes32 x, bytes32 y) internal override {
        vm.clearMockedCalls();
        _answer("", false);
        _answer(abi.encode(hash, r, s, x, y), yes);
    }

    function _precompileAcceptsAnything() internal override {
        vm.clearMockedCalls();
        _answer("", true);
    }

    function _fresh(uint256 snapshot) internal returns (uint256) {
        vm.revertToState(snapshot);
        return vm.snapshotState();
    }

    function test_samples_key() public {
        bytes32[2][8] memory keys = [
            [GX, GY],
            [G2X, G2Y],
            [GX, bytes32(P - uint256(GY))], // the negative of a point is on the curve
            [bytes32(0), bytes32(0)],
            [bytes32(0), X_ZERO_Y],
            [GX, bytes32(uint256(GY) ^ 1)],
            [bytes32(P), X_ZERO_Y], // the point with x = 0, its x not reduced
            [bytes32(type(uint256).max), bytes32(type(uint256).max)]
        ];
        uint256 s = vm.snapshotState();
        for (uint256 i; i < keys.length; i++) {
            check_install(keys[i][0], keys[i][1]);
            s = _fresh(s);
            check_install_once(keys[i][0], keys[i][1]);
            s = _fresh(s);
            check_uninstall(keys[i][0], keys[i][1]);
            s = _fresh(s);
        }
        check_install_knownPoints();
        s = _fresh(s);
        check_uninstall_withoutKey();
        check_install_length(HASH);
        s = _fresh(s);
        check_install_length(0);
    }

    function test_samples_signature() public {
        uint256[6] memory v = [uint256(0), 1, HALF_N, HALF_N + 1, HALF_N * 2, type(uint256).max];
        uint256 s = vm.snapshotState();
        for (uint256 i; i < v.length; i++) {
            bytes32 low = bytes32(v[i]);
            for (uint256 yes; yes < 2; yes++) {
                check_validate(GX, GY, HASH, R, low, yes == 1);
                s = _fresh(s);
                check_erc1271(GX, GY, address(this), HASH, R, low, yes == 1);
                s = _fresh(s);
            }
            check_signature_length(HASH, R, low, HASH);
            s = _fresh(s);
            check_noKey(HASH, R, low);
            s = _fresh(s);
            check_isolation(address(other), HASH, R, low);
            s = _fresh(s);
        }
    }

    /// A key is taken and a signature accepted, so the statements above are not about refusals alone.
    function test_theCasesAreReached() public {
        assert(_install(account, abi.encode(GX, GY)));
        _precompileAccepts(true, HASH, R, bytes32(HALF_N), GX, GY);
        bytes memory sig = abi.encodePacked(R, HALF_N);
        assert(account.validate(validator, _op(address(account), sig), HASH) == 0);
        assert(account.ask(validator, address(0), HASH, sig) == bytes4(0x1626ba7e));
    }
}
