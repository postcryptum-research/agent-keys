//! BNB Smart Chain testnet (97) and Arbitrum Sepolia (421614), deployed on
//! 2026-12-19 from commit `0a6ac8815240323b35ff1c6f38591715095eb7f0`: what
//! the build knows of each, as read from the chains that day
//! (docs/DEPLOYMENTS.md), and a mandate's review on 97, where the gas token
//! is tBNB and every native amount is named in it.

use std::collections::BTreeMap;

use alloy_primitives::{address, b256, keccak256, Address, Bytes, FixedBytes, U256};
use alloy_sol_types::SolValue;
use hw_signer::PublicKey;
use owner_core::facts::{chains, for_chain};
use owner_core::kernel::{self, PolicyParams};
use owner_core::request::{commitment, SignRequest};
use owner_core::review::{open_request_with_build_facts, EnrolledAccount, VenueKind, Verdict};
use owner_core::user_op::PackedUserOp;

const ENTRY: Address = address!("0000000071727De22E5E9d8BAf0edAc6f37da032");
const ACCOUNT: Address = address!("D62Dd4afD4e77cDFA6f8eaD1D2655745cF5af628");
const POLICY: Address = address!("1fCc37F0227046d939cccb04D7Fb89C1774603B4");
const SIGNER: Address = address!("d88d25Ca3e042A28893781935756ee90Bc2d2769");
const SEAPORT_DECODER: Address = address!("713165a6157a4B2952A775A9D1C9948D9a703128");
const SEAPORT: Address = address!("0000000000000068F116a894984e2DB1123eB395");
const CONDUIT: Address = address!("1E0049783F008A0085193E00003D00cd54003c71");
const NOW: u64 = 1_800_000_000;

fn key(n: u8) -> PublicKey {
    let sk = p256::ecdsa::SigningKey::from_bytes(&[n; 32].into()).unwrap();
    let p = sk.verifying_key().to_sec1_point(false);
    PublicKey { x: p.x().unwrap().as_slice().try_into().unwrap(), y: p.y().unwrap().as_slice().try_into().unwrap() }
}

/// On both chains: the modules at the addresses of the other three, the
/// current policy read with every feature and pinned by the code hash read
/// there, `SafeShapes` with its code hash, the paymaster, the demo counter,
/// and no predecessor policy (these files record none).
#[test]
fn both_chains_know_the_current_modules() {
    for chain in [97, 421614] {
        assert!(chains().contains(&chain), "{chain}");
        let f = for_chain(chain);
        for list in [
            &f.policy_modules,
            &f.payee_policy_modules,
            &f.trading_policy_modules,
            &f.id_policy_modules,
            &f.shape_policy_modules,
            &f.guardian_policy_modules,
            &f.face_policy_modules,
            &f.total_policy_modules,
        ] {
            assert_eq!(list, &vec![POLICY], "{chain}");
        }
        assert_eq!(
            f.carry_policy_modules,
            BTreeMap::from([(POLICY, Some(b256!("d5db1d6ce1ad43fef4de69de6074a064a8f2e53c216c3f23994acde5a11a2f73")))]),
            "{chain}"
        );
        assert_eq!(f.signer_modules, vec![SIGNER], "{chain}");
        assert_eq!(f.validator_modules, vec![address!("9b6f7A83e10F3360af6B34F672c0AC5295f72d63")], "{chain}");
        assert_eq!(f.recovery_validators, vec![address!("b7a06e6c7B5cC9852578EF89f38d161C31218047")], "{chain}");
        assert_eq!(f.sponsoring_paymasters, vec![address!("657792557C1D40f2Da031FD7aB277078D2c0a4cb")], "{chain}");
        assert_eq!(f.demo_counter, Some(address!("29da894F3E456CAC92b3EC76710524E74411E99f")), "{chain}");
        assert_eq!(f.entry_point, Some(ENTRY), "{chain}");
        let judge = address!("d1c99a6756b691F606a7B97AEF4f1cc8A4d700Ad");
        assert_eq!(f.shape_judges.len(), 1, "{chain}");
        assert_eq!(f.shape_judges[&judge].code_hash, b256!("45e87025657cb7ad918ab843712b72632308a29f59c4853a0f9881b8622bef08"), "{chain}");
        for (addr, name) in [
            (POLICY, "AgentPolicy"),
            (address!("daf2F1FE1793A7c551F09dCe6b9731A99c90913b"), "AgentPolicy install code"),
            (SIGNER, "P256Signer"),
            (address!("29f600cBcdC5221a63bD5c88F4a75E20c5CBe219"), "SafeNonceAssert"),
            (judge, "SafeShapes"),
        ] {
            assert_eq!(f.names[&addr], name, "{chain}");
        }
        assert!(f.names.values().all(|n| !n.contains("superseded")), "{chain}: a new file records no earlier instance");
        assert!(f.withdrawn.is_empty(), "{chain}");
    }
}

/// The venues of each chain, by decoder, kind, code hash, contract and
/// spender, as each decoder answered on 2026-12-19: on 97 a swap at
/// PancakeSwap's router and Seaport's bids; on 421614 a swap at Uniswap's
/// SwapRouter02, Seaport's bids and Circle's Gateway. No CoW, no 1inch.
#[test]
fn each_chain_knows_its_venues() {
    let pancake = address!("9a489505a00cE272eAa5e07Dba6491314CaE3796");
    let uniswap = address!("101F443B4d1b059569D643917553c771E1b9663E");
    let wallet = address!("0077777d7EBA4688BDeF3E311b846F25870A19B9");
    let venues = [
        (97, address!("1aa0562c7552e3B8b944f52C7F7ECa902C31416F"), "PancakeSwap", VenueKind::SwapRouter02, b256!("86412d1a877ca3f5633f7829804e7c706ac7c4af2f62b705bfda9a4047ea143b"), pancake, pancake),
        (97, SEAPORT_DECODER, "Seaport", VenueKind::SeaportBid, b256!("9699505bb95cadeb49de856be4e966cdbe21690b13edf5169d528b5ca04fb963"), SEAPORT, CONDUIT),
        (421614, address!("EE9f07eB167602C2538E5d47091d6fE7C4fcDb52"), "Uniswap", VenueKind::SwapRouter02, b256!("68dd876aa1933de6e4e04ea5521566adfc82cd63f0307b23d9a20c0fde20fb02"), uniswap, uniswap),
        (421614, SEAPORT_DECODER, "Seaport", VenueKind::SeaportBid, b256!("e3ca11d676fd30c436b5e9e1aef2ce6bcc0dcbca93ba0ace2da30286d33dfed5"), SEAPORT, CONDUIT),
        (421614, address!("2404898Ca32b6c05EB3F0f33cA6a034F69661099"), "Circle Gateway", VenueKind::GatewayIntent, b256!("5f80091121e6d6d26b3e567f89870ea3a509fc38ea8f4b15a9d374f9265a3484"), wallet, wallet),
    ];
    for (chain, decoder, name, kind, code_hash, place, spender) in venues {
        let v = &for_chain(chain).venues[&decoder];
        assert_eq!((v.name.as_str(), v.kind, v.code_hash, v.place, v.spender), (name, kind, code_hash, place, spender), "{chain} {name}");
    }
    assert_eq!(for_chain(97).venues.len(), 2);
    assert_eq!(for_chain(421614).venues.len(), 3);
    assert_eq!(for_chain(97).names[&pancake], "PancakeSwap router");
    assert_eq!(for_chain(421614).names[&uniswap], "Uniswap router");
    // the router of one chain is no venue of the other
    assert!(!for_chain(97).names.contains_key(&uniswap) && !for_chain(421614).names.contains_key(&pancake));
}

/// Arbitrum Sepolia: Circle's USDC with the signing domain its name "USD
/// Coin" and version "2" give (the value its `DOMAIN_SEPARATOR()` answered
/// on 2026-12-19), and Circle's Gateway with its minter and domain 3, which
/// the other Gateway chains now name too. BNB Smart Chain testnet: no
/// token of the build and no Gateway.
#[test]
fn arbitrum_has_circles_usdc_and_gateway_and_bsc_has_neither() {
    let usdc_at = address!("75faf114eafb1BDbe2F0316DF893fd58CE46AA4d");
    let f = for_chain(421614);
    let usdc = &f.tokens[&usdc_at];
    assert_eq!((usdc.symbol.as_str(), usdc.decimals), ("USDC", 6));
    let domain = keccak256(
        (keccak256("EIP712Domain(string name,string version,uint256 chainId,address verifyingContract)"), keccak256("USD Coin"), keccak256("2"), U256::from(421614), usdc_at)
            .abi_encode(),
    );
    assert_eq!(usdc.domain, domain);
    assert_eq!(usdc.domain, b256!("85944e1292d007732838d6eadfa67589b78ffcededbd4df60488d0af251308bb"));
    let minter = address!("0022222ABE238Cc2C7Bb1f21003F0a260052475B");
    assert_eq!(f.gateway_minters, vec![minter]);
    assert_eq!(f.gateway_domains.get(&3).map(String::as_str), Some("Arbitrum Sepolia"));
    for chain in [84532, 11155111, 5042002] {
        assert_eq!(for_chain(chain).gateway_domains.get(&3).map(String::as_str), Some("Arbitrum Sepolia"), "{chain}");
    }
    assert_eq!(f.native_symbol(), "ETH");
    let bsc = for_chain(97);
    assert!(bsc.tokens.is_empty() && bsc.gateway_minters.is_empty() && bsc.gateway_domains.is_empty());
}

/// A mandate's review on 97: the native cap, the budget and the gas are
/// named in tBNB, with no note on a second form of the balance, since tBNB
/// has no ERC-20 face. (House rule 2: with 97's entry left out of the
/// build's table of native tokens, the screen says ETH and this fails.)
#[test]
fn a_mandate_on_bsc_testnet_is_named_in_tbnb() {
    let f = for_chain(97);
    assert_eq!(f.native_symbol(), "tBNB");
    assert_eq!(f.native.as_ref().and_then(|n| n.token), None);
    let params = PolicyParams {
        targets: vec![f.demo_counter.unwrap()],
        selectors: vec![FixedBytes::from([0xd0, 0x9d, 0xe0, 0x8a])],
        max_value_per_op: 10u128.pow(17),
        budget: 10u128.pow(18),
        valid_until: NOW + 30 * 86_400,
        tokens: vec![],
        valid_after: 0,
        payees: vec![],
    };
    let pdata = kernel::permission_data(f.policy_modules[0], &params, f.signer_modules[0], &key(2));
    let perm = FixedBytes::from([0x62, 0x73, 0x63, 0x31]);
    let op = PackedUserOp {
        sender: ACCOUNT,
        nonce: U256::from(7),
        init_code: Bytes::new(),
        call_data: kernel::execute_batch_calldata(vec![
            (ACCOUNT, U256::ZERO, kernel::install_permission_calldata(perm, pdata, 1)),
            (ACCOUNT, U256::ZERO, kernel::grant_execute_calldata(perm)),
        ]),
        account_gas_limits: kernel::pack_gas(300_000, 150_000),
        pre_verification_gas: U256::from(60_000),
        gas_fees: kernel::pack_gas(1, 1),
        paymaster_and_data: Bytes::new(),
    };
    let bytes = SignRequest::new(&op, ENTRY, 97, NOW + 120, None, BTreeMap::new(), None).to_bytes();
    let r = open_request_with_build_facts(&bytes, &commitment(&bytes), NOW, &[EnrolledAccount::new(97, ENTRY, ACCOUNT)]);
    let t = r.text();
    assert!(matches!(r.verdict, Verdict::Sign | Verdict::SignWithWarnings(_)), "{:?}\n{t}", r.verdict);
    for line in ["Max value per operation: 0.1 tBNB", "Budget: 1 tBNB", "Maximum gas cost: 0.00000000000051 tBNB"] {
        assert!(t.contains(line), "{line}\n{t}");
    }
    assert!(!t.contains("ETH") && !t.contains("One balance") && !t.contains("One budget"), "{t}");
}
