// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {Kernel} from "kernel/src/Kernel.sol";
import {ValidationManager} from "kernel/src/core/ValidationManager.sol";
import {IHook, IValidator} from "kernel/src/interfaces/IERC7579Modules.sol";
import {Execution} from "kernel/src/types/Structs.sol";
import {PermissionId, ValidationId} from "kernel/src/types/Types.sol";
import {ValidatorLib} from "kernel/src/utils/ValidationTypeLib.sol";

/// @title HybridMigration - the owner's one operation that moves an account to other checks
/// @notice AN EXPERIMENT. Builds the calls of one batch that moves an existing
/// account, role by role, from the modules that check its signatures today
/// to others: the root key's validator, the recovery key's validator and
/// each permission's signer. The owner signs the batch with the key the
/// account has now. The address, the funds and the mandates stay.
/// @dev It names no scheme. From the P-256 modules to the hybrid ones, from
/// one hybrid instance to another, to whatever a standard brings, or back:
/// the same calls with other addresses. It is a library of `view` code so
/// that the tests and this page read one statement of the order; a tool
/// would build the same calls off the chain.
///
/// The batch is all or nothing (Kernel's batch reverts as a whole), and the
/// order inside it is what a split into several operations must keep:
///  1. the next recovery validator installed, with its one right;
///  2. the present recovery validator taken off;
///  3. the next root validator installed, then made the root;
///  4. the present root validator taken off;
///  5. each permission: the present one taken off, the next one installed.
/// The next root is installed first and made root after, where Kernel's
/// `changeRootValidator` could do both: Kernel installs a validation at the
/// account's install nonce, moves that nonce on when the validation was on
/// the account at it before, and `changeRootValidator` reads the nonce
/// before the move. So it refuses a validator the account has had, which is
/// what the way back to one is (`_nonceFor`).
/// Whatever the plan does not name stays on the account as it is. Kernel
/// lists no installed validators, so the plan's completeness is the
/// owner's tools' to know: `MIGRATION.md`, "What must not be left".
library HybridMigration {
    /// One role's validator.
    struct Validator {
        // Taken off the account; zero if the account has none for this role
        IValidator present;
        // Installed; zero for none
        IValidator next;
        // Its install data
        bytes nextData;
    }

    /// One permission: an agent's key under a mandate.
    struct Permission {
        // Taken off the account
        PermissionId present;
        // How many modules it was installed with, policies and signer:
        // Kernel's removal takes one entry for each
        uint256 presentModules;
        // Installed: the same id again, or another
        PermissionId next;
        // Its modules as Kernel takes them, each `bytes2 flag ‖ address
        // module ‖ install data`: the policies, then the signer last. A
        // policy that is to start from what the present one spent names it
        // as its predecessor here (`AgentPolicy.Predecessor`)
        bytes[] modules;
        // What the agent may call on the account, as the present one could
        bytes4[] selectors;
    }

    /// What moves.
    struct Plan {
        Validator root;
        Validator recovery;
        Permission[] permissions;
    }

    /// Kernel's mark for "installed, with no hook".
    IHook private constant NO_HOOK = IHook(address(1));

    /// @notice The calls of the owner's batch, in order.
    /// @param account The account; it must exist, since its install nonce is read.
    /// @param plan What moves.
    /// @return batch The calls, each to the account itself.
    function calls(address account, Plan memory plan) internal view returns (Execution[] memory batch) {
        uint32 nonce = Kernel(payable(account)).currentNonce();
        uint256 n = 3;
        if (address(plan.recovery.next) != address(0)) n += 2;
        if (address(plan.recovery.present) != address(0)) n += 1;
        for (uint256 i; i < plan.permissions.length; ++i) {
            n += 2 + plan.permissions[i].selectors.length;
        }
        batch = new Execution[](n);
        uint256 filled;

        // 1. The next recovery, before anything is taken off: with its one right, to change the root
        if (address(plan.recovery.next) != address(0)) {
            ValidationId id = ValidatorLib.validatorToIdentifier(plan.recovery.next);
            nonce = _nonceFor(account, id, nonce);
            batch[filled++] = _self(account, _install(id, nonce, plan.recovery.nextData));
            batch[filled++] =
                _self(account, abi.encodeCall(Kernel.grantAccess, (id, Kernel.changeRootValidator.selector, true)));
        }
        // 2. The present recovery off: left on, its one key alone changes the root
        if (address(plan.recovery.present) != address(0)) {
            batch[filled++] = _self(account, _remove(ValidatorLib.validatorToIdentifier(plan.recovery.present), hex""));
        }
        // 3. The root: installed, then made root (the contract's notes say why in two calls)
        {
            ValidationId id = ValidatorLib.validatorToIdentifier(plan.root.next);
            nonce = _nonceFor(account, id, nonce);
            batch[filled++] = _self(account, _install(id, nonce, plan.root.nextData));
            batch[filled++] = _self(account, abi.encodeCall(Kernel.changeRootValidator, (id, NO_HOOK, hex"", hex"")));
        }
        // 4. The present root off, which Kernel allows only now that it is not the root: left on,
        // its one key alone still signs messages for the account (ERC-1271)
        batch[filled++] = _self(account, _remove(ValidatorLib.validatorToIdentifier(plan.root.present), hex""));
        // 5. Each permission: the present one off first, so that the next one's policy can start
        // from what it spent (a predecessor answers only once it has ended), then the next one on
        for (uint256 i; i < plan.permissions.length; ++i) {
            Permission memory p = plan.permissions[i];
            ValidationId id = ValidatorLib.permissionToIdentifier(p.next);
            nonce = _nonceFor(account, id, nonce);
            batch[filled++] = _self(
                account,
                _remove(ValidatorLib.permissionToIdentifier(p.present), abi.encode(new bytes[](p.presentModules)))
            );
            batch[filled++] = _self(account, _install(id, nonce, abi.encode(p.modules)));
            for (uint256 j; j < p.selectors.length; ++j) {
                batch[filled++] = _self(account, abi.encodeCall(Kernel.grantAccess, (id, p.selectors[j], true)));
            }
        }
    }

    /// @dev The nonce Kernel wants an install of `id` to name, the batch's
    /// earlier installs counted: Kernel's own rule (`_installValidation`).
    /// The account's install nonce, moved on by one if `id` was on the
    /// account at it before.
    /// @param account The account.
    /// @param id The validation to install.
    /// @param nonce The account's install nonce as the batch has left it so far.
    /// @return The nonce for this install, and for the batch from here on.
    function _nonceFor(address account, ValidationId id, uint32 nonce) private view returns (uint32) {
        return Kernel(payable(account)).validationConfig(id).nonce == nonce ? nonce + 1 : nonce;
    }

    function _self(address account, bytes memory data) private pure returns (Execution memory) {
        return Execution(account, 0, data);
    }

    function _install(ValidationId id, uint32 nonce, bytes memory data) private pure returns (bytes memory) {
        ValidationId[] memory ids = new ValidationId[](1);
        ids[0] = id;
        ValidationManager.ValidationConfig[] memory configs = new ValidationManager.ValidationConfig[](1);
        configs[0] = ValidationManager.ValidationConfig({nonce: nonce, hook: NO_HOOK});
        bytes[] memory validationData = new bytes[](1);
        validationData[0] = data;
        return abi.encodeCall(Kernel.installValidations, (ids, configs, validationData, new bytes[](1)));
    }

    function _remove(ValidationId id, bytes memory deinitData) private pure returns (bytes memory) {
        return abi.encodeCall(Kernel.uninstallValidation, (id, deinitData, hex""));
    }
}
