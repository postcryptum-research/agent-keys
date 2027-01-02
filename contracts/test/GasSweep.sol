// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {Test} from "forge-std/Test.sol";

/// An install tried with every amount of gas it can end with (#846).
///
/// Whoever prepares an operation chooses its gas, and an install asks its
/// predecessor questions that a policy from before them cannot answer:
/// "no answer" is then nothing carried, and must not be what a question
/// starved of gas looks like. So at each amount the install either is
/// refused or carries all it continues.
///
/// The amounts run down from above the install's own use to below the use of
/// the same install without a predecessor, which does less: no smaller
/// amount ends either. With `GAS_SWEEP_STEP` set they are taken in that step
/// (1 for each amount, with `FOUNDRY_GAS_LIMIT` to match); without it, in the
/// largest step this test's own gas allows, and then closely below the least
/// amount that ended the install, where an install that skips a question
/// would end.
abstract contract GasSweep is Test {
    /// More than a question takes, with what the frames on the way keep back.
    uint256 private constant NEAR = 16_000;

    /// One install under the sweep.
    struct Swept {
        address target;
        bytes install;
        address cold;
        function() internal view returns (bool) carried;
        uint256 snap;
        uint256 ended;
        uint256 forgot;
        uint256 least;
    }

    /// @param target The account.
    /// @param install Its call that installs the mandate with its predecessor.
    /// @param without The same for the mandate without one.
    /// @param cold The predecessor, cold at each try as in an operation of its own.
    /// @param carried Whether what the mandate continues is all there.
    function _sweep(
        address target,
        bytes memory install,
        bytes memory without,
        address cold,
        function() internal view returns (bool) carried
    ) internal {
        Swept memory s = Swept(target, install, cold, carried, vm.snapshotState(), 0, 0, 0);
        uint256 less = _used(s, without);
        uint256 whole = _used(s, install);
        // above what the frames on the way keep back, a sixty-fourth each
        uint256 top = whole + whole / 8;
        uint256 bottom = less - less / 8;
        uint256 step = vm.envOr("GAS_SWEEP_STEP", uint256(0));
        bool budgeted = step == 0;
        if (budgeted) step = 1 + (top - bottom) * top / 200_000_000;
        s.least = top;
        for (uint256 gas = top; gas > bottom; gas -= step) {
            _tryAt(s, gas);
        }
        if (budgeted) {
            // closely below the least amount that ended it, where an install that skips a question would end
            uint256 fine = 1 + NEAR * top / 400_000_000;
            uint256 least = s.least;
            for (uint256 gas = least + step; gas > least - NEAR; gas -= fine) {
                _tryAt(s, gas);
            }
            emit log_named_uint("fine step", fine);
        }
        emit log_named_uint("without a predecessor", less);
        emit log_named_uint("with it", whole);
        emit log_named_uint("step", step);
        emit log_named_uint("ended", s.ended);
        emit log_named_uint("least gas that ended it", s.least);
        assertGt(s.ended, 0, "the install, with gas to spare");
        assertEq(s.forgot, 0, "an install ended without what it continues");
    }

    /// What a call of the account uses, with all the gas there is.
    function _used(Swept memory s, bytes memory call) private returns (uint256 used) {
        used = gasleft();
        (bool ok,) = s.target.call(call);
        used -= gasleft();
        assertTrue(ok, "the install, with all the gas there is");
        vm.revertToState(s.snap);
    }

    /// The install with `gas`: refused, or ended with what it continues.
    function _tryAt(Swept memory s, uint256 gas) private {
        vm.cool(s.cold);
        (bool ok,) = s.target.call{gas: gas}(s.install);
        if (ok) {
            s.ended++;
            if (gas < s.least) s.least = gas;
            if (!s.carried()) {
                s.forgot++;
                emit log_named_uint("ended without what it continues, at gas", gas);
            }
        }
        vm.revertToState(s.snap);
    }
}
