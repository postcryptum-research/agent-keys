// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {AccountSetup, Counter} from "./AccountSetup.sol";
import {HybridValidator} from "../src/HybridValidator.sol";
import {HybridRecoveryValidator} from "../src/HybridRecoveryValidator.sol";
import {HybridCheck} from "../src/HybridCheck.sol";

import {Kernel} from "kernel/src/Kernel.sol";
import {IHook, IValidator} from "kernel/src/interfaces/IERC7579Modules.sol";
import {PackedUserOperation} from "kernel/src/interfaces/PackedUserOperation.sol";
import {Execution} from "kernel/src/types/Structs.sol";
import {PermissionId, ValidationId} from "kernel/src/types/Types.sol";
import {
    ERC1271_INVALID,
    ERC1271_MAGICVALUE,
    SIG_VALIDATION_FAILED_UINT,
    SIG_VALIDATION_SUCCESS_UINT
} from "kernel/src/types/Constants.sol";
import {ValidatorLib} from "kernel/src/utils/ValidationTypeLib.sol";

/// The account as it is created today (the P-256 validator its root, one permission with
/// `AgentPolicy` and `P256Signer`), and what moves:
///  - the agent's side: the permission to the hybrid signer by the owner's rotation, the
///    mandate as it was;
///  - the recovery: a hybrid pair under its own validator takes the account back.
/// The account is set up as this project's own tests set it up (`AgentPermission.t.sol`).
contract HybridAccountTest is AccountSetup {
    // --- the agent's side ---

    /// The owner's one operation moves the permission to the hybrid signer: the old permission
    /// removed, a new one installed with the same policy and the same mandate. From then on the
    /// agent's operation needs both signatures, and the mandate holds as before.
    function test_agent_thePermissionMovesToTheHybridSignerAndTheMandateHolds() public {
        // as today: the agent's P-256 signature under the mandate
        _send(_agentOp(AGENT_ID, address(counter), _p256(AGENT, _agentHash(AGENT_ID, address(counter)))));
        assertEq(counter.count(), 1);

        // the owner's rotation, signed with the owner's present key
        ValidationId next = ValidatorLib.permissionToIdentifier(AGENT_ID2);
        bytes[] memory entries = new bytes[](2);
        entries[0] = _policyEntry();
        entries[1] = abi.encodePacked(bytes2(0), address(hybridSigner), _signerData(AGENT_ID2, AGENT, AGENT_SECOND));
        Execution[] memory calls = new Execution[](3);
        calls[0] = Execution(acct, 0, _uninstallPermission(ValidatorLib.permissionToIdentifier(AGENT_ID)));
        calls[1] = Execution(acct, 0, _installCall(next, Kernel(payable(acct)).currentNonce(), abi.encode(entries)));
        calls[2] = Execution(acct, 0, abi.encodeCall(Kernel.grantAccess, (next, Kernel.execute.selector, true)));
        PackedUserOperation memory rotation = _op(entryPoint.getNonce(acct, 0), _batch(calls));
        rotation.signature = _p256(OWNER, entryPoint.getUserOpHash(rotation));
        _send(rotation);
        (bytes32 x,, bytes32 second) = hybridSigner.keys(bytes32(PermissionId.unwrap(AGENT_ID2)), acct);
        assertTrue(x != 0 && second == keccak256(_secondKey(AGENT_SECOND)), "the agent's pair is installed");

        // the P-256 signature alone, and with a second signature by another key: refused
        _refused(_agentOp(AGENT_ID2, address(counter), _p256(AGENT, _agentHash(AGENT_ID2, address(counter)))));
        _refused(
            _agentOp(AGENT_ID2, address(counter), _both(AGENT, OTHER_SECOND, _agentHash(AGENT_ID2, address(counter))))
        );
        _refused(
            _agentOp(AGENT_ID2, address(counter), _both(OTHER, AGENT_SECOND, _agentHash(AGENT_ID2, address(counter))))
        );
        assertEq(counter.count(), 1);

        // both signatures: the mandate's call goes through, and the policy charges it as before
        uint128 before = _spent(AGENT_ID2);
        _send(
            _agentOp(AGENT_ID2, address(counter), _both(AGENT, AGENT_SECOND, _agentHash(AGENT_ID2, address(counter))))
        );
        assertEq(counter.count(), 2);
        assertGt(_spent(AGENT_ID2), before, "the policy counts the operation against the budget");

        // the mandate is the policy's, not the signer's: a call it does not list is refused with both signatures
        _refused(
            _agentOp(
                AGENT_ID2, address(forbidden), _both(AGENT, AGENT_SECOND, _agentHash(AGENT_ID2, address(forbidden)))
            )
        );
        assertEq(forbidden.count(), 0);

        // the old permission is gone
        _refused(_agentOp(AGENT_ID, address(counter), _p256(AGENT, _agentHash(AGENT_ID, address(counter)))));
        assertEq(counter.count(), 2);
    }

    // --- the signer, alone ---

    function test_signer_installNeedsTheSecondKeysSignatureForThisPermissionOfThisAccount() public {
        bytes32 id = bytes32(PermissionId.unwrap(AGENT_ID2));
        (uint256 x, uint256 y) = vm.publicKeyP256(AGENT);
        bytes memory secondKey = _secondKey(AGENT_SECOND);
        // for another permission of the account, and for another account
        bytes32 otherId = hybridSigner.installDigest(
            acct, bytes32(PermissionId.unwrap(AGENT_ID)), bytes32(x), bytes32(y), keccak256(secondKey)
        );
        bytes32 otherAcct =
            hybridSigner.installDigest(makeAddr("other"), id, bytes32(x), bytes32(y), keccak256(secondKey));
        for (uint256 i; i < 2; ++i) {
            bytes memory proof = _secondSig(AGENT_SECOND, i == 0 ? otherId : otherAcct);
            vm.prank(acct);
            vm.expectRevert(HybridCheck.SecondKeyDidNotSign.selector);
            hybridSigner.onInstall(abi.encodePacked(id, abi.encode(bytes32(x), bytes32(y), secondKey, proof)));
        }
        // for this one: installed, and then both signatures or nothing
        bytes memory forThisOne = abi.encodePacked(id, _signerData(AGENT_ID2, AGENT, AGENT_SECOND));
        vm.prank(acct);
        hybridSigner.onInstall(forThisOne);
        assertTrue(hybridSigner.isInitialized(acct));
        bytes32 h = keccak256("message");
        PackedUserOperation memory op;
        op.sender = acct;
        vm.startPrank(acct);
        op.signature = _both(AGENT, AGENT_SECOND, h);
        assertEq(hybridSigner.checkUserOpSignature(id, op, h), SIG_VALIDATION_SUCCESS_UINT);
        assertEq(hybridSigner.checkSignature(id, address(this), h, op.signature), ERC1271_MAGICVALUE);
        op.signature = _both(AGENT, OTHER_SECOND, h);
        assertEq(hybridSigner.checkUserOpSignature(id, op, h), SIG_VALIDATION_FAILED_UINT);
        assertEq(hybridSigner.checkSignature(id, address(this), h, op.signature), ERC1271_INVALID);
        op.signature = _both(OTHER, AGENT_SECOND, h);
        assertEq(hybridSigner.checkUserOpSignature(id, op, h), SIG_VALIDATION_FAILED_UINT);
        op.signature = _p256(AGENT, h);
        assertEq(hybridSigner.checkUserOpSignature(id, op, h), SIG_VALIDATION_FAILED_UINT);
        // the same pair under another permission id is no pair
        op.signature = _both(AGENT, AGENT_SECOND, h);
        assertEq(
            hybridSigner.checkUserOpSignature(bytes32(PermissionId.unwrap(AGENT_ID)), op, h), SIG_VALIDATION_FAILED_UINT
        );
        // removed: nothing passes
        hybridSigner.onUninstall(abi.encodePacked(id));
        assertFalse(hybridSigner.isInitialized(acct));
        assertEq(hybridSigner.checkUserOpSignature(id, op, h), SIG_VALIDATION_FAILED_UINT);
        vm.stopPrank();
    }

    // --- the recovery ---

    /// The root on the hybrid, and a recovery pair under its own validator with one right:
    /// to change the root. The owner's pair is lost; the recovery pair makes itself root and
    /// hands the account to the pair of a new device. Neither half of the recovery pair does it alone.
    function test_recovery_theHybridRecoveryPairTakesTheAccountBack() public {
        HybridRecoveryValidator recovery = new HybridRecoveryValidator(check);
        ValidationId hybridId = ValidatorLib.validatorToIdentifier(IValidator(address(hybrid)));
        ValidationId recoveryId = ValidatorLib.validatorToIdentifier(IValidator(address(recovery)));

        // the owner, still on P-256: the recovery pair first, then the root to the hybrid
        Execution[] memory calls = new Execution[](3);
        calls[0] = Execution(
            acct,
            0,
            _installCall(
                recoveryId, Kernel(payable(acct)).currentNonce(), _validatorData(recovery, RECOVERY, RECOVERY_SECOND)
            )
        );
        calls[1] = Execution(
            acct, 0, abi.encodeCall(Kernel.grantAccess, (recoveryId, Kernel.changeRootValidator.selector, true))
        );
        calls[2] = Execution(
            acct,
            0,
            abi.encodeCall(
                Kernel.changeRootValidator,
                (hybridId, IHook(address(1)), _validatorData(hybrid, OWNER, OWNER_SECOND), hex"")
            )
        );
        PackedUserOperation memory op = _op(entryPoint.getNonce(acct, 0), _batch(calls));
        op.signature = _p256(OWNER, entryPoint.getUserOpHash(op));
        _send(op);
        assertTrue(recovery.isInitialized(acct) && hybrid.isInitialized(acct));

        // a recovery pair signs no messages for the account
        bytes32 h = keccak256("message");
        vm.prank(acct);
        assertEq(
            recovery.isValidSignatureWithSender(address(this), h, _both(RECOVERY, RECOVERY_SECOND, h)), ERC1271_INVALID
        );

        // and it moves nothing: its one right is the root
        op = _op(
            _validatorNonce(address(recovery)),
            _call(address(counter), abi.encodeWithSelector(Counter.increment.selector))
        );
        op.signature = _both(RECOVERY, RECOVERY_SECOND, entryPoint.getUserOpHash(op));
        _refused(op);
        assertEq(counter.count(), 0);

        // the owner's pair is lost. The recovery pair makes itself root: one half alone does not
        bytes memory takeRoot =
            abi.encodeCall(Kernel.changeRootValidator, (recoveryId, IHook(address(1)), hex"", hex""));
        op = _op(_validatorNonce(address(recovery)), takeRoot);
        op.signature = _p256(RECOVERY, entryPoint.getUserOpHash(op));
        _refused(op);
        op.signature = _both(RECOVERY, OTHER_SECOND, entryPoint.getUserOpHash(op));
        _refused(op);
        op.signature = _both(OTHER, RECOVERY_SECOND, entryPoint.getUserOpHash(op));
        _refused(op);
        op.signature = _both(RECOVERY, RECOVERY_SECOND, entryPoint.getUserOpHash(op));
        _send(op);
        assertEq(
            ValidationId.unwrap(Kernel(payable(acct)).rootValidator()),
            ValidationId.unwrap(recoveryId),
            "the recovery pair is root"
        );

        // as root it hands the account to the new device's pair on a fresh instance, and takes the lost pair off
        HybridValidator fresh = new HybridValidator(check);
        ValidationId freshId = ValidatorLib.validatorToIdentifier(IValidator(address(fresh)));
        calls = new Execution[](2);
        calls[0] = Execution(
            acct,
            0,
            abi.encodeCall(
                Kernel.changeRootValidator,
                (freshId, IHook(address(1)), _validatorData(fresh, NEW_OWNER, NEW_OWNER_SECOND), hex"")
            )
        );
        calls[1] = Execution(acct, 0, abi.encodeCall(Kernel.uninstallValidation, (hybridId, hex"", hex"")));
        op = _op(entryPoint.getNonce(acct, 0), _batch(calls));
        op.signature = _both(RECOVERY, RECOVERY_SECOND, entryPoint.getUserOpHash(op));
        _send(op);
        assertEq(
            ValidationId.unwrap(Kernel(payable(acct)).rootValidator()),
            ValidationId.unwrap(freshId),
            "the new pair is root"
        );
        assertFalse(hybrid.isInitialized(acct), "the lost pair holds nothing");

        // the new pair moves the account; the lost one does not
        op = _op(
            entryPoint.getNonce(acct, 0), _call(address(counter), abi.encodeWithSelector(Counter.increment.selector))
        );
        op.signature = _both(OWNER, OWNER_SECOND, entryPoint.getUserOpHash(op));
        _refused(op);
        op.signature = _both(NEW_OWNER, NEW_OWNER_SECOND, entryPoint.getUserOpHash(op));
        _send(op);
        assertEq(counter.count(), 1);
    }
}
