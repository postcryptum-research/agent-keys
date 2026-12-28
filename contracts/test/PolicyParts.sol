// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {AgentPolicy} from "../src/AgentPolicy.sol";
import {IAgentPolicy} from "../src/policy/IAgentPolicy.sol";
import {PolicyInstall} from "../src/policy/PolicyInstall.sol";
import {PolicyRecords} from "../src/policy/PolicyRecords.sol";
import {PolicyViews} from "../src/policy/PolicyViews.sol";
import {PolicyRules} from "../src/policy/PolicyRules.sol";
import {SafeNonceAssert} from "../src/SafeNonceAssert.sol";
import {Vm} from "forge-std/Vm.sol";

/// @dev A policy as the deploy script makes one: its three fixed parts
/// first, then the policy with each part's address and code hash. Read
/// through `IAgentPolicy`, the whole interface at the policy's address. A test
/// that names an address for the SafeNonceAssert and puts nothing there gets
/// its code there: the policy refuses an address without code (#717).
/// @param nonceAssert The SafeNonceAssert the policy pairs Safe transactions with.
/// @return The policy.
function deployPolicy(address nonceAssert) returns (IAgentPolicy) {
    if (nonceAssert.code.length == 0) {
        Vm(address(uint160(uint256(keccak256("hevm cheat code"))))).etch(nonceAssert, type(SafeNonceAssert).runtimeCode);
    }
    address install = address(new PolicyInstall());
    address views = address(new PolicyViews());
    address records = address(new PolicyRecords());
    return IAgentPolicy(
        address(
            new AgentPolicy(nonceAssert, install, install.codehash, views, views.codehash, records, records.codehash)
        )
    );
}

/// @dev `data` with every occurrence of `from`'s twenty bytes made `to`'s:
/// an operation or a mandate for a second policy, whose address stands where
/// the first's did (the differentials of `PolicyFuzz.t.sol` and
/// `TradingFuzz.t.sol`).
/// @param data The bytes.
/// @param from The address to replace.
/// @param to The address to put in its place.
/// @return out A copy of `data`, swapped.
function swapped(bytes memory data, address from, address to) pure returns (bytes memory out) {
    out = bytes.concat(data);
    bytes20 f = bytes20(from);
    bytes20 t = bytes20(to);
    for (uint256 i; i + 20 <= out.length; i++) {
        bool here = true;
        for (uint256 k; k < 20 && here; k++) {
            here = out[i + k] == f[k];
        }
        if (!here) continue;
        for (uint256 k; k < 20; k++) {
            out[i + k] = t[k];
        }
        i += 19;
    }
}

/// @dev The policy as commit `8a611f58662767b34697f1e6ab0829e7a34f6e84`
/// (#534) builds it with `contracts/foundry.toml`, with that commit's
/// `PolicyInstall` and `PolicyViews`, from their creation codes in
/// `test/vectors`: the policy before its records were divided out (#251,
/// the third step), which registered x402 authorizations and orders and
/// reclaimed an authorization in its own code.
/// @param nonceAssert The SafeNonceAssert the policy pairs Safe transactions with.
/// @return The policy.
function deployPolicyBeforeRecords(address nonceAssert) returns (IAgentPolicy) {
    address install = _fromVector("policy-install", "");
    address views = _fromVector("policy-views", "");
    return IAgentPolicy(
        _fromVector("agent-policy", abi.encode(nonceAssert, install, install.codehash, views, views.codehash))
    );
}

/// @dev A contract created from a creation code of `test/vectors`, as #534 built it.
function _fromVector(string memory name, bytes memory args) returns (address made) {
    Vm vm = Vm(address(uint160(uint256(keccak256("hevm cheat code")))));
    bytes memory creation = abi.encodePacked(
        vm.parseBytes(
            vm.readFile(string.concat("test/vectors/", name, "-8a611f58662767b34697f1e6ab0829e7a34f6e84-initcode.hex"))
        ),
        args
    );
    assembly {
        made := create(0, add(creation, 0x20), mload(creation))
    }
    require(made.code.length != 0, "a vector did not deploy");
}

/// @dev An allow-list entry as install writes it for a plain call to a target
/// the mandate limits nothing on: kind 1, `unlimited`. What a test writes
/// into the policy's storage to have only the rule it asks about refuse.
bytes32 constant PLAIN_ENTRY = bytes32(uint256(0x0101));

/// @dev The four counters the proofs read (`BudgetProof.t.sol`,
/// `VenueCallProof.t.sol`), read from the policy's storage by their slots,
/// as `PolicyViews` reads them, without a call. Through the policy a read is
/// the fallback's DELEGATECALL into `PolicyViews` and its answer copied
/// back, which the prover runs as well, with each symbolic word: a proof
/// that has to find a counterexample did not finish in an hour that way.
/// `PolicyFuzzTotals` holds each reader equal to its view after every
/// operation. The layout is `PolicyStorage.Layout` at slot 0: `configs` its
/// first mapping, `tokens` its fourth and `tokenTotals` its seventh, each
/// keyed `[key][account]`.
library PolicySlots {
    Vm private constant VM = Vm(address(uint160(uint256(keccak256("hevm cheat code")))));
    uint256 private constant CONFIGS = 0;
    uint256 private constant TOKENS = 3;
    uint256 private constant TOKEN_TOTALS = 6;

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

    /// `tokenLimit(account, id, token).spent`: `TokenState`'s second slot, its low 128 bits.
    function tokenSpent(address policy, address account, bytes32 id, address token) internal view returns (uint128) {
        bytes32 key = keccak256(abi.encode(_mandate(policy, account, id), token));
        return uint128(_load(policy, _at(key, account, TOKENS), 1));
    }

    /// `tokenTotal(account, id, token)`'s `totalSpent`: `TotalState`'s one slot, its high 128 bits.
    function tokenTotalSpent(address policy, address account, bytes32 id, address token)
        internal
        view
        returns (uint128)
    {
        bytes32 key = keccak256(abi.encode(_mandate(policy, account, id), token));
        return uint128(_load(policy, _at(key, account, TOKEN_TOTALS), 0) >> 128);
    }
}
