// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {AccountSetup, Counter} from "./AccountSetup.sol";
import {SlhDsaVectors} from "./SlhDsaVectors.sol";
import {SlhDsaArcCheck} from "../src/SlhDsaArcCheck.sol";
import {HybridMigration} from "../src/HybridMigration.sol";
import {HybridValidator} from "../src/HybridValidator.sol";
import {HybridRecoveryValidator} from "../src/HybridRecoveryValidator.sol";
import {HybridSigner} from "../src/HybridSigner.sol";

import {Kernel} from "kernel/src/Kernel.sol";
import {IValidator} from "kernel/src/interfaces/IERC7579Modules.sol";
import {PackedUserOperation} from "kernel/src/interfaces/PackedUserOperation.sol";
import {PermissionId, ValidationId} from "kernel/src/types/Types.sol";
import {ValidatorLib} from "kernel/src/utils/ValidationTypeLib.sol";

/// The whole way with SLH-DSA through Arc's precompile: the account this project creates today moves,
/// through the EntryPoint and Kernel, to hybrid modules whose second scheme is SLH-DSA-SHA2-128s, and then
/// works on both signatures, the owner's and the agent's under its mandate. Every SLH-DSA signature is a
/// standard signer's; the precompile is stood in (SlhDsaVectors), so the gas measured here is not Arc's:
/// there a check costs 230,000 plus 6 per word, and script/slhdsa-arc.sh asks Arc's own precompile about
/// the same signatures.
contract SlhDsaArcAccountTest is AccountSetup, SlhDsaVectors {
    HybridValidator internal slhRoot;
    HybridRecoveryValidator internal slhRecovery;
    HybridSigner internal slhSigner;

    function setUp() public override {
        super.setUp();
        _standInPrecompile();
        SlhDsaArcCheck slh = new SlhDsaArcCheck();
        slhRoot = new HybridValidator(slh);
        slhRecovery = new HybridRecoveryValidator(slh);
        slhSigner = new HybridSigner(slh);
    }

    // --- helpers ---

    /// A pair's install data for a validator: the P-256 point, the SLH-DSA key, its proof.
    function _pair(HybridValidator validator, uint256 p256Priv, string memory key) internal returns (bytes memory) {
        (uint256 x, uint256 y) = vm.publicKeyP256(p256Priv);
        bytes memory secondKey = _slhKey(key);
        bytes32 digest = validator.installDigest(acct, bytes32(x), bytes32(y), keccak256(secondKey));
        return abi.encode(bytes32(x), bytes32(y), secondKey, _slhSig(key, digest));
    }

    /// The same for the agent's permission: the signer's entry as Kernel takes it.
    function _signerEntry(PermissionId id, string memory key) internal returns (bytes memory) {
        (uint256 x, uint256 y) = vm.publicKeyP256(AGENT);
        bytes memory secondKey = _slhKey(key);
        bytes32 digest = slhSigner.installDigest(
            acct, bytes32(PermissionId.unwrap(id)), bytes32(x), bytes32(y), keccak256(secondKey)
        );
        return abi.encodePacked(
            bytes2(0), address(slhSigner), abi.encode(bytes32(x), bytes32(y), secondKey, _slhSig(key, digest))
        );
    }

    function _bothSlh(uint256 p256Priv, string memory key, bytes32 digest) internal returns (bytes memory) {
        (bytes32 r, bytes32 s) = vm.signP256(p256Priv, digest);
        if (uint256(s) > N / 2) s = bytes32(N - uint256(s));
        return abi.encode(r, s, _slhKey(key), _slhSig(key, digest));
    }

    function _increment(uint256 nonce) internal view returns (PackedUserOperation memory) {
        return _op(nonce, _call(address(counter), abi.encodeWithSelector(Counter.increment.selector)));
    }

    /// Sends one operation and answers the gas the bundler's call used.
    function _sendMeasured(PackedUserOperation memory op) internal returns (uint256 used) {
        PackedUserOperation[] memory ops = new PackedUserOperation[](1);
        ops[0] = op;
        uint256 gasBefore = gasleft();
        entryPoint.handleOps(ops, payable(makeAddr("bundler")));
        used = gasBefore - gasleft();
    }

    function _root() internal view returns (bytes21) {
        return ValidationId.unwrap(Kernel(payable(acct)).rootValidator());
    }

    /// The account's three keys to pairs of P-256 and SLH-DSA; the permission keeps its id.
    function _plan() internal returns (HybridMigration.Plan memory plan) {
        plan.root = HybridMigration.Validator(
            IValidator(address(rootValidator)), IValidator(address(slhRoot)), _pair(slhRoot, OWNER, "owner")
        );
        plan.recovery = HybridMigration.Validator(
            IValidator(address(0)), IValidator(address(slhRecovery)), _pair(slhRecovery, RECOVERY, "recovery")
        );
        plan.permissions = new HybridMigration.Permission[](1);
        plan.permissions[0].present = AGENT_ID;
        plan.permissions[0].presentModules = 2;
        plan.permissions[0].next = AGENT_ID;
        plan.permissions[0].modules = new bytes[](2);
        plan.permissions[0].modules[0] = _policyEntry();
        plan.permissions[0].modules[1] = _signerEntry(AGENT_ID, "agent");
        plan.permissions[0].selectors = new bytes4[](1);
        plan.permissions[0].selectors[0] = Kernel.execute.selector;
    }

    // --- the account on P-256 and SLH-DSA ---

    function test_account_movesToSlhDsaAndWorksOnBothSignatures() public {
        // 1. the migration: one operation of the present owner key, checking three SLH-DSA proofs
        callGas = 5_000_000;
        PackedUserOperation memory op = _op(entryPoint.getNonce(acct, 0), _batch(HybridMigration.calls(acct, _plan())));
        op.signature = _p256(OWNER, entryPoint.getUserOpHash(op));
        uint256 migration = _sendMeasured(op);
        assertEq(_root(), ValidationId.unwrap(ValidatorLib.validatorToIdentifier(IValidator(address(slhRoot)))));
        assertTrue(slhRoot.isInitialized(acct) && slhRecovery.isInitialized(acct) && slhSigner.isInitialized(acct));
        assertFalse(rootValidator.isInitialized(acct) || signer.isInitialized(acct), "the P-256 modules hold nothing");

        // 2. the owner: P-256 alone moves nothing, nor P-256 with another key's SLH-DSA signature; both do
        (callGas, verificationGas) = (2_000_000, 2_000_000);
        op = _increment(entryPoint.getNonce(acct, 0));
        op.signature = _p256(OWNER, entryPoint.getUserOpHash(op));
        _refused(op);
        op.signature = _bothSlh(OWNER, "agent", entryPoint.getUserOpHash(op));
        _refused(op);
        op.signature = _bothSlh(OWNER, "owner", entryPoint.getUserOpHash(op));
        uint256 ownerOp = _sendMeasured(op);
        assertEq(counter.count(), 1);

        // 3. the agent under its mandate: both signatures, the policy charging as before
        bytes32 agentHash = _agentHash(AGENT_ID, address(counter));
        _refused(_agentOp(AGENT_ID, address(counter), _p256(AGENT, agentHash)));
        _refused(_agentOp(AGENT_ID, address(counter), _bothSlh(AGENT, "owner", agentHash)));
        uint128 spent = _spent(AGENT_ID);
        op = _agentOp(AGENT_ID, address(counter), _bothSlh(AGENT, "agent", agentHash));
        uint256 agentOp = _sendMeasured(op);
        assertEq(counter.count(), 2);
        assertGt(_spent(AGENT_ID), spent, "the policy counts the operation against the budget");
        // and a call the mandate does not list is refused with both signatures
        _refused(
            _agentOp(AGENT_ID, address(forbidden), _bothSlh(AGENT, "agent", _agentHash(AGENT_ID, address(forbidden))))
        );
        // the gas is Arc's only where Arc's own precompile answered (script/slhdsa-arc-forge.sh); with the
        // stand-in it is the stand-in's
        emit log_named_string("the precompile", realPrecompile ? "Arc's own" : "the stand-in");
        emit log_named_uint("the migration of three pairs, one operation (gas)", migration);
        emit log_named_uint("the owner's operation, P-256 and SLH-DSA (gas)", ownerOp);
        emit log_named_uint("the agent's operation, P-256 and SLH-DSA (gas)", agentOp);
        emit log_named_uint("the agent's operation's signature (bytes)", op.signature.length);
    }
}
