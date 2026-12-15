// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {Test} from "forge-std/Test.sol";

/// Arc's post-quantum precompile, stood in for the tests: the test framework's EVM has no precompile at
/// that address. It answers true for exactly the triples (key, message, signature) a test recorded, each
/// made by a standard SLH-DSA signer; anything else, a bit changed included, is false. Whether Arc's own
/// precompile accepts those same signatures is checked on Arc testnet by `script/slhdsa-arc.sh`.
contract PqPrecompileStandIn {
    mapping(bytes32 => bool) public accepted;

    /// Records a triple a standard signer made.
    function accept(bytes calldata vk, bytes calldata message, bytes calldata sig) external {
        accepted[keccak256(abi.encode(vk, message, sig))] = true;
    }

    /// The precompile's function, as Circle's interface declares it.
    function verifySlhDsaSha2128s(bytes calldata vk, bytes calldata message, bytes calldata sig)
        external
        view
        returns (bool)
    {
        return accepted[keccak256(abi.encode(vk, message, sig))];
    }
}

/// SLH-DSA-SHA2-128s for the tests: keys and signatures made by a standard signer
/// (script/slhdsa-sign.mjs, the noble library, FIPS 205 pure mode, empty context), read from
/// `test/vectors/slhdsa`. The test framework cannot sign SLH-DSA, so the signatures are files:
/// `script/slhdsa-vectors.sh` makes them again, and only then do the tests call the signer.
abstract contract SlhDsaVectors is Test {
    string private constant DIR = "test/vectors/slhdsa/";
    address internal constant PQ_PRECOMPILE = 0x1800000000000000000000000000000000000004;

    /// Whether the precompile at that address is Arc's own (Arc Foundry's EVM, a fork of Arc) or the stand-in.
    bool internal realPrecompile;

    /// Puts the stand-in where Arc has its precompile, unless Arc's own answers there: under Arc's rules
    /// (`arc-forge test --network arc`, script/slhdsa-arc-forge.sh) the tests run against the real one.
    /// The probe is a zero key, message and signature: Arc's precompile answers one word (false), an
    /// address with no precompile answers nothing.
    function _standInPrecompile() internal {
        (bool ok, bytes memory answer) = PQ_PRECOMPILE.staticcall(
            abi.encodeWithSignature(
                "verifySlhDsaSha2128s(bytes,bytes,bytes)", new bytes(32), new bytes(32), new bytes(7856)
            )
        );
        realPrecompile = ok && answer.length == 32;
        if (!realPrecompile) vm.etch(PQ_PRECOMPILE, type(PqPrecompileStandIn).runtimeCode);
    }

    /// The public key of the test key `name`: 32 bytes.
    function _slhKey(string memory name) internal returns (bytes memory) {
        string memory path = string.concat(DIR, name, ".pub");
        if (!vm.exists(path)) _sign(name, "");
        return vm.parseBytes(vm.trim(vm.readFile(path)));
    }

    /// The signature of `digest` by the test key `name`: 7,856 bytes. The stand-in, where it is in
    /// place, learns that this triple is a standard signer's.
    function _slhSig(string memory name, bytes32 digest) internal returns (bytes memory sig) {
        string memory hexDigest = _hex(digest);
        string memory path = string.concat(DIR, name, "/", hexDigest, ".sig");
        if (!vm.exists(path)) _sign(name, hexDigest);
        sig = vm.parseBytes(vm.trim(vm.readFile(path)));
        if (!realPrecompile && PQ_PRECOMPILE.code.length > 1) {
            PqPrecompileStandIn(PQ_PRECOMPILE).accept(_slhKey(name), abi.encodePacked(digest), sig);
        }
    }

    function _sign(string memory name, string memory hexDigest) private {
        if (!vm.envOr("SLHDSA_SIGN", false)) {
            revert(string.concat("no SLH-DSA vector for the key '", name, "': run script/slhdsa-vectors.sh"));
        }
        string[] memory command = new string[](bytes(hexDigest).length == 0 ? 3 : 4);
        (command[0], command[1], command[2]) = ("node", "script/slhdsa-sign.mjs", name);
        if (command.length == 4) command[3] = hexDigest;
        vm.ffi(command);
    }

    /// 64 hex digits, no prefix: the file's name.
    function _hex(bytes32 digest) private pure returns (string memory) {
        bytes memory with0x = bytes(vm.toString(digest));
        bytes memory out = new bytes(64);
        for (uint256 i; i < 64; ++i) {
            out[i] = with0x[i + 2];
        }
        return string(out);
    }
}
