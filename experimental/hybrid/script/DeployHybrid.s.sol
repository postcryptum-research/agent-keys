// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {Script} from "forge-std/Script.sol";
import {MlDsa65Check} from "../src/MlDsa65Check.sol";
import {LeanSphincsCheck} from "../src/LeanSphincsCheck.sol";
import {HybridValidator} from "../src/HybridValidator.sol";
import {HybridRecoveryValidator} from "../src/HybridRecoveryValidator.sol";
import {HybridSigner} from "../src/HybridSigner.sol";

/// Deploys the hybrid experiment's modules, for a live run on a test network
/// (docs/POST_QUANTUM.md): the owner's and the recovery's validators over ML-DSA-65, and the
/// agent's signer over each scheme: ML-DSA-65, the key a chip holds (the default since
/// 2026-12-12), and the hash-based scheme, a sealed seed. An experiment's deployment: recorded under the
/// experiment's name (`deployments/<chainId>.json` of this folder), and installed by no regular
/// build of a tool; only the CLI's `hybrid-experimental` build reads it.
///
/// The ML-DSA-65 verifier is the bytecode `third_party/eth-act-ml-dsa-fv` carries, deployed as it
/// is: a creation prefix of twelve bytes copies it into place, and its code hash is held to the
/// file's.
///
///   forge script script/DeployHybrid.s.sol --rpc-url <url> --broadcast
contract DeployHybrid is Script {
    string internal constant VERIFIER_CODE = "third_party/eth-act-ml-dsa-fv/MlDsaOpt/65/opt.hex";

    struct Deployed {
        address verifier;
        address mlDsa65Check;
        address leanSphincsCheck;
        address validator;
        address recoveryValidator;
        address signer;
        address signerMlDsa65;
    }

    function run() external returns (Deployed memory d) {
        vm.startBroadcast();
        d = deploy();
        vm.stopBroadcast();
        string memory record = "hybrid";
        vm.serializeUint(record, "chainId", block.chainid);
        vm.serializeAddress(record, "mlDsa65Verifier", d.verifier);
        vm.serializeAddress(record, "mlDsa65Check", d.mlDsa65Check);
        vm.serializeAddress(record, "leanSphincsCheck", d.leanSphincsCheck);
        vm.serializeAddress(record, "hybridValidatorMlDsa65", d.validator);
        vm.serializeAddress(record, "hybridRecoveryValidatorMlDsa65", d.recoveryValidator);
        vm.serializeAddress(record, "hybridSignerLeanSphincs", d.signer);
        string memory json = vm.serializeAddress(record, "hybridSignerMlDsa65", d.signerMlDsa65);
        vm.writeJson(json, string.concat("deployments/", vm.toString(block.chainid), ".json"));
    }

    /// The deployment itself, without the broadcast and the record: the test runs it.
    function deploy() public returns (Deployed memory d) {
        bytes memory runtime = vm.parseBytes(string.concat("0x", vm.trim(vm.readFile(VERIFIER_CODE))));
        // PUSH2 length, DUP1, PUSH1 12, PUSH1 0, CODECOPY, PUSH1 0, RETURN: the runtime as it is
        bytes memory creation = abi.encodePacked(hex"61", uint16(runtime.length), hex"80600c6000396000f3", runtime);
        address verifier;
        assembly ("memory-safe") {
            verifier := create(0, add(creation, 32), mload(creation))
        }
        require(
            verifier != address(0) && verifier.codehash == keccak256(runtime), "the verifier is not the file's code"
        );
        d.verifier = verifier;
        MlDsa65Check mlDsa = new MlDsa65Check(verifier);
        LeanSphincsCheck lean = new LeanSphincsCheck();
        d.mlDsa65Check = address(mlDsa);
        d.leanSphincsCheck = address(lean);
        d.validator = address(new HybridValidator(mlDsa));
        d.recoveryValidator = address(new HybridRecoveryValidator(mlDsa));
        d.signer = address(new HybridSigner(lean));
        d.signerMlDsa65 = address(new HybridSigner(mlDsa));
    }
}
