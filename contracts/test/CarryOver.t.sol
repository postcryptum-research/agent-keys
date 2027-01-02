// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {Test} from "forge-std/Test.sol";

import {AgentPolicy} from "../src/AgentPolicy.sol";
import {deployPolicy, deployPolicyBeforeRecords} from "./PolicyParts.sol";
import {IAgentPolicy} from "../src/policy/IAgentPolicy.sol";
import {PayeesFor} from "./PayeesFor.sol";
import {SafeNonceAssert} from "../src/SafeNonceAssert.sol";
import {TokenLimit} from "../src/policy/PolicyStorage.sol";
import {FuzzAccount} from "./PolicyFuzz.t.sol";
import {GasSweep} from "./GasSweep.sol";

import {Kernel} from "kernel/src/Kernel.sol";
import {PackedUserOperation} from "kernel/src/interfaces/PackedUserOperation.sol";
import {ExecMode} from "kernel/src/types/Types.sol";
import {ExecLib} from "kernel/src/utils/ExecLib.sol";
import {deployed} from "./Deployed.sol";

/// A predecessor that answers whatever the test sets. A predecessor the
/// owner pinned by code hash can only answer numbers, and no number may
/// refuse less than a fresh start (#287).
contract AnsweringPredecessor {
    uint32 internal period_;
    uint128 internal spent;
    uint48 internal seen;
    uint128 internal tokenSpent;
    uint48 internal tokenSeen;

    function set(uint32 p, uint128 s, uint48 n, uint128 ts, uint48 tn) external {
        (period_, spent, seen, tokenSpent, tokenSeen) = (p, s, n, ts, tn);
    }

    function spentBefore(address, bytes32, uint32) external view returns (uint32, uint128, uint48, address, uint8) {
        return (period_, spent, seen, address(0), 0);
    }

    function tokenSpentBefore(address, bytes32, uint32, address) external view returns (uint128, uint48) {
        return (tokenSpent, tokenSeen);
    }
}

/// A predecessor whose answer is one word, not a policy's five.
contract ShortPredecessor {
    fallback() external {
        assembly {
            return(0, 32)
        }
    }
}

/// A predecessor that refuses every question.
contract RevertingPredecessor {
    fallback() external {
        revert();
    }
}

/// A predecessor whose answer is six words, one more than a policy's five:
/// `abi.decode` alone would take it.
contract LongPredecessor {
    fallback() external {
        assembly {
            return(0, 192)
        }
    }
}

/// A predecessor that reverts with five words of data, the length of a
/// policy's answer: only the call's failure tells it from one.
contract RevertingWithAnAnswer {
    fallback() external {
        assembly {
            revert(0, 160)
        }
    }
}

/// What install asks of a venue's decoder: where the venue is.
contract QuietDecoder {
    address public immutable venue;
    address public immutable spender;

    constructor(address venue_, address spender_) {
        (venue, spender) = (venue_, spender_);
    }
}

/// A predecessor that answers for its counts as a policy does, and for its
/// guardian and a module's pause with whatever the test sets (#846): bytes
/// returned, or bytes reverted with, after as much work as the test sets.
contract BrakesPredecessor is AnsweringPredecessor {
    bytes internal guardianBytes;
    bytes internal pausedBytes;
    bool internal refuses;
    /// Turns of an empty loop before an answer: what makes it a heavy one
    uint256 public spins;

    function setSpins(uint256 spins_) external {
        spins = spins_;
    }

    function setBrakes(bytes calldata guardianBytes_, bytes calldata pausedBytes_, bool refuses_) external {
        (guardianBytes, pausedBytes, refuses) = (guardianBytes_, pausedBytes_, refuses_);
    }

    function guardianBefore(address, bytes32, uint32) external view {
        _say(guardianBytes);
    }

    function pausedBefore(address, bytes32, uint32, address) external view {
        _say(pausedBytes);
    }

    function _say(bytes memory words) internal view {
        for (uint256 i = spins; i != 0; i--) {}
        bool no = refuses;
        assembly {
            if no { revert(add(words, 32), mload(words)) }
            return(add(words, 32), mload(words))
        }
    }
}

/// A rotation that carries the spent amounts over (#287): the new
/// installation names an ended one, on another policy or on the same, and
/// starts from its counts. The policy is driven at its own interface, as in
/// `PolicyFuzz`: a refusal reverts, and no gas is charged, so the native
/// budget counts the value moved only. Each operation names the period it is
/// for in its signature, as Kernel hands the policy its part.
contract CarryOverTest is Test, GasSweep {
    bytes32 internal constant OLD = bytes32(bytes4(0x6f6c6431)); // "old1"
    bytes32 internal constant NEW = bytes32(bytes4(0x6e657731)); // "new1"
    address internal constant COUNTER = address(0xC0);
    address internal constant TOKEN = address(0x70C3);
    address internal constant IDS = address(0x6909);
    uint256 internal constant ID = 7;
    address internal constant PAYEE = address(0x1001);
    uint32 internal constant DAY = 1 days;
    uint48 internal constant UNTIL = 30_000 days;
    /// The period the operations name: a day of late 2024
    uint48 internal constant W = 20_000;

    uint128 internal constant CAP = 1 ether;
    uint128 internal constant BUDGET = 1.5 ether;
    uint128 internal constant TOKEN_CAP = 100e6;
    uint128 internal constant TOKEN_BUDGET = 150e6;
    uint128 internal constant ID_CAP = 10;
    uint128 internal constant ID_BUDGET = 15;

    bytes4 internal constant ERC20_TRANSFER = 0xa9059cbb;
    bytes4 internal constant ERC6909_TRANSFER = 0x095bcdb6;

    IAgentPolicy internal first;
    IAgentPolicy internal second;
    FuzzAccount internal account;
    /// What a pause can name (#846): a shape judge and two venues' decoders
    address internal judge;
    address internal venueOne;
    address internal venueTwo;

    function setUp() public {
        SafeNonceAssert nonceAssert = SafeNonceAssert(deployed("SafeNonceAssert"));
        first = deployPolicy(address(nonceAssert));
        second = deployPolicy(address(nonceAssert));
        account = new FuzzAccount();
        judge = deployed("SafeShapes");
        venueOne = address(new QuietDecoder(address(0x7E11), address(0x59E1)));
        venueTwo = address(new QuietDecoder(address(0x7E12), address(0x59E2)));
    }

    // --- the mandates ---

    /// The eleven-word form: a period and an id limit, no predecessor.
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

    /// The twelve-word form: the eleven and shape judges.
    struct Mandate12 {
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
    }

    /// The fourteen-word form: the eleven, shape judges, a native face.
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

    /// The eighteen-word form: the fourteen and a predecessor.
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

    /// Value to the counter, the token's `transfer`, the id's `transfer`.
    function _mandate(uint32 period, uint128 budget) internal pure returns (Mandate18 memory m) {
        m.targets = new address[](3);
        m.selectors = new bytes4[](3);
        (m.targets[0], m.selectors[0]) = (COUNTER, bytes4(0));
        (m.targets[1], m.selectors[1]) = (TOKEN, ERC20_TRANSFER);
        (m.targets[2], m.selectors[2]) = (IDS, ERC6909_TRANSFER);
        (m.maxValuePerOp, m.budget, m.validUntil, m.period) = (CAP, budget, UNTIL, period);
        m.tokens = new AgentPolicy.TokenCap[](1);
        m.tokens[0] = AgentPolicy.TokenCap(TOKEN, TOKEN_CAP, TOKEN_BUDGET, bytes32(0));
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

    function _as11(Mandate18 memory m) internal pure returns (bytes memory) {
        return _params(
            abi.encode(
                Mandate11(
                    m.targets, m.selectors, m.maxValuePerOp, m.budget, m.validUntil, m.tokens, m.validAfter, m.payees, m.period, m.venues, m.ids
                )
            )
        );
    }

    function _as12(Mandate18 memory m) internal pure returns (bytes memory) {
        return _params(
            abi.encode(
                Mandate12(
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
                    m.shapes
                )
            )
        );
    }

    function _as14(Mandate18 memory m) internal pure returns (bytes memory) {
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

    function _as18(Mandate18 memory m) internal pure returns (bytes memory) {
        return _params(abi.encode(m));
    }

    /// The new mandate naming `(policy, id, epoch)` of this account
    function _carrying(Mandate18 memory m, address policy, bytes32 id, uint32 epoch) internal view returns (bytes memory) {
        m.carry = AgentPolicy.Predecessor(policy, policy.codehash, id, epoch);
        return _as18(m);
    }

    function _install(IAgentPolicy p, bytes32 id, bytes memory params) internal {
        account.install(p, abi.encodePacked(id, params));
    }

    function _installs(IAgentPolicy p, bytes32 id, bytes memory params) internal returns (bool ok) {
        try account.install(p, abi.encodePacked(id, params)) {
            ok = true;
        } catch {}
    }

    // --- operations ---

    function _op(uint48 period, address target, uint256 value, bytes memory data)
        internal
        view
        returns (PackedUserOperation memory op)
    {
        op.sender = address(account);
        op.callData =
            abi.encodeWithSelector(Kernel.execute.selector, ExecMode.wrap(bytes32(0)), ExecLib.encodeSingle(target, value, data));
        op.signature = abi.encodePacked(period);
    }

    function _native(uint48 period, uint256 value) internal view returns (PackedUserOperation memory) {
        return _op(period, COUNTER, value, "");
    }

    function _token(uint48 period, uint256 amount) internal view returns (PackedUserOperation memory) {
        return _op(period, TOKEN, 0, abi.encodeWithSelector(ERC20_TRANSFER, PAYEE, amount));
    }

    function _id(uint48 period, uint256 amount) internal view returns (PackedUserOperation memory) {
        return _op(period, IDS, 0, abi.encodeWithSelector(ERC6909_TRANSFER, PAYEE, ID, amount));
    }

    function _accepts(FuzzAccount a, IAgentPolicy p, bytes32 id, PackedUserOperation memory op) internal returns (bool ok) {
        try a.validate(p, id, op) {
            ok = true;
        } catch {}
    }

    /// The old mandate on `first`, with 0.6 ether, 60 tokens and 6 of the id
    /// spent in period `W`, then uninstalled: epoch 0 ended.
    function _spendAndEnd(uint32 period) internal {
        _install(first, OLD, _as11(_mandate(period, BUDGET)));
        assertTrue(_accepts(account, first, OLD, _native(W, 0.6 ether)));
        assertTrue(_accepts(account, first, OLD, _token(W, 60e6)));
        assertTrue(_accepts(account, first, OLD, _id(W, 6)));
        account.uninstall(first, OLD);
    }

    function _spent(IAgentPolicy p, bytes32 id) internal view returns (uint128 native, uint128 tokens, uint128 ids) {
        (,,,, native,) = p.configs(address(account), id);
        tokens = p.tokenLimit(address(account), id, TOKEN).spent;
        ids = p.tokenLimit(address(account), id, p.idAsset(IDS, ID)).spent;
    }

    // --- what is carried ---

    /// A rotation to another policy: the native, token and id counts and
    /// the period they count for go on, and the budgets' remainder is what
    /// the old installation left. Also the test of a break that ignores the
    /// predecessor's answer (house rule 2): with it, every count reads 0.
    function test_carriesTheCountsToAnotherPolicy() public {
        _spendAndEnd(DAY);
        _install(second, NEW, _carrying(_mandate(DAY, BUDGET), address(first), OLD, 0));
        (uint128 native, uint128 tokens, uint128 ids) = _spent(second, NEW);
        assertEq(native, 0.6 ether);
        assertEq(tokens, 60e6);
        assertEq(ids, 6);
        (, uint48 seen) = second.period(address(account), NEW);
        assertEq(seen, W + 1);
        // the remainder, exactly: 0.9 ether, 90 tokens, 9 of the id
        assertFalse(_accepts(account, second, NEW, _native(W, 0.9 ether + 1)));
        assertTrue(_accepts(account, second, NEW, _native(W, 0.9 ether)));
        assertFalse(_accepts(account, second, NEW, _token(W, 90e6 + 1)));
        assertTrue(_accepts(account, second, NEW, _token(W, 90e6)));
        assertFalse(_accepts(account, second, NEW, _id(W, 10)));
        assertTrue(_accepts(account, second, NEW, _id(W, 9)));
        // an earlier period than the old installation saw stays refused
        assertFalse(_accepts(account, second, NEW, _native(W - 1, 1)));
        // the next period starts every budget afresh, as without a carry
        assertTrue(_accepts(account, second, NEW, _native(W + 1, CAP)));
        assertTrue(_accepts(account, second, NEW, _token(W + 1, TOKEN_CAP)));
    }

    /// The same, back onto the same policy under the same id: the id's
    /// `Config` holds the old counts until this install writes it, and they
    /// are read before.
    function test_carriesTheCountsOnTheSamePolicyAndId() public {
        _spendAndEnd(DAY);
        _install(first, OLD, _carrying(_mandate(DAY, BUDGET), address(first), OLD, 0));
        (uint128 native, uint128 tokens, uint128 ids) = _spent(first, OLD);
        assertEq(native, 0.6 ether);
        assertEq(tokens, 60e6);
        assertEq(ids, 6);
        assertFalse(_accepts(account, first, OLD, _native(W, 0.9 ether + 1)));
    }

    /// One budget over the mandate's life (no period) carries as well.
    function test_carriesLifetimeCounts() public {
        _spendAndEnd(0);
        _install(second, NEW, _carrying(_mandate(0, BUDGET), address(first), OLD, 0));
        (uint128 native, uint128 tokens, uint128 ids) = _spent(second, NEW);
        assertEq(native, 0.6 ether);
        assertEq(tokens, 60e6);
        assertEq(ids, 6);
        assertFalse(_accepts(account, second, NEW, _native(0, 0.9 ether + 1)));
    }

    /// The predecessor's id is the one read (house rule 2: a break that asks
    /// with the new id). Here the new id has an ended installation of its
    /// own on the same policy, with other counts: a break reading it would
    /// carry 0.2 ether, not 0.6.
    function test_readsThePredecessorsIdNotTheNewOne() public {
        _install(first, NEW, _as11(_mandate(DAY, BUDGET)));
        assertTrue(_accepts(account, first, NEW, _native(W, 0.2 ether)));
        account.uninstall(first, NEW);
        _spendAndEnd(DAY);
        // NEW's epoch is 1 now; the predecessor is OLD's epoch 0
        _install(first, NEW, _carrying(_mandate(DAY, BUDGET), address(first), OLD, 0));
        (uint128 native,,) = _spent(first, NEW);
        assertEq(native, 0.6 ether);
    }

    /// A count above the new budget is cut to it, so `spent` stays within
    /// `budget` and the budget reads as used up.
    function test_cutsACountToTheNewBudget() public {
        _spendAndEnd(DAY);
        _install(second, NEW, _carrying(_mandate(DAY, 0.5 ether), address(first), OLD, 0));
        (uint128 native,,) = _spent(second, NEW);
        assertEq(native, 0.5 ether);
        assertFalse(_accepts(account, second, NEW, _native(W, 1)));
    }

    /// The token's and the id's counts are cut to their new budgets as the
    /// native one is: 60 tokens and 6 of the id against budgets of 50 and 5.
    function test_cutsTokenAndIdCountsToTheNewBudgets() public {
        _spendAndEnd(DAY);
        Mandate18 memory m = _mandate(DAY, BUDGET);
        m.tokens[0].budget = 50e6;
        m.ids[0].budget = 5;
        _install(second, NEW, _carrying(m, address(first), OLD, 0));
        (, uint128 tokens, uint128 ids) = _spent(second, NEW);
        assertEq(tokens, 50e6);
        assertEq(ids, 5);
        assertFalse(_accepts(account, second, NEW, _token(W, 1)));
        assertFalse(_accepts(account, second, NEW, _id(W, 1)));
    }

    // --- what is not carried ---

    /// Another period length: a count is of a window, so every count starts
    /// afresh, as the review says.
    function test_anotherPeriodStartsAfresh() public {
        _spendAndEnd(DAY);
        _install(second, NEW, _carrying(_mandate(7 * DAY, BUDGET), address(first), OLD, 0));
        (uint128 native, uint128 tokens, uint128 ids) = _spent(second, NEW);
        assertEq(native + tokens + ids, 0);
        (, uint48 seen) = second.period(address(account), NEW);
        assertEq(seen, 0);
    }

    /// Another native face: the native count holds the face's charges, so it
    /// starts afresh; the token and id counts go on.
    function test_anotherNativeFaceStartsTheNativeCountAfresh() public {
        Mandate18 memory old = _mandate(DAY, BUDGET);
        old.face = AgentPolicy.NativeFace(TOKEN, 6);
        _install(first, OLD, _as14(old));
        // half a token of six decimals: 0.5 ether of native value too
        assertTrue(_accepts(account, first, OLD, _token(W, 5e5)));
        account.uninstall(first, OLD);
        (,,,, uint128 oldNative,) = first.configs(address(account), OLD);
        assertGt(oldNative, 0);
        _install(second, NEW, _carrying(_mandate(DAY, BUDGET), address(first), OLD, 0));
        (uint128 native, uint128 tokens,) = _spent(second, NEW);
        assertEq(native, 0);
        assertEq(tokens, 5e5);
    }

    // --- refusals ---

    /// The predecessor must have ended (house rule 2: a break that drops the
    /// check). Still installed, its remainder could be spent there as well
    /// as here: the install is refused, and both remainders stay one.
    function test_refusesAPredecessorStillInstalled() public {
        _install(first, OLD, _as11(_mandate(DAY, BUDGET)));
        assertTrue(_accepts(account, first, OLD, _native(W, 0.6 ether)));
        assertFalse(_installs(second, NEW, _carrying(_mandate(DAY, BUDGET), address(first), OLD, 0)));
        // nor may it name the epoch it will have after its uninstall
        assertFalse(_installs(second, NEW, _carrying(_mandate(DAY, BUDGET), address(first), OLD, 1)));
    }

    /// Only the id's last installation, while the id is not installed again:
    /// its native counts are in the id's `Config` until the next install.
    function test_refusesAnInstallationThatIsNotTheLast() public {
        _spendAndEnd(DAY);
        // installed again: epoch 1 is current, and epoch 0's native counts are gone
        _install(first, OLD, _as11(_mandate(DAY, BUDGET)));
        assertFalse(_installs(second, NEW, _carrying(_mandate(DAY, BUDGET), address(first), OLD, 0)));
        account.uninstall(first, OLD);
        assertFalse(_installs(second, NEW, _carrying(_mandate(DAY, BUDGET), address(first), OLD, 0)));
        assertTrue(_installs(second, NEW, _carrying(_mandate(DAY, BUDGET), address(first), OLD, 1)));
    }

    /// The counts read are the installing account's own: another account
    /// naming this one's installation finds none of its own, and is refused.
    function test_refusesAnotherAccountsInstallation() public {
        _spendAndEnd(DAY);
        FuzzAccount other = new FuzzAccount();
        bytes memory params = _carrying(_mandate(DAY, BUDGET), address(first), OLD, 0);
        vm.expectRevert(AgentPolicy.InvalidConfig.selector);
        other.install(second, abi.encodePacked(NEW, params));
    }

    /// The predecessor's code must be the code the owner pinned, and code.
    function test_refusesAPredecessorThatIsNotThePinnedCode() public {
        _spendAndEnd(DAY);
        Mandate18 memory m = _mandate(DAY, BUDGET);
        m.carry = AgentPolicy.Predecessor(address(first), keccak256("other code"), OLD, 0);
        assertFalse(_installs(second, NEW, _as18(m)));
        m.carry = AgentPolicy.Predecessor(address(0xDEAD), bytes32(0), OLD, 0);
        assertFalse(_installs(second, NEW, _as18(m)));
        m.carry = AgentPolicy.Predecessor(address(0xDEAD), keccak256(""), OLD, 0);
        assertFalse(_installs(second, NEW, _as18(m)));
    }

    /// A predecessor's address and epoch within their types' widths.
    function test_refusesWordsOutOfTheirWidths() public {
        _spendAndEnd(DAY);
        bytes memory params = _carrying(_mandate(DAY, BUDGET), address(first), OLD, 0);
        assertTrue(params.length >= 576);
        // the address word (the fifteenth) with a bit above its 160
        bytes memory dirtyPolicy = bytes.concat(params);
        dirtyPolicy[448] = 0x01;
        assertFalse(_installs(second, NEW, dirtyPolicy));
        // the epoch word (the eighteenth) with a bit above its 32
        bytes memory dirtyEpoch = bytes.concat(params);
        dirtyEpoch[544] = 0x01;
        assertFalse(_installs(second, NEW, dirtyEpoch));
        assertTrue(_installs(second, NEW, params));
    }

    /// Any answer but a policy's refuses the install: the owner asked for
    /// the carry, and a fresh start instead would refill the budgets.
    function test_refusesAnAnswerThatIsNotAPolicys() public {
        Mandate18 memory m = _mandate(DAY, BUDGET);
        address short = address(new ShortPredecessor());
        m.carry = AgentPolicy.Predecessor(short, short.codehash, OLD, 0);
        assertFalse(_installs(second, NEW, _as18(m)));
        address reverting = address(new RevertingPredecessor());
        m.carry = AgentPolicy.Predecessor(reverting, reverting.codehash, OLD, 0);
        assertFalse(_installs(second, NEW, _as18(m)));
    }

    /// An answer longer than asked is refused, though `abi.decode` would read
    /// its first five words.
    function test_refusesAnAnswerLongerThanAsked() public {
        Mandate18 memory m = _mandate(DAY, BUDGET);
        address long = address(new LongPredecessor());
        m.carry = AgentPolicy.Predecessor(long, long.codehash, OLD, 0);
        assertFalse(_installs(second, NEW, _as18(m)));
    }

    /// A revert is refused even when its data has an answer's length.
    function test_refusesARevertThatHasAnAnswersLength() public {
        Mandate18 memory m = _mandate(DAY, BUDGET);
        address reverting = address(new RevertingWithAnAnswer());
        m.carry = AgentPolicy.Predecessor(reverting, reverting.codehash, OLD, 0);
        assertFalse(_installs(second, NEW, _as18(m)));
    }

    /// The eighteen-word form may name no native face; with one, as in the
    /// fourteen-word form, a token with a limit.
    function test_theNativeFaceIsOptionalInTheEighteenWordForm() public {
        _spendAndEnd(DAY);
        Mandate18 memory m = _mandate(DAY, BUDGET);
        m.face = AgentPolicy.NativeFace(address(0), 6);
        assertFalse(_installs(second, NEW, _carrying(m, address(first), OLD, 0)));
        m.face = AgentPolicy.NativeFace(address(0xBAD), 6);
        assertFalse(_installs(second, NEW, _carrying(m, address(first), OLD, 0)));
        m.face = AgentPolicy.NativeFace(TOKEN, 6);
        assertTrue(_installs(second, NEW, _carrying(m, address(first), OLD, 0)));
        (address face, uint8 decimals) = second.nativeFace(address(account), NEW);
        assertEq(face, TOKEN);
        assertEq(decimals, 6);
    }

    /// The views a successor reads answer for ended installations only.
    function test_theViewsAnswerForEndedInstallationsOnly() public {
        _install(first, OLD, _as11(_mandate(DAY, BUDGET)));
        vm.expectRevert(AgentPolicy.NotEnded.selector);
        first.spentBefore(address(account), OLD, 0);
        vm.expectRevert(AgentPolicy.NotEnded.selector);
        first.tokenSpentBefore(address(account), OLD, 0, TOKEN);
        assertTrue(_accepts(account, first, OLD, _token(W, 60e6)));
        account.uninstall(first, OLD);
        (uint32 seconds_,,,,) = first.spentBefore(address(account), OLD, 0);
        assertEq(seconds_, DAY);
        (uint128 spent, uint48 seen) = first.tokenSpentBefore(address(account), OLD, 0, TOKEN);
        assertEq(spent, 60e6);
        assertEq(seen, W + 1);
        vm.expectRevert(AgentPolicy.NotEnded.selector);
        first.spentBefore(address(account), OLD, 1);
    }

    /// A window no operation can reach under the new period is refused at
    /// install (#301): with it carried, every operation would be refused for
    /// good. The last window that is reachable installs, and an operation
    /// that names it is accepted; the one after it is refused.
    function test_refusesAWindowNoOperationCanReach() public {
        AnsweringPredecessor answering = new AnsweringPredecessor();
        Mandate18 memory m = _mandate(DAY, BUDGET);
        // valid to the end of the 48-bit clock, so the last window is within the mandate's own
        m.validUntil = type(uint48).max - 1;
        m.carry = AgentPolicy.Predecessor(address(answering), address(answering).codehash, OLD, 0);
        answering.set(DAY, 0, type(uint48).max, 0, 0);
        assertFalse(_installs(first, NEW, _as18(m)));
        uint48 last = uint48(uint256(type(uint48).max) / DAY);
        answering.set(DAY, 0, last + 1, 0, 0);
        assertFalse(_installs(first, NEW, _as18(m)));
        answering.set(DAY, 0, last, 0, 0);
        assertTrue(_installs(first, NEW, _as18(m)));
        assertTrue(_accepts(account, first, NEW, _native(last - 1, 1)));
    }

    /// A window that starts at or after the mandate's last second is refused
    /// at install too: each window is cut to `validUntil`, so no operation
    /// could pass. The mandate here ends at 30,000 days: the window that
    /// starts there is refused, the one before it installs and accepts.
    function test_refusesAWindowAfterTheMandatesEnd() public {
        AnsweringPredecessor answering = new AnsweringPredecessor();
        Mandate18 memory m = _mandate(DAY, BUDGET);
        m.carry = AgentPolicy.Predecessor(address(answering), address(answering).codehash, OLD, 0);
        uint48 atTheEnd = uint48(UNTIL / DAY) + 1;
        answering.set(DAY, 0, atTheEnd, 0, 0);
        assertFalse(_installs(first, NEW, _as18(m)));
        answering.set(DAY, 0, atTheEnd - 1, 0, 0);
        assertTrue(_installs(first, NEW, _as18(m)));
        assertTrue(_accepts(account, first, NEW, _native(atTheEnd - 2, 1)));
    }

    /// A carry with budget left still accepts in the current period: whatever
    /// window up to the current one the predecessor answers, and whatever
    /// count leaves room, a transfer within the room passes (#301).
    function testFuzz_aCarryWithRoomStillAccepts(uint48 seen, uint128 spent, uint256 amount) public {
        seen = uint48(bound(seen, 0, W + 1));
        spent = uint128(bound(spent, 0, BUDGET - 1));
        uint256 room = BUDGET - spent < CAP ? BUDGET - spent : CAP;
        amount = bound(amount, 1, room);
        AnsweringPredecessor answering = new AnsweringPredecessor();
        answering.set(DAY, spent, seen, 0, 0);
        Mandate18 memory m = _mandate(DAY, BUDGET);
        m.carry = AgentPolicy.Predecessor(address(answering), address(answering).codehash, OLD, 0);
        _install(first, NEW, _as18(m));
        assertTrue(_accepts(account, first, NEW, _native(W, amount)));
    }

    // --- the property ---

    /// Whatever a predecessor answers, the installation that carries it
    /// accepts no operation the same mandate installed plainly would refuse
    /// (#287). Two accounts get the same mandate, one plainly and one with a
    /// predecessor answering the fuzzed numbers, under the same period or
    /// another; then the same operations. The plain one is given the
    /// operations the carrying one accepted, so their histories stay the
    /// same, and it must accept each.
    function testFuzz_aCarryNeverAcceptsWhatAPlainInstallRefuses(
        bool samePeriod,
        uint128 spent,
        uint48 seen,
        uint128 tokenSpent,
        uint48 tokenSeen,
        uint256 seed
    ) public {
        AnsweringPredecessor answering = new AnsweringPredecessor();
        answering.set(samePeriod ? DAY : 7 * DAY, spent, seen, tokenSpent, tokenSeen);
        FuzzAccount plain = new FuzzAccount();
        plain.install(first, abi.encodePacked(NEW, _as11(_mandate(DAY, BUDGET))));
        Mandate18 memory m = _mandate(DAY, BUDGET);
        m.carry = AgentPolicy.Predecessor(address(answering), address(answering).codehash, OLD, 0);
        // an answer the install refuses (a window out of reach, #301) accepts nothing at all
        if (!_installs(first, NEW, _as18(m))) return;
        for (uint256 i; i < 8; i++) {
            seed = uint256(keccak256(abi.encode(seed, i)));
            // a period about W, a kind, an amount about the limits
            uint48 period = W - 1 + uint48(seed % 4);
            uint256 amount = (seed >> 8) % 4 == 0 ? (seed >> 16) : (seed >> 16) % (2 * CAP);
            PackedUserOperation memory op;
            uint256 kind = (seed >> 4) % 3;
            if (kind == 0) op = _native(period, amount);
            else if (kind == 1) op = _token(period, amount % (2 * TOKEN_CAP));
            else op = _id(period, amount % (2 * ID_CAP));
            if (_accepts(account, first, NEW, op)) {
                op.sender = address(plain);
                assertTrue(_accepts(plain, first, NEW, op), "the carry accepted what a plain install refuses");
            }
        }
    }

    // --- the guardian and the pauses (#846) ---

    address internal constant KEEPER = address(0x6EE9);

    /// The mandate with its shape judge and its two venues.
    function _modules(Mandate18 memory m) internal view returns (Mandate18 memory) {
        m.shapes = new AgentPolicy.ShapeJudge[](1);
        m.shapes[0] = AgentPolicy.ShapeJudge(judge, judge.codehash);
        m.venues = new AgentPolicy.Venue[](2);
        m.venues[0] = AgentPolicy.Venue(venueOne, venueOne.codehash, keccak256("one"));
        m.venues[1] = AgentPolicy.Venue(venueTwo, venueTwo.codehash, keccak256("two"));
        return m;
    }

    /// The owner's and the guardian's own calls: a guardian named, the judge
    /// paused by the owner, one venue by the guardian, the other by both.
    /// Each bit alone, and the two together.
    function _brake(IAgentPolicy p, bytes32 id) internal {
        vm.prank(address(account));
        p.setGuardian(id, KEEPER);
        vm.prank(address(account));
        p.pause(address(account), id, judge, true);
        vm.prank(KEEPER);
        p.pause(address(account), id, venueOne, true);
        vm.prank(address(account));
        p.pause(address(account), id, venueTwo, true);
        vm.prank(KEEPER);
        p.pause(address(account), id, venueTwo, true);
    }

    /// The old mandate with its modules on `p`, with those calls made or
    /// not, then uninstalled: epoch 0 ended.
    function _endWithModules(IAgentPolicy p, bool braked) internal {
        _install(p, OLD, _as12(_modules(_mandate(DAY, BUDGET))));
        if (braked) _brake(p, OLD);
        account.uninstall(p, OLD);
    }

    /// The new mandate with the same modules, naming `OLD` on `from`.
    function _continuing(address from) internal view returns (bytes memory) {
        return _carrying(_modules(_mandate(DAY, BUDGET)), from, OLD, 0);
    }

    /// Who holds a module paused: 1 the owner, 2 the guardian.
    function _bits(IAgentPolicy p, bytes32 id, address module) internal view returns (uint256) {
        (bool byOwner, bool byGuardian) = p.pauseFlags(address(account), id, module);
        return (byOwner ? 1 : 0) | (byGuardian ? 2 : 0);
    }

    function _isBraked(IAgentPolicy p, bytes32 id) internal view returns (bool) {
        return p.guardian(address(account), id) == KEEPER && _bits(p, id, judge) == 1 && _bits(p, id, venueOne) == 2
            && _bits(p, id, venueTwo) == 3;
    }

    function _assertBraked(IAgentPolicy p, bytes32 id) internal view {
        assertEq(p.guardian(address(account), id), KEEPER, "the guardian");
        assertEq(_bits(p, id, judge), 1, "the judge, paused by the owner");
        assertEq(_bits(p, id, venueOne), 2, "a venue, paused by the guardian");
        assertEq(_bits(p, id, venueTwo), 3, "a venue, paused by both");
    }

    function _assertNoBrake(IAgentPolicy p, bytes32 id) internal view {
        assertEq(p.guardian(address(account), id), address(0), "no guardian");
        assertEq(_bits(p, id, judge) | _bits(p, id, venueOne) | _bits(p, id, venueTwo), 0, "nothing paused");
    }

    /// A rotation lifts no brake (#846): the guardian, and each module's
    /// pause with who set it, go on to another policy, and each may still
    /// lift what was theirs. Also the test of a break that drops the
    /// guardian, or a bit (house rule 2).
    function test_carriesTheGuardianAndThePausesToAnotherPolicy() public {
        _endWithModules(first, true);
        vm.expectEmit(address(second));
        emit IAgentPolicy.GuardianSet(address(account), NEW, KEEPER);
        vm.expectEmit(address(second));
        emit IAgentPolicy.ModulePaused(address(account), NEW, judge, true);
        vm.expectEmit(address(second));
        emit IAgentPolicy.ModulePaused(address(account), NEW, venueOne, true);
        vm.expectEmit(address(second));
        emit IAgentPolicy.ModulePaused(address(account), NEW, venueTwo, true);
        _install(second, NEW, _continuing(address(first)));
        _assertBraked(second, NEW);
        // the guardian lifts its own pause, and neither the owner's nor the owner's half
        vm.startPrank(KEEPER);
        second.pause(address(account), NEW, venueOne, false);
        second.pause(address(account), NEW, venueTwo, false);
        second.pause(address(account), NEW, judge, false);
        vm.stopPrank();
        assertEq(_bits(second, NEW, venueOne), 0, "the guardian's own");
        assertEq(_bits(second, NEW, venueTwo), 1, "the owner's half stands");
        assertEq(_bits(second, NEW, judge), 1, "the owner's stands");
        // the owner lifts all
        vm.startPrank(address(account));
        second.pause(address(account), NEW, venueTwo, false);
        second.pause(address(account), NEW, judge, false);
        vm.stopPrank();
        assertEq(_bits(second, NEW, venueTwo) | _bits(second, NEW, judge), 0, "lifted by the owner");
    }

    /// The same onto the same policy, which reads its own record.
    function test_carriesTheGuardianAndThePausesOnTheSamePolicy() public {
        _endWithModules(first, true);
        _install(first, NEW, _continuing(address(first)));
        _assertBraked(first, NEW);
    }

    /// The same back under the same id.
    function test_carriesTheGuardianAndThePausesOnTheSamePolicyAndId() public {
        _endWithModules(first, true);
        _install(first, OLD, _continuing(address(first)));
        _assertBraked(first, OLD);
    }

    /// What a carry leaves is what the owner's and the guardian's own calls
    /// leave: the slots the new mandate's install writes hold the same
    /// whether the brakes were set under the old mandate and carried, or set
    /// under the new one by `setGuardian` and `pause`. A judge's pins and a
    /// venue's tag are in no view; here they are held slot by slot. Also the
    /// test of a break that leaves a judge's pins or a venue's tag unpaused.
    function _sameAsTheirOwnCalls(IAgentPolicy from, IAgentPolicy to, bytes32 id) internal {
        bytes memory params = _continuing(address(from));
        uint256 snap = vm.snapshotState();
        _endWithModules(from, true);
        vm.record();
        _install(to, id, params);
        (, bytes32[] memory slots) = vm.accesses(address(to));
        bytes32[] memory carried = new bytes32[](slots.length);
        for (uint256 i; i < slots.length; i++) {
            carried[i] = vm.load(address(to), slots[i]);
        }
        vm.revertToState(snap);
        _endWithModules(from, false);
        vm.record();
        _install(to, id, params);
        _brake(to, id);
        (, bytes32[] memory theirs) = vm.accesses(address(to));
        assertGt(slots.length, 0);
        for (uint256 i; i < slots.length; i++) {
            assertEq(vm.load(address(to), slots[i]), carried[i], "a slot the carry wrote holds something else");
        }
        for (uint256 i; i < theirs.length; i++) {
            bool found;
            for (uint256 j; j < slots.length && !found; j++) {
                found = slots[j] == theirs[i];
            }
            assertTrue(found, "a slot their own calls write, and the carry does not");
        }
    }

    function test_aCarryLeavesWhatTheirOwnCallsLeave_anotherPolicy() public {
        _sameAsTheirOwnCalls(first, second, NEW);
    }

    function test_aCarryLeavesWhatTheirOwnCallsLeave_theSamePolicy() public {
        _sameAsTheirOwnCalls(first, first, NEW);
    }

    function test_aCarryLeavesWhatTheirOwnCallsLeave_theSamePolicyAndId() public {
        _sameAsTheirOwnCalls(first, first, OLD);
    }

    /// A pause goes on with its module: a module the new mandate does not
    /// name carries nothing, and one the old mandate did not name starts
    /// unpaused.
    function test_aPauseGoesOnWithItsModuleOnly() public {
        _endWithModules(first, true);
        address venueThree = address(new QuietDecoder(address(0x7E13), address(0x59E3)));
        Mandate18 memory m = _modules(_mandate(DAY, BUDGET));
        m.venues[1] = AgentPolicy.Venue(venueThree, venueThree.codehash, keccak256("three"));
        _install(second, NEW, _carrying(m, address(first), OLD, 0));
        assertEq(_bits(second, NEW, judge), 1);
        assertEq(_bits(second, NEW, venueOne), 2);
        assertEq(_bits(second, NEW, venueTwo), 0, "not a module of the new mandate");
        assertEq(_bits(second, NEW, venueThree), 0, "not a module of the old one");
        // and it is no module to pause
        vm.prank(address(account));
        vm.expectRevert();
        second.pause(address(account), NEW, venueTwo, true);
    }

    /// The carry is of the installation the mandate names, and of nothing
    /// else: a mandate that names none starts with no guardian and nothing
    /// paused, under another id and under the same.
    function test_aMandateThatNamesNoPredecessorStartsWithNoBrake() public {
        _endWithModules(first, true);
        _install(first, NEW, _as12(_modules(_mandate(DAY, BUDGET))));
        _assertNoBrake(first, NEW);
        _install(first, OLD, _as12(_modules(_mandate(DAY, BUDGET))));
        _assertNoBrake(first, OLD);
    }

    /// The predecessor's id and installation are the ones read (house rule
    /// 2: a break that reads with the new id). The new id has an ended
    /// installation of its own on the same policy, with another guardian and
    /// nothing paused: a break reading it would carry those.
    function test_readsThePredecessorsBrakesNotTheNewIds() public {
        _install(first, NEW, _as12(_modules(_mandate(DAY, BUDGET))));
        vm.prank(address(account));
        first.setGuardian(NEW, address(0xBAD));
        account.uninstall(first, NEW);
        _endWithModules(first, true);
        _install(first, NEW, _continuing(address(first)));
        _assertBraked(first, NEW);
    }

    /// A policy from before #846 has no view of its guardian or its pauses:
    /// its counts are carried and no brake is, and the install is not
    /// refused. The owner's tools carry those by the owner's word (#838).
    function test_aPolicyFromBeforeCarriesItsCountsAndNoBrake() public {
        IAgentPolicy earlier = deployPolicyBeforeRecords(deployed("SafeNonceAssert"));
        _install(earlier, OLD, _as12(_modules(_mandate(DAY, BUDGET))));
        assertTrue(_accepts(account, earlier, OLD, _native(W, 0.6 ether)));
        _brake(earlier, OLD);
        account.uninstall(earlier, OLD);
        _install(second, NEW, _continuing(address(earlier)));
        (uint128 native,,) = _spent(second, NEW);
        assertEq(native, 0.6 ether, "the count goes on");
        _assertNoBrake(second, NEW);
    }

    /// The two views answer for any ended installation, as
    /// `tokenSpentBefore` does, and for none still in force.
    function test_theBrakesViewsAnswerForEndedInstallationsOnly() public {
        _install(first, OLD, _as12(_modules(_mandate(DAY, BUDGET))));
        _brake(first, OLD);
        vm.expectRevert(AgentPolicy.NotEnded.selector);
        first.guardianBefore(address(account), OLD, 0);
        vm.expectRevert(AgentPolicy.NotEnded.selector);
        first.pausedBefore(address(account), OLD, 0, judge);
        account.uninstall(first, OLD);
        assertEq(first.guardianBefore(address(account), OLD, 0), KEEPER);
        assertEq(first.pausedBefore(address(account), OLD, 0, judge), 1);
        assertEq(first.pausedBefore(address(account), OLD, 0, venueOne), 2);
        assertEq(first.pausedBefore(address(account), OLD, 0, venueTwo), 3);
        assertEq(first.pausedBefore(address(account), OLD, 0, address(0xDEAD)), 0, "no module of it");
        vm.expectRevert(AgentPolicy.NotEnded.selector);
        first.guardianBefore(address(account), OLD, 1);
        vm.expectRevert(AgentPolicy.NotEnded.selector);
        first.pausedBefore(address(account), OLD, 1, judge);
        // installed again: the ended installation still answers, the one in force does not
        _install(first, OLD, _as12(_modules(_mandate(DAY, BUDGET))));
        assertEq(first.guardianBefore(address(account), OLD, 0), KEEPER);
        assertEq(first.pausedBefore(address(account), OLD, 0, venueTwo), 3);
        vm.expectRevert(AgentPolicy.NotEnded.selector);
        first.guardianBefore(address(account), OLD, 1);
        vm.expectRevert(AgentPolicy.NotEnded.selector);
        first.pausedBefore(address(account), OLD, 1, venueTwo);
    }

    /// Only a policy's answer is taken: an address for the guardian, the two
    /// bits for a pause, one word each. And only a refusal without a word is
    /// read as a policy from before the views: one that refuses with data
    /// refuses the install.
    function test_refusesABrakesAnswerThatIsNotAPolicys() public {
        BrakesPredecessor answering = new BrakesPredecessor();
        answering.set(DAY, 0, 0, 0, 0);
        bytes memory params = _continuing(address(answering));
        bytes memory keeper = abi.encode(KEEPER);
        bytes memory both = abi.encode(uint256(3));
        // the control: its answers are carried
        uint256 snap = vm.snapshotState();
        answering.setBrakes(keeper, both, false);
        _install(second, NEW, params);
        assertEq(second.guardian(address(account), NEW), KEEPER);
        assertEq(_bits(second, NEW, judge) & _bits(second, NEW, venueOne) & _bits(second, NEW, venueTwo), 3);
        vm.revertToState(snap);
        // and a refusal without a word is a policy from before: nothing carried, installed
        answering.setBrakes("", "", true);
        _install(second, NEW, params);
        _assertNoBrake(second, NEW);
        vm.revertToState(snap);
        // a guardian that is no address, no word, two words, or a refusal with data
        answering.setBrakes(abi.encode(uint256(uint160(KEEPER)) | (1 << 160)), both, false);
        assertFalse(_installs(second, NEW, params), "a guardian wider than an address");
        answering.setBrakes("", both, false);
        assertFalse(_installs(second, NEW, params), "no guardian word");
        answering.setBrakes(abi.encode(KEEPER, uint256(0)), both, false);
        assertFalse(_installs(second, NEW, params), "two guardian words");
        // a pause that is more than the two bits, no word, two words
        answering.setBrakes(keeper, abi.encode(uint256(4)), false);
        assertFalse(_installs(second, NEW, params), "a third bit");
        answering.setBrakes(keeper, "", false);
        assertFalse(_installs(second, NEW, params), "no pause word");
        answering.setBrakes(keeper, abi.encode(uint256(1), uint256(0)), false);
        assertFalse(_installs(second, NEW, params), "two pause words");
        // a refusal that carries data is a policy's own no
        answering.setBrakes(abi.encodeWithSelector(AgentPolicy.NotEnded.selector), both, true);
        assertFalse(_installs(second, NEW, params), "a refusal with data");
        answering.setBrakes(keeper, keeper, true);
        assertFalse(_installs(second, NEW, params), "a refusal with a word");
    }

    /// No gas makes a carry forget a brake (`GasSweep`): at every amount the
    /// install is refused, or the guardian and each pause are carried. Also
    /// the test of a break that asks after the install's last write.
    function test_noGasMakesACarryForgetABrake() public {
        _endWithModules(first, true);
        _sweep(
            address(account),
            abi.encodeCall(FuzzAccount.install, (second, abi.encodePacked(NEW, _continuing(address(first))))),
            abi.encodeCall(FuzzAccount.install, (second, abi.encodePacked(NEW, _as12(_modules(_mandate(DAY, BUDGET)))))),
            address(first),
            _newIsBraked
        );
    }

    function _newIsBraked() internal view returns (bool) {
        return _isBraked(second, NEW);
    }

    /// The same for the heaviest answer a predecessor can give: one that
    /// takes nearly all the gas a question is given (`CARRY_GAS`). It is the
    /// one that leaves the most behind when it is starved, a sixty-fourth of
    /// what it needed, so the one after which an install could most easily
    /// go on. It cannot: each question comes before a write of the install,
    /// and that much gas pays for none. Also the test of a break that asks
    /// after the install's last write, which no lighter answer shows.
    function test_noGasMakesACarryForgetABrake_theHeaviestAnswer() public {
        BrakesPredecessor heavy = new BrakesPredecessor();
        heavy.set(DAY, 0, 0, 0, 0);
        heavy.setBrakes(abi.encode(KEEPER), abi.encode(uint256(3)), false);
        heavy.setSpins(HEAVY_SPINS);
        uint256 answer = gasleft();
        heavy.pausedBefore(address(account), OLD, 0, judge);
        answer -= gasleft();
        assertGt(answer, 90_000, "a heavy answer");
        assertLt(answer, 100_000, "and one a question has the gas for");
        _sweep(
            address(account),
            abi.encodeCall(FuzzAccount.install, (second, abi.encodePacked(NEW, _continuing(address(heavy))))),
            abi.encodeCall(FuzzAccount.install, (second, abi.encodePacked(NEW, _as12(_modules(_mandate(DAY, BUDGET)))))),
            address(heavy),
            _newIsBrakedByBoth
        );
    }

    /// Turns that bring a stand-in's answer to just under `CARRY_GAS`.
    uint256 internal constant HEAVY_SPINS = 880;

    function _newIsBrakedByBoth() internal view returns (bool) {
        return second.guardian(address(account), NEW) == KEEPER
            && (_bits(second, NEW, judge) & _bits(second, NEW, venueOne) & _bits(second, NEW, venueTwo)) == 3;
    }
}
