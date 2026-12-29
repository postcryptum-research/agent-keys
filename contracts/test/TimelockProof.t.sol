// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {TimelockedP256RecoveryValidator} from "../src/TimelockedP256RecoveryValidator.sol";
import {PackedUserOperation} from "kernel/src/interfaces/PackedUserOperation.sol";
import {ValidationId} from "kernel/src/types/Types.sol";
import {P256ProofBase} from "./P256ProofBase.sol";
import {deployed} from "./Deployed.sol";

/// The recovery key behind a delay, `TimelockedP256RecoveryValidator`, proven
/// with Kontrol and Halmos (#663, item C). The precompile is trusted, and
/// answers here as `P256ValidatorProof.t.sol` says: yes to one question, or
/// to everything in the statements about what is refused whatever it says.
///
/// The key and its delay:
/// - `check_install`: taken exactly when x is not 0, the point is on the
///   curve and the delay is between the instance's least and 30 days, on an
///   instance for a mainnet and on one for a rehearsal; then no recovery is
///   on record; otherwise nothing is stored;
/// - `check_install_knownPoints`, `check_install_length`,
///   `check_install_once`: as for the validator;
/// - `check_uninstall`: the key, the delay and a start on record are cleared,
///   the number of starts stays, and a key installed next has no start;
/// - `check_uninstall_withoutKey`: refused.
///
/// The start:
/// - `check_startHash`: the digest is the hash of the tag, the chain, this
///   contract, the account and the number of starts;
/// - `check_start`: it is taken exactly when no recovery that can still be used
///   is on record, s is in the lower half and the precompile accepts the digest
///   under the account's key; then the takeover is ready the delay from now and
///   the start is counted; otherwise nothing changes;
/// - `check_start_byAnyone`: the same signature is judged alike whoever sends it;
/// - `check_start_onceForASignature`: a signature that started one recovery
///   starts no other, however long after.
///
/// The takeover:
/// - `check_takeover`: before this contract is root, the call that makes it
///   root is accepted exactly when a start is on record and the precompile
///   accepts the operation; the answer is valid from the start's time until 7
///   days after it, and the start stays on record;
/// - `check_takeover_otherCall`: a call with another hash is refused, whatever
///   the signature, at the takeover's length and at four others;
/// - `check_takeover_afterDelay`: from the install to the takeover: valid no
///   sooner than the instance's least delay after the start;
/// - `check_root`: as root, an operation is accepted exactly when the
///   precompile accepts it; the first one accepted clears the start, so that
///   after the handover there is no takeover without a new one.
///
/// What is never accepted:
/// - `check_erc1271`: any ERC-1271 request, as root too;
/// - `check_signature_length`, `check_noKey`: by the start and by the
///   operations, as root too;
/// - `check_isolation`: a start and an operation are judged under the key of
///   the account started or calling, never of another, and another account's
///   start and removal leave this one's record.
///
/// SCOPE. As in `P256ValidatorProof.t.sol`. Times are of 40 bits, about 34,000
/// years. That two calls, or two starts, have not one hash is assumed. That the EntryPoint holds an operation to the time it is answered,
/// and that Kernel lets this validator make one call, is theirs
/// (`TimelockedRecovery.t.sol` runs both).
contract RecoveredAccount {
    ValidationId public rootValidator;

    function setRoot(ValidationId id) external {
        rootValidator = id;
    }

    function install(TimelockedP256RecoveryValidator v, bytes calldata data) external {
        v.onInstall(data);
    }

    function uninstall(TimelockedP256RecoveryValidator v) external {
        v.onUninstall("");
    }

    function validate(TimelockedP256RecoveryValidator v, PackedUserOperation calldata op, bytes32 hash)
        external
        returns (uint256)
    {
        return v.validateUserOp(op, hash);
    }

    function ask(TimelockedP256RecoveryValidator v, address sender, bytes32 hash, bytes calldata sig)
        external
        pure
        returns (bytes4)
    {
        return v.isValidSignatureWithSender(sender, hash, sig);
    }
}

contract TimelockProof is P256ProofBase {
    uint256 internal constant WINDOW = 7 days;
    uint256 internal constant MAX_DELAY = 30 days;

    /// An instance for a mainnet, whose least delay is a day, and one for a rehearsal, with ten minutes.
    TimelockedP256RecoveryValidator internal live;
    TimelockedP256RecoveryValidator internal rehearsal;
    RecoveredAccount internal account;
    RecoveredAccount internal other;

    function setUp() public virtual {
        live = TimelockedP256RecoveryValidator(deployed("TimelockedP256RecoveryValidator", abi.encode(false)));
        rehearsal = TimelockedP256RecoveryValidator(deployed("TimelockedP256RecoveryValidator", abi.encode(true)));
        account = new RecoveredAccount();
        other = new RecoveredAccount();
        _placePrecompile();
    }

    /// Whether the account's install of this data was taken.
    function _install(TimelockedP256RecoveryValidator v, RecoveredAccount who, bytes memory data)
        internal
        returns (bool ok)
    {
        (ok,) = address(who).call(abi.encodeCall(RecoveredAccount.install, (v, data)));
    }

    function _uninstall(RecoveredAccount who) internal returns (bool ok) {
        (ok,) = address(who).call(abi.encodeCall(RecoveredAccount.uninstall, (live)));
    }

    function _start(RecoveredAccount who, bytes memory signature) internal returns (bool ok) {
        (ok,) = address(live).call(abi.encodeCall(live.start, (address(who), signature)));
    }

    /// The account's record is this: written and not installed, as in `P256ValidatorProof`.
    function _hold(RecoveredAccount who, bytes32 x, bytes32 y, uint48 delay, uint48 readyAt, uint256 starts) internal {
        uint256 slot = uint256(keccak256(abi.encode(address(who), uint256(0)))); // _recoveries: slot 0
        vm.store(address(live), bytes32(slot), x);
        vm.store(address(live), bytes32(slot + 1), y);
        vm.store(address(live), bytes32(slot + 2), bytes32(uint256(delay) | uint256(readyAt) << 48));
        vm.store(address(live), keccak256(abi.encode(address(who), uint256(1))), bytes32(starts)); // starts: slot 1
        _assertRecord(who, x, y, delay, readyAt, starts);
    }

    function _assertRecord(RecoveredAccount who, bytes32 x, bytes32 y, uint48 delay, uint48 readyAt, uint256 starts)
        internal
        view
    {
        (bytes32 kx, bytes32 ky) = live.publicKeys(address(who));
        assert(kx == x);
        assert(ky == y);
        (uint48 d, uint48 from, uint48 until) = live.recovery(address(who));
        assert(d == delay);
        assert(from == readyAt);
        assert(until == (readyAt == 0 ? 0 : uint256(readyAt) + WINDOW));
        assert(live.starts(address(who)) == starts);
        assert(live.isInitialized(address(who)) == (x != 0));
    }

    /// The validator's id in Kernel: a validator's type, then its address.
    function _id() internal view returns (ValidationId) {
        return ValidationId.wrap(bytes21(abi.encodePacked(bytes1(0x01), address(live))));
    }

    /// The one call a recovery key may make before it is root.
    function _takeover() internal view returns (bytes memory) {
        return abi.encodeWithSignature("changeRootValidator(bytes21,address,bytes,bytes)", _id(), address(1), "", "");
    }

    function _op(address sender, bytes memory callData, bytes memory signature)
        internal
        pure
        returns (PackedUserOperation memory op)
    {
        op.sender = sender;
        op.callData = callData;
        op.signature = signature;
    }

    // ------------------------------------------------------------- the key

    function check_install(bool rehearsed, bytes32 x, bytes32 y, uint256 delay) public {
        TimelockedP256RecoveryValidator v = rehearsed ? rehearsal : live;
        bool ok = _install(v, account, abi.encode(x, y, delay));
        assert(ok == (x != 0 && _onCurve(x, y) && delay >= (rehearsed ? 10 minutes : 1 days) && delay <= MAX_DELAY));
        (bytes32 kx, bytes32 ky) = v.publicKeys(address(account));
        (uint48 d, uint48 from, uint48 until) = v.recovery(address(account));
        assert(kx == (ok ? x : bytes32(0)));
        assert(ky == (ok ? y : bytes32(0)));
        assert(d == (ok ? delay : 0));
        assert(from == 0 && until == 0);
    }

    /// Without symbols for the points: a prover finds none of the curve by itself.
    function check_install_knownPoints() public {
        assert(!_install(live, account, abi.encode(bytes32(0), X_ZERO_Y, 1 days)));
        assert(!_install(live, account, abi.encode(P, X_ZERO_Y, 1 days)));
        assert(!_install(live, account, abi.encode(Y_ONE_X, P + 1, 1 days)));
        _assertRecord(account, 0, 0, 0, 0, 0);
        assert(_install(live, account, abi.encode(Y_ONE_X, uint256(1), 1 days)));
    }

    function check_install_length(bytes32 more) public {
        bytes memory data = abi.encode(GX, GY, 1 days);
        assert(!_install(live, account, ""));
        assert(!_install(live, account, abi.encode(GX, GY)));
        assert(!_install(live, account, abi.encodePacked(GX, GY, bytes31(uint248(1 days)))));
        assert(!_install(live, account, abi.encodePacked(data, bytes1(more))));
        assert(!_install(live, account, abi.encodePacked(data, more)));
        _assertRecord(account, 0, 0, 0, 0, 0);
        assert(_install(live, account, data));
    }

    function check_install_once(bytes32 x, bytes32 y, uint256 delay) public {
        assert(_install(live, account, abi.encode(GX, GY, 2 days)));
        assert(!_install(live, account, abi.encode(G2X, G2Y, 3 days))); // a key that would be taken
        assert(!_install(live, account, abi.encode(x, y, delay)));
        _assertRecord(account, GX, GY, 2 days, 0, 0);
    }

    function check_uninstall(bytes32 x, bytes32 y, uint48 delay, uint40 readyAt, uint256 starts) public {
        if (x == 0) return;
        _hold(account, x, y, delay, readyAt, starts);
        assert(_uninstall(account));
        _assertRecord(account, 0, 0, 0, 0, starts);
        assert(_install(live, account, abi.encode(G2X, G2Y, 3 days)));
        _assertRecord(account, G2X, G2Y, 3 days, 0, starts);
    }

    function check_uninstall_withoutKey(uint256 starts) public {
        _hold(account, 0, 0, 0, 0, starts);
        assert(!_uninstall(account));
        _assertRecord(account, 0, 0, 0, 0, starts);
    }

    // ----------------------------------------------------------- the start

    function check_startHash(address who, uint64 chain, uint256 starts) public {
        vm.chainId(chain);
        vm.store(address(live), keccak256(abi.encode(who, uint256(1))), bytes32(starts));
        bytes32 tag = keccak256("agent-keys.TimelockedP256RecoveryValidator.start");
        assert(live.startHash(who) == keccak256(abi.encode(tag, uint256(chain), address(live), who, starts)));
    }

    struct Start {
        bytes32 x;
        bytes32 y;
        uint48 delay;
        uint40 readyAt;
        uint256 starts;
        uint40 time;
        bytes32 r;
        bytes32 s;
        bool yes;
    }

    function check_start(Start calldata c) public {
        if (c.x == 0 || c.delay > MAX_DELAY || c.starts == type(uint256).max) return;
        _hold(account, c.x, c.y, c.delay, c.readyAt, c.starts);
        vm.warp(c.time);
        _precompileAccepts(c.yes, live.startHash(address(account)), c.r, c.s, c.x, c.y);
        bool ok = _start(account, abi.encodePacked(c.r, c.s));
        bool free = c.readyAt == 0 || c.time > uint256(c.readyAt) + WINDOW;
        assert(ok == (free && c.yes && uint256(c.s) <= HALF_N));
        if (ok) _assertRecord(account, c.x, c.y, c.delay, uint48(c.time) + c.delay, c.starts + 1);
        else _assertRecord(account, c.x, c.y, c.delay, c.readyAt, c.starts);
    }

    /// Halmos's alone: Kontrol does not finish a call from any address (docs/FUZZING.md).
    function check_start_byAnyone(address sender, bytes32 r, bytes32 s, bool yes) public {
        _hold(account, GX, GY, 1 days, 0, 0);
        _precompileAccepts(yes, live.startHash(address(account)), r, s, GX, GY);
        vm.prank(sender);
        assert(_start(account, abi.encodePacked(r, s)) == (yes && uint256(s) <= HALF_N));
    }

    function check_start_onceForASignature(uint256 starts, bytes32 r, bytes32 s, uint40 time, uint40 later) public {
        if (starts >= type(uint256).max - 1) return;
        _hold(account, GX, GY, 1 days, 0, starts);
        bytes32 hash = live.startHash(address(account));
        _precompileAccepts(true, hash, r, s, GX, GY);
        bytes memory sig = abi.encodePacked(r, s);
        vm.warp(time);
        if (!_start(account, sig)) return;
        if (later <= uint256(time) + 1 days + WINDOW) return; // the first can still be used: `check_start`
        vm.warp(later);
        assert(!_start(account, sig));
        _assertRecord(account, GX, GY, 1 days, uint48(time) + 1 days, starts + 1);
    }

    // -------------------------------------------------------- the takeover

    struct Takeover {
        bytes32 x;
        bytes32 y;
        uint48 delay;
        uint40 readyAt;
        bytes21 root;
        bytes32 hash;
        bytes32 r;
        bytes32 s;
        bool yes;
    }

    function check_takeover(Takeover calldata c) public {
        if (c.x == 0 || c.root == ValidationId.unwrap(_id())) return;
        _hold(account, c.x, c.y, c.delay, c.readyAt, 1);
        account.setRoot(ValidationId.wrap(c.root));
        _precompileAccepts(c.yes, c.hash, c.r, c.s, c.x, c.y);
        uint256 answer =
            account.validate(live, _op(address(account), _takeover(), abi.encodePacked(c.r, c.s)), c.hash);
        uint256 readyAt = c.readyAt;
        assert(
            answer
                == (c.yes && uint256(c.s) <= HALF_N && readyAt != 0 ? readyAt << 208 | (readyAt + WINDOW) << 160 : 1)
        );
        _assertRecord(account, c.x, c.y, c.delay, c.readyAt, 1);
    }

    struct Other {
        bytes4 selector;
        bytes32 a;
        bytes32 b;
        bytes32 c;
        bytes32 d;
        bytes32 e;
        bytes32 f;
        uint40 readyAt;
        bytes32 hash;
    }

    function check_takeover_otherCall(Other calldata c) public {
        _hold(account, GX, GY, 1 days, c.readyAt, 1);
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
        _assertRefused(account, address(account), call, abi.encodePacked(GX, bytes32(HALF_N)), hash);
    }

    function check_takeover_afterDelay(uint48 delay, uint40 time, bytes32 r, bytes32 s) public {
        bool installed = _install(live, account, abi.encode(GX, GY, delay));
        assert(installed == (delay >= 1 days && delay <= MAX_DELAY));
        if (!installed) return;
        _precompileAcceptsAnything();
        vm.warp(time);
        if (!_start(account, abi.encodePacked(r, s))) return;
        uint256 answer = account.validate(live, _op(address(account), _takeover(), abi.encodePacked(r, s)), 0);
        uint256 from = uint256(time) + delay;
        assert(answer == (from << 208 | (from + WINDOW) << 160));
        assert(from >= uint256(time) + 1 days);
    }

    struct Root {
        bytes32 x;
        bytes32 y;
        uint48 delay;
        uint40 readyAt;
        bytes4 selector;
        bytes32 word;
        bytes32 hash;
        bytes32 r;
        bytes32 s;
        bool yes;
    }

    function check_root(Root calldata c) public {
        if (c.x == 0) return;
        _hold(account, c.x, c.y, c.delay, c.readyAt, 1);
        account.setRoot(_id());
        _precompileAccepts(c.yes, c.hash, c.r, c.s, c.x, c.y);
        bytes memory sig = abi.encodePacked(c.r, c.s);
        uint256 answer =
            account.validate(live, _op(address(account), abi.encodePacked(c.selector, c.word), sig), c.hash);
        assert(answer == (c.yes && uint256(c.s) <= HALF_N ? 0 : 1));
        _assertRecord(account, c.x, c.y, c.delay, answer == 0 ? 0 : c.readyAt, 1);
        if (answer != 0) return;
        // after the handover: the same start is no takeover
        account.setRoot(ValidationId.wrap(0));
        _precompileAcceptsAnything();
        assert(account.validate(live, _op(address(account), _takeover(), sig), c.hash) == 1);
    }

    // --------------------------------------------- what is never accepted

    function check_erc1271(bool root, address sender, bytes32 hash, bytes32 r, bytes32 s) public {
        _hold(account, GX, GY, 1 days, 1, 1);
        if (root) account.setRoot(_id());
        _precompileAcceptsAnything();
        assert(account.ask(live, sender, hash, abi.encodePacked(r, s)) == bytes4(0xffffffff));
        assert(account.ask(live, sender, hash, "") == bytes4(0xffffffff));
    }

    function check_signature_length(bool root, bytes32 hash, bytes32 r, bytes32 s, bytes32 more) public {
        _hold(account, GX, GY, 1 days, 0, 0);
        if (root) account.setRoot(_id());
        _precompileAcceptsAnything();
        bytes[5] memory wrong = [
            bytes(""),
            abi.encodePacked(r),
            abi.encodePacked(r, bytes31(s)),
            abi.encodePacked(r, s, bytes1(more)),
            abi.encodePacked(r, s, more)
        ];
        for (uint256 i; i < wrong.length; i++) {
            assert(!_start(account, wrong[i]));
            _assertRefused(account, address(account), _takeover(), wrong[i], hash);
        }
        _hold(account, GX, GY, 1 days, 1, 1); // and with a start on record
        for (uint256 i; i < wrong.length; i++) {
            _assertRefused(account, address(account), _takeover(), wrong[i], hash);
        }
    }

    function check_noKey(bool root, bytes32 hash, bytes32 r, bytes32 s) public {
        if (root) account.setRoot(_id());
        _precompileAcceptsAnything();
        bytes memory sig = abi.encodePacked(r, s);
        assert(!_start(account, sig));
        _assertRefused(account, address(account), _takeover(), sig, hash);
        // nor after a key and its start were there
        _hold(account, GX, GY, 1 days, 1, 1);
        assert(_uninstall(account));
        assert(!_start(account, sig));
        _assertRefused(account, address(account), _takeover(), sig, hash);
        _assertRecord(account, 0, 0, 0, 0, 1);
    }

    function check_isolation(address named, uint40 time, bytes32 hash, bytes32 r, bytes32 s) public {
        _hold(account, GX, GY, 1 days, 0, 0);
        _hold(other, G2X, G2Y, 2 days, 0, 0);
        bytes memory sig = abi.encodePacked(r, s);
        vm.warp(time);
        // the other account's key starts nothing here, over this account's digest or its own
        _precompileAccepts(true, live.startHash(address(account)), r, s, G2X, G2Y);
        assert(!_start(account, sig));
        _precompileAccepts(true, live.startHash(address(other)), r, s, G2X, G2Y);
        assert(!_start(account, sig));
        // it starts its own account's recovery, and this account's record stays
        bool started = _start(other, sig);
        assert(started == (uint256(s) <= HALF_N));
        _assertRecord(account, GX, GY, 1 days, 0, 0);
        // an operation is judged by the record of the account that calls, whatever account it names;
        // the other account by its own address: Kontrol takes `named` for neither (docs/FUZZING.md)
        _precompileAcceptsAnything();
        _assertRefused(account, address(other), _takeover(), sig, hash);
        _assertRefused(account, named, _takeover(), sig, hash);
        _hold(account, GX, GY, 1 days, 1, 1);
        _precompileAccepts(true, hash, r, s, G2X, G2Y);
        _assertRefused(account, address(other), _takeover(), sig, hash);
        _assertRefused(account, named, _takeover(), sig, hash);
        _precompileAccepts(true, hash, r, s, GX, GY);
        assert(
            account.validate(live, _op(named, _takeover(), sig), hash)
                == (uint256(s) <= HALF_N ? 1 << 208 | (1 + WINDOW) << 160 : 1)
        );
        // and the other account's removal leaves this one's
        assert(_uninstall(other));
        _assertRecord(account, GX, GY, 1 days, 1, 1);
    }

    /// Refused without a revert.
    function _assertRefused(RecoveredAccount who, address named, bytes memory callData, bytes memory sig, bytes32 hash)
        internal
    {
        assert(who.validate(live, _op(named, callData, sig), hash) == 1);
    }
}
