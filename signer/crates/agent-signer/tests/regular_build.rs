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

/// The experiment's commands, `owner hybrid` and `key second`: a regular
/// build has neither in its command table (#366), so it does not list them
/// and clap answers that it knows no such command.
#[cfg(not(feature = "hybrid-experimental"))]
#[test]
fn the_experiments_commands_are_not_in_a_regular_build() {
    for (group, command, rest) in [("owner", "hybrid", ["--agent", "no-such-config.json"]), ("key", "second", ["--scheme", "leansphincs"])] {
        let (_, said) = cli(&[group, "--help"]);
        assert!(!said.lines().any(|l| l.trim_start().starts_with(&format!("{command} "))), "{group} {command}: {said}");
        let (succeeded, said) = cli(&[group, command, rest[0], rest[1]]);
        assert!(!succeeded && said.contains(&format!("unrecognized subcommand '{command}'")), "{group} {command}: {said}");
    }
}

/// The build with the experiment lists `owner hybrid` and `key second`, each
/// under its own help.
#[cfg(feature = "hybrid-experimental")]
#[test]
fn the_experiments_commands_are_in_its_build() {
    for (group, command) in [("owner", "hybrid"), ("key", "second")] {
        let (_, said) = cli(&[group, "--help"]);
        assert!(said.lines().any(|l| l.trim_start().starts_with(&format!("{command} "))), "{group} {command}: {said}");
        let (_, said) = cli(&[group, command, "--help"]);
        assert!(said.starts_with("The hybrid experiment"), "{group} {command}: {said}");
    }
}

/// Strings found only in the experiment's code: `owner hybrid`'s report, the
/// domain of the digest a second key signs before `HybridSigner` installs it,
/// the hybrid signer's key in a deployments file, `permission show` reading
/// a hybrid signer, the refusal where no deployments file names one,
/// `key second` refusing to write over a file, and `owner hybrid` refusing
/// where the account's events cannot be read (#378).
const EXPERIMENT_ONLY: [&str; 7] = [
    "moved to pairs",
    "HybridSigner.install",
    "hybridSignerLeanSphincs",
    "does not answer as a hybrid signer",
    "the hybrid's signer module is deployed on no network yet",
    "a second key is not written over another",
    "cannot be read from its events",
];

/// Those of `EXPERIMENT_ONLY` that the binary under test holds.
fn experiment_strings_in_the_binary() -> Vec<&'static str> {
    let binary = std::fs::read(env!("CARGO_BIN_EXE_agent-signer")).expect("read the agent-signer binary");
    EXPERIMENT_ONLY.into_iter().filter(|s| binary.windows(s.len()).any(|w| w == s.as_bytes())).collect()
}

/// #366: a regular build holds none of the experiment's code, not only none
/// it can reach. Its strings are absent from the binary.
#[cfg(not(feature = "hybrid-experimental"))]
#[test]
fn the_experiments_code_is_not_in_a_regular_build() {
    let found = experiment_strings_in_the_binary();
    assert!(found.is_empty(), "the regular binary holds strings of the experiment's code: {found:?}");
}

/// The same strings are in the build with the experiment: the test above
/// looks for something that is there whenever the experiment's code is.
#[cfg(feature = "hybrid-experimental")]
#[test]
fn the_experiments_code_is_in_its_build() {
    assert_eq!(experiment_strings_in_the_binary(), EXPERIMENT_ONLY);
}

/// #391: the test build's resolver answer for the MCP fetch. Its variable's
/// name is the hook's one string; a regular binary that held it could be told
/// what a name resolves to, and the address check would run on that answer.
const TEST_RESOLVER_VARIABLE: &str = "AGENT_SIGNER_TEST_ONLY_RESOLVE";

/// Whether the binary under test holds the variable's name.
fn test_resolver_in_the_binary() -> bool {
    let binary = std::fs::read(env!("CARGO_BIN_EXE_agent-signer")).expect("read the agent-signer binary");
    binary.windows(TEST_RESOLVER_VARIABLE.len()).any(|w| w == TEST_RESOLVER_VARIABLE.as_bytes())
}

/// A regular build does not hold it.
#[cfg(not(feature = "mcp-test-resolver"))]
#[test]
fn the_test_resolver_is_not_in_a_regular_build() {
    assert!(!test_resolver_in_the_binary(), "the regular binary holds {TEST_RESOLVER_VARIABLE}");
}

/// The build with `mcp-test-resolver` does: the test above looks for
/// something that is there whenever the hook is.
#[cfg(feature = "mcp-test-resolver")]
#[test]
fn the_test_resolver_is_in_its_build() {
    assert!(test_resolver_in_the_binary(), "the test build does not hold {TEST_RESOLVER_VARIABLE}");
}
