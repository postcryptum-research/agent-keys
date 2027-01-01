// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {Config, NativeFacePin, Paid, Pending, TokenState, TotalState, VenuePin} from "./PolicyStorage.sol";
import {PolicyLedger} from "./PolicyLedger.sol";
import {PolicyRules, TRANSFER_WITH_AUTHORIZATION} from "./PolicyRules.sol";
import {IVenueDecoder} from "../venues/IVenueDecoder.sol";
import {IVenueRefund} from "../venues/IVenueRefund.sol";
import {VenueCalls} from "../venues/VenueCalls.sol";

/// The one view of an EIP-3009 token (USDC) the policy reads: whether an
/// authorization's nonce is spent. `x402Reclaim` asks it, in the execution
/// phase, where the validation rules of ERC-7562 do not apply.
interface IERC3009State {
    /// @dev Gets the state of an authorization's nonce at the token.
    /// @param authorizer The address that signed the authorization: here, the account.
    /// @param nonce The authorization's nonce.
    /// @return True if the nonce was used, or cancelled (which marks it used).
    function authorizationState(address authorizer, bytes32 nonce) external view returns (bool);
}

/// What the policy reads of a token whose refund it measures.
interface IERC20Balance {
    /// @dev Gets an account's balance.
    /// @param account The account.
    /// @return The balance, in the token's smallest units.
    function balanceOf(address account) external view returns (uint256);
}

/// @title PolicyRecords - x402 authorizations and a venue's orders, as fixed code of AgentPolicy
/// @notice The registration of what the account will vouch for (issue #251,
/// the third step of the division): an x402 authorization (`registerX402`)
/// and a venue's order or call (`registerOrder`), each judged like a
/// transfer of its token and charged to the token's cap per operation,
/// budget and total; the reclaim of an authorization that expired unused
/// (`x402Reclaim`); and that of a payment its venue gives back
/// (`venueReclaim`). `AgentPolicy`'s validation runs the two
/// registrations by DELEGATECALL, on the policy's storage and transient
/// storage with the account as the caller, for a leg that calls the
/// policy's `x402Authorize` or `orderRegister`; its fallback runs
/// the two reclaims the same way, in the execution phase. Validation reaches
/// nothing else here: the registrations touch only the account's slots,
/// read no clock and call code by STATICCALL alone (ERC-7562). Called on
/// this contract directly, any of the four writes this contract's own
/// storage, which no policy reads.
contract PolicyRecords is PolicyLedger {
    /// @dev The version of this contract's code (semantic versioning), raised with
    /// any change to its bytecode. A release tag names the versions it carries.
    string public constant VERSION = "0.1.0";

    /// The most gas a decoder gets to judge an order, so that it cannot spend
    /// the operation's whole verification gas
    uint256 internal constant JUDGE_GAS = 150_000;

    /// A decoder's answer about an order; `ok` false when there is none.
    /// Held in memory during one validation only.
    struct Judged {
        // True if the decoder allowed the order and answered in form
        bool ok;
        // The token the order sells
        address token;
        // The most of it the order can ever take, in its smallest units
        uint256 mostSold;
        // The earliest second the order may be registered in; the decoder's
        // word is refused if it does not fit 48 bits
        uint48 notBefore;
        // The last second the order can be filled in, inclusive; refused if it
        // does not fit 48 bits
        uint48 validTo;
        // The hash the venue will ask the account to vouch for (ERC-1271)
        bytes32 digest;
    }

    /// @dev As `AgentPolicy.X402NotRegistered`: no authorization with these
    /// terms is registered under the permission's current installation, or
    /// it was registered for another token.
    error X402NotRegistered();
    /// @dev As `AgentPolicy.X402StillLive`: the authorization can still
    /// settle (it is before its `validBefore`).
    error X402StillLive();
    /// @dev As `AgentPolicy.X402Settled`: the token reports the
    /// authorization's nonce used, or cancelled; the charge stays.
    error X402Settled();
    /// @dev As `AgentPolicy.VenueUnavailable`: the decoder is none of the
    /// mandate's venues, its code is not the code the owner pinned, it is
    /// paused, or another refund of the account's is being measured.
    error VenueUnavailable();
    /// @dev As `AgentPolicy.NothingPaid`: nothing charged for this under the
    /// permission's current installation is left to come back.
    error NothingPaid();
    /// @dev As `AgentPolicy.NothingCameBack`: the account's balance did not
    /// grow in the venue's refund call.
    error NothingCameBack();

    /// @dev As `AgentPolicy.VenueReclaimed`: a venue gave a payment back.
    /// Emitted at the policy's address.
    /// @param account The account.
    /// @param id The permission id it was paid under.
    /// @param decoder The venue's decoder.
    /// @param name What the payment was recorded under: for a call, its hash.
    /// @param token The token.
    /// @param value What of the charge returned: to the token's total, where
    /// it has one, all of it; to its budget the part charged in the period
    /// the budget still counts (`_giveBack`).
    event VenueReclaimed(
        address indexed account, bytes32 indexed id, address indexed decoder, bytes32 name, address token, uint256 value
    );
    /// @dev As `AgentPolicy.X402Reclaimed`: the account reclaimed an
    /// authorization that expired unused. Emitted at the policy's address.
    /// @param account The account.
    /// @param id The permission id the authorization was registered under.
    /// @param digest The authorization's EIP-712 digest.
    /// @param value The amount the registration charged. It returns to the
    /// token's budget only if that budget still counts the period it was
    /// charged in, and to the token's total, where it has one, always;
    /// where the token is the mandate's native face, to the native budget
    /// and its total in the same way, scaled to native units (`_refund`).
    event X402Reclaimed(address indexed account, bytes32 indexed id, bytes32 digest, uint256 value);
    /// @dev As `AgentPolicy.X402Authorized`: an authorization was registered
    /// and charged. Emitted at the policy's address, in validation.
    /// @param account The account that pays.
    /// @param token The EIP-3009 token.
    /// @param to The payee.
    /// @param value The amount, in the token's smallest units.
    /// @param validAfter The authorization's `validAfter`.
    /// @param validBefore The authorization's `validBefore`.
    /// @param nonce The authorization's nonce.
    event X402Authorized(
        address indexed account,
        address indexed token,
        address indexed to,
        uint256 value,
        uint256 validAfter,
        uint256 validBefore,
        bytes32 nonce
    );
    /// @dev As `AgentPolicy.OrderRegistered`: an order, or a call a decoder
    /// judged, was registered and charged. Emitted at the policy's address, in
    /// validation.
    /// @param account The account that sells.
    /// @param decoder The venue's decoder.
    /// @param order The order, in the decoder's encoding.
    event OrderRegistered(address indexed account, address indexed decoder, bytes order);

    /// @notice Validation of `x402Authorize(...)`: judged like a transfer of
    /// the token (per-op cap, shared budget), then the digest is recorded and
    /// the registration announced (`X402Authorized`).
    /// @dev Run by `AgentPolicy`'s validation by DELEGATECALL, for the
    /// account's own call of `x402Authorize` with no value.
    /// @param m The mandate key.
    /// @param d The call's calldata, selector included.
    /// @return True if the authorization is registered and charged.
    function registerX402(bytes32 m, bytes calldata d) external returns (bool) {
        // The seven static arguments, exactly
        if (d.length != 4 + 7 * 32) return false;
        (
            address token,
            address from,
            address to,
            uint256 value,
            uint256 validAfter,
            uint256 validBefore,
            bytes32 nonce
        ) = abi.decode(d[4:], (address, address, address, uint256, uint256, uint256, bytes32));
        if (from != msg.sender) return false; // the account checkUserOpPolicy runs for
        // A token with a limit and an EIP-712 domain
        TokenState storage t = PolicyRules.token(msg.sender, m, token);
        if (!t.set || t.domainSeparator == bytes32(0)) return false;
        // Something to pay (a zero value marks no registration), and an end that fits `Pending`
        if (value == 0 || validBefore > type(uint48).max) return false;
        // Under a period, the authorization ends with the period it is charged in
        if (!_endsWithThePeriod(validBefore)) return false; // usable before `validBefore`
        // The cap per operation, over all of the operation's calls
        if (_movedThisOperation(token, value) > t.maxPerOp) return false;
        // The payee list, if the token has one
        if (t.payeesOnly && !_store().payees[PolicyRules.payeeKey(m, token, to)][msg.sender]) return false;
        // The token's budget, shared with transfers and orders, and its total
        uint256 spent = _tokenSpent(m, token, t, value);
        if (spent > t.budget) return false;
        // Record the digest the token will ask about; the same authorization registers once
        bytes32 digest = _x402Digest(t.domainSeparator, from, to, value, validAfter, validBefore, nonce);
        if (!_recordX402(m, digest, value, validBefore, token, 0)) return false;
        // Charge it, and say so where it is charged (#702)
        t.spent = uint128(spent);
        emit X402Authorized(msg.sender, token, to, value, validAfter, validBefore, nonce);
        return true;
    }

    /// @notice Validation of `orderRegister(...)`: the decoder says what the
    /// order sells and how much at most; that is judged like a transfer of
    /// the token (cap per operation, the shared budget) and the digest is
    /// recorded. A token with a payee list cannot be sold at a venue: what
    /// is sold goes to whoever fills the order, and the owner listed who may
    /// be paid. A decoder that answers without a `validTo` judged a call the
    /// account makes in the next leg: it is charged the same way when the
    /// decoder prices it, nothing is recorded, and its hash is kept, bound to
    /// the decoder's venue, for `AgentPolicy._judgeVenueCall`. An order and a
    /// call are announced alike (`OrderRegistered`).
    /// @dev Run by `AgentPolicy`'s validation by DELEGATECALL, for the
    /// account's own call of `orderRegister` with no value.
    /// @param m The mandate key.
    /// @param d The call's calldata, selector included.
    /// @return True if the order, or the call, is registered and charged.
    function registerOrder(bytes32 m, bytes calldata d) external returns (bool) {
        // The arguments, in their canonical encoding only
        (bool ok, address decoder, bytes calldata config, bytes calldata order) = _orderArguments(d);
        if (!ok) return false;
        // The decoder's answer, for an order that sells something
        Judged memory j = _askDecoder(m, decoder, config, order);
        if (!j.ok) return false;
        // No `validTo`: the decoder judged a call the account makes now, in
        // the leg after this one, not an order a venue fills later
        bool call = j.validTo == 0;
        // The call's hash, bound to the decoder's own venue: a decoder speaks
        // for that contract only. The venue is the one install read of the
        // pinned code and kept, having refused the account and the policy
        // there. It is not asked again: the answer could be another (#817)
        if (call) j.digest = VenueCalls.bound(PolicyRules.venueAt(msg.sender, m, decoder).venue, j.digest);
        // A call that names no amount and takes what the account just approved
        // (#674). The mark is the decoder's own; the amount could be a word of
        // the agent's, and without the mark is judged as one
        bool asApproved = call && j.mostSold == VenueCalls.AS_APPROVED && j.notBefore == VenueCalls.AS_APPROVED_MARK;
        if (j.mostSold == 0 || asApproved) {
            // An order sells something. A call may take nothing through this
            // charge: what it takes through an allowance the agent gives in the
            // same operation is charged there
            if (!call) return false;
            // A token it names is still one with a limit and without a payee
            // list, as for a charge above zero: at a contract where an amount of
            // zero means "all the caller holds", the charge would be nothing (#282)
            if (j.token != address(0)) {
                TokenState storage named = PolicyRules.token(msg.sender, m, j.token);
                if (!named.set || named.payeesOnly) return false;
            }
            // The approval was charged when it was judged. Without one there is
            // no call: an allowance the operation did not give is counted by
            // nobody. One approval admits one call
            if (asApproved) {
                if (!_paidByApproval(m, j, decoder)) return false;
                j.notBefore = 0; // the mark is no time
            }
        } else {
            // Under a period, the order ends with the period it is charged in; a call is over at once
            if (!_endsWithThePeriod(uint256(j.validTo) + 1)) return false; // fillable up to and at `validTo`
            // A token with a limit, and without a payee list
            TokenState storage t = PolicyRules.token(msg.sender, m, j.token);
            if (!t.set || t.payeesOnly) return false;
            // The cap per operation, over all of the operation's calls
            if (_movedThisOperation(j.token, j.mostSold) > t.maxPerOp) return false;
            // The token's budget, shared with transfers and x402, and its total
            uint256 spent = _tokenSpent(m, j.token, t, j.mostSold);
            if (spent > t.budget) return false;
            // An order's digest is recorded for `checkSignaturePolicy`; the same order registers once
            if (!call && !_recordOrder(m, j, decoder)) return false;
            // Charge it
            t.spent = uint128(spent);
        }
        // Announced where it is booked, a call as an order (#702)
        emit OrderRegistered(msg.sender, decoder, order);
        // The operation is valid from the latest "not before", a call's as an order's
        if (j.notBefore > _perOperation(NOT_BEFORE)) _setPerOperation(NOT_BEFORE, j.notBefore);
        if (call) {
            // Kept for the leg after this one and for this operation only, and
            // vouched for to nobody
            _tstore(_thisOperation(EXPECTED_CALL), uint256(j.digest));
            return true;
        }
        // And, for an order, up to the earliest `validTo`
        uint256 notAfter = _perOperation(NOT_AFTER);
        if (notAfter == 0 || uint256(j.validTo) + 1 < notAfter) _setPerOperation(NOT_AFTER, uint256(j.validTo) + 1);
        return true;
    }

    /// @notice Return to the budget an authorization that can never settle
    /// any more: past `validBefore` and unused at the token. Only the account
    /// can, for its own records.
    /// @dev Run by `AgentPolicy`'s fallback by DELEGATECALL, when the account
    /// calls `x402Reclaim` on the policy in the execution phase (the agent,
    /// with `(the policy, x402Reclaim)` on its allow-list, or the owner), so
    /// it may read the clock and the token. Validation never reaches it. The
    /// charge returns only if the token's budget still counts the period it
    /// was charged in, and to the token's total, where it has one, always
    /// (`_refund`, #470). Where the token is the mandate's native face, what
    /// the registration charged to the native budget and its total returns
    /// in the same way.
    /// @param id The permission id the authorization was registered under.
    /// @param token The EIP-3009 token.
    /// @param to The payee, as registered.
    /// @param value The amount, as registered.
    /// @param validAfter The authorization's `validAfter`, as registered.
    /// @param validBefore The authorization's `validBefore`, as registered.
    /// @param nonce The authorization's nonce, as registered.
    function x402Reclaim(
        bytes32 id,
        address token,
        address to,
        uint256 value,
        uint256 validAfter,
        uint256 validBefore,
        bytes32 nonce
    ) external {
        // The permission's current installation, and the token's limit under it
        Config storage c = _store().configs[id][msg.sender];
        bytes32 m = PolicyRules.mandate(id, c.epoch);
        TokenState storage t = PolicyRules.token(msg.sender, m, token);
        // The digest of these terms, with the account as the payer
        bytes32 digest = _x402Digest(t.domainSeparator, msg.sender, to, value, validAfter, validBefore, nonce);
        Pending storage p = PolicyRules.pending(msg.sender, m, digest);
        // The digest names the token only through its domain separator; two
        // tokens that share one must not stand in for each other here.
        if (p.value == 0 || p.token != token) revert X402NotRegistered();
        // Still usable at the token: nothing to give back yet
        if (block.timestamp < validBefore) revert X402StillLive();
        // Used, or cancelled, at the token: the charge stays
        if (IERC3009State(token).authorizationState(msg.sender, nonce)) revert X402Settled();
        // Record it, then give the charge back and delete the registration
        emit X402Reclaimed(msg.sender, id, digest, p.value);
        _refund(c, m, digest, token, p.value);
    }

    /// @notice Ask a venue for a refund of what the agent paid there, and
    /// return to the budget what the account received. Only the account can,
    /// for its own records.
    /// @dev Run by `AgentPolicy`'s fallback by DELEGATECALL, in the execution
    /// phase, as `x402Reclaim` is. The policy makes the venue's refund call
    /// itself, between two readings of the account's balance, so nothing of
    /// the agent's comes in between, and what returns is what the balance
    /// grew by, at most what is recorded as paid. Neither the venue's word nor
    /// its code is relied on: every unit that returns to the budget is one the
    /// account received in this call. What the venue pays back in any other
    /// transaction is measured by nobody, and its charge stays.
    /// The policy calls as itself, and holds no token and no right anywhere.
    /// @param id The permission id it was paid under.
    /// @param decoder The venue's decoder, which must be an `IVenueRefund`.
    /// @param order What was registered to pay it, as registered.
    function venueReclaim(bytes32 id, address decoder, bytes calldata order) external {
        Config storage c = _store().configs[id][msg.sender];
        bytes32 m = PolicyRules.mandate(id, c.epoch);
        // A venue of the current installation, its code still as pinned, not
        // paused. And one refund at a time: of two, one inside the other's
        // call, both would count the inner one's tokens
        bytes32 code = PolicyRules.venue(msg.sender, m, decoder).codeHash;
        if (
            code == bytes32(0) || decoder.codehash != code
                || _store().modulePaused[keccak256(abi.encode(m, decoder))][msg.sender] != 0
                || _perOperation(RECLAIMING) != 0
        ) revert VenueUnavailable();
        // The refund's call, and the record of what was paid
        (address token, bytes32 name, bytes memory call) = IVenueRefund(decoder).refund(order);
        // the venue as install kept it: what was paid is recorded under it (#817)
        address venue = PolicyRules.venueAt(msg.sender, m, decoder).venue;
        Paid storage p = PolicyRules.paid(msg.sender, m, VenueCalls.bound(venue, name), token);
        uint256 sum = p.sum;
        if (sum == 0) revert NothingPaid();
        // What the account received, at most what is recorded
        uint256 value = _received(token, venue, call);
        if (value == 0) revert NothingCameBack();
        if (value > sum) value = sum;
        emit VenueReclaimed(msg.sender, id, decoder, name, token, value);
        // Of it the last period's part first. The rest stays recorded
        uint256 part = value < p.part ? value : p.part;
        (p.sum, p.part) = (uint128(sum - value), uint128(p.part - part));
        _giveBack(c, m, token, p.chargedIn, part, value);
    }

    /// @dev Makes a venue's refund call, and measures what the account
    /// received in it. Reverts as the venue does.
    /// @param token The token.
    /// @param venue The venue.
    /// @param call The call's calldata.
    /// @return What the account's balance grew by; 0 if it did not grow.
    function _received(address token, address venue, bytes memory call) internal returns (uint256) {
        _setPerOperation(RECLAIMING, 1);
        uint256 before = IERC20Balance(token).balanceOf(msg.sender);
        (bool ok, bytes memory answer) = venue.call(call);
        if (!ok) {
            assembly ("memory-safe") {
                revert(add(answer, 0x20), mload(answer))
            }
        }
        uint256 held = IERC20Balance(token).balanceOf(msg.sender);
        _setPerOperation(RECLAIMING, 0);
        return held > before ? held - before : 0;
    }

    /// @dev Takes the operation's approval for a call that pays from it, and
    /// adds its charge to the record of what was paid at the venue
    /// (`venueReclaim`).
    /// @param m The mandate key.
    /// @param j The decoder's answer, its `digest` bound to the venue.
    /// @param decoder The venue's decoder. Who takes the token at the venue is
    /// the spender install read of it and kept, not asked again (#817).
    /// @return True if there was an approval; false also if the sum does not fit.
    function _paidByApproval(bytes32 m, Judged memory j, address decoder) internal returns (bool) {
        uint256 approval = _approved(j.token, PolicyRules.venueAt(msg.sender, m, decoder).spender);
        uint256 amount = _tload(approval);
        if (amount == 0) return false;
        _tstore(approval, 0);
        Paid storage p = PolicyRules.paid(msg.sender, m, j.digest, j.token);
        uint256 sum = p.sum + amount;
        if (sum > type(uint128).max) return false;
        // The part is the last period's alone: an earlier one's returns to no budget
        uint256 now_ = _perOperation(PERIOD_NOW);
        uint256 part = p.chargedIn == now_ ? p.part + amount : amount;
        (p.sum, p.part, p.chargedIn) = (uint128(sum), uint128(part), uint48(now_));
        return true;
    }

    /// @dev Gives a registered charge back to the token's budget and total
    /// (`_giveBack`), and deletes the registration, so it is given back once.
    /// @param c The permission's `Config`.
    /// @param m The mandate key.
    /// @param digest The registration's digest.
    /// @param token The token it was charged to.
    /// @param value The amount it charged.
    function _refund(Config storage c, bytes32 m, bytes32 digest, address token, uint128 value) internal {
        bytes32 key = keccak256(abi.encode(m, digest));
        _giveBack(c, m, token, _store().chargedIn[key][msg.sender], value, value);
        delete _store().chargedIn[key][msg.sender];
        delete _store().x402[key][msg.sender];
    }

    /// @dev Gives a charge back to the token's budget, if the budget still
    /// counts the period it was charged in. A charge of an earlier period is
    /// gone with that period. Without periods both markers are 0, so the
    /// charge always returns. To the token's total, where it has one, the
    /// charge always returns: the total spans the periods, and the charge was
    /// made under the same installation (#470).
    ///
    /// A charge in the mandate's native face charged the native budget and
    /// its total as well, scaled to native units (`AgentPolicy`'s
    /// `_faceMoved`), and gets both back by the same two rules: the native
    /// count only while it is in the period of the charge, the native total
    /// always. Otherwise an agent that registered and reclaimed, paying
    /// nothing, would use the native budget up. The charge's period is the
    /// operation's `PERIOD_NOW`, which is what `Config.periodSeen` holds of
    /// the native count's period, so the two compare as they are; both are 0
    /// without periods. The gas of the operation that charged it was spent
    /// and does not return.
    /// @param c The permission's `Config`.
    /// @param m The mandate key.
    /// @param token The token it was charged to.
    /// @param chargedIn The period `part` was charged in.
    /// @param part What was charged in that period, of `value`.
    /// @param value The charge that returns.
    function _giveBack(Config storage c, bytes32 m, address token, uint256 chargedIn, uint256 part, uint256 value)
        internal
    {
        TokenState storage t = PolicyRules.token(msg.sender, m, token);
        // Charged in the period the token's count is in: that count includes it
        if (chargedIn == t.seen) t.spent -= uint128(part);
        // A total that holds less than the charge gives back what it holds:
        // never below zero and never a revert, so that no reclaim that would
        // pass without a total fails with one
        if (t.hasTotal) {
            TotalState storage w = PolicyRules.total(msg.sender, m, token);
            uint256 held = w.totalSpent;
            w.totalSpent = held > value ? uint128(held - value) : 0;
        }
        // The native face: the same amount in native units, to the native
        // count and to its total. Each gives back what it holds, as the
        // token's total above, so that the native side never fails a reclaim
        if (c.nativeFace) {
            NativeFacePin memory face = _store().nativeFaces[m][msg.sender];
            if (face.token == token) {
                if (chargedIn == c.periodSeen) {
                    uint256 native = part * 10 ** face.shift;
                    uint256 held = c.spent;
                    c.spent = held > native ? uint128(held - native) : 0;
                }
                if (c.hasTotal) {
                    uint256 native = value * 10 ** face.shift;
                    uint256 held = c.totalSpent;
                    c.totalSpent = held > native ? uint128(held - native) : 0;
                }
            }
        }
    }

    /// @dev Asks a venue's decoder about `order`, by `STATICCALL` with a gas
    /// bound. False unless the decoder is one of the mandate's venues, its
    /// code is the code the owner pinned, `config` is the owner's, and the
    /// answer is exactly the five words of `IVenueDecoder.judge`.
    /// @param m The mandate key.
    /// @param decoder The decoder the operation names.
    /// @param config The owner's config for the venue, as the operation carries it.
    /// @param order The order, in the decoder's encoding.
    /// @return j The decoder's answer; `ok` false if any check fails.
    function _askDecoder(bytes32 m, address decoder, bytes calldata config, bytes calldata order)
        internal
        view
        returns (Judged memory j)
    {
        // A venue of this mandate, its code still as pinned, and the owner's config
        VenuePin storage v = PolicyRules.venue(msg.sender, m, decoder);
        if (v.codeHash == bytes32(0) || decoder.codehash != v.codeHash || keccak256(config) != v.configHash) {
            return j;
        }
        // Paused by the mandate's guardian: refused, the rest of the mandate runs
        if (_store().modulePaused[keccak256(abi.encode(m, decoder))][msg.sender] != 0) return j;
        // A static call cannot change state; a revert is the decoder's no
        (bool ok, bytes memory answer) =
            decoder.staticcall{gas: JUDGE_GAS}(abi.encodeCall(IVenueDecoder.judge, (msg.sender, config, order)));
        if (!ok || answer.length != 5 * 32) return j;
        // Read whole words, so that a value too wide for its type is refused, not cut
        (uint256 token, uint256 mostSold, uint256 notBefore, uint256 validTo, bytes32 digest) =
            abi.decode(answer, (uint256, uint256, uint256, uint256, bytes32));
        if (token >> 160 != 0 || notBefore > type(uint48).max || validTo > type(uint48).max) return j;
        return Judged(true, address(uint160(token)), mostSold, uint48(notBefore), uint48(validTo), digest);
    }

    /// @dev `orderRegister`'s arguments, where they sit in the calldata:
    /// the canonical encoding only, to the last byte. False otherwise.
    /// One encoding means one reading: what is judged here is what
    /// `orderRegister` decodes and records.
    /// @param d The call's calldata, selector included.
    /// @return True if the arguments are canonically encoded.
    /// @return decoder The decoder.
    /// @return config The owner's config, as carried.
    /// @return order The order.
    function _orderArguments(bytes calldata d)
        internal
        pure
        returns (bool, address decoder, bytes calldata config, bytes calldata order)
    {
        // Empty slices until the arguments are found
        (config, order) = (d[0:0], d[0:0]);
        // selector, three head words and two length words at the least
        if (d.length < 4 + 5 * 32) return (false, address(0), config, order);
        bytes calldata a = d[4:];
        // Word 0, the decoder, with nothing above its 160 bits; word 1, the
        // config's offset, right after the head; word 3, the config's length,
        // bounded by the calldata so that no sum below overflows
        uint256 first = uint256(bytes32(a[0:32]));
        uint256 configLength = uint256(bytes32(a[96:128]));
        if (first >> 160 != 0 || uint256(bytes32(a[32:64])) != 96 || configLength > a.length) {
            return (false, address(0), config, order);
        }
        // Word 2, the order's offset, right after the config padded to whole words
        uint256 orderAt = 128 + ((configLength + 31) & ~uint256(31));
        if (uint256(bytes32(a[64:96])) != orderAt || orderAt + 32 > a.length) {
            return (false, address(0), config, order);
        }
        // The order's length, and nothing after its padded bytes
        uint256 orderLength = uint256(bytes32(a[orderAt:orderAt + 32]));
        if (orderLength > a.length || a.length != orderAt + 32 + ((orderLength + 31) & ~uint256(31))) {
            return (false, address(0), config, order);
        }
        return (true, address(uint160(first)), a[128:128 + configLength], a[orderAt + 32:orderAt + 32 + orderLength]);
    }

    /// @dev The EIP-712 digest of an EIP-3009 `TransferWithAuthorization`:
    /// the hash the token hands to `isValidSignature`.
    /// @param domainSeparator The token's EIP-712 domain separator.
    /// @param from The payer.
    /// @param to The payee.
    /// @param value The amount.
    /// @param validAfter The authorization's `validAfter`.
    /// @param validBefore The authorization's `validBefore`.
    /// @param nonce The authorization's nonce.
    /// @return The digest.
    function _x402Digest(
        bytes32 domainSeparator,
        address from,
        address to,
        uint256 value,
        uint256 validAfter,
        uint256 validBefore,
        bytes32 nonce
    ) internal pure returns (bytes32) {
        // The struct hash: the type hash and the six fields
        bytes32 structHash =
            keccak256(abi.encode(TRANSFER_WITH_AUTHORIZATION, from, to, value, validAfter, validBefore, nonce));
        // The digest: "\x19\x01", the token's domain separator, the struct hash
        return keccak256(abi.encodePacked(hex"1901", domainSeparator, structHash));
    }

    /// @dev Under a budget per period, whether a registration that can be
    /// used before `notAfter` (exclusive) is over when the period it is
    /// charged in is. Without a period, always.
    /// @param notAfter The first second the registration can no longer be used in.
    /// @return True if the registration ends with the operation's period, or there are no periods.
    function _endsWithThePeriod(uint256 notAfter) internal view returns (bool) {
        uint256 next = _perOperation(PERIOD_NEXT);
        return next == 0 || notAfter <= next;
    }

    /// @dev Records a registered order, with its venue's tag.
    /// @param m The mandate key.
    /// @param j The decoder's answer.
    /// @param decoder The venue's decoder.
    /// @return True if recorded.
    function _recordOrder(bytes32 m, Judged memory j, address decoder) internal returns (bool) {
        return _recordX402(m, j.digest, j.mostSold, j.validTo, j.token, PolicyRules.venueTag(m, decoder));
    }

    /// @dev Records a registered authorization; false when its digest is
    /// already there. Orders are recorded here too, their `validTo` as
    /// `validBefore`.
    /// @param m The mandate key.
    /// @param digest The digest `checkSignaturePolicy` will vouch for.
    /// @param value The amount charged; never 0 here.
    /// @param validBefore The last second it is vouched for; never 0, which
    /// `checkSignaturePolicy` would hand Kernel as "no end".
    /// @param token The token charged.
    /// @param venueTag An order's venue (`PolicyRules.venueTag`); 0 for an x402 authorization.
    /// @return True if recorded.
    function _recordX402(bytes32 m, bytes32 digest, uint256 value, uint256 validBefore, address token, uint80 venueTag)
        internal
        returns (bool)
    {
        // Once per digest
        Pending storage p = PolicyRules.pending(msg.sender, m, digest);
        if (p.value != 0) return false;
        // Never truncated
        if (value > type(uint128).max) return false;
        // An end of 0 would be vouched for without end, past the mandate's own
        if (validBefore == 0) return false;
        // The record, and the period it was charged in (0 without periods)
        (p.value, p.validBefore, p.venueTag, p.token) = (uint128(value), uint48(validBefore), venueTag, token);
        _store().chargedIn[keccak256(abi.encode(m, digest))][msg.sender] = uint48(_perOperation(PERIOD_NOW));
        return true;
    }
}
