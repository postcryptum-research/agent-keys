//! On-chain interfaces the CLI talks to — only what it actually calls.
//! Kernel v3.3 user-defined value types are spelled out as their underlying
//! ABI types (`ValidationId` → `bytes21`, `ExecMode` → `bytes32`).

use alloy::sol;

sol! {
    #[sol(rpc)]
    interface IEntryPoint {
        struct PackedUserOperation {
            address sender;
            uint256 nonce;
            bytes initCode;
            bytes callData;
            bytes32 accountGasLimits;
            uint256 preVerificationGas;
            bytes32 gasFees;
            bytes paymasterAndData;
            bytes signature;
        }

        error FailedOp(uint256 opIndex, string reason);
        error FailedOpWithRevert(uint256 opIndex, string reason, bytes inner);

        event UserOperationEvent(
            bytes32 indexed userOpHash,
            address indexed sender,
            address indexed paymaster,
            uint256 nonce,
            bool success,
            uint256 actualGasCost,
            uint256 actualGasUsed
        );
        /// Emitted once in a `handleOps`, after the last validation and before the first execution.
        event BeforeExecution();
        event UserOperationRevertReason(
            bytes32 indexed userOpHash, address indexed sender, uint256 nonce, bytes revertReason
        );

        function getNonce(address sender, uint192 key) external view returns (uint256 nonce);
        function getUserOpHash(PackedUserOperation calldata userOp) external view returns (bytes32);
        function handleOps(PackedUserOperation[] calldata ops, address beneficiary) external;
        /// One group of `handleAggregatedOps`: an aggregator's operations.
        /// EntryPoint v0.7 takes operations without an aggregator in a group
        /// of the aggregator `address(0)` (#492).
        struct UserOpsPerAggregator {
            PackedUserOperation[] userOps;
            address aggregator;
            bytes signature;
        }
        function handleAggregatedOps(UserOpsPerAggregator[] calldata opsPerAggregator, address beneficiary) external;
        function balanceOf(address account) external view returns (uint256);
    }

    #[sol(rpc)]
    interface IERC20Allowance {
        function allowance(address owner, address spender) external view returns (uint256);
    }

    /// A paymaster that takes a token from the account for its gas (Circle
    /// Paymaster): the token, and the gas its `postOp` charges on top.
    #[sol(rpc)]
    interface ITokenPaymaster {
        function token() external view returns (address);
        function additionalGasCharge() external view returns (uint256);
    }

    #[sol(rpc)]
    interface IKernelFactory {
        function createAccount(bytes calldata data, bytes32 salt) external payable returns (address);
        function getAddress(bytes calldata data, bytes32 salt) external view returns (address);
    }

    /// ZeroDev's `FactoryStaker` (issue #102).
    #[sol(rpc)]
    interface IFactoryStaker {
        function approved(address factory) external view returns (bool);
        function deployWithFactory(address factory, bytes calldata createData, bytes32 salt) external payable returns (address);
    }

    #[sol(rpc)]
    interface IEntryPointStake {
        function getDepositInfo(address account) external view returns (uint256 deposit, bool staked, uint112 stake, uint32 unstakeDelaySec, uint48 withdrawTime);
    }

    #[sol(rpc)]
    interface IKernel {
        struct ValidationConfig {
            uint32 nonce;
            address hook;
        }

        struct Execution {
            address target;
            uint256 value;
            bytes callData;
        }

        function uninstallValidation(bytes21 vId, bytes calldata deinitData, bytes calldata hookDeinitData)
            external
            payable;
        function currentNonce() external view returns (uint32);
        function validationConfig(bytes21 vId) external view returns (ValidationConfig memory);

        function initialize(
            bytes21 rootValidator,
            address hook,
            bytes calldata validatorData,
            bytes calldata hookData,
            bytes[] calldata initConfig
        ) external;
        function installValidations(
            bytes21[] calldata vIds,
            ValidationConfig[] calldata configs,
            bytes[] calldata validationData,
            bytes[] calldata hookData
        ) external payable;
        function grantAccess(bytes21 vId, bytes4 selector, bool allow) external payable;
        function isAllowedSelector(bytes21 vId, bytes4 selector) external view returns (bool);
        function changeRootValidator(bytes21 rootValidator, address hook, bytes calldata validatorData, bytes calldata hookData)
            external
            payable;
        function rootValidator() external view returns (bytes21);
        function validNonceFrom() external view returns (uint32);

        struct PermissionConfig {
            bytes2 permissionFlag;
            address signer;
            bytes22[] policyData;
        }
        function permissionConfig(bytes4 pId) external view returns (PermissionConfig memory);
        function execute(bytes32 execMode, bytes calldata executionCalldata) external payable;
    }

    /// Read side of the agent modules, for `permission show`.
    #[sol(rpc)]
    interface IAgentPolicyView {
        function isAllowed(address account, bytes32 id, address target, bytes4 selector) external view returns (bool);
        function tokenLimit(address account, bytes32 id, address token)
            external
            view
            returns (uint128 maxPerOp, uint128 budget, uint128 spent, bool set);
        /// Since payee lists (issue #66); an earlier AgentPolicy reverts.
        function payeeAllowed(address account, bytes32 id, address token, address payee) external view returns (bool);
    }

    /// A venue's decoder (`CowSwapDecoder`, `OneInchLimitOrderDecoder`,
    /// `SwapRouter02Decoder`). `domainSeparator` is of the two that judge
    /// orders, `swapCall` of the one that judges a swap.
    #[sol(rpc)]
    interface IVenueDecoder {
        function venue() external view returns (address);
        function spender() external view returns (address);
        function domainSeparator() external view returns (bytes32);
        function untouched(address account, bytes calldata order) external view returns (bool);
        function checkConfig(bytes calldata config) external view returns (bool);
        function swapCall(address account, bytes calldata order) external view returns (bytes memory);
        function judge(address account, bytes calldata config, bytes calldata order)
            external
            view
            returns (address sellToken, uint256 mostSold, uint48 notBefore, uint48 validTo, bytes32 digest);
    }

    /// AgentPolicy's trading side (issue #80).
    #[sol(rpc)]
    interface IAgentPolicyTrading {
        function period(address account, bytes32 id) external view returns (uint32 seconds_, uint48 seen);
        function venue(address account, bytes32 id, address decoder) external view returns (bytes32 codeHash, bytes32 configHash);
        function venuePlace(address account, address place) external view returns (bool);
        function orderRegister(address decoder, bytes calldata config, bytes calldata order) external;
        event OrderRegistered(address indexed account, address indexed decoder, bytes order);
    }

    /// AgentPolicy's limits per id of an ERC-6909 contract (issue #186): the
    /// key an id's limit is read under through `tokenLimit`. An AgentPolicy
    /// without them reverts.
    #[sol(rpc)]
    interface IAgentPolicyIds {
        function idAsset(address token, uint256 id) external pure returns (address);
    }

    #[sol(rpc)]
    interface IErc20Allowance {
        function allowance(address owner, address spender) external view returns (uint256);
        function balanceOf(address owner) external view returns (uint256);
    }

    /// A job escrow of ERC-8183 (a draft), as the implementation deployed on
    /// Arc testnet has it: `fund` names no amount, and takes the budget the
    /// job's provider set last (#674).
    #[sol(rpc)]
    interface IJobEscrow {
        struct Job {
            uint256 id;
            address client;
            address provider;
            address evaluator;
            string description;
            uint256 budget;
            uint256 expiredAt;
            uint8 status;
            address hook;
        }
        function createJob(address provider, address evaluator, uint256 expiredAt, string calldata description, address hook) external returns (uint256 jobId);
        function fund(uint256 jobId, bytes calldata optParams) external;
        function claimRefund(uint256 jobId) external;
        function getJob(uint256 jobId) external view returns (Job memory);
        event JobCreated(uint256 indexed jobId, address indexed client, address indexed provider, address evaluator, uint256 expiredAt, address hook);
        event JobFunded(uint256 indexed jobId, address indexed client, uint256 amount);
        event Refunded(uint256 indexed jobId, address indexed client, uint256 amount);
    }

    /// What `JobEscrowDecoder` adds to a decoder: the token its escrow is
    /// paid in, and what the policy asks a refund with.
    #[sol(rpc)]
    interface IJobEscrowDecoder {
        function token() external view returns (address);
        function refund(bytes calldata order) external view returns (address token, bytes32 name, bytes memory call);
    }

    /// The escrow of x402's payment channels, `x402BatchSettlement` (#673).
    #[sol(rpc)]
    interface IX402Escrow {
        #[derive(Debug, PartialEq, Eq)]
        struct ChannelConfig {
            address payer;
            address payerAuthorizer;
            address receiver;
            address receiverAuthorizer;
            address token;
            uint40 withdrawDelay;
            bytes32 salt;
        }
        function channels(bytes32 channelId) external view returns (uint128 balance, uint128 totalClaimed);
        function pendingWithdrawals(bytes32 channelId) external view returns (uint128 amount, uint40 initiatedAt);
        function initiateWithdraw(ChannelConfig calldata config, uint128 amount) external;
        function finalizeWithdraw(ChannelConfig calldata config) external;
        event ChannelCreated(bytes32 indexed channelId, ChannelConfig config);
        event WithdrawInitiated(bytes32 indexed channelId, uint128 amount, uint40 finalizeAfter);
        event WithdrawFinalized(bytes32 indexed channelId, address indexed sender, uint128 amount);
    }

    /// What `X402ChannelDecoder` adds to a decoder: its token, and a deposit
    /// as the policy registers it.
    #[sol(rpc)]
    interface IX402ChannelDecoder {
        struct Deposit { IX402Escrow.ChannelConfig channel; uint128 amount; uint48 validBefore; uint256 salt; }
        function token() external view returns (address);
    }

    /// The validator that answers for the agent's vouchers (#673).
    #[sol(rpc)]
    interface IVoucherValidator {
        function POLICY() external view returns (address);
        function SIGNER() external view returns (address);
        function isInitialized(address account) external view returns (bool);
    }

    /// AgentPolicy's side of a refund (#674): what a mandate paid at a venue
    /// and has not got back, and the call that asks the venue for it.
    #[sol(rpc)]
    interface IAgentPolicyRefunds {
        struct Paid { uint128 sum; uint128 part; uint48 chargedIn; }
        function venuePaid(address account, bytes32 id, address place, address token, bytes32 name) external view returns (Paid memory);
        function venueReclaim(bytes32 id, address decoder, bytes calldata order) external;
        event VenueReclaimed(
            address indexed account, bytes32 indexed id, address indexed decoder, bytes32 name, address token, uint256 value
        );
    }

    /// Circle's Gateway wallet on the source chain: what `gateway` reads and the deposit it makes.
    #[sol(rpc)]
    interface IGatewayWallet {
        function domain() external view returns (uint32);
        function withdrawalDelay() external view returns (uint256);
        function availableBalance(address token, address depositor) external view returns (uint256);
        function isTransferSpecHashUsed(bytes32 transferSpecHash) external view returns (bool);
        function deposit(address token, uint256 value) external;
    }

    /// Circle's Gateway minter on the destination chain.
    #[sol(rpc)]
    interface IGatewayMinter {
        function domain() external view returns (uint32);
        function isTransferSpecHashUsed(bytes32 transferSpecHash) external view returns (bool);
        function gatewayMint(bytes attestationPayload, bytes signature) external;
    }

    #[sol(rpc)]
    interface IErc20Symbol {
        function symbol() external view returns (string);
    }

    /// The two texts an EIP-3009 token's signing domain is made of.
    #[sol(rpc)]
    interface ITokenName {
        function name() external view returns (string);
        function version() external view returns (string);
    }

    /// The EIP-3009 side of a token (USDC FiatToken v2.2).
    #[sol(rpc)]
    interface IEip3009Token {
        function DOMAIN_SEPARATOR() external view returns (bytes32);
        function authorizationState(address authorizer, bytes32 nonce) external view returns (bool);
        function balanceOf(address account) external view returns (uint256);
    }

    /// AgentPolicy's guardian (#251, decision 2): named by the owner for a
    /// mandate, it may pause one of the mandate's modules. An AgentPolicy
    /// from before the division reverts.
    #[sol(rpc)]
    interface IAgentPolicyGuardian {
        function setGuardian(bytes32 id, address guardian) external;
        function pause(address account, bytes32 id, address module, bool paused) external;
        function guardian(address account, bytes32 id) external view returns (address);
        function paused(address account, bytes32 id, address module) external view returns (bool);
        function pauseFlags(address account, bytes32 id, address module) external view returns (bool byOwner, bool byGuardian);
        function nativeFace(address account, bytes32 id) external view returns (address token, uint8 decimals);
        error NotTheGuardian();
        error NotAModule();
        error NotInitialized(address smartAccount);
    }

    /// What a successor's install asks of an ended installation (#287), and
    /// what a rotation reads to name it. An AgentPolicy from before #287 has
    /// no `spentBefore`, and so cannot be a predecessor.
    #[sol(rpc)]
    interface IAgentPolicyCarry {
        function configs(address account, bytes32 id)
            external
            view
            returns (uint48 validUntil, uint32 epoch, uint128 maxValuePerOp, uint128 budget, uint128 spent, uint48 validAfter);
        function spentBefore(address account, bytes32 id, uint32 epoch)
            external
            view
            returns (uint32 seconds_, uint128 spent, uint48 seen, address face, uint8 shift);
        /// What a token spent under an ended installation, and the window
        /// that count is of, plus one (0 without a period, or before the
        /// first charge): what a successor's count of the token starts from.
        function tokenSpentBefore(address account, bytes32 id, uint32 epoch, address token)
            external
            view
            returns (uint128 spent, uint48 seen);
        error NotEnded();
    }

    /// AgentPolicy's totals over a mandate's life (#470): each `(total,
    /// what was charged to it)`, both 0 without one. An AgentPolicy from
    /// before them reverts.
    #[sol(rpc)]
    interface IAgentPolicyTotals {
        function total(address account, bytes32 id) external view returns (uint128 limit, uint128 spent);
        function tokenTotal(address account, bytes32 id, address token) external view returns (uint128 limit, uint128 spent);
        function idTotal(address account, bytes32 id, address token, uint256 tokenId)
            external
            view
            returns (uint128 limit, uint128 spent);
    }

    /// The gas terms of a mandate (#514): the most an operation may offer per
    /// gas. A policy from before them reverts.
    #[sol(rpc)]
    interface IAgentPolicyGas {
        function maxFeePerGas(address account, bytes32 id) external view returns (uint64);
        struct PaymasterPin { address token; uint88 price; bool named; }
        function paymaster(address account, bytes32 id, address paymaster) external view returns (PaymasterPin memory);
    }

    /// AgentPolicy's x402 entry points.
    interface IAgentPolicyX402 {
        function x402Authorize(
            address token,
            address from,
            address to,
            uint256 value,
            uint256 validAfter,
            uint256 validBefore,
            bytes32 nonce
        ) external;
        function x402Reclaim(
            bytes32 id,
            address token,
            address to,
            uint256 value,
            uint256 validAfter,
            uint256 validBefore,
            bytes32 nonce
        ) external;
    }

    /// AgentPolicy's one event at an install. It carries the window and the
    /// native limits; the entries are in the install's calldata only (#405).
    interface IAgentPolicyEvents {
        event AgentPolicySet(
            address indexed account, bytes32 indexed id, uint48 validUntil, uint128 maxValuePerOp, uint128 budget
        );
    }

    interface X402Events {
        event X402Authorized(
            address indexed account,
            address indexed token,
            address indexed to,
            uint256 value,
            uint256 validAfter,
            uint256 validBefore,
            bytes32 nonce
        );
        event X402Reclaimed(address indexed account, bytes32 indexed id, bytes32 digest, uint256 value);
    }

    /// What an EIP-3009 token emits when it marks a nonce (USDC FiatToken
    /// v2.2): used by a transfer, or cancelled by its authorizer. Both leave
    /// `authorizationState` true.
    interface Eip3009Events {
        event AuthorizationUsed(address indexed authorizer, bytes32 indexed nonce);
        event AuthorizationCanceled(address indexed authorizer, bytes32 indexed nonce);
    }

    #[sol(rpc)]
    interface IErc1271 {
        function isValidSignature(bytes32 hash, bytes calldata signature) external view returns (bytes4);
    }

    /// ERC-8004's identity registry as deployed (`IdentityRegistryUpgradeable`
    /// 2.0.0, read from its verified source on Base Sepolia, #672): an ERC-721
    /// token for each agent, the URI of its registration file, and the
    /// `agentWallet` its payments go to. `register` makes its caller the
    /// token's owner and the wallet. `setAgentWallet` takes the new wallet's
    /// signature of `AgentWalletSet(uint256 agentId,address newWallet,address
    /// owner,uint256 deadline)` in the registry's EIP-712 domain, at most five
    /// minutes ahead, from the token's owner or one it approved.
    #[sol(rpc)]
    interface IIdentityRegistry {
        function register() external returns (uint256 agentId);
        function register(string calldata agentURI) external returns (uint256 agentId);
        function setAgentURI(uint256 agentId, string calldata newURI) external;
        function setAgentWallet(uint256 agentId, address newWallet, uint256 deadline, bytes calldata signature) external;
        function getAgentWallet(uint256 agentId) external view returns (address);
        function ownerOf(uint256 tokenId) external view returns (address);
        function tokenURI(uint256 tokenId) external view returns (string memory);
        function eip712Domain() external view returns (bytes1 fields, string memory name, string memory version, uint256 chainId, address verifyingContract, bytes32 salt, uint256[] memory extensions);
        event Registered(uint256 indexed agentId, string agentURI, address indexed owner);
    }

    /// ERC-8004's reputation registry (`ReputationRegistryUpgradeable`): what
    /// an address says of an agent of the identity registry it names.
    #[sol(rpc)]
    interface IReputationRegistry {
        function getIdentityRegistry() external view returns (address);
        function readFeedback(uint256 agentId, address clientAddress, uint64 feedbackIndex) external view returns (int128 value, uint8 valueDecimals, string memory tag1, string memory tag2, bool isRevoked);
    }

    /// The same registry's `giveFeedback`, as a type alone. It refuses the
    /// agent's owner and those the owner approved. It stores the value, its
    /// decimals and the two tags; the endpoint, the feedback file's URI and
    /// the file's hash are in its event alone (`identity::NEW_FEEDBACK`).
    interface IReputationFeedback {
        function giveFeedback(uint256 agentId, int128 value, uint8 valueDecimals, string calldata tag1, string calldata tag2, string calldata endpoint, string calldata feedbackURI, bytes32 feedbackHash) external;
    }

    // P256Validator, and P256RecoveryValidator which inherits it: the key the
    // account's root (or recovery) path verifies against.
    #[sol(rpc)]
    interface IP256ValidatorView {
        function publicKeys(address account) external view returns (bytes32 x, bytes32 y);
    }

    /// `TimelockedP256RecoveryValidator` (#557): the recovery key behind a delay.
    /// It answers `publicKeys` as `P256Validator` does.
    #[sol(rpc)]
    interface ITimelockedRecovery {
        function start(address account, bytes calldata signature) external;
        function starts(address account) external view returns (uint256);
        function recovery(address account) external view returns (uint48 delay, uint48 readyAt, uint48 expiresAt);
        function MIN_DELAY() external view returns (uint48);
    }

    #[sol(rpc)]
    interface IP256SignerView {
        function publicKeys(bytes32 id, address account) external view returns (bytes32 x, bytes32 y);
    }

    #[sol(rpc)]
    interface IDemoCounter {
        function increment() external;
        function count() external view returns (uint256);
    }

    /// Reverts unless `safe.nonce() == expected`.
    interface ISafeNonceAssert {
        function check(address safe, uint256 expected) external view;
    }

    #[sol(rpc)]
    interface IWhitelistPaymaster {
        /// Gas budget and per-operation cap, in wei; a zero budget delists.
        function setSponsored(address account, uint128 budget, uint128 maxPerOp) external;
        function sponsored(address account) external view returns (bool);
        function sponsorships(address account) external view returns (uint128 remaining, uint128 maxPerOp);
        function deposit() external payable;
        function getDeposit() external view returns (uint256);
        /// Public bundlers only relay operations whose paymaster is staked
        /// in the EntryPoint (ERC-7562 reputation rules).
        function addStake(uint32 unstakeDelaySec) external payable;
    }
    /// A shape judge the mandate pins (`IShapeJudge`, #251): it reads the
    /// calls inside a Safe transaction or a batch, as the policy judges them.
    /// `permission review` asks it which calls the agent made through a Safe.
    #[sol(rpc)]
    interface IShapeJudge {
        struct Inner {
            address to;
            uint256 value;
            uint256 start;
            uint256 end;
            bool delegate;
        }
        function shapes() external view returns (bytes4[] memory selectors, uint8[] memory roles);
        function read(bytes4 selector, bytes calldata data) external view returns (bool ok, Inner[] memory calls);
    }
}

// The hybrid experiment's views, in its build alone.
#[cfg(feature = "hybrid-experimental")]
sol! {
    /// The hybrid experiment's validators: an account's P-256 key and the hash of its second key.
    #[sol(rpc)]
    interface IHybridValidatorView {
        function keys(address account) external view returns (bytes32 x, bytes32 y, bytes32 second);
    }

    /// The hybrid experiment's signer: a P-256 key and the hash of a second key.
    #[sol(rpc)]
    interface IHybridSignerView {
        function keys(bytes32 id, address account) external view returns (bytes32 x, bytes32 y, bytes32 second);
    }

    /// Kernel v3.3's events of an account's validators and grants, none of
    /// their fields indexed: `IERC7579Account.ModuleInstalled` (a validator is
    /// module type 1) and `ValidationManager.SelectorSet` (`vId` is Kernel's
    /// `ValidationId`, a `bytes21`). `owner hybrid` reads them (#378).
    interface IKernelEvents {
        event ModuleInstalled(uint256 moduleTypeId, address module);
        event SelectorSet(bytes4 selector, bytes21 vId, bool allowed);
    }

    /// Kernel v3.3's executors (module type 2) and fallback handlers (type
    /// 3): the call that installs a module, whose `initData` starts with a
    /// fallback's selector, and the views of what is installed now (a
    /// fallback is routed by a selector, `selectorConfig`). `owner hybrid`
    /// refuses an account with either (#381).
    #[sol(rpc)]
    interface IKernelModules {
        struct SelectorConfig {
            address hook;
            address target;
            bytes1 callType;
        }
        function installModule(uint256 moduleType, address module, bytes calldata initData) external payable;
        function isModuleInstalled(uint256 moduleType, address module, bytes calldata additionalContext) external view returns (bool);
        function selectorConfig(bytes4 selector) external view returns (SelectorConfig memory);
    }
}
