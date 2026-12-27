// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {SafeFaithfulProof, Ledger} from "./SafeFaithfulProof.t.sol";

/// The three statements of `SafeFaithfulProof.t.sol` on sample values under
/// `forge test`, and that the operations they are about are accepted and
/// executed where they should be: the harness's assertions are of accepted
/// operations, and a mandate that refused every Safe transaction would pass
/// them all.
contract SafeFaithfulSamples is SafeFaithfulProof {
    function test_samplesValue() public {
        uint256[6] memory values = [uint256(0), 1, SAFE_FUNDS, SAFE_FUNDS + 1, MAX_VALUE, MAX_VALUE + 1];
        uint256[3] memory gasWords = [uint256(0), 1, type(uint256).max];
        for (uint256 i; i < values.length; i++) {
            for (uint256 j; j < gasWords.length; j++) {
                uint256 s = vm.snapshotState();
                check_safe_faithful_value(values[i], gasWords[j]);
                vm.revertToState(s);
            }
        }
    }

    function test_samplesToken() public {
        uint256[6] memory amounts = [uint256(0), 1, SAFE_TOKENS, SAFE_TOKENS + 1, A_MAX, A_MAX + 1];
        uint256[3] memory gasWords = [uint256(0), 1, type(uint256).max];
        for (uint256 i; i < amounts.length; i++) {
            for (uint256 j; j < gasWords.length; j++) {
                uint256 s = vm.snapshotState();
                check_safe_faithful_token(amounts[i], gasWords[j]);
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
        uint256[2] memory gasWords = [uint256(0), 1];
        for (uint256 i; i < pairs.length; i++) {
            for (uint256 j; j < gasWords.length; j++) {
                uint256 s = vm.snapshotState();
                check_safe_faithful_multiSend(pairs[i][0], pairs[i][1], gasWords[j]);
                vm.revertToState(s);
            }
        }
    }

    /// Within what the Safe holds: accepted, executed, the payee paid and the
    /// nonce moved. Over it, within the cap: accepted and booked, the
    /// execution fails as a whole. With a `safeTxGas` word: refused.
    function test_acceptedAndExecutedWhereItShould() public {
        uint256 s = vm.snapshotState();
        bytes memory op = _guardedSafe(PAYEE, SAFE_FUNDS, "", 0, 0).callData;
        require(_validate(_guardedSafe(PAYEE, SAFE_FUNDS, "", 0, 0)) != 1, "the Safe's whole balance: accepted");
        (bool ok,) = address(acct).call(op);
        require(ok && PAYEE.balance == SAFE_FUNDS && safe.nonce() == 1, "executed: paid once");
        vm.revertToState(s);
        op = _guardedSafe(PAYEE, SAFE_FUNDS + 1, "", 0, 0).callData;
        require(_validate(_guardedSafe(PAYEE, SAFE_FUNDS + 1, "", 0, 0)) != 1, "one wei more, within the cap: accepted");
        (ok,) = address(acct).call(op);
        require(!ok && PAYEE.balance == 0 && safe.nonce() == 0, "the Safe cannot pay: the batch fails as a whole");
        require(_nativeSpent() == SAFE_FUNDS + 1, "the charge stays");
        vm.revertToState(s);
        require(_validate(_guardedSafe(PAYEE, 1, "", 0, 1)) == 1, "a safeTxGas word: refused");
        require(_validate(_guardedSafe(PAYEE, MAX_VALUE + 1, "", 0, 0)) == 1, "over the cap: refused");
        // the token
        op = _guardedSafe(token, 0, abi.encodeWithSelector(TRANSFER, PAYEE, SAFE_TOKENS), 0, 0).callData;
        require(
            _validate(_guardedSafe(token, 0, abi.encodeWithSelector(TRANSFER, PAYEE, SAFE_TOKENS), 0, 0)) != 1,
            "the tokens: accepted"
        );
        (ok,) = address(acct).call(op);
        require(
            ok && Ledger(token).balanceOf(PAYEE) == SAFE_TOKENS && _tokenSpent() == SAFE_TOKENS,
            "executed: the tokens paid"
        );
        vm.revertToState(s);
        op = _guardedSafe(token, 0, abi.encodeWithSelector(TRANSFER, PAYEE, SAFE_TOKENS + 1), 0, 0).callData;
        require(
            _validate(_guardedSafe(token, 0, abi.encodeWithSelector(TRANSFER, PAYEE, SAFE_TOKENS + 1), 0, 0)) != 1,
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
        op = _guardedSafe(multiSend, 0, abi.encodeWithSelector(MULTI_SEND, txs), 1, 0).callData;
        require(
            _validate(_guardedSafe(multiSend, 0, abi.encodeWithSelector(MULTI_SEND, txs), 1, 0)) != 1,
            "two legs: accepted"
        );
        (ok,) = address(acct).call(op);
        require(ok && PAYEE.balance == SAFE_FUNDS && safe.nonce() == 1, "both legs paid");
        vm.revertToState(s);
        txs = abi.encodePacked(uint8(0), PAYEE, SAFE_FUNDS, uint256(0), uint8(0), PAYEE, uint256(1), uint256(0));
        op = _guardedSafe(multiSend, 0, abi.encodeWithSelector(MULTI_SEND, txs), 1, 0).callData;
        require(
            _validate(_guardedSafe(multiSend, 0, abi.encodeWithSelector(MULTI_SEND, txs), 1, 0)) != 1,
            "the second leg over: accepted"
        );
        (ok,) = address(acct).call(op);
        require(!ok && PAYEE.balance == 0 && safe.nonce() == 0, "MultiSend reverts both legs with the second");
    }
}
