// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {Test} from "forge-std/Test.sol";

/// P-384 for the tests: keys and signatures made by a standard signer (script/p384-sign.py,
/// checked by OpenSSL), read from `test/vectors/p384`. The test framework cannot sign on P-384,
/// so the signatures are files: `script/p384-vectors.sh` makes them again, and only then do the
/// tests call the signer.
abstract contract P384Vectors is Test {
    string private constant DIR = "test/vectors/p384/";

    /// The public key of the test key `name`: `x ‖ y`, 96 bytes.
    function _p384Key(string memory name) internal returns (bytes memory) {
        string memory path = string.concat(DIR, name, ".pub");
        if (!vm.exists(path)) _sign(name, "");
        return vm.parseBytes(vm.trim(vm.readFile(path)));
    }

    /// The signature of `digest` by the test key `name`: `r ‖ s`, 96 bytes, `s` low.
    function _p384Sig(string memory name, bytes32 digest) internal returns (bytes memory) {
        string memory hexDigest = _hex(digest);
        string memory path = string.concat(DIR, name, "/", hexDigest, ".sig");
        if (!vm.exists(path)) _sign(name, hexDigest);
        return vm.parseBytes(vm.trim(vm.readFile(path)));
    }

    function _sign(string memory name, string memory hexDigest) private {
        if (!vm.envOr("P384_SIGN", false)) {
            revert(string.concat("no P-384 vector for the key '", name, "': run script/p384-vectors.sh"));
        }
        string[] memory command = new string[](bytes(hexDigest).length == 0 ? 3 : 4);
        (command[0], command[1], command[2]) = ("python3", "script/p384-sign.py", name);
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
