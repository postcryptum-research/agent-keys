// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {Test} from "forge-std/Test.sol";

import {AgentPolicy} from "../src/AgentPolicy.sol";
import {deployPolicy} from "./PolicyParts.sol";
import {IAgentPolicy} from "../src/policy/IAgentPolicy.sol";
import {PayeesFor} from "./PayeesFor.sol";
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

/// The face token as validation and `x402Reclaim` see it: a token of six
/// decimals, as Arc's USDC, that says whether an authorization's nonce is
/// used. Validation never calls it.
contract SixDecimalFace {
    uint8 public constant decimals = 6;
    mapping(address => mapping(bytes32 => bool)) public authorizationState;
}

/// The native token's ERC-20 face (#251, #261) on every path a face
/// movement can take (#285, item 3): what its limit charges in an
/// operation counts against the native cap per operation and the native
/// budget, once. Each test books an operation exactly at the native cap,
/// holds the amounts booked to both budgets, and has one unit of the face
/// more refused. The policy is driven at its own interface, as in
/// `PolicyFuzz`: a refusal reverts, as under Kernel, and gas is not charged
/// (no gas fees), so the native budget counts the calls only.
contract NativeFaceCoverageTest is Test {
    bytes32 internal constant ID = bytes32(bytes4(0x66616332)); // "fac2"
    address internal constant SAFE = address(0x5AFE);
    address internal constant MULTISEND = address(0x5E4D);
    address internal constant COUNTER = address(0xC0);
    address internal constant PAYEE = address(0x1001);
    address internal constant SPENDER = address(0x1002);
    uint48 internal constant UNTIL = 30 days;
    uint48 internal constant VALID_BEFORE = 1 days;

    /// The native limits: 0.1 per operation, 0.25 in all
    uint128 internal constant MAX_VALUE = 0.1 ether;
    uint128 internal constant BUDGET = 0.25 ether;
    /// The face's own limit: 1,000 tokens per operation, 2,000 in all, at six decimals
    uint128 internal constant FACE_MAX = 1000e6;
    uint128 internal constant FACE_BUDGET = 2000e6;
    bytes32 internal constant FACE_DOMAIN = keccak256("the face's EIP-712 domain");
    /// One unit of a six-decimal face in native units
    uint256 internal constant SCALE = 1e12;

    IAgentPolicy internal policy;
    SafeNonceAssert internal nonceAssert;
    FuzzAccount internal account;
    SixDecimalFace internal face;

    function setUp() public {
        nonceAssert = SafeNonceAssert(deployed("SafeNonceAssert"));
        policy = deployPolicy(address(nonceAssert));
        account = new FuzzAccount();
        face = new SixDecimalFace();
    }

    // --- the mandate ---

    /// The fourteen-word form's parameters, as one struct: `abi.encode` of it
    /// is an offset word and then the parameters' own encoding.
    struct FaceMandate {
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

    /// Value to the counter; the face's `transfer` and `approve`; x402; a
    /// Safe transaction and its `multiSend`, read by `SafeShapes`. The face
    /// named with `decimals`, the owner's word.
    function _install(uint8 decimals) internal {
        FaceMandate memory f;
        f.targets = new address[](6);
        f.selectors = new bytes4[](6);
        (f.targets[0], f.selectors[0]) = (COUNTER, bytes4(0));
        (f.targets[1], f.selectors[1]) = (address(face), bytes4(0xa9059cbb)); // transfer
        (f.targets[2], f.selectors[2]) = (address(face), bytes4(0x095ea7b3)); // approve
        (f.targets[3], f.selectors[3]) = (address(policy), AgentPolicy.x402Authorize.selector);
        (f.targets[4], f.selectors[4]) = (SAFE, Safe.execTransaction.selector);
        (f.targets[5], f.selectors[5]) = (MULTISEND, MultiSendCallOnly.multiSend.selector);
        (f.maxValuePerOp, f.budget, f.validUntil) = (MAX_VALUE, BUDGET, UNTIL);
        f.tokens = new AgentPolicy.TokenCap[](1);
        f.tokens[0] = AgentPolicy.TokenCap(address(face), FACE_MAX, FACE_BUDGET, FACE_DOMAIN);
        address judge = deployed("SafeShapes");
        f.shapes = new AgentPolicy.ShapeJudge[](1);
        f.shapes[0] = AgentPolicy.ShapeJudge(judge, judge.codehash);
        f.face = AgentPolicy.NativeFace(address(face), decimals);
        // the face is transferred and pays x402: a payee list (#514), the payee and the spender
        address[] memory payees = new address[](2);
        (payees[0], payees[1]) = (PAYEE, SPENDER);
        f.payees = PayeesFor.reachedBy(f.targets, f.selectors, f.tokens, payees);
        bytes memory params = abi.encode(f);
        // drop the struct's own offset word
        assembly ("memory-safe") {
            let len := sub(mload(params), 32)
            params := add(params, 32)
            mstore(params, len)
        }
        account.install(policy, abi.encodePacked(ID, params));
    }

    // --- operations ---

    function _op(bytes memory callData) internal view returns (PackedUserOperation memory op) {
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

    function _transfer(uint256 amount) internal pure returns (bytes memory) {
        return abi.encodeWithSelector(bytes4(0xa9059cbb), PAYEE, amount);
    }

    function _approve(uint256 amount) internal pure returns (bytes memory) {
        return abi.encodeWithSelector(bytes4(0x095ea7b3), SPENDER, amount);
    }

    function _x402(uint256 amount, bytes32 nonce) internal view returns (bytes memory) {
        return _single(
            address(policy),
            0,
            abi.encodeCall(AgentPolicy.x402Authorize, (address(face), address(account), PAYEE, amount, 0, VALID_BEFORE, nonce))
        );
    }

    /// The account's batch `[check(SAFE, 0), SAFE.execTransaction(...)]`,
    /// sending `value` with the Safe transaction.
    function _viaSafe(uint256 value, address to, bytes memory data, Enum.Operation operation)
        internal
        view
        returns (bytes memory)
    {
        bytes memory sig = abi.encodePacked(uint256(uint160(address(account))), uint256(0), uint8(1));
        Execution[] memory calls = new Execution[](2);
        calls[0] = Execution(address(nonceAssert), 0, abi.encodeCall(SafeNonceAssert.check, (SAFE, 0)));
        calls[1] = Execution(
            SAFE,
            value,
            abi.encodeCall(Safe.execTransaction, (to, 0, data, operation, 0, 0, 0, address(0), payable(address(0)), sig))
        );
        return _batch(calls);
    }

    function _leg(address to, uint256 value, bytes memory data) internal pure returns (bytes memory) {
        return abi.encodePacked(uint8(0), to, value, data.length, data);
    }

    // --- verdicts and what is booked ---

    function _accepted(bytes memory callData) internal {
        account.validate(policy, ID, _op(callData));
    }

    function _refused(bytes memory callData) internal {
        vm.expectRevert(FuzzAccount.Refused.selector);
        account.validate(policy, ID, _op(callData));
    }

    /// What the native budget and the face's budget have been charged.
    function _booked(uint256 native, uint256 faceUnits) internal view {
        (,,,, uint128 spent,) = policy.configs(address(account), ID);
        assertEq(spent, native, "the native budget");
        assertEq(policy.tokenLimit(address(account), ID, address(face)).spent, faceUnits, "the face's budget");
    }

    // --- every path, once against one cap ---

    /// Native value and a face transfer in one batch of the account.
    function test_face_valueAndATransferInOneBatch() public {
        _install(6);
        Execution[] memory calls = new Execution[](2);
        calls[0] = Execution(COUNTER, 0.04 ether, "");
        calls[1] = Execution(address(face), 0, _transfer(0.06e6 + 1));
        _refused(_batch(calls));
        calls[1] = Execution(address(face), 0, _transfer(0.06e6));
        _accepted(_batch(calls));
        _booked(0.1 ether, 0.06e6);
    }

    /// Two face transfers in one batch: summed, and counted once.
    function test_face_twoTransfersInOneBatch() public {
        _install(6);
        Execution[] memory calls = new Execution[](2);
        calls[0] = Execution(address(face), 0, _transfer(0.05e6));
        calls[1] = Execution(address(face), 0, _transfer(0.05e6 + 1));
        _refused(_batch(calls));
        calls[1] = Execution(address(face), 0, _transfer(0.05e6));
        _accepted(_batch(calls));
        _booked(0.1 ether, 0.1e6);
    }

    /// A face approval and its withdrawal in the same operation: the grant
    /// counts as a transfer would, the withdrawal adds nothing.
    function test_face_anApprovalAndItsWithdrawal() public {
        _install(6);
        Execution[] memory calls = new Execution[](2);
        calls[0] = Execution(address(face), 0, _approve(0.1e6 + 1));
        calls[1] = Execution(address(face), 0, _approve(0));
        _refused(_batch(calls));
        calls[0] = Execution(address(face), 0, _approve(0.1e6));
        _accepted(_batch(calls));
        _booked(0.1 ether, 0.1e6);
    }

    /// An x402 payment in the face token: its registration is charged.
    function test_face_anX402Payment() public {
        _install(6);
        _refused(_x402(0.1e6 + 1, keccak256("over")));
        _accepted(_x402(0.1e6, keccak256("at the cap")));
        _booked(0.1 ether, 0.1e6);
    }

    /// A Safe's transfer of the face token, the call inside its transaction.
    function test_face_aSafeTransfer() public {
        _install(6);
        _refused(_viaSafe(0, address(face), _transfer(0.1e6 + 1), Enum.Operation.Call));
        _accepted(_viaSafe(0, address(face), _transfer(0.1e6), Enum.Operation.Call));
        _booked(0.1 ether, 0.1e6);
    }

    /// A Safe's `multiSend` with value: what the account sends the Safe, a
    /// leg's value and a leg's face transfer, together.
    function test_face_aSafeBatchWithValue() public {
        _install(6);
        bytes memory txs = bytes.concat(_leg(COUNTER, 0.03 ether, ""), _leg(address(face), 0, _transfer(0.06e6 + 1)));
        _refused(_viaSafe(0.01 ether, MULTISEND, abi.encodeCall(MultiSendCallOnly.multiSend, (txs)), Enum.Operation.DelegateCall));
        txs = bytes.concat(_leg(COUNTER, 0.03 ether, ""), _leg(address(face), 0, _transfer(0.06e6)));
        _accepted(_viaSafe(0.01 ether, MULTISEND, abi.encodeCall(MultiSendCallOnly.multiSend, (txs)), Enum.Operation.DelegateCall));
        _booked(0.1 ether, 0.06e6);
    }

    /// The native budget across operations, with an x402 payment that
    /// expires unused and is reclaimed: the reclaim returns the face's
    /// budget and, in native units, the native budget too (AK8-11 of the
    /// eighth audit, #566; `docs/CONTRACTS.md`, `nativeFace`). A payment
    /// that was never made counts against neither.
    function test_face_theBudgetAcrossOperationsWithAReclaim() public {
        _install(6);
        bytes32 nonce = keccak256("reclaimed");
        _accepted(_x402(0.1e6, nonce));
        _accepted(_single(address(face), 0, _transfer(0.1e6)));
        _booked(0.2 ether, 0.2e6);
        // 0.05 more and one unit would pass the native budget of 0.25
        _refused(_single(address(face), 0, _transfer(0.05e6 + 1)));
        // the payment expires unused and is reclaimed: both budgets get it back
        vm.warp(VALID_BEFORE);
        account.reclaim(policy, ID, address(face), PAYEE, 0.1e6, VALID_BEFORE, nonce);
        _booked(0.1 ether, 0.1e6);
        // the native budget has 0.15 again, and not a unit more
        _accepted(_single(address(face), 0, _transfer(0.1e6)));
        _refused(_single(address(face), 0, _transfer(0.05e6 + 1)));
        _accepted(_single(address(face), 0, _transfer(0.05e6)));
        _booked(0.25 ether, 0.25e6);
        _refused(_single(address(face), 0, _transfer(1)));
    }

    /// The sequence of the finding: a payment registered and reclaimed,
    /// again and again, nothing ever paid. Before the fix the second round
    /// was refused, the native budget of 0.25 holding the first round's 0.1
    /// twice over; now ten rounds leave both budgets as they were.
    function test_face_registeringAndReclaimingUsesNoBudgetUp() public {
        _install(6);
        vm.warp(VALID_BEFORE);
        for (uint256 round; round < 10; round++) {
            bytes32 nonce = bytes32(round + 1);
            _accepted(_x402(0.1e6, nonce));
            _booked(0.1 ether, 0.1e6);
            account.reclaim(policy, ID, address(face), PAYEE, 0.1e6, VALID_BEFORE, nonce);
            _booked(0, 0);
        }
        // the whole native budget is still there: 0.1, 0.1 and 0.05, and not a unit more
        _accepted(_single(COUNTER, 0.1 ether, ""));
        _accepted(_single(address(face), 0, _transfer(0.1e6)));
        _accepted(_single(COUNTER, 0.05 ether, ""));
        _refused(_single(COUNTER, 1, ""));
    }

    /// Payments in the face registered, native value sent and payments
    /// reclaimed, in an order a seed gives: after every step the native
    /// budget holds the value sent and the payments still registered, in
    /// native units, and the face's budget those payments, as a count kept
    /// beside the policy says. A step the count puts past a limit is refused.
    function testFuzz_face_reclaimsReturnWhatTheyCharged(uint256 seed) public {
        _install(6);
        vm.warp(VALID_BEFORE);
        uint256[] memory registered = new uint256[](24);
        uint256 sent;
        uint256 pending;
        for (uint256 step; step < 24; step++) {
            uint256 r = uint256(keccak256(abi.encode(seed, step)));
            uint256 amount = 1 + (r >> 8) % 0.1e6;
            if (r % 3 == 0) {
                // native value, in the face's units for the count
                bytes memory op = _single(COUNTER, amount * SCALE, "");
                if ((sent + pending + amount) * SCALE > BUDGET) {
                    _refused(op);
                } else {
                    _accepted(op);
                    sent += amount;
                }
            } else if (r % 3 == 1) {
                bytes memory op = _x402(amount, bytes32(step + 1));
                if ((sent + pending + amount) * SCALE > BUDGET) {
                    _refused(op);
                } else {
                    _accepted(op);
                    registered[step] = amount;
                    pending += amount;
                }
            } else {
                // an earlier step's payment, if it registered one and it is not reclaimed yet
                uint256 which = (r >> 136) % (step + 1);
                if (registered[which] != 0) {
                    account.reclaim(policy, ID, address(face), PAYEE, registered[which], VALID_BEFORE, bytes32(which + 1));
                    pending -= registered[which];
                    registered[which] = 0;
                }
            }
            _booked((sent + pending) * SCALE, pending);
        }
    }

    /// The gas the account paid for the registering operation was spent,
    /// and a reclaim does not return it: only the payment's own amount.
    function test_face_aReclaimDoesNotReturnTheGas() public {
        _install(6);
        bytes32 nonce = keccak256("with gas");
        PackedUserOperation memory op = _op(_x402(0.1e6, nonce));
        // 100,000 gas at 100 gwei: 0.01 of the native coin, the account's own
        op.accountGasLimits = bytes32(uint256(100_000));
        op.gasFees = bytes32(uint256(100 gwei));
        account.validate(policy, ID, op);
        _booked(0.11 ether, 0.1e6);
        vm.warp(VALID_BEFORE);
        account.reclaim(policy, ID, address(face), PAYEE, 0.1e6, VALID_BEFORE, nonce);
        _booked(0.01 ether, 0);
    }

    /// The face's decimals are the owner's word: install does not ask the
    /// token. A six-decimal token named with 18 counts 10^12 times too little
    /// against the native limits, while the token's own limit still holds.
    /// This records the behaviour as it is; a comparison with `decimals()`
    /// at install is left to the redeploy work (#285).
    function test_face_wrongDecimalsCountAtTheWrongScale() public {
        _install(18);
        (address named, uint8 decimals) = policy.nativeFace(address(account), ID);
        assertEq(named, address(face));
        assertEq(decimals, 18, "the owner's word");
        assertEq(face.decimals(), 6, "the token's");
        // one unit past what the native cap admits at six decimals, counted
        // as one native unit per face unit
        assertGt((0.1e6 + 1) * SCALE, MAX_VALUE, "over the cap at the token's own decimals");
        _accepted(_single(address(face), 0, _transfer(0.1e6 + 1)));
        _booked(0.1e6 + 1, 0.1e6 + 1);
        // the face's own cap per operation, 1,000 tokens, is what refuses
        _refused(_single(address(face), 0, _transfer(FACE_MAX + 1)));
        _accepted(_single(address(face), 0, _transfer(FACE_MAX)));
        _booked(0.1e6 + 1 + FACE_MAX, 0.1e6 + 1 + FACE_MAX);
        // and its budget, 2,000 tokens: what is left of it and one unit
        _refused(_single(address(face), 0, _transfer(FACE_BUDGET - FACE_MAX - 0.1e6)));
    }
}
