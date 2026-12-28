// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {PolicyStorage, TokenLimit, TokenWindow} from "./PolicyStorage.sol";
import {PolicyRules} from "./PolicyRules.sol";

/// @title PolicyLedger - what the policy's validation and its records count, in one place
/// @notice The charges and the operation's notes that `AgentPolicy`'s
/// validation and `PolicyRecords`, which validation runs by DELEGATECALL,
/// both make (issue #251, the third step of the division): the sum of a
/// token moved in this operation, a charge to a token's budget and total in
/// the operation's period, and the transient notes the operation keeps.
/// Internal functions and constants only, inherited by both, so that the
/// two sides keep one definition of every slot and cannot disagree on one.
/// Under DELEGATECALL the storage and the transient storage are the
/// policy's and `msg.sender` is the account, so a charge made in
/// `PolicyRecords` is counted with the operation's transfers and its
/// paymaster's bill, as when the code was the policy's own. Every slot is
/// the account's (`keccak(account ‖ x)`), the form ERC-7562 lets validation
/// touch. No state of its own: the layout is `PolicyStorage`'s.
abstract contract PolicyLedger {
    /// @dev The policy's storage, one namespaced layout (`PolicyStorage`).
    /// @return The layout.
    function _store() internal pure returns (PolicyStorage.Layout storage) {
        return PolicyStorage.store();
    }

    /// @dev Transient slot of the per-account operation counter; laid out as
    /// a mapping keyed by the account (`keccak256(account ‖ slot)`), the
    /// form ERC-7562 lets a module touch during validation.
    uint256 internal constant OPERATION_SEQ = uint256(keccak256("agent-keys.AgentPolicy.operationSeq"));

    /// @dev Starts the per-operation token totals afresh. Transient storage
    /// lives for the whole transaction and a bundle validates many
    /// operations in one, so the totals are keyed by a counter that moves
    /// on with every `checkUserOpPolicy` call for the account.
    function _beginOperation() internal {
        uint256 seqSlot = uint256(keccak256(abi.encode(msg.sender, OPERATION_SEQ)));
        assembly ("memory-safe") {
            tstore(seqSlot, add(tload(seqSlot), 1))
        }
    }

    // Per-operation notes, kept beside the token totals in transient
    // storage, at `keccak256(account ‖ name)`. Not keyed by the operation
    // counter: `_enterPeriod` writes all four afresh at the start of every
    // `checkUserOpPolicy`.
    /// The period the operation is in, plus one; 0 without periods.
    bytes32 internal constant PERIOD_NOW = keccak256("agent-keys.AgentPolicy.periodNow");
    /// The first second after that period; 0 without periods.
    bytes32 internal constant PERIOD_NEXT = keccak256("agent-keys.AgentPolicy.periodNext");
    /// The latest "not before" of the orders it registers; 0 = none.
    bytes32 internal constant NOT_BEFORE = keccak256("agent-keys.AgentPolicy.notBefore");
    /// The earliest `validTo` of the orders it registers, plus one; 0 = none.
    bytes32 internal constant NOT_AFTER = keccak256("agent-keys.AgentPolicy.notAfter");
    /// The hash of the call a decoder judged in the leg before, bound to that
    /// decoder's venue, until the leg after the registration is found to be
    /// that call.
    bytes32 internal constant EXPECTED_CALL = keccak256("agent-keys.AgentPolicy.expectedCall");
    /// What the account last approved of a token to a spender in this
    /// operation, until a call takes it (`VenueCalls.AS_APPROVED`).
    bytes32 internal constant APPROVED = keccak256("agent-keys.AgentPolicy.approved");
    /// Set while a venue's refund is measured (`PolicyRecords.venueReclaim`).
    bytes32 internal constant RECLAIMING = keccak256("agent-keys.AgentPolicy.reclaiming");

    /// @dev Reads one of the operation's notes.
    /// @param what The note's name (`PERIOD_NOW`, ...).
    /// @return value The note; 0 if never written in this transaction.
    function _perOperation(bytes32 what) internal view returns (uint256 value) {
        uint256 slot = uint256(keccak256(abi.encode(msg.sender, what)));
        assembly ("memory-safe") {
            value := tload(slot)
        }
    }

    /// @dev Writes one of the operation's notes.
    /// @param what The note's name.
    /// @param value The note.
    function _setPerOperation(bytes32 what, uint256 value) internal {
        uint256 slot = uint256(keccak256(abi.encode(msg.sender, what)));
        assembly ("memory-safe") {
            tstore(slot, value)
        }
    }

    /// @dev A transient slot of this operation of the account: keyed by the
    /// account and the operation counter (`keccak256(account ‖ x)`), so that
    /// nothing in it carries over to the account's next operation.
    /// @param what The note's name.
    /// @return slot The slot.
    function _thisOperation(bytes32 what) internal view returns (uint256 slot) {
        uint256 seq = _tload(uint256(keccak256(abi.encode(msg.sender, OPERATION_SEQ))));
        slot = uint256(keccak256(abi.encode(msg.sender, keccak256(abi.encode(seq, what)))));
    }

    /// @dev The slot of the operation's last approval of `token` to `spender`
    /// by the account itself.
    /// @param token The token.
    /// @param spender The spender.
    /// @return The slot; it holds the amount, 0 for none.
    function _approved(address token, address spender) internal view returns (uint256) {
        return _thisOperation(keccak256(abi.encode(APPROVED, token, spender)));
    }

    /// @dev Reads a transient slot.
    /// @param slot The slot.
    /// @return value Its value; 0 if never written in this transaction.
    function _tload(uint256 slot) internal view returns (uint256 value) {
        assembly ("memory-safe") {
            value := tload(slot)
        }
    }

    /// @dev Writes a transient slot.
    /// @param slot The slot.
    /// @param value The value.
    function _tstore(uint256 slot, uint256 value) internal {
        assembly ("memory-safe") {
            tstore(slot, value)
        }
    }

    /// @dev Adds `amount` to what this operation has moved of `token` so far
    /// (transfers, approvals and x402 registrations alike, in every leg) and
    /// returns the total, for the caller to hold against `maxPerOp`: the cap
    /// is per operation, as `maxValuePerOp` is for native value.
    /// @param token The token.
    /// @param amount What the call moves, approves or registers.
    /// @return moved What the operation has moved of the token, this call included.
    function _movedThisOperation(address token, uint256 amount) internal returns (uint256 moved) {
        // The operation's counter
        uint256 seqSlot = uint256(keccak256(abi.encode(msg.sender, OPERATION_SEQ)));
        uint256 seq;
        assembly ("memory-safe") {
            seq := tload(seqSlot)
        }
        // The total of this operation and token, in the account's transient slots
        uint256 slot = uint256(keccak256(abi.encode(msg.sender, keccak256(abi.encode(seq, token)))));
        uint256 before;
        assembly ("memory-safe") {
            before := tload(slot)
        }
        // Add the amount; an overflow reverts, and the operation with it
        moved = before + amount;
        assembly ("memory-safe") {
            tstore(slot, moved)
        }
    }

    /// @dev What the token's budget counts with `amount` charged, in the
    /// period this operation is in, starting the token's count afresh when
    /// the period is new to it; and, where the token has a total over the
    /// mandate's life (#470), `amount` charged to that total. Each token
    /// keeps its own period marker (`tokenPeriod`), since a token is touched
    /// only by the operations that move it. Every charge to a token's or an
    /// id's budget comes through here: transfers, allowances, x402
    /// registrations, orders and the calls a decoder prices. The caller holds
    /// the count against the budget and writes it.
    /// @param m The mandate key.
    /// @param token The token, or an id's `idAsset`.
    /// @param t The token's `TokenLimit`.
    /// @param amount The amount to charge.
    /// @return What the budget counts in this period with `amount` charged;
    /// past the total, the most a `uint256` holds, which no budget admits:
    /// the caller refuses where it refuses past the budget.
    function _tokenSpent(bytes32 m, address token, TokenLimit storage t, uint256 amount) internal returns (uint256) {
        uint256 seen = _perOperation(PERIOD_NOW);
        // Under a period: a period new to the token resets its count. A
        // total needs a period, so without one there is none
        if (seen != 0) {
            TokenWindow storage w = PolicyRules.window(msg.sender, m, token);
            // the marker and the total share a slot: read together
            (uint256 marker, uint256 most) = (w.seen, w.total);
            if (marker != seen) {
                w.seen = uint48(seen);
                t.spent = 0;
            }
            // The total, whichever period this is
            if (most != 0) {
                uint256 all = w.totalSpent + amount;
                if (all > most) return type(uint256).max;
                w.totalSpent = uint128(all);
            }
        }
        return t.spent + amount;
    }
}
