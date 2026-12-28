//! The policy's fixed parts in a deployments file (#251): `policyInstall`,
//! `policyViews` and `policyRecords`. Each is named, and kept
//! under a versioned name when a redeploy replaces it, as the policy is;
//! none is ever a module the review reads, since the policy runs them by
//! DELEGATECALL and an account installs the policy alone.

use alloy_primitives::{address, Address};
use owner_core::facts::{for_chain, of_file};

const POLICY: Address = address!("4000000000000000000000000000000000000004");
const INSTALL: Address = address!("4100000000000000000000000000000000000041");
const VIEWS: Address = address!("4200000000000000000000000000000000000042");
const OLD_VIEWS: Address = address!("4300000000000000000000000000000000000043");
const RECORDS: Address = address!("4400000000000000000000000000000000000044");
const OLD_RECORDS: Address = address!("4500000000000000000000000000000000000045");

#[test]
fn the_policys_parts_are_named_and_never_a_module() {
    let file = format!(
        r#"{{"chainId": 84532, "solc": "0.8.38", "evmVersion": "cancun", "viaIR": true, "agentPolicy": "{}", "policyInstall": "{}", "policyViews": "{}", "policyViewsV1": "{}", "policyRecords": "{}", "policyRecordsV1": "{}"}}"#,
        POLICY.to_checksum(None),
        INSTALL.to_checksum(None),
        VIEWS.to_checksum(None),
        OLD_VIEWS.to_checksum(None),
        RECORDS.to_checksum(None),
        OLD_RECORDS.to_checksum(None)
    );
    let f = of_file(&file, 84532);
    assert_eq!(f.names[&POLICY], "AgentPolicy");
    assert_eq!(f.names[&INSTALL], "AgentPolicy install code");
    assert_eq!(f.names[&VIEWS], "AgentPolicy view code");
    assert_eq!(f.names[&OLD_VIEWS], "AgentPolicy view code v1 (superseded)");
    assert_eq!(f.names[&RECORDS], "AgentPolicy records code");
    assert_eq!(f.names[&OLD_RECORDS], "AgentPolicy records code v1 (superseded)");
    assert_eq!(f.policy_modules, vec![POLICY]);
    for part in [INSTALL, VIEWS, OLD_VIEWS, RECORDS, OLD_RECORDS] {
        assert!(!f.signer_modules.contains(&part) && !f.validator_modules.contains(&part), "{part}");
        assert!(!f.carry_policy_modules.contains_key(&part), "{part}");
    }
}

/// The five test networks have the three parts since the redeploy of
/// 2026-12-22, each part at one address on all of them. The records code
/// is that of 2026-12-24, which returns a reclaimed payment's native charge
/// (AK8-11); the one of 2026-12-22 is named as superseded.
#[test]
fn the_test_networks_name_the_policys_three_parts() {
    for chain in [84532, 11155111, 5042002, 97, 421614] {
        let f = for_chain(chain);
        for (part, name) in [
            (address!("33Ea6608713c08197CD604008eFBF11f6399253E"), "AgentPolicy install code"),
            (address!("E0A2D6Dc64b9DEE5C4FE23e45Ff51ABd56c8c660"), "AgentPolicy view code"),
            (address!("931204F9968676DcBd6F458eBb31b24CCb4bE1F4"), "AgentPolicy records code"),
            (address!("Bd9882aDC5dacF0c7B4B7aC1a19cE0fceD7dd008"), "AgentPolicy records code v1 (superseded)"),
        ] {
            assert_eq!(f.names[&part], name, "{chain}");
        }
    }
}
