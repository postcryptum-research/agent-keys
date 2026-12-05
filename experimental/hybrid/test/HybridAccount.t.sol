// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {Test} from "forge-std/Test.sol";

import {HybridValidator} from "../src/HybridValidator.sol";
import {HybridRecoveryValidator} from "../src/HybridRecoveryValidator.sol";
import {HybridSigner} from "../src/HybridSigner.sol";
import {HybridCheck} from "../src/HybridCheck.sol";
import {StandInCheck} from "./StandInCheck.sol";

import {P256Validator} from "agent-keys/P256Validator.sol";
import {P256Signer} from "agent-keys/P256Signer.sol";
import {AgentPolicy} from "agent-keys/AgentPolicy.sol";
import {SafeNonceAssert} from "agent-keys/SafeNonceAssert.sol";

import {Kernel} from "kernel/src/Kernel.sol";
import {KernelFactory} from "kernel/src/factory/KernelFactory.sol";
import {ValidationManager} from "kernel/src/core/ValidationManager.sol";
import {IEntryPoint} from "kernel/src/interfaces/IEntryPoint.sol";
import {IHook, IValidator} from "kernel/src/interfaces/IERC7579Modules.sol";
import {PackedUserOperation} from "kernel/src/interfaces/PackedUserOperation.sol";
import {Execution} from "kernel/src/types/Structs.sol";
import {CallType, ExecMode, PermissionId, ValidationId} from "kernel/src/types/Types.sol";
import {
    CALLTYPE_BATCH,
    ERC1271_INVALID,
    ERC1271_MAGICVALUE,
    SIG_VALIDATION_FAILED_UINT,
    SIG_VALIDATION_SUCCESS_UINT,
    VALIDATION_MODE_DEFAULT,
    VALIDATION_TYPE_PERMISSION,
    VALIDATION_TYPE_VALIDATOR,
    ValidationMode,
    ValidationType
} from "kernel/src/types/Constants.sol";
import {ValidatorLib} from "kernel/src/utils/ValidationTypeLib.sol";
import {ExecLib} from "kernel/src/utils/ExecLib.sol";
import {EntryPointLib} from "kernel/test/base/erc4337Util.sol";

contract Counter {
    uint256 public count;

    function increment() external {
        count += 1;
    }
}

/// The account as it is created today (the P-256 validator its root, one permission with
/// `AgentPolicy` and `P256Signer`), and what moves:
///  - the agent's side: the permission to the hybrid signer by the owner's rotation, the
///    mandate as it was;
///  - the recovery: a hybrid pair under its own validator takes the account back.
/// The account is set up as this project's own tests set it up (`AgentPermission.t.sol`).
contract HybridAccountTest is Test {
    uint256 internal constant N = 0xFFFFFFFF00000000FFFFFFFFFFFFFFFFBCE6FAADA7179E84F3B9CAC2FC632551;
    uint256 internal constant OWNER = 0xAA1;
    uint256 internal constant AGENT = 0xBB2;
    uint256 internal constant OTHER = 0xCC3;
    // keys of the second scheme (the stand-in signs on secp256k1)
    uint256 internal constant OWNER_SECOND = 0x5EC0;
    uint256 internal constant AGENT_SECOND = 0x5EC1;
    uint256 internal constant OTHER_SECOND = 0x5EC2;
    // the recovery pair, and the pair of the owner's new device
    uint256 internal constant RECOVERY = 0xDD4;
    uint256 internal constant RECOVERY_SECOND = 0x5EC3;
    uint256 internal constant NEW_OWNER = 0xEE5;
    uint256 internal constant NEW_OWNER_SECOND = 0x5EC4;

    PermissionId internal constant AGENT_ID = PermissionId.wrap(0x61676e74); // "agnt"
    PermissionId internal constant AGENT_ID2 = PermissionId.wrap(0x61676e32); // "agn2"
    uint128 internal constant MAX_VALUE = 0.1 ether;
    uint128 internal constant BUDGET = 0.25 ether;

    IEntryPoint internal entryPoint;
    P256Validator internal rootValidator;
    P256Signer internal signer;
    AgentPolicy internal policy;
    StandInCheck internal check;
    HybridValidator internal hybrid;
    HybridSigner internal hybridSigner;
    Counter internal counter;
    Counter internal forbidden;
    address internal acct;
    uint48 internal expiry;

    function setUp() public {
        entryPoint = IEntryPoint(EntryPointLib.deploy());
        Kernel impl = new Kernel(entryPoint);
        KernelFactory factory = new KernelFactory(address(impl));
        rootValidator = new P256Validator();
        signer = new P256Signer();
        policy = new AgentPolicy(address(new SafeNonceAssert()));
        check = new StandInCheck();
        hybrid = new HybridValidator(check);
        hybridSigner = new HybridSigner(check);
        counter = new Counter();
        forbidden = new Counter();
        expiry = uint48(block.timestamp + 1 days);

        (uint256 ox, uint256 oy) = vm.publicKeyP256(OWNER);
        (uint256 ax, uint256 ay) = vm.publicKeyP256(AGENT);
        ValidationId permVId = ValidatorLib.permissionToIdentifier(AGENT_ID);
        bytes[] memory entries = new bytes[](2);
        entries[0] = _policyEntry();
        entries[1] = abi.encodePacked(bytes2(0), address(signer), abi.encode(bytes32(ax), bytes32(ay)));
        bytes[] memory initConfig = new bytes[](2);
        initConfig[0] = _installCall(permVId, 1, abi.encode(entries));
        initConfig[1] = abi.encodeCall(Kernel.grantAccess, (permVId, Kernel.execute.selector, true));
        bytes memory initData = abi.encodeWithSelector(
            Kernel.initialize.selector,
            ValidatorLib.validatorToIdentifier(IValidator(address(rootValidator))),
            IHook(address(0)),
            abi.encode(bytes32(ox), bytes32(oy)),
            hex"",
            initConfig
        );
        acct = factory.createAccount(initData, bytes32(0));
        vm.deal(acct, 10 ether);
    }

    // --- helpers: the mandate and Kernel's calls, as in this project's own tests ---

    /// The mandate: the agent may increment the counter, and nothing else.
    function _policyEntry() internal view returns (bytes memory) {
        address[] memory targets = new address[](1);
        bytes4[] memory selectors = new bytes4[](1);
        (targets[0], selectors[0]) = (address(counter), Counter.increment.selector);
        AgentPolicy.TokenCap[] memory caps = new AgentPolicy.TokenCap[](0);
        return abi.encodePacked(
            bytes2(0), address(policy), abi.encode(targets, selectors, MAX_VALUE, BUDGET, expiry, caps, uint48(0))
        );
    }

    function _installCall(ValidationId vId, uint32 nonce, bytes memory validationData)
        internal
        pure
        returns (bytes memory)
    {
        ValidationId[] memory vIds = new ValidationId[](1);
        vIds[0] = vId;
        ValidationManager.ValidationConfig[] memory cfgs = new ValidationManager.ValidationConfig[](1);
        cfgs[0] = ValidationManager.ValidationConfig({nonce: nonce, hook: IHook(address(1))});
        bytes[] memory vData = new bytes[](1);
        vData[0] = validationData;
        bytes[] memory hData = new bytes[](1);
        return abi.encodeCall(Kernel.installValidations, (vIds, cfgs, vData, hData));
    }

    function _uninstallPermission(ValidationId vId) internal pure returns (bytes memory) {
        bytes[] memory entries = new bytes[](2);
        return abi.encodeCall(Kernel.uninstallValidation, (vId, abi.encode(entries), hex""));
    }

    function _p256(uint256 priv, bytes32 digest) internal pure returns (bytes memory) {
        (bytes32 r, bytes32 s) = vm.signP256(priv, digest);
        if (uint256(s) > N / 2) s = bytes32(N - uint256(s));
        return abi.encodePacked(r, s);
    }

    function _secondKey(uint256 priv) internal pure returns (bytes memory) {
        return abi.encode(vm.addr(priv));
    }

    function _secondSig(uint256 priv, bytes32 digest) internal pure returns (bytes memory) {
        (uint8 v, bytes32 r, bytes32 s) = vm.sign(priv, digest);
        return abi.encode(r, s, uint256(v));
    }

    /// The hybrid's signature: `abi.encode(r, s, secondKey, secondSignature)`.
    function _both(uint256 p256Priv, uint256 secondPriv, bytes32 digest) internal pure returns (bytes memory) {
        (bytes32 r, bytes32 s) = vm.signP256(p256Priv, digest);
        if (uint256(s) > N / 2) s = bytes32(N - uint256(s));
        return abi.encode(r, s, _secondKey(secondPriv), _secondSig(secondPriv, digest));
    }

    function _op(uint256 nonce, bytes memory callData) internal view returns (PackedUserOperation memory op) {
        op = PackedUserOperation({
            sender: acct,
            nonce: nonce,
            initCode: hex"",
            callData: callData,
            accountGasLimits: bytes32((uint256(2_000_000) << 128) | uint256(2_000_000)),
            preVerificationGas: 100_000,
            gasFees: bytes32((uint256(1 gwei) << 128) | uint256(1 gwei)),
            paymasterAndData: hex"",
            signature: hex""
        });
    }

    function _call(address target, bytes memory data) internal pure returns (bytes memory) {
        return abi.encodeWithSelector(
            Kernel.execute.selector, ExecMode.wrap(bytes32(0)), ExecLib.encodeSingle(target, 0, data)
        );
    }

    function _batch(Execution[] memory calls) internal pure returns (bytes memory) {
        return abi.encodeWithSelector(
            Kernel.execute.selector, ExecMode.wrap(bytes32(CallType.unwrap(CALLTYPE_BATCH))), ExecLib.encodeBatch(calls)
        );
    }

    function _permissionNonce(PermissionId id) internal view returns (uint256) {
        return entryPoint.getNonce(
            acct,
            ValidatorLib.encodeAsNonceKey(
                ValidationMode.unwrap(VALIDATION_MODE_DEFAULT),
                ValidationType.unwrap(VALIDATION_TYPE_PERMISSION),
                bytes20(PermissionId.unwrap(id)),
                0
            )
        );
    }

    function _validatorNonce(address validator) internal view returns (uint256) {
        return entryPoint.getNonce(
            acct,
            ValidatorLib.encodeAsNonceKey(
                ValidationMode.unwrap(VALIDATION_MODE_DEFAULT),
                ValidationType.unwrap(VALIDATION_TYPE_VALIDATOR),
                bytes20(validator),
                0
            )
        );
    }

    function _send(PackedUserOperation memory op) internal {
        PackedUserOperation[] memory ops = new PackedUserOperation[](1);
        ops[0] = op;
        entryPoint.handleOps(ops, payable(makeAddr("bundler")));
    }

    function _refused(PackedUserOperation memory op) internal {
        PackedUserOperation[] memory ops = new PackedUserOperation[](1);
        ops[0] = op;
        vm.expectRevert();
        entryPoint.handleOps(ops, payable(makeAddr("bundler")));
    }

    /// The agent's operation under a permission: Kernel's `0xff`, then the signer's part.
    function _agentOp(PermissionId id, address target, bytes memory signerPart)
        internal
        view
        returns (PackedUserOperation memory op)
    {
        op = _op(_permissionNonce(id), _call(target, abi.encodeWithSelector(Counter.increment.selector)));
        op.signature = abi.encodePacked(bytes1(0xff), signerPart);
    }

    function _agentHash(PermissionId id, address target) internal view returns (bytes32) {
        return entryPoint.getUserOpHash(
            _op(_permissionNonce(id), _call(target, abi.encodeWithSelector(Counter.increment.selector)))
        );
    }

    /// The signer's install data after the id Kernel prepends: both keys and the second key's proof.
    function _signerData(PermissionId id, uint256 p256Priv, uint256 secondPriv) internal view returns (bytes memory) {
        (uint256 x, uint256 y) = vm.publicKeyP256(p256Priv);
        bytes memory secondKey = _secondKey(secondPriv);
        bytes32 digest = hybridSigner.installDigest(
            acct, bytes32(PermissionId.unwrap(id)), bytes32(x), bytes32(y), keccak256(secondKey)
        );
        return abi.encode(bytes32(x), bytes32(y), secondKey, _secondSig(secondPriv, digest));
    }

    function _validatorData(HybridValidator v, uint256 p256Priv, uint256 secondPriv)
        internal
        view
        returns (bytes memory)
    {
        (uint256 x, uint256 y) = vm.publicKeyP256(p256Priv);
        bytes memory secondKey = _secondKey(secondPriv);
        bytes32 digest = v.installDigest(acct, bytes32(x), bytes32(y), keccak256(secondKey));
        return abi.encode(bytes32(x), bytes32(y), secondKey, _secondSig(secondPriv, digest));
    }

    function _spent(PermissionId id) internal view returns (uint128 spent) {
        (,,,, spent,) = policy.configs(acct, bytes32(PermissionId.unwrap(id)));
    }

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
