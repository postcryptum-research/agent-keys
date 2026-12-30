// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {Test} from "forge-std/Test.sol";

import {IPaymaster} from "account-abstraction/interfaces/IPaymaster.sol";
import {PackedUserOperation} from "account-abstraction/interfaces/PackedUserOperation.sol";
import {WhitelistPaymaster} from "../src/WhitelistPaymaster.sol";
import {deployed} from "./Deployed.sol";

/// The gas sponsor, `WhitelistPaymaster`, proven with Kontrol and Halmos
/// (#663, item C), on the code that is deployed, with the rules it takes from
/// `BasePaymaster` and `Ownable`.
///
/// The charge:
/// - `check_charge`: an operation is sponsored exactly when its maximum cost is
///   within the account's cap and within what is left; then what is left falls
///   by that cost and nothing else changes; otherwise nothing changes, and the
///   refusal is an answer, not a revert. The answer has no context, so there is
///   no `postOp`, and no time range. Nothing of the operation is read but its
///   sender;
/// - `check_charge_twoOps`: two operations are never charged more than the
///   budget together, and the second is judged by what the first left;
/// - `check_isolation`: an account's operations are charged to it alone, and an
///   account that is not listed is sponsored for nothing but a cost of 0.
///
/// Who may ask:
/// - `check_onlyEntryPoint`: an operation is judged for the EntryPoint and not
///   for the owner or another caller, and nobody, the EntryPoint included, gets
///   `postOp` run; `check_onlyEntryPoint_anyCaller`: nor for any other address;
/// - `check_setSponsored`: exactly the owner lists an account; the budget and
///   the cap then are the ones given, not added to what was left, and another
///   account's stay;
/// - `check_onlyOwner`: nobody else moves the deposit or the stake, or passes
///   the ownership on; the owner's withdrawal asks the EntryPoint for the
///   address and the amount given.
///
/// The caller is this harness and the owner is any address, itself among them:
/// the contract compares the two, so that is any caller as well, and Kontrol does
/// not finish a call from any address. `check_onlyEntryPoint_anyCaller` has one,
/// and is Halmos's alone (`docs/FUZZING.md`).
///
/// SCOPE. The EntryPoint is a stand-in that writes down what it is asked: that
/// it charges the deposit no more than `maxCost`, and refuses an operation
/// whose paymaster answers 1, is its own (`Paymaster.t.sol` runs the real one).
contract AskedEntryPoint {
    uint256 public asked;
    address public to;
    uint256 public amount;

    function supportsInterface(bytes4) external pure returns (bool) {
        return true;
    }

    function judge(WhitelistPaymaster p, PackedUserOperation calldata op, bytes32 hash, uint256 maxCost)
        external
        returns (bytes memory context, uint256 validationData)
    {
        return p.validatePaymasterUserOp(op, hash, maxCost);
    }

    function finish(WhitelistPaymaster p, bytes calldata context, uint256 cost) external {
        p.postOp(IPaymaster.PostOpMode.opSucceeded, context, cost, 1);
    }

    function withdrawTo(address payable to_, uint256 amount_) external {
        asked++;
        (to, amount) = (to_, amount_);
    }

    function addStake(uint32) external payable {
        asked++;
    }

    function unlockStake() external {
        asked++;
    }

    function withdrawStake(address payable) external {
        asked++;
    }
}

contract PaymasterProof is Test {
    address internal constant OWNER = address(uint160(uint256(keccak256("the sponsor"))));

    AskedEntryPoint internal entryPoint;
    WhitelistPaymaster internal paymaster;

    function setUp() public {
        entryPoint = new AskedEntryPoint();
        paymaster = WhitelistPaymaster(deployed("WhitelistPaymaster", abi.encode(entryPoint, OWNER)));
    }

    /// The account's sponsorship is this, whoever set it and whatever was charged since.
    function _hold(address account, uint128 remaining, uint128 maxPerOp) internal {
        vm.store(
            address(paymaster),
            keccak256(abi.encode(account, uint256(1))), // sponsorships: slot 1, after the owner
            bytes32(uint256(remaining) | uint256(maxPerOp) << 128)
        );
        _assertHeld(account, remaining, maxPerOp);
    }

    /// The paymaster is this address's.
    function _own(address owner) internal {
        vm.store(address(paymaster), 0, bytes32(uint256(uint160(owner)))); // _owner: slot 0
        assert(paymaster.owner() == owner);
    }

    function _assertHeld(address account, uint256 remaining, uint256 maxPerOp) internal view {
        (uint128 left, uint128 cap) = paymaster.sponsorships(account);
        assert(left == remaining);
        assert(cap == maxPerOp);
        assert(paymaster.sponsored(account) == (remaining > 0));
    }

    /// Whether the EntryPoint is told to go on. A revert fails the proof: a refusal is an answer.
    function _judge(address sender, uint256 maxCost, bytes32 any) internal returns (bool) {
        PackedUserOperation memory op;
        op.sender = sender;
        op.nonce = uint256(any);
        op.accountGasLimits = any;
        op.preVerificationGas = uint256(any);
        op.gasFees = any;
        op.initCode = op.callData = op.paymasterAndData = op.signature = abi.encodePacked(any);
        (bool ok, bytes memory answer) =
            address(entryPoint).call(abi.encodeCall(AskedEntryPoint.judge, (paymaster, op, any, maxCost)));
        assert(ok);
        (bytes memory context, uint256 validationData) = abi.decode(answer, (bytes, uint256));
        assert(context.length == 0);
        assert(validationData <= 1);
        return validationData == 0;
    }

    // ---------------------------------------------------------- the charge

    function check_charge(address sender, uint128 remaining, uint128 maxPerOp, uint256 maxCost, bytes32 any) public {
        _hold(sender, remaining, maxPerOp);
        bool yes = _judge(sender, maxCost, any);
        assert(yes == (maxCost <= maxPerOp && maxCost <= remaining));
        _assertHeld(sender, yes ? remaining - maxCost : remaining, maxPerOp);
    }

    function check_charge_twoOps(address sender, uint128 budget, uint128 maxPerOp, uint256 a, uint256 b, bytes32 any)
        public
    {
        _hold(sender, budget, maxPerOp);
        uint256 charged;
        if (_judge(sender, a, any)) charged += a;
        if (_judge(sender, b, any)) charged += b;
        assert(charged <= budget);
        _assertHeld(sender, budget - charged, maxPerOp);
    }

    function check_isolation(address sender, address other, uint128 remaining, uint256 maxCost, bytes32 any) public {
        if (sender == other) return;
        _hold(other, remaining, remaining);
        assert(_judge(sender, maxCost, any) == (maxCost == 0)); // not listed
        _assertHeld(other, remaining, remaining);
        _hold(sender, 5, 5);
        assert(_judge(sender, maxCost, any) == (maxCost <= 5));
        _assertHeld(other, remaining, remaining);
    }

    // -------------------------------------------------------- who may ask

    function check_onlyEntryPoint(address owner, address sender, uint128 remaining, uint256 maxCost, bytes32 any)
        public
    {
        _own(owner);
        _assertNotJudged(address(this), sender, remaining, maxCost, any);
        (bool ok,) = address(entryPoint).call(
            abi.encodeCall(AskedEntryPoint.finish, (paymaster, abi.encodePacked(any), maxCost))
        );
        assert(!ok);
        _assertHeld(sender, remaining, remaining);
    }

    function check_onlyEntryPoint_anyCaller(
        address caller,
        address sender,
        uint128 remaining,
        uint256 maxCost,
        bytes32 any
    ) public {
        if (caller != address(entryPoint)) _assertNotJudged(caller, sender, remaining, maxCost, any);
    }

    function _assertNotJudged(address caller, address sender, uint128 remaining, uint256 maxCost, bytes32 any)
        internal
    {
        _hold(sender, remaining, remaining);
        PackedUserOperation memory op;
        op.sender = sender;
        vm.prank(caller);
        assert(!_ask(abi.encodeCall(paymaster.validatePaymasterUserOp, (op, any, maxCost))));
        vm.prank(caller);
        assert(!_ask(abi.encodeCall(paymaster.postOp, (IPaymaster.PostOpMode.opReverted, "", maxCost, 1))));
        _assertHeld(sender, remaining, remaining);
    }

    struct Listing {
        address owner;
        address account;
        address other;
        uint128 had;
        uint128 budget;
        uint128 maxPerOp;
    }

    function check_setSponsored(Listing calldata c) public {
        if (c.account == c.other) return;
        _own(c.owner);
        _hold(c.account, c.had, c.had);
        _hold(c.other, c.had, c.had);
        bool ok = _ask(abi.encodeCall(paymaster.setSponsored, (c.account, c.budget, c.maxPerOp)));
        assert(ok == (c.owner == address(this)));
        _assertHeld(c.account, ok ? c.budget : c.had, ok ? c.maxPerOp : c.had);
        _assertHeld(c.other, c.had, c.had);
    }

    function check_onlyOwner(address owner, address payable to, uint256 amount, uint32 delay) public {
        assert(paymaster.owner() == OWNER); // the one it was made for, and not who made it
        _own(owner);
        bool ok = _ask(abi.encodeCall(paymaster.withdrawTo, (to, amount)));
        assert(ok == (owner == address(this)));
        assert(entryPoint.asked() == (ok ? 1 : 0));
        assert(!ok || (entryPoint.to() == to && entryPoint.amount() == amount));
        if (ok) return;
        assert(!_ask(abi.encodeCall(paymaster.addStake, (delay))));
        assert(!_ask(abi.encodeCall(paymaster.unlockStake, ())));
        assert(!_ask(abi.encodeCall(paymaster.withdrawStake, (to))));
        assert(!_ask(abi.encodeCall(paymaster.transferOwnership, (to))));
        assert(!_ask(abi.encodeCall(paymaster.renounceOwnership, ())));
        assert(entryPoint.asked() == 0);
        assert(paymaster.owner() == owner);
    }

    /// Whether the paymaster did as it was asked.
    function _ask(bytes memory data) internal returns (bool ok) {
        (ok,) = address(paymaster).call(data);
    }
}
