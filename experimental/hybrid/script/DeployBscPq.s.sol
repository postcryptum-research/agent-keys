// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {Script} from "forge-std/Script.sol";
import {BscPqCheck} from "../src/BscPqCheck.sol";
import {HybridValidator} from "../src/HybridValidator.sol";
import {HybridRecoveryValidator} from "../src/HybridRecoveryValidator.sol";
import {HybridSigner} from "../src/HybridSigner.sol";

/// For BSC testnet only: deploys the hybrid modules over BNB Smart Chain's post-quantum precompiles (BEP-736),
/// through `BscPqCheck`: a check for ML-DSA-65 and one for SLH-DSA-SHA2-128s, and over the ML-DSA-65 one the
/// owner's and the recovery's validators and the agent's signer. An experiment's deployment: recorded under the
/// experiment's name in `deployments/97.json`, which it writes and which must not exist yet. The modules are
/// recorded under the names the CLI's `hybrid-experimental` build reads for an `mldsa65` key
/// (`hybridValidatorMlDsa65`, `hybridRecoveryValidatorMlDsa65`, `hybridSignerMlDsa65`). No modules over the SLH-DSA
/// check: the CLI names its SLH-DSA modules for Arc, and would neither use nor refuse as a mandate's target a signer
/// recorded under another name.
///
/// The deployer is the account forge is given, as for the experiment's other deployments:
///
///   forge script script/DeployBscPq.s.sol --rpc-url <BSC testnet's url> --broadcast <the deployer's account flags>
///
/// The test framework's EVM has no such precompiles, so the script cannot ask them: it checks the chain's id, and
/// what the deployed checks answer is asked of the chain afterwards (`deployments/README.md`).
contract DeployBscPq is Script {
    struct Deployed {
        address mlDsa65Check;
        address slhDsaCheck;
        address validator;
        address recoveryValidator;
        address signer;
    }

    /// BSC testnet; the precompiles came with Hooke there, on 2026-12-21. Not BSC itself: the experiment is on no
    /// mainnet.
    uint256 internal constant BSC_TESTNET = 97;

    function run() external returns (Deployed memory d) {
        require(block.chainid == BSC_TESTNET, "the experiment's BSC deployment is for BSC testnet only");
        string memory file = "deployments/97.json";
        require(!vm.exists(file), "BSC testnet already has a record of the experiment");
        vm.startBroadcast();
        d = deploy();
        vm.stopBroadcast();
        string memory record = "hybrid";
        vm.serializeUint(record, "chainId", block.chainid);
        vm.serializeAddress(record, "bscMlDsa65Check", d.mlDsa65Check);
        vm.serializeAddress(record, "bscSlhDsaCheck", d.slhDsaCheck);
        vm.serializeAddress(record, "hybridValidatorMlDsa65", d.validator);
        vm.serializeAddress(record, "hybridRecoveryValidatorMlDsa65", d.recoveryValidator);
        string memory json = vm.serializeAddress(record, "hybridSignerMlDsa65", d.signer);
        vm.writeJson(json, file);
    }

    /// The deployment itself, without the broadcast and the record: the test runs it.
    function deploy() public returns (Deployed memory d) {
        BscPqCheck mlDsa = new BscPqCheck(0x0000000000000000000000000000000000000071);
        d.mlDsa65Check = address(mlDsa);
        d.slhDsaCheck = address(new BscPqCheck(0x0000000000000000000000000000000000000072));
        d.validator = address(new HybridValidator(mlDsa));
        d.recoveryValidator = address(new HybridRecoveryValidator(mlDsa));
        d.signer = address(new HybridSigner(mlDsa));
    }
}
