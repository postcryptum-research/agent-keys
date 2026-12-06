// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {Test, Vm} from "forge-std/Test.sol";
import {LeanSphincsCheck} from "../src/LeanSphincsCheck.sol";
import {ILeanSphincsSigner} from "./ILeanSphincsSigner.sol";

/// leanSPHINCS as the hybrid's second scheme: the verifier written here, against the test
/// vectors of the repository that fixes the scheme (`third_party/README.md`).
contract LeanSphincsTest is Test {
    string internal constant CASES = "third_party/ethereum-ethlib/tests/cryptography/sphincs/";

    LeanSphincsCheck internal check;
    ILeanSphincsSigner internal signer;

    function setUp() public {
        check = new LeanSphincsCheck();
        signer = ILeanSphincsSigner(deployCode("LeanSphincsSigner.sol:LeanSphincsSigner"));
    }

    // --- the vectors' files: yaml of `name: '0x…'` lines and one `output:` line ---

    /// The value of the line that starts with `name`, without its quotes; empty if there is none.
    function _field(string memory file, string memory name) internal pure returns (string memory) {
        string[] memory lines = vm.split(file, "\n");
        for (uint256 i; i < lines.length; ++i) {
            string memory line = vm.trim(lines[i]);
            if (vm.indexOf(line, string.concat(name, ":")) == 0) {
                string memory value = vm.trim(vm.replace(line, string.concat(name, ":"), ""));
                return vm.replace(value, "'", "");
            }
        }
        return "";
    }

    function _case(string memory group, string memory name) internal view returns (string memory) {
        return vm.readFile(string.concat(CASES, group, "/", name, "/data.yaml"));
    }

    // --- verification ---

    /// Every verification vector of the specification's repository: its three valid signatures
    /// are accepted, and each of the others is refused. A vector whose message is not 32 bytes
    /// cannot be put to this check, which takes a hash.
    function test_vectors_everyVerificationCaseOfTheSpecification() public view {
        Vm.DirEntry[] memory entries = vm.readDir(string.concat(CASES, "verify"));
        uint256 accepted;
        uint256 refused;
        for (uint256 i; i < entries.length; ++i) {
            if (!entries[i].isDir) continue;
            string memory file = vm.readFile(string.concat(entries[i].path, "/data.yaml"));
            bytes memory message = vm.parseBytes(_field(file, "message"));
            if (message.length != 32) continue;
            bool valid = keccak256(bytes(_field(file, "output"))) == keccak256("true");
            bool answer = check.verify(
                bytes32(message), vm.parseBytes(_field(file, "public_key")), vm.parseBytes(_field(file, "signature"))
            );
            assertEq(answer, valid, entries[i].path);
            if (valid) ++accepted;
            else ++refused;
        }
        assertEq(accepted, 3, "valid cases");
        assertEq(refused, 22, "cases to refuse");
    }

    // --- the tests' signer against the specification's known answers ---

    /// The key of the known seed, and of the zero seed: the bytes the specification's vectors give.
    function test_knownAnswer_theSignerMakesTheSpecificationsKeys() public view {
        string[2] memory cases = ["key_gen_known_answer", "key_gen_zero_seed"];
        for (uint256 i; i < cases.length; ++i) {
            string memory file = _case("key_gen", cases[i]);
            bytes32 seed = bytes32(vm.parseBytes(_field(file, "seed")));
            assertEq(signer.publicKey(seed), bytes32(vm.parseBytes(_field(file, "output"))), cases[i]);
        }
    }

    /// The signature of the known message under the known seed is the specification's, byte for
    /// byte: 7740 bytes that an independent implementation also produced. So every hash of key
    /// generation and of signing is the scheme's, and the check accepts what this signer makes.
    function test_knownAnswer_theSignerMakesTheSpecificationsSignature() public view {
        string memory file = _case("sign", "sign_known_answer");
        bytes32 seed = bytes32(vm.parseBytes(_field(file, "seed")));
        bytes32 message = bytes32(vm.parseBytes(_field(file, "message")));
        bytes memory signature = signer.sign(seed, message);
        assertEq(signature.length, 7740);
        assertEq(keccak256(signature), keccak256(vm.parseBytes(_field(file, "output"))), "the same 7740 bytes");
    }

    // --- a signer outside the EVM ---

    /// A key and a signature made outside the EVM, by the signer in Rust (`signer/`), of the seed
    /// of bytes 1 to 32: the check accepts the signature and refuses it for another message, and
    /// the two files are byte for byte what the tests' signer makes of the same seed and message.
    function test_aSignatureMadeOutsideTheEvmIsAccepted() public view {
        bytes32 seed = 0x0102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f20;
        bytes32 message = keccak256("a message signed outside the EVM");
        bytes memory publicKey = vm.parseBytes(vm.trim(vm.readFile("test/vectors/leansphincs/outside.pub")));
        bytes memory signature = vm.parseBytes(vm.trim(vm.readFile("test/vectors/leansphincs/outside.sig")));

        assertTrue(check.verify(message, publicKey, signature), "the check accepts it");
        assertFalse(check.verify(keccak256("another message"), publicKey, signature), "another message");
        assertEq(bytes32(publicKey), signer.publicKey(seed), "the same key");
        assertEq(keccak256(signature), keccak256(signer.sign(seed, message)), "the same 7740 bytes");
    }

    // --- the check's own rules ---

    function _knownAnswer() internal view returns (bytes32 message, bytes memory publicKey, bytes memory signature) {
        string memory file = _case("verify", "verify_valid_known_answer");
        message = bytes32(vm.parseBytes(_field(file, "message")));
        publicKey = vm.parseBytes(_field(file, "public_key"));
        signature = vm.parseBytes(_field(file, "signature"));
    }

    /// A key of 32 bytes and a signature of 7740, and nothing else.
    function test_check_holdsTheTwoLengths() public view {
        (bytes32 message, bytes memory publicKey, bytes memory signature) = _knownAnswer();
        assertTrue(check.verify(message, publicKey, signature));
        assertFalse(check.verify(message, bytes.concat(publicKey, hex"00"), signature));
        assertFalse(check.verify(message, hex"", signature));
        assertFalse(check.verify(message, publicKey, bytes.concat(signature, hex"00")));
        assertFalse(check.verify(message, publicKey, hex""));
    }

    /// One bit changed anywhere in the key or the signature, or another message: refused.
    function testFuzz_aFlippedBitIsRefused(uint256 where, uint8 bit) public view {
        (bytes32 message, bytes memory publicKey, bytes memory signature) = _knownAnswer();
        where = bound(where, 0, 32 + 7740 - 1);
        bytes1 mask = bytes1(uint8(1) << (bit % 8));
        if (where < 32) publicKey[where] ^= mask;
        else signature[where - 32] ^= mask;
        assertFalse(check.verify(message, publicKey, signature));
    }

    function testFuzz_anotherMessageIsRefused(bytes32 other) public view {
        (bytes32 message, bytes memory publicKey, bytes memory signature) = _knownAnswer();
        vm.assume(other != message);
        assertFalse(check.verify(other, publicKey, signature));
    }

    /// The codeword rule, layer by layer. A one-time signature opens each chain at the position
    /// its digit names, and anyone can hash a chain further on. What stops a forgery from a
    /// signature is that the digits must sum to 128: no codeword is above another in every digit.
    /// The tests' signer makes a signature whose hashes all fit together but whose counter, on
    /// one layer, gives digits of another sum. Only that rule refuses it.
    function test_check_refusesACounterThatMakesNoCodeword() public view {
        bytes32 seed = keccak256("a key");
        bytes32 message = keccak256("a message");
        bytes memory publicKey = bytes.concat(signer.publicKey(seed));
        assertTrue(check.verify(message, publicKey, signer.sign(seed, message)), "the true signature");
        for (uint256 layer; layer < 3; ++layer) {
            assertFalse(check.verify(message, publicKey, signer.signWithoutCodeword(seed, message, layer)));
        }
    }

    /// The last comparison: the top tree's root with the key's, the whole of it. A changed
    /// signature or key seldom gets that far: below the top layer the codeword rule refuses it
    /// first, and the key is hashed into the digest. So the tests' signer makes a signature under
    /// a claimed key whose root differs from the tree's own in one bit, with the digest taken over
    /// the claimed key: every hash fits, every layer has its codeword, and only the comparison
    /// refuses it. A comparison of part of the root would accept the bits it does not read.
    function test_check_refusesAKeyWhoseRootIsNotTheTreesOwn() public view {
        bytes32 seed = keccak256("a key");
        bytes32 message = keccak256("a message");
        bytes32 key = signer.publicKey(seed);
        uint256[4] memory bits = [uint256(0), 7, 64, 127];
        for (uint256 i; i < bits.length; ++i) {
            uint256 flip = 1 << bits[i];
            bytes memory claimed = bytes.concat(key ^ bytes32(flip));
            assertFalse(check.verify(message, claimed, signer.signUnderAnotherRoot(seed, message, flip)));
        }
    }

    function test_cost_oneCheck() public {
        string memory file = _case("verify", "verify_valid_known_answer");
        bytes memory publicKey = vm.parseBytes(_field(file, "public_key"));
        bytes memory signature = vm.parseBytes(_field(file, "signature"));
        bytes32 message = bytes32(vm.parseBytes(_field(file, "message")));
        uint256 gasBefore = gasleft();
        bool ok = check.verify(message, publicKey, signature);
        emit log_named_uint("one check of a leanSPHINCS signature (gas)", gasBefore - gasleft());
        assertTrue(ok);
    }
}
