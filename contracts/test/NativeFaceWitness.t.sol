// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {NativeFaceProof} from "./NativeFaceProof.t.sol";

/// Do the proofs of `NativeFaceProof` reach an accepted registration and a
/// reclaim that succeeds? A proof that begins `if (refused) return;` passes
/// as well where every registration is refused, and says nothing then
/// (issue #568). Each witness below asserts that the thing never happens:
/// it must FAIL, with a counterexample that is a registration accepted, and
/// a reclaim that went through. `scripts/halmos.py` requires both to fail.
contract NativeFaceWitness is NativeFaceProof {
    /// "No registration is accepted": false, by any amount within the cap.
    function check_witness_registered(uint256 amount) public {
        assert(_validate(_x402(amount)) == 1);
    }

    /// "No reclaim of an accepted registration succeeds": false, once the
    /// authorization's end has come.
    function check_witness_reclaimed(uint256 amount) public {
        if (_validate(_x402(amount)) == 1) return;
        vm.warp(VALID_BEFORE);
        assert(!_reclaim(amount));
    }
}
