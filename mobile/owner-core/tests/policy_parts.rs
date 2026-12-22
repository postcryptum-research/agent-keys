//! The policy's fixed parts in a deployments file (#251): `policyInstall`,
//! and `policyViews` from the redeploy that carries the views' division on.
//! Each is named, and kept under a versioned name when a redeploy replaces
//! it, as the policy is; neither is ever a module the review reads, since
//! the policy runs them by DELEGATECALL and an account installs the policy
//! alone. The test networks' files do not have `policyViews` yet.

use alloy_primitives::{address, Address};
use owner_core::facts::{for_chain, of_file};

const POLICY: Address = address!("4000000000000000000000000000000000000004");
const INSTALL: Address = address!("4100000000000000000000000000000000000041");
const VIEWS: Address = address!("4200000000000000000000000000000000000042");
const OLD_VIEWS: Address = address!("4300000000000000000000000000000000000043");

#[test]
fn the_policys_parts_are_named_and_never_a_module() {
    let file = format!(
        r#"{{"chainId": 84532, "solc": "0.8.38", "evmVersion": "cancun", "agentPolicy": "{}", "policyInstall": "{}", "policyViews": "{}", "policyViewsV1": "{}"}}"#,
        POLICY.to_checksum(None),
        INSTALL.to_checksum(None),
        VIEWS.to_checksum(None),
        OLD_VIEWS.to_checksum(None)
    );
    let f = of_file(&file, 84532);
    assert_eq!(f.names[&POLICY], "AgentPolicy");
    assert_eq!(f.names[&INSTALL], "AgentPolicy install code");
    assert_eq!(f.names[&VIEWS], "AgentPolicy view code");
    assert_eq!(f.names[&OLD_VIEWS], "AgentPolicy view code v1 (superseded)");
    assert_eq!(f.policy_modules, vec![POLICY]);
    for part in [INSTALL, VIEWS, OLD_VIEWS] {
        assert!(!f.signer_modules.contains(&part) && !f.validator_modules.contains(&part), "{part}");
        assert!(!f.carry_policy_modules.contains_key(&part), "{part}");
    }
}

/// The deployed instances on the three test networks have no view code of
/// their own until the redeploy: their files name none.
#[test]
fn the_test_networks_name_no_view_code_before_the_redeploy() {
    for chain in [84532, 11155111, 5042002] {
        let f = for_chain(chain);
        assert!(!f.names.values().any(|name| name.starts_with("AgentPolicy view code")), "{chain}");
        assert!(f.names.values().any(|name| name == "AgentPolicy install code"), "{chain}");
    }
}
