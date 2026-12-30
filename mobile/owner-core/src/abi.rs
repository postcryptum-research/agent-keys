// SPDX-License-Identifier: Apache-2.0
// Moved from signer/crates/agent-signer (Apache-2.0); the licence of the rest
// of this crate is not decided yet — see README.md.
//! Kernel v3.3 call types used by the encoders in `kernel.rs`. Only the
//! calls, no RPC bindings: the CLI keeps its own `#[sol(rpc)]` interfaces in
//! `agent-signer/src/abi.rs` for talking to the chain; the phone never does.
//! Kernel's user-defined value types are spelled out as their underlying ABI
//! types (`ValidationId` → `bytes21`, `ExecMode` → `bytes32`).

use alloy_sol_types::sol;

sol! {
    interface IKernelFactory {
        function createAccount(bytes calldata data, bytes32 salt) external payable returns (address);
    }

    /// ZeroDev's `FactoryStaker`: holds a stake at the EntryPoint and
    /// creates accounts through the Kernel factories its owner approved.
    interface IFactoryStaker {
        function deployWithFactory(address factory, bytes calldata createData, bytes32 salt) external payable returns (address);
    }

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
            external payable;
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
        function changeRootValidator(bytes21 rootValidator, address hook, bytes calldata validatorData, bytes calldata hookData)
            external payable;
        function execute(bytes32 execMode, bytes calldata executionCalldata) external payable;
    }

    /// The escrow of x402's payment channels: the payer's two calls that bring back what no seller
    /// claimed. The owner makes them where the mandate is gone (docs/X402_CHANNELS.md).
    interface IX402Escrow {
        struct ChannelConfig {
            address payer;
            address payerAuthorizer;
            address receiver;
            address receiverAuthorizer;
            address token;
            uint40 withdrawDelay;
            bytes32 salt;
        }
        function initiateWithdraw(ChannelConfig calldata config, uint128 amount) external;
        function finalizeWithdraw(ChannelConfig calldata config) external;
    }
}
