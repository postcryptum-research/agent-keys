//! BNB Smart Chain testnet (97) and Arbitrum Sepolia (421614), first deployed
//! on 2026-12-19: what the build knows of each, as read from the chains
//! (docs/DEPLOYMENTS.md), and a mandate's review on 97, where the gas token
//! is tBNB and every native amount is named in it; on 97 the two tokens of
//! the first swap, WBNB and BUSD, and the decoders named after their venues.

use std::collections::BTreeMap;

use alloy_primitives::{address, b256, keccak256, Address, Bytes, FixedBytes, B256, U256};
use alloy_sol_types::SolValue;
use hw_signer::PublicKey;
use owner_core::facts::{chains, for_chain, is_build_name, recorded_as};
use owner_core::kernel::{self, PolicyParams, Totals, Trading};
use owner_core::request::{commitment, SignRequest};
use owner_core::review::{open_request_recorded, open_request_with_build_facts, EnrolledAccount, MandateRecord, VenueKind, Verdict};
use owner_core::user_op::PackedUserOp;

const ENTRY: Address = address!("0000000071727De22E5E9d8BAf0edAc6f37da032");
const ACCOUNT: Address = address!("D62Dd4afD4e77cDFA6f8eaD1D2655745cF5af628");
const POLICY: Address = address!("a644A43C5D1AdF2fa719A3eF4892751fFA8918f8");
/// The policy of 2026-12-31 that it replaced, with its install and records
/// code; its view code is the current policy's too.
const REPLACED: Address = address!("21DD7663E60edbf40d8EE6C7c0f77F821F8174f3");
const REPLACED_INSTALL: Address = address!("505E7d9Cd593995F97830be300E71F719d5397EB");
const REPLACED_RECORDS: Address = address!("C9DBE8adb0B4b99Fe466e8cBeF34cAf31Ac1812F");
/// The policy of 2026-12-24 before it, and its three parts.
const THIRD: Address = address!("6C7D35414A2A3Fa1e7C3aa2AeB8f060bed52FF37");
const THIRD_INSTALL: Address = address!("33Ea6608713c08197CD604008eFBF11f6399253E");
const THIRD_VIEWS: Address = address!("E0A2D6Dc64b9DEE5C4FE23e45Ff51ABd56c8c660");
const THIRD_RECORDS: Address = address!("931204F9968676DcBd6F458eBb31b24CCb4bE1F4");
/// The policy of 2026-12-22 before it, and its records code; it ran the
/// install and view code of the one after it.
const SECOND: Address = address!("7F6a41092352164d66F0be0D0a5Da7e8df56CD17");
const SECOND_RECORDS: Address = address!("Bd9882aDC5dacF0c7B4B7aC1a19cE0fceD7dd008");
/// The policy of 2026-12-19 before that, and its install code.
const FIRST: Address = address!("1fCc37F0227046d939cccb04D7Fb89C1774603B4");
const FIRST_INSTALL: Address = address!("daf2F1FE1793A7c551F09dCe6b9731A99c90913b");
const SIGNER: Address = address!("De183670683619450b54123e5E922a8A59750493");
/// The modules that hold keys which the redeploys since replaced: of
/// 2026-12-19, of 2026-12-24 with the recovery validator with a delay, and
/// the recovery validator without a delay of 2026-12-31.
const FIRST_SIGNER: Address = address!("d88d25Ca3e042A28893781935756ee90Bc2d2769");
const FIRST_VALIDATOR: Address = address!("9b6f7A83e10F3360af6B34F672c0AC5295f72d63");
const FIRST_RECOVERY: Address = address!("b7a06e6c7B5cC9852578EF89f38d161C31218047");
const REPLACED_SIGNER: Address = address!("45bEDc30Fa5096c71A989006aB96d3268974538F");
const REPLACED_VALIDATOR: Address = address!("cF7EC314c43E801c358e6e9F23Af183740aDF26e");
const REPLACED_RECOVERY: Address = address!("44fA0e3F00Cca36cb81fB66bb5941528a44A49c4");
const REPLACED_DELAYED: Address = address!("3c7DcC103baEeaeBC43b648dB0484f0aC7D88860");
const LAST_RECOVERY: Address = address!("0fe27896f355Ff1116e0D4861C6fB94746AA14C4");
const SEAPORT_DECODER: Address = address!("D15ebf123367FCa1fdb97034d2f18E3DA5108DD7");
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
/// there, `SafeShapes` with its code hash, the paymaster, the demo counter;
/// and the four policies before it there, each named as superseded with the
/// parts that went with it, no longer read, and a predecessor with its own
/// code hash. The modules that hold keys which the redeploys replaced are
/// named as superseded: a validator of any age holds a key of the accounts
/// on it, and a recovery validator of any age takes over one.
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
            &f.id_payee_policy_modules,
            &f.gas_policy_modules,
        ] {
            assert_eq!(list, &vec![POLICY], "{chain}");
        }
        assert_eq!(
            f.carry_policy_modules,
            BTreeMap::from([
                (POLICY, Some(b256!("1df307c45b3999d8e7e7726d5cc2ef85d4e37bc60711a655c6381f08e9473599"))),
                (REPLACED, Some(b256!("4bbb5759e8abb8da14bfc985f01d7f56dab438b6c689e917f5f1135a6a65c3c5"))),
                (THIRD, Some(b256!("c272c8f29659e782f17b8491e1f755b7000351073831ccd0ca7c68c7d6d05c54"))),
                (SECOND, Some(b256!("86b563c16ae26ccba9f340632a06e357a0e7e87e987950ecdbb42943146bc289"))),
                (FIRST, Some(b256!("d5db1d6ce1ad43fef4de69de6074a064a8f2e53c216c3f23994acde5a11a2f73"))),
            ]),
            "{chain}"
        );
        assert_eq!(f.signer_modules, vec![SIGNER], "{chain}");
        let (validator, recovery, delayed) = (
            address!("b273D9a23DaAa333E64db1ab19777E10bAC621D1"),
            address!("DfAc574bC734652BBbaf830A539f597BeD47Cbd0"),
            address!("197D696d5f8001ECFFA033B6c90f5Df5398290Be"),
        );
        assert_eq!(f.validator_modules, vec![validator, FIRST_VALIDATOR, REPLACED_VALIDATOR], "{chain}");
        assert_eq!(f.recovery_validators, vec![recovery, FIRST_RECOVERY, REPLACED_RECOVERY, LAST_RECOVERY, delayed, REPLACED_DELAYED], "{chain}");
        assert_eq!(f.timelocked_recovery_validators, vec![delayed, REPLACED_DELAYED], "{chain}");
        assert_eq!(f.sponsoring_paymasters, vec![address!("38Ee9954eF664b6B5CEA0106bba6392E0551410a")], "{chain}");
        assert_eq!(f.demo_counter, Some(address!("8BD66c1d311Dd290565D20f4e99d7CFD6B7E70F3")), "{chain}");
        assert_eq!(f.entry_point, Some(ENTRY), "{chain}");
        let judge = address!("CAa4Cfcf96fF2069d4A158C5df625963854dBD14");
        assert_eq!(f.shape_judges.len(), 1, "{chain}");
        assert_eq!(f.shape_judges[&judge].code_hash, b256!("207ed8b8691dcbe2de023cf786e4a1bf28d2e59f863e13e5eef7dd38e8af5133"), "{chain}");
        for (addr, name) in [
            (POLICY, "AgentPolicy"),
            (address!("F85106135c2becaE384C19677927099beC784B7b"), "AgentPolicy install code"),
            (address!("c68dDe069E874E59d4d05a3FB107F1e593d67c7b"), "AgentPolicy view code"),
            (address!("B057b23cd583D79B44205454533c847FaF17fbD3"), "AgentPolicy records code"),
            (REPLACED, "AgentPolicy v4 (superseded)"),
            (REPLACED_INSTALL, "AgentPolicy install code v3 (superseded)"),
            (REPLACED_RECORDS, "AgentPolicy records code v3 (superseded)"),
            (THIRD, "AgentPolicy v3 (superseded)"),
            (THIRD_INSTALL, "AgentPolicy install code v2 (superseded)"),
            (THIRD_VIEWS, "AgentPolicy view code v1 (superseded)"),
            (THIRD_RECORDS, "AgentPolicy records code v2 (superseded)"),
            (SECOND, "AgentPolicy v2 (superseded)"),
            (SECOND_RECORDS, "AgentPolicy records code v1 (superseded)"),
            (FIRST, "AgentPolicy v1 (superseded)"),
            (FIRST_INSTALL, "AgentPolicy install code v1 (superseded)"),
            (SIGNER, "P256Signer"),
            (validator, "P256Validator"),
            (recovery, "P256RecoveryValidator"),
            (delayed, "TimelockedP256RecoveryValidator"),
            (FIRST_SIGNER, "P256Signer v1 (superseded)"),
            (FIRST_VALIDATOR, "P256Validator v1 (superseded)"),
            (FIRST_RECOVERY, "P256RecoveryValidator v1 (superseded)"),
            (REPLACED_SIGNER, "P256Signer v2 (superseded)"),
            (REPLACED_VALIDATOR, "P256Validator v2 (superseded)"),
            (REPLACED_RECOVERY, "P256RecoveryValidator v2 (superseded)"),
            (LAST_RECOVERY, "P256RecoveryValidator v3 (superseded)"),
            (REPLACED_DELAYED, "TimelockedP256RecoveryValidator v1 (superseded)"),
            (address!("1Ae2E92D00Ec0520dBbF9f6e20bc18C9B9CefCD0"), "SafeNonceAssert"),
            (judge, "SafeShapes"),
            (address!("29f600cBcdC5221a63bD5c88F4a75E20c5CBe219"), "SafeNonceAssert v1 (superseded)"),
            (address!("d1c99a6756b691F606a7B97AEF4f1cc8A4d700Ad"), "SafeShapes v1 (superseded)"),
            (address!("657792557C1D40f2Da031FD7aB277078D2c0a4cb"), "WhitelistPaymaster v1 (superseded)"),
            (address!("29da894F3E456CAC92b3EC76710524E74411E99f"), "demo counter v1 (superseded)"),
            (address!("713165a6157a4B2952A775A9D1C9948D9a703128"), "Seaport bid decoder v1 (superseded)"),
            (address!("5E79B32F4173C3a6F933f7e0a0b79de4bc564194"), "Seaport bid decoder v2 (superseded)"),
        ] {
            assert_eq!(f.names[&addr], name, "{chain}");
        }
        // and the two swap decoders of either chain, with Arbitrum Sepolia's two Gateway decoders
        // and its validator of vouchers
        let more = if chain == 97 { 2 } else { 5 };
        assert_eq!(f.names.values().filter(|n| n.contains("superseded")).count(), 25 + more, "{chain}: no other earlier instance");
        assert!(f.withdrawn.is_empty(), "{chain}");
    }
}

/// The venues of each chain, by decoder, kind, code hash, contract and
/// spender, as each decoder answers: on 97 a swap at
/// PancakeSwap's router and Seaport's bids; on 421614 a swap at Uniswap's
/// SwapRouter02, Seaport's bids, Circle's Gateway and x402's payment
/// channels (their test is in `facts.rs`). No CoW, no 1inch.
#[test]
fn each_chain_knows_its_venues() {
    let pancake = address!("9a489505a00cE272eAa5e07Dba6491314CaE3796");
    let uniswap = address!("101F443B4d1b059569D643917553c771E1b9663E");
    let wallet = address!("0077777d7EBA4688BDeF3E311b846F25870A19B9");
    let venues = [
        (97, address!("A9325C70934886AE64dFc564F71B83B590d005b9"), "PancakeSwap", VenueKind::SwapRouter02, b256!("4e5ca3443675f9838204f3bddb7a8208dc97480c0fd42d8964d59820df6d5c0a"), pancake, pancake),
        (97, SEAPORT_DECODER, "Seaport", VenueKind::SeaportBid, b256!("3bc092466c209ac31793104409f254cf8c39ca3db04d845df159ad42ddb81d08"), SEAPORT, CONDUIT),
        (421614, address!("8C2cc6b7E88D6C5c878A50D52fC3a76E1fc100dB"), "Uniswap", VenueKind::SwapRouter02, b256!("3a1f35b86e0d3bc4b9ac241d8836d42840f98b4dae1daf3a024513194b71f8b6"), uniswap, uniswap),
        (421614, SEAPORT_DECODER, "Seaport", VenueKind::SeaportBid, b256!("c58af1f9ab5c043cf8929bf7043cc76bdfc831ef2e8f65d4c579554d71af2bda"), SEAPORT, CONDUIT),
        (421614, address!("B203b623D276c6655d7EB472511956E80cdc4cf0"), "Circle Gateway", VenueKind::GatewayIntent, b256!("242331b769af7371b76c948df0c3e3b05fbe60706a9278feebb91ee1d40bd83f"), wallet, wallet),
    ];
    for (chain, decoder, name, kind, code_hash, place, spender) in venues {
        let v = &for_chain(chain).venues[&decoder];
        assert_eq!((v.name.as_str(), v.kind, v.code_hash, v.place, v.spender), (name, kind, code_hash, place, spender), "{chain} {name}");
    }
    assert_eq!(for_chain(97).venues.len(), 2);
    assert_eq!(for_chain(421614).venues.len(), 4);
    assert_eq!(for_chain(97).names[&pancake], "PancakeSwap router");
    assert_eq!(for_chain(421614).names[&uniswap], "Uniswap router");
    // the router of one chain is no venue of the other
    assert!(!for_chain(97).names.contains_key(&uniswap) && !for_chain(421614).names.contains_key(&pancake));
}

/// Arbitrum Sepolia: Circle's USDC with the signing domain its name "USD
/// Coin" and version "2" give (the value its `DOMAIN_SEPARATOR()` answered
/// on 2026-12-19), and Circle's Gateway with its minter and domain 3, which
/// the other Gateway chains now name too. BNB Smart Chain testnet: no USDC
/// of Circle's and no Gateway.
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
    assert!(bsc.tokens.values().all(|t| t.symbol != "USDC") && bsc.gateway_minters.is_empty() && bsc.gateway_domains.is_empty());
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

const WBNB: Address = address!("ae13d989daC2f0dEbFf460aC112a837C89BAa7cd");
const BUSD: Address = address!("eD24FC36d5Ee211Ea25A80239Fb8C4Cfd80f12Ee");
const PANCAKE_DECODER: Address = address!("A9325C70934886AE64dFc564F71B83B590d005b9");
/// The swap decoder it replaced on 97 (`swapRouter02DecoderV1` of the deployments file).
const EARLIER_PANCAKE_DECODER: Address = address!("1aa0562c7552e3B8b944f52C7F7ECa902C31416F");

/// The two tokens of the first swap on 97, as read from the chain on
/// 2026-12-20: `symbol()` and `decimals()`, and no signing domain.
#[test]
fn bsc_testnet_knows_wbnb_and_busd() {
    let f = for_chain(97);
    for (at, symbol) in [(WBNB, "WBNB"), (BUSD, "BUSD")] {
        let t = &f.tokens[&at];
        assert_eq!((t.symbol.as_str(), t.decimals, t.domain), (symbol, 18, B256::ZERO));
        assert_eq!(f.names[&at], symbol);
        assert!(is_build_name(symbol), "{symbol}");
    }
    assert_eq!(f.tokens.len(), 2);
}

/// The swap mandate of the first run on 97, installed by the owner from the
/// phone as the CLI builds it: `orderRegister` of the policy, 0.0003 tBNB of
/// gas an hour and 0.0006 in all, WBNB limited to 0.001 an operation and an
/// hour and 0.002 in all and paid to nobody, a swap of WBNB for BUSD at
/// PancakeSwap never under 10 BUSD per 0.001 WBNB, and the allowance of one
/// budget to PancakeSwap's router. The review names both tokens and reads
/// every amount of them in its own units. (House rule 2: with the two
/// tokens left out of the build's table, each amount reads in raw units and
/// this fails.)
#[test]
fn the_first_swap_mandate_on_bsc_testnet_reads_in_wbnb_and_busd() {
    let now: u64 = 1_797_765_000; // 2026-12-20, before the mandate's end
    let f = for_chain(97);
    let router = f.venues[&PANCAKE_DECODER].spender;
    let config = kernel::swap_config(&[(WBNB, BUSD, U256::from(10u128.pow(19)), U256::from(10u128.pow(15)))]);
    let params = PolicyParams {
        targets: vec![POLICY],
        selectors: vec![FixedBytes::from([0x27, 0xdd, 0xae, 0x76])],
        max_value_per_op: 0,
        budget: 300_000_000_000_000,
        valid_until: 1_798_675_200,
        tokens: vec![(WBNB, 10u128.pow(15), 10u128.pow(15), B256::ZERO)],
        valid_after: 0,
        payees: vec![],
    };
    let trading = Trading { period: 3600, venues: vec![(PANCAKE_DECODER, f.venues[&PANCAKE_DECODER].code_hash, keccak256(&config))], ids: vec![] };
    let totals = Totals { native: 600_000_000_000_000, tokens: vec![(WBNB, 2 * 10u128.pow(15))], ids: vec![] };
    let pdata = kernel::permission_data_totaled(POLICY, &params, &trading, &[], None, None, &totals, SIGNER, &key(2));
    let perm = FixedBytes::from([0x62, 0x73, 0x63, 0x31]);
    let approve = Bytes::from([&[0x09, 0x5e, 0xa7, 0xb3][..], &(router, U256::from(10u128.pow(15))).abi_encode()].concat());
    let op = PackedUserOp {
        sender: ACCOUNT,
        nonce: U256::from(2),
        init_code: Bytes::new(),
        call_data: kernel::execute_batch_calldata(vec![
            (ACCOUNT, U256::ZERO, kernel::install_permission_calldata(perm, pdata, 1)),
            (ACCOUNT, U256::ZERO, kernel::grant_execute_calldata(perm)),
            (WBNB, U256::ZERO, approve),
        ]),
        account_gas_limits: kernel::pack_gas(300_000, 800_000),
        pre_verification_gas: U256::from(100_000),
        gas_fees: kernel::pack_gas(100_000_000, 100_000_000),
        paymaster_and_data: Bytes::new(),
    };
    let bytes = SignRequest::new(&op, ENTRY, 97, now + 120, None, BTreeMap::new(), None).with_venue_configs(vec![config]).to_bytes();
    let r = open_request_with_build_facts(&bytes, &commitment(&bytes), now, &[EnrolledAccount::new(97, ENTRY, ACCOUNT)]);
    let t = r.text();
    assert!(matches!(r.verdict, Verdict::Sign | Verdict::SignWithWarnings(_)), "{:?}\n{t}", r.verdict);
    let wbnb = "0xae13d989daC2f0dEbFf460aC112a837C89BAa7cd — WBNB (verified in this build)";
    let busd = "0xeD24FC36d5Ee211Ea25A80239Fb8C4Cfd80f12Ee — BUSD (verified in this build)";
    for line in [
        format!("Token cap: {wbnb}: max 0.001 WBNB per operation, budget 0.001 WBNB"),
        format!("Token total: {wbnb}: 0.002 WBNB over the mandate's whole life"),
        format!("May sell: {wbnb} for {busd}: never for less than 10 BUSD per 0.001 WBNB"),
        format!("Trading on: PancakeSwap (decoder {PANCAKE_DECODER} verified in this build)"),
        format!("Allowance to the venue: {router} — PancakeSwap router (verified in this build) may take 0.001 WBNB for swaps at PancakeSwap"),
    ] {
        assert!(t.contains(&line), "{line}\n{t}");
    }
    assert!(!t.contains("raw units") && !t.contains("unverified decimals") && !t.contains("Uniswap"), "{t}");
}

/// Each venue's decoder is named after its venue: on 97 the swap decoder is
/// PancakeSwap's, and a laptop's pin may not take that name. On the other
/// chains every decoder keeps the name it had, the swap decoders Uniswap's.
#[test]
fn each_decoder_is_named_after_its_venue() {
    let bsc = for_chain(97);
    assert_eq!(bsc.names[&PANCAKE_DECODER], "PancakeSwap swap decoder");
    assert_eq!(bsc.names[&SEAPORT_DECODER], "Seaport bid decoder");
    assert!(is_build_name("PancakeSwap swap decoder"));
    for (chain, swap_decoder) in [
        (84532, address!("6fcc3076ae3A61fD5861a286f922B2b44407eE98")),
        (11155111, address!("B8dfb83c6d218E01479A6e85AC4476E2127F2da7")),
        (421614, address!("8C2cc6b7E88D6C5c878A50D52fC3a76E1fc100dB")),
    ] {
        assert_eq!(for_chain(chain).names[&swap_decoder], "Uniswap swap decoder", "{chain}");
    }
    let unchanged = [
        "CoW Swap order decoder",
        "1inch limit order decoder",
        "Uniswap swap decoder",
        "Seaport bid decoder",
        "Circle Gateway intent decoder",
        "Aave V3 pool rules decoder",
        "CCTP messenger rules decoder",
        "Compound v3 USDC market rules decoder",
        "Uniswap v3 position manager rules decoder",
        "USYC Teller rules decoder",
        "job escrow decoder",
        "x402 channels decoder",
    ];
    let mut seen = 0;
    for chain in [84532, 11155111, 5042002, 421614] {
        let f = for_chain(chain);
        for decoder in f.venues.keys() {
            assert!(unchanged.contains(&f.names[decoder].as_str()), "{chain} {decoder}: {}", f.names[decoder]);
            seen += 1;
        }
    }
    assert_eq!(seen, 8 + 10 + 5 + 4, "every venue of the four chains");
}

/// #822: a decoder that a later one replaced is named after the venue too. On 97 the swap
/// decoder of before was PancakeSwap's, as the current one is, and it read "Uniswap swap decoder
/// v1 (superseded)" under the mark "verified in this build". On every chain a superseded
/// instance carries the name of the current one of its key, with its version.
#[test]
fn a_superseded_decoder_keeps_its_venues_name() {
    let bsc = for_chain(97);
    assert_eq!(bsc.names[&EARLIER_PANCAKE_DECODER], "PancakeSwap swap decoder v1 (superseded)");
    assert!(is_build_name("PancakeSwap swap decoder v1 (superseded)"));
    assert!(!bsc.venues.contains_key(&EARLIER_PANCAKE_DECODER), "a name, and no venue a mandate is read on");
    let mut seen = 0;
    for chain in [84532, 11155111, 5042002, 97, 421614] {
        let f = for_chain(chain);
        let keys: BTreeMap<String, Address> = f.names.keys().filter_map(|at| Some((recorded_as(chain, *at)?, *at))).collect();
        for (key, at) in &keys {
            let Some((base, version)) = key.rsplit_once('V').filter(|(_, v)| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit())) else { continue };
            let Some(current) = keys.get(base) else { continue };
            assert_eq!(f.names[at], format!("{} v{version} (superseded)", f.names[current]), "{chain} {key}");
            seen += 1;
        }
    }
    assert!(seen > 40, "{seen} superseded instances with a current one of their key");
}

/// #822, at a rotation: a mandate that named the decoder of before is replaced by one that names
/// the current decoder. The comparison says that PancakeSwap's earlier decoder went and
/// PancakeSwap's decoder came, and names no Uniswap: the venue is the same one.
#[test]
fn a_rotation_off_the_earlier_swap_decoder_names_pancakeswap() {
    let now: u64 = 1_797_765_000;
    let f = for_chain(97);
    let config = kernel::swap_config(&[(WBNB, BUSD, U256::from(10u128.pow(19)), U256::from(10u128.pow(15)))]);
    let params = PolicyParams {
        targets: vec![POLICY],
        selectors: vec![FixedBytes::from([0x27, 0xdd, 0xae, 0x76])],
        max_value_per_op: 0,
        budget: 300_000_000_000_000,
        valid_until: 1_798_675_200,
        tokens: vec![(WBNB, 10u128.pow(15), 10u128.pow(15), B256::ZERO)],
        valid_after: 0,
        payees: vec![],
    };
    let totals = Totals { native: 600_000_000_000_000, tokens: vec![(WBNB, 2 * 10u128.pow(15))], ids: vec![] };
    let on = |decoder: Address, code: B256| {
        let trading = Trading { period: 3600, venues: vec![(decoder, code, keccak256(&config))], ids: vec![] };
        kernel::permission_data_totaled(POLICY, &params, &trading, &[], None, None, &totals, SIGNER, &key(2))
    };
    let (ended, perm) = (FixedBytes::from([0x62, 0x73, 0x63, 0x31]), FixedBytes::from([0x62, 0x73, 0x63, 0x32]));
    let record = MandateRecord {
        chain_id: 97,
        account: ACCOUNT,
        policy: POLICY,
        permission_id: B256::right_padding_from(&ended[..]),
        epoch: Some(1),
        permission_data: on(EARLIER_PANCAKE_DECODER, B256::repeat_byte(0x11)),
    };
    let op = PackedUserOp {
        sender: ACCOUNT,
        nonce: U256::from(3),
        init_code: Bytes::new(),
        call_data: kernel::execute_batch_calldata(vec![
            (ACCOUNT, U256::ZERO, kernel::uninstall_permission_calldata(ended)),
            (ACCOUNT, U256::ZERO, kernel::install_permission_calldata(perm, on(PANCAKE_DECODER, f.venues[&PANCAKE_DECODER].code_hash), 1)),
            (ACCOUNT, U256::ZERO, kernel::grant_execute_calldata(perm)),
        ]),
        account_gas_limits: kernel::pack_gas(300_000, 800_000),
        pre_verification_gas: U256::from(100_000),
        gas_fees: kernel::pack_gas(100_000_000, 100_000_000),
        paymaster_and_data: Bytes::new(),
    };
    let bytes = SignRequest::new(&op, ENTRY, 97, now + 120, None, BTreeMap::new(), None).with_venue_configs(vec![config.clone()]).to_bytes();
    let r = open_request_recorded(&bytes, &commitment(&bytes), now, &[EnrolledAccount::new(97, ENTRY, ACCOUNT)], &f, &[record]);
    let t = r.text();
    assert!(!matches!(r.verdict, Verdict::Refuse(_)), "{:?}\n{t}", r.verdict);
    let section = r.sections.iter().find(|s| s.title == "Against the mandate it replaces").unwrap_or_else(|| panic!("no comparison:\n{t}"));
    let row = |label: &str| &section.rows.iter().find(|x| x.label == label).unwrap_or_else(|| panic!("no row {label}:\n{t}")).value;
    assert_eq!(
        *row("Venue removed"),
        format!("{EARLIER_PANCAKE_DECODER} — PancakeSwap swap decoder v1 (superseded) (verified in this build)"),
        "{t}"
    );
    assert_eq!(*row("Venue added"), format!("{PANCAKE_DECODER} — PancakeSwap swap decoder (verified in this build)"), "{t}");
    assert!(section.rows.iter().all(|x| !x.value.contains("Uniswap")), "{t}");
}
