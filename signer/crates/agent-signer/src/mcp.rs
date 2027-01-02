//! The MCP server (docs/MCP_SERVER.md): the agent's own tools for an AI
//! agent's framework, over standard input and output, with no listening port.
//!
//! JSON-RPC 2.0 is written here by hand, not taken from an SDK: the binary
//! holds the agent's signing path, so every dependency is review surface for
//! good, and five tools need little. The local-chain tests hold the wire
//! (`tests/anvil_cli.rs`). Each tool calls what the CLI's command calls, so
//! its result is the command's and a refusal is the command's error.
//!
//! Standard output carries the protocol and nothing else; progress goes to
//! standard error, as in every command.

use std::io::{BufRead, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::time::Duration;

use alloy::primitives::{Address, Bytes, U256};
use alloy::transports::http::reqwest;
use anyhow::{bail, Context, Result};
use serde_json::{json, Map, Value};

use crate::agent::AgentConfig;
use crate::chain::{Env, Session};

/// The protocol versions this server speaks, the newest first.
const VERSIONS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;
/// A request other than `ping` before `initialize` (a server error code).
const NOT_INITIALIZED: i64 = -32002;

/// What the client loads before any tool. Claude Code keeps the first 4,096
/// characters of it, so what no other server offers comes first; a test
/// holds the length.
const INSTRUCTIONS: &str = "\
Signs for an AI agent with a key held in hardware (a TPM, the Secure Enclave, a YubiKey or another \
secure element), which cannot be copied off the machine, under limits enforced on chain by the \
owner's mandate. The agent's ERC-4337 smart account checks every signature on chain, and the \
mandate, installed with the owner's key, allows only its targets, its caps per operation, its \
budgets, its payees and its venues. What the mandate does not allow is refused whatever this server \
is asked, and the refusal is returned as the tool's error. The owner's steps (installing or changing \
the mandate, moving the account's root key) are not served here.

When to use each tool:
- account_status: the account, whether it is deployed, its balance, whether its permission is \
installed, the gas wallet and the paymaster's budget left. Reads only.
- mandate_show: the mandate as the chain enforces it, next to the config: the agent's key, the \
targets, the caps, the budgets and what is spent, the payees, the venues, what is paused. Reads \
only. Look here before a call or a payment to see what is allowed.
- send_call: one call from the account (a target, a value in wei, calldata), signed with the \
agent's key under the mandate. Returns the operation's hash and its transaction.
- pay_x402: request an https URL (GET, or another method with a JSON body) and, when it \
answers 402 Payment Required, pay it with x402 from the account: the cheapest option the account \
can pay, or the one named, at most max_amount in the smallest units of the token the server asks \
for. Returns the payment, its registration under the mandate and, under fromServer, what the \
server sent.
- x402_reclaim: return to the budget the x402 payments that were registered and expired unsettled. \
It sends an operation.

send_call and pay_x402 move value: the user confirms each call, and may have capped them further \
when starting this server. The config and the env file are fixed when the server starts: no tool \
takes a path.";

/// The most of a body `pay_x402` reads and returns: 64 KiB. The rest is
/// left unread, and the result says the body was cut.
const BODY_CAP: usize = 65_536;

/// How far `pay_x402` reaches, fixed when the server starts. The model names
/// the URL, maybe from a body it read before, so it is held tighter than the
/// CLI's `x402 fetch`, whose URL the person names.
pub struct Reach {
    /// `--fetch-timeout`: the most each request may take, its body included.
    pub timeout: Duration,
    /// `--allow-private-urls`: addresses that are not public are reached too.
    pub private: bool,
}

/// The ceilings' variables, read where the flag is not given: an MCP bundle
/// passes an optional setting only through the environment, and one its user
/// left empty arrives as "" (docs/MCP_SERVER.md, "What it is").
pub const MAX_WEI_VAR: &str = "AGENT_SIGNER_MCP_MAX_WEI";
/// `<token>:<amount>` entries, comma-separated.
pub const MAX_PAYMENT_VAR: &str = "AGENT_SIGNER_MCP_MAX_PAYMENT";

/// The user's ceilings, fixed when the server starts: no tool argument raises them.
pub struct Limits {
    /// `--max-wei`: the most one `send_call` carries as its value.
    max_wei: Option<U256>,
    /// `--max-payment`: the most one `pay_x402` pays, per token, in its smallest units.
    max_payment: Vec<(Address, U256)>,
    /// Where each was set, the flag or its variable, as a refusal names it.
    wei_from: &'static str,
    payment_from: &'static str,
}

impl Limits {
    /// The flags, and for a flag not given, its variable: a flag wins over
    /// its variable, and an empty variable is unset.
    pub fn parse(max_wei: Option<String>, max_payments: Vec<String>) -> Result<Self> {
        let (wei_from, max_wei) = match max_wei {
            Some(w) => ("--max-wei", Some(w)),
            None => (MAX_WEI_VAR, var(MAX_WEI_VAR)?),
        };
        let (payment_from, max_payments) = if max_payments.is_empty() {
            (MAX_PAYMENT_VAR, var(MAX_PAYMENT_VAR)?.map(|v| v.split(',').map(str::to_string).collect()).unwrap_or_default())
        } else {
            ("--max-payment", max_payments)
        };
        let max_wei = max_wei.map(|w| whole(&w)).transpose().with_context(|| format!("{wei_from}: a whole number of wei"))?;
        let mut max_payment = Vec::new();
        for entry in &max_payments {
            let form = || format!("{payment_from} {entry:?}: <token address>:<amount in the token's smallest units>");
            let (token, amount) = entry.split_once(':').with_context(form)?;
            let token: Address = token.trim().parse().with_context(form)?;
            let amount = whole(amount).with_context(form)?;
            if max_payment.iter().any(|(t, _)| *t == token) {
                bail!("{payment_from} names {token} twice");
            }
            max_payment.push((token, amount));
        }
        Ok(Self { max_wei, max_payment, wei_from, payment_from })
    }

    /// The server's ceiling on one payment, asked of each option before
    /// anything is registered: an option it refuses is passed over.
    fn payment(&self, token: Address, value: U256) -> Result<()> {
        if self.max_payment.is_empty() {
            return Ok(());
        }
        let from = self.payment_from;
        match self.max_payment.iter().find(|(t, _)| *t == token) {
            None => bail!("the server asks to be paid in {token}, a token this server's {from} does not name"),
            Some((_, max)) if value > *max => {
                bail!("the server asks {value} base units of {token}, more than this server's {from} {max}")
            }
            Some(_) => Ok(()),
        }
    }
}

/// A ceiling's variable: unset when absent or empty.
fn var(name: &'static str) -> Result<Option<String>> {
    match std::env::var(name) {
        Ok(v) if v.is_empty() => Ok(None),
        Ok(v) => Ok(Some(v)),
        Err(std::env::VarError::NotPresent) => Ok(None),
        Err(e) => Err(e).context(name),
    }
}

/// A ceiling's number. A blank one is refused: U256's parser reads "" as 0.
fn whole(s: &str) -> Result<U256> {
    let s = s.trim();
    if s.is_empty() {
        bail!("an empty value");
    }
    Ok(s.parse()?)
}

/// The five tools: names, schemas and annotations. No owner tool is here,
/// so none can be called; a test holds the list.
fn tools() -> Value {
    let none = json!({"type": "object", "properties": {}, "additionalProperties": false});
    let reads = json!({"readOnlyHint": true, "destructiveHint": false, "idempotentHint": true, "openWorldHint": true});
    let moves = json!({"readOnlyHint": false, "destructiveHint": true, "idempotentHint": false, "openWorldHint": true});
    // Claude Code asks the user on every call of such a tool, in its auto and bypass modes too
    let confirm = json!({"anthropic/requiresUserInteraction": true});
    json!([
        {
            "name": "account_status",
            "title": "The agent account's status",
            "description": "The agent account's status, as `agent-signer account status` prints it: the chain, the account and \
                whether it is deployed, its balance and EntryPoint deposit, whether the config's permission is installed, \
                the gas wallet, and the paymaster's gas budget left for the account. Reads only.",
            "inputSchema": none,
            "annotations": reads,
        },
        {
            "name": "mandate_show",
            "title": "The owner's mandate on chain",
            "description": "The owner's mandate as the chain enforces it for this agent, field by field next to the config, as \
                `agent-signer permission show` prints it: the agent's key, the targets allowed, the value cap per operation, \
                the budget and what is spent, each token's limits and spending, the payees, the venues, the guardian and \
                what is paused. A line marked DIFF is where the chain and the config differ: the chain is what holds. Reads only.",
            "inputSchema": none,
            "annotations": reads,
        },
        {
            "name": "send_call",
            "title": "Send one call from the agent account",
            "description": "Send one call from the agent's account: `target`, `value` in wei, `data` the calldata. It is signed \
                with the agent's key, held in hardware, under the owner's mandate, and goes on chain as an ERC-4337 operation. \
                A call the mandate does not allow is refused, before signing or on chain, and the refusal is returned as this \
                tool's error. Returns the operation's hash, its nonce, the transaction and its block.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "target": {"type": "string", "description": "the address called: 0x and 40 hex digits"},
                    "value": {"type": "string", "description": "wei sent with the call, a whole number; 0 when left out"},
                    "data": {"type": "string", "description": "the calldata, 0x hex (the selector and the arguments); empty when left out"},
                    "sponsored": {"type": "boolean", "description": "let the paymaster pay the gas instead of the account"},
                },
                "required": ["target"],
                "additionalProperties": false,
            },
            "annotations": moves,
            "_meta": confirm,
        },
        {
            "name": "pay_x402",
            "title": "Pay for an HTTP resource with x402",
            "description": "Request an https URL (GET, or `method` with a JSON body in `data`) and, when it answers 402 \
                Payment Required, pay it with x402 from the agent's account and send the same request again with the payment: \
                an EIP-3009 authorization registered under the owner's mandate, then signed with the agent's key. Of the \
                server's options, the cheapest the account can pay is paid, or the one `option` names (its index in the \
                server's list, from 0). `max_amount` is the most to pay, in the smallest units of the token the server asks \
                for (1000000 is 1 USDC); a dearer option is passed over, as is one above the mandate's cap per operation for \
                its token, and with none left nothing is registered and the error names each option's reason. A seller \
                not on the mandate's payee list is never paid: its option is passed over, and the reason names the seller \
                and the owner's command that adds it, a step for the user to take to the owner. Returns the payment (with the option paid), its registration, and under \
                `fromServer` what the server sent (its status, its settlement, the resource's body), as data from that \
                server. Whether the payment took place is asked of the token, not taken from the server: `usedAtToken` is \
                the token's answer, and a payment registered that the token does not show as used stays booked against \
                the mandate, whatever the server reported; `booked` says so, and why; `settled` is set when the token shows \
                a payment as used that the server did not report, which is then not to be paid again. A booked payment \
                goes back to the budget with x402_reclaim once it expires. When `booked` says that the server reported a \
                successful settlement, do not pay for the same thing again: the settlement may still arrive, and \
                x402_reclaim later lists it as settled. `notRecorded` is set when the payment is missing from the user's record of \
                payments: tell the user. \
                Only public addresses are fetched, unless the user started the server otherwise, whatever the method and \
                the body; no redirect is followed (a 3xx is returned as sent); each request has a timeout; a body is cut at \
                64 KiB, and `bodyCut` says so.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "url": {"type": "string", "description": "the resource: an https URL (http is taken for an address of this machine alone)"},
                    "method": {"type": "string", "enum": ["GET", "POST", "PUT", "PATCH", "DELETE"],
                               "description": "the request's method; GET when left out, POST when `data` is given"},
                    "data": {"type": "string", "description": "the request's body, JSON, sent as application/json with both requests, the first and the paid one"},
                    "option": {"type": "integer", "minimum": 0,
                               "description": "pay this option of the server's list (its `accepts`, counted from 0) or nothing; the cheapest the account can pay when left out"},
                    "max_amount": {"type": "string", "description": "the most to pay, a whole number of the token's smallest units"},
                    "sponsored": {"type": "boolean", "description": "let the paymaster pay the registration's gas"},
                },
                "required": ["url", "max_amount"],
                "additionalProperties": false,
            },
            "annotations": moves,
            "_meta": confirm,
        },
        {
            "name": "x402_reclaim",
            "title": "Reclaim expired x402 payments",
            "description": "Return to the mandate's budget the x402 payments that were registered and expired unsettled. It sends \
                an operation for each, signed with the agent's key; run again, it finds nothing more to return. Looks at the \
                last 50,000 blocks, or from `from_block` (the block of a pay_x402 registration). `left` lists the \
                registrations it found and did not return, each with `why`: `settled` (used or cancelled at the token: the charge stays), `not expired` (the \
                chain's time, `chainTime`, has not passed its `validBefore`), or that the token does not say. \
                `failedOperationsNotRead` and `searchCutShort` say where it could not look: a payment may still be booked there.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "from_block": {"type": "integer", "minimum": 0, "description": "look for registrations from this block"},
                    "sponsored": {"type": "boolean", "description": "let the paymaster pay the gas"},
                },
                "additionalProperties": false,
            },
            // it sends an operation and spends gas, so it is not a read
            "annotations": {"readOnlyHint": false, "destructiveHint": false, "idempotentHint": true, "openWorldHint": true},
        },
    ])
}

struct Server {
    /// The config file's bytes as read at the start, and the file, against
    /// whose folder its paths are read: a change to the file needs a restart.
    config: Vec<u8>,
    file: PathBuf,
    env: Env,
    limits: Limits,
    reach: Reach,
    /// `--x402-record`: the file each payment's line is appended to.
    record: Option<PathBuf>,
    /// What a tool's result must not carry: the env's URLs and their parts that can hold a key.
    secrets: Vec<String>,
    initialized: bool,
}

/// `agent-signer mcp`: one JSON-RPC message per line on standard input, one
/// answer per line on standard output, until the client closes the stream.
pub async fn serve(agent: PathBuf, env_file: Option<PathBuf>, limits: Limits, reach: Reach, record: Option<PathBuf>) -> Result<()> {
    let env = Env::load(env_file.as_deref(), None)?;
    // read once and kept; a wrong path or a bad config stops the server here,
    // where the user sees it, not at a tool call
    let config = std::fs::read(&agent).with_context(|| format!("reading {}", agent.display()))?;
    AgentConfig::parse(&config)?;
    let secrets = crate::chain::secrets_of([Some(env.rpc_url.as_str()), env.bundler_url.as_deref()]);
    // `--x402-record`: a file that cannot be appended to stops the server here, not at the first payment
    if let Some(path) = &record {
        crate::x402::open_record(path)?;
    }
    let mut server = Server { config, file: agent.clone(), env, limits, reach, record, secrets, initialized: false };
    eprintln!("agent-signer mcp: the agent of {}, on standard input and output", agent.display());
    let mut raw = Vec::new();
    loop {
        raw.clear();
        if std::io::stdin().lock().read_until(b'\n', &mut raw).context("reading standard input")? == 0 {
            return Ok(());
        }
        let line = String::from_utf8_lossy(&raw);
        if line.trim().is_empty() {
            continue;
        }
        if let Some(answer) = server.handle(&line).await {
            let mut out = std::io::stdout().lock();
            writeln!(out, "{answer}").and_then(|()| out.flush()).context("writing standard output")?;
        }
    }
}

fn failure(id: Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

impl Server {
    /// One message in, at most one answer out: a notification, or an answer
    /// to a request this server never sent, gets none.
    async fn handle(&mut self, line: &str) -> Option<Value> {
        let msg: Value = match serde_json::from_str(line) {
            Ok(msg) => msg,
            Err(e) => return Some(failure(Value::Null, PARSE_ERROR, &format!("not JSON: {e}"))),
        };
        let Value::Object(msg) = msg else {
            return Some(failure(Value::Null, INVALID_REQUEST, "a message is one JSON object; batches are not taken"));
        };
        let id = msg.get("id").cloned();
        if msg.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
            return Some(failure(id.unwrap_or(Value::Null), INVALID_REQUEST, "`jsonrpc` must be \"2.0\""));
        }
        let Some(method) = msg.get("method").and_then(Value::as_str) else {
            if msg.contains_key("result") || msg.contains_key("error") {
                return None;
            }
            return Some(failure(id.unwrap_or(Value::Null), INVALID_REQUEST, "a request without `method`"));
        };
        // `notifications/initialized`, `notifications/cancelled`: nothing to answer
        let id = id?;
        if !(id.is_string() || id.is_number()) {
            return Some(failure(Value::Null, INVALID_REQUEST, "`id` must be a string or a number"));
        }
        let params = msg.get("params").cloned().unwrap_or_else(|| json!({}));
        let answer = match method {
            "ping" => Ok(json!({})),
            "initialize" => self.initialize(&params),
            _ if !self.initialized => Err((NOT_INITIALIZED, "the server is not initialized: send `initialize` first".to_string())),
            "tools/list" => Ok(json!({"tools": tools()})),
            "tools/call" => self.call(&params).await,
            other => Err((METHOD_NOT_FOUND, format!("no method `{other}` on this server: it serves tools only"))),
        };
        Some(match answer {
            Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
            Err((code, message)) => failure(id, code, &message),
        })
    }

    fn initialize(&mut self, params: &Value) -> Result<Value, (i64, String)> {
        let asked = params
            .get("protocolVersion")
            .and_then(Value::as_str)
            .ok_or((INVALID_PARAMS, "`initialize` without `protocolVersion`".to_string()))?;
        // the client's version where this server speaks it; else the newest it speaks, and the client decides
        let version = VERSIONS.iter().find(|v| **v == asked).unwrap_or(&VERSIONS[0]);
        self.initialized = true;
        Ok(json!({
            "protocolVersion": version,
            "capabilities": {"tools": {"listChanged": false}},
            "serverInfo": {"name": "agent-keys", "title": "agent-keys: an AI agent's key in hardware", "version": env!("CARGO_PKG_VERSION")},
            "instructions": INSTRUCTIONS,
        }))
    }

    /// `tools/call`. A tool that is not served is a protocol error; whatever
    /// a served tool refuses, its arguments among them, is the tool's error,
    /// which the model reads.
    async fn call(&self, params: &Value) -> Result<Value, (i64, String)> {
        let name = params.get("name").and_then(Value::as_str).ok_or((INVALID_PARAMS, "`tools/call` without `name`".to_string()))?;
        let tools = tools();
        let Some(tool) = tools.as_array().into_iter().flatten().find(|t| t["name"] == name) else {
            return Err((INVALID_PARAMS, format!("no tool `{name}` on this server: it serves the agent's five tools (tools/list), no owner tool")));
        };
        let empty = Map::new();
        let args = match params.get("arguments") {
            None | Some(Value::Null) => &empty,
            Some(Value::Object(args)) => args,
            Some(_) => return Err((INVALID_PARAMS, "`arguments` must be an object".to_string())),
        };
        // A tool call is a run of its own (#834): what it read is held against the chain once more
        // before its text is given out, and a call that ends indeterminate before anything was
        // signed or sent is made once more, from a fresh block
        crate::decision::reset();
        let ended = match crate::decision::close(self.run(name, tool, args).await, false).await {
            Err(e) if crate::decision::runs_again(&e) => {
                crate::decision::reset();
                crate::decision::close(self.run(name, tool, args).await, false).await
            }
            ended => ended,
        };
        let (text, is_error) = match ended {
            Ok(done) => done,
            Err(e) if crate::decision::of(&e).is_some() => (crate::decision::words(&e), true),
            Err(e) => (format!("{e:#}"), true),
        };
        Ok(json!({"content": [{"type": "text", "text": self.redact(&text)}], "isError": is_error}))
    }

    /// The tool's text, and whether it is an error.
    async fn run(&self, name: &str, tool: &Value, args: &Map<String, Value>) -> Result<(String, bool)> {
        // only what the schema names: no path, since the config and the env file are fixed at the start,
        // and no `root` or other key, since every tool signs on the agent's path
        let empty = Map::new();
        let known = tool["inputSchema"]["properties"].as_object().unwrap_or(&empty);
        if let Some(key) = args.keys().find(|k| !known.contains_key(*k)) {
            let takes: Vec<&str> = known.keys().map(String::as_str).collect();
            bail!(
                "`{name}` takes no argument `{key}` (it takes {}). The config and the env file are fixed when the server \
                 starts, so no tool takes a path, and no tool signs with the owner's key; nothing was signed",
                if takes.is_empty() { "none".to_string() } else { takes.join(", ") }
            );
        }
        match name {
            "account_status" => Ok((self.session().await?.status().await?, false)),
            "mandate_show" => Ok((self.session().await?.permission_text(false).await?.0, false)),
            "send_call" => self.send_call(args).await,
            "pay_x402" => self.pay_x402(args).await,
            "x402_reclaim" => self.x402_reclaim(args).await,
            other => bail!("no tool `{other}`"),
        }
    }

    /// A session on the config as read at the start, not the file as it is now.
    async fn session(&self) -> Result<Session> {
        Session::open(&self.env, AgentConfig::parse(&self.config)?, &self.file).await
    }

    async fn send_call(&self, args: &Map<String, Value>) -> Result<(String, bool)> {
        let target: Address =
            text(args, "target")?.context("`target` is required")?.trim().parse().context("`target`: an address, 0x and 40 hex digits")?;
        let value = amount(args, "value")?.unwrap_or(U256::ZERO);
        let data = match text(args, "data")? {
            Some(d) => Bytes::from(hex::decode(d.trim().trim_start_matches("0x")).context("`data`: 0x hex")?),
            None => Bytes::new(),
        };
        let sponsored = flag(args, "sponsored")?;
        if let Some(max) = self.limits.max_wei {
            if value > max {
                bail!("the call carries {value} wei, more than this server's {} {max}; nothing was signed", self.limits.wei_from);
            }
        }
        let s = self.session().await?;
        // the agent's path only: `root` is false here and in no argument
        let inc = crate::op_send(&s, (target, value, data), false, sponsored, None, None).await?;
        Ok((crate::included_json(&s, &inc).to_string(), false))
    }

    async fn pay_x402(&self, args: &Map<String, Value>) -> Result<(String, bool)> {
        let url = text(args, "url")?.context("`url` is required")?.trim();
        // a resource on the web, never a file of this machine
        let scheme = url.split_once("://").map(|(s, _)| s.to_ascii_lowercase());
        if !matches!(scheme.as_deref(), Some("http" | "https")) {
            bail!("`url` must be an https URL; nothing was fetched");
        }
        let max = amount(args, "max_amount")?
            .context("`max_amount` is required: the most to pay, in the smallest units of the token the server asks for")?;
        let sponsored = flag(args, "sponsored")?;
        let option = match args.get("option") {
            None | Some(Value::Null) => None,
            Some(v) => Some(v.as_u64().and_then(|n| usize::try_from(n).ok()).context("`option`: an option's index, a whole number from 0")?),
        };
        // the address is the URL's, checked and pinned, whatever the method and the body; the request's own
        // rules come after it, https among them (#836)
        let http = self.client_for(url).await?;
        let request = crate::x402::Request::new(url, text(args, "method")?, text(args, "data")?.map(str::to_string))?;
        // an option above a limit is passed over with this reason; with none left, nothing is registered
        let within = |token: Address, value: U256| {
            if value > max {
                bail!("the server asks {value} base units of {token}, more than max_amount {max}");
            }
            self.limits.payment(token, value)
        };
        let s = self.session().await?;
        // this client follows no redirect: the paid request goes nowhere else either
        let paid = s.x402_fetch(&http, &http, Some(BODY_CAP), &request, option, within, sponsored, self.record.as_deref()).await?;
        let result = json!({
            "account": s.account.to_string(),
            "url": url,
            "payment": paid.authorization.as_ref().map(|a| json!({
                "option": paid.option,
                "token": a.token.to_string(),
                "to": a.to.to_string(),
                "amount": a.value.to_string(),
                "validBefore": a.valid_before.to_string(),
                "nonce": a.nonce.to_string(),
                // the idempotency key sent, where the server announced x402's `payment-identifier` (#667)
                "paymentId": paid.payment_id,
            })),
            // ours, about what the seller signed (x402's `offer-receipt`, #665): who signed the offer of
            // the option paid and the receipt, whether the offer is for this URL and the receipt of this
            // payment. This server's words only: what the artifacts themselves say is the seller's text,
            // and stays under `fromServer` and in the record. Neither says that a payment took place:
            // that is `usedAtToken`
            "signedOffer": paid.signed_offer.as_ref().map(|o| {
                json!({"check": o.signer.word(), "signer": o.signer.address().map(|a| a.to_string()), "forThisUrl": o.for_url_asked, "validUntil": o.valid_until})
            }),
            "receipt": paid.receipt.as_ref().map(|r| {
                json!({"check": r.signer.word(), "signer": r.signer.address().map(|a| a.to_string()), "ofThisPayment": r.of_this_payment()})
            }),
            "registration": paid.registered.as_ref().map(|inc| crate::included_json(&s, inc)),
            // ours, not the server's (#405, #417): what the token said of the authorization right after
            // the server's answer (true: used; false: not used; null: not asked or no answer), a payment
            // the token shows as used while the server reported none, and a payment registered that is
            // not known to be paid
            "usedAtToken": paid.at_token,
            "settled": paid.paid_unreported().map(|_| {
                "the token shows the authorization as used, though the server reported no successful settlement: the \
                 charge stays, there is nothing to reclaim, and it is not to be paid again"
            }),
            "booked": paid.booked().map(|(_, why)| {
                format!(
                    "{why}: the amount stays booked against the mandate. If the server does not settle, x402_reclaim \
                     returns it to the budget once the chain's time passes the payment's validBefore{}",
                    // a settlement reported and not shown may still arrive: paying again would pay twice
                    if paid.reported_settled() {
                        ". Do not pay for this a second time: the settlement may still arrive, and x402_reclaim lists it \
                         as settled once the token shows it"
                    } else {
                        ""
                    }
                )
            }),
            // this server's record (`--x402-record`) lacks this payment, and why (#781)
            "notRecorded": paid.not_recorded,
            // refused as a bad signature, which the account itself accepted (#435), the facilitator
            // short of gas, or an offer beside an answer that is not a 402, not paid (C5)
            "note": paid.note(),
            // what the server sent, as it sent it
            "fromServer": {"status": paid.status, "settlement": paid.settlement, "body": paid.body},
            // this server's own word: the body above stops at BODY_CAP bytes
            "bodyCut": paid.body_cut,
        });
        Ok((result.to_string(), paid.failed()))
    }

    /// The HTTP client for one URL the model named: a timeout on each request,
    /// no redirect (a 3xx is returned as sent), and, unless the server was
    /// started with `--allow-private-urls`, only public addresses. The host is
    /// resolved here, every address it gives is checked, and the client is
    /// pinned to them, so that a second answer of the name's DNS (rebinding)
    /// cannot send the connection elsewhere; no proxy is used, since a proxy
    /// would resolve the name itself.
    async fn client_for(&self, url: &str) -> Result<reqwest::Client> {
        let client = reqwest::Client::builder().timeout(self.reach.timeout).redirect(reqwest::redirect::Policy::none());
        if self.reach.private {
            return client.build().context("building the HTTP client");
        }
        let parsed = reqwest::Url::parse(url).context("`url`: not a URL; nothing was fetched")?;
        let host = parsed.host_str().context("`url` names no host; nothing was fetched")?;
        let port = parsed.port_or_known_default().context("`url` has no port; nothing was fetched")?;
        // an address written in the URL is the one connected to; a name is resolved here
        let literal = host.trim_start_matches('[').trim_end_matches(']').parse::<IpAddr>().ok();
        #[cfg(feature = "mcp-test-resolver")]
        let given = test_resolver_answer(host, port);
        #[cfg(not(feature = "mcp-test-resolver"))]
        let given: Option<Vec<SocketAddr>> = None;
        let addrs: Vec<SocketAddr> = match (literal, given) {
            (Some(ip), _) => vec![SocketAddr::new(ip, port)],
            // the test build's answer for one name: the check and the pin below run on it unchanged
            (None, Some(answer)) => answer,
            (None, None) => tokio::time::timeout(self.reach.timeout, tokio::net::lookup_host((host, port)))
                .await
                .with_context(|| format!("resolving {host}: no answer within the timeout; nothing was fetched"))?
                .with_context(|| format!("resolving {host}; nothing was fetched"))?
                .collect(),
        };
        if addrs.is_empty() {
            bail!("{host} resolves to no address; nothing was fetched");
        }
        for addr in &addrs {
            if let Some(kind) = not_public(addr.ip()) {
                bail!(
                    "refused: {host} is {}, which is not a public address ({kind}), and this server fetches public \
                     addresses only (the user can start it with --allow-private-urls); nothing was fetched",
                    addr.ip()
                );
            }
        }
        let client = client.no_proxy();
        let client = if literal.is_none() { client.resolve_to_addrs(host, &addrs) } else { client };
        client.build().context("building the HTTP client")
    }

    async fn x402_reclaim(&self, args: &Map<String, Value>) -> Result<(String, bool)> {
        let from_block = match args.get("from_block") {
            None | Some(Value::Null) => None,
            Some(v) => Some(v.as_u64().context("`from_block`: a block number")?),
        };
        let sponsored = flag(args, "sponsored")?;
        let s = self.session().await?;
        let crate::x402::Reclaim { done, kept, blocks: (from, to), chain_time, unread, cut_short } = s.x402_reclaim(from_block, sponsored).await?;
        let reclaimed: Vec<Value> = done
            .iter()
            .map(|(a, tx)| {
                json!({"token": a.token.to_string(), "to": a.to.to_string(), "amount": a.value.to_string(), "nonce": a.nonce.to_string(), "tx": tx.to_string()})
            })
            .collect();
        // each registration found and left, with its reason (#405)
        let left: Vec<Value> = kept
            .iter()
            .map(|(a, why)| {
                let why = match why {
                    crate::x402::Kept::Settled => "settled",
                    crate::x402::Kept::NotExpired => "not expired",
                    crate::x402::Kept::Silent => "the token does not say whether it was used",
                };
                json!({"token": a.token.to_string(), "to": a.to.to_string(), "amount": a.value.to_string(), "nonce": a.nonce.to_string(),
                       "validBefore": a.valid_before.to_string(), "why": why})
            })
            .collect();
        // as `x402 payments` names them: what one of these registered is booked, and is in neither list (#781)
        let unread: Vec<String> = unread.iter().map(|tx| tx.to_string()).collect();
        let found = json!({"reclaimed": reclaimed, "left": left, "failedOperationsNotRead": unread, "searchCutShort": cut_short,
            "chainTime": chain_time, "fromBlock": from, "toBlock": to});
        Ok((found.to_string(), false))
    }

    /// An HTTP client's error can carry the request's URL, and an RPC or
    /// bundler URL can carry a key, while a tool's result goes to the
    /// model's provider.
    fn redact(&self, text: &str) -> String {
        crate::chain::redact(&self.secrets, text)
    }
}

/// Why `ip` is not a public address, or `None` when it is. An allowlist:
/// only globally routable unicast passes, written out from IANA's IPv4 and
/// IPv6 special-purpose address registries since `is_global` is unstable,
/// and an address outside them that is not shown global is refused (#372).
/// An IPv4 address carried in IPv6 is judged as itself: mapped, compatible,
/// NAT64 `64:ff9b::/96` (a gateway connects to its last 32 bits) and 6to4
/// `2002::/16` (bits 16 to 48).
fn not_public(ip: IpAddr) -> Option<&'static str> {
    let v6 = match ip {
        IpAddr::V4(v4) => return not_public_v4(v4),
        IpAddr::V6(v6) => v6,
    };
    let o = v6.octets();
    let carried = |a, b, c, d| not_public_v4(Ipv4Addr::new(a, b, c, d));
    match v6.segments() {
        // ::/128, Unspecified Address
        [0, 0, 0, 0, 0, 0, 0, 0] => Some("unspecified"),
        // ::1/128, Loopback Address
        [0, 0, 0, 0, 0, 0, 0, 1] => Some("loopback"),
        // ::ffff:0:0/96, IPv4-mapped Address, and ::/96, the deprecated IPv4-compatible form
        [0, 0, 0, 0, 0, 0 | 0xffff, _, _] => carried(o[12], o[13], o[14], o[15]),
        // 64:ff9b::/96, IPv4-IPv6 Translat. (the well-known NAT64 prefix)
        [0x64, 0xff9b, 0, 0, 0, 0, _, _] => carried(o[12], o[13], o[14], o[15]),
        // 2002::/16, 6to4
        [0x2002, ..] => carried(o[2], o[3], o[4], o[5]),
        // 2001:db8::/32 and 3fff::/20, Documentation
        [0x2001, 0x0db8, ..] | [0x3fff, 0..=0x0fff, ..] => Some("documentation"),
        // 2001::/23, IETF Protocol Assignments (Teredo, benchmarking, ORCHID and the rest)
        [0x2001, 0..=0x01ff, ..] => Some("not globally routable"),
        // 2000::/3, Global Unicast: the only IPv6 space that can be global
        [0x2000..=0x3fff, ..] => None,
        // fc00::/7, Unique-Local
        [0xfc00..=0xfdff, ..] => Some("private"),
        // fe80::/10, Link-Local Unicast
        [0xfe80..=0xfebf, ..] => Some("link-local"),
        // fec0::/10, the deprecated site-local range
        [0xfec0..=0xfeff, ..] => Some("site-local"),
        // ff00::/8, Multicast
        [0xff00..=0xffff, ..] => Some("multicast"),
        // the rest: Local-Use IPv4/IPv6 Translation 64:ff9b:1::/48, Discard-Only 100::/64, unassigned space
        _ => Some("not globally routable"),
    }
}

/// Why an IPv4 address is not public: each block of IANA's IPv4
/// special-purpose address registry that is not globally reachable, and
/// multicast and the reserved 240.0.0.0/4.
fn not_public_v4(v4: Ipv4Addr) -> Option<&'static str> {
    match v4.octets() {
        // 0.0.0.0/8, "This network"
        [0, ..] => Some("unspecified"),
        // 10.0.0.0/8, 172.16.0.0/12 and 192.168.0.0/16, Private-Use
        [10, ..] | [172, 16..=31, ..] | [192, 168, ..] => Some("private"),
        // 100.64.0.0/10, Shared Address Space (the carrier-grade NAT's)
        [100, 64..=127, ..] => Some("private"),
        // 127.0.0.0/8, Loopback
        [127, ..] => Some("loopback"),
        // 169.254.0.0/16, Link Local
        [169, 254, ..] => Some("link-local"),
        // 192.0.0.0/24, IETF Protocol Assignments
        [192, 0, 0, _] => Some("not globally routable"),
        // 192.0.2.0/24, 198.51.100.0/24 and 203.0.113.0/24, Documentation (TEST-NET-1, -2 and -3)
        [192, 0, 2, _] | [198, 51, 100, _] | [203, 0, 113, _] => Some("documentation"),
        // 192.88.99.0/24, Deprecated (6to4 Relay Anycast)
        [192, 88, 99, _] => Some("not globally routable"),
        // 198.18.0.0/15, Benchmarking
        [198, 18..=19, ..] => Some("benchmarking"),
        // 224.0.0.0/4, multicast
        [224..=239, ..] => Some("multicast"),
        // 255.255.255.255/32, Limited Broadcast
        [255, 255, 255, 255] => Some("broadcast"),
        // 240.0.0.0/4, Reserved
        [240..=255, ..] => Some("reserved"),
        _ => None,
    }
}

fn text<'a>(args: &'a Map<String, Value>, key: &str) -> Result<Option<&'a str>> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s)),
        Some(_) => bail!("`{key}` must be a string"),
    }
}

/// A whole number, as a string (any size) or a JSON number that fits 64 bits.
fn amount(args: &Map<String, Value>, key: &str) -> Result<Option<U256>> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.trim().parse().with_context(|| format!("`{key}`: a whole number, not {s:?}"))?)),
        Some(Value::Number(n)) => Ok(Some(U256::from(n.as_u64().with_context(|| format!("`{key}`: a whole number, not {n}"))?))),
        Some(_) => bail!("`{key}` must be a whole number, as a string"),
    }
}

fn flag(args: &Map<String, Value>, key: &str) -> Result<bool> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(false),
        Some(Value::Bool(b)) => Ok(*b),
        Some(_) => bail!("`{key}` must be true or false"),
    }
}

/// #391, the test build only (`mcp-test-resolver`, in no regular or
/// distribution build, and not in the published crate): the resolver's
/// answer for the one name `AGENT_SIGNER_TEST_ONLY_RESOLVE=<name>=<address>`
/// gives, so that a test can hold the pin, which applies to a name only. It
/// replaces the answer and nothing else: the address check and the pin run
/// on it as on any resolver's answer. `regular_build` holds the variable's
/// name absent from a regular binary.
#[cfg(feature = "mcp-test-resolver")]
fn test_resolver_answer(host: &str, port: u16) -> Option<Vec<SocketAddr>> {
    let given = std::env::var("AGENT_SIGNER_TEST_ONLY_RESOLVE").ok()?;
    let (name, address) = given.split_once('=')?;
    if name != host {
        return None;
    }
    Some(vec![SocketAddr::new(address.parse::<IpAddr>().ok()?, port)])
}
