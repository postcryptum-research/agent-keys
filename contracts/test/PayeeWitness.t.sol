// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {PayeeProof} from "./PayeeProof.t.sol";

/// Witnesses for `PayeeProof.check_payee_listed`: does the prover reach an
/// accepted transfer at all? Each proof below asserts that NO transfer is
/// accepted, so a counterexample is the witness that one is reachable in the
/// prover's search, and a pass means none is. Run by CI's `kontrol` workflow
/// (job `payee-witness`), which requires the outcomes found on 2026-12-01:
///
/// - `check_witness_symbolicRecipient` PASSES: with the recipient word
///   symbolic, Kontrol reaches no accepted transfer, although one exists. It
///   does not relate the lookup under a hash of a symbolic recipient to the
///   listed address. So `check_payee_listed` passes over refused paths only:
///   it catches a payee list that is not consulted at all (its break removes
///   the lookup and the guard together), and no more.
/// - `check_witness_listedRecipient` FAILS with a counterexample: with the
///   recipient fixed to the listed payee, the transfer is accepted.
///
/// If the first ever fails there, the job fails too: then
/// `check_payee_listed` reaches accepted transfers under Kontrol and
/// `docs/FUZZING.md` can say more. Halmos relates the two keys: under it both
/// fail with a counterexample, and `scripts/halmos.py` requires that.
contract PayeeWitness is PayeeProof {
    /// The recipient word fully symbolic, as in `check_payee_listed`.
    function check_witness_symbolicRecipient(uint256 to, uint256 amount) public {
        uint256 r = _validate(_transferOp(to, amount));
        assert(r == 1);
    }

    /// Control: the recipient fixed to the listed payee.
    function check_witness_listedRecipient(uint256 amount) public {
        uint256 r = _validate(_transferOp(uint256(uint160(PAYEE)), amount));
        assert(r == 1);
    }
}
