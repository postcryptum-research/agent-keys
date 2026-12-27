//! A command line the parser refuses exits with 1 (#698). Four commands exit
//! with 2 to say that their check was made and found something (`health`,
//! `permission read`, `permission show --installed --check`, `permission
//! spent --alert-at`), and the parser's own code for a line it refuses is 2
//! as well: a timer with a mistyped flag then reported a finding where no
//! check was made.

use std::process::Command;

fn run(args: &[&str]) -> (Option<i32>, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_agent-signer")).args(args).output().unwrap();
    (out.status.code(), String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned())
}

#[test]
fn a_command_line_the_parser_refuses_exits_with_1_and_prints_nothing_to_read() {
    const ACCOUNT: &str = "0x00000000000000000000000000000000000000A1";
    for args in [
        // each of the four commands whose 2 has a meaning, with a flag mistyped
        &["health", "--agnet", "agent.json"][..],
        &["permission", "read", "--acount", ACCOUNT, "--permission", "0x74657331", "--rpc", "http://127.0.0.1:1"],
        &["permission", "show", "--agent", "agent.json", "--installed", "--chek"],
        &["permission", "spent", "--agent", "agent.json", "--alert-on", "80"],
        // a value that is missing, one that is no value of its kind, a flag given twice
        &["permission", "spent", "--agent", "agent.json", "--alert-at"],
        &["permission", "read", "--account", "0x12", "--permission", "0x74657331"],
        &["permission", "read", "--account", ACCOUNT, "--account", ACCOUNT, "--permission", "0x74657331"],
        // arguments that do not go together, and a required one left out
        &["permission", "read", "--agent-id", "0", "--account", ACCOUNT],
        &["permission", "read"],
        // a command that is none, and none at all
        &["permision", "read"],
        &["permission"],
        &[],
    ] {
        let (code, out, err) = run(args);
        assert_eq!(code, Some(1), "{args:?}: {err}");
        assert!(out.is_empty(), "{args:?} printed on the standard output: {out}");
        assert!(err.contains("Usage:") || err.contains("try '--help'"), "{args:?}: {err}");
    }
}

#[test]
fn help_and_the_version_are_no_error() {
    for args in [&["--help"][..], &["-h"], &["help"], &["--version"], &["permission", "--help"], &["permission", "read", "--help"], &["help", "health"]] {
        let (code, out, err) = run(args);
        assert_eq!(code, Some(0), "{args:?}: {err}");
        assert!(!out.is_empty() && err.is_empty(), "{args:?}: {out} / {err}");
    }
}
