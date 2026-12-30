// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {IVenueChannel} from "./IVenueChannel.sol";
import {IVenueDecoder} from "./IVenueDecoder.sol";
import {VenueCalls} from "./VenueCalls.sol";

// What the decoder reads and judges of `x402BatchSettlement`, the escrow of
// x402's `batch-settlement` scheme on EVM chains
interface IX402BatchSettlement {
    /// A channel's terms; their hash in the escrow's domain is its name.
    struct ChannelConfig {
        /// Whose deposit it holds, and who gets back what is not claimed.
        address payer;
        /// A key that signs vouchers in the payer's place; zero where the payer vouches itself.
        address payerAuthorizer;
        /// Who is paid.
        address receiver;
        /// Who may claim for the receiver, and refund the payer.
        address receiverAuthorizer;
        /// The token.
        address token;
        /// How long the payer waits between asking for a withdrawal and getting it, in seconds.
        uint40 withdrawDelay;
        /// Tells apart channels of the same terms.
        bytes32 salt;
    }

    /// @dev Asks for a withdrawal of what is not claimed; the payer's call.
    /// @param config The channel.
    /// @param amount How much to withdraw.
    function initiateWithdraw(ChannelConfig calldata config, uint128 amount) external;
    /// @dev Pays the withdrawal out to the payer once the channel's delay is over; the payer's call.
    /// @param config The channel.
    function finalizeWithdraw(ChannelConfig calldata config) external;
    /// @dev Gets a channel's name.
    /// @param config The channel.
    /// @return The EIP-712 hash of its terms.
    function getChannelId(ChannelConfig calldata config) external view returns (bytes32);
    /// @dev Gets the hash a voucher is signed over.
    /// @param channelId The channel's name.
    /// @param maxClaimableAmount The voucher's amount.
    /// @return The EIP-712 hash of the voucher.
    function getVoucherDigest(bytes32 channelId, uint128 maxClaimableAmount) external view returns (bytes32);
}

// The contract that brings a deposit into the escrow by an EIP-3009 authorization
interface IX402DepositCollector {
    /// @dev Gets the escrow it collects for.
    /// @return The escrow.
    function x402BatchSettlement() external view returns (address);
}

// What the decoder reads of the token
interface IERC3009Token {
    /// @dev Gets the token's EIP-712 domain separator.
    /// @return The domain separator.
    function DOMAIN_SEPARATOR() external view returns (bytes32);
    /// @dev Gets whether an authorization's nonce was used or cancelled.
    /// @param authorizer Who signed the authorization.
    /// @param nonce The authorization's nonce.
    /// @return True if it was.
    function authorizationState(address authorizer, bytes32 nonce) external view returns (bool);
}

/// @title X402ChannelDecoder - a prepaid x402 channel, for `AgentPolicy` (issue #673)
/// @notice Judges what the account does at the escrow of x402's
///         `batch-settlement` scheme, in one token. An order is a deposit into
///         a channel, allowed only if:
///         - the account is the channel's payer, and no other key may sign its
///           vouchers (`payerAuthorizer` is zero);
///         - the channel pays a receiver the owner listed, in this decoder's
///           token;
///         - what is not claimed comes back after at most the owner's longest
///           `withdrawDelay`;
///         - the deposit can be taken for at most the owner's longest life.
///         Two calls pass as well, for a channel whose payer is the account:
///         `initiateWithdraw` and `finalizeWithdraw`, by which it takes back
///         what no seller claimed. Every other function is refused.
///         `voucher` gives a voucher's hash and those of the deposits it rests
///         on: `VoucherValidator` answers for it up to what `AgentPolicy`
///         charged for them.
/// @dev No storage, no upgrade path, no `delegatecall`, no `selfdestruct`.
///
/// What each rule rests on in the escrow (the verified source of
/// 0x4020074e9dF2ce1deE5A9C1b5c3f541D02a10003, which has no owner and no
/// upgrade path) and in its collector (0x4020806089470a89826cB9fB1f4059150b550004):
/// - The deposit is an EIP-3009 `ReceiveWithAuthorization` to the collector,
///   which only the escrow may call. Its nonce is the hash of the channel's
///   name and a salt, so whoever submits it, the money goes into that channel.
/// - A claim is held to the voucher's amount, counted from the channel's first
///   day, and to the channel's balance. It pays the channel's receiver and
///   nobody else, whoever makes it.
/// - A withdrawal and a refund pay the payer.
///
/// What the rules do not hold. A voucher names no price: a listed receiver
/// can claim a channel's whole deposit for one call served, and an agent that
/// was misled can sign for all of it. What bounds the loss is the deposit,
/// charged to the budget before the first voucher. A withdrawal returns
/// nothing to the budget: only the payer may finish it, so `AgentPolicy`
/// cannot make that call itself and measure it. The least `withdrawDelay` and
/// a named `receiverAuthorizer` are left to the escrow, which refuses a deposit without them.
contract X402ChannelDecoder is IVenueDecoder, IVenueChannel {
    /// Semantic version of this contract (house rule 9).
    string public constant VERSION = "0.1.0";

    /// The owner's configuration for the venue, ABI-encoded, hash-pinned in the mandate.
    struct Config {
        /// A deposit can be taken for at most this many seconds after the operation that registers it.
        uint32 maxLife;
        /// The longest `withdrawDelay` of a channel, in seconds.
        uint32 maxWithdrawDelay;
        /// Who may be paid from a channel; at most `MAX_LISTED`.
        address[] receivers;
    }

    /// A deposit, ABI-encoded: the order `judge` takes.
    struct Deposit {
        /// The channel it goes into.
        IX402BatchSettlement.ChannelConfig channel;
        /// How much, in the token's smallest units.
        uint128 amount;
        /// The authorization's `validBefore`; its `validAfter` is always 0.
        uint48 validBefore;
        /// Tells apart deposits into one channel.
        uint256 salt;
    }

    /// The most receivers a config may hold: the decoder reads them inside a gas bound.
    uint256 public constant MAX_LISTED = 16;
    /// The most deposits a voucher may rest on: the seller pays for reading each when it claims.
    uint256 public constant MAX_DEPOSITS = 16;
    /// The escrow's own bounds on a channel's `withdrawDelay`.
    uint256 public constant SHORTEST_DELAY = 15 minutes;
    uint256 public constant LONGEST_DELAY = 30 days;

    /// The length of an encoded `Deposit`: ten words.
    uint256 internal constant DEPOSIT_LENGTH = 10 * 32;
    /// The length of a deposit as `voucher` takes it: amount, `validBefore`, salt.
    uint256 internal constant ENTRY_LENGTH = 16 + 6 + 32;
    /// The lengths of the two calls: a selector and the channel's seven words, and an amount in the first.
    uint256 internal constant INITIATE_LENGTH = 4 + 8 * 32;
    uint256 internal constant FINALIZE_LENGTH = 4 + 7 * 32;

    bytes32 internal constant DOMAIN_TYPEHASH =
        keccak256("EIP712Domain(string name,string version,uint256 chainId,address verifyingContract)");
    bytes32 internal constant CHANNEL_CONFIG_TYPEHASH = keccak256(
        "ChannelConfig(address payer,address payerAuthorizer,address receiver,address receiverAuthorizer,address token,uint40 withdrawDelay,bytes32 salt)"
    );
    bytes32 internal constant VOUCHER_TYPEHASH = keccak256("Voucher(bytes32 channelId,uint128 maxClaimableAmount)");
    bytes32 internal constant RECEIVE_WITH_AUTHORIZATION_TYPEHASH = keccak256(
        "ReceiveWithAuthorization(address from,address to,uint256 value,uint256 validAfter,uint256 validBefore,bytes32 nonce)"
    );

    /// @dev The escrow, its collector and the token do not fit each other, or
    /// the escrow hashes channels or vouchers in another way than this decoder.
    error NotTheEscrow();
    /// @dev The order is neither a deposit nor one of the two calls.
    error NotAnOrder();
    /// @dev The channel's payer is not the account.
    /// @param payer The payer named.
    error PayerIsNotTheAccount(address payer);
    /// @dev The channel names a key that signs vouchers in the account's place.
    /// @param payerAuthorizer The key named.
    error PayerAuthorizerNamed(address payerAuthorizer);
    /// @dev The channel is in another token.
    /// @param named The token named.
    error AnotherToken(address named);
    /// @dev The receiver is zero or not on the owner's list.
    /// @param receiver The receiver named.
    error ReceiverNotListed(address receiver);
    /// @dev The channel's `withdrawDelay` is longer than the owner allows.
    /// @param withdrawDelay The delay named.
    error WithdrawDelayTooLong(uint40 withdrawDelay);
    /// @dev The deposit's authorization ends at the beginning of time.
    error AlreadyOver();
    /// @dev The config breaks a rule of `checkConfig`.
    error InvalidConfig();

    /// The escrow: the venue's own contract, the one the judged calls are made at.
    address public immutable override venue;
    /// The collector: the one a deposit's authorization is made out to. It takes no allowance.
    address public immutable override spender;
    /// The token channels are in.
    address public immutable token;
    /// @dev The escrow's EIP-712 domain separator, on this chain.
    bytes32 internal immutable ESCROW_DOMAIN;
    /// @dev The token's, as it named it when this decoder was created.
    bytes32 internal immutable TOKEN_DOMAIN;

    /// @dev Decoder constructor. Asks the escrow for the name of a channel and
    /// the hash of a voucher, and holds this contract's own to them.
    /// @param escrow The `x402BatchSettlement` of this chain.
    /// @param collector Its collector of EIP-3009 deposits.
    /// @param token_ The EIP-3009 token.
    constructor(address escrow, address collector, address token_) {
        if (IX402DepositCollector(collector).x402BatchSettlement() != escrow) revert NotTheEscrow();
        venue = escrow;
        spender = collector;
        token = token_;
        TOKEN_DOMAIN = IERC3009Token(token_).DOMAIN_SEPARATOR();
        bytes32 domain = keccak256(
            abi.encode(DOMAIN_TYPEHASH, keccak256("x402 Batch Settlement"), keccak256("1"), block.chainid, escrow)
        );
        ESCROW_DOMAIN = domain;
        IX402BatchSettlement.ChannelConfig memory c = IX402BatchSettlement.ChannelConfig(
            address(this), address(1), escrow, collector, token_, type(uint40).max, domain
        );
        bytes32 id = _channelId(domain, c);
        if (IX402BatchSettlement(escrow).getChannelId(c) != id) revert NotTheEscrow();
        if (IX402BatchSettlement(escrow).getVoucherDigest(id, type(uint128).max) != _voucher(domain, id, type(uint128).max)) {
            revert NotTheEscrow();
        }
    }

    /// @inheritdoc IVenueDecoder
    /// @dev `order` is an encoded `Deposit`, or the calldata of a withdrawal's
    /// call. A deposit sells its amount, can be taken until the second before
    /// its `validBefore`, and `notBefore` holds it to the owner's longest life
    /// without reading the clock. A call sells nothing.
    function judge(address account, bytes calldata config, bytes calldata order)
        external
        view
        override
        returns (address sellToken, uint256 mostSold, uint48 notBefore, uint48 validTo, bytes32 digest)
    {
        if (order.length != DEPOSIT_LENGTH) {
            _withdrawal(account, order);
            return (address(0), 0, 0, 0, VenueCalls.digest(0, order));
        }
        Config memory c = abi.decode(config, (Config));
        Deposit memory d = abi.decode(order, (Deposit));
        if (d.channel.payer != account) revert PayerIsNotTheAccount(d.channel.payer);
        if (d.channel.payerAuthorizer != address(0)) revert PayerAuthorizerNamed(d.channel.payerAuthorizer);
        if (d.channel.token != token) revert AnotherToken(d.channel.token);
        if (!_listed(c.receivers, d.channel.receiver)) revert ReceiverNotListed(d.channel.receiver);
        if (d.channel.withdrawDelay > c.maxWithdrawDelay) revert WithdrawDelayTooLong(d.channel.withdrawDelay);
        // a `validTo` of 0 would say that this is a call
        if (d.validBefore < 2) revert AlreadyOver();
        (sellToken, mostSold, validTo) = (token, d.amount, d.validBefore - 1);
        notBefore = d.validBefore > c.maxLife ? d.validBefore - c.maxLife : 0;
        digest = _paid(account, d.amount, d.validBefore, _nonce(_channelId(ESCROW_DOMAIN, d.channel), d.salt));
    }

    /// @inheritdoc IVenueChannel
    /// @dev `deposits` is each one's amount (16 bytes), `validBefore` (6) and
    /// salt (32), one after another, at most `MAX_DEPOSITS`. The channel's terms are not asked for: the
    /// digest of a deposit holds the channel's name, and `judge` read the terms
    /// behind it when the deposit was registered.
    function voucher(address account, bytes32 channel, uint256 amount, bytes calldata deposits)
        external
        view
        override
        returns (address, bytes32 digest, bytes32[] memory paid)
    {
        if (deposits.length > MAX_DEPOSITS * ENTRY_LENGTH || deposits.length % ENTRY_LENGTH != 0) revert NotAnOrder();
        if (amount > type(uint128).max) revert NotAnOrder();
        paid = new bytes32[](deposits.length / ENTRY_LENGTH);
        for (uint256 i; i < paid.length; i++) {
            bytes calldata entry = deposits[i * ENTRY_LENGTH:(i + 1) * ENTRY_LENGTH];
            bytes32 nonce = _nonce(channel, uint256(bytes32(entry[22:54])));
            paid[i] = _paid(account, uint128(bytes16(entry[0:16])), uint48(bytes6(entry[16:22])), nonce);
        }
        return (token, _voucher(ESCROW_DOMAIN, channel, uint128(amount)), paid);
    }

    /// @inheritdoc IVenueDecoder
    /// @dev For a deposit, the token's own record of its nonce, which is never
    /// cleared. A call is made in the operation that registers it or not at
    /// all: always false.
    function untouched(address account, bytes calldata order) external view override returns (bool) {
        if (order.length != DEPOSIT_LENGTH) return false;
        Deposit memory d = abi.decode(order, (Deposit));
        return !IERC3009Token(token).authorizationState(account, _nonce(_channelId(ESCROW_DOMAIN, d.channel), d.salt));
    }

    /// @notice Whether `config` is a configuration the owner's tools can be
    /// shown: one to `MAX_LISTED` receivers, none zero and none twice, a
    /// longest life, and a longest `withdrawDelay` the escrow knows.
    /// @dev `judge` does not rely on this check having been asked.
    /// @param config `abi.encode(Config)`.
    /// @return True if the config passes; otherwise the call reverts, so it never returns false.
    function checkConfig(bytes calldata config) external pure returns (bool) {
        Config memory c = abi.decode(config, (Config));
        if (c.maxLife == 0 || c.maxWithdrawDelay < SHORTEST_DELAY || c.maxWithdrawDelay > LONGEST_DELAY) {
            revert InvalidConfig();
        }
        if (c.receivers.length == 0 || c.receivers.length > MAX_LISTED) revert InvalidConfig();
        for (uint256 i; i < c.receivers.length; i++) {
            if (c.receivers[i] == address(0)) revert InvalidConfig();
            for (uint256 j; j < i; j++) {
                if (c.receivers[j] == c.receivers[i]) revert InvalidConfig();
            }
        }
        return true;
    }

    /// @dev Requires a call to be one of the two of a withdrawal, in the one
    /// encoding the ABI gives it, for a channel whose payer is the account.
    /// The owner's list is not asked: what is in a channel comes back from any.
    /// @param account The account.
    /// @param order The call's calldata.
    function _withdrawal(address account, bytes calldata order) internal pure {
        if (order.length < 4) revert NotAnOrder();
        bytes4 selector = bytes4(order[0:4]);
        address payer;
        // every word is static and checked by its type, so the length leaves one encoding
        if (selector == IX402BatchSettlement.initiateWithdraw.selector && order.length == INITIATE_LENGTH) {
            (IX402BatchSettlement.ChannelConfig memory c,) =
                abi.decode(order[4:], (IX402BatchSettlement.ChannelConfig, uint128));
            payer = c.payer;
        } else if (selector == IX402BatchSettlement.finalizeWithdraw.selector && order.length == FINALIZE_LENGTH) {
            payer = abi.decode(order[4:], (IX402BatchSettlement.ChannelConfig)).payer;
        } else {
            revert NotAnOrder();
        }
        if (payer != account) revert PayerIsNotTheAccount(payer);
    }

    /// @dev A channel's name: the hash of its terms in the escrow's domain.
    /// @param domain The escrow's domain separator.
    /// @param c The channel.
    /// @return The name.
    function _channelId(bytes32 domain, IX402BatchSettlement.ChannelConfig memory c) internal pure returns (bytes32) {
        return _hash(domain, keccak256(abi.encode(CHANNEL_CONFIG_TYPEHASH, c)));
    }

    /// @dev A voucher's hash in the escrow's domain.
    /// @param domain The escrow's domain separator.
    /// @param channel The channel's name.
    /// @param amount The voucher's amount.
    /// @return The hash.
    function _voucher(bytes32 domain, bytes32 channel, uint128 amount) internal pure returns (bytes32) {
        return _hash(domain, keccak256(abi.encode(VOUCHER_TYPEHASH, channel, amount)));
    }

    /// @dev A deposit's hash in the token's domain: the authorization the
    /// account vouches for, made out to the collector and good from any time on.
    /// @param account The payer.
    /// @param amount How much.
    /// @param validBefore The first second it can no longer be taken.
    /// @param nonce The collector's nonce for the channel and the salt.
    /// @return The hash.
    function _paid(address account, uint128 amount, uint48 validBefore, bytes32 nonce)
        internal
        view
        returns (bytes32)
    {
        return _hash(
            TOKEN_DOMAIN,
            keccak256(
                abi.encode(
                    RECEIVE_WITH_AUTHORIZATION_TYPEHASH,
                    account,
                    spender,
                    amount,
                    uint256(0),
                    validBefore,
                    nonce
                )
            )
        );
    }

    /// @dev The nonce the collector gives a deposit's authorization.
    /// @param channel The channel's name.
    /// @param salt The deposit's salt.
    /// @return The nonce.
    function _nonce(bytes32 channel, uint256 salt) internal pure returns (bytes32) {
        return keccak256(abi.encode(channel, salt));
    }

    /// @dev An EIP-712 hash.
    /// @param domain The domain separator.
    /// @param structHash The struct's hash.
    /// @return The hash that is signed.
    function _hash(bytes32 domain, bytes32 structHash) internal pure returns (bytes32) {
        return keccak256(abi.encodePacked(hex"1901", domain, structHash));
    }

    /// @dev Whether the owner's list holds an address; zero is on none.
    /// @param list The list, at most `MAX_LISTED` long.
    /// @param who The address.
    /// @return True if it is on the list.
    function _listed(address[] memory list, address who) internal pure returns (bool) {
        if (list.length > MAX_LISTED) revert InvalidConfig();
        if (who == address(0)) return false;
        for (uint256 i; i < list.length; i++) {
            if (list[i] == who) return true;
        }
        return false;
    }
}
