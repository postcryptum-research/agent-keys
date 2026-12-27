// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import "./AgentPermission.t.sol";
import {TakingPaymaster, TokenPaymasterStandIn} from "./TokenPaymasterStandIn.t.sol";
import {WhitelistPaymaster} from "../src/WhitelistPaymaster.sol";
import {IEntryPoint as IAAEntryPoint} from "account-abstraction/interfaces/IEntryPoint.sol";
import {PaymasterPin} from "../src/policy/PolicyStorage.sol";
import {IAgentPolicy} from "../src/policy/IAgentPolicy.sol";
import {deployed} from "./Deployed.sol";

/// The gas of an agent's operation under its mandate (#514): a ceiling on
/// the price per gas, `maxFeePerGas`, written in the mandate (the
/// twenty-two-word form) and compared in validation with the operation's
/// own `gasFees`, the one price validation may read under ERC-7562; and
/// the paymasters the mandate accepts (the twenty-three-word form), a
/// sponsor that bills nothing or one that bills a limited token, whose most
/// cost is charged to that token. Driven through a Kernel account and the
/// EntryPoint.
contract GasPaymasterTest is AgentPermissionTest {
    PermissionId internal constant GAS_ID = PermissionId.wrap(0x67617331); // "gas1"
    uint64 internal constant CEILING = 2 gwei;

    /// The twenty-two-word form's parameters, as one struct: `abi.encode`
    /// of it is an offset word and then the parameters' own encoding.
    struct Gassed {
        address[] targets;
        bytes4[] selectors;
        uint128 maxValuePerOp;
        uint128 budget;
        uint48 validUntil;
        AgentPolicy.TokenCap[] tokens;
        uint48 validAfter;
        AgentPolicy.TokenPayees[] payees;
        uint32 period;
        AgentPolicy.Venue[] venues;
        AgentPolicy.IdCap[] ids;
        AgentPolicy.ShapeJudge[] shapes;
        AgentPolicy.NativeFace face;
        AgentPolicy.Predecessor carry;
        uint128 nativeTotal;
        AgentPolicy.TokenTotal[] tokenTotals;
        AgentPolicy.IdTotal[] idTotals;
        uint256 maxFeePerGas;
    }

    /// The twenty-three-word form's parameters: the twenty-two, then the
    /// paymasters.
    struct Named {
        address[] targets;
        bytes4[] selectors;
        uint128 maxValuePerOp;
        uint128 budget;
        uint48 validUntil;
        AgentPolicy.TokenCap[] tokens;
        uint48 validAfter;
        AgentPolicy.TokenPayees[] payees;
        uint32 period;
        AgentPolicy.Venue[] venues;
        AgentPolicy.IdCap[] ids;
        AgentPolicy.ShapeJudge[] shapes;
        AgentPolicy.NativeFace face;
        AgentPolicy.Predecessor carry;
        uint128 nativeTotal;
        AgentPolicy.TokenTotal[] tokenTotals;
        AgentPolicy.IdTotal[] idTotals;
        uint256 maxFeePerGas;
        AgentPolicy.GasPaymaster[] paymasters;
    }

    /// The counter's `increment` and value to it, under a ceiling of 1,000
    /// gwei, the paymasters `p` named, and a limit on `token` where it is not
    /// zero: 5 tokens of 6 decimals per operation, 8 in all, paid to nobody.
    function _named(AgentPolicy.GasPaymaster[] memory p, address token) internal view returns (bytes memory params) {
        Named memory n;
        n.targets = new address[](2);
        n.selectors = new bytes4[](2);
        (n.targets[0], n.selectors[0]) = (address(counter), Counter.increment.selector);
        (n.targets[1], n.selectors[1]) = (address(counter), bytes4(0));
        (n.maxValuePerOp, n.budget, n.validUntil, n.maxFeePerGas) = (MAX_VALUE, BUDGET, expiry, 1000 gwei);
        if (token != address(0)) {
            n.tokens = new AgentPolicy.TokenCap[](1);
            n.tokens[0] = AgentPolicy.TokenCap(token, 5e6, 8e6, bytes32(0));
        }
        n.paymasters = p;
        params = abi.encode(n);
        assembly ("memory-safe") {
            let len := sub(mload(params), 32)
            params := add(params, 32)
            mstore(params, len)
        }
    }

    function _one(address paymaster, address token, uint256 price)
        internal
        pure
        returns (AgentPolicy.GasPaymaster[] memory p)
    {
        p = new AgentPolicy.GasPaymaster[](1);
        p[0] = AgentPolicy.GasPaymaster(paymaster, token, price);
    }

    /// The counter's `increment` under `id` through `field`, at 1 gwei.
    function _through(PermissionId id, bytes memory field, uint256 preVerificationGas)
        internal
        view
        returns (PackedUserOperation memory op)
    {
        op = _op(
            _permissionNonce(id), _singleCall(address(counter), 0, abi.encodeWithSelector(Counter.increment.selector))
        );
        op.paymasterAndData = field;
        op.preVerificationGas = preVerificationGas;
        op.signature = abi.encodePacked(bytes1(0xff), _sign(AGENT, entryPoint.getUserOpHash(op)));
    }

    /// A sponsor the mandate names pays: nothing is counted against the
    /// native budget and the account's ether does not move. Any paymaster
    /// the mandate does not name is refused, by the policy.
    function test_paymaster_aSponsorBillsNothing() public {
        WhitelistPaymaster sponsor = WhitelistPaymaster(
            deployed("WhitelistPaymaster", abi.encode(IAAEntryPoint(address(entryPoint)), address(this)))
        );
        sponsor.deposit{value: 1 ether}();
        sponsor.setSponsored(acct, 1 ether, 0.1 ether);
        _installIdMandateWith(GAS_ID, _named(_one(address(sponsor), address(0), 0), address(0)));
        PaymasterPin memory pin =
            IAgentPolicy(address(policy)).paymaster(acct, bytes32(PermissionId.unwrap(GAS_ID)), address(sponsor));
        assertTrue(pin.named);
        assertEq(pin.token, address(0));
        uint256 ether_ = acct.balance + entryPoint.balanceOf(acct);
        _send(_through(GAS_ID, abi.encodePacked(address(sponsor), uint128(100_000), uint128(0)), 100_000));
        assertEq(counter.count(), 1);
        assertEq(_spent(GAS_ID), 0, "nothing counted for the account");
        assertEq(acct.balance + entryPoint.balanceOf(acct), ether_, "the account's ether did not move");
        // another sponsor, as able to pay, but not named: refused
        WhitelistPaymaster other = WhitelistPaymaster(
            deployed("WhitelistPaymaster", abi.encode(IAAEntryPoint(address(entryPoint)), address(this)))
        );
        other.deposit{value: 1 ether}();
        other.setSponsored(acct, 1 ether, 0.1 ether);
        _expectRefused(_through(GAS_ID, abi.encodePacked(address(other), uint128(100_000), uint128(0)), 100_000));
        assertFalse(
            IAgentPolicy(address(policy)).paymaster(acct, bytes32(PermissionId.unwrap(GAS_ID)), address(other)).named
        );
        assertEq(counter.count(), 1);
    }

    /// A token paymaster the mandate names: each operation through it is
    /// charged, to the token's cap per operation and budget, the most it can
    /// cost at the mandate's price, the bill the stand-in takes for the same
    /// figure (it takes in validation, rounded up, at one unit per gwei).
    /// Past the cap, or past the budget, the policy refuses the operation and
    /// nothing is taken; the native budget counts no gas.
    function test_paymaster_aTokenPaymastersBillIsChargedToItsToken() public {
        TokenPaymasterStandIn pm = new TokenPaymasterStandIn();
        entryPoint.depositTo{value: 1 ether}(address(pm));
        pm.mint(acct, 100e6);
        vm.prank(acct);
        pm.approve(address(pm), 50e6);
        // one unit (a millionth) per gwei: 10^9 units per native coin
        _installIdMandateWith(GAS_ID, _named(_one(address(pm), address(pm), 1e9), address(pm)));
        bytes32 id = bytes32(PermissionId.unwrap(GAS_ID));
        bytes memory field = abi.encodePacked(address(pm), uint128(100_000), uint128(20_000));
        // a figure whose bill, 5,120,000 units, passes the cap of 5 tokens per operation and not
        // the budget of 8: refused for the cap, nothing taken
        _expectRefused(_through(GAS_ID, field, 3_000_000));
        assertEq(pm.taken(acct), 0);
        // (1,000,000 + 1,000,000 + 100,000 + 100,000 + 20,000) gas at 1 gwei: 2,220,000 units
        _send(_through(GAS_ID, field, 100_000));
        assertEq(policy.tokenLimit(acct, id, address(pm)).spent, 2_220_000, "the most cost, charged to the token");
        assertEq(pm.taken(acct), 2_220_000, "what the paymaster took for the same figure");
        assertEq(_spent(GAS_ID), 0, "no gas counted against the native budget");
        // a wei more per gas: 2,220,000.00222 units, rounded up on both sides
        PackedUserOperation memory op = _through(GAS_ID, field, 100_000);
        op.gasFees = bytes32((uint256(1 gwei) << 128) | (1 gwei + 1));
        op.signature = abi.encodePacked(bytes1(0xff), _sign(AGENT, entryPoint.getUserOpHash(op)));
        _send(op);
        assertEq(policy.tokenLimit(acct, id, address(pm)).spent, 4_440_001);
        assertEq(pm.taken(acct), 4_440_001, "the bill rounded up, as the paymaster rounds");
        // one more within the cap reaches 6,660,001; a fourth would pass the budget of 8 tokens
        _send(_through(GAS_ID, field, 100_000));
        assertEq(policy.tokenLimit(acct, id, address(pm)).spent, 6_660_001);
        _expectRefused(_through(GAS_ID, field, 100_000));
        assertEq(pm.taken(acct), 6_660_001, "nothing past the budget");
        assertEq(counter.count(), 3);
    }

    /// What a named paymaster takes is its own code's reckoning, which the
    /// policy does not see: one that bills more than the mandate's price says
    /// takes past the cap per operation and the budget, and takes with no
    /// operation at all, whatever is charged. The owner's allowance bounds it,
    /// so it is one budget and no more (#561), as a venue's is.
    function test_paymaster_theAllowanceBoundsWhatItTakesNotTheCharge() public {
        TakingPaymaster pm = _taking(address(token), 8e6);
        bytes32 id = bytes32(PermissionId.unwrap(GAS_ID));
        bytes memory field = abi.encodePacked(address(pm), uint128(100_000), uint128(20_000));
        vm.prank(acct);
        token.approve(address(pm), 20e6);
        _send(_through(GAS_ID, field, 100_000));
        assertEq(policy.tokenLimit(acct, id, address(token)).spent, 2_220_000, "the charge, at the mandate's price");
        assertEq(token.balanceOf(address(pm)), 8e6, "what it took: past the cap of 5 and the charge");
        pm.take(acct, 8e6);
        assertEq(token.balanceOf(address(pm)), 16e6, "and again with no operation: twice the budget");
        // one budget of an allowance: once, by whatever way, and nothing past it
        vm.prank(acct);
        token.approve(address(pm), 8e6);
        pm.take(acct, 8e6);
        vm.expectRevert();
        pm.take(acct, 1);
        _expectRefused(_through(GAS_ID, field, 100_000));
        assertEq(token.balanceOf(address(pm)), 24e6);
    }

    /// A paymaster named without a token is a sponsor: the mandate charges
    /// nothing for it, which says nothing of what it takes. With an allowance
    /// it takes and nothing is counted; without one it cannot (#561).
    function test_paymaster_aSponsorTakesWhatAnAllowanceLetsIt() public {
        TakingPaymaster pm = _taking(address(0), 8e6);
        bytes32 id = bytes32(PermissionId.unwrap(GAS_ID));
        bytes memory field = abi.encodePacked(address(pm), uint128(100_000), uint128(20_000));
        PackedUserOperation memory op = _through(GAS_ID, field, 100_000);
        _expectRefused(op);
        assertEq(token.balanceOf(address(pm)), 0, "no allowance, nothing taken");
        vm.prank(acct);
        token.approve(address(pm), 8e6);
        _send(op);
        assertEq(token.balanceOf(address(pm)), 8e6);
        assertEq(policy.tokenLimit(acct, id, address(token)).spent, 0, "nothing counted");
    }

    /// A paymaster that takes `takes` of `token` for each operation, named in
    /// the mandate for `billed` at 10^9 units per native coin, or as a sponsor.
    function _taking(address billed, uint256 takes) internal returns (TakingPaymaster pm) {
        pm = new TakingPaymaster(address(token), takes);
        entryPoint.depositTo{value: 1 ether}(address(pm));
        token.mint(acct, 100e6);
        _installIdMandateWith(GAS_ID, _named(_one(address(pm), billed, billed == address(0) ? 0 : 1e9), address(token)));
    }

    /// A field shorter than its 52 fixed bytes names no paymaster for the
    /// EntryPoint, even where its first twenty bytes are a named one: refused.
    function test_paymaster_aCutFieldOfANamedOneIsRefused() public {
        address named = address(0xbeef);
        _installIdMandateWith(GAS_ID, _named(_one(named, address(0), 0), address(0)));
        bytes memory whole = abi.encodePacked(named, uint128(1), uint128(1));
        for (uint256 length = 1; length < 52; length++) {
            bytes memory field = new bytes(length);
            for (uint256 i; i < length; i++) {
                field[i] = whole[i];
            }
            assertEq(_gasVerdict(field), 1, "a cut field");
        }
        assertTrue(_gasVerdict(whole) != 1, "the whole field of the named one");
    }

    /// For any paymaster field, under a mandate that names one sponsor: an
    /// empty field passes with the account's gas counted; a field of 52
    /// bytes or more whose first twenty are the sponsor passes with nothing
    /// counted; every other field is refused, the zero address and the
    /// account among them.
    function testFuzz_paymaster_whoPaysIsWhatTheEntryPointReads(bytes memory field, uint8 which) public {
        address named = address(0xbeef);
        _installIdMandateWith(GAS_ID, _named(_one(named, address(0), 0), address(0)));
        // random bytes seldom name the sponsor, the zero address or the account: make some do
        address[3] memory start = [named, address(0), acct];
        if (field.length >= 20 && which % 2 == 0) {
            bytes20 a = bytes20(start[(which / 2) % 3]);
            for (uint256 i; i < 20; i++) {
                field[i] = a[i];
            }
        }
        bool namesTheSponsor = field.length >= 52 && address(bytes20(_head20(field))) == named;
        uint256 verdict = _gasVerdict(field);
        if (field.length == 0) {
            assertTrue(verdict != 1, "an empty field passes");
            assertEq(_spent(GAS_ID), GAS_PER_OP, "and the account's gas is counted");
        } else if (namesTheSponsor) {
            assertTrue(verdict != 1, "the named sponsor passes");
            assertEq(_spent(GAS_ID), 0, "and nothing is counted for the account");
        } else {
            assertEq(verdict, 1, "any other field is refused");
        }
    }

    function _head20(bytes memory field) internal pure returns (bytes20 h) {
        assembly ("memory-safe") {
            h := mload(add(field, 32))
        }
    }

    /// The policy asked directly, as Kernel asks it for `GAS_ID`.
    function _gasVerdict(bytes memory field) internal returns (uint256) {
        PackedUserOperation memory op = _op(
            _permissionNonce(GAS_ID),
            _singleCall(address(counter), 0, abi.encodeWithSelector(Counter.increment.selector))
        );
        op.paymasterAndData = field;
        vm.prank(acct);
        return policy.checkUserOpPolicy(bytes32(PermissionId.unwrap(GAS_ID)), op);
    }

    /// What install refuses in the twenty-three-word form, one case each:
    /// no paymaster, five, the zero address, the account, this policy, one
    /// named twice, a price without a token and a token without a price, a
    /// price past 88 bits, a token the mandate does not limit, and, for a
    /// token with a payee list, a paymaster off the list. The bill is a
    /// payment to the paymaster: on the list it installs.
    function test_paymaster_installRules() public {
        address token = address(token);
        _gasRefused(_named(new AgentPolicy.GasPaymaster[](0), address(0)));
        AgentPolicy.GasPaymaster[] memory five = new AgentPolicy.GasPaymaster[](5);
        for (uint256 i; i < 5; i++) {
            five[i] = AgentPolicy.GasPaymaster(address(uint160(0x5000 + i)), address(0), 0);
        }
        _gasRefused(_named(five, address(0)));
        _gasRefused(_named(_one(address(0), address(0), 0), address(0)));
        _gasRefused(_named(_one(address(this), address(0), 0), address(0)));
        _gasRefused(_named(_one(address(policy), address(0), 0), address(0)));
        AgentPolicy.GasPaymaster[] memory twice = new AgentPolicy.GasPaymaster[](2);
        (twice[0], twice[1]) =
        (
            AgentPolicy.GasPaymaster(address(0xbeef), address(0), 0),
            AgentPolicy.GasPaymaster(address(0xbeef), address(0), 0)
        );
        _gasRefused(_named(twice, address(0)));
        _gasRefused(_named(_one(address(0xbeef), address(0), 1), address(0)));
        _gasRefused(_named(_one(address(0xbeef), token, 0), token));
        _gasRefused(_named(_one(address(0xbeef), token, uint256(type(uint88).max) + 1), token));
        _gasRefused(_named(_one(address(0xbeef), token, 1e9), address(0)));
        // a token with a payee list: the paymaster off it refused, on it installed
        _gasRefused(_listed(address(0xCAFE)));
        this.installForGas(_listed(address(0xbeef)));
        assertTrue(
            IAgentPolicy(address(policy))
            .paymaster(address(this), bytes32(PermissionId.unwrap(GAS_ID)), address(0xbeef))
            .named
        );
        // four, the most, install
        policy.onUninstall(abi.encodePacked(bytes32(PermissionId.unwrap(GAS_ID))));
        AgentPolicy.GasPaymaster[] memory four = new AgentPolicy.GasPaymaster[](4);
        for (uint256 i; i < 4; i++) {
            four[i] = five[i];
        }
        this.installForGas(_named(four, address(0)));
    }

    /// `_named` with `token`'s `transfer` on the allow-list and the token's
    /// list `[payee]`, and 0xbeef billing it.
    function _listed(address payee) internal view returns (bytes memory params) {
        Named memory n;
        n.targets = new address[](1);
        n.selectors = new bytes4[](1);
        (n.targets[0], n.selectors[0]) = (address(token), MockToken.transfer.selector);
        (n.maxValuePerOp, n.budget, n.validUntil, n.maxFeePerGas) = (MAX_VALUE, BUDGET, expiry, 1000 gwei);
        n.tokens = new AgentPolicy.TokenCap[](1);
        n.tokens[0] = AgentPolicy.TokenCap(address(token), TOKEN_MAX, TOKEN_BUDGET, bytes32(0));
        n.payees = new AgentPolicy.TokenPayees[](1);
        n.payees[0] = AgentPolicy.TokenPayees(address(token), _oneAddress(payee));
        n.paymasters = _one(address(0xbeef), address(token), 1e9);
        params = abi.encode(n);
        assembly ("memory-safe") {
            let len := sub(mload(params), 32)
            params := add(params, 32)
            mstore(params, len)
        }
    }

    function _oneAddress(address a) internal pure returns (address[] memory list) {
        list = new address[](1);
        list[0] = a;
    }

    /// The counter's `increment` and value to it, under the ceiling `fee`.
    function _gassed(uint256 fee) internal view returns (Gassed memory g) {
        g.targets = new address[](2);
        g.selectors = new bytes4[](2);
        (g.targets[0], g.selectors[0]) = (address(counter), Counter.increment.selector);
        (g.targets[1], g.selectors[1]) = (address(counter), bytes4(0));
        (g.maxValuePerOp, g.budget, g.validUntil, g.maxFeePerGas) = (MAX_VALUE, BUDGET, expiry, fee);
    }

    /// `abi.encode` of a struct without its own offset word: the parameters.
    function _encoded(Gassed memory g) internal pure returns (bytes memory params) {
        params = abi.encode(g);
        assembly ("memory-safe") {
            let len := sub(mload(params), 32)
            params := add(params, 32)
            mstore(params, len)
        }
    }

    /// The counter's `increment` under `id`, offering `fee` per gas at most
    /// and `priority` to the bundler.
    function _priced(PermissionId id, uint256 fee, uint256 priority)
        internal
        view
        returns (PackedUserOperation memory op)
    {
        op = _op(
            _permissionNonce(id), _singleCall(address(counter), 0, abi.encodeWithSelector(Counter.increment.selector))
        );
        op.gasFees = bytes32((priority << 128) | fee);
        op.signature = abi.encodePacked(bytes1(0xff), _sign(AGENT, entryPoint.getUserOpHash(op)));
    }

    /// Up to the ceiling an operation passes, one wei above it is refused.
    /// The priority fee is not held: the EntryPoint never charges more per
    /// gas than `maxFeePerGas`, so that one figure bounds what is paid.
    function test_gas_aPriceAboveTheCeilingIsRefused() public {
        _installIdMandateWith(GAS_ID, _encoded(_gassed(CEILING)));
        assertEq(policy.maxFeePerGas(acct, bytes32(PermissionId.unwrap(GAS_ID))), CEILING);
        _send(_priced(GAS_ID, 1 gwei, 1 gwei));
        _send(_priced(GAS_ID, CEILING, 1 gwei));
        _expectRefused(_priced(GAS_ID, CEILING + 1, 1 gwei));
        // a priority above the ceiling, the price within it: what is paid is at most the price
        _send(_priced(GAS_ID, CEILING, CEILING * 10));
        assertEq(counter.count(), 3);
    }

    /// The gas the account pays for itself is counted against the native
    /// budget at the operation's own price, not at the ceiling: the
    /// EntryPoint takes at most the operation's price, and the ceiling bounds
    /// that price.
    function test_gas_theAccountsGasIsCountedAtTheOperationsPrice() public {
        _installIdMandateWith(GAS_ID, _encoded(_gassed(CEILING)));
        uint128 before = _spent(GAS_ID);
        _send(_priced(GAS_ID, 1 gwei, 1 gwei));
        assertEq(_spent(GAS_ID) - before, GAS_PER_OP, "at 1 gwei, below the ceiling of 2");
    }

    /// Under a native budget of 0 the account pays for no gas: an operation
    /// that names no paymaster is refused at any price but 0, at which the
    /// account is charged nothing and whoever sends it bears its gas. A
    /// sponsor the mandate names passes. A paymaster that bills the native
    /// token's ERC-20 face is refused: its bill is native value too.
    function test_gas_aZeroBudgetPaysForNoGas() public {
        (address sponsor, address biller) = (address(0xbeef), address(0xcafe));
        Named memory n;
        n.targets = new address[](1);
        n.selectors = new bytes4[](1);
        (n.targets[0], n.selectors[0]) = (address(counter), Counter.increment.selector);
        // the budget alone is 0: the cap per operation is not what refuses
        (n.maxValuePerOp, n.budget, n.validUntil, n.maxFeePerGas) = (MAX_VALUE, 0, expiry, 1000 gwei);
        n.tokens = new AgentPolicy.TokenCap[](1);
        n.tokens[0] = AgentPolicy.TokenCap(address(token), 5e6, 8e6, bytes32(0));
        n.face = AgentPolicy.NativeFace(address(token), 6);
        n.paymasters = new AgentPolicy.GasPaymaster[](2);
        n.paymasters[0] = AgentPolicy.GasPaymaster(sponsor, address(0), 0);
        // a bill of one unit, the least there is
        n.paymasters[1] = AgentPolicy.GasPaymaster(biller, address(token), 1);
        bytes memory params = abi.encode(n);
        assembly ("memory-safe") {
            let len := sub(mload(params), 32)
            params := add(params, 32)
            mstore(params, len)
        }
        _installIdMandateWith(GAS_ID, params);

        _expectRefused(_priced(GAS_ID, 1, 0));
        uint256 ether_ = acct.balance + entryPoint.balanceOf(acct);
        _send(_priced(GAS_ID, 0, 0));
        assertEq(counter.count(), 1, "a price of 0 passes");
        assertEq(acct.balance + entryPoint.balanceOf(acct), ether_, "and the account pays nothing");

        assertTrue(_gasVerdict(abi.encodePacked(sponsor, uint128(1), uint128(1))) != 1, "the sponsor passes");
        assertEq(_gasVerdict(abi.encodePacked(biller, uint128(1), uint128(1))), 1, "a bill in the face is refused");
    }

    /// What install refuses in the twenty-two-word form: a ceiling of 0 and
    /// one past 64 bits; a total without a period. It takes the form without
    /// totals and without a period. A reinstall of the id in a shorter form
    /// has no ceiling: the `Config` the id keeps is written at each install.
    function test_gas_installRules() public {
        bytes32 id = bytes32(PermissionId.unwrap(GAS_ID));
        _gasRefused(_encoded(_gassed(0)));
        _gasRefused(_encoded(_gassed(uint256(type(uint64).max) + 1)));
        Gassed memory g = _gassed(CEILING);
        g.nativeTotal = BUDGET;
        _gasRefused(_encoded(g));
        this.installForGas(_encoded(_gassed(type(uint64).max)));
        assertEq(policy.maxFeePerGas(address(this), id), type(uint64).max);
        policy.onUninstall(abi.encodePacked(id));
        address[] memory targets = new address[](1);
        bytes4[] memory selectors = new bytes4[](1);
        (targets[0], selectors[0]) = (address(counter), Counter.increment.selector);
        this.installForGas(
            abi.encode(targets, selectors, MAX_VALUE, BUDGET, expiry, new AgentPolicy.TokenCap[](0), uint48(0))
        );
        assertEq(policy.maxFeePerGas(address(this), id), 0, "none in the seven-word form");
        assertTrue(policy.isAllowed(address(this), id, address(counter), Counter.increment.selector));
    }

    /// A mandate of the seven-word form has no ceiling: an operation at any
    /// price is held by the native budget alone, as before #514.
    function test_gas_noCeilingInTheShorterForms() public {
        assertEq(policy.maxFeePerGas(acct, bytes32(PermissionId.unwrap(AGENT_ID))), 0);
        _send(_priced(AGENT_ID, 20 gwei, 1 gwei));
        assertEq(counter.count(), 1);
    }

    /// A first word that names no form is refused, whatever the words after
    /// it: each of the numbers of head words around the forms, over the
    /// twenty-two-word encoding of a mandate that installs as it is.
    function test_gas_aHeadOfNoFormIsRefused() public {
        bytes memory params = _encoded(_gassed(CEILING));
        uint8[14] memory none = [0, 1, 6, 9, 13, 15, 16, 17, 19, 20, 24, 25, 30, 64];
        for (uint256 i; i < none.length; i++) {
            bytes memory moved = bytes.concat(bytes32(uint256(none[i]) * 32), _after(params, 32));
            _gasRefused(moved);
        }
        this.installForGas(params);
    }

    function _after(bytes memory data, uint256 from) internal pure returns (bytes memory out) {
        out = new bytes(data.length - from);
        for (uint256 i; i < out.length; i++) {
            out[i] = data[from + i];
        }
    }

    function installForGas(bytes calldata params) external {
        policy.onInstall(abi.encodePacked(bytes32(PermissionId.unwrap(GAS_ID)), params));
    }

    function _gasRefused(bytes memory params) internal {
        vm.expectRevert(AgentPolicy.InvalidConfig.selector);
        this.installForGas(params);
    }
}
