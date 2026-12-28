// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {Test} from "forge-std/Test.sol";

import {P256Point} from "../src/P256Point.sol";
import {P256Validator} from "../src/P256Validator.sol";
import {P256RecoveryValidator} from "../src/P256RecoveryValidator.sol";
import {IKernelRoot, TimelockedP256RecoveryValidator} from "../src/TimelockedP256RecoveryValidator.sol";

import {Kernel} from "kernel/src/Kernel.sol";
import {ValidationManager} from "kernel/src/core/ValidationManager.sol";
import {KernelFactory} from "kernel/src/factory/KernelFactory.sol";
import {IEntryPoint} from "kernel/src/interfaces/IEntryPoint.sol";
import {IHook, IModule, IValidator} from "kernel/src/interfaces/IERC7579Modules.sol";
import {PackedUserOperation} from "kernel/src/interfaces/PackedUserOperation.sol";
import {Execution} from "kernel/src/types/Structs.sol";
import {CallType, ExecMode, ValidationId, ValidationMode, ValidationType} from "kernel/src/types/Types.sol";
import {
    CALLTYPE_BATCH,
    ERC1271_INVALID,
    VALIDATION_MODE_DEFAULT,
    VALIDATION_TYPE_VALIDATOR
} from "kernel/src/types/Constants.sol";
import {ValidatorLib} from "kernel/src/utils/ValidationTypeLib.sol";
import {ExecLib} from "kernel/src/utils/ExecLib.sol";
import {EntryPointLib} from "kernel/test/base/erc4337Util.sol";
import {creationOf, deployed} from "./Deployed.sol";

contract Counter {
    uint256 public count;

    function increment() external {
        count += 1;
    }
}

/// @dev An account that names whatever root it is told to: the validator asked on its own.
contract RootStandIn {
    ValidationId public rootValidator;

    function setRoot(ValidationId root) external {
        rootValidator = root;
    }

    function ask(address module, bytes calldata data) external returns (bytes memory) {
        (bool ok, bytes memory ret) = module.call(data);
        if (!ok) {
            assembly {
                revert(add(ret, 32), mload(ret))
            }
        }
        return ret;
    }
}

/// @dev The recovery key behind a delay (docs/RESILIENCE.md): through the
/// EntryPoint and Kernel, with real P-256 signatures. Every rule of
/// `TimelockedP256RecoveryValidator` has a test here that fails without it.
contract TimelockedRecoveryTest is Test {
    uint256 internal constant N = 0xFFFFFFFF00000000FFFFFFFFFFFFFFFFBCE6FAADA7179E84F3B9CAC2FC632551;
    uint256 internal constant OWNER = 0xA11CE;
    uint256 internal constant RECOVERY = 0xDD4;
    uint256 internal constant NEW_OWNER = 0xEE5;
    uint256 internal constant OTHER = 0xB0B;
    uint48 internal constant DELAY = 3 days;

    IEntryPoint internal entryPoint;
    KernelFactory internal factory;
    P256Validator internal rootValidator;
    TimelockedP256RecoveryValidator internal recovery;
    ValidationId internal ownerVId;
    ValidationId internal recoveryVId;
    Counter internal counter;
    address internal acct;

    function setUp() public {
        vm.warp(1_800_000_000);
        entryPoint = IEntryPoint(EntryPointLib.deploy());
        factory = new KernelFactory(address(new Kernel(entryPoint)));
        rootValidator = P256Validator(deployed("P256Validator"));
        // an instance for rehearsals, as the test networks have: delays from ten minutes
        recovery = TimelockedP256RecoveryValidator(deployed("TimelockedP256RecoveryValidator", abi.encode(true)));
        ownerVId = ValidatorLib.validatorToIdentifier(IValidator(address(rootValidator)));
        recoveryVId = ValidatorLib.validatorToIdentifier(recovery);
        counter = new Counter();
        acct = _account(OWNER, 0);
        _sendAs(OWNER, _installRecovery(acct, RECOVERY, DELAY));
    }

    // --- helpers ---

    function _key(uint256 priv) internal pure returns (bytes memory) {
        (uint256 x, uint256 y) = vm.publicKeyP256(priv);
        return abi.encode(x, y);
    }

    function _data(uint256 priv, uint256 delay) internal pure returns (bytes memory) {
        return bytes.concat(_key(priv), abi.encode(delay));
    }

    function _sign(uint256 priv, bytes32 digest) internal pure returns (bytes memory) {
        (bytes32 r, bytes32 s) = vm.signP256(priv, digest);
        if (uint256(s) > N / 2) s = bytes32(N - uint256(s));
        return abi.encodePacked(r, s);
    }

    function _account(uint256 owner, uint256 salt) internal returns (address account) {
        bytes memory init =
            abi.encodeCall(Kernel.initialize, (ownerVId, IHook(address(0)), _key(owner), "", new bytes[](0)));
        account = factory.createAccount(init, bytes32(salt));
        vm.deal(account, 10 ether);
    }

    function _batch(Execution[] memory calls) internal pure returns (bytes memory) {
        return abi.encodeWithSelector(
            Kernel.execute.selector, ExecMode.wrap(bytes32(CallType.unwrap(CALLTYPE_BATCH))), ExecLib.encodeBatch(calls)
        );
    }

    function _increment() internal view returns (bytes memory) {
        return abi.encodeWithSelector(
            Kernel.execute.selector,
            ExecMode.wrap(bytes32(0)),
            ExecLib.encodeSingle(address(counter), 0, abi.encodeCall(Counter.increment, ()))
        );
    }

    /// Kernel refuses an install under a nonce the id had before: the current one, or one more.
    function _install(address account, ValidationId vId, bytes memory data) internal view returns (bytes memory) {
        uint32 current = Kernel(payable(account)).currentNonce();
        ValidationId[] memory vIds = new ValidationId[](1);
        vIds[0] = vId;
        ValidationManager.ValidationConfig[] memory cfgs = new ValidationManager.ValidationConfig[](1);
        cfgs[0].nonce = Kernel(payable(account)).validationConfig(vId).nonce == current ? current + 1 : current;
        cfgs[0].hook = IHook(address(1));
        bytes[] memory vData = new bytes[](1);
        vData[0] = data;
        return abi.encodeCall(Kernel.installValidations, (vIds, cfgs, vData, new bytes[](1)));
    }

    /// What `owner add-recovery` sends: the install and the one grant.
    function _installRecovery(address account, uint256 priv, uint256 delay) internal view returns (bytes memory) {
        Execution[] memory calls = new Execution[](2);
        calls[0] = Execution(account, 0, _install(account, recoveryVId, _data(priv, delay)));
        calls[1] = Execution(
            account, 0, abi.encodeCall(Kernel.grantAccess, (recoveryVId, Kernel.changeRootValidator.selector, true))
        );
        return _batch(calls);
    }

    /// What `owner remove-recovery` sends: the grant withdrawn, the validator uninstalled.
    function _removeRecovery() internal view returns (bytes memory) {
        Execution[] memory calls = new Execution[](2);
        calls[0] =
            Execution(acct, 0, abi.encodeCall(Kernel.grantAccess, (recoveryVId, Kernel.changeRootValidator.selector, false)));
        calls[1] = Execution(acct, 0, abi.encodeCall(Kernel.uninstallValidation, (recoveryVId, "", "")));
        return _batch(calls);
    }

    /// What `owner set-root --as-recovery --retire` sends: the lost key's
    /// validator installed again with the new key, and root back to it.
    function _handover(uint256 newOwner) internal view returns (bytes memory) {
        Execution[] memory calls = new Execution[](3);
        calls[0] = Execution(acct, 0, abi.encodeCall(Kernel.uninstallValidation, (ownerVId, "", "")));
        calls[1] = Execution(acct, 0, _install(acct, ownerVId, _key(newOwner)));
        calls[2] = Execution(acct, 0, _changeRoot(ownerVId));
        return _batch(calls);
    }

    function _changeRoot(ValidationId vId) internal pure returns (bytes memory) {
        return abi.encodeCall(Kernel.changeRootValidator, (vId, IHook(address(1)), "", ""));
    }

    function _op(address account, uint256 nonce, bytes memory callData)
        internal
        pure
        returns (PackedUserOperation memory op)
    {
        op.sender = account;
        op.nonce = nonce;
        op.callData = callData;
        op.accountGasLimits = bytes32((uint256(1_000_000) << 128) | uint256(1_000_000));
        op.preVerificationGas = 100_000;
        op.gasFees = bytes32((uint256(1 gwei) << 128) | uint256(1 gwei));
    }

    /// An operation validated by whoever is root, signed by `priv`.
    function _rootOp(uint256 priv, bytes memory callData) internal view returns (PackedUserOperation memory op) {
        op = _op(acct, entryPoint.getNonce(acct, 0), callData);
        op.signature = _sign(priv, entryPoint.getUserOpHash(op));
    }

    /// An operation validated by the recovery validator, signed by `priv`.
    function _recoveryOp(address account, uint256 priv, bytes memory callData)
        internal
        view
        returns (PackedUserOperation memory op)
    {
        uint192 key = ValidatorLib.encodeAsNonceKey(
            ValidationMode.unwrap(VALIDATION_MODE_DEFAULT),
            ValidationType.unwrap(VALIDATION_TYPE_VALIDATOR),
            bytes20(address(recovery)),
            0
        );
        op = _op(account, entryPoint.getNonce(account, key), callData);
        op.signature = _sign(priv, entryPoint.getUserOpHash(op));
    }

    function _takeover() internal view returns (PackedUserOperation memory) {
        return _recoveryOp(acct, RECOVERY, _changeRoot(recoveryVId));
    }

    function _send(PackedUserOperation memory op) internal {
        PackedUserOperation[] memory ops = new PackedUserOperation[](1);
        ops[0] = op;
        entryPoint.handleOps(ops, payable(makeAddr("bundler")));
    }

    function _sendAs(uint256 priv, bytes memory callData) internal {
        _send(_rootOp(priv, callData));
    }

    function _refused(PackedUserOperation memory op, string memory reason) internal {
        vm.expectRevert(abi.encodeWithSelector(IEntryPoint.FailedOp.selector, 0, reason));
        _send(op);
    }

    function _start() internal returns (uint48 readyAt) {
        recovery.start(acct, _sign(RECOVERY, recovery.startHash(acct)));
        (, readyAt,) = recovery.recovery(acct);
    }

    function _rootIs(ValidationId vId) internal view returns (bool) {
        return ValidationId.unwrap(Kernel(payable(acct)).rootValidator()) == ValidationId.unwrap(vId);
    }

    // --- the way through ---

    /// The owner's key is lost: start, wait, take root, hand the account to a new key.
    function test_recovery_replacesALostOwnerAfterTheDelay() public {
        bytes memory signature = _sign(RECOVERY, recovery.startHash(acct));
        uint48 readyAt = uint48(block.timestamp) + DELAY;
        vm.expectEmit(address(recovery));
        emit TimelockedP256RecoveryValidator.RecoveryStarted(acct, readyAt, readyAt + 7 days);
        vm.prank(makeAddr("anyone"));
        recovery.start(acct, signature);

        vm.warp(readyAt);
        _send(_takeover());
        assertTrue(_rootIs(recoveryVId), "the recovery key is root");
        _refused(_rootOp(OWNER, _increment()), "AA24 signature error");

        _sendAs(RECOVERY, _handover(NEW_OWNER));
        assertTrue(_rootIs(ownerVId), "root is back at the owner's validator");
        _sendAs(NEW_OWNER, _increment());
        assertEq(counter.count(), 1);
        _refused(_rootOp(OWNER, _increment()), "AA24 signature error");
        _refused(_rootOp(RECOVERY, _increment()), "AA24 signature error");
    }

    /// The handover ends the recovery: the same start gives no second takeover.
    function test_oneStartIsOneTakeover() public {
        vm.warp(_start());
        _send(_takeover());
        _sendAs(RECOVERY, _handover(NEW_OWNER));
        (uint48 delay, uint48 readyAt, uint48 expiresAt) = recovery.recovery(acct);
        assertEq(delay, DELAY);
        assertEq(readyAt, 0, "the start is gone");
        assertEq(expiresAt, 0);
        _refused(_takeover(), "AA24 signature error");
        // and the next one waits its delay again
        readyAt = _start();
        assertEq(readyAt, block.timestamp + DELAY);
        _refused(_takeover(), "AA22 expired or not due");
    }

    /// A takeover that ran out of gas costs no second delay.
    function test_aTakeoverThatFailedCanBeSentAgain() public {
        vm.warp(_start());
        PackedUserOperation memory op =
            _op(acct, _takeover().nonce, _changeRoot(recoveryVId));
        op.accountGasLimits = bytes32((uint256(1_000_000) << 128) | uint256(3_000));
        op.signature = _sign(RECOVERY, entryPoint.getUserOpHash(op));
        _send(op);
        assertTrue(_rootIs(ownerVId), "too little gas: nothing changed");
        _send(_takeover());
        assertTrue(_rootIs(recoveryVId));
    }

    // --- the time ---

    function test_noTakeoverWithoutAStart() public {
        _refused(_takeover(), "AA24 signature error");
        vm.warp(block.timestamp + 365 days);
        _refused(_takeover(), "AA24 signature error");
    }

    function test_theTakeoverWaitsAndExpires() public {
        uint48 readyAt = _start();
        _refused(_takeover(), "AA22 expired or not due");
        vm.warp(readyAt - 1);
        _refused(_takeover(), "AA22 expired or not due");
        vm.warp(readyAt + 7 days + 1);
        _refused(_takeover(), "AA22 expired or not due");
        vm.warp(readyAt + 7 days);
        _send(_takeover());
        assertTrue(_rootIs(recoveryVId));
    }

    /// Whatever the delay and the moment: root moves in the window and at no other time.
    function testFuzz_theWindow(uint256 delay, uint256 after_) public {
        delay = bound(delay, 10 minutes, 30 days);
        after_ = bound(after_, 0, 40 days);
        _sendAs(OWNER, _replaceRecovery(RECOVERY, delay));
        uint48 readyAt = _start();
        assertEq(readyAt, block.timestamp + delay);
        vm.warp(block.timestamp + after_);
        if (after_ < delay || after_ > delay + 7 days) {
            _refused(_takeover(), "AA22 expired or not due");
        } else {
            _send(_takeover());
        }
        assertEq(_rootIs(recoveryVId), after_ >= delay && after_ <= delay + 7 days);
    }

    /// Validation answers with the range and reads no clock: the same answer at any time.
    function test_validationReadsNoClock() public {
        uint48 readyAt = _start();
        PackedUserOperation memory op = _takeover();
        bytes32 hash = entryPoint.getUserOpHash(op);
        uint256 expected = uint256(readyAt) << 208 | uint256(readyAt + 7 days) << 160;
        uint48[3] memory times = [uint48(1), readyAt, readyAt + 365 days];
        for (uint256 i; i < times.length; i++) {
            vm.warp(times[i]);
            vm.prank(acct);
            assertEq(recovery.validateUserOp(op, hash), expected);
        }
    }

    // --- what the takeover may be ---

    /// Root to this validator, byte for byte. The account's grant stops other
    /// selectors; the validator stops the rest.
    function test_onlyTheTakeoverItself() public {
        vm.warp(_start());
        P256RecoveryValidator another = P256RecoveryValidator(deployed("P256RecoveryValidator"));
        ValidationId anotherId = ValidatorLib.validatorToIdentifier(another);
        bytes[6] memory calls = [
            _changeRoot(ownerVId),
            abi.encodeCall(Kernel.changeRootValidator, (anotherId, IHook(address(1)), _key(OTHER), "")),
            abi.encodeCall(Kernel.changeRootValidator, (recoveryVId, IHook(address(counter)), "", "")),
            abi.encodeCall(Kernel.changeRootValidator, (recoveryVId, IHook(address(1)), hex"01", "")),
            abi.encodeCall(Kernel.changeRootValidator, (recoveryVId, IHook(address(1)), "", hex"01")),
            bytes.concat(_changeRoot(recoveryVId), hex"00")
        ];
        for (uint256 i; i < calls.length; i++) {
            _refused(_recoveryOp(acct, RECOVERY, calls[i]), "AA24 signature error");
        }
        // other selectors: the validator refuses them itself, and so does Kernel
        PackedUserOperation memory op = _recoveryOp(acct, RECOVERY, _increment());
        bytes32 hash = entryPoint.getUserOpHash(op);
        vm.prank(acct);
        assertEq(recovery.validateUserOp(op, hash), 1);
        vm.expectRevert();
        _send(op);
        assertTrue(_rootIs(ownerVId));
        assertEq(counter.count(), 0);
    }

    function test_onlyTheRecoveryKeyTakesOver() public {
        vm.warp(_start());
        _refused(_recoveryOp(acct, OTHER, _changeRoot(recoveryVId)), "AA24 signature error");
        _refused(_recoveryOp(acct, OWNER, _changeRoot(recoveryVId)), "AA24 signature error");
    }

    // --- the start ---

    function test_onlyTheRecoveryKeyStarts() public {
        bytes32 hash = recovery.startHash(acct);
        bytes[3] memory signatures = [_sign(OTHER, hash), _sign(OWNER, hash), abi.encodePacked(_sign(RECOVERY, hash), hex"00")];
        for (uint256 i; i < signatures.length; i++) {
            vm.expectRevert(TimelockedP256RecoveryValidator.InvalidStart.selector);
            recovery.start(acct, signatures[i]);
        }
        address none = makeAddr("no key here");
        bytes memory signature = _sign(RECOVERY, recovery.startHash(none));
        vm.expectRevert(abi.encodeWithSelector(IModule.NotInitialized.selector, none));
        recovery.start(none, signature);
    }

    /// The digest, written out: what the CLI computes on its own.
    function test_startHashIsWhatTheDocsSay() public view {
        assertEq(
            recovery.startHash(acct),
            keccak256(
                abi.encode(
                    keccak256("agent-keys.TimelockedP256RecoveryValidator.start"),
                    block.chainid,
                    address(recovery),
                    acct,
                    uint256(0)
                )
            )
        );
    }

    /// A start is for one account, one chain and one contract, though the key is the same.
    function test_aStartWorksInOnePlace() public {
        address second = _account(OWNER, 1);
        PackedUserOperation memory op = _op(second, entryPoint.getNonce(second, 0), _installRecovery(second, RECOVERY, DELAY));
        op.signature = _sign(OWNER, entryPoint.getUserOpHash(op));
        _send(op);
        bytes memory signature = _sign(RECOVERY, recovery.startHash(acct));
        vm.expectRevert(TimelockedP256RecoveryValidator.InvalidStart.selector);
        recovery.start(second, signature);

        uint256 here = block.chainid;
        vm.chainId(here + 1);
        vm.expectRevert(TimelockedP256RecoveryValidator.InvalidStart.selector);
        recovery.start(acct, signature);
        vm.chainId(here);

        TimelockedP256RecoveryValidator elsewhere =
            TimelockedP256RecoveryValidator(deployed("TimelockedP256RecoveryValidator", abi.encode(true)));
        vm.prank(acct);
        elsewhere.onInstall(_data(RECOVERY, DELAY));
        vm.expectRevert(TimelockedP256RecoveryValidator.InvalidStart.selector);
        elsewhere.start(acct, signature);

        recovery.start(acct, signature);
        // the second account has none on record and its own time later
        (, uint48 readyAt,) = recovery.recovery(second);
        assertEq(readyAt, 0);
        vm.warp(block.timestamp + DELAY);
        _refused(_recoveryOp(second, RECOVERY, _changeRoot(recoveryVId)), "AA24 signature error");
        _send(_takeover());
        assertTrue(_rootIs(recoveryVId));
    }

    /// One at a time, and one signature once: a start neither moves the one on
    /// record nor comes back after it expired.
    function test_startsFollowOneAnother() public {
        bytes memory first = _sign(RECOVERY, recovery.startHash(acct));
        recovery.start(acct, first);
        (, uint48 readyAt, uint48 expiresAt) = recovery.recovery(acct);
        bytes memory second = _sign(RECOVERY, recovery.startHash(acct));
        vm.warp(expiresAt);
        vm.expectRevert(abi.encodeWithSelector(TimelockedP256RecoveryValidator.AlreadyStarted.selector, readyAt));
        recovery.start(acct, second);
        vm.warp(expiresAt + 1);
        vm.expectRevert(TimelockedP256RecoveryValidator.InvalidStart.selector);
        recovery.start(acct, first);
        recovery.start(acct, second);
        (, readyAt,) = recovery.recovery(acct);
        assertEq(readyAt, block.timestamp + DELAY);
        assertEq(recovery.starts(acct), 2);
    }

    // --- what the owner does about a start that is not theirs ---

    function _replaceRecovery(uint256 priv, uint256 delay) internal view returns (bytes memory) {
        Execution[] memory calls = new Execution[](3);
        calls[0] = Execution(acct, 0, abi.encodeCall(Kernel.uninstallValidation, (recoveryVId, "", "")));
        calls[1] = Execution(acct, 0, _install(acct, recoveryVId, _data(priv, delay)));
        calls[2] =
            Execution(acct, 0, abi.encodeCall(Kernel.grantAccess, (recoveryVId, Kernel.changeRootValidator.selector, true)));
        return _batch(calls);
    }

    function test_replacingTheKeyEndsTheStart() public {
        uint48 readyAt = _start();
        _sendAs(OWNER, _replaceRecovery(NEW_OWNER, 1 days));
        vm.warp(readyAt);
        _refused(_takeover(), "AA24 signature error");
        // the new key has no start on record either, and starts its own
        _refused(_recoveryOp(acct, NEW_OWNER, _changeRoot(recoveryVId)), "AA24 signature error");
        recovery.start(acct, _sign(NEW_OWNER, recovery.startHash(acct)));
        vm.warp(block.timestamp + 1 days);
        _send(_recoveryOp(acct, NEW_OWNER, _changeRoot(recoveryVId)));
        assertTrue(_rootIs(recoveryVId));
    }

    function test_removingTheKeyEndsTheStart() public {
        uint48 readyAt = _start();
        _sendAs(OWNER, _removeRecovery());
        assertFalse(recovery.isInitialized(acct));
        // nothing is left to read either: a watcher sees no recovery on record
        (uint48 delay, uint48 left, uint48 expiresAt) = recovery.recovery(acct);
        assertEq(uint256(delay) + left + expiresAt, 0);
        vm.warp(readyAt);
        PackedUserOperation memory op = _takeover();
        vm.expectRevert();
        _send(op);
        assertTrue(_rootIs(ownerVId));
    }

    /// The same key installed again does not bring its old starts back.
    function test_anOldStartDoesNotReturnWithItsKey() public {
        bytes memory old = _sign(RECOVERY, recovery.startHash(acct));
        recovery.start(acct, old);
        _sendAs(OWNER, _replaceRecovery(RECOVERY, DELAY));
        (, uint48 readyAt,) = recovery.recovery(acct);
        assertEq(readyAt, 0);
        vm.expectRevert(TimelockedP256RecoveryValidator.InvalidStart.selector);
        recovery.start(acct, old);
    }

    /// `owner set-root` on the same validator, with this one as the place root
    /// stands on for the length of the batch: no delay, since the owner signs.
    function test_theOwnerReplacesTheirKeyInPlace() public {
        Execution[] memory calls = new Execution[](4);
        calls[0] = Execution(acct, 0, _changeRoot(recoveryVId));
        calls[1] = Execution(acct, 0, abi.encodeCall(Kernel.uninstallValidation, (ownerVId, "", "")));
        calls[2] = Execution(acct, 0, _install(acct, ownerVId, _key(NEW_OWNER)));
        calls[3] = Execution(acct, 0, _changeRoot(ownerVId));
        _sendAs(OWNER, _batch(calls));
        assertTrue(_rootIs(ownerVId));
        _sendAs(NEW_OWNER, _increment());
        assertEq(counter.count(), 1);
    }

    // --- the module ---

    /// The y of P-256's point with x = 0: a square root of the curve's b.
    uint256 internal constant X_ZERO_Y = 0x66485c780e2f83d72433bd5d84a06bb6541c2af31dae871728bf856a174f93f4;

    /// The point is on the curve, so the on-curve check alone lets it through: what this test's
    /// refusal of it rests on is the module's own rule.
    function test_thePointWithXZeroIsOnTheCurve() public pure {
        uint256 p = 0xffffffff00000001000000000000000000000000ffffffffffffffffffffffff;
        uint256 b = 0x5ac635d8aa3a93e7b3ebbd55769886bc651d06b0cc53b0f63bce3c3e27d2604b;
        assertEq(mulmod(X_ZERO_Y, X_ZERO_Y, p), b);
        assertTrue(P256Point.isOnCurve(bytes32(0), bytes32(X_ZERO_Y)));
    }

    function test_installDataIsTheKeyAndADelayInBounds() public {
        address someone = makeAddr("someone");
        vm.startPrank(someone);
        uint256[4] memory delays = [uint256(0), 10 minutes - 1, 30 days + 1, 1 << 48 | 1 days];
        for (uint256 i; i < delays.length; i++) {
            vm.expectRevert(abi.encodeWithSelector(TimelockedP256RecoveryValidator.InvalidDelay.selector, delays[i]));
            recovery.onInstall(_data(RECOVERY, delays[i]));
        }
        bytes[5] memory malformed = [
            _key(RECOVERY), // the instant validator's data
            bytes.concat(_data(RECOVERY, DELAY), hex"00"),
            abi.encode(uint256(1), uint256(1), uint256(DELAY)), // off the curve
            abi.encode(uint256(0), uint256(0), uint256(DELAY)),
            // on the curve, y² = b, and x = 0: the module reads x == 0 as "no key" (AK8-16)
            abi.encode(uint256(0), X_ZERO_Y, uint256(DELAY))
        ];
        for (uint256 i; i < malformed.length; i++) {
            vm.expectRevert(TimelockedP256RecoveryValidator.InvalidPublicKey.selector);
            recovery.onInstall(malformed[i]);
        }
        vm.expectRevert(abi.encodeWithSelector(IModule.NotInitialized.selector, someone));
        recovery.onUninstall("");
        recovery.onInstall(_data(RECOVERY, 10 minutes));
        vm.expectRevert(abi.encodeWithSelector(IModule.AlreadyInitialized.selector, someone));
        recovery.onInstall(_data(OTHER, 30 days));
        recovery.onUninstall("");
        recovery.onInstall(_data(OTHER, 30 days));
        vm.stopPrank();
        (bytes32 x, bytes32 y) = recovery.publicKeys(someone);
        assertEq(abi.encode(x, y), _key(OTHER));
        (uint48 delay,,) = recovery.recovery(someone);
        assertEq(delay, 30 days);
        assertTrue(recovery.isModuleType(1));
        assertFalse(recovery.isModuleType(2));
    }

    /// #588: the least delay is the instance's own, fixed when it is deployed. One day unless the
    /// instance was deployed for rehearsals; no install goes under it; and an argument of zero, or
    /// none, gives no instance with the short one.
    function test_theLeastDelayIsFixedAtDeployment() public {
        TimelockedP256RecoveryValidator held =
            TimelockedP256RecoveryValidator(deployed("TimelockedP256RecoveryValidator", abi.encode(false)));
        assertEq(held.MIN_DELAY(), 1 days);
        assertEq(recovery.MIN_DELAY(), 10 minutes);
        assertEq(held.MAX_DELAY(), recovery.MAX_DELAY());

        address someone = makeAddr("someone");
        vm.startPrank(someone);
        // what the instance for rehearsals takes, the other refuses: ten minutes, an hour, a second under a day
        uint256[3] memory short = [uint256(10 minutes), 1 hours, 1 days - 1];
        for (uint256 i; i < short.length; i++) {
            vm.expectRevert(abi.encodeWithSelector(TimelockedP256RecoveryValidator.InvalidDelay.selector, short[i]));
            held.onInstall(_data(RECOVERY, short[i]));
            recovery.onInstall(_data(RECOVERY, short[i]));
            recovery.onUninstall("");
        }
        // a day is taken by both, and it is what the account then has
        held.onInstall(_data(RECOVERY, 1 days));
        (uint48 delay,,) = held.recovery(someone);
        assertEq(delay, 1 days);
        vm.stopPrank();

        // the argument as raw words: zero is the day, one the ten minutes, and nothing else deploys
        bytes memory code = creationOf("TimelockedP256RecoveryValidator");
        assertEq(
            TimelockedP256RecoveryValidator(_create(bytes.concat(code, abi.encode(uint256(0))))).MIN_DELAY(), 1 days
        );
        assertEq(
            TimelockedP256RecoveryValidator(_create(bytes.concat(code, abi.encode(uint256(1))))).MIN_DELAY(), 10 minutes
        );
        assertEq(_create(code), address(0), "no argument");
        assertEq(_create(bytes.concat(code, abi.encode(uint256(2)))), address(0), "no boolean");
        assertEq(_create(bytes.concat(code, hex"01")), address(0), "a short argument");
    }

    function _create(bytes memory code) internal returns (address at) {
        assembly ("memory-safe") {
            at := create(0, add(code, 0x20), mload(code))
        }
    }

    /// Neither before it is root nor as root does it vouch for a message.
    function test_neverSignsMessages() public {
        bytes32 h = keccak256("permit");
        vm.prank(acct);
        assertEq(recovery.isValidSignatureWithSender(address(0), h, _sign(RECOVERY, h)), ERC1271_INVALID);
        vm.warp(_start());
        _send(_takeover());
        vm.prank(acct);
        assertEq(recovery.isValidSignatureWithSender(address(0), h, _sign(RECOVERY, h)), ERC1271_INVALID);
    }

    /// Another account's root is not this account's: each is asked about its own.
    function test_rootIsAskedOfTheAccountItself() public {
        RootStandIn standIn = new RootStandIn();
        standIn.ask(address(recovery), abi.encodeCall(recovery.onInstall, (_data(RECOVERY, DELAY))));
        PackedUserOperation memory op;
        bytes32 hash = keccak256("an operation");
        op.signature = _sign(RECOVERY, hash);
        bytes memory call_ = abi.encodeCall(recovery.validateUserOp, (op, hash));
        // the same address under another validation type is not this validator as root
        standIn.setRoot(ValidationId.wrap(bytes21(abi.encodePacked(bytes1(0x02), address(recovery)))));
        assertEq(abi.decode(standIn.ask(address(recovery), call_), (uint256)), 1);
        standIn.setRoot(recoveryVId);
        assertEq(abi.decode(standIn.ask(address(recovery), call_), (uint256)), 0);
        // an account that names no root is refused, not taken for one with this root
        address mute = address(counter);
        vm.startPrank(mute);
        recovery.onInstall(_data(RECOVERY, DELAY));
        vm.expectRevert();
        recovery.validateUserOp(op, hash);
        vm.stopPrank();
    }

    /// ERC-7562: validation touches the account's own slots, keccak(account ‖ x) + n, and no other.
    function test_validationTouchesTheAccountsSlotsOnly() public {
        vm.warp(_start());
        PackedUserOperation[2] memory ops;
        ops[0] = _takeover();
        vm.startMappingRecording();
        for (uint256 i; i < 2; i++) {
            vm.record();
            _send(ops[i]);
            (bytes32[] memory reads, bytes32[] memory writes) = vm.accesses(address(recovery));
            assertGt(reads.length, 2, "validation did not reach the key and the start");
            assertEq(writes.length, i, "the takeover writes nothing, the first operation as root clears the start");
            for (uint256 j; j < reads.length; j++) {
                bool own;
                for (uint256 n; n < 3; n++) {
                    (bool found, bytes32 key,) =
                        vm.getMappingKeyAndParentOf(address(recovery), bytes32(uint256(reads[j]) - n));
                    own = own || (found && key == bytes32(uint256(uint160(acct))));
                }
                assertTrue(own, "a slot that is not the account's");
            }
            if (i == 0) ops[1] = _rootOp(RECOVERY, _increment());
        }
    }
}
