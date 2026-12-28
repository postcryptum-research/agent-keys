// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {P256} from "solady/utils/P256.sol";
import {IPolicy, IValidator} from "kernel/src/interfaces/IERC7579Modules.sol";
import {PackedUserOperation} from "kernel/src/interfaces/PackedUserOperation.sol";
import {PermissionId, ValidationId} from "kernel/src/types/Types.sol";
import {
    SIG_VALIDATION_FAILED_UINT,
    MODULE_TYPE_VALIDATOR,
    ERC1271_MAGICVALUE,
    ERC1271_INVALID,
    KERNEL_WRAPPER_TYPE_HASH
} from "kernel/src/types/Constants.sol";
import {ValidatorLib} from "kernel/src/utils/ValidationTypeLib.sol";
import {ValidationManager} from "kernel/src/core/ValidationManager.sol";
import {EIP712} from "solady/utils/EIP712.sol";

import {P256Signer} from "./P256Signer.sol";
import {IAgentPolicy} from "./policy/IAgentPolicy.sol";
import {Pending} from "./policy/PolicyStorage.sol";
import {IVenueChannel} from "./venues/IVenueChannel.sol";

/// @title VoucherValidator - the account's word for a voucher on a channel its agent paid into
/// @notice A Kernel validator that signs nothing but vouchers (issue #673). A
/// seller claims from a payment channel with a voucher the agent signed off
/// chain, and the channel's escrow asks the account about it (ERC-1271). This
/// module answers yes only if:
/// - the voucher names a permission of the account that is installed, held by
///   this policy and this signer, and inside its mandate's window;
/// - it names a decoder that is a venue of that mandate, with the code the
///   owner pinned and not paused, and the hash asked about is the one that
///   decoder arrives at for the voucher's channel and amount;
/// - the amount is at most the sum of the deposits the signature lists, each
///   one into this channel, registered under the mandate's current
///   installation and so charged to its budget, and none listed twice;
/// - the permission's key signed it.
/// So a seller can never claim more by vouchers than `AgentPolicy` charged
/// before the first one, and a revoke, a pause of the venue and the mandate's
/// end each stop the vouchers already given.
/// @dev Why a validator and not the permission itself. Kernel v3.3 gives a
/// permission's policies the hash alone in an ERC-1271 check: a signature that
/// carries a policy's part is refused (`_checkSignaturePolicy` looks for the
/// signer's mark at the start of the whole signature). A voucher is only
/// worth its hash without the channel and the amount behind it. A validator is
/// handed the whole signature.
///
/// It has no storage, no owner and no upgrade path, and it lets no operation
/// through: `validateUserOp` refuses every one. Every state it relies on is the
/// account's, the policy's or the signer's own, read when it is asked. It is
/// asked by a seller's claim and not in an operation's validation, so it may
/// read the clock.
///
/// A signature for the account, after Kernel's own mark of this validator
/// (0x01 and its address): the permission id (4 bytes), the decoder (20), the
/// channel (32), the amount (16), r and s (64) over the hash Kernel wraps for
/// the account, and then the deposits as the decoder encodes them. All but r
/// and s is unsigned, and altering it gains nothing: it only says how to
/// arrive at the hash the key signed and where its charge is recorded.
contract VoucherValidator is IValidator {
    /// @dev The version of this contract's code (semantic versioning), raised with
    /// any change to its bytecode. A release tag names the versions it carries.
    string public constant VERSION = "0.1.0";

    /// The policy whose mandates it reads.
    IAgentPolicy public immutable POLICY;
    /// The signer that holds the permissions' keys.
    P256Signer public immutable SIGNER;

    /// @dev The bytes before the deposits.
    uint256 internal constant HEAD_LENGTH = 4 + 20 + 32 + 16 + 64;

    /// @dev A validator without its policy or its signer would answer no to everything.
    error NoCode();

    /// @dev Validator constructor.
    /// @param policy The `AgentPolicy`.
    /// @param signer The `P256Signer`.
    constructor(IAgentPolicy policy, P256Signer signer) {
        if (address(policy).code.length == 0 || address(signer).code.length == 0) revert NoCode();
        (POLICY, SIGNER) = (policy, signer);
    }

    /// @dev Nothing is kept for an account, so there is nothing to install. The data is not read.
    function onInstall(bytes calldata) external payable override {}

    /// @dev Nothing is kept for an account. The data is not read.
    function onUninstall(bytes calldata) external payable override {}

    /// @dev Tells Kernel which ERC-7579 module type this is.
    /// @param typeId An ERC-7579 module type id.
    /// @return True only for the validator type (`MODULE_TYPE_VALIDATOR`).
    function isModuleType(uint256 typeId) external pure override returns (bool) {
        return typeId == MODULE_TYPE_VALIDATOR;
    }

    /// @dev Whether the account has this validator installed, by the account's own record.
    /// @param account The account.
    /// @return True if it has.
    function isInitialized(address account) external view override returns (bool) {
        return _live(account, ValidatorLib.validatorToIdentifier(this));
    }

    /// @dev Refuses every operation: this validator speaks for vouchers alone.
    /// @return `SIG_VALIDATION_FAILED_UINT` (1), always.
    function validateUserOp(PackedUserOperation calldata, bytes32) external payable override returns (uint256) {
        return SIG_VALIDATION_FAILED_UINT;
    }

    /// @dev Answers for a voucher. Kernel calls it from the account's
    /// `isValidSignature`, so `msg.sender` is the account. The first
    /// parameter, who asked, is not read: the answer is the same to everyone,
    /// so a seller can ask before it serves.
    /// @param hash The voucher's hash, as the account wrapped it for itself.
    /// @param data The rest of the signature (the contract's notice).
    /// @return `ERC1271_MAGICVALUE` for a voucher within what was charged,
    /// `ERC1271_INVALID` otherwise; data in no form a decoder reads reverts.
    function isValidSignatureWithSender(address, bytes32 hash, bytes calldata data)
        external
        view
        override
        returns (bytes4)
    {
        if (data.length < HEAD_LENGTH) return ERC1271_INVALID;
        PermissionId permission = PermissionId.wrap(bytes4(data[0:4]));
        bytes32 id = bytes32(PermissionId.unwrap(permission));
        address decoder = address(bytes20(data[4:24]));
        if (!_live(msg.sender, ValidatorLib.permissionToIdentifier(permission))) return ERC1271_INVALID;
        if (!_ours(msg.sender, permission)) return ERC1271_INVALID;
        if (!_open(msg.sender, id, decoder)) return ERC1271_INVALID;
        if (!_covered(msg.sender, id, decoder, hash, data)) return ERC1271_INVALID;
        return _signed(msg.sender, id, hash, data[72:136]) ? ERC1271_MAGICVALUE : ERC1271_INVALID;
    }

    /// @dev Whether the account has a validation installed that it did not
    /// invalidate since: what Kernel itself asks before it uses one.
    /// @param account The account.
    /// @param vId The validation: a permission or a validator.
    /// @return True if it is in force.
    function _live(address account, ValidationId vId) internal view returns (bool) {
        ValidationManager.ValidationConfig memory c = ValidationManager(account).validationConfig(vId);
        return address(c.hook) != address(0) && c.nonce >= ValidationManager(account).validNonceFrom();
    }

    /// @dev Whether the permission is one of this policy with a key of this
    /// signer. A mandate or a key left here under the id of a permission that
    /// now has others says nothing of it.
    /// @param account The account.
    /// @param permission The permission id.
    /// @return True if it uses both.
    function _ours(address account, PermissionId permission) internal view returns (bool) {
        ValidationManager.PermissionConfig memory c = ValidationManager(account).permissionConfig(permission);
        if (address(c.signer) != address(SIGNER)) return false;
        for (uint256 i; i < c.policyData.length; i++) {
            (, IPolicy policy) = ValidatorLib.decodePolicyData(c.policyData[i]);
            if (address(policy) == address(POLICY)) return true;
        }
        return false;
    }

    /// @dev Whether the mandate is in its window and the decoder a venue of
    /// it, with the code the owner pinned and paused by nobody.
    /// @param account The account.
    /// @param id The permission id, left-aligned.
    /// @param decoder The decoder.
    /// @return True if the venue is open to the agent now.
    function _open(address account, bytes32 id, address decoder) internal view returns (bool) {
        (uint48 validUntil,,,,, uint48 validAfter) = POLICY.configs(account, id);
        // 0 for a permission without a mandate: over since the beginning
        if (block.timestamp > validUntil || block.timestamp < validAfter) return false;
        bytes32 code = POLICY.venue(account, id, decoder).codeHash;
        return code != bytes32(0) && decoder.codehash == code && !POLICY.paused(account, id, decoder);
    }

    /// @dev Whether the hash is the decoder's own for this voucher, and the
    /// deposits listed were charged for at least its amount.
    /// @param account The account.
    /// @param id The permission id, left-aligned.
    /// @param decoder The decoder, already held to the owner's pin.
    /// @param hash The wrapped hash the account asks about.
    /// @param data The signature's data.
    /// @return True if it is covered.
    function _covered(address account, bytes32 id, address decoder, bytes32 hash, bytes calldata data)
        internal
        view
        returns (bool)
    {
        uint256 amount = uint128(bytes16(data[56:72]));
        (address token, bytes32 digest, bytes32[] memory paid) =
            IVenueChannel(decoder).voucher(account, bytes32(data[24:56]), amount, data[HEAD_LENGTH:]);
        return _wrapped(account, digest) == hash && _charged(account, id, token, paid, amount);
    }

    /// @dev Whether the deposits listed were charged to the mandate, each once
    /// and in the channel's token, for at least the voucher's amount.
    /// @param account The account.
    /// @param id The permission id, left-aligned.
    /// @param token The channel's token.
    /// @param paid The deposits' digests, in ascending order.
    /// @param amount The voucher's amount.
    /// @return True if they were.
    function _charged(address account, bytes32 id, address token, bytes32[] memory paid, uint256 amount)
        internal
        view
        returns (bool)
    {
        uint256 sum;
        bytes32 last;
        for (uint256 i; i < paid.length; i++) {
            // In ascending order, so that none counts twice
            if (paid[i] <= last) return false;
            last = paid[i];
            Pending memory p = POLICY.x402Pending(account, id, last);
            // In another token, or in none: not registered under the current installation
            if (p.token != token) return false;
            sum += p.value;
        }
        // With no deposit there is no voucher, not even one of nothing
        return paid.length != 0 && amount <= sum;
    }

    /// @dev A hash as Kernel wraps it for an account before a module sees it.
    /// The domain is the account's own word, so another version of Kernel is asked as well.
    /// @param account The account.
    /// @param digest The hash the asker handed the account.
    /// @return The hash the key signs.
    function _wrapped(address account, bytes32 digest) internal view returns (bytes32) {
        (, string memory name, string memory version, uint256 chainId, address verifying,,) =
            EIP712(account).eip712Domain();
        bytes32 domain = keccak256(
            abi.encode(
                keccak256("EIP712Domain(string name,string version,uint256 chainId,address verifyingContract)"),
                keccak256(bytes(name)),
                keccak256(bytes(version)),
                chainId,
                verifying
            )
        );
        return keccak256(
            abi.encodePacked(hex"1901", domain, keccak256(abi.encode(KERNEL_WRAPPER_TYPE_HASH, digest)))
        );
    }

    /// @dev Checks the P-256 signature against the permission's key, as `P256Signer` does.
    /// @param account The account.
    /// @param id The permission id, left-aligned.
    /// @param hash The wrapped hash.
    /// @param rs `abi.encodePacked(r, s)`, 64 bytes.
    /// @return True if the permission's key signed the hash.
    function _signed(address account, bytes32 id, bytes32 hash, bytes calldata rs) internal view returns (bool) {
        (bytes32 x, bytes32 y) = SIGNER.publicKeys(id, account);
        if (x == 0) return false;
        return P256.verifySignature(hash, bytes32(rs[0:32]), bytes32(rs[32:64]), x, y);
    }
}
