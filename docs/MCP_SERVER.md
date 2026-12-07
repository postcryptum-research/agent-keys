# The MCP server

*Designed 2026-12-01 (UTC), with the review's answers folded in below; built 2026-12-07 (UTC): the
`mcp` command, its five tools and its test. Not done yet: the bundles, the registry entry, an npm package
and the signing certificate ([Not done yet](#not-done-yet)).*

An AI agent's framework finds tools as MCP servers more than as command lines. This page says how
`agent-signer` serves the agent's own tools over MCP: which tools, what it never offers, how a client
confirms a payment, and how the server is to be distributed and listed. `[V]` marks a claim checked at
the source given; `[I]` an inference.

## What it is

```
agent-signer mcp --agent <config> --env-file <env> [--max-wei <wei>] [--max-payment <token>:<amount>]...
```

The same binary, a subcommand, speaking MCP over standard input and output. The config and the env file
are fixed when the client starts the server: a wrong path stops it there, and no tool takes a path, so
the model cannot point the server at another config (an owner's, a test chain's). The config is read
again at each tool call, so a mandate the owner changed is seen without a restart.

Two ceilings, each optional, each in one unit, that no tool argument can raise: the user's own numbers,
below the mandate's.

- `--max-wei <wei>`: the most one `send_call` carries as its value, in wei. A call above it is refused
  before it is signed.
- `--max-payment <token>:<amount>`: the most one `pay_x402` pays in that token, in the token's smallest
  units (`1000000` is 1 USDC). One per token, repeatable. When any is given, a payment in a token none
  names is refused. The price is checked before anything is registered.

The design had one `--max-amount` for both, and the review found that it mixed units: a token's base
units against wei. A payment's ceiling is also per token, since tokens differ in decimals: 1,000,000 base
units are 1 USDC and 0.01 of a token with 8 decimals.

The protocol is written by hand, not taken from an SDK (`src/mcp.rs`). The binary holds the agent's
signing path, so every dependency added to it is review surface for good; with five tools and no prompts
or resources the surface is small. A test drives the exact wire messages instead (see [Tests](#tests)):

- one JSON-RPC 2.0 message per line each way; standard output carries nothing else, and progress goes
  to standard error as in every command;
- `initialize` answers with the client's protocol version where the server speaks it (2025-11-25,
  2025-06-18, 2025-03-26, 2024-11-05), and with its newest otherwise, so that the client decides;
- before `initialize`, `ping` is answered and any other request gets the error `-32002`;
- a notification (`notifications/initialized`, `notifications/cancelled`) gets no answer, and a batch
  (a JSON array) is refused with `-32600`, as is a message without `"jsonrpc": "2.0"`; a line that is not
  JSON gets `-32700`, an unknown method `-32601`, a tool that is not served `-32602`;
- what a served tool refuses, its arguments among them, is the tool's error (`isError: true`), so that
  the model reads why.

Requests are answered one at a time: a `ping` sent while an operation is on its way is answered after it.

It calls the code the CLI's commands call (`Session`), not the CLI as a child process, so a tool's result
is the command's output or its `--json` object, and a refusal is the command's error, word for word.

## The tools

| Tool | The command it runs | Annotations | What it returns |
|---|---|---|---|
| `account_status` | `account status` | `readOnlyHint` | the text the command prints: the chain, the account and whether it is deployed, whether the config's permission is installed, its balance and EntryPoint deposit, the gas wallet, the paymaster's budget left |
| `mandate_show` | `permission show` | `readOnlyHint` | the text the command prints: the mandate as installed on chain next to the config: the agent's key, targets, caps, budgets and what is spent, payees, venues, the guardian and what is paused |
| `send_call` | `op send` on the agent's path: `target`, `value` in wei (0 when left out), `data` (empty when left out), `sponsored` | `destructiveHint`, `requiresUserInteraction` | `op send --json`'s object: the account, the operation's hash, its nonce, the transaction, its block and gas; or the refusal |
| `pay_x402` | `x402 fetch`: `url` (http or https only), `max_amount` (required), `sponsored` | `destructiveHint`, `requiresUserInteraction` | an object: the account, the URL, the payment (token, payee, amount, `validBefore`, nonce), its registration (as `op send --json`), and under `fromServer` the server's status, settlement and body as it sent them; or why no offer could be paid. A status of 400 or more is the tool's error, as the command exits with 1 on it |
| `x402_reclaim` | `x402 reclaim`: `from_block`, `sponsored` | `readOnlyHint: false`, `destructiveHint: false`, `idempotentHint: true` | the expired registrations returned to the budget (token, payee, amount, nonce, transaction) and the blocks looked at (it sends an operation and spends gas from the budget, so it is not a read) |

A Safe transaction (`execTransaction` calldata) goes through `send_call` only with the nonce of its
Safe, which the tool does not take: it gets the command's refusal, and `op send --safe-nonce` stays the
command's. A second step adds the trading commands (`order sell`, `order swap`, `order call`) once the
first five have run with real agents.

**Never offered:** anything that changes the account's rights or opens the owner's key: `permission add`,
`rotate`, `revoke`, `guardian`, `pause`; everything under `owner` but `owner status`; `op send --root`;
`paymaster sponsor` and `stake`; `key create` and `key evict`. A tool that is not served cannot be talked
into running: `tools/call` with any other name is a protocol error. The owner's steps stay the owner's,
on the owner's device (house rule 5).

## Confirmation and limits

- `send_call` and `pay_x402` carry `_meta["anthropic/requiresUserInteraction"]: true`: Claude Code then asks
  the user on every call, even in its auto and bypass modes; in non-interactive mode with
  `--permission-prompt-tool`, an `allow` for such a tool becomes a deny. `[V]`
  [Claude Code, MCP](https://code.claude.com/docs/en/mcp), read 2026-12-01. A host built on the Agent SDK
  can still approve through its own callback, so the prompt is guaranteed in Claude Code, not in every host
  that reads the field `[I]`; other clients show their own approval for a destructive tool `[I]`.
- The prompt is the second line of defence; the mandate is the first. Whatever a user approves, the policy
  on chain refuses what the mandate does not allow, and the key cannot leave its chip.
- `pay_x402` requires `max_amount`: the model states the most it will pay, and a higher price is refused
  before anything is registered. The model chooses that number, so an injected model chooses a large one:
  the server's `--max-payment`, fixed at start, caps it whatever the model asks. `--max-wei` does the
  same for a call's value.
- `send_call` is the agent's path only. A tool takes only the arguments its schema names, so an owner
  operation cannot be expressed: an argument `root` is refused, as is any other the schema does not name
  (`agent`, `config` and every path among them). `pay_x402` takes an http or https URL only, never a file
  of the machine.
- Errors are returned as the command's, but never with the env file's contents: an HTTP client's error
  carries the request's URL, and an RPC or bundler URL can carry a key, while a tool's result goes to the
  model's provider. The server removes from every tool's text each URL of the env (the RPC's, the
  bundler's) and each part of its user, password, path and query of six characters or more; a test makes
  the RPC fail and checks that the returned error holds no part of the URL's secret.
- Results that come from outside (an x402 resource's body, its settlement, its status) are returned as
  data under `fromServer`; the server adds no instructions of its own to them.

## Being found by an agent

With tool search on (the default), Claude Code loads only tool names and server instructions at the
start, and searches them. It cuts server instructions and upfront tool descriptions at 4,096 characters,
and a description loaded through tool search at 16,384; both are configurable. `[V]`
[Claude Code, MCP](https://code.claude.com/docs/en/mcp), read 2026-12-01. So what the tools are for comes
first. The server's instructions (about 1,900 characters; a test holds them within 4,096) therefore open
with what no other listed server offers: an agent's key held in hardware (a TPM, the Secure Enclave, a
YubiKey or another secure element), its limits enforced on chain by the owner's mandate; then when to use
each tool.

## Distribution

| Where | What | Needs |
|---|---|---|
| crates.io | `cargo install agent-signer --features <backend>`, then `agent-signer mcp` | a release of the crate that carries the command (the owner publishes, `scripts/publish-crates.sh`); a Rust toolchain on the user's side |
| GitHub Releases | an MCP bundle (`.mcpb`) per platform: a static binary, signed with `mcpb sign`, with checksums | the first release tag; signing material |
| the MCP Registry | `io.github.postcryptum-research/agent-keys`: a `server.json` naming the crate (`registryType: "cargo"`) and the bundles | published by an owner of the organisation through GitHub Actions' OIDC (the interactive login cannot publish to an organisation namespace) |
| npm | `@agent-keys/mcp`, so that `npx @agent-keys/mcp` starts it | not in this step: the binary differs by backend and platform and links system libraries (the TPM backend), so the matrix is the upkeep. When a framework asks for `npx`: per-platform packages carrying the binaries, never a download at install |

`[V]` [the registry's package types](https://github.com/modelcontextprotocol/registry/blob/main/docs/modelcontextprotocol-io/package-types.mdx)
(Cargo and MCPB as the two routes for a Rust server); [mcpb](https://github.com/modelcontextprotocol/mcpb)
(binary bundles, `mcpb sign`). The registry lists without review; anyone can list a server under a similar
name, so the docs name the one official entry and the release tags.

One install line per client. With a binary built from this repository, today:
`claude mcp add agent-keys -- agent-signer mcp --agent <config> --env-file <env>`, with `--max-wei` and
`--max-payment` after them as the user chooses. Once released, the same for Codex (`codex mcp add`), and an
install link for VS Code (`vscode:mcp/by-name/io.github.postcryptum-research/agent-keys`) and for Cursor.

**Not a channel:** a container image. The server must reach the machine's chip, which a container does not.
Directories that refuse software moving crypto assets are not a channel either.

## Transport

stdio only, no listening port. A local HTTP server for MCP is the class with the security record (DNS
rebinding reaching a localhost server from a web page); stdio has no port to reach. The phone session's
listener stays where it is: in the owner's commands, which this server does not serve.

## Tests

`the_mcp_server_serves_the_agents_tools_and_no_other` in
`signer/crates/agent-signer/tests/anvil_cli.rs`: the binary started with `mcp` on a local chain (the anvil
harness), driven over its standard input and output with JSON-RPC, and every line it writes read as JSON:
- the wire itself: a request before `initialize` and a `ping` before it; a line that is not JSON, a batch,
  a message without the version; protocol version negotiation, a version the server speaks and one it
  does not; a notification left unanswered; an unknown method; the instructions' opening and length;
- `tools/list`: exactly the five tools, in order, the annotations as above, no owner tool, and
  `send_call`'s four fields; a tool added later fails this test until the list is updated on purpose; an
  owner's command called by name is a protocol error;
- each tool called; a refusal by the mandate returned as the tool's error; a call naming a path refused; a
  `root`-shaped argument to `send_call` refused; a `file:` URL refused; a value above `--max-wei` refused,
  and nothing signed for any of these; a price above `max_amount`, above `--max-payment`, and in a token
  `--max-payment` does not name refused, and nothing registered; a payment the server does not settle
  returned as the tool's error, then reclaimed, and a second reclaim finding nothing;
- an RPC that fails: the returned error holds no part of the URL's secret.

## Not done yet

- **The bundles**: an `.mcpb` per platform, built by a release workflow from a release tag.
- **The registry entry**: the `server.json` and its publication by an owner of the organisation.
- **npm**: not in this step (decided in review, below).
- **The signing certificate** for the bundles: the owner's decision (below).
- **The trading tools**: the second step, above.

## Decided in review

1. **A hand-written loop**, not the `rmcp` SDK, with the wire held by a test (above).
2. **The names stand** (clients prefix them with the server's name); **`x402_reclaim` is in the first step**,
   annotated as an operation that is not destructive and is idempotent.
3. **No npm package in this step**: crates.io and the bundles first.
4. **Signing the bundles is the owner's decision** (which certificate, kept where). The constraints: the
   signing key is not in the repository and not a secret a pull-request workflow can read; the docs say how
   a user verifies a bundle; an unsigned bundle is never attached to a release.
5. **One unit per ceiling**: `--max-amount` mixed a token's base units with wei, so the server takes
   `--max-wei` for a call's value and `--max-payment <token>:<amount>` per token for a payment (above).
