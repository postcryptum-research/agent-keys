//! The MCP server's ceilings from the environment (docs/MCP_SERVER.md, "What
//! it is"): an MCP bundle passes an optional setting only there, and one
//! its user left empty arrives as "". No chain: the config is this
//! repository's sample, the env file names addresses nothing listens at, and
//! a ceiling refuses a call before the server reaches either. A payment's
//! ceiling set by its variable is held on a chain, in `anvil_cli.rs`.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

use serde_json::{json, Value};

const WEI: &str = "AGENT_SIGNER_MCP_MAX_WEI";
const PAYMENT: &str = "AGENT_SIGNER_MCP_MAX_PAYMENT";
const TOKEN: &str = "0x0000000000000000000000000000000000000001";
const COUNTER: &str = "0x29da894F3E456CAC92b3EC76710524E74411E99f";

/// The env file of one test: endpoints nothing listens at.
fn env_file(test: &str) -> PathBuf {
    std::env::temp_dir().join(format!("agent-signer-mcp-ceilings-{test}-{}.env", std::process::id()))
}

/// `agent-signer mcp` with these flags and these variables, and no other
/// variable that sets a ceiling or an endpoint.
fn server(test: &str, flags: &[&str], vars: &[(&str, &str)]) -> Command {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    std::fs::write(env_file(test), "RPC_URL=http://127.0.0.1:9\nBUNDLER_URL=http://127.0.0.1:9\nRPC_TIMEOUT_SECS=5\n").unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_agent-signer"));
    cmd.args(["mcp", "--agent"]).arg(dir.join("agent.base-sepolia.json")).arg("--env-file").arg(env_file(test)).args(flags);
    for var in [WEI, PAYMENT, "BASE_SEPOLIA_RPC_URL", "RPC_URL", "BUNDLER_URL", "GAS_WALLET_KEYFILE", "GAS_TOKEN_PAYMASTER", "RPC_TIMEOUT_SECS"] {
        cmd.env_remove(var);
    }
    cmd.envs(vars.iter().copied());
    cmd
}

/// The server started, given `initialize` and one `send_call` of each value,
/// then its input closed: each call's text, which must be the tool's error.
fn calls(test: &str, flags: &[&str], vars: &[(&str, &str)], values: &[&str]) -> Vec<String> {
    let mut child = server(test, flags, vars).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let mut lines = vec![
        json!({"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {"protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": {"name": "test", "version": "0"}}}),
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
    ];
    for (i, value) in values.iter().enumerate() {
        lines.push(json!({"jsonrpc": "2.0", "id": i + 1, "method": "tools/call", "params": {"name": "send_call", "arguments": {"target": COUNTER, "value": value}}}));
    }
    let mut stdin = child.stdin.take().unwrap();
    for line in &lines {
        writeln!(stdin, "{line}").unwrap();
    }
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    let _ = std::fs::remove_file(env_file(test));
    let said = said(&out);
    assert!(out.status.success(), "{said}");
    let answers: Vec<Value> = String::from_utf8_lossy(&out.stdout).lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(answers.len(), values.len() + 1, "{said}");
    assert!(answers[0]["result"]["serverInfo"]["name"] == "agent-keys", "{said}");
    answers[1..]
        .iter()
        .map(|a| {
            assert_eq!(a["result"]["isError"], true, "{a}");
            a["result"]["content"][0]["text"].as_str().unwrap().to_string()
        })
        .collect()
}

/// The server started with no input: it must refuse to start.
fn refused(test: &str, flags: &[&str], vars: &[(&str, &str)]) -> String {
    let out = server(test, flags, vars).stdin(Stdio::null()).output().unwrap();
    let _ = std::fs::remove_file(env_file(test));
    let said = said(&out);
    assert!(!out.status.success(), "{said}");
    said
}

fn said(out: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr))
}

/// A call the ceiling let through went on to the chain, which nothing serves here.
fn not_capped(text: &str) -> bool {
    !text.contains("more than this server's") && text.contains("error sending request")
}

/// The variable sets the ceiling; the flag, given too, wins over it.
#[test]
fn a_ceiling_variable_sets_the_ceiling_and_its_flag_wins() {
    let said = calls("set", &[], &[(WEI, "500")], &["501", "500"]);
    assert!(said[0].contains("the call carries 501 wei, more than this server's AGENT_SIGNER_MCP_MAX_WEI 500; nothing was signed"), "{said:?}");
    assert!(not_capped(&said[1]), "{said:?}");

    // the flag's number holds, the variable's lower one does not
    let said = calls("flag", &["--max-wei", "1000"], &[(WEI, "500")], &["1001", "501"]);
    assert!(said[0].contains("the call carries 1001 wei, more than this server's --max-wei 1000; nothing was signed"), "{said:?}");
    assert!(not_capped(&said[1]), "{said:?}");

    // the payment's variable is read and split at its commas: a token named twice is refused
    let twice = format!("{TOKEN}:1,{TOKEN}:2");
    let said = refused("twice", &[], &[(PAYMENT, &twice)]);
    assert!(said.contains(&format!("AGENT_SIGNER_MCP_MAX_PAYMENT names {TOKEN} twice")), "{said}");
    // and not read when the flag is given
    calls("payment-flag", &["--max-payment", &format!("{TOKEN}:1")], &[(PAYMENT, &twice)], &[]);
}

/// An empty variable is unset: an optional field of a bundle left empty
/// arrives so, and is no ceiling, not a ceiling of 0.
#[test]
fn an_empty_ceiling_variable_is_unset() {
    let said = calls("empty", &[], &[(WEI, ""), (PAYMENT, "")], &["1000000000000000000000000"]);
    assert!(not_capped(&said[0]), "{said:?}");
}

/// A variable that is not a ceiling stops the server at its start, and the
/// refusal names the variable.
#[test]
fn a_malformed_ceiling_variable_is_refused() {
    for wei in ["abc", " ", "-1"] {
        let said = refused("wei", &[], &[(WEI, wei)]);
        assert!(said.contains("AGENT_SIGNER_MCP_MAX_WEI: a whole number of wei"), "{wei:?}: {said}");
    }
    for payment in [TOKEN.to_string(), format!("{TOKEN}:"), format!("{TOKEN}:1,"), "0x01:1".to_string()] {
        let said = refused("payment", &[], &[(PAYMENT, &payment)]);
        assert!(said.contains("AGENT_SIGNER_MCP_MAX_PAYMENT \"") && said.contains("<token address>:<amount in the token's smallest units>"), "{payment:?}: {said}");
    }
}
