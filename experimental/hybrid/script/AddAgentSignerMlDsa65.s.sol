// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {Script} from "forge-std/Script.sol";
import {MlDsa65Check} from "../src/MlDsa65Check.sol";
import {HybridSigner} from "../src/HybridSigner.sol";

/// For a network where `DeployHybrid` ran before 2026-12-12: deploys the agent's signer over the
/// ML-DSA-65 check already there, so that the agent's second key can be the one a chip holds
/// (the default since that day), and adds it to `deployments/<chainId>.json` as
/// `hybridSignerMlDsa65`. Nothing else is deployed or changed.
///
///   forge script script/AddAgentSignerMlDsa65.s.sol --rpc-url <url> --broadcast
contract AddAgentSignerMlDsa65 is Script {
    function run() external returns (address signer) {
        string memory file = string.concat("deployments/", vm.toString(block.chainid), ".json");
        address check = vm.parseJsonAddress(vm.readFile(file), ".mlDsa65Check");
        vm.startBroadcast();
        signer = deploy(check);
        vm.stopBroadcast();
        vm.writeJson(vm.toString(signer), file, ".hybridSignerMlDsa65");
    }

    /// The deployment itself, without the broadcast and the record: the test runs it.
    function deploy(address check) public returns (address) {
        // the check the file names must be there, and be the ML-DSA-65 one: it answers VERIFIER()
        require(check.code.length != 0, "no MlDsa65Check at that address");
        MlDsa65Check(check).VERIFIER();
        return address(new HybridSigner(MlDsa65Check(check)));
    }
}
