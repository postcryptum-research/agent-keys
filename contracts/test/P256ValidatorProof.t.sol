// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {P256Validator} from "../src/P256Validator.sol";
import {PackedUserOperation} from "kernel/src/interfaces/PackedUserOperation.sol";
import {Vm} from "forge-std/Vm.sol";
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
contract Account {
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

/// Stands at the precompile's address. Yes is the word 1; no is no data. It has
/// no function, since what it is asked begins with the hash and not with a
/// selector: a hash that began with one of its own would call that. The
/// statements write its slots.
contract Precompile {
    // Slot 0. 0: no to everything; 1: yes to the one question; 2: yes to everything
    uint256 internal mode;
    // Slots 1 to 5: hash, r, s, x, y
    bytes32[5] internal question;

    fallback() external {
        uint256 m = mode;
        bool yes = m == 2;
        if (m == 1 && msg.data.length == 160) {
            (bytes32 hash, bytes32 r, bytes32 s, bytes32 x, bytes32 y) =
                abi.decode(msg.data, (bytes32, bytes32, bytes32, bytes32, bytes32));
            yes = hash == question[0] && r == question[1] && s == question[2] && x == question[3] && y == question[4];
        }
        if (!yes) return;
        assembly {
            mstore(0, 1)
            return(0, 0x20)
        }
    }
}

contract P256ValidatorProof {
    Vm internal constant vm = Vm(address(uint160(uint256(keccak256("hevm cheat code")))));

    // The precompile's address (EIP-7951), and Solady's fallback verifier's
    address internal constant PRECOMPILE = address(0x100);
    address internal constant VERIFIER = 0x000000000000D01eA45F9eFD5c54f037Fa57Ea1a;

    // P-256: the field's prime, the coefficients a and b, and half of the order
    uint256 internal constant P = 0xffffffff00000001000000000000000000000000ffffffffffffffffffffffff;
    uint256 internal constant A = 0xffffffff00000001000000000000000000000000fffffffffffffffffffffffc;
    uint256 internal constant B = 0x5ac635d8aa3a93e7b3ebbd55769886bc651d06b0cc53b0f63bce3c3e27d2604b;
    uint256 internal constant HALF_N = 0x7fffffff800000007fffffffffffffffde737d56d38bcf4279dce5617e3192a8;
    /// The y of the curve's point with x = 0: a square root of b.
    bytes32 internal constant X_ZERO_Y = 0x66485c780e2f83d72433bd5d84a06bb6541c2af31dae871728bf856a174f93f4;
    /// The x of a point with y = 1, so that y + P is a word too.
    bytes32 internal constant Y_ONE_X = 0x6916fac45e568b6b9e2e2ecd611b282e5fcc40a3067d601057f879ce5a8a73cc;
    /// The curve's generator and its double, for the statements that need a key and not any key.
    bytes32 internal constant GX = 0x6b17d1f2e12c4247f8bce6e563a440f277037d812deb33a0f4a13945d898c296;
    bytes32 internal constant GY = 0x4fe342e2fe1a7f9b8ee7eb4a7c0f9e162bce33576b315ececbb6406837bf51f5;
    bytes32 internal constant G2X = 0x7cf27b188d034f7e8a52380304b51ac3c08969e277f21b35a60b48fc47669978;
    bytes32 internal constant G2Y = 0x07775510db8ed040293d9ac69f7430dbba7dade63ce982299e04b79d227873d1;

    P256Validator internal validator;
    Account internal account;
    Account internal other;

    function setUp() public virtual {
        validator = P256Validator(deployed("P256Validator"));
        account = new Account();
        other = new Account();
        _placePrecompile();
        vm.etch(VERIFIER, "");
    }

    function _placePrecompile() internal virtual {
        vm.etch(PRECOMPILE, address(new Precompile()).code);
    }

    /// x³ + a·x + b = y² in the field, both coordinates reduced.
    function _onCurve(bytes32 xw, bytes32 yw) internal pure returns (bool) {
        (uint256 x, uint256 y) = (uint256(xw), uint256(yw));
        if (x >= P || y >= P) return false;
        return mulmod(y, y, P) == addmod(addmod(mulmod(mulmod(x, x, P), x, P), mulmod(A, x, P), P), B, P);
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

    /// The precompile accepts this hash and signature under this key, if `yes`, and nothing else.
    function _precompileAccepts(bool yes, bytes32 hash, bytes32 r, bytes32 s, bytes32 x, bytes32 y) internal virtual {
        vm.store(PRECOMPILE, 0, bytes32(uint256(yes ? 1 : 0)));
        vm.store(PRECOMPILE, bytes32(uint256(1)), hash);
        vm.store(PRECOMPILE, bytes32(uint256(2)), r);
        vm.store(PRECOMPILE, bytes32(uint256(3)), s);
        vm.store(PRECOMPILE, bytes32(uint256(4)), x);
        vm.store(PRECOMPILE, bytes32(uint256(5)), y);
    }

    function _precompileAcceptsAnything() internal virtual {
        vm.store(PRECOMPILE, 0, bytes32(uint256(2)));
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

    function check_validate(bytes32 x, bytes32 y, bytes32 hash, bytes32 r, bytes32 s, bool yes) public {
        if (x == 0) return;
        _hold(account, x, y);
        _precompileAccepts(yes, hash, r, s, x, y);
        uint256 answer = account.validate(validator, _op(address(account), abi.encodePacked(r, s)), hash);
        assert(answer == (yes && uint256(s) <= HALF_N ? 0 : 1));
        _assertKey(account, x, y);
    }

    function check_erc1271(bytes32 x, bytes32 y, address sender, bytes32 hash, bytes32 r, bytes32 s, bool yes) public {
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

    function check_isolation(address named, bytes32 hash, bytes32 r, bytes32 s) public {
        assert(_install(account, abi.encode(GX, GY)));
        assert(_install(other, abi.encode(G2X, G2Y)));
        _assertKey(account, GX, GY);
        bytes memory sig = abi.encodePacked(r, s);
        // a signature under the other account's key, whatever account the operation names
        _precompileAccepts(true, hash, r, s, G2X, G2Y);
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
