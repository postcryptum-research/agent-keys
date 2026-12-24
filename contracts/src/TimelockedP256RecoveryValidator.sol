// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {P256} from "solady/utils/P256.sol";
import {IValidator} from "kernel/src/interfaces/IERC7579Modules.sol";
import {PackedUserOperation} from "kernel/src/interfaces/PackedUserOperation.sol";
import {
    SIG_VALIDATION_SUCCESS_UINT,
    SIG_VALIDATION_FAILED_UINT,
    MODULE_TYPE_VALIDATOR,
    ERC1271_INVALID
} from "kernel/src/types/Constants.sol";
import {ValidAfter, ValidUntil, ValidationId, packValidationData} from "kernel/src/types/Types.sol";
import {ValidatorLib} from "kernel/src/utils/ValidationTypeLib.sol";
import {P256Point} from "./P256Point.sol";

/// What this validator asks of the Kernel account it is installed on, and the
/// one call it lets the recovery key make there.
interface IKernelRoot {
    /// @dev Gets the validation id of the account's root.
    /// @return The id: for a validator, `0x01` and its address.
    function rootValidator() external view returns (ValidationId);
    /// @dev Makes a validation the account's root.
    /// @param rootValidator The validation id of the new root.
    /// @param hook The hook to install it with, if it is not installed.
    /// @param validatorData Its install data, if it is not installed.
    /// @param hookData The hook's install data, if it is not installed.
    function changeRootValidator(
        ValidationId rootValidator,
        address hook,
        bytes calldata validatorData,
        bytes calldata hookData
    ) external payable;
}

/// @title TimelockedP256RecoveryValidator - a cold recovery key that takes over after a delay
/// @notice A cold recovery key that can make itself the account's root, but
/// only after a delay the owner chose at install, and only after a start that
/// everybody can see. An owner who still has their key has that time to
/// remove or replace the recovery key.
/// @dev `P256RecoveryValidator` lets the recovery key take root at once; this
/// contract is the same key behind a delay (docs/RESILIENCE.md). The account
/// installs it as a validator and grants it the one selector
/// `changeRootValidator`. A recovery has three steps:
///
/// 1. `start`, a plain transaction from any wallet, with the recovery key's
///    signature. It records when the takeover may happen.
/// 2. After the delay and within `WINDOW`, one user operation signed by the
///    recovery key: `changeRootValidator` to this validator and nothing else.
/// 3. As root, the recovery key hands the account to the new owner key.
///
/// There is no call that cancels a start alone: it would leave a thief the key
/// and another try. The owner uninstalls this validator, or installs it again
/// with another key, and the start goes with the key.
///
/// The time is held by the EntryPoint: `validateUserOp` returns the range in
/// which the takeover is valid and reads no clock, as ERC-7562 asks of
/// validation. What it reads here is the account's own: storage at
/// keccak256(account ‖ slot) and the words after it.
///
/// It never vouches for an ERC-1271 signature, for the reason
/// `P256RecoveryValidator` gives, and not as root either.
contract TimelockedP256RecoveryValidator is IValidator {
    /// @dev The version of this contract's code (semantic versioning), raised with
    /// any change to its bytecode. A release tag names the versions it carries.
    string public constant VERSION = "0.1.0";

    /// @dev The shortest delay an install here may choose, fixed when this
    /// instance is deployed: one day, in which an owner can see a start that
    /// is not theirs and stop it, or ten minutes on an instance deployed for a
    /// test network, where a recovery is rehearsed. No install goes under it,
    /// whatever sends it (#588).
    uint48 public immutable MIN_DELAY;
    /// @dev The longest delay an install may choose. A delay given in
    /// milliseconds, or one no owner would live to see, is above it.
    uint48 public constant MAX_DELAY = 30 days;
    /// @dev How long after the delay a start can still be used. One that was
    /// forgotten does not stand as an instant takeover for ever.
    uint48 public constant WINDOW = 7 days;

    /// @dev Marks the digest of a start, so that a signature given for one can
    /// be nothing else, and no other signature of the key can be a start.
    bytes32 public constant START_TAG = keccak256("agent-keys.TimelockedP256RecoveryValidator.start");

    // What an account keeps here: three words, the account's alone
    struct Recovery {
        // The recovery key's x coordinate; zero marks an account without one
        bytes32 x;
        // The recovery key's y coordinate
        bytes32 y;
        // The delay between a start and the takeover, in seconds
        uint48 delay;
        // When the recovery on record may take root; zero when none is on record
        uint48 readyAt;
    }

    /// @dev The install data is not exactly three words, or its point is not on P-256.
    error InvalidPublicKey();
    /// @dev The delay is under `MIN_DELAY` or over `MAX_DELAY`.
    /// @param delay The delay the install data named.
    error InvalidDelay(uint256 delay);
    /// @dev A recovery is on record and can still be used.
    /// @param readyAt When it may take root.
    error AlreadyStarted(uint48 readyAt);
    /// @dev The signature is not the recovery key's over `startHash(account)`.
    error InvalidStart();

    /// @dev Emitted when an account installs its recovery key.
    /// @param account The account.
    /// @param x The key's x coordinate.
    /// @param y The key's y coordinate.
    /// @param delay The delay between a start and the takeover, in seconds.
    event RecoveryKeyRegistered(address indexed account, bytes32 x, bytes32 y, uint48 delay);
    /// @dev Emitted when a recovery starts: what an owner watches for.
    /// @param account The account.
    /// @param readyAt From when the recovery key can make itself root.
    /// @param expiresAt Until when it can.
    event RecoveryStarted(address indexed account, uint48 readyAt, uint48 expiresAt);

    // Map of account => its recovery key, delay and the start on record
    mapping(address account => Recovery) internal _recoveries;

    /// @dev How many recoveries an account's keys have started here: the number
    /// the next start signs, so that one signature starts one recovery. An
    /// uninstall leaves it, so that a key installed again does not bring its
    /// old starts back.
    mapping(address account => uint256) public starts;

    /// @dev Fixes the least delay of this instance.
    /// @param rehearsal True on a test network only: the least delay is then
    /// ten minutes. False, which a zero argument is too, gives one day: the
    /// safe side needs no word.
    constructor(bool rehearsal) {
        MIN_DELAY = rehearsal ? 10 minutes : 1 days;
    }

    /// @dev Enrolls the account's recovery key with its delay. Kernel calls it
    /// when the account installs this validator. An account that already has a
    /// key here uninstalls first.
    /// @param data `abi.encode(bytes32 x, bytes32 y, uint256 delay)`, exactly 96 bytes, the delay in seconds.
    function onInstall(bytes calldata data) external payable override {
        // The account must not have a key here yet
        if (_isInitialized(msg.sender)) revert AlreadyInitialized(msg.sender);
        // The data must be the key and the delay and nothing more
        if (data.length != 96) revert InvalidPublicKey();
        (bytes32 x, bytes32 y, uint256 delay) = abi.decode(data, (bytes32, bytes32, uint256));
        // An off-curve key could never recover the account. Nor could the curve's point with
        // x = 0: every check here reads x == 0 as "no key", so that key would be installed and
        // answer for nothing, with the account believing it has a recovery (AK8-16)
        if (x == 0 || !P256Point.isOnCurve(x, y)) revert InvalidPublicKey();
        if (delay < MIN_DELAY || delay > MAX_DELAY) revert InvalidDelay(delay);
        // Store the key and the delay, with no recovery on record
        _recoveries[msg.sender] = Recovery(x, y, uint48(delay), 0);
        emit RecoveryKeyRegistered(msg.sender, x, y, uint48(delay));
    }

    /// @dev Removes the account's key, its delay and any start on record. Kernel
    /// calls it when the account uninstalls this validator; the data Kernel
    /// passes (the only parameter) is not read.
    function onUninstall(bytes calldata) external payable override {
        // The account must have a key here
        if (!_isInitialized(msg.sender)) revert NotInitialized(msg.sender);
        delete _recoveries[msg.sender];
    }

    /// @dev Starts a recovery: from `readyAt`, the delay from now, until
    /// `expiresAt` the recovery key can make itself root. Anyone may send it,
    /// since the recovery key can send no operation of the account before that.
    /// A start replaces one that expired, never one that can still be used.
    /// @param account The account to recover.
    /// @param signature `abi.encodePacked(r, s)`, 64 bytes, by the recovery key over `startHash(account)`.
    function start(address account, bytes calldata signature) external {
        Recovery storage recovery_ = _recoveries[account];
        // The account must have a recovery key here
        if (!_isInitialized(account)) revert NotInitialized(account);
        // One recovery at a time
        uint48 readyAt = recovery_.readyAt;
        if (readyAt != 0 && block.timestamp <= readyAt + WINDOW) revert AlreadyStarted(readyAt);
        // The recovery key must have signed this start and no earlier one
        if (!_verify(account, startHash(account), signature)) revert InvalidStart();
        starts[account]++;
        // Record when it may take root, and tell whoever watches
        readyAt = uint48(block.timestamp) + recovery_.delay;
        recovery_.readyAt = readyAt;
        emit RecoveryStarted(account, readyAt, readyAt + WINDOW);
    }

    /// @dev Tells Kernel which ERC-7579 module type this is.
    /// @param typeId An ERC-7579 module type id.
    /// @return True only for the validator type (`MODULE_TYPE_VALIDATOR`).
    function isModuleType(uint256 typeId) external pure override returns (bool) {
        return typeId == MODULE_TYPE_VALIDATOR;
    }

    /// @dev Whether an account has a recovery key here.
    /// @param account The account address.
    /// @return True if the account has a key, false otherwise.
    function isInitialized(address account) external view override returns (bool) {
        return _isInitialized(account);
    }

    /// @dev Gets an account's recovery key, as `P256Validator` answers it.
    /// @param account The account.
    /// @return x The key's x coordinate; zero for an account without a key.
    /// @return y The key's y coordinate.
    function publicKeys(address account) external view returns (bytes32 x, bytes32 y) {
        return (_recoveries[account].x, _recoveries[account].y);
    }

    /// @dev Gets an account's delay and the recovery on record.
    /// @param account The account.
    /// @return delay The delay between a start and the takeover, in seconds.
    /// @return readyAt From when the recovery on record can take root; zero when none is on record.
    /// @return expiresAt Until when it can; zero when none is on record.
    function recovery(address account) external view returns (uint48 delay, uint48 readyAt, uint48 expiresAt) {
        (delay, readyAt) = (_recoveries[account].delay, _recoveries[account].readyAt);
        if (readyAt != 0) expiresAt = readyAt + WINDOW;
    }

    /// @dev Checks a user operation signed by the recovery key. The account
    /// calls it in the ERC-4337 validation phase.
    ///
    /// Before this validator is root, it accepts one call, `changeRootValidator`
    /// to itself, with a recovery on record, and returns the time in which that
    /// is valid. The start stays on record until the recovery key acts as root:
    /// a takeover that ran out of gas can be sent again and does not cost
    /// another delay.
    ///
    /// Once it is root, the account's operations are the recovery key's to
    /// sign, for the handover to the new owner key. The first of them clears
    /// the start, so that it cannot be used again after the handover.
    /// @param userOp The user operation; its `callData` and `signature` are read.
    /// @param userOpHash The EntryPoint's hash of the operation: the digest the key signed.
    /// @return `SIG_VALIDATION_FAILED_UINT` (1) for anything refused; otherwise 0
    /// as root, and `validUntil << 160 | validAfter << 208` for the takeover.
    function validateUserOp(PackedUserOperation calldata userOp, bytes32 userOpHash)
        external
        payable
        override
        returns (uint256)
    {
        // The recovery key must have signed the operation
        if (!_verify(msg.sender, userOpHash, userOp.signature)) return SIG_VALIDATION_FAILED_UINT;
        Recovery storage recovery_ = _recoveries[msg.sender];
        uint48 readyAt = recovery_.readyAt;
        // This validator's id in Kernel: the validator type, then its address
        ValidationId id = ValidatorLib.validatorToIdentifier(this);
        // As root it signs for the account, and the start has served its purpose
        if (IKernelRoot(msg.sender).rootValidator() == id) {
            if (readyAt != 0) recovery_.readyAt = 0;
            return SIG_VALIDATION_SUCCESS_UINT;
        }
        // Without a start there is no takeover
        if (readyAt == 0) return SIG_VALIDATION_FAILED_UINT;
        // The takeover, byte for byte: root to this validator, with nothing to install
        bytes memory takeover = abi.encodeCall(IKernelRoot.changeRootValidator, (id, address(1), "", ""));
        if (keccak256(userOp.callData) != keccak256(takeover)) return SIG_VALIDATION_FAILED_UINT;
        // The EntryPoint refuses it before `readyAt` and after the window
        return packValidationData(ValidAfter.wrap(readyAt), ValidUntil.wrap(readyAt + WINDOW));
    }

    /// @dev Refuses every ERC-1271 request, whatever is asked: see the contract's
    /// notes. Its three parameters (the address that asked the account, the
    /// hash and the signature) are not read.
    /// @return `ERC1271_INVALID`, always.
    function isValidSignatureWithSender(address, bytes32, bytes calldata) external pure override returns (bytes4) {
        return ERC1271_INVALID;
    }

    /// @dev Gets the digest the recovery key signs to start the account's next
    /// recovery. It names the chain, this contract, the account and the number
    /// of starts before it, so a signature works once and in one place.
    /// @param account The account.
    /// @return The digest.
    function startHash(address account) public view returns (bytes32) {
        return keccak256(abi.encode(START_TAG, block.chainid, address(this), account, starts[account]));
    }

    /// @dev Whether an account has a recovery key here; `x == 0` marks an empty
    /// slot, as in `P256Validator`.
    /// @param account The account address.
    /// @return True if the account has a key, false otherwise.
    function _isInitialized(address account) internal view returns (bool) {
        return _recoveries[account].x != 0;
    }

    /// @dev Checks a P-256 signature over `hash` against the account's recovery key.
    /// @param account The account whose key is used.
    /// @param hash The digest the key should have signed.
    /// @param signature `abi.encodePacked(r, s)`, 64 bytes.
    /// @return True if the signature verifies under the account's key; false
    /// otherwise, and always for an account without a key.
    function _verify(address account, bytes32 hash, bytes calldata signature) internal view returns (bool) {
        // Only the bare 64-byte (r, s) pair is accepted
        if (signature.length != 64) return false;
        // Load the account's key; an account without one verifies nothing
        (bytes32 x, bytes32 y) = (_recoveries[account].x, _recoveries[account].y);
        if (x == 0) return false;
        (bytes32 r, bytes32 s) = abi.decode(signature, (bytes32, bytes32));
        // RIP-7212 through Solady: false for a high s or a wrong signature
        return P256.verifySignature(hash, r, s, x, y);
    }
}
