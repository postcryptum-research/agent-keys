// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {
    Config,
    NativeFacePin,
    PAUSED_BY_GUARDIAN,
    PAUSED_BY_OWNER,
    Paid,
    Pending,
    PaymasterPin,
    PolicyStorage,
    TokenLimit,
    TokenState,
    TotalState,
    VenuePin
} from "./PolicyStorage.sol";
import {PolicyRules} from "./PolicyRules.sol";
import {VenueCalls} from "../venues/VenueCalls.sol";

/// @title PolicyViews - the views of a mandate, as fixed code of AgentPolicy
/// @notice What anyone may read of a mandate at the policy's address: its
/// limits and counters, its allow-list, payee lists, venues, registrations,
/// guardian and pauses, and what an ended installation spent, for a
/// successor's install to start from (#287). `AgentPolicy`'s fallback runs
/// these by DELEGATECALL on the policy's storage, so that they answer at the
/// policy's address with the policy's ABI (`IAgentPolicy`), and the policy
/// keeps room under its size limit for what validation runs. Validation
/// never reaches them. They read storage and write none; called on this
/// contract directly they read storage that holds no mandate.
contract PolicyViews {
    /// @dev The version of this contract's code (semantic versioning), raised with
    /// any change to its bytecode. A release tag names the versions it carries.
    string public constant VERSION = "0.1.0";

    /// @dev As `AgentPolicy.NotEnded`: `spentBefore`, `tokenSpentBefore` and
    /// their totals' views were asked about an installation that has not
    /// ended, or `spentBefore` or `totalSpentBefore` about one that is not the
    /// id's last (#287, #470).
    error NotEnded();

    /// @notice The number of the account's permissions with a mandate here.
    /// @param account The account.
    /// @return The count; `isInitialized` reads it.
    function usedIds(address account) external view returns (uint256) {
        return PolicyStorage.store().usedIds[account];
    }

    /// @notice The permission's limits and counters, in the order of `Config`.
    /// @dev The first six of its fields; `period()` returns the other two.
    /// @param account The account.
    /// @param id The permission id.
    /// @return validUntil The last valid second; 0 if the permission is not installed.
    /// @return epoch The number of times the id was uninstalled for the account.
    /// @return maxValuePerOp The most native value one operation may move.
    /// @return budget The native budget, over the mandate's life or per period.
    /// @return spent What has been charged to `budget`, in the period last seen if there are periods.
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
        )
    {
        Config storage c = PolicyStorage.store().configs[id][account];
        return (c.validUntil, c.epoch, c.maxValuePerOp, c.budget, c.spent, c.validAfter);
    }

    /// @notice The budgets' window of a permission in seconds (0: none) and
    /// the window its native `spent` counts for, plus one.
    /// @param account The account.
    /// @param id The permission id.
    /// @return seconds_ The window's length in seconds; 0 for one budget over the mandate's life.
    /// @return seen The window `spent` counts for, plus one; 0 before the first.
    function period(address account, bytes32 id) external view returns (uint32 seconds_, uint48 seen) {
        Config storage c = PolicyStorage.store().configs[id][account];
        return (c.period, c.periodSeen);
    }

    /// @notice The most an operation of the permission's mandate may offer per
    /// gas, its `maxFeePerGas` (#514); 0 for none.
    /// @param account The account.
    /// @param id The permission id.
    /// @return The ceiling, in wei per gas.
    function maxFeePerGas(address account, bytes32 id) external view returns (uint64) {
        return PolicyStorage.store().configs[id][account].maxFeePerGas;
    }

    /// @notice A paymaster the permission's current mandate names (#514), and
    /// what it may bill; `named` false for any other.
    /// @param account The account.
    /// @param id The permission id.
    /// @param paymaster_ The paymaster.
    /// @return The `PaymasterPin`.
    function paymaster(address account, bytes32 id, address paymaster_) external view returns (PaymasterPin memory) {
        bytes32 m = PolicyRules.mandate(id, PolicyStorage.store().configs[id][account].epoch);
        return PolicyStorage.store().paymasters[keccak256(abi.encode(m, paymaster_))][account];
    }

    /// @notice What an ended installation of a permission spent in native
    /// value, for a successor's install to start from (#287). An
    /// installation's native counters stay in the id's `Config` until the
    /// id's next install, so this answers for the id's last installation
    /// only, while the id is not installed again, and reverts otherwise.
    /// @param account The account.
    /// @param id The permission id.
    /// @param epoch The installation: the id's epoch while it was installed.
    /// @return seconds_ Its budgets' window in seconds; 0 for one budget over its life.
    /// @return spent What it charged to its native budget, in the window `seen` names under a period.
    /// @return seen The window `spent` counts for, plus one; 0 before the first.
    /// @return face Its native token's ERC-20 face; zero for none.
    /// @return shift 18 minus the face's decimals; 0 for none.
    function spentBefore(address account, bytes32 id, uint32 epoch)
        external
        view
        returns (uint32 seconds_, uint128 spent, uint48 seen, address face, uint8 shift)
    {
        Config storage c = PolicyStorage.store().configs[id][account];
        // ended, and the id's last installation: uninstalled once since, not installed again
        if (c.validUntil != 0 || uint256(epoch) + 1 != c.epoch) revert NotEnded();
        NativeFacePin memory pin = PolicyStorage.store().nativeFaces[PolicyRules.mandate(id, epoch)][account];
        return (c.period, c.spent, c.periodSeen, pin.token, pin.shift);
    }

    /// @notice What a token, or an ERC-6909 id as `idAsset` names it, spent
    /// under an ended installation of a permission (#287). A token's counters
    /// are kept per installation, so any ended one is answered for.
    /// @param account The account.
    /// @param id The permission id.
    /// @param epoch The installation: below the id's epoch now.
    /// @param token The token, or the id's `idAsset`.
    /// @return spent What it charged to the token's budget, in the window `seen` names under a period.
    /// @return seen The window `spent` counts for, plus one; 0 without a period or before the first.
    function tokenSpentBefore(address account, bytes32 id, uint32 epoch, address token)
        external
        view
        returns (uint128 spent, uint48 seen)
    {
        if (epoch >= PolicyStorage.store().configs[id][account].epoch) revert NotEnded();
        bytes32 m = PolicyRules.mandate(id, epoch);
        TokenState storage t = PolicyRules.token(account, m, token);
        return (t.spent, t.seen);
    }

    /// @notice The guardian of an ended installation of a permission (#846),
    /// for a successor's install to go on with. A guardian is kept per
    /// installation, so any ended one is answered for, as by
    /// `tokenSpentBefore`. `guardian` cannot serve: it reads the id's current
    /// installation, and the epoch moves at the uninstall.
    /// @param account The account.
    /// @param id The permission id.
    /// @param epoch The installation: below the id's epoch now.
    /// @return Its guardian; zero for none.
    function guardianBefore(address account, bytes32 id, uint32 epoch) external view returns (address) {
        if (epoch >= PolicyStorage.store().configs[id][account].epoch) revert NotEnded();
        return PolicyStorage.store().guardians[keccak256(abi.encode(PolicyRules.mandate(id, epoch)))][account];
    }

    /// @notice Who had paused a module under an ended installation of a
    /// permission (#846), for a successor's install to start the module with.
    /// Any ended installation is answered for, as by `guardianBefore`.
    /// @param account The account.
    /// @param id The permission id.
    /// @param epoch The installation: below the id's epoch now.
    /// @param module The shape judge or venue decoder.
    /// @return The bits of the pause: 1 the owner's, 2 the guardian's; 0 for none.
    function pausedBefore(address account, bytes32 id, uint32 epoch, address module) external view returns (uint8) {
        if (epoch >= PolicyStorage.store().configs[id][account].epoch) revert NotEnded();
        return PolicyStorage.store().modulePaused[keccak256(abi.encode(PolicyRules.mandate(id, epoch), module))][account];
    }

    /// @notice The native total of an ended installation of a permission and
    /// what it charged to it (#470), for a successor's install to start from:
    /// answered as `spentBefore` is, for the id's last installation only.
    /// @param account The account.
    /// @param id The permission id.
    /// @param epoch The installation: the id's epoch while it was installed.
    /// @return total Its native total over its life; 0 if it kept none.
    /// @return totalSpent What it charged to that total; 0 if it kept none.
    function totalSpentBefore(address account, bytes32 id, uint32 epoch)
        external
        view
        returns (uint128, uint128 totalSpent)
    {
        Config storage c = PolicyStorage.store().configs[id][account];
        if (c.validUntil != 0 || uint256(epoch) + 1 != c.epoch) revert NotEnded();
        return c.hasTotal ? (c.total, c.totalSpent) : (0, 0);
    }

    /// @notice A token's total, or an ERC-6909 id's as `idAsset` names it,
    /// under an ended installation of a permission, and what was charged to
    /// it (#470): answered as `tokenSpentBefore` is, for any ended one.
    /// @param account The account.
    /// @param id The permission id.
    /// @param epoch The installation: below the id's epoch now.
    /// @param token The token, or the id's `idAsset`.
    /// @return total The token's total over the installation's life; 0 if it had none.
    /// @return totalSpent What it charged to that total.
    function tokenTotalSpentBefore(address account, bytes32 id, uint32 epoch, address token)
        external
        view
        returns (uint128, uint128 totalSpent)
    {
        if (epoch >= PolicyStorage.store().configs[id][account].epoch) revert NotEnded();
        TotalState storage w = PolicyRules.total(account, PolicyRules.mandate(id, epoch), token);
        return (w.total, w.totalSpent);
    }

    /// @notice The native total of the permission's current mandate over its
    /// whole life (#470), and what has been charged to it: the native value
    /// and the gas the account pays for itself, as the budget counts them,
    /// across every period.
    /// @param account The account.
    /// @param id The permission id.
    /// @return total The total; 0 for none.
    /// @return totalSpent What has been charged to it; 0 for none.
    function total(address account, bytes32 id) external view returns (uint128, uint128 totalSpent) {
        Config storage c = PolicyStorage.store().configs[id][account];
        return c.hasTotal ? (c.total, c.totalSpent) : (0, 0);
    }

    /// @notice A token's total under the permission's current mandate, over
    /// the mandate's whole life (#470), and what has been charged to it.
    /// @param account The account.
    /// @param id The permission id.
    /// @param token The token.
    /// @return total The total; 0 for none.
    /// @return totalSpent What has been charged to it.
    function tokenTotal(address account, bytes32 id, address token) public view returns (uint128, uint128 totalSpent) {
        TotalState storage w = PolicyRules.total(
            account, PolicyRules.mandate(id, PolicyStorage.store().configs[id][account].epoch), token
        );
        return (w.total, w.totalSpent);
    }

    /// @notice An ERC-6909 id's total under the permission's current mandate
    /// (#470), and what has been charged to it: `tokenTotal` of its
    /// `idAsset`.
    /// @param account The account.
    /// @param id The permission id.
    /// @param token The ERC-6909 contract.
    /// @param tokenId The token id.
    /// @return total The total; 0 for none.
    /// @return totalSpent What has been charged to it.
    function idTotal(address account, bytes32 id, address token, uint256 tokenId)
        external
        view
        returns (uint128, uint128 totalSpent)
    {
        return tokenTotal(account, id, PolicyRules.idAsset(token, tokenId));
    }

    /// @notice Whether `place` is, or ever was, a venue's own contract, its
    /// decoder or its spender in a mandate of `account`: then no mandate of
    /// the account may name it as a target.
    /// @param account The account.
    /// @param place The address asked about.
    /// @return True if the address is a venue's place: on no allow-list of the account.
    function venuePlace(address account, address place) external view returns (bool) {
        return PolicyStorage.store().venuePlaces[place][account];
    }

    /// @notice The pinned code hash and config hash of a venue's decoder
    /// under the permission; zeros when it is not one of its venues.
    /// @param account The account.
    /// @param id The permission id; its current installation is read.
    /// @param decoder The decoder.
    /// @return The `VenuePin`.
    function venue(address account, bytes32 id, address decoder) external view returns (VenuePin memory) {
        return
            PolicyRules.venue(
                account, PolicyRules.mandate(id, PolicyStorage.store().configs[id][account].epoch), decoder
            );
    }

    /// @notice Whether the permission's current mandate has `(target, selector)`
    /// on its allow-list.
    /// @param account The account.
    /// @param id The permission id.
    /// @param target The target.
    /// @param selector The selector; zero for a plain value transfer.
    /// @return True if the entry is on the allow-list.
    function isAllowed(address account, bytes32 id, address target, bytes4 selector) external view returns (bool) {
        bytes32 m = PolicyRules.mandate(id, PolicyStorage.store().configs[id][account].epoch);
        return PolicyStorage.store().allowed[PolicyRules.allowedKey(m, target, selector)][account].kind != 0;
    }

    /// @notice The permission's current limit for `token`, and what it has spent.
    /// @param account The account.
    /// @param id The permission id.
    /// @param token The token.
    /// @return The `TokenLimit`; `set` is false if the token has no limit.
    function tokenLimit(address account, bytes32 id, address token) external view returns (TokenLimit memory) {
        TokenState storage t =
            PolicyRules.token(account, PolicyRules.mandate(id, PolicyStorage.store().configs[id][account].epoch), token);
        return TokenLimit(t.maxPerOp, t.budget, t.spent, t.set, t.payeesOnly, t.domainSeparator);
    }

    /// @notice Whether the mandate lets `token` reach `payee`: true for any
    /// address when the token has no payee list.
    /// @param account The account.
    /// @param id The permission id.
    /// @param token The token.
    /// @param payee The address asked about.
    /// @return True if a transfer, allowance or x402 payment of the token may name the address.
    function payeeAllowed(address account, bytes32 id, address token, address payee) external view returns (bool) {
        bytes32 m = PolicyRules.mandate(id, PolicyStorage.store().configs[id][account].epoch);
        return !PolicyRules.token(account, m, token).payeesOnly
            || PolicyStorage.store().payees[PolicyRules.payeeKey(m, token, payee)][account];
    }

    /// @notice A registration under the permission's current installation:
    /// an x402 authorization or an order, by its digest.
    /// @param account The account.
    /// @param id The permission id.
    /// @param digest The authorization's or the order's digest.
    /// @return The `Pending`; a zero `value` if the digest is not registered.
    function x402Pending(address account, bytes32 id, bytes32 digest) external view returns (Pending memory) {
        return
            PolicyRules.pending(
                account, PolicyRules.mandate(id, PolicyStorage.store().configs[id][account].epoch), digest
            );
    }

    /// @notice What the permission's current installation has charged for one
    /// thing paid at a venue and not got back (`venueReclaim`, #674).
    /// @param account The account.
    /// @param id The permission id.
    /// @param place The venue's own contract (`IVenueDecoder.venue`).
    /// @param token The token it was paid in.
    /// @param name What it was recorded under: the `digest` the decoder's `judge` answered.
    /// @return The `Paid`; a zero `sum` if nothing is left to come back.
    function venuePaid(address account, bytes32 id, address place, address token, bytes32 name)
        external
        view
        returns (Paid memory)
    {
        bytes32 m = PolicyRules.mandate(id, PolicyStorage.store().configs[id][account].epoch);
        return PolicyRules.paid(account, m, VenueCalls.bound(place, name), token);
    }

    /// @notice The guardian of the permission's current mandate; zero for none.
    /// @param account The account.
    /// @param id The permission id.
    /// @return The guardian.
    function guardian(address account, bytes32 id) external view returns (address) {
        bytes32 m = PolicyRules.mandate(id, PolicyStorage.store().configs[id][account].epoch);
        return PolicyStorage.store().guardians[keccak256(abi.encode(m))][account];
    }

    /// @notice The ERC-20 face of the native token the permission's current
    /// mandate names, whose movements count against the native limits too
    /// (#251); zero for none.
    /// @param account The account.
    /// @param id The permission id.
    /// @return token The token.
    /// @return decimals Its decimals.
    function nativeFace(address account, bytes32 id) external view returns (address token, uint8 decimals) {
        Config storage c = PolicyStorage.store().configs[id][account];
        if (!c.nativeFace) return (address(0), 0);
        NativeFacePin memory face = PolicyStorage.store().nativeFaces[PolicyRules.mandate(id, c.epoch)][account];
        return (face.token, 18 - face.shift);
    }

    /// @notice Whether a module of the permission's current mandate, a shape
    /// judge or a venue decoder, is paused.
    /// @param account The account.
    /// @param id The permission id.
    /// @param module The shape judge or venue decoder.
    /// @return True when paused.
    function paused(address account, bytes32 id, address module) external view returns (bool) {
        bytes32 m = PolicyRules.mandate(id, PolicyStorage.store().configs[id][account].epoch);
        return PolicyStorage.store().modulePaused[keccak256(abi.encode(m, module))][account] != 0;
    }

    /// @notice Who paused a module of a permission's mandate (#264): the
    /// owner, through the account, the mandate's guardian, or both. The
    /// guardian's lift clears its own pause only; the owner's clears both.
    /// @param account The account.
    /// @param id The permission id.
    /// @param module The shape judge or venue decoder.
    /// @return byOwner True while the owner's pause holds.
    /// @return byGuardian True while the guardian's pause holds.
    function pauseFlags(address account, bytes32 id, address module)
        external
        view
        returns (bool byOwner, bool byGuardian)
    {
        bytes32 m = PolicyRules.mandate(id, PolicyStorage.store().configs[id][account].epoch);
        uint8 flags = PolicyStorage.store().modulePaused[keccak256(abi.encode(m, module))][account];
        return (flags & PAUSED_BY_OWNER != 0, flags & PAUSED_BY_GUARDIAN != 0);
    }
}
