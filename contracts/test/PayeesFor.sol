// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {Vm} from "forge-std/Vm.sol";

import {AgentPolicy} from "../src/AgentPolicy.sol";

/// The payee lists a test mandate gives its tokens (#514): a token the agent
/// transfers (`transfer`, `transferFrom`) or pays x402 in is paid to a list,
/// since the policy installs no open one, and the tests pay these addresses.
library PayeesFor {
    Vm private constant VM = Vm(address(uint160(uint256(keccak256("hevm cheat code")))));
    bytes4 internal constant TRANSFER = 0xa9059cbb;
    bytes4 internal constant TRANSFER_FROM = 0x23b872dd;

    /// The addresses the tests pay a token to: forge-std's `makeAddr` of
    /// five names, and four short ones.
    function testPayees() internal pure returns (address[] memory p) {
        p = new address[](9);
        p[0] = VM.addr(uint256(keccak256(abi.encodePacked("recipient"))));
        p[1] = VM.addr(uint256(keccak256(abi.encodePacked("someone"))));
        p[2] = VM.addr(uint256(keccak256(abi.encodePacked("payee"))));
        p[3] = VM.addr(uint256(keccak256(abi.encodePacked("spender"))));
        p[4] = VM.addr(uint256(keccak256(abi.encodePacked("other spender"))));
        (p[5], p[6], p[7], p[8]) = (address(0xBEEF), address(0xCAFE), address(0xB0B), address(0x1001));
    }

    /// A list of `testPayees` for each capped token the mandate reaches by a
    /// transfer or x402.
    function reached(address[] memory targets, bytes4[] memory selectors, AgentPolicy.TokenCap[] memory caps)
        internal
        pure
        returns (AgentPolicy.TokenPayees[] memory)
    {
        return reachedBy(targets, selectors, caps, testPayees());
    }

    /// The same with one payee, `payee`, for a test whose install writes
    /// few slots.
    function reachedTo(address[] memory targets, bytes4[] memory selectors, AgentPolicy.TokenCap[] memory caps, address payee)
        internal
        pure
        returns (AgentPolicy.TokenPayees[] memory)
    {
        address[] memory one = new address[](1);
        one[0] = payee;
        return reachedBy(targets, selectors, caps, one);
    }

    /// A list of `payees` for each capped token the mandate reaches by a
    /// transfer or x402.
    function reachedBy(
        address[] memory targets,
        bytes4[] memory selectors,
        AgentPolicy.TokenCap[] memory caps,
        address[] memory payees
    ) internal pure returns (AgentPolicy.TokenPayees[] memory lists) {
        lists = new AgentPolicy.TokenPayees[](caps.length);
        uint256 n;
        for (uint256 i; i < caps.length; i++) {
            bool reach = caps[i].domainSeparator != 0;
            for (uint256 j; j < targets.length; j++) {
                if (targets[j] == caps[i].token && (selectors[j] == TRANSFER || selectors[j] == TRANSFER_FROM)) {
                    reach = true;
                }
            }
            if (reach) lists[n++] = AgentPolicy.TokenPayees(caps[i].token, payees);
        }
        assembly ("memory-safe") {
            mstore(lists, n)
        }
    }
}
