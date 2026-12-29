// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {P256ProofBase} from "./P256ProofBase.sol";

/// The precompile's answers where the statements run on sample values under
/// `forge test`. Foundry does not let code be put at the address of a
/// precompile it has, so its calls are answered here: the longer match is the
/// one that counts.
abstract contract P256MockedPrecompile is P256ProofBase {
    function _placePrecompile() internal virtual override {}

    function _answer(bytes memory question, bool yes) internal {
        vm.mockCall(PRECOMPILE, question, yes ? abi.encode(uint256(1)) : bytes(""));
    }

    function _precompileAccepts(bool yes, bytes32 hash, bytes32 r, bytes32 s, bytes32 x, bytes32 y) internal virtual override {
        vm.clearMockedCalls();
        _answer("", false);
        _answer(abi.encode(hash, r, s, x, y), yes);
    }

    function _precompileAcceptsAnything() internal virtual override {
        vm.clearMockedCalls();
        _answer("", true);
    }

    function _fresh(uint256 snapshot) internal returns (uint256) {
        vm.revertToState(snapshot);
        return vm.snapshotState();
    }
}
