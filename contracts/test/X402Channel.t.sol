// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {Test, Vm} from "forge-std/Test.sol";
import {TradingTest} from "./Trading.t.sol";
import {MockToken, Counter} from "./AgentPermission.t.sol";
import {AgentPolicy} from "../src/AgentPolicy.sol";
import {PolicyRecords} from "../src/policy/PolicyRecords.sol";
import {X402ChannelDecoder, IERC3009Token, IX402BatchSettlement} from "../src/venues/X402ChannelDecoder.sol";
import {VenueCalls} from "../src/venues/VenueCalls.sol";
import {VoucherValidator} from "../src/VoucherValidator.sol";
import {PackedUserOperation} from "kernel/src/interfaces/PackedUserOperation.sol";
import {Kernel} from "kernel/src/Kernel.sol";
import {Execution} from "kernel/src/types/Structs.sol";
import {
    CallType,
    ExecMode,
    PermissionId,
    ValidationId,
    ValidationMode,
    ValidationType
} from "kernel/src/types/Types.sol";
import {
    CALLTYPE_BATCH,
    KERNEL_WRAPPER_TYPE_HASH,
    VALIDATION_MANAGER_STORAGE_SLOT,
    MAGIC_VALUE_SIG_REPLAYABLE,
    VALIDATION_MODE_DEFAULT,
    VALIDATION_TYPE_VALIDATOR
} from "kernel/src/types/Constants.sol";
import {IHook, IValidator} from "kernel/src/interfaces/IERC7579Modules.sol";
import {ExecLib} from "kernel/src/utils/ExecLib.sol";
import {ValidatorLib} from "kernel/src/utils/ValidationTypeLib.sol";
import {deployed} from "./Deployed.sol";

interface IVouches {
    function isValidSignature(bytes32 hash, bytes calldata signature) external view returns (bytes4);
}

/// What the tests use of the escrow, as deployed.
interface IChannels is IX402BatchSettlement {
    struct Voucher {
        ChannelConfig channel;
        uint128 maxClaimableAmount;
    }

    struct VoucherClaim {
        Voucher voucher;
        bytes signature;
        uint128 totalClaimed;
    }

    function deposit(ChannelConfig calldata config, uint128 amount, address collector, bytes calldata collectorData)
        external;
    function claim(VoucherClaim[] calldata claims) external;
    function settle(address receiver, address token) external;
    function refund(ChannelConfig calldata config, uint128 amount) external;
    function channels(bytes32 channelId) external view returns (uint128 balance, uint128 totalClaimed);
}

/// Brings tokens into the escrow when the escrow asks.
interface ICollects {
    function collect(address payer, address token, uint256 amount, bytes32 channelId, bytes calldata data) external;
}

/// The mock dollar with USDC's `receiveWithAuthorization`: only the payee may
/// submit it, and a payer with code is asked by ERC-1271.
contract ReceivingToken is MockToken {
    bytes32 internal constant TYPEHASH = keccak256(
        "ReceiveWithAuthorization(address from,address to,uint256 value,uint256 validAfter,uint256 validBefore,bytes32 nonce)"
    );
    bytes32 public immutable DOMAIN_SEPARATOR = keccak256(
        abi.encode(
            keccak256("EIP712Domain(string name,string version,uint256 chainId,address verifyingContract)"),
            keccak256("USDC"),
            keccak256("2"),
            block.chainid,
            address(this)
        )
    );
    mapping(address => mapping(bytes32 => bool)) public authorizationState;

    event Transfer(address indexed from, address indexed to, uint256 value);

    function digestOf(address from, address to, uint256 value, uint256 validAfter, uint256 validBefore, bytes32 nonce)
        public
        view
        returns (bytes32)
    {
        bytes32 structHash = keccak256(abi.encode(TYPEHASH, from, to, value, validAfter, validBefore, nonce));
        return keccak256(abi.encodePacked(hex"1901", DOMAIN_SEPARATOR, structHash));
    }

    function receiveWithAuthorization(
        address from,
        address to,
        uint256 value,
        uint256 validAfter,
        uint256 validBefore,
        bytes32 nonce,
        bytes calldata signature
    ) external {
        require(to == msg.sender, "FiatTokenV2: caller must be the payee");
        require(block.timestamp > validAfter && block.timestamp < validBefore, "FiatTokenV2: authorization window");
        require(!authorizationState[from][nonce], "FiatTokenV2: authorization is used or canceled");
        bytes32 digest = digestOf(from, to, value, validAfter, validBefore, nonce);
        require(IVouches(from).isValidSignature(digest, signature) == 0x1626ba7e, "FiatTokenV2: invalid signature");
        authorizationState[from][nonce] = true;
        balanceOf[from] -= value;
        balanceOf[to] += value;
        emit Transfer(from, to, value);
    }
}

/// The escrow's collector of EIP-3009 deposits, with the deployed one's rules.
contract CollectorStandIn is ICollects {
    address public immutable x402BatchSettlement;

    constructor(address escrow) {
        x402BatchSettlement = escrow;
    }

    function collect(address payer, address token, uint256 amount, bytes32 channelId, bytes calldata data) external {
        require(msg.sender == x402BatchSettlement, "OnlyX402BatchSettlement");
        (uint256 validAfter, uint256 validBefore, uint256 salt, bytes memory signature) =
            abi.decode(data, (uint256, uint256, uint256, bytes));
        ReceivingToken(token).receiveWithAuthorization(
            payer, address(this), amount, validAfter, validBefore, keccak256(abi.encode(channelId, salt)), signature
        );
        MockToken(token).transfer(x402BatchSettlement, amount);
    }
}

/// What the escrow says of a channel: the CLI finds a channel's terms and a
/// withdrawal's times by these.
interface IChannelEvents {
    event ChannelCreated(bytes32 indexed channelId, IX402BatchSettlement.ChannelConfig config);
    event WithdrawInitiated(bytes32 indexed channelId, uint128 amount, uint40 finalizeAfter);
    event WithdrawFinalized(bytes32 indexed channelId, address indexed sender, uint128 amount);
}

/// The escrow with the rules of the deployed one that a payer and a seller
/// meet, without its signed claims and refunds. `X402ChannelDeployedTest` runs
/// the same tests on the deployed code: a rule this has and that has not, or
/// the other way round, fails there.
contract ChannelEscrowStandIn is IChannelEvents {
    struct State {
        uint128 balance;
        uint128 totalClaimed;
    }

    struct Withdrawal {
        uint128 amount;
        uint40 initiatedAt;
    }

    bytes32 internal constant CHANNEL_TYPEHASH = keccak256(
        "ChannelConfig(address payer,address payerAuthorizer,address receiver,address receiverAuthorizer,address token,uint40 withdrawDelay,bytes32 salt)"
    );
    bytes32 internal constant VOUCHER_TYPEHASH = keccak256("Voucher(bytes32 channelId,uint128 maxClaimableAmount)");

    bytes32 internal immutable DOMAIN;
    mapping(bytes32 => State) public channels;
    mapping(bytes32 => Withdrawal) public pendingWithdrawals;
    mapping(address => mapping(address => uint128)) internal unsettled;

    constructor(string memory name) {
        DOMAIN = keccak256(
            abi.encode(
                keccak256("EIP712Domain(string name,string version,uint256 chainId,address verifyingContract)"),
                keccak256(bytes(name)),
                keccak256("1"),
                block.chainid,
                address(this)
            )
        );
    }

    function getChannelId(IX402BatchSettlement.ChannelConfig memory c) public view returns (bytes32) {
        return keccak256(abi.encodePacked(hex"1901", DOMAIN, keccak256(abi.encode(CHANNEL_TYPEHASH, c))));
    }

    function getVoucherDigest(bytes32 id, uint128 amount) public view virtual returns (bytes32) {
        return keccak256(abi.encodePacked(hex"1901", DOMAIN, keccak256(abi.encode(VOUCHER_TYPEHASH, id, amount))));
    }

    function deposit(
        IX402BatchSettlement.ChannelConfig calldata c,
        uint128 amount,
        address collector,
        bytes calldata data
    ) external {
        require(c.payer != address(0) && c.receiver != address(0) && c.receiverAuthorizer != address(0), "InvalidChannel");
        require(c.withdrawDelay >= 15 minutes && c.withdrawDelay <= 30 days, "WithdrawDelayOutOfRange");
        require(amount != 0, "ZeroDeposit");
        bytes32 id = getChannelId(c);
        channels[id].balance += amount;
        uint256 before = MockToken(c.token).balanceOf(address(this));
        ICollects(collector).collect(c.payer, c.token, amount, id, data);
        require(MockToken(c.token).balanceOf(address(this)) == before + amount, "DepositCollectionFailed");
        if (channels[id].balance == amount && channels[id].totalClaimed == 0) emit ChannelCreated(id, c);
    }

    function claim(IChannels.VoucherClaim[] calldata claims) external {
        for (uint256 i; i < claims.length; i++) {
            IX402BatchSettlement.ChannelConfig calldata c = claims[i].voucher.channel;
            require(msg.sender == c.receiver || msg.sender == c.receiverAuthorizer, "NotAuthorizedToClaim");
            bytes32 id = getChannelId(c);
            State storage s = channels[id];
            uint128 total = claims[i].totalClaimed;
            if (total <= s.totalClaimed) continue;
            require(total <= claims[i].voucher.maxClaimableAmount, "ClaimExceedsCeiling");
            require(total <= s.balance, "ClaimExceedsBalance");
            require(c.payerAuthorizer == address(0), "the stand-in knows no authorizer");
            bytes32 digest = getVoucherDigest(id, claims[i].voucher.maxClaimableAmount);
            require(IVouches(c.payer).isValidSignature(digest, claims[i].signature) == 0x1626ba7e, "InvalidSignature");
            unsettled[c.receiver][c.token] += total - s.totalClaimed;
            s.totalClaimed = total;
        }
    }

    function settle(address receiver, address token) external {
        uint128 amount = unsettled[receiver][token];
        unsettled[receiver][token] = 0;
        MockToken(token).transfer(receiver, amount);
    }

    function initiateWithdraw(IX402BatchSettlement.ChannelConfig calldata c, uint128 amount) external {
        require(msg.sender == c.payer, "InvalidChannel");
        require(amount != 0, "NothingToWithdraw");
        bytes32 id = getChannelId(c);
        require(pendingWithdrawals[id].initiatedAt == 0, "WithdrawalAlreadyPending");
        require(amount <= channels[id].balance - channels[id].totalClaimed, "WithdrawAmountExceedsAvailable");
        pendingWithdrawals[id] = Withdrawal(amount, uint40(block.timestamp));
        emit WithdrawInitiated(id, amount, uint40(block.timestamp) + c.withdrawDelay);
    }

    function finalizeWithdraw(IX402BatchSettlement.ChannelConfig calldata c) external {
        require(msg.sender == c.payer, "NotAuthorizedToFinalizeWithdraw");
        bytes32 id = getChannelId(c);
        Withdrawal memory w = pendingWithdrawals[id];
        require(w.initiatedAt != 0, "WithdrawalNotPending");
        require(block.timestamp >= uint256(w.initiatedAt) + c.withdrawDelay, "WithdrawDelayNotElapsed");
        delete pendingWithdrawals[id];
        uint128 available = channels[id].balance - channels[id].totalClaimed;
        uint128 amount = w.amount > available ? available : w.amount;
        channels[id].balance -= amount;
        MockToken(c.token).transfer(c.payer, amount);
        emit WithdrawFinalized(id, msg.sender, amount);
    }

    function refund(IX402BatchSettlement.ChannelConfig calldata c, uint128 amount) external {
        require(msg.sender == c.receiver || msg.sender == c.receiverAuthorizer, "NotAuthorizedToRefund");
        bytes32 id = getChannelId(c);
        uint128 available = channels[id].balance - channels[id].totalClaimed;
        if (amount > available) amount = available;
        channels[id].balance -= amount;
        MockToken(c.token).transfer(c.payer, amount);
    }
}

/// An escrow that names channels as the real one and hashes vouchers otherwise.
contract OtherVoucherEscrow is ChannelEscrowStandIn("x402 Batch Settlement") {
    function getVoucherDigest(bytes32 id, uint128 amount) public view override returns (bytes32) {
        return keccak256(abi.encode(super.getVoucherDigest(id, amount)));
    }
}

/// What `X402ChannelDecoder` allows and refuses, asked directly.
contract X402ChannelDecoderTest is Test {
    uint32 internal constant LIFE = 1 hours;
    uint32 internal constant DELAY = 1 days;
    uint48 internal constant BEFORE = 1_800_000_000;

    address internal acct = makeAddr("the account");
    address internal seller = makeAddr("a seller");
    address internal another = makeAddr("another seller");
    address internal claimer = makeAddr("the seller's claimer");

    ReceivingToken internal usd;
    ChannelEscrowStandIn internal escrow;
    CollectorStandIn internal collector;
    X402ChannelDecoder internal channels;

    function setUp() public {
        usd = new ReceivingToken();
        escrow = new ChannelEscrowStandIn("x402 Batch Settlement");
        collector = new CollectorStandIn(address(escrow));
        channels = _build(address(escrow), address(collector), address(usd));
    }

    function _build(address escrow_, address collector_, address token_) internal returns (X402ChannelDecoder) {
        return X402ChannelDecoder(deployed("X402ChannelDecoder", abi.encode(escrow_, collector_, token_)));
    }

    function build(address escrow_, address collector_, address token_) external returns (X402ChannelDecoder) {
        return _build(escrow_, collector_, token_);
    }

    function _config() internal view returns (X402ChannelDecoder.Config memory c) {
        (c.maxLife, c.maxWithdrawDelay) = (LIFE, DELAY);
        c.receivers = new address[](2);
        (c.receivers[0], c.receivers[1]) = (another, seller);
    }

    function _channel() internal view returns (IX402BatchSettlement.ChannelConfig memory) {
        return IX402BatchSettlement.ChannelConfig(acct, address(0), seller, claimer, address(usd), DELAY, keccak256("1"));
    }

    function _deposit() internal view returns (X402ChannelDecoder.Deposit memory) {
        return X402ChannelDecoder.Deposit(_channel(), 50e6, BEFORE, 7);
    }

    function _refused(bytes memory order, bytes memory why) internal {
        bytes memory config = abi.encode(_config());
        vm.expectRevert(why);
        channels.judge(acct, config, order);
    }

    // --- a deposit ---

    /// Every word of the answer, against the token's and the escrow's own hashes.
    function test_channelDecoder_aDeposit() public view {
        X402ChannelDecoder.Deposit memory d = _deposit();
        (address token, uint256 most, uint48 notBefore, uint48 validTo, bytes32 digest) =
            channels.judge(acct, abi.encode(_config()), abi.encode(d));
        assertEq(token, address(usd));
        assertEq(most, 50e6);
        assertEq(notBefore, BEFORE - LIFE);
        assertEq(validTo, BEFORE - 1);
        bytes32 nonce = keccak256(abi.encode(escrow.getChannelId(d.channel), uint256(7)));
        assertEq(digest, usd.digestOf(acct, address(collector), 50e6, 0, BEFORE, nonce));
    }

    /// The hashes for any channel, amount, end and salt, and of any voucher.
    function testFuzz_channelDecoder_hashesAsTheEscrowAndTheToken(X402ChannelDecoder.Deposit memory d, uint128 amount)
        public
        view
    {
        (d.channel.payer, d.channel.payerAuthorizer, d.channel.receiver) = (acct, address(0), seller);
        (d.channel.token, d.channel.withdrawDelay) = (address(usd), uint40(bound(d.channel.withdrawDelay, 0, DELAY)));
        d.validBefore = uint48(bound(d.validBefore, 2, type(uint48).max));
        bytes32 id = escrow.getChannelId(d.channel);
        (, uint256 most, uint48 notBefore, uint48 validTo, bytes32 digest) =
            channels.judge(acct, abi.encode(_config()), abi.encode(d));
        assertEq(most, d.amount);
        assertEq(validTo, d.validBefore - 1);
        assertEq(notBefore, d.validBefore > LIFE ? d.validBefore - LIFE : 0);
        assertEq(digest, _tokensDigest(d, id));
        bytes memory entry = abi.encodePacked(d.amount, d.validBefore, d.salt);
        (address token, bytes32 hash, bytes32[] memory paid) =
            channels.voucher(acct, id, amount, bytes.concat(entry, entry));
        assertEq(token, address(usd));
        assertEq(hash, escrow.getVoucherDigest(id, amount));
        assertEq(paid.length, 2, "one for each listed, told apart by nobody here");
        assertEq(paid[0], digest);
        assertEq(paid[1], digest);
    }

    function _tokensDigest(X402ChannelDecoder.Deposit memory d, bytes32 id) internal view returns (bytes32) {
        return usd.digestOf(
            acct, address(collector), d.amount, 0, d.validBefore, keccak256(abi.encode(id, d.salt))
        );
    }

    /// Each rule of a deposit, broken alone.
    function test_channelDecoder_whatADepositMayNotSay() public {
        address other = makeAddr("somebody else");
        X402ChannelDecoder.Deposit memory d = _deposit();
        d.channel.payer = other;
        _refused(abi.encode(d), abi.encodeWithSelector(X402ChannelDecoder.PayerIsNotTheAccount.selector, other));
        d = _deposit();
        d.channel.payerAuthorizer = other;
        _refused(abi.encode(d), abi.encodeWithSelector(X402ChannelDecoder.PayerAuthorizerNamed.selector, other));
        d = _deposit();
        d.channel.receiver = other;
        _refused(abi.encode(d), abi.encodeWithSelector(X402ChannelDecoder.ReceiverNotListed.selector, other));
        d.channel.receiver = address(0);
        _refused(abi.encode(d), abi.encodeWithSelector(X402ChannelDecoder.ReceiverNotListed.selector, address(0)));
        d = _deposit();
        d.channel.token = other;
        _refused(abi.encode(d), abi.encodeWithSelector(X402ChannelDecoder.AnotherToken.selector, other));
        d = _deposit();
        d.channel.withdrawDelay = DELAY + 1;
        _refused(abi.encode(d), abi.encodeWithSelector(X402ChannelDecoder.WithdrawDelayTooLong.selector, DELAY + 1));
        for (uint48 before; before < 2; before++) {
            d = _deposit();
            d.validBefore = before;
            _refused(abi.encode(d), abi.encodeWithSelector(X402ChannelDecoder.AlreadyOver.selector));
        }
    }

    /// Zero is no receiver, whatever the owner's list says.
    function test_channelDecoder_neverAReceiverOfZero() public {
        X402ChannelDecoder.Config memory c = _config();
        c.receivers[0] = address(0);
        X402ChannelDecoder.Deposit memory d = _deposit();
        d.channel.receiver = address(0);
        vm.expectRevert(abi.encodeWithSelector(X402ChannelDecoder.ReceiverNotListed.selector, address(0)));
        channels.judge(acct, abi.encode(c), abi.encode(d));
    }

    /// Ten whole words and no other form: a word too wide for its type, a byte
    /// less and a byte more are no deposit.
    function test_channelDecoder_oneEncodingOfADeposit() public {
        bytes memory order = abi.encode(_deposit());
        assertEq(order.length, 320);
        bytes memory config = abi.encode(_config());
        // payer, payerAuthorizer, receiver, receiverAuthorizer, token, withdrawDelay, amount, validBefore
        uint8[8] memory narrow = [0, 1, 2, 3, 4, 5, 7, 8];
        for (uint256 i; i < narrow.length; i++) {
            bytes memory wide = bytes.concat(order);
            wide[uint256(narrow[i]) * 32] = 0x01;
            vm.expectRevert(bytes(""));
            channels.judge(acct, config, wide);
        }
        _refused(bytes.concat(order, hex"00"), abi.encodeWithSelector(X402ChannelDecoder.NotAnOrder.selector));
        bytes memory less = bytes.concat(order);
        assembly ("memory-safe") {
            mstore(less, 319)
        }
        _refused(less, abi.encodeWithSelector(X402ChannelDecoder.NotAnOrder.selector));
        _refused("", abi.encodeWithSelector(X402ChannelDecoder.NotAnOrder.selector));
        _refused(hex"010203", abi.encodeWithSelector(X402ChannelDecoder.NotAnOrder.selector));
    }

    // --- a withdrawal ---

    function test_channelDecoder_theTwoCallsOfAWithdrawal() public view {
        // of a channel to a seller who is on no list any more: what is there still comes back
        IX402BatchSettlement.ChannelConfig memory c = _channel();
        c.receiver = address(0xDE115);
        bytes[2] memory calls = [
            abi.encodeCall(IX402BatchSettlement.initiateWithdraw, (c, 10e6)),
            abi.encodeCall(IX402BatchSettlement.finalizeWithdraw, (c))
        ];
        for (uint256 i; i < calls.length; i++) {
            (address token, uint256 most, uint48 notBefore, uint48 validTo, bytes32 digest) =
                channels.judge(acct, abi.encode(_config()), calls[i]);
            assertEq(token, address(0));
            assertEq(most, 0);
            assertEq(notBefore, 0);
            assertEq(validTo, 0, "a call, not an order");
            assertEq(digest, VenueCalls.digest(0, calls[i]));
        }
    }

    function test_channelDecoder_whatAWithdrawalMayNotBe() public {
        IX402BatchSettlement.ChannelConfig memory c = _channel();
        c.payer = makeAddr("another payer");
        // the account as another payer's authorizer: the escrow would let it
        c.payerAuthorizer = acct;
        bytes memory why = abi.encodeWithSelector(X402ChannelDecoder.PayerIsNotTheAccount.selector, c.payer);
        _refused(abi.encodeCall(IX402BatchSettlement.initiateWithdraw, (c, 10e6)), why);
        _refused(abi.encodeCall(IX402BatchSettlement.finalizeWithdraw, (c)), why);
        c = _channel();
        why = abi.encodeWithSelector(X402ChannelDecoder.NotAnOrder.selector);
        // a tail, a cut, one call's arguments under the other's selector
        bytes memory begin = abi.encodeCall(IX402BatchSettlement.initiateWithdraw, (c, 10e6));
        bytes memory end = abi.encodeCall(IX402BatchSettlement.finalizeWithdraw, (c));
        _refused(bytes.concat(begin, bytes32(0)), why);
        _refused(bytes.concat(end, bytes32(0)), why);
        _refused(bytes.concat(IX402BatchSettlement.finalizeWithdraw.selector, abi.encode(c, uint128(10e6))), why);
        _refused(bytes.concat(IX402BatchSettlement.initiateWithdraw.selector, abi.encode(c)), why);
        // an amount wider than its type
        begin[4 + 7 * 32] = 0x01;
        _refused(begin, "");
    }

    /// Every other function of the escrow that changes something.
    function test_channelDecoder_everyOtherFunctionIsRefused() public {
        IX402BatchSettlement.ChannelConfig memory c = _channel();
        IChannels.VoucherClaim[] memory none = new IChannels.VoucherClaim[](0);
        bytes[] memory data = new bytes[](1);
        data[0] = abi.encodeCall(IX402BatchSettlement.finalizeWithdraw, (c));
        bytes[7] memory calls = [
            abi.encodeCall(IChannels.deposit, (c, 1, address(collector), "")),
            abi.encodeCall(IChannels.claim, (none)),
            abi.encodeCall(IChannels.settle, (seller, address(usd))),
            abi.encodeCall(IChannels.refund, (c, 1)),
            abi.encodeWithSignature("claimWithSignature(address,bytes32,bytes)", claimer, bytes32(0), ""),
            abi.encodeWithSignature(
                "refundWithSignature((address,address,address,address,address,uint40,bytes32),uint128,uint256,bytes)",
                c,
                1,
                0,
                ""
            ),
            abi.encodeWithSignature("multicall(bytes[])", data)
        ];
        for (uint256 i; i < calls.length; i++) {
            _refused(calls[i], abi.encodeWithSelector(X402ChannelDecoder.NotAnOrder.selector));
        }
    }

    // --- the rest of it ---

    /// An amount past the escrow's type, and deposits that are no whole number of entries.
    function test_channelDecoder_aVouchersForm() public {
        bytes32 id = keccak256("a channel");
        (,, bytes32[] memory none) = channels.voucher(acct, id, type(uint128).max, "");
        assertEq(none.length, 0);
        vm.expectRevert(X402ChannelDecoder.NotAnOrder.selector);
        channels.voucher(acct, id, uint256(type(uint128).max) + 1, "");
        uint8[4] memory lengths = [1, 53, 55, 107];
        for (uint256 i; i < lengths.length; i++) {
            bytes memory entries = new bytes(lengths[i]);
            vm.expectRevert(X402ChannelDecoder.NotAnOrder.selector);
            channels.voucher(acct, id, 1, entries);
        }
    }

    function test_channelDecoder_untouched() public {
        X402ChannelDecoder.Deposit memory d = _deposit();
        assertTrue(channels.untouched(acct, abi.encode(d)));
        bytes32 nonce = keccak256(abi.encode(escrow.getChannelId(d.channel), d.salt));
        vm.mockCall(address(usd), abi.encodeCall(IERC3009Token.authorizationState, (acct, nonce)), abi.encode(true));
        assertFalse(channels.untouched(acct, abi.encode(d)), "taken, or cancelled");
        d.salt++;
        assertTrue(channels.untouched(acct, abi.encode(d)), "another deposit into the channel");
        assertFalse(channels.untouched(acct, abi.encodeCall(IX402BatchSettlement.finalizeWithdraw, (d.channel))));
    }

    /// The longest list, in the gas the policy gives a decoder (`PolicyRecords.JUDGE_GAS`).
    function test_channelDecoder_theLongestListFitsTheGasBound() public view {
        X402ChannelDecoder.Config memory c = _config();
        c.receivers = _full(16);
        X402ChannelDecoder.Deposit memory d = _deposit();
        d.channel.receiver = c.receivers[15];
        (bool ok,) = address(channels).staticcall{gas: 150_000}(
            abi.encodeCall(X402ChannelDecoder.judge, (acct, abi.encode(c), abi.encode(d)))
        );
        assertTrue(ok);
    }

    function _full(uint256 length) internal pure returns (address[] memory list) {
        list = new address[](length);
        for (uint256 i; i < length; i++) list[i] = address(uint160(0x1000 + i));
    }

    /// ERC-7562 (house rule 4): none of the opcodes a validation may not run,
    /// as `JobEscrowDecoderTest` checks them.
    function test_channelDecoder_noOpcodeValidationMayNotRun() public view {
        bytes memory code = address(channels).code;
        assertGt(code.length, 0);
        bytes memory banned = hex"42434041444548494a31323a4754555c5df0f1f2f4f5ff";
        uint256 mask;
        for (uint256 b; b < banned.length; b++) mask |= 1 << uint8(banned[b]);
        for (uint256 k; k < code.length; k++) {
            uint8 op = uint8(code[k]);
            assertEq((mask >> op) & 1, 0, string.concat("a banned opcode at ", vm.toString(k)));
            if (op >= 0x60 && op <= 0x7f) k += op - 0x5f;
        }
    }

    function _badConfig(X402ChannelDecoder.Config memory c) internal {
        vm.expectRevert(X402ChannelDecoder.InvalidConfig.selector);
        channels.checkConfig(abi.encode(c));
    }

    function test_channelDecoder_checkConfig() public {
        X402ChannelDecoder.Config memory c = _config();
        assertTrue(channels.checkConfig(abi.encode(c)));
        c.maxLife = 0;
        _badConfig(c);
        c = _config();
        c.maxWithdrawDelay = 15 minutes - 1;
        _badConfig(c);
        c.maxWithdrawDelay = 15 minutes;
        assertTrue(channels.checkConfig(abi.encode(c)));
        c.maxWithdrawDelay = 30 days;
        assertTrue(channels.checkConfig(abi.encode(c)));
        c.maxWithdrawDelay = 30 days + 1;
        _badConfig(c);
        c = _config();
        c.receivers[1] = c.receivers[0];
        _badConfig(c);
        c.receivers[1] = address(0);
        _badConfig(c);
        c.receivers = new address[](0);
        _badConfig(c);
        c.receivers = _full(16);
        assertTrue(channels.checkConfig(abi.encode(c)));
        c.receivers = _full(17);
        _badConfig(c);
        // and `judge` does not read past the bound either
        X402ChannelDecoder.Deposit memory d = _deposit();
        d.channel.receiver = c.receivers[0];
        vm.expectRevert(X402ChannelDecoder.InvalidConfig.selector);
        channels.judge(acct, abi.encode(c), abi.encode(d));
    }

    /// What the constructor asks for: a collector of this escrow, an escrow
    /// that hashes as this decoder does, a token with a domain.
    function test_channelDecoder_whatItIsBuiltOn() public {
        assertEq(channels.venue(), address(escrow));
        assertEq(channels.spender(), address(collector));
        assertEq(channels.token(), address(usd));
        assertEq(channels.VERSION(), "0.1.0");
        address second = address(new ChannelEscrowStandIn("x402 Batch Settlement"));
        vm.expectRevert(X402ChannelDecoder.NotTheEscrow.selector);
        this.build(second, address(collector), address(usd));
        ChannelEscrowStandIn named = new ChannelEscrowStandIn("another escrow");
        address its = address(new CollectorStandIn(address(named)));
        vm.expectRevert(X402ChannelDecoder.NotTheEscrow.selector);
        this.build(address(named), its, address(usd));
        address hashing = address(new OtherVoucherEscrow());
        its = address(new CollectorStandIn(hashing));
        vm.expectRevert(X402ChannelDecoder.NotTheEscrow.selector);
        this.build(hashing, its, address(usd));
        address plain = address(new MockToken());
        vm.expectRevert();
        this.build(address(escrow), address(collector), plain);
    }
}

/// A venue's decoder that says yes to everything about its channels: any hash
/// is a voucher, if it is given as the channel's name, and any words are deposits.
contract EchoDecoder {
    address public venue;
    address public spender;
    address internal token;

    constructor(address venue_, address token_) {
        (venue, spender, token) = (venue_, venue_, token_);
    }

    function setToken(address token_) external {
        token = token_;
    }

    function voucher(address, bytes32 channel, uint256, bytes calldata deposits)
        external
        view
        returns (address, bytes32, bytes32[] memory paid)
    {
        paid = new bytes32[](deposits.length / 32);
        for (uint256 i; i < paid.length; i++) paid[i] = bytes32(deposits[i * 32:]);
        return (token, channel, paid);
    }

    /// An order of 100e6 under the digest it names.
    function judge(address, bytes calldata, bytes calldata order)
        external
        view
        returns (address, uint256, uint48, uint48, bytes32)
    {
        return (token, 100e6, 0, uint48(block.timestamp + 60), abi.decode(order, (bytes32)));
    }
}

/// Somebody who puts tokens of their own into a channel.
contract Gift is ICollects {
    function collect(address, address token, uint256 amount, bytes32, bytes calldata) external {
        MockToken(token).transfer(msg.sender, amount);
    }
}

/// A channel under the mandate, on Kernel and through the EntryPoint: paid
/// into, claimed from by vouchers, withdrawn from (#673).
contract X402ChannelTradingTest is TradingTest {
    PermissionId internal constant NEXT_ID = PermissionId.wrap(0x6e657874); // "next"
    uint32 internal constant TAKEN_WITHIN = 1 hours;
    uint32 internal constant DELAY = 1 days;

    /// A deposit as the agent keeps it: its digest, and its entry in a voucher's signature.
    struct Kept {
        bytes32 digest;
        bytes entry;
    }

    IChannels internal escrow;
    address internal collector;
    X402ChannelDecoder internal channels;
    VoucherValidator internal vouchers;
    address internal seller = makeAddr("a seller");
    address internal claimer = makeAddr("the seller's claimer");
    address internal stranger = makeAddr("a stranger");
    uint256 internal salts;
    // Map of permission and channel => the deposits registered, by digest
    mapping(bytes32 => Kept[]) internal kept;

    // --- the world ---

    /// The escrow the tests run on, and its collector.
    function _newEscrow() internal virtual returns (address escrow_, address collector_) {
        escrow_ = address(new ChannelEscrowStandIn("x402 Batch Settlement"));
        collector_ = address(new CollectorStandIn(escrow_));
    }

    function _withChannels() internal {
        _world();
        usd = new ReceivingToken();
        usd.mint(acct, 10_000e6);
        address place;
        (place, collector) = _newEscrow();
        escrow = IChannels(place);
        channels =
            X402ChannelDecoder(deployed("X402ChannelDecoder", abi.encode(address(escrow), collector, address(usd))));
        assertTrue(channels.checkConfig(_config()));
        vouchers = VoucherValidator(deployed("VoucherValidator", abi.encode(address(policy), address(signer))));
        _install(TRD_ID, _channelParams());
        _installVouchers();
    }

    /// The owner's one step more: the validator, with no data and no selector.
    function _installVouchers() internal {
        _send(
            _rootOp(
                _singleCall(
                    acct, 0, _installCall(_validatorId(), Kernel(payable(acct)).currentNonce(), "")
                )
            )
        );
        assertTrue(vouchers.isInitialized(acct), "installed");
    }

    function _validatorId() internal view returns (ValidationId) {
        return ValidatorLib.validatorToIdentifier(IValidator(address(vouchers)));
    }

    function _config() internal view returns (bytes memory) {
        X402ChannelDecoder.Config memory c;
        (c.maxLife, c.maxWithdrawDelay) = (TAKEN_WITHIN, DELAY);
        c.receivers = new address[](1);
        c.receivers[0] = seller;
        return abi.encode(c);
    }

    function _channelParams() internal view returns (bytes memory) {
        return _params(DAY, _venues(address(channels), address(channels).codehash, keccak256(_config())));
    }

    // --- the agent's steps ---

    function _channel(uint256 salt) internal view returns (IX402BatchSettlement.ChannelConfig memory) {
        return IX402BatchSettlement.ChannelConfig(
            acct, address(0), seller, claimer, address(usd), DELAY, bytes32(salt)
        );
    }

    function _deposit(IX402BatchSettlement.ChannelConfig memory c, uint128 amount)
        internal
        returns (X402ChannelDecoder.Deposit memory)
    {
        return X402ChannelDecoder.Deposit(c, amount, uint48(block.timestamp + 10 minutes), ++salts);
    }

    function _registration(bytes memory order) internal view returns (bytes memory) {
        return abi.encodeCall(AgentPolicy.orderRegister, (address(channels), _config(), order));
    }

    function _registerOp(X402ChannelDecoder.Deposit memory d) internal view returns (PackedUserOperation memory) {
        return _periodOp(TRD_ID, _today(), address(policy), 0, _registration(abi.encode(d)));
    }

    function _registerUnder(PermissionId id, X402ChannelDecoder.Deposit memory d) internal {
        _send(_periodOp(id, _today(), address(policy), 0, _registration(abi.encode(d))));
        kept[_key(id, escrow.getChannelId(d.channel))].push(Kept(_depositDigest(d), _entry(d)));
    }

    function _key(PermissionId id, bytes32 channel) internal pure returns (bytes32) {
        return keccak256(abi.encode(id, channel));
    }

    function _entry(X402ChannelDecoder.Deposit memory d) internal pure returns (bytes memory) {
        return abi.encodePacked(d.amount, d.validBefore, d.salt);
    }

    /// The deposits kept for a channel, in ascending order of their digests.
    function _entries(PermissionId id, bytes32 channel) internal view returns (bytes memory all) {
        Kept[] storage list = kept[_key(id, channel)];
        bytes32 last;
        for (uint256 n; n < list.length; n++) {
            uint256 next = type(uint256).max;
            for (uint256 i; i < list.length; i++) {
                if (list[i].digest > last && (next == type(uint256).max || list[i].digest < list[next].digest)) next = i;
            }
            last = list[next].digest;
            all = bytes.concat(all, list[next].entry);
        }
    }

    function _depositDigest(X402ChannelDecoder.Deposit memory d) internal view returns (bytes32) {
        bytes32 nonce = keccak256(abi.encode(escrow.getChannelId(d.channel), d.salt));
        return ReceivingToken(address(usd)).digestOf(acct, collector, d.amount, 0, d.validBefore, nonce);
    }

    /// The agent's word for a registered hash, through its permission.
    function _byPermission(PermissionId id, bytes32 digest) internal view returns (bytes memory) {
        return
            abi.encodePacked(bytes1(0x02), PermissionId.unwrap(id), bytes1(0xff), _sign(AGENT, _kernelWrapped(digest)));
    }

    /// Anybody brings the deposit into the escrow.
    function _bring(PermissionId id, X402ChannelDecoder.Deposit memory d) internal {
        bytes memory data =
            abi.encode(uint256(0), uint256(d.validBefore), d.salt, _byPermission(id, _depositDigest(d)));
        vm.prank(stranger);
        escrow.deposit(d.channel, d.amount, collector, data);
    }

    function bring(X402ChannelDecoder.Deposit memory d) external {
        _bring(TRD_ID, d);
    }

    function _paidIn(IX402BatchSettlement.ChannelConfig memory c, uint128 amount) internal {
        X402ChannelDecoder.Deposit memory d = _deposit(c, amount);
        _registerUnder(TRD_ID, d);
        _bring(TRD_ID, d);
    }

    /// The agent's word for a voucher, through the validator: what it says and what it is signed over.
    function _signature(PermissionId id, address decoder_, bytes32 channel, uint128 amount, bytes32 digest, bytes memory paid)
        internal
        view
        returns (bytes memory)
    {
        return abi.encodePacked(
            bytes1(0x01),
            address(vouchers),
            PermissionId.unwrap(id),
            decoder_,
            channel,
            amount,
            _sign(AGENT, _kernelWrapped(digest)),
            paid
        );
    }

    function _voucherUnder(PermissionId id, bytes32 channel, uint128 amount) internal view returns (bytes memory) {
        return _signature(
            id, address(channels), channel, amount, escrow.getVoucherDigest(channel, amount), _entries(id, channel)
        );
    }

    function _voucher(IX402BatchSettlement.ChannelConfig memory c, uint128 amount) internal view returns (bytes memory) {
        return _voucherUnder(TRD_ID, escrow.getChannelId(c), amount);
    }

    function _asks(bytes32 digest, bytes memory signature) internal view returns (bool) {
        try Kernel(payable(acct)).isValidSignature(digest, signature) returns (bytes4 r) {
            return r == 0x1626ba7e;
        } catch {
            return false;
        }
    }

    function _goodUnder(PermissionId id, bytes32 channel, uint128 amount) internal view returns (bool) {
        return _asks(escrow.getVoucherDigest(channel, amount), _voucherUnder(id, channel, amount));
    }

    function _good(IX402BatchSettlement.ChannelConfig memory c, uint128 amount) internal view returns (bool) {
        return _goodUnder(TRD_ID, escrow.getChannelId(c), amount);
    }

    function _row(IX402BatchSettlement.ChannelConfig memory c, uint128 most, uint128 total, bytes memory signature)
        internal
        pure
        returns (IChannels.VoucherClaim memory)
    {
        return IChannels.VoucherClaim(IChannels.Voucher(c, most), signature, total);
    }

    function _claim(IChannels.VoucherClaim memory row) internal {
        IChannels.VoucherClaim[] memory rows = new IChannels.VoucherClaim[](1);
        rows[0] = row;
        vm.prank(claimer);
        escrow.claim(rows);
    }

    function claim(IChannels.VoucherClaim memory row) external {
        _claim(row);
    }

    /// A claim the escrow refuses.
    function _claimsInVain(IChannels.VoucherClaim memory row) internal {
        vm.expectRevert();
        this.claim(row);
    }

    function _claimed(IX402BatchSettlement.ChannelConfig memory c) internal view returns (uint128 total) {
        (, total) = escrow.channels(escrow.getChannelId(c));
    }

    /// A call registered, and made in the leg after it.
    function _step(bytes memory call) internal view returns (PackedUserOperation memory op) {
        Execution[] memory legs = new Execution[](2);
        legs[0] = Execution(address(policy), 0, _registration(call));
        legs[1] = Execution(address(escrow), 0, call);
        op = _op(
            _permissionNonce(TRD_ID),
            abi.encodeWithSelector(
                Kernel.execute.selector, ExecMode.wrap(bytes32(CallType.unwrap(CALLTYPE_BATCH))), ExecLib.encodeBatch(legs)
            )
        );
        op.signature = abi.encodePacked(
            bytes1(0), bytes8(uint64(6)), bytes6(_today()), bytes1(0xff), _sign(AGENT, entryPoint.getUserOpHash(op))
        );
    }

    // --- a channel's life ---

    /// Paid in once, claimed from twice, and every claim is within what the
    /// budget was charged before the first voucher.
    function test_channel_paidInAndClaimed() public {
        _withChannels();
        IX402BatchSettlement.ChannelConfig memory c = _channel(1);
        X402ChannelDecoder.Deposit memory d = _deposit(c, 100e6);
        _registerUnder(TRD_ID, d);
        assertEq(_usdSpent(), 100e6, "charged when it is registered");
        assertEq(usd.balanceOf(acct), 10_000e6, "nothing has left the account yet");
        _bring(TRD_ID, d);
        assertEq(usd.balanceOf(acct), 9_900e6);
        assertEq(usd.balanceOf(address(escrow)), 100e6);

        bytes memory first = _voucher(c, 30e6);
        assertEq(first.length, 211, "what the seller sends with a claim, for one deposit");
        _claim(_row(c, 30e6, 30e6, first));
        _claim(_row(c, 100e6, 75e6, _voucher(c, 100e6)));
        assertEq(_claimed(c), 75e6);
        // an earlier voucher again takes nothing
        _claim(_row(c, 30e6, 30e6, first));
        assertEq(_claimed(c), 75e6);
        escrow.settle(seller, address(usd));
        assertEq(usd.balanceOf(seller), 75e6);
        assertEq(_usdSpent(), 100e6, "a voucher charges nothing");
    }

    /// A voucher is good up to what was charged for the channel, and one unit
    /// more is not, whatever is in the escrow.
    function test_channel_aVoucherIsHeldToTheCharge() public {
        _withChannels();
        IX402BatchSettlement.ChannelConfig memory c = _channel(1);
        assertFalse(_good(c, 0), "nothing was paid in: not even a voucher of nothing");
        assertFalse(_good(c, 1));
        _paidIn(c, 60e6);
        assertTrue(_good(c, 0));
        assertTrue(_good(c, 60e6));
        assertFalse(_good(c, 60e6 + 1));
        assertFalse(_good(c, type(uint128).max));
        // a second deposit adds to it
        _paidIn(c, 40e6);
        assertTrue(_good(c, 100e6));
        assertFalse(_good(c, 100e6 + 1));
        // somebody else's tokens in the channel do not
        Gift gift = new Gift();
        usd.mint(address(gift), 50e6);
        escrow.deposit(c, 50e6, address(gift), "");
        (uint128 balance,) = escrow.channels(escrow.getChannelId(c));
        assertEq(balance, 150e6);
        _claimsInVain(_row(c, 150e6, 150e6, _voucher(c, 150e6)));
        _claim(_row(c, 100e6, 100e6, _voucher(c, 100e6)));
        assertEq(_claimed(c), 100e6);
    }

    /// Any amount against any deposits: good exactly up to their sum.
    function testFuzz_channel_goodUpToTheSum(uint128 a, uint128 b, uint128 amount) public {
        _withChannels();
        (a, b) = (uint128(bound(a, 1, USD_MAX)), uint128(bound(b, 1, USD_MAX)));
        IX402BatchSettlement.ChannelConfig memory c = _channel(1);
        _registerUnder(TRD_ID, _deposit(c, a));
        _registerUnder(TRD_ID, _deposit(c, b));
        amount = uint128(bound(amount, 0, 3 * USD_MAX));
        assertEq(_good(c, amount), amount <= a + b);
        assertTrue(_good(c, a + b));
        assertFalse(_good(c, a + b + 1));
    }

    /// Which deposits the signature lists: each once, in order, of this
    /// channel, with the terms they were registered with.
    function test_channel_theDepositsASignatureLists() public {
        _withChannels();
        IX402BatchSettlement.ChannelConfig memory c = _channel(1);
        bytes32 id = escrow.getChannelId(c);
        X402ChannelDecoder.Deposit memory a = _deposit(c, 60e6);
        X402ChannelDecoder.Deposit memory b = _deposit(c, 40e6);
        if (_depositDigest(a) > _depositDigest(b)) (a, b) = (b, a);
        _registerUnder(TRD_ID, a);
        _registerUnder(TRD_ID, b);
        X402ChannelDecoder.Deposit memory other = _deposit(_channel(2), 60e6);
        _registerUnder(TRD_ID, other);
        X402ChannelDecoder.Deposit memory never = _deposit(c, 60e6);
        (bytes memory one, bytes memory two) = (_entry(a), _entry(b));
        assertTrue(_lists(id, 100e6, bytes.concat(one, two)), "the control");
        assertTrue(_lists(id, a.amount, one), "one is enough for its own amount");
        assertFalse(_lists(id, a.amount + 1, one));
        assertFalse(_lists(id, 1e6, ""), "none");
        assertFalse(_lists(id, 1e6, bytes.concat(one, one)), "one twice");
        assertFalse(_lists(id, 1e6, bytes.concat(one, two, two)));
        assertFalse(_lists(id, 1e6, bytes.concat(two, one)), "out of order");
        assertFalse(_lists(id, 1e6, _entry(other)), "another channel's");
        assertFalse(_lists(id, 1e6, _entry(never)), "one not registered");
        a.amount += 1;
        assertFalse(_lists(id, 1e6, _entry(a)), "another amount");
        assertFalse(_lists(id, 1e6, bytes.concat(one, hex"00")), "a byte more");
    }

    /// Sixteen deposits and no more, so that a seller knows the most a claim can cost it.
    function test_channel_aVoucherRestsOnSixteenDepositsAtMost() public {
        _withChannels();
        IX402BatchSettlement.ChannelConfig memory c = _channel(1);
        bytes32 id = escrow.getChannelId(c);
        for (uint256 i; i < 16; i++) {
            _registerUnder(TRD_ID, _deposit(c, 1e6));
        }
        assertTrue(_lists(id, 16e6, _entries(TRD_ID, id)));
        _registerUnder(TRD_ID, _deposit(c, 1e6));
        assertFalse(_lists(id, 17e6, _entries(TRD_ID, id)));
        assertFalse(_lists(id, 1e6, _entries(TRD_ID, id)));
    }

    /// The charge a voucher rests on is the mandate's for as long as the
    /// installation lasts: the end of the deposit's own time does not take it
    /// away, and there is no way to ask for it back, brought in or not.
    function test_channel_theRecordOfADepositIsNotGivenBack() public {
        _withChannels();
        IX402BatchSettlement.ChannelConfig memory c = _channel(1);
        X402ChannelDecoder.Deposit memory never = _deposit(c, 40e6);
        _registerUnder(TRD_ID, never);
        X402ChannelDecoder.Deposit memory d = _deposit(c, 60e6);
        _registerUnder(TRD_ID, d);
        _bring(TRD_ID, d);
        vm.warp(d.validBefore + 1);
        bytes32 perm = bytes32(PermissionId.unwrap(TRD_ID));
        for (uint256 i; i < 2; i++) {
            X402ChannelDecoder.Deposit memory one = i == 0 ? never : d;
            bytes32 nonce = keccak256(abi.encode(escrow.getChannelId(c), one.salt));
            vm.startPrank(acct);
            vm.expectRevert(PolicyRecords.X402NotRegistered.selector);
            PolicyRecords(address(policy)).x402Reclaim(perm, address(usd), collector, one.amount, 0, one.validBefore, nonce);
            vm.expectRevert();
            PolicyRecords(address(policy)).venueReclaim(perm, address(channels), abi.encode(one));
            vm.stopPrank();
        }
        assertEq(_usdSpent(), 100e6);
        assertTrue(_good(c, 100e6));
        _claimsInVain(_row(c, 100e6, 61e6, _voucher(c, 100e6)));
        _claim(_row(c, 100e6, 60e6, _voucher(c, 100e6)));
    }

    function _lists(bytes32 channel, uint128 amount, bytes memory paid) internal view returns (bool) {
        bytes32 digest = escrow.getVoucherDigest(channel, amount);
        return _asks(digest, _signature(TRD_ID, address(channels), channel, amount, digest, paid));
    }

    /// What the signature says is what the hash must be of; changed on the
    /// way, it is another voucher, and the key signed none.
    function test_channel_whatTheSignatureSays() public {
        _withChannels();
        _paidIn(_channel(1), 60e6);
        _paidIn(_channel(2), 60e6);
        bytes32 id = escrow.getChannelId(_channel(1));
        bytes32 other = escrow.getChannelId(_channel(2));
        bytes32 digest = escrow.getVoucherDigest(id, 10e6);
        bytes memory paid = _entries(TRD_ID, id);
        address d = address(channels);
        assertTrue(_asks(digest, _signature(TRD_ID, d, id, 10e6, digest, paid)), "the control");
        assertFalse(_asks(digest, _signature(TRD_ID, d, id, 11e6, digest, paid)), "another amount");
        assertFalse(_asks(digest, _signature(TRD_ID, d, other, 10e6, digest, _entries(TRD_ID, other))), "another channel");
        assertFalse(_asks(digest, _signature(TRD_ID, address(decoder), id, 10e6, digest, paid)), "no venue of the mandate");
        bytes memory nowhere = _signature(TRD_ID, address(0), id, 10e6, digest, paid);
        assertEq(Kernel(payable(acct)).isValidSignature(digest, nowhere), bytes4(0xffffffff), "an answer, not a revert");
        assertFalse(_asks(digest, _signature(AGENT_ID, d, id, 10e6, digest, paid)), "another permission of the account");
        assertFalse(_asks(digest, _signature(PermissionId.wrap(0x6e6f6e65), d, id, 10e6, digest, paid)), "none");
        // the key signed something else
        bytes32 wrong = keccak256("not the voucher");
        assertFalse(_asks(digest, _signature(TRD_ID, d, id, 10e6, wrong, paid)));
        // and nothing but a voucher is vouched for: not a hash it did sign, nor a deposit's own
        assertFalse(_asks(wrong, _signature(TRD_ID, d, id, 10e6, wrong, paid)));
        // the same voucher at another escrow
        bytes32 elsewhere = new ChannelEscrowStandIn("x402 Batch Settlement").getVoucherDigest(id, 10e6);
        assertFalse(_asks(elsewhere, _signature(TRD_ID, d, id, 10e6, elsewhere, paid)));
        // cut short, before the deposits begin
        bytes memory short = _signature(TRD_ID, d, id, 10e6, digest, "");
        for (uint256 length = 21; length < short.length; length += 9) {
            bytes memory cut = bytes.concat(short);
            assembly ("memory-safe") {
                mstore(cut, length)
            }
            assertFalse(_asks(digest, cut));
        }
    }

    /// Kernel's form of a signature good on every chain: the decoder's hash is
    /// this chain's alone, so no voucher is one, not even with the key's own
    /// signature of that form.
    function test_channel_noVoucherIsGoodOnEveryChain() public {
        _withChannels();
        _paidIn(_channel(1), 60e6);
        bytes32 id = escrow.getChannelId(_channel(1));
        bytes32 digest = escrow.getVoucherDigest(id, 10e6);
        bytes memory data = _signature(TRD_ID, address(channels), id, 10e6, digest, _entries(TRD_ID, id));
        assertTrue(_asks(digest, data));
        assertFalse(_asks(digest, bytes.concat(_head(data), MAGIC_VALUE_SIG_REPLAYABLE, _tail(data))));
        bytes32 agnostic = _onEveryChain(digest);
        assertTrue(_asks(digest, bytes.concat(hex"00", MAGIC_VALUE_SIG_REPLAYABLE, _sign(OWNER, agnostic))), "the control");
        // r and s stand after the mark, the validator and what the voucher names
        bytes memory rs = _sign(AGENT, agnostic);
        for (uint256 i; i < 64; i++) {
            data[1 + 20 + 72 + i] = rs[i];
        }
        assertFalse(_asks(digest, bytes.concat(_head(data), MAGIC_VALUE_SIG_REPLAYABLE, _tail(data))));
    }

    /// A hash as Kernel wraps it for a signature good on every chain: the account's domain with a chain id of 0.
    function _onEveryChain(bytes32 digest) internal view returns (bytes32) {
        (, string memory name, string memory version,,,,) = Kernel(payable(acct)).eip712Domain();
        bytes32 domain = keccak256(
            abi.encode(
                keccak256("EIP712Domain(string name,string version,uint256 chainId,address verifyingContract)"),
                keccak256(bytes(name)),
                keccak256(bytes(version)),
                0,
                acct
            )
        );
        return keccak256(abi.encodePacked(hex"1901", domain, keccak256(abi.encode(KERNEL_WRAPPER_TYPE_HASH, digest))));
    }

    function _head(bytes memory data) internal view returns (bytes memory) {
        return this.cut(data, 0, 21);
    }

    function _tail(bytes memory data) internal view returns (bytes memory) {
        return this.cut(data, 21, data.length);
    }

    function cut(bytes calldata data, uint256 from, uint256 to) external pure returns (bytes memory) {
        return data[from:to];
    }

    /// The permission alone still vouches for registered hashes and no voucher,
    /// and the validator for vouchers and no registered hash.
    function test_channel_eachForItsOwn() public {
        _withChannels();
        IX402BatchSettlement.ChannelConfig memory c = _channel(1);
        X402ChannelDecoder.Deposit memory d = _deposit(c, 60e6);
        _registerUnder(TRD_ID, d);
        bytes32 id = escrow.getChannelId(c);
        bytes32 deposit = _depositDigest(d);
        assertTrue(_asks(deposit, _byPermission(TRD_ID, deposit)));
        assertFalse(_asks(deposit, _signature(TRD_ID, address(channels), id, 60e6, deposit, _entry(d))));
        bytes32 voucher = escrow.getVoucherDigest(id, 60e6);
        assertFalse(_asks(voucher, _byPermission(TRD_ID, voucher)));
        assertTrue(_good(c, 60e6));
    }

    // --- whose channel ---

    /// Another permission of the account, with the same venue: it vouches for
    /// what it paid itself.
    function test_channel_theDepositsAreTheMandates() public {
        _withChannels();
        _install(NEXT_ID, _channelParams());
        IX402BatchSettlement.ChannelConfig memory c = _channel(1);
        bytes32 id = escrow.getChannelId(c);
        _paidIn(c, 60e6);
        bytes32 digest = escrow.getVoucherDigest(id, 1e6);
        assertFalse(_asks(digest, _signature(NEXT_ID, address(channels), id, 1e6, digest, _entries(TRD_ID, id))));
        _registerUnder(NEXT_ID, _deposit(c, 5e6));
        assertTrue(_goodUnder(NEXT_ID, id, 5e6));
        assertFalse(_goodUnder(NEXT_ID, id, 6e6));
    }

    /// A revoke stops the vouchers already given, and the same permission
    /// installed again starts without the channel. The owner gets the rest
    /// back with the root key.
    function test_channel_aRevokeStopsVouchersAndTheOwnerWithdraws() public {
        _withChannels();
        IX402BatchSettlement.ChannelConfig memory c = _channel(1);
        _paidIn(c, 100e6);
        _claim(_row(c, 30e6, 30e6, _voucher(c, 30e6)));
        bytes memory given = _voucher(c, 80e6);
        _send(_rootOp(_singleCall(acct, 0, _uninstallCall(ValidatorLib.permissionToIdentifier(TRD_ID)))));
        assertTrue(vouchers.isInitialized(acct), "the validator itself stays");
        _claimsInVain(_row(c, 80e6, 80e6, given));
        _install(TRD_ID, _channelParams());
        _claimsInVain(_row(c, 80e6, 80e6, given));

        _send(_rootOp(_singleCall(address(escrow), 0, abi.encodeCall(IX402BatchSettlement.initiateWithdraw, (c, 70e6)))));
        vm.warp(block.timestamp + DELAY);
        _send(_rootOp(_singleCall(address(escrow), 0, abi.encodeCall(IX402BatchSettlement.finalizeWithdraw, (c)))));
        assertEq(usd.balanceOf(acct), 10_000e6 - 30e6, "all but what was claimed");
    }

    /// Kernel can end every permission at once without uninstalling one: the
    /// policy hears nothing of it, and the validator asks the account.
    function test_channel_anInvalidatedPermissionVouchesForNothing() public {
        _withChannels();
        IX402BatchSettlement.ChannelConfig memory c = _channel(1);
        _paidIn(c, 60e6);
        assertTrue(_good(c, 60e6));
        uint32 next = Kernel(payable(acct)).currentNonce() + 1;
        _send(_rootOp(_singleCall(acct, 0, abi.encodeCall(Kernel.invalidateNonce, (next)))));
        assertFalse(vouchers.isInitialized(acct));
        assertFalse(_good(c, 60e6), "both ended");
        _installVouchers();
        assertFalse(_good(c, 60e6), "the validator again, and not the permission");
        (uint48 until,,,,,) = policy.configs(acct, TRD);
        assertEq(until, tradingExpiry, "the policy still holds the mandate");
    }

    function test_channel_aPauseStopsVouchersAlreadyGiven() public {
        _withChannels();
        IX402BatchSettlement.ChannelConfig memory c = _channel(1);
        _paidIn(c, 60e6);
        bytes memory given = _voucher(c, 20e6);
        vm.prank(acct);
        policy.pause(acct, TRD, address(channels), true);
        assertFalse(_good(c, 20e6));
        _claimsInVain(_row(c, 20e6, 20e6, given));
        vm.prank(acct);
        policy.pause(acct, TRD, address(channels), false);
        _claim(_row(c, 20e6, 20e6, given));
        assertEq(_claimed(c), 20e6);
    }

    /// The mandate's window is a voucher's window: it has none of its own.
    function test_channel_aVoucherLivesInTheMandatesWindow() public {
        _withChannels();
        IX402BatchSettlement.ChannelConfig memory c = _channel(1);
        _paidIn(c, 60e6);
        vm.warp(tradingExpiry);
        assertTrue(_good(c, 20e6), "periods after the deposit, to the mandate's last second");
        vm.warp(uint256(tradingExpiry) + 1);
        assertFalse(_good(c, 20e6));
        // and not before its first second, which only a clock set back can show
        vm.warp(T0);
        bytes memory params = _startingAt(uint48(T0 + 1 hours));
        _install(NEXT_ID, params);
        vm.warp(T0 + 1 hours);
        _registerUnder(NEXT_ID, _deposit(c, 5e6));
        bytes32 id = escrow.getChannelId(c);
        assertTrue(_goodUnder(NEXT_ID, id, 5e6));
        vm.warp(T0 + 1 hours - 1);
        assertFalse(_goodUnder(NEXT_ID, id, 5e6));
    }

    function _startingAt(uint48 validAfter) internal view returns (bytes memory) {
        (address[] memory targets, bytes4[] memory selectors) = _targets();
        AgentPolicy.TokenCap[] memory caps = new AgentPolicy.TokenCap[](1);
        caps[0] = AgentPolicy.TokenCap(address(usd), USD_MAX, USD_BUDGET, bytes32(0));
        return abi.encode(
            targets,
            selectors,
            MAX_VALUE,
            BUDGET,
            tradingExpiry,
            caps,
            validAfter,
            new AgentPolicy.TokenPayees[](0),
            DAY,
            _venues(address(channels), address(channels).codehash, keccak256(_config()))
        );
    }

    /// The permission's own signer and policy answer for it. A key and a mandate
    /// kept here under the id of a permission with others do not.
    function test_channel_aPermissionOfAnotherSignerOrPolicy() public {
        _withChannels();
        IX402BatchSettlement.ChannelConfig memory c = _channel(1);
        _paidIn(c, 60e6);
        assertTrue(_good(c, 60e6));
        // the first word of what Kernel keeps for a permission: its flag and its signer
        bytes32 slot = _permissionSlot(TRD_ID);
        bytes32 kept_ = vm.load(acct, slot);
        assertEq(address(uint160(uint256(kept_) >> 16)), address(signer), "the slot");
        vm.store(acct, slot, bytes32(uint256(uint160(stranger)) << 16));
        assertFalse(_good(c, 60e6), "another signer");
        vm.store(acct, slot, kept_);
        // the second: how many policies, and behind it the policies themselves
        bytes32 first = keccak256(abi.encode(uint256(slot) + 1));
        bytes32 entry = vm.load(acct, first);
        assertEq(address(uint160(uint256(entry))), address(policy), "the entry");
        vm.store(acct, first, bytes32(uint256(uint160(stranger))));
        assertFalse(_good(c, 60e6), "another policy");
        vm.store(acct, first, entry);
        assertTrue(_good(c, 60e6));
    }

    function _permissionSlot(PermissionId id) internal pure returns (bytes32) {
        // `ValidationStorage.permissionConfig` is the fourth of its words
        return keccak256(abi.encode(PermissionId.unwrap(id), uint256(VALIDATION_MANAGER_STORAGE_SLOT) + 3));
    }

    // --- the decoder it asks ---

    /// The decoder's code is the code the owner pinned, at every voucher.
    function test_channel_theDecodersCodeIsPinned() public {
        _withChannels();
        IX402BatchSettlement.ChannelConfig memory c = _channel(1);
        X402ChannelDecoder.Deposit memory d = _deposit(c, 60e6);
        _registerUnder(TRD_ID, d);
        bytes32 hash = keccak256("anything at all");
        bytes memory code = address(channels).code;
        EchoDecoder echo = new EchoDecoder(address(escrow), address(usd));
        vm.etch(address(channels), address(echo).code);
        EchoDecoder(address(channels)).setToken(address(usd));
        bytes memory paid = abi.encode(_depositDigest(d));
        assertFalse(_asks(hash, _signature(TRD_ID, address(channels), hash, 1, hash, paid)));
        vm.etch(address(channels), code);
        assertTrue(_good(c, 60e6));
        // pinned, the same decoder is taken at its word: that is what a pin is for
        _install(NEXT_ID, _params(DAY, _venues(address(echo), address(echo).codehash, keccak256("config"))));
        assertFalse(_asks(hash, _signature(NEXT_ID, address(echo), hash, 1, hash, paid)), "another mandate's deposit");
        _echoed(echo, keccak256("a deposit"));
        paid = abi.encode(keccak256("a deposit"));
        assertTrue(_asks(hash, _signature(NEXT_ID, address(echo), hash, 100e6, hash, paid)));
    }

    /// An order of the echoing decoder's under NEXT_ID.
    function _echoed(EchoDecoder echo, bytes32 digest) internal {
        bytes memory call =
            abi.encodeCall(AgentPolicy.orderRegister, (address(echo), bytes("config"), abi.encode(digest)));
        _send(_periodOp(NEXT_ID, _today(), address(policy), 0, call));
    }

    /// Whatever a decoder says, the charges are the policy's: a deposit it did
    /// not register, one listed twice, and one in another token than the
    /// voucher's are none.
    function test_channel_theChargesAreThePolicys() public {
        _withChannels();
        EchoDecoder echo = new EchoDecoder(address(escrow), address(usd));
        _install(NEXT_ID, _params(DAY, _venues(address(echo), address(echo).codehash, keccak256("config"))));
        (bytes32 a, bytes32 b) = (bytes32(uint256(1)), bytes32(uint256(2)));
        _echoed(echo, a);
        _echoed(echo, b);
        bytes32 hash = keccak256("a voucher");
        address e = address(echo);
        assertTrue(_asks(hash, _signature(NEXT_ID, e, hash, 200e6, hash, abi.encode(a, b))), "the control");
        assertFalse(_asks(hash, _signature(NEXT_ID, e, hash, 200e6 + 1, hash, abi.encode(a, b))));
        assertFalse(_asks(hash, _signature(NEXT_ID, e, hash, 0, hash, abi.encode(a, b, bytes32(uint256(3))))));
        assertFalse(_asks(hash, _signature(NEXT_ID, e, hash, 0, hash, abi.encode(a, a))));
        assertFalse(_asks(hash, _signature(NEXT_ID, e, hash, 0, hash, abi.encode(b, a))));
        assertFalse(_asks(hash, _signature(NEXT_ID, e, hash, 0, hash, abi.encode(bytes32(0)))));
        assertFalse(_asks(hash, _signature(NEXT_ID, e, hash, 0, hash, "")));
        echo.setToken(address(weth));
        assertFalse(_asks(hash, _signature(NEXT_ID, e, hash, 1, hash, abi.encode(a, b))), "charged in another token");
        // a decoder of a venue without channels has no such function
        PermissionId cow = PermissionId.wrap(0x636f7721);
        _install(cow, _params(DAY, _venues(address(decoder), address(decoder).codehash, keccak256(_cowConfig()))));
        assertFalse(_asks(hash, _signature(cow, address(decoder), hash, 0, hash, "")));
    }

    // --- the validator ---

    /// It lets no operation through, whoever signed it and whatever it calls.
    function test_vouchers_noOperation() public {
        _withChannels();
        bytes memory increment = _singleCall(address(counter), 0, abi.encodeCall(Counter.increment, ()));
        // even with the selector granted to it
        _send(
            _rootOp(
                _singleCall(
                    acct, 0, abi.encodeCall(Kernel.grantAccess, (_validatorId(), Kernel.execute.selector, true))
                )
            )
        );
        uint192 key = ValidatorLib.encodeAsNonceKey(
            ValidationMode.unwrap(VALIDATION_MODE_DEFAULT),
            ValidationType.unwrap(VALIDATION_TYPE_VALIDATOR),
            bytes20(address(vouchers)),
            0
        );
        PackedUserOperation memory op = _op(entryPoint.getNonce(acct, key), increment);
        uint256[2] memory keys = [AGENT, OWNER];
        for (uint256 i; i < keys.length; i++) {
            op.signature = _sign(keys[i], entryPoint.getUserOpHash(op));
            _expectRefused(op);
            assertEq(vouchers.validateUserOp(op, entryPoint.getUserOpHash(op)), 1);
        }
        assertEq(counter.count(), 0);
    }

    /// Without it the account vouches for no voucher; nothing else changes.
    function test_vouchers_theOwnerTakesItOut() public {
        _withChannels();
        IX402BatchSettlement.ChannelConfig memory c = _channel(1);
        _paidIn(c, 60e6);
        _send(_rootOp(_singleCall(acct, 0, abi.encodeCall(Kernel.uninstallValidation, (_validatorId(), "", "")))));
        assertFalse(vouchers.isInitialized(acct));
        assertFalse(_good(c, 1e6));
        _registerUnder(TRD_ID, _deposit(c, 10e6));
        assertEq(_usdSpent(), 70e6, "the agent's permission works as before");
    }

    /// With it as root the owner acts no more, the revocation included, and the agent goes on: the owner's
    /// phone signs no such handover (#774).
    function test_vouchers_asRootTheOwnerActsNoMore() public {
        _withChannels();
        bytes memory out = abi.encodeCall(Kernel.uninstallValidation, (_validatorId(), "", ""));
        _send(
            _rootOp(
                _singleCall(
                    acct, 0, abi.encodeCall(Kernel.changeRootValidator, (_validatorId(), IHook(address(1)), "", ""))
                )
            )
        );
        _expectRefused(_rootOp(_singleCall(acct, 0, out)));
        assertTrue(vouchers.isInitialized(acct));
        _registerUnder(TRD_ID, _deposit(_channel(1), 10e6));
        assertEq(_usdSpent(), 10e6);
    }

    function test_vouchers_whatItIsBuiltOn() public {
        _withChannels();
        assertEq(address(vouchers.POLICY()), address(policy));
        assertEq(address(vouchers.SIGNER()), address(signer));
        assertEq(vouchers.VERSION(), "0.1.0");
        assertTrue(vouchers.isModuleType(1));
        assertFalse(vouchers.isModuleType(5));
        assertFalse(vouchers.isModuleType(6));
        vm.expectRevert(VoucherValidator.NoCode.selector);
        this.build(stranger, address(signer));
        vm.expectRevert(VoucherValidator.NoCode.selector);
        this.build(address(policy), stranger);
    }

    function build(address policy_, address signer_) external returns (address) {
        return deployed("VoucherValidator", abi.encode(policy_, signer_));
    }

    // --- what the budget says of a deposit ---

    function test_channel_aDepositIsHeldToTheMandate() public {
        _withChannels();
        IX402BatchSettlement.ChannelConfig memory c = _channel(1);
        _expectRefused(_registerOp(_deposit(c, USD_MAX + 1)));
        _expectRefused(_registerOp(_deposit(c, 0)));
        // a second longer than the owner's longest life
        X402ChannelDecoder.Deposit memory d = _deposit(c, 10e6);
        d.validBefore = uint48(block.timestamp + TAKEN_WITHIN + 1);
        _expectRefused(_registerOp(d));
        d.validBefore--;
        _registerUnder(TRD_ID, d);
        // the same deposit twice
        _expectRefused(_registerOp(d));
        _registerUnder(TRD_ID, _deposit(c, USD_MAX));
        _registerUnder(TRD_ID, _deposit(c, USD_MAX));
        _expectRefused(_registerOp(_deposit(c, uint128(USD_BUDGET - 2 * USD_MAX - 10e6 + 1))));
        assertEq(_usdSpent(), 2 * USD_MAX + 10e6);
    }

    /// Two days' deposits are one sum for vouchers.
    function test_channel_depositsOfTwoPeriods() public {
        _withChannels();
        IX402BatchSettlement.ChannelConfig memory c = _channel(1);
        _paidIn(c, 100e6);
        vm.warp(block.timestamp + DAY);
        _paidIn(c, 50e6);
        assertEq(_usdSpent(), 50e6, "today's count");
        _claim(_row(c, 150e6, 150e6, _voucher(c, 150e6)));
        assertEq(_claimed(c), 150e6);
    }

    /// A deposit registered and never brought in: a voucher against it is
    /// vouched for, and the escrow has nothing to pay it from.
    function test_channel_aDepositNeverBroughtIn() public {
        _withChannels();
        IX402BatchSettlement.ChannelConfig memory c = _channel(1);
        X402ChannelDecoder.Deposit memory d = _deposit(c, 60e6);
        _registerUnder(TRD_ID, d);
        assertTrue(_good(c, 60e6));
        _claimsInVain(_row(c, 60e6, 60e6, _voucher(c, 60e6)));
        vm.warp(d.validBefore);
        vm.expectRevert();
        this.bring(d);
        assertEq(usd.balanceOf(acct), 10_000e6);
        assertEq(_usdSpent(), 60e6, "as an order's, the charge stays for the period");
    }

    /// Several channels claimed in one call; one bad voucher fails them all.
    function test_channel_claimsInOneCall() public {
        _withChannels();
        _paidIn(_channel(1), 60e6);
        _paidIn(_channel(2), 40e6);
        IChannels.VoucherClaim[] memory rows = new IChannels.VoucherClaim[](2);
        rows[0] = _row(_channel(1), 20e6, 20e6, _voucher(_channel(1), 20e6));
        rows[1] = _row(_channel(2), 41e6, 30e6, _voucher(_channel(2), 41e6));
        vm.prank(claimer);
        vm.expectRevert();
        escrow.claim(rows);
        rows[1] = _row(_channel(2), 40e6, 30e6, _voucher(_channel(2), 40e6));
        vm.prank(claimer);
        escrow.claim(rows);
        assertEq(_claimed(_channel(1)), 20e6);
        assertEq(_claimed(_channel(2)), 30e6);
    }

    // --- a withdrawal ---

    /// The agent takes back what no seller claimed. The budget stays charged,
    /// and what a seller claims while the withdrawal waits is the seller's.
    function test_channel_theAgentWithdraws() public {
        _withChannels();
        IX402BatchSettlement.ChannelConfig memory c = _channel(1);
        _paidIn(c, 100e6);
        _claim(_row(c, 30e6, 30e6, _voucher(c, 30e6)));
        bytes memory given = _voucher(c, 90e6);
        _send(_step(abi.encodeCall(IX402BatchSettlement.initiateWithdraw, (c, 70e6))));
        _claim(_row(c, 50e6, 50e6, _voucher(c, 50e6)));
        // not before the channel's delay: the operation is included, its call fails
        bytes memory end = abi.encodeCall(IX402BatchSettlement.finalizeWithdraw, (c));
        _send(_step(end));
        assertEq(usd.balanceOf(acct), 9_900e6);
        assertEq(_usdSpent(), 100e6);
        vm.warp(block.timestamp + DELAY);
        _send(_step(end));
        assertEq(usd.balanceOf(acct), 9_950e6, "what was not claimed by then");
        // the voucher given before is still vouched for, and nothing is left to pay it from
        assertTrue(_asks(escrow.getVoucherDigest(escrow.getChannelId(c), 90e6), given));
        _claimsInVain(_row(c, 90e6, 90e6, given));
    }

    /// What the CLI reads of the escrow: a channel's terms where it was opened,
    /// once, and a withdrawal's amount and time, in the events and in the state.
    function test_channel_whatTheEscrowSays() public {
        _withChannels();
        IX402BatchSettlement.ChannelConfig memory c = _channel(1);
        bytes32 id = escrow.getChannelId(c);
        vm.recordLogs();
        _paidIn(c, 60e6);
        _said(abi.encode(c), IChannelEvents.ChannelCreated.selector, id, 1);
        _paidIn(c, 40e6);
        _said("", IChannelEvents.ChannelCreated.selector, id, 0);
        _send(_step(abi.encodeCall(IX402BatchSettlement.initiateWithdraw, (c, 70e6))));
        uint256 asked = block.timestamp;
        _said(abi.encode(70e6, asked + DELAY), IChannelEvents.WithdrawInitiated.selector, id, 1);
        (uint128 amount, uint40 at) = ChannelEscrowStandIn(address(escrow)).pendingWithdrawals(id);
        assertEq(amount, 70e6);
        assertEq(at, asked);
        vm.warp(asked + DELAY);
        _send(_step(abi.encodeCall(IX402BatchSettlement.finalizeWithdraw, (c))));
        _said(abi.encode(70e6), IChannelEvents.WithdrawFinalized.selector, id, 1);
        (amount, at) = ChannelEscrowStandIn(address(escrow)).pendingWithdrawals(id);
        assertEq(uint256(amount) + at, 0);
    }

    /// The escrow's events of this kind since the last look: how many, and what each holds.
    function _said(bytes memory data, bytes32 kind, bytes32 id, uint256 times) internal {
        Vm.Log[] memory logs = vm.getRecordedLogs();
        uint256 found;
        for (uint256 i; i < logs.length; i++) {
            if (logs[i].emitter != address(escrow) || logs[i].topics[0] != kind) continue;
            assertEq(logs[i].topics[1], id);
            assertEq(logs[i].data, data);
            found++;
        }
        assertEq(found, times);
    }

    /// Paid in again after a withdrawal: a voucher may name all that was ever
    /// charged, and the escrow's balance bounds what can be claimed.
    function test_channel_paidInAgainAfterAWithdrawal() public {
        _withChannels();
        IX402BatchSettlement.ChannelConfig memory c = _channel(1);
        _paidIn(c, 100e6);
        _send(_step(abi.encodeCall(IX402BatchSettlement.initiateWithdraw, (c, 100e6))));
        vm.warp(block.timestamp + DELAY);
        _send(_step(abi.encodeCall(IX402BatchSettlement.finalizeWithdraw, (c))));
        assertEq(usd.balanceOf(acct), 10_000e6);
        _paidIn(c, 40e6);
        assertTrue(_good(c, 140e6));
        bytes memory all = _voucher(c, 140e6);
        _claimsInVain(_row(c, 140e6, 41e6, all));
        _claim(_row(c, 140e6, 40e6, all));
        assertEq(_claimed(c), 40e6);
    }

    /// The seller gives back what it did not claim: tokens, and no budget.
    function test_channel_theSellerRefunds() public {
        _withChannels();
        IX402BatchSettlement.ChannelConfig memory c = _channel(1);
        _paidIn(c, 100e6);
        vm.prank(claimer);
        escrow.refund(c, 100e6);
        assertEq(usd.balanceOf(acct), 10_000e6);
        assertEq(_usdSpent(), 100e6);
    }

    /// What the agent may not call at the escrow: another payer's withdrawal,
    /// a deposit made directly, and anything that was not registered.
    function test_channel_theEscrowTakesNoOtherCall() public {
        _withChannels();
        IX402BatchSettlement.ChannelConfig memory c = _channel(1);
        c.payer = stranger;
        _expectRefused(_step(abi.encodeCall(IX402BatchSettlement.initiateWithdraw, (c, 1))));
        c = _channel(1);
        _expectRefused(_step(abi.encodeCall(IChannels.deposit, (c, 1e6, collector, ""))));
        _expectRefused(_step(abi.encodeCall(IChannels.settle, (seller, address(usd)))));
        bytes memory end = abi.encodeCall(IX402BatchSettlement.finalizeWithdraw, (c));
        _expectRefused(_periodOp(TRD_ID, _today(), address(escrow), 0, end));
    }

    // --- ERC-7562 ---

    /// The registration asks the decoder's code: no storage of the decoder,
    /// the escrow, the collector or the token is read.
    function test_channel_theRegistrationTouchesNoStorageButTheAccounts() public {
        _withChannels();
        bytes[2] memory orders = [
            abi.encode(_deposit(_channel(1), 10e6)),
            abi.encodeCall(IX402BatchSettlement.initiateWithdraw, (_channel(1), 1))
        ];
        address[4] memory places = [address(channels), address(escrow), collector, address(usd)];
        for (uint256 i; i < orders.length; i++) {
            vm.record();
            vm.prank(address(policy));
            channels.judge(acct, _config(), orders[i]);
            for (uint256 k; k < places.length; k++) {
                (bytes32[] memory reads, bytes32[] memory writes) = vm.accesses(places[k]);
                assertEq(reads.length + writes.length, 0);
            }
        }
    }

    /// The validation of a deposit's registration, the records part cold and warm.
    function test_measure_validationGas_aDeposit() public {
        _withChannels();
        for (uint256 i; i < 2; i++) {
            bytes memory call = _registration(abi.encode(_deposit(_channel(1), 10e6)));
            PackedUserOperation memory op = _op(_permissionNonce(TRD_ID), _singleCall(address(policy), 0, call));
            op.signature = abi.encodePacked(bytes6(_today()));
            _logValidationOf(i == 0 ? "a deposit" : "a second deposit, the records part warm", TRD_ID, op, i == 0);
        }
    }

    /// What the account's answer about a voucher costs the seller's claim, by the number of deposits.
    function test_measure_gas_aVoucher() public {
        _withChannels();
        IX402BatchSettlement.ChannelConfig memory c = _channel(1);
        bytes32 digest = escrow.getVoucherDigest(escrow.getChannelId(c), 1e6);
        for (uint256 n = 1; n <= channels.MAX_DEPOSITS(); n++) {
            _registerUnder(TRD_ID, _deposit(c, 1e6));
            bytes memory signature = _voucher(c, 1e6);
            address[6] memory cold =
                [address(policy), policyViews(), address(channels), address(vouchers), address(signer), acct];
            for (uint256 i; i < cold.length; i++) vm.cool(cold[i]);
            uint256 before = gasleft();
            bool ok = _asks(digest, signature);
            emit log_named_uint(string.concat("a voucher asked about, deposits ", vm.toString(n)), before - gasleft());
            assertTrue(ok);
        }
    }

    /// What a seller's claim costs, each channel's second one, by the vouchers
    /// in it. With `--isolate` it is the whole transaction, its calldata included.
    function test_measure_gas_aClaim() public {
        _withChannels();
        uint256[2] memory counts = [uint256(1), 10];
        for (uint256 k; k < counts.length; k++) {
            IChannels.VoucherClaim[] memory rows = new IChannels.VoucherClaim[](counts[k]);
            for (uint256 round = 1; round <= 2; round++) {
                for (uint256 i; i < rows.length; i++) {
                    IX402BatchSettlement.ChannelConfig memory c = _channel(100 * k + i);
                    if (round == 1) _paidIn(c, 10e6);
                    rows[i] = _row(c, uint128(round * 2e6), uint128(round * 2e6), _voucher(c, uint128(round * 2e6)));
                }
                vm.prank(claimer);
                escrow.claim(rows);
            }
            emit log_named_uint(
                string.concat("a claim, each of ", vm.toString(rows.length)),
                uint256(vm.lastCallGas().gasTotalUsed) / rows.length
            );
        }
    }

    function policyViews() internal view returns (address) {
        return address(AgentPolicy(address(policy)).VIEWS());
    }
}

/// The same tests on the code of the escrow and the collector deployed on Base
/// Sepolia, at their own addresses, in this chain's token. The code is the
/// same project's on each of the test networks; its immutables hold the chain.
///
///   FORK_BASE_SEPOLIA_RPC_URL=<an RPC of Base Sepolia> \
///   forge test --evm-version osaka --match-contract X402ChannelDeployedTest
///
/// Without the variable the tests are skipped: CI has no RPC.
contract X402ChannelDeployedTest is X402ChannelTradingTest {
    address internal constant ESCROW = 0x4020074e9dF2ce1deE5A9C1b5c3f541D02a10003;
    address internal constant COLLECTOR = 0x4020806089470a89826cB9fB1f4059150b550004;
    address internal constant KERNEL = 0xd6CEDDe84be40893d153Be9d467CD6aD37875b28;
    bytes32 internal constant KERNEL_CODE = 0x0b7b78a4c39a523ebfc23394a547dffd0b9eb0276740e8ce59b6b87287ded3af;
    bytes32 internal constant ESCROW_CODE = 0xbaeca2aab3b55b232145a81b38b687084b986131651ea91da9e2c9f78e976145;
    bytes32 internal constant COLLECTOR_CODE = 0x0c2cfe8840e964588598801e8d109593fdc57e16d85f214653139c79186d1f3b;

    function _newEscrow() internal override returns (address, address) {
        string memory rpc = vm.envOr("FORK_BASE_SEPOLIA_RPC_URL", string(""));
        if (bytes(rpc).length == 0) vm.skip(true);
        _place(rpc, ESCROW, ESCROW_CODE);
        _place(rpc, COLLECTOR, COLLECTOR_CODE);
        return (ESCROW, COLLECTOR);
    }

    /// The account on the code of Kernel deployed on Base Sepolia, for the
    /// answer and for the claim it lets through.
    function test_channel_onTheDeployedKernel() public {
        _withChannels();
        IX402BatchSettlement.ChannelConfig memory c = _channel(1);
        _paidIn(c, 60e6);
        _place(vm.envString("FORK_BASE_SEPOLIA_RPC_URL"), KERNEL, KERNEL_CODE);
        // ERC-1967's slot of the implementation
        bytes32 slot = 0x360894a13ba1a3210667c828492db98dca3e2076cc3735a920a3ca505d382bbc;
        assertEq(address(uint160(uint256(vm.load(acct, slot)))).code.length > 0, true, "the slot");
        vm.store(acct, slot, bytes32(uint256(uint160(KERNEL))));
        assertTrue(_good(c, 60e6));
        assertFalse(_good(c, 60e6 + 1));
        _claim(_row(c, 60e6, 60e6, _voucher(c, 60e6)));
        assertEq(_claimed(c), 60e6);
    }

    /// Both hold addresses as immutables: they run where they were deployed.
    function _place(string memory rpc, address where, bytes32 codeHash) internal {
        bytes memory code = vm.rpc(rpc, "eth_getCode", string.concat("[\"", vm.toString(where), "\",\"latest\"]"));
        assertEq(keccak256(code), codeHash, "not the code docs/CONTRACTS.md names");
        vm.etch(where, code);
    }
}
