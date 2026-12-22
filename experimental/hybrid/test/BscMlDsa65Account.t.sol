// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {MlDsa65AccountTest} from "./MlDsa65Account.t.sol";
import {BscPqVectors} from "./BscPqVectors.sol";
import {BscPqCheck} from "../src/BscPqCheck.sol";
import {ISecondCheck} from "../src/ISecondCheck.sol";

/// The whole way of `MlDsa65AccountTest`, with BNB Smart Chain's ML-DSA-65 precompile in place of the Solidity
/// verifier: the modules ask `BscPqCheck`, which asks the precompile at
/// `0x0000000000000000000000000000000000000071`; the P-256 half is unchanged. The account moves to pairs, the owner's
/// and the agent's operations pass with both signatures and are refused with P-256 alone or another key's
/// ML-DSA-65 signature. The precompile is stood in by a real verifier behind BEP-736's input (`BscPqVectors`), so
/// the gas this test logs is the stand-in's, not BSC's: BSC prices one check at 9,000 gas, and
/// `BscPqCheckTest`'s live test measures what the chain charges.
contract BscMlDsa65AccountTest is MlDsa65AccountTest, BscPqVectors {
    function _mlDsa65Check() internal override returns (ISecondCheck check) {
        check = new BscPqCheck(ML_DSA_65);
        _standInPrecompiles();
    }
}
