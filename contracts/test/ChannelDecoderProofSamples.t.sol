// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {IX402BatchSettlement} from "../src/venues/X402ChannelDecoder.sol";
import {ChannelDecoderProof} from "./ChannelDecoderProof.t.sol";

/// The statements of `ChannelDecoderProof` run on sample values by
/// `forge test`, which does not prove them: the provers do
/// (`.github/workflows/kontrol.yml`, `scripts/halmos.py`). What this holds is
/// the harness itself, and that a deposit, a withdrawal and a voucher pass at all.
contract ChannelDecoderProofSamples is ChannelDecoderProof {
    address internal constant A = address(0xA11CE);
    address internal constant SELLER = address(0x5E11E5);
    bytes32 internal constant SALT = keccak256("a salt");
    Owner internal owner = Owner(100, 900, address(7), SELLER);

    function _good() internal view returns (Words memory) {
        return Words(uint160(A), 0, uint160(SELLER), 1, uint160(address(token)), 900, SALT, 5, 1000, 3);
    }

    /// The statement holds of the words, and they are judged as said.
    function _case(Words memory o, bool good) internal view {
        check_deposit(o, A, owner);
        (bool ok,) = _judge(A, _config(owner.maxLife, owner.maxDelay, _two(owner.r1, owner.r2)), abi.encode(o));
        assert(ok == good);
    }

    function test_samples_deposit() public view {
        _case(_good(), true);
        for (uint256 i; i < 13; i++) {
            Words memory o = _good();
            if (i == 0) o.payer = 1;
            if (i == 1) o.payerAuthorizer = 1;
            if (i == 2) o.receiver = 8;
            if (i == 3) o.receiver = 0;
            if (i == 4) o.receiverAuthorizer = 1 << 160;
            if (i == 5) o.token = 1;
            if (i == 6) o.withdrawDelay = 901;
            if (i == 7) o.withdrawDelay = 1 << 40;
            if (i == 8) o.amount = 1 << 128;
            if (i == 9) o.validBefore = 1;
            if (i == 10) o.validBefore = 0;
            if (i == 11) o.validBefore = 1 << 48;
            if (i == 12) o.payer = uint256(uint160(A)) | 1 << 160;
            _case(o, false);
        }
        Words memory last = _good();
        (last.validBefore, last.amount, last.receiver) = (2, type(uint128).max, 7);
        _case(last, true);
        check_deposit_longList(A, SELLER, 5, SALT);
        check_deposit_longList(A, address(0), 5, SALT);
    }

    function test_samples_calls() public view {
        uint256[3] memory amounts = [uint256(0), type(uint128).max, 1 << 128];
        for (uint256 i; i < amounts.length; i++) {
            Terms memory t = Terms(uint160(A), 0, 1, 1, uint160(address(token)), 900, SALT);
            check_withdrawal(t, amounts[i], A, SALT);
            check_withdrawal(t, amounts[i], SELLER, SALT);
            t.withdrawDelay = 1 << 40;
            check_withdrawal(t, amounts[i], A, SALT);
        }
        check_otherCalls(IX402BatchSettlement.initiateWithdraw.selector, A, 1, SALT, SALT);
        check_otherCalls(IX402BatchSettlement.finalizeWithdraw.selector, A, 1, SALT, SALT);
        check_otherCalls(0xa9059cbb, A, 1, SALT, SALT);
    }

    function test_samples_voucher() public {
        check_voucher(A, SALT, 7, Entry(5, 1000, 3), Entry(type(uint128).max, type(uint48).max, uint256(SALT)));
        check_voucher(A, SALT, 7, Entry(5, 1000, 3), Entry(5, 1000, 3));
        check_voucher_form(A, SALT, type(uint128).max);
        check_voucher_form(A, SALT, uint256(type(uint128).max) + 1);
        check_untouched(A, SELLER, 900, SALT, 5, true);
        check_untouched(A, SELLER, 900, SALT, 5, false);
    }

    function test_samples_config() public view {
        uint256[6] memory delays = [uint256(0), 899, 900, 30 days, 30 days + 1, 1 << 32];
        for (uint256 i; i < delays.length; i++) {
            check_config(1, delays[i], 1, 2);
            check_config(0, delays[i], 1, 2);
            check_config(delays[i], 900, 1, 2);
            check_config(1, 900, delays[i], 900);
            check_config(1, 900, 900, delays[i]);
            check_config(1, 900, 900, 900 | delays[i] << 160);
        }
        check_config_length(1, 900);
        check_config_length(0, 900);
        check_config_length(1, 899);
    }
}
