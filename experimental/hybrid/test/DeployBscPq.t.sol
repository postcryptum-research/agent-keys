// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {BscPqVectors} from "./BscPqVectors.sol";
import {DeployBscPq} from "../script/DeployBscPq.s.sol";
import {BscPqCheck} from "../src/BscPqCheck.sol";
import {HybridCheck} from "../src/HybridCheck.sol";

/// The BSC deploy script's modules are wired to its ML-DSA-65 check, each check to its precompile, and the checks
/// verify a standard signer's signature, with the precompiles stood in; on any chain but BSC testnet nothing is
/// deployed.
contract DeployBscPqTest is BscPqVectors {
    DeployBscPq internal script;

    function setUp() public {
        script = new DeployBscPq();
        _standInPrecompiles();
    }

    function test_deploy_wiresEachModuleToTheMlDsa65CheckAndEachCheckToItsPrecompile() public {
        DeployBscPq.Deployed memory d = script.deploy();
        assertEq(BscPqCheck(d.mlDsa65Check).PRECOMPILE(), ML_DSA_65);
        assertEq(BscPqCheck(d.slhDsaCheck).PRECOMPILE(), SLH_DSA);
        assertEq(address(HybridCheck(d.validator).SECOND()), d.mlDsa65Check, "the owner's validator over ML-DSA-65");
        assertEq(address(HybridCheck(d.recoveryValidator).SECOND()), d.mlDsa65Check, "the recovery's over ML-DSA-65");
        assertEq(address(HybridCheck(d.signer).SECOND()), d.mlDsa65Check, "the agent's signer over ML-DSA-65");

        bytes32 hash = keccak256("a message");
        assertTrue(BscPqCheck(d.mlDsa65Check).verify(hash, _mldsaKey("owner"), _mldsaSig("owner", hash)));
        (bytes memory key, bytes memory sig) = _slh("alice");
        assertTrue(BscPqCheck(d.slhDsaCheck).verify(SLH_DIGEST, key, sig));
        assertFalse(BscPqCheck(d.slhDsaCheck).verify(hash, key, sig), "another hash");
    }

    /// BSC itself and every other chain are refused before anything is deployed.
    function test_run_isRefusedOffBscTestnet() public {
        uint256[3] memory chains = [uint256(56), 1, 31337];
        for (uint256 i; i < chains.length; ++i) {
            vm.chainId(chains[i]);
            vm.expectRevert(bytes("the experiment's BSC deployment is for BSC testnet only"));
            script.run();
        }
    }
}
