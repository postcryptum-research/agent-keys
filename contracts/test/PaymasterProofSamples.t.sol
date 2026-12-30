// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {PaymasterProof} from "./PaymasterProof.t.sol";

/// The statements of `PaymasterProof` run on sample values by `forge test`,
/// which does not prove them: the provers do (`.github/workflows/kontrol.yml`,
/// `scripts/halmos.py`). What this holds is the harness itself, and that an
/// operation is sponsored and an account listed at all.
contract PaymasterProofSamples is PaymasterProof {
    address internal constant A = address(0xA11CE);
    address internal constant B = address(0xB0B);
    bytes32 internal constant ANY = keccak256("an operation");

    function test_samples_charge() public {
        uint256[6] memory costs = [uint256(0), 1, 5, 6, type(uint128).max, uint256(type(uint128).max) + 1];
        uint256 s = vm.snapshotState();
        for (uint256 i; i < costs.length; i++) {
            for (uint256 j; j < 5; j++) {
                (uint128 left, uint128 cap) = (uint128(costs[j]), uint128(costs[4 - j]));
                check_charge(A, left, cap, costs[i], ANY);
                vm.revertToState(s);
                check_charge_twoOps(A, left, cap, costs[i], costs[j], ANY);
                vm.revertToState(s);
                check_isolation(A, B, left, costs[i], ANY);
                vm.revertToState(s);
            }
        }
    }

    function test_samples_whoMayAsk() public {
        address[4] memory who = [A, address(this), OWNER, address(entryPoint)];
        uint256 s = vm.snapshotState();
        for (uint256 i; i < who.length; i++) {
            check_onlyEntryPoint(who[i], A, 7, 3, ANY);
            vm.revertToState(s);
            check_onlyEntryPoint_anyCaller(who[i], A, 7, 3, ANY);
            vm.revertToState(s);
            this.check_setSponsored(Listing(who[i], A, B, 7, 100, 9));
            vm.revertToState(s);
            check_onlyOwner(who[i], payable(B), 1 ether, 1);
            vm.revertToState(s);
        }
    }

    /// The owner lists an account, and its operation is sponsored and charged.
    function test_theCasesAreReached() public {
        vm.prank(OWNER);
        paymaster.setSponsored(A, 100, 60);
        assert(_judge(A, 60, ANY));
        _assertHeld(A, 40, 60);
        assert(!_judge(A, 41, ANY));
    }
}
