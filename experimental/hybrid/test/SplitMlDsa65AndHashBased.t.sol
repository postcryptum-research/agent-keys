// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {AccountSetup, Counter} from "./AccountSetup.sol";
import {MlDsa65Vectors} from "./MlDsa65Vectors.sol";
import {ILeanSphincsSigner} from "./ILeanSphincsSigner.sol";
import {MlDsa65Check} from "../src/MlDsa65Check.sol";
import {LeanSphincsCheck} from "../src/LeanSphincsCheck.sol";
import {HybridMigration} from "../src/HybridMigration.sol";
import {HybridValidator} from "../src/HybridValidator.sol";
import {HybridRecoveryValidator} from "../src/HybridRecoveryValidator.sol";
import {HybridSigner} from "../src/HybridSigner.sol";

import {Kernel} from "kernel/src/Kernel.sol";
import {IValidator} from "kernel/src/interfaces/IERC7579Modules.sol";
import {PackedUserOperation} from "kernel/src/interfaces/PackedUserOperation.sol";
import {PermissionId, ValidationId} from "kernel/src/types/Types.sol";
import {ValidatorLib} from "kernel/src/utils/ValidationTypeLib.sol";

/// One account, two second schemes: the owner's and the recovery pair with ML-DSA-65, the scheme
/// a hardware key store signs, and the agent's pair with the hash-based scheme, the cheap one to
/// check. Each module instance has its own second check, so the split needs nothing new: the
/// migration installs the three as it installs any. The test measures what each role then costs.
contract SplitMlDsa65AndHashBasedTest is AccountSetup, MlDsa65Vectors {
    bytes32 internal constant AGENT_SEED = keccak256("the agent's hash-based key");

    HybridValidator internal root;
    HybridRecoveryValidator internal recovery;
    HybridSigner internal agentSigner;
    ILeanSphincsSigner internal sphincs;
    bytes internal agentKey;

    function setUp() public override {
        // For a trace on a local chain (script/erc7562-trace.sh) the mandate must be in force at
        // that chain's clock, so the test starts at the present time
        if (bytes(vm.envOr("ERC7562_OUT", string(""))).length != 0) vm.warp(vm.unixTime() / 1000);
        super.setUp();
        MlDsa65Check mlDsa = new MlDsa65Check(_provedVerifier());
        root = new HybridValidator(mlDsa);
        recovery = new HybridRecoveryValidator(mlDsa);
        agentSigner = new HybridSigner(new LeanSphincsCheck());
        sphincs = ILeanSphincsSigner(deployCode("LeanSphincsSigner.sol:LeanSphincsSigner"));
        agentKey = bytes.concat(sphincs.publicKey(AGENT_SEED));
    }

    // --- helpers ---

    /// A pair's install data for a validator on ML-DSA-65: the P-256 point, the key, its proof.
    function _pair(HybridValidator validator, uint256 p256Priv, string memory key) internal returns (bytes memory) {
        (uint256 x, uint256 y) = vm.publicKeyP256(p256Priv);
        bytes memory secondKey = _mldsaKey(key);
        bytes32 digest = validator.installDigest(acct, bytes32(x), bytes32(y), keccak256(secondKey));
        return abi.encode(bytes32(x), bytes32(y), secondKey, _mldsaSig(key, digest));
    }

    /// The agent's permission on the hash-based scheme: the signer's entry as Kernel takes it.
    function _signerEntry(PermissionId id) internal view returns (bytes memory) {
        (uint256 x, uint256 y) = vm.publicKeyP256(AGENT);
        bytes32 digest = agentSigner.installDigest(
            acct, bytes32(PermissionId.unwrap(id)), bytes32(x), bytes32(y), keccak256(agentKey)
        );
        return abi.encodePacked(
            bytes2(0),
            address(agentSigner),
            abi.encode(bytes32(x), bytes32(y), agentKey, sphincs.sign(AGENT_SEED, digest))
        );
    }

    function _p256Halves(uint256 priv, bytes32 digest) internal pure returns (bytes32 r, bytes32 s) {
        (r, s) = vm.signP256(priv, digest);
        if (uint256(s) > N / 2) s = bytes32(N - uint256(s));
    }

    function _sendMeasured(PackedUserOperation memory op) internal returns (uint256 used) {
        PackedUserOperation[] memory ops = new PackedUserOperation[](1);
        ops[0] = op;
        uint256 gasBefore = gasleft();
        entryPoint.handleOps(ops, payable(makeAddr("bundler")));
        used = gasBefore - gasleft();
    }

    function _plan() internal returns (HybridMigration.Plan memory plan) {
        plan.root = HybridMigration.Validator(
            IValidator(address(rootValidator)), IValidator(address(root)), _pair(root, OWNER, "owner")
        );
        plan.recovery = HybridMigration.Validator(
            IValidator(address(0)), IValidator(address(recovery)), _pair(recovery, RECOVERY, "recovery")
        );
        plan.permissions = new HybridMigration.Permission[](1);
        plan.permissions[0].present = AGENT_ID;
        plan.permissions[0].presentModules = 2;
        plan.permissions[0].next = AGENT_ID;
        plan.permissions[0].modules = new bytes[](2);
        plan.permissions[0].modules[0] = _policyEntry();
        plan.permissions[0].modules[1] = _signerEntry(AGENT_ID);
        plan.permissions[0].selectors = new bytes4[](1);
        plan.permissions[0].selectors[0] = Kernel.execute.selector;
    }

    /// The owner's operation after the migration: the counter, P-256 and ML-DSA-65.
    function _ownerOperation() internal returns (PackedUserOperation memory op) {
        (callGas, verificationGas) = (2_000_000, 5_000_000);
        op = _op(
            entryPoint.getNonce(acct, 0), _call(address(counter), abi.encodeWithSelector(Counter.increment.selector))
        );
        bytes32 hash = entryPoint.getUserOpHash(op);
        (bytes32 r, bytes32 s) = _p256Halves(OWNER, hash);
        op.signature = abi.encode(r, s, _mldsaKey("owner"), _mldsaSig("owner", hash));
    }

    /// The agent's operation after the migration: the counter, P-256 and the hash-based scheme.
    function _agentOperation() internal view returns (PackedUserOperation memory) {
        bytes32 hash = _agentHash(AGENT_ID, address(counter));
        (bytes32 r, bytes32 s) = _p256Halves(AGENT, hash);
        return _agentOp(AGENT_ID, address(counter), abi.encode(r, s, agentKey, sphincs.sign(AGENT_SEED, hash)));
    }

    function _handleOps(PackedUserOperation memory op) internal returns (bytes memory) {
        PackedUserOperation[] memory ops = new PackedUserOperation[](1);
        ops[0] = op;
        return abi.encodeCall(entryPoint.handleOps, (ops, payable(makeAddr("bundler"))));
    }

    /// Not a test of anything: for `script/erc7562-trace.sh`, which sets `ERC7562_OUT`. It moves
    /// the account to the split and writes the state it then has, and the bundler's call for the
    /// owner's operation and for the agent's, each ready to be run on that state.
    function test_trace_writesTheStateAndTheTwoOperations() public {
        string memory out = vm.envOr("ERC7562_OUT", string(""));
        vm.skip(bytes(out).length == 0);
        callGas = 10_000_000;
        PackedUserOperation memory op = _op(entryPoint.getNonce(acct, 0), _batch(HybridMigration.calls(acct, _plan())));
        op.signature = _p256(OWNER, entryPoint.getUserOpHash(op));
        _send(op);
        require(root.isInitialized(acct) && agentSigner.isInitialized(acct), "the migration did not happen");
        bytes memory ownerCall = _handleOps(_ownerOperation());
        verificationGas = 2_000_000;
        bytes memory agentCall = _handleOps(_agentOperation());
        vm.dumpState(string.concat(out, "/state.json"));
        vm.writeFile(string.concat(out, "/owner-mldsa65.handleOps"), vm.toString(ownerCall));
        vm.writeFile(string.concat(out, "/agent-hash-based.handleOps"), vm.toString(agentCall));
        vm.writeFile(string.concat(out, "/entry-point"), vm.toString(address(entryPoint)));
    }

    // --- the split ---

    function test_split_theOwnerOnMlDsa65AndTheAgentOnTheHashBasedScheme() public {
        // 1. the migration: one operation of the present owner key. It checks two ML-DSA-65
        // proofs, the owner's and the recovery's, and one hash-based proof, the agent's
        callGas = 10_000_000;
        PackedUserOperation memory op = _op(entryPoint.getNonce(acct, 0), _batch(HybridMigration.calls(acct, _plan())));
        op.signature = _p256(OWNER, entryPoint.getUserOpHash(op));
        uint256 migration = _sendMeasured(op);
        assertEq(
            ValidationId.unwrap(Kernel(payable(acct)).rootValidator()),
            ValidationId.unwrap(ValidatorLib.validatorToIdentifier(IValidator(address(root))))
        );
        assertTrue(root.isInitialized(acct) && recovery.isInitialized(acct) && agentSigner.isInitialized(acct));
        assertFalse(rootValidator.isInitialized(acct) || signer.isInitialized(acct), "the P-256 modules hold nothing");

        // 2. the owner signs with P-256 and ML-DSA-65: the dear check, on the key that signs seldom
        (callGas, verificationGas) = (2_000_000, 5_000_000);
        op = _op(
            entryPoint.getNonce(acct, 0), _call(address(counter), abi.encodeWithSelector(Counter.increment.selector))
        );
        bytes32 hash = entryPoint.getUserOpHash(op);
        (bytes32 r, bytes32 s) = _p256Halves(OWNER, hash);
        // the agent's hash-based key is no key of the owner's validator
        op.signature = abi.encode(r, s, agentKey, sphincs.sign(AGENT_SEED, hash));
        _refused(op);
        op.signature = abi.encode(r, s, _mldsaKey("owner"), _mldsaSig("owner", hash));
        uint256 ownerOp = _sendMeasured(op);
        assertEq(counter.count(), 1);

        // 3. the agent signs with P-256 and the hash-based scheme: the cheap check, on the key
        // that signs every operation
        verificationGas = 2_000_000;
        hash = _agentHash(AGENT_ID, address(counter));
        (r, s) = _p256Halves(AGENT, hash);
        // and the owner's ML-DSA-65 key is no key of the agent's signer
        _refused(_agentOp(AGENT_ID, address(counter), abi.encode(r, s, _mldsaKey("owner"), _mldsaSig("owner", hash))));
        uint128 spent = _spent(AGENT_ID);
        uint256 agentOp = _sendMeasured(
            _agentOp(AGENT_ID, address(counter), abi.encode(r, s, agentKey, sphincs.sign(AGENT_SEED, hash)))
        );
        assertEq(counter.count(), 2);
        assertGt(_spent(AGENT_ID), spent, "the policy counts the operation against the budget");

        emit log_named_uint("the migration to the split, one operation (gas)", migration);
        emit log_named_uint("the owner's operation, P-256 and ML-DSA-65 (gas)", ownerOp);
        emit log_named_uint("the agent's operation, P-256 and the hash-based scheme (gas)", agentOp);
    }
}
