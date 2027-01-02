// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {Vm, VmSafe} from "forge-std/Vm.sol";
import {AgentPolicy} from "../src/AgentPolicy.sol";
import {IAgentPolicy} from "../src/policy/IAgentPolicy.sol";
import {PolicyInstall} from "../src/policy/PolicyInstall.sol";
import {PolicyRecords} from "../src/policy/PolicyRecords.sol";
import {PolicyViews} from "../src/policy/PolicyViews.sol";
import {deployPolicy} from "./PolicyParts.sol";
import {FuzzAccount, PolicyFuzzBase, SettledNonces} from "./PolicyFuzz.t.sol";
import {PackedUserOperation} from "kernel/src/interfaces/PackedUserOperation.sol";
import {deployed} from "./Deployed.sol";

/// Asks a contract by STATICCALL, as another contract's view would.
contract StaticReader {
    function ask(address target, bytes calldata question) external view returns (bool ok, bytes memory answer) {
        (ok, answer) = target.staticcall(question);
    }
}

/// Runs a contract's code on its own storage, as the policy runs its parts.
contract DelegateCaller {
    function run(address code, bytes calldata data) external returns (bool ok) {
        (ok,) = code.delegatecall(data);
    }
}

/// The policy in parts (#251, the second step of the division): the views
/// in `PolicyViews` and `setGuardian` and `pause` in `PolicyInstall`,
/// reached through `AgentPolicy`'s fallback by DELEGATECALL; each part
/// deployed on its own and held to its code hash at the policy's
/// construction. What every view answers through the fallback against the
/// build before the division is `PolicyFuzzViews` (`PolicyFuzz.t.sol`).
contract PolicyPartsTest is PolicyFuzzBase {
    IAgentPolicy internal policy;
    address internal install;
    address internal views;
    address internal records;

    /// The test is the caller of `DelegateCaller.run`, and so the account an
    /// install it runs is for: it answers what the install asks an account.
    function entrypoint() external pure returns (address) {
        return 0x0000000071727De22E5E9d8BAf0edAc6f37da032;
    }

    function validationConfig(bytes21) external pure returns (uint32, address) {
        return (0, address(0));
    }

    function setUp() public {
        account = new FuzzAccount();
        bytes memory nonces = address(new SettledNonces()).code;
        vm.etch(TOKEN_A, nonces);
        vm.etch(TOKEN_B, nonces);
        policy = deployPolicy(NONCE_ASSERT);
        (install, views, records) = (policy.INSTALL(), policy.VIEWS(), policy.RECORDS());
        account.install(policy, _installData(policy, true));
    }

    // --- the selectors ---

    /// The policy's own functions: its dispatcher answers them.
    function _own() internal pure returns (bytes4[18] memory) {
        return [
            IAgentPolicy.VERSION.selector,
            IAgentPolicy.SAFE_EXEC_TRANSACTION.selector,
            IAgentPolicy.MULTI_SEND.selector,
            IAgentPolicy.NONCE_CHECK.selector,
            IAgentPolicy.TRANSFER_WITH_AUTHORIZATION_TYPEHASH.selector,
            IAgentPolicy.NONCE_ASSERT.selector,
            IAgentPolicy.INSTALL.selector,
            IAgentPolicy.VIEWS.selector,
            IAgentPolicy.RECORDS.selector,
            AgentPolicy.idAsset.selector,
            AgentPolicy.x402Authorize.selector,
            AgentPolicy.orderRegister.selector,
            AgentPolicy.onInstall.selector,
            AgentPolicy.onUninstall.selector,
            AgentPolicy.isModuleType.selector,
            AgentPolicy.isInitialized.selector,
            AgentPolicy.checkUserOpPolicy.selector,
            AgentPolicy.checkSignaturePolicy.selector
        ];
    }

    /// What the fallback's table routes: two to `PolicyInstall`, then the
    /// twenty-five views to `PolicyViews`, then two to `PolicyRecords`.
    function _routed() internal pure returns (bytes4[29] memory) {
        return [
            IAgentPolicy.setGuardian.selector,
            IAgentPolicy.pause.selector,
            IAgentPolicy.usedIds.selector,
            IAgentPolicy.configs.selector,
            IAgentPolicy.period.selector,
            IAgentPolicy.maxFeePerGas.selector,
            IAgentPolicy.paymaster.selector,
            IAgentPolicy.spentBefore.selector,
            IAgentPolicy.tokenSpentBefore.selector,
            IAgentPolicy.totalSpentBefore.selector,
            IAgentPolicy.tokenTotalSpentBefore.selector,
            IAgentPolicy.guardianBefore.selector,
            IAgentPolicy.pausedBefore.selector,
            IAgentPolicy.total.selector,
            IAgentPolicy.tokenTotal.selector,
            IAgentPolicy.idTotal.selector,
            IAgentPolicy.venuePlace.selector,
            IAgentPolicy.venue.selector,
            IAgentPolicy.isAllowed.selector,
            IAgentPolicy.tokenLimit.selector,
            IAgentPolicy.payeeAllowed.selector,
            IAgentPolicy.x402Pending.selector,
            IAgentPolicy.venuePaid.selector,
            IAgentPolicy.guardian.selector,
            IAgentPolicy.nativeFace.selector,
            IAgentPolicy.paused.selector,
            IAgentPolicy.pauseFlags.selector,
            IAgentPolicy.x402Reclaim.selector,
            IAgentPolicy.venueReclaim.selector
        ];
    }

    function _known(bytes4 s) internal pure returns (bool) {
        bytes4[18] memory own = _own();
        bytes4[29] memory routed = _routed();
        for (uint256 i; i < own.length; i++) {
            if (own[i] == s) return true;
        }
        for (uint256 i; i < routed.length; i++) {
            if (routed[i] == s) return true;
        }
        return false;
    }

    /// The interface names every function at the policy's address once: the
    /// policy's own, those it routes, and nothing else. The routed ones are
    /// the parts' own selectors, so the table and the parts cannot part.
    function test_parts_theInterfaceIsThePolicyAndItsTable() public pure {
        bytes4[29] memory routed = _routed();
        assertEq(routed[0], PolicyInstall.setGuardian.selector);
        assertEq(routed[1], PolicyInstall.pause.selector);
        assertEq(routed[2], PolicyViews.usedIds.selector);
        assertEq(routed[6], PolicyViews.paymaster.selector);
        assertEq(routed[11], PolicyViews.guardianBefore.selector);
        assertEq(routed[12], PolicyViews.pausedBefore.selector);
        assertEq(routed[26], PolicyViews.pauseFlags.selector);
        assertEq(routed[27], PolicyRecords.x402Reclaim.selector);
        assertEq(routed[28], PolicyRecords.venueReclaim.selector);
        // nothing twice
        for (uint256 i; i < 29; i++) {
            for (uint256 j = i + 1; j < 29; j++) {
                assertTrue(routed[i] != routed[j]);
            }
            bytes4[18] memory own = _own();
            for (uint256 j; j < 18; j++) {
                assertTrue(routed[i] != own[j]);
            }
        }
        // the install's own entry point is the policy's, never routed, and so are
        // the records' two registrations, which validation alone runs
        assertEq(PolicyInstall.onInstall.selector, AgentPolicy.onInstall.selector);
        for (uint256 i; i < 29; i++) {
            assertTrue(
                routed[i] != PolicyRecords.registerX402.selector && routed[i] != PolicyRecords.registerOrder.selector
            );
        }
    }

    // --- the views, through the fallback ---

    /// A view answers through the fallback in a plain call, as `eth_call`
    /// asks it, and inside another contract's STATICCALL alike: the part
    /// writes nothing, so the static frame holds. Asked of `PolicyViews` at
    /// its own address, a view reads that contract's storage, which holds no
    /// mandate.
    function test_parts_aViewAnswersInACallAndInAStaticCall() public {
        StaticReader reader = new StaticReader();
        address a = address(account);
        bytes[5] memory asks = [
            abi.encodeCall(IAgentPolicy.usedIds, (a)),
            abi.encodeCall(IAgentPolicy.configs, (a, ID)),
            abi.encodeCall(IAgentPolicy.tokenLimit, (a, ID, TOKEN_A)),
            abi.encodeCall(IAgentPolicy.isAllowed, (a, ID, COUNTER, INCREMENT)),
            abi.encodeCall(IAgentPolicy.spentBefore, (a, ID, 0))
        ];
        for (uint256 i; i < asks.length; i++) {
            (bool called, bytes memory direct) = address(policy).call(asks[i]);
            (bool asked, bytes memory staticAnswer) = reader.ask(address(policy), asks[i]);
            assertEq(called, asked, "a call and a static call disagree");
            assertEq(direct, staticAnswer, "a call and a static call answer otherwise");
        }
        // the values, read through the interface
        assertEq(policy.usedIds(a), 1);
        assertTrue(policy.isAllowed(a, ID, COUNTER, INCREMENT));
        assertEq(policy.tokenLimit(a, ID, TOKEN_A).budget, A_BUDGET);
        (uint48 validUntil,,,,,) = policy.configs(a, ID);
        assertEq(validUntil, 2_000_000_000);
        // a carry view's refusal comes back as the part raised it
        vm.expectRevert(IAgentPolicy.NotEnded.selector);
        policy.spentBefore(a, ID, 0);
        // the part on its own storage: no mandate there
        assertEq(PolicyViews(views).usedIds(a), 0);
        assertFalse(PolicyViews(views).isAllowed(a, ID, COUNTER, INCREMENT));
    }

    /// `setGuardian` and `pause` write: in a static frame they revert, and
    /// through a call they write the policy's storage, the account the
    /// caller in the part as in the policy.
    function test_parts_theInstallsTwoFunctionsWriteThePolicysStorage() public {
        address guardian = makeAddr("guardian");
        vm.prank(address(account));
        (bool ok,) =
            address(policy).staticcall{gas: 1_000_000}(abi.encodeCall(IAgentPolicy.setGuardian, (ID, guardian)));
        assertFalse(ok, "a write in a static frame");
        assertEq(policy.guardian(address(account), ID), address(0));
        vm.prank(address(account));
        policy.setGuardian(ID, guardian);
        assertEq(policy.guardian(address(account), ID), guardian);
        // not a module of the mandate: the part's own error, at the policy's address
        vm.prank(guardian);
        vm.expectRevert(IAgentPolicy.NotAModule.selector);
        policy.pause(address(account), ID, address(0xDEAD), true);
        // someone else: refused
        vm.expectRevert(IAgentPolicy.NotTheGuardian.selector);
        policy.pause(address(account), ID, address(0xDEAD), true);
    }

    /// A selector neither the policy nor its table knows reverts, with
    /// nothing, as before the division; so do calldata shorter than a
    /// selector and a view called with value.
    function testFuzz_parts_anUnknownSelectorReverts(bytes4 s, bytes calldata rest) public {
        vm.assume(!_known(s));
        (bool ok, bytes memory answer) = address(policy).call(abi.encodePacked(s, rest));
        assertFalse(ok, "an unknown selector was answered");
        assertEq(answer.length, 0, "an unknown selector reverted with words");
    }

    function test_parts_shortCalldataAndValueRevert() public {
        bytes[4] memory short = [bytes(""), hex"24", hex"244d", hex"244d6c"];
        for (uint256 i; i < short.length; i++) {
            (bool ok,) = address(policy).call(short[i]);
            assertFalse(ok, "calldata shorter than a selector was answered");
        }
        vm.deal(address(this), 1 ether);
        (bool paid,) = address(policy).call{value: 1}(abi.encodeCall(IAgentPolicy.usedIds, (address(account))));
        assertFalse(paid, "a view took value");
        assertEq(address(policy).balance, 0);
    }

    /// Whatever the calldata, a call the fallback takes reaches the policy
    /// and its three parts and nothing else: the table is code, and only the
    /// three immutables are ever called (a reclaim asks its token only for a
    /// registration, which arbitrary arguments never name). Half the runs
    /// use a routed selector with arbitrary arguments, half an arbitrary one.
    function testFuzz_parts_theFallbackReachesItsPartsOnly(uint8 pick, bytes4 any, bytes calldata rest, address caller)
        public
    {
        bytes4[29] memory routed = _routed();
        bytes4 s = pick % 2 == 0 ? routed[pick % 29] : any;
        bytes4[18] memory own = _own();
        for (uint256 i; i < own.length; i++) {
            vm.assume(s != own[i]);
        }
        vm.startStateDiffRecording();
        vm.prank(caller);
        (bool ok,) = address(policy).call(abi.encodePacked(s, rest));
        Vm.AccountAccess[] memory accesses = vm.stopAndReturnStateDiff();
        if (!_known(s)) assertFalse(ok, "an unknown selector was answered");
        for (uint256 i; i < accesses.length; i++) {
            // what the policy and its parts reach: the test's own calls, to the policy and to
            // the cheat codes, are not theirs
            address by = accesses[i].accessor;
            if (by != address(policy) && by != install && by != views && by != records) continue;
            address reached = accesses[i].account;
            assertTrue(
                reached == address(policy) || reached == install || reached == views || reached == records,
                string.concat(
                    "the fallback reached other code: ",
                    vm.toString(reached),
                    " kind ",
                    vm.toString(uint256(accesses[i].kind))
                )
            );
            // the parts only by DELEGATECALL
            if (reached == install || reached == views || reached == records) {
                assertTrue(
                    accesses[i].kind == VmSafe.AccountAccessKind.DelegateCall,
                    "a part reached other than by DELEGATECALL"
                );
            }
        }
    }

    // --- validation reaches the records part only ---

    /// Validation, of every shape the mandate admits or refuses, and the
    /// ERC-1271 answer, reach neither the views nor the install code: no
    /// view and no install code runs in validation (ERC-7562, house rule 4).
    /// The one part validation runs is `PolicyRecords`, by DELEGATECALL
    /// only, and only for a leg that registers an x402 authorization or an
    /// order; the ERC-1271 answer stays the policy's own. The traced runs of
    /// the CLI's local-chain tests hold the same on a real account.
    function testFuzz_parts_validationReachesTheRecordsOnly(uint256 seed) public {
        rng = seed;
        for (uint256 n; n < 8; n++) {
            Leg[] memory legs = _legs();
            bool registers;
            for (uint256 i; i < legs.length; i++) {
                if (legs[i].target == address(policy) && bytes4(legs[i].data) == IAgentPolicy.x402Authorize.selector) {
                    registers = true;
                }
            }
            PackedUserOperation memory op = _op(_execute(legs, _below(2) == 0));
            vm.startStateDiffRecording();
            _try(policy, op);
            account.vouches(policy, ID, bytes32(_next()));
            Vm.AccountAccess[] memory accesses = vm.stopAndReturnStateDiff();
            for (uint256 i; i < accesses.length; i++) {
                assertTrue(accesses[i].account != views, "validation reached the views");
                assertTrue(accesses[i].account != install, "validation reached the install code");
                if (accesses[i].accessor == address(policy)) {
                    assertTrue(accesses[i].kind != VmSafe.AccountAccessKind.Call, "validation called by CALL");
                }
                if (accesses[i].account == records && accesses[i].kind != VmSafe.AccountAccessKind.Resume) {
                    assertTrue(registers, "validation reached the records part without a registration");
                    // a DELEGATECALL keeps the caller: the account, as Kernel calls the policy
                    assertEq(accesses[i].accessor, address(account), "the records part reached for another");
                    assertTrue(
                        accesses[i].kind == VmSafe.AccountAccessKind.DelegateCall,
                        "the records part reached other than by DELEGATECALL"
                    );
                    // its reads and writes are the policy's storage, not its own
                    for (uint256 j; j < accesses[i].storageAccesses.length; j++) {
                        assertEq(accesses[i].storageAccesses[j].account, address(policy), "the records' own storage");
                    }
                }
            }
        }
    }

    /// A registration through the seam: the x402 leg runs in the records
    /// part by DELEGATECALL, and what it records and charges is in the
    /// policy's storage, read back through the policy's views and vouched
    /// for by its ERC-1271 answer.
    function test_parts_anX402RegistrationRunsInTheRecordsPart() public {
        uint256 value = 7;
        bytes32 nonce = bytes32(uint256(0x5eed));
        Leg[] memory legs = new Leg[](1);
        legs[0] = Leg(
            address(policy),
            0,
            abi.encodeCall(IAgentPolicy.x402Authorize, (TOKEN_B, address(account), P1, value, 0, 1_000_000, nonce))
        );
        vm.startStateDiffRecording();
        (bool ok,) = _try(policy, _plainOp(_execute(legs, true)));
        Vm.AccountAccess[] memory accesses = vm.stopAndReturnStateDiff();
        assertTrue(ok, "the registration was refused");
        bool delegated;
        for (uint256 i; i < accesses.length; i++) {
            if (accesses[i].account != records) continue;
            delegated = true;
            assertTrue(accesses[i].kind == VmSafe.AccountAccessKind.DelegateCall);
            assertEq(accesses[i].accessor, address(account));
            for (uint256 j; j < accesses[i].storageAccesses.length; j++) {
                assertEq(accesses[i].storageAccesses[j].account, address(policy), "the records' own storage");
            }
        }
        assertTrue(delegated, "the registration did not run in the records part");
        assertEq(policy.tokenLimit(address(account), ID, TOKEN_B).spent, value, "the charge");
        bytes32 digest = _digestB(P1, value, 1_000_000, nonce);
        assertEq(policy.x402Pending(address(account), ID, digest).value, value, "the record");
        assertTrue(account.vouches(policy, ID, digest) != 1, "the policy vouches for the record");
        // nothing of it at the records part's own address
        assertEq(PolicyViews(views).x402Pending(address(account), ID, digest).value, 0);
    }

    /// An operation of `callData` that pays its own gas, cheaply: no draw of
    /// the generator's can refuse it for its gas or its paymaster.
    function _plainOp(bytes memory callData) internal view returns (PackedUserOperation memory op) {
        op.sender = address(account);
        op.callData = callData;
        op.accountGasLimits = bytes32((uint256(100_000) << 128) | 100_000);
        op.preVerificationGas = 50_000;
        op.gasFees = bytes32(uint256(1 gwei));
    }

    /// A reclaim through the fallback runs in the records part, on the
    /// policy's storage, with the account as the caller: the charge comes
    /// back to the policy's count, the record goes, and `X402Reclaimed` is
    /// the policy's event, at its address. Not before `validBefore`, not in
    /// a static frame, not twice; called on the records part directly, the
    /// same reclaim finds nothing of the account there and changes nothing
    /// at the policy.
    function test_parts_aReclaimRunsInTheRecordsThroughTheFallback() public {
        uint256 value = 9;
        uint256 validBefore = 1_000_000;
        bytes32 nonce = bytes32(uint256(0x7ec1a1));
        Leg[] memory legs = new Leg[](1);
        legs[0] = Leg(
            address(policy),
            0,
            abi.encodeCall(IAgentPolicy.x402Authorize, (TOKEN_B, address(account), P1, value, 0, validBefore, nonce))
        );
        (bool ok,) = _try(policy, _plainOp(_execute(legs, true)));
        assertTrue(ok, "the registration was refused");
        bytes32 digest = _digestB(P1, value, validBefore, nonce);
        bytes memory reclaim = abi.encodeCall(IAgentPolicy.x402Reclaim, (ID, TOKEN_B, P1, value, 0, validBefore, nonce));
        // still live
        vm.prank(address(account));
        vm.expectRevert(IAgentPolicy.X402StillLive.selector);
        (ok,) = address(policy).call(reclaim);
        vm.warp(validBefore);
        // the records part on its own: nothing of the account's there
        vm.prank(address(account));
        vm.expectRevert(IAgentPolicy.X402NotRegistered.selector);
        (ok,) = records.call(reclaim);
        assertEq(policy.tokenLimit(address(account), ID, TOKEN_B).spent, value);
        // in a static frame: it writes, so it fails, and nothing moves
        vm.prank(address(account));
        (ok,) = address(policy).staticcall{gas: 1_000_000}(reclaim);
        assertFalse(ok, "a reclaim in a static frame");
        // through the policy: its event, at its address, and its counts
        vm.expectEmit(true, true, false, true, address(policy));
        emit IAgentPolicy.X402Reclaimed(address(account), ID, digest, value);
        vm.prank(address(account));
        (ok,) = address(policy).call(reclaim);
        assertTrue(ok, "the reclaim through the fallback");
        assertEq(policy.tokenLimit(address(account), ID, TOKEN_B).spent, 0, "the charge back");
        assertEq(policy.x402Pending(address(account), ID, digest).value, 0, "the record gone");
        // once
        vm.prank(address(account));
        vm.expectRevert(IAgentPolicy.X402NotRegistered.selector);
        (ok,) = address(policy).call(reclaim);
    }

    /// The digest of an x402 authorization of `TOKEN_B` from the account.
    function _digestB(address to, uint256 value, uint256 validBefore, bytes32 nonce) internal view returns (bytes32) {
        bytes32 structHash = keccak256(
            abi.encode(
                policy.TRANSFER_WITH_AUTHORIZATION_TYPEHASH(), address(account), to, value, 0, validBefore, nonce
            )
        );
        return keccak256(abi.encodePacked(hex"1901", B_DOMAIN, structHash));
    }

    /// The records part on its own changes nothing of any account at the
    /// policy: called directly, by an account, with a registration that the
    /// policy would take, or run by another contract's DELEGATECALL, it
    /// writes its own storage or that contract's, and the policy's
    /// registrations, counters and ERC-1271 answer stay as they were. Its two
    /// registrations are no entry of the policy's either: called there, they
    /// revert with nothing.
    function test_parts_theRecordsAloneChangeNothingOfAnAccount() public {
        bytes32 m = keccak256(abi.encode(ID, uint32(0)));
        bytes32 nonce = bytes32(uint256(0xd1ec7));
        bytes memory leg =
            abi.encodeCall(IAgentPolicy.x402Authorize, (TOKEN_B, address(account), P1, 5, 0, 1_000_000, nonce));
        bytes32 digest = _digestB(P1, 5, 1_000_000, nonce);
        vm.startStateDiffRecording();
        // called directly by the account: its own storage holds no limit, so no registration
        vm.prank(address(account));
        assertFalse(PolicyRecords(records).registerX402(m, leg), "a registration at the part's own address");
        vm.prank(address(account));
        (bool asked,) = records.call(abi.encodeCall(PolicyRecords.registerOrder, (m, leg)));
        // run by another contract's DELEGATECALL: that contract's storage
        DelegateCaller caller = new DelegateCaller();
        caller.run(records, abi.encodeCall(PolicyRecords.registerX402, (m, leg)));
        Vm.AccountAccess[] memory accesses = vm.stopAndReturnStateDiff();
        assertTrue(asked, "an order's registration called directly");
        for (uint256 i; i < accesses.length; i++) {
            for (uint256 j; j < accesses[i].storageAccesses.length; j++) {
                assertTrue(accesses[i].storageAccesses[j].account != address(policy), "the policy's storage touched");
            }
        }
        assertEq(policy.x402Pending(address(account), ID, digest).value, 0);
        assertEq(policy.tokenLimit(address(account), ID, TOKEN_B).spent, 0);
        assertEq(account.vouches(policy, ID, digest), 1, "the policy vouches for nothing it did not register");
        // the two registrations are not the policy's entries
        bytes4[2] memory notEntries = [PolicyRecords.registerX402.selector, PolicyRecords.registerOrder.selector];
        for (uint256 i; i < 2; i++) {
            vm.prank(address(account));
            (bool ok, bytes memory answer) = address(policy).call(abi.encodeWithSelector(notEntries[i], m, leg));
            assertFalse(ok, "a registration called on the policy");
            assertEq(answer.length, 0);
        }
    }

    function _legs() internal returns (Leg[] memory legs) {
        legs = new Leg[](1 + _below(3));
        for (uint256 i; i < legs.length; i++) {
            uint256 k = _below(4);
            if (k == 0) {
                legs[i] = _plainLeg();
            } else if (k == 1) {
                legs[i] = _tokenLeg();
            } else if (k == 2) {
                // an x402 registration: the policy's own entry point
                legs[i] = Leg(
                    address(policy),
                    0,
                    abi.encodeCall(
                        IAgentPolicy.x402Authorize,
                        (TOKEN_B, address(account), P1, _below(B_MAX), 0, 1_000_000, bytes32(_next()))
                    )
                );
            } else {
                // a view or a routed function as a leg: never on the allow-list
                bytes4[29] memory routed = _routed();
                legs[i] = Leg(address(policy), 0, abi.encodePacked(routed[_below(29)], _next()));
            }
        }
    }

    // --- the parts, held at construction ---

    /// A part is held to the code hash the deployment pins for it: other
    /// code, another hash, no code, or a delegation designator (EIP-7702)
    /// where the part should be is refused; the right three are taken.
    function test_parts_aPartWithOtherCodeIsRefused() public {
        address nonceAssert = deployed("SafeNonceAssert");
        bytes32 installCode = install.codehash;
        bytes32 viewsCode = views.codehash;
        bytes32 recordsCode = records.codehash;
        // the parts swapped
        vm.expectRevert(abi.encodeWithSelector(AgentPolicy.WrongPart.selector, views));
        deployed("AgentPolicy", abi.encode(nonceAssert, views, installCode, install, viewsCode, records, recordsCode));
        vm.expectRevert(abi.encodeWithSelector(AgentPolicy.WrongPart.selector, records));
        deployed("AgentPolicy", abi.encode(nonceAssert, install, installCode, records, viewsCode, views, recordsCode));
        // the right code, another hash pinned
        vm.expectRevert(abi.encodeWithSelector(AgentPolicy.WrongPart.selector, install));
        deployed("AgentPolicy", abi.encode(nonceAssert, install, viewsCode, views, viewsCode, records, recordsCode));
        vm.expectRevert(abi.encodeWithSelector(AgentPolicy.WrongPart.selector, views));
        deployed("AgentPolicy", abi.encode(nonceAssert, install, installCode, views, installCode, records, recordsCode));
        vm.expectRevert(abi.encodeWithSelector(AgentPolicy.WrongPart.selector, records));
        deployed("AgentPolicy", abi.encode(nonceAssert, install, installCode, views, viewsCode, records, viewsCode));
        // an address without code, whatever hash: an empty account's, or none
        address empty = makeAddr("no code");
        vm.expectRevert(abi.encodeWithSelector(AgentPolicy.WrongPart.selector, empty));
        deployed("AgentPolicy", abi.encode(nonceAssert, empty, bytes32(0), views, viewsCode, records, recordsCode));
        vm.expectRevert(abi.encodeWithSelector(AgentPolicy.WrongPart.selector, empty));
        deployed(
            "AgentPolicy", abi.encode(nonceAssert, install, installCode, empty, empty.codehash, records, recordsCode)
        );
        vm.expectRevert(abi.encodeWithSelector(AgentPolicy.WrongPart.selector, empty));
        deployed("AgentPolicy", abi.encode(nonceAssert, install, installCode, views, viewsCode, empty, bytes32(0)));
        vm.expectRevert(abi.encodeWithSelector(AgentPolicy.WrongPart.selector, empty));
        deployed("AgentPolicy", abi.encode(nonceAssert, install, installCode, views, viewsCode, empty, empty.codehash));
        // a delegation designator pointing at the right code
        address delegated = makeAddr("delegated");
        vm.etch(delegated, abi.encodePacked(hex"ef0100", install));
        vm.expectRevert(abi.encodeWithSelector(AgentPolicy.WrongPart.selector, delegated));
        deployed("AgentPolicy", abi.encode(nonceAssert, delegated, installCode, views, viewsCode, records, recordsCode));
        vm.etch(delegated, abi.encodePacked(hex"ef0100", records));
        vm.expectRevert(abi.encodeWithSelector(AgentPolicy.WrongPart.selector, delegated));
        deployed("AgentPolicy", abi.encode(nonceAssert, install, installCode, views, viewsCode, delegated, recordsCode));
        // records code of another build: the right interface, other code
        address otherRecords = makeAddr("other records");
        vm.etch(otherRecords, abi.encodePacked(records.code, hex"00"));
        vm.expectRevert(abi.encodeWithSelector(AgentPolicy.WrongPart.selector, otherRecords));
        deployed(
            "AgentPolicy", abi.encode(nonceAssert, install, installCode, views, viewsCode, otherRecords, recordsCode)
        );
        // the SafeNonceAssert's address holds no code: a call to it would succeed and check nothing (#717)
        vm.expectRevert(abi.encodeWithSelector(AgentPolicy.WrongPart.selector, empty));
        deployed("AgentPolicy", abi.encode(empty, install, installCode, views, viewsCode, records, recordsCode));
        vm.expectRevert(abi.encodeWithSelector(AgentPolicy.WrongPart.selector, address(0)));
        deployed("AgentPolicy", abi.encode(address(0), install, installCode, views, viewsCode, records, recordsCode));
        // the right three
        AgentPolicy taken = AgentPolicy(
            deployed(
                "AgentPolicy", abi.encode(nonceAssert, install, installCode, views, viewsCode, records, recordsCode)
            )
        );
        assertEq(taken.INSTALL(), install);
        assertEq(taken.VIEWS(), views);
        assertEq(taken.RECORDS(), records);
    }

    /// `PolicyInstall` deployed on its own installs a mandate for the policy
    /// only through the policy: called directly, or run by another
    /// contract's DELEGATECALL, it writes that contract's storage, which the
    /// policy never reads. Two policies on the same part keep their own
    /// mandates.
    function test_parts_theInstallCodeAloneIsThePolicysOnlyThroughThePolicy() public {
        bytes32 other = bytes32(bytes4(0x6f746872));
        bytes memory data = abi.encodePacked(other, _paramsOf(_installData(policy, true)));
        // run by another contract: that contract's storage, for its caller (this test)
        DelegateCaller caller = new DelegateCaller();
        assertTrue(caller.run(install, abi.encodeCall(PolicyInstall.onInstall, (data))), "the install ran");
        // `usedIds`, the layout's second mapping, at slot 1, for the account that ran it
        assertEq(uint256(vm.load(address(caller), keccak256(abi.encode(address(this), uint256(1))))), 1);
        (uint48 validUntil,,,,,) = policy.configs(address(this), other);
        assertEq(validUntil, 0, "another contract's run installed at the policy");
        assertEq(policy.usedIds(address(this)), 0);
        // a second policy on the same parts
        IAgentPolicy second = IAgentPolicy(
            deployed(
                "AgentPolicy",
                abi.encode(NONCE_ASSERT, install, install.codehash, views, views.codehash, records, records.codehash)
            )
        );
        account.install(second, abi.encodePacked(other, _paramsOf(_installData(second, true))));
        assertEq(second.usedIds(address(account)), 1);
        assertEq(policy.usedIds(address(account)), 1, "the first policy's count moved");
        (validUntil,,,,,) = policy.configs(address(account), other);
        assertEq(validUntil, 0, "the second policy's mandate is the first's");
    }

    /// The install data after its id.
    function _paramsOf(bytes memory data) internal pure returns (bytes memory out) {
        out = new bytes(data.length - 32);
        for (uint256 i; i < out.length; i++) {
            out[i] = data[i + 32];
        }
    }

    // --- the parts' code ---

    /// The views write nothing and call nothing: no SSTORE, TSTORE, LOG,
    /// CALL, CALLCODE, DELEGATECALL, STATICCALL, CREATE, CREATE2 or
    /// SELFDESTRUCT anywhere in `PolicyViews`' code. And no part can lose its
    /// code (no SELFDESTRUCT), so a part's code hash cannot change between a
    /// bundler's simulation and inclusion (ERC-7562, COD-010);
    /// `PolicyInstall` calls code by STATICCALL alone, and so does
    /// `PolicyRecords` but for one CALL: a venue's refund (#674), which no
    /// validation reaches (`testFuzz_parts_validationReachesTheRecordsOnly`,
    /// `test_reclaim_theRefundIsThePolicysOnlyCall`).
    function test_parts_theViewsWriteNothingAndNeitherPartCanGo() public view {
        bytes memory viewsCode = views.code;
        bytes memory installCode = install.code;
        uint8[14] memory never = [0x55, 0x5d, 0xa0, 0xa1, 0xa2, 0xa3, 0xa4, 0xf0, 0xf1, 0xf2, 0xf4, 0xf5, 0xfa, 0xff];
        for (uint256 i; i < never.length; i++) {
            assertFalse(_has(viewsCode, never[i]), "PolicyViews has an opcode that writes or calls");
        }
        uint8[6] memory notInstall = [0xf0, 0xf1, 0xf2, 0xf4, 0xf5, 0xff];
        for (uint256 i; i < notInstall.length; i++) {
            assertFalse(
                _has(installCode, notInstall[i]), "PolicyInstall calls other than by STATICCALL, creates or can go"
            );
        }
        assertTrue(_has(installCode, 0x55), "the walk over the code sees the install's writes");
        assertTrue(_has(installCode, 0xfa), "the walk over the code sees the install's static calls");
        // the records part, which validation runs: it calls a decoder and a token by
        // STATICCALL, a venue for its refund by the one CALL, creates nothing and cannot go
        bytes memory recordsCode = records.code;
        for (uint256 i; i < notInstall.length; i++) {
            assertEq(
                _count(recordsCode, notInstall[i]),
                notInstall[i] == 0xf1 ? 1 : 0,
                "PolicyRecords calls other than by STATICCALL and for a refund, creates or can go"
            );
        }
        assertTrue(_has(recordsCode, 0xfa), "the walk over the code sees the records' static calls");
        assertTrue(_has(recordsCode, 0x5d), "the walk over the code sees the records' transient writes");
    }

    /// Whether `code` holds `op` as an instruction, PUSH data skipped.
    function _has(bytes memory code, uint8 op) internal pure returns (bool) {
        return _count(code, op) != 0;
    }

    /// How many times `code` holds `op` as an instruction.
    function _count(bytes memory code, uint8 op) internal pure returns (uint256 n) {
        for (uint256 i; i < code.length; i++) {
            uint8 c = uint8(code[i]);
            if (c == op) n++;
            if (c >= 0x60 && c <= 0x7f) i += c - 0x5f;
        }
    }
}
