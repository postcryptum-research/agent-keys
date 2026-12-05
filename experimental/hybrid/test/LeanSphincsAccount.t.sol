// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {AccountSetup, Counter} from "./AccountSetup.sol";
import {ILeanSphincsSigner} from "./ILeanSphincsSigner.sol";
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

/// The whole way with the hash-based scheme: the account this project creates today is moved,
/// through the EntryPoint and Kernel, to hybrid modules whose second scheme is leanSPHINCS, and
/// then works on both signatures, the owner's and the agent's under its mandate. The tests' own
/// signer makes each hash-based signature inside the EVM. The test measures what each step costs.
contract LeanSphincsAccountTest is AccountSetup {
    bytes32 internal constant OWNER_SEED = keccak256("the owner's hash-based key");
    bytes32 internal constant RECOVERY_SEED = keccak256("the recovery's hash-based key");
    bytes32 internal constant AGENT_SEED = keccak256("the agent's hash-based key");

    HybridValidator internal hashRoot;
    HybridRecoveryValidator internal hashRecovery;
    HybridSigner internal hashSigner;
    ILeanSphincsSigner internal sphincs;
    mapping(bytes32 seed => bytes key) internal publicKeys;

    function setUp() public override {
        super.setUp();
        LeanSphincsCheck check = new LeanSphincsCheck();
        hashRoot = new HybridValidator(check);
        hashRecovery = new HybridRecoveryValidator(check);
        hashSigner = new HybridSigner(check);
        sphincs = ILeanSphincsSigner(deployCode("LeanSphincsSigner.sol:LeanSphincsSigner"));
        // a key is the root of a tree of 1024 one-time keys: made once for each seed
        publicKeys[OWNER_SEED] = bytes.concat(sphincs.publicKey(OWNER_SEED));
        publicKeys[RECOVERY_SEED] = bytes.concat(sphincs.publicKey(RECOVERY_SEED));
        publicKeys[AGENT_SEED] = bytes.concat(sphincs.publicKey(AGENT_SEED));
    }

    // --- helpers ---

    /// A pair's install data for a validator: the P-256 point, the hash-based key, its proof.
    function _pair(HybridValidator validator, uint256 p256Priv, bytes32 seed) internal view returns (bytes memory) {
        (uint256 x, uint256 y) = vm.publicKeyP256(p256Priv);
        bytes memory secondKey = publicKeys[seed];
        bytes32 digest = validator.installDigest(acct, bytes32(x), bytes32(y), keccak256(secondKey));
        return abi.encode(bytes32(x), bytes32(y), secondKey, sphincs.sign(seed, digest));
    }

    /// The same for the agent's permission: the signer's entry as Kernel takes it.
    function _signerEntry(PermissionId id, bytes32 seed) internal view returns (bytes memory) {
        (uint256 x, uint256 y) = vm.publicKeyP256(AGENT);
        bytes memory secondKey = publicKeys[seed];
        bytes32 digest = hashSigner.installDigest(
            acct, bytes32(PermissionId.unwrap(id)), bytes32(x), bytes32(y), keccak256(secondKey)
        );
        return abi.encodePacked(
            bytes2(0), address(hashSigner), abi.encode(bytes32(x), bytes32(y), secondKey, sphincs.sign(seed, digest))
        );
    }

    function _bothHash(uint256 p256Priv, bytes32 seed, bytes32 digest) internal view returns (bytes memory) {
        (bytes32 r, bytes32 s) = vm.signP256(p256Priv, digest);
        if (uint256(s) > N / 2) s = bytes32(N - uint256(s));
        return abi.encode(r, s, publicKeys[seed], sphincs.sign(seed, digest));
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

    /// The account's three keys to pairs of P-256 and the hash-based scheme; the permission keeps its id.
    function _plan() internal view returns (HybridMigration.Plan memory plan) {
        plan.root = HybridMigration.Validator(
            IValidator(address(rootValidator)), IValidator(address(hashRoot)), _pair(hashRoot, OWNER, OWNER_SEED)
        );
        plan.recovery = HybridMigration.Validator(
            IValidator(address(0)), IValidator(address(hashRecovery)), _pair(hashRecovery, RECOVERY, RECOVERY_SEED)
        );
        plan.permissions = new HybridMigration.Permission[](1);
        plan.permissions[0].present = AGENT_ID;
        plan.permissions[0].presentModules = 2;
        plan.permissions[0].next = AGENT_ID;
        plan.permissions[0].modules = new bytes[](2);
        plan.permissions[0].modules[0] = _policyEntry();
        plan.permissions[0].modules[1] = _signerEntry(AGENT_ID, AGENT_SEED);
        plan.permissions[0].selectors = new bytes4[](1);
        plan.permissions[0].selectors[0] = Kernel.execute.selector;
    }

    // --- the account on P-256 and the hash-based scheme ---

    function test_account_movesToTheHashBasedSchemeAndWorksOnBothSignatures() public {
        // the agent as today, for comparison: one P-256 signature
        uint256 agentToday =
            _sendMeasured(_agentOp(AGENT_ID, address(counter), _p256(AGENT, _agentHash(AGENT_ID, address(counter)))));
        assertEq(counter.count(), 1);

        // 1. the migration: one operation of the present owner key; its execution checks three
        // hash-based signatures, one proof for each pair
        callGas = 4_000_000;
        PackedUserOperation memory op = _op(entryPoint.getNonce(acct, 0), _batch(HybridMigration.calls(acct, _plan())));
        op.signature = _p256(OWNER, entryPoint.getUserOpHash(op));
        uint256 migration = _sendMeasured(op);
        assertEq(_root(), ValidationId.unwrap(ValidatorLib.validatorToIdentifier(IValidator(address(hashRoot)))));
        assertTrue(hashRoot.isInitialized(acct) && hashRecovery.isInitialized(acct) && hashSigner.isInitialized(acct));
        assertFalse(rootValidator.isInitialized(acct) || signer.isInitialized(acct), "the P-256 modules hold nothing");

        // 2. the owner: P-256 alone moves nothing, nor P-256 with another key's hash-based
        // signature; both of the account's do
        callGas = 2_000_000;
        op = _increment(entryPoint.getNonce(acct, 0));
        op.signature = _p256(OWNER, entryPoint.getUserOpHash(op));
        _refused(op);
        op.signature = _bothHash(OWNER, AGENT_SEED, entryPoint.getUserOpHash(op));
        _refused(op);
        op.signature = _bothHash(OWNER, OWNER_SEED, entryPoint.getUserOpHash(op));
        uint256 ownerOp = _sendMeasured(op);
        assertEq(counter.count(), 2);

        // 3. the agent under its mandate: both signatures, the policy charging as before
        _refused(_agentOp(AGENT_ID, address(counter), _p256(AGENT, _agentHash(AGENT_ID, address(counter)))));
        uint128 spent = _spent(AGENT_ID);
        bytes32 agentHash = _agentHash(AGENT_ID, address(counter));
        _refused(_agentOp(AGENT_ID, address(counter), _bothHash(AGENT, OWNER_SEED, agentHash)));
        op = _agentOp(AGENT_ID, address(counter), _bothHash(AGENT, AGENT_SEED, agentHash));
        uint256 agentOp = _sendMeasured(op);
        assertEq(counter.count(), 3);
        assertGt(_spent(AGENT_ID), spent, "the policy counts the operation against the budget");
        // and a call the mandate does not list is refused with both signatures
        _refused(
            _agentOp(
                AGENT_ID, address(forbidden), _bothHash(AGENT, AGENT_SEED, _agentHash(AGENT_ID, address(forbidden)))
            )
        );

        emit log_named_uint("the agent's operation today, P-256 alone (gas)", agentToday);
        emit log_named_uint("the migration of three pairs, one operation (gas)", migration);
        emit log_named_uint("the owner's operation, P-256 and leanSPHINCS (gas)", ownerOp);
        emit log_named_uint("the agent's operation, P-256 and leanSPHINCS (gas)", agentOp);
        emit log_named_uint("the agent's operation's signature (bytes)", op.signature.length);
    }
}
