// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {BudgetProof} from "./BudgetProof.t.sol";
import {ExecMode} from "kernel/src/types/Types.sol";
// The copy Kernel v3.3 executes with (its ExecLib imports `solady/` under
// Kernel's own remapping, foundry.toml), and the repository's newer one.
import {LibERC7579 as AccountCopy} from "kernel/lib/solady/src/accounts/LibERC7579.sol";
import {LibERC7579 as RepositoryCopy} from "solady/accounts/LibERC7579.sol";

/// The policy reads a batch with the decoder the account executes it with:
/// `AgentPolicy.sol` imports `LibERC7579` from Kernel's pinned Solady, not
/// from the repository's newer copy. The faithfulness proofs
/// (`BudgetProof.check_faithful_*`) rest on it: they replay the judged call
/// through Kernel's `ExecLib`, which decodes with that same copy (#286).
///
/// The two copies decode a well-formed batch alike. They part on a batch
/// whose length word lies past the end of `executionData`: the account's
/// copy reads the word from beyond and goes on, the repository's reverts
/// with `DecodingError()`. On that batch the policy returns its refusal
/// (its own bound on the pointer array, after the decoder); with the
/// repository's copy imported it would revert inside the decoder, and
/// `test_policyDecodesWithTheAccountsCopy` fails. `test_theCopiesPart`
/// holds that the batch still tells the two copies apart, so the first test
/// cannot pass for a reason other than the import.
contract DecoderPin is BudgetProof {
    /// `executionData` of 32 bytes: the offset of the pointer array, 0x20,
    /// and nothing at that offset.
    function _lengthPastTheEnd() internal pure returns (bytes memory) {
        return abi.encode(uint256(0x20));
    }

    function decodeWithAccountCopy(bytes calldata executionData) external pure returns (uint256) {
        return AccountCopy.decodeBatch(executionData).length;
    }

    function decodeWithRepositoryCopy(bytes calldata executionData) external pure returns (uint256) {
        return RepositoryCopy.decodeBatch(executionData).length;
    }

    function test_theCopiesPart() public {
        // past the end of the calldata the word reads as 0: an empty batch
        require(this.decodeWithAccountCopy(_lengthPastTheEnd()) == 0, "the account's copy decodes it");
        vm.expectRevert(bytes4(0xba597e7e)); // DecodingError()
        this.decodeWithRepositoryCopy(_lengthPastTheEnd());
    }

    function test_policyDecodesWithTheAccountsCopy() public {
        // CALLTYPE_BATCH in the mode's first byte, default exec type
        uint256 r = acct.validate(policy, ID, _op(ExecMode.wrap(bytes32(uint256(1) << 248)), _lengthPastTheEnd()));
        require(r == 1, "refused, without a revert in the decoder");
    }
}
