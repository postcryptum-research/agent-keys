// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {AgentPolicy} from "../src/AgentPolicy.sol";
import {PolicySlots, deployPolicy} from "./PolicyParts.sol";
import {IAgentPolicy} from "../src/policy/IAgentPolicy.sol";
import {ShapedMandate} from "./ShapedMandate.sol";
import {SafeShapes} from "../src/judges/SafeShapes.sol";
import {Kernel} from "kernel/src/Kernel.sol";
import {PackedUserOperation} from "kernel/src/interfaces/PackedUserOperation.sol";
import {ExecLib} from "kernel/src/utils/ExecLib.sol";
import {ExecMode} from "kernel/src/types/Types.sol";
import {Execution} from "kernel/src/types/Structs.sol";
import {SafeNonceAssert} from "../src/SafeNonceAssert.sol";
import {Vm} from "forge-std/Vm.sol";

/// Symbolic proofs of the budget invariant and of value-faithfulness,
/// proven with Kontrol (KEVM, https://github.com/runtimeverification/kontrol).
///
/// A prover treats each `check_` function's arguments as symbolic, so the
/// amounts below stand for *every* value at once, not a fuzzed sample. This
/// lifts the budget bound that `PolicyFuzz.t.sol` already asserts under
/// differential fuzzing (lines 390-392, 414-416) from "held on the seeds
/// tried" to "held on all inputs" — for the one path proven here.
///
/// To run it, from a copy of `contracts/` holding `src/`, `lib/`,
/// `foundry.toml` and this one file in `test/` (with the whole suite in
/// `test/` the build takes far longer), as `.github/workflows/kontrol.yml`
/// does:
///
///     docker run --rm -e KPROFILE_TELEMETRY_DISABLED=true \
///       -v "$PWD:/home/user/workspace" -w /home/user/workspace \
///       runtimeverificationinc/kontrol:ubuntu-jammy-1.0.255 \
///       bash -c 'kontrol build && kontrol prove --match-test "BudgetProof.check_" --workers 3'
///
/// What is proven, each for every value of its symbolic amounts (#124, #130):
///
/// - the accounting of a token `transfer` and of a plain native transfer: in
///   one operation, accepted only within the cap per operation, booked
///   exactly and within the budget; in two operations in a row, the counter
///   is exactly the sum of the accepted amounts, never wrapped and never past
///   the budget (that the second accepted amount is within the cap is not
///   asserted there; the one-operation proofs hold the cap);
/// - the same summed over the legs of one operation, with the number of legs
///   fixed at two: an account batch (ERC-7579 `CALLTYPE_BATCH`), a Safe
///   transaction's inner value, and a Safe's delegatecalled multiSend;
/// - value-faithfulness on the account's own paths: the operation the policy
///   accepted is then executed the way Kernel v3.3 executes it
///   (`Kernel.execute` is `ExecLib.execute(mode, data)` behind its access
///   check), and what reaches the payee is exactly what was booked;
/// - no standing allowances: an approval is accepted only with its withdrawal
///   in the same operation, within the cap, and booked as a transfer is;
/// - carried counts (#287): the mandate installed again with a predecessor
///   whose answer is symbolic starts from that answer cut to the budget, and
///   a token or native transfer is then accepted only within the cap and what
///   the carried count left of the budget, and booked on top of it;
/// - totals over the mandate's life (#470): under a budget per day with a
///   total beside the native budget and the token's, a transfer in each of
///   two days is booked to the total as to the day's budget: the total's
///   count is exactly the sum of the accepted amounts, never past the total,
///   and never below what the day's budget counts (a total installed with
///   the mandate, not carried: every charge adds to both); and a total
///   carried from a predecessor's symbolic answer starts from it cut to the
///   total, and a transfer is then accepted only within what it left;
/// - gas (#663): with no paymaster named the account pays its gas out of its
///   own deposit, and the most the operation can cost, its three gas limits
///   at its own price per gas, is charged to the native budget beside the
///   value, booked exactly and within the budget; the cap per operation
///   holds the value alone; the price per gas is symbolic, the limits fixed;
/// - a budget per period (#663): under a period two transfers on the same
///   day are summed and held to the budget as without one; a transfer on the
///   next day starts the budget afresh, so it is refused only past the cap,
///   whatever the day before spent, and the count is then its amount alone;
///   once a day is seen an earlier one is refused; for the native budget
///   and for a token's.
///
/// `.github/workflows/kontrol.yml` also breaks each rule alone, in a copy of
/// the policy, and requires its proof to fail. Timings are in
/// docs/FUZZING.md. Kontrol sends anonymous usage data unless
/// `KPROFILE_TELEMETRY_DISABLED=true` is set. Halmos checks the same proofs
/// in about a minute, in a symbolic EVM of its own: `scripts/halmos.py`.
///
/// SCOPE. The number of legs is fixed (two); a loop over a length the caller
/// chooses stays with the fuzzing (`PolicyFuzz.t.sol`). The shapes are fixed
/// too: well-formed encodings with symbolic amounts, not symbolic offsets or
/// trailing bytes, which the parsers' own tests and the fuzzing hold. Gas is
/// in one proof, its price symbolic and its three limits fixed, and a
/// paymaster's bill (#514) in none: every operation here has an empty
/// paymaster field.
/// A budget per day is in five proofs, two days each; a period of another
/// length is the same arithmetic.
/// Faithfulness is proven for the account's single and batch paths; a Safe
/// executing its transaction is `SafeFaithfulProof.t.sol`'s, under Halmos
/// (docs/FUZZING.md, "Faithfulness inside a Safe"). A refusal is modelled as the
/// EntryPoint handles it: `handleOps` reverts, so nothing stays booked, not
/// even the earlier legs of a refused batch, which the policy books before
/// it reaches the leg it refuses. A validation that reverts (an amount so
/// large that a sum would wrap) is a refusal too.
///
/// The run needs no network and changes no on-chain state. This file adds
/// nothing to `forge test`: `check_` is not a forge test prefix.
contract Acct {
    function entrypoint() external pure returns (address) {
        return 0x0000000071727De22E5E9d8BAf0edAc6f37da032;
    }

    /// Kernel's `validationConfig`, as `PolicyInstall` reads it for the
    /// account's validators: this stand-in holds none.
    function validationConfig(bytes21) external pure returns (uint32, address) {
        return (0, address(0));
    }

    function install(IAgentPolicy p, bytes calldata d) external {
        p.onInstall(d);
    }

    function uninstall(IAgentPolicy p, bytes32 id) external {
        p.onUninstall(abi.encodePacked(id));
    }

    function validate(IAgentPolicy p, bytes32 id, PackedUserOperation calldata op) external returns (uint256) {
        return p.checkUserOpPolicy(id, op);
    }

    /// Kernel v3.3's `execute` (Kernel.sol:330-332) without its access check:
    /// the same selector, the same decoding, the same calls.
    function execute(ExecMode execMode, bytes calldata executionCalldata) external payable {
        ExecLib.execute(execMode, executionCalldata);
    }

    receive() external payable {}
}

/// A token that only records what it was told to move.
contract Recorder {
    mapping(address => uint256) public received;

    function transfer(address to, uint256 amount) external returns (bool) {
        received[to] += amount;
        return true;
    }
}

/// A predecessor whose answers are the proof's symbolic counts (#287): one
/// budget over the mandate's life, as the harness's mandate has, and no native
/// face. Created without constructor arguments and given its counts by a
/// call: arguments appended to the creation code would make that code
/// symbolic, and KEVM cannot find the jump destinations of symbolic code
/// (`EVMC_BAD_JUMP_DESTINATION` during the creation). Kept in storage, so
/// that its code, and the code hash the install pins, stay concrete.
contract Answering {
    uint128 internal native;
    uint128 internal tokenCount;

    function set(uint128 native_, uint128 tokenCount_) external {
        (native, tokenCount) = (native_, tokenCount_);
    }

    function spentBefore(address, bytes32, uint32) external view returns (uint32, uint128, uint48, address, uint8) {
        return (0, native, 0, address(0), 0);
    }

    function tokenSpentBefore(address, bytes32, uint32, address) external view returns (uint128, uint48) {
        return (tokenCount, 0);
    }
}

/// A predecessor whose answers are the proof's symbolic counts of its totals
/// (#470). It answers another period than the mandate's, so that the counts
/// per period start from zero and the proofs are about the totals alone.
contract AnsweringTotals {
    uint128 internal native;
    uint128 internal tokenCount;

    function set(uint128 native_, uint128 tokenCount_) external {
        (native, tokenCount) = (native_, tokenCount_);
    }

    function spentBefore(address, bytes32, uint32) external pure returns (uint32, uint128, uint48, address, uint8) {
        return (0, 0, 0, address(0), 0);
    }

    function tokenSpentBefore(address, bytes32, uint32, address) external pure returns (uint128, uint48) {
        return (0, 0);
    }

    function totalSpentBefore(address, bytes32, uint32) external view returns (uint128, uint128) {
        return (1, native);
    }

    function tokenTotalSpentBefore(address, bytes32, uint32, address) external view returns (uint128, uint128) {
        return (1, tokenCount);
    }
}

contract BudgetProof {
    Vm internal constant vm = Vm(address(uint160(uint256(keccak256("hevm cheat code")))));

    IAgentPolicy internal policy;
    Acct internal acct;
    address internal token;
    // the mandate's parameters before the judge is pinned, and the judge
    bytes internal mandate;
    address internal judge;

    // the address the policy is built with for its Safe nonce assertion; the harness only names it
    address internal constant NONCE_ASSERT = address(0xA55E);
    bytes32 internal constant ID = bytes32(bytes4(0x66757a7a));
    address internal constant PAYEE = address(0x1001);
    address internal constant SAFE = address(0x5AFE);
    address internal constant MULTISEND = address(0x3157);
    bytes4 internal constant TRANSFER = 0xa9059cbb;
    bytes4 internal constant APPROVE = 0x095ea7b3;
    address internal constant SPENDER = address(0x5BE4);
    bytes4 internal constant SAFE_EXEC = 0x6a761202;
    bytes4 internal constant MULTI_SEND = 0x8d80ff0a;
    // Each budget is reachable within two operations: with a budget above
    // twice the cap, a broken budget check could never show (#130, item 3).
    uint128 internal constant A_MAX = 100;
    uint128 internal constant A_BUDGET = 150;
    uint128 internal constant MAX_VALUE = 1 ether;
    uint128 internal constant BUDGET = 1.5 ether;
    uint48 internal constant UNTIL = type(uint48).max;
    // Totals (#470): a budget per day, and a total beside each budget that
    // two days' caps pass, so that a broken total check shows
    uint32 internal constant DAY = 1 days;
    uint48 internal constant P = 20_000;
    uint128 internal constant A_TOTAL = 160;
    uint128 internal constant TOTAL = 1.6 ether;
    // Gas (#663): the limits of the proof with a symbolic price per gas, each not 0
    uint128 internal constant VERIFICATION_GAS = 100_000;
    uint128 internal constant CALL_GAS = 70_000;
    uint256 internal constant PRE_VERIFICATION_GAS = 21_000;

    function setUp() public {
        policy = deployPolicy(NONCE_ASSERT);
        acct = new Acct();
        token = address(new Recorder());
        vm.deal(address(acct), 10 ether);
        // One mandate: plain native transfers to PAYEE (value capped per op
        // and by the budget), token transfers (amount capped per op and by
        // the token budget, to PAYEE and SPENDER), a Safe's transactions and its multiSend.
        address[] memory targets = new address[](5);
        bytes4[] memory selectors = new bytes4[](5);
        (targets[0], selectors[0]) = (PAYEE, bytes4(0)); // plain value transfer
        (targets[1], selectors[1]) = (token, TRANSFER);
        (targets[2], selectors[2]) = (SAFE, SAFE_EXEC);
        (targets[3], selectors[3]) = (MULTISEND, MULTI_SEND);
        (targets[4], selectors[4]) = (token, APPROVE);
        AgentPolicy.TokenCap[] memory tokens = new AgentPolicy.TokenCap[](1);
        tokens[0] = AgentPolicy.TokenCap(token, A_MAX, A_BUDGET, bytes32(0));
        // a token the agent transfers is paid to a list (#514): the payee and the spender
        address[] memory listed = new address[](2);
        (listed[0], listed[1]) = (PAYEE, SPENDER);
        AgentPolicy.TokenPayees[] memory payees = new AgentPolicy.TokenPayees[](1);
        payees[0] = AgentPolicy.TokenPayees(token, listed);
        mandate = abi.encode(targets, selectors, MAX_VALUE, BUDGET, UNTIL, tokens, uint48(0), payees);
        judge = address(new SafeShapes());
        acct.install(policy, abi.encodePacked(ID, ShapedMandate.shaped(mandate, judge)));
    }

    /// The same mandate installed again under the same id, starting from a
    /// predecessor's answers (#287).
    function _installCarrying(uint128 native, uint128 tokenCount) internal {
        Answering answering = new Answering();
        answering.set(native, tokenCount);
        address predecessor = address(answering);
        acct.uninstall(policy, ID);
        acct.install(
            policy,
            abi.encodePacked(
                ID,
                ShapedMandate.carrying(mandate, judge, AgentPolicy.Predecessor(predecessor, predecessor.codehash, ID, 0))
            )
        );
    }

    /// The same mandate installed again under the same id with a budget per
    /// day and totals (#470), carrying a predecessor's answers when one is
    /// named.
    function _installTotals(address predecessor) internal {
        AgentPolicy.Predecessor memory carry;
        if (predecessor != address(0)) carry = AgentPolicy.Predecessor(predecessor, predecessor.codehash, ID, 0);
        acct.uninstall(policy, ID);
        acct.install(policy, abi.encodePacked(ID, ShapedMandate.totaled(mandate, judge, DAY, carry, TOTAL, token, A_TOTAL)));
    }

    /// The same mandate installed again under the same id with a budget per
    /// day and no totals (#663): every count is of the day the operation names.
    function _installPeriodic() internal {
        acct.uninstall(policy, ID);
        acct.install(policy, abi.encodePacked(ID, ShapedMandate.periodic(mandate, judge, DAY)));
    }

    /// The operation, naming the day it is for
    function _inDay(PackedUserOperation memory op, uint48 day) internal pure returns (PackedUserOperation memory) {
        op.signature = abi.encodePacked(day);
        return op;
    }

    // --- building one fixed-shape operation, symbolic leaves only ---

    function _op(ExecMode mode, bytes memory executionData) internal pure returns (PackedUserOperation memory op) {
        op.callData = abi.encodeWithSelector(Kernel.execute.selector, mode, executionData);
        // gas fields zero: isolate the value/token accounting from the gas
        // charge (paymasterAndData is empty, so the account would pay gas, but
        // with zero gasFees the charge is zero, leaving only `value`).
        op.accountGasLimits = bytes32(0);
        op.gasFees = bytes32(0);
    }

    /// The operation with its gas fields set (#663): the two limits of
    /// `accountGasLimits` (verification high, call low), `preVerificationGas`
    /// and the price per gas, `gasFees`' low half; its high half, the priority
    /// fee, stays 0: the policy does not read it. With no paymaster named the
    /// account pays, and the policy charges the most this can cost.
    function _priced(
        PackedUserOperation memory op,
        uint128 verificationGas,
        uint128 callGas,
        uint256 preVerificationGas,
        uint128 maxFeePerGas
    ) internal pure returns (PackedUserOperation memory) {
        op.accountGasLimits = bytes32((uint256(verificationGas) << 128) | callGas);
        op.preVerificationGas = preVerificationGas;
        op.gasFees = bytes32(uint256(maxFeePerGas));
        return op;
    }

    function _single(address target, uint256 value, bytes memory data) internal pure returns (PackedUserOperation memory) {
        return _op(ExecMode.wrap(bytes32(0)), ExecLib.encodeSingle(target, value, data));
    }

    function _batch(Execution[] memory legs) internal pure returns (PackedUserOperation memory) {
        // CALLTYPE_BATCH (0x01) in the mode's first byte, default exec type
        return _op(ExecMode.wrap(bytes32(uint256(1) << 248)), ExecLib.encodeBatch(legs));
    }

    function _transfer(uint256 amount) internal view returns (Execution memory) {
        return Execution(token, 0, abi.encodeWithSelector(TRANSFER, PAYEE, amount));
    }

    /// The account's nonce-guarded Safe transaction: the assertion, then the call.
    function _guardedSafe(address to, uint256 value, bytes memory inner, uint256 operation)
        internal
        pure
        returns (PackedUserOperation memory)
    {
        Execution[] memory legs = new Execution[](2);
        legs[0] = Execution(NONCE_ASSERT, 0, abi.encodeWithSelector(SafeNonceAssert.check.selector, SAFE, uint256(0)));
        legs[1] = Execution(
            SAFE,
            0,
            abi.encodeWithSelector(
                SAFE_EXEC, to, value, inner, operation, uint256(0), uint256(0), uint256(0), address(0), address(0), ""
            )
        );
        return _batch(legs);
    }

    /// One validation as the EntryPoint (v0.7) runs it: a refusal reverts the
    /// whole `handleOps` (`FailedOp`, "AA24 signature error"), and with it
    /// whatever the policy booked for the earlier legs of a refused batch. A
    /// validation that reverts is a refusal too. Returns 1 for refused.
    function _validate(PackedUserOperation memory op) internal returns (uint256) {
        try this.validateAsEntryPoint(op) returns (uint256 r) {
            return r;
        } catch {
            return 1;
        }
    }

    function validateAsEntryPoint(PackedUserOperation calldata op) external returns (uint256 r) {
        r = acct.validate(policy, ID, op);
        require(r != 1, "AA24 signature error");
    }

    // The counters by their slots, not through the policy's fallback (`PolicySlots`)
    function _tokenSpent() internal view returns (uint128) {
        return PolicySlots.tokenSpent(address(policy), address(acct), ID, token);
    }

    function _nativeSpent() internal view returns (uint128) {
        return PolicySlots.nativeSpent(address(policy), address(acct), ID);
    }

    function _tokenTotalSpent() internal view returns (uint128) {
        return PolicySlots.tokenTotalSpent(address(policy), address(acct), ID, token);
    }

    function _nativeTotalSpent() internal view returns (uint128) {
        return PolicySlots.nativeTotalSpent(address(policy), address(acct), ID);
    }

    // --- one call ---

    /// A single token transfer of a symbolic amount: whenever it is accepted,
    /// the token's spent is exactly the amount, within the per-op cap and the
    /// budget; whenever it is refused, nothing was booked.
    function check_tokenTransfer_oneOp(uint256 amount) public {
        uint256 r = _validate(_single(token, 0, abi.encodeWithSelector(TRANSFER, PAYEE, amount)));
        if (r == 1) {
            assert(_tokenSpent() == 0); // refused: nothing booked
        } else {
            assert(amount <= A_MAX); // accepted only within the per-op cap
            assert(_tokenSpent() == amount);
            assert(_tokenSpent() <= A_BUDGET);
        }
    }

    /// Two token transfers of symbolic amounts in sequence, each accepted or
    /// refused: the cumulative spent is exactly the sum of the accepted ones,
    /// so a refused second operation leaves the first one's charge as it was,
    /// never over the budget, and never wrapped past uint128.
    function check_tokenTransfer_twoOps(uint256 a1, uint256 a2) public {
        uint256 r1 = _validate(_single(token, 0, abi.encodeWithSelector(TRANSFER, PAYEE, a1)));
        uint256 r2 = _validate(_single(token, 0, abi.encodeWithSelector(TRANSFER, PAYEE, a2)));
        // an accepted amount is within the cap, so the sum cannot wrap
        assert(_tokenSpent() == (r1 == 1 ? 0 : a1) + (r2 == 1 ? 0 : a2));
        assert(_tokenSpent() <= A_BUDGET);
    }

    /// A single plain native transfer of a symbolic value: accepted only within
    /// the per-op cap, and the native spent then never passes the budget.
    function check_nativeTransfer_oneOp(uint256 value) public {
        uint256 r = _validate(_single(PAYEE, value, ""));
        if (r == 1) {
            assert(_nativeSpent() == 0);
        } else {
            assert(value <= MAX_VALUE);
            assert(_nativeSpent() == value);
            assert(_nativeSpent() <= BUDGET);
        }
    }

    /// Two plain native transfers in sequence, each accepted or refused: the
    /// native spent is exactly the sum of the accepted ones and never passes
    /// the budget.
    function check_nativeTransfer_twoOps(uint256 v1, uint256 v2) public {
        uint256 r1 = _validate(_single(PAYEE, v1, ""));
        uint256 r2 = _validate(_single(PAYEE, v2, ""));
        assert(_nativeSpent() == (r1 == 1 ? 0 : v1) + (r2 == 1 ? 0 : v2));
        assert(_nativeSpent() <= BUDGET);
    }

    // --- the legs of one operation, summed ---

    /// Two token transfers in one account batch: the cap per operation holds
    /// for their sum, not for each leg (splitting does not escape it).
    function check_tokenBatch_twoLegs(uint256 a1, uint256 a2) public {
        Execution[] memory legs = new Execution[](2);
        (legs[0], legs[1]) = (_transfer(a1), _transfer(a2));
        uint256 r = _validate(_batch(legs));
        if (r == 1) {
            assert(_tokenSpent() == 0);
        } else {
            assert(a1 + a2 <= A_MAX);
            assert(_tokenSpent() == a1 + a2);
        }
    }

    /// Two native transfers in one account batch: their sum is what is capped
    /// and booked.
    function check_nativeBatch_twoLegs(uint256 v1, uint256 v2) public {
        Execution[] memory legs = new Execution[](2);
        (legs[0], legs[1]) = (Execution(PAYEE, v1, ""), Execution(PAYEE, v2, ""));
        uint256 r = _validate(_batch(legs));
        if (r == 1) {
            assert(_nativeSpent() == 0);
        } else {
            assert(v1 + v2 <= MAX_VALUE);
            assert(_nativeSpent() == v1 + v2);
        }
    }

    /// The value a Safe transaction sends from the Safe counts as the
    /// account's: capped and booked like a transfer of its own.
    function check_safe_innerValue(uint256 value) public {
        uint256 r = _validate(_guardedSafe(PAYEE, value, "", 0));
        if (r == 1) {
            assert(_nativeSpent() == 0);
        } else {
            assert(value <= MAX_VALUE);
            assert(_nativeSpent() == value);
        }
    }

    /// A Safe delegatecalling multiSend with two legs: their sum is capped and
    /// booked.
    function check_safe_multiSend_twoLegs(uint256 v1, uint256 v2) public {
        bytes memory txs = abi.encodePacked(uint8(0), PAYEE, v1, uint256(0), uint8(0), PAYEE, v2, uint256(0));
        uint256 r = _validate(_guardedSafe(MULTISEND, 0, abi.encodeWithSelector(MULTI_SEND, txs), 1));
        if (r == 1) {
            assert(_nativeSpent() == 0);
        } else {
            assert(v1 + v2 <= MAX_VALUE);
            assert(_nativeSpent() == v1 + v2);
        }
    }

    // --- no standing allowances ---

    /// An approval of a limited token is accepted alone only if it grants
    /// nothing; with its withdrawal (`approve(spender, 0)`) later in the same
    /// operation it is accepted within the cap per operation and booked as a
    /// transfer is. Nothing the agent grants outlives the operation.
    function check_allowance_mustBeWithdrawn(uint256 amount) public {
        // alone: it would stand
        uint256 r1 = _validate(_single(token, 0, abi.encodeWithSelector(APPROVE, SPENDER, amount)));
        if (r1 != 1) assert(amount == 0);
        // granted and withdrawn in one batch
        uint256 before = _tokenSpent();
        Execution[] memory legs = new Execution[](2);
        legs[0] = Execution(token, 0, abi.encodeWithSelector(APPROVE, SPENDER, amount));
        legs[1] = Execution(token, 0, abi.encodeWithSelector(APPROVE, SPENDER, uint256(0)));
        uint256 r2 = _validate(_batch(legs));
        if (r2 == 1) {
            assert(_tokenSpent() == before);
        } else {
            assert(amount <= A_MAX);
            assert(_tokenSpent() == before + amount);
        }
    }

    // --- value-faithfulness: what the account then moves is what was booked ---

    /// A single token transfer, accepted, then executed as Kernel executes it:
    /// the payee receives exactly what the token's budget booked.
    function check_faithful_single(uint256 amount) public {
        PackedUserOperation memory op = _single(token, 0, abi.encodeWithSelector(TRANSFER, PAYEE, amount));
        if (_validate(op) == 1) return;
        (bool ok,) = address(acct).call(op.callData);
        assert(ok);
        assert(Recorder(token).received(PAYEE) == _tokenSpent());
    }

    /// A batch of a token transfer and a native transfer, accepted, then
    /// executed as Kernel executes it: the payee receives exactly the tokens
    /// and the value that were booked.
    function check_faithful_batch(uint256 amount, uint256 value) public {
        Execution[] memory legs = new Execution[](2);
        (legs[0], legs[1]) = (_transfer(amount), Execution(PAYEE, value, ""));
        PackedUserOperation memory op = _batch(legs);
        if (_validate(op) == 1) return;
        uint256 before = PAYEE.balance;
        (bool ok,) = address(acct).call(op.callData);
        assert(ok);
        assert(Recorder(token).received(PAYEE) == _tokenSpent());
        assert(PAYEE.balance - before == _nativeSpent());
    }

    // --- carried counts (#287) ---

    /// The mandate installed again with a predecessor answering a symbolic
    /// token count: the install starts from it cut to the budget, a transfer
    /// of a symbolic amount is accepted only within the cap and within what
    /// the carried count left of the budget, and booked on top of it; refused,
    /// it books nothing.
    function check_carried_token(uint128 carried, uint256 amount) public {
        _installCarrying(0, carried);
        uint256 start = carried < A_BUDGET ? carried : A_BUDGET;
        assert(_tokenSpent() == start);
        uint256 r = _validate(_single(token, 0, abi.encodeWithSelector(TRANSFER, PAYEE, amount)));
        if (r == 1) {
            assert(_tokenSpent() == start);
        } else {
            assert(amount <= A_MAX);
            assert(_tokenSpent() == start + amount);
            assert(_tokenSpent() <= A_BUDGET);
        }
    }

    /// The same for a symbolic native count and a plain native transfer.
    function check_carried_native(uint128 carried, uint256 value) public {
        _installCarrying(carried, 0);
        uint256 start = carried < BUDGET ? carried : BUDGET;
        assert(_nativeSpent() == start);
        uint256 r = _validate(_single(PAYEE, value, ""));
        if (r == 1) {
            assert(_nativeSpent() == start);
        } else {
            assert(value <= MAX_VALUE);
            assert(_nativeSpent() == start + value);
            assert(_nativeSpent() <= BUDGET);
        }
    }

    // --- totals over the mandate's life (#470) ---

    /// A token transfer of a symbolic amount on each of two days: the total's
    /// count is exactly the sum of the accepted amounts, never past the
    /// total, and never below what the second day's budget counts.
    function check_total_token_twoPeriods(uint256 a1, uint256 a2) public {
        _installTotals(address(0));
        uint256 r1 = _validate(_inDay(_single(token, 0, abi.encodeWithSelector(TRANSFER, PAYEE, a1)), P));
        uint256 r2 = _validate(_inDay(_single(token, 0, abi.encodeWithSelector(TRANSFER, PAYEE, a2)), P + 1));
        assert(_tokenTotalSpent() == (r1 == 1 ? 0 : a1) + (r2 == 1 ? 0 : a2));
        assert(_tokenTotalSpent() <= A_TOTAL);
        assert(_tokenTotalSpent() >= _tokenSpent());
    }

    /// The same for a plain native transfer on each of two days.
    function check_total_native_twoPeriods(uint256 v1, uint256 v2) public {
        _installTotals(address(0));
        uint256 r1 = _validate(_inDay(_single(PAYEE, v1, ""), P));
        uint256 r2 = _validate(_inDay(_single(PAYEE, v2, ""), P + 1));
        assert(_nativeTotalSpent() == (r1 == 1 ? 0 : v1) + (r2 == 1 ? 0 : v2));
        assert(_nativeTotalSpent() <= TOTAL);
        assert(_nativeTotalSpent() >= _nativeSpent());
    }

    /// A predecessor answering a symbolic count of its token total: the
    /// install starts the total from it cut to the total, and a transfer of a
    /// symbolic amount is accepted only within the cap and what the carried
    /// count left of the total, and booked on top of it; refused, it books
    /// nothing.
    function check_total_carried_token(uint128 carried, uint256 amount) public {
        AnsweringTotals answering = new AnsweringTotals();
        answering.set(0, carried);
        _installTotals(address(answering));
        uint256 start = carried < A_TOTAL ? carried : A_TOTAL;
        assert(_tokenTotalSpent() == start);
        uint256 r = _validate(_inDay(_single(token, 0, abi.encodeWithSelector(TRANSFER, PAYEE, amount)), P));
        if (r == 1) {
            assert(_tokenTotalSpent() == start);
        } else {
            assert(amount <= A_MAX);
            assert(_tokenTotalSpent() == start + amount);
            assert(_tokenTotalSpent() <= A_TOTAL);
        }
    }

    /// The same for a symbolic count of the native total and a plain native transfer.
    function check_total_carried_native(uint128 carried, uint256 value) public {
        AnsweringTotals answering = new AnsweringTotals();
        answering.set(carried, 0);
        _installTotals(address(answering));
        uint256 start = carried < TOTAL ? carried : TOTAL;
        assert(_nativeTotalSpent() == start);
        uint256 r = _validate(_inDay(_single(PAYEE, value, ""), P));
        if (r == 1) {
            assert(_nativeTotalSpent() == start);
        } else {
            assert(value <= MAX_VALUE);
            assert(_nativeTotalSpent() == start + value);
            assert(_nativeTotalSpent() <= TOTAL);
        }
    }

    // --- gas, charged to the native budget (#663) ---

    /// A plain native transfer of a symbolic value at a symbolic price per
    /// gas, with the three gas limits fixed and no paymaster named: the
    /// account pays its gas out of its own deposit, so the most the operation
    /// can cost, the limits at the price, is charged to the native budget
    /// beside the value. Accepted, the count is exactly value and gas, within
    /// the budget, and the cap per operation holds the value alone; refused,
    /// nothing is booked; a sum that wraps is a refusal (the policy reverts).
    /// The limits are fixed, not symbolic: the product's overflow check
    /// divides by its first factor, the sum of the limits, and with that sum
    /// symbolic the solver does not finish (docs/FUZZING.md). Each limit is
    /// not 0 and no two are equal, so a term left out of the sum shows, and
    /// so does one half of `accountGasLimits` read for the other. A refusal
    /// has one of two reasons, the cap on the value or the budget on value
    /// and gas: so the cap holds the value alone, and nothing else refuses.
    function check_nativeTransfer_gasCharged(uint256 value, uint128 maxFeePerGas) public {
        uint256 r = _validate(
            _priced(_single(PAYEE, value, ""), VERIFICATION_GAS, CALL_GAS, PRE_VERIFICATION_GAS, maxFeePerGas)
        );
        // the product is under 2^146 and the sum is reached only with value <= MAX_VALUE: nothing wraps here
        uint256 gas = (uint256(VERIFICATION_GAS) + CALL_GAS + PRE_VERIFICATION_GAS) * maxFeePerGas;
        if (r == 1) {
            assert(_nativeSpent() == 0);
            assert(value > MAX_VALUE || value + gas > BUDGET);
        } else {
            assert(value <= MAX_VALUE);
            assert(_nativeSpent() == value + gas);
            assert(_nativeSpent() <= BUDGET);
        }
    }

    // --- a budget per day (#663): every count is of the day the operation names ---

    /// Two plain native transfers on the same day: the count is exactly the
    /// sum of the accepted ones and never passes the budget, as without a
    /// period.
    function check_period_native_sameDay(uint256 v1, uint256 v2) public {
        _installPeriodic();
        uint256 r1 = _validate(_inDay(_single(PAYEE, v1, ""), P));
        uint256 r2 = _validate(_inDay(_single(PAYEE, v2, ""), P));
        assert(_nativeSpent() == (r1 == 1 ? 0 : v1) + (r2 == 1 ? 0 : v2));
        assert(_nativeSpent() <= BUDGET);
    }

    /// A plain native transfer on one day and one on the next: the next day
    /// starts the budget afresh, so the second transfer is refused only past
    /// the cap, whatever the first day spent, and the count is then its value
    /// alone; refused, it leaves the first day's count as it was.
    function check_period_native_nextDay(uint256 v1, uint256 v2) public {
        _installPeriodic();
        uint256 r1 = _validate(_inDay(_single(PAYEE, v1, ""), P));
        uint256 r2 = _validate(_inDay(_single(PAYEE, v2, ""), P + 1));
        if (r2 == 1) {
            assert(v2 > MAX_VALUE);
            assert(_nativeSpent() == (r1 == 1 ? 0 : v1));
        } else {
            assert(_nativeSpent() == v2);
            assert(_nativeSpent() <= BUDGET);
        }
    }

    /// A plain native transfer on one day and one on the day before: once a
    /// day is seen, an earlier one is refused, whatever its value, and the
    /// count stays the later day's.
    function check_period_native_noEarlierDay(uint256 v1, uint256 v2) public {
        _installPeriodic();
        uint256 r1 = _validate(_inDay(_single(PAYEE, v1, ""), P + 1));
        uint256 r2 = _validate(_inDay(_single(PAYEE, v2, ""), P));
        if (r1 != 1) assert(r2 == 1);
        assert(_nativeSpent() == (r1 != 1 ? v1 : (r2 == 1 ? 0 : v2)));
    }

    /// Two token transfers on the same day: the token's count is exactly the
    /// sum of the accepted ones and never passes its budget, as without a
    /// period.
    function check_period_token_sameDay(uint256 a1, uint256 a2) public {
        _installPeriodic();
        uint256 r1 = _validate(_inDay(_single(token, 0, abi.encodeWithSelector(TRANSFER, PAYEE, a1)), P));
        uint256 r2 = _validate(_inDay(_single(token, 0, abi.encodeWithSelector(TRANSFER, PAYEE, a2)), P));
        assert(_tokenSpent() == (r1 == 1 ? 0 : a1) + (r2 == 1 ? 0 : a2));
        assert(_tokenSpent() <= A_BUDGET);
    }

    /// A token transfer on one day and one on the next: the token's count
    /// starts afresh with the day, so the second transfer is refused only
    /// past the cap, whatever the first day spent, and the count is then its
    /// amount alone; refused, it leaves the first day's count as it was.
    function check_period_token_nextDay(uint256 a1, uint256 a2) public {
        _installPeriodic();
        uint256 r1 = _validate(_inDay(_single(token, 0, abi.encodeWithSelector(TRANSFER, PAYEE, a1)), P));
        uint256 r2 = _validate(_inDay(_single(token, 0, abi.encodeWithSelector(TRANSFER, PAYEE, a2)), P + 1));
        if (r2 == 1) {
            assert(a2 > A_MAX);
            assert(_tokenSpent() == (r1 == 1 ? 0 : a1));
        } else {
            assert(_tokenSpent() == a2);
            assert(_tokenSpent() <= A_BUDGET);
        }
    }
}
