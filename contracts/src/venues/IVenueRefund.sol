// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

/// @title IVenueRefund - what a venue's decoder adds where the venue can give a payment back
/// @notice Implemented beside `IVenueDecoder` by the decoder of a venue whose
/// refund anyone may ask for (issue #674). `AgentPolicy.venueReclaim` asks it
/// which call that is, makes the call itself, and returns to the budget what
/// the account received in it.
interface IVenueRefund {
    /// @notice The call that takes back what `order` paid. Reverts for an
    /// order nothing can come back from. Asked outside validation.
    /// @param order What was registered, in the decoder's encoding, as `IVenueDecoder.judge` took it.
    /// @return token The token it was paid in.
    /// @return name What the payment was recorded under: the `digest` that `judge` answered.
    /// @return call The calldata of the refund, for `IVenueDecoder.venue`, with no native value.
    function refund(bytes calldata order) external view returns (address token, bytes32 name, bytes memory call);
}
