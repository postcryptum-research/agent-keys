// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {Test} from "forge-std/Test.sol";

import {AgentPolicy} from "../src/AgentPolicy.sol";
import {PLAIN_ENTRY, deployPolicy} from "./PolicyParts.sol";
import {IAgentPolicy} from "../src/policy/IAgentPolicy.sol";
import {PayeesFor} from "./PayeesFor.sol";
import {SafeNonceAssert} from "../src/SafeNonceAssert.sol";
import {VenueCalls} from "../src/venues/VenueCalls.sol";
import {FuzzAccount, SettledNonces} from "./PolicyFuzz.t.sol";
import {GasSweep} from "./GasSweep.sol";
import {SayingDecoder} from "./VenueCallPairing.t.sol";

import {Kernel} from "kernel/src/Kernel.sol";
import {PackedUserOperation} from "kernel/src/interfaces/PackedUserOperation.sol";
import {Execution} from "kernel/src/types/Structs.sol";
import {ExecMode} from "kernel/src/types/Types.sol";
import {ExecLib} from "kernel/src/utils/ExecLib.sol";
import {deployed} from "./Deployed.sol";

/// A predecessor that answers whatever the test sets, its totals included
/// (#470). A predecessor the owner pinned by code hash can only answer
/// numbers, and no number may refuse less than a fresh start.
contract TotalsPredecessor {
    uint32 internal period_;
    uint128 internal total;
    uint128 internal totalSpent;
    uint128 internal tokenTotal;
    uint128 internal tokenTotalSpent;
    /// Turns of an empty loop before an answer for a total: what makes it a heavy one
    uint256 internal spins;

    function set(uint32 p, uint128 t, uint128 ts, uint128 tt, uint128 tts) external {
        (period_, total, totalSpent, tokenTotal, tokenTotalSpent) = (p, t, ts, tt, tts);
    }

    function setSpins(uint256 spins_) external {
        spins = spins_;
    }

    function spentBefore(address, bytes32, uint32) external view returns (uint32, uint128, uint48, address, uint8) {
        return (period_, 0, 0, address(0), 0);
    }

    function tokenSpentBefore(address, bytes32, uint32, address) external pure returns (uint128, uint48) {
        return (0, 0);
    }

    function totalSpentBefore(address, bytes32, uint32) external view returns (uint128, uint128) {
        for (uint256 i = spins; i != 0; i--) {}
        return (total, totalSpent);
    }

    function tokenTotalSpentBefore(address, bytes32, uint32, address) external view returns (uint128, uint128) {
        for (uint256 i = spins; i != 0; i--) {}
        return (tokenTotal, tokenTotalSpent);
    }
}

/// A total over a mandate's whole life beside its budget per period (#470):
/// the twenty-one-word form, every charge path that adds to a budget adding
/// to its total, the return of an x402 reclaim, and the carry of a total
/// from an ended installation (#287). The policy is driven at its own
/// interface, as in `CarryOver`: a refusal reverts, and no gas is charged
/// unless an operation says so. Each operation names the period it is for.
contract TotalsTest is Test, GasSweep {
    bytes32 internal constant OLD = bytes32(bytes4(0x6f6c6431)); // "old1"
    bytes32 internal constant NEW = bytes32(bytes4(0x6e657731)); // "new1"
    address internal constant COUNTER = address(0xC0);
    address internal constant TOKEN = address(0x70C3);
    address internal constant OTHER_TOKEN = address(0x70C4);
    address internal constant IDS = address(0x6909);
    uint256 internal constant ID = 7;
    address internal constant PAYEE = address(0x1001);
    address internal constant VENUE = address(0x7E57);
    address internal constant SPENDER = address(0x5BE7);
    uint32 internal constant DAY = 1 days;
    uint48 internal constant UNTIL = 30_000 days;
    /// The period the operations name first: a day of late 2024
    uint48 internal constant W = 20_000;
    bytes32 internal constant DOMAIN = keccak256("the token's domain");
    bytes internal constant CONFIG = "the owner's config for the venue";

    uint128 internal constant CAP = 1 ether;
    uint128 internal constant BUDGET = 1.5 ether;
    uint128 internal constant TOTAL = 4 ether;
    uint128 internal constant TOKEN_CAP = 100e6;
    uint128 internal constant TOKEN_BUDGET = 150e6;
    uint128 internal constant TOKEN_TOTAL = 400e6;
    uint128 internal constant ID_CAP = 10;
    uint128 internal constant ID_BUDGET = 15;
    uint128 internal constant ID_TOTAL = 40;

    bytes4 internal constant ERC20_TRANSFER = 0xa9059cbb;
    bytes4 internal constant ERC20_APPROVE = 0x095ea7b3;
    bytes4 internal constant ERC6909_TRANSFER = 0x095bcdb6;

    IAgentPolicy internal first;
    IAgentPolicy internal second;
    FuzzAccount internal account;
    SayingDecoder internal decoder;

    function setUp() public {
        SafeNonceAssert nonceAssert = SafeNonceAssert(deployed("SafeNonceAssert"));
        first = deployPolicy(address(nonceAssert));
        second = deployPolicy(address(nonceAssert));
        account = new FuzzAccount();
        decoder = new SayingDecoder(VENUE, SPENDER);
        // x402Reclaim asks the token whether a nonce was used
        vm.etch(TOKEN, address(new SettledNonces()).code);
    }

    // --- the mandates ---

    /// The twenty-one-word form: the eighteen words, then the totals.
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

    /// The eleven-word form, for a mandate without totals.
    struct Mandate11 {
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
    }

    /// The fourteen-word form, for a native face without a carry.
    struct Mandate14 {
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
    }

    /// The eighteen-word form, for a carry without totals.
    struct Mandate18 {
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
    }

    /// Value to the counter, the token's `transfer` and `approve`, the id's
    /// `transfer`, x402 and orders on `p`, a venue; and a total for each of
    /// the three budgets.
    function _mandate(IAgentPolicy p) internal view returns (Mandate memory m) {
        m.targets = new address[](6);
        m.selectors = new bytes4[](6);
        (m.targets[0], m.selectors[0]) = (COUNTER, bytes4(0));
        (m.targets[1], m.selectors[1]) = (TOKEN, ERC20_TRANSFER);
        (m.targets[2], m.selectors[2]) = (TOKEN, ERC20_APPROVE);
        (m.targets[3], m.selectors[3]) = (IDS, ERC6909_TRANSFER);
        (m.targets[4], m.selectors[4]) = (address(p), AgentPolicy.x402Authorize.selector);
        (m.targets[5], m.selectors[5]) = (address(p), AgentPolicy.orderRegister.selector);
        (m.maxValuePerOp, m.budget, m.validUntil, m.period) = (CAP, BUDGET, UNTIL, DAY);
        m.tokens = new AgentPolicy.TokenCap[](1);
        m.tokens[0] = AgentPolicy.TokenCap(TOKEN, TOKEN_CAP, TOKEN_BUDGET, DOMAIN);
        // the agent transfers the token: it is paid to a list (#514)
        m.payees = new AgentPolicy.TokenPayees[](2);
        m.payees[0].token = TOKEN;
        m.payees[0].payees = new address[](1);
        m.payees[0].payees[0] = PAYEE;
        m.ids = new AgentPolicy.IdCap[](1);
        m.ids[0] = AgentPolicy.IdCap(IDS, ID, ID_CAP, ID_BUDGET);
        // and so is the id (#514), under its `idAsset`
        m.payees[1].token = PayeesFor.idAsset(IDS, ID);
        m.payees[1].payees = m.payees[0].payees;
        m.venues = new AgentPolicy.Venue[](1);
        m.venues[0] = AgentPolicy.Venue(address(decoder), address(decoder).codehash, keccak256(CONFIG));
        m.nativeTotal = TOTAL;
        m.tokenTotals = new AgentPolicy.TokenTotal[](1);
        m.tokenTotals[0] = AgentPolicy.TokenTotal(TOKEN, TOKEN_TOTAL);
        m.idTotals = new AgentPolicy.IdTotal[](1);
        m.idTotals[0] = AgentPolicy.IdTotal(IDS, ID, ID_TOTAL);
    }

    /// `_mandate` with its token paid to nobody (#514): no transfer of it and
    /// no x402 in it, so no payee list, and a venue may sell it and a spender
    /// it approves may take it, as a venue's mandate has it.
    function _paidToNobody(IAgentPolicy p) internal view returns (Mandate memory m) {
        m = _mandate(p);
        // the id keeps its list
        AgentPolicy.TokenPayees memory id = m.payees[1];
        m.payees = new AgentPolicy.TokenPayees[](1);
        m.payees[0] = id;
        m.tokens[0].domainSeparator = bytes32(0);
        (m.targets[1], m.selectors[1]) = (COUNTER, bytes4(0xd09de08a));
        (m.targets[4], m.selectors[4]) = (address(p), IAgentPolicy.x402Reclaim.selector);
    }

    /// `abi.encode` of a struct is an offset word and then its parameters
    function _params(bytes memory encoded) internal pure returns (bytes memory params) {
        params = encoded;
        assembly ("memory-safe") {
            let len := sub(mload(params), 32)
            params := add(params, 32)
            mstore(params, len)
        }
    }

    function _as21(Mandate memory m) internal pure returns (bytes memory) {
        return _params(abi.encode(m));
    }

    function _as11(Mandate memory m) internal pure returns (bytes memory) {
        return _params(
            abi.encode(
                Mandate11(
                    m.targets, m.selectors, m.maxValuePerOp, m.budget, m.validUntil, m.tokens, m.validAfter, m.payees, m.period, m.venues, m.ids
                )
            )
        );
    }

    function _as14(Mandate memory m) internal pure returns (bytes memory) {
        return _params(
            abi.encode(
                Mandate14(
                    m.targets,
                    m.selectors,
                    m.maxValuePerOp,
                    m.budget,
                    m.validUntil,
                    m.tokens,
                    m.validAfter,
                    m.payees,
                    m.period,
                    m.venues,
                    m.ids,
                    m.shapes,
                    m.face
                )
            )
        );
    }

    function _as18(Mandate memory m) internal pure returns (bytes memory) {
        return _params(
            abi.encode(
                Mandate18(
                    m.targets,
                    m.selectors,
                    m.maxValuePerOp,
                    m.budget,
                    m.validUntil,
                    m.tokens,
                    m.validAfter,
                    m.payees,
                    m.period,
                    m.venues,
                    m.ids,
                    m.shapes,
                    m.face,
                    m.carry
                )
            )
        );
    }

    function _install(IAgentPolicy p, bytes32 id, bytes memory params) internal {
        account.install(p, abi.encodePacked(id, params));
    }

    function _installs(IAgentPolicy p, bytes32 id, bytes memory params) internal returns (bool ok) {
        try account.install(p, abi.encodePacked(id, params)) {
            ok = true;
        } catch {}
    }

    function _refused(IAgentPolicy p, bytes32 id, bytes memory params) internal {
        vm.expectRevert(AgentPolicy.InvalidConfig.selector);
        account.install(p, abi.encodePacked(id, params));
    }

    // --- operations ---

    function _single(uint48 period, address target, uint256 value, bytes memory data)
        internal
        view
        returns (PackedUserOperation memory op)
    {
        op.sender = address(account);
        op.callData =
            abi.encodeWithSelector(Kernel.execute.selector, ExecMode.wrap(bytes32(0)), ExecLib.encodeSingle(target, value, data));
        op.signature = abi.encodePacked(period);
    }

    function _batch(uint48 period, Execution[] memory legs) internal view returns (PackedUserOperation memory op) {
        op.sender = address(account);
        op.callData =
            abi.encodeWithSelector(Kernel.execute.selector, ExecMode.wrap(bytes32(uint256(1) << 248)), ExecLib.encodeBatch(legs));
        op.signature = abi.encodePacked(period);
    }

    function _native(uint48 period, uint256 value) internal view returns (PackedUserOperation memory) {
        return _single(period, COUNTER, value, "");
    }

    function _token(uint48 period, uint256 amount) internal view returns (PackedUserOperation memory) {
        return _single(period, TOKEN, 0, abi.encodeWithSelector(ERC20_TRANSFER, PAYEE, amount));
    }

    function _id(uint48 period, uint256 amount) internal view returns (PackedUserOperation memory) {
        return _single(period, IDS, 0, abi.encodeWithSelector(ERC6909_TRANSFER, PAYEE, ID, amount));
    }

    /// An allowance granted and withdrawn in one operation: charged as a transfer
    function _allowance(uint48 period, uint256 amount) internal view returns (PackedUserOperation memory) {
        Execution[] memory legs = new Execution[](2);
        legs[0] = Execution(TOKEN, 0, abi.encodeWithSelector(ERC20_APPROVE, SPENDER, amount));
        legs[1] = Execution(TOKEN, 0, abi.encodeWithSelector(ERC20_APPROVE, SPENDER, uint256(0)));
        return _batch(period, legs);
    }

    /// The last second a registration in `period` may be used in, plus one
    function _end(uint48 period) internal pure returns (uint256) {
        return (uint256(period) + 1) * DAY;
    }

    function _x402(IAgentPolicy p, uint48 period, uint256 value, bytes32 nonce) internal view returns (PackedUserOperation memory) {
        return _single(
            period,
            address(p),
            0,
            abi.encodeCall(AgentPolicy.x402Authorize, (TOKEN, address(account), PAYEE, value, 0, _end(period), nonce))
        );
    }

    /// Two authorizations of `value` in one operation
    function _x402Pair(IAgentPolicy p, uint48 period, uint256 value, bytes32 nonce1, bytes32 nonce2)
        internal
        view
        returns (PackedUserOperation memory)
    {
        Execution[] memory legs = new Execution[](2);
        legs[0] = Execution(
            address(p), 0, abi.encodeCall(AgentPolicy.x402Authorize, (TOKEN, address(account), PAYEE, value, 0, _end(period), nonce1))
        );
        legs[1] = Execution(
            address(p), 0, abi.encodeCall(AgentPolicy.x402Authorize, (TOKEN, address(account), PAYEE, value, 0, _end(period), nonce2))
        );
        return _batch(period, legs);
    }

    /// An order the saying decoder prices at `mostSold` of the token
    function _order(IAgentPolicy p, uint48 period, uint256 mostSold, bytes32 digest)
        internal
        view
        returns (PackedUserOperation memory)
    {
        bytes memory order = abi.encode(uint256(0), bytes(""), TOKEN, mostSold, uint48(0), uint48(_end(period) - 1), digest);
        return _single(period, address(p), 0, abi.encodeCall(AgentPolicy.orderRegister, (address(decoder), CONFIG, order)));
    }

    /// A call at the venue the saying decoder prices at `mostSold`: the
    /// registration, then the call itself
    function _pricedCall(IAgentPolicy p, uint48 period, uint256 mostSold) internal view returns (PackedUserOperation memory) {
        bytes memory call = hex"c0ffee00";
        bytes memory order = abi.encode(uint256(0), call, TOKEN, mostSold, uint48(0), uint48(0), bytes32(0));
        Execution[] memory legs = new Execution[](2);
        legs[0] = Execution(address(p), 0, abi.encodeCall(AgentPolicy.orderRegister, (address(decoder), CONFIG, order)));
        legs[1] = Execution(VENUE, 0, call);
        return _batch(period, legs);
    }

    function _accepts(IAgentPolicy p, bytes32 id, PackedUserOperation memory op) internal returns (bool ok) {
        try account.validate(p, id, op) {
            ok = true;
        } catch {}
    }

    function _reclaims(IAgentPolicy p, bytes32 id, uint48 period, uint256 value, bytes32 nonce) internal returns (bool ok) {
        try account.reclaim(p, id, TOKEN, PAYEE, value, _end(period), nonce) {
            ok = true;
        } catch {}
    }

    // --- what the views read ---

    function _nativeTotalSpent(IAgentPolicy p, bytes32 id) internal view returns (uint128 s) {
        (, s) = p.total(address(account), id);
    }

    function _tokenTotalSpent(IAgentPolicy p, bytes32 id) internal view returns (uint128 s) {
        (, s) = p.tokenTotal(address(account), id, TOKEN);
    }

    function _idTotalSpent(IAgentPolicy p, bytes32 id) internal view returns (uint128 s) {
        (, s) = p.idTotal(address(account), id, IDS, ID);
    }

    function _tokenSpent(IAgentPolicy p, bytes32 id) internal view returns (uint128) {
        return p.tokenLimit(address(account), id, TOKEN).spent;
    }

    // --- the form ---

    /// The totals installed, as the views answer them; the budgets per period
    /// and every other limit as in the shorter forms.
    function test_installsTheTotals() public {
        _install(first, NEW, _as21(_mandate(first)));
        (uint128 total, uint128 spent) = first.total(address(account), NEW);
        assertEq(total, TOTAL);
        assertEq(spent, 0);
        (total, spent) = first.tokenTotal(address(account), NEW, TOKEN);
        assertEq(total, TOKEN_TOTAL);
        assertEq(spent, 0);
        (total, spent) = first.idTotal(address(account), NEW, IDS, ID);
        assertEq(total, ID_TOTAL);
        assertEq(spent, 0);
        (,,, uint128 budget,,) = first.configs(address(account), NEW);
        assertEq(budget, BUDGET);
        (uint32 seconds_,) = first.period(address(account), NEW);
        assertEq(seconds_, DAY);
        assertEq(first.tokenLimit(address(account), NEW, TOKEN).domainSeparator, DOMAIN);
        // a token without a total reads none
        (total, spent) = first.tokenTotal(address(account), NEW, OTHER_TOKEN);
        assertEq(total + spent, 0);
    }

    /// Each total may be any one of the three alone, and equal to its budget.
    function test_installsOneTotalAloneAndATotalEqualToItsBudget() public {
        Mandate memory m = _mandate(first);
        (m.nativeTotal, m.tokenTotals, m.idTotals) = (BUDGET, new AgentPolicy.TokenTotal[](0), new AgentPolicy.IdTotal[](0));
        _install(first, NEW, _as21(m));
        (uint128 total,) = first.total(address(account), NEW);
        assertEq(total, BUDGET);
        m = _mandate(first);
        m.nativeTotal = 0;
        m.tokenTotals[0].total = TOKEN_BUDGET;
        m.idTotals = new AgentPolicy.IdTotal[](0);
        _install(first, OLD, _as21(m));
        (total,) = first.total(address(account), OLD);
        assertEq(total, 0, "no native total");
        (total,) = first.tokenTotal(address(account), OLD, TOKEN);
        assertEq(total, TOKEN_BUDGET);
    }

    /// A total needs a period (open point (c)): without one a budget is a
    /// total already. Break-once check: without the rule, this installs.
    function test_refusesTotalsWithoutAPeriod() public {
        Mandate memory m = _mandate(first);
        // venues need a period of their own: none here
        m.period = 0;
        m.venues = new AgentPolicy.Venue[](0);
        m.targets[5] = COUNTER;
        m.selectors[5] = bytes4(0xd09de08a);
        _refused(first, NEW, _as21(m));
        m.period = DAY;
        _install(first, NEW, _as21(m));
    }

    /// The form exists to carry a total: with none at all it is refused.
    function test_refusesTheFormWithoutATotal() public {
        Mandate memory m = _mandate(first);
        (m.nativeTotal, m.tokenTotals, m.idTotals) = (0, new AgentPolicy.TokenTotal[](0), new AgentPolicy.IdTotal[](0));
        _refused(first, NEW, _as21(m));
    }

    /// A native total below the budget is refused (open point (a)): a smaller
    /// budget says that.
    function test_refusesANativeTotalBelowTheBudget() public {
        Mandate memory m = _mandate(first);
        m.nativeTotal = BUDGET - 1;
        _refused(first, NEW, _as21(m));
    }

    /// A token's total and an id's below its budget are refused too.
    function test_refusesATokenOrIdTotalBelowItsBudget() public {
        Mandate memory m = _mandate(first);
        m.tokenTotals[0].total = TOKEN_BUDGET - 1;
        _refused(first, NEW, _as21(m));
        m = _mandate(first);
        m.idTotals[0].total = ID_BUDGET - 1;
        _refused(first, NEW, _as21(m));
    }

    /// A total of 0 in a list names none, so it is refused even for a budget
    /// of 0, where it is not below the budget.
    function test_refusesATotalOfZeroInAList() public {
        Mandate memory m = _mandate(first);
        m.tokens[0].budget = 0;
        m.tokenTotals[0].total = 0;
        _refused(first, NEW, _as21(m));
    }

    /// A token's or an id's total needs the token's or the id's limit.
    function test_refusesATotalForATokenOrIdWithoutALimit() public {
        Mandate memory m = _mandate(first);
        m.tokenTotals[0].token = OTHER_TOKEN;
        _refused(first, NEW, _as21(m));
        m = _mandate(first);
        m.idTotals[0].id = ID + 1;
        _refused(first, NEW, _as21(m));
        // the ERC-6909 contract itself has no limit of its own
        m = _mandate(first);
        m.tokenTotals[0].token = IDS;
        _refused(first, NEW, _as21(m));
    }

    /// One total per token and per id.
    function test_refusesATokenOrIdTwice() public {
        Mandate memory m = _mandate(first);
        m.tokenTotals = new AgentPolicy.TokenTotal[](2);
        m.tokenTotals[0] = AgentPolicy.TokenTotal(TOKEN, TOKEN_TOTAL);
        m.tokenTotals[1] = AgentPolicy.TokenTotal(TOKEN, TOKEN_TOTAL + 1);
        _refused(first, NEW, _as21(m));
        m = _mandate(first);
        m.idTotals = new AgentPolicy.IdTotal[](2);
        m.idTotals[0] = AgentPolicy.IdTotal(IDS, ID, ID_TOTAL);
        m.idTotals[1] = AgentPolicy.IdTotal(IDS, ID, ID_TOTAL);
        _refused(first, NEW, _as21(m));
    }

    /// The predecessor of the twenty-one-word form is none with its four
    /// words zero; with any of them set it is one, and must be a policy.
    function test_aPredecessorNamedInPartIsRefused() public {
        Mandate memory m = _mandate(first);
        m.carry = AgentPolicy.Predecessor(address(0), bytes32(0), OLD, 0);
        _refused(first, NEW, _as21(m));
        m.carry = AgentPolicy.Predecessor(address(0), bytes32(0), bytes32(0), 1);
        _refused(first, NEW, _as21(m));
        m.carry = AgentPolicy.Predecessor(address(0), bytes32(uint256(1)), bytes32(0), 0);
        _refused(first, NEW, _as21(m));
    }

    /// The first word tells the forms apart: twenty-one words under an
    /// eighteen-word head, or the reverse, are refused, so that no install
    /// drops its totals.
    function test_theHeadWordCannotDropTheTotals() public {
        _spendAndEnd();
        Mandate memory m = _carrying(first, address(first), 0);
        bytes memory as21 = _as21(m);
        bytes memory as18 = _as18(m);
        assembly ("memory-safe") {
            mstore(add(as21, 32), mul(18, 32))
            mstore(add(as18, 32), mul(21, 32))
        }
        assertFalse(_installs(first, NEW, as21), "twenty-one words under an eighteen-word head");
        assertFalse(_installs(first, NEW, as18), "eighteen words under a twenty-one-word head");
        assertTrue(_installs(first, NEW, _as21(m)), "the honest form");
    }

    /// A total of an earlier installation of the id binds nothing after it:
    /// the id's `Config` keeps one until an installation with a total writes it.
    function test_anEarlierInstallationsTotalDoesNotBindTheNext() public {
        Mandate memory m = _mandate(first);
        m.nativeTotal = BUDGET;
        _install(first, NEW, _as21(m));
        assertTrue(_accepts(first, NEW, _native(W, CAP)));
        assertTrue(_accepts(first, NEW, _native(W, BUDGET - CAP)));
        assertFalse(_accepts(first, NEW, _native(W + 1, 1)), "the total is spent");
        account.uninstall(first, NEW);
        _install(first, NEW, _as11(m));
        (uint128 total, uint128 spent) = first.total(address(account), NEW);
        assertEq(total + spent, 0);
        assertTrue(_accepts(first, NEW, _native(W + 1, CAP)), "bound by the earlier installation's total");
    }

    // --- every charge path adds to its total ---

    /// The native total holds across periods: each period's budget starts
    /// afresh, the total does not, and an operation past it is refused.
    function test_theNativeTotalHoldsAcrossPeriods() public {
        _install(first, NEW, _as21(_mandate(first)));
        assertTrue(_accepts(first, NEW, _native(W, CAP)));
        assertTrue(_accepts(first, NEW, _native(W, 0.5 ether)));
        assertTrue(_accepts(first, NEW, _native(W + 1, CAP)));
        assertTrue(_accepts(first, NEW, _native(W + 1, 0.5 ether)));
        assertEq(_nativeTotalSpent(first, NEW), 3 ether);
        // one ether is left of the total, and the whole budget of each period
        assertTrue(_accepts(first, NEW, _native(W + 2, 0.4 ether)));
        assertFalse(_accepts(first, NEW, _native(W + 3, 0.7 ether)), "past the total");
        assertTrue(_accepts(first, NEW, _native(W + 3, 0.6 ether)));
        assertEq(_nativeTotalSpent(first, NEW), TOTAL);
        assertFalse(_accepts(first, NEW, _native(W + 4, 1)), "the total is spent");
        assertTrue(_accepts(first, NEW, _native(W + 4, 0)), "nothing still passes");
    }

    /// The gas the account pays for itself counts against the total as it
    /// counts against the budget. A paymaster's is refused here, this
    /// mandate naming none (#514); a sponsor a mandate names counts none
    /// (`test_paymaster_aSponsorBillsNothing`).
    function test_theNativeTotalCountsTheGasTheAccountPays() public {
        _install(first, NEW, _as21(_mandate(first)));
        PackedUserOperation memory op = _native(W, 0.1 ether);
        // 300,000 gas in all at 1 gwei: 0.0003 ether
        op.accountGasLimits = bytes32((uint256(100_000) << 128) | 100_000);
        op.preVerificationGas = 100_000;
        op.gasFees = bytes32(uint256(1 gwei));
        assertTrue(_accepts(first, NEW, op));
        assertEq(_nativeTotalSpent(first, NEW), 0.1003 ether);
        op.paymasterAndData = abi.encodePacked(address(0xFA57), uint256(0));
        assertFalse(_accepts(first, NEW, op), "a paymaster the mandate does not name");
        assertEq(_nativeTotalSpent(first, NEW), 0.1003 ether);
    }

    /// A token's transfers: its total holds across periods.
    function test_aTokenTotalHoldsAcrossPeriods() public {
        _install(first, NEW, _as21(_mandate(first)));
        assertTrue(_accepts(first, NEW, _token(W, TOKEN_CAP)));
        assertTrue(_accepts(first, NEW, _token(W, 50e6)));
        assertTrue(_accepts(first, NEW, _token(W + 1, TOKEN_CAP)));
        assertTrue(_accepts(first, NEW, _token(W + 1, 50e6)));
        assertEq(_tokenTotalSpent(first, NEW), 300e6);
        assertTrue(_accepts(first, NEW, _token(W + 2, 99e6)));
        assertFalse(_accepts(first, NEW, _token(W + 3, 2e6)), "past the total");
        assertTrue(_accepts(first, NEW, _token(W + 3, 1e6)));
        assertEq(_tokenTotalSpent(first, NEW), TOKEN_TOTAL);
        assertFalse(_accepts(first, NEW, _token(W + 4, 1)), "the total is spent");
        // the budget per period still counts what this period moved
        assertEq(_tokenSpent(first, NEW), 1e6);
    }

    /// An allowance granted (and withdrawn) is charged as a transfer is: to the total too.
    function test_anAllowanceIsChargedToTheTotal() public {
        Mandate memory m = _paidToNobody(first);
        m.tokenTotals[0].total = TOKEN_BUDGET;
        _install(first, NEW, _as21(m));
        assertTrue(_accepts(first, NEW, _allowance(W, TOKEN_CAP)));
        assertEq(_tokenTotalSpent(first, NEW), TOKEN_CAP);
        assertFalse(_accepts(first, NEW, _allowance(W + 1, TOKEN_CAP)), "past the total");
        assertTrue(_accepts(first, NEW, _allowance(W + 1, 50e6)));
        assertEq(_tokenTotalSpent(first, NEW), TOKEN_BUDGET);
    }

    /// An id's transfers: its total holds across periods.
    function test_anIdTotalHoldsAcrossPeriods() public {
        _install(first, NEW, _as21(_mandate(first)));
        for (uint48 d; d < 3; d++) {
            assertTrue(_accepts(first, NEW, _id(W + d, ID_CAP)));
        }
        assertEq(_idTotalSpent(first, NEW), 30);
        assertTrue(_accepts(first, NEW, _id(W + 3, 9)));
        assertFalse(_accepts(first, NEW, _id(W + 4, 2)), "past the total");
        assertTrue(_accepts(first, NEW, _id(W + 4, 1)));
        assertEq(_idTotalSpent(first, NEW), ID_TOTAL);
        assertFalse(_accepts(first, NEW, _id(W + 5, 1)), "the total is spent");
    }

    /// An x402 registration is charged to the token's total, shared with its
    /// transfers.
    function test_anX402RegistrationIsChargedToTheTotal() public {
        Mandate memory m = _mandate(first);
        m.tokenTotals[0].total = TOKEN_BUDGET;
        _install(first, NEW, _as21(m));
        assertTrue(_accepts(first, NEW, _x402(first, W, TOKEN_CAP, bytes32(uint256(1)))));
        assertEq(_tokenTotalSpent(first, NEW), TOKEN_CAP);
        assertFalse(_accepts(first, NEW, _x402(first, W + 1, TOKEN_CAP, bytes32(uint256(2)))), "past the total");
        assertTrue(_accepts(first, NEW, _token(W + 1, 50e6)));
        assertFalse(_accepts(first, NEW, _x402(first, W + 2, 1, bytes32(uint256(3)))), "the total is spent");
    }

    /// A reclaim gives the charge back to the total, in the period it was
    /// charged in, and after the period turned too, when the budget no longer
    /// counts it.
    function test_anX402ReclaimReturnsToTheTotal() public {
        _install(first, NEW, _as21(_mandate(first)));
        assertTrue(_accepts(first, NEW, _x402(first, W, 60e6, bytes32(uint256(1)))));
        assertTrue(_accepts(first, NEW, _x402(first, W, 40e6, bytes32(uint256(2)))));
        assertEq(_tokenTotalSpent(first, NEW), 100e6);
        vm.warp(_end(W));
        // in the same period: back to the budget and to the total
        assertTrue(_reclaims(first, NEW, W, 60e6, bytes32(uint256(1))));
        assertEq(_tokenSpent(first, NEW), 40e6);
        assertEq(_tokenTotalSpent(first, NEW), 40e6);
        // the token moves on to the next period: the budget no longer counts the charge, the total does
        assertTrue(_accepts(first, NEW, _token(W + 1, 30e6)));
        assertEq(_tokenSpent(first, NEW), 30e6);
        assertEq(_tokenTotalSpent(first, NEW), 70e6);
        assertTrue(_reclaims(first, NEW, W, 40e6, bytes32(uint256(2))));
        assertEq(_tokenSpent(first, NEW), 30e6, "the budget of another period");
        assertEq(_tokenTotalSpent(first, NEW), 30e6, "the total got the charge back");
        // once
        assertFalse(_reclaims(first, NEW, W, 40e6, bytes32(uint256(2))));
    }

    /// The sequence the review of #470 asked about: an authorization
    /// registered under a mandate without a total, a rotation that carries
    /// the counts into one with a total, the authorization expired, and its
    /// reclaim. A registration belongs to its installation, and no lookup of
    /// a later one finds it (`onUninstall`): the reclaim is refused, as it is
    /// after a rotation into a mandate without a total, and the successor's
    /// total is untouched.
    function test_aReclaimAfterARotationIntoATotal() public {
        Mandate memory m = _mandate(first);
        _install(first, OLD, _as11(m));
        assertTrue(_accepts(first, OLD, _x402(first, W, 60e6, bytes32(uint256(1)))));
        account.uninstall(first, OLD);
        // into a total, on the same policy and id: the counts go on
        m.carry = AgentPolicy.Predecessor(address(first), address(first).codehash, OLD, 0);
        _install(first, OLD, _as21(m));
        assertEq(_tokenSpent(first, OLD), 60e6);
        assertEq(_tokenTotalSpent(first, OLD), 0, "the predecessor kept no total");
        vm.warp(_end(W));
        assertFalse(_reclaims(first, OLD, W, 60e6, bytes32(uint256(1))));
        assertEq(_tokenTotalSpent(first, OLD), 0);
        assertEq(_tokenSpent(first, OLD), 60e6);
        // the same without a total in the successor: refused alike
        account.uninstall(first, OLD);
        m.carry.epoch = 1;
        _install(first, OLD, _as18(m));
        assertFalse(_reclaims(first, OLD, W, 60e6, bytes32(uint256(1))));
    }

    /// The return to a total stops at zero and never reverts. No sequence of
    /// this policy leaves a total holding less than a registration it
    /// charged; here the total's count is set below it by hand, as a total
    /// that did not count the charge would hold, and the reclaim still
    /// passes, the total at zero.
    function test_theReturnToATotalStopsAtZero() public {
        _install(first, NEW, _as21(_mandate(first)));
        assertTrue(_accepts(first, NEW, _x402(first, W, 60e6, bytes32(uint256(1)))));
        _setTokenTotalSpent(first, NEW, 10e6);
        vm.warp(_end(W));
        assertTrue(_reclaims(first, NEW, W, 60e6, bytes32(uint256(1))), "the reclaim reverted");
        assertEq(_tokenTotalSpent(first, NEW), 0);
        assertEq(_tokenSpent(first, NEW), 0);
    }

    /// The `totalSpent` of a token's `TotalState`: the high half of the one
    /// slot at `tokenTotals[keccak(mandate, token)][account]`, the seventh
    /// mapping of the layout at slot 0 (`PolicyStorage`).
    function _setTokenTotalSpent(IAgentPolicy p, bytes32 id, uint128 value) internal {
        (, uint32 epoch,,,,) = p.configs(address(account), id);
        bytes32 key = keccak256(abi.encode(keccak256(abi.encode(id, epoch)), TOKEN));
        bytes32 slot = keccak256(abi.encode(address(account), keccak256(abi.encode(key, uint256(6)))));
        uint256 total = uint128(uint256(vm.load(address(p), slot)));
        vm.store(address(p), slot, bytes32(uint256(value) << 128 | total));
        (, uint128 read) = p.tokenTotal(address(account), id, TOKEN);
        assertEq(read, value, "not the slot of the total's count");
    }

    /// A window of one second counts as an empty one (`from >= until` where
    /// validation ends). So the mandate's last second is not usable where it
    /// is the first second of its period's window, nor its first second
    /// where that is a window's last; the window before, or after, is. And
    /// under a period of one second no operation passes at all.
    function test_aWindowOfOneSecondIsRefused() public {
        Mandate memory m = _mandate(first);
        // the mandate's last second is the first of window W + 1
        m.validUntil = uint48(_end(W));
        _install(first, NEW, _as21(m));
        assertTrue(_accepts(first, NEW, _native(W, 1)), "the control: the window before");
        assertFalse(_accepts(first, NEW, _native(W + 1, 1)), "a window of the mandate's last second alone");
        // the mandate's first second is the last of window W
        m.validUntil = UNTIL;
        m.validAfter = uint48(_end(W) - 1);
        _install(first, OLD, _as21(m));
        assertFalse(_accepts(first, OLD, _native(W, 1)), "a window of the mandate's first second alone");
        assertTrue(_accepts(first, OLD, _native(W + 1, 1)), "the control: the window after");
        // a period of one second: every window is one second
        m.validAfter = 0;
        m.period = 1;
        _install(second, NEW, _as21(m));
        assertFalse(_accepts(second, NEW, _native(W * DAY, 1)), "under a period of one second");
    }

    /// An authorization is recorded once, and charged again only after its
    /// reclaim. While its registration stands a second one is refused,
    /// expired or not, since validation reads no clock; once it is reclaimed
    /// the same authorization registers again and is charged again. One of
    /// no value is refused: a value of zero is how the record says "none".
    function test_anAuthorizationRegistersAgainOnlyAfterItsReclaim() public {
        bytes32 nonce = bytes32(uint256(1));
        _install(first, NEW, _as21(_mandate(first)));
        assertFalse(_accepts(first, NEW, _x402(first, W, 0, nonce)), "an authorization of no value");
        assertTrue(_accepts(first, NEW, _x402(first, W, 60e6, nonce)));
        assertFalse(_accepts(first, NEW, _x402(first, W, 60e6, nonce)), "registered twice");
        vm.warp(_end(W));
        assertFalse(_accepts(first, NEW, _x402(first, W, 60e6, nonce)), "registered twice, expired");
        assertEq(_tokenSpent(first, NEW), 60e6, "charged once");
        assertTrue(_reclaims(first, NEW, W, 60e6, nonce));
        assertEq(_tokenSpent(first, NEW), 0);
        assertTrue(_accepts(first, NEW, _x402(first, W, 60e6, nonce)), "after its reclaim");
        assertEq(_tokenSpent(first, NEW), 60e6, "charged again");
        assertEq(_tokenTotalSpent(first, NEW), 60e6);
        assertTrue(_reclaims(first, NEW, W, 60e6, nonce), "and reclaimed again");
        assertEq(_tokenSpent(first, NEW), 0);
        assertEq(_tokenTotalSpent(first, NEW), 0);
    }

    /// An operation's registrations are read in order, and each writes its
    /// record before the next is read: the same authorization twice in one
    /// operation is refused as its second registration in a later one is,
    /// and nothing of the operation is charged. The two together are within
    /// the cap and the budget, so the refusal is the record's alone. Two
    /// authorizations that differ in their nonce register together.
    function test_anAuthorizationRegistersOnceInAnOperation() public {
        bytes32 nonce = bytes32(uint256(1));
        _install(first, NEW, _as21(_mandate(first)));
        assertFalse(_accepts(first, NEW, _x402Pair(first, W, 40e6, nonce, nonce)), "twice in one operation");
        assertEq(_tokenSpent(first, NEW), 0, "nothing charged");
        assertEq(_tokenTotalSpent(first, NEW), 0);
        assertTrue(_accepts(first, NEW, _x402Pair(first, W, 40e6, nonce, bytes32(uint256(2)))), "two authorizations");
        assertEq(_tokenSpent(first, NEW), 80e6, "each charged once");
        assertEq(_tokenTotalSpent(first, NEW), 80e6);
    }

    /// A venue's order is charged to the token's total, and stays charged.
    function test_anOrderIsChargedToTheTotal() public {
        Mandate memory m = _paidToNobody(first);
        m.tokenTotals[0].total = TOKEN_BUDGET;
        _install(first, NEW, _as21(m));
        assertTrue(_accepts(first, NEW, _order(first, W, TOKEN_CAP, keccak256("order 1"))));
        assertEq(_tokenTotalSpent(first, NEW), TOKEN_CAP);
        assertFalse(_accepts(first, NEW, _order(first, W + 1, TOKEN_CAP, keccak256("order 2"))), "past the total");
        assertTrue(_accepts(first, NEW, _order(first, W + 1, 50e6, keccak256("order 3"))));
        assertEq(_tokenTotalSpent(first, NEW), TOKEN_BUDGET);
    }

    /// A call a decoder prices is charged as an order is.
    function test_aCallADecoderPricesIsChargedToTheTotal() public {
        Mandate memory m = _paidToNobody(first);
        m.tokenTotals[0].total = TOKEN_BUDGET;
        _install(first, NEW, _as21(m));
        assertTrue(_accepts(first, NEW, _pricedCall(first, W, TOKEN_CAP)));
        assertEq(_tokenTotalSpent(first, NEW), TOKEN_CAP);
        assertFalse(_accepts(first, NEW, _pricedCall(first, W + 1, TOKEN_CAP)), "past the total");
        assertTrue(_accepts(first, NEW, _pricedCall(first, W + 1, 50e6)));
    }

    /// Arc's native face (open point (d)): what the face token's limit
    /// charges counts against the native total, in native units, as it
    /// counts against the native budget.
    function test_theNativeFacesChargesCountAgainstTheNativeTotal() public {
        Mandate memory m = _mandate(first);
        m.face = AgentPolicy.NativeFace(TOKEN, 6);
        m.nativeTotal = 2 ether;
        _install(first, NEW, _as21(m));
        // 0.8 of a six-decimal token is 0.8 ether of native value
        assertTrue(_accepts(first, NEW, _token(W, 0.8e6)));
        assertTrue(_accepts(first, NEW, _native(W + 1, 0.7 ether)));
        assertEq(_nativeTotalSpent(first, NEW), 1.5 ether);
        assertFalse(_accepts(first, NEW, _token(W + 2, 0.6e6)), "past the native total");
        assertTrue(_accepts(first, NEW, _token(W + 2, 0.5e6)));
        assertEq(_nativeTotalSpent(first, NEW), 2 ether);
        assertEq(_tokenTotalSpent(first, NEW), 1.3e6);
    }

    // --- a reclaim at the native face (AK8-11 of the eighth audit, #566) ---

    /// `_mandate` with its token as the native face, at six decimals: one
    /// token is one native coin. The token's own limits stay far above the
    /// native ones, so that the native side is what holds.
    function _faceMandate(IAgentPolicy p) internal view returns (Mandate memory m) {
        m = _mandate(p);
        m.face = AgentPolicy.NativeFace(TOKEN, 6);
    }

    function _nativeSpent(IAgentPolicy p, bytes32 id) internal view returns (uint128 s) {
        (,,,, s,) = p.configs(address(account), id);
    }

    /// A reclaim of a payment in the face gives the native budget and its
    /// total back what the registration charged them, by the token's own two
    /// rules: the count only while it is in the period the registration was
    /// charged in, the total always. The second half is the case where the
    /// native count has moved on and the token's has not: the token was not
    /// touched in the next period, so its marker is still the registration's.
    function test_aReclaimAtTheFaceReturnsTheNativeBudgetAndItsTotal() public {
        _install(first, NEW, _as21(_faceMandate(first)));
        assertTrue(_accepts(first, NEW, _x402(first, W, 0.6e6, bytes32(uint256(1)))));
        assertTrue(_accepts(first, NEW, _x402(first, W, 0.4e6, bytes32(uint256(2)))));
        assertEq(_nativeSpent(first, NEW), 1 ether);
        assertEq(_nativeTotalSpent(first, NEW), 1 ether);
        vm.warp(_end(W));
        // in the same period: back to the native budget and to its total, as to the token's
        assertTrue(_reclaims(first, NEW, W, 0.6e6, bytes32(uint256(1))));
        assertEq(_nativeSpent(first, NEW), 0.4 ether);
        assertEq(_nativeTotalSpent(first, NEW), 0.4 ether);
        assertEq(_tokenSpent(first, NEW), 0.4e6);
        assertEq(_tokenTotalSpent(first, NEW), 0.4e6);
        // native value in the next period: the native count no longer holds the charge, the total does
        assertTrue(_accepts(first, NEW, _native(W + 1, 0.3 ether)));
        assertEq(_nativeSpent(first, NEW), 0.3 ether);
        assertEq(_nativeTotalSpent(first, NEW), 0.7 ether);
        assertTrue(_reclaims(first, NEW, W, 0.4e6, bytes32(uint256(2))));
        assertEq(_nativeSpent(first, NEW), 0.3 ether, "the native budget of another period");
        assertEq(_nativeTotalSpent(first, NEW), 0.3 ether, "the native total got the charge back");
        assertEq(_tokenTotalSpent(first, NEW), 0, "and the token's");
        // once
        assertFalse(_reclaims(first, NEW, W, 0.4e6, bytes32(uint256(2))));
    }

    /// The finding's sequence under a total: a payment registered in one
    /// period and reclaimed after it, period after period, nothing ever paid.
    /// Before the fix the native total of 2 held two rounds of 0.9 and
    /// refused the third; now twelve rounds leave it untouched, and the
    /// whole of it is still to spend.
    function test_registeringAndReclaimingAtTheFaceUsesNoNativeTotalUp() public {
        Mandate memory m = _faceMandate(first);
        m.nativeTotal = 2 ether;
        _install(first, NEW, _as21(m));
        for (uint48 round; round < 12; round++) {
            bytes32 nonce = bytes32(uint256(round) + 1);
            assertTrue(_accepts(first, NEW, _x402(first, W + round, 0.9e6, nonce)), "a round was refused");
            assertEq(_nativeTotalSpent(first, NEW), 0.9 ether);
            vm.warp(_end(W + round));
            assertTrue(_reclaims(first, NEW, W + round, 0.9e6, nonce));
            assertEq(_nativeTotalSpent(first, NEW), 0);
            assertEq(_nativeSpent(first, NEW), 0);
        }
        assertTrue(_accepts(first, NEW, _native(W + 12, 1 ether)));
        assertTrue(_accepts(first, NEW, _native(W + 13, 1 ether)));
        assertFalse(_accepts(first, NEW, _native(W + 14, 1)), "the total is spent");
    }

    /// A payment in a token that is not the face charged nothing native, and
    /// its reclaim returns nothing native: here another token is the face,
    /// and the native count holds value the account sent.
    function test_aReclaimOfATokenThatIsNotTheFaceReturnsNothingNative() public {
        Mandate memory m = _mandate(first);
        AgentPolicy.TokenCap memory token = m.tokens[0];
        m.tokens = new AgentPolicy.TokenCap[](2);
        m.tokens[0] = token;
        m.tokens[1] = AgentPolicy.TokenCap(OTHER_TOKEN, TOKEN_CAP, TOKEN_BUDGET, bytes32(0));
        m.face = AgentPolicy.NativeFace(OTHER_TOKEN, 6);
        _install(first, NEW, _as21(m));
        assertTrue(_accepts(first, NEW, _native(W, 0.5 ether)));
        assertTrue(_accepts(first, NEW, _x402(first, W, 0.4e6, bytes32(uint256(1)))));
        assertEq(_nativeSpent(first, NEW), 0.5 ether, "a token that is not the face charged the native budget");
        vm.warp(_end(W));
        assertTrue(_reclaims(first, NEW, W, 0.4e6, bytes32(uint256(1))));
        assertEq(_tokenSpent(first, NEW), 0);
        assertEq(_nativeSpent(first, NEW), 0.5 ether);
        assertEq(_nativeTotalSpent(first, NEW), 0.5 ether);
    }

    /// A rotation between the registration and the reclaim, without a
    /// period, where the registration's marker and the native one are both 0
    /// in every installation: a payment registered while the token was not
    /// the face, and a later installation that names it as the face. A
    /// reclaim reads the permission's current installation alone
    /// (`PolicyRules.mandate` of the id and its epoch, which an uninstall
    /// raises), so the earlier registration is not found: refused, and the
    /// native count of the installation that never charged it stays.
    function test_aRegistrationOfAnEarlierInstallationReturnsNothingNative() public {
        Mandate memory m = _mandate(first);
        // without a period there is no venue and no order
        m.period = 0;
        m.venues = new AgentPolicy.Venue[](0);
        (m.targets[5], m.selectors[5]) = (address(first), IAgentPolicy.x402Reclaim.selector);
        _install(first, NEW, _as11(m));
        assertTrue(_accepts(first, NEW, _x402(first, W, 0.6e6, bytes32(uint256(1)))));
        assertEq(_nativeSpent(first, NEW), 0, "no face: nothing native");
        account.uninstall(first, NEW);
        m.face = AgentPolicy.NativeFace(TOKEN, 6);
        _install(first, NEW, _as14(m));
        assertTrue(_accepts(first, NEW, _native(W, 0.7 ether)));
        vm.warp(_end(W));
        assertFalse(_reclaims(first, NEW, W, 0.6e6, bytes32(uint256(1))), "an earlier installation's registration was reclaimed");
        assertEq(_nativeSpent(first, NEW), 0.7 ether);
        // the same with the counts carried from the ended installation: still not found
        account.uninstall(first, NEW);
        m.carry = AgentPolicy.Predecessor(address(first), address(first).codehash, NEW, 1);
        _install(first, NEW, _as18(m));
        assertEq(_nativeSpent(first, NEW), 0.7 ether, "carried");
        assertFalse(_reclaims(first, NEW, W, 0.6e6, bytes32(uint256(1))));
        assertEq(_nativeSpent(first, NEW), 0.7 ether);
    }

    /// The return to the native count and to its total stops at zero and
    /// never reverts, as the return to a token's total. No sequence of this
    /// policy leaves them holding less than a registration they charged;
    /// here both are set below it by hand, and the reclaim still passes.
    function test_theReturnToTheNativeCountAndItsTotalStopsAtZero() public {
        _install(first, NEW, _as21(_faceMandate(first)));
        assertTrue(_accepts(first, NEW, _x402(first, W, 0.6e6, bytes32(uint256(1)))));
        _setNativeSpent(first, NEW, 0.1 ether, 0.2 ether);
        vm.warp(_end(W));
        assertTrue(_reclaims(first, NEW, W, 0.6e6, bytes32(uint256(1))), "the reclaim reverted");
        assertEq(_nativeSpent(first, NEW), 0);
        assertEq(_nativeTotalSpent(first, NEW), 0);
    }

    /// `Config.spent` and `Config.totalSpent`: the upper halves of the second
    /// and the fourth slot of the value at `configs[id][account]`, the first
    /// mapping of the layout at slot 0 (`PolicyStorage`), beside `budget` and
    /// `total`.
    function _setNativeSpent(IAgentPolicy p, bytes32 id, uint128 spent, uint128 totalSpent) internal {
        bytes32 slot = keccak256(abi.encode(address(account), keccak256(abi.encode(id, uint256(0)))));
        (,,, uint128 budget,,) = p.configs(address(account), id);
        (uint128 total,) = p.total(address(account), id);
        vm.store(address(p), bytes32(uint256(slot) + 1), bytes32(uint256(budget) | (uint256(spent) << 128)));
        vm.store(address(p), bytes32(uint256(slot) + 3), bytes32(uint256(total) | (uint256(totalSpent) << 128)));
        assertEq(_nativeSpent(p, id), spent, "not the slot of the native count");
        assertEq(_nativeTotalSpent(p, id), totalSpent, "not the slot of the native total's count");
        (,,, uint128 budgetNow,,) = p.configs(address(account), id);
        (uint128 totalNow,) = p.total(address(account), id);
        assertEq(budgetNow, budget, "the budget was overwritten");
        assertEq(totalNow, total, "the total was overwritten");
    }

    /// A token without a total in a mandate with totals is bound by its
    /// budget per period only.
    function test_aTokenWithoutATotalIsBoundPerPeriodOnly() public {
        Mandate memory m = _mandate(first);
        m.tokenTotals = new AgentPolicy.TokenTotal[](0);
        _install(first, NEW, _as21(m));
        for (uint48 d; d < 4; d++) {
            assertTrue(_accepts(first, NEW, _token(W + d, TOKEN_CAP)));
            assertTrue(_accepts(first, NEW, _token(W + d, 50e6)));
        }
        (uint128 total, uint128 spent) = first.tokenTotal(address(account), NEW, TOKEN);
        assertEq(total + spent, 0);
    }

    // --- the carry (#287) ---

    /// The old mandate with totals on `first`, spending over two periods,
    /// then uninstalled: epoch 0 ended.
    function _spendAndEnd() internal {
        _install(first, OLD, _as21(_mandate(first)));
        // an operation names no period earlier than one already seen
        assertTrue(_accepts(first, OLD, _native(W, CAP)));
        assertTrue(_accepts(first, OLD, _token(W, TOKEN_CAP)));
        assertTrue(_accepts(first, OLD, _id(W, ID_CAP)));
        assertTrue(_accepts(first, OLD, _native(W + 1, CAP)));
        assertTrue(_accepts(first, OLD, _token(W + 1, TOKEN_CAP)));
        assertTrue(_accepts(first, OLD, _id(W + 1, 5)));
        account.uninstall(first, OLD);
    }

    function _carrying(IAgentPolicy p, address predecessor, uint32 epoch) internal view returns (Mandate memory m) {
        m = _mandate(p);
        m.carry = AgentPolicy.Predecessor(predecessor, predecessor.codehash, OLD, epoch);
    }

    /// The totals start from what the predecessor charged to its own, to
    /// another policy: what is left is the old total's remainder.
    function test_carriesTheTotalsToAnotherPolicy() public {
        _spendAndEnd();
        _install(second, NEW, _as21(_carrying(second, address(first), 0)));
        assertEq(_nativeTotalSpent(second, NEW), 2 ether);
        assertEq(_tokenTotalSpent(second, NEW), 200e6);
        assertEq(_idTotalSpent(second, NEW), 15);
        // the remainder, exactly, over the coming periods: 2 ether, 200 tokens, 25 of the id
        assertTrue(_accepts(second, NEW, _native(W + 2, CAP)));
        assertTrue(_accepts(second, NEW, _token(W + 2, TOKEN_CAP)));
        assertTrue(_accepts(second, NEW, _id(W + 2, ID_CAP)));
        assertTrue(_accepts(second, NEW, _native(W + 3, 0.5 ether)));
        assertTrue(_accepts(second, NEW, _token(W + 3, TOKEN_CAP)));
        assertTrue(_accepts(second, NEW, _id(W + 3, ID_CAP)));
        assertFalse(_accepts(second, NEW, _native(W + 4, 0.6 ether)), "past the carried total");
        assertTrue(_accepts(second, NEW, _native(W + 4, 0.5 ether)));
        assertFalse(_accepts(second, NEW, _token(W + 4, 1)));
        assertFalse(_accepts(second, NEW, _id(W + 4, 6)));
        assertTrue(_accepts(second, NEW, _id(W + 4, 5)));
        assertFalse(_accepts(second, NEW, _native(W + 5, 1)));
        assertFalse(_accepts(second, NEW, _id(W + 5, 1)));
    }

    /// The same back onto the same policy and id: the id's `Config` holds the
    /// native total's count until this install writes it, and it is read before.
    function test_carriesTheTotalsOnTheSamePolicyAndId() public {
        _spendAndEnd();
        _install(first, OLD, _as21(_carrying(first, address(first), 0)));
        assertEq(_nativeTotalSpent(first, OLD), 2 ether);
        assertEq(_tokenTotalSpent(first, OLD), 200e6);
        assertEq(_idTotalSpent(first, OLD), 15);
    }

    /// A total is of a mandate's life, not of a window: it is carried under
    /// another period too, while the counts per period start afresh.
    function test_carriesTheTotalsUnderAnotherPeriod() public {
        _spendAndEnd();
        Mandate memory m = _carrying(second, address(first), 0);
        m.period = 7 * DAY;
        _install(second, NEW, _as21(m));
        (,,,, uint128 nativeSpent,) = second.configs(address(account), NEW);
        assertEq(nativeSpent, 0, "a count per period is of its window");
        assertEq(_nativeTotalSpent(second, NEW), 2 ether);
        assertEq(_tokenTotalSpent(second, NEW), 200e6);
        assertEq(_idTotalSpent(second, NEW), 15);
    }

    /// A predecessor without a total (open point (b)): the new totals start
    /// from zero, while the counts per period go on.
    function test_aPredecessorWithoutATotalStartsTheTotalsFromZero() public {
        _install(first, OLD, _as11(_mandate(first)));
        assertTrue(_accepts(first, OLD, _native(W, CAP)));
        assertTrue(_accepts(first, OLD, _token(W, TOKEN_CAP)));
        account.uninstall(first, OLD);
        _install(second, NEW, _as21(_carrying(second, address(first), 0)));
        (,,,, uint128 nativeSpent,) = second.configs(address(account), NEW);
        assertEq(nativeSpent, CAP, "the count per period goes on");
        assertEq(_tokenSpent(second, NEW), TOKEN_CAP);
        assertEq(_nativeTotalSpent(second, NEW), 0);
        assertEq(_tokenTotalSpent(second, NEW), 0);
        assertEq(_idTotalSpent(second, NEW), 0);
    }

    /// A predecessor that cannot answer for a total, as an AgentPolicy from
    /// before the totals cannot, kept none: the totals start from zero, and
    /// the install is not refused.
    function test_aPredecessorWithoutTheTotalsViewsStartsThemFromZero() public {
        address answering = address(new OnlyCountsPredecessor());
        _install(second, NEW, _as21(_carrying(second, answering, 0)));
        assertEq(_nativeTotalSpent(second, NEW), 0);
        assertEq(_tokenTotalSpent(second, NEW), 0);
    }

    /// No gas makes a carry forget a total (`GasSweep`, #846): a
    /// predecessor that cannot answer for a total gives none (`_askTotal`),
    /// and at every amount of gas the install is refused or each total is
    /// carried.
    function test_noGasMakesACarryForgetATotal() public {
        _spendAndEnd();
        _sweep(
            address(account),
            abi.encodeCall(FuzzAccount.install, (second, abi.encodePacked(NEW, _as21(_carrying(second, address(first), 0))))),
            abi.encodeCall(FuzzAccount.install, (second, abi.encodePacked(NEW, _as21(_mandate(second))))),
            address(first),
            _totalsCarried
        );
    }

    function _totalsCarried() internal view returns (bool) {
        return _nativeTotalSpent(second, NEW) == 2 ether && _tokenTotalSpent(second, NEW) == 200e6 && _idTotalSpent(second, NEW) == 15;
    }

    /// The same for the heaviest answer a predecessor can give, one that
    /// takes nearly all the gas a question is given: starved, it leaves the
    /// most behind, a sixty-fourth of what it needed, and the install still
    /// has a write to make after each question, which that pays for none of.
    function test_noGasMakesACarryForgetATotal_theHeaviestAnswer() public {
        TotalsPredecessor heavy = new TotalsPredecessor();
        heavy.set(DAY, 1, 2 ether, 1, 200e6);
        heavy.setSpins(880);
        uint256 answer = gasleft();
        heavy.totalSpentBefore(address(account), OLD, 0);
        answer -= gasleft();
        assertGt(answer, 90_000, "a heavy answer");
        assertLt(answer, 100_000, "and one a question has the gas for");
        _sweep(
            address(account),
            abi.encodeCall(FuzzAccount.install, (second, abi.encodePacked(NEW, _as21(_carrying(second, address(heavy), 0))))),
            abi.encodeCall(FuzzAccount.install, (second, abi.encodePacked(NEW, _as21(_mandate(second))))),
            address(heavy),
            _heavyTotalsCarried
        );
    }

    /// The stand-in answers the same for the token and for the id, whose carried count is cut to its total.
    function _heavyTotalsCarried() internal view returns (bool) {
        return _nativeTotalSpent(second, NEW) == 2 ether && _tokenTotalSpent(second, NEW) == 200e6 && _idTotalSpent(second, NEW) == ID_TOTAL;
    }

    /// A carried count above the new total is cut to it: the mandate installs
    /// with its total spent, and refuses every charge. An owner lowers a total
    /// in place so (the review of #470, point 2); a total below a period's
    /// budget is still refused, which is about the numbers configured.
    function test_aMandateBornWithItsTotalSpentInstallsAndRefuses() public {
        _spendAndEnd();
        Mandate memory m = _carrying(second, address(first), 0);
        (m.nativeTotal, m.tokenTotals[0].total, m.idTotals[0].total) = (BUDGET, TOKEN_BUDGET, ID_BUDGET);
        _install(second, NEW, _as21(m));
        (uint128 total, uint128 spent) = second.total(address(account), NEW);
        assertEq(spent, total);
        assertEq(_tokenTotalSpent(second, NEW), TOKEN_BUDGET);
        assertEq(_idTotalSpent(second, NEW), ID_BUDGET);
        assertFalse(_accepts(second, NEW, _native(W + 2, 1)));
        assertFalse(_accepts(second, NEW, _token(W + 2, 1)));
        assertFalse(_accepts(second, NEW, _id(W + 2, 1)));
        // a plain call moving nothing still passes
        assertTrue(_accepts(second, NEW, _native(W + 2, 0)));
    }

    /// The views a successor reads answer for ended installations only.
    function test_theTotalsViewsBeforeAnswerForEndedInstallationsOnly() public {
        _install(first, OLD, _as21(_mandate(first)));
        vm.expectRevert(AgentPolicy.NotEnded.selector);
        first.totalSpentBefore(address(account), OLD, 0);
        vm.expectRevert(AgentPolicy.NotEnded.selector);
        first.tokenTotalSpentBefore(address(account), OLD, 0, TOKEN);
        assertTrue(_accepts(first, OLD, _native(W, CAP)));
        assertTrue(_accepts(first, OLD, _token(W, TOKEN_CAP)));
        account.uninstall(first, OLD);
        (uint128 total, uint128 spent) = first.totalSpentBefore(address(account), OLD, 0);
        assertEq(total, TOTAL);
        assertEq(spent, CAP);
        (total, spent) = first.tokenTotalSpentBefore(address(account), OLD, 0, TOKEN);
        assertEq(total, TOKEN_TOTAL);
        assertEq(spent, TOKEN_CAP);
        (total, spent) = first.tokenTotalSpentBefore(address(account), OLD, 0, first.idAsset(IDS, ID));
        assertEq(total, ID_TOTAL);
        vm.expectRevert(AgentPolicy.NotEnded.selector);
        first.totalSpentBefore(address(account), OLD, 1);
        // installed again without a total: its ended installation answers none
        _install(first, OLD, _as11(_mandate(first)));
        account.uninstall(first, OLD);
        (total, spent) = first.totalSpentBefore(address(account), OLD, 1);
        assertEq(total + spent, 0);
    }

    /// Whatever a predecessor answers for its totals, the installation that
    /// carries it accepts no operation the same mandate installed plainly
    /// (with its totals, without a predecessor) would refuse.
    function testFuzz_aCarriedTotalNeverAcceptsWhatAPlainInstallRefuses(
        uint128 total,
        uint128 totalSpent,
        uint128 tokenTotal,
        uint128 tokenTotalSpent,
        uint256 seed
    ) public {
        TotalsPredecessor answering = new TotalsPredecessor();
        answering.set(DAY, total, totalSpent, tokenTotal, tokenTotalSpent);
        FuzzAccount plain = new FuzzAccount();
        plain.install(first, abi.encodePacked(NEW, _as21(_mandate(first))));
        _install(first, NEW, _as21(_carrying(first, address(answering), 0)));
        for (uint256 i; i < 10; i++) {
            seed = uint256(keccak256(abi.encode(seed, i)));
            uint48 period = W + uint48(seed % 5);
            uint256 amount = (seed >> 16) % (2 * CAP);
            PackedUserOperation memory op;
            uint256 kind = (seed >> 4) % 3;
            if (kind == 0) op = _native(period, amount);
            else if (kind == 1) op = _token(period, amount % (2 * TOKEN_CAP));
            else op = _id(period, amount % (2 * ID_CAP));
            if (_accepts(first, NEW, op)) {
                op.sender = address(plain);
                bool plainly;
                try plain.validate(first, NEW, op) {
                    plainly = true;
                } catch {}
                assertTrue(plainly, "the carry accepted what a plain install refuses");
            }
        }
        (uint128 t, uint128 s) = first.total(address(account), NEW);
        assertLe(s, t);
        (t, s) = first.tokenTotal(address(account), NEW, TOKEN);
        assertLe(s, t);
    }

    // --- ERC-7562: the account's slots only ---

    /// Every slot of the policy a validation under totals reads or writes is
    /// `keccak256(account ‖ x) + n`; the widest value, `Config`, now takes
    /// four slots, `TokenState` three.
    function test_validationUnderTotalsTouchesOnlyTheAccountsSlots() public {
        _install(first, NEW, _as21(_mandate(first)));
        Execution[] memory legs = new Execution[](4);
        legs[0] = Execution(COUNTER, 0.1 ether, "");
        legs[1] = Execution(TOKEN, 0, abi.encodeWithSelector(ERC20_TRANSFER, PAYEE, 1e6));
        legs[2] = Execution(IDS, 0, abi.encodeWithSelector(ERC6909_TRANSFER, PAYEE, ID, 1));
        legs[3] = Execution(
            address(first),
            0,
            abi.encodeCall(AgentPolicy.x402Authorize, (TOKEN, address(account), PAYEE, 1e6, 0, _end(W), bytes32(uint256(9))))
        );
        vm.startMappingRecording();
        vm.record();
        assertTrue(_accepts(first, NEW, _batch(W, legs)));
        (bytes32[] memory reads, bytes32[] memory writes) = vm.accesses(address(first));
        assertGt(reads.length, 10);
        assertGt(writes.length, 5);
        for (uint256 i; i < reads.length; i++) {
            assertTrue(_isTheAccounts(reads[i]), "a slot read that is not keccak(account, x) + n");
        }
        for (uint256 i; i < writes.length; i++) {
            assertTrue(_isTheAccounts(writes[i]), "a slot written that is not keccak(account, x) + n");
        }
        vm.stopMappingRecording();
        // the four counters with a total were written
        assertEq(_nativeTotalSpent(first, NEW), 0.1 ether);
        assertEq(_tokenTotalSpent(first, NEW), 2e6);
        assertEq(_idTotalSpent(first, NEW), 1);
    }

    // --- what a charge reads ---

    /// The first slot of `layout[keccak256(mandate, what)][account]`, the
    /// mapping at `place` of `PolicyStorage.Layout`.
    function _slotOf(bytes memory what, uint256 place) internal view returns (uint256) {
        (, uint32 epoch,,,,) = first.configs(address(account), NEW);
        bytes32 key = keccak256(abi.encodePacked(keccak256(abi.encode(NEW, epoch)), what));
        return uint256(keccak256(abi.encode(address(account), keccak256(abi.encode(key, place)))));
    }

    /// Install says of each entry whether the mandate limits anything on its
    /// target: nothing on the counter and on the policy itself, so `unlimited`;
    /// not so for the token with a limit and the contract with id limits.
    function test_anEntryIsUnlimitedOnlyWhereTheMandateLimitsNothing() public {
        Mandate memory m = _mandate(first);
        _install(first, NEW, _as21(m));
        for (uint256 i; i < m.targets.length; i++) {
            bool limited = m.targets[i] == TOKEN || m.targets[i] == IDS;
            assertEq(
                vm.load(address(first), bytes32(_slotOf(abi.encode(m.targets[i], m.selectors[i]), 2))),
                limited ? bytes32(uint256(1)) : PLAIN_ENTRY,
                "an entry's kind and `unlimited`"
            );
        }
    }

    /// Whether validating `op` read the policy's slot.
    function _reads(PackedUserOperation memory op, uint256 slot) internal returns (bool) {
        uint256 state = vm.snapshotState();
        vm.record();
        assertTrue(_accepts(first, NEW, op));
        (bytes32[] memory reads,) = vm.accesses(address(first));
        vm.revertToState(state);
        for (uint256 i; i < reads.length; i++) {
            if (uint256(reads[i]) == slot) return true;
        }
        return false;
    }

    /// A call to a target without a limit asks for none, and a token's total
    /// is read only where it has one: a slot read for nothing costs every
    /// operation 2,100 gas.
    function test_aChargeReadsNoSlotItDoesNotNeed() public {
        PackedUserOperation memory plain = _single(W, COUNTER, 0.1 ether, "");
        PackedUserOperation memory transfer = _single(W, TOKEN, 0, abi.encodeWithSelector(ERC20_TRANSFER, PAYEE, 1e6));
        Mandate memory m = _mandate(first);
        _install(first, NEW, _as21(m));
        assertTrue(_reads(plain, _slotOf(abi.encode(COUNTER, bytes4(0)), 2)), "the entry");
        assertFalse(_reads(plain, _slotOf(abi.encode(COUNTER), 3) + 1), "the counter's limit");
        assertFalse(_reads(plain, _slotOf(abi.encode(COUNTER), 7)), "the counter's ids");
        assertTrue(_reads(transfer, _slotOf(abi.encode(TOKEN), 3) + 1), "the token's limit");
        assertFalse(_reads(transfer, _slotOf(abi.encode(TOKEN), 7)), "the token's ids");
        assertTrue(_reads(transfer, _slotOf(abi.encode(TOKEN), 6)), "the token's total");
        account.uninstall(first, NEW);
        m.tokenTotals = new AgentPolicy.TokenTotal[](0);
        _install(first, NEW, _as21(m));
        assertFalse(_reads(transfer, _slotOf(abi.encode(TOKEN), 6)), "a total the token does not have");
    }

    /// `tokenLimit()` answers its six words, the separator last, whatever the
    /// storage keeps beside them: here the period's marker and a total.
    function test_tokenLimitAnswersItsSixWords() public {
        _install(first, NEW, _as21(_mandate(first)));
        assertTrue(_accepts(first, NEW, _single(W, TOKEN, 0, abi.encodeWithSelector(ERC20_TRANSFER, PAYEE, 1e6))));
        (bool ok, bytes memory answer) =
            address(first).staticcall(abi.encodeCall(IAgentPolicy.tokenLimit, (address(account), NEW, TOKEN)));
        assertTrue(ok);
        assertEq(
            answer,
            abi.encode(uint256(TOKEN_CAP), uint256(TOKEN_BUDGET), uint256(1e6), uint256(1), uint256(1), DOMAIN)
        );
    }

    function _isTheAccounts(bytes32 slot) internal returns (bool) {
        for (uint256 n; n < 4; n++) {
            (bool found, bytes32 key,) = vm.getMappingKeyAndParentOf(address(first), bytes32(uint256(slot) - n));
            if (found && key == bytes32(uint256(uint160(address(account))))) return true;
        }
        return false;
    }
}

/// A predecessor of the #287 kind: it answers for its counts, and has no
/// view of a total.
contract OnlyCountsPredecessor {
    function spentBefore(address, bytes32, uint32) external pure returns (uint32, uint128, uint48, address, uint8) {
        return (uint32(1 days), 0, 0, address(0), 0);
    }

    function tokenSpentBefore(address, bytes32, uint32, address) external pure returns (uint128, uint48) {
        return (0, 0);
    }
}
