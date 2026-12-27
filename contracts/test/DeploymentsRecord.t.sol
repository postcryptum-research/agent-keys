// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {Test} from "forge-std/Test.sol";
import {Deploy} from "../script/Deploy.s.sol";
import {DeployCallRules} from "../script/DeployCallRules.s.sol";

/// @dev The compiler settings recorded in the deployments files (issue #123)
/// are the ones `foundry.toml` builds with. The deploy script writes them, so
/// the script's constants, `foundry.toml` and every recorded chain's file must
/// agree; a file that lacks them fails here until they are added.
contract DeploymentsRecordTest is Test {
    /// @dev Chains with a deployments file in this repository: Base Sepolia,
    /// Sepolia, Arc testnet, BNB Smart Chain testnet and Arbitrum Sepolia. The
    /// staker test asks a file of every chain listed here.
    uint256[5] internal chains = [uint256(84532), uint256(11155111), uint256(5042002), uint256(97), uint256(421614)];

    function test_recordedBuildIsFoundryToml() public {
        // The settings foundry.toml builds every contract with
        string memory toml = vm.readFile("foundry.toml");
        string memory solc = vm.parseTomlString(toml, ".profile.default.solc");
        string memory evmVersion = vm.parseTomlString(toml, ".profile.default.evm_version");
        bool viaIR = vm.parseTomlBool(toml, ".profile.default.via_ir");

        // The deploy script writes its own constants into the file it records
        Deploy script = new Deploy();
        assertEq(script.SOLC(), solc, "Deploy.s.sol SOLC differs from foundry.toml");
        assertEq(script.EVM_VERSION(), evmVersion, "Deploy.s.sol EVM_VERSION differs from foundry.toml");
        assertEq(script.VIA_IR(), viaIR, "Deploy.s.sol VIA_IR differs from foundry.toml");

        // and a run of it in another mode than the one it records stops: this script
        // is compiled with the test, in the tests' mode
        assertFalse(script.compiledThroughIR(), "the tests are compiled through the IR");
        vm.expectRevert(bytes("not the code that is deployed: run `forge clean` and this again"));
        script.run();
        DeployCallRules rules = new DeployCallRules();
        vm.expectRevert(bytes("not the code that is deployed: run `forge clean` and this again"));
        rules.rules("Any", address(this), address(this));

        // Every chain's recorded file carries the same values. One without
        // `viaIR` is from before that setting: its instances were not built through the IR
        uint256 checked;
        for (uint256 i; i < chains.length; ++i) {
            string memory path = string.concat("deployments/", vm.toString(chains[i]), ".json");
            if (!vm.exists(path)) continue;
            string memory recorded = vm.readFile(path);
            assertEq(vm.parseJsonString(recorded, ".solc"), solc, string.concat(path, ": solc"));
            assertEq(vm.parseJsonString(recorded, ".evmVersion"), evmVersion, string.concat(path, ": evmVersion"));
            if (vm.keyExistsJson(recorded, ".viaIR")) {
                assertEq(vm.parseJsonBool(recorded, ".viaIR"), viaIR, string.concat(path, ": viaIR"));
            }
            ++checked;
        }
        // Base Sepolia's file at least: the test is not vacuous
        assertGt(checked, 0, "no deployments file was checked");
    }

    /// @dev Every chain's file names as `kernelFactoryStaker` the staker the
    /// deploy script writes for that chain, so that a run of the script
    /// leaves it where it is: on Arc testnet this project's staked instance,
    /// ZeroDev's holding no stake there (docs/DEPLOYMENTS.md).
    function test_eachFileNamesTheStakerTheScriptWrites() public {
        Deploy script = new Deploy();
        uint256 checked;
        for (uint256 i; i < chains.length; ++i) {
            string memory path = string.concat("deployments/", vm.toString(chains[i]), ".json");
            if (!vm.exists(path)) continue;
            vm.chainId(chains[i]);
            assertEq(
                vm.parseJsonAddress(vm.readFile(path), ".kernelFactoryStaker"),
                script.kernelFactoryStaker(),
                string.concat(path, ": kernelFactoryStaker")
            );
            ++checked;
        }
        assertEq(checked, chains.length, "a chain's deployments file is missing");
    }

    /// @dev The least delay a file records beside its recovery validator with a
    /// delay (#588) is the one the deploy script gives that chain: ten minutes
    /// on a test network, one day on any other. A file from before the
    /// validator was deployed records none. Whether the instance holds that
    /// delay is read on the chain, by the rehearsal and after the broadcast.
    function test_theRecordedLeastRecoveryDelayIsTheScripts() public {
        Deploy script = new Deploy();
        string memory key = ".timelockedP256RecoveryValidatorMinDelay";
        for (uint256 i; i < chains.length; ++i) {
            string memory path = string.concat("deployments/", vm.toString(chains[i]), ".json");
            if (!vm.exists(path)) continue;
            string memory recorded = vm.readFile(path);
            if (!vm.keyExistsJson(recorded, key)) continue;
            assertTrue(
                vm.keyExistsJson(recorded, ".timelockedP256RecoveryValidator"),
                string.concat(path, ": a delay of no instance")
            );
            vm.chainId(chains[i]);
            assertEq(vm.parseJsonUint(recorded, key), script.isTestNetwork() ? 10 minutes : 1 days, path);
        }
        // the two values the script can record, by the kind of chain
        vm.chainId(84532);
        assertTrue(script.isTestNetwork());
        vm.chainId(1);
        assertFalse(script.isTestNetwork());
    }

    /// @dev Every address a chain's deployments file records is on
    /// docs/DEPLOYMENTS.md, written as the file writes it (checksummed), so
    /// the page cannot fall behind a deployment.
    function test_everyRecordedAddressIsOnTheDeploymentsPage() public {
        string memory page = vm.readFile("../docs/DEPLOYMENTS.md");
        uint256 checked;
        for (uint256 i; i < chains.length; ++i) {
            string memory path = string.concat("deployments/", vm.toString(chains[i]), ".json");
            if (!vm.exists(path)) continue;
            string memory recorded = vm.readFile(path);
            string[] memory keys = vm.parseJsonKeys(recorded, "$");
            for (uint256 k; k < keys.length; ++k) {
                // The keys that are not addresses
                bytes32 h = keccak256(bytes(keys[k]));
                if (h == keccak256("chainId") || h == keccak256("solc") || h == keccak256("evmVersion")) continue;
                if (h == keccak256("viaIR")) continue;
                if (h == keccak256("withdrawn")) continue; // the marks: test_everyWithdrawnMarkIsOnTheDeploymentsPage
                // a number of seconds: test_theRecordedLeastRecoveryDelayIsTheScripts
                if (h == keccak256("timelockedP256RecoveryValidatorMinDelay")) continue;
                address a = vm.parseJsonAddress(recorded, string.concat(".", keys[k]));
                // A page that does not name the address fails, with the key and the file
                assertTrue(
                    vm.indexOf(page, vm.toString(a)) != type(uint256).max,
                    string.concat(path, ": ", keys[k], " ", vm.toString(a), " is not on docs/DEPLOYMENTS.md")
                );
                ++checked;
            }
        }
        assertGt(checked, 0, "no recorded address was checked");
    }

    /// @dev What of a file's `withdrawn` marks (issue #316) the page lacks:
    /// each marked module's address, as the page writes addresses
    /// (checksummed), and its reason, word for word. A module is withdrawn
    /// for the tools by the file and for a reader by the page; the two say
    /// the same.
    /// @param recorded A deployments file's text.
    /// @param page The text of docs/DEPLOYMENTS.md.
    /// @return missing "" when the page has every mark, or the first thing it lacks.
    function withdrawnMissingFrom(string memory recorded, string memory page)
        public
        view
        returns (string memory missing)
    {
        if (!vm.keyExistsJson(recorded, ".withdrawn")) return "";
        string[] memory modules = vm.parseJsonKeys(recorded, ".withdrawn");
        for (uint256 i; i < modules.length; ++i) {
            string memory module = vm.toString(vm.parseAddress(modules[i]));
            if (vm.indexOf(page, module) == type(uint256).max) return string.concat("the address ", module);
            string memory reason = vm.parseJsonString(recorded, string.concat(".withdrawn['", modules[i], "']"));
            if (vm.indexOf(page, reason) == type(uint256).max) {
                return string.concat("the reason of ", module, ": ", reason);
            }
        }
        return "";
    }

    /// @dev Every chain's file against the page as it stands.
    function test_everyWithdrawnMarkIsOnTheDeploymentsPage() public view {
        string memory page = vm.readFile("../docs/DEPLOYMENTS.md");
        for (uint256 i; i < chains.length; ++i) {
            string memory path = string.concat("deployments/", vm.toString(chains[i]), ".json");
            if (!vm.exists(path)) continue;
            assertEq(
                withdrawnMissingFrom(vm.readFile(path), page), "", string.concat(path, ": docs/DEPLOYMENTS.md lacks")
            );
        }
    }

    /// @dev The check itself, on a file with a mark: no file of this
    /// repository carries one today, so the test above has nothing to find.
    function test_aWithdrawnMarkMustBeOnThePageWithItsReason() public view {
        string memory recorded =
            '{"chainId": 84532, "agentPolicyV1": "0x6e0000000000000000000000000000000000006e", "withdrawn": {"0x6e0000000000000000000000000000000000006e": "a budget can be passed (finding 7)"}}';
        string memory module = vm.toString(address(0x6E0000000000000000000000000000000000006E));
        // the address and the reason, both: nothing is missing
        string memory page =
            string.concat("| AgentPolicy v1 | ", module, " | withdrawn: a budget can be passed (finding 7) |");
        assertEq(withdrawnMissingFrom(recorded, page), "");
        // the address without the reason
        assertEq(
            withdrawnMissingFrom(recorded, string.concat("| AgentPolicy v1 | ", module, " |")),
            string.concat("the reason of ", module, ": a budget can be passed (finding 7)")
        );
        // the reason in other words
        assertEq(
            withdrawnMissingFrom(recorded, string.concat("| ", module, " | withdrawn: a budget could be passed |")),
            string.concat("the reason of ", module, ": a budget can be passed (finding 7)")
        );
        // the reason without the address
        assertEq(
            withdrawnMissingFrom(recorded, "withdrawn: a budget can be passed (finding 7)"),
            string.concat("the address ", module)
        );
        // a file without marks asks nothing of the page
        assertEq(withdrawnMissingFrom('{"chainId": 84532}', ""), "");
    }
}
