// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {BudgetProof} from "./BudgetProof.t.sol";

/// The six statements of `BudgetProof` on gas and on a budget per day
/// (#663), run on sample values by `forge test`, which does not prove them:
/// the provers do (`.github/workflows/kontrol.yml`, `scripts/halmos.py`).
/// What this holds is the harness itself: that it builds, that each
/// statement holds on the values it is about, and that the operations the
/// statements are about are accepted at all (a statement about accepted
/// operations says nothing if every operation is refused).
contract BudgetProofSamples is BudgetProof {
    function test_samplesGas() public {
        uint256[3] memory value = [uint256(0), MAX_VALUE, MAX_VALUE + 1];
        uint128[3] memory limit = [uint128(0), 100_000, type(uint128).max];
        uint256[2] memory pre = [uint256(0), 21_000];
        uint128[3] memory fee = [uint128(0), 1 gwei, type(uint128).max];
        for (uint256 i; i < value.length; i++) {
            for (uint256 j; j < limit.length; j++) {
                for (uint256 k; k < pre.length; k++) {
                    for (uint256 l; l < fee.length; l++) {
                        uint256 s = vm.snapshotState();
                        check_nativeTransfer_gasCharged(value[i], fee[l]);
                        vm.revertToState(s);
                        // and the harness's priced operation with other limits, through the policy
                        if (_validate(_priced(_single(PAYEE, value[i], ""), limit[j], limit[(j + 1) % 3], pre[k], fee[l])) != 1) {
                            require(value[i] <= MAX_VALUE && _nativeSpent() <= BUDGET, "accepted within the limits");
                        } else {
                            require(_nativeSpent() == 0, "refused: nothing booked");
                        }
                        vm.revertToState(s);
                    }
                }
            }
        }
    }

    function test_samplesPeriods() public {
        uint256[4] memory v = [uint256(0), 0.5 ether, MAX_VALUE, MAX_VALUE + 1];
        uint256[4] memory a = [uint256(0), 50, A_MAX, A_MAX + 1];
        for (uint256 i; i < 4; i++) {
            for (uint256 j; j < 4; j++) {
                uint256 s = vm.snapshotState();
                check_period_native_sameDay(v[i], v[j]);
                vm.revertToState(s);
                check_period_native_nextDay(v[i], v[j]);
                vm.revertToState(s);
                check_period_native_noEarlierDay(v[i], v[j]);
                vm.revertToState(s);
                check_period_token_sameDay(a[i], a[j]);
                vm.revertToState(s);
                check_period_token_nextDay(a[i], a[j]);
                vm.revertToState(s);
            }
        }
    }

    /// Gas is charged beside the value: a transfer of the cap with gas is
    /// accepted while value and gas fit the budget, and refused past it; a
    /// price that makes the product wrap is refused too.
    function test_gasAcceptedWhereItShould() public {
        uint256 s = vm.snapshotState();
        require(_validate(_priced(_single(PAYEE, MAX_VALUE, ""), 100_000, 100_000, 21_000, 1 gwei)) != 1, "the cap, with gas");
        require(_nativeSpent() == MAX_VALUE + 221_000 gwei, "value and gas booked");
        vm.revertToState(s);
        // 0.5 ether of gas fits beside the cap (1.5 ether in all); 0.5 ether and one wei does not
        require(_validate(_priced(_single(PAYEE, MAX_VALUE, ""), 0, 0, 0.5 ether, 1)) != 1, "value and gas at the budget");
        vm.revertToState(s);
        require(_validate(_priced(_single(PAYEE, MAX_VALUE, ""), 0, 0, 0.5 ether + 1, 1)) == 1, "value and gas past the budget");
        require(_validate(_priced(_single(PAYEE, 0, ""), type(uint128).max, 0, 0, type(uint128).max)) == 1, "a product that wraps");
        require(_nativeSpent() == 0, "refused: nothing booked");
    }

    /// The next day starts the budget afresh; the day before is refused.
    function test_periodsAcceptedWhereTheyShould() public {
        _installPeriodic();
        require(_validate(_inDay(_single(PAYEE, MAX_VALUE, ""), P)) != 1, "day P, the cap");
        require(_validate(_inDay(_single(PAYEE, MAX_VALUE, ""), P)) == 1, "day P again: the budget");
        require(_validate(_inDay(_single(PAYEE, MAX_VALUE, ""), P + 1)) != 1, "day P + 1: afresh");
        require(_nativeSpent() == MAX_VALUE, "the new day's count alone");
        require(_validate(_inDay(_single(PAYEE, 0, ""), P)) == 1, "day P after P + 1: refused");
        require(_validate(_inDay(_single(token, 0, abi.encodeWithSelector(TRANSFER, PAYEE, A_MAX)), P + 1)) != 1, "a token on day P + 1");
        require(_validate(_inDay(_single(token, 0, abi.encodeWithSelector(TRANSFER, PAYEE, A_MAX)), P + 1)) == 1, "the token's budget on that day");
        require(_validate(_inDay(_single(token, 0, abi.encodeWithSelector(TRANSFER, PAYEE, A_MAX)), P + 2)) != 1, "the token on day P + 2: afresh");
        require(_tokenSpent() == A_MAX, "the token's new day's count alone");
    }
}
