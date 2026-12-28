// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {TradingTest} from "./Trading.t.sol";
import {TotalsTest} from "./Totals.t.sol";
import {GatewayWalletStandIn} from "./GatewayIntentDecoder.t.sol";
import {AgentPolicy} from "../src/AgentPolicy.sol";
import {GatewayIntentDecoder} from "../src/venues/GatewayIntentDecoder.sol";
import {PackedUserOperation} from "kernel/src/interfaces/PackedUserOperation.sol";
import {Kernel} from "kernel/src/Kernel.sol";
import {Execution} from "kernel/src/types/Structs.sol";
import {ExecMode, CallType} from "kernel/src/types/Types.sol";
import {CALLTYPE_BATCH} from "kernel/src/types/Constants.sol";
import {ExecLib} from "kernel/src/utils/ExecLib.sol";
import {ValidatorLib} from "kernel/src/utils/ValidationTypeLib.sol";
import {deployed} from "./Deployed.sol";

/// Transfers at Circle's Gateway under a mandate: the agent registers a burn
/// intent, the policy asks `GatewayIntentDecoder`, charges the intent's value
/// and fee cap, and the account vouches for exactly that intent's digest
/// until the intent's `vouchUntil`, which is what Circle asks it once before
/// it signs the burn with its own key. The agent deposits into the wallet
/// only through the decoder, uncharged, out of the owner's allowance.
/// The wallet is a stand-in (`GatewayWalletStandIn`).
contract GatewayTradingTest is TradingTest {
    /// This chain's Circle domain (Arc testnet's) and the destination's (Base Sepolia's).
    uint32 internal constant HERE = 26;
    uint32 internal constant THERE = 6;
    /// The longest the account vouches for an intent, and Circle's fee cap on each route.
    uint32 internal constant VOUCH = 1 hours;
    uint256 internal constant FEE_CAP = 2e6;
    bytes32 internal constant SEPARATOR = 0x23a37920eca61226c76d13c4462857a362147e4b18da665dba894fa297ae4f34;
    /// A total over the mandate's life, above one budget.
    uint128 internal constant USD_TOTAL = 600e6;

    GatewayWalletStandIn internal wallet;
    GatewayIntentDecoder internal gateway;
    address internal minter = makeAddr("the minter there");
    address internal usdThere = makeAddr("the dollar token there");
    address internal listed = makeAddr("a listed recipient");

    // --- the world ---

    function _gatewayWorld() internal {
        _world();
        wallet = new GatewayWalletStandIn(HERE, SEPARATOR);
        wallet.support(address(usd));
        gateway = GatewayIntentDecoder(deployed("GatewayIntentDecoder", abi.encode(address(wallet))));
    }

    /// A mandate with the Gateway venue, and the owner's allowance to the wallet: one budget.
    function _gateway() internal {
        _gatewayWorld();
        _install(TRD_ID, _params(DAY, _venues(address(gateway), address(gateway).codehash, keccak256(_config()))));
        _allowance();
    }

    function _allowance() internal {
        vm.prank(acct);
        usd.approve(address(wallet), USD_BUDGET);
    }

    /// To the account itself or to one listed recipient, in the dollar token, at most `FEE_CAP` of fee.
    function _config() internal view returns (bytes memory) {
        GatewayIntentDecoder.Config memory c;
        c.maxLife = VOUCH;
        c.deposits = true;
        c.routes = new GatewayIntentDecoder.Route[](2);
        c.routes[0] = GatewayIntentDecoder.Route(address(usd), THERE, minter, usdThere, address(0), FEE_CAP);
        c.routes[1] = GatewayIntentDecoder.Route(address(usd), THERE, minter, usdThere, listed, FEE_CAP);
        return abi.encode(c);
    }

    function _w(address a) internal pure returns (bytes32) {
        return bytes32(uint256(uint160(a)));
    }

    /// An intent of the account to its own address there, vouched for until `until`.
    function _intent(uint256 value, uint256 fee, uint256 until)
        internal
        view
        returns (GatewayIntentDecoder.Intent memory i)
    {
        i.maxBlockHeight = 90_000_000;
        i.maxFee = fee;
        i.version = 1;
        i.sourceDomain = HERE;
        i.destinationDomain = THERE;
        i.sourceContract = _w(address(wallet));
        i.destinationContract = _w(minter);
        i.sourceToken = _w(address(usd));
        i.destinationToken = _w(usdThere);
        i.sourceDepositor = _w(acct);
        i.destinationRecipient = _w(acct);
        i.sourceSigner = _w(acct);
        i.value = value;
        i.salt = keccak256(abi.encode(value, fee, until));
        i.vouchUntil = uint48(until);
    }

    function _soonIntent(uint256 value) internal view returns (GatewayIntentDecoder.Intent memory) {
        return _intent(value, 1e6, block.timestamp + 15 minutes);
    }

    function _intentCall(GatewayIntentDecoder.Intent memory i) internal view returns (bytes memory) {
        return abi.encodeCall(AgentPolicy.orderRegister, (address(gateway), _config(), abi.encode(i)));
    }

    function _registerIntent(GatewayIntentDecoder.Intent memory i) internal {
        _send(_tradeOp(_today(), address(policy), 0, _intentCall(i)));
    }

    function _refusedIntent(GatewayIntentDecoder.Intent memory i) internal {
        uint256 spent = _usdSpent();
        _expectRefused(_tradeOp(_today(), address(policy), 0, _intentCall(i)));
        assertEq(_usdSpent(), spent, "a refused intent charges nothing");
        assertFalse(_vouched(wallet.digestOf(i)), "and is not vouched for");
    }

    /// Circle's ask: the account's 70-byte permission signature over the intent's digest.
    function _accept(GatewayIntentDecoder.Intent memory i) internal {
        wallet.accept(i, _orderSignature(wallet.digestOf(i)));
    }

    function _acceptReverts(GatewayIntentDecoder.Intent memory i) internal {
        bytes memory signature = _orderSignature(wallet.digestOf(i));
        vm.expectRevert();
        wallet.accept(i, signature);
    }

    function _depositCall(uint256 value) internal view returns (bytes memory) {
        return abi.encodeCall(GatewayWalletStandIn.deposit, (address(usd), value));
    }

    /// The registration of one call at the wallet, and another as the leg after it.
    function _legs(bytes memory registered, bytes memory made) internal view returns (Execution[] memory legs) {
        legs = new Execution[](2);
        legs[0] = Execution(
            address(policy), 0, abi.encodeCall(AgentPolicy.orderRegister, (address(gateway), _config(), registered))
        );
        legs[1] = Execution(address(wallet), 0, made);
    }

    function _batch(Execution[] memory legs) internal view returns (PackedUserOperation memory op) {
        bytes memory callData = abi.encodeWithSelector(
            Kernel.execute.selector, ExecMode.wrap(bytes32(CallType.unwrap(CALLTYPE_BATCH))), ExecLib.encodeBatch(legs)
        );
        op = _op(_permissionNonce(TRD_ID), callData);
        op.signature = abi.encodePacked(
            bytes1(0), bytes8(uint64(6)), bytes6(_today()), bytes1(0xff), _sign(AGENT, entryPoint.getUserOpHash(op))
        );
    }

    function _deposit(uint256 value) internal {
        _send(_batch(_legs(_depositCall(value), _depositCall(value))));
    }

    // --- the intent's life ---

    function test_gateway_registeredChargedAndVouchedUntilItsTime() public {
        _gateway();
        GatewayIntentDecoder.Intent memory i = _soonIntent(150e6);
        bytes32 digest = wallet.digestOf(i);
        assertFalse(_vouched(digest), "nothing is vouched for before it is registered");
        _acceptReverts(i);

        _registerIntent(i);
        assertEq(_usdSpent(), 151e6, "charged at registration: the value and the fee cap");
        assertEq(policy.x402Pending(acct, TRD, digest).value, 151e6);
        assertEq(policy.x402Pending(acct, TRD, digest).validBefore, i.vouchUntil);
        assertTrue(_vouched(digest));
        assertTrue(gateway.untouched(acct, abi.encode(i)));

        // an intent one unit different is another digest
        GatewayIntentDecoder.Intent memory other = _soonIntent(150e6);
        other.value += 1;
        assertFalse(_vouched(wallet.digestOf(other)));
        // the same intent inside a set of intents is another digest, never registered
        bytes32 structHash = keccak256(
            abi.encode(
                0x8b99d17a83a2dd1add9fc2a450e22732c7e8564aa110ab99c20485a7a10ba37c,
                i.maxBlockHeight,
                i.maxFee,
                _specHash(i)
            )
        );
        bytes32 set = keccak256(
            abi.encodePacked(
                hex"1901",
                SEPARATOR,
                keccak256(
                    abi.encode(
                        0xe30760cf7d79e3521ad1553a73a6c6f8d33226ea613eaa29ceda6de148fbd07a,
                        keccak256(abi.encodePacked(structHash))
                    )
                )
            )
        );
        assertEq(keccak256(abi.encodePacked(hex"1901", SEPARATOR, structHash)), digest);
        assertFalse(_vouched(set), "a set holding the intent");

        // up to and at its time, and not after
        vm.warp(i.vouchUntil);
        assertTrue(_vouched(digest));
        vm.warp(uint256(i.vouchUntil) + 1);
        assertFalse(_vouched(digest), "past vouchUntil the account says no");
        _acceptReverts(i);
    }

    /// The EIP-712 struct hash of the intent's spec, built here.
    function _specHash(GatewayIntentDecoder.Intent memory i) internal pure returns (bytes32) {
        return keccak256(
            bytes.concat(
                abi.encode(
                    gatewayTransferSpecTypeHash(),
                    i.version,
                    i.sourceDomain,
                    i.destinationDomain,
                    i.sourceContract,
                    i.destinationContract,
                    i.sourceToken
                ),
                abi.encode(
                    i.destinationToken,
                    i.sourceDepositor,
                    i.destinationRecipient,
                    i.sourceSigner,
                    i.destinationCaller,
                    i.value,
                    i.salt,
                    keccak256("")
                )
            )
        );
    }

    function gatewayTransferSpecTypeHash() internal pure returns (bytes32) {
        return 0x44409c7ba8872720f5fc290d2788c2d70a3905b7ca1cdb2ffa152791a69e089b;
    }

    function test_gateway_theSameIntentRegistersOnce() public {
        _gateway();
        GatewayIntentDecoder.Intent memory i = _soonIntent(100e6);
        _registerIntent(i);
        _expectRefused(_tradeOp(_today(), address(policy), 0, _intentCall(i)));
        assertEq(_usdSpent(), 101e6);
    }

    /// The listed recipient is the other route: allowed, and charged the same.
    function test_gateway_toTheListedRecipient() public {
        _gateway();
        GatewayIntentDecoder.Intent memory i = _soonIntent(100e6);
        i.destinationRecipient = _w(listed);
        _registerIntent(i);
        assertTrue(_vouched(wallet.digestOf(i)));
        assertEq(_usdSpent(), 101e6);
    }

    function test_gateway_refusals() public {
        _gateway();
        // another recipient
        GatewayIntentDecoder.Intent memory i = _soonIntent(100e6);
        i.destinationRecipient = _w(makeAddr("anybody else"));
        _refusedIntent(i);
        // another destination domain, another minter, another token there
        i = _soonIntent(100e6);
        i.destinationDomain = 0;
        _refusedIntent(i);
        i = _soonIntent(100e6);
        i.destinationContract = _w(makeAddr("another minter"));
        _refusedIntent(i);
        i = _soonIntent(100e6);
        i.destinationToken = _w(makeAddr("another token there"));
        _refusedIntent(i);
        // a fee above the route's cap
        i = _intent(100e6, FEE_CAP + 1, block.timestamp + 15 minutes);
        _refusedIntent(i);
        // another balance, a delegate's signature
        i = _soonIntent(100e6);
        i.sourceDepositor = _w(makeAddr("another depositor"));
        _refusedIntent(i);
        i = _soonIntent(100e6);
        i.sourceSigner = _w(makeAddr("a delegate"));
        _refusedIntent(i);
        // a third party holding the mint
        i = _soonIntent(100e6);
        i.destinationCaller = _w(makeAddr("a third party"));
        _refusedIntent(i);
        // another chain's wallet, another contract, another format
        i = _soonIntent(100e6);
        i.sourceDomain = THERE;
        _refusedIntent(i);
        i = _soonIntent(100e6);
        i.sourceContract = _w(makeAddr("another wallet"));
        _refusedIntent(i);
        i = _soonIntent(100e6);
        i.version = 2;
        _refusedIntent(i);
        // nothing to send; no end
        i = _soonIntent(0);
        _refusedIntent(i);
        i = _soonIntent(100e6);
        i.vouchUntil = 0;
        _refusedIntent(i);
        // and the intent as it should be
        _registerIntent(_soonIntent(100e6));
        assertEq(_usdSpent(), 101e6);
    }

    /// The value and the fee cap together are held to the token's cap per
    /// operation and its budget, as a transfer is.
    function test_gateway_heldToTheCapAndTheBudget() public {
        _gateway();
        // over the cap per operation by the fee alone
        _refusedIntent(_intent(USD_MAX - FEE_CAP + 1, FEE_CAP, block.timestamp + 15 minutes));
        _registerIntent(_intent(USD_MAX - FEE_CAP, FEE_CAP, block.timestamp + 15 minutes));
        _registerIntent(_intent(USD_MAX - FEE_CAP, FEE_CAP, block.timestamp + 16 minutes));
        assertEq(_usdSpent(), 2 * USD_MAX);
        // 100 left of the budget
        _refusedIntent(_intent(99e6, 1e6 + 1, block.timestamp + 15 minutes));
        _registerIntent(_intent(99e6, 1e6, block.timestamp + 15 minutes));
        assertEq(_usdSpent(), USD_BUDGET);
        _refusedIntent(_intent(1, 0, block.timestamp + 17 minutes));
        // the next period brings the budget back; nothing is given back before it
        vm.warp((uint256(_today()) + 1) * DAY + 1 hours);
        _registerIntent(_intent(USD_MAX - FEE_CAP, FEE_CAP, block.timestamp + 15 minutes));
        assertEq(_usdSpent(), USD_MAX);
    }

    /// The same under a total over the mandate's life (#470): a fresh period
    /// does not bring back what the total has counted.
    function test_gateway_heldToTheTotal() public {
        _gatewayWorld();
        _install(TRD_ID, _withTotal());
        _allowance();
        _registerIntent(_intent(USD_MAX - FEE_CAP, FEE_CAP, block.timestamp + 15 minutes));
        _registerIntent(_intent(USD_MAX - FEE_CAP, FEE_CAP, block.timestamp + 16 minutes));
        _registerIntent(_intent(99e6, 1e6, block.timestamp + 15 minutes));
        // the next period: the budget is back, the total has 100 left
        vm.warp((uint256(_today()) + 1) * DAY + 1 hours);
        _refusedIntent(_intent(USD_MAX - FEE_CAP, FEE_CAP, block.timestamp + 15 minutes));
        _refusedIntent(_intent(99e6, 1e6 + 1, block.timestamp + 15 minutes));
        _registerIntent(_intent(99e6, 1e6, block.timestamp + 15 minutes));
        (, uint128 totalSpent) = policy.tokenTotal(acct, TRD, address(usd));
        assertEq(totalSpent, USD_TOTAL);
        _refusedIntent(_intent(1, 0, block.timestamp + 17 minutes));
    }

    /// The twenty-one-word form: the trading mandate of `_params`, with a total of the dollar token.
    function _withTotal() internal view returns (bytes memory params) {
        TotalsTest.Mandate memory m;
        (m.targets, m.selectors) = _targets();
        (m.maxValuePerOp, m.budget, m.validUntil, m.period) = (MAX_VALUE, BUDGET, tradingExpiry, DAY);
        m.tokens = new AgentPolicy.TokenCap[](1);
        m.tokens[0] = AgentPolicy.TokenCap(address(usd), USD_MAX, USD_BUDGET, bytes32(0));
        m.venues = _venues(address(gateway), address(gateway).codehash, keccak256(_config()));
        m.tokenTotals = new AgentPolicy.TokenTotal[](1);
        m.tokenTotals[0] = AgentPolicy.TokenTotal(address(usd), USD_TOTAL);
        // `abi.encode` of a struct is an offset word and then its fields
        params = abi.encode(m);
        assembly ("memory-safe") {
            let len := sub(mload(params), 32)
            params := add(params, 32)
            mstore(params, len)
        }
    }

    /// The account vouches from the registration on, for at most the
    /// config's life: an end past it is not yet registered, an end already
    /// over is no longer, and an end past the period is refused.
    function test_gateway_theVouchingTimeIsWithinItsLife() public {
        _gateway();
        // past the longest life from now: not yet
        _refusedIntent(_intent(10e6, 1e6, block.timestamp + VOUCH + 1));
        _registerIntent(_intent(10e6, 1e6, block.timestamp + VOUCH));
        // already over: no longer
        _refusedIntent(_intent(11e6, 1e6, block.timestamp - 1));
        // ending now: still
        _registerIntent(_intent(12e6, 1e6, block.timestamp));
        // past the period it is charged in
        vm.warp(_periodEnd() - 30 minutes);
        _refusedIntent(_intent(13e6, 1e6, uint256(_periodEnd()) + 1));
        _registerIntent(_intent(13e6, 1e6, _periodEnd()));
        assertEq(_usdSpent(), 10e6 + 12e6 + 13e6 + 3e6);
    }

    // --- Circle asks once ---

    /// Circle asks the account once, when it accepts the transfer, and burns
    /// later with its own key: a pause or a revoke of the mandate stops the
    /// intents Circle has not accepted yet, and not one it has.
    function test_gateway_aPauseOrARevokeStopsOnlyWhatCircleHasNotAccepted() public {
        _gateway();
        _deposit(100e6);
        GatewayIntentDecoder.Intent memory first = _soonIntent(10e6);
        GatewayIntentDecoder.Intent memory second = _soonIntent(20e6);
        _registerIntent(first);
        _registerIntent(second);
        _accept(first);

        // the owner pauses the venue: the account no longer vouches
        vm.prank(acct);
        policy.pause(acct, TRD, address(gateway), true);
        assertFalse(_vouched(wallet.digestOf(second)));
        _acceptReverts(second);
        // the accepted one burns without asking, its fee within its cap, once
        wallet.burn(first, 0.5e6);
        assertEq(wallet.availableBalance(address(usd), acct), 100e6 - 10.5e6);
        assertFalse(gateway.untouched(acct, abi.encode(first)));
        vm.expectRevert(bytes("TransferSpecHashUsed"));
        wallet.burn(first, 0);

        // lifted: vouched again, within its time
        vm.prank(acct);
        policy.pause(acct, TRD, address(gateway), false);
        assertTrue(_vouched(wallet.digestOf(second)));
        // revoked: no longer, for good
        _send(_rootOp(_singleCall(acct, 0, _uninstallCall(ValidatorLib.permissionToIdentifier(TRD_ID)))));
        assertFalse(_vouched(wallet.digestOf(second)));
        _acceptReverts(second);
    }

    // --- the deposit ---

    function test_gateway_theAgentDepositsThroughTheDecoder() public {
        _gateway();
        uint256 before = usd.balanceOf(acct);
        _deposit(50e6);
        assertEq(wallet.availableBalance(address(usd), acct), 50e6, "the account's balance in the wallet");
        assertEq(usd.balanceOf(acct), before - 50e6);
        assertEq(_usdSpent(), 0, "a deposit is not charged");
        assertEq(usd.allowance(acct, address(wallet)), USD_BUDGET - 50e6, "it comes out of the owner's allowance");
        // the allowance bounds the deposits
        _expectRefusedExecution(_batch(_legs(_depositCall(USD_BUDGET), _depositCall(USD_BUDGET))));
        _deposit(USD_BUDGET - 50e6);
        assertEq(usd.allowance(acct, address(wallet)), 0);
    }

    /// A deposit beyond the allowance passes validation and reverts in the
    /// wallet: the EntryPoint takes the operation's gas and nothing moves.
    function _expectRefusedExecution(PackedUserOperation memory op) internal {
        uint256 held = wallet.availableBalance(address(usd), acct);
        _send(op);
        assertEq(wallet.availableBalance(address(usd), acct), held, "nothing deposited");
    }

    function test_gateway_aDepositIsExactlyTheJudgedCall() public {
        _gateway();
        // registered as 50 and made as 60
        _expectRefused(_batch(_legs(_depositCall(50e6), _depositCall(60e6))));
        // the wallet without a registration
        _expectRefused(_tradeOp(_today(), address(wallet), 0, _depositCall(50e6)));
        // a registration with no call after it
        Execution[] memory alone = new Execution[](1);
        alone[0] = _legs(_depositCall(50e6), "")[0];
        _expectRefused(_batch(alone));
        // a deposit registered and a delegate added instead
        bytes memory delegate = abi.encodeCall(GatewayWalletStandIn.addDelegate, (address(usd), makeAddr("x")));
        _expectRefused(_batch(_legs(_depositCall(50e6), delegate)));
        // with native value
        vm.deal(acct, 1 ether);
        Execution[] memory valued = _legs(_depositCall(50e6), _depositCall(50e6));
        valued[1].value = 1;
        _expectRefused(_batch(valued));
        // at another contract
        Execution[] memory elsewhere = _legs(_depositCall(50e6), _depositCall(50e6));
        elsewhere[1].target = address(counter);
        _expectRefused(_batch(elsewhere));
        assertEq(wallet.availableBalance(address(usd), acct), 0);
        assertEq(usd.allowance(acct, address(wallet)), USD_BUDGET);
    }

    // --- the wallet is no target ---

    /// `addDelegate` would name a signer with the whole balance, outside the
    /// mandate, whose intents outlive its removal; every other wallet call
    /// but the judged deposit is out of the agent's reach.
    function test_gateway_theWalletsOtherCallsAreOutOfReach() public {
        _gateway();
        assertTrue(policy.venuePlace(acct, address(wallet)), "the wallet is a venue place");
        assertTrue(policy.venuePlace(acct, address(gateway)), "and the decoder");
        address delegate = makeAddr("a delegate");
        bytes[5] memory calls = [
            abi.encodeCall(GatewayWalletStandIn.addDelegate, (address(usd), delegate)),
            abi.encodeCall(GatewayWalletStandIn.removeDelegate, (address(usd), delegate)),
            abi.encodeCall(GatewayWalletStandIn.depositFor, (address(usd), delegate, 1e6)),
            abi.encodeCall(GatewayWalletStandIn.initiateWithdrawal, (address(usd), 1e6)),
            abi.encodeCall(GatewayWalletStandIn.withdraw, (address(usd)))
        ];
        for (uint256 k; k < calls.length; k++) {
            // by itself
            _expectRefused(_tradeOp(_today(), address(wallet), 0, calls[k]));
            // registered as the decoder's call
            _expectRefused(_batch(_legs(calls[k], calls[k])));
        }
        assertFalse(wallet.isDelegate(address(usd), acct, delegate));
        assertEq(_usdSpent(), 0);
    }

    /// A mandate that names the wallet as a target is refused, with the
    /// Gateway venue or after it, under any mandate of the account.
    function test_gateway_aMandateNamingTheWalletIsRefused() public {
        _gatewayWorld();
        (address[] memory targets, bytes4[] memory selectors) = _targets();
        (targets[2], selectors[2]) = (address(wallet), GatewayWalletStandIn.addDelegate.selector);
        AgentPolicy.Venue[] memory venue = _venues(address(gateway), address(gateway).codehash, keccak256(_config()));
        _refusedInstall(_paramsFor(targets, selectors, DAY, venue));
        // the control, then a second mandate that names the wallet
        _install(TRD_ID, _params(DAY, venue));
        _refusedInstall(_paramsFor(targets, selectors, DAY, new AgentPolicy.Venue[](0)));
    }

    // --- ERC-7562 ---

    /// The registration reads no storage of the decoder or of the wallet:
    /// the decoder's answer comes from its code and the operation alone.
    function test_gateway_theRegistrationTouchesNeitherTheDecoderNorTheWallet() public {
        _gateway();
        vm.record();
        _registerIntent(_soonIntent(100e6));
        (bytes32[] memory reads, bytes32[] memory writes) = vm.accesses(address(gateway));
        assertEq(reads.length + writes.length, 0, "the decoder's storage");
        (reads, writes) = vm.accesses(address(wallet));
        assertEq(reads.length + writes.length, 0, "the wallet's storage");
        assertEq(_usdSpent(), 101e6);
    }
}
