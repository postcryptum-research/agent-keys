//! `agent-signer --version` names the commit the binary was built from
//! (#405), and the reading of a published crate's manifest that gives it
//! where there is no git checkout.

use std::process::Command;

include!("../build_commit.rs");

const COMMIT: &str = "0280438f740f317a59bc14714296afa39d99a11a";

#[test]
fn a_published_manifest_gives_its_commit() {
    let published = format!(
        "[package]\nname = \"agent-signer\"\nversion = \"0.1.0-pre.3\"\n\n[features]\ndefault = []\n\n[package.metadata.source]\ncommit = \"{COMMIT}\"\n"
    );
    assert_eq!(commit_from_manifest(&published).as_deref(), Some(COMMIT));
    // as cargo rewrites a manifest when it packages it: other spacing, tables after
    let rewritten = format!("[package]\nname = \"agent-signer\"\n\n  [package.metadata.source]\n  commit=\"{COMMIT}\"\n\n[dependencies]\n");
    assert_eq!(commit_from_manifest(&rewritten).as_deref(), Some(COMMIT));
}

#[test]
fn a_manifest_without_a_recorded_commit_gives_none() {
    // the tree's own manifest
    assert_eq!(commit_from_manifest(include_str!("../Cargo.toml")), None);
    // a `commit` under another table is not the record
    let elsewhere = format!("[package.metadata.source]\nurl = \"x\"\n\n[package.metadata.other]\ncommit = \"{COMMIT}\"\n");
    assert_eq!(commit_from_manifest(&elsewhere), None);
    // and a record that is not a full commit id is not taken
    for bad in ["0280438", "0280438F740F317A59BC14714296AFA39D99A11A", "0280438f740f317a59bc14714296afa39d99a11a0", "main"] {
        assert_eq!(commit_from_manifest(&format!("[package.metadata.source]\ncommit = \"{bad}\"\n")), None, "{bad}");
    }
}

#[test]
fn version_names_the_commit_of_this_checkout() {
    let out = Command::new(env!("CARGO_BIN_EXE_agent-signer")).arg("--version").output().unwrap();
    assert!(out.status.success());
    let line = String::from_utf8(out.stdout).unwrap();
    let line = line.trim_end();
    let rest = line.strip_prefix(concat!("agent-signer ", env!("CARGO_PKG_VERSION"), " (commit ")).unwrap_or_else(|| panic!("{line}"));
    let rest = rest.strip_suffix(')').unwrap_or_else(|| panic!("{line}"));
    let named = rest.strip_suffix(", with uncommitted changes").unwrap_or(rest);
    // where git answers for this checkout, the binary names its commit; where it does not
    // (an archive with no checkout), the binary says that none is recorded
    let head = Command::new("git").args(["-C", env!("CARGO_MANIFEST_DIR"), "rev-parse", "HEAD"]).output().ok().filter(|o| o.status.success());
    match head {
        Some(o) => assert_eq!(named, String::from_utf8(o.stdout).unwrap().trim(), "{line}"),
        None => assert_eq!(named, "not recorded", "{line}"),
    }
}
