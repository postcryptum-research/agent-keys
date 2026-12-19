// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import "./AgentPermission.t.sol";

/// The gas of an agent's operation under its mandate (#514): a ceiling on
/// the price per gas, `maxFeePerGas`, written in the mandate (the
/// twenty-two-word form) and compared in validation with the operation's
/// own `gasFees`, the one price validation may read under ERC-7562. Driven
/// through a Kernel account and the EntryPoint.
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
    function _priced(PermissionId id, uint256 fee, uint256 priority) internal view returns (PackedUserOperation memory op) {
        op = _op(_permissionNonce(id), _singleCall(address(counter), 0, abi.encodeWithSelector(Counter.increment.selector)));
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
        this.installForGas(abi.encode(targets, selectors, MAX_VALUE, BUDGET, expiry, new AgentPolicy.TokenCap[](0), uint48(0)));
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
        uint8[14] memory none = [0, 1, 6, 9, 13, 15, 16, 17, 19, 20, 23, 24, 30, 64];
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
