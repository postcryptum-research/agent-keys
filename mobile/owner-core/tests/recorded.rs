//! Where the build's deployments record an address (#671): what a reader
//! with no deployments file of its own holds a module to.
//!
//! Run with `cargo test --test recorded`, and with `--features test-chains`
//! for the local chain's part.

use alloy_primitives::{address, Address};
use owner_core::facts::{chains, for_chain, recorded_as};

const KERNEL: Address = address!("d6CEDDe84be40893d153Be9d467CD6aD37875b28");
const KERNEL_FACTORY: Address = address!("2577507b78c2008Ff367261CB6285d44ba5eF2E9");

/// On every chain the build has facts for, the contracts those facts name
/// are found under their keys: a chain added to `for_chain` and not to
/// `recorded_as` fails here.
#[test]
fn every_chain_of_the_build_records_its_current_contracts_by_key() {
    for chain in chains() {
        let facts = for_chain(chain);
        let entry_point = facts.entry_point.unwrap_or_else(|| panic!("chain {chain}"));
        assert_eq!(recorded_as(chain, entry_point).as_deref(), Some("entryPoint"), "chain {chain}");
        assert_eq!(recorded_as(chain, KERNEL).as_deref(), Some("kernel"), "chain {chain}");
        assert_eq!(recorded_as(chain, KERNEL_FACTORY).as_deref(), Some("kernelFactory"), "chain {chain}");
        // the one policy and the one signer whose install data the build reads are the current ones
        let policies: Vec<_> = facts.policy_modules.iter().filter_map(|p| recorded_as(chain, *p)).collect();
        assert!(policies.contains(&"agentPolicy".to_string()), "chain {chain}: {policies:?}");
        assert_eq!(facts.signer_modules.iter().filter_map(|s| recorded_as(chain, *s)).collect::<Vec<_>>(), ["p256Signer"], "chain {chain}");
        for decoder in facts.venues.keys() {
            assert!(recorded_as(chain, *decoder).is_some(), "chain {chain}: the venue decoder {decoder}");
        }
        for judge in facts.shape_judges.keys() {
            assert_eq!(recorded_as(chain, *judge).as_deref(), Some("safeShapes"), "chain {chain}");
        }
    }
}

/// An address no file records, and a chain the build has no file of.
#[test]
fn an_address_no_file_records_and_a_chain_without_a_file_give_nothing() {
    let nowhere = address!("7000000000000000000000000000000000000008");
    for chain in chains() {
        assert_eq!(recorded_as(chain, nowhere), None, "chain {chain}");
        assert_eq!(recorded_as(chain, Address::ZERO), None, "chain {chain}");
    }
    // Ethereum and Base: no deployment of this repository is recorded there
    for chain in [1, 8453, 0, u64::MAX] {
        assert_eq!(recorded_as(chain, KERNEL), None, "chain {chain}");
    }
}

/// An earlier instance is recorded under its versioned key, so a reader can
/// tell it from the current one: Base Sepolia's policy of the redeploy of
/// 2026-12-18, those of 2026-12-24 and of 2026-12-31, and the current one.
#[test]
fn an_earlier_instance_is_recorded_under_its_versioned_key() {
    assert_eq!(recorded_as(84532, address!("1fCc37F0227046d939cccb04D7Fb89C1774603B4")).as_deref(), Some("agentPolicyV17"));
    assert_eq!(recorded_as(84532, address!("6C7D35414A2A3Fa1e7C3aa2AeB8f060bed52FF37")).as_deref(), Some("agentPolicyV19"));
    assert_eq!(recorded_as(84532, address!("21DD7663E60edbf40d8EE6C7c0f77F821F8174f3")).as_deref(), Some("agentPolicyV20"));
    assert_eq!(recorded_as(84532, address!("a644A43C5D1AdF2fa719A3eF4892751fFA8918f8")).as_deref(), Some("agentPolicy"));
    // a key is of the chain asked for: Sepolia's file is another
    assert_eq!(recorded_as(84532, address!("De183670683619450b54123e5E922a8A59750493")).as_deref(), Some("p256Signer"));
}

/// The local test chain of a development build has the current contracts of
/// Base Sepolia's file, whose code the CLI's harness installs there, and
/// none of its earlier instances or its paymaster, which are not there.
#[cfg(feature = "test-chains")]
#[test]
fn the_local_test_chain_has_the_current_contracts_and_no_earlier_ones() {
    assert_eq!(recorded_as(31337, address!("a644A43C5D1AdF2fa719A3eF4892751fFA8918f8")).as_deref(), Some("agentPolicy"));
    assert_eq!(recorded_as(31337, KERNEL).as_deref(), Some("kernel"));
    assert_eq!(recorded_as(31337, address!("1fCc37F0227046d939cccb04D7Fb89C1774603B4")), None);
    assert_eq!(recorded_as(31337, address!("38Ee9954eF664b6B5CEA0106bba6392E0551410a")), None, "the file's paymaster is deployed afresh by each test");
    // and what the harness does not install is recorded at no address there (#823)
    assert_eq!(recorded_as(31337, address!("fd7dA8ce089d9Fb911690a491bA2C0DF55c685A6")), None, "the file's voucher validator");
    assert_eq!(recorded_as(31337, address!("7e20036d0fA06E975AF51a729f2C7370f61029e3")), None, "the file's decoder of payment channels");
}

/// A regular build knows no local chain.
#[cfg(not(feature = "test-chains"))]
#[test]
fn a_regular_build_records_nothing_on_the_local_chain() {
    assert_eq!(recorded_as(31337, KERNEL), None);
}

/// #823: on the local test chain the build's facts are of what the CLI's harness installs
/// there, the contracts of its fixture, and of nothing else that Base Sepolia's file names.
/// The file's voucher validator was among the facts, trusted as one, at an address where the
/// harness puts no code; its venues' decoders were named there likewise. Every address the
/// local facts name or trust holds code in the fixture, and the modules the harness does
/// install are all still known.
#[cfg(feature = "test-chains")]
#[test]
fn the_local_test_chains_facts_are_of_what_the_fixture_installs() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../../../signer/crates/agent-signer/tests/fixtures/chain-code.json")).unwrap();
    let installed: std::collections::BTreeMap<Address, &str> = fixture["contracts"]
        .as_object()
        .unwrap()
        .iter()
        .filter(|(_, contract)| contract["code"].as_str().is_some_and(|code| code.len() > 2))
        .map(|(key, contract)| (contract["address"].as_str().unwrap().parse().unwrap(), key.as_str()))
        .collect();
    let f = owner_core::facts::for_chain(31337);
    let trusted = f
        .names
        .keys()
        .chain(&f.policy_modules)
        .chain(&f.signer_modules)
        .chain(&f.validator_modules)
        .chain(&f.recovery_validators)
        .chain(&f.timelocked_recovery_validators)
        .chain(&f.voucher_validators)
        .chain(&f.sponsoring_paymasters)
        .chain(f.shape_judges.keys())
        .chain(f.carry_policy_modules.keys())
        .chain(f.venues.keys())
        .chain(&f.entry_point)
        .chain(&f.demo_counter);
    for at in trusted {
        assert!(installed.contains_key(at), "{at} ({:?}) holds no code on the local chain", f.names.get(at));
    }
    assert!(f.voucher_validators.is_empty(), "the tests of payment channels deploy their own");
    // every contract of ours that the harness installs is known by its name, and the EntryPoint is checked
    let named: Vec<&str> = installed.iter().filter(|(at, _)| f.names.contains_key(*at)).map(|(_, key)| *key).collect();
    let mut expected = vec![
        "agentPolicy",
        "demoCounter",
        "p256RecoveryValidator",
        "p256Signer",
        "p256Validator",
        "policyInstall",
        "policyRecords",
        "policyViews",
        "safeNonceAssert",
        "safeShapes",
        "timelockedP256RecoveryValidator",
    ];
    let mut named_sorted = named.clone();
    named_sorted.sort_unstable();
    expected.sort_unstable();
    assert_eq!(named_sorted, expected);
    assert_eq!(f.entry_point.map(|at| installed[&at]), Some("entryPoint"));
    // and each is recorded under the key the fixture has it under
    for (at, key) in &installed {
        if f.names.contains_key(at) || ["entryPoint", "kernel", "kernelFactory", "kernelFactoryStaker"].contains(key) {
            assert_eq!(recorded_as(31337, *at).as_deref(), Some(*key));
        }
    }
}
