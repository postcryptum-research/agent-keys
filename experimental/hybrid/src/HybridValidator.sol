// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {IValidator} from "kernel/src/interfaces/IERC7579Modules.sol";
import {PackedUserOperation} from "kernel/src/interfaces/PackedUserOperation.sol";
import {
    SIG_VALIDATION_SUCCESS_UINT,
    SIG_VALIDATION_FAILED_UINT,
    MODULE_TYPE_VALIDATOR,
    ERC1271_MAGICVALUE,
    ERC1271_INVALID
} from "kernel/src/types/Constants.sol";
import {ISecondCheck} from "./ISecondCheck.sol";
import {HybridCheck} from "./HybridCheck.sol";

/// @title HybridValidator - a test of a transitional scheme: P-256 and one more
/// @notice AN EXPERIMENT. Deployed nowhere, installed by nothing by default.
/// A Kernel validator that accepts an operation only with two valid
/// signatures over the same hash: the account's P-256 key, as
/// `P256Validator` checks it, and a key of a second scheme, checked by
/// `SECOND`. Breaking one of the two schemes, or holding one of the two
/// keys, is not enough.
/// @dev The second scheme is fixed at deployment. Another scheme is another
/// instance of this contract, and an account moves to it as it moves to any
/// validator: the owner's `changeRootValidator`, the address unchanged.
/// Validation reads this contract's storage under the account's key only:
/// three words at `keccak(account ‖ slot) + n` (ERC-7562).
contract HybridValidator is IValidator, HybridCheck {
    event HybridKeysRegistered(address indexed account, bytes32 x, bytes32 y, bytes32 secondKeyHash);

    /// @notice The keys of each account: the P-256 point and the second key's hash.
    mapping(address account => Keys) public keys;

    /// @param second The second scheme's check; it must hold code.
    constructor(ISecondCheck second) HybridCheck(second) {}

    /// @notice What the second key signs to be installed for `account`:
    /// this chain, this validator, the account and both keys.
    /// @param account The account the keys are installed for.
    /// @param x The P-256 key's x.
    /// @param y The P-256 key's y.
    /// @param secondKeyHash `keccak256` of the second public key.
    /// @return The digest.
    function installDigest(address account, bytes32 x, bytes32 y, bytes32 secondKeyHash) public view returns (bytes32) {
        return
            keccak256(abi.encode("HybridValidator.install", block.chainid, address(this), account, x, y, secondKeyHash));
    }

    /// @notice Installs both keys for the calling account.
    /// @param data `abi.encode(x, y, secondKey, proof)`: the P-256 point, the
    /// second public key, and that key's signature of `installDigest`.
    function onInstall(bytes calldata data) external payable override {
        if (_isInitialized(msg.sender)) revert AlreadyInitialized(msg.sender);
        (bytes32 x, bytes32 y, bytes memory secondKey, bytes memory proof) =
            abi.decode(data, (bytes32, bytes32, bytes, bytes));
        bytes32 secondKeyHash = keccak256(secondKey);
        _checkPair(installDigest(msg.sender, x, y, secondKeyHash), x, y, secondKey, proof);
        keys[msg.sender] = Keys(x, y, secondKeyHash);
        emit HybridKeysRegistered(msg.sender, x, y, secondKeyHash);
    }

    /// @notice Removes the calling account's keys.
    function onUninstall(bytes calldata) external payable override {
        if (!_isInitialized(msg.sender)) revert NotInitialized(msg.sender);
        delete keys[msg.sender];
    }

    /// @notice A validator, and nothing else.
    /// @param typeId The ERC-7579 module type asked about.
    /// @return Whether it is the validator type.
    function isModuleType(uint256 typeId) external pure override returns (bool) {
        return typeId == MODULE_TYPE_VALIDATOR;
    }

    /// @notice Whether `account` has its keys installed here.
    /// @param account The account asked about.
    /// @return True when it has.
    function isInitialized(address account) external view override returns (bool) {
        return _isInitialized(account);
    }

    /// @notice Accepts the operation only with both signatures of its hash.
    /// @param userOp The operation; its signature is
    /// `abi.encode(r, s, secondKey, secondSignature)`.
    /// @param userOpHash The hash both keys signed.
    /// @return Kernel's success or failure word; never a revert for a bad signature.
    function validateUserOp(PackedUserOperation calldata userOp, bytes32 userOpHash)
        external
        payable
        override
        returns (uint256)
    {
        return _both(userOpHash, userOp.signature, keys[msg.sender])
            ? SIG_VALIDATION_SUCCESS_UINT
            : SIG_VALIDATION_FAILED_UINT;
    }

    /// @notice ERC-1271 for the calling account, by the same two signatures.
    /// @param hash The hash both keys signed.
    /// @param signature `abi.encode(r, s, secondKey, secondSignature)`.
    /// @return The ERC-1271 magic value, or the invalid one.
    function isValidSignatureWithSender(address, bytes32 hash, bytes calldata signature)
        external
        view
        virtual
        override
        returns (bytes4)
    {
        return _both(hash, signature, keys[msg.sender]) ? ERC1271_MAGICVALUE : ERC1271_INVALID;
    }

    function _isInitialized(address account) internal view returns (bool) {
        return keys[account].x != 0;
    }
}
