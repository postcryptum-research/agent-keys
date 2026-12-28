// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

import {IVenueDecoder} from "./IVenueDecoder.sol";
import {IVenueRefund} from "./IVenueRefund.sol";
import {VenueCalls} from "./VenueCalls.sol";

// What the decoder reads and judges of a job escrow (ERC-8183, a draft), as
// the implementation deployed on Arc testnet has it: its `fund` names no amount
interface IJobEscrow {
    /// @dev Gets the token every job is paid in.
    /// @return The token.
    function paymentToken() external view returns (address);
    /// @dev Opens a job whose client is the caller; nothing is paid yet.
    /// @param provider Who is to do the work, and is paid for it.
    /// @param evaluator Who decides whether the work is done.
    /// @param expiredAt The time from which the job is no longer funded and its budget is refunded.
    /// @param description What is to be done.
    /// @param hook A contract the escrow calls around each step; zero for none.
    /// @return jobId The job's number.
    function createJob(
        address provider,
        address evaluator,
        uint256 expiredAt,
        string calldata description,
        address hook
    ) external returns (uint256 jobId);
    /// @dev Takes the job's budget from its client, who is the caller.
    /// @param jobId The job's number.
    /// @param optParams Handed to the job's hook.
    function fund(uint256 jobId, bytes calldata optParams) external;
    /// @dev Returns the budget of an expired job to its client.
    /// @param jobId The job's number.
    function claimRefund(uint256 jobId) external;
}

/// @title JobEscrowDecoder - a job paid through an ERC-8183 escrow, for `AgentPolicy` (issue #674)
/// @notice Judges a call, not an order: a step the account takes as the client of
///         a job, at the escrow, in the leg right after its registration.
///         Three calls pass, each with no native value and in the one
///         encoding the ABI gives it:
///         - `createJob`, with a provider and an evaluator the owner listed,
///           the evaluator neither the account nor the provider, no hook,
///           and an end at most the owner's longest life ahead;
///         - `fund`, with nothing for a hook;
///         - `claimRefund`, which returns a budget to the job's client.
///         Every other function of the escrow is refused, the client's own
///         `reject` and `setProvider` among them.
/// @dev No storage, no upgrade path, no `delegatecall`, no `selfdestruct`.
///
/// What a job can cost. The deployed `fund(uint256,bytes)` names no amount:
/// it takes the budget the provider set last, and in validation the job may
/// not be read (ERC-7562). So `judge` answers `VenueCalls.AS_APPROVED`: what
/// bounds it is the account's allowance to the escrow, and the agent gives
/// that in the same operation. `approve(escrow, amount)`, which `AgentPolicy`
/// charges like a transfer, then the registration, `fund`, and
/// `approve(escrow, 0)`, without which `AgentPolicy` refuses the operation.
/// It refuses a `fund` without such an approval too, so no job is funded from
/// an allowance the owner left, which nothing would have charged.
///
/// What each rule rests on in the escrow (`AgenticCommerce`, the verified
/// source of 0xA316fd02827242D537F84730F8a37D0BA5fd351a on Arc testnet):
/// - Only a job's client funds it, so the account funds jobs of its own.
/// - `setProvider` reverts where a provider is named, and the evaluator is
///   fixed at creation: the pair judged at `createJob` is the job's pair.
/// - Only the evaluator completes a job. Its rejection, and the end of the
///   job, return the whole budget to the client.
/// - An open job is rejected by its CLIENT, so the escrow would let the
///   account do it: that refusal is this decoder's alone.
///
/// What the rules do not hold. At `fund` the job's provider and evaluator are
/// those of its creation: a job the owner's key made, or the agent under an
/// earlier mandate with other lists, is funded like any other until it
/// expires. The evaluator's word pays the provider: the owner lists whom to
/// trust with it. A job's description is the agent's own text, so a listed
/// provider can be paid for nothing much, as a listed payee can. A revoke does
/// not reach what is already in escrow. The escrow is a proxy, and its admin can change its
/// code, and with it the token it pays in: `token` is what the escrow answered when this decoder
/// was made, and a new code need not keep it. What is in escrow then is at stake, and the budget
/// has counted it.
contract JobEscrowDecoder is IVenueDecoder, IVenueRefund {
    /// Semantic version of this contract (house rule 9).
    string public constant VERSION = "0.1.0";

    /// The owner's configuration for the venue, ABI-encoded, hash-pinned in the mandate.
    struct Config {
        /// A job ends at most this many seconds after the operation that opens it.
        uint32 maxLife;
        /// Who may be given work and be paid for it; at most `MAX_LISTED`.
        address[] providers;
        /// Who may decide that the work is done; at most `MAX_LISTED`.
        address[] evaluators;
    }

    /// The most addresses either list may hold: the decoder reads them inside a gas bound.
    uint256 public constant MAX_LISTED = 16;
    /// The escrow opens a job only if it ends later than this many seconds from now.
    uint256 public constant SHORTEST_LIFE = 5 minutes;

    /// @dev There is no code at the escrow's address, or at its token's.
    error NotAnEscrow();
    /// @dev The call is shorter than a selector.
    error NotACall();
    /// @dev The call is of a function the agent has no use for as a job's client.
    /// @param selector The call's selector.
    error FunctionRefused(bytes4 selector);
    /// @dev The call is not in the encoding the ABI gives it, or `fund` carries something for a hook.
    error NotTheCall();
    /// @dev The provider is zero or not on the owner's list.
    /// @param provider The provider named.
    error ProviderNotListed(address provider);
    /// @dev The evaluator is zero or not on the owner's list.
    /// @param evaluator The evaluator named.
    error EvaluatorNotListed(address evaluator);
    /// @dev The evaluator is the job's client or its provider: it would judge its own job.
    /// @param evaluator The evaluator named.
    error EvaluatorIsAParty(address evaluator);
    /// @dev The job names a hook: code the mandate did not pin.
    /// @param hook The hook named.
    error HookNamed(address hook);
    /// @dev The job's end is past what a time can be here.
    /// @param expiredAt The end named.
    error NeverEnds(uint256 expiredAt);
    /// @dev The escrow is paid in another token than when this decoder was created.
    /// @param now_ The token it names now.
    error AnotherToken(address now_);
    /// @dev The config breaks a rule of `checkConfig`.
    error InvalidConfig();

    /// The escrow: the venue's own contract, the one the judged calls are made at.
    address public immutable override venue;
    /// The escrow again: it takes a job's budget from the client itself.
    address public immutable override spender;
    /// The token jobs are paid in, as the escrow named it when this decoder was created.
    address public immutable token;

    /// @dev Decoder constructor.
    /// @param escrow The job escrow on this chain.
    constructor(address escrow) {
        if (escrow.code.length == 0) revert NotAnEscrow();
        address paidIn = IJobEscrow(escrow).paymentToken();
        if (paidIn.code.length == 0) revert NotAnEscrow();
        venue = escrow;
        spender = escrow;
        token = paidIn;
    }

    /// @inheritdoc IVenueDecoder
    /// @dev `order` is the call's calldata. Applies the rules listed for the
    /// contract. `validTo` is zero: that is how a decoder says it judged a
    /// call the account makes now (`VenueCalls`); `digest` is that call's
    /// hash, with no value. `mostSold` is zero for `createJob` and
    /// `claimRefund`, which take nothing. `fund` takes what the operation
    /// approved before it (`VenueCalls.AS_APPROVED`, with its mark in
    /// `notBefore`), and names the token, so `AgentPolicy` asks for one with a
    /// limit and without a payee list. `createJob`'s `notBefore` holds the job
    /// to the owner's longest life without reading the clock.
    function judge(address account, bytes calldata config, bytes calldata order)
        external
        view
        override
        returns (address sellToken, uint256 mostSold, uint48 notBefore, uint48 validTo, bytes32 digest)
    {
        Config memory c = abi.decode(config, (Config));
        if (order.length < 4) revert NotACall();
        bytes4 selector = bytes4(order[0:4]);
        if (selector == IJobEscrow.createJob.selector) {
            notBefore = _opened(account, c, order);
        } else if (selector == IJobEscrow.fund.selector) {
            _exactly(order, abi.encodeCall(IJobEscrow.fund, (abi.decode(order[4:], (uint256)), "")));
            sellToken = token;
            (mostSold, notBefore) = (VenueCalls.AS_APPROVED, VenueCalls.AS_APPROVED_MARK);
        } else if (selector == IJobEscrow.claimRefund.selector) {
            _exactly(order, abi.encodeCall(IJobEscrow.claimRefund, (abi.decode(order[4:], (uint256)))));
        } else {
            revert FunctionRefused(selector);
        }
        validTo = 0;
        digest = VenueCalls.digest(0, order);
    }

    /// @inheritdoc IVenueDecoder
    /// @dev A call is made in the operation that registers it or not at all,
    /// and the escrow's own records are not asked: what comes back is measured
    /// (`refund`). Always false.
    function untouched(address, bytes calldata) external pure override returns (bool) {
        return false;
    }

    /// @inheritdoc IVenueRefund
    /// @dev `order` is a `fund` as `judge` passes it. The escrow pays a job's
    /// refund to its client whoever calls `claimRefund`.
    function refund(bytes calldata order)
        external
        view
        override
        returns (address paidIn, bytes32 name, bytes memory call)
    {
        if (order.length < 4) revert NotACall();
        if (bytes4(order[0:4]) != IJobEscrow.fund.selector) revert FunctionRefused(bytes4(order[0:4]));
        uint256 jobId = abi.decode(order[4:], (uint256));
        _exactly(order, abi.encodeCall(IJobEscrow.fund, (jobId, "")));
        return (token, VenueCalls.digest(0, order), abi.encodeCall(IJobEscrow.claimRefund, (jobId)));
    }

    /// @notice Whether `config` is a configuration the owner's tools can be
    /// shown: one to `MAX_LISTED` providers and as many evaluators, none zero
    /// and none twice in its list, a longest life in which the escrow lets a
    /// job be opened at all, and an escrow still paid in this decoder's token.
    /// @dev `judge` does not rely on this check having been asked. The token
    /// is asked for here because `judge` may not ask it: it runs inside
    /// validation, where another contract's storage may not be read. An
    /// escrow that changed its token takes nothing more for it: the agent's
    /// allowance is charged to the token it is of.
    /// @param config `abi.encode(Config)`.
    /// @return True if the config passes; otherwise the call reverts, so it never returns false.
    function checkConfig(bytes calldata config) external view returns (bool) {
        Config memory c = abi.decode(config, (Config));
        if (c.maxLife <= SHORTEST_LIFE) revert InvalidConfig();
        _checkList(c.providers);
        _checkList(c.evaluators);
        address paidIn = IJobEscrow(venue).paymentToken();
        if (paidIn != token) revert AnotherToken(paidIn);
        return true;
    }

    /// @dev Holds a `createJob` to the owner's config.
    /// @param account The account: the job's client.
    /// @param c The owner's config.
    /// @param order The call's calldata.
    /// @return The earliest time the job may be opened: its end less the longest life.
    function _opened(address account, Config memory c, bytes calldata order) internal pure returns (uint48) {
        (address provider, address evaluator, uint256 expiredAt, string memory description, address hook) =
            abi.decode(order[4:], (address, address, uint256, string, address));
        // the words judged are the words sent: no second reading of an offset, a length or a padding
        _exactly(order, abi.encodeCall(IJobEscrow.createJob, (provider, evaluator, expiredAt, description, hook)));
        if (hook != address(0)) revert HookNamed(hook);
        if (!_listed(c.providers, provider)) revert ProviderNotListed(provider);
        if (!_listed(c.evaluators, evaluator)) revert EvaluatorNotListed(evaluator);
        if (evaluator == account || evaluator == provider) revert EvaluatorIsAParty(evaluator);
        if (expiredAt > type(uint48).max) revert NeverEnds(expiredAt);
        return expiredAt > c.maxLife ? uint48(expiredAt - c.maxLife) : 0;
    }

    /// @dev Requires the call to be `call`, byte for byte.
    /// @param order The call's calldata.
    /// @param call The same arguments as the ABI encodes them.
    function _exactly(bytes calldata order, bytes memory call) internal pure {
        if (keccak256(order) != keccak256(call)) revert NotTheCall();
    }

    /// @dev Whether a list the owner wrote holds an address; zero is on none.
    /// @param list The list, at most `MAX_LISTED` long.
    /// @param who The address.
    /// @return True if it is on the list.
    function _listed(address[] memory list, address who) internal pure returns (bool) {
        if (list.length > MAX_LISTED) revert InvalidConfig();
        if (who == address(0)) return false;
        for (uint256 i; i < list.length; i++) {
            if (list[i] == who) return true;
        }
        return false;
    }

    /// @dev Requires a list an owner can be shown: not empty, within `MAX_LISTED`, no zero, none twice.
    /// @param list The list.
    function _checkList(address[] memory list) internal pure {
        if (list.length == 0 || list.length > MAX_LISTED) revert InvalidConfig();
        for (uint256 i; i < list.length; i++) {
            if (list[i] == address(0)) revert InvalidConfig();
            for (uint256 j; j < i; j++) {
                if (list[j] == list[i]) revert InvalidConfig();
            }
        }
    }
}
