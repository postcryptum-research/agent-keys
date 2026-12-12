//! Tells the binary which commit it was built from, for `--version` (#405):
//! instructions that name the build they were checked against can then be
//! matched to the binary in hand.
//!
//! Three sources, the first that answers:
//! 1. `AGENT_SIGNER_COMMIT` in the build's environment, for a build from an
//!    archive that has neither of the other two. Anything but a full commit
//!    id stops the build.
//! 2. `[package.metadata.source]` in this crate's manifest: a published
//!    crate has no git checkout, and `scripts/publish-crates.sh` records the
//!    commit there.
//! 3. The git checkout this crate sits in, if it is this repository's (the
//!    crate at `signer/crates/agent-signer`): a crate unpacked under some
//!    other repository is not that repository's commit. With changes not
//!    committed under what the binary is built from, the line says so.
//!
//! With none: "commit not recorded". The build never fails for want of one.

use std::env;
use std::fs;
use std::path::Path;
use std::process::Command;

include!("build_commit.rs");

/// Where this crate sits in the repository.
const PLACE: &str = "signer/crates/agent-signer/";
/// What the binary is built from, from the repository's top.
const BUILT_FROM: [&str; 3] = ["signer", "mobile/owner-core", "contracts/deployments"];

fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git").arg("-C").arg(dir).args(args).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn from_git(dir: &Path) -> Option<String> {
    if git(dir, &["rev-parse", "--show-prefix"])? != PLACE {
        return None;
    }
    let commit = full_commit(&git(dir, &["rev-parse", "HEAD"])?)?.to_string();
    // HEAD's log is written by every commit and every checkout
    if let Some(log) = git(dir, &["rev-parse", "--git-path", "logs/HEAD"]) {
        let log = dir.join(log);
        if log.exists() {
            println!("cargo:rerun-if-changed={}", log.display());
        }
    }
    let top = git(dir, &["rev-parse", "--show-toplevel"])?;
    let mut status = vec!["status", "--porcelain", "--untracked-files=no", "--"];
    let paths: Vec<String> = BUILT_FROM.iter().map(|p| format!("{top}/{p}")).collect();
    status.extend(paths.iter().map(String::as_str));
    Some(match git(dir, &status) {
        Some(changed) if changed.is_empty() => format!("commit {commit}"),
        _ => format!("commit {commit}, with uncommitted changes"),
    })
}

fn main() {
    let dir = env::var("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR");
    let dir = Path::new(&dir);
    println!("cargo:rerun-if-env-changed=AGENT_SIGNER_COMMIT");
    // what a change of would change the answer; the other crates' sources are
    // beside this one in the repository and not in a published crate
    for p in ["build.rs", "build_commit.rs", "Cargo.toml", "src", "../hw-signer/src", "../../../mobile/owner-core/src"] {
        if dir.join(p).exists() {
            println!("cargo:rerun-if-changed={p}");
        }
    }
    let built_from = if let Ok(said) = env::var("AGENT_SIGNER_COMMIT") {
        match full_commit(&said) {
            Some(c) => format!("commit {c}"),
            None => panic!("AGENT_SIGNER_COMMIT must be a full commit id (40 hex characters), got {said:?}"),
        }
    } else if let Some(c) = fs::read_to_string(dir.join("Cargo.toml")).ok().and_then(|m| commit_from_manifest(&m)) {
        format!("commit {c}")
    } else {
        from_git(dir).unwrap_or_else(|| "commit not recorded".to_string())
    };
    println!("cargo:rustc-env=AGENT_SIGNER_BUILT_FROM={built_from}");
}
