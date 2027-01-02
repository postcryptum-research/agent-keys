// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {IPolicy} from "kernel/src/interfaces/IERC7579Modules.sol";
import {Paid, Pending, PaymasterPin, TokenLimit, VenuePin} from "./PolicyStorage.sol";

/// @title IAgentPolicy - everything a caller may ask of AgentPolicy at its address
/// @notice The policy's whole external interface, at the one address Kernel
/// knows: the functions `AgentPolicy` runs itself, and those its fallback
/// runs in a fixed part by DELEGATECALL (`setGuardian` and `pause` in
/// `PolicyInstall`, `x402Reclaim` and `venueReclaim` in `PolicyRecords`, the views in
/// `PolicyViews`). Bind to the policy through
/// this interface: the `AgentPolicy` artifact holds the first kind only.
/// The errors and events are the ones the policy and its parts raise and
/// emit, with the same signatures.
interface IAgentPolicy is IPolicy {
    /// @dev The install data is malformed, or breaks a rule of the mandate's form.
    error InvalidConfig();
    /// @dev A carry view asked about an installation that has not ended, or
    /// one that is not the id's last where only that one is answered (#287, #470).
    error NotEnded();
    /// @dev An allow-list entry no agent may have.
    /// @param target The refused target.
    /// @param selector Its selector; zero for a place of one of the mandate's venues.
    error ForbiddenTarget(address target, bytes4 selector);
    /// @dev The account did not say which EntryPoint it uses.
    error UnknownEntryPoint();
    /// @dev The account did not answer `validationConfig` at install.
    error UnreadValidators();
    /// @dev `x402Reclaim`: no such authorization is registered, or for another token.
    error X402NotRegistered();
    /// @dev `x402Reclaim`: the authorization can still settle.
    error X402StillLive();
    /// @dev `x402Reclaim`: the token reports the authorization's nonce used.
    error X402Settled();
    /// @dev `venueReclaim`: no venue of the mandate, its code changed, it is paused, or a refund is being measured.
    error VenueUnavailable();
    /// @dev `venueReclaim`: nothing charged for this is left to come back.
    error NothingPaid();
    /// @dev `venueReclaim`: the account received nothing in the venue's refund call.
    error NothingCameBack();
    /// @dev `pause`: the caller is neither the mandate's guardian nor the account.
    error NotTheGuardian();
    /// @dev `pause`: the address is none of the mandate's shape judges or venue decoders.
    error NotAModule();

    /// @dev A mandate was installed.
    /// @param account The account.
    /// @param id The permission id.
    /// @param validUntil The mandate's last valid second.
    /// @param maxValuePerOp The most native value one operation may move.
    /// @param budget The native budget.
    event AgentPolicySet(
        address indexed account, bytes32 indexed id, uint48 validUntil, uint128 maxValuePerOp, uint128 budget
    );
    /// @dev An x402 authorization was registered and charged, in validation.
    /// @param account The account that pays.
    /// @param token The EIP-3009 token.
    /// @param to The payee.
    /// @param value The amount.
    /// @param validAfter The authorization's `validAfter`.
    /// @param validBefore The authorization's `validBefore`.
    /// @param nonce The authorization's nonce.
    event X402Authorized(
        address indexed account,
        address indexed token,
        address indexed to,
        uint256 value,
        uint256 validAfter,
        uint256 validBefore,
        bytes32 nonce
    );
    /// @dev An authorization that expired unused was reclaimed.
    /// @param account The account.
    /// @param id The permission id.
    /// @param digest The authorization's digest.
    /// @param value The amount the registration charged.
    event X402Reclaimed(address indexed account, bytes32 indexed id, bytes32 digest, uint256 value);
    /// @dev A venue gave a payment back, and its charge returned.
    /// @param account The account.
    /// @param id The permission id.
    /// @param decoder The venue's decoder.
    /// @param name What the payment was recorded under.
    /// @param token The token.
    /// @param value What of the charge returned.
    event VenueReclaimed(
        address indexed account, bytes32 indexed id, address indexed decoder, bytes32 name, address token, uint256 value
    );
    /// @dev An order, or a call a decoder judged, was registered and charged, in validation.
    /// @param account The account that sells.
    /// @param decoder The venue's decoder.
    /// @param order The order, in the decoder's encoding.
    event OrderRegistered(address indexed account, address indexed decoder, bytes order);
    /// @dev The owner named a guardian for the permission's mandate.
    /// @param account The account.
    /// @param id The permission id.
    /// @param guardian The guardian; zero for none.
    event GuardianSet(address indexed account, bytes32 indexed id, address guardian);
    /// @dev A module of the permission's mandate was paused, or the pause lifted.
    /// @param account The account.
    /// @param id The permission id.
    /// @param module The shape judge or venue decoder.
    /// @param paused True when paused.
    event ModulePaused(address indexed account, bytes32 indexed id, address indexed module, bool paused);

    // --- AgentPolicy's own ---

    /// @return The version of `AgentPolicy`'s code.
    function VERSION() external view returns (string memory);
    /// @return `Safe.execTransaction`'s selector.
    function SAFE_EXEC_TRANSACTION() external view returns (bytes4);
    /// @return `multiSend(bytes)`'s selector.
    function MULTI_SEND() external view returns (bytes4);
    /// @return `SafeNonceAssert.check`'s selector.
    function NONCE_CHECK() external view returns (bytes4);
    /// @return EIP-3009's `TransferWithAuthorization` type hash.
    function TRANSFER_WITH_AUTHORIZATION_TYPEHASH() external view returns (bytes32);
    /// @return The SafeNonceAssert every Safe transaction is paired with.
    function NONCE_ASSERT() external view returns (address);
    /// @return The fixed install code (`PolicyInstall`).
    function INSTALL() external view returns (address);
    /// @return The fixed view code (`PolicyViews`).
    function VIEWS() external view returns (address);
    /// @return The fixed records code (`PolicyRecords`).
    function RECORDS() external view returns (address);
    /// @param token The ERC-6909 contract.
    /// @param id The token id.
    /// @return The key an id's limit is kept under, in the place of a token's address.
    function idAsset(address token, uint256 id) external pure returns (address);
    /// @dev Registers an authorization, in validation; executed, it does nothing.
    function x402Authorize(
        address token,
        address from,
        address to,
        uint256 value,
        uint256 validAfter,
        uint256 validBefore,
        bytes32 nonce
    ) external;
    /// @dev Registers an order, in validation; executed, it does nothing.
    function orderRegister(address decoder, bytes calldata config, bytes calldata order) external;

    // --- PolicyRecords', through the fallback ---

    /// @dev Returns to the budget an authorization that expired unused.
    function x402Reclaim(
        bytes32 id,
        address token,
        address to,
        uint256 value,
        uint256 validAfter,
        uint256 validBefore,
        bytes32 nonce
    ) external;
    /// @dev Asks a venue for a refund, and returns to the budget what the account received.
    function venueReclaim(bytes32 id, address decoder, bytes calldata order) external;

    // --- PolicyInstall's, through the fallback ---

    /// @dev Names the guardian of the permission's current mandate; the owner's step.
    function setGuardian(bytes32 id, address guardian) external;
    /// @dev Pauses a module of an account's mandate, or lifts the pause.
    function pause(address account, bytes32 id, address module, bool paused) external;

    // --- PolicyViews', through the fallback ---

    /// @return The number of the account's permissions with a mandate here.
    function usedIds(address account) external view returns (uint256);
    /// @return validUntil The last valid second; 0 if not installed.
    /// @return epoch The number of times the id was uninstalled.
    /// @return maxValuePerOp The most native value one operation may move.
    /// @return budget The native budget.
    /// @return spent What has been charged to it.
    /// @return validAfter The first valid second.
    function configs(address account, bytes32 id)
        external
        view
        returns (
            uint48 validUntil,
            uint32 epoch,
            uint128 maxValuePerOp,
            uint128 budget,
            uint128 spent,
            uint48 validAfter
        );
    /// @return seconds_ The budgets' window in seconds; 0 for none.
    /// @return seen The window `spent` counts for, plus one.
    function period(address account, bytes32 id) external view returns (uint32 seconds_, uint48 seen);
    /// @return The most an operation may offer per gas; 0 for none.
    function maxFeePerGas(address account, bytes32 id) external view returns (uint64);
    /// @return A paymaster the mandate names, and what it may bill.
    function paymaster(address account, bytes32 id, address paymaster_) external view returns (PaymasterPin memory);
    /// @return seconds_ The ended installation's window in seconds.
    /// @return spent What it charged to its native budget.
    /// @return seen The window `spent` counts for, plus one.
    /// @return face Its native token's ERC-20 face; zero for none.
    /// @return shift 18 minus the face's decimals.
    function spentBefore(address account, bytes32 id, uint32 epoch)
        external
        view
        returns (uint32 seconds_, uint128 spent, uint48 seen, address face, uint8 shift);
    /// @return spent What a token or an id spent under an ended installation.
    /// @return seen The window `spent` counts for, plus one.
    function tokenSpentBefore(address account, bytes32 id, uint32 epoch, address token)
        external
        view
        returns (uint128 spent, uint48 seen);
    /// @return The ended installation's native total; 0 if none.
    /// @return totalSpent What it charged to that total.
    function totalSpentBefore(address account, bytes32 id, uint32 epoch)
        external
        view
        returns (uint128, uint128 totalSpent);
    /// @return The ended installation's guardian; zero for none.
    function guardianBefore(address account, bytes32 id, uint32 epoch) external view returns (address);
    /// @return Who had paused the module under the ended installation: bit 1 the owner, bit 2 the guardian.
    function pausedBefore(address account, bytes32 id, uint32 epoch, address module) external view returns (uint8);
    /// @return A token's total under an ended installation; 0 if none.
    /// @return totalSpent What it charged to that total.
    function tokenTotalSpentBefore(address account, bytes32 id, uint32 epoch, address token)
        external
        view
        returns (uint128, uint128 totalSpent);
    /// @return The native total of the current mandate; 0 for none.
    /// @return totalSpent What has been charged to it.
    function total(address account, bytes32 id) external view returns (uint128, uint128 totalSpent);
    /// @return A token's total under the current mandate; 0 for none.
    /// @return totalSpent What has been charged to it.
    function tokenTotal(address account, bytes32 id, address token) external view returns (uint128, uint128 totalSpent);
    /// @return An ERC-6909 id's total under the current mandate; 0 for none.
    /// @return totalSpent What has been charged to it.
    function idTotal(address account, bytes32 id, address token, uint256 tokenId)
        external
        view
        returns (uint128, uint128 totalSpent);
    /// @return True if the address is a place of one of the account's venues.
    function venuePlace(address account, address place) external view returns (bool);
    /// @return The pin of a venue's decoder under the current mandate.
    function venue(address account, bytes32 id, address decoder) external view returns (VenuePin memory);
    /// @return True if `(target, selector)` is on the current mandate's allow-list.
    function isAllowed(address account, bytes32 id, address target, bytes4 selector) external view returns (bool);
    /// @return The current mandate's limit for a token, and what it has spent.
    function tokenLimit(address account, bytes32 id, address token) external view returns (TokenLimit memory);
    /// @return True if a payment of the token may name the address.
    function payeeAllowed(address account, bytes32 id, address token, address payee) external view returns (bool);
    /// @return A registration under the current installation, by its digest.
    function x402Pending(address account, bytes32 id, bytes32 digest) external view returns (Pending memory);
    /// @return What the mandate paid at a venue under `name` and has not got back.
    function venuePaid(address account, bytes32 id, address place, address token, bytes32 name)
        external
        view
        returns (Paid memory);
    /// @return The guardian of the current mandate; zero for none.
    function guardian(address account, bytes32 id) external view returns (address);
    /// @return token The native token's ERC-20 face; zero for none.
    /// @return decimals Its decimals.
    function nativeFace(address account, bytes32 id) external view returns (address token, uint8 decimals);
    /// @return True when the module is paused.
    function paused(address account, bytes32 id, address module) external view returns (bool);
    /// @return byOwner True while the owner's pause holds.
    /// @return byGuardian True while the guardian's pause holds.
    function pauseFlags(address account, bytes32 id, address module)
        external
        view
        returns (bool byOwner, bool byGuardian);
}
