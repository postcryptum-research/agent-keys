// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {Test} from "forge-std/Test.sol";
import {MockToken} from "./AgentPermission.t.sol";

interface IGatewayMintable {
    function mint(address to, uint256 amount) external;
}

/// Circle's Gateway minter on the destination chain as far as the CLI's
/// tests use it, written from Gateway's `Mints.sol` and `Attestations.sol`
/// (circlefin/evm-gateway-contracts at
/// c21d2d2e356d6566b6c7c3dde7ebcbdf1747590b): `gatewayMint` takes one
/// attestation (magic `0xff6fb334`, the destination's `maxBlockHeight`, the
/// spec's length, the spec's byte encoding) and the attestation signer's
/// signature over `keccak256(attestation)` as a signed message; it refuses
/// another signer, a set of attestations, an expired one, another domain or
/// minter, a caller the spec does not name, and a spec used before; then it
/// mints the spec's value of the destination token to the spec's recipient.
/// The spec hash it records is `keccak256` of the spec's bytes, the same as
/// the source wallet's.
contract GatewayMinterStandIn {
    bytes4 internal constant ATTESTATION_MAGIC = 0xff6fb334;
    bytes4 internal constant TRANSFER_SPEC_MAGIC = 0xca85def7;
    /// The spec's bytes without `hookData`: its fixed fields and the hook data's length.
    uint256 internal constant SPEC_FIXED = 340;

    uint32 public immutable domain;
    address public immutable attester;
    mapping(bytes32 transferSpecHash => bool) public isTransferSpecHashUsed;

    event AttestationUsed(
        address indexed token,
        address indexed recipient,
        bytes32 indexed transferSpecHash,
        uint32 sourceDomain,
        bytes32 sourceDepositor,
        bytes32 sourceSigner,
        uint256 value
    );

    constructor(uint32 domain_, address attester_) {
        (domain, attester) = (domain_, attester_);
    }

    function gatewayMint(bytes calldata attestationPayload, bytes calldata signature) external {
        _signed(attestationPayload, signature);
        require(attestationPayload.length >= 40, "MustHaveAtLeastOneAttestation");
        require(bytes4(attestationPayload[0:4]) == ATTESTATION_MAGIC, "InvalidAttestationMagic");
        require(uint256(bytes32(attestationPayload[4:36])) >= block.number, "AttestationExpiredAtIndex");
        uint256 length = uint32(bytes4(attestationPayload[36:40]));
        require(attestationPayload.length == 40 + length && length >= SPEC_FIXED, "InvalidAttestationLength");
        bytes calldata spec = attestationPayload[40:];
        require(bytes4(spec[0:4]) == TRANSFER_SPEC_MAGIC, "InvalidTransferSpecMagic");
        require(uint32(bytes4(spec[12:16])) == domain, "InvalidAttestationDestinationDomainAtIndex");
        require(_address(spec[48:80]) == address(this), "InvalidAttestationDestinationContractAtIndex");
        address caller = _address(spec[240:272]);
        require(caller == address(0) || caller == msg.sender, "InvalidAttestationDestinationCallerAtIndex");
        _mint(spec);
    }

    function _signed(bytes calldata payload, bytes calldata signature) internal view {
        require(signature.length == 65, "InvalidAttestationSigner");
        bytes32 h = keccak256(abi.encodePacked("\x19Ethereum Signed Message:\n32", keccak256(payload)));
        address signer = ecrecover(h, uint8(signature[64]), bytes32(signature[0:32]), bytes32(signature[32:64]));
        require(signer != address(0) && signer == attester, "InvalidAttestationSigner");
    }

    function _mint(bytes calldata spec) internal {
        uint256 value = uint256(bytes32(spec[272:304]));
        require(value > 0, "AttestationValueMustBePositiveAtIndex");
        bytes32 specHash = keccak256(spec);
        require(!isTransferSpecHashUsed[specHash], "TransferSpecHashUsed");
        isTransferSpecHashUsed[specHash] = true;
        address token = _address(spec[112:144]);
        address recipient = _address(spec[176:208]);
        IGatewayMintable(token).mint(recipient, value);
        emit AttestationUsed(
            token, recipient, specHash, uint32(bytes4(spec[8:12])), bytes32(spec[144:176]), bytes32(spec[208:240]), value
        );
    }

    function _address(bytes calldata word) internal pure returns (address) {
        return address(uint160(uint256(bytes32(word))));
    }
}

/// The stand-in holds what the CLI's tests rely on: it mints exactly the
/// attested spec once, and refuses what Circle's minter refuses.
contract GatewayMinterStandInTest is Test {
    uint32 internal constant THERE = 6;
    uint256 internal constant ATTESTER_KEY = 0xa77e57;

    GatewayMinterStandIn internal minter;
    MockToken internal token;
    address internal recipient = makeAddr("recipient");

    function setUp() public {
        minter = new GatewayMinterStandIn(THERE, vm.addr(ATTESTER_KEY));
        token = new MockToken();
    }

    function _w(address a) internal pure returns (bytes32) {
        return bytes32(uint256(uint160(a)));
    }

    function _spec(uint32 there, address minter_, address caller, uint256 value) internal view returns (bytes memory) {
        return bytes.concat(
            abi.encodePacked(bytes4(0xca85def7), uint32(1), uint32(26), there),
            abi.encodePacked(_w(address(0x77)), _w(minter_), _w(address(0x36)), _w(address(token))),
            abi.encodePacked(_w(address(0xacc7)), _w(recipient), _w(address(0xacc7)), _w(caller)),
            abi.encodePacked(value, bytes32(uint256(1)), uint32(0))
        );
    }

    function _attestation(bytes4 magic, uint256 height, bytes memory spec) internal pure returns (bytes memory) {
        return abi.encodePacked(magic, height, uint32(spec.length), spec);
    }

    function _sign(uint256 key, bytes memory payload) internal pure returns (bytes memory) {
        bytes32 h = keccak256(abi.encodePacked("\x19Ethereum Signed Message:\n32", keccak256(payload)));
        (uint8 v, bytes32 r, bytes32 s) = vm.sign(key, h);
        return abi.encodePacked(r, s, v);
    }

    function test_mintsTheAttestedSpecOnce() public {
        bytes memory spec = _spec(THERE, address(minter), address(0), 1e6);
        bytes memory a = _attestation(0xff6fb334, block.number, spec);
        minter.gatewayMint(a, _sign(ATTESTER_KEY, a));
        assertEq(token.balanceOf(recipient), 1e6);
        assertTrue(minter.isTransferSpecHashUsed(keccak256(spec)));
        vm.expectRevert("TransferSpecHashUsed");
        minter.gatewayMint(a, _sign(ATTESTER_KEY, a));
    }

    function test_refusesWhatCirclesMinterRefuses() public {
        bytes memory spec = _spec(THERE, address(minter), address(0), 1e6);
        bytes memory a = _attestation(0xff6fb334, block.number, spec);
        vm.expectRevert("InvalidAttestationSigner");
        minter.gatewayMint(a, _sign(ATTESTER_KEY + 1, a));
        bytes memory set = _attestation(0x1e12db71, block.number, spec);
        vm.expectRevert("InvalidAttestationMagic");
        minter.gatewayMint(set, _sign(ATTESTER_KEY, set));
        vm.roll(block.number + 1);
        bytes memory old = _attestation(0xff6fb334, block.number - 1, spec);
        vm.expectRevert("AttestationExpiredAtIndex");
        minter.gatewayMint(old, _sign(ATTESTER_KEY, old));
        bytes memory elsewhere = _attestation(0xff6fb334, block.number, _spec(THERE + 1, address(minter), address(0), 1e6));
        vm.expectRevert("InvalidAttestationDestinationDomainAtIndex");
        minter.gatewayMint(elsewhere, _sign(ATTESTER_KEY, elsewhere));
        bytes memory another = _attestation(0xff6fb334, block.number, _spec(THERE, address(0x22), address(0), 1e6));
        vm.expectRevert("InvalidAttestationDestinationContractAtIndex");
        minter.gatewayMint(another, _sign(ATTESTER_KEY, another));
        bytes memory held = _attestation(0xff6fb334, block.number, _spec(THERE, address(minter), address(0xbeef), 1e6));
        vm.expectRevert("InvalidAttestationDestinationCallerAtIndex");
        minter.gatewayMint(held, _sign(ATTESTER_KEY, held));
        bytes memory empty = _attestation(0xff6fb334, block.number, _spec(THERE, address(minter), address(0), 0));
        vm.expectRevert("AttestationValueMustBePositiveAtIndex");
        minter.gatewayMint(empty, _sign(ATTESTER_KEY, empty));
        assertEq(token.balanceOf(recipient), 0);
    }
}
