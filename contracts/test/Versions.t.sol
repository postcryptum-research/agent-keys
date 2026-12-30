// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {Test} from "forge-std/Test.sol";
import {deployPolicy} from "./PolicyParts.sol";
import {SafeShapes} from "../src/judges/SafeShapes.sol";
import {PolicyInstall} from "../src/policy/PolicyInstall.sol";
import {P256Validator} from "../src/P256Validator.sol";
import {P256RecoveryValidator} from "../src/P256RecoveryValidator.sol";
import {TimelockedP256RecoveryValidator} from "../src/TimelockedP256RecoveryValidator.sol";
import {P256Signer} from "../src/P256Signer.sol";
import {SafeNonceAssert} from "../src/SafeNonceAssert.sol";
import {WhitelistPaymaster} from "../src/WhitelistPaymaster.sol";
import {CowSwapDecoder} from "../src/venues/CowSwapDecoder.sol";
import {OneInchLimitOrderDecoder} from "../src/venues/OneInchLimitOrderDecoder.sol";
import {RouterStandIn} from "./OneInchLimitOrderDecoder.t.sol";
import {SwapRouter02Decoder} from "../src/venues/SwapRouter02Decoder.sol";
import {CallRulesDecoder} from "../src/venues/CallRulesDecoder.sol";
import {SeaportBidDecoder} from "../src/venues/SeaportBidDecoder.sol";
import {JobEscrowDecoder} from "../src/venues/JobEscrowDecoder.sol";
import {JobEscrowStandIn} from "./JobEscrow.t.sol";
import {X402ChannelDecoder} from "../src/venues/X402ChannelDecoder.sol";
import {VoucherValidator} from "../src/VoucherValidator.sol";
import {ChannelEscrowStandIn, CollectorStandIn, ReceivingToken} from "./X402Channel.t.sol";
import {MockToken} from "./AgentPermission.t.sol";
import {SeaportStandIn, ConduitStandIn} from "./SeaportTrading.t.sol";
import {DemoCounter} from "../src/demo/DemoCounter.sol";
import {Logger} from "../src/demo/Logger.sol";
import {IEntryPoint as IAAEntryPoint} from "account-abstraction/interfaces/IEntryPoint.sol";
import {EntryPointLib} from "kernel/test/base/erc4337Util.sol";
import {deployed} from "./Deployed.sol";

/// @dev Stands in for CoW's settlement: the decoder reads these two in its constructor.
contract SettlementForVersion {
    bytes32 public domainSeparator = keccak256("a domain");
    address public vaultRelayer = address(0xBEEF);
}

/// @dev Every deployable contract answers `VERSION()` with its version, so that
/// an instance on chain says which code it is. Every contract stays at 0.1.0
/// until the first audited release; from then on a change to a contract's
/// bytecode raises its version (CLAUDE.md, rule 9), and that contract's line
/// here then names its own.
contract VersionsTest is Test {
    string internal constant FIRST = "0.1.0";

    function test_everyDeployableContractCarriesItsVersion() public {
        // Contracts without constructor arguments
        assertEq(P256Validator(deployed("P256Validator")).VERSION(), FIRST, "P256Validator");
        assertEq(P256RecoveryValidator(deployed("P256RecoveryValidator")).VERSION(), FIRST, "P256RecoveryValidator");
        assertEq(P256Signer(deployed("P256Signer")).VERSION(), FIRST, "P256Signer");
        assertEq(SafeNonceAssert(deployed("SafeNonceAssert")).VERSION(), FIRST, "SafeNonceAssert");
        assertEq(DemoCounter(payable(deployed("DemoCounter"))).VERSION(), FIRST, "DemoCounter");
        assertEq(
            Logger(deployed("Logger", abi.encode(address(this), address(this), bytes32(0), bytes32(0)))).VERSION(),
            FIRST,
            "Logger"
        );
        // Contracts with constructor arguments, given stand-ins
        // the least delay an instance is deployed with is no part of its version
        assertEq(
            TimelockedP256RecoveryValidator(deployed("TimelockedP256RecoveryValidator", abi.encode(false))).VERSION(),
            FIRST,
            "TimelockedP256RecoveryValidator"
        );
        assertEq(
            TimelockedP256RecoveryValidator(deployed("TimelockedP256RecoveryValidator", abi.encode(true))).VERSION(),
            FIRST,
            "TimelockedP256RecoveryValidator"
        );
        assertEq(deployPolicy(deployed("SafeNonceAssert")).VERSION(), FIRST, "AgentPolicy");
        assertEq(SafeShapes(deployed("SafeShapes")).VERSION(), FIRST, "SafeShapes");
        assertEq(PolicyInstall(deployed("PolicyInstall")).VERSION(), FIRST, "PolicyInstall");
        assertEq(
            CowSwapDecoder(deployed("CowSwapDecoder", abi.encode(address(new SettlementForVersion())))).VERSION(),
            FIRST,
            "CowSwapDecoder"
        );
        assertEq(
            OneInchLimitOrderDecoder(deployed("OneInchLimitOrderDecoder", abi.encode(address(new RouterStandIn()))))
                .VERSION(),
            FIRST,
            "OneInchLimitOrderDecoder"
        );
        // any contract stands in for the swap router: the decoder asks only for code there
        assertEq(
            SwapRouter02Decoder(deployed("SwapRouter02Decoder", abi.encode(address(new RouterStandIn())))).VERSION(),
            FIRST,
            "SwapRouter02Decoder"
        );
        // any contract stands in for the venue and its spender: the decoder asks only for code there
        address standIn = address(new RouterStandIn());
        assertEq(
            CallRulesDecoder(deployed("CallRulesDecoder", abi.encode(standIn, standIn))).VERSION(),
            FIRST,
            "CallRulesDecoder"
        );
        // a Seaport that hashes an order as the decoder does, through Seaport itself (the key of zero)
        address seaport = address(new SeaportStandIn(bytes32(uint256(1)), new ConduitStandIn()));
        assertEq(
            SeaportBidDecoder(deployed("SeaportBidDecoder", abi.encode(seaport, bytes32(0)))).VERSION(),
            FIRST,
            "SeaportBidDecoder"
        );
        address escrow = address(new JobEscrowStandIn(new MockToken()));
        assertEq(
            JobEscrowDecoder(deployed("JobEscrowDecoder", abi.encode(escrow))).VERSION(), FIRST, "JobEscrowDecoder"
        );
        address channels = address(new ChannelEscrowStandIn("x402 Batch Settlement"));
        bytes memory args = abi.encode(channels, new CollectorStandIn(channels), new ReceivingToken());
        assertEq(X402ChannelDecoder(deployed("X402ChannelDecoder", args)).VERSION(), FIRST, "X402ChannelDecoder");
        // any contracts stand in for the policy and the signer: the validator asks only for code there
        assertEq(
            VoucherValidator(deployed("VoucherValidator", abi.encode(standIn, standIn))).VERSION(),
            FIRST,
            "VoucherValidator"
        );
        IAAEntryPoint entryPoint = IAAEntryPoint(EntryPointLib.deploy());
        assertEq(
            WhitelistPaymaster(deployed("WhitelistPaymaster", abi.encode(entryPoint, address(this)))).VERSION(),
            FIRST,
            "WhitelistPaymaster"
        );
    }
}
