// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {Test} from "forge-std/Test.sol";
import {DeployHybrid} from "../script/DeployHybrid.s.sol";
import {AddAgentSignerMlDsa65} from "../script/AddAgentSignerMlDsa65.s.sol";
import {MlDsa65Check} from "../src/MlDsa65Check.sol";
import {ISecondCheck} from "../src/ISecondCheck.sol";
import {HybridCheck} from "../src/HybridCheck.sol";

/// The deploy script's modules are wired as the split needs, and each check verifies what it
/// should: a hardware key store's ML-DSA-65 signature through the deployed verifier, and the
/// hash-based scheme's signature made outside the EVM. Each refuses another message.
contract DeployHybridTest is Test {
    function test_deploy_wiresTheSplitAndEachCheckVerifies() public {
        DeployHybrid script = new DeployHybrid();
        DeployHybrid.Deployed memory d = script.deploy();

        bytes memory runtime = vm.parseBytes(
            string.concat("0x", vm.trim(vm.readFile("third_party/eth-act-ml-dsa-fv/MlDsaOpt/65/opt.hex")))
        );
        assertEq(d.verifier.codehash, keccak256(runtime), "the verifier is the file's code");
        assertEq(MlDsa65Check(d.mlDsa65Check).VERIFIER(), d.verifier);
        assertEq(address(HybridCheck(d.validator).SECOND()), d.mlDsa65Check, "the owner's validator over ML-DSA-65");
        assertEq(address(HybridCheck(d.recoveryValidator).SECOND()), d.mlDsa65Check, "the recovery's over ML-DSA-65");
        assertEq(
            address(HybridCheck(d.signer).SECOND()), d.leanSphincsCheck, "the agent's signer over the hash-based scheme"
        );
        assertEq(address(HybridCheck(d.signerMlDsa65).SECOND()), d.mlDsa65Check, "the agent's signer over ML-DSA-65");

        // the networks deployed before 2026-12-12 get the agent's ML-DSA-65 signer alone, over their check
        AddAgentSignerMlDsa65 add = new AddAgentSignerMlDsa65();
        address added = add.deploy(d.mlDsa65Check);
        assertEq(address(HybridCheck(added).SECOND()), d.mlDsa65Check, "the added signer over the deployed check");
        vm.expectRevert(bytes("no MlDsa65Check at that address"));
        add.deploy(address(0xdead));

        // ML-DSA-65: the signature a hardware key store made (test/vectors/mldsa65-device)
        bytes32 message = keccak256("a message signed in a hardware key store");
        bytes memory key = vm.parseBytes(vm.trim(vm.readFile("test/vectors/mldsa65-device/device.pub")));
        bytes memory signature = vm.parseBytes(
            vm.trim(
                vm.readFile(
                    "test/vectors/mldsa65-device/ceeab596f134765ef4c2edb430b5ecf95012bef98c74fc6d13e10d1579afb481.sig"
                )
            )
        );
        assertTrue(
            ISecondCheck(d.mlDsa65Check).verify(message, key, signature), "ML-DSA-65 through the deployed verifier"
        );
        assertFalse(ISecondCheck(d.mlDsa65Check).verify(keccak256("another"), key, signature));

        // the hash-based scheme: the signature the signer outside the EVM made (test/vectors/leansphincs)
        message = keccak256("a message signed outside the EVM");
        key = vm.parseBytes(vm.trim(vm.readFile("test/vectors/leansphincs/outside.pub")));
        signature = vm.parseBytes(vm.trim(vm.readFile("test/vectors/leansphincs/outside.sig")));
        assertTrue(ISecondCheck(d.leanSphincsCheck).verify(message, key, signature), "the hash-based scheme");
        assertFalse(ISecondCheck(d.leanSphincsCheck).verify(keccak256("another"), key, signature));
    }
}
