// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {AccountSetup, Counter} from "./AccountSetup.sol";
import {MlDsa65Vectors} from "./MlDsa65Vectors.sol";
import {MlDsa65Check} from "../src/MlDsa65Check.sol";
import {ISecondCheck} from "../src/ISecondCheck.sol";
import {HybridMigration} from "../src/HybridMigration.sol";
import {HybridValidator} from "../src/HybridValidator.sol";
import {HybridRecoveryValidator} from "../src/HybridRecoveryValidator.sol";
import {HybridSigner} from "../src/HybridSigner.sol";

import {Kernel} from "kernel/src/Kernel.sol";
import {IValidator} from "kernel/src/interfaces/IERC7579Modules.sol";
import {PackedUserOperation} from "kernel/src/interfaces/PackedUserOperation.sol";
import {PermissionId, ValidationId} from "kernel/src/types/Types.sol";
import {ValidatorLib} from "kernel/src/utils/ValidationTypeLib.sol";

/// The whole way with a real post-quantum scheme: the account this project creates today is
/// moved, through the EntryPoint and Kernel, to hybrid modules whose second scheme is ML-DSA-65,
/// and then works on both signatures, the owner's and the agent's under its mandate. Every
/// ML-DSA signature is a standard signer's. The test measures what each step costs.
contract MlDsa65AccountTest is AccountSetup, MlDsa65Vectors {
    /// A transaction may use at most 2^24 gas since EIP-7825.
    uint256 internal constant TRANSACTION_GAS_CAP = 1 << 24;

    HybridValidator internal mlRoot;
    HybridRecoveryValidator internal mlRecovery;
    HybridSigner internal mlSigner;

    function setUp() public override {
        super.setUp();
        ISecondCheck mlDsa = _mlDsa65Check();
        mlRoot = new HybridValidator(mlDsa);
        mlRecovery = new HybridRecoveryValidator(mlDsa);
        mlSigner = new HybridSigner(mlDsa);
    }

    /// The ML-DSA-65 check the modules ask: the proved verifier, run as contract code. `BscMlDsa65AccountTest`
    /// puts BNB Smart Chain's precompile in its place.
    function _mlDsa65Check() internal virtual returns (ISecondCheck) {
        return new MlDsa65Check(_provedVerifier());
    }

    // --- helpers ---

    /// A pair's install data for a validator: the P-256 point, the ML-DSA key, its proof.
    function _pair(HybridValidator validator, uint256 p256Priv, string memory key) internal returns (bytes memory) {
        (uint256 x, uint256 y) = vm.publicKeyP256(p256Priv);
        bytes memory secondKey = _mldsaKey(key);
        bytes32 digest = validator.installDigest(acct, bytes32(x), bytes32(y), keccak256(secondKey));
        return abi.encode(bytes32(x), bytes32(y), secondKey, _mldsaSig(key, digest));
    }

    /// The same for the agent's permission: the signer's entry as Kernel takes it.
    function _signerEntry(PermissionId id, string memory key) internal returns (bytes memory) {
        (uint256 x, uint256 y) = vm.publicKeyP256(AGENT);
        bytes memory secondKey = _mldsaKey(key);
        bytes32 digest = mlSigner.installDigest(
            acct, bytes32(PermissionId.unwrap(id)), bytes32(x), bytes32(y), keccak256(secondKey)
        );
        return abi.encodePacked(
            bytes2(0), address(mlSigner), abi.encode(bytes32(x), bytes32(y), secondKey, _mldsaSig(key, digest))
        );
    }

    function _bothMl(uint256 p256Priv, string memory key, bytes32 digest) internal returns (bytes memory) {
        (bytes32 r, bytes32 s) = vm.signP256(p256Priv, digest);
        if (uint256(s) > N / 2) s = bytes32(N - uint256(s));
        return abi.encode(r, s, _mldsaKey(key), _mldsaSig(key, digest));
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

    /// The account's three keys to pairs of P-256 and ML-DSA-65; the permission keeps its id.
    function _plan() internal returns (HybridMigration.Plan memory plan) {
        plan.root = HybridMigration.Validator(
            IValidator(address(rootValidator)), IValidator(address(mlRoot)), _pair(mlRoot, OWNER, "owner")
        );
        plan.recovery = HybridMigration.Validator(
            IValidator(address(0)), IValidator(address(mlRecovery)), _pair(mlRecovery, RECOVERY, "recovery")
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

    // --- the account on P-256 and ML-DSA-65 ---

    function test_account_movesToMlDsa65AndWorksOnBothSignatures() public {
        // the agent as today, for comparison: one P-256 signature
        uint256 agentToday =
            _sendMeasured(_agentOp(AGENT_ID, address(counter), _p256(AGENT, _agentHash(AGENT_ID, address(counter)))));
        assertEq(counter.count(), 1);

        // 1. the migration: one operation of the present owner key. Its execution checks three
        // ML-DSA signatures, one proof for each pair, so it needs the gas for them
        callGas = 13_000_000;
        PackedUserOperation memory op = _op(entryPoint.getNonce(acct, 0), _batch(HybridMigration.calls(acct, _plan())));
        op.signature = _p256(OWNER, entryPoint.getUserOpHash(op));
        uint256 migration = _sendMeasured(op);
        assertEq(_root(), ValidationId.unwrap(ValidatorLib.validatorToIdentifier(IValidator(address(mlRoot)))));
        assertTrue(mlRoot.isInitialized(acct) && mlRecovery.isInitialized(acct) && mlSigner.isInitialized(acct));
        assertFalse(rootValidator.isInitialized(acct) || signer.isInitialized(acct), "the P-256 modules hold nothing");
        assertLt(migration, TRANSACTION_GAS_CAP, "three pairs fit one transaction");

        // 2. the owner: P-256 alone moves nothing; P-256 and ML-DSA-65 do. The check runs in
        // validation, so the operation needs the verification gas for it
        (callGas, verificationGas) = (2_000_000, 5_000_000);
        op = _increment(entryPoint.getNonce(acct, 0));
        op.signature = _p256(OWNER, entryPoint.getUserOpHash(op));
        _refused(op);
        op.signature = _bothMl(OWNER, "agent", entryPoint.getUserOpHash(op));
        _refused(op);
        op.signature = _bothMl(OWNER, "owner", entryPoint.getUserOpHash(op));
        uint256 ownerOp = _sendMeasured(op);
        assertEq(counter.count(), 2);

        // 3. the agent under its mandate: both signatures, the policy charging as before
        _refused(_agentOp(AGENT_ID, address(counter), _p256(AGENT, _agentHash(AGENT_ID, address(counter)))));
        uint128 spent = _spent(AGENT_ID);
        bytes32 agentHash = _agentHash(AGENT_ID, address(counter));
        _refused(_agentOp(AGENT_ID, address(counter), _bothMl(AGENT, "owner", agentHash)));
        op = _agentOp(AGENT_ID, address(counter), _bothMl(AGENT, "agent", agentHash));
        uint256 agentOp = _sendMeasured(op);
        assertEq(counter.count(), 3);
        assertGt(_spent(AGENT_ID), spent, "the policy counts the operation against the budget");
        // and a call the mandate does not list is refused with both signatures
        _refused(
            _agentOp(AGENT_ID, address(forbidden), _bothMl(AGENT, "agent", _agentHash(AGENT_ID, address(forbidden))))
        );

        emit log_named_uint("the agent's operation today, P-256 alone (gas)", agentToday);
        emit log_named_uint("the migration of three pairs, one operation (gas)", migration);
        emit log_named_uint("the owner's operation, P-256 and ML-DSA-65 (gas)", ownerOp);
        emit log_named_uint("the agent's operation, P-256 and ML-DSA-65 (gas)", agentOp);
        emit log_named_uint("the agent's operation's signature (bytes)", op.signature.length);
    }
}
