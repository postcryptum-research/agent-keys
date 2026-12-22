// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {AgentPolicy} from "../src/AgentPolicy.sol";
import {IAgentPolicy} from "../src/policy/IAgentPolicy.sol";
import {PolicyInstall} from "../src/policy/PolicyInstall.sol";
import {PolicyViews} from "../src/policy/PolicyViews.sol";
import {PolicyRules} from "../src/policy/PolicyRules.sol";
import {Vm} from "forge-std/Vm.sol";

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

/// @dev The four counters the proofs read (`BudgetProof.t.sol`,
/// `VenueCallProof.t.sol`), read from the policy's storage by their slots,
/// as `PolicyViews` reads them, without a call. Through the policy a read is
/// the fallback's DELEGATECALL into `PolicyViews` and its answer copied
/// back, which the prover runs as well, with each symbolic word: a proof
/// that has to find a counterexample did not finish in an hour that way.
/// `PolicyFuzzTotals` holds each reader equal to its view after every
/// operation. The layout is `PolicyStorage.Layout` at slot 0: `configs` its
/// first mapping, `tokens` its fourth and `tokenPeriod` its seventh, each
/// keyed `[key][account]`.
library PolicySlots {
    Vm private constant VM = Vm(address(uint160(uint256(keccak256("hevm cheat code")))));
    uint256 private constant CONFIGS = 0;
    uint256 private constant TOKENS = 3;
    uint256 private constant TOKEN_PERIOD = 6;

    /// The first slot of `layout[key][account]`, the mapping at `place`.
    function _at(bytes32 key, address account, uint256 place) private pure returns (uint256) {
        return uint256(keccak256(abi.encode(account, keccak256(abi.encode(key, place)))));
    }

    /// A word of the policy's storage, `offset` slots past `slot`.
    function _load(address policy, uint256 slot, uint256 offset) private view returns (uint256) {
        // as the compiler adds a struct's member to its slot: no check, so no branch for a prover
        unchecked {
            return uint256(VM.load(policy, bytes32(slot + offset)));
        }
    }

    /// The current mandate key: the id and its epoch, `Config`'s first slot, bits 48 to 79.
    function _mandate(address policy, address account, bytes32 id) private view returns (bytes32) {
        return PolicyRules.mandate(id, uint32(_load(policy, _at(id, account, CONFIGS), 0) >> 48));
    }

    /// `configs(account, id)`'s `spent`: `Config`'s second slot, its high 128 bits.
    function nativeSpent(address policy, address account, bytes32 id) internal view returns (uint128) {
        return uint128(_load(policy, _at(id, account, CONFIGS), 1) >> 128);
    }

    /// `total(account, id)`'s `totalSpent`: `Config`'s fourth slot, its high
    /// 128 bits, and 0 without `hasTotal` (the third slot, bit 136).
    function nativeTotalSpent(address policy, address account, bytes32 id) internal view returns (uint128) {
        uint256 c = _at(id, account, CONFIGS);
        if ((_load(policy, c, 2) >> 136) & 1 == 0) return 0;
        return uint128(_load(policy, c, 3) >> 128);
    }

    /// `tokenLimit(account, id, token).spent`: `TokenLimit`'s second slot, its low 128 bits.
    function tokenSpent(address policy, address account, bytes32 id, address token) internal view returns (uint128) {
        bytes32 key = keccak256(abi.encode(_mandate(policy, account, id), token));
        return uint128(_load(policy, _at(key, account, TOKENS), 1));
    }

    /// `tokenTotal(account, id, token)`'s `totalSpent`: `TokenWindow`'s second slot, its low 128 bits.
    function tokenTotalSpent(address policy, address account, bytes32 id, address token)
        internal
        view
        returns (uint128)
    {
        bytes32 key = keccak256(abi.encode(_mandate(policy, account, id), token));
        return uint128(_load(policy, _at(key, account, TOKEN_PERIOD), 1));
    }
}
