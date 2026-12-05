// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {Test} from "forge-std/Test.sol";

import {HybridValidator} from "../src/HybridValidator.sol";
import {HybridCheck} from "../src/HybridCheck.sol";
import {ISecondCheck} from "../src/ISecondCheck.sol";
import {StandInCheck, FaultyCheck} from "./StandInCheck.sol";
import {P256Validator} from "agent-keys/P256Validator.sol";

import {Kernel} from "kernel/src/Kernel.sol";
import {KernelFactory} from "kernel/src/factory/KernelFactory.sol";
import {IEntryPoint} from "kernel/src/interfaces/IEntryPoint.sol";
import {IHook, IModule, IValidator} from "kernel/src/interfaces/IERC7579Modules.sol";
import {PackedUserOperation} from "kernel/src/interfaces/PackedUserOperation.sol";
import {ExecMode, ValidationId} from "kernel/src/types/Types.sol";
import {
    SIG_VALIDATION_SUCCESS_UINT,
    SIG_VALIDATION_FAILED_UINT,
    ERC1271_MAGICVALUE,
    ERC1271_INVALID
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

/// The mechanism of the hybrid: both signatures, or nothing.
///  - unit: the validator against a P-256 key and a key of the stand-in second scheme
///  - the drill: one account, through the EntryPoint and Kernel, moved from the P-256
///    validator to the hybrid and on to a second instance of it, its address unchanged
contract HybridValidatorTest is Test {
    uint256 internal constant N = 0xFFFFFFFF00000000FFFFFFFFFFFFFFFFBCE6FAADA7179E84F3B9CAC2FC632551;
    uint256 internal constant PRIV = 0xA11CE000000000000000000000000000000000000000000000000000000000AA;
    uint256 internal constant OTHER = 0xB0B0000000000000000000000000000000000000000000000000000000000BB;
    // the second scheme's keys (the stand-in signs on secp256k1)
    uint256 internal constant SECOND = 0x5EC0;
    uint256 internal constant SECOND_OTHER = 0x07E4;

    StandInCheck internal check;
    HybridValidator internal validator;
    address internal account = makeAddr("account");
    bytes32 internal pkX;
    bytes32 internal pkY;

    function setUp() public {
        check = new StandInCheck();
        validator = new HybridValidator(check);
        (uint256 x, uint256 y) = vm.publicKeyP256(PRIV);
        pkX = bytes32(x);
        pkY = bytes32(y);
    }

    // --- helpers ---

    /// Low-s `(r, s)`, as agent-signer emits it.
    function _p256(uint256 priv, bytes32 digest) internal pure returns (bytes32 r, bytes32 s) {
        (r, s) = vm.signP256(priv, digest);
        if (uint256(s) > N / 2) s = bytes32(N - uint256(s));
    }

    function _secondKey(uint256 priv) internal pure returns (bytes memory) {
        return abi.encode(vm.addr(priv));
    }

    function _secondSig(uint256 priv, bytes32 digest) internal pure returns (bytes memory) {
        (uint8 v, bytes32 r, bytes32 s) = vm.sign(priv, digest);
        return abi.encode(r, s, uint256(v));
    }

    /// The hybrid's signature: `abi.encode(r, s, secondKey, secondSignature)`.
    function _sig(uint256 p256Priv, uint256 secondPriv, bytes32 digest) internal pure returns (bytes memory) {
        (bytes32 r, bytes32 s) = _p256(p256Priv, digest);
        return abi.encode(r, s, _secondKey(secondPriv), _secondSig(secondPriv, digest));
    }

    /// Install data for `acct` on `v`: both keys and the second key's signature of the install digest.
    function _installData(HybridValidator v, address acct, uint256 p256Priv, uint256 secondPriv)
        internal
        view
        returns (bytes memory)
    {
        (uint256 x, uint256 y) = vm.publicKeyP256(p256Priv);
        bytes memory secondKey = _secondKey(secondPriv);
        bytes32 digest = v.installDigest(acct, bytes32(x), bytes32(y), keccak256(secondKey));
        return abi.encode(bytes32(x), bytes32(y), secondKey, _secondSig(secondPriv, digest));
    }

    function _install(address acct) internal {
        bytes memory data = _installData(validator, acct, PRIV, SECOND);
        vm.prank(acct);
        validator.onInstall(data);
    }

    function _validate(address acct, bytes32 hash, bytes memory sig) internal returns (uint256) {
        PackedUserOperation memory op;
        op.sender = acct;
        op.signature = sig;
        vm.prank(acct);
        return validator.validateUserOp(op, hash);
    }

    // --- install ---

    function test_install_storesBothKeys() public {
        _install(account);
        (bytes32 x, bytes32 y, bytes32 second) = validator.keys(account);
        assertEq(x, pkX);
        assertEq(y, pkY);
        assertEq(second, keccak256(_secondKey(SECOND)));
        assertTrue(validator.isInitialized(account));
    }

    function test_install_refusesAP256PointOffTheCurve() public {
        bytes memory secondKey = _secondKey(SECOND);
        bytes32 digest = validator.installDigest(account, bytes32(0), pkY, keccak256(secondKey));
        vm.prank(account);
        vm.expectRevert(HybridCheck.InvalidPublicKey.selector);
        validator.onInstall(abi.encode(bytes32(0), pkY, secondKey, _secondSig(SECOND, digest)));
    }

    function test_install_refusesNoSecondKey() public {
        vm.prank(account);
        vm.expectRevert(HybridCheck.InvalidSecondKey.selector);
        validator.onInstall(abi.encode(pkX, pkY, bytes(""), bytes("")));
    }

    /// A second key that did not sign for this install would lock the account it becomes root of:
    /// a key nobody holds, a signature made for another account, or for another P-256 key.
    function test_install_refusesASecondKeyThatDidNotSignForIt() public {
        bytes memory secondKey = _secondKey(SECOND);
        bytes32 digest = validator.installDigest(account, pkX, pkY, keccak256(secondKey));

        // signed by another key
        vm.prank(account);
        vm.expectRevert(HybridCheck.SecondKeyDidNotSign.selector);
        validator.onInstall(abi.encode(pkX, pkY, secondKey, _secondSig(SECOND_OTHER, digest)));

        // signed for another account
        bytes32 forOther = validator.installDigest(makeAddr("other"), pkX, pkY, keccak256(secondKey));
        vm.prank(account);
        vm.expectRevert(HybridCheck.SecondKeyDidNotSign.selector);
        validator.onInstall(abi.encode(pkX, pkY, secondKey, _secondSig(SECOND, forOther)));

        // signed beside another P-256 key
        (uint256 ox, uint256 oy) = vm.publicKeyP256(OTHER);
        bytes32 withOther = validator.installDigest(account, bytes32(ox), bytes32(oy), keccak256(secondKey));
        vm.prank(account);
        vm.expectRevert(HybridCheck.SecondKeyDidNotSign.selector);
        validator.onInstall(abi.encode(pkX, pkY, secondKey, _secondSig(SECOND, withOther)));

        // signed for another instance of the validator
        HybridValidator elsewhere = new HybridValidator(check);
        bytes32 there = elsewhere.installDigest(account, pkX, pkY, keccak256(secondKey));
        vm.prank(account);
        vm.expectRevert(HybridCheck.SecondKeyDidNotSign.selector);
        validator.onInstall(abi.encode(pkX, pkY, secondKey, _secondSig(SECOND, there)));
    }

    function test_install_twiceReverts() public {
        _install(account);
        bytes memory data = _installData(validator, account, PRIV, SECOND);
        vm.prank(account);
        vm.expectRevert(abi.encodeWithSelector(IModule.AlreadyInitialized.selector, account));
        validator.onInstall(data);
    }

    function test_uninstall_clearsBothKeys() public {
        _install(account);
        bytes32 h = keccak256("userOp");
        vm.prank(account);
        validator.onUninstall("");
        assertFalse(validator.isInitialized(account));
        assertEq(_validate(account, h, _sig(PRIV, SECOND, h)), SIG_VALIDATION_FAILED_UINT);
    }

    function test_constructor_refusesACheckWithoutCode() public {
        vm.expectRevert(HybridCheck.NoSecondCheck.selector);
        new HybridValidator(ISecondCheck(makeAddr("nothing here")));
    }

    // --- both signatures, or nothing ---

    function test_bothSignaturesPass() public {
        _install(account);
        bytes32 h = keccak256("userOp");
        assertEq(_validate(account, h, _sig(PRIV, SECOND, h)), SIG_VALIDATION_SUCCESS_UINT);
    }

    /// Each half alone is refused: the P-256 key with another second key's signature, and the
    /// second key with another P-256 key's signature.
    function test_oneValidSignatureIsNotEnough() public {
        _install(account);
        bytes32 h = keccak256("userOp");

        // the right P-256 signature; the second signature by a key that is not the account's,
        // presented under the account's registered second key
        (bytes32 r, bytes32 s) = _p256(PRIV, h);
        bytes memory forged = abi.encode(r, s, _secondKey(SECOND), _secondSig(SECOND_OTHER, h));
        assertEq(_validate(account, h, forged), SIG_VALIDATION_FAILED_UINT);

        // the same, presented under the forger's own second key: it is not the one the account registered
        assertEq(_validate(account, h, _sig(PRIV, SECOND_OTHER, h)), SIG_VALIDATION_FAILED_UINT);

        // the right second signature; the P-256 signature by another key
        assertEq(_validate(account, h, _sig(OTHER, SECOND, h)), SIG_VALIDATION_FAILED_UINT);

        // the P-256 signature alone, as the present validator takes it
        assertEq(_validate(account, h, abi.encodePacked(r, s)), SIG_VALIDATION_FAILED_UINT);
    }

    function test_bothSignaturesOfAnotherHashAreRefused() public {
        _install(account);
        bytes32 h = keccak256("userOp");
        assertEq(_validate(account, keccak256("other"), _sig(PRIV, SECOND, h)), SIG_VALIDATION_FAILED_UINT);
    }

    /// The second signature of another hash beside the right P-256 one, and the reverse.
    function test_theTwoSignaturesAreOfTheSameHash() public {
        _install(account);
        bytes32 h = keccak256("userOp");
        bytes32 other = keccak256("other");
        (bytes32 r, bytes32 s) = _p256(PRIV, h);
        assertEq(
            _validate(account, h, abi.encode(r, s, _secondKey(SECOND), _secondSig(SECOND, other))),
            SIG_VALIDATION_FAILED_UINT
        );
        (r, s) = _p256(PRIV, other);
        assertEq(
            _validate(account, h, abi.encode(r, s, _secondKey(SECOND), _secondSig(SECOND, h))),
            SIG_VALIDATION_FAILED_UINT
        );
    }

    function test_anAccountWithoutKeysIsRefused() public {
        bytes32 h = keccak256("userOp");
        assertEq(_validate(account, h, _sig(PRIV, SECOND, h)), SIG_VALIDATION_FAILED_UINT);
    }

    /// A signature that does not decode is a refusal, never a revert: an operation with one
    /// must fail validation, not abort the bundle's simulation in some other way.
    function test_aMalformedSignatureIsRefusedNotReverted() public {
        _install(account);
        bytes32 h = keccak256("userOp");
        bytes memory good = _sig(PRIV, SECOND, h);
        assertEq(_validate(account, h, ""), SIG_VALIDATION_FAILED_UINT);
        assertEq(_validate(account, h, new bytes(191)), SIG_VALIDATION_FAILED_UINT);
        assertEq(_validate(account, h, new bytes(192)), SIG_VALIDATION_FAILED_UINT);
        // the key's offset past the end; the signature's length larger than what is left
        (bytes32 r, bytes32 s) = _p256(PRIV, h);
        assertEq(
            _validate(account, h, abi.encodePacked(r, s, uint256(1 << 255), uint256(128), uint256(0), uint256(0))),
            SIG_VALIDATION_FAILED_UINT
        );
        assertEq(
            _validate(account, h, abi.encodePacked(r, s, uint256(128), uint256(160), uint256(0), type(uint256).max)),
            SIG_VALIDATION_FAILED_UINT
        );
        // cut short by one byte
        bytes memory cut = new bytes(good.length - 1);
        for (uint256 i; i < cut.length; ++i) {
            cut[i] = good[i];
        }
        assertEq(_validate(account, h, cut), SIG_VALIDATION_FAILED_UINT);
    }

    /// Any bytes at all: never a revert, and never accepted unless they are the two signatures.
    function testFuzz_arbitraryBytesAreRefusedNotReverted(bytes memory junk, bytes32 h) public {
        _install(account);
        assertEq(_validate(account, h, junk), SIG_VALIDATION_FAILED_UINT);
    }

    /// One flipped bit anywhere in a good signature refuses it, without a revert.
    function testFuzz_aFlippedBitRefuses(uint256 where, uint8 bit) public {
        _install(account);
        bytes32 h = keccak256("userOp");
        bytes memory sig = _sig(PRIV, SECOND, h);
        where = bound(where, 0, sig.length - 1);
        // the padding of the stand-in's key (an address in a word) and of its `v` is not part of either signature
        bytes memory flipped = bytes.concat(sig);
        flipped[where] = bytes1(uint8(flipped[where]) ^ (uint8(1) << (bit % 8)));
        uint256 answer = _validate(account, h, flipped);
        if (answer == SIG_VALIDATION_SUCCESS_UINT) {
            // only where the flipped byte is one the encoding does not read: the tail padding of a `bytes`
            assertEq(
                keccak256(_reencoded(flipped)), keccak256(_reencoded(sig)), "a signature that differs was accepted"
            );
        }
    }

    /// The four fields of a hybrid signature, encoded again: equal for two inputs that differ in padding only.
    function _reencoded(bytes memory sig) internal pure returns (bytes memory) {
        (bytes32 r, bytes32 s, bytes memory k, bytes memory g) = abi.decode(sig, (bytes32, bytes32, bytes, bytes));
        return abi.encode(r, s, k, g);
    }

    /// A second check that reverts, or answers with a word that is not `true`, refuses; it does not revert.
    function test_aFaultySecondCheckRefuses() public {
        bytes32 h = keccak256("userOp");
        for (uint256 i; i < 2; ++i) {
            HybridValidator faulty = new HybridValidator(new FaultyCheck(i == 0));
            // its keys written directly: such a check lets no install through
            bytes32 slot = keccak256(abi.encode(account, uint256(0)));
            vm.store(address(faulty), slot, pkX);
            vm.store(address(faulty), bytes32(uint256(slot) + 1), pkY);
            vm.store(address(faulty), bytes32(uint256(slot) + 2), keccak256(_secondKey(SECOND)));
            assertTrue(faulty.isInitialized(account));
            PackedUserOperation memory op;
            op.sender = account;
            op.signature = _sig(PRIV, SECOND, h);
            vm.prank(account);
            assertEq(faulty.validateUserOp(op, h), SIG_VALIDATION_FAILED_UINT);
        }
    }

    // --- ERC-1271 ---

    function test_erc1271_bothSignaturesOrNothing() public {
        _install(account);
        bytes32 h = keccak256("message");
        vm.startPrank(account);
        assertEq(validator.isValidSignatureWithSender(address(this), h, _sig(PRIV, SECOND, h)), ERC1271_MAGICVALUE);
        assertEq(validator.isValidSignatureWithSender(address(this), h, _sig(OTHER, SECOND, h)), ERC1271_INVALID);
        assertEq(validator.isValidSignatureWithSender(address(this), h, _sig(PRIV, SECOND_OTHER, h)), ERC1271_INVALID);
        vm.stopPrank();
    }

    // --- the drill: one account, P-256 → hybrid → a second instance, through EntryPoint and Kernel ---

    IEntryPoint internal entryPoint;
    Counter internal counter;

    function _op(address acct, bytes memory callData) internal view returns (PackedUserOperation memory op) {
        op = PackedUserOperation({
            sender: acct,
            nonce: entryPoint.getNonce(acct, 0), // key 0: the root validator
            initCode: hex"",
            callData: callData,
            accountGasLimits: bytes32((uint256(2_000_000) << 128) | uint256(2_000_000)),
            preVerificationGas: 100_000,
            gasFees: bytes32((uint256(1 gwei) << 128) | uint256(1 gwei)),
            paymasterAndData: hex"",
            signature: hex""
        });
    }

    function _send(PackedUserOperation memory op) internal {
        PackedUserOperation[] memory ops = new PackedUserOperation[](1);
        ops[0] = op;
        entryPoint.handleOps(ops, payable(makeAddr("bundler")));
    }

    function _selfCall(address acct, bytes memory data) internal pure returns (bytes memory) {
        return
            abi.encodeWithSelector(
                Kernel.execute.selector, ExecMode.wrap(bytes32(0)), ExecLib.encodeSingle(acct, 0, data)
            );
    }

    function _increment() internal view returns (bytes memory) {
        return abi.encodeWithSelector(
            Kernel.execute.selector,
            ExecMode.wrap(bytes32(0)),
            ExecLib.encodeSingle(address(counter), 0, abi.encodeWithSelector(Counter.increment.selector))
        );
    }

    /// `changeRootValidator(v, no hook, install data, "")`: Kernel installs `v` with the data and makes it root.
    function _moveRootTo(address acct, HybridValidator v, uint256 p256Priv, uint256 secondPriv)
        internal
        view
        returns (bytes memory)
    {
        return _selfCall(
            acct,
            abi.encodeWithSelector(
                Kernel.changeRootValidator.selector,
                ValidatorLib.validatorToIdentifier(IValidator(address(v))),
                IHook(address(1)),
                _installData(v, acct, p256Priv, secondPriv),
                hex""
            )
        );
    }

    function test_drill_anAccountMovesFromP256ToTheHybridAndOn() public {
        entryPoint = IEntryPoint(EntryPointLib.deploy());
        Kernel impl = new Kernel(entryPoint);
        KernelFactory factory = new KernelFactory(address(impl));
        counter = new Counter();

        // an account as they are created today: the P-256 validator its root
        P256Validator present = new P256Validator();
        bytes memory initData = abi.encodeWithSelector(
            Kernel.initialize.selector,
            ValidatorLib.validatorToIdentifier(IValidator(address(present))),
            IHook(address(0)),
            abi.encode(pkX, pkY),
            hex"",
            new bytes[](0)
        );
        address acct = factory.createAccount(initData, bytes32(0));
        vm.deal(acct, 10 ether);

        PackedUserOperation memory op = _op(acct, _increment());
        (bytes32 r, bytes32 s) = _p256(PRIV, entryPoint.getUserOpHash(op));
        op.signature = abi.encodePacked(r, s);
        _send(op);
        assertEq(counter.count(), 1, "the account works on P-256");

        // 1. the owner's one operation, signed with the present key alone: the hybrid installed and made root
        op = _op(acct, _moveRootTo(acct, validator, PRIV, SECOND));
        (r, s) = _p256(PRIV, entryPoint.getUserOpHash(op));
        op.signature = abi.encodePacked(r, s);
        _send(op);
        assertTrue(validator.isInitialized(acct));
        assertEq(
            ValidationId.unwrap(Kernel(payable(acct)).rootValidator()),
            ValidationId.unwrap(ValidatorLib.validatorToIdentifier(IValidator(address(validator)))),
            "the hybrid is root"
        );
        assertEq(acct, factory.getAddress(initData, bytes32(0)), "the same address");

        // 2. the P-256 signature alone no longer moves the account
        op = _op(acct, _increment());
        (r, s) = _p256(PRIV, entryPoint.getUserOpHash(op));
        op.signature = abi.encodePacked(r, s);
        PackedUserOperation[] memory ops = new PackedUserOperation[](1);
        ops[0] = op;
        vm.expectRevert();
        entryPoint.handleOps(ops, payable(makeAddr("bundler")));
        // nor the P-256 signature with a second signature by a key that is not the account's
        op.signature = _sig(PRIV, SECOND_OTHER, entryPoint.getUserOpHash(op));
        ops[0] = op;
        vm.expectRevert();
        entryPoint.handleOps(ops, payable(makeAddr("bundler")));
        assertEq(counter.count(), 1);

        // 3. both signatures do
        op = _op(acct, _increment());
        op.signature = _sig(PRIV, SECOND, entryPoint.getUserOpHash(op));
        _send(op);
        assertEq(counter.count(), 2, "the account works on both signatures");

        // 4. the present validator is taken off the account, by an operation of both signatures:
        // left installed, it is a door that needs the P-256 key alone
        op = _op(
            acct,
            _selfCall(
                acct,
                abi.encodeWithSelector(
                    Kernel.uninstallValidation.selector,
                    ValidatorLib.validatorToIdentifier(IValidator(address(present))),
                    hex"",
                    hex""
                )
            )
        );
        op.signature = _sig(PRIV, SECOND, entryPoint.getUserOpHash(op));
        _send(op);
        assertFalse(present.isInitialized(acct), "the P-256 validator holds no key of the account");

        // 5. and on: another instance of the hybrid, with another second check and new keys, by the same step
        HybridValidator next = new HybridValidator(new StandInCheck());
        op = _op(acct, _moveRootTo(acct, next, OTHER, SECOND_OTHER));
        op.signature = _sig(PRIV, SECOND, entryPoint.getUserOpHash(op));
        _send(op);
        assertEq(
            ValidationId.unwrap(Kernel(payable(acct)).rootValidator()),
            ValidationId.unwrap(ValidatorLib.validatorToIdentifier(IValidator(address(next)))),
            "the next instance is root"
        );
        // the keys of the first instance no longer move the account as root; those of the next do
        op = _op(acct, _increment());
        op.signature = _sig(PRIV, SECOND, entryPoint.getUserOpHash(op));
        ops[0] = op;
        vm.expectRevert();
        entryPoint.handleOps(ops, payable(makeAddr("bundler")));
        op.signature = _sig(OTHER, SECOND_OTHER, entryPoint.getUserOpHash(op));
        _send(op);
        assertEq(counter.count(), 3, "the account works on the next instance's keys");
        assertEq(acct, factory.getAddress(initData, bytes32(0)), "the same address, three validators later");
        assertGt(acct.balance, 9 ether, "its funds with it");
    }
}
