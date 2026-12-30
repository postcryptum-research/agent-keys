// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {Vm} from "forge-std/Vm.sol";

/// Stands at the precompile's address. Yes is the word 1; no is no data. It has
/// no function, since what it is asked begins with the hash and not with a
/// selector: a hash that began with one of its own would call that. The
/// statements write its slots.
contract Precompile {
    // Slot 0. 0: no to everything; 1: yes to the one question; 2: yes to everything
    uint256 internal mode;
    // Slots 1 to 5: hash, r, s, x, y
    bytes32[5] internal question;

    fallback() external {
        uint256 m = mode;
        bool yes = m == 2;
        if (m == 1 && msg.data.length == 160) {
            (bytes32 hash, bytes32 r, bytes32 s, bytes32 x, bytes32 y) =
                abi.decode(msg.data, (bytes32, bytes32, bytes32, bytes32, bytes32));
            yes = hash == question[0] && r == question[1] && s == question[2] && x == question[3] && y == question[4];
        }
        if (!yes) return;
        assembly {
            mstore(0, 1)
            return(0, 0x20)
        }
    }
}

/// What the proofs of the P-256 modules share (`P256ValidatorProof.t.sol`,
/// `P256SignerProof.t.sol`, `TimelockProof.t.sol`): the stand-in for the precompile, which is the
/// chain's and trusted, and the curve's constants.
abstract contract P256ProofBase {
    Vm internal constant vm = Vm(address(uint160(uint256(keccak256("hevm cheat code")))));

    // The precompile's address (EIP-7951), and Solady's fallback verifier's
    address internal constant PRECOMPILE = address(0x100);
    address internal constant VERIFIER = 0x000000000000D01eA45F9eFD5c54f037Fa57Ea1a;

    // P-256: the field's prime, the coefficients a and b, and half of the order
    uint256 internal constant P = 0xffffffff00000001000000000000000000000000ffffffffffffffffffffffff;
    uint256 internal constant A = 0xffffffff00000001000000000000000000000000fffffffffffffffffffffffc;
    uint256 internal constant B = 0x5ac635d8aa3a93e7b3ebbd55769886bc651d06b0cc53b0f63bce3c3e27d2604b;
    uint256 internal constant HALF_N = 0x7fffffff800000007fffffffffffffffde737d56d38bcf4279dce5617e3192a8;
    /// The y of the curve's point with x = 0: a square root of b.
    bytes32 internal constant X_ZERO_Y = 0x66485c780e2f83d72433bd5d84a06bb6541c2af31dae871728bf856a174f93f4;
    /// The x of a point with y = 1, so that y + P is a word too.
    bytes32 internal constant Y_ONE_X = 0x6916fac45e568b6b9e2e2ecd611b282e5fcc40a3067d601057f879ce5a8a73cc;
    /// The curve's generator and its double, for the statements that need a key and not any key.
    bytes32 internal constant GX = 0x6b17d1f2e12c4247f8bce6e563a440f277037d812deb33a0f4a13945d898c296;
    bytes32 internal constant GY = 0x4fe342e2fe1a7f9b8ee7eb4a7c0f9e162bce33576b315ececbb6406837bf51f5;
    bytes32 internal constant G2X = 0x7cf27b188d034f7e8a52380304b51ac3c08969e277f21b35a60b48fc47669978;
    bytes32 internal constant G2Y = 0x07775510db8ed040293d9ac69f7430dbba7dade63ce982299e04b79d227873d1;

    function _placePrecompile() internal virtual {
        vm.etch(PRECOMPILE, address(new Precompile()).code);
        vm.etch(VERIFIER, "");
    }

    /// x³ + a·x + b = y² in the field, both coordinates reduced.
    function _onCurve(bytes32 xw, bytes32 yw) internal pure returns (bool) {
        (uint256 x, uint256 y) = (uint256(xw), uint256(yw));
        if (x >= P || y >= P) return false;
        return mulmod(y, y, P) == addmod(addmod(mulmod(mulmod(x, x, P), x, P), mulmod(A, x, P), P), B, P);
    }

    /// The precompile accepts this hash and signature under this key, if `yes`, and nothing else.
    function _precompileAccepts(bool yes, bytes32 hash, bytes32 r, bytes32 s, bytes32 x, bytes32 y) internal virtual {
        vm.store(PRECOMPILE, 0, bytes32(uint256(yes ? 1 : 0)));
        vm.store(PRECOMPILE, bytes32(uint256(1)), hash);
        vm.store(PRECOMPILE, bytes32(uint256(2)), r);
        vm.store(PRECOMPILE, bytes32(uint256(3)), s);
        vm.store(PRECOMPILE, bytes32(uint256(4)), x);
        vm.store(PRECOMPILE, bytes32(uint256(5)), y);
    }

    function _precompileAcceptsAnything() internal virtual {
        vm.store(PRECOMPILE, 0, bytes32(uint256(2)));
    }
}
