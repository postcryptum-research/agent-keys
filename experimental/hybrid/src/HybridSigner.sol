// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {ISigner} from "kernel/src/interfaces/IERC7579Modules.sol";
import {PackedUserOperation} from "kernel/src/interfaces/PackedUserOperation.sol";
import {
    SIG_VALIDATION_SUCCESS_UINT,
    SIG_VALIDATION_FAILED_UINT,
    MODULE_TYPE_SIGNER,
    ERC1271_MAGICVALUE,
    ERC1271_INVALID
} from "kernel/src/types/Constants.sol";
import {ISecondCheck} from "./ISecondCheck.sol";
import {HybridCheck} from "./HybridCheck.sol";

/// @title HybridSigner - the agent's side of the test: a permission's signer on P-256 and one more
/// @notice AN EXPERIMENT. Deployed nowhere, installed by nothing by default.
/// A Kernel signer module, installed beside a policy under one permission
/// id as `P256Signer` is. It accepts the agent's operation, or a message
/// signed under the permission, only with two signatures of the same hash:
/// the agent's P-256 key and a key of the second scheme.
/// @dev The policy beside it is untouched: it judges what is signed, not
/// how. An account moves a permission here by the owner's rotation: the old
/// permission removed, a new one installed with this signer.
/// Validation reads `keys[id][account]`: three words at
/// `keccak(account ‖ keccak(id ‖ slot)) + n` (ERC-7562).
contract HybridSigner is ISigner, HybridCheck {
    event HybridSignerRegistered(
        address indexed account, bytes32 indexed id, bytes32 x, bytes32 y, bytes32 secondKeyHash
    );

    /// @notice The agent's keys of each permission of each account.
    mapping(bytes32 id => mapping(address account => Keys)) public keys;
    /// @notice How many permissions of an account have keys here.
    mapping(address account => uint256) public usedIds;

    /// @param second The second scheme's check; it must hold code.
    constructor(ISecondCheck second) HybridCheck(second) {}

    /// @notice What the second key signs to be installed: this chain, this
    /// signer, the account, the permission and both keys.
    /// @param account The account the permission is installed on.
    /// @param id The permission id, as Kernel hands it to its modules.
    /// @param x The P-256 key's x.
    /// @param y The P-256 key's y.
    /// @param secondKeyHash `keccak256` of the second public key.
    /// @return The digest.
    function installDigest(address account, bytes32 id, bytes32 x, bytes32 y, bytes32 secondKeyHash)
        public
        view
        returns (bytes32)
    {
        return keccak256(
            abi.encode("HybridSigner.install", block.chainid, address(this), account, id, x, y, secondKeyHash)
        );
    }

    /// @notice Installs the agent's keys for a permission of the calling account.
    /// @param data The permission id, then `abi.encode(x, y, secondKey, proof)`.
    function onInstall(bytes calldata data) external payable override {
        bytes32 id = bytes32(data[0:32]);
        if (keys[id][msg.sender].x != 0) revert AlreadyInitialized(msg.sender);
        (bytes32 x, bytes32 y, bytes memory secondKey, bytes memory proof) =
            abi.decode(data[32:], (bytes32, bytes32, bytes, bytes));
        bytes32 secondKeyHash = keccak256(secondKey);
        _checkPair(installDigest(msg.sender, id, x, y, secondKeyHash), x, y, secondKey, proof);
        keys[id][msg.sender] = Keys(x, y, secondKeyHash);
        usedIds[msg.sender]++;
        emit HybridSignerRegistered(msg.sender, id, x, y, secondKeyHash);
    }

    /// @notice Removes the keys of a permission of the calling account.
    /// @param data The permission id.
    function onUninstall(bytes calldata data) external payable override {
        bytes32 id = bytes32(data[0:32]);
        if (keys[id][msg.sender].x == 0) revert NotInitialized(msg.sender);
        delete keys[id][msg.sender];
        usedIds[msg.sender]--;
    }

    /// @notice A signer, and nothing else.
    /// @param typeId The ERC-7579 module type asked about.
    /// @return Whether it is the signer type.
    function isModuleType(uint256 typeId) external pure override returns (bool) {
        return typeId == MODULE_TYPE_SIGNER;
    }

    /// @notice Whether `account` has a permission with keys here.
    /// @param account The account asked about.
    /// @return True when it has.
    function isInitialized(address account) external view override returns (bool) {
        return usedIds[account] > 0;
    }

    /// @notice Accepts the agent's operation only with both signatures of its hash.
    /// @param id The permission id.
    /// @param userOp The operation; Kernel hands the signer its own part of the signature.
    /// @param userOpHash The hash both keys signed.
    /// @return Kernel's success or failure word.
    function checkUserOpSignature(bytes32 id, PackedUserOperation calldata userOp, bytes32 userOpHash)
        external
        payable
        override
        returns (uint256)
    {
        return _both(userOpHash, userOp.signature, keys[id][msg.sender])
            ? SIG_VALIDATION_SUCCESS_UINT
            : SIG_VALIDATION_FAILED_UINT;
    }

    /// @notice A message signed under the permission, by the same two signatures.
    /// @param id The permission id.
    /// @param hash The hash both keys signed.
    /// @param signature `abi.encode(r, s, secondKey, secondSignature)`.
    /// @return The ERC-1271 magic value, or the invalid one.
    function checkSignature(bytes32 id, address, bytes32 hash, bytes calldata signature)
        external
        view
        override
        returns (bytes4)
    {
        return _both(hash, signature, keys[id][msg.sender]) ? ERC1271_MAGICVALUE : ERC1271_INVALID;
    }
}
