// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {AccountSetup, Counter} from "./AccountSetup.sol";
import {P384Vectors} from "./P384Vectors.sol";
import {P384Check} from "../src/P384Check.sol";
import {HybridMigration} from "../src/HybridMigration.sol";
import {HybridValidator} from "../src/HybridValidator.sol";
import {HybridSigner} from "../src/HybridSigner.sol";

import {Kernel} from "kernel/src/Kernel.sol";
import {IValidator} from "kernel/src/interfaces/IERC7579Modules.sol";
import {PackedUserOperation} from "kernel/src/interfaces/PackedUserOperation.sol";
import {PermissionId, ValidationId} from "kernel/src/types/Types.sol";
import {ValidatorLib} from "kernel/src/utils/ValidationTypeLib.sol";
import {Execution} from "kernel/src/types/Structs.sol";

/// P-384 as the second scheme, on an account: the switch the experiment offers beside ML-DSA-65
/// (docs/POST_QUANTUM.md). One check costs about 8.7 million gas, and a transaction may use at
/// most 2^24 since EIP-7825. So keys move one an operation, the owner's last; and once the owner
/// is on P-384, an operation of the owner that installs another P-384 key does not fit one
/// transaction. The test measures both.
contract P384AccountTest is AccountSetup, P384Vectors {
    /// A transaction may use at most 2^24 gas since EIP-7825.
    uint256 internal constant TRANSACTION_GAS_CAP = 1 << 24;

    HybridValidator internal pRoot;
    HybridSigner internal pSigner;

    function setUp() public override {
        super.setUp();
        P384Check p384 = new P384Check();
        pRoot = new HybridValidator(p384);
        pSigner = new HybridSigner(p384);
    }

    // --- helpers ---

    function _pair(HybridValidator validator, uint256 p256Priv, string memory key) internal returns (bytes memory) {
        (uint256 x, uint256 y) = vm.publicKeyP256(p256Priv);
        bytes memory secondKey = _p384Key(key);
        bytes32 digest = validator.installDigest(acct, bytes32(x), bytes32(y), keccak256(secondKey));
        return abi.encode(bytes32(x), bytes32(y), secondKey, _p384Sig(key, digest));
    }

    function _signerEntry(PermissionId id, string memory key) internal returns (bytes memory) {
        (uint256 x, uint256 y) = vm.publicKeyP256(AGENT);
        bytes memory secondKey = _p384Key(key);
        bytes32 digest =
            pSigner.installDigest(acct, bytes32(PermissionId.unwrap(id)), bytes32(x), bytes32(y), keccak256(secondKey));
        return abi.encodePacked(
            bytes2(0), address(pSigner), abi.encode(bytes32(x), bytes32(y), secondKey, _p384Sig(key, digest))
        );
    }

    function _bothP(uint256 p256Priv, string memory key, bytes32 digest) internal returns (bytes memory) {
        (bytes32 r, bytes32 s) = vm.signP256(p256Priv, digest);
        if (uint256(s) > N / 2) s = bytes32(N - uint256(s));
        return abi.encode(r, s, _p384Key(key), _p384Sig(key, digest));
    }

    /// The owner's batch that moves a permission to a pair: the present one off, the next one
    /// on with the same policy, its right to call the account.
    function _movePermission(PermissionId present, PermissionId next, string memory key)
        internal
        returns (bytes memory)
    {
        ValidationId id = ValidatorLib.permissionToIdentifier(next);
        bytes[] memory entries = new bytes[](2);
        (entries[0], entries[1]) = (_policyEntry(), _signerEntry(next, key));
        Execution[] memory calls = new Execution[](3);
        calls[0] = Execution(acct, 0, _uninstallPermission(ValidatorLib.permissionToIdentifier(present)));
        calls[1] = Execution(acct, 0, _installCall(id, Kernel(payable(acct)).currentNonce(), abi.encode(entries)));
        calls[2] = Execution(acct, 0, abi.encodeCall(Kernel.grantAccess, (id, Kernel.execute.selector, true)));
        return _batch(calls);
    }

    function _sendMeasured(PackedUserOperation memory op) internal returns (uint256 used) {
        PackedUserOperation[] memory ops = new PackedUserOperation[](1);
        ops[0] = op;
        uint256 gasBefore = gasleft();
        entryPoint.handleOps(ops, payable(makeAddr("bundler")));
        used = gasBefore - gasleft();
    }

    function _increment(uint256 nonce) internal view returns (PackedUserOperation memory) {
        return _op(nonce, _call(address(counter), abi.encodeWithSelector(Counter.increment.selector)));
    }

    /// The owner's root to a pair of P-256 and P-384, alone: nothing else moves in it.
    function _moveRoot() internal returns (uint256 used) {
        HybridMigration.Plan memory plan;
        plan.root = HybridMigration.Validator(
            IValidator(address(rootValidator)), IValidator(address(pRoot)), _pair(pRoot, OWNER, "owner")
        );
        plan.permissions = new HybridMigration.Permission[](0);
        PackedUserOperation memory op = _op(entryPoint.getNonce(acct, 0), _batch(HybridMigration.calls(acct, plan)));
        op.signature = _p256(OWNER, entryPoint.getUserOpHash(op));
        used = _sendMeasured(op);
        assertEq(
            ValidationId.unwrap(Kernel(payable(acct)).rootValidator()),
            ValidationId.unwrap(ValidatorLib.validatorToIdentifier(IValidator(address(pRoot))))
        );
    }

    // --- one key an operation, the owner's last ---

    function test_account_movesToP384OneKeyAnOperation() public {
        (callGas, verificationGas) = (10_000_000, 2_000_000);
        // 1. the agent's permission to its pair, while the owner still signs with P-256 alone:
        // the operation's execution checks one P-384 proof
        PackedUserOperation memory op = _op(entryPoint.getNonce(acct, 0), _movePermission(AGENT_ID, AGENT_ID2, "agent"));
        op.signature = _p256(OWNER, entryPoint.getUserOpHash(op));
        uint256 agentMove = _sendMeasured(op);
        assertLt(agentMove, TRANSACTION_GAS_CAP, "the agent's move fits one transaction");

        // 2. the owner's root to its pair, the last key to move
        uint256 rootMove = _moveRoot();
        assertLt(rootMove, TRANSACTION_GAS_CAP, "the owner's move fits one transaction");

        // 3. the owner: P-256 alone, or with another key's P-384 signature, is refused
        (callGas, verificationGas) = (2_000_000, 10_000_000);
        op = _increment(entryPoint.getNonce(acct, 0));
        op.signature = _p256(OWNER, entryPoint.getUserOpHash(op));
        _refused(op);
        op.signature = _bothP(OWNER, "agent", entryPoint.getUserOpHash(op));
        _refused(op);
        op.signature = _bothP(OWNER, "owner", entryPoint.getUserOpHash(op));
        uint256 ownerOp = _sendMeasured(op);
        assertEq(counter.count(), 1);

        // 4. the agent under its mandate, with both signatures
        bytes32 agentHash = _agentHash(AGENT_ID2, address(counter));
        _refused(_agentOp(AGENT_ID2, address(counter), _p256(AGENT, agentHash)));
        _refused(_agentOp(AGENT_ID2, address(counter), _bothP(AGENT, "owner", agentHash)));
        op = _agentOp(AGENT_ID2, address(counter), _bothP(AGENT, "agent", agentHash));
        uint256 agentOp = _sendMeasured(op);
        assertEq(counter.count(), 2);
        assertLt(agentOp, TRANSACTION_GAS_CAP);

        emit log_named_uint("the agent's move to its P-384 pair, the owner on P-256 (gas)", agentMove);
        emit log_named_uint("the owner's move to its P-384 pair (gas)", rootMove);
        emit log_named_uint("the owner's operation, P-256 and P-384 (gas)", ownerOp);
        emit log_named_uint("the agent's operation, P-256 and P-384 (gas)", agentOp);
        emit log_named_uint("the agent's operation's signature (bytes)", op.signature.length);
    }

    /// Once the owner is on P-384, its operation checks one P-384 signature in validation; an
    /// operation that also installs a P-384 key checks its proof in execution. Together they are
    /// over what one transaction may use: such a key change has to be made before the owner moves,
    /// or with another second scheme.
    function test_withTheOwnerOnP384_installingAnotherP384KeyIsOverTheCap() public {
        (callGas, verificationGas) = (10_000_000, 2_000_000);
        _moveRoot();
        (callGas, verificationGas) = (10_000_000, 10_000_000);
        PackedUserOperation memory op = _op(entryPoint.getNonce(acct, 0), _movePermission(AGENT_ID, AGENT_ID2, "agent"));
        op.signature = _bothP(OWNER, "owner", entryPoint.getUserOpHash(op));
        uint256 used = _sendMeasured(op);
        (bytes32 x,,) = pSigner.keys(bytes32(PermissionId.unwrap(AGENT_ID2)), acct);
        assertTrue(x != 0, "with no cap, the operation goes through");
        assertGt(used, TRANSACTION_GAS_CAP, "and it needs more than one transaction may use");
        emit log_named_uint("the owner on P-384 installing the agent's P-384 pair (gas)", used);
    }
}
