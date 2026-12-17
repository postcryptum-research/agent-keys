// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {Test} from "forge-std/Test.sol";
import {DeployFactoryStaker} from "../script/DeployFactoryStaker.s.sol";
import {FactoryStaker} from "kernel/src/factory/FactoryStaker.sol";
import {KernelFactory} from "kernel/src/factory/KernelFactory.sol";
import {IEntryPoint} from "kernel/src/interfaces/IEntryPoint.sol";
import {IStakeManager} from "kernel/src/interfaces/IStakeManager.sol";
import {EntryPointLib} from "kernel/test/base/erc4337Util.sol";
import {Ownable} from "kernel/lib/solady/src/auth/Ownable.sol";

/// @dev An account implementation that accepts any initialisation: the
/// account's address is the factory's matter, not the implementation's.
contract AcceptsAnyInit {
    fallback() external payable {}
}

/// @dev The script that puts a staker of the sender's own in front of
/// Kernel's factory (`DeployFactoryStaker.s.sol`): what a run leaves on the
/// chain, that a second run sends nothing, who may move the stake, that the
/// account's address is the factory's whoever creates it, and that the stake
/// comes back.
contract DeployFactoryStakerTest is Test {
    address internal constant ENTRY_POINT = 0x0000000071727De22E5E9d8BAf0edAc6f37da032;
    address internal constant KERNEL_FACTORY = 0x2577507b78c2008Ff367261CB6285d44ba5eF2E9;
    uint256 internal constant STAKE = 1 ether;
    uint32 internal constant DELAY = 86400;

    DeployFactoryStaker internal script = new DeployFactoryStaker();
    IEntryPoint internal entryPoint;
    KernelFactory internal factory = KernelFactory(KERNEL_FACTORY);
    address internal stranger = makeAddr("stranger");

    function setUp() public {
        entryPoint = IEntryPoint(EntryPointLib.deploy());
        assertEq(address(entryPoint), ENTRY_POINT);
        deployCodeTo("KernelFactory.sol:KernelFactory", abi.encode(address(new AcceptsAnyInit())), KERNEL_FACTORY);
        vm.deal(address(this), 10 ether);
        vm.deal(stranger, 10 ether);
    }

    receive() external payable {}

    function info(address who) internal view returns (IStakeManager.DepositInfo memory) {
        return entryPoint.getDepositInfo(who);
    }

    function test_aRunDeploysApprovesAndStakes_andASecondRunSendsNothing() public {
        address predicted = script.stakerAddress(address(this));
        assertEq(predicted.code.length, 0);
        FactoryStaker own = FactoryStaker(script.staker(STAKE, DELAY));
        assertEq(address(own), predicted, "at the CREATE2 address of this owner");
        assertEq(own.owner(), address(this));
        assertTrue(own.approved(factory));
        assertTrue(info(address(own)).staked);
        assertEq(info(address(own)).stake, STAKE);
        assertEq(info(address(own)).unstakeDelaySec, DELAY);
        // another owner, another address
        assertTrue(script.stakerAddress(stranger) != predicted);

        // a second run: nothing is sent, so nothing is paid
        uint256 held = address(this).balance;
        assertEq(script.staker(STAKE, DELAY), predicted);
        assertEq(address(this).balance, held);
        assertEq(info(address(own)).stake, STAKE);

        // a run that asks for more adds the difference and keeps the longer delay
        script.staker(STAKE + 1, DELAY - 1);
        assertEq(info(address(own)).stake, STAKE + 1);
        assertEq(info(address(own)).unstakeDelaySec, DELAY);
        assertEq(address(this).balance, held - 1);
    }

    function test_nobodyButTheOwnerMovesTheStakeOrTheApproval() public {
        FactoryStaker own = FactoryStaker(script.staker(STAKE, DELAY));
        vm.startPrank(stranger);
        vm.expectRevert(Ownable.Unauthorized.selector);
        own.stake{value: 1 ether}(entryPoint, DELAY);
        vm.expectRevert(Ownable.Unauthorized.selector);
        own.unlockStake(entryPoint);
        vm.expectRevert(Ownable.Unauthorized.selector);
        own.withdrawStake(entryPoint, payable(stranger));
        vm.expectRevert(Ownable.Unauthorized.selector);
        own.approveFactory(factory, false);
        // a stake added at the EntryPoint is the sender's own, never the staker's
        entryPoint.addStake{value: 1 ether}(DELAY);
        vm.stopPrank();
        assertEq(info(address(own)).stake, STAKE);
        assertEq(info(stranger).stake, 1 ether);
        // and a factory the owner has not approved is refused
        KernelFactory other = new KernelFactory(address(new AcceptsAnyInit()));
        vm.expectRevert(FactoryStaker.NotApprovedFactory.selector);
        own.deployWithFactory(other, hex"01", bytes32(0));
    }

    function test_theAccountsAddressIsTheFactorysWhoeverCreatesIt() public {
        FactoryStaker own = FactoryStaker(script.staker(STAKE, DELAY));
        // a second staker, of another owner, in front of the same factory
        FactoryStaker theirs = new FactoryStaker(stranger);
        vm.prank(stranger);
        theirs.approveFactory(factory, true);
        bytes memory data = hex"c0ffee";
        bytes32 salt = bytes32(uint256(7));
        address predicted = factory.getAddress(data, salt);

        uint256 before = vm.snapshotState();
        assertEq(own.deployWithFactory(factory, data, salt), predicted, "through this owner's staker");
        assertGt(predicted.code.length, 0);
        vm.revertToState(before);
        assertEq(theirs.deployWithFactory(factory, data, salt), predicted, "through another staker");
        vm.revertToState(before);
        vm.prank(stranger);
        assertEq(factory.createAccount(data, salt), predicted, "through the factory itself");
    }

    function test_theStakeComesBackAfterTheDelay() public {
        FactoryStaker own = FactoryStaker(script.staker(STAKE, DELAY));
        address payable recipient = payable(makeAddr("recipient"));
        vm.expectRevert("must call unlockStake() first");
        own.withdrawStake(entryPoint, recipient);
        own.unlockStake(entryPoint);
        assertFalse(info(address(own)).staked, "unstaked from the moment it is unlocked");
        uint256 unlocked = vm.getBlockTimestamp();
        vm.warp(unlocked + DELAY - 1);
        vm.expectRevert("Stake withdrawal is not due");
        own.withdrawStake(entryPoint, recipient);
        vm.warp(unlocked + DELAY);
        own.withdrawStake(entryPoint, recipient);
        assertEq(recipient.balance, STAKE);
        assertEq(info(address(own)).stake, 0);
        // and a later run stakes it again
        script.staker(STAKE, DELAY);
        assertTrue(info(address(own)).staked);
        assertEq(info(address(own)).stake, STAKE);
    }
}
