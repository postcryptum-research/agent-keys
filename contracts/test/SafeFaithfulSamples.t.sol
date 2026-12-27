// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {SafeFaithfulProof, Ledger} from "./SafeFaithfulProof.t.sol";

/// The three statements of `SafeFaithfulProof.t.sol` on sample values under
/// `forge test`, and that the operations they are about are accepted and
/// executed where they should be: the harness's assertions are of accepted
/// operations, and a mandate that refused every Safe transaction would pass
/// them all.
contract SafeFaithfulSamples is SafeFaithfulProof {
    /// The three gas words, each alone at a sample value: `safeTxGas`,
    /// `baseGas`, `gasPrice`, and all three at 0.
    function _gasWords(uint256 k) internal pure returns (uint256 safeTxGas, uint256 baseGas, uint256 gasPrice) {
        uint256[2] memory words = [uint256(1), type(uint256).max];
        if (k == 0) return (0, 0, 0);
        uint256 w = words[(k - 1) % 2];
        uint256 which = (k - 1) / 2;
        if (which == 0) return (w, 0, 0);
        if (which == 1) return (0, w, 0);
        return (0, 0, w);
    }

    function test_samplesValue() public {
        uint256[6] memory values = [uint256(0), 1, SAFE_FUNDS, SAFE_FUNDS + 1, MAX_VALUE, MAX_VALUE + 1];
        for (uint256 i; i < values.length; i++) {
            for (uint256 k; k < 7; k++) {
                (uint256 safeTxGas, uint256 baseGas, uint256 gasPrice) = _gasWords(k);
                uint256 s = vm.snapshotState();
                check_safe_faithful_value(values[i], safeTxGas, baseGas, gasPrice);
                vm.revertToState(s);
            }
        }
    }

    function test_samplesToken() public {
        uint256[6] memory amounts = [uint256(0), 1, SAFE_TOKENS, SAFE_TOKENS + 1, A_MAX, A_MAX + 1];
        for (uint256 i; i < amounts.length; i++) {
            for (uint256 k; k < 7; k++) {
                (uint256 safeTxGas, uint256 baseGas, uint256 gasPrice) = _gasWords(k);
                uint256 s = vm.snapshotState();
                check_safe_faithful_token(amounts[i], safeTxGas, baseGas, gasPrice);
                vm.revertToState(s);
            }
        }
    }

    function test_samplesMultiSend() public {
        uint256 half = uint256(MAX_VALUE) / 2;
        uint256[2][6] memory pairs = [
            [uint256(0), 0],
            [uint256(1), SAFE_FUNDS - 1],
            [SAFE_FUNDS, 1],
            [SAFE_FUNDS / 2, SAFE_FUNDS / 2],
            [half, half],
            [uint256(MAX_VALUE), 1]
        ];
        // the three words at 1 each, and all at 0: at 2^256 - 1 the Safe's own
        // gas arithmetic overflows and reverts, which hides a judge that let
        // the word through (the value and token grids hold both values)
        uint256[4] memory ks = [uint256(0), 1, 3, 5];
        for (uint256 i; i < pairs.length; i++) {
            for (uint256 j; j < ks.length; j++) {
                (uint256 safeTxGas, uint256 baseGas, uint256 gasPrice) = _gasWords(ks[j]);
                uint256 s = vm.snapshotState();
                check_safe_faithful_multiSend(pairs[i][0], pairs[i][1], safeTxGas, baseGas, gasPrice);
                vm.revertToState(s);
            }
        }
    }

    /// Within what the Safe holds: accepted, executed, the payee paid and the
    /// nonce moved, the Safe down by exactly that. Over it, within the cap:
    /// accepted and booked, the execution fails as a whole. With any of the
    /// three gas words: refused.
    function test_acceptedAndExecutedWhereItShould() public {
        uint256 s = vm.snapshotState();
        bytes memory op = _guardedSafe(PAYEE, SAFE_FUNDS, "", 0, 0, 0, 0).callData;
        require(_validate(_guardedSafe(PAYEE, SAFE_FUNDS, "", 0, 0, 0, 0)) != 1, "the Safe's whole balance: accepted");
        (bool ok,) = address(acct).call(op);
        require(ok && PAYEE.balance == SAFE_FUNDS && safe.nonce() == 1, "executed: paid once");
        require(address(safe).balance == 0, "the Safe lost exactly what it paid");
        vm.revertToState(s);
        op = _guardedSafe(PAYEE, SAFE_FUNDS + 1, "", 0, 0, 0, 0).callData;
        require(
            _validate(_guardedSafe(PAYEE, SAFE_FUNDS + 1, "", 0, 0, 0, 0)) != 1,
            "one wei more, within the cap: accepted"
        );
        (ok,) = address(acct).call(op);
        require(!ok && PAYEE.balance == 0 && safe.nonce() == 0, "the Safe cannot pay: the batch fails as a whole");
        require(address(safe).balance == SAFE_FUNDS, "nothing left the Safe");
        require(_nativeSpent() == SAFE_FUNDS + 1, "the charge stays");
        vm.revertToState(s);
        require(_validate(_guardedSafe(PAYEE, 1, "", 0, 1, 0, 0)) == 1, "a safeTxGas word: refused");
        require(_validate(_guardedSafe(PAYEE, 1, "", 0, 0, 1, 0)) == 1, "a baseGas word: refused");
        require(_validate(_guardedSafe(PAYEE, 1, "", 0, 0, 0, 1)) == 1, "a gasPrice word: refused");
        require(_validate(_guardedSafe(PAYEE, MAX_VALUE + 1, "", 0, 0, 0, 0)) == 1, "over the cap: refused");
        // the token
        op = _guardedSafe(token, 0, abi.encodeWithSelector(TRANSFER, PAYEE, SAFE_TOKENS), 0, 0, 0, 0).callData;
        require(
            _validate(_guardedSafe(token, 0, abi.encodeWithSelector(TRANSFER, PAYEE, SAFE_TOKENS), 0, 0, 0, 0)) != 1,
            "the tokens: accepted"
        );
        (ok,) = address(acct).call(op);
        require(
            ok && Ledger(token).balanceOf(PAYEE) == SAFE_TOKENS && _tokenSpent() == SAFE_TOKENS,
            "executed: the tokens paid"
        );
        vm.revertToState(s);
        op = _guardedSafe(token, 0, abi.encodeWithSelector(TRANSFER, PAYEE, SAFE_TOKENS + 1), 0, 0, 0, 0).callData;
        require(
            _validate(_guardedSafe(token, 0, abi.encodeWithSelector(TRANSFER, PAYEE, SAFE_TOKENS + 1), 0, 0, 0, 0))
                != 1,
            "one more: accepted"
        );
        (ok,) = address(acct).call(op);
        require(
            !ok && Ledger(token).balanceOf(PAYEE) == 0 && safe.nonce() == 0 && _tokenSpent() == SAFE_TOKENS + 1,
            "the Safe cannot pay the tokens"
        );
        vm.revertToState(s);
        // MultiSend
        bytes memory txs =
            abi.encodePacked(uint8(0), PAYEE, SAFE_FUNDS / 2, uint256(0), uint8(0), PAYEE, SAFE_FUNDS / 2, uint256(0));
        op = _guardedSafe(multiSend, 0, abi.encodeWithSelector(MULTI_SEND, txs), 1, 0, 0, 0).callData;
        require(
            _validate(_guardedSafe(multiSend, 0, abi.encodeWithSelector(MULTI_SEND, txs), 1, 0, 0, 0)) != 1,
            "two legs: accepted"
        );
        (ok,) = address(acct).call(op);
        require(ok && PAYEE.balance == SAFE_FUNDS && safe.nonce() == 1, "both legs paid");
        vm.revertToState(s);
        txs = abi.encodePacked(uint8(0), PAYEE, SAFE_FUNDS, uint256(0), uint8(0), PAYEE, uint256(1), uint256(0));
        op = _guardedSafe(multiSend, 0, abi.encodeWithSelector(MULTI_SEND, txs), 1, 0, 0, 0).callData;
        require(
            _validate(_guardedSafe(multiSend, 0, abi.encodeWithSelector(MULTI_SEND, txs), 1, 0, 0, 0)) != 1,
            "the second leg over: accepted"
        );
        (ok,) = address(acct).call(op);
        require(!ok && PAYEE.balance == 0 && safe.nonce() == 0, "MultiSend reverts both legs with the second");
    }
}
