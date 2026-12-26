// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {AgentPolicy} from "../src/AgentPolicy.sol";
import {PolicySlots, deployPolicy} from "./PolicyParts.sol";
import {IAgentPolicy} from "../src/policy/IAgentPolicy.sol";
import {ShapedMandate} from "./ShapedMandate.sol";
import {Kernel} from "kernel/src/Kernel.sol";
import {PackedUserOperation} from "kernel/src/interfaces/PackedUserOperation.sol";
import {ExecLib} from "kernel/src/utils/ExecLib.sol";
import {ExecMode} from "kernel/src/types/Types.sol";
import {Vm} from "forge-std/Vm.sol";

/// The account, as far as the proofs below need one: it installs the
/// mandate, has an operation validated, and reclaims an authorization at the
/// policy's own address, which is the path of a real account: the policy's
/// fallback and its DELEGATECALL into `PolicyRecords`.
contract FaceAcct {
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

    function reclaim(
        IAgentPolicy p,
        bytes32 id,
        address token,
        address to,
        uint256 value,
        uint256 validBefore,
        bytes32 nonce
    ) external {
        p.x402Reclaim(id, token, to, value, 0, validBefore, nonce);
    }
}

/// The native token's ERC-20 face as `x402Reclaim` asks it: whether an
/// authorization's nonce is used, which is its answer for a settled and for
/// a cancelled one alike. Validation never calls it.
contract Face {
    bool internal used;

    function markUsed() external {
        used = true;
    }

    function authorizationState(address, bytes32) external view returns (bool) {
        return used;
    }
}

/// A predecessor that answers the proof's symbolic counts of its totals
/// (#470), for the native budget and for the face. It answers another period
/// than the mandate's, so the counts per period start from zero. Its counts
/// are kept in storage, as `BudgetProof`'s predecessors keep theirs, so that
/// its code and the code hash the install pins stay concrete.
contract FaceTotalsBefore {
    uint128 internal native;
    uint128 internal faceCount;

    function set(uint128 native_, uint128 faceCount_) external {
        (native, faceCount) = (native_, faceCount_);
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
        return (1, faceCount);
    }
}

/// Symbolic proofs of the accounting of an x402 authorization in the native
/// token's ERC-20 face (#251, #261): its registration and its reclaim, on the
/// four counts they move (issue #568, the second step). Checked with Halmos,
/// all of them, and six of them proven with Kontrol, with the lemmas of
/// `NativeFaceLemmas.k`: docs/FUZZING.md says which six, what the lemmas
/// assume, and why the four that install the mandate again in their body are
/// left to Halmos. `BudgetProof.t.sol`'s header says how to run both; each
/// `check_` function's arguments stand for every value.
///
/// The rule proven is the symmetric one (finding AK8-11 of the eighth audit):
/// what a registration charged, a reclaim of the authorization, expired and
/// unused, gives back once. The mandate has a budget per day and a total
/// over its life beside the native budget and the face's, so there are four
/// counts: the face's of the day and its total, in the face's units, and the
/// native budget's of the day and its total, in native units.
///
/// - Registration: accepted only for an amount above zero within the native
///   cap per operation, and booked to all four counts, the native two at
///   the face's scale; refused, it books nothing. After a transfer of the
///   face the counts are exactly the sum of what was accepted, the day's
///   native count within its budget.
/// - Reclaim, in the day of the registration: each count returns to exactly
///   what it held before the registration, an earlier transfer's charge
///   untouched; a second reclaim is refused and changes nothing.
/// - No reclaim before the authorization's end, at any second before it, and
///   none of an authorization the token reports used (settled or
///   cancelled): each is refused and changes nothing.
/// - A registration of an earlier day: the reclaim leaves both counts of the
///   current day as they are and returns the charge to both totals.
/// - Totals carried from a predecessor's symbolic answers: registration and
///   reclaim leave them exactly at what was carried.
/// - A registration under an installation that ended: the installation that
///   followed gives nothing back for it, and its counts do not move.
/// - The scale at its two ends, a face of eighteen decimals (one unit is one
///   wei) and one of none (one unit is 10^18 wei), with the face's own
///   limits at the top of their type: an amount is accepted only where its
///   native value is within the native cap, never by a product that wrapped
///   or a count cut to its width, and charged and given back at that scale.
///   The other proofs are at six decimals, as Arc's USDC.
///
/// `scripts/kontrol-break.py` breaks each of these rules alone, and its
/// proof must then fail. `NativeFaceWitness.t.sol` holds that a registration
/// is accepted and a reclaim succeeds in the search, so the proofs are about
/// them.
///
/// SCOPE. One authorization, with one transfer beside it where a proof needs
/// an earlier charge: histories of any length stay with the fuzzing
/// (`NativeFaceCoverage.t.sol`) and with the model the issue plans. Gas is
/// not charged (no gas fees), so the native counts hold the calls alone;
/// that a reclaim does not return the gas is a test of
/// `NativeFaceCoverage.t.sol`. The token is a stand-in that answers one
/// question. A refusal is modelled as in `BudgetProof`: `handleOps` reverts,
/// so nothing stays booked.
contract NativeFaceProof {
    Vm internal constant vm = Vm(address(uint160(uint256(keccak256("hevm cheat code")))));

    IAgentPolicy internal policy;
    FaceAcct internal acct;
    Face internal face;

    bytes32 internal constant ID = bytes32(bytes4(0x66616365)); // "face"
    address internal constant PAYEE = address(0x1001);
    bytes4 internal constant TRANSFER = 0xa9059cbb;
    bytes32 internal constant FACE_DOMAIN = keccak256("the face's EIP-712 domain");
    bytes32 internal constant NONCE = keccak256("the authorization's nonce");
    uint48 internal constant UNTIL = type(uint48).max;
    uint32 internal constant DAY = 1 days;
    uint48 internal constant P = 20_000;
    /// The authorization ends within the day it is registered in
    uint256 internal constant VALID_BEFORE = uint256(P) * DAY + 1 hours;

    /// A face of six decimals, as Arc's USDC: one unit is 10^12 wei
    uint256 internal constant SCALE = 1e12;
    /// The native limits, counted in the face's units: 100 per operation,
    /// 150 a day, 160 over the mandate's life. Each is reachable within two
    /// operations (#130, item 3), and they are small: with the cap at
    /// 100,000 units a prover needed a minute and more for one proof, its
    /// search being over every accepted amount
    uint128 internal constant CAP = 100;
    uint128 internal constant BUDGET = 150;
    uint128 internal constant TOTAL = 160;
    /// The face's own limits, wider than the native ones, so that the native
    /// limits are the ones that bind
    uint128 internal constant FACE_MAX = 1000;
    uint128 internal constant FACE_BUDGET = 2000;
    uint128 internal constant FACE_TOTAL = 3000;

    function setUp() public {
        policy = deployPolicy(address(0xA55E));
        acct = new FaceAcct();
        face = new Face();
        _install(6, SCALE, [FACE_MAX, FACE_BUDGET, FACE_TOTAL], address(0));
    }

    /// The mandate: transfers of the face to PAYEE and x402 authorizations
    /// in it, a budget per day, and a total beside the native budget and the
    /// face's. Installed under the same id again when a proof needs another
    /// face or a predecessor.
    /// @param decimals The face's decimals, the owner's word.
    /// @param unit One unit of such a face in wei; the native limits are CAP, BUDGET and TOTAL of them.
    /// @param faceLimits The face's own cap, budget and total.
    /// @param predecessor The installation whose totals it carries, or none.
    function _install(uint8 decimals, uint256 unit, uint128[3] memory faceLimits, address predecessor) internal {
        ShapedMandate.Totaled memory t;
        t.targets = new address[](2);
        t.selectors = new bytes4[](2);
        (t.targets[0], t.selectors[0]) = (address(face), TRANSFER);
        (t.targets[1], t.selectors[1]) = (address(policy), AgentPolicy.x402Authorize.selector);
        (t.maxValuePerOp, t.budget, t.nativeTotal) =
        (uint128(CAP * unit), uint128(BUDGET * unit), uint128(TOTAL * unit));
        (t.validUntil, t.period) = (UNTIL, DAY);
        t.tokens = new AgentPolicy.TokenCap[](1);
        t.tokens[0] = AgentPolicy.TokenCap(address(face), faceLimits[0], faceLimits[1], FACE_DOMAIN);
        // a token the agent transfers and pays x402 in is paid to a list (#514)
        address[] memory listed = new address[](1);
        listed[0] = PAYEE;
        t.payees = new AgentPolicy.TokenPayees[](1);
        t.payees[0] = AgentPolicy.TokenPayees(address(face), listed);
        t.face = AgentPolicy.NativeFace(address(face), decimals);
        t.tokenTotals = new AgentPolicy.TokenTotal[](1);
        t.tokenTotals[0] = AgentPolicy.TokenTotal(address(face), faceLimits[2]);
        if (predecessor != address(0)) t.carry = AgentPolicy.Predecessor(predecessor, predecessor.codehash, ID, 0);
        bytes memory params = abi.encode(t);
        // drop the struct's own offset word
        assembly ("memory-safe") {
            let len := sub(mload(params), 32)
            params := add(params, 32)
            mstore(params, len)
        }
        acct.install(policy, abi.encodePacked(ID, params));
    }

    /// The mandate again, under the same id: the installation before it ends.
    function _installAgain(uint8 decimals, uint256 unit, uint128[3] memory faceLimits, address predecessor) internal {
        acct.uninstall(policy, ID);
        _install(decimals, unit, faceLimits, predecessor);
    }

    // --- one fixed-shape operation, symbolic amounts only ---

    /// The account's single call, in the day it names; no gas fees, so the
    /// native counts hold the call alone.
    function _op(address target, bytes memory data, uint48 day) internal pure returns (PackedUserOperation memory op) {
        op.callData = abi.encodeWithSelector(
            Kernel.execute.selector, ExecMode.wrap(bytes32(0)), ExecLib.encodeSingle(target, 0, data)
        );
        op.signature = abi.encodePacked(day);
    }

    function _transfer(uint256 amount, uint48 day) internal view returns (PackedUserOperation memory) {
        return _op(address(face), abi.encodeWithSelector(TRANSFER, PAYEE, amount), day);
    }

    /// The registration of an authorization of `amount` to PAYEE, in day P.
    function _x402(uint256 amount) internal view returns (PackedUserOperation memory) {
        return _op(
            address(policy),
            abi.encodeCall(
                AgentPolicy.x402Authorize, (address(face), address(acct), PAYEE, amount, 0, VALID_BEFORE, NONCE)
            ),
            P
        );
    }

    /// One validation as the EntryPoint (v0.7) runs it, as in `BudgetProof`:
    /// a refusal reverts the whole `handleOps`. Returns 1 for refused.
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

    /// Whether the operation, which moves `amount` of the face, was accepted;
    /// an accepted amount is within the native cap, held here for every
    /// operation of the proofs below.
    function _took(PackedUserOperation memory op, uint256 amount) internal returns (bool) {
        if (_validate(op) == 1) return false;
        assert(amount <= CAP);
        return true;
    }

    /// The account's reclaim of the authorization of `amount`; false if it reverted.
    function _reclaim(uint256 amount) internal returns (bool) {
        try acct.reclaim(policy, ID, address(face), PAYEE, amount, VALID_BEFORE, NONCE) {
            return true;
        } catch {
            return false;
        }
    }

    // The counts by their slots, not through the policy's fallback (`PolicySlots`)
    function _faceSpent() internal view returns (uint256) {
        return PolicySlots.tokenSpent(address(policy), address(acct), ID, address(face));
    }

    function _faceTotalSpent() internal view returns (uint256) {
        return PolicySlots.tokenTotalSpent(address(policy), address(acct), ID, address(face));
    }

    function _nativeSpent() internal view returns (uint256) {
        return PolicySlots.nativeSpent(address(policy), address(acct), ID);
    }

    function _nativeTotalSpent() internal view returns (uint256) {
        return PolicySlots.nativeTotalSpent(address(policy), address(acct), ID);
    }

    /// The four counts: the face's of the day and its total, in the face's
    /// units, and the native ones, in wei.
    function _counts(uint256 faceDay, uint256 faceAll, uint256 nativeDay, uint256 nativeAll) internal view {
        assert(_faceSpent() == faceDay);
        assert(_faceTotalSpent() == faceAll);
        assert(_nativeSpent() == nativeDay);
        assert(_nativeTotalSpent() == nativeAll);
    }

    /// The four counts where each face count has its native one beside it,
    /// at `unit` wei for one of the face's units.
    function _countsAt(uint256 unit, uint256 faceDay, uint256 faceAll) internal view {
        _counts(faceDay, faceAll, faceDay * unit, faceAll * unit);
    }

    // --- registration ---

    /// A registration of a symbolic amount: accepted only above zero and
    /// within the native cap per operation, and then booked to all four
    /// counts, the native two at the face's scale; refused, nothing is booked.
    function check_register_oneOp(uint256 amount) public {
        if (_took(_x402(amount), amount)) {
            assert(amount != 0);
            _countsAt(SCALE, amount, amount);
        } else {
            _countsAt(SCALE, 0, 0);
        }
    }

    /// A transfer of the face and then a registration, each of a symbolic
    /// amount and each accepted or refused: the counts are exactly the sum of
    /// what was accepted, so a refused registration leaves the transfer's
    /// charge as it was, and the day's native count is within its budget.
    function check_register_twoOps(uint256 moved, uint256 amount) public {
        // an accepted amount is within the cap, so the sum cannot wrap
        uint256 units = (_took(_transfer(moved, P), moved) ? moved : 0);
        units += (_took(_x402(amount), amount) ? amount : 0);
        _countsAt(SCALE, units, units);
        assert(_nativeSpent() <= BUDGET * SCALE);
    }

    // --- reclaim ---

    /// A transfer and a registration, both accepted, then the authorization
    /// expired and unused: the reclaim returns each count to exactly the
    /// transfer's charge, and a second reclaim is refused and changes nothing.
    function check_reclaim_exactlyOnce(uint256 moved, uint256 amount) public {
        if (!_took(_transfer(moved, P), moved) || !_took(_x402(amount), amount)) return;
        vm.warp(VALID_BEFORE);
        assert(_reclaim(amount));
        _countsAt(SCALE, moved, moved);
        assert(!_reclaim(amount));
        _countsAt(SCALE, moved, moved);
    }

    /// At any second before the authorization's end it can still settle: the
    /// reclaim is refused and the counts hold its charge.
    function check_reclaim_live(uint256 amount, uint256 at) public {
        if (!_took(_x402(amount), amount)) return;
        vm.assume(at < VALID_BEFORE);
        vm.warp(at);
        assert(!_reclaim(amount));
        _countsAt(SCALE, amount, amount);
    }

    /// An authorization the token reports used, which is its answer for a
    /// settled and for a cancelled one: the reclaim is refused and the charge
    /// stays.
    function check_reclaim_settled(uint256 amount) public {
        if (!_took(_x402(amount), amount)) return;
        face.markUsed();
        vm.warp(VALID_BEFORE);
        assert(!_reclaim(amount));
        _countsAt(SCALE, amount, amount);
    }

    /// A registration of day P and a transfer of the next day, both
    /// accepted: the reclaim leaves both counts of the current day at the
    /// transfer's charge and returns the registration's charge to both totals.
    function check_reclaim_earlierPeriod(uint256 amount, uint256 moved) public {
        if (!_took(_x402(amount), amount) || !_took(_transfer(moved, P + 1), moved)) return;
        _countsAt(SCALE, moved, amount + moved);
        vm.warp(uint256(P + 1) * DAY);
        assert(_reclaim(amount));
        _countsAt(SCALE, moved, moved);
    }

    /// Totals carried from a predecessor's symbolic answers, each cut to its
    /// total at the install: a registration is booked on top of them, and its
    /// reclaim returns them exactly to what was carried.
    function check_reclaim_carriedTotals(uint128 carriedNative, uint128 carriedFace, uint256 amount) public {
        FaceTotalsBefore before = new FaceTotalsBefore();
        before.set(carriedNative, carriedFace);
        _installAgain(6, SCALE, [FACE_MAX, FACE_BUDGET, FACE_TOTAL], address(before));
        uint256 nativeStart = carriedNative < TOTAL * SCALE ? carriedNative : TOTAL * SCALE;
        uint256 faceStart = carriedFace < FACE_TOTAL ? carriedFace : FACE_TOTAL;
        _counts(0, faceStart, 0, nativeStart);
        if (!_took(_x402(amount), amount)) return;
        _counts(amount, faceStart + amount, amount * SCALE, nativeStart + amount * SCALE);
        assert(_nativeTotalSpent() <= TOTAL * SCALE);
        vm.warp(VALID_BEFORE);
        assert(_reclaim(amount));
        _counts(0, faceStart, 0, nativeStart);
    }

    /// A registration under an installation that ended, and a transfer under
    /// the one that followed: the reclaim finds no registration and the
    /// counts hold the transfer's charge.
    function check_reclaim_earlierInstallation(uint256 amount, uint256 moved) public {
        if (!_took(_x402(amount), amount)) return;
        _installAgain(6, SCALE, [FACE_MAX, FACE_BUDGET, FACE_TOTAL], address(0));
        if (!_took(_transfer(moved, P), moved)) return;
        vm.warp(VALID_BEFORE);
        assert(!_reclaim(amount));
        _countsAt(SCALE, moved, moved);
    }

    // --- the scale at its two ends ---

    /// The face named with `decimals`, its own limits at the top of their
    /// type: a transfer and a registration, then the reclaim. An amount is
    /// accepted only where its native value is within the native cap, and
    /// both are charged, and the registration given back, at `unit` wei for
    /// one of the face's units.
    function _atScale(uint8 decimals, uint256 unit, uint256 moved, uint256 amount) internal {
        uint128 top = type(uint128).max;
        _installAgain(decimals, unit, [top, top, top], address(0));
        if (!_took(_transfer(moved, P), moved)) return;
        _countsAt(unit, moved, moved);
        if (!_took(_x402(amount), amount)) return;
        _countsAt(unit, moved + amount, moved + amount);
        vm.warp(VALID_BEFORE);
        assert(_reclaim(amount));
        _countsAt(unit, moved, moved);
    }

    /// A face of eighteen decimals: one unit is one wei.
    function check_scale_eighteenDecimals(uint256 moved, uint256 amount) public {
        _atScale(18, 1, moved, amount);
    }

    /// A face of no decimals: one unit is 10^18 wei, the widest scale an
    /// install takes.
    function check_scale_noDecimals(uint256 moved, uint256 amount) public {
        _atScale(0, 1 ether, moved, amount);
    }
}
