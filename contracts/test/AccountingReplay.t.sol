// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {Test, Vm} from "forge-std/Test.sol";

import {AgentPolicy} from "../src/AgentPolicy.sol";
import {IAgentPolicy} from "../src/policy/IAgentPolicy.sol";
import {Paid, Pending} from "../src/policy/PolicyStorage.sol";
import {IVenueRefund} from "../src/venues/IVenueRefund.sol";
import {VenueCalls} from "../src/venues/VenueCalls.sol";
import {deployPolicy} from "./PolicyParts.sol";

import {Kernel} from "kernel/src/Kernel.sol";
import {PackedUserOperation} from "kernel/src/interfaces/PackedUserOperation.sol";
import {Execution} from "kernel/src/types/Structs.sol";
import {ExecMode} from "kernel/src/types/Types.sol";
import {ExecLib} from "kernel/src/utils/ExecLib.sol";
import {deployed} from "./Deployed.sol";

/// Stands where the Kernel account and the EntryPoint stand for the policy.
/// As Kernel, it is the caller of `onInstall`, `onUninstall`,
/// `checkUserOpPolicy`, `x402Reclaim` and `venueReclaim`, and it reverts when the policy
/// refuses, so that nothing a refused validation wrote on the way stays. As
/// the EntryPoint, it holds an operation to the window the policy returns.
contract ReplayAccount {
    error Refused();
    error OutOfTime();

    function entrypoint() external pure returns (address) {
        return 0x0000000071727De22E5E9d8BAf0edAc6f37da032;
    }

    /// Kernel's `validationConfig`, as `PolicyInstall` reads it for the
    /// account's validators: this stand-in holds none.
    function validationConfig(bytes21) external pure returns (uint32, address) {
        return (0, address(0));
    }

    function install(IAgentPolicy policy, bytes calldata data) external {
        policy.onInstall(data);
    }

    function uninstall(IAgentPolicy policy, bytes32 id) external {
        policy.onUninstall(abi.encodePacked(id));
    }

    /// An operation included at the block's time. The window is read as
    /// EntryPoint v0.7 reads it (`_getValidationData`): in time from
    /// `validAfter` up to and at `validUntil`, an end of 0 for none.
    function include(IAgentPolicy policy, bytes32 id, PackedUserOperation calldata op) external {
        uint256 r = policy.checkUserOpPolicy(id, op);
        if (uint160(r) != 0) revert Refused();
        uint48 until = uint48(r >> 160);
        uint48 from = uint48(r >> 208);
        if (until == 0) until = type(uint48).max;
        if (block.timestamp > until || block.timestamp < from) revert OutOfTime();
    }

    function reclaim(
        IAgentPolicy policy,
        bytes32 id,
        address token,
        address to,
        uint256 value,
        uint256 validBefore,
        bytes32 nonce
    ) external {
        policy.x402Reclaim(id, token, to, value, 0, validBefore, nonce);
    }

    /// The account asks the policy for a venue's refund (4.12 of the specification).
    function venueReclaim(IAgentPolicy policy, bytes32 id, address decoder, bytes calldata order) external {
        policy.venueReclaim(id, decoder, order);
    }
}

/// What `x402Reclaim` asks of a token: its word on an authorization's nonce
/// (EIP-3009 keeps one state for a nonce used and a nonce cancelled); and what
/// `venueReclaim` asks: the account's balance, before and after the venue's
/// refund call.
contract ReplayToken {
    mapping(address => mapping(bytes32 => bool)) public authorizationState;
    mapping(address => uint256) public balanceOf;

    /// The venue's refund: `to` is paid `amount`. A stand-in's supply is nobody's.
    function pay(address to, uint256 amount) external {
        balanceOf[to] += amount;
    }

    /// A facilitator presented the authorization.
    function settle(address authorizer, bytes32 nonce) external {
        authorizationState[authorizer][nonce] = true;
    }

    /// The authorizer cancelled it.
    function cancel(address authorizer, bytes32 nonce) external {
        authorizationState[authorizer][nonce] = true;
    }
}

/// The venue's decoder, standing where a job escrow's stands (#674): every
/// order is a call the account makes now that takes what the operation
/// approved, recorded under the name the order carries; the refund is a call
/// of the venue. Its word is pinned by the mandate and is still nobody's
/// promise: the policy counts what the account received, not what is said.
contract ReplayDecoder is IVenueRefund {
    address public immutable venue;
    address public immutable spender;

    constructor(address venue_, address spender_) {
        (venue, spender) = (venue_, spender_);
    }

    /// `order` is the token and the name: the payment under that name, from the approval.
    function judge(address, bytes calldata, bytes calldata order)
        external
        pure
        returns (address, uint256, uint48, uint48, bytes32)
    {
        (address token, bytes32 name) = abi.decode(order, (address, bytes32));
        return (token, VenueCalls.AS_APPROVED, VenueCalls.AS_APPROVED_MARK, 0, named(name));
    }

    function untouched(address, bytes calldata) external pure returns (bool) {
        return true;
    }

    function refund(bytes calldata order) external pure returns (address, bytes32, bytes memory) {
        (address token, bytes32 name) = abi.decode(order, (address, bytes32));
        return (token, named(name), abi.encodePacked(name));
    }

    /// The hash of the call that pays under `name`: the call's calldata is the name alone.
    function named(bytes32 name) public pure returns (bytes32) {
        return VenueCalls.digest(0, abi.encodePacked(name));
    }
}

/// The venue. Paid into by the account's approval, which the test never
/// executes; on the refund's call it pays the account what the step says, in
/// the token the step names, and nothing else.
contract ReplayVenue {
    ReplayToken internal token;
    address internal to;
    uint256 internal amount;

    function pays(ReplayToken token_, address to_, uint256 amount_) external {
        (token, to, amount) = (token_, to_, amount_);
    }

    fallback() external {
        if (amount != 0) token.pay(to, amount);
    }
}

/// The histories of the accounting model, replayed on the policy (#568).
///
/// `test/vectors/accounting-histories.txt` is printed by the model in Lean
/// (`verification/accounting`, `lake exe corpus`): histories of installs,
/// carries, operations, reclaims, a venue's refunds and uninstalls, each
/// step with what the model answers after it. Each step is made here on the policy as it is
/// built from the sources, through an account that stands where Kernel and
/// the EntryPoint stand, and two things are held after it:
///
/// - the model's answer against the contract: accepted or refused, every
///   counter and marker, which authorizations have a record, and what each
///   venue record holds;
/// - rules stated here a second time, on the contract's state alone and
///   without the model's answer: no count past its budget, no total past
///   its limit, a refused step changes nothing, an accepted operation is
///   within its caps and books exactly what it moved and paid, a reclaim
///   gives back exactly what its registration charged and only of a record
///   that stands, a venue's refund returns at most what the record holds and
///   gives the period's count the part at most, an install starts from zero
///   and a carry raises no count.
///
/// This is differential testing: the histories that pass show agreement on
/// those histories, and prove nothing of any other. What the model proves,
/// and what ties it to the contract, is in `docs/ACCOUNTING_MODEL.md`.
contract AccountingReplayTest is Test {
    string internal constant CORPUS = "test/vectors/accounting-histories.txt";

    address internal constant COUNTER = address(0xC0);
    address internal constant PAYEE = address(0x1001);
    /// Who takes the venue token at the venue: the owner's approval goes to it.
    address internal constant SPENDER = address(0x5BE7);
    bytes internal constant CONFIG = "the owner's config for the venue";
    bytes4 internal constant ERC20_TRANSFER = 0xa9059cbb;
    bytes4 internal constant ERC20_APPROVE = 0x095ea7b3;
    /// The assets a line of expectations names: 1, 2 and 3. Asset 4 is one no mandate limits.
    uint256 internal constant ASSETS = 3;
    /// The venue's token: paid into the venue by approval, to no payee list (#514); never transferred.
    uint256 internal constant VENUE_ASSET = 3;

    IAgentPolicy internal policy;
    ReplayAccount internal account;
    ReplayDecoder internal decoder;
    ReplayVenue internal venue;
    bytes32 internal typeHash;

    // --- the history being replayed ---

    /// Its number, from 1: the permission id, and part of each nonce
    uint256 internal history;
    string internal title;
    uint256 internal steps;
    bytes32 internal id;

    /// The mandate installed now, as its line gave it: what the rules stated here hold the contract to
    struct Mandate {
        uint256 period;
        uint256 capN;
        uint256 budgetN;
        uint256 totalN;
        uint256 faceAsset;
        uint256 faceScale;
    }

    Mandate internal mandate;
    mapping(uint256 asset => bool) internal limited;
    mapping(uint256 asset => uint256) internal cap;
    mapping(uint256 asset => uint256) internal budget;
    mapping(uint256 asset => uint256) internal total;
    mapping(uint256 asset => bool) internal x402;

    /// An authorization the history named, and whether its record stands
    struct Authorization {
        bool named;
        uint256 asset;
        uint256 value;
        uint256 validBefore;
        // the marker of the window its registration was charged in
        uint256 chargedIn;
        bool stands;
        // the last step that named it
        uint256 namedAt;
    }

    mapping(uint256 history => mapping(uint256 digest => Authorization)) internal authorizations;
    uint256[] internal named;

    /// A venue record the history named, by name and asset: what the test
    /// itself counts as paid into the venue and not returned (4.12)
    struct Payment {
        bool named;
        uint256 asset;
        uint256 name;
        uint256 sum;
        uint256 part;
        uint256 chargedIn;
    }

    mapping(uint256 history => mapping(bytes32 key => Payment)) internal payments;
    bytes32[] internal paid;
    /// What the last accepted refund returned, and the part of it, from the record's period
    uint256 internal returned;
    uint256 internal returnedPart;
    uint256 internal returnedIn;
    /// Whether a reading takes every record of the history, or those a step can touch
    bool internal sweep;
    /// Which of the two the replay holds the contract to. Both, unless
    /// `REPLAY_HOLD` says `model` or `rules`: `scripts/replay-breaks.py` runs
    /// each alone, to see which of them notices a broken rule.
    bool internal holdModel = true;
    bool internal holdRules = true;

    /// What is read of the contract after a step
    struct Views {
        bool installed;
        uint256 epoch;
        uint256 nativeSpent;
        uint256 nativeSeen;
        uint256 nativeTotalSpent;
        uint256[ASSETS] spent;
        uint256[ASSETS] seen;
        uint256[ASSETS] totalSpent;
        // how many of the history's authorizations have a record, and every record
        uint256 open;
        bytes32 records;
        // every venue record the history named
        bytes32 payments;
    }

    function setUp() public {
        policy = deployPolicy(deployed("SafeNonceAssert"));
        account = new ReplayAccount();
        typeHash = policy.TRANSFER_WITH_AUTHORIZATION_TYPEHASH();
        bytes32 hold = keccak256(bytes(vm.envOr("REPLAY_HOLD", string("both"))));
        if (hold == keccak256("model")) holdRules = false;
        else if (hold == keccak256("rules")) holdModel = false;
        else assertEq(hold, keccak256("both"), "REPLAY_HOLD is both, model or rules");
        bytes memory code = address(new ReplayToken()).code;
        for (uint256 a = 1; a <= ASSETS + 1; a++) {
            vm.etch(_token(a), code);
        }
        venue = new ReplayVenue();
        decoder = new ReplayDecoder(address(venue), SPENDER);
    }

    /// The histories written by hand, one for each case with a name.
    function test_replay_theHistoriesWrittenByHand() public {
        (uint256 histories, uint256 accepted, uint256 refused) = _replay(0);
        // the file is the one the model prints: a short or an empty one is no replay
        assertGe(histories, 40, "histories");
        assertGe(accepted, 150, "accepted steps");
        assertGe(refused, 60, "refused steps");
    }

    /// The histories from the generator's seed: every second one, from the first.
    function test_replay_theHistoriesFromTheSeed_odd() public {
        (uint256 histories, uint256 accepted, uint256 refused) = _replay(1);
        assertGe(histories, 20, "histories");
        assertGe(accepted, 300, "accepted steps");
        assertGe(refused, 150, "refused steps");
    }

    /// And the others. Two tests, so that each stays within one test's gas.
    function test_replay_theHistoriesFromTheSeed_even() public {
        (uint256 histories, uint256 accepted, uint256 refused) = _replay(2);
        assertGe(histories, 20, "histories");
        assertGe(accepted, 300, "accepted steps");
        assertGe(refused, 150, "refused steps");
    }

    /// The corpus, step by step: of its histories those of `part` (0: written
    /// by hand; 1 and 2: from the seed, every second one).
    function _replay(uint256 part) internal returns (uint256 histories, uint256 accepted, uint256 refused) {
        bool mine;
        uint256 seeded;
        while (true) {
            // a step's lines and arrays are let go after it: the corpus is thousands of lines
            uint256 free;
            assembly ("memory-safe") {
                free := mload(0x40)
            }
            string memory line = vm.readLine(CORPUS);
            bytes memory b = bytes(line);
            if (b.length == 0) break;
            if (b[0] == "T") {
                if (mine) _end();
                history++;
                bool fromSeed = b.length > 15 && keccak256(bytes(vm.split(line, ",")[0])) == keccak256("T from the seed");
                if (fromSeed) seeded++;
                mine = part == 0 ? !fromSeed : fromSeed && seeded % 2 == part % 2;
                if (mine) {
                    _begin(line);
                    histories++;
                }
            } else if (mine && b[0] != "#") {
                uint256[] memory expect = _numbers(vm.readLine(CORPUS), "E");
                steps++;
                if (_step(b[0], line, expect)) accepted++;
                else refused++;
            }
            assembly ("memory-safe") {
                mstore(0x40, free)
            }
        }
        if (mine) _end();
    }

    // --- one history ---

    function _begin(string memory line) internal {
        title = line;
        steps = 0;
        id = bytes32(history);
        delete named;
        delete paid;
        delete mandate;
        for (uint256 a = 1; a <= ASSETS; a++) {
            limited[a] = false;
        }
    }

    /// At a history's end every authorization it named is read once more.
    function _end() internal {
        sweep = true;
        _views();
    }

    /// A step made on the contract and held to the rules stated here and to
    /// the model's answer. True if the contract accepted it.
    function _step(bytes1 kind, string memory line, uint256[] memory expect) internal returns (bool ok) {
        uint256[] memory n = _numbers(line, "");
        // an install, a carry and an uninstall touch every record; an operation, a reclaim and a refund their own
        sweep = kind != "C" && kind != "R" && kind != "V";
        _nameThose(kind, n);
        Views memory before = _views();
        if (kind == "C" || kind == "V") vm.recordLogs();
        ok = _do(kind, n, before.epoch);
        if (ok && kind == "C") _announced(n, vm.getRecordedLogs());
        if (ok) _note(kind, n);
        if (ok && kind == "V") _announcedReturn(n, vm.getRecordedLogs());
        Views memory got = _views();

        if (holdRules) {
            if (ok) _held(kind, n, before, got);
            // a refused step changes nothing
            else assertEq(keccak256(abi.encode(got)), keccak256(abi.encode(before)), _at("a refused step changed the state"));
            _withinLimits(got);
        }
        if (holdModel) _asTheModel(ok, got, expect);
    }

    /// The step, made. True if the contract took it.
    function _do(bytes1 kind, uint256[] memory n, uint256 epoch) internal returns (bool ok) {
        if (kind == "I" || kind == "K") {
            bytes memory data = abi.encodePacked(id, _params(abi.encode(_mandateOf(kind == "K", n, epoch))));
            try account.install(policy, data) {
                ok = true;
            } catch {}
        } else if (kind == "U") {
            try account.uninstall(policy, id) {
                ok = true;
            } catch {}
        } else if (kind == "C") {
            PackedUserOperation memory op = _operation(n);
            vm.warp(n[0]);
            try account.include(policy, id, op) {
                ok = true;
            } catch {}
        } else if (kind == "R") {
            ok = _reclaim(n);
        } else if (kind == "V") {
            ok = _return(n);
        } else {
            fail(_at("a line that is no step"));
        }
    }

    /// What the history itself keeps of an accepted step, without the
    /// contract's state: the mandate that stands, and which authorizations
    /// have a record.
    function _note(bytes1 kind, uint256[] memory n) internal {
        if (kind == "C") {
            uint256 regsAt = 5 + 2 * n[4];
            for (uint256 i; i < n[regsAt]; i++) {
                Authorization storage z = authorizations[history][n[regsAt + 1 + 4 * i]];
                if (holdRules) {
                    assertFalse(z.stands, _at("an authorization registered while its record stands"));
                    assertTrue(limited[z.asset] && x402[z.asset], _at("an authorization registered in a token without x402"));
                }
                (z.stands, z.chargedIn) = (true, _mark(n[1]));
            }
            // each payment into the venue adds to its record: to the part where the period is the record's, else anew
            uint256 fundsAt = regsAt + 1 + 4 * n[regsAt];
            for (uint256 i; i < n[fundsAt]; i++) {
                uint256 base = fundsAt + 1 + 3 * i;
                Payment storage y = payments[history][_key(n[base], n[base + 1])];
                if (holdRules) {
                    assertTrue(limited[y.asset] && !x402[y.asset], _at("a payment into the venue in a token without a limit, or one that takes x402"));
                    assertTrue(n[base + 2] != 0, _at("a payment of nothing into the venue"));
                }
                y.part = (y.chargedIn == _mark(n[1]) ? y.part : 0) + n[base + 2];
                y.sum += n[base + 2];
                y.chargedIn = _mark(n[1]);
            }
            return;
        }
        if (kind == "V") {
            // the refund: at most the record's sum, and of it the part first
            Payment storage y = payments[history][_key(n[1], n[2])];
            if (holdRules) {
                assertTrue(y.sum != 0, _at("a refund of a record with nothing in it"));
                assertTrue(n[0] != 0, _at("a refund of nothing"));
            }
            returned = n[0] < y.sum ? n[0] : y.sum;
            returnedPart = returned < y.part ? returned : y.part;
            returnedIn = y.chargedIn;
            (y.sum, y.part) = (y.sum - returned, y.part - returnedPart);
            return;
        }
        if (kind == "R") {
            Authorization storage z = authorizations[history][n[2]];
            if (holdRules) assertTrue(z.stands, _at("a reclaim without a record that stands"));
            z.stands = false;
            return;
        }
        // an install, a carry, an uninstall: no record of the installation before stands
        for (uint256 i; i < named.length; i++) {
            authorizations[history][named[i]].stands = false;
        }
        for (uint256 i; i < paid.length; i++) {
            Payment storage y = payments[history][paid[i]];
            (y.sum, y.part, y.chargedIn) = (0, 0, 0);
        }
        if (kind == "U") return;
        mandate = Mandate(n[2], n[3], n[4], n[5], n[6], n[6] == 0 ? 0 : 10 ** (18 - n[7]));
        for (uint256 a = 1; a <= ASSETS; a++) {
            limited[a] = false;
        }
        for (uint256 i; i < n[8]; i++) {
            uint256 base = 9 + 5 * i;
            uint256 a = n[base];
            (limited[a], cap[a], budget[a], total[a], x402[a]) = (true, n[base + 1], n[base + 2], n[base + 3], n[base + 4] == 1);
        }
    }

    /// The rules stated here, for an accepted step.
    function _held(bytes1 kind, uint256[] memory n, Views memory before, Views memory got) internal view {
        if (kind == "C") {
            assertTrue(before.installed, _at("an operation without an installation"));
            uint256[ASSETS + 2] memory moved = _moved(n);
            _bookedNative(n, moved, before, got);
            for (uint256 a = 1; a <= ASSETS; a++) {
                _bookedToken(a, n, moved[a], before, got);
            }
            _recorded(n);
            _paidInto(n);
        } else if (kind == "R") {
            _refunded(n, before, got);
        } else if (kind == "V") {
            _returned(n, before, got);
        } else if (kind == "U") {
            _ended(before, got);
        } else {
            assertFalse(before.installed, _at("an install over an installation"));
            _started(kind == "K", before, got);
        }
    }

    /// The model's answer: accepted or refused, every counter and marker,
    /// and which authorizations have a record.
    function _asTheModel(bool ok, Views memory got, uint256[] memory expect) internal view {
        assertEq(ok, expect[0] == 1, _at("accepted"));
        assertEq(got.installed, expect[1] == 1, _at("installed"));
        assertEq(got.epoch, expect[2], _at("epoch"));
        assertEq(got.nativeSpent, expect[3], _at("the native count"));
        assertEq(got.nativeSeen, expect[4], _at("the native marker"));
        assertEq(got.nativeTotalSpent, expect[5], _at("the native total"));
        for (uint256 a; a < ASSETS; a++) {
            assertEq(got.spent[a], expect[6 + 3 * a], _at("a token's count"));
            assertEq(got.seen[a], expect[7 + 3 * a], _at("a token's marker"));
            assertEq(got.totalSpent[a], expect[8 + 3 * a], _at("a token's total"));
        }
        uint256 open = expect[6 + 3 * ASSETS];
        uint256 recsAt = 7 + 3 * ASSETS + open;
        uint256 recs = expect[recsAt];
        assertEq(expect.length, recsAt + 1 + 5 * recs, _at("the line of expectations"));
        // the model keeps an ended installation's records, which nothing vouches for any more
        if (!got.installed) return;
        assertEq(got.open, open, _at("how many records stand"));
        for (uint256 i; i < open; i++) {
            uint256 d = expect[7 + 3 * ASSETS + i];
            assertTrue(authorizations[history][d].named, _at("the model names an authorization the history has not"));
            assertTrue(_pending(d).value != 0, _at("a record the model has and the contract has not"));
        }
        // each venue record as the model keeps it: name, asset, sum, part and the period of the last payment
        for (uint256 i; i < recs; i++) {
            uint256 base = recsAt + 1 + 5 * i;
            assertTrue(payments[history][_key(expect[base], expect[base + 1])].named, _at("the model names a venue record the history has not"));
            Paid memory p = _venuePaid(expect[base], expect[base + 1]);
            assertEq(p.sum, expect[base + 2], _at("a venue record's sum"));
            assertEq(p.part, expect[base + 3], _at("a venue record's part"));
            assertEq(p.chargedIn, expect[base + 4], _at("a venue record's period"));
        }
    }

    /// No count past its budget and no total past its limit, by the mandate as its line gave it.
    function _withinLimits(Views memory v) internal view {
        if (!v.installed) return;
        assertLe(v.nativeSpent, mandate.budgetN, _at("the native count is past its budget"));
        if (mandate.totalN != 0) assertLe(v.nativeTotalSpent, mandate.totalN, _at("the native total is past its limit"));
        else assertEq(v.nativeTotalSpent, 0, _at("a native total where the mandate has none"));
        for (uint256 a = 1; a <= ASSETS; a++) {
            if (!limited[a]) continue;
            assertLe(v.spent[a - 1], budget[a], _at("a token's count is past its budget"));
            if (total[a] != 0) assertLe(v.totalSpent[a - 1], total[a], _at("a token's total is past its limit"));
            else assertEq(v.totalSpent[a - 1], 0, _at("a token's total where the mandate has none"));
        }
    }

    // --- install, carry, uninstall ---

    /// Every parameter in a full word, so that a value past its width
    /// reaches the policy as it is and is refused there, not cut here.
    struct WideCap {
        address token;
        uint256 maxPerOp;
        uint256 budget;
        bytes32 domainSeparator;
    }

    struct WideTotal {
        address token;
        uint256 total;
    }

    /// The twenty-two-word form: the face and the predecessor in their words,
    /// the totals, and a ceiling on the gas price.
    struct WideMandate {
        address[] targets;
        bytes4[] selectors;
        uint256 maxValuePerOp;
        uint256 budget;
        uint256 validUntil;
        WideCap[] tokens;
        uint256 validAfter;
        AgentPolicy.TokenPayees[] payees;
        uint256 period;
        AgentPolicy.Venue[] venues;
        AgentPolicy.IdCap[] ids;
        AgentPolicy.ShapeJudge[] shapes;
        uint256 faceToken;
        uint256 faceDecimals;
        uint256 carryPolicy;
        bytes32 carryCodeHash;
        bytes32 carryId;
        uint256 carryEpoch;
        uint256 nativeTotal;
        WideTotal[] tokenTotals;
        AgentPolicy.IdTotal[] idTotals;
        uint256 maxFeePerGas;
    }

    /// `I` or `K`: validAfter, validUntil, period, the native cap, budget and
    /// total, the face's asset and decimals (0 0: none), the number of
    /// limits, and for each its asset, cap, budget, total and whether it
    /// takes x402. A carry names the id's own ended installation.
    function _mandateOf(bool carry, uint256[] memory n, uint256 epoch) internal view returns (WideMandate memory m) {
        uint256 count = n[8];
        (m.validAfter, m.validUntil, m.period) = (n[0], n[1], n[2]);
        (m.maxValuePerOp, m.budget, m.nativeTotal) = (n[3], n[4], n[5]);
        if (n[6] != 0) (m.faceToken, m.faceDecimals) = (uint160(_token(n[6])), n[7]);
        // an operation offers 1 wei per gas
        m.maxFeePerGas = 1 gwei;
        // value to the counter, x402 and orders on the policy, each limited
        // token's `transfer`, and the venue token's `approve`
        m.targets = new address[](count + 3);
        m.selectors = new bytes4[](count + 3);
        (m.targets[0], m.selectors[0]) = (COUNTER, bytes4(0));
        (m.targets[1], m.selectors[1]) = (address(policy), AgentPolicy.x402Authorize.selector);
        (m.targets[2], m.selectors[2]) = (address(policy), AgentPolicy.orderRegister.selector);
        m.tokens = new WideCap[](count);
        uint256 totals;
        uint256 listed;
        for (uint256 i; i < count; i++) {
            if (n[12 + 5 * i] != 0) totals++;
            if (n[9 + 5 * i] != VENUE_ASSET) listed++;
        }
        m.tokenTotals = new WideTotal[](totals);
        m.payees = new AgentPolicy.TokenPayees[](listed);
        (totals, listed) = (0, 0);
        for (uint256 i; i < count; i++) {
            uint256 base = 9 + 5 * i;
            address token = _token(n[base]);
            bool venues = n[base] == VENUE_ASSET;
            (m.targets[i + 3], m.selectors[i + 3]) = (token, venues ? ERC20_APPROVE : ERC20_TRANSFER);
            m.tokens[i] = WideCap(token, n[base + 1], n[base + 2], n[base + 4] == 1 ? _domain(n[base]) : bytes32(0));
            // a token the agent transfers or pays x402 in is paid to a list;
            // one paid into a venue has none (#514)
            if (!venues) {
                m.payees[listed].token = token;
                m.payees[listed].payees = new address[](1);
                m.payees[listed++].payees[0] = PAYEE;
            }
            if (n[base + 3] != 0) m.tokenTotals[totals++] = WideTotal(token, n[base + 3]);
        }
        // the venue, under a period: install refuses one without
        if (m.period != 0) {
            m.venues = new AgentPolicy.Venue[](1);
            m.venues[0] = AgentPolicy.Venue(address(decoder), address(decoder).codehash, keccak256(CONFIG));
        }
        if (carry) {
            m.carryPolicy = uint160(address(policy));
            m.carryCodeHash = address(policy).codehash;
            m.carryId = id;
            // the id's last ended installation; over a first installation that stands, any epoch is refused
            m.carryEpoch = epoch == 0 ? 0 : epoch - 1;
        }
    }

    /// A plain install starts from zero; a carry raises no count above what
    /// the ended installation held.
    function _started(bool carry, Views memory before, Views memory got) internal view {
        assertEq(got.epoch, before.epoch, _at("an install moved the epoch"));
        assertEq(got.open, 0, _at("a record at an install"));
        if (!carry) {
            assertEq(got.nativeSpent + got.nativeSeen + got.nativeTotalSpent, 0, _at("a plain install with a native count"));
            for (uint256 a; a < ASSETS; a++) {
                assertEq(got.spent[a] + got.seen[a] + got.totalSpent[a], 0, _at("a plain install with a token's count"));
            }
            return;
        }
        assertLe(got.nativeSpent, before.nativeSpent, _at("a carry raised the native count"));
        assertLe(got.nativeTotalSpent, before.nativeTotalSpent, _at("a carry raised the native total"));
        for (uint256 a; a < ASSETS; a++) {
            assertLe(got.spent[a], before.spent[a], _at("a carry raised a token's count"));
            assertLe(got.totalSpent[a], before.totalSpent[a], _at("a carry raised a token's total"));
        }
    }

    /// An uninstall ends the installation, and its counts stay as they were, for a successor.
    function _ended(Views memory before, Views memory got) internal view {
        assertTrue(before.installed, _at("an uninstall without an installation"));
        assertEq(got.epoch, before.epoch + 1, _at("the epoch after an uninstall"));
        assertEq(got.open, 0, _at("a record after an uninstall"));
        assertEq(got.nativeSpent, before.nativeSpent, _at("an uninstall moved the native count"));
        assertEq(got.nativeSeen, before.nativeSeen, _at("an uninstall moved the native marker"));
        assertEq(got.nativeTotalSpent, before.nativeTotalSpent, _at("an uninstall moved the native total"));
        for (uint256 a; a < ASSETS; a++) {
            assertEq(got.spent[a], before.spent[a], _at("an uninstall moved a token's count"));
            assertEq(got.seen[a], before.seen[a], _at("an uninstall moved a token's marker"));
            assertEq(got.totalSpent[a], before.totalSpent[a], _at("an uninstall moved a token's total"));
        }
    }

    // --- an operation ---

    /// `C`: the time, the window named, the native value, the gas the
    /// account pays, the number of metered amounts and each as asset and
    /// amount, the number of registrations and each as digest, asset, value
    /// and validBefore, the number of payments into the venue and each as
    /// name, asset and amount.
    ///
    /// The operation as the account's batch: the value to the counter, each
    /// metered amount as a `transfer` of its token to the payee, each
    /// registration as `x402Authorize` on the policy, each payment into the
    /// venue as the four legs a job's payment takes (#674): the approval to
    /// the venue's spender, the order's registration, the call at the venue
    /// that takes the approval, and the approval withdrawn.
    function _operation(uint256[] memory n) internal view returns (PackedUserOperation memory op) {
        uint256 legs = n[4];
        uint256 regs = n[5 + 2 * legs];
        Execution[] memory calls = new Execution[](1 + legs + regs + 4 * n[6 + 2 * legs + 4 * regs]);
        calls[0] = Execution(COUNTER, n[2], "");
        for (uint256 i; i < legs; i++) {
            calls[1 + i] =
                Execution(_token(n[5 + 2 * i]), 0, abi.encodeWithSelector(ERC20_TRANSFER, PAYEE, n[6 + 2 * i]));
        }
        for (uint256 i; i < regs; i++) {
            uint256 base = 6 + 2 * legs + 4 * i;
            calls[1 + legs + i] = Execution(
                address(policy),
                0,
                abi.encodeCall(
                    AgentPolicy.x402Authorize,
                    (_token(n[base + 1]), address(account), PAYEE, n[base + 2], 0, n[base + 3], _nonce(n[base]))
                )
            );
        }
        _paymentsInto(calls, 1 + legs + regs, n, 6 + 2 * legs + 4 * regs);
        op.sender = address(account);
        op.callData = abi.encodeWithSelector(
            Kernel.execute.selector, ExecMode.wrap(bytes32(uint256(1) << 248)), ExecLib.encodeBatch(calls)
        );
        // the six bytes that name the window; read under a period only
        assertLe(n[1], type(uint48).max, _at("a window past six bytes"));
        op.signature = abi.encodePacked(uint48(n[1]));
        // the gas the account pays: that many units at 1 wei
        op.accountGasLimits = bytes32(n[3]);
        op.gasFees = bytes32(uint256(1));
    }

    /// The legs of the operation's payments into the venue, from `first` in
    /// `calls`; `fundsAt` is where the line counts them.
    function _paymentsInto(Execution[] memory calls, uint256 first, uint256[] memory n, uint256 fundsAt) internal view {
        for (uint256 i; i < n[fundsAt]; i++) {
            uint256 base = fundsAt + 1 + 3 * i;
            address token = _token(n[base + 1]);
            calls[first + 4 * i] = Execution(token, 0, abi.encodeWithSelector(ERC20_APPROVE, SPENDER, n[base + 2]));
            calls[first + 4 * i + 1] = Execution(
                address(policy), 0, abi.encodeCall(AgentPolicy.orderRegister, (address(decoder), CONFIG, _order(n[base], n[base + 1])))
            );
            calls[first + 4 * i + 2] = Execution(address(venue), 0, abi.encodePacked(bytes32(n[base])));
            calls[first + 4 * i + 3] = Execution(token, 0, abi.encodeWithSelector(ERC20_APPROVE, SPENDER, uint256(0)));
        }
    }

    /// What an operation moves of each asset, summed here: transferred,
    /// registered and paid into the venue.
    function _moved(uint256[] memory n) internal pure returns (uint256[ASSETS + 2] memory moved) {
        uint256 legs = n[4];
        for (uint256 i; i < legs; i++) {
            moved[n[5 + 2 * i]] += n[6 + 2 * i];
        }
        uint256 regs = n[5 + 2 * legs];
        for (uint256 i; i < regs; i++) {
            moved[n[7 + 2 * legs + 4 * i]] += n[8 + 2 * legs + 4 * i];
        }
        uint256 fundsAt = 6 + 2 * legs + 4 * regs;
        for (uint256 i; i < n[fundsAt]; i++) {
            moved[n[fundsAt + 2 + 3 * i]] += n[fundsAt + 3 + 3 * i];
        }
    }

    /// The marker of the window an operation names under the mandate that stands.
    function _mark(uint256 window) internal view returns (uint256) {
        return mandate.period == 0 ? 0 : window + 1;
    }

    /// Within the native cap, and booked exactly: the count from its own
    /// window's, the total on top.
    function _bookedNative(uint256[] memory n, uint256[ASSETS + 2] memory moved, Views memory before, Views memory got)
        internal
        view
    {
        uint256 mark = _mark(n[1]);
        uint256 face = mandate.faceAsset == 0 ? 0 : moved[mandate.faceAsset] * mandate.faceScale;
        assertLe(n[2] + face, mandate.capN, _at("an operation past the native cap"));
        uint256 charged = n[2] + face + n[3];
        assertEq(got.nativeSeen, mark, _at("the native marker after an operation"));
        assertEq(got.nativeSpent, (before.nativeSeen == mark ? before.nativeSpent : 0) + charged, _at("the native count after an operation"));
        assertEq(got.nativeTotalSpent, before.nativeTotalSpent + (mandate.totalN == 0 ? 0 : charged), _at("the native total after an operation"));
        assertEq(moved[ASSETS + 1], 0, _at("an operation moved an asset without a limit"));
    }

    /// The same for a token the operation charged; one it did not is untouched.
    function _bookedToken(uint256 a, uint256[] memory n, uint256 moved, Views memory before, Views memory got)
        internal
        view
    {
        bool touched;
        for (uint256 i; i < n[4] && !touched; i++) {
            touched = n[5 + 2 * i] == a;
        }
        for (uint256 i; i < n[5 + 2 * n[4]] && !touched; i++) {
            touched = n[7 + 2 * n[4] + 4 * i] == a;
        }
        uint256 fundsAt = 6 + 2 * n[4] + 4 * n[5 + 2 * n[4]];
        for (uint256 i; i < n[fundsAt] && !touched; i++) {
            touched = n[fundsAt + 2 + 3 * i] == a;
        }
        if (!touched) {
            assertEq(got.spent[a - 1], before.spent[a - 1], _at("an operation moved the count of a token it did not charge"));
            assertEq(got.seen[a - 1], before.seen[a - 1], _at("an operation moved the marker of a token it did not charge"));
            assertEq(got.totalSpent[a - 1], before.totalSpent[a - 1], _at("an operation moved the total of a token it did not charge"));
            return;
        }
        uint256 mark = _mark(n[1]);
        assertTrue(limited[a], _at("an operation charged a token without a limit"));
        assertLe(moved, cap[a], _at("an operation past a token's cap"));
        assertEq(got.seen[a - 1], mark, _at("a token's marker after an operation"));
        assertEq(got.spent[a - 1], (before.seen[a - 1] == mark ? before.spent[a - 1] : 0) + moved, _at("a token's count after an operation"));
        assertEq(got.totalSpent[a - 1], before.totalSpent[a - 1] + (total[a] == 0 ? 0 : moved), _at("a token's total after an operation"));
    }

    /// Each registration of an accepted operation has its record, with its terms.
    function _recorded(uint256[] memory n) internal view {
        uint256 regsAt = 5 + 2 * n[4];
        for (uint256 i; i < n[regsAt]; i++) {
            uint256 d = n[regsAt + 1 + 4 * i];
            Authorization storage z = authorizations[history][d];
            Pending memory p = _pending(d);
            assertEq(p.value, z.value, _at("a record's value"));
            assertEq(p.validBefore, z.validBefore, _at("a record's end"));
            assertEq(p.token, _token(z.asset), _at("a record's token"));
        }
    }

    /// The policy's events of an accepted operation: one for each
    /// registration, in its order and with its terms, then one for each
    /// payment into the venue, as the order it registers, and nothing more
    /// (#702). The replay runs the validation and no execution, so this is
    /// also what stands of an operation whose execution reverts: booked,
    /// charged and announced.
    function _announced(uint256[] memory n, Vm.Log[] memory logs) internal view {
        uint256 regsAt = 5 + 2 * n[4];
        uint256 fundsAt = regsAt + 1 + 4 * n[regsAt];
        assertEq(logs.length, n[regsAt] + n[fundsAt], _at("the events of an operation"));
        for (uint256 i; i < n[fundsAt]; i++) {
            Vm.Log memory log = logs[n[regsAt] + i];
            uint256 base = fundsAt + 1 + 3 * i;
            assertEq(log.emitter, address(policy), _at("an event's emitter"));
            assertEq(log.topics[0], AgentPolicy.OrderRegistered.selector, _at("an event that is no payment's"));
            assertEq(log.topics[1], bytes32(uint256(uint160(address(account)))), _at("an event's account"));
            assertEq(log.topics[2], bytes32(uint256(uint160(address(decoder)))), _at("an event's decoder"));
            assertEq(log.data, abi.encode(_order(n[base], n[base + 1])), _at("an event's order"));
        }
        for (uint256 i; i < n[regsAt]; i++) {
            uint256 base = regsAt + 1 + 4 * i;
            assertEq(logs[i].emitter, address(policy), _at("an event's emitter"));
            assertEq(logs[i].topics[0], AgentPolicy.X402Authorized.selector, _at("an event that is no registration's"));
            assertEq(logs[i].topics[1], bytes32(uint256(uint160(address(account)))), _at("an event's account"));
            assertEq(logs[i].topics[2], bytes32(uint256(uint160(_token(n[base + 1])))), _at("an event's token"));
            assertEq(logs[i].topics[3], bytes32(uint256(uint160(PAYEE))), _at("an event's payee"));
            assertEq(logs[i].data, abi.encode(n[base + 2], uint256(0), n[base + 3], _nonce(n[base])), _at("an event's terms"));
        }
    }

    // --- a reclaim ---

    /// `R`: the time, the token's word on the nonce (0 unused, 1 used, 2
    /// cancelled), and the authorization as digest, asset, value and validBefore.
    function _reclaim(uint256[] memory n) internal returns (bool ok) {
        ReplayToken token = ReplayToken(_token(n[3]));
        bytes32 nonce = _nonce(n[2]);
        if (n[1] == 1) token.settle(address(account), nonce);
        else if (n[1] == 2) token.cancel(address(account), nonce);
        else assertFalse(token.authorizationState(address(account), nonce), _at("a nonce used, then unused"));

        vm.warp(n[0]);
        try account.reclaim(policy, id, address(token), PAYEE, n[4], n[5], nonce) {
            ok = true;
        } catch {}
    }

    /// Only of a record that stood (`_note`), past its end, its nonce unused;
    /// and exactly what its registration charged: to the token's count and
    /// the native one where each is still in the window of the registration,
    /// to the totals always.
    function _refunded(uint256[] memory n, Views memory before, Views memory got) internal view {
        Authorization storage z = authorizations[history][n[2]];
        assertGe(n[0], z.validBefore, _at("a reclaim before the authorization's end"));
        assertEq(n[1], 0, _at("a reclaim of a nonce the token calls used"));
        assertEq(got.open + 1, before.open, _at("the records after a reclaim"));
        uint256 native = mandate.faceAsset == z.asset ? z.value * mandate.faceScale : 0;
        assertEq(got.nativeSeen, before.nativeSeen, _at("a reclaim moved the native marker"));
        assertEq(got.nativeSpent + (before.nativeSeen == z.chargedIn ? native : 0), before.nativeSpent, _at("the native count after a reclaim"));
        assertEq(got.nativeTotalSpent + (mandate.totalN == 0 ? 0 : native), before.nativeTotalSpent, _at("the native total after a reclaim"));
        for (uint256 b = 1; b <= ASSETS; b++) {
            bool its = b == z.asset;
            assertEq(got.seen[b - 1], before.seen[b - 1], _at("a reclaim moved a token's marker"));
            assertEq(got.spent[b - 1] + (its && before.seen[b - 1] == z.chargedIn ? z.value : 0), before.spent[b - 1], _at("a token's count after a reclaim"));
            assertEq(got.totalSpent[b - 1] + (its && total[b] != 0 ? z.value : 0), before.totalSpent[b - 1], _at("a token's total after a reclaim"));
        }
    }

    // --- a venue's refund ---

    /// The order the decoder reads: the token and the name.
    function _order(uint256 name, uint256 asset) internal pure returns (bytes memory) {
        return abi.encode(_token(asset), bytes32(name));
    }

    /// The venue record under `name` in `asset`, as the policy keeps it for the installation that stands.
    function _venuePaid(uint256 name, uint256 asset) internal view returns (Paid memory) {
        return policy.venuePaid(address(account), id, address(venue), _token(asset), decoder.named(bytes32(name)));
    }

    /// `V`: what the account's balance grows by in the venue's refund call,
    /// and the record as name and asset. The venue is told to pay that much
    /// to the account, and the account asks the policy for the refund.
    function _return(uint256[] memory n) internal returns (bool ok) {
        venue.pays(ReplayToken(_token(n[2])), address(account), n[0]);
        try account.venueReclaim(policy, id, address(decoder), _order(n[1], n[2])) {
            ok = true;
        } catch {}
    }

    /// Each payment of an accepted operation is in its record: the sum, the
    /// part and the period as the history itself counts them.
    function _paidInto(uint256[] memory n) internal view {
        uint256 fundsAt = 6 + 2 * n[4] + 4 * n[5 + 2 * n[4]];
        for (uint256 i; i < n[fundsAt]; i++) {
            uint256 base = fundsAt + 1 + 3 * i;
            Payment storage y = payments[history][_key(n[base], n[base + 1])];
            Paid memory p = _venuePaid(n[base], n[base + 1]);
            assertEq(p.sum, y.sum, _at("a venue record's sum after a payment"));
            assertEq(p.part, y.part, _at("a venue record's part after a payment"));
            assertEq(p.chargedIn, y.chargedIn, _at("a venue record's period after a payment"));
        }
    }

    /// Only of a record with something in it (`_note`), and at most that:
    /// the record keeps the rest. To the token's count the part at most,
    /// where the count is still in the record's period; to the totals the
    /// whole, each as far as it holds; the native side alike at the face.
    /// No x402 record and no other token moves.
    function _returned(uint256[] memory n, Views memory before, Views memory got) internal view {
        Payment storage y = payments[history][_key(n[1], n[2])];
        Paid memory p = _venuePaid(n[1], n[2]);
        assertEq(p.sum, y.sum, _at("a venue record's sum after a refund"));
        assertEq(p.part, y.part, _at("a venue record's part after a refund"));
        assertEq(p.chargedIn, y.chargedIn, _at("a venue record's period after a refund"));
        assertEq(got.open, before.open, _at("a refund moved an x402 record"));
        uint256 a = n[2];
        uint256 scale = mandate.faceAsset == a ? mandate.faceScale : 0;
        assertEq(got.nativeSeen, before.nativeSeen, _at("a refund moved the native marker"));
        uint256 nativePart = before.nativeSeen == returnedIn ? returnedPart * scale : 0;
        assertEq(got.nativeSpent, before.nativeSpent - (nativePart < before.nativeSpent ? nativePart : before.nativeSpent), _at("the native count after a refund"));
        uint256 nativeWhole = mandate.totalN == 0 ? 0 : returned * scale;
        assertEq(got.nativeTotalSpent, before.nativeTotalSpent - (nativeWhole < before.nativeTotalSpent ? nativeWhole : before.nativeTotalSpent), _at("the native total after a refund"));
        for (uint256 b = 1; b <= ASSETS; b++) {
            bool its = b == a;
            assertEq(got.seen[b - 1], before.seen[b - 1], _at("a refund moved a token's marker"));
            assertEq(got.spent[b - 1] + (its && before.seen[b - 1] == returnedIn ? returnedPart : 0), before.spent[b - 1], _at("a token's count after a refund"));
            uint256 whole = its && total[b] != 0 ? returned : 0;
            assertEq(got.totalSpent[b - 1], before.totalSpent[b - 1] - (whole < before.totalSpent[b - 1] ? whole : before.totalSpent[b - 1]), _at("a token's total after a refund"));
        }
    }

    /// The policy's one event of an accepted refund: what returned, under the record's name.
    function _announcedReturn(uint256[] memory n, Vm.Log[] memory logs) internal view {
        assertEq(logs.length, 1, _at("the events of a refund"));
        assertEq(logs[0].emitter, address(policy), _at("a refund's event's emitter"));
        assertEq(logs[0].topics[0], AgentPolicy.VenueReclaimed.selector, _at("an event that is no refund's"));
        assertEq(logs[0].topics[1], bytes32(uint256(uint160(address(account)))), _at("a refund's event's account"));
        assertEq(logs[0].topics[2], id, _at("a refund's event's id"));
        assertEq(logs[0].topics[3], bytes32(uint256(uint160(address(decoder)))), _at("a refund's event's decoder"));
        assertEq(logs[0].data, abi.encode(decoder.named(bytes32(n[1])), _token(n[2]), returned), _at("a refund's event's terms"));
    }

    // --- what is read of the contract ---

    function _views() internal view returns (Views memory v) {
        (uint48 validUntil, uint32 epoch,,, uint128 spent,) = policy.configs(address(account), id);
        (v.installed, v.epoch) = (validUntil != 0, epoch);
        if (v.installed || epoch == 0) {
            v.nativeSpent = spent;
            (, v.nativeSeen) = policy.period(address(account), id);
            (, v.nativeTotalSpent) = policy.total(address(account), id);
            for (uint256 a; a < ASSETS; a++) {
                address token = _token(a + 1);
                v.spent[a] = policy.tokenLimit(address(account), id, token).spent;
                v.seen[a] = _tokenSeen(token, epoch);
                (, v.totalSpent[a]) = policy.tokenTotal(address(account), id, token);
            }
        } else {
            // an ended installation: what a successor is given of it
            uint32 ended = epoch - 1;
            (, v.nativeSpent, v.nativeSeen,,) = policy.spentBefore(address(account), id, ended);
            (, v.nativeTotalSpent) = policy.totalSpentBefore(address(account), id, ended);
            for (uint256 a; a < ASSETS; a++) {
                address token = _token(a + 1);
                (v.spent[a], v.seen[a]) = policy.tokenSpentBefore(address(account), id, ended, token);
                (, v.totalSpent[a]) = policy.tokenTotalSpentBefore(address(account), id, ended, token);
                // the marker read from its slot is the one the view gives
                assertEq(_tokenSeen(token, ended), v.seen[a], _at("a token's marker, slot against view"));
            }
        }
        // the records: those that stand and those the step names, and at an
        // install, a carry, an uninstall and a history's end every one
        for (uint256 i; i < named.length; i++) {
            Authorization storage z = authorizations[history][named[i]];
            if (!sweep && !z.stands && z.namedAt != steps) continue;
            Pending memory p = _pending(named[i]);
            if (p.value != 0) v.open++;
            v.records = keccak256(abi.encode(v.records, p.value, p.validBefore, p.token));
            // a record stands on the contract where the history's own count says it does
            if (holdRules) assertEq(p.value != 0, v.installed && z.stands, _at("a record, against the history's own count"));
        }
        // the venue records: every one the history named, under the installation that stands
        for (uint256 i; i < paid.length; i++) {
            Payment storage y = payments[history][paid[i]];
            Paid memory p = _venuePaid(y.name, y.asset);
            v.payments = keccak256(abi.encode(v.payments, p.sum, p.part, p.chargedIn));
            // what is paid and not returned on the contract is what the history's own count says
            if (holdRules) assertEq(p.sum, v.installed ? y.sum : 0, _at("a venue record, against the history's own count"));
        }
    }

    /// The marker of a token's count under the id's installation of `epoch`.
    /// No view gives it for an installation that stands: it is
    /// `TokenState.seen`, bits 144 to 191 of the second slot of
    /// `tokens[key][account]`, the fourth mapping of
    /// `PolicyStorage.Layout` at slot 0 (`PolicySlots` in `PolicyParts.sol`
    /// finds the counters the same way). `_views` holds it to
    /// `tokenSpentBefore` once the installation has ended.
    function _tokenSeen(address token, uint256 epoch) internal view returns (uint256) {
        bytes32 key = keccak256(abi.encode(keccak256(abi.encode(id, uint32(epoch))), token));
        bytes32 slot = keccak256(abi.encode(address(account), keccak256(abi.encode(key, uint256(3)))));
        return uint48(uint256(vm.load(address(policy), bytes32(uint256(slot) + 1))) >> 144);
    }

    /// The record of one of the history's authorizations under the id's
    /// installation that stands: by its EIP-712 digest, as the policy forms it.
    function _pending(uint256 d) internal view returns (Pending memory) {
        Authorization storage z = authorizations[history][d];
        bytes32 structHash =
            keccak256(abi.encode(typeHash, address(account), PAYEE, z.value, uint256(0), z.validBefore, _nonce(d)));
        bytes32 separator = x402[z.asset] && limited[z.asset] ? _domain(z.asset) : bytes32(0);
        return policy.x402Pending(
            address(account), id, keccak256(abi.encodePacked(hex"1901", separator, structHash))
        );
    }

    // --- names ---

    /// The authorizations a step names are the history's from before it, so
    /// that the readings before and after it see the same ones.
    function _nameThose(bytes1 kind, uint256[] memory n) internal {
        if (kind == "R") {
            _name(n[2], n[3], n[4], n[5]);
        } else if (kind == "V") {
            _namePayment(n[1], n[2]);
        } else if (kind == "C") {
            uint256 regsAt = 5 + 2 * n[4];
            for (uint256 i; i < n[regsAt]; i++) {
                _name(n[regsAt + 1 + 4 * i], n[regsAt + 2 + 4 * i], n[regsAt + 3 + 4 * i], n[regsAt + 4 + 4 * i]);
            }
            uint256 fundsAt = regsAt + 1 + 4 * n[regsAt];
            for (uint256 i; i < n[fundsAt]; i++) {
                _namePayment(n[fundsAt + 1 + 3 * i], n[fundsAt + 2 + 3 * i]);
            }
        }
    }

    /// A venue record the history names, by its name and asset.
    function _namePayment(uint256 name, uint256 asset) internal {
        bytes32 key = _key(name, asset);
        Payment storage y = payments[history][key];
        if (y.named) return;
        (y.named, y.name, y.asset) = (true, name, asset);
        paid.push(key);
    }

    function _key(uint256 name, uint256 asset) internal pure returns (bytes32) {
        return keccak256(abi.encode(name, asset));
    }

    /// An authorization the history names: the same digest is the same terms.
    function _name(uint256 d, uint256 a, uint256 value, uint256 validBefore) internal {
        Authorization storage z = authorizations[history][d];
        z.namedAt = steps;
        if (!z.named) {
            (z.named, z.asset, z.value, z.validBefore) = (true, a, value, validBefore);
            named.push(d);
            return;
        }
        assertTrue(z.asset == a && z.value == value && z.validBefore == validBefore, _at("one digest, two authorizations"));
    }

    function _token(uint256 asset) internal pure returns (address) {
        return address(uint160(0xA55E7000 + asset));
    }

    function _domain(uint256 asset) internal pure returns (bytes32) {
        return keccak256(abi.encode("the domain of asset", asset));
    }

    function _nonce(uint256 d) internal view returns (bytes32) {
        return keccak256(abi.encode(history, d));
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

    /// The numbers of a line after its letter; `letter` the letter it must start with, if given.
    function _numbers(string memory line, string memory letter) internal view returns (uint256[] memory n) {
        string[] memory words = vm.split(line, " ");
        if (bytes(letter).length != 0) assertEq(words[0], letter, _at("a step without its line of expectations"));
        n = new uint256[](words.length - 1);
        for (uint256 i = 1; i < words.length; i++) {
            n[i - 1] = vm.parseUint(words[i]);
        }
    }

    /// Where a difference is: the history and the step.
    function _at(string memory what) internal view returns (string memory) {
        return string.concat(what, ": history ", vm.toString(history), ", step ", vm.toString(steps), " (", title, ")");
    }
}
