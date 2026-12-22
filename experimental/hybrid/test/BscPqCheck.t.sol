// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {BscPqVectors, GasMeter} from "./BscPqVectors.sol";
import {Reverts, AnswersTwo, AnswersTwoWords} from "./SlhDsaArc.t.sol";
import {BscPqCheck} from "../src/BscPqCheck.sol";
import {MlDsa65Check} from "../src/MlDsa65Check.sol";
import {ISecondCheck} from "../src/ISecondCheck.sol";

/// The second check through BNB Smart Chain's post-quantum precompiles (BEP-736): what it asks, what it takes as
/// yes, what it refuses without asking; first with the precompiles stood in, then, with `BSC_TESTNET_RPC` set, the
/// same code run by BSC testnet's own node against its own precompiles.
contract BscPqCheckTest is BscPqVectors {
    /// Hooke on BSC testnet: 2026-12-21 06:30:00 UTC (`ChapelChainConfig.HookeTime` of bnb-chain/bsc), first in
    /// block 149720805.
    uint256 internal constant HOOKE_ON_TESTNET = 1797834600;

    BscPqCheck internal mlDsa;
    BscPqCheck internal slhDsa;
    /// A digest the tests' ML-DSA-65 keys `owner` and `other` have signed (`test/vectors/mldsa65`).
    bytes32 internal constant HASH = keccak256("a message");

    function setUp() public {
        mlDsa = new BscPqCheck(ML_DSA_65);
        slhDsa = new BscPqCheck(SLH_DSA);
        _standInPrecompiles();
    }

    // --- one instance, one scheme ---

    function test_eachInstanceChecksTheSchemeOfItsPrecompile() public {
        assertEq(mlDsa.PRECOMPILE(), ML_DSA_65);
        assertEq(mlDsa.PUBLIC_KEY_BYTES(), 1952);
        assertEq(mlDsa.SIGNATURE_BYTES(), 3309);
        assertEq(slhDsa.PRECOMPILE(), SLH_DSA);
        assertEq(slhDsa.PUBLIC_KEY_BYTES(), 32);
        assertEq(slhDsa.SIGNATURE_BYTES(), 7856);
        address[5] memory others =
            [address(0), address(0x70), address(0x73), address(0x100), 0x1800000000000000000000000000000000000004];
        for (uint256 i; i < others.length; ++i) {
            vm.expectRevert(abi.encodeWithSelector(BscPqCheck.NotAPrecompile.selector, others[i]));
            new BscPqCheck(others[i]);
        }
    }

    // --- ML-DSA-65: the stand-in verifies ---

    /// What the tests' standard signer, a Secure Enclave and OpenSSL 3.6 signed is accepted; and the Solidity
    /// verifier `MlDsa65Check` asks accepts OpenSSL 3.6's signature too.
    function test_mlDsa65_ourSignersSignaturesAreAccepted() public {
        assertTrue(mlDsa.verify(HASH, _mldsaKey("owner"), _mldsaSig("owner", HASH)), "the tests' standard signer");
        (bytes memory key, bytes32 message, bytes memory sig) = _enclaveMlDsa();
        assertTrue(mlDsa.verify(message, key, sig), "a Secure Enclave's");
        (key, message, sig) = _opensslMlDsa();
        assertTrue(mlDsa.verify(message, key, sig), "OpenSSL 3.6's");
        assertTrue(
            new MlDsa65Check(_provedVerifier()).verify(message, key, sig), "OpenSSL 3.6's, by the proved verifier"
        );
    }

    /// The precompile is asked BEP-736's input: the key, the 32-byte hash, the signature, joined as they are.
    function test_mlDsa65_thePrecompileIsAskedBep736sInput() public {
        bytes memory key = _mldsaKey("owner");
        bytes memory sig = _mldsaSig("owner", HASH);
        vm.expectCall(ML_DSA_65, abi.encodePacked(key, HASH, sig), 1);
        assertTrue(mlDsa.verify(HASH, key, sig));
    }

    /// One byte changed in the signature, the message or the key is refused; so is another key's signature.
    function test_mlDsa65_oneByteChangedIsRefused() public {
        bytes memory key = _mldsaKey("owner");
        bytes memory sig = _mldsaSig("owner", HASH);
        assertFalse(mlDsa.verify(HASH, _mldsaKey("other"), sig), "another key");
        for (uint256 i; i < 32; i += 5) {
            assertFalse(mlDsa.verify(HASH ^ bytes32(uint256(1) << (8 * i)), key, sig), "a byte of the message");
        }
        for (uint256 i; i < 3309; i += 331) {
            bytes memory s = bytes.concat(sig);
            s[i] ^= 0x01;
            assertFalse(mlDsa.verify(HASH, key, s), "a byte of the signature");
        }
        for (uint256 i; i < 1952; i += 195) {
            bytes memory k = bytes.concat(key);
            k[i] ^= 0x01;
            assertFalse(mlDsa.verify(HASH, k, sig), "a byte of the key");
        }
    }

    // --- SLH-DSA: the stand-in knows the standard signers' inputs ---

    /// noble's signature, which the CLI's signer makes byte for byte, and OpenSSL 3.6's are accepted, asked as
    /// BEP-736's input; another key or hash is not. Whether the chain agrees: the live test below.
    function test_slhDsa_ourSignersSignaturesAreAcceptedAsked() public {
        (bytes memory key, bytes memory sig) = _slh("alice");
        vm.expectCall(SLH_DSA, abi.encodePacked(key, SLH_DIGEST, sig), 1);
        assertTrue(slhDsa.verify(SLH_DIGEST, key, sig), "noble's, the CLI's signer's");
        (bytes memory opensslKey, bytes32 message, bytes memory opensslSig) = _opensslSlh();
        assertTrue(slhDsa.verify(message, opensslKey, opensslSig), "OpenSSL 3.6's");
        (bytes memory bobKey,) = _slh("bob");
        assertFalse(slhDsa.verify(SLH_DIGEST, bobKey, sig), "another key");
        assertFalse(slhDsa.verify(keccak256("another"), key, sig), "another hash");
    }

    // --- what both refuse, whatever the precompile answers ---

    /// A key or a signature of another length is refused before the precompile is asked: the parts are joined
    /// without lengths, so a byte moved from the key to the signature would move the borders and not the total.
    function test_wrongLengthsAreRefusedWithoutAsking() public {
        bytes memory mlKey = _mldsaKey("owner");
        bytes memory mlSig = _mldsaSig("owner", HASH);
        (bytes memory slhKey, bytes memory slhSig) = _slh("alice");
        vm.expectCall(ML_DSA_65, "", 0);
        vm.expectCall(SLH_DSA, "", 0);
        _eachLengthRefused(mlDsa, HASH, mlKey, mlSig);
        _eachLengthRefused(slhDsa, SLH_DIGEST, slhKey, slhSig);
        assertFalse(mlDsa.verify(SLH_DIGEST, slhKey, slhSig), "the other scheme's key and signature");
        assertFalse(slhDsa.verify(HASH, mlKey, mlSig), "the other scheme's key and signature");
    }

    /// Where no precompile is (before Hooke, on any other chain, in this framework's EVM) the address answers
    /// nothing, and that is no.
    function test_withoutThePrecompileItAnswersFalse() public {
        bytes memory mlKey = _mldsaKey("owner");
        bytes memory mlSig = _mldsaSig("owner", HASH);
        (bytes memory slhKey, bytes memory slhSig) = _slh("alice");
        vm.etch(ML_DSA_65, "");
        vm.etch(SLH_DSA, "");
        assertFalse(mlDsa.verify(HASH, mlKey, mlSig), "ML-DSA-65");
        assertFalse(slhDsa.verify(SLH_DIGEST, slhKey, slhSig), "SLH-DSA");
    }

    /// Only one word that is exactly 1 is yes: a revert, a 2, or two words whose first is 1 are no, and none
    /// reverts the check.
    function test_anAnswerOtherThanOneWordOfOneIsFalse() public {
        bytes memory key = _mldsaKey("owner");
        bytes memory sig = _mldsaSig("owner", HASH);
        bytes[3] memory answers =
            [type(Reverts).runtimeCode, type(AnswersTwo).runtimeCode, type(AnswersTwoWords).runtimeCode];
        for (uint256 i; i < answers.length; ++i) {
            vm.etch(ML_DSA_65, answers[i]);
            assertFalse(mlDsa.verify(HASH, key, sig));
        }
    }

    // --- the live chain: BSC testnet's own precompiles ---

    /// The check's code, run by BSC testnet's node against the chain's own precompiles: our signers' signatures
    /// are accepted; one byte changed in the signature, the message or the key is refused; so is a key one byte
    /// short.
    function test_live_theChainsPrecompilesAnswerThroughTheCheck() public {
        vm.skip(bytes(_rpc()).length == 0);
        bytes32 message;
        bytes memory key;
        bytes memory sig;
        _liveCase(mlDsa, HASH, _mldsaKey("owner"), _mldsaSig("owner", HASH));
        (key, message, sig) = _enclaveMlDsa();
        _liveCase(mlDsa, message, key, sig);
        (key, message, sig) = _opensslMlDsa();
        _liveCase(mlDsa, message, key, sig);
        (key, sig) = _slh("alice");
        _liveCase(slhDsa, SLH_DIGEST, key, sig);
        (key, sig) = _slh("bob");
        _liveCase(slhDsa, SLH_DIGEST, key, sig);
        (key, message, sig) = _opensslSlh();
        _liveCase(slhDsa, message, key, sig);
    }

    /// A fork of the chain after Hooke, in this framework's EVM: the state is the chain's, its precompiles are not
    /// there, and the check answers no. A fork cannot test the precompile; the `eth_call` above does.
    function test_live_aForkOfTheChainHasItsStateAndNotItsPrecompiles() public {
        vm.skip(bytes(_rpc()).length == 0);
        bytes memory key = _mldsaKey("owner");
        bytes memory sig = _mldsaSig("owner", HASH);
        vm.createSelectFork(_rpc());
        assertEq(block.chainid, 97, "BSC testnet");
        assertGe(block.timestamp, HOOKE_ON_TESTNET, "after Hooke");
        assertFalse(new BscPqCheck(ML_DSA_65).verify(HASH, key, sig));
    }

    /// What one check costs as a module makes it (a STATICCALL of `verify`), priced by BSC testnet's node: through
    /// this check for each scheme, and through `MlDsa65Check` and the proved verifier for the same ML-DSA-65
    /// signature.
    function test_live_theGasOfOneCheck() public {
        vm.skip(bytes(_rpc()).length == 0);
        bytes memory key = _mldsaKey("owner");
        bytes memory sig = _mldsaSig("owner", HASH);
        (bytes memory slhKey, bytes memory slhSig) = _slh("alice");
        address proved = _provedVerifier();
        MlDsa65Check solidity = new MlDsa65Check(proved);
        GasMeter meter = new GasMeter();
        address[] memory at = new address[](5);
        (at[0], at[1], at[2], at[3], at[4]) =
        (address(meter), address(mlDsa), address(slhDsa), address(solidity), proved);
        bytes[] memory codes = new bytes[](5);
        for (uint256 i; i < at.length; ++i) {
            codes[i] = at[i].code;
        }
        uint256 viaPrecompile = _metered(meter, mlDsa, HASH, key, sig, at, codes);
        uint256 viaSolidity = _metered(meter, solidity, HASH, key, sig, at, codes);
        uint256 slhViaPrecompile = _metered(meter, slhDsa, SLH_DIGEST, slhKey, slhSig, at, codes);
        emit log_named_uint("ML-DSA-65, one check through the precompile (gas)", viaPrecompile);
        emit log_named_uint("ML-DSA-65, one check through the Solidity verifier (gas)", viaSolidity);
        emit log_named_uint("SLH-DSA-SHA2-128s, one check through the precompile (gas)", slhViaPrecompile);
        assertLt(viaPrecompile, 20_000, "9,000 of the precompile and the call around it");
        assertLt(slhViaPrecompile, 45_000, "30,000 of the precompile and the call around it");
        assertGt(viaSolidity, 3_000_000, "the verifier run as contract code");
    }

    // --- helpers ---

    function _eachLengthRefused(BscPqCheck check, bytes32 hash, bytes memory key, bytes memory sig) private view {
        uint256 k = key.length;
        assertFalse(check.verify(hash, _slice(key, k - 1), sig), "a short key");
        assertFalse(check.verify(hash, bytes.concat(key, hex"00"), sig), "a long key");
        assertFalse(check.verify(hash, key, _slice(sig, sig.length - 1)), "a short signature");
        assertFalse(check.verify(hash, key, bytes.concat(sig, hex"00")), "a long signature");
        // the same bytes in all, the border between key and signature moved by one
        assertFalse(check.verify(hash, _slice(key, k - 1), bytes.concat(key[k - 1], sig)), "a border moved");
        assertFalse(check.verify(hash, "", ""), "nothing");
    }

    /// The live check of one signature, and of each change that must be refused.
    function _liveCase(BscPqCheck check, bytes32 hash, bytes memory key, bytes memory sig) private {
        assertTrue(_live(check, hash, key, sig), "as signed");
        bytes memory s = bytes.concat(sig);
        s[sig.length / 2] ^= 0x01;
        assertFalse(_live(check, hash, key, s), "a byte of the signature");
        assertFalse(_live(check, hash ^ bytes32(uint256(1)), key, sig), "a byte of the message");
        bytes memory k = bytes.concat(key);
        k[0] ^= 0x01;
        assertFalse(_live(check, hash, k, sig), "a byte of the key");
        assertFalse(_live(check, hash, _slice(key, key.length - 1), sig), "a key one byte short");
    }

    /// `check.verify`, run by the live chain's node with the check's code put at its address.
    function _live(BscPqCheck check, bytes32 hash, bytes memory key, bytes memory sig) private returns (bool) {
        address[] memory at = new address[](1);
        at[0] = address(check);
        bytes[] memory codes = new bytes[](1);
        codes[0] = address(check).code;
        return
            abi.decode(
                _liveCall(address(check), abi.encodeCall(ISecondCheck.verify, (hash, key, sig)), at, codes), (bool)
            );
    }

    function _metered(
        GasMeter meter,
        ISecondCheck check,
        bytes32 hash,
        bytes memory key,
        bytes memory sig,
        address[] memory at,
        bytes[] memory codes
    ) private returns (uint256 used) {
        bytes memory answer;
        (answer, used) = abi.decode(
            _liveCall(
                address(meter),
                abi.encodeCall(
                    GasMeter.measure, (address(check), abi.encodeCall(ISecondCheck.verify, (hash, key, sig)))
                ),
                at,
                codes
            ),
            (bytes, uint256)
        );
        assertTrue(abi.decode(answer, (bool)), "the signature verified");
    }

    function _slice(bytes memory b, uint256 len) private pure returns (bytes memory out) {
        out = new bytes(len);
        for (uint256 i; i < len; ++i) {
            out[i] = b[i];
        }
    }
}
