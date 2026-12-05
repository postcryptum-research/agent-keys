// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {AccountSetup, Counter} from "./AccountSetup.sol";
import {StandInCheck} from "./StandInCheck.sol";
import {HybridMigration} from "../src/HybridMigration.sol";
import {HybridValidator} from "../src/HybridValidator.sol";
import {HybridRecoveryValidator} from "../src/HybridRecoveryValidator.sol";
import {HybridSigner} from "../src/HybridSigner.sol";

import {P256RecoveryValidator} from "agent-keys/P256RecoveryValidator.sol";
import {AgentPolicy} from "agent-keys/AgentPolicy.sol";

import {Kernel} from "kernel/src/Kernel.sol";
import {IHook, IValidator} from "kernel/src/interfaces/IERC7579Modules.sol";
import {PackedUserOperation} from "kernel/src/interfaces/PackedUserOperation.sol";
import {Execution} from "kernel/src/types/Structs.sol";
import {PermissionId, ValidationId} from "kernel/src/types/Types.sol";
import {ERC1271_MAGICVALUE} from "kernel/src/types/Constants.sol";
import {ValidatorLib} from "kernel/src/utils/ValidationTypeLib.sol";

/// An account as this project creates and uses it today is moved to the hybrid by one operation
/// of its present owner key (`HybridMigration`): the root, the recovery and the agent's
/// permission, the mandate as it was and its spent amount with it. Then what a plan must not
/// leave behind, each shown as the hole it is; that the operation is all or nothing; and that
/// the same step moves the account on to another scheme, or back.
contract HybridMigrationTest is AccountSetup {
    PermissionId internal constant AGENT_ID3 = PermissionId.wrap(0x61676e33); // "agn3"
    // the second keys of another scheme
    uint256 internal constant OWNER_NEXT = 0x5EC5;
    uint256 internal constant AGENT_NEXT = 0x5EC6;
    uint256 internal constant RECOVERY_NEXT = 0x5EC7;

    P256RecoveryValidator internal p256Recovery;
    HybridRecoveryValidator internal hybridRecovery;

    /// The mandate's form that names a predecessor (`AgentPolicy`'s eighteen words).
    struct Mandate18 {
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
    }

    /// The account before it moves: a recovery key under its own validator with one right, as
    /// `docs/RESILIENCE.md` sets it up, and an agent that has spent under its mandate.
    function setUp() public override {
        super.setUp();
        p256Recovery = new P256RecoveryValidator();
        hybridRecovery = new HybridRecoveryValidator(check);
        ValidationId id = ValidatorLib.validatorToIdentifier(IValidator(address(p256Recovery)));
        Execution[] memory calls = new Execution[](2);
        calls[0] = Execution(acct, 0, _installCall(id, Kernel(payable(acct)).currentNonce(), _p256Key(RECOVERY)));
        calls[1] =
            Execution(acct, 0, abi.encodeCall(Kernel.grantAccess, (id, Kernel.changeRootValidator.selector, true)));
        _send(_signed(_op(entryPoint.getNonce(acct, 0), _batch(calls)), OWNER, 0));
        _send(_agentP256(AGENT_ID));
        _send(_agentP256(AGENT_ID));
    }

    // --- helpers ---

    function _p256Key(uint256 priv) internal pure returns (bytes memory) {
        (uint256 x, uint256 y) = vm.publicKeyP256(priv);
        return abi.encode(bytes32(x), bytes32(y));
    }

    /// Signed with the P-256 key alone (`second` zero), or with the pair.
    function _signed(PackedUserOperation memory op, uint256 p256Priv, uint256 second)
        internal
        view
        returns (PackedUserOperation memory)
    {
        bytes32 h = entryPoint.getUserOpHash(op);
        op.signature = second == 0 ? _p256(p256Priv, h) : _both(p256Priv, second, h);
        return op;
    }

    function _increment(uint256 nonce) internal view returns (PackedUserOperation memory) {
        return _op(nonce, _call(address(counter), abi.encodeWithSelector(Counter.increment.selector)));
    }

    function _agentP256(PermissionId id) internal view returns (PackedUserOperation memory) {
        return _agentOp(id, address(counter), _p256(AGENT, _agentHash(id, address(counter))));
    }

    function _agentBoth(PermissionId id, address target, uint256 second)
        internal
        view
        returns (PackedUserOperation memory)
    {
        return _agentOp(id, target, _both(AGENT, second, _agentHash(id, target)));
    }

    function _root() internal view returns (bytes21) {
        return ValidationId.unwrap(Kernel(payable(acct)).rootValidator());
    }

    function _id(address validator) internal pure returns (bytes21) {
        return ValidationId.unwrap(ValidatorLib.validatorToIdentifier(IValidator(validator)));
    }

    /// The recovery validator's one right, used: it makes itself root.
    function _takeRoot(address recovery) internal view returns (PackedUserOperation memory) {
        return _op(
            _validatorNonce(recovery),
            abi.encodeCall(
                Kernel.changeRootValidator,
                (ValidatorLib.validatorToIdentifier(IValidator(recovery)), IHook(address(1)), hex"", hex"")
            )
        );
    }

    /// `abi.encode` of a struct is an offset word and then its parameters: the policy takes the parameters.
    function _params(bytes memory encoded) internal pure returns (bytes memory params) {
        params = encoded;
        assembly ("memory-safe") {
            let len := sub(mload(params), 32)
            params := add(params, 32)
            mstore(params, len)
        }
    }

    /// The mandate as it is, naming the installation under `from` as its predecessor: the batch
    /// ends that one, and this one starts from what it spent.
    function _mandateAfter(PermissionId from) internal view returns (bytes memory) {
        Mandate18 memory m;
        m.targets = new address[](1);
        m.selectors = new bytes4[](1);
        (m.targets[0], m.selectors[0]) = (address(counter), Counter.increment.selector);
        (m.maxValuePerOp, m.budget, m.validUntil) = (MAX_VALUE, BUDGET, expiry);
        bytes32 id = bytes32(PermissionId.unwrap(from));
        (, uint32 epoch,,,,) = policy.configs(acct, id);
        m.carry = AgentPolicy.Predecessor(address(policy), address(policy).codehash, id, epoch);
        return abi.encodePacked(bytes2(0), address(policy), _params(abi.encode(m)));
    }

    function _hybridSignerEntry(HybridSigner s, PermissionId id, uint256 secondPriv)
        internal
        view
        returns (bytes memory)
    {
        (uint256 x, uint256 y) = vm.publicKeyP256(AGENT);
        bytes memory secondKey = _secondKey(secondPriv);
        bytes32 digest =
            s.installDigest(acct, bytes32(PermissionId.unwrap(id)), bytes32(x), bytes32(y), keccak256(secondKey));
        return abi.encodePacked(
            bytes2(0), address(s), abi.encode(bytes32(x), bytes32(y), secondKey, _secondSig(secondPriv, digest))
        );
    }

    function _permission(PermissionId from, PermissionId to, bytes memory policyEntry, bytes memory signerEntry)
        internal
        pure
        returns (HybridMigration.Permission memory p)
    {
        (p.present, p.presentModules, p.next) = (from, 2, to);
        p.modules = new bytes[](2);
        (p.modules[0], p.modules[1]) = (policyEntry, signerEntry);
        p.selectors = new bytes4[](1);
        p.selectors[0] = Kernel.execute.selector;
    }

    /// The whole account, from the P-256 modules to the hybrid ones. Each P-256 key stays: a
    /// pair adds a second key to it.
    function _toHybrid() internal view returns (HybridMigration.Plan memory plan) {
        plan.root = HybridMigration.Validator(
            IValidator(address(rootValidator)), IValidator(address(hybrid)), _validatorData(hybrid, OWNER, OWNER_SECOND)
        );
        plan.recovery = HybridMigration.Validator(
            IValidator(address(p256Recovery)),
            IValidator(address(hybridRecovery)),
            _validatorData(hybridRecovery, RECOVERY, RECOVERY_SECOND)
        );
        plan.permissions = new HybridMigration.Permission[](1);
        plan.permissions[0] = _permission(
            AGENT_ID, AGENT_ID2, _mandateAfter(AGENT_ID), _hybridSignerEntry(hybridSigner, AGENT_ID2, AGENT_SECOND)
        );
    }

    /// The owner's one operation, signed with the P-256 key alone (`second` zero) or with the pair.
    function _migration(HybridMigration.Plan memory plan, uint256 second)
        internal
        view
        returns (PackedUserOperation memory)
    {
        return _signed(_op(entryPoint.getNonce(acct, 0), _batch(HybridMigration.calls(acct, plan))), OWNER, second);
    }

    /// Kernel's wrapping of a message hash, as in this project's own tests.
    function _kernelWrapped(bytes32 hash) internal view returns (bytes32) {
        (, string memory name, string memory version, uint256 chainId, address verifying,,) =
            Kernel(payable(acct)).eip712Domain();
        bytes32 domain = keccak256(
            abi.encode(
                keccak256("EIP712Domain(string name,string version,uint256 chainId,address verifyingContract)"),
                keccak256(bytes(name)),
                keccak256(bytes(version)),
                chainId,
                verifying
            )
        );
        return
            keccak256(
                abi.encodePacked(hex"1901", domain, keccak256(abi.encode(keccak256("Kernel(bytes32 hash)"), hash)))
            );
    }

    /// Whether the account answers for a message under `validator`, given that validator's signature.
    function _vouches(address validator, bytes memory sig, bytes32 h) internal view returns (bool) {
        try Kernel(payable(acct)).isValidSignature(h, abi.encodePacked(bytes1(0x01), validator, sig)) returns (
            bytes4 answer
        ) {
            return answer == ERC1271_MAGICVALUE;
        } catch {
            return false;
        }
    }

    // --- the migration ---

    function test_migration_oneOperationOfThePresentKeyMovesEveryRole() public {
        uint128 spent = _spent(AGENT_ID);
        assertGt(spent, 0, "the agent has spent under its mandate");
        uint256 balance = acct.balance;

        PackedUserOperation[] memory ops = new PackedUserOperation[](1);
        ops[0] = _migration(_toHybrid(), 0);
        uint256 gasBefore = gasleft();
        entryPoint.handleOps(ops, payable(makeAddr("bundler")));
        emit log_named_uint("gas of the owner's one operation", gasBefore - gasleft());

        // every pair is where the plan put it, and the modules the account left hold nothing of it
        assertEq(_root(), _id(address(hybrid)), "the hybrid is root");
        assertTrue(hybrid.isInitialized(acct) && hybridRecovery.isInitialized(acct) && hybridSigner.isInitialized(acct));
        assertFalse(rootValidator.isInitialized(acct), "the P-256 validator holds no key of the account");
        assertFalse(p256Recovery.isInitialized(acct), "nor the P-256 recovery validator");
        assertFalse(signer.isInitialized(acct), "nor the P-256 signer");
        // the same account: its state, and its funds less the operation's gas
        assertEq(counter.count(), 2);
        assertGt(acct.balance, balance - 0.01 ether);

        // the owner: the P-256 signature alone moves nothing, both do
        _refused(_signed(_increment(entryPoint.getNonce(acct, 0)), OWNER, 0));
        _send(_signed(_increment(entryPoint.getNonce(acct, 0)), OWNER, OWNER_SECOND));
        assertEq(counter.count(), 3);

        // messages: the validator the account left is not asked, the hybrid answers for both signatures only
        bytes32 h = keccak256("message");
        bytes32 wrapped = _kernelWrapped(h);
        assertFalse(_vouches(address(rootValidator), _p256(OWNER, wrapped), h));
        assertFalse(_vouches(address(hybrid), _p256(OWNER, wrapped), h));
        assertTrue(_vouches(address(hybrid), _both(OWNER, OWNER_SECOND, wrapped), h));

        // the agent: the mandate starts from what was spent, not from zero
        assertEq(_spent(AGENT_ID2), spent, "the budget is not refilled");
        // the permission it had is gone, the next one needs both signatures
        _refused(_agentP256(AGENT_ID));
        _refused(_agentP256(AGENT_ID2));
        _refused(_agentBoth(AGENT_ID2, address(counter), OTHER_SECOND));
        _send(_agentBoth(AGENT_ID2, address(counter), AGENT_SECOND));
        assertEq(counter.count(), 4);
        assertGt(_spent(AGENT_ID2), spent, "and it is charged as before");
        // the mandate is as it was: a call it does not list is refused with both signatures
        _refused(_agentBoth(AGENT_ID2, address(forbidden), AGENT_SECOND));

        // the recovery: the P-256 key alone no longer changes the root, one half of the pair does not, the pair does
        _refused(_signed(_takeRoot(address(p256Recovery)), RECOVERY, 0));
        _refused(_signed(_takeRoot(address(hybridRecovery)), RECOVERY, 0));
        _send(_signed(_takeRoot(address(hybridRecovery)), RECOVERY, RECOVERY_SECOND));
        assertEq(_root(), _id(address(hybridRecovery)), "the recovery pair took the root");
    }

    /// The agent's config names the permission's id, so the natural wish is to keep it. The id is
    /// taken off and installed again in the one operation, now on the hybrid signer, and its
    /// mandate starts from what it had spent.
    function test_migration_aPermissionKeepsItsId() public {
        uint128 spent = _spent(AGENT_ID);
        HybridMigration.Plan memory plan = _toHybrid();
        plan.permissions[0] = _permission(
            AGENT_ID, AGENT_ID, _mandateAfter(AGENT_ID), _hybridSignerEntry(hybridSigner, AGENT_ID, AGENT_SECOND)
        );
        _send(_migration(plan, 0));
        assertEq(_root(), _id(address(hybrid)), "the hybrid is root");
        assertFalse(signer.isInitialized(acct), "the P-256 signer holds no key of the account");
        assertTrue(hybridSigner.isInitialized(acct));
        assertEq(_spent(AGENT_ID), spent, "the budget is not refilled");

        _refused(_agentP256(AGENT_ID));
        _send(_agentBoth(AGENT_ID, address(counter), AGENT_SECOND));
        assertEq(counter.count(), 3);
        assertGt(_spent(AGENT_ID), spent, "and it is charged as before");
        _refused(_agentBoth(AGENT_ID, address(forbidden), AGENT_SECOND));
    }

    /// One call of the batch fails: nothing of it happened, and the account works as before.
    function test_migration_isAllOrNothing() public {
        HybridMigration.Plan memory plan = _toHybrid();
        // the agent's second key signed for another permission than the one it is installed under
        plan.permissions[0].modules[1] = _hybridSignerEntry(hybridSigner, AGENT_ID3, AGENT_SECOND);
        _send(_migration(plan, 0));

        assertEq(_root(), _id(address(rootValidator)), "the root is as it was");
        assertTrue(rootValidator.isInitialized(acct) && p256Recovery.isInitialized(acct) && signer.isInitialized(acct));
        assertFalse(
            hybrid.isInitialized(acct) || hybridRecovery.isInitialized(acct) || hybridSigner.isInitialized(acct)
        );
        _send(_signed(_increment(entryPoint.getNonce(acct, 0)), OWNER, 0));
        _send(_agentP256(AGENT_ID));
        assertEq(counter.count(), 4);
    }

    // --- what a plan must not leave behind ---

    /// The plan forgets the recovery validator the account has. The root is the hybrid, and the
    /// recovery key of today, alone, makes itself root and moves the account.
    function test_left_theP256RecoveryTakesTheAccountWithOneKey() public {
        HybridMigration.Plan memory plan = _toHybrid();
        plan.recovery.present = IValidator(address(0));
        _send(_migration(plan, 0));
        assertEq(_root(), _id(address(hybrid)), "the hybrid is root");

        _send(_signed(_takeRoot(address(p256Recovery)), RECOVERY, 0));
        assertEq(_root(), _id(address(p256Recovery)), "one P-256 key took the root");
        _send(_signed(_increment(entryPoint.getNonce(acct, 0)), RECOVERY, 0));
        assertEq(counter.count(), 3);
    }

    /// The root is changed and the validator it leaves is not taken off (the step done by hand,
    /// since `HybridMigration` always takes it off). An operation needs both signatures; a
    /// message does not: the account still answers for the P-256 key alone.
    function test_left_thePresentRootValidatorStillSignsMessagesWithOneKey() public {
        bytes memory change = abi.encodeCall(
            Kernel.changeRootValidator,
            (
                ValidatorLib.validatorToIdentifier(IValidator(address(hybrid))),
                IHook(address(1)),
                _validatorData(hybrid, OWNER, OWNER_SECOND),
                hex""
            )
        );
        _send(_signed(_op(entryPoint.getNonce(acct, 0), change), OWNER, 0));
        assertEq(_root(), _id(address(hybrid)), "the hybrid is root");

        // by an operation the P-256 key alone moves nothing, as root or under the validator it left
        _refused(_signed(_increment(entryPoint.getNonce(acct, 0)), OWNER, 0));
        _refused(_signed(_increment(_validatorNonce(address(rootValidator))), OWNER, 0));
        // but the account vouches for a message it signed alone
        bytes32 h = keccak256("message");
        assertTrue(_vouches(address(rootValidator), _p256(OWNER, _kernelWrapped(h)), h), "the door left open");
    }

    /// The plan names no permission. The owner's side is on the hybrid; the agent's P-256 key
    /// alone still acts, inside its mandate.
    function test_left_thePresentPermissionStillActsWithOneKey() public {
        HybridMigration.Plan memory plan = _toHybrid();
        plan.permissions = new HybridMigration.Permission[](0);
        _send(_migration(plan, 0));
        assertEq(_root(), _id(address(hybrid)), "the hybrid is root");

        _send(_agentP256(AGENT_ID));
        assertEq(counter.count(), 3);
    }

    /// The next mandate names no predecessor: it starts from zero, and the rotation gave the
    /// agent a full budget again.
    function test_left_aMandateWithoutItsPredecessorStartsWithAFullBudget() public {
        uint128 spent = _spent(AGENT_ID);
        HybridMigration.Plan memory plan = _toHybrid();
        plan.permissions[0].modules[0] = _policyEntry();
        _send(_migration(plan, 0));
        assertEq(_root(), _id(address(hybrid)), "the hybrid is root");

        assertGt(spent, 0);
        assertEq(_spent(AGENT_ID2), 0, "what was spent is forgotten");
    }

    /// Kernel keeps a right granted to an id when the id is taken off. A plan that grants a
    /// permission nothing leaves the agent unable to act under a new id, and able to under the
    /// id it kept: the rights of the present permission are still there.
    function test_left_aKeptIdKeepsTheRightsItWasGranted() public {
        uint256 before = vm.snapshotState();
        // a new id, granted nothing: the agent's pair is refused
        HybridMigration.Plan memory plan = _toHybrid();
        plan.permissions[0].selectors = new bytes4[](0);
        _send(_migration(plan, 0));
        assertEq(_root(), _id(address(hybrid)), "the hybrid is root");
        _refused(_agentBoth(AGENT_ID2, address(counter), AGENT_SECOND));

        // the same plan with the id kept: the agent acts, on the right the id was granted before
        vm.revertToState(before);
        plan = _toHybrid();
        plan.permissions[0] = _permission(
            AGENT_ID, AGENT_ID, _mandateAfter(AGENT_ID), _hybridSignerEntry(hybridSigner, AGENT_ID, AGENT_SECOND)
        );
        plan.permissions[0].selectors = new bytes4[](0);
        _send(_migration(plan, 0));
        assertEq(_root(), _id(address(hybrid)), "the hybrid is root");
        _send(_agentBoth(AGENT_ID, address(counter), AGENT_SECOND));
        assertEq(counter.count(), 3);
    }

    // --- on, and back ---

    /// Another scheme is another check and another instance of each module. The account moves
    /// to it by the same step, now signed by the pair it has: the P-256 key alone cannot ask.
    function test_onward_theSameStepMovesTheAccountToAnotherScheme() public {
        _send(_migration(_toHybrid(), 0));
        uint128 spent = _spent(AGENT_ID2);

        StandInCheck other = new StandInCheck();
        HybridValidator nextRoot = new HybridValidator(other);
        HybridRecoveryValidator nextRecovery = new HybridRecoveryValidator(other);
        HybridSigner nextSigner = new HybridSigner(other);
        HybridMigration.Plan memory plan;
        plan.root = HybridMigration.Validator(
            IValidator(address(hybrid)), IValidator(address(nextRoot)), _validatorData(nextRoot, OWNER, OWNER_NEXT)
        );
        plan.recovery = HybridMigration.Validator(
            IValidator(address(hybridRecovery)),
            IValidator(address(nextRecovery)),
            _validatorData(nextRecovery, RECOVERY, RECOVERY_NEXT)
        );
        plan.permissions = new HybridMigration.Permission[](1);
        plan.permissions[0] = _permission(
            AGENT_ID2, AGENT_ID3, _mandateAfter(AGENT_ID2), _hybridSignerEntry(nextSigner, AGENT_ID3, AGENT_NEXT)
        );

        _refused(_migration(plan, 0));
        _send(_migration(plan, OWNER_SECOND));
        assertEq(_root(), _id(address(nextRoot)), "the next scheme's validator is root");
        assertFalse(
            hybrid.isInitialized(acct) || hybridRecovery.isInitialized(acct) || hybridSigner.isInitialized(acct)
        );
        assertEq(_spent(AGENT_ID3), spent, "the budget is not refilled");

        // the pairs of the scheme it left move nothing; those of the next one do
        _refused(_signed(_increment(entryPoint.getNonce(acct, 0)), OWNER, OWNER_SECOND));
        _send(_signed(_increment(entryPoint.getNonce(acct, 0)), OWNER, OWNER_NEXT));
        _refused(_agentBoth(AGENT_ID3, address(counter), AGENT_SECOND));
        _send(_agentBoth(AGENT_ID3, address(counter), AGENT_NEXT));
        assertEq(counter.count(), 4);
        _refused(_signed(_takeRoot(address(hybridRecovery)), RECOVERY, RECOVERY_SECOND));
        _send(_signed(_takeRoot(address(nextRecovery)), RECOVERY, RECOVERY_NEXT));
        assertEq(_root(), _id(address(nextRecovery)));
    }

    /// The way back to the P-256 modules is the same step, and it takes the pair: whoever holds
    /// the P-256 key alone cannot undo the migration.
    function test_back_thePairMovesTheAccountBackAndOneKeyCannot() public {
        _send(_migration(_toHybrid(), 0));
        uint128 spent = _spent(AGENT_ID2);

        HybridMigration.Plan memory plan;
        plan.root =
            HybridMigration.Validator(IValidator(address(hybrid)), IValidator(address(rootValidator)), _p256Key(OWNER));
        plan.recovery = HybridMigration.Validator(
            IValidator(address(hybridRecovery)), IValidator(address(p256Recovery)), _p256Key(RECOVERY)
        );
        plan.permissions = new HybridMigration.Permission[](1);
        plan.permissions[0] = _permission(
            AGENT_ID2,
            AGENT_ID3,
            _mandateAfter(AGENT_ID2),
            abi.encodePacked(bytes2(0), address(signer), _p256Key(AGENT))
        );

        _refused(_migration(plan, 0));
        _send(_migration(plan, OWNER_SECOND));
        assertEq(_root(), _id(address(rootValidator)), "the P-256 validator is root again");
        assertFalse(
            hybrid.isInitialized(acct) || hybridRecovery.isInitialized(acct) || hybridSigner.isInitialized(acct)
        );
        assertEq(_spent(AGENT_ID3), spent, "the budget is not refilled");

        _send(_signed(_increment(entryPoint.getNonce(acct, 0)), OWNER, 0));
        _send(_agentP256(AGENT_ID3));
        assertEq(counter.count(), 4);
    }

    /// Why the plan installs the next root first and makes it root after. Kernel's
    /// `changeRootValidator` alone does not bring back a validator the account has had: the
    /// operation runs, its call reverts and the root stays. The plan's two calls do.
    function test_back_changeRootValidatorAloneDoesNotReturnToAValidatorTheAccountHad() public {
        _send(_migration(_toHybrid(), 0));
        bytes memory alone = abi.encodeCall(
            Kernel.changeRootValidator,
            (
                ValidatorLib.validatorToIdentifier(IValidator(address(rootValidator))),
                IHook(address(1)),
                _p256Key(OWNER),
                hex""
            )
        );
        _send(_signed(_op(entryPoint.getNonce(acct, 0), alone), OWNER, OWNER_SECOND));
        assertEq(_root(), _id(address(hybrid)), "Kernel refused: the root is as it was");

        HybridMigration.Plan memory plan;
        plan.root =
            HybridMigration.Validator(IValidator(address(hybrid)), IValidator(address(rootValidator)), _p256Key(OWNER));
        _send(_migration(plan, OWNER_SECOND));
        assertEq(_root(), _id(address(rootValidator)), "the plan's two calls bring it back");
        assertFalse(hybrid.isInitialized(acct));
    }
}
