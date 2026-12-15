// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {SlhDsaArcCheck} from "../src/SlhDsaArcCheck.sol";
import {SlhDsaVectors} from "./SlhDsaVectors.sol";

/// A precompile that reverts, and ones that answer something other than one boolean word.
contract Reverts {
    fallback() external {
        revert("no");
    }
}

contract AnswersTwo {
    fallback(bytes calldata) external returns (bytes memory) {
        return abi.encode(uint256(2));
    }
}

contract AnswersTwoWords {
    fallback(bytes calldata) external returns (bytes memory) {
        return abi.encode(true, true);
    }
}

/// The SLH-DSA second check through Arc's precompile: what it asks the precompile, what it takes as yes,
/// and what it refuses without asking. Arc's own precompile answers for the same vectors in
/// script/slhdsa-arc.sh.
contract SlhDsaArcTest is SlhDsaVectors {
    SlhDsaArcCheck internal check;
    bytes32 internal constant DIGEST = keccak256("an operation's hash, signed with SLH-DSA");
    bytes4 internal constant VERIFY = bytes4(keccak256("verifySlhDsaSha2128s(bytes,bytes,bytes)"));

    function setUp() public {
        check = new SlhDsaArcCheck();
        _standInPrecompile();
    }

    function test_aStandardSignersSignatureVerifies() public {
        assertTrue(check.verify(DIGEST, _slhKey("alice"), _slhSig("alice", DIGEST)));
        assertTrue(check.verify(DIGEST, _slhKey("bob"), _slhSig("bob", DIGEST)));
    }

    /// The precompile is asked with the 32-byte hash as the message, the key and the signature as given,
    /// in that order: the encoding Circle's interface declares.
    function test_thePrecompileIsAskedWithTheHashAsTheMessage() public {
        bytes memory key = _slhKey("alice");
        bytes memory sig = _slhSig("alice", DIGEST);
        vm.expectCall(PQ_PRECOMPILE, abi.encodeWithSelector(VERIFY, key, abi.encodePacked(DIGEST), sig), 1);
        assertTrue(check.verify(DIGEST, key, sig));
    }

    function test_anotherHashKeyOrSignatureIsRefused() public {
        bytes memory key = _slhKey("alice");
        bytes memory sig = _slhSig("alice", DIGEST);
        assertFalse(check.verify(keccak256("another"), key, sig), "another hash");
        assertFalse(check.verify(DIGEST, _slhKey("bob"), sig), "another key");
        assertFalse(check.verify(DIGEST, key, _slhSig("bob", DIGEST)), "another key's signature");
        // one bit changed, in the signature or in the key, is not what the signer made
        for (uint256 i; i < 7856; i += 1201) {
            bytes memory s = bytes.concat(sig);
            s[i] ^= 0x01;
            assertFalse(check.verify(DIGEST, key, s), "a bit of the signature changed");
        }
        for (uint256 i; i < 32; i += 7) {
            bytes memory k = bytes.concat(key);
            k[i] ^= 0x01;
            assertFalse(check.verify(DIGEST, k, sig), "a bit of the key changed");
        }
    }

    /// A key or a signature of another length is refused before the precompile is asked.
    function test_malformedInputsAreRefusedWithoutAsking() public {
        bytes memory key = _slhKey("alice");
        bytes memory sig = _slhSig("alice", DIGEST);
        vm.expectCall(PQ_PRECOMPILE, abi.encodePacked(VERIFY), 0);
        assertFalse(check.verify(DIGEST, _slice(key, 31), sig), "a short key");
        assertFalse(check.verify(DIGEST, bytes.concat(key, hex"00"), sig), "a long key");
        assertFalse(check.verify(DIGEST, key, _slice(sig, 7855)), "a short signature");
        assertFalse(check.verify(DIGEST, key, bytes.concat(sig, hex"00")), "a long signature");
        assertFalse(check.verify(DIGEST, "", ""), "nothing");
    }

    /// Where there is no precompile, as on every chain but Arc, the check answers false: it never
    /// accepts there. So too where the address holds code that is not the precompile, as Arc's own
    /// placeholder byte is.
    function test_withoutThePrecompileItAnswersFalse() public {
        // replacing a real precompile's code changes nothing: this case exists only with the stand-in
        vm.skip(realPrecompile);
        bytes memory key = _slhKey("alice");
        bytes memory sig = _slhSig("alice", DIGEST);
        vm.etch(PQ_PRECOMPILE, "");
        assertFalse(check.verify(DIGEST, key, sig), "no code at the address");
        vm.etch(PQ_PRECOMPILE, hex"01");
        assertFalse(check.verify(DIGEST, key, sig), "a placeholder byte that is not the precompile");
    }

    /// Only one word that is exactly 1 is yes: a revert, a 2, or two words are no, and none reverts.
    function test_anAnswerOtherThanOneBooleanIsFalse() public {
        vm.skip(realPrecompile);
        bytes memory key = _slhKey("alice");
        bytes memory sig = _slhSig("alice", DIGEST);
        vm.etch(PQ_PRECOMPILE, type(Reverts).runtimeCode);
        assertFalse(check.verify(DIGEST, key, sig), "the precompile reverts");
        vm.etch(PQ_PRECOMPILE, type(AnswersTwo).runtimeCode);
        assertFalse(check.verify(DIGEST, key, sig), "it answers 2");
        vm.etch(PQ_PRECOMPILE, type(AnswersTwoWords).runtimeCode);
        assertFalse(check.verify(DIGEST, key, sig), "it answers two words");
    }

    function _slice(bytes memory b, uint256 len) private pure returns (bytes memory out) {
        out = new bytes(len);
        for (uint256 i; i < len; ++i) {
            out[i] = b[i];
        }
    }
}
