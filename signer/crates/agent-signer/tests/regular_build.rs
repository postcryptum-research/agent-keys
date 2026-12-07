//! What a regular build (no test feature) does not contain.
#![cfg(not(feature = "insecure-software-keys"))]

use std::process::Command;

/// #178: the software backend holds a key in memory in the clear. It is
/// linked only into the test build; a regular build has no such code, and
/// `vector` says so in place of signing with a key it made in memory.
#[test]
fn the_software_backend_is_not_in_a_regular_build() {
    for args in [&["vector", "--message", "x"][..], &["vector", "--message", "x", "--backend", "software"][..]] {
        let out = Command::new(env!("CARGO_BIN_EXE_agent-signer")).args(args).output().expect("run agent-signer");
        let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert!(!out.status.success(), "{said}");
        assert!(said.contains("the software backend is not in this build"), "{said}");
    }
}

/// A config of this repository with a second key added, put to `permission
/// show` with addresses nothing listens at: what the command says.
fn with_a_second_key() -> (bool, String) {
    with_a_hybrid_key("secondKey")
}

/// The same with the second key under `field`: the agent's, the owner's or the recovery's.
fn with_a_hybrid_key(field: &str) -> (bool, String) {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut cfg: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir.join("agent.base-sepolia.json")).unwrap()).unwrap();
    // the deployments path is relative to the config's own folder: make it absolute for the copy
    cfg["deployments"] = serde_json::json!(dir.join(cfg["deployments"].as_str().unwrap()));
    cfg[field] = serde_json::json!({"scheme": "leansphincs", "software": format!("0x{}", "5e".repeat(32))});
    let path = std::env::temp_dir().join(format!("agent-signer-regular-build-{}.json", std::process::id()));
    std::fs::write(&path, cfg.to_string()).unwrap();
    // an address nothing listens at: the refusal comes when the config is read, before any request
    let out = Command::new(env!("CARGO_BIN_EXE_agent-signer"))
        .args(["permission", "show", "--agent"])
        .arg(&path)
        .env("RPC_URL", "http://127.0.0.1:9")
        .env("BUNDLER_URL", "http://127.0.0.1:9")
        .output()
        .expect("run agent-signer");
    let _ = std::fs::remove_file(&path);
    (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

/// The hybrid experiment (docs/POST_QUANTUM.md) is in no regular build: a
/// config that names a second key is refused at once, with the reason, and
/// nothing is read from a chain or signed.
#[cfg(not(feature = "hybrid-experimental"))]
#[test]
fn a_second_key_is_refused_by_a_regular_build() {
    let (succeeded, said) = with_a_second_key();
    assert!(!succeeded, "{said}");
    assert!(said.contains("this build has no `hybrid-experimental` feature"), "{said}");
    // the owner's and the recovery's second keys likewise
    for field in ["ownerSecondKey", "recoverySecondKey"] {
        let (succeeded, said) = with_a_hybrid_key(field);
        assert!(!succeeded && said.contains("this build has no `hybrid-experimental` feature"), "{field}: {said}");
    }
}

/// A build with the experiment and without the test keys takes no seed in
/// the clear (docs/KEY_POLICY.md rule 5, for the second key): the one form
/// of a second key this step knows is for the test builds alone.
#[cfg(feature = "hybrid-experimental")]
#[test]
fn a_seed_in_the_clear_is_refused_without_the_test_keys() {
    let (succeeded, said) = with_a_second_key();
    assert!(!succeeded, "{said}");
    assert!(said.contains("`secondKey.software` is a seed in the clear in the config"), "{said}");
}

/// What `agent-signer <args>` prints, and whether it succeeded.
fn cli(args: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_agent-signer")).args(args).output().expect("run agent-signer");
    (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

/// Each owner command's help is its own: `add-recovery` says what it installs.
#[test]
fn the_owner_commands_help_is_their_own() {
    let (_, said) = cli(&["owner", "add-recovery", "--help"]);
    assert!(said.starts_with("Install the config's `recovery` key"), "{said}");
}

/// `owner hybrid` is the experiment's: a regular build does not list it and refuses it.
#[cfg(not(feature = "hybrid-experimental"))]
#[test]
fn the_owner_hybrid_command_is_not_in_a_regular_build() {
    let (_, said) = cli(&["owner", "--help"]);
    assert!(!said.contains("hybrid"), "{said}");
    let (succeeded, said) = cli(&["owner", "hybrid", "--agent", "no-such-config.json"]);
    assert!(!succeeded && said.contains("this build has no `hybrid-experimental` feature"), "{said}");
}

/// The build with the experiment lists `owner hybrid`, under its own help.
#[cfg(feature = "hybrid-experimental")]
#[test]
fn the_owner_hybrid_command_is_in_the_experiments_build() {
    let (_, said) = cli(&["owner", "--help"]);
    assert!(said.contains("hybrid"), "{said}");
    let (_, said) = cli(&["owner", "hybrid", "--help"]);
    assert!(said.starts_with("The hybrid experiment"), "{said}");
}
