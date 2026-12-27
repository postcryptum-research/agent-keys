// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {AgentPolicy} from "../src/AgentPolicy.sol";

/// The twelve-word form of a mandate (issue #251): a seven- or eight-word
/// mandate with a shape judge pinned, which every mandate with a Safe
/// transaction or a batch on its allow-list needs.
library ShapedMandate {
    /// The head parameters of the shorter forms.
    struct Head {
        address[] targets;
        bytes4[] selectors;
        uint128 maxValuePerOp;
        uint128 budget;
        uint48 validUntil;
        AgentPolicy.TokenCap[] tokens;
        uint48 validAfter;
        AgentPolicy.TokenPayees[] payees;
    }

    /// @dev `params` (after the permission id) in the seven- or eight-word
    /// form, re-encoded in the twelve-word form with `judge` pinned at its
    /// present code, and no budget period.
    function shaped(bytes memory params, address judge) internal view returns (bytes memory) {
        return periodic(params, judge, 0);
    }

    /// @dev The same with a budget per `period` (0 for none): every count is
    /// then of the period an operation names.
    function periodic(bytes memory params, address judge, uint32 period) internal view returns (bytes memory) {
        Head memory h = _head(params);
        AgentPolicy.ShapeJudge[] memory shapes = new AgentPolicy.ShapeJudge[](1);
        shapes[0] = AgentPolicy.ShapeJudge(judge, judge.codehash);
        return abi.encode(
            h.targets,
            h.selectors,
            h.maxValuePerOp,
            h.budget,
            h.validUntil,
            h.tokens,
            h.validAfter,
            h.payees,
            period,
            new AgentPolicy.Venue[](0),
            new AgentPolicy.IdCap[](0),
            shapes
        );
    }

    /// The eighteen-word form's parameters, as one struct: `abi.encode` of
    /// it is an offset word and then the parameters' own encoding.
    struct Carrying {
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

    /// @dev `params` in the seven- or eight-word form, re-encoded in the
    /// eighteen-word form (#287): `judge` pinned as in `shaped`, no period, no
    /// native face, and `carry` the installation whose spent amounts it
    /// starts from.
    function carrying(bytes memory params, address judge, AgentPolicy.Predecessor memory carry)
        internal
        view
        returns (bytes memory encoded)
    {
        Head memory h = _head(params);
        Carrying memory c;
        (c.targets, c.selectors, c.maxValuePerOp, c.budget) = (h.targets, h.selectors, h.maxValuePerOp, h.budget);
        (c.validUntil, c.tokens, c.validAfter, c.payees) = (h.validUntil, h.tokens, h.validAfter, h.payees);
        c.shapes = new AgentPolicy.ShapeJudge[](1);
        c.shapes[0] = AgentPolicy.ShapeJudge(judge, judge.codehash);
        c.carry = carry;
        encoded = abi.encode(c);
        // drop the struct's own offset word
        assembly ("memory-safe") {
            let len := sub(mload(encoded), 32)
            encoded := add(encoded, 32)
            mstore(encoded, len)
        }
    }

    /// The twenty-one-word form's parameters (#470), as one struct.
    struct Totaled {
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
        uint128 nativeTotal;
        AgentPolicy.TokenTotal[] tokenTotals;
        AgentPolicy.IdTotal[] idTotals;
    }

    /// @dev `params` in the seven- or eight-word form, re-encoded in the
    /// twenty-one-word form (#470): `judge` pinned as in `shaped`, a budget
    /// per `period`, a native total, and a total for `token` (one of its
    /// limited tokens); `carry` the predecessor, or none with its words zero.
    function totaled(
        bytes memory params,
        address judge,
        uint32 period,
        AgentPolicy.Predecessor memory carry,
        uint128 nativeTotal,
        address token,
        uint128 tokenTotal
    ) internal view returns (bytes memory encoded) {
        Head memory h = _head(params);
        Totaled memory t;
        (t.targets, t.selectors, t.maxValuePerOp, t.budget) = (h.targets, h.selectors, h.maxValuePerOp, h.budget);
        (t.validUntil, t.tokens, t.validAfter, t.payees) = (h.validUntil, h.tokens, h.validAfter, h.payees);
        t.shapes = new AgentPolicy.ShapeJudge[](1);
        t.shapes[0] = AgentPolicy.ShapeJudge(judge, judge.codehash);
        (t.period, t.carry, t.nativeTotal) = (period, carry, nativeTotal);
        t.tokenTotals = new AgentPolicy.TokenTotal[](1);
        t.tokenTotals[0] = AgentPolicy.TokenTotal(token, tokenTotal);
        encoded = abi.encode(t);
        // drop the struct's own offset word
        assembly ("memory-safe") {
            let len := sub(mload(encoded), 32)
            encoded := add(encoded, 32)
            mstore(encoded, len)
        }
    }

    function _head(bytes memory params) private pure returns (Head memory h) {
        uint256 first;
        assembly ("memory-safe") {
            first := mload(add(params, 0x20))
        }
        require(first == 7 * 32 || first == 8 * 32, "a seven- or eight-word mandate");
        // the seven head words both forms start with
        (h.targets, h.selectors, h.maxValuePerOp, h.budget, h.validUntil, h.tokens, h.validAfter) = abi.decode(
            params, (address[], bytes4[], uint128, uint128, uint48, AgentPolicy.TokenCap[], uint48)
        );
        // the eighth on its own, as the policy's install reads it
        if (first == 8 * 32) {
            (,,,,,,, h.payees) = abi.decode(
                params, (address[], bytes4[], uint128, uint128, uint48, AgentPolicy.TokenCap[], uint48, AgentPolicy.TokenPayees[])
            );
        }
    }
}
