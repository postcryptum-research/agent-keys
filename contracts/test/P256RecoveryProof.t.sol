// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {P256Validator} from "../src/P256Validator.sol";
import {P256ValidatorProof, Account} from "./P256ValidatorProof.t.sol";
import {deployed} from "./Deployed.sol";

/// The cold recovery key, `P256RecoveryValidator`, proven with Kontrol and
/// Halmos (#663, item C): every statement of `P256ValidatorProof.t.sol`, on
/// this contract's own code, and one that differs:
///
/// - `check_erc1271`: a request to vouch for a signature is refused, whatever
///   the key, the signature and the precompile's answer.
contract P256RecoveryProof is P256ValidatorProof {
    function setUp() public virtual override {
        validator = P256Validator(deployed("P256RecoveryValidator"));
        account = new Account();
        other = new Account();
        _placePrecompile();
    }

    function check_erc1271(bytes32 x, bytes32 y, address sender, bytes32 hash, bytes32 r, bytes32 s, bool yes)
        public
        virtual
        override
    {
        _hold(account, x, y);
        _precompileAccepts(yes, hash, r, s, x, y);
        assert(account.ask(validator, sender, hash, abi.encodePacked(r, s)) == bytes4(0xffffffff));
        _precompileAcceptsAnything();
        assert(account.ask(validator, sender, hash, abi.encodePacked(r, s)) == bytes4(0xffffffff));
    }
}
