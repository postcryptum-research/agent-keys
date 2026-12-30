// SPDX-License-Identifier: MIT
pragma solidity ^0.8.38;

/// @title IVenueChannel - what a venue's decoder adds where deposits are paid out by vouchers
/// @notice Implemented beside `IVenueDecoder` by the decoder of a venue that
/// holds the account's deposits in a channel and pays a seller out of them on
/// the account's vouchers (issue #673). A deposit is an order like any other:
/// `judge` judges it, and `AgentPolicy` charges and records it. A voucher is
/// signed off chain, says how much of the channel the seller may have taken in
/// all, and is shown to the account when the seller claims. `VoucherValidator`
/// answers then, and asks this what the voucher is and which deposits it rests on.
interface IVenueChannel {
    /// @notice The hash the venue asks the account to vouch for when up to
    /// `amount` is claimed from `channel`, and the digests of deposits into it.
    /// Reverts for deposits not in its one encoding. Asked outside validation.
    /// @param account The account: the channel's payer.
    /// @param channel The channel's name at the venue.
    /// @param amount The most the seller may have claimed from the channel, all claims together.
    /// @param deposits Deposits into the channel, in the decoder's own short encoding.
    /// @return token The token the channel holds.
    /// @return digest The voucher's hash, bound to the venue and the chain.
    /// @return paid The digest `judge` answered for each of the deposits, in their order.
    function voucher(address account, bytes32 channel, uint256 amount, bytes calldata deposits)
        external
        view
        returns (address token, bytes32 digest, bytes32[] memory paid);
}
