// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {VoucherProof} from "./VoucherProof.t.sol";
import {P256ProofBase} from "./P256ProofBase.sol";
import {P256MockedPrecompile} from "./P256MockedPrecompile.sol";

/// The statements of `VoucherProof` run on sample values by `forge test`,
/// which does not prove them: the provers do (`.github/workflows/kontrol.yml`,
/// `scripts/halmos.py`). What this holds is the harness itself, and that a
/// voucher is found good at all.
contract VoucherProofSamples is VoucherProof, P256MockedPrecompile {
    bytes4 internal constant ID = 0x746f7031;
    address internal constant TOKEN = address(0x70CE);
    bytes32 internal constant ANY = keccak256("any word");

    function _placePrecompile() internal override(P256ProofBase, P256MockedPrecompile) {
        super._placePrecompile();
    }

    function _precompileAccepts(bool yes, bytes32 hash, bytes32 r, bytes32 s, bytes32 x, bytes32 y)
        internal
        override(P256ProofBase, P256MockedPrecompile)
    {
        super._precompileAccepts(yes, hash, r, s, x, y);
    }

    function _precompileAcceptsAnything() internal override(P256ProofBase, P256MockedPrecompile) {
        super._precompileAcceptsAnything();
    }

    function _good() internal view returns (Case memory c) {
        (c.nonce, c.from, c.hook, c.signer, c.policy) = (2, 2, address(1), address(signer), address(policy));
        (c.validUntil, c.validAfter, c.time, c.pin) = (100, 50, 100, address(decoder).codehash);
        (c.id, c.channel, c.amount, c.deposits, c.digest) = (ID, ANY, 7, ANY, ANY);
        (c.asker, c.hash) = (address(this), _wrapped(ANY));
        (c.token, c.paid, c.chargedIn, c.charged) = (TOKEN, ANY, TOKEN, 7);
        (c.x, c.y, c.r, c.s, c.yes) = (GX, GY, ANY, bytes32(HALF_N), true);
    }

    /// Whether the statement's own reading of the case is "good": it holds either way.
    function _answer(Case memory c) internal returns (bytes4) {
        check_voucher(c);
        bytes memory data = _data(c.id, address(decoder), c.channel, c.amount, c.r, c.s, abi.encodePacked(c.deposits));
        return _ask(c.asker, c.hash, data);
    }

    function test_samples_voucher() public {
        Case memory c = _good();
        assert(_answer(c) == GOOD);
        for (uint256 i; i < 19; i++) {
            c = _good();
            if (i == 0) c.nonce = 1;
            if (i == 1) c.hook = address(0);
            if (i == 2) c.signer = address(policy);
            if (i == 3) c.policy = address(signer);
            if (i == 4) c.time = 101;
            if (i == 5) c.time = 49;
            if (i == 6) c.pin = ANY;
            if (i == 7) c.pin = 0;
            if (i == 8) c.paused = true;
            if (i == 9) c.hash = ANY;
            if (i == 10) c.amount = 8;
            if (i == 11) c.chargedIn = address(0);
            if (i == 12) c.paid = 0;
            if (i == 13) c.x = 0;
            if (i == 14) c.yes = false;
            if (i == 15) c.s = bytes32(HALF_N + 1);
            if (i == 16) c.charged = 6;
            if (i == 17) c.token = address(0);
            if (i == 18) c.from = 3;
            assert(_answer(c) == BAD);
        }
    }

    function test_samples_deposits() public {
        (bytes32 one, bytes32 two, bytes32 three) = (bytes32(uint256(1)), bytes32(uint256(2)), bytes32(uint256(3)));
        uint128[4] memory amounts = [uint128(0), 6, 7, type(uint128).max];
        for (uint256 i; i < amounts.length; i++) {
            check_deposits(Three(ID, amounts[i], TOKEN, one, two, three, TOKEN, TOKEN, TOKEN, 1, 2, 3), ANY, ANY, ANY);
            check_deposits(Three(ID, amounts[i], TOKEN, one, one, three, TOKEN, TOKEN, TOKEN, 1, 2, 3), ANY, ANY, ANY);
            check_deposits(Three(ID, amounts[i], TOKEN, one, two, two, TOKEN, TOKEN, TOKEN, 1, 2, 3), ANY, ANY, ANY);
            check_deposits(Three(ID, amounts[i], TOKEN, 0, two, three, TOKEN, TOKEN, TOKEN, 1, 2, 3), ANY, ANY, ANY);
            check_deposits(
                Three(ID, amounts[i], TOKEN, one, two, three, TOKEN, address(1), TOKEN, 1, 2, 3), ANY, ANY, ANY
            );
            check_deposits(
                Three(
                    ID, amounts[i], TOKEN, one, two, three, TOKEN, TOKEN, TOKEN, type(uint128).max, type(uint128).max, 3
                ),
                ANY,
                ANY,
                ANY
            );
            check_noDeposit(ID, ANY, amounts[i], ANY, TOKEN, ANY);
            check_twoPolicies(ID, address(policy), address(7), amounts[i], ANY);
            check_twoPolicies(ID, address(7), address(policy), amounts[i], ANY);
            check_twoPolicies(ID, address(7), address(8), amounts[i], ANY);
            check_short(ID, amounts[i], ANY);
            check_operation(ID, address(account), ANY, ANY, amounts[i], ANY);
        }
    }

    function test_samples_module() public {
        address[4] memory some = [address(0), address(7), address(policy), address(account)];
        for (uint256 i; i < some.length; i++) {
            check_noVenue(ID, some[i], ANY, 7, ANY, ANY);
            uint256 s = vm.snapshotState();
            check_module(i, 1, uint32(i), some[i], ANY);
            vm.revertToState(s);
        }
    }
}
