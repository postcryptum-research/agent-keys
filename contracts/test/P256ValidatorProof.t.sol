// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {P256Validator} from "../src/P256Validator.sol";
import {PackedUserOperation} from "kernel/src/interfaces/PackedUserOperation.sol";
import {P256ProofBase} from "./P256ProofBase.sol";
import {deployed} from "./Deployed.sol";

/// The validator's whole state machine, proven with Kontrol and Halmos (#663,
/// item C): what an install takes and stores, that a key is not written over,
/// what a removal leaves, whose key judges a signature, and that the answer
/// is the P-256 precompile's.
///
/// The precompile is the trusted base (EIP-7951 and RIP-7212 are the chain's
/// to hold), so nothing here says which signatures are valid. `Precompile`
/// stands at its address and answers yes to one question alone: the five
/// words a statement gives it, if the statement lets it answer yes at all.
/// Asked anything else, by a word swapped, a key of another account, a hash
/// of another operation, it answers no, as the real one does: with no data.
/// "Accepted exactly when the precompile accepts this hash and signature
/// under the installed key" is therefore a statement about the question the
/// validator asks. In the statements about what is refused before the
/// question it answers yes to everything, so that nothing but the
/// validator's own check refuses.
///
/// - `check_install`: taken exactly when x is not 0 and the point is on the
///   curve; then both words are stored, and otherwise nothing is;
/// - `check_install_knownPoints`: refused are the curve's point with x = 0
///   (#577) and a point of the curve with x or y written past the prime;
/// - `check_install_length`: data that is not two words is refused;
/// - `check_install_once`: a second install changes nothing;
/// - `check_uninstall`: both words are cleared, and another key can follow;
/// - `check_uninstall_withoutKey`: refused where there is no key;
/// - `check_validate`: an operation is accepted exactly when s is in the
///   lower half and the precompile accepts; the key is as it was;
/// - `check_erc1271`: the same of an ERC-1271 request, whoever asks;
/// - `check_signature_length`: a signature that is not 64 bytes is refused;
/// - `check_noKey`: an account without a key accepts nothing;
/// - `check_isolation`: an account's operation is judged under its own key,
///   whatever account the operation names, and another account's install
///   and removal leave that key alone.
///
/// `check_uninstall`, `check_validate` and `check_erc1271` are about any stored
/// words with x not 0, which is more than any key an install takes.
///
/// SCOPE. The curve's equation is written here in the order the contract
/// computes it: the prover holds the two to be one expression and knows
/// nothing of the curve. Solady's fallback verifier, which a chain without
/// the precompile may have, is not deployed here: the account at its address
/// is empty. Install data and signatures of other lengths are proven at the
/// lengths around the right one, with any content. Kernel's side, that it
/// calls the module as the account and heeds the answer, is not modelled.
/// The account answers which validation is its root, as Kernel does: the
/// recovery validator asks (`P256RecoveryProof.t.sol`), this one does not.
contract Account {
    bytes21 public rootValidator;

    function setRoot(bytes21 id) external {
        rootValidator = id;
    }

    function install(P256Validator v, bytes calldata data) external {
        v.onInstall(data);
    }

    function uninstall(P256Validator v) external {
        v.onUninstall("");
    }

    function validate(P256Validator v, PackedUserOperation calldata op, bytes32 hash) external returns (uint256) {
        return v.validateUserOp(op, hash);
    }

    function ask(P256Validator v, address sender, bytes32 hash, bytes calldata sig) external view returns (bytes4) {
        return v.isValidSignatureWithSender(sender, hash, sig);
    }
}

contract P256ValidatorProof is P256ProofBase {
    P256Validator internal validator;
    Account internal account;
    Account internal other;

    function setUp() public virtual {
        validator = P256Validator(deployed("P256Validator"));
        account = new Account();
        other = new Account();
        _placePrecompile();
    }

    /// Whether the account's install of this data was taken.
    function _install(Account who, bytes memory data) internal returns (bool ok) {
        (ok,) = address(who).call(abi.encodeCall(Account.install, (validator, data)));
    }

    function _uninstall(Account who) internal returns (bool ok) {
        (ok,) = address(who).call(abi.encodeCall(Account.uninstall, (validator)));
    }

    /// The account holds this key. Written and not installed: a prover finds no point on the
    /// curve by itself, so a statement about an installed key it does not know would be about
    /// nothing it can show. Any words with x not 0 are more than any key an install takes.
    function _hold(Account who, bytes32 x, bytes32 y) internal {
        bytes32 slot = keccak256(abi.encode(address(who), uint256(0))); // publicKeys is the contract's slot 0
        vm.store(address(validator), slot, x);
        vm.store(address(validator), bytes32(uint256(slot) + 1), y);
        _assertKey(who, x, y);
    }

    function _assertKey(Account who, bytes32 x, bytes32 y) internal view {
        (bytes32 kx, bytes32 ky) = validator.publicKeys(address(who));
        assert(kx == x);
        assert(ky == y);
        assert(validator.isInitialized(address(who)) == (x != 0));
    }

    function _op(address sender, bytes memory signature) internal pure returns (PackedUserOperation memory op) {
        op.sender = sender;
        op.signature = signature;
    }

    // ------------------------------------------------------------- the key

    function check_install(bytes32 x, bytes32 y) public {
        bool ok = _install(account, abi.encode(x, y));
        assert(ok == (x != 0 && _onCurve(x, y)));
        if (ok) _assertKey(account, x, y);
        else _assertKey(account, 0, 0);
    }

    /// Without symbols: a prover finds no point of the curve by itself, so a rule broken here
    /// would not show in `check_install`. The precompile refuses a key past the prime, which
    /// would lock the account out.
    function check_install_knownPoints() public {
        assert(_onCurve(0, X_ZERO_Y) && _onCurve(Y_ONE_X, bytes32(uint256(1))));
        assert(!_install(account, abi.encode(bytes32(0), X_ZERO_Y)));
        assert(!_install(account, abi.encode(P, X_ZERO_Y)));
        assert(!_install(account, abi.encode(Y_ONE_X, P + 1)));
        _assertKey(account, 0, 0);
        assert(_install(account, abi.encode(Y_ONE_X, uint256(1))));
    }

    function check_install_length(bytes32 more) public {
        // a key that is taken at the right length, one byte short, one byte over, and a word over
        bytes memory key = abi.encode(GX, GY);
        bytes memory short = abi.encodePacked(GX, bytes31(GY));
        assert(!_install(account, ""));
        assert(!_install(account, abi.encode(GX)));
        assert(!_install(account, short));
        assert(!_install(account, abi.encodePacked(key, bytes1(more))));
        assert(!_install(account, abi.encodePacked(key, more)));
        _assertKey(account, 0, 0);
        assert(_install(account, key));
    }

    function check_install_once(bytes32 x, bytes32 y) public {
        assert(_install(account, abi.encode(GX, GY)));
        assert(!_install(account, abi.encode(G2X, G2Y))); // a key that would be taken
        assert(!_install(account, abi.encode(x, y)));
        _assertKey(account, GX, GY);
    }

    function check_uninstall(bytes32 x, bytes32 y) public {
        if (x == 0) return;
        _hold(account, x, y);
        assert(_uninstall(account));
        _assertKey(account, 0, 0);
        assert(_install(account, abi.encode(G2X, G2Y)));
        _assertKey(account, G2X, G2Y);
    }

    function check_uninstall_withoutKey() public {
        assert(!_uninstall(account));
        _assertKey(account, 0, 0);
    }

    // ------------------------------------------------------- the signature

    function check_validate(bytes32 x, bytes32 y, bytes32 hash, bytes32 r, bytes32 s, bool yes) public virtual {
        if (x == 0) return;
        _hold(account, x, y);
        _precompileAccepts(yes, hash, r, s, x, y);
        uint256 answer = account.validate(validator, _op(address(account), abi.encodePacked(r, s)), hash);
        assert(answer == (yes && uint256(s) <= HALF_N ? 0 : 1));
        _assertKey(account, x, y);
    }

    function check_erc1271(bytes32 x, bytes32 y, address sender, bytes32 hash, bytes32 r, bytes32 s, bool yes)
        public
        virtual
    {
        if (x == 0) return;
        _hold(account, x, y);
        _precompileAccepts(yes, hash, r, s, x, y);
        bytes4 answer = account.ask(validator, sender, hash, abi.encodePacked(r, s));
        assert(answer == (yes && uint256(s) <= HALF_N ? bytes4(0x1626ba7e) : bytes4(0xffffffff)));
    }

    function check_signature_length(bytes32 hash, bytes32 r, bytes32 s, bytes32 more) public {
        assert(_install(account, abi.encode(GX, GY)));
        _precompileAcceptsAnything();
        bytes[5] memory wrong = [
            bytes(""),
            abi.encodePacked(r),
            abi.encodePacked(r, bytes31(s)),
            abi.encodePacked(r, s, bytes1(more)),
            abi.encodePacked(r, s, more)
        ];
        for (uint256 i; i < wrong.length; i++) {
            assert(account.validate(validator, _op(address(account), wrong[i]), hash) == 1);
            assert(account.ask(validator, address(0), hash, wrong[i]) == bytes4(0xffffffff));
        }
    }

    function check_noKey(bytes32 hash, bytes32 r, bytes32 s) public {
        _precompileAcceptsAnything();
        bytes memory sig = abi.encodePacked(r, s);
        assert(account.validate(validator, _op(address(account), sig), hash) == 1);
        assert(account.ask(validator, address(0), hash, sig) == bytes4(0xffffffff));
        // nor after a key was there
        assert(_install(account, abi.encode(GX, GY)));
        assert(_uninstall(account));
        assert(account.validate(validator, _op(address(account), sig), hash) == 1);
        assert(account.ask(validator, address(0), hash, sig) == bytes4(0xffffffff));
    }

    function check_isolation(address named, bytes32 hash, bytes32 r, bytes32 s) public virtual {
        assert(_install(account, abi.encode(GX, GY)));
        assert(_install(other, abi.encode(G2X, G2Y)));
        _assertKey(account, GX, GY);
        bytes memory sig = abi.encodePacked(r, s);
        // a signature under the other account's key, whatever account the operation names;
        // the other account by its own address: Kontrol takes `named` for neither (docs/FUZZING.md)
        _precompileAccepts(true, hash, r, s, G2X, G2Y);
        assert(account.validate(validator, _op(address(other), sig), hash) == 1);
        assert(account.ask(validator, address(other), hash, sig) == bytes4(0xffffffff));
        assert(account.validate(validator, _op(named, sig), hash) == 1);
        assert(account.ask(validator, named, hash, sig) == bytes4(0xffffffff));
        // the other account's removal leaves this one's key, and what it judges
        assert(_uninstall(other));
        _assertKey(account, GX, GY);
        _precompileAccepts(true, hash, r, s, GX, GY);
        assert(account.validate(validator, _op(named, sig), hash) == (uint256(s) <= HALF_N ? 0 : 1));
        assert(other.validate(validator, _op(named, sig), hash) == 1);
    }
}
