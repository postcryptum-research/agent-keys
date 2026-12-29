// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {ValidationId} from "kernel/src/types/Types.sol";
import {TimelockProof} from "./TimelockProof.t.sol";
import {P256ProofBase} from "./P256ProofBase.sol";
import {P256MockedPrecompile} from "./P256MockedPrecompile.sol";

/// The statements of `TimelockProof` run on sample values by `forge test`,
/// which does not prove them: the provers do (`.github/workflows/kontrol.yml`,
/// `scripts/halmos.py`). What this holds is the harness itself, and that the
/// cases a statement is about are reached, on the code that is deployed.
contract TimelockProofSamples is TimelockProof, P256MockedPrecompile {
    bytes32 internal constant HASH = keccak256("an operation");
    bytes32 internal constant R = bytes32(uint256(5));
    bytes32 internal constant LOW = bytes32(HALF_N);
    uint40 internal constant T = 2_000_000_000;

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

    function test_samples_key() public {
        uint256[6] memory delays = [uint256(0), 10 minutes, 1 days - 1, 1 days, 30 days, 30 days + 1];
        uint256 s = vm.snapshotState();
        for (uint256 i; i < delays.length; i++) {
            check_install(false, GX, GY, delays[i]);
            s = _fresh(s);
            check_install(true, GX, GY, delays[i]);
            s = _fresh(s);
            check_install(false, GX, bytes32(uint256(GY) ^ 1), delays[i]);
            s = _fresh(s);
            check_install_once(G2X, G2Y, delays[i]);
            s = _fresh(s);
        }
        check_install_knownPoints();
        s = _fresh(s);
        check_install_length(HASH);
        s = _fresh(s);
        check_uninstall(GX, GY, 1 days, T, 3);
        s = _fresh(s);
        check_uninstall_withoutKey(3);
    }

    function test_samples_start() public {
        uint40[4] memory times = [T, T + 7 days, T + 7 days + 1, type(uint40).max];
        uint256 s = vm.snapshotState();
        for (uint256 i; i < times.length; i++) {
            for (uint256 yes; yes < 2; yes++) {
                Start memory c = Start(GX, GY, 1 days, T, 2, times[i], R, LOW, yes == 1);
                this.check_start(c);
                s = _fresh(s);
                (c.readyAt, c.s) = (0, bytes32(HALF_N + 1 - yes));
                this.check_start(c);
                s = _fresh(s);
            }
            check_start_onceForASignature(2, R, LOW, T, times[i]);
            s = _fresh(s);
        }
        check_start_byAnyone(address(other), R, LOW, true);
        s = _fresh(s);
        check_start_byAnyone(address(account), R, LOW, false);
        s = _fresh(s);
        check_startHash(address(account), 1, 0);
        s = _fresh(s);
        check_startHash(address(other), 84532, 7);
    }

    function test_samples_takeover() public {
        uint256 s = vm.snapshotState();
        for (uint256 i; i < 4; i++) {
            (bool yes, uint40 readyAt) = (i % 2 == 1, i < 2 ? 0 : T);
            this.check_takeover(Takeover(GX, GY, 1 days, readyAt, 0, HASH, R, LOW, yes));
            s = _fresh(s);
            this.check_root(Root(GX, GY, 1 days, readyAt, 0x12345678, HASH, HASH, R, LOW, yes));
            s = _fresh(s);
        }
        bytes memory takeover = _takeover();
        for (uint256 i; i < 7; i++) {
            bytes32[6] memory w;
            for (uint256 k; k < 6; k++) {
                assembly {
                    mstore(add(w, mul(k, 0x20)), mload(add(add(takeover, 0x24), mul(k, 0x20))))
                }
            }
            if (i < 6) w[i] = bytes32(uint256(w[i]) ^ 1); // one word of the takeover changed, or its selector
            this.check_takeover_otherCall(
                Other(i < 6 ? bytes4(takeover) : bytes4(0x12345678), w[0], w[1], w[2], w[3], w[4], w[5], T, HASH)
            );
            s = _fresh(s);
        }
        check_takeover_afterDelay(1 days, T, R, LOW);
        s = _fresh(s);
        check_takeover_afterDelay(30 days + 1, T, R, LOW);
    }

    function test_samples_refused() public {
        uint256 s = vm.snapshotState();
        for (uint256 root; root < 2; root++) {
            check_erc1271(root == 1, address(this), HASH, R, LOW);
            s = _fresh(s);
            check_signature_length(root == 1, HASH, R, LOW, HASH);
            s = _fresh(s);
            check_noKey(root == 1, HASH, R, LOW);
            s = _fresh(s);
        }
        check_isolation(address(other), T, HASH, R, LOW);
        s = _fresh(s);
        check_isolation(address(other), T, HASH, R, bytes32(HALF_N + 1));
    }

    /// A recovery runs from the install to the handover, so the statements are not about refusals alone.
    function test_theCasesAreReached() public {
        assert(_install(live, account, abi.encode(GX, GY, 1 days)));
        bytes memory sig = abi.encodePacked(R, LOW);
        vm.warp(T);
        _precompileAccepts(true, live.startHash(address(account)), R, LOW, GX, GY);
        assert(_start(account, sig));
        _precompileAccepts(true, HASH, R, LOW, GX, GY);
        uint256 from = uint256(T) + 1 days;
        assert(account.validate(live, _op(address(account), _takeover(), sig), HASH) == (from << 208 | (from + 7 days) << 160));
        account.setRoot(_id());
        assert(account.validate(live, _op(address(account), "", sig), HASH) == 0);
        _assertRecord(account, GX, GY, 1 days, 0, 1);
    }
}
