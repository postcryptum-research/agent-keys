// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {Test} from "forge-std/Test.sol";

/// ML-DSA-65 for the tests: the proved verifier's bytecode put at an address, and keys and
/// signatures made by a standard signer (OpenSSL), read from `test/vectors/mldsa65`. The
/// test framework cannot sign ML-DSA, so the signatures are files: `script/mldsa65-vectors.sh`
/// makes them again, and only then do the tests call the signer.
abstract contract MlDsa65Vectors is Test {
    /// Where the keys and signatures are: the folder of the tests, or the one `MLDSA_VECTORS`
    /// names for a run whose digests are its own (`script/erc7562-trace.sh`).
    function _dir() private view returns (string memory) {
        return string.concat(vm.envOr("MLDSA_VECTORS", string("test/vectors/mldsa65")), "/");
    }

    /// The frozen bytecode of `eth-act/ml-dsa-fv` for ML-DSA-65, as its repository has it.
    function _provedVerifier() internal returns (address verifier) {
        verifier = makeAddr("the proved ML-DSA-65 verifier");
        string memory code = vm.trim(vm.readFile("third_party/eth-act-ml-dsa-fv/MlDsaOpt/65/opt.hex"));
        vm.etch(verifier, vm.parseBytes(string.concat("0x", code)));
    }

    /// The public key of the test key `name`: 1952 bytes.
    function _mldsaKey(string memory name) internal returns (bytes memory) {
        string memory path = string.concat(_dir(), name, ".pub");
        if (!vm.exists(path)) _sign(name, "");
        return vm.parseBytes(vm.trim(vm.readFile(path)));
    }

    /// The signature of `digest` by the test key `name`: 3309 bytes, pure ML-DSA with an empty
    /// context over the 32 bytes.
    function _mldsaSig(string memory name, bytes32 digest) internal returns (bytes memory) {
        string memory hexDigest = _hex(digest);
        string memory path = string.concat(_dir(), name, "/", hexDigest, ".sig");
        if (!vm.exists(path)) _sign(name, hexDigest);
        return vm.parseBytes(vm.trim(vm.readFile(path)));
    }

    function _sign(string memory name, string memory hexDigest) private {
        if (!vm.envOr("MLDSA_SIGN", false)) {
            revert(string.concat("no ML-DSA-65 vector for the key '", name, "': run script/mldsa65-vectors.sh"));
        }
        string[] memory command = new string[](bytes(hexDigest).length == 0 ? 2 : 3);
        (command[0], command[1]) = ("script/mldsa65-sign.sh", name);
        if (command.length == 3) command[2] = hexDigest;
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
