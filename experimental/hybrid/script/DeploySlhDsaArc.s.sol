// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {Script} from "forge-std/Script.sol";
import {SlhDsaArcCheck} from "../src/SlhDsaArcCheck.sol";
import {HybridValidator} from "../src/HybridValidator.sol";
import {HybridRecoveryValidator} from "../src/HybridRecoveryValidator.sol";
import {HybridSigner} from "../src/HybridSigner.sol";

/// For Arc only: deploys the hybrid modules over SLH-DSA, which Arc's own precompile verifies
/// (`SlhDsaArcCheck`): the check, the owner's and the recovery's validators, and the agent's
/// signer. It adds them to `deployments/<chainId>.json` as `slhDsaArcCheck`,
/// `hybridValidatorSlhDsaArc`, `hybridRecoveryValidatorSlhDsaArc` and `hybridSignerSlhDsaArc`;
/// nothing else in the record changes. On a chain where the precompile does not answer, nothing
/// is deployed.
///
///   forge script script/DeploySlhDsaArc.s.sol --rpc-url <Arc's url> --broadcast
contract DeploySlhDsaArc is Script {
    struct Deployed {
        address check;
        address validator;
        address recoveryValidator;
        address signer;
    }

    function run() external returns (Deployed memory d) {
        string memory file = string.concat("deployments/", vm.toString(block.chainid), ".json");
        require(vm.exists(file), "no record of the experiment for this chain");
        vm.startBroadcast();
        d = deploy();
        vm.stopBroadcast();
        vm.writeJson(vm.toString(d.check), file, ".slhDsaArcCheck");
        vm.writeJson(vm.toString(d.validator), file, ".hybridValidatorSlhDsaArc");
        vm.writeJson(vm.toString(d.recoveryValidator), file, ".hybridRecoveryValidatorSlhDsaArc");
        vm.writeJson(vm.toString(d.signer), file, ".hybridSignerSlhDsaArc");
    }

    /// The deployment itself, without the broadcast and the record: the test runs it.
    function deploy() public returns (Deployed memory d) {
        // the probe the tests use: a zero key, message and signature; Arc's precompile answers
        // one word (false), an address without it answers nothing
        (bool ok, bytes memory answer) = address(0x1800000000000000000000000000000000000004)
            .staticcall(
                abi.encodeWithSignature(
                    "verifySlhDsaSha2128s(bytes,bytes,bytes)", new bytes(32), new bytes(32), new bytes(7856)
                )
            );
        require(ok && answer.length == 32, "Arc's SLH-DSA precompile does not answer on this chain");
        SlhDsaArcCheck check = new SlhDsaArcCheck();
        d.check = address(check);
        d.validator = address(new HybridValidator(check));
        d.recoveryValidator = address(new HybridRecoveryValidator(check));
        d.signer = address(new HybridSigner(check));
    }
}
