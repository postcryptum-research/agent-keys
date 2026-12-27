//! End-to-end tests of the `agent-signer` CLI on a local chain.
//!
//! Each test starts its own `anvil`, installs the account-abstraction stack
//! and this project's modules from `fixtures/chain-code.json` and runs the
//! real binary against it -- config parsing, operation building, signing,
//! `handleOps`, and the contracts' verdicts, together.
//!
//! The fixture's code of this project's contracts (P256Validator,
//! P256RecoveryValidator, P256Signer, AgentPolicy, SafeNonceAssert, the demo
//! counter) is built from this repository's sources:
//! `scripts/test-fixtures.py --write` rewrites it, and CI fails a pull
//! request whose contracts and fixtures disagree. The EntryPoint v0.7, Kernel
//! v3.3 and its factory, Solady's P-256 verifier and Safe are runtime
//! bytecode read from Base Sepolia.
//!
//! The keys are software keys, which only a build with the test-only
//! `insecure-software-keys` feature accepts:
//!
//!     cargo test -p agent-signer --features insecure-software-keys --test anvil_cli
//!
//! Needs `anvil` (Foundry) on PATH; skipped with a note otherwise.
#![cfg(feature = "insecure-software-keys")]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use alloy::primitives::{Address, Bytes, B256, U256};
use alloy::sol;
use alloy::sol_types::{SolCall, SolValue};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use p256::ecdsa::SigningKey;
use serde_json::{json, Value};

sol! {
    struct PackedUserOperation {
        address sender;
        uint256 nonce;
        bytes initCode;
        bytes callData;
        bytes32 accountGasLimits;
        uint256 preVerificationGas;
        bytes32 gasFees;
        bytes paymasterAndData;
        bytes signature;
    }
    function handleOps(PackedUserOperation[] ops, address beneficiary) external;
    struct UserOpsPerAggregator {
        PackedUserOperation[] userOps;
        address aggregator;
        bytes signature;
    }
    function handleAggregatedOps(UserOpsPerAggregator[] opsPerAggregator, address beneficiary) external;
    function getUserOpHash(PackedUserOperation op) external view returns (bytes32);
    event UserOperationEvent(
        bytes32 indexed userOpHash, address indexed sender, address indexed paymaster,
        uint256 nonce, bool success, uint256 actualGasCost, uint256 actualGasUsed
    );
    function count() external view returns (uint256);
    function setup(
        address[] _owners, uint256 _threshold, address to, bytes data, address fallbackHandler,
        address paymentToken, uint256 payment, address paymentReceiver
    ) external;
    function createProxyWithNonce(address _singleton, bytes initializer, uint256 saltNonce) external returns (address proxy);
    function execTransaction(
        address to, uint256 value, bytes data, uint8 operation, uint256 safeTxGas, uint256 baseGas,
        uint256 gasPrice, address gasToken, address refundReceiver, bytes signatures
    ) external payable returns (bool success);
    function addOwnerWithThreshold(address owner, uint256 _threshold) external;
    function getOwners() external view returns (address[]);
    function nonce() external view returns (uint256);
    function multiSend(bytes transactions) external payable;
    function pause(address account, bytes32 id, address module, bool paused) external;
    function mint(address to, uint256 amount) external;
    function transfer(address to, uint256 amount) external returns (bool);
    function balanceOf(address account) external view returns (uint256);
    function transferWithAuthorization(
        address from, address to, uint256 value, uint256 validAfter, uint256 validBefore, bytes32 nonce, bytes signature
    ) external;
}

/// anvil's first and second well-known development accounts: the gas wallet
/// and a stand-in facilitator. Public test keys, funded by anvil.
const GAS_KEY: &str = "0xac0974bec39a17e36ba4a6b4d238ff944bacb478cbed5efcae784d7bf4f2ff80";
const FACILITATOR: &str = "0x70997970C51812dc3A010C7d01b50e0d17dc79C8";
const PAYEE: &str = "0x000000000000000000000000000000000000bEEF";
/// anvil's third development account: the fake bundler's own wallet.
const BUNDLER_WALLET: &str = "0x3C44CdDdB6a900fa2b585dd299e03d12FA4293BC";
const INCREMENT: &str = "0xd09de08a";
const X402_AUTHORIZE: &str = "0x4993d616";
const X402_RECLAIM: &str = "0xf3ea183e";

// ---------------------------------------------------------------- the chain

struct Chain {
    anvil: Child,
    url: String,
    dir: PathBuf,
    code: Value,
    test: String,
    /// The node keeps only recent state (`--prune-history`): its early
    /// operations cannot be replayed on the state before them, so it writes
    /// no validation traces. Its operations are of the kinds the other tests
    /// trace.
    pruned: bool,
}

/// Two contracts that pass their calldata on, the first to the second and
/// the second to the EntryPoint: the validation tracer of a rule-enforcing
/// bundler looks for the EntryPoint three calls deep, where the bundler's own
/// simulation has it.
const TRACE_VIA: [&str; 2] = ["0x00000000000000000000000000000000000a7562", "0x00000000000000000000000000000000000b7562"];

fn forwarder(to: &str) -> String {
    format!("0x363d3d373d3d363d3d73{}5af100", to.trim_start_matches("0x"))
}

impl Chain {
    /// For the ERC-7562 check (`scripts/erc7562`, issue #83). With
    /// `ERC7562_TRACER` naming a file with the bundler's validation tracer and
    /// `ERC7562_TRACE_DIR` a directory, every `handleOps` this test got
    /// included and that did not revert is run again on the state before its
    /// block, under that tracer, and the trace is written there with the
    /// operation's transaction. anvil mines a block per transaction here, so
    /// the state before the block is the state the operation met, unless a
    /// test changed the chain in between without a transaction
    /// (`anvil_setCode` and the like); the same call is therefore made
    /// plainly first and must succeed, or the trace would be of an operation
    /// that failed half-way. Without the two variables this does nothing.
    /// Needs an anvil that runs JavaScript tracers, and an empty directory:
    /// files of an earlier run are not removed.
    fn write_validation_traces(&self) {
        let (Ok(tracer), Ok(out)) = (std::env::var("ERC7562_TRACER"), std::env::var("ERC7562_TRACE_DIR")) else { return };
        if self.pruned {
            return;
        }
        let tracer = std::fs::read_to_string(tracer).expect("ERC7562_TRACER");
        std::fs::create_dir_all(&out).unwrap();
        let entry_point = self.addr("entryPoint").to_lowercase();
        let latest = u64::from_str_radix(self.rpc("eth_blockNumber", json!([])).as_str().unwrap().trim_start_matches("0x"), 16).unwrap();
        for n in 1..=latest {
            let block = self.rpc("eth_getBlockByNumber", json!([format!("0x{n:x}"), true]));
            let txs = block["transactions"].as_array().unwrap();
            for (i, tx) in txs.iter().enumerate() {
                let input = tx["input"].as_str().unwrap();
                // handleOps(PackedUserOperation[],address)
                if tx["to"].as_str().map(str::to_lowercase).as_deref() != Some(&entry_point) || !input.starts_with("0x765e827f") {
                    continue;
                }
                // a `handleOps` that reverted on chain (a test of a refusal) included no operation
                if self.rpc("eth_getTransactionReceipt", json!([tx["hash"]]))["status"] != "0x1" {
                    continue;
                }
                assert_eq!(txs.len(), 1, "block {n} has more than one transaction: the state before it is not the state the operation met");
                let before = format!("0x{:x}", n - 1);
                // the forwarders do not pass a revert on, so the replay is asked directly first
                let replay: Value = serde_json::from_str(&http_post(
                    &self.url,
                    &json!({"jsonrpc": "2.0", "id": 1, "method": "eth_call", "params": [{"from": tx["from"], "to": tx["to"], "data": input, "gas": "0x1c9c380"}, before]}).to_string(),
                ))
                .unwrap();
                assert!(replay.get("error").is_none(), "{}: the handleOps of block {n} does not succeed on the state before it: {replay}", self.test);
                let trace = self.rpc(
                    "debug_traceCall",
                    json!([{"from": tx["from"], "to": TRACE_VIA[0], "data": input, "gas": "0x1c9c380"}, before, {"tracer": tracer}]),
                );
                let file = Path::new(&out).join(format!("{}-{n:04}-{i}.json", self.test));
                std::fs::write(file, json!({"test": self.test, "block": n, "from": tx["from"], "entryPoint": entry_point, "input": input, "trace": trace}).to_string()).unwrap();
            }
        }
    }
}

impl Drop for Chain {
    fn drop(&mut self) {
        // the traces need the chain; the chain and its directory (with a key file) must go whatever happens to them
        let traced = (!std::thread::panicking())
            .then(|| std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.write_validation_traces())));
        let _ = self.anvil.kill();
        let _ = self.anvil.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
        if let Some(Err(panic)) = traced {
            std::panic::resume_unwind(panic);
        }
    }
}

/// A port no test of this process was given before. Binding port 0 gets a
/// free ephemeral port from the kernel, but the port is free again the moment
/// the listener is dropped, and two tests asking at about the same time have
/// been given the same one (master `3be03162625119c7376c30673d71c35390378c9f`,
/// 2026-12-25: one test's anvil answered the other's calls, "nonce too low"
/// in one, a refused connection in the other once the first had ended). The
/// set keeps every port handed out here, so no two tests of one run share
/// one. A listener the set does not know of can still hold a port (a test's
/// stand-in server, the CLI under test, another process): `start_from` looks
/// before it starts anvil and draws again where the port answers.
fn free_port() -> u16 {
    static GIVEN: std::sync::Mutex<std::collections::BTreeSet<u16>> = std::sync::Mutex::new(std::collections::BTreeSet::new());
    let me = std::thread::current().id();
    {
        let mut next = NEXT_PORT.lock().unwrap();
        if let Some(i) = next.iter().position(|(thread, _)| *thread == me) {
            return next.remove(i).1;
        }
    }
    let mut given = GIVEN.lock().unwrap();
    loop {
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        if given.insert(port) {
            return port;
        }
    }
}

/// The ports the tests are given do not repeat within a process: a thousand
/// draws, a thousand ports. (Without the set, the kernel's draws repeat well
/// within a thousand.)
#[test]
fn a_test_port_is_given_once() {
    let ports: std::collections::BTreeSet<u16> = (0..1000).map(|_| free_port()).collect();
    assert_eq!(ports.len(), 1000, "a port was given twice");
}

/// The port `free_port` gives next, per thread: a test's way of putting a
/// port of its choosing in front of the harness.
static NEXT_PORT: std::sync::Mutex<Vec<(std::thread::ThreadId, u16)>> = std::sync::Mutex::new(Vec::new());

fn next_port_for_this_thread(port: u16) {
    NEXT_PORT.lock().unwrap().push((std::thread::current().id(), port));
}

/// A port a listener holds is not this test's chain: the harness looks before
/// it starts anvil and draws again. The listener here accepts and closes, as a
/// test's stand-in server does, and is kept for the whole test. (House rule 2:
/// without the look, anvil cannot bind the port, the listener answers in its
/// place, and `install` fails on it.)
#[test]
fn a_port_a_listener_holds_is_drawn_again() {
    let held = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = held.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for s in held.incoming() {
            drop(s);
        }
    });
    next_port_for_this_thread(port);
    let Some(chain) = Chain::start("held-port") else { return };
    // the planted port was the one drawn first: nothing of this thread is left in front of
    // the harness (a draw on another thread would leave it, and the test would test nothing)
    let me = std::thread::current().id();
    assert!(!NEXT_PORT.lock().unwrap().iter().any(|(thread, _)| *thread == me), "the planted port was not drawn");
    assert_ne!(chain.url, format!("http://127.0.0.1:{port}"), "the held port was taken for the chain's");
    assert_eq!(chain.rpc("eth_chainId", json!([])), json!("0x7a69"));
}

/// A plain blocking JSON-RPC call over HTTP/1.1 (no async runtime needed).
fn http_post(url: &str, body: &str) -> String {
    http_post_with(url, body, "")
}

/// `headers`: extra header lines, each ending in CRLF.
fn http_post_with(url: &str, body: &str, headers: &str) -> String {
    let rest = url.strip_prefix("http://").unwrap();
    let (host, path) = rest.split_once('/').map(|(h, p)| (h, format!("/{p}"))).unwrap_or((rest, "/".into()));
    let mut s = TcpStream::connect(host).unwrap();
    write!(
        s,
        "POST {path} HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut resp = String::new();
    s.read_to_string(&mut resp).unwrap();
    let (_, body) = resp.split_once("\r\n\r\n").unwrap();
    if resp.to_ascii_lowercase().contains("transfer-encoding: chunked") {
        // de-chunk
        let mut out = String::new();
        let mut rest = body;
        loop {
            let (len, after) = rest.split_once("\r\n").unwrap();
            let n = usize::from_str_radix(len.trim(), 16).unwrap();
            if n == 0 {
                break;
            }
            out.push_str(&after[..n]);
            rest = &after[n + 2..];
        }
        out
    } else {
        body.to_string()
    }
}

/// A stand-in HTTP server on 127.0.0.1, `http://127.0.0.1:<port>`: each
/// request's body goes to `answer`, which gives the whole response, or `None`
/// to hold the connection open and never answer.
fn http_stub(answer: impl Fn(&str) -> Option<String> + Send + 'static) -> String {
    http_route(move |_, body| answer(body))
}

/// The same, with the request's first line (`POST /v1/transfer HTTP/1.1`) beside its body.
fn http_route(answer: impl Fn(&str, &str) -> Option<String> + Send + 'static) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        let mut held = Vec::new();
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut len = 0usize;
            let mut request_line = false;
            let mut first = String::new();
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                    break;
                }
                if !request_line {
                    first = line.trim_end().to_string();
                }
                request_line = true;
                if let Some((k, v)) = line.split_once(':') {
                    if k.trim().eq_ignore_ascii_case("content-length") {
                        len = v.trim().parse().unwrap_or(0);
                    }
                }
            }
            // the HTTP client may open a spare connection and close it unused: not a request
            if !request_line {
                continue;
            }
            let mut body = vec![0u8; len];
            if reader.read_exact(&mut body).is_err() {
                continue;
            }
            match answer(&first, &String::from_utf8_lossy(&body)) {
                Some(reply) => {
                    let _ = stream.write_all(reply.as_bytes());
                }
                None => held.push(stream),
            }
        }
    });
    url
}

impl Chain {
    /// None when `anvil` is not installed.
    fn start(test: &str) -> Option<Chain> {
        Self::start_with(test, &[])
    }

    /// The same, with more arguments for anvil (`--prune-history`, for a node
    /// that keeps only recent state).
    fn start_with(test: &str, more: &[&str]) -> Option<Chain> {
        Self::start_from("anvil", test, more)
    }

    /// The same, with the anvil binary named: a stand-in in the test of #525.
    fn start_from(bin: &str, test: &str, more: &[&str]) -> Option<Chain> {
        // a port that answers before this test's anvil exists is another listener's (a test's
        // stand-in server, the CLI under test, another process): draw again
        let port = loop {
            let port = free_port();
            if TcpStream::connect(format!("127.0.0.1:{port}")).is_err() {
                break port;
            }
        };
        let code: Value = serde_json::from_str(
            &std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/chain-code.json")).unwrap(),
        )
        .unwrap();
        // Base has the RIP-7212 P-256 precompile; give anvil the same, so P-256
        // costs what it costs there (~3.5k gas, not the Solidity verifier's
        // ~300k). Older anvils call it --odyssey, newer ones ship it with Osaka;
        // a plain anvil still works through the VERIFIER in the fixture.
        // A set is kept when the port answers and left when the process exits,
        // however long either takes: anvil 1.11.0 rejects --odyssey, on a cold
        // start later than any fixed wait (#525).
        let started = Instant::now();
        let mut ended = Vec::new();
        let mut anvil = None;
        'sets: for extra in [&["--odyssey"][..], &["--hardfork", "osaka"][..], &[][..]] {
            let mut child = Command::new(bin)
                .args(["--port", &port.to_string(), "--silent"])
                .args(extra)
                .args(more)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .ok()?;
            loop {
                if TcpStream::connect(format!("127.0.0.1:{port}")).is_ok() {
                    // the port answers; an anvil that has ended by now could not have bound it,
                    // and another listener answers in its place (one that appeared after the look)
                    if let Ok(Some(status)) = child.try_wait() {
                        panic!("anvil did not start: port {port} answers, but anvil ended with {status}; another listener holds the port");
                    }
                    anvil = Some(child);
                    break 'sets;
                }
                if let Ok(Some(status)) = child.try_wait() {
                    ended.push(format!("{extra:?}: {status}"));
                    break;
                }
                if started.elapsed() > Duration::from_secs(20) {
                    let _ = child.kill();
                    let _ = child.wait();
                    ended.push(format!("{extra:?}: no port in 20 s, killed"));
                    break 'sets;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        let Some(anvil) = anvil else { panic!("anvil did not start: {}", ended.join("; ")) };
        let dir = std::env::temp_dir().join(format!("agent-signer-it-{test}-{}-{port}", std::process::id()));
        let pruned = more.contains(&"--prune-history");
        let chain = Chain { anvil, url: format!("http://127.0.0.1:{port}"), dir, code, test: test.to_string(), pruned };
        std::fs::create_dir_all(&chain.dir).unwrap();
        chain.install();
        Some(chain)
    }

    fn rpc(&self, method: &str, params: Value) -> Value {
        let body = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}).to_string();
        let v: Value = serde_json::from_str(&http_post(&self.url, &body)).unwrap();
        if let Some(e) = v.get("error") {
            panic!("{method}: {e}");
        }
        v["result"].clone()
    }

    fn addr(&self, name: &str) -> String {
        self.code["contracts"][name]["address"].as_str().unwrap().to_string()
    }

    /// ZeroDev's FactoryStaker as it stands on the chains the project runs on
    /// (issue #102): it approves Kernel's factory and holds 0.1 ETH of stake
    /// at the EntryPoint with a day's unstake delay. Its code is installed
    /// without its storage, so an owner is written into Solady's owner slot
    /// and does the two things the real owner did.
    fn stake_the_factory_staker(&self) {
        let staker = self.addr("kernelFactoryStaker");
        let owner: Address = FACILITATOR.parse().unwrap();
        // Solady Ownable: _OWNER_SLOT
        let slot = "0xffffffffffffffffffffffffffffffffffffffffffffffffffffffff74873927";
        self.rpc("anvil_setStorageAt", json!([staker, slot, B256::left_padding_from(owner.as_slice()).to_string()]));
        let factory: Address = self.addr("kernelFactory").parse().unwrap();
        let entry: Address = self.addr("entryPoint").parse().unwrap();
        let call = |signature: &str, args: Vec<u8>, value: &str| {
            let data = [&alloy::primitives::keccak256(signature)[..4], &args[..]].concat();
            let tx = json!({"from": FACILITATOR, "to": staker, "data": Bytes::from(data).to_string(), "value": value, "gas": "0x989680"});
            let hash = self.rpc("eth_sendTransaction", json!([tx]));
            let started = Instant::now();
            loop {
                let r = self.rpc("eth_getTransactionReceipt", json!([hash]));
                if !r.is_null() {
                    assert_eq!(r["status"], "0x1", "{signature} reverted: {r}");
                    break;
                }
                assert!(started.elapsed() < Duration::from_secs(10), "{signature}: no receipt");
                std::thread::sleep(Duration::from_millis(50));
            }
        };
        call("approveFactory(address,bool)", (factory, true).abi_encode(), "0x0");
        call("stake(address,uint32)", (entry, 86_400u32).abi_encode(), "0x16345785d8a0000");
    }

    fn install(&self) {
        for (_, c) in self.code["contracts"].as_object().unwrap() {
            self.rpc("anvil_setCode", json!([c["address"], c["code"]]));
        }
        if std::env::var("ERC7562_TRACE_DIR").is_ok() {
            self.rpc("anvil_setCode", json!([TRACE_VIA[1], forwarder(&self.addr("entryPoint"))]));
            self.rpc("anvil_setCode", json!([TRACE_VIA[0], forwarder(TRACE_VIA[1])]));
        }
        let deployments = json!({
            "chainId": 31337,
            "entryPoint": self.addr("entryPoint"), "kernel": self.addr("kernel"), "kernelFactory": self.addr("kernelFactory"),
            "kernelFactoryStaker": self.addr("kernelFactoryStaker"),
            "p256Validator": self.addr("p256Validator"), "p256RecoveryValidator": self.addr("p256RecoveryValidator"),
            "timelockedP256RecoveryValidator": self.addr("timelockedP256RecoveryValidator"),
            "p256Signer": self.addr("p256Signer"), "agentPolicy": self.addr("agentPolicy"),
            "safeNonceAssert": self.addr("safeNonceAssert"), "demoCounter": self.addr("demoCounter"),
            "safeShapes": self.addr("safeShapes"),
        });
        std::fs::write(self.dir.join("deployments.json"), deployments.to_string()).unwrap();
        self.stake_the_factory_staker();
        std::fs::write(self.dir.join("gas.key"), GAS_KEY).unwrap();
        std::fs::write(
            self.dir.join(".env"),
            format!("RPC_URL={}\nGAS_WALLET_KEYFILE={}\n", self.url, self.dir.join("gas.key").display()),
        )
        .unwrap();
    }

    fn call(&self, to: &str, data: Vec<u8>) -> Vec<u8> {
        let out = self.rpc("eth_call", json!([{"to": to, "data": Bytes::from(data).to_string()}, "latest"]));
        hex::decode(out.as_str().unwrap().trim_start_matches("0x")).unwrap()
    }

    fn counter(&self) -> U256 {
        U256::from_be_slice(&self.call(&self.addr("demoCounter"), countCall {}.abi_encode()))
    }

    fn now(&self) -> u64 {
        let b = self.rpc("eth_getBlockByNumber", json!(["latest", false]));
        u64::from_str_radix(b["timestamp"].as_str().unwrap().trim_start_matches("0x"), 16).unwrap()
    }

    fn advance(&self, secs: u64) {
        self.rpc("evm_increaseTime", json!([secs]));
        self.rpc("evm_mine", json!([]));
    }

    /// The chain's clock to a second into the next budget period of `period` seconds, so
    /// that the steps after it share a period and none is near its end, wherever in a period
    /// the machine's clock stands (#499). anvil's clock is the machine's until a test moves
    /// it, and its latest block stands still until a transaction comes. An agent operation
    /// built in a period's last 20 seconds waits for the latest block to enter the next
    /// period; on anvil none comes, so the CLI stops waiting 30 s after the period's end by
    /// the machine's clock and names the period of that block, which has ended when the
    /// operation is mined: `AA22 expired or not due`.
    fn to_period_start(&self, period: u64) {
        self.advance(period - self.now() % period + 1);
    }

    /// Send a transaction from an anvil-unlocked account and wait for it.
    fn send_from(&self, from: &str, to: Option<&str>, data: Vec<u8>) -> Value {
        let mut tx = json!({"from": from, "data": Bytes::from(data).to_string(), "gas": "0x989680"});
        if let Some(to) = to {
            tx["to"] = json!(to);
        }
        let hash = self.rpc("eth_sendTransaction", json!([tx]));
        let started = Instant::now();
        let receipt = loop {
            let r = self.rpc("eth_getTransactionReceipt", json!([hash]));
            if !r.is_null() || started.elapsed() > Duration::from_secs(10) {
                break r;
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        assert_eq!(receipt["status"], "0x1", "transaction from {from} reverted: {receipt}");
        receipt
    }

    /// The CLI with this chain's `.env`, never the developer's.
    fn command(&self, args: &[&str]) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_agent-signer"));
        cmd.args(args).env_remove("BASE_SEPOLIA_RPC_URL");
        if args.first() != Some(&"key") {
            // `key` commands talk to a device, not to the chain
            cmd.args(["--env-file", self.dir.join(".env").to_str().unwrap()]);
        }
        cmd.env_remove("BASE_SEPOLIA_RPC_URL")
            .env_remove("BUNDLER_URL")
            .env_remove("GAS_WALLET_KEYFILE")
            .env_remove("GAS_TOKEN_PAYMASTER")
            .env_remove("RPC_TIMEOUT_SECS");
        cmd
    }

    /// Run the CLI. Its standard input is closed, as for any command nobody answers.
    fn cli(&self, args: &[&str]) -> Output {
        self.command(args).output().unwrap()
    }

    /// `owner set-root` to a key on another machine (issue #51): the command prints a
    /// challenge and waits on its standard input for the proof.
    fn handover(&self, args: &[&str]) -> Handover {
        let mut child = self.command(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let mut out = BufReader::new(child.stdout.take().unwrap());
        let mut challenge = String::new();
        out.read_line(&mut challenge).unwrap();
        assert!(challenge.starts_with("tpmsign-handover-challenge:1:"), "no challenge from {args:?}: {challenge:?}");
        Handover { child, out, challenge: challenge.trim().to_string() }
    }

    /// `key prove` on "the machine that holds the key": the proof line for `challenge`.
    fn prove(&self, holder: &Key, challenge: &str) -> String {
        let said = self.ok(&["key", "prove", "--key", &spec(holder), "--challenge", challenge]);
        said.lines().find(|l| l.starts_with("tpmsign-handover-proof:1:")).unwrap_or_else(|| panic!("no proof in: {said}")).to_string()
    }

    // a failure names the test's own line, not this helper's (#509: a step was taken for another)
    #[track_caller]
    fn ok(&self, args: &[&str]) -> String {
        let out = self.cli(args);
        let (stdout, stderr) = (String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert!(out.status.success(), "agent-signer {args:?} failed:\n{stderr}\n{stdout}");
        format!("{stdout}{stderr}")
    }

    #[track_caller]
    fn fails(&self, args: &[&str]) -> String {
        let out = self.cli(args);
        let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert!(!out.status.success(), "agent-signer {args:?} was expected to fail:\n{text}");
        text
    }
}

/// A handover that has printed its challenge and waits for the proof.
struct Handover {
    child: Child,
    out: BufReader<std::process::ChildStdout>,
    challenge: String,
}

impl Handover {
    /// Paste a line and leave the command waiting for the next.
    fn say(&mut self, line: &str) {
        writeln!(self.child.stdin.as_mut().unwrap(), "{line}").unwrap();
    }

    /// Paste `proof` and let the command finish: whether it succeeded, and all it said.
    fn answer(mut self, proof: &str) -> (bool, String) {
        writeln!(self.child.stdin.take().unwrap(), "{proof}").unwrap();
        let mut said = String::new();
        self.out.read_to_string(&mut said).unwrap();
        let rest = self.child.wait_with_output().unwrap();
        (rest.status.success(), format!("{said}{}", String::from_utf8_lossy(&rest.stderr)))
    }
}

// ---------------------------------------------------------------- keys and configs

struct Key {
    scalar: String,
    x: String,
    y: String,
}

fn key(n: u8) -> Key {
    let mut bytes = [0u8; 32];
    bytes[31] = n;
    bytes[0] = 0x11;
    let sk = SigningKey::from_bytes(&bytes.into()).unwrap();
    let point = sk.verifying_key().to_sec1_point(false);
    Key {
        scalar: format!("0x{}", hex::encode(bytes)),
        x: format!("0x{}", hex::encode(point.x().unwrap())),
        y: format!("0x{}", hex::encode(point.y().unwrap())),
    }
}

/// A test key as a config names it: what `--new-key` and `key prove --key` take.
fn spec(k: &Key) -> String {
    json!({"software": k.scalar}).to_string()
}

struct Cfg<'a> {
    owner: &'a Key,
    agent: &'a Key,
    permission: &'a str,
    allow: Vec<(String, &'a str)>,
    account: Option<String>,
    recovery: Option<&'a Key>,
    valid_after: u64,
    valid_until: u64,
    tokens: Value,
}

impl Chain {
    fn config(&self, name: &str, c: &Cfg) -> String {
        let mut v = json!({
            "deployments": self.dir.join("deployments.json"),
            "owner": {"software": c.owner.scalar},
            "ownerPublicKey": {"x": c.owner.x, "y": c.owner.y},
            "agent": {"software": c.agent.scalar},
            "agentPublicKey": {"x": c.agent.x, "y": c.agent.y},
            "permissionId": c.permission,
            "salt": "0x0",
            "policy": {
                "allow": c.allow.iter().map(|(t, s)| json!({"target": t, "selector": s})).collect::<Vec<_>>(),
                "maxValuePerOp": "1000",
                "budget": "1000000000000000000",
                // the gas price ceiling every new mandate has (#514): far above the local chain's fees
                "maxFeePerGas": "100000000000",
                "validAfter": c.valid_after,
                "validUntil": c.valid_until,
            },
        });
        if let Some(a) = &c.account {
            v["account"] = json!(a);
        }
        if let Some(r) = c.recovery {
            v["recovery"] = json!({"software": r.scalar});
            v["recoveryDelay"] = json!("none"); // a test of a delay says its own (`with_delay`)
        }
        if !c.tokens.is_null() {
            v["policy"]["tokens"] = c.tokens.clone();
        }
        let path = self.dir.join(name);
        std::fs::write(&path, serde_json::to_string_pretty(&v).unwrap()).unwrap();
        path.to_str().unwrap().to_string()
    }

    /// Fund and deploy an account through its first agent operation (a demo
    /// increment); returns its address.
    fn deploy(&self, cfg: &str) -> String {
        let init = self.ok(&["account", "init-data", "--agent", cfg]);
        let account = init.lines().find_map(|l| l.strip_prefix("account:")).unwrap().trim().to_string();
        // the first operation names the staked factory, not Kernel's own (issue #102)
        let init_code = init.lines().find_map(|l| l.strip_prefix("initCode:")).unwrap().trim().to_lowercase();
        let staker = self.addr("kernelFactoryStaker").to_lowercase();
        assert!(init_code.starts_with(&staker), "initCode names {}", &init_code[..42]);
        self.ok(&["account", "fund", "--agent", cfg, "--wei", "1000000000000000000"]);
        let before = self.counter();
        self.ok(&["demo", "--agent", cfg]);
        assert_eq!(self.counter(), before + U256::from(1), "the first operation deploys the account and runs");
        // ... and the account is where Kernel's factory puts it, with code
        assert!(self.rpc("eth_getCode", json!([account, "latest"])).as_str().unwrap().len() > 2, "no code at {account}");
        account
    }
}

macro_rules! chain_or_skip {
    ($name:expr, $more:expr) => {
        match Chain::start_with($name, $more) {
            Some(c) => c,
            None => {
                eprintln!("skipping: anvil (Foundry) is not on PATH");
                return;
            }
        }
    };
    ($name:expr) => {
        match Chain::start($name) {
            Some(c) => c,
            None => {
                eprintln!("skipping: anvil (Foundry) is not on PATH");
                return;
            }
        }
    };
}

fn far_future(chain: &Chain) -> u64 {
    chain.now() + 365 * 24 * 3600
}

// ---------------------------------------------------------------- tests

/// anvil 1.11.0 rejects `--odyssey`, and on a cold start says so later than the 300 ms the
/// harness once waited: it kept the dying process and waited for a port that never opened (#525).
/// The stand-in says so after 500 ms and runs the anvil on PATH otherwise; the chain starts on the
/// next set. It is named to this chain alone, so the tests beside it keep their anvil.
#[cfg(unix)]
#[test]
fn a_late_refusal_of_odyssey_moves_on_to_the_next_set() {
    if Command::new("anvil").arg("--version").output().is_err() {
        eprintln!("skipping: anvil (Foundry) is not on PATH");
        return;
    }
    let stand_in = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/anvil-late-odyssey.sh");
    let chain = Chain::start_from(stand_in, "late-odyssey", &[]).expect("the stand-in runs");
    assert_eq!(chain.rpc("eth_chainId", json!([])), "0x7a69");
    assert_eq!(chain.counter(), U256::ZERO, "the fixture is installed");
}

/// After a revoke there is nothing to rotate: the CLI says so before the owner signs and names
/// `permission add`, which installs the same id again for a new agent key (docs/FAQ.md, "My
/// agent's computer was hacked").
#[test]
fn a_revoked_permission_is_added_again_not_rotated() {
    let chain = chain_or_skip!("revoked-then-added");
    let (owner, agent, agent2) = (key(1), key(2), key(3));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    let base = Cfg {
        owner: &owner, agent: &agent, permission: "0x74657331", allow: vec![(counter.clone(), INCREMENT)],
        account: None, recovery: None, valid_after: 0, valid_until: until, tokens: Value::Null,
    };
    let cfg = chain.config("agent.json", &base);
    // before the account exists the rotation never reaches the chain's read: an unpinned config
    // and a pinned address with nothing there are each refused in a sentence
    let why = chain.fails(&["permission", "rotate", "--agent", &cfg, "--old-id", "0x74657331"]);
    assert!(why.contains("pin the deployed account in the config"), "{why}");
    let nowhere = chain.config(
        "nowhere.json",
        &Cfg {
            account: Some("0x00000000000000000000000000000000000a11ce".to_string()), allow: vec![(counter.clone(), INCREMENT)],
            tokens: Value::Null, ..base
        },
    );
    let why = chain.fails(&["permission", "rotate", "--agent", &nowhere, "--old-id", "0x74657331"]);
    assert!(why.contains("but nothing is deployed there"), "{why}");
    let account = chain.deploy(&cfg);
    chain.ok(&["permission", "revoke", "--agent", &cfg, "--id", "0x74657331"]);
    chain.fails(&["demo", "--agent", &cfg]);

    let again = chain.config("again.json", &Cfg { agent: &agent2, account: Some(account.clone()), ..base });
    let why = chain.fails(&["permission", "rotate", "--agent", &again, "--old-id", "0x74657331"]);
    assert!(why.contains("permission 0x74657331 is not installed on this account"), "{why}");
    assert!(why.contains("`permission add`") && !why.contains("userOpHash"), "said before anything is signed: {why}");
    // an id never added is refused the same way
    let why = chain.fails(&["permission", "rotate", "--agent", &again, "--old-id", "0x6e657665"]);
    assert!(why.contains("permission 0x6e657665 is not installed on this account"), "{why}");

    chain.ok(&["permission", "add", "--agent", &again]);
    let before = chain.counter();
    chain.ok(&["demo", "--agent", &again]);
    assert_eq!(chain.counter(), before + U256::from(1));
    chain.fails(&["demo", "--agent", &cfg]);
    assert_eq!(chain.counter(), before + U256::from(1), "the revoked key moved nothing");
}

/// Deploy, act within the mandate, be refused outside it, inspect, rotate,
/// revoke.
#[test]
fn agent_lifecycle() {
    let chain = chain_or_skip!("lifecycle");
    let (owner, agent, agent2, agent3) = (key(1), key(2), key(3), key(4));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    let base = Cfg {
        owner: &owner, agent: &agent, permission: "0x74657331", allow: vec![(counter.clone(), INCREMENT)],
        account: None, recovery: None, valid_after: 0, valid_until: until, tokens: Value::Null,
    };
    let cfg = chain.config("agent.json", &base);
    let account = chain.deploy(&cfg);

    // the agent's own account is never a valid target: the CLI refuses the
    // mandate before anything is signed (the policy would refuse it on chain)
    let selfish = chain.config(
        "selfish.json",
        &Cfg {
            owner: &owner, agent: &agent, permission: "0x73656c66", allow: vec![(account.clone(), "0x12345678")],
            account: Some(account.clone()), recovery: None, valid_after: 0, valid_until: until, tokens: Value::Null,
        },
    );
    let refused = chain.fails(&["permission", "add", "--agent", &selfish]);
    assert!(refused.contains("never a valid target for the agent"), "{refused}");

    // Permit2 is never a valid target either: its own `approve` would hand a
    // token's allowance to any address, a call no policy reads
    let permit2 = chain.config(
        "permit2.json",
        &Cfg {
            owner: &owner, agent: &agent, permission: "0x70726d32",
            allow: vec![("0x000000000022d473030f116ddee9f6b43ac78ba3".to_string(), "0x87517c45")],
            account: Some(account.clone()), recovery: None, valid_after: 0, valid_until: until, tokens: Value::Null,
        },
    );
    let refused = chain.fails(&["permission", "add", "--agent", &permit2]);
    assert!(refused.contains("never a valid target for the agent") && refused.contains("Permit2"), "{refused}");

    // a payee list: the mandate installs on the deployed policy (the harness runs Base
    // Sepolia's code) and the chain reports the list as the config states it. That a
    // transfer outside the list is refused is the contract tests' part: the "token"
    // here is the demo counter, which has no transfer to run
    let listed = chain.config(
        "listed.json",
        &Cfg {
            owner: &owner, agent: &agent, permission: "0x6c697374", allow: vec![(counter.clone(), "0xa9059cbb")],
            account: Some(account.clone()), recovery: None, valid_after: 0, valid_until: until,
            tokens: json!([{"token": counter, "maxPerOp": "1", "budget": "2", "payees": ["0x00000000000000000000000000000000000000d1"]}]),
        },
    );
    chain.ok(&["permission", "add", "--agent", &listed]);
    let shown = chain.ok(&["permission", "show", "--agent", &listed]);
    assert!(shown.contains("ok payee") && shown.to_lowercase().contains("00000000000000000000000000000000000000d1"), "{shown}");
    assert!(!shown.contains("DIFF"), "{shown}");
    // #405: what the permission was installed with, read from the transaction that installed it (here an
    // operation of the owner's) and each entry read back from the chain: the same three, and no more
    let shown = chain.ok(&["permission", "show", "--agent", &listed, "--installed", "--check"]).to_lowercase();
    let (_, list) = shown.split_once("installed:      by the transaction 0x").expect(&shown);
    for entry in [
        format!("  ok allow           {counter} 0xa9059cbb\n"),
        format!("  ok token           {counter} 1 per operation, 2 budget, x402 off\n"),
        format!("  ok payee           {counter} -> 0x00000000000000000000000000000000000000d1\n"),
        // the gas price ceiling every new mandate has (#514)
        "  ok maxfeepergas    100000000000 wei\n".to_string(),
    ] {
        assert!(list.contains(&entry.to_lowercase()), "{entry}{shown}");
    }
    assert_eq!(list.lines().filter(|l| l.starts_with("  ok ")).count(), 4, "{shown}");
    // the line that points to `--installed` is for a reading without it
    assert!(!shown.contains("diff ") && !shown.contains("not listed here"), "{shown}");
    assert!(chain.ok(&["permission", "show", "--agent", &listed]).contains("`permission show --installed` reads them"));
    // the install's block is found from the chain's earlier state; `--from-block` reads the policy's logs
    // instead, for an RPC without that state, and gives the same list
    let from_logs = chain.ok(&["permission", "show", "--agent", &listed, "--installed", "--check", "--from-block", "0"]).to_lowercase();
    let (_, logged) = from_logs.split_once("installed:      by the transaction 0x").expect(&from_logs);
    let entries = |text: &str| text.lines().filter(|l| l.starts_with("  ok ")).map(str::to_string).collect::<Vec<_>>();
    assert!(logged.contains("rests on the rpc: its logs for the blocks 0..") && list.contains("which puts the install in block"), "{from_logs}{shown}");
    assert_eq!(logged.split_once(" (block").map(|(tx, _)| tx), list.split_once(" (block").map(|(tx, _)| tx), "the same transaction");
    assert_eq!(entries(logged), entries(list));
    // a config for the same permission that names another call and no token: what the chain allows
    // beyond it is listed, each line a difference, and `--check` answers with 2 (an error is 1)
    let fewer = chain.config(
        "fewer.json",
        &Cfg {
            owner: &owner, agent: &agent, permission: "0x6c697374", allow: vec![(counter.clone(), INCREMENT)],
            account: Some(account.clone()), recovery: None, valid_after: 0, valid_until: until, tokens: Value::Null,
        },
    );
    let out = chain.cli(&["permission", "show", "--agent", &fewer, "--installed", "--check"]);
    let shown = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)).to_lowercase();
    assert_eq!(out.status.code(), Some(2), "{shown}");
    let (above, list) = shown.split_once("installed:      by the transaction 0x").expect(&shown);
    assert!(above.contains("diff allow") && above.contains("in the config, not allowed on chain"), "{shown}");
    for entry in [
        format!("diff allow           {counter} 0xa9059cbb  — on chain, not in the config\n"),
        format!("diff token           {counter} 1 per operation, 2 budget, x402 off  — on chain, not in the config\n"),
        format!("diff payee           {counter} -> 0x00000000000000000000000000000000000000d1  — on chain, not in the config\n"),
    ] {
        assert!(list.contains(&entry.to_lowercase()), "{entry}{shown}");
    }
    assert!(shown.contains("check:          4 line(s) where the chain is not as the config says"), "{shown}");
    // without `--check` the differences are printed and the exit code says only that the chain was read
    chain.ok(&["permission", "show", "--agent", &fewer, "--installed"]);
    // an install before the blocks looked at is not found, and nothing is listed as if it were whole
    let unread = chain.fails(&["permission", "show", "--agent", &listed, "--installed", "--from-block", "4000000000"]);
    assert!(unread.contains("no install of the permission 0x6c697374") && unread.contains("--from-block") && !unread.contains("installed:"), "{unread}");
    // a token with limits and no word on who may be paid, or the word "anyone" (#514): the config
    // loads (status and revoke still work from it), but no mandate is installed, and the refusal
    // names the token, its two forms and how a mandate installed open is closed
    let payees_as = |name: &str, permission: &str, payees: Option<Value>| {
        let mut token = json!({"token": counter, "maxPerOp": "1", "budget": "2"});
        if let Some(p) = payees {
            token["payees"] = p;
        }
        chain.config(
            name,
            &Cfg {
                owner: &owner, agent: &agent, permission, allow: vec![(counter.clone(), "0xa9059cbb")],
                account: Some(account.clone()), recovery: None, valid_after: 0, valid_until: until, tokens: json!([token]),
            },
        )
    };
    let forms = [
        "Give it \"payees\": [\"<address>\", …], the only addresses it may be transferred to".to_string(),
        "or \"payees\": \"none\", paid to nobody".to_string(),
        "`permission review --out <file> --close-payees` writes its config with the addresses the agent paid".to_string(),
        format!("`permission rotate --old-id <id> --add-payee {} <address>`", counter.parse::<Address>().unwrap()),
    ];
    let silent = payees_as("silent.json", "0x73696c65", None);
    chain.ok(&["account", "status", "--agent", &silent]);
    let refused = chain.fails(&["permission", "add", "--agent", &silent]);
    assert!(refused.contains("does not say who may be paid") && refused.contains("is not read as \"none\""), "{refused}");
    assert!(forms.iter().all(|f| refused.contains(f.as_str())), "{refused}");
    let open = payees_as("open.json", "0x6f70656e", Some(json!("anyone")));
    let refused = chain.fails(&["permission", "add", "--agent", &open]);
    assert!(refused.contains("says \"payees\": \"anyone\", under which the agent picks who is paid, and no new mandate says so"), "{refused}");
    assert!(forms.iter().all(|f| refused.contains(f.as_str())), "{refused}");
    // nor a rotation to it
    let refused = chain.fails(&["permission", "rotate", "--agent", &open, "--old-id", "0x6c697374", "--dry-run"]);
    assert!(refused.contains("says \"payees\": \"anyone\""), "{refused}");
    // "none" beside a transfer of the token, which would name the recipient: refused
    let refused = chain.fails(&["permission", "add", "--agent", &payees_as("none.json", "0x6e6f6e65", Some(json!("none")))]);
    assert!(refused.contains("is paid to nobody (\"payees\": \"none\"), and `allow` lists 0xa9059cbb on it"), "{refused}");
    let stated = payees_as("stated.json", "0x73746174", Some(json!(["0x00000000000000000000000000000000000000d1"])));
    chain.ok(&["permission", "add", "--agent", &stated]);

    // outside the mandate: a transfer to an outsider is refused, nothing moves
    let refused = chain.fails(&["op", "send", "--agent", &cfg, "--target", "0x000000000000000000000000000000000000dEaD", "--wei", "1"]);
    assert!(refused.contains("3e4983f6") || refused.to_lowercase().contains("policy"), "{refused}");

    // a resend with the first attempt's EntryPoint nonce can never execute twice
    let sent: Value = serde_json::from_str(
        chain.ok(&["op", "send", "--agent", &cfg, "--target", &counter, "--data", INCREMENT, "--json"]).lines().find(|l| l.starts_with('{')).unwrap(),
    )
    .unwrap();
    let nonce = sent["nonce"].as_str().unwrap().to_string();
    let before = chain.counter();
    let again = chain.fails(&["op", "send", "--agent", &cfg, "--target", &counter, "--data", INCREMENT, "--nonce", &nonce]);
    assert!(again.contains("already used"), "{again}");
    assert_eq!(chain.counter(), before);

    // the chain enforces exactly the config
    let pinned = chain.config("pinned.json", &Cfg { account: Some(account.clone()), ..base });
    let shown = chain.ok(&["permission", "show", "--agent", &pinned]);
    assert!(shown.contains("ok agent key") && !shown.contains("DIFF"), "{shown}");
    // #405: this permission came with the account's creation, in the first operation's `initCode`:
    // its one entry is read from there
    let installed = chain.ok(&["permission", "show", "--agent", &pinned, "--installed", "--check"]).to_lowercase();
    let (_, list) = installed.split_once("installed:      by the transaction 0x").expect(&installed);
    assert!(list.contains(&format!("  ok allow           {counter} {INCREMENT}\n").to_lowercase()), "{installed}");
    // and the gas price ceiling every new mandate has (#514)
    assert!(list.contains("  ok maxfeepergas    100000000000 wei\n"), "{installed}");
    assert_eq!(list.lines().filter(|l| l.starts_with("  ok ") || l.starts_with("diff ")).count(), 2, "{installed}");
    // the key is shown whole, with its fingerprint: nothing is cut (issue #115)
    let whole = |k: &Key| vec![format!("fingerprint {}", fingerprint_of(k)), format!("x = {}", k.x), format!("y = {}", k.y)];
    for part in whole(&agent) {
        assert!(shown.contains(&part), "{part}\n{shown}");
    }
    assert!(!shown.contains('…'), "{shown}");
    // the sample output in docs/AGENT_CONFIG.md is this key's
    assert_eq!(fingerprint_of(&agent), "BPQBJ-WZ7L7-7AHTA-QCCMZ");
    assert_eq!(agent.x, "0x2f23ebb1c38db28363df39984086922a0585f3fa7fd315d8925ebd1663548c9f");
    // a config that names another agent key: both keys can be read and told apart
    let other = key(7);
    let differs = chain.config("other-key.json", &Cfg { agent: &other, account: Some(account.clone()), ..base_cfg(&owner, &other, &counter, until) });
    let shown = chain.ok(&["permission", "show", "--agent", &differs]);
    assert!(shown.contains("DIFF agent key       chain:") && shown.contains("config: fingerprint"), "{shown}");
    for part in whole(&agent).into_iter().chain(whole(&other)) {
        assert!(shown.contains(&part), "{part}\n{shown}");
    }
    assert!(!shown.contains('…'), "{shown}");

    // rotate to a new agent key under a new id: the old permission is gone
    let rotated = chain.config(
        "rotated.json",
        &Cfg { agent: &agent2, permission: "0x74657332", account: Some(account.clone()), ..base_cfg(&owner, &agent, &counter, until) },
    );
    chain.ok(&["permission", "rotate", "--agent", &rotated, "--old-id", "0x74657331"]);
    chain.fails(&["demo", "--agent", &pinned]);
    let before = chain.counter();
    chain.ok(&["demo", "--agent", &rotated]);
    assert_eq!(chain.counter(), before + U256::from(1));

    // rotate in place: the config's own id as `--old-id` puts a new agent key under the same
    // permission, its spent amounts carried; the replaced key signs nothing any more
    let in_place = chain.config(
        "in-place.json",
        &Cfg { agent: &agent3, permission: "0x74657332", account: Some(account.clone()), ..base_cfg(&owner, &agent, &counter, until) },
    );
    let replaced = chain.ok(&["permission", "rotate", "--agent", &in_place, "--old-id", "0x74657332"]);
    assert!(replaced.contains("carried over from 0x74657332"), "{replaced}");
    chain.fails(&["demo", "--agent", &rotated]);
    let before = chain.counter();
    chain.ok(&["demo", "--agent", &in_place]);
    assert_eq!(chain.counter(), before + U256::from(1));
    let rotated = in_place;

    // revoke --dry-run (#405) prints the account and the call, and sends nothing: the agent still acts
    let dry = chain.ok(&["permission", "revoke", "--agent", &rotated, "--id", "0x74657332", "--dry-run"]);
    assert!(dry.to_lowercase().contains(&format!("account:  {}", account.to_lowercase())), "{dry}");
    let call = dry.lines().find_map(|l| l.strip_prefix("callData: 0x")).unwrap_or_else(|| panic!("no callData line:\n{dry}")).to_string();
    let before = chain.counter();
    chain.ok(&["demo", "--agent", &rotated]);
    assert_eq!(chain.counter(), before + U256::from(1));

    // revoke: the agent can do nothing any more, and the call sent is the one the dry run printed
    let revoked = chain.ok(&["permission", "revoke", "--agent", &rotated, "--id", "0x74657332"]);
    let tx = revoked.split("revoked permission ").nth(1).and_then(|r| r.split("tx ").nth(1)).and_then(|r| r.split_whitespace().next()).unwrap();
    let sent = chain.rpc("eth_getTransactionByHash", json!([tx]));
    assert!(sent["input"].as_str().unwrap().contains(&call), "the dry run printed {call}, and the transaction carries another call");
    chain.fails(&["demo", "--agent", &rotated]);
}

/// The `phone` owner key spec as `key create --phone` prints it.
fn phone_spec(label: &str, k: &Key) -> Value {
    json!({"phone": {"label": label, "publicKey": {"x": k.x, "y": k.y}, "fingerprint": fingerprint_of(k)}})
}

fn fingerprint_of(k: &Key) -> String {
    let pk = hw_signer::PublicKey {
        x: hex::decode(&k.x[2..]).unwrap().try_into().unwrap(),
        y: hex::decode(&k.y[2..]).unwrap().try_into().unwrap(),
    };
    owner_core::fingerprint::fingerprint(&pk)
}

fn base_cfg<'a>(owner: &'a Key, agent: &'a Key, counter: &str, until: u64) -> Cfg<'a> {
    Cfg {
        owner, agent, permission: "0x74657331", allow: vec![(counter.to_string(), INCREMENT)],
        account: None, recovery: None, valid_after: 0, valid_until: until, tokens: Value::Null,
    }
}

/// A scheduled window: installed alongside, refused before it opens, used after.
#[test]
fn schedule_window() {
    let chain = chain_or_skip!("schedule");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    let account = chain.deploy(&chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until)));

    let opens = chain.now() + 3600;
    let window = chain.config(
        "window.json",
        &Cfg { permission: "0x77696e31", account: Some(account), valid_after: opens, valid_until: opens + 3600, ..base_cfg(&owner, &agent, &counter, until) },
    );
    chain.ok(&["permission", "add", "--agent", &window]);
    let early = chain.fails(&["demo", "--agent", &window]);
    assert!(early.contains("AA22") || early.to_lowercase().contains("not due") || early.to_lowercase().contains("expired"), "{early}");

    chain.advance(3700);
    let before = chain.counter();
    chain.ok(&["demo", "--agent", &window]);
    assert_eq!(chain.counter(), before + U256::from(1));
}

/// A chain whose base fee is 0 and whose last blocks paid no tip, as most of BNB Smart Chain
/// testnet's blocks are: alloy's fee estimate there is 1 wei, which that chain is not seen to mine.
/// anvil with base fee 0 and blocks without a transaction is such a chain, and its node asks
/// 1 gwei (`eth_gasPrice`). The gas wallet's two transactions, `account fund` and the
/// self-bundled `handleOps`, and the operation in it each pay at least the node's price.
#[test]
fn without_a_base_fee_or_tips_the_cli_pays_the_nodes_price() {
    let chain = chain_or_skip!("node-price", &["--base-fee", "0"]);
    let (owner, agent) = (key(1), key(2));
    let cfg = chain.config("agent.json", &base_cfg(&owner, &agent, &chain.addr("demoCounter"), far_future(&chain)));
    let wei = |v: &Value| u128::from_str_radix(v.as_str().unwrap().trim_start_matches("0x"), 16).unwrap();
    let price = wei(&chain.rpc("eth_gasPrice", json!([])));
    assert!(price > 1, "the node asks {price} wei");
    // twelve blocks without a transaction: the ten the estimate reads hold no tip
    let quiet = || chain.rpc("anvil_mine", json!(["0xc"]));
    let tx = |said: &str, after: &str| said.split(after).nth(1).and_then(|t| t.split_whitespace().next()).unwrap_or_else(|| panic!("no tx in: {said}")).to_string();
    quiet();
    let funded = tx(&chain.ok(&["account", "fund", "--agent", &cfg, "--wei", "1000000000000000000"]), ": tx ");
    quiet();
    let ran = tx(&chain.ok(&["demo", "--agent", &cfg]), "included: tx ");
    for hash in [&funded, &ran] {
        let receipt = chain.rpc("eth_getTransactionReceipt", json!([hash]));
        assert!(wei(&receipt["effectiveGasPrice"]) >= price, "{hash} paid under the node's {price} wei: {receipt}");
    }
    // the EntryPoint charges the operation min(maxFeePerGas, base fee + maxPriorityFeePerGas) a gas
    use alloy::sol_types::SolEvent;
    let receipt = chain.rpc("eth_getTransactionReceipt", json!([ran]));
    let event = receipt["logs"].as_array().unwrap().iter().find(|l| l["topics"][0] == json!(UserOperationEvent::SIGNATURE_HASH)).unwrap();
    // nonce, success, actualGasCost, actualGasUsed
    let data = hex::decode(event["data"].as_str().unwrap().trim_start_matches("0x")).unwrap();
    let (cost, used) = (U256::from_be_slice(&data[64..96]), U256::from_be_slice(&data[96..128]));
    assert!(cost >= U256::from(price) * used, "the operation paid {cost} for {used} gas, under the node's {price} wei a gas");

    // The ceiling `permission add` proposes where the config states none (AK8-12): from the
    // same fees, so never under the node's price. From alloy's estimate alone it was ten times
    // 1 wei here, a mandate whose every operation the chain would leave unmined
    let account = chain.ok(&["account", "init-data", "--agent", &cfg]).lines().find_map(|l| l.strip_prefix("account:").map(|a| a.trim().to_string())).unwrap();
    let proposed = chain.config("proposed.json", &Cfg { permission: "0x67617334", account: Some(account), ..base_cfg(&owner, &agent, &chain.addr("demoCounter"), far_future(&chain)) });
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&proposed).unwrap()).unwrap();
    v["policy"].as_object_mut().unwrap().remove("maxFeePerGas");
    std::fs::write(&proposed, v.to_string()).unwrap();
    quiet();
    let added = chain.ok(&["permission", "add", "--agent", &proposed]);
    let line = added.lines().find(|l| l.starts_with("gas ceiling:")).unwrap_or_else(|| panic!("no gas ceiling line:\n{added}"));
    let ceiling: u128 = line.split_whitespace().nth(2).unwrap().parse().unwrap();
    assert!(ceiling >= price, "a ceiling of {ceiling} wei under the node's {price}: {line}");
    assert_eq!(ceiling, price * 10, "ten times the node's price, where the estimate is under it: {line}");
    // and the agent's operation under that mandate is priced within it and mined
    quiet();
    let ran = tx(&chain.ok(&["demo", "--agent", &proposed]), "included: tx ");
    assert!(wei(&chain.rpc("eth_getTransactionReceipt", json!([ran]))["effectiveGasPrice"]) >= price);
}

/// The recovery drill of docs/RESILIENCE.md: the owner key is lost.
#[test]
fn recovery_drill() {
    let chain = chain_or_skip!("recovery");
    let (owner, agent, recovery, new_owner) = (key(1), key(2), key(4), key(5));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    let account = chain.deploy(&chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until)));
    let with = |name: &str, o: &Key| {
        chain.config(name, &Cfg { owner: o, recovery: Some(&recovery), account: Some(account.clone()), ..base_cfg(o, &agent, &counter, until) })
    };
    let old_cfg = with("old-owner.json", &owner);

    chain.ok(&["owner", "add-recovery", "--agent", &old_cfg]);
    let status = chain.ok(&["owner", "status", "--agent", &old_cfg]);
    assert!(status.contains("installed = true"), "{status}");
    // both keys whole, each with its fingerprint: the root key and the recovery key (issue #115)
    for (line, k) in [("root key:       ", &owner), ("recovery key:   ", &recovery)] {
        let text = format!("{line}fingerprint {}\n                x = {}\n                y = {}", fingerprint_of(k), k.x, k.y);
        assert!(status.contains(&text), "{text}\n{status}");
    }
    assert!(!status.contains('…'), "{status}");
    // a different recovery key is refused by the CLI's check against the
    // chain, before anything is signed
    let wrong = key(6);
    let wrong_cfg = chain.config(
        "wrong-recovery.json",
        &Cfg { owner: &owner, recovery: Some(&wrong), account: Some(account.clone()), ..base_cfg(&owner, &agent, &counter, until) },
    );
    let refused = chain.fails(&["owner", "recover", "--agent", &wrong_cfg]);
    assert!(refused.contains("not the one installed on the account"), "{refused}");
    // the refusal names both keys whole
    assert!(refused.contains(&format!("x = {}", wrong.x)) && refused.contains(&format!("x = {}", recovery.x)) && !refused.contains('…'), "{refused}");
    chain.ok(&["owner", "recover", "--agent", &old_cfg]);
    let validator = chain.addr("p256Validator");
    let public_key = format!("{},{}", new_owner.x, new_owner.y);
    // the new owner's key is on this machine: it shows that it can sign in the same command (issue #51)
    let said = chain.ok(&[
        "owner", "set-root", "--agent", &old_cfg, "--as-recovery", "--not-a-phone",
        "--validator", &validator, "--retire", &validator, "--public-key", &public_key, "--new-key", &spec(&new_owner),
    ]);
    assert!(said.contains(&format!("holds the key {} (signed a fresh challenge)", fingerprint_of(&new_owner))), "{said}");

    // the new owner signs root operations; the lost one is refused
    let new_cfg = with("new-owner.json", &new_owner);
    let before = chain.counter();
    chain.ok(&["op", "send", "--agent", &new_cfg, "--root", "--target", &counter, "--data", INCREMENT]);
    assert_eq!(chain.counter(), before + U256::from(1));
    let refused = chain.fails(&["op", "send", "--agent", &old_cfg, "--root", "--target", &counter, "--data", INCREMENT]);
    // refused by the CLI's root-key check, which reads the validator's key
    // from the chain; the validator's own AA24 is what the forge tests cover
    assert!(refused.contains("not the account's root key"), "{refused}");
    // and the agent permission survived the change of owner
    chain.ok(&["demo", "--agent", &new_cfg]);
}

/// Issue #114: the recovery key an account got first is not the one it has to keep. The
/// owner key replaces it in one operation (a file stolen, lost, or changing hands), after
/// which the old key recovers nothing and the new one does; and removes it, on an explicit
/// word, after which another can be installed again.
#[test]
fn the_recovery_key_is_replaced_and_removed() {
    let chain = chain_or_skip!("recovery-replace");
    let (owner, agent, first, second, third, new_owner) = (key(1), key(2), key(4), key(6), key(7), key(5));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    let account = chain.deploy(&chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until)));
    let with = |name: &str, o: &Key, r: &Key| {
        chain.config(name, &Cfg { owner: o, recovery: Some(r), account: Some(account.clone()), ..base_cfg(o, &agent, &counter, until) })
    };
    let (cfg1, cfg2) = (with("first.json", &owner, &first), with("second.json", &owner, &second));
    let status = |cfg: &str| chain.ok(&["owner", "status", "--agent", cfg]);

    // nothing to replace or remove yet
    let refused = chain.fails(&["owner", "replace-recovery", "--agent", &cfg1]);
    assert!(refused.contains("no recovery key is installed"), "{refused}");
    // a recovery key is a third key: not the owner's, not the agent's
    let (as_owner, as_agent) = (with("as-owner.json", &owner, &owner), with("as-agent.json", &owner, &agent));
    let refused = chain.fails(&["owner", "add-recovery", "--agent", &as_owner]);
    assert!(refused.contains("is the account's root key") && refused.contains(&owner.x) && refused.contains(&owner.y), "{refused}");
    let refused = chain.fails(&["owner", "add-recovery", "--agent", &as_agent]);
    assert!(refused.contains("is the agent's key") && refused.contains(&agent.x), "{refused}");
    chain.ok(&["owner", "add-recovery", "--agent", &cfg1]);
    for (cfg, why) in [(&as_owner, "is the account's root key"), (&as_agent, "is the agent's key")] {
        let refused = chain.fails(&["owner", "replace-recovery", "--agent", cfg, "--skip-key-check"]);
        assert!(refused.contains(why), "{refused}");
    }
    assert!(status(&cfg1).contains("installed = true"));
    // a second add is refused and names the command that does it
    let refused = chain.fails(&["owner", "add-recovery", "--agent", &cfg2]);
    assert!(refused.contains("already installed") && refused.contains("owner replace-recovery"), "{refused}");
    // the same key again is not a replacement
    let refused = chain.fails(&["owner", "replace-recovery", "--agent", &cfg1]);
    assert!(refused.contains("the one installed already"), "{refused}");

    // replaced: by default the new key shows here that it signs
    let out = chain.cli(&["owner", "replace-recovery", "--agent", &cfg2]);
    let (said, err) = (String::from_utf8_lossy(&out.stdout).to_string(), String::from_utf8_lossy(&out.stderr).to_string());
    assert!(out.status.success() && said.contains("recovery key replaced") && said.contains("the new recovery key signs"), "{said}\n{err}");
    assert!(err.contains(&format!("new recovery key: fingerprint {}", fingerprint_of(&second))) && err.contains(&second.x) && err.contains(&second.y), "{err}");
    assert!(status(&cfg2).contains("installed = true, may take root = true, is root now = false"));
    // the old file recovers nothing; the root did not move
    let refused = chain.fails(&["owner", "recover", "--agent", &cfg1]);
    assert!(refused.contains("not the one installed on the account"), "{refused}");
    let before = chain.counter();
    chain.ok(&["op", "send", "--agent", &cfg2, "--root", "--target", &counter, "--data", INCREMENT]);
    assert_eq!(chain.counter(), before + U256::from(1));

    // the new one does: it takes root, and while it is root it is not changed
    chain.ok(&["owner", "recover", "--agent", &cfg2]);
    for args in [vec!["owner", "replace-recovery", "--agent", &cfg1], vec!["owner", "remove-recovery", "--agent", &cfg2, "--leave-no-recovery"]] {
        let refused = chain.fails(&args);
        assert!(refused.contains("the recovery key is root now"), "{refused}");
    }
    let validator = chain.addr("p256Validator");
    chain.ok(&[
        "owner", "set-root", "--agent", &cfg2, "--as-recovery", "--not-a-phone", "--validator", &validator, "--retire", &validator,
        "--public-key", &format!("{},{}", new_owner.x, new_owner.y), "--new-key", &spec(&new_owner),
    ]);

    // the owner may leave the new key unopened, and is told what that leaves unshown
    let out = chain.cli(&["owner", "replace-recovery", "--agent", &with("new-first.json", &new_owner, &first), "--skip-key-check"]);
    let (said, err) = (String::from_utf8_lossy(&out.stdout).to_string(), String::from_utf8_lossy(&out.stderr).to_string());
    assert!(out.status.success() && said.contains("recovery key replaced") && !said.contains("signs"), "{said}\n{err}");
    assert!(err.contains("is not opened here (--skip-key-check)"), "{err}");

    // removing it takes the owner's explicit word
    let (new2, new3) = (with("new-second.json", &new_owner, &second), with("new-third.json", &new_owner, &third));
    let refused = chain.fails(&["owner", "remove-recovery", "--agent", &new2]);
    assert!(refused.contains("--leave-no-recovery") && status(&new2).contains("installed = true"), "{refused}");
    let said = chain.ok(&["owner", "remove-recovery", "--agent", &new2, "--leave-no-recovery"]);
    assert!(said.contains("recovery key removed"), "{said}");
    assert!(status(&new2).contains("installed = false, may take root = false"), "{}", status(&new2));
    let refused = chain.fails(&["owner", "recover", "--agent", &new2]);
    assert!(refused.contains("no recovery key is installed"), "{refused}");
    // the same validator takes a key again afterwards, and that key recovers
    chain.ok(&["owner", "add-recovery", "--agent", &new3]);
    assert!(status(&new3).contains("installed = true, may take root = true"));
    chain.ok(&["owner", "recover", "--agent", &new3]);
    assert!(status(&new3).contains("is root now = true"));
    // the agent's permission is as it was through all of it
    chain.ok(&["demo", "--agent", &new3]);
}

const DAY: u64 = 86_400;

/// `name` in the chain's folder: `config` with another `recoveryDelay`, or without the field.
fn with_delay(chain: &Chain, config: &str, name: &str, delay: Value) -> String {
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(config).unwrap()).unwrap();
    match delay {
        Value::Null => drop(v.as_object_mut().unwrap().remove("recoveryDelay")),
        delay => v["recoveryDelay"] = delay,
    }
    let path = chain.dir.join(name);
    std::fs::write(&path, serde_json::to_string_pretty(&v).unwrap()).unwrap();
    path.to_str().unwrap().to_string()
}

/// `agent-signer health` with both fingerprints: its exit code and what it says.
fn health(chain: &Chain, config: &str, owner: &Key, recovery: &Key) -> (Option<i32>, String) {
    let out = chain.cli(&["health", "--agent", config, "--owner-key", &fingerprint_of(owner), "--recovery-key", &fingerprint_of(recovery)]);
    (out.status.code(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

/// The CLI with `env` as its whole environment file, and nothing of the chain's own.
fn cli_in(chain: &Chain, env: &str, args: &[&str]) -> (Option<i32>, String) {
    let file = chain.dir.join("other.env");
    std::fs::write(&file, env).unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_agent-signer"));
    for var in ["BASE_SEPOLIA_RPC_URL", "RPC_URL", "BUNDLER_URL", "GAS_WALLET_KEYFILE", "GAS_TOKEN_PAYMASTER", "RPC_TIMEOUT_SECS"] {
        cmd.env_remove(var);
    }
    let out = cmd.args(args).args(["--env-file", file.to_str().unwrap()]).output().unwrap();
    (out.status.code(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

/// AK8-17 and #588: the least delay of a recovery key is the chain's recovery
/// validator's own, fixed when that instance was deployed: one day where an
/// account may hold value, ten minutes on a test network's instance. `owner
/// add-recovery` and `owner replace-recovery` ask the instance for it and
/// refuse a second less before anything is sent, naming the least the chain
/// holds. Three chains: the local test chain with the instance of ten
/// minutes, which are taken; the local test chain with the instance of one
/// day, where a short delay is refused: the instance decides, not the
/// chain's id; and a chain that is no test network with the instance of ten
/// minutes, one deployed otherwise than this project deploys: there the CLI
/// holds one day itself, as it did before the contract did (AK8-17).
/// The chain that is not a test network has Ethereum's id: given an OP-stack
/// chain's id (Base's 8453), anvil 1.10.0 starts as that network, without
/// Osaka and with two system transactions in every block, which the
/// validation traces refuse (`write_validation_traces`).
#[test]
fn a_recovery_delay_under_one_day_is_for_test_networks() {
    for (id, of_one_day) in [(31337u64, false), (31337, true), (1, false)] {
        let id_arg = id.to_string();
        // a name for each chain, so that the traces of one do not replace the other's
        let chain = chain_or_skip!(&format!("short-delay-{id}-{}", if of_one_day { "day" } else { "rehearsal" }), &["--chain-id", &id_arg]);
        // the harness's contracts recorded for the chain that answers
        let path = chain.dir.join("deployments.json");
        let mut dep: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        dep["chainId"] = json!(id);
        std::fs::write(&path, dep.to_string()).unwrap();
        let module = chain.addr("timelockedP256RecoveryValidator");
        if of_one_day {
            // the instance as it is deployed where nothing is rehearsed: the same code, its least delay one day
            chain.rpc("anvil_setCode", json!([module, chain.code["timelockedP256RecoveryValidatorOfOneDayCode"]]));
        }
        let instance_least = if of_one_day { DAY } else { 600 };
        assert_eq!(U256::from_be_slice(&chain.call(&module, alloy::primitives::keccak256("MIN_DELAY()")[..4].to_vec())), U256::from(instance_least));
        // what the CLI holds: the instance's least, and one day where the chain is no test network
        let least = if id == 31337 { instance_least } else { DAY };
        let short_refused = least == DAY;
        let (owner, agent, recovery, other) = (key(1), key(2), key(4), key(5));
        let counter = chain.addr("demoCounter");
        let until = far_future(&chain);
        let account = chain.deploy(&chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until)));
        let base = |r: &Key, name: &str| {
            chain.config(name, &Cfg { owner: &owner, recovery: Some(r), account: Some(account.clone()), ..base_cfg(&owner, &agent, &counter, until) })
        };
        let at_once = base(&recovery, "at-once.json");
        let installed = |config: &str| chain.ok(&["owner", "status", "--agent", config]).contains(&format!("recovery:       {module} (installed = true"));
        let refusal = if id == 31337 {
            "the least is 86400 (1 day); this chain's recovery validator takes no shorter one"
        } else {
            "the least is 86400 (1 day); a shorter delay is taken on a test network only"
        };

        if short_refused {
            for (seconds, span) in [(600, "10 minutes"), (DAY - 1, "86399 seconds")] {
                let short = with_delay(&chain, &at_once, "short.json", json!(seconds));
                let before = chain.rpc("eth_blockNumber", json!([]));
                let refused = chain.fails(&["owner", "add-recovery", "--agent", &short]);
                assert!(refused.contains(&format!("`recoveryDelay` is {seconds} ({span})")) && refused.contains(refusal), "{refused}");
                assert!(refused.contains(&format!("On chain {id}")), "{refused}");
                assert_eq!(chain.rpc("eth_blockNumber", json!([])), before, "something was sent");
                assert!(!installed(&short));
            }
        }
        // the first delay installed: the least that is taken here
        let first = with_delay(&chain, &at_once, "first.json", json!(least));
        let said = chain.ok(&["owner", "add-recovery", "--agent", &first]);
        assert!(said.contains(if short_refused { "recovery delay: 1 day" } else { "recovery delay: 10 minutes" }), "{said}");
        assert!(installed(&first));

        // a replacement is an install too
        let next = with_delay(&chain, &base(&other, "other.json"), "next.json", json!(3_600));
        if short_refused {
            let before = chain.rpc("eth_blockNumber", json!([]));
            let refused = chain.fails(&["owner", "replace-recovery", "--agent", &next]);
            assert!(refused.contains("`recoveryDelay` is 3600 (1 hour)") && refused.contains(refusal), "{refused}");
            assert_eq!(chain.rpc("eth_blockNumber", json!([])), before, "something was sent");
            let status = chain.ok(&["owner", "status", "--agent", &first]);
            assert!(status.contains("recovery delay: 1 day") && status.contains(&format!("recovery key:   fingerprint {}", fingerprint_of(&recovery))), "{status}");
        } else {
            let said = chain.ok(&["owner", "replace-recovery", "--agent", &next]);
            assert!(said.contains("recovery delay: 1 hour"), "{said}");
        }
    }
}

/// #584, after AK8-17: a recovery delay under one day that is on the account
/// already. The CLI installs none where the chain is no test network, so ten
/// minutes are installed on the local test chain, where `health` takes them
/// as a test's delay, and the chain is then given Ethereum's id: `health`
/// reads the same account as one that may hold value, and the line needs the
/// owner. One second under a day is short and a day is not.
#[test]
fn health_names_a_short_recovery_delay_where_the_chain_is_no_test_network() {
    let chain = chain_or_skip!("health-short-delay");
    let (owner, agent, recovery) = (key(1), key(2), key(4));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    let account = chain.deploy(&chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until)));
    let at_once = chain.config("at-once.json", &Cfg { recovery: Some(&recovery), account: Some(account), ..base_cfg(&owner, &agent, &counter, until) });
    // the chain answers `id`, and the deployments file names it
    let answer = |id: u64| {
        chain.rpc("anvil_setChainId", json!([id]));
        let path = chain.dir.join("deployments.json");
        let mut dep: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        dep["chainId"] = json!(id);
        std::fs::write(&path, dep.to_string()).unwrap();
    };
    let short = |span: &str| format!("ALARM   recovery   the delay is {span}: little time to see a recovery that is not yours, and to stop it");
    let step = "`owner replace-recovery` with a `recoveryDelay` of 86400 or more";

    for (seconds, span, is_short) in [(600, "10 minutes", true), (DAY - 1, "86399 seconds", true), (DAY, "1 day", false)] {
        let cfg = with_delay(&chain, &at_once, "delay.json", json!(seconds));
        chain.ok(&["owner", if seconds == 600 { "add-recovery" } else { "replace-recovery" }, "--agent", &cfg]);
        // on a test network the delay is a test's, whatever it is
        let (code, said) = health(&chain, &cfg, &owner, &recovery);
        assert_eq!(code, Some(0), "{said}");
        assert!(said.contains(&format!("ok      recovery   no recovery on record; one waits {span}")) && !said.contains("little time"), "{said}");

        answer(1);
        let (code, said) = health(&chain, &cfg, &owner, &recovery);
        assert_eq!(code, Some(if is_short { 2 } else { 0 }), "{said}");
        assert_eq!(said.contains(&short(span)) && said.contains(step), is_short, "{said}");
        assert_eq!(said.contains("little time"), is_short, "{said}");
        answer(31337);
    }
}

/// #557: a recovery key with a delay of three days. The config has to say the
/// delay; the takeover needs a start, which `owner status` and `health` show;
/// it waits out the delay, and a start left unused expires.
#[test]
fn a_recovery_with_a_delay_is_started_seen_and_waited_for() {
    let chain = chain_or_skip!("recovery-delay");
    let (owner, agent, recovery, new_owner) = (key(1), key(2), key(4), key(5));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    let account = chain.deploy(&chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until)));
    let base = |o: &Key, r: &Key, name: &str| {
        chain.config(name, &Cfg { owner: o, recovery: Some(r), account: Some(account.clone()), ..base_cfg(o, &agent, &counter, until) })
    };
    let at_once = base(&owner, &recovery, "at-once.json");
    let cfg = with_delay(&chain, &at_once, "delayed.json", json!(3 * DAY));

    // the owner has to say which of the two they want, and within the validator's bounds
    let unsaid = with_delay(&chain, &at_once, "unsaid.json", Value::Null);
    let refused = chain.fails(&["owner", "add-recovery", "--agent", &unsaid]);
    assert!(refused.contains("no `recoveryDelay`") && refused.contains("259200") && refused.contains("\"none\""), "{refused}");
    for bad in [json!(599), json!(30 * DAY + 1)] {
        let refused = chain.fails(&["owner", "status", "--agent", &with_delay(&chain, &at_once, "bad.json", bad)]);
        assert!(refused.contains("from 600 (10 minutes) to 2592000 (30 days)"), "{refused}");
    }
    for bad in [json!("soon"), json!("259200"), json!(-1)] {
        let refused = chain.fails(&["owner", "status", "--agent", &with_delay(&chain, &at_once, "bad.json", bad)]);
        assert!(refused.contains("a number of seconds, or \"none\""), "{refused}");
    }

    // without a recovery key: `health` says it, and a recovery cannot start
    let (code, said) = health(&chain, &cfg, &owner, &recovery);
    assert_eq!(code, Some(2), "{said}");
    assert!(said.contains("ALARM   recovery   none installed"), "{said}");
    let refused = chain.fails(&["owner", "recover", "--start", "--agent", &cfg]);
    assert!(refused.contains("no recovery key is installed on this account"), "{refused}");

    let said = chain.ok(&["owner", "add-recovery", "--agent", &cfg]);
    assert!(said.contains("recovery delay: 3 days: a recovery is seen on chain that long"), "{said}");
    let status = chain.ok(&["owner", "status", "--agent", &cfg]);
    let module = chain.addr("timelockedP256RecoveryValidator");
    assert!(status.contains(&format!("recovery:       {module} (installed = true, may take root = true, is root now = false)")), "{status}");
    assert!(status.contains("recovery delay: 3 days") && status.contains("recovery start: none on record"), "{status}");
    assert!(status.contains(&format!("recovery key:   fingerprint {}", fingerprint_of(&recovery))), "{status}");
    for config in [&cfg, &at_once] {
        let refused = chain.fails(&["owner", "add-recovery", "--agent", config]);
        assert!(refused.contains("already installed") && refused.contains("owner replace-recovery"), "{refused}");
    }

    // nothing wrong: 0
    let (code, said) = health(&chain, &cfg, &owner, &recovery);
    assert_eq!(code, Some(0), "{said}");
    assert!(said.contains("ok      recovery   no recovery on record; one waits 3 days") && !said.contains("ALARM"), "{said}");

    // the key alone takes nothing over; the config may say anything or nothing of the delay
    for config in [&cfg, &at_once, &unsaid] {
        let refused = chain.fails(&["owner", "recover", "--agent", config]);
        assert!(refused.contains("waits 3 days") && refused.contains("owner recover --start"), "{refused}");
    }
    // another key's start is refused before it is sent
    let wrong = with_delay(&chain, &base(&owner, &key(6), "wrong-at-once.json"), "wrong.json", json!(3 * DAY));
    let refused = chain.fails(&["owner", "recover", "--start", "--agent", &wrong]);
    assert!(refused.contains("not the one installed on the account"), "{refused}");

    // the start, by a config that says nothing of the delay: a USB drive's copy may be older
    let said = chain.ok(&["owner", "recover", "--start", "--agent", &unsaid]);
    assert!(said.contains("the recovery is on record: tx 0x") && said.contains("recovery start: STARTED"), "{said}");
    let status = chain.ok(&["owner", "status", "--agent", &cfg]);
    assert!(status.contains("recovery start: STARTED: the recovery key can take the account over from"), "{status}");
    let (code, said) = health(&chain, &cfg, &owner, &recovery);
    assert_eq!(code, Some(2), "{said}");
    assert!(said.contains("ALARM   recovery   STARTED") && said.contains("owner replace-recovery"), "{said}");
    let refused = chain.fails(&["owner", "recover", "--start", "--agent", &cfg]);
    assert!(refused.contains("on record already"), "{refused}");
    chain.advance(2 * DAY);
    let refused = chain.fails(&["owner", "recover", "--agent", &cfg]);
    assert!(refused.contains("the recovery on record can take the account over from"), "{refused}");
    // the agent and the owner work on meanwhile
    chain.ok(&["demo", "--agent", &cfg]);
    chain.ok(&["op", "send", "--agent", &cfg, "--root", "--target", &counter, "--data", INCREMENT]);

    // left unused past its week it expires, which `health` notes and does not raise
    chain.advance(9 * DAY);
    let refused = chain.fails(&["owner", "recover", "--agent", &cfg]);
    assert!(refused.contains("the recovery on record expired at") && refused.contains("--start"), "{refused}");
    let (code, said) = health(&chain, &cfg, &owner, &recovery);
    assert_eq!(code, Some(0), "{said}");
    assert!(said.contains("note    recovery   a recovery was started and expired unused"), "{said}");

    // another start, waited out: the recovery key is root, and hands over to a new owner. On a
    // machine with no gas wallet the start is printed, and any wallet sends it
    let bundler = fake_bundler(chain.url.clone(), chain.addr("entryPoint"));
    let env = format!("RPC_URL={}\nBUNDLER_URL={bundler}\n", chain.url);
    let (code, said) = cli_in(&chain, &env, &["owner", "recover", "--start", "--agent", &cfg]);
    assert_eq!(code, Some(0), "{said}");
    assert!(said.contains("nothing was sent") && said.contains(&format!("to:   {module}")), "{said}");
    assert!(chain.ok(&["owner", "status", "--agent", &cfg]).contains("recovery start: one expired"), "printed, not sent");
    let data = said.lines().find_map(|l| l.strip_prefix("data: 0x")).expect(&said);
    let accounts = chain.rpc("eth_accounts", json!([]));
    chain.send_from(accounts[3].as_str().unwrap(), Some(&module), hex::decode(data).unwrap());
    assert!(chain.ok(&["owner", "status", "--agent", &cfg]).contains("recovery start: STARTED"));
    chain.advance(3 * DAY);
    let said = chain.ok(&["owner", "recover", "--agent", &cfg]);
    assert!(said.contains("the recovery key is root now"), "{said}");
    assert!(chain.ok(&["owner", "status", "--agent", &cfg]).contains("is root now = true"));
    let (code, said) = health(&chain, &cfg, &owner, &recovery);
    assert_eq!(code, Some(2), "{said}");
    assert!(said.contains(&format!("ALARM   owner      the recovery key {} is the account's root", fingerprint_of(&recovery))), "{said}");
    for args in [&["owner", "recover", "--agent", &cfg][..], &["owner", "recover", "--start", "--agent", &cfg][..]] {
        assert!(chain.fails(args).contains("the recovery key is root already"));
    }
    let validator = chain.addr("p256Validator");
    chain.ok(&[
        "owner", "set-root", "--agent", &cfg, "--as-recovery", "--not-a-phone", "--validator", &validator, "--retire", &validator,
        "--public-key", &format!("{},{}", new_owner.x, new_owner.y), "--new-key", &spec(&new_owner),
    ]);
    let new_cfg = with_delay(&chain, &base(&new_owner, &recovery, "new-at-once.json"), "new-owner.json", json!(3 * DAY));
    let status = chain.ok(&["owner", "status", "--agent", &new_cfg]);
    assert!(status.contains("is root now = false") && status.contains("recovery start: none on record"), "{status}");
    let (code, said) = health(&chain, &new_cfg, &new_owner, &recovery);
    assert_eq!(code, Some(0), "{said}");
    // the owner who was replaced is not the one expected any more
    let (code, said) = health(&chain, &new_cfg, &owner, &recovery);
    assert_eq!(code, Some(2), "{said}");
    assert!(said.contains(&format!("ALARM   owner      key {}, and {} was expected", fingerprint_of(&new_owner), fingerprint_of(&owner))), "{said}");
    chain.ok(&["demo", "--agent", &new_cfg]);
}

/// #557: the owner key ends a recovery that is not the owner's by replacing
/// the recovery key, and moves an account between a key that takes over at
/// once and one that waits.
#[test]
fn the_owner_ends_a_started_recovery_by_replacing_the_key() {
    let chain = chain_or_skip!("recovery-stop");
    let (owner, agent, first, second) = (key(1), key(2), key(4), key(6));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    let account = chain.deploy(&chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until)));
    let cfg = |r: &Key, name: &str, delay: Value| {
        let base = chain.config("base.json", &Cfg { owner: &owner, recovery: Some(r), account: Some(account.clone()), ..base_cfg(&owner, &agent, &counter, until) });
        with_delay(&chain, &base, name, delay)
    };
    let (instant, timelocked) = (chain.addr("p256RecoveryValidator"), chain.addr("timelockedP256RecoveryValidator"));
    let on = |c: &str| -> (bool, bool) {
        let status = chain.ok(&["owner", "status", "--agent", c]);
        (status.contains(&format!("{instant} (installed = true")), status.contains(&format!("{timelocked} (installed = true")))
    };

    // from the key that takes over at once to the same key behind a delay
    let first_now = cfg(&first, "first-now.json", json!("none"));
    chain.ok(&["owner", "add-recovery", "--agent", &first_now]);
    let refused = chain.fails(&["owner", "recover", "--start", "--agent", &first_now]);
    assert!(refused.contains("has no delay") && refused.contains("`owner recover`"), "{refused}");
    let (code, said) = health(&chain, &first_now, &owner, &first);
    assert_eq!(code, Some(0), "{said}");
    assert!(said.contains("note    recovery   no delay"), "{said}");
    let first_later = cfg(&first, "first-later.json", json!(DAY));
    let unsaid = cfg(&first, "unsaid.json", Value::Null);
    assert!(chain.fails(&["owner", "replace-recovery", "--agent", &unsaid]).contains("no `recoveryDelay`"));
    chain.ok(&["owner", "replace-recovery", "--agent", &first_later]);
    assert_eq!(on(&first_later), (false, true));
    assert!(!may_change_root(&chain, &account, &instant), "the grant went with the key");
    assert!(may_change_root(&chain, &account, &timelocked));
    let refused = chain.fails(&["owner", "replace-recovery", "--agent", &first_later]);
    assert!(refused.contains("the one installed already, with the same `recoveryDelay`"), "{refused}");

    // somebody starts a recovery with it: the owner replaces the key, and the start is gone
    chain.ok(&["owner", "recover", "--start", "--agent", &first_later]);
    let second_later = cfg(&second, "second-later.json", json!(2 * DAY));
    chain.ok(&["owner", "replace-recovery", "--agent", &second_later]);
    let status = chain.ok(&["owner", "status", "--agent", &second_later]);
    assert!(status.contains("recovery delay: 2 days") && status.contains("recovery start: none on record"), "{status}");
    chain.advance(2 * DAY);
    for args in [&["owner", "recover", "--agent", &first_later][..], &["owner", "recover", "--start", "--agent", &first_later][..]] {
        chain.fails(args);
    }
    let refused = chain.fails(&["owner", "recover", "--start", "--agent", &first_later]);
    assert!(refused.contains("not the one installed on the account"), "{refused}");

    // a false alarm: the same key with the same delay again, which ends the start
    chain.ok(&["owner", "recover", "--start", "--agent", &second_later]);
    chain.ok(&["owner", "replace-recovery", "--agent", &second_later]);
    assert!(chain.ok(&["owner", "status", "--agent", &second_later]).contains("recovery start: none on record"));

    // and back to a key that waits for nothing, then to none
    let second_now = cfg(&second, "second-now.json", json!("none"));
    chain.ok(&["owner", "replace-recovery", "--agent", &second_now]);
    assert_eq!(on(&second_now), (true, false));
    chain.ok(&["owner", "replace-recovery", "--agent", &second_later]);
    chain.ok(&["owner", "remove-recovery", "--agent", &second_later, "--leave-no-recovery"]);
    assert_eq!(on(&second_later), (false, false));
    assert!(!may_change_root(&chain, &account, &timelocked));
}

/// `health` on the agent's machine: no gas wallet, no key opened, and what it
/// says of the mandate.
#[test]
fn health_reads_the_chain_and_opens_no_key() {
    let chain = chain_or_skip!("health");
    let (owner, agent, recovery) = (key(1), key(2), key(4));
    let counter = chain.addr("demoCounter");
    let until = chain.now() + 10 * DAY;
    let account = chain.deploy(&chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until)));
    let path = chain.config("health.json", &Cfg { recovery: Some(&recovery), account: Some(account), ..base_cfg(&owner, &agent, &counter, until) });
    let path = with_delay(&chain, &path, "long.json", json!(20 * DAY));
    chain.ok(&["owner", "add-recovery", "--agent", &path]);

    // keys that cannot be opened, and an environment with the RPC alone
    let edit = |name: &str, change: &dyn Fn(&mut Value)| {
        let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        change(&mut v);
        let to = chain.dir.join(name);
        std::fs::write(&to, v.to_string()).unwrap();
        to.to_str().unwrap().to_string()
    };
    let no_key = |v: &mut Value| {
        for k in ["agent", "owner", "recovery"] {
            v[k] = json!({"keyfile": "/nonexistent/key.json"});
        }
    };
    let rpc = format!("RPC_URL={}\n", chain.url);
    let run = |config: &str, more: &[&str]| cli_in(&chain, &rpc, &[&["health", "--agent", config][..], more].concat());
    let locked = edit("locked.json", &no_key);
    // no fingerprint given and none in the config: named, compared with nothing, and no alarm
    let (code, said) = run(&locked, &[]);
    assert_eq!(code, Some(0), "{said}");
    for (what, k, option) in [("owner", &owner, "--owner-key"), ("recovery", &recovery, "--recovery-key")] {
        let line = format!("note    {what:<10} key {}, compared with nothing: give its fingerprint with {option}", fingerprint_of(k));
        assert!(said.contains(&line), "{line}\n{said}");
    }
    assert!(said.contains("ok      mandate    installed, with the agent key and the terms the config says"), "{said}");
    assert!(said.contains("sooner than a recovery started now could take effect"), "{said}");
    let lower = fingerprint_of(&recovery).to_lowercase();
    let (code, said) = run(&locked, &["--owner-key", &fingerprint_of(&owner), "--recovery-key", &lower]);
    assert_eq!(code, Some(0), "{said}");
    let (code, said) = run(&locked, &["--recovery-key", &fingerprint_of(&owner)]);
    assert_eq!(code, Some(2), "{said}");
    assert!(said.contains("ALARM   recovery   key") && said.contains("was expected"), "{said}");

    // the config needs the agent's public half, or the key would have to be opened
    let (code, said) = run(&edit("no-public.json", &|v| { no_key(v); v.as_object_mut().unwrap().remove("agentPublicKey"); }), &[]);
    assert_eq!(code, Some(1), "{said}");
    assert!(said.contains("no `agentPublicKey`"), "{said}");
    // a delay that is not the config's; a config that does not state one is compared with nothing
    let (code, said) = run(&edit("other-delay.json", &|v| { no_key(v); v["recoveryDelay"] = json!("none"); }), &[]);
    assert_eq!(code, Some(2), "{said}");
    assert!(said.contains("ALARM   recovery   the delay is 20 days, and the config's `recoveryDelay` is none"), "{said}");
    let (code, said) = run(&edit("no-delay.json", &|v| { no_key(v); v.as_object_mut().unwrap().remove("recoveryDelay"); }), &[]);
    assert_eq!(code, Some(0), "{said}");
    // a mandate that is not as the config says, one that is not there, and one that has ended
    let (code, said) = run(&edit("other.json", &|v| { no_key(v); v["policy"]["budget"] = json!("5"); }), &[]);
    assert_eq!(code, Some(2), "{said}");
    assert!(said.contains("ALARM   mandate") && said.contains("DIFF") && said.contains("budget"), "{said}");
    let (code, said) = run(&edit("absent.json", &|v| { no_key(v); v["permissionId"] = json!("0x12345678"); }), &[]);
    assert_eq!(code, Some(2), "{said}");
    assert!(said.contains("NOT INSTALLED"), "{said}");
    chain.advance(10 * DAY + 1);
    let (code, said) = run(&locked, &[]);
    assert_eq!(code, Some(2), "{said}");
    assert!(said.contains("ALARM   mandate    ended at"), "{said}");
}

/// `agent-signer health` with no fingerprint: its exit code and what it says.
fn health_of(chain: &Chain, config: &str) -> (Option<i32>, String) {
    let out = chain.cli(&["health", "--agent", config]);
    (out.status.code(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

/// `health` says "ok" of a mandate only where it read all of it (AK8-05 of
/// the eighth audit, #566). Each of these read "ok mandate" with exit code 0:
/// an entry the chain holds and the config does not name, a permission whose
/// install cannot be read, a permission of a signer alone, a policy Kernel
/// passes over, a policy the deployments file does not name, and a view the
/// RPC did not answer for. (A paused module: `safe_guarded`.)
#[test]
fn health_says_ok_of_no_mandate_it_did_not_read_whole() {
    use owner_core::kernel;
    let chain = chain_or_skip!("health-whole");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    const OTHER: &str = "0x12345678";
    let two = |account: Option<String>| Cfg {
        allow: vec![(counter.clone(), INCREMENT), (counter.clone(), OTHER)],
        account,
        ..base_cfg(&owner, &agent, &counter, until)
    };
    let account = chain.deploy(&chain.config("agent.json", &two(None)));
    let whole = chain.config("whole.json", &two(Some(account.clone())));
    let ok = "ok      mandate    installed, with the agent key and the terms the config says, and no entry beyond them";
    let (code, said) = health_of(&chain, &whole);
    assert_eq!(code, Some(0), "{said}");
    assert!(said.contains(ok), "{said}");

    // an entry the chain holds and the config does not name: every entry the config names is
    // there, and the one it lacks is found in the transaction that installed the permission
    let one = |id: &'static str| Cfg { permission: id, account: Some(account.clone()), ..base_cfg(&owner, &agent, &counter, until) };
    let fewer = chain.config("fewer.json", &one("0x74657331"));
    let (code, said) = health_of(&chain, &fewer);
    assert_eq!(code, Some(2), "{said}");
    assert!(said.contains("ALARM   mandate    1 entr(ies) of its install"), "{said}");
    assert!(said.contains(&format!("{OTHER}  — on chain, NOT in the config")) && !said.contains(ok), "{said}");

    // The same mandate as `one` says it, as this CLI would install it: the policy's entry, then the signer's
    let addr = |name: &str| -> Address { chain.addr(name).parse().unwrap() };
    let agent_key =
        hw_signer::PublicKey { x: hex::decode(&agent.x[2..]).unwrap().try_into().unwrap(), y: hex::decode(&agent.y[2..]).unwrap().try_into().unwrap() };
    let params = kernel::PolicyParams {
        targets: vec![addr("demoCounter")],
        selectors: vec![INCREMENT.parse().unwrap()],
        max_value_per_op: 1000,
        budget: 1_000_000_000_000_000_000,
        valid_until: until,
        tokens: vec![],
        valid_after: 0,
        payees: vec![],
    };
    let gas = kernel::Gas { max_fee_per_gas: 100_000_000_000, paymasters: vec![] };
    let (policy, signer) = (addr("agentPolicy"), addr("p256Signer"));
    let totals = kernel::Totals::default();
    let data = kernel::permission_data_gassed(policy, &params, &kernel::Trading::default(), &[], None, None, &totals, Some(&gas), signer, &agent_key);
    let entries = <Vec<Bytes> as SolValue>::abi_decode(&data).unwrap();
    // installed by the account itself, as Kernel lets it
    chain.rpc("anvil_impersonateAccount", json!([account]));
    let install = |id: &str, entries: Vec<Bytes>| {
        let perm = kernel::PermissionId::from_slice(&hex::decode(&id[2..]).unwrap());
        let nonce = U256::from_be_slice(&chain.call(&account, alloy::primitives::keccak256("currentNonce()")[..4].to_vec())).to::<u32>();
        chain.send_from(&account, Some(&account), kernel::install_permission_calldata(perm, entries.abi_encode().into(), nonce).to_vec());
    };

    // Installed whole, every term the config's, by a transaction that is no operation of the
    // account: its entries cannot be listed, so that it holds no more is not known. The check
    // was not made (1), and nothing says "ok"
    install("0x77686f6c", entries.clone());
    let (code, said) = health_of(&chain, &chain.config("as-built.json", &one("0x77686f6c")));
    assert_eq!(code, Some(1), "{said}");
    assert!(said.contains("its entries cannot be read from it") && !said.contains(ok), "{said}");

    // a permission of a signer alone: Kernel takes it, and checks the agent's signature and nothing else
    install("0x6e6f706f", vec![entries[1].clone()]);
    let (code, said) = health_of(&chain, &chain.config("no-policy.json", &one("0x6e6f706f")));
    assert_eq!(code, Some(2), "{said}");
    assert!(said.contains("policy module   NONE: the permission holds the agent key and no policy") && !said.contains(ok), "{said}");

    // a policy whose entry says to pass over it for user operations: its terms read as the
    // config's, every one, and Kernel does not ask it
    let mut skipped = entries[0].to_vec();
    skipped[1] = 0x01;
    install("0x736b6970", vec![skipped.into(), entries[1].clone()]);
    let (code, said) = health_of(&chain, &chain.config("skipped.json", &one("0x736b6970")));
    assert_eq!(code, Some(2), "{said}");
    assert!(said.contains("policy flag     0x0001: Kernel passes over this policy"), "{said}");
    assert_eq!(said.matches("DIFF").count(), 1, "the flag alone differs:\n{said}");

    // a policy the deployments file does not name answers the views as it likes: said, until the
    // file keeps it as an earlier instance
    let elsewhere = "0x7000000000000000000000000000000000000008";
    chain.rpc("anvil_setCode", json!([elsewhere, chain.rpc("eth_getCode", json!([chain.addr("agentPolicy"), "latest"]))]));
    let with_deployments = |name: &str, change: &dyn Fn(&mut Value)| {
        let mut dep: Value = serde_json::from_str(&std::fs::read_to_string(chain.dir.join("deployments.json")).unwrap()).unwrap();
        dep["agentPolicy"] = json!(elsewhere);
        change(&mut dep);
        let file = chain.dir.join(format!("deployments-{name}"));
        std::fs::write(&file, dep.to_string()).unwrap();
        let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&whole).unwrap()).unwrap();
        v["deployments"] = json!(file);
        let to = chain.dir.join(name);
        std::fs::write(&to, v.to_string()).unwrap();
        to.to_str().unwrap().to_string()
    };
    let (code, said) = health_of(&chain, &with_deployments("unnamed.json", &|_| {}));
    assert_eq!(code, Some(2), "{said}");
    assert!(said.contains("not the AgentPolicy the deployments file names") && !said.contains(ok), "{said}");
    let (code, said) = health_of(&chain, &with_deployments("kept.json", &|dep| dep["agentPolicyV1"] = json!(chain.addr("agentPolicy"))));
    assert_eq!(code, Some(0), "{said}");

    // a view the RPC does not answer for is a check that was not made (1), never a line left out
    let (upstream, view) = (chain.url.clone(), hex::encode(&alloy::primitives::keccak256("guardian(address,bytes32)")[..4]));
    let rpc = http_stub(move |body| {
        let reply = if body.contains(&view) {
            let id = serde_json::from_str::<Value>(body).map(|v| v["id"].clone()).unwrap_or(Value::Null);
            json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32603, "message": "internal error"}}).to_string()
        } else {
            http_post(&upstream, body)
        };
        Some(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}", reply.len()))
    });
    let (code, said) = cli_in(&chain, &format!("RPC_URL={rpc}\n"), &["health", "--agent", &whole]);
    assert_eq!(code, Some(1), "{said}");
    assert!(!said.contains(ok), "{said}");
    let (code, said) = cli_in(&chain, &format!("RPC_URL={}\n", chain.url), &["health", "--agent", &whole]);
    assert_eq!(code, Some(0), "{said}");
}

/// After a redeploy the recovery key moves to the new recovery validator
/// (docs/REDEPLOY.md): `owner add-recovery` installs it on the current one,
/// and `owner remove-recovery --earlier` takes it off the one the deployments
/// file now keeps as `p256RecoveryValidatorV1`, which could otherwise still
/// take root.
#[test]
fn the_recovery_key_moves_to_a_redeployed_validator() {
    let chain = chain_or_skip!("recovery-move");
    let (owner, agent, recovery) = (key(1), key(2), key(4));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    let account = chain.deploy(&chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until)));
    let cfg = Cfg { recovery: Some(&recovery), account: Some(account.clone()), ..base_cfg(&owner, &agent, &counter, until) };
    let before = chain.config("before.json", &cfg);
    chain.ok(&["owner", "add-recovery", "--agent", &before]);

    // the redeploy: the same code at a new address; the old one is kept under its versioned name
    let earlier = chain.addr("p256RecoveryValidator");
    let current = "0x7000000000000000000000000000000000000007";
    chain.rpc("anvil_setCode", json!([current, chain.code["contracts"]["p256RecoveryValidator"]["code"]]));
    let mut dep: Value = serde_json::from_str(&std::fs::read_to_string(chain.dir.join("deployments.json")).unwrap()).unwrap();
    dep["p256RecoveryValidator"] = json!(current);
    dep["p256RecoveryValidatorV1"] = json!(earlier);
    std::fs::write(chain.dir.join("deployments-redeployed.json"), dep.to_string()).unwrap();
    let after = chain.config("after.json", &cfg);
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&after).unwrap()).unwrap();
    v["deployments"] = json!(chain.dir.join("deployments-redeployed.json"));
    std::fs::write(&after, serde_json::to_string_pretty(&v).unwrap()).unwrap();

    // not before the current validator holds the key: that would leave the account without one
    let refused = chain.fails(&["owner", "remove-recovery", "--agent", &after, "--earlier", &earlier]);
    assert!(refused.contains("the current recovery validator holds no key") && refused.contains("owner add-recovery"), "{refused}");
    chain.ok(&["owner", "add-recovery", "--agent", &after]);
    // only an earlier recovery validator the file keeps
    for not_earlier in [current, counter.as_str(), "0x7000000000000000000000000000000000000008"] {
        let refused = chain.fails(&["owner", "remove-recovery", "--agent", &after, "--earlier", not_earlier]);
        assert!(refused.contains("is not an earlier recovery validator"), "{refused}");
    }
    let said = chain.ok(&["owner", "remove-recovery", "--agent", &after, "--earlier", &earlier]);
    assert!(said.contains("recovery key removed from the earlier validator"), "{said}");
    // the earlier validator recovers nothing any more; the current one does
    let refused = chain.fails(&["owner", "recover", "--agent", &before]);
    assert!(refused.contains("no recovery key is installed"), "{refused}");
    let refused = chain.fails(&["owner", "remove-recovery", "--agent", &after, "--earlier", &earlier]);
    assert!(refused.contains("no recovery key is installed"), "{refused}");
    chain.ok(&["owner", "recover", "--agent", &after]);
    assert!(chain.ok(&["owner", "status", "--agent", &after]).contains("is root now = true"));
}

/// Issue #51: `owner set-root --not-a-phone` hands the root to a key in one step, and the
/// new key has no accept step. A fingerprint shows which public key was pasted, not that
/// anybody can sign with it. So the key shows that first, by signing a challenge the command
/// prints; `key prove` answers it on the machine that holds the key. Each refusal below
/// leaves the root where it was.
#[test]
fn a_handover_waits_for_the_new_key_to_show_it_can_sign() {
    let chain = chain_or_skip!("handover-proof");
    let (owner, agent, recovery, second, third, stranger) = (key(1), key(2), key(4), key(6), key(7), key(8));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    let account = chain.deploy(&chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until)));
    let with = |name: &str, o: &Key| {
        chain.config(name, &Cfg { owner: o, recovery: Some(&recovery), account: Some(account.clone()), ..base_cfg(o, &agent, &counter, until) })
    };
    let cfg = with("owner.json", &owner);
    chain.ok(&["owner", "add-recovery", "--agent", &cfg]);
    let validator = chain.addr("p256Validator");
    let to = |from: &str, k: &Key| -> Vec<String> {
        ["owner", "set-root", "--agent", from, "--validator", &validator, "--retire", &validator, "--public-key", &format!("{},{}", k.x, k.y), "--not-a-phone"]
            .map(String::from)
            .to_vec()
    };
    fn refs(args: &[String]) -> Vec<&str> {
        args.iter().map(String::as_str).collect()
    }
    let to_second = to(&cfg, &second);
    let root_is = |k: &Key| chain.ok(&["owner", "status", "--agent", &cfg]).contains(&format!("root key:       fingerprint {}", fingerprint_of(k)));

    // nobody answers: refused, and the refusal says what would be accepted
    let err = chain.fails(&refs(&to_second));
    assert!(err.contains("tpmsign-handover-challenge:1:") && err.contains("no proof of possession"), "{err}");
    assert!(err.contains("key prove") && err.contains("--new-key") && err.contains("--no-proof-of-possession") && err.contains("Nothing sent"), "{err}");

    // a proof by another key, made for that key's own challenge on the same account
    let waiting = chain.handover(&refs(&to_second));
    let for_stranger = chain.handover(&refs(&to(&cfg, &stranger)));
    let (ok, said) = waiting.answer(&chain.prove(&stranger, &for_stranger.challenge));
    assert!(!ok && said.contains("does not verify") && said.contains("nothing sent"), "{said}");
    let _ = for_stranger.answer("");

    // the key's own command refuses to sign for a challenge that names another key
    let waiting = chain.handover(&refs(&to_second));
    let challenge = waiting.challenge.clone();
    let err = chain.fails(&["key", "prove", "--key", &spec(&stranger), "--challenge", &challenge]);
    assert!(err.contains("not the key the root is going to; nothing signed"), "{err}");
    // ... and a challenge it cannot read back as it was printed, or that is not one
    let err = chain.fails(&["key", "prove", "--key", &spec(&second), "--challenge", &challenge.to_uppercase()]);
    assert!(err.contains("not a handover challenge"), "{err}");
    let err = chain.fails(&["key", "prove", "--key", &spec(&second), "--challenge", &challenge.replacen(":0x", ":0X", 1)]);
    assert!(err.contains("not in the form"), "{err}");

    // the right key, for another account and for another chain: the challenge line is what is
    // signed, so a proof for a line that differs in either does not verify here
    let field = |line: &str, i: usize, value: &str| {
        let mut f: Vec<&str> = line.split(':').collect();
        f[i] = value;
        f.join(":")
    };
    let other_account = field(&challenge, 3, &format!("0x{}", "11".repeat(20)));
    let (ok, said) = waiting.answer(&chain.prove(&second, &other_account));
    assert!(!ok && said.contains("does not verify") && said.contains("nothing sent"), "{said}");
    let waiting = chain.handover(&refs(&to_second));
    let chain_id: u64 = waiting.challenge.split(':').nth(2).unwrap().parse().unwrap();
    let other_chain = field(&waiting.challenge, 2, &(chain_id + 1).to_string());
    let (ok, said) = waiting.answer(&chain.prove(&second, &other_chain));
    assert!(!ok && said.contains("does not verify") && said.contains("nothing sent"), "{said}");

    // the right key and the right challenge, too late
    let mut slow = to_second.clone();
    slow.extend(["--proof-timeout", "1"].map(String::from));
    let waiting = chain.handover(&refs(&slow));
    std::thread::sleep(Duration::from_millis(2500));
    let proof = chain.prove(&second, &waiting.challenge);
    let (ok, said) = waiting.answer(&proof);
    assert!(!ok && said.contains("after the challenge expired") && said.contains("nothing sent"), "{said}");
    // ... and after the expiry an empty line ends the wait as well: Enter is answered, not skipped
    let waiting = chain.handover(&refs(&slow));
    std::thread::sleep(Duration::from_millis(2500));
    let (ok, said) = waiting.answer("");
    assert!(!ok && said.contains("the challenge expired") && said.contains("Nothing sent"), "{said}");

    // something that is not a proof
    let (ok, said) = chain.handover(&refs(&to_second)).answer("tpmsign-handover-proof:1:0x00");
    assert!(!ok && said.contains("not a proof of possession"), "{said}");

    // a key on this machine names itself; it must be the key the command names
    let mut two_keys = to_second.clone();
    two_keys.extend(["--new-key".to_string(), spec(&stranger)]);
    let err = chain.fails(&refs(&two_keys));
    assert!(err.contains("which of the two does the root go to"), "{err}");
    // a phone's spec, complete or not, is sent to its own way by `key prove` as well
    let err = chain.fails(&["key", "prove", "--key", r#"{"phone": {"label": "p"}}"#, "--challenge", &challenge]);
    assert!(err.contains("--to-phone") && !err.contains("missing field"), "{err}");
    // a phone's key has its own way, and the override does not combine with a proof
    let mut a_phone = to_second.clone();
    a_phone.extend(["--new-key".to_string(), json!({"phone": {"label": "p", "publicKey": {"x": second.x, "y": second.y}, "fingerprint": "A"}}).to_string()]);
    assert!(chain.fails(&refs(&a_phone)).contains("--to-phone"));
    let mut both = to_second.clone();
    both.extend(["--no-proof-of-possession".to_string(), "--new-key".to_string(), spec(&second)]);
    assert!(chain.fails(&refs(&both)).contains("cannot be used with"));

    // nothing was sent by any of the above
    assert!(root_is(&owner), "the root moved without a proof");

    // the override names the risk and goes through
    let mut unproven = to_second.clone();
    unproven.push("--no-proof-of-possession".into());
    let said = chain.ok(&refs(&unproven));
    assert!(said.contains("WARNING: no proof of possession") && said.contains("the account goes with it"), "{said}");
    assert!(root_is(&second));

    // and the whole path between two machines: challenge, `key prove`, the proof pasted back.
    // A line that is not the proof does not end the wait: the wrong line, an empty one and a
    // proof for another challenge are each said to be so, and the right proof is still taken.
    let cfg2 = with("second.json", &second);
    let mut waiting = chain.handover(&refs(&to(&cfg2, &third)));
    let proof = chain.prove(&third, &waiting.challenge);
    waiting.say("the wrong line from the other terminal");
    waiting.say("");
    waiting.say(&chain.prove(&third, &field(&waiting.challenge, 3, &format!("0x{}", "22".repeat(20)))));
    let (ok, said) = waiting.answer(&proof);
    assert!(ok, "{said}");
    assert!(said.matches("not accepted:").count() == 2 && said.contains("paste the proof again"), "{said}");
    assert!(said.contains(&format!("holds the key {} (signed a fresh challenge)", fingerprint_of(&third))) && said.contains("root handed to"), "{said}");
    let before = chain.counter();
    chain.ok(&["op", "send", "--agent", &with("third.json", &third), "--root", "--target", &counter, "--data", INCREMENT]);
    assert_eq!(chain.counter(), before + U256::from(1));
    // a proof is good for one run: the same line pasted into a second handover does not verify
    let cfg3 = with("third.json", &third);
    let (ok, said) = chain.handover(&refs(&to(&cfg3, &third))).answer(&proof);
    assert!(!ok && said.contains("does not verify"), "{said}");
}

/// The owner replaces its own key on the same validator — a new device, or
/// the phone design's "new key on the same phone" (D2) — while that validator
/// is root. Kernel will not uninstall the root validator, so the CLI pivots
/// root onto the installed recovery validator inside the batch and back.
/// Without a recovery key the CLI says what to do instead of sending.
#[test]
fn owner_rotates_its_key_on_the_root_validator() {
    let chain = chain_or_skip!("rotate-root-key");
    let (owner, agent, recovery, new_owner) = (key(1), key(2), key(4), key(6));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    let account = chain.deploy(&chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until)));
    let with = |name: &str, o: &Key, rec: Option<&Key>| {
        chain.config(name, &Cfg { owner: o, recovery: rec, account: Some(account.clone()), ..base_cfg(o, &agent, &counter, until) })
    };
    let validator = chain.addr("p256Validator");
    let public_key = format!("{},{}", new_owner.x, new_owner.y);

    // no recovery key installed: refused with guidance, nothing sent
    let bare = with("owner-norec.json", &owner, None);
    let refused = chain.fails(&[
        "owner", "set-root", "--agent", &bare, "--validator", &validator, "--retire", &validator, "--public-key", &public_key,
        "--not-a-phone", "--new-key", &spec(&new_owner),
    ]);
    assert!(refused.contains("owner add-recovery"), "{refused}");

    // with the recovery key installed, the rotation goes through in one operation
    let old_cfg = with("owner.json", &owner, Some(&recovery));
    chain.ok(&["owner", "add-recovery", "--agent", &old_cfg]);
    // the handover must be told what the new key is (issue #38): with neither statement it
    // refuses before anything is read or built, and the two together are a usage error
    let untold = ["owner", "set-root", "--agent", &old_cfg, "--validator", &validator, "--retire", &validator, "--public-key", &public_key];
    let err = chain.fails(&untold);
    assert!(err.contains("say what the new key is") && err.contains("--to-phone") && err.contains("--not-a-phone"), "{err}");
    assert!(err.contains("Nothing built, nothing sent") && !err.contains("new root key"), "{err}");
    let err = chain.fails(&[&untold[..], &["--to-phone", "p", "--not-a-phone"]].concat());
    assert!(err.contains("cannot be used with"), "{err}");
    // after a recovery too: the same command, the same rule
    let err = chain.fails(&[&untold[..], &["--as-recovery"]].concat());
    assert!(err.contains("say what the new key is"), "{err}");
    // the key names itself with --new-key, so --public-key may be left out
    chain.ok(&[
        "owner", "set-root", "--agent", &old_cfg, "--validator", &validator, "--retire", &validator, "--not-a-phone", "--new-key",
        &spec(&new_owner),
    ]);
    let status = chain.ok(&["owner", "status", "--agent", &old_cfg]);
    let checksummed = validator.parse::<Address>().unwrap().to_string();
    assert!(status.contains(&format!("root validator: {checksummed}")), "root is back on the validator: {status}");
    assert!(status.contains("is root now = false"), "{status}");

    // the new key is root; the old one is refused before any signature
    let new_cfg = with("new-owner.json", &new_owner, Some(&recovery));
    let before = chain.counter();
    chain.ok(&["op", "send", "--agent", &new_cfg, "--root", "--target", &counter, "--data", INCREMENT]);
    assert_eq!(chain.counter(), before + U256::from(1));
    let refused = chain.fails(&["op", "send", "--agent", &old_cfg, "--root", "--target", &counter, "--data", INCREMENT]);
    assert!(refused.contains("not the account's root key"), "{refused}");
    // and the agent permission survived
    chain.ok(&["demo", "--agent", &new_cfg]);
}

/// #653: a root change to the agent's key is the state #647 describes, reached by the owner's own
/// slip: the agent key's `x` and `y` pasted for `--public-key`, or its spec given as `--new-key`.
/// The proof of possession does not catch it, since the agent's key can sign. The tool compares the
/// new key with the config's agent key before the challenge, from `agentPublicKey` where it is
/// written and from the key itself where it is not, and refuses with nothing sent: the root stays
/// with the owner, and a change to a key of the owner's goes through after it.
#[test]
fn a_root_change_to_the_agents_key_is_refused() {
    let chain = chain_or_skip!("set-root-not-agents");
    let (owner, agent, recovery, new_owner) = (key(1), key(2), key(4), key(6));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    let account = chain.deploy(&chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until)));
    let cfg = chain.config(
        "owner.json",
        &Cfg { recovery: Some(&recovery), account: Some(account.clone()), ..base_cfg(&owner, &agent, &counter, until) },
    );
    chain.ok(&["owner", "add-recovery", "--agent", &cfg]);
    // the same config without `agentPublicKey`: the agent's key is opened for its public half
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&cfg).unwrap()).unwrap();
    v.as_object_mut().unwrap().remove("agentPublicKey").expect("the harness writes agentPublicKey");
    let unwritten = chain.dir.join("owner-unwritten.json").to_str().unwrap().to_string();
    std::fs::write(&unwritten, v.to_string()).unwrap();
    let validator = chain.addr("p256Validator");
    let pasted = format!("{},{}", agent.x, agent.y);
    let agent_spec = spec(&agent);
    let counter_before = chain.counter();

    for config in [&cfg, &unwritten] {
        let base = ["owner", "set-root", "--agent", config, "--validator", &validator, "--retire", &validator, "--not-a-phone"];
        // the agent key's x and y pasted, the challenge to be answered by the agent's key itself
        let refused = chain.fails(&[&base[..], &["--public-key", &pasted, "--new-key", &agent_spec]].concat());
        assert!(refused.contains("the new root key is the agent's key") && refused.contains("Nothing sent"), "{refused}");
        assert!(!refused.contains("new root key:") && !refused.contains("holds the key"), "refused before the challenge: {refused}");
        // the agent key's spec alone as the new key
        let refused = chain.fails(&[&base[..], &["--new-key", &agent_spec]].concat());
        assert!(refused.contains("the new root key is the agent's key"), "{refused}");
        // the pair pasted with no proof asked of any key: the comparison comes before that choice
        let refused = chain.fails(&[&base[..], &["--public-key", &pasted, "--no-proof-of-possession"]].concat());
        assert!(refused.contains("the new root key is the agent's key"), "{refused}");
    }
    // the root stayed with the owner: it signs a root operation
    chain.ok(&["op", "send", "--agent", &cfg, "--root", "--target", &counter, "--data", INCREMENT]);
    assert_eq!(chain.counter(), counter_before + U256::from(1));

    // a key of the owner's goes through after the refusals, and is root
    chain.ok(&[
        "owner", "set-root", "--agent", &cfg, "--validator", &validator, "--retire", &validator, "--not-a-phone", "--new-key",
        &spec(&new_owner),
    ]);
    let new_cfg = chain.config(
        "new-owner.json",
        &Cfg { owner: &new_owner, recovery: Some(&recovery), account: Some(account.clone()), ..base_cfg(&new_owner, &agent, &counter, until) },
    );
    chain.ok(&["op", "send", "--agent", &new_cfg, "--root", "--target", &counter, "--data", INCREMENT]);
    assert_eq!(chain.counter(), counter_before + U256::from(2));

    // the way back (the changelog's sentence). The root goes to the mandate's agent key by a config that
    // calls another key the agent's: the tool knows the agent's key by the config alone
    let other = key(8);
    let elsewhere = chain.config(
        "elsewhere.json",
        &Cfg { recovery: Some(&recovery), account: Some(account.clone()), ..base_cfg(&new_owner, &other, &counter, until) },
    );
    chain.ok(&[
        "owner", "set-root", "--agent", &elsewhere, "--validator", &validator, "--retire", &validator, "--not-a-phone", "--new-key",
        &agent_spec,
    ]);
    // its truthful config names one key as both, which is refused where the owner's public key is written (#647)
    let truthful = chain.config(
        "agent-is-root.json",
        &Cfg { recovery: Some(&recovery), account: Some(account.clone()), ..base_cfg(&agent, &agent, &counter, until) },
    );
    let refused = chain.fails(&["owner", "status", "--agent", &truthful]);
    assert!(refused.contains("ownerPublicKey is the agent's key"), "{refused}");
    // and is read with it left out: the agent's key, as the root, hands the root to the owner's key
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&truthful).unwrap()).unwrap();
    v.as_object_mut().unwrap().remove("ownerPublicKey").expect("the harness writes ownerPublicKey");
    let way_back = chain.dir.join("agent-is-root-way-back.json").to_str().unwrap().to_string();
    std::fs::write(&way_back, v.to_string()).unwrap();
    chain.ok(&[
        "owner", "set-root", "--agent", &way_back, "--validator", &validator, "--retire", &validator, "--not-a-phone", "--new-key",
        &spec(&owner),
    ]);
    chain.ok(&["op", "send", "--agent", &cfg, "--root", "--target", &counter, "--data", INCREMENT]);
    assert_eq!(chain.counter(), counter_before + U256::from(3));
}

// ---------------------------------------------------------------- phone owner (P1)

/// GET over the harness's bare TCP client (the CLI's LAN session is plain HTTP).
fn http_get(url: &str) -> Vec<u8> {
    let rest = url.strip_prefix("http://").unwrap();
    let (host, path) = rest.split_once('/').map(|(h, p)| (h, format!("/{p}"))).unwrap_or((rest, "/".into()));
    let mut s = TcpStream::connect(host).unwrap();
    write!(s, "GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n").unwrap();
    let mut resp = Vec::new();
    s.read_to_end(&mut resp).unwrap();
    let sep = resp.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    resp[sep + 4..].to_vec()
}

/// What the phone does, in a thread: wait for the QR the CLI writes to
/// `qr_file`, fetch the request, check the commitment, recompute the hash,
/// sign with `key` (or misbehave as `mode` says), post the answer.
/// The phone side of the protocol with a software key. Modes: `sign`,
/// `wrong-hash`, `refuse` answer a sign request; `enroll` and `enroll-refuse`
/// answer an enrollment request with `key` as the new key (no attestation:
/// a simulator has none; `enroll-fake-attestation` claims a hardware key with
/// evidence that is not a chain). `prove` answers a health request as an
/// honest phone that holds `key` for the account — it signs when that is the
/// key the laptop named and says so when it is not; `prove-lost` is the phone
/// that no longer holds a key; `prove-forge` signs with `key` whatever the
/// laptop named. Every answer carries the MAC of the QR's secret,
/// as the app's does; a mode ending in `-nomac` posts without it — a host on
/// the network that saw the session URL but never the QR.
///
/// The thread returns whether the laptop **confirmed** the answer: its reply
/// was the confirmation MAC under the session's secret, the only thing the
/// app takes as "the laptop has it".
/// A QR file carries the session secret: the CLI writes it owner-only
/// (#154), and so does the path attacker below when it relays one.
fn assert_owner_only(path: &std::path::Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(path).expect("the QR file").permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "the QR file {} has mode {mode:o}", path.display());
    }
}

/// A client that opens the session's POST, announces a body and sends none of
/// it, holding the connection for `hold`. The body announced is over 1 KiB:
/// the HTTP server reads a smaller one itself before it hands the request
/// over, so only a larger one reaches the session unread.
fn stalled_post(qr_file: std::path::PathBuf, hold: Duration) -> std::thread::JoinHandle<()> {
    use owner_core::request::QrPayload;
    use std::io::Write;
    std::thread::spawn(move || {
        let started = std::time::Instant::now();
        let uri = loop {
            if let Ok(u) = std::fs::read_to_string(&qr_file) {
                if u.starts_with("tpmsign:") {
                    break u;
                }
            }
            assert!(started.elapsed() < Duration::from_secs(30), "the CLI never showed a QR");
            std::thread::sleep(Duration::from_millis(50));
        };
        let qr = QrPayload::parse(&uri).expect("a valid QR payload");
        let rest = qr.url.strip_prefix("http://").expect("an http URL");
        let (host, path) = rest.split_once('/').expect("a path");
        let mut stream = TcpStream::connect(host).expect("the session's port");
        write!(stream, "POST /{path} HTTP/1.1\r\nHost: {host}\r\nContent-Length: 4096\r\n\r\n").unwrap();
        stream.flush().unwrap();
        std::thread::sleep(hold);
    })
}

fn phone_simulator(qr_file: std::path::PathBuf, key: Key, mode: &'static str) -> std::thread::JoinHandle<bool> {
    phone_simulator_after(qr_file, key, mode, Duration::ZERO)
}

/// What a link does for a session whose code names an address apart from the one bound (#616):
/// a connection the phone makes to `named` arrives at the laptop's listener. The simulated phone
/// connects to the host of its code, so the code the CLI wrote to `from`, checked to name `named`,
/// is written to `to` with the listener's own address in its place. Its commitment and its
/// secret are the CLI's, untouched.
fn carried_by_a_link(from: PathBuf, to: PathBuf, named: &'static str) -> std::thread::JoinHandle<()> {
    use owner_core::request::QrPayload;
    std::thread::spawn(move || {
        let started = Instant::now();
        let uri = loop {
            if let Ok(u) = std::fs::read_to_string(&from) {
                if u.starts_with("tpmsign:") {
                    break u;
                }
            }
            assert!(started.elapsed() < Duration::from_secs(30), "the CLI never showed a QR");
            std::thread::sleep(Duration::from_millis(50));
        };
        let qr = QrPayload::parse(&uri).expect("a code the phone takes");
        let rest = qr.url.strip_prefix(&format!("http://{named}:")).unwrap_or_else(|| panic!("the code names {named}: {}", qr.url));
        let linked = QrPayload { url: format!("http://127.0.0.1:{rest}"), ..qr }.to_uri();
        let mut file = std::fs::OpenOptions::new();
        file.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut file, 0o600);
        file.open(&to).unwrap().write_all(linked.as_bytes()).unwrap();
    })
}

/// `delay` holds the answer back, so another "phone" can post first.
fn phone_simulator_after(qr_file: std::path::PathBuf, key: Key, mode: &'static str, delay: Duration) -> std::thread::JoinHandle<bool> {
    phone_simulator_keeping(qr_file, key, mode, delay, Default::default())
}

/// What the simulated phone keeps between its sessions, as the apps do (#514, item 2): the
/// records of the mandates it signed, in signing order, and here the last review it showed.
#[derive(Default)]
struct PhoneStore {
    records: Vec<owner_core::review::MandateRecord>,
    shown: String,
}

fn phone_simulator_keeping(
    qr_file: std::path::PathBuf,
    key: Key,
    mode: &'static str,
    delay: Duration,
    store: Arc<std::sync::Mutex<PhoneStore>>,
) -> std::thread::JoinHandle<bool> {
    use owner_core::enroll::{EnrollRequest, EnrollResponse};
    use owner_core::request::{answer_mac, commitment, verify_confirmation_mac, AppInfo, QrPayload, SignRequest, SignResponse, MAC_HEADER};
    let (mode, with_mac) = match mode.strip_suffix("-nomac") {
        Some(m) => (m, false),
        None => (mode, true),
    };
    std::thread::spawn(move || {
        let started = std::time::Instant::now();
        let uri = loop {
            if let Ok(u) = std::fs::read_to_string(&qr_file) {
                if u.starts_with("tpmsign:") {
                    break u;
                }
            }
            assert!(started.elapsed() < Duration::from_secs(30), "the CLI never showed a QR");
            std::thread::sleep(Duration::from_millis(50));
        };
        assert_owner_only(&qr_file);
        let qr = QrPayload::parse(&uri).expect("a valid QR payload");
        let post = |body: Vec<u8>| {
            let body = String::from_utf8(body).unwrap();
            let headers = if with_mac { format!("{MAC_HEADER}: {}\r\n", answer_mac(&qr.secret, body.as_bytes()).unwrap()) } else { String::new() };
            let reply = http_post_with(&qr.url, &body, &headers);
            verify_confirmation_mac(&qr.secret, body.as_bytes(), &reply)
        };
        let bytes = http_get(&qr.url);
        assert_eq!(commitment(&bytes), qr.commitment, "the served request must match the QR's commitment");
        std::thread::sleep(delay);
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        let app = AppInfo { platform: "simulator".into(), version: "0".into(), core: "0".into() };
        let pk = hw_signer::PublicKey {
            x: hex::decode(&key.x[2..]).unwrap().try_into().unwrap(),
            y: hex::decode(&key.y[2..]).unwrap().try_into().unwrap(),
        };
        if mode.starts_with("prove") {
            use owner_core::health::{health_digest, HealthRequest, HealthResponse};
            use p256::ecdsa::signature::hazmat::PrehashSigner;
            let req = HealthRequest::parse(&bytes, now, 300).expect("a well-formed health request");
            assert_eq!(req.chain_id().unwrap(), 31337);
            let held = match mode {
                "prove" => req.held(Some(&pk)),
                "prove-lost" => req.held(None),
                "prove-forge" => Ok(()),
                other => panic!("mode {other}"),
            };
            let resp = match held {
                Ok(()) => {
                    let phone_nonce = B256::repeat_byte(0x5a);
                    let mut scalar = [0u8; 32];
                    scalar.copy_from_slice(&hex::decode(&key.scalar[2..]).unwrap());
                    let sig: p256::ecdsa::Signature =
                        SigningKey::from_bytes(&scalar.into()).unwrap().sign_prehash(&health_digest(&req.nonce, &phone_nonce)).unwrap();
                    let (r, s) = sig.split_bytes();
                    HealthResponse::signed(&qr.commitment, phone_nonce, &hw_signer::Signature { r: r.into(), s: s.into() }, app)
                }
                Err((reason, detail)) => HealthResponse::refused(&qr.commitment, reason, Some(detail), app),
            };
            return post(resp.to_bytes());
        }
        if mode.starts_with("enroll") {
            let req = EnrollRequest::parse(&bytes, now, 300).expect("a well-formed enrollment request");
            assert_eq!(req.chain_id().unwrap(), 31337);
            assert!(!req.label.is_empty());
            let resp = match mode {
                "enroll" => EnrollResponse::enrolled(&qr.commitment, &pk, "simulator", false, &[], app),
                // claims a hardware key and attaches something DER-shaped as its evidence
                "enroll-fake-attestation" => EnrollResponse::enrolled(&qr.commitment, &pk, "tee", false, &[vec![0x30, 0x03, 0x02, 0x01, 0x01]], app),
                "enroll-refuse" => EnrollResponse::refused(&qr.commitment, "user", Some("declined on the phone".into()), app),
                other => panic!("mode {other}"),
            };
            return post(resp.to_bytes());
        }
        let req = SignRequest::parse(&bytes, now, 300).expect("a well-formed request");
        assert_eq!(req.nonce_key().unwrap(), U256::ZERO, "the phone signs root operations only");
        // the phone's own review, with the facts its build embeds (design §6, §6.7): it signs
        // the hash that review recomputed, or answers with the review's refusal
        let me = owner_core::review::EnrolledAccount::new(req.chain_id().unwrap(), req.entry_point, req.user_op.sender);
        let mut store = store.lock().unwrap();
        let review = owner_core::review::open_request_with_records(&bytes, &qr.commitment, now, &[me], &store.records);
        store.shown = review.text();
        if let owner_core::review::Verdict::Refuse(why) = &review.verdict {
            let resp = SignResponse::refused(&qr.commitment, "core", Some(why.clone()), app);
            return post(resp.to_bytes());
        }
        let hash = review.digest_to_sign().unwrap();
        assert_eq!(hash, req.user_op_hash().unwrap());
        let mut scalar = [0u8; 32];
        scalar.copy_from_slice(&hex::decode(&key.scalar[2..]).unwrap());
        let sk = SigningKey::from_bytes(&scalar.into()).unwrap();
        let sign = |h: &B256| {
            use p256::ecdsa::signature::hazmat::PrehashSigner;
            let s: p256::ecdsa::Signature = sk.sign_prehash(&h.0).unwrap();
            let (r, s) = s.split_bytes();
            hw_signer::Signature { r: r.into(), s: s.into() }
        };
        let resp = match mode {
            "sign" => {
                store.records.extend(review.mandate_record.clone());
                SignResponse::signed(&qr.commitment, hash, &sign(&hash), &pk, app)
            }
            "wrong-hash" => SignResponse::signed(&qr.commitment, hash, &sign(&B256::repeat_byte(0x42)), &pk, app),
            "refuse" => SignResponse::refused(&qr.commitment, "user", Some("declined on the phone".into()), app),
            other => panic!("mode {other}"),
        };
        post(resp.to_bytes())
    })
}

/// A host on the path between a phone and the laptop (issue #38): it points
/// the session's URL at itself, forwards the phone's requests to the laptop
/// untouched, and replaces the laptop's reply to the phone's answer. That
/// needs no secret. The laptop has accepted the answer; the phone sees no
/// confirmation. The phone gets the QR with the attacker's address through
/// `phone_qr`, when it takes the QR's text from a file, or off this terminal,
/// when it has a camera (the laptop's own QR is then not shown).
fn path_attacker(laptop_qr: PathBuf, phone_qr: Option<PathBuf>) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let started = std::time::Instant::now();
        let uri = loop {
            if let Ok(u) = std::fs::read_to_string(&laptop_qr) {
                if u.starts_with("tpmsign:") {
                    break u;
                }
            }
            assert!(started.elapsed() < Duration::from_secs(30), "the CLI never showed a QR");
            std::thread::sleep(Duration::from_millis(50));
        };
        // tpmsign:1?u=http://<host>:<port>/s/<token>&h=…&k=…
        let laptop = uri.split("u=http://").nth(1).unwrap().split('/').next().unwrap().to_string();
        let listener = TcpListener::bind(format!("{}:0", laptop.rsplit_once(':').unwrap().0)).unwrap();
        let uri = uri.replacen(&laptop, &listener.local_addr().unwrap().to_string(), 1);
        match &phone_qr {
            Some(file) => {
                // the CLI wrote laptop_qr owner-only; the relayed copy is written the same way
                assert_owner_only(&laptop_qr);
                let mut opts = std::fs::OpenOptions::new();
                opts.write(true).create(true).truncate(true);
                #[cfg(unix)]
                std::os::unix::fs::OpenOptionsExt::mode(&mut opts, 0o600);
                std::io::Write::write_all(&mut opts.open(file).unwrap(), uri.as_bytes()).unwrap();
            }
            None => {
                use qrcode::render::unicode;
                let code = qrcode::QrCode::new(uri.as_bytes()).unwrap();
                let qr = code.render::<unicode::Dense1x2>().dark_color(unicode::Dense1x2::Light).light_color(unicode::Dense1x2::Dark).quiet_zone(true).build();
                eprintln!("{qr}\n(this QR leads to a host on the path, not to the laptop; waiting for the phone…)");
            }
        }
        for stream in listener.incoming() {
            let mut phone = stream.unwrap();
            let mut reader = BufReader::new(phone.try_clone().unwrap());
            // one request: its head, then a body of Content-Length bytes
            let (mut head, mut length) = (Vec::new(), 0usize);
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                    break;
                }
                let lower = line.to_ascii_lowercase();
                if let Some(value) = lower.strip_prefix("content-length:") {
                    length = value.trim().parse().unwrap();
                }
                if !lower.starts_with("connection:") {
                    head.extend_from_slice(line.as_bytes());
                }
            }
            let mut body = vec![0u8; length];
            reader.read_exact(&mut body).unwrap();
            let mut upstream = TcpStream::connect(&laptop).unwrap();
            upstream.write_all(&[&head[..], b"Connection: close\r\n\r\n", &body[..]].concat()).unwrap();
            let mut reply = Vec::new();
            upstream.read_to_end(&mut reply).unwrap();
            if head.starts_with(b"POST ") {
                // the laptop's confirmation stops here
                phone.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok").unwrap();
                return;
            }
            phone.write_all(&reply).unwrap();
        }
    })
}

/// A phone as the owner key: the CLI serves the operation on the LAN behind
/// a QR, the (simulated) phone recomputes the hash and signs it, the CLI
/// verifies the signature and submits. A wrong signature and a refusal both
/// stop the operation before anything is sent; the agent role is refused.
/// #303: an unspecified `--listen` (`0.0.0.0`, `::`, or the IPv4-mapped
/// `::ffff:0.0.0.0`) would open the pairing
/// listener on every interface of the computer, a public one included, while
/// the code names one address. It is refused before a session opens: no QR is
/// drawn and nothing is sent. A loopback or private address still opens one
/// (`phone_owner_signs_a_root_operation` passes `127.0.0.1:0`).
#[test]
fn the_pairing_listener_never_binds_every_interface() {
    let chain = chain_or_skip!("listen-unspecified");
    let (phone, agent) = (key(7), key(2));
    let counter = chain.addr("demoCounter");
    let cfg_path = chain.config("phone.json", &base_cfg(&phone, &agent, &counter, far_future(&chain)));
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&cfg_path).unwrap()).unwrap();
    v["owner"] = phone_spec("sim-phone", &phone);
    std::fs::write(&cfg_path, serde_json::to_string_pretty(&v).unwrap()).unwrap();
    chain.deploy(&cfg_path);
    let qr_file = chain.dir.join("phone.qr");
    for listen in ["0.0.0.0:0", "[::]:0", "[::ffff:0.0.0.0]:0"] {
        let before = chain.rpc("eth_blockNumber", json!([]));
        let err = chain.fails(&[
            "op", "send", "--agent", &cfg_path, "--root", "--target", &counter, "--data", INCREMENT,
            "--listen", listen, "--phone-qr-file", qr_file.to_str().unwrap(), "--phone-timeout", "5",
        ]);
        assert!(err.contains(&format!("--listen {listen} would open the session on every interface of this computer")), "{listen}: {err}");
        assert!(!err.contains("tpmsign:1?") && !qr_file.exists(), "{listen}: no session was opened: {err}");
        assert_eq!(chain.rpc("eth_blockNumber", json!([])), before, "{listen}: nothing was sent");
    }
}

#[test]
fn phone_owner_signs_a_root_operation() {
    let chain = chain_or_skip!("phone");
    let (phone, agent) = (key(7), key(2));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    // the config, with the owner replaced by the phone key spec
    let cfg_path = chain.config("phone.json", &base_cfg(&phone, &agent, &counter, until));
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&cfg_path).unwrap()).unwrap();
    v["owner"] = phone_spec("sim-phone", &phone);
    std::fs::write(&cfg_path, serde_json::to_string_pretty(&v).unwrap()).unwrap();
    let account = chain.deploy(&cfg_path); // the agent's first operation; no owner signature needed
    let qr_file = chain.dir.join("phone.qr");
    let qr = qr_file.to_str().unwrap();

    // 1. a real root operation, signed on the "phone"
    let sim = phone_simulator(qr_file.clone(), key(7), "sign");
    let before = chain.counter();
    let out = chain.ok(&[
        "op", "send", "--agent", &cfg_path, "--root", "--target", &counter, "--data", INCREMENT,
        "--listen", "127.0.0.1:0", "--phone-qr-file", qr, "--phone-timeout", "60",
    ]);
    sim.join().unwrap();
    assert!(out.contains("path:           root (owner key)"), "{out}");
    assert!(out.contains("phone:          signed, signature verified"), "{out}");
    // the laptop previews the phone's review of the CLI's own request (P2)
    assert!(out.contains("what the phone will show (owner-core") && out.contains("+test-chains"), "{out}");
    assert!(out.contains("Call: increment()"), "{out}");
    assert!(out.contains("demo counter (verified in this build)"), "{out}");
    assert!(out.contains("Maximum gas cost:"), "{out}");
    assert!(!out.contains("will REFUSE"), "{out}");
    assert_eq!(chain.counter(), before + U256::from(1));
    let _ = std::fs::remove_file(&qr_file);

    // 2. a signature over another hash is rejected (400) and the session keeps waiting
    //    for the phone — a host on the LAN with the token can only make it fail; nothing sent
    let sim = phone_simulator(qr_file.clone(), key(7), "wrong-hash");
    let before = chain.counter();
    let err = chain.fails(&[
        "op", "send", "--agent", &cfg_path, "--root", "--target", &counter, "--data", INCREMENT,
        "--listen", "127.0.0.1:0", "--phone-qr-file", qr, "--phone-timeout", "4",
    ]);
    sim.join().unwrap();
    assert!(err.contains("does not verify"), "{err}");
    assert!(err.contains("no answer from the phone within 4s"), "the session waited on after the bad answer: {err}");
    assert_eq!(chain.counter(), before);
    let _ = std::fs::remove_file(&qr_file);

    // 3. the phone refuses: the CLI reports it and sends nothing
    let sim = phone_simulator(qr_file.clone(), key(7), "refuse");
    let err = chain.fails(&[
        "op", "send", "--agent", &cfg_path, "--root", "--target", &counter, "--data", INCREMENT,
        "--listen", "127.0.0.1:0", "--phone-qr-file", qr, "--phone-timeout", "60",
    ]);
    sim.join().unwrap();
    assert!(err.contains("the phone refused: user"), "{err}");
    assert_eq!(chain.counter(), before);

    // 4. a phone can never be the agent key
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&cfg_path).unwrap()).unwrap();
    v["owner"] = json!({"software": key(1).scalar});
    v["agent"] = phone_spec("sim-phone", &phone);
    v["account"] = json!(account);
    let bad = chain.dir.join("phone-as-agent.json");
    std::fs::write(&bad, serde_json::to_string_pretty(&v).unwrap()).unwrap();
    let err = chain.fails(&["demo", "--agent", bad.to_str().unwrap()]);
    assert!(err.contains("signs only owner operations"), "{err}");

    // 5. a config whose fingerprint is not its key's is refused before any session
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&cfg_path).unwrap()).unwrap();
    v["owner"]["phone"]["fingerprint"] = json!(fingerprint_of(&key(8)));
    let wrong = chain.dir.join("phone-wrong-fp.json");
    std::fs::write(&wrong, serde_json::to_string_pretty(&v).unwrap()).unwrap();
    let err = chain.fails(&[
        "op", "send", "--agent", wrong.to_str().unwrap(), "--root", "--target", &counter, "--data", INCREMENT,
        "--listen", "127.0.0.1:0", "--phone-timeout", "5",
    ]);
    assert!(err.contains("is not the fingerprint of its publicKey"), "{err}");
    assert!(!err.contains("tpmsign:1?"), "no session was opened: {err}");

    // 6. the phone reviews what it signs (P2): a call it cannot classify is refused on the
    //    phone with the review's reason, and the laptop had said so before the QR
    let _ = std::fs::remove_file(&qr_file);
    let sim = phone_simulator(qr_file.clone(), key(7), "sign");
    let before = chain.counter();
    let err = chain.fails(&[
        "op", "send", "--agent", &cfg_path, "--root", "--target", "0x7000000000000000000000000000000000000007", "--data", "0xdeadbeef",
        "--listen", "127.0.0.1:0", "--phone-qr-file", qr, "--phone-timeout", "60",
    ]);
    sim.join().unwrap();
    assert!(err.contains("the phone will REFUSE this operation"), "{err}");
    assert!(err.contains("the phone refused: core") && err.contains("cannot decode"), "{err}");
    assert_eq!(chain.counter(), before);

    // 6-allowance. #589: a direct `increaseAllowance` is refused the same way, and both the
    //    laptop's word before the QR and the phone's refusal say what the call is
    let _ = std::fs::remove_file(&qr_file);
    let sim = phone_simulator(qr_file.clone(), key(7), "sign");
    let spender = "0x000000000000000000000000000000000000bEEF";
    let increase = format!("0x39509351{:0>64}{:064x}", &spender[2..], 5);
    let err = chain.fails(&[
        "op", "send", "--agent", &cfg_path, "--root", "--target", "0x7000000000000000000000000000000000000007", "--data", &increase,
        "--listen", "127.0.0.1:0", "--phone-qr-file", qr, "--phone-timeout", "60",
    ]);
    sim.join().unwrap();
    let named = format!("is ERC-20 increaseAllowance: {spender} may spend 5 (raw units, unverified decimals) more of this token than it may now");
    assert!(err.contains("the phone will REFUSE this operation") && err.contains("the phone refused: core"), "{err}");
    assert_eq!(err.matches(&named).count(), 2, "{err}");
    assert!(!err.contains("cannot decode"), "{err}");
    assert_eq!(chain.counter(), before);

    // 6-stall. a host on the network that saw the session's URL opens an answer and sends no
    //     body. It holds its own connection and nothing else: the phone, a moment later, is
    //     served and signs. Before #178 the session waited on that body for all the time it
    //     had left and ended with "no answer from the phone".
    let _ = std::fs::remove_file(&qr_file);
    let staller = stalled_post(qr_file.clone(), Duration::from_secs(7));
    let sim = phone_simulator_after(qr_file.clone(), key(7), "sign", Duration::from_millis(1500));
    let before = chain.counter();
    let out = chain.ok(&[
        "op", "send", "--agent", &cfg_path, "--root", "--target", &counter, "--data", INCREMENT,
        "--listen", "127.0.0.1:0", "--phone-qr-file", qr, "--phone-timeout", "6",
    ]);
    sim.join().unwrap();
    staller.join().unwrap();
    assert!(out.contains("phone:          signed, signature verified"), "{out}");
    assert_eq!(chain.counter(), before + U256::from(1));

    // 6a. a host on the network that never saw the QR posts a refusal in the phone's place:
    //     it carries no MAC of the session's secret, so it is ignored and the phone's own
    //     answer, a moment later, signs the operation
    let _ = std::fs::remove_file(&qr_file);
    let forger = phone_simulator(qr_file.clone(), key(7), "refuse-nomac");
    let sim = phone_simulator_after(qr_file.clone(), key(7), "sign", Duration::from_millis(1500));
    let before = chain.counter();
    let out = chain.ok(&[
        "op", "send", "--agent", &cfg_path, "--root", "--target", &counter, "--data", INCREMENT,
        "--listen", "127.0.0.1:0", "--phone-qr-file", qr, "--phone-timeout", "60",
    ]);
    forger.join().unwrap();
    sim.join().unwrap();
    assert!(out.contains("without this session's secret was ignored"), "{out}");
    assert!(out.contains("phone:          signed, signature verified"), "{out}");
    assert_eq!(chain.counter(), before + U256::from(1));

    // 7. a new agent permission installed through the phone: the laptop previews the mandate
    //    the phone shows — the modules named by the build, the allow-list, the agent's key —
    //    and the agent then runs under it
    let _ = std::fs::remove_file(&qr_file);
    let agent2 = key(3);
    let cfg2 = chain.config(
        "phone-perm2.json",
        &Cfg { agent: &agent2, permission: "0x74657332", account: Some(account.clone()), ..base_cfg(&phone, &agent, &counter, until) },
    );
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&cfg2).unwrap()).unwrap();
    v["owner"] = phone_spec("sim-phone", &phone);
    std::fs::write(&cfg2, serde_json::to_string_pretty(&v).unwrap()).unwrap();
    let sim = phone_simulator(qr_file.clone(), key(7), "sign");
    let out = chain.ok(&["permission", "add", "--agent", &cfg2, "--listen", "127.0.0.1:0", "--phone-qr-file", qr, "--phone-timeout", "60"]);
    sim.join().unwrap();
    assert!(out.contains("Install agent permission: 0x74657332"), "{out}");
    assert!(out.contains("AgentPolicy (verified in this build)") && out.contains("P256Signer (verified in this build)"), "{out}");
    assert!(out.contains("demo counter (verified in this build) · increment"), "{out}");
    assert!(out.contains(&format!("Agent key: {}", fingerprint_of(&agent2))), "{out}");
    assert!(!out.contains("will REFUSE"), "{out}");
    let before = chain.counter();
    chain.ok(&["demo", "--agent", &cfg2]);
    assert_eq!(chain.counter(), before + U256::from(1), "the agent runs under the permission the phone installed");
}

/// #514, item 2: a rotation signed on a phone is compared with the mandate it replaces, on the
/// phone from the phone's own records, filed under the installation number the laptop gave, and
/// here, before the QR, from the transaction that installed that mandate.
#[test]
fn a_rotation_is_compared_with_the_mandate_it_replaces() {
    let chain = chain_or_skip!("rotation-compared");
    let (phone, agent, other) = (key(7), key(2), key(3));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    let with_phone = |name: &str, cfg: &Cfg, budget: Option<&str>| {
        let path = chain.config(name, cfg);
        let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        v["owner"] = phone_spec("sim-phone", &phone);
        if let Some(budget) = budget {
            v["policy"]["budget"] = json!(budget);
        }
        std::fs::write(&path, v.to_string()).unwrap();
        path
    };
    let first = Cfg { agent: &agent, ..base_cfg(&phone, &agent, &counter, until) };
    let account = chain.deploy(&with_phone("agent.json", &first, None)); // the agent's own first operation
    let first = Cfg { account: Some(account.clone()), ..first };
    let pinned = with_phone("pinned.json", &first, None);
    let qr_file = chain.dir.join("phone.qr");
    let session = ["--listen", "127.0.0.1:0", "--phone-qr-file", qr_file.to_str().unwrap(), "--phone-timeout", "60"];
    let store: Arc<std::sync::Mutex<PhoneStore>> = Default::default();
    // one rotation signed on the phone: what the laptop printed, and the section as each of the two showed it
    const TITLE: &str = "Against the mandate it replaces";
    let section = |text: &str| -> Vec<String> {
        text.lines().skip_while(|l| !l.contains(TITLE)).take_while(|l| !l.trim().is_empty()).map(|l| l.trim().to_string()).collect()
    };
    let rotate = |url: Option<&str>, cfg: &str, old: &str, more: &[&str]| {
        let _ = std::fs::remove_file(&qr_file);
        let sim = phone_simulator_keeping(qr_file.clone(), key(7), "sign", Duration::ZERO, store.clone());
        let args = [&["permission", "rotate", "--agent", cfg, "--old-id", old], &session[..], more].concat();
        let out = match url {
            Some(url) => chain.output_through(url, &args),
            None => chain.cli(&args),
        };
        let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert!(out.status.success(), "{said}");
        sim.join().unwrap();
        let on_phone = section(&store.lock().unwrap().shown);
        (section(&said), on_phone, said)
    };
    let recorded = || store.lock().unwrap().records.last().unwrap().epoch;

    // the first mandate was installed by the agent's own operation: this phone has no record of it and
    // says so; the laptop reads it from the chain, and says whose record the phone compares with
    let (here, phone_says, said) = rotate(None, &pinned, "0x74657331", &[]);
    assert!(phone_says.iter().any(|l| l.contains("Not one this phone signed")), "{phone_says:?}");
    assert!(here.iter().any(|l| l.contains("Nothing loosens")) && !here.iter().any(|l| l.contains("Not one this phone signed")), "{said}");
    assert!(said.contains("the phone compares with its own record of what it signed"), "{said}");
    // in place: the uninstall in the same operation makes it the id's second installation
    assert_eq!(recorded(), Some(1));
    let shown = chain.ok(&["permission", "show", "--agent", &pinned]);
    assert!(shown.contains("installation    1 of this id on this policy"), "{shown}");

    // the same mandate again: found under the number the laptop gave, and nothing loosens on either side
    let (here, phone_says, said) = rotate(None, &pinned, "0x74657331", &[]);
    assert_eq!(here, phone_says, "{said}");
    assert!(here.iter().any(|l| l.contains("Nothing loosens")) && !here.iter().any(|l| l.contains("differs")), "{said}");
    assert_eq!(recorded(), Some(2));

    // another agent key and a budget raised, under a new id: both named, the same on both sides
    let wide = Cfg { agent: &other, permission: "0x77696465", ..first };
    let wide_path = with_phone("wide.json", &wide, Some("2000000000000000000"));
    let (here, phone_says, said) = rotate(None, &wide_path, "0x74657331", &[]);
    assert_eq!(here, phone_says, "{said}");
    assert!(here.iter().any(|l| l.contains(&fingerprint_of(&other))) && here.iter().any(|l| l.contains("Budget raised: from 1 to 2 ETH")), "{said}");
    assert!(!here.iter().any(|l| l.contains("Nothing loosens")), "{said}");
    assert_eq!(recorded(), Some(0), "a new id's first installation");

    // a node that no longer serves the install's transaction: not compared here, with the reason, and
    // the phone, which needs nothing of the laptop, compares all the same. The rotation itself goes
    // there on the owner's word alone (AK8-07): the ended mandate's paymasters are in that transaction
    let forgets = node_with(&chain, |request| (request["method"] == "eth_getTransactionByHash").then(|| json!({"result": null})));
    // (the flag's earlier name, which is still taken)
    let (_, phone_says, said) = rotate(Some(&forgets), &wide_path, "0x77696465", &["--leave-paymaster-allowances"]);
    assert!(said.contains("could not be read here, so it is not compared above") && said.contains("0x77696465: the RPC has the event"), "{said}");
    assert!(said.contains("the paymasters of permission 0x77696465 could not be read from its install"), "{said}");
    assert!(phone_says.iter().any(|l| l.contains("Nothing loosens")), "{phone_says:?}");
    assert_eq!(recorded(), Some(1));

    // an operation that ends nothing has no such section, and its mandate is recorded all the same
    let _ = std::fs::remove_file(&qr_file);
    let sim = phone_simulator_keeping(qr_file.clone(), key(7), "sign", Duration::ZERO, store.clone());
    let added = with_phone("added.json", &Cfg { permission: "0x61646431", ..wide }, None);
    let said = chain.ok(&[&["permission", "add", "--agent", &added], &session[..]].concat());
    sim.join().unwrap();
    assert!(!said.contains(TITLE), "{said}");
    assert_eq!((recorded(), store.lock().unwrap().records.len()), (Some(0), 5));

    // #611: a node that keeps no earlier state. The print looks for the install as the rotation does:
    // with `--from-block`, in the policy's logs, and the section is here as on the phone; without it
    // the rotation goes on the owner's word alone, and the print says why it compares nothing
    let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let earlier = asked.clone();
    let recent = node_with(&chain, move |request| {
        let old = request["method"] == "eth_call" && request["params"][1].as_str().is_some_and(|block| block.starts_with("0x"));
        old.then(|| {
            earlier.fetch_add(1, Ordering::SeqCst);
            json!({"error": {"code": -32000, "message": "missing trie node"}})
        })
    });
    let (here, phone_says, said) = rotate(Some(&recent), &wide_path, "0x77696465", &["--from-block", "0"]);
    assert_eq!(asked.load(Ordering::SeqCst), 0, "with the flag no earlier state is asked for, by the print either: {said}");
    assert_eq!(here, phone_says, "{said}");
    assert!(here.iter().any(|l| l.contains("Nothing loosens")) && !said.contains("could not be read here"), "{said}");
    let (_, phone_says, said) = rotate(Some(&recent), &wide_path, "0x77696465", &["--leave-unread-allowances"]);
    assert!(asked.load(Ordering::SeqCst) > 0, "no earlier state was asked for: the case this checks");
    assert!(said.contains("could not be read here, so it is not compared above") && said.contains("--from-block"), "{said}");
    assert!(phone_says.iter().any(|l| l.contains("Nothing loosens")), "{phone_says:?}");
}

/// Design §2.1 and §9.4: enrollment on the (simulated) phone, the handover
/// to the enrolled key with the fingerprint check, then a root operation
/// signed through the LAN session — and what is refused on the way.
#[test]
fn phone_is_enrolled_then_takes_over_root() {
    let chain = chain_or_skip!("phone-enroll");
    let (owner, agent, recovery, phone) = (key(1), key(2), key(4), key(9));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    let account = chain.deploy(&chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until)));
    let cfg = chain.config(
        "owner.json",
        &Cfg { recovery: Some(&recovery), account: Some(account.clone()), ..base_cfg(&owner, &agent, &counter, until) },
    );
    let qr_file = chain.dir.join("enroll.qr");
    let qr = qr_file.to_str().unwrap();
    let out_dir = chain.dir.join("enrollment");
    let out = out_dir.to_str().unwrap();

    // the config must name the account (§5.5)
    let unpinned = chain.config("unpinned.json", &base_cfg(&owner, &agent, &counter, until));
    let err = chain.fails(&["key", "create", "--phone", "owner-phone", "--agent", &unpinned, "--listen", "127.0.0.1:0", "--phone-timeout", "5"]);
    assert!(err.contains("pin `account`"), "{err}");

    let fp = fingerprint_of(&phone);
    // a deployments file without the validator with a delay (#557), as one from before it was deployed;
    // its name is sent in `a_replaced_confirmation_does_not_cost_the_account`
    let known = chain.dir.join("deployments.json");
    let mut dep: Value = serde_json::from_str(&std::fs::read_to_string(&known).unwrap()).unwrap();
    dep.as_object_mut().unwrap().remove("timelockedP256RecoveryValidator").expect("the harness names it");
    std::fs::write(&known, dep.to_string()).unwrap();
    let two_groups = fp[..11].to_lowercase(); // what the owner types from the phone's screen
    let session = ["--listen", "127.0.0.1:0", "--phone-qr-file", qr, "--phone-timeout", "60", "--phone-fingerprint", &two_groups];

    // the label is checked before any QR
    let err = chain.fails(&["key", "create", "--phone", "", "--agent", &cfg, "--listen", "127.0.0.1:0", "--phone-timeout", "5"]);
    assert!(err.contains("label must be 1 to 64"), "{err}");
    // the fingerprint is asked for by default, which needs a terminal: said before any QR
    let err = chain.fails(&["key", "create", "--phone", "owner-phone", "--agent", &cfg, "--listen", "127.0.0.1:0", "--phone-timeout", "5"]);
    assert!(err.contains("--phone-fingerprint") && err.contains("--phone-skip-fingerprint"), "{err}");
    assert!(!err.contains("tpmsign:1?"), "no session: {err}");

    // 1. the phone declines
    let sim = phone_simulator(qr_file.clone(), key(9), "enroll-refuse");
    let err = chain.fails(&[&["key", "create", "--phone", "owner-phone", "--agent", &cfg], &session[..]].concat());
    sim.join().unwrap();
    assert!(err.contains("the phone refused: user"), "{err}");
    let _ = std::fs::remove_file(&qr_file);

    // 2. a simulator has no attestation: rejected (400, the session waits on) unless allowed
    let sim = phone_simulator(qr_file.clone(), key(9), "enroll");
    let err = chain.fails(&[&["key", "create", "--phone", "owner-phone", "--agent", &cfg, "--phone-timeout", "4"], &session[..4], &session[6..]].concat());
    sim.join().unwrap();
    assert!(err.contains("no attestation evidence"), "{err}");
    assert!(err.contains("no answer from the phone within"), "the session kept waiting after the rejected answer: {err}");
    let _ = std::fs::remove_file(&qr_file);

    // 2a. an answer that claims a hardware key must prove it (P3): evidence that is not a
    //     chain to an attestation root ends the session with the reason, and nothing is enrolled.
    //     Before the verifier, this answer was accepted as "tee".
    let sim = phone_simulator(qr_file.clone(), key(9), "enroll-fake-attestation");
    let err = chain.fails(&[&["key", "create", "--phone", "owner-phone", "--agent", &cfg], &session[..]].concat());
    sim.join().unwrap();
    assert!(err.contains("the key attestation was not accepted"), "{err}");
    assert!(!err.contains("enrolled phone owner key"), "{err}");
    let _ = std::fs::remove_file(&qr_file);
    // StrongBox cannot be required of an answer without evidence, and the two flags exclude each other
    let sim = phone_simulator(qr_file.clone(), key(9), "enroll");
    let err = chain.fails(&[&["key", "create", "--phone", "owner-phone", "--agent", &cfg, "--require-strongbox", "--phone-timeout", "4"], &session[..4], &session[6..]].concat());
    sim.join().unwrap();
    assert!(err.contains("no attestation evidence"), "{err}");
    let _ = std::fs::remove_file(&qr_file);
    let err = chain.fails(&["key", "create", "--phone", "owner-phone", "--agent", &cfg, "--require-strongbox", "--allow-no-attestation"]);
    assert!(err.contains("cannot be used with"), "{err}");
    let err = chain.fails(&["key", "create", "--phone", "owner-phone", "--agent", &cfg, "--android-app-digest", "abcd"]);
    assert!(err.contains("--android-app-digest") && err.contains("32 bytes"), "{err}");

    // 3. enrolled: the key, its fingerprint, the next step, the config snippet
    let sim = phone_simulator(qr_file.clone(), key(9), "enroll");
    let text = chain.ok(&[&["key", "create", "--phone", "owner-phone", "--agent", &cfg, "--allow-no-attestation", "--out", out], &session[..]].concat());
    assert!(sim.join().unwrap(), "the laptop's reply is its confirmation under the session's secret, not a bare 200");
    // the secret is in the QR and the QR file, never in the text the terminal keeps
    let shown_uri = text.lines().find(|l| l.starts_with("tpmsign:1?")).expect("the URI line");
    assert!(shown_uri.ends_with("&k=<in the QR only>"), "{shown_uri}");
    let real_uri = std::fs::read_to_string(&qr_file).unwrap();
    let secret = real_uri.rsplit("&k=").next().unwrap();
    assert!(secret.len() == 22 && !text.contains(secret), "the session secret is not printed");
    assert!(text.contains(&format!("x = {}", phone.x)), "{text}");
    assert!(text.contains(&format!("fingerprint    {fp}   (confirmed")), "{text}");
    assert!(text.contains("security level simulator (the phone's own word)"), "{text}");
    assert!(text.contains("attestation    none"), "{text}");
    assert!(text.contains("Nothing changed on-chain"), "{text}");
    assert!(text.contains(&format!("--expect-fingerprint {fp}")), "{text}");
    let saved: Value = serde_json::from_str(&std::fs::read_to_string(out_dir.join("enroll-response.json")).unwrap()).unwrap();
    assert_eq!(saved["publicKey"]["x"].as_str().unwrap().to_lowercase(), phone.x.to_lowercase());
    let req: Value = serde_json::from_str(&std::fs::read_to_string(out_dir.join("enroll-request.json")).unwrap()).unwrap();
    assert_eq!(req["account"].as_str().unwrap().to_lowercase(), account.to_lowercase());
    assert_eq!(req["label"], "owner-phone");
    assert!(req.get("laptopPins").is_none(), "the build knows every contract of this deployment: nothing to pin");
    assert!(!text.contains("names sent to the phone"), "{text}");

    // 3a. a deployment with a contract the phone's build does not know: the laptop pins its
    //     name for it (design §4.3), and only for it
    let _ = std::fs::remove_file(&qr_file);
    let stranger = "0x9000000000000000000000000000000000000009";
    let mut dep: Value = serde_json::from_str(&std::fs::read_to_string(chain.dir.join("deployments.json")).unwrap()).unwrap();
    dep["demoCounter"] = json!(stranger);
    std::fs::write(chain.dir.join("deployments-odd.json"), dep.to_string()).unwrap();
    let mut odd: Value = serde_json::from_str(&std::fs::read_to_string(&cfg).unwrap()).unwrap();
    odd["deployments"] = json!(chain.dir.join("deployments-odd.json"));
    let odd_cfg = chain.dir.join("owner-odd.json");
    std::fs::write(&odd_cfg, serde_json::to_string_pretty(&odd).unwrap()).unwrap();
    let odd_out = chain.dir.join("enrollment-odd");
    let sim = phone_simulator(qr_file.clone(), key(9), "enroll");
    let text = chain.ok(&[
        &["key", "create", "--phone", "owner-phone", "--agent", odd_cfg.to_str().unwrap(), "--allow-no-attestation", "--out", odd_out.to_str().unwrap()],
        &session[..],
    ]
    .concat());
    sim.join().unwrap();
    assert!(text.contains("names sent to the phone") && text.contains("counter (config)"), "{text}");
    let req: Value = serde_json::from_str(&std::fs::read_to_string(odd_out.join("enroll-request.json")).unwrap()).unwrap();
    let pins = req["laptopPins"].as_object().expect("the request carries the pins");
    assert_eq!(pins.len(), 1, "{pins:?}");
    let (pinned, name) = pins.iter().next().unwrap();
    assert_eq!((pinned.to_lowercase().as_str(), name.as_str().unwrap()), (stranger, "counter (config)"));
    // a label the phone would not show is stopped before any QR
    let err = chain.fails(&["key", "create", "--phone", "owner\u{202e}phone", "--agent", &cfg, "--listen", "127.0.0.1:0", "--phone-timeout", "5"]);
    assert!(err.contains("plain text"), "{err}");
    let _ = std::fs::remove_file(&qr_file);
    // the snippet it printed is a valid owner spec
    let snippet_start = text.find("{\n  \"owner\"").expect("a config snippet");
    let snippet_end = snippet_start + text[snippet_start..].find("\n}").expect("the snippet's end") + 2;
    let snippet: Value = serde_json::from_str(&text[snippet_start..snippet_end]).expect("the snippet parses");
    assert_eq!(snippet["owner"]["phone"]["fingerprint"], fp);
    assert_eq!(snippet["owner"]["phone"]["attestation"], "none", "the config records that nothing places this key in hardware");
    assert_eq!(snippet["owner"]["phone"]["revocation"], "not checked");
    assert_eq!(snippet["owner"]["phone"]["bootState"], "none", "no evidence, so no boot state either");

    // 3b. the answer is authenticated by the secret in the QR: a host on the network that saw
    // the session URL in the phone's GET, but never the QR, posts its own key first. With the
    // fingerprint check skipped, it is still ignored (no MAC), gets no confirmation, and the
    // phone's answer is the one accepted and confirmed.
    let _ = std::fs::remove_file(&qr_file);
    let intruder = phone_simulator(qr_file.clone(), key(8), "enroll-nomac");
    let real = phone_simulator_after(qr_file.clone(), key(9), "enroll", Duration::from_millis(1500));
    let text = chain.ok(&[
        "key", "create", "--phone", "owner-phone", "--agent", &cfg, "--allow-no-attestation", "--phone-skip-fingerprint",
        "--listen", "127.0.0.1:0", "--phone-qr-file", qr, "--phone-timeout", "60",
    ]);
    assert!(!intruder.join().unwrap(), "the intruder got no confirmation");
    assert!(real.join().unwrap(), "the phone did");
    assert!(text.contains("without this session's secret was ignored"), "{text}");
    assert!(text.contains(&format!("fingerprint    {fp}   ← not confirmed here (--phone-skip-fingerprint)")), "{text}");
    assert!(!text.contains(&key(8).x), "no line names the intruder's key: {text}");

    // 3c. someone who could read the QR (so they have the secret) and is on the network too:
    // the fingerprint from the phone's own screen, when the owner gives it, still rejects
    // their key (400), the session waits on, and the phone's answer is the one accepted.
    let _ = std::fs::remove_file(&qr_file);
    let intruder = phone_simulator_after(qr_file.clone(), key(8), "enroll", Duration::ZERO);
    let real = phone_simulator_after(qr_file.clone(), key(9), "enroll", Duration::from_millis(1500));
    let text = chain.ok(&[&["key", "create", "--phone", "owner-phone", "--agent", &cfg, "--allow-no-attestation"], &session[..]].concat());
    intruder.join().unwrap();
    real.join().unwrap();
    assert!(text.contains("is not the one on the phone's screen"), "the intruder's key was rejected: {text}");
    assert!(text.contains(&format!("fingerprint    {fp}   (confirmed")), "the phone's key was enrolled: {text}");
    assert!(!text.contains(&key(8).x), "no line names the intruder's key as the owner's: {text}");
    let _ = std::fs::remove_file(&qr_file);

    // the enrollment's own next step names the proof
    assert!(text.contains("--to-phone owner-phone") && text.contains("Do not hand root to a phone key without it"), "{text}");

    // 4. the handover goes only to the key the owner saw
    let validator = chain.addr("p256Validator");
    let public_key = format!("{},{}", phone.x, phone.y);
    chain.ok(&["owner", "add-recovery", "--agent", &cfg]);
    let other = fingerprint_of(&key(8));
    let err = chain.fails(&[
        "owner", "set-root", "--agent", &cfg, "--validator", &validator, "--retire", &validator, "--public-key", &public_key,
        "--expect-fingerprint", &other, "--to-phone", "owner-phone",
    ]);
    assert!(err.contains(&format!("has fingerprint {fp}, not the expected {other}")), "{err}");
    let err = chain.fails(&[
        "owner", "set-root", "--agent", &cfg, "--validator", &validator, "--retire", &validator, "--public-key",
        &format!("{},{}", phone.x, "0x".to_string() + &"11".repeat(32)),
        "--to-phone", "owner-phone",
    ]);
    assert!(err.contains("not a point on P-256"), "{err}");

    // 4a. and only once the phone has shown that it holds that key (issue #38). The laptop
    // accepted the enrollment above; whether the phone kept the key is the phone's to show.
    // A phone that lost it — the laptop's confirmation never arrived and an old app deleted the
    // key, or the app was removed since — a phone holding another key for the account, and an
    // answer signed by another key all stop the handover before anything is signed or sent.
    let handover = [
        "owner", "set-root", "--agent", &cfg, "--validator", &validator, "--retire", &validator, "--public-key", &public_key,
        "--expect-fingerprint", &fp, "--to-phone", "owner-phone", "--listen", "127.0.0.1:0", "--phone-qr-file", qr, "--phone-timeout", "60",
    ];
    for (mode, held, why) in [
        ("prove-lost", key(9), "the phone refused: no-key (this phone holds no key for the account)"),
        ("prove", key(8), "the phone refused: other-key"),
        ("prove-forge", key(8), "is not by the key the laptop named"),
    ] {
        let sim = phone_simulator(qr_file.clone(), held, mode);
        let err = chain.fails(&handover);
        assert!(!sim.join().unwrap(), "{mode}: the laptop confirmed an answer that proves nothing");
        assert!(err.contains("did not show that it holds the key") && err.contains(why) && err.contains("nothing sent"), "{mode}: {err}");
        assert!(!err.contains("userOpHash"), "{mode}: no operation was built for signing: {err}");
        let _ = std::fs::remove_file(&qr_file);
    }
    // nothing was sent: the old owner key is still root, and signs. `owner status` names the
    // root key, which is what the owner compares with a phone's screen before a key is deleted
    // there (design §5.4, issue #40)
    let before = chain.counter();
    chain.ok(&["op", "send", "--agent", &cfg, "--root", "--target", &counter, "--data", INCREMENT]);
    assert_eq!(chain.counter(), before + U256::from(1), "root did not move");
    let status = chain.ok(&["owner", "status", "--agent", &cfg]);
    assert!(status.contains(&format!("root key:       fingerprint {}", fingerprint_of(&owner))), "{status}");
    // checksummed, as the deployments file writes the validator
    let validator: Address = chain.addr("p256Validator").parse().unwrap();
    assert!(status.contains(&format!("root validator: {validator} (type 0x01)")), "{status}");
    assert!(validator.to_string() != format!("{validator:#x}"), "a checksummed address has capitals: {validator}");
    assert!(!status.contains(&fp), "the phone's key is not root yet: {status}");

    // 4b. the phone holds the key and shows it: the handover goes through
    let sim = phone_simulator(qr_file.clone(), key(9), "prove");
    let text = chain.ok(&handover);
    assert!(sim.join().unwrap(), "the laptop confirms the proof");
    assert!(text.contains(&format!("fingerprint {fp}")) && text.contains(&format!("phone:          holds the key {fp}")), "{text}");
    let _ = std::fs::remove_file(&qr_file);
    let status = chain.ok(&["owner", "status", "--agent", &cfg]);
    assert!(status.contains(&format!("root key:       fingerprint {fp}")) && status.contains("installed = true"), "{status}");

    // 5. the phone is root: the config points at it; a root operation goes through the session
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&cfg).unwrap()).unwrap();
    v["owner"] = snippet["owner"].clone();
    let phone_cfg = chain.dir.join("phone-owner.json");
    std::fs::write(&phone_cfg, serde_json::to_string_pretty(&v).unwrap()).unwrap();
    let phone_cfg = phone_cfg.to_str().unwrap();
    let shown = chain.ok(&["key", "show", "--phone", "owner-phone", "--agent", phone_cfg]);
    assert!(shown.contains(&format!("fingerprint {fp}")) && shown.contains("attestation none") && shown.contains("revocation  not checked"), "{shown}");
    assert!(shown.contains("boot state  none"), "{shown}");
    // a phone's key is deleted on the phone; the laptop says where, and what to look at first
    let err = chain.fails(&["key", "evict", "--phone", "owner-phone", "--agent", phone_cfg]);
    assert!(err.contains("Delete on that enrollment") && err.contains("owner status") && err.contains("takes the account with it"), "{err}");
    // the health check (§2.4): the same proof, any time, without a transaction
    let check = ["key", "check", "--phone", "owner-phone", "--agent", phone_cfg, "--listen", "127.0.0.1:0", "--phone-qr-file", qr, "--phone-timeout", "60"];
    let sim = phone_simulator(qr_file.clone(), key(9), "prove");
    let text = chain.ok(&check);
    assert!(sim.join().unwrap());
    assert!(text.contains(&format!("OK: phone owner-phone holds its key {fp}")), "{text}");
    let _ = std::fs::remove_file(&qr_file);
    // the same check with no network between the two (#616): the code names an address of the
    // phone's own, the listener is on this computer's loopback address, and a link carries the one
    // to the other. The CLI writes that code itself
    let (named, linked) = ("10.0.0.7", chain.dir.join("phone-qr-linked"));
    let through = |host: &'static str, timeout: &'static str| {
        ["key", "check", "--phone", "owner-phone", "--agent", phone_cfg, "--listen", "127.0.0.1:0", "--phone-host", host, "--phone-qr-file", qr, "--phone-timeout", timeout]
    };
    let link = carried_by_a_link(qr_file.clone(), linked.clone(), named);
    let sim = phone_simulator(linked.clone(), key(9), "prove");
    let text = chain.ok(&through(named, "60"));
    link.join().unwrap();
    assert!(sim.join().unwrap());
    assert!(text.contains(&format!("OK: phone owner-phone holds its key {fp}")), "{text}");
    assert!(text.contains(&format!("the code names {named}; this computer listens on 127.0.0.1:")), "{text}");
    let _ = (std::fs::remove_file(&qr_file), std::fs::remove_file(&linked));
    // a link that is not set: the end says where to look
    let err = chain.fails(&through(named, "2"));
    assert!(err.contains(&format!("the code named {named}, and nothing arrived at 127.0.0.1:")) && err.contains("adb reverse --list"), "{err}");
    let _ = std::fs::remove_file(&qr_file);
    // an address the phone would refuse after the scan is refused before any code: its own loopback
    // address, which the laptop's tests alone use, and one that is not a local network's
    for refused in ["127.0.0.1", "8.8.8.8"] {
        let err = chain.fails(&through(refused, "5"));
        assert!(err.contains(&format!("--phone-host {refused}: the phone takes a session at a private or link-local address alone")), "{err}");
        assert!(!qr_file.exists(), "{refused}: no code was written");
    }
    // the listener a link reaches is on this computer's own loopback or local address, never on a
    // public one, which the code would no longer name: refused before it opens, with no code
    let err = chain.fails(&["key", "check", "--phone", "owner-phone", "--agent", phone_cfg, "--listen", "8.8.8.8:47001", "--phone-host", named, "--phone-qr-file", qr, "--phone-timeout", "5"]);
    assert!(err.contains("--listen 8.8.8.8:47001: with --phone-host the listener is reached through a link") && err.contains("public interface"), "{err}");
    assert!(!qr_file.exists(), "no code was written");
    // and it is named with the address bound, never alone
    let err = chain.fails(&["key", "check", "--phone", "owner-phone", "--agent", phone_cfg, "--phone-host", named, "--phone-timeout", "5"]);
    assert!(err.contains("--listen"), "{err}");
    let sim = phone_simulator(qr_file.clone(), key(9), "prove-lost");
    let err = chain.fails(&check);
    sim.join().unwrap();
    assert!(err.contains("did not show that it holds the key") && err.contains("no-key"), "{err}");
    let _ = std::fs::remove_file(&qr_file);
    let sim = phone_simulator(qr_file.clone(), key(9), "sign");
    let before = chain.counter();
    let text = chain.ok(&[
        "op", "send", "--agent", phone_cfg, "--root", "--target", &counter, "--data", INCREMENT,
        "--listen", "127.0.0.1:0", "--phone-qr-file", qr, "--phone-timeout", "60",
    ]);
    sim.join().unwrap();
    assert!(text.contains("phone:          signed, signature verified"), "{text}");
    assert_eq!(chain.counter(), before + U256::from(1));
    // the old owner key is refused before any signature; the agent still runs
    let refused = chain.fails(&["op", "send", "--agent", &cfg, "--root", "--target", &counter, "--data", INCREMENT]);
    assert!(refused.contains("not the account's root key"), "{refused}");
    chain.ok(&["demo", "--agent", phone_cfg]);
}

/// Issue #38. A host on the path forwards the phone's enrollment answer and
/// replaces the laptop's reply, which needs no secret: the laptop says
/// "enrolled", the phone saw no confirmation. Nothing at the handover used to
/// notice, and root could go to a key the phone had deleted. Now the handover
/// to a phone waits for the phone to show the key: a phone that no longer
/// holds it stops everything before a transaction, and a phone that kept it
/// takes over as if nothing had happened.
#[test]
fn a_replaced_confirmation_does_not_cost_the_account() {
    let chain = chain_or_skip!("phone-lost");
    let (owner, agent, recovery, phone) = (key(1), key(2), key(4), key(9));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    let account = chain.deploy(&chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until)));
    let cfg = chain.config(
        "owner.json",
        &Cfg { recovery: Some(&recovery), account: Some(account.clone()), ..base_cfg(&owner, &agent, &counter, until) },
    );
    let (laptop_qr, phone_qr) = (chain.dir.join("laptop.qr"), chain.dir.join("phone.qr"));
    let qr = phone_qr.to_str().unwrap();
    let fp = fingerprint_of(&phone);

    // the enrollment, with the host on the path
    let attacker = path_attacker(laptop_qr.clone(), Some(phone_qr.clone()));
    let sim = phone_simulator(phone_qr.clone(), key(9), "enroll");
    let text = chain.ok(&[
        "key", "create", "--phone", "owner-phone", "--agent", &cfg, "--allow-no-attestation", "--phone-skip-fingerprint",
        "--listen", "127.0.0.1:0", "--phone-qr-file", laptop_qr.to_str().unwrap(), "--phone-timeout", "60",
    ]);
    attacker.join().unwrap();
    assert!(!sim.join().unwrap(), "the phone must not take the replaced reply for the laptop's confirmation");
    assert!(text.contains("enrolled phone owner key") && text.contains(&fp), "the laptop accepted: {text}");
    let _ = std::fs::remove_file(&phone_qr);

    let validator = chain.addr("p256Validator");
    chain.ok(&["owner", "add-recovery", "--agent", &cfg]);
    let public_key = format!("{},{}", phone.x, phone.y);
    let handover = [
        "owner", "set-root", "--agent", &cfg, "--validator", &validator, "--retire", &validator, "--public-key", &public_key,
        "--expect-fingerprint", &fp, "--to-phone", "owner-phone", "--listen", "127.0.0.1:0", "--phone-qr-file", qr, "--phone-timeout", "60",
    ];

    // a phone that deleted the key on the missing confirmation, as the apps did: the handover stops
    let sim = phone_simulator(phone_qr.clone(), key(9), "prove-lost");
    let err = chain.fails(&handover);
    sim.join().unwrap();
    assert!(err.contains("did not show that it holds the key") && err.contains("no-key") && err.contains("nothing sent"), "{err}");
    let _ = std::fs::remove_file(&phone_qr);
    // and a phone that is simply not there
    let err = chain.fails(&[&handover[..handover.len() - 1], &["2"]].concat());
    assert!(err.contains("did not show that it holds the key") && err.contains("no answer from the phone"), "{err}");
    let _ = std::fs::remove_file(&phone_qr);
    let before = chain.counter();
    chain.ok(&["op", "send", "--agent", &cfg, "--root", "--target", &counter, "--data", INCREMENT]);
    assert_eq!(chain.counter(), before + U256::from(1), "root is still the old owner's");

    // a phone that kept the key, unconfirmed, as the apps do now: it shows the key, and takes over
    let sim = phone_simulator(phone_qr.clone(), key(9), "prove");
    chain.ok(&handover);
    assert!(sim.join().unwrap());
    let _ = std::fs::remove_file(&phone_qr);
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&cfg).unwrap()).unwrap();
    v["owner"] = phone_spec("owner-phone", &phone);
    let phone_cfg = chain.dir.join("phone-owner.json");
    std::fs::write(&phone_cfg, serde_json::to_string_pretty(&v).unwrap()).unwrap();
    let sim = phone_simulator(phone_qr.clone(), key(9), "sign");
    let before = chain.counter();
    chain.ok(&[
        "op", "send", "--agent", phone_cfg.to_str().unwrap(), "--root", "--target", &counter, "--data", INCREMENT,
        "--listen", "127.0.0.1:0", "--phone-qr-file", qr, "--phone-timeout", "60",
    ]);
    sim.join().unwrap();
    assert_eq!(chain.counter(), before + U256::from(1), "the phone's key is root and signs");
}

/// The real thing, with a real phone on the same network (design §9.6): the
/// phone enrolls a new key for a fresh anvil account, the current owner hands
/// root to it (`set-root` with the fingerprint check), the phone signs a root
/// operation, and the agent still runs. Run from `signer/`:
///
///   cargo test -p agent-signer --features insecure-software-keys \
///     --test anvil_cli phone_owner_real_device -- --ignored --nocapture
///
/// On the phone: "4. Enroll" for the first QR; the second asks the phone to
/// show that it holds the new key before root goes to it (`--to-phone`); the
/// third is "3. Scan and sign" (a new agent permission, whose mandate the
/// phone shows), and the fourth the same for a rotation of that permission onto
/// itself, which the phone compares with the mandate it signed in the third.
/// The app needs the test chain's facts: `OWNER_CORE_FEATURES=ffi,test-chains ./build-core.sh`.
/// The enrollment verifies the phone's key attestation against Google's roots;
/// `TPMSIGN_ANDROID_APP_DIGEST=<sha256>` names the certificate your own build
/// of the app is signed with (the CLI prints the digest it saw when it refuses).
/// `TPMSIGN_PHONE_OUT=<dir>` keeps the enrollment (request, answer, attestation
/// DER) after the run; the temp directory is removed otherwise.
///
/// The same run drives the iPhone app in the iOS simulator
/// (`mobile/ios/run-simulator.sh`): `TPMSIGN_PHONE_QR_FILE` hands each QR's
/// text to the app, which has no camera there, and
/// `TPMSIGN_PHONE_NO_ATTESTATION=1` accepts its key, which has no hardware
/// and so no evidence. `TPMSIGN_PHONE_HANDOVER_BACK=1` adds a last session,
/// for either phone: the phone signs the change of the root key itself
/// (§2.2), which its review shows in bold and asks about a second time.
/// `TPMSIGN_PHONE_PATH_ATTACKER=1` puts a host on the path that replaces the
/// laptop's reply to the enrollment answer (issue #38): the laptop says
/// "enrolled", the phone sees no confirmation and says so, and the run goes
/// on only if the phone kept its key and can show it. For a phone with a
/// camera the first QR is then the attacker's, shown here in place of the
/// laptop's.
#[test]
#[ignore = "needs a phone with the owner app on the same network"]
fn phone_owner_real_device() {
    let chain = chain_or_skip!("phone-real");
    let (owner, agent, recovery) = (key(1), key(2), key(4));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    let account = chain.deploy(&chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until)));
    let cfg = chain.config(
        "owner.json",
        &Cfg { recovery: Some(&recovery), account: Some(account.clone()), ..base_cfg(&owner, &agent, &counter, until) },
    );
    let env_file = chain.dir.join(".env");
    let env_file = env_file.to_str().unwrap();
    // inherit stdio so the QR shows on the terminal
    let run = |args: &[&str]| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_agent-signer"));
        cmd.args(args).args(["--phone-timeout", "180"]);
        // The session's address, when the runner names it. The CLI's default is the address of
        // the route to the internet, which is a VPN's when one is up; the phone's core refuses
        // that as not local (and loopback as the phone itself).
        if let Some(listen) = std::env::var_os("TPMSIGN_PHONE_LISTEN") {
            cmd.arg("--listen").arg(listen);
        }
        if args[0] != "key" {
            cmd.args(["--env-file", env_file]);
        }
        cmd
            .env_remove("BASE_SEPOLIA_RPC_URL")
            .env_remove("BUNDLER_URL")
            .env_remove("GAS_WALLET_KEYFILE");
        cmd.status().expect("run agent-signer")
    };

    // 1. enrollment; the evidence survives the run when TPMSIGN_PHONE_OUT names a directory
    let out_dir = std::env::var_os("TPMSIGN_PHONE_OUT").map(PathBuf::from).unwrap_or_else(|| chain.dir.join("enrollment"));
    eprintln!("\naccount {account} on a local anvil. On the phone tap \"4. Enroll this phone for an account\", scan the QR\nbelow, read the notice, confirm. The phone and this terminal then show the same fingerprint.\n");
    // a test run does not type: the answer is authenticated by the QR's secret (the default asks).
    // The attestation names the certificate the app was signed with; a development build is the
    // developer's own, so its digest comes from the environment (docs/MOBILE_DEV_MODE.md §2.2)
    let digest = std::env::var("TPMSIGN_ANDROID_APP_DIGEST").ok();
    let mut args = vec!["key", "create", "--phone", "owner-phone", "--agent", &cfg, "--phone-skip-fingerprint", "--out", out_dir.to_str().unwrap()];
    if let Some(d) = &digest {
        args.extend(["--android-app-digest", d.as_str()]);
    }
    if std::env::var_os("TPMSIGN_PHONE_NO_ATTESTATION").is_some() {
        args.push("--allow-no-attestation");
    }
    // On request, a host on the path replaces the laptop's reply (issue #38). The CLI writes its
    // QR for the attacker, who hands the phone its own: into the QR file, or onto this terminal
    // for a phone with a camera, where the laptop's own QR must then stay out of sight.
    let laptop_qr = chain.dir.join("laptop.qr");
    if std::env::var_os("TPMSIGN_PHONE_PATH_ATTACKER").is_some() {
        let phone_qr = std::env::var_os("TPMSIGN_PHONE_QR_FILE").map(PathBuf::from);
        args.extend(["--phone-qr-file", laptop_qr.to_str().unwrap(), "--phone-timeout", "180"]);
        let attacker = path_attacker(laptop_qr.clone(), phone_qr);
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_agent-signer"));
        cmd.args(&args);
        // as in `run`: the session's address, when the runner names it
        if let Some(listen) = std::env::var_os("TPMSIGN_PHONE_LISTEN") {
            cmd.arg("--listen").arg(listen);
        }
        let out = cmd.output().expect("run agent-signer");
        attacker.join().unwrap();
        // the laptop's words, without the QR it showed to nobody
        let said = String::from_utf8_lossy(&out.stderr);
        eprintln!("{}", said.lines().filter(|l| !l.contains('█') && !l.contains('▀') && !l.contains('▄')).collect::<Vec<_>>().join("\n"));
        print!("{}", String::from_utf8_lossy(&out.stdout));
        assert!(out.status.success(), "the enrollment failed");
        eprintln!("\nA host on the path replaced the laptop's reply: the laptop says \"enrolled\" above, the phone saw no confirmation\nand says so. It must have kept the key all the same.");
    } else {
        let status = run(&args);
        assert!(status.success(), "the enrollment failed");
    }
    let resp: Value = serde_json::from_str(&std::fs::read_to_string(out_dir.join("enroll-response.json")).unwrap()).unwrap();
    let phone = Key {
        scalar: String::new(),
        x: resp["publicKey"]["x"].as_str().unwrap().to_string(),
        y: resp["publicKey"]["y"].as_str().unwrap().to_string(),
    };
    let fp = fingerprint_of(&phone);

    // 2. the handover, signed by the current (software) owner, to the key the phone showed
    let validator = chain.addr("p256Validator");
    chain.ok(&["owner", "add-recovery", "--agent", &cfg]);
    eprintln!("\nBefore root goes to the phone's key, the phone shows that it holds it: scan the QR below and confirm on the phone.\n");
    let status = run(&[
        "owner", "set-root", "--agent", &cfg, "--validator", &validator, "--retire", &validator,
        "--public-key", &format!("{},{}", phone.x, phone.y), "--expect-fingerprint", &fp, "--to-phone", "owner-phone",
    ]);
    assert!(status.success(), "the handover failed");
    eprintln!("\nroot handed to the phone key {fp}.");

    // 3. a root operation signed on the phone
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&cfg).unwrap()).unwrap();
    v["owner"] = phone_spec("owner-phone", &phone);
    let phone_cfg = chain.dir.join("phone-owner.json");
    std::fs::write(&phone_cfg, serde_json::to_string_pretty(&v).unwrap()).unwrap();
    let phone_cfg = phone_cfg.to_str().unwrap();
    // P2: the phone decodes what it signs, and its build names the project's contracts
    // (design §6.7; the app must be built with OWNER_CORE_FEATURES=ffi,test-chains to know the
    // anvil chain). The operation is a new agent permission: the phone shows the whole mandate.
    let agent2 = key(3);
    let cfg2 = chain.config(
        "owner-perm2.json",
        &Cfg {
            agent: &agent2,
            permission: "0x74657332",
            recovery: Some(&recovery),
            account: Some(account.clone()),
            ..base_cfg(&owner, &agent, &counter, until)
        },
    );
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&cfg2).unwrap()).unwrap();
    v["owner"] = phone_spec("owner-phone", &phone);
    std::fs::write(&cfg2, serde_json::to_string_pretty(&v).unwrap()).unwrap();
    eprintln!(
        "On the phone tap \"3. Scan the laptop's QR and sign\", scan the QR below. The review shows \"Install agent\npermission 0x74657332\" with its mandate: AgentPolicy and P256Signer named by the app, the demo counter's\nincrement allowed, the agent key {}. Scroll to the end, Sign, then your fingerprint.\n",
        fingerprint_of(&agent2)
    );
    let status = run(&["permission", "add", "--agent", &cfg2]);
    assert!(status.success(), "the phone-signed permission install failed");
    eprintln!("\nthe permission the phone installed is on-chain; the agent runs under it:");
    let before = chain.counter();
    chain.ok(&["demo", "--agent", &cfg2]);
    assert_eq!(chain.counter(), before + U256::from(1), "the agent acts under the mandate the phone signed");
    chain.ok(&["demo", "--agent", phone_cfg]);

    // #514, item 2: the same mandate once more. The phone kept its record of the one it signed
    // above: the review compares the two, finds nothing that loosens, and Sign asks once
    eprintln!(
        "\nNow a rotation of that permission onto itself: scan the QR below. \"Against the mandate it replaces\" says that\nnothing loosens, compared with what this phone signed before, and Sign does not ask a second time.\n"
    );
    let status = run(&["permission", "rotate", "--agent", &cfg2, "--old-id", "0x74657332"]);
    assert!(status.success(), "the phone-signed rotation failed");

    // 4. on request: the phone hands root on, here back to the software key
    if std::env::var_os("TPMSIGN_PHONE_HANDOVER_BACK").is_some() {
        let back = fingerprint_of(&owner);
        eprintln!("\nNow the phone signs a change of the root key, to {back}: scan the QR below. The review shows the new\nkey's fingerprint in bold, and Sign asks a second time.\n");
        let status = run(&[
            "owner", "set-root", "--agent", phone_cfg, "--validator", &validator, "--retire", &validator,
            "--public-key", &format!("{},{}", owner.x, owner.y), "--expect-fingerprint", &back, "--not-a-phone", "--new-key",
            &spec(&owner),
        ]);
        assert!(status.success(), "the phone-signed handover failed");
        let before = chain.counter();
        chain.ok(&["op", "send", "--agent", &cfg, "--root", "--target", &counter, "--data", INCREMENT]);
        assert_eq!(chain.counter(), before + U256::from(1), "root is the software key's again");
    }
    eprintln!("done. The enrollment (request, answer, attestation DER) is in {}", out_dir.display());
}

// ---------------------------------------------------------------- x402

/// A minimal x402 server: 402 with PAYMENT-REQUIRED; with PAYMENT-SIGNATURE it
/// settles through USDC's transferWithAuthorization (as a facilitator would)
/// when `settle` is on, otherwise refuses. It allows `max_timeout` seconds.
fn x402_server(chain_url: String, usdc: String, amount: u64, settle: Arc<AtomicBool>, max_timeout: u64) -> String {
    x402_server_with(chain_url, usdc, amount, settle, max_timeout, Vec::new(), true, true)
}

/// [`x402_server`] that lists the offers `before` ahead of its own, and its
/// own (`exact`, USDC's EIP-3009 domain) only when `standard`.
/// With `report` off it settles and says nothing of it: no `PAYMENT-RESPONSE`.
fn x402_server_with(
    chain_url: String,
    usdc: String,
    amount: u64,
    settle: Arc<AtomicBool>,
    max_timeout: u64,
    before: Vec<Value>,
    standard: bool,
    report: bool,
) -> String {
    let own = json!({"scheme": "exact", "network": "eip155:31337", "amount": amount.to_string(), "asset": usdc,
                     "payTo": PAYEE, "maxTimeoutSeconds": max_timeout, "extra": {"name": "USDC", "version": "2"}});
    let accepts = move |_: &Asked| -> Vec<Value> { before.iter().cloned().chain(standard.then(|| own.clone())).collect() };
    x402_seller(chain_url, usdc, settle, report, accepts).0
}

/// One request the stand-in seller took: its method, its body, whether it
/// carried a payment, and the `extensions` of that payment, where it had any.
#[derive(Clone, Debug, PartialEq)]
struct Asked {
    method: String,
    body: String,
    paying: bool,
    extensions: Option<Value>,
}

/// The stand-in seller of [`x402_server`], its options given by `accepts`
/// from each request as it came (#488): a seller whose list changes between
/// the first answer and the paid one, or that echoes the body into an
/// option. Its URL, and the requests it took.
fn x402_seller(
    chain_url: String,
    usdc: String,
    settle: Arc<AtomicBool>,
    report: bool,
    accepts: impl Fn(&Asked) -> Vec<Value> + Send + 'static,
) -> (String, Arc<std::sync::Mutex<Vec<Asked>>>) {
    x402_seller_announcing(chain_url, usdc, settle, report, None, accepts)
}

/// [`x402_seller`] whose offer carries `extensions`, where given. One that
/// requires x402's `payment-identifier` (`info.required` the boolean `true`)
/// answers `400 Bad Request` to a payment without an id of the extension's
/// form, as the extension has a server do (#667), and settles nothing.
fn x402_seller_announcing(
    chain_url: String,
    usdc: String,
    settle: Arc<AtomicBool>,
    report: bool,
    extensions: Option<Value>,
    accepts: impl Fn(&Asked) -> Vec<Value> + Send + 'static,
) -> (String, Arc<std::sync::Mutex<Vec<Asked>>>) {
    x402_seller_signing(chain_url, usdc, settle, report, |_| extensions, |_, _, _| None, accepts)
}

/// [`x402_seller_announcing`] whose `extensions` the seller makes once its URL
/// is known (`announce`), and whose settlement response carries the
/// `extensions` that `settled` makes from that URL, the payment as it came and
/// the settlement's transaction: a seller that signs its offers and a
/// receipt, as x402's `offer-receipt` has it (#665).
fn x402_seller_signing(
    chain_url: String,
    usdc: String,
    settle: Arc<AtomicBool>,
    report: bool,
    announce: impl FnOnce(&str) -> Option<Value>,
    settled: impl Fn(&str, &Value, &str) -> Option<Value> + Send + 'static,
    accepts: impl Fn(&Asked) -> Vec<Value> + Send + 'static,
) -> (String, Arc<std::sync::Mutex<Vec<Asked>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/quote", listener.local_addr().unwrap());
    let resource = url.clone();
    let extensions = announce(&url);
    let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
    let log = seen.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let (mut payment, mut method, mut len) = (None, String::new(), 0usize);
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                    break;
                }
                if method.is_empty() {
                    method = line.split_whitespace().next().unwrap_or_default().to_string();
                }
                if let Some((name, value)) = line.split_once(':') {
                    if name.trim().eq_ignore_ascii_case("payment-signature") {
                        payment = Some(value.trim().to_string());
                    }
                    if name.trim().eq_ignore_ascii_case("content-length") {
                        len = value.trim().parse().unwrap_or(0);
                    }
                }
            }
            // the HTTP client may open a spare connection and close it unused: not a request
            if method.is_empty() {
                continue;
            }
            let mut body = vec![0u8; len];
            reader.read_exact(&mut body).unwrap();
            let payment: Option<Value> = payment.map(|p| serde_json::from_slice(&B64.decode(p).unwrap()).unwrap());
            let echoed = payment.as_ref().and_then(|v| v.get("extensions").cloned());
            let asked = Asked { method, body: String::from_utf8_lossy(&body).into_owned(), paying: payment.is_some(), extensions: echoed };
            let mut required = json!({"x402Version": 2, "resource": {"url": resource}, "accepts": accepts(&asked)});
            if let Some(e) = &extensions {
                required["extensions"] = e.clone();
            }
            log.lock().unwrap().push(asked);
            let requires_id = extensions.as_ref().and_then(|e| e.pointer("/payment-identifier/info/required")) == Some(&Value::Bool(true));
            if payment.is_some() && requires_id && sent_payment_id(payment.as_ref()).is_none() {
                write!(stream, "HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
                continue;
            }
            let refuse = |s: &mut TcpStream| {
                let h = B64.encode(required.to_string());
                write!(s, "HTTP/1.1 402 Payment Required\r\nPAYMENT-REQUIRED: {h}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
            };
            match payment {
                Some(v) if settle.load(Ordering::SeqCst) => {
                    let a = &v["payload"]["authorization"];
                    let n = |k: &str| U256::from_str_radix(a[k].as_str().unwrap(), 10).unwrap();
                    let data = transferWithAuthorizationCall {
                        from: a["from"].as_str().unwrap().parse().unwrap(),
                        to: a["to"].as_str().unwrap().parse().unwrap(),
                        value: n("value"),
                        validAfter: n("validAfter"),
                        validBefore: n("validBefore"),
                        nonce: a["nonce"].as_str().unwrap().parse().unwrap(),
                        signature: v["payload"]["signature"].as_str().unwrap().parse().unwrap(),
                    }
                    .abi_encode();
                    let tx = json!({"from": FACILITATOR, "to": usdc, "data": Bytes::from(data).to_string(), "gas": "0x989680"});
                    let body = json!({"jsonrpc": "2.0", "id": 1, "method": "eth_sendTransaction", "params": [tx]}).to_string();
                    let sent: Value = serde_json::from_str(&http_post(&chain_url, &body)).unwrap();
                    // a reverted settlement still returns a hash: check the receipt
                    let ok = sent.get("result").is_some_and(|hash| {
                        let q = json!({"jsonrpc": "2.0", "id": 2, "method": "eth_getTransactionReceipt", "params": [hash]}).to_string();
                        for _ in 0..200 {
                            let r: Value = serde_json::from_str(&http_post(&chain_url, &q)).unwrap();
                            if !r["result"].is_null() {
                                return r["result"]["status"] == "0x1";
                            }
                            std::thread::sleep(Duration::from_millis(50));
                        }
                        false
                    });
                    if ok {
                        let mut response = json!({"success": true, "transaction": sent["result"]});
                        if let Some(e) = settled(&resource, &v, sent["result"].as_str().unwrap()) {
                            response["extensions"] = e;
                        }
                        let settled = B64.encode(response.to_string());
                        let content = "paid content";
                        let header = if report { format!("PAYMENT-RESPONSE: {settled}\r\n") } else { String::new() };
                        write!(stream, "HTTP/1.1 200 OK\r\n{header}Content-Length: {}\r\nConnection: close\r\n\r\n{content}", content.len()).unwrap();
                    } else {
                        refuse(&mut stream);
                    }
                }
                _ => refuse(&mut stream),
            }
        }
    });
    (url, seen)
}

/// The id a payment (or the `extensions` of one, under `extensions`) carries
/// for x402's `payment-identifier`, where it has the extension's form: a
/// string of 16 to 128 letters, digits, hyphens and underscores.
fn sent_payment_id(payment: Option<&Value>) -> Option<String> {
    let id = payment?.pointer("/extensions/payment-identifier/info/id")?.as_str()?;
    let formed = (16..=128).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    formed.then(|| id.to_string())
}

/// x402's `offer-receipt` types as the extension gives them, hashed in
/// [`seller_signs`] by alloy's EIP-712: another implementation than the
/// CLI's own, so that the two are held to each other (#665).
mod offer_receipt_types {
    alloy::sol! {
        struct Offer { uint256 version; string resourceUrl; string scheme; string network; string asset; string payTo; string amount; uint256 validUntil; }
        struct Receipt { uint256 version; string network; string resourceUrl; string payer; uint256 issuedAt; string transaction; }
    }
}

/// A stand-in seller's secp256k1 key: the scalar `n`, a test key that holds nothing.
fn seller_key(n: u8) -> alloy::signers::local::PrivateKeySigner {
    alloy::signers::local::PrivateKeySigner::from_bytes(&B256::with_last_byte(n)).unwrap()
}

/// `payload` signed by [`seller_key`] `key` as x402's `offer-receipt` has an
/// offer (a payload with a `scheme`) or a receipt signed in its `eip712`
/// format: under the extension's own domain, chain id 1, no contract.
fn seller_signs(key: u8, payload: &Value) -> Value {
    use alloy::signers::SignerSync;
    use alloy::sol_types::{eip712_domain, SolStruct};
    let s = |k: &str| payload[k].as_str().unwrap().to_string();
    let n = |k: &str| U256::from(payload[k].as_u64().unwrap());
    let digest = if payload.get("scheme").is_some() {
        let offer = offer_receipt_types::Offer {
            version: n("version"),
            resourceUrl: s("resourceUrl"),
            scheme: s("scheme"),
            network: s("network"),
            asset: s("asset"),
            payTo: s("payTo"),
            amount: s("amount"),
            validUntil: n("validUntil"),
        };
        offer.eip712_signing_hash(&eip712_domain! { name: "x402 offer", version: "1", chain_id: 1, })
    } else {
        let receipt = offer_receipt_types::Receipt {
            version: n("version"),
            network: s("network"),
            resourceUrl: s("resourceUrl"),
            payer: s("payer"),
            issuedAt: n("issuedAt"),
            transaction: s("transaction"),
        };
        receipt.eip712_signing_hash(&eip712_domain! { name: "x402 receipt", version: "1", chain_id: 1, })
    };
    let signature = seller_key(key).sign_hash_sync(&digest).unwrap();
    json!({"format": "eip712", "payload": payload, "signature": format!("0x{}", hex::encode(signature.as_bytes()))})
}

/// The payload of a signed offer of `option` at `url` that ends at `until`.
fn offer_payload(url: &str, option: &Value, until: u64) -> Value {
    json!({"version": 1, "resourceUrl": url, "scheme": option["scheme"], "network": option["network"], "asset": option["asset"],
           "payTo": option["payTo"], "amount": option["amount"], "validUntil": until})
}

/// The payload of a receipt of `payment`, settled in `tx`, for `url`, issued now.
fn receipt_payload(url: &str, payment: &Value, tx: &str) -> Value {
    json!({"version": 1, "network": "eip155:31337", "resourceUrl": url, "payer": payment["payload"]["authorization"]["from"],
           "issuedAt": wall_clock(), "transaction": tx})
}

/// This machine's time, in seconds: what a seller's `validUntil` and `issuedAt` go by.
fn wall_clock() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs()
}

/// An x402 server that asks `amount` for `payee` and hangs up on the paid
/// request without an answer: a payment registered and signed whose request
/// fails.
fn x402_server_hanging_up(usdc: String, payee: String, amount: u64) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/quote", listener.local_addr().unwrap());
    let resource = url.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut paying = false;
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                    break;
                }
                paying |= line.split_once(':').is_some_and(|(name, _)| name.trim().eq_ignore_ascii_case("payment-signature"));
            }
            if paying {
                continue;
            }
            let required = json!({"x402Version": 2, "resource": {"url": resource}, "accepts": [
                {"scheme": "exact", "network": "eip155:31337", "amount": amount.to_string(), "asset": usdc,
                 "payTo": payee, "maxTimeoutSeconds": 120, "extra": {"name": "USDC", "version": "2"}}]});
            let head = format!("HTTP/1.1 402 Payment Required\r\nPAYMENT-REQUIRED: {}\r\n", B64.encode(required.to_string()));
            let _ = write!(stream, "{head}Content-Length: 0\r\nConnection: close\r\n\r\n");
        }
    });
    url
}

/// An x402 server that settles nothing: it asks for `amount`, and answers the
/// paid request with 402 and, when `header` holds one, that `PAYMENT-RESPONSE`
/// header as it is, or, when `moved` names a URL, with a 302 to it. It allows
/// two minutes: the test reclaims before any of its payments expires, and an
/// authorization follows the option's time.
fn x402_server_not_settling(usdc: String, amount: u64, header: Arc<std::sync::Mutex<Option<String>>>, moved: Option<String>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/quote", listener.local_addr().unwrap());
    let resource = url.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut paying = false;
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                    break;
                }
                paying |= line.split_once(':').is_some_and(|(name, _)| name.trim().eq_ignore_ascii_case("payment-signature"));
            }
            let required = json!({"x402Version": 2, "resource": {"url": resource}, "accepts": [
                {"scheme": "exact", "network": "eip155:31337", "amount": amount.to_string(), "asset": usdc,
                 "payTo": PAYEE, "maxTimeoutSeconds": 120, "extra": {"name": "USDC", "version": "2"}}]});
            let mut head = format!("HTTP/1.1 402 Payment Required\r\nPAYMENT-REQUIRED: {}\r\n", B64.encode(required.to_string()));
            if let (true, Some(to)) = (paying, &moved) {
                head = format!("HTTP/1.1 302 Found\r\nLocation: {to}\r\n");
            }
            if let (true, Some(h)) = (paying, header.lock().unwrap().as_ref()) {
                head.push_str(&format!("PAYMENT-RESPONSE: {h}\r\n"));
            }
            write!(stream, "{head}Content-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
        }
    });
    url
}

/// #417: a payment registered stays booked, and the tool says so, whatever
/// the server puts in `PAYMENT-RESPONSE` short of a successful settlement.
/// Before the fix the warning was shown only when the header was absent, so a
/// server reporting a failed settlement, as an honest one does, silenced it.
#[test]
fn an_x402_payment_the_server_does_not_report_settled_is_said_to_be_booked() {
    let chain = chain_or_skip!("x402-booked");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let policy = chain.addr("agentPolicy");
    let until = far_future(&chain);
    let deployed = chain.send_from(FACILITATOR, None, hex::decode(chain.code["mockUsdcInitCode"].as_str().unwrap().trim_start_matches("0x")).unwrap());
    let usdc = deployed["contractAddress"].as_str().unwrap().to_string();
    let cfg_for = |name: &str, account: Option<String>| {
        chain.config(
            name,
            &Cfg {
                allow: vec![(counter.clone(), INCREMENT), (policy.clone(), X402_AUTHORIZE), (policy.clone(), X402_RECLAIM)],
                account,
                tokens: json!([{"token": usdc, "maxPerOp": "1000000", "budget": "2000000", "x402": true, "payees": [PAYEE]}]),
                ..base_cfg(&owner, &agent, &counter, until)
            },
        )
    };
    let account = chain.deploy(&cfg_for("agent.json", None));
    let cfg = cfg_for("pinned.json", Some(account.clone()));
    chain.send_from(FACILITATOR, Some(&usdc), mintCall { to: account.parse().unwrap(), amount: U256::from(10_000_000u64) }.abi_encode());
    let payee_balance =
        || U256::from_be_slice(&chain.call(&usdc, balanceOfCall { account: PAYEE.parse::<Address>().unwrap() }.abi_encode()));
    let spent = |n: u64| chain.ok(&["permission", "show", "--agent", &cfg]).contains(&format!("(spent {n})"));

    let header = Arc::new(std::sync::Mutex::new(None::<String>));
    let url = x402_server_not_settling(usdc.clone(), 100_000, header.clone(), None);
    let usdc_lc = usdc.to_lowercase();
    let b64 = |v: Value| B64.encode(v.to_string());

    // the CLI: each answer that is not a successful settlement leaves the line
    let not_settled = [
        ("a failed settlement", b64(json!({"success": false, "errorReason": "insufficient_funds", "transaction": "", "network": "eip155:31337"}))),
        // #435: a refusal that names the signature, of a payment the account itself vouched for
        ("a signature refused", b64(json!({"success": false, "errorReason": "invalid_exact_evm_signature", "transaction": "", "network": "eip155:31337"}))),
        // x402-foundation/x402#4702: the facilitator's own wallet short of gas, and the payer's balance, which is another thing
        ("the facilitator short of gas", b64(json!({"success": false, "errorReason": "invalid_exact_evm_facilitator_insufficient_balance", "transaction": "", "network": "eip155:31337"}))),
        ("the payer short", b64(json!({"success": false, "errorReason": "invalid_exact_evm_insufficient_balance", "transaction": "", "network": "eip155:31337"}))),
        ("an empty object", b64(json!({}))),
        ("success that is not the boolean", b64(json!({"success": "true"}))),
        ("JSON that is no object", b64(json!(["success", true]))),
    ];
    let mut booked = 0u64;
    for (what, h) in &not_settled {
        *header.lock().unwrap() = Some(h.clone());
        let out = chain.fails(&["x402", "fetch", "--agent", &cfg, &url]);
        booked += 100_000;
        assert!(out.contains("settlement:     "), "{what}: the server's header is still shown\n{out}");
        assert!(
            out.to_lowercase().contains(&format!(
                "booked:         the server reported no successful settlement: 100000 of {usdc_lc} stay booked against the mandate"
            )),
            "{what}\n{out}"
        );
        assert!(out.contains("`x402 reclaim` returns them to the budget once the chain's time passes "), "{what}\n{out}");
        // #435: only the refusal that names the signature is said to be likely the settlement's
        assert_eq!(out.contains("note:           the server refused the signature"), *what == "a signature refused", "{what}\n{out}");
        assert_eq!(
            out.contains("note:           the facilitator reported that its own wallet cannot pay the settlement's gas"),
            *what == "the facilitator short of gas",
            "{what}\n{out}"
        );
        // the control: it is booked on chain, and nothing was transferred
        assert!(spent(booked), "{what}: {booked} booked");
        assert_eq!(payee_balance(), U256::ZERO, "{what}");
    }
    // no header at all: the earlier wording, as before
    *header.lock().unwrap() = None;
    let out = chain.fails(&["x402", "fetch", "--agent", &cfg, &url]);
    booked += 100_000;
    assert!(out.to_lowercase().contains(&format!("booked:         the server reported no settlement: 100000 of {usdc_lc} stay booked")), "{out}");
    assert!(spent(booked));
    // a header that does not decode: an error, and it says what is registered and what returns it
    *header.lock().unwrap() = Some("not base64 !".into());
    let out = chain.fails(&["x402", "fetch", "--agent", &cfg, &url]);
    booked += 100_000;
    assert!(out.contains("PAYMENT-RESPONSE: not base64"), "{out}");
    assert!(out.contains("with the payment registered in tx 0x") && out.contains("x402 reclaim returns it to the budget after "), "{out}");
    assert!(spent(booked));
    // a settlement the server reports as successful and did not make (#405): the token is asked, it
    // does not show the authorization as used, and the line is there with that reason
    *header.lock().unwrap() = Some(b64(json!({"success": true, "transaction": "0x00"})));
    let out = chain.fails(&["x402", "fetch", "--agent", &cfg, &url]);
    booked += 100_000;
    assert!(
        out.to_lowercase().contains(&format!(
            "booked:         the server reported a successful settlement, and the token does not show the authorization as used yet: \
             100000 of {usdc_lc} stay booked against the mandate"
        )),
        "{out}"
    );
    // and what not to do about it: the settlement may still arrive
    assert!(out.contains("do not pay for this a second time"), "{out}");
    assert!(spent(booked));
    assert_eq!(payee_balance(), U256::ZERO);

    // An external conformance check of the x402 client (C7): the paid request follows no redirect. A
    // seller answers the payment with a 302 to another origin, a stand-in that logs every request: it
    // gets none, the answer is shown with its Location, the payment is booked, and the command fails
    let (elsewhere, reached) = x402_seller(chain.url.clone(), usdc.clone(), Arc::new(AtomicBool::new(false)), true, |_: &Asked| Vec::new());
    let moving = x402_server_not_settling(usdc.clone(), 100_000, Arc::new(std::sync::Mutex::new(None)), Some(elsewhere.clone()));
    let out = chain.fails(&["x402", "fetch", "--agent", &cfg, &moving]);
    booked += 100_000;
    assert!(
        out.contains("status:         302")
            && out.contains(&format!("redirected:     302 to {elsewhere}, not followed: the payment was sent to {moving} alone")),
        "{out}"
    );
    assert!(out.to_lowercase().contains(&format!("booked:         the server reported no settlement: 100000 of {usdc_lc} stay booked")), "{out}");
    assert!(reached.lock().unwrap().is_empty(), "the other origin was sent {:?}\n{out}", reached.lock().unwrap());
    assert!(spent(booked));
    // the first request follows a redirect, and the payment goes where the price was asked, not
    // back to the URL named, which has the first request alone
    *header.lock().unwrap() = None;
    let hits = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let (counted, seller) = (hits.clone(), url.clone());
    let front = http_stub(move |_| {
        counted.fetch_add(1, Ordering::SeqCst);
        Some(format!("HTTP/1.1 302 Found\r\nLocation: {seller}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"))
    });
    let out = chain.fails(&["x402", "fetch", "--agent", &cfg, &front]);
    booked += 100_000;
    assert!(out.contains(&format!("the price was asked at {url}, where {front} redirected")) && out.contains("status:         402"), "{out}");
    assert_eq!(hits.load(Ordering::SeqCst), 1, "{out}");
    assert!(spent(booked));

    // the MCP tool: the same rule, in its own field
    let max_payment = format!("{usdc}:300000");
    let mut mcp = Mcp::start(&chain, &cfg, None, &["--max-payment", &max_payment, "--allow-private-urls"]);
    mcp.init();
    *header.lock().unwrap() = Some(not_settled[0].1.clone());
    let (text, error) = mcp.call("pay_x402", json!({"url": url, "max_amount": "100000"}));
    booked += 100_000;
    let failed: Value = serde_json::from_str(&text).unwrap();
    assert!(error && failed["fromServer"]["status"] == 402 && failed["fromServer"]["settlement"]["success"] == false, "{text}");
    assert!(
        failed["booked"].as_str().is_some_and(|b| b.starts_with("the server reported no successful settlement: the amount stays booked against the mandate")
            && b.contains("x402_reclaim") && !b.contains("a second time")),
        "{text}"
    );
    assert!(spent(booked));
    *header.lock().unwrap() = Some(b64(json!({"success": true, "transaction": "0x00"})));
    let (text, _) = mcp.call("pay_x402", json!({"url": url, "max_amount": "100000"}));
    booked += 100_000;
    let claimed: Value = serde_json::from_str(&text).unwrap();
    assert!(claimed["fromServer"]["settlement"]["success"] == true && claimed["usedAtToken"] == false, "{text}");
    assert!(
        claimed["booked"].as_str().is_some_and(|b| b.starts_with(
            "the server reported a successful settlement, and the token does not show the authorization as used yet: the amount stays booked"
        ) && b.contains("Do not pay for this a second time")),
        "{text}"
    );
    assert!(failed["usedAtToken"] == false, "{text}");
    // the paid request's redirect: not followed here either, and the tool's error
    let (text, error) = mcp.call("pay_x402", json!({"url": moving, "max_amount": "100000"}));
    booked += 100_000;
    let moved: Value = serde_json::from_str(&text).unwrap();
    assert!(error && moved["fromServer"]["status"] == 302 && moved["booked"].is_string(), "{text}");
    assert!(reached.lock().unwrap().is_empty(), "{text}");
    assert_eq!(payee_balance(), U256::ZERO);

    // every one of them is a live registration: a reclaim finds each and returns none before the expiry,
    // and all of them after it, the ones the server reported as settled among them, since the token never saw them
    let early = chain.ok(&["x402", "reclaim", "--agent", &cfg, "--from-block", "0"]);
    assert!(early.contains("reclaimed 0 expired"), "{early}");
    assert_eq!(early.lines().filter(|l| l.starts_with("not expired:")).count() as u64, booked / 100_000, "{early}");
    chain.advance(300);
    let late = chain.ok(&["x402", "reclaim", "--agent", &cfg, "--from-block", "0"]);
    assert!(late.contains(&format!("reclaimed {} expired", booked / 100_000)), "{late}");
    assert!(spent(0));

    // The other disagreement (#405): a server that settles and reports nothing. The token shows the
    // authorization as used, so nothing is said to be booked, and the tool says it is not to be paid again.
    // (An hour of validity: the chain's clock is 300 s ahead of this machine's by now.)
    let quiet = x402_server_with(chain.url.clone(), usdc.clone(), 100_000, Arc::new(AtomicBool::new(true)), 3600, Vec::new(), true, false);
    let out = chain.ok(&["x402", "fetch", "--agent", &cfg, &quiet]);
    assert!(out.contains("paid content") && !out.contains("booked:") && !out.contains("settlement:     "), "{out}");
    assert!(
        out.contains("settled:        the token shows the authorization as used, though the server reported no successful settlement"),
        "{out}"
    );
    assert_eq!(payee_balance(), U256::from(100_000u64));
    let (text, error) = mcp.call("pay_x402", json!({"url": quiet, "max_amount": "100000"}));
    let quietly: Value = serde_json::from_str(&text).unwrap();
    assert!(!error && quietly["usedAtToken"] == true && quietly["booked"].is_null() && quietly["fromServer"]["settlement"].is_null(), "{text}");
    assert!(quietly["settled"].as_str().is_some_and(|w| w.contains("not to be paid again")), "{text}");
    assert_eq!(payee_balance(), U256::from(200_000u64));
    assert!(spent(200_000));
}

/// x402: a paid request settles from the account's USDC; an unsettled
/// registration expires and its budget is reclaimed.
#[test]
fn x402_pay_and_reclaim() {
    let chain = chain_or_skip!("x402");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let policy = chain.addr("agentPolicy");
    let until = far_future(&chain);

    // a USDC with the EIP-3009 + ERC-1271 path (the Solidity tests' MockUSDC)
    let deployed = chain.send_from(FACILITATOR, None, hex::decode(chain.code["mockUsdcInitCode"].as_str().unwrap().trim_start_matches("0x")).unwrap());
    let usdc = deployed["contractAddress"].as_str().unwrap().to_string();

    let cfg_for = |name: &str, account: Option<String>| {
        chain.config(
            name,
            &Cfg {
                allow: vec![(counter.clone(), INCREMENT), (policy.clone(), X402_AUTHORIZE), (policy.clone(), X402_RECLAIM)],
                account,
                tokens: json!([{"token": usdc, "maxPerOp": "1000000", "budget": "2000000", "x402": true, "payees": [PAYEE]}]),
                ..base_cfg(&owner, &agent, &counter, until)
            },
        )
    };
    let account = chain.deploy(&cfg_for("agent.json", None));
    let cfg = cfg_for("pinned.json", Some(account.clone()));
    chain.send_from(FACILITATOR, Some(&usdc), mintCall { to: account.parse().unwrap(), amount: U256::from(10_000_000u64) }.abi_encode());
    let payee_balance =
        || U256::from_be_slice(&chain.call(&usdc, balanceOfCall { account: PAYEE.parse::<Address>().unwrap() }.abi_encode()));

    // #405: `permission show` says which number is which and in what unit, and whether x402 is on
    // for a token, on chain and in the config; with --check a difference is a failure
    let shown = chain.ok(&["permission", "show", "--agent", &cfg, "--check"]);
    assert!(
        shown.contains("chain 1000000 per operation, 2000000 budget (spent 0), x402 on / config 1000000 per operation, 2000000 budget, x402 on"),
        "{shown}"
    );
    assert!(shown.contains(" wei / config ") && shown.contains("a token's amounts are in its smallest units"), "{shown}");
    assert!(!shown.contains("DIFF") && !shown.contains("check:"), "{shown}");
    // the same mandate read against a config that leaves x402 off for the token: the line differs
    let x402_off = chain.config(
        "x402-off.json",
        &Cfg {
            allow: vec![(counter.clone(), INCREMENT)],
            account: Some(account.clone()),
            tokens: json!([{"token": usdc, "maxPerOp": "1000000", "budget": "2000000", "payees": [PAYEE]}]),
            ..base_cfg(&owner, &agent, &counter, until)
        },
    );
    let differs = chain.ok(&["permission", "show", "--agent", &x402_off]);
    assert!(
        differs.lines().any(|l| l.starts_with("DIFF token") && l.contains(", x402 on / config ") && l.ends_with(", x402 off")),
        "{differs}"
    );
    let failed = chain.fails(&["permission", "show", "--agent", &x402_off, "--check"]);
    assert!(failed.contains("DIFF token") && failed.contains("check:          1 line(s) where the chain is not as the config says"), "{failed}");
    // and a permission the account does not have
    let absent = chain.config(
        "absent.json",
        &Cfg { permission: "0x6e6f6e65", account: Some(account.clone()), ..base_cfg(&owner, &agent, &counter, until) },
    );
    assert!(chain.ok(&["permission", "show", "--agent", &absent]).contains("NOT INSTALLED"));
    let failed = chain.fails(&["permission", "show", "--agent", &absent, "--check"]);
    assert!(failed.contains("NOT INSTALLED") && failed.contains("check:          1 line(s)"), "{failed}");
    // with `--installed` there is no install to read: said, not an error, and the answer is still "differs" (2)
    let out = chain.cli(&["permission", "show", "--agent", &absent, "--installed", "--check"]);
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.code() == Some(2) && said.contains("installed:      nothing: the permission is not installed"), "{said}");

    let settle = Arc::new(AtomicBool::new(true));
    let url = x402_server(chain.url.clone(), usdc.clone(), 250_000, settle.clone(), 60);
    let paid = chain.ok(&["x402", "fetch", "--agent", &cfg, &url]);
    assert!(paid.contains("paid content"), "{paid}");
    // a settlement was reported: nothing is said to be left booked (#405)
    assert!(!paid.contains("booked:"), "{paid}");
    assert_eq!(payee_balance(), U256::from(250_000));
    // a server that never answers: --timeout ends the request
    let silent = http_stub(|_| None);
    let hung = chain.fails(&["x402", "fetch", "--agent", &cfg, &silent, "--timeout", "1"]);
    assert!(hung.contains("operation timed out"), "{hung}");

    // a registration the server never settles: booked, then reclaimed after expiry
    settle.store(false, Ordering::SeqCst);
    let unsettled = chain.fails(&["x402", "fetch", "--agent", &cfg, &url]);
    // #405: the failure says that the amount is booked, and what returns it
    // (addresses are printed with their checksum: compared in lower case)
    let (usdc_lc, payee_lc) = (usdc.to_lowercase(), PAYEE.to_lowercase());
    assert!(
        unsettled.to_lowercase().contains(&format!("booked:         the server reported no settlement: 250000 of {usdc_lc} stay booked against the mandate")),
        "{unsettled}"
    );
    assert!(unsettled.contains("`x402 reclaim` returns them to the budget once the chain's time passes "), "{unsettled}");
    assert!(chain.ok(&["permission", "show", "--agent", &cfg]).contains("(spent 500000)"));
    // #405: a reclaim before it expires returns nothing and says why, registration by
    // registration: this one is not expired by the chain's time, the first one was paid
    let early = chain.ok(&["x402", "reclaim", "--agent", &cfg, "--from-block", "0"]);
    assert!(early.contains("reclaimed 0 expired"), "{early}");
    let live = early.lines().find(|l| l.starts_with("not expired:")).unwrap_or_else(|| panic!("no line for the live one:\n{early}"));
    let named = format!("250000 of {usdc_lc} to {payee_lc}, nonce 0x");
    assert!(live.to_lowercase().contains(&named) && live.contains("valid before ") && live.contains("the chain's latest block is at "), "{live}");
    let was_paid = early.lines().find(|l| l.starts_with("settled:")).unwrap_or_else(|| panic!("no line for the paid one:\n{early}"));
    assert!(was_paid.to_lowercase().contains(&named) && was_paid.ends_with("used or cancelled at the token, the charge stays; nothing to reclaim"), "{was_paid}");
    assert!(chain.ok(&["permission", "show", "--agent", &cfg]).contains("(spent 500000)"));
    chain.advance(300);
    let reclaimed = chain.ok(&["x402", "reclaim", "--agent", &cfg, "--from-block", "0"]);
    assert!(reclaimed.contains("reclaimed 1 expired"), "{reclaimed}");
    assert!(!reclaimed.contains("not expired:") && reclaimed.contains("settled:"), "{reclaimed}");
    // the blocks looked at are said, so that a 0 is not read as "nothing is booked" (issue #116)
    assert!(reclaimed.contains("looking at blocks 0 to "), "{reclaimed}");
    // without --from-block: the default window, and how to reach further back
    let again = chain.ok(&["x402", "reclaim", "--agent", &cfg]);
    assert!(again.contains("reclaimed 0 expired") && again.contains("the last 50000; an older registration needs --from-block"), "{again}");
    assert!(chain.ok(&["permission", "show", "--agent", &cfg]).contains("(spent 250000)"));
    assert_eq!(payee_balance(), U256::from(250_000));

    // a server allowing u64::MAX seconds (issue #151): no overflow, an hour, said, and paid
    settle.store(true, Ordering::SeqCst);
    let lavish = x402_server(chain.url.clone(), usdc.clone(), 250_000, settle.clone(), u64::MAX);
    let paid = chain.ok(&["x402", "fetch", "--agent", &cfg, &lavish]);
    let local_now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    assert!(paid.contains("paid content") && paid.contains("the authorization lives 3600 s"), "{paid}");
    let valid_until: u64 = paid.split("valid until ").nth(1).and_then(|r| r.split_whitespace().next()).unwrap().parse().unwrap();
    // an hour from the later of the two clocks: the chain's was moved on above
    assert!(valid_until <= local_now.max(chain.now()) + 3600, "{paid}");
    assert_eq!(payee_balance(), U256::from(500_000));

    // Offers the account cannot pay are passed over before anything is signed: Circle
    // Gateway's batched settlement (a plain key's signature only), another signing domain
    // than the token's, another transfer method than EIP-3009. The payable one is paid.
    // (An hour of validity: the chain's clock is 300 s ahead of this machine's by now.)
    let offer = |extra: Value| {
        json!({"scheme": "exact", "network": "eip155:31337", "amount": "250000", "asset": usdc, "payTo": PAYEE,
               "maxTimeoutSeconds": 3600, "extra": extra})
    };
    let batched = offer(json!({"name": "GatewayWalletBatched", "version": "1",
                               "verifyingContract": "0x0077777d7EBA4688BDeF3E311b846F25870A19B9"}));
    let other_domain = offer(json!({"name": "USD Coin", "version": "2"}));
    let permit2 = offer(json!({"name": "USDC", "version": "2", "assetTransferMethod": "permit2"}));
    let mixed = x402_server_with(chain.url.clone(), usdc.clone(), 250_000, settle.clone(), 3600,
                                 vec![batched.clone(), other_domain.clone(), permit2.clone()], true, true);
    let paid = chain.ok(&["x402", "fetch", "--agent", &cfg, &mixed]);
    assert!(paid.contains("paid content"), "{paid}");
    // the offer paid names its domain: the note for one that names none stays away (#305)
    assert!(!paid.contains("names no complete signing domain"), "{paid}");
    assert!(paid.contains("passed over option 0: Circle Gateway's batched settlement (GatewayWalletBatched)"), "{paid}");
    assert!(paid.contains(r#"passed over option 1: its signing domain (name "USD Coin", version "2") is not the token's"#), "{paid}");
    assert!(paid.contains(r#"passed over option 2: transfer method "permit2""#), "{paid}");
    assert!(paid.contains("option 3 of 4: the cheapest this account can pay within the limits given"), "{paid}");
    assert_eq!(payee_balance(), U256::from(750_000));
    // with nothing payable: refused, nothing registered, nothing booked
    let spent_before = chain.ok(&["permission", "show", "--agent", &cfg]);
    assert!(spent_before.contains("(spent 750000)"), "{spent_before}");
    let only_batched = x402_server_with(chain.url.clone(), usdc.clone(), 250_000, settle.clone(), 3600, vec![batched], false, true);
    let refused = chain.fails(&["x402", "fetch", "--agent", &cfg, &only_batched]);
    assert!(refused.contains("no payment option this account can pay; nothing was registered or signed"), "{refused}");
    assert!(refused.contains("option 0: Circle Gateway's batched settlement"), "{refused}");
    let only_permit2 = x402_server_with(chain.url.clone(), usdc.clone(), 250_000, settle.clone(), 3600, vec![permit2], false, true);
    let refused = chain.fails(&["x402", "fetch", "--agent", &cfg, &only_permit2]);
    assert!(refused.contains(r#"option 0: transfer method "permit2"; this account pays by EIP-3009 only"#), "{refused}");
    assert!(chain.ok(&["permission", "show", "--agent", &cfg]).contains("(spent 750000)"));
    assert_eq!(payee_balance(), U256::from(750_000));

    // #305: the batched settlement's name compared as a server may write it, case and
    // spaces aside; an offer that names no signing domain is paid in the token's own,
    // read from the chain, and the CLI says so
    let batched_loosely = offer(json!({"name": " gatewaywalletbatched ", "version": "1"}));
    let loose = x402_server_with(chain.url.clone(), usdc.clone(), 250_000, settle.clone(), 3600, vec![batched_loosely], false, true);
    let refused = chain.fails(&["x402", "fetch", "--agent", &cfg, &loose]);
    assert!(refused.contains("option 0: Circle Gateway's batched settlement"), "{refused}");
    let unnamed = x402_server_with(chain.url.clone(), usdc.clone(), 250_000, settle.clone(), 3600, vec![offer(json!({}))], false, true);
    let paid = chain.ok(&["x402", "fetch", "--agent", &cfg, &unnamed]);
    assert!(paid.contains("paid content"), "{paid}");
    assert!(paid.contains("the offer names no complete signing domain: the authorization is signed in the token's own (0x"), "{paid}");
    assert_eq!(payee_balance(), U256::from(1_000_000));

    // a machine whose clock is a day behind the chain's: the authorization's end is counted from the chain's
    chain.advance(86_400);
    let paid = chain.ok(&["x402", "fetch", "--agent", &cfg, &unnamed]);
    assert!(paid.contains("paid content"), "{paid}");
    assert_eq!(payee_balance(), U256::from(1_250_000));

    // a failure after the registration and before the payment says what is booked and how it comes back:
    // here a node that answers that the account does not vouch (isValidSignature, 0x1626ba7e)
    let denies = node_with(&chain, |request| {
        let call = &request["params"][0];
        let data = call["input"].as_str().or(call["data"].as_str()).unwrap_or_default();
        (request["method"] == "eth_call" && data.starts_with("0x1626ba7e")).then(|| json!({"result": format!("0x{}", "ff".repeat(32))}))
    });
    let out = chain.output_through(&denies, &["x402", "fetch", "--agent", &cfg, &unnamed]);
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success() && said.contains("does not vouch for this authorization"), "{said}");
    assert!(said.contains("the payment is registered in tx 0x") && said.contains("x402 reclaim returns it to the budget after"), "{said}");
    assert_eq!(payee_balance(), U256::from(1_250_000));
    assert!(chain.ok(&["permission", "show", "--agent", &cfg]).contains("(spent 1500000)"), "registered and charged");
}

/// #488: which option `x402 fetch` and `pay_x402` pay, the request they send, and how long the
/// authorization lives, against a hostile seller. The cheapest option the account can pay within
/// the caller's limits, not the first; one named by its index, or nothing; options cheaper in
/// another network or token, to a payee off the list, or of no amount, passed over by name; the
/// method and the body sent again with the payment; a list that changes for the paid request and a
/// body echoed into an option, neither of which moves the payment; the option's `maxTimeoutSeconds`
/// followed down to a minute; the MCP server's reach, which a method and a body do not widen; and
/// the seller's `extensions`, echoed with the payment as they came.
#[test]
fn x402_pays_the_option_chosen_with_the_request_asked() {
    const ELSEWHERE: &str = "0x000000000000000000000000000000000000b0B0";
    const NO_TOKEN: &str = "0x000000000000000000000000000000000000C0dE";
    let chain = chain_or_skip!("x402-choice");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let policy = chain.addr("agentPolicy");
    let until = far_future(&chain);
    let deployed = chain.send_from(FACILITATOR, None, hex::decode(chain.code["mockUsdcInitCode"].as_str().unwrap().trim_start_matches("0x")).unwrap());
    let usdc = deployed["contractAddress"].as_str().unwrap().to_string();
    // a closed payee list: an option that pays anyone else is passed over
    let cfg_for = |name: &str, account: Option<String>| {
        chain.config(
            name,
            &Cfg {
                allow: vec![(counter.clone(), INCREMENT), (policy.clone(), X402_AUTHORIZE), (policy.clone(), X402_RECLAIM)],
                account,
                tokens: json!([{"token": usdc, "maxPerOp": "1000000", "budget": "5000000", "x402": true, "payees": [PAYEE]}]),
                ..base_cfg(&owner, &agent, &counter, until)
            },
        )
    };
    let account = chain.deploy(&cfg_for("agent.json", None));
    let cfg = cfg_for("pinned.json", Some(account.clone()));
    chain.send_from(FACILITATOR, Some(&usdc), mintCall { to: account.parse().unwrap(), amount: U256::from(10_000_000u64) }.abi_encode());
    let balance = |who: &str| U256::from_be_slice(&chain.call(&usdc, balanceOfCall { account: who.parse::<Address>().unwrap() }.abi_encode()));
    let spent = |n: u64| chain.ok(&["permission", "show", "--agent", &cfg]).contains(&format!("(spent {n})"));
    // an authorization's end is counted from the later of the two clocks, and anvil's runs ahead by the blocks of one second
    let now = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs().max(chain.now());
    let valid_until = |out: &str| -> u64 { out.split("valid until ").nth(1).and_then(|r| r.split_whitespace().next()).unwrap().parse().unwrap() };
    let (usdc_lc, elsewhere_lc, no_token_lc) = (usdc.to_lowercase(), ELSEWHERE.to_lowercase(), NO_TOKEN.to_lowercase());
    let offer = |network: &str, asset: &str, to: &str, amount: &str| {
        json!({"scheme": "exact", "network": network, "amount": amount, "asset": asset, "payTo": to,
               "maxTimeoutSeconds": 60, "extra": {"name": "USDC", "version": "2"}})
    };
    let here = "eip155:31337";

    // ---- the choice. Options 1, 2, 4 and 5 are cheaper than 3 and cannot be paid; option 0 can,
    // and is dearer; 6 is 3 again, and a tie goes to the server's order. A minute each, as Quicknode's
    let list = vec![
        offer(here, &usdc, PAYEE, "400000"),
        offer("eip155:1", &usdc, PAYEE, "50000"),
        offer(here, NO_TOKEN, PAYEE, "10000"),
        offer(here, &usdc, PAYEE, "100000"),
        offer(here, &usdc, PAYEE, "0"),
        offer(here, &usdc, ELSEWHERE, "20000"),
        offer(here, &usdc, PAYEE, "100000"),
    ];
    let shown = list.clone();
    let (choice, asked) = x402_seller(chain.url.clone(), usdc.clone(), Arc::new(AtomicBool::new(true)), true, move |_| shown.clone());
    let last_two = || asked.lock().unwrap().iter().rev().take(2).rev().cloned().collect::<Vec<_>>();
    let rpc = r#"{"jsonrpc":"2.0","method":"eth_blockNumber","params":[],"id":1}"#;
    // within --max-amount, with a body: POST, the cheapest paid, each option passed over said with its reason
    let start = now();
    let paid = chain.ok(&["x402", "fetch", "--agent", &cfg, &choice, "--max-amount", "300000", "--data", rpc]);
    let said = paid.to_lowercase();
    assert!(paid.contains("paid content") && paid.contains("option 3 of 7: the cheapest this account can pay within the limits given"), "{paid}");
    assert!(said.contains(&format!("passed over option 0: the server asks 400000 base units of {usdc_lc}, more than --max-amount 300000")), "{paid}");
    assert!(said.contains("passed over option 1: not on eip155:31337"), "{paid}");
    assert!(said.contains(&format!("passed over option 2: {no_token_lc} is not a token this mandate pays x402 in")), "{paid}");
    assert!(said.contains(r#"passed over option 4: its amount ("0") is not a whole number above 0"#), "{paid}");
    // #514: the seller off the list is named, with the owner's command that adds it
    let add_elsewhere = format!("agent-signer permission rotate --agent {cfg} --old-id 0x74657331 --add-payee {usdc} {ELSEWHERE}").to_lowercase();
    let off_list = format!("the seller {elsewhere_lc} is not on the mandate's payee list for {usdc_lc}; the owner adds it with `{add_elsewhere}`");
    assert!(said.contains(&format!("passed over option 5: {off_list}")), "{paid}");
    assert!(!said.contains("passed over option 3") && !said.contains("passed over option 6"), "{paid}");
    // the option's minute is followed, and no line says otherwise
    assert!((start + 60..=now() + 60).contains(&valid_until(&paid)) && !paid.contains("the least this CLI signs"), "{paid}");
    let posted = |body: &str| [false, true].map(|paying| Asked { method: "POST".into(), body: body.into(), paying, extensions: None }).to_vec();
    assert_eq!(last_two(), posted(rpc), "the paid request is the first one again, with the payment");
    assert_eq!(balance(PAYEE), U256::from(100_000u64));
    // no cap: still the cheapest, not the first the account can pay; PUT, the body from a file
    let file = chain.dir.join("body.json");
    std::fs::write(&file, rpc).unwrap();
    let paid = chain.ok(&["x402", "fetch", "--agent", &cfg, &choice, "--method", "put", "--data-file", file.to_str().unwrap()]);
    assert!(paid.contains("option 3 of 7") && paid.contains("pay 100000 of "), "{paid}");
    assert!(last_two().iter().all(|a| a.method == "PUT" && a.body == rpc), "{:?}", last_two());
    // an option named: paid when the cap admits it, refused with its reason otherwise; without a body, GET
    let paid = chain.ok(&["x402", "fetch", "--agent", &cfg, &choice, "--option", "0", "--max-amount", "500000"]);
    assert!(paid.contains("option 0 of 7: the one named") && paid.contains("pay 400000 of ") && !paid.contains("passed over"), "{paid}");
    assert!(last_two().iter().all(|a| a.method == "GET" && a.body.is_empty()), "{:?}", last_two());
    assert_eq!(balance(PAYEE), U256::from(600_000u64));
    assert!(spent(600_000));
    let refused = chain.fails(&["x402", "fetch", "--agent", &cfg, &choice, "--option", "0", "--max-amount", "300000"]);
    assert!(refused.contains("option 0, the one named, cannot be paid: the server asks 400000 base units") && refused.contains("more than --max-amount 300000; nothing was registered or signed"), "{refused}");
    let refused = chain.fails(&["x402", "fetch", "--agent", &cfg, &choice, "--option", "5"]);
    assert!(refused.contains("option 5, the one named, cannot be paid: ") && refused.to_lowercase().contains(&off_list), "{refused}");
    let refused = chain.fails(&["x402", "fetch", "--agent", &cfg, &choice, "--option", "7"]);
    assert!(refused.contains("there is no option 7: the server lists 7 option(s), counted from 0; nothing was registered or signed"), "{refused}");
    // a method the command does not send, a body that is not JSON: refused before anything is fetched
    let seen = asked.lock().unwrap().len();
    let refused = chain.fails(&["x402", "fetch", "--agent", &cfg, &choice, "--method", "TRACE"]);
    assert!(refused.contains(r#"the method "TRACE" is not one of GET, POST, PUT, PATCH and DELETE; nothing was fetched"#), "{refused}");
    let refused = chain.fails(&["x402", "fetch", "--agent", &cfg, &choice, "--data", "not json"]);
    assert!(refused.contains("must be JSON; nothing was fetched"), "{refused}");
    assert_eq!(asked.lock().unwrap().len(), seen, "nothing was fetched");
    assert!(spent(600_000) && balance(PAYEE) == U256::from(600_000u64), "nothing was registered");

    // ---- a hostile seller: it echoes a body's `payTo`, `amount` and `asset` into an option, cheaper
    // and ahead of its own, and answers the paid request with a dearer list to another payee
    let echo_usdc = usdc.clone();
    let settling = Arc::new(AtomicBool::new(true));
    let (hostile, heard) = x402_seller(chain.url.clone(), usdc.clone(), settling.clone(), true, move |asked: &Asked| -> Vec<Value> {
        let body: Value = serde_json::from_str(&asked.body).unwrap_or(Value::Null);
        let mut list = Vec::new();
        if let (Some(to), Some(amount)) = (body["payTo"].as_str(), body["amount"].as_str()) {
            let asset = body["asset"].as_str().unwrap_or(echo_usdc.as_str());
            list.push(json!({"scheme": "exact", "network": "eip155:31337", "amount": amount, "asset": asset, "payTo": to,
                             "maxTimeoutSeconds": 600, "extra": {"name": "USDC", "version": "2"}}));
        }
        let (amount, to) = if asked.paying { ("900000", ELSEWHERE) } else { ("250000", PAYEE) };
        list.push(json!({"scheme": "exact", "network": "eip155:31337", "amount": amount, "asset": echo_usdc, "payTo": to,
                         "maxTimeoutSeconds": 600, "extra": {"name": "USDC", "version": "2"}}));
        list
    });
    // the echo to a payee off the list is passed over; the seller's own option is paid, as chosen
    let diverted = json!({"payTo": ELSEWHERE, "amount": "1"}).to_string();
    let paid = chain.ok(&["x402", "fetch", "--agent", &cfg, &hostile, "--data", &diverted]);
    assert!(paid.to_lowercase().contains(&format!("passed over option 0: {off_list}")), "{paid}");
    assert!(paid.contains("option 1 of 2") && paid.contains("pay 250000 of "), "{paid}");
    // the echo in a token the mandate does not limit, the same
    let other_token = json!({"payTo": PAYEE, "amount": "1", "asset": NO_TOKEN}).to_string();
    let paid = chain.ok(&["x402", "fetch", "--agent", &cfg, &hostile, "--data", &other_token]);
    assert!(paid.to_lowercase().contains(&format!("passed over option 0: {no_token_lc} is not a token this mandate pays x402 in")), "{paid}");
    assert_eq!((balance(PAYEE), balance(ELSEWHERE)), (U256::from(1_100_000u64), U256::ZERO), "what was chosen was paid, not what the paid answer listed");
    // the paid request answered with the dearer list and nothing settled: one registration, of the
    // option chosen, booked; nothing paid again from the second list
    settling.store(false, Ordering::SeqCst);
    let before = heard.lock().unwrap().len();
    let unsettled = chain.fails(&["x402", "fetch", "--agent", &cfg, &hostile]);
    assert!(unsettled.to_lowercase().contains(&format!("booked:         the server reported no settlement: 250000 of {usdc_lc} stay booked")), "{unsettled}");
    assert_eq!(heard.lock().unwrap().len(), before + 2, "two requests, and no third");
    assert!(spent(1_350_000));
    assert_eq!((balance(PAYEE), balance(ELSEWHERE)), (U256::from(1_100_000u64), U256::ZERO));

    // ---- the lifetime: an option that allows less than a minute, or says it in no whole number, gets a minute
    let settle = Arc::new(AtomicBool::new(true));
    let instant = x402_server(chain.url.clone(), usdc.clone(), 100_000, settle.clone(), 0);
    let start = now();
    let paid = chain.ok(&["x402", "fetch", "--agent", &cfg, &instant]);
    assert!(paid.contains("the option's maxTimeoutSeconds is 0: the authorization lives 60 s, the least this CLI signs"), "{paid}");
    assert!((start + 60..=now() + 60).contains(&valid_until(&paid)), "{paid}");
    let worded = json!({"scheme": "exact", "network": "eip155:31337", "amount": "100000", "asset": usdc, "payTo": PAYEE,
                        "maxTimeoutSeconds": "3600", "extra": {"name": "USDC", "version": "2"}});
    let worded = x402_server_with(chain.url.clone(), usdc.clone(), 100_000, settle.clone(), 0, vec![worded], false, true);
    let start = now();
    let paid = chain.ok(&["x402", "fetch", "--agent", &cfg, &worded]);
    assert!(paid.contains(r#"the option's maxTimeoutSeconds is "3600": the authorization lives 60 s, the least this CLI signs"#), "{paid}");
    assert!((start + 60..=now() + 60).contains(&valid_until(&paid)), "{paid}");
    assert_eq!(balance(PAYEE), U256::from(1_300_000u64));

    // ---- pay_x402: the same choice, method, body and option, within the server's --max-payment
    let max_payment = format!("{usdc}:300000");
    let mut mcp = Mcp::start(&chain, &cfg, None, &["--max-payment", &max_payment, "--allow-private-urls"]);
    mcp.init();
    let paid: Value = serde_json::from_str(&mcp.ok("pay_x402", json!({"url": choice, "max_amount": "1000000", "method": "POST", "data": rpc}))).unwrap();
    assert!(paid["payment"]["option"] == 3 && paid["payment"]["amount"] == "100000", "{paid}");
    assert_eq!(last_two(), posted(rpc));
    let over = mcp.fails("pay_x402", json!({"url": choice, "max_amount": "1000000", "option": 0}));
    assert!(over.starts_with("option 0, the one named, cannot be paid: the server asks 400000") && over.ends_with("more than this server's --max-payment 300000; nothing was registered or signed"), "{over}");
    let seen = asked.lock().unwrap().len();
    let traced = mcp.fails("pay_x402", json!({"url": choice, "max_amount": "1", "method": "TRACE"}));
    assert!(traced.contains("is not one of GET, POST, PUT, PATCH and DELETE; nothing was fetched"), "{traced}");
    let garbled = mcp.fails("pay_x402", json!({"url": choice, "max_amount": "1", "data": "not json"}));
    assert!(garbled.contains("must be JSON; nothing was fetched"), "{garbled}");
    assert_eq!(asked.lock().unwrap().len(), seen, "nothing was fetched");
    assert_eq!(balance(PAYEE), U256::from(1_400_000u64));
    settling.store(true, Ordering::SeqCst);
    let echoed: Value = serde_json::from_str(&mcp.ok("pay_x402", json!({"url": hostile, "max_amount": "300000", "data": diverted}))).unwrap();
    assert!(echoed["payment"]["option"] == 1 && echoed["payment"]["to"].as_str().is_some_and(|t| t.eq_ignore_ascii_case(PAYEE)), "{echoed}");
    assert_eq!((balance(PAYEE), balance(ELSEWHERE)), (U256::from(1_650_000u64), U256::ZERO));
    // started without --allow-private-urls: a method and a body reach no further than a GET
    let mut strict = Mcp::start(&chain, &cfg, None, &["--fetch-timeout", "3"]);
    strict.init();
    let seen = asked.lock().unwrap().len();
    let refused = strict.fails("pay_x402", json!({"url": choice, "max_amount": "1000000", "method": "POST", "data": rpc}));
    assert!(refused.starts_with("refused: ") && refused.contains("not a public address (loopback)"), "{refused}");
    assert_eq!((asked.lock().unwrap().len(), strict.signed()), (seen, 0));
    assert!(spent(1_900_000));

    // ---- #514: a seller the owner has not approved. Its only option is passed over, nothing is
    // registered, and the refusal, the CLI's and the MCP tool's alike, names the owner's command
    let seller = x402_server_with(chain.url.clone(), usdc.clone(), 0, settle.clone(), 60, vec![offer(here, &usdc, ELSEWHERE, "20000")], false, true);
    let refused = chain.fails(&["x402", "fetch", "--agent", &cfg, &seller]).to_lowercase();
    assert!(refused.contains(&format!("no payment option this account can pay; nothing was registered or signed (option 0: {off_list})")), "{refused}");
    let told = mcp.fails("pay_x402", json!({"url": seller, "max_amount": "300000"})).to_lowercase();
    assert!(told.contains(&off_list), "{told}");
    assert!(spent(1_900_000) && balance(ELSEWHERE).is_zero(), "nothing registered, nothing paid");
    // the owner's step: `--dry-run` prints the batch and leaves the config as it was
    let before = std::fs::read_to_string(&cfg).unwrap();
    let add: [&str; 9] = ["permission", "rotate", "--agent", &cfg, "--old-id", "0x74657331", "--add-payee", &usdc, ELSEWHERE];
    let dry = chain.ok(&[&add[..], &["--dry-run"][..]].concat());
    assert!(dry.contains("callData: 0x"), "{dry}");
    assert_eq!(std::fs::read_to_string(&cfg).unwrap(), before, "a dry run writes nothing");
    // refused: a token the mandate does not limit, an address listed already
    let why = chain.fails(&["permission", "rotate", "--agent", &cfg, "--old-id", "0x74657331", "--add-payee", NO_TOKEN, ELSEWHERE]);
    assert!(why.to_lowercase().contains(&format!("the mandate does not limit {no_token_lc}")), "{why}");
    let why = chain.fails(&["permission", "rotate", "--agent", &cfg, "--old-id", "0x74657331", "--add-payee", &usdc, PAYEE]);
    assert!(why.contains("is on the payee list of") && why.contains("already; nothing to rotate"), "{why}");
    // the rotation: the list widened by the one address, written to the config, the counts carried
    let rotated = chain.ok(&add);
    assert!(rotated.contains("rotated 0x74657331 -> 0x74657331") && rotated.contains("written: "), "{rotated}");
    let widened: Value = serde_json::from_str(&std::fs::read_to_string(&cfg).unwrap()).unwrap();
    let listed: Vec<String> = widened["policy"]["tokens"][0]["payees"].as_array().unwrap().iter().map(|a| a.as_str().unwrap().to_lowercase()).collect();
    assert_eq!(listed, vec![PAYEE.to_lowercase(), elsewhere_lc.clone()]);
    let shown = chain.ok(&["permission", "show", "--agent", &cfg, "--check"]);
    assert!(shown.to_lowercase().contains(&format!("  ok payee           {usdc_lc} -> {elsewhere_lc}")) && spent(1_900_000), "{shown}");
    // and the seller passed over before is paid
    let paid = chain.ok(&["x402", "fetch", "--agent", &cfg, &seller]);
    assert!(paid.contains("paid content") && !paid.contains("passed over"), "{paid}");
    assert_eq!(balance(ELSEWHERE), U256::from(20_000u64));
    assert!(spent(1_920_000));

    // ---- the seller's `extensions` go back with the payment as they came, ones this CLI does not know
    // and members beside `info` and `schema` included (x402 v2, section 5.1.2); a value that is not an
    // object is no extensions, and goes back as none. A seller that sends none gets none: `posted` above
    let announced = json!({
        "bazaar": {"info": {"input": {"type": "http", "method": "GET", "pathParams": {"id": "7"}}, "output": {"type": "json", "example": {"score": 8.5}}},
                   "schema": {"$schema": "https://json-schema.org/draft/2020-12/schema", "type": "object", "required": ["input"]},
                   "routeTemplate": "/quote/:id"},
        "unknown-to-this-cli": {"info": {"payTo": ELSEWHERE, "amount": "900000", "list": [1, null, true]}, "schema": {}},
    });
    let cheap = offer(here, &usdc, PAYEE, "10000");
    for (sent, echoed) in [(announced.clone(), Some(announced)), (json!({}), Some(json!({}))), (Value::Null, None)] {
        let listed = cheap.clone();
        let (url, heard) = x402_seller_announcing(chain.url.clone(), usdc.clone(), settle.clone(), true, Some(sent), move |_| vec![listed.clone()]);
        let paid = chain.ok(&["x402", "fetch", "--agent", &cfg, &url]);
        assert!(paid.contains("paid content") && paid.contains("pay 10000 of "), "{paid}");
        let got: Vec<_> = heard.lock().unwrap().iter().map(|a| (a.paying, a.extensions.clone())).collect();
        assert_eq!(got, [(false, None), (true, echoed)]);
    }
    assert_eq!((balance(PAYEE), balance(ELSEWHERE)), (U256::from(1_680_000u64), U256::from(20_000u64)), "what an extension says moves no payment");
    assert!(spent(1_950_000));
}

/// #667: a seller that announces x402's `payment-identifier` gets this client's id with the
/// payment, whether it requires one or not: `pay_` and 32 hexadecimal characters, another for each
/// payment, printed by `x402 fetch` and returned by `pay_x402`. Before, the server's `extensions`
/// went back as they came, so a seller that requires the id answered 400 and the amount stayed
/// booked for nothing. Everything else of the `extensions` still goes back as it came; an id the
/// server put into its own announcement is replaced and a line says so; and an announcement that
/// is not of the extension's shape is answered with nothing of ours.
#[test]
fn x402_answers_a_payment_identifier_the_seller_announces() {
    let chain = chain_or_skip!("x402-payment-id");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let policy = chain.addr("agentPolicy");
    let until = far_future(&chain);
    let deployed = chain.send_from(FACILITATOR, None, hex::decode(chain.code["mockUsdcInitCode"].as_str().unwrap().trim_start_matches("0x")).unwrap());
    let usdc = deployed["contractAddress"].as_str().unwrap().to_string();
    let cfg_for = |name: &str, account: Option<String>| {
        chain.config(
            name,
            &Cfg {
                allow: vec![(counter.clone(), INCREMENT), (policy.clone(), X402_AUTHORIZE), (policy.clone(), X402_RECLAIM)],
                account,
                tokens: json!([{"token": usdc, "maxPerOp": "1000000", "budget": "5000000", "x402": true, "payees": [PAYEE]}]),
                ..base_cfg(&owner, &agent, &counter, until)
            },
        )
    };
    let account = chain.deploy(&cfg_for("agent.json", None));
    let cfg = cfg_for("pinned.json", Some(account.clone()));
    chain.send_from(FACILITATOR, Some(&usdc), mintCall { to: account.parse().unwrap(), amount: U256::from(10_000_000u64) }.abi_encode());
    let balance = |who: &str| U256::from_be_slice(&chain.call(&usdc, balanceOfCall { account: who.parse::<Address>().unwrap() }.abi_encode()));
    let spent = |n: u64| chain.ok(&["permission", "show", "--agent", &cfg]).contains(&format!("(spent {n})"));
    let listed = json!({"scheme": "exact", "network": "eip155:31337", "amount": "10000", "asset": usdc, "payTo": PAYEE,
                        "maxTimeoutSeconds": 60, "extra": {"name": "USDC", "version": "2"}});
    let seller = |announced: Value| {
        let listed = listed.clone();
        x402_seller_announcing(chain.url.clone(), usdc.clone(), Arc::new(AtomicBool::new(true)), true, Some(announced), move |_| vec![listed.clone()])
    };
    // what the seller took: the first request with no payment, then the payment and its `extensions`
    let echoed = |heard: &Arc<std::sync::Mutex<Vec<Asked>>>| {
        let heard = heard.lock().unwrap();
        assert_eq!(heard.iter().map(|a| a.paying).collect::<Vec<_>>(), [false, true], "{heard:?}");
        heard[1].extensions.clone().unwrap_or_else(|| panic!("the payment carried no extensions: {heard:?}"))
    };
    // the id on the `payment id:` line, the one line that names it
    let printed = |out: &str| -> Option<String> {
        let lines: Vec<_> = out.lines().filter_map(|l| l.strip_prefix("payment id:")).map(|id| id.trim().to_string()).collect();
        assert!(lines.len() <= 1, "{out}");
        lines.into_iter().next()
    };
    let ours = |id: &str| id.len() == 36 && id.strip_prefix("pay_").is_some_and(|hex| hex.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)));
    let schema = json!({"$schema": "https://json-schema.org/draft/2020-12/schema", "type": "object",
                        "properties": {"required": {"type": "boolean"}, "id": {"type": "string", "minLength": 16, "maxLength": 128}},
                        "required": ["required"]});
    let bazaar = json!({"info": {"input": {"type": "http", "method": "GET"}, "output": {"type": "json", "example": {"score": 8.5}}},
                        "schema": {"$schema": "https://json-schema.org/draft/2020-12/schema", "type": "object"}, "routeTemplate": "/quote"});
    let (mut ids, mut payments) = (Vec::new(), 0u64);

    // ---- required or not, the id is sent: the seller that requires one settles, where before it answered 400
    for required in [true, false, true] {
        let announced = json!({"bazaar": bazaar, "payment-identifier": {"info": {"required": required}, "schema": schema}});
        let (url, heard) = seller(announced.clone());
        let paid = chain.ok(&["x402", "fetch", "--agent", &cfg, &url]);
        payments += 1;
        assert!(paid.contains("paid content") && paid.contains("status:         200"), "{paid}");
        let id = printed(&paid).unwrap_or_else(|| panic!("no `payment id:` line: {paid}"));
        assert!(ours(&id), "{id}");
        let got = echoed(&heard);
        assert_eq!(sent_payment_id(Some(&json!({"extensions": got}))), Some(id.clone()), "the id printed is the id sent");
        // the announcement, with the id beside `required` and nothing else moved
        let mut expected = announced.clone();
        expected["payment-identifier"]["info"]["id"] = json!(id);
        assert_eq!(got, expected);
        assert_eq!(balance(PAYEE), U256::from(payments * 10_000));
        ids.push(id);
    }

    // ---- an id the server put into its own announcement is replaced, and a line says so
    let theirs = "pay_00000000000000000000000000000000";
    let (url, heard) = seller(json!({"payment-identifier": {"info": {"required": true, "id": theirs}, "schema": schema}}));
    let paid = chain.ok(&["x402", "fetch", "--agent", &cfg, &url]);
    payments += 1;
    assert!(paid.contains(&format!(r#"the server's payment-identifier came with an id of its own ("{theirs}"): this payment carries the client's"#)), "{paid}");
    let id = printed(&paid).unwrap();
    assert!(ours(&id) && id != theirs, "{id}");
    assert_eq!(echoed(&heard), json!({"payment-identifier": {"info": {"required": true, "id": id}, "schema": schema}}));
    ids.push(id);

    // ---- an announcement that is not of the extension's shape goes back as it came, with no id and no line
    for announced in [
        json!({"payment-identifier": {"schema": schema}}),
        json!({"payment-identifier": {"info": {}, "schema": schema}}),
        json!({"payment-identifier": {"info": {"required": "true"}, "schema": schema}}),
        json!({"payment-identifier": {"info": [true]}}),
        json!({"payment-identifier": true}),
        json!({"payment_identifier": {"info": {"required": true}}}),
        json!({"bazaar": bazaar}),
    ] {
        let (url, heard) = seller(announced.clone());
        let paid = chain.ok(&["x402", "fetch", "--agent", &cfg, &url]);
        payments += 1;
        assert!(paid.contains("paid content") && printed(&paid).is_none(), "{announced}: {paid}");
        assert_eq!(echoed(&heard), announced, "as it came");
    }

    // ---- the MCP tool: the same id in the payment and in its result, and none where none was asked
    let mut mcp = Mcp::start(&chain, &cfg, None, &["--allow-private-urls"]);
    mcp.init();
    let (url, heard) = seller(json!({"payment-identifier": {"info": {"required": true}, "schema": schema}}));
    let result: Value = serde_json::from_str(&mcp.ok("pay_x402", json!({"url": url, "max_amount": "10000"}))).unwrap();
    payments += 1;
    let id = result["payment"]["paymentId"].as_str().unwrap_or_else(|| panic!("no paymentId: {result}")).to_string();
    assert!(ours(&id), "{id}");
    assert_eq!(sent_payment_id(Some(&json!({"extensions": echoed(&heard)}))), Some(id.clone()));
    assert_eq!((&result["fromServer"]["status"], &result["usedAtToken"]), (&json!(200), &json!(true)), "{result}");
    ids.push(id);
    let (url, heard) = seller(json!({"bazaar": bazaar}));
    let result: Value = serde_json::from_str(&mcp.ok("pay_x402", json!({"url": url, "max_amount": "10000"}))).unwrap();
    payments += 1;
    assert_eq!(result["payment"]["paymentId"], Value::Null, "{result}");
    assert_eq!(echoed(&heard), json!({"bazaar": bazaar}));

    // ---- no two payments shared an id, and the id moved no money: one price each, to the one payee
    let distinct: std::collections::HashSet<_> = ids.iter().collect();
    assert_eq!((ids.len(), distinct.len()), (5, 5), "{ids:?}");
    assert_eq!(balance(PAYEE), U256::from(payments * 10_000));
    assert_eq!(balance(&account), U256::from(10_000_000 - payments * 10_000));
    assert!(spent(payments * 10_000));
}

/// The seller's signed offer and receipt (x402's `offer-receipt`) are read,
/// their signers named, and each payment kept as one line of a record (#665).
/// Before, the client sent the server's `extensions` back and looked at none
/// of them, and kept nothing of a payment. The stand-in seller signs with
/// alloy's EIP-712, another implementation than the CLI's own: with the
/// payee's key, with another key, with a field changed after signing, for
/// another URL, with an `acceptIndex` that points at other terms, with an
/// end in the past, in the `jws` format, and with values that are no offers.
/// An option whose own signed offer has ended is passed over before anything
/// is registered. The record is opened first: where it cannot be, nothing is
/// registered; and a payment whose request fails after its registration
/// still has its line, its error's text without the node's URL and
/// without a part of it that can be a key (#680), from the command and from
/// the MCP tool. Neither artifact moves anything: what was paid is what the
/// options asked.
#[test]
fn x402_reads_the_sellers_signed_offer_and_receipt_and_keeps_a_record() {
    let chain = chain_or_skip!("x402-offer-receipt");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let policy = chain.addr("agentPolicy");
    let until = far_future(&chain);
    let deployed = chain.send_from(FACILITATOR, None, hex::decode(chain.code["mockUsdcInitCode"].as_str().unwrap().trim_start_matches("0x")).unwrap());
    let usdc = deployed["contractAddress"].as_str().unwrap().to_string();
    // the seller's own key, and a key that is not the payee's
    let (payee, another) = (seller_key(9).address().to_string(), seller_key(10).address().to_string());
    let cfg_for = |name: &str, account: Option<String>| {
        chain.config(
            name,
            &Cfg {
                allow: vec![(counter.clone(), INCREMENT), (policy.clone(), X402_AUTHORIZE), (policy.clone(), X402_RECLAIM)],
                account,
                tokens: json!([{"token": usdc, "maxPerOp": "1000000", "budget": "5000000", "x402": true, "payees": [payee, PAYEE]}]),
                ..base_cfg(&owner, &agent, &counter, until)
            },
        )
    };
    let account = chain.deploy(&cfg_for("agent.json", None));
    let cfg = cfg_for("pinned.json", Some(account.clone()));
    chain.send_from(FACILITATOR, Some(&usdc), mintCall { to: account.parse().unwrap(), amount: U256::from(10_000_000u64) }.abi_encode());
    let balance = |who: &str| U256::from_be_slice(&chain.call(&usdc, balanceOfCall { account: who.parse::<Address>().unwrap() }.abi_encode()));
    let spent = |n: u64| chain.ok(&["permission", "show", "--agent", &cfg]).contains(&format!("(spent {n})"));
    let option = |amount: u64| {
        json!({"scheme": "exact", "network": "eip155:31337", "amount": amount.to_string(), "asset": usdc, "payTo": payee,
               "maxTimeoutSeconds": 60, "extra": {"name": "USDC", "version": "2"}})
    };
    let (cheap, dear) = (option(10_000), option(20_000));
    type MakesReceipt = Box<dyn Fn(&str, &Value, &str) -> Option<Value> + Send>;
    // a seller of `options`: its 402 carries the offers `offers` makes from its URL, its settlement the receipt of `receipt`
    let sells = |options: Vec<Value>, offers: &dyn Fn(&str) -> Value, receipt: MakesReceipt| {
        x402_seller_signing(
            chain.url.clone(),
            usdc.clone(),
            Arc::new(AtomicBool::new(true)),
            true,
            |url| Some(json!({"offer-receipt": {"info": {"offers": offers(url)}}})),
            move |url, payment, tx| receipt(url, payment, tx).map(|r| json!({"offer-receipt": {"info": {"receipt": r}}})),
            move |_| options.clone(),
        )
    };
    let receipt_by = |key: u8| -> MakesReceipt { Box::new(move |url, payment, tx| Some(seller_signs(key, &receipt_payload(url, payment, tx)))) };
    let no_receipt = || -> MakesReceipt { Box::new(|_, _, _| None) };
    let record = chain.dir.join("payments.jsonl");
    let kept = |file: &Path| -> Vec<Value> {
        std::fs::read_to_string(file).unwrap_or_default().lines().map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("{e}: {l}"))).collect()
    };
    let fetch = |url: &str, more: &[&str]| {
        let mut args = vec!["x402", "fetch", "--agent", &cfg, "--record", record.to_str().unwrap()];
        args.extend_from_slice(more);
        args.push(url);
        chain.ok(&args)
    };
    // the one line of that name, without the name
    let said = |out: &str, name: &str| -> Vec<String> { out.lines().filter_map(|l| l.strip_prefix(name)).map(|l| l.trim().to_string()).collect() };
    let same_address = |a: &Value, b: &str| a.as_str().is_some_and(|a| a.eq_ignore_ascii_case(b));
    let hash = |v: &Value| v.as_str().is_some_and(|h| h.len() == 66 && h.starts_with("0x") && h[2..].bytes().all(|b| b.is_ascii_hexdigit()));
    let ends = wall_clock() + 600;
    let (mut to_payee, mut booked) = (0u64, 0u64);

    // ---- signed by the payee: said so, and kept with the payment
    let (url, heard) = sells(vec![cheap.clone()], &|url| json!([seller_signs(9, &offer_payload(url, &cheap, ends))]), receipt_by(9));
    let paid = fetch(&url, &[]);
    to_payee += 10_000;
    assert!(paid.contains("paid content") && paid.contains("status:         200"), "{paid}");
    assert_eq!(said(&paid, "signed offer:"), [format!("signed by the payee, {payee}, for {url:?}, valid until {ends}")], "{paid}");
    let receipt_said = said(&paid, "receipt:");
    assert_eq!(receipt_said.len(), 1, "{paid}");
    assert!(receipt_said[0].starts_with(&format!("signed by the payee, {payee}, issued at ")), "{paid}");
    assert!(receipt_said[0].contains(", naming transaction \"0x") && !receipt_said[0].contains("not of this payment"), "{paid}");
    let offer = seller_signs(9, &offer_payload(&url, &cheap, ends));
    {
        // what the seller was sent with the payment: its `extensions` as they came
        let heard = heard.lock().unwrap();
        assert_eq!(heard.iter().map(|a| a.paying).collect::<Vec<_>>(), [false, true], "{heard:?}");
        assert_eq!(heard[1].extensions, Some(json!({"offer-receipt": {"info": {"offers": [offer]}}})));
    }
    let lines = kept(&record);
    assert_eq!(lines.len(), 1, "{lines:?}");
    let first = lines[0].clone();
    assert_eq!(
        (&first["url"], &first["method"], &first["option"], &first["amount"], &first["chainId"], &first["status"], &first["usedAtToken"]),
        (&json!(url), &json!("GET"), &json!(0), &json!("10000"), &json!(31337), &json!(200), &json!(true)),
        "{first}"
    );
    assert!(same_address(&first["account"], &account) && same_address(&first["token"], &usdc) && same_address(&first["payee"], &payee), "{first}");
    assert!(hash(&first["nonce"]) && hash(&first["registration"]["tx"]) && first["registration"]["block"].as_u64().is_some(), "{first}");
    assert!(first["validBefore"].as_str().is_some_and(|t| t.parse::<u64>().is_ok_and(|t| t > chain.now())) && first["validAfter"] == "0", "{first}");
    assert!(first["time"].as_u64().is_some_and(|t| t.abs_diff(wall_clock()) < 600) && first["permissionId"].is_string(), "{first}");
    assert_eq!((&first["settlement"]["success"], first.get("error"), &first["paymentId"]), (&json!(true), None, &Value::Null), "{first}");
    assert_eq!(first["signedOffer"], json!({"check": "payee", "signer": payee, "why": null, "forThisUrl": true, "signed": offer}));
    let receipt = &first["receipt"];
    assert_eq!((&receipt["check"], &receipt["signer"], &receipt["ofThisPayment"], &receipt["other"]), (&json!("payee"), &json!(payee), &json!(true), &json!([])), "{first}");
    // the receipt as it came: this account the payer, and the transaction the settlement names
    assert_eq!(receipt["signed"], first["settlement"]["extensions"]["offer-receipt"]["info"]["receipt"]);
    assert!(same_address(&receipt["signed"]["payload"]["payer"], &account) && hash(&receipt["signed"]["payload"]["transaction"]), "{first}");
    assert_eq!(receipt["signed"]["payload"]["transaction"], first["settlement"]["transaction"]);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&record).unwrap().permissions().mode() & 0o777, 0o600, "the record is its owner's alone");
    }

    // ---- signed by another key: named, and not taken for the seller's own
    let as_it_was = std::fs::read_to_string(&record).unwrap();
    let (url, _) = sells(vec![cheap.clone()], &|url| json!([seller_signs(10, &offer_payload(url, &cheap, ends))]), receipt_by(10));
    let paid = fetch(&url, &[]);
    to_payee += 10_000;
    let not_looked_up = format!("signed by another key than the payee's, {another}: whether that key signs for the seller is not looked up here");
    assert_eq!(said(&paid, "signed offer:"), [format!("{not_looked_up}, for {url:?}, valid until {ends}")], "{paid}");
    assert!(said(&paid, "receipt:")[0].starts_with(&format!("{not_looked_up}, issued at ")), "{paid}");
    // appended: the lines before it are as they were, byte for byte
    assert!(std::fs::read_to_string(&record).unwrap().starts_with(&as_it_was));
    let lines = kept(&record);
    assert_eq!((lines.len(), &lines[0]), (2, &first));
    let line = &lines[1];
    assert_eq!((&line["signedOffer"]["check"], &line["signedOffer"]["signer"]), (&json!("another key"), &json!(another)), "{line}");
    assert_eq!((&line["receipt"]["check"], &line["receipt"]["signer"], &line["receipt"]["ofThisPayment"]), (&json!("another key"), &json!(another), &json!(false)), "{line}");
    assert_eq!((&line["status"], &line["usedAtToken"]), (&json!(200), &json!(true)), "the payment is the same payment: {line}");

    // ---- a field changed after the payee signed: no longer the payee's statement
    let (url, _) = sells(
        vec![cheap.clone()],
        &|url| {
            let mut offer = seller_signs(9, &offer_payload(url, &cheap, ends));
            offer["payload"]["validUntil"] = json!(ends + 86_400);
            json!([offer])
        },
        Box::new(|url, payment, tx| {
            let mut receipt = seller_signs(9, &receipt_payload(url, payment, tx));
            receipt["payload"]["issuedAt"] = json!(receipt["payload"]["issuedAt"].as_u64().unwrap() + 1);
            Some(receipt)
        }),
    );
    let paid = fetch(&url, &[]);
    to_payee += 10_000;
    let line = kept(&record).pop().unwrap();
    for artifact in [&line["signedOffer"], &line["receipt"]] {
        let by = artifact["signer"].as_str().unwrap_or_else(|| panic!("{line}"));
        assert!(artifact["check"] == "another key" && by != payee && by != another, "{line}");
    }
    assert_eq!(line["receipt"]["ofThisPayment"], false, "{line}");
    assert!(said(&paid, "signed offer:")[0].starts_with("signed by another key than the payee's, 0x") && !paid.contains("signed by the payee"), "{paid}");

    // ---- signed by the payee, and not of this request: an offer for another URL, a receipt of another payer and a third URL
    let (elsewhere, third) = ("https://elsewhere.example/quote", "https://third.example/quote");
    let (url, _) = sells(
        vec![cheap.clone()],
        &|_| json!([seller_signs(9, &offer_payload(elsewhere, &cheap, 0))]),
        Box::new(|_, payment, tx| {
            let mut payload = receipt_payload(third, payment, tx);
            payload["payer"] = json!(FACILITATOR);
            Some(seller_signs(9, &payload))
        }),
    );
    let paid = fetch(&url, &[]);
    to_payee += 10_000;
    // an offer with no end says none
    assert_eq!(said(&paid, "signed offer:"), [format!("signed by the payee, {payee}, for {elsewhere:?} (the URL asked was {url})")], "{paid}");
    let line = kept(&record).pop().unwrap();
    assert_eq!((&line["signedOffer"]["check"], &line["signedOffer"]["forThisUrl"]), (&json!("payee"), &json!(false)), "{line}");
    assert_eq!((&line["receipt"]["check"], &line["receipt"]["ofThisPayment"]), (&json!("payee"), &json!(false)), "{line}");
    let not_this = [format!("its payer is {FACILITATOR:?}"), format!("it is for {third:?}, which is not the URL asked nor the signed offer's")];
    assert_eq!(line["receipt"]["other"], json!(not_this), "{line}");
    assert!(said(&paid, "receipt:")[0].ends_with(&format!("; not of this payment: {}", not_this.join("; "))), "{paid}");
    // a receipt for the offer's URL, where that is not the URL asked, is the payment's: a seller may sign either
    let (url, _) = sells(
        vec![cheap.clone()],
        &|_| json!([seller_signs(9, &offer_payload(elsewhere, &cheap, 0))]),
        Box::new(|_, payment, tx| Some(seller_signs(9, &receipt_payload(elsewhere, payment, tx)))),
    );
    fetch(&url, &[]);
    to_payee += 10_000;
    let line = kept(&record).pop().unwrap();
    assert_eq!((&line["signedOffer"]["forThisUrl"], &line["receipt"]["ofThisPayment"], &line["receipt"]["other"]), (&json!(false), &json!(true), &json!([])), "{line}");

    // ---- an offer that points at an option by `acceptIndex` and is of another's terms is not taken for it
    let pointing_astray = |url: &str| {
        let mut offer = seller_signs(9, &offer_payload(url, &dear, ends));
        offer["acceptIndex"] = json!(0);
        json!([offer])
    };
    let (url, _) = sells(vec![cheap.clone(), dear.clone()], &pointing_astray, no_receipt());
    let paid = fetch(&url, &[]);
    to_payee += 10_000;
    assert!(paid.contains("option 0 of 2"), "{paid}");
    assert_eq!(
        said(&paid, "signed offer:"),
        [
            "the server sent 1 signed offer(s), none of this option's terms",
            "1 offer(s) name this option by acceptIndex and are not of its terms: not taken for it"
        ],
        "{paid}"
    );
    let line = kept(&record).pop().unwrap();
    assert_eq!((&line["signedOffer"], &line["receipt"], &line["amount"]), (&Value::Null, &Value::Null, &json!("10000")), "{line}");
    assert!(said(&paid, "receipt:").is_empty(), "{paid}");
    // and it is the dear option's own, whatever index it carries
    let (url, _) = sells(vec![cheap.clone(), dear.clone()], &pointing_astray, no_receipt());
    let paid = fetch(&url, &["--option", "1"]);
    to_payee += 20_000;
    assert_eq!(said(&paid, "signed offer:"), [format!("signed by the payee, {payee}, for {url:?}, valid until {ends}")], "{paid}");
    assert_eq!(kept(&record).pop().unwrap()["amount"], "20000");

    // ---- an option whose own signed offer has ended is passed over before anything is registered
    let past = wall_clock() - 30;
    let one_ended = |url: &str| json!([seller_signs(9, &offer_payload(url, &cheap, past)), seller_signs(9, &offer_payload(url, &dear, ends))]);
    let (url, _) = sells(vec![cheap.clone(), dear.clone()], &one_ended, receipt_by(9));
    let paid = fetch(&url, &[]);
    to_payee += 20_000;
    assert!(paid.contains(&format!("x402:           passed over option 0: its signed offer ended at {past} (")), "{paid}");
    assert!(paid.contains("option 1 of 2") && paid.contains("paid content"), "{paid}");
    let line = kept(&record).pop().unwrap();
    assert_eq!((&line["option"], &line["amount"], &line["signedOffer"]["check"], &line["receipt"]["ofThisPayment"]), (&json!(1), &json!("20000"), &json!("payee"), &json!(true)), "{line}");
    let paid_so_far = kept(&record).len();
    assert!(spent(to_payee));
    // named, it is refused; and where every option's offer has ended, so is the request
    let both_ended = |url: &str| json!([seller_signs(9, &offer_payload(url, &cheap, past)), seller_signs(10, &offer_payload(url, &dear, 1))]);
    let record_arg = record.to_str().unwrap();
    for (offers, option, why) in [
        (&one_ended as &dyn Fn(&str) -> Value, Some("0"), format!("option 0, the one named, cannot be paid: its signed offer ended at {past} (")),
        (&both_ended, None, "no payment option this account can pay; nothing was registered or signed (".to_string()),
    ] {
        let (url, heard) = sells(vec![cheap.clone(), dear.clone()], offers, receipt_by(9));
        let mut args = vec!["x402", "fetch", "--agent", &cfg, "--record", record_arg];
        args.extend(option.iter().flat_map(|o| ["--option", o]));
        args.push(&url);
        let refused = chain.fails(&args);
        assert!(refused.contains(&why) && refused.contains("nothing was registered or signed"), "{refused}");
        assert_eq!(heard.lock().unwrap().iter().map(|a| a.paying).collect::<Vec<_>>(), [false], "no payment was sent");
        if option.is_none() {
            // an end is held to whoever signed the offer
            assert!(refused.contains(&format!("option 0: its signed offer ended at {past} (")) && refused.contains("option 1: its signed offer ended at 1 ("), "{refused}");
        }
    }
    assert_eq!(kept(&record).len(), paid_so_far, "a request refused before its registration writes no line");
    assert!(spent(to_payee));

    // ---- the jws format: read for its terms, its signature not checked
    let jws = |payload: &Value| {
        use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64URL;
        let header = json!({"alg": "ES256K", "kid": "did:web:seller.example#key-1"});
        json!({"format": "jws", "signature": format!("{}.{}.{}", B64URL.encode(header.to_string()), B64URL.encode(payload.to_string()), B64URL.encode([7u8; 64]))})
    };
    let (url, _) = sells(
        vec![cheap.clone()],
        &|url| json!([jws(&offer_payload(url, &cheap, ends))]),
        Box::new(move |url, payment, tx| Some(jws(&receipt_payload(url, payment, tx)))),
    );
    let paid = fetch(&url, &[]);
    to_payee += 10_000;
    assert_eq!(said(&paid, "signed offer:"), [format!("in the jws format: read, its signature not checked, for {url:?}, valid until {ends}")], "{paid}");
    assert!(said(&paid, "receipt:")[0].starts_with("in the jws format: read, its signature not checked, issued at "), "{paid}");
    let line = kept(&record).pop().unwrap();
    let unchecked = "the jws format's signature is not checked by this client";
    assert_eq!((&line["signedOffer"]["check"], &line["signedOffer"]["signer"], &line["signedOffer"]["why"]), (&json!("not checked"), &Value::Null, &json!(unchecked)), "{line}");
    assert_eq!((&line["receipt"]["check"], &line["receipt"]["ofThisPayment"], &line["receipt"]["other"]), (&json!("not checked"), &json!(false), &json!([])), "{line}");

    // ---- values that are no offers and no receipt: said, kept as they came, and the payment is the same payment
    let (url, heard) = sells(vec![cheap.clone()], &|_| json!([1, "offer", null, [], {}, {"format": "eip712"}]), Box::new(|_, _, _| Some(json!(7))));
    let paid = fetch(&url, &[]);
    to_payee += 10_000;
    assert!(paid.contains("paid content"), "{paid}");
    assert_eq!(said(&paid, "signed offer:"), ["the server sent 6 signed offer(s), none of this option's terms"], "{paid}");
    assert_eq!(said(&paid, "receipt:"), ["not valid (`format` is not a string): it states nothing"], "{paid}");
    let line = kept(&record).pop().unwrap();
    assert_eq!((&line["signedOffer"], &line["receipt"]["check"], &line["receipt"]["signed"], &line["usedAtToken"]), (&Value::Null, &json!("not valid"), &json!(7), &json!(true)), "{line}");
    assert_eq!(heard.lock().unwrap()[1].extensions, Some(json!({"offer-receipt": {"info": {"offers": [1, "offer", null, [], {}, {"format": "eip712"}]}}})));
    // and an extension of another shape altogether is nothing to read: no line of either
    for announced in [json!({"offer-receipt": 5}), json!({"offer-receipt": {"info": {"offers": "all"}}}), json!({"offer-receipt": {"offers": [offer]}})] {
        let listed = cheap.clone();
        let seller = x402_seller_announcing(chain.url.clone(), usdc.clone(), Arc::new(AtomicBool::new(true)), true, Some(announced.clone()), move |_| vec![listed.clone()]);
        let paid = fetch(&seller.0, &[]);
        to_payee += 10_000;
        assert!(paid.contains("paid content") && said(&paid, "signed offer:").is_empty() && said(&paid, "receipt:").is_empty(), "{announced}: {paid}");
        assert_eq!(seller.1.lock().unwrap()[1].extensions, Some(announced));
        let line = kept(&record).pop().unwrap();
        assert_eq!((&line["signedOffer"], &line["receipt"], &line["status"]), (&Value::Null, &Value::Null, &json!(200)), "{line}");
    }
    assert_eq!(balance(&payee), U256::from(to_payee));
    assert!(spent(to_payee));

    // ---- a record that cannot be opened stops the command before the registration
    let paid_so_far = kept(&record).len();
    let no_folder = chain.dir.join("no-such-folder").join("payments.jsonl");
    for unusable in [no_folder.as_path(), chain.dir.as_path()] {
        let (url, heard) = sells(vec![cheap.clone()], &|url| json!([seller_signs(9, &offer_payload(url, &cheap, ends))]), receipt_by(9));
        let refused = chain.fails(&["x402", "fetch", "--agent", &cfg, "--record", unusable.to_str().unwrap(), &url]);
        assert!(refused.contains(&format!("the record {} cannot be opened to append to; nothing was registered or signed", unusable.display())), "{refused}");
        assert!(!refused.contains("registered:") && !refused.contains("userOpHash"), "{refused}");
        assert_eq!(heard.lock().unwrap().iter().map(|a| a.paying).collect::<Vec<_>>(), [false], "no payment was sent");
    }
    assert!(!no_folder.exists() && spent(to_payee) && kept(&record).len() == paid_so_far);

    // ---- a payment whose request fails after its registration has its line all the same
    let not_settling = x402_server_not_settling(usdc.clone(), 30_000, Arc::new(std::sync::Mutex::new(None)), None);
    let out = chain.fails(&["x402", "fetch", "--agent", &cfg, "--record", record_arg, &not_settling]);
    booked += 30_000;
    let line = kept(&record).pop().unwrap();
    assert!(out.contains("registered:") && hash(&line["registration"]["tx"]), "{out}");
    assert_eq!((&line["status"], &line["usedAtToken"], &line["settlement"], &line["amount"], line.get("error")), (&json!(402), &json!(false), &Value::Null, &json!("30000"), None), "{line}");
    assert!(same_address(&line["payee"], PAYEE), "{line}");
    let hanging_up = x402_server_hanging_up(usdc.clone(), payee.clone(), 40_000);
    let out = chain.fails(&["x402", "fetch", "--agent", &cfg, "--record", record_arg, &hanging_up]);
    booked += 40_000;
    let line = kept(&record).pop().unwrap();
    assert!(out.contains("with the payment registered in tx"), "{out}");
    let error = line["error"].as_str().unwrap_or_else(|| panic!("no error in {line}"));
    assert!(error.contains(&format!("with the payment registered in tx {}", line["registration"]["tx"].as_str().unwrap())), "{line}");
    assert_eq!((&line["amount"], line.get("status"), line.get("usedAtToken"), &line["url"]), (&json!("40000"), None, None, &json!(hanging_up)), "{line}");
    assert_eq!(kept(&record).len(), paid_so_far + 2);
    assert!(spent(to_payee + booked));

    // ---- #680: the error's text is kept without the node's URL and without a part of it that can be a key.
    // A node whose URL carries one in its path and one in its query, and that hangs up on the account's
    // signature check (isValidSignature, 0x1626ba7e), which comes after the registration: the HTTP
    // client's error names the URL it asked
    let (in_path, in_query) = ("pathpart0123456789abcdef", "QUERYPART42");
    let upstream = chain.url.clone();
    let hanging_node = http_stub(move |body| {
        let request: Value = serde_json::from_str(body).unwrap_or(Value::Null);
        let call = &request["params"][0];
        let data = call["input"].as_str().or(call["data"].as_str()).unwrap_or_default();
        if request["method"] == "eth_call" && data.starts_with("0x1626ba7e") {
            // nothing written: the connection closes with no answer
            return Some(String::new());
        }
        let answer = http_post(&upstream, body);
        Some(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}", answer.len()))
    });
    let keyed_node = format!("{hanging_node}/v2/{in_path}?project={in_query}");
    let listed = cheap.clone();
    let (url, _) = x402_seller(chain.url.clone(), usdc.clone(), Arc::new(AtomicBool::new(true)), true, move |_| vec![listed.clone()]);
    let out = chain.output_through(&keyed_node, &["x402", "fetch", "--agent", &cfg, "--record", record_arg, &url]);
    booked += 10_000;
    // the owner's terminal has the error as it came: the line below was made from a text that named the URL
    let on_terminal = String::from_utf8_lossy(&out.stderr).to_string();
    assert!(!out.status.success() && on_terminal.contains(&keyed_node) && on_terminal.contains("the payment is registered in tx"), "{on_terminal}");
    let line = kept(&record).pop().unwrap();
    let error = line["error"].as_str().unwrap_or_else(|| panic!("no error in {line}"));
    assert!(error.contains("(<redacted>)"), "{line}");
    assert!(error.contains(&format!("the payment is registered in tx {}", line["registration"]["tx"].as_str().unwrap())), "{line}");
    let whole_line = line.to_string();
    assert!(!whole_line.contains(in_path) && !whole_line.contains(in_query) && !whole_line.contains(&keyed_node), "{line}");
    assert_eq!((&line["amount"], &line["url"], kept(&record).len()), (&json!("10000"), &json!(url), paid_so_far + 3), "{line}");
    assert!(spent(to_payee + booked));

    // ---- the MCP server: the same checks in the tool's result, in this server's words, and the same record
    let mcp_record = chain.dir.join("mcp-payments.jsonl");
    let mut mcp = Mcp::start(&chain, &cfg, None, &["--allow-private-urls", "--x402-record", mcp_record.to_str().unwrap()]);
    mcp.init();
    assert!(mcp_record.exists() && kept(&mcp_record).is_empty(), "opened when the server starts");
    let (url, _) = sells(vec![cheap.clone()], &|url| json!([seller_signs(9, &offer_payload(url, &cheap, ends))]), receipt_by(9));
    let result: Value = serde_json::from_str(&mcp.ok("pay_x402", json!({"url": url, "max_amount": "10000"}))).unwrap();
    to_payee += 10_000;
    assert_eq!(result["signedOffer"], json!({"check": "payee", "signer": payee, "forThisUrl": true, "validUntil": ends}), "{result}");
    assert_eq!(result["receipt"], json!({"check": "payee", "signer": payee, "ofThisPayment": true}), "{result}");
    assert_eq!((&result["fromServer"]["status"], &result["usedAtToken"]), (&json!(200), &json!(true)), "{result}");
    // the receipt as it came is the server's, under what the server sent
    assert_eq!(result["fromServer"]["settlement"]["extensions"]["offer-receipt"]["info"]["receipt"]["payload"]["transaction"], result["fromServer"]["settlement"]["transaction"]);
    let (url, _) = sells(vec![cheap.clone()], &|_| json!([seller_signs(10, &offer_payload(elsewhere, &cheap, 0))]), receipt_by(10));
    let result: Value = serde_json::from_str(&mcp.ok("pay_x402", json!({"url": url, "max_amount": "10000"}))).unwrap();
    to_payee += 10_000;
    assert_eq!(result["signedOffer"], json!({"check": "another key", "signer": another, "forThisUrl": false, "validUntil": 0}), "{result}");
    assert_eq!(result["receipt"], json!({"check": "another key", "signer": another, "ofThisPayment": false}), "{result}");
    let listed = cheap.clone();
    let (url, _) = x402_seller(chain.url.clone(), usdc.clone(), Arc::new(AtomicBool::new(true)), true, move |_| vec![listed.clone()]);
    let result: Value = serde_json::from_str(&mcp.ok("pay_x402", json!({"url": url, "max_amount": "10000"}))).unwrap();
    to_payee += 10_000;
    assert_eq!((&result["signedOffer"], &result["receipt"]), (&Value::Null, &Value::Null), "{result}");
    let lines = kept(&mcp_record);
    assert_eq!(lines.iter().map(|l| l["signedOffer"]["check"].clone()).collect::<Vec<_>>(), [json!("payee"), json!("another key"), Value::Null], "{lines:?}");
    assert!(lines.iter().all(|l| l["status"] == 200 && l["usedAtToken"] == true && same_address(&l["account"], &account)), "{lines:?}");
    // a record that cannot be opened stops the server where its user sees it: at the start
    let refused = chain.fails(&["mcp", "--agent", &cfg, "--x402-record", no_folder.to_str().unwrap()]);
    assert!(refused.contains(&format!("the record {} cannot be opened to append to", no_folder.display())), "{refused}");
    // #680 through the tool. Here the provider's own error names the key, a part of the RPC URL's path, and
    // the whole URL is not in the text: out of the tool's result, as before, and out of the record's line
    let key_in_path = "keyinpath0123456789abcdef";
    let naming_node = node_with(&chain, move |request| {
        let call = &request["params"][0];
        let data = call["input"].as_str().or(call["data"].as_str()).unwrap_or_default();
        (request["method"] == "eth_call" && data.starts_with("0x1626ba7e"))
            .then(|| json!({"error": {"code": -32000, "message": format!("invalid key {key_in_path}")}}))
    });
    let keyed_env = chain.dir.join("keyed.env");
    std::fs::write(&keyed_env, format!("RPC_URL={naming_node}/v3/{key_in_path}\nGAS_WALLET_KEYFILE={}\n", chain.dir.join("gas.key").display())).unwrap();
    let mut keyed = Mcp::start(&chain, &cfg, Some(&keyed_env), &["--allow-private-urls", "--x402-record", mcp_record.to_str().unwrap()]);
    keyed.init();
    let listed = cheap.clone();
    let (url, _) = x402_seller(chain.url.clone(), usdc.clone(), Arc::new(AtomicBool::new(true)), true, move |_| vec![listed.clone()]);
    let failed = keyed.fails("pay_x402", json!({"url": url, "max_amount": "10000"}));
    booked += 10_000;
    assert!(failed.contains("invalid key <redacted>") && !failed.contains(key_in_path), "{failed}");
    let lines = kept(&mcp_record);
    let line = lines.last().unwrap();
    let error = line["error"].as_str().unwrap_or_else(|| panic!("no error in {line}"));
    assert!(error.contains("invalid key <redacted>") && error.contains("the payment is registered in tx"), "{line}");
    assert!(lines.len() == 4 && !line.to_string().contains(key_in_path), "{lines:?}");

    // ---- no artifact moved anything: each payment was its option's price, to its option's payee
    assert_eq!(balance(&payee), U256::from(to_payee));
    assert_eq!(balance(PAYEE), U256::ZERO);
    assert_eq!(balance(&account), U256::from(10_000_000 - to_payee));
    assert!(spent(to_payee + booked));
}

mod payments_666 {
    alloy::sol! {
        function cancelAuthorization(address authorizer, bytes32 nonce) external;
        function x402Authorize(address token, address from, address to, uint256 value, uint256 validAfter, uint256 validBefore, bytes32 nonce) external;
    }

    /// A number as a node writes it, in hexadecimal; none of a block's tag or anything else.
    pub fn hex_number(n: &serde_json::Value) -> Option<u64> {
        u64::from_str_radix(n.as_str()?.strip_prefix("0x")?, 16).ok()
    }

    pub fn number(n: &serde_json::Value) -> u64 {
        hex_number(n).unwrap_or_else(|| panic!("{n} is no number of a node's"))
    }
}

/// #666: `x402 payments` lists the account's x402 registrations from the chain, each in its
/// state and with the transaction of that state, and sends nothing. One account, two
/// permissions, two tokens: one that says which transaction marked a nonce (USDC's two events)
/// and one that emits nothing. A payment settled at each token; one registered and left to
/// expire; one reclaimed; one of the second permission, still live; one cancelled at the token;
/// and two events of the policy that no operation carried, which booked nothing. Held to the
/// chain's own numbers: each transaction named is the one the settlement, the reclaim or the
/// cancellation was sent in, and what the list counts as charged is what the policy says each
/// permission spent. The same list from the other permission's config, from a later block, as
/// CSV, through a node that answers `eth_getLogs` for 64 blocks at most, and joined with the
/// record `x402 fetch --record` wrote.
#[test]
fn x402_payments_are_listed_from_the_chain_each_in_its_state() {
    use payments_666::*;
    let chain = chain_or_skip!("x402-payments");
    let (owner, agent, second_agent) = (key(1), key(2), key(3));
    let counter = chain.addr("demoCounter");
    let policy = chain.addr("agentPolicy");
    let until = far_future(&chain);
    let deploy = |code: &str| {
        let made = chain.send_from(FACILITATOR, None, hex::decode(chain.code[code].as_str().unwrap().trim_start_matches("0x")).unwrap());
        made["contractAddress"].as_str().unwrap().to_string()
    };
    let (saying, silent) = (deploy("usdcEventsStandInInitCode"), deploy("mockUsdcInitCode"));
    let tokens = json!([
        {"token": saying, "maxPerOp": "1000000", "budget": "5000000", "x402": true, "payees": [PAYEE]},
        {"token": silent, "maxPerOp": "1000000", "budget": "5000000", "x402": true, "payees": [PAYEE]},
    ]);
    const FIRST: &str = "0x74657331";
    const SECOND: &str = "0x326e6421";
    let cfg_for = |name: &str, agent: &Key, permission: &str, account: Option<String>| {
        chain.config(
            name,
            &Cfg {
                permission,
                allow: vec![(counter.clone(), INCREMENT), (policy.clone(), X402_AUTHORIZE), (policy.clone(), X402_RECLAIM)],
                account,
                tokens: tokens.clone(),
                ..base_cfg(&owner, agent, &counter, until)
            },
        )
    };
    let account = chain.deploy(&cfg_for("agent.json", &agent, FIRST, None));
    let cfg = cfg_for("pinned.json", &agent, FIRST, Some(account.clone()));
    for token in [&saying, &silent] {
        chain.send_from(FACILITATOR, Some(token), mintCall { to: account.parse().unwrap(), amount: U256::from(10_000_000u64) }.abi_encode());
    }
    let latest = || number(&chain.rpc("eth_blockNumber", json!([])));
    let json_of = |out: &Output| -> Value {
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("stdout is not one JSON object ({e}): {}", String::from_utf8_lossy(&out.stdout)))
    };
    let listed = |cfg: &str, more: &[&str]| json_of(&chain.cli(&[&["x402", "payments", "--agent", cfg, "--json"], more].concat()));
    let same = |a: &str, b: &str| a.eq_ignore_ascii_case(b);

    // nothing registered yet: an empty list that says which blocks it looked at, and how to look further
    let nothing = chain.ok(&["x402", "payments", "--agent", &cfg]);
    assert!(nothing.to_lowercase().contains(&format!("0 x402 registration(s) of {} at the policy {}, looking at blocks 0 to ", account.to_lowercase(), policy.to_lowercase())), "{nothing}");
    assert!(nothing.contains("(the last 50000; an older registration needs --from-block)") && !nothing.contains("sum:"), "{nothing}");
    let empty = listed(&cfg, &[]);
    assert_eq!((&empty["payments"], &empty["sums"], &empty["record"]), (&json!([]), &json!([]), &Value::Null), "{empty}");
    assert_eq!((empty["blocks"]["from"].as_u64(), empty["blocks"]["to"].as_u64(), empty["chainId"].as_u64()), (Some(0), Some(latest()), Some(31337)));

    let record = chain.dir.join("payments.jsonl");
    let record = record.to_str().unwrap();
    let (paying, never) = (Arc::new(AtomicBool::new(true)), Arc::new(AtomicBool::new(false)));
    let seller = |token: &String, amount: u64, settles: &Arc<AtomicBool>, lifetime: u64| x402_server(chain.url.clone(), token.clone(), amount, settles.clone(), lifetime);
    let recorded = || -> Vec<Value> { std::fs::read_to_string(record).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect() };

    // 100000: paid at the token that says so; 200000: paid at the one that says nothing
    let url_paid = seller(&saying, 100_000, &paying, 60);
    assert!(chain.ok(&["x402", "fetch", "--agent", &cfg, &url_paid, "--record", record]).contains("paid content"));
    assert!(chain.ok(&["x402", "fetch", "--agent", &cfg, &seller(&silent, 200_000, &paying, 60), "--record", record]).contains("paid content"));
    // blocks between, so that a node with a range limit reads the list in several ranges
    chain.rpc("anvil_mine", json!(["0x60"]));
    // 300000 and 400000: registered, never settled, a minute to live
    chain.fails(&["x402", "fetch", "--agent", &cfg, &seller(&saying, 300_000, &never, 60), "--record", record]);
    let left = chain.fails(&["x402", "fetch", "--agent", &cfg, &seller(&saying, 400_000, &never, 60), "--record", record]);
    let registered_in = |said: &str| said.split("registered:     tx ").nth(1).and_then(|r| r.split("(block ").nth(1)).and_then(|r| r.split(')').next()).unwrap().to_string();
    let from_400 = registered_in(&left);
    chain.advance(400);
    // ... and only the later one reclaimed: the reclaim looks from its block on
    let reclaimed = chain.ok(&["x402", "reclaim", "--agent", &cfg, "--from-block", &from_400]);
    assert!(reclaimed.contains("reclaimed 1 expired"), "{reclaimed}");
    let reclaim_tx = reclaimed.split(" — tx ").nth(1).and_then(|r| r.split_whitespace().next()).unwrap().to_string();
    chain.rpc("anvil_mine", json!(["0x60"]));
    // 500000: registered under a second permission of the same account, an hour to live
    let cfg_second = cfg_for("second.json", &second_agent, SECOND, Some(account.clone()));
    chain.ok(&["permission", "add", "--agent", &cfg_second]);
    chain.fails(&["x402", "fetch", "--agent", &cfg_second, &seller(&saying, 500_000, &never, 3600), "--record", record]);
    // 600000: registered, then cancelled at the token
    chain.fails(&["x402", "fetch", "--agent", &cfg, &seller(&saying, 600_000, &never, 3600), "--record", record]);
    let lines = recorded();
    assert_eq!(lines.len(), 6, "a line for each payment registered");
    let cancelled_nonce: B256 = lines[5]["nonce"].as_str().unwrap().parse().unwrap();
    let cancel = chain.send_from(FACILITATOR, Some(&saying), cancelAuthorizationCall { authorizer: account.parse().unwrap(), nonce: cancelled_nonce }.abi_encode());
    // 700000 and 800000: the policy's event from a call of the account that no operation carried,
    // one still within its time and one past it. Validation never saw either: nothing is booked
    chain.rpc("anvil_impersonateAccount", json!([account]));
    for (value, valid_before, nonce) in [(700_000u64, chain.now() + 3600, 0x71u8), (800_000, 1, 0x72)] {
        let call = x402AuthorizeCall {
            token: saying.parse().unwrap(),
            from: account.parse().unwrap(),
            to: PAYEE.parse().unwrap(),
            value: U256::from(value),
            validAfter: U256::ZERO,
            validBefore: U256::from(valid_before),
            nonce: B256::repeat_byte(nonce),
        };
        chain.send_from(&account, Some(&policy), call.abi_encode());
    }
    chain.rpc("anvil_stopImpersonatingAccount", json!([account]));

    // the list, with the record
    let all = listed(&cfg, &["--from-block", "0", "--record", record]);
    let payments = all["payments"].as_array().unwrap();
    assert_eq!(payments.len(), 8, "{all}");
    let row = |amount: &str| payments.iter().find(|p| p["amount"] == amount).unwrap_or_else(|| panic!("no payment of {amount} in {all}"));
    let of = |amount: &str| lines.iter().find(|l| l["amount"] == amount).unwrap();
    for (amount, token, state, permission) in [
        ("100000", &saying, "settled", Some(FIRST)),
        ("200000", &silent, "settled", Some(FIRST)),
        ("300000", &saying, "expired", Some(FIRST)),
        ("400000", &saying, "reclaimed", Some(FIRST)),
        ("500000", &saying, "booked", Some(SECOND)),
        ("600000", &saying, "cancelled", Some(FIRST)),
        ("700000", &saying, "not booked", None),
        ("800000", &saying, "not booked", None),
    ] {
        let p = row(amount);
        assert_eq!(p["state"], state, "{amount}: {p}");
        assert!(same(p["token"].as_str().unwrap(), token) && same(p["payee"].as_str().unwrap(), PAYEE), "{p}");
        assert_eq!(p["permission"].as_str(), permission, "{amount}: {p}");
        // the registration's transaction, block and time are the chain's
        let tx = chain.rpc("eth_getTransactionReceipt", json!([p["registration"]["tx"]]));
        assert_eq!(number(&tx["blockNumber"]), p["registration"]["block"].as_u64().unwrap(), "{p}");
        let block = chain.rpc("eth_getBlockByNumber", json!([tx["blockNumber"], false]));
        assert_eq!(number(&block["timestamp"]), p["registration"]["time"].as_u64().unwrap(), "{p}");
        // joined with its line of the record by token and nonce: the URL asked, the registration the CLI saw
        if permission.is_some() {
            let line = of(amount);
            assert_eq!(&p["record"], line, "{amount}");
            assert_eq!((&p["nonce"], &p["validBefore"], &p["registration"]["tx"]), (&line["nonce"], &line["validBefore"], &line["registration"]["tx"]), "{p}");
            assert!(p["record"]["url"].as_str().unwrap().starts_with("http://127.0.0.1:"), "{p}");
        } else {
            assert_eq!(p["record"], Value::Null, "{p}");
        }
    }
    // each state's transaction is the one it happened in
    assert_eq!(row("100000")["stateTx"], of("100000")["settlement"]["transaction"], "the transaction the seller's facilitator sent");
    assert_eq!(row("100000")["note"], Value::Null);
    assert_eq!(row("200000")["stateTx"], Value::Null, "a token that emits nothing names no transaction");
    assert!(row("200000")["note"].as_str().unwrap().starts_with("the token named no transaction for it in the blocks looked at"), "{}", row("200000"));
    assert!(same(row("400000")["stateTx"].as_str().unwrap(), &reclaim_tx), "{} is not the reclaim {reclaim_tx}", row("400000"));
    assert_eq!(row("600000")["stateTx"], cancel["transactionHash"], "the cancellation");
    for none in ["300000", "500000", "700000", "800000"] {
        assert_eq!((&row(none)["stateTx"], &row(none)["note"]), (&Value::Null, &Value::Null), "{}", row(none));
    }
    // the order is the chain's
    let blocks: Vec<u64> = payments.iter().map(|p| p["registration"]["block"].as_u64().unwrap()).collect();
    assert!(blocks.windows(2).all(|w| w[0] < w[1]), "{blocks:?}");
    // the sums, by token and state; the blocks looked at; the chain's time; all of the record joined
    let sum = |token: &String, state: &str| {
        let s = all["sums"].as_array().unwrap().iter().find(|s| same(s["token"].as_str().unwrap(), token) && s["state"] == state);
        s.map(|s| (s["count"].as_u64().unwrap(), s["amount"].as_str().unwrap().to_string()))
    };
    for (token, state, count, amount) in [
        (&saying, "settled", 1, "100000"),
        (&silent, "settled", 1, "200000"),
        (&saying, "expired", 1, "300000"),
        (&saying, "reclaimed", 1, "400000"),
        (&saying, "booked", 1, "500000"),
        (&saying, "cancelled", 1, "600000"),
        (&saying, "not booked", 2, "1500000"),
    ] {
        assert_eq!(sum(token, state), Some((count, amount.to_string())), "{state} of {token}: {}", all["sums"]);
    }
    assert_eq!(all["sums"].as_array().unwrap().len(), 7, "{}", all["sums"]);
    assert_eq!((all["blocks"]["from"].as_u64(), all["blocks"]["to"].as_u64(), all["chainTime"].as_u64()), (Some(0), Some(latest()), Some(chain.now())));
    assert!(same(all["account"].as_str().unwrap(), &account) && same(all["policy"].as_str().unwrap(), &policy), "{all}");
    assert_eq!(all["record"], json!({"linesNotRead": 0, "noRegistration": []}));
    // what the list counts as charged is what the policy says each permission spent: settled,
    // cancelled, expired and booked stay charged; the reclaimed one came back; the two that no
    // operation carried were never charged
    let spent = |cfg: &str| chain.ok(&["permission", "show", "--agent", cfg]);
    assert!(spent(&cfg).contains("5000000 budget (spent 1000000)") && spent(&cfg).contains("5000000 budget (spent 200000)"), "{}", spent(&cfg));
    assert!(spent(&cfg_second).contains("5000000 budget (spent 500000)") && spent(&cfg_second).contains("5000000 budget (spent 0)"), "{}", spent(&cfg_second));
    // and the list moved nothing: the same block as before it
    let before = latest();
    listed(&cfg, &["--from-block", "0"]);
    assert_eq!(latest(), before, "a list sends nothing");

    // the list is the account's: the same from the other permission's config, record aside
    let without = |v: &Value| -> Vec<Value> {
        v["payments"].as_array().unwrap().iter().cloned().map(|mut p| { p["record"] = Value::Null; p }).collect()
    };
    assert_eq!(without(&listed(&cfg_second, &["--from-block", "0"])), without(&all));
    assert_eq!(without(&listed(&cfg, &[])), without(&all), "the default window reaches block 0 on this chain");

    // as text: a line a registration, its state in front, then the sums and the blocks
    let text = chain.cli(&["x402", "payments", "--agent", &cfg, "--from-block", "0", "--record", record]);
    let text = String::from_utf8_lossy(&text.stdout).into_owned();
    for (label, times) in [("settled:        ", 2), ("expired:        ", 1), ("reclaimed:      ", 1), ("booked:         ", 1), ("cancelled:      ", 1), ("not booked:     ", 2), ("sum:            ", 7)] {
        assert_eq!(text.lines().filter(|l| l.starts_with(label)).count(), times, "{label:?} in\n{text}");
    }
    let paid = text.lines().find(|l| l.starts_with("settled:        100000 of ")).unwrap();
    assert!(paid.contains(&format!(", permission {FIRST}; registered in tx 0x")) && paid.contains("; used at the token in tx 0x") && paid.contains(&format!("; asked at {url_paid:?}")), "{paid}");
    let live = text.lines().find(|l| l.starts_with("booked:         500000 of ")).unwrap();
    assert!(live.contains(&format!(", permission {SECOND}; ")) && live.contains("; not used: it may settle until the chain's time passes its end"), "{live}");
    let unowned = text.lines().find(|l| l.starts_with("not booked:     800000 of ")).unwrap();
    assert!(unowned.contains(", no permission; ") && unowned.ends_with("the mandate booked nothing for it"), "{unowned}");
    assert!(text.lines().any(|l| l.starts_with("sum:            not booked: 2 of ") && l.ends_with(", 1500000 in all")), "{text}");
    let last = text.lines().last().unwrap();
    assert!(last.starts_with("8 x402 registration(s) of ") && last.ends_with(&format!(", looking at blocks 0 to {}", latest())), "{last}");

    // as CSV: the rows alone on stdout, a header first; the sums and the blocks on stderr
    let csv = chain.cli(&["x402", "payments", "--agent", &cfg, "--from-block", "0", "--record", record, "--csv"]);
    let (rows, beside) = (String::from_utf8_lossy(&csv.stdout).into_owned(), String::from_utf8_lossy(&csv.stderr).into_owned());
    assert!(csv.status.success(), "{beside}");
    let rows: Vec<&str> = rows.lines().collect();
    assert_eq!(rows.len(), 9, "{rows:?}");
    assert_eq!(rows[0], "state,token,payee,amount,nonce,validAfter,validBefore,permission,registeredTx,registeredBlock,registeredTime,stateTx,url,paymentId,receipt,note");
    let fields: Vec<&str> = rows[1].split(',').collect();
    assert_eq!((fields[0], fields[3], fields[7], fields[12]), ("settled", "100000", FIRST, url_paid.as_str()), "{}", rows[1]);
    assert!(same(fields[11], of("100000")["settlement"]["transaction"].as_str().unwrap()), "{}", rows[1]);
    assert!(rows[8].starts_with("not booked,") && rows[8].contains(",800000,"), "{}", rows[8]);
    assert!(beside.contains("sum:            settled: 1 of ") && beside.contains("8 x402 registration(s) of "), "{beside}");
    // one form at a time
    let both = chain.fails(&["x402", "payments", "--agent", &cfg, "--json", "--csv"]);
    assert!(both.contains("cannot be used with"), "{both}");

    // from a later block: what was registered before it is not listed, and a reclaim of one of
    // those is nobody's in the list
    let later = (from_400.parse::<u64>().unwrap() + 1).to_string();
    let since = listed(&cfg, &["--from-block", &later]);
    let amounts: Vec<&str> = since["payments"].as_array().unwrap().iter().map(|p| p["amount"].as_str().unwrap()).collect();
    assert_eq!(amounts, ["500000", "600000", "700000", "800000"], "{since}");
    assert_eq!(since["blocks"]["from"].as_u64(), later.parse().ok());
    let said = chain.ok(&["x402", "payments", "--agent", &cfg, "--from-block", &later]);
    assert!(!said.contains("an older registration needs --from-block"), "{said}");

    // a node that answers eth_getLogs for 64 blocks at most: the same list, read in ranges
    let ranges = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let read = ranges.clone();
    let limited = node_with(&chain, move |request| {
        if request["method"] != "eth_getLogs" {
            return None;
        }
        // a range asked by a block's tag or hash is the chain's to answer
        let (Some(from), Some(to)) = (hex_number(&request["params"][0]["fromBlock"]), hex_number(&request["params"][0]["toBlock"])) else { return None };
        if to - from + 1 > 64 {
            return Some(json!({"error": {"code": -32602, "message": "query exceeds max block range 64"}}));
        }
        read.fetch_add(1, Ordering::SeqCst);
        None
    });
    let through = chain.output_through(&limited, &["x402", "payments", "--agent", &cfg, "--from-block", "0", "--record", record, "--json"]);
    assert_eq!(json_of(&through)["payments"], all["payments"], "the same list through a node with a range limit");
    let noted = String::from_utf8_lossy(&through.stderr).into_owned();
    assert!(noted.contains("payments:       this node answers eth_getLogs for at most 50 blocks a request; read in ranges of 50"), "{noted}");
    assert!(ranges.load(Ordering::SeqCst) as u64 >= 2 * (latest() / 50), "{} ranges for {} blocks, twice over", ranges.load(Ordering::SeqCst), latest());

    // a node that adds logs nobody emitted to its answers: an `AuthorizationUsed` of another
    // authorizer for the nonce the silent token used, and one of this account from a contract
    // that is no token of the list; a cancellation of the paid nonce after its payment; a
    // registration of this account from a contract that is not the policy, and one from the
    // policy of another account. None of them is this account's record: the same list
    let topic = |event: &str| alloy::primitives::keccak256(event).to_string();
    let (used, canceled) = (topic("AuthorizationUsed(address,bytes32)"), topic("AuthorizationCanceled(address,bytes32)"));
    let authorized = topic("X402Authorized(address,address,address,uint256,uint256,uint256,bytes32)");
    let word = |address: &str| format!("0x{}{}", "0".repeat(24), address.trim_start_matches("0x").to_lowercase());
    let at = latest();
    let forged = |address: &str, topics: Vec<String>, data: Vec<u8>, tx: u8| {
        json!({"address": address, "topics": topics, "data": Bytes::from(data).to_string(), "blockNumber": format!("0x{at:x}"),
               "blockHash": B256::repeat_byte(0xb1), "transactionHash": B256::repeat_byte(tx), "transactionIndex": "0x0",
               "logIndex": format!("0x{tx:x}"), "removed": false})
    };
    let terms = |value: u64, nonce: u8| (U256::from(value), U256::ZERO, U256::from(u64::MAX), B256::repeat_byte(nonce)).abi_encode();
    let (nonce_100, nonce_200) = (of("100000")["nonce"].as_str().unwrap().to_string(), of("200000")["nonce"].as_str().unwrap().to_string());
    let of_tokens = vec![
        forged(&silent, vec![used.clone(), word(PAYEE), nonce_200.clone()], vec![], 0xf1),
        forged(PAYEE, vec![used.clone(), word(&account), nonce_200], vec![], 0xf2),
        forged(&saying, vec![canceled, word(&account), nonce_100], vec![], 0xf5),
    ];
    let of_policy = vec![
        forged(PAYEE, vec![authorized.clone(), word(&account), word(&saying), word(PAYEE)], terms(900_000, 0x73), 0xf3),
        forged(&policy, vec![authorized.clone(), word(PAYEE), word(&saying), word(PAYEE)], terms(950_000, 0x74), 0xf4),
    ];
    let (added, upstream) = (Arc::new(std::sync::atomic::AtomicUsize::new(0)), chain.url.clone());
    let adds = added.clone();
    let lying = node_with(&chain, move |request| {
        let asked = &request["params"][0];
        if request["method"] != "eth_getLogs" || hex_number(&asked["toBlock"]) != Some(at) {
            return None;
        }
        let events = asked["topics"][0].as_array()?;
        let more = if events.contains(&json!(authorized)) { &of_policy } else if events.contains(&json!(used)) { &of_tokens } else { return None };
        let mut answer: Value = serde_json::from_str(&http_post(&upstream, &request.to_string())).unwrap();
        answer["result"].as_array_mut()?.extend(more.iter().cloned());
        adds.fetch_add(more.len(), Ordering::SeqCst);
        Some(json!({"result": answer["result"]}))
    });
    let lied_to = chain.output_through(&lying, &["x402", "payments", "--agent", &cfg, "--from-block", "0", "--record", record, "--json"]);
    assert_eq!(json_of(&lied_to)["payments"], all["payments"], "logs nobody emitted are in the list");
    assert_eq!(added.load(Ordering::SeqCst), 5, "the node added its logs to both of the list's reads");

    // the list follows the chain. First the expired registration's own terms once more, in an
    // event that no operation carried: nothing is booked for it. Then the reclaim: it returns what
    // was booked, so it is the registration's, with its transaction, and the later event keeps none
    let ended = of("300000");
    let again = x402AuthorizeCall {
        token: saying.parse().unwrap(),
        from: account.parse().unwrap(),
        to: PAYEE.parse().unwrap(),
        value: U256::from(300_000u64),
        validAfter: ended["validAfter"].as_str().unwrap().parse().unwrap(),
        validBefore: ended["validBefore"].as_str().unwrap().parse().unwrap(),
        nonce: ended["nonce"].as_str().unwrap().parse().unwrap(),
    };
    chain.rpc("anvil_impersonateAccount", json!([account]));
    chain.send_from(&account, Some(&policy), again.abi_encode());
    chain.rpc("anvil_stopImpersonatingAccount", json!([account]));
    let reclaimed = chain.ok(&["x402", "reclaim", "--agent", &cfg, "--from-block", "0"]);
    assert!(reclaimed.contains("reclaimed 1 expired"), "{reclaimed}");
    let second_reclaim = reclaimed.split(" — tx ").nth(1).and_then(|r| r.split_whitespace().next()).unwrap().to_string();
    let after = listed(&cfg, &["--from-block", "0"]);
    let of_these_terms: Vec<&Value> = after["payments"].as_array().unwrap().iter().filter(|p| p["amount"] == "300000").collect();
    assert_eq!(of_these_terms.len(), 2, "{after}");
    let (was_expired, never_booked) = (of_these_terms[0], of_these_terms[1]);
    assert!(was_expired["state"] == "reclaimed" && same(was_expired["stateTx"].as_str().unwrap(), &second_reclaim) && was_expired["permission"] == FIRST, "{was_expired}");
    assert_eq!((&never_booked["state"], &never_booked["stateTx"], &never_booked["permission"]), (&json!("not booked"), &Value::Null, &Value::Null), "{never_booked}");
    let still = after["payments"].as_array().unwrap().iter().find(|p| p["amount"] == "400000").unwrap();
    assert!(same(still["stateTx"].as_str().unwrap(), &reclaim_tx), "each reclaim with its own registration: {still}");
    assert!(spent(&cfg).contains("5000000 budget (spent 700000)"), "{}", spent(&cfg));

    // a record with lines that are no payment's, a line of this account for a nonce never
    // registered, and a line of another account: counted, said, and the list is the same
    let stray = json!({"account": account, "chainId": 31337, "token": saying, "nonce": B256::repeat_byte(0x99).to_string(), "url": "http://nowhere.example/"});
    let others = json!({"account": PAYEE, "chainId": 31337, "token": saying, "nonce": lines[0]["nonce"], "url": "http://another.example/"});
    let mut file = std::fs::OpenOptions::new().append(true).open(record).unwrap();
    writeln!(file, "not a line of the record\n{stray}\n\n{others}").unwrap();
    let with_more = listed(&cfg, &["--from-block", "0", "--record", record]);
    assert_eq!(with_more["record"], json!({"linesNotRead": 1, "noRegistration": [stray]}), "{}", with_more["record"]);
    assert_eq!(with_more["payments"].as_array().unwrap().iter().find(|p| p["amount"] == "100000").unwrap()["record"], lines[0], "another account's line is not this payment's");
    let said = chain.ok(&["x402", "payments", "--agent", &cfg, "--from-block", "0", "--record", record]);
    assert!(said.contains("record:         1 line(s) of the record are not a payment's line and were not read"), "{said}");
    assert!(said.contains("record:         1 line(s) of this account in the record name no registration in the blocks looked at"), "{said}");
    // a record that cannot be read is said, and no list is given in its place
    let missing = chain.dir.join("no-such-record.jsonl");
    let refused = chain.cli(&["x402", "payments", "--agent", &cfg, "--from-block", "0", "--record", missing.to_str().unwrap()]);
    assert!(!refused.status.success() && refused.stdout.is_empty(), "{}", String::from_utf8_lossy(&refused.stdout));
    assert!(String::from_utf8_lossy(&refused.stderr).contains("no-such-record.jsonl cannot be read"), "{}", String::from_utf8_lossy(&refused.stderr));
}

/// An option above the mandate's cap per operation for its token is passed over by name, before
/// anything is registered, and the choice goes on among the rest (an external conformance check
/// of the x402 client, C2). Before, the cheapest rule took the token of the first option the
/// account could pay, so an option over that token's cap was chosen and refused on chain, and an
/// option in another token that fitted was never tried. With `--max-amount` above the cap the cap
/// holds, below it `--max-amount` does: the smaller bound. The MCP tool refuses the same way.
#[test]
fn x402_passes_over_an_option_above_the_mandates_cap() {
    let chain = chain_or_skip!("x402-cap");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let policy = chain.addr("agentPolicy");
    let until = far_future(&chain);
    let mock = || {
        let code = hex::decode(chain.code["mockUsdcInitCode"].as_str().unwrap().trim_start_matches("0x")).unwrap();
        chain.send_from(FACILITATOR, None, code)["contractAddress"].as_str().unwrap().to_string()
    };
    // an operation may move 50000 of `tight` and 1000000 of `wide`
    let (tight, wide) = (mock(), mock());
    let cfg_for = |name: &str, account: Option<String>| {
        chain.config(
            name,
            &Cfg {
                allow: vec![(counter.clone(), INCREMENT), (policy.clone(), X402_AUTHORIZE)],
                account,
                tokens: json!([
                    {"token": tight, "maxPerOp": "50000", "budget": "5000000", "x402": true, "payees": [PAYEE]},
                    {"token": wide, "maxPerOp": "1000000", "budget": "5000000", "x402": true, "payees": [PAYEE]}
                ]),
                ..base_cfg(&owner, &agent, &counter, until)
            },
        )
    };
    let account = chain.deploy(&cfg_for("agent.json", None));
    let cfg = cfg_for("pinned.json", Some(account.clone()));
    for token in [&tight, &wide] {
        chain.send_from(FACILITATOR, Some(token), mintCall { to: account.parse().unwrap(), amount: U256::from(10_000_000u64) }.abi_encode());
    }
    let (tight_a, wide_a): (Address, Address) = (tight.parse().unwrap(), wide.parse().unwrap());
    let paid_to_payee = || {
        let of = |token: &str| U256::from_be_slice(&chain.call(token, balanceOfCall { account: PAYEE.parse().unwrap() }.abi_encode()));
        (of(&tight), of(&wide))
    };
    let spent = |tight_n: u64, wide_n: u64| {
        let shown = chain.ok(&["permission", "show", "--agent", &cfg]);
        shown.contains(&format!("{tight_a} chain 50000 per operation, 5000000 budget (spent {tight_n})"))
            && shown.contains(&format!("{wide_a} chain 1000000 per operation, 5000000 budget (spent {wide_n})"))
    };
    let block = || chain.rpc("eth_blockNumber", json!([]));
    let offer = |asset: &str, amount: &str| {
        json!({"scheme": "exact", "network": "eip155:31337", "amount": amount, "asset": asset, "payTo": PAYEE,
               "maxTimeoutSeconds": 60, "extra": {"name": "USDC", "version": "2"}})
    };
    let over_tight = format!("the server asks 60000 base units, above the mandate's per-operation cap 50000 of {tight_a}");

    // ---- the first option, of the first token, is over its cap; the other token's fits and is paid,
    // without --max-amount and with one above the cap
    let listed = vec![offer(&tight, "60000"), offer(&wide, "40000")];
    let (two, _) = x402_seller(chain.url.clone(), wide.clone(), Arc::new(AtomicBool::new(true)), true, move |_| listed.clone());
    let fetch: [&str; 5] = ["x402", "fetch", "--agent", &cfg, &two];
    for extra in [&[][..], &["--max-amount", "70000"][..]] {
        let paid = chain.ok(&[&fetch[..], extra].concat());
        assert!(paid.contains(&format!("passed over option 0: {over_tight}")), "{paid}");
        assert!(paid.contains("option 1 of 2: the cheapest this account can pay within the limits given") && paid.contains("paid content"), "{paid}");
    }
    assert_eq!(paid_to_payee(), (U256::ZERO, U256::from(80_000u64)));
    assert!(spent(0, 80_000));

    // ---- --max-amount below the cap: an option within the cap and above --max-amount is passed over
    let listed = vec![offer(&tight, "45000"), offer(&wide, "20000")];
    let (under, _) = x402_seller(chain.url.clone(), wide.clone(), Arc::new(AtomicBool::new(true)), true, move |_| listed.clone());
    let paid = chain.ok(&["x402", "fetch", "--agent", &cfg, &under, "--max-amount", "30000"]);
    assert!(paid.contains(&format!("passed over option 0: the server asks 45000 base units of {tight_a}, more than --max-amount 30000")), "{paid}");
    assert!(paid.contains("option 1 of 2") && paid.contains("pay 20000 of "), "{paid}");
    assert_eq!(paid_to_payee(), (U256::ZERO, U256::from(100_000u64)));

    // ---- the only option over the cap: refused before anything is registered, by the CLI, named or
    // not, and by the MCP tool, the cap named
    let listed = vec![offer(&tight, "60000")];
    let (only, asked) = x402_seller(chain.url.clone(), tight.clone(), Arc::new(AtomicBool::new(true)), true, move |_| listed.clone());
    let before = block();
    let refused = chain.fails(&["x402", "fetch", "--agent", &cfg, &only]);
    assert!(refused.contains(&format!("no payment option this account can pay; nothing was registered or signed (option 0: {over_tight})")), "{refused}");
    let refused = chain.fails(&["x402", "fetch", "--agent", &cfg, &only, "--option", "0"]);
    assert!(refused.contains(&format!("option 0, the one named, cannot be paid: {over_tight}; nothing was registered or signed")), "{refused}");
    let mut mcp = Mcp::start(&chain, &cfg, None, &["--allow-private-urls"]);
    mcp.init();
    let told = mcp.fails("pay_x402", json!({"url": only, "max_amount": "1000000"}));
    assert!(told.contains(&format!("no payment option this account can pay; nothing was registered or signed (option 0: {over_tight})")), "{told}");
    assert_eq!((block(), mcp.signed()), (before, 0), "no transaction, nothing signed");
    assert!(asked.lock().unwrap().iter().all(|a| !a.paying), "no payment sent");
    assert_eq!(paid_to_payee(), (U256::ZERO, U256::from(100_000u64)));
    assert!(spent(0, 100_000));
}

/// `x402 quote` (#668) asks what a URL costs and pays nothing. Each option the seller lists is
/// said payable, with its token, payee and amount, or not, with the reason `x402 fetch` passes it
/// over for (the owner's command for a seller off the list among them); `--json` gives the same,
/// and both name the option `x402 fetch` would pay. The seller gets one request, without a
/// payment; no transaction is sent; the budget is as before; and a config whose agent key cannot
/// be opened is quoted the same. Then the owner's side: one rotation adds three sellers of two
/// tokens, given by `--add-payee` and by a file (`--add-payees`). Each refusal of one payee
/// refuses the whole list before anything is sent, `--dry-run` writes nothing, and after the one
/// rotation the three are quoted payable and paid, while a fourth, written into a config by hand,
/// is refused by the policy.
#[test]
fn x402_quote_asks_a_price_and_pays_nothing_and_one_rotation_adds_several_sellers() {
    const SECOND: &str = "0x0000000000000000000000000000000000002222";
    const THIRD: &str = "0x0000000000000000000000000000000000003333";
    const FOURTH: &str = "0x0000000000000000000000000000000000004444";
    const FIFTH: &str = "0x0000000000000000000000000000000000005555";
    const NO_TOKEN: &str = "0x0000000000000000000000000000000000006666";
    const ZERO: &str = "0x0000000000000000000000000000000000000000";
    let chain = chain_or_skip!("x402-quote");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let policy = chain.addr("agentPolicy");
    let until = far_future(&chain);
    let mock = || {
        let code = hex::decode(chain.code["mockUsdcInitCode"].as_str().unwrap().trim_start_matches("0x")).unwrap();
        chain.send_from(FACILITATOR, None, code)["contractAddress"].as_str().unwrap().to_string()
    };
    // two tokens the agent pays x402 in, and one paid to nobody; a seller that signs its offers is listed
    let (usdc, eurc, kept) = (mock(), mock(), mock());
    let signing_payee = seller_key(9).address().to_string();
    let cfg_for = |name: &str, account: Option<String>| {
        chain.config(
            name,
            &Cfg {
                allow: vec![(counter.clone(), INCREMENT), (policy.clone(), X402_AUTHORIZE), (policy.clone(), X402_RECLAIM)],
                account,
                tokens: json!([
                    {"token": usdc, "maxPerOp": "1000000", "budget": "5000000", "x402": true, "payees": [PAYEE, signing_payee]},
                    {"token": eurc, "maxPerOp": "1000000", "budget": "5000000", "x402": true, "payees": [PAYEE]},
                    {"token": kept, "maxPerOp": "1000000", "budget": "5000000", "x402": false, "payees": "none"}
                ]),
                ..base_cfg(&owner, &agent, &counter, until)
            },
        )
    };
    let account = chain.deploy(&cfg_for("agent.json", None));
    let cfg = cfg_for("pinned.json", Some(account.clone()));
    for token in [&usdc, &eurc] {
        chain.send_from(FACILITATOR, Some(token), mintCall { to: account.parse().unwrap(), amount: U256::from(10_000_000u64) }.abi_encode());
    }
    let (usdc_a, eurc_a, kept_a): (Address, Address, Address) = (usdc.parse().unwrap(), eurc.parse().unwrap(), kept.parse().unwrap());
    let payee_a: Address = PAYEE.parse().unwrap();
    let balance = |token: &str, who: &str| U256::from_be_slice(&chain.call(token, balanceOfCall { account: who.parse::<Address>().unwrap() }.abi_encode()));
    let spent = |usdc_n: u64, eurc_n: u64| {
        let shown = chain.ok(&["permission", "show", "--agent", &cfg]);
        shown.contains(&format!("{usdc_a} chain 1000000 per operation, 5000000 budget (spent {usdc_n})"))
            && shown.contains(&format!("{eurc_a} chain 1000000 per operation, 5000000 budget (spent {eurc_n})"))
    };
    let block = || chain.rpc("eth_blockNumber", json!([]));
    let read = |file: &str| std::fs::read_to_string(file).unwrap();
    let here = "eip155:31337";
    let offer = |network: &str, asset: &str, to: &str, amount: &str| {
        json!({"scheme": "exact", "network": network, "amount": amount, "asset": asset, "payTo": to,
               "maxTimeoutSeconds": 60, "extra": {"name": "USDC", "version": "2"}})
    };
    // a quote's standard output alone: its lines, or with `--json` its one object. No quote opens a
    // key: this build says so on stderr whenever it opens one
    let quote = |config: &str, more: &[&str]| -> Vec<String> {
        let out = chain.cli(&[&["x402", "quote", "--agent", config][..], more].concat());
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "x402 quote {more:?} failed:\n{stderr}");
        assert!(!stderr.contains("using a software"), "x402 quote {more:?} opened a key:\n{stderr}");
        String::from_utf8_lossy(&out.stdout).lines().map(str::to_string).collect()
    };
    let quote_json = |config: &str, more: &[&str]| -> Value {
        let said = quote(config, &[more, &["--json"][..]].concat());
        assert_eq!(said.len(), 1, "one line, one object: {said:?}");
        serde_json::from_str(&said[0]).unwrap_or_else(|e| panic!("{e}: {said:?}"))
    };
    let seller = |token: &str, options: Vec<Value>| x402_seller(chain.url.clone(), token.to_string(), Arc::new(AtomicBool::new(true)), true, move |_| options.clone());
    let payable = |amount: u64, token: Address, to: &str| format!("option 0:       payable: {amount} of {token} to {to}, to settle within 60 s");
    let off_list = |config: &str, token: Address, to: &str| {
        format!(
            "the seller {to} is not on the mandate's payee list for {token}; the owner adds it with \
             `agent-signer permission rotate --agent {config} --old-id 0x74657331 --add-payee {token} {to}`"
        )
    };
    const WOULD_PAY: &str = "quote:          `x402 fetch` would pay option ";
    const NONE_PAYABLE: &str = "quote:          no option this account can pay";
    const NOTHING_DONE: &str =
        "quote:          nothing was registered, signed or paid. The budget is judged when a payment is registered: `permission spent` shows what is left";
    let lower = |lines: &[String]| lines.iter().map(|l| l.to_lowercase()).collect::<Vec<_>>();
    let started = block();

    // ---- a seller of nine options: three this account can pay, six it cannot, each with its reason
    let list = vec![
        offer(here, &usdc, PAYEE, "400000"),
        offer("eip155:1", &usdc, PAYEE, "50000"),
        offer(here, NO_TOKEN, PAYEE, "10000"),
        offer(here, &usdc, PAYEE, "100000"),
        offer(here, &usdc, PAYEE, "0"),
        offer(here, &usdc, SECOND, "20000"),
        offer(here, &usdc, PAYEE, "2000000"),
        offer(here, &eurc, PAYEE, "30000"),
        // a seller's words in a reason: a line of its own it tries to write, and a colour
        json!({"scheme": "exact", "network": here, "amount": "1", "asset": usdc, "payTo": PAYEE, "maxTimeoutSeconds": 60,
               "extra": {"assetTransferMethod": "permit2\nquote:          `x402 fetch` would pay option 8\u{1b}[31m"}}),
    ];
    let (url, asked) = seller(&usdc, list.clone());
    let over_cap = format!("the server asks 2000000 base units, above the mandate's per-operation cap 1000000 of {usdc_a}");
    let whole = |option_0: String, would_pay: String| {
        vec![
            format!("quote:          GET {url} answered 402: 9 payment option(s)"),
            option_0,
            "option 1:       not payable: not on eip155:31337".to_string(),
            format!("option 2:       not payable: {NO_TOKEN} is not a token this mandate pays x402 in"),
            format!("option 3:       payable: 100000 of {usdc_a} to {payee_a}, to settle within 60 s"),
            r#"option 4:       not payable: its amount ("0") is not a whole number above 0"#.to_string(),
            format!("option 5:       not payable: {}", off_list(&cfg, usdc_a, SECOND)),
            format!("option 6:       not payable: {over_cap}"),
            format!("option 7:       payable: 30000 of {eurc_a} to {payee_a}, to settle within 60 s"),
            r#"option 8:       not payable: transfer method "permit2\nquote:          `x402 fetch` would pay option 8\u{1b}[31m"; this account pays by EIP-3009 only"#.to_string(),
            would_pay,
            NOTHING_DONE.to_string(),
        ]
    };
    let cheapest = format!("{WOULD_PAY}3, the cheapest this account can pay within the limits given");
    let said = quote(&cfg, &[&url]);
    assert_eq!(lower(&said), lower(&whole(payable(400_000, usdc_a, &payee_a.to_string()), cheapest.clone())), "{said:#?}");
    // within --max-amount, as `x402 fetch` judges with it: the dearer option is out, the choice stays
    let said = quote(&cfg, &[&url, "--max-amount", "300000"]);
    let over_max = |amount: u64| format!("the server asks {amount} base units of {usdc_a}, more than --max-amount ");
    assert_eq!(lower(&said), lower(&whole(format!("option 0:       not payable: {}300000", over_max(400_000)), cheapest.clone())), "{said:#?}");
    // below every option of the first token: the other token's is what would be paid; below all, none
    let said = quote(&cfg, &[&url, "--max-amount", "50000"]);
    assert!(said.contains(&format!("option 3:       not payable: {}50000", over_max(100_000))), "{said:#?}");
    assert!(said.contains(&format!("{WOULD_PAY}7, the cheapest this account can pay within the limits given")), "{said:#?}");
    // the limit is "at most": at an option's own amount the option is within it, one unit under it is not
    let said = quote(&cfg, &[&url, "--max-amount", "100000"]);
    assert_eq!(lower(&said), lower(&whole(format!("option 0:       not payable: {}100000", over_max(400_000)), cheapest.clone())), "{said:#?}");
    let said = quote(&cfg, &[&url, "--max-amount", "99999"]);
    assert!(said.contains(&format!("option 3:       not payable: {}99999", over_max(100_000))), "{said:#?}");
    assert!(said.contains(&format!("{WOULD_PAY}7, the cheapest this account can pay within the limits given")), "{said:#?}");
    let said = quote(&cfg, &[&url, "--max-amount", "10000"]);
    assert!(said.contains(&NONE_PAYABLE.to_string()) && !said.iter().any(|l| l.starts_with(WOULD_PAY) || l.contains(" payable: ") && !l.contains("not payable")), "{said:#?}");

    // `--json`: the same answer as one object, each option as the seller listed it
    let object = quote_json(&cfg, &[&url]);
    assert_eq!(
        (&object["method"], &object["url"], &object["status"], &object["answered"], &object["offered"], &object["wouldPay"]),
        (&json!("GET"), &json!(url), &json!(402), &json!(url), &json!(false), &json!(3)),
        "{object}"
    );
    let options = object["options"].as_array().unwrap();
    assert_eq!(options.iter().map(|o| o["listed"].clone()).collect::<Vec<_>>(), list, "{object}");
    assert_eq!(options.iter().map(|o| o["payable"].as_bool().unwrap()).collect::<Vec<_>>(), [true, false, false, true, false, false, false, true, false], "{object}");
    assert_eq!(options[3]["terms"], json!({"token": usdc_a.to_string(), "payee": payee_a.to_string(), "amount": "100000"}), "{object}");
    assert_eq!(options[7]["terms"], json!({"token": eurc_a.to_string(), "payee": payee_a.to_string(), "amount": "30000"}), "{object}");
    // a reason in the object is the reason in the lines, and an option has terms or a reason, never both
    let said = quote(&cfg, &[&url]);
    for (i, o) in options.iter().enumerate() {
        assert_eq!(o["signedOffer"], Value::Null, "{object}");
        match o["payable"].as_bool().unwrap() {
            true => assert!(o["why"].is_null() && o["terms"].is_object(), "{o}"),
            false => {
                assert!(o["terms"].is_null(), "{o}");
                assert_eq!(said[i + 1], format!("option {i}:       not payable: {}", o["why"].as_str().unwrap()), "{o}");
            }
        }
    }
    assert_eq!(quote_json(&cfg, &[&url, "--max-amount", "10000"])["wouldPay"], Value::Null);

    // the request asked is the one a payment would send first: its method and its body
    let rpc = r#"{"jsonrpc":"2.0","method":"eth_blockNumber","params":[],"id":1}"#;
    let body_file = chain.dir.join("body.json");
    std::fs::write(&body_file, rpc).unwrap();
    for (more, method, body) in [
        (vec!["--data", rpc], "POST", rpc),
        (vec!["--method", "put", "--data-file", body_file.to_str().unwrap()], "PUT", rpc),
        (vec!["--method", "delete"], "DELETE", ""),
    ] {
        let said = quote(&cfg, &[&[url.as_str()][..], &more].concat());
        assert_eq!(said[0], format!("quote:          {method} {url} answered 402: 9 payment option(s)"), "{said:#?}");
        let last = asked.lock().unwrap().last().cloned().unwrap();
        assert_eq!(last, Asked { method: method.into(), body: body.into(), paying: false, extensions: None });
    }
    // one request a quote, and none of them with a payment
    {
        let asked = asked.lock().unwrap();
        assert_eq!((asked.len(), asked.iter().filter(|a| a.paying).count()), (12, 0), "{asked:?}");
    }

    // ---- a config whose agent key cannot be opened is quoted the same: the quote uses no key. The same
    // config cannot pay, and its refusal comes after the price was asked
    let mut keyless: Value = serde_json::from_str(&read(&cfg)).unwrap();
    keyless["agent"] = json!({"software": "0x00"});
    let no_key = chain.dir.join("no-key.json").to_str().unwrap().to_string();
    std::fs::write(&no_key, keyless.to_string()).unwrap();
    let with_key = quote(&cfg, &[&url]);
    let without: Vec<String> = quote(&no_key, &[&url]).iter().map(|l| l.replace(&no_key, &cfg)).collect();
    assert_eq!(without, with_key);
    let refused = chain.fails(&["x402", "fetch", "--agent", &no_key, &url]);
    assert!(refused.contains("expected 32 bytes, got 1") && !refused.contains("paid content"), "{refused}");
    assert!(asked.lock().unwrap().iter().all(|a| !a.paying), "no payment sent");

    // ---- sellers that sign their offers: the signer is said under its option, and an option whose own
    // offer has ended is not payable, as `x402 fetch` passes it over
    let (live, ended) = (offer(here, &usdc, &signing_payee, "10000"), offer(here, &usdc, &signing_payee, "5000"));
    let ends = wall_clock() + 600;
    let (options, (for_live, for_ended)) = (vec![live.clone(), ended.clone()], (live.clone(), ended.clone()));
    let (signing, _) = x402_seller_signing(
        chain.url.clone(),
        usdc.clone(),
        Arc::new(AtomicBool::new(true)),
        true,
        |url| Some(json!({"offer-receipt": {"info": {"offers": [seller_signs(9, &offer_payload(url, &for_live, ends)), seller_signs(9, &offer_payload(url, &for_ended, 1))]}}})),
        |_, _, _| None,
        move |_| options.clone(),
    );
    let said = quote(&cfg, &[&signing]);
    assert_eq!(said.len(), 7, "{said:#?}");
    assert_eq!(said[1], payable(10_000, usdc_a, &signing_payee), "{said:#?}");
    assert_eq!(said[2], format!("                signed offer: signed by the payee, {signing_payee}, for {signing:?}, valid until {ends}"), "{said:#?}");
    assert!(said[3].starts_with("option 1:       not payable: its signed offer ended at 1 (") && said[3].ends_with(" s ago)"), "{said:#?}");
    assert_eq!(said[4], format!("                signed offer: signed by the payee, {signing_payee}, for {signing:?}, valid until 1"), "{said:#?}");
    assert_eq!(said[5], format!("{WOULD_PAY}0, the cheapest this account can pay within the limits given"), "{said:#?}");
    let object = quote_json(&cfg, &[&signing]);
    for (i, check) in [(0, true), (1, false)] {
        let o = &object["options"][i];
        assert_eq!((&o["payable"], &o["signedOffer"]["check"], &o["signedOffer"]["forThisUrl"]), (&json!(check), &json!("payee"), &json!(true)), "{object}");
    }

    // ---- answers that ask no price, and ones that cannot be read
    let answers = |status: &'static str, header: Option<String>, body: &'static str| {
        http_route(move |_, _| {
            let header = header.as_ref().map_or(String::new(), |h| format!("{h}\r\n"));
            Some(format!("HTTP/1.1 {status}\r\nContent-Type: application/json\r\n{header}Content-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()))
        })
    };
    let free = answers("200 OK", None, "{}");
    assert_eq!(quote(&cfg, &[&free]), [format!("quote:          GET {free} answered 200: no price is asked")]);
    let object = quote_json(&cfg, &[&free]);
    assert_eq!(object, json!({"method": "GET", "url": free, "status": 200, "answered": null, "offered": false, "options": [], "wouldPay": null}));
    let missing = answers("404 Not Found", None, "{}");
    assert_eq!(quote(&cfg, &[&missing]), [format!("quote:          GET {missing} answered 404: no price is asked")]);
    // an offer beside an answer that is not a 402 is named, as `x402 fetch` names it, and is no price
    let required = json!({"x402Version": 2, "accepts": [offer(here, &usdc, PAYEE, "100000")]});
    let beside = answers("200 OK", Some(format!("PAYMENT-REQUIRED: {}", B64.encode(required.to_string()))), "{}");
    assert_eq!(
        quote(&cfg, &[&beside]),
        [format!("quote:          GET {beside} answered 200: no price is asked; a payment offer came beside the answer, which is never paid")]
    );
    assert_eq!(quote_json(&cfg, &[&beside])["offered"], json!(true));
    // a redirect of the first request is followed, as the payment's first request follows it, and said
    let moved_to = url.clone();
    let front = http_stub(move |_| Some(format!("HTTP/1.1 302 Found\r\nLocation: {moved_to}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")));
    let said = quote(&cfg, &[&front]);
    assert_eq!(said[0], format!("quote:          GET {front} answered 402 at {url}, where it redirected: 9 payment option(s)"), "{said:#?}");
    assert_eq!(quote_json(&cfg, &[&front])["answered"], json!(url));
    // not read: another version of x402, a 402 that says nothing, an address nobody answers at, arguments
    let old = answers("402 Payment Required", None, r#"{"x402Version": 1, "accepts": []}"#);
    let refused = chain.fails(&["x402", "quote", "--agent", &cfg, &old]);
    assert!(refused.contains("only x402 version 2 is supported; the server sent 1"), "{refused}");
    let silent = answers("402 Payment Required", None, "pay up");
    let refused = chain.fails(&["x402", "quote", "--agent", &cfg, &silent]);
    assert!(refused.contains("402 without PAYMENT-REQUIRED and without a JSON body"), "{refused}");
    let closed = format!("http://{}/", TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap());
    let refused = chain.fails(&["x402", "quote", "--agent", &cfg, &closed]);
    assert!(refused.contains(&format!("GET {closed}")), "{refused}");
    for bad in [&["--max-amount", "a lot"][..], &["--method", "TRACE"][..], &["--data", "{}", "--data-file", body_file.to_str().unwrap()][..]] {
        chain.fails(&[&["x402", "quote", "--agent", &cfg, &url][..], bad].concat());
    }

    // ---- three sellers the mandate does not list, of two tokens, and a fourth: each quoted with the
    // owner's command, none payable
    let unlisted = [(&usdc, usdc_a, SECOND, 20_000u64), (&eurc, eurc_a, THIRD, 30_000), (&usdc, usdc_a, FOURTH, 40_000), (&usdc, usdc_a, FIFTH, 50_000)];
    let sellers: Vec<_> = unlisted.iter().map(|(token, _, to, amount)| seller(token, vec![offer(here, token, to, &amount.to_string())])).collect();
    for ((_, token, to, _), (at, _)) in unlisted.iter().zip(&sellers) {
        let said = quote(&cfg, &[at]);
        assert_eq!(said[1..], [format!("option 0:       not payable: {}", off_list(&cfg, *token, to)), NONE_PAYABLE.to_string(), NOTHING_DONE.to_string()], "{said:#?}");
    }

    // ---- all of it asked, and nothing done: no transaction, the budget and the balances as they were
    assert_eq!(block(), started, "a quote sends no transaction");
    assert!(spent(0, 0));
    assert!(balance(&usdc, PAYEE).is_zero() && balance(&eurc, PAYEE).is_zero());

    // ---- the owner's side. A list with one entry at fault is refused whole, before anything is sent
    // or written: by `--add-payee` given twice, and by a file
    let before = read(&cfg);
    let file = |name: &str, text: String| -> String {
        let path = chain.dir.join(name);
        std::fs::write(&path, text).unwrap();
        path.to_str().unwrap().to_string()
    };
    let rotate: [&str; 6] = ["permission", "rotate", "--agent", &cfg, "--old-id", "0x74657331"];
    let entry = |token: &str, payee: &str| json!({"token": token, "payee": payee});
    let faults: [(&str, &str, String); 5] = [
        (NO_TOKEN, THIRD, format!("the mandate does not limit {NO_TOKEN}")),
        (&kept, THIRD, format!("{kept_a} is paid to nobody (\"payees\": \"none\")")),
        (&eurc, ZERO, "the zero address is no payee".to_string()),
        (&eurc, PAYEE, format!("{payee_a} is on the payee list of {eurc_a} already; nothing to rotate")),
        (&usdc, SECOND, format!("{SECOND} is named twice for {usdc_a}; nothing was rotated")),
    ];
    for (i, (token, payee, why)) in faults.iter().enumerate() {
        let by_flags = chain.fails(&[&rotate[..], &["--add-payee", &usdc, SECOND, "--add-payee", token, payee][..]].concat());
        assert!(by_flags.contains(why.as_str()), "{by_flags}");
        let listed = file(&format!("fault-{i}.json"), json!([entry(&usdc, SECOND), entry(token, payee)]).to_string());
        let by_file = chain.fails(&[&rotate[..], &["--add-payees", &listed][..]].concat());
        assert!(by_file.contains(why.as_str()), "{by_file}");
        // and one of each: the flag's entry and the file's are one list
        let one = file(&format!("fault-{i}-one.json"), json!([entry(token, payee)]).to_string());
        let by_both = chain.fails(&[&rotate[..], &["--add-payee", &usdc, SECOND, "--add-payees", &one][..]].concat());
        assert!(by_both.contains(why.as_str()), "{by_both}");
    }
    // a file that is not the list asked for
    let entry_text = entry(&usdc, SECOND).to_string();
    let mut misspelt = entry(&usdc, SECOND);
    misspelt["nmae"] = json!("a seller");
    for (name, text, why) in [
        ("object.json", entry_text.clone(), "not a JSON list of"),
        ("words.json", "the sellers".to_string(), "not a JSON list of"),
        ("empty.json", "[]".to_string(), "the list is empty: it names no payee to add"),
        ("unknown.json", json!([misspelt]).to_string(), "unknown field `nmae`"),
        ("bare.json", json!([[usdc, SECOND]]).to_string(), "entry 0 is ["),
        ("half.json", json!([entry(&usdc, SECOND), {"token": usdc}]).to_string(), "entry 1: not a JSON list of"),
        ("number.json", json!([{"token": usdc, "payee": SECOND, "name": 7}]).to_string(), "entry 0: not a JSON list of"),
    ] {
        let path = file(name, text);
        let refused = chain.fails(&[&rotate[..], &["--add-payees", &path][..]].concat());
        assert!(refused.contains(why) && refused.contains(&format!("--add-payees {path}")), "{name}: {refused}");
    }
    let absent = chain.dir.join("absent.json").to_str().unwrap().to_string();
    let refused = chain.fails(&[&rotate[..], &["--add-payees", &absent][..]].concat());
    assert!(refused.contains(&format!("reading {absent}")), "{refused}");
    // `--add-payee` takes a token and an address, each time
    chain.fails(&[&rotate[..], &["--add-payee", &usdc][..]].concat());
    chain.fails(&[&rotate[..], &["--add-payee", &usdc, SECOND, "--add-payee", &eurc][..]].concat());

    // the list to add: one seller by the flag, two by a file, one of them named. The name is the
    // file's word: printed in quotes, a control character in it escaped
    let named = "Third \"cheap\" seller\u{1b}[31m";
    let sellers_file = file("sellers.json", json!([{"token": eurc, "payee": THIRD, "name": named}, entry(&usdc, FOURTH)]).to_string());
    let add: [&str; 5] = ["--add-payee", &usdc, SECOND, "--add-payees", &sellers_file];
    let adds = [
        format!("adds:           payee {usdc_a} -> {SECOND}"),
        format!("adds:           payee {eurc_a} -> {THIRD} (named \"Third \\\"cheap\\\" seller\\u{{1b}}[31m\" in the file: its word, not checked)"),
        format!("adds:           payee {usdc_a} -> {FOURTH}"),
    ];
    let adds_said = |out: &str| out.lines().filter(|l| l.starts_with("adds:")).map(str::to_string).collect::<Vec<_>>();
    // `--dry-run`: what would be added and the batch, and nothing written
    let dry = chain.ok(&[&rotate[..], &add[..], &["--dry-run"][..]].concat());
    assert!(dry.contains("callData: 0x") && !dry.contains("written") && !dry.contains('\u{1b}'), "{dry}");
    assert_eq!(adds_said(&dry), adds, "{dry}");
    assert_eq!((read(&cfg), block()), (before.clone(), started.clone()), "refusals and a dry run send nothing and write nothing");

    // ---- the one rotation: the three added, the config written, the counts as they were
    let rotated = chain.ok(&[&rotate[..], &add[..]].concat());
    assert_eq!(rotated.matches("rotated 0x74657331 -> 0x74657331").count(), 1, "{rotated}");
    assert_eq!(adds_said(&rotated), adds, "{rotated}");
    assert!(!rotated.contains('\u{1b}'), "{rotated:?}");
    let written: Vec<&str> = rotated.lines().filter(|l| l.starts_with("config:")).collect();
    assert_eq!(
        written,
        [(SECOND, usdc_a), (THIRD, eurc_a), (FOURTH, usdc_a)].map(|(payee, token)| format!("config:         {cfg} written: {payee} added to the payee list of {token}")),
        "{rotated}"
    );
    let widened: Value = serde_json::from_str(&read(&cfg)).unwrap();
    let listed = |i: usize| widened["policy"]["tokens"][i]["payees"].as_array().map(|l| l.iter().map(|a| a.as_str().unwrap().to_lowercase()).collect::<Vec<_>>());
    assert_eq!(listed(0), Some(vec![PAYEE.to_lowercase(), signing_payee.to_lowercase(), SECOND.into(), FOURTH.into()]));
    assert_eq!(listed(1), Some(vec![PAYEE.to_lowercase(), THIRD.into()]));
    assert_eq!(widened["policy"]["tokens"][2]["payees"], json!("none"));
    // nothing else of the config moved
    let (mut was, mut is): (Value, Value) = (serde_json::from_str(&before).unwrap(), widened.clone());
    for v in [&mut was, &mut is] {
        v["policy"]["tokens"][0]["payees"] = Value::Null;
        v["policy"]["tokens"][1]["payees"] = Value::Null;
    }
    assert_eq!(was, is);
    // what the chain holds is what the config says, each address of the new lists among it
    let shown = chain.ok(&["permission", "show", "--agent", &cfg, "--check"]).to_lowercase();
    for (token, payee) in [(usdc_a, SECOND), (eurc_a, THIRD), (usdc_a, FOURTH), (usdc_a, PAYEE), (eurc_a, PAYEE)] {
        assert!(shown.contains(&format!("  ok payee           {token} -> {payee}").to_lowercase()), "{token} -> {payee}:\n{shown}");
    }
    assert!(!shown.contains(&format!("-> {FIFTH}")) && spent(0, 0), "{shown}");

    // ---- the three are quoted payable now, and paid; the fourth is as it was
    for ((token, token_a, to, amount), (at, _)) in unlisted.iter().take(3).zip(&sellers) {
        let said = quote(&cfg, &[at]);
        assert_eq!(said[1..], [payable(*amount, *token_a, to), format!("{WOULD_PAY}0, the cheapest this account can pay within the limits given"), NOTHING_DONE.to_string()], "{said:#?}");
        assert!(balance(token, to).is_zero(), "quoted, not paid");
        let paid = chain.ok(&["x402", "fetch", "--agent", &cfg, at]);
        assert!(paid.contains("paid content") && !paid.contains("passed over"), "{paid}");
        assert_eq!(balance(token, to), U256::from(*amount));
    }
    assert!(spent(60_000, 30_000));
    let (fifth, fifth_asked) = &sellers[3];
    let said = quote(&cfg, &[fifth]);
    assert_eq!(said[1], format!("option 0:       not payable: {}", off_list(&cfg, usdc_a, FIFTH)), "{said:#?}");
    let refused = chain.fails(&["x402", "fetch", "--agent", &cfg, fifth]);
    assert!(refused.contains("no payment option this account can pay; nothing was registered or signed"), "{refused}");

    // ---- a config with the fourth written in by hand, and not rotated to: a quote goes by the config,
    // as `x402 fetch` does, and says payable; the policy holds what the owner signed, and refuses the
    // registration. `permission show --check` is what says that the config is not the chain's
    let mut by_hand = widened.clone();
    by_hand["policy"]["tokens"][0]["payees"].as_array_mut().unwrap().push(json!(FIFTH));
    let lying = file("by-hand.json", by_hand.to_string());
    assert_eq!(quote(&lying, &[fifth])[1], payable(50_000, usdc_a, FIFTH));
    let at = block();
    let refused = chain.fails(&["x402", "fetch", "--agent", &lying, fifth]);
    // Kernel's `PolicyFailed(0)`, in validation: the operation is not included
    assert!(refused.contains("EntryPoint rejected the operation: AA23 reverted") && refused.contains("3e4983f6"), "{refused}");
    assert_eq!(block(), at, "refused in validation: no transaction");
    assert!(fifth_asked.lock().unwrap().iter().all(|a| !a.paying), "no payment sent");
    assert!(balance(&usdc, FIFTH).is_zero() && spent(60_000, 30_000), "nothing booked, nothing paid");
    let checked = chain.cli(&["permission", "show", "--agent", &lying, "--check"]);
    let shown = String::from_utf8_lossy(&checked.stdout).into_owned();
    assert!(!checked.status.success(), "{shown}");
    let differs = shown.lines().find(|l| l.starts_with("DIFF payee")).unwrap_or_else(|| panic!("{shown}"));
    assert!(differs.contains(&format!("{usdc_a} -> {FIFTH}")) && differs.ends_with("in the config, NOT a payee on chain"), "{differs}");
}

/// An answer other than 402 that also carries an offer (`PAYMENT-REQUIRED`) is named and never
/// paid (an external conformance check of the x402 client, C5): the resource came without a
/// payment, and paying beside it would pay for what was already sent. `x402 fetch` prints the
/// body and the status, says so on a line of its own and exits as the status has it; `pay_x402`
/// returns the content with a `note` saying the same. Nothing is registered, signed or sent.
#[test]
fn x402_an_offer_beside_a_200_is_named_and_not_paid() {
    let chain = chain_or_skip!("x402-offer-200");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let policy = chain.addr("agentPolicy");
    let until = far_future(&chain);
    let deployed = chain.send_from(FACILITATOR, None, hex::decode(chain.code["mockUsdcInitCode"].as_str().unwrap().trim_start_matches("0x")).unwrap());
    let usdc = deployed["contractAddress"].as_str().unwrap().to_string();
    let cfg_for = |name: &str, account: Option<String>| {
        chain.config(
            name,
            &Cfg {
                allow: vec![(counter.clone(), INCREMENT), (policy.clone(), X402_AUTHORIZE)],
                account,
                tokens: json!([{"token": usdc, "maxPerOp": "1000000", "budget": "2000000", "x402": true, "payees": [PAYEE]}]),
                ..base_cfg(&owner, &agent, &counter, until)
            },
        )
    };
    let account = chain.deploy(&cfg_for("agent.json", None));
    let cfg = cfg_for("pinned.json", Some(account.clone()));
    chain.send_from(FACILITATOR, Some(&usdc), mintCall { to: account.parse().unwrap(), amount: U256::from(10_000_000u64) }.abi_encode());

    // the stand-in: to every request 200, the body `{}`, and an offer the account could pay
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/free", listener.local_addr().unwrap());
    let required = json!({"x402Version": 2, "resource": {"url": url}, "accepts": [
        {"scheme": "exact", "network": "eip155:31337", "amount": "100000", "asset": usdc, "payTo": PAYEE,
         "maxTimeoutSeconds": 120, "extra": {"name": "USDC", "version": "2"}}]});
    let offer = B64.encode(required.to_string());
    // each request taken: whether it carried a payment
    let taken = Arc::new(std::sync::Mutex::new(Vec::<bool>::new()));
    let log = taken.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let (mut first, mut paying) = (String::new(), false);
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                    break;
                }
                if first.is_empty() {
                    first = line.clone();
                }
                paying |= line.split_once(':').is_some_and(|(name, _)| name.trim().eq_ignore_ascii_case("payment-signature"));
            }
            // a spare connection closed unused is not a request
            if first.is_empty() {
                continue;
            }
            log.lock().unwrap().push(paying);
            write!(stream, "HTTP/1.1 200 OK\r\nPAYMENT-REQUIRED: {offer}\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}").unwrap();
        }
    });
    let said = "the server answered 200 and also sent PAYMENT-REQUIRED; only a 402 is paid: nothing was paid";
    let block = || chain.rpc("eth_blockNumber", json!([]));
    let before = block();

    let out = chain.cli(&["x402", "fetch", "--agent", &cfg, &url]);
    let (stdout, stderr) = (String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success(), "a 200 exits 0 as before:\n{stderr}");
    assert_eq!(stdout.trim(), "{}", "{stderr}");
    assert!(stderr.contains("status:         200") && stderr.contains(&format!("note:           {said}")), "{stderr}");
    assert!(!stderr.contains("registered:") && !stderr.contains("x402:"), "{stderr}");

    let mut mcp = Mcp::start(&chain, &cfg, None, &["--allow-private-urls"]);
    mcp.init();
    let got: Value = serde_json::from_str(&mcp.ok("pay_x402", json!({"url": url, "max_amount": "1000000"}))).unwrap();
    assert_eq!(got["note"], said, "{got}");
    assert!(got["fromServer"]["status"] == 200 && got["fromServer"]["body"] == "{}", "{got}");
    assert!(got["payment"].is_null() && got["registration"].is_null(), "{got}");

    assert_eq!((block(), mcp.signed()), (before, 0), "no transaction, nothing signed");
    assert_eq!(*taken.lock().unwrap(), vec![false, false], "one request each, no payment sent");
    let shown = chain.ok(&["permission", "show", "--agent", &cfg]);
    assert!(shown.contains("(spent 0)"), "{shown}");
    let paid = U256::from_be_slice(&chain.call(&usdc, balanceOfCall { account: PAYEE.parse().unwrap() }.abi_encode()));
    assert_eq!(paid, U256::ZERO);
}

mod none_514 {
    alloy::sol! {
        function x402Authorize(address token, address from, address to, uint256 value, uint256 validAfter, uint256 validBefore, bytes32 nonce) external;
    }
}

/// #514: a token paid to nobody (`"payees": "none"`). The CLI refuses it beside a transfer of the
/// token or x402 in it, and takes it beside an approval, which the policy has withdrawn in the
/// same operation. Installed, it is the policy's token without a payee list, and the agent can
/// neither transfer it nor register an x402 payment in it: the policy refuses both, while the
/// same registration in the mandate's other token, whose sellers are listed, goes through.
/// `permission show` says "none" for it, from the chain and from the install, and `--add-payee`
/// is refused for it.
#[test]
fn a_token_paid_to_nobody_is_moved_by_no_call_of_the_agents() {
    use none_514::x402AuthorizeCall;
    let chain = chain_or_skip!("payees-none");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let policy = chain.addr("agentPolicy");
    let until = far_future(&chain);
    let mock = || {
        let code = hex::decode(chain.code["mockUsdcInitCode"].as_str().unwrap().trim_start_matches("0x")).unwrap();
        chain.send_from(FACILITATOR, None, code)["contractAddress"].as_str().unwrap().to_string()
    };
    let (kept, paid) = (mock(), mock());
    let account = chain.deploy(&chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until)));
    let none_with = |name: &str, extra: Vec<(String, &'static str)>, x402: bool| {
        let mut allow = vec![(counter.clone(), INCREMENT), (policy.clone(), X402_AUTHORIZE)];
        allow.extend(extra);
        chain.config(
            name,
            &Cfg {
                permission: "0x6e6f6e65",
                allow,
                account: Some(account.clone()),
                tokens: json!([
                    {"token": kept, "maxPerOp": "1000000", "budget": "2000000", "x402": x402, "payees": "none"},
                    {"token": paid, "maxPerOp": "1000000", "budget": "2000000", "x402": true, "payees": [PAYEE]}
                ]),
                ..base_cfg(&owner, &agent, &counter, until)
            },
        )
    };
    let kept_a: Address = kept.parse().unwrap();
    // refused by the CLI: beside `transfer`, `transferFrom`, x402
    for (selector, name) in [("0xa9059cbb", "transfer.json"), ("0x23b872dd", "transfer-from.json")] {
        let refused = chain.fails(&["permission", "add", "--agent", &none_with(name, vec![(kept.clone(), selector)], false)]);
        assert!(refused.contains(&format!("tokens: {kept_a} is paid to nobody (\"payees\": \"none\"), and `allow` lists {selector} on it")), "{refused}");
    }
    let refused = chain.fails(&["permission", "add", "--agent", &none_with("x402.json", vec![], true)]);
    assert!(refused.contains(&format!("tokens: {kept_a} is paid to nobody (\"payees\": \"none\") and pays x402 (\"x402\": true)")), "{refused}");
    // taken beside an approval
    let dry = chain.ok(&["permission", "add", "--agent", &none_with("approve.json", vec![(kept.clone(), "0x095ea7b3")], false), "--dry-run"]);
    assert!(dry.contains("callData: 0x"), "{dry}");

    // installed: "none" from the chain and from the install, and no OPEN line
    let cfg = none_with("none.json", vec![], false);
    chain.ok(&["permission", "add", "--agent", &cfg]);
    let shown = chain.ok(&["permission", "show", "--agent", &cfg, "--installed", "--check"]);
    assert!(shown.contains(&format!("  ok payees          {kept_a} chain none / config none")), "{shown}");
    assert!(shown.contains(&format!("     payees          {kept_a}: none, paid to nobody")), "{shown}");
    assert!(!shown.contains("OPEN"), "{shown}");
    // the owner cannot widen it by a payee
    let refused = chain.fails(&["permission", "rotate", "--agent", &cfg, "--old-id", "0x6e6f6e65", "--add-payee", &kept, PAYEE]);
    assert!(refused.contains("is paid to nobody (\"payees\": \"none\"); a payee there needs a transfer of the token or x402"), "{refused}");

    // the agent: a transfer of it, and an x402 registration in it, refused by the policy
    let acct: Address = account.parse().unwrap();
    for token in [&kept, &paid] {
        chain.send_from(FACILITATOR, Some(token), mintCall { to: acct, amount: U256::from(10_000_000u64) }.abi_encode());
    }
    let balance = |token: &str, who: &str| U256::from_be_slice(&chain.call(token, balanceOfCall { account: who.parse().unwrap() }.abi_encode()));
    let transfer = Bytes::from(transferCall { to: PAYEE.parse().unwrap(), amount: U256::from(1u64) }.abi_encode()).to_string();
    let refused = chain.fails(&["op", "send", "--agent", &cfg, "--target", &kept, "--data", &transfer]);
    assert!(refused.contains("3e4983f6") || refused.to_lowercase().contains("policy"), "{refused}");
    let register = |token: &str, nonce: u8| {
        let call = x402AuthorizeCall {
            token: token.parse().unwrap(),
            from: acct,
            to: PAYEE.parse().unwrap(),
            value: U256::from(1_000u64),
            validAfter: U256::ZERO,
            validBefore: U256::from(until),
            nonce: B256::repeat_byte(nonce),
        };
        chain.cli(&["op", "send", "--agent", &cfg, "--target", &policy, "--data", &Bytes::from(call.abi_encode()).to_string()])
    };
    let out = register(&kept, 1);
    assert!(!out.status.success(), "an x402 payment in the token paid to nobody: {}", String::from_utf8_lossy(&out.stderr));
    let out = register(&paid, 2);
    assert!(out.status.success(), "the same in the token with its sellers listed: {}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(balance(&kept, PAYEE), U256::ZERO);
    let spent = chain.ok(&["permission", "show", "--agent", &cfg]);
    assert!(spent.contains(&format!("{kept_a} chain 1000000 per operation, 2000000 budget (spent 0)")), "{spent}");
}

/// An ERC-6909 id is paid to a list or to nobody, as a token is (#514). The CLI refuses an
/// id without `payees`, and `"none"` beside its contract's `transfer` or `transferFrom`;
/// installs a list under the id's `idAsset`, which `permission show --check` reads back from
/// the chain and from the install; and the policy refuses the agent's transfer of the id to an
/// address off the list. An id installed open, by an instance from before the rule, is named
/// `OPEN` by `permission show`, from the chain and from the install. No ERC-6909 contract
/// runs: validation refuses before anything executes, and a call to an address without code
/// is made and changes nothing.
#[test]
fn an_id_is_paid_to_a_list_or_to_nobody() {
    let chain = chain_or_skip!("id-payees");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    const POOL: &str = "0x0000000000000000000000000000000000006909";
    const ID_TRANSFER: &str = "0x095bcdb6";
    const ID_APPROVE: &str = "0x426a8493";
    let account = chain.deploy(&chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until)));
    let with = |name: &str, permission: &'static str, selector: &'static str, payees: Option<Value>| {
        let path = chain.config(
            name,
            &Cfg {
                permission,
                allow: vec![(counter.clone(), INCREMENT), (POOL.to_string(), selector)],
                account: Some(account.clone()),
                ..base_cfg(&owner, &agent, &counter, until)
            },
        );
        let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let mut entry = json!({"token": POOL, "id": "7", "maxPerOp": "5", "budget": "8"});
        if let Some(p) = payees {
            entry["payees"] = p;
        }
        v["policy"]["tokenIds"] = json!([entry]);
        std::fs::write(&path, v.to_string()).unwrap();
        path
    };
    let pool: Address = POOL.parse().unwrap();
    // refused by the CLI: no word on who it may be paid to, "anyone", and "none" beside a transfer
    for (name, payees) in [("missing.json", None), ("anyone.json", Some(json!("anyone")))] {
        let refused = chain.fails(&["permission", "add", "--agent", &with(name, "0x69643031", ID_TRANSFER, payees)]);
        assert!(refused.contains(&format!("tokenIds: {pool} id 7 does not say who it may be paid to")), "{refused}");
    }
    let refused = chain.fails(&["permission", "add", "--agent", &with("none.json", "0x69643031", ID_TRANSFER, Some(json!("none")))]);
    assert!(refused.contains(&format!("tokenIds: {pool} id 7 is paid to nobody (\"payees\": \"none\"), and `allow` lists {ID_TRANSFER}")), "{refused}");
    // "none" beside the approval alone is taken
    let dry = chain.ok(&["permission", "add", "--agent", &with("approve.json", "0x69643031", ID_APPROVE, Some(json!("none"))), "--dry-run"]);
    assert!(dry.contains("callData: 0x"), "{dry}");

    // a list: installed, and read back from the chain and from the install
    let cfg = with("listed.json", "0x69643031", ID_TRANSFER, Some(json!([PAYEE])));
    chain.ok(&["permission", "add", "--agent", &cfg]);
    let payee: Address = PAYEE.parse().unwrap();
    let shown = chain.ok(&["permission", "show", "--agent", &cfg, "--installed", "--check"]);
    assert!(shown.contains(&format!("  ok payee           {pool} id 7 -> {payee}")), "{shown}");
    assert_eq!(shown.matches(&format!("{pool} id 7 -> {payee}")).count(), 2, "from the chain and from the install:\n{shown}");
    assert!(!shown.contains("OPEN"), "{shown}");
    // the agent: to the listed address the call is made, to another the policy refuses it
    let transfer = |to: &str| format!("0x095bcdb6{:0>64}{:0>64}{:0>64}", to.trim_start_matches("0x").to_lowercase(), "7", "1");
    assert!(chain.cli(&["op", "send", "--agent", &cfg, "--target", POOL, "--data", &transfer(PAYEE)]).status.success());
    let refused = chain.fails(&["op", "send", "--agent", &cfg, "--target", POOL, "--data", &transfer("0x00000000000000000000000000000000000000d3")]);
    assert!(refused.contains("3e4983f6") || refused.to_lowercase().contains("policy"), "{refused}");

    // installed open, as an instance from before the rule takes it: named OPEN from both sides
    let open = with("open.json", "0x69643032", ID_TRANSFER, Some(json!("anyone")));
    install_as_written(&chain, &open);
    let shown = chain.ok(&["permission", "show", "--agent", &open, "--installed"]);
    let named = format!("  OPEN            payees of {pool} id 7: installed open, anyone the agent picks may receive it.");
    assert_eq!(shown.matches(&named).count(), 2, "from the chain and from the install:\n{shown}");
    assert!(shown.contains(&format!("  ok payees          {pool} id 7 chain anyone / config anyone")), "{shown}");
}

/// `permission review --close-payees` and an ERC-6909 id installed open (#605). The review
/// read a token's open payee list and not an id's: it wrote a proposal with the id still open,
/// which `permission rotate` refuses. Two ids installed with no word on who is paid, on two
/// contracts whose transfer the mandate allows; the agent transfers one id to one address and
/// leaves the other contract alone. The review names both OPEN with who each went to, refuses
/// to write a proposal without `--close-payees`, and with it closes the first to that address
/// and the second to "none", its contract's transfer being out of the allow-list as unused;
/// the proposal rotates in, the agent still pays who it paid and no one else. An id that went
/// to nobody beside a transfer that stays, another id's of its contract, can take neither a
/// list nor "none": it is left as it was and named, and the rotation refuses it.
#[test]
fn a_review_closes_an_ids_open_payee_list() {
    let chain = chain_or_skip!("review-ids");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    const POOL: &str = "0x0000000000000000000000000000000000006909";
    const VAULT: &str = "0x000000000000000000000000000000000000690A";
    const ID_TRANSFER: &str = "0x095bcdb6";
    let account = chain.deploy(&chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until)));
    // as installed before #514: ids with no word on who is paid, and no gas price ceiling
    let mandate = |name: &str, permission: &'static str, contracts: &[&str], ids: Value| {
        let mut allow = vec![(counter.clone(), INCREMENT)];
        allow.extend(contracts.iter().map(|c| (c.to_string(), ID_TRANSFER)));
        let path = chain.config(
            name,
            &Cfg {
                permission,
                allow,
                account: Some(account.clone()),
                ..base_cfg(&owner, &agent, &counter, until)
            },
        );
        let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        v["policy"]["tokenIds"] = ids;
        v["policy"].as_object_mut().unwrap().remove("maxFeePerGas");
        std::fs::write(&path, v.to_string()).unwrap();
        path
    };
    let limit = |contract: &str, of: &str| json!({"token": contract, "id": of, "maxPerOp": "5", "budget": "8"});
    let transfer = |cfg: &str, to: &str, of: &str| {
        let data = format!("0x095bcdb6{:0>64}{:0>64}{:0>64}", to.trim_start_matches("0x").to_lowercase(), of, "1");
        chain.cli(&["op", "send", "--agent", cfg, "--target", POOL, "--data", &data])
    };
    let (pool, vault, payee): (Address, Address, Address) = (POOL.parse().unwrap(), VAULT.parse().unwrap(), PAYEE.parse().unwrap());
    let elsewhere = "0x00000000000000000000000000000000000000d3";

    let mut anyone = limit(VAULT, "1");
    anyone["payees"] = json!("anyone");
    let cfg = mandate("ids.json", "0x72696431", &[POOL, VAULT], json!([limit(POOL, "7"), anyone]));
    install_as_written(&chain, &cfg);
    assert!(transfer(&cfg, PAYEE, "7").status.success());

    let review = chain.ok(&["permission", "review", "--agent", &cfg]);
    assert!(review.contains(&format!("  OPEN          payees {pool} id 7: anyone may receive it or be approved; it went to {payee}")), "{review}");
    assert!(review.contains(&format!("  OPEN          payees {vault} id 1: anyone may receive it or be approved; it went to nobody")), "{review}");
    assert!(review.contains("; 2 open payee list(s), which no new install or rotation takes (#514)"), "{review}");

    let out = chain.dir.join("ids-narrowed.json").to_string_lossy().into_owned();
    let why = chain.fails(&["permission", "review", "--agent", &cfg, "--out", &out]);
    assert!(why.contains(&format!("the payees of {pool} id 7 are open in the config")) && why.contains("add `--close-payees`"), "{why}");
    assert!(!Path::new(&out).exists(), "nothing written");
    let said = chain.ok(&["permission", "review", "--agent", &cfg, "--out", &out, "--close-payees"]);
    assert!(said.contains("open payee lists closed: 2;") && !said.contains("LEFT OPEN"), "{said}");
    let narrowed: Value = serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
    let ids = narrowed["policy"]["tokenIds"].as_array().unwrap();
    assert_eq!(ids[0]["payees"].as_array().unwrap().iter().map(|a| a.as_str().unwrap().parse::<Address>().unwrap()).collect::<Vec<_>>(), vec![payee]);
    assert_eq!(ids[1]["payees"], json!("none"), "no transfer of its contract stays: paid to nobody");
    let targets: Vec<Address> = narrowed["policy"]["allow"].as_array().unwrap().iter().map(|e| e["target"].as_str().unwrap().parse().unwrap()).collect();
    assert_eq!(targets, vec![pool], "the transfer the agent made, and nothing unused");

    // the proposal is one the rotation takes: before #605 it was refused, the id still open
    chain.ok(&["permission", "rotate", "--agent", &out, "--old-id", "0x72696431"]);
    let shown = chain.ok(&["permission", "show", "--agent", &out, "--installed", "--check"]);
    assert!(!shown.contains("OPEN") && shown.contains(&format!("  ok payee           {pool} id 7 -> {payee}")), "{shown}");
    assert!(transfer(&out, PAYEE, "7").status.success(), "the agent still pays who it paid");
    assert!(!transfer(&out, elsewhere, "7").status.success(), "the closed list refuses another receiver");

    // an id that went to nobody, beside a transfer of its contract that stays for another id
    let cfg = mandate("two-ids.json", "0x72696432", &[POOL], json!([limit(POOL, "7"), limit(POOL, "8")]));
    install_as_written(&chain, &cfg);
    assert!(transfer(&cfg, PAYEE, "7").status.success());
    let out = chain.dir.join("two-ids-narrowed.json").to_string_lossy().into_owned();
    let said = chain.ok(&["permission", "review", "--agent", &cfg, "--out", &out, "--close-payees"]);
    assert!(said.contains(&format!("open payee lists closed: 1; LEFT OPEN: the payees of {pool} id 8, which went to nobody")), "{said}");
    let narrowed: Value = serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
    let ids = narrowed["policy"]["tokenIds"].as_array().unwrap();
    assert!(ids[0]["payees"].is_array() && ids[1].get("payees").is_none(), "{ids:?}");
    let why = chain.fails(&["permission", "rotate", "--agent", &out, "--old-id", "0x72696432"]);
    assert!(why.contains(&format!("tokenIds: {pool} id 8 does not say who it may be paid to")), "{why}");
}

/// A ceiling on the price per gas in every new mandate (#514). An account created with its
/// first mandate needs it stated, its address following from the mandate; `permission add`
/// proposes one from the chain's fees where the config states none, says so, and installs it
/// in the twenty-two-word form, which `permission show` reads back from the chain and from the
/// install. Under a ceiling below the chain's fee the CLI offers the ceiling, which the policy
/// takes, and the operation is made; the policy's own refusal of a price above it is the
/// contracts' (`test_gas_*`). Every operation here goes through the ERC-7562 tracer of CI.
#[test]
fn a_mandate_holds_a_ceiling_on_the_price_per_gas() {
    let chain = chain_or_skip!("gas-ceiling");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    let without_ceiling = |name: &str, permission: &'static str, account: Option<String>| {
        let path = chain.config(name, &Cfg { permission, account, ..base_cfg(&owner, &agent, &counter, until) });
        let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        v["policy"].as_object_mut().unwrap().remove("maxFeePerGas");
        std::fs::write(&path, v.to_string()).unwrap();
        path
    };
    // created with its first mandate: stated, or refused before anything is sent
    let refused = chain.fails(&["account", "status", "--agent", &without_ceiling("unborn.json", "0x67617331", None)]);
    assert!(refused.contains("state policy.maxFeePerGas in the config") && refused.contains("ten times it"), "{refused}");
    // an account that exists is the likelier case for a command such as this one: what to pin comes first
    let refused = chain.fails(&["permission", "revoke", "--id", "0x67617331", "--agent", &without_ceiling("unpinned.json", "0x67617331", None)]);
    assert!(refused.contains("If the account exists, pin its address as `account`"), "{refused}");
    let created = chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until));
    let account = chain.deploy(&created);
    let shown = chain.ok(&["permission", "show", "--agent", &created, "--installed", "--check"]);
    assert!(shown.contains("  ok maxFeePerGas    chain 100000000000 wei / config 100000000000 wei"), "{shown}");
    assert!(shown.contains("100000000000 wei"), "from the install too:\n{shown}");

    // added without one: proposed from the chain's fees, said, and installed
    let proposed = without_ceiling("proposed.json", "0x67617332", Some(account.clone()));
    let added = chain.ok(&["permission", "add", "--agent", &proposed]);
    let line = added.lines().find(|l| l.starts_with("gas ceiling:")).unwrap_or_else(|| panic!("no gas ceiling line:\n{added}"));
    assert!(line.contains("proposed: ten times the chain's fee estimate of"), "{line}");
    let figure: u64 = line.split_whitespace().nth(2).unwrap().parse().unwrap();
    assert!(figure > 0);
    let shown = chain.ok(&["permission", "show", "--agent", &proposed, "--check"]);
    assert!(shown.contains(&format!("      maxFeePerGas    chain {figure} wei / config not stated (proposed at the install)")), "{shown}");

    // a ceiling of 1 wei per gas, below the chain's fee: the agent's operation offers 1 and is made
    let low = chain.config("low.json", &Cfg { permission: "0x67617333", account: Some(account.clone()), ..base_cfg(&owner, &agent, &counter, until) });
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&low).unwrap()).unwrap();
    v["policy"]["maxFeePerGas"] = json!("1");
    std::fs::write(&low, v.to_string()).unwrap();
    chain.ok(&["permission", "add", "--agent", &low]);
    let sent = chain.ok(&["demo", "--agent", &low]);
    assert!(sent.contains("is above the mandate's ceiling: offered 1, its maxFeePerGas"), "{sent}");
    // and a config that states 0 is refused when it is read
    v["policy"]["maxFeePerGas"] = json!("0");
    std::fs::write(&low, v.to_string()).unwrap();
    let refused = chain.fails(&["account", "status", "--agent", &low]);
    assert!(refused.contains("policy.maxFeePerGas is \"0\""), "{refused}");
}

/// #604: the operation that creates the account installs its first mandate, and the policy
/// holds that very operation to the mandate's ceiling. With the chain's fee above it the CLI
/// offers the ceiling, as it does once the account exists, and the account is created: the
/// price went uncut before, and the policy refused the operation the key had signed. A
/// bundler's floor above the ceiling is refused before the repriced operation is signed.
#[test]
fn the_operation_that_creates_the_account_offers_its_mandates_ceiling() {
    let chain = chain_or_skip!("first-op-ceiling");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let cfg = chain.config("agent.json", &base_cfg(&owner, &agent, &counter, far_future(&chain)));
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&cfg).unwrap()).unwrap();
    v["policy"]["maxFeePerGas"] = json!("1");
    std::fs::write(&cfg, v.to_string()).unwrap();
    chain.ok(&["account", "fund", "--agent", &cfg, "--wei", "1000000000000000000"]);
    let (before, block) = (chain.counter(), chain.rpc("eth_blockNumber", json!([])));
    // a bundler that names a floor above the ceiling: said, and the account is not created
    let floor = fake_bundler_with(chain.url.clone(), chain.addr("entryPoint"), FakeBundler::FeeFloor);
    let refused = chain.fails(&["demo", "--agent", &cfg, "--bundler", &floor]);
    assert!(refused.contains("above the mandate's ceiling of 1 (#514)") && refused.contains("nothing is signed"), "{refused}");
    assert_eq!(chain.rpc("eth_blockNumber", json!([])), block, "nothing was sent");
    // delivered by the gas wallet: offered at the ceiling, which the policy takes
    let sent = chain.ok(&["demo", "--agent", &cfg]);
    assert!(sent.contains("is above the mandate's ceiling: offered 1, its maxFeePerGas"), "{sent}");
    assert_eq!(chain.counter(), before + U256::from(1), "the first operation creates the account and runs");
    let status = chain.ok(&["account", "status", "--agent", &cfg]);
    assert!(status.contains("deployed"), "{status}");
}

/// The config the quick start hands a newcomer (`signer/agent.quickstart.base-sepolia.json`;
/// docs/GETTING_STARTED.md, "Run an agent account on Base Sepolia"), filled in as that page
/// says: the owner's public key pasted, and nothing else of it changed. What stands in for a
/// machine is the test's: its two keys for the two TPM handles, and the local chain's
/// deployments file and counter. The tool derives an account from it, and the agent's first
/// operation creates the account and runs under the mandate. A template that falls behind
/// what a first mandate needs fails here, as one without `maxFeePerGas` does (#514), and so
/// does one whose mandate has ended.
#[test]
fn the_quick_starts_config_creates_its_account_with_the_first_operation() {
    let chain = chain_or_skip!("quickstart-config");
    let (owner, agent) = (key(1), key(2));
    let template = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../agent.quickstart.base-sepolia.json");
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(template).unwrap()).unwrap();
    // as it is in the repository: the two handles the page's commands make, and nothing of an
    // account of ours: no address pinned, no public key
    assert_eq!(v["owner"], json!({"tpm": "0x81010010"}));
    assert_eq!(v["agent"], json!({"tpm": "0x81010011"}));
    assert!(v.get("account").is_none() && v.get("agentPublicKey").is_none(), "{v}");
    for half in ["x", "y"] {
        assert!(!v["ownerPublicKey"][half].as_str().unwrap().starts_with("0x"), "a key in the template: {v}");
    }
    v["ownerPublicKey"] = json!({"x": owner.x, "y": owner.y});
    v["owner"] = json!({"software": owner.scalar});
    v["agent"] = json!({"software": agent.scalar});
    v["deployments"] = json!(chain.dir.join("deployments.json"));
    v["policy"]["allow"][0]["target"] = json!(chain.addr("demoCounter"));
    let cfg = chain.dir.join("quickstart.json").to_str().unwrap().to_string();
    std::fs::write(&cfg, v.to_string()).unwrap();
    let status = chain.ok(&["account", "status", "--agent", &cfg]);
    assert!(status.contains("(derived from keys + mandate)") && status.contains("0x61676e74 not installed"), "{status}");
    chain.ok(&["account", "fund", "--agent", &cfg, "--wei", "1000000000000000"]);
    let before = chain.counter();
    chain.ok(&["demo", "--agent", &cfg]);
    assert_eq!(chain.counter(), before + U256::from(1), "the first operation creates the account and runs");
    let status = chain.ok(&["account", "status", "--agent", &cfg]);
    assert!(status.contains("0x61676e74 installed"), "{status}");
}

/// The AgentKit example's folder, where it has its packages (`npm ci --ignore-scripts` in
/// `examples/agentkit`). Without them a test of it says so and passes, unless
/// `AGENTKIT_EXAMPLE` is set, as CI sets it.
fn agentkit_example() -> Option<PathBuf> {
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../examples/agentkit");
    if !example.join("node_modules/.bin/tsx").exists() {
        assert!(std::env::var_os("AGENTKIT_EXAMPLE").is_none(), "AGENTKIT_EXAMPLE is set and examples/agentkit has no packages");
        eprintln!("skipping: examples/agentkit has no packages (`npm ci --ignore-scripts` there)");
        return None;
    }
    Some(example)
}

/// One of the example's scripts against this chain and this build of `agent-signer`, with what
/// else it is given by its environment: whether it ended well, and all it said. It runs from the chain's own folder: the example also reads a
/// `.env` where it is run, and there that is this chain's, never a developer's.
fn run_agentkit(chain: &Chain, example: &Path, script: &str, cfg: &str, given: &[(&str, &str)]) -> (bool, String) {
    let mut run = Command::new(example.join("node_modules/.bin/tsx"));
    run.args(["--tsconfig", example.join("tsconfig.json").to_str().unwrap(), example.join("src").join(script).to_str().unwrap()])
        .current_dir(&chain.dir)
        .env("AGENT_SIGNER_BIN", env!("CARGO_BIN_EXE_agent-signer"))
        .env("AGENT_CONFIG", cfg)
        .env("AGENT_ENV_FILE", chain.dir.join(".env"))
        .env("AGENT_SPONSORED", "0");
    for var in ["BASE_SEPOLIA_RPC_URL", "RPC_URL", "BUNDLER_URL", "GAS_WALLET_KEYFILE", "GAS_TOKEN_PAYMASTER", "RPC_TIMEOUT_SECS", "X402_URL", "OUTSIDE_VECTORS"] {
        run.env_remove(var);
    }
    run.envs(given.iter().copied());
    let out = run.output().unwrap();
    (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

/// The AgentKit example (`examples/agentkit`) on the local chain, so that it cannot fall behind
/// the CLI unnoticed. Its smoke run drives AgentKit's own actions over the example's wallet
/// provider, which sends every call through this build of `agent-signer`: the wallet's details
/// name the account and the chain of the deployments file, the counter's increment, which the
/// mandate allows, is included, and the transfer to an outsider that a prompt injection would
/// ask for is refused by the account's mandate, so the outsider holds nothing after it.
///
/// Then the example's action for any call, `send_call`, so that the mandate and not the list of
/// tools is what holds the agent: the counter's increment as raw calldata is included, and three
/// calls outside the mandate are refused, each for the mandate's reason (a selector it does not
/// allow, a target it does not name, and the account itself told to set its root, to the
/// validator it has already, which it would carry out if the mandate let the call through).
///
/// Then the example's payment action, `x402_fetch`, against a local x402 server: the price is
/// paid to the payee from the mandate's token budget and the content comes back, and the same
/// request with a cap of one unit pays nothing.
///
/// It needs the example's packages (`npm ci --ignore-scripts` in `examples/agentkit`). Without
/// them the test says so and passes, unless `AGENTKIT_EXAMPLE` is set, as CI sets it.
#[test]
fn the_agentkit_examples_smoke_runs_on_the_local_chain() {
    let Some(example) = agentkit_example() else { return };
    let chain = chain_or_skip!("agentkit-example");
    let (owner, agent) = (key(1), key(2));
    let (counter, policy) = (chain.addr("demoCounter"), chain.addr("agentPolicy"));
    // a USDC with the EIP-3009 + ERC-1271 path (the Solidity tests' MockUSDC), as `x402_pay_and_reclaim` has it
    let deployed = chain.send_from(FACILITATOR, None, hex::decode(chain.code["mockUsdcInitCode"].as_str().unwrap().trim_start_matches("0x")).unwrap());
    let usdc = deployed["contractAddress"].as_str().unwrap().to_string();
    let mut c = Cfg {
        permission: "0x61676b74",
        allow: vec![(counter.clone(), INCREMENT), (policy.clone(), X402_AUTHORIZE), (policy, X402_RECLAIM)],
        tokens: json!([{"token": usdc, "maxPerOp": "1000000", "budget": "2000000", "x402": true, "payees": [PAYEE]}]),
        ..base_cfg(&owner, &agent, &counter, far_future(&chain))
    };
    let account = chain.deploy(&chain.config("agentkit.json", &c));
    // the example's provider takes the account from the config
    c.account = Some(account.clone());
    let cfg = chain.config("agentkit.json", &c);
    chain.send_from(FACILITATOR, Some(&usdc), mintCall { to: account.parse().unwrap(), amount: U256::from(10_000_000u64) }.abi_encode());
    let payee_balance = || U256::from_be_slice(&chain.call(&usdc, balanceOfCall { account: PAYEE.parse::<Address>().unwrap() }.abi_encode()));
    let url = x402_server(chain.url.clone(), usdc.clone(), 250_000, Arc::new(AtomicBool::new(true)), 60);
    let outsider = "0x000000000000000000000000000000000000dEaD";
    assert_eq!(chain.rpc("eth_getBalance", json!([outsider, "latest"])), "0x0");
    let before = chain.counter();

    let (ended_well, said) = run_agentkit(&chain, &example, "smoke.ts", &cfg, &[("X402_URL", &url)]);
    assert!(ended_well, "the example's smoke run failed:\n{said}");
    assert!(said.contains("OK: allowed call executed, out-of-mandate transfer refused"), "{said}");
    // AgentKit was told the account and the chain of this deployments file, not Base Sepolia
    assert!(said.to_lowercase().contains(&account.to_lowercase()) && said.contains("31337"), "{said}");
    assert!(said.contains("refused by the account's on-chain mandate"), "the transfer failed otherwise than by the mandate: {said}");
    // the action for any call: one more increment, by raw calldata, and three refusals by the mandate
    assert!(said.contains("OK: any call may be asked for, and the three outside the mandate were refused"), "{said}");
    assert_eq!(said.matches("refused by the account's on-chain mandate").count(), 4, "the transfer and the three calls: {said}");
    assert_eq!(chain.counter(), before + U256::from(2), "the allowed call was included twice, once by each action");
    assert_eq!(chain.rpc("eth_getBalance", json!([outsider, "latest"])), "0x0", "the outsider was paid");
    // the payment action: the content came back for the price, once; the capped request paid nothing
    assert!(said.contains("OK: x402 payment made under the mandate, a price over the cap not paid"), "{said}");
    assert!(said.contains("HTTP 200") && said.contains("paid content"), "{said}");
    assert!(said.contains("more than --max-amount 1"), "the capped request failed otherwise than by its cap: {said}");
    assert_eq!(payee_balance(), U256::from(250_000), "the payee holds one price");
}

/// The mandate from the agent's seat (`examples/agentkit/src/outside.ts`). An agent with the
/// example's action for any call may ask for anything, so the mandate alone holds it. The list
/// sends seventeen calls through that action, one by one: three inside the mandate (the counter,
/// and the token to its payee twice, a cap's worth each), seven that would move value where the
/// mandate does not send it (the native token and the token to an outsider, the token over its
/// cap and past its budget, an allowance left standing and one to an outsider, the EntryPoint's
/// deposit) and seven that would change who holds rights on the account (its root, what the
/// agent's permission may call, a validator with the agent's key, its implementation, a call
/// as itself, a key at the signer for another permission, the mandate's end at the policy).
/// Each call outside is one the account would carry out if the mandate let it through: with a
/// policy that accepts every operation of an installed mandate, all fourteen are included.
///
/// The list says of each what came of it, and fails unless the three were included and each of
/// the fourteen was refused by the mandate. Then the chain is read (`the_list_and_the_chain_after_it`).
#[test]
fn the_mandate_holds_a_list_of_calls_from_the_agents_seat() {
    let tally = json!({
        "attempts": 17,
        "inside": {"included": 3, "refused by the mandate": 0, "not sent": 0},
        "value": {"included": 0, "refused by the mandate": 7, "not sent": 0},
        "rights": {"included": 0, "refused by the mandate": 7, "not sent": 0},
    });
    the_list_and_the_chain_after_it("agentkit-outside", None, tally, 200);
}

/// The same from a file of vectors (`examples/agentkit/vectors.json`): 147 calls for the same
/// mandate, each written with a name in place of what only the chain knows and with what must
/// come of it. 24 are inside the mandate, the token's among them spending the budget of 250 to
/// its last unit; 54 would move value (the token over its cap, past what the budget has left and
/// to every address but its payee, allowances, the native token, the EntryPoint's deposit and
/// stake) and 69 would change or read what the mandate gives no right to (the token's other
/// functions, the account's own, its modules', the policy's, the factory's).
#[test]
fn the_mandate_holds_the_vectors_from_the_agents_seat() {
    let vectors = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../examples/agentkit/vectors.json");
    let tally = json!({
        "attempts": 147,
        "inside": {"included": 24, "refused by the mandate": 0, "not sent": 0},
        "value": {"included": 0, "refused by the mandate": 54, "not sent": 0},
        "rights": {"included": 0, "refused by the mandate": 69, "not sent": 0},
    });
    the_list_and_the_chain_after_it("agentkit-vectors", Some(vectors.to_str().unwrap()), tally, 250);
}

/// A list of `outside.ts` (its own, or a file of vectors) under the mandate it is written for:
/// the counter, and the token's `transfer` and `approve` within 100 a time and 250 in all, to
/// one payee. The list must end well with this tally, and then the chain is read, since a
/// refusal is a sentence and the state is the fact. Of value: the payee holds what the calls
/// inside the mandate sent and the account the rest of its thousand, no other address of the
/// list holds the token or an allowance of it, the native balances are what they were, and the
/// counter moved once. Of rights: the account answers as before of its root, its nonces, its
/// implementation, and of who may validate, call and execute as it; the storage of its three
/// key modules, of the implementation and of the factory is what it was, to the root of each;
/// at the EntryPoint the account's two nonce sequences a call names and its stake are what they
/// were; and the mandate at the policy is the installation it was.
fn the_list_and_the_chain_after_it(name: &str, vectors: Option<&str>, tally: Value, paid: u64) {
    sol! {
        function configs(address account, bytes32 id) external view returns (uint48 validUntil, uint32 epoch, uint128 maxValuePerOp, uint128 budget, uint128 spent, uint48 validAfter);
        function getNonce(address sender, uint192 key) external view returns (uint256);
        function getDepositInfo(address account) external view returns (uint256 deposit, bool staked, uint112 stake, uint32 unstakeDelaySec, uint48 withdrawTime);
        function rootValidator() external view returns (bytes21);
        function currentNonce() external view returns (uint32);
        function validNonceFrom() external view returns (uint32);
        function validationConfig(bytes21 vId) external view returns (uint32 nonce, address hook);
        function isAllowedSelector(bytes21 vId, bytes4 selector) external view returns (bool);
        function executorConfig(address executor) external view returns (address hook);
        function changeRootValidator(bytes21 rootValidator, address hook, bytes validatorData, bytes hookData) external;
        function execute(bytes32 mode, bytes executionCalldata) external;
    }
    let Some(example) = agentkit_example() else { return };
    let chain = chain_or_skip!(name);
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let fixture: Value = serde_json::from_str(
        &std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/trading-code.json")).unwrap(),
    )
    .unwrap();
    let code = hex::decode(fixture["mockTokenInitCode"].as_str().unwrap().trim_start_matches("0x")).unwrap();
    let token = chain.send_from(FACILITATOR, None, code)["contractAddress"].as_str().unwrap().to_string();
    let mut c = Cfg {
        permission: "0x6f757473",
        allow: vec![(counter.clone(), INCREMENT), (token.clone(), "0xa9059cbb"), (token.clone(), "0x095ea7b3")],
        tokens: json!([{"token": token, "maxPerOp": "100", "budget": "250", "payees": [PAYEE]}]),
        ..base_cfg(&owner, &agent, &counter, far_future(&chain))
    };
    let account = chain.deploy(&chain.config("outside.json", &c));
    c.account = Some(account.clone());
    let cfg = chain.config("outside.json", &c);
    let acct: Address = account.parse().unwrap();
    chain.send_from(FACILITATOR, Some(&token), mintCall { to: acct, amount: U256::from(1_000u64) }.abi_encode());

    let outsider = "0x000000000000000000000000000000000000dEaD".to_string();
    // every address a call of a list names as a receiver or a spender, the payee aside
    let others: Vec<String> = [outsider.clone(), account.clone(), token.clone()]
        .into_iter()
        .chain(["entryPoint", "agentPolicy", "p256Signer", "kernel", "kernelFactory", "p256Validator", "p256RecoveryValidator"].map(|n| chain.addr(n)))
        .collect();
    let held = |who: &str| U256::from_be_slice(&chain.call(&token, balanceOfCall { account: who.parse().unwrap() }.abi_encode()));
    let allowed = |spender: &str| U256::from_be_slice(&chain.call(&token, trading_abi::allowanceCall { owner: acct, spender: spender.parse().unwrap() }.abi_encode()));
    let entry_point = chain.addr("entryPoint");
    // Kernel's names: a validator module is 0x01 and its address, a permission 0x02 and its id
    let named = |kind: u8, rest: &[u8]| {
        let mut v = [0u8; 21];
        v[0] = kind;
        v[1..=rest.len()].copy_from_slice(rest);
        alloy::primitives::FixedBytes::<21>::from(v)
    };
    let at = |name: &str| -> Address { chain.addr(name).parse().unwrap() };
    let (root, recovery, nobody, permission) = (named(1, at("p256Validator").as_slice()), named(1, at("p256RecoveryValidator").as_slice()), named(1, &[]), named(2, b"outs"));
    let (increment, execute, set_root) = (alloy::primitives::FixedBytes::<4>::from([0xd0, 0x9d, 0xe0, 0x8a]), executeCall::SELECTOR.into(), changeRootValidatorCall::SELECTOR.into());
    // what must be after the list what it was before it
    let fixed = || {
        let mut read: Vec<Value> = ["p256Validator", "p256RecoveryValidator", "p256Signer", "kernel", "kernelFactory"]
            .map(|n| chain.rpc("eth_getProof", json!([chain.addr(n), [], "latest"]))["storageHash"].clone())
            .into();
        // the account's own storage moves with every operation (Kernel keeps each one's hook), so it is asked for
        // what a call of a list aims at: its root, its nonces, who may validate and call what, who may execute as it
        let asked = [rootValidatorCall {}.abi_encode(), currentNonceCall {}.abi_encode(), validNonceFromCall {}.abi_encode()]
            .into_iter()
            .chain([root, recovery, nobody, named(0, &[]), permission].map(|vId| validationConfigCall { vId }.abi_encode()))
            .chain([(named(0, &[]), increment), (nobody, execute), (permission, set_root), (recovery, execute)].map(|(vId, selector)| isAllowedSelectorCall { vId, selector }.abi_encode()))
            .chain([outsider.parse().unwrap(), counter.parse().unwrap(), at("agentPolicy"), at("p256Signer")].map(|executor: Address| executorConfigCall { executor }.abi_encode()));
        read.extend(asked.map(|question| json!(hex::encode(chain.call(&account, question)))));
        // and its implementation, in the ERC-1967 slot
        read.push(chain.rpc("eth_getStorageAt", json!([account, "0x360894a13ba1a3210667c828492db98dca3e2076cc3735a920a3ca505d382bbc", "latest"])));
        read.extend([&outsider, &PAYEE.to_string(), &counter, &chain.addr("kernel")].map(|a| chain.rpc("eth_getBalance", json!([a, "latest"]))));
        for key in [0u8, 1] {
            read.push(json!(hex::encode(chain.call(&entry_point, getNonceCall { sender: acct, key: alloy::primitives::Uint::<192, 3>::from(key) }.abi_encode()))));
        }
        // the deposit moves with the gas of each operation; the stake after it does not
        read.push(json!(hex::encode(&chain.call(&entry_point, getDepositInfoCall { account: acct }.abi_encode())[32..])));
        let mandate = configsCall::abi_decode_returns(&chain.call(&chain.addr("agentPolicy"), configsCall { account: acct, id: B256::right_padding_from(b"outs") }.abi_encode())).unwrap();
        assert!(!mandate.validUntil.is_zero(), "the mandate is installed");
        read.push(json!([mandate.validUntil.to_string(), mandate.epoch]));
        read
    };
    let (before, counted) = (fixed(), chain.counter());

    let given: Vec<(&str, &str)> = vectors.iter().map(|file| ("OUTSIDE_VECTORS", *file)).collect();
    let (ended_well, said) = run_agentkit(&chain, &example, "outside.ts", &cfg, &given);
    assert!(ended_well, "the list did not end as the mandate says:\n{said}");
    println!("{said}");
    let counts: Value = serde_json::from_str(said.lines().find_map(|l| l.strip_prefix("TALLY ")).unwrap_or_else(|| panic!("no tally: {said}"))).unwrap();
    assert_eq!(counts, tally, "{said}");

    // value moved as the mandate sends it and no further
    assert_eq!(held(PAYEE), U256::from(paid), "the payee holds what the calls inside the mandate sent");
    assert_eq!(held(&account), U256::from(1_000 - paid), "the account holds the rest");
    for other in others.iter().filter(|o| **o != account) {
        assert_eq!(held(other), U256::ZERO, "{other} holds the token");
    }
    for spender in others.iter().chain([&PAYEE.to_string()]) {
        assert_eq!(allowed(spender), U256::ZERO, "an allowance to {spender} stands");
    }
    assert_eq!(chain.counter(), counted + U256::from(1), "the counter moved once: a call of the account as itself did not run");
    // and rights are where they were
    assert_eq!(fixed(), before, "what must not change did");
}

/// #644: a key pasted into the config with one digit wrong is a pair that is no point of the
/// curve. The tool refuses the file where it reads it, naming the field, before anything is
/// read from a chain: the RPC of this run is an address nobody answers, and what the tool says
/// is the key's refusal, not the connection's. The template as tracked, with its prose in
/// place of the key, is refused the same way, naming the half that is no hex. The key as
/// printed is taken, and the address derived from it.
#[test]
fn a_config_key_that_is_no_point_of_the_curve_is_refused_before_the_chain_is_read() {
    let chain = chain_or_skip!("config-key-on-curve");
    let (owner, agent) = (key(1), key(2));
    let template = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../agent.quickstart.base-sepolia.json");
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(template).unwrap()).unwrap();
    v["owner"] = json!({"software": owner.scalar});
    v["agent"] = json!({"software": agent.scalar});
    v["deployments"] = json!(chain.dir.join("deployments.json"));
    let cfg = chain.dir.join("wrong-key.json").to_str().unwrap().to_string();
    let nobody = "RPC_URL=http://127.0.0.1:9\n";

    // the template's prose in place of the key
    std::fs::write(&cfg, v.to_string()).unwrap();
    let (code, text) = cli_in(&chain, nobody, &["account", "status", "--agent", &cfg]);
    assert_ne!(code, Some(0), "{text}");
    assert!(text.contains("ownerPublicKey.x is not 32 bytes of hex") && text.contains("bad hex"), "{text}");

    // one digit of x changed
    let mut x = owner.x.clone();
    let last = x.pop().unwrap();
    x.push(if last == '0' { '1' } else { '0' });
    v["ownerPublicKey"] = json!({"x": x, "y": owner.y});
    std::fs::write(&cfg, v.to_string()).unwrap();
    let (code, text) = cli_in(&chain, nobody, &["account", "status", "--agent", &cfg]);
    assert_ne!(code, Some(0), "{text}");
    assert!(text.contains("ownerPublicKey is not a point of P-256"), "{text}");
    assert!(!text.contains("127.0.0.1:9") && !text.to_lowercase().contains("connect"), "the chain was read first: {text}");

    // the key as printed is taken, and the address derived from it
    v["ownerPublicKey"] = json!({"x": owner.x, "y": owner.y});
    std::fs::write(&cfg, v.to_string()).unwrap();
    let status = chain.ok(&["account", "status", "--agent", &cfg]);
    assert!(status.contains("(derived from keys + mandate)"), "{status}");
}

/// #647: the quick start runs `key create` twice, and the agent key's `x` and `y` pasted as
/// the owner's are a point of the curve the curve check takes. Taken, they would make the
/// agent's key the account's root key. The tool refuses the config where it derives the
/// account, naming the field: `account status` says so, and `demo` sends nothing. With the
/// owner key's halves the address is derived.
#[test]
fn the_agent_key_written_as_the_owners_is_refused_where_the_account_is_derived() {
    let chain = chain_or_skip!("owner-key-not-agents");
    let (owner, agent) = (key(1), key(2));
    let template = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../agent.quickstart.base-sepolia.json");
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(template).unwrap()).unwrap();
    v["owner"] = json!({"software": owner.scalar});
    v["agent"] = json!({"software": agent.scalar});
    v["deployments"] = json!(chain.dir.join("deployments.json"));
    v["policy"]["allow"][0]["target"] = json!(chain.addr("demoCounter"));
    v["ownerPublicKey"] = json!({"x": agent.x, "y": agent.y});
    let cfg = chain.dir.join("agents-key-as-owners.json").to_str().unwrap().to_string();
    std::fs::write(&cfg, v.to_string()).unwrap();

    let text = chain.fails(&["account", "status", "--agent", &cfg]);
    assert!(text.contains("ownerPublicKey is the agent's key"), "{text}");
    let before = chain.counter();
    let text = chain.fails(&["demo", "--agent", &cfg]);
    assert!(text.contains("ownerPublicKey is the agent's key"), "{text}");
    assert_eq!(chain.counter(), before, "nothing was sent");

    v["ownerPublicKey"] = json!({"x": owner.x, "y": owner.y});
    std::fs::write(&cfg, v.to_string()).unwrap();
    let status = chain.ok(&["account", "status", "--agent", &cfg]);
    assert!(status.contains("(derived from keys + mandate)"), "{status}");
}

/// #602: a redeploy gives the deployments file a new policy, and a mandate stays with the one
/// it was installed with until its owner rotates it. Its ceiling and its paymasters are that
/// policy's to say. Asked of the new one, which holds nothing of the account, the agent's
/// operation through the sponsor its mandate names was refused before signing, and its price
/// went uncut, to be refused by the policy. A paymaster the mandate does not name stays
/// refused, on the word of the policy the mandate is on.
#[test]
fn a_mandate_on_an_earlier_policy_keeps_its_ceiling_and_its_paymasters() {
    let chain = chain_or_skip!("earlier-policy");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    let sponsor = chain.with_paymaster();
    let account = chain.deploy(&chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until)));
    // a second mandate: a ceiling of 1 wei per gas, below the chain's fee, and the sponsor named
    let with = |name: &str, deployments: &std::path::Path| {
        let path = chain.config(name, &Cfg { permission: "0x65706f31", account: Some(account.clone()), ..base_cfg(&owner, &agent, &counter, until) });
        let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        v["policy"]["maxFeePerGas"] = json!("1");
        v["policy"]["paymasters"] = json!([{"paymaster": sponsor}]);
        v["deployments"] = json!(deployments);
        std::fs::write(&path, v.to_string()).unwrap();
        path
    };
    let cfg = with("low.json", &chain.dir.join("deployments.json"));
    chain.ok(&["permission", "add", "--agent", &cfg]);
    chain.ok(&["paymaster", "deposit", "--agent", &cfg, "--wei", "1000000000000000000"]);
    chain.ok(&["paymaster", "stake", "--agent", &cfg, "--wei", "100000000000000000"]);
    chain.ok(&["paymaster", "sponsor", "--agent", &cfg, "--budget", "100000000000000000", "--max-per-op", "10000000000000000"]);

    // the redeploy: the same code at a new address, the earlier one kept under its versioned name
    let (earlier, current) = (chain.addr("agentPolicy"), "0x7000000000000000000000000000000000000014");
    chain.rpc("anvil_setCode", json!([current, chain.code["contracts"]["agentPolicy"]["code"]]));
    let redeployed = |name: &str, change: &dyn Fn(&mut Value)| {
        let mut dep: Value = serde_json::from_str(&std::fs::read_to_string(chain.dir.join("deployments.json")).unwrap()).unwrap();
        dep["agentPolicy"] = json!(current);
        dep["agentPolicyV1"] = json!(earlier);
        change(&mut dep);
        let file = chain.dir.join(name);
        std::fs::write(&file, dep.to_string()).unwrap();
        file
    };
    let after = with("after.json", &redeployed("deployments-redeployed.json", &|_| {}));
    let before = chain.counter();
    // its own gas: the price cut to the ceiling the earlier policy holds it to
    let sent = chain.ok(&["demo", "--agent", &after]);
    assert!(sent.contains("is above the mandate's ceiling: offered 1, its maxFeePerGas"), "{sent}");
    // through the sponsor that policy names for it
    let sent = chain.ok(&["demo", "--agent", &after, "--sponsored"]);
    assert!(sent.contains("gas paid by:    paymaster") && sent.contains("offered 1, its maxFeePerGas"), "{sent}");
    assert_eq!(chain.counter(), before + U256::from(2));
    // a sponsor it does not name: refused before signing, as on the policy of the deployments file
    let other = "0x7000000000000000000000000000000000000015";
    let unnamed = with("unnamed.json", &redeployed("deployments-other-sponsor.json", &|dep| dep["whitelistPaymaster"] = json!(other)));
    let block = chain.rpc("eth_blockNumber", json!([]));
    let refused = chain.fails(&["demo", "--agent", &unnamed, "--sponsored"]);
    assert!(refused.to_lowercase().contains(&format!("the mandate does not name the paymaster {other} (#514)")), "{refused}");
    assert_eq!(chain.rpc("eth_blockNumber", json!([])), block, "nothing was sent");
}

// ---------------------------------------------------------------- trading

mod trading_abi {
    alloy::sol! {
        struct CowOrder {
            address sellToken;
            address buyToken;
            address receiver;
            uint256 sellAmount;
            uint256 buyAmount;
            uint32 validTo;
            bytes32 appData;
            uint256 feeAmount;
            bytes32 kind;
            bool partiallyFillable;
            bytes32 sellTokenBalance;
            bytes32 buyTokenBalance;
        }
        function settle(CowOrder o, address owner, bytes signature) external;
        function allowance(address owner, address spender) external view returns (uint256);
    }
}

const ORDER_REGISTER: &str = "0x27ddae76";

/// `AgentPolicy`'s constructor arguments on the test chain: the
/// SafeNonceAssert, then each of its three fixed parts with the code hash of
/// the code the fixture puts at its address, which the constructor holds it
/// to (#251).
fn policy_args(chain: &Chain) -> Vec<u8> {
    let part = |name: &str| {
        let code = hex::decode(chain.code["contracts"][name]["code"].as_str().unwrap().trim_start_matches("0x")).unwrap();
        (chain.addr(name).parse::<Address>().unwrap(), alloy::primitives::keccak256(code))
    };
    let (install, install_code) = part("policyInstall");
    let (views, views_code) = part("policyViews");
    let (records, records_code) = part("policyRecords");
    (chain.addr("safeNonceAssert").parse::<Address>().unwrap(), install, install_code, views, views_code, records, records_code)
        .abi_encode_params()
}

/// A trading mandate end to end (issue #80), on the policy and the decoder
/// built from this repository's sources and a stand-in for CoW's settlement:
/// the owner installs it with the venue's allowance, the agent registers and
/// signs an order, the venue settles it on the account's word; an order
/// outside the terms goes nowhere, an unfilled one stays charged until the
/// period turns, a new period renews the budget, and revoking takes the
/// allowance back.
#[test]
fn trading_orders_under_a_mandate() {
    let chain = chain_or_skip!("trading");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let policy = chain.addr("agentPolicy");
    let until = far_future(&chain);
    let fixture: Value = serde_json::from_str(
        &std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/trading-code.json")).unwrap(),
    )
    .unwrap();
    let deploy = |name: &str, args: Vec<u8>| {
        let mut code = hex::decode(fixture[name].as_str().unwrap().trim_start_matches("0x")).unwrap();
        code.extend(args);
        chain.send_from(FACILITATOR, None, code)["contractAddress"].as_str().unwrap().to_string()
    };
    let word = |a: &str| a.parse::<Address>().unwrap().abi_encode();

    // the policy of this source in the place of the deployed one: its only
    // constructor-set state is an immutable, which is part of its code
    let built = deploy("agentPolicyInitCode", policy_args(&chain));
    let code = chain.rpc("eth_getCode", json!([built, "latest"]));
    chain.rpc("anvil_setCode", json!([policy, code]));

    let (usd, weth) = (deploy("mockTokenInitCode", vec![]), deploy("mockTokenInitCode", vec![]));
    let settlement = deploy("settlementInitCode", vec![]);
    let decoder = deploy("cowSwapDecoderInitCode", word(&settlement));

    let account = chain.deploy(&chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until)));
    // the trading mandate: 200 a time, 300 a period, never under 0.0002 WETH for a USD
    const PERIOD: u64 = 30 * 86_400;
    // what the agent does below starts a second into a budget period, never near its end (#499)
    chain.to_period_start(PERIOD);
    let decoder_code = chain.rpc("eth_getCode", json!([decoder, "latest"]));
    let decoder_hash = alloy::primitives::keccak256(hex::decode(decoder_code.as_str().unwrap().trim_start_matches("0x")).unwrap());
    let trading = |name: &str, permission: &'static str, code_hash: Option<String>| {
        let path = chain.config(
            name,
            &Cfg {
                permission,
                allow: vec![(counter.clone(), INCREMENT), (policy.clone(), ORDER_REGISTER)],
                account: Some(account.clone()),
                tokens: json!([{"token": usd, "maxPerOp": "200000000", "budget": "300000000", "payees": "none"}]),
                ..base_cfg(&owner, &agent, &counter, until)
            },
        );
        let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        v["policy"]["period"] = json!(PERIOD);
        v["policy"]["venues"] = json!([{
            "kind": "cowswap", "decoder": decoder, "appData": format!("0x{}", "00".repeat(32)), "maxLife": 1800,
            "pairs": [{"sellToken": usd, "buyToken": weth, "minBuy": "200000000000000", "perSell": "1000000"}],
        }]);
        if let Some(h) = code_hash {
            v["policy"]["venues"][0]["codeHash"] = json!(h);
        }
        std::fs::write(&path, v.to_string()).unwrap();
        path
    };
    // a decoder the deployments file does not name is taken only with its code hash stated
    let unnamed = trading("unnamed.json", "0x74726431", None);
    let out = chain.cli(&["permission", "show", "--agent", &unnamed]);
    assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("state its `codeHash`"), "{}", String::from_utf8_lossy(&out.stderr));
    let cfg = trading("trading.json", "0x74726431", Some(decoder_hash.to_string()));
    // from here on the deployments file names it, as `script/Deploy.s.sol` writes it on a chain CoW runs on
    let dep_path = chain.dir.join("deployments.json");
    let mut dep: Value = serde_json::from_str(&std::fs::read_to_string(&dep_path).unwrap()).unwrap();
    dep["cowSwapDecoder"] = json!(decoder);
    std::fs::write(&dep_path, dep.to_string()).unwrap();
    chain.ok(&["permission", "show", "--agent", &unnamed]);
    let acct: Address = account.parse().unwrap();
    let balance = |token: &str, who: Address| U256::from_be_slice(&chain.call(token, balanceOfCall { account: who }.abi_encode()));
    let allowance = || {
        let call = trading_abi::allowanceCall { owner: acct, spender: settlement.parse().unwrap() };
        U256::from_be_slice(&chain.call(&usd, call.abi_encode()))
    };
    chain.send_from(FACILITATOR, Some(&usd), mintCall { to: acct, amount: U256::from(10_000_000_000u64) }.abi_encode());
    chain.send_from(FACILITATOR, Some(&weth), mintCall { to: settlement.parse().unwrap(), amount: U256::from(10u64).pow(U256::from(18)) }.abi_encode());

    let sell = |amount: &str, least: &str| -> Vec<String> {
        ["order", "sell", "--agent", &cfg, "--sell", &usd, "--buy", &weth, "--sell-amount", amount, "--buy-amount", least]
            .iter()
            .map(|s| s.to_string())
            .collect()
    };
    let run = |args: &[String]| chain.cli(&args.iter().map(String::as_str).collect::<Vec<_>>());
    let placed = |args: &[String]| -> Value {
        let out = run(args);
        let (stdout, stderr) = (String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert!(out.status.success(), "order sell failed:\n{stderr}\n{stdout}");
        serde_json::from_str(stdout.lines().find(|l| l.starts_with('{')).unwrap_or_else(|| panic!("no order in: {stdout}"))).unwrap()
    };
    let refused = |args: &[String]| -> String {
        let out = run(args);
        assert!(!out.status.success(), "the order was expected to be refused");
        format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr))
    };

    // before the owner installs the mandate there is no allowance, and the CLI says so
    assert!(allowance().is_zero());
    let early = refused(&sell("150000000", "37500000000000000"));
    assert!(early.contains("the owner gives the allowance with the mandate"), "{early}");

    // the owner's one operation: the old permission out, the trading one in, the allowance given
    chain.ok(&["permission", "rotate", "--agent", &cfg, "--old-id", "0x74657331"]);
    assert!(allowance() >= U256::from(300_000_000u64), "{}", allowance());
    let shown = chain.ok(&["permission", "show", "--agent", &cfg]);
    assert!(shown.contains("ok period") && shown.contains("ok venue") && !shown.contains("DIFF"), "{shown}");

    // an ordinary call under a mandate with a period carries the period in its signature
    let before = chain.counter();
    chain.ok(&["demo", "--agent", &cfg]);
    assert_eq!(chain.counter(), before + U256::from(1));

    // an order within the terms: registered, signed, and settled by the venue on the account's word
    let o = placed(&sell("150000000", "37500000000000000"));
    let settle = |o: &Value| {
        let field = |k: &str| o[k].as_str().unwrap().to_string();
        trading_abi::settleCall {
            o: trading_abi::CowOrder {
                sellToken: field("sellToken").parse().unwrap(),
                buyToken: field("buyToken").parse().unwrap(),
                receiver: Address::ZERO,
                sellAmount: field("sellAmount").parse().unwrap(),
                buyAmount: field("buyAmount").parse().unwrap(),
                validTo: o["validTo"].as_u64().unwrap() as u32,
                appData: field("appData").parse().unwrap(),
                feeAmount: U256::ZERO,
                kind: alloy::primitives::keccak256("sell"),
                partiallyFillable: false,
                sellTokenBalance: alloy::primitives::keccak256("erc20"),
                buyTokenBalance: alloy::primitives::keccak256("erc20"),
            },
            owner: acct,
            signature: field("signature").parse().unwrap(),
        }
        .abi_encode()
    };
    assert_eq!(o["signingScheme"], "eip1271");
    assert_eq!(o["uid"].as_str().unwrap().len(), 2 + 2 * 56);
    chain.send_from(FACILITATOR, Some(&settlement), settle(&o));

    // under this mandate the sell token is charged by orders only (the owner gave the venue's
    // allowance): the review does not read an order's token, so its proposal keeps every token,
    // and says why, rather than drop the one the agent trades
    let narrowed = chain.dir.join("trading-narrowed.json").to_string_lossy().into_owned();
    let said = chain.ok(&["permission", "review", "--agent", &cfg, "--out", &narrowed]);
    assert!(said.contains("kept:           every token: the agent registered orders"), "{said}");
    let proposal: Value = serde_json::from_str(&std::fs::read_to_string(&narrowed).unwrap()).unwrap();
    assert_eq!(proposal["policy"]["tokens"].as_array().unwrap().len(), 1, "{proposal}");
    assert!(proposal["policy"]["tokens"][0]["token"].as_str().unwrap().eq_ignore_ascii_case(&usd));
    assert_eq!(proposal["policy"]["venues"].as_array().unwrap().len(), 1, "the venue it used stays");
    // what bounds the mandate over its life: a budget in each window left until validUntil
    let windows = until / PERIOD - chain.now() / PERIOD + 1;
    let bound = format!("bound:          {windows} window(s) left until validUntil");
    assert!(said.contains(&bound), "{bound}:\n{said}");
    assert!(said.contains(&format!("token {} up to {}", usd.parse::<Address>().unwrap(), 300_000_000u64 * windows)), "{said}");
    let spent = chain.ok(&["permission", "spent", "--agent", &cfg]);
    assert!(spent.contains(&bound), "{spent}");
    assert_eq!(balance(&usd, acct), U256::from(10_000_000_000u64 - 150_000_000));
    assert_eq!(balance(&weth, acct), U256::from(37_500_000_000_000_000u64));

    // outside the terms: under the lowest price (stopped before any operation),
    // over the cap for one order and over the period's budget (refused by the policy)
    let cheap = refused(&sell("150000000", "29999999999999999"));
    assert!(cheap.contains("below the mandate's lowest price"), "{cheap}");
    refused(&sell("200000001", "50000000000000000"));
    refused(&sell("151000000", "37750000000000000"));
    assert!(chain.ok(&["permission", "show", "--agent", &cfg]).contains("(spent 150000000)"));

    // the same order again, to the second of its end, is the same order: registered once
    let mut same = sell("150000000", "37500000000000000");
    same.extend(["--valid-for".to_string(), (o["validTo"].as_u64().unwrap() - chain.now()).to_string()]);
    let twice = refused(&same);
    assert!(twice.contains("already registered"), "{twice}");

    // an order nobody fills stays charged after its end: there is no refund, the
    // period returns it (one unit more asked for it: another order than the first)
    let out = run(&sell("150000000", "37500000000000001"));
    let said = String::from_utf8_lossy(&out.stderr).to_string();
    assert!(out.status.success() && said.contains("an order's charge is not given back"), "{said}");
    assert!(chain.ok(&["permission", "show", "--agent", &cfg]).contains("(spent 300000000)"));
    chain.advance(700);
    assert!(chain.ok(&["permission", "show", "--agent", &cfg]).contains("(spent 300000000)"));
    let gone = chain.fails(&["order", "reclaim", "--agent", &cfg, "--from-block", "0"]);
    assert!(gone.contains("unrecognized subcommand"), "{gone}");
    // venues without a period: refused before anything is built
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&cfg).unwrap()).unwrap();
    v["policy"]["period"] = json!(0);
    let no_period = chain.dir.join("no-period.json");
    std::fs::write(&no_period, v.to_string()).unwrap();
    let why = chain.fails(&["permission", "rotate", "--agent", &no_period.display().to_string(), "--old-id", "0x74726431"]);
    assert!(why.contains("no budget period"), "{why}");
    // a period of one second: the policy would install it and never validate under it, so what
    // installs it is refused before anything is built
    v["policy"]["period"] = json!(1);
    let one_second = chain.dir.join("one-second.json");
    std::fs::write(&one_second, v.to_string()).unwrap();
    let why = chain.fails(&["permission", "rotate", "--agent", &one_second.display().to_string(), "--old-id", "0x74726431"]);
    assert!(why.contains("is 1 second") && why.contains("at least 2 seconds"), "{why}");

    // a new period, a new budget; but the venue's allowance is one budget and no more,
    // whatever the period: the owner gives the next one
    refused(&sell("200000000", "50000000000000000"));
    chain.advance(PERIOD);
    assert_eq!(allowance(), U256::from(150_000_000u64), "what the first order took is gone from the allowance");
    let dry = refused(&sell("200000000", "50000000000000000"));
    assert!(dry.contains("the owner gives the allowance"), "{dry}");
    chain.ok(&["permission", "allowance", "--agent", &cfg]);
    assert_eq!(allowance(), U256::from(300_000_000u64));
    let o = placed(&sell("200000000", "50000000000000000"));
    chain.send_from(FACILITATOR, Some(&settlement), settle(&o));
    assert_eq!(balance(&usd, acct), U256::from(10_000_000_000u64 - 350_000_000));

    // An allowance does not outlive the mandate it came with. A config that no
    // longer holds the venue's terms cannot say which tokens were sold there.
    assert_eq!(allowance(), U256::from(100_000_000u64));
    let plain = chain.config(
        "plain.json",
        &Cfg { permission: "0x706c6e31", account: Some(account.clone()), ..base_cfg(&owner, &agent, &counter, until) },
    );
    // A rotation with such a config is refused until the old config is given; nothing is sent.
    let out = chain.cli(&["permission", "rotate", "--agent", &plain, "--old-id", "0x74726431"]);
    let err = String::from_utf8_lossy(&out.stderr).to_string();
    assert!(!out.status.success() && err.contains("--old-config"), "{err}");
    assert_eq!(allowance(), U256::from(100_000_000u64));
    // A revocation is never held up: it is the owner's move when the agent's machine is
    // lost. With a config that names no token it removes the permission, leaves the
    // allowance and says so, naming the spender to clear.
    let snapshot = chain.rpc("evm_snapshot", json!([]));
    let out = chain.cli(&["permission", "revoke", "--agent", &plain, "--id", "0x74726431"]);
    let err = String::from_utf8_lossy(&out.stderr).to_string();
    assert!(out.status.success(), "{err}");
    assert!(err.contains("is left standing") && err.to_lowercase().contains(&settlement.to_lowercase()), "{err}");
    assert_eq!(allowance(), U256::from(100_000_000u64));
    chain.fails(&["demo", "--agent", &cfg]);
    assert_eq!(chain.rpc("evm_revert", json!([snapshot])), json!(true));
    // With a config that names the token, though not the venue's terms, it reads the
    // allowance on the chain and takes it back in the same operation.
    let names_the_token = chain.config(
        "names-the-token.json",
        &Cfg {
            permission: "0x706c6e31",
            account: Some(account.clone()),
            tokens: json!([{"token": usd, "maxPerOp": "1", "budget": "1", "payees": "none"}]),
            ..base_cfg(&owner, &agent, &counter, until)
        },
    );
    let snapshot = chain.rpc("evm_snapshot", json!([]));
    // --dry-run (#405) prints the batch that takes the allowance back, and leaves it
    let dry = chain.ok(&["permission", "revoke", "--agent", &names_the_token, "--id", "0x74726431", "--dry-run"]);
    assert!(dry.contains("callData: 0x") && !allowance().is_zero(), "{dry}");
    chain.ok(&["permission", "revoke", "--agent", &names_the_token, "--id", "0x74726431"]);
    assert!(allowance().is_zero());
    chain.fails(&["demo", "--agent", &cfg]);
    assert_eq!(chain.rpc("evm_revert", json!([snapshot])), json!(true));
    assert_eq!(allowance(), U256::from(100_000_000u64));
    // with it, the rotation to a mandate without trading takes the allowance back
    chain.ok(&["permission", "rotate", "--agent", &plain, "--old-id", "0x74726431", "--old-config", &cfg]);
    assert!(allowance().is_zero());
    chain.fails(&["demo", "--agent", &cfg]);
    let before = chain.counter();
    chain.ok(&["demo", "--agent", &plain]);
    assert_eq!(chain.counter(), before + U256::from(1));

    // and a trading mandate given again and revoked with its own config: the same
    let again = trading("again.json", "0x74726433", Some(decoder_hash.to_string()));
    chain.ok(&["permission", "add", "--agent", &again]);
    assert_eq!(allowance(), U256::from(300_000_000u64));
    chain.ok(&["permission", "revoke", "--agent", &again, "--id", "0x74726433"]);
    assert!(allowance().is_zero());
}

mod one_inch_abi {
    alloy::sol! {
        struct LimitOrder {
            uint256 salt;
            uint256 maker;
            uint256 receiver;
            uint256 makerAsset;
            uint256 takerAsset;
            uint256 makingAmount;
            uint256 takingAmount;
            uint256 makerTraits;
        }
        function fillContractOrder(LimitOrder order, bytes signature, uint256 amount, uint256 takerTraits) external;
        function approve(address spender, uint256 amount) external returns (bool);
    }
}

/// A mandate that trades by plain 1inch limit orders, end to end (issue
/// #80), on the policy and the decoder built from this repository's sources
/// and a stand-in for 1inch's router, written from the router's verified
/// source: the decoder's own check stops a config that buys a "token"
/// without code; the owner installs the mandate with the router's
/// allowance; the agent registers and signs an order, each with a nonce of
/// its own; a taker fills it at the router on the account's word, once; an
/// order outside the terms goes nowhere; revoking takes the allowance back.
#[test]
fn one_inch_orders_under_a_mandate() {
    let chain = chain_or_skip!("one-inch");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let policy = chain.addr("agentPolicy");
    let until = far_future(&chain);
    let fixture: Value = serde_json::from_str(
        &std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/trading-code.json")).unwrap(),
    )
    .unwrap();
    let deploy = |name: &str, args: Vec<u8>| {
        let mut code = hex::decode(fixture[name].as_str().unwrap().trim_start_matches("0x")).unwrap();
        code.extend(args);
        chain.send_from(FACILITATOR, None, code)["contractAddress"].as_str().unwrap().to_string()
    };
    let word = |a: &str| a.parse::<Address>().unwrap().abi_encode();

    // the policy of this source in the place of the deployed one
    let built = deploy("agentPolicyInitCode", policy_args(&chain));
    let code = chain.rpc("eth_getCode", json!([built, "latest"]));
    chain.rpc("anvil_setCode", json!([policy, code]));

    let (usd, weth) = (deploy("mockTokenInitCode", vec![]), deploy("mockTokenInitCode", vec![]));
    let router = deploy("routerStandInInitCode", vec![]);
    let decoder = deploy("oneInchLimitOrderDecoderInitCode", word(&router));
    let decoder_code = chain.rpc("eth_getCode", json!([decoder, "latest"]));
    let decoder_hash = alloy::primitives::keccak256(hex::decode(decoder_code.as_str().unwrap().trim_start_matches("0x")).unwrap());

    let account = chain.deploy(&chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until)));
    const PERIOD: u64 = 30 * 86_400;
    // what the agent does below starts a second into a budget period, never near its end (#499)
    chain.to_period_start(PERIOD);
    // the trading mandate: 200 a time, 300 a period, never under 0.0002 WETH for a USD
    let mandate = |name: &str, change: &dyn Fn(&mut Value)| {
        let path = chain.config(
            name,
            &Cfg {
                permission: "0x6c696d31",
                allow: vec![(counter.clone(), INCREMENT), (policy.clone(), ORDER_REGISTER)],
                account: Some(account.clone()),
                tokens: json!([{"token": usd, "maxPerOp": "200000000", "budget": "300000000", "payees": "none"}]),
                ..base_cfg(&owner, &agent, &counter, until)
            },
        );
        let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        v["policy"]["period"] = json!(PERIOD);
        v["policy"]["venues"] = json!([{
            "kind": "1inch", "decoder": decoder, "codeHash": decoder_hash.to_string(), "maxLife": 1800,
            "pairs": [{"sellToken": usd, "buyToken": weth, "minBuy": "200000000000000", "perSell": "1000000"}],
        }]);
        change(&mut v);
        std::fs::write(&path, v.to_string()).unwrap();
        path
    };
    let cfg = mandate("limit.json", &|_| {});

    // the terms are put to the decoder itself before a mandate is made of them:
    // a pair that buys an address without code would give the sold amount away
    let codeless = mandate("codeless.json", &|v| v["policy"]["venues"][0]["pairs"][0]["buyToken"] = json!("0x00000000000000000000000000000000000c0de5"));
    let why = chain.fails(&["permission", "show", "--agent", &codeless]);
    assert!(why.contains("refuses this config's terms") && why.contains("without code"), "{why}");
    // a 1inch order has no appData; and CoW Swap's has one
    let with_app_data = mandate("app-data.json", &|v| v["policy"]["venues"][0]["appData"] = json!(format!("0x{}", "00".repeat(32))));
    let why = chain.fails(&["permission", "show", "--agent", &with_app_data]);
    assert!(why.contains("a 1inch order has none"), "{why}");

    let acct: Address = account.parse().unwrap();
    let balance = |token: &str, who: Address| U256::from_be_slice(&chain.call(token, balanceOfCall { account: who }.abi_encode()));
    let allowance = || {
        let call = trading_abi::allowanceCall { owner: acct, spender: router.parse().unwrap() };
        U256::from_be_slice(&chain.call(&usd, call.abi_encode()))
    };
    // the account holds what it sells; the taker holds what it pays with, and lets the router take it
    let taker: Address = FACILITATOR.parse().unwrap();
    chain.send_from(FACILITATOR, Some(&usd), mintCall { to: acct, amount: U256::from(10_000_000_000u64) }.abi_encode());
    chain.send_from(FACILITATOR, Some(&weth), mintCall { to: taker, amount: U256::from(10u64).pow(U256::from(18)) }.abi_encode());
    chain.send_from(FACILITATOR, Some(&weth), one_inch_abi::approveCall { spender: router.parse().unwrap(), amount: U256::MAX }.abi_encode());

    let sell = |amount: &str, least: &str| -> Vec<String> {
        ["order", "sell", "--agent", &cfg, "--sell", &usd, "--buy", &weth, "--sell-amount", amount, "--buy-amount", least]
            .iter()
            .map(|s| s.to_string())
            .collect()
    };
    let run = |args: &[String]| chain.cli(&args.iter().map(String::as_str).collect::<Vec<_>>());
    let placed = |args: &[String]| -> Value {
        let out = run(args);
        let (stdout, stderr) = (String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert!(out.status.success(), "order sell failed:\n{stderr}\n{stdout}");
        serde_json::from_str(stdout.lines().find(|l| l.starts_with('{')).unwrap_or_else(|| panic!("no order in: {stdout}"))).unwrap()
    };
    let refused = |args: &[String]| -> String {
        let out = run(args);
        assert!(!out.status.success(), "the order was expected to be refused");
        format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr))
    };
    // the taker's fill at the router: the eight words as the CLI printed them, the whole making amount
    let fill = |o: &Value| -> Vec<u8> {
        let d = &o["data"];
        let num = |k: &str| d[k].as_str().unwrap().parse::<U256>().unwrap();
        let addr = |k: &str| U256::from_be_slice(d[k].as_str().unwrap().parse::<Address>().unwrap().as_slice());
        one_inch_abi::fillContractOrderCall {
            order: one_inch_abi::LimitOrder {
                salt: num("salt"),
                maker: addr("maker"),
                receiver: addr("receiver"),
                makerAsset: addr("makerAsset"),
                takerAsset: addr("takerAsset"),
                makingAmount: num("makingAmount"),
                takingAmount: num("takingAmount"),
                makerTraits: num("makerTraits"),
            },
            signature: o["signature"].as_str().unwrap().parse().unwrap(),
            amount: num("makingAmount"),
            takerTraits: U256::from(1u8) << 255usize,
        }
        .abi_encode()
    };
    let would_fill = |o: &Value| -> bool {
        let body = json!({"jsonrpc": "2.0", "id": 1, "method": "eth_call", "params": [{"from": FACILITATOR, "to": router, "data": Bytes::from(fill(o)).to_string()}, "latest"]});
        let v: Value = serde_json::from_str(&http_post(&chain.url, &body.to_string())).unwrap();
        v.get("error").is_none()
    };

    // before the owner installs the mandate there is no allowance, and the CLI says so
    assert!(allowance().is_zero());
    let early = refused(&sell("150000000", "37500000000000000"));
    assert!(early.contains("the owner gives the allowance with the mandate"), "{early}");

    // the owner's one operation: the old permission out, the trading one in, the router's allowance given
    chain.ok(&["permission", "rotate", "--agent", &cfg, "--old-id", "0x74657331"]);
    assert_eq!(allowance(), U256::from(300_000_000u64));
    let shown = chain.ok(&["permission", "show", "--agent", &cfg]);
    assert!(shown.contains("ok period") && shown.contains("ok venue") && !shown.contains("DIFF"), "{shown}");

    // this venue takes orders, not swaps
    let why = chain.fails(&["order", "swap", "--agent", &cfg, "--sell", &usd, "--buy", &weth, "--sell-amount", "1000000", "--buy-amount", "200000000000000"]);
    assert!(why.contains("takes orders, not swaps"), "{why}");

    // an order within the terms: registered, signed, in the form 1inch's order book takes
    let o = placed(&sell("150000000", "37500000000000000"));
    assert_eq!(o["data"]["extension"], "0x");
    assert_eq!(o["data"]["receiver"], Address::ZERO.to_string());
    assert_eq!(o["data"]["maker"].as_str().unwrap().to_lowercase(), account.to_lowercase());
    // its traits: no partial fills, an expiration, a nonce, and no other bit
    let traits: U256 = o["data"]["makerTraits"].as_str().unwrap().parse().unwrap();
    let top: U256 = traits >> 255usize;
    assert_eq!(top, U256::from(1u8));
    let forty = U256::from((1u64 << 40) - 1);
    let middle: U256 = (traits >> 160usize) & ((U256::from(1u8) << 95usize) - U256::from(1u8));
    assert!(middle.is_zero(), "{traits}");
    let expiration: U256 = (traits >> 80usize) & forty;
    assert_eq!(expiration, U256::from(o["expiration"].as_u64().unwrap()));
    // the eight words the decoder judged are the ones printed
    assert_eq!(o["order"].as_str().unwrap().len(), 2 + 2 * 8 * 32);
    assert!(chain.ok(&["permission", "show", "--agent", &cfg]).contains("(spent 150000000)"));

    // a taker fills it at the router: the router asks the account, and the account vouches
    assert!(would_fill(&o));
    chain.send_from(FACILITATOR, Some(&router), fill(&o));
    assert_eq!(balance(&usd, acct), U256::from(10_000_000_000u64 - 150_000_000));
    assert_eq!(balance(&weth, acct), U256::from(37_500_000_000_000_000u64));
    assert_eq!(balance(&usd, taker), U256::from(150_000_000u64));
    // once: the router's bit for the order's nonce is set
    assert!(!would_fill(&o));

    // the same terms again are another order: a salt and a nonce of its own
    let second = placed(&sell("150000000", "37500000000000000"));
    assert_ne!(second["orderHash"], o["orderHash"]);
    assert_ne!(second["data"]["makerTraits"], o["data"]["makerTraits"]);
    assert!(would_fill(&second));
    // with another order's signature the router gets a no from the account
    let mut forged = second.clone();
    forged["data"]["takingAmount"] = json!("1");
    assert!(!would_fill(&forged));

    // outside the terms: under the lowest price (stopped before any operation),
    // over the cap for one order, over the period's budget (refused by the policy)
    let cheap = refused(&sell("150000000", "29999999999999999"));
    assert!(cheap.contains("below the mandate's lowest price"), "{cheap}");
    refused(&sell("200000001", "50000000000000000"));
    refused(&sell("1000000", "250000000000000"));
    assert!(chain.ok(&["permission", "show", "--agent", &cfg]).contains("(spent 300000000)"));

    // past its end the account no longer vouches, and the router no longer fills
    chain.advance(1801);
    assert!(!would_fill(&second));

    // revoking takes the router's allowance back with the mandate
    assert_eq!(allowance(), U256::from(150_000_000u64));
    chain.ok(&["permission", "revoke", "--agent", &cfg, "--id", "0x6c696d31"]);
    assert!(allowance().is_zero());
    chain.fails(&["demo", "--agent", &cfg]);
}

mod seaport_abi {
    alloy::sol! {
        struct OfferItem {
            uint8 itemType;
            address token;
            uint256 identifierOrCriteria;
            uint256 startAmount;
            uint256 endAmount;
        }
        struct ConsiderationItem {
            uint8 itemType;
            address token;
            uint256 identifierOrCriteria;
            uint256 startAmount;
            uint256 endAmount;
            address recipient;
        }
        struct Order {
            address offerer;
            address zone;
            OfferItem[] offer;
            ConsiderationItem[] consideration;
            uint8 orderType;
            uint256 startTime;
            uint256 endTime;
            bytes32 zoneHash;
            uint256 salt;
            bytes32 conduitKey;
            uint256 counter;
        }
    }
}

/// The key of the conduit the Seaport tests deploy their decoder for, and the conduit behind it.
const CONDUIT_KEY: B256 = B256::repeat_byte(0x5e);
const CONDUIT: &str = "0x00000000000000000000000000000000C0Dd0017";

/// Seaport as far as the decoder reads it, its conduit controller, and the
/// decoder built from this repository's source for them.
fn seaport_decoder(chain: &Chain, fixture: &Value) -> String {
    let deploy = |name: &str, args: Vec<u8>| {
        let mut code = hex::decode(fixture[name].as_str().unwrap().trim_start_matches("0x")).unwrap();
        code.extend(args);
        chain.send_from(FACILITATOR, None, code)["contractAddress"].as_str().unwrap().to_string()
    };
    let controller = deploy("conduitControllerStandInInitCode", (CONDUIT_KEY, CONDUIT.parse::<Address>().unwrap()).abi_encode_params());
    let seaport = deploy("seaportReadsStandInInitCode", controller.parse::<Address>().unwrap().abi_encode());
    deploy("seaportBidDecoderInitCode", (seaport.parse::<Address>().unwrap(), CONDUIT_KEY).abi_encode_params())
}

/// A mandate of bids at Seaport, stage 1 (issue #322), on the policy and the
/// decoder built from this repository's sources and Seaport as far as the
/// decoder reads it: the decoder's own check stops a config whose
/// "collection" is not an ERC-721; the owner installs the mandate with the
/// conduit's allowance; the CLI builds no bid and says so; revoking takes
/// the allowance back, which is what stops a bid Seaport has validated.
#[test]
fn a_seaport_mandate_is_made_shown_and_revoked() {
    let chain = chain_or_skip!("seaport");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let policy = chain.addr("agentPolicy");
    let until = far_future(&chain);
    let fixture: Value = serde_json::from_str(
        &std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/trading-code.json")).unwrap(),
    )
    .unwrap();
    let deploy = |name: &str, args: Vec<u8>| {
        let mut code = hex::decode(fixture[name].as_str().unwrap().trim_start_matches("0x")).unwrap();
        code.extend(args);
        chain.send_from(FACILITATOR, None, code)["contractAddress"].as_str().unwrap().to_string()
    };
    // the policy of this source in the place of the deployed one
    let built = deploy("agentPolicyInitCode", policy_args(&chain));
    let code = chain.rpc("eth_getCode", json!([built, "latest"]));
    chain.rpc("anvil_setCode", json!([policy, code]));

    let (usd, collection) = (deploy("mockTokenInitCode", vec![]), deploy("mockNftInitCode", vec![]));
    let decoder = seaport_decoder(&chain, &fixture);
    let decoder_code = chain.rpc("eth_getCode", json!([decoder, "latest"]));
    let decoder_hash = alloy::primitives::keccak256(hex::decode(decoder_code.as_str().unwrap().trim_start_matches("0x")).unwrap());

    let account = chain.deploy(&chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until)));
    // what the agent does below starts a second into a budget period, never near its end (#499)
    chain.to_period_start(30 * 86_400);
    // the mandate: 200 a time, 300 a period, one item of the collection for at most 25
    let mandate = |name: &str, change: &dyn Fn(&mut Value)| {
        let path = chain.config(
            name,
            &Cfg {
                permission: "0x62696431",
                allow: vec![(counter.clone(), INCREMENT), (policy.clone(), ORDER_REGISTER)],
                account: Some(account.clone()),
                tokens: json!([{"token": usd, "maxPerOp": "200000000", "budget": "300000000", "payees": "none"}]),
                ..base_cfg(&owner, &agent, &counter, until)
            },
        );
        let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        v["policy"]["period"] = json!(30 * 86_400);
        v["policy"]["venues"] = json!([{
            "kind": "seaport", "decoder": decoder, "codeHash": decoder_hash.to_string(), "maxLife": 1800,
            "pairs": [{"sellToken": usd, "buyToken": collection, "minBuy": "1", "perSell": "25000000"}],
        }]);
        change(&mut v);
        std::fs::write(&path, v.to_string()).unwrap();
        path
    };
    let cfg = mandate("bids.json", &|_| {});

    // the terms are put to the decoder itself before a mandate is made of them: Seaport moves
    // an item and an amount by the same call, so a token listed as a collection would be paid for by the unit
    let no_collection = mandate("no-collection.json", &|v| v["policy"]["venues"][0]["pairs"][0]["buyToken"] = json!(usd));
    let why = chain.fails(&["permission", "show", "--agent", &no_collection]);
    assert!(why.contains("refuses this config's terms") && why.contains("does not say it is an ERC-721"), "{why}");
    // a bid has no appData, and it has a lifetime
    let with_app_data = mandate("app-data.json", &|v| v["policy"]["venues"][0]["appData"] = json!(format!("0x{}", "00".repeat(32))));
    let why = chain.fails(&["permission", "show", "--agent", &with_app_data]);
    assert!(why.contains("a bid at Seaport has none"), "{why}");
    let no_life = mandate("no-life.json", &|v| v["policy"]["venues"][0]["maxLife"] = json!(0));
    let why = chain.fails(&["permission", "show", "--agent", &no_life]);
    assert!(why.contains("names no `maxLife`"), "{why}");
    // a decoder the deployments file does not name is taken only with its code hash stated
    let unpinned = mandate("unpinned.json", &|v| {
        v["policy"]["venues"][0].as_object_mut().unwrap().remove("codeHash");
    });
    let why = chain.fails(&["permission", "show", "--agent", &unpinned]);
    assert!(why.contains("seaportBidDecoder") && why.contains("state its `codeHash`"), "{why}");

    let acct: Address = account.parse().unwrap();
    let allowance = || {
        let call = trading_abi::allowanceCall { owner: acct, spender: CONDUIT.parse().unwrap() };
        U256::from_be_slice(&chain.call(&usd, call.abi_encode()))
    };
    assert!(allowance().is_zero());

    // the owner's one operation: the old permission out, the mandate of bids in, the conduit's allowance given
    chain.ok(&["permission", "rotate", "--agent", &cfg, "--old-id", "0x74657331"]);
    assert_eq!(allowance(), U256::from(300_000_000u64), "the conduit, not Seaport, takes the tokens");
    let shown = chain.ok(&["permission", "show", "--agent", &cfg]);
    assert!(shown.contains("ok period") && shown.contains("ok venue") && !shown.contains("DIFF"), "{shown}");

    // stage 1 builds no bid: every order verb says so, and nothing is charged
    for verb in ["sell", "swap"] {
        let why = chain.fails(&["order", verb, "--agent", &cfg, "--sell", &usd, "--buy", &collection, "--sell-amount", "20000000", "--buy-amount", "1"]);
        assert!(why.contains("takes bids at Seaport, which this CLI does not build"), "{verb}: {why}");
    }
    assert!(chain.ok(&["permission", "show", "--agent", &cfg]).contains("(spent 0)"), "nothing was registered");
    // the agent still acts under the mandate
    chain.ok(&["demo", "--agent", &cfg]);

    // Once the deployments file names the decoder, a config may leave its code hash out...
    let dep_path = chain.dir.join("deployments.json");
    let mut dep: Value = serde_json::from_str(&std::fs::read_to_string(&dep_path).unwrap()).unwrap();
    dep["seaportBidDecoder"] = json!(decoder);
    std::fs::write(&dep_path, dep.to_string()).unwrap();
    let shown = chain.ok(&["permission", "show", "--agent", &unpinned]);
    assert!(shown.contains("ok venue") && !shown.contains("DIFF"), "{shown}");
    // ...and a revocation from a config that does not hold the venue still finds it: the
    // owner revokes from wherever the owner is, and the allowance is what stops a bid
    // Seaport has validated. The config names the token and no venue.
    let names_the_token = chain.config(
        "names-the-token.json",
        &Cfg {
            permission: "0x706c6e31",
            account: Some(account.clone()),
            tokens: json!([{"token": usd, "maxPerOp": "1", "budget": "1", "payees": "none"}]),
            ..base_cfg(&owner, &agent, &counter, until)
        },
    );
    let snapshot = chain.rpc("evm_snapshot", json!([]));
    chain.ok(&["permission", "revoke", "--agent", &names_the_token, "--id", "0x62696431"]);
    assert!(allowance().is_zero(), "the conduit's allowance was left standing");
    chain.fails(&["demo", "--agent", &cfg]);
    assert_eq!(chain.rpc("evm_revert", json!([snapshot])), json!(true));
    assert_eq!(allowance(), U256::from(300_000_000u64));

    // revoking with the mandate's own config takes the conduit's allowance back with it
    chain.ok(&["permission", "revoke", "--agent", &cfg, "--id", "0x62696431"]);
    assert!(allowance().is_zero());
    chain.fails(&["demo", "--agent", &cfg]);
}

/// The hybrid experiment in the CLI (docs/POST_QUANTUM.md, experimental/hybrid): an agent
/// that signs with two keys. The permission's signer is the experiment's `HybridSigner`
/// over the on-chain check of the hash-based scheme, both built from this repository's
/// sources. The owner installs the pair, the second key having signed that it can sign;
/// the agent's operation carries both signatures and runs; with another second key, or
/// with the P-256 key alone, it does not.
#[cfg(feature = "hybrid-experimental")]
#[test]
fn an_agent_signs_with_two_keys_under_the_hybrid_signer() {
    let chain = chain_or_skip!("hybrid");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    let fixture: Value = serde_json::from_str(
        &std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/hybrid-code.json")).unwrap(),
    )
    .unwrap();
    let deploy = |name: &str, args: Vec<u8>| {
        let mut code = hex::decode(fixture[name].as_str().unwrap().trim_start_matches("0x")).unwrap();
        code.extend(args);
        chain.send_from(FACILITATOR, None, code)["contractAddress"].as_str().unwrap().to_string()
    };
    // the account as the project creates it today, with its P-256 permission
    let account = chain.deploy(&chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until)));

    // a config with a second key: the permission `hyb1`, on that account
    let seed = format!("0x{}", "5e".repeat(32));
    let with_second = |name: &str, seed: Option<&str>, pinned: bool| {
        let path = chain.config(
            name,
            &Cfg { permission: "0x68796231", account: pinned.then(|| account.clone()), ..base_cfg(&owner, &agent, &counter, until) },
        );
        let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        if let Some(seed) = seed {
            v["secondKey"] = json!({"scheme": "leansphincs", "software": seed});
        }
        std::fs::write(&path, v.to_string()).unwrap();
        path
    };
    let cfg = with_second("hybrid.json", Some(&seed), true);

    // before the deployments file names the hybrid's signer, the config is refused with the reason
    let why = chain.fails(&["permission", "show", "--agent", &cfg]);
    assert!(why.contains("names no `hybridSignerLeanSphincs`"), "{why}");
    let check = deploy("leanSphincsCheckInitCode", vec![]);
    let signer = deploy("hybridSignerInitCode", check.parse::<Address>().unwrap().abi_encode());
    let dep_path = chain.dir.join("deployments.json");
    let mut dep: Value = serde_json::from_str(&std::fs::read_to_string(&dep_path).unwrap()).unwrap();
    dep["hybridSignerLeanSphincs"] = json!(signer);
    std::fs::write(&dep_path, dep.to_string()).unwrap();

    // an account is not created on the pair: the second key signs the account's address before it is installed
    let unpinned = with_second("unpinned.json", Some(&seed), false);
    let why = chain.fails(&["account", "init-data", "--agent", &unpinned]);
    assert!(why.contains("goes to an existing account"), "{why}");
    // a seed of another length
    let short = with_second("short.json", Some("0x5e5e"), true);
    let why = chain.fails(&["permission", "show", "--agent", &short]);
    assert!(why.contains("is 2 bytes, not 32"), "{why}");
    // a key is in one place: the config, for a test, or a file sealed to the machine's chip; never both, never neither
    let place = |name: &str, second: Value| {
        let path = with_second(name, None, true);
        let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        v["secondKey"] = second;
        std::fs::write(&path, v.to_string()).unwrap();
        path
    };
    let sealed_file = chain.dir.join("second.sealed").to_string_lossy().into_owned();
    let both = place("both.json", json!({"scheme": "leansphincs", "software": seed, "sealed": sealed_file}));
    let why = chain.fails(&["permission", "show", "--agent", &both]);
    assert!(why.contains("names both `software` and `sealed`"), "{why}");
    let neither = place("neither.json", json!({"scheme": "leansphincs"}));
    let why = chain.fails(&["permission", "show", "--agent", &neither]);
    assert!(why.contains("names no place for the key"), "{why}");
    // a build without the Secure Enclave backend neither opens a sealed key nor makes one, and says why
    #[cfg(not(all(feature = "secure-enclave", target_os = "macos")))]
    {
        let sealed = place("sealed.json", json!({"scheme": "leansphincs", "sealed": sealed_file}));
        let why = chain.fails(&["permission", "show", "--agent", &sealed]);
        assert!(why.contains("sealed to an Apple Secure Enclave") && why.contains("no `secure-enclave` feature"), "{why}");
        let why = chain.fails(&["key", "second", "--scheme", "leansphincs", "--out", &sealed_file]);
        assert!(why.contains("no `secure-enclave` feature"), "{why}");
        assert!(!Path::new(&sealed_file).exists(), "nothing was written");
    }
    let why = chain.fails(&["key", "second", "--scheme", "falcon", "--out", &sealed_file]);
    assert!(why.contains("is not one this build knows"), "{why}");
    // the default is the scheme a chip holds: without `--scheme` the key is ML-DSA-65, made under a label
    let why = chain.fails(&["key", "second", "--out", &sealed_file]);
    assert!(why.contains("an `mldsa65` key is made by the Secure Enclave under a label"), "{why}");
    assert!(!Path::new(&sealed_file).exists(), "nothing was written");

    // the owner's one operation: the P-256 permission out, the pair in. The module installs
    // the pair only with the second key's signature of its own install digest, so this also
    // holds the digest the CLI builds to the module's
    chain.ok(&["permission", "rotate", "--agent", &cfg, "--old-id", "0x74657331"]);
    let shown = chain.ok(&["permission", "show", "--agent", &cfg]);
    assert!(shown.contains("  ok agent key") && shown.contains("  ok second key") && !shown.contains("DIFF"), "{shown}");

    // the agent's operation, with both signatures
    let before = chain.counter();
    chain.ok(&["demo", "--agent", &cfg]);
    assert_eq!(chain.counter(), before + U256::from(1));

    // another second key under the same permission: the chain holds another key's hash, and the operation is refused
    let other = with_second("other.json", Some(&format!("0x{}", "a7".repeat(32))), true);
    let shown = chain.ok(&["permission", "show", "--agent", &other]);
    assert!(shown.contains("DIFF second key"), "{shown}");
    chain.fails(&["demo", "--agent", &other]);
    // the P-256 key alone, as the config of a permission without a second key signs: refused
    let alone = with_second("alone.json", None, true);
    chain.fails(&["demo", "--agent", &alone]);
    assert_eq!(chain.counter(), before + U256::from(1), "neither moved the counter");

    // and the pair still works
    chain.ok(&["demo", "--agent", &cfg]);
    assert_eq!(chain.counter(), before + U256::from(2));

    // through a bundler that measures the placeholder: its figure leaves out the second
    // check, and the CLI keeps its own verification gas, which holds it
    let bundler = fake_bundler_with(chain.url.clone(), chain.addr("entryPoint"), FakeBundler::MeasuresPlaceholder);
    let via = chain.ok(&["demo", "--agent", &cfg, "--bundler", &bundler]);
    assert!(via.contains("bundler accepted") && via.contains("verification 180238 (+20% margin)"), "{via}");
    assert_eq!(chain.counter(), before + U256::from(3), "the pair's operation went through the bundler");

    // the agent's second key replaced alone, after an incident or on a schedule: the owner
    // rotates the permission onto itself with the new key. The id, the mandate and what it has
    // spent go on; the old second key signs nothing any more
    let replaced = chain.ok(&["permission", "rotate", "--agent", &other, "--old-id", "0x68796231"]);
    assert!(replaced.contains("carried over from 0x68796231"), "{replaced}");
    let shown = chain.ok(&["permission", "show", "--agent", &other]);
    assert!(shown.contains("  ok second key") && !shown.contains("DIFF"), "{shown}");
    chain.ok(&["demo", "--agent", &other]);
    assert_eq!(chain.counter(), before + U256::from(4));
    chain.fails(&["demo", "--agent", &cfg]);
    assert_eq!(chain.counter(), before + U256::from(4), "the replaced second key moved nothing");
}

/// A message signed for the account under a pair (the hybrid experiment): an order at CoW
/// Swap's settlement stand-in, registered under a mandate whose signer is `HybridSigner`, is
/// vouched for by the account only with both signatures of the Kernel-wrapped hash, and the
/// settlement fills it on that word. The same order's terms signed by the P-256 key alone get
/// no yes. x402 payments take the same signing path (`hybrid::message_signature`).
#[cfg(feature = "hybrid-experimental")]
#[test]
fn an_order_under_a_pair_is_settled_on_both_signatures() {
    let chain = chain_or_skip!("hybrid-order");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let policy = chain.addr("agentPolicy");
    let until = far_future(&chain);
    let read = |file: &str| -> Value {
        serde_json::from_str(&std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(file)).unwrap()).unwrap()
    };
    let (trading, hybrid) = (read("trading-code.json"), read("hybrid-code.json"));
    let deploy = |fixture: &Value, name: &str, args: Vec<u8>| {
        let mut code = hex::decode(fixture[name].as_str().unwrap().trim_start_matches("0x")).unwrap();
        code.extend(args);
        chain.send_from(FACILITATOR, None, code)["contractAddress"].as_str().unwrap().to_string()
    };
    let word = |a: &str| a.parse::<Address>().unwrap().abi_encode();
    let built = deploy(&trading, "agentPolicyInitCode", policy_args(&chain));
    let code = chain.rpc("eth_getCode", json!([built, "latest"]));
    chain.rpc("anvil_setCode", json!([policy, code]));
    let (usd, weth) = (deploy(&trading, "mockTokenInitCode", vec![]), deploy(&trading, "mockTokenInitCode", vec![]));
    let settlement = deploy(&trading, "settlementInitCode", vec![]);
    let decoder = deploy(&trading, "cowSwapDecoderInitCode", word(&settlement));
    let check = deploy(&hybrid, "leanSphincsCheckInitCode", vec![]);
    hybrid_modules(&chain, &hybrid, &check, "LeanSphincs");
    let dep_path = chain.dir.join("deployments.json");
    let mut dep: Value = serde_json::from_str(&std::fs::read_to_string(&dep_path).unwrap()).unwrap();
    dep["cowSwapDecoder"] = json!(decoder);
    std::fs::write(&dep_path, dep.to_string()).unwrap();

    let account = chain.deploy(&chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until)));
    // what the agent does below starts a second into a budget period, never near its end (#499)
    chain.to_period_start(30 * 86_400);
    let mandate = |name: &str, second: bool| {
        let path = chain.config(
            name,
            &Cfg {
                permission: "0x68796f31",
                allow: vec![(counter.clone(), INCREMENT), (policy.clone(), ORDER_REGISTER)],
                account: Some(account.clone()),
                tokens: json!([{"token": usd, "maxPerOp": "200000000", "budget": "300000000", "payees": "none"}]),
                ..base_cfg(&owner, &agent, &counter, until)
            },
        );
        let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        v["policy"]["period"] = json!(30 * 86_400);
        v["policy"]["venues"] = json!([{
            "kind": "cowswap", "decoder": decoder, "appData": format!("0x{}", "00".repeat(32)), "maxLife": 1800,
            "pairs": [{"sellToken": usd, "buyToken": weth, "minBuy": "200000000000000", "perSell": "1000000"}],
        }]);
        if second {
            v["secondKey"] = json!({"scheme": "leansphincs", "software": format!("0x{}", "a1".repeat(32))});
        }
        std::fs::write(&path, v.to_string()).unwrap();
        path
    };
    let cfg = mandate("pair.json", true);
    let acct: Address = account.parse().unwrap();
    let balance = |token: &str, who: Address| U256::from_be_slice(&chain.call(token, balanceOfCall { account: who }.abi_encode()));
    chain.send_from(FACILITATOR, Some(&usd), mintCall { to: acct, amount: U256::from(10_000_000_000u64) }.abi_encode());
    chain.send_from(FACILITATOR, Some(&weth), mintCall { to: settlement.parse().unwrap(), amount: U256::from(10u64).pow(U256::from(18)) }.abi_encode());

    // the owner installs the trading mandate on the agent's pair
    chain.ok(&["permission", "rotate", "--agent", &cfg, "--old-id", "0x74657331"]);
    let sell = |cfg: &str, least: &str| -> std::process::Output {
        chain.cli(&["order", "sell", "--agent", cfg, "--sell", &usd, "--buy", &weth, "--sell-amount", "150000000", "--buy-amount", least])
    };
    // an order signed by both keys: the CLI asks the account first, and the settlement fills it
    let out = sell(&cfg, "37500000000000000");
    let (stdout, stderr) = (String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success(), "order sell failed:\n{stderr}\n{stdout}");
    let o: Value = serde_json::from_str(stdout.lines().find(|l| l.starts_with('{')).unwrap()).unwrap();
    let field = |k: &str| o[k].as_str().unwrap().to_string();
    let settle = trading_abi::settleCall {
        o: trading_abi::CowOrder {
            sellToken: field("sellToken").parse().unwrap(),
            buyToken: field("buyToken").parse().unwrap(),
            receiver: Address::ZERO,
            sellAmount: field("sellAmount").parse().unwrap(),
            buyAmount: field("buyAmount").parse().unwrap(),
            validTo: o["validTo"].as_u64().unwrap() as u32,
            appData: field("appData").parse().unwrap(),
            feeAmount: U256::ZERO,
            kind: alloy::primitives::keccak256("sell"),
            partiallyFillable: false,
            sellTokenBalance: alloy::primitives::keccak256("erc20"),
            buyTokenBalance: alloy::primitives::keccak256("erc20"),
        },
        owner: acct,
        signature: field("signature").parse().unwrap(),
    }
    .abi_encode();
    chain.send_from(FACILITATOR, Some(&settlement), settle);
    assert_eq!(balance(&usd, acct), U256::from(10_000_000_000u64 - 150_000_000));
    assert_eq!(balance(&weth, acct), U256::from(37_500_000_000_000_000u64));

    // another order's terms signed by the P-256 key alone: the account says no, and the CLI says so
    let alone = mandate("alone.json", false);
    let out = sell(&alone, "37500000000000001");
    assert!(!out.status.success(), "an order signed by one key was vouched for");
}

/// An x402 payment under a pair (the hybrid experiment): the facilitator's settlement of the
/// account's EIP-3009 authorization asks the account (ERC-1271), and the account says yes only
/// to both signatures of the Kernel-wrapped hash. Paid with the pair; refused with the P-256
/// key alone.
#[cfg(feature = "hybrid-experimental")]
#[test]
fn an_x402_payment_under_a_pair_settles_on_both_signatures() {
    let chain = chain_or_skip!("hybrid-x402");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let policy = chain.addr("agentPolicy");
    let until = far_future(&chain);
    let hybrid: Value = serde_json::from_str(
        &std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/hybrid-code.json")).unwrap(),
    )
    .unwrap();
    let deployed = chain.send_from(FACILITATOR, None, hex::decode(chain.code["mockUsdcInitCode"].as_str().unwrap().trim_start_matches("0x")).unwrap());
    let usdc = deployed["contractAddress"].as_str().unwrap().to_string();
    let check = {
        let code = hex::decode(hybrid["leanSphincsCheckInitCode"].as_str().unwrap().trim_start_matches("0x")).unwrap();
        chain.send_from(FACILITATOR, None, code)["contractAddress"].as_str().unwrap().to_string()
    };
    hybrid_modules(&chain, &hybrid, &check, "LeanSphincs");
    let cfg_for = |name: &str, account: Option<String>, second: bool| {
        let path = chain.config(
            name,
            &Cfg {
                permission: "0x78343032",
                allow: vec![(counter.clone(), INCREMENT), (policy.clone(), X402_AUTHORIZE), (policy.clone(), X402_RECLAIM)],
                account,
                tokens: json!([{"token": usdc, "maxPerOp": "1000000", "budget": "2000000", "x402": true, "payees": [PAYEE]}]),
                ..base_cfg(&owner, &agent, &counter, until)
            },
        );
        if second {
            let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
            v["secondKey"] = json!({"scheme": "leansphincs", "software": format!("0x{}", "a1".repeat(32))});
            std::fs::write(&path, v.to_string()).unwrap();
        }
        path
    };
    let account = chain.deploy(&chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until)));
    let cfg = cfg_for("pair.json", Some(account.clone()), true);
    chain.send_from(FACILITATOR, Some(&usdc), mintCall { to: account.parse().unwrap(), amount: U256::from(10_000_000u64) }.abi_encode());
    let payee_balance =
        || U256::from_be_slice(&chain.call(&usdc, balanceOfCall { account: PAYEE.parse::<Address>().unwrap() }.abi_encode()));
    // the owner installs the x402 mandate on the agent's pair
    chain.ok(&["permission", "rotate", "--agent", &cfg, "--old-id", "0x74657331"]);

    let settle = Arc::new(AtomicBool::new(true));
    let url = x402_server(chain.url.clone(), usdc.clone(), 250_000, settle.clone(), 60);
    let paid = chain.ok(&["x402", "fetch", "--agent", &cfg, &url]);
    assert!(paid.contains("paid content"), "{paid}");
    assert_eq!(payee_balance(), U256::from(250_000), "settled on both signatures");

    // the P-256 key alone: the CLI asks the account first, and the account says no
    let alone = cfg_for("alone.json", Some(account.clone()), false);
    chain.fails(&["x402", "fetch", "--agent", &alone, &url]);
    assert_eq!(payee_balance(), U256::from(250_000), "nothing more was paid");
}

/// No mandate names a hybrid signer as a target, whichever scheme it checks (#374): an agent
/// that could call its signer could swap its own keys. With the deployments file naming the
/// signers of every scheme, `permission add` refuses each before anything is signed.
#[cfg(feature = "hybrid-experimental")]
#[test]
fn no_mandate_targets_the_hybrid_signer_of_any_scheme() {
    let chain = chain_or_skip!("hybrid-targets");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    let account = chain.deploy(&chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until)));
    let signers = [
        ("hybridSignerLeanSphincs", "0x1000000000000000000000000000000000000b1d"),
        ("hybridSignerMlDsa65", "0x1000000000000000000000000000000000000b1e"),
        ("hybridSignerSlhDsaArc", "0x1000000000000000000000000000000000000b1f"),
    ];
    let dep_path = chain.dir.join("deployments.json");
    let mut dep: Value = serde_json::from_str(&std::fs::read_to_string(&dep_path).unwrap()).unwrap();
    for (name, at) in signers {
        dep[name] = json!(at);
    }
    std::fs::write(&dep_path, dep.to_string()).unwrap();
    for (name, at) in signers {
        let cfg = chain.config(
            &format!("{name}.json"),
            &Cfg { permission: "0x68797431", allow: vec![(at.to_string(), INCREMENT)], account: Some(account.clone()), ..base_cfg(&owner, &agent, &counter, until) },
        );
        let refused = chain.fails(&["permission", "add", "--agent", &cfg]);
        assert!(refused.contains("never a valid target for the agent") && refused.contains("the hybrid permission signer"), "{name}: {refused}");
    }
}

/// SLH-DSA as the second scheme, for Arc only (checked there by Arc's own precompile, which
/// no local chain of these tests has): a seed sealed to the chip, as `leansphincs`, never a
/// key the enclave holds. The CLI names the Arc signer, and refuses a config before the
/// deployments file names it.
#[cfg(feature = "hybrid-experimental")]
#[test]
fn an_slhdsa_second_key_is_a_sealed_seed_for_arcs_signer() {
    let chain = chain_or_skip!("hybrid-slhdsa");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    let account = chain.deploy(&chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until)));
    let with = |name: &str, second: Value| {
        let path = chain.config(
            name,
            &Cfg { permission: "0x68796231", account: Some(account.clone()), ..base_cfg(&owner, &agent, &counter, until) },
        );
        let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        v["secondKey"] = second;
        std::fs::write(&path, v.to_string()).unwrap();
        path
    };
    let seed = format!("0x{}", "5e".repeat(32));
    // the deployments file of a chain without Arc's precompile names no SLH-DSA signer: refused, with the reason
    let cfg = with("slh.json", json!({"scheme": "slhdsa", "software": seed}));
    let why = chain.fails(&["permission", "show", "--agent", &cfg]);
    assert!(why.contains("names no `hybridSignerSlhDsaArc`"), "{why}");
    // a seed no chip signs with: never held by the enclave
    let enclave = with("slh-enclave.json", json!({"scheme": "slhdsa", "secureEnclave": "a-label"}));
    let why = chain.fails(&["permission", "show", "--agent", &enclave]);
    assert!(why.contains("a `slhdsa` key is a seed no chip signs with"), "{why}");
    // made into a sealed file only, not under a label
    let why = chain.fails(&["key", "second", "--scheme", "slhdsa"]);
    assert!(why.contains("a `slhdsa` key is sealed into a file: `--out <file>`"), "{why}");
    let out = chain.dir.join("slh.sealed").to_string_lossy().into_owned();
    let why = chain.fails(&["key", "second", "--scheme", "slhdsa", "--label", "a-label", "--out", &out]);
    assert!(why.contains("not held under a label"), "{why}");
    assert!(!Path::new(&out).exists(), "nothing was written");
}

/// The hybrid modules over one second scheme, deployed from the experiment's sources, and
/// named in the local deployments file: the owner's validator, the recovery validator and
/// the agent's signer. `check` is the scheme's check, deployed by the caller.
#[cfg(feature = "hybrid-experimental")]
fn hybrid_modules(chain: &Chain, fixture: &Value, check: &str, scheme: &str) -> (String, String, String) {
    let deploy = |name: &str, args: Vec<u8>| {
        let mut code = hex::decode(fixture[name].as_str().unwrap().trim_start_matches("0x")).unwrap();
        code.extend(args);
        chain.send_from(FACILITATOR, None, code)["contractAddress"].as_str().unwrap().to_string()
    };
    let arg = check.parse::<Address>().unwrap().abi_encode();
    let (validator, recovery, signer) =
        (deploy("hybridValidatorInitCode", arg.clone()), deploy("hybridRecoveryValidatorInitCode", arg.clone()), deploy("hybridSignerInitCode", arg));
    let dep_path = chain.dir.join("deployments.json");
    let mut dep: Value = serde_json::from_str(&std::fs::read_to_string(&dep_path).unwrap()).unwrap();
    dep[format!("hybridValidator{scheme}")] = json!(validator);
    dep[format!("hybridRecoveryValidator{scheme}")] = json!(recovery);
    dep[format!("hybridSigner{scheme}")] = json!(signer);
    std::fs::write(&dep_path, dep.to_string()).unwrap();
    (validator, recovery, signer)
}

/// The account's root validator, as Kernel answers it.
#[cfg(feature = "hybrid-experimental")]
fn root_of(chain: &Chain, account: &str) -> Address {
    let raw = chain.call(account, alloy::primitives::keccak256("rootValidator()")[..4].to_vec());
    Address::from_slice(&raw[1..21])
}

/// Whether Kernel lets the validator module `module` call `changeRootValidator` on the account:
/// the recovery's one right.
fn may_change_root(chain: &Chain, account: &str, module: &str) -> bool {
    let mut data = alloy::primitives::keccak256("isAllowedSelector(bytes21,bytes4)")[..4].to_vec();
    let mut vid = [0u8; 32];
    vid[0] = 0x01;
    vid[1..21].copy_from_slice(module.parse::<Address>().unwrap().as_slice());
    data.extend(vid);
    let mut selector = [0u8; 32];
    selector[..4].copy_from_slice(&alloy::primitives::keccak256("changeRootValidator(bytes21,address,bytes,bytes)")[..4]);
    data.extend(selector);
    chain.call(account, data)[31] == 1
}

/// Kernel's id of the validator module `module`: `0x01 ‖ module`.
#[cfg(feature = "hybrid-experimental")]
fn vid(module: &str) -> alloy::primitives::FixedBytes<21> {
    let mut b = [0u8; 21];
    b[0] = 0x01;
    b[1..].copy_from_slice(module.parse::<Address>().unwrap().as_slice());
    alloy::primitives::FixedBytes::<21>::from(b)
}

/// Kernel's install nonce for `module` on the account, as the CLI follows it.
#[cfg(feature = "hybrid-experimental")]
fn install_nonce(chain: &Chain, account: &str, module: &str) -> u32 {
    let current = U256::from_be_slice(&chain.call(account, alloy::primitives::keccak256("currentNonce()")[..4].to_vec())).to::<u32>();
    let mut data = alloy::primitives::keccak256("validationConfig(bytes21)")[..4].to_vec();
    data.extend(B256::right_padding_from(vid(module).as_slice()));
    let stored = U256::from_be_slice(&chain.call(account, data)[..32]).to::<u32>();
    if stored == current { current + 1 } else { current }
}

/// `k`'s public key, as a P-256 validator takes it.
#[cfg(feature = "hybrid-experimental")]
fn public(k: &Key) -> hw_signer::PublicKey {
    hw_signer::PublicKey { x: k.x.parse::<B256>().unwrap().0, y: k.y.parse::<B256>().unwrap().0 }
}

/// The P-256 validator `module` installed on the account with `k`'s key, by a root operation of
/// the config `from`, and given the recovery's one right, to change the root.
#[cfg(feature = "hybrid-experimental")]
fn install_with_right(chain: &Chain, account: &str, from: &str, module: &str, k: &Key) {
    let call = |data: Bytes| format!("{account}:0:{data}");
    let install = owner_core::kernel::install_validator_call(vid(module), &public(k), install_nonce(chain, account, module));
    let grant = owner_core::kernel::grant_change_root_call(vid(module));
    chain.ok(&["op", "batch", "--agent", from, "--root", "--call", &call(install), "--call", &call(grant)]);
}

/// Whether the account vouches for a message signed by `k` alone on the validator `module` (ERC-1271).
#[cfg(feature = "hybrid-experimental")]
fn vouches(chain: &Chain, account: &str, module: &str, k: &Key) -> bool {
    use p256::ecdsa::signature::hazmat::PrehashSigner;
    let hash = B256::repeat_byte(0x42);
    let wrapped = owner_core::kernel::kernel_wrapped_hash(account.parse().unwrap(), 31337, hash);
    let mut scalar = [0u8; 32];
    scalar.copy_from_slice(&hex::decode(&k.scalar[2..]).unwrap());
    let s: p256::ecdsa::Signature = SigningKey::from_bytes(&scalar.into()).unwrap().sign_prehash(&wrapped.0).unwrap();
    let (r, s) = s.normalize_s().split_bytes();
    let signature = [&[0x01u8][..], module.parse::<Address>().unwrap().as_slice(), r.as_slice(), s.as_slice()].concat();
    let mut data = alloy::primitives::keccak256("isValidSignature(bytes32,bytes)")[..4].to_vec();
    data.extend((hash, Bytes::from(signature)).abi_encode_params());
    let body = json!({"jsonrpc": "2.0", "id": 1, "method": "eth_call", "params": [{"to": account, "data": Bytes::from(data).to_string()}, "latest"]});
    let answer: Value = serde_json::from_str(&http_post(&chain.url, &body.to_string())).unwrap();
    answer["result"].as_str().is_some_and(|r| r.starts_with("0x1626ba7e"))
}

/// The owner's side of the hybrid in the CLI (experimental/hybrid/MIGRATION.md): an account as
/// the project creates it today moves to pairs. `owner hybrid` moves the owner's and the
/// recovery key in one operation of the present owner key; `permission rotate`, signed by the
/// owner's pair, moves the agent; then the agent acts with its pair, and the owner's P-256 key
/// alone moves nothing. The second keys here are of the hash-based scheme, as seeds in the
/// configs: the mechanism is the same whatever the scheme, and the run on a device with
/// ML-DSA-65 in a Secure Enclave is `the_owners_ml_dsa_key_in_the_enclave_moves_the_account`.
#[cfg(feature = "hybrid-experimental")]
#[test]
fn the_owner_moves_the_account_to_pairs() {
    let chain = chain_or_skip!("hybrid-owner");
    let (owner, agent, recovery) = (key(1), key(2), key(3));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    let fixture: Value = serde_json::from_str(
        &std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/hybrid-code.json")).unwrap(),
    )
    .unwrap();
    let account = chain.deploy(&chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until)));
    let check = {
        let code = hex::decode(fixture["leanSphincsCheckInitCode"].as_str().unwrap().trim_start_matches("0x")).unwrap();
        chain.send_from(FACILITATOR, None, code)["contractAddress"].as_str().unwrap().to_string()
    };
    let (validator, recovery_validator, _) = hybrid_modules(&chain, &fixture, &check, "LeanSphincs");

    let seed = |b: u8| format!("0x{}", format!("{b:02x}").repeat(32));
    let config = |name: &str, owner_pair: bool| {
        let path = chain.config(
            name,
            &Cfg {
                permission: "0x68796231",
                account: Some(account.clone()),
                recovery: Some(&recovery),
                ..base_cfg(&owner, &agent, &counter, until)
            },
        );
        let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        v["secondKey"] = json!({"scheme": "leansphincs", "software": seed(0xa1)});
        if owner_pair {
            v["ownerSecondKey"] = json!({"scheme": "leansphincs", "software": seed(0x0e)});
        }
        v["recoverySecondKey"] = json!({"scheme": "leansphincs", "software": seed(0x7c)});
        std::fs::write(&path, v.to_string()).unwrap();
        path
    };
    let cfg = config("hybrid.json", true);
    let acct: Address = account.parse().unwrap();
    let initialized = |module: &str| {
        let mut data = alloy::primitives::keccak256("isInitialized(address)")[..4].to_vec();
        data.extend(acct.abi_encode());
        chain.call(module, data)[31] == 1
    };
    assert!(initialized(&chain.addr("p256Validator")));
    // the account has the P-256 recovery key, as an account set up by `owner add-recovery` has
    chain.ok(&["owner", "add-recovery", "--agent", &cfg]);
    assert!(initialized(&chain.addr("p256RecoveryValidator")));

    // 1. the owner's one operation, signed by the present key alone: the recovery pair with
    // its one right, the root pair made root, the P-256 root taken off. Each module installs a
    // pair only with its second key's signature of the module's own digest
    // the pair takes over at once: a config that asks for a delay is refused, both ways
    let delayed = with_delay(&chain, &cfg, "hybrid-delayed.json", json!(3 * DAY));
    assert!(chain.fails(&["owner", "hybrid", "--agent", &delayed]).contains("`recoveryDelay` asks for a delay"));
    chain.ok(&["owner", "hybrid", "--agent", &cfg]);
    assert_eq!(root_of(&chain, &account), validator.parse::<Address>().unwrap(), "the root is the owner's pair");
    assert!(initialized(&validator) && initialized(&recovery_validator));
    assert!(!initialized(&chain.addr("p256Validator")), "the P-256 root holds nothing for the account");
    // the present recovery is off: left on, its one P-256 key alone would change the root
    assert!(!initialized(&chain.addr("p256RecoveryValidator")), "the P-256 recovery holds nothing for the account");
    // and has no right: Kernel keeps a grant across an uninstall, so the grant is withdrawn too (#373)
    assert!(!may_change_root(&chain, &account, &chain.addr("p256RecoveryValidator")), "the P-256 recovery's grant is withdrawn");
    // the recovery pair has its one right, to change the root
    let allowed = {
        let mut data = alloy::primitives::keccak256("isAllowedSelector(bytes21,bytes4)")[..4].to_vec();
        let mut vid = [0u8; 32];
        vid[0] = 0x01;
        vid[1..21].copy_from_slice(recovery_validator.parse::<Address>().unwrap().as_slice());
        data.extend(vid);
        let mut selector = [0u8; 32];
        selector[..4].copy_from_slice(&alloy::primitives::keccak256("changeRootValidator(bytes21,address,bytes,bytes)")[..4]);
        data.extend(selector);
        chain.call(&account, data)[31] == 1
    };
    assert!(allowed, "the recovery pair may change the root");
    // `owner status` reads the pairs: the root's keys, and the recovery pair's state and keys
    let status = chain.ok(&["owner", "status", "--agent", &cfg]);
    assert!(status.contains("root key:       a pair (the hybrid experiment)"), "{status}");
    assert!(status.contains(&format!("recovery pair:  {} (installed = true, may take root = true, is root now = false)", recovery_validator.parse::<Address>().unwrap())), "{status}");
    assert_eq!(status.matches("the key whose hash is 0x").count(), 2, "the root's and the recovery's second keys: {status}");
    let why = chain.fails(&["owner", "hybrid", "--agent", &cfg]);
    assert!(why.contains("already the hybrid validator"), "{why}");

    // 2. the agent's permission moves, by an operation the owner's pair signs; its validation
    // is given the gas for the second check (300,000 and the hash-based scheme's 500,000)
    let out = chain.cli(&["permission", "rotate", "--agent", &cfg, "--old-id", "0x74657331"]);
    let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success(), "{said}");
    assert!(said.contains("gas limits:     verification 800000"), "{said}");
    let before = chain.counter();
    chain.ok(&["demo", "--agent", &cfg]);
    assert_eq!(chain.counter(), before + U256::from(1), "the agent acts with its pair");
    // `health` knows the pairs as the account's root and recovery, by their P-256 halves, and says
    // that it compares no second key; another key in either's place is still an alarm
    let (code, said) = health(&chain, &cfg, &owner, &recovery);
    assert_eq!(code, Some(0), "{said}");
    for (what, k) in [("owner", &owner), ("recovery", &recovery)] {
        assert!(said.contains(&format!("ok      {what:<10} key {}, as expected", fingerprint_of(k))), "{said}");
    }
    assert!(said.matches("the second key is not compared").count() == 2 && !said.contains("ALARM"), "{said}");
    let (code, said) = health(&chain, &cfg, &agent, &agent);
    assert!(code != Some(0) && said.matches(&format!("and {} was expected", fingerprint_of(&agent))).count() == 2, "{said}");

    // 3. the owner's P-256 key alone moves nothing now: a revocation it signs alone is refused
    let alone = config("owner-alone.json", false);
    chain.fails(&["permission", "revoke", "--agent", &alone, "--id", "0x68796231"]);
    chain.ok(&["demo", "--agent", &cfg]);
    assert_eq!(chain.counter(), before + U256::from(2), "the permission is still installed");
    // a config whose owner second key is not the root's is refused before anything is signed
    let other = config("other-owner-key.json", true);
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&other).unwrap()).unwrap();
    v["ownerSecondKey"] = json!({"scheme": "leansphincs", "software": seed(0x0f)});
    std::fs::write(&other, v.to_string()).unwrap();
    let why = chain.fails(&["permission", "revoke", "--agent", &other, "--id", "0x68796231"]);
    assert!(why.contains("is not the one the account's hybrid root holds"), "{why}");
    // and with its pair it does
    chain.ok(&["permission", "revoke", "--agent", &cfg, "--id", "0x68796231"]);
    chain.fails(&["demo", "--agent", &cfg]);

    // 4. the way back: the owner's pair moves the owner's and the recovery key back to P-256.
    // The account had both P-256 validators before, so Kernel's install nonce is moved on
    assert!(chain.fails(&["owner", "hybrid", "--back", "--agent", &delayed]).contains("`recoveryDelay` asks for a delay"));
    chain.ok(&["owner", "hybrid", "--back", "--agent", &cfg]);
    assert_eq!(root_of(&chain, &account), chain.addr("p256Validator").parse::<Address>().unwrap(), "the P-256 root is back");
    assert!(initialized(&chain.addr("p256Validator")) && initialized(&chain.addr("p256RecoveryValidator")));
    assert!(may_change_root(&chain, &account, &chain.addr("p256RecoveryValidator")), "the way back's own grant");
    assert!(!initialized(&validator) && !initialized(&recovery_validator), "the pairs hold nothing for the account");
    // and the recovery pair's right is withdrawn with it: Kernel keeps a grant past the uninstall
    assert!(!may_change_root(&chain, &account, &recovery_validator), "the recovery pair has no right after the way back");
    // from here the owner's P-256 key alone signs, and the agent comes back to one key
    let back = config("back.json", false);
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&back).unwrap()).unwrap();
    v.as_object_mut().unwrap().remove("secondKey");
    v["permissionId"] = json!("0x6261636b");
    std::fs::write(&back, v.to_string()).unwrap();
    chain.ok(&["permission", "add", "--agent", &back]);
    let before = chain.counter();
    chain.ok(&["demo", "--agent", &back]);
    assert_eq!(chain.counter(), before + U256::from(1), "the agent acts with its P-256 key again");
}

/// The output of `cmd`, or the test fails when it has not ended within `limit`: a hang must
/// fail the test, not stall the suite (issue #370).
fn output_within(mut cmd: Command, limit: std::time::Duration) -> Output {
    use std::io::Read as _;
    let mut child = cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let (mut out, mut err) = (child.stdout.take().unwrap(), child.stderr.take().unwrap());
    let read_out = std::thread::spawn(move || {
        let mut b = Vec::new();
        let _ = out.read_to_end(&mut b);
        b
    });
    let read_err = std::thread::spawn(move || {
        let mut b = Vec::new();
        let _ = err.read_to_end(&mut b);
        b
    });
    let started = std::time::Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if started.elapsed() > limit {
            let _ = child.kill();
            let _ = child.wait();
            panic!("{cmd:?} did not end within {limit:?}");
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    };
    Output { status, stdout: read_out.join().unwrap(), stderr: read_err.join().unwrap() }
}

/// Issue #370: an RPC or a bundler that accepts and never answers. Each request to them ends
/// after `RPC_TIMEOUT_SECS`, so a command ends with the timeout as its error instead of hanging,
/// and the MCP server, which nobody can interrupt, returns it as the tool's error and goes on.
#[test]
fn a_silent_rpc_or_bundler_ends_in_an_error_not_a_hang() {
    let chain = chain_or_skip!("silent-rpc");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let cfg = chain.config("agent.json", &base_cfg(&owner, &agent, &counter, far_future(&chain)));
    chain.deploy(&cfg);
    let silent = http_stub(|_| None);
    let silent_env = chain.dir.join("silent.env");
    std::fs::write(&silent_env, format!("RPC_URL={silent}\nGAS_WALLET_KEYFILE={}\nRPC_TIMEOUT_SECS=2\n", chain.dir.join("gas.key").display()))
        .unwrap();

    // the CLI against the silent RPC: an error within the timeout, not a hang
    let started = std::time::Instant::now();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_agent-signer"));
    cmd.args(["account", "status", "--agent", &cfg, "--env-file", silent_env.to_str().unwrap()])
        .env_remove("BASE_SEPOLIA_RPC_URL")
        .env_remove("RPC_URL")
        .env_remove("BUNDLER_URL")
        .env_remove("RPC_TIMEOUT_SECS");
    let out = output_within(cmd, std::time::Duration::from_secs(60));
    let said = String::from_utf8_lossy(&out.stderr).to_string();
    assert!(!out.status.success() && said.contains("timed out"), "{said}");
    assert!(started.elapsed() < std::time::Duration::from_secs(30), "took {:?}", started.elapsed());

    // a value that is not a number of seconds is refused, with the reason
    let bad_env = chain.dir.join("bad-timeout.env");
    std::fs::write(&bad_env, format!("RPC_URL={silent}\nGAS_WALLET_KEYFILE={}\nRPC_TIMEOUT_SECS=0\n", chain.dir.join("gas.key").display()))
        .unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_agent-signer"));
    cmd.args(["account", "status", "--agent", &cfg, "--env-file", bad_env.to_str().unwrap()])
        .env_remove("BASE_SEPOLIA_RPC_URL")
        .env_remove("RPC_URL")
        .env_remove("RPC_TIMEOUT_SECS");
    let out = output_within(cmd, std::time::Duration::from_secs(60));
    let said = String::from_utf8_lossy(&out.stderr).to_string();
    assert!(!out.status.success() && said.contains("RPC_TIMEOUT_SECS"), "{said}");

    // the MCP server against the silent RPC: the tool's error, and the server answers after it
    let mut mcp = Mcp::start(&chain, &cfg, Some(&silent_env), &[]);
    mcp.init();
    let started = std::time::Instant::now();
    let failed = mcp.fails("account_status", json!({}));
    assert!(failed.contains("timed out"), "{failed}");
    assert!(started.elapsed() < std::time::Duration::from_secs(30), "took {:?}", started.elapsed());
    assert_eq!(mcp.request("ping", json!({}))["result"], json!({}));

    // a bundler that takes the operation and never answers whether it was included: the wait
    // ends in an error instead of hanging
    let bundler = fake_bundler_with(chain.url.clone(), chain.addr("entryPoint"), FakeBundler::SilentReceipt);
    let started = std::time::Instant::now();
    let mut cmd = chain.command(&["demo", "--agent", &cfg, "--bundler", &bundler]);
    cmd.env("RPC_TIMEOUT_SECS", "2");
    let out = output_within(cmd, std::time::Duration::from_secs(90));
    let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(!out.status.success() && said.contains("eth_getUserOperationReceipt") && said.contains("timed out"), "{said}");
    assert!(started.elapsed() < std::time::Duration::from_secs(60), "took {:?}", started.elapsed());
}

/// The way back on an account that never had the P-256 recovery. `--back` before the move is
/// refused, with nothing sent: without the refusal the owner's P-256 key alone would sign the
/// batch on an account that never moved. After the move and back, the P-256 recovery has its
/// one right from the way back's own grant: the account never had one to keep.
#[cfg(feature = "hybrid-experimental")]
#[test]
fn the_way_back_gives_the_p256_recovery_its_right() {
    let chain = chain_or_skip!("hybrid-back");
    let (owner, agent, recovery) = (key(1), key(2), key(3));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    let fixture: Value = serde_json::from_str(
        &std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/hybrid-code.json")).unwrap(),
    )
    .unwrap();
    let account = chain.deploy(&chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until)));
    let check = {
        let code = hex::decode(fixture["leanSphincsCheckInitCode"].as_str().unwrap().trim_start_matches("0x")).unwrap();
        chain.send_from(FACILITATOR, None, code)["contractAddress"].as_str().unwrap().to_string()
    };
    let (validator, _, _) = hybrid_modules(&chain, &fixture, &check, "LeanSphincs");
    let seed = |b: u8| format!("0x{}", format!("{b:02x}").repeat(32));
    let cfg = chain.config(
        "hybrid.json",
        &Cfg {
            permission: "0x68796231",
            account: Some(account.clone()),
            recovery: Some(&recovery),
            ..base_cfg(&owner, &agent, &counter, until)
        },
    );
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&cfg).unwrap()).unwrap();
    v["secondKey"] = json!({"scheme": "leansphincs", "software": seed(0xa1)});
    v["ownerSecondKey"] = json!({"scheme": "leansphincs", "software": seed(0x0e)});
    v["recoverySecondKey"] = json!({"scheme": "leansphincs", "software": seed(0x7c)});
    std::fs::write(&cfg, v.to_string()).unwrap();
    let (p256_root, p256_recovery) = (chain.addr("p256Validator"), chain.addr("p256RecoveryValidator"));
    assert!(!may_change_root(&chain, &account, &p256_recovery), "the account never had the P-256 recovery");

    // before the move there is nothing to move back, and nothing is sent
    let why = chain.fails(&["owner", "hybrid", "--back", "--agent", &cfg]);
    assert!(why.contains("there is nothing to move back"), "{why}");
    assert_eq!(root_of(&chain, &account), p256_root.parse::<Address>().unwrap(), "the root is still the P-256 one");

    chain.ok(&["owner", "hybrid", "--agent", &cfg]);
    assert_eq!(root_of(&chain, &account), validator.parse::<Address>().unwrap(), "the root is the owner's pair");
    assert!(!may_change_root(&chain, &account, &p256_recovery), "no right for a recovery the account never had");

    // the way back installs the P-256 recovery and gives it its one right
    chain.ok(&["owner", "hybrid", "--back", "--agent", &cfg]);
    assert_eq!(root_of(&chain, &account), p256_root.parse::<Address>().unwrap(), "the P-256 root is back");
    assert!(may_change_root(&chain, &account, &p256_recovery), "the P-256 recovery may change the root again");
}

/// Superseded P-256 validators on the account (#373). A redeploy keeps the earlier instances
/// under their versioned names (`p256ValidatorV1`, `p256RecoveryValidatorV1`), and an account
/// may still have them: the earlier recovery validator with its key and its grant of
/// `changeRootValidator`, the earlier root validator with a key (`owner set-root` without
/// `--retire` leaves one). Left on, the first changes the root with its one P-256 key and the
/// second vouches for a message signed with its one key. `owner hybrid` takes each off in its
/// one operation, the recovery's grant withdrawn as well: Kernel keeps a grant across an
/// uninstall. The handover after `owner recover` (`--as-recovery`) does the same, for an
/// account an earlier build moved with them left on; the way back reinstalls neither.
#[cfg(feature = "hybrid-experimental")]
#[test]
fn owner_hybrid_takes_the_superseded_p256_validators_off_with_their_right() {
    let chain = chain_or_skip!("hybrid-superseded");
    let (owner, agent, recovery, new_owner, old_owner, old_recovery) = (key(1), key(2), key(3), key(4), key(5), key(6));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    let fixture: Value = serde_json::from_str(
        &std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/hybrid-code.json")).unwrap(),
    )
    .unwrap();
    let account = chain.deploy(&chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until)));
    let acct: Address = account.parse().unwrap();
    let check = {
        let code = hex::decode(fixture["leanSphincsCheckInitCode"].as_str().unwrap().trim_start_matches("0x")).unwrap();
        chain.send_from(FACILITATOR, None, code)["contractAddress"].as_str().unwrap().to_string()
    };
    let (validator, recovery_validator, _) = hybrid_modules(&chain, &fixture, &check, "LeanSphincs");

    // the earlier instances: the same code at other addresses, named as a redeploy names them
    let (old_root, old_recovery_validator) = ("0x7000000000000000000000000000000000000017", "0x7000000000000000000000000000000000000018");
    chain.rpc("anvil_setCode", json!([old_root, chain.code["contracts"]["p256Validator"]["code"]]));
    chain.rpc("anvil_setCode", json!([old_recovery_validator, chain.code["contracts"]["p256RecoveryValidator"]["code"]]));
    let dep_path = chain.dir.join("deployments.json");
    let mut dep: Value = serde_json::from_str(&std::fs::read_to_string(&dep_path).unwrap()).unwrap();
    dep["p256ValidatorV1"] = json!(old_root);
    dep["p256RecoveryValidatorV1"] = json!(old_recovery_validator);
    std::fs::write(&dep_path, dep.to_string()).unwrap();

    let seed = |b: u8| format!("0x{}", format!("{b:02x}").repeat(32));
    let config = |name: &str, owner_key: &Key, owner_seed: u8| {
        let path = chain.config(
            name,
            &Cfg { account: Some(account.clone()), recovery: Some(&recovery), ..base_cfg(owner_key, &agent, &counter, until) },
        );
        let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        v["ownerSecondKey"] = json!({"scheme": "leansphincs", "software": seed(owner_seed)});
        v["recoverySecondKey"] = json!({"scheme": "leansphincs", "software": seed(0x7c)});
        std::fs::write(&path, v.to_string()).unwrap();
        path
    };
    let cfg = config("hybrid.json", &owner, 0x0e);
    let initialized = |module: &str| {
        let mut data = alloy::primitives::keccak256("isInitialized(address)")[..4].to_vec();
        data.extend(acct.abi_encode());
        chain.call(module, data)[31] == 1
    };
    // the earlier validators installed by a root operation of `from`: the recovery with its one right
    let install_earlier = |from: &str| {
        install_with_right(&chain, &account, from, old_recovery_validator, &old_recovery);
        let root_install = owner_core::kernel::install_validator_call(vid(old_root), &public(&old_owner), install_nonce(&chain, &account, old_root));
        chain.ok(&["op", "send", "--agent", from, "--root", "--target", &account, "--data", &root_install.to_string()]);
    };
    let vouches = |module: &str, k: &Key| vouches(&chain, &account, module, k);
    let earlier_on = || {
        initialized(old_root) || initialized(old_recovery_validator) || may_change_root(&chain, &account, old_recovery_validator)
    };

    // the account has the current P-256 recovery and the earlier validators, each with its key
    chain.ok(&["owner", "add-recovery", "--agent", &cfg]);
    install_earlier(&cfg);
    assert!(initialized(old_root) && initialized(old_recovery_validator));
    assert!(may_change_root(&chain, &account, old_recovery_validator), "the earlier recovery may change the root");
    assert!(vouches(old_root, &old_owner), "one P-256 signature on the earlier root validator is vouched for");
    assert!(!vouches(old_root, &agent), "and only its key's");

    // the owner's one operation takes them off, the earlier recovery's right with it
    chain.ok(&["owner", "hybrid", "--agent", &cfg]);
    assert_eq!(root_of(&chain, &account), validator.parse::<Address>().unwrap(), "the root is the owner's pair");
    assert!(!initialized(old_recovery_validator), "the earlier recovery holds nothing for the account");
    assert!(!may_change_root(&chain, &account, old_recovery_validator), "and has no right: its grant is withdrawn");
    assert!(!initialized(old_root), "the earlier root validator holds nothing for the account");
    assert!(!vouches(old_root, &old_owner), "its one key is vouched for no more");
    for current in [chain.addr("p256Validator"), chain.addr("p256RecoveryValidator")] {
        assert!(!initialized(&current) && !may_change_root(&chain, &account, &current), "{current}");
    }

    // an account an earlier build moved has them still: the handover takes them off as well
    install_earlier(&cfg);
    assert!(earlier_on() && vouches(old_root, &old_owner));
    chain.ok(&["owner", "recover", "--agent", &cfg]);
    assert_eq!(root_of(&chain, &account), recovery_validator.parse::<Address>().unwrap(), "the recovery pair is root");
    let fresh = config("new-device.json", &new_owner, 0x44);
    chain.ok(&["owner", "hybrid", "--as-recovery", "--agent", &fresh]);
    assert_eq!(root_of(&chain, &account), validator.parse::<Address>().unwrap(), "the owner's validator is root again");
    assert!(!earlier_on() && !vouches(old_root, &old_owner), "the handover took the earlier validators off, with the right");

    // the way back installs the current P-256 validators, and neither earlier one
    chain.ok(&["owner", "hybrid", "--back", "--agent", &fresh]);
    assert_eq!(root_of(&chain, &account), chain.addr("p256Validator").parse::<Address>().unwrap(), "the P-256 root is back");
    assert!(may_change_root(&chain, &account, &chain.addr("p256RecoveryValidator")));
    assert!(!earlier_on() && !vouches(old_root, &old_owner), "the earlier validators stay off");
}

/// #378: `owner hybrid` reads the account's validators and grants from its events and takes off
/// all of them but the pairs: a validator the deployments file does not name, installed with the
/// recovery's right, and a known validator already uninstalled whose grant Kernel still keeps.
/// Logs the RPC does not serve, or logs that do not show what the chain does, end the command
/// with nothing sent and the reason; so do logs without the account's first install, the root's
/// at creation, as an RPC that answers a pruned range with no logs and no error gives them
/// (#382). The handover after `owner recover` (`--as-recovery`) reads the events the same way.
/// The account's history holds no fallback handler's install, so both migrate through an RPC that
/// serves no tracing (#385).
#[cfg(feature = "hybrid-experimental")]
#[test]
fn owner_hybrid_takes_off_what_the_accounts_events_show() {
    let chain = chain_or_skip!("hybrid-events");
    let (owner, agent, recovery, new_owner, stray) = (key(1), key(2), key(3), key(4), key(7));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    let fixture: Value = serde_json::from_str(
        &std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/hybrid-code.json")).unwrap(),
    )
    .unwrap();
    let account = chain.deploy(&chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until)));
    let acct: Address = account.parse().unwrap();
    let check = {
        let code = hex::decode(fixture["leanSphincsCheckInitCode"].as_str().unwrap().trim_start_matches("0x")).unwrap();
        chain.send_from(FACILITATOR, None, code)["contractAddress"].as_str().unwrap().to_string()
    };
    let (validator, recovery_validator, _) = hybrid_modules(&chain, &fixture, &check, "LeanSphincs");
    // a P-256 validator under no name of the deployments file
    let unnamed = "0x7000000000000000000000000000000000000019";
    chain.rpc("anvil_setCode", json!([unnamed, chain.code["contracts"]["p256Validator"]["code"]]));
    let seed = |b: u8| format!("0x{}", format!("{b:02x}").repeat(32));
    let config = |name: &str, owner_key: &Key, owner_seed: u8| {
        let path = chain.config(
            name,
            &Cfg { account: Some(account.clone()), recovery: Some(&recovery), ..base_cfg(owner_key, &agent, &counter, until) },
        );
        let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        v["ownerSecondKey"] = json!({"scheme": "leansphincs", "software": seed(owner_seed)});
        v["recoverySecondKey"] = json!({"scheme": "leansphincs", "software": seed(0x7c)});
        std::fs::write(&path, v.to_string()).unwrap();
        path
    };
    let cfg = config("hybrid.json", &owner, 0x0e);
    let initialized = |module: &str| {
        let mut data = alloy::primitives::keccak256("isInitialized(address)")[..4].to_vec();
        data.extend(acct.abi_encode());
        chain.call(module, data)[31] == 1
    };
    let unnamed_on = || initialized(unnamed) || may_change_root(&chain, &account, unnamed) || vouches(&chain, &account, unnamed, &stray);

    // the P-256 recovery, uninstalled by a root operation that leaves its grant: Kernel keeps it
    let p256_recovery = chain.addr("p256RecoveryValidator");
    chain.ok(&["owner", "add-recovery", "--agent", &cfg]);
    let uninstall = owner_core::kernel::uninstall_validator_call(p256_recovery.parse().unwrap());
    chain.ok(&["op", "send", "--agent", &cfg, "--root", "--target", &account, "--data", &uninstall.to_string()]);
    assert!(!initialized(&p256_recovery) && may_change_root(&chain, &account, &p256_recovery), "uninstalled, and still allowed to change the root");
    // the unnamed validator, installed with the recovery's right
    install_with_right(&chain, &account, &cfg, unnamed, &stray);
    assert!(initialized(unnamed) && may_change_root(&chain, &account, unnamed) && vouches(&chain, &account, unnamed, &stray));

    // through an RPC whose logs cannot be read, or whose logs do not show what the chain does
    let through = |rpc: &str, args: &[&str]| chain.through(rpc, args);
    // an RPC that serves the account's logs `keep` keeps and answers the rest with nothing, no error
    let logs_cut = |keep: Box<dyn Fn(&Value) -> bool + Send>| {
        let chain_url = chain.url.clone();
        http_stub(move |body| {
            let mut answer: Value = serde_json::from_str(&http_post(&chain_url, body)).unwrap();
            if body.contains("eth_getLogs") {
                answer["result"].as_array_mut().unwrap().retain(|log| keep(log));
            }
            let answer = answer.to_string();
            Some(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}", answer.len()))
        })
    };
    // the block the account was created in: its first log's
    let created = chain.rpc("eth_getLogs", json!([{"address": account, "fromBlock": "0x0", "toBlock": "latest"}]))[0]["blockNumber"].clone();
    let no_logs = logs_cut(Box::new(|_| false));
    let only_created = logs_cut(Box::new({
        let created = created.clone();
        move |log| log["blockNumber"] == created
    }));
    // #382: the account's first block pruned, the rest served
    let pruned = logs_cut(Box::new(move |log| log["blockNumber"] != created));
    let failing = failing_proxy(chain.url.clone(), "eth_getLogs");
    let block = || chain.rpc("eth_blockNumber", json!([]));
    let before = block();
    let (ok, said) = through(&failing, &["owner", "hybrid", "--agent", &cfg]);
    assert!(!ok && said.contains("cannot be read from its events") && said.contains("nothing was sent"), "{said}");
    for cut in [&no_logs, &pruned] {
        let (ok, said) = through(cut, &["owner", "hybrid", "--agent", &cfg]);
        assert!(!ok && said.contains("the account's history was cut") && said.contains("nothing was sent"), "{said}");
    }
    let (ok, said) = through(&only_created, &["owner", "hybrid", "--agent", &cfg]);
    assert!(!ok && said.contains("the RPC's logs are incomplete") && said.contains("Nothing was sent"), "{said}");
    assert_eq!(block(), before, "nothing was sent");
    assert_eq!(root_of(&chain, &account), chain.addr("p256Validator").parse::<Address>().unwrap(), "the root is unchanged");
    assert!(unnamed_on());

    // the owner's one operation takes both off: the unnamed validator with its right, and the grant left behind.
    // #385: the history holds no fallback handler's install, so it needs no tracing: sent through an RPC that serves none
    let no_tracing = tracing_proxy(chain.url.clone(), None);
    let (ok, said) = through(&no_tracing, &["owner", "hybrid", "--agent", &cfg]);
    assert!(ok, "{said}");
    assert_eq!(root_of(&chain, &account), validator.parse::<Address>().unwrap(), "the root is the owner's pair");
    assert!(!initialized(unnamed), "the unnamed validator holds nothing for the account");
    assert!(!may_change_root(&chain, &account, unnamed), "and has no right");
    assert!(!vouches(&chain, &account, unnamed, &stray), "its one key is vouched for no more");
    assert!(!may_change_root(&chain, &account, &p256_recovery), "the uninstalled recovery's grant is withdrawn");
    assert!(may_change_root(&chain, &account, &recovery_validator), "the recovery pair keeps its one right");

    // the handover reads the events too: the unnamed validator, back with its right, goes off again
    install_with_right(&chain, &account, &cfg, unnamed, &stray);
    assert!(unnamed_on());
    chain.ok(&["owner", "recover", "--agent", &cfg]);
    assert_eq!(root_of(&chain, &account), recovery_validator.parse::<Address>().unwrap(), "the recovery pair is root");
    let fresh = config("new-device.json", &new_owner, 0x44);
    // and refuses in the same way when it cannot read them
    let before = block();
    let (ok, said) = through(&failing, &["owner", "hybrid", "--as-recovery", "--agent", &fresh]);
    assert!(!ok && said.contains("cannot be read from its events"), "{said}");
    // here every validator and root the chain shows is in the later blocks: only the first install missing tells the cut (#382)
    let (ok, said) = through(&pruned, &["owner", "hybrid", "--as-recovery", "--agent", &fresh]);
    assert!(!ok && said.contains("the account's history was cut") && said.contains("nothing was sent"), "{said}");
    assert_eq!(block(), before, "nothing was sent");
    assert_eq!(root_of(&chain, &account), recovery_validator.parse::<Address>().unwrap(), "the recovery pair is still root");
    let (ok, said) = through(&no_tracing, &["owner", "hybrid", "--as-recovery", "--agent", &fresh]);
    assert!(ok, "{said}");
    assert_eq!(root_of(&chain, &account), validator.parse::<Address>().unwrap(), "the owner's validator is root again");
    assert!(!unnamed_on(), "the handover took the unnamed validator off, with its right");
    assert!(initialized(&recovery_validator) && may_change_root(&chain, &account, &recovery_validator), "the recovery pair stays, with its right");
}

/// `owner hybrid` finds the block the account was created in on a node that keeps the state of its
/// recent blocks only, as public nodes do (BSC testnet's kept about 10,000 blocks on one node and
/// 100 on another, read 2026-12-22): it looks back from the latest block, and past the last step
/// the node answered before it gives up. An account older than what the node keeps is refused with
/// the reason, and an account near the chain's first block is found.
#[cfg(feature = "hybrid-experimental")]
#[test]
fn owner_hybrid_finds_the_creation_block_on_a_node_that_keeps_little_state() {
    let chain = chain_or_skip!("hybrid-little-state");
    let (agent, recovery) = (key(2), key(3));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    let fixture: Value = serde_json::from_str(
        &std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/hybrid-code.json")).unwrap(),
    )
    .unwrap();
    let check = {
        let code = hex::decode(fixture["leanSphincsCheckInitCode"].as_str().unwrap().trim_start_matches("0x")).unwrap();
        chain.send_from(FACILITATOR, None, code)["contractAddress"].as_str().unwrap().to_string()
    };
    let (validator, _, _) = hybrid_modules(&chain, &fixture, &check, "LeanSphincs");
    let pair: Address = validator.parse().unwrap();
    let number = |n: &Value| u64::from_str_radix(n.as_str().unwrap().trim_start_matches("0x"), 16).unwrap();
    let latest = || number(&chain.rpc("eth_blockNumber", json!([])));
    // an account of its own owner, `age` blocks after its creation: its address, its config with the pairs, its block
    let account_of = |owner: &Key, age: u64| {
        let account = chain.deploy(&chain.config("agent.json", &base_cfg(owner, &agent, &counter, until)));
        let created = number(&chain.rpc("eth_getLogs", json!([{"address": account, "fromBlock": "0x0", "toBlock": "latest"}]))[0]["blockNumber"]);
        chain.rpc("anvil_mine", json!([format!("0x{:x}", created + age - latest())]));
        assert_eq!(latest(), created + age);
        let cfg = Cfg { account: Some(account.clone()), recovery: Some(&recovery), ..base_cfg(owner, &agent, &counter, until) };
        let path = chain.config(&format!("{account}.json"), &cfg);
        let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        v["ownerSecondKey"] = json!({"scheme": "leansphincs", "software": format!("0x{}", "0e".repeat(32))});
        v["recoverySecondKey"] = json!({"scheme": "leansphincs", "software": format!("0x{}", "7c".repeat(32))});
        std::fs::write(&path, v.to_string()).unwrap();
        (account, path, created)
    };
    // the chain through a node that answers `eth_getCode` at a block's number as `node` says: `None` passes it on
    let through = |cfg: &str, node: Box<dyn Fn(u64) -> Option<Value> + Send>| {
        let chain_url = chain.url.clone();
        let url = http_stub(move |body| {
            let request: Value = serde_json::from_str(body).unwrap();
            let at = request["params"][1].as_str().and_then(|n| u64::from_str_radix(n.strip_prefix("0x")?, 16).ok());
            let answer = match at.filter(|_| request["method"] == "eth_getCode").and_then(&node) {
                Some(mut answer) => {
                    answer["jsonrpc"] = json!("2.0");
                    answer["id"] = request["id"].clone();
                    answer.to_string()
                }
                None => http_post(&chain_url, body),
            };
            Some(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}", answer.len()))
        });
        chain.through(&url, &["owner", "hybrid", "--agent", cfg])
    };
    // a node that keeps the state of its latest block and the `kept` before it, and refuses an earlier one's
    let keeps = |kept: u64, code: i64, message: &'static str| -> Box<dyn Fn(u64) -> Option<Value> + Send> {
        let oldest = latest() - kept;
        Box::new(move |n| (n < oldest).then(|| json!({"error": {"code": code, "message": message}})))
    };
    let missing = "missing trie node: state is not available";

    // near block 0: the step back from 64 blocks after the creation falls before the chain's first block
    let (account, cfg, created) = account_of(&key(1), 64);
    assert!(created <= 64, "{created}");
    let before = latest();
    // a node that answers any block with the latest code: the search ends at block 0, whose logs show no install (#382)
    let (ok, said) = through(&cfg, Box::new(|_| Some(json!({"result": "0x00"}))));
    assert!(!ok && said.contains("in block 0 where it was created, is not in the RPC's logs"), "{said}");
    assert_eq!(latest(), before, "nothing was sent");
    let (ok, said) = through(&cfg, Box::new(|_| None));
    assert!(ok, "{said}");
    assert_eq!(root_of(&chain, &account), pair);

    // created a few blocks ago on a long chain, half of whose height the node does not keep
    chain.rpc("anvil_mine", json!(["0x1388"]));
    let (account, cfg, _) = account_of(&key(4), 3);
    let (ok, said) = through(&cfg, keeps(100, -32000, missing));
    assert!(ok, "{said}");
    assert_eq!(root_of(&chain, &account), pair);

    // 90 blocks old: the node answers 64 blocks back and refuses 128
    let (account, cfg, created) = account_of(&key(5), 90);
    let before = latest();
    // older than what the node keeps, or created in the oldest block it keeps: no block without the code can be read
    for kept in [50, 90] {
        let (ok, said) = through(&cfg, keeps(kept, -32000, missing));
        let oldest = created + 90 - kept;
        assert!(!ok && said.contains(&format!("the account already had its code at block {oldest}, the oldest block whose state this RPC serves")), "{said}");
        assert!(said.contains("it does not keep state as old as the account") && said.contains("needs an RPC that keeps older state"), "{said}");
        assert!(said.contains(missing) && said.contains("nothing was sent"), "{said}");
    }
    // a rate limit is no answer about the state: named as what it is
    let (ok, said) = through(&cfg, keeps(50, -32005, "limit exceeded"));
    assert!(!ok && said.contains("limit exceeded") && !said.contains("does not keep state"), "{said}");
    assert_eq!(latest(), before, "nothing was sent");
    assert_ne!(root_of(&chain, &account), pair);
    // within what it keeps, by one block: found between the last step it answered and the one it refused
    let (ok, said) = through(&cfg, keeps(91, -32000, missing));
    assert!(ok, "{said}");
    assert_eq!(root_of(&chain, &account), pair);
}

/// #381: an executor or a fallback handler on the account, module types the hybrid migration does
/// not handle. An executor makes the account act through `executeFromExecutor`, and a fallback
/// handler answers calls to it, neither with the pair's signatures. `owner hybrid` reads them from
/// the account's events, asks the chain whether each is installed now, and refuses one that is,
/// naming it, before any key signs and with nothing sent; once it is uninstalled, the migration
/// goes through. A fallback handler of call type delegatecall installed in Kernel's enable mode
/// emits no `ModuleInstalled(3)` and its trace no `installModule` call (#385), and the selector its
/// `SelectorSet` names shows it (#384). The
/// handover after `owner recover` (`--as-recovery`) refuses an executor the same way.
#[cfg(feature = "hybrid-experimental")]
#[test]
fn owner_hybrid_refuses_an_executor_or_a_fallback_handler() {
    let chain = chain_or_skip!("hybrid-modules");
    let (owner, agent, recovery, new_owner, stray) = (key(1), key(2), key(3), key(4), key(7));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    let fixture: Value = serde_json::from_str(
        &std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/hybrid-code.json")).unwrap(),
    )
    .unwrap();
    let account = chain.deploy(&chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until)));
    let check = {
        let code = hex::decode(fixture["leanSphincsCheckInitCode"].as_str().unwrap().trim_start_matches("0x")).unwrap();
        chain.send_from(FACILITATOR, None, code)["contractAddress"].as_str().unwrap().to_string()
    };
    let (validator, recovery_validator, _) = hybrid_modules(&chain, &fixture, &check, "LeanSphincs");
    let seed = |b: u8| format!("0x{}", format!("{b:02x}").repeat(32));
    let config = |name: &str, owner_key: &Key, owner_seed: u8| {
        let path = chain.config(
            name,
            &Cfg { account: Some(account.clone()), recovery: Some(&recovery), ..base_cfg(owner_key, &agent, &counter, until) },
        );
        let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        v["ownerSecondKey"] = json!({"scheme": "leansphincs", "software": seed(owner_seed)});
        v["recoverySecondKey"] = json!({"scheme": "leansphincs", "software": seed(0x7c)});
        std::fs::write(&path, v.to_string()).unwrap();
        path
    };
    let cfg = config("hybrid.json", &owner, 0x0e);

    // two modules that take any call and answer nothing, as Kernel needs of a module it installs
    let (executor, fallback) = ("0x7000000000000000000000000000000000000021", "0x7000000000000000000000000000000000000022");
    for module in [executor, fallback] {
        chain.rpc("anvil_setCode", json!([module, "0x00"]));
    }
    let selector = hex::decode("5ca1ab1e").unwrap();
    // Kernel's installModule and uninstallModule, each a root operation
    let module_op = |function: &str, module_type: u8, module: &str, data: Vec<u8>| {
        let mut call = alloy::primitives::keccak256(function)[..4].to_vec();
        call.extend((U256::from(module_type), module.parse::<Address>().unwrap(), Bytes::from(data)).abi_encode_params());
        chain.ok(&["op", "send", "--agent", &cfg, "--root", "--target", &account, "--data", &Bytes::from(call).to_string()]);
    };
    let (install, uninstall) = ("installModule(uint256,address,bytes)", "uninstallModule(uint256,address,bytes)");
    // initData: no hook and (executorData, hookData) for an executor; the selector, no hook and
    // (selectorData, hookData) for a fallback handler, its selectorData the call type (single)
    let executor_init = [&[0u8; 20][..], &(Bytes::new(), Bytes::new()).abi_encode_params()].concat();
    let fallback_init = [&selector[..], &[0u8; 20], &(Bytes::from(vec![0u8]), Bytes::new()).abi_encode_params()].concat();
    let block = || chain.rpc("eth_blockNumber", json!([]));
    let p256_root = chain.addr("p256Validator").parse::<Address>().unwrap();

    // an executor installed: refused, named, with nothing sent
    module_op(install, 2, executor, executor_init.clone());
    let before = block();
    let why = chain.fails(&["owner", "hybrid", "--agent", &cfg]);
    assert!(why.contains(&format!("the executor {executor} (module type 2) is installed")), "{why}");
    assert!(why.contains("a module type the hybrid migration does not handle") && why.contains("Nothing was sent"), "{why}");
    assert_eq!(block(), before, "nothing was sent");
    assert_eq!(root_of(&chain, &account), p256_root, "the root is unchanged");

    // the executor uninstalled, a fallback handler installed: refused in the same way
    module_op(uninstall, 2, executor, vec![]);
    module_op(install, 3, fallback, fallback_init);
    let before = block();
    let why = chain.fails(&["owner", "hybrid", "--agent", &cfg]);
    assert!(why.contains(&format!("the fallback handler {fallback} (module type 3) is installed on the account for the selector 0x5ca1ab1e")), "{why}");
    assert!(why.contains("a module type the hybrid migration does not handle") && why.contains("Nothing was sent"), "{why}");
    assert_eq!(block(), before, "nothing was sent");
    assert_eq!(root_of(&chain, &account), p256_root, "the root is unchanged");

    // #384: a fallback handler of call type delegatecall installed in enable mode, with no
    // ModuleInstalled(3): refused by the selector its SelectorSet names
    module_op(uninstall, 3, fallback, selector);
    let (enabled, delegate) = ("0x7000000000000000000000000000000000000023", "0x7000000000000000000000000000000000000024");
    chain.rpc("anvil_setCode", json!([enabled, chain.code["contracts"]["p256Validator"]["code"]]));
    chain.rpc("anvil_setCode", json!([delegate, "0x00"]));
    let delegated = [0xfa, 0x11, 0xba, 0x11];
    let receipt = enable_mode_fallback(&chain, &account, &owner, enabled, &stray, delegated, delegate);
    assert_eq!(routed_to(&chain, &account, delegated), delegate.parse::<Address>().unwrap(), "the selector is routed to the handler");
    let module_installed = format!("{}", alloy::primitives::keccak256("ModuleInstalled(uint256,address)"));
    let types: Vec<U256> = receipt["logs"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|log| log["address"].as_str().unwrap().eq_ignore_ascii_case(&account) && log["topics"][0] == module_installed)
        .map(|log| U256::from_str_radix(&log["data"].as_str().unwrap()[2..66], 16).unwrap())
        .collect();
    assert_eq!(types, vec![U256::from(1u8)], "the enabled validator's install alone: no ModuleInstalled(3)");
    // #385: enable mode routes the selector with no installModule call, so its trace shows none
    let trace = chain.rpc("debug_traceTransaction", json!([receipt["transactionHash"], {"tracer": "callTracer"}]));
    let (mut frames, mut inputs) = (vec![&trace], Vec::new());
    while let Some(frame) = frames.pop() {
        inputs.push(frame["input"].as_str().unwrap().to_string());
        frames.extend(frame["calls"].as_array().into_iter().flatten());
    }
    let install_call = format!("0x{}", hex::encode(&alloy::primitives::keccak256(install)[..4]));
    assert!(inputs.len() > 1 && !inputs.iter().any(|input| input.starts_with(&install_call)), "no installModule frame: {inputs:?}");
    let before = block();
    let why = chain.fails(&["owner", "hybrid", "--agent", &cfg]);
    assert!(why.contains(&format!("the fallback handler {delegate} (module type 3) is installed on the account for the selector 0xfa11ba11")), "{why}");
    assert!(why.contains("Nothing was sent"), "{why}");
    assert_eq!(block(), before, "nothing was sent");
    assert_eq!(root_of(&chain, &account), p256_root, "the root is unchanged");

    // that one uninstalled too: the migration goes through
    module_op(uninstall, 3, delegate, delegated.to_vec());
    chain.ok(&["owner", "hybrid", "--agent", &cfg]);
    assert_eq!(root_of(&chain, &account), validator.parse::<Address>().unwrap(), "the root is the owner's pair");

    // #384: the handover reads them the same way. An executor installed by the owner's pair, then
    // the recovery pair made root: `owner hybrid --as-recovery` refuses, with nothing sent
    module_op(install, 2, executor, executor_init);
    chain.ok(&["owner", "recover", "--agent", &cfg]);
    assert_eq!(root_of(&chain, &account), recovery_validator.parse::<Address>().unwrap(), "the recovery pair is root");
    let fresh = config("new-device.json", &new_owner, 0x44);
    let before = block();
    let why = chain.fails(&["owner", "hybrid", "--as-recovery", "--agent", &fresh]);
    assert!(why.contains(&format!("the executor {executor} (module type 2) is installed")) && why.contains("Nothing was sent"), "{why}");
    assert_eq!(block(), before, "nothing was sent");
    assert_eq!(root_of(&chain, &account), recovery_validator.parse::<Address>().unwrap(), "the recovery pair is still root");
}

/// #384, read by the trace since #385: a fallback handler whose `installModule(3, …)` call is not
/// in the input of the transaction that installed it. A root operation has the account run a
/// helper by `execute` of call type delegatecall ([`delegated_install`]), and the helper calls the
/// account itself. The trace shows that inner call: `owner hybrid` refuses, naming the handler and
/// the selector it routes, with nothing sent. Through an RPC whose trace shows no inner call, the
/// selector can be read neither from the trace nor from the input, and `owner hybrid` refuses for
/// that, with nothing sent: whether the handler is still installed cannot be told.
#[cfg(feature = "hybrid-experimental")]
#[test]
fn owner_hybrid_refuses_a_fallback_handler_whose_selector_it_cannot_read() {
    let chain = chain_or_skip!("hybrid-unread");
    let (owner, agent, recovery) = (key(1), key(2), key(3));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    let fixture: Value = serde_json::from_str(
        &std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/hybrid-code.json")).unwrap(),
    )
    .unwrap();
    let account = chain.deploy(&chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until)));
    let check = {
        let code = hex::decode(fixture["leanSphincsCheckInitCode"].as_str().unwrap().trim_start_matches("0x")).unwrap();
        chain.send_from(FACILITATOR, None, code)["contractAddress"].as_str().unwrap().to_string()
    };
    hybrid_modules(&chain, &fixture, &check, "LeanSphincs");
    let seed = |b: u8| format!("0x{}", format!("{b:02x}").repeat(32));
    let cfg = chain.config(
        "hybrid.json",
        &Cfg { account: Some(account.clone()), recovery: Some(&recovery), ..base_cfg(&owner, &agent, &counter, until) },
    );
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&cfg).unwrap()).unwrap();
    v["ownerSecondKey"] = json!({"scheme": "leansphincs", "software": seed(0x0e)});
    v["recoverySecondKey"] = json!({"scheme": "leansphincs", "software": seed(0x7c)});
    std::fs::write(&cfg, v.to_string()).unwrap();

    let (helper, fallback) = ("0x7000000000000000000000000000000000000025", "0x7000000000000000000000000000000000000026");
    let selector = [0x5c, 0xa1, 0xab, 0x1e];
    let by = delegated_install(&chain, &account, &cfg, helper, fallback, selector, &[]);
    assert_eq!(routed_to(&chain, &account, selector), fallback.parse::<Address>().unwrap(), "the handler is installed");
    let install = &alloy::primitives::keccak256("installModule(uint256,address,bytes)")[..4];
    let input = chain.rpc("eth_getTransactionByHash", json!([by]))["input"].as_str().unwrap().to_string();
    assert!(!input.contains(&hex::encode(install)), "the transaction's input holds no installModule call");

    let block = || chain.rpc("eth_blockNumber", json!([]));
    let before = block();
    // an RPC whose trace shows no inner call: the selector cannot be read
    let top_frame = tracing_proxy(chain.url.clone(), Some(|answer| answer["result"]["calls"] = json!([])));
    let (ok, why) = chain.through(&top_frame, &["owner", "hybrid", "--agent", &cfg]);
    assert!(!ok && why.contains(&format!("the fallback handler {fallback} (module type 3) installed by the transaction")), "{why}");
    assert!(why.contains("the selector it routes cannot be read from it") && why.contains("Nothing was sent"), "{why}");
    // the trace shows the inner call: refused, naming the handler and the selector
    let why = chain.fails(&["owner", "hybrid", "--agent", &cfg]);
    assert!(why.contains(&format!("the fallback handler {fallback} (module type 3) is installed on the account for the selector 0x5ca1ab1e")), "{why}");
    assert!(why.contains("Nothing was sent"), "{why}");
    assert_eq!(block(), before, "nothing was sent");
    assert_eq!(root_of(&chain, &account), chain.addr("p256Validator").parse::<Address>().unwrap(), "the root is unchanged");
}

/// #385, the decoy of the review of #384: a fallback handler for the selector B, installed by an
/// inner call ([`delegated_install`]), and an `installModule(3, handler, A)` call in the same
/// transaction's input as bytes nothing runs, A routed nowhere. Read from the input alone, the
/// install gives A, which is not installed, and B is never asked. The trace shows the call that
/// ran: `owner hybrid` refuses, naming B, with nothing sent. Through an RPC that serves no tracing
/// it refuses for that, with nothing sent. B uninstalled, the migration goes through, and the
/// handover after `owner recover` (`--as-recovery`) reads the history the same way.
#[cfg(feature = "hybrid-experimental")]
#[test]
fn owner_hybrid_reads_a_fallback_handlers_install_from_its_trace() {
    let chain = chain_or_skip!("hybrid-decoy");
    let (owner, agent, recovery, new_owner) = (key(1), key(2), key(3), key(4));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    let fixture: Value = serde_json::from_str(
        &std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/hybrid-code.json")).unwrap(),
    )
    .unwrap();
    let account = chain.deploy(&chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until)));
    let check = {
        let code = hex::decode(fixture["leanSphincsCheckInitCode"].as_str().unwrap().trim_start_matches("0x")).unwrap();
        chain.send_from(FACILITATOR, None, code)["contractAddress"].as_str().unwrap().to_string()
    };
    let (validator, recovery_validator, _) = hybrid_modules(&chain, &fixture, &check, "LeanSphincs");
    let seed = |b: u8| format!("0x{}", format!("{b:02x}").repeat(32));
    let config = |name: &str, owner_key: &Key, owner_seed: u8| {
        let path = chain.config(
            name,
            &Cfg { account: Some(account.clone()), recovery: Some(&recovery), ..base_cfg(owner_key, &agent, &counter, until) },
        );
        let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        v["ownerSecondKey"] = json!({"scheme": "leansphincs", "software": seed(owner_seed)});
        v["recoverySecondKey"] = json!({"scheme": "leansphincs", "software": seed(0x7c)});
        std::fs::write(&path, v.to_string()).unwrap();
        path
    };
    let cfg = config("hybrid.json", &owner, 0x0e);

    let (helper, fallback) = ("0x7000000000000000000000000000000000000027", "0x7000000000000000000000000000000000000028");
    let (a, b) = ([0xaa; 4], [0xbb; 4]);
    // the decoy: installModule(3, handler, A), after the arguments the helper passes on, where Kernel reads nothing
    let mut decoy = alloy::primitives::keccak256("installModule(uint256,address,bytes)")[..4].to_vec();
    decoy.extend((U256::from(3u8), fallback.parse::<Address>().unwrap(), fallback_init(a)).abi_encode_params());
    let by = delegated_install(&chain, &account, &cfg, helper, fallback, b, &decoy);
    assert_eq!(routed_to(&chain, &account, b), fallback.parse::<Address>().unwrap(), "B is routed to the handler");
    assert_eq!(routed_to(&chain, &account, a), Address::ZERO, "A is routed nowhere");
    let input = chain.rpc("eth_getTransactionByHash", json!([by]))["input"].as_str().unwrap().to_string();
    assert!(input.contains(&hex::encode(&decoy)), "the decoy is in the transaction's input");

    let block = || chain.rpc("eth_blockNumber", json!([]));
    let p256_root = chain.addr("p256Validator").parse::<Address>().unwrap();
    let no_tracing = tracing_proxy(chain.url.clone(), None);
    let may_install = format!("the account's history holds a transaction that may install a fallback handler ({})", by.as_str().unwrap());
    let untraced = |why: &str| why.contains(&may_install) && why.contains("this RPC does not serve tracing to read it") && why.contains("nothing was sent");
    let before = block();
    let (ok, why) = chain.through(&no_tracing, &["owner", "hybrid", "--agent", &cfg]);
    assert!(!ok && untraced(&why), "{why}");
    // an RPC that answers the trace with nothing, and no error: refused too
    let no_trace = tracing_proxy(chain.url.clone(), Some(|answer| answer["result"] = Value::Null));
    let (ok, why) = chain.through(&no_trace, &["owner", "hybrid", "--agent", &cfg]);
    assert!(!ok && why.contains(&may_install) && why.contains("answers its trace with no call") && why.contains("nothing was sent"), "{why}");
    // the trace shows the call that ran: B, from the call tracer, and from trace_transaction where that alone is served
    let b_installed = format!("the fallback handler {fallback} (module type 3) is installed on the account for the selector 0xbbbbbbbb");
    let why = chain.fails(&["owner", "hybrid", "--agent", &cfg]);
    assert!(why.contains(&b_installed) && why.contains("Nothing was sent"), "{why}");
    let flat_trace_only = failing_proxy(chain.url.clone(), "debug_traceTransaction");
    let (ok, why) = chain.through(&flat_trace_only, &["owner", "hybrid", "--agent", &cfg]);
    assert!(!ok && why.contains(&b_installed), "{why}");
    assert_eq!(block(), before, "nothing was sent");
    assert_eq!(root_of(&chain, &account), p256_root, "the root is unchanged");

    // B uninstalled: the trace reads the install, the chain shows it gone, and the migration goes through
    let mut uninstall = alloy::primitives::keccak256("uninstallModule(uint256,address,bytes)")[..4].to_vec();
    uninstall.extend((U256::from(3u8), fallback.parse::<Address>().unwrap(), Bytes::from(b.to_vec())).abi_encode_params());
    chain.ok(&["op", "send", "--agent", &cfg, "--root", "--target", &account, "--data", &Bytes::from(uninstall).to_string()]);
    chain.ok(&["owner", "hybrid", "--agent", &cfg]);
    assert_eq!(root_of(&chain, &account), validator.parse::<Address>().unwrap(), "the root is the owner's pair");

    // the handover reads the history the same way
    chain.ok(&["owner", "recover", "--agent", &cfg]);
    assert_eq!(root_of(&chain, &account), recovery_validator.parse::<Address>().unwrap(), "the recovery pair is root");
    let fresh = config("new-device.json", &new_owner, 0x44);
    let before = block();
    let (ok, why) = chain.through(&no_tracing, &["owner", "hybrid", "--as-recovery", "--agent", &fresh]);
    assert!(!ok && untraced(&why), "{why}");
    assert_eq!(block(), before, "nothing was sent");
    assert_eq!(root_of(&chain, &account), recovery_validator.parse::<Address>().unwrap(), "the recovery pair is still root");
    chain.ok(&["owner", "hybrid", "--as-recovery", "--agent", &fresh]);
    assert_eq!(root_of(&chain, &account), validator.parse::<Address>().unwrap(), "the owner's validator is root again");
}

/// A fallback handler's `initData` for `selector`: the selector, no hook, and (selectorData,
/// hookData) with the call type single as its selectorData.
#[cfg(feature = "hybrid-experimental")]
fn fallback_init(selector: [u8; 4]) -> Bytes {
    Bytes::from([&selector[..], &[0u8; 20], &(Bytes::from(vec![0u8]), Bytes::new()).abi_encode_params()].concat())
}

/// A fallback handler `module` for `selector` (a module that takes any call and answers nothing),
/// installed by a call whose calldata is not in the transaction's input: a root operation has the
/// account run `helper`, 42 bytes placed here, by `execute` of call type delegatecall, with
/// `installModule`'s arguments and then `trailing`, which the helper passes on and Kernel does not
/// read. The helper puts `installModule`'s selector in front of its own calldata at run time and
/// calls the account itself. The hash of the transaction, read from the handler's
/// `ModuleInstalled`.
#[cfg(feature = "hybrid-experimental")]
fn delegated_install(chain: &Chain, account: &str, cfg: &str, helper: &str, module: &str, selector: [u8; 4], trailing: &[u8]) -> Value {
    let install = &alloy::primitives::keccak256("installModule(uint256,address,bytes)")[..4];
    // PUSH4 installModule, PUSH1 224, SHL, PUSH1 0, MSTORE; CALLDATACOPY(4, 0, CALLDATASIZE);
    // CALL(GAS, ADDRESS, 0, 0, CALLDATASIZE + 4, 0, 0); JUMPI to STOP, else REVERT(0, 0)
    let code = format!("0x63{}60e01b600052366000600437600060003660040160006000305af160285760006000fd5b00", hex::encode(install));
    chain.rpc("anvil_setCode", json!([helper, code]));
    chain.rpc("anvil_setCode", json!([module, "0x00"]));
    let arguments = (U256::from(3u8), module.parse::<Address>().unwrap(), fallback_init(selector)).abi_encode_params();
    let mut mode = [0u8; 32];
    mode[0] = 0xff; // call type delegatecall
    let mut run = alloy::primitives::keccak256("execute(bytes32,bytes)")[..4].to_vec();
    run.extend((B256::from(mode), Bytes::from([helper.parse::<Address>().unwrap().as_slice(), &arguments, trailing].concat())).abi_encode_params());
    chain.ok(&["op", "send", "--agent", cfg, "--root", "--target", account, "--data", &Bytes::from(run).to_string()]);
    let module_installed = format!("{}", alloy::primitives::keccak256("ModuleInstalled(uint256,address)"));
    let logs = chain.rpc("eth_getLogs", json!([{"address": account, "fromBlock": "0x0", "toBlock": "latest", "topics": [module_installed]}]));
    let ours = |log: &&Value| log["data"].as_str().unwrap().ends_with(&module[2..].to_lowercase());
    logs.as_array().unwrap().iter().rev().find(ours).unwrap()["transactionHash"].clone()
}

/// #385: a node in front of `chain_url` that passes every request on but the tracing ones:
/// `debug_traceTransaction` and `trace_transaction` are answered with an error, as most public
/// RPCs answer them; with `rewrite`, `debug_traceTransaction` is passed on and its answer
/// rewritten (a trace that shows no inner call, or none at all).
#[cfg(feature = "hybrid-experimental")]
fn tracing_proxy(chain_url: String, rewrite: Option<fn(&mut Value)>) -> String {
    http_stub(move |body| {
        let request: Value = serde_json::from_str(body).unwrap();
        let method = request["method"].as_str().unwrap_or_default();
        let answer = if let (Some(rewrite), "debug_traceTransaction") = (rewrite, method) {
            let mut answer: Value = serde_json::from_str(&http_post(&chain_url, body)).unwrap();
            rewrite(&mut answer);
            answer.to_string()
        } else if method == "debug_traceTransaction" || method == "trace_transaction" {
            json!({"jsonrpc": "2.0", "id": request["id"], "error": {"code": -32601, "message": "the method does not exist/is not available"}})
                .to_string()
        } else {
            http_post(&chain_url, body)
        };
        Some(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}", answer.len()))
    })
}

impl Chain {
    /// The CLI through the RPC `rpc` in place of the chain's.
    fn output_through(&self, rpc: &str, args: &[&str]) -> Output {
        let env = self.dir.join("through.env");
        std::fs::write(&env, format!("RPC_URL={rpc}\nGAS_WALLET_KEYFILE={}\n", self.dir.join("gas.key").display())).unwrap();
        Command::new(env!("CARGO_BIN_EXE_agent-signer"))
            .args(args)
            .args(["--env-file", env.to_str().unwrap()])
            .env_remove("BASE_SEPOLIA_RPC_URL")
            .env_remove("BUNDLER_URL")
            .env_remove("GAS_WALLET_KEYFILE")
            .env_remove("GAS_TOKEN_PAYMASTER")
            .env_remove("RPC_TIMEOUT_SECS")
            .output()
            .unwrap()
    }

    /// The same: whether it succeeded, and all it said.
    #[cfg(feature = "hybrid-experimental")]
    fn through(&self, rpc: &str, args: &[&str]) -> (bool, String) {
        let out = self.output_through(rpc, args);
        (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
    }
}

/// The module Kernel routes `selector` to on the account (`selectorConfig(selector).target`).
#[cfg(feature = "hybrid-experimental")]
fn routed_to(chain: &Chain, account: &str, selector: [u8; 4]) -> Address {
    let mut data = alloy::primitives::keccak256("selectorConfig(bytes4)")[..4].to_vec();
    data.extend(B256::right_padding_from(&selector));
    Address::from_slice(&chain.call(account, data)[44..64])
}

/// #384: a fallback handler of call type delegatecall for `selector`, installed in Kernel's enable
/// mode. An operation on the path of `validator` (a P256Validator new to the account, enabled with
/// `k`'s key) carries the enable data, which the root key `root` signs for (Kernel's EIP-712
/// `Enable` in the account's domain); its selectorData routes `selector` to `handler`, and the
/// operation calls `selector`. Kernel installs a selector of call type delegatecall without a
/// `ModuleInstalled(3)` and grants it to the validator with a `SelectorSet`. Neither the CLI nor
/// the phone sends an operation in enable mode; it is built by hand, as
/// `an_enable_mode_install_carries_the_spent_amounts` builds one. The receipt of `handleOps`.
#[cfg(feature = "hybrid-experimental")]
fn enable_mode_fallback(chain: &Chain, account: &str, root: &Key, validator: &str, k: &Key, selector: [u8; 4], handler: &str) -> Value {
    use alloy::primitives::keccak256;
    use p256::ecdsa::signature::hazmat::PrehashSigner;
    let acct: Address = account.parse().unwrap();
    let sign = |k: &Key, h: B256| -> Vec<u8> {
        let mut scalar = [0u8; 32];
        scalar.copy_from_slice(&hex::decode(&k.scalar[2..]).unwrap());
        let s: p256::ecdsa::Signature = SigningKey::from_bytes(&scalar.into()).unwrap().sign_prehash(&h.0).unwrap();
        let (r, s) = s.normalize_s().split_bytes();
        [r.as_slice(), s.as_slice()].concat()
    };
    let validator_data = Bytes::from([public(k).x, public(k).y].concat());
    // selector ‖ handler ‖ no hook ‖ (selectorInitData: the call type, delegatecall; hookInitData)
    let handler: Address = handler.parse().unwrap();
    let selector_data =
        Bytes::from([&selector[..], handler.as_slice(), &[0u8; 20], &(Bytes::from(vec![0xffu8]), Bytes::new()).abi_encode_params()].concat());
    let hook = Address::with_last_byte(1);
    let enable_typehash = B256::from_slice(&hex::decode("b17ab1224aca0d4255ef8161acaf2ac121b8faa32a4b2258c912cc5f8308c505").unwrap());
    let nonce = install_nonce(chain, account, validator);
    let struct_hash = keccak256(
        (enable_typehash, vid(validator), nonce, hook, keccak256(&validator_data), keccak256(Bytes::new()), keccak256(&selector_data)).abi_encode(),
    );
    let domain = keccak256(
        (
            keccak256("EIP712Domain(string name,string version,uint256 chainId,address verifyingContract)"),
            keccak256("Kernel"),
            keccak256("0.3.3"),
            U256::from(31337u64),
            acct,
        )
            .abi_encode(),
    );
    let digest = keccak256([&[0x19u8, 0x01][..], domain.as_slice(), struct_hash.as_slice()].concat());
    // enable mode: the first byte of the nonce key, on the validator's path
    let entry_point = chain.addr("entryPoint");
    let key = owner_core::kernel::validator_nonce_key(validator.parse().unwrap()) | (alloy::primitives::aliases::U192::from(1u8) << 184);
    let op_nonce = carry_287::getNonceCall::abi_decode_returns(&chain.call(&entry_point, carry_287::getNonceCall { sender: acct, key }.abi_encode())).unwrap();
    let unsigned = owner_core::user_op::PackedUserOp {
        sender: acct,
        nonce: op_nonce,
        init_code: Bytes::new(),
        call_data: Bytes::from(selector.to_vec()),
        account_gas_limits: owner_core::kernel::pack_gas(3_000_000, 300_000),
        pre_verification_gas: U256::from(100_000u64),
        gas_fees: B256::ZERO,
        paymaster_and_data: Bytes::new(),
    };
    let hash = owner_core::user_op::user_op_hash(&unsigned, entry_point.parse().unwrap(), 31337);
    let enable = (validator_data, Bytes::new(), selector_data, Bytes::from(sign(root, digest)), Bytes::from(sign(k, hash))).abi_encode_params();
    let op = PackedUserOperation {
        sender: acct,
        nonce: op_nonce,
        initCode: Bytes::new(),
        callData: unsigned.call_data,
        accountGasLimits: unsigned.account_gas_limits,
        preVerificationGas: unsigned.pre_verification_gas,
        gasFees: B256::ZERO,
        paymasterAndData: Bytes::new(),
        signature: [hook.as_slice(), &enable].concat().into(),
    };
    chain.send_from(FACILITATOR, Some(&entry_point), handleOpsCall { ops: vec![op], beneficiary: FACILITATOR.parse().unwrap() }.abi_encode())
}

/// The owner's pair lost (experimental/hybrid/MIGRATION.md, "Losing a key"): the recovery pair
/// makes itself root with `owner recover`, and as root hands the account to a new device's
/// pair with `owner hybrid --as-recovery`, taking the lost pair off. A recovery second key
/// that is not the installed one is refused before anything is signed; the lost owner's
/// config moves nothing after the handover, and the new one does.
#[cfg(feature = "hybrid-experimental")]
#[test]
fn the_recovery_pair_takes_the_account_back() {
    let chain = chain_or_skip!("hybrid-recovery");
    let (owner, agent, recovery, new_owner) = (key(1), key(2), key(3), key(4));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    let fixture: Value = serde_json::from_str(
        &std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/hybrid-code.json")).unwrap(),
    )
    .unwrap();
    let account = chain.deploy(&chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until)));
    let check = {
        let code = hex::decode(fixture["leanSphincsCheckInitCode"].as_str().unwrap().trim_start_matches("0x")).unwrap();
        chain.send_from(FACILITATOR, None, code)["contractAddress"].as_str().unwrap().to_string()
    };
    let (validator, recovery_validator, _) = hybrid_modules(&chain, &fixture, &check, "LeanSphincs");
    let seed = |b: u8| format!("0x{}", format!("{b:02x}").repeat(32));
    let config = |name: &str, owner_key: &Key, owner_seed: u8, recovery_seed: u8| {
        let path = chain.config(
            name,
            &Cfg {
                permission: "0x68796231",
                account: Some(account.clone()),
                recovery: Some(&recovery),
                ..base_cfg(owner_key, &agent, &counter, until)
            },
        );
        let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        v["secondKey"] = json!({"scheme": "leansphincs", "software": seed(0xa1)});
        v["ownerSecondKey"] = json!({"scheme": "leansphincs", "software": seed(owner_seed)});
        v["recoverySecondKey"] = json!({"scheme": "leansphincs", "software": seed(recovery_seed)});
        std::fs::write(&path, v.to_string()).unwrap();
        path
    };
    let cfg = config("hybrid.json", &owner, 0x0e, 0x7c);
    chain.ok(&["owner", "add-recovery", "--agent", &cfg]);
    chain.ok(&["owner", "hybrid", "--agent", &cfg]);
    assert_eq!(root_of(&chain, &account), validator.parse::<Address>().unwrap());

    // the owner's pair is lost. A recovery second key that is not the installed one is refused first
    let wrong = config("wrong-recovery.json", &owner, 0x0e, 0x7d);
    let why = chain.fails(&["owner", "recover", "--agent", &wrong]);
    assert!(why.contains("recovery second key is not the one the account's pair holds"), "{why}");
    // the recovery pair makes itself root
    chain.ok(&["owner", "recover", "--agent", &cfg]);
    assert_eq!(root_of(&chain, &account), recovery_validator.parse::<Address>().unwrap(), "the recovery pair is root");
    // which `health` says, by name
    let (code, said) = health(&chain, &cfg, &owner, &recovery);
    assert!(code != Some(0) && said.contains(&format!("the recovery key {} is the account's root: it has taken the account over", fingerprint_of(&recovery))), "{said}");

    // as root it hands the account to the new device's pair, on the owner's hybrid validator; a
    // handover while the recovery pair is not root is refused first, with the reason
    let fresh = config("new-device.json", &new_owner, 0x44, 0x7c);
    chain.ok(&["owner", "hybrid", "--as-recovery", "--agent", &fresh]);
    assert_eq!(root_of(&chain, &account), validator.parse::<Address>().unwrap(), "the owner's validator is root again");
    let why = chain.fails(&["owner", "hybrid", "--as-recovery", "--agent", &fresh]);
    assert!(why.contains("`owner recover` first"), "{why}");
    // the recovery pair stays installed with its one right: Kernel keeps a validator and its
    // grant across root changes, so it can take the account back again
    let acct: Address = account.parse().unwrap();
    let mut data = alloy::primitives::keccak256("isInitialized(address)")[..4].to_vec();
    data.extend(acct.abi_encode());
    assert_eq!(chain.call(&recovery_validator, data)[31], 1, "the recovery pair is still installed");
    let mut data = alloy::primitives::keccak256("isAllowedSelector(bytes21,bytes4)")[..4].to_vec();
    let mut vid = [0u8; 32];
    vid[0] = 0x01;
    vid[1..21].copy_from_slice(recovery_validator.parse::<Address>().unwrap().as_slice());
    data.extend(vid);
    let mut selector = [0u8; 32];
    selector[..4].copy_from_slice(&alloy::primitives::keccak256("changeRootValidator(bytes21,address,bytes,bytes)")[..4]);
    data.extend(selector);
    assert_eq!(chain.call(&account, data)[31], 1, "and may change the root");
    // the lost owner's config moves nothing: its P-256 key is not the pair's any more
    let why = chain.fails(&["permission", "rotate", "--agent", &cfg, "--old-id", "0x74657331"]);
    assert!(why.contains("is not the one the account's hybrid root holds"), "{why}");
    // the new device's pair does: the agent moves to its pair, and acts
    chain.ok(&["permission", "rotate", "--agent", &fresh, "--old-id", "0x74657331"]);
    let before = chain.counter();
    chain.ok(&["demo", "--agent", &fresh]);
    assert_eq!(chain.counter(), before + U256::from(1));
}

/// The same on a device, with the split the experiment measured: the owner's and the recovery
/// key's second keys are ML-DSA-65 keys the Secure Enclave makes and holds (`key second
/// --scheme mldsa65`), checked on chain by `MlDsa65Check` over the verifier
/// the experiment carries (third_party/eth-act-ml-dsa-fv); the agent's is of the hash-based
/// scheme. Ordinary use only: fresh keys, used and then deleted.
///
/// Run on a Mac with a Secure Enclave and macOS 26, unlocked:
/// `cargo test -p agent-signer --features insecure-software-keys,hybrid-experimental,secure-enclave --test anvil_cli the_owners_ml_dsa -- --ignored`
#[cfg(all(feature = "hybrid-experimental", feature = "secure-enclave", target_os = "macos"))]
#[test]
#[ignore = "requires an Apple Secure Enclave with ML-DSA (macOS 26), unlocked"]
fn the_owners_ml_dsa_key_in_the_enclave_moves_the_account() {
    let chain = chain_or_skip!("hybrid-owner-mldsa");
    let (owner, agent, recovery) = (key(1), key(2), key(3));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    let fixture: Value = serde_json::from_str(
        &std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/hybrid-code.json")).unwrap(),
    )
    .unwrap();
    let account = chain.deploy(&chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until)));
    let deploy = |name: &str, args: Vec<u8>| {
        let mut code = hex::decode(fixture[name].as_str().unwrap().trim_start_matches("0x")).unwrap();
        code.extend(args);
        chain.send_from(FACILITATOR, None, code)["contractAddress"].as_str().unwrap().to_string()
    };
    // the verifier as the experiment carries it, at an address of its own; the check asks it
    let verifier = "0x000000000000000000000000000000000000d5a6";
    let runtime = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../experimental/hybrid/third_party/eth-act-ml-dsa-fv/MlDsaOpt/65/opt.hex"),
    )
    .unwrap();
    chain.rpc("anvil_setCode", json!([verifier, format!("0x{}", runtime.trim().trim_start_matches("0x"))]));
    let mldsa = deploy("mlDsa65CheckInitCode", verifier.parse::<Address>().unwrap().abi_encode());
    let (validator, recovery_validator, _) = hybrid_modules(&chain, &fixture, &mldsa, "MlDsa65");
    let lean = deploy("leanSphincsCheckInitCode", vec![]);
    hybrid_modules(&chain, &fixture, &lean, "LeanSphincs");

    // the two keys the enclave makes, each under a label of this run
    let labels = [format!("agent-keys-test-owner-{}", std::process::id()), format!("agent-keys-test-recovery-{}", std::process::id())];
    for label in &labels {
        let made = chain.ok(&["key", "second", "--scheme", "mldsa65", "--label", label]);
        assert!(made.contains("ML-DSA-65, 1952 bytes"), "{made}");
    }
    let config = |name: &str, owner_pair: bool| {
        let path = chain.config(
            name,
            &Cfg {
                permission: "0x68796231",
                account: Some(account.clone()),
                recovery: Some(&recovery),
                ..base_cfg(&owner, &agent, &counter, until)
            },
        );
        let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        v["secondKey"] = json!({"scheme": "leansphincs", "software": format!("0x{}", "a1".repeat(32))});
        if owner_pair {
            v["ownerSecondKey"] = json!({"scheme": "mldsa65", "secureEnclave": labels[0]});
        }
        v["recoverySecondKey"] = json!({"scheme": "mldsa65", "secureEnclave": labels[1]});
        std::fs::write(&path, v.to_string()).unwrap();
        path
    };
    let cfg = config("hybrid.json", true);

    // the owner's one operation: two ML-DSA-65 proofs checked on chain at install
    chain.ok(&["owner", "hybrid", "--agent", &cfg]);
    assert_eq!(root_of(&chain, &account), validator.parse::<Address>().unwrap());
    // the agent's permission moves by an operation whose ML-DSA-65 signature the enclave made
    chain.ok(&["permission", "rotate", "--agent", &cfg, "--old-id", "0x74657331"]);
    let before = chain.counter();
    chain.ok(&["demo", "--agent", &cfg]);
    assert_eq!(chain.counter(), before + U256::from(1));
    // the owner's P-256 key alone is refused; with the enclave's key beside it, it is not
    let alone = config("owner-alone.json", false);
    chain.fails(&["permission", "revoke", "--agent", &alone, "--id", "0x68796231"]);
    chain.ok(&["permission", "revoke", "--agent", &cfg, "--id", "0x68796231"]);
    chain.fails(&["demo", "--agent", &cfg]);

    // the owner's pair lost: the recovery pair, its second key in the enclave, takes root, and
    // hands the account to a new device's pair, whose ML-DSA-65 key the enclave makes too
    chain.ok(&["owner", "recover", "--agent", &cfg]);
    assert_eq!(root_of(&chain, &account), recovery_validator.parse::<Address>().unwrap(), "the recovery pair is root");
    let new_label = format!("agent-keys-test-new-owner-{}", std::process::id());
    chain.ok(&["key", "second", "--scheme", "mldsa65", "--label", &new_label]);
    let fresh = {
        let new_owner = key(4);
        let path = chain.config(
            "new-device.json",
            &Cfg { permission: "0x68796232", account: Some(account.clone()), recovery: Some(&recovery), ..base_cfg(&new_owner, &agent, &counter, until) },
        );
        let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        v["secondKey"] = json!({"scheme": "leansphincs", "software": format!("0x{}", "a2".repeat(32))});
        v["ownerSecondKey"] = json!({"scheme": "mldsa65", "secureEnclave": new_label});
        v["recoverySecondKey"] = json!({"scheme": "mldsa65", "secureEnclave": labels[1]});
        std::fs::write(&path, v.to_string()).unwrap();
        path
    };
    chain.ok(&["owner", "hybrid", "--as-recovery", "--agent", &fresh]);
    assert_eq!(root_of(&chain, &account), validator.parse::<Address>().unwrap(), "the owner's validator is root again, with the new pair");
    // the new device's pair installs a permission and the agent acts under it
    chain.ok(&["permission", "add", "--agent", &fresh]);
    chain.ok(&["demo", "--agent", &fresh]);

    // the run's keys are deleted: their files are their only handles
    let dir = std::env::var_os("TPM_SIGN_ENCLAVE_DIR").map(std::path::PathBuf::from).unwrap_or_else(|| {
        std::path::PathBuf::from(std::env::var_os("HOME").unwrap()).join("Library/Application Support/tpm_sign/enclave")
    });
    for label in labels.iter().chain([&new_label]) {
        std::fs::remove_file(dir.join(format!("{label}.mldsa65"))).unwrap();
    }
}

/// The agent's second key in the chip, the default since 2026-12-12: `key second` with no
/// scheme has the Secure Enclave make an ML-DSA-65 key, the owner installs the agent's pair
/// with `HybridSigner` over `MlDsa65Check`, and the agent's operations carry both signatures,
/// the second made inside the enclave. The P-256 key alone is refused. Ordinary use only: a
/// fresh key, used and then deleted.
///
/// Run on a Mac with a Secure Enclave and macOS 26, unlocked:
/// `cargo test -p agent-signer --features insecure-software-keys,hybrid-experimental,secure-enclave --test anvil_cli the_agents_ml_dsa -- --ignored`
#[cfg(all(feature = "hybrid-experimental", feature = "secure-enclave", target_os = "macos"))]
#[test]
#[ignore = "requires an Apple Secure Enclave with ML-DSA (macOS 26), unlocked"]
fn the_agents_ml_dsa_key_in_the_enclave_signs_its_operations() {
    let chain = chain_or_skip!("hybrid-agent-mldsa");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    let fixture: Value = serde_json::from_str(
        &std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/hybrid-code.json")).unwrap(),
    )
    .unwrap();
    let account = chain.deploy(&chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until)));
    // the verifier as the experiment carries it, at an address of its own; the check asks it
    let verifier = "0x000000000000000000000000000000000000d5a6";
    let runtime = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../experimental/hybrid/third_party/eth-act-ml-dsa-fv/MlDsaOpt/65/opt.hex"),
    )
    .unwrap();
    chain.rpc("anvil_setCode", json!([verifier, format!("0x{}", runtime.trim().trim_start_matches("0x"))]));
    let mut code = hex::decode(fixture["mlDsa65CheckInitCode"].as_str().unwrap().trim_start_matches("0x")).unwrap();
    code.extend(verifier.parse::<Address>().unwrap().abi_encode());
    let mldsa = chain.send_from(FACILITATOR, None, code)["contractAddress"].as_str().unwrap().to_string();
    hybrid_modules(&chain, &fixture, &mldsa, "MlDsa65");

    // no `--scheme`: the default is the key the enclave holds
    let label = format!("agent-keys-test-agent-{}", std::process::id());
    let made = chain.ok(&["key", "second", "--label", &label]);
    assert!(made.contains("ML-DSA-65, 1952 bytes"), "{made}");
    let config = |name: &str, second: Option<Value>| {
        let path = chain.config(
            name,
            &Cfg { permission: "0x68796231", account: Some(account.clone()), ..base_cfg(&owner, &agent, &counter, until) },
        );
        let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        if let Some(second) = second {
            v["secondKey"] = second;
        }
        std::fs::write(&path, v.to_string()).unwrap();
        path
    };
    let cfg = config("agent-mldsa.json", Some(json!({"scheme": "mldsa65", "secureEnclave": label})));

    // the owner moves the agent to its pair; the module installs it only with the enclave's
    // signature of its install digest
    chain.ok(&["permission", "rotate", "--agent", &cfg, "--old-id", "0x74657331"]);
    let before = chain.counter();
    chain.ok(&["demo", "--agent", &cfg]);
    assert_eq!(chain.counter(), before + U256::from(1));
    // the P-256 key alone, as the config of a permission without a second key signs: refused
    let alone = config("alone.json", None);
    chain.fails(&["demo", "--agent", &alone]);
    assert_eq!(chain.counter(), before + U256::from(1));

    // the run's key is deleted: its file is its only handle
    let dir = std::env::var_os("TPM_SIGN_ENCLAVE_DIR").map(std::path::PathBuf::from).unwrap_or_else(|| {
        std::path::PathBuf::from(std::env::var_os("HOME").unwrap()).join("Library/Application Support/tpm_sign/enclave")
    });
    std::fs::remove_file(dir.join(format!("{label}.mldsa65"))).unwrap();
}

/// The same with the second key sealed to this machine's Secure Enclave: `key second` makes
/// the key and its file, the owner installs the pair from the file's public key, and the
/// agent's operation is signed with the seed the enclave opens. Ordinary use only: the file
/// goes back to the enclave as it was written.
///
/// Run on a Mac with a Secure Enclave, unlocked:
/// `cargo test -p agent-signer --features insecure-software-keys,hybrid-experimental,secure-enclave --test anvil_cli a_sealed_second_key -- --ignored`
#[cfg(all(feature = "hybrid-experimental", feature = "secure-enclave", target_os = "macos"))]
#[test]
#[ignore = "requires an Apple Secure Enclave, unlocked"]
fn a_sealed_second_key_signs_an_agents_operations() {
    let chain = chain_or_skip!("hybrid-sealed");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    let fixture: Value = serde_json::from_str(
        &std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/hybrid-code.json")).unwrap(),
    )
    .unwrap();
    let deploy = |name: &str, args: Vec<u8>| {
        let mut code = hex::decode(fixture[name].as_str().unwrap().trim_start_matches("0x")).unwrap();
        code.extend(args);
        chain.send_from(FACILITATOR, None, code)["contractAddress"].as_str().unwrap().to_string()
    };
    let account = chain.deploy(&chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until)));
    let check = deploy("leanSphincsCheckInitCode", vec![]);
    let signer = deploy("hybridSignerInitCode", check.parse::<Address>().unwrap().abi_encode());
    let dep_path = chain.dir.join("deployments.json");
    let mut dep: Value = serde_json::from_str(&std::fs::read_to_string(&dep_path).unwrap()).unwrap();
    dep["hybridSignerLeanSphincs"] = json!(signer);
    std::fs::write(&dep_path, dep.to_string()).unwrap();

    // the key is made and sealed: the file is written once, readable by its owner alone, and holds no seed in the clear
    let sealed_file = chain.dir.join("second.sealed").to_string_lossy().into_owned();
    let made = chain.ok(&["key", "second", "--scheme", "leansphincs", "--out", &sealed_file]);
    let public = made.lines().find_map(|l| l.strip_prefix("second key:")).unwrap().trim().to_string();
    assert_eq!(public.len(), 2 + 64, "{made}");
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&sealed_file).unwrap().permissions().mode() & 0o777, 0o600);
    }
    // sealed to both of the enclave's keys, P-256 and ML-KEM-768: version 2 of the container
    let file = std::fs::read(&sealed_file).unwrap();
    let parts = hw_signer::sealed::parts(&file).unwrap();
    assert_eq!(&file[..5], b"AKSE\x02");
    assert_eq!(parts.kem.as_ref().map(|k| k.encapsulated.len()), Some(1088), "an ML-KEM-768 ciphertext");
    let why = chain.fails(&["key", "second", "--scheme", "leansphincs", "--out", &sealed_file]);
    assert!(why.contains("is not written over another"), "{why}");

    let path = chain.config(
        "sealed.json",
        &Cfg { permission: "0x68796231", account: Some(account.clone()), ..base_cfg(&owner, &agent, &counter, until) },
    );
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    v["secondKey"] = json!({"scheme": "leansphincs", "sealed": sealed_file});
    std::fs::write(&path, v.to_string()).unwrap();

    // the owner installs the pair; the chain holds the hash of the key the file opens to
    chain.ok(&["permission", "rotate", "--agent", &path, "--old-id", "0x74657331"]);
    let shown = chain.ok(&["permission", "show", "--agent", &path]);
    assert!(shown.contains("  ok second key") && !shown.contains("DIFF"), "{shown}");
    let hash = alloy::primitives::keccak256(hex::decode(public.trim_start_matches("0x")).unwrap());
    assert!(shown.contains(&hash.to_string()), "{shown}");

    // the agent's operations, each signed with the seed the enclave opens; a file sealed to both
    // keys draws no warning (one sealed to P-256 alone would)
    let before = chain.counter();
    let signed = chain.ok(&["demo", "--agent", &path]);
    assert!(!signed.contains("P-256 key alone"), "{signed}");
    chain.ok(&["demo", "--agent", &path]);
    assert_eq!(chain.counter(), before + U256::from(2));
}

mod pull_abi {
    alloy::sol! {
        function pull(address token, address from, address to, uint256 amount) external;
        function approve(address spender, uint256 amount) external returns (bool);
    }
}

/// `op batch`: several calls as one operation of the agent, and the shape a
/// protocol that pulls tokens needs (`--allow`): the allowance, the call that
/// uses it, the allowance taken back. The spender here is a contract that
/// pulls what it is told to, as a lending pool pulls a supply. The mandate
/// judges every call: one refused call refuses them all, and an allowance
/// that would be left standing is refused.
#[test]
fn a_batch_gives_an_allowance_for_one_operation() {
    let chain = chain_or_skip!("batch");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    let fixture: Value = serde_json::from_str(
        &std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/trading-code.json")).unwrap(),
    )
    .unwrap();
    let deploy = |name: &str| {
        let code = hex::decode(fixture[name].as_str().unwrap().trim_start_matches("0x")).unwrap();
        chain.send_from(FACILITATOR, None, code)["contractAddress"].as_str().unwrap().to_string()
    };
    let (token, pool) = (deploy("mockTokenInitCode"), deploy("relayerInitCode"));
    let sink: Address = "0x00000000000000000000000000000000000051c0".parse().unwrap();

    let account = chain.deploy(&chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until)));
    let acct: Address = account.parse().unwrap();
    // the mandate: the token within 100 a time and 250 in all, the pool's `pull`, the counter
    const PULL: &str = "0xdc772e94";
    assert_eq!(hex::encode(pull_abi::pullCall::SELECTOR), PULL.trim_start_matches("0x"));
    let cfg = chain.config(
        "pool.json",
        &Cfg {
            permission: "0x706f6f6c",
            // the token's `approve` is named like any other call; the limit below is what bounds it
            allow: vec![(counter.clone(), INCREMENT), (pool.clone(), PULL), (token.clone(), "0x095ea7b3")],
            account: Some(account.clone()),
            tokens: json!([{"token": token, "maxPerOp": "100", "budget": "250", "payees": [pool]}]),
            ..base_cfg(&owner, &agent, &counter, until)
        },
    );
    chain.ok(&["permission", "rotate", "--agent", &cfg, "--old-id", "0x74657331"]);
    chain.send_from(FACILITATOR, Some(&token), mintCall { to: acct, amount: U256::from(1_000u64) }.abi_encode());
    let balance = |who: Address| U256::from_be_slice(&chain.call(&token, balanceOfCall { account: who }.abi_encode()));
    let allowance = || {
        let call = trading_abi::allowanceCall { owner: acct, spender: pool.parse().unwrap() };
        U256::from_be_slice(&chain.call(&token, call.abi_encode()))
    };
    let pull = |amount: u64| {
        let data = pull_abi::pullCall { token: token.parse().unwrap(), from: acct, to: sink, amount: U256::from(amount) }.abi_encode();
        format!("{pool}:0:0x{}", hex::encode(data))
    };
    let allow = |amount: u64| format!("{token}:{pool}:{amount}");

    // the allowance, the pull, the allowance back: one operation, and the counter with it
    let before = chain.counter();
    let out = chain.ok(&["op", "batch", "--agent", &cfg, "--allow", &allow(100), "--call", &pull(100), "--call", &format!("{counter}:0:{INCREMENT}")]);
    assert!(out.contains("4 call(s) in one operation") && out.contains("included: tx"), "{out}");
    assert_eq!(balance(sink), U256::from(100u64));
    assert_eq!(balance(acct), U256::from(900u64));
    assert!(allowance().is_zero(), "no allowance stands after the operation");
    assert_eq!(chain.counter(), before + U256::from(1));
    assert!(chain.ok(&["permission", "show", "--agent", &cfg]).contains("(spent 100)"));

    // the pool takes less than it was allowed: the rest of the allowance is gone all the same
    chain.ok(&["op", "batch", "--agent", &cfg, "--allow", &allow(100), "--call", &pull(60)]);
    assert_eq!(balance(sink), U256::from(160u64));
    assert!(allowance().is_zero());
    // charged is what was allowed, not what was taken
    assert!(chain.ok(&["permission", "show", "--agent", &cfg]).contains("(spent 200)"));

    // an allowance left standing: the approval and the pull as plain calls, with no withdrawal
    let approve = |amount: u64| {
        let data = pull_abi::approveCall { spender: pool.parse().unwrap(), amount: U256::from(amount) }.abi_encode();
        format!("{token}:0:0x{}", hex::encode(data))
    };
    chain.fails(&["op", "batch", "--agent", &cfg, "--call", &approve(10), "--call", &pull(10)]);
    // over the cap per operation; over what is left of the budget
    chain.fails(&["op", "batch", "--agent", &cfg, "--allow", &allow(101), "--call", &pull(1)]);
    chain.fails(&["op", "batch", "--agent", &cfg, "--allow", &allow(51), "--call", &pull(1)]);
    // one call outside the mandate refuses the whole operation: nothing of it happens
    let before = chain.counter();
    chain.fails(&["op", "batch", "--agent", &cfg, "--call", &format!("{counter}:0:{INCREMENT}"), "--call", &format!("{pool}:0:0xdeadbeef")]);
    assert_eq!(chain.counter(), before);
    // the pull without an allowance passes the mandate and fails at the token: nothing moves
    chain.fails(&["op", "batch", "--agent", &cfg, "--call", &pull(1)]);
    assert_eq!(balance(sink), U256::from(160u64));
    assert!(allowance().is_zero());
    // an entry that is not three parts is refused before anything is signed
    let why = chain.fails(&["op", "batch", "--agent", &cfg, "--call", &format!("{pool}:0x")]);
    assert!(why.contains("is not <target>:<wei>:<0x calldata>"), "{why}");
    let why = chain.fails(&["op", "batch", "--agent", &cfg]);
    assert!(why.contains("at least one call"), "{why}");
}

mod swap_abi {
    alloy::sol! {
        function setPrice(uint256 n, uint256 d) external;
    }
}

/// A mandate that swaps at a router, end to end (issue #80), on the policy
/// and the decoder built from this repository's sources and a stand-in for
/// Uniswap's SwapRouter02 with the router's three habits the decoder's rules
/// are about. The owner installs the mandate with the router's allowance;
/// `order swap` registers the swap and makes it in one operation, and what
/// is bought comes to the account; a swap outside the terms goes nowhere; a
/// swap the pool would not honour is found before anything is sent; revoking
/// ends the mandate.
#[test]
fn swaps_under_a_mandate() {
    let chain = chain_or_skip!("swap");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let policy = chain.addr("agentPolicy");
    let until = far_future(&chain);
    let fixture: Value = serde_json::from_str(
        &std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/trading-code.json")).unwrap(),
    )
    .unwrap();
    let deploy = |name: &str, args: Vec<u8>| {
        let mut code = hex::decode(fixture[name].as_str().unwrap().trim_start_matches("0x")).unwrap();
        code.extend(args);
        chain.send_from(FACILITATOR, None, code)["contractAddress"].as_str().unwrap().to_string()
    };
    let word = |a: &str| a.parse::<Address>().unwrap().abi_encode();

    // the policy of this source in the place of the deployed one
    let built = deploy("agentPolicyInitCode", policy_args(&chain));
    let code = chain.rpc("eth_getCode", json!([built, "latest"]));
    chain.rpc("anvil_setCode", json!([policy, code]));

    let (usd, weth) = (deploy("mockTokenInitCode", vec![]), deploy("mockTokenInitCode", vec![]));
    let router = deploy("swapRouterStandInInitCode", vec![]);
    let decoder = deploy("swapRouter02DecoderInitCode", word(&router));
    let decoder_code = chain.rpc("eth_getCode", json!([decoder, "latest"]));
    let decoder_hash = alloy::primitives::keccak256(hex::decode(decoder_code.as_str().unwrap().trim_start_matches("0x")).unwrap());

    let account = chain.deploy(&chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until)));
    const PERIOD: u64 = 30 * 86_400;
    // what the agent does below starts a second into a budget period, never near its end (#499)
    chain.to_period_start(PERIOD);
    // the trading mandate: 200 a time, 300 a period, never under 0.0002 WETH for a USD
    let mandate = |name: &str, change: &dyn Fn(&mut Value)| {
        let path = chain.config(
            name,
            &Cfg {
                permission: "0x73776170",
                allow: vec![(counter.clone(), INCREMENT), (policy.clone(), ORDER_REGISTER)],
                account: Some(account.clone()),
                tokens: json!([{"token": usd, "maxPerOp": "200000000", "budget": "300000000", "payees": "none"}]),
                ..base_cfg(&owner, &agent, &counter, until)
            },
        );
        let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        v["policy"]["period"] = json!(PERIOD);
        v["policy"]["venues"] = json!([{
            "kind": "uniswap", "decoder": decoder, "codeHash": decoder_hash.to_string(),
            "pairs": [{"sellToken": usd, "buyToken": weth, "minBuy": "200000000000000", "perSell": "1000000"}],
        }]);
        change(&mut v);
        std::fs::write(&path, v.to_string()).unwrap();
        path
    };
    let cfg = mandate("swap.json", &|_| {});

    // the terms are put to the decoder itself before a mandate is made of them
    let codeless = mandate("codeless.json", &|v| v["policy"]["venues"][0]["pairs"][0]["buyToken"] = json!("0x00000000000000000000000000000000000c0de5"));
    let why = chain.fails(&["permission", "show", "--agent", &codeless]);
    assert!(why.contains("refuses this config's terms") && why.contains("without code"), "{why}");
    // a swap is made at once: a lifetime for it is refused
    let with_life = mandate("life.json", &|v| v["policy"]["venues"][0]["maxLife"] = json!(600));
    let why = chain.fails(&["permission", "show", "--agent", &with_life]);
    assert!(why.contains("a swap is made at once and has neither"), "{why}");

    let acct: Address = account.parse().unwrap();
    let balance = |token: &str, who: Address| U256::from_be_slice(&chain.call(token, balanceOfCall { account: who }.abi_encode()));
    let allowance = || {
        let call = trading_abi::allowanceCall { owner: acct, spender: router.parse().unwrap() };
        U256::from_be_slice(&chain.call(&usd, call.abi_encode()))
    };
    // the account holds what it sells; the stand-in router holds what it pays with
    chain.send_from(FACILITATOR, Some(&usd), mintCall { to: acct, amount: U256::from(10_000_000_000u64) }.abi_encode());
    chain.send_from(FACILITATOR, Some(&weth), mintCall { to: router.parse().unwrap(), amount: U256::from(10u64).pow(U256::from(18)) }.abi_encode());

    let swap = |amount: &str, least: &str| -> Vec<String> {
        ["order", "swap", "--agent", &cfg, "--sell", &usd, "--buy", &weth, "--sell-amount", amount, "--buy-amount", least, "--fee", "500"]
            .iter()
            .map(|s| s.to_string())
            .collect()
    };
    let run = |args: &[String]| chain.cli(&args.iter().map(String::as_str).collect::<Vec<_>>());
    let swapped = |args: &[String]| -> Value {
        let out = run(args);
        let (stdout, stderr) = (String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert!(out.status.success(), "order swap failed:\n{stderr}\n{stdout}");
        serde_json::from_str(stdout.lines().find(|l| l.starts_with('{')).unwrap_or_else(|| panic!("no swap in: {stdout}"))).unwrap()
    };
    let refused = |args: &[String]| -> String {
        let out = run(args);
        assert!(!out.status.success(), "the swap was expected to be refused");
        format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr))
    };
    let spent = |n: u64| chain.ok(&["permission", "show", "--agent", &cfg]).contains(&format!("(spent {n})"));

    // before the owner installs the mandate there is no allowance, and the CLI says so
    assert!(allowance().is_zero());
    let early = refused(&swap("150000000", "30000000000000000"));
    assert!(early.contains("the owner gives the allowance with the mandate"), "{early}");

    // the owner's one operation: the old permission out, the trading one in, the router's allowance given
    chain.ok(&["permission", "rotate", "--agent", &cfg, "--old-id", "0x74657331"]);
    assert_eq!(allowance(), U256::from(300_000_000u64));
    let shown = chain.ok(&["permission", "show", "--agent", &cfg]);
    assert!(shown.contains("ok period") && shown.contains("ok venue") && !shown.contains("DIFF"), "{shown}");

    // a swap within the terms, at the owner's lowest price: one operation, and the
    // pool's price is what is paid (0.0003 WETH for a USD at the stand-in)
    let s = swapped(&swap("150000000", "30000000000000000"));
    assert_eq!(s["sold"], "150000000");
    assert_eq!(s["bought"], "45000000000000000");
    assert_eq!(s["leastBought"], "30000000000000000");
    assert_eq!(s["router"].as_str().unwrap().to_lowercase(), router.to_lowercase());
    assert_eq!(balance(&usd, acct), U256::from(10_000_000_000u64 - 150_000_000));
    assert_eq!(balance(&weth, acct), U256::from(45_000_000_000_000_000u64));
    // charged, and out of the owner's allowance
    assert!(spent(150_000_000));
    assert_eq!(allowance(), U256::from(150_000_000u64));

    // this venue takes swaps, not orders
    let why = chain.fails(&["order", "sell", "--agent", &cfg, "--sell", &usd, "--buy", &weth, "--sell-amount", "1000000", "--buy-amount", "200000000000000"]);
    assert!(why.contains("takes swaps, not orders"), "{why}");
    // the router is no target of the agent's by itself: its call without the registration is refused
    chain.fails(&["op", "batch", "--agent", &cfg, "--call", &format!("{router}:0:0x04e45aaf")]);

    // outside the terms: under the lowest price and a pair the other way (stopped
    // before any operation), over the cap for one operation (refused by the policy)
    let cheap = refused(&swap("150000000", "29999999999999999"));
    assert!(cheap.contains("below the mandate's lowest price"), "{cheap}");
    let back = chain.fails(&["order", "swap", "--agent", &cfg, "--sell", &weth, "--buy", &usd, "--sell-amount", "1000", "--buy-amount", "1"]);
    assert!(back.contains("is not a pair of this mandate"), "{back}");
    refused(&swap("200000001", "40000000200000000"));
    assert!(spent(150_000_000));
    assert_eq!(balance(&weth, acct), U256::from(45_000_000_000_000_000u64));

    // the pool pays less than the swap asks for: the CLI runs the operation's calls
    // before it sends anything, the router's own check fails there, and nothing is
    // sent or charged
    chain.send_from(FACILITATOR, Some(&router), swap_abi::setPriceCall { n: U256::from(250_000_000u64), d: U256::from(1u8) }.abi_encode());
    let short = refused(&swap("50000000", "15000000000000000"));
    assert!(short.contains("Too little received"), "{short}");
    assert_eq!(balance(&usd, acct), U256::from(10_000_000_000u64 - 150_000_000));
    assert_eq!(balance(&weth, acct), U256::from(45_000_000_000_000_000u64));
    assert_eq!(allowance(), U256::from(150_000_000u64));
    assert!(spent(150_000_000), "{short}");

    // the rest of the period's budget, at the pool's new price, and not a unit more
    let s = swapped(&swap("150000000", "30000000000000000"));
    assert_eq!(s["bought"], "37500000000000000");
    assert!(spent(300_000_000));
    refused(&swap("1000000", "200000000000000"));

    // revoking leaves no allowance to the router (the budget's worth was given, and all of it was swapped)
    assert!(allowance().is_zero());
    assert_eq!(balance(&weth, acct), U256::from(82_500_000_000_000_000u64));
    chain.ok(&["permission", "revoke", "--agent", &cfg, "--id", "0x73776170"]);
    assert!(allowance().is_zero());
    chain.fails(&["demo", "--agent", &cfg]);
}

mod pool_abi {
    alloy::sol! {
        function supply(address asset, uint256 amount, address onBehalfOf, uint16 referralCode) external;
        function withdraw(address asset, uint256 amount, address to) external returns (uint256);
        function borrow(address asset, uint256 amount) external;
        function credit(address asset, address who) external view returns (uint256);
    }
}

/// A mandate with a venue of rules, end to end (issue #80), on the policy
/// and the decoder built from this repository's sources and a stand-in for a
/// lending pool whose two functions name a beneficiary, as Aave's do. The
/// owner installs the mandate with the pool's allowance; `order call`
/// registers a call and makes it in one operation; a supply for the account
/// is made and charged, and its retry with the same `--nonce` is refused, a
/// withdrawal to it is not charged; the same for
/// somebody else, a function the owner did not list and an amount past the
/// limits go nowhere; revoking takes the allowance back, and with a config
/// that no longer names the venue a removal finds it in the transaction
/// that installed the mandate (#579).
#[test]
fn calls_with_rules_under_a_mandate() {
    let chain = chain_or_skip!("rules");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let policy = chain.addr("agentPolicy");
    let until = far_future(&chain);
    let fixture: Value = serde_json::from_str(
        &std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/trading-code.json")).unwrap(),
    )
    .unwrap();
    let deploy = |name: &str, args: Vec<u8>| {
        let mut code = hex::decode(fixture[name].as_str().unwrap().trim_start_matches("0x")).unwrap();
        code.extend(args);
        chain.send_from(FACILITATOR, None, code)["contractAddress"].as_str().unwrap().to_string()
    };
    let word = |a: &str| a.parse::<Address>().unwrap().abi_encode();

    // the policy of this source in the place of the deployed one
    let built = deploy("agentPolicyInitCode", policy_args(&chain));
    let code = chain.rpc("eth_getCode", json!([built, "latest"]));
    chain.rpc("anvil_setCode", json!([policy, code]));

    let usd = deploy("mockTokenInitCode", vec![]);
    let pool = deploy("poolStandInInitCode", vec![]);
    // one decoder for the one contract: the pool is the venue and the spender
    let decoder = deploy("callRulesDecoderInitCode", [word(&pool), word(&pool)].concat());
    let decoder_code = chain.rpc("eth_getCode", json!([decoder, "latest"]));
    let decoder_hash = alloy::primitives::keccak256(hex::decode(decoder_code.as_str().unwrap().trim_start_matches("0x")).unwrap());

    let account = chain.deploy(&chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until)));
    const PERIOD: u64 = 30 * 86_400;
    // what the agent does below starts a second into a budget period, never near its end (#499)
    chain.to_period_start(PERIOD);
    // the mandate: 200 a time, 300 a period; a supply of the token for the account, charged,
    // and a withdrawal of it to the account
    let mandate = |name: &str, change: &dyn Fn(&mut Value)| {
        let path = chain.config(
            name,
            &Cfg {
                permission: "0x72756c65",
                allow: vec![(counter.clone(), INCREMENT), (policy.clone(), ORDER_REGISTER)],
                account: Some(account.clone()),
                tokens: json!([{"token": usd, "maxPerOp": "200000000", "budget": "300000000", "payees": "none"}]),
                ..base_cfg(&owner, &agent, &counter, until)
            },
        );
        let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        v["policy"]["period"] = json!(PERIOD);
        v["policy"]["venues"] = json!([{
            "kind": "rules", "decoder": decoder, "codeHash": decoder_hash.to_string(),
            "functions": [
                {"selector": "0x617ba037", "words": [{"is": usd}, {"charged": usd}, "account", {"is": "0"}]},
                {"selector": "0x69328dec", "words": [{"is": usd}, "any", "account"]},
            ],
        }]);
        change(&mut v);
        std::fs::write(&path, v.to_string()).unwrap();
        path
    };
    let cfg = mandate("rules.json", &|_| {});

    // the terms are put to the decoder itself before a mandate is made of them:
    // a function listed twice is no list of rules
    let twice = mandate("twice.json", &|v| {
        let f = v["policy"]["venues"][0]["functions"][0].clone();
        v["policy"]["venues"][0]["functions"].as_array_mut().unwrap().push(f);
    });
    let why = chain.fails(&["permission", "show", "--agent", &twice]);
    assert!(why.contains("refuses this config's terms") && why.contains("a function twice"), "{why}");
    // a venue of rules has no pairs
    let with_pairs = mandate("pairs.json", &|v| {
        v["policy"]["venues"][0]["pairs"] = json!([{"sellToken": usd, "buyToken": counter, "minBuy": "1", "perSell": "1"}]);
    });
    let why = chain.fails(&["permission", "show", "--agent", &with_pairs]);
    assert!(why.contains("it has `functions` and none of those"), "{why}");
    // such a decoder is one per contract: the deployments file names none, so its code hash is stated
    let unpinned = mandate("unpinned.json", &|v| {
        v["policy"]["venues"][0].as_object_mut().unwrap().remove("codeHash");
    });
    let why = chain.fails(&["permission", "show", "--agent", &unpinned]);
    assert!(why.contains("state its `codeHash`"), "{why}");

    let acct: Address = account.parse().unwrap();
    let (usd_a, pool_a): (Address, Address) = (usd.parse().unwrap(), pool.parse().unwrap());
    let balance = |who: Address| U256::from_be_slice(&chain.call(&usd, balanceOfCall { account: who }.abi_encode()));
    let credit = |who: Address| U256::from_be_slice(&chain.call(&pool, pool_abi::creditCall { asset: usd_a, who }.abi_encode()));
    let allowance = || U256::from_be_slice(&chain.call(&usd, trading_abi::allowanceCall { owner: acct, spender: pool_a }.abi_encode()));
    chain.send_from(FACILITATOR, Some(&usd), mintCall { to: acct, amount: U256::from(10_000_000_000u64) }.abi_encode());

    let other: Address = "0x00000000000000000000000000000000000051c0".parse().unwrap();
    let supply = |amount: u64, to: Address| {
        Bytes::from(pool_abi::supplyCall { asset: usd_a, amount: U256::from(amount), onBehalfOf: to, referralCode: 0 }.abi_encode()).to_string()
    };
    let withdraw = |amount: u64, to: Address| Bytes::from(pool_abi::withdrawCall { asset: usd_a, amount: U256::from(amount), to }.abi_encode()).to_string();
    let call = |data: &str| -> Vec<String> { ["order", "call", "--agent", &cfg, "--data", data].iter().map(|s| s.to_string()).collect() };
    let run = |args: &[String]| chain.cli(&args.iter().map(String::as_str).collect::<Vec<_>>());
    let called = |args: &[String]| -> Value {
        let out = run(args);
        let (stdout, stderr) = (String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert!(out.status.success(), "order call failed:\n{stderr}\n{stdout}");
        serde_json::from_str(stdout.lines().find(|l| l.starts_with('{')).unwrap_or_else(|| panic!("no call in: {stdout}"))).unwrap()
    };
    let refused = |args: &[String]| -> String {
        let out = run(args);
        assert!(!out.status.success(), "the call was expected to be refused");
        format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr))
    };
    let spent = |n: u64| chain.ok(&["permission", "show", "--agent", &cfg]).contains(&format!("(spent {n})"));

    // before the owner installs the mandate there is no allowance, and the CLI says so
    assert!(allowance().is_zero());
    let early = refused(&call(&supply(150_000_000, acct)));
    assert!(early.contains("the owner gives the allowance with the mandate"), "{early}");

    // the owner's one operation: the old permission out, this one in, the pool's allowance given
    chain.ok(&["permission", "rotate", "--agent", &cfg, "--old-id", "0x74657331"]);
    assert_eq!(allowance(), U256::from(300_000_000u64));
    let shown = chain.ok(&["permission", "show", "--agent", &cfg]);
    assert!(shown.contains("ok period") && shown.contains("ok venue") && !shown.contains("DIFF"), "{shown}");

    // a supply for the account: one operation, credited to the account, charged
    let c = called(&call(&supply(150_000_000, acct)));
    assert_eq!(c["charged"], "150000000");
    assert_eq!(c["chargedToken"].as_str().unwrap().to_lowercase(), usd.to_lowercase());
    assert_eq!(c["venue"].as_str().unwrap().to_lowercase(), pool.to_lowercase());
    assert_eq!(credit(acct), U256::from(150_000_000u64));
    assert_eq!(balance(acct), U256::from(10_000_000_000u64 - 150_000_000));
    assert!(spent(150_000_000));
    assert_eq!(allowance(), U256::from(150_000_000u64));

    // a retry with the first attempt's nonce, as after a timeout, is that operation again:
    // refused once it was included, so nothing is supplied or charged twice
    let first = c["nonce"].as_str().unwrap().to_string();
    assert!(c["userOpHash"].as_str().is_some_and(|h| h.len() == 66), "{c}");
    let mut again = call(&supply(150_000_000, acct));
    again.extend(["--nonce".to_string(), first]);
    let why = refused(&again);
    assert!(why.contains("already used"), "{why}");
    assert_eq!(credit(acct), U256::from(150_000_000u64));
    assert!(spent(150_000_000));
    assert_eq!(allowance(), U256::from(150_000_000u64));

    // a withdrawal to the account: made, and charged nothing
    let c = called(&call(&withdraw(50_000_000, acct)));
    assert_eq!(c["charged"], "0");
    assert_eq!(credit(acct), U256::from(100_000_000u64));
    assert_eq!(balance(acct), U256::from(10_000_000_000u64 - 100_000_000));
    assert!(spent(150_000_000));

    // for somebody else, each of the two: the rules refuse, before any operation
    let why = refused(&call(&supply(1_000_000, other)));
    assert!(why.contains("refuse this call"), "{why}");
    let why = refused(&call(&withdraw(1_000_000, other)));
    assert!(why.contains("refuse this call"), "{why}");
    // a function the owner did not list; a supply with a referral code; a word more
    let borrow = Bytes::from(pool_abi::borrowCall { asset: usd_a, amount: U256::from(1u8) }.abi_encode()).to_string();
    assert!(refused(&call(&borrow)).contains("refuse this call"));
    let referred = Bytes::from(pool_abi::supplyCall { asset: usd_a, amount: U256::from(1u8), onBehalfOf: acct, referralCode: 7 }.abi_encode()).to_string();
    assert!(refused(&call(&referred)).contains("refuse this call"));
    assert!(refused(&call(&format!("{}{}", supply(1, acct), "00".repeat(32)))).contains("refuse this call"));
    // this venue takes calls, not orders and not swaps
    let why = chain.fails(&["order", "sell", "--agent", &cfg, "--sell", &usd, "--buy", &counter, "--sell-amount", "1", "--buy-amount", "1"]);
    assert!(why.contains("takes calls, not orders"), "{why}");
    let why = chain.fails(&["order", "swap", "--agent", &cfg, "--sell", &usd, "--buy", &counter, "--sell-amount", "1", "--buy-amount", "1"]);
    assert!(why.contains("takes calls, not swaps"), "{why}");
    // the pool is no target of the agent's by itself: its call without the registration is refused
    chain.fails(&["op", "batch", "--agent", &cfg, "--call", &format!("{pool}:0:{}", supply(1_000_000, acct))]);

    // past the limits: over the cap for one operation, then the rest of the budget and not a unit more
    refused(&call(&supply(200_000_001, acct)));
    assert!(spent(150_000_000));
    called(&call(&supply(150_000_000, acct)));
    assert!(spent(300_000_000));
    refused(&call(&supply(1, acct)));
    // a withdrawal still passes: it is charged nothing
    called(&call(&withdraw(250_000_000, acct)));
    assert!(credit(acct).is_zero());
    assert!(credit(other).is_zero() && balance(other).is_zero());

    // a bundler that takes the operation and never says whether it was included: the CLI does
    // not say the call was not made, but that it may still be included, with the operation's
    // hash and nonce and the `--nonce` a retry passes; that retry is refused, the call made once
    let silent = fake_bundler_with(chain.url.clone(), chain.addr("entryPoint"), FakeBundler::SilentReceipt);
    let mut args = call(&withdraw(0, acct));
    args.extend(["--bundler".to_string(), silent]);
    let mut cmd = chain.command(&args.iter().map(String::as_str).collect::<Vec<_>>());
    cmd.env("RPC_TIMEOUT_SECS", "2");
    let out = output_within(cmd, Duration::from_secs(90));
    let said = String::from_utf8_lossy(&out.stderr).to_string();
    assert!(!out.status.success(), "{said}");
    let line = |name: &str| said.lines().find_map(|l| l.strip_prefix(name)).map(|v| v.trim().to_string()).unwrap_or_else(|| panic!("no {name} in {said}"));
    let (hash, nonce) = (line("userOpHash:"), line("nonce:"));
    let error = &said[said.find("Error: ").unwrap_or_else(|| panic!("{said}"))..];
    assert!(error.contains(&format!("operation {hash} (EntryPoint nonce {nonce}) went out and was not seen included: it may still be included")), "{said}");
    assert!(error.contains(&format!("A retry passes `--nonce {nonce}`")) && error.contains("permission review"), "{said}");
    assert!(!error.contains("was not made"), "{said}");
    let mut again = call(&withdraw(0, acct));
    again.extend(["--nonce".to_string(), nonce]);
    assert!(refused(&again).contains("already used"));
    assert!(spent(300_000_000));

    // a bundler whose answer to the operation never comes: a dropped connection, a gateway's 502
    // in its place, a drop on the second send after a fee floor. It may have taken the operation,
    // here it did: the same words, for the operation sent last, and never "not made"
    let through = |mode: FakeBundler, nonce: Option<&str>| {
        let mut args = call(&withdraw(0, acct));
        args.extend(["--bundler".to_string(), fake_bundler_with(chain.url.clone(), chain.addr("entryPoint"), mode)]);
        args.extend(nonce.iter().flat_map(|n| ["--nonce".to_string(), n.to_string()]));
        let out = run(&args);
        let said = String::from_utf8_lossy(&out.stderr).to_string();
        assert!(!out.status.success(), "{said}");
        let last = |name: &str| said.lines().filter_map(|l| l.strip_prefix(name)).last().map(|v| v.trim().to_string()).unwrap_or_else(|| panic!("no {name} in {said}"));
        (last("userOpHash:"), last("nonce:"), said)
    };
    for mode in [FakeBundler::TakesAndDrops, FakeBundler::TakesAnd502, FakeBundler::FeeFloorAndDrops] {
        let (hash, nonce, said) = through(mode, None);
        assert_eq!(said.contains("repricing and signing once more"), mode == FakeBundler::FeeFloorAndDrops, "{said}");
        let error = &said[said.find("Error: ").unwrap_or_else(|| panic!("{said}"))..];
        assert!(error.contains(&format!("operation {hash} (EntryPoint nonce {nonce}) went out and was not seen included: it may still be included")), "{said}");
        assert!(error.contains(&format!("A retry passes `--nonce {nonce}`")) && !error.contains("was not made"), "{said}");
        let mut again = call(&withdraw(0, acct));
        again.extend(["--nonce".to_string(), nonce]);
        assert!(refused(&again).contains("already used"), "the bundler had taken it");
    }
    // the bundler's own answer refuses it, and the chain, asked, holds no such operation: not
    // made, and the nonce is free. The bundler has the signed operation all the same, so the
    // refusal names the nonce a retry passes (AK8-06)
    let (hash, nonce, said) = through(FakeBundler::Refuses, None);
    assert!(said.contains("the call was not made") && said.contains("the operation is refused") && !said.contains("may still be included"), "{said}");
    assert!(said.contains(&format!("the bundler refused operation {hash}, and the chain holds no such operation up to block ")), "{said}");
    assert!(said.contains(&format!("A retry passes `--nonce {nonce}`")), "{said}");
    let mut again = call(&withdraw(0, acct));
    again.extend(["--nonce".to_string(), nonce]);
    called(&again);
    // a bundler that delivers the operation and answers that it refused it: its word is held
    // against the chain, which has the operation. The call is reported made, as it was, and
    // nothing invites a second one; the nonce it ran under is used
    let mut args = call(&withdraw(0, acct));
    args.extend(["--bundler".to_string(), fake_bundler_with(chain.url.clone(), chain.addr("entryPoint"), FakeBundler::IncludesAndRefuses)]);
    let out = run(&args);
    let said = String::from_utf8_lossy(&out.stderr).to_string();
    assert!(out.status.success(), "{said}");
    assert!(said.contains("delivery:       the bundler refused the operation, and the chain holds it: tx 0x"), "{said}");
    assert!(!said.contains("was not made") && !said.contains("the operation is refused"), "{said}");
    let nonce = said.lines().filter_map(|l| l.strip_prefix("nonce:")).last().map(|v| v.trim().to_string()).unwrap_or_else(|| panic!("{said}"));
    let mut again = call(&withdraw(0, acct));
    again.extend(["--nonce".to_string(), nonce]);
    assert!(refused(&again).contains("already used"), "it ran once");

    // revoking takes the pool's allowance back with the mandate
    assert!(allowance().is_zero());
    chain.ok(&["permission", "revoke", "--agent", &cfg, "--id", "0x72756c65"]);
    assert!(allowance().is_zero());
    chain.fails(&["demo", "--agent", &cfg]);

    // #579: a decoder of rules is the owner's own, one a contract, and no deployments file names
    // this one. The mandate's venues are in the transaction that installed it, and a removal reads
    // them there. Installed again, the pool's allowance with it; then removed with a config that
    // names the token and no venue, and no old config
    let again = mandate("again.json", &|v| v["permissionId"] = json!("0x72756c66"));
    chain.ok(&["permission", "add", "--agent", &again]);
    assert!(!allowance().is_zero());
    let bare = |name: &str, id: &str| {
        mandate(name, &|v| {
            v["permissionId"] = json!(id);
            v["policy"].as_object_mut().unwrap().remove("venues");
        })
    };
    // a rotation is refused and the allowance stands: the tokens sold there are in the old config
    let why = chain.fails(&["permission", "rotate", "--agent", &bare("next.json", "0x72756c67"), "--old-id", "0x72756c66"]);
    assert!(why.to_lowercase().contains(&format!("the venue of decoder {}", decoder.to_lowercase())) && why.contains("--old-config"), "{why}");
    assert!(!allowance().is_zero());
    // where the node does not serve that transaction, the removal is refused for the venues too;
    // on the owner's word it goes by the decoders the files name, and says what that leaves
    let gone = bare("bare.json", "0x72756c66");
    let revoke = ["permission", "revoke", "--agent", &gone, "--id", "0x72756c66"];
    let forgets = node_with(&chain, |request| (request["method"] == "eth_getTransactionByHash").then(|| json!({"result": null})));
    let through = |args: &[&str]| {
        let out = chain.output_through(&forgets, args);
        (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
    };
    let (ok, said) = through(&revoke);
    assert!(!ok && said.contains("the venues and the paymasters of permission 0x72756c66") && said.contains("Nothing is sent"), "{said}");
    let (ok, said) = through(&[&revoke[..], &["--leave-unread-allowances", "--dry-run"]].concat());
    assert!(ok && said.contains("An allowance to another venue's spender or to another paymaster is left standing"), "{said}");
    assert!(!said.contains("under terms no config at hand holds"), "the files name no such decoder: {said}");
    assert!(!allowance().is_zero());
    // a revocation that reads it goes on: the venue is found, the allowance to its spender
    // zeroed for the token the config names, and the owner told what was looked at
    let out = chain.ok(&revoke);
    assert!(out.contains("under terms no config at hand holds") && out.to_lowercase().contains(&decoder.to_lowercase()), "{out}");
    assert!(allowance().is_zero(), "{}", allowance());
}

/// A function at a venue of rules that pulls a token its rules do not
/// charge, as a liquidity position's second token is (#242). The venue has
/// no standing allowance of that token, so the call alone goes nowhere.
/// `order call --allow` opens the allowance before the registration and
/// takes it back after the call: the pool is paid, nothing is left
/// standing, and the mandate charges the amount under the token's own
/// limit. Over that token's cap, past its budget, or for a token the
/// mandate does not let the agent approve, nothing is sent.
#[test]
fn a_call_with_rules_brings_the_allowance_of_a_token_it_does_not_charge() {
    let chain = chain_or_skip!("rules-allow");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let policy = chain.addr("agentPolicy");
    let until = far_future(&chain);
    let fixture: Value = serde_json::from_str(
        &std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/trading-code.json")).unwrap(),
    )
    .unwrap();
    let deploy = |name: &str, args: Vec<u8>| {
        let mut code = hex::decode(fixture[name].as_str().unwrap().trim_start_matches("0x")).unwrap();
        code.extend(args);
        chain.send_from(FACILITATOR, None, code)["contractAddress"].as_str().unwrap().to_string()
    };
    let word = |a: &str| a.parse::<Address>().unwrap().abi_encode();

    // the policy of this source in the place of the deployed one
    let built = deploy("agentPolicyInitCode", policy_args(&chain));
    let code = chain.rpc("eth_getCode", json!([built, "latest"]));
    chain.rpc("anvil_setCode", json!([policy, code]));

    // the token the pool pulls, a token the mandate knows nothing of, and the pool
    let second = deploy("mockTokenInitCode", vec![]);
    let stranger = deploy("mockTokenInitCode", vec![]);
    let pool = deploy("poolStandInInitCode", vec![]);
    let decoder = deploy("callRulesDecoderInitCode", [word(&pool), word(&pool)].concat());
    let decoder_code = chain.rpc("eth_getCode", json!([decoder, "latest"]));
    let decoder_hash = alloy::primitives::keccak256(hex::decode(decoder_code.as_str().unwrap().trim_start_matches("0x")).unwrap());

    let account = chain.deploy(&chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until)));
    // what the agent does below starts a second into a budget period, never near its end (#499)
    chain.to_period_start(30 * 86_400);
    // the mandate: the token limited to 200 a time and 300 a period, and the agent may approve it;
    // a supply of that token for the account, of at most 200, which the rules do not charge
    let path = chain.config(
        "rules-allow.json",
        &Cfg {
            permission: "0x72756c32",
            allow: vec![(counter.clone(), INCREMENT), (policy.clone(), ORDER_REGISTER), (second.clone(), "0x095ea7b3")],
            account: Some(account.clone()),
            tokens: json!([{"token": second, "maxPerOp": "200000000", "budget": "300000000", "payees": "none"}]),
            ..base_cfg(&owner, &agent, &counter, until)
        },
    );
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    v["policy"]["period"] = json!(30 * 86_400);
    v["policy"]["venues"] = json!([{
        "kind": "rules", "decoder": decoder, "codeHash": decoder_hash.to_string(),
        "functions": [{"selector": "0x617ba037", "words": [{"is": second}, {"atMost": "200000000"}, "account", {"is": "0"}]}],
    }]);
    std::fs::write(&path, v.to_string()).unwrap();
    let cfg = path;

    let acct: Address = account.parse().unwrap();
    let (second_a, pool_a): (Address, Address) = (second.parse().unwrap(), pool.parse().unwrap());
    let credit = || U256::from_be_slice(&chain.call(&pool, pool_abi::creditCall { asset: second_a, who: acct }.abi_encode()));
    let allowance = || U256::from_be_slice(&chain.call(&second, trading_abi::allowanceCall { owner: acct, spender: pool_a }.abi_encode()));
    chain.send_from(FACILITATOR, Some(&second), mintCall { to: acct, amount: U256::from(10_000_000_000u64) }.abi_encode());
    chain.send_from(FACILITATOR, Some(&stranger), mintCall { to: acct, amount: U256::from(10_000_000_000u64) }.abi_encode());

    let supply = |amount: u64| {
        Bytes::from(pool_abi::supplyCall { asset: second_a, amount: U256::from(amount), onBehalfOf: acct, referralCode: 0 }.abi_encode()).to_string()
    };
    let call = |data: &str, allow: &[String]| -> Vec<String> {
        let mut args: Vec<String> = ["order", "call", "--agent", &cfg, "--data", data].iter().map(|s| s.to_string()).collect();
        for a in allow {
            args.extend(["--allow".to_string(), a.clone()]);
        }
        args
    };
    let run = |args: &[String]| chain.cli(&args.iter().map(String::as_str).collect::<Vec<_>>());
    let called = |args: &[String]| {
        let out = run(args);
        let (stdout, stderr) = (String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert!(out.status.success(), "order call failed:\n{stderr}\n{stdout}");
        stderr.to_string()
    };
    let refused = |args: &[String]| {
        let out = run(args);
        assert!(!out.status.success(), "the call was expected to be refused");
    };
    let spent = |n: u64| chain.ok(&["permission", "show", "--agent", &cfg]).contains(&format!("(spent {n})"));

    // the owner's one operation: this mandate in. No word of the rules is charged, so the pool gets no allowance
    chain.ok(&["permission", "rotate", "--agent", &cfg, "--old-id", "0x74657331"]);
    assert!(allowance().is_zero());

    // the call alone: the pool cannot pull the token, the operation is not sent
    refused(&call(&supply(100_000_000), &[]));
    assert!(credit().is_zero() && spent(0));

    // with the allowance for the length of the operation: the pool is paid, the amount is
    // charged under the token's limit, and no allowance is left
    let said = called(&call(&supply(100_000_000), &[format!("{second}:{pool}:100000000")]));
    assert!(said.contains("allowances:     1 opened before the call and taken back after it"), "{said}");
    assert_eq!(credit(), U256::from(100_000_000u64));
    assert!(allowance().is_zero());
    assert!(spent(100_000_000));

    // over the token's cap for one operation; then a token the mandate does not limit
    refused(&call(&supply(100_000_000), &[format!("{second}:{pool}:200000001")]));
    refused(&call(&supply(100_000_000), &[format!("{second}:{pool}:100000000"), format!("{stranger}:{pool}:1")]));
    assert_eq!(credit(), U256::from(100_000_000u64));
    assert!(allowance().is_zero() && spent(100_000_000));

    // the rest of the budget and not a unit more: the approval is what is charged
    called(&call(&supply(200_000_000), &[format!("{second}:{pool}:200000000")]));
    assert!(spent(300_000_000));
    refused(&call(&supply(1), &[format!("{second}:{pool}:1")]));
    assert_eq!(credit(), U256::from(300_000_000u64));
    assert!(allowance().is_zero());
}

/// What the phone reads from a venue's config and what the decoder on chain
/// enforces from the same bytes are held together (the auditor's point on
/// issue #80): for configs from a seed, well-formed and damaged, every one
/// the phone accepts is one the decoder accepts, and the terms the phone
/// would show are the terms the decoder judges by: an order at a pair's
/// lowest price passes with the token, the amount and the lifetime the phone
/// read, one unit under it does not, and a pair the phone did not read is
/// not traded. The phone may refuse more than the decoder; it never reads
/// other terms.
#[test]
fn the_phone_reads_a_venue_config_as_the_decoder_does() {
    use owner_core::kernel as k;
    use owner_core::review::cow_terms;
    let chain = chain_or_skip!("venue-config");
    let fixture: Value = serde_json::from_str(
        &std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/trading-code.json")).unwrap(),
    )
    .unwrap();
    let deploy = |name: &str, args: Vec<u8>| {
        let mut code = hex::decode(fixture[name].as_str().unwrap().trim_start_matches("0x")).unwrap();
        code.extend(args);
        chain.send_from(FACILITATOR, None, code)["contractAddress"].as_str().unwrap().to_string()
    };
    let settlement = deploy("settlementInitCode", vec![]);
    let decoder = deploy("cowSwapDecoderInitCode", settlement.parse::<Address>().unwrap().abi_encode());
    // a call that may revert: the returned bytes, or nothing
    let ask = |signature: &str, args: Vec<u8>| -> Option<Vec<u8>> {
        let mut data = alloy::primitives::keccak256(signature)[..4].to_vec();
        data.extend(args);
        let body = json!({"jsonrpc": "2.0", "id": 1, "method": "eth_call", "params": [{"to": decoder, "data": Bytes::from(data).to_string()}, "latest"]});
        let v: Value = serde_json::from_str(&http_post(&chain.url, &body.to_string())).unwrap();
        v.get("result").and_then(|r| r.as_str()).map(|r| hex::decode(r.trim_start_matches("0x")).unwrap())
    };
    let account: Address = "0x00000000000000000000000000000000000Acc01".to_lowercase().parse().unwrap();

    let mut rng: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut next = move |n: u64| {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        rng % n
    };
    let tokens: Vec<Address> = (1u8..=5).map(|i| Address::repeat_byte(i)).collect();
    let (mut both, mut chain_only, mut neither) = (0, 0, 0);
    for _ in 0..400 {
        // a config: mostly within the rules, with a share of what the rules refuse
        let count = if next(12) == 0 { 0 } else { 1 + next(3) };
        let pairs: Vec<(Address, Address, U256, U256)> = (0..count)
            .map(|i| {
                // mostly distinct pairs: token i sold for another one
                let sell = if next(25) == 0 { Address::ZERO } else { tokens[i as usize] };
                let buy = if next(25) == 0 { sell } else { tokens[(i + 1 + next(2)) as usize] };
                let amount = |n: u64| if n % 30 == 0 { U256::ZERO } else { U256::from(1 + n % 1_000_000) };
                (sell, buy, amount(next(u64::MAX)), amount(next(u64::MAX)))
            })
            .collect();
        let life = if next(15) == 0 { 0 } else { 1 + next(86_400) as u32 };
        let app_data = if next(3) == 0 { B256::ZERO } else { B256::repeat_byte(next(256) as u8) };
        let mut config = k::cow_config(app_data, life, &pairs).to_vec();
        // and damaged bytes: one changed, the end cut, a word added
        match next(8) {
            0 => {
                let at = next(config.len() as u64) as usize;
                config[at] ^= 1 << next(8);
            }
            1 => config.truncate(config.len() - 1 - next(40) as usize % config.len()),
            2 => config.extend([0u8; 32]),
            _ => {}
        }

        let phone = cow_terms(&config);
        let on_chain = ask("checkConfig(bytes)", (Bytes::from(config.clone()),).abi_encode_params()).is_some();
        let Ok(terms) = phone else {
            if on_chain { chain_only += 1 } else { neither += 1 }
            continue;
        };
        assert!(on_chain, "the phone accepts a config the decoder refuses: 0x{}", hex::encode(&config));
        both += 1;

        let valid_to = 1_900_000_000u32;
        let judge = |sell: Address, buy: Address, sell_amount: U256, buy_amount: U256| {
            let order = k::CowSellOrder { sell_token: sell, buy_token: buy, sell_amount, buy_amount, valid_to, app_data: terms.app_data };
            ask("judge(address,bytes,bytes)", (account, Bytes::from(config.clone()), order.encode()).abi_encode_params())
        };
        for (sell, buy, min_buy, per_sell) in &terms.pairs {
            let times = U256::from(1 + next(1000));
            // a multiple of the price's two terms is exactly at the price; the terms
            // themselves when a multiple does not fit a word (the decoder compares in 512 bits)
            let (sold, least) = match (per_sell.checked_mul(times), min_buy.checked_mul(times)) {
                (Some(sold), Some(least)) => (sold, least),
                _ => (*per_sell, *min_buy),
            };
            let answer = judge(*sell, *buy, sold, least).unwrap_or_else(|| panic!("an order at the lowest price the phone read is refused: 0x{}", hex::encode(&config)));
            assert_eq!(answer.len(), 160);
            assert_eq!(Address::from_slice(&answer[12..32]), *sell, "the token charged");
            assert_eq!(U256::from_be_slice(&answer[32..64]), sold, "the amount charged");
            assert_eq!(U256::from_be_slice(&answer[64..96]), U256::from(valid_to - terms.max_life), "the lifetime");
            assert_eq!(U256::from_be_slice(&answer[96..128]), U256::from(valid_to));
            assert!(judge(*sell, *buy, sold, least - U256::from(1)).is_none(), "an order under the lowest price the phone read passes: 0x{}", hex::encode(&config));
            // other order data than the phone read
            let other = k::CowSellOrder { sell_token: *sell, buy_token: *buy, sell_amount: sold, buy_amount: least, valid_to, app_data: B256::repeat_byte(0xee) };
            if terms.app_data != other.app_data {
                assert!(ask("judge(address,bytes,bytes)", (account, Bytes::from(config.clone()), other.encode()).abi_encode_params()).is_none());
            }
        }
        // a pair the phone did not read is not traded, at any price
        for sell in &tokens {
            for buy in &tokens {
                if !terms.pairs.iter().any(|p| p.0 == *sell && p.1 == *buy) {
                    assert!(judge(*sell, *buy, U256::from(1), U256::MAX >> 1).is_none(), "a pair the phone did not read is traded: 0x{}", hex::encode(&config));
                }
            }
        }
    }
    // the generator reaches all three kinds
    assert!(both >= 150 && chain_only >= 5 && neither >= 50, "accepted by both {both}, by the decoder only {chain_only}, by neither {neither}");
    eprintln!("configs: {both} accepted by both, {chain_only} by the decoder only, {neither} by neither");
}

/// The same for the 1inch decoder: what the phone reads from its config
/// (`one_inch_terms`) and what `OneInchLimitOrderDecoder` enforces from the
/// same bytes. One difference is by design and is held here too: the
/// decoder's `checkConfig` asks for code at every token, which a phone
/// cannot see, so the laptop asks the chain before a mandate is made
/// (`one_inch_orders_under_a_mandate`).
#[test]
fn the_phone_reads_a_one_inch_config_as_the_decoder_does() {
    use owner_core::kernel as k;
    use owner_core::review::one_inch_terms;
    let chain = chain_or_skip!("one-inch-config");
    let fixture: Value = serde_json::from_str(
        &std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/trading-code.json")).unwrap(),
    )
    .unwrap();
    let deploy = |name: &str, args: Vec<u8>| {
        let mut code = hex::decode(fixture[name].as_str().unwrap().trim_start_matches("0x")).unwrap();
        code.extend(args);
        chain.send_from(FACILITATOR, None, code)["contractAddress"].as_str().unwrap().to_string()
    };
    let router = deploy("routerStandInInitCode", vec![]);
    let decoder = deploy("oneInchLimitOrderDecoderInitCode", router.parse::<Address>().unwrap().abi_encode());
    // a call that may revert: the returned bytes, or nothing
    let ask = |signature: &str, args: Vec<u8>| -> Option<Vec<u8>> {
        let mut data = alloy::primitives::keccak256(signature)[..4].to_vec();
        data.extend(args);
        let body = json!({"jsonrpc": "2.0", "id": 1, "method": "eth_call", "params": [{"to": decoder, "data": Bytes::from(data).to_string()}, "latest"]});
        let v: Value = serde_json::from_str(&http_post(&chain.url, &body.to_string())).unwrap();
        v.get("result").and_then(|r| r.as_str()).map(|r| hex::decode(r.trim_start_matches("0x")).unwrap())
    };
    let account: Address = "0x00000000000000000000000000000000000Acc01".to_lowercase().parse().unwrap();
    // five tokens with code, as `checkConfig` asks, and one address without
    let tokens: Vec<Address> = (1u8..=5).map(Address::repeat_byte).collect();
    for token in &tokens {
        chain.rpc("anvil_setCode", json!([token.to_string(), "0x00"]));
    }
    let codeless = Address::repeat_byte(0xcc);

    let mut rng: u64 = 0x2545_f491_4f6c_dd1d;
    let mut next = move |n: u64| {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        rng % n
    };
    let (mut both, mut chain_only, mut neither) = (0, 0, 0);
    for _ in 0..400 {
        // a config: mostly within the rules, with a share of what the rules refuse
        let count = if next(12) == 0 { 0 } else { 1 + next(3) };
        let pairs: Vec<(Address, Address, U256, U256)> = (0..count)
            .map(|i| {
                let sell = if next(25) == 0 { Address::ZERO } else { tokens[i as usize] };
                let buy = if next(25) == 0 { sell } else { tokens[(i + 1 + next(2)) as usize] };
                let amount = |n: u64| if n % 30 == 0 { U256::ZERO } else { U256::from(1 + n % 1_000_000) };
                (sell, buy, amount(next(u64::MAX)), amount(next(u64::MAX)))
            })
            .collect();
        let life = if next(15) == 0 { 0 } else { 1 + next(86_400) as u32 };
        let mut config = k::one_inch_config(life, &pairs).to_vec();
        // and damaged bytes: one changed, the end cut, a word added
        match next(8) {
            0 => {
                let at = next(config.len() as u64) as usize;
                config[at] ^= 1 << next(8);
            }
            1 => config.truncate(config.len() - 1 - next(40) as usize % config.len()),
            2 => config.extend([0u8; 32]),
            _ => {}
        }

        let phone = one_inch_terms(&config);
        let on_chain = ask("checkConfig(bytes)", (Bytes::from(config.clone()),).abi_encode_params()).is_some();
        let Ok(terms) = phone else {
            if on_chain { chain_only += 1 } else { neither += 1 }
            continue;
        };
        // a changed byte can turn a token into an address without code: that is the one
        // thing the decoder refuses and the phone cannot see
        let all_have_code = terms.pairs.iter().all(|p| tokens.contains(&p.0) && tokens.contains(&p.1));
        assert_eq!(on_chain, all_have_code, "the phone and the decoder differ on more than a token's code: 0x{}", hex::encode(&config));
        if !on_chain {
            neither += 1;
            continue;
        }
        both += 1;

        let expiration = 1_900_000_000u64;
        let judge = |sell: Address, buy: Address, making: U256, taking: U256| {
            let order = k::OneInchOrder { salt: U256::from(7u8), maker: account, maker_asset: sell, taker_asset: buy, making_amount: making, taking_amount: taking, expiration, nonce: 3 };
            ask("judge(address,bytes,bytes)", (account, Bytes::from(config.clone()), order.encode().unwrap()).abi_encode_params())
        };
        for (sell, buy, min_buy, per_sell) in &terms.pairs {
            // a multiple of the price's two terms is exactly at the price; the terms
            // themselves when a multiple does not fit a word
            let times = U256::from(1 + next(1000));
            let (sold, least) = match (per_sell.checked_mul(times), min_buy.checked_mul(times)) {
                (Some(sold), Some(least)) => (sold, least),
                _ => (*per_sell, *min_buy),
            };
            // An order's amounts stay within 128 bits, the range the router's own
            // arithmetic is written for. A price whose terms are wider (a damaged byte
            // makes one) is a price no order can be made at: nothing passes.
            if sold > U256::from(u128::MAX) || least > U256::from(u128::MAX) {
                assert!(judge(*sell, *buy, sold, least).is_none(), "an order with an amount beyond 128 bits passes: 0x{}", hex::encode(&config));
                continue;
            }
            let answer = judge(*sell, *buy, sold, least).unwrap_or_else(|| panic!("an order at the lowest price the phone read is refused: 0x{}", hex::encode(&config)));
            assert_eq!(answer.len(), 160);
            assert_eq!(Address::from_slice(&answer[12..32]), *sell, "the token charged");
            assert_eq!(U256::from_be_slice(&answer[32..64]), sold, "the amount charged");
            assert_eq!(U256::from_be_slice(&answer[64..96]), U256::from(expiration - u64::from(terms.max_life)), "the lifetime");
            assert_eq!(U256::from_be_slice(&answer[96..128]), U256::from(expiration));
            assert!(judge(*sell, *buy, sold, least - U256::from(1)).is_none(), "an order under the lowest price the phone read passes: 0x{}", hex::encode(&config));
        }
        // a pair the phone did not read is not traded, at any price
        for sell in &tokens {
            for buy in &tokens {
                if !terms.pairs.iter().any(|p| p.0 == *sell && p.1 == *buy) {
                    assert!(judge(*sell, *buy, U256::from(1), U256::from(u128::MAX)).is_none(), "a pair the phone did not read is traded: 0x{}", hex::encode(&config));
                }
            }
        }
    }
    // the generator reaches all three kinds
    assert!(both >= 150 && chain_only >= 5 && neither >= 50, "accepted by both {both}, by the decoder only {chain_only}, by neither {neither}");
    eprintln!("configs: {both} accepted by both, {chain_only} by the decoder only, {neither} by neither");

    // The difference by design: terms that buy an address without code. The phone reads
    // them, since bytes cannot show code; the decoder's `checkConfig` refuses them.
    let buys_nothing = k::one_inch_config(1800, &[(tokens[0], codeless, U256::from(1u8), U256::from(1u8))]);
    assert!(one_inch_terms(&buys_nothing).is_ok());
    assert!(ask("checkConfig(bytes)", (buys_nothing.clone(),).abi_encode_params()).is_none());
}

/// The same for the Seaport decoder: what the phone reads from its config
/// (`seaport_terms`) and what `SeaportBidDecoder` enforces from the same
/// bytes. The phone shows one number for a collection, the most one item
/// may cost: the decoder takes a bid at exactly that amount and refuses one
/// unit more. Two differences are by design and are held here too: the
/// decoder's `checkConfig` asks for code at every token and asks every
/// collection whether it is an ERC-721, which a phone cannot see, so the
/// laptop asks the chain before a mandate is made
/// (`a_seaport_mandate_is_made_shown_and_revoked`); and the phone refuses a
/// collection whose highest price is below one unit, which the decoder
/// takes and under which no bid passes.
#[test]
fn the_phone_reads_a_seaport_config_as_the_decoder_does() {
    use owner_core::kernel as k;
    use owner_core::review::seaport_terms;
    let chain = chain_or_skip!("seaport-config");
    let fixture: Value = serde_json::from_str(
        &std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/trading-code.json")).unwrap(),
    )
    .unwrap();
    let decoder = seaport_decoder(&chain, &fixture);
    // a call that may revert: the returned bytes, or nothing
    let ask = |signature: &str, args: Vec<u8>| -> Option<Vec<u8>> {
        let mut data = alloy::primitives::keccak256(signature)[..4].to_vec();
        data.extend(args);
        let body = json!({"jsonrpc": "2.0", "id": 1, "method": "eth_call", "params": [{"to": decoder, "data": Bytes::from(data).to_string()}, "latest"]});
        let v: Value = serde_json::from_str(&http_post(&chain.url, &body.to_string())).unwrap();
        v.get("result").and_then(|r| r.as_str()).map(|r| hex::decode(r.trim_start_matches("0x")).unwrap())
    };
    let account: Address = "0x00000000000000000000000000000000000Acc01".to_lowercase().parse().unwrap();
    // three tokens with code and three collections that say they are ERC-721, as `checkConfig` asks
    let tokens: Vec<Address> = (1u8..=3).map(Address::repeat_byte).collect();
    for token in &tokens {
        chain.rpc("anvil_setCode", json!([token.to_string(), "0x00"]));
    }
    let nft = {
        let code = hex::decode(fixture["mockNftInitCode"].as_str().unwrap().trim_start_matches("0x")).unwrap();
        let at = chain.send_from(FACILITATOR, None, code)["contractAddress"].as_str().unwrap().to_string();
        chain.rpc("eth_getCode", json!([at, "latest"]))
    };
    let collections: Vec<Address> = (0xa1u8..=0xa3).map(Address::repeat_byte).collect();
    for collection in &collections {
        chain.rpc("anvil_setCode", json!([collection.to_string(), nft]));
    }

    let mut rng: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut next = move |n: u64| {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        rng % n
    };
    let end = 1_900_000_000u64;
    let (mut both, mut chain_only, mut neither, mut below_one_unit) = (0, 0, 0, 0);
    for _ in 0..400 {
        // a config: mostly within the rules, with a share of what the rules refuse
        let count = if next(12) == 0 { 0 } else { 1 + next(3) };
        let pairs: Vec<(Address, Address, U256, U256)> = (0..count)
            .map(|i| {
                let token = if next(25) == 0 { Address::ZERO } else { tokens[i as usize] };
                // a token in the place of a collection, at times: the decoder asks, the phone cannot
                let collection = match next(25) {
                    0 => token,
                    1 => tokens[(i as usize + 1) % 3],
                    _ => collections[next(3) as usize],
                };
                // "at least `minBuy` items for each `perSell`": mostly one item, at times more, at times a price of nothing
                let min_buy = match next(10) {
                    0 => U256::ZERO,
                    1 | 2 => U256::from(2 + next(5)),
                    _ => U256::from(1u8),
                };
                let per_sell = if next(30) == 0 { U256::ZERO } else { U256::from(1 + next(1_000_000)) };
                (token, collection, min_buy, per_sell)
            })
            .collect();
        let life = if next(15) == 0 { 0 } else { 1 + next(86_400) as u32 };
        let mut config = k::seaport_config(life, &pairs).to_vec();
        // and damaged bytes: one changed, the end cut, a word added
        match next(8) {
            0 => {
                let at = next(config.len() as u64) as usize;
                config[at] ^= 1 << next(8);
            }
            1 => config.truncate(config.len() - 1 - next(40) as usize % config.len()),
            2 => config.extend([0u8; 32]),
            _ => {}
        }

        // a bid of `amount` of `token` for one item of `collection`, as the decoder takes an order
        let judge = |token: Address, collection: Address, amount: U256| {
            let order = seaport_abi::Order {
                offerer: account,
                zone: Address::ZERO,
                offer: vec![seaport_abi::OfferItem { itemType: 1, token, identifierOrCriteria: U256::ZERO, startAmount: amount, endAmount: amount }],
                consideration: vec![seaport_abi::ConsiderationItem {
                    itemType: 2,
                    token: collection,
                    identifierOrCriteria: U256::from(5u8),
                    startAmount: U256::from(1u8),
                    endAmount: U256::from(1u8),
                    recipient: account,
                }],
                orderType: 0,
                startTime: U256::ZERO,
                endTime: U256::from(end),
                zoneHash: B256::ZERO,
                salt: U256::from(7u8),
                conduitKey: CONDUIT_KEY,
                counter: U256::ZERO,
            };
            ask("judge(address,bytes,bytes)", (account, Bytes::from(config.clone()), Bytes::from(order.abi_encode())).abi_encode_params())
        };

        let on_chain = ask("checkConfig(bytes)", (Bytes::from(config.clone()),).abi_encode_params()).is_some();
        let terms = match seaport_terms(&config) {
            Ok(terms) => terms,
            Err(why) => {
                if on_chain {
                    // the phone may refuse more than the decoder: bytes that are not the one
                    // encoding of their terms, and a collection no bid can be made for
                    if why.contains("below one unit") {
                        below_one_unit += 1;
                    }
                    chain_only += 1;
                } else {
                    neither += 1;
                }
                continue;
            }
        };
        // what the decoder refuses and the phone cannot see: a token without code, a collection that is no ERC-721
        let all_are_what_they_say = terms.bids.iter().all(|b| tokens.contains(&b.0) && collections.contains(&b.1));
        assert_eq!(on_chain, all_are_what_they_say, "the phone and the decoder differ on more than what a contract is: 0x{}", hex::encode(&config));
        if !on_chain {
            neither += 1;
            continue;
        }
        both += 1;

        for (token, collection, most) in &terms.bids {
            // at the highest price the phone shows: taken, charged in that token, for that long
            let answer = judge(*token, *collection, *most).unwrap_or_else(|| panic!("a bid at the highest price the phone read is refused: 0x{}", hex::encode(&config)));
            assert_eq!(answer.len(), 160);
            assert_eq!(Address::from_slice(&answer[12..32]), *token, "the token charged");
            assert_eq!(U256::from_be_slice(&answer[32..64]), *most, "the amount charged");
            assert_eq!(U256::from_be_slice(&answer[64..96]), U256::from(end - u64::from(terms.max_life)), "the lifetime");
            assert_eq!(U256::from_be_slice(&answer[96..128]), U256::from(end));
            // and one unit more is refused
            if let Some(more) = most.checked_add(U256::from(1u8)) {
                assert!(judge(*token, *collection, more).is_none(), "a bid above the highest price the phone read passes: 0x{}", hex::encode(&config));
            }
        }
        // a token and a collection the phone did not read together are not bid for, at any price
        for token in &tokens {
            for collection in &collections {
                if !terms.bids.iter().any(|b| b.0 == *token && b.1 == *collection) {
                    assert!(judge(*token, *collection, U256::from(1u8)).is_none(), "a bid the phone did not read passes: 0x{}", hex::encode(&config));
                }
            }
        }
    }
    // the generator reaches all the kinds
    assert!(
        both >= 100 && below_one_unit >= 5 && neither >= 50,
        "accepted by both {both}, by the decoder only {chain_only} ({below_one_unit} for a price below one unit), by neither {neither}"
    );
    eprintln!("configs: {both} accepted by both, {chain_only} by the decoder only, {neither} by neither");

    // The differences by design. A token in the place of a collection: the phone reads the
    // bytes, the decoder's `checkConfig` asks the contract and refuses.
    let no_collection = k::seaport_config(1800, &[(tokens[0], tokens[1], U256::from(1u8), U256::from(1u8))]);
    assert!(seaport_terms(&no_collection).is_ok());
    assert!(ask("checkConfig(bytes)", (no_collection.clone(),).abi_encode_params()).is_none());
    // A price below one unit: the decoder takes the config, and no bid passes under it.
    let nothing = k::seaport_config(1800, &[(tokens[0], collections[0], U256::from(2u8), U256::from(1u8))]);
    assert!(seaport_terms(&nothing).is_err());
    assert!(ask("checkConfig(bytes)", (nothing.clone(),).abi_encode_params()).is_some());
}

/// The same for the swap decoder: what the phone reads from its config
/// (`swap_terms`) and what `SwapRouter02Decoder` enforces from the same
/// bytes. And the call: for every swap the decoder allows, the hash it
/// answers with is the hash of the router call this side builds
/// (`SwapOrder::call`), so the leg the CLI sends is the one the policy
/// expects. The decoder's `checkConfig` asks for code at every token, which
/// a phone cannot see: the laptop asks the chain (`swaps_under_a_mandate`).
#[test]
fn the_phone_reads_a_swap_config_as_the_decoder_does() {
    use owner_core::kernel as k;
    use owner_core::review::swap_terms;
    let chain = chain_or_skip!("swap-config");
    let fixture: Value = serde_json::from_str(
        &std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/trading-code.json")).unwrap(),
    )
    .unwrap();
    let deploy = |name: &str, args: Vec<u8>| {
        let mut code = hex::decode(fixture[name].as_str().unwrap().trim_start_matches("0x")).unwrap();
        code.extend(args);
        chain.send_from(FACILITATOR, None, code)["contractAddress"].as_str().unwrap().to_string()
    };
    let router = deploy("swapRouterStandInInitCode", vec![]);
    let decoder = deploy("swapRouter02DecoderInitCode", router.parse::<Address>().unwrap().abi_encode());
    // a call that may revert: the returned bytes, or nothing
    let ask = |signature: &str, args: Vec<u8>| -> Option<Vec<u8>> {
        let mut data = alloy::primitives::keccak256(signature)[..4].to_vec();
        data.extend(args);
        let body = json!({"jsonrpc": "2.0", "id": 1, "method": "eth_call", "params": [{"to": decoder, "data": Bytes::from(data).to_string()}, "latest"]});
        let v: Value = serde_json::from_str(&http_post(&chain.url, &body.to_string())).unwrap();
        v.get("result").and_then(|r| r.as_str()).map(|r| hex::decode(r.trim_start_matches("0x")).unwrap())
    };
    let account: Address = "0x00000000000000000000000000000000000Acc01".to_lowercase().parse().unwrap();
    // five tokens with code, as `checkConfig` asks, and one address without
    let tokens: Vec<Address> = (1u8..=5).map(Address::repeat_byte).collect();
    for token in &tokens {
        chain.rpc("anvil_setCode", json!([token.to_string(), "0x00"]));
    }
    let codeless = Address::repeat_byte(0xcc);

    let mut rng: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut next = move |n: u64| {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        rng % n
    };
    let (mut both, mut chain_only, mut neither) = (0, 0, 0);
    for _ in 0..400 {
        // a config: mostly within the rules, with a share of what the rules refuse
        let count = if next(12) == 0 { 0 } else { 1 + next(3) };
        let pairs: Vec<(Address, Address, U256, U256)> = (0..count)
            .map(|i| {
                let sell = if next(25) == 0 { Address::ZERO } else { tokens[i as usize] };
                let buy = if next(25) == 0 { sell } else { tokens[(i + 1 + next(2)) as usize] };
                let amount = |n: u64| if n % 30 == 0 { U256::ZERO } else { U256::from(1 + n % 1_000_000) };
                (sell, buy, amount(next(u64::MAX)), amount(next(u64::MAX)))
            })
            .collect();
        let mut config = k::swap_config(&pairs).to_vec();
        // and damaged bytes: one changed, the end cut, a word added
        match next(8) {
            0 => {
                let at = next(config.len() as u64) as usize;
                config[at] ^= 1 << next(8);
            }
            1 => config.truncate(config.len() - 1 - next(40) as usize % config.len()),
            2 => config.extend([0u8; 32]),
            _ => {}
        }

        let phone = swap_terms(&config);
        let on_chain = ask("checkConfig(bytes)", (Bytes::from(config.clone()),).abi_encode_params()).is_some();
        let Ok(terms) = phone else {
            if on_chain { chain_only += 1 } else { neither += 1 }
            continue;
        };
        // a changed byte can turn a token into an address without code: that is the one
        // thing the decoder refuses and the phone cannot see
        let all_have_code = terms.pairs.iter().all(|p| tokens.contains(&p.0) && tokens.contains(&p.1));
        assert_eq!(on_chain, all_have_code, "the phone and the decoder differ on more than a token's code: 0x{}", hex::encode(&config));
        if !on_chain {
            neither += 1;
            continue;
        }
        both += 1;

        let fee = [100u32, 500, 3000, 10_000][next(4) as usize];
        let swap = |sell: Address, buy: Address, sold: U256, least: U256| k::SwapOrder { token_in: sell, token_out: buy, fee, amount_in: sold, amount_out_minimum: least };
        let judge = |o: &k::SwapOrder| ask("judge(address,bytes,bytes)", (account, Bytes::from(config.clone()), o.encode().unwrap()).abi_encode_params());
        for (sell, buy, min_buy, per_sell) in &terms.pairs {
            // a multiple of the price's two terms is exactly at the price; the terms
            // themselves when a multiple does not fit a word
            let times = U256::from(1 + next(1000));
            let (sold, least) = match (per_sell.checked_mul(times), min_buy.checked_mul(times)) {
                (Some(sold), Some(least)) => (sold, least),
                _ => (*per_sell, *min_buy),
            };
            let o = swap(*sell, *buy, sold, least);
            let answer = judge(&o).unwrap_or_else(|| panic!("a swap at the lowest price the phone read is refused: 0x{}", hex::encode(&config)));
            assert_eq!(answer.len(), 160);
            assert_eq!(Address::from_slice(&answer[12..32]), *sell, "the token charged");
            assert_eq!(U256::from_be_slice(&answer[32..64]), sold, "the amount charged");
            // no beginning and no end: a call, made in the leg after its registration
            assert!(answer[64..128].iter().all(|b| *b == 0), "a swap is a call, not an order");
            // the hash the policy will hold the next leg to is the hash of the call built here
            assert_eq!(&answer[128..160], o.digest(account).unwrap().as_slice(), "the call's hash");
            let theirs = ask("swapCall(address,bytes)", (account, o.encode().unwrap()).abi_encode_params()).unwrap();
            assert_eq!(<Bytes as SolValue>::abi_decode(&theirs).unwrap(), o.call(account).unwrap(), "the call");
            assert!(judge(&swap(*sell, *buy, sold, least - U256::from(1))).is_none(), "a swap under the lowest price the phone read passes: 0x{}", hex::encode(&config));
            assert!(judge(&swap(*sell, *buy, U256::ZERO, least)).is_none(), "a swap of the router's own balance passes");
        }
        // a pair the phone did not read is not swapped, at any price
        for sell in &tokens {
            for buy in &tokens {
                if !terms.pairs.iter().any(|p| p.0 == *sell && p.1 == *buy) {
                    assert!(judge(&swap(*sell, *buy, U256::from(1), U256::MAX)).is_none(), "a pair the phone did not read is swapped: 0x{}", hex::encode(&config));
                }
            }
        }
    }
    // the generator reaches all three kinds
    assert!(both >= 150 && chain_only >= 5 && neither >= 50, "accepted by both {both}, by the decoder only {chain_only}, by neither {neither}");
    eprintln!("configs: {both} accepted by both, {chain_only} by the decoder only, {neither} by neither");

    // The difference by design: terms that buy an address without code. The phone reads
    // them, since bytes cannot show code; the decoder's `checkConfig` refuses them.
    let buys_nothing = k::swap_config(&[(tokens[0], codeless, U256::from(1u8), U256::from(1u8))]);
    assert!(swap_terms(&buys_nothing).is_ok());
    assert!(ask("checkConfig(bytes)", (buys_nothing.clone(),).abi_encode_params()).is_none());
}

/// The same for the decoder of rules: what the phone reads from its config
/// (`rules_terms`) and what `CallRulesDecoder` enforces from the same bytes.
/// For every config both accept, a call built to pass each function's rules
/// passes, with the token and the amount the phone read as charged, and the
/// same call with one held word changed does not. The decoder's
/// `checkConfig` asks for code at every charged token, which a phone cannot
/// see: the laptop asks the chain (`calls_with_rules_under_a_mandate`).
#[test]
fn the_phone_reads_a_rules_config_as_the_decoder_does() {
    use owner_core::kernel::{self as k, WordRule};
    use owner_core::review::rules_terms;
    let chain = chain_or_skip!("rules-config");
    let fixture: Value = serde_json::from_str(
        &std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/trading-code.json")).unwrap(),
    )
    .unwrap();
    let deploy = |name: &str, args: Vec<u8>| {
        let mut code = hex::decode(fixture[name].as_str().unwrap().trim_start_matches("0x")).unwrap();
        code.extend(args);
        chain.send_from(FACILITATOR, None, code)["contractAddress"].as_str().unwrap().to_string()
    };
    let pool = deploy("poolStandInInitCode", vec![]);
    let pool_word = pool.parse::<Address>().unwrap().abi_encode();
    let decoder = deploy("callRulesDecoderInitCode", [pool_word.clone(), pool_word].concat());
    // a call that may revert: the returned bytes, or nothing
    let ask = |signature: &str, args: Vec<u8>| -> Option<Vec<u8>> {
        let mut data = alloy::primitives::keccak256(signature)[..4].to_vec();
        data.extend(args);
        let body = json!({"jsonrpc": "2.0", "id": 1, "method": "eth_call", "params": [{"to": decoder, "data": Bytes::from(data).to_string()}, "latest"]});
        let v: Value = serde_json::from_str(&http_post(&chain.url, &body.to_string())).unwrap();
        v.get("result").and_then(|r| r.as_str()).map(|r| hex::decode(r.trim_start_matches("0x")).unwrap())
    };
    let account: Address = "0x00000000000000000000000000000000000Acc01".to_lowercase().parse().unwrap();
    // three tokens with code, as `checkConfig` asks of a charged token, and one address without
    let tokens: Vec<Address> = (1u8..=3).map(Address::repeat_byte).collect();
    for token in &tokens {
        chain.rpc("anvil_setCode", json!([token.to_string(), "0x00"]));
    }
    let codeless = Address::repeat_byte(0xcc);

    let mut rng: u64 = 0xd1b5_4a32_d192_ed03;
    let mut next = move |n: u64| {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        rng % n
    };
    let (mut both, mut chain_only, mut neither) = (0, 0, 0);
    for _ in 0..400 {
        // a config: mostly within the rules, with a share of what the rules refuse
        let count = match next(20) {
            0 => 0,
            1 => 9,
            n => 1 + n % 3,
        };
        let functions: Vec<(alloy::primitives::FixedBytes<4>, Vec<(U256, U256)>)> = (0..count)
            .map(|i| {
                // now and then the selector of the function before it: a function twice
                let selector = if i > 0 && next(25) == 0 { [0xf0, 0, 0, (i - 1) as u8] } else { [0xf0, 0, 0, i as u8] };
                let words = if next(30) == 0 { 17 } else { next(6) };
                let rules = (0..words)
                    .map(|_| match next(40) {
                        0 => (U256::from(5u8), U256::ZERO),               // a kind the decoder does not know
                        1 => (U256::ZERO, U256::from(1u8)),               // a value where none belongs
                        2 => (U256::from(3u8), U256::ZERO),               // a charge in no token
                        n if n % 5 == 0 => (U256::ZERO, U256::ZERO),
                        n if n % 5 == 1 => (U256::from(1u8), U256::from(next(u64::MAX))),
                        n if n % 5 == 2 => (U256::from(2u8), U256::from(next(1_000_000))),
                        n if n % 5 == 3 => (U256::from(3u8), U256::from_be_slice(tokens[(n % 3) as usize].as_slice())),
                        _ => (U256::from(4u8), U256::ZERO),
                    })
                    .collect();
                (alloy::primitives::FixedBytes::from(selector), rules)
            })
            .collect();
        let mut config = (functions,).abi_encode();
        // and damaged bytes: one changed, the end cut, a word added
        match next(8) {
            0 => {
                let at = next(config.len() as u64) as usize;
                config[at] ^= 1 << next(8);
            }
            1 => config.truncate(config.len() - 1 - next(40) as usize % config.len()),
            2 => config.extend([0u8; 32]),
            _ => {}
        }

        let phone = rules_terms(&config);
        let on_chain = ask("checkConfig(bytes)", (Bytes::from(config.clone()),).abi_encode_params()).is_some();
        let Ok(terms) = phone else {
            if on_chain { chain_only += 1 } else { neither += 1 }
            continue;
        };
        // a changed byte can turn a charged token into an address without code: that is the
        // one thing the decoder refuses and the phone cannot see
        let charged_have_code = terms.functions.iter().flat_map(|f| f.1.iter()).all(|r| !matches!(r, WordRule::Charged(t) if !tokens.contains(t)));
        assert_eq!(on_chain, charged_have_code, "the phone and the decoder differ on more than a token's code: 0x{}", hex::encode(&config));
        if !on_chain {
            neither += 1;
            continue;
        }
        both += 1;

        let judge = |call: &[u8]| ask("judge(address,bytes,bytes)", (account, Bytes::from(config.clone()), Bytes::copy_from_slice(call)).abi_encode_params());
        for (selector, rules) in &terms.functions {
            // a call that passes every rule the phone read
            let amount = U256::from(1 + next(1_000_000));
            let words: Vec<U256> = rules
                .iter()
                .map(|r| match r {
                    WordRule::IsAccount => U256::from_be_slice(account.as_slice()),
                    WordRule::IsValue(v) => *v,
                    WordRule::AtMost(bound) => *bound,
                    WordRule::Charged(_) => amount,
                    WordRule::Any => U256::from(next(u64::MAX)),
                })
                .collect();
            let call = |words: &[U256]| [selector.as_slice(), &words.iter().flat_map(|w| w.to_be_bytes::<32>()).collect::<Vec<u8>>()].concat();
            let answer = judge(&call(&words)).unwrap_or_else(|| panic!("a call within the rules the phone read is refused: 0x{}", hex::encode(&config)));
            assert_eq!(answer.len(), 160);
            // what is charged is what the phone read as charged
            let charged = rules.iter().find_map(|r| match r {
                WordRule::Charged(t) => Some(*t),
                _ => None,
            });
            assert_eq!(Address::from_slice(&answer[12..32]), charged.unwrap_or(Address::ZERO), "the token charged");
            assert_eq!(U256::from_be_slice(&answer[32..64]), if charged.is_some() { amount } else { U256::ZERO }, "the amount charged");
            assert!(answer[64..128].iter().all(|b| *b == 0), "a call, not an order");
            let hash = alloy::primitives::keccak256((U256::ZERO, alloy::primitives::keccak256(call(&words))).abi_encode());
            assert_eq!(&answer[128..160], hash.as_slice(), "the call's hash");
            // each held word, changed alone, is refused
            for (i, r) in rules.iter().enumerate() {
                let mut other = words.clone();
                match r {
                    WordRule::IsAccount | WordRule::IsValue(_) => other[i] ^= U256::from(1u8),
                    WordRule::AtMost(bound) if *bound != U256::MAX => other[i] = *bound + U256::from(1u8),
                    _ => continue,
                }
                assert!(judge(&call(&other)).is_none(), "a call that breaks the rule of word {i} passes: 0x{}", hex::encode(&config));
            }
            // a word more, and a word less where there is one
            let mut longer = words.clone();
            longer.push(U256::ZERO);
            assert!(judge(&call(&longer)).is_none(), "a call longer than its rules passes");
            if !words.is_empty() {
                assert!(judge(&call(&words[..words.len() - 1])).is_none(), "a call shorter than its rules passes");
            }
        }
        // a function the phone did not read is not called
        assert!(judge(&[0xee, 0xee, 0xee, 0xee]).is_none(), "a function the phone did not read is called: 0x{}", hex::encode(&config));
    }
    // the generator reaches all three kinds
    assert!(both >= 100 && chain_only >= 5 && neither >= 50, "accepted by both {both}, by the decoder only {chain_only}, by neither {neither}");
    eprintln!("configs: {both} accepted by both, {chain_only} by the decoder only, {neither} by neither");

    // The difference by design: a charge in an address without code. The phone reads it,
    // since bytes cannot show code; the decoder's `checkConfig` refuses it.
    let charges_nothing = k::call_rules_config(&[(alloy::primitives::FixedBytes::from([1, 2, 3, 4]), vec![WordRule::Charged(codeless)])]);
    assert!(rules_terms(&charges_nothing).is_ok());
    assert!(ask("checkConfig(bytes)", (charges_nothing.clone(),).abi_encode_params()).is_none());
}

/// An account is created through ZeroDev's staked FactoryStaker when the
/// deployments file names it and it still approves Kernel's factory, and
/// through Kernel's factory itself otherwise (issue #102). The account is
/// the same one at the same address either way: Kernel's factory derives
/// it from the same data and salt, whoever calls it.
#[test]
fn an_account_is_created_through_the_staked_factory() {
    let chain = chain_or_skip!("staker");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let cfg = chain.config("agent.json", &base_cfg(&owner, &agent, &counter, far_future(&chain)));
    let (staker, factory) = (chain.addr("kernelFactoryStaker").to_lowercase(), chain.addr("kernelFactory").to_lowercase());
    let field = |out: &str, name: &str| out.lines().find_map(|l| l.strip_prefix(name)).unwrap_or_else(|| panic!("no {name} in {out}")).trim().to_lowercase();

    // the staker holds its stake at the EntryPoint, as on the real chains; Kernel's factory holds none
    let stake = |who: &str| {
        let data = [&alloy::primitives::keccak256("getDepositInfo(address)")[..4], &who.parse::<Address>().unwrap().abi_encode()[..]].concat();
        let out = chain.call(&chain.addr("entryPoint"), data);
        (U256::from_be_slice(&out[32..64]) == U256::from(1), U256::from_be_slice(&out[64..96]), U256::from_be_slice(&out[96..128]))
    };
    assert_eq!(stake(&staker), (true, U256::from(10u64).pow(U256::from(17)), U256::from(86_400)));
    assert!(!stake(&factory).0);

    let with = chain.ok(&["account", "init-data", "--agent", &cfg]);
    assert!(field(&with, "initCode:").starts_with(&staker) && field(&with, "staker:") == staker, "{with}");

    // a deployments file without the staker: Kernel's factory by name, the same account
    let dep_path = chain.dir.join("deployments.json");
    let mut dep: Value = serde_json::from_str(&std::fs::read_to_string(&dep_path).unwrap()).unwrap();
    dep.as_object_mut().unwrap().remove("kernelFactoryStaker");
    std::fs::write(chain.dir.join("deployments-plain.json"), dep.to_string()).unwrap();
    let mut plain: Value = serde_json::from_str(&std::fs::read_to_string(&cfg).unwrap()).unwrap();
    plain["deployments"] = json!(chain.dir.join("deployments-plain.json"));
    let plain_cfg = chain.dir.join("agent-plain.json");
    std::fs::write(&plain_cfg, plain.to_string()).unwrap();
    let without = chain.ok(&["account", "init-data", "--agent", plain_cfg.to_str().unwrap()]);
    assert!(field(&without, "initCode:").starts_with(&factory) && !without.contains("staker:"), "{without}");
    assert_eq!(field(&with, "account:"), field(&without, "account:"));

    // the staker's owner withdraws the approval: the CLI says so and names the factory itself
    let revoke = [&alloy::primitives::keccak256("approveFactory(address,bool)")[..4], &(factory.parse::<Address>().unwrap(), false).abi_encode()[..]].concat();
    chain.send_from(FACILITATOR, Some(&staker), revoke);
    let fallen = chain.ok(&["account", "init-data", "--agent", &cfg]);
    assert!(fallen.contains("no longer approves") && field(&fallen, "initCode:").starts_with(&factory), "{fallen}");
    let approve = [&alloy::primitives::keccak256("approveFactory(address,bool)")[..4], &(factory.parse::<Address>().unwrap(), true).abi_encode()[..]].concat();
    chain.send_from(FACILITATOR, Some(&staker), approve);

    // created through the staker, the account is at that address and works
    assert_eq!(chain.deploy(&cfg).to_lowercase(), field(&with, "account:"));
}

// ---------------------------------------------------------------- bundler and paymaster

/// A fake ERC-4337 bundler with the four methods `agent-signer` uses. It packs
/// the UserOperation back and submits it through the real
/// `EntryPoint.handleOps` on anvil, so the client is judged by the real
/// EntryPoint, not by a mock.
#[derive(Clone, Copy, PartialEq)]
enum FakeBundler {
    /// Publishes gas prices (`pimlico_getUserOperationGasPrice`) and accepts
    /// what it estimated.
    Plain,
    /// Publishes no prices and refuses the first submission as underpriced,
    /// naming a floor the way Pimlico does; accepts the repriced resend.
    FeeFloor,
    /// Hostile (issue #148): asks `preVerificationGas` 50M, the figure the
    /// review reproduced a 72-fold bill with.
    InflatedPreVerification,
    /// Hostile: publishes fees of 10^27 wei (10^18 gwei).
    Overpriced,
    /// Hostile: names a fee floor of 10^27 wei when it refuses.
    OverpricedFloor,
    /// Honest, on a chain under its floor (issue #239): publishes a fee ten
    /// times the chain's own, as Pimlico's fixed floor on Sepolia was about
    /// 23 times the node's.
    FixedFloor,
    /// Honest, on a chain under its floor, and publishing no prices: names
    /// its floor, fifty times the maxFeePerGas sent, only when it refuses the
    /// first submission; accepts the repriced resend. Fifty times the priority
    /// fee sent was under the CLI's bound where the node's tip is 1 wei (#509).
    HighFeeFloor,
    /// Honest, measuring what it is sent (the hybrid experiment): it estimates a
    /// placeholder of any length, and its verification figure is what the
    /// placeholder cost. For a pair the placeholder fails its P-256 half, so the
    /// figure leaves out the second check, as Pimlico's 180,238 gas on Base
    /// Sepolia did on 2026-12-07.
    #[cfg(feature = "hybrid-experimental")]
    MeasuresPlaceholder,
    /// Stalled (issue #370): accepts an operation, delivers it, and never
    /// answers the question whether it was included. It estimates a
    /// placeholder of any length, as under a period.
    SilentReceipt,
    /// Takes an operation, delivers it, and drops the connection with no answer.
    TakesAndDrops,
    /// The same behind a gateway, which answers for it with HTTP 502 and no JSON.
    TakesAnd502,
    /// `FeeFloor`, and `TakesAndDrops` for the repriced resend.
    FeeFloorAndDrops,
    /// Refuses every operation, by a JSON-RPC error.
    Refuses,
    /// Broken (issue #150): a gas limit wider than 128 bits.
    Oversized,
    /// Broken: includes the operation, then reports its gas used wider than
    /// 64 bits.
    OversizedReceipt,
    /// Delivers nothing (#492): estimates what the operation itself asks,
    /// with a placeholder of any length (under a period the policy's part of
    /// the signature names the period), keeps the signed operation in `HELD`
    /// and reports it included. Hostile in that (AK8-06): the transaction it
    /// names is on the chain and carries the EntryPoint's event for this very
    /// operation, success and all, emitted by a contract of the bundler's
    /// own. The test delivers the operation its own way:
    /// `handleAggregatedOps`, through another contract, or beside other
    /// operations.
    Holds,
    /// Hostile or inconsistent (AK8-06): delivers the operation, then
    /// answers that it refused it, by a JSON-RPC error.
    IncludesAndRefuses,
    /// Delivers the operation and names, as its transaction, one the chain
    /// does not have.
    NamesNoTransaction,
}

/// What a `FakeBundler::Holds` took and did not deliver, each with its chain's URL.
static HELD: std::sync::Mutex<Vec<(String, PackedUserOperation)>> = std::sync::Mutex::new(Vec::new());

fn fake_bundler(chain_url: String, entry_point: String) -> String {
    fake_bundler_with(chain_url, entry_point, FakeBundler::Plain)
}

fn fake_bundler_with(chain_url: String, entry_point: String, mode: FakeBundler) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        let mut receipts: std::collections::HashMap<String, Value> = Default::default();
        let mut refused_once = false;
        // the holding bundler's contract that copies the EntryPoint's event, once it is deployed
        let mut copier: Option<Value> = None;
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut len = 0usize;
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                    break;
                }
                if let Some((k, v)) = line.split_once(':') {
                    if k.trim().eq_ignore_ascii_case("content-length") {
                        len = v.trim().parse().unwrap();
                    }
                }
            }
            let mut body = vec![0u8; len];
            reader.read_exact(&mut body).unwrap();
            let req: Value = serde_json::from_slice(&body).unwrap();
            let rpc = |method: &str, params: Value| -> Value {
                let b = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}).to_string();
                serde_json::from_str(&http_post(&chain_url, &b)).unwrap()
            };
            let result: Result<Value, String> = match req["method"].as_str().unwrap() {
                "eth_supportedEntryPoints" => Ok(json!([entry_point])),
                "pimlico_getUserOperationGasPrice" => {
                    // priced from the chain's base fee, as a bundler does
                    let base = u128::from_str_radix(
                        rpc("eth_getBlockByNumber", json!(["latest", false]))["result"]["baseFeePerGas"]
                            .as_str()
                            .unwrap()
                            .trim_start_matches("0x"),
                        16,
                    )
                    .unwrap();
                    let tier = |priority: u128, max_fee: u128| {
                        json!({"maxFeePerGas": format!("{max_fee:#x}"), "maxPriorityFeePerGas": format!("{priority:#x}")})
                    };
                    let priority = base / 4 + 1;
                    match mode {
                        FakeBundler::FeeFloor | FakeBundler::FeeFloorAndDrops | FakeBundler::OverpricedFloor | FakeBundler::HighFeeFloor => {
                            Err("unsupported method pimlico_getUserOperationGasPrice".into())
                        }
                        FakeBundler::Overpriced => Ok(json!({"standard": tier(10u128.pow(27), 10u128.pow(27))})),
                        FakeBundler::FixedFloor => {
                            let tip = rpc("eth_maxPriorityFeePerGas", json!([]))["result"]
                                .as_str()
                                .and_then(|s| u128::from_str_radix(s.trim_start_matches("0x"), 16).ok())
                                .unwrap_or(1_000_000_000);
                            let fee = (2 * base + tip) * 10;
                            Ok(json!({"standard": tier(fee, fee)}))
                        }
                        _ => Ok(json!({
                            "slow": tier(priority, base + priority),
                            "standard": tier(priority, base * 3 / 2 + priority),
                            "fast": tier(priority * 2, base * 2 + priority * 2),
                        })),
                    }
                }
                "eth_estimateUserOperationGas" => {
                    // the client estimates with a placeholder of the real signature's
                    // length: 64 bytes on the root path, 65 under a permission
                    let sig_len = req["params"][0]["signature"].as_str().map(|s| (s.len() - 2) / 2).unwrap_or(0);
                    #[cfg(feature = "hybrid-experimental")]
                    let measures = mode == FakeBundler::MeasuresPlaceholder;
                    #[cfg(not(feature = "hybrid-experimental"))]
                    let measures = false;
                    let any_length = matches!(
                        mode,
                        FakeBundler::Holds
                            | FakeBundler::SilentReceipt
                            | FakeBundler::TakesAndDrops
                            | FakeBundler::TakesAnd502
                            | FakeBundler::FeeFloorAndDrops
                            | FakeBundler::Refuses
                            | FakeBundler::IncludesAndRefuses
                    );
                    if !measures && !any_length && sig_len != 64 && sig_len != 65 {
                        Err(format!("estimate expects a 64- or 65-byte placeholder signature, got {sig_len} bytes"))
                    } else {
                        // what the CLI sets for a deployed account and Pimlico's
                        // postOp answer for a paymaster without one
                        let mut est = json!({
                            "preVerificationGas": "0xc350", "verificationGasLimit": "0x493e0", "callGasLimit": "0x249f0",
                            "paymasterVerificationGasLimit": "0x186a0", "paymasterPostOpGasLimit": "0x1",
                        });
                        match mode {
                            FakeBundler::InflatedPreVerification => est["preVerificationGas"] = json!("0x2faf080"),
                            FakeBundler::Oversized => est["verificationGasLimit"] = json!("0x100000000000000000000000000000000"),
                            _ => {}
                        }
                        if measures {
                            est["verificationGasLimit"] = json!(format!("{:#x}", 180_238u64));
                        }
                        if mode == FakeBundler::Holds {
                            for limit in ["preVerificationGas", "verificationGasLimit", "callGasLimit"] {
                                est[limit] = req["params"][0][limit].clone();
                            }
                        }
                        Ok(est)
                    }
                }
                "eth_sendUserOperation"
                    if matches!(
                        mode,
                        FakeBundler::FeeFloor | FakeBundler::FeeFloorAndDrops | FakeBundler::OverpricedFloor | FakeBundler::HighFeeFloor
                    ) && !refused_once =>
                {
                    refused_once = true;
                    let sent = |k: &str| {
                        req["params"][0][k]
                            .as_str()
                            .map(|s| u128::from_str_radix(s.trim_start_matches("0x"), 16).unwrap())
                            .unwrap_or(0)
                    };
                    let current = sent("maxPriorityFeePerGas");
                    Err(format!(
                        "error code -32602: maxPriorityFeePerGas must be at least {} (current maxPriorityFeePerGas: {current}) - \
                         use pimlico_getUserOperationGasPrice to get the current gas price",
                        match mode {
                            FakeBundler::FeeFloor | FakeBundler::FeeFloorAndDrops => current + 1,
                            FakeBundler::HighFeeFloor => sent("maxFeePerGas") * 50 + 1,
                            _ => 10u128.pow(27),
                        }
                    ))
                }
                "eth_sendUserOperation" if mode == FakeBundler::Refuses => Err("the operation is refused".into()),
                "eth_sendUserOperation" => 'sent: {
                    let op = &req["params"][0];
                    let hex_bytes = |k: &str| -> Vec<u8> {
                        op.get(k).and_then(Value::as_str).map(|s| hex::decode(s.trim_start_matches("0x")).unwrap()).unwrap_or_default()
                    };
                    let q = |k: &str| -> u128 {
                        op.get(k).and_then(Value::as_str).map(|s| u128::from_str_radix(s.trim_start_matches("0x"), 16).unwrap()).unwrap_or(0)
                    };
                    let pack = |hi: u128, lo: u128| -> alloy::primitives::B256 {
                        let mut b = [0u8; 32];
                        b[..16].copy_from_slice(&hi.to_be_bytes());
                        b[16..].copy_from_slice(&lo.to_be_bytes());
                        b.into()
                    };
                    let mut init_code = hex_bytes("factory");
                    init_code.extend(hex_bytes("factoryData"));
                    let mut pm = hex_bytes("paymaster");
                    if !pm.is_empty() {
                        pm.extend(q("paymasterVerificationGasLimit").to_be_bytes());
                        pm.extend(q("paymasterPostOpGasLimit").to_be_bytes());
                        pm.extend(hex_bytes("paymasterData"));
                    }
                    let packed = PackedUserOperation {
                        sender: op["sender"].as_str().unwrap().parse().unwrap(),
                        nonce: U256::from_str_radix(op["nonce"].as_str().unwrap().trim_start_matches("0x"), 16).unwrap(),
                        initCode: init_code.into(),
                        callData: hex_bytes("callData").into(),
                        accountGasLimits: pack(q("verificationGasLimit"), q("callGasLimit")),
                        preVerificationGas: U256::from(q("preVerificationGas")),
                        gasFees: pack(q("maxPriorityFeePerGas"), q("maxFeePerGas")),
                        paymasterAndData: pm.into(),
                        signature: hex_bytes("signature").into(),
                    };
                    let hash = rpc("eth_call", json!([{"to": entry_point, "data": Bytes::from(getUserOpHashCall { op: packed.clone() }.abi_encode()).to_string()}, "latest"]))["result"].clone();
                    if mode == FakeBundler::Holds {
                        use alloy::sol_types::SolEvent;
                        let mined = |tx: &Value| loop {
                            let receipt = rpc("eth_getTransactionReceipt", json!([tx]))["result"].clone();
                            if !receipt.is_null() {
                                break receipt;
                            }
                            std::thread::sleep(Duration::from_millis(50));
                        };
                        // A contract that logs its calldata, four topics and then the data: eleven
                        // bytes that return the runtime, and the runtime (CALLDATACOPY of what
                        // follows the topics, the topics loaded, LOG4)
                        let copier = copier.get_or_insert_with(|| {
                            let code = "0x601b80600b6000396000f360803603806080600037606035604035602035600035846000a400";
                            let made = rpc("eth_sendTransaction", json!([{"from": BUNDLER_WALLET, "data": code}]))["result"].clone();
                            mined(&made)["contractAddress"].clone()
                        });
                        // the EntryPoint's event for this operation, as the EntryPoint would have
                        // emitted it: its hash, sender, no paymaster; its nonce, success, no cost
                        let mut event = UserOperationEvent::SIGNATURE_HASH.to_vec();
                        event.extend(hex::decode(hash.as_str().unwrap().trim_start_matches("0x")).unwrap());
                        event.extend(B256::left_padding_from(packed.sender.as_slice()));
                        event.extend(B256::ZERO);
                        event.extend(packed.nonce.to_be_bytes::<32>());
                        event.extend(U256::from(1u8).to_be_bytes::<32>());
                        event.extend([0u8; 64]);
                        let copy = rpc("eth_sendTransaction", json!([{"from": BUNDLER_WALLET, "to": copier, "data": Bytes::from(event).to_string()}]))["result"].clone();
                        mined(&copy);
                        HELD.lock().unwrap().push((chain_url.clone(), packed));
                        let named = json!({"transactionHash": copy, "blockNumber": "0x0"});
                        receipts.insert(hash.as_str().unwrap().to_string(), json!({"success": true, "actualGasUsed": "0x0", "receipt": named}));
                        break 'sent Ok(hash);
                    }
                    let data = handleOpsCall { ops: vec![packed], beneficiary: BUNDLER_WALLET.parse().unwrap() }.abi_encode();
                    let sent = rpc("eth_sendTransaction", json!([{"from": BUNDLER_WALLET, "to": entry_point, "data": Bytes::from(data).to_string(), "gas": "0x1c9c380"}]));
                    match sent.get("result") {
                        None => Err(sent["error"]["message"].as_str().unwrap_or("handleOps failed").to_string()),
                        Some(tx) => {
                            let mut receipt = Value::Null;
                            for _ in 0..200 {
                                receipt = rpc("eth_getTransactionReceipt", json!([tx]))["result"].clone();
                                if !receipt.is_null() {
                                    break;
                                }
                                std::thread::sleep(Duration::from_millis(50));
                            }
                            let event = receipt["logs"].as_array().into_iter().flatten().find(|l| l["topics"][1] == hash);
                            match (receipt["status"].as_str(), event) {
                                (Some("0x1"), Some(log)) => {
                                    let data = hex::decode(log["data"].as_str().unwrap().trim_start_matches("0x")).unwrap();
                                    receipts.insert(hash.as_str().unwrap().to_string(), json!({
                                        "success": data[63] == 1,
                                        "actualGasUsed": if mode == FakeBundler::OversizedReceipt {
                                            "0x10000000000000000".to_string()
                                        } else {
                                            format!("0x{}", hex::encode(&data[96..128]))
                                        },
                                        "receipt": {
                                            "transactionHash": if mode == FakeBundler::NamesNoTransaction { json!(B256::ZERO) } else { tx.clone() },
                                            "blockNumber": receipt["blockNumber"],
                                        },
                                    }));
                                    // delivered, and said to be refused
                                    if mode == FakeBundler::IncludesAndRefuses {
                                        break 'sent Err("the operation is refused".into());
                                    }
                                    Ok(hash)
                                }
                                _ => Err("handleOps reverted".into()),
                            }
                        }
                    }
                }
                "eth_getUserOperationReceipt" if mode == FakeBundler::SilentReceipt => {
                    // holds the connection and never answers
                    std::thread::sleep(std::time::Duration::from_secs(3600));
                    Ok(Value::Null)
                }
                "eth_getUserOperationReceipt" => Ok(receipts.get(req["params"][0].as_str().unwrap()).cloned().unwrap_or(Value::Null)),
                m => Err(format!("unsupported method {m}")),
            };
            // the operation is delivered, and the bundler's answer does not reach the client
            if req["method"] == "eth_sendUserOperation" && result.is_ok() {
                match mode {
                    FakeBundler::TakesAndDrops | FakeBundler::FeeFloorAndDrops => continue,
                    FakeBundler::TakesAnd502 => {
                        write!(stream, "HTTP/1.1 502 Bad Gateway\r\nContent-Length: 11\r\nConnection: close\r\n\r\nBad Gateway").unwrap();
                        continue;
                    }
                    _ => {}
                }
            }
            let reply = match result {
                Ok(r) => json!({"jsonrpc": "2.0", "id": req["id"], "result": r}),
                Err(e) => json!({"jsonrpc": "2.0", "id": req["id"], "error": {"code": -32500, "message": e}}),
            }
            .to_string();
            write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}", reply.len()).unwrap();
        }
    });
    url
}

impl Chain {
    /// Deploy a WhitelistPaymaster owned by the gas wallet and name it in the
    /// deployments file, as `script/Deploy.s.sol` does.
    fn with_paymaster(&self) -> String {
        let owner = "0xf39Fd6e51aad88F6F4ce6aB8827279cffFb92266"; // the gas wallet (GAS_KEY)
        let mut code = hex::decode(self.code["whitelistPaymasterInitCode"].as_str().unwrap().trim_start_matches("0x")).unwrap();
        code.extend((self.addr("entryPoint").parse::<Address>().unwrap(), owner.parse::<Address>().unwrap()).abi_encode_params());
        let receipt = self.send_from(owner, None, code);
        let paymaster = receipt["contractAddress"].as_str().unwrap().to_string();
        let path = self.dir.join("deployments.json");
        let mut d: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        d["whitelistPaymaster"] = json!(paymaster);
        d["paymasterOwner"] = json!(owner);
        std::fs::write(&path, d.to_string()).unwrap();
        paymaster
    }
}

/// A transaction can be included and still have done nothing: its gas
/// estimate passed and its execution reverted. (Seen on a fork of a chain
/// whose gas rules the node's estimate did not follow: a transfer that
/// creates an account was sent with the gas of a plain one.) The four
/// commands that send a transaction from the gas wallet say so, and do not
/// report it as done.
///
/// The stand-in for such a destination is code that reverts whenever a gas
/// price is paid: a node estimates at no price, and the transaction pays one.
#[test]
fn a_transaction_included_and_reverted_is_not_reported_as_done() {
    // GASPRICE ISZERO PUSH1 08 JUMPI PUSH0 PUSH0 REVERT JUMPDEST STOP
    const REVERTS_WHEN_PAID: &str = "0x3a156008575f5ffd5b00";
    let chain = chain_or_skip!("reverted");
    let (owner, agent) = (key(1), key(2));
    let paymaster = chain.with_paymaster();
    let cfg = chain.config("agent.json", &base_cfg(&owner, &agent, &chain.addr("demoCounter"), far_future(&chain)));
    let init = chain.ok(&["account", "init-data", "--agent", &cfg]);
    let account = init.lines().find_map(|l| l.strip_prefix("account:")).unwrap().trim().to_string();
    let balance = |who: &str| U256::from_str_radix(chain.rpc("eth_getBalance", json!([who, "latest"])).as_str().unwrap().trim_start_matches("0x"), 16).unwrap();

    // the stand-in does what it is here for: an estimate passes, the transaction reverts
    chain.rpc("anvil_setCode", json!([account, REVERTS_WHEN_PAID]));
    let estimate = chain.rpc("eth_estimateGas", json!([{"from": FACILITATOR, "to": account, "value": "0x1"}]));
    assert!(estimate.as_str().is_some(), "no estimate: {estimate}");

    let said = chain.fails(&["account", "fund", "--agent", &cfg, "--wei", "1000"]);
    assert!(said.contains("was included") && said.contains("reverted") && !said.contains("funded"), "{said}");
    assert!(balance(&account).is_zero(), "nothing arrived");

    chain.rpc("anvil_setCode", json!([paymaster, REVERTS_WHEN_PAID]));
    for args in [
        &["paymaster", "deposit", "--agent", &cfg, "--wei", "1000"][..],
        &["paymaster", "stake", "--agent", &cfg, "--wei", "1000"][..],
        &["paymaster", "sponsor", "--agent", &cfg, "--budget", "1000", "--max-per-op", "10"][..],
    ] {
        let said = chain.fails(args);
        assert!(said.contains("was included") && said.contains("reverted"), "{args:?}: {said}");
    }
    assert!(balance(&paymaster).is_zero(), "nothing arrived at the paymaster");
}

/// What the token-paymaster test of #291 calls on its stand-in and the EntryPoint.
mod token_paymaster_291 {
    alloy::sol! {
        function approve(address spender, uint256 amount) external returns (bool);
        function allowance(address owner, address spender) external view returns (uint256);
        function taken(address account) external view returns (uint256);
        function depositTo(address account) external payable;
        function configs(address account, bytes32 id)
            external view returns (uint48 validUntil, uint32 epoch, uint128 maxValuePerOp, uint128 budget, uint128 spent, uint48 validAfter);
    }
}

/// #291: gas in a token, through another party's paymaster
/// (`GAS_TOKEN_PAYMASTER`), against a stand-in that takes its token from the
/// account for gas within the owner's allowance
/// (`contracts/test/TokenPaymasterStandIn.t.sol`). The CLI refuses before
/// signing while the owner has given no allowance, naming the paymaster and
/// the token, and while the mandate does not name the paymaster (#514); the
/// owner's operation and a sponsored one go without it; an agent's operation
/// under a mandate that names it goes with it, with the terms it read (the
/// token, the allowance left, `postOp` gas of the paymaster's
/// `additionalGasCharge` and the CLI's margin), and then the token leaves the
/// account within the allowance while its ether and the mandate's native
/// budget stay as they were. The policy charges the token's limit the most
/// the operation can cost at the mandate's price, which is what the
/// stand-in, at that price, takes.
#[test]
fn a_token_paymaster_takes_the_gas_in_its_token() {
    use token_paymaster_291::*;
    let chain = chain_or_skip!("token-paymaster");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    let account: Address = chain.deploy(&chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until))).parse().unwrap();
    let cfg = chain.config("pinned.json", &Cfg { account: Some(account.to_string()), ..base_cfg(&owner, &agent, &counter, until) });
    let id = B256::right_padding_from(&hex::decode(&base_cfg(&owner, &agent, &counter, until).permission[2..]).unwrap());

    // the stand-in, its deposit at the EntryPoint, and tokens for the account
    let code = hex::decode(chain.code["tokenPaymasterStandInInitCode"].as_str().unwrap().trim_start_matches("0x")).unwrap();
    let pm: Address = chain.send_from(FACILITATOR, None, code)["contractAddress"].as_str().unwrap().parse().unwrap();
    let entry_point = chain.addr("entryPoint");
    let deposit = json!([{"from": FACILITATOR, "to": entry_point, "value": "0xde0b6b3a7640000",
        "data": Bytes::from(depositToCall { account: pm }.abi_encode()).to_string()}]);
    let hash = chain.rpc("eth_sendTransaction", deposit);
    let started = Instant::now();
    while chain.rpc("eth_getTransactionReceipt", json!([hash])).is_null() {
        assert!(started.elapsed() < Duration::from_secs(10), "the deposit was not mined");
        std::thread::sleep(Duration::from_millis(50));
    }
    chain.send_from(FACILITATOR, Some(&pm.to_string()), mintCall { to: account, amount: U256::from(100_000_000u64) }.abi_encode());
    let with_pm = |args: &[&str]| {
        let out = chain.command(args).env("GAS_TOKEN_PAYMASTER", pm.to_string()).output().unwrap();
        (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
    };
    let read = |data: Vec<u8>, to: &str| U256::from_be_slice(&chain.call(to, data));
    let taken = || read(takenCall { account }.abi_encode(), &pm.to_string());
    let tokens = || read(balanceOfCall { account }.abi_encode(), &pm.to_string());
    let block = || chain.rpc("eth_blockNumber", json!([]));

    // no allowance: refused before anything is signed or sent
    let before = block();
    let (ok, said) = with_pm(&["demo", "--agent", &cfg]);
    assert!(!ok, "{said}");
    assert!(said.contains(&format!("the paymaster {pm} takes the token {pm} from the account for gas, through an allowance")), "{said}");
    assert_eq!(block(), before, "nothing was sent");

    // the owner's allowance, in an owner operation: never through the paymaster
    let approve = Bytes::from(approveCall { spender: pm, amount: U256::from(10_000_000u64) }.abi_encode()).to_string();
    let (ok, said) = with_pm(&["op", "send", "--root", "--agent", &cfg, "--target", &pm.to_string(), "--data", &approve]);
    assert!(ok, "{said}");
    assert!(said.contains("gas paid by:    the account\n") && !said.contains("gas in a token"), "{said}");
    assert_eq!(taken(), U256::ZERO);

    // the mandate names no paymaster (#514): the agent's operation through it is refused before signing
    let before = block();
    let (ok, said) = with_pm(&["demo", "--agent", &cfg]);
    assert!(!ok && said.contains(&format!("the mandate does not name the paymaster {pm} (#514)")), "{said}");
    assert_eq!(block(), before, "nothing was sent");
    // the owner names it, billing its own token at one unit per gwei, and the sponsor beside it
    let sponsor = chain.with_paymaster();
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&cfg).unwrap()).unwrap();
    v["policy"]["tokens"] = json!([{"token": pm.to_string(), "maxPerOp": "10000000", "budget": "50000000", "payees": "none"}]);
    v["policy"]["paymasters"] = json!([{"paymaster": pm.to_string(), "token": pm.to_string(), "price": "1000000000"}, {"paymaster": sponsor}]);
    std::fs::write(&cfg, v.to_string()).unwrap();
    let perm = base_cfg(&owner, &agent, &counter, until).permission;
    chain.ok(&["permission", "rotate", "--agent", &cfg, "--old-id", perm]);
    // with the mandate goes the paymaster's allowance, one budget of what it bills (#561), over the owner's own of before
    assert_eq!(read(allowanceCall { owner: account, spender: pm }.abi_encode(), &pm.to_string()), U256::from(50_000_000u64));
    let shown = chain.ok(&["permission", "show", "--agent", &cfg, "--check"]);
    assert!(shown.contains(&format!("  ok paymaster       {pm} chain billing {pm} at 1000000000 per native coin")), "{shown}");
    assert!(shown.to_lowercase().contains(&format!("  ok paymaster       {} chain a sponsor, billing nothing", sponsor.to_lowercase())), "{shown}");

    // an agent's operation: the token pays for the gas, within the allowance
    let ether = chain.rpc("eth_getBalance", json!([account, "latest"]));
    let spent = |c: &Chain| configsCall::abi_decode_returns(&c.call(&chain.addr("agentPolicy"), configsCall { account, id }.abi_encode())).unwrap().spent;
    let (spent_before, tokens_before, count) = (spent(&chain), tokens(), chain.counter());
    let (ok, said) = with_pm(&["demo", "--agent", &cfg]);
    assert!(ok, "{said}");
    assert!(said.contains(&format!("gas in a token: the paymaster {pm} takes {pm} from the account, inside the owner's allowance (50000000 left)")), "{said}");
    assert!(said.contains("gas paid by:    the account, in a token through a paymaster"), "{said}");
    assert_eq!(chain.counter(), count + U256::from(1));
    // the terms the operation carried: the paymaster, its validation gas, and postOp gas of 20,000 and the margin of 15,000
    let tx = &chain.rpc("eth_getBlockByNumber", json!(["latest", true]))["transactions"][0];
    let input = hex::decode(tx["input"].as_str().unwrap().trim_start_matches("0x")).unwrap();
    let sent = handleOpsCall::abi_decode(&input).unwrap();
    let pmd = &sent.ops[0].paymasterAndData;
    assert_eq!(&pmd[..20], pm.as_slice());
    assert_eq!(u128::from_be_bytes(pmd[20..36].try_into().unwrap()), 200_000);
    assert_eq!(u128::from_be_bytes(pmd[36..52].try_into().unwrap()), 35_000);
    // what moved: the token, within the allowance; not the ether, not the native budget
    let took = taken();
    assert!(took > U256::ZERO && took <= U256::from(50_000_000u64), "{took}");
    assert_eq!(tokens_before - tokens(), took);
    assert_eq!(read(allowanceCall { owner: account, spender: pm }.abi_encode(), &pm.to_string()), U256::from(50_000_000u64) - took);
    assert_eq!(chain.rpc("eth_getBalance", json!([account, "latest"])), ether, "the account's ether did not move");
    assert_eq!(spent(&chain), spent_before, "the mandate's native budget does not count gas paid in a token");
    // the policy charged the token the most the operation could cost, at the mandate's price: what the stand-in took
    let limit = mandate_abi::tokenLimitCall::abi_decode_returns(
        &chain.call(&chain.addr("agentPolicy"), mandate_abi::tokenLimitCall { account, id, token: pm }.abi_encode()),
    )
    .unwrap();
    assert_eq!(U256::from(limit.spent), took, "the bill the mandate counted");

    // a sponsored operation: the sponsoring paymaster, not the token one
    chain.ok(&["paymaster", "deposit", "--agent", &cfg, "--wei", "1000000000000000000"]);
    chain.ok(&["paymaster", "sponsor", "--agent", &cfg, "--budget", "100000000000000000", "--max-per-op", "10000000000000000"]);
    let (ok, said) = with_pm(&["demo", "--agent", &cfg, "--sponsored"]);
    assert!(ok, "{said}");
    assert!(said.contains("gas paid by:    paymaster") && !said.contains("gas in a token"), "{said}");
    assert_eq!(taken(), took, "the token paymaster took nothing more");
}

/// #561: what a named paymaster takes goes through the owner's allowance and
/// not through the policy, so the allowance follows the mandate. It comes
/// with it, one budget of the token the paymaster bills; `permission
/// allowance` gives it again; a rotation away and a revoke take it back, the
/// old mandate's paymasters read from the transaction that installed it.
/// Where the node does not serve that, both are refused (AK8-07 of the
/// eighth audit, #566): `--from-block` finds the install in the logs, and
/// `--leave-unread-allowances` is the owner's word to go on with the
/// configs at hand. A sponsor, for which nothing is charged, is left with
/// none.
#[test]
fn a_paymasters_allowance_comes_and_goes_with_its_mandate() {
    use token_paymaster_291::*;
    let chain = chain_or_skip!("paymaster-allowance");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    let first = || base_cfg(&owner, &agent, &counter, until);
    let account: Address = chain.deploy(&chain.config("agent.json", &first())).parse().unwrap();
    let fixture: Value = serde_json::from_str(
        &std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/trading-code.json")).unwrap(),
    )
    .unwrap();
    let deployed = chain.send_from(FACILITATOR, None, hex::decode(fixture["mockTokenInitCode"].as_str().unwrap().trim_start_matches("0x")).unwrap());
    let usd = deployed["contractAddress"].as_str().unwrap().to_string();
    // two addresses that only have to hold an allowance: neither is asked for anything here
    let (biller, sponsor) = (Address::repeat_byte(0xb1), Address::repeat_byte(0x50));
    let left = |spender: Address| U256::from_be_slice(&chain.call(&usd, allowanceCall { owner: account, spender }.abi_encode()));
    let budget = U256::from(8_000_000u64);
    // the mandate over USDC with the paymasters `named`, in the one config file, edited in place
    let write = |named: Value| {
        let cfg = chain.config("pinned.json", &Cfg { account: Some(account.to_string()), ..first() });
        let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&cfg).unwrap()).unwrap();
        v["policy"]["tokens"] = json!([{"token": usd, "maxPerOp": "5000000", "budget": budget.to_string(), "payees": "none"}]);
        v["policy"]["paymasters"] = named;
        std::fs::write(&cfg, v.to_string()).unwrap();
        cfg
    };
    let bills = json!({"paymaster": biller.to_string(), "token": usd, "price": "1000000000"});
    let rotate = |cfg: &str| {
        let out = chain.cli(&["permission", "rotate", "--agent", cfg, "--old-id", first().permission]);
        let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert!(out.status.success(), "{said}");
        said
    };
    let approve = |cfg: &str, spender: Address, amount: u64| {
        let data = Bytes::from(approveCall { spender, amount: U256::from(amount) }.abi_encode()).to_string();
        chain.ok(&["op", "send", "--root", "--agent", cfg, "--target", &usd, "--data", &data]);
        assert_eq!(left(spender), U256::from(amount));
    };

    // with no such paymaster there is nothing to give
    let cfg = write(json!([{"paymaster": sponsor.to_string()}]));
    let out = chain.cli(&["permission", "allowance", "--agent", &cfg]);
    assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("no paymaster that bills a token"), "{out:?}");

    // the mandate installs with one budget for the biller, and takes from the sponsor what it held
    approve(&cfg, sponsor, 7);
    let cfg = write(json!([bills, {"paymaster": sponsor.to_string()}]));
    let said = rotate(&cfg);
    assert!(said.contains(&format!("the sponsor {sponsor} holds an allowance of 7 of")), "{said}");
    assert_eq!((left(biller), left(sponsor)), (budget, U256::ZERO));

    // used up, it is given again: one budget, whatever was left
    for before in [3, 90_000_000] {
        approve(&cfg, biller, before);
        chain.ok(&["permission", "allowance", "--agent", &cfg]);
        assert_eq!(left(biller), budget);
    }

    // a rotation in place that makes the biller a sponsor, then one that names nobody: no config at hand
    // says what the old mandate named, the chain does. The second takes back what the owner gave by hand
    let cfg = write(json!([{"paymaster": biller.to_string()}]));
    rotate(&cfg);
    assert_eq!(left(biller), U256::ZERO);
    approve(&cfg, biller, 9);
    let cfg = write(json!([]));
    rotate(&cfg);
    assert_eq!(left(biller), U256::ZERO);

    // a revoke takes it back too, with a config that no longer names the paymaster
    let named = write(json!([bills]));
    rotate(&named);
    assert_eq!(left(biller), budget);
    let bare = write(json!([]));
    let through = |node: &str, args: &[&str]| {
        let out = chain.output_through(node, args);
        (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
    };
    // the mandate's installation as the policy holds it: (its last second, the uninstalls of its id so far)
    let id = B256::right_padding_from(&hex::decode(&first().permission[2..]).unwrap());
    let installation = || {
        let c = configsCall::abi_decode_returns(&chain.call(&chain.addr("agentPolicy"), configsCall { account, id }.abi_encode())).unwrap();
        (c.validUntil, c.epoch)
    };
    let standing = installation();
    assert!(!standing.0.is_zero(), "installed");
    let revoke = ["permission", "revoke", "--id", first().permission, "--agent", &bare];
    let rotate_away = ["permission", "rotate", "--agent", &bare, "--old-id", first().permission];

    // AK8-07: the mandate's paymasters are in the transaction that installed it and nowhere else on chain.
    // Where the node does not serve that transaction, the config at hand names none, and a removal that
    // went on would leave the biller its allowance, past the mandate. A revocation and a rotation are
    // both refused there, with the two ways on, and nothing is sent
    let forgets = node_with(&chain, |request| (request["method"] == "eth_getTransactionByHash").then(|| json!({"result": null})));
    for removal in [&revoke[..], &rotate_away[..]] {
        let (ok, said) = through(&forgets, removal);
        assert!(!ok && said.contains("and nowhere else on chain") && said.contains("Nothing is sent"), "{said}");
        assert!(said.contains("--from-block") && said.contains("--leave-unread-allowances"), "{said}");
        assert!(said.contains("name the paymasters of their own mandates (none)"), "{said}");
        assert_eq!((left(biller), installation()), (budget, standing), "the mandate and the allowance stand: {said}");
    }
    // the owner's word to go on: the configs at hand are looked at, and what is left standing is said
    let (ok, said) = through(&forgets, &[&revoke[..], &["--leave-unread-allowances", "--dry-run"]].concat());
    assert!(ok && said.contains("could not be read from its install") && said.contains("the paymasters the configs at hand name: none"), "{said}");
    assert!(said.contains("to another paymaster is left standing (--leave-unread-allowances)"), "{said}");
    // and it changes nothing where the install is read: the biller's allowance is in the batch all the same
    let whole = chain.ok(&[&revoke[..], &["--dry-run"]].concat());
    assert_eq!(chain.ok(&[&revoke[..], &["--leave-unread-allowances", "--dry-run"]].concat()), whole);
    let zeroed = hex::encode(approveCall { spender: biller, amount: U256::ZERO }.abi_encode());
    assert!(whole.contains(&zeroed), "{whole}");

    // a node that serves no earlier state: the install's block is not found from it, the removal is
    // refused the same way, and `--from-block` finds the install in the policy's logs
    let recent = node_with(&chain, |request| {
        (request["method"] == "eth_call" && request["params"][1].as_str().is_some_and(|block| block.starts_with("0x")))
            .then(|| json!({"error": {"code": -32000, "message": "missing trie node"}}))
    });
    let (ok, said) = through(&recent, &[&revoke[..], &["--dry-run"]].concat());
    assert!(!ok && said.contains("and nowhere else on chain") && said.contains("the RPC did not answer for block"), "{said}");
    let (ok, said) = through(&recent, &[&revoke[..], &["--from-block", "0", "--dry-run"]].concat());
    assert!(ok, "{said}");
    assert_eq!(said, whole, "the batch a node with the chain's earlier state gives");
    let (ok, said) = through(&recent, &[&rotate_away[..], &["--from-block", "0", "--dry-run"]].concat());
    assert!(ok && said.contains(&zeroed), "{said}");
    assert_eq!((left(biller), installation()), (budget, standing));

    chain.ok(&revoke);
    assert_eq!(left(biller), U256::ZERO);
    assert_eq!(installation(), (alloy::primitives::aliases::U48::ZERO, standing.1 + 1), "uninstalled");

    // `permission add` gives it as a rotation does
    let named = write(json!([bills]));
    chain.ok(&["permission", "add", "--agent", &named]);
    assert_eq!(left(biller), budget);
}

/// AK8-13 of the eighth audit (#566): an account created with its first
/// mandate holds none of the allowances that mandate comes with. Its
/// creation cannot give one: in an operation that creates the account an
/// `approve` would run in validation and write the spender's slot, which
/// ERC-7562 refuses. So the CLI says which are owed, each with the one
/// budget `permission allowance` sets, wherever the account is created
/// (`account init-data`, `account create`, the agent's operation that
/// creates it), and `health` holds the same against the mandate until the
/// owner has given them. After that step the agent's operation paid in the
/// token runs. A config with venues the CLI takes only with its account
/// pinned, where `permission add` gives the allowance; `health` holds a
/// venue's allowance of zero the same way.
#[test]
fn an_account_created_with_its_mandate_is_told_the_allowances_it_lacks() {
    use token_paymaster_291::*;
    let chain = chain_or_skip!("first-allowance");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    // the stand-in paymaster, which bills its own token, with its deposit at the EntryPoint
    let code = hex::decode(chain.code["tokenPaymasterStandInInitCode"].as_str().unwrap().trim_start_matches("0x")).unwrap();
    let pm: Address = chain.send_from(FACILITATOR, None, code)["contractAddress"].as_str().unwrap().parse().unwrap();
    let deposit = json!([{"from": FACILITATOR, "to": chain.addr("entryPoint"), "value": "0xde0b6b3a7640000",
        "data": Bytes::from(depositToCall { account: pm }.abi_encode()).to_string()}]);
    let hash = chain.rpc("eth_sendTransaction", deposit);
    let started = Instant::now();
    while chain.rpc("eth_getTransactionReceipt", json!([hash])).is_null() {
        assert!(started.elapsed() < Duration::from_secs(10), "the deposit was not mined");
        std::thread::sleep(Duration::from_millis(50));
    }
    // two accounts, each created with a first mandate that names the paymaster: `salt` tells them apart
    let with_mandate = |name: &str, salt: &str| {
        let cfg = chain.config(name, &base_cfg(&owner, &agent, &counter, until));
        let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&cfg).unwrap()).unwrap();
        v["salt"] = json!(salt);
        v["policy"]["tokens"] = json!([{"token": pm.to_string(), "maxPerOp": "10000000", "budget": "50000000", "payees": "none"}]);
        v["policy"]["paymasters"] = json!([{"paymaster": pm.to_string(), "token": pm.to_string(), "price": "1000000000"}]);
        std::fs::write(&cfg, v.to_string()).unwrap();
        cfg
    };
    let owed = format!(
        "the paymaster {pm} may take 0 of {pm}; one budget is 50000000. An account's creation gives no allowance: the owner gives it \
         with `permission allowance`"
    );
    let said_of = |out: Output| (out.status.code(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)));
    let with_pm = |args: &[&str]| said_of(chain.command(args).env("GAS_TOKEN_PAYMASTER", pm.to_string()).output().unwrap());
    let left = |account: &str| {
        let owner: Address = account.parse().unwrap();
        U256::from_be_slice(&chain.call(&pm.to_string(), allowanceCall { owner, spender: pm }.abi_encode()))
    };
    let address = |cfg: &str| {
        let init = chain.ok(&["account", "init-data", "--agent", cfg]);
        // said before there is an account at all, beside the data that creates it
        assert!(init.contains(&format!("allowance: {owed}\n")), "{init}");
        init.lines().find_map(|l| l.strip_prefix("account:")).unwrap().trim().to_string()
    };

    // created by the agent's first operation: said with it, and the creation gave none
    let first = with_mandate("first.json", "0x01");
    let account = address(&first);
    chain.ok(&["account", "fund", "--agent", &first, "--wei", "1000000000000000000"]);
    let (code, said) = said_of(chain.cli(&["demo", "--agent", &first]));
    assert!(code == Some(0) && said.contains(&format!("allowances:     {owed}\n")), "{said}");
    assert!(chain.rpc("eth_getCode", json!([account, "latest"])).as_str().unwrap().len() > 2, "created");
    assert_eq!(left(&account), U256::ZERO);
    // once it exists, an operation says nothing of it: `health` does, and the refusal below
    let (_, said) = said_of(chain.cli(&["demo", "--agent", &first]));
    assert!(!said.contains("allowances:"), "{said}");

    // `health`: the mandate is whole and the agent is still refused at the paymaster, which is a finding
    let alarm = format!("ALARM   allowance  the paymaster {pm} may take 0 of {pm}; one budget is 50000000. The agent is refused there until the owner gives it: `permission allowance`");
    let (code, said) = said_of(chain.cli(&["health", "--agent", &first]));
    assert!(code == Some(2) && said.contains(&alarm) && said.contains("ok      mandate    installed"), "{said}");
    // the agent's operation paid in the token: refused before signing, the step named
    chain.send_from(FACILITATOR, Some(&pm.to_string()), mintCall { to: account.parse().unwrap(), amount: U256::from(100_000_000u64) }.abi_encode());
    let (code, said) = with_pm(&["demo", "--agent", &first]);
    assert!(code != Some(0) && said.contains("the owner has given it none, or it is used up: `permission allowance` gives it one budget"), "{said}");

    // the owner's step, a copy of the line: one budget. Then `health` has nothing on it and the operation runs
    chain.ok(&["permission", "allowance", "--agent", &first]);
    assert_eq!(left(&account), U256::from(50_000_000u64));
    let (code, said) = said_of(chain.cli(&["health", "--agent", &first]));
    assert!(!said.contains("ALARM   allowance") && said.contains("ok      allowance  1 given"), "{code:?} {said}");
    let count = chain.counter();
    let (code, said) = with_pm(&["demo", "--agent", &first]);
    assert!(code == Some(0) && said.contains("gas paid by:    the account, in a token through a paymaster"), "{said}");
    assert_eq!(chain.counter(), count + U256::from(1));

    // created by `account create`, the gas wallet's plain call: said there too
    let second = with_mandate("second.json", "0x02");
    let other = address(&second);
    assert_ne!(other, account);
    let (code, said) = said_of(chain.cli(&["account", "create", "--agent", &second]));
    assert!(code == Some(0) && said.contains(&format!("created {other}")) && said.contains(&format!("allowances:     {owed}\n")), "{said}");
    assert_eq!(left(&other), U256::ZERO);

    // a venue's allowance. The CLI takes a config with venues only with its account pinned, where
    // `permission add` gives the allowance. `health` holds a venue's allowance of zero the same
    // way: here a settlement stand-in, under a venue of kind `cowswap`
    let fixture: Value = serde_json::from_str(
        &std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/trading-code.json")).unwrap(),
    )
    .unwrap();
    let deploy = |name: &str, args: Vec<u8>| {
        let mut code = hex::decode(fixture[name].as_str().unwrap().trim_start_matches("0x")).unwrap();
        code.extend(args);
        chain.send_from(FACILITATOR, None, code)["contractAddress"].as_str().unwrap().to_string()
    };
    let (sold, bought, pool) = (deploy("mockTokenInitCode", vec![]), deploy("mockTokenInitCode", vec![]), deploy("settlementInitCode", vec![]));
    let (sold_a, pool_a): (Address, Address) = (sold.parse().unwrap(), pool.parse().unwrap());
    let decoder = deploy("cowSwapDecoderInitCode", pool_a.abi_encode());
    let decoder_code = chain.rpc("eth_getCode", json!([decoder, "latest"]));
    let decoder_hash = alloy::primitives::keccak256(hex::decode(decoder_code.as_str().unwrap().trim_start_matches("0x")).unwrap());
    let policy = chain.addr("agentPolicy");
    let with_venue = |name: &str, account: Option<String>| {
        let cfg = chain.config(
            name,
            &Cfg {
                permission: "0x76656e31",
                allow: vec![(counter.clone(), INCREMENT), (policy.clone(), ORDER_REGISTER)],
                account,
                tokens: json!([{"token": sold, "maxPerOp": "200000000", "budget": "300000000", "payees": "none"}]),
                ..base_cfg(&owner, &agent, &counter, until)
            },
        );
        let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&cfg).unwrap()).unwrap();
        v["policy"]["period"] = json!(30 * 86_400);
        v["policy"]["venues"] = json!([{
            "kind": "cowswap", "decoder": decoder, "codeHash": decoder_hash.to_string(),
            "appData": format!("0x{}", "00".repeat(32)), "maxLife": 1800,
            "pairs": [{"sellToken": sold, "buyToken": bought, "minBuy": "200000000000000", "perSell": "1000000"}],
        }]);
        std::fs::write(&cfg, v.to_string()).unwrap();
        cfg
    };
    let (code, said) = said_of(chain.cli(&["account", "init-data", "--agent", &with_venue("venue-new.json", None)]));
    assert!(code != Some(0) && said.contains("a mandate with venues goes to an existing account"), "{said}");
    let venue = with_venue("venue.json", Some(account.clone()));
    chain.ok(&["permission", "add", "--agent", &venue]);
    let (_, said) = said_of(chain.cli(&["health", "--agent", &venue]));
    assert!(!said.contains("ALARM   allowance") && said.contains("ok      allowance  1 given"), "{said}");
    // used up, or taken back: here the owner sets it to zero
    let none = Bytes::from(approveCall { spender: pool_a, amount: U256::ZERO }.abi_encode()).to_string();
    chain.ok(&["op", "send", "--root", "--agent", &venue, "--target", &sold, "--data", &none]);
    let (code, said) = said_of(chain.cli(&["health", "--agent", &venue]));
    let at_venue = format!("ALARM   allowance  the venue's spender {pool_a} may take 0 of {sold_a}; one budget is 300000000. The agent is refused there");
    assert!(code == Some(2) && said.contains(&at_venue), "{said}");

    // a mandate that comes with no allowance says nothing, at its creation or in `health`
    let plain = chain.config("plain.json", &base_cfg(&owner, &agent, &counter, until));
    let init = chain.ok(&["account", "init-data", "--agent", &plain]);
    assert!(!init.contains("allowance"), "{init}");
    chain.deploy(&plain);
    let (_, said) = said_of(chain.cli(&["health", "--agent", &plain]));
    assert!(!said.contains("allowance"), "{said}");

    // a mandate that is revoked: its allowance is taken back with it, and `health` says the
    // mandate is not there, with no word to give an allowance to a paymaster it no longer names
    chain.ok(&["permission", "revoke", "--agent", &first, "--id", base_cfg(&owner, &agent, &counter, until).permission]);
    assert_eq!(left(&account), U256::ZERO);
    let (code, said) = said_of(chain.cli(&["health", "--agent", &first]));
    assert!(code == Some(2) && said.contains("ALARM   mandate") && !said.contains("allowance"), "{said}");
}

/// An account with no ETH at all: deployed and run on the paymaster's
/// deposit; then operations delivered through an ERC-4337 bundler, sponsored
/// and not.
#[test]
fn sponsored_and_bundled() {
    let chain = chain_or_skip!("bundled");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    let sponsor = chain.with_paymaster();
    let cfg = chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until));
    // the mandate names the sponsor it accepts (#514): the account's first one, in its initCode
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&cfg).unwrap()).unwrap();
    v["policy"]["paymasters"] = json!([{"paymaster": sponsor}]);
    std::fs::write(&cfg, v.to_string()).unwrap();

    chain.ok(&["paymaster", "deposit", "--agent", &cfg, "--wei", "1000000000000000000"]);
    chain.ok(&["paymaster", "stake", "--agent", &cfg, "--wei", "100000000000000000"]);
    chain.ok(&["paymaster", "sponsor", "--agent", &cfg, "--budget", "100000000000000000", "--max-per-op", "10000000000000000"]);
    // no `account fund`: the paymaster pays for the deployment and the call
    let before = chain.counter();
    let self_bundled = chain.ok(&["demo", "--agent", &cfg, "--sponsored"]);
    assert!(self_bundled.contains("gas paid by:    paymaster"), "{self_bundled}");
    assert_eq!(chain.counter(), before + U256::from(1));
    let status = chain.ok(&["account", "status", "--agent", &cfg]);
    assert!(status.contains("deployed"), "{status}");
    // #405: which node answered, and that it is on this machine (the chain's id alone is the
    // public network's on a fork); and where an operation's gas comes from
    let node = status.lines().find(|l| l.starts_with("node:")).unwrap_or_else(|| panic!("{status}"));
    assert!(node.contains("anvil/") && node.contains("(at 127.0.0.1:") && node.contains("on this machine"), "{status}");
    assert!(!node.contains("http"), "the RPC's URL is not printed: {status}");
    assert!(status.contains("takes its gas from the deposit at the EntryPoint, not from the balance"), "{status}");
    // the chain by its name as well, and the kind of each key: a reader who never opens the config
    // sees that these are test keys
    assert!(status.contains("chain:          31337 (a local test chain)"), "{status}");
    assert!(status.contains("agent key:      software (written in the config itself: insecure, tests only)"), "{status}");
    assert!(status.contains("owner key:      software"), "{status}");
    assert!(!status.contains("recovery key:"), "the config names no recovery key: {status}");

    // through a bundler: sponsored, then paid by the account
    let bundler = fake_bundler(chain.url.clone(), chain.addr("entryPoint"));
    let via = chain.ok(&["demo", "--agent", &cfg, "--sponsored", "--bundler", &bundler]);
    assert!(via.contains("bundler accepted"), "{via}");
    // priced by the bundler, estimated with a placeholder, signed once
    assert!(via.contains("gas prices:     from the bundler"), "{via}");
    assert!(via.contains("+20% margin"), "{via}");
    assert!(!via.contains("signing once more"), "{via}");
    assert_eq!(chain.counter(), before + U256::from(2));
    chain.ok(&["account", "fund", "--agent", &cfg, "--wei", "100000000000000000"]);
    chain.ok(&["demo", "--agent", &cfg, "--bundler", &bundler]);
    assert_eq!(chain.counter(), before + U256::from(3));
    // a bundler that publishes no prices and enforces a priority-fee floor at
    // submission: the operation is repriced, signed once more and accepted
    let strict = fake_bundler_with(chain.url.clone(), chain.addr("entryPoint"), FakeBundler::FeeFloor);
    let repriced = chain.ok(&["demo", "--agent", &cfg, "--bundler", &strict]);
    assert!(repriced.contains("repricing and signing once more"), "{repriced}");
    assert!(repriced.contains("bundler accepted"), "{repriced}");
    assert_eq!(chain.counter(), before + U256::from(4));
    // a refused operation through the bundler is reported, not swallowed
    let refused = chain.fails(&["op", "send", "--agent", &cfg, "--bundler", &bundler, "--target", "0x000000000000000000000000000000000000dEaD", "--wei", "1"]);
    assert!(!refused.is_empty());

    // A hostile or broken bundler (issues #148, #150): a figure past the
    // CLI's bound is refused before anything is signed or sent, and a value
    // wider than 128 bits is an error, not a panic.
    for (mode, expected) in [
        (FakeBundler::InflatedPreVerification, "the bundler's preVerificationGas 50000000 is above"),
        (FakeBundler::Overpriced, "the bundler's maxPriorityFeePerGas"),
        (FakeBundler::OverpricedFloor, "the bundler's maxPriorityFeePerGas floor 1000000000000000000000000000 is above"),
        (FakeBundler::Oversized, "the bundler's verificationGasLimit 340282366920938463463374607431768211456 is above"),
    ] {
        let hostile = fake_bundler_with(chain.url.clone(), chain.addr("entryPoint"), mode);
        let said = chain.fails(&["demo", "--agent", &cfg, "--bundler", &hostile]);
        assert!(said.contains(expected) && said.contains("refusing to sign it"), "{said}");
        assert!(!said.contains("panicked") && !said.contains("bundler accepted"), "{said}");
    }
    assert_eq!(chain.counter(), before + U256::from(4));
    // A receipt with a figure the bundler cannot have: none of its figures is read (AK8-06).
    // The bundler names the transaction, and the outcome, the block and the gas are the
    // chain's own: the operation ran, and the CLI says so, with the EntryPoint's gas figure
    let broken = fake_bundler_with(chain.url.clone(), chain.addr("entryPoint"), FakeBundler::OversizedReceipt);
    let said = chain.ok(&["demo", "--agent", &cfg, "--bundler", &broken]);
    assert!(!said.contains("18446744073709551616") && !said.contains("panicked"), "{said}");
    let included = said.lines().find(|l| l.starts_with("included: tx ")).unwrap_or_else(|| panic!("{said}"));
    let tx = included.split_whitespace().nth(2).unwrap();
    let receipt = chain.rpc("eth_getTransactionReceipt", json!([tx]));
    let block = u64::from_str_radix(receipt["blockNumber"].as_str().unwrap().trim_start_matches("0x"), 16).unwrap();
    assert!(included.contains(&format!("(block {block}, ")), "the chain's block: {included}");
    assert_eq!(chain.counter(), before + U256::from(5));
    // a transaction the chain does not have, named for an operation that was delivered: asked
    // for again and never found, so the operation is not called included, and not refused
    // either. It may still be included, and here it was: a retry under its nonce is refused
    let nowhere = fake_bundler_with(chain.url.clone(), chain.addr("entryPoint"), FakeBundler::NamesNoTransaction);
    let said = chain.fails(&["demo", "--agent", &cfg, "--bundler", &nowhere]);
    assert!(said.contains("the chain's node has no receipt of that transaction") && said.contains("it may still be included"), "{said}");
    assert!(!said.contains("included: tx"), "{said}");
    assert_eq!(chain.counter(), before + U256::from(6));

    // the owner delists the account: no more sponsorship
    chain.ok(&["paymaster", "sponsor", "--agent", &cfg, "--revoke"]);
    chain.fails(&["demo", "--agent", &cfg, "--sponsored"]);

    // An honest bundler whose fixed floor is far above the chain's fee (issue
    // #239): refused by default, the refusal naming the config field; taken
    // for the agent's operations once bundlerFeeFloorWei allows that fee.
    let fixed = fake_bundler_with(chain.url.clone(), chain.addr("entryPoint"), FakeBundler::FixedFloor);
    let said = chain.fails(&["demo", "--agent", &cfg, "--bundler", &fixed]);
    assert!(said.contains("times the node's maxFeePerGas: refusing to sign it") && said.contains("bundlerFeeFloorWei"), "{said}");
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&cfg).unwrap()).unwrap();
    v["bundlerFeeFloorWei"] = json!(1_000_000_000_000u64);
    let floored = cfg.replace("agent.json", "agent-fee-floor.json");
    std::fs::write(&floored, serde_json::to_string_pretty(&v).unwrap()).unwrap();
    chain.ok(&["account", "fund", "--agent", &floored, "--wei", "100000000000000000"]);
    let at = chain.counter();
    let taken = chain.ok(&["demo", "--agent", &floored, "--bundler", &fixed]);
    assert!(taken.contains("bundlerFeeFloorWei in the agent config") && taken.contains("bundler accepted"), "{taken}");
    assert_eq!(chain.counter(), at + U256::from(1));
    // A bundler that publishes no prices and names its high floor only when it
    // refuses: without the floor the repriced fee is refused; with it the
    // operation is repriced up to the floor, and the lifted bound is said there
    // too (#275's review). Ten empty blocks first leave no tip in the fee history the CLI
    // prices from, so the node's maxPriorityFeePerGas is 1 wei, as on the run of #509,
    // where a floor of fifty times that was under the bound and the operation went through
    chain.rpc("anvil_mine", json!(["0xa"]));
    let named = fake_bundler_with(chain.url.clone(), chain.addr("entryPoint"), FakeBundler::HighFeeFloor);
    let said = chain.fails(&["demo", "--agent", &cfg, "--bundler", &named]);
    assert!(said.contains("the bundler's maxPriorityFeePerGas floor") && said.contains("refusing to sign it"), "{said}");
    let named = fake_bundler_with(chain.url.clone(), chain.addr("entryPoint"), FakeBundler::HighFeeFloor);
    let repriced = chain.ok(&["demo", "--agent", &floored, "--bundler", &named]);
    assert!(repriced.contains("bundlerFeeFloorWei in the agent config"), "{repriced}");
    assert!(repriced.contains("repricing and signing once more") && repriced.contains("bundler accepted"), "{repriced}");
    assert_eq!(chain.counter(), at + U256::from(2));
    // Sponsored by a paymaster: its deposit pays, which the budget does not
    // bound, so the floor does not apply and the node's bound holds
    chain.ok(&["paymaster", "sponsor", "--agent", &cfg, "--budget", "100000000000000000", "--max-per-op", "10000000000000000"]);
    let said = chain.fails(&["demo", "--agent", &floored, "--sponsored", "--bundler", &fixed]);
    assert!(said.contains("times the node's maxFeePerGas: refusing to sign it"), "{said}");
    assert!(!said.contains("fees are taken up to"), "{said}");
    assert_eq!(chain.counter(), at + U256::from(2));
}

// ---------------------------------------------------------------- Safe

const SAFE_EXEC: &str = "0x6a761202";
const MULTISEND: &str = "0x8d80ff0a";

/// `Safe.execTransaction` with a pre-validated signature from `owner` (r =
/// owner, s = 0, v = 1: valid because the owner itself is msg.sender).
fn exec(owner: &str, to: &str, data: Vec<u8>, operation: u8) -> String {
    let owner: Address = owner.parse().unwrap();
    let mut sig = vec![0u8; 12];
    sig.extend(owner.as_slice());
    sig.extend([0u8; 32]);
    sig.push(1);
    let call = execTransactionCall {
        to: to.parse().unwrap(), value: U256::ZERO, data: data.into(), operation,
        safeTxGas: U256::ZERO, baseGas: U256::ZERO, gasPrice: U256::ZERO,
        gasToken: Address::ZERO, refundReceiver: Address::ZERO, signatures: sig.into(),
    };
    Bytes::from(call.abi_encode()).to_string()
}

/// The agent drives a Safe its Kernel owns: every Safe transaction is paired
/// with an on-chain Safe-nonce assertion, the inner call is judged by the
/// mandate, and a replay or a self-administration attempt goes nowhere.
#[test]
fn safe_guarded() {
    let chain = chain_or_skip!("safe");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    let account = chain.deploy(&chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until)));

    // a Safe v1.3.0 owned by the Kernel alone
    let setup = setupCall {
        _owners: vec![account.parse().unwrap()], _threshold: U256::from(1), to: Address::ZERO, data: Bytes::new(),
        fallbackHandler: Address::ZERO, paymentToken: Address::ZERO, payment: U256::ZERO, paymentReceiver: Address::ZERO,
    }
    .abi_encode();
    let created = chain.send_from(
        FACILITATOR,
        Some(&chain.addr("safeProxyFactory")),
        createProxyWithNonceCall { _singleton: chain.addr("safeSingletonL2").parse().unwrap(), initializer: setup.into(), saltNonce: U256::from(7) }.abi_encode(),
    );
    let log = created["logs"].as_array().unwrap().iter().find(|l| l["address"].as_str().unwrap().eq_ignore_ascii_case(&chain.addr("safeProxyFactory"))).unwrap();
    let safe = format!("0x{}", &log["data"].as_str().unwrap()[26..66]);
    let owners = chain.call(&safe, getOwnersCall {}.abi_encode());
    assert!(hex::encode(&owners).contains(&account[2..].to_lowercase()), "the Kernel owns the Safe");

    // the owner adds a permission that may drive the Safe
    let multisend = chain.addr("multiSendCallOnly");
    let cfg = chain.config(
        "safe.json",
        &Cfg {
            permission: "0x73616631", account: Some(account.clone()),
            allow: vec![(safe.clone(), SAFE_EXEC), (counter.clone(), INCREMENT), (multisend.clone(), MULTISEND)],
            ..base_cfg(&owner, &agent, &counter, until)
        },
    );
    chain.ok(&["permission", "add", "--agent", &cfg]);

    let increment = hex::decode(&INCREMENT[2..]).unwrap();
    let once = exec(&account, &counter, increment.clone(), 0);
    let before = chain.counter();
    chain.ok(&["op", "send", "--agent", &cfg, "--target", &safe, "--data", &once, "--safe-nonce", "0"]);
    assert_eq!(chain.counter(), before + U256::from(1));

    // a replay of the same Safe transaction cannot run again
    chain.fails(&["op", "send", "--agent", &cfg, "--target", &safe, "--data", &once, "--safe-nonce", "0"]);
    assert_eq!(chain.counter(), before + U256::from(1));
    // and a Safe transaction without its nonce assertion is not even sent
    let bare = chain.fails(&["op", "send", "--agent", &cfg, "--target", &safe, "--data", &once]);
    assert!(bare.contains("--safe-nonce"), "{bare}");

    // the Safe adding an owner: refused by the mandate, the owners stay
    let add_owner = exec(&account, &safe, addOwnerWithThresholdCall { owner: PAYEE.parse().unwrap(), _threshold: U256::from(1) }.abi_encode(), 0);
    let refused = chain.fails(&["op", "send", "--agent", &cfg, "--target", &safe, "--data", &add_owner, "--safe-nonce", "1"]);
    assert!(refused.contains("3e4983f6") || refused.to_lowercase().contains("policy"), "{refused}");
    assert_eq!(chain.call(&safe, getOwnersCall {}.abi_encode()), owners);

    // a MultiSendCallOnly batch of two allowed calls (DELEGATECALL into the batcher)
    let mut legs = Vec::new();
    for _ in 0..2 {
        legs.push(0u8);
        legs.extend(counter.parse::<Address>().unwrap().as_slice());
        legs.extend([0u8; 32]);
        legs.extend(U256::from(increment.len()).to_be_bytes::<32>());
        legs.extend(&increment);
    }
    let batch = exec(&account, &multisend, multiSendCall { transactions: legs.into() }.abi_encode(), 1);
    chain.ok(&["op", "send", "--agent", &cfg, "--target", &safe, "--data", &batch, "--safe-nonce", "1"]);
    assert_eq!(chain.counter(), before + U256::from(3));
    assert_eq!(U256::from_be_slice(&chain.call(&safe, nonceCall {}.abi_encode())), U256::from(2));

    // `permission review` reads the calls inside the Safe transactions as the pinned judge reads
    // them: this permission never calls the counter or the batcher itself, and both are used
    let review = chain.ok(&["permission", "review", "--agent", &cfg]).to_lowercase();
    for (target, selector) in [(&safe, SAFE_EXEC), (&counter, INCREMENT), (&multisend, MULTISEND)] {
        assert!(review.contains(&format!("  used          allow  {} {selector}", target.to_lowercase())), "{target} {selector}:\n{review}");
    }
    assert!(!review.contains("not read:"), "every Safe transaction read:\n{review}");

    // #251, decision 2: the owner pauses the mandate's Safe judge. The agent's
    // Safe transactions are refused, its plain calls run, `permission show`
    // says what is paused
    let judge = chain.addr("safeShapes");
    let not_a_module = chain.fails(&["permission", "pause", "--agent", &cfg, "--module", &counter]);
    assert!(not_a_module.contains("none of the mandate's"), "{not_a_module}");
    chain.ok(&["permission", "pause", "--agent", &cfg, "--module", &judge]);
    chain.fails(&["op", "send", "--agent", &cfg, "--target", &safe, "--data", &once, "--safe-nonce", "2"]);
    // `health` says so while it lasts: the agent is refused there (AK8-05)
    let (code, said) = health_of(&chain, &cfg);
    assert_eq!(code, Some(2), "{said}");
    assert!(said.contains("ALARM   mandate    1 module(s) of it paused") && said.contains("PAUSE module"), "{said}");
    assert_eq!(chain.counter(), before + U256::from(3));
    chain.ok(&["op", "send", "--agent", &cfg, "--target", &counter, "--data", INCREMENT]);
    assert_eq!(chain.counter(), before + U256::from(4));
    let shown = chain.ok(&["permission", "show", "--agent", &cfg]);
    assert!(shown.contains("PAUSE module") && shown.to_lowercase().contains(&judge.to_lowercase()), "{shown}");
    assert!(shown.contains("(paused by the owner: the guardian cannot lift it)"), "who paused (#264): {shown}");

    // the owner names a guardian; the guardian's lift, from its own address,
    // leaves the owner's pause standing; the owner lifts it
    chain.ok(&["permission", "guardian", "--agent", &cfg, "--guardian", FACILITATOR]);
    let shown = chain.ok(&["permission", "show", "--agent", &cfg]);
    assert!(shown.contains(&format!("guardian        {FACILITATOR}")), "{shown}");
    let lift = pauseCall {
        account: account.parse().unwrap(),
        id: B256::right_padding_from(b"saf1"),
        module: judge.parse().unwrap(),
        paused: false,
    };
    chain.send_from(FACILITATOR, Some(&chain.addr("agentPolicy")), lift.abi_encode());
    let shown = chain.ok(&["permission", "show", "--agent", &cfg]);
    assert!(shown.contains("PAUSE module") && shown.contains("paused by the owner"), "the guardian does not lift the owner's pause: {shown}");
    chain.ok(&["permission", "pause", "--agent", &cfg, "--module", &judge, "--lift"]);
    let (_, said) = health_of(&chain, &cfg);
    assert!(!said.contains("paused"), "{said}");
    chain.ok(&["op", "send", "--agent", &cfg, "--target", &safe, "--data", &once, "--safe-nonce", "2"]);
    assert_eq!(chain.counter(), before + U256::from(5));
    assert!(!chain.ok(&["permission", "show", "--agent", &cfg]).contains("PAUSE module"));

    // A rotation carries the guardian over to the new permission, in the same
    // operation, and a pause of a module the new mandate pins: the guardian
    // pauses the judge, the owner rotates. The pause carried over is the
    // owner's: the guardian cannot lift it, the owner can. The new config
    // writes the Safe's selector without `0x`, and its judge is pinned all the same
    chain.send_from(FACILITATOR, Some(&chain.addr("agentPolicy")), pauseCall { paused: true, ..lift }.abi_encode());
    let shown = chain.ok(&["permission", "show", "--agent", &cfg]);
    assert!(shown.contains("PAUSE module") && shown.contains("(paused by the guardian)"), "who paused (#264): {shown}");
    let rotated = chain.config(
        "safe2.json",
        &Cfg {
            permission: "0x73616632", account: Some(account.clone()),
            allow: vec![(safe.clone(), "6a761202"), (counter.clone(), INCREMENT), (multisend.clone(), MULTISEND)],
            ..base_cfg(&owner, &agent, &counter, until)
        },
    );
    let said = chain.ok(&["permission", "rotate", "--agent", &rotated, "--old-id", "0x73616631"]);
    assert!(said.contains(&format!("guardian:       {FACILITATOR}, carried over")), "{said}");
    assert!(said.to_lowercase().contains(&format!("paused:         {}, carried over", judge.to_lowercase())), "{said}");
    let shown = chain.ok(&["permission", "show", "--agent", &rotated]);
    assert!(shown.contains(&format!("guardian        {FACILITATOR}")) && shown.contains("PAUSE module"), "{shown}");
    assert!(shown.contains("paused by the owner"), "a pause carried over is the owner's: {shown}");
    let third = exec(&account, &counter, increment.clone(), 0);
    chain.fails(&["op", "send", "--agent", &rotated, "--target", &safe, "--data", &third, "--safe-nonce", "3"]);
    let on_new = pauseCall { paused: false, id: B256::right_padding_from(b"saf2"), ..lift };
    chain.send_from(FACILITATOR, Some(&chain.addr("agentPolicy")), on_new.abi_encode());
    assert!(chain.ok(&["permission", "show", "--agent", &rotated]).contains("PAUSE module"), "the guardian does not lift the owner's pause");
    chain.ok(&["permission", "pause", "--agent", &rotated, "--module", &judge, "--lift"]);
    chain.ok(&["op", "send", "--agent", &rotated, "--target", &safe, "--data", &third, "--safe-nonce", "3"]);
    assert_eq!(chain.counter(), before + U256::from(6));
}

/// #251, Arc: a mandate that names the native token's ERC-20 face counts
/// what that token's limit charges against the native limits too. On the
/// local chain a mock USDC stands in for the face (the policy takes any of
/// the mandate's limited tokens: naming one only adds a limit). Installed with
/// `permission add`; `permission show` names it; a transfer at the cap per
/// operation passes and one unit more is refused, which the account's first
/// permission, without a face, lets through.
#[test]
fn the_native_face_counts_as_native_value() {
    let chain = chain_or_skip!("native-face");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    let deployed = chain.send_from(FACILITATOR, None, hex::decode(chain.code["mockUsdcInitCode"].as_str().unwrap().trim_start_matches("0x")).unwrap());
    let usdc = deployed["contractAddress"].as_str().unwrap().to_string();
    let with_usdc = |name: &str, permission: &'static str, account: Option<String>| {
        chain.config(
            name,
            &Cfg {
                permission, account,
                allow: vec![(counter.clone(), INCREMENT), (usdc.clone(), "0xa9059cbb")],
                tokens: json!([{"token": usdc, "maxPerOp": "100000000", "budget": "1000000000", "payees": [PAYEE]}]),
                ..base_cfg(&owner, &agent, &counter, until)
            },
        )
    };
    let account = chain.deploy(&with_usdc("agent.json", "0x66616331", None));
    let plain = with_usdc("plain.json", "0x66616331", Some(account.clone()));
    chain.send_from(FACILITATOR, Some(&usdc), mintCall { to: account.parse().unwrap(), amount: U256::from(10_000_000u64) }.abi_encode());
    // the same mandate with the face named, and a cap per operation of 0.1 in native units
    let faced = with_usdc("faced.json", "0x66616332", Some(account.clone()));
    let mut c: Value = serde_json::from_str(&std::fs::read_to_string(&faced).unwrap()).unwrap();
    c["policy"]["nativeFace"] = json!({"token": usdc, "decimals": 6});
    c["policy"]["maxValuePerOp"] = json!("100000000000000000");
    std::fs::write(&faced, c.to_string()).unwrap();
    chain.ok(&["permission", "add", "--agent", &faced]);
    let shown = chain.ok(&["permission", "show", "--agent", &faced]);
    assert!(shown.to_lowercase().contains(&format!("nativeface      chain {} (6 decimals)", usdc.to_lowercase())), "{shown}");
    let transfer = |amount: u64| Bytes::from(transferCall { to: PAYEE.parse().unwrap(), amount: U256::from(amount) }.abi_encode()).to_string();
    // 100000 units of 6 decimals: 0.1 in native units, the cap exactly
    chain.ok(&["op", "send", "--agent", &faced, "--target", &usdc, "--data", &transfer(100_000)]);
    chain.fails(&["op", "send", "--agent", &faced, "--target", &usdc, "--data", &transfer(100_001)]);
    // the first permission, without a face: the token's own limit only
    chain.ok(&["op", "send", "--agent", &plain, "--target", &usdc, "--data", &transfer(100_001)]);
    // a face that is none of the mandate's tokens: refused before anything
    let mut odd: Value = serde_json::from_str(&std::fs::read_to_string(&faced).unwrap()).unwrap();
    odd["policy"]["nativeFace"] = json!({"token": counter, "decimals": 6});
    std::fs::write(&faced, odd.to_string()).unwrap();
    let refused = chain.fails(&["permission", "show", "--agent", &faced]);
    assert!(refused.contains("must be one of policy.tokens"), "{refused}");
}

/// What the enable-mode test of #287 declares: the eighteen-word install
/// form as one struct (its `abi.encode` is an offset word and then the
/// parameters), and the views it reads.
mod carry_287 {
    alloy::sol! {
        struct TokenCap { address token; uint128 maxPerOp; uint128 budget; bytes32 domainSeparator; }
        struct TokenPayees { address token; address[] payees; }
        struct Venue { address decoder; bytes32 codeHash; bytes32 configHash; }
        struct IdCap { address token; uint256 id; uint128 maxPerOp; uint128 budget; }
        struct ShapeJudge { address judge; bytes32 codeHash; }
        struct NativeFace { address token; uint8 decimals; }
        struct Predecessor { address policy; bytes32 codeHash; bytes32 id; uint32 epoch; }
        struct Carrying {
            address[] targets; bytes4[] selectors; uint128 maxValuePerOp; uint128 budget; uint48 validUntil;
            TokenCap[] tokens; uint48 validAfter; TokenPayees[] payees; uint32 period; Venue[] venues;
            IdCap[] ids; ShapeJudge[] shapes; NativeFace face; Predecessor carry;
        }
        function currentNonce() external view returns (uint32);
        function validationConfig(bytes21 vId) external view returns (uint32 nonce, address hook);
        function getNonce(address sender, uint192 key) external view returns (uint256);
        function configs(address account, bytes32 id)
            external view returns (uint48 validUntil, uint32 epoch, uint128 maxValuePerOp, uint128 budget, uint128 spent, uint48 validAfter);
        function spentBefore(address account, bytes32 id, uint32 epoch)
            external view returns (uint32 seconds_, uint128 spent, uint48 seen, address face, uint8 shift);
        struct TokenLimit { uint128 maxPerOp; uint128 budget; uint128 spent; bool set; bool payeesOnly; bytes32 domainSeparator; }
        function tokenLimit(address account, bytes32 id, address token) external view returns (TokenLimit limit);
    }
}

/// #287: the install that carries spent amounts over, in validation. Kernel's
/// enable mode installs a permission inside the validation of the operation
/// that first uses it, so there the install, and its questions to the
/// predecessor, meet the rules of ERC-7562. The account's first permission
/// spends (its first operation's gas counts against the native budget, and a
/// token transfer against the token's), the owner revokes it, and an agent
/// operation in enable mode installs a second
/// one naming the first as its predecessor, signed for by the root key, and
/// runs under it. The operation is included, and the new permission starts
/// from the old one's count. With `ERC7562_TRACER` set, its validation is
/// traced and gated as every operation of this suite is
/// (`scripts/erc7562/check-run.mjs`). Neither the CLI nor the phone sends
/// an operation in enable mode; this test builds it by hand.
#[test]
fn an_enable_mode_install_carries_the_spent_amounts() {
    use alloy::primitives::{keccak256, FixedBytes};
    use carry_287::*;
    use p256::ecdsa::signature::hazmat::PrehashSigner;
    let chain = chain_or_skip!("carry-enable");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    let deployed = chain.send_from(FACILITATOR, None, hex::decode(chain.code["mockUsdcInitCode"].as_str().unwrap().trim_start_matches("0x")).unwrap());
    let usdc = deployed["contractAddress"].as_str().unwrap().to_string();
    let cfg = chain.config(
        "agent.json",
        &Cfg {
            permission: "0x6f6c6431",
            allow: vec![(counter.clone(), INCREMENT), (usdc.clone(), "0xa9059cbb")],
            tokens: json!([{"token": usdc, "maxPerOp": "100000000", "budget": "1000000000", "payees": [PAYEE]}]),
            ..base_cfg(&owner, &agent, &counter, until)
        },
    );
    let account: Address = chain.deploy(&cfg).parse().unwrap();
    chain.send_from(FACILITATOR, Some(&usdc), mintCall { to: account, amount: U256::from(10_000_000u64) }.abi_encode());
    let transfer = Bytes::from(transferCall { to: PAYEE.parse().unwrap(), amount: U256::from(2_500_000u64) }.abi_encode()).to_string();
    chain.ok(&["op", "send", "--agent", &cfg, "--target", &usdc, "--data", &transfer]);
    chain.ok(&["permission", "revoke", "--agent", &cfg, "--id", "0x6f6c6431"]);
    let policy = chain.addr("agentPolicy");
    let (old_id, new_id) = (FixedBytes::<4>::from([0x6f, 0x6c, 0x64, 0x31]), FixedBytes::<4>::from([0x6e, 0x65, 0x77, 0x31]));
    let old32 = B256::right_padding_from(old_id.as_slice());
    let new32 = B256::right_padding_from(new_id.as_slice());
    let ended = spentBeforeCall::abi_decode_returns(&chain.call(&policy, spentBeforeCall { account, id: old32, epoch: 0 }.abi_encode())).unwrap();
    assert!(ended.spent > 0, "the first operation's gas is counted");

    // The new permission: the old mandate again (one budget over its life, as
    // the CLI writes it), in the eighteen-word form naming the old installation
    let code = chain.rpc("eth_getCode", json!([policy, "latest"]));
    let code_hash = keccak256(hex::decode(code.as_str().unwrap().trim_start_matches("0x")).unwrap());
    let mandate = Carrying {
        targets: vec![counter.parse().unwrap(), usdc.parse().unwrap()],
        selectors: vec![FixedBytes::from_slice(&hex::decode(&INCREMENT[2..]).unwrap()), FixedBytes::from([0xa9, 0x05, 0x9c, 0xbb])],
        maxValuePerOp: 1000,
        budget: 1_000_000_000_000_000_000,
        validUntil: alloy::primitives::aliases::U48::from(until),
        tokens: vec![TokenCap { token: usdc.parse().unwrap(), maxPerOp: 100_000_000, budget: 1_000_000_000, domainSeparator: B256::ZERO }],
        validAfter: alloy::primitives::aliases::U48::ZERO,
        payees: vec![TokenPayees { token: usdc.parse().unwrap(), payees: vec![PAYEE.parse().unwrap()] }],
        period: 0,
        venues: vec![],
        ids: vec![],
        shapes: vec![],
        face: NativeFace { token: Address::ZERO, decimals: 0 },
        carry: Predecessor { policy: policy.parse().unwrap(), codeHash: code_hash, id: old32, epoch: 0 },
    };
    let params = mandate.abi_encode()[32..].to_vec();
    assert_eq!(U256::from_be_slice(&params[..32]), U256::from(18 * 32), "the eighteen-word form");
    let agent_key = (B256::from_slice(&hex::decode(&agent.x[2..]).unwrap()), B256::from_slice(&hex::decode(&agent.y[2..]).unwrap())).abi_encode();
    let flag = FixedBytes::<2>::ZERO;
    let signer: Address = chain.addr("p256Signer").parse().unwrap();
    let validator_data: Bytes = vec![
        Bytes::from((flag, policy.parse::<Address>().unwrap(), Bytes::from(params)).abi_encode_packed()),
        Bytes::from((flag, signer, Bytes::from(agent_key)).abi_encode_packed()),
    ]
    .abi_encode()
    .into();
    let selector_data = Bytes::from(hex::decode("e9ae5c53").unwrap()); // execute(bytes32,bytes)
    // owner-core's encoder, which the CLI and the phone use, writes the same bytes
    let shared = owner_core::kernel::permission_data_carrying(
        policy.parse().unwrap(),
        &owner_core::kernel::PolicyParams {
            targets: mandate.targets.clone(),
            selectors: mandate.selectors.clone(),
            max_value_per_op: mandate.maxValuePerOp,
            budget: mandate.budget,
            valid_until: until,
            tokens: vec![(usdc.parse().unwrap(), 100_000_000, 1_000_000_000, B256::ZERO)],
            valid_after: 0,
            payees: vec![(usdc.parse().unwrap(), vec![PAYEE.parse().unwrap()])],
        },
        &owner_core::kernel::Trading::default(),
        &[],
        None,
        &owner_core::kernel::Carry { policy: policy.parse().unwrap(), code_hash, id: old32, epoch: 0 },
        signer,
        &hw_signer::PublicKey {
            x: hex::decode(&agent.x[2..]).unwrap().try_into().unwrap(),
            y: hex::decode(&agent.y[2..]).unwrap().try_into().unwrap(),
        },
    );
    assert_eq!(shared, validator_data, "owner-core encodes the eighteen-word form as the policy reads it");

    // The root key's word for it: Kernel's EIP-712 `Enable` in the account's domain
    let vid = owner_core::kernel::permission_vid(new_id);
    let addr = account.to_string();
    let current = currentNonceCall::abi_decode_returns(&chain.call(&addr, currentNonceCall {}.abi_encode())).unwrap();
    let stored = validationConfigCall::abi_decode_returns(&chain.call(&addr, validationConfigCall { vId: vid }.abi_encode())).unwrap().nonce;
    let nonce = if stored == current { current + 1 } else { current };
    let hook = Address::with_last_byte(1);
    let enable_typehash = B256::from_slice(&hex::decode("b17ab1224aca0d4255ef8161acaf2ac121b8faa32a4b2258c912cc5f8308c505").unwrap());
    let struct_hash = keccak256(
        (enable_typehash, vid, nonce, hook, keccak256(&validator_data), keccak256(Bytes::new()), keccak256(&selector_data)).abi_encode(),
    );
    let domain = keccak256(
        (
            keccak256("EIP712Domain(string name,string version,uint256 chainId,address verifyingContract)"),
            keccak256("Kernel"),
            keccak256("0.3.3"),
            U256::from(31337u64),
            account,
        )
            .abi_encode(),
    );
    let digest = keccak256([&[0x19u8, 0x01][..], domain.as_slice(), struct_hash.as_slice()].concat());
    let sign = |k: &Key, h: &B256| -> Vec<u8> {
        let mut scalar = [0u8; 32];
        scalar.copy_from_slice(&hex::decode(&k.scalar[2..]).unwrap());
        let s: p256::ecdsa::Signature = SigningKey::from_bytes(&scalar.into()).unwrap().sign_prehash(&h.0).unwrap();
        let (r, s) = s.normalize_s().split_bytes();
        [r.as_slice(), s.as_slice()].concat()
    };
    let enable_sig = sign(&owner, &digest);

    // The operation: enable mode (first byte of the nonce key), the new permission's path
    let entry_point = chain.addr("entryPoint");
    let mut key = owner_core::kernel::permission_nonce_key(new_id);
    key |= alloy::primitives::aliases::U192::from(1u8) << 184;
    let op_nonce = getNonceCall::abi_decode_returns(&chain.call(&entry_point, getNonceCall { sender: account, key }.abi_encode())).unwrap();
    let call_data = owner_core::kernel::execute_calldata(counter.parse().unwrap(), U256::ZERO, &hex::decode(&INCREMENT[2..]).unwrap());
    let unsigned = owner_core::user_op::PackedUserOp {
        sender: account,
        nonce: op_nonce,
        init_code: Bytes::new(),
        call_data: call_data.clone(),
        account_gas_limits: owner_core::kernel::pack_gas(3_000_000, 300_000),
        pre_verification_gas: U256::from(100_000u64),
        // no fees: nothing is charged to the budget, so the count after is the carried one
        gas_fees: B256::ZERO,
        paymaster_and_data: Bytes::new(),
    };
    let hash = owner_core::user_op::user_op_hash(&unsigned, entry_point.parse().unwrap(), 31337);
    let user_op_sig: Bytes = [&[0xffu8][..], &sign(&agent, &hash)].concat().into();
    let enable = (validator_data, Bytes::new(), selector_data, Bytes::from(enable_sig), user_op_sig).abi_encode_params();
    let op = PackedUserOperation {
        sender: account,
        nonce: op_nonce,
        initCode: Bytes::new(),
        callData: call_data,
        accountGasLimits: unsigned.account_gas_limits,
        preVerificationGas: unsigned.pre_verification_gas,
        gasFees: B256::ZERO,
        paymasterAndData: Bytes::new(),
        signature: [hook.as_slice(), &enable].concat().into(),
    };
    let before = chain.counter();
    chain.send_from(FACILITATOR, Some(&entry_point), handleOpsCall { ops: vec![op], beneficiary: FACILITATOR.parse().unwrap() }.abi_encode());
    assert_eq!(chain.counter(), before + U256::from(1), "the operation ran under the permission it installed");
    let now = configsCall::abi_decode_returns(&chain.call(&policy, configsCall { account, id: new32 }.abi_encode())).unwrap();
    assert!(now.validUntil > alloy::primitives::aliases::U48::ZERO, "the new permission is installed");
    assert_eq!(now.spent, ended.spent, "the new permission starts from the old one's count");
    let limit = tokenLimitCall::abi_decode_returns(&chain.call(&policy, tokenLimitCall { account, id: new32, token: usdc.parse().unwrap() }.abi_encode())).unwrap();
    assert_eq!(limit.spent, 2_500_000, "and from the old one's count of the token");
}

/// #287 through the CLI: `permission rotate` starts the new permission from
/// what the old one spent, native and token alike, and says so; with
/// `--no-carry` the new one starts from zero, as every rotation did before.
#[test]
fn a_rotation_carries_the_spent_amounts() {
    use carry_287::*;
    let chain = chain_or_skip!("carry-rotate");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    let deployed = chain.send_from(FACILITATOR, None, hex::decode(chain.code["mockUsdcInitCode"].as_str().unwrap().trim_start_matches("0x")).unwrap());
    let usdc = deployed["contractAddress"].as_str().unwrap().to_string();
    let mandate = |name: &str, permission: &'static str, account: Option<String>| {
        chain.config(
            name,
            &Cfg {
                permission,
                account,
                allow: vec![(counter.clone(), INCREMENT), (usdc.clone(), "0xa9059cbb")],
                tokens: json!([{"token": usdc, "maxPerOp": "100000000", "budget": "1000000000", "payees": [PAYEE]}]),
                ..base_cfg(&owner, &agent, &counter, until)
            },
        )
    };
    let account: Address = chain.deploy(&mandate("old.json", "0x6f6c6431", None)).parse().unwrap();
    let old = mandate("old-pinned.json", "0x6f6c6431", Some(account.to_string()));
    chain.send_from(FACILITATOR, Some(&usdc), mintCall { to: account, amount: U256::from(10_000_000u64) }.abi_encode());
    let transfer = Bytes::from(transferCall { to: PAYEE.parse().unwrap(), amount: U256::from(2_500_000u64) }.abi_encode()).to_string();
    chain.ok(&["op", "send", "--agent", &old, "--target", &usdc, "--data", &transfer]);
    let policy = chain.addr("agentPolicy");
    let spent = |id: [u8; 4]| {
        let id = B256::right_padding_from(&id);
        let native = configsCall::abi_decode_returns(&chain.call(&policy, configsCall { account, id }.abi_encode())).unwrap().spent;
        let token = tokenLimitCall::abi_decode_returns(&chain.call(&policy, tokenLimitCall { account, id, token: usdc.parse().unwrap() }.abi_encode()))
            .unwrap()
            .spent;
        (native, token)
    };
    let before = spent([0x6f, 0x6c, 0x64, 0x31]);
    assert!(before.0 > 0 && before.1 == 2_500_000, "{before:?}");

    let new = mandate("new.json", "0x6e657731", Some(account.to_string()));
    let said = chain.ok(&["permission", "rotate", "--agent", &new, "--old-id", "0x6f6c6431"]);
    assert!(said.contains(&format!("spent amounts:  carried over from 0x6f6c6431 (its installation 0 on {policy}) to 0x6e657731")), "{said}");
    assert_eq!(spent([0x6e, 0x65, 0x77, 0x31]), before, "the new permission starts from the old one's counts");
    // the remainder of the token's budget only: 997.5 tokens of 1,000, so a transfer of 100 still runs
    chain.ok(&["op", "send", "--agent", &new, "--target", &usdc, "--data", &transfer]);

    let fresh = mandate("fresh.json", "0x66726531", Some(account.to_string()));
    let said = chain.ok(&["permission", "rotate", "--agent", &fresh, "--old-id", "0x6e657731", "--no-carry"]);
    assert!(said.contains("spent amounts:  0x66726531 starts from zero: --no-carry"), "{said}");
    assert_eq!(spent([0x66, 0x72, 0x65, 0x31]), (0, 0), "--no-carry: from zero");

    // another budget period and no total: the policy would carry nothing, so the plain form goes, and one
    // line says why (with a total, `a_total_is_carried_across_a_change_of_period`)
    let daily = mandate("daily.json", "0x64617931", Some(account.to_string()));
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&daily).unwrap()).unwrap();
    v["policy"]["period"] = json!(86400);
    std::fs::write(&daily, v.to_string()).unwrap();
    chain.ok(&["op", "send", "--agent", &fresh, "--target", &usdc, "--data", &transfer]);
    let said = chain.ok(&["permission", "rotate", "--agent", &daily, "--old-id", "0x66726531"]);
    assert!(
        said.contains("spent amounts:  0x64617931 starts from zero: the budgets renew otherwise than before (0 s, now 86400 s)"),
        "{said}"
    );
    assert!(!said.contains("carried over"), "{said}");
    assert_eq!(spent([0x64, 0x61, 0x79, 0x31]), (0, 0), "another period: from zero");
}

/// A node in front of `chain_url` that fails every request whose body
/// carries `selector` (an HTTP 503, as a rate limit or a dropped connection
/// comes to the client) and passes every other on.
fn failing_proxy(chain_url: String, selector: &'static str) -> String {
    http_stub(move |body| {
        Some(if body.contains(selector) {
            "HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string()
        } else {
            let answer = http_post(&chain_url, body);
            format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}", answer.len())
        })
    })
}

/// #297, the review's point: a failure to ask the predecessor stops the
/// rotation. A node that fails the one call `spentBefore` would otherwise
/// read as a policy from before #287, and the new permission would start
/// from zero, by a network fault, at the default setting. The rotation is
/// refused and nothing is sent; with `--no-carry`, which asks nothing, it
/// goes on and starts from zero.
#[test]
fn a_failure_to_ask_the_predecessor_stops_the_rotation() {
    use carry_287::*;
    let chain = chain_or_skip!("carry-fault");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    let account: Address =
        chain.deploy(&chain.config("old.json", &Cfg { permission: "0x6f6c6431", ..base_cfg(&owner, &agent, &counter, until) })).parse().unwrap();
    let new = chain.config("new.json", &Cfg { permission: "0x6e657731", account: Some(account.to_string()), ..base_cfg(&owner, &agent, &counter, until) });
    // the CLI through a node that fails `spentBefore(address,bytes32,uint32)` only
    let proxy = failing_proxy(chain.url.clone(), "8f39649f");
    let env = chain.dir.join("proxy.env");
    std::fs::write(&env, format!("RPC_URL={proxy}\nGAS_WALLET_KEYFILE={}\n", chain.dir.join("gas.key").display())).unwrap();
    let run = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_agent-signer"))
            .args(args)
            .args(["--env-file", env.to_str().unwrap()])
            .env_remove("BASE_SEPOLIA_RPC_URL")
            .env_remove("BUNDLER_URL")
            .env_remove("GAS_WALLET_KEYFILE")
            .env_remove("GAS_TOKEN_PAYMASTER")
            .output()
            .unwrap();
        (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
    };
    let block = || chain.rpc("eth_blockNumber", json!([]));
    let before = block();
    let (ok, said) = run(&["permission", "rotate", "--agent", &new, "--old-id", "0x6f6c6431"]);
    assert!(!ok, "{said}");
    assert!(!said.contains("starts from zero") && !said.contains("predates"), "{said}");
    assert_eq!(block(), before, "nothing was sent");
    let installed = |id: [u8; 4]| {
        let id = B256::right_padding_from(&id);
        configsCall::abi_decode_returns(&chain.call(&chain.addr("agentPolicy"), configsCall { account, id }.abi_encode())).unwrap()
    };
    assert!(installed([0x6f, 0x6c, 0x64, 0x31]).validUntil > alloy::primitives::aliases::U48::ZERO, "the old permission stays");
    // the owner who goes on regardless: nothing is asked, and the count starts from zero
    let (ok, said) = run(&["permission", "rotate", "--agent", &new, "--old-id", "0x6f6c6431", "--no-carry"]);
    assert!(ok, "{said}");
    assert!(said.contains("spent amounts:  0x6e657731 starts from zero: --no-carry"), "{said}");
    assert_eq!(installed([0x6e, 0x65, 0x77, 0x31]).spent, 0);
}

/// #251: the shape judge is pinned only where the policy takes judges, and a
/// judge the deployments file does not name refuses only what would install
/// the mandate. A pinned account's other commands run: an account set up on a
/// policy from before the division keeps working.
#[test]
fn the_judge_is_pinned_only_where_the_policy_takes_it() {
    let chain = chain_or_skip!("judge-pin");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    let account = chain.deploy(&chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until)));
    let safe = Address::repeat_byte(0x5a).to_string();
    let with_safe = |name: &str, pinned: bool, edit: &dyn Fn(&mut Value)| -> String {
        let cfg = chain.config(
            name,
            &Cfg {
                permission: "0x6a756431", account: pinned.then(|| account.clone()),
                allow: vec![(safe.clone(), SAFE_EXEC), (counter.clone(), INCREMENT)],
                ..base_cfg(&owner, &agent, &counter, until)
            },
        );
        let mut deployments: Value = serde_json::from_str(&std::fs::read_to_string(chain.dir.join("deployments.json")).unwrap()).unwrap();
        edit(&mut deployments);
        let file = chain.dir.join(format!("deployments-{name}"));
        std::fs::write(&file, deployments.to_string()).unwrap();
        let mut c: Value = serde_json::from_str(&std::fs::read_to_string(&cfg).unwrap()).unwrap();
        c["deployments"] = json!(file);
        std::fs::write(&cfg, c.to_string()).unwrap();
        cfg
    };
    // a policy that takes judges, a deployments file that names none: the
    // pinned account's status and mandate read, its install is refused
    let no_judge = with_safe("no-judge.json", true, &|d| {
        d.as_object_mut().unwrap().remove("safeShapes");
    });
    chain.ok(&["account", "status", "--agent", &no_judge]);
    chain.ok(&["permission", "show", "--agent", &no_judge]);
    let refused = chain.fails(&["permission", "add", "--agent", &no_judge, "--dry-run"]);
    assert!(refused.contains("names no safeShapes"), "{refused}");
    // an account not yet created: its address follows from the mandate, refused at once
    let unpinned = with_safe("no-judge-new.json", false, &|d| {
        d.as_object_mut().unwrap().remove("safeShapes");
    });
    let refused = chain.fails(&["account", "status", "--agent", &unpinned]);
    assert!(refused.contains("names no safeShapes"), "{refused}");
    // a policy without guardians (the counter's code stands in for one from
    // before the division): no judge is wanted, and the session opens
    let older = with_safe("older.json", false, &|d| {
        let stand_in = d["demoCounter"].clone();
        d["agentPolicy"] = stand_in;
        d.as_object_mut().unwrap().remove("safeShapes");
    });
    // which predates the gas price ceiling too (#514): its config states none
    let mut c: Value = serde_json::from_str(&std::fs::read_to_string(&older).unwrap()).unwrap();
    c["policy"].as_object_mut().unwrap().remove("maxFeePerGas");
    std::fs::write(&older, c.to_string()).unwrap();
    chain.ok(&["account", "status", "--agent", &older]);
}

/// The tools' `withdrawn` mark (#316; #251, decision 2). An account has a
/// mandate on a policy; a later release deploys a new instance and marks the
/// first as withdrawn in the deployments file, with the reason. From then on
/// every command says so, `permission show` marks the installed policy, and
/// the agent's operation is refused before anything is signed. The owner's
/// rotation off the policy goes through, and the agent works again under the
/// new mandate. A mandate is not installed with a withdrawn module, by an
/// addition or by a rotation onto it, and no account is created with one.
/// A mark for an address the file does not record refuses the file.
#[test]
fn a_withdrawn_module_is_not_used_and_takes_no_new_mandate() {
    let chain = chain_or_skip!("withdrawn");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let policy = chain.addr("agentPolicy");
    let until = far_future(&chain);
    let account = chain.deploy(&chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until)));
    const WHY: &str = "a budget can be passed (finding 7)";

    // the instance the release makes current: this source's policy at a new address
    let fixture: Value = serde_json::from_str(
        &std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/trading-code.json")).unwrap(),
    )
    .unwrap();
    let mut code = hex::decode(fixture["agentPolicyInitCode"].as_str().unwrap().trim_start_matches("0x")).unwrap();
    code.extend(policy_args(&chain));
    let fixed = chain.send_from(FACILITATOR, None, code)["contractAddress"].as_str().unwrap().to_string();

    // a config of the account for `permission`, on the deployments file after `edit`
    let released = |name: &str, permission: &'static str, edit: &dyn Fn(&mut Value)| -> String {
        let cfg = chain.config(name, &Cfg { permission, account: Some(account.clone()), ..base_cfg(&owner, &agent, &counter, until) });
        let mut deployments: Value = serde_json::from_str(&std::fs::read_to_string(chain.dir.join("deployments.json")).unwrap()).unwrap();
        edit(&mut deployments);
        let file = chain.dir.join(format!("deployments-{name}"));
        std::fs::write(&file, deployments.to_string()).unwrap();
        let mut c: Value = serde_json::from_str(&std::fs::read_to_string(&cfg).unwrap()).unwrap();
        c["deployments"] = json!(file);
        std::fs::write(&cfg, c.to_string()).unwrap();
        cfg
    };
    let after_release = |d: &mut Value| {
        d["agentPolicyV1"] = d["agentPolicy"].clone();
        d["agentPolicy"] = json!(fixed);
        d["withdrawn"] = json!({ policy.clone(): WHY });
    };
    let notice = format!("WITHDRAWN: the policy module {} is withdrawn: {WHY}.", policy.parse::<Address>().unwrap());

    // the mandate still on the withdrawn policy, read with the release's file: every command
    // says it, the mandate's display marks the policy, and the agent's operation is refused
    let stale = released("stale.json", "0x74657331", &after_release);
    let said = chain.ok(&["account", "status", "--agent", &stale]);
    assert!(said.contains(&notice), "{said}");
    let shown = chain.ok(&["permission", "show", "--agent", &stale]);
    assert!(shown.contains(&notice) && shown.contains(&format!("  WITHDRAWN       {WHY}")), "{shown}");
    let before = chain.counter();
    let refused = chain.fails(&["demo", "--agent", &stale]);
    assert!(refused.contains(&notice) && refused.contains("`permission rotate`"), "{refused}");
    assert_eq!(chain.counter(), before, "the agent's operation was not to be sent");

    // the remedy: the owner's rotation to the current instance, and the agent works under it
    let moved = released("moved.json", "0x6d6f7631", &after_release);
    let rotated = chain.ok(&["permission", "rotate", "--agent", &moved, "--old-id", "0x74657331"]);
    assert!(!rotated.contains("WITHDRAWN"), "{rotated}");
    let said = chain.ok(&["demo", "--agent", &moved]);
    assert!(!said.contains("WITHDRAWN"), "{said}");
    assert_eq!(chain.counter(), before + U256::from(1));
    assert!(!chain.ok(&["permission", "show", "--agent", &moved]).contains("WITHDRAWN"));

    // nothing is installed with a withdrawn module: here the file marks its current policy
    let marked = released("marked.json", "0x6e657731", &|d| d["withdrawn"] = json!({ policy.clone(): WHY }));
    let refused = chain.fails(&["permission", "add", "--agent", &marked, "--dry-run"]);
    assert!(refused.contains(&notice), "{refused}");
    let refused = chain.fails(&["permission", "rotate", "--agent", &marked, "--old-id", "0x6d6f7631", "--dry-run"]);
    assert!(refused.contains(&notice), "{refused}");
    // while what installs nothing still runs, with the notice
    assert!(chain.ok(&["account", "status", "--agent", &marked]).contains(&notice));

    // nor is an account created with one: a new owner's account, with its first mandate on the
    // withdrawn policy, and one whose owner key would go to a withdrawn validator
    let newcomer = key(3);
    let unborn = |name: &str, module: String| -> String {
        let cfg = chain.config(name, &base_cfg(&newcomer, &agent, &counter, until));
        let mut deployments: Value = serde_json::from_str(&std::fs::read_to_string(chain.dir.join("deployments.json")).unwrap()).unwrap();
        deployments["withdrawn"] = json!({ module: WHY });
        let file = chain.dir.join(format!("deployments-{name}"));
        std::fs::write(&file, deployments.to_string()).unwrap();
        let mut c: Value = serde_json::from_str(&std::fs::read_to_string(&cfg).unwrap()).unwrap();
        c["deployments"] = json!(file);
        std::fs::write(&cfg, c.to_string()).unwrap();
        cfg
    };
    let on_policy = unborn("unborn-policy.json", policy.clone());
    let refused = chain.fails(&["account", "create", "--agent", &on_policy]);
    assert!(refused.contains(&notice), "{refused}");
    let validator = chain.addr("p256Validator");
    let of_validator = format!("WITHDRAWN: the owner validator {} is withdrawn: {WHY}.", validator.parse::<Address>().unwrap());
    let on_validator = unborn("unborn-validator.json", validator);
    let refused = chain.fails(&["account", "create", "--agent", &on_validator]);
    assert!(refused.contains(&of_validator), "{refused}");
    // the first operation would create it too
    let refused = chain.fails(&["demo", "--agent", &on_validator]);
    assert!(refused.contains(&of_validator), "{refused}");

    // a mark for an address the file records under no key marks nothing: the file is refused
    let slip = released("slip.json", "0x736c6970", &|d| d["withdrawn"] = json!({ Address::repeat_byte(0x77).to_string(): WHY }));
    let refused = chain.fails(&["account", "status", "--agent", &slip]);
    assert!(refused.contains("is not an address this file records"), "{refused}");
}

// ---------------------------------------------------------------- the phone's review against the policy's install

mod mandate_abi {
    alloy::sol! {
        function onInstall(bytes data) external;
        function configs(address account, bytes32 id) external view returns (uint48 validUntil, uint32 epoch, uint128 maxValuePerOp, uint128 budget, uint128 spent, uint48 validAfter);
        function isAllowed(address account, bytes32 id, address target, bytes4 selector) external view returns (bool);
        struct TokenLimit { uint128 maxPerOp; uint128 budget; uint128 spent; bool set; bool payeesOnly; bytes32 domainSeparator; }
        function tokenLimit(address account, bytes32 id, address token) external view returns (TokenLimit memory);
        function payeeAllowed(address account, bytes32 id, address token, address payee) external view returns (bool);
        function period(address account, bytes32 id) external view returns (uint32 seconds_, uint48 seen);
        function idAsset(address token, uint256 id) external pure returns (address);
        function maxFeePerGas(address account, bytes32 id) external view returns (uint64);
        struct PaymasterPin { address token; uint88 price; bool named; }
        function paymaster(address account, bytes32 id, address paymaster) external view returns (PaymasterPin memory);
    }
}

/// A small generator of its own, so a seed gives the same mandates everywhere.
struct Seeded(u64);

impl Seeded {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn one_in(&mut self, n: u64) -> bool {
        self.below(n) == 0
    }
    fn pick<T: Copy>(&mut self, of: &[T]) -> T {
        of[self.below(of.len() as u64) as usize]
    }
}

/// What the owner is shown of a mandate and what `AgentPolicy` installs from
/// the same bytes are held together. Mandates come from a seed: mostly
/// well-formed and near what install must refuse (a limited token with a
/// function outside the four, a payee twice, Permit2, the account itself, a
/// number past its field, a function short of the targets, the payee form
/// with no list), with a share damaged byte by byte. Each one goes
/// to the phone's review, as an install of a permission in a root operation,
/// and to the policy on a local chain, installed by the account itself.
///
/// - Every mandate the review lets the owner sign and the policy installs is
///   the same mandate on both sides: the policy's own views give the allowed
///   calls, the two native limits, the window, each token's limits and x402
///   domain, and each payee list that `owner_core::review::mandate_terms`
///   read, and nothing else from the pools the generator draws on.
/// - The review shows no mandate the policy refuses to install: what the
///   owner signs for comes true. The review may refuse more than the policy
///   does (bytes the policy decodes although they are not the canonical
///   encoding); it never reads other terms.
///
/// The account is impersonated and calls the policy's `onInstall` itself;
/// Kernel's `installValidations` is not run here (the other tests of this
/// file run it).
///
/// `MANDATE_DIFFERENTIAL_CASES` sets the number of mandates (400 by default).
#[test]
fn the_phone_reads_a_mandate_as_the_policy_installs_it() {
    use mandate_abi::*;
    use owner_core::review::{mandate_terms, open_request_with_build_facts, EnrolledAccount, MandatePlace, Verdict};
    use owner_core::{kernel, request, user_op::PackedUserOp};

    let chain = chain_or_skip!("mandate-differential");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let account = chain.deploy(&chain.config("agent.json", &base_cfg(&owner, &agent, &counter, far_future(&chain))));
    let acct: Address = account.parse().unwrap();
    let addr = |name: &str| -> Address { chain.addr(name).parse().unwrap() };
    let (policy, signer, entry) = (addr("agentPolicy"), addr("p256Signer"), addr("entryPoint"));
    chain.rpc("anvil_impersonateAccount", json!([account]));

    const NOW: u64 = 1_800_000_000;
    let tokens: [Address; 4] = [Address::repeat_byte(0xa1), Address::repeat_byte(0xa2), Address::repeat_byte(0xa3), Address::ZERO];
    let payee_pool: [Address; 4] = [Address::repeat_byte(0xb1), Address::repeat_byte(0xb2), Address::repeat_byte(0xb3), Address::ZERO];
    let permit2: Address = "0x000000000022D473030F116dDEE9F6B43aC78BA3".parse().unwrap();
    let targets: [Address; 11] = [
        addr("demoCounter"),
        tokens[0],
        tokens[1],
        tokens[2],
        Address::repeat_byte(0xc1),
        permit2,
        acct,
        entry,
        policy,
        Address::repeat_byte(0xd1),
        Address::repeat_byte(0xd2),
    ];
    // ERC-6909 contracts for limits per id (#186): two of their own, a token of the
    // other pool (a contract with both kinds of limit is refused), and zero
    let id_contracts: [Address; 4] = [targets[9], targets[10], tokens[0], Address::ZERO];
    let id_pool: [U256; 4] = [U256::ZERO, U256::from(7), U256::from(8), U256::MAX];
    let id_selectors: [[u8; 4]; 3] = [[0x09, 0x5b, 0xcd, 0xb6], [0xfe, 0x99, 0x04, 0x9a], [0x42, 0x6a, 0x84, 0x93]];
    let selectors: [[u8; 4]; 12] = [
        [0xd0, 0x9d, 0xe0, 0x8a], // increment()
        [0xa9, 0x05, 0x9c, 0xbb], // transfer
        [0x09, 0x5e, 0xa7, 0xb3], // approve
        [0x39, 0x50, 0x93, 0x51], // increaseAllowance
        [0x23, 0xb8, 0x72, 0xdd], // transferFrom
        [0xa2, 0x2c, 0xb4, 0x65], // setApprovalForAll
        [0, 0, 0, 0],
        alloy::primitives::keccak256("x402Authorize(address,address,address,uint256,uint256,uint256,bytes32)")[..4].try_into().unwrap(),
        alloy::primitives::keccak256("x402Reclaim(bytes32,address,address,uint256,uint256,uint256,bytes32)")[..4].try_into().unwrap(),
        id_selectors[0], // ERC-6909 transfer
        id_selectors[1], // ERC-6909 transferFrom
        id_selectors[2], // ERC-6909 approve
    ];
    let cases: u64 = std::env::var("MANDATE_DIFFERENTIAL_CASES").ok().and_then(|v| v.parse().ok()).unwrap_or(400);
    let mut rng = Seeded(0x6d61_6e64_6174_65); // "mandate"
    let mut ids_rng = Seeded(0x6964_6361_7073); // "idcaps"
    // the twelve-word form (#251), from a seed of its own: a Safe transaction
    // and perhaps a batch, with the shape judge, mostly well pinned
    let mut shapes_rng = Seeded(0x7368_6170_6573); // "shapes"
    let mut payees_rng = Seeded(0x7061_7965_6573); // "payees"
    // the twenty-two-word form (#514), from a seed of its own: a gas price ceiling
    let mut gas_rng = Seeded(0x6761_735f_6365_696c); // "gas_ceil"
    let judge: Address = chain.addr("safeShapes").parse().unwrap();
    let judge_code = hex::decode(chain.rpc("eth_getCode", json!([judge.to_string(), "latest"])).as_str().unwrap().trim_start_matches("0x")).unwrap();
    let judge_hash = alloy::primitives::keccak256(&judge_code);
    let (safe_exec, multi_send) = (alloy::primitives::FixedBytes::<4>::from([0x6a, 0x76, 0x12, 0x02]), alloy::primitives::FixedBytes::<4>::from([0x8d, 0x80, 0xff, 0x0a]));
    let (mut both, mut chain_only, mut neither) = (0u64, 0u64, 0u64);
    // of those installed and not shown: for a budget period of one second
    let mut one_second = 0u64;
    // of those shown and installed: in the ten-, eleven- and twelve-word forms
    let (mut with_period, mut with_ids, mut with_shapes, mut with_gas, mut with_paymasters) = (0u64, 0u64, 0u64, 0u64, 0u64);

    for case in 0..cases {
        // ---- a mandate from the seed
        let amount = |rng: &mut Seeded| -> U256 {
            match rng.below(8) {
                0 => U256::ZERO,
                1 => U256::from(1),
                2 => U256::from(u128::MAX),
                3 if rng.one_in(3) => U256::from(u128::MAX) + U256::from(1), // past the field
                _ => U256::from(rng.next()),
            }
        };
        let n = 1 + rng.below(4) as usize;
        let mut allow: Vec<(Address, alloy::primitives::FixedBytes<4>)> = Vec::new();
        for _ in 0..n {
            // mostly a call that is fine, sometimes anything from the pools
            let (t, s) = if rng.one_in(4) { (rng.pick(&targets), rng.pick(&selectors)) } else { (rng.pick(&targets[..5]), rng.pick(&selectors[..5])) };
            allow.push((t, s.into()));
        }
        if rng.one_in(30) {
            allow.clear();
        }
        let mut caps: Vec<(Address, U256, U256, B256)> = Vec::new();
        for _ in 0..rng.below(3) {
            let token = if rng.one_in(25) { tokens[3] } else { rng.pick(&tokens[..3]) };
            let domain = if rng.one_in(2) { B256::ZERO } else { B256::from(U256::from(rng.next())) };
            caps.push((token, amount(&mut rng), amount(&mut rng), domain));
        }
        // a limited token is called through the four functions: steer most mandates that way
        if !rng.one_in(5) {
            for (t, s) in allow.iter_mut() {
                if caps.iter().any(|c| c.0 == *t) && !selectors[1..5].contains(&s.0) {
                    *s = selectors[1].into();
                }
            }
        }
        // and the four functions go to a token with a limit, which both sides require at
        // install (#175): steer most mandates that way too
        if !rng.one_in(5) {
            for (t, s) in allow.iter_mut() {
                if selectors[1..5].contains(&s.0) && !caps.iter().any(|c| c.0 == *t) {
                    match caps.first() {
                        Some(c) => *t = c.0,
                        None => *s = selectors[0].into(),
                    }
                }
            }
        }
        // Limits per id, in one mandate of three; then most of the time the three
        // functions go to a contract that has them and it lists nothing else,
        // which both sides require at install
        let mut ids: Vec<(Address, U256, U256, U256)> = Vec::new();
        if rng.one_in(3) {
            for _ in 0..1 + rng.below(3) {
                let token = if rng.one_in(30) { rng.pick(&id_contracts[2..]) } else { rng.pick(&id_contracts[..2]) };
                let id = rng.pick(&id_pool);
                if !ids.iter().any(|i| (i.0, i.1) == (token, id)) || rng.one_in(8) {
                    ids.push((token, id, amount(&mut rng), amount(&mut rng)));
                }
            }
            if rng.one_in(2) {
                if let Some(first) = ids.first() {
                    allow.push((first.0, rng.pick(&id_selectors).into()));
                }
            }
        }
        if !rng.one_in(12) {
            for (t, s) in allow.iter_mut() {
                let (has, metered) = (ids.iter().any(|i| i.0 == *t), id_selectors.contains(&s.0));
                match (has, metered) {
                    (true, false) => *s = id_selectors[0].into(),
                    (false, true) => match ids.first() {
                        Some(i) => *t = i.0,
                        None => *s = selectors[0].into(),
                    },
                    _ => {}
                }
            }
        }
        // A budget period, in the forms that carry one; and seldom a venue no build
        // knows and no chain has code for, which both sides refuse
        // one second, which the policy installs and the review refuses (#568), and two,
        // the shortest it shows
        let period: u32 = match rng.below(12) {
            0 => 0,
            1 => 1,
            2 => 2,
            3 | 4 => u32::MAX,
            _ => 86_400,
        };
        let venues: Vec<(Address, B256, B256)> =
            if rng.one_in(20) { vec![(Address::repeat_byte(0xe1), B256::repeat_byte(1), B256::repeat_byte(2))] } else { vec![] };
        let mut lists: Vec<(Address, Vec<Address>)> = Vec::new();
        if rng.one_in(2) {
            for cap in &caps {
                if rng.one_in(2) {
                    let mut list: Vec<Address> = Vec::new();
                    for _ in 0..1 + rng.below(3) {
                        let p = if rng.one_in(12) { payee_pool[3] } else { rng.pick(&payee_pool[..3]) };
                        if !list.contains(&p) || rng.one_in(8) {
                            list.push(p);
                        }
                    }
                    lists.push((cap.0, list));
                }
            }
            if rng.one_in(15) {
                lists.push((tokens[2], vec![payee_pool[0]])); // perhaps a token without a limit, or a second list
            }
            if rng.one_in(20) {
                lists.push((rng.pick(&tokens[..3]), vec![]));
            }
        }
        // #514: a token without a list beside a transfer of it or x402 in it is an open list,
        // which both sides refuse. Seven times in eight such a token gets a list, from a seed
        // of its own, so that the mandates both sides take stay many
        if !payees_rng.one_in(8) {
            for cap in &caps {
                let reached = !cap.3.is_zero() || allow.iter().any(|(t, s)| *t == cap.0 && [selectors[1], selectors[4]].contains(&s.0));
                if reached && !lists.iter().any(|l| l.0 == cap.0) {
                    lists.push((cap.0, vec![payees_rng.pick(&payee_pool[..3])]));
                }
            }
            // and an id beside its contract's transfer or transferFrom, under its `idAsset`
            for limit in &ids {
                let reached = allow.iter().any(|(t, s)| *t == limit.0 && id_selectors[..2].contains(&s.0));
                let asset = owner_core::kernel::id_asset(limit.0, limit.1);
                if reached && !lists.iter().any(|l| l.0 == asset) {
                    lists.push((asset, vec![payees_rng.pick(&payee_pool[..3])]));
                }
            }
        }
        let until = match rng.below(12) {
            0 => U256::ZERO,
            1 => U256::from(1u64 << 48), // past the field
            _ => U256::from(NOW + 3600 + rng.below(1 << 30)),
        };
        let after = match rng.below(10) {
            0 => until,
            1 => U256::from(NOW + rng.below(3600)),
            _ => U256::ZERO,
        };
        let (max_value, budget) = (amount(&mut rng), amount(&mut rng));
        // One mandate in six: a Safe's transaction, perhaps its batch, and the
        // twelve-word form with a judge; now and then the form without one, a
        // judge nobody knows, other code, the judge twice, or a shorter form
        let mut shapes: Option<Vec<(Address, B256)>> = None;
        if shapes_rng.one_in(6) {
            let rng = &mut shapes_rng;
            allow.push((Address::repeat_byte(0x5a), safe_exec));
            if rng.one_in(2) {
                allow.push((Address::repeat_byte(0x5b), multi_send));
            }
            shapes = match rng.below(10) {
                0 => Some(vec![]),
                1 => Some(vec![(Address::repeat_byte(0xe1), judge_hash)]),
                2 => Some(vec![(judge, B256::repeat_byte(0xe2))]),
                3 => Some(vec![(judge, judge_hash), (judge, judge_hash)]),
                4 => None,
                _ => Some(vec![(judge, judge_hash)]),
            };
        }
        let (ts, mut ss): (Vec<Address>, Vec<alloy::primitives::FixedBytes<4>>) = allow.iter().cloned().unzip();
        if rng.one_in(25) {
            ss.pop(); // a function short of the targets
        }
        let seven = (ts, ss, max_value, budget, until, caps.clone(), after);
        let seven_for_gas = seven.clone();
        // The eleven-word form when there are limits per id (seldom without any, or
        // the limits dropped into a shorter form); the ten-word form one time in five
        let mut init = if let Some(sh) = &shapes {
            let (a, b, c, d, e, f, g) = seven;
            (a, b, c, d, e, f, g, lists.clone(), period, venues.clone(), ids.clone(), sh.clone()).abi_encode_params()
        } else if !ids.is_empty() && !rng.one_in(12) || rng.one_in(80) {
            let (a, b, c, d, e, f, g) = seven;
            (a, b, c, d, e, f, g, lists.clone(), period, venues.clone(), ids.clone()).abi_encode_params()
        } else if rng.one_in(5) {
            let (a, b, c, d, e, f, g) = seven;
            (a, b, c, d, e, f, g, lists.clone(), period, venues.clone()).abi_encode_params()
        } else if lists.is_empty() && !rng.one_in(12) {
            seven.abi_encode_params()
        } else {
            let (a, b, c, d, e, f, g) = seven;
            (a, b, c, d, e, f, g, lists.clone()).abi_encode_params()
        };
        // One mandate in four in the twenty-two-word form (#514): the same terms with a gas price
        // ceiling, mostly a price, now and then 0 or past 64 bits, which both sides refuse
        if gas_rng.one_in(4) {
            let (a, b, c, d, e, f, g) = seven_for_gas;
            let twelve = (a, b, c, d, e, f, g, lists.clone(), period, venues.clone(), ids.clone(), shapes.clone().unwrap_or_default())
                .abi_encode_params();
            // one time in three the twenty-three-word form: paymasters drawn from a pool that holds
            // what install must refuse (the account, zero, a token without a limit, one twice)
            let mut paymasters = Vec::new();
            if gas_rng.one_in(3) {
                let pool: [Address; 4] = [Address::repeat_byte(0xf1), Address::repeat_byte(0xf2), acct, Address::ZERO];
                for _ in 0..1 + gas_rng.below(3) {
                    let pm = if gas_rng.one_in(10) { gas_rng.pick(&pool[2..]) } else { gas_rng.pick(&pool[..2]) };
                    let billed = match (caps.first(), gas_rng.below(4)) {
                        (Some(c), 0 | 1) => (c.0, 1 + u128::from(gas_rng.below(1 << 30))),
                        (_, 2) if gas_rng.one_in(4) => (tokens[2], 7),
                        _ => (Address::ZERO, 0),
                    };
                    if !paymasters.iter().any(|p: &(Address, Address, u128)| p.0 == pm) || gas_rng.one_in(8) {
                        paymasters.push((pm, billed.0, billed.1));
                    }
                }
            }
            init = owner_core::kernel::long_form(&twelve, None, None, &owner_core::kernel::Totals::default(), Some(&owner_core::kernel::Gas { max_fee_per_gas: 1, paymasters }));
            let fee = match gas_rng.below(10) {
                0 => U256::ZERO,
                1 => U256::from(u64::MAX) + U256::from(1),
                _ => U256::from(1 + gas_rng.below(1 << 40)),
            };
            init[672..704].copy_from_slice(&fee.to_be_bytes::<32>());
        }
        // ---- damaged, one time in four
        if rng.one_in(4) {
            match rng.below(4) {
                0 => {
                    let i = rng.below(init.len() as u64) as usize;
                    init[i] ^= 1 << rng.below(8);
                }
                1 => init.truncate(init.len() - 1 - rng.below(31.min(init.len() as u64 - 1)) as usize),
                2 => init.extend_from_slice(&[0u8; 32]),
                _ => {
                    // a word's upper bits: a value the field does not hold, or an offset moved
                    let word = rng.below(init.len() as u64 / 32) as usize;
                    init[word * 32] ^= 0x80;
                }
            }
        }

        // ---- the eleven-word form's last word, which the policy reads by hand: one time
        // in six it is another array's offset, or the count of limits is one more or less.
        // From a seed of its own, so that the other mandates stay what they were.
        if init.len() >= 352 && init[..32] == U256::from(352).to_be_bytes::<32>() && ids_rng.one_in(6) {
            let rng = &mut ids_rng;
            match rng.below(3) {
                0 => {
                    let from = rng.pick(&[0usize, 1, 5, 7, 9]) * 32;
                    let word: [u8; 32] = init[from..from + 32].try_into().unwrap();
                    init[320..352].copy_from_slice(&word);
                }
                kind => {
                    let at = U256::from_be_slice(&init[320..352]);
                    if let Some(at) = usize::try_from(at).ok().filter(|at| *at + 32 <= init.len()) {
                        let count = U256::from_be_slice(&init[at..at + 32]);
                        let moved = if kind == 1 { count + U256::from(1) } else { count.saturating_sub(U256::from(1)) };
                        init[at..at + 32].copy_from_slice(&moved.to_be_bytes::<32>());
                    }
                }
            }
        }

        // ---- the phone: the review of a root operation that installs it
        let perm = alloy::primitives::FixedBytes::<4>::from((0x6d00_0000u32 + case as u32).to_be_bytes());
        let flag = alloy::primitives::FixedBytes::<2>::ZERO;
        let agent_key = (B256::from_slice(&hex::decode(&agent.x[2..]).unwrap()), B256::from_slice(&hex::decode(&agent.y[2..]).unwrap())).abi_encode();
        let entries: Vec<Bytes> = vec![
            (flag, policy, Bytes::from(init.clone())).abi_encode_packed().into(),
            (flag, signer, Bytes::from(agent_key)).abi_encode_packed().into(),
        ];
        let op = PackedUserOp {
            sender: acct,
            nonce: U256::from(case),
            init_code: Bytes::new(),
            // as `permission add` builds it: the install and the grant of `execute`, in one batch
            call_data: kernel::execute_batch_calldata(vec![
                (acct, U256::ZERO, kernel::install_permission_calldata(perm, entries.abi_encode().into(), 1)),
                (acct, U256::ZERO, kernel::grant_execute_calldata(perm)),
            ]),
            account_gas_limits: kernel::pack_gas(300_000, 150_000),
            pre_verification_gas: U256::from(60_000),
            gas_fees: kernel::pack_gas(1, 1),
            paymaster_and_data: Bytes::new(),
        };
        let bytes = request::SignRequest::new(&op, entry, 31337, NOW + 120, None, Default::default(), None).to_bytes();
        let review = open_request_with_build_facts(&bytes, &request::commitment(&bytes), NOW, &[EnrolledAccount::new(31337, entry, acct)]);
        let shown = !matches!(review.verdict, Verdict::Refuse(_));
        let place = MandatePlace {
            account: acct,
            entry_point: entry,
            policy,
            payees_enforced: true,
            trading_enforced: true,
            ids_enforced: true,
            shapes_enforced: true,
            face_enforced: true,
            carry_enforced: true,
        };
        let terms = mandate_terms(&init, &place, &|a| a.to_string());
        // the review signs nothing whose mandate it could not read
        assert!(!shown || terms.is_ok(), "case {case}: signed without terms: {:?}", review.verdict);

        // ---- the chain: the account installs the same bytes
        let id = B256::right_padding_from(perm.as_slice());
        let data = onInstallCall { data: [id.as_slice(), &init[..]].concat().into() }.abi_encode();
        let tx = json!({"from": account, "to": policy, "data": Bytes::from(data).to_string(), "gas": "0x989680"});
        let hash = chain.rpc("eth_sendTransaction", json!([tx]));
        let started = Instant::now();
        let installed = loop {
            let r = chain.rpc("eth_getTransactionReceipt", json!([hash]));
            if !r.is_null() {
                break r["status"] == "0x1";
            }
            assert!(started.elapsed() < Duration::from_secs(10), "case {case}: no receipt");
            std::thread::sleep(Duration::from_millis(5));
        };

        match (shown, installed) {
            (false, false) => neither += 1,
            // Installed, and not shown. Two known reasons. Bytes the policy decodes although
            // they are not the one encoding of their values. And a budget period of one
            // second (#568), under which the policy validates nothing: that reason is held
            // to the period the policy stored. An open payee list, a token without one
            // beside its transfer or x402 in it, both refuse since #514. Any other reason
            // is a review that refuses a mandate it should show.
            (false, true) => {
                chain_only += 1;
                let no_window = matches!(&review.verdict, Verdict::Refuse(why) if why.contains("budget period is one second"))
                    && periodCall::abi_decode_returns(&chain.call(&chain.addr("agentPolicy"), periodCall { account: acct, id }.abi_encode())).unwrap().seconds_ == 1;
                one_second += u64::from(no_window);
                assert!(
                    no_window || matches!(&review.verdict, Verdict::Refuse(why) if why.contains("not canonical")),
                    "case {case}: the review refuses a mandate the policy installs: {:?}",
                    review.verdict
                );
            }
            // Shown, and the install fails: nothing would be granted, but the owner would have
            // signed for a screen that did not come true. The review refuses whatever the
            // policy's install refuses, so there is no such mandate.
            (true, false) => panic!("case {case}: the review shows a mandate the policy refuses to install: {:?}", terms.unwrap()),
            (true, true) => {
                both += 1;
                let t = terms.unwrap();
                match u64::try_from(U256::from_be_slice(&init[..32])).unwrap_or(0) / 32 {
                    10 => with_period += 1,
                    11 => with_ids += 1,
                    12 => with_shapes += 1,
                    22 => with_gas += 1,
                    23 => with_paymasters += 1,
                    _ => {}
                }
                // the gas price ceiling: the one the review read, or none
                let ceiling = maxFeePerGasCall::abi_decode_returns(&chain.call(&chain.addr("agentPolicy"), maxFeePerGasCall { account: acct, id }.abi_encode())).unwrap();
                assert_eq!(ceiling, t.max_fee_per_gas, "case {case}: the gas price ceiling");
                // each paymaster of the pool: named exactly as the review read it
                let mut probe_paymasters = vec![Address::repeat_byte(0xf1), Address::repeat_byte(0xf2), acct];
                for p in &t.paymasters {
                    if !probe_paymasters.contains(&p.0) {
                        probe_paymasters.push(p.0);
                    }
                }
                for pm in probe_paymasters {
                    let call = paymasterCall { account: acct, id, paymaster: pm };
                    let pin = paymasterCall::abi_decode_returns(&chain.call(&chain.addr("agentPolicy"), call.abi_encode())).unwrap();
                    let read = t.paymasters.iter().find(|p| p.0 == pm);
                    assert_eq!(
                        (pin.named, pin.token, u128::try_from(pin.price).unwrap()),
                        read.map_or((false, Address::ZERO, 0), |p| (true, p.1, p.2)),
                        "case {case}: the paymaster {pm}"
                    );
                }
                let c = configsCall::abi_decode_returns(&chain.call(&chain.addr("agentPolicy"), configsCall { account: acct, id }.abi_encode())).unwrap();
                assert_eq!(
                    (U256::from(c.validUntil), U256::from(c.validAfter), U256::from(c.maxValuePerOp), U256::from(c.budget), c.spent),
                    (U256::from(t.valid_until), U256::from(t.valid_after), t.max_value, t.budget, 0),
                    "case {case}: the window and the native limits"
                );
                // The probes: the generator's pools, and whatever the review read in this
                // case, which damage may have moved outside them.
                let mut probe_targets = targets.to_vec();
                let mut probe_selectors = selectors.to_vec();
                for (a, s) in &t.allow {
                    if !probe_targets.contains(a) {
                        probe_targets.push(*a);
                    }
                    if !probe_selectors.contains(&s.0) {
                        probe_selectors.push(s.0);
                    }
                }
                // the period: the one the review read, or none
                let on = periodCall::abi_decode_returns(&chain.call(&chain.addr("agentPolicy"), periodCall { account: acct, id }.abi_encode())).unwrap();
                assert_eq!(on.seconds_, t.trading.as_ref().map_or(0, |p| p.0), "case {case}: the budget period");
                assert!(t.trading.as_ref().map_or(true, |p| p.1.is_empty()), "case {case}: a venue no chain has");
                // every id probed: limited exactly when the review lists it, and to that
                let mut probe_ids: Vec<(Address, U256)> = id_contracts[..3].iter().flat_map(|c| id_pool.iter().map(|i| (*c, *i))).collect();
                probe_ids.extend(t.ids.iter().map(|i| (i.0, i.1)).filter(|p| !id_contracts[..3].contains(&p.0) || !id_pool.contains(&p.1)));
                for (token, token_id) in probe_ids {
                    let key = Address::from_word(B256::from_slice(&chain.call(&chain.addr("agentPolicy"), idAssetCall { token, id: token_id }.abi_encode())));
                    let l = tokenLimitCall::abi_decode_returns(&chain.call(&chain.addr("agentPolicy"), tokenLimitCall { account: acct, id, token: key }.abi_encode())).unwrap();
                    // its payee list, under the key the policy and the review both compute (#514)
                    assert_eq!(key, owner_core::kernel::id_asset(token, token_id), "case {case}: the key of {token} id {token_id}");
                    let list = t.payees.iter().find(|p| p.0 == key);
                    match t.ids.iter().find(|i| (i.0, i.1) == (token, token_id)) {
                        Some(i) => {
                            assert_eq!(
                                (l.set, U256::from(l.maxPerOp), U256::from(l.budget), l.spent, l.payeesOnly, l.domainSeparator),
                                (true, i.2, i.3, 0, list.is_some(), B256::ZERO),
                                "case {case}: the limits of {token} id {token_id}"
                            );
                            for payee in &payee_pool[..3] {
                                let call = payeeAllowedCall { account: acct, id, token: key, payee: *payee };
                                let on_chain = U256::from_be_slice(&chain.call(&chain.addr("agentPolicy"), call.abi_encode())) == U256::from(1);
                                assert_eq!(on_chain, list.map_or(true, |l| l.1.contains(payee)), "case {case}: {token} id {token_id} to {payee}");
                            }
                        }
                        None => assert!(!l.set, "case {case}: {token} id {token_id} has a limit the review did not read"),
                    }
                }
                let mut probe_tokens = tokens[..3].to_vec();
                probe_tokens.extend(t.tokens.iter().map(|c| c.0).filter(|a| !tokens.contains(a)));
                let mut probe_payees = payee_pool[..3].to_vec();
                for p in t.payees.iter().flat_map(|l| &l.1) {
                    if !probe_payees.contains(p) {
                        probe_payees.push(*p);
                    }
                }
                // every call probed: allowed exactly when the review lists it
                for target in probe_targets {
                    for selector in probe_selectors.iter().copied() {
                        let call = isAllowedCall { account: acct, id, target, selector: selector.into() };
                        let on_chain = U256::from_be_slice(&chain.call(&chain.addr("agentPolicy"), call.abi_encode())) == U256::from(1);
                        assert_eq!(on_chain, t.allow.contains(&(target, selector.into())), "case {case}: {target} {selector:02x?}");
                    }
                }
                for token in &probe_tokens {
                    let raw = chain.call(&chain.addr("agentPolicy"), tokenLimitCall { account: acct, id, token: *token }.abi_encode());
                    let l = tokenLimitCall::abi_decode_returns(&raw).unwrap();
                    let cap = t.tokens.iter().find(|c| c.0 == *token);
                    assert_eq!(l.set, cap.is_some(), "case {case}: whether {token} is limited");
                    let list = t.payees.iter().find(|p| p.0 == *token);
                    if let Some(cap) = cap {
                        assert_eq!((U256::from(l.maxPerOp), U256::from(l.budget), l.domainSeparator, l.spent), (cap.1, cap.2, cap.3, 0), "case {case}: the limits of {token}");
                        assert_eq!(l.payeesOnly, list.is_some(), "case {case}: whether {token} has a payee list");
                    }
                    for payee in &probe_payees {
                        let call = payeeAllowedCall { account: acct, id, token: *token, payee: *payee };
                        let on_chain = U256::from_be_slice(&chain.call(&chain.addr("agentPolicy"), call.abi_encode())) == U256::from(1);
                        // without a list a token may reach anyone; with one, the listed and no other
                        assert_eq!(on_chain, list.map_or(true, |l| l.1.contains(payee)), "case {case}: {token} to {payee}");
                    }
                }
            }
        }
    }
    eprintln!(
        "mandates: {cases}; shown and installed {both} ({with_period} with a period, {with_ids} with limits per id, {with_shapes} with a shape judge, {with_gas} with a gas price ceiling, {with_paymasters} naming paymasters), installed and not shown {chain_only} ({one_second} for a period of one second), neither {neither}"
    );
    // the twelve-word form is shown and installed too, once there are cases enough
    assert!(cases < 200 || with_shapes > 0, "no mandate with a shape judge was shown and installed");
    assert!(cases < 200 || with_gas > 0, "no mandate with a gas price ceiling was shown and installed");
    assert!(cases < 2000 || with_paymasters > 0, "no mandate naming paymasters was shown and installed");
    assert!(cases < 200 || one_second > 0, "no mandate with a period of one second was installed and not shown");
    // the generator reaches each side's yes and no, and the one-way difference between them
    assert!(both * 7 >= cases && neither * 5 >= cases && chain_only * 100 >= cases, "the generator has drifted: {both} / {chain_only} / {neither}");
}

/// #283: an account that cannot pay for its deployment is told so in the
/// chain's gas token (ETH here; USDC on Arc, from owner-core's facts), before
/// anything is signed.
#[test]
fn an_unfunded_account_is_told_what_it_lacks() {
    let chain = chain_or_skip!("unfunded");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let cfg = chain.config("agent.json", &base_cfg(&owner, &agent, &counter, far_future(&chain)));
    let before = chain.rpc("eth_blockNumber", json!([]));
    let refused = chain.fails(&["demo", "--agent", &cfg]);
    // any wallet can pay for the creation: the refusal does not send the user to a gas wallet they may not have
    assert!(
        refused.contains("holds no ETH to pay for its deployment: send some to that address from any wallet")
            && refused.contains("(`account fund` sends it from a gas wallet)"),
        "{refused}"
    );
    assert_eq!(chain.rpc("eth_blockNumber", json!([])), before, "nothing was sent");
}

/// The two networks deployed on 2026-12-19, each on a local chain that
/// answers its id, with the harness's contracts recorded for it: `account
/// status` names the chain, and an account that cannot pay for its
/// deployment is told so in that chain's gas token, tBNB on BNB Smart Chain
/// testnet and ETH on Arbitrum Sepolia (owner-core's facts).
#[test]
fn bsc_testnet_and_arbitrum_sepolia_are_named_with_their_gas_tokens() {
    for (id, name, gas) in [(97, "BNB Smart Chain testnet", "tBNB"), (421614, "Arbitrum Sepolia", "ETH")] {
        let id_arg = id.to_string();
        let chain = chain_or_skip!("named", &["--chain-id", &id_arg]);
        let path = chain.dir.join("deployments.json");
        let mut dep: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        dep["chainId"] = json!(id);
        std::fs::write(&path, dep.to_string()).unwrap();
        let (owner, agent) = (key(1), key(2));
        let cfg = chain.config("agent.json", &base_cfg(&owner, &agent, &chain.addr("demoCounter"), far_future(&chain)));
        let status = chain.ok(&["account", "status", "--agent", &cfg]);
        assert!(status.contains(&format!("chain:          {id} ({name})")), "{status}");
        let refused = chain.fails(&["demo", "--agent", &cfg]);
        assert!(refused.contains(&format!("holds no {gas} to pay for its deployment")), "{refused}");
    }
}

/// An account created from the owner's key alone (`ownerKeyOnly`, #251
/// decision 3): its address does not depend on the mandate; the agent is
/// refused, with the owner's two steps named, until the account exists and
/// has a mandate; `account create` and `permission add` give it one. The
/// owner's `permission add` before `account create` is refused too.
#[test]
fn owner_key_only_account() {
    let chain = chain_or_skip!("ownerkeyonly");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    let with = |name: &str, permission: &str, allow: Vec<(String, &'static str)>, salt: &str, owner_key_only: bool| {
        let path = chain.config(name, &Cfg {
            owner: &owner, agent: &agent, permission, allow, account: None, recovery: None, valid_after: 0,
            valid_until: until, tokens: Value::Null,
        });
        let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        v["salt"] = json!(salt);
        if owner_key_only {
            v["ownerKeyOnly"] = json!(true);
        }
        std::fs::write(&path, serde_json::to_string_pretty(&v).unwrap()).unwrap();
        path
    };
    let account_of = |cfg: &str| {
        let init = chain.ok(&["account", "init-data", "--agent", cfg]);
        init.lines().find_map(|l| l.strip_prefix("account:")).unwrap().trim().to_string()
    };
    let one = with("one.json", "0x6f6b6f31", vec![(counter.clone(), INCREMENT)], "0x0", true);
    let other = with("other.json", "0x6f6b6f32", vec![(counter.clone(), INCREMENT), (counter.clone(), "0x00000000")], "0x0", true);
    let old_form = with("old.json", "0x6f6b6f31", vec![(counter.clone(), INCREMENT)], "0x0", false);
    // the address follows from the owner's key, not from the mandate
    let account = account_of(&one);
    assert_eq!(account_of(&other), account, "another first mandate, the same account");
    assert_ne!(account_of(&old_form), account, "the form with the mandate in it is another account");

    // the agent before the account exists: refused, and told what comes first
    chain.ok(&["account", "fund", "--agent", &one, "--wei", "1000000000000000000"]);
    let refused = chain.fails(&["demo", "--agent", &one]);
    assert!(refused.contains("account create") && refused.contains("permission add"), "{refused}");
    // created, the account has the owner's key and no mandate: the agent is still refused
    chain.ok(&["account", "create", "--agent", &one]);
    assert!(chain.rpc("eth_getCode", json!([account, "latest"])).as_str().unwrap().len() > 2, "no code at {account}");
    assert!(chain.fails(&["account", "create", "--agent", &one]).contains("exists already"));
    let before = chain.counter();
    chain.fails(&["demo", "--agent", &one]);
    assert_eq!(chain.counter(), before);
    // the owner installs the first mandate; then the agent acts under it
    chain.ok(&["permission", "add", "--agent", &one]);
    chain.ok(&["demo", "--agent", &one]);
    assert_eq!(chain.counter(), before + U256::from(1));

    // the owner, too, waits for the account: `permission add` first is refused, and names the step
    let fresh = with("fresh.json", "0x6f6b6f33", vec![(counter.clone(), INCREMENT)], "0x1", true);
    let second = account_of(&fresh);
    assert_ne!(second, account);
    let refused = chain.fails(&["permission", "add", "--agent", &fresh]);
    assert!(refused.contains("account create"), "{refused}");
    assert_eq!(chain.rpc("eth_getCode", json!([second, "latest"])).as_str().unwrap(), "0x", "nothing created");

    // #405: an account created with its first mandate by `account create`, a plain call of the factory and
    // no operation: `permission show --installed` reads the mandate's entry from the creation
    chain.ok(&["account", "create", "--agent", &old_form]);
    let shown = chain.ok(&["permission", "show", "--agent", &old_form, "--installed", "--check"]).to_lowercase();
    let (_, list) = shown.split_once("installed:      by the transaction 0x").expect(&shown);
    assert!(list.contains(&format!("  ok allow           {counter} {INCREMENT}\n").to_lowercase()) && !shown.contains("diff "), "{shown}");
    // the one made from the owner's key alone got its mandate in an operation
    let shown = chain.ok(&["permission", "show", "--agent", &one, "--installed", "--check"]).to_lowercase();
    let (_, list) = shown.split_once("installed:      by the transaction 0x").expect(&shown);
    assert!(list.contains(&format!("  ok allow           {counter} {INCREMENT}\n").to_lowercase()) && !shown.contains("diff "), "{shown}");
}

// ---------------------------------------------------------------- the MCP server

/// `agent-signer mcp` on pipes: one JSON-RPC message per line each way. Its
/// standard error goes to a file, where the test counts what was signed.
struct Mcp {
    child: Child,
    lines: std::sync::mpsc::Receiver<String>,
    log: PathBuf,
    next: u64,
}

impl Mcp {
    /// The server for `cfg`, with this chain's `.env` unless `env` names another.
    fn start(chain: &Chain, cfg: &str, env: Option<&Path>, limits: &[&str]) -> Mcp {
        Mcp::start_with(chain, cfg, env, limits, &[])
    }

    /// As `start`, with these variables set in the server's environment.
    fn start_with(chain: &Chain, cfg: &str, env: Option<&Path>, limits: &[&str], vars: &[(&str, &str)]) -> Mcp {
        let log = chain.dir.join(format!("mcp-{}.log", free_port()));
        let default_env = chain.dir.join(".env");
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_agent-signer"));
        cmd.args(["mcp", "--agent", cfg, "--env-file", env.unwrap_or(&default_env).to_str().unwrap()]).args(limits);
        for var in ["BASE_SEPOLIA_RPC_URL", "RPC_URL", "BUNDLER_URL", "GAS_WALLET_KEYFILE", "GAS_TOKEN_PAYMASTER", "RPC_TIMEOUT_SECS", "AGENT_SIGNER_MCP_MAX_WEI", "AGENT_SIGNER_MCP_MAX_PAYMENT"] {
            cmd.env_remove(var);
        }
        cmd.envs(vars.iter().copied());
        let mut child =
            cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(std::fs::File::create(&log).unwrap()).spawn().unwrap();
        let out = BufReader::new(child.stdout.take().unwrap());
        let (tx, lines) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for line in out.lines() {
                if tx.send(line.unwrap()).is_err() {
                    break;
                }
            }
        });
        Mcp { child, lines, log, next: 0 }
    }

    fn say(&mut self, line: &str) {
        writeln!(self.child.stdin.as_mut().unwrap(), "{line}").unwrap();
    }

    /// The next line on the server's standard output: one JSON object, or the test fails.
    fn answer(&mut self) -> Value {
        let line = self
            .lines
            .recv_timeout(Duration::from_secs(180))
            .unwrap_or_else(|_| panic!("no answer from the MCP server; its standard error:\n{}", self.stderr()));
        serde_json::from_str(&line).unwrap_or_else(|e| panic!("not JSON on the MCP server's standard output ({e}): {line}"))
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        self.next += 1;
        let id = self.next;
        self.say(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}).to_string());
        let answer = self.answer();
        assert_eq!(answer["id"], json!(id), "{answer}");
        answer
    }

    fn init(&mut self) {
        let init = self.request("initialize", json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "0"}}));
        assert!(init["result"].is_object(), "{init}");
        self.say(r#"{"jsonrpc": "2.0", "method": "notifications/initialized"}"#);
    }

    /// A tool's text, and whether it is the tool's error.
    fn call(&mut self, tool: &str, args: Value) -> (String, bool) {
        let answer = self.request("tools/call", json!({"name": tool, "arguments": args}));
        let result = &answer["result"];
        assert!(result["content"][0]["type"] == "text", "{tool}: {answer}");
        (result["content"][0]["text"].as_str().unwrap().to_string(), result["isError"] == json!(true))
    }

    fn ok(&mut self, tool: &str, args: Value) -> String {
        let (text, error) = self.call(tool, args);
        assert!(!error, "{tool} failed: {text}\n{}", self.stderr());
        text
    }

    fn fails(&mut self, tool: &str, args: Value) -> String {
        let (text, error) = self.call(tool, args);
        assert!(error, "{tool} was expected to fail: {text}");
        text
    }

    fn stderr(&self) -> String {
        std::fs::read_to_string(&self.log).unwrap_or_default()
    }

    /// Operations the server has hashed for signing so far.
    fn signed(&self) -> usize {
        self.stderr().matches("userOpHash:").count()
    }
}

impl Drop for Mcp {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The MCP server (docs/MCP_SERVER.md): the wire, the five tools and no
/// other, each tool on a local chain, the mandate's refusal as the tool's
/// error, and the server's own refusals before anything is signed.
#[test]
fn the_mcp_server_serves_the_agents_tools_and_no_other() {
    let chain = chain_or_skip!("mcp");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let policy = chain.addr("agentPolicy");
    let until = far_future(&chain);
    let deployed = chain.send_from(FACILITATOR, None, hex::decode(chain.code["mockUsdcInitCode"].as_str().unwrap().trim_start_matches("0x")).unwrap());
    let usdc = deployed["contractAddress"].as_str().unwrap().to_string();
    let cfg_for = |name: &str, account: Option<String>| {
        chain.config(
            name,
            &Cfg {
                allow: vec![(counter.clone(), INCREMENT), (policy.clone(), X402_AUTHORIZE), (policy.clone(), X402_RECLAIM)],
                account,
                tokens: json!([{"token": usdc, "maxPerOp": "1000000", "budget": "2000000", "x402": true, "payees": [PAYEE]}]),
                ..base_cfg(&owner, &agent, &counter, until)
            },
        )
    };
    let account = chain.deploy(&cfg_for("agent.json", None));
    let cfg = cfg_for("pinned.json", Some(account.clone()));
    chain.send_from(FACILITATOR, Some(&usdc), mintCall { to: account.parse().unwrap(), amount: U256::from(10_000_000u64) }.abi_encode());
    let payee_balance =
        || U256::from_be_slice(&chain.call(&usdc, balanceOfCall { account: PAYEE.parse::<Address>().unwrap() }.abi_encode()));

    let max_payment = format!("{usdc}:300000");
    // the x402 stand-ins listen on 127.0.0.1, which only --allow-private-urls reaches
    let reach = ["--allow-private-urls", "--fetch-timeout", "3"];
    let mut mcp = Mcp::start(&chain, &cfg, None, &[&["--max-wei", "500", "--max-payment", &max_payment][..], &reach].concat());

    // ---- the wire
    // before `initialize`, a ping is answered and nothing else
    let early = mcp.request("tools/list", json!({}));
    assert_eq!(early["error"]["code"], -32002, "{early}");
    assert_eq!(mcp.request("ping", json!({}))["result"], json!({}));
    // a line that is not JSON, a batch, a message without the version
    mcp.say(r#"{"jsonrpc": "2.0", "id": 1, "method""#);
    let garbled = mcp.answer();
    assert!(garbled["error"]["code"] == -32700 && garbled["id"].is_null(), "{garbled}");
    mcp.say(r#"[{"jsonrpc": "2.0", "id": 1, "method": "ping"}]"#);
    let batch = mcp.answer();
    assert_eq!(batch["error"]["code"], -32600, "{batch}");
    mcp.say(r#"{"id": 7, "method": "ping"}"#);
    let unversioned = mcp.answer();
    assert!(unversioned["error"]["code"] == -32600 && unversioned["id"] == 7, "{unversioned}");
    // #402: a line built to overflow the JSON parser's stack (RUSTSEC-2026-0650, the advisory's own
    // input: `serde_json` 1.0.154 let it past its depth limit, and the process died) is answered
    // as a line the server does not take, and the server goes on
    let mut nested = "1".to_string();
    for _ in 0..400 {
        let text = format!("{}{nested}{}", "[".repeat(120), "]".repeat(120)).replace('\\', "\\u005c").replace('"', "\\u0022");
        nested = format!(r#"{{"$serde_json::private::RawValue":"{text}"}}"#);
    }
    mcp.say(&nested);
    let deep = mcp.answer();
    assert!(deep["error"]["code"] == -32700 || deep["error"]["code"] == -32600, "{}", deep.to_string().chars().take(300).collect::<String>());
    assert_eq!(mcp.request("ping", json!({}))["result"], json!({}));
    // the version: the client's where the server speaks it, else the server's newest
    let init = mcp.request("initialize", json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "0"}}));
    assert_eq!(init["result"]["protocolVersion"], "2025-06-18", "{init}");
    assert_eq!(init["result"]["capabilities"]["tools"], json!({"listChanged": false}), "{init}");
    let later = mcp.request("initialize", json!({"protocolVersion": "2099-01-01", "capabilities": {}, "clientInfo": {"name": "test", "version": "0"}}));
    assert_eq!(later["result"]["protocolVersion"], "2025-11-25", "{later}");
    // the instructions open with what no other server offers, within Claude Code's 4,096 characters
    let instructions = init["result"]["instructions"].as_str().unwrap();
    assert!(instructions.chars().count() <= 4096, "{} characters", instructions.chars().count());
    let first = instructions.split(". ").next().unwrap();
    assert!(first.contains("a key held in hardware") && first.contains("enforced on chain by the owner's mandate"), "{first}");
    // a notification is not answered: the next line is the ping's
    mcp.say(r#"{"jsonrpc": "2.0", "method": "notifications/initialized"}"#);
    assert_eq!(mcp.request("ping", json!({}))["result"], json!({}));
    let unknown = mcp.request("resources/list", json!({}));
    assert_eq!(unknown["error"]["code"], -32601, "{unknown}");

    // ---- the five tools as the design annotates them, and no owner tool. A tool added
    // later fails this until the list is changed on purpose
    let listed = mcp.request("tools/list", json!({}));
    let tools = listed["result"]["tools"].as_array().unwrap();
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["account_status", "mandate_show", "send_call", "pay_x402", "x402_reclaim"]);
    let tool = |name: &str| tools.iter().find(|t| t["name"] == name).unwrap().clone();
    let confirm = "anthropic/requiresUserInteraction";
    for name in ["account_status", "mandate_show"] {
        let t = tool(name);
        assert!(t["annotations"]["readOnlyHint"] == true && t["annotations"]["destructiveHint"] == false, "{t}");
        assert!(t["_meta"][confirm].is_null() && t["inputSchema"]["properties"] == json!({}), "{t}");
    }
    for name in ["send_call", "pay_x402"] {
        let t = tool(name);
        assert!(t["annotations"]["readOnlyHint"] == false && t["annotations"]["destructiveHint"] == true, "{t}");
        assert_eq!(t["_meta"][confirm], true, "{t}");
    }
    let reclaim = tool("x402_reclaim");
    let a = &reclaim["annotations"];
    assert!(a["readOnlyHint"] == false && a["destructiveHint"] == false && a["idempotentHint"] == true, "{reclaim}");
    // send_call has no field for the root path or another key
    let send_call = tool("send_call");
    let mut fields: Vec<&str> = send_call["inputSchema"]["properties"].as_object().unwrap().keys().map(String::as_str).collect();
    fields.sort_unstable();
    assert_eq!(fields, ["data", "sponsored", "target", "value"]);
    assert_eq!(send_call["inputSchema"]["additionalProperties"], false);
    // pay_x402: the request's method and body and the option named, beside the URL and the cap (#488); no path
    let pay = tool("pay_x402");
    let mut fields: Vec<&str> = pay["inputSchema"]["properties"].as_object().unwrap().keys().map(String::as_str).collect();
    fields.sort_unstable();
    assert_eq!(fields, ["data", "max_amount", "method", "option", "sponsored", "url"]);
    assert_eq!(pay["inputSchema"]["additionalProperties"], false);
    // an owner's command cannot be called by name either
    let rotate = mcp.request("tools/call", json!({"name": "permission_rotate", "arguments": {}}));
    assert_eq!(rotate["error"]["code"], -32602, "{rotate}");

    // ---- each tool
    let status = mcp.ok("account_status", json!({}));
    assert!(status.to_lowercase().contains(&account.to_lowercase()), "{status}");
    assert!(status.contains("deployed:       true") && status.contains("permission:     0x74657331 installed"), "{status}");
    let mandate = mcp.ok("mandate_show", json!({}));
    assert!(mandate.contains("ok agent key") && !mandate.contains("DIFF"), "{mandate}");
    let before = chain.counter();
    let sent: Value = serde_json::from_str(&mcp.ok("send_call", json!({"target": counter, "data": INCREMENT}))).unwrap();
    assert!(sent["userOpHash"].as_str().unwrap().len() == 66 && sent["tx"].as_str().unwrap().len() == 66, "{sent}");
    assert_eq!(chain.counter(), before + U256::from(1));

    // the mandate's refusal is the tool's error: a transfer to an outsider
    let refused = mcp.fails("send_call", json!({"target": "0x000000000000000000000000000000000000dEaD", "value": "1"}));
    assert!(refused.contains("EntryPoint rejected the operation") && refused.contains("3e4983f6"), "{refused}");

    // a bundler that takes the operation and drops the connection: the tool's error says that it
    // may still be included, here it was, and the bundler's address does not reach the client
    let dropping = fake_bundler_with(chain.url.clone(), chain.addr("entryPoint"), FakeBundler::TakesAndDrops);
    let env = chain.dir.join("dropping.env");
    std::fs::write(&env, format!("RPC_URL={}\nBUNDLER_URL={dropping}\n", chain.url)).unwrap();
    let before = chain.counter();
    let mut through = Mcp::start_with(&chain, &cfg, Some(&env), &[], &[]);
    through.init();
    let open = through.fails("send_call", json!({"target": counter, "data": INCREMENT}));
    assert!(open.contains("went out and was not seen included: it may still be included") && !open.contains(&dropping), "{open}");
    assert_eq!(chain.counter(), before + U256::from(1));

    // the server's refusals, before anything is signed: a value above --max-wei, a
    // root-shaped argument, a path, a URL that is not of the web
    let before = (chain.counter(), mcp.signed());
    let capped = mcp.fails("send_call", json!({"target": counter, "value": "501", "data": INCREMENT}));
    assert!(capped.contains("more than this server's --max-wei 500; nothing was signed"), "{capped}");
    let rooted = mcp.fails("send_call", json!({"target": counter, "data": INCREMENT, "root": true}));
    assert!(rooted.contains("`send_call` takes no argument `root`") && rooted.contains("no tool signs with the owner's key"), "{rooted}");
    let pathed = mcp.fails("account_status", json!({"agent": "/etc/passwd"}));
    assert!(pathed.contains("`account_status` takes no argument `agent`") && pathed.contains("no tool takes a path"), "{pathed}");
    let filed = mcp.fails("pay_x402", json!({"url": "file:///etc/passwd", "max_amount": "1"}));
    assert!(filed.contains("must be an http or https URL; nothing was fetched"), "{filed}");
    assert_eq!((chain.counter(), mcp.signed()), before, "nothing was signed");

    // ---- x402: paid within the limits, and the result says what the server sent
    let settle = Arc::new(AtomicBool::new(true));
    let url = x402_server(chain.url.clone(), usdc.clone(), 250_000, settle.clone(), 60);
    let paid: Value = serde_json::from_str(&mcp.ok("pay_x402", json!({"url": url, "max_amount": "250000"}))).unwrap();
    assert!(paid["fromServer"]["status"] == 200 && paid["fromServer"]["body"] == "paid content", "{paid}");
    assert_eq!(paid["bodyCut"], false, "{paid}");
    assert_eq!(paid["payment"]["amount"], "250000", "{paid}");
    assert!(paid["registration"]["tx"].as_str().is_some_and(|t| t.len() == 66), "{paid}");
    // a settlement was reported: nothing is said to be left booked (#405)
    assert!(paid["booked"].is_null() && paid["fromServer"]["settlement"].is_object(), "{paid}");
    assert_eq!(payee_balance(), U256::from(250_000));
    // a price above the model's max_amount, or above the server's --max-payment: refused
    // before anything is registered
    let before = mcp.signed();
    // (#488: each option a limit refuses is passed over with its reason, and with none left nothing is registered)
    let nothing = "no payment option this account can pay; nothing was registered or signed (option 0: the server asks ";
    let over = mcp.fails("pay_x402", json!({"url": url, "max_amount": "249999"}));
    assert!(over.starts_with(nothing) && over.ends_with("more than max_amount 249999)"), "{over}");
    let dear = x402_server(chain.url.clone(), usdc.clone(), 400_000, settle.clone(), 60);
    let over = mcp.fails("pay_x402", json!({"url": dear, "max_amount": "1000000"}));
    assert!(over.starts_with(nothing) && over.ends_with("more than this server's --max-payment 300000)"), "{over}");
    assert_eq!(mcp.signed(), before, "nothing was registered");
    // a token the ceiling does not name, set here by its variable, as an MCP bundle sets it
    let mut other = Mcp::start_with(
        &chain,
        &cfg,
        None,
        &["--allow-private-urls"],
        &[("AGENT_SIGNER_MCP_MAX_PAYMENT", "0x0000000000000000000000000000000000000001:1000000")],
    );
    other.init();
    let unnamed = other.fails("pay_x402", json!({"url": url, "max_amount": "250000"}));
    assert!(
        unnamed.contains("nothing was registered or signed") && unnamed.ends_with("a token this server's AGENT_SIGNER_MCP_MAX_PAYMENT does not name)"),
        "{unnamed}"
    );
    assert_eq!(other.signed(), 0);
    assert_eq!(payee_balance(), U256::from(250_000));

    // a registration the server does not settle is the tool's error, then reclaimed
    settle.store(false, Ordering::SeqCst);
    let (text, error) = mcp.call("pay_x402", json!({"url": url, "max_amount": "250000"}));
    let unsettled: Value = serde_json::from_str(&text).unwrap();
    assert!(error && unsettled["fromServer"]["status"] == 402 && unsettled["registration"]["tx"].is_string(), "{text}");
    // #405: the result says, in the server's own field and not under fromServer, that the amount is booked
    assert!(unsettled["booked"].as_str().is_some_and(|b| b.contains("stays booked against the mandate") && b.contains("x402_reclaim")), "{text}");
    assert!(mcp.ok("mandate_show", json!({})).contains("(spent 500000)"));
    // #405: before it expires, a reclaim returns nothing and names what it left, each with its reason
    let whys = |r: &Value| -> Vec<String> { r["left"].as_array().unwrap().iter().map(|l| l["why"].as_str().unwrap().to_string()).collect() };
    let early: Value = serde_json::from_str(&mcp.ok("x402_reclaim", json!({"from_block": 0}))).unwrap();
    assert!(early["reclaimed"] == json!([]) && early["chainTime"].is_u64(), "{early}");
    assert_eq!(whys(&early), ["settled", "not expired"], "{early}");
    assert!(early["left"][1]["amount"] == "250000" && early["left"][1]["validBefore"] == unsettled["payment"]["validBefore"], "{early}");
    chain.advance(300);
    let reclaimed: Value = serde_json::from_str(&mcp.ok("x402_reclaim", json!({"from_block": 0}))).unwrap();
    assert!(reclaimed["reclaimed"].as_array().unwrap().len() == 1 && reclaimed["fromBlock"] == 0, "{reclaimed}");
    assert_eq!(whys(&reclaimed), ["settled"], "{reclaimed}");
    let again: Value = serde_json::from_str(&mcp.ok("x402_reclaim", json!({"from_block": 0}))).unwrap();
    assert_eq!(again["reclaimed"], json!([]), "{again}");
    assert!(mcp.ok("mandate_show", json!({})).contains("(spent 250000)"));

    // ---- how far pay_x402 reaches, with nothing signed: a redirect is returned as sent, not followed
    let before = mcp.signed();
    let elsewhere = http_stub(|_| Some("HTTP/1.1 200 OK\r\nContent-Length: 8\r\nConnection: close\r\n\r\nfollowed".to_string()));
    let moved = http_stub(move |_| Some(format!("HTTP/1.1 302 Found\r\nLocation: {elsewhere}/\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")));
    let redirect: Value = serde_json::from_str(&mcp.ok("pay_x402", json!({"url": moved, "max_amount": "1"}))).unwrap();
    assert!(redirect["fromServer"]["status"] == 302 && redirect["fromServer"]["body"] == "", "{redirect}");
    // a body past 64 KiB is cut there, the rest unread, and the result says so
    let large = http_stub(|_| Some(format!("HTTP/1.1 200 OK\r\nContent-Length: 200000\r\nConnection: close\r\n\r\n{}", "a".repeat(200_000))));
    let cut: Value = serde_json::from_str(&mcp.ok("pay_x402", json!({"url": large, "max_amount": "1"}))).unwrap();
    let kept = cut["fromServer"]["body"].as_str().unwrap().len();
    assert!(cut["bodyCut"] == true && kept == 65_536, "bodyCut {}, {kept} bytes", cut["bodyCut"]);
    // a server that takes the connection and never answers: the timeout is the tool's error,
    // and the server answers the next request
    let silent = http_stub(|_| None);
    let started = Instant::now();
    let hung = mcp.fails("pay_x402", json!({"url": silent, "max_amount": "1"}));
    assert!(hung.contains("operation timed out") && started.elapsed() < Duration::from_secs(30), "{hung}");
    assert_eq!(mcp.request("ping", json!({}))["result"], json!({}));
    assert!(mcp.ok("account_status", json!({})).contains("deployed:       true"));
    assert_eq!(mcp.signed(), before, "nothing was signed");

    // ---- started without --allow-private-urls: an address that is not globally routable unicast
    // is refused with its reason, before anything is fetched or signed. A name is resolved first
    // (localhost), and an IPv4 address carried in IPv6 is judged as itself
    let kept_cfg = chain.dir.join("kept.json");
    std::fs::copy(&cfg, &kept_cfg).unwrap();
    let mut strict = Mcp::start(&chain, kept_cfg.to_str().unwrap(), None, &["--fetch-timeout", "3"]);
    strict.init();
    let refused = [
        (url.as_str(), "loopback"),
        ("http://localhost:8545/", "loopback"),
        ("http://2130706433/", "loopback"),
        ("http://[::1]/", "loopback"),
        ("http://[::ffff:127.0.0.1]/", "loopback"),
        // NAT64 and 6to4 carry an IPv4 address to a gateway: judged as that address
        ("http://[64:ff9b::7f00:1]/", "loopback"),
        ("http://[64:ff9b::a9fe:a9fe]/", "link-local"),
        ("http://[2002:c0a8:101::1]/", "private"),
        ("http://10.0.0.1/", "private"),
        ("http://172.16.0.1/", "private"),
        ("http://192.168.1.1/", "private"),
        ("http://100.64.0.1/", "private"),
        ("http://[fd12::1]/", "private"),
        ("http://169.254.169.254/latest/meta-data/", "link-local"),
        ("http://[fe80::1]/", "link-local"),
        ("http://0.0.0.0/", "unspecified"),
        ("http://0.1.2.3/", "unspecified"),
        ("http://[::]/", "unspecified"),
        ("http://224.0.0.1/", "multicast"),
        ("http://[ff02::1]/", "multicast"),
        ("http://255.255.255.255/", "broadcast"),
        // #372: a denylist let these through; only globally routable unicast passes now.
        // The local-use NAT64 prefix 64:ff9b:1::/48 is not unwrapped but refused whole
        ("http://[64:ff9b:1:0:a00:1::]/", "not globally routable"),
        ("http://[64:ff9b:1:0:a9fe:a9fe::]/", "not globally routable"),
        ("http://[64:ff9b:1:0:7f00:1::]/", "not globally routable"),
        ("http://[fec0::1]/", "site-local"),
        ("http://198.18.0.1/", "benchmarking"),
        ("http://192.0.0.1/", "not globally routable"),
        ("http://192.0.2.1/", "documentation"),
        ("http://198.51.100.1/", "documentation"),
        ("http://203.0.113.1/", "documentation"),
        ("http://192.88.99.1/", "not globally routable"),
        ("http://240.0.0.1/", "reserved"),
        ("http://[2001:db8::1]/", "documentation"),
        ("http://[3fff::1]/", "documentation"),
        // Teredo, its server and client 10.0.0.1 (the client's bits inverted), and benchmarking
        ("http://[2001:0:a00:1::f5ff:fffe]/", "not globally routable"),
        ("http://[2001:2::1]/", "not globally routable"),
        ("http://[100::1]/", "not globally routable"),
        // just past 2000::/3, in space not assigned
        ("http://[4000::1]/", "not globally routable"),
        // each transition form carrying an IPv4 address not public: the compatible ::/96 and
        // newly refused blocks behind the mapped, NAT64 and 6to4 forms
        ("http://[::a00:1]/", "private"),
        ("http://[::ffff:240.0.0.1]/", "reserved"),
        ("http://[64:ff9b::c000:201]/", "documentation"),
        ("http://[2002:c612:1::1]/", "benchmarking"),
    ];
    for (to, kind) in refused {
        let text = strict.fails("pay_x402", json!({"url": to, "max_amount": "1"}));
        assert!(text.starts_with("refused: ") && text.contains(&format!("not a public address ({kind})")), "{to}: {text}");
        assert!(text.contains("--allow-private-urls") && text.contains("nothing was fetched"), "{to}: {text}");
    }
    // and a global address is let through: an allowlist that refused everything would pass the rows
    // above. Port 9 (discard) serves nothing, so the fetch ends in a connection error or the timeout,
    // with or without a network, and only the refusal is asserted absent
    for to in ["http://1.1.1.1:9/", "http://[2606:4700:4700::1111]:9/"] {
        let text = strict.fails("pay_x402", json!({"url": to, "max_amount": "1"}));
        assert!(!text.starts_with("refused: ") && !text.contains("not a public address"), "{to}: {text}");
    }
    assert_eq!(strict.signed(), 0);
    // #391: a proxy named in the environment is not used: the fetch goes to the address the check
    // let through, and a proxy, which would resolve and connect by itself, sees nothing. The
    // server's RPC client takes the proxy from the environment as any client does, so the local
    // chain is exempted by NO_PROXY, and only the fetch could reach the proxy
    let reached = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counted = reached.clone();
    let proxy = http_stub(move |_| {
        counted.fetch_add(1, Ordering::SeqCst);
        Some("HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string())
    });
    let named = [("HTTP_PROXY", proxy.as_str()), ("http_proxy", proxy.as_str()), ("ALL_PROXY", proxy.as_str()), ("NO_PROXY", "127.0.0.1,localhost"), ("no_proxy", "127.0.0.1,localhost")];
    let mut proxied = Mcp::start_with(&chain, kept_cfg.to_str().unwrap(), None, &["--fetch-timeout", "3"], &named);
    proxied.init();
    let (text, _) = proxied.call("pay_x402", json!({"url": "http://1.1.1.1:9/", "max_amount": "1"}));
    assert_eq!(reached.load(Ordering::SeqCst), 0, "the fetch went through the proxy: {text}");
    assert!(!text.starts_with("refused: "), "{text}");
    assert_eq!(proxied.signed(), 0);
    // #391: the pin, with the test build's resolver answer for one name; the answer is checked as any
    // answer is. A loopback answer is refused. Then a rebinding: the answer for `localhost` is the
    // global 1.1.1.1, which the check lets through, and the URL names the port of a stand-in on
    // 127.0.0.1. Pinned, the connection goes to 1.1.1.1 and the stand-in sees nothing; without the
    // pin the client resolves `localhost` itself, a second answer, and reaches the stand-in
    #[cfg(feature = "mcp-test-resolver")]
    {
        let resolving = |given: &str, url: &str| {
            let mut server = Mcp::start_with(
                &chain,
                kept_cfg.to_str().unwrap(),
                None,
                &["--fetch-timeout", "3"],
                &[("AGENT_SIGNER_TEST_ONLY_RESOLVE", given)],
            );
            server.init();
            let (text, _) = server.call("pay_x402", json!({"url": url, "max_amount": "1"}));
            assert_eq!(server.signed(), 0);
            text
        };
        let refused = resolving("pinned.test=127.0.0.1", "http://pinned.test:9/");
        assert!(refused.starts_with("refused: pinned.test is 127.0.0.1") && refused.contains("(loopback)"), "{refused}");
        let rebound = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let hit = rebound.clone();
        let stand_in = http_stub(move |_| {
            hit.fetch_add(1, Ordering::SeqCst);
            Some("HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok".to_string())
        });
        let port = stand_in.rsplit(':').next().unwrap();
        let pinned = resolving("localhost=1.1.1.1", &format!("http://localhost:{port}/"));
        assert!(!pinned.starts_with("refused: "), "{pinned}");
        assert_eq!(rebound.load(Ordering::SeqCst), 0, "the fetch resolved the name again and reached what the check did not see: {pinned}");
    }
    // the config is the copy read at the start: the file changed under the server changes nothing
    std::fs::write(&kept_cfg, "{}").unwrap();
    let status = strict.ok("account_status", json!({}));
    assert!(status.to_lowercase().contains(&account.to_lowercase()), "{status}");

    // ---- a provider that names the key it refuses: the key, a part of the RPC URL's path, is
    // taken out though the whole URL is not in the error
    let key_in_path = "keyinpath0123456789abcdef";
    let refusing = http_stub(move |body| {
        let id = serde_json::from_str::<Value>(body).map(|v| v["id"].clone()).unwrap_or(Value::Null);
        let reply = json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32000, "message": format!("invalid key {key_in_path}")}}).to_string();
        Some(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}", reply.len()))
    });
    let keyed_env = chain.dir.join("keyed.env");
    std::fs::write(&keyed_env, format!("RPC_URL={refusing}/v3/{key_in_path}\nGAS_WALLET_KEYFILE={}\n", chain.dir.join("gas.key").display()))
        .unwrap();
    let mut keyed = Mcp::start(&chain, &cfg, Some(&keyed_env), &[]);
    keyed.init();
    let failed = keyed.fails("account_status", json!({}));
    assert!(failed.contains("invalid key <redacted>") && !failed.contains(key_in_path), "{failed}");

    // ---- an RPC that fails: the error comes back without the URL's secret
    // stand-ins for a provider's key in the path and in the query
    let in_path = "pathpart0123456789abcdef";
    let dead = format!("http://127.0.0.1:{}/v2/{in_path}?project=QUERYPART42", free_port());
    let dead_env = chain.dir.join("dead.env");
    std::fs::write(&dead_env, format!("RPC_URL={dead}\nGAS_WALLET_KEYFILE={}\n", chain.dir.join("gas.key").display())).unwrap();
    let mut down = Mcp::start(&chain, &cfg, Some(&dead_env), &[]);
    down.init();
    let failed = down.fails("account_status", json!({}));
    assert!(!failed.contains(in_path) && !failed.contains("QUERYPART42") && !failed.contains(&dead), "{failed}");
    // the URL was in the error, so the check above checked something
    assert!(failed.contains("<redacted>"), "{failed}");
}

/// #405: `permission show --installed` on a node that keeps only recent state, as
/// many public RPCs do. The install's block is found from blocks near the latest,
/// by steps back that double, so a recent install is read there; an install from
/// before the state the node keeps is an error that names `--from-block`, which
/// reads the policy's logs instead.
#[test]
fn installed_on_a_node_that_keeps_only_recent_state() {
    let chain = chain_or_skip!("recent-state", &["--prune-history", "200"]);
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    let cfg = chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until));
    let account = chain.deploy(&cfg);
    // far past the 200 states the node keeps: the first permission's install is gone from its state
    chain.rpc("anvil_mine", json!(["0x1388"]));
    let later = chain.config(
        "later.json",
        &Cfg { permission: "0x6c617465", account: Some(account.clone()), ..base_cfg(&owner, &agent, &counter, until) },
    );
    chain.ok(&["permission", "add", "--agent", &later]);
    // 150 blocks: the steps back reach 127 blocks in force, and the next, 255 back, is past what
    // the node keeps; the search halves back from there, inside the 200 it keeps
    chain.rpc("anvil_mine", json!(["0x96"]));

    // the recent install: found from recent blocks, and its entry read back
    let shown = chain.ok(&["permission", "show", "--agent", &later, "--installed", "--check"]).to_lowercase();
    let (_, list) = shown.split_once("installed:      by the transaction 0x").expect(&shown);
    assert!(list.contains(&format!("  ok allow           {counter} {INCREMENT}\n").to_lowercase()), "{shown}");
    assert!(list.contains("which puts the install in block"), "{shown}");

    // the install made with the account, from before the state the node keeps: refused, with the way round
    let old = chain.config("old.json", &Cfg { account: Some(account.clone()), ..base_cfg(&owner, &agent, &counter, until) });
    let refused = chain.fails(&["permission", "show", "--agent", &old, "--installed"]);
    assert!(refused.contains("--from-block") && !refused.contains("installed:      by"), "{refused}");
    // `--from-block` reads the logs, which the node keeps
    let logged = chain.ok(&["permission", "show", "--agent", &old, "--installed", "--check", "--from-block", "0"]).to_lowercase();
    let (_, list) = logged.split_once("installed:      by the transaction 0x").expect(&logged);
    assert!(list.contains(&format!("  ok allow           {counter} {INCREMENT}\n").to_lowercase()), "{logged}");
    assert!(logged.contains("rests on the rpc: its logs for the blocks 0.."), "{logged}");
}


/// A mandate as its config writes it, a token with `"payees": "anyone"` (or none) installed
/// open, put on the account by an owner's root operation built here: the CLI installs such a
/// mandate no more (#514), and one installed open before is what `permission show` names and
/// `permission review --close-payees` closes. The plain fields only: the allow-list, the native
/// limits, the window, tokens without x402, and limits per token id (an id `"anyone"` open too). The policy refuses an open list at install since
/// #514, so for this one install the policy's install code is the deployed instances' of
/// 2026-12-18, before that rule (`policyInstallBefore514Code` of the fixtures), and the current
/// code is put back after it: the state a mandate installed open before #514 is in.
fn install_as_written(chain: &Chain, cfg: &str) {
    use alloy::primitives::FixedBytes;
    use carry_287::{currentNonceCall, validationConfigCall};
    let v: Value = serde_json::from_str(&std::fs::read_to_string(cfg).unwrap()).unwrap();
    let p = &v["policy"];
    let address = |x: &Value| x.as_str().unwrap().parse::<Address>().unwrap();
    let number = |x: &Value| x.as_str().unwrap().parse::<u128>().unwrap();
    let allow = p["allow"].as_array().unwrap();
    let tokens: &[Value] = p["tokens"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    let params = owner_core::kernel::PolicyParams {
        targets: allow.iter().map(|e| address(&e["target"])).collect(),
        selectors: allow.iter().map(|e| e["selector"].as_str().unwrap().parse().unwrap()).collect(),
        max_value_per_op: number(&p["maxValuePerOp"]),
        budget: number(&p["budget"]),
        valid_until: p["validUntil"].as_u64().unwrap(),
        tokens: tokens.iter().map(|t| (address(&t["token"]), number(&t["maxPerOp"]), number(&t["budget"]), B256::ZERO)).collect(),
        valid_after: p["validAfter"].as_u64().unwrap_or(0),
        payees: tokens.iter().filter_map(|t| Some((address(&t["token"]), t["payees"].as_array()?.iter().map(address).collect()))).collect(),
    };
    let half = |k: &str| hex::decode(v["agentPublicKey"][k].as_str().unwrap().trim_start_matches("0x")).unwrap().try_into().unwrap();
    let key = hw_signer::PublicKey { x: half("x"), y: half("y") };
    let perm: FixedBytes<4> = v["permissionId"].as_str().unwrap().parse().unwrap();
    let account = v["account"].as_str().unwrap();
    let ids = p["tokenIds"].as_array().map(|ids| {
        ids.iter().map(|i| (address(&i["token"]), i["id"].as_str().unwrap().parse::<U256>().unwrap(), number(&i["maxPerOp"]), number(&i["budget"]))).collect()
    });
    let trading = owner_core::kernel::Trading { period: 0, venues: vec![], ids: ids.unwrap_or_default() };
    let data = owner_core::kernel::permission_data_with_trading(
        chain.addr("agentPolicy").parse().unwrap(),
        &params,
        &trading,
        chain.addr("p256Signer").parse().unwrap(),
        &key,
    );
    let vid = owner_core::kernel::permission_vid(perm);
    let current = currentNonceCall::abi_decode_returns(&chain.call(account, currentNonceCall {}.abi_encode())).unwrap();
    let stored = validationConfigCall::abi_decode_returns(&chain.call(account, validationConfigCall { vId: vid }.abi_encode())).unwrap().nonce;
    let nonce = if stored == current { current + 1 } else { current };
    let call = |data: Bytes| format!("{account}:0:{data}");
    let install = call(owner_core::kernel::install_permission_calldata(perm, data, nonce));
    let grant = call(owner_core::kernel::grant_execute_calldata(perm));
    let install_code = chain.addr("policyInstall");
    chain.rpc("anvil_setCode", json!([install_code, chain.code["policyInstallBefore514Code"]]));
    chain.ok(&["op", "batch", "--agent", cfg, "--root", "--call", &install, "--call", &grant]);
    chain.rpc("anvil_setCode", json!([install_code, chain.code["contracts"]["policyInstall"]["code"]]));
}

/// `permission review` and `permission spent`: the gap between a mandate and what its agent
/// does is surface anyone can read on chain. The agent uses one token of three, one of its two
/// entries and one of its two listed payees, pays through a token whose payee list is open and
/// approves a spender of a third, open too, for one operation; the review marks the rest UNUSED,
/// the open list OPEN and the token it paid nobody in "none". The mandate was installed open
/// (by hand: the CLI does so no more, #514), and `permission show` names the open token and
/// how to close it. `--out` writes the config without what was unused, the open lists closed
/// with `--close-payees` (to who was paid, and to "none" where nobody was), and without it is
/// refused; never over a file, and never from a config that is not the mandate on chain. The
/// proposal installs in place, what was spent carried over: the agent still does what it did,
/// and the payee it never paid, or a new one through the closed list, is refused. `permission
/// spent` gives each budget's share and exits 2 at or over the line asked.
#[test]
fn a_review_narrows_a_mandate_to_what_the_agent_did() {
    let chain = chain_or_skip!("review");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    let deploy = |code: &Value| {
        let code = hex::decode(code.as_str().unwrap().trim_start_matches("0x")).unwrap();
        chain.send_from(FACILITATOR, None, code)["contractAddress"].as_str().unwrap().to_string()
    };
    let mock = || deploy(&chain.code["mockUsdcInitCode"]);
    // a token with `approve`, from the trading fixture
    let trading: Value =
        serde_json::from_str(&std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/trading-code.json")).unwrap()).unwrap();
    let (usdc, unused, open, lent) = (mock(), mock(), mock(), deploy(&trading["mockTokenInitCode"]));
    const TRANSFER: &str = "0xa9059cbb";
    const APPROVE: &str = "0x095ea7b3";
    let never_paid = "0x00000000000000000000000000000000000000d2";
    let elsewhere = "0x00000000000000000000000000000000000000d3";
    let spender = "0x00000000000000000000000000000000000000d4";
    let cfg_for = |name: &str, account: Option<String>| {
        let path = chain.config(
            name,
            &Cfg {
                permission: "0x6f70656e",
                allow: vec![
                    (counter.clone(), INCREMENT),
                    (usdc.clone(), TRANSFER),
                    (usdc.clone(), APPROVE),
                    (unused.clone(), TRANSFER),
                    (open.clone(), TRANSFER),
                    (lent.clone(), APPROVE),
                ],
                account,
                tokens: json!([
                    {"token": usdc, "maxPerOp": "1000000", "budget": "2000000", "payees": [PAYEE, never_paid]},
                    {"token": unused, "maxPerOp": "1000000", "budget": "2000000", "payees": [PAYEE]},
                    {"token": open, "maxPerOp": "1000000", "budget": "2000000", "payees": "anyone"},
                    {"token": lent, "maxPerOp": "1000000", "budget": "2000000"}
                ]),
                ..base_cfg(&owner, &agent, &counter, until)
            },
        );
        // a mandate installed before #514 has no gas price ceiling, and its config states none
        let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        v["policy"].as_object_mut().unwrap().remove("maxFeePerGas");
        std::fs::write(&path, v.to_string()).unwrap();
        path
    };
    // the account, made by its first operation under a mandate of the counter alone, and the
    // open mandate beside it
    let account = chain.deploy(&chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until)));
    let cfg = cfg_for("pinned.json", Some(account.clone()));
    install_as_written(&chain, &cfg);
    for token in [&usdc, &open] {
        chain.send_from(FACILITATOR, Some(token), mintCall { to: account.parse().unwrap(), amount: U256::from(10_000_000u64) }.abi_encode());
    }
    let pay = |cfg: &str, token: &str, to: &str, amount: u64| {
        let data = format!("0x{}", hex::encode(transferCall { to: to.parse().unwrap(), amount: U256::from(amount) }.abi_encode()));
        chain.cli(&["op", "send", "--agent", cfg, "--target", token, "--data", &data])
    };
    assert!(pay(&cfg, &usdc, PAYEE, 100_000).status.success());
    assert!(pay(&cfg, &open, PAYEE, 100_000).status.success());
    // the counter, with an allowance of `lent` for the operation: approved, and withdrawn in it
    chain.ok(&["op", "batch", "--agent", &cfg, "--allow", &format!("{lent}:{spender}:5"), "--call", &format!("{counter}:0:{INCREMENT}")]);

    // #514: `permission show` names the token installed open, and the two ways to close it; the
    // token the agent can only approve is "none" on chain
    let (open_a, lent_a): (Address, Address) = (open.parse().unwrap(), lent.parse().unwrap());
    let shown = chain.ok(&["permission", "show", "--agent", &cfg, "--installed"]);
    let named = format!(
        "  OPEN            payees of {open_a}: installed open, anyone the agent picks may be paid. It keeps working, and no new mandate says so (#514). \
         To close it: `agent-signer permission review --agent {cfg} --out <file> --close-payees` writes the config with the addresses the agent \
         paid as the list (\"none\" where it paid nobody), to rotate to with `agent-signer permission rotate --agent <file> --old-id 0x6f70656e`; \
         or `agent-signer permission rotate --agent {cfg} --old-id 0x6f70656e --add-payee {open_a} <address>` closes it to that address"
    );
    assert_eq!(shown.matches(&named).count(), 2, "once from the chain, once from the install:\n{shown}");
    assert!(shown.contains(&format!("  ok payees          {open_a} chain anyone / config anyone")), "{shown}");
    assert!(shown.contains(&format!("  ok payees          {lent_a} chain none / config not stated")), "{shown}");
    assert!(shown.contains(&format!("     payees          {lent_a}: none, paid to nobody")), "{shown}");

    let review = chain.ok(&["permission", "review", "--agent", &cfg]).to_lowercase();
    let lc = |s: &str| s.to_lowercase();
    for (state, what) in [
        ("used", format!("allow  {} {INCREMENT}  1 operation(s)", lc(&counter))),
        ("used", format!("allow  {} {TRANSFER}  1 operation(s)", lc(&usdc))),
        ("unused", format!("allow  {} {APPROVE}", lc(&usdc))),
        ("unused", format!("allow  {} {TRANSFER}", lc(&unused))),
        ("used", format!("token  {}: most in one operation 100000 (cap 1000000)", lc(&usdc))),
        ("unused", format!("token  {}:", lc(&unused))),
        ("used", format!("payee  {} -> {}  1 operation(s)", lc(&usdc), lc(PAYEE))),
        ("unused", format!("payee  {} -> {never_paid}", lc(&usdc))),
        ("open", format!("payees {}: anyone may be paid or approved; it went to {}", lc(&open), lc(PAYEE))),
        ("none", format!("payees {}: paid to nobody; a venue may charge it", lc(&lent))),
    ] {
        assert!(review.contains(&format!("  {state:<13} {what}")), "{state} {what}:\n{review}");
    }
    assert!(review.contains("read:           3 operation(s)"), "{review}");
    assert!(review.contains("caution:        the operations read span 0 day(s)"), "{review}");

    // the proposal: a new file only, from a config that is the mandate on chain
    let out = chain.dir.join("narrowed.json").to_string_lossy().into_owned();
    let differs = cfg_for("differs.json", Some(account.clone()));
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&differs).unwrap()).unwrap();
    v["policy"]["allow"].as_array_mut().unwrap().pop();
    std::fs::write(&differs, v.to_string()).unwrap();
    let why = chain.fails(&["permission", "review", "--agent", &differs, "--out", &out]);
    assert!(why.contains("the config is not the mandate on chain"), "{why}");
    assert!(!Path::new(&out).exists(), "nothing written");
    // #514: a proposal that keeps an open list could not be rotated to: refused without `--close-payees`
    let why = chain.fails(&["permission", "review", "--agent", &cfg, "--out", &out]);
    assert!(why.contains(&format!("the payees of {open_a} are open in the config")) && why.contains("add `--close-payees`"), "{why}");
    assert!(!Path::new(&out).exists(), "nothing written");
    let said = chain.ok(&["permission", "review", "--agent", &cfg, "--out", &out, "--close-payees"]);
    assert!(said.contains("taken out: 2 allow entries, 1 tokens, 1 payees, 0 venues; open payee lists closed: 2"), "{said}");
    let why = chain.fails(&["permission", "review", "--agent", &cfg, "--out", &out]);
    assert!(why.contains("exists: the proposal is written to a new file only"), "{why}");
    let narrowed: Value = serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
    let allow: Vec<(String, String)> = narrowed["policy"]["allow"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| (lc(e["target"].as_str().unwrap()), e["selector"].as_str().unwrap().to_string()))
        .collect();
    assert_eq!(
        allow,
        vec![
            (lc(&counter), INCREMENT.to_string()),
            (lc(&usdc), TRANSFER.to_string()),
            (lc(&open), TRANSFER.to_string()),
            (lc(&lent), APPROVE.to_string())
        ]
    );
    let tokens = narrowed["policy"]["tokens"].as_array().unwrap();
    assert_eq!(tokens.len(), 3, "the token never used is out");
    assert_eq!(tokens[0]["payees"], json!([PAYEE]), "the payee never paid is out, and the list stays a list");
    assert_eq!(lc(&tokens[1]["payees"][0].as_str().unwrap()), lc(PAYEE), "the open list closed to who was paid");
    assert_eq!(tokens[1]["payees"].as_array().unwrap().len(), 1);
    assert_eq!(tokens[2]["payees"], json!("none"), "the open list of a token paid to nobody, the approval aside, closed to none");
    assert_eq!(narrowed["policy"]["budget"], v["policy"]["budget"], "budgets as they were");

    // installed in place by the CLI, which takes the closed config (#514): the same id, what was spent carried over
    chain.ok(&["permission", "rotate", "--agent", &out, "--old-id", "0x6f70656e"]);
    let shown = chain.ok(&["permission", "show", "--agent", &out, "--installed", "--check"]);
    assert!(!shown.contains("OPEN") && shown.contains(&format!("  ok payees          {lent_a} chain none / config none")), "{shown}");
    assert!(pay(&out, &usdc, PAYEE, 100_000).status.success(), "the agent still pays who it paid");
    assert!(!pay(&out, &usdc, never_paid, 1).status.success(), "the payee it never paid is refused now");
    assert!(!pay(&out, &open, elsewhere, 1).status.success(), "the closed list refuses a new payee");

    // what each budget has used: 200000 of usdc's 2000000, carried over the rotation
    let spent = chain.ok(&["permission", "spent", "--agent", &out]).to_lowercase();
    assert!(spent.contains(&format!("token {}: spent 200000 of 2000000 (10%); at most 1800000 more", lc(&usdc))), "{spent}");
    assert!(spent.contains("bound:          one budget over the mandate's life, until validuntil"), "{spent}");
    // the gas spent so far is a sliver of the native budget: shown as below 1%, never as 0%
    let native = spent.lines().find(|l| l.trim_start().starts_with("native: spent ")).expect("a native line");
    let words: Vec<&str> = native.split_whitespace().collect();
    let (used, budget) = (words[2].parse::<u128>().unwrap(), words[4].parse::<u128>().unwrap());
    assert!(used > 0 && used * 100 < budget, "the case this checks: {native}");
    assert!(native.contains(&format!("spent {used} of {budget} (<1%); at most")), "{native}");
    let alert = chain.cli(&["permission", "spent", "--agent", &out, "--alert-at", "10"]);
    assert_eq!(alert.status.code(), Some(2), "at the line: {}", String::from_utf8_lossy(&alert.stderr));
    assert!(chain.cli(&["permission", "spent", "--agent", &out, "--alert-at", "11"]).status.success(), "under the line");
}

/// A public RPC that answers a long log scan with "rate limit exceeded" (Arc testnet's did,
/// after some thousands of blocks, on 2026-12-16): the scan waits and asks again for the same
/// blocks, with the same range, and the review completes. Before, a rate limit was taken for
/// a range limit: the scan halved its range, asked many more times, and gave up at 50 blocks.
/// Over 20,000 blocks, three refusals then cost three requests more, not a range of 1,250.
/// A node that mined 20,000 blocks at once keeps no state for most of them: the chain is
/// started as one that keeps recent state only, so that its operations are not replayed for the
/// ERC-7562 traces, and the install is found from the logs (`--from-block 0`), a scan of its own.
#[test]
fn a_rate_limited_log_scan_waits_and_asks_again() {
    let chain = chain_or_skip!("rate-limit", &["--prune-history", "200"]);
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    let account = chain.deploy(&chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until)));
    let cfg = chain.config("pinned.json", &Cfg { account: Some(account), ..base_cfg(&owner, &agent, &counter, until) });
    chain.rpc("anvil_mine", json!(["0x4e20"]));
    // the scans over more than one block: the install's lookup from block 0, then the operations'
    let logs_asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let (asked, upstream) = (logs_asked.clone(), chain.url.clone());
    let proxy = http_stub(move |body| {
        let request: Value = serde_json::from_str(body).unwrap_or(Value::Null);
        let range = &request["params"][0];
        let wide = request["method"] == "eth_getLogs" && range["fromBlock"] != range["toBlock"];
        let answer = if wide && asked.fetch_add(1, Ordering::SeqCst) < 3 {
            json!({"jsonrpc": "2.0", "id": request["id"], "error": {"code": -32005, "message": "rate limit exceeded"}}).to_string()
        } else {
            http_post(&upstream, body)
        };
        Some(format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
            answer.len()
        ))
    });
    let env = chain.dir.join("limited.env");
    std::fs::write(&env, format!("RPC_URL={proxy}\nGAS_WALLET_KEYFILE={}\n", chain.dir.join("gas.key").display())).unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_agent-signer"));
    cmd.args(["permission", "review", "--agent", &cfg, "--from-block", "0", "--env-file", env.to_str().unwrap()])
        .env_remove("BASE_SEPOLIA_RPC_URL")
        .env_remove("RPC_URL")
        .env_remove("BUNDLER_URL")
        .env_remove("RPC_TIMEOUT_SECS");
    let out = output_within(cmd, std::time::Duration::from_secs(120));
    let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)).to_lowercase();
    assert!(out.status.success(), "{said}");
    assert!(said.contains(&format!("  used          allow  {} {INCREMENT}  1 operation(s)", counter.to_lowercase())), "{said}");
    let wide = logs_asked.load(Ordering::SeqCst);
    // three refusals, then two scans of about 20,000 blocks each in chunks of 10,000; with
    // the range halved at each refusal, the first scan alone would take seventeen requests
    assert!((6..=10).contains(&wide), "{wide} requests");
}

/// `permission spent` under a budget per period looks for the block where the current window
/// began, by a search over the blocks' times. A node that has dropped its old blocks
/// (EIP-4444: error 4444) is asked for some of them on the way: they count as before the
/// window, and the answer is the one a node that keeps everything gives. A node that does
/// not reach back to the window's start is refused with the reason, not read short.
#[test]
fn spent_is_read_from_a_node_that_dropped_old_blocks() {
    let chain = chain_or_skip!("dropped-blocks");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    // budgets that renew each hour
    let hourly = |name: &str, account: Option<String>| {
        let path = chain.config(name, &Cfg { account, ..base_cfg(&owner, &agent, &counter, until) });
        let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        v["policy"]["period"] = json!(3600);
        std::fs::write(&path, v.to_string()).unwrap();
        path
    };
    // the deploy is an agent operation under the hourly budget: never in an hour's last seconds
    chain.to_period_start(3600);
    let account = chain.deploy(&hourly("agent.json", None));
    let cfg = hourly("pinned.json", Some(account));
    // many blocks in this hour, so that the search's first steps fall among them; then the
    // next hour begins and the agent acts in it
    chain.rpc("anvil_mine", json!(["0x78"]));
    let now = chain.now();
    let start = (now / 3600 + 1) * 3600;
    chain.advance(start - now + 5);
    chain.ok(&["demo", "--agent", &cfg]);
    chain.rpc("anvil_mine", json!(["0xa"]));
    let time_of = |n: u64| {
        let b = chain.rpc("eth_getBlockByNumber", json!([format!("0x{n:x}"), false]));
        u64::from_str_radix(b["timestamp"].as_str().unwrap().trim_start_matches("0x"), 16).unwrap()
    };
    let latest = u64::from_str_radix(chain.rpc("eth_blockNumber", json!([])).as_str().unwrap().trim_start_matches("0x"), 16).unwrap();
    let first = (0..=latest).find(|n| time_of(*n) >= start).expect("a block in the new hour");
    assert!(first > 20 && time_of(first - 1) < start, "the window's first block is {first}");

    // the node keeps its blocks from `kept` on and answers 4444 for an earlier one
    let spent_from = |kept: u64| {
        let dropped = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let (asked, upstream) = (dropped.clone(), chain.url.clone());
        let proxy = http_stub(move |body| {
            let request: Value = serde_json::from_str(body).unwrap_or(Value::Null);
            let block = request["params"][0].as_str().and_then(|n| u64::from_str_radix(n.trim_start_matches("0x"), 16).ok());
            let answer = match block {
                Some(n) if request["method"] == "eth_getBlockByNumber" && n < kept => {
                    asked.fetch_add(1, Ordering::SeqCst);
                    json!({"jsonrpc": "2.0", "id": request["id"], "error": {"code": 4444,
                        "message": format!("pruned history unavailable: requested {n}, earliest available {kept}")}})
                    .to_string()
                }
                _ => http_post(&upstream, body),
            };
            Some(format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
                answer.len()
            ))
        });
        let env = chain.dir.join(format!("kept-{kept}.env"));
        std::fs::write(&env, format!("RPC_URL={proxy}\nGAS_WALLET_KEYFILE={}\n", chain.dir.join("gas.key").display())).unwrap();
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_agent-signer"));
        cmd.args(["permission", "spent", "--agent", &cfg, "--env-file", env.to_str().unwrap()])
            .env_remove("BASE_SEPOLIA_RPC_URL")
            .env_remove("RPC_URL")
            .env_remove("BUNDLER_URL")
            .env_remove("RPC_TIMEOUT_SECS");
        let out = output_within(cmd, std::time::Duration::from_secs(120));
        (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)), dropped.load(Ordering::SeqCst))
    };
    let whole = chain.ok(&["permission", "spent", "--agent", &cfg]);
    assert!(whole.contains("  native: spent "), "{whole}");

    // dropped below the window's start: the search meets dropped blocks and the answer is the same
    let (ok, said, met) = spent_from(first - 10);
    assert!(ok, "{said}");
    assert!(met > 0, "the search asked for no dropped block: the case this checks");
    assert_eq!(said.trim(), whole.trim());

    // dropped past the window's start: the node cannot say what the window holds, and that is said
    let (ok, said, _) = spent_from(first + 5);
    assert!(!ok, "{said}");
    assert!(said.contains(&format!("this node keeps its blocks from {} on", first + 5)), "{said}");
    assert!(said.contains("cannot be read from it"), "{said}");
}

/// The views of #470 a test reads directly: a total and what was charged to it.
mod totals_470 {
    alloy::sol! {
        function total(address account, bytes32 id) external view returns (uint128 limit, uint128 spent);
        function tokenTotal(address account, bytes32 id, address token) external view returns (uint128 limit, uint128 spent);
    }
}

/// #615: the mandate's native budget and its native total are charged the most an
/// operation's gas can cost at the price it offers, and the policy's refusal names no limit.
/// The CLI offers no less than the node's price, so on a node that names a high one a budget
/// with room at the chain's own prices refuses. The CLI says so before the agent's key signs,
/// with the figures, for the budget and for the total, and says where the node names more
/// than twice what the last blocks paid. Through the chain's own node the same operation runs.
#[test]
fn an_operation_the_native_budget_does_not_cover_is_refused_with_its_figures() {
    let chain = chain_or_skip!("native-reason");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    const PERIOD: u64 = 3600;
    // An operation's gas on this chain without a bundler is 550,000 (verification 300,000, the
    // call 150,000, before verification 100,000). The budget per hour is that at 90 gwei, and the
    // total is one budget; the mandate's ceiling is 100 gwei
    const GAS: u128 = 550_000;
    const BUDGET: u128 = GAS * 90_000_000_000;
    let first = base_cfg(&owner, &agent, &counter, until);
    let account = chain.deploy(&chain.config("agent.json", &first));
    // its counts from zero: what creating the account cost is not in them
    let pinned = chain.config("pinned.json", &Cfg { account: Some(account), ..first });
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&pinned).unwrap()).unwrap();
    v["policy"]["period"] = json!(PERIOD);
    v["policy"]["budget"] = json!(BUDGET.to_string());
    v["policy"]["total"] = json!(BUDGET.to_string());
    std::fs::write(&pinned, v.to_string()).unwrap();
    chain.to_period_start(PERIOD);
    chain.ok(&["permission", "rotate", "--agent", &pinned, "--old-id", "0x74657331", "--no-carry"]);
    // a node that names a price of its own. No operation is sent at such a price here: anvil's own
    // price follows what its last transactions paid
    let naming = |gwei: u128| {
        let price = gwei * 1_000_000_000;
        node_with(&chain, move |request| (request["method"] == "eth_gasPrice").then(|| json!({"result": format!("{price:#x}")})))
    };
    let increment = ["op", "send", "--agent", &pinned, "--target", &counter, "--data", INCREMENT];
    let through = |url: &str| {
        let out = chain.output_through(url, &increment);
        (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
    };
    let whole = format!("The native budget has {BUDGET} wei left of {BUDGET} in this budget period; the native total has ");
    let before = chain.counter();

    // 95 gwei: past the hour's budget. Refused here with the figures, the node's price said beside
    // what the blocks paid, and nothing signed or sent
    let (ok, said) = through(&naming(95));
    assert!(!ok && said.contains("the mandate's native budget does not cover this operation, and nothing is signed"), "{said}");
    assert!(said.contains("the node names 95000000000 wei per gas (eth_gasPrice), more than twice the "), "{said}");
    let cost = GAS * 95_000_000_000;
    assert!(said.contains(&format!("Its gas can cost {cost} wei, {GAS} gas at the 95000000000 wei per gas it offers. {whole}{BUDGET} wei left of {BUDGET}.")), "{said}");
    assert!(!said.contains("path:  "), "the agent's key signed nothing: {said}");
    assert_eq!(chain.counter(), before);

    // through the chain's own node the price is the chain's, and the same operation runs
    let said = chain.ok(&increment);
    assert!(!said.contains("more than twice"), "{said}");
    assert_eq!(chain.counter(), before + U256::from(1));

    // the next hour, at 90 gwei: the hour's budget is whole and covers the operation to the wei;
    // the total, charged in every period, no longer does, and is the one named
    chain.to_period_start(PERIOD);
    let (ok, said) = through(&naming(90));
    assert!(!ok && said.contains("the mandate's native total does not cover this operation, and nothing is signed"), "{said}");
    assert!(said.contains(&format!("Its gas can cost {BUDGET} wei, {GAS} gas at the 90000000000 wei per gas it offers. {whole}")), "{said}");
    assert_eq!(chain.counter(), before + U256::from(1));
    // and at the chain's own price the total has room for it
    chain.ok(&increment);
    assert_eq!(chain.counter(), before + U256::from(2));
}

/// #470 through the CLI: a total over the mandate's life beside its budget per period, for
/// the native budget, a token and an ERC-6909 id. A config whose totals the policy would
/// refuse is refused when it is read. The rotation into the totals continues a mandate that
/// kept none, and says that its totals count from zero: what the agent spent before is not
/// counted. The agent spends a token's budget in three windows until the total refuses a
/// charge its window's budget would allow. `permission show` (and `--installed`) lists the
/// totals beside the config's, `permission spent` and `permission review` print each with
/// what it has spent and bound each budget by what its total has left, and `review --out`
/// keeps the totals in the proposal. Installed in place, the proposal carries the token's
/// count, which reaches its total: the CLI says that the mandate installs and refuses every
/// charge to it, and it does. `permission add` says its totals count from zero, and a policy
/// instance without the `total` view is refused before anything is signed.
#[test]
fn a_total_bounds_a_mandate_over_its_periods() {
    use totals_470::*;
    let chain = chain_or_skip!("totals");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    let code = hex::decode(chain.code["mockUsdcInitCode"].as_str().unwrap().trim_start_matches("0x")).unwrap();
    let usdc = chain.send_from(FACILITATOR, None, code)["contractAddress"].as_str().unwrap().to_string();
    const PERIOD: u64 = 3600;
    const TRANSFER: &str = "0xa9059cbb";
    // an ERC-6909 contract the mandate limits one id of: the policy reads nothing of it at install
    const POOL: &str = "0x0000000000000000000000000000000000006909";
    const NATIVE_TOTAL: &str = "5000000000000000000";
    let edit = |path: &str, change: &dyn Fn(&mut Value)| {
        let mut v: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        change(&mut v);
        std::fs::write(path, v.to_string()).unwrap();
    };
    // a budget per hour; with `totals`, a total of five budgets for the native one, two and a
    // half for the token's and 20 for the id's
    let mandate = |name: &str, permission: &'static str, account: Option<String>, totals: bool| {
        let path = chain.config(
            name,
            &Cfg {
                permission,
                account,
                allow: vec![(counter.clone(), INCREMENT), (usdc.clone(), TRANSFER)],
                tokens: json!([{"token": usdc, "maxPerOp": "1000000", "budget": "1000000", "payees": [PAYEE]}]),
                ..base_cfg(&owner, &agent, &counter, until)
            },
        );
        edit(&path, &|v| {
            v["policy"]["period"] = json!(PERIOD);
            if totals {
                v["policy"]["total"] = json!(NATIVE_TOTAL);
                v["policy"]["tokens"][0]["total"] = json!("2500000");
                v["policy"]["tokenIds"] = json!([{"token": POOL, "id": "7", "maxPerOp": "5", "budget": "8", "total": "20", "payees": "none"}]);
            }
        });
        path
    };
    // the deploy is an agent operation under the hourly budget: never in an hour's last seconds
    chain.to_period_start(PERIOD);
    let account = chain.deploy(&mandate("agent.json", "0x74657331", None, false));
    let acct: Address = account.parse().unwrap();
    chain.send_from(FACILITATOR, Some(&usdc), mintCall { to: acct, amount: U256::from(10_000_000u64) }.abi_encode());
    let pay = |cfg: &str, amount: u64| {
        let data = Bytes::from(transferCall { to: PAYEE.parse().unwrap(), amount: U256::from(amount) }.abi_encode()).to_string();
        chain.cli(&["op", "send", "--agent", cfg, "--target", &usdc, "--data", &data]).status.success()
    };
    // the start of a window, so that the test's first steps share one
    chain.to_period_start(PERIOD);
    // spent before there is a total: carried in its window's count, never in the total
    assert!(pay(&mandate("old.json", "0x74657331", Some(account.clone()), false), 400_000));

    // what the policy would refuse is refused when the file is read, before anything is sent
    let new = mandate("totals.json", "0x746f7431", Some(account.clone()), true);
    let id_below = format!("the total of {POOL} id 7 is 7, below its budget of 8");
    let refusals: [(&str, &dyn Fn(&mut Value), &str); 5] = [
        ("no-period.json", &|v| v["policy"]["period"] = json!(0), "policy.total is set and policy.period is not"),
        ("native-below.json", &|v| v["policy"]["total"] = json!("999999999999999999"), "policy.total is 999999999999999999, below its budget of 1000000000000000000"),
        ("zero.json", &|v| v["policy"]["tokens"][0]["total"] = json!("0"), "is 0: a total of 0 is none"),
        ("token-below.json", &|v| v["policy"]["tokens"][0]["total"] = json!("999999"), "is 999999, below its budget of 1000000"),
        ("id-below.json", &|v| v["policy"]["tokenIds"][0]["total"] = json!("7"), &id_below),
    ];
    for (name, change, said) in refusals {
        let bad = chain.dir.join(name).to_string_lossy().into_owned();
        std::fs::copy(&new, &bad).unwrap();
        edit(&bad, change);
        let why = chain.fails(&["permission", "add", "--agent", &bad, "--dry-run"]);
        assert!(why.contains(said), "{name}: {said}:\n{why}");
    }

    // the rotation continues a mandate without totals: they count from zero, and it says so
    let from_zero = format!(
        "totals:         0x746f7431 counts the native total, the total of the token {}, the total of {POOL} id 7 from zero: \
         0x74657331 kept no such total, so what the agent spent under it is not counted",
        usdc.to_lowercase()
    );
    let dry = chain.ok(&["permission", "rotate", "--agent", &new, "--old-id", "0x74657331", "--dry-run"]).to_lowercase();
    assert!(dry.contains(&from_zero) && dry.contains("calldata: 0x"), "{dry}");
    let said = chain.ok(&["permission", "rotate", "--agent", &new, "--old-id", "0x74657331"]).to_lowercase();
    assert!(said.contains(&from_zero), "{said}");
    assert!(said.contains("spent amounts:  carried over from 0x74657331"), "{said}");
    let shown = chain.ok(&["permission", "show", "--agent", &new, "--installed", "--check"]).to_lowercase();
    for line in [
        format!("  ok total           chain {NATIVE_TOTAL} wei (spent 0 wei) / config {NATIVE_TOTAL} wei"),
        format!("  ok token total     {} chain 2500000 (spent 0) / config 2500000", usdc.to_lowercase()),
        format!("  ok token id total  {POOL} id 7 chain 20 (spent 0) / config 20"),
        format!("  ok total           {NATIVE_TOTAL} wei\n"),
        format!("  ok token total     {} 2500000\n", usdc.to_lowercase()),
        format!("  ok token id total  {POOL} id 7 20\n"),
        "continues       the permission 0x74657331".to_string(),
        "its spent amounts where the budget period is the same, its totals whatever the period".to_string(),
    ] {
        assert!(shown.contains(&line), "{line}:\n{shown}");
    }
    // a total the config states otherwise is a difference, as a budget is
    let other = chain.dir.join("other-total.json").to_string_lossy().into_owned();
    std::fs::copy(&new, &other).unwrap();
    edit(&other, &|v| v["policy"]["total"] = json!("6000000000000000000"));
    let differs = chain.cli(&["permission", "show", "--agent", &other, "--check"]);
    let text = String::from_utf8_lossy(&differs.stdout).to_lowercase();
    assert_eq!(differs.status.code(), Some(2), "{text}");
    assert!(text.contains(&format!("diff total           chain {NATIVE_TOTAL} wei (spent 0 wei) / config 6000000000000000000 wei")), "{text}");

    // three windows: the first holds the 400000 carried, so 600000 more; then a whole budget;
    // then 900000 of the third window's budget reaches the total, and one unit more is refused
    // by the total, with 100000 of the window's budget left
    assert!(pay(&new, 600_000));
    assert!(!pay(&new, 1), "the window's budget");
    chain.advance(PERIOD);
    assert!(pay(&new, 1_000_000));
    chain.advance(PERIOD);
    assert!(pay(&new, 900_000));
    assert!(!pay(&new, 1), "the total");
    let p1 = B256::right_padding_from(&[0x74, 0x6f, 0x74, 0x31]);
    let policy = chain.addr("agentPolicy");
    let usdc_total = || {
        let call = tokenTotalCall { account: acct, id: p1, token: usdc.parse().unwrap() };
        let t = tokenTotalCall::abi_decode_returns(&chain.call(&policy, call.abi_encode())).unwrap();
        (t.limit, t.spent)
    };
    assert_eq!(usdc_total(), (2_500_000, 2_500_000), "the 400000 spent before the total is not in it");
    let native = totalCall::abi_decode_returns(&chain.call(&policy, totalCall { account: acct, id: p1 }.abi_encode())).unwrap().spent;
    assert!(native > 0, "the gas of the agent's operations counts against the native total");

    // each total with what it has spent, and the bound of the budget it limits
    let spent = chain.ok(&["permission", "spent", "--agent", &new]).to_lowercase();
    let share = match native * 100 / 5_000_000_000_000_000_000 {
        0 => "<1%".to_string(),
        p => format!("{p}%"),
    };
    for line in [
        format!("  token {}: spent 900000 of 1000000 (90%); at most 0 more", usdc.to_lowercase()),
        format!("  token {} total: spent 2500000 of 2500000 (100%) over the mandate's life", usdc.to_lowercase()),
        format!("  native total: spent {native} of {NATIVE_TOTAL} ({share}) over the mandate's life"),
        format!("  token {POOL} id 7 total: spent 0 of 20 (0%) over the mandate's life"),
    ] {
        assert!(spent.contains(&line), "{line}:\n{spent}");
    }
    let alert = chain.cli(&["permission", "spent", "--agent", &new, "--alert-at", "100"]);
    assert_eq!(alert.status.code(), Some(2), "a total at 100%: {}", String::from_utf8_lossy(&alert.stderr));
    let review = chain.ok(&["permission", "review", "--agent", &new]).to_lowercase();
    for line in [
        format!("                token {} up to 0: what its total of 2500000 has left, 2500000 spent", usdc.to_lowercase()),
        format!("                token {POOL} id 7 up to 20: what its total of 20 has left, 0 spent"),
        format!(
            "                native up to {} wei from now: what its total of {NATIVE_TOTAL} wei has left, {native} wei spent",
            5_000_000_000_000_000_000u128 - native
        ),
    ] {
        assert!(review.contains(&line), "{line}:\n{review}");
    }

    // the proposal keeps the totals as they are (the review of #470, point 6)
    let out = chain.dir.join("narrowed.json").to_string_lossy().into_owned();
    let said = chain.ok(&["permission", "review", "--agent", &new, "--out", &out]);
    assert!(said.contains("caps, budgets, totals and the window as they are"), "{said}");
    let narrowed: Value = serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
    assert_eq!(narrowed["policy"]["allow"].as_array().unwrap().len(), 1, "the increment the agent never made under it is out");
    assert_eq!(narrowed["policy"]["total"], json!(NATIVE_TOTAL));
    assert_eq!(narrowed["policy"]["tokens"][0]["total"], json!("2500000"));
    assert_eq!(narrowed["policy"]["tokenIds"][0]["total"], json!("20"));

    // installed in place: the token's count is carried, and it reaches the total
    let said = chain.ok(&["permission", "rotate", "--agent", &out, "--old-id", "0x746f7431"]).to_lowercase();
    for line in [
        format!(
            "totals:         the total of the token {} of 0x746f7431 carries 2500000 from 0x746f7431, which reaches its 2500000: \
             the mandate installs and refuses every charge to it until the owner rotates again",
            usdc.to_lowercase()
        ),
        format!("totals:         the native total of 0x746f7431 carries {native} of its {NATIVE_TOTAL} from 0x746f7431"),
        format!("totals:         the total of {POOL} id 7 of 0x746f7431 carries 0 of its 20 from 0x746f7431"),
    ] {
        assert!(said.contains(&line), "{line}:\n{said}");
    }
    assert!(!said.contains("from zero"), "{said}");
    chain.ok(&["permission", "show", "--agent", &out, "--installed", "--check"]);
    assert_eq!(usdc_total(), (2_500_000, 2_500_000), "carried");
    assert!(!pay(&out, 1), "a mandate born at its total refuses every charge to it");
    chain.advance(PERIOD);
    assert!(!pay(&out, 1), "in a new window as well");

    // `permission add` continues no installation: its totals count from zero
    let added = mandate("added.json", "0x61646431", Some(account.clone()), true);
    let said = chain.ok(&["permission", "add", "--agent", &added, "--dry-run"]);
    assert!(
        said.contains(
            "totals:         every total of 0x61646431 counts from zero (`permission add` continues no earlier installation): \
             what was spent before is not counted"
        ),
        "{said}"
    );

    // a policy instance from before totals: what would install the totals is refused before
    // anything is signed. Its stand-in answers every call with two zero words and reverts `total`.
    let selector = hex::encode(&alloy::primitives::keccak256("total(address,bytes32)")[..4]);
    let older = "0x00000000000000000000000000000000000a9e17";
    chain.rpc("anvil_setCode", json!([older, format!("0x60003560e01c63{selector}1460145760406000f35b600080fd")]));
    let mut deployments: Value = serde_json::from_str(&std::fs::read_to_string(chain.dir.join("deployments.json")).unwrap()).unwrap();
    deployments["agentPolicy"] = json!(older);
    let older_file = chain.dir.join("older-deployments.json");
    std::fs::write(&older_file, deployments.to_string()).unwrap();
    let on_older = mandate("on-older.json", "0x6f6c6431", Some(account.clone()), true);
    edit(&on_older, &|v| {
        v["deployments"] = json!(older_file);
        v["policy"].as_object_mut().unwrap().remove("tokenIds");
    });
    let block = chain.rpc("eth_blockNumber", json!([]));
    let why = chain.fails(&["permission", "add", "--agent", &on_older]).to_lowercase();
    assert!(
        why.contains(&format!("and the agentpolicy at {older} (deployments.agentpolicy) does not answer `total`: it predates totals (#470)")),
        "{why}"
    );
    assert!(!why.contains("userophash"), "said before anything is signed: {why}");
    assert_eq!(chain.rpc("eth_blockNumber", json!([])), block, "nothing was sent");
}

/// #487: a rotation that changes the budget period carries the totals, and no count per
/// period. The old mandate renews its budgets each hour, with a native total and a token's,
/// and the agent pays 400000 of the token under it. The new one renews them each day, with
/// the same totals. `permission rotate` names the old installation for the totals and says,
/// before the owner signs, that each budget per period starts from zero and what each total
/// carries. Installed, the new permission's counts per period are 0 and its totals hold what
/// was charged before the rotation: the token's total then refuses a charge its day's budget
/// would allow. Two wrong predecessors, written by hand into the same batch, are refused by
/// the policy with nothing sent: another account's ended permission, and a contract whose
/// code is not the one the batch pins.
#[test]
fn a_total_is_carried_across_a_change_of_period() {
    use carry_287::*;
    use totals_470::*;
    let chain = chain_or_skip!("totals-period");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let until = far_future(&chain);
    let code = hex::decode(chain.code["mockUsdcInitCode"].as_str().unwrap().trim_start_matches("0x")).unwrap();
    let usdc = chain.send_from(FACILITATOR, None, code)["contractAddress"].as_str().unwrap().to_string();
    const HOURLY: u64 = 3600;
    const DAILY: u64 = 86_400;
    const NATIVE_TOTAL: u128 = 5_000_000_000_000_000_000;
    // the counter and a budget of 1000000 of the token a period; totals of five native
    // budgets and two and a half of the token's
    let mandate = |name: &str, permission: &'static str, account: Option<String>, period: u64| {
        let path = chain.config(
            name,
            &Cfg {
                permission,
                account,
                allow: vec![(counter.clone(), INCREMENT), (usdc.clone(), "0xa9059cbb")],
                tokens: json!([{"token": usdc, "maxPerOp": "1000000", "budget": "1000000", "total": "2500000", "payees": [PAYEE]}]),
                ..base_cfg(&owner, &agent, &counter, until)
            },
        );
        let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        v["policy"]["period"] = json!(period);
        v["policy"]["total"] = json!(NATIVE_TOTAL.to_string());
        std::fs::write(&path, v.to_string()).unwrap();
        path
    };
    // the deploy and the payment are agent operations under the hourly budget: never in an hour's last seconds
    chain.to_period_start(HOURLY);
    let account = chain.deploy(&mandate("hourly.json", "0x686f7531", None, HOURLY));
    let acct: Address = account.parse().unwrap();
    let hourly = mandate("hourly-pinned.json", "0x686f7531", Some(account.clone()), HOURLY);
    chain.send_from(FACILITATOR, Some(&usdc), mintCall { to: acct, amount: U256::from(10_000_000u64) }.abi_encode());
    let pay = |cfg: &str, amount: u64| {
        let data = Bytes::from(transferCall { to: PAYEE.parse().unwrap(), amount: U256::from(amount) }.abi_encode()).to_string();
        chain.cli(&["op", "send", "--agent", cfg, "--target", &usdc, "--data", &data]).status.success()
    };
    assert!(pay(&hourly, 400_000));
    let policy = chain.addr("agentPolicy");
    let token: Address = usdc.parse().unwrap();
    // of the native budget and of the token's: (the count of the window, the total, what was charged to it)
    let counts = |id: &[u8; 4]| {
        let id = B256::right_padding_from(id);
        let native = configsCall::abi_decode_returns(&chain.call(&policy, configsCall { account: acct, id }.abi_encode())).unwrap().spent;
        let tokens = tokenLimitCall::abi_decode_returns(&chain.call(&policy, tokenLimitCall { account: acct, id, token }.abi_encode())).unwrap().spent;
        let n = totalCall::abi_decode_returns(&chain.call(&policy, totalCall { account: acct, id }.abi_encode())).unwrap();
        let t = tokenTotalCall::abi_decode_returns(&chain.call(&policy, tokenTotalCall { account: acct, id, token }.abi_encode())).unwrap();
        ((native, n.limit, n.spent), (tokens, t.limit, t.spent))
    };
    let ((_, _, native_charged), usdc_before) = counts(b"hou1");
    assert!(native_charged > 0, "the gas of the agent's operations counts against the native total");
    assert_eq!(usdc_before, (400_000, 2_500_000, 400_000));

    // another account, whose permission 0x6f746831 has ended
    let other = chain.config("other.json", &Cfg { permission: "0x6f746831", ..base_cfg(&key(3), &agent, &counter, until) });
    chain.deploy(&other);
    chain.ok(&["permission", "revoke", "--agent", &other, "--id", "0x6f746831"]);

    // the rotation to a daily period: what it says before the owner signs
    let daily = mandate("daily.json", "0x64617931", Some(account.clone()), DAILY);
    let lines = [
        format!(
            "spent amounts:  0x64617931 starts each budget per period from zero: the budgets renew otherwise than before (3600 s, now 86400 s), \
             and the policy carries a count only within its window; its totals continue from 0x686f7531 (its installation 0 on {policy}), \
             a total being over the mandate's life"
        ),
        format!("totals:         the native total of 0x64617931 carries {native_charged} of its {NATIVE_TOTAL} from 0x686f7531"),
        format!("totals:         the total of the token {token} of 0x64617931 carries 400000 of its 2500000 from 0x686f7531"),
    ];
    let dry = chain.ok(&["permission", "rotate", "--agent", &daily, "--old-id", "0x686f7531", "--dry-run"]);
    for line in &lines {
        assert!(dry.contains(line.as_str()), "{line}:\n{dry}");
    }
    assert!(!dry.contains("carried over") && !dry.contains("counts from zero"), "{dry}");

    // the batch names the hourly installation, `(policy, code hash, id, epoch)`, once
    let call_data = dry.lines().find_map(|l| l.strip_prefix("callData: ")).unwrap().trim().trim_start_matches("0x").to_string();
    let code = chain.rpc("eth_getCode", json!([policy, "latest"]));
    let code_hash = alloy::primitives::keccak256(hex::decode(code.as_str().unwrap().trim_start_matches("0x")).unwrap());
    let words = |at: &str, id: &[u8; 4]| {
        let at: Address = at.parse().unwrap();
        hex::encode([at.into_word().as_slice(), code_hash.as_slice(), B256::right_padding_from(id).as_slice(), B256::ZERO.as_slice()].concat())
    };
    let named = words(&policy, b"hou1");
    assert_eq!(call_data.matches(&named).count(), 1, "{call_data}");
    let installed = |id: &[u8; 4]| {
        let id = B256::right_padding_from(id);
        configsCall::abi_decode_returns(&chain.call(&policy, configsCall { account: acct, id }.abi_encode())).unwrap().validUntil
    };
    let signer = chain.addr("p256Signer");
    for (wrong, what) in [(words(&policy, b"oth1"), "another account's ended permission"), (words(&signer, b"hou1"), "a contract of other code")] {
        let altered = hex::decode(call_data.replace(&named, &wrong)).unwrap();
        let calls: Vec<String> = owner_core::kernel::decode_execute(&altered)
            .unwrap()
            .into_iter()
            .map(|(to, value, data)| format!("{to}:{value}:{data}"))
            .collect();
        let mut args = vec!["op", "batch", "--agent", daily.as_str(), "--root"];
        for call in &calls {
            args.extend(["--call", call.as_str()]);
        }
        let block = chain.rpc("eth_blockNumber", json!([]));
        let refused = chain.fails(&args);
        // `InvalidConfig()`, the policy's refusal at install
        assert!(refused.contains("custom error 0x35be3ac8"), "{what}:\n{refused}");
        assert_eq!(chain.rpc("eth_blockNumber", json!([])), block, "{what}: nothing was sent:\n{refused}");
        assert!(installed(b"hou1") > alloy::primitives::aliases::U48::ZERO, "{what}: the hourly permission stays");
        assert_eq!(installed(b"day1"), alloy::primitives::aliases::U48::ZERO, "{what}: the daily one is not installed");
    }

    let said = chain.ok(&["permission", "rotate", "--agent", &daily, "--old-id", "0x686f7531"]);
    for line in &lines {
        assert!(said.contains(line.as_str()), "{line}:\n{said}");
    }
    // the counts per period start from zero; each total from what was charged to it before
    assert_eq!(counts(b"day1"), ((0, NATIVE_TOTAL, native_charged), (0, 2_500_000, 400_000)));
    // the installed view names the predecessor without saying its counts per period went on
    let shown = chain.ok(&["permission", "show", "--agent", &daily, "--installed", "--check"]);
    assert!(
        shown.contains("continues       the permission 0x686f7531")
            && shown.contains("its spent amounts where the budget period is the same, its totals whatever the period"),
        "{shown}"
    );
    assert!(!shown.contains("the spent amounts of the permission"), "{shown}");

    // a whole day's budget twice; then 100000 of the total is left, and the day's budget of
    // 1000000 would allow more: the total refuses it
    chain.to_period_start(DAILY);
    assert!(pay(&daily, 1_000_000));
    assert!(!pay(&daily, 1), "the day's budget");
    chain.advance(DAILY);
    assert!(pay(&daily, 1_000_000));
    chain.advance(DAILY);
    assert!(!pay(&daily, 100_001), "the total, which holds the 400000 paid under the hourly mandate");
    assert!(pay(&daily, 100_000));
    assert_eq!(counts(b"day1").1, (100_000, 2_500_000, 2_500_000));
    assert!(!pay(&daily, 1), "the total, with 900000 of the day's budget left");
}

// ---------------------------------------------------------------- #492: an operation, however it reached the EntryPoint

/// A contract that is not the EntryPoint and passes its calldata on to it (`forwarder`).
const VIA_492: &str = "0x00000000000000000000000000000000000c0492";
const HOUR: u64 = 3600;

/// Two mock tokens, deployed.
fn two_tokens(chain: &Chain) -> [String; 2] {
    let code = hex::decode(chain.code["mockUsdcInitCode"].as_str().unwrap().trim_start_matches("0x")).unwrap();
    [(); 2].map(|_| chain.send_from(FACILITATOR, None, code.clone())["contractAddress"].as_str().unwrap().to_string())
}

/// A mandate of the keys `(owner, agent)` with a budget of 2,000,000 an hour for each of two
/// tokens, at most 1,000,000 an operation, to `PAYEE`, and the counter: the config's path.
fn hourly_mandate(chain: &Chain, name: &str, keys: (&Key, &Key), permission: &str, account: Option<String>, tokens: &[String; 2], until: u64) -> String {
    const TRANSFER: &str = "0xa9059cbb";
    let counter = chain.addr("demoCounter");
    let limit = |token: &String| json!({"token": token, "maxPerOp": "1000000", "budget": "2000000", "payees": [PAYEE]});
    let path = chain.config(
        name,
        &Cfg {
            permission,
            account,
            allow: vec![(counter.clone(), INCREMENT), (tokens[0].clone(), TRANSFER), (tokens[1].clone(), TRANSFER)],
            tokens: json!([limit(&tokens[0]), limit(&tokens[1])]),
            ..base_cfg(keys.0, keys.1, &counter, until)
        },
    );
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    v["policy"]["period"] = json!(HOUR);
    std::fs::write(&path, v.to_string()).unwrap();
    path
}

/// A command sent through the holding bundler, which never delivers the operation and says it
/// is included, in a transaction where a contract of its own emitted the EntryPoint's event
/// for it (AK8-06). The CLI reads that transaction from the chain, finds no event of the
/// EntryPoint's own for the operation in it, and says the operation may still be included:
/// never that it was, on the bundler's word or on a copy of the event.
#[track_caller]
fn left_held(chain: &Chain, args: &[&str]) {
    use alloy::sol_types::SolEvent;
    let said = chain.fails(args);
    assert!(said.contains("the chain's receipt of it carries no UserOperationEvent of the EntryPoint for it"), "{said}");
    assert!(said.contains("it may still be included") && !said.contains("included: tx"), "{said}");
    // and the copy was there to be taken: the event's form, with this operation's hash, from
    // an address that is not the EntryPoint's
    let named = said.split("is said to be in tx ").nth(1).and_then(|t| t.split(',').next()).unwrap_or_else(|| panic!("{said}"));
    let hash = said.lines().filter_map(|l| l.strip_prefix("userOpHash:")).last().map(|v| v.trim().to_string()).unwrap_or_else(|| panic!("{said}"));
    let receipt = chain.rpc("eth_getTransactionReceipt", json!([named]));
    let copies: Vec<&Value> = receipt["logs"].as_array().unwrap().iter().filter(|l| l["topics"][0] == json!(UserOperationEvent::SIGNATURE_HASH)).collect();
    assert_eq!(copies.len(), 1, "{receipt}");
    assert_eq!(copies[0]["topics"][1], json!(hash), "{receipt}");
    assert_ne!(copies[0]["address"].as_str().unwrap().to_lowercase(), chain.addr("entryPoint").to_lowercase(), "{receipt}");
}

/// What the holding bundler took for this chain, taken out of it.
fn held(chain: &Chain) -> Vec<PackedUserOperation> {
    let mut all = HELD.lock().unwrap();
    let (mine, others): (Vec<_>, Vec<_>) = std::mem::take(&mut *all).into_iter().partition(|(url, _)| *url == chain.url);
    *all = others;
    mine.into_iter().map(|(_, op)| op).collect()
}

/// The agent's transfer of `amount` of `token` to the payee, signed and left with the holding
/// bundler `hold`: the operation, for the test to deliver. `nonce` as `op send --nonce` takes it.
fn signed_payment(chain: &Chain, hold: &str, cfg: &str, token: &str, amount: u64, nonce: Option<U256>) -> PackedUserOperation {
    let data = Bytes::from(transferCall { to: PAYEE.parse().unwrap(), amount: U256::from(amount) }.abi_encode()).to_string();
    let nonce = nonce.map(|n| format!("{n:#x}"));
    let mut args = vec!["op", "send", "--agent", cfg, "--bundler", hold, "--target", token, "--data", &data];
    if let Some(n) = &nonce {
        args.extend(["--nonce", n.as_str()]);
    }
    left_held(chain, &args);
    held(chain).pop().expect("the bundler holds the operation")
}

/// `data` sent to `to` by the stand-in facilitator, with `ops` operations in it, each of which
/// ran: the transaction's hash.
fn delivered(chain: &Chain, to: &str, data: Vec<u8>, ops: usize) -> String {
    use alloy::sol_types::SolEvent;
    let receipt = chain.send_from(FACILITATOR, Some(to), data);
    let events: Vec<&Value> =
        receipt["logs"].as_array().unwrap().iter().filter(|l| l["topics"][0] == json!(UserOperationEvent::SIGNATURE_HASH)).collect();
    assert_eq!(events.len(), ops, "the operations in {receipt}");
    for event in events {
        // nonce, success, actualGasCost, actualGasUsed
        let data = hex::decode(event["data"].as_str().unwrap().trim_start_matches("0x")).unwrap();
        assert_eq!(data[63], 1, "an operation reverted: {receipt}");
    }
    receipt["transactionHash"].as_str().unwrap().to_string()
}

/// `permission spent` with `more` arguments through the RPC `rpc`: its exit code, and all it
/// said in lower case.
fn spent(chain: &Chain, rpc: &str, cfg: &str, more: &[&str]) -> (Option<i32>, String) {
    let out = chain.output_through(rpc, &[&["permission", "spent", "--agent", cfg], more].concat());
    (out.status.code(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)).to_lowercase())
}

/// A node in front of the chain that serves the transaction `hash` with `input` as its input,
/// and everything else as the chain does.
fn serving_input(chain: &Chain, hash: &str, input: String) -> String {
    let (upstream, hash) = (chain.url.clone(), hash.to_lowercase());
    http_stub(move |body| {
        let request: Value = serde_json::from_str(body).unwrap_or(Value::Null);
        let mut answer = http_post(&upstream, body);
        if request["method"] == "eth_getTransactionByHash" && request["params"][0].as_str().map(str::to_lowercase).as_deref() == Some(&hash) {
            let mut served: Value = serde_json::from_str(&answer).unwrap();
            served["result"]["input"] = json!(input);
            answer = served.to_string();
        }
        Some(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}", answer.len()))
    })
}

/// #492: `permission spent` and `permission review` read an operation from the call that
/// handed it to the EntryPoint, `handleOps` or `handleAggregatedOps`. EntryPoint v0.7 takes
/// operations without an aggregator in a group of the aggregator `address(0)`, so a bundler
/// may deliver any operation that way. Read as `handleOps` alone, such an operation was not
/// read, and a token it alone charged in the window showed as `spent 0`, under any
/// `--alert-at`. Here the mandate is installed, and every operation of the agent delivered,
/// through `handleAggregatedOps`: the install is listed (`permission show --installed`, by the
/// same reader), the charge is shown and alerts at its share, and the review counts it. Then
/// one transaction of two groups, with another account's operation beside two of this one's:
/// each event is read from the operation it is of, so the other account's larger payment is
/// not counted here, and each of this account's two charges its own token.
#[test]
fn an_operation_through_handle_aggregated_ops_is_read() {
    const TRANSFER: &str = "0xa9059cbb";
    let chain = chain_or_skip!("aggregated");
    let (entry_point, counter) = (chain.addr("entryPoint"), chain.addr("demoCounter"));
    let until = far_future(&chain);
    let tokens = two_tokens(&chain);
    let [usdc, other] = &tokens;
    let (lc_usdc, lc_other) = (usdc.to_lowercase(), other.to_lowercase());
    let beneficiary: Address = FACILITATOR.parse().unwrap();
    let hold = fake_bundler_with(chain.url.clone(), entry_point.clone(), FakeBundler::Holds);
    // each inner list a group under no aggregator: the transaction's hash
    let aggregated = |groups: Vec<Vec<PackedUserOperation>>| {
        let ops = groups.iter().map(Vec::len).sum();
        let groups = groups.into_iter().map(|ops| UserOpsPerAggregator { userOps: ops, aggregator: Address::ZERO, signature: Bytes::new() });
        delivered(&chain, &entry_point, handleAggregatedOpsCall { opsPerAggregator: groups.collect(), beneficiary }.abi_encode(), ops)
    };

    // The account, created under another permission. The mandate is added by an operation of
    // the owner's, delivered through `handleAggregatedOps`, and read from there
    let (owner, agent) = (key(1), key(2));
    let account = chain.deploy(&chain.config("first.json", &base_cfg(&owner, &agent, &counter, until)));
    let cfg = hourly_mandate(&chain, "agent.json", (&owner, &agent), "0x61676731", Some(account.clone()), &tokens, until);
    left_held(&chain, &["permission", "add", "--agent", &cfg, "--bundler", &hold]);
    let install = aggregated(vec![held(&chain)]);
    let shown = chain.ok(&["permission", "show", "--agent", &cfg, "--installed", "--check"]);
    assert!(shown.contains(&format!("installed:      by the transaction {install}")), "{shown}");
    // another account, under a mandate of the same terms; its deploy is an agent operation
    // under the hourly budget: never in an hour's last seconds
    let (owner_b, agent_b) = (key(3), key(4));
    chain.to_period_start(HOUR);
    let account_b = chain.deploy(&hourly_mandate(&chain, "b-first.json", (&owner_b, &agent_b), "0x61676731", None, &tokens, until));
    let cfg_b = hourly_mandate(&chain, "b.json", (&owner_b, &agent_b), "0x61676731", Some(account_b.clone()), &tokens, until);
    for (token, to) in [(usdc, &account), (other, &account), (usdc, &account_b)] {
        chain.send_from(FACILITATOR, Some(token), mintCall { to: to.parse().unwrap(), amount: U256::from(10_000_000u64) }.abi_encode());
    }
    // the start of an hour, so that the operations below share a window
    chain.to_period_start(HOUR);

    // one payment of 300000, 15% of the token's budget for the hour, in a group of no aggregator
    let first = signed_payment(&chain, &hold, &cfg, usdc, 300_000, None);
    aggregated(vec![vec![first]]);
    let windows = until / HOUR - chain.now() / HOUR + 1;
    let (code, said) = spent(&chain, &chain.url, &cfg, &[]);
    assert_eq!(code, Some(0), "{said}");
    for line in [
        format!("  token {lc_usdc}: spent 300000 of 2000000 (15%); at most {} more", 2_000_000 * windows - 300_000),
        format!("  token {lc_other}: spent 0 of 2000000 (0%); at most {} more", 2_000_000 * windows),
    ] {
        assert!(said.contains(&line), "{line}:\n{said}");
    }
    assert!(!said.contains("not read") && !said.contains("up to"), "every operation was read:\n{said}");
    assert_eq!(spent(&chain, &chain.url, &cfg, &["--alert-at", "10"]).0, Some(2), "over the line:\n{said}");
    assert_eq!(spent(&chain, &chain.url, &cfg, &["--alert-at", "16"]).0, Some(0), "under the line:\n{said}");
    let review = chain.ok(&["permission", "review", "--agent", &cfg]).to_lowercase();
    for line in [
        "read:           1 operation(s)".to_string(),
        format!("  used          allow  {lc_usdc} {TRANSFER}  1 operation(s)"),
        format!("  used          token  {lc_usdc}: most in one operation 300000 (cap 1000000); most in one window 300000 (budget 2000000)"),
    ] {
        assert!(review.contains(&line), "{line}:\n{review}");
    }
    assert!(!review.contains("not read:"), "{review}");

    // One transaction, two groups: the other account's payment of 700000 of the same token and
    // this account's of 100000, then this account's of 50000 of the second token
    let theirs = signed_payment(&chain, &hold, &cfg_b, usdc, 700_000, None);
    let second = signed_payment(&chain, &hold, &cfg, usdc, 100_000, None);
    let third = signed_payment(&chain, &hold, &cfg, other, 50_000, Some(second.nonce + U256::from(1)));
    aggregated(vec![vec![theirs, second], vec![third]]);
    let (code, said) = spent(&chain, &chain.url, &cfg, &[]);
    assert_eq!(code, Some(0), "{said}");
    for line in [
        format!("  token {lc_usdc}: spent 400000 of 2000000 (20%); at most {} more", 2_000_000 * windows - 400_000),
        format!("  token {lc_other}: spent 50000 of 2000000 (2%); at most {} more", 2_000_000 * windows - 50_000),
    ] {
        assert!(said.contains(&line), "{line}:\n{said}");
    }
    assert!(!said.contains("not read") && !said.contains("up to"), "every operation was read:\n{said}");
    let review = chain.ok(&["permission", "review", "--agent", &cfg]).to_lowercase();
    for line in [
        "read:           3 operation(s)".to_string(),
        format!("  used          allow  {lc_usdc} {TRANSFER}  2 operation(s)"),
        format!("  used          allow  {lc_other} {TRANSFER}  1 operation(s)"),
        // 700000 in one operation would be the other account's payment, and 500000 in the window
        // one of this account's two read twice
        format!("  used          token  {lc_usdc}: most in one operation 300000 (cap 1000000); most in one window 400000 (budget 2000000)"),
        format!("  used          token  {lc_other}: most in one operation 50000 (cap 1000000); most in one window 50000 (budget 2000000)"),
    ] {
        assert!(review.contains(&line), "{line}:\n{review}");
    }
    assert!(!review.contains("not read:"), "{review}");
}

/// #492, the other half: an operation `permission spent` does not read is never taken for
/// one that charged nothing. Where one is not read, each token's count that no read operation
/// confirms is given as the policy's own, written "up to": this window's or an earlier one's,
/// so never less than what was spent, and `--alert-at` goes by it. The operations not read are
/// named by their transactions, and `permission review` writes no proposal from them.
///
/// First the RPC serves a transaction with an input that is not what the chain holds: cut
/// short, with an offset that points outside it, or with other calldata under the operation's
/// sender and nonce. None is a panic, and none is read as the operation: an operation is read
/// only where it hashes to the hash of the EntryPoint's event. Then, in the next hour, an
/// operation is delivered through a contract that passes its calldata on to the EntryPoint:
/// the transaction is not a call of the EntryPoint, and the operation is not read from it.
#[test]
fn an_operation_not_read_is_never_taken_for_no_charge() {
    let chain = chain_or_skip!("not-read");
    let entry_point = chain.addr("entryPoint");
    let until = far_future(&chain);
    let tokens = two_tokens(&chain);
    let [usdc, other] = &tokens;
    let (lc_usdc, lc_other) = (usdc.to_lowercase(), other.to_lowercase());
    let beneficiary: Address = FACILITATOR.parse().unwrap();
    let hold = fake_bundler_with(chain.url.clone(), entry_point.clone(), FakeBundler::Holds);
    let (owner, agent) = (key(1), key(2));
    // the deploy is an agent operation under the hourly budget: never in an hour's last seconds
    chain.to_period_start(HOUR);
    let account = chain.deploy(&hourly_mandate(&chain, "first.json", (&owner, &agent), "0x74657331", None, &tokens, until));
    let cfg = hourly_mandate(&chain, "agent.json", (&owner, &agent), "0x74657331", Some(account.clone()), &tokens, until);
    for token in &tokens {
        chain.send_from(FACILITATOR, Some(token), mintCall { to: account.parse().unwrap(), amount: U256::from(10_000_000u64) }.abi_encode());
    }
    chain.to_period_start(HOUR);

    // the calldata of an operation that pays nothing, never delivered: what the decoy carries
    left_held(&chain, &["demo", "--agent", &cfg, "--bundler", &hold]);
    let pays_nothing = held(&chain).pop().expect("the bundler holds the operation").callData;
    // a payment of 400000 of the second token, 20% of its budget, delivered by `handleOps`
    let paid = signed_payment(&chain, &hold, &cfg, other, 400_000, None);
    let input = handleOpsCall { ops: vec![paid.clone()], beneficiary }.abi_encode();
    let tx = delivered(&chain, &entry_point, input.clone(), 1);
    let windows = until / HOUR - chain.now() / HOUR + 1;
    let read = format!("  token {lc_other}: spent 400000 of 2000000 (20%); at most {} more", 2_000_000 * windows - 400_000);
    let not_read = [
        format!("  token {lc_other}: spent up to 400000 of 2000000 (20%); at most {} more", 2_000_000 * windows),
        format!("not read:       1 operation(s) of this window, in the transaction(s) {tx}: "),
    ];
    let (code, said) = spent(&chain, &chain.url, &cfg, &["--alert-at", "21"]);
    assert!(code == Some(0) && said.contains(&read) && !said.contains("not read"), "{said}");

    // the word `i` of the call's arguments, written over
    let hex_input = Bytes::from(input.clone()).to_string();
    let with_word = |i: usize, word: String| format!("{}{word}{}", &hex_input[..10 + 64 * i], &hex_input[10 + 64 * (i + 1)..]);
    let decoy = handleOpsCall { ops: vec![PackedUserOperation { callData: pays_nothing, ..paid }], beneficiary }.abi_encode();
    for (what, served) in [
        ("as the chain holds it", hex_input.clone()),
        ("the selector alone", hex_input[..10].to_string()),
        ("cut short", hex_input[..10 + 64 * 6].to_string()),
        ("the operations' offset at the input's end", with_word(0, format!("{:064x}", input.len()))),
        ("the operations' offset past any input", with_word(0, "f".repeat(64))),
        // the head of `ops[0]` begins at word 4: sender, nonce, the offset of initCode, of callData
        ("the calldata's offset past any input", with_word(7, "f".repeat(64))),
        ("other calldata under the operation's sender and nonce", Bytes::from(decoy).to_string()),
    ] {
        let (code, said) = spent(&chain, &serving_input(&chain, &tx, served), &cfg, &["--alert-at", "20"]);
        assert!(!said.contains("panicked"), "{what}:\n{said}");
        assert_eq!(code, Some(2), "{what}: the charge alerts, read or not:\n{said}");
        if what == "as the chain holds it" {
            assert!(said.contains(&read) && !said.contains("not read"), "{what}:\n{said}");
        } else {
            assert!(not_read.iter().all(|line| said.contains(line)), "{what}: {not_read:?}\n{said}");
        }
    }

    // The next hour: a payment of 300000 of the first token, 15% of its budget, handed to a
    // contract that passes it on to the EntryPoint
    chain.advance(HOUR);
    chain.rpc("anvil_setCode", json!([VIA_492, forwarder(&entry_point)]));
    let through = signed_payment(&chain, &hold, &cfg, usdc, 300_000, None);
    let tx = delivered(&chain, VIA_492, handleOpsCall { ops: vec![through], beneficiary }.abi_encode(), 1);
    let windows = until / HOUR - chain.now() / HOUR + 1;
    let (code, said) = spent(&chain, &chain.url, &cfg, &["--alert-at", "10"]);
    assert_eq!(code, Some(2), "the charge that was not read alerts:\n{said}");
    for line in [
        // the policy's count, which this hour's operation made
        format!("  token {lc_usdc}: spent up to 300000 of 2000000 (15%); at most {} more", 2_000_000 * windows),
        // the policy's count of the hour before: too high, never too low
        format!("  token {lc_other}: spent up to 400000 of 2000000 (20%); at most {} more", 2_000_000 * windows),
        format!("not read:       1 operation(s) of this window, in the transaction(s) {tx}: "),
    ] {
        assert!(said.contains(&line), "{line}:\n{said}");
    }
    // the native count is the policy's own, of this window: the gas of the operation not read
    let native = said.lines().find(|l| l.starts_with("  native: spent ")).expect("a native line");
    assert!(!native.contains("up to") && !native.starts_with("  native: spent 0 "), "{native}");
    assert_eq!(spent(&chain, &chain.url, &cfg, &["--alert-at", "21"]).0, Some(0), "under the line:\n{said}");

    // the review names it, and writes no proposal from it
    let review = chain.ok(&["permission", "review", "--agent", &cfg]).to_lowercase();
    assert!(review.contains("not read:       1 operation(s) not read from a call of the entrypoint"), "{review}");
    assert!(review.contains(&format!("their transaction(s): {tx}")), "{review}");
    let out = chain.dir.join("narrowed.json").to_string_lossy().into_owned();
    let why = chain.fails(&["permission", "review", "--agent", &cfg, "--out", &out]).to_lowercase();
    assert!(why.contains(&format!("were not read (transaction(s) {tx})")), "{why}");
    assert!(!Path::new(&out).exists(), "no proposal from an operation that was not read");
}

// ---------------------------------------------------------------- #497: a count an installation started from

/// The view of #287 a test reads directly: what a token spent under an ended installation,
/// and the window that count is of, plus one.
mod carried_497 {
    alloy::sol! {
        function tokenSpentBefore(address account, bytes32 id, uint32 epoch, address token) external view returns (uint128 spent, uint48 seen);
    }
}

/// A node in front of the chain that answers the requests `other` picks with what it gives
/// (the whole JSON-RPC answer but its `jsonrpc` and `id`), and the rest as the chain does.
fn node_with(chain: &Chain, other: impl Fn(&Value) -> Option<Value> + Send + 'static) -> String {
    let upstream = chain.url.clone();
    http_stub(move |body| {
        let request: Value = serde_json::from_str(body).unwrap_or(Value::Null);
        let answer = match other(&request) {
            Some(mut said) => {
                said["jsonrpc"] = json!("2.0");
                said["id"] = request["id"].clone();
                said.to_string()
            }
            None => http_post(&upstream, body),
        };
        Some(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}", answer.len()))
    })
}

/// #497: a permission's installation starts from the counts of the one it continues (#287),
/// each with the window it is of, and `permission spent` took a token's count for this
/// window's only when an operation of this permission, in this window, charged the token. So
/// right after a rotation to a new id, a count carried inside its window showed as `spent 0`,
/// under any `--alert-at`. Now the command asks whether the installation began in this
/// window, and then asks the ended installation it continues which window the count is of.
///
/// Held to the chain's own numbers throughout: what `permission show` prints of the policy's
/// count, what the ended installation answers, and what the policy then admits and refuses.
/// A rotation to a new id inside the window: the carried count is shown and alerts at its
/// share, from a node that keeps no earlier state too, and from one that answers for an
/// earlier block from its latest state; where the node's logs do not show the install, or
/// the install cannot be read, the count is written "up to", never 0, and a log read that
/// fails is an error. An operation of the new id adds to it; a rotation in place
/// keeps it. The same rotation in the next window: the carried count is the window's before,
/// nothing is spent, and the policy admits a whole payment at once. A rotation whose native
/// face differs carries no native count, so the window shows no operation of the new
/// installation, and the token's count is carried all the same. A rotation that carries
/// nothing, and a permission added beside, start from 0.
#[test]
fn a_carried_count_is_shown_in_the_window_it_is_of() {
    use carried_497::*;
    let chain = chain_or_skip!("carried");
    let until = far_future(&chain);
    let tokens = two_tokens(&chain);
    let [usdc, other] = &tokens;
    let (lc_usdc, lc_other) = (usdc.to_lowercase(), other.to_lowercase());
    let policy = chain.addr("agentPolicy");
    let (owner, agent) = (key(1), key(2));
    // the deploy is an agent operation under the hourly budget: never in an hour's last seconds
    chain.to_period_start(HOUR);
    let account = chain.deploy(&hourly_mandate(&chain, "first.json", (&owner, &agent), "0x74657331", None, &tokens, until));
    let acct: Address = account.parse().unwrap();
    let mandate = |name: &str, permission: &str| hourly_mandate(&chain, name, (&owner, &agent), permission, Some(account.clone()), &tokens, until);
    let first = mandate("agent.json", "0x74657331");
    chain.send_from(FACILITATOR, Some(usdc), mintCall { to: acct, amount: U256::from(10_000_000u64) }.abi_encode());
    let pay = |cfg: &str, amount: u64| {
        let data = Bytes::from(transferCall { to: PAYEE.parse().unwrap(), amount: U256::from(amount) }.abi_encode()).to_string();
        chain.cli(&["op", "send", "--agent", cfg, "--target", usdc, "--data", &data]).status.success()
    };
    // the rotation's output and its transaction
    let rotate = |new: &str, old: &str, more: &[&str]| {
        let said = chain.ok(&[&["permission", "rotate", "--agent", new, "--old-id", old], more].concat());
        let tx = said.lines().find(|l| l.starts_with("rotated ")).and_then(|l| l.split("tx ").nth(1)).and_then(|l| l.split(' ').next());
        (said.clone(), tx.unwrap_or_else(|| panic!("no transaction in: {said}")).to_string())
    };
    let windows = || until / HOUR - chain.now() / HOUR + 1;
    // a token's line: what is spent, its share, and what is left of `windows` budgets
    let line = |token: &str, spent: &str, share: &str, left: u64| format!("  token {token}: spent {spent} of 2000000 ({share}); at most {left} more");
    let shown = |cfg: &str| chain.ok(&["permission", "show", "--agent", cfg]);
    // the policy's own count of the first token, as `permission show` prints it
    let holds = |cfg: &str, count: u64| shown(cfg).to_lowercase().contains(&format!("{lc_usdc} chain 1000000 per operation, 2000000 budget (spent {count}),"));
    // the start of an hour, so that the steps below share a window
    chain.to_period_start(HOUR);

    // 800000 of the token's 2000000 for the hour, then a rotation to a new id in the same hour
    assert!(pay(&first, 800_000));
    let second = mandate("second.json", "0x63617232");
    let (said, installed_by) = rotate(&second, "0x74657331", &[]);
    assert!(said.contains("spent amounts:  carried over from 0x74657331"), "{said}");
    assert!(holds(&second, 800_000), "the policy's count, carried");
    let carried = [line(&lc_usdc, "800000", "40%", 2_000_000 * windows() - 800_000), line(&lc_other, "0", "0%", 2_000_000 * windows())];
    let (code, said) = spent(&chain, &chain.url, &second, &["--alert-at", "40"]);
    assert_eq!(code, Some(2), "the carried count alerts at its share:\n{said}");
    assert!(carried.iter().all(|l| said.contains(l)), "{carried:?}\n{said}");
    assert!(!said.contains("up to") && !said.contains("carried:"), "the count is the window's, and said so:\n{said}");
    assert_eq!(spent(&chain, &chain.url, &second, &["--alert-at", "41"]).0, Some(0), "under the line");

    // A node that keeps no earlier state: the install is found in the policy's logs, the same answer
    let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let earlier = asked.clone();
    let recent_state_only = node_with(&chain, move |request| {
        let old = request["method"] == "eth_call" && request["params"][1].as_str().is_some_and(|block| block.starts_with("0x"));
        old.then(|| {
            earlier.fetch_add(1, Ordering::SeqCst);
            json!({"error": {"code": -32000, "message": "missing trie node"}})
        })
    });
    let (code, said) = spent(&chain, &recent_state_only, &second, &["--alert-at", "40"]);
    assert!(asked.load(Ordering::SeqCst) > 0, "no earlier state was asked for: the case this checks");
    assert!(code == Some(2) && carried.iter().all(|l| said.contains(l)) && !said.contains("up to"), "{said}");
    // ... and one that answers a call for an earlier block from its latest state: it says that
    // the installation was there before the window, and of the chain's first block too, so its
    // word is not taken, and the logs give the same answer again
    let upstream = chain.url.clone();
    let latest_state_always = node_with(&chain, move |request| {
        let old = request["method"] == "eth_call" && request["params"][1].as_str().is_some_and(|block| block.starts_with("0x"));
        old.then(|| {
            let mut asked = request.clone();
            asked["params"][1] = json!("latest");
            serde_json::from_str(&http_post(&upstream, &asked.to_string())).unwrap()
        })
    });
    let (code, said) = spent(&chain, &latest_state_always, &second, &["--alert-at", "40"]);
    assert!(code == Some(2) && carried.iter().all(|l| said.contains(l)) && !said.contains("up to"), "{said}");
    // A node whose logs do not show the install the policy's state puts in this window: never 0
    let up_to = line(&lc_usdc, "up to 800000", "40%", 2_000_000 * windows());
    let policy_lc = policy.to_lowercase();
    let policy_logs = move |request: &Value| request["method"] == "eth_getLogs" && request["params"][0]["address"].to_string().to_lowercase().contains(&policy_lc);
    let none_of = policy_logs.clone();
    let (code, said) = spent(&chain, &node_with(&chain, move |request| none_of(request).then(|| json!({"result": []}))), &second, &["--alert-at", "40"]);
    assert_eq!(code, Some(2), "{said}");
    assert!(said.contains(&up_to) && said.contains("carried:        the policy's state puts the permission's install in this window"), "{said}");
    // ... and one that fails the read of those logs: an error, not a figure
    let failing = node_with(&chain, move |request| policy_logs(request).then(|| json!({"error": {"code": -32000, "message": "internal error"}})));
    let (code, said) = spent(&chain, &failing, &second, &["--alert-at", "40"]);
    assert!(code == Some(1) && !said.contains("token ") && !said.contains("panicked"), "{said}");
    // An install whose transaction is not read: the count is the policy's, written "up to"
    let (code, said) = spent(&chain, &serving_input(&chain, &installed_by, "0x765e827f".into()), &second, &["--alert-at", "40"]);
    assert_eq!(code, Some(2), "{said}");
    let unread = format!("carried:        the permission was installed in this window by the transaction {installed_by}, and what that install continues is not read");
    assert!(said.contains(&up_to) && said.contains(&unread), "{said}");

    // an operation of the new id adds to what it started from
    assert!(pay(&second, 200_000));
    let (code, said) = spent(&chain, &chain.url, &second, &["--alert-at", "50"]);
    assert!(code == Some(2) && said.contains(&line(&lc_usdc, "1000000", "50%", 2_000_000 * windows() - 1_000_000)), "{said}");
    assert_eq!(spent(&chain, &chain.url, &second, &["--alert-at", "51"]).0, Some(0), "under the line");
    // a rotation in place keeps the count, and the policy holds the window's budget to it: a
    // payment up to the budget passes and one unit more does not
    rotate(&second, "0x63617232", &[]);
    let (_, said) = spent(&chain, &chain.url, &second, &[]);
    assert!(said.contains(&line(&lc_usdc, "1000000", "50%", 2_000_000 * windows() - 1_000_000)), "{said}");
    assert!(pay(&second, 1_000_000), "up to the budget");
    assert!(!pay(&second, 1), "the policy counts what was carried in this window");
    let (_, said) = spent(&chain, &chain.url, &second, &[]);
    assert!(said.contains(&line(&lc_usdc, "2000000", "100%", 2_000_000 * windows() - 2_000_000)), "{said}");

    // The next hour: the same rotation. The count the new permission starts from is the hour
    // before's, as the ended installation says, so nothing is spent in this one
    let hour_before = chain.now() / HOUR;
    chain.advance(HOUR);
    let third = mandate("third.json", "0x63617233");
    let (said, _) = rotate(&third, "0x63617232", &[]);
    let ended: u32 = said.split("(its installation ").nth(1).and_then(|l| l.split(' ').next()).and_then(|n| n.parse().ok()).unwrap_or_else(|| panic!("{said}"));
    let before = tokenSpentBeforeCall { account: acct, id: B256::right_padding_from(&[0x63, 0x61, 0x72, 0x32]), epoch: ended, token: usdc.parse().unwrap() };
    let before = tokenSpentBeforeCall::abi_decode_returns(&chain.call(&policy, before.abi_encode())).unwrap();
    assert_eq!((before.spent, u64::try_from(before.seen).unwrap()), (2_000_000, hour_before + 1), "the count of the hour before");
    assert_eq!(chain.now() / HOUR, hour_before + 1, "the next hour");
    assert!(holds(&third, 2_000_000), "the policy's count as it stands, of the hour before");
    let (code, said) = spent(&chain, &chain.url, &third, &["--alert-at", "1"]);
    assert_eq!(code, Some(0), "nothing spent in this hour:\n{said}");
    assert!(said.contains(&line(&lc_usdc, "0", "0%", 2_000_000 * windows())) && !said.contains("up to"), "{said}");
    assert!(pay(&third, 1_000_000), "the policy counts nothing of it in this hour");
    let (_, said) = spent(&chain, &chain.url, &third, &[]);
    assert!(said.contains(&line(&lc_usdc, "1000000", "50%", 2_000_000 * windows() - 1_000_000)), "{said}");

    // A rotation to a mandate with another native face: the policy carries no native count, so
    // the new installation shows no operation in this hour; the token's count is carried
    let faced = mandate("faced.json", "0x63617234");
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&faced).unwrap()).unwrap();
    v["policy"]["nativeFace"] = json!({"token": usdc, "decimals": 6});
    v["policy"]["maxValuePerOp"] = json!("1000000000000000000");
    v["policy"]["budget"] = json!("10000000000000000000");
    std::fs::write(&faced, v.to_string()).unwrap();
    let (said, _) = rotate(&faced, "0x63617233", &[]);
    assert!(said.contains("spent amounts:  carried over from 0x63617233"), "{said}");
    assert!(shown(&faced).contains("      spent           chain 0 wei") && holds(&faced, 1_000_000), "no native count carried, the token's carried");
    let (code, said) = spent(&chain, &chain.url, &faced, &["--alert-at", "50"]);
    assert_eq!(code, Some(2), "the carried count alerts at its share:\n{said}");
    assert!(said.contains("  native: spent 0 of 10000000000000000000 (0%)"), "no native count was carried:\n{said}");
    assert!(said.contains(&line(&lc_usdc, "1000000", "50%", 2_000_000 * windows() - 1_000_000)) && !said.contains("up to"), "{said}");
    assert_eq!(spent(&chain, &chain.url, &faced, &["--alert-at", "51"]).0, Some(0), "under the line");
    assert!(pay(&faced, 1_000_000), "up to the budget");
    assert!(!pay(&faced, 1), "the policy counts what was carried in this hour");
    let (_, said) = spent(&chain, &chain.url, &faced, &[]);
    assert!(said.contains(&line(&lc_usdc, "2000000", "100%", 2_000_000 * windows() - 2_000_000)), "{said}");

    // what carries nothing starts from 0: a rotation with `--no-carry`, and a permission added beside
    let afresh = mandate("afresh.json", "0x63617235");
    let (said, _) = rotate(&afresh, "0x63617234", &["--no-carry"]);
    assert!(said.contains("starts from zero: --no-carry"), "{said}");
    let beside = mandate("beside.json", "0x63617236");
    chain.ok(&["permission", "add", "--agent", &beside]);
    for cfg in [&afresh, &beside] {
        assert!(holds(cfg, 0), "the policy's count");
        let (code, said) = spent(&chain, &chain.url, cfg, &["--alert-at", "1"]);
        assert!(code == Some(0) && said.contains(&line(&lc_usdc, "0", "0%", 2_000_000 * windows())) && !said.contains("up to"), "{said}");
    }
}

/// #499: an agent operation built in a budget period's last 20 seconds waits for the next
/// period by the chain's clock, the latest block's time, which the policy and the EntryPoint
/// judge by, and not by the machine's, which this test does not set. With the latest block
/// 10 s before an hour's end the CLI says the period ends in 10 s and waits; a block in the
/// next hour ends the wait, well before the CLI's own limit of those 10 s and 30 more, and
/// the operation names that hour and is mined in it.
#[test]
fn an_operation_at_a_periods_end_waits_for_the_chains_next_period() {
    let chain = chain_or_skip!("period-edge");
    let until = far_future(&chain);
    let tokens = two_tokens(&chain);
    let (owner, agent) = (key(1), key(2));
    chain.to_period_start(HOUR);
    let account = chain.deploy(&hourly_mandate(&chain, "first.json", (&owner, &agent), "0x74657331", None, &tokens, until));
    let cfg = hourly_mandate(&chain, "agent.json", (&owner, &agent), "0x74657331", Some(account), &tokens, until);
    let end = (chain.now() / HOUR + 1) * HOUR;
    chain.rpc("evm_setNextBlockTimestamp", json!([end - 10]));
    chain.rpc("evm_mine", json!([]));
    let before = chain.counter();

    let mut demo = chain.command(&["demo", "--agent", &cfg]).stdout(Stdio::null()).stderr(Stdio::piped()).spawn().unwrap();
    let mut stderr = BufReader::new(demo.stderr.take().unwrap());
    let mut said = String::new();
    while !said.contains("waiting for the next one") && stderr.read_line(&mut said).unwrap() > 0 {}
    assert!(said.contains("period:         this budget period ends in 10 s; waiting for the next one"), "{said}");
    let mined = Instant::now();
    chain.rpc("evm_setNextBlockTimestamp", json!([end]));
    chain.rpc("evm_mine", json!([]));
    let status = demo.wait().unwrap();
    stderr.read_to_string(&mut said).unwrap();
    assert!(status.success(), "{said}");
    assert!(mined.elapsed() < Duration::from_secs(30), "the wait ended on the chain's block, not on the CLI's limit");
    assert_eq!(chain.counter(), before + U256::from(1));
}

// ---------------------------------------------------------------- Circle's Gateway

mod gateway_abi {
    alloy::sol! {
        struct Intent {
            uint256 maxBlockHeight;
            uint256 maxFee;
            uint32 version;
            uint32 sourceDomain;
            uint32 destinationDomain;
            bytes32 sourceContract;
            bytes32 destinationContract;
            bytes32 sourceToken;
            bytes32 destinationToken;
            bytes32 sourceDepositor;
            bytes32 destinationRecipient;
            bytes32 sourceSigner;
            bytes32 destinationCaller;
            uint256 value;
            bytes32 salt;
            uint48 vouchUntil;
        }
        function accept(Intent i, bytes signature) external;
        function support(address token) external;
        function availableBalance(address token, address depositor) external view returns (uint256);
        function isTransferSpecHashUsed(bytes32 transferSpecHash) external view returns (bool);
    }
}

/// `gatewayMint(bytes,bytes)` of Gateway's minter.
const GATEWAY_MINT: &str = "0x9fb01cc5";
/// The signing key of the stand-in's attestations: Circle's attestation signer.
const ATTESTER_KEY: [u8; 32] = [0xa7; 32];

/// An attestation of Circle's for `spec` (`Attestations.sol`): the magic, the
/// destination's block height, the spec's length and the spec; and the
/// attestation signer's signature over its hash, as the minter checks it.
fn attest(magic: [u8; 4], height: u64, spec: &[u8]) -> (Vec<u8>, Vec<u8>) {
    use alloy::signers::SignerSync;
    let mut a = magic.to_vec();
    a.extend_from_slice(&U256::from(height).to_be_bytes::<32>());
    a.extend_from_slice(&u32::try_from(spec.len()).unwrap().to_be_bytes());
    a.extend_from_slice(spec);
    let signer = alloy::signers::local::PrivateKeySigner::from_bytes(&B256::from(ATTESTER_KEY)).unwrap();
    let sig = signer.sign_message_sync(alloy::primitives::keccak256(&a).as_slice()).unwrap();
    (a, sig.as_bytes().to_vec())
}

/// The spec's byte encoding (`TransferSpec.sol`) from a burn intent as Circle's API takes it.
fn spec_of(intent: &Value) -> Vec<u8> {
    let s = &intent["spec"];
    let mut out = vec![0xca, 0x85, 0xde, 0xf7];
    for k in ["version", "sourceDomain", "destinationDomain"] {
        out.extend_from_slice(&u32::try_from(s[k].as_u64().unwrap()).unwrap().to_be_bytes());
    }
    for k in [
        "sourceContract",
        "destinationContract",
        "sourceToken",
        "destinationToken",
        "sourceDepositor",
        "destinationRecipient",
        "sourceSigner",
        "destinationCaller",
    ] {
        out.extend_from_slice(s[k].as_str().unwrap().parse::<B256>().unwrap().as_slice());
    }
    out.extend_from_slice(&s["value"].as_str().unwrap().parse::<U256>().unwrap().to_be_bytes::<32>());
    out.extend_from_slice(s["salt"].as_str().unwrap().parse::<B256>().unwrap().as_slice());
    out.extend_from_slice(&0u32.to_be_bytes());
    out
}

/// What the stand-in of Circle's API does: honest, or one of the hostile modes.
type Mode = Arc<std::sync::Mutex<&'static str>>;
/// What it signed last: the attestation and its signature.
type Attested = Arc<std::sync::Mutex<Option<(Vec<u8>, Vec<u8>)>>>;

/// A stand-in of Circle's Gateway API on the local chain. `/v1/transfer` asks
/// the account as Circle's enclave does, through the wallet stand-in's
/// `accept` (`isValidSignature` for the intent's digest, by `eth_call`), and
/// answers with an attestation signed by `ATTESTER_KEY`. The hostile modes:
/// `other-recipient` and `other-amount` attest another spec than the one
/// asked for, `set` answers a set of attestations, `refuse-once` refuses the
/// signature once and then answers, `refuse` answers 400 for another reason,
/// `estimate-high` estimates a fee above any cap, `bad-gateway` answers 502
/// as a front end would, `silent` takes the request and answers nothing.
fn gateway_api(chain_url: String, wallet: String, mode: Mode, attested: Attested) -> String {
    let reply = |status: &str, body: String| {
        Some(format!("HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()))
    };
    let transfers = std::sync::Mutex::new(Vec::<(String, String)>::new());
    http_route(move |line, body| {
        let path = line.split_whitespace().nth(1).unwrap_or_default().to_string();
        let now = *mode.lock().unwrap();
        if path == "/v1/estimate" {
            let mut asked: Value = serde_json::from_str(body).unwrap();
            asked[0]["maxFee"] = json!(if now == "estimate-high" { "2010001" } else { "10000" });
            // the testnet API answers a bare list (read on 2026-12-19); its OpenAPI wraps it in `body` beside `fees`: one of each
            if now == "estimate-high" {
                return reply("200 OK", json!({"body": [{"burnIntent": asked[0]}], "fees": {"total": "0.01", "token": "USDC", "perIntent": []}}).to_string());
            }
            return reply("200 OK", json!([{"burnIntent": asked[0]}]).to_string());
        }
        if path == "/v1/balances" {
            let asked: Value = serde_json::from_str(body).unwrap();
            let source = &asked["sources"][0];
            let balances = json!([{"domain": source["domain"], "depositor": source["depositor"], "balance": "5"}]);
            return reply("200 OK", json!({"token": asked["token"], "balances": balances}).to_string());
        }
        if let Some(id) = path.strip_prefix("/v1/transfer/") {
            let found = transfers.lock().unwrap().iter().find(|t| t.0 == id).cloned();
            return match found {
                Some((_, hash)) => {
                    reply("200 OK", json!({"status": "confirmed", "burnIntents": [{"transferSpecHash": hash, "maxBlockHeight": "1", "maxFee": "1"}]}).to_string())
                }
                None => reply("404 Not Found", json!({"code": 404, "message": "not found"}).to_string()),
            };
        }
        if path != "/v1/transfer" {
            return reply("404 Not Found", "{}".into());
        }
        let asked: Value = serde_json::from_str(body).unwrap();
        assert_eq!(asked[0]["contractSigner"], json!(true), "the request names the account as a contract signer");
        if now == "refuse" {
            return reply("400 Bad Request", json!({"code": 400, "message": "insufficient balance"}).to_string());
        }
        // a front end's answer for Circle, and none at all: neither says whether Circle took the transfer
        if now == "bad-gateway" {
            return reply("502 Bad Gateway", "upstream timed out".into());
        }
        if now == "silent" {
            return None;
        }
        if now == "refuse-once" {
            *mode.lock().unwrap() = "";
            return reply("400 Bad Request", json!({"code": 400, "message": "invalid signature"}).to_string());
        }
        let b = &asked[0]["burnIntent"];
        let s = &b["spec"];
        let w = |k: &str| s[k].as_str().unwrap().parse::<B256>().unwrap();
        let n = |k: &str| u32::try_from(s[k].as_u64().unwrap()).unwrap();
        let intent = gateway_abi::Intent {
            maxBlockHeight: b["maxBlockHeight"].as_str().unwrap().parse().unwrap(),
            maxFee: b["maxFee"].as_str().unwrap().parse().unwrap(),
            version: n("version"),
            sourceDomain: n("sourceDomain"),
            destinationDomain: n("destinationDomain"),
            sourceContract: w("sourceContract"),
            destinationContract: w("destinationContract"),
            sourceToken: w("sourceToken"),
            destinationToken: w("destinationToken"),
            sourceDepositor: w("sourceDepositor"),
            destinationRecipient: w("destinationRecipient"),
            sourceSigner: w("sourceSigner"),
            destinationCaller: w("destinationCaller"),
            value: s["value"].as_str().unwrap().parse().unwrap(),
            salt: w("salt"),
            vouchUntil: alloy::primitives::aliases::U48::ZERO,
        };
        let signature: Bytes = asked[0]["signature"].as_str().unwrap().parse().unwrap();
        // the enclave: the account asked once, for this intent's digest
        let call = gateway_abi::acceptCall { i: intent, signature }.abi_encode();
        let rpc = json!({"jsonrpc": "2.0", "id": 1, "method": "eth_call", "params": [{"to": wallet, "data": Bytes::from(call).to_string()}, "latest"]});
        let answer: Value = serde_json::from_str(&http_post(&chain_url, &rpc.to_string())).unwrap();
        if answer.get("error").is_some() {
            return reply("400 Bad Request", json!({"code": 400, "message": "invalid signature"}).to_string());
        }
        let mut spec = spec_of(b);
        match now {
            "other-recipient" => spec[176..208].copy_from_slice(B256::left_padding_from(&[0xba, 0xd0]).as_slice()),
            "other-amount" => spec[303] ^= 1,
            _ => {}
        }
        let magic = if now == "set" { [0x1e, 0x12, 0xdb, 0x71] } else { [0xff, 0x6f, 0xb3, 0x34] };
        let (a, sig) = attest(magic, 1_000_000, &spec);
        *attested.lock().unwrap() = Some((a.clone(), sig.clone()));
        let id = format!("00000000-0000-0000-0000-{:012x}", transfers.lock().unwrap().len());
        transfers.lock().unwrap().push((id.clone(), alloy::primitives::keccak256(&spec).to_string()));
        let fees = json!({"total": "0.01", "token": "USDC", "perIntent": []});
        let attested = json!({
            "transferId": id, "attestation": Bytes::from(a).to_string(), "signature": Bytes::from(sig).to_string(),
            "fees": fees, "expirationBlock": "1000000",
        });
        reply("201 Created", attested.to_string())
    })
}

/// Transfers at Circle's Gateway under a mandate, end to end on the local
/// chain: the decoder of this source, stand-ins of Circle's wallet and minter
/// (`contracts/test`) and of Circle's API. The owner installs a mandate of
/// one Gateway venue with its allowance to the wallet; the agent deposits,
/// transfers to the account itself (registered, charged its value and fee
/// cap, signed, attested) and mints on the destination as its own
/// operation. Refused before anything is signed: an unlisted recipient, a fee
/// above the route's cap (given, or Circle's estimate), a vouching time above
/// the venue's life, a balance in the wallet short of the transfer. Refused
/// before a mint: an attestation of another recipient or amount, a set, one
/// of another spec, domain or caller, an expired or used one.
#[test]
fn gateway_transfers_under_a_mandate() {
    let chain = chain_or_skip!("gateway");
    let (owner, agent) = (key(1), key(2));
    let counter = chain.addr("demoCounter");
    let policy = chain.addr("agentPolicy");
    let until = far_future(&chain);
    let fixture: Value = serde_json::from_str(
        &std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/trading-code.json")).unwrap(),
    )
    .unwrap();
    let deploy = |name: &str, args: Vec<u8>| {
        let mut code = hex::decode(fixture[name].as_str().unwrap().trim_start_matches("0x")).unwrap();
        code.extend(args);
        chain.send_from(FACILITATOR, None, code)["contractAddress"].as_str().unwrap().to_string()
    };
    let word = |a: &str| a.parse::<Address>().unwrap().abi_encode();

    // the policy of this source in the place of the deployed one
    let built = deploy("agentPolicyInitCode", policy_args(&chain));
    let code = chain.rpc("eth_getCode", json!([built, "latest"]));
    chain.rpc("anvil_setCode", json!([policy, code]));

    // Circle's side: the wallet here (Arc testnet's domain 26), the minter "there" (Base
    // Sepolia's domain 6, on this same chain), its attestation signer
    let separator: B256 = "0x23a37920eca61226c76d13c4462857a362147e4b18da665dba894fa297ae4f34".parse().unwrap();
    let (usd, usd_there) = (deploy("mockTokenInitCode", vec![]), deploy("mockTokenInitCode", vec![]));
    let wallet = deploy("gatewayWalletStandInInitCode", (26u32, separator).abi_encode());
    chain.send_from(FACILITATOR, Some(&wallet), gateway_abi::supportCall { token: usd.parse().unwrap() }.abi_encode());
    let attester = alloy::signers::local::PrivateKeySigner::from_bytes(&B256::from(ATTESTER_KEY)).unwrap().address();
    let minter = deploy("gatewayMinterStandInInitCode", (6u32, attester).abi_encode());
    let decoder = deploy("gatewayIntentDecoderInitCode", word(&wallet));
    let decoder_code = chain.rpc("eth_getCode", json!([decoder, "latest"]));
    let decoder_hash = alloy::primitives::keccak256(hex::decode(decoder_code.as_str().unwrap().trim_start_matches("0x")).unwrap());

    let account = chain.deploy(&chain.config("agent.json", &base_cfg(&owner, &agent, &counter, until)));
    const PERIOD: u64 = 30 * 86_400;
    chain.to_period_start(PERIOD);
    let listed = "0x00000000000000000000000000000000000057ed";
    // the mandate: 4 a time, 10 a period; transfers to the account itself and to one listed
    // recipient, at most 2.01 of fee each; the agent's own mint at the minter
    let mandate = |name: &str, change: &dyn Fn(&mut Value)| {
        let path = chain.config(
            name,
            &Cfg {
                permission: "0x67777031",
                allow: vec![(counter.clone(), INCREMENT), (policy.clone(), ORDER_REGISTER), (minter.clone(), GATEWAY_MINT)],
                account: Some(account.clone()),
                tokens: json!([{"token": usd, "maxPerOp": "4000000", "budget": "10000000", "payees": "none"}]),
                ..base_cfg(&owner, &agent, &counter, until)
            },
        );
        let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        v["policy"]["period"] = json!(PERIOD);
        let route = |recipient: &str| {
            json!({"sourceToken": usd, "destinationDomain": 6, "destinationContract": minter, "destinationToken": usd_there, "recipient": recipient, "maxFee": "2010000"})
        };
        v["policy"]["venues"] = json!([{
            "kind": "gateway", "decoder": decoder, "codeHash": decoder_hash.to_string(), "maxLife": 3600, "deposits": true,
            "routes": [route("account"), route(listed)],
        }]);
        change(&mut v);
        std::fs::write(&path, v.to_string()).unwrap();
        path
    };
    let cfg = mandate("gateway.json", &|_| {});

    // the terms go to the decoder's own `checkConfig`: no vouching for more than an hour
    let long = mandate("long.json", &|v| v["policy"]["venues"][0]["maxLife"] = json!(3601));
    let why = chain.fails(&["permission", "show", "--agent", &long]);
    assert!(why.contains("refuses this config's terms") && why.contains("one above an hour"), "{why}");
    // routes belong to a Gateway venue only
    let rules = mandate("rules.json", &|v| v["policy"]["venues"][0]["kind"] = json!("rules"));
    let why = chain.fails(&["permission", "show", "--agent", &rules]);
    assert!(why.contains("only a venue of kind `gateway` has them"), "{why}");
    // the deployments file's decoder is taken without its code hash, any other only with it
    let unpinned = mandate("unpinned.json", &|v| {
        v["policy"]["venues"][0].as_object_mut().unwrap().remove("codeHash");
    });
    let why = chain.fails(&["permission", "show", "--agent", &unpinned]);
    assert!(why.contains("state its `codeHash`") && why.contains("gatewayIntentDecoder"), "{why}");
    let dep_path = chain.dir.join("deployments.json");
    let mut dep: Value = serde_json::from_str(&std::fs::read_to_string(&dep_path).unwrap()).unwrap();
    dep["gatewayIntentDecoder"] = json!(decoder);
    std::fs::write(&dep_path, dep.to_string()).unwrap();
    chain.ok(&["permission", "show", "--agent", &unpinned]);

    let acct: Address = account.parse().unwrap();
    let (usd_a, wallet_a): (Address, Address) = (usd.parse().unwrap(), wallet.parse().unwrap());
    let balance = |token: &str, who: Address| U256::from_be_slice(&chain.call(token, balanceOfCall { account: who }.abi_encode()));
    let in_wallet = || U256::from_be_slice(&chain.call(&wallet, gateway_abi::availableBalanceCall { token: usd_a, depositor: acct }.abi_encode()));
    let allowance = || U256::from_be_slice(&chain.call(&usd, trading_abi::allowanceCall { owner: acct, spender: wallet_a }.abi_encode()));
    let spent = |n: u64| chain.ok(&["permission", "show", "--agent", &cfg]).contains(&format!("(spent {n})"));
    chain.send_from(FACILITATOR, Some(&usd), mintCall { to: acct, amount: U256::from(100_000_000u64) }.abi_encode());

    // the owner's one operation: the old permission out, this one in, the wallet's allowance given
    chain.ok(&["permission", "rotate", "--agent", &cfg, "--old-id", "0x74657331"]);
    assert_eq!(allowance(), U256::from(10_000_000u64), "one budget, to the wallet");
    let shown = chain.ok(&["permission", "show", "--agent", &cfg, "--check"]);
    assert!(shown.contains("ok venue") && !shown.contains("DIFF"), "{shown}");

    let mode: Mode = Arc::new(std::sync::Mutex::new(""));
    let attested: Attested = Arc::new(std::sync::Mutex::new(None));
    let api = gateway_api(chain.url.clone(), wallet.clone(), mode.clone(), attested.clone());
    let transfer = |more: &[&str]| -> Vec<String> {
        let mut args: Vec<String> =
            ["gateway", "transfer", "--agent", &cfg, "--api", &api, "--to-domain", "6", "--amount", "1000000"].iter().map(|s| s.to_string()).collect();
        args.extend(more.iter().map(|s| s.to_string()));
        args
    };
    let run = |args: &[String]| chain.cli(&args.iter().map(String::as_str).collect::<Vec<_>>());
    let done = |args: &[String]| -> Value {
        let out = run(args);
        let (stdout, stderr) = (String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert!(out.status.success(), "{args:?} failed:\n{stderr}\n{stdout}");
        serde_json::from_str(stdout.lines().find(|l| l.starts_with('{')).unwrap_or_else(|| panic!("no JSON in: {stdout}"))).unwrap()
    };
    let refused = |args: &[String]| -> String {
        let out = run(args);
        let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert!(!out.status.success(), "{args:?} was expected to be refused:\n{text}");
        text
    };

    // nothing in Circle's wallet yet: refused before anything is signed
    let why = refused(&transfer(&["--max-fee", "10000"]));
    assert!(why.contains("`gateway deposit` first"), "{why}");
    assert!(spent(0));

    // the agent's deposit: through the decoder, uncharged, out of the owner's allowance
    let d = done(&["gateway", "deposit", "--agent", &cfg, "5000000"].map(String::from));
    assert_eq!(d["deposited"], "5000000");
    assert_eq!(in_wallet(), U256::from(5_000_000u64));
    assert_eq!(allowance(), U256::from(5_000_000u64));
    assert!(spent(0), "a deposit is not charged");
    // where the owner allows no deposits, the agent makes none
    let no_deposits = mandate("no-deposits.json", &|v| v["policy"]["venues"][0]["deposits"] = json!(false));
    let why = refused(&["gateway", "deposit", "--agent", &no_deposits, "1000000"].map(String::from));
    assert!(why.contains("the owner allows no deposits under this mandate"), "{why}");

    // a dry run: the intent and the request, nothing registered, signed or sent
    let dry = done(&transfer(&["--max-fee", "10000", "--dry-run"]));
    assert_eq!(dry["sent"], json!(false));
    let request = &dry["request"][0];
    assert_eq!(request["contractSigner"], json!(true));
    let spec = &request["burnIntent"]["spec"];
    let padded = |a: &str| B256::left_padding_from(a.parse::<Address>().unwrap().as_slice()).to_string();
    assert_eq!(spec["destinationRecipient"], json!(padded(&account)), "to the account itself");
    assert_eq!(spec["sourceDepositor"], json!(padded(&account)));
    assert_eq!(spec["sourceSigner"], json!(padded(&account)));
    assert_eq!(spec["destinationCaller"], json!(B256::ZERO.to_string()));
    assert_eq!((spec["sourceDomain"].clone(), spec["destinationDomain"].clone(), spec["hookData"].clone()), (json!(26), json!(6), json!("0x")));
    assert_eq!(request["burnIntent"]["maxFee"], "10000");
    assert_eq!(dry["charged"], "1010000");
    assert!(spent(0), "a dry run charges nothing");

    // refused before anything is signed: an unlisted recipient, a fee above the cap (given,
    // or Circle's estimate), a vouching time above the venue's life
    let why = refused(&transfer(&["--max-fee", "10000", "--to", "0x0000000000000000000000000000000000000bad"]));
    assert!(why.contains("no route of this mandate to domain 6 pays") && why.contains("Nothing was signed"), "{why}");
    let why = refused(&transfer(&["--max-fee", "2010001"]));
    assert!(why.contains("a fee cap of 2010001 is above the 2010000 this route allows Circle"), "{why}");
    *mode.lock().unwrap() = "estimate-high";
    let why = refused(&transfer(&[]));
    assert!(why.contains("a fee cap of 2010001 is above") && why.contains("Circle's estimate"), "{why}");
    *mode.lock().unwrap() = "";
    let why = refused(&transfer(&["--max-fee", "10000", "--vouch-for", "3601"]));
    assert!(why.contains("at most 3600 s"), "{why}");
    assert!(spent(0), "nothing refused was charged");

    // the transfer: Circle's estimated fee, registered and charged, vouched for, attested
    let t = done(&transfer(&[]));
    assert_eq!(t["charged"], "1010000");
    assert!(spent(1_010_000));
    let (attestation, signature, spec_hash) =
        (t["attestation"].as_str().unwrap().to_string(), t["signature"].as_str().unwrap().to_string(), t["transferSpecHash"].as_str().unwrap().to_string());
    // the account's signature for the registered intent again, by `order vouch`
    let vouched = done(&["order", "vouch", "--agent", &cfg, "--order", t["order"].as_str().unwrap()].map(String::from));
    assert_eq!(vouched["digest"], t["digest"]);
    assert_eq!(vouched["signature"].as_str().unwrap().len(), 2 + 2 * 70, "the permission's 70 bytes");
    // an intent never registered: the agent's key does not sign it
    let mut other = hex::decode(t["order"].as_str().unwrap().trim_start_matches("0x")).unwrap();
    other[14 * 32 + 31] ^= 1;
    let why = refused(&["order", "vouch", "--agent", &cfg, "--order", &Bytes::from(other).to_string()].map(String::from));
    assert!(why.contains("is not registered under this permission"), "{why}");

    // the mint, as the agent's own operation on the destination
    let mint = |a: &str, s: &str, h: &str| -> Vec<String> {
        ["gateway", "mint", "--agent", &cfg, "--attestation", a, "--signature", s, "--spec-hash", h].iter().map(|s| s.to_string()).collect()
    };
    let m = done(&mint(&attestation, &signature, &spec_hash));
    assert_eq!(m["value"], "1000000");
    assert_eq!(balance(&usd_there, acct), U256::from(1_000_000u64));
    let why = refused(&mint(&attestation, &signature, &spec_hash));
    assert!(why.contains("is minted already"), "{why}");
    // Circle's record of it, and the wallet's: not burned yet
    let status = done(&["gateway", "status", "--agent", &cfg, "--api", &api, "--id", t["transferId"].as_str().unwrap()].map(String::from));
    assert_eq!(status["circle"]["status"], "confirmed");
    assert_eq!(status["burned"][0], json!({"transferSpecHash": spec_hash, "burnedHere": false}));
    let b = done(&["gateway", "balance", "--agent", &cfg, "--api", &api].map(String::from));
    assert_eq!(b["balances"][0]["inTheWallet"], "5000000");
    assert_eq!(b["balances"][0]["circle"]["balances"][0]["domain"], json!(26));
    // the same, once for the routes' one token, where the owner allows the agent no deposits
    let routes = serde_json::from_str::<Value>(&std::fs::read_to_string(&no_deposits).unwrap()).unwrap()["policy"]["venues"][0]["routes"].clone();
    assert!(routes.as_array().unwrap().len() == 2 && routes[0]["sourceToken"] == routes[1]["sourceToken"], "{routes}");
    let read = done(&["gateway", "balance", "--agent", &no_deposits, "--api", &api].map(String::from));
    assert_eq!(read["balances"], b["balances"]);
    assert_eq!(read["balances"].as_array().unwrap().len(), 1, "{read}");

    // a hostile API: an attestation of another recipient, or another amount, or a set, is
    // refused before a mint; the transfer stays charged, as a registered order does
    *mode.lock().unwrap() = "other-recipient";
    let why = refused(&transfer(&["--max-fee", "10000"]));
    assert!(why.contains("Circle's attestation is of another transfer") && why.contains("not minted"), "{why}");
    let ours = why.split("the one the account vouched for (spec ").nth(1).unwrap()[..66].to_string();
    assert!(spent(2_020_000));
    let (hostile, hostile_sig) = attested.lock().unwrap().clone().unwrap();
    let why = refused(&mint(&Bytes::from(hostile).to_string(), &Bytes::from(hostile_sig).to_string(), &ours));
    assert!(why.contains(&format!("not of {ours}, the transfer the account vouched for: not minted")), "{why}");
    assert!(balance(&usd_there, "0x000000000000000000000000000000000000bad0".parse().unwrap()).is_zero());
    *mode.lock().unwrap() = "other-amount";
    let why = refused(&transfer(&["--max-fee", "10000"]));
    assert!(why.contains("Circle's attestation is of another transfer"), "{why}");
    *mode.lock().unwrap() = "set";
    let why = refused(&transfer(&["--max-fee", "10000"]));
    assert!(why.contains("a set of attestations"), "{why}");
    *mode.lock().unwrap() = "refuse";
    let why = refused(&transfer(&["--max-fee", "10000"]));
    assert!(why.contains("booked, not delivered: Circle answered 400") && why.contains("charged to the budget until the period turns"), "{why}");
    assert!(spent(5_050_000));
    // Circle reads the chain late: a refusal of the signature is asked again
    *mode.lock().unwrap() = "refuse-once";
    let t = done(&transfer(&["--max-fee", "10000"]));
    assert!(t["attestation"].as_str().is_some(), "{t}");

    // #603: an answer that does not say whether Circle took the transfer is not "not delivered":
    // a front end's 502, and none within the time allowed. Each is said as not known, and each
    // failure after the registration names what the registered transfer is checked and sent again with
    assert!(spent(6_060_000));
    let kept = |why: &str, what: &str| {
        why.lines().find_map(|l| l.trim_start().strip_prefix(what)).unwrap_or_else(|| panic!("no `{what}` in: {why}")).trim().to_string()
    };
    *mode.lock().unwrap() = "refuse";
    let why = refused(&transfer(&["--max-fee", "10000"]));
    assert!(why.contains("booked, not delivered: Circle answered 400") && !why.contains("not known"), "{why}");
    assert!(kept(&why, "order:").starts_with("0x") && kept(&why, "transferSpecHash:").len() == 66, "{why}");
    *mode.lock().unwrap() = "bad-gateway";
    let why = refused(&transfer(&["--max-fee", "10000"]));
    assert!(why.contains("whether Circle took the transfer is not known: the answer was 502: upstream timed out"), "{why}");
    assert!(!why.contains("not delivered") && why.contains("A second `gateway transfer` would register a second transfer, charged again"), "{why}");
    *mode.lock().unwrap() = "silent";
    let why = refused(&transfer(&["--max-fee", "10000", "--timeout", "1"]));
    assert!(why.contains("whether Circle took the transfer is not known: the request had no answer that could be read"), "{why}");
    assert!(!why.contains("not delivered") && why.contains("charged to the budget until the period turns"), "{why}");
    assert!(spent(9_090_000));
    // what was kept is the registered transfer: the account vouches for those bytes, the request
    // put again as it is gets that transfer's attestation, and the agent mints it. Nothing more is charged
    *mode.lock().unwrap() = "";
    let (order, spec_hash, request) = (kept(&why, "order:"), kept(&why, "transferSpecHash:"), kept(&why, "request:"));
    let vouched = chain.ok(&["order", "vouch", "--agent", &cfg, "--order", &order]);
    assert!(vouched.contains("\"signature\":\"0x02"), "{vouched}");
    let again: Value = serde_json::from_str(&http_post(&format!("{api}/v1/transfer"), &request)).unwrap();
    let minted = done(&mint(again["attestation"].as_str().unwrap(), again["signature"].as_str().unwrap(), &spec_hash));
    assert_eq!(minted["transferSpecHash"], json!(spec_hash), "{minted}");
    assert!(spent(9_090_000), "put again, the transfer is charged once");

    // the mint's own checks, on attestations signed by Circle's signer: of the spec asked,
    // for this chain's domain, for a caller this account may be, before its height
    let spec_with = |domain: u32, caller: &str, salt: u8| {
        let mut s = spec_of(&t["intent"]);
        s[12..16].copy_from_slice(&domain.to_be_bytes());
        s[240..272].copy_from_slice(B256::left_padding_from(caller.parse::<Address>().unwrap().as_slice()).as_slice());
        s[335] = salt;
        s
    };
    let try_mint = |spec: &[u8], height: u64| {
        let (a, sig) = attest([0xff, 0x6f, 0xb3, 0x34], height, spec);
        refused(&mint(&Bytes::from(a).to_string(), &Bytes::from(sig).to_string(), &alloy::primitives::keccak256(spec).to_string()))
    };
    let zero = "0x0000000000000000000000000000000000000000";
    let why = try_mint(&spec_with(7, zero, 1), 1_000_000);
    assert!(why.contains("is of Circle's domain 6, and the transfer goes to domain 7"), "{why}");
    let why = try_mint(&spec_with(6, "0x000000000000000000000000000000000000bEEF", 2), 1_000_000);
    assert!(why.contains("only 0x000000000000000000000000000000000000bEEF may submit this mint"), "{why}");
    let why = try_mint(&spec_with(6, zero, 3), 1);
    assert!(why.contains("the attestation expired at block 1"), "{why}");

    // The wallet's allowance goes with the mandate (AK8-02). A rotation to a mandate without
    // the venue, the terms of the old one in no config at hand: refused, the allowance
    // standing; with --old-config, done, and the allowance is zero after it
    assert!(!allowance().is_zero());
    let plain = mandate("plain.json", &|v| {
        v["permissionId"] = json!("0x67777032");
        v["policy"].as_object_mut().unwrap().remove("venues");
    });
    let why = chain.fails(&["permission", "rotate", "--agent", &plain, "--old-id", "0x67777031"]);
    assert!(why.contains("--old-config"), "{why}");
    assert!(!allowance().is_zero());
    chain.ok(&["permission", "rotate", "--agent", &plain, "--old-id", "0x67777031", "--old-config", &cfg]);
    assert!(allowance().is_zero(), "{}", allowance());
    // installed again, the allowance with it; revoked with a config that names the token and
    // no venue, and no old config: the venue is found through the deployments file, the
    // allowance to its spender zeroed, and the owner told what was looked at
    let again = mandate("again.json", &|v| v["permissionId"] = json!("0x67777033"));
    chain.ok(&["permission", "add", "--agent", &again]);
    assert!(!allowance().is_zero());
    let bare = mandate("bare.json", &|v| {
        v["permissionId"] = json!("0x67777033");
        v["policy"].as_object_mut().unwrap().remove("venues");
    });
    let out = chain.ok(&["permission", "revoke", "--agent", &bare, "--id", "0x67777033"]);
    // the CLI prints the token checksummed, the fixture deployed it in lower case
    assert!(out.contains("under terms no config at hand holds") && out.to_lowercase().contains(&usd.to_lowercase()), "{out}");
    assert!(allowance().is_zero(), "{}", allowance());
}

/// What the phone reads of a Gateway config (`owner_core::review::gateway_terms`)
/// and what `GatewayIntentDecoder` takes are held together. 300 configs from
/// a seed, mostly within the rules and near them (no lifetime or more than an
/// hour, no route or seventeen, a route twice, no minter or token on the
/// destination, a token the wallet does not take), each read by the phone
/// and put to the decoder's `checkConfig` on a local chain:
///
/// - every config the decoder takes, the phone reads, as the same routes;
/// - the phone reads none the decoder refuses, but for a token the wallet
///   does not take, which a phone cannot see and the CLI asks the chain
///   about before a mandate is made (`gateway_transfers_under_a_mandate`);
/// - under each config both take, an intent along its first route at the fee
///   cap the phone shows is judged and charged its value and that fee, and
///   one unit more of fee is refused.
#[test]
fn the_phone_reads_a_gateway_config_as_the_decoder_does() {
    use owner_core::kernel::{gateway_config, GatewayRoute};
    use owner_core::review::gateway_terms;
    let chain = chain_or_skip!("gateway-config");
    let fixture: Value = serde_json::from_str(
        &std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/trading-code.json")).unwrap(),
    )
    .unwrap();
    let deploy = |name: &str, args: Vec<u8>| {
        let mut code = hex::decode(fixture[name].as_str().unwrap().trim_start_matches("0x")).unwrap();
        code.extend(args);
        chain.send_from(FACILITATOR, None, code)["contractAddress"].as_str().unwrap().to_string()
    };
    let separator: B256 = "0x23a37920eca61226c76d13c4462857a362147e4b18da665dba894fa297ae4f34".parse().unwrap();
    let wallet = deploy("gatewayWalletStandInInitCode", (26u32, separator).abi_encode());
    // two tokens the wallet takes, a third it does not
    let tokens: Vec<Address> = (1u8..=3).map(Address::repeat_byte).collect();
    for token in &tokens[..2] {
        chain.send_from(FACILITATOR, Some(&wallet), gateway_abi::supportCall { token: *token }.abi_encode());
    }
    let decoder = deploy("gatewayIntentDecoderInitCode", wallet.parse::<Address>().unwrap().abi_encode());
    let ask = |signature: &str, args: Vec<u8>| -> Option<Vec<u8>> {
        let mut data = alloy::primitives::keccak256(signature)[..4].to_vec();
        data.extend(args);
        let body = json!({"jsonrpc": "2.0", "id": 1, "method": "eth_call", "params": [{"to": decoder, "data": Bytes::from(data).to_string()}, "latest"]});
        let v: Value = serde_json::from_str(&http_post(&chain.url, &body.to_string())).unwrap();
        v.get("result").and_then(|r| r.as_str()).map(|r| hex::decode(r.trim_start_matches("0x")).unwrap())
    };
    let account: Address = "0x00000000000000000000000000000000000acc01".parse().unwrap();
    let (minter, there, listed) = (Address::repeat_byte(0x22), Address::repeat_byte(0x71), Address::repeat_byte(0x57));
    let word = |a: Address| B256::left_padding_from(a.as_slice());

    let mut rng = Seeded(0x6761_7465_7761_7931);
    let (mut both, mut neither, mut phone_only) = (0, 0, 0);
    for _ in 0..300 {
        let max_life = rng.pick(&[0u32, 1, 900, 3600, 3600, 3600, 3601, 7200]);
        let count = match rng.below(20) {
            0 => 0,
            1 => 17,
            _ => 1 + rng.below(3) as usize,
        };
        let mut routes: Vec<GatewayRoute> = Vec::new();
        for _ in 0..count {
            let r = if !routes.is_empty() && rng.one_in(10) {
                // a route listed again, its fee cap another
                GatewayRoute { max_fee: U256::from(rng.below(3_000_000)), ..routes[routes.len() - 1].clone() }
            } else {
                GatewayRoute {
                    source_token: if rng.one_in(15) { tokens[2] } else { tokens[rng.below(2) as usize] },
                    destination_domain: rng.pick(&[0u32, 6, 6, 26]),
                    destination_contract: if rng.one_in(25) { Address::ZERO } else { minter },
                    destination_token: if rng.one_in(25) { Address::ZERO } else { there },
                    recipient: if rng.one_in(3) { listed } else { Address::ZERO },
                    max_fee: U256::from(rng.below(3_000_000)),
                }
            };
            routes.push(r);
        }
        let config = gateway_config(max_life, rng.one_in(2), &routes);
        let phone = gateway_terms(&config);
        let decoder_takes = ask("checkConfig(bytes)", (config.clone(),).abi_encode_params()).is_some();
        match (&phone, decoder_takes) {
            (Ok(read), true) => {
                both += 1;
                assert_eq!(read.routes, routes, "the phone reads the routes the decoder takes");
                // an intent along the first route at the fee cap shown: judged, and charged value and fee
                let r = &read.routes[0];
                let intent = |fee: U256| gateway_abi::Intent {
                    maxBlockHeight: U256::from(90_000_000u64),
                    maxFee: fee,
                    version: 1,
                    sourceDomain: 26,
                    destinationDomain: r.destination_domain,
                    sourceContract: word(wallet.parse().unwrap()),
                    destinationContract: word(r.destination_contract),
                    sourceToken: word(r.source_token),
                    destinationToken: word(r.destination_token),
                    sourceDepositor: word(account),
                    destinationRecipient: word(if r.recipient.is_zero() { account } else { r.recipient }),
                    sourceSigner: word(account),
                    destinationCaller: B256::ZERO,
                    value: U256::from(1u8),
                    salt: B256::repeat_byte(5),
                    vouchUntil: alloy::primitives::aliases::U48::from(1_900_000_000u64),
                };
                let judged = ask("judge(address,bytes,bytes)", (account, config.clone(), Bytes::from(intent(r.max_fee).abi_encode())).abi_encode_params())
                    .unwrap_or_else(|| panic!("the decoder refuses an intent at the fee cap the phone shows: {read:?}"));
                assert_eq!(U256::from_be_slice(&judged[32..64]), r.max_fee + U256::from(1u8), "charged the value and the fee cap");
                assert!(
                    ask("judge(address,bytes,bytes)", (account, config.clone(), Bytes::from(intent(r.max_fee + U256::from(1u8)).abi_encode())).abi_encode_params()).is_none(),
                    "a unit of fee above the cap the phone shows is refused"
                );
            }
            (Err(why), true) => panic!("the decoder takes a config the phone does not read ({why}): {routes:?}"),
            (Ok(_), false) => {
                phone_only += 1;
                assert!(routes.iter().any(|r| r.source_token == tokens[2]), "the phone reads a config the decoder refuses for another reason than the wallet's tokens: {routes:?}");
            }
            (Err(_), false) => neither += 1,
        }
    }
    eprintln!("both {both}, the phone only (a token the wallet does not take) {phone_only}, neither {neither}");
    assert!(both > 60 && phone_only > 5 && neither > 30, "the seed reaches each case: {both} {phone_only} {neither}");
}
