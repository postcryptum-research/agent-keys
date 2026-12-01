// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {PayeeProof} from "./PayeeProof.t.sol";

/// The statement of `PayeeProof` run on sample values by `forge test`, which
/// does not prove it: the prover does (`.github/workflows/kontrol.yml`). What
/// this holds is the harness itself: that it builds, that the statement holds
/// on the recipients it is about, and that a transfer to the listed payee is
/// accepted at all (a statement about accepted operations says nothing if
/// every operation is refused).
contract PayeeProofSamples is PayeeProof {
    function test_samples() public {
        uint256 payee = uint256(uint160(PAYEE));
        uint256[6] memory to =
            [payee, payee + 1, 0, payee | (uint256(1) << 160), payee | (uint256(1) << 255), type(uint256).max];
        uint256[3] memory amount = [uint256(0), 100, 101];
        for (uint256 i; i < to.length; i++) {
            for (uint256 j; j < amount.length; j++) {
                uint256 s = vm.snapshotState();
                check_payee_listed(to[i], amount[j]);
                vm.revertToState(s);
            }
        }
    }

    function test_samplesHighBits() public {
        uint96[4] memory high = [uint96(0), 1, 1 << 95, type(uint96).max];
        uint256[3] memory amount = [uint256(0), 100, 101];
        for (uint256 i; i < high.length; i++) {
            for (uint256 j; j < amount.length; j++) {
                uint256 s = vm.snapshotState();
                check_payee_highBits(high[i], amount[j]);
                vm.revertToState(s);
            }
        }
    }

    /// The listed payee is accepted within the cap; any other word is refused.
    function test_acceptedWhereItShould() public {
        uint256 payee = uint256(uint160(PAYEE));
        uint256 s = vm.snapshotState();
        require(_validate(_transferOp(payee, 100)) != 1, "the listed payee, within the cap");
        vm.revertToState(s);
        require(_validate(_transferOp(payee + 1, 100)) == 1, "another address");
        require(_validate(_transferOp(payee | (uint256(1) << 160), 100)) == 1, "the payee with a bit above the address");
        require(_validate(_transferOp(payee, 101)) == 1, "the listed payee, over the cap");
    }
}
