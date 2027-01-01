// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {Test} from "forge-std/Test.sol";
import {Deploy} from "../script/Deploy.s.sol";
import {DeployFactoryStaker} from "../script/DeployFactoryStaker.s.sol";
import {AgentPolicy} from "../src/AgentPolicy.sol";
import {deployPolicy, deployPolicyBeforeRecords} from "./PolicyParts.sol";
import {IAgentPolicy} from "../src/policy/IAgentPolicy.sol";
import {PolicyInstall} from "../src/policy/PolicyInstall.sol";
import {PolicyRecords} from "../src/policy/PolicyRecords.sol";
import {PolicyViews} from "../src/policy/PolicyViews.sol";
import {TimelockedP256RecoveryValidator} from "../src/TimelockedP256RecoveryValidator.sol";
import {GatewayIntentDecoder} from "../src/venues/GatewayIntentDecoder.sol";
import {JobEscrowDecoder} from "../src/venues/JobEscrowDecoder.sol";
import {X402ChannelDecoder} from "../src/venues/X402ChannelDecoder.sol";

/// @dev How the deploy script names a superseded instance when a redeploy
/// replaces it (`REDEPLOY=true`, house rule 9): `<name>V<n>`, one above the
/// highest version the file records, so that live accounts can still be
/// found and moved.
import {ConduitStandIn} from "./SeaportTrading.t.sol";
import {GatewayWalletStandIn} from "./GatewayIntentDecoder.t.sol";
import {JobEscrowStandIn} from "./JobEscrow.t.sol";
import {ReceivingToken} from "./X402Channel.t.sol";
import {MockToken} from "./AgentPermission.t.sol";
import {deployed} from "./Deployed.sol";

/// @dev The script, one deployment at a time.
contract DeployInSteps is Deploy {
    function deploy(string memory name, bytes memory creationCode) external returns (address) {
        return _deploy(name, creationCode);
    }
}

contract DeployScriptTest is Test {
    Deploy internal script = new Deploy();

    function test_aVersionedKeyIsReadAsSuch() public view {
        // Positive: a name, `V`, a number
        (bool v, string memory base, uint256 n) = script.versionOf("agentPolicyV8");
        assertTrue(v);
        assertEq(base, "agentPolicy");
        assertEq(n, 8);
        (v, base, n) = script.versionOf("p256ValidatorV12");
        assertTrue(v);
        assertEq(base, "p256Validator");
        assertEq(n, 12);
        // Negative: no number, a leading zero, no name, no `V`, a current key
        string[8] memory not_ =
            ["agentPolicyV", "agentPolicyV08", "V1", "agentPolicy8", "p256Validator", "solc", "evmVersion", "viaIR"];
        for (uint256 i; i < not_.length; i++) {
            (v,,) = script.versionOf(not_[i]);
            assertFalse(v, not_[i]);
        }
    }

    /// The install code is recorded for a policy that has one, and not for a
    /// recorded policy from before the division (#251), whose `INSTALL` reverts;
    /// the view and the records code likewise, which the instances on the test
    /// networks lack.
    function test_theInstallCodeIsReadOnlyFromAPolicyThatHasIt() public {
        address nonceAssert = deployed("SafeNonceAssert");
        IAgentPolicy policy = deployPolicy(nonceAssert);
        assertEq(script.installOf(address(policy)), policy.INSTALL());
        assertTrue(policy.INSTALL() != address(0));
        assertEq(script.viewsOf(address(policy)), policy.VIEWS());
        assertTrue(policy.VIEWS() != address(0));
        assertEq(script.recordsOf(address(policy)), policy.RECORDS());
        assertTrue(policy.RECORDS() != address(0));
        // code without `INSTALL`, as an earlier, whole policy is
        assertEq(script.installOf(nonceAssert), address(0));
        assertEq(script.installOf(makeAddr("nothing here")), address(0));
        // a policy from before the division answers neither
        vm.etch(address(0xDE9107ED), vm.parseBytes(vm.readFile(WHOLE_POLICY)));
        assertEq(script.installOf(address(0xDE9107ED)), address(0));
        assertEq(script.viewsOf(address(0xDE9107ED)), address(0));
        assertEq(script.recordsOf(address(0xDE9107ED)), address(0));
        // a policy of the kind the test networks run, which created its install
        // code, answers `INSTALL` and not `VIEWS`
        bytes memory creation =
            abi.encodePacked(vm.parseBytes(vm.readFile(POLICY_BEFORE_VIEWS)), abi.encode(nonceAssert));
        address before;
        assembly {
            before := create(0, add(creation, 0x20), mload(creation))
        }
        assertTrue(script.installOf(before) != address(0));
        assertEq(script.viewsOf(before), address(0));
        assertEq(script.recordsOf(before), address(0));
        // and the kind of #534, with its views part and not its records part
        IAgentPolicy split = deployPolicyBeforeRecords(nonceAssert);
        assertEq(script.viewsOf(address(split)), split.VIEWS());
        assertEq(script.recordsOf(address(split)), address(0));
    }

    /// The runtime code of the policy deployed to Base Sepolia on 2026-11-27,
    /// a whole one, before the division.
    string internal constant WHOLE_POLICY =
        "test/vectors/agent-policy-84532-0xdA16ba0d5C8aC6D5599A444c1e1e3bCD6c97c0C6.hex";
    /// The creation code of the policy as commit
    /// `39b936962895995936d4bf9e7963c3692041c213` builds it: it creates its
    /// install code and answers its views itself.
    string internal constant POLICY_BEFORE_VIEWS =
        "test/vectors/agent-policy-39b936962895995936d4bf9e7963c3692041c213-initcode.hex";

    /// The canonical CREATE2 deployer's runtime code, where a test chain lacks it.
    bytes internal constant CREATE2_DEPLOYER_CODE =
        hex"7fffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffe03601600081602082378035828234f58015156039578182fd5b8082525050506014600cf3";

    /// The policy and its parts as the script deploys them: `PolicyInstall`,
    /// then `PolicyViews`, then `PolicyRecords`, then `AgentPolicy`, each at
    /// the CREATE2 address of its creation code through the canonical
    /// deployer (salt 0), the policy's with the parts' addresses and this
    /// build's code hashes for them. The policy names its parts and answers a
    /// view and its own functions at its address. Deployed before its parts,
    /// the policy is refused: its constructor finds no code where they go.
    function test_thePolicyIsDeployedAfterItsPartsAtTheirAddresses() public {
        address deployer = 0x4e59b44847b379578588920cA78FbF26c0B4956C;
        if (deployer.code.length == 0) vm.etch(deployer, CREATE2_DEPLOYER_CODE);
        address nonceAssert = deployed("SafeNonceAssert");
        address install = vm.computeCreate2Address(0, keccak256(type(PolicyInstall).creationCode));
        address views = vm.computeCreate2Address(0, keccak256(type(PolicyViews).creationCode));
        address records = vm.computeCreate2Address(0, keccak256(type(PolicyRecords).creationCode));
        bytes memory creation = script.policyCreationCode(nonceAssert, install, views, records);
        address policy = vm.computeCreate2Address(0, keccak256(creation));
        assertEq(
            creation,
            abi.encodePacked(
                type(AgentPolicy).creationCode,
                abi.encode(
                    nonceAssert,
                    install,
                    keccak256(type(PolicyInstall).runtimeCode),
                    views,
                    keccak256(type(PolicyViews).runtimeCode),
                    records,
                    keccak256(type(PolicyRecords).runtimeCode)
                )
            )
        );

        // the policy first: its parts have no code yet, and its creation fails
        (bool ok, bytes memory ret) = deployer.call(abi.encodePacked(bytes32(0), creation));
        assertTrue(!ok || ret.length != 20, "the policy was created before its parts");
        assertEq(policy.code.length, 0);

        (address i, address v, address r, address p) = script.deployPolicyAndParts(nonceAssert);
        assertEq(i, install, "PolicyInstall");
        assertEq(v, views, "PolicyViews");
        assertEq(r, records, "PolicyRecords");
        assertEq(p, policy, "AgentPolicy");
        assertEq(install.codehash, keccak256(type(PolicyInstall).runtimeCode));
        assertEq(views.codehash, keccak256(type(PolicyViews).runtimeCode));
        assertEq(records.codehash, keccak256(type(PolicyRecords).runtimeCode));
        assertEq(IAgentPolicy(policy).INSTALL(), install);
        assertEq(IAgentPolicy(policy).VIEWS(), views);
        assertEq(IAgentPolicy(policy).RECORDS(), records);
        assertEq(IAgentPolicy(policy).NONCE_ASSERT(), nonceAssert);
        // a view, through the fallback, and the policy's own answer
        assertEq(IAgentPolicy(policy).usedIds(address(this)), 0);
        assertFalse(IAgentPolicy(policy).isInitialized(address(this)));
        // a second run finds all four where they are
        (i, v, r, p) = script.deployPolicyAndParts(nonceAssert);
        assertEq(abi.encode(i, v, r, p), abi.encode(install, views, records, policy));
    }

    /// The bid decoder is deployed where Seaport is, with the conduit its orders name.
    function test_seaportIsHereOnlyWithItsConduit() public {
        address seaport = 0x0000000000000068F116a894984e2DB1123eB395;
        bytes32 key = 0x0000007b02230091a7ed01230072f7006a004d60a8d4e71d599b8104250f0000;
        assertFalse(script.seaportIsHere(), "no code at Seaport's address");
        // a Seaport whose controller knows another key
        deployCodeTo(
            "SeaportTrading.t.sol:SeaportStandIn", abi.encode(bytes32(uint256(key) ^ 1), new ConduitStandIn()), seaport
        );
        assertFalse(script.seaportIsHere(), "no conduit behind the key");
        deployCodeTo("SeaportTrading.t.sol:SeaportStandIn", abi.encode(key, new ConduitStandIn()), seaport);
        assertTrue(script.seaportIsHere());
    }

    /// The Gateway decoder is deployed on the four test networks Gateway runs
    /// on, for the wallet at the same address on each, and nowhere else yet:
    /// a run on any other chain records no `gatewayIntentDecoder`.
    function test_theGatewayWalletIsNamedOnTheTestNetworksOnly() public {
        address wallet = 0x0077777d7EBA4688BDeF3E311b846F25870A19B9;
        uint256[4] memory named = [uint256(11155111), 84532, 5042002, 421614];
        for (uint256 i; i < named.length; i++) {
            vm.chainId(named[i]);
            assertEq(script.gatewayWallet(), wallet);
        }
        // BNB Smart Chain testnet among them: Gateway does not run there
        uint256[6] memory others = [uint256(1), 8453, 42161, 56, 97, 31337];
        for (uint256 i; i < others.length; i++) {
            vm.chainId(others[i]);
            assertEq(script.gatewayWallet(), address(0));
        }
        // where the wallet is, the decoder is built for it; where it has no code, the script deploys none
        vm.chainId(5042002);
        assertEq(script.gatewayWallet().code.length, 0);
        // the stand-in's domain and signing domain are immutables: its code carries them
        bytes32 separator = 0x23a37920eca61226c76d13c4462857a362147e4b18da665dba894fa297ae4f34;
        vm.etch(wallet, address(new GatewayWalletStandIn(26, separator)).code);
        GatewayIntentDecoder decoder =
            GatewayIntentDecoder(deployed("GatewayIntentDecoder", abi.encode(script.gatewayWallet())));
        assertEq(decoder.venue(), wallet);
        assertEq(decoder.domain(), 26);
    }

    /// The job escrow's decoder is deployed on Arc testnet only, for the
    /// escrow read there: a run on any other chain records no `jobEscrowDecoder`.
    function test_theJobEscrowIsNamedOnArcTestnetOnly() public {
        uint256[9] memory others = [uint256(1), 8453, 42161, 56, 97, 84532, 11155111, 421614, 31337];
        for (uint256 i; i < others.length; i++) {
            vm.chainId(others[i]);
            assertEq(script.jobEscrow(), address(0), vm.toString(others[i]));
        }
        vm.chainId(5042002);
        address escrow = 0x0747EEf0706327138c69792bF28Cd525089e4583;
        assertEq(script.jobEscrow(), escrow);
        assertEq(escrow.code.length, 0, "where it has no code, the script deploys none");
        // the stand-in's token is an immutable: its code carries it
        MockToken paidIn = new MockToken();
        vm.etch(escrow, address(new JobEscrowStandIn(paidIn)).code);
        JobEscrowDecoder decoder = JobEscrowDecoder(deployed("JobEscrowDecoder", abi.encode(script.jobEscrow())));
        assertEq(decoder.venue(), escrow);
        assertEq(decoder.token(), address(paidIn));
    }

    /// x402's payment channels: the decoder is deployed on the four test
    /// networks with Circle's USDC, once the escrow, its collector and the
    /// token all have code there.
    function test_theChannelsTokenIsNamedOnFourTestNetworksOnly() public {
        uint256[6] memory others = [uint256(1), 8453, 42161, 56, 97, 31337];
        for (uint256 i; i < others.length; i++) {
            vm.chainId(others[i]);
            assertEq(script.channelToken(), address(0), vm.toString(others[i]));
        }
        uint256[4] memory named = [uint256(84532), 11155111, 421614, 5042002];
        address escrow = 0x4020074e9dF2ce1deE5A9C1b5c3f541D02a10003;
        address collector = 0x4020806089470a89826cB9fB1f4059150b550004;
        for (uint256 i; i < named.length; i++) {
            vm.chainId(named[i]);
            ReceivingToken token = ReceivingToken(script.channelToken());
            assertTrue(address(token) != address(0));
            assertFalse(script.channelsAreHere(), "nothing has code");
            deployCodeTo("X402Channel.t.sol:ChannelEscrowStandIn", abi.encode("x402 Batch Settlement"), escrow);
            assertFalse(script.channelsAreHere(), "no collector");
            deployCodeTo("X402Channel.t.sol:CollectorStandIn", abi.encode(escrow), collector);
            assertFalse(script.channelsAreHere(), "no token");
            deployCodeTo("X402Channel.t.sol:ReceivingToken", address(token));
            assertTrue(script.channelsAreHere());
            X402ChannelDecoder decoder =
                X402ChannelDecoder(deployed("X402ChannelDecoder", abi.encode(escrow, collector, token)));
            assertEq(decoder.venue(), escrow);
            assertEq(decoder.spender(), collector);
            assertEq(decoder.token(), address(token));
            vm.etch(escrow, "");
            vm.etch(collector, "");
            vm.etch(address(token), "");
        }
    }

    /// #588: the validator with a delay is deployed taking a delay from ten
    /// minutes on the test networks this project deploys to and on the local
    /// chain, and from one day on every other: a mainnet, and a chain this
    /// script has never heard of.
    function test_theLeastRecoveryDelayIsTenMinutesOnTheTestNetworksOnly() public {
        DeployInSteps steps = new DeployInSteps();
        uint256[6] memory rehearsed = [uint256(84532), 11155111, 5042002, 97, 421614, 31337];
        for (uint256 i; i < rehearsed.length; i++) {
            vm.chainId(rehearsed[i]);
            assertTrue(script.isTestNetwork());
        }
        uint256[8] memory others = [uint256(1), 8453, 42161, 56, 10, 137, 5042001, 0];
        for (uint256 i; i < others.length; i++) {
            vm.chainId(others[i]);
            assertFalse(script.isTestNetwork());
        }
        // the instance `run` deploys on each kind of chain: the code it is given
        vm.chainId(84532);
        address short = steps.deploy("rehearsal", script.timelockedRecoveryCode());
        assertEq(TimelockedP256RecoveryValidator(short).MIN_DELAY(), 10 minutes);
        vm.chainId(8453);
        address held = steps.deploy("held", script.timelockedRecoveryCode());
        assertEq(TimelockedP256RecoveryValidator(held).MIN_DELAY(), 1 days);
        // two instances: the address says which least delay it holds
        assertTrue(short != held);
    }

    /// The swap router each chain's decoder is built for: Uniswap's
    /// SwapRouter02 where Uniswap lists one, PancakeSwap's SmartRouter on BNB
    /// Smart Chain testnet, and none on a chain this script does not name,
    /// where no `swapRouter02Decoder` is deployed.
    function test_eachChainsSwapRouter() public {
        uint256[8] memory chains = [uint256(1), 42161, 8453, 56, 11155111, 84532, 421614, 97];
        address[8] memory routers = [
            0x68b3465833fb72A70ecDF485E0e4C7bD8665Fc45,
            0x68b3465833fb72A70ecDF485E0e4C7bD8665Fc45,
            0x2626664c2603336E57B271c5C0b26F421741e481,
            0xB971eF87ede563556b2ED4b1C0b0019111Dd85d2,
            0x3bFA4769FB09eefC5a80d6E87c3B9C650f7Ae48E,
            0x94cC0AaC535CCDB3C01d6787D6413C739ae12bc4,
            0x101F443B4d1b059569D643917553c771E1b9663E,
            0x9a489505a00cE272eAa5e07Dba6491314CaE3796
        ];
        for (uint256 i; i < chains.length; i++) {
            vm.chainId(chains[i]);
            assertEq(script.swapRouter02(), routers[i], vm.toString(chains[i]));
        }
        uint256[2] memory none = [uint256(5042002), 31337];
        for (uint256 i; i < none.length; i++) {
            vm.chainId(none[i]);
            assertEq(script.swapRouter02(), address(0), vm.toString(none[i]));
        }
    }

    /// The staker an account's first operation names: this project's on the
    /// two chains where ZeroDev's holds no stake, and that is the address
    /// `DeployFactoryStaker.s.sol` deploys for the gas wallet, its owner, from
    /// this build; ZeroDev's everywhere else.
    function test_eachChainsFactoryStaker() public {
        address own = new DeployFactoryStaker().stakerAddress(0x52370eE170c0E2767B32687166791973a0dE7966);
        uint256[2] memory ours = [uint256(5042002), 97];
        for (uint256 i; i < ours.length; i++) {
            vm.chainId(ours[i]);
            assertEq(script.kernelFactoryStaker(), own, vm.toString(ours[i]));
        }
        assertEq(own, 0x59BFDaFF5Ee421a89a03fc2Ffa8A227c47f54710);
        uint256[6] memory zeroDevs = [uint256(84532), 11155111, 421614, 1, 56, 31337];
        for (uint256 i; i < zeroDevs.length; i++) {
            vm.chainId(zeroDevs[i]);
            assertEq(script.kernelFactoryStaker(), 0xd703aaE79538628d27099B8c4f621bE4CCd142d5, vm.toString(zeroDevs[i]));
        }
    }

    /// A decoder of rules has a key of its own, which a rewrite of the file keeps.
    function test_aRulesKeyIsReadAsSuch() public view {
        assertTrue(script.isRulesKey("callRulesAaveV3Pool"));
        assertTrue(script.isRulesKey("callRulesX"));
        string[6] memory not_ = ["callRules", "callRule", "CallRulesAave", "cowSwapDecoder", "swapRouter02Decoder", ""];
        for (uint256 i; i < not_.length; i++) {
            assertFalse(script.isRulesKey(not_[i]), not_[i]);
        }
    }

    function test_theNextVersionIsOneAboveTheHighestRecorded() public view {
        string[] memory keys = new string[](7);
        keys[0] = "agentPolicy";
        keys[1] = "agentPolicyV1";
        keys[2] = "agentPolicyV8";
        keys[3] = "agentPolicyV3";
        keys[4] = "p256Validator";
        keys[5] = "p256ValidatorV1";
        keys[6] = "safeNonceAssert";
        assertEq(script.nextVersionKey(keys, "agentPolicy"), "agentPolicyV9");
        assertEq(script.nextVersionKey(keys, "p256Validator"), "p256ValidatorV2");
        // None recorded yet: V1
        assertEq(script.nextVersionKey(keys, "safeNonceAssert"), "safeNonceAssertV1");
        // A name that is a prefix of another is not confused with it
        assertEq(script.nextVersionKey(keys, "agentPolicyV"), "agentPolicyVV1");
    }

    /// @dev The gas limit of a deployment is the chain's estimate, read from
    /// `eth_estimateGas`, with 30% added.
    function test_theChainsEstimateIsReadAndGivenAMargin() public view {
        assertEq(script.quantity(hex"5208"), 21000);
        assertEq(script.quantity(hex"0235592d"), 37050669);
        assertEq(script.quantity(hex"00000000000000ff"), 255);
        // empty, or wider than any gas figure: no estimate
        assertEq(script.quantity(""), 0);
        assertEq(script.quantity(hex"010000000000000000"), 0);
        assertEq(script.withMargin(37058759), 48176386);
        assertEq(script.withMargin(0), 0);
    }

    /// @dev Without an RPC to ask (a test, or a script run without one),
    /// there is no estimate and forge sizes the transaction as before.
    function test_noRpcMeansNoEstimate() public {
        assertEq(script.chainGas(address(this), hex"00"), 0);
    }

    /// @dev The estimates are asked before anything is sent, and
    /// `AgentPolicy`'s constructor refuses a part without code: the request
    /// carries the code of what the run deployed before it, and that is all
    /// the deployment lacks on the chain as it is.
    function test_theEstimateIsAskedWithWhatTheRunDeployedBefore() public {
        DeployInSteps steps = new DeployInSteps();
        address nonceAssert = deployed("SafeNonceAssert");
        address create2 = 0x4e59b44847b379578588920cA78FbF26c0B4956C;
        // nothing deployed before it: the call alone
        assertEq(
            steps.estimateRequest(address(this), hex"0102"),
            string.concat(
                '[{"from":"',
                vm.toString(address(this)),
                '","to":"0x4e59b44847b379578588920cA78FbF26c0B4956C","data":"0x0102"}]'
            )
        );

        uint256 chain = vm.snapshotState();
        address install = steps.deploy("PolicyInstall", type(PolicyInstall).creationCode);
        address views = steps.deploy("PolicyViews", type(PolicyViews).creationCode);
        address records = steps.deploy("PolicyRecords", type(PolicyRecords).creationCode);
        bytes memory data = abi.encodePacked(bytes32(0), steps.policyCreationCode(nonceAssert, install, views, records));
        string memory request = steps.estimateRequest(address(this), data);

        // the chain as the node has it, before the broadcast: refused, as every node answered
        vm.revertToState(chain);
        assertEq(install.code.length, 0);
        (bool ok,) = create2.call(data);
        assertFalse(ok);

        // with what the request carries, and nothing else, it goes through
        assertEq(vm.parseJsonBytes(request, "$[0].data"), data);
        assertEq(vm.parseJsonString(request, "$[1]"), "latest");
        string[] memory placed = vm.parseJsonKeys(request, "$[2]");
        assertEq(placed.length, 3);
        for (uint256 i; i < placed.length; i++) {
            vm.etch(
                vm.parseAddress(placed[i]), vm.parseJsonBytes(request, string.concat("$[2]['", placed[i], "'].code"))
            );
        }
        bytes memory ret;
        (ok, ret) = create2.call(data);
        assertTrue(ok);
        assertEq(IAgentPolicy(address(bytes20(ret))).RECORDS(), records);
    }

    /// @dev A broadcast goes only with the chain's own figure: without it the
    /// deployment is refused, by name; a run that only simulates goes on and
    /// lets forge size it, as before.
    function test_aBroadcastWithoutTheChainsEstimateIsRefused() public {
        assertEq(script.gasLimitFor("AgentPolicy", 65326718, true), 65326718);
        assertEq(script.gasLimitFor("AgentPolicy", 65326718, false), 65326718);
        assertEq(script.gasLimitFor("AgentPolicy", 0, false), 0);
        vm.expectRevert(
            bytes(
                "AgentPolicy: the chain gave no gas estimate, and forge's own figure can run out on a chain that prices state creation higher; send through an RPC that answers eth_estimateGas for this deployment (docs/REDEPLOY.md)"
            )
        );
        script.gasLimitFor("AgentPolicy", 0, true);
    }

    /// @dev Issue #316: the marks of withdrawn modules are carried into the
    /// file a redeploy writes, each under its address with its reason, and
    /// go into that file as an object, not as a string. A file without marks
    /// gets no `withdrawn` key.
    function test_theWithdrawnMarksAreCarriedIntoTheNewFile() public {
        string memory first = "0x4000000000000000000000000000000000000004";
        string memory second = "0x6E0000000000000000000000000000000000006E";
        string memory recorded = string.concat(
            '{"chainId": 84532, "agentPolicy": "',
            first,
            '", "agentPolicyV1": "',
            second,
            '", "withdrawn": {"',
            second,
            '": "a budget can be passed (finding 7)", "',
            first,
            '": "the reason of the other"}}'
        );
        string memory marks = script.withdrawnOf(recorded);
        assertEq(vm.parseJsonString(marks, string.concat("['", second, "']")), "a budget can be passed (finding 7)");
        assertEq(vm.parseJsonString(marks, string.concat("['", first, "']")), "the reason of the other");
        assertEq(vm.parseJsonKeys(marks, "$").length, 2);

        // as `run` writes it: under `withdrawn`, beside the contracts' keys
        script.keepWithdrawn("written", recorded);
        string memory written =
            vm.serializeAddress("written", "agentPolicy", address(0x4000000000000000000000000000000000000004));
        assertEq(
            vm.parseJsonString(written, string.concat(".withdrawn['", second, "']")),
            "a budget can be passed (finding 7)"
        );
        assertEq(vm.parseJsonKeys(written, ".withdrawn").length, 2);
        // and a script that reads the written file again finds the same marks
        assertEq(vm.parseJsonKeys(script.withdrawnOf(written), "$").length, 2);

        // a file without marks: none are read, and the file written gets no such key
        string memory plain = '{"chainId": 84532, "agentPolicy": "0x4000000000000000000000000000000000000004"}';
        assertEq(script.withdrawnOf(""), "");
        assertEq(script.withdrawnOf(plain), "");
        script.keepWithdrawn("unmarked", plain);
        script.keepWithdrawn("unmarked", "");
        assertFalse(vm.keyExistsJson(vm.serializeUint("unmarked", "chainId", 84532), ".withdrawn"));
        // the key is neither a versioned name nor a decoder of rules: nothing else carries or renames it
        (bool versioned,,) = script.versionOf("withdrawn");
        assertFalse(versioned);
        assertFalse(script.isRulesKey("withdrawn"));
    }

    /// @dev Against the file as it stands for Base Sepolia.
    function test_theRecordedFileGivesTheExpectedNames() public view {
        string[] memory keys = vm.parseJsonKeys(vm.readFile("deployments/84532.json"), "$");
        assertEq(script.nextVersionKey(keys, "agentPolicy"), "agentPolicyV21");
        assertEq(script.nextVersionKey(keys, "safeShapes"), "safeShapesV2");
        assertEq(script.nextVersionKey(keys, "p256Signer"), "p256SignerV5");
        assertEq(script.nextVersionKey(keys, "demoCounter"), "demoCounterV3");
        assertEq(script.nextVersionKey(keys, "cowSwapDecoder"), "cowSwapDecoderV3");
    }
}
