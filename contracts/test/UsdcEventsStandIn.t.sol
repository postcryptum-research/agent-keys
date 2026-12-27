// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {Test} from "forge-std/Test.sol";

interface IERC1271Wallet {
    function isValidSignature(bytes32 hash, bytes calldata signature) external view returns (bytes4);
}

/// The EIP-3009 side of USDC FiatToken v2.2 with the two events it emits
/// when it marks a nonce, as far as the CLI's tests use it (`x402 payments`,
/// #666): `AuthorizationUsed` by a transfer, `AuthorizationCanceled` by a
/// cancellation. Both leave `authorizationState` true, and only the first
/// paid anybody. `MockUSDC` of `AgentPermission.t.sol` emits neither, and
/// stands in the same tests for a token that names no transaction.
///
/// A cancellation asks for no signature here. Who may cancel is the real
/// token's rule, the authorizer's signature, and not what this stand-in is
/// for: it is here for what a cancellation leaves on the chain.
contract UsdcEventsStandIn {
    event AuthorizationUsed(address indexed authorizer, bytes32 indexed nonce);
    event AuthorizationCanceled(address indexed authorizer, bytes32 indexed nonce);

    bytes32 public constant TRANSFER_WITH_AUTHORIZATION_TYPEHASH =
        0x7c7c6cdb67a18743f49ec6fa9b35f50d52ed05cbed4cc592e13b44501c1a2267;
    bytes32 public immutable DOMAIN_SEPARATOR;
    mapping(address => uint256) public balanceOf;
    mapping(address => mapping(bytes32 => bool)) public authorizationState;

    constructor() {
        DOMAIN_SEPARATOR = keccak256(
            abi.encode(
                keccak256("EIP712Domain(string name,string version,uint256 chainId,address verifyingContract)"),
                keccak256("USDC"),
                keccak256("2"),
                block.chainid,
                address(this)
            )
        );
    }

    function mint(address to, uint256 amount) external {
        balanceOf[to] += amount;
    }

    function transferWithAuthorization(
        address from,
        address to,
        uint256 value,
        uint256 validAfter,
        uint256 validBefore,
        bytes32 nonce,
        bytes calldata signature
    ) external {
        require(block.timestamp > validAfter && block.timestamp < validBefore, "FiatTokenV2: authorization window");
        require(!authorizationState[from][nonce], "FiatTokenV2: authorization is used or canceled");
        bytes32 structHash =
            keccak256(abi.encode(TRANSFER_WITH_AUTHORIZATION_TYPEHASH, from, to, value, validAfter, validBefore, nonce));
        bytes32 digest = keccak256(abi.encodePacked(hex"1901", DOMAIN_SEPARATOR, structHash));
        require(IERC1271Wallet(from).isValidSignature(digest, signature) == 0x1626ba7e, "FiatTokenV2: invalid signature");
        authorizationState[from][nonce] = true;
        emit AuthorizationUsed(from, nonce);
        balanceOf[from] -= value;
        balanceOf[to] += value;
    }

    function cancelAuthorization(address authorizer, bytes32 nonce) external {
        require(!authorizationState[authorizer][nonce], "FiatTokenV2: authorization is used or canceled");
        authorizationState[authorizer][nonce] = true;
        emit AuthorizationCanceled(authorizer, nonce);
    }
}

/// A wallet that vouches for one digest.
contract VouchingWallet {
    bytes32 public vouched;

    function vouch(bytes32 digest) external {
        vouched = digest;
    }

    function isValidSignature(bytes32 hash, bytes calldata) external view returns (bytes4) {
        return hash == vouched ? bytes4(0x1626ba7e) : bytes4(0xffffffff);
    }
}

/// The stand-in does what the CLI's tests take it to do.
contract UsdcEventsStandInTest is Test {
    event AuthorizationUsed(address indexed authorizer, bytes32 indexed nonce);
    event AuthorizationCanceled(address indexed authorizer, bytes32 indexed nonce);

    UsdcEventsStandIn internal token;
    VouchingWallet internal wallet;
    address internal constant PAYEE = address(0xBEEF);
    bytes32 internal constant NONCE = keccak256("nonce");

    function setUp() public {
        vm.warp(1_000_000);
        token = new UsdcEventsStandIn();
        wallet = new VouchingWallet();
        token.mint(address(wallet), 1_000);
    }

    function _digest(uint256 value, uint256 validBefore, bytes32 nonce) internal view returns (bytes32) {
        bytes32 structHash = keccak256(
            abi.encode(token.TRANSFER_WITH_AUTHORIZATION_TYPEHASH(), address(wallet), PAYEE, value, 0, validBefore, nonce)
        );
        return keccak256(abi.encodePacked(hex"1901", token.DOMAIN_SEPARATOR(), structHash));
    }

    function test_aTransferMarksTheNonceSaysSoAndPays() public {
        wallet.vouch(_digest(250, block.timestamp + 60, NONCE));
        vm.expectEmit(true, true, false, true, address(token));
        emit AuthorizationUsed(address(wallet), NONCE);
        token.transferWithAuthorization(address(wallet), PAYEE, 250, 0, block.timestamp + 60, NONCE, "");
        assertTrue(token.authorizationState(address(wallet), NONCE));
        assertEq(token.balanceOf(PAYEE), 250);
        assertEq(token.balanceOf(address(wallet)), 750);
    }

    function test_aCancellationMarksTheNonceSaysSoAndPaysNobody() public {
        vm.expectEmit(true, true, false, true, address(token));
        emit AuthorizationCanceled(address(wallet), NONCE);
        token.cancelAuthorization(address(wallet), NONCE);
        assertTrue(token.authorizationState(address(wallet), NONCE));
        assertEq(token.balanceOf(PAYEE), 0);
        // and the authorization it cancelled moves nothing after it
        wallet.vouch(_digest(250, block.timestamp + 60, NONCE));
        vm.expectRevert("FiatTokenV2: authorization is used or canceled");
        token.transferWithAuthorization(address(wallet), PAYEE, 250, 0, block.timestamp + 60, NONCE, "");
        assertEq(token.balanceOf(PAYEE), 0);
    }

    function test_aMarkedNonceIsNotMarkedAgain() public {
        wallet.vouch(_digest(250, block.timestamp + 60, NONCE));
        token.transferWithAuthorization(address(wallet), PAYEE, 250, 0, block.timestamp + 60, NONCE, "");
        vm.expectRevert("FiatTokenV2: authorization is used or canceled");
        token.cancelAuthorization(address(wallet), NONCE);
        vm.expectRevert("FiatTokenV2: authorization is used or canceled");
        token.transferWithAuthorization(address(wallet), PAYEE, 250, 0, block.timestamp + 60, NONCE, "");
        assertEq(token.balanceOf(PAYEE), 250);
    }

    function test_whatTheWalletDoesNotVouchForOrIsOutOfItsWindowMovesNothing() public {
        // another amount than the one vouched for
        wallet.vouch(_digest(250, block.timestamp + 60, NONCE));
        vm.expectRevert("FiatTokenV2: invalid signature");
        token.transferWithAuthorization(address(wallet), PAYEE, 251, 0, block.timestamp + 60, NONCE, "");
        // at its end: the window is open before `validBefore` only
        wallet.vouch(_digest(250, block.timestamp, NONCE));
        vm.expectRevert("FiatTokenV2: authorization window");
        token.transferWithAuthorization(address(wallet), PAYEE, 250, 0, block.timestamp, NONCE, "");
        assertFalse(token.authorizationState(address(wallet), NONCE));
        assertEq(token.balanceOf(PAYEE), 0);
    }
}
