// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {MlDsa65Vectors} from "./MlDsa65Vectors.sol";

/// BEP-736's ML-DSA-65 precompile, stood in by a real verifier: the input is BEP-736's
/// (`publicKey ‖ message ‖ signature`, exactly 5,293 bytes), the answer one word, 1 or 0, never a revert; the
/// verdict is the proved verifier's (`third_party/eth-act-ml-dsa-fv`), asked in its own order. Put in place by
/// `vm.etch`, not deployed, so that the modules a test deploys keep the addresses, and the digests, they have
/// over the Solidity verifier.
contract Bep736MlDsa65StandIn {
    /// Where the tests put the proved verifier's code for it.
    address internal constant VERIFIER = address(uint160(uint256(keccak256("BEP-736 stand-in: the proved verifier"))));

    fallback(bytes calldata input) external returns (bytes memory) {
        bool valid;
        if (input.length == 5293) {
            (bool called, bytes memory answer) =
                VERIFIER.staticcall(abi.encodePacked(input[0:1952], input[1984:5293], input[1952:1984]));
            valid = called && answer.length == 32 && uint256(bytes32(answer)) == 1;
        }
        return abi.encode(valid ? 1 : 0);
    }
}

/// BEP-736's SLH-DSA-SHA2-128s precompile, stood in: 1 for exactly the inputs a test recorded, each made by a
/// standard signer, and 0 for anything else. Whether the chain's own precompile accepts them is asked of the
/// chain (`BscPqCheckTest`'s live tests).
contract Bep736RecordedStandIn {
    mapping(bytes32 input => bool) public accepted;

    function accept(bytes calldata input) external {
        accepted[keccak256(input)] = true;
    }

    fallback(bytes calldata input) external returns (bytes memory) {
        return abi.encode(input.length == 7920 && accepted[keccak256(input)] ? 1 : 0);
    }
}

/// Measures, inside the EVM that runs it, the gas of one STATICCALL: put on the live chain by a state override, so
/// that the chain's own node prices the call, its precompile included.
contract GasMeter {
    function measure(address target, bytes calldata data) external view returns (bytes memory answer, uint256 used) {
        uint256 before = gasleft();
        (, answer) = target.staticcall(data);
        used = before - gasleft();
    }
}

/// BNB Smart Chain's post-quantum precompiles (BEP-736) for the tests. The test framework's EVM has neither, and
/// neither has a fork of the chain in it: a fork brings the chain's state, not its precompiles. So the tests stand
/// them in at their addresses, and ask the chain itself: an `eth_call` to BSC testnet's node, with the code under
/// test put in place by a state override, nothing sent (`BSC_TESTNET_RPC`; without it those tests are skipped).
abstract contract BscPqVectors is MlDsa65Vectors {
    address internal constant ML_DSA_65 = 0x0000000000000000000000000000000000000071;
    address internal constant SLH_DSA = 0x0000000000000000000000000000000000000072;

    /// A key and a signature OpenSSL 3.6 made for one 32-byte message, as the chain was first asked about.
    string internal constant OPENSSL = "test/vectors/bsc-openssl/";
    /// The digest the SLH-DSA test keys `alice` and `bob` signed (`test/vectors/slhdsa`), made by noble and byte for
    /// byte by the CLI's signer (`signer/tests/slh_dsa.rs`).
    bytes32 internal constant SLH_DIGEST = keccak256("an operation's hash, signed with SLH-DSA");
    string internal constant SLH_DIGEST_FILE = "ce854b45ae70f3e757868858255d70446358171d84bc94dd5398ec25c364355b";

    /// The ML-DSA-65 stand-in verifies; the SLH-DSA one knows what `_slhInput` recorded.
    function _standInPrecompiles() internal {
        vm.etch(address(uint160(uint256(keccak256("BEP-736 stand-in: the proved verifier")))), _provedVerifier().code);
        vm.etch(ML_DSA_65, type(Bep736MlDsa65StandIn).runtimeCode);
        vm.etch(SLH_DSA, type(Bep736RecordedStandIn).runtimeCode);
    }

    function _file(string memory path) internal view returns (bytes memory) {
        return vm.parseBytes(vm.trim(vm.readFile(path)));
    }

    /// The SLH-DSA test key `name`'s public key and its signature of `SLH_DIGEST`; the stand-in, where it is in
    /// place, learns that they are a standard signer's.
    function _slh(string memory name) internal returns (bytes memory key, bytes memory sig) {
        key = _file(string.concat("test/vectors/slhdsa/", name, ".pub"));
        sig = _file(string.concat("test/vectors/slhdsa/", name, "/", SLH_DIGEST_FILE, ".sig"));
        _record(abi.encodePacked(key, SLH_DIGEST, sig));
    }

    /// OpenSSL's SLH-DSA key, message and signature, recorded as above.
    function _opensslSlh() internal returns (bytes memory key, bytes32 message, bytes memory sig) {
        (key, message, sig) =
        (_file(string.concat(OPENSSL, "slhdsa.pub")), _message(), _file(string.concat(OPENSSL, "slhdsa.sig")));
        _record(abi.encodePacked(key, message, sig));
    }

    function _opensslMlDsa() internal view returns (bytes memory key, bytes32 message, bytes memory sig) {
        return (_file(string.concat(OPENSSL, "mldsa65.pub")), _message(), _file(string.concat(OPENSSL, "mldsa65.sig")));
    }

    /// The signature an ML-DSA-65 key made in a Secure Enclave, as the run of 2026-12-06 left it.
    function _enclaveMlDsa() internal view returns (bytes memory key, bytes32 message, bytes memory sig) {
        message = 0xceeab596f134765ef4c2edb430b5ecf95012bef98c74fc6d13e10d1579afb481;
        key = _file("test/vectors/mldsa65-device/device.pub");
        sig = _file("test/vectors/mldsa65-device/ceeab596f134765ef4c2edb430b5ecf95012bef98c74fc6d13e10d1579afb481.sig");
    }

    function _message() private view returns (bytes32) {
        return bytes32(_file(string.concat(OPENSSL, "message")));
    }

    function _record(bytes memory input) private {
        if (SLH_DSA.code.length > 0) Bep736RecordedStandIn(SLH_DSA).accept(input);
    }

    // --- the live chain ---

    /// The RPC of BSC testnet's node, or empty: then a live test is skipped.
    function _rpc() internal view returns (string memory) {
        return vm.envOr("BSC_TESTNET_RPC", string(""));
    }

    /// An `eth_call` to `to` on the live chain, with `codes[i]` put at `at[i]` for that call only: nothing is sent.
    function _liveCall(address to, bytes memory data, address[] memory at, bytes[] memory codes)
        internal
        returns (bytes memory)
    {
        string memory overrides = "{";
        for (uint256 i; i < at.length; ++i) {
            overrides = string.concat(
                overrides, i == 0 ? "" : ",", '"', vm.toString(at[i]), '":{"code":"', vm.toString(codes[i]), '"}'
            );
        }
        string memory params = string.concat(
            '[{"to":"', vm.toString(to), '","data":"', vm.toString(data), '"},"latest",', overrides, "}]"
        );
        return vm.rpc(_rpc(), "eth_call", params);
    }
}
