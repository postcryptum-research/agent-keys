// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {Test} from "forge-std/Test.sol";
import {TradingTest} from "./Trading.t.sol";
import {MockToken, Counter} from "./AgentPermission.t.sol";
import {AgentPolicy} from "../src/AgentPolicy.sol";
import {JobEscrowDecoder, IJobEscrow} from "../src/venues/JobEscrowDecoder.sol";
import {VenueCalls} from "../src/venues/VenueCalls.sol";
import {IAgentPolicy} from "../src/policy/IAgentPolicy.sol";
import {Paid} from "../src/policy/PolicyStorage.sol";
import {ERC1967Proxy} from "openzeppelin-contracts/contracts/proxy/ERC1967/ERC1967Proxy.sol";
import {IEntryPoint} from "kernel/src/interfaces/IEntryPoint.sol";
import {PackedUserOperation} from "kernel/src/interfaces/PackedUserOperation.sol";
import {Kernel} from "kernel/src/Kernel.sol";
import {Execution} from "kernel/src/types/Structs.sol";
import {ExecMode, CallType, PermissionId} from "kernel/src/types/Types.sol";
import {CALLTYPE_BATCH} from "kernel/src/types/Constants.sol";
import {ExecLib} from "kernel/src/utils/ExecLib.sol";
import {ValidatorLib} from "kernel/src/utils/ValidationTypeLib.sol";
import {ValidationManager} from "kernel/src/core/ValidationManager.sol";
import {deployed} from "./Deployed.sol";

/// Where a job stands at the escrow, in the order the deployed code numbers them.
enum JobStatus {
    Open,
    Funded,
    Submitted,
    Completed,
    Rejected,
    Expired
}

/// A job as the deployed escrow's `getJob` returns it.
struct Job {
    uint256 id;
    address client;
    address provider;
    address evaluator;
    string description;
    uint256 budget;
    uint256 expiredAt;
    JobStatus status;
    address hook;
}

/// The whole of the escrow a job's three parties use, as deployed.
interface IJobs is IJobEscrow {
    function setProvider(uint256 jobId, address provider) external;
    function setBudget(uint256 jobId, uint256 amount, bytes calldata optParams) external;
    function submit(uint256 jobId, bytes32 deliverable, bytes calldata optParams) external;
    function complete(uint256 jobId, bytes32 reason, bytes calldata optParams) external;
    function reject(uint256 jobId, bytes32 reason, bytes calldata optParams) external;
    function getJob(uint256 jobId) external view returns (Job memory);
    function jobCounter() external view returns (uint256);
}

/// What the deployed escrow says of a client's three steps. The CLI reads a
/// job's number and the amounts moved from these.
interface IJobEvents {
    event JobCreated(
        uint256 indexed jobId,
        address indexed client,
        address indexed provider,
        address evaluator,
        uint256 expiredAt,
        address hook
    );
    event JobFunded(uint256 indexed jobId, address indexed client, uint256 amount);
    event Refunded(uint256 indexed jobId, address indexed client, uint256 amount);
}

/// A job escrow with the rules of the deployed one that a client meets, and
/// without its hooks, fees and upgrades. `JobEscrowDeployedTest` runs the
/// same tests on the deployed code: a rule this has and that has not, or the
/// other way round, fails there.
contract JobEscrowStandIn is IJobEvents {
    MockToken public immutable paymentToken;
    uint256 public jobCounter;
    mapping(uint256 => Job) internal jobs;

    constructor(MockToken token_) {
        paymentToken = token_;
    }

    function getJob(uint256 jobId) external view returns (Job memory) {
        return jobs[jobId];
    }

    function createJob(address provider, address evaluator, uint256 expiredAt, string calldata description, address hook)
        external
        returns (uint256 jobId)
    {
        require(evaluator != address(0), "ZeroAddress");
        require(expiredAt > block.timestamp + 5 minutes, "ExpiryTooShort");
        require(hook == address(0), "HookNotWhitelisted");
        jobId = ++jobCounter;
        jobs[jobId] =
            Job(jobId, msg.sender, provider, evaluator, description, 0, expiredAt, JobStatus.Open, hook);
        emit JobCreated(jobId, msg.sender, provider, evaluator, expiredAt, hook);
    }

    function setProvider(uint256 jobId, address provider) external {
        Job storage job = _in(jobId, JobStatus.Open);
        require(msg.sender == job.client, "Unauthorized");
        require(job.provider == address(0) && provider != address(0), "WrongStatus");
        job.provider = provider;
    }

    function setBudget(uint256 jobId, uint256 amount, bytes calldata) external {
        Job storage job = _in(jobId, JobStatus.Open);
        require(msg.sender == job.provider, "Unauthorized");
        job.budget = amount;
    }

    function fund(uint256 jobId, bytes calldata) external {
        Job storage job = _in(jobId, JobStatus.Open);
        require(msg.sender == job.client, "Unauthorized");
        require(job.provider != address(0), "ProviderNotSet");
        require(block.timestamp < job.expiredAt, "WrongStatus");
        job.status = JobStatus.Funded;
        if (job.budget > 0) paymentToken.transferFrom(job.client, address(this), job.budget);
        emit JobFunded(jobId, job.client, job.budget);
    }

    function submit(uint256 jobId, bytes32, bytes calldata) external {
        Job storage job = _in(jobId, JobStatus.Funded);
        require(msg.sender == job.provider, "Unauthorized");
        job.status = JobStatus.Submitted;
    }

    function complete(uint256 jobId, bytes32, bytes calldata) external {
        Job storage job = _in(jobId, JobStatus.Submitted);
        require(msg.sender == job.evaluator, "Unauthorized");
        job.status = JobStatus.Completed;
        paymentToken.transfer(job.provider, job.budget);
    }

    function reject(uint256 jobId, bytes32, bytes calldata) external {
        Job storage job = jobs[jobId];
        bool open = job.status == JobStatus.Open;
        require(job.id != 0 && uint8(job.status) <= uint8(JobStatus.Submitted), "WrongStatus");
        require(msg.sender == (open ? job.client : job.evaluator), "Unauthorized");
        job.status = JobStatus.Rejected;
        if (!open) paymentToken.transfer(job.client, job.budget);
    }

    function claimRefund(uint256 jobId) external {
        Job storage job = jobs[jobId];
        require(job.status == JobStatus.Funded || job.status == JobStatus.Submitted, "WrongStatus");
        require(block.timestamp >= job.expiredAt, "WrongStatus");
        job.status = JobStatus.Expired;
        if (job.budget > 0) {
            paymentToken.transfer(job.client, job.budget);
            emit Refunded(jobId, job.client, job.budget);
        }
    }

    function _in(uint256 jobId, JobStatus status) internal view returns (Job storage job) {
        job = jobs[jobId];
        require(job.id != 0 && job.status == status, "WrongStatus");
    }
}

/// What `JobEscrowDecoder` allows and refuses, asked directly.
contract JobEscrowDecoderTest is Test {
    uint32 internal constant LIFE = 7 days;
    uint256 internal constant ENDS = 1_800_000_000;

    address internal acct = makeAddr("the account");
    address internal provider = makeAddr("a provider");
    address internal evaluator = makeAddr("an evaluator");
    address internal both = makeAddr("on both lists");

    MockToken internal usd;
    JobEscrowStandIn internal escrow;
    JobEscrowDecoder internal jobs;

    function setUp() public {
        usd = new MockToken();
        escrow = new JobEscrowStandIn(usd);
        jobs = JobEscrowDecoder(deployed("JobEscrowDecoder", abi.encode(address(escrow))));
    }

    function _config() internal view returns (JobEscrowDecoder.Config memory c) {
        c.maxLife = LIFE;
        c.providers = new address[](2);
        (c.providers[0], c.providers[1]) = (provider, both);
        c.evaluators = new address[](2);
        (c.evaluators[0], c.evaluators[1]) = (evaluator, both);
    }

    function _create(address provider_, address evaluator_, uint256 ends, address hook)
        internal
        pure
        returns (bytes memory)
    {
        return abi.encodeCall(IJobEscrow.createJob, (provider_, evaluator_, ends, "a report", hook));
    }

    function _judge(bytes memory order) internal view returns (address, uint256, uint48, uint48, bytes32) {
        return jobs.judge(acct, abi.encode(_config()), order);
    }

    function _refused(bytes memory order, bytes memory why) internal {
        vm.expectRevert(why);
        _judgeExternal(order);
    }

    function _judgeExternal(bytes memory order) internal view {
        jobs.judge(acct, abi.encode(_config()), order);
    }

    /// The three calls, written out here from the escrow's ABI, and what the
    /// decoder answers for each: no charge of its own, no `validTo`, and the
    /// hash of exactly those bytes.
    function test_decoder_theCallsItAllows() public view {
        bytes memory create = abi.encodePacked(
            hex"41528812",
            abi.encode(provider),
            abi.encode(evaluator),
            abi.encode(ENDS),
            abi.encode(uint256(0xa0)), // where the description starts
            abi.encode(address(0)), // no hook
            abi.encode(uint256(8)),
            bytes32("a report")
        );
        assertEq(create, _create(provider, evaluator, ENDS, address(0)));
        (address token, uint256 most, uint48 from, uint48 to, bytes32 digest) = _judge(create);
        assertEq(token, address(0), "opening a job names no token");
        assertEq(most, 0);
        assertEq(from, ENDS - LIFE, "not earlier than its longest life before its end");
        assertEq(to, 0, "a call, not an order");
        assertEq(digest, VenueCalls.digest(0, create));

        bytes memory fund =
            abi.encodePacked(hex"e25ba707", abi.encode(uint256(197)), abi.encode(uint256(0x40)), abi.encode(uint256(0)));
        assertEq(fund, abi.encodeCall(IJobEscrow.fund, (197, "")));
        (token, most, from, to, digest) = _judge(fund);
        assertEq(token, address(usd), "the token has to be one with a limit and no payee list");
        assertEq(most, type(uint256).max, "takes what the operation approved before it");
        assertEq(from, type(uint48).max, "the mark that this is the decoder's word");
        assertEq(to, 0);
        assertEq(digest, VenueCalls.digest(0, fund));

        bytes memory refund = abi.encodePacked(hex"5b7baf64", abi.encode(uint256(197)));
        assertEq(refund, abi.encodeCall(IJobEscrow.claimRefund, (197)));
        (token, most, from, to, digest) = _judge(refund);
        assertEq(token, address(0));
        assertEq(most + from + to, 0);
        assertEq(digest, VenueCalls.digest(0, refund));
    }

    function test_decoder_whoAJobMayName() public {
        address stranger = makeAddr("a stranger");
        _refused(
            _create(stranger, evaluator, ENDS, address(0)),
            abi.encodeWithSelector(JobEscrowDecoder.ProviderNotListed.selector, stranger)
        );
        _refused(
            _create(provider, stranger, ENDS, address(0)),
            abi.encodeWithSelector(JobEscrowDecoder.EvaluatorNotListed.selector, stranger)
        );
        // a provider is no evaluator for being listed, nor the other way round
        _refused(
            _create(evaluator, evaluator, ENDS, address(0)),
            abi.encodeWithSelector(JobEscrowDecoder.ProviderNotListed.selector, evaluator)
        );
        _refused(
            _create(provider, provider, ENDS, address(0)),
            abi.encodeWithSelector(JobEscrowDecoder.EvaluatorNotListed.selector, provider)
        );
        // on both lists: with another as the other party, never with itself
        _judge(_create(both, evaluator, ENDS, address(0)));
        _judge(_create(provider, both, ENDS, address(0)));
        _refused(
            _create(both, both, ENDS, address(0)),
            abi.encodeWithSelector(JobEscrowDecoder.EvaluatorIsAParty.selector, both)
        );
        // a hook: whoever it is
        _refused(
            _create(provider, evaluator, ENDS, stranger),
            abi.encodeWithSelector(JobEscrowDecoder.HookNamed.selector, stranger)
        );
    }

    /// The account and the zero address, where the owner's own list holds them.
    function test_decoder_neverZeroNorTheAccountWhateverTheListsSay() public {
        JobEscrowDecoder.Config memory c = _config();
        c.providers[1] = address(0);
        (c.evaluators[0], c.evaluators[1]) = (acct, address(0));
        bytes memory config = abi.encode(c);
        vm.expectRevert(abi.encodeWithSelector(JobEscrowDecoder.EvaluatorIsAParty.selector, acct));
        jobs.judge(acct, config, _create(provider, acct, ENDS, address(0)));
        vm.expectRevert(abi.encodeWithSelector(JobEscrowDecoder.ProviderNotListed.selector, address(0)));
        jobs.judge(acct, config, _create(address(0), acct, ENDS, address(0)));
        vm.expectRevert(abi.encodeWithSelector(JobEscrowDecoder.EvaluatorNotListed.selector, address(0)));
        jobs.judge(acct, config, _create(provider, address(0), ENDS, address(0)));
        // for another account the first is an evaluator like any other
        jobs.judge(provider, config, _create(provider, acct, ENDS, address(0)));
    }

    function test_decoder_howFarAJobMayEnd() public {
        (,, uint48 from,,) = _judge(_create(provider, evaluator, LIFE, address(0)));
        assertEq(from, 0);
        (,, from,,) = _judge(_create(provider, evaluator, uint256(LIFE) + 1, address(0)));
        assertEq(from, 1);
        (,, from,,) = _judge(_create(provider, evaluator, type(uint48).max, address(0)));
        assertEq(from, type(uint48).max - LIFE);
        uint256[2] memory never = [uint256(type(uint48).max) + 1, type(uint256).max];
        for (uint256 i; i < never.length; i++) {
            _refused(
                _create(provider, evaluator, never[i], address(0)),
                abi.encodeWithSelector(JobEscrowDecoder.NeverEnds.selector, never[i])
            );
        }
    }

    /// Every other function of the deployed escrow, and what is no call at all.
    function test_decoder_everyOtherFunctionIsRefused() public {
        string[16] memory others = [
            "reject(uint256,bytes32,bytes)",
            "setProvider(uint256,address)",
            "setBudget(uint256,uint256,bytes)",
            "submit(uint256,bytes32,bytes)",
            "complete(uint256,bytes32,bytes)",
            "fund(uint256,uint256,bytes)",
            "getJob(uint256)",
            "setPlatformFee(uint256,address)",
            "setEvaluatorFee(uint256)",
            "setHookWhitelist(address,bool)",
            "initialize(address,address,address)",
            "upgradeToAndCall(address,bytes)",
            "grantRole(bytes32,address)",
            "revokeRole(bytes32,address)",
            "renounceRole(bytes32,address)",
            "createJob(address,address,uint256,string)"
        ];
        for (uint256 i; i < others.length; i++) {
            bytes4 selector = bytes4(keccak256(bytes(others[i])));
            _refused(
                abi.encodePacked(selector, abi.encode(uint256(1), uint256(0), uint256(0))),
                abi.encodeWithSelector(JobEscrowDecoder.FunctionRefused.selector, selector)
            );
        }
        _refused("", abi.encodeWithSelector(JobEscrowDecoder.NotACall.selector));
        _refused(hex"415288", abi.encodeWithSelector(JobEscrowDecoder.NotACall.selector));
    }

    /// The ABI has one encoding of a call and a reader takes many: another
    /// offset, bytes after the end, bytes in the padding. Only the one passes.
    function test_decoder_onlyTheOneEncoding() public {
        bytes memory no = abi.encodeWithSelector(JobEscrowDecoder.NotTheCall.selector);
        bytes memory create = _create(provider, evaluator, ENDS, address(0));
        // bytes after the end, a whole word or one byte
        _refused(abi.encodePacked(create, uint256(0)), no);
        _refused(abi.encodePacked(create, uint8(0)), no);
        // a description one word further on, with something in the gap
        _refused(
            abi.encodePacked(
                hex"41528812",
                abi.encode(provider, evaluator, ENDS, uint256(0xc0), address(0)),
                uint256(0xdead),
                uint256(8),
                bytes32("a report")
            ),
            no
        );
        // something in the padding after the description
        bytes memory dirty = bytes.concat(create);
        dirty[dirty.length - 1] = 0x01;
        _refused(dirty, no);

        // `fund` with something for a hook, whatever it is
        _refused(abi.encodeCall(IJobEscrow.fund, (1, hex"00")), no);
        _refused(abi.encodeCall(IJobEscrow.fund, (1, abi.encode(acct))), no);
        // its empty bytes elsewhere, and bytes after them
        _refused(abi.encodePacked(hex"e25ba707", uint256(1), uint256(0x60), uint256(0), uint256(0)), no);
        _refused(abi.encodePacked(abi.encodeCall(IJobEscrow.fund, (1, "")), uint256(0)), no);
        // a job number and nothing else: the escrow would revert on it
        _refused(abi.encodePacked(hex"e25ba707", uint256(1)), no);
        _refused(abi.encodePacked(hex"5b7baf64", uint256(1), uint256(0)), no);
        // cut short
        vm.expectRevert();
        _judgeExternal(hex"5b7baf6400");
        vm.expectRevert();
        _judgeExternal(hex"e25ba707");
        // an address with anything above its 160 bits
        vm.expectRevert();
        _judgeExternal(
            abi.encodePacked(
                hex"41528812",
                uint256(uint160(provider)) | (1 << 160),
                abi.encode(evaluator, ENDS, uint256(0xa0), address(0)),
                uint256(8),
                bytes32("a report")
            )
        );
    }

    /// One byte of an allowed `createJob` changed, every byte to every value:
    /// it passes only where that byte is part of the job's end or of the
    /// description, and is then judged as what it says.
    function test_decoder_everyByteChanged() public view {
        uint256 length = _create(provider, evaluator, ENDS, address(0)).length;
        // a call for each byte: its memory is freed at its end
        for (uint256 i; i < length; i++) {
            this.everyValueAt(i);
        }
    }

    function everyValueAt(uint256 i) external view {
        bytes memory config = abi.encode(_config());
        bytes memory create = _create(provider, evaluator, ENDS, address(0));
        bytes1 was = create[i];
        for (uint256 to; to < 256; to++) {
            if (bytes1(uint8(to)) == was) continue;
            create[i] = bytes1(uint8(to));
            // the end's six low bytes, and the eight characters of "a report"
            bool free = (i >= 4 + 96 - 6 && i < 4 + 96) || (i >= 4 + 192 && i < 4 + 200)
            // the text's length, up to its whole word: the zeros after "a report" are then text
            || (i == 4 + 192 - 1 && to >= 8 && to <= 32);
            string memory at = string.concat("byte ", vm.toString(i), " to ", vm.toString(to));
            try jobs.judge(acct, config, create) returns (address, uint256, uint48 from, uint48, bytes32 d) {
                assertTrue(free, string.concat(at, ": not the agent's to choose"));
                (,, uint256 ends,,) = abi.decode(this.tail(create), (address, address, uint256, string, address));
                assertEq(from, ends > LIFE ? ends - LIFE : 0, at);
                assertEq(d, VenueCalls.digest(0, create), at);
            } catch {
                assertFalse(free, string.concat(at, ": the agent's to choose"));
            }
        }
    }

    function tail(bytes calldata data) external pure returns (bytes memory) {
        return data[4:];
    }

    /// The longest lists, the names last on them, and four kilobytes of
    /// description, inside the gas `PolicyRecords` gives a decoder.
    function test_decoder_theLongestListsFitTheGasBound() public view {
        JobEscrowDecoder.Config memory c = _full(16);
        (bool ok,) = address(jobs).staticcall{gas: 150_000}(
            abi.encodeCall(
                JobEscrowDecoder.judge,
                (
                    acct,
                    abi.encode(c),
                    abi.encodeCall(
                        IJobEscrow.createJob,
                        (c.providers[15], c.evaluators[15], ENDS, string(new bytes(4096)), address(0))
                    )
                )
            )
        );
        assertTrue(ok);
    }

    /// ERC-7562 (house rule 4): the decoder's code has none of the opcodes a
    /// validation may not run: no clock, no block, no storage, and no call but
    /// a static one, which only the constructor and `checkConfig` make.
    function test_decoder_noOpcodeValidationMayNotRun() public view {
        bytes memory code = address(jobs).code;
        assertGt(code.length, 0);
        // TIMESTAMP, NUMBER, BLOCKHASH, COINBASE, PREVRANDAO, GASLIMIT, BASEFEE, BLOBHASH, BLOBBASEFEE,
        // BALANCE, ORIGIN, GASPRICE, SELFBALANCE, SLOAD, SSTORE, TLOAD, TSTORE, CREATE, CALL, CALLCODE,
        // DELEGATECALL, CREATE2, SELFDESTRUCT
        bytes memory banned = hex"42434041444548494a31323a4754555c5df0f1f2f4f5ff";
        uint256 mask;
        for (uint256 b; b < banned.length; b++) {
            mask |= 1 << uint8(banned[b]);
        }
        for (uint256 k; k < code.length; k++) {
            uint8 op = uint8(code[k]);
            assertEq((mask >> op) & 1, 0, string.concat("a banned opcode at ", vm.toString(k)));
            // the data of a PUSH is not code
            if (op >= 0x60 && op <= 0x7f) k += op - 0x5f;
        }
    }

    function _full(uint256 length) internal pure returns (JobEscrowDecoder.Config memory c) {
        c.maxLife = LIFE;
        c.providers = new address[](length);
        c.evaluators = new address[](length);
        for (uint256 i; i < length; i++) {
            (c.providers[i], c.evaluators[i]) = (address(uint160(0x1000 + i)), address(uint160(0x2000 + i)));
        }
    }

    /// What a refund is asked with: the token, the name `judge` gave the
    /// payment, and the escrow's `claimRefund` of that job. Only for a `fund`
    /// as `judge` passes it.
    function testFuzz_decoder_theRefundOfAJob(uint256 jobId) public {
        bytes memory fund = abi.encodeCall(IJobEscrow.fund, (jobId, ""));
        (address paidIn, bytes32 name, bytes memory call) = jobs.refund(fund);
        (,,,, bytes32 digest) = jobs.judge(acct, abi.encode(_config()), fund);
        assertEq(paidIn, address(usd));
        assertEq(name, digest);
        assertEq(call, abi.encodeCall(IJobEscrow.claimRefund, (jobId)));
        vm.expectRevert(JobEscrowDecoder.NotTheCall.selector);
        jobs.refund(abi.encodeCall(IJobEscrow.fund, (jobId, "x")));
        vm.expectRevert(JobEscrowDecoder.NotTheCall.selector);
        jobs.refund(bytes.concat(fund, hex"00"));
        vm.expectRevert(abi.encodeWithSelector(JobEscrowDecoder.FunctionRefused.selector, IJobEscrow.claimRefund.selector));
        jobs.refund(call);
        vm.expectRevert(JobEscrowDecoder.NotACall.selector);
        jobs.refund(hex"c0ff");
    }

    /// A list past the bound allows nothing, whether or not `checkConfig` was asked.
    function test_decoder_aListPastTheBoundAllowsNothing() public {
        JobEscrowDecoder.Config memory c = _full(17);
        bytes memory create = _create(c.providers[0], c.evaluators[0], ENDS, address(0));
        vm.expectRevert(JobEscrowDecoder.InvalidConfig.selector);
        jobs.judge(acct, abi.encode(c), create);
        // the evaluators' list alone
        c.providers = _full(16).providers;
        vm.expectRevert(JobEscrowDecoder.InvalidConfig.selector);
        jobs.judge(acct, abi.encode(c), create);
        // and a config that is none, for each of the three calls
        bytes[3] memory calls =
            [create, abi.encodeCall(IJobEscrow.fund, (1, "")), abi.encodeCall(IJobEscrow.claimRefund, (1))];
        for (uint256 i; i < calls.length; i++) {
            vm.expectRevert();
            jobs.judge(acct, hex"", calls[i]);
        }
    }

    function _badConfig(JobEscrowDecoder.Config memory c) internal {
        vm.expectRevert(JobEscrowDecoder.InvalidConfig.selector);
        jobs.checkConfig(abi.encode(c));
    }

    function test_decoder_checkConfig() public {
        assertTrue(jobs.checkConfig(abi.encode(_config())));
        assertTrue(jobs.checkConfig(abi.encode(_full(16))));
        _badConfig(_full(17));
        JobEscrowDecoder.Config memory c = _config();
        c.providers = new address[](0);
        _badConfig(c);
        c = _config();
        c.evaluators = new address[](0);
        _badConfig(c);
        // zero, and one twice, on either list
        c = _config();
        c.providers[1] = address(0);
        _badConfig(c);
        c.providers[1] = provider;
        _badConfig(c);
        c = _config();
        c.evaluators[0] = address(0);
        _badConfig(c);
        c.evaluators[0] = both;
        _badConfig(c);
        // a life in which the escrow opens no job
        c = _config();
        c.maxLife = 5 minutes;
        _badConfig(c);
        c.maxLife = 5 minutes + 1;
        assertTrue(jobs.checkConfig(abi.encode(c)));
        // an escrow paid in another token than when the decoder was made
        address other = address(new MockToken());
        vm.mockCall(address(escrow), abi.encodeCall(IJobEscrow.paymentToken, ()), abi.encode(other));
        vm.expectRevert(abi.encodeWithSelector(JobEscrowDecoder.AnotherToken.selector, other));
        jobs.checkConfig(abi.encode(_config()));
    }

    /// Deployed through a call of its own, so that the revert is the constructor's.
    function build(address place) external returns (JobEscrowDecoder) {
        return JobEscrowDecoder(deployed("JobEscrowDecoder", abi.encode(place)));
    }

    function test_decoder_whatItIs() public {
        assertEq(jobs.venue(), address(escrow));
        assertEq(jobs.spender(), address(escrow));
        assertEq(jobs.token(), address(usd));
        assertFalse(jobs.untouched(acct, ""));
        vm.expectRevert(JobEscrowDecoder.NotAnEscrow.selector);
        this.build(makeAddr("no code"));
        // an escrow whose token has no code
        vm.mockCall(address(escrow), abi.encodeCall(IJobEscrow.paymentToken, ()), abi.encode(makeAddr("no token")));
        vm.expectRevert(JobEscrowDecoder.NotAnEscrow.selector);
        this.build(address(escrow));
    }
}

/// An agent that pays for work through the escrow, under a mandate: it opens
/// a job, funds it in one operation that gives the allowance, uses it and
/// withdraws it, and claims a refund. Run on the stand-in here and on the
/// deployed code in `JobEscrowDeployedTest`.
contract JobEscrowTradingTest is TradingTest {
    uint32 internal constant JOB_LIFE = 7 days;
    PermissionId internal constant LATER_ID = PermissionId.wrap(0x6c617472); // "latr"

    IJobs internal escrow;
    JobEscrowDecoder internal jobs;
    address internal provider = makeAddr("a provider");
    address internal evaluator = makeAddr("an evaluator");
    address internal stranger = makeAddr("a stranger");

    // --- the world ---

    /// The escrow the tests run on, paid in `usd`.
    function _newEscrow() internal virtual returns (address) {
        return address(new JobEscrowStandIn(usd));
    }

    /// A mandate with the escrow as its venue. The owner gives the escrow no
    /// allowance: the agent gives one, in the operation that uses it.
    function _withJobs() internal {
        _world();
        escrow = IJobs(_newEscrow());
        jobs = JobEscrowDecoder(deployed("JobEscrowDecoder", abi.encode(address(escrow))));
        assertTrue(jobs.checkConfig(_jobConfig(provider)));
        _install(TRD_ID, _jobParams(provider));
    }

    function _jobConfig(address provider_) internal view returns (bytes memory) {
        JobEscrowDecoder.Config memory c;
        c.maxLife = JOB_LIFE;
        c.providers = new address[](1);
        c.providers[0] = provider_;
        c.evaluators = new address[](1);
        c.evaluators[0] = evaluator;
        return abi.encode(c);
    }

    function _jobParams(address provider_) internal view returns (bytes memory) {
        (address[] memory targets, bytes4[] memory selectors) = _jobTargets();
        return _paramsFor(
            targets, selectors, DAY, _venues(address(jobs), address(jobs).codehash, keccak256(_jobConfig(provider_)))
        );
    }

    /// The registration, the token's `approve`, and the counter the shared install looks for.
    function _jobTargets() internal view returns (address[] memory targets, bytes4[] memory selectors) {
        targets = new address[](3);
        selectors = new bytes4[](3);
        (targets[0], selectors[0]) = (address(policy), AgentPolicy.orderRegister.selector);
        (targets[1], selectors[1]) = (address(counter), Counter.increment.selector);
        (targets[2], selectors[2]) = (address(usd), MockToken.approve.selector);
    }

    // --- the agent's operations ---

    function _createCall(address provider_, uint256 ends) internal view returns (bytes memory) {
        return abi.encodeCall(IJobEscrow.createJob, (provider_, evaluator, ends, "a report", address(0)));
    }

    function _fundCall(uint256 jobId) internal pure returns (bytes memory) {
        return abi.encodeCall(IJobEscrow.fund, (jobId, ""));
    }

    function _register(bytes memory call) internal view returns (Execution memory) {
        return Execution(
            address(policy),
            0,
            abi.encodeCall(AgentPolicy.orderRegister, (address(jobs), _jobConfig(provider), call))
        );
    }

    function _approval(uint256 amount) internal view returns (Execution memory) {
        return Execution(address(usd), 0, abi.encodeCall(MockToken.approve, (address(escrow), amount)));
    }

    /// A call registered, and `made` in the leg after it.
    function _step(bytes memory registered, bytes memory made) internal view returns (Execution[] memory legs) {
        legs = new Execution[](2);
        legs[0] = _register(registered);
        legs[1] = Execution(address(escrow), 0, made);
    }

    /// The whole of a funding: the allowance given, used and withdrawn.
    function _funding(uint256 jobId, uint256 amount) internal view returns (Execution[] memory legs) {
        legs = new Execution[](4);
        legs[0] = _approval(amount);
        legs[1] = _register(_fundCall(jobId));
        legs[2] = Execution(address(escrow), 0, _fundCall(jobId));
        legs[3] = _approval(0);
    }

    function _batchAs(PermissionId id, Execution[] memory legs) internal view returns (PackedUserOperation memory op) {
        bytes memory callData = abi.encodeWithSelector(
            Kernel.execute.selector, ExecMode.wrap(bytes32(CallType.unwrap(CALLTYPE_BATCH))), ExecLib.encodeBatch(legs)
        );
        op = _op(_permissionNonce(id), callData);
        op.signature = abi.encodePacked(
            bytes1(0), bytes8(uint64(6)), bytes6(_today()), bytes1(0xff), _sign(AGENT, entryPoint.getUserOpHash(op))
        );
    }

    function _batch(Execution[] memory legs) internal view returns (PackedUserOperation memory) {
        return _batchAs(TRD_ID, legs);
    }

    /// A job of the account's, opened by the agent, with a budget from its provider.
    function _opened(uint256 budget) internal returns (uint256 jobId) {
        bytes memory create = _createCall(provider, block.timestamp + 3 days);
        _send(_batch(_step(create, create)));
        jobId = escrow.jobCounter();
        assertEq(escrow.getJob(jobId).client, acct, "the job was opened");
        vm.prank(provider);
        escrow.setBudget(jobId, budget, "");
    }

    /// An operation that passes validation and whose execution reverts: the
    /// job stays as it was, nothing is paid and no allowance is left.
    function _sendInVain(uint256 jobId, Execution[] memory legs) internal {
        uint256 held = usd.balanceOf(acct);
        JobStatus status = escrow.getJob(jobId).status;
        uint256 nonce = _permissionNonce(TRD_ID);
        _send(_batch(legs));
        assertEq(_permissionNonce(TRD_ID), nonce + 1, "the operation was included");
        assertEq(uint8(escrow.getJob(jobId).status), uint8(status), "the job is as it was");
        assertEq(usd.balanceOf(acct), held, "nothing was paid");
        assertEq(usd.allowance(acct, address(escrow)), 0, "no allowance is left");
    }

    // --- a job's life ---

    function test_job_openedFundedAndPaid() public {
        _withJobs();
        uint256 jobId = _opened(100e6);
        Job memory job = escrow.getJob(jobId);
        assertEq(job.provider, provider);
        assertEq(job.evaluator, evaluator);
        assertEq(job.hook, address(0));
        assertEq(_usdSpent(), 0, "opening a job costs nothing");

        uint256 before = usd.balanceOf(acct);
        _send(_batch(_funding(jobId, 100e6)));
        assertEq(uint8(escrow.getJob(jobId).status), uint8(JobStatus.Funded));
        assertEq(usd.balanceOf(acct), before - 100e6);
        assertEq(usd.balanceOf(address(escrow)), 100e6, "in escrow");
        assertEq(_usdSpent(), 100e6, "charged when the allowance was given");
        assertEq(usd.allowance(acct, address(escrow)), 0);

        vm.prank(provider);
        escrow.submit(jobId, keccak256("the work"), "");
        vm.prank(evaluator);
        escrow.complete(jobId, bytes32(0), "");
        assertEq(usd.balanceOf(provider), 100e6, "the provider is paid");
        assertEq(uint8(escrow.getJob(jobId).status), uint8(JobStatus.Completed));
    }

    /// The three events the CLI reads, field by field, on the stand-in here and
    /// on the deployed code in `JobEscrowDeployedTest`.
    function test_job_whatTheEscrowSaysOfEachStep() public {
        _withJobs();
        uint256 ends = block.timestamp + 3 days;
        bytes memory create = _createCall(provider, ends);
        uint256 jobId = escrow.jobCounter() + 1;
        vm.expectEmit(address(escrow));
        emit IJobEvents.JobCreated(jobId, acct, provider, evaluator, ends, address(0));
        _send(_batch(_step(create, create)));
        vm.prank(provider);
        escrow.setBudget(jobId, 100e6, "");
        vm.expectEmit(address(escrow));
        emit IJobEvents.JobFunded(jobId, acct, 100e6);
        _send(_batch(_funding(jobId, 100e6)));
        vm.warp(ends);
        bytes memory refund = abi.encodeCall(IJobEscrow.claimRefund, (jobId));
        vm.expectEmit(address(escrow));
        emit IJobEvents.Refunded(jobId, acct, 100e6);
        _send(_batch(_step(refund, refund)));
    }

    /// The evaluator's rejection and the job's end give the whole budget back
    /// to the account, and nothing back to the mandate's budget.
    function test_job_aRefundIsTokensAndNotBudget() public {
        _withJobs();
        uint256 before = usd.balanceOf(acct);
        uint256 rejected = _opened(60e6);
        _send(_batch(_funding(rejected, 60e6)));
        vm.prank(evaluator);
        escrow.reject(rejected, bytes32(0), "");
        assertEq(usd.balanceOf(acct), before);

        uint256 expired = _opened(70e6);
        _send(_batch(_funding(expired, 70e6)));
        bytes memory claim = abi.encodeCall(IJobEscrow.claimRefund, (expired));
        // before the end the escrow refuses
        _sendInVain(expired, _step(claim, claim));
        assertEq(_usdSpent(), 130e6, "neither is given back");
        vm.warp(escrow.getJob(expired).expiredAt);
        _send(_batch(_step(claim, claim)));
        assertEq(uint8(escrow.getJob(expired).status), uint8(JobStatus.Expired));
        assertEq(usd.balanceOf(acct), before);
    }

    /// The owner revokes the mandate: the agent opens, funds and claims
    /// nothing more, and a job already funded stays funded until its
    /// evaluator decides or it ends, when a stranger can return it.
    function test_job_aRevokeDoesNotReachWhatIsInEscrow() public {
        _withJobs();
        uint256 before = usd.balanceOf(acct);
        uint256 jobId = _opened(100e6);
        _send(_batch(_funding(jobId, 100e6)));
        _send(_rootOp(_singleCall(acct, 0, _uninstallCall(ValidatorLib.permissionToIdentifier(TRD_ID)))));
        assertEq(uint8(escrow.getJob(jobId).status), uint8(JobStatus.Funded));
        bytes memory claim = abi.encodeCall(IJobEscrow.claimRefund, (jobId));
        vm.warp(escrow.getJob(jobId).expiredAt);
        _expectRefused(_batch(_step(claim, claim)));
        vm.prank(stranger);
        escrow.claimRefund(jobId);
        assertEq(usd.balanceOf(acct), before);
    }

    // --- what a job can cost ---

    /// The provider sets the budget, and may change it after the agent read
    /// it: up, and the allowance does not reach; down, and less is taken. The
    /// charge is the allowance's either way.
    function test_job_aBudgetChangedAfterItWasRead() public {
        _withJobs();
        uint256 jobId = _opened(100e6);
        vm.prank(provider);
        escrow.setBudget(jobId, 100e6 + 1, "");
        _sendInVain(jobId, _funding(jobId, 100e6));
        assertEq(_usdSpent(), 100e6, "charged, though the escrow refused");

        vm.prank(provider);
        escrow.setBudget(jobId, 30e6, "");
        uint256 before = usd.balanceOf(acct);
        _send(_batch(_funding(jobId, 100e6)));
        assertEq(usd.balanceOf(acct), before - 30e6, "the budget as it stands");
        assertEq(usd.allowance(acct, address(escrow)), 0, "the rest withdrawn");
        assertEq(_usdSpent(), 200e6);
    }

    function test_job_heldToTheCapAndTheBudget() public {
        _withJobs();
        uint256 jobId = _opened(USD_MAX);
        // one operation's cap
        _expectRefused(_batch(_funding(jobId, USD_MAX + 1)));
        _send(_batch(_funding(jobId, USD_MAX)));
        uint256 second = _opened(USD_MAX);
        _send(_batch(_funding(second, USD_MAX)));
        // the period's budget
        uint256 left = USD_BUDGET - 2 * uint256(USD_MAX);
        uint256 third = _opened(left);
        _expectRefused(_batch(_funding(third, left + 1)));
        _send(_batch(_funding(third, left)));
        assertEq(_usdSpent(), USD_BUDGET);
        assertEq(usd.balanceOf(address(escrow)), USD_BUDGET, "all that is in escrow was counted");
    }

    /// Without its last leg the operation leaves an allowance, and is refused.
    function test_job_theAllowanceIsWithdrawnInTheSameOperation() public {
        _withJobs();
        uint256 jobId = _opened(100e6);
        Execution[] memory whole = _funding(jobId, 100e6);
        Execution[] memory open = new Execution[](3);
        (open[0], open[1], open[2]) = (whole[0], whole[1], whole[2]);
        _expectRefused(_batch(open));
        // withdrawn from another spender: this one's is still open
        whole[3] = Execution(address(usd), 0, abi.encodeCall(MockToken.approve, (stranger, 0)));
        _expectRefused(_batch(whole));
        assertEq(_usdSpent(), 0);
    }

    // --- a job is paid from the operation's own approval (#674) ---

    /// An allowance the owner left funds no job: nothing would have charged
    /// it. The agent's own approval takes that allowance's place.
    function test_job_aStandingAllowanceFundsNothing() public {
        _withJobs();
        uint256 jobId = _opened(150e6);
        vm.prank(acct);
        usd.approve(address(escrow), 150e6);
        _expectRefused(_batch(_step(_fundCall(jobId), _fundCall(jobId))));
        assertEq(_usdSpent(), 0);
        // less approved than the job costs: the escrow gets no further than that, and
        // the reverted operation leaves the owner's allowance as it was
        _send(_batch(_funding(jobId, 100e6)));
        assertEq(uint8(escrow.getJob(jobId).status), uint8(JobStatus.Open));
        assertEq(usd.allowance(acct, address(escrow)), 150e6);
        assertEq(_usdSpent(), 100e6);
        _send(_batch(_funding(jobId, 150e6)));
        assertEq(usd.allowance(acct, address(escrow)), 0);
        assertEq(usd.balanceOf(address(escrow)), 150e6);
        assertEq(_usdSpent(), 250e6, "what was paid was charged");
    }

    /// Four legs: `first`, the registration, `fund`, and the withdrawal.
    function _fundingAfter(uint256 jobId, Execution memory first) internal view returns (Execution[] memory legs) {
        legs = _funding(jobId, 100e6);
        legs[0] = first;
    }

    /// Only the account's `approve` of this token to this escrow, in this
    /// operation and before the registration, is what a job is paid from.
    function test_job_whichApprovalPaysAJob() public {
        _withJobs();
        uint256 jobId = _opened(100e6);
        // none at all
        _expectRefused(_batch(_step(_fundCall(jobId), _fundCall(jobId))));
        // an approval of nothing
        _expectRefused(_batch(_fundingAfter(jobId, _approval(0))));
        // to another spender, withdrawn there: the escrow has none
        Execution[] memory legs = new Execution[](5);
        legs[0] = Execution(address(usd), 0, abi.encodeCall(MockToken.approve, (stranger, 100e6)));
        legs[1] = _register(_fundCall(jobId));
        legs[2] = Execution(address(escrow), 0, _fundCall(jobId));
        legs[3] = Execution(address(usd), 0, abi.encodeCall(MockToken.approve, (stranger, 0)));
        legs[4] = _approval(0);
        _expectRefused(_batch(legs));
        // given and withdrawn before the registration
        legs[0] = _approval(100e6);
        legs[1] = _approval(0);
        legs[2] = _register(_fundCall(jobId));
        legs[3] = Execution(address(escrow), 0, _fundCall(jobId));
        _expectRefused(_batch(legs));
        // given after the call
        legs = _funding(jobId, 100e6);
        (legs[0], legs[1], legs[2]) = (legs[1], legs[2], legs[0]);
        _expectRefused(_batch(legs));
        assertEq(_usdSpent(), 0);
        // the control
        _send(_batch(_funding(jobId, 100e6)));
        assertEq(uint8(escrow.getJob(jobId).status), uint8(JobStatus.Funded));
        // an approval of the operation before pays nothing in the next
        uint256 next = _opened(100e6);
        _expectRefused(_batch(_step(_fundCall(next), _fundCall(next))));
    }

    /// `increaseAllowance` adds to what stood before, which validation may
    /// not read: no job is paid from it, nor from an approval it was added to.
    function test_job_anIncreasedAllowancePaysNoJob() public {
        _withJobs();
        uint256 jobId = _opened(100e6);
        (address[] memory targets, bytes4[] memory selectors) = _jobTargets();
        address[] memory more = new address[](4);
        bytes4[] memory calls = new bytes4[](4);
        for (uint256 i; i < 3; i++) (more[i], calls[i]) = (targets[i], selectors[i]);
        (more[3], calls[3]) = (address(usd), bytes4(0x39509351));
        _install(
            LATER_ID,
            _paramsFor(more, calls, DAY, _venues(address(jobs), address(jobs).codehash, keccak256(_jobConfig(provider))))
        );
        Execution memory increase =
            Execution(address(usd), 0, abi.encodeWithSelector(bytes4(0x39509351), address(escrow), uint256(100e6)));
        _expectRefused(_batchAs(LATER_ID, _fundingAfter(jobId, increase)));
        Execution[] memory legs = new Execution[](5);
        Execution[] memory whole = _funding(jobId, 60e6);
        (legs[0], legs[1], legs[2], legs[3], legs[4]) = (whole[0], increase, whole[1], whole[2], whole[3]);
        _expectRefused(_batchAs(LATER_ID, legs));
        // by nothing, too: one rule for the function
        legs[1].callData = abi.encodeWithSelector(bytes4(0x39509351), address(escrow), uint256(0));
        _expectRefused(_batchAs(LATER_ID, legs));
        // the control, under the same mandate
        _send(_batchAs(LATER_ID, _funding(jobId, 100e6)));
        assertEq(uint8(escrow.getJob(jobId).status), uint8(JobStatus.Funded));
    }

    /// One approval pays one job. Two jobs in an operation take two.
    function test_job_oneApprovalPaysOneJob() public {
        _withJobs();
        uint256 first = _opened(40e6);
        uint256 second = _opened(60e6);
        Execution[] memory legs = new Execution[](6);
        legs[0] = _approval(100e6);
        legs[1] = _register(_fundCall(first));
        legs[2] = Execution(address(escrow), 0, _fundCall(first));
        legs[3] = _register(_fundCall(second));
        legs[4] = Execution(address(escrow), 0, _fundCall(second));
        legs[5] = _approval(0);
        _expectRefused(_batch(legs));
        assertEq(_usdSpent(), 0);

        Execution[] memory both = new Execution[](7);
        both[0] = _approval(40e6);
        (both[1], both[2]) = (legs[1], legs[2]);
        both[3] = _approval(60e6);
        (both[4], both[5], both[6]) = (legs[3], legs[4], legs[5]);
        _send(_batch(both));
        assertEq(uint8(escrow.getJob(first).status), uint8(JobStatus.Funded));
        assertEq(uint8(escrow.getJob(second).status), uint8(JobStatus.Funded));
        assertEq(usd.balanceOf(address(escrow)), 100e6);
        assertEq(_usdSpent(), 100e6);
        assertEq(usd.allowance(acct, address(escrow)), 0);
    }

    /// Two operations in one bundle are validated in one transaction. An
    /// approval of the one is no approval of the other.
    function test_job_anotherOperationsApprovalPaysNothing() public {
        _withJobs();
        uint256 first = _opened(40e6);
        uint256 second = _opened(40e6);
        uint256 nonce = _permissionNonce(TRD_ID);
        PackedUserOperation[] memory ops = new PackedUserOperation[](2);
        ops[0] = _signedAt(nonce, _funding(first, 40e6));
        ops[1] = _signedAt(nonce + 1, _step(_fundCall(second), _fundCall(second)));
        vm.expectRevert(
            abi.encodeWithSelector(
                IEntryPoint.FailedOpWithRevert.selector,
                1, // the second of the two
                "AA23 reverted",
                abi.encodeWithSelector(ValidationManager.PolicyFailed.selector, uint256(0))
            )
        );
        entryPoint.handleOps(ops, payable(makeAddr("bundler")));
        // each with its own
        ops[1] = _signedAt(nonce + 1, _funding(second, 40e6));
        entryPoint.handleOps(ops, payable(makeAddr("bundler")));
        assertEq(usd.balanceOf(address(escrow)), 80e6);
        assertEq(_usdSpent(), 80e6);
    }

    /// The agent's batch with a nonce of its own.
    function _signedAt(uint256 nonce, Execution[] memory legs) internal view returns (PackedUserOperation memory) {
        return _signedAs(TRD_ID, nonce, legs);
    }

    /// The same under another permission.
    function _signedAs(PermissionId id, uint256 nonce, Execution[] memory legs)
        internal
        view
        returns (PackedUserOperation memory op)
    {
        op = _batchAs(id, legs);
        op.nonce = nonce;
        op.signature = abi.encodePacked(
            bytes1(0), bytes8(uint64(6)), bytes6(_today()), bytes1(0xff), _sign(AGENT, entryPoint.getUserOpHash(op))
        );
    }

    /// A mandate that pays the token to a list funds no job with it: the
    /// registration is refused, with the allowance given or without.
    function test_job_aTokenWithAPayeeListFundsNothing() public {
        _withJobs();
        uint256 jobId = _opened(100e6);
        AgentPolicy.TokenCap[] memory caps = new AgentPolicy.TokenCap[](1);
        caps[0] = AgentPolicy.TokenCap(address(usd), USD_MAX, USD_BUDGET, bytes32(0));
        AgentPolicy.TokenPayees[] memory lists = new AgentPolicy.TokenPayees[](1);
        lists[0] = _list(address(usd), address(escrow), address(0));
        (address[] memory targets, bytes4[] memory selectors) = _jobTargets();
        AgentPolicy.Venue[] memory venues =
            _venues(address(jobs), address(jobs).codehash, keccak256(_jobConfig(provider)));
        _install(
            LATER_ID,
            abi.encode(targets, selectors, MAX_VALUE, BUDGET, tradingExpiry, caps, uint48(0), lists, DAY, venues)
        );
        _expectRefused(_batchAs(LATER_ID, _step(_fundCall(jobId), _fundCall(jobId))));
        // the list names the escrow, so the allowance could be given: refused all the same
        _expectRefused(_batchAs(LATER_ID, _funding(jobId, 100e6)));
        // the calls that name no token pass there
        bytes memory create = _createCall(provider, block.timestamp + 3 days);
        _send(_batchAs(LATER_ID, _step(create, create)));
        assertEq(escrow.jobCounter(), jobId + 1);
    }

    // --- a refund returns to the budget (#674) ---

    /// `_withJobs`, with `venueReclaim` on the agent's allow-list.
    function _withRefunds() internal {
        _withJobs();
        (address[] memory targets, bytes4[] memory selectors) = _jobTargets();
        address[] memory more = new address[](4);
        bytes4[] memory calls = new bytes4[](4);
        for (uint256 i; i < 3; i++) (more[i], calls[i]) = (targets[i], selectors[i]);
        (more[3], calls[3]) = (address(policy), IAgentPolicy.venueReclaim.selector);
        _install(
            LATER_ID,
            _paramsFor(more, calls, DAY, _venues(address(jobs), address(jobs).codehash, keccak256(_jobConfig(provider))))
        );
    }

    function _reclaim(uint256 jobId) internal view returns (Execution memory) {
        return Execution(
            address(policy),
            0,
            abi.encodeCall(IAgentPolicy.venueReclaim, (_later(), address(jobs), _fundCall(jobId)))
        );
    }

    function _later() internal pure returns (bytes32) {
        return bytes32(PermissionId.unwrap(LATER_ID));
    }

    function _laterSpent() internal view returns (uint256) {
        return policy.tokenLimit(acct, _later(), address(usd)).spent;
    }

    function _left(uint256 jobId) internal view returns (Paid memory) {
        return policy.venuePaid(acct, _later(), address(escrow), address(usd), VenueCalls.digest(0, _fundCall(jobId)));
    }

    function _one(Execution memory leg) internal pure returns (Execution[] memory legs) {
        legs = new Execution[](1);
        legs[0] = leg;
    }

    /// A job that ends within the period, funded with `amount` approved.
    function _paidShort(uint256 budget, uint256 amount) internal returns (uint256 jobId) {
        bytes memory create = _createCall(provider, block.timestamp + 10 minutes);
        _send(_batchAs(LATER_ID, _step(create, create)));
        jobId = escrow.jobCounter();
        vm.prank(provider);
        escrow.setBudget(jobId, budget, "");
        _send(_batchAs(LATER_ID, _funding(jobId, amount)));
        assertEq(uint8(escrow.getJob(jobId).status), uint8(JobStatus.Funded));
    }

    /// The operation is included and its execution reverts: the count, the
    /// record and the balance stay.
    function _reclaimsInVain(uint256 jobId) internal {
        (uint256 spent, uint256 sum, uint256 held) = (_laterSpent(), _left(jobId).sum, usd.balanceOf(acct));
        uint256 nonce = _permissionNonce(LATER_ID);
        _send(_batchAs(LATER_ID, _one(_reclaim(jobId))));
        assertEq(_permissionNonce(LATER_ID), nonce + 1, "the operation was included");
        assertEq(_laterSpent(), spent, "the charge stays");
        assertEq(_left(jobId).sum, sum, "and the record");
        assertEq(usd.balanceOf(acct), held, "nothing came back");
    }

    function test_job_anExpiredJobsRefundReturnsToTheBudget() public {
        _withRefunds();
        uint256 before = usd.balanceOf(acct);
        uint256 jobId = _paidShort(100e6, 100e6);
        assertEq(_laterSpent(), 100e6);
        assertEq(_left(jobId).sum, 100e6);
        // not while the provider may still deliver
        _reclaimsInVain(jobId);
        vm.warp(escrow.getJob(jobId).expiredAt);
        vm.expectEmit(address(policy));
        emit AgentPolicy.VenueReclaimed(
            acct, _later(), address(jobs), VenueCalls.digest(0, _fundCall(jobId)), address(usd), 100e6
        );
        _send(_batchAs(LATER_ID, _one(_reclaim(jobId))));
        assertEq(uint8(escrow.getJob(jobId).status), uint8(JobStatus.Expired));
        assertEq(usd.balanceOf(acct), before);
        assertEq(_laterSpent(), 0, "the budget is whole again");
        assertEq(_left(jobId).sum, 0);
        // and once
        _reclaimsInVain(jobId);
    }

    /// The charge is the approval's, the refund what the escrow took.
    function test_job_aRefundOfLessThanWasApproved() public {
        _withRefunds();
        uint256 jobId = _paidShort(30e6, 100e6);
        assertEq(_laterSpent(), 100e6);
        vm.warp(escrow.getJob(jobId).expiredAt);
        _send(_batchAs(LATER_ID, _one(_reclaim(jobId))));
        assertEq(_laterSpent(), 70e6);
        assertEq(_left(jobId).sum, 70e6, "never paid, and never to come back");
    }

    /// In a later period the refund is tokens and no budget: that period paid
    /// none of it.
    function test_job_aRefundInALaterPeriodIsNoBudget() public {
        _withRefunds();
        uint256 jobId = _paidShort(100e6, 100e6);
        vm.warp(block.timestamp + DAY);
        _paidShort(40e6, 40e6);
        assertEq(_laterSpent(), 40e6);
        uint256 held = usd.balanceOf(acct);
        _send(_batchAs(LATER_ID, _one(_reclaim(jobId))));
        assertEq(usd.balanceOf(acct), held + 100e6);
        assertEq(_laterSpent(), 40e6);
        assertEq(_left(jobId).sum, 0);
    }

    /// What the escrow pays back in anybody else's transaction the policy does
    /// not see: the evaluator's rejection, and a refund a stranger asked for.
    function test_job_aRefundThePolicyDidNotAskForStaysCharged() public {
        _withRefunds();
        uint256 rejected = _paidShort(60e6, 60e6);
        uint256 claimed = _paidShort(40e6, 40e6);
        uint256 held = usd.balanceOf(acct);
        vm.prank(evaluator);
        escrow.reject(rejected, bytes32(0), "");
        vm.warp(escrow.getJob(claimed).expiredAt);
        vm.prank(stranger);
        escrow.claimRefund(claimed);
        assertEq(usd.balanceOf(acct), held + 100e6);
        _reclaimsInVain(rejected);
        _reclaimsInVain(claimed);
        assertEq(_laterSpent(), 100e6);
    }

    /// A job funded under one mandate returns nothing to another's budget.
    function test_job_aRefundIsOfTheMandateThatPaid() public {
        _withRefunds();
        bytes memory create = _createCall(provider, block.timestamp + 10 minutes);
        _send(_batch(_step(create, create)));
        uint256 jobId = escrow.jobCounter();
        vm.prank(provider);
        escrow.setBudget(jobId, 80e6, "");
        _send(_batch(_funding(jobId, 80e6)));
        assertEq(_usdSpent(), 80e6);
        vm.warp(escrow.getJob(jobId).expiredAt);
        _reclaimsInVain(jobId);
        // the first mandate's agent may not ask: `venueReclaim` is not on its list
        _expectRefused(_batch(_one(_reclaim(jobId))));
        // the owner may, for the mandate that paid
        vm.prank(acct);
        policy.venueReclaim(TRD, address(jobs), _fundCall(jobId));
        assertEq(_usdSpent(), 0);
    }

    /// A payment whose execution reverted was charged and left the account
    /// nothing short. When the job is paid at last and refunded, what came
    /// back returns, and the other charge stays.
    function test_job_paidAtTheSecondAttempt() public {
        _withRefunds();
        bytes memory create = _createCall(provider, block.timestamp + 10 minutes);
        _send(_batchAs(LATER_ID, _step(create, create)));
        uint256 jobId = escrow.jobCounter();
        vm.prank(provider);
        escrow.setBudget(jobId, 90e6, "");
        // too little approved: the escrow refuses
        _send(_batchAs(LATER_ID, _funding(jobId, 50e6)));
        assertEq(uint8(escrow.getJob(jobId).status), uint8(JobStatus.Open));
        _send(_batchAs(LATER_ID, _funding(jobId, 90e6)));
        assertEq(_left(jobId).sum, 140e6);
        vm.warp(escrow.getJob(jobId).expiredAt);
        _send(_batchAs(LATER_ID, _one(_reclaim(jobId))));
        assertEq(_laterSpent(), 50e6);
        assertEq(_left(jobId).sum, 50e6);
        _reclaimsInVain(jobId);
    }

    /// A bundle validates every operation before it runs the first, so a
    /// refund's budget is not there for a payment of the same bundle, and a
    /// payment validated first is not undone by the refund after it.
    function test_job_aRefundAndAPaymentInOneBundle() public {
        _withRefunds();
        uint256 jobId = _paidShort(USD_MAX, USD_MAX);
        uint256 left = USD_BUDGET - USD_MAX;
        while (left > 0) {
            uint256 amount = left < USD_MAX ? left : USD_MAX;
            _paidShort(amount, amount);
            left -= amount;
        }
        assertEq(_laterSpent(), USD_BUDGET, "used up");
        bytes memory create = _createCall(provider, block.timestamp + 1 hours);
        _send(_batchAs(LATER_ID, _step(create, create)));
        uint256 next = escrow.jobCounter();
        vm.prank(provider);
        escrow.setBudget(next, 10e6, "");
        vm.warp(escrow.getJob(jobId).expiredAt);
        uint256 nonce = _permissionNonce(LATER_ID);
        PackedUserOperation[] memory ops = new PackedUserOperation[](2);
        ops[0] = _signedAs(LATER_ID, nonce, _one(_reclaim(jobId)));
        ops[1] = _signedAs(LATER_ID, nonce + 1, _funding(next, 10e6));
        vm.expectRevert(
            abi.encodeWithSelector(
                IEntryPoint.FailedOpWithRevert.selector,
                1,
                "AA23 reverted",
                abi.encodeWithSelector(ValidationManager.PolicyFailed.selector, uint256(0))
            )
        );
        entryPoint.handleOps(ops, payable(makeAddr("bundler")));
        // the refund alone, and then the payment
        _send(ops[0]);
        assertEq(_laterSpent(), USD_BUDGET - USD_MAX);
        _send(ops[1]);
        assertEq(_laterSpent(), USD_BUDGET - USD_MAX + 10e6);
        // a payment and the refund of another job, in this order in one bundle
        uint256 last = _paidShort(20e6, 20e6);
        vm.warp(escrow.getJob(last).expiredAt);
        uint256 spent = _laterSpent();
        create = _createCall(provider, block.timestamp + 1 hours);
        _send(_batchAs(LATER_ID, _step(create, create)));
        next = escrow.jobCounter();
        vm.prank(provider);
        escrow.setBudget(next, 5e6, "");
        nonce = _permissionNonce(LATER_ID);
        ops[0] = _signedAs(LATER_ID, nonce, _funding(next, 5e6));
        ops[1] = _signedAs(LATER_ID, nonce + 1, _one(_reclaim(last)));
        entryPoint.handleOps(ops, payable(makeAddr("bundler")));
        assertEq(uint8(escrow.getJob(next).status), uint8(JobStatus.Funded));
        assertEq(_laterSpent(), spent + 5e6 - 20e6);
    }

    // --- whose job it is ---

    /// The escrow funds a job for its client only.
    function test_job_anotherClientsJobIsNotFunded() public {
        _withJobs();
        vm.prank(stranger);
        uint256 theirs = escrow.createJob(provider, evaluator, block.timestamp + 3 days, "theirs", address(0));
        vm.prank(provider);
        escrow.setBudget(theirs, 50e6, "");
        _sendInVain(theirs, _funding(theirs, 50e6));
        assertEq(uint8(escrow.getJob(theirs).status), uint8(JobStatus.Open));
    }

    /// The lists hold when a job is opened. One the owner's key opened, with
    /// a provider on no list, is the account's job, and the agent funds it.
    function test_job_theOwnersOwnJobIsFundedWhoeverItNames() public {
        _withJobs();
        vm.prank(acct);
        uint256 jobId = escrow.createJob(stranger, stranger, block.timestamp + 3 days, "the owner's", address(0));
        vm.prank(stranger);
        escrow.setBudget(jobId, 50e6, "");
        _send(_batch(_funding(jobId, 50e6)));
        assertEq(uint8(escrow.getJob(jobId).status), uint8(JobStatus.Funded));
        assertEq(_usdSpent(), 50e6, "and is charged like any other");
    }

    /// A mandate with a narrower list opens no job for the provider taken
    /// off it, and still funds the one opened before, until it ends.
    function test_job_aJobOfAnEarlierMandateIsFundedUntilItEnds() public {
        _withJobs();
        uint256 first = _opened(50e6);
        uint256 second = _opened(50e6);
        bytes memory config = _jobConfig(stranger);
        _install(LATER_ID, _jobParams(stranger));
        bytes memory create = _createCall(provider, block.timestamp + 3 days);
        _expectRefused(_batchAs(LATER_ID, _under(config, _step(create, create), 0)));

        _send(_batchAs(LATER_ID, _under(config, _funding(first, 50e6), 1)));
        assertEq(uint8(escrow.getJob(first).status), uint8(JobStatus.Funded));
        // at its end the escrow takes no more
        vm.warp(escrow.getJob(second).expiredAt);
        _send(_batchAs(LATER_ID, _under(config, _funding(second, 50e6), 1)));
        assertEq(uint8(escrow.getJob(second).status), uint8(JobStatus.Open));
        assertEq(usd.balanceOf(address(escrow)), 50e6);
    }

    /// The legs with the registration at `step` made under another config.
    function _under(bytes memory config, Execution[] memory legs, uint256 step)
        internal
        view
        returns (Execution[] memory)
    {
        bytes memory call = legs[step + 1].callData;
        legs[step].callData = abi.encodeCall(AgentPolicy.orderRegister, (address(jobs), config, call));
        return legs;
    }

    // --- what the agent may not do ---

    function test_job_whatTheMandateRefusesToOpen() public {
        _withJobs();
        uint256 ends = block.timestamp + 3 days;
        address none = address(0);
        bytes[6] memory calls = [
            abi.encodeCall(IJobEscrow.createJob, (stranger, evaluator, ends, "", none)),
            abi.encodeCall(IJobEscrow.createJob, (none, evaluator, ends, "", none)),
            abi.encodeCall(IJobEscrow.createJob, (provider, stranger, ends, "", none)),
            abi.encodeCall(IJobEscrow.createJob, (provider, acct, ends, "", none)),
            abi.encodeCall(IJobEscrow.createJob, (provider, evaluator, ends, "", stranger)),
            // a second past the longest life
            abi.encodeCall(IJobEscrow.createJob, (provider, evaluator, block.timestamp + JOB_LIFE + 1, "", none))
        ];
        for (uint256 i; i < calls.length; i++) {
            _expectRefused(_batch(_step(calls[i], calls[i])));
        }
        assertEq(escrow.jobCounter(), 0);
        // at the longest life it is opened
        bytes memory longest = _createCall(provider, block.timestamp + JOB_LIFE);
        _send(_batch(_step(longest, longest)));
        assertEq(escrow.jobCounter(), 1);
    }

    /// The escrow lets a client reject its own open job. That the agent may
    /// not is the decoder's rule alone.
    function test_job_theAgentRejectsNoJobThoughTheEscrowWouldLetIt() public {
        _withJobs();
        uint256 jobId = _opened(100e6);
        bytes memory reject = abi.encodeCall(IJobs.reject, (jobId, bytes32(0), ""));
        _expectRefused(_batch(_step(reject, reject)));
        assertEq(uint8(escrow.getJob(jobId).status), uint8(JobStatus.Open));
        // the escrow's own answer to the account
        vm.prank(acct);
        escrow.reject(jobId, bytes32(0), "");
        assertEq(uint8(escrow.getJob(jobId).status), uint8(JobStatus.Rejected));
    }

    /// The escrow is reached by the call registered and by nothing else.
    function test_job_theEscrowTakesNoOtherCall() public {
        _withJobs();
        uint256 jobId = _opened(100e6);
        bytes[4] memory others = [
            abi.encodeCall(IJobs.setProvider, (jobId, stranger)),
            abi.encodeCall(IJobs.setBudget, (jobId, 1, "")),
            abi.encodeCall(IJobs.submit, (jobId, bytes32(0), "")),
            abi.encodeCall(IJobs.complete, (jobId, bytes32(0), ""))
        ];
        bytes memory refund = abi.encodeCall(IJobEscrow.claimRefund, (jobId));
        for (uint256 i; i < others.length; i++) {
            // by itself, registered as itself, and in the place of a registered call
            _expectRefused(_tradeOp(_today(), address(escrow), 0, others[i]));
            _expectRefused(_batch(_step(others[i], others[i])));
            _expectRefused(_batch(_step(refund, others[i])));
        }
        // an allowed call without a registration, and one job registered and another funded
        _expectRefused(_tradeOp(_today(), address(escrow), 0, refund));
        Execution[] memory legs = _funding(jobId, 100e6);
        legs[2].callData = _fundCall(jobId + 1);
        _expectRefused(_batch(legs));
        // with native value
        legs = _funding(jobId, 100e6);
        legs[2].value = 1;
        _expectRefused(_batch(legs));
        // at another contract
        legs = _funding(jobId, 100e6);
        legs[2].target = address(counter);
        _expectRefused(_batch(legs));
        // a leg between the registration and the call
        legs = _funding(jobId, 100e6);
        (legs[0], legs[1]) = (legs[1], legs[0]);
        _expectRefused(_batch(legs));
        assertEq(_usdSpent(), 0);
    }

    /// The escrow, its decoder and the token's holder are out of the agent's
    /// reach as plain targets, under this mandate and any later one.
    function test_job_theEscrowIsNoTarget() public {
        _withJobs();
        assertTrue(policy.venuePlace(acct, address(escrow)));
        assertTrue(policy.venuePlace(acct, address(jobs)));
        (address[] memory targets, bytes4[] memory selectors) = _jobTargets();
        (targets[1], selectors[1]) = (address(escrow), IJobs.setProvider.selector);
        _refusedInstall(_paramsFor(targets, selectors, DAY, new AgentPolicy.Venue[](0)));
    }

    // --- ERC-7562 ---

    /// A registration reads no storage of the decoder, the escrow or the
    /// token: the answer comes from the decoder's code and the operation.
    function test_job_theRegistrationTouchesNoStorageButTheAccounts() public {
        _withJobs();
        uint256 jobId = _opened(100e6);
        bytes[3] memory calls = [
            _createCall(provider, block.timestamp + 3 days),
            _fundCall(jobId),
            abi.encodeCall(IJobEscrow.claimRefund, (jobId))
        ];
        for (uint256 i; i < calls.length; i++) {
            // the registration alone is refused for the call missing after it,
            // so its judge is asked by itself
            vm.record();
            vm.prank(address(policy));
            jobs.judge(acct, _jobConfig(provider), calls[i]);
            address[3] memory untouched = [address(jobs), address(escrow), address(usd)];
            for (uint256 k; k < untouched.length; k++) {
                (bytes32[] memory reads, bytes32[] memory writes) = vm.accesses(untouched[k]);
                assertEq(reads.length + writes.length, 0);
            }
        }
    }
}

/// The same tests on the code of the escrow deployed on Arc testnet, behind a
/// proxy of its own here, paid in this chain's token. Its admin and treasury
/// are ours, so the deployment itself is not read further than its code.
///
///   FORK_ARC_TESTNET_RPC_URL=<an RPC of Arc testnet> \
///   forge test --evm-version osaka --match-contract JobEscrowDeployedTest
///
/// Without the variable the tests are skipped: CI has no RPC.
contract JobEscrowDeployedTest is JobEscrowTradingTest {
    /// The implementation the proxy 0x0747EEf0706327138c69792bF28Cd525089e4583 pointed at on 2026-12-27.
    address internal constant IMPLEMENTATION = 0xA316fd02827242D537F84730F8a37D0BA5fd351a;
    bytes32 internal constant CODE_HASH = 0x7054f89cadf92af85003313db92e9b29ef670ee2c7a20b5295cdddf66ecaa4b3;

    function _newEscrow() internal override returns (address) {
        string memory rpc = vm.envOr("FORK_ARC_TESTNET_RPC_URL", string(""));
        if (bytes(rpc).length == 0) vm.skip(true);
        bytes memory code =
            vm.rpc(rpc, "eth_getCode", string.concat("[\"", vm.toString(IMPLEMENTATION), "\",\"latest\"]"));
        assertEq(keccak256(code), CODE_HASH, "not the code read on 2026-12-27");
        // the implementation holds its own address as an immutable: it runs where it was deployed
        vm.etch(IMPLEMENTATION, code);
        return address(
            new ERC1967Proxy(
                IMPLEMENTATION,
                abi.encodeWithSignature(
                    "initialize(address,address,address)", address(usd), makeAddr("treasury"), makeAddr("admin")
                )
            )
        );
    }
}
