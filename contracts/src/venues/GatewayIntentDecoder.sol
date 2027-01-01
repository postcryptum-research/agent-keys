// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {IVenueDecoder} from "./IVenueDecoder.sol";
import {VenueCalls} from "./VenueCalls.sol";

// The reads of Circle's Gateway wallet that the decoder needs
interface IGatewayWallet {
    /// @dev Gets the wallet's Circle domain: the number Gateway gives this chain.
    /// @return The domain.
    function domain() external view returns (uint32);
    /// @dev Gets the EIP-712 domain separator burn intents are signed in.
    /// @return The domain separator.
    function domainSeparator() external view returns (bytes32);
    /// @dev Gets whether the wallet takes deposits of `token`.
    /// @param token The token.
    /// @return True if the token is supported.
    function isTokenSupported(address token) external view returns (bool);
    /// @dev Gets whether a transfer spec was burned from this wallet.
    /// @param transferSpecHash The `keccak256` of the spec's byte encoding.
    /// @return True if it was used.
    function isTransferSpecHashUsed(bytes32 transferSpecHash) external view returns (bool);
}

/// @title GatewayIntentDecoder - a transfer at Circle's Gateway, for `AgentPolicy`
/// @notice Reads a burn intent of Circle's Gateway and allows it only if:
///         - it is of the format this decoder knows (version 1), and
///           spends from this chain's wallet;
///         - it debits the account's own balance there, signed by the
///           account and not by a delegate;
///         - its tokens and its destination (the domain, the minter and the
///           token there) are a route the owner listed, and it pays the
///           route's recipient: the account itself, or the one address the
///           route names;
///         - nobody but the account, or anyone, may submit its mint;
///         - it sends something, and allows Circle no more fee than the
///           route's cap;
///         - it says until when the account vouches for it (`vouchUntil`).
///         The most it can cost is then its value and its fee cap: the
///         wallet deducts the value and a fee of at most `maxFee`.
///         The decoder also judges one call, a deposit into the wallet
///         (`deposit(token, value)`) of a route's token, when the owner
///         allows deposits; it is charged nothing: the funds stay the
///         account's, and the owner's allowance to the wallet bounds them.
/// @dev No storage, no upgrade path, no `delegatecall`, no `selfdestruct`:
/// the wallet and its domain are read once, in the constructor, and are
/// part of the code.
///
/// What Gateway does with the account's answer [Circle's documentation of
/// ERC-1271 for Gateway, read on 2026-12-18]: Circle asks the account once,
/// when the agent requests the transfer, by simulating `isValidSignature`
/// on a block up to five minutes old, and then signs the burn with its own
/// key. A revoke or a pause of the mandate stops only the intents Circle has
/// not accepted yet; a transfer it accepted completes. Deposits sit in
/// Circle's upgradeable wallet and come back by a transfer or by a
/// withdrawal that waits about seven days.
///
/// An intent's own expiry (`maxBlockHeight`) is a block number on this
/// chain, which validation may not read (ERC-7562): it is the agent's to
/// choose, and the policy holds the account's word to `vouchUntil`, a time.
contract GatewayIntentDecoder is IVenueDecoder {
    /// @dev The version of this contract's code (semantic versioning), raised with
    /// any change to its bytecode. A release tag names the versions it carries.
    string public constant VERSION = "0.1.0";

    /// The owner's choice for this venue. `config` is `abi.encode(Config)`.
    struct Config {
        /// An intent's `vouchUntil` is at most this many seconds after the
        /// operation that registers it; at most `MAX_LIFE`.
        uint32 maxLife;
        /// Whether the agent may deposit a route's token into the wallet.
        bool deposits;
        /// The transfers the agent may make; at most `MAX_ROUTES`.
        Route[] routes;
    }

    /// A transfer the agent may make: from this chain's wallet, in one
    /// token, to one domain, minter, token and recipient there.
    struct Route {
        /// The token spent here; the wallet must support it (`checkConfig`).
        address sourceToken;
        /// Circle's domain of the destination (0 is Ethereum's: no sentinel).
        uint32 destinationDomain;
        /// The Gateway minter there.
        address destinationContract;
        /// The token minted there.
        address destinationToken;
        /// Who receives the mint: zero for the account itself, otherwise exactly this address.
        address recipient;
        /// The most fee one intent of this route may allow Circle, in the source token's units.
        uint256 maxFee;
    }

    /// A burn intent with its transfer spec, as Gateway signs it, without
    /// `hookData` (always empty), and with the decoder's own last word.
    /// `order` is `abi.encode(Intent)`: sixteen words.
    struct Intent {
        /// The last block of this chain in which the burn may run.
        uint256 maxBlockHeight;
        /// The most fee Circle may take, in the source token's units.
        uint256 maxFee;
        /// The spec's format: 1.
        uint32 version;
        /// This chain's Circle domain.
        uint32 sourceDomain;
        /// The destination's Circle domain.
        uint32 destinationDomain;
        /// The wallet here, left-padded.
        bytes32 sourceContract;
        /// The minter there, left-padded.
        bytes32 destinationContract;
        /// The token spent here, left-padded.
        bytes32 sourceToken;
        /// The token minted there, left-padded.
        bytes32 destinationToken;
        /// Whose balance in the wallet is debited, left-padded.
        bytes32 sourceDepositor;
        /// Who receives the mint, left-padded.
        bytes32 destinationRecipient;
        /// Who signed the intent, left-padded.
        bytes32 sourceSigner;
        /// Who may submit the mint (zero: anyone), left-padded.
        bytes32 destinationCaller;
        /// The amount.
        uint256 value;
        /// Makes the spec unique.
        bytes32 salt;
        /// Not Gateway's: the last second the account vouches for the intent.
        uint48 vouchUntil;
    }

    /// @dev The order is neither an intent of sixteen words nor a deposit of sixty-eight bytes.
    error NotAnIntent();
    /// @dev The intent's spec is of another format than version 1.
    /// @param version The intent's version.
    error OtherVersion(uint32 version);
    /// @dev The intent spends from another chain's wallet or another contract.
    error NotThisWallet();
    /// @dev The intent debits another balance than the account's, or is signed by another.
    error NotTheAccountsIntent();
    /// @dev No route of the config has the intent's tokens and destination.
    error RouteNotListed();
    /// @dev The intent's routes are listed, but none to its recipient.
    /// @param recipient The intent's recipient.
    error RecipientNotListed(bytes32 recipient);
    /// @dev The config lists the intent's route more than once.
    error RouteListedTwice();
    /// @dev Somebody other than the account is the only one who may submit the mint.
    /// @param caller The intent's destination caller.
    error MintHeldByAnother(bytes32 caller);
    /// @dev The intent, or the deposit, moves nothing.
    error NothingToMove();
    /// @dev The intent allows Circle more fee than the route's cap.
    /// @param maxFee The intent's fee cap.
    error FeeAboveTheCap(uint256 maxFee);
    /// @dev The intent says no end to the account's word.
    error NeverEnds();
    /// @dev A call of sixty-eight bytes that is not `deposit(token, value)`.
    /// @param selector The call's selector.
    error NotADeposit(bytes4 selector);
    /// @dev The owner did not allow deposits.
    error DepositsNotAllowed();
    /// @dev The deposit's token is no route's source token.
    /// @param token The deposit's token.
    error TokenNotListed(address token);
    /// @dev There is no code at the wallet's address.
    error NotAContract();
    /// @dev The wallet's domain separator is not Gateway's.
    error NotGatewaysDomain();
    /// @dev The config breaks a rule of `checkConfig`, or lists more than `MAX_ROUTES` routes.
    error InvalidConfig();

    /// EIP-712 domain separator of Gateway's burn intents: the domain
    /// `{name: "GatewayWallet", version: "1"}`, with no chain id and no
    /// contract, so that an intent reads the same on every chain.
    bytes32 public constant DOMAIN_SEPARATOR = 0x23a37920eca61226c76d13c4462857a362147e4b18da665dba894fa297ae4f34;
    /// EIP-712 type hash of a transfer spec, from Gateway's type string.
    bytes32 public constant TRANSFER_SPEC_TYPE_HASH = keccak256(
        "TransferSpec(uint32 version,uint32 sourceDomain,uint32 destinationDomain,bytes32 sourceContract,bytes32 destinationContract,bytes32 sourceToken,bytes32 destinationToken,bytes32 sourceDepositor,bytes32 destinationRecipient,bytes32 sourceSigner,bytes32 destinationCaller,uint256 value,bytes32 salt,bytes hookData)"
    );
    /// EIP-712 type hash of a burn intent, from Gateway's type string.
    bytes32 public constant BURN_INTENT_TYPE_HASH = keccak256(
        "BurnIntent(uint256 maxBlockHeight,uint256 maxFee,TransferSpec spec)TransferSpec(uint32 version,uint32 sourceDomain,uint32 destinationDomain,bytes32 sourceContract,bytes32 destinationContract,bytes32 sourceToken,bytes32 destinationToken,bytes32 sourceDepositor,bytes32 destinationRecipient,bytes32 sourceSigner,bytes32 destinationCaller,uint256 value,bytes32 salt,bytes hookData)"
    );
    /// The hash of an empty `hookData`, the only one this decoder admits.
    bytes32 internal constant EMPTY_HOOK_DATA = keccak256("");
    /// The first four bytes of a transfer spec's byte encoding, whose hash the wallet records.
    bytes4 internal constant TRANSFER_SPEC_MAGIC = 0xca85def7;
    /// `deposit(address,uint256)` of the wallet.
    bytes4 public constant DEPOSIT = 0x47e7ef24;
    /// The length of an encoded intent: sixteen words.
    uint256 internal constant INTENT_LENGTH = 16 * 32;
    /// The length of a deposit's calldata: the selector and two words.
    uint256 internal constant DEPOSIT_LENGTH = 4 + 2 * 32;
    /// The most routes a config may list: `judge` reads them all, inside a gas bound.
    uint256 public constant MAX_ROUTES = 16;
    /// The longest a config may let the account vouch for an intent: one
    /// hour. Circle asks the account once, on a block up to about five
    /// minutes old, so minutes are all a transfer needs; a longer word only
    /// leaves a signed intent acceptable for longer.
    uint32 public constant MAX_LIFE = 1 hours;

    /// The Gateway wallet: the venue, and the spender of a deposit.
    address public immutable override venue;
    /// The wallet's Circle domain, read at deployment.
    uint32 public immutable domain;

    /// @dev Decoder constructor: reads the wallet's domain once, so that
    /// `judge` reads no storage, and holds the wallet's signing domain to
    /// Gateway's, so that a decoder built for another contract fails safe.
    /// @param wallet Circle's Gateway wallet on this chain.
    constructor(address wallet) {
        if (wallet.code.length == 0) revert NotAContract();
        if (IGatewayWallet(wallet).domainSeparator() != DOMAIN_SEPARATOR) revert NotGatewaysDomain();
        venue = wallet;
        domain = IGatewayWallet(wallet).domain();
    }

    /// @inheritdoc IVenueDecoder
    /// @dev The wallet takes a deposit itself.
    function spender() external view override returns (address) {
        return venue;
    }

    /// @inheritdoc IVenueDecoder
    /// @dev An intent: applies the rules listed for the contract. `notBefore`
    /// is `vouchUntil - maxLife` (zero when `vouchUntil` is not above
    /// `maxLife`): an intent registered no earlier than that is vouched for
    /// at most `maxLife` seconds, and a config whose `maxLife` is above
    /// `MAX_LIFE` allows nothing: the policy's install pins the config
    /// without asking `checkConfig`. `mostSold` is `value + maxFee`.
    /// A deposit (`order` of sixty-eight bytes): a call the account makes in
    /// the next leg (`VenueCalls`), charged nothing, in a route's token.
    /// Neither rests on `checkConfig` having been asked, but for the wallet's
    /// support of a token, which validation may not read.
    function judge(address account, bytes calldata config, bytes calldata order)
        external
        view
        override
        returns (address sellToken, uint256 mostSold, uint48 notBefore, uint48 validTo, bytes32 digest)
    {
        Config memory c = abi.decode(config, (Config));
        // Bound the loops below, and the account's word: a config past the hour allows nothing
        if (c.routes.length > MAX_ROUTES || c.maxLife > MAX_LIFE) revert InvalidConfig();
        if (order.length == DEPOSIT_LENGTH) return _deposit(c, order);
        Intent memory i = _intent(order);

        // A format this decoder knows
        if (i.version != 1) revert OtherVersion(i.version);
        // Spent from this chain's wallet
        if (i.sourceDomain != domain || i.sourceContract != _word(venue)) revert NotThisWallet();
        // The account's own balance, signed by the account: not a delegate's
        if (i.sourceDepositor != _word(account) || i.sourceSigner != _word(account)) revert NotTheAccountsIntent();
        // Nobody else holds the mint back
        if (i.destinationCaller != bytes32(0) && i.destinationCaller != _word(account)) {
            revert MintHeldByAnother(i.destinationCaller);
        }
        // Something to send, and an end to the account's word
        if (i.value == 0) revert NothingToMove();
        if (i.vouchUntil == 0) revert NeverEnds();
        // A listed route to a listed recipient, within its fee cap
        Route memory r = _route(c.routes, i, account);
        if (i.maxFee > r.maxFee) revert FeeAboveTheCap(i.maxFee);

        // What the intent can cost, when, and the digest Circle will ask the account to vouch for
        sellToken = r.sourceToken;
        mostSold = i.value + i.maxFee;
        validTo = i.vouchUntil;
        notBefore = i.vouchUntil > c.maxLife ? i.vouchUntil - c.maxLife : 0;
        digest = _digest(i, order);
    }

    /// @inheritdoc IVenueDecoder
    /// @dev True means only that the wallet has not burned the intent's
    /// spec. Gateway mints on the destination first and burns here later,
    /// up to the intent's `maxBlockHeight`: an untouched intent may have
    /// been minted already. A deposit is made at once: always false.
    function untouched(address, bytes calldata order) external view override returns (bool) {
        if (order.length == DEPOSIT_LENGTH) return false;
        Intent memory i = _intent(order);
        // The spec's byte encoding: the magic, the three domains' words of four bytes, ten words, an empty `hookData`
        bytes32 specHash = keccak256(
            abi.encodePacked(
                TRANSFER_SPEC_MAGIC, i.version, i.sourceDomain, i.destinationDomain, order[160:480], uint32(0)
            )
        );
        return !IGatewayWallet(venue).isTransferSpecHashUsed(specHash);
    }

    /// @notice Whether `config` is one `judge` can read and an owner can be
    /// shown: a lifetime of at most `MAX_LIFE`, one to `MAX_ROUTES` routes, none twice, each with
    /// a minter and a token on the destination, and a source token the
    /// wallet supports.
    /// @dev The wallet is asked here because `judge` may not ask it: it runs
    /// inside validation, where another contract's storage may not be read.
    /// @param config `abi.encode(Config)`.
    /// @return True if the config passes; otherwise the call reverts with
    /// `InvalidConfig`, so it never returns false.
    function checkConfig(bytes calldata config) external view returns (bool) {
        Config memory c = abi.decode(config, (Config));
        if (c.maxLife == 0 || c.maxLife > MAX_LIFE || c.routes.length == 0 || c.routes.length > MAX_ROUTES) {
            revert InvalidConfig();
        }
        for (uint256 k; k < c.routes.length; k++) {
            Route memory r = c.routes[k];
            if (r.destinationContract == address(0) || r.destinationToken == address(0)) revert InvalidConfig();
            if (!IGatewayWallet(venue).isTokenSupported(r.sourceToken)) revert InvalidConfig();
            // Not listed before (at most `MAX_ROUTES`, so the quadratic scan stays small)
            for (uint256 j; j < k; j++) {
                if (_sameRoute(c.routes[j], r)) revert InvalidConfig();
            }
        }
        return true;
    }

    /// @dev A deposit: exactly `deposit(token, value)`, of a route's token,
    /// above zero, where the owner allows deposits. Its hash binds the leg
    /// after the registration to this call at the wallet.
    /// @param c The owner's config.
    /// @param order The call's calldata, sixty-eight bytes.
    /// @return token The deposit's token, which must keep a limit in the mandate.
    /// @return mostSold Zero: a deposit is not charged.
    /// @return notBefore Zero.
    /// @return validTo Zero: a call, not an order.
    /// @return digest The call's hash.
    function _deposit(Config memory c, bytes calldata order)
        internal
        pure
        returns (address token, uint256 mostSold, uint48 notBefore, uint48 validTo, bytes32 digest)
    {
        if (bytes4(order[0:4]) != DEPOSIT) revert NotADeposit(bytes4(order[0:4]));
        if (!c.deposits) revert DepositsNotAllowed();
        // Reverts on an address word with anything above its 160 bits: one reading
        uint256 value;
        (token, value) = abi.decode(order[4:], (address, uint256));
        if (value == 0) revert NothingToMove();
        bool listed;
        for (uint256 k; k < c.routes.length; k++) {
            if (c.routes[k].sourceToken == token) listed = true;
        }
        if (!listed) revert TokenNotListed(token);
        return (token, 0, 0, 0, VenueCalls.digest(0, order));
    }

    /// @dev Decodes an intent. `abi.decode` reverts on a word not in
    /// canonical form (a version, a domain or `vouchUntil` with high bits
    /// set), so the bytes `_digest` hashes are exactly the intent decoded here.
    /// @param order `abi.encode(Intent)`.
    /// @return The decoded intent.
    function _intent(bytes calldata order) internal pure returns (Intent memory) {
        // exactly the sixteen words: nothing may ride along outside the hash
        if (order.length != INTENT_LENGTH) revert NotAnIntent();
        return abi.decode(order, (Intent));
    }

    /// @dev The route the intent takes: its tokens, its destination and its
    /// recipient listed exactly once. Every route is read, not only up to
    /// the first match, so that one listed twice is caught (which of its two
    /// fee caps would hold?). A route with no destination contract or no
    /// destination token, which `checkConfig` refuses, matches nothing
    /// (#820): `judge` does not rest on `checkConfig` having been asked.
    /// @param routes The routes of the owner's config.
    /// @param i The intent.
    /// @param account The account: the recipient of a route that names none.
    /// @return r The route.
    function _route(Route[] memory routes, Intent memory i, address account) internal pure returns (Route memory r) {
        bool found;
        bool destination;
        for (uint256 k; k < routes.length; k++) {
            Route memory x = routes[k];
            if (
                x.destinationContract == address(0) || x.destinationToken == address(0)
                    || _word(x.sourceToken) != i.sourceToken || x.destinationDomain != i.destinationDomain
                    || _word(x.destinationContract) != i.destinationContract
                    || _word(x.destinationToken) != i.destinationToken
            ) continue;
            destination = true;
            // zero: the account itself, on the destination
            if (_word(x.recipient == address(0) ? account : x.recipient) != i.destinationRecipient) continue;
            if (found) revert RouteListedTwice();
            (found, r) = (true, x);
        }
        if (!destination) revert RouteNotListed();
        if (!found) revert RecipientNotListed(i.destinationRecipient);
    }

    /// @dev Whether two routes are one: the same tokens, destination and recipient.
    /// @param a A route.
    /// @param b Another.
    /// @return True if they match the same intents.
    function _sameRoute(Route memory a, Route memory b) internal pure returns (bool) {
        return a.sourceToken == b.sourceToken && a.destinationDomain == b.destinationDomain
            && a.destinationContract == b.destinationContract && a.destinationToken == b.destinationToken
            && a.recipient == b.recipient;
    }

    /// @dev EIP-712 of one burn intent in Gateway's domain: the spec's
    /// thirteen words (version to salt) and the hash of an empty `hookData`
    /// behind its type hash; the intent's two words and that hash behind
    /// the intent's.
    /// @param i The intent, decoded from `order`.
    /// @param order `abi.encode(Intent)`, already checked by `_intent`.
    /// @return The digest Gateway asks the account to vouch for.
    function _digest(Intent memory i, bytes calldata order) internal pure returns (bytes32) {
        bytes32 spec = keccak256(abi.encodePacked(TRANSFER_SPEC_TYPE_HASH, order[64:480], EMPTY_HOOK_DATA));
        bytes32 structHash = keccak256(abi.encode(BURN_INTENT_TYPE_HASH, i.maxBlockHeight, i.maxFee, spec));
        return keccak256(abi.encodePacked(hex"1901", DOMAIN_SEPARATOR, structHash));
    }

    /// @dev An address as Gateway's left-padded word.
    /// @param a The address.
    /// @return The word.
    function _word(address a) internal pure returns (bytes32) {
        return bytes32(uint256(uint160(a)));
    }
}
