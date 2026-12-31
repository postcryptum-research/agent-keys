// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {PackedUserOperation} from "kernel/src/interfaces/PackedUserOperation.sol";
import {ISigner} from "kernel/src/interfaces/IERC7579Modules.sol";
import {PassFlag, PermissionId, PolicyData, ValidationId} from "kernel/src/types/Types.sol";
import {ValidationManager} from "kernel/src/core/ValidationManager.sol";
import {IHook} from "kernel/src/interfaces/IERC7579Modules.sol";
import {P256Signer} from "../src/P256Signer.sol";
import {VoucherValidator} from "../src/VoucherValidator.sol";
import {Pending, VenuePin} from "../src/policy/PolicyStorage.sol";
import {P256ProofBase} from "./P256ProofBase.sol";
import {deployed} from "./Deployed.sol";

/// The validator of vouchers, `VoucherValidator`, proven with Kontrol and
/// Halmos (#663, item C), on the code that is deployed. It is the only thing
/// that makes a payment channel's voucher good (#673), and it answers outside
/// an operation, where the policy judges nothing.
///
/// - `check_voucher`: a voucher that rests on one deposit is good exactly when
///   the permission is installed and not invalidated since, its signer and its
///   policy are the ones this validator reads, the time is in the mandate's
///   window, the decoder has the code the owner pinned and is not paused, the
///   hash is the account's own wrap of the decoder's, the deposit was charged in
///   the channel's token for the voucher's amount or more, and the precompile
///   accepts the signature under the permission's key, s in the lower half.
///   Whoever asks, and otherwise the answer is no, and not a revert;
/// - `check_deposits`: of three deposits, exactly when each was charged in the
///   channel's token, their digests ascend, so that none counts twice, and the
///   amount is at most their sum;
/// - `check_noDeposit`: with none there is no voucher, not even one of 0;
/// - `check_twoPolicies`: the policy may stand anywhere among the permission's;
/// - `check_noVenue`: a decoder the mandate has no pin for makes nothing good, an
///   address without code among them;
/// - `check_short`: a signature cut before the deposits is refused;
/// - `check_operation`: no operation passes, whatever it holds;
/// - `check_module`: it is a validator and no other module, it is installed when
///   the account's own record says so, and an install or a removal takes any data
///   and keeps none.
///
/// The account, the policy and the decoder are stand-ins. Each knows the answer
/// to one question, about the account that asks, the permission the signature
/// names, its decoder, its channel, its amount and its deposits, and says to
/// every other what the real one says of what it does not know. So the
/// statements hold what is asked as well as what is done with the answer: a
/// question about another account or another permission would get no voucher
/// through.
///
/// SCOPE. The signer is the real one, with the key written into its storage; the
/// precompile is trusted, and answers as `P256ValidatorProof.t.sol` says. That
/// `AgentPolicy` answers so of what it charged, and Kernel of what is installed,
/// is run with the real ones in `X402Channel.t.sol`. That a deposit's digest is
/// the one that was judged is `ChannelDecoderProof.t.sol`'s.
contract VoucherAccount {
    // a word each: Kontrol does not see that a name packed into a slot is read back as it was written
    bytes32 internal known;
    bytes32 internal permission;
    uint256 internal nonce;
    uint256 internal from;
    uint256 internal hook;
    uint256 internal signer;
    uint256 internal policy;
    uint256 internal policy2;
    uint256 internal chainId;
    uint256 internal verifying;

    function setInstalled(ValidationId vId, uint32 nonce_, uint32 from_, address hook_) external {
        (known, nonce, from, hook) = (ValidationId.unwrap(vId), nonce_, from_, uint160(hook_));
    }

    function setPermission(PermissionId id, address signer_, address policy_, address policy2_) external {
        permission = PermissionId.unwrap(id);
        (signer, policy, policy2) = (uint160(signer_), uint160(policy_), uint160(policy2_));
    }

    function setDomain(uint64 chainId_, address verifying_) external {
        (chainId, verifying) = (chainId_, uint160(verifying_));
    }

    function validationConfig(ValidationId vId) external view returns (ValidationManager.ValidationConfig memory c) {
        if (ValidationId.unwrap(vId) != known) return c;
        (c.nonce, c.hook) = (uint32(nonce), IHook(address(uint160(hook))));
    }

    function validNonceFrom() external view returns (uint32) {
        return uint32(from);
    }

    function permissionConfig(PermissionId id) external view returns (ValidationManager.PermissionConfig memory c) {
        if (PermissionId.unwrap(id) != permission) return c;
        c.signer = ISigner(address(uint160(signer)));
        c.policyData = new PolicyData[](policy2 == 0 ? 1 : 2);
        c.policyData[0] = _policyData(policy);
        if (policy2 != 0) c.policyData[1] = _policyData(policy2);
    }

    function eip712Domain()
        external
        view
        returns (bytes1, string memory, string memory, uint256, address, bytes32, uint256[] memory none)
    {
        return (hex"0f", "Kernel", "0.3.3", chainId, address(uint160(verifying)), 0, none);
    }

    function ask(VoucherValidator v, address sender, bytes32 hash, bytes calldata data) external view returns (bytes4) {
        return v.isValidSignatureWithSender(sender, hash, data);
    }

    function validate(VoucherValidator v, PackedUserOperation calldata op, bytes32 hash) external returns (uint256) {
        return v.validateUserOp(op, hash);
    }

    function installs(VoucherValidator v, bytes calldata data) external {
        v.onInstall(data);
    }

    function removes(VoucherValidator v, bytes calldata data) external {
        v.onUninstall(data);
    }

    function _policyData(uint256 p) internal pure returns (PolicyData) {
        return PolicyData.wrap(bytes22(uint176(p))); // the flag, two bytes, is 0
    }
}

/// Stands for `AgentPolicy`: one mandate, one venue of it, and the deposits charged there.
contract VoucherPolicy {
    address internal account;
    bytes32 internal id;
    address internal decoder;
    uint256 internal validUntil;
    uint256 internal validAfter;
    bytes32 internal pin;
    uint256 internal isPaused;
    bytes32[3] internal digests;
    uint256[3] internal tokens;
    uint256[3] internal values;

    function setMandate(address account_, bytes32 id_, uint48 validUntil_, uint48 validAfter_) external {
        (account, id, validUntil, validAfter) = (account_, id_, validUntil_, validAfter_);
    }

    function setVenue(address decoder_, bytes32 pin_, bool paused_) external {
        (decoder, pin, isPaused) = (decoder_, pin_, paused_ ? 1 : 0);
    }

    function setCharged(uint256 i, bytes32 digest, address token, uint128 value) external {
        (digests[i], tokens[i], values[i]) = (digest, uint160(token), value);
    }

    function configs(address a, bytes32 i) external view returns (uint48, uint32, uint128, uint128, uint128, uint48) {
        if (a != account || i != id) return (0, 0, 0, 0, 0, 0);
        return (uint48(validUntil), 0, 0, 0, 0, uint48(validAfter));
    }

    function venue(address a, bytes32 i, address d) external view returns (VenuePin memory v) {
        if (a == account && i == id && d == decoder) v.codeHash = pin;
    }

    function paused(address a, bytes32 i, address d) external view returns (bool) {
        return a == account && i == id && d == decoder && isPaused != 0;
    }

    function x402Pending(address a, bytes32 i, bytes32 digest) external view returns (Pending memory p) {
        if (a != account || i != id) return p;
        for (uint256 j; j < 3; j++) {
            if (digests[j] != digest) continue;
            (p.token, p.value) = (address(uint160(tokens[j])), uint128(values[j]));
            return p;
        }
    }
}

/// Stands for a venue's decoder: one voucher and the deposits it lists.
contract VoucherDecoder {
    address internal account;
    bytes32 internal channel;
    uint256 internal amount;
    bytes32 internal deposits;
    uint256 internal token;
    bytes32 internal digest;
    uint256 internal count;
    bytes32[3] internal paid;

    function setAsked(address account_, bytes32 channel_, uint128 amount_, bytes32 deposits_) external {
        (account, channel, amount, deposits) = (account_, channel_, amount_, deposits_);
    }

    function setAnswer(address token_, bytes32 digest_, uint256 count_, bytes32 a, bytes32 b, bytes32 c) external {
        (token, digest, count) = (uint160(token_), digest_, count_);
        (paid[0], paid[1], paid[2]) = (a, b, c);
    }

    function voucher(address a, bytes32 c, uint256 n, bytes calldata d)
        external
        view
        returns (address, bytes32, bytes32[] memory list)
    {
        if (a != account || c != channel || n != amount || d.length != 32 || bytes32(d) != deposits) {
            return (address(0), 0, list);
        }
        list = new bytes32[](count);
        for (uint256 i; i < count; i++) {
            list[i] = paid[i];
        }
        return (address(uint160(token)), digest, list);
    }
}

contract VoucherProof is P256ProofBase {
    bytes4 internal constant GOOD = 0x1626ba7e;
    bytes4 internal constant BAD = 0xffffffff;

    /// What `check_voucher` is about, any of it.
    struct Case {
        // the account's record of the permission
        uint32 nonce;
        uint32 from;
        address hook;
        address signer;
        address policy;
        // the mandate and its venue
        uint48 validUntil;
        uint48 validAfter;
        uint64 time;
        bytes32 pin;
        bool paused;
        // the voucher
        bytes4 id;
        bytes32 channel;
        uint128 amount;
        bytes32 deposits;
        bytes32 digest;
        // who asks, and about which hash
        address asker;
        bytes32 hash;
        // its one deposit
        address token;
        bytes32 paid;
        address chargedIn;
        uint128 charged;
        // the key and the signature
        bytes32 x;
        bytes32 y;
        bytes32 r;
        bytes32 s;
        bool yes;
    }

    VoucherValidator internal validator;
    P256Signer internal signer;
    VoucherPolicy internal policy;
    VoucherDecoder internal decoder;
    VoucherAccount internal account;

    function setUp() public virtual {
        signer = P256Signer(deployed("P256Signer"));
        policy = new VoucherPolicy();
        decoder = new VoucherDecoder();
        account = new VoucherAccount();
        validator = VoucherValidator(deployed("VoucherValidator", abi.encode(policy, signer)));
        account.setDomain(1, address(account));
        _placePrecompile();
    }

    /// The permission's validation id, as Kernel makes it: the type 2 and the four bytes.
    function _validation(bytes4 id) internal pure returns (ValidationId) {
        return ValidationId.wrap(bytes21(abi.encodePacked(hex"02", id)));
    }

    /// The permission's key: written and not installed, as in `P256SignerProof`.
    function _hold(bytes4 id, bytes32 x, bytes32 y) internal {
        bytes32 slot = keccak256(abi.encode(address(account), keccak256(abi.encode(bytes32(id), uint256(0)))));
        vm.store(address(signer), slot, x);
        vm.store(address(signer), bytes32(uint256(slot) + 1), y);
        (bytes32 kx, bytes32 ky) = signer.publicKeys(bytes32(id), address(account));
        assert(kx == x);
        assert(ky == y);
    }

    /// The hash Kernel hands a module for `digest`, in the domain the account names.
    function _wrapped(bytes32 digest) internal view returns (bytes32) {
        bytes32 domain = keccak256(
            abi.encode(
                keccak256("EIP712Domain(string name,string version,uint256 chainId,address verifyingContract)"),
                keccak256("Kernel"),
                keccak256("0.3.3"),
                uint256(1),
                address(account)
            )
        );
        return keccak256(
            abi.encodePacked(hex"1901", domain, keccak256(abi.encode(keccak256("Kernel(bytes32 hash)"), digest)))
        );
    }

    function _data(
        bytes4 id,
        address place,
        bytes32 channel,
        uint128 amount,
        bytes32 r,
        bytes32 s,
        bytes memory deposits
    ) internal pure returns (bytes memory) {
        return abi.encodePacked(id, place, channel, amount, r, s, deposits);
    }

    /// All that a voucher needs beside its deposits: the permission, the mandate, the venue, the key.
    function _allOpen(bytes4 id) internal {
        account.setInstalled(_validation(id), 1, 1, address(1));
        account.setPermission(PermissionId.wrap(id), address(signer), address(policy), address(0));
        policy.setMandate(address(account), bytes32(id), type(uint48).max, 0);
        policy.setVenue(address(decoder), address(decoder).codehash, false);
        _hold(id, GX, GY);
        _precompileAcceptsAnything();
    }

    /// The account's answer. A revert fails the proof: a refusal is an answer, and a prover passes over
    /// a path that reverts.
    function _ask(address asker, bytes32 hash, bytes memory data) internal view returns (bytes4) {
        (bool ok, bytes memory answer) =
            address(account).staticcall(abi.encodeCall(VoucherAccount.ask, (validator, asker, hash, data)));
        assert(ok);
        return abi.decode(answer, (bytes4));
    }

    // --------------------------------------------------------- the voucher

    function check_voucher(Case memory c) public {
        account.setInstalled(_validation(c.id), c.nonce, c.from, c.hook);
        account.setPermission(PermissionId.wrap(c.id), c.signer, c.policy, address(0));
        policy.setMandate(address(account), bytes32(c.id), c.validUntil, c.validAfter);
        policy.setVenue(address(decoder), c.pin, c.paused);
        policy.setCharged(0, c.paid, c.chargedIn, c.charged);
        decoder.setAsked(address(account), c.channel, c.amount, c.deposits);
        decoder.setAnswer(c.token, c.digest, 1, c.paid, 0, 0);
        _hold(c.id, c.x, c.y);
        _precompileAccepts(c.yes, c.hash, c.r, c.s, c.x, c.y);
        vm.warp(c.time);

        bytes memory data = _data(c.id, address(decoder), c.channel, c.amount, c.r, c.s, abi.encodePacked(c.deposits));
        bytes4 answer = _ask(c.asker, c.hash, data);
        assert(answer == (_isGood(c) ? GOOD : BAD));
    }

    /// Every condition of a good voucher. In the order the validator asks and after its answer, so that a
    /// prover, which knows by then what holds, does not try every mixture of what does not.
    function _isGood(Case memory c) internal view returns (bool) {
        // installed, and not invalidated since
        if (c.hook == address(0) || c.nonce < c.from) return false;
        // held by this signer and this policy
        if (c.signer != address(signer) || c.policy != address(policy)) return false;
        // in the window; the code the owner pinned, not paused
        if (c.time > c.validUntil || c.time < c.validAfter) return false;
        if (c.pin != address(decoder).codehash || c.paused) return false;
        // the account's own wrap of the decoder's hash; charged in the token, for the amount or more
        if (c.hash != _wrapped(c.digest)) return false;
        if (c.paid == 0 || c.chargedIn != c.token || c.amount > c.charged) return false;
        // signed by the permission's key
        return c.x != 0 && uint256(c.s) <= HALF_N && c.yes;
    }

    /// Three deposits, and an amount.
    struct Three {
        bytes4 id;
        uint128 amount;
        address token;
        bytes32 d1;
        bytes32 d2;
        bytes32 d3;
        address t1;
        address t2;
        address t3;
        uint128 v1;
        uint128 v2;
        uint128 v3;
    }

    function check_deposits(Three memory c, bytes32 channel, bytes32 digest, bytes32 r) public {
        _allOpen(c.id);
        policy.setCharged(0, c.d1, c.t1, c.v1);
        policy.setCharged(1, c.d2, c.t2, c.v2);
        policy.setCharged(2, c.d3, c.t3, c.v3);
        decoder.setAsked(address(account), channel, c.amount, r);
        decoder.setAnswer(c.token, digest, 3, c.d1, c.d2, c.d3);
        bytes memory data =
            _data(c.id, address(decoder), channel, c.amount, r, bytes32(uint256(1)), abi.encodePacked(r));
        bytes4 answer = _ask(address(0), _wrapped(digest), data);
        assert(answer == (_areEnough(c) ? GOOD : BAD));
    }

    /// Each charged in the token, in ascending order, and enough together; asked as `_isGood` is.
    function _areEnough(Three memory c) internal pure returns (bool) {
        if (c.d1 == 0 || c.t1 != c.token) return false;
        if (c.d2 <= c.d1 || c.t2 != c.token) return false;
        if (c.d3 <= c.d2 || c.t3 != c.token) return false;
        return c.amount <= uint256(c.v1) + c.v2 + c.v3;
    }

    function check_noDeposit(bytes4 id, bytes32 channel, uint128 amount, bytes32 digest, address token, bytes32 r)
        public
    {
        _allOpen(id);
        decoder.setAsked(address(account), channel, amount, r);
        decoder.setAnswer(token, digest, 0, 0, 0, 0);
        bytes memory data = _data(id, address(decoder), channel, amount, r, bytes32(uint256(1)), abi.encodePacked(r));
        assert(_ask(address(0), _wrapped(digest), data) == BAD);
    }

    function check_twoPolicies(bytes4 id, address first, address second, uint128 amount, bytes32 r) public {
        if (second == address(0)) return; // the stand-in's way to say there is one
        _allOpen(id);
        account.setPermission(PermissionId.wrap(id), address(signer), first, second);
        _oneDeposit(amount, r);
        assert(_askOne(id, amount, r) == (first == address(policy) || second == address(policy) ? GOOD : BAD));
    }

    function check_noVenue(bytes4 id, address place, bytes32 channel, uint128 amount, bytes32 hash, bytes32 r) public {
        if (place == address(decoder)) return;
        _allOpen(id);
        bytes memory data = _data(id, place, channel, amount, r, bytes32(uint256(1)), abi.encodePacked(r));
        assert(_ask(address(0), hash, data) == BAD);
    }

    function check_short(bytes4 id, uint128 amount, bytes32 r) public {
        _allOpen(id);
        _oneDeposit(amount, r);
        bytes memory data = _data(id, address(decoder), r, amount, r, bytes32(uint256(1)), "");
        uint256[6] memory lengths = [uint256(0), 3, 4, 24, 72, 135];
        for (uint256 i; i < lengths.length; i++) {
            uint256 length = lengths[i];
            assembly {
                mstore(data, length)
            }
            assert(_ask(address(0), _wrapped(r), data) == BAD);
        }
        assert(_askOne(id, amount, r) == GOOD);
    }

    /// One deposit of just the amount, all else as `_allOpen` has it; `r` stands for every other word.
    function _oneDeposit(uint128 amount, bytes32 r) internal {
        policy.setCharged(0, bytes32(uint256(7)), address(9), amount);
        decoder.setAsked(address(account), r, amount, r);
        decoder.setAnswer(address(9), r, 1, bytes32(uint256(7)), 0, 0);
    }

    function _askOne(bytes4 id, uint128 amount, bytes32 r) internal view returns (bytes4) {
        bytes memory data = _data(id, address(decoder), r, amount, r, bytes32(uint256(1)), abi.encodePacked(r));
        return _ask(address(0), _wrapped(r), data);
    }

    // ---------------------------------------------------------- the module

    function check_operation(bytes4 id, address sender, bytes32 any, bytes32 hash, uint128 amount, bytes32 r) public {
        _allOpen(id);
        _oneDeposit(amount, r);
        PackedUserOperation memory op;
        op.sender = sender;
        op.nonce = uint256(any);
        op.accountGasLimits = any;
        op.preVerificationGas = uint256(any);
        op.gasFees = any;
        op.initCode = op.callData = op.paymasterAndData = abi.encodePacked(any);
        // a good voucher as the operation's signature, and any word
        op.signature = _data(id, address(decoder), r, amount, r, bytes32(uint256(1)), abi.encodePacked(r));
        assert(_validates(op, _wrapped(r)) == 1);
        op.signature = abi.encodePacked(any);
        assert(_validates(op, hash) == 1);
    }

    /// As `_ask`: an answer, not a revert.
    function _validates(PackedUserOperation memory op, bytes32 hash) internal returns (uint256) {
        (bool ok, bytes memory answer) =
            address(account).call(abi.encodeCall(VoucherAccount.validate, (validator, op, hash)));
        assert(ok);
        return abi.decode(answer, (uint256));
    }

    function check_module(uint256 typeId, uint32 nonce, uint32 from, address hook, bytes32 any) public {
        assert(validator.isModuleType(typeId) == (typeId == 1));
        assert(!validator.isInitialized(address(account)));
        ValidationId own = ValidationId.wrap(bytes21(abi.encodePacked(hex"01", address(validator))));
        account.setInstalled(own, nonce, from, hook);
        account.installs(validator, abi.encodePacked(any));
        assert(validator.isInitialized(address(account)) == (hook != address(0) && nonce >= from));
        account.removes(validator, abi.encodePacked(any));
        assert(validator.isInitialized(address(account)) == (hook != address(0) && nonce >= from));
        for (uint256 i; i < 3; i++) {
            assert(vm.load(address(validator), bytes32(i)) == 0);
        }
    }
}
