// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {Vm} from "forge-std/Vm.sol";

// This project's contracts, for a test, as they are deployed. `foundry.toml`
// compiles the contracts through solc's IR and the tests without it, so `new`
// in a test makes code that no chain has. Each function here takes a
// contract's code from the first of the two builds. The provers know no build:
// for them `scripts/deployed-code.py` writes this file with the same code in it.

/// @dev A contract's creation code, as it is deployed.
/// @param name The contract, which is alone in a file of its name.
/// @return The creation code, without constructor arguments.
function creationOf(string memory name) view returns (bytes memory) {
    // the third part is the compiler profile: `default` is what `foundry.toml` sets first
    return
        Vm(address(uint160(uint256(keccak256("hevm cheat code")))))
            .getCode(string.concat(name, ".sol:", name, ":default"));
}

/// @dev Creates a contract whose constructor takes no argument.
/// @param name The contract.
/// @return Its address.
function deployed(string memory name) returns (address) {
    return deployed(name, "");
}

/// @dev Creates a contract. A constructor that reverts reverts here, for the same reason.
/// @param name The contract.
/// @param args Its constructor's arguments, encoded.
/// @return made Its address.
function deployed(string memory name, bytes memory args) returns (address made) {
    uint256 free;
    assembly ("memory-safe") {
        free := mload(0x40)
    }
    bytes memory creation = bytes.concat(creationOf(name), args);
    assembly ("memory-safe") {
        made := create(0, add(creation, 0x20), mload(creation))
        if iszero(made) {
            returndatacopy(0, 0, returndatasize())
            revert(0, returndatasize())
        }
        // the memory is free again, as after `new`: gas that a test measures next does not pay for it
        mstore(0x40, free)
    }
}
