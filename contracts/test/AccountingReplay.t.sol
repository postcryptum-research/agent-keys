// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {Test, Vm} from "forge-std/Test.sol";

import {AgentPolicy} from "../src/AgentPolicy.sol";
import {IAgentPolicy} from "../src/policy/IAgentPolicy.sol";
import {Pending} from "../src/policy/PolicyStorage.sol";
import {SafeNonceAssert} from "../src/SafeNonceAssert.sol";
import {deployPolicy} from "./PolicyParts.sol";

import {Kernel} from "kernel/src/Kernel.sol";
import {PackedUserOperation} from "kernel/src/interfaces/PackedUserOperation.sol";
import {Execution} from "kernel/src/types/Structs.sol";
import {ExecMode} from "kernel/src/types/Types.sol";
import {ExecLib} from "kernel/src/utils/ExecLib.sol";

/// Stands where the Kernel account and the EntryPoint stand for the policy.
/// As Kernel, it is the caller of `onInstall`, `onUninstall`,
/// `checkUserOpPolicy` and `x402Reclaim`, and it reverts when the policy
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
}

/// What `x402Reclaim` asks of a token: its word on an authorization's nonce.
/// EIP-3009 keeps one state for a nonce used and a nonce cancelled.
contract ReplayToken {
    mapping(address => mapping(bytes32 => bool)) public authorizationState;

    /// A facilitator presented the authorization.
    function settle(address authorizer, bytes32 nonce) external {
        authorizationState[authorizer][nonce] = true;
    }

    /// The authorizer cancelled it.
    function cancel(address authorizer, bytes32 nonce) external {
        authorizationState[authorizer][nonce] = true;
    }
}

/// The histories of the accounting model, replayed on the policy (#568).
///
/// `test/vectors/accounting-histories.txt` is printed by the model in Lean
/// (`verification/accounting`, `lake exe corpus`): histories of installs,
/// carries, operations, reclaims and uninstalls, each step with what the
/// model answers after it. Each step is made here on the policy as it is
/// built from the sources, through an account that stands where Kernel and
/// the EntryPoint stand, and two things are held after it:
///
/// - the model's answer against the contract: accepted or refused, every
///   counter and marker, and which authorizations have a record;
/// - rules stated here a second time, on the contract's state alone and
///   without the model's answer: no count past its budget, no total past
///   its limit, a refused step changes nothing, an accepted operation is
///   within its caps and books exactly what it moved, a reclaim gives back
///   exactly what its registration charged and only of a record that
///   stands, an install starts from zero and a carry raises no count.
///
/// This is differential testing: the histories that pass show agreement on
/// those histories, and prove nothing of any other. What the model proves,
/// and what ties it to the contract, is in `docs/ACCOUNTING_MODEL.md`.
contract AccountingReplayTest is Test {
    string internal constant CORPUS = "test/vectors/accounting-histories.txt";

    address internal constant COUNTER = address(0xC0);
    address internal constant PAYEE = address(0x1001);
    bytes4 internal constant ERC20_TRANSFER = 0xa9059cbb;
    /// The assets a line of expectations names: 1 and 2. Asset 3 is one no mandate limits.
    uint256 internal constant ASSETS = 2;

    IAgentPolicy internal policy;
    ReplayAccount internal account;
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
    }

    function setUp() public {
        policy = deployPolicy(address(new SafeNonceAssert()));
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
    }

    /// The histories written by hand, one for each case with a name.
    function test_replay_theHistoriesWrittenByHand() public {
        (uint256 histories, uint256 accepted, uint256 refused) = _replay(0);
        // the file is the one the model prints: a short or an empty one is no replay
        assertGe(histories, 27, "histories");
        assertGe(accepted, 100, "accepted steps");
        assertGe(refused, 50, "refused steps");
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
        // an install, a carry and an uninstall touch every record; an operation and a reclaim their own
        sweep = kind != "C" && kind != "R";
        _nameThose(kind, n);
        Views memory before = _views();
        if (kind == "C") vm.recordLogs();
        ok = _do(kind, n, before.epoch);
        if (ok && kind == "C") _announced(n, vm.getRecordedLogs());
        if (ok) _note(kind, n);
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
        } else if (kind == "R") {
            _refunded(n, before, got);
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
        assertEq(expect.length, 7 + 3 * ASSETS + open, _at("the line of expectations"));
        // the model keeps an ended installation's records, which nothing vouches for any more
        if (!got.installed) return;
        assertEq(got.open, open, _at("how many records stand"));
        for (uint256 i; i < open; i++) {
            uint256 d = expect[7 + 3 * ASSETS + i];
            assertTrue(authorizations[history][d].named, _at("the model names an authorization the history has not"));
            assertTrue(_pending(d).value != 0, _at("a record the model has and the contract has not"));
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
        // value to the counter, x402 on the policy, and each limited token's `transfer`
        m.targets = new address[](count + 2);
        m.selectors = new bytes4[](count + 2);
        (m.targets[0], m.selectors[0]) = (COUNTER, bytes4(0));
        (m.targets[1], m.selectors[1]) = (address(policy), AgentPolicy.x402Authorize.selector);
        m.tokens = new WideCap[](count);
        m.payees = new AgentPolicy.TokenPayees[](count);
        uint256 totals;
        for (uint256 i; i < count; i++) {
            if (n[12 + 5 * i] != 0) totals++;
        }
        m.tokenTotals = new WideTotal[](totals);
        totals = 0;
        for (uint256 i; i < count; i++) {
            uint256 base = 9 + 5 * i;
            address token = _token(n[base]);
            (m.targets[i + 2], m.selectors[i + 2]) = (token, ERC20_TRANSFER);
            m.tokens[i] = WideCap(token, n[base + 1], n[base + 2], n[base + 4] == 1 ? _domain(n[base]) : bytes32(0));
            // a token the agent transfers or pays x402 in is paid to a list (#514)
            m.payees[i].token = token;
            m.payees[i].payees = new address[](1);
            m.payees[i].payees[0] = PAYEE;
            if (n[base + 3] != 0) m.tokenTotals[totals++] = WideTotal(token, n[base + 3]);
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
    /// and validBefore.
    ///
    /// The operation as the account's batch: the value to the counter, each
    /// metered amount as a `transfer` of its token to the payee, each
    /// registration as `x402Authorize` on the policy.
    function _operation(uint256[] memory n) internal view returns (PackedUserOperation memory op) {
        uint256 legs = n[4];
        uint256 regs = n[5 + 2 * legs];
        Execution[] memory calls = new Execution[](1 + legs + regs);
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

    /// What an operation moves of each asset, summed here.
    function _moved(uint256[] memory n) internal pure returns (uint256[ASSETS + 2] memory moved) {
        uint256 legs = n[4];
        for (uint256 i; i < legs; i++) {
            moved[n[5 + 2 * i]] += n[6 + 2 * i];
        }
        for (uint256 i; i < n[5 + 2 * legs]; i++) {
            moved[n[7 + 2 * legs + 4 * i]] += n[8 + 2 * legs + 4 * i];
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
    /// registration, in its order and with its terms, and nothing more (#702).
    /// The replay runs the validation and no execution, so this is also what
    /// stands of an operation whose execution reverts: booked, charged and
    /// announced.
    function _announced(uint256[] memory n, Vm.Log[] memory logs) internal view {
        uint256 regsAt = 5 + 2 * n[4];
        assertEq(logs.length, n[regsAt], _at("the events of an operation"));
        for (uint256 i; i < logs.length; i++) {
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
        } else if (kind == "C") {
            uint256 regsAt = 5 + 2 * n[4];
            for (uint256 i; i < n[regsAt]; i++) {
                _name(n[regsAt + 1 + 4 * i], n[regsAt + 2 + 4 * i], n[regsAt + 3 + 4 * i], n[regsAt + 4 + 4 * i]);
            }
        }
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
