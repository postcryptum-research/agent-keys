// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {AgentPolicy} from "../src/AgentPolicy.sol";
import {deployPolicy} from "./PolicyParts.sol";
import {IAgentPolicy} from "../src/policy/IAgentPolicy.sol";
import {Kernel} from "kernel/src/Kernel.sol";
import {PackedUserOperation} from "kernel/src/interfaces/PackedUserOperation.sol";
import {ExecLib} from "kernel/src/utils/ExecLib.sol";
import {ExecMode} from "kernel/src/types/Types.sol";
import {Vm} from "forge-std/Vm.sol";
import {Acct, Recorder} from "./BudgetProof.t.sol";

/// Where a token goes: on a token with a payee list, a transfer is accepted
/// only to a listed payee, stated for Kontrol like the budget's proofs
/// (`BudgetProof.t.sol`, whose header says how to run them; this file goes
/// into `test/` beside that one).
///
/// The statement, for every recipient word and every amount: a `transfer`
/// of a token whose limit has a payee list is accepted only when the word
/// that names the recipient is a listed payee's address, with nothing in its
/// 96 bits above the address (a token reads the low 160 bits, so a word with
/// more in it would be judged as one address and pay another).
///
/// What the two proofs show. `check_payee_highBits` proves, for every amount
/// and every value of the 96 bits above the address, that the listed payee's
/// address with any of those bits set is refused. `check_payee_listed` passes,
/// but under Kontrol over refused paths only: with the recipient symbolic, it
/// reaches no accepted transfer (`PayeeWitness.t.sol` shows it), so it catches
/// a payee list that is not consulted at all and no more. That a transfer to
/// another address is refused, and to the payee accepted, rests on Halmos,
/// which does reach one (`scripts/halmos.py`), and on the tests
/// (`PayeeProofSamples.t.sol`, `test_payees_*`, `PayeeProbes.t.sol`).
///
/// SCOPE. One payee is listed and the call is a single `transfer`. The
/// policy reads the same word for `approve`, `increaseAllowance` and the
/// recipient of `transferFrom` (`_chargeToken`), and the same check holds a
/// Safe's inner calls and a batch's legs, which reach `_chargeToken` the same
/// way; those paths are held by the tests (`test_payees_*` in
/// `AgentPermission.t.sol`, `PayeeProbes.t.sol`), not here. An x402
/// authorization's recipient is checked elsewhere (`PolicyRecords.registerX402`) and is
/// not proven here. Native value has no payee list.
contract PayeeProof {
    Vm internal constant vm = Vm(address(uint160(uint256(keccak256("hevm cheat code")))));

    IAgentPolicy internal policy;
    Acct internal acct;
    address internal token;

    // the address the policy is built with for its Safe nonce assertion; the harness only names it
    address internal constant NONCE_ASSERT = address(0xA55E);
    bytes32 internal constant ID = bytes32(bytes4(0x70617965));
    address internal constant PAYEE = address(0x1001);
    bytes4 internal constant TRANSFER = 0xa9059cbb;
    // As in the budget's proofs
    uint128 internal constant A_MAX = 100;
    uint128 internal constant A_BUDGET = 150;
    uint128 internal constant MAX_VALUE = 1 ether;
    uint128 internal constant BUDGET = 1.5 ether;
    uint48 internal constant UNTIL = type(uint48).max;

    function setUp() public {
        policy = deployPolicy(NONCE_ASSERT);
        acct = new Acct();
        token = address(new Recorder());
        // One mandate: transfers of one token, with a cap, a budget and a
        // payee list of one address.
        address[] memory targets = new address[](1);
        bytes4[] memory selectors = new bytes4[](1);
        (targets[0], selectors[0]) = (token, TRANSFER);
        AgentPolicy.TokenCap[] memory tokens = new AgentPolicy.TokenCap[](1);
        tokens[0] = AgentPolicy.TokenCap(token, A_MAX, A_BUDGET, bytes32(0));
        address[] memory listed = new address[](1);
        listed[0] = PAYEE;
        AgentPolicy.TokenPayees[] memory payees = new AgentPolicy.TokenPayees[](1);
        payees[0] = AgentPolicy.TokenPayees(token, listed);
        bytes memory data =
            abi.encodePacked(ID, abi.encode(targets, selectors, MAX_VALUE, BUDGET, UNTIL, tokens, uint48(0), payees));
        acct.install(policy, data);
    }

    /// A single `transfer` whose recipient is the raw word `to`.
    function _transferOp(uint256 to, uint256 amount) internal view returns (PackedUserOperation memory op) {
        op.callData = abi.encodeWithSelector(
            Kernel.execute.selector,
            ExecMode.wrap(bytes32(0)),
            ExecLib.encodeSingle(token, 0, abi.encodeWithSelector(TRANSFER, to, amount))
        );
        // gas fields zero, as in the budget's proofs
        op.accountGasLimits = bytes32(0);
        op.gasFees = bytes32(0);
    }

    /// As the EntryPoint handles a refusal: the bundle reverts. Returns 1 for refused.
    function _validate(PackedUserOperation memory op) internal returns (uint256) {
        try this.validateAsEntryPoint(op) returns (uint256 r) {
            return r;
        } catch {
            return 1;
        }
    }

    function validateAsEntryPoint(PackedUserOperation calldata op) external returns (uint256 r) {
        r = acct.validate(policy, ID, op);
        require(r != 1, "AA24 signature error");
    }

    // --- the proof ---

    /// A transfer to any recipient word, of any amount: accepted only when
    /// the word is the listed payee's address and nothing more. Kontrol
    /// reaches no accepted transfer here (`PayeeWitness.t.sol`): under it this
    /// proof catches a list that is not consulted, not a wrong lookup. Halmos
    /// reaches one, and catches both (`scripts/halmos.py`).
    function check_payee_listed(uint256 to, uint256 amount) public {
        uint256 r = _validate(_transferOp(to, amount));
        if (r != 1) assert(to == uint256(uint160(PAYEE)));
    }

    /// The listed payee's address with any bits above it, of any amount:
    /// accepted only when there are none. The statement above covers this
    /// case for the policy as it is; with the guard on the high bits removed
    /// it still passed, because the prover could not relate the masked word
    /// to the listed address, so no transfer was ever accepted in its search.
    /// Fixing the low 160 bits to the payee lets that break show.
    function check_payee_highBits(uint96 high, uint256 amount) public {
        uint256 to = (uint256(high) << 160) | uint256(uint160(PAYEE));
        uint256 r = _validate(_transferOp(to, amount));
        if (r != 1) assert(high == 0);
    }
}
