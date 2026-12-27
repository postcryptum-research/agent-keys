// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {SafeFaithfulProof} from "./SafeFaithfulProof.t.sol";
import {PackedUserOperation} from "kernel/src/interfaces/PackedUserOperation.sol";

/// Do the proofs of `SafeFaithfulProof` reach a Safe transaction that
/// executes? Each proof there begins `if (refused) return;` and then asserts
/// of two outcomes, and it passes as well where every transaction is refused
/// or every execution fails (under a prover the gas is symbolic, so the Safe
/// can always fail for want of it). Each witness below asserts that no
/// accepted transaction of its shape executes: it must FAIL, with a
/// counterexample that is one executed. `scripts/halmos.py` requires all
/// three to fail.
contract SafeFaithfulWitness is SafeFaithfulProof {
    /// "No Safe transaction sending value executes": false, by any value
    /// within what the Safe holds, with the three gas words at 0.
    function check_witness_valueExecuted(uint256 value) public {
        PackedUserOperation memory op = _guardedSafe(PAYEE, value, "", 0, 0, 0, 0);
        if (_validate(op) == 1) return;
        (bool ok,) = address(acct).call(op.callData);
        assert(!ok);
    }

    /// "No Safe transaction moving the token executes": false, by any amount
    /// within what the Safe holds.
    function check_witness_tokenExecuted(uint256 amount) public {
        PackedUserOperation memory op =
            _guardedSafe(token, 0, abi.encodeWithSelector(TRANSFER, PAYEE, amount), 0, 0, 0, 0);
        if (_validate(op) == 1) return;
        (bool ok,) = address(acct).call(op.callData);
        assert(!ok);
    }

    /// "No Safe transaction through MultiSend executes": false, by any two
    /// legs within what the Safe holds.
    function check_witness_multiSendExecuted(uint256 v1, uint256 v2) public {
        bytes memory txs = abi.encodePacked(uint8(0), PAYEE, v1, uint256(0), uint8(0), PAYEE, v2, uint256(0));
        PackedUserOperation memory op = _guardedSafe(multiSend, 0, abi.encodeWithSelector(MULTI_SEND, txs), 1, 0, 0, 0);
        if (_validate(op) == 1) return;
        (bool ok,) = address(acct).call(op.callData);
        assert(!ok);
    }
}
