// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {P256Signer} from "../src/P256Signer.sol";
import {PackedUserOperation} from "kernel/src/interfaces/PackedUserOperation.sol";
import {P256ProofBase} from "./P256ProofBase.sol";
import {deployed} from "./Deployed.sol";

/// The signer's whole state machine, proven with Kontrol and Halmos (#663,
/// item C). It keeps one key for each permission of each account, and counts
/// an account's permissions that use it. The precompile is trusted, and
/// answers here as `P256ValidatorProof.t.sol` says: yes to one question, or
/// to everything in the statements about what is refused before it is asked.
///
/// - `check_install`: taken exactly when x is not 0 and the point is on the
///   curve; then both words are stored under the permission and it is
///   counted, and otherwise nothing changes;
/// - `check_install_knownPoints`: refused are the curve's point with x = 0
///   (#577) and a point of the curve with x or y written past the prime;
/// - `check_install_length`: data that is not the id and two words is refused;
/// - `check_install_once`: a second install under the same id changes nothing;
/// - `check_uninstall`: both words are cleared and the permission is uncounted,
///   at any count but 0 (a stored key was counted), and another key can
///   follow;
/// - `check_uninstall_withoutKey`: refused where there is no key, the count
///   as it was;
/// - `check_twoPermissions`: two permissions of an account have each their
///   key and are counted each, and the removal of one leaves the other's;
/// - `check_operation`: an operation is accepted exactly when s is in the
///   lower half and the precompile accepts; the key is as it was;
/// - `check_erc1271`: the same of an ERC-1271 request, whoever asks;
/// - `check_signature_length`: a signature that is not 64 bytes is refused;
/// - `check_noKey`: a permission without a key accepts nothing;
/// - `check_isolation`: a signature is judged under the key of the permission
///   named and of the account that calls: not under another permission's, not
///   under another account's of the same id, whatever account the operation names.
///
/// `check_uninstall`, `check_operation` and `check_erc1271` are about any stored
/// words with x not 0, which is more than any key an install takes.
///
/// SCOPE. As in `P256ValidatorProof.t.sol`. Ids are any words: Kernel passes
/// four bytes, left-aligned. That two ids are two places in storage rests on
/// the provers' assumption that the hash has no collisions, and for a key's
/// second word that one hash is not another plus 1 (`docs/FUZZING.md`).
contract SignerAccount {
    function install(P256Signer v, bytes calldata data) external {
        v.onInstall(data);
    }

    function uninstall(P256Signer v, bytes32 id) external {
        v.onUninstall(abi.encode(id));
    }

    function validate(P256Signer v, bytes32 id, PackedUserOperation calldata op, bytes32 hash)
        external
        returns (uint256)
    {
        return v.checkUserOpSignature(id, op, hash);
    }

    function ask(P256Signer v, bytes32 id, address sender, bytes32 hash, bytes calldata sig)
        external
        view
        returns (bytes4)
    {
        return v.checkSignature(id, sender, hash, sig);
    }
}

contract P256SignerProof is P256ProofBase {
    P256Signer internal signer;
    SignerAccount internal account;
    SignerAccount internal other;

    function setUp() public virtual {
        signer = P256Signer(deployed("P256Signer"));
        account = new SignerAccount();
        other = new SignerAccount();
        _placePrecompile();
    }

    /// Whether the account's install of this data was taken.
    function _install(SignerAccount who, bytes memory data) internal returns (bool ok) {
        (ok,) = address(who).call(abi.encodeCall(SignerAccount.install, (signer, data)));
    }

    function _uninstall(SignerAccount who, bytes32 id) internal returns (bool ok) {
        (ok,) = address(who).call(abi.encodeCall(SignerAccount.uninstall, (signer, id)));
    }

    /// The permission holds this key and the account has this count: written and not installed,
    /// as in `P256ValidatorProof`.
    function _hold(SignerAccount who, bytes32 id, bytes32 x, bytes32 y, uint256 count) internal {
        bytes32 slot = keccak256(abi.encode(address(who), keccak256(abi.encode(id, uint256(0))))); // publicKeys: slot 0
        vm.store(address(signer), slot, x);
        vm.store(address(signer), bytes32(uint256(slot) + 1), y);
        vm.store(address(signer), keccak256(abi.encode(address(who), uint256(1))), bytes32(count)); // usedIds: slot 1
        _assertKey(who, id, x, y);
        _assertCount(who, count);
    }

    function _assertKey(SignerAccount who, bytes32 id, bytes32 x, bytes32 y) internal view {
        (bytes32 kx, bytes32 ky) = signer.publicKeys(id, address(who));
        assert(kx == x);
        assert(ky == y);
    }

    function _assertCount(SignerAccount who, uint256 count) internal view {
        assert(signer.usedIds(address(who)) == count);
        assert(signer.isInitialized(address(who)) == (count != 0));
    }

    function _op(address sender, bytes memory signature) internal pure returns (PackedUserOperation memory op) {
        op.sender = sender;
        op.signature = signature;
    }

    // ------------------------------------------------------------- the key

    function check_install(bytes32 id, bytes32 x, bytes32 y) public {
        bool ok = _install(account, abi.encode(id, x, y));
        assert(ok == (x != 0 && _onCurve(x, y)));
        if (ok) _assertKey(account, id, x, y);
        else _assertKey(account, id, 0, 0);
        _assertCount(account, ok ? 1 : 0);
    }

    /// Without symbols for the points: a prover finds none of the curve by itself.
    function check_install_knownPoints(bytes32 id) public {
        assert(!_install(account, abi.encode(id, bytes32(0), X_ZERO_Y)));
        assert(!_install(account, abi.encode(id, P, X_ZERO_Y)));
        assert(!_install(account, abi.encode(id, Y_ONE_X, P + 1)));
        _assertKey(account, id, 0, 0);
        _assertCount(account, 0);
        assert(_install(account, abi.encode(id, Y_ONE_X, uint256(1))));
    }

    function check_install_length(bytes32 id, bytes32 more) public {
        bytes memory data = abi.encode(id, GX, GY);
        assert(!_install(account, ""));
        assert(!_install(account, abi.encodePacked(bytes31(id))));
        assert(!_install(account, abi.encode(id)));
        assert(!_install(account, abi.encodePacked(id, GX, bytes31(GY))));
        assert(!_install(account, abi.encodePacked(data, bytes1(more))));
        assert(!_install(account, abi.encodePacked(data, more)));
        _assertKey(account, id, 0, 0);
        _assertCount(account, 0);
        assert(_install(account, data));
    }

    function check_install_once(bytes32 id, bytes32 x, bytes32 y) public {
        assert(_install(account, abi.encode(id, GX, GY)));
        assert(!_install(account, abi.encode(id, G2X, G2Y))); // a key that would be taken
        assert(!_install(account, abi.encode(id, x, y)));
        _assertKey(account, id, GX, GY);
        _assertCount(account, 1);
    }

    function check_uninstall(bytes32 id, bytes32 x, bytes32 y, uint256 count) public {
        if (x == 0 || count == 0) return; // a stored key was counted
        _hold(account, id, x, y, count);
        assert(_uninstall(account, id));
        _assertKey(account, id, 0, 0);
        _assertCount(account, count - 1);
        assert(_install(account, abi.encode(id, G2X, G2Y)));
        _assertKey(account, id, G2X, G2Y);
        _assertCount(account, count);
    }

    function check_uninstall_withoutKey(bytes32 id, uint256 count) public {
        _hold(account, id, 0, 0, count);
        assert(!_uninstall(account, id));
        _assertKey(account, id, 0, 0);
        _assertCount(account, count);
    }

    function check_twoPermissions(bytes32 id, bytes32 id2) public {
        if (id == id2) return;
        assert(_install(account, abi.encode(id, GX, GY)));
        assert(_install(account, abi.encode(id2, G2X, G2Y)));
        _assertKey(account, id, GX, GY);
        _assertKey(account, id2, G2X, G2Y);
        _assertCount(account, 2);
        _assertCount(other, 0);
        assert(_uninstall(account, id2));
        _assertKey(account, id, GX, GY);
        _assertKey(account, id2, 0, 0);
        _assertCount(account, 1);
        assert(!_uninstall(account, id2));
        assert(_uninstall(account, id));
        _assertCount(account, 0);
    }

    // ------------------------------------------------------- the signature

    function check_operation(bytes32 id, bytes32 x, bytes32 y, bytes32 hash, bytes32 r, bytes32 s, bool yes) public {
        if (x == 0) return;
        _hold(account, id, x, y, 1);
        _precompileAccepts(yes, hash, r, s, x, y);
        uint256 answer = account.validate(signer, id, _op(address(account), abi.encodePacked(r, s)), hash);
        assert(answer == (yes && uint256(s) <= HALF_N ? 0 : 1));
        _assertKey(account, id, x, y);
        _assertCount(account, 1);
    }

    function check_erc1271(
        bytes32 id,
        bytes32 x,
        bytes32 y,
        address sender,
        bytes32 hash,
        bytes32 r,
        bytes32 s,
        bool yes
    ) public {
        if (x == 0) return;
        _hold(account, id, x, y, 1);
        _precompileAccepts(yes, hash, r, s, x, y);
        bytes4 answer = account.ask(signer, id, sender, hash, abi.encodePacked(r, s));
        assert(answer == (yes && uint256(s) <= HALF_N ? bytes4(0x1626ba7e) : bytes4(0xffffffff)));
    }

    function check_signature_length(bytes32 id, bytes32 hash, bytes32 r, bytes32 s, bytes32 more) public {
        assert(_install(account, abi.encode(id, GX, GY)));
        _precompileAcceptsAnything();
        bytes[5] memory wrong = [
            bytes(""),
            abi.encodePacked(r),
            abi.encodePacked(r, bytes31(s)),
            abi.encodePacked(r, s, bytes1(more)),
            abi.encodePacked(r, s, more)
        ];
        for (uint256 i; i < wrong.length; i++) {
            _assertRefused(account, id, address(account), hash, wrong[i]);
        }
    }

    function check_noKey(bytes32 id, bytes32 hash, bytes32 r, bytes32 s) public {
        _precompileAcceptsAnything();
        bytes memory sig = abi.encodePacked(r, s);
        _assertRefused(account, id, address(account), hash, sig);
        // nor after a key was there
        assert(_install(account, abi.encode(id, GX, GY)));
        assert(_uninstall(account, id));
        _assertRefused(account, id, address(account), hash, sig);
    }

    function check_isolation(bytes32 id, bytes32 id2, address named, bytes32 hash, bytes32 r, bytes32 s) public {
        if (id == id2) return;
        assert(_install(account, abi.encode(id, GX, GY)));
        assert(_install(account, abi.encode(id2, G2X, G2Y)));
        assert(_install(other, abi.encode(id, G2X, G2Y)));
        bytes memory sig = abi.encodePacked(r, s);
        // a signature under the key of the other permission, which is the other account's too
        _precompileAccepts(true, hash, r, s, G2X, G2Y);
        _assertRefused(account, id, named, hash, sig);
        // the other account's removal under the same id leaves this one's key, and what it judges
        assert(_uninstall(other, id));
        _assertKey(account, id, GX, GY);
        _assertCount(account, 2);
        _precompileAccepts(true, hash, r, s, GX, GY);
        assert(account.validate(signer, id, _op(named, sig), hash) == (uint256(s) <= HALF_N ? 0 : 1));
        _assertRefused(account, id2, named, hash, sig);
        _assertRefused(other, id, named, hash, sig);
    }

    /// Refused by both entries, without a revert.
    function _assertRefused(SignerAccount who, bytes32 id, address named, bytes32 hash, bytes memory sig) internal {
        assert(who.validate(signer, id, _op(named, sig), hash) == 1);
        assert(who.ask(signer, id, named, hash, sig) == bytes4(0xffffffff));
    }
}
