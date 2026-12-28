// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {Test} from "forge-std/Test.sol";

import {AgentPolicy} from "../src/AgentPolicy.sol";
import {deployPolicy} from "./PolicyParts.sol";
import {IAgentPolicy} from "../src/policy/IAgentPolicy.sol";
import {IShapeJudge, SHAPE_BATCH, SHAPE_WALLET} from "../src/judges/IShapeJudge.sol";
import {SafeShapes} from "../src/judges/SafeShapes.sol";
import {SafeNonceAssert} from "../src/SafeNonceAssert.sol";
import {FuzzAccount} from "./PolicyFuzz.t.sol";

import {Kernel} from "kernel/src/Kernel.sol";
import {PackedUserOperation} from "kernel/src/interfaces/PackedUserOperation.sol";
import {Execution} from "kernel/src/types/Structs.sol";
import {CallType, ExecMode} from "kernel/src/types/Types.sol";
import {CALLTYPE_BATCH} from "kernel/src/types/Constants.sol";
import {ExecLib} from "kernel/src/utils/ExecLib.sol";

import {Safe} from "safe-smart-account/Safe.sol";
import {Enum} from "safe-smart-account/common/Enum.sol";
import {MultiSendCallOnly} from "safe-smart-account/libraries/MultiSendCallOnly.sol";
import {deployed} from "./Deployed.sol";

// `batch(bytes)`: a batcher's selector other than `multiSend`, packed as
// `multiSend` packs its legs.
bytes4 constant OTHER_BATCH = bytes4(keccak256("batch(bytes)"));

/// A judge that reads a Safe transaction as `SafeShapes` does and gives the
/// batch role to a selector other than `multiSend` (#285, item 2). With
/// `delegateLegs`, it reads `multiSend` instead and marks every leg a
/// DELEGATECALL: an answer `SafeShapes` never gives.
contract OddJudge is IShapeJudge {
    SafeShapes internal immutable honest = SafeShapes(deployed("SafeShapes"));
    bool internal immutable delegateLegs;

    constructor(bool delegateLegs_) {
        delegateLegs = delegateLegs_;
    }

    function shapes() external view returns (bytes4[] memory selectors, uint8[] memory roles) {
        selectors = new bytes4[](2);
        roles = new uint8[](2);
        (selectors[0], roles[0]) = (Safe.execTransaction.selector, SHAPE_WALLET);
        (selectors[1], roles[1]) = (delegateLegs ? MultiSendCallOnly.multiSend.selector : OTHER_BATCH, SHAPE_BATCH);
    }

    function read(bytes4 selector, bytes calldata data) external view returns (bool ok, Inner[] memory calls) {
        if (selector == Safe.execTransaction.selector) return honest.read(selector, data);
        // the legs packed as multiSend packs them, whatever the selector
        (ok, calls) = honest.readMultiSend(data);
        if (delegateLegs) {
            for (uint256 i; i < calls.length; i++) {
                calls[i].delegate = true;
            }
        }
    }
}

/// The account of `PolicyFuzz` (it installs and validates, and reverts on a
/// refusal as Kernel does) that also answers as a shape judge, honestly.
contract JudgingAccount is FuzzAccount, IShapeJudge {
    SafeShapes internal immutable honest = SafeShapes(deployed("SafeShapes"));

    function shapes() external view returns (bytes4[] memory, uint8[] memory) {
        return honest.shapes();
    }

    function read(bytes4 selector, bytes calldata data) external view returns (bool, Inner[] memory) {
        return honest.read(selector, data);
    }
}

/// Four rules of the divided policy that no test held (#285, item 2), held
/// here where a rule needs it with a judge that answers what `SafeShapes`
/// never does, and with the account itself pinned as a judge. The
/// policy is driven at its own interface, as in `PolicyFuzz`: the account
/// installs the mandate and asks for each operation's validation, and a
/// refusal reverts. Each test was run with its rule removed from the
/// source, alone, and failed (the pull request records the runs).
contract JudgeRulesTest is Test {
    address internal constant SAFE = address(0x5AFE);
    address internal constant BATCHER = address(0xBA7C);
    address internal constant MULTISEND = address(0x5E4D);
    address internal constant COUNTER = address(0xC0);
    bytes4 internal constant INCREMENT = 0xd09de08a;
    uint48 internal constant UNTIL = 30 days;

    IAgentPolicy internal policy;
    SafeNonceAssert internal nonceAssert;
    JudgingAccount internal account;

    function setUp() public {
        nonceAssert = SafeNonceAssert(deployed("SafeNonceAssert"));
        policy = deployPolicy(address(nonceAssert));
        account = new JudgingAccount();
    }

    // --- helpers ---

    /// The twelve-word form: `targets` and `selectors`, native limits of
    /// 1 ether, no token, `judge` pinned at its present code.
    function _mandate(bytes32 id, address[] memory targets, bytes4[] memory selectors, address judge)
        internal
        view
        returns (bytes memory)
    {
        AgentPolicy.ShapeJudge[] memory shapes = new AgentPolicy.ShapeJudge[](1);
        shapes[0] = AgentPolicy.ShapeJudge(judge, judge.codehash);
        return abi.encodePacked(
            id,
            abi.encode(
                targets,
                selectors,
                uint128(1 ether),
                uint128(1 ether),
                UNTIL,
                new AgentPolicy.TokenCap[](0),
                uint48(0),
                new AgentPolicy.TokenPayees[](0),
                uint32(0),
                new AgentPolicy.Venue[](0),
                new AgentPolicy.IdCap[](0),
                shapes
            )
        );
    }

    /// A Safe transaction, `batchSelector` on its batcher, and a counter's
    /// `increment`, read by `judge`.
    function _install(bytes32 id, address batcher, bytes4 batchSelector, address judge) internal {
        address[] memory targets = new address[](3);
        bytes4[] memory selectors = new bytes4[](3);
        (targets[0], selectors[0]) = (SAFE, Safe.execTransaction.selector);
        (targets[1], selectors[1]) = (batcher, batchSelector);
        (targets[2], selectors[2]) = (COUNTER, INCREMENT);
        account.install(policy, _mandate(id, targets, selectors, judge));
    }

    function _op(bytes memory callData) internal view returns (PackedUserOperation memory op) {
        // no gas fees: nothing but what the calls move is charged
        op.sender = address(account);
        op.callData = callData;
    }

    function _single(address target, uint256 value, bytes memory data) internal pure returns (bytes memory) {
        return abi.encodeWithSelector(Kernel.execute.selector, ExecMode.wrap(bytes32(0)), ExecLib.encodeSingle(target, value, data));
    }

    function _batch(Execution[] memory calls) internal pure returns (bytes memory) {
        return abi.encodeWithSelector(
            Kernel.execute.selector, ExecMode.wrap(bytes32(CallType.unwrap(CALLTYPE_BATCH))), ExecLib.encodeBatch(calls)
        );
    }

    /// The account's batch `[check(guarded, 0), next]`.
    function _guarded(address guarded, address target, bytes memory data) internal view returns (bytes memory) {
        Execution[] memory calls = new Execution[](2);
        calls[0] = Execution(address(nonceAssert), 0, abi.encodeCall(SafeNonceAssert.check, (guarded, 0)));
        calls[1] = Execution(target, 0, data);
        return _batch(calls);
    }

    /// `execTransaction` with a pre-validated signature and no refund.
    function _safeExec(address to, bytes memory data, Enum.Operation operation) internal view returns (bytes memory) {
        bytes memory sig = abi.encodePacked(uint256(uint160(address(account))), uint256(0), uint8(1));
        return abi.encodeCall(Safe.execTransaction, (to, 0, data, operation, 0, 0, 0, address(0), payable(address(0)), sig));
    }

    /// One CALL leg to the counter's `increment`, packed as `multiSend` packs it.
    function _incrementLeg() internal pure returns (bytes memory) {
        bytes memory inc = abi.encodeWithSelector(INCREMENT);
        return abi.encodePacked(uint8(0), COUNTER, uint256(0), inc.length, inc);
    }

    function _accepts(bytes32 id, bytes memory callData) internal returns (bool) {
        try account.validate(policy, id, _op(callData)) {
            return true;
        } catch {
            return false;
        }
    }

    // --- the rules ---

    /// `_judge`: a call whose entry has the batch role is refused unless a
    /// wallet DELEGATECALLs it. For `multiSend` the check after it refuses
    /// the same calls; for a judge's batch on another selector this rule is
    /// the only guard. Called by the account, or by the Safe as a CALL, the
    /// batcher would run the legs as itself, judged as nothing.
    function test_judgeRule_aBatchOnAnotherSelectorIsReachedByDelegatecallOnly() public {
        bytes32 id = bytes32(bytes4(0x6f646431)); // "odd1"
        _install(id, BATCHER, OTHER_BATCH, address(new OddJudge(false)));
        bytes memory batchCall = abi.encodeWithSelector(OTHER_BATCH, _incrementLeg());
        // the control: the Safe DELEGATECALLs it, and its leg is judged
        assertTrue(
            _accepts(id, _guarded(SAFE, SAFE, _safeExec(BATCHER, batchCall, Enum.Operation.DelegateCall))),
            "delegatecalled by the Safe"
        );
        // the account calls it, or the Safe CALLs it: refused
        assertFalse(_accepts(id, _single(BATCHER, 0, batchCall)), "called by the account");
        assertFalse(
            _accepts(id, _guarded(SAFE, SAFE, _safeExec(BATCHER, batchCall, Enum.Operation.Call))), "called by the Safe"
        );
    }

    /// `_judgeBatch`: every leg of a batch is a CALL. A judge that says the
    /// batcher DELEGATECALLs a leg is refused, though the leg itself is on
    /// the allow-list; the same batch read by `SafeShapes` passes.
    function test_judgeRule_aBatchLegADelegatecallIsRefused() public {
        bytes32 honestId = bytes32(bytes4(0x686f6e31)); // "hon1"
        bytes32 oddId = bytes32(bytes4(0x6f646432)); // "odd2"
        _install(honestId, MULTISEND, MultiSendCallOnly.multiSend.selector, deployed("SafeShapes"));
        _install(oddId, MULTISEND, MultiSendCallOnly.multiSend.selector, address(new OddJudge(true)));
        bytes memory callData = _guarded(
            SAFE,
            SAFE,
            _safeExec(MULTISEND, abi.encodeCall(MultiSendCallOnly.multiSend, (_incrementLeg())), Enum.Operation.DelegateCall)
        );
        assertTrue(_accepts(honestId, callData), "its legs CALLs, as SafeShapes reads them");
        assertFalse(_accepts(oddId, callData), "a leg the judge calls a DELEGATECALL");
    }

    /// `_judgeGuarded`: the leg after a nonce assertion is a wallet
    /// transaction, of the target the assertion names. A plain call there is
    /// refused, and so is a call the judge gives the batch role (that one
    /// is held by the batch rule above as well).
    function test_judgeRule_theLegAfterAnAssertionIsAWalletTransaction() public {
        bytes32 id = bytes32(bytes4(0x6f646433)); // "odd3"
        _install(id, BATCHER, OTHER_BATCH, address(new OddJudge(false)));
        bytes memory inc = abi.encodeWithSelector(INCREMENT);
        // the controls: the call alone, and inside the Safe transaction after its assertion
        assertTrue(_accepts(id, _single(COUNTER, 0, inc)), "the plain call alone");
        assertTrue(_accepts(id, _guarded(SAFE, SAFE, _safeExec(COUNTER, inc, Enum.Operation.Call))), "in the Safe");
        // after an assertion that names its own target: refused
        assertFalse(_accepts(id, _guarded(COUNTER, COUNTER, inc)), "a plain call after the assertion");
        bytes memory batchCall = abi.encodeWithSelector(OTHER_BATCH, _incrementLeg());
        assertFalse(_accepts(id, _guarded(BATCHER, BATCHER, batchCall)), "a batch after the assertion");
    }

    /// `PolicyInstall`: a judge that is the account itself is refused at
    /// install, though its code is as pinned. The account here answers
    /// `shapes()` and `read()` as `SafeShapes` does, so its identity is the
    /// only fault.
    function test_judgeRule_aJudgeIsNotTheAccount() public {
        _refusedAsJudge(address(account));
    }

    /// `PolicyInstall`: a judge that is the policy is refused at install. The
    /// policy answers no `shapes()`, so without the rule the install still
    /// reverts, but not with `InvalidConfig`: the rule is held by its error.
    function test_judgeRule_aJudgeIsNotThePolicy() public {
        _refusedAsJudge(address(policy));
    }

    /// A Safe transaction's mandate with `judge` pinned is refused; the same
    /// mandate with `SafeShapes` installs.
    function _refusedAsJudge(address judge) internal {
        address[] memory targets = new address[](1);
        bytes4[] memory selectors = new bytes4[](1);
        (targets[0], selectors[0]) = (SAFE, Safe.execTransaction.selector);
        bytes32 id = bytes32(bytes4(0x6f646434)); // "odd4"
        vm.expectRevert(AgentPolicy.InvalidConfig.selector);
        account.install(policy, _mandate(id, targets, selectors, judge));
        account.install(policy, _mandate(id, targets, selectors, deployed("SafeShapes")));
        assertTrue(policy.isAllowed(address(account), id, SAFE, Safe.execTransaction.selector));
    }
}
