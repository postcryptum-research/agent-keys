// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {P256SignerProof} from "./P256SignerProof.t.sol";
import {P256ProofBase} from "./P256ProofBase.sol";
import {P256MockedPrecompile} from "./P256MockedPrecompile.sol";

/// The statements of `P256SignerProof` run on sample values by `forge test`,
/// which does not prove them: the provers do (`.github/workflows/kontrol.yml`,
/// `scripts/halmos.py`). What this holds is the harness itself, and that the
/// cases a statement is about are reached, on the signer's code that is deployed.
contract P256SignerProofSamples is P256SignerProof, P256MockedPrecompile {
    bytes32 internal constant HASH = keccak256("an operation");
    bytes32 internal constant R = bytes32(uint256(5));
    bytes32 internal constant ID = bytes32(bytes4(0x5afe0001));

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
        bytes32[2][6] memory keys = [
            [GX, GY],
            [GX, bytes32(P - uint256(GY))], // the negative of a point is on the curve
            [bytes32(0), bytes32(0)],
            [bytes32(0), X_ZERO_Y],
            [GX, bytes32(uint256(GY) ^ 1)],
            [bytes32(type(uint256).max), bytes32(type(uint256).max)]
        ];
        uint256[4] memory counts = [uint256(0), 1, 2, type(uint256).max];
        uint256 s = vm.snapshotState();
        for (uint256 i; i < keys.length; i++) {
            check_install(ID, keys[i][0], keys[i][1]);
            s = _fresh(s);
            check_install_once(ID, keys[i][0], keys[i][1]);
            s = _fresh(s);
            for (uint256 c; c < counts.length; c++) {
                check_uninstall(ID, keys[i][0], keys[i][1], counts[c]);
                s = _fresh(s);
                check_uninstall_withoutKey(ID, counts[c]);
                s = _fresh(s);
            }
        }
        check_install_knownPoints(ID);
        s = _fresh(s);
        check_install_length(ID, HASH);
        s = _fresh(s);
        check_twoPermissions(ID, 0);
        s = _fresh(s);
        check_twoPermissions(0, bytes32(uint256(1)));
    }

    function test_samples_signature() public {
        uint256[6] memory v = [uint256(0), 1, HALF_N, HALF_N + 1, HALF_N * 2, type(uint256).max];
        uint256 s = vm.snapshotState();
        for (uint256 i; i < v.length; i++) {
            bytes32 low = bytes32(v[i]);
            for (uint256 yes; yes < 2; yes++) {
                check_operation(ID, GX, GY, HASH, R, low, yes == 1);
                s = _fresh(s);
                check_erc1271(ID, GX, GY, address(this), HASH, R, low, yes == 1);
                s = _fresh(s);
            }
            check_signature_length(ID, HASH, R, low, HASH);
            s = _fresh(s);
            check_noKey(ID, HASH, R, low);
            s = _fresh(s);
            check_isolation(ID, 0, address(other), HASH, R, low);
            s = _fresh(s);
        }
    }

    /// A key is taken and a signature accepted, so the statements above are not about refusals alone.
    function test_theCasesAreReached() public {
        assert(_install(account, abi.encode(ID, GX, GY)));
        _precompileAccepts(true, HASH, R, bytes32(HALF_N), GX, GY);
        bytes memory sig = abi.encodePacked(R, HALF_N);
        assert(account.validate(signer, ID, _op(address(account), sig), HASH) == 0);
        assert(account.ask(signer, ID, address(0), HASH, sig) == bytes4(0x1626ba7e));
    }
}
