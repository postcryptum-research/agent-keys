// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {Vm} from "forge-std/Vm.sol";
import {VenueCalls} from "../src/venues/VenueCalls.sol";
import {IX402BatchSettlement, X402ChannelDecoder} from "../src/venues/X402ChannelDecoder.sol";
import {deployed} from "./Deployed.sol";

/// The decoder of x402 payment channels, `X402ChannelDecoder`, proven with
/// Kontrol and Halmos (#663, item C), on the code that is deployed. It says
/// which deposits and withdrawals a mandate allows, what each is charged, and
/// which deposits a voucher rests on (#673).
///
/// - `check_deposit`: an order of ten words is a deposit exactly when each word
///   is of its type, the payer is the account, no other key signs vouchers, the
///   token is this decoder's, the receiver is one the owner listed and not zero,
///   the channel's delay is within the owner's, and the authorization ends after
///   its first second. Then it is charged its amount, in the token, can be taken
///   until the second before its end and no longer than the owner's life after
///   the operation, and its digest is the token's own hash of the authorization:
///   from the account to the collector, of that amount, under the nonce of that
///   channel and salt;
/// - `check_deposit_longList`: under a list longer than 16 nothing is a deposit;
/// - `check_withdrawal`: the two calls of a withdrawal pass exactly when each
///   word is of its type and the channel's payer is the account, and cost nothing;
/// - `check_otherCalls`: no other function passes, and neither call at another length;
/// - `check_voucher`: a voucher's hash is the escrow's own for the channel and the
///   amount, and the digests are, by the formula of `check_deposit`, those of the
///   deposits listed into that channel, in their order: so a voucher rests on
///   what was judged and on nothing else;
/// - `check_voucher_form`: an amount past 128 bits is refused, and so are deposits
///   that are no whole number of entries, or more than 16;
/// - `check_untouched`: a deposit is untouched exactly when the token has not
///   seen its nonce from the account; a call never is;
/// - `check_config`, `check_config_length`: what `checkConfig` takes: a life, a
///   delay the escrow knows, one to 16 receivers, none zero and none twice.
///
/// SCOPE. The escrow, its collector and the token are stand-ins that hash as the
/// escrow of Base Sepolia does (`X402Channel.t.sol` runs that code). That the
/// policy charges what `judge` says and records the digest is
/// `VenueCallProof.t.sol`'s and `BudgetProof.t.sol`'s matter.
contract ChannelParts {
    address public x402BatchSettlement;
    bytes32 public constant DOMAIN_SEPARATOR = keccak256("the token's domain");

    // the one question the token knows
    address internal authorizer;
    bytes32 internal nonce;
    uint256 internal used;

    constructor(address escrow) {
        x402BatchSettlement = escrow;
    }

    function setAuthorization(address authorizer_, bytes32 nonce_, bool used_) external {
        (authorizer, nonce, used) = (authorizer_, nonce_, used_ ? 1 : 0);
    }

    /// Of another account or another nonce it says the contrary.
    function authorizationState(address a, bytes32 n) external view returns (bool) {
        return (a == authorizer && n == nonce) == (used != 0);
    }

    function getChannelId(IX402BatchSettlement.ChannelConfig calldata c) external view returns (bytes32) {
        return ChannelHashes.channelId(address(this), c);
    }

    function getVoucherDigest(bytes32 channel, uint128 amount) external view returns (bytes32) {
        return ChannelHashes.voucher(address(this), channel, amount);
    }
}

/// The hashes as the scheme's text has them, written apart from the decoder's.
library ChannelHashes {
    function domain(address escrow) internal view returns (bytes32) {
        return keccak256(
            abi.encode(
                keccak256("EIP712Domain(string name,string version,uint256 chainId,address verifyingContract)"),
                keccak256("x402 Batch Settlement"),
                keccak256("1"),
                block.chainid,
                escrow
            )
        );
    }

    function channelId(address escrow, IX402BatchSettlement.ChannelConfig memory c) internal view returns (bytes32) {
        bytes32 terms = keccak256(
            abi.encode(
                keccak256(
                    "ChannelConfig(address payer,address payerAuthorizer,address receiver,address receiverAuthorizer,address token,uint40 withdrawDelay,bytes32 salt)"
                ),
                c.payer,
                c.payerAuthorizer,
                c.receiver,
                c.receiverAuthorizer,
                c.token,
                c.withdrawDelay,
                c.salt
            )
        );
        return keccak256(abi.encodePacked(hex"1901", domain(escrow), terms));
    }

    function voucher(address escrow, bytes32 channel, uint256 amount) internal view returns (bytes32) {
        bytes32 body =
            keccak256(abi.encode(keccak256("Voucher(bytes32 channelId,uint128 maxClaimableAmount)"), channel, amount));
        return keccak256(abi.encodePacked(hex"1901", domain(escrow), body));
    }
}

contract ChannelDecoderProof {
    Vm internal constant vm = Vm(address(uint160(uint256(keccak256("hevm cheat code")))));

    /// A deposit's ten words, whatever is in them.
    struct Words {
        uint256 payer;
        uint256 payerAuthorizer;
        uint256 receiver;
        uint256 receiverAuthorizer;
        uint256 token;
        uint256 withdrawDelay;
        bytes32 salt;
        uint256 amount;
        uint256 validBefore;
        uint256 depositSalt;
    }

    /// A channel's seven words.
    struct Terms {
        uint256 payer;
        uint256 payerAuthorizer;
        uint256 receiver;
        uint256 receiverAuthorizer;
        uint256 token;
        uint256 withdrawDelay;
        bytes32 salt;
    }

    /// What `judge` answers with.
    struct Judged {
        address sold;
        uint256 most;
        uint48 notBefore;
        uint48 validTo;
        bytes32 digest;
    }

    struct Owner {
        uint32 maxLife;
        uint32 maxDelay;
        address r1;
        address r2;
    }

    ChannelParts internal escrow;
    ChannelParts internal collector;
    ChannelParts internal token;
    X402ChannelDecoder internal decoder;

    function setUp() public virtual {
        escrow = new ChannelParts(address(0));
        collector = new ChannelParts(address(escrow));
        token = new ChannelParts(address(0));
        decoder = X402ChannelDecoder(deployed("X402ChannelDecoder", abi.encode(escrow, collector, token)));
    }

    function _config(uint32 maxLife, uint32 maxDelay, address[] memory list) internal pure returns (bytes memory) {
        return abi.encode(X402ChannelDecoder.Config(maxLife, maxDelay, list));
    }

    function _two(address a, address b) internal pure returns (address[] memory list) {
        list = new address[](2);
        (list[0], list[1]) = (a, b);
    }

    function _judge(address account, bytes memory config, bytes memory order)
        internal
        view
        returns (bool, bytes memory)
    {
        return address(decoder).staticcall(abi.encodeCall(decoder.judge, (account, config, order)));
    }

    // A word is of its type where it is what the type keeps of it. Said by a shift, a prover that keeps the
    // decoder's own masked word beside it is left with a path that no word takes.
    function _isAddress(uint256 word) internal pure returns (bool) {
        return word == uint160(word);
    }

    function _channelOf(Words memory o) internal view returns (bytes32) {
        return ChannelHashes.channelId(
            address(escrow),
            IX402BatchSettlement.ChannelConfig(
                address(uint160(o.payer)),
                address(uint160(o.payerAuthorizer)),
                address(uint160(o.receiver)),
                address(uint160(o.receiverAuthorizer)),
                address(uint160(o.token)),
                uint40(o.withdrawDelay),
                o.salt
            )
        );
    }

    /// The token's hash of the authorization that brings a deposit in.
    function _authorization(address account, uint256 amount, uint256 validBefore, bytes32 channel, uint256 salt)
        internal
        view
        returns (bytes32)
    {
        bytes32 body = keccak256(
            abi.encode(
                keccak256(
                    "ReceiveWithAuthorization(address from,address to,uint256 value,uint256 validAfter,uint256 validBefore,bytes32 nonce)"
                ),
                account,
                address(collector),
                amount,
                uint256(0),
                validBefore,
                keccak256(abi.encode(channel, salt))
            )
        );
        return keccak256(abi.encodePacked(hex"1901", keccak256("the token's domain"), body));
    }

    // -------------------------------------------------------- the deposit

    function check_deposit(Words memory o, address account, Owner memory c) public view {
        (bool ok, bytes memory answer) =
            _judge(account, _config(c.maxLife, c.maxDelay, _two(c.r1, c.r2)), abi.encode(o));
        assert(ok == _isDeposit(o, account, c));
        if (!ok) return;
        Judged memory j = abi.decode(answer, (Judged));
        assert(j.sold == address(token));
        assert(j.most == o.amount);
        assert(j.validTo == o.validBefore - 1);
        assert(j.notBefore == (o.validBefore > c.maxLife ? o.validBefore - c.maxLife : 0));
        // The amount fits 128 bits and the end 48, or `ok` were false: cut to them, each is the same number. The
        // decoder's code hashes the amount cut and the end either way, by the branch it took, and a prover holds
        // the two ways of writing one number for different texts.
        (uint128 amount, bytes32 channel) = (uint128(o.amount), _channelOf(o));
        assert(
            j.digest == _authorization(account, amount, o.validBefore, channel, o.depositSalt)
                || j.digest == _authorization(account, amount, uint48(o.validBefore), channel, o.depositSalt)
        );
    }

    function _isDeposit(Words memory o, address account, Owner memory c) internal view returns (bool) {
        // each word of its type; the addresses not named here are compared with one below
        if (!_isAddress(o.receiverAuthorizer) || o.amount != uint128(o.amount) || o.validBefore != uint48(o.validBefore)) return false;
        // the account's own channel, in this token
        if (o.payer != uint160(account) || o.payerAuthorizer != 0 || o.token != uint160(address(token))) return false;
        // to a receiver of the owner's, within the owner's delay
        if (o.receiver == 0 || (o.receiver != uint160(c.r1) && o.receiver != uint160(c.r2))) return false;
        return o.withdrawDelay <= c.maxDelay && o.validBefore >= 2;
    }

    function check_deposit_longList(address account, address receiver, uint128 amount, bytes32 salt) public view {
        address[] memory list = new address[](17);
        list[0] = receiver;
        bytes memory order = abi.encode(
            Words(
                uint160(account), 0, uint160(receiver), 1, uint160(address(token)), 900, salt, amount, 9, uint256(salt)
            )
        );
        (bool ok,) = _judge(account, _config(1, 900, list), order);
        assert(!ok);
        assembly {
            mstore(list, 16)
        }
        (ok,) = _judge(account, _config(1, 900, list), order);
        assert(ok == (receiver != address(0)));
    }

    // ----------------------------------------------------- the withdrawal

    function check_withdrawal(Terms memory t, uint256 amount, address account, bytes32 config) public view {
        bool typed = _isAddress(t.payerAuthorizer) && _isAddress(t.receiver) && _isAddress(t.receiverAuthorizer)
            && _isAddress(t.token) && t.withdrawDelay == uint40(t.withdrawDelay);
        bool own = t.payer == uint160(account);
        _assertCall(
            account,
            config,
            abi.encodePacked(IX402BatchSettlement.initiateWithdraw.selector, abi.encode(t, amount)),
            typed && own && amount == uint128(amount)
        );
        _assertCall(
            account,
            config,
            abi.encodePacked(IX402BatchSettlement.finalizeWithdraw.selector, abi.encode(t)),
            typed && own
        );
    }

    /// The call passes or not, and one that passes sells nothing. The owner's config is not read.
    function _assertCall(address account, bytes32 config, bytes memory order, bool good) internal view {
        (bool ok, bytes memory answer) = _judge(account, abi.encodePacked(config), order);
        assert(ok == good);
        if (!ok) return;
        Judged memory j = abi.decode(answer, (Judged));
        assert(j.sold == address(0) && j.most == 0 && j.notBefore == 0 && j.validTo == 0);
        assert(j.digest == VenueCalls.digest(0, order));
    }

    function check_otherCalls(bytes4 selector, address account, uint160 other, bytes32 salt, bytes32 more) public view {
        Terms memory t = Terms(uint160(account), 0, other, other, other, 900, salt);
        bytes4 initiate = IX402BatchSettlement.initiateWithdraw.selector;
        bytes4 finalize = IX402BatchSettlement.finalizeWithdraw.selector;
        _assertRefused(account, "");
        _assertRefused(account, abi.encodePacked(bytes3(selector)));
        _assertRefused(account, abi.encodePacked(selector));
        _assertRefused(account, abi.encodePacked(initiate, abi.encode(t)));
        _assertRefused(account, abi.encodePacked(initiate, abi.encode(t), uint256(1), bytes1(more)));
        _assertRefused(account, abi.encodePacked(finalize, abi.encode(t), uint256(1)));
        _assertRefused(account, abi.encodePacked(finalize, abi.encode(t), bytes1(more)));
        if (selector != initiate) _assertRefused(account, abi.encodePacked(selector, abi.encode(t), uint256(1)));
        if (selector != finalize) _assertRefused(account, abi.encodePacked(selector, abi.encode(t)));
    }

    function _assertRefused(address account, bytes memory order) internal view {
        (bool ok,) = _judge(account, _config(1, 900, _two(address(1), address(2))), order);
        assert(!ok);
    }

    // --------------------------------------------------------- the voucher

    struct Entry {
        uint128 amount;
        uint48 validBefore;
        uint256 salt;
    }

    function check_voucher(address account, bytes32 channel, uint128 amount, Entry memory a, Entry memory b)
        public
        view
    {
        bytes memory entries = abi.encodePacked(a.amount, a.validBefore, a.salt, b.amount, b.validBefore, b.salt);
        (bool ok, bytes memory answer) =
            address(decoder).staticcall(abi.encodeCall(decoder.voucher, (account, channel, amount, entries)));
        assert(ok); // a prover passes over a path that reverts
        (address in_, bytes32 digest, bytes32[] memory paid) = abi.decode(answer, (address, bytes32, bytes32[]));
        assert(in_ == address(token));
        assert(digest == ChannelHashes.voucher(address(escrow), channel, amount));
        assert(paid.length == 2);
        assert(paid[0] == _authorization(account, a.amount, a.validBefore, channel, a.salt));
        assert(paid[1] == _authorization(account, b.amount, b.validBefore, channel, b.salt));
    }

    function check_voucher_form(address account, bytes32 channel, uint256 amount) public view {
        assert(_reads(account, channel, amount, 54) == (amount <= type(uint128).max));
        assert(_reads(account, channel, 1, 0));
        assert(_reads(account, channel, 1, 16 * 54));
        uint256[6] memory wrong = [uint256(1), 53, 55, 107, 16 * 54 + 1, 17 * 54];
        for (uint256 i; i < wrong.length; i++) {
            assert(!_reads(account, channel, 1, wrong[i]));
        }
    }

    function _reads(address account, bytes32 channel, uint256 amount, uint256 length) internal view returns (bool ok) {
        (ok,) =
            address(decoder).staticcall(abi.encodeCall(decoder.voucher, (account, channel, amount, new bytes(length))));
    }

    // ------------------------------------------------ the nonce, the config

    function check_untouched(address account, address receiver, uint40 delay, bytes32 salt, uint128 amount, bool used)
        public
    {
        Words memory o =
            Words(uint160(account), 0, uint160(receiver), 1, uint160(address(token)), delay, salt, amount, 9, amount);
        token.setAuthorization(account, keccak256(abi.encode(_channelOf(o), o.depositSalt)), used);
        assert(_untouched(account, abi.encode(o)) == !used);
        assert(!_untouched(account, abi.encodePacked(IX402BatchSettlement.finalizeWithdraw.selector, salt)));
    }

    function _untouched(address account, bytes memory order) internal view returns (bool) {
        (bool ok, bytes memory answer) =
            address(decoder).staticcall(abi.encodeCall(decoder.untouched, (account, order)));
        assert(ok);
        return abi.decode(answer, (bool));
    }

    function check_config(uint256 maxLife, uint256 maxDelay, uint256 r1, uint256 r2) public view {
        // the words of `abi.encode(Config)` with two receivers, whatever is in them
        bytes memory config = abi.encode(uint256(0x20), maxLife, maxDelay, uint256(0x60), uint256(2), r1, r2);
        (bool ok, bytes memory answer) = address(decoder).staticcall(abi.encodeCall(decoder.checkConfig, (config)));
        bool bounds = maxLife != 0 && maxLife == uint32(maxLife) && maxDelay >= 15 minutes && maxDelay <= 30 days;
        assert(ok == (bounds && r1 != 0 && r2 != 0 && r1 != r2 && _isAddress(r1) && _isAddress(r2)));
        if (ok) assert(abi.decode(answer, (bool)));
    }

    /// The receivers are known words here: over 16 unknown ones a prover would go through every order of them.
    function check_config_length(uint32 maxLife, uint32 maxDelay) public view {
        bool bounds = maxLife != 0 && maxDelay >= 15 minutes && maxDelay <= 30 days;
        address[] memory list = new address[](17);
        for (uint256 i; i < 17; i++) {
            list[i] = address(uint160(i + 1));
        }
        assert(!_takes(maxLife, maxDelay, list));
        assembly {
            mstore(list, 16)
        }
        assert(_takes(maxLife, maxDelay, list) == bounds);
        // the last of them is looked at too
        list[15] = list[0];
        assert(!_takes(maxLife, maxDelay, list));
        list[15] = address(0);
        assert(!_takes(maxLife, maxDelay, list));
        assembly {
            mstore(list, 1)
        }
        assert(_takes(maxLife, maxDelay, list) == bounds);
        assembly {
            mstore(list, 0)
        }
        assert(!_takes(maxLife, maxDelay, list));
    }

    function _takes(uint32 maxLife, uint32 maxDelay, address[] memory list) internal view returns (bool ok) {
        (ok,) = address(decoder).staticcall(abi.encodeCall(decoder.checkConfig, (_config(maxLife, maxDelay, list))));
    }
}
