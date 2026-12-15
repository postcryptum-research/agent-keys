// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {SlhDsaVectors} from "./SlhDsaVectors.sol";
import {DeploySlhDsaArc} from "../script/DeploySlhDsaArc.s.sol";
import {ISecondCheck} from "../src/ISecondCheck.sol";
import {HybridCheck} from "../src/HybridCheck.sol";

/// The SLH-DSA deploy script's modules are wired to its check, and the check verifies a standard
/// signer's signature and refuses another hash; where Arc's precompile is not, nothing is
/// deployed. Under Arc's rules (`script/slhdsa-arc-forge.sh`) the check runs against Arc's own
/// precompile.
contract DeploySlhDsaArcTest is SlhDsaVectors {
    DeploySlhDsaArc internal script;

    function setUp() public {
        script = new DeploySlhDsaArc();
    }

    function test_deploy_wiresEachModuleToTheCheckAndTheCheckVerifies() public {
        _standInPrecompile();
        DeploySlhDsaArc.Deployed memory d = script.deploy();
        assertEq(address(HybridCheck(d.validator).SECOND()), d.check, "the owner's validator over SLH-DSA");
        assertEq(address(HybridCheck(d.recoveryValidator).SECOND()), d.check, "the recovery's over SLH-DSA");
        assertEq(address(HybridCheck(d.signer).SECOND()), d.check, "the agent's signer over SLH-DSA");

        bytes32 digest = keccak256("an operation's hash, signed with SLH-DSA");
        bytes memory key = _slhKey("alice");
        bytes memory sig = _slhSig("alice", digest);
        assertTrue(ISecondCheck(d.check).verify(digest, key, sig), "a standard signer's signature");
        assertFalse(ISecondCheck(d.check).verify(keccak256("another"), key, sig), "another hash");
    }

    /// Off Arc the address holds no code and answers nothing, and the script stops before it deploys
    /// anything. Under Arc's rules the precompile is there (its address holds a marker byte): nothing
    /// to show.
    function test_deploy_isRefusedWhereArcsPrecompileIsNot() public {
        vm.skip(PQ_PRECOMPILE.code.length != 0);
        vm.expectRevert(bytes("Arc's SLH-DSA precompile does not answer on this chain"));
        script.deploy();
    }
}
