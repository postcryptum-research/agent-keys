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

/// The hybrid experiment (docs/POST_QUANTUM.md) is in no regular build: a
/// config that names a second key is refused at once, with the reason, and
/// nothing is read from a chain or signed.
#[cfg(not(feature = "hybrid-experimental"))]
#[test]
fn a_second_key_is_refused_by_a_regular_build() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut cfg: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir.join("agent.base-sepolia.json")).unwrap()).unwrap();
    // the deployments path is relative to the config's own folder: make it absolute for the copy
    cfg["deployments"] = serde_json::json!(dir.join(cfg["deployments"].as_str().unwrap()));
    cfg["secondKey"] = serde_json::json!({"scheme": "leansphincs", "software": format!("0x{}", "5e".repeat(32))});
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
    let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(!out.status.success(), "{said}");
    assert!(said.contains("this build has no `hybrid-experimental` feature"), "{said}");
}

