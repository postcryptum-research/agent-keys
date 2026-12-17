// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {console} from "forge-std/Script.sol";
import {Deploy} from "./Deploy.s.sol";
import {FactoryStaker} from "kernel/src/factory/FactoryStaker.sol";
import {KernelFactory} from "kernel/src/factory/KernelFactory.sol";
import {IEntryPoint} from "kernel/src/interfaces/IEntryPoint.sol";
import {IStakeManager} from "kernel/src/interfaces/IStakeManager.sol";

/// Deploys an instance of Kernel's `FactoryStaker` (contracts/lib/kernel,
/// tag v3.3) owned by whoever runs this script, approves Kernel's factory in
/// it and stakes it at the EntryPoint: for a chain where the staker in front
/// of Kernel's factory holds no stake, so that an account's first operation
/// can name a staked factory (ERC-7562 STO-022, issue #102).
///
///   forge script script/DeployFactoryStaker.s.sol --sig 'staker(uint256,uint32)' \
///       1000000000000000000 86400 --rpc-url <rpc> --broadcast \
///       --private-key "$(cat ../../gas-wallet.key)"
///
/// The instance goes through the canonical CREATE2 deployer (salt 0) like
/// the modules. Its creation code ends with its owner, so its address
/// depends on the owner, as the paymaster's does on its sponsor. An account's
/// address does not depend on it: Kernel's factory creates the account
/// (CREATE2 from the factory, the salt from the init data), whoever calls it.
///
/// The stake is the sender's native tokens, locked at the EntryPoint. It
/// comes back in two steps of the owner: `unlockStake(entryPoint)` on the
/// instance, from which moment the instance counts as unstaked, and after the
/// unstake delay `withdrawStake(entryPoint, recipient)`.
///
/// Running it again sends only what is missing: nothing where the instance
/// is deployed, approves the factory and holds the stake and the delay asked
/// for. The script prints the line that records the instance in a
/// deployments file as `kernelFactoryStaker`; it writes no file.
contract DeployFactoryStaker is Deploy {
    /// @dev Deploys the sender's staker, or finds it; approves Kernel's
    /// factory in it; brings its stake at the EntryPoint to `stakeWei` and
    /// its unstake delay to `unstakeDelaySec`.
    /// @param stakeWei The stake the instance is to hold, in the chain's native token.
    /// @param unstakeDelaySec The time between unlocking the stake and withdrawing it.
    /// @return instance The staker's address.
    function staker(uint256 stakeWei, uint32 unstakeDelaySec) external returns (address instance) {
        require(ENTRY_POINT.code.length > 0, "EntryPoint v0.7 missing on this chain");
        require(KERNEL_FACTORY.code.length > 0, "Kernel v3.3 factory missing on this chain");
        require(stakeWei > 0 && unstakeDelaySec > 0, "a stake and an unstake delay, both above zero");
        address owner = msg.sender;

        vm.startBroadcast(owner);
        instance = _deploy("FactoryStaker", creation(owner));
        FactoryStaker own = FactoryStaker(instance);
        if (!own.approved(KernelFactory(KERNEL_FACTORY))) own.approveFactory(KernelFactory(KERNEL_FACTORY), true);
        IStakeManager.DepositInfo memory info = IEntryPoint(ENTRY_POINT).getDepositInfo(instance);
        if (!info.staked || info.stake < stakeWei || info.unstakeDelaySec < unstakeDelaySec) {
            // the EntryPoint adds the value to what is staked, and refuses a delay shorter than the one it holds
            own.stake{value: info.stake < stakeWei ? stakeWei - info.stake : 0}(
                IEntryPoint(ENTRY_POINT),
                info.unstakeDelaySec > unstakeDelaySec ? info.unstakeDelaySec : unstakeDelaySec
            );
        }
        vm.stopBroadcast();

        info = IEntryPoint(ENTRY_POINT).getDepositInfo(instance);
        console.log("owner", owner);
        console.log("approves Kernel's factory:", own.approved(KernelFactory(KERNEL_FACTORY)));
        console.log("staked:", info.staked);
        console.log("stake, wei:", info.stake);
        console.log("unstake delay, seconds:", info.unstakeDelaySec);
        console.log(string.concat("to record: \"kernelFactoryStaker\": \"", vm.toString(instance), "\""));
    }

    /// @dev The address `owner`'s staker has, deployed or not.
    /// @param owner The staker's owner.
    /// @return The staker's CREATE2 address.
    function stakerAddress(address owner) external pure returns (address) {
        return vm.computeCreate2Address(bytes32(SALT), keccak256(creation(owner)), CREATE2_DEPLOYER);
    }

    /// @dev The staker's creation code with its owner.
    /// @param owner The staker's owner.
    /// @return The bytes handed to the CREATE2 deployer after the salt.
    function creation(address owner) public pure returns (bytes memory) {
        return abi.encodePacked(type(FactoryStaker).creationCode, abi.encode(owner));
    }
}
