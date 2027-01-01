// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {P256Validator} from "../src/P256Validator.sol";
import {PackedUserOperation} from "kernel/src/interfaces/PackedUserOperation.sol";
import {P256ValidatorProof, Account} from "./P256ValidatorProof.t.sol";
import {deployed} from "./Deployed.sol";

/// The cold recovery key, `P256RecoveryValidator`, proven with Kontrol and
/// Halmos (#663, item C): every statement of `P256ValidatorProof.t.sol`, on
/// this contract's own code, and those that differ:
///
/// - `check_erc1271`: a request to vouch for a signature is refused, whatever
///   the key, the signature and the precompile's answer;
/// - `check_validate`, `check_isolation`: as the account's root, an operation
///   is accepted exactly as `P256Validator` accepts it;
/// - `check_takeover`: before this contract is root, the call that makes it
///   root is accepted exactly when the precompile accepts the operation
///   (#816);
/// - `check_takeover_otherCall`: before it is root, a call with another hash
///   is refused, whatever the signature, at the takeover's length and at four
///   others.
///
/// SCOPE. As in `P256ValidatorProof.t.sol`. That two calls have not one hash
/// is assumed. That Kernel lets this validator make one call, and makes the
/// call's argument the root, is Kernel's (`AgentPermission.t.sol` runs both).
contract P256RecoveryProof is P256ValidatorProof {
    function setUp() public virtual override {
        validator = P256Validator(deployed("P256RecoveryValidator"));
        account = new Account();
        other = new Account();
        _placePrecompile();
    }

    /// The validator's id in Kernel: a validator's type, then its address.
    function _id() internal view returns (bytes21) {
        return bytes21(abi.encodePacked(bytes1(0x01), address(validator)));
    }

    /// The one call a recovery key may make before it is root.
    function _takeover() internal view returns (bytes memory) {
        return abi.encodeWithSignature("changeRootValidator(bytes21,address,bytes,bytes)", _id(), address(1), "", "");
    }

    function _call(bytes memory callData, bytes memory signature) internal view returns (PackedUserOperation memory op) {
        op = _op(address(account), signature);
        op.callData = callData;
    }

    function check_erc1271(bytes32 x, bytes32 y, address sender, bytes32 hash, bytes32 r, bytes32 s, bool yes)
        public
        virtual
        override
    {
        _hold(account, x, y);
        _precompileAccepts(yes, hash, r, s, x, y);
        assert(account.ask(validator, sender, hash, abi.encodePacked(r, s)) == bytes4(0xffffffff));
        _precompileAcceptsAnything();
        assert(account.ask(validator, sender, hash, abi.encodePacked(r, s)) == bytes4(0xffffffff));
    }

    // ------------------------------------------------------------- as root

    function check_validate(bytes32 x, bytes32 y, bytes32 hash, bytes32 r, bytes32 s, bool yes) public virtual override {
        account.setRoot(_id());
        super.check_validate(x, y, hash, r, s, yes);
    }

    function check_isolation(address named, bytes32 hash, bytes32 r, bytes32 s) public virtual override {
        account.setRoot(_id());
        super.check_isolation(named, hash, r, s);
    }

    // -------------------------------------------------------- the takeover

    function check_takeover(bytes32 x, bytes32 y, bytes21 root, bytes32 hash, bytes32 r, bytes32 s, bool yes) public {
        if (x == 0 || root == _id()) return;
        _hold(account, x, y);
        account.setRoot(root);
        _precompileAccepts(yes, hash, r, s, x, y);
        uint256 answer = account.validate(validator, _call(_takeover(), abi.encodePacked(r, s)), hash);
        assert(answer == (yes && uint256(s) <= HALF_N ? 0 : 1));
        _assertKey(account, x, y);
    }

    struct Other {
        bytes4 selector;
        bytes32 a;
        bytes32 b;
        bytes32 c;
        bytes32 d;
        bytes32 e;
        bytes32 f;
        bytes21 root;
        bytes32 hash;
    }

    function check_takeover_otherCall(Other calldata c) public {
        if (c.root == _id()) return;
        _hold(account, GX, GY);
        account.setRoot(c.root);
        _precompileAcceptsAnything();
        bytes memory takeover = _takeover();
        bytes memory call = abi.encodePacked(c.selector, c.a, c.b, c.c, c.d, c.e, c.f);
        assert(call.length == takeover.length);
        _assertOnlyTakeover(call, c.hash);
        _assertOnlyTakeover("", c.hash);
        _assertOnlyTakeover(abi.encodePacked(c.selector), c.hash);
        _assertOnlyTakeover(abi.encodePacked(takeover, bytes1(c.a)), c.hash);
        _assertOnlyTakeover(abi.encodePacked(takeover, c.a), c.hash);
    }

    /// Refused, if its hash is not the takeover's: that no other call has that hash is assumed.
    function _assertOnlyTakeover(bytes memory call, bytes32 hash) internal {
        if (keccak256(call) == keccak256(_takeover())) return;
        assert(account.validate(validator, _call(call, abi.encodePacked(GX, bytes32(HALF_N))), hash) == 1);
    }
}
