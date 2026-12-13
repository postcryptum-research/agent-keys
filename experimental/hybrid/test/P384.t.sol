// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {P384Check} from "../src/P384Check.sol";
import {P384Vectors} from "./P384Vectors.sol";

/// The P-384 second check: what it accepts and what it refuses, and what one check costs.
contract P384Test is P384Vectors {
    /// The order of P-384.
    uint256 internal constant N_HIGH = 0xffffffffffffffffffffffffffffffff;
    uint256 internal constant N_LOW = 0xffffffffffffffffc7634d81f4372ddf581a0db248b0a77aecec196accc52973;

    P384Check internal check;
    bytes32 internal constant DIGEST = keccak256("an operation's hash, signed on P-384");

    function setUp() public {
        check = new P384Check();
    }

    function test_aStandardSignersSignatureVerifies() public {
        assertTrue(check.verify(DIGEST, _p384Key("alice"), _p384Sig("alice", DIGEST)));
    }

    function test_anotherHashKeyOrSignatureIsRefused() public {
        bytes memory key = _p384Key("alice");
        bytes memory sig = _p384Sig("alice", DIGEST);
        assertFalse(check.verify(keccak256("another"), key, sig), "another hash");
        assertFalse(check.verify(DIGEST, _p384Key("bob"), sig), "another key");
        assertFalse(check.verify(DIGEST, key, _p384Sig("bob", DIGEST)), "another key's signature");
        // every byte of the signature and of the key matters: one bit changed in each part is refused
        for (uint256 i; i < 96; i += 13) {
            bytes memory s = bytes.concat(sig);
            s[i] ^= 0x01;
            assertFalse(check.verify(DIGEST, key, s), "a bit of the signature changed");
            bytes memory k = bytes.concat(key);
            k[i] ^= 0x01;
            assertFalse(check.verify(DIGEST, k, sig), "a bit of the key changed: off the curve");
        }
    }

    /// The same signature with `s` in the upper half (`n - s`) is a valid ECDSA signature too; the
    /// check takes the lower half only, so that one signature has one form.
    function test_theUpperHalfOfSIsRefused() public {
        bytes memory key = _p384Key("alice");
        bytes memory sig = _p384Sig("alice", DIGEST);
        (uint256 sHigh, uint256 sLow) = _split48(sig, 48);
        // n - s, over 384 bits written as two words: 128 high bits and 256 low bits
        (uint256 hi, uint256 lo) = (N_HIGH - sHigh, N_LOW - sLow);
        if (N_LOW < sLow) hi -= 1;
        bytes memory upper = bytes.concat(_slice(sig, 0, 48), bytes16(uint128(hi)), bytes32(lo));
        assertFalse(check.verify(DIGEST, key, upper));
    }

    function test_malformedInputsAreRefusedWithoutReverting() public {
        bytes memory key = _p384Key("alice");
        bytes memory sig = _p384Sig("alice", DIGEST);
        assertFalse(check.verify(DIGEST, _slice(key, 0, 95), sig), "a short key");
        assertFalse(check.verify(DIGEST, bytes.concat(key, hex"00"), sig), "a long key");
        assertFalse(check.verify(DIGEST, key, _slice(sig, 0, 95)), "a short signature");
        assertFalse(check.verify(DIGEST, key, new bytes(96)), "r and s zero");
        assertFalse(check.verify(DIGEST, new bytes(96), sig), "the point at zero, not on the curve");
        assertFalse(check.verify(DIGEST, "", ""), "nothing");
    }

    function test_whatOneCheckCosts() public {
        bytes memory key = _p384Key("alice");
        bytes memory sig = _p384Sig("alice", DIGEST);
        uint256 gasBefore = gasleft();
        assertTrue(check.verify(DIGEST, key, sig));
        emit log_named_uint("one check of a P-384 signature (gas)", gasBefore - gasleft());
    }

    function _slice(bytes memory b, uint256 from, uint256 length) internal pure returns (bytes memory out) {
        out = new bytes(length);
        for (uint256 i; i < length; ++i) {
            out[i] = b[from + i];
        }
    }

    /// The 48-byte number at `from`, as its 128 high bits and its 256 low bits.
    function _split48(bytes memory b, uint256 from) internal pure returns (uint256 high, uint256 low) {
        high = uint256(uint128(bytes16(_slice(b, from, 16))));
        low = uint256(bytes32(_slice(b, from + 16, 32)));
    }
}
