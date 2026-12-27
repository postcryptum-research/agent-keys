// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {AgentPolicy} from "../src/AgentPolicy.sol";
import {PolicySlots, deployPolicy} from "./PolicyParts.sol";
import {IAgentPolicy} from "../src/policy/IAgentPolicy.sol";
import {ShapedMandate} from "./ShapedMandate.sol";
import {SafeNonceAssert} from "../src/SafeNonceAssert.sol";
import {Kernel} from "kernel/src/Kernel.sol";
import {PackedUserOperation} from "kernel/src/interfaces/PackedUserOperation.sol";
import {ExecLib} from "kernel/src/utils/ExecLib.sol";
import {ExecMode} from "kernel/src/types/Types.sol";
import {Execution} from "kernel/src/types/Structs.sol";
import {Safe} from "safe-smart-account/Safe.sol";
import {SafeProxyFactory} from "safe-smart-account/proxies/SafeProxyFactory.sol";
import {MultiSend} from "safe-smart-account/libraries/MultiSend.sol";
import {Vm} from "forge-std/Vm.sol";
import {deployed} from "./Deployed.sol";

/// Faithfulness inside a Safe (#663, item A), proven with Halmos (under
/// Kontrol's gas model the Safe's own gas check, GS010, stops every Safe
/// transaction before its inner call; docs/FUZZING.md): an accepted Safe
/// transaction, executed through
/// the account as Kernel v3.3 executes it and through the Safe's own code
/// (`lib/safe-smart-account`, a 1-of-1 Safe the account owns), delivers to
/// the payee exactly what the policy booked, or fails as a whole and delivers
/// nothing.
///
/// What #190 taught is the rule under proof. A Safe does not revert when its
/// inner call fails if the transaction names a `safeTxGas` (or a `gasPrice`):
/// `require(success || safeTxGas != 0 || gasPrice != 0)` in
/// `Safe.execTransaction`. The policy judges the inner call at validation
/// and books it; were the Safe to swallow its failure, the policy would have
/// booked a call that was not made, and the account's batch, the nonce
/// assertion and the Safe's nonce would all read as if it had been. So the
/// judge (`SafeShapes`) holds the three gas words to 0, and with them at 0
/// the Safe fails with its inner call, and Kernel's batch with the Safe. The
/// three words (`safeTxGas`, `baseGas`, `gasPrice`) are symbolic in every
/// proof here: whatever the agent puts there, either the operation is
/// refused or the Safe's success is the inner call's. Of the two words the
/// Safe's line names, each has its break below; `baseGas` has none that a
/// proof here could fail, since at a `gasPrice` of 0 the Safe never reads it
/// (`handlePayment` runs only `if (gasPrice > 0)`), and `AgentPermission.t.sol`
/// holds its refusal by a test.
///
/// - `check_safe_faithful_value`: a Safe transaction sending a symbolic
///   value to the payee;
/// - `check_safe_faithful_token`: one calling the token's `transfer` of a
///   symbolic amount to the payee, the Safe's inner call judged as the
///   account's own would be;
/// - `check_safe_faithful_multiSend`: one delegatecalling `MultiSend` with
///   two legs of symbolic values to the payee.
///
/// Each: refused, stop (the counts are `BudgetProof.t.sol`'s business).
/// Accepted and executed (the account's batch succeeded): the payee holds
/// exactly the count the policy booked, the Safe lost exactly that count and
/// no more (a `gasPrice` would pay a refund out of the Safe to a receiver the
/// agent picks), and the Safe's nonce moved once. Accepted and failed:
/// nothing reached the payee, nothing left the Safe, the nonce did not move,
/// and the charge stays, which is the budget's safe side. Why the Safe
/// failed is not stated: under a prover the gas is symbolic, and the Safe's
/// own `require(gasleft() >= ...)` (GS010) can fail at any amount.
/// `SafeFaithfulSamples.t.sol` holds the reason on concrete values: within
/// what the Safe holds the transaction executes, one wei over it fails. That
/// an accepted transaction executes at all, so that the first outcome is
/// reached and the proofs are about it, `SafeFaithfulWitness.t.sol` holds:
/// each of its statements says none does, and must fail.
///
/// SCOPE. One Safe transaction per operation, one or two legs, the shapes
/// fixed with symbolic amounts and the three gas words symbolic; the real Safe and
/// MultiSend at the revision `lib/safe-smart-account` pins, behind a proxy
/// of its factory, the account its one owner. The signature is the
/// pre-validated one the account gives (v = 1, r = the owner), which the
/// Safe accepts from its owner as msg.sender. The gas token and the refund
/// receiver are 0 in every operation (with the refund receiver 0 a refund
/// would go to `tx.origin`; the judge holds both words to an address's form,
/// and with `gasPrice` at 0 neither is read). Gas is not charged in these
/// operations (the operation's own gas fields are 0), so that
/// the native count is the value alone. What the Safe holds is less than the
/// cap per operation (`SAFE_FUNDS`, `SAFE_TOKENS`), so that an accepted
/// transfer can fail at execution: the policy cannot read the Safe's balance
/// at validation (ERC-7562).
contract SafeAcct {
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

/// A token that keeps a balance for each holder and refuses a transfer above
/// the sender's: with the Safe holding less than the cap, an accepted
/// transfer can fail at execution.
contract Ledger {
    mapping(address => uint256) public balanceOf;

    function mint(address to, uint256 amount) external {
        balanceOf[to] += amount;
    }

    function transfer(address to, uint256 amount) external returns (bool) {
        uint256 have = balanceOf[msg.sender];
        require(amount <= have, "insufficient balance");
        balanceOf[msg.sender] = have - amount;
        balanceOf[to] += amount;
        return true;
    }
}

contract SafeFaithfulProof {
    Vm internal constant vm = Vm(address(uint160(uint256(keccak256("hevm cheat code")))));

    IAgentPolicy internal policy;
    SafeAcct internal acct;
    SafeNonceAssert internal nonceAssert;
    Safe internal safe;
    address internal token;
    address internal multiSend;

    bytes32 internal constant ID = bytes32(bytes4(0x5afe0001));
    address internal constant PAYEE = address(0x1001);
    bytes4 internal constant TRANSFER = 0xa9059cbb;
    bytes4 internal constant SAFE_EXEC = 0x6a761202;
    bytes4 internal constant MULTI_SEND = 0x8d80ff0a;
    uint128 internal constant A_MAX = 100;
    uint128 internal constant A_BUDGET = 150;
    uint128 internal constant MAX_VALUE = 1 ether;
    uint128 internal constant BUDGET = 1.5 ether;
    uint48 internal constant UNTIL = type(uint48).max;
    // What the Safe holds: less than the cap per operation, so that an
    // accepted transfer can fail at execution
    uint256 internal constant SAFE_FUNDS = 0.5 ether;
    uint256 internal constant SAFE_TOKENS = 60;

    function setUp() public {
        nonceAssert = SafeNonceAssert(deployed("SafeNonceAssert"));
        policy = deployPolicy(address(nonceAssert));
        acct = new SafeAcct();
        token = address(new Ledger());
        multiSend = address(new MultiSend());
        // a 1-of-1 Safe the account owns, behind a proxy of the factory, as on a chain
        address[] memory owners = new address[](1);
        owners[0] = address(acct);
        bytes memory setup =
            abi.encodeCall(Safe.setup, (owners, 1, address(0), "", address(0), address(0), 0, payable(address(0))));
        safe = Safe(payable(address(new SafeProxyFactory().createProxyWithNonce(address(new Safe()), setup, 0))));
        vm.deal(address(safe), SAFE_FUNDS);
        Ledger(token).mint(address(safe), SAFE_TOKENS);
        // One mandate: plain native transfers to PAYEE, the token's transfers
        // to PAYEE, the Safe's transactions and MultiSend through it.
        address[] memory targets = new address[](4);
        bytes4[] memory selectors = new bytes4[](4);
        (targets[0], selectors[0]) = (PAYEE, bytes4(0));
        (targets[1], selectors[1]) = (token, TRANSFER);
        (targets[2], selectors[2]) = (address(safe), SAFE_EXEC);
        (targets[3], selectors[3]) = (multiSend, MULTI_SEND);
        AgentPolicy.TokenCap[] memory tokens = new AgentPolicy.TokenCap[](1);
        tokens[0] = AgentPolicy.TokenCap(token, A_MAX, A_BUDGET, bytes32(0));
        address[] memory listed = new address[](1);
        listed[0] = PAYEE;
        AgentPolicy.TokenPayees[] memory payees = new AgentPolicy.TokenPayees[](1);
        payees[0] = AgentPolicy.TokenPayees(token, listed);
        bytes memory mandate = abi.encode(targets, selectors, MAX_VALUE, BUDGET, UNTIL, tokens, uint48(0), payees);
        acct.install(policy, abi.encodePacked(ID, ShapedMandate.shaped(mandate, deployed("SafeShapes"))));
    }

    // --- the proofs ---

    /// A Safe transaction sending `value` to the payee, with any three gas
    /// words: executed, the payee received exactly the native count booked,
    /// the Safe lost exactly that count and its nonce moved once; failed,
    /// nothing reached the payee, nothing left the Safe, the nonce did not
    /// move, and the charge stays.
    function check_safe_faithful_value(uint256 value, uint256 safeTxGas, uint256 baseGas, uint256 gasPrice) public {
        PackedUserOperation memory op = _guardedSafe(PAYEE, value, "", 0, safeTxGas, baseGas, gasPrice);
        if (_validate(op) == 1) return;
        uint256 before = PAYEE.balance;
        uint256 held = address(safe).balance;
        (bool ok,) = address(acct).call(op.callData);
        if (ok) {
            assert(PAYEE.balance - before == _nativeSpent());
            assert(held - address(safe).balance == _nativeSpent());
            assert(safe.nonce() == 1);
        } else {
            assert(PAYEE.balance == before);
            assert(address(safe).balance == held);
            assert(safe.nonce() == 0);
            assert(_nativeSpent() == value);
        }
    }

    /// A Safe transaction calling the token's `transfer` of `amount` to the
    /// payee, the inner call judged as the account's own would be: the same
    /// three outcomes, for the token's count.
    function check_safe_faithful_token(uint256 amount, uint256 safeTxGas, uint256 baseGas, uint256 gasPrice) public {
        PackedUserOperation memory op =
            _guardedSafe(token, 0, abi.encodeWithSelector(TRANSFER, PAYEE, amount), 0, safeTxGas, baseGas, gasPrice);
        if (_validate(op) == 1) return;
        uint256 held = address(safe).balance;
        (bool ok,) = address(acct).call(op.callData);
        if (ok) {
            assert(Ledger(token).balanceOf(PAYEE) == _tokenSpent());
            assert(SAFE_TOKENS - Ledger(token).balanceOf(address(safe)) == _tokenSpent());
            assert(safe.nonce() == 1);
        } else {
            assert(Ledger(token).balanceOf(PAYEE) == 0);
            assert(Ledger(token).balanceOf(address(safe)) == SAFE_TOKENS);
            assert(safe.nonce() == 0);
            assert(_tokenSpent() == amount);
        }
        // native value is not in this transaction: none left the Safe either way
        assert(address(safe).balance == held);
    }

    /// A Safe delegatecalling MultiSend with two legs of `v1` and `v2` to the
    /// payee: executed, the payee received exactly their booked sum; failed
    /// (MultiSend reverts all its legs with the one that fails), nothing
    /// reached the payee and the sum stays booked.
    function check_safe_faithful_multiSend(uint256 v1, uint256 v2, uint256 safeTxGas, uint256 baseGas, uint256 gasPrice)
        public
    {
        bytes memory txs = abi.encodePacked(uint8(0), PAYEE, v1, uint256(0), uint8(0), PAYEE, v2, uint256(0));
        PackedUserOperation memory op =
            _guardedSafe(multiSend, 0, abi.encodeWithSelector(MULTI_SEND, txs), 1, safeTxGas, baseGas, gasPrice);
        if (_validate(op) == 1) return;
        uint256 before = PAYEE.balance;
        uint256 held = address(safe).balance;
        (bool ok,) = address(acct).call(op.callData);
        if (ok) {
            assert(PAYEE.balance - before == _nativeSpent());
            assert(held - address(safe).balance == _nativeSpent());
            assert(safe.nonce() == 1);
        } else {
            assert(PAYEE.balance == before);
            assert(address(safe).balance == held);
            assert(safe.nonce() == 0);
            // accepted, so the policy's sum did not wrap: nothing wraps here
            assert(_nativeSpent() == v1 + v2);
        }
    }

    // --- building the operation: a fixed shape, symbolic leaves only ---

    /// The account's nonce-guarded Safe transaction, as the policy admits
    /// one: a batch of the nonce assertion and `execTransaction`, the latter
    /// with the pre-validated signature (v = 1, r = the owner), the three gas
    /// words given, no gas token and no refund receiver. The operation's own
    /// gas fields are 0: the native count is value alone.
    function _guardedSafe(
        address to,
        uint256 value,
        bytes memory inner,
        uint256 operation,
        uint256 safeTxGas,
        uint256 baseGas,
        uint256 gasPrice
    ) internal view returns (PackedUserOperation memory op) {
        Execution[] memory legs = new Execution[](2);
        legs[0] = Execution(
            address(nonceAssert), 0, abi.encodeWithSelector(SafeNonceAssert.check.selector, address(safe), uint256(0))
        );
        bytes memory signature = abi.encodePacked(uint256(uint160(address(acct))), uint256(0), uint8(1));
        legs[1] = Execution(
            address(safe),
            0,
            abi.encodeWithSelector(
                SAFE_EXEC, to, value, inner, operation, safeTxGas, baseGas, gasPrice, address(0), address(0), signature
            )
        );
        // CALLTYPE_BATCH (0x01) in the mode's first byte, default exec type
        op.callData = abi.encodeWithSelector(
            Kernel.execute.selector, ExecMode.wrap(bytes32(uint256(1) << 248)), ExecLib.encodeBatch(legs)
        );
    }

    /// One validation as the EntryPoint (v0.7) runs it: a refusal reverts the
    /// whole `handleOps`, and so does a validation that reverts. Returns 1
    /// for refused.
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
}
