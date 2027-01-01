// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {PackedUserOperation} from "kernel/src/interfaces/PackedUserOperation.sol";
import {
    ERC1271_INVALID,
    SIG_VALIDATION_SUCCESS_UINT,
    SIG_VALIDATION_FAILED_UINT
} from "kernel/src/types/Constants.sol";
import {ValidationId} from "kernel/src/types/Types.sol";
import {ValidatorLib} from "kernel/src/utils/ValidationTypeLib.sol";

import {P256Validator} from "./P256Validator.sol";
import {IKernelRoot} from "./TimelockedP256RecoveryValidator.sol";

/// @title P256RecoveryValidator - P256Validator under its own address, for a cold recovery key
/// @notice `P256Validator` under its own address, for a cold recovery key.
/// @dev Kernel keys a validator's state by (validator contract, account), so a
/// second P-256 key on the same account needs a second contract. The owner
/// installs this one with the recovery key and grants it a single selector,
/// `changeRootValidator`: if the owner's device is lost or breaks, the
/// recovery key can make itself root and hand root to a new device — and
/// nothing else (docs/RESILIENCE.md). Its key is as powerful as root and is
/// kept cold accordingly (docs/KEY_POLICY.md, rule 5).
///
/// Until it is root the key signs one call, the takeover to this validator
/// itself (`validateUserOp`, #816). The grant alone does not say that much:
/// Kernel asks a validator that is not the root only whether it may sign the
/// selector called, and `changeRootValidator` makes its argument the root
/// without comparing it with the validator that signed. A takeover signed
/// here and naming another validator would make that one the root.
///
/// It never vouches for an ERC-1271 signature: Kernel asks any installed
/// validator to verify one without checking the selectors granted to it, so
/// a recovery key that could sign messages would sign permits for the
/// account without ever becoming root.
///
/// The rest (install, uninstall, the check of the signature itself, the
/// storage per account) is `P256Validator`'s, unchanged.
contract P256RecoveryValidator is P256Validator {
    /// @dev Checks a user operation signed by the recovery key. The account
    /// calls it in the ERC-4337 validation phase.
    ///
    /// Before this validator is root it accepts one call, `changeRootValidator`
    /// to itself with nothing to install, byte for byte, as
    /// `TimelockedP256RecoveryValidator` does. Once it is root, the account's
    /// operations are the recovery key's to sign, for the handover to the new
    /// owner key. What it reads beside the key is the account's own: which
    /// validation is its root.
    /// @param userOp The user operation; its `callData` and `signature` are read.
    /// @param userOpHash The EntryPoint's hash of the operation: the digest the key signed.
    /// @return `SIG_VALIDATION_SUCCESS_UINT` (0) for the takeover, and as root
    /// for any operation, if the signature verifies;
    /// `SIG_VALIDATION_FAILED_UINT` (1) otherwise.
    function validateUserOp(PackedUserOperation calldata userOp, bytes32 userOpHash)
        external
        payable
        override
        returns (uint256)
    {
        // The recovery key must have signed the operation
        if (!_verify(msg.sender, userOpHash, userOp.signature)) return SIG_VALIDATION_FAILED_UINT;
        // This validator's id in Kernel: the validator type, then its address
        ValidationId id = ValidatorLib.validatorToIdentifier(this);
        // As root it signs for the account
        if (IKernelRoot(msg.sender).rootValidator() == id) return SIG_VALIDATION_SUCCESS_UINT;
        // The takeover, byte for byte: root to this validator, with nothing to install
        bytes memory takeover = abi.encodeCall(IKernelRoot.changeRootValidator, (id, address(1), "", ""));
        return keccak256(userOp.callData) == keccak256(takeover) ? SIG_VALIDATION_SUCCESS_UINT : SIG_VALIDATION_FAILED_UINT;
    }

    /// @dev Refuses every ERC-1271 request, whatever is asked: see the contract's
    /// notes for why. Its three parameters (the address that asked the account,
    /// the hash and the signature) are not read.
    /// @return `ERC1271_INVALID`, always.
    function isValidSignatureWithSender(address, bytes32, bytes calldata) external pure override returns (bytes4) {
        return ERC1271_INVALID;
    }
}
