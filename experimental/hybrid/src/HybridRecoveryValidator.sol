// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {ERC1271_INVALID} from "kernel/src/types/Constants.sol";
import {ISecondCheck} from "./ISecondCheck.sol";
import {HybridValidator} from "./HybridValidator.sol";

/// @title HybridRecoveryValidator - the hybrid under its own address, for a cold recovery pair
/// @notice AN EXPERIMENT. `HybridValidator` under its own address, as
/// `P256RecoveryValidator` is `P256Validator` under its own: Kernel keys a
/// validator's state by (validator contract, account), so a second pair on
/// the same account needs a second contract. The owner installs it with the
/// recovery pair and grants it one selector, `changeRootValidator`.
/// @dev It moves with the root or before it. A hybrid root with a recovery
/// validator that needs the P-256 key alone is bypassed through the recovery.
/// Like the P-256 one it never vouches for an ERC-1271 signature: Kernel
/// asks any installed validator to verify one without checking the selectors
/// granted to it.
contract HybridRecoveryValidator is HybridValidator {
    /// @param second The second scheme's check; it must hold code.
    constructor(ISecondCheck second) HybridValidator(second) {}

    /// @notice Never valid: a recovery pair signs no messages for the account.
    /// @return The ERC-1271 invalid value.
    function isValidSignatureWithSender(address, bytes32, bytes calldata) external pure override returns (bytes4) {
        return ERC1271_INVALID;
    }
}
