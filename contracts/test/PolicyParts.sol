// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {AgentPolicy} from "../src/AgentPolicy.sol";
import {IAgentPolicy} from "../src/policy/IAgentPolicy.sol";
import {PolicyInstall} from "../src/policy/PolicyInstall.sol";
import {PolicyViews} from "../src/policy/PolicyViews.sol";

/// @dev A policy as the deploy script makes one: its two fixed parts first,
/// then the policy with each part's address and code hash. Read through
/// `IAgentPolicy`, the whole interface at the policy's address.
/// @param nonceAssert The SafeNonceAssert the policy pairs Safe transactions with.
/// @return The policy.
function deployPolicy(address nonceAssert) returns (IAgentPolicy) {
    address install = address(new PolicyInstall());
    address views = address(new PolicyViews());
    return IAgentPolicy(address(new AgentPolicy(nonceAssert, install, install.codehash, views, views.codehash)));
}
