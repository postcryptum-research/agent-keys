// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {Script, console} from "forge-std/Script.sol";
import {VmSafe} from "forge-std/Vm.sol";

import {P256Validator} from "../src/P256Validator.sol";
import {P256RecoveryValidator} from "../src/P256RecoveryValidator.sol";
import {TimelockedP256RecoveryValidator} from "../src/TimelockedP256RecoveryValidator.sol";
import {P256Signer} from "../src/P256Signer.sol";
import {AgentPolicy} from "../src/AgentPolicy.sol";
import {PolicyInstall} from "../src/policy/PolicyInstall.sol";
import {PolicyRecords} from "../src/policy/PolicyRecords.sol";
import {PolicyViews} from "../src/policy/PolicyViews.sol";
import {SafeShapes} from "../src/judges/SafeShapes.sol";
import {SafeNonceAssert} from "../src/SafeNonceAssert.sol";
import {CowSwapDecoder} from "../src/venues/CowSwapDecoder.sol";
import {OneInchLimitOrderDecoder} from "../src/venues/OneInchLimitOrderDecoder.sol";
import {SwapRouter02Decoder} from "../src/venues/SwapRouter02Decoder.sol";
import {SeaportBidDecoder, ISeaport, IConduitController} from "../src/venues/SeaportBidDecoder.sol";
import {GatewayIntentDecoder} from "../src/venues/GatewayIntentDecoder.sol";
import {JobEscrowDecoder} from "../src/venues/JobEscrowDecoder.sol";
import {X402ChannelDecoder} from "../src/venues/X402ChannelDecoder.sol";
import {VoucherValidator} from "../src/VoucherValidator.sol";
import {WhitelistPaymaster} from "../src/WhitelistPaymaster.sol";
import {DemoCounter} from "../src/demo/DemoCounter.sol";
import {IEntryPoint} from "account-abstraction/interfaces/IEntryPoint.sol";
import {AfterItsBase} from "./AfterItsBase.sol";

/// Deploys the modules, the demo target and, where a venue runs, its
/// decoder (CoW Protocol, 1inch, Uniswap's SwapRouter02, Seaport, Circle's
/// Gateway, a job escrow, x402's payment channels) deterministically through
/// the canonical CREATE2 deployer (salt 0), so addresses match on every
/// chain. Kernel v3.3 itself is ZeroDev's canonical deployment. Re-running
/// is a no-op for anything already deployed.
///
///   forge script script/Deploy.s.sol --rpc-url base_sepolia --broadcast \
///       --private-key "$(cat ../../gas-wallet.key)"
///
/// With `REDEPLOY=true` in the environment, every contract is deployed from
/// this build even where an address is recorded (house rule 9: before the
/// first audited release a fix is carried by a redeploy). A recorded address
/// that is replaced stays in the file under the next versioned name
/// (`agentPolicy` -> `agentPolicyV9`): live accounts keep pointing there until
/// the owner moves them. docs/REDEPLOY.md lists what follows a redeploy.
///
/// Writes deployments/<chainid>.json, which the Rust side reads.
contract Deploy is Script {
    uint256 internal constant SALT = 0;

    // The canonical CREATE2 deployer: its calldata is the salt (32 bytes)
    // followed by the creation code, and it returns the 20-byte address.
    address internal constant CREATE2_DEPLOYER = 0x4e59b44847b379578588920cA78FbF26c0B4956C;

    // ERC-4337 EntryPoint v0.7 and ZeroDev Kernel v3.3 (same on every chain).
    address internal constant ENTRY_POINT = 0x0000000071727De22E5E9d8BAf0edAc6f37da032;
    address internal constant KERNEL = 0xd6CEDDe84be40893d153Be9d467CD6aD37875b28;
    address internal constant KERNEL_FACTORY = 0x2577507b78c2008Ff367261CB6285d44ba5eF2E9;
    // ZeroDev's FactoryStaker: staked at the EntryPoint, it creates accounts
    // through Kernel's factory, so that an account's first operation names a
    // staked factory (ERC-7562 STO-022, issue #102). Recorded where it has code.
    address internal constant KERNEL_FACTORY_STAKER = 0xd703aaE79538628d27099B8c4f621bE4CCd142d5;
    // Where ZeroDev's holds no stake (Arc testnet, BNB Smart Chain testnet),
    // only its owner can stake it. This project's instance of the same
    // source, deployed and staked by DeployFactoryStaker.s.sol from the gas
    // wallet, which owns it: the same address on each chain, as its creation
    // code ends with that owner. On Arc testnet since 2026-12-17
    // (docs/DEPLOYMENTS.md).
    address internal constant OWN_FACTORY_STAKER = 0x59BFDaFF5Ee421a89a03fc2Ffa8A227c47f54710;

    // CoW Protocol's settlement (GPv2Settlement), the same address on every
    // chain CoW runs on. The decoder is deployed only where it has code.
    address internal constant COW_SETTLEMENT = 0x9008D19f58AAbD9eD0D60971565AA8510560ab41;

    // 1inch's router (AggregationRouterV6, which carries Limit Order Protocol
    // v4), the same address on every chain it is on. The decoder is deployed
    // only where it has code, and its constructor reverts unless that code
    // hashes an order as the decoder does.
    address internal constant ONE_INCH_ROUTER = 0x111111125421cA6dc452d289314280a0f8842A65;

    // Seaport 1.6, the same address on every chain it is on, and the key of
    // the conduit OpenSea's orders move their tokens through. The decoder is
    // deployed only where Seaport has code and its conduit controller knows
    // that key; its constructor reverts unless Seaport hashes an order as
    // the decoder does.
    address internal constant SEAPORT = 0x0000000000000068F116a894984e2DB1123eB395;
    bytes32 internal constant SEAPORT_CONDUIT_KEY = 0x0000007b02230091a7ed01230072f7006a004d60a8d4e71d599b8104250f0000;

    /// @dev Whether Seaport and the conduit of `SEAPORT_CONDUIT_KEY` are on this chain.
    /// @return True where a bid decoder can be deployed.
    function seaportIsHere() public view returns (bool) {
        if (SEAPORT.code.length == 0) return false;
        (,, address controller) = ISeaport(SEAPORT).information();
        if (controller.code.length == 0) return false;
        (, bool exists) = IConduitController(controller).getConduit(SEAPORT_CONDUIT_KEY);
        return exists;
    }

    /// @dev Uniswap's SwapRouter02, whose address differs from chain to chain
    /// (Uniswap's deployment pages; code of the same length and a `factory()`
    /// and a `positionManager()` at each, read on 2026-11-26; Arbitrum
    /// Sepolia's on 2026-12-19). On BNB Smart Chain testnet, where Uniswap
    /// lists none, PancakeSwap's SmartRouter: a fork of SwapRouter02 whose
    /// `exactInputSingle` takes the same struct, pays the pool from its
    /// caller, sends to the recipient with 1 and 2 meaning the caller and the
    /// router, swaps its own balance for an amount of 0 and requires the
    /// least bought, and whose every other function takes tokens from its
    /// caller or from itself only (its verified source, read on 2026-12-19).
    /// @return The router on this chain, or zero where this script names none.
    function swapRouter02() public view returns (address) {
        if (block.chainid == 1 || block.chainid == 42161) return 0x68b3465833fb72A70ecDF485E0e4C7bD8665Fc45;
        if (block.chainid == 8453) return 0x2626664c2603336E57B271c5C0b26F421741e481;
        if (block.chainid == 56) return 0xB971eF87ede563556b2ED4b1C0b0019111Dd85d2;
        if (block.chainid == 11155111) return 0x3bFA4769FB09eefC5a80d6E87c3B9C650f7Ae48E;
        if (block.chainid == 84532) return 0x94cC0AaC535CCDB3C01d6787D6413C739ae12bc4;
        if (block.chainid == 421614) return 0x101F443B4d1b059569D643917553c771E1b9663E;
        if (block.chainid == 97) return 0x9a489505a00cE272eAa5e07Dba6491314CaE3796;
        return address(0);
    }

    /// @dev Circle's Gateway wallet, the same address on Sepolia, Base
    /// Sepolia, Arc testnet and Arbitrum Sepolia (Circle's table of testnet
    /// contracts, and the wallet's `domain()` and `domainSeparator()` read on
    /// each, 2026-12-18; Arbitrum Sepolia's, domain 3, on 2026-12-19).
    /// Its mainnet address is another, not named here until a mainnet
    /// deployment is prepared.
    /// @return The wallet on this chain, or zero where this script names none.
    function gatewayWallet() public view returns (address) {
        if (block.chainid == 11155111 || block.chainid == 84532 || block.chainid == 5042002 || block.chainid == 421614)
        {
            return 0x0077777d7EBA4688BDeF3E311b846F25870A19B9;
        }
        return address(0);
    }

    /// @dev The ERC-8183 job escrow of Arc testnet: the proxy Arc's tutorial
    /// of the standard names (its verified implementation
    /// 0xA316fd02827242D537F84730F8a37D0BA5fd351a, `paymentToken()` the
    /// chain's USDC, read on 2026-12-27). The standard is a draft and has no
    /// address of its own: another chain's escrow is read before it is named.
    /// @return The escrow on this chain, or zero where this script names none.
    function jobEscrow() public view returns (address) {
        if (block.chainid == 5042002) return 0x0747EEf0706327138c69792bF28Cd525089e4583;
        return address(0);
    }

    // x402's escrow of payment channels (`x402BatchSettlement`) and its
    // collector of ERC-3009 deposits, the same addresses on the five test
    // networks (code read on 2026-12-28). The decoder is deployed only where
    // both have code, and its constructor reverts unless the escrow names a
    // channel and hashes a voucher as the decoder does.
    address internal constant X402_ESCROW = 0x4020074e9dF2ce1deE5A9C1b5c3f541D02a10003;
    address internal constant X402_COLLECTOR = 0x4020806089470a89826cB9fB1f4059150b550004;

    /// @dev Circle's USDC, which channels are paid in: a decoder is built for
    /// one token, and it has to take an ERC-3009 authorization signed by a
    /// contract (`receiveWithAuthorization` with the signature as bytes; asked
    /// on each of the four, 2026-12-28). Circle has none on BNB Smart Chain testnet.
    /// @return USDC on this chain, or zero where this script names none.
    function channelToken() public view returns (address) {
        if (block.chainid == 84532) return 0x036CbD53842c5426634e7929541eC2318f3dCF7e;
        if (block.chainid == 11155111) return 0x1c7D4B196Cb0C7B01d743Fbc6116a902379C7238;
        if (block.chainid == 421614) return 0x75faf114eafb1BDbe2F0316DF893fd58CE46AA4d;
        if (block.chainid == 5042002) return 0x3600000000000000000000000000000000000000;
        return address(0);
    }

    /// @dev Whether x402's payment channels can be paid into on this chain.
    /// @return True where the escrow, its collector and the token have code.
    function channelsAreHere() public view returns (bool) {
        return X402_ESCROW.code.length > 0 && X402_COLLECTOR.code.length > 0 && channelToken().code.length > 0;
    }

    /// @dev Whether nothing of value is on this chain: the test networks this
    /// project deploys to and the local one. There a recovery is rehearsed,
    /// and the validator with a delay is deployed taking a delay from ten
    /// minutes (#588). A chain not named here is not one, and gets one day.
    /// @return True on a test network.
    function isTestNetwork() public view returns (bool) {
        uint256 id = block.chainid;
        return id == 84532 || id == 11155111 || id == 5042002 || id == 97 || id == 421614 || id == 31337;
    }

    /// @dev The creation code of the recovery validator with a delay, as `run`
    /// deploys it on this chain. The least delay is the instance's own, fixed
    /// by the argument: ten minutes on a test network, where a recovery is
    /// rehearsed, and one day on every other chain (#588).
    function timelockedRecoveryCode() public view returns (bytes memory) {
        return abi.encodePacked(type(TimelockedP256RecoveryValidator).creationCode, abi.encode(isTestNetwork()));
    }

    /// @dev The staker an account's first operation names on this chain.
    /// @return This project's staked instance on Arc testnet and BNB Smart
    /// Chain testnet, ZeroDev's elsewhere.
    function kernelFactoryStaker() public view returns (address) {
        return block.chainid == 5042002 || block.chainid == 97 ? OWN_FACTORY_STAKER : KERNEL_FACTORY_STAKER;
    }

    // The compiler settings this script is built with, as foundry.toml sets
    // them, recorded in the deployments file so that the code of an instance
    // can be rebuilt and compared (issue #123). `DeploymentsRecord.t.sol`
    // holds them equal to foundry.toml and to the recorded files.
    string public constant SOLC = "0.8.38";
    string public constant EVM_VERSION = "cancun";
    bool public constant VIA_IR = true;

    /// @dev Whether this script, and with it every contract it carries, was compiled through
    /// solc's IR. forge may run it with the code of the tests' build, which is not: after
    /// `forge test`, with nothing changed since the last run of the script.
    /// @return True through the IR, false from the direct pipeline.
    function compiledThroughIR() public returns (bool) {
        return new AfterItsBase().seen();
    }

    /// @dev A deployment is of the code the tests and the proofs ran, or it is none.
    modifier ofTheDeployedCode() {
        require(compiledThroughIR() == VIA_IR, "not the code that is deployed: run `forge clean` and this again");
        _;
    }

    function run() external ofTheDeployedCode {
        require(ENTRY_POINT.code.length > 0, "EntryPoint v0.7 missing on this chain");
        require(KERNEL_FACTORY.code.length > 0, "Kernel v3.3 factory missing on this chain");

        // Addresses already recorded for this chain win over recomputed
        // CREATE2 addresses: any change to compiler settings changes the
        // creation code, and a redeploy would silently fork the deployment
        // that live accounts reference.
        string memory path = string.concat("deployments/", vm.toString(block.chainid), ".json");
        string memory recorded = vm.exists(path) ? vm.readFile(path) : "";
        redeploy = vm.envOr("REDEPLOY", false);

        vm.startBroadcast();
        address validator = _reuseOrDeploy(recorded, "p256Validator", "P256Validator", type(P256Validator).creationCode);
        address recoveryValidator = _reuseOrDeploy(
            recorded, "p256RecoveryValidator", "P256RecoveryValidator", type(P256RecoveryValidator).creationCode
        );
        timelockedRecovery = _reuseOrDeploy(
            recorded, "timelockedP256RecoveryValidator", "TimelockedP256RecoveryValidator", timelockedRecoveryCode()
        );
        address signer = _reuseOrDeploy(recorded, "p256Signer", "P256Signer", type(P256Signer).creationCode);
        address nonceAssert =
            _reuseOrDeploy(recorded, "safeNonceAssert", "SafeNonceAssert", type(SafeNonceAssert).creationCode);
        safeShapes = _reuseOrDeploy(recorded, "safeShapes", "SafeShapes", type(SafeShapes).creationCode);
        // The policy and its three fixed parts (#251): a recorded policy is kept,
        // with the parts it names; a new one comes after its parts
        address policy = _recorded(recorded, "agentPolicy");
        if (policy == address(0)) {
            (policyInstall, policyViews, policyRecords, policy) = deployPolicyAndParts(nonceAssert);
        } else {
            (policyInstall, policyViews, policyRecords) = (installOf(policy), viewsOf(policy), recordsOf(policy));
        }
        address counter = _reuseOrDeploy(recorded, "demoCounter", "DemoCounter", type(DemoCounter).creationCode);
        // The paymaster is owned by whoever runs this script (the sponsor);
        // its address therefore depends on the sponsor, unlike the modules.
        address sponsor = msg.sender;
        address paymaster = _reuseOrDeploy(
            recorded,
            "whitelistPaymaster",
            "WhitelistPaymaster",
            abi.encodePacked(type(WhitelistPaymaster).creationCode, abi.encode(IEntryPoint(ENTRY_POINT), sponsor))
        );
        // The decoder reads the settlement's domain separator and spender when
        // it is created, so on each chain it is that chain's venue and no other.
        // The venues' decoders, CoW Swap's, 1inch's, the swap router's, Seaport's, Gateway's, the job escrow's and the payment channels': zero where the venue is not on this chain
        address[7] memory decoders;
        if (COW_SETTLEMENT.code.length > 0) {
            decoders[0] = _reuseOrDeploy(
                recorded,
                "cowSwapDecoder",
                "CowSwapDecoder",
                abi.encodePacked(type(CowSwapDecoder).creationCode, abi.encode(COW_SETTLEMENT))
            );
        }
        // The decoder reads the router's EIP-712 domain when it is created, so
        // on each chain it is that chain's router and no other.
        if (ONE_INCH_ROUTER.code.length > 0) {
            decoders[1] = _reuseOrDeploy(
                recorded,
                "oneInchLimitOrderDecoder",
                "OneInchLimitOrderDecoder",
                abi.encodePacked(type(OneInchLimitOrderDecoder).creationCode, abi.encode(ONE_INCH_ROUTER))
            );
        }
        // A swap at Uniswap's SwapRouter02: the router is the decoder's venue, so
        // on each chain it is that chain's router and no other.
        if (swapRouter02().code.length > 0) {
            decoders[2] = _reuseOrDeploy(
                recorded,
                "swapRouter02Decoder",
                "SwapRouter02Decoder",
                abi.encodePacked(type(SwapRouter02Decoder).creationCode, abi.encode(swapRouter02()))
            );
        }
        // A bid at Seaport, through the conduit of `SEAPORT_CONDUIT_KEY`: the
        // decoder reads Seaport's domain separator and the conduit when it is
        // created, so on each chain it is that chain's.
        if (seaportIsHere()) {
            decoders[3] = _reuseOrDeploy(
                recorded,
                "seaportBidDecoder",
                "SeaportBidDecoder",
                abi.encodePacked(type(SeaportBidDecoder).creationCode, abi.encode(SEAPORT, SEAPORT_CONDUIT_KEY))
            );
        }
        // A transfer intent at Circle's Gateway: the decoder reads the wallet's
        // domain when it is created, so on each chain it is that chain's, and
        // its constructor reverts unless the wallet signs in Gateway's domain.
        if (gatewayWallet().code.length > 0) {
            decoders[4] = _reuseOrDeploy(
                recorded,
                "gatewayIntentDecoder",
                "GatewayIntentDecoder",
                abi.encodePacked(type(GatewayIntentDecoder).creationCode, abi.encode(gatewayWallet()))
            );
        }
        // A job paid through an ERC-8183 escrow: the decoder reads the escrow's
        // token when it is created, so on each chain it is that chain's.
        if (jobEscrow().code.length > 0) {
            decoders[5] = _reuseOrDeploy(
                recorded,
                "jobEscrowDecoder",
                "JobEscrowDecoder",
                abi.encodePacked(type(JobEscrowDecoder).creationCode, abi.encode(jobEscrow()))
            );
        }
        // x402's payment channels (#673): the decoder of a deposit, and the
        // validator that vouches for the agent's vouchers, which holds this
        // policy and this signer and so is another one after either changes.
        if (channelsAreHere()) {
            decoders[6] = _reuseOrDeploy(
                recorded,
                "x402ChannelDecoder",
                "X402ChannelDecoder",
                abi.encodePacked(
                    type(X402ChannelDecoder).creationCode, abi.encode(X402_ESCROW, X402_COLLECTOR, channelToken())
                )
            );
            voucherValidator = _reuseOrDeploy(
                recorded,
                "voucherValidator",
                "VoucherValidator",
                abi.encodePacked(type(VoucherValidator).creationCode, abi.encode(policy, signer))
            );
        }
        vm.stopBroadcast();

        string memory json = "deployment";
        // Every versioned key already recorded, then each address this run replaced
        _keepSuperseded(json, recorded);
        // The marks of withdrawn modules: each stays with its instance, whatever key that has now
        keepWithdrawn(json, recorded);
        _supersede(json, recorded, "p256Validator", validator);
        _supersede(json, recorded, "p256RecoveryValidator", recoveryValidator);
        _supersede(json, recorded, "timelockedP256RecoveryValidator", timelockedRecovery);
        _supersede(json, recorded, "p256Signer", signer);
        _supersede(json, recorded, "safeNonceAssert", nonceAssert);
        _supersede(json, recorded, "safeShapes", safeShapes);
        _supersede(json, recorded, "agentPolicy", policy);
        // the policy's fixed parts (#251): a recorded policy from before the
        // division has none, one from before its views part only its install,
        // one from before its records part no records
        if (policyInstall != address(0)) _supersede(json, recorded, "policyInstall", policyInstall);
        if (policyViews != address(0)) _supersede(json, recorded, "policyViews", policyViews);
        if (policyRecords != address(0)) _supersede(json, recorded, "policyRecords", policyRecords);
        _supersede(json, recorded, "whitelistPaymaster", paymaster);
        _supersede(json, recorded, "demoCounter", counter);
        if (decoders[0] != address(0)) _supersede(json, recorded, "cowSwapDecoder", decoders[0]);
        if (decoders[1] != address(0)) _supersede(json, recorded, "oneInchLimitOrderDecoder", decoders[1]);
        if (decoders[2] != address(0)) _supersede(json, recorded, "swapRouter02Decoder", decoders[2]);
        if (decoders[3] != address(0)) _supersede(json, recorded, "seaportBidDecoder", decoders[3]);
        if (decoders[4] != address(0)) _supersede(json, recorded, "gatewayIntentDecoder", decoders[4]);
        if (decoders[5] != address(0)) _supersede(json, recorded, "jobEscrowDecoder", decoders[5]);
        if (decoders[6] != address(0)) {
            _supersede(json, recorded, "x402ChannelDecoder", decoders[6]);
            _supersede(json, recorded, "voucherValidator", voucherValidator);
        }
        vm.serializeUint(json, "chainId", block.chainid);
        vm.serializeString(json, "solc", SOLC);
        vm.serializeString(json, "evmVersion", EVM_VERSION);
        vm.serializeBool(json, "viaIR", VIA_IR);
        vm.serializeAddress(json, "entryPoint", ENTRY_POINT);
        vm.serializeAddress(json, "kernel", KERNEL);
        vm.serializeAddress(json, "kernelFactory", KERNEL_FACTORY);
        if (kernelFactoryStaker().code.length > 0) {
            // a staker the file recorded before is kept as `kernelFactoryStakerV<n>`
            _supersede(json, recorded, "kernelFactoryStaker", kernelFactoryStaker());
            vm.serializeAddress(json, "kernelFactoryStaker", kernelFactoryStaker());
        }
        vm.serializeAddress(json, "p256Validator", validator);
        vm.serializeAddress(json, "p256RecoveryValidator", recoveryValidator);
        vm.serializeAddress(json, "timelockedP256RecoveryValidator", timelockedRecovery);
        // beside the address, the least delay that instance holds, in seconds, as the instance answers it
        vm.serializeUint(
            json,
            "timelockedP256RecoveryValidatorMinDelay",
            TimelockedP256RecoveryValidator(timelockedRecovery).MIN_DELAY()
        );
        vm.serializeAddress(json, "p256Signer", signer);
        vm.serializeAddress(json, "agentPolicy", policy);
        if (policyInstall != address(0)) vm.serializeAddress(json, "policyInstall", policyInstall);
        if (policyViews != address(0)) vm.serializeAddress(json, "policyViews", policyViews);
        if (policyRecords != address(0)) vm.serializeAddress(json, "policyRecords", policyRecords);
        vm.serializeAddress(json, "safeNonceAssert", nonceAssert);
        vm.serializeAddress(json, "safeShapes", safeShapes);
        vm.serializeAddress(json, "whitelistPaymaster", paymaster);
        vm.serializeAddress(json, "paymasterOwner", sponsor);
        if (decoders[0] != address(0)) vm.serializeAddress(json, "cowSwapDecoder", decoders[0]);
        if (decoders[1] != address(0)) vm.serializeAddress(json, "oneInchLimitOrderDecoder", decoders[1]);
        if (decoders[2] != address(0)) vm.serializeAddress(json, "swapRouter02Decoder", decoders[2]);
        if (decoders[3] != address(0)) vm.serializeAddress(json, "seaportBidDecoder", decoders[3]);
        if (decoders[4] != address(0)) vm.serializeAddress(json, "gatewayIntentDecoder", decoders[4]);
        if (decoders[5] != address(0)) vm.serializeAddress(json, "jobEscrowDecoder", decoders[5]);
        if (decoders[6] != address(0)) {
            vm.serializeAddress(json, "x402ChannelDecoder", decoders[6]);
            vm.serializeAddress(json, "voucherValidator", voucherValidator);
        }
        string memory out = vm.serializeAddress(json, "demoCounter", counter);
        vm.writeJson(out, path);
        console.log("wrote", path);
    }

    /// @dev True when this run deploys from the build rather than reusing what is recorded.
    bool internal redeploy;
    /// The SafeShapes judge of this run, which a mandate pins (#251), and the
    /// policy's three fixed parts. Fields and not locals: `run` has no stack slot left.
    address internal safeShapes;
    address internal policyInstall;
    address internal policyViews;
    address internal policyRecords;
    /// The recovery validator with a delay of this run, a field for the same reason
    address internal timelockedRecovery;
    /// The voucher validator of this run (#673), a field for the same reason
    address internal voucherValidator;

    /// @dev The policy and its fixed parts, deployed in the order the policy
    /// needs: `PolicyInstall`, then `PolicyViews`, then `PolicyRecords`, each
    /// by CREATE2, then `AgentPolicy`, whose constructor holds each part to
    /// the code hash this build gives it (`policyCreationCode`). A part
    /// already at its address is that build's code, which the address
    /// commits to.
    /// @param nonceAssert The SafeNonceAssert the policy pairs Safe transactions with.
    /// @return install The `PolicyInstall`.
    /// @return views The `PolicyViews`.
    /// @return records The `PolicyRecords`.
    /// @return policy The `AgentPolicy`.
    function deployPolicyAndParts(address nonceAssert)
        public
        returns (address install, address views, address records, address policy)
    {
        install = _deploy("PolicyInstall", type(PolicyInstall).creationCode);
        views = _deploy("PolicyViews", type(PolicyViews).creationCode);
        records = _deploy("PolicyRecords", type(PolicyRecords).creationCode);
        policy = _deploy("AgentPolicy", policyCreationCode(nonceAssert, install, views, records));
    }

    /// @dev `AgentPolicy`'s creation code with its arguments: each part with
    /// the code hash of this build's runtime code for it, which the
    /// constructor holds the part to.
    /// @param nonceAssert The SafeNonceAssert.
    /// @param install The `PolicyInstall`.
    /// @param views The `PolicyViews`.
    /// @param records The `PolicyRecords`.
    /// @return The creation code.
    function policyCreationCode(address nonceAssert, address install, address views, address records)
        public
        pure
        returns (bytes memory)
    {
        return abi.encodePacked(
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
        );
    }

    /// @dev The install code of a policy (#251), or zero for a policy from
    /// before the division, which has none.
    /// @param policy The AgentPolicy.
    /// @return The policy's `INSTALL`, or zero.
    function installOf(address policy) public view returns (address) {
        return _partOf(policy, "INSTALL()");
    }

    /// @dev The view code of a policy, or zero for a policy from before its
    /// views were divided out, which has none.
    /// @param policy The AgentPolicy.
    /// @return The policy's `VIEWS`, or zero.
    function viewsOf(address policy) public view returns (address) {
        return _partOf(policy, "VIEWS()");
    }

    /// @dev The records code of a policy, or zero for a policy from before its
    /// records were divided out, which has none.
    /// @param policy The AgentPolicy.
    /// @return The policy's `RECORDS`, or zero.
    function recordsOf(address policy) public view returns (address) {
        return _partOf(policy, "RECORDS()");
    }

    /// @dev A part a policy names by one of its immutables' getters, or zero.
    /// @param policy The AgentPolicy.
    /// @param getter The getter's signature.
    /// @return The part, or zero.
    function _partOf(address policy, string memory getter) internal view returns (address) {
        // a low-level call: one to an address without code reverts past a `try`
        (bool ok, bytes memory answer) = policy.staticcall(abi.encodeWithSignature(getter));
        if (!ok || answer.length != 32) return address(0);
        return abi.decode(answer, (address));
    }

    /// @dev Keeps every superseded version the file records (`<name>V<n>`):
    /// live permissions and accounts installed with them keep pointing there
    /// until the owner moves them. And every decoder of rules (`callRules…`):
    /// there is one a contract, deployed by `DeployCallRules.s.sol` and
    /// recorded under a key of its own, which this script does not deploy.
    /// @param json The serialization key of the file being written.
    /// @param recorded The file as it was, or "".
    function _keepSuperseded(string memory json, string memory recorded) internal {
        if (bytes(recorded).length == 0) return;
        string[] memory keys = vm.parseJsonKeys(recorded, "$");
        for (uint256 i; i < keys.length; i++) {
            (bool versioned,,) = versionOf(keys[i]);
            if (versioned || isRulesKey(keys[i])) {
                vm.serializeAddress(json, keys[i], vm.parseJsonAddress(recorded, string.concat(".", keys[i])));
            }
        }
    }

    /// @dev The marks of withdrawn modules the file records (issue #316):
    /// `"withdrawn": {"<address>": "<reason>"}`. A mark is keyed by the
    /// module's address, so it stays with the instance when a redeploy moves
    /// that instance's key from `<name>` to `<name>V<n>`. The CLI and the
    /// phone read the marks; this script only carries them into the file it
    /// writes.
    /// @param recorded The file as it was, or "".
    /// @return marks The `withdrawn` object as JSON text, or "" when the file
    /// has none.
    function withdrawnOf(string memory recorded) public returns (string memory marks) {
        if (bytes(recorded).length == 0 || !vm.keyExistsJson(recorded, ".withdrawn")) return "";
        string[] memory modules = vm.parseJsonKeys(recorded, ".withdrawn");
        for (uint256 i; i < modules.length; i++) {
            // by bracket, which names a key whatever its characters
            string memory reason = vm.parseJsonString(recorded, string.concat(".withdrawn['", modules[i], "']"));
            marks = vm.serializeString("withdrawnMarks", modules[i], reason);
        }
    }

    /// @dev Writes the recorded file's `withdrawn` marks into the file being
    /// written (`withdrawnOf`); nothing when it has none.
    /// @param json The serialization key of the file being written.
    /// @param recorded The file as it was, or "".
    function keepWithdrawn(string memory json, string memory recorded) public {
        string memory marks = withdrawnOf(recorded);
        if (bytes(marks).length != 0) vm.serializeString(json, "withdrawn", marks);
    }

    /// @dev When this run put `current` where the file recorded another
    /// address for `name`, the recorded one is kept as `<name>V<n>`, n one
    /// above the highest version recorded for that name.
    /// @param json The serialization key of the file being written.
    /// @param recorded The file as it was, or "".
    /// @param name The contract's key, e.g. "agentPolicy".
    /// @param current The address this run records for it.
    function _supersede(string memory json, string memory recorded, string memory name, address current) internal {
        if (bytes(recorded).length == 0 || !vm.keyExistsJson(recorded, string.concat(".", name))) return;
        address was = vm.parseJsonAddress(recorded, string.concat(".", name));
        if (was == current) return;
        string memory key = nextVersionKey(vm.parseJsonKeys(recorded, "$"), name);
        vm.serializeAddress(json, key, was);
        console.log(name, "superseded, kept as", key);
    }

    /// @dev The key a superseded `name` is kept under: `<name>V<n>`, n one
    /// above the highest version among `keys` (V1 when there is none).
    /// @param keys The file's keys.
    /// @param name The contract's key.
    /// @return The versioned key.
    function nextVersionKey(string[] memory keys, string memory name) public pure returns (string memory) {
        uint256 highest;
        for (uint256 i; i < keys.length; i++) {
            (bool versioned, string memory base, uint256 n) = versionOf(keys[i]);
            if (versioned && keccak256(bytes(base)) == keccak256(bytes(name)) && n > highest) highest = n;
        }
        return string.concat(name, "V", vm.toString(highest + 1));
    }

    /// @dev Whether `key` records a decoder of rules: `callRules` and a name
    /// after it (`callRulesAaveV3Pool`).
    /// @param key A key of the deployments file.
    /// @return True for `callRules<Name>`.
    function isRulesKey(string memory key) public pure returns (bool) {
        bytes memory k = bytes(key);
        bytes memory prefix = bytes("callRules");
        if (k.length <= prefix.length) return false;
        for (uint256 i; i < prefix.length; i++) {
            if (k[i] != prefix[i]) return false;
        }
        return true;
    }

    /// @dev Whether `key` is a superseded version, `<name>V<n>`: a name of at
    /// least one letter, then `V`, then a number without a leading zero.
    /// @param key A key of the deployments file.
    /// @return versioned True for `<name>V<n>`.
    /// @return base The name before `V<n>`.
    /// @return n The version number.
    function versionOf(string memory key) public pure returns (bool versioned, string memory base, uint256 n) {
        bytes memory k = bytes(key);
        uint256 i = k.length;
        // The digits at the end
        while (i > 0 && k[i - 1] >= "0" && k[i - 1] <= "9") i--;
        // At least one digit, no leading zero, a `V` before them and a name before that
        if (i == k.length || k[i] == "0" || i < 2 || k[i - 1] != "V") return (false, "", 0);
        for (uint256 j = i; j < k.length; j++) {
            n = n * 10 + uint8(k[j]) - 48;
        }
        bytes memory b = new bytes(i - 1);
        for (uint256 j; j + 1 < i; j++) {
            b[j] = k[j];
        }
        return (true, string(b), n);
    }

    function _reuseOrDeploy(string memory recorded, string memory key, string memory name, bytes memory creationCode)
        internal
        returns (address addr)
    {
        addr = _recorded(recorded, key);
        if (addr != address(0)) {
            console.log(name, "recorded at", addr);
            return addr;
        }
        return _deploy(name, creationCode);
    }

    /// @dev The address the file records under `key`, where it has code and
    /// this run reuses what is recorded; zero otherwise.
    /// @param recorded The file as it was, or "".
    /// @param key The contract's key.
    /// @return addr The recorded address, or zero.
    function _recorded(string memory recorded, string memory key) internal view returns (address addr) {
        string memory jsonKey = string.concat(".", key);
        // A redeploy deploys from this build; the recorded address is superseded, not reused
        if (redeploy || bytes(recorded).length == 0 || !vm.keyExistsJson(recorded, jsonKey)) return address(0);
        addr = vm.parseJsonAddress(recorded, jsonKey);
        if (addr.code.length == 0) return address(0);
    }

    /// @dev What this run has deployed so far, in its own simulation: the
    /// chain does not have it until the run is broadcast (`estimateRequest`).
    address[] internal deployedHere;

    function _deploy(string memory name, bytes memory creationCode) internal returns (address addr) {
        addr = vm.computeCreate2Address(bytes32(SALT), keccak256(creationCode));
        if (addr.code.length > 0) {
            console.log(name, "already at", addr);
            return addr;
        }
        bytes memory data = abi.encodePacked(bytes32(SALT), creationCode);
        // The gas limit is the chain's own estimate with a margin. forge sizes
        // a limit by simulating under the compiled `evm_version`, and on a
        // chain that prices state creation higher (EIP-8037, Glamsterdam:
        // Sepolia since 2026-10-06) that limit runs out while the code is
        // stored. With no RPC to ask, forge estimates as before; but a
        // broadcast without the chain's figure is refused (gasLimitFor).
        uint256 limit = gasLimitFor(name, chainGas(msg.sender, data), vm.isContext(VmSafe.ForgeContext.ScriptBroadcast));
        (bool ok, bytes memory ret) = limit == 0 ? CREATE2_DEPLOYER.call(data) : CREATE2_DEPLOYER.call{gas: limit}(data);
        require(ok && ret.length == 20 && address(bytes20(ret)) == addr, "create2 failed");
        deployedHere.push(addr);
        console.log(name, "deployed at", addr);
        if (limit != 0) console.log("  gas limit from the chain's estimate:", limit);
    }

    /// @dev The gas limit to send a deployment with: the chain's estimate.
    /// Without one (0), a run that only simulates lets forge size it, and a
    /// broadcast is refused: forge's own figure ignores the chain's price of
    /// state creation, and on Sepolia on 2026-11-28 a deployment sent with it
    /// ran out of gas (docs/REDEPLOY.md). An RPC that answers no estimate past
    /// its own cap, or a deployment that would revert, give 0 alike.
    function gasLimitFor(string memory name, uint256 estimate, bool broadcasting) public pure returns (uint256) {
        require(
            estimate != 0 || !broadcasting,
            string.concat(
                name,
                ": the chain gave no gas estimate, and forge's own figure can run out on a chain that prices state creation higher; send through an RPC that answers eth_estimateGas for this deployment (docs/REDEPLOY.md)"
            )
        );
        return estimate;
    }

    /// @dev The chain's `eth_estimateGas` for a call, 30% added (forge's own
    /// default margin); 0 when there is no RPC or it gives no estimate.
    function chainGas(address from, bytes memory data) public returns (uint256) {
        try vm.rpc("eth_estimateGas", estimateRequest(from, data)) returns (bytes memory r) {
            return withMargin(quantity(r));
        } catch {
            return 0;
        }
    }

    /// @dev What `eth_estimateGas` is asked: the call to the CREATE2 deployer,
    /// on the latest block with the code of what this run has deployed so far
    /// set at its address (a state override). The estimates are taken before
    /// anything is sent, and `AgentPolicy`'s constructor refuses a part
    /// without code, so without the override the chain answers "reverted".
    /// @param from The deployer.
    /// @param data The salt and the creation code.
    /// @return request The JSON-RPC parameters.
    function estimateRequest(address from, bytes memory data) public view returns (string memory request) {
        request = string.concat(
            '[{"from":"',
            vm.toString(from),
            '","to":"',
            vm.toString(CREATE2_DEPLOYER),
            '","data":"',
            vm.toString(data),
            '"}'
        );
        for (uint256 i; i < deployedHere.length; i++) {
            request = string.concat(
                request,
                i == 0 ? ',"latest",{"' : ',"',
                vm.toString(deployedHere[i]),
                '":{"code":"',
                vm.toString(deployedHere[i].code),
                '"}'
            );
        }
        request = string.concat(request, deployedHere.length == 0 ? "]" : "}]");
    }

    /// @dev A JSON-RPC quantity as `vm.rpc` returns it (big-endian bytes);
    /// 0 when empty or wider than 8 bytes, which no gas figure is.
    function quantity(bytes memory r) public pure returns (uint256 q) {
        if (r.length == 0 || r.length > 8) return 0;
        for (uint256 i; i < r.length; i++) {
            q = (q << 8) | uint8(r[i]);
        }
    }

    /// @dev `estimate` with 30% added, rounded down.
    function withMargin(uint256 estimate) public pure returns (uint256) {
        return estimate * 13 / 10;
    }
}
