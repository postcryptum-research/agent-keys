// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {MlDsa65Vectors} from "./MlDsa65Vectors.sol";
import {MlDsa65Check} from "../src/MlDsa65Check.sol";
import {ISecondCheck} from "../src/ISecondCheck.sol";
import {HybridValidator} from "../src/HybridValidator.sol";
import {HybridCheck} from "../src/HybridCheck.sol";

import {PackedUserOperation} from "kernel/src/interfaces/PackedUserOperation.sol";
import {SIG_VALIDATION_FAILED_UINT, SIG_VALIDATION_SUCCESS_UINT} from "kernel/src/types/Constants.sol";

/// The wrapper over the second verifier's library (`test/SkaleMlDsa65.sol`), which is built
/// through the IR pipeline and so is deployed from its artifact, not imported.
interface ISkaleMlDsa65 is ISecondCheck {
    function verifyMessage(bytes calldata publicKey, bytes calldata message, bytes calldata signature)
        external
        view
        returns (bool);

    function verifyInternal(bytes calldata publicKey, bytes calldata formatted, bytes calldata signature)
        external
        view
        returns (bool);
}

/// A verifier that answers what a test tells it to, whatever it is asked.
contract SaysVerifier {
    bytes internal answer;

    constructor(bytes memory answer_) {
        answer = answer_;
    }

    fallback(bytes calldata) external returns (bytes memory) {
        if (answer.length == 0) revert();
        return answer;
    }
}

/// ML-DSA-65 as the hybrid's second scheme: a real post-quantum signature behind `ISecondCheck`.
/// Two verifiers by other parties, neither audited (`third_party/README.md`): the frozen
/// bytecode proved against FIPS 204, which `MlDsa65Check` asks, and a Solidity library to
/// compare it with. Signatures come from a standard signer, as a hardware key store would give.
contract MlDsa65Test is MlDsa65Vectors {
    uint256 internal constant N = 0xFFFFFFFF00000000FFFFFFFFFFFFFFFFBCE6FAADA7179E84F3B9CAC2FC632551;
    uint256 internal constant PRIV = 0xAA1;
    uint256 internal constant OTHER = 0xCC3;
    uint256 internal constant PUBLIC_KEY_BYTES = 1952;
    uint256 internal constant SIGNATURE_BYTES = 3309;
    string internal constant VECTORS = "third_party/eth-act-ml-dsa-fv/vectors/mldsa65/calldata.txt";
    string internal constant NIST = "third_party/eth-act-ml-dsa-fv/vectors/mldsa65/acvp_internal.txt";

    address internal proved;
    MlDsa65Check internal check;
    ISkaleMlDsa65 internal skale;
    address internal account = makeAddr("account");

    function setUp() public {
        proved = _provedVerifier();
        check = new MlDsa65Check(proved);
        skale = ISkaleMlDsa65(deployCode("SkaleMlDsa65.sol:SkaleMlDsa65"));
    }

    // --- helpers ---

    function _slice(bytes memory data, uint256 start, uint256 length) internal pure returns (bytes memory out) {
        out = new bytes(length);
        for (uint256 i; i < length; ++i) {
            out[i] = data[start + i];
        }
    }

    /// The proved verifier asked as it is deployed: the raw call, one word back.
    function _proved(bytes memory data) internal view returns (bool) {
        (bool called, bytes memory answer) = proved.staticcall(data);
        return called && answer.length == 32 && uint256(bytes32(answer)) == 1;
    }

    /// One row of the vectors: the call's data, the verdict FIPS 204 gives, and a note.
    function _row(string memory line) internal pure returns (bytes memory data, bool valid, string memory note) {
        string[] memory parts = vm.split(line, " ");
        if (keccak256(bytes(parts[0])) != keccak256("-")) data = vm.parseBytes(string.concat("0x", parts[0]));
        valid = keccak256(bytes(parts[1])) == keccak256("1");
        note = parts.length > 3 ? string.concat(parts[2], " ", parts[3]) : parts[2];
    }

    function _p256(uint256 priv, bytes32 digest) internal pure returns (bytes32 r, bytes32 s) {
        (r, s) = vm.signP256(priv, digest);
        if (uint256(s) > N / 2) s = bytes32(N - uint256(s));
    }

    /// The hybrid's signature with ML-DSA-65 as the second scheme.
    function _both(uint256 p256Priv, string memory key, bytes32 digest) internal returns (bytes memory) {
        (bytes32 r, bytes32 s) = _p256(p256Priv, digest);
        return abi.encode(r, s, _mldsaKey(key), _mldsaSig(key, digest));
    }

    // --- the two verifiers against vectors ---

    /// The proved bytecode, deployed here, answers its own repository's vectors as FIPS 204
    /// does: valid signatures over messages of fourteen lengths, and forty-odd malformed ones.
    function test_vectors_theProvedVerifierAnswersAsTheStandardDoes() public view {
        uint256 rows;
        uint256 accepted;
        for (string memory line = vm.readLine(VECTORS); bytes(line).length != 0; line = vm.readLine(VECTORS)) {
            (bytes memory data, bool valid, string memory note) = _row(line);
            assertEq(_proved(data), valid, note);
            ++rows;
            if (valid) ++accepted;
        }
        assertEq(rows, 57, "the vectors' rows");
        assertGt(accepted, 0);
        assertLt(accepted, rows);
    }

    /// The second verifier, written by another party in another way, gives the same verdict on
    /// every one of those rows that holds a whole key and signature.
    function test_vectors_theSecondVerifierGivesTheSameVerdicts() public view {
        uint256 compared;
        for (string memory line = vm.readLine(VECTORS); bytes(line).length != 0; line = vm.readLine(VECTORS)) {
            (bytes memory data, bool valid, string memory note) = _row(line);
            if (data.length < PUBLIC_KEY_BYTES + SIGNATURE_BYTES) {
                assertFalse(valid, note);
                continue;
            }
            bytes memory publicKey = _slice(data, 0, PUBLIC_KEY_BYTES);
            bytes memory signature = _slice(data, PUBLIC_KEY_BYTES, SIGNATURE_BYTES);
            bytes memory message =
                _slice(data, PUBLIC_KEY_BYTES + SIGNATURE_BYTES, data.length - PUBLIC_KEY_BYTES - SIGNATURE_BYTES);
            assertEq(skale.verifyMessage(publicKey, message, signature), valid, note);
            ++compared;
        }
        assertGt(compared, 50, "rows with a whole key and signature");
    }

    /// NIST's own vectors for ML-DSA-65 (ACVP, signature verification), the thirty rows that
    /// need no externally computed digest: the second verifier gives NIST's verdict on every one.
    /// A row is `key signature formatted-message verdict`; the formatted message carries the
    /// context. The proved verifier's interface has no context, so it can be asked only the rows
    /// whose context is empty (the formatted message then starts with two zero bytes): there it
    /// gives NIST's verdict too.
    function test_nist_theVerdictsOfNistsOwnVectors() public view {
        uint256 rows;
        uint256 accepted;
        uint256 askedOfBoth;
        for (string memory line = vm.readLine(NIST); bytes(line).length != 0; line = vm.readLine(NIST)) {
            string[] memory parts = vm.split(line, " ");
            bytes memory publicKey = vm.parseBytes(string.concat("0x", parts[0]));
            bytes memory signature = vm.parseBytes(string.concat("0x", parts[1]));
            bytes memory formatted = vm.parseBytes(string.concat("0x", parts[2]));
            bool valid = keccak256(bytes(parts[3])) == keccak256("1");
            assertEq(skale.verifyInternal(publicKey, formatted, signature), valid, "the second verifier");
            if (formatted.length >= 2 && formatted[0] == 0 && formatted[1] == 0) {
                bytes memory message = _slice(formatted, 2, formatted.length - 2);
                assertEq(_proved(bytes.concat(publicKey, signature, message)), valid, "the proved verifier");
                ++askedOfBoth;
            }
            ++rows;
            if (valid) ++accepted;
        }
        assertEq(rows, 30, "NIST's rows");
        assertEq(accepted, 6, "of them valid");
        assertEq(askedOfBoth, 1, "rows with an empty context");
    }

    // --- a standard signer ---

    /// A key and a signature made by OpenSSL, over 32 bytes as the hybrid signs them: accepted
    /// by both verifiers; another hash, another key and a changed signature refused by both.
    function test_aStandardSignersSignatureIsAcceptedByBothVerifiers() public {
        bytes memory publicKey = _mldsaKey("owner");
        bytes32 hash = keccak256("a message");
        bytes memory signature = _mldsaSig("owner", hash);
        assertEq(publicKey.length, PUBLIC_KEY_BYTES);
        assertEq(signature.length, SIGNATURE_BYTES);
        assertTrue(check.verify(hash, publicKey, signature), "the proved verifier");
        assertTrue(skale.verify(hash, publicKey, signature), "the second verifier");

        bytes32 otherHash = keccak256("another message");
        assertFalse(check.verify(otherHash, publicKey, signature));
        assertFalse(skale.verify(otherHash, publicKey, signature));
        bytes memory otherKey = _mldsaKey("other");
        assertFalse(check.verify(hash, otherKey, signature));
        assertFalse(skale.verify(hash, otherKey, signature));
        signature[1000] ^= 0x01;
        assertFalse(check.verify(hash, publicKey, signature));
        assertFalse(skale.verify(hash, publicKey, signature));
    }

    /// A key made in a hardware key store and a signature it gave, by the store's ordinary call:
    /// accepted by both verifiers, like the software signer's. The store signs with fresh
    /// randomness each time, so the two files are one run's, kept as they came
    /// (`test/vectors/mldsa65-device`).
    function test_aHardwareKeyStoresSignatureIsAcceptedByBothVerifiers() public view {
        string memory dir = "test/vectors/mldsa65-device/";
        bytes32 hash = keccak256("a message signed in a hardware key store");
        bytes memory publicKey = vm.parseBytes(vm.trim(vm.readFile(string.concat(dir, "device.pub"))));
        bytes memory signature = vm.parseBytes(
            vm.trim(
                vm.readFile(string.concat(dir, "ceeab596f134765ef4c2edb430b5ecf95012bef98c74fc6d13e10d1579afb481.sig"))
            )
        );
        assertEq(publicKey.length, PUBLIC_KEY_BYTES);
        assertEq(signature.length, SIGNATURE_BYTES);
        assertTrue(check.verify(hash, publicKey, signature), "the proved verifier");
        assertTrue(skale.verify(hash, publicKey, signature), "the second verifier");
        assertFalse(check.verify(keccak256("another message"), publicKey, signature));
        assertFalse(skale.verify(keccak256("another message"), publicKey, signature));
        signature[2000] ^= 0x01;
        assertFalse(check.verify(hash, publicKey, signature));
        assertFalse(skale.verify(hash, publicKey, signature));
    }

    /// One bit changed anywhere in the key or the signature: refused, and by both alike.
    /// forge-config: default.fuzz.runs = 24
    function testFuzz_aFlippedBitIsRefusedByBoth(uint256 where, uint8 bit) public {
        bytes memory publicKey = _mldsaKey("owner");
        bytes32 hash = keccak256("a message");
        bytes memory signature = _mldsaSig("owner", hash);
        where = bound(where, 0, PUBLIC_KEY_BYTES + SIGNATURE_BYTES - 1);
        bytes1 mask = bytes1(uint8(1) << (bit % 8));
        if (where < PUBLIC_KEY_BYTES) publicKey[where] ^= mask;
        else signature[where - PUBLIC_KEY_BYTES] ^= mask;
        assertFalse(check.verify(hash, publicKey, signature), "the proved verifier");
        assertFalse(skale.verify(hash, publicKey, signature), "the second verifier");
    }

    // --- the check ---

    function test_check_holdsTheTwoLengths() public {
        bytes memory publicKey = _mldsaKey("owner");
        bytes32 hash = keccak256("a message");
        bytes memory signature = _mldsaSig("owner", hash);
        assertTrue(check.verify(hash, publicKey, signature));
        // a byte more or less in either part would move the border between them in the call's data
        assertFalse(check.verify(hash, _slice(publicKey, 0, PUBLIC_KEY_BYTES - 1), signature));
        assertFalse(check.verify(hash, bytes.concat(publicKey, hex"00"), signature));
        assertFalse(check.verify(hash, publicKey, _slice(signature, 0, SIGNATURE_BYTES - 1)));
        assertFalse(check.verify(hash, publicKey, bytes.concat(signature, hex"00")));
        assertFalse(check.verify(hash, hex"", hex""));
        // the border moved by one byte: the same bytes reach the verifier, cut at another place
        bytes memory shortKey = _slice(publicKey, 0, PUBLIC_KEY_BYTES - 1);
        bytes memory longSignature = bytes.concat(publicKey[PUBLIC_KEY_BYTES - 1], signature);
        assertTrue(_proved(bytes.concat(shortKey, longSignature, hash)), "the verifier itself sees a valid call");
        assertFalse(check.verify(hash, shortKey, longSignature), "the check does not");
    }

    /// Only the one word 1 is a yes: a verifier that answers another word, more than a word,
    /// nothing, or reverts, is a no.
    function test_check_takesOnlyTheWordOne() public {
        bytes memory publicKey = _mldsaKey("owner");
        bytes32 hash = keccak256("a message");
        bytes memory signature = _mldsaSig("owner", hash);
        assertTrue(
            new MlDsa65Check(address(new SaysVerifier(abi.encode(uint256(1))))).verify(hash, publicKey, signature)
        );
        assertFalse(
            new MlDsa65Check(address(new SaysVerifier(abi.encode(uint256(2))))).verify(hash, publicKey, signature)
        );
        assertFalse(
            new MlDsa65Check(address(new SaysVerifier(abi.encode(uint256(1), uint256(1)))))
                .verify(hash, publicKey, signature)
        );
        assertFalse(new MlDsa65Check(address(new SaysVerifier(hex"01"))).verify(hash, publicKey, signature));
        assertFalse(new MlDsa65Check(address(new SaysVerifier(hex""))).verify(hash, publicKey, signature));
    }

    function test_check_refusesAVerifierWithoutCode() public {
        vm.expectRevert(MlDsa65Check.NoVerifier.selector);
        new MlDsa65Check(makeAddr("nothing here"));
    }

    // --- the hybrid with ML-DSA-65 ---

    /// A pair's install data: the P-256 point, the ML-DSA key `key`, and the install digest
    /// signed by the ML-DSA key `proofKey` (the key's own, unless a test wants a refusal).
    function _installData(HybridValidator validator, string memory key, string memory proofKey)
        internal
        returns (bytes memory)
    {
        (uint256 x, uint256 y) = vm.publicKeyP256(PRIV);
        bytes memory secondKey = _mldsaKey(key);
        bytes32 digest = validator.installDigest(account, bytes32(x), bytes32(y), keccak256(secondKey));
        return abi.encode(bytes32(x), bytes32(y), secondKey, _mldsaSig(proofKey, digest));
    }

    function _validate(HybridValidator validator, bytes32 hash, bytes memory signature) internal returns (uint256) {
        PackedUserOperation memory op;
        op.sender = account;
        op.signature = signature;
        vm.prank(account);
        return validator.validateUserOp(op, hash);
    }

    /// `HybridValidator` over `MlDsa65Check`: the pair is installed with the ML-DSA key's own
    /// signature of the install digest, and an operation passes only with both signatures.
    function test_hybrid_p256AndMlDsa65_bothOrNothing() public {
        HybridValidator validator = new HybridValidator(check);

        // a proof by another ML-DSA key is refused; the key's own installs the pair
        bytes memory installData = _installData(validator, "owner", "other");
        vm.prank(account);
        vm.expectRevert(HybridCheck.SecondKeyDidNotSign.selector);
        validator.onInstall(installData);
        installData = _installData(validator, "owner", "owner");
        vm.prank(account);
        validator.onInstall(installData);
        assertTrue(validator.isInitialized(account));

        bytes32 hash = keccak256("an operation's hash");
        assertEq(_validate(validator, hash, _both(PRIV, "owner", hash)), SIG_VALIDATION_SUCCESS_UINT, "both");

        // each half alone, each half by a key that is not the account's, and the two over different hashes
        (bytes32 r, bytes32 s) = _p256(PRIV, hash);
        assertEq(_validate(validator, hash, abi.encodePacked(r, s)), SIG_VALIDATION_FAILED_UINT, "P-256 alone");
        assertEq(
            _validate(validator, hash, _both(OTHER, "owner", hash)), SIG_VALIDATION_FAILED_UINT, "another P-256 key"
        );
        assertEq(
            _validate(validator, hash, _both(PRIV, "other", hash)), SIG_VALIDATION_FAILED_UINT, "another ML-DSA key"
        );
        bytes memory otherHashSigned = _mldsaSig("owner", keccak256("another hash"));
        assertEq(
            _validate(validator, hash, abi.encode(r, s, _mldsaKey("owner"), otherHashSigned)),
            SIG_VALIDATION_FAILED_UINT,
            "the two sign different hashes"
        );
    }

    // --- what it costs ---

    function _checkGas(ISecondCheck verifier, bytes32 hash) internal returns (uint256 used) {
        bytes memory publicKey = _mldsaKey("owner");
        bytes memory signature = _mldsaSig("owner", hash);
        uint256 gasBefore = gasleft();
        bool ok = verifier.verify(hash, publicKey, signature);
        used = gasBefore - gasleft();
        assertTrue(ok);
    }

    /// The numbers of `README.md`: one check by each verifier, the key passed in the call.
    function test_cost_oneCheckByEachVerifier() public {
        bytes32 hash = keccak256("an operation's hash");
        uint256 provedGas = _checkGas(check, hash);
        uint256 secondGas = _checkGas(skale, hash);
        emit log_named_uint("one check, the proved verifier (gas)", provedGas);
        emit log_named_uint("one check, the second verifier (gas)", secondGas);
        // within the proved verifier's own bound, and well under the second one's cost
        assertLt(provedGas, 5_000_000);
        assertLt(provedGas, secondGas);
    }

    /// The numbers of `README.md`: installing a pair (its proof is one check), one validation
    /// by the hybrid, and the bytes its signature carries.
    function test_cost_installAndOneValidation() public {
        HybridValidator validator = new HybridValidator(check);
        bytes memory installData = _installData(validator, "owner", "owner");
        vm.prank(account);
        uint256 gasBefore = gasleft();
        validator.onInstall(installData);
        emit log_named_uint("installing a pair, with its proof (gas)", gasBefore - gasleft());

        bytes32 hash = keccak256("an operation's hash");
        PackedUserOperation memory op;
        op.sender = account;
        op.signature = _both(PRIV, "owner", hash);
        vm.prank(account);
        gasBefore = gasleft();
        uint256 answer = validator.validateUserOp(op, hash);
        emit log_named_uint("one validation by the hybrid (gas)", gasBefore - gasleft());
        emit log_named_uint("the hybrid's signature (bytes)", op.signature.length);
        assertEq(answer, SIG_VALIDATION_SUCCESS_UINT);
    }
}
