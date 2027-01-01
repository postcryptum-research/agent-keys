// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {Test} from "forge-std/Test.sol";
import {Vm, VmSafe} from "forge-std/Vm.sol";

import {AgentPolicy} from "../src/AgentPolicy.sol";
import {deployPolicy} from "./PolicyParts.sol";
import {IAgentPolicy} from "../src/policy/IAgentPolicy.sol";
import {PolicyRecords} from "../src/policy/PolicyRecords.sol";
import {Paid} from "../src/policy/PolicyStorage.sol";
import {VenueCalls} from "../src/venues/VenueCalls.sol";
import {IVenueRefund} from "../src/venues/IVenueRefund.sol";
import {FuzzAccount} from "./PolicyFuzz.t.sol";
import {MockToken} from "./AgentPermission.t.sol";

import {Kernel} from "kernel/src/Kernel.sol";
import {PackedUserOperation} from "kernel/src/interfaces/PackedUserOperation.sol";
import {Execution} from "kernel/src/types/Structs.sol";
import {ExecMode} from "kernel/src/types/Types.sol";
import {ExecLib} from "kernel/src/utils/ExecLib.sol";
import {deployed} from "./Deployed.sol";

/// An account that calls whatever it is told to: in execution, the agent's
/// batch or anything a venue leads it to.
contract CallingAccount is FuzzAccount {
    function run(address target, bytes memory data) external {
        (bool ok, bytes memory answer) = target.call(data);
        if (!ok) {
            assembly ("memory-safe") {
                revert(add(answer, 0x20), mload(answer))
            }
        }
    }
}

/// A venue's decoder whose every word the test sets. The owner pinned its
/// code; what it answers is still nobody's promise.
contract RefundSaying is IVenueRefund {
    address public venue;
    address public immutable spender;
    address internal token;
    bytes32 internal name;
    bytes internal call;

    constructor(address venue_, address spender_) {
        (venue, spender) = (venue_, spender_);
    }

    function setVenue(address venue_) external {
        venue = venue_;
    }

    function setRefund(address token_, bytes32 name_, bytes calldata call_) external {
        (token, name, call) = (token_, name_, call_);
    }

    /// `order` is the token and the call's word: a call that takes what was approved.
    function judge(address, bytes calldata, bytes calldata order)
        external
        pure
        returns (address, uint256, uint48, uint48, bytes32)
    {
        (address token_, bytes32 what) = abi.decode(order, (address, bytes32));
        return (token_, VenueCalls.AS_APPROVED, VenueCalls.AS_APPROVED_MARK, 0, named(what));
    }

    /// What the order names, unless the test set something else.
    function refund(bytes calldata order) external view returns (address, bytes32, bytes memory) {
        if (token != address(0)) return (token, name, call);
        (address token_, bytes32 what) = abi.decode(order, (address, bytes32));
        return (token_, named(what), "refund");
    }

    /// The hash of the call that pays for `what`: the call is that word.
    function named(bytes32 what) public pure returns (bytes32) {
        return VenueCalls.digest(0, abi.encodePacked(what));
    }
}

/// A venue that does what the test says when it is asked for a refund.
contract Payback {
    error NotYet(uint256 until);

    MockToken internal token;
    address internal to;
    uint256 internal amount;
    bool internal refuses;
    address internal then_;
    bytes internal data;
    bool public answered;
    bytes public answer;
    address public caller;

    function pays(MockToken token_, address to_, uint256 amount_) external {
        (token, to, amount) = (token_, to_, amount_);
    }

    function setRefuses(bool refuses_) external {
        refuses = refuses_;
    }

    /// What it calls before it pays.
    function calls(address target, bytes calldata data_) external {
        (then_, data) = (target, data_);
    }

    fallback() external {
        caller = msg.sender;
        if (refuses) revert NotYet(77);
        if (then_ != address(0)) (answered, answer) = then_.call(data);
        if (amount != 0) token.transfer(to, amount);
    }
}

/// A token of a stranger's: every balance is higher each time it is read.
contract GrowingToken {
    function balanceOf(address) external view returns (uint256) {
        return type(uint256).max - gasleft();
    }
}

/// `AgentPolicy.venueReclaim` (#674): the policy asks a venue for a refund and
/// returns to the budget what the account received in that call, whatever the
/// venue and its decoder say. The policy is driven at its own interface, as
/// in `Totals`; `JobEscrow.t.sol` runs the same on a job escrow and Kernel.
contract VenueReclaimTest is Test {
    bytes32 internal constant ID = bytes32(bytes4(0x72636c6d)); // "rclm"
    bytes32 internal constant JOB = keccak256("a job's payment");
    bytes32 internal constant OTHER = keccak256("another job's payment");
    bytes internal constant CONFIG = "the owner's config for the venue";
    uint32 internal constant DAY = 1 days;
    uint48 internal constant W = 20_000;
    uint128 internal constant CAP = 100e6;
    uint128 internal constant BUDGET = 250e6;
    uint128 internal constant TOTAL = 900e6;

    bytes4 internal constant ERC20_APPROVE = 0x095ea7b3;

    IAgentPolicy internal policy;
    CallingAccount internal account;
    MockToken internal usd;
    MockToken internal eur;
    Payback internal venue;
    RefundSaying internal decoder;

    function setUp() public {
        policy = deployPolicy(deployed("SafeNonceAssert"));
        account = new CallingAccount();
        (usd, eur) = (new MockToken(), new MockToken());
        venue = new Payback();
        decoder = new RefundSaying(address(venue), address(0x5BE7));
        usd.mint(address(venue), 1e30);
        eur.mint(address(venue), 1e30);
        usd.mint(address(account), 1e12);
        _install(account, _mandate());
    }

    // --- the mandate ---

    /// The twenty-one-word form: a venue, two tokens, their totals.
    struct Mandate {
        address[] targets;
        bytes4[] selectors;
        uint128 maxValuePerOp;
        uint128 budget;
        uint48 validUntil;
        AgentPolicy.TokenCap[] tokens;
        uint48 validAfter;
        AgentPolicy.TokenPayees[] payees;
        uint32 period;
        AgentPolicy.Venue[] venues;
        AgentPolicy.IdCap[] ids;
        AgentPolicy.ShapeJudge[] shapes;
        AgentPolicy.NativeFace face;
        AgentPolicy.Predecessor carry;
        uint128 nativeTotal;
        AgentPolicy.TokenTotal[] tokenTotals;
        AgentPolicy.IdTotal[] idTotals;
    }

    function _mandate() internal view returns (Mandate memory m) {
        m.targets = new address[](4);
        m.selectors = new bytes4[](4);
        (m.targets[0], m.selectors[0]) = (address(usd), ERC20_APPROVE);
        (m.targets[1], m.selectors[1]) = (address(eur), ERC20_APPROVE);
        (m.targets[2], m.selectors[2]) = (address(policy), AgentPolicy.orderRegister.selector);
        (m.targets[3], m.selectors[3]) = (address(policy), IAgentPolicy.venueReclaim.selector);
        (m.maxValuePerOp, m.budget, m.validUntil, m.period) = (1 ether, 1 ether, 30_000 days, DAY);
        m.tokens = new AgentPolicy.TokenCap[](2);
        m.tokens[0] = AgentPolicy.TokenCap(address(usd), CAP, BUDGET, bytes32(0));
        m.tokens[1] = AgentPolicy.TokenCap(address(eur), CAP, BUDGET, bytes32(0));
        m.venues = new AgentPolicy.Venue[](1);
        m.venues[0] = AgentPolicy.Venue(address(decoder), address(decoder).codehash, keccak256(CONFIG));
        m.tokenTotals = new AgentPolicy.TokenTotal[](2);
        m.tokenTotals[0] = AgentPolicy.TokenTotal(address(usd), TOTAL);
        m.tokenTotals[1] = AgentPolicy.TokenTotal(address(eur), TOTAL);
    }

    /// The ten-word form, for a mandate without totals.
    function _asTen(Mandate memory m) internal pure returns (bytes memory) {
        return abi.encode(
            m.targets, m.selectors, m.maxValuePerOp, m.budget, m.validUntil, m.tokens, m.validAfter, m.payees, m.period, m.venues
        );
    }

    function _install(CallingAccount who, Mandate memory m) internal {
        bytes memory params = abi.encode(m);
        // drop the struct's own offset word
        assembly ("memory-safe") {
            let len := sub(mload(params), 32)
            params := add(params, 32)
            mstore(params, len)
        }
        who.install(policy, abi.encodePacked(ID, params));
    }

    // --- operations ---

    function _order(MockToken token, bytes32 what) internal pure returns (bytes memory) {
        return abi.encode(address(token), what);
    }

    /// An operation that pays for `what` at the venue: `amount` approved, the
    /// call registered, made, and the approval withdrawn.
    function _payment(MockToken token, bytes32 what, uint256 amount, uint48 period)
        internal
        view
        returns (PackedUserOperation memory op)
    {
        Execution[] memory legs = new Execution[](4);
        address spender = decoder.spender();
        legs[0] = Execution(address(token), 0, abi.encodeWithSelector(ERC20_APPROVE, spender, amount));
        legs[1] = Execution(
            address(policy), 0, abi.encodeCall(AgentPolicy.orderRegister, (address(decoder), CONFIG, _order(token, what)))
        );
        legs[2] = Execution(decoder.venue(), 0, abi.encodePacked(what));
        legs[3] = Execution(address(token), 0, abi.encodeWithSelector(ERC20_APPROVE, spender, uint256(0)));
        op.sender = address(account);
        op.callData =
            abi.encodeWithSelector(Kernel.execute.selector, ExecMode.wrap(bytes32(uint256(1) << 248)), ExecLib.encodeBatch(legs));
        op.signature = abi.encodePacked(period);
    }

    function _pay(MockToken token, bytes32 what, uint256 amount, uint48 period) internal {
        account.validate(policy, ID, _payment(token, what, amount, period));
    }

    function _call(MockToken token, bytes32 what) internal view returns (bytes memory) {
        return abi.encodeCall(IAgentPolicy.venueReclaim, (ID, address(decoder), _order(token, what)));
    }

    function _reclaim(MockToken token, bytes32 what) internal {
        account.run(address(policy), _call(token, what));
    }

    function _refused(bytes4 why, MockToken token, bytes32 what) internal {
        bytes memory call = _call(token, what);
        vm.expectRevert(why);
        account.run(address(policy), call);
    }

    // --- what is booked ---

    /// The period's count, the total, and the record of `what`.
    function _booked(MockToken token, uint256 spent, uint256 total) internal view {
        assertEq(policy.tokenLimit(address(account), ID, address(token)).spent, spent, "the period's count");
        (, uint128 totalSpent) = policy.tokenTotal(address(account), ID, address(token));
        assertEq(totalSpent, total, "the total");
    }

    function _recorded(MockToken token, bytes32 what) internal view returns (Paid memory) {
        return policy.venuePaid(address(account), ID, decoder.venue(), address(token), decoder.named(what));
    }

    function _record(MockToken token, bytes32 what, uint256 sum, uint256 part) internal view {
        Paid memory p = _recorded(token, what);
        assertEq(p.sum, sum, "charged and not returned");
        assertEq(p.part, part, "of the last period");
    }

    // --- what returns ---

    function test_reclaim_whatTheAccountReceived() public {
        _pay(usd, JOB, 100e6, W);
        _pay(usd, OTHER, 40e6, W);
        _booked(usd, 140e6, 140e6);
        _record(usd, JOB, 100e6, 100e6);
        venue.pays(usd, address(account), 100e6);
        uint256 before = usd.balanceOf(address(account));
        vm.expectEmit(address(policy));
        emit AgentPolicy.VenueReclaimed(address(account), ID, address(decoder), decoder.named(JOB), address(usd), 100e6);
        _reclaim(usd, JOB);
        assertEq(usd.balanceOf(address(account)), before + 100e6);
        assertEq(venue.caller(), address(policy), "the policy asks as itself");
        _booked(usd, 40e6, 40e6);
        _record(usd, JOB, 0, 0);
        _record(usd, OTHER, 40e6, 40e6);
        // once: the venue pays again, and nothing is left to return
        _refused(AgentPolicy.NothingPaid.selector, usd, JOB);
        _booked(usd, 40e6, 40e6);
    }

    /// Less than was charged: the rest stays charged, and stays recorded for
    /// what may still come. More than is left: what is left.
    function test_reclaim_inParts() public {
        _pay(usd, JOB, 100e6, W);
        venue.pays(usd, address(account), 30e6);
        _reclaim(usd, JOB);
        _booked(usd, 70e6, 70e6);
        _record(usd, JOB, 70e6, 70e6);
        _reclaim(usd, JOB);
        _record(usd, JOB, 40e6, 40e6);
        venue.pays(usd, address(account), 50e6);
        vm.expectEmit(address(policy));
        emit AgentPolicy.VenueReclaimed(address(account), ID, address(decoder), decoder.named(JOB), address(usd), 40e6);
        _reclaim(usd, JOB);
        _booked(usd, 0, 0);
        _record(usd, JOB, 0, 0);
    }

    /// Two payments of one job in one operation are both charged, and are one record.
    function test_reclaim_paidTwiceInOneOperation() public {
        address spender = decoder.spender();
        Execution[] memory legs = new Execution[](8);
        for (uint256 i; i < 8; i += 4) {
            legs[i] = Execution(address(usd), 0, abi.encodeWithSelector(ERC20_APPROVE, spender, i == 0 ? 10e6 : 15e6));
            legs[i + 1] = Execution(
                address(policy), 0, abi.encodeCall(AgentPolicy.orderRegister, (address(decoder), CONFIG, _order(usd, JOB)))
            );
            legs[i + 2] = Execution(decoder.venue(), 0, abi.encodePacked(JOB));
            legs[i + 3] = Execution(address(usd), 0, abi.encodeWithSelector(ERC20_APPROVE, spender, uint256(0)));
        }
        PackedUserOperation memory op;
        op.sender = address(account);
        op.callData =
            abi.encodeWithSelector(Kernel.execute.selector, ExecMode.wrap(bytes32(uint256(1) << 248)), ExecLib.encodeBatch(legs));
        op.signature = abi.encodePacked(W);
        account.validate(policy, ID, op);
        _booked(usd, 25e6, 25e6);
        _record(usd, JOB, 25e6, 25e6);
        venue.pays(usd, address(account), 100e6);
        _reclaim(usd, JOB);
        _booked(usd, 0, 0);
        _record(usd, JOB, 0, 0);
    }

    /// The venue's yes is nothing: only the balance is read.
    function test_reclaim_nothingCameBack() public {
        _pay(usd, JOB, 100e6, W);
        // it says yes and pays nothing
        _refused(AgentPolicy.NothingCameBack.selector, usd, JOB);
        // it pays somebody else
        venue.pays(usd, address(0xBEEF), 100e6);
        _refused(AgentPolicy.NothingCameBack.selector, usd, JOB);
        // it pays in another token
        venue.pays(eur, address(account), 100e6);
        _refused(AgentPolicy.NothingCameBack.selector, usd, JOB);
        // it takes instead: an allowance the owner left it
        vm.prank(address(account));
        usd.approve(address(venue), 10e6);
        venue.pays(usd, address(account), 0);
        venue.calls(address(usd), abi.encodeCall(MockToken.transferFrom, (address(account), address(venue), 10e6)));
        _refused(AgentPolicy.NothingCameBack.selector, usd, JOB);
        _booked(usd, 100e6, 100e6);
        _record(usd, JOB, 100e6, 100e6);
        // and of what it gives and takes in one call, the difference
        venue.pays(usd, address(account), 25e6);
        _reclaim(usd, JOB);
        _booked(usd, 85e6, 85e6);
    }

    /// The venue's refusal comes back as it is, and changes nothing.
    function test_reclaim_theVenueRefuses() public {
        _pay(usd, JOB, 100e6, W);
        venue.setRefuses(true);
        bytes memory call = _call(usd, JOB);
        vm.expectRevert(abi.encodeWithSelector(Payback.NotYet.selector, 77));
        account.run(address(policy), call);
        _booked(usd, 100e6, 100e6);
        _record(usd, JOB, 100e6, 100e6);
    }

    /// Nothing was charged under the name, or it was charged in another token.
    function test_reclaim_whatWasNotPaid() public {
        venue.pays(usd, address(account), 100e6);
        _refused(AgentPolicy.NothingPaid.selector, usd, JOB);
        _pay(eur, JOB, 100e6, W);
        _refused(AgentPolicy.NothingPaid.selector, usd, JOB);
        _refused(AgentPolicy.NothingPaid.selector, eur, OTHER);
        _booked(eur, 100e6, 100e6);
        // a decoder that names one payment and the token of another
        _pay(usd, OTHER, 50e6, W);
        decoder.setRefund(address(eur), decoder.named(OTHER), "refund");
        _refused(AgentPolicy.NothingPaid.selector, usd, OTHER);
        _booked(usd, 50e6, 50e6);
        _booked(eur, 100e6, 100e6);
    }

    /// The venue asked is the one the install read and the payment went to. A
    /// decoder that names another afterwards moves neither the call nor the
    /// record (#817): the other venue is not asked, and what it would pay
    /// returns nothing to the budget.
    function test_reclaim_atTheVenueOfTheInstall() public {
        _pay(usd, JOB, 100e6, W);
        Payback elsewhere = new Payback();
        usd.mint(address(elsewhere), 100e6);
        elsewhere.pays(usd, address(account), 100e6);
        decoder.setVenue(address(elsewhere));
        // the venue that was paid is asked, and pays nothing yet
        _refused(AgentPolicy.NothingCameBack.selector, usd, JOB);
        assertEq(elsewhere.caller(), address(0), "the other venue is not asked");
        _booked(usd, 100e6, 100e6);
        venue.pays(usd, address(account), 100e6);
        _reclaim(usd, JOB);
        assertEq(venue.caller(), address(policy));
        assertEq(elsewhere.caller(), address(0), "the other venue is not asked");
        _booked(usd, 0, 0);
        // the same name at another venue is another payment, and none was made there
        assertEq(policy.venuePaid(address(account), ID, address(elsewhere), address(usd), decoder.named(JOB)).sum, 0);
    }

    // --- the periods ---

    /// A refund in a later period: the budget of that period paid none of it,
    /// and gets none. The total spans the periods.
    function test_reclaim_inALaterPeriod() public {
        _pay(usd, JOB, 100e6, W);
        _pay(usd, OTHER, 30e6, W + 1);
        _booked(usd, 30e6, 130e6);
        venue.pays(usd, address(account), 60e6);
        _reclaim(usd, JOB);
        _booked(usd, 30e6, 70e6);
        _record(usd, JOB, 40e6, 40e6);
        _reclaim(usd, JOB);
        _booked(usd, 30e6, 30e6);
        _record(usd, JOB, 0, 0);
    }

    /// One thing paid in two periods, as when the first payment's execution
    /// reverted: a charge of a new period starts the part anew, and no more
    /// than the part returns to the period's budget.
    function test_reclaim_paidInTwoPeriods() public {
        _pay(usd, JOB, 100e6, W);
        _pay(usd, JOB, 40e6, W + 1);
        _record(usd, JOB, 140e6, 40e6);
        _pay(usd, OTHER, 25e6, W + 1);
        _booked(usd, 65e6, 165e6);
        venue.pays(usd, address(account), 100e6);
        _reclaim(usd, JOB);
        _booked(usd, 25e6, 65e6);
        _record(usd, JOB, 40e6, 0);
        // what is left is of the period that is over
        _reclaim(usd, JOB);
        _booked(usd, 25e6, 25e6);
        _record(usd, JOB, 0, 0);
        // paid twice in one period it is one part
        _pay(usd, JOB, 10e6, W + 1);
        _pay(usd, JOB, 15e6, W + 1);
        _record(usd, JOB, 25e6, 25e6);
        assertEq(_recorded(usd, JOB).chargedIn, W + 2, "the period plus one");
    }

    // --- who may ask, and of whom ---

    function test_reclaim_onlyAVenueOfTheMandateAsPinned() public {
        _pay(usd, JOB, 100e6, W);
        venue.pays(usd, address(account), 100e6);
        // nobody but the account
        bytes memory call = _call(usd, JOB);
        vm.expectRevert(AgentPolicy.VenueUnavailable.selector);
        IAgentPolicy(address(policy)).venueReclaim(ID, address(decoder), _order(usd, JOB));
        // a decoder of the same code that the mandate does not name
        RefundSaying another = new RefundSaying(address(venue), address(0x5BE7));
        vm.expectRevert(AgentPolicy.VenueUnavailable.selector);
        account.run(
            address(policy), abi.encodeCall(IAgentPolicy.venueReclaim, (ID, address(another), _order(usd, JOB)))
        );
        // paused, by the owner here
        account.run(address(policy), abi.encodeCall(IAgentPolicy.pause, (address(account), ID, address(decoder), true)));
        _refused(AgentPolicy.VenueUnavailable.selector, usd, JOB);
        account.run(address(policy), abi.encodeCall(IAgentPolicy.pause, (address(account), ID, address(decoder), false)));
        // its code is not the pinned code
        bytes memory code = address(decoder).code;
        vm.etch(address(decoder), address(new RefundSaying(address(venue), address(0xE15E))).code);
        vm.expectRevert(AgentPolicy.VenueUnavailable.selector);
        account.run(address(policy), call);
        vm.etch(address(decoder), code);
        _booked(usd, 100e6, 100e6);
        // the control
        _reclaim(usd, JOB);
        _booked(usd, 0, 0);
    }

    /// The part by itself holds no mandate.
    function test_reclaim_thePartAlone() public {
        PolicyRecords part = PolicyRecords(policy.RECORDS());
        bytes memory call = _call(usd, JOB);
        vm.expectRevert(AgentPolicy.VenueUnavailable.selector);
        account.run(address(part), call);
    }

    /// What an ended installation paid returns to no other.
    function test_reclaim_notUnderALaterInstallation() public {
        _pay(usd, JOB, 100e6, W);
        venue.pays(usd, address(account), 100e6);
        account.uninstall(policy, ID);
        _refused(AgentPolicy.VenueUnavailable.selector, usd, JOB);
        _install(account, _mandate());
        _refused(AgentPolicy.NothingPaid.selector, usd, JOB);
        _booked(usd, 0, 0);
    }

    // --- a venue that calls back ---

    /// A refund inside a refund would count the inner one's tokens twice. The
    /// inner is refused, and the outer goes on.
    function test_reclaim_oneAtATime() public {
        _pay(usd, JOB, 60e6, W);
        _pay(usd, OTHER, 60e6, W);
        venue.pays(usd, address(account), 60e6);
        bytes32[2] memory inner = [OTHER, JOB];
        for (uint256 i; i < 2; i++) {
            uint256 snapshot = vm.snapshotState();
            venue.calls(address(account), abi.encodeCall(CallingAccount.run, (address(policy), _call(usd, inner[i]))));
            _reclaim(usd, JOB);
            assertFalse(venue.answered(), "the inner one is refused");
            assertEq(venue.answer(), abi.encodeWithSelector(AgentPolicy.VenueUnavailable.selector));
            _booked(usd, 60e6, 60e6);
            _record(usd, JOB, 0, 0);
            _record(usd, OTHER, 60e6, 60e6);
            vm.revertToState(snapshot);
        }
        // one after the other in one transaction, both
        _reclaim(usd, JOB);
        _reclaim(usd, OTHER);
        _booked(usd, 0, 0);
    }

    /// The policy makes a call its caller's decoder names, and any account may
    /// name a decoder, and a token that says what it likes. The call is the
    /// policy's own, and the policy has no mandate, no allowance and no say
    /// over anybody's: a stranger who has it call the account's token reaches
    /// nothing of the account's. The policy itself is never the venue: install
    /// refuses it, and a decoder that names it afterwards is not asked again
    /// (#817), so the four calls of the policy below go to the token, which
    /// has none of them.
    function test_reclaim_theCallCarriesNoRight() public {
        _pay(usd, JOB, 100e6, W);
        vm.prank(address(account));
        usd.approve(address(venue), 1);
        CallingAccount stranger = new CallingAccount();
        RefundSaying theirs = new RefundSaying(address(usd), address(0x5BE7));
        MockToken growing = MockToken(address(new GrowingToken()));
        Mandate memory m = _mandate();
        // it does not limit the account's token, so the account's token may be its venue
        (m.targets[0], m.targets[1]) = (address(eur), address(growing));
        m.tokens[0].token = m.tokenTotals[0].token = address(eur);
        m.tokens[1].token = m.tokenTotals[1].token = address(growing);
        m.venues[0] = AgentPolicy.Venue(address(theirs), address(theirs).codehash, keccak256(CONFIG));
        _install(stranger, m);
        RefundSaying ours = decoder;
        bytes[6] memory calls = [
            abi.encodeCall(IAgentPolicy.pause, (address(account), ID, address(ours), true)),
            abi.encodeCall(IAgentPolicy.setGuardian, (ID, address(stranger))),
            abi.encodeCall(AgentPolicy.onUninstall, (abi.encodePacked(ID))),
            abi.encodeCall(IAgentPolicy.venueReclaim, (ID, address(ours), _order(usd, JOB))),
            abi.encodeCall(MockToken.transferFrom, (address(account), address(stranger), 1)),
            abi.encodeCall(MockToken.approve, (address(stranger), 1))
        ];
        for (uint256 i; i < calls.length; i++) {
            theirs.setVenue(address(usd));
            decoder = theirs;
            stranger.validate(policy, ID, _payment(growing, bytes32(i), 1, W));
            decoder = ours;
            theirs.setVenue(i < 4 ? address(policy) : address(usd));
            theirs.setRefund(address(growing), theirs.named(bytes32(i)), calls[i]);
            try stranger.run(
                address(policy), abi.encodeCall(IAgentPolicy.venueReclaim, (ID, address(theirs), _order(growing, bytes32(i))))
            ) {
                assertEq(i, 5, "only what the policy may do for itself");
            } catch {}
        }
        _booked(usd, 100e6, 100e6);
        _record(usd, JOB, 100e6, 100e6);
        assertEq(policy.guardian(address(account), ID), address(0));
        assertFalse(policy.paused(address(account), ID, address(ours)));
        assertTrue(policy.isAllowed(address(account), ID, address(usd), ERC20_APPROVE), "still installed");
        assertEq(usd.balanceOf(address(stranger)), 0);
        // the approval went through: a token sent to the policy by mistake is anyone's
        assertEq(usd.allowance(address(policy), address(stranger)), 1);
        venue.pays(usd, address(account), 100e6);
        _reclaim(usd, JOB);
        _booked(usd, 0, 0);
    }

    // --- the bounds ---

    /// A sum that does not fit is refused, not cut.
    function test_reclaim_aSumThatDoesNotFit() public {
        Mandate memory m = _mandate();
        m.tokens[0] = AgentPolicy.TokenCap(address(usd), type(uint128).max, type(uint128).max, bytes32(0));
        account.uninstall(policy, ID);
        account.install(policy, abi.encodePacked(ID, _asTen(m)));
        _pay(usd, JOB, type(uint128).max, W);
        PackedUserOperation memory op = _payment(usd, JOB, 1, W + 1);
        vm.expectRevert(FuzzAccount.Refused.selector);
        account.validate(policy, ID, op);
        _record(usd, JOB, type(uint128).max, type(uint128).max);
        // another thing is another record
        _pay(usd, OTHER, 1, W + 1);
        venue.pays(usd, address(account), 1);
        _reclaim(usd, JOB);
        _pay(usd, JOB, 1, W + 1);
        _record(usd, JOB, type(uint128).max, 1);
    }

    /// In the mandate's native face a charge was booked in both units, and
    /// both come back, each by its own period.
    function test_reclaim_inTheNativeFace() public {
        Mandate memory m = _mandate();
        // six decimals: a unit of the face is 1e12 of the native token
        m.face = AgentPolicy.NativeFace(address(usd), 6);
        (m.maxValuePerOp, m.budget, m.nativeTotal) = (200 ether, 300 ether, 1000 ether);
        account.uninstall(policy, ID);
        _install(account, m);
        _pay(usd, JOB, 100e6, W);
        _pay(usd, OTHER, 20e6, W);
        assertEq(_native(), 120 ether);
        assertEq(_nativeTotal(), 120 ether);
        venue.pays(usd, address(account), 30e6);
        _reclaim(usd, JOB);
        assertEq(_native(), 90 ether);
        assertEq(_nativeTotal(), 90 ether);
        _booked(usd, 90e6, 90e6);
        // in the next period the totals alone
        _pay(usd, OTHER, 5e6, W + 1);
        _reclaim(usd, JOB);
        assertEq(_native(), 5 ether);
        assertEq(_nativeTotal(), 65 ether);
        _booked(usd, 5e6, 65e6);
        // paid in both periods: the count gets this one's part, the total all of it
        _pay(usd, JOB, 10e6, W + 1);
        _reclaim(usd, JOB);
        assertEq(_native(), 5 ether);
        assertEq(_nativeTotal(), 45 ether);
        _booked(usd, 5e6, 45e6);
    }

    function _native() internal view returns (uint128 spent) {
        (,,,, spent,) = policy.configs(address(account), ID);
    }

    function _nativeTotal() internal view returns (uint128 spent) {
        (, spent) = policy.total(address(account), ID);
    }

    /// Whom the policy calls by CALL: nobody while it validates a payment, and
    /// for a refund the venue alone, once, with what the decoder names and no
    /// value.
    function test_reclaim_theRefundIsThePolicysOnlyCall() public {
        PackedUserOperation memory op = _payment(usd, JOB, 100e6, W);
        vm.startStateDiffRecording();
        account.validate(policy, ID, op);
        assertEq(_calledByThePolicy(vm.stopAndReturnStateDiff()).length, 0, "a call in validation");

        venue.pays(usd, address(account), 100e6);
        (,, bytes memory asked) = decoder.refund(_order(usd, JOB));
        vm.startStateDiffRecording();
        _reclaim(usd, JOB);
        Vm.AccountAccess[] memory calls = _calledByThePolicy(vm.stopAndReturnStateDiff());
        assertEq(calls.length, 1);
        assertEq(calls[0].account, address(venue));
        assertEq(calls[0].data, asked);
        assertEq(calls[0].value, 0);
    }

    function _calledByThePolicy(Vm.AccountAccess[] memory accesses)
        internal
        view
        returns (Vm.AccountAccess[] memory calls)
    {
        uint256 n;
        calls = new Vm.AccountAccess[](accesses.length);
        for (uint256 i; i < accesses.length; i++) {
            if (accesses[i].accessor == address(policy) && accesses[i].kind == VmSafe.AccountAccessKind.Call) {
                calls[n++] = accesses[i];
            }
        }
        assembly {
            mstore(calls, n)
        }
    }

    // --- any history, against the rules written out ---

    /// What the ledger must hold, by the rules as they are written: one count
    /// per period, one total, and a record of each of two jobs.
    struct Book {
        uint48 period;
        uint256 spent;
        uint256 total;
        uint256[2] sum;
        uint256[2] part;
        uint48[2] chargedIn;
        uint256 out;
        uint256 back;
    }

    function testFuzz_reclaim_anyHistory(uint256 seed) public {
        Book memory b;
        b.period = W;
        uint48 now_ = W;
        for (uint256 step; step < 24; step++) {
            seed = uint256(keccak256(abi.encode(seed)));
            uint256 job = (seed >> 8) % 2;
            bytes32 what = job == 0 ? JOB : OTHER;
            uint256 amount = 1 + (seed >> 16) % CAP;
            if (seed % 5 == 0) now_ += 1;
            if (seed % 2 == 0) {
                uint256 spent = now_ == b.period ? b.spent : 0;
                bool fits = spent + amount <= BUDGET && b.total + amount <= TOTAL;
                try account.validate(policy, ID, _payment(usd, what, amount, now_)) {
                    assertTrue(fits, "past a limit");
                    (b.period, b.spent) = (now_, spent + amount);
                    b.total += amount;
                    b.part[job] = b.chargedIn[job] == now_ ? b.part[job] + amount : amount;
                    (b.sum[job], b.chargedIn[job]) = (b.sum[job] + amount, now_);
                    b.out += amount;
                } catch {
                    assertFalse(fits, "within the limits");
                }
            } else {
                venue.pays(usd, address(account), amount);
                try account.run(address(policy), _call(usd, what)) {
                    uint256 value = amount < b.sum[job] ? amount : b.sum[job];
                    assertGt(value, 0, "something was left");
                    uint256 part = value < b.part[job] ? value : b.part[job];
                    b.sum[job] -= value;
                    b.part[job] -= part;
                    if (b.chargedIn[job] == b.period) b.spent -= part;
                    b.total -= value;
                    b.back += value;
                } catch {
                    assertEq(b.sum[job], 0, "nothing was left");
                }
            }
            _booked(usd, b.spent, b.total);
            _record(usd, JOB, b.sum[0], b.part[0]);
            _record(usd, OTHER, b.sum[1], b.part[1]);
            assertLe(b.part[0], b.sum[0]);
            assertLe(b.part[1], b.sum[1]);
            // what is counted is what went out less what was measured coming back
            assertEq(b.total, b.out - b.back);
            assertEq(b.sum[0] + b.sum[1], b.total);
        }
    }
}
