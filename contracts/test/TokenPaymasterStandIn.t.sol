// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {Test} from "forge-std/Test.sol";

import {IPaymaster} from "account-abstraction/interfaces/IPaymaster.sol";
import {PackedUserOperation} from "account-abstraction/interfaces/PackedUserOperation.sol";

/// Another party's paymaster that takes a token from the account for the gas
/// of the agent's operations, through the owner's allowance, as the CLI meets
/// one with `GAS_TOKEN_PAYMASTER` (#291). A stand-in for Circle Paymaster in
/// the CLI's local-chain tests (`a_token_paymaster_takes_the_gas_in_its_token`).
///
/// The token and the paymaster are one contract, and the token is taken in
/// validation, at the operation's most cost, from storage keyed by the
/// account (`keccak(account ‖ slot)`). So its validation passes the rules of
/// ERC-7562 unstaked, as the suite's gate asks of every operation it
/// includes: an unstaked paymaster may return no context, so it cannot take
/// the token in `postOp`, as Circle's does. It answers the two questions the
/// CLI asks of a token paymaster: `token()` and `additionalGasCharge()`.
contract TokenPaymasterStandIn is IPaymaster {
    /// EntryPoint v0.7, the only caller of the paymaster's two functions
    address public constant ENTRY_POINT = 0x0000000071727De22E5E9d8BAf0edAc6f37da032;
    /// The price of gas in the token: one unit (a millionth of a token) per gwei
    uint256 public constant WEI_PER_UNIT = 1e9;
    /// What the CLI adds its margin to for the `postOp` gas limit it sends
    uint256 public constant additionalGasCharge = 20_000;
    uint8 public constant decimals = 6;

    mapping(address => uint256) public balanceOf;
    /// What each account allows this paymaster to take; the token allows no other spender
    mapping(address => uint256) internal allowed;
    /// What this paymaster took from each account for gas
    mapping(address => uint256) public taken;

    function token() external view returns (address) {
        return address(this);
    }

    function mint(address to, uint256 amount) external {
        balanceOf[to] += amount;
    }

    function approve(address spender, uint256 amount) external returns (bool) {
        require(spender == address(this), "the paymaster is the only spender");
        allowed[msg.sender] = amount;
        return true;
    }

    function allowance(address owner, address spender) external view returns (uint256) {
        return spender == address(this) ? allowed[owner] : 0;
    }

    /// Takes the operation's most cost in the token, rounded up, within the
    /// account's allowance and balance; refuses the operation otherwise.
    function validatePaymasterUserOp(PackedUserOperation calldata userOp, bytes32, uint256 maxCost)
        external
        returns (bytes memory context, uint256 validationData)
    {
        require(msg.sender == ENTRY_POINT, "only the EntryPoint");
        uint256 units = (maxCost + WEI_PER_UNIT - 1) / WEI_PER_UNIT;
        address account = userOp.sender;
        if (allowed[account] < units || balanceOf[account] < units) return ("", 1);
        allowed[account] -= units;
        balanceOf[account] -= units;
        taken[account] += units;
        return ("", 0);
    }

    /// Never called: the paymaster returns no context.
    function postOp(PostOpMode, bytes calldata, uint256, uint256) external pure {
        revert("no context, no postOp");
    }
}

interface IPulled {
    function transferFrom(address from, address to, uint256 amount) external returns (bool);
}

/// A paymaster that takes what it likes: `takes` of the token for each
/// operation, whatever it costs, and more whenever it is asked to.
contract TakingPaymaster is IPaymaster {
    IPulled internal immutable token;
    uint256 internal immutable takes;

    constructor(address token_, uint256 takes_) {
        (token, takes) = (IPulled(token_), takes_);
    }

    function take(address from, uint256 amount) public {
        token.transferFrom(from, address(this), amount);
    }

    function validatePaymasterUserOp(PackedUserOperation calldata userOp, bytes32, uint256)
        external
        returns (bytes memory, uint256)
    {
        take(userOp.sender, takes);
        return ("", 0);
    }

    function postOp(PostOpMode, bytes calldata, uint256, uint256) external pure {
        revert("no context, no postOp");
    }
}

interface ISays1271 {
    function isValidSignature(bytes32 hash, bytes calldata signature) external view returns (bytes4);
}

/// The stand-in with USDC's EIP-3009 path over its own balances, so that one
/// token both pays an x402 seller and is billed for the gas of the operation
/// that registers the payment: the case of the starter mandate
/// `examples/mandates/x402-sellers-gas-in-token.json`, in the CLI's
/// local-chain test `a_starter_mandate_pays_x402_and_its_gas_in_one_token`.
/// The path is `MockUSDC`'s of `AgentPermission.t.sol`: an EIP-712 digest in
/// the token's domain, ERC-1271 for the account, one use of a nonce, the
/// window. Nothing of it is read in the paymaster's validation.
contract UsdcPaymasterStandIn is TokenPaymasterStandIn {
    mapping(address => mapping(bytes32 => bool)) public authorizationState;
    bytes32 public immutable DOMAIN_SEPARATOR;
    bytes32 public constant TRANSFER_WITH_AUTHORIZATION_TYPEHASH =
        0x7c7c6cdb67a18743f49ec6fa9b35f50d52ed05cbed4cc592e13b44501c1a2267;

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
        bytes32 structHash = keccak256(
            abi.encode(TRANSFER_WITH_AUTHORIZATION_TYPEHASH, from, to, value, validAfter, validBefore, nonce)
        );
        bytes32 digest = keccak256(abi.encodePacked(hex"1901", DOMAIN_SEPARATOR, structHash));
        (bool ok, bytes memory ret) = from.staticcall(abi.encodeCall(ISays1271.isValidSignature, (digest, signature)));
        require(ok && ret.length == 32 && abi.decode(ret, (bytes4)) == 0x1626ba7e, "FiatTokenV2: invalid signature");
        authorizationState[from][nonce] = true;
        balanceOf[from] -= value;
        balanceOf[to] += value;
    }
}

/// An account that vouches for one digest, and for no other.
contract VouchesForOne is ISays1271 {
    bytes32 public vouched;

    function vouch(bytes32 digest) external {
        vouched = digest;
    }

    function isValidSignature(bytes32 hash, bytes calldata) external view returns (bytes4) {
        return hash == vouched ? bytes4(0x1626ba7e) : bytes4(0xffffffff);
    }
}

/// The stand-in itself: it takes what it should and nothing past the allowance.
contract TokenPaymasterStandInTest is Test {
    TokenPaymasterStandIn internal pm;
    address internal constant ACCOUNT = address(0xACC);

    function setUp() public {
        pm = new TokenPaymasterStandIn();
        pm.mint(ACCOUNT, 10e6);
        vm.prank(ACCOUNT);
        pm.approve(address(pm), 3e6);
    }

    function _op() internal pure returns (PackedUserOperation memory op) {
        op.sender = ACCOUNT;
    }

    function test_takesTheMostCostWithinTheAllowance() public {
        vm.prank(pm.ENTRY_POINT());
        (bytes memory context, uint256 validation) = pm.validatePaymasterUserOp(_op(), bytes32(0), 2e15 + 1);
        assertEq(context.length, 0);
        assertEq(validation, 0);
        assertEq(pm.taken(ACCOUNT), 2e6 + 1);
        assertEq(pm.allowance(ACCOUNT, address(pm)), 3e6 - 2e6 - 1);
        assertEq(pm.balanceOf(ACCOUNT), 10e6 - 2e6 - 1);
        // past what is left of the allowance: refused, nothing taken
        vm.prank(pm.ENTRY_POINT());
        (, validation) = pm.validatePaymasterUserOp(_op(), bytes32(0), 1e15);
        assertEq(validation, 1);
        assertEq(pm.taken(ACCOUNT), 2e6 + 1);
    }

    function test_onlyTheEntryPointAndOnlyItself() public {
        vm.expectRevert(bytes("only the EntryPoint"));
        pm.validatePaymasterUserOp(_op(), bytes32(0), 1);
        vm.expectRevert(bytes("the paymaster is the only spender"));
        pm.approve(address(0xBEEF), 1);
        assertEq(pm.allowance(ACCOUNT, address(0xBEEF)), 0);
        assertEq(pm.token(), address(pm));
    }

    /// The stand-in with USDC's path: an authorization the account vouches
    /// for moves the stand-in's own balances, once and inside its window, and
    /// the gas it takes comes out of the same balance.
    function test_theUsdcPathMovesTheBalancesTheGasIsTakenFrom() public {
        UsdcPaymasterStandIn usdc = new UsdcPaymasterStandIn();
        VouchesForOne account = new VouchesForOne();
        address seller = address(0x5E11E2);
        usdc.mint(address(account), 10e6);
        vm.prank(address(account));
        usdc.approve(address(usdc), 3e6);
        bytes32 nonce = keccak256("one");
        uint256 end = block.timestamp + 60;
        bytes32 digest = keccak256(
            abi.encodePacked(
                hex"1901",
                usdc.DOMAIN_SEPARATOR(),
                keccak256(
                    abi.encode(
                        usdc.TRANSFER_WITH_AUTHORIZATION_TYPEHASH(),
                        address(account),
                        seller,
                        uint256(4e6),
                        uint256(0),
                        end,
                        nonce
                    )
                )
            )
        );
        // not vouched for: refused, nothing moved
        vm.expectRevert(bytes("FiatTokenV2: invalid signature"));
        usdc.transferWithAuthorization(address(account), seller, 4e6, 0, end, nonce, "");
        account.vouch(digest);
        // another amount under the same word: another digest, refused
        vm.expectRevert(bytes("FiatTokenV2: invalid signature"));
        usdc.transferWithAuthorization(address(account), seller, 4e6 + 1, 0, end, nonce, "");
        usdc.transferWithAuthorization(address(account), seller, 4e6, 0, end, nonce, "");
        assertEq(usdc.balanceOf(seller), 4e6);
        assertEq(usdc.balanceOf(address(account)), 6e6);
        assertTrue(usdc.authorizationState(address(account), nonce));
        // once
        vm.expectRevert(bytes("FiatTokenV2: authorization is used or canceled"));
        usdc.transferWithAuthorization(address(account), seller, 4e6, 0, end, nonce, "");
        // the gas comes out of what is left, as the parent takes it
        PackedUserOperation memory op;
        op.sender = address(account);
        vm.prank(usdc.ENTRY_POINT());
        (, uint256 validation) = usdc.validatePaymasterUserOp(op, bytes32(0), 2e15);
        assertEq(validation, 0);
        assertEq(usdc.balanceOf(address(account)), 4e6);
        assertEq(usdc.taken(address(account)), 2e6);
        // past its end: refused
        vm.warp(end + 1);
        vm.expectRevert(bytes("FiatTokenV2: authorization window"));
        usdc.transferWithAuthorization(address(account), seller, 1, 0, end, keccak256("two"), "");
    }
}
