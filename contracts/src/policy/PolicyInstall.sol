// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {AgentPolicy} from "../AgentPolicy.sol";
import {IAgentPolicy} from "./IAgentPolicy.sol";
import {IVenueDecoder} from "../venues/IVenueDecoder.sol";
import {
    Config,
    NativeFacePin,
    PAUSED_BY_GUARDIAN,
    PAUSED_BY_OWNER,
    PaymasterPin,
    PolicyStorage,
    ShapePin,
    TokenState,
    TotalState,
    VenueAt,
    VenuePin
} from "./PolicyStorage.sol";
import {IShapeJudge, SHAPE_BATCH, SHAPE_WALLET} from "../judges/IShapeJudge.sol";
import {
    AUTHORIZE_OPERATOR,
    ERC20_APPROVE,
    ERC20_INCREASE_ALLOWANCE,
    ERC20_TRANSFER,
    ERC20_TRANSFER_FROM,
    ERC6909_APPROVE,
    ERC6909_TRANSFER,
    ERC6909_TRANSFER_FROM,
    MULTI_SEND,
    ORDER_REGISTER,
    PolicyRules,
    SAFE_EXEC_TRANSACTION,
    VENUE_RECLAIM,
    X402_AUTHORIZE,
    X402_RECLAIM
} from "./PolicyRules.sol";

/// The one Kernel view the policy reads at install time: which EntryPoint
/// the account answers to, so that it can never become an agent's target.
interface IKernelEntryPoint {
    /// @dev Gets the EntryPoint the account answers to.
    /// @return The EntryPoint's address.
    function entrypoint() external view returns (address);
    /// @dev Gets what the account holds for a validation id: Kernel's
    /// `validationConfig`. The hook is zero where nothing is installed under
    /// the id, and `address(1)` where a validator is installed with no hook.
    /// @param vId The validation id: for a validator, `0x01` and its address.
    /// @return nonce The validation nonce it was installed at.
    /// @return hook The hook, or `address(1)` for none, or zero for not installed.
    function validationConfig(bytes21 vId) external view returns (uint32 nonce, address hook);
}

/// @title PolicyInstall - the install of a mandate, as fixed code of AgentPolicy
/// @notice The code that installs a mandate (issue #251). Deployed on its
/// own; `AgentPolicy` is constructed with its address, held to its code
/// hash, and runs it by DELEGATECALL from `onInstall`, and from its fallback
/// for `setGuardian` and `pause`, on the policy's own storage
/// (`PolicyStorage`), with the account as the caller. It runs in the execution phase of the owner's
/// operation, or in the validation of an account's first operation, whose
/// `initCode` installs its first mandate through a staked factory; there it
/// touches only the account's slots of the policy, and calls code by STATICCALL
/// alone. Called
/// directly, it writes its own storage, which nothing reads: a mandate is
/// what the policy's storage holds.
contract PolicyInstall {
    /// @dev The version of this contract's code (semantic versioning), raised with
    /// any change to its bytecode. A release tag names the versions it carries.
    string public constant VERSION = "0.1.0";

    // The errors and the event of `AgentPolicy` that an install raises, with
    // the same signatures, so that the policy's callers see them as its own.
    /// @dev Kernel's: the permission id already has a mandate.
    /// @param smartAccount The account.
    error AlreadyInitialized(address smartAccount);
    /// @dev The install data is malformed, or breaks a rule of the mandate's form.
    error InvalidConfig();
    /// @dev A target no agent may have, whatever the allow-list says.
    /// @param target The target.
    /// @param selector The selector.
    error ForbiddenTarget(address target, bytes4 selector);
    /// @dev The account does not answer `entrypoint()`, so its EntryPoint cannot be kept out.
    error UnknownEntryPoint();
    /// @notice The account did not answer `validationConfig`, so whether a target is one of its validators is unknown.
    error UnreadValidators();

    /// @dev Kernel's: the permission id has no mandate.
    /// @param smartAccount The account.
    error NotInitialized(address smartAccount);
    /// @dev As `AgentPolicy.NotTheGuardian`.
    error NotTheGuardian();
    /// @dev As `AgentPolicy.NotAModule`.
    error NotAModule();

    /// @dev As `AgentPolicy.GuardianSet`.
    /// @param account The account.
    /// @param id The permission id.
    /// @param guardian The guardian.
    event GuardianSet(address indexed account, bytes32 indexed id, address guardian);

    /// @dev As `AgentPolicy.ModulePaused`.
    /// @param account The account.
    /// @param id The permission id.
    /// @param module The shape judge or venue decoder.
    /// @param paused True when paused, false when the pause was lifted.
    event ModulePaused(address indexed account, bytes32 indexed id, address indexed module, bool paused);

    /// @dev As `AgentPolicy.AgentPolicySet`: a mandate was installed.
    /// @param account The account.
    /// @param id The permission id, as Kernel passes it.
    /// @param validUntil The mandate's last valid second.
    /// @param maxValuePerOp The most native value one operation may move.
    /// @param budget The native budget, over the mandate's life or per period.
    event AgentPolicySet(
        address indexed account, bytes32 indexed id, uint48 validUntil, uint128 maxValuePerOp, uint128 budget
    );

    // The install data's first word — the offset of `targets` — tells the
    // encodings apart: seven head words, eight with `payees`, or ten with
    // `payees`, `period` and `venues`. Data whose first word is none of
    // them is refused, and so is data whose word does not match its body,
    // so no install drops a list. That the
    // owner sees exactly what is installed rests on the reviewing app,
    // which accepts canonical encodings only; this contract decodes as
    // loosely as `abi.decode` does.
    /// Seven words: the plain mandate, without payee lists, period or venues
    uint256 internal constant HEAD_WITHOUT_PAYEES = 7 * 32;
    /// Eight words: with `TokenPayees[] payees`, which must not be empty then
    uint256 internal constant HEAD_WITH_PAYEES = 8 * 32;
    /// Ten words: `payees` (which may then be empty), `uint32 period` and
    /// `Venue[] venues`. For a mandate with a budget per period, with
    /// venues or without; one without a period is encoded in a shorter form
    /// and has no venues.
    uint256 internal constant HEAD_WITH_TRADING = 10 * 32;
    /// Eleven words: the ten, then `IdCap[] ids`, which must not be empty
    /// then. `payees` and `venues` may be empty and `period` may be 0 here
    /// (with no venues): the form exists to carry the id limits.
    uint256 internal constant HEAD_WITH_IDS = 11 * 32;
    /// Twelve words: the eleven, then `ShapeJudge[] shapes`, which must not
    /// be empty then; `ids` may be. For a mandate with a Safe transaction or a
    /// batch on its allow-list: each needs the shape judge for its selector.
    uint256 internal constant HEAD_WITH_SHAPES = 12 * 32;
    /// Fourteen words: the twelve (`shapes` may then be empty), then
    /// `NativeFace face`, two words inline: an ERC-20 that moves the native
    /// balance (Arc's USDC) and its decimals. What the mandate's limit of that
    /// token charges counts against the native limits too.
    uint256 internal constant HEAD_WITH_FACE = 14 * 32;
    /// Eighteen words: the fourteen (`face` may then be zero: none), then
    /// `AgentPolicy.Predecessor carry`, four words inline: the ended
    /// installation whose spent amounts the new one starts from (#287).
    uint256 internal constant HEAD_WITH_CARRY = 18 * 32;
    /// Twenty-one words: the eighteen (the predecessor may then be none: its
    /// four words zero), then three more: `uint128 native`,
    /// `AgentPolicy.TokenTotal[] tokens` and `AgentPolicy.IdTotal[] ids`, the
    /// totals over the mandate's whole life beside its budgets per period
    /// (#470). Only with a period, and with one total at least.
    uint256 internal constant HEAD_WITH_TOTALS = 21 * 32;
    /// Twenty-two words: the twenty-one (the totals may then be none, and
    /// the period 0 without them), then `uint64 maxFeePerGas`, not 0: the
    /// most an operation may offer per gas (#514).
    uint256 internal constant HEAD_WITH_GAS = 22 * 32;
    /// Twenty-three words: the twenty-two, then `AgentPolicy.GasPaymaster[]
    /// paymasters`, not empty: the paymasters the mandate accepts, each a
    /// sponsor or one billing a limited token (#514). In the shorter forms
    /// the mandate names none, and an operation through any is refused.
    uint256 internal constant HEAD_WITH_PAYMASTERS = 23 * 32;
    /// The most paymasters a mandate names.
    uint256 internal constant MAX_PAYMASTERS = 4;
    /// The forms above, a bit for each number of head words.
    uint256 internal constant FORMS = (1 << 7) | (1 << 8) | (1 << 10) | (1 << 11) | (1 << 12) | (1 << 14) | (1 << 18)
        | (1 << 21) | (1 << 22) | (1 << 23);

    /// The gas each question to a predecessor may take (#287): its views
    /// read a few of the account's slots. Its code is the one the owner pinned.
    uint256 internal constant CARRY_GAS = 100_000;

    /// A predecessor's native counters (#287), read before the install writes
    /// the id's `Config`: the same `Config` when the predecessor is this
    /// policy under the same id. A zero `policy` means no predecessor.
    struct Carried {
        address policy;
        bytes32 id;
        uint32 epoch;
        uint32 period;
        uint128 spent;
        uint48 seen;
        address face;
        uint8 shift;
        // What it charged to its native total; 0 if it kept none (#470)
        uint256 totalSpent;
        // Its guardian; zero for none, and for a predecessor that does not say (#846)
        address guardian;
    }

    /// @dev Installs a mandate under a permission of the account. Kernel calls
    /// it when the account installs a permission with this policy (an
    /// owner's operation: `permission add`, `permission rotate`, or the
    /// account's creation with its first permission). Nothing of an earlier
    /// installation of the id is found again: entries are keyed by the
    /// mandate (`_mandate`), and the counters start at zero, or at those of
    /// the ended installation the eighteen-word form names (#287). The
    /// guardian and the pauses of that installation go on with the new one
    /// (#846, `_carryPauses`); without one a mandate starts with no guardian
    /// and nothing paused. `payable` for the interface; no value is used.
    /// @param data `bytes32 id ++ abi.encode(address[] targets, bytes4[] selectors,
    ///              uint128 maxValuePerOp, uint128 budget, uint48 validUntil, AgentPolicy.TokenCap[] tokens,
    ///              uint48 validAfter)`, optionally with one more parameter
    ///              `AgentPolicy.TokenPayees[] payees`, or with three more:
    ///              `AgentPolicy.TokenPayees[] payees, uint32 period, AgentPolicy.Venue[] venues`. A
    ///              mandate is encoded in the shortest form that holds it; the
    ///              longer forms are the `HEAD_WITH_*` constants above.
    function onInstall(bytes calldata data) external payable {
        // The permission id comes first, as Kernel packs it
        bytes32 id = bytes32(data[0:32]);
        // One mandate per id at a time: an installed one is uninstalled first
        Config storage c = PolicyStorage.store().configs[id][msg.sender];
        if (c.validUntil != 0) revert AlreadyInitialized(msg.sender);
        // One of the forms, told by the first word; each step below reads the
        // words its form has, the longer forms holding the shorter ones' words
        uint256 head = uint256(bytes32(data[32:64]));
        if (head % 32 != 0 || head > HEAD_WITH_PAYMASTERS || (FORMS >> (head / 32)) & 1 == 0) revert InvalidConfig();
        // The predecessor of the eighteen-word form, asked before the id's `Config` is written
        Carried memory before = _predecessor(data[32:]);
        address[] memory targets;
        bytes4[] memory selectors;
        AgentPolicy.TokenCap[] memory tokens;
        {
            // The seven head parameters every form starts with
            uint128 maxValuePerOp;
            uint128 budget;
            uint48 validUntil;
            uint48 validAfter;
            (targets, selectors, maxValuePerOp, budget, validUntil, tokens, validAfter) =
                abi.decode(data[32:], (address[], bytes4[], uint128, uint128, uint48, AgentPolicy.TokenCap[], uint48));
            // At least one entry, a selector for each target, and a window that is not empty
            if (targets.length == 0 || targets.length != selectors.length || validUntil == 0 || validAfter >= validUntil) {
                revert InvalidConfig();
            }
            // The window and the native limits, written first; every call
            // below is a STATICCALL, so nothing sees them before the install
            // ends. The counters from zero, since an earlier installation of
            // the id left its own in this `Config`; the predecessor's are
            // carried at the end
            c.validUntil = validUntil;
            c.validAfter = validAfter;
            c.maxValuePerOp = maxValuePerOp;
            c.budget = budget;
            c.spent = 0;
            c.periodSeen = 0;
            emit AgentPolicySet(msg.sender, id, validUntil, maxValuePerOp, budget);
        }

        // Every entry below is keyed by this installation
        bytes32 m = PolicyRules.mandate(id, c.epoch);
        // The predecessor's guardian goes on with the mandate (#846)
        if (before.guardian != address(0)) {
            PolicyStorage.store().guardians[keccak256(abi.encode(m))][msg.sender] = before.guardian;
            emit GuardianSet(msg.sender, id, before.guardian);
        }
        {
            // The EntryPoint holds the account's deposit: it must be known to be kept out
            address entryPoint = _entryPointOf(msg.sender);
            if (entryPoint == address(0)) revert UnknownEntryPoint();
            // The shape judges of the twelve-word form, before the allow-list that names their calls
            _installShapes(m, data[32:]);
            // The predecessor's pauses of the mandate's judges and venues
            // (#846), asked before the allow-list is written (`_askWord`)
            _carryPauses(id, m, data[32:], before);
            // Allow-list each (target, selector), refusing the targets no agent may
            // have: the shared rules, the EntryPoint, and a validator the account
            // has installed, whichever function of it is named
            for (uint256 i; i < targets.length; i++) {
                if (
                    !PolicyRules.targetAllowed(targets[i], selectors[i]) || targets[i] == entryPoint
                        || _isValidatorOf(msg.sender, targets[i])
                ) {
                    revert ForbiddenTarget(targets[i], selectors[i]);
                }
                PolicyStorage.store().allowed[PolicyRules.allowedKey(m, targets[i], selectors[i])][msg.sender].kind =
                    _kindOf(m, selectors[i]);
            }
        }
        // One limit per token, none for the zero address; nothing spent yet
        for (uint256 i; i < tokens.length; i++) {
            TokenState storage t = PolicyRules.token(msg.sender, m, tokens[i].token);
            if (tokens[i].token == address(0) || t.set) revert InvalidConfig();
            (t.maxPerOp, t.budget, t.set) = (tokens[i].maxPerOp, tokens[i].budget, true);
            t.domainSeparator = tokens[i].domainSeparator;
        }
        // The id limits of the eleven-word form, before the payee lists, which
        // may name an id by its `idAsset` (#514)
        _installIds(m, data[32:]);
        // The payee lists of the eight- and ten-word forms
        _installPayees(m, data[32:]);
        // The paymasters of the twenty-three-word form, once the limits and
        // lists of the tokens they bill are written
        _installPaymasters(m, data[32:]);
        // x402 pays the seller the server names: a token without a payee list
        // would pay whoever the agent's server picks. Its sellers are listed (#514)
        for (uint256 i; i < tokens.length; i++) {
            if (tokens[i].domainSeparator != 0 && !PolicyRules.token(msg.sender, m, tokens[i].token).payeesOnly) {
                revert InvalidConfig();
            }
        }
        // The period and venues of the ten-word form; no period otherwise
        c.period = _installTrading(m, data[32:], targets);
        // The native token's ERC-20 face of the fourteen-word form, one of the tokens above
        c.nativeFace = _installFace(m, data[32:]);
        // The totals of the twenty-one-word form, once the limits they bound and the period are written
        c.hasTotal = _installTotals(c, m, data[32:], before);
        // The gas price ceiling of the twenty-two-word form; none before it.
        // Written whatever it is: the id's `Config` may hold an earlier installation's
        c.maxFeePerGas = _installGas(data[32:]);
        // A token with a limit is callable through the four metered
        // functions only (`_chargeToken`). Any other entry on it would pass
        // neither its caps nor its payee list, so the limit the owner wrote
        // down would not be one. And a metered function is allowed on a token
        // with a limit only: on any other target validation refuses it every
        // time, a mandate that cannot do what it lists. Either is refused whole.
        // The same for an ERC-6909 contract with id limits and its three
        // metered functions. Any other entry on it is refused, `setOperator`
        // among them: an operator may move every id, which no limit bounds.
        for (uint256 i; i < targets.length; i++) {
            bool limited = PolicyRules.token(msg.sender, m, targets[i]).set;
            bool ids = PolicyRules.hasIds(m, targets[i]);
            if (limited != _isMetered(selectors[i]) || ids != PolicyRules.isIdMetered(selectors[i])) revert InvalidConfig();
            // Told to validation in the entry (`Allowed.unlimited`)
            if (!limited && !ids) {
                PolicyStorage.store().allowed[PolicyRules.allowedKey(m, targets[i], selectors[i])][msg.sender].unlimited = true;
            }
            // An ERC-777 operator grant stands until `revokeOperator`, which
            // this policy does not pair with it: no mandate lists it
            if (selectors[i] == AUTHORIZE_OPERATOR) revert InvalidConfig();
            // `transfer` and `transferFrom` name their recipient: on a token
            // without a payee list the agent would pick who is paid. No
            // mandate says "pay anyone" (#514): a token is paid to a list, or
            // to nobody, with neither of the two on its allow-list. Its
            // `approve` may stay: the agent withdraws an allowance in the
            // operation that gives it
            if (
                (selectors[i] == ERC20_TRANSFER || selectors[i] == ERC20_TRANSFER_FROM)
                    && !PolicyRules.token(msg.sender, m, targets[i]).payeesOnly
            ) revert InvalidConfig();
            // The same for ids: ERC-6909's `transfer` and `transferFrom` on a
            // contract name the receiver of each id it limits, so each of its
            // ids is paid to a list
            if (selectors[i] == ERC6909_TRANSFER || selectors[i] == ERC6909_TRANSFER_FROM) {
                _idsListed(m, targets[i], data[32:]);
            }
        }
        // The counters from the predecessor's, once the limits they are cut to are written
        if (before.policy != address(0)) _carryOver(c, m, before, tokens, data[32:]);
        // Count the permission; the install was recorded with its limits
        PolicyStorage.store().usedIds[msg.sender]++;
    }

    /// @dev The kind an allow-list entry gets: the role of the shape judge the
    /// mandate pinned for its selector, or a plain call. A Safe transaction
    /// or a batch without its judge is refused: allowed as a plain call, a
    /// Safe transaction would run whatever the agent puts in it.
    /// @param m The mandate key.
    /// @param selector The entry's selector.
    /// @return The kind: 1, `SHAPE_WALLET` or `SHAPE_BATCH`.
    function _kindOf(bytes32 m, bytes4 selector) internal view returns (uint8) {
        ShapePin storage pin = PolicyStorage.store().shapes[keccak256(abi.encode(m, selector))][msg.sender];
        if (pin.judge != address(0)) return pin.role;
        if (selector == SAFE_EXEC_TRANSACTION || selector == MULTI_SEND) revert InvalidConfig();
        return 1;
    }

    /// @dev The shape judges of the twelve-word form. Each judge once, with
    /// code, and with the code the owner pinned; each selector it names gets
    /// it, once per mandate, with its role. A judge named twice is refused
    /// whatever it answers the second time (#819): `pause` finds a judge's
    /// pins by the one record of its selectors, and a second answer with
    /// other selectors would leave the first ones out of a pause.
    /// @param m The mandate key.
    /// @param params The mandate's parameters, after the permission id.
    function _installShapes(bytes32 m, bytes calldata params) internal {
        if (uint256(bytes32(params[0:32])) < HEAD_WITH_SHAPES) return;
        // The twelfth word: the offset of `ShapeJudge[]`, a dynamic array of
        // static tuples. Decoded on its own, as the eleventh is
        uint256 offset = uint256(bytes32(params[352:384]));
        if (offset > params.length || params.length - offset < 32) revert InvalidConfig();
        uint256 count = uint256(bytes32(params[offset:offset + 32]));
        // the twelve-word form exists to carry a judge: without one, use
        // another; in the longer forms the list may be empty
        if ((count == 0 && uint256(bytes32(params[0:32])) == HEAD_WITH_SHAPES) || count > (params.length - offset - 32) / 64) {
            revert InvalidConfig();
        }
        for (uint256 i; i < count; i++) {
            // One `ShapeJudge`: two words, the address a whole word
            uint256 judgeWord = uint256(bytes32(params[offset + 32 + 64 * i:offset + 64 + 64 * i]));
            bytes32 codeHash = bytes32(params[offset + 64 + 64 * i:offset + 96 + 64 * i]);
            address judge = address(uint160(judgeWord));
            if (judgeWord >> 160 != 0 || judge.code.length == 0 || judge.codehash != codeHash) revert InvalidConfig();
            // nor a delegation designator (EIP-7702): its holder can point it at
            // other code at any time, and validation reads the judge without
            // checking its code again (#285)
            if (_isDelegation(judge)) revert InvalidConfig();
            // a judge that is the account or this policy would close the account's own paths
            if (judge == msg.sender || judge == address(this)) revert InvalidConfig();
            // each judge once: its record of selectors is written below, and is never zero
            if (PolicyStorage.store().judgeSelectors[keccak256(abi.encode(m, judge))][msg.sender] != bytes32(0)) {
                revert InvalidConfig();
            }
            (bytes4[] memory selectors, uint8[] memory roles) = IShapeJudge(judge).shapes();
            // eight at most: they are recorded in one word for `pause`
            if (selectors.length == 0 || selectors.length > 8 || selectors.length != roles.length) revert InvalidConfig();
            bytes32 packed;
            for (uint256 j; j < selectors.length; j++) {
                if (roles[j] != SHAPE_WALLET && roles[j] != SHAPE_BATCH) revert InvalidConfig();
                // never a selector the policy meters or answers itself
                if (_policyOwns(selectors[j])) revert InvalidConfig();
                packed |= bytes32(selectors[j]) >> (32 * j);
                ShapePin storage pin = PolicyStorage.store().shapes[keccak256(abi.encode(m, selectors[j]))][msg.sender];
                // one judge per selector: a second judge, or the same twice, is refused
                if (pin.judge != address(0)) revert InvalidConfig();
                (pin.judge, pin.role) = (judge, roles[j]);
            }
            PolicyStorage.store().judgeSelectors[keccak256(abi.encode(m, judge))][msg.sender] = packed;
        }
    }

    /// @dev The selectors the policy gives a meaning of its own: no data, the
    /// token functions it meters, and its own entry points. A judge never
    /// takes one of them over.
    /// @param s The selector.
    /// @return True if the policy owns it.
    function _policyOwns(bytes4 s) internal pure returns (bool) {
        return s == bytes4(0) || s == ERC20_TRANSFER || s == ERC20_TRANSFER_FROM || s == ERC20_APPROVE
            || s == ERC20_INCREASE_ALLOWANCE || s == ERC6909_TRANSFER || s == ERC6909_TRANSFER_FROM
            || s == ERC6909_APPROVE || s == AUTHORIZE_OPERATOR || s == X402_AUTHORIZE || s == X402_RECLAIM
            || s == ORDER_REGISTER || s == VENUE_RECLAIM;
    }

    /// @dev The native token's ERC-20 face of the fourteen-word form: a
    /// token with a limit in this mandate, of at most 18 decimals. Naming one
    /// only adds a limit: its movements count against the native limits too.
    /// @param m The mandate key.
    /// @param params The mandate's parameters, after the permission id.
    /// @return True if the mandate names one.
    function _installFace(bytes32 m, bytes calldata params) internal returns (bool) {
        uint256 head = uint256(bytes32(params[0:32]));
        if (head < HEAD_WITH_FACE) return false;
        uint256 tokenWord = uint256(bytes32(params[384:416]));
        uint256 decimals = uint256(bytes32(params[416:448]));
        // the eighteen-word form and the longer ones may name none: both words zero
        if (head >= HEAD_WITH_CARRY && tokenWord == 0 && decimals == 0) return false;
        address token = address(uint160(tokenWord));
        if (tokenWord >> 160 != 0 || token == address(0) || decimals > 18) revert InvalidConfig();
        if (!PolicyRules.token(msg.sender, m, token).set) revert InvalidConfig();
        PolicyStorage.store().nativeFaces[m][msg.sender] = NativeFacePin(token, uint8(18 - decimals));
        return true;
    }

    /// @dev The id limits of the eleven-word form: one per `(token, id)`, on
    /// a contract that is not itself a token with a limit.
    /// @param m The mandate key.
    /// @param params The mandate's parameters, after the permission id.
    function _installIds(bytes32 m, bytes calldata params) internal {
        uint256 head = uint256(bytes32(params[0:32]));
        if (head < HEAD_WITH_IDS) return;
        // The eleventh word: the offset of `IdCap[]`, a dynamic array of static
        // tuples. Decoded on its own: eleven types at once do not fit the stack.
        uint256 offset = uint256(bytes32(params[320:352]));
        if (offset > params.length || params.length - offset < 32) revert InvalidConfig();
        uint256 count = uint256(bytes32(params[offset:offset + 32]));
        // the eleven-word form exists to carry a limit: without one, use
        // another; in the twelve-word form the list may be empty
        if ((count == 0 && head == HEAD_WITH_IDS) || count > (params.length - offset - 32) / 128) revert InvalidConfig();
        for (uint256 i; i < count; i++) {
            // One `IdCap`: four words, each within its type's width
            bytes calldata cap = params[offset + 32 + 128 * i:offset + 160 + 128 * i];
            uint256 token = uint256(bytes32(cap[0:32]));
            uint256 maxPerOp = uint256(bytes32(cap[64:96]));
            uint256 budget = uint256(bytes32(cap[96:128]));
            if (token == 0 || token >> 160 != 0 || (maxPerOp | budget) >> 128 != 0) revert InvalidConfig();
            TokenState storage t = PolicyRules.token(msg.sender, m, PolicyRules.idAsset(address(uint160(token)), uint256(bytes32(cap[32:64]))));
            if (t.set || PolicyRules.token(msg.sender, m, address(uint160(token))).set) revert InvalidConfig();
            (t.maxPerOp, t.budget, t.set) = (uint128(maxPerOp), uint128(budget), true);
            PolicyStorage.store().idContracts[keccak256(abi.encode(m, address(uint160(token))))][msg.sender] = true;
        }
    }

    /// @dev Each id the mandate limits on `token` has a payee list (#514):
    /// refused otherwise. Called for a contract whose `transfer` or
    /// `transferFrom` the allow-list names, so the forms with ids only.
    /// @param m The mandate key.
    /// @param token The ERC-6909 contract.
    /// @param params The mandate's parameters, after the permission id: the
    /// eleventh word is the offset of `IdCap[]`, four words a limit, as
    /// `_installIds` read and checked it.
    function _idsListed(bytes32 m, address token, bytes calldata params) internal view {
        uint256 pos = uint256(bytes32(params[320:352]));
        uint256 end = pos + 32 + 128 * uint256(bytes32(params[pos:pos + 32]));
        for (pos += 32; pos < end; pos += 128) {
            if (address(uint160(uint256(bytes32(params[pos:pos + 32])))) != token) continue;
            if (!PolicyRules.token(
                    msg.sender, m, PolicyRules.idAsset(token, uint256(bytes32(params[pos + 32:pos + 64])))
                )
                .payeesOnly) {
                revert InvalidConfig();
            }
        }
    }

    /// @dev Whether a selector is one of the four ERC-20 functions
    /// `_chargeToken` meters.
    /// @param selector The selector.
    /// @return True for `transfer`, `approve`, `increaseAllowance` and `transferFrom`.
    function _isMetered(bytes4 selector) internal pure returns (bool) {
        return selector == ERC20_TRANSFER || selector == ERC20_APPROVE || selector == ERC20_INCREASE_ALLOWANCE
            || selector == ERC20_TRANSFER_FROM;
    }

    /// @dev The optional eighth parameter. Each entry needs a capped token
    /// that has no list yet, and at least one payee; no zero address, no
    /// payee twice. A list may be an id's, its token named by the id's
    /// `idAsset` (#514). Called by `onInstall` after the token and id limits
    /// are written.
    /// @param m The mandate key.
    /// @param params The install data after the permission id.
    function _installPayees(bytes32 m, bytes calldata params) internal {
        // The first word tells the form
        if (params.length < 32) revert InvalidConfig();
        uint256 head = uint256(bytes32(params[0:32]));
        // Seven words: no lists
        if (head == HEAD_WITHOUT_PAYEES) return;
        AgentPolicy.TokenPayees[] memory lists;
        if (head == HEAD_WITH_PAYEES) {
            (,,,,,,, lists) =
                abi.decode(params, (address[], bytes4[], uint128, uint128, uint48, AgentPolicy.TokenCap[], uint48, AgentPolicy.TokenPayees[]));
            // the eight-word form exists to carry a list: without one, use the other
            if (lists.length == 0) revert InvalidConfig();
        } else if (head >= HEAD_WITH_TRADING) {
            // the longer forms' first ten words are the ten-word form's
            (,,,,,,, lists,,) = abi.decode(
                params,
                (address[], bytes4[], uint128, uint128, uint48, AgentPolicy.TokenCap[], uint48, AgentPolicy.TokenPayees[], uint32, AgentPolicy.Venue[])
            );
        } else {
            revert InvalidConfig();
        }
        // Each list: a capped token without a list yet, then its payees, each once and none zero
        for (uint256 i; i < lists.length; i++) {
            TokenState storage t = PolicyRules.token(msg.sender, m, lists[i].token);
            address[] memory payees = lists[i].payees;
            if (!t.set || t.payeesOnly || payees.length == 0) revert InvalidConfig();
            t.payeesOnly = true;
            for (uint256 j; j < payees.length; j++) {
                bytes32 key = PolicyRules.payeeKey(m, lists[i].token, payees[j]);
                if (payees[j] == address(0) || PolicyStorage.store().payees[key][msg.sender]) revert InvalidConfig();
                PolicyStorage.store().payees[key][msg.sender] = true;
            }
        }
    }

    /// @dev The period and venues of the ten-, eleven-, twelve- and
    /// fourteen-word forms (words nine and ten). A venue's decoder must
    /// be the code the owner pinned, once per mandate; the venue's own
    /// contract (CoW's settlement, with `setPreSignature` on it) may not be
    /// among the mandate's targets: only orders the decoder judged reach it.
    /// Nor may the decoder, or the venue's spender (CoW's vault relayer),
    /// which holds the owner's allowance of the sold tokens. The venue and
    /// the spender are asked of the decoder whose code was just pinned, once:
    /// they are kept with the mandate, and validation uses what is kept
    /// (`VenueAt`, #817).
    /// @param m The mandate key.
    /// @param params The install data after the permission id.
    /// @param targets The mandate's targets, already allow-listed.
    /// @return period_ The budgets' window in seconds; 0 for the shorter forms.
    function _installTrading(bytes32 m, bytes calldata params, address[] memory targets)
        internal
        returns (uint32 period_)
    {
        // Only the ten- and eleven-word forms carry a period and venues
        uint256 head = uint256(bytes32(params[0:32]));
        if (head < HEAD_WITH_TRADING) return 0;
        AgentPolicy.Venue[] memory venues;
        (,,,,,,,, period_, venues) = abi.decode(
            params, (address[], bytes4[], uint128, uint128, uint48, AgentPolicy.TokenCap[], uint48, AgentPolicy.TokenPayees[], uint32, AgentPolicy.Venue[])
        );
        // The ten-word form carries a period, with venues or without. A mandate
        // with venues needs one: an order's charge is never given back, so the
        // period is what returns an unfilled order's part of the budget.
        // The eleven- and twelve-word forms may have neither: they are there for
        // the id limits and the shape judges.
        if (period_ == 0 && (head == HEAD_WITH_TRADING || venues.length != 0)) revert InvalidConfig();
        // the account's EntryPoint, as install read it for the targets (onInstall refused an account without one)
        address entryPoint = venues.length == 0 ? address(0) : _entryPointOf(msg.sender);
        for (uint256 i; i < venues.length; i++) {
            // Each decoder once, with a config, and with the code the owner pinned
            address decoder = venues[i].decoder;
            VenuePin storage v = PolicyRules.venue(msg.sender, m, decoder);
            if (
                v.codeHash != bytes32(0) || venues[i].configHash == bytes32(0) || decoder.code.length == 0
                    || decoder.codehash != venues[i].codeHash
            ) revert InvalidConfig();
            (v.codeHash, v.configHash) = (venues[i].codeHash, venues[i].configHash);
            // The venue's own contract and its spender, as the pinned code names them
            address place = IVenueDecoder(decoder).venue();
            address spender = IVenueDecoder(decoder).spender();
            // this mandate's own targets were judged before the venue was known
            for (uint256 j; j < targets.length; j++) {
                if (targets[j] == place || targets[j] == decoder || targets[j] == spender) {
                    revert ForbiddenTarget(targets[j], bytes4(0));
                }
            }
            // a venue that is the account or this policy would close the account's own paths
            // nor the account's EntryPoint, which is never a target either:
            // its deposit's `withdrawTo` would be a decoder's call (#282)
            if (
                place == msg.sender || place == address(this) || decoder == address(this) || spender == msg.sender
                    || spender == address(this) || place == entryPoint || spender == entryPoint
            ) revert InvalidConfig();
            // nor a validator the account has installed: a decoder's word would
            // name its functions, as the allow-list may not (`_isValidatorOf`)
            if (_isValidatorOf(msg.sender, place) || _isValidatorOf(msg.sender, spender)) revert InvalidConfig();
            // Kept as judged here: a registration, the call after it and a
            // reclaim go by these, whatever the decoder answers later (#817)
            VenueAt storage kept = PolicyRules.venueAt(msg.sender, m, decoder);
            (kept.venue, kept.spender) = (place, spender);
            // Out of the agent's reach under every mandate of the account, for good
            PolicyStorage.store().venuePlaces[place][msg.sender] = true;
            PolicyStorage.store().venuePlaces[decoder][msg.sender] = true;
            PolicyStorage.store().venuePlaces[spender][msg.sender] = true;
        }
    }

    /// @dev The predecessor of the eighteen-word form (#287): its policy, with
    /// code and the code the owner pinned, and its native counters, which
    /// `spentBefore` gives only for an installation that has ended and is the
    /// id's last. Any other answer refuses the install: the owner asked for
    /// the carry, and starting from zero instead would refill the budgets.
    /// One exception is not a refusal: under another budget period nothing
    /// is carried and the counts start from zero (`_carryOver`), since a count
    /// is of a window. The phone's review says so, and cannot refuse it, since
    /// it does not read the predecessor's period: a refusal here would put on
    /// its screen a mandate that does not install. In the twenty-one-word
    /// form the predecessor may be none, and its native total is asked for
    /// too (#470). Its guardian is asked for in every form that names one
    /// (#846).
    /// @param params The mandate's parameters, after the permission id.
    /// @return before The predecessor; a zero `policy` for the other forms.
    function _predecessor(bytes calldata params) internal view returns (Carried memory before) {
        uint256 head = uint256(bytes32(params[0:32]));
        if (head < HEAD_WITH_CARRY) return before;
        uint256 policyWord = uint256(bytes32(params[448:480]));
        uint256 epochWord = uint256(bytes32(params[544:576]));
        // the twenty-one-word form and the longer ones may name none: its four words zero
        if (
            head >= HEAD_WITH_TOTALS && policyWord == 0 && epochWord == 0 && bytes32(params[480:512]) == 0
                && bytes32(params[512:544]) == 0
        ) return before;
        address policy = address(uint160(policyWord));
        if (
            policyWord >> 160 != 0 || epochWord >> 32 != 0 || policy.code.length == 0
                || policy.codehash != bytes32(params[480:512])
        ) revert InvalidConfig();
        before.policy = policy;
        before.id = bytes32(params[512:544]);
        before.epoch = uint32(epochWord);
        // `spentBefore`'s five words, as `Carried` holds them after the first three
        bytes memory answer = _ask(policy, abi.encodeCall(IAgentPolicy.spentBefore, (msg.sender, before.id, before.epoch)), 160);
        (uint32 period_, uint128 spent, uint48 seen, address face, uint8 shift) =
            abi.decode(answer, (uint32, uint128, uint48, address, uint8));
        before.period = period_;
        before.spent = spent;
        before.seen = seen;
        before.face = face;
        before.shift = shift;
        // its guardian (#846)
        before.guardian = _guardianBefore(policy, before.id, before.epoch);
        // and, for a new mandate that may have a total, what it charged to its native total (#470)
        if (head >= HEAD_WITH_TOTALS) {
            before.totalSpent =
                _askTotal(policy, abi.encodeCall(IAgentPolicy.totalSpentBefore, (msg.sender, before.id, before.epoch)));
        }
    }

    /// @dev Starts the new installation's counters from the predecessor's
    /// (#287). Only under the same period, since a count is of a window; the
    /// native count only with the same native face too, since it holds the
    /// face's charges. Each count is cut to the new budget: a count above it
    /// refuses as a full one does, and `spent` stays within `budget`. The
    /// predecessor can only answer numbers, and no number refuses less than a
    /// fresh start, so nothing the same mandate installed plainly would refuse
    /// passes for its answer. Registered authorizations and orders are not
    /// carried; what they charged is in the counts.
    /// @param c The id's `Config`, its limits and period written.
    /// @param m The new mandate key.
    /// @param before The predecessor and its native counters.
    /// @param tokens The new mandate's token limits.
    /// @param params The mandate's parameters, after the permission id: its id limits, which install checked.
    function _carryOver(
        Config storage c,
        bytes32 m,
        Carried memory before,
        AgentPolicy.TokenCap[] memory tokens,
        bytes calldata params
    ) internal {
        if (before.period != c.period) return;
        NativeFacePin memory face = PolicyStorage.store().nativeFaces[m][msg.sender];
        if (before.face == face.token && before.shift == face.shift) {
            // A window no operation can reach under this period would refuse
            // every operation for good: `_enterPeriod` takes no earlier index,
            // and none whose last second, `seen * period - 1`, passes 48 bits
            // (#301). One that is reachable but far ahead refuses until then;
            // the contract cannot tell it from the clock at install (enable
            // mode runs in validation), and the phone's check of the
            // predecessor's code hash is what keeps it out (#304).
            if (uint256(before.seen) * c.period > type(uint48).max) revert InvalidConfig();
            // Nor one that starts at or after the mandate's last second:
            // `_enterPeriod` cuts each window to `validUntil`, and an empty one
            // is refused, so no operation could ever pass (the review of #307)
            if (before.seen != 0 && uint256(before.seen - 1) * c.period >= c.validUntil) revert InvalidConfig();
            c.spent = before.spent < c.budget ? before.spent : c.budget;
            c.periodSeen = before.seen;
        }
        for (uint256 i; i < tokens.length; i++) {
            _carryToken(m, before, tokens[i].token);
        }
        _carryIds(m, before, params);
    }

    /// @dev The id limits' counts from the predecessor (#287).
    /// @param m The new mandate key.
    /// @param before The predecessor.
    /// @param params The mandate's parameters, after the permission id; the
    /// eleventh word is the offset of `IdCap[]`, four words a limit, as
    /// `_installIds` read and checked it.
    function _carryIds(bytes32 m, Carried memory before, bytes calldata params) internal {
        uint256 pos = uint256(bytes32(params[320:352]));
        uint256 end = pos + 32 + 128 * uint256(bytes32(params[pos:pos + 32]));
        for (pos += 32; pos < end; pos += 128) {
            address token = address(uint160(uint256(bytes32(params[pos:pos + 32]))));
            _carryToken(m, before, PolicyRules.idAsset(token, uint256(bytes32(params[pos + 32:pos + 64]))));
        }
    }

    /// @dev One token's or id's count from the predecessor (#287), cut to the
    /// new budget, with the window it counts for.
    /// @param m The new mandate key.
    /// @param before The predecessor.
    /// @param token The token, or an id's `idAsset`; it has a limit in the new mandate.
    function _carryToken(bytes32 m, Carried memory before, address token) internal {
        (uint128 spent, uint48 seen) = abi.decode(
            _ask(before.policy, abi.encodeCall(IAgentPolicy.tokenSpentBefore, (msg.sender, before.id, before.epoch, token)), 64),
            (uint128, uint48)
        );
        TokenState storage t = PolicyRules.token(msg.sender, m, token);
        t.spent = spent < t.budget ? spent : t.budget;
        t.seen = seen;
    }

    /// @dev The totals of the twenty-one-word form (#470): the most the
    /// mandate may move over its whole life, across its periods, for the
    /// native budget, a token or an id, beside its budgets per period. Only
    /// with a period: without one a budget is a total already. At least one
    /// total. Each not below its budget, so that a budget and a total each
    /// keep one meaning: a smaller budget is the way to say less. A token's
    /// or an id's for one with a limit, once. Each starts from what the
    /// predecessor charged to its own total, where it kept one, cut to the
    /// new total; from zero otherwise. A total is of the mandate's life and
    /// not of a window, so it is carried under another period too, unlike
    /// the counts per period (`_carryOver`).
    /// @param c The id's `Config`, its limits and period written.
    /// @param m The mandate key.
    /// @param params The mandate's parameters, after the permission id.
    /// @param before The predecessor, with what it charged to its native total.
    /// @return True if the native budget has a total.
    function _installTotals(Config storage c, bytes32 m, bytes calldata params, Carried memory before)
        internal
        returns (bool)
    {
        uint256 head = uint256(bytes32(params[0:32]));
        if (head < HEAD_WITH_TOTALS) return false;
        // The eighteen words before are read by the rest of the install; here they are passed over
        (, uint128 native, AgentPolicy.TokenTotal[] memory tokens, AgentPolicy.IdTotal[] memory ids) =
            abi.decode(params, (bytes32[18], uint128, AgentPolicy.TokenTotal[], AgentPolicy.IdTotal[]));
        // the twenty-one-word form exists to carry a total; in the longer forms there may be none
        if (native == 0 && tokens.length == 0 && ids.length == 0) {
            if (head == HEAD_WITH_TOTALS) revert InvalidConfig();
            return false;
        }
        if (c.period == 0) revert InvalidConfig();
        for (uint256 i; i < tokens.length; i++) {
            _installTotal(m, tokens[i].token, tokens[i].total, before);
        }
        for (uint256 i; i < ids.length; i++) {
            _installTotal(m, PolicyRules.idAsset(ids[i].token, ids[i].id), ids[i].total, before);
        }
        // 0: the native budget has no total
        if (native == 0) return false;
        if (native < c.budget) revert InvalidConfig();
        c.total = native;
        // written whatever it is: the id's `Config` may hold an earlier installation's
        c.totalSpent = before.totalSpent < native ? uint128(before.totalSpent) : native;
        return true;
    }

    /// @dev The gas price ceiling of the twenty-two-word form (#514): the most
    /// an operation may offer per gas, its `maxFeePerGas`, not 0, within 64
    /// bits. Validation compares the operation's own `gasFees` with it: the
    /// block's base fee is no reading for validation (ERC-7562), so a fixed
    /// figure, raised by a rotation, is the bound.
    /// @param params The mandate's parameters, after the permission id.
    /// @return The ceiling; 0 for none, in the shorter forms.
    function _installGas(bytes calldata params) internal pure returns (uint64) {
        if (uint256(bytes32(params[0:32])) < HEAD_WITH_GAS) return 0;
        uint256 fee = uint256(bytes32(params[672:704]));
        if (fee == 0 || fee > type(uint64).max) revert InvalidConfig();
        return uint64(fee);
    }

    /// @dev The paymasters of the twenty-three-word form (#514): one to four,
    /// each named once, none the zero address, the account or this policy.
    /// For a sponsor, with no token and no price, nothing is charged. One
    /// that bills a token names a token with a limit in this mandate and a
    /// price, the most of it per native coin of gas; where the token has a
    /// payee list the paymaster is on it, since the bill is a payment to it.
    /// A token paid to nobody may be billed by the paymaster the owner
    /// names, as a venue the owner names may charge it.
    /// @param m The mandate key.
    /// @param params The mandate's parameters, after the permission id.
    function _installPaymasters(bytes32 m, bytes calldata params) internal {
        if (uint256(bytes32(params[0:32])) < HEAD_WITH_PAYMASTERS) return;
        // The twenty-third word: the offset of `GasPaymaster[]`, three words each
        uint256 offset = uint256(bytes32(params[704:736]));
        if (offset > params.length || params.length - offset < 32) revert InvalidConfig();
        uint256 count = uint256(bytes32(params[offset:offset + 32]));
        if (count == 0 || count > MAX_PAYMASTERS || count > (params.length - offset - 32) / 96) revert InvalidConfig();
        for (uint256 i; i < count; i++) {
            _installPaymaster(m, params[offset + 32 + 96 * i:offset + 128 + 96 * i]);
        }
    }

    /// @dev One `GasPaymaster` of the twenty-three-word form, its three words.
    /// @param m The mandate key.
    /// @param entry `(paymaster, token, price)`, each a word.
    function _installPaymaster(bytes32 m, bytes calldata entry) internal {
        uint256 price = uint256(bytes32(entry[64:96]));
        address paymaster = address(uint160(uint256(bytes32(entry[0:32]))));
        address token = address(uint160(uint256(bytes32(entry[32:64]))));
        if (
            (uint256(bytes32(entry[0:32])) | uint256(bytes32(entry[32:64]))) >> 160 != 0 || price > type(uint88).max
                || paymaster == address(0) || paymaster == msg.sender || paymaster == address(this)
                || (token == address(0)) != (price == 0)
        ) revert InvalidConfig();
        if (token != address(0)) {
            TokenState storage t = PolicyRules.token(msg.sender, m, token);
            // the bill is a payment to the paymaster: on the token's list where it has one
            if (
                !t.set
                    || (t.payeesOnly
                        && !PolicyStorage.store().payees[PolicyRules.payeeKey(m, token, paymaster)][msg.sender])
            ) {
                revert InvalidConfig();
            }
        }
        PaymasterPin storage pin = PolicyStorage.store().paymasters[keccak256(abi.encode(m, paymaster))][msg.sender];
        if (pin.named) revert InvalidConfig();
        (pin.token, pin.price, pin.named) = (token, uint88(price), true);
    }

    /// @dev One token's or id's total (#470), and its count from the
    /// predecessor's.
    /// @param m The mandate key.
    /// @param token The token, or an id's `idAsset`.
    /// @param total The total.
    /// @param before The predecessor; a zero `policy` for none.
    function _installTotal(bytes32 m, address token, uint128 total, Carried memory before) internal {
        TokenState storage t = PolicyRules.token(msg.sender, m, token);
        // a token or id with a limit, once, and a total of at least its budget
        if (!t.set || t.hasTotal || total == 0 || total < t.budget) revert InvalidConfig();
        t.hasTotal = true;
        TotalState storage w = PolicyRules.total(msg.sender, m, token);
        w.total = total;
        if (before.policy == address(0)) return;
        uint256 carried = _askTotal(
            before.policy, abi.encodeCall(IAgentPolicy.tokenTotalSpentBefore, (msg.sender, before.id, before.epoch, token))
        );
        w.totalSpent = carried < total ? uint128(carried) : total;
    }

    /// @dev Asks a predecessor a question it may not know, whose answer is
    /// one word (#846). An `AgentPolicy` from before the question has no such
    /// view and refuses without a word: that is no answer, and 0 here. Any
    /// other refusal, and an answer that is not one word, refuses the
    /// install, as `_ask` does: a policy that has the view and says no is not
    /// one without it.
    ///
    /// "No answer" must not be something an operation's gas can make: whoever
    /// prepares the operation chooses its gas, and these questions are about
    /// the brakes on the agent. Validation may not read the gas left
    /// (ERC-7562), so the order holds it. A question that fails for want of
    /// gas had all but a sixty-fourth of what this call had left, so under a
    /// sixty-third of what the question takes is left here; and an
    /// `AgentPolicy`, which answers through one call into its views, gives
    /// back under a sixty-fourth of what it was given. Together that is a few
    /// hundred gas for a view of this code, and under 3,200 for any that
    /// fits in `CARRY_GAS`. Each such question is therefore asked before the
    /// mandate's allow-list is written, whose first entry is never zero and
    /// goes to a slot never written before, 20,000 gas: after a question
    /// starved of gas the install cannot end.
    /// @param policy The predecessor.
    /// @param question The call.
    /// @return word The answer; 0 for none.
    function _askWord(address policy, bytes memory question) internal view returns (uint256 word) {
        (bool ok, bytes memory answer) = policy.staticcall{gas: CARRY_GAS}(question);
        if (!ok && answer.length == 0) return 0;
        if (!ok || answer.length != 32) revert InvalidConfig();
        return uint256(bytes32(answer));
    }

    /// @dev The guardian of the ended installation a mandate continues (#846).
    /// This policy's own record where the predecessor is this policy; another
    /// instance is asked `guardianBefore`, as it is asked for the counts. One
    /// from before #846 has none to give (`_askWord`), and the owner's tools
    /// carry its guardian by the owner's word (#838). An answer that is no
    /// address refuses the install.
    /// @param policy The predecessor.
    /// @param id Its permission id.
    /// @param epoch Its installation.
    /// @return The guardian; zero for none.
    function _guardianBefore(address policy, bytes32 id, uint32 epoch) internal view returns (address) {
        if (policy == address(this)) {
            return PolicyStorage.store().guardians[keccak256(abi.encode(PolicyRules.mandate(id, epoch)))][msg.sender];
        }
        uint256 word = _askWord(policy, abi.encodeCall(IAgentPolicy.guardianBefore, (msg.sender, id, epoch)));
        if (word >> 160 != 0) revert InvalidConfig();
        return address(uint160(word));
    }

    /// @dev Who had paused a module under the predecessor (#846): the
    /// owner's bit, the guardian's, or both. Read and asked as the guardian
    /// is (`_guardianBefore`): this policy's own record, or another
    /// instance's `pausedBefore`, and none from one before #846. An answer
    /// that is more than the two bits refuses the install.
    /// @param before The predecessor.
    /// @param module The shape judge or venue decoder.
    /// @return flags The bits; 0 for none.
    function _pausedBefore(Carried memory before, address module) internal view returns (uint8 flags) {
        if (before.policy == address(this)) {
            bytes32 was = keccak256(abi.encode(PolicyRules.mandate(before.id, before.epoch), module));
            return PolicyStorage.store().modulePaused[was][msg.sender];
        }
        uint256 word = _askWord(
            before.policy, abi.encodeCall(IAgentPolicy.pausedBefore, (msg.sender, before.id, before.epoch, module))
        );
        if (word > (PAUSED_BY_OWNER | PAUSED_BY_GUARDIAN)) revert InvalidConfig();
        return uint8(word);
    }

    /// @dev Starts the modules of the new mandate with the pauses they had
    /// under the predecessor (#846), so that a rotation lifts no pause: each
    /// shape judge and each venue decoder the mandate names, with the bits it
    /// had, the owner's and the guardian's, so that each may still lift what
    /// was theirs. A module the predecessor did not pin was never paused
    /// under it. Called once the judges are installed and before the
    /// allow-list is written (`_askWord`): a judge's pins are there to take
    /// the pause, and a venue's pause waits in its own slots for the venue,
    /// which `_installTrading` installs or refuses.
    /// @param id The permission id.
    /// @param m The mandate key.
    /// @param params The mandate's parameters, after the permission id.
    /// @param before The predecessor; a zero `policy` for none.
    function _carryPauses(bytes32 id, bytes32 m, bytes calldata params, Carried memory before) internal {
        // A predecessor comes with the eighteen-word form or a longer one,
        // which have both lists
        if (before.policy == address(0)) return;
        // The twelfth word: `ShapeJudge[]`, two words each, as `_installShapes` has just read them
        (uint256 first, uint256 count) = _list(params, 352, 64);
        for (uint256 i; i < count; i++) {
            _carryPause(id, m, before, address(uint160(uint256(bytes32(params[first + 64 * i:first + 32 + 64 * i])))), false);
        }
        // The tenth word: `Venue[]`, three words each, as `_installTrading` will decode them
        (first, count) = _list(params, 288, 96);
        for (uint256 i; i < count; i++) {
            _carryPause(id, m, before, address(uint160(uint256(bytes32(params[first + 96 * i:first + 32 + 96 * i])))), true);
        }
    }

    /// @dev Where a list of static tuples starts in the install data, and how
    /// many it holds.
    /// @param params The mandate's parameters, after the permission id.
    /// @param word Where the list's offset is in the head, in bytes.
    /// @param size A tuple's size in bytes.
    /// @return first Where the first tuple starts.
    /// @return count The number of tuples.
    function _list(bytes calldata params, uint256 word, uint256 size) internal pure returns (uint256 first, uint256 count) {
        uint256 offset = uint256(bytes32(params[word:word + 32]));
        if (offset > params.length || params.length - offset < 32) revert InvalidConfig();
        count = uint256(bytes32(params[offset:offset + 32]));
        if (count > (params.length - offset - 32) / size) revert InvalidConfig();
        first = offset + 32;
    }

    /// @dev Starts one module of the new mandate with the pause it had under
    /// the predecessor, written where `pause` writes it.
    /// @param id The permission id.
    /// @param m The mandate key.
    /// @param before The predecessor.
    /// @param module The shape judge or venue decoder.
    /// @param isVenue True for a venue decoder.
    function _carryPause(bytes32 id, bytes32 m, Carried memory before, address module, bool isVenue) internal {
        uint8 flags = _pausedBefore(before, module);
        if (flags == 0) return;
        if (isVenue) {
            // its orders' records name it by tag
            PolicyStorage.store().venueTagPaused[PolicyRules.venueTag(m, module)][msg.sender] = flags;
        } else {
            // the judge's pins, by the selectors just recorded for it
            bytes32 reads = PolicyStorage.store().judgeSelectors[keccak256(abi.encode(m, module))][msg.sender];
            for (uint256 k; k < 8; k++) {
                bytes4 selector = bytes4(reads << (32 * k));
                if (selector == bytes4(0)) break;
                PolicyStorage.store().shapes[keccak256(abi.encode(m, selector))][msg.sender].paused = flags;
            }
        }
        PolicyStorage.store().modulePaused[keccak256(abi.encode(m, module))][msg.sender] = flags;
        emit ModulePaused(msg.sender, id, module, true);
    }

    /// @dev Asks a predecessor what it charged to one of its totals (#470):
    /// `totalSpentBefore` or `tokenTotalSpentBefore`, two words. A
    /// predecessor that kept no total, or cannot answer, gives 0: an
    /// AgentPolicy from before the totals has neither view, and its
    /// successor's totals start from zero, as after a predecessor without
    /// one. Not a refusal, unlike `_ask`: no answer can refuse less than a
    /// fresh start, which is what this gives.
    /// @param policy The predecessor.
    /// @param question The call.
    /// @return What it charged to the total; 0 for none.
    function _askTotal(address policy, bytes memory question) internal view returns (uint256) {
        (bool ok, bytes memory answer) = policy.staticcall{gas: CARRY_GAS}(question);
        if (!ok || answer.length != 64) return 0;
        (uint256 total, uint256 totalSpent) = abi.decode(answer, (uint256, uint256));
        return total == 0 ? 0 : totalSpent;
    }

    /// @dev Asks a predecessor (#287): a STATICCALL within `CARRY_GAS`, and an
    /// answer of exactly `size` bytes. Anything else refuses the install.
    /// @param policy The predecessor.
    /// @param question The call.
    /// @param size The answer's length in bytes.
    /// @return answer The answer.
    function _ask(address policy, bytes memory question, uint256 size) internal view returns (bytes memory answer) {
        bool ok;
        (ok, answer) = policy.staticcall{gas: CARRY_GAS}(question);
        if (!ok || answer.length != size) revert InvalidConfig();
    }

    /// @dev True if `target`'s code begins with `0xef`: since EIP-3541 no
    /// contract can be deployed so, and an EIP-7702 delegation designator
    /// (`0xef0100` and an address) does: code its holder can replace.
    /// @param target The address.
    /// @return True if the code is a designator.
    function _isDelegation(address target) internal view returns (bool) {
        bytes1 first;
        assembly ("memory-safe") {
            let p := mload(0x40)
            extcodecopy(target, p, 0, 1)
            first := mload(p)
        }
        return first == 0xef;
    }

    /// @dev The account's EntryPoint, read from Kernel at install so that
    /// `withdrawTo` and friends on the account's deposit can never be
    /// allow-listed. Zero when the account does not answer (not a Kernel):
    /// the install is then refused, since the check could not be made.
    /// @param account The account.
    /// @return The EntryPoint's address; zero if the account does not answer.
    function _entryPointOf(address account) internal view returns (address) {
        (bool ok, bytes memory ret) = account.staticcall(abi.encodeWithSelector(IKernelEntryPoint.entrypoint.selector));
        if (!ok || ret.length < 32) return address(0);
        return abi.decode(ret, (address));
    }

    /// @dev Whether `target` is a validator the account has installed: its
    /// root validator, a recovery validator or any other, read from the
    /// account's `validationConfig` under the validator's id. A validator
    /// keys the account's key on `msg.sender`, so a call to it from the
    /// account, whatever the function, is the account's own business and no
    /// agent's. An account that does not answer the read reverts the
    /// install (`UnreadValidators`): a rule about the account's keys is not
    /// held on a guess, as `UnknownEntryPoint` does not guess the EntryPoint.
    /// @param account The account.
    /// @param target An allow-list target, or a venue's place or spender.
    /// @return True if the account holds a validation config for it.
    function _isValidatorOf(address account, address target) internal view returns (bool) {
        bytes21 vId = bytes21(abi.encodePacked(bytes1(0x01), target));
        (bool ok, bytes memory ret) =
            account.staticcall(abi.encodeWithSelector(IKernelEntryPoint.validationConfig.selector, vId));
        if (!ok || ret.length < 64) revert UnreadValidators();
        (, address hook) = abi.decode(ret, (uint32, address));
        return hook != address(0);
    }

    /// @notice Names the guardian of the permission's current mandate (#251,
    /// decision 2). The owner's step: the account calls it, in a root
    /// operation, usually in the one that installs the mandate. Zero names
    /// none. The guardian may pause a module of the mandate and lift the
    /// pause; it cannot widen anything. A new installation starts with no
    /// guardian and nothing paused, unless it names the installation it
    /// continues: then with that one's (#846, `onInstall`).
    /// @param id The permission id; its mandate must be installed.
    /// @param guardian The guardian, or zero.
    function setGuardian(bytes32 id, address guardian) external {
        Config storage c = PolicyStorage.store().configs[id][msg.sender];
        if (c.validUntil == 0) revert NotInitialized(msg.sender);
        PolicyStorage.store().guardians[keccak256(abi.encode(PolicyRules.mandate(id, c.epoch)))][msg.sender] = guardian;
        emit GuardianSet(msg.sender, id, guardian);
    }

    /// @notice Pauses one module of an account's mandate, or lifts the pause:
    /// a shape judge (every selector it reads under the mandate) or a venue
    /// decoder. While paused, validation refuses its calls and the rest of the
    /// mandate runs. The mandate's guardian, or the account itself (the
    /// owner), may do it. Outside validation: it reads the guardian and the
    /// selectors recorded for the judge at install, which validation never
    /// does. The judge itself is not called.
    /// @param account The account.
    /// @param id The permission id; its current mandate is the one paused.
    /// @param module The shape judge or venue decoder.
    /// @param paused True to pause, false to lift the pause.
    function pause(address account, bytes32 id, address module, bool paused) external {
        bytes32 m = PolicyRules.mandate(id, PolicyStorage.store().configs[id][account].epoch);
        // the owner's bit, or the guardian's
        uint8 bit = PAUSED_BY_OWNER;
        if (msg.sender != account) {
            if (msg.sender != PolicyStorage.store().guardians[keccak256(abi.encode(m))][account]) revert NotTheGuardian();
            bit = PAUSED_BY_GUARDIAN;
        }
        // A venue decoder of the mandate, or a shape judge it pinned: the
        // selectors recorded at install. The judge itself is not called, so a
        // judge cannot keep itself from being paused
        bytes32 reads = PolicyStorage.store().judgeSelectors[keccak256(abi.encode(m, module))][account];
        bool isVenue = PolicyRules.venue(account, m, module).codeHash != bytes32(0);
        if (reads == 0 && !isVenue) revert NotAModule();
        for (uint256 k; k < 8; k++) {
            bytes4 selector = bytes4(reads << (32 * k));
            if (selector == bytes4(0)) break;
            ShapePin storage pin = PolicyStorage.store().shapes[keccak256(abi.encode(m, selector))][account];
            if (pin.judge == module) pin.paused = _flags(pin.paused, bit, paused);
        }
        uint8 flags = _flags(PolicyStorage.store().modulePaused[keccak256(abi.encode(m, module))][account], bit, paused);
        PolicyStorage.store().modulePaused[keccak256(abi.encode(m, module))][account] = flags;
        // a venue's orders registered before the pause: their records name it by tag
        if (isVenue) PolicyStorage.store().venueTagPaused[PolicyRules.venueTag(m, module)][account] = flags;
        emit ModulePaused(account, id, module, paused);
    }

    /// @dev Who paused a module, after a pause or a lift: the owner's lift
    /// clears both bits, the guardian's its own only, so that the guardian
    /// never lifts what the owner paused.
    /// @param flags The bits before.
    /// @param bit The caller's bit.
    /// @param paused True for a pause, false for a lift.
    /// @return The bits after.
    function _flags(uint8 flags, uint8 bit, bool paused) internal pure returns (uint8) {
        if (paused) return flags | bit;
        return bit == PAUSED_BY_OWNER ? 0 : flags & ~bit;
    }
}
