//! What the build knows (docs/MOBILE_OWNER_DESIGN.md §6.7): the project's
//! canonical deployments and a small reviewed token table, embedded when the
//! crate is built. A laptop compromised at enrollment or later cannot name a
//! contract or a token on the phone; the price is that a new deployment or a
//! new chain needs a new build.

use std::collections::BTreeMap;

use alloy_primitives::{address, b256, Address, B256};

use crate::review::{Facts, Native, ShapeJudge, Token, Venue, VenueKind};

/// `contracts/deployments/84532.json`, the canonical file. Variants such as
/// `84532.enclave.json` (a developer's test paymaster) are never embedded.
/// `build.rs` refuses to build when this file does not parse.
const BASE_SEPOLIA: &str = include_str!("../../../contracts/deployments/84532.json");

/// `contracts/deployments/11155111.json`: Sepolia, where CoW Protocol runs
/// and the first orders of issue #80 are placed.
const SEPOLIA: &str = include_str!("../../../contracts/deployments/11155111.json");

/// `contracts/deployments/5042002.json`: Arc testnet, whose gas token is
/// USDC. The contracts of every chain are at the same addresses.
const ARC_TESTNET: &str = include_str!("../../../contracts/deployments/5042002.json");

/// `contracts/deployments/97.json`: BNB Smart Chain testnet, whose gas token
/// is tBNB: the same addresses as on the other chains, but the swap
/// decoder's, made for PancakeSwap's router here.
const BSC_TESTNET: &str = include_str!("../../../contracts/deployments/97.json");

/// `contracts/deployments/421614.json`: Arbitrum Sepolia, with Circle's
/// Gateway (domain 3).
const ARBITRUM_SEPOLIA: &str = include_str!("../../../contracts/deployments/421614.json");

/// `(chain, token, symbol, decimals, EIP-712 domain separator)`. USDC on Base
/// Sepolia: `symbol()`, `decimals()` and `DOMAIN_SEPARATOR()` read from the
/// chain on 2026-11-12; the domain recomputed from name "USDC", version "2".
/// Sepolia, read on 2026-11-24: USDC the same way, and WETH, which has no
/// signing domain (zero: no x402 in it).
const TOKENS: &[(u64, Address, &str, u8, B256)] = &[
    (
        84532,
        address!("036CbD53842c5426634e7929541eC2318f3dCF7e"),
        "USDC",
        6,
        b256!("71f17a3b2ff373b803d70a5a07c046c1a2bc8e89c09ef722fcb047abe94c9818"),
    ),
    (
        11155111,
        address!("1c7D4B196Cb0C7B01d743Fbc6116a902379C7238"),
        "USDC",
        6,
        b256!("b90e5057db141a932946e64d09ccb7ffc9b00bd79fec26f698d29af0c83320a6"),
    ),
    (11155111, address!("fFf9976782d46CC05630D1f6eBAb18b2324d6B14"), "WETH", 18, B256::ZERO),
    // Arc testnet, read on 2026-11-27: the ERC-20 face of the chain's gas
    // token, with name "USDC" and version "2" like the others
    (
        5042002,
        address!("3600000000000000000000000000000000000000"),
        "USDC",
        6,
        b256!("361191522483d32a83e70ae7183b4b9629442c13a78bc9921d6f707911c8c6b0"),
    ),
    // Circle's two other tokens there, read the same day: EURC (name "EURC")
    // and cirBTC (name "Circle Wrapped Bitcoin"), each with version "2"
    (
        5042002,
        address!("89B50855Aa3bE2F677cD6303Cec089B5F319D72a"),
        "EURC",
        6,
        b256!("649ec6b0634bd74f28684781d2c9ae49dff14ba3d5f9bb5d70c1e1f0e1ebf160"),
    ),
    (
        5042002,
        address!("f0C4a4CE82A5746AbAAd9425360Ab04fbBA432BF"),
        "cirBTC",
        8,
        b256!("5b21e39ccfd3b6622b70bb0d9fcf3d9db5b5199a6c7491708831130adcc95250"),
    ),
    // Arbitrum Sepolia, read on 2026-12-19: Circle's USDC, whose name is
    // "USD Coin" (version "2"), not "USDC" as on the other chains
    (
        421614,
        address!("75faf114eafb1BDbe2F0316DF893fd58CE46AA4d"),
        "USDC",
        6,
        b256!("85944e1292d007732838d6eadfa67589b78ffcededbd4df60488d0af251308bb"),
    ),
    // BNB Smart Chain testnet, read on 2026-12-20: WBNB (name "Wrapped BNB"),
    // which PancakeSwap's router answers as `WETH9()`, and BUSD (name
    // "Binance USD"), which the first swap there buys with it. Neither has a
    // signing domain (no `DOMAIN_SEPARATOR()` in its code: no x402 in it)
    (97, address!("ae13d989daC2f0dEbFf460aC112a837C89BAa7cd"), "WBNB", 18, B256::ZERO),
    (97, address!("eD24FC36d5Ee211Ea25A80239Fb8C4Cfd80f12Ee"), "BUSD", 18, B256::ZERO),
];

/// A chain whose gas token is not ether: `(chain, the symbol of its native
/// balance, the ERC-20 that moves the same balance, if one does)`. On Arc
/// testnet the gas token is USDC: 18 decimals as a native balance (value
/// sent, gas) and 6 as the token at
/// `0x3600000000000000000000000000000000000000`, one balance behind both
/// (read on 2026-11-27: a native transfer and the token's `balanceOf` moved
/// together). On BNB Smart Chain testnet it is tBNB, with no ERC-20 face.
const NATIVE: &[(u64, &str, Option<Address>)] =
    &[(5042002, "USDC", Some(address!("3600000000000000000000000000000000000000"))), (97, "tBNB", None)];

/// The most an owner's operation may cost in gas where an enrollment sets
/// no cap of its own: 0.005 of the gas token, and 3 on Arc testnet, where
/// the token is USDC. On 2026-11-27 the fee there moved between 30 and 566
/// gwei within hours, and a mandate's install came to a maximum of 0.83
/// USDC at the higher one (against a few wei of fee on Sepolia).
pub fn default_gas_cap_wei(chain_id: u64) -> u128 {
    match chain_id {
        5042002 => 3_000_000_000_000_000_000,
        _ => crate::review::DEFAULT_GAS_CAP_WEI,
    }
}

/// The current `AgentPolicy`, the same address on the five chains: built
/// from commit `3b9ce1a843149b4bc276110018a649c45d702728` and deployed on
/// 2027-01-01, with every feature of the source. Beside what the instance
/// before it held, it keeps a venue's own contract and its spender as install
/// read them and judges a registration, the call after it and a reclaim by
/// what it kept, refuses a call a decoder judged at the account and at the
/// policy (#817), and refuses a shape judge named twice in one mandate
/// (#819).
const CURRENT_POLICY: Address = address!("a644A43C5D1AdF2fa719A3eF4892751fFA8918f8");

/// The instance the current one replaced on the five chains, built from
/// commit `4f608cd8eeb52f84671d4c1648e93f3a981e44a5` and deployed on
/// 2026-12-31 (on Arc testnet on 2026-12-28, by a trial from commit
/// `1bbeadf143ba06240fc92db7a8fd2f30ec7c1423`, which builds it the same).
/// Beside what the instance before it held, it announces a payment and an
/// order where it books them (#702), and gives back to the budget what a
/// venue returned, where the venue's decoder reads a refund (#674). It
/// answers for an ended installation's counts and totals: it stays a
/// predecessor.
const PREVIOUS_POLICY: Address = address!("21DD7663E60edbf40d8EE6C7c0f77F821F8174f3");

/// The instance before that on the five chains, built from commit
/// `e43ff74dccabb8be9e9c46a72bed673f30c915d6` and deployed on 2026-12-24. It
/// holds what the instance before it held, and its records part returns the
/// native charge of a reclaimed x402 payment in the mandate's native face
/// (AK8-11 of the eighth audit, #566). It answers for an ended
/// installation's counts and totals: it stays a predecessor.
const POLICY_OF_20261224: Address = address!("6C7D35414A2A3Fa1e7C3aa2AeB8f060bed52FF37");

/// The instance before that on the five chains, built from commit
/// `fd7833891db5a21163feeb7060dca434ccfb4d82` and deployed on 2026-12-22.
/// Beside what the instance before it had, it refuses a token without a
/// payee list beside its transfer or x402, takes a payee list for an
/// ERC-6909 id, and holds a ceiling on the price per gas and the paymasters
/// a mandate names (#514). Its views and its records run in parts of their
/// own (#251). It answers for an ended installation's counts and totals: it
/// stays a predecessor.
const POLICY_OF_20261222: Address = address!("7F6a41092352164d66F0be0D0a5Da7e8df56CD17");

/// The instance before that on the five chains, built from commit
/// `a6315cf4c74c4d297c589c1c4ceb3a4ce9e37495` and deployed on 2026-12-18 (on
/// BNB Smart Chain testnet and Arbitrum Sepolia on 2026-12-19, from a commit
/// that builds it the same). Beside what the instance before it had, it
/// refuses a mandate that names a validator the account has installed, on
/// its allow-list or as a venue's place or spender, or a module's
/// `onInstall` or `onUninstall` on any target (#495). It answers for an
/// ended installation's counts and totals: it stays a predecessor.
const POLICY_OF_20261218: Address = address!("1fCc37F0227046d939cccb04D7Fb89C1774603B4");

/// The instance before that, on Base Sepolia, Sepolia and Arc testnet, built from
/// commit `bcc8515366bd6f62193537a0f008fc70e5c269dd` and deployed on
/// 2026-12-17. Beside what the instance before it had, it holds totals over
/// a mandate's life (#470), and it answers for an ended installation's
/// counts and totals, so that a rotation carries them: it stays a
/// predecessor. It is from before the target rule of #495.
const POLICY_OF_20261217: Address = address!("0cE01e5dC94cCa22db64D9c846ccfb9a5F4B35Aa");

/// The instance before that on the three chains, built from commit
/// `db685896acc99c6197cf970369921c4ba6c9011f` (#311) and deployed on
/// 2026-12-03 (on Arc testnet, 2026-12-04). Beside what the divided policy
/// before it had, it holds the guards of #282 and #285, asks a judge with a
/// gas bound (#263), says who paused a module (#264) and answers for an ended
/// installation's counts, so that a rotation carries them (#287): it stays a
/// predecessor. It has no totals over a mandate's life.
const POLICY_OF_20261203: Address = address!("A093527dD217A4BA397D611F3c3F161358fEEC9c");

/// The instance before that on the three chains: the divided policy (#251)
/// built from commit `0359e51a09c18f1e93902587fc8373c4350668da` and deployed
/// on 2026-11-28: payee lists, x402, a budget per period, venues and calls a
/// venue's decoder judges, limits per ERC-6909 id, shape judges, a guardian
/// per mandate, and the native token's ERC-20 face. It has no views of its
/// counts, so it cannot be a predecessor.
const POLICY_OF_20261128: Address = address!("B9028D3f62B18c2673e7139D7beCa63Dbd5c9cdF");

/// The instance before that on Base Sepolia and Sepolia, built from commit
/// `b11adb7cf2dcb2660b4c93c81c62f8945e246706` and deployed on 2026-11-27:
/// payee lists, x402, a budget per period, venues, limits per ERC-6909 id; no
/// shape judges, no guardian, no face.
const POLICY_OF_20261127: Address = address!("dA16ba0d5C8aC6D5599A444c1e1e3bCD6c97c0C6");

/// The tokens of `TOKENS` that wrap their chain's native currency: the review
/// reads `deposit()` and `withdraw(uint256)` there only (issue #213).
/// Sepolia's WETH is WETH9: its code holds both selectors, `0xd0e30db0` and
/// `0x2e1a7d4d`, and a plain transfer to it wraps for the sender (read from
/// the chain on 2026-11-26).
const WRAPPED_NATIVE: &[(u64, Address)] = &[(11155111, address!("fFf9976782d46CC05630D1f6eBAb18b2324d6B14"))];

/// `AgentPolicy` instances that enforce per-token payee lists (issue #66).
/// An earlier instance decodes such a mandate and ignores the lists, so the
/// review refuses to show payees for any module that is not here. The
/// instance deployed to Base Sepolia on 2026-11-20 was the first; the one of
/// 2026-11-21 (the storage layout of issue #83) followed it there, and on
/// Sepolia the second of 2026-11-24, then the instance of 2026-11-27, the
/// divided policy of 2026-11-28, the instances of 2026-12-03, of 2026-12-17,
/// of 2026-12-18, of 2026-12-22, of 2026-12-24 and of 2026-12-31, and the current one; the anvil harness runs Base Sepolia's
/// deployed code and follows this list too.
const PAYEE_POLICIES: &[Address] = &[
    address!("12b7E79974CC4F4181a40Aa11f9d3170018ae0E2"),
    address!("2511FF556aa1534676A34F9B715232917e04FE5e"),
    POLICY_OF_20261127,
    POLICY_OF_20261128,
    POLICY_OF_20261203,
    POLICY_OF_20261217,
    POLICY_OF_20261218,
    POLICY_OF_20261222,
    POLICY_OF_20261224,
    PREVIOUS_POLICY,
    CURRENT_POLICY,
];

/// `AgentPolicy` instances that hold a budget per period and venues (issue
/// #80), with a registration held to its period and no refund for an order:
/// Sepolia's second instance of 2026-11-24, the instance of 2026-11-27, the
/// divided policy of 2026-11-28, the instances of 2026-12-03, of 2026-12-17,
/// of 2026-12-18, of 2026-12-22, of 2026-12-24 and of 2026-12-31, and the current one. The two before it on Sepolia are
/// not listed: the one of 2026-11-21 let a registration outlive its period, and the first of
/// 2026-11-24 refunded an order on the venue's word that it was unfilled,
/// which a filled order's record can be made to say.
const TRADING_POLICIES: &[Address] = &[
    address!("2511FF556aa1534676A34F9B715232917e04FE5e"),
    POLICY_OF_20261127,
    POLICY_OF_20261128,
    POLICY_OF_20261203,
    POLICY_OF_20261217,
    POLICY_OF_20261218,
    POLICY_OF_20261222,
    POLICY_OF_20261224,
    PREVIOUS_POLICY,
    CURRENT_POLICY,
];

/// `AgentPolicy` instances that hold limits per id of an ERC-6909 contract
/// (issue #186): the instance of 2026-11-27 was the first, and the eight
/// since hold them too. Without its entry here the review refuses a mandate
/// with id limits on it.
const ID_POLICIES: &[Address] =
    &[POLICY_OF_20261127, POLICY_OF_20261128, POLICY_OF_20261203, POLICY_OF_20261217, POLICY_OF_20261218, POLICY_OF_20261222, POLICY_OF_20261224, PREVIOUS_POLICY, CURRENT_POLICY];

/// `AgentPolicy` instances that take shape judges, have a guardian per
/// mandate and take the native token's ERC-20 face (#251): the divided
/// policy of 2026-11-28 was the first, and the seven since do too. The
/// review shows a face only where it is the chain's own (`NATIVE`), so the
/// face's entry holds on every chain.
const SHAPE_POLICIES: &[Address] =
    &[POLICY_OF_20261128, POLICY_OF_20261203, POLICY_OF_20261217, POLICY_OF_20261218, POLICY_OF_20261222, POLICY_OF_20261224, PREVIOUS_POLICY, CURRENT_POLICY];
const GUARDIAN_POLICIES: &[Address] =
    &[POLICY_OF_20261128, POLICY_OF_20261203, POLICY_OF_20261217, POLICY_OF_20261218, POLICY_OF_20261222, POLICY_OF_20261224, PREVIOUS_POLICY, CURRENT_POLICY];
const FACE_POLICIES: &[Address] =
    &[POLICY_OF_20261128, POLICY_OF_20261203, POLICY_OF_20261217, POLICY_OF_20261218, POLICY_OF_20261222, POLICY_OF_20261224, PREVIOUS_POLICY, CURRENT_POLICY];
/// The instances that take the eighteen-word form and answer for an ended
/// installation's counts (#287), each with its runtime code hash on chain,
/// which a mandate must pin for it (#304): the instance of 2026-12-03 was the
/// first, those of 2026-12-17, of 2026-12-18, of 2026-12-22, of 2026-12-24 and of
/// 2026-12-31 followed it, and the current one does too. The six it follows stay here, each under its
/// versioned key of the deployments file: a mandate still on one of them moves
/// to the current policy by a rotation that names it as the predecessor. Each
/// hash is the keccak hash of the code read from the chains that hold it: the
/// first two on 2026-12-17, the third on 2026-12-18, the fourth on
/// 2026-12-22, the fifth on 2026-12-24, the sixth on 2026-12-31, the current policy's on 2027-01-01; a policy's immutables, the
/// addresses of the `SafeNonceAssert` and of its fixed parts, are the same on
/// every chain, so its code is the same on each.
const CARRY_POLICIES: &[(Address, B256)] = &[
    (POLICY_OF_20261203, b256!("0216e9659b491254189203b180883fbeb70923758f428505aa9e8fe2e4dd73db")),
    (POLICY_OF_20261217, b256!("d71d4d32001a03d77cadbb3884419a03584b92666f6d0ff9182114665cd584a2")),
    (POLICY_OF_20261218, b256!("d5db1d6ce1ad43fef4de69de6074a064a8f2e53c216c3f23994acde5a11a2f73")),
    (POLICY_OF_20261222, b256!("86b563c16ae26ccba9f340632a06e357a0e7e87e987950ecdbb42943146bc289")),
    (POLICY_OF_20261224, b256!("c272c8f29659e782f17b8491e1f755b7000351073831ccd0ca7c68c7d6d05c54")),
    (PREVIOUS_POLICY, b256!("4bbb5759e8abb8da14bfc985f01d7f56dab438b6c689e917f5f1135a6a65c3c5")),
    (CURRENT_POLICY, b256!("1df307c45b3999d8e7e7726d5cc2ef85d4e37bc60711a655c6381f08e9473599")),
];
/// The instances that take totals over a mandate's life, the twenty-one-word
/// form (#470): the instance of 2026-12-17 was the first, and the five since
/// take them too. The instance of 2026-12-03 refuses the form at install,
/// and so does every earlier one.
const TOTAL_POLICIES: &[Address] = &[POLICY_OF_20261217, POLICY_OF_20261218, POLICY_OF_20261222, POLICY_OF_20261224, PREVIOUS_POLICY, CURRENT_POLICY];
/// The instances that take a payee list for an ERC-6909 id and refuse an id
/// without one beside its contract's transfer (#514): the instance of
/// 2026-12-22 was the first, and the three since do too.
const ID_PAYEE_POLICIES: &[Address] = &[POLICY_OF_20261222, POLICY_OF_20261224, PREVIOUS_POLICY, CURRENT_POLICY];
/// The instances that take the twenty-two-word form, a ceiling on the price
/// per gas, and the twenty-three-word one, the paymasters a mandate names
/// (#514): the instance of 2026-12-22 was the first, and the three since
/// do too.
const GAS_POLICIES: &[Address] = &[POLICY_OF_20261222, POLICY_OF_20261224, PREVIOUS_POLICY, CURRENT_POLICY];
/// The instances that carry a guardian and the pauses themselves (#846):
/// installed with a mandate that continues an installation, such a policy
/// reads that installation's guardian and its pauses of the new mandate's
/// modules, from its own record or from another instance of this list, and
/// starts the mandate with them. No instance on a test network has this code
/// yet: the current policy and those before it start a mandate with no
/// guardian and nothing paused, and the owner's tools set both again in the
/// rotation's batch, by the owner's word (#838).
const BRAKE_POLICIES: &[Address] = &[];

/// The venues this build knows, each by its decoder's address and code. The
/// decoders of signed orders, of swaps and of the Gateway were deployed with
/// the current policy, from commit `3b9ce1a843149b4bc276110018a649c45d702728` on
/// 2027-01-01: their `judge` refuses a pair with a token at the zero address,
/// and the Gateway's a route without a minter or a destination token (#820).
/// Older are those of rules, the job escrow's on Arc testnet, which the
/// trial of 2026-12-28 deployed, and the payment channels', of 2026-12-31
/// (`PREVIOUS_POLICY`). Each hash is the
/// keccak hash of the code read from that chain; each venue and spender is
/// what the decoder itself answers there (`venue()`, `spender()`). One
/// address can have another hash on another chain: the code of a decoder of
/// signed orders holds the venue's EIP-712 domain separator, which names the
/// chain.
///
/// Each entry: the chain, the kind, the decoder, the venue's name, the
/// decoder's code hash, the venue's own contract, the spender and its name,
/// and the deployments key that names the decoder. A decoder of rules
/// (`CallRulesDecoder`) is one per contract, so each has a key of its own
/// (`callRules…`); the other kinds have one decoder a chain.
#[allow(clippy::type_complexity)]
const VENUES: &[(u64, VenueKind, Address, &str, B256, Address, Address, &str, &str)] = &[
    (
        84532,
        VenueKind::CowSwap,
        address!("1b002dBb3E58f00de2de635B4A79D0B339F8495a"),
        "CoW Swap",
        b256!("253d66312a115db447f08a27a3f93fa2b1358874ca610695e68cfa513c5965e3"),
        address!("9008D19f58AAbD9eD0D60971565AA8510560ab41"),
        address!("C92E8bdf79f0507f65a392b0ab4667716BFE0110"),
        "CoW Swap vault relayer",
        "cowSwapDecoder",
    ),
    (
        11155111,
        VenueKind::CowSwap,
        address!("1b002dBb3E58f00de2de635B4A79D0B339F8495a"),
        "CoW Swap",
        b256!("9166020f4b1f4d37e066ffe6176950cc34195645c2003779600bc0639211bb89"),
        address!("9008D19f58AAbD9eD0D60971565AA8510560ab41"),
        address!("C92E8bdf79f0507f65a392b0ab4667716BFE0110"),
        "CoW Swap vault relayer",
        "cowSwapDecoder",
    ),
    // 1inch's limit orders, a swap at Uniswap's SwapRouter02, and calls held
    // to rules at Aave V3's pool and at CCTP's messenger. The two decoders of
    // rules were deployed on 2026-11-27 from commit
    // `b11adb7cf2dcb2660b4c93c81c62f8945e246706`.
    (
        84532,
        VenueKind::OneInchLimitOrder,
        address!("9bDa51b71b09422521973d2cddaa1502871E4cFf"),
        "1inch",
        b256!("dc6fb04d58cde22af1804dbd079d0b799fbd1c6c4843b3a3f38a2d2c0f12d0d4"),
        address!("111111125421cA6dc452d289314280a0f8842A65"),
        address!("111111125421cA6dc452d289314280a0f8842A65"),
        "1inch router",
        "oneInchLimitOrderDecoder",
    ),
    (
        84532,
        VenueKind::SwapRouter02,
        address!("6fcc3076ae3A61fD5861a286f922B2b44407eE98"),
        "Uniswap",
        b256!("2023430144987208a23ca08ceca42834f0f28f53449d8f60f1b46ed8609955ad"),
        address!("94cC0AaC535CCDB3C01d6787D6413C739ae12bc4"),
        address!("94cC0AaC535CCDB3C01d6787D6413C739ae12bc4"),
        "Uniswap router",
        "swapRouter02Decoder",
    ),
    (
        84532,
        VenueKind::CallRules,
        address!("14b82e2cBF35926B6221d008e5A89DB1BD5D4887"),
        "Aave V3 pool",
        b256!("9573c5a426dc99b7897b4ea34e3657bf513e1efd8af85cde845c3bbd4325bf26"),
        address!("8bAB6d1b75f19e9eD9fCe8b9BD338844fF79aE27"),
        address!("8bAB6d1b75f19e9eD9fCe8b9BD338844fF79aE27"),
        "Aave V3 pool",
        "callRulesAaveV3Pool",
    ),
    (
        84532,
        VenueKind::CallRules,
        address!("C5135aC6A911B692173F2626dD57ff1D80d16F62"),
        "CCTP messenger",
        b256!("225c3d4bd0bd706e394b6341124c19430e7e5ee807bd249e1687664a89aef79b"),
        address!("8FE6B999Dc680CcFDD5Bf7EB0974218be2542DAA"),
        address!("8FE6B999Dc680CcFDD5Bf7EB0974218be2542DAA"),
        "CCTP messenger",
        "callRulesCctpMessenger",
    ),
    (
        11155111,
        VenueKind::OneInchLimitOrder,
        address!("9bDa51b71b09422521973d2cddaa1502871E4cFf"),
        "1inch",
        b256!("cf9c64388a8573ba54c5234b4782784d35d0004d7eaf6afc0d093c3b8aa560b5"),
        address!("111111125421cA6dc452d289314280a0f8842A65"),
        address!("111111125421cA6dc452d289314280a0f8842A65"),
        "1inch router",
        "oneInchLimitOrderDecoder",
    ),
    (
        11155111,
        VenueKind::SwapRouter02,
        address!("B8dfb83c6d218E01479A6e85AC4476E2127F2da7"),
        "Uniswap",
        b256!("a9befbf30b979a22315d1cc728cad7e3661d223fcfd1e9b2bcdda7edefef3d67"),
        address!("3bFA4769FB09eefC5a80d6E87c3B9C650f7Ae48E"),
        address!("3bFA4769FB09eefC5a80d6E87c3B9C650f7Ae48E"),
        "Uniswap router",
        "swapRouter02Decoder",
    ),
    (
        11155111,
        VenueKind::CallRules,
        address!("112b620C87A7C4b9f53566dD422f20704140dbfe"),
        "Aave V3 pool",
        b256!("e4c94fa9fc749bc6946011db8711411432c433980b0116f9d170358337da8363"),
        address!("6Ae43d3271ff6888e7Fc43Fd7321a503ff738951"),
        address!("6Ae43d3271ff6888e7Fc43Fd7321a503ff738951"),
        "Aave V3 pool",
        "callRulesAaveV3Pool",
    ),
    (
        11155111,
        VenueKind::CallRules,
        address!("C5135aC6A911B692173F2626dD57ff1D80d16F62"),
        "CCTP messenger",
        b256!("225c3d4bd0bd706e394b6341124c19430e7e5ee807bd249e1687664a89aef79b"),
        address!("8FE6B999Dc680CcFDD5Bf7EB0974218be2542DAA"),
        address!("8FE6B999Dc680CcFDD5Bf7EB0974218be2542DAA"),
        "CCTP messenger",
        "callRulesCctpMessenger",
    ),
    // Sepolia, two more decoders of rules from the same commit, deployed on
    // 2026-11-27 (docs/DEPLOYMENTS.md records the transactions; the code
    // hash is the build's with the venue filled in)
    (
        11155111,
        VenueKind::CallRules,
        address!("467b0caE921ceEaf64D832eFD242A2260e057E60"),
        "Compound v3 USDC market",
        b256!("69d1e9bf07069eb098604962272a415811ae4c4f2a6cd7e8af7f7dfada4f159d"),
        address!("Aec1F48e02Cfb822Be958B68C7957156EB3F0b6e"),
        address!("Aec1F48e02Cfb822Be958B68C7957156EB3F0b6e"),
        "Compound v3 USDC market",
        "callRulesCompoundV3Usdc",
    ),
    (
        11155111,
        VenueKind::CallRules,
        address!("1CC3c09765f4867e440Dd9b7F61c227E2338e254"),
        "Uniswap v3 position manager",
        b256!("c30fbabcfe8545837a22df63b331eec5435e8a00cb92d1044e759b1a1c751ed2"),
        address!("1238536071E1c677A632429e3655c799b22cDA52"),
        address!("1238536071E1c677A632429e3655c799b22cDA52"),
        "Uniswap v3 position manager",
        "callRulesUniswapV3Positions",
    ),
    // Bids at Seaport 1.6, a venue of this build since #322
    (
        84532,
        VenueKind::SeaportBid,
        address!("D15ebf123367FCa1fdb97034d2f18E3DA5108DD7"),
        "Seaport",
        b256!("89e310f49a243fb29175436c92e980ced6c33a5cc6ecbfe040a623a8465756a1"),
        address!("0000000000000068F116a894984e2DB1123eB395"),
        address!("1E0049783F008A0085193E00003D00cd54003c71"),
        "Seaport conduit",
        "seaportBidDecoder",
    ),
    (
        11155111,
        VenueKind::SeaportBid,
        address!("D15ebf123367FCa1fdb97034d2f18E3DA5108DD7"),
        "Seaport",
        b256!("16acfca5e5e8de55b15138360826bff475ad91786da8a34dc2184583d1f2838b"),
        address!("0000000000000068F116a894984e2DB1123eB395"),
        address!("1E0049783F008A0085193E00003D00cd54003c71"),
        "Seaport conduit",
        "seaportBidDecoder",
    ),
    // Arc testnet: the messenger and its decoder are at the same addresses,
    // with the same code, as on the other two chains
    (
        5042002,
        VenueKind::CallRules,
        address!("C5135aC6A911B692173F2626dD57ff1D80d16F62"),
        "CCTP messenger",
        b256!("225c3d4bd0bd706e394b6341124c19430e7e5ee807bd249e1687664a89aef79b"),
        address!("8FE6B999Dc680CcFDD5Bf7EB0974218be2542DAA"),
        address!("8FE6B999Dc680CcFDD5Bf7EB0974218be2542DAA"),
        "CCTP messenger",
        "callRulesCctpMessenger",
    ),
    // Arc testnet: USYC's Teller, its decoder of rules deployed on 2026-12-19
    // from commit `8a55776138ee75169d5d2335f7ec1dec4dac60da`; the hash is the
    // code read from the chain that day, and the venue and the spender what
    // the decoder answers there (`venue()`, `spender()`)
    (
        5042002,
        VenueKind::CallRules,
        address!("98E846cf22F0Cbe3485C633e44f0A04d67CC1438"),
        "USYC Teller",
        b256!("d493f0f8975180cd1db63eb7b55ae0369b2fb1976946b4b7914b0dfe4d3cad90"),
        address!("9fdF14c5B14173D74C08Af27AebFf39240dC105A"),
        address!("9fdF14c5B14173D74C08Af27AebFf39240dC105A"),
        "USYC Teller",
        "callRulesUsycTeller",
    ),
    // Circle's Gateway: its intent decoder, at one address on each chain. Its
    // code differs by chain: the wallet's Circle domain (0 on Sepolia, 3 on
    // Arbitrum Sepolia, 6 on Base Sepolia, 26 on Arc testnet) is an immutable.
    // The venue and the spender are both the wallet
    (
        84532,
        VenueKind::GatewayIntent,
        address!("B203b623D276c6655d7EB472511956E80cdc4cf0"),
        "Circle Gateway",
        b256!("6d05650ce63e275b8f87685b8558f8262b69f4baaec33fb5feaf38eb64417b57"),
        address!("0077777d7EBA4688BDeF3E311b846F25870A19B9"),
        address!("0077777d7EBA4688BDeF3E311b846F25870A19B9"),
        "Circle Gateway wallet",
        "gatewayIntentDecoder",
    ),
    (
        5042002,
        VenueKind::GatewayIntent,
        address!("B203b623D276c6655d7EB472511956E80cdc4cf0"),
        "Circle Gateway",
        b256!("972dc9d7c9532dd4f48dd54aced4ea7c27d1017d6d920f99c1bfc0852c3ce6f8"),
        address!("0077777d7EBA4688BDeF3E311b846F25870A19B9"),
        address!("0077777d7EBA4688BDeF3E311b846F25870A19B9"),
        "Circle Gateway wallet",
        "gatewayIntentDecoder",
    ),
    (
        11155111,
        VenueKind::GatewayIntent,
        address!("B203b623D276c6655d7EB472511956E80cdc4cf0"),
        "Circle Gateway",
        b256!("47ef9cd5585fdb9d418105764725b136b6d9bd09c32c815df625e743b94da72e"),
        address!("0077777d7EBA4688BDeF3E311b846F25870A19B9"),
        address!("0077777d7EBA4688BDeF3E311b846F25870A19B9"),
        "Circle Gateway wallet",
        "gatewayIntentDecoder",
    ),
    // BNB Smart Chain testnet and Arbitrum Sepolia. On 97 the swap decoder
    // reads PancakeSwap's SmartRouter, which takes SwapRouter02's
    // `exactInputSingle` (Uniswap lists no router there)
    (
        97,
        VenueKind::SwapRouter02,
        address!("A9325C70934886AE64dFc564F71B83B590d005b9"),
        "PancakeSwap",
        b256!("4e5ca3443675f9838204f3bddb7a8208dc97480c0fd42d8964d59820df6d5c0a"),
        address!("9a489505a00cE272eAa5e07Dba6491314CaE3796"),
        address!("9a489505a00cE272eAa5e07Dba6491314CaE3796"),
        "PancakeSwap router",
        "swapRouter02Decoder",
    ),
    (
        97,
        VenueKind::SeaportBid,
        address!("D15ebf123367FCa1fdb97034d2f18E3DA5108DD7"),
        "Seaport",
        b256!("3bc092466c209ac31793104409f254cf8c39ca3db04d845df159ad42ddb81d08"),
        address!("0000000000000068F116a894984e2DB1123eB395"),
        address!("1E0049783F008A0085193E00003D00cd54003c71"),
        "Seaport conduit",
        "seaportBidDecoder",
    ),
    (
        421614,
        VenueKind::SwapRouter02,
        address!("8C2cc6b7E88D6C5c878A50D52fC3a76E1fc100dB"),
        "Uniswap",
        b256!("3a1f35b86e0d3bc4b9ac241d8836d42840f98b4dae1daf3a024513194b71f8b6"),
        address!("101F443B4d1b059569D643917553c771E1b9663E"),
        address!("101F443B4d1b059569D643917553c771E1b9663E"),
        "Uniswap router",
        "swapRouter02Decoder",
    ),
    (
        421614,
        VenueKind::SeaportBid,
        address!("D15ebf123367FCa1fdb97034d2f18E3DA5108DD7"),
        "Seaport",
        b256!("c58af1f9ab5c043cf8929bf7043cc76bdfc831ef2e8f65d4c579554d71af2bda"),
        address!("0000000000000068F116a894984e2DB1123eB395"),
        address!("1E0049783F008A0085193E00003D00cd54003c71"),
        "Seaport conduit",
        "seaportBidDecoder",
    ),
    (
        421614,
        VenueKind::GatewayIntent,
        address!("B203b623D276c6655d7EB472511956E80cdc4cf0"),
        "Circle Gateway",
        b256!("242331b769af7371b76c948df0c3e3b05fbe60706a9278feebb91ee1d40bd83f"),
        address!("0077777d7EBA4688BDeF3E311b846F25870A19B9"),
        address!("0077777d7EBA4688BDeF3E311b846F25870A19B9"),
        "Circle Gateway wallet",
        "gatewayIntentDecoder",
    ),
    // Work paid through the job escrow of ERC-8183 on Arc testnet (#674): the
    // escrow is the venue and takes the tokens. It pays in USDC, the token in
    // the decoder's own code (`token()`)
    (
        5042002,
        VenueKind::JobEscrow { paid_in: address!("3600000000000000000000000000000000000000") },
        address!("63C043e2C40E708a92277c080E86Bdd327fa5596"),
        "job escrow",
        b256!("50163776bd6d2c81e081f689b7c54bddf0920f1be057eb7b1e38411d4082cc5e"),
        address!("0747EEf0706327138c69792bF28Cd525089e4583"),
        address!("0747EEf0706327138c69792bF28Cd525089e4583"),
        "job escrow contract",
        "jobEscrowDecoder",
    ),
    // Payment channels at x402's `batch-settlement` escrow (#673), where
    // Circle has a USDC: the escrow is the venue, the deposit collector takes
    // the tokens, and `token()` of each decoder is that chain's USDC
    (
        84532,
        VenueKind::X402Channels { paid_in: address!("036CbD53842c5426634e7929541eC2318f3dCF7e") },
        address!("7e20036d0fA06E975AF51a729f2C7370f61029e3"),
        "x402 channels",
        b256!("01879facc9b776795d3e96190eb18fe61895e6acdc70c3c42e106962127e7eda"),
        address!("4020074e9dF2ce1deE5A9C1b5c3f541D02a10003"),
        address!("4020806089470a89826cB9fB1f4059150b550004"),
        "x402 channels collector",
        "x402ChannelDecoder",
    ),
    (
        11155111,
        VenueKind::X402Channels { paid_in: address!("1c7D4B196Cb0C7B01d743Fbc6116a902379C7238") },
        address!("83e9DB23711e90A011eB02730953523b187c4e6E"),
        "x402 channels",
        b256!("37ac3c2d10bcece7d41932fce4307c7138435c6e3b37612a41e1563709bf80b1"),
        address!("4020074e9dF2ce1deE5A9C1b5c3f541D02a10003"),
        address!("4020806089470a89826cB9fB1f4059150b550004"),
        "x402 channels collector",
        "x402ChannelDecoder",
    ),
    (
        5042002,
        VenueKind::X402Channels { paid_in: address!("3600000000000000000000000000000000000000") },
        address!("868dF070c2BC1a4B5597402eD7934f89c0Ae0bf0"),
        "x402 channels",
        b256!("eaab0df3c75edc8199930641d35e2b0acb55bf8ca78b815e544b0b3a1e2ca6df"),
        address!("4020074e9dF2ce1deE5A9C1b5c3f541D02a10003"),
        address!("4020806089470a89826cB9fB1f4059150b550004"),
        "x402 channels collector",
        "x402ChannelDecoder",
    ),
    (
        421614,
        VenueKind::X402Channels { paid_in: address!("75faf114eafb1BDbe2F0316DF893fd58CE46AA4d") },
        address!("4BccdFaFcb0BFdAD715883E20A60Ab992dD247ed"),
        "x402 channels",
        b256!("88a44e52509fef573d9250fb46c8de6a9712a55a72850b4871bdeaffb2870a75"),
        address!("4020074e9dF2ce1deE5A9C1b5c3f541D02a10003"),
        address!("4020806089470a89826cB9fB1f4059150b550004"),
        "x402 channels collector",
        "x402ChannelDecoder",
    ),
];

/// The name of a venue's own contract.
fn place_name(kind: VenueKind, venue: &str) -> String {
    match kind {
        VenueKind::CowSwap => format!("{venue} settlement"),
        VenueKind::OneInchLimitOrder | VenueKind::SwapRouter02 => format!("{venue} router"),
        // a venue of rules is named after the one contract it is, and so is Seaport
        VenueKind::CallRules | VenueKind::SeaportBid => venue.to_string(),
        VenueKind::GatewayIntent => format!("{venue} wallet"),
        VenueKind::JobEscrow { .. } => format!("{venue} contract"),
        VenueKind::X402Channels { .. } => format!("{venue} escrow"),
    }
}

/// The name of a venue's decoder, after the venue: on BNB Smart Chain
/// testnet the swap decoder is PancakeSwap's, the kind of contract that is
/// Uniswap's on the other chains.
fn decoder_name(kind: VenueKind, venue: &str) -> String {
    match kind {
        VenueKind::CowSwap => format!("{venue} order decoder"),
        VenueKind::OneInchLimitOrder => format!("{venue} limit order decoder"),
        VenueKind::SwapRouter02 => format!("{venue} swap decoder"),
        VenueKind::CallRules => format!("{venue} rules decoder"),
        VenueKind::SeaportBid => format!("{venue} bid decoder"),
        VenueKind::GatewayIntent => format!("{venue} intent decoder"),
        VenueKind::JobEscrow { .. } | VenueKind::X402Channels { .. } => format!("{venue} decoder"),
    }
}

/// The key under which this build's deployments file of `chain_id` records
/// `address` (`agentPolicy`, `agentPolicyV17`, `kernel`, `kernelFactory`,
/// …): what a reader with no file of its own holds an address to (#671).
/// `None` for an address the file does not record, and for a chain the
/// build has no file of. A key says where the address is recorded, not that
/// it is current: `agentPolicy` is the current policy and `agentPolicyV17`
/// an earlier one. On the local test chain of a development build, the
/// current contracts of the file whose code the CLI's harness installs
/// there, as `for_chain` has them.
pub fn recorded_as(chain_id: u64, address: Address) -> Option<String> {
    #[cfg(feature = "test-chains")]
    let local;
    let (file, own_chain) = match chain_id {
        84532 => (BASE_SEPOLIA, true),
        11155111 => (SEPOLIA, true),
        5042002 => (ARC_TESTNET, true),
        97 => (BSC_TESTNET, true),
        421614 => (ARBITRUM_SEPOLIA, true),
        #[cfg(feature = "test-chains")]
        31337 => {
            local = local_deployments();
            (local.as_str(), false)
        }
        _ => return None,
    };
    let map = serde_json::from_str::<BTreeMap<String, serde_json::Value>>(file).ok()?;
    map.into_iter().find_map(|(key, value)| {
        let recorded = value.as_str()?.parse::<Address>().ok()?;
        // off its own chain a file's earlier versions and its paymaster are not there (`from_deployments`)
        let there = own_chain || !(key == "whitelistPaymaster" || contract_name(&key).is_some_and(|(_, superseded)| superseded));
        (recorded == address && there).then_some(key)
    })
}

/// The chains this build has facts for.
pub fn chains() -> Vec<u64> {
    let mut chains = vec![84532, 11155111, 5042002, 97, 421614];
    if cfg!(feature = "test-chains") {
        chains.push(31337);
    }
    chains
}

/// What `SafeShapes` reads, as its `shapes()` answers: `execTransaction` as
/// a wallet transaction (2) and `multiSend` as a batch (3).
const SAFE_SHAPES_READS: [([u8; 4], u8); 2] = [([0x6a, 0x76, 0x12, 0x02], 2), ([0x8d, 0x80, 0xff, 0x0a], 3)];

/// The shape judges a build knows (#251), as the venue decoders: the chain,
/// the judge, its code hash as read from that chain, and the deployments
/// key that names it. `SafeShapes`, deployed with the current policy, is at
/// the same address and has the same code on the five chains (it has no
/// immutables): the hash is the keccak hash of the code read from each.
const SHAPE_JUDGES: &[(u64, Address, B256, &str)] = &[
    (84532, SAFE_SHAPES, SAFE_SHAPES_CODE_HASH, "safeShapes"),
    (11155111, SAFE_SHAPES, SAFE_SHAPES_CODE_HASH, "safeShapes"),
    (5042002, SAFE_SHAPES, SAFE_SHAPES_CODE_HASH, "safeShapes"),
    (97, SAFE_SHAPES, SAFE_SHAPES_CODE_HASH, "safeShapes"),
    (421614, SAFE_SHAPES, SAFE_SHAPES_CODE_HASH, "safeShapes"),
];
const SAFE_SHAPES: Address = address!("CAa4Cfcf96fF2069d4A158C5df625963854dBD14");
const SAFE_SHAPES_CODE_HASH: B256 = b256!("207ed8b8691dcbe2de023cf786e4a1bf28d2e59f863e13e5eef7dd38e8af5133");

/// Development builds: what the CLI's harness installs on the local test
/// chain, its fixture, which `scripts/test-fixtures.py` holds to the build.
#[cfg(feature = "test-chains")]
const CHAIN_CODE: &str = include_str!("../../../signer/crates/agent-signer/tests/fixtures/chain-code.json");

/// Development builds: the deployments file the local test chain's facts are
/// read from. It is Base Sepolia's, cut to the keys whose address holds code
/// in the fixture: the harness installs this build's contracts at the
/// addresses they have on Base Sepolia, and not every contract of that
/// file. One that it does not install is at no address of the local chain,
/// and the build verifies nothing there (#823): the module that answers for
/// vouchers and the venues' decoders, which the tests that need them deploy
/// afresh at addresses of their own.
#[cfg(feature = "test-chains")]
fn local_deployments() -> String {
    let fixture = serde_json::from_str::<serde_json::Value>(CHAIN_CODE).unwrap_or_default();
    let installed: Vec<Address> = fixture["contracts"]
        .as_object()
        .into_iter()
        .flat_map(|contracts| contracts.values())
        .filter(|contract| contract["code"].as_str().is_some_and(|code| code.len() > 2))
        .filter_map(|contract| contract["address"].as_str()?.parse().ok())
        .collect();
    let file = serde_json::from_str::<BTreeMap<String, serde_json::Value>>(BASE_SEPOLIA).unwrap_or_default();
    let there: BTreeMap<String, serde_json::Value> = file
        .into_iter()
        .filter(|(_, value)| value.as_str().and_then(|s| s.parse::<Address>().ok()).is_some_and(|at| installed.contains(&at)))
        .collect();
    serde_json::to_string(&there).unwrap_or_default()
}

/// Development builds: the local test chain's Safe judge, at the address and
/// with the code of the CLI's fixtures, so that its code hash follows every
/// change of it.
#[cfg(feature = "test-chains")]
fn local_safe_shapes(f: &mut Facts) {
    let Ok(fixture) = serde_json::from_str::<serde_json::Value>(CHAIN_CODE) else { return };
    let judge = &fixture["contracts"]["safeShapes"];
    let address = judge["address"].as_str().and_then(|a| a.parse::<Address>().ok());
    let code = judge["code"].as_str().and_then(|c| alloy_primitives::hex::decode(c).ok());
    if let (Some(address), Some(code)) = (address, code) {
        f.names.insert(address, "SafeShapes".to_string());
        f.shape_judges.insert(
            address,
            ShapeJudge { name: "SafeShapes".to_string(), code_hash: alloy_primitives::keccak256(&code), reads: SAFE_SHAPES_READS.to_vec() },
        );
    }
}

/// The facts for `chain_id`; empty for a chain the build does not know, where
/// the review then names nothing and refuses what it cannot classify.
pub fn for_chain(chain_id: u64) -> Facts {
    match chain_id {
        84532 => of_file(BASE_SEPOLIA, chain_id),
        11155111 => of_file(SEPOLIA, chain_id),
        5042002 => of_file(ARC_TESTNET, chain_id),
        97 => of_file(BSC_TESTNET, chain_id),
        421614 => of_file(ARBITRUM_SEPOLIA, chain_id),
        // Development builds only. The CLI's anvil harness installs this
        // build's runtime code at the addresses of Base Sepolia's file
        // (agent-signer/tests/fixtures/chain-code.json), so the contracts
        // it installs are the same facts there; the file's other contracts,
        // its paymaster and its tokens are deployed afresh by the tests
        // that need them and are not (`local_deployments`).
        #[cfg(feature = "test-chains")]
        31337 => {
            let mut f = from_deployments(&local_deployments(), chain_id, false);
            local_safe_shapes(&mut f);
            f
        }
        _ => Facts::default(),
    }
}

/// The modules a deployments file marks as withdrawn, each with its reason
/// (#316; #251, decision 2): `"withdrawn": {"<address>": "<reason>"}`, a key
/// beside the contracts' own. The phone's build and the CLI read the marks
/// through this one function.
///
/// A mark is keyed by the module's address, not by its name in the file: a
/// redeploy moves `agentPolicy` to `agentPolicyV<n>`, and the mark has to
/// stay with the instance. A file whose marks cannot be trusted is refused
/// whole: a mark for an address the file records under no key (a typing
/// slip marks nothing, without a word), the same address marked under two
/// spellings (upper and lower case: two reasons for one module), a reason
/// that is empty, longer
/// than 200 characters or not one line of printable ASCII (it is shown on
/// the owner's screen and must also be found, as written, on
/// `docs/DEPLOYMENTS.md`).
pub fn withdrawn_marks(json: &str) -> Result<BTreeMap<Address, String>, String> {
    let map: BTreeMap<String, serde_json::Value> = serde_json::from_str(json).map_err(|e| format!("deployments: {e}"))?;
    let Some(marks) = map.get("withdrawn") else { return Ok(BTreeMap::new()) };
    let marks = marks.as_object().ok_or("deployments: withdrawn is not an object of address: reason")?;
    let recorded: Vec<Address> = map.values().filter_map(|v| v.as_str()?.parse().ok()).collect();
    let mut out = BTreeMap::new();
    for (key, reason) in marks {
        // written as the file writes every address: 0x and forty hex digits
        let module: Address = key
            .strip_prefix("0x")
            .filter(|hex| hex.len() == 40)
            .and_then(|_| key.parse().ok())
            .ok_or_else(|| format!("deployments: withdrawn: {key} is not an address"))?;
        if !recorded.contains(&module) {
            return Err(format!("deployments: withdrawn: {key} is not an address this file records"));
        }
        let reason = reason.as_str().ok_or_else(|| format!("deployments: withdrawn: the reason for {key} is not a string"))?;
        if reason.is_empty() || reason.len() > 200 || !reason.bytes().all(|b| (b' '..=b'~').contains(&b)) || reason.trim() != reason {
            return Err(format!(
                "deployments: withdrawn: the reason for {key} is one line of 1 to 200 printable ASCII characters, without a space at either end"
            ));
        }
        if out.insert(module, reason.to_string()).is_some() {
            return Err(format!("deployments: withdrawn: {key} is marked twice"));
        }
    }
    Ok(out)
}

/// The marks a tool goes by for a chain (#316): those of its build (`build`:
/// what `for_chain` gives from the file the build embeds) and those of a
/// deployments file read at run time (`file`). Both count. An operator who
/// updates the tool and keeps an older file still gets the build's marks,
/// which is the case a release of the tools is for; a file newer than the
/// tool brings its own. Where both mark a module, the file's reason is
/// kept: the operator can read it beside the file. A file whose marks do
/// not parse is refused, as `withdrawn_marks` refuses it.
pub fn withdrawn_with(build: BTreeMap<Address, String>, file: &str) -> Result<BTreeMap<Address, String>, String> {
    let mut marks = build;
    marks.extend(withdrawn_marks(file)?);
    Ok(marks)
}

/// The facts a deployments file gives for the chain it describes: what
/// `for_chain` builds from each file this build embeds.
pub fn of_file(json: &str, chain_id: u64) -> Facts {
    from_deployments(json, chain_id, true)
}

/// `canonical`: the chain the file describes. Otherwise only the current
/// contracts, without the paymaster and the superseded versions.
fn from_deployments(json: &str, chain_id: u64, canonical: bool) -> Facts {
    let mut f = Facts::default();
    let Ok(map) = serde_json::from_str::<BTreeMap<String, serde_json::Value>>(json) else {
        return f; // build.rs has parsed these bytes; an empty table fails safe
    };
    for (key, value) in &map {
        let Some(addr) = value.as_str().and_then(|s| s.parse::<Address>().ok()) else { continue };
        let Some((name, superseded)) = contract_name(key) else { continue };
        if !canonical && (superseded || key == "whitelistPaymaster") {
            continue;
        }
        if key == "entryPoint" {
            f.entry_point = Some(addr); // checked, not named: nothing is sent to it by name
            continue;
        }
        f.names.insert(addr, name);
        match key.as_str() {
            // the modules whose init data this build decodes: the current versions only
            "agentPolicy" => {
                f.policy_modules.push(addr);
                if PAYEE_POLICIES.contains(&addr) {
                    f.payee_policy_modules.push(addr);
                }
                if TRADING_POLICIES.contains(&addr) {
                    f.trading_policy_modules.push(addr);
                }
                if ID_POLICIES.contains(&addr) {
                    f.id_policy_modules.push(addr);
                }
                if SHAPE_POLICIES.contains(&addr) {
                    f.shape_policy_modules.push(addr);
                }
                if GUARDIAN_POLICIES.contains(&addr) {
                    f.guardian_policy_modules.push(addr);
                }
                if FACE_POLICIES.contains(&addr) {
                    f.face_policy_modules.push(addr);
                }
                if let Some((_, hash)) = CARRY_POLICIES.iter().find(|(a, _)| *a == addr) {
                    f.carry_policy_modules.insert(addr, Some(*hash));
                }
                if TOTAL_POLICIES.contains(&addr) {
                    f.total_policy_modules.push(addr);
                }
                if ID_PAYEE_POLICIES.contains(&addr) {
                    f.id_payee_policy_modules.push(addr);
                }
                if GAS_POLICIES.contains(&addr) {
                    f.gas_policy_modules.push(addr);
                }
                if BRAKE_POLICIES.contains(&addr) {
                    f.brake_policy_modules.push(addr);
                }
                // The local test chain runs this build's contracts at these addresses
                // (the CLI's fixtures, held to the build by scripts/test-fixtures.py):
                // the policy there holds everything the current source does.
                if chain_id == 31337 {
                    for list in [
                        &mut f.payee_policy_modules,
                        &mut f.trading_policy_modules,
                        &mut f.id_policy_modules,
                        &mut f.shape_policy_modules,
                        &mut f.guardian_policy_modules,
                        &mut f.face_policy_modules,
                        &mut f.total_policy_modules,
                        &mut f.id_payee_policy_modules,
                        &mut f.gas_policy_modules,
                        &mut f.brake_policy_modules,
                    ] {
                        if !list.contains(&addr) {
                            list.push(addr);
                        }
                    }
                    // its code is the CLI's fixtures, whose hash this build does not hold (#304):
                    // the deployed instance's hash, known for this address, is not the local code's
                    // once the source has gone on from a deployment
                    f.carry_policy_modules.insert(addr, None);
                }
            }
            // A superseded policy that answers for an ended installation's counts stays a
            // predecessor (#287): a rotation off it names it, and the review knows its code.
            // No mandate is read on it: it is in no other list
            k if k.starts_with("agentPolicyV") => {
                if let Some((_, hash)) = CARRY_POLICIES.iter().find(|(a, _)| *a == addr) {
                    f.carry_policy_modules.insert(addr, Some(*hash));
                }
                // and one that answers for its guardian and its pauses too (#846)
                if BRAKE_POLICIES.contains(&addr) {
                    f.brake_policy_modules.push(addr);
                }
            }
            "p256Signer" => f.signer_modules.push(addr),
            // every validator of this project, current or superseded: each holds a key of the
            // accounts on it, and no mandate may name one as a target
            k if k.starts_with("p256Validator") => f.validator_modules.push(addr),
            "demoCounter" => f.demo_counter = Some(addr),
            // no `postOp`, so it cannot charge the account (§6.4); the current instance only
            "whitelistPaymaster" => f.sponsoring_paymasters.push(addr),
            // a superseded recovery validator takes over an account just the same
            k if k.starts_with("p256RecoveryValidator") => f.recovery_validators.push(addr),
            // and one whose key waits a delay the owner chose (#557): its install data carries it
            k if k.starts_with("timelockedP256RecoveryValidator") => {
                f.recovery_validators.push(addr);
                f.timelocked_recovery_validators.push(addr);
            }
            // it answers for vouchers under a mandate, holds no key and passes no operation (#673)
            k if k.starts_with("voucherValidator") => f.voucher_validators.push(addr),
            _ => {}
        }
    }
    if canonical {
        // The marks are of the instances on the file's own chain. build.rs has read these
        // bytes with the same rules, so a file that reaches here has marks that parse
        f.withdrawn = withdrawn_marks(json).unwrap_or_default();
        // a venue is known only where the deployments file names its decoder
        for (_, kind, decoder, name, code_hash, place, spender, spender_name, key) in VENUES.iter().filter(|v| v.0 == chain_id) {
            if map.get(*key).and_then(|v| v.as_str()).and_then(|s| s.parse::<Address>().ok()) != Some(*decoder) {
                continue;
            }
            // the decoder by its venue, the venue's own contract, then who takes the tokens: one
            // address at 1inch, whose router is both
            f.names.insert(*decoder, decoder_name(*kind, name));
            // The decoders it replaced on this chain were this venue's too, and are named after
            // it (#822): where the swap decoder is PancakeSwap's, the one before it was not Uniswap's
            for (earlier, value) in &map {
                let (Some((base, _, Some(version))), Some(at)) = (contract_key(earlier), value.as_str().and_then(|s| s.parse::<Address>().ok()))
                else {
                    continue;
                };
                if base == *key {
                    f.names.insert(at, superseded_name(&decoder_name(*kind, name), version));
                }
            }
            f.names.insert(*place, place_name(*kind, name));
            f.names.insert(*spender, spender_name.to_string());
            f.venues.insert(
                *decoder,
                Venue { name: name.to_string(), kind: *kind, code_hash: *code_hash, place: *place, spender: *spender },
            );
        }
        // a shape judge likewise, where the deployments file names it
        for (_, judge, code_hash, key) in SHAPE_JUDGES.iter().filter(|j| j.0 == chain_id) {
            if map.get(*key).and_then(|v| v.as_str()).and_then(|s| s.parse::<Address>().ok()) != Some(*judge) {
                continue;
            }
            f.names.insert(*judge, "SafeShapes".to_string());
            f.shape_judges.insert(
                *judge,
                ShapeJudge { name: "SafeShapes".to_string(), code_hash: *code_hash, reads: SAFE_SHAPES_READS.to_vec() },
            );
        }
        for (_, token, symbol, decimals, domain) in TOKENS.iter().filter(|t| t.0 == chain_id) {
            f.names.insert(*token, symbol.to_string());
            f.tokens.insert(*token, Token { symbol: symbol.to_string(), decimals: *decimals, domain: *domain });
            if WRAPPED_NATIVE.contains(&(chain_id, *token)) {
                f.wrapped_native.push(*token);
            }
        }
        f.native =
            NATIVE.iter().find(|n| n.0 == chain_id).map(|(_, symbol, token)| Native { symbol: symbol.to_string(), token: *token });
        // Circle's Gateway: its minter, the same address on the four test networks, and the chains
        // a route may go to (Circle's table of testnet contracts, read on 2026-12-18)
        if GATEWAY_TESTNETS.contains(&chain_id) {
            f.gateway_minters.push(GATEWAY_MINTER);
            f.names.insert(GATEWAY_MINTER, "Circle Gateway minter".to_string());
            f.gateway_domains = GATEWAY_DOMAINS.iter().map(|(d, name)| (*d, name.to_string())).collect();
        }
    }
    f
}

/// The test networks Circle's Gateway runs on, its minter there, and the
/// names of the chains by Circle's domain [Circle's table of testnet
/// contracts and the minter's code, read on 2026-12-18; on Arbitrum
/// Sepolia the wallet's and the minter's code and `domain()` 3, read on
/// 2026-12-19].
const GATEWAY_TESTNETS: [u64; 4] = [11155111, 84532, 5042002, 421614];
const GATEWAY_MINTER: Address = address!("0022222ABE238Cc2C7Bb1f21003F0a260052475B");
const GATEWAY_DOMAINS: [(u32, &str); 4] = [(0, "Sepolia"), (3, "Arbitrum Sepolia"), (6, "Base Sepolia"), (26, "Arc testnet")];

/// The keys of a deployments file the review names: `(key, display name,
/// whether superseded instances follow as key + "V<n>")`. A key that is not
/// here — a new kind of contract, or a suffix on a base that is not
/// versioned — is not a fact until someone adds it; a test accounts for
/// every key of the embedded file.
const CONTRACTS: &[(&str, &str, bool)] = &[
    ("agentPolicy", "AgentPolicy", true),
    ("p256Signer", "P256Signer", true),
    ("p256Validator", "P256Validator", true),
    ("p256RecoveryValidator", "P256RecoveryValidator", true),
    ("timelockedP256RecoveryValidator", "TimelockedP256RecoveryValidator", true),
    ("whitelistPaymaster", "WhitelistPaymaster", true),
    ("safeNonceAssert", "SafeNonceAssert", true),
    ("demoCounter", "demo counter", true),
    ("cowSwapDecoder", "CoW Swap order decoder", true),
    ("oneInchLimitOrderDecoder", "1inch limit order decoder", true),
    ("swapRouter02Decoder", "Uniswap swap decoder", true),
    ("safeShapes", "SafeShapes", true),
    // the policy's three fixed parts (#251): the policy runs them by DELEGATECALL, its
    // views and the reclaim of an x402 authorization through its fallback, and no
    // account installs any of them
    ("policyInstall", "AgentPolicy install code", true),
    ("policyViews", "AgentPolicy view code", true),
    ("policyRecords", "AgentPolicy records code", true),
    ("seaportBidDecoder", "Seaport bid decoder", true),
    ("gatewayIntentDecoder", "Circle Gateway intent decoder", true),
    ("jobEscrowDecoder", "job escrow decoder", true),
    ("x402ChannelDecoder", "x402 channels decoder", true),
    ("voucherValidator", "VoucherValidator", true),
    // a decoder of rules is one per contract, each under a key of its own
    ("callRulesAaveV3Pool", "Aave V3 pool rules decoder", false),
    ("callRulesCctpMessenger", "CCTP messenger rules decoder", false),
    ("callRulesCompoundV3Usdc", "Compound v3 USDC market rules decoder", false),
    ("callRulesUniswapV3Positions", "Uniswap v3 position manager rules decoder", false),
    ("callRulesUsycTeller", "USYC Teller rules decoder", false),
    ("entryPoint", "EntryPoint v0.7", false),
];

/// The entry of `CONTRACTS` a key of a deployments file belongs to: its base
/// key, its display name, and the version where the key is a superseded
/// instance's (`agentPolicyV5`: `5`). `None` for a key the review does not
/// name.
fn contract_key(key: &str) -> Option<(&'static str, &'static str, Option<&str>)> {
    CONTRACTS.iter().find_map(|(base, name, versioned)| {
        if key == *base {
            return Some((*base, *name, None));
        }
        let version = key.strip_prefix(base)?.strip_prefix('V')?;
        (*versioned && !version.is_empty() && version.bytes().all(|b| b.is_ascii_digit())).then_some((*base, *name, Some(version)))
    })
}

/// The name of a superseded instance: `AgentPolicy v5 (superseded)`.
fn superseded_name(name: &str, version: &str) -> String {
    format!("{name} v{version} (superseded)")
}

/// The display name for a key of a deployments file, and whether it is a
/// superseded version: `agentPolicyV5` → `AgentPolicy v5 (superseded)`.
/// `None` for a key the review does not name. A venue's decoder is named
/// after its venue where the facts of a chain are built (`from_deployments`),
/// its superseded versions with it.
fn contract_name(key: &str) -> Option<(String, bool)> {
    contract_key(key).map(|(_, name, version)| match version {
        Some(version) => (superseded_name(name, version), true),
        None => (name.to_string(), false),
    })
}

/// Whether `label` is a name this build gives to contracts and tokens it
/// verifies, with or without a version: a laptop's pin may not look like
/// one (§6.7), whatever address it is attached to.
pub fn is_build_name(label: &str) -> bool {
    let label = label.trim().to_ascii_lowercase();
    let label = label.strip_suffix(" (superseded)").unwrap_or(&label).trim_end();
    let base = match label.rsplit_once(" v") {
        Some((base, version)) if !version.is_empty() && version.bytes().all(|b| b.is_ascii_digit() || b == b'.') => base,
        _ => label,
    };
    let venue_names = VENUES.iter().flat_map(|v| [decoder_name(v.1, v.3), place_name(v.1, v.3), v.7.to_string()]);
    let names: Vec<String> = CONTRACTS.iter().map(|c| c.1.to_string()).chain(TOKENS.iter().map(|t| t.2.to_string())).chain(venue_names).collect();
    names.iter().any(|name| {
        let name = name.to_ascii_lowercase();
        name == label || name == base || name.rsplit_once(" v").is_some_and(|(n, _)| n == label || n == base)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Keys of the deployments file that are deliberately not facts: the
    /// chain id; an EOA; the Kernel implementation and factory and the
    /// staker in front of it (on Arc testnet ZeroDev's, replaced, is kept as
    /// `kernelFactoryStakerV1`), which no owner operation addresses — a name
    /// would only make value sent there look like a parameter instead of a
    /// payment; and the compiler settings the instances were built with,
    /// which are no addresses (issue #123); and the marks of withdrawn
    /// modules, read by `withdrawn_marks` (#316); and the least delay the
    /// recovery validator with a delay holds, a number of seconds (#588).
    const NOT_FACTS: &[&str] = &[
        "chainId", "paymasterOwner", "kernel", "kernelFactory", "kernelFactoryStaker", "kernelFactoryStakerV1", "solc", "evmVersion", "viaIR", "withdrawn",
        "timelockedP256RecoveryValidatorMinDelay",
    ];

    /// The table cannot lag the file silently: every key is either named or
    /// listed as not a fact, so a new kind of contract fails here until it
    /// is reviewed.
    /// #251: the local test chain knows its Safe judge at the fixture's
    /// address, with the code hash of the fixture's code, so that a Safe
    /// mandate pinning it is read there. The public test networks know the
    /// deployed one from `SHAPE_JUDGES` (tested above).
    #[cfg(feature = "test-chains")]
    #[test]
    fn the_local_chain_knows_its_safe_judge() {
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("../../../signer/crates/agent-signer/tests/fixtures/chain-code.json")).unwrap();
        let address: Address = fixture["contracts"]["safeShapes"]["address"].as_str().unwrap().parse().unwrap();
        let code = alloy_primitives::hex::decode(fixture["contracts"]["safeShapes"]["code"].as_str().unwrap()).unwrap();
        let local = for_chain(31337);
        let judge = &local.shape_judges[&address];
        assert_eq!(judge.code_hash, alloy_primitives::keccak256(&code));
        assert_eq!(judge.reads, SAFE_SHAPES_READS.to_vec());
        assert_eq!(local.shape_judges.len(), 1);
    }

    #[test]
    fn every_key_of_the_embedded_file_is_accounted_for() {
        for (file, chain) in [(BASE_SEPOLIA, 84532), (SEPOLIA, 11155111), (ARC_TESTNET, 5042002), (BSC_TESTNET, 97), (ARBITRUM_SEPOLIA, 421614)] {
            let map: BTreeMap<String, serde_json::Value> = serde_json::from_str(file).unwrap();
            assert_eq!(map["chainId"].as_u64(), Some(chain));
            for (key, value) in &map {
                if NOT_FACTS.contains(&key.as_str()) {
                    continue;
                }
                assert!(contract_name(key).is_some(), "deployments key {key:?} is neither named in facts.rs nor listed in NOT_FACTS");
                assert!(value.as_str().and_then(|s| s.parse::<Address>().ok()).is_some(), "{key}: not an address");
            }
        }
    }

    /// Sepolia: the current policy, CoW's venue and the two tokens of the
    /// first orders. The earlier policy instances there are named as
    /// superseded and read no mandate, and so is the first decoder.
    #[test]
    fn sepolia() {
        let f = for_chain(11155111);
        assert!(chains().contains(&11155111));
        let policy = address!("a644A43C5D1AdF2fa719A3eF4892751fFA8918f8");
        assert_eq!(f.names[&policy], "AgentPolicy");
        assert_eq!((&f.policy_modules, &f.payee_policy_modules, &f.trading_policy_modules), (&vec![policy], &vec![policy], &vec![policy]));
        let first = address!("5Cfa68d42e4245c9Ba71e6103D4E2D99F3E40b42");
        assert_eq!(f.names[&first], "AgentPolicy v1 (superseded)");
        assert!(!f.policy_modules.contains(&first) && !f.trading_policy_modules.contains(&first));
        let second = address!("b15700E18D058BF83f5d9D38b5407f214df5E410");
        assert_eq!(f.names[&second], "AgentPolicy v2 (superseded)");
        assert!(!f.policy_modules.contains(&second) && !f.trading_policy_modules.contains(&second) && !f.payee_policy_modules.contains(&second));
        // the trading instance of 2026-11-24, before the redeploy: named, and no longer read
        let third = address!("2511FF556aa1534676A34F9B715232917e04FE5e");
        assert_eq!(f.names[&third], "AgentPolicy v3 (superseded)");
        assert!(!f.policy_modules.contains(&third) && !f.trading_policy_modules.contains(&third) && !f.payee_policy_modules.contains(&third));
        // the instance of 2026-11-25, replaced the next day by the one with the batch rule of #206
        let fourth = address!("e52825D44396d72cA17adF0c0260d468e94F8C94");
        assert_eq!(f.names[&fourth], "AgentPolicy v4 (superseded)");
        for list in [&f.policy_modules, &f.payee_policy_modules, &f.trading_policy_modules, &f.id_policy_modules] {
            assert!(!list.contains(&fourth));
        }
        // the instance of 2026-11-26, replaced by the one that also judges calls
        let fifth = address!("530DD3C000b3939294072409834c4c4dd160BCd9");
        assert_eq!(f.names[&fifth], "AgentPolicy v5 (superseded)");
        for list in [&f.policy_modules, &f.payee_policy_modules, &f.trading_policy_modules, &f.id_policy_modules] {
            assert!(!list.contains(&fifth));
        }
        assert_eq!(f.signer_modules, vec![address!("De183670683619450b54123e5E922a8A59750493")]);
        assert_eq!(f.entry_point, Some(address!("0000000071727De22E5E9d8BAf0edAc6f37da032")));

        let decoder = address!("1b002dBb3E58f00de2de635B4A79D0B339F8495a");
        let (settlement, relayer) = (address!("9008D19f58AAbD9eD0D60971565AA8510560ab41"), address!("C92E8bdf79f0507f65a392b0ab4667716BFE0110"));
        // CoW Swap, 1inch, Uniswap, Seaport, Circle's Gateway, x402's channels, and rules for Aave V3's pool, CCTP's messenger, Compound's market and Uniswap's positions
        assert_eq!(f.venues.len(), 10);
        let v = &f.venues[&decoder];
        assert_eq!((v.name.as_str(), v.place, v.spender), ("CoW Swap", settlement, relayer));
        assert_eq!(v.code_hash, b256!("9166020f4b1f4d37e066ffe6176950cc34195645c2003779600bc0639211bb89"));
        assert_eq!(f.names[&decoder], "CoW Swap order decoder");
        // the first decoder is a name only: no venue is read through it
        let old_decoder = address!("085883DD35e12d32de2F4f9d8CeFBE663ffa7cB0");
        assert_eq!(f.names[&old_decoder], "CoW Swap order decoder v1 (superseded)");
        assert!(!f.venues.contains_key(&old_decoder));
        assert_eq!(f.names[&settlement], "CoW Swap settlement");
        assert_eq!(f.names[&relayer], "CoW Swap vault relayer");
        // the names a laptop's pin may not carry
        for reserved in ["CoW Swap settlement", "CoW Swap vault relayer", "CoW Swap order decoder", "WETH"] {
            assert!(is_build_name(reserved), "{reserved:?}");
        }

        let usdc_at = address!("1c7D4B196Cb0C7B01d743Fbc6116a902379C7238");
        let usdc = &f.tokens[&usdc_at];
        assert_eq!((usdc.symbol.as_str(), usdc.decimals), ("USDC", 6));
        use alloy_primitives::{keccak256, U256};
        use alloy_sol_types::SolValue;
        let domain = keccak256(
            (
                keccak256("EIP712Domain(string name,string version,uint256 chainId,address verifyingContract)"),
                keccak256("USDC"),
                keccak256("2"),
                U256::from(11155111),
                usdc_at,
            )
                .abi_encode(),
        );
        assert_eq!(usdc.domain, domain);
        let weth = &f.tokens[&address!("fFf9976782d46CC05630D1f6eBAb18b2324d6B14")];
        assert_eq!((weth.symbol.as_str(), weth.decimals, weth.domain), ("WETH", 18, B256::ZERO));
        // Sepolia's WETH is the chain's wrapped ether, and nothing else is; Base Sepolia has none
        assert_eq!(f.wrapped_native, vec![address!("fFf9976782d46CC05630D1f6eBAb18b2324d6B14")]);
        assert!(for_chain(84532).wrapped_native.is_empty());
    }

    /// Arc testnet (chain 5042002): the contracts of the other chains at the
    /// same addresses, its five venues, USDC as a token with its
    /// signing domain, and USDC as the gas token, with a gas cap of its own.
    #[test]
    fn arc_testnet_is_known_with_usdc_as_its_gas_token() {
        assert!(chains().contains(&5042002));
        let f = for_chain(5042002);
        let p = vec![CURRENT_POLICY];
        assert_eq!(f.names[&CURRENT_POLICY], "AgentPolicy");
        assert_eq!(
            (
                &f.policy_modules,
                &f.payee_policy_modules,
                &f.trading_policy_modules,
                &f.id_policy_modules
            ),
            (&p, &p, &p, &p)
        );
        assert_eq!(
            f.signer_modules,
            vec![address!("De183670683619450b54123e5E922a8A59750493")]
        );
        assert_eq!(
            f.sponsoring_paymasters,
            vec![address!("38Ee9954eF664b6B5CEA0106bba6392E0551410a")]
        );
        assert_eq!(
            f.recovery_validators,
            vec![
                address!("DfAc574bC734652BBbaf830A539f597BeD47Cbd0"),
                address!("b7a06e6c7B5cC9852578EF89f38d161C31218047"),
                address!("44fA0e3F00Cca36cb81fB66bb5941528a44A49c4"),
                address!("0fe27896f355Ff1116e0D4861C6fB94746AA14C4"),
                address!("197D696d5f8001ECFFA033B6c90f5Df5398290Be"),
                address!("3c7DcC103baEeaeBC43b648dB0484f0aC7D88860")
            ]
        );
        assert_eq!(
            f.timelocked_recovery_validators,
            vec![
                address!("197D696d5f8001ECFFA033B6c90f5Df5398290Be"),
                address!("3c7DcC103baEeaeBC43b648dB0484f0aC7D88860")
            ]
        );
        assert_eq!(
            f.entry_point,
            Some(address!("0000000071727De22E5E9d8BAf0edAc6f37da032"))
        );
        // five venues: the rules decoder for CCTP's messenger, the code that is on the other chains,
        // the one for USYC's Teller, Circle's Gateway (tests/gateway.rs), and the job escrow and the
        // payment channels (`the_job_escrow_and_the_channels_are_known_where_they_are_deployed`)
        let messenger = address!("8FE6B999Dc680CcFDD5Bf7EB0974218be2542DAA");
        let decoder = address!("C5135aC6A911B692173F2626dD57ff1D80d16F62");
        assert_eq!(f.venues.len(), 5);
        let v = &f.venues[&decoder];
        assert_eq!(
            (v.name.as_str(), v.kind, v.place, v.spender),
            ("CCTP messenger", VenueKind::CallRules, messenger, messenger)
        );
        assert_eq!(v.code_hash, for_chain(11155111).venues[&decoder].code_hash);
        assert_eq!(f.names[&decoder], "CCTP messenger rules decoder");
        let teller = address!("9fdF14c5B14173D74C08Af27AebFf39240dC105A");
        let usyc = address!("98E846cf22F0Cbe3485C633e44f0A04d67CC1438");
        let v = &f.venues[&usyc];
        assert_eq!((v.name.as_str(), v.kind, v.place, v.spender), ("USYC Teller", VenueKind::CallRules, teller, teller));
        assert_eq!(v.code_hash, b256!("d493f0f8975180cd1db63eb7b55ae0369b2fb1976946b4b7914b0dfe4d3cad90"));
        assert_eq!((f.names[&usyc].as_str(), f.names[&teller].as_str()), ("USYC Teller rules decoder", "USYC Teller"));
        // known on Arc testnet only: the other two chains' files name no such decoder
        assert!(!for_chain(84532).venues.contains_key(&usyc) && !for_chain(11155111).venues.contains_key(&usyc));
        // USDC: the token, with the domain its name and version give on this chain
        let usdc_at = address!("3600000000000000000000000000000000000000");
        let usdc = &f.tokens[&usdc_at];
        assert_eq!((usdc.symbol.as_str(), usdc.decimals), ("USDC", 6));
        use alloy_primitives::{keccak256, U256};
        use alloy_sol_types::SolValue;
        let domain = keccak256(
            (
                keccak256("EIP712Domain(string name,string version,uint256 chainId,address verifyingContract)"),
                keccak256("USDC"),
                keccak256("2"),
                U256::from(5042002),
                usdc_at,
            )
                .abi_encode(),
        );
        assert_eq!(usdc.domain, domain);
        // Circle's two other tokens there, each with the domain its name and version give
        for (at, symbol, decimals, name) in [
            (address!("89B50855Aa3bE2F677cD6303Cec089B5F319D72a"), "EURC", 6, "EURC"),
            (address!("f0C4a4CE82A5746AbAAd9425360Ab04fbBA432BF"), "cirBTC", 8, "Circle Wrapped Bitcoin"),
        ] {
            let t = &f.tokens[&at];
            assert_eq!((t.symbol.as_str(), t.decimals), (symbol, decimals));
            let domain = keccak256(
                (
                    keccak256("EIP712Domain(string name,string version,uint256 chainId,address verifyingContract)"),
                    keccak256(name),
                    keccak256("2"),
                    U256::from(5042002),
                    at,
                )
                    .abi_encode(),
            );
            assert_eq!(t.domain, domain, "{symbol}");
            assert!(is_build_name(symbol));
        }
        // and the gas token: named on the screen, the same balance as the token
        assert_eq!(f.native_symbol(), "USDC");
        assert_eq!(f.native.as_ref().and_then(|n| n.token), Some(usdc_at));
        assert!(f.wrapped_native.is_empty());
        // a mandate's install came to 0.83 USDC there at a high fee: the default cap is 3, and 0.005 of ether elsewhere
        assert_eq!(default_gas_cap_wei(5042002), 3_000_000_000_000_000_000);
        for chain in [84532, 11155111, 31337, 1] {
            assert_eq!(
                default_gas_cap_wei(chain),
                crate::review::DEFAULT_GAS_CAP_WEI,
                "{chain}"
            );
            assert_eq!(for_chain(chain).native_symbol(), "ETH", "{chain}");
        }
        assert_eq!(
            crate::review::EnrolledAccount::new(5042002, Address::ZERO, Address::ZERO).gas_cap_wei,
            3_000_000_000_000_000_000
        );
    }

    /// The current policy on the three chains with a history:
    /// the same address, the one module the review reads, with shape judges, a
    /// guardian, the native face, totals over a mandate's life (#470), payee
    /// lists per id and a ceiling on the price per gas (#514); it answers for
    /// an ended installation's counts, known with its code hash (#287, #304);
    /// `SafeShapes` known with the code hash read from each chain; the
    /// policy's three parts named and never a module (#251). The policy of
    /// 2026-12-31 that it replaced, and that one's install and records code,
    /// are named as superseded (its view code is the current policy's too),
    /// and no mandate is read on it; it stays a predecessor with its own code
    /// hash, so that a rotation off it carries its counts, and so do the
    /// policies of 2026-12-24, of 2026-12-22, of 2026-12-18, of 2026-12-17
    /// and of 2026-12-03 before it. The divided policy of 2026-11-28 before those is
    /// no predecessor.
    #[test]
    fn the_current_policy_and_its_judge_are_known_on_the_three_chains() {
        let policy = address!("a644A43C5D1AdF2fa719A3eF4892751fFA8918f8");
        let parts = [
            (address!("F85106135c2becaE384C19677927099beC784B7b"), "AgentPolicy install code"),
            (address!("c68dDe069E874E59d4d05a3FB107F1e593d67c7b"), "AgentPolicy view code"),
            (address!("B057b23cd583D79B44205454533c847FaF17fbD3"), "AgentPolicy records code"),
        ];
        let judge = address!("CAa4Cfcf96fF2069d4A158C5df625963854dBD14");
        let replaced = address!("21DD7663E60edbf40d8EE6C7c0f77F821F8174f3");
        let of_20261224 = address!("6C7D35414A2A3Fa1e7C3aa2AeB8f060bed52FF37");
        let replaced_parts = [
            (address!("505E7d9Cd593995F97830be300E71F719d5397EB"), "AgentPolicy install code v6 (superseded)"),
            (address!("C9DBE8adb0B4b99Fe466e8cBeF34cAf31Ac1812F"), "AgentPolicy records code v3 (superseded)"),
            (address!("33Ea6608713c08197CD604008eFBF11f6399253E"), "AgentPolicy install code v5 (superseded)"),
            (address!("E0A2D6Dc64b9DEE5C4FE23e45Ff51ABd56c8c660"), "AgentPolicy view code v1 (superseded)"),
            (address!("931204F9968676DcBd6F458eBb31b24CCb4bE1F4"), "AgentPolicy records code v2 (superseded)"),
        ];
        let of_20261222 = address!("7F6a41092352164d66F0be0D0a5Da7e8df56CD17");
        let of_20261222_records = address!("Bd9882aDC5dacF0c7B4B7aC1a19cE0fceD7dd008");
        let of_20261218 = address!("1fCc37F0227046d939cccb04D7Fb89C1774603B4");
        let of_20261218_install = address!("daf2F1FE1793A7c551F09dCe6b9731A99c90913b");
        let of_20261217 = address!("0cE01e5dC94cCa22db64D9c846ccfb9a5F4B35Aa");
        let of_20261203 = address!("A093527dD217A4BA397D611F3c3F161358fEEC9c");
        let before_that = address!("B9028D3f62B18c2673e7139D7beCa63Dbd5c9cdF");
        // the versioned name of the replaced policy on each chain; those before it count down from there
        for (chain, version) in [(84532, 20), (11155111, 13), (5042002, 8)] {
            let f = for_chain(chain);
            assert_eq!(f.names[&policy], "AgentPolicy", "{chain}");
            for list in [
                &f.policy_modules,
                &f.payee_policy_modules,
                &f.trading_policy_modules,
                &f.id_policy_modules,
                &f.shape_policy_modules,
                &f.guardian_policy_modules,
                &f.face_policy_modules,
                &f.total_policy_modules,
                &f.id_payee_policy_modules,
                &f.gas_policy_modules,
            ] {
                assert_eq!(list, &vec![policy], "{chain}");
            }
            // Each answers for an ended installation, and a mandate must pin this code for it
            // (#287, #304): the current policy, and the six before it as predecessors
            assert_eq!(
                f.carry_policy_modules,
                BTreeMap::from([
                    (policy, Some(b256!("1df307c45b3999d8e7e7726d5cc2ef85d4e37bc60711a655c6381f08e9473599"))),
                    (replaced, Some(b256!("4bbb5759e8abb8da14bfc985f01d7f56dab438b6c689e917f5f1135a6a65c3c5"))),
                    (of_20261224, Some(b256!("c272c8f29659e782f17b8491e1f755b7000351073831ccd0ca7c68c7d6d05c54"))),
                    (of_20261222, Some(b256!("86b563c16ae26ccba9f340632a06e357a0e7e87e987950ecdbb42943146bc289"))),
                    (of_20261218, Some(b256!("d5db1d6ce1ad43fef4de69de6074a064a8f2e53c216c3f23994acde5a11a2f73"))),
                    (of_20261217, Some(b256!("d71d4d32001a03d77cadbb3884419a03584b92666f6d0ff9182114665cd584a2"))),
                    (of_20261203, Some(b256!("0216e9659b491254189203b180883fbeb70923758f428505aa9e8fe2e4dd73db"))),
                ]),
                "{chain}"
            );
            // no instance on a test network carries a guardian and the pauses itself yet (#846)
            assert!(f.brake_policy_modules.is_empty(), "{chain}");
            assert_eq!(f.names[&judge], "SafeShapes", "{chain}");
            let j = &f.shape_judges[&judge];
            assert_eq!(j.code_hash, b256!("207ed8b8691dcbe2de023cf786e4a1bf28d2e59f863e13e5eef7dd38e8af5133"), "{chain}");
            assert_eq!(j.reads, SAFE_SHAPES_READS.to_vec(), "{chain}");
            assert_eq!(f.shape_judges.len(), 1, "{chain}");
            for (part, name) in parts {
                assert_eq!(f.names[&part], name, "{chain}");
                assert!(!f.policy_modules.contains(&part) && !f.carry_policy_modules.contains_key(&part), "{chain}: {name}");
            }
            for (part, name) in replaced_parts {
                assert_eq!(f.names[&part], name, "{chain}");
                assert!(!f.policy_modules.contains(&part) && !f.carry_policy_modules.contains_key(&part), "{chain}: {name}");
            }
            // the policy of 2026-12-22 ran the install and view code of the one after it, with records code of its own
            assert_eq!(f.names[&of_20261222_records], "AgentPolicy records code v1 (superseded)", "{chain}");
            assert_eq!(f.names[&of_20261218_install], "AgentPolicy install code v4 (superseded)", "{chain}");
            for (back, instance) in [replaced, of_20261224, of_20261222, of_20261218, of_20261217, of_20261203, before_that].into_iter().enumerate() {
                assert_eq!(f.names[&instance], format!("AgentPolicy v{} (superseded)", version - back), "{chain}");
            }
            assert!(!f.carry_policy_modules.contains_key(&before_that), "{chain}");
        }
        // A superseded policy is a predecessor only with its entry in `CARRY_POLICIES`, and
        // never on the local test chain, whose file is another chain's and whose code is the fixtures'
        let mut file: BTreeMap<String, serde_json::Value> = serde_json::from_str(BASE_SEPOLIA).unwrap();
        file.insert("agentPolicyV15".to_string(), serde_json::json!("0x0000000000000000000000000000000000000001"));
        file.insert("agentPolicyV16".to_string(), serde_json::json!("0x0000000000000000000000000000000000000002"));
        file.insert("agentPolicyV17".to_string(), serde_json::json!("0x0000000000000000000000000000000000000003"));
        file.insert("agentPolicyV18".to_string(), serde_json::json!("0x0000000000000000000000000000000000000004"));
        file.insert("agentPolicyV19".to_string(), serde_json::json!("0x0000000000000000000000000000000000000005"));
        file.insert("agentPolicyV20".to_string(), serde_json::json!("0x0000000000000000000000000000000000000006"));
        let f = from_deployments(&serde_json::to_string(&file).unwrap(), 84532, true);
        assert_eq!(f.carry_policy_modules.keys().copied().collect::<Vec<_>>(), vec![policy]);
        let f = from_deployments(BASE_SEPOLIA, 31337, false);
        assert_eq!(f.carry_policy_modules, BTreeMap::from([(policy, None)]));
        // the local test chain runs this build's policy, which carries them
        assert_eq!(f.brake_policy_modules, vec![policy]);
        // a judge the deployments file does not name at that address is not known
        let mut other = BTreeMap::new();
        other.insert("safeShapes".to_string(), serde_json::json!("0x0000000000000000000000000000000000000001"));
        let f = from_deployments(&serde_json::to_string(&other).unwrap(), 84532, true);
        assert!(f.shape_judges.is_empty());
    }

    /// Sepolia's two decoders of rules of 2026-11-27 for a live run of two
    /// recipes: Compound v3's USDC market and Uniswap v3's position manager.
    #[test]
    fn sepolia_knows_the_rules_decoders_of_the_recipes() {
        let f = for_chain(11155111);
        for (decoder, name, place) in [
            (
                address!("467b0caE921ceEaf64D832eFD242A2260e057E60"),
                "Compound v3 USDC market",
                address!("Aec1F48e02Cfb822Be958B68C7957156EB3F0b6e"),
            ),
            (
                address!("1CC3c09765f4867e440Dd9b7F61c227E2338e254"),
                "Uniswap v3 position manager",
                address!("1238536071E1c677A632429e3655c799b22cDA52"),
            ),
        ] {
            let v = &f.venues[&decoder];
            assert_eq!(
                (v.name.as_str(), v.kind, v.place, v.spender),
                (name, VenueKind::CallRules, place, place)
            );
            assert_eq!(f.names[&decoder], format!("{name} rules decoder"));
            assert_eq!(f.names[&place], name);
            assert!(is_build_name(name), "{name}");
            // not on the other chains
            assert!(!for_chain(84532).venues.contains_key(&decoder));
            assert!(!for_chain(5042002).venues.contains_key(&decoder));
        }
    }

    /// The two venues that came with the redeploy of 2026-12-31: the job escrow
    /// of ERC-8183, on Arc testnet alone, and payment channels at x402's
    /// escrow, on the four chains with a USDC of Circle's. Each is paid in
    /// that USDC and named by its decoder, the contract that holds the money
    /// and, for the channels, the one that takes it. No name of theirs is one
    /// a laptop's pin may carry.
    #[test]
    fn the_job_escrow_and_the_channels_are_known_where_they_are_deployed() {
        let jobs = address!("63C043e2C40E708a92277c080E86Bdd327fa5596");
        let escrow = address!("0747EEf0706327138c69792bF28Cd525089e4583");
        let f = for_chain(5042002);
        let v = &f.venues[&jobs];
        let paid_in = address!("3600000000000000000000000000000000000000");
        assert_eq!((v.name.as_str(), v.kind, v.place, v.spender), ("job escrow", VenueKind::JobEscrow { paid_in }, escrow, escrow));
        assert_eq!((f.names[&jobs].as_str(), f.names[&escrow].as_str()), ("job escrow decoder", "job escrow contract"));
        assert!(f.tokens.contains_key(&paid_in));
        for chain in [84532, 11155111, 97, 421614] {
            assert!(for_chain(chain).venues.values().all(|v| !matches!(v.kind, VenueKind::JobEscrow { .. })), "{chain}");
        }

        let (escrow, collector) = (address!("4020074e9dF2ce1deE5A9C1b5c3f541D02a10003"), address!("4020806089470a89826cB9fB1f4059150b550004"));
        for (chain, decoder, paid_in) in [
            (84532, address!("7e20036d0fA06E975AF51a729f2C7370f61029e3"), address!("036CbD53842c5426634e7929541eC2318f3dCF7e")),
            (11155111, address!("83e9DB23711e90A011eB02730953523b187c4e6E"), address!("1c7D4B196Cb0C7B01d743Fbc6116a902379C7238")),
            (5042002, address!("868dF070c2BC1a4B5597402eD7934f89c0Ae0bf0"), address!("3600000000000000000000000000000000000000")),
            (421614, address!("4BccdFaFcb0BFdAD715883E20A60Ab992dD247ed"), address!("75faf114eafb1BDbe2F0316DF893fd58CE46AA4d")),
        ] {
            let f = for_chain(chain);
            let v = &f.venues[&decoder];
            assert_eq!((v.name.as_str(), v.kind, v.place, v.spender), ("x402 channels", VenueKind::X402Channels { paid_in }, escrow, collector), "{chain}");
            assert_eq!(f.tokens[&paid_in].symbol, "USDC", "{chain}");
            assert_eq!(
                [f.names[&decoder].as_str(), f.names[&escrow].as_str(), f.names[&collector].as_str()],
                ["x402 channels decoder", "x402 channels escrow", "x402 channels collector"],
                "{chain}"
            );
        }
        assert!(for_chain(97).venues.values().all(|v| !matches!(v.kind, VenueKind::X402Channels { .. })));
        for reserved in ["job escrow decoder", "job escrow contract", "x402 channels decoder", "x402 channels escrow", "x402 channels collector"] {
            assert!(is_build_name(reserved), "{reserved:?}");
        }
    }

    /// The redeploys of 2026-11-25 and 2026-11-27 (the policy from
    /// `b11adb7cf2dcb2660b4c93c81c62f8945e246706`): on both
    /// chains the current policy is read with every feature, CoW's venue is
    /// known with that chain's decoder code, and each instance it replaced
    /// is named under its versioned key as superseded.
    #[test]
    fn the_redeployed_contracts_are_current_on_both_chains() {
        let decoder = address!("1b002dBb3E58f00de2de635B4A79D0B339F8495a");
        let mut hashes = Vec::new();
        for chain in [84532, 11155111] {
            let f = for_chain(chain);
            let p = vec![CURRENT_POLICY];
            assert_eq!(f.names[&CURRENT_POLICY], "AgentPolicy", "{chain}");
            assert_eq!((&f.policy_modules, &f.payee_policy_modules, &f.trading_policy_modules), (&p, &p, &p), "{chain}");
            assert_eq!(f.id_policy_modules, p, "{chain}: the first instance with limits per ERC-6909 id");
            assert_eq!(f.signer_modules, vec![address!("De183670683619450b54123e5E922a8A59750493")], "{chain}");
            assert_eq!(f.demo_counter, Some(address!("8BD66c1d311Dd290565D20f4e99d7CFD6B7E70F3")), "{chain}");
            assert_eq!(f.sponsoring_paymasters, vec![address!("38Ee9954eF664b6B5CEA0106bba6392E0551410a")], "{chain}");
            // the current recovery validators, and those they replaced, which take over an account just the same
            for recovery in [
                address!("DfAc574bC734652BBbaf830A539f597BeD47Cbd0"),
                address!("197D696d5f8001ECFFA033B6c90f5Df5398290Be"),
                address!("44fA0e3F00Cca36cb81fB66bb5941528a44A49c4"),
                address!("3c7DcC103baEeaeBC43b648dB0484f0aC7D88860"),
                address!("b7a06e6c7B5cC9852578EF89f38d161C31218047"),
            ] {
                assert!(f.recovery_validators.contains(&recovery), "{chain}");
            }
            assert_eq!(
                f.timelocked_recovery_validators,
                vec![address!("197D696d5f8001ECFFA033B6c90f5Df5398290Be"), address!("3c7DcC103baEeaeBC43b648dB0484f0aC7D88860")],
                "{chain}"
            );
            for (addr, name) in [
                (address!("b273D9a23DaAa333E64db1ab19777E10bAC621D1"), "P256Validator"),
                (address!("DfAc574bC734652BBbaf830A539f597BeD47Cbd0"), "P256RecoveryValidator"),
                (address!("197D696d5f8001ECFFA033B6c90f5Df5398290Be"), "TimelockedP256RecoveryValidator"),
                (address!("1Ae2E92D00Ec0520dBbF9f6e20bc18C9B9CefCD0"), "SafeNonceAssert"),
                (decoder, "CoW Swap order decoder"),
            ] {
                assert_eq!(f.names[&addr], name, "{chain}");
            }
            let v = &f.venues[&decoder];
            assert_eq!((v.name.as_str(), v.place), ("CoW Swap", address!("9008D19f58AAbD9eD0D60971565AA8510560ab41")), "{chain}");
            hashes.push(v.code_hash);
        }
        // the decoder keeps the settlement's domain separator, which names the chain
        assert_ne!(hashes[0], hashes[1]);

        // the venues of 2026-11-27: each known by its decoder, with its kind, its contract and its spender
        let router = address!("111111125421cA6dc452d289314280a0f8842A65");
        let messenger = address!("8FE6B999Dc680CcFDD5Bf7EB0974218be2542DAA");
        for (chain, swap_decoder, swap_router, pool_decoder, pool) in [
            (
                84532,
                address!("6fcc3076ae3A61fD5861a286f922B2b44407eE98"),
                address!("94cC0AaC535CCDB3C01d6787D6413C739ae12bc4"),
                address!("14b82e2cBF35926B6221d008e5A89DB1BD5D4887"),
                address!("8bAB6d1b75f19e9eD9fCe8b9BD338844fF79aE27"),
            ),
            (
                11155111,
                address!("B8dfb83c6d218E01479A6e85AC4476E2127F2da7"),
                address!("3bFA4769FB09eefC5a80d6E87c3B9C650f7Ae48E"),
                address!("112b620C87A7C4b9f53566dD422f20704140dbfe"),
                address!("6Ae43d3271ff6888e7Fc43Fd7321a503ff738951"),
            ),
        ] {
            let f = for_chain(chain);
            let known = |decoder: Address| {
                let v = &f.venues[&decoder];
                (v.name.clone(), v.kind, v.place, v.spender)
            };
            let limit = address!("9bDa51b71b09422521973d2cddaa1502871E4cFf");
            assert_eq!(known(limit), ("1inch".to_string(), VenueKind::OneInchLimitOrder, router, router), "{chain}");
            assert_eq!(known(swap_decoder), ("Uniswap".to_string(), VenueKind::SwapRouter02, swap_router, swap_router), "{chain}");
            assert_eq!(known(pool_decoder), ("Aave V3 pool".to_string(), VenueKind::CallRules, pool, pool), "{chain}");
            let cctp = address!("C5135aC6A911B692173F2626dD57ff1D80d16F62");
            assert_eq!(known(cctp), ("CCTP messenger".to_string(), VenueKind::CallRules, messenger, messenger), "{chain}");
            for (addr, name) in [
                (limit, "1inch limit order decoder"),
                (swap_decoder, "Uniswap swap decoder"),
                (pool_decoder, "Aave V3 pool rules decoder"),
                (cctp, "CCTP messenger rules decoder"),
                (router, "1inch router"),
                (swap_router, "Uniswap router"),
                (pool, "Aave V3 pool"),
                (messenger, "CCTP messenger"),
            ] {
                assert_eq!(f.names[&addr], name, "{chain} {addr}");
            }
            // Seaport's bid decoder: Seaport is the venue's contract, its conduit takes the tokens
            let seaport = address!("D15ebf123367FCa1fdb97034d2f18E3DA5108DD7");
            let (market, conduit) =
                (address!("0000000000000068F116a894984e2DB1123eB395"), address!("1E0049783F008A0085193E00003D00cd54003c71"));
            assert_eq!(known(seaport), ("Seaport".to_string(), VenueKind::SeaportBid, market, conduit), "{chain}");
            for (addr, name) in [(seaport, "Seaport bid decoder"), (market, "Seaport"), (conduit, "Seaport conduit")] {
                assert_eq!(f.names[&addr], name, "{chain} {addr}");
            }
            // Sepolia has two decoders of rules more, for the recipes run there; both chains
            // have Circle's Gateway (tests/gateway.rs) and x402's channels
            assert_eq!(f.venues.len(), if chain == 11155111 { 10 } else { 8 }, "{chain}");
        }
        // one decoder's code is the same on both chains only where nothing in it names the chain
        let code = |chain: u64, decoder: Address| for_chain(chain).venues[&decoder].code_hash;
        let (limit, cctp) = (address!("9bDa51b71b09422521973d2cddaa1502871E4cFf"), address!("C5135aC6A911B692173F2626dD57ff1D80d16F62"));
        assert_ne!(code(84532, limit), code(11155111, limit), "1inch's domain separator names the chain");
        let seaport = address!("D15ebf123367FCa1fdb97034d2f18E3DA5108DD7");
        assert_ne!(code(84532, seaport), code(11155111, seaport), "and so does Seaport's");
        assert_eq!(code(84532, cctp), code(11155111, cctp), "the messenger is at one address on both");

        // what the redeploy replaced keeps its address under the next versioned name
        let superseded = [
            (84532, address!("12b7E79974CC4F4181a40Aa11f9d3170018ae0E2"), "AgentPolicy v9 (superseded)"),
            (84532, address!("530DD3C000b3939294072409834c4c4dd160BCd9"), "AgentPolicy v12 (superseded)"),
            (11155111, address!("530DD3C000b3939294072409834c4c4dd160BCd9"), "AgentPolicy v5 (superseded)"),
            (84532, address!("dA4cd5c37a5B888826A7A9e09dF6A9033A1550c2"), "P256Validator v2 (superseded)"),
            (84532, address!("63dd80Fc5E109A44fd179F85050487E02c5e6958"), "P256RecoveryValidator v2 (superseded)"),
            (84532, address!("a19e6061b1C193573e5fe46c39363FfDd5CCA22E"), "P256Signer v2 (superseded)"),
            (84532, address!("9b6f7A83e10F3360af6B34F672c0AC5295f72d63"), "P256Validator v3 (superseded)"),
            (84532, address!("b7a06e6c7B5cC9852578EF89f38d161C31218047"), "P256RecoveryValidator v3 (superseded)"),
            (84532, address!("d88d25Ca3e042A28893781935756ee90Bc2d2769"), "P256Signer v3 (superseded)"),
            (84532, address!("C14AbFF54D40f4DAf665391E0B7079bd53EB8279"), "SafeNonceAssert v1 (superseded)"),
            (84532, address!("50Ab706dA586895D5775a1e51DcF1a66eAaAE001"), "WhitelistPaymaster v2 (superseded)"),
            (84532, address!("D2Adc331B867435b82Ceba1D4f7f715eeF9FdbC1"), "demo counter v1 (superseded)"),
            (11155111, address!("2511FF556aa1534676A34F9B715232917e04FE5e"), "AgentPolicy v3 (superseded)"),
            (11155111, address!("dA4cd5c37a5B888826A7A9e09dF6A9033A1550c2"), "P256Validator v1 (superseded)"),
            (11155111, address!("63dd80Fc5E109A44fd179F85050487E02c5e6958"), "P256RecoveryValidator v1 (superseded)"),
            (11155111, address!("a19e6061b1C193573e5fe46c39363FfDd5CCA22E"), "P256Signer v1 (superseded)"),
            (11155111, address!("9b6f7A83e10F3360af6B34F672c0AC5295f72d63"), "P256Validator v2 (superseded)"),
            (11155111, address!("b7a06e6c7B5cC9852578EF89f38d161C31218047"), "P256RecoveryValidator v2 (superseded)"),
            (11155111, address!("d88d25Ca3e042A28893781935756ee90Bc2d2769"), "P256Signer v2 (superseded)"),
            (11155111, address!("C14AbFF54D40f4DAf665391E0B7079bd53EB8279"), "SafeNonceAssert v1 (superseded)"),
            (11155111, address!("50Ab706dA586895D5775a1e51DcF1a66eAaAE001"), "WhitelistPaymaster v1 (superseded)"),
            (11155111, address!("0F5912777DFd7E385c1896b68885d1CC229DF559"), "demo counter v1 (superseded)"),
            (11155111, address!("085883DD35e12d32de2F4f9d8CeFBE663ffa7cB0"), "CoW Swap order decoder v1 (superseded)"),
        ];
        for (chain, addr, name) in superseded {
            let f = for_chain(chain);
            assert_eq!(f.names[&addr], name, "{chain} {addr}");
            // a superseded module is a name, never a module the build reads, sponsors with or counts on
            assert!(!f.policy_modules.contains(&addr) && !f.signer_modules.contains(&addr), "{chain} {addr}");
            assert!(!f.sponsoring_paymasters.contains(&addr) && f.demo_counter != Some(addr) && !f.venues.contains_key(&addr), "{chain} {addr}");
        }
    }

    #[test]
    fn names_follow_the_table_and_only_listed_bases_have_versions() {
        assert_eq!(contract_name("agentPolicy"), Some(("AgentPolicy".to_string(), false)));
        assert_eq!(contract_name("agentPolicyV12"), Some(("AgentPolicy v12 (superseded)".to_string(), true)));
        assert_eq!(contract_name("p256RecoveryValidatorV1"), Some(("P256RecoveryValidator v1 (superseded)".to_string(), true)));
        // every contract a redeploy replaces is kept under a versioned name (Deploy.s.sol)
        for (key, name) in [
            ("safeNonceAssertV1", "SafeNonceAssert v1 (superseded)"),
            ("demoCounterV1", "demo counter v1 (superseded)"),
            ("cowSwapDecoderV1", "CoW Swap order decoder v1 (superseded)"),
            ("oneInchLimitOrderDecoderV1", "1inch limit order decoder v1 (superseded)"),
            ("swapRouter02DecoderV1", "Uniswap swap decoder v1 (superseded)"),
            ("seaportBidDecoderV1", "Seaport bid decoder v1 (superseded)"),
            ("whitelistPaymasterV2", "WhitelistPaymaster v2 (superseded)"),
            ("p256ValidatorV2", "P256Validator v2 (superseded)"),
            ("p256SignerV2", "P256Signer v2 (superseded)"),
            ("p256RecoveryValidatorV2", "P256RecoveryValidator v2 (superseded)"),
        ] {
            assert_eq!(contract_name(key), Some((name.to_string(), true)), "{key}");
        }
        // a suffix on a base that is not versioned, a version that is not a number, an unknown base
        assert_eq!(contract_name("entryPointV07"), None);
        assert_eq!(contract_name("demoCounterVx"), None);
        assert_eq!(contract_name("agentPolicyV"), None);
        assert_eq!(contract_name("agentPolicyVx"), None);
        assert_eq!(contract_name("usdcV2"), None);
        // a decoder of rules has a key of its own and no versions under it; another contract's rules are not named
        assert_eq!(contract_name("callRulesAaveV3Pool"), Some(("Aave V3 pool rules decoder".to_string(), false)));
        assert_eq!(contract_name("callRulesAaveV3PoolV1"), None);
        assert_eq!(contract_name("callRulesSomethingElse"), None);
        // USYC's Teller on Arc testnet: the key its decoder is recorded under
        assert_eq!(contract_name("callRulesUsycTeller"), Some(("USYC Teller rules decoder".to_string(), false)));
        // the names a laptop's pin may not carry
        for reserved in ["AgentPolicy", "agentpolicy", " P256Validator ", "P256Validator v1", "AgentPolicy v6 (superseded)", "demo counter", "USDC", "EntryPoint", "EntryPoint v0.7", "1inch router", "Uniswap router", "Aave V3 pool", "CCTP messenger", "Seaport bid decoder"] {
            assert!(is_build_name(reserved), "{reserved:?}");
        }
        for free in ["policy module (config)", "my vault", "AgentPolicy2", "paymaster (config)", "counter"] {
            assert!(!is_build_name(free), "{free:?}");
        }
    }

    #[test]
    fn base_sepolia() {
        let f = for_chain(84532);
        let policy = address!("a644A43C5D1AdF2fa719A3eF4892751fFA8918f8");
        let signer = address!("De183670683619450b54123e5E922a8A59750493");
        assert_eq!(f.names[&policy], "AgentPolicy");
        assert_eq!((&f.policy_modules, &f.signer_modules), (&vec![policy], &vec![signer]), "the current policy and signer only, each in its slot");
        // superseded versions are named as such and are not readable modules
        let v6 = address!("8347dBC3d7A71DAFDeED5975ce85638494865F73");
        assert_eq!(f.names[&v6], "AgentPolicy v6 (superseded)");
        assert!(!f.policy_modules.contains(&v6));
        // the instance before payee lists: named, superseded, and not one that enforces lists
        let v7 = address!("dd544A6F0220778Fff16F51B468656e73E32ae85");
        assert_eq!(f.names[&v7], "AgentPolicy v7 (superseded)");
        assert!(!f.policy_modules.contains(&v7));
        // the first instance with payee lists, before the storage layout of #83
        let v8 = address!("2E6F47B2F3d0F3E6071eCdBc0b445a2B26d23D95");
        assert_eq!(f.names[&v8], "AgentPolicy v8 (superseded)");
        assert!(!f.policy_modules.contains(&v8));
        // the payee instance of 2026-11-21, before the redeploy
        let v9 = address!("12b7E79974CC4F4181a40Aa11f9d3170018ae0E2");
        assert_eq!(f.names[&v9], "AgentPolicy v9 (superseded)");
        assert!(!f.policy_modules.contains(&v9));
        // the instance of 772e8f1, which carries #190 and was replaced the same day: named, and read by nothing
        let v10 = address!("6b8F14421007FC49251F6B2d48071795A077B2D8");
        assert_eq!(f.names[&v10], "AgentPolicy v10 (superseded)");
        for list in [&f.policy_modules, &f.payee_policy_modules, &f.trading_policy_modules, &f.id_policy_modules] {
            assert!(!list.contains(&v10));
        }
        // the instance of 60e773b, replaced by the one with the batch rule of #206: named, and read by nothing
        let v11 = address!("e52825D44396d72cA17adF0c0260d468e94F8C94");
        assert_eq!(f.names[&v11], "AgentPolicy v11 (superseded)");
        for list in [&f.policy_modules, &f.payee_policy_modules, &f.trading_policy_modules, &f.id_policy_modules] {
            assert!(!list.contains(&v11));
        }
        // the instance of e48b93e, replaced by the one that also judges calls: named, and read by nothing
        let v12 = address!("530DD3C000b3939294072409834c4c4dd160BCd9");
        assert_eq!(f.names[&v12], "AgentPolicy v12 (superseded)");
        for list in [&f.policy_modules, &f.payee_policy_modules, &f.trading_policy_modules, &f.id_policy_modules] {
            assert!(!list.contains(&v12));
        }
        // the instance of b11adb7, replaced by the divided policy: named, and read by nothing
        let v13 = address!("dA16ba0d5C8aC6D5599A444c1e1e3bCD6c97c0C6");
        assert_eq!(f.names[&v13], "AgentPolicy v13 (superseded)");
        for list in [&f.policy_modules, &f.payee_policy_modules, &f.trading_policy_modules, &f.id_policy_modules] {
            assert!(!list.contains(&v13));
        }
        assert_eq!(f.payee_policy_modules, vec![policy]);
        assert_eq!(f.names[&address!("68544284bfDbbd6bDB9F6A1D80D05C387015daA9")], "P256Signer v1 (superseded)");
        // every recovery validator can take over, the superseded ones and those with a delay too;
        // only the current paymaster sponsors
        assert_eq!(f.recovery_validators.len(), 8);
        assert_eq!(f.sponsoring_paymasters, vec![address!("38Ee9954eF664b6B5CEA0106bba6392E0551410a")]);
        assert_eq!(f.demo_counter, Some(address!("8BD66c1d311Dd290565D20f4e99d7CFD6B7E70F3")));
        // an EOA is not a named contract; the EntryPoint is a checked fact, not a name
        assert!(!f.names.contains_key(&address!("52370eE170c0E2767B32687166791973a0dE7966")));
        let entry = address!("0000000071727De22E5E9d8BAf0edAc6f37da032");
        assert_eq!(f.entry_point, Some(entry));
        assert!(!f.names.contains_key(&entry) && !f.names.contains_key(&address!("d6CEDDe84be40893d153Be9d467CD6aD37875b28")));
        let usdc = &f.tokens[&address!("036CbD53842c5426634e7929541eC2318f3dCF7e")];
        assert_eq!((usdc.symbol.as_str(), usdc.decimals), ("USDC", 6));
        // the embedded domain is the EIP-712 domain of (name "USDC", version "2", this chain, this address)
        use alloy_primitives::{keccak256, U256};
        use alloy_sol_types::SolValue;
        let domain = keccak256(
            (
                keccak256("EIP712Domain(string name,string version,uint256 chainId,address verifyingContract)"),
                keccak256("USDC"),
                keccak256("2"),
                U256::from(84532),
                address!("036CbD53842c5426634e7929541eC2318f3dCF7e"),
            )
                .abi_encode(),
        );
        assert_eq!(usdc.domain, domain);
    }

    #[test]
    fn unknown_chains_have_no_facts_and_the_test_chain_is_opt_in() {
        let none = for_chain(1);
        assert!(none.names.is_empty() && none.policy_modules.is_empty() && none.sponsoring_paymasters.is_empty());
        let anvil = for_chain(31337);
        if cfg!(feature = "test-chains") {
            assert_eq!(chains(), vec![84532, 11155111, 5042002, 97, 421614, 31337]);
            assert!(anvil.demo_counter.is_some() && anvil.policy_modules.len() == 1 && anvil.signer_modules.len() == 1);
            assert!(anvil.sponsoring_paymasters.is_empty() && anvil.tokens.is_empty(), "the harness deploys those afresh");
            assert!(anvil.names.values().all(|n| !n.contains("superseded")));
        } else {
            assert_eq!(chains(), vec![84532, 11155111, 5042002, 97, 421614]);
            assert!(anvil.names.is_empty(), "a release build knows no test chain");
        }
    }
}
