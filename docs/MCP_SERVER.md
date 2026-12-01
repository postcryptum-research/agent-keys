# The MCP server: design

*Proposed 2026-12-01 (UTC); the review's answers are folded in below. Not implemented yet.*

An AI agent's framework finds tools as MCP servers more than as command lines. This page proposes how
`agent-signer` serves the agent's own tools over MCP: which tools, what it never offers, how a client
confirms a payment, and how the server is distributed and listed. `[V]` marks a claim checked at the
source given; `[I]` an inference.

## What it is

`agent-signer mcp --agent <config> --env-file <env> [--max-amount <base units>]`: the same binary, a new
subcommand, speaking MCP over stdio. The config and the env file are fixed when the client starts the
server; no tool takes a path, so the model cannot point the server at another config (an owner's, a test
chain's). `--max-amount`, when given, is a ceiling per payment and per call's value that no tool argument
can raise: the user's own number, below the mandate's.

The protocol is written by hand, not taken from an SDK: `initialize`, `notifications/initialized`, `ping`,
`tools/list`, `tools/call`, and a JSON-RPC error for anything else. The binary holds the agent's signing
path, so every dependency added to it is review surface for good; with five tools and no prompts or
resources the surface is small. Conformance is held by a test that drives the exact wire messages
instead (see Tests).

It calls the code the CLI's commands call (`Session`), not the CLI as a child process, so a tool's result is
the command's `--json` object and a refusal is the command's error, word for word.

## The tools

| Tool | The command it runs | Annotations | What it returns |
|---|---|---|---|
| `account_status` | `account status` | `readOnlyHint` | the account, its deployment, the permission's state, the paymaster's budget left |
| `mandate_show` | `permission show` | `readOnlyHint` | the mandate as installed on chain: targets, caps, budgets and what is spent, payees, venues, paused modules |
| `send_call` | `op send` (one call: target, value, calldata) | `destructiveHint`, `requiresUserInteraction` | the operation's hash and its transaction, or the refusal |
| `pay_x402` | `x402 fetch` with `--max-amount` (required) | `destructiveHint`, `requiresUserInteraction` | the resource, the amount, the registration and the settlement, or why no offer could be paid |
| `x402_reclaim` | `x402 reclaim` | `readOnlyHint: false`, `destructiveHint: false`, `idempotentHint: true` | the expired registrations returned to the budget (it sends an operation and spends gas from the budget, so it is not a read) |

A second step adds the trading commands (`order sell`, `order swap`, `order call`) once the first five have
run with real agents.

**Never offered:** anything that changes the account's rights or opens the owner's key: `permission add`,
`rotate`, `revoke`, `guardian`, `pause`; everything under `owner` but `owner status`; `op send --root`;
`paymaster sponsor` and `stake`; `key create` and `key evict`. A tool that is not served cannot be talked
into running. The owner's steps stay the owner's, on the owner's device (house rule 5).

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
  the server's `--max-amount`, fixed at start, caps it whatever the model asks.
- `send_call` is the agent's path only. Its schema has no field for `--root` or for another key, so an owner
  operation cannot be expressed; a test sends a `root`-shaped argument and checks it is refused.
- Errors are returned as the command's, but never with the env file's contents: an HTTP client's error can
  carry the request URL, and an RPC or bundler URL can carry a key, while a tool result goes to the model's
  provider. The server redacts URLs in errors; a test makes the RPC fail and checks the returned error
  holds no part of the URL's secret.
- Results that come from outside (an x402 resource's body, a server's error) are returned as data and marked
  as coming from that server; the server adds no instructions of its own to them.

## Being found by an agent

With tool search on (the default), Claude Code loads only tool names and server instructions at the
start, and searches them. It cuts server instructions and upfront tool descriptions at 4,096 characters,
and a description loaded through tool search at 16,384; both are configurable. `[V]`
[Claude Code, MCP](https://code.claude.com/docs/en/mcp), read 2026-12-01. So what the tools are for comes
first. The server's instructions therefore open with what
no other listed server offers: an agent's key held in hardware (TPM, Secure Enclave, a phone's secure
hardware), its limits enforced on chain by the owner's mandate; then when to use each tool.

## Distribution

| Where | What | Needs |
|---|---|---|
| crates.io | `cargo install agent-signer --features <backend>`, then `agent-signer mcp` | a Rust toolchain on the user's side |
| GitHub Releases | an MCP bundle (`.mcpb`) per platform: a static binary, signed with `mcpb sign`, with checksums | the first release tag; signing material |
| the MCP Registry | `io.github.postcryptum-research/agent-keys`: a `server.json` naming the crate (`registryType: "cargo"`) and the bundles | published by an owner of the organisation through GitHub Actions' OIDC (the interactive login cannot publish to an organisation namespace) |
| npm | `@agent-keys/mcp`, so that `npx @agent-keys/mcp` starts it | not in this step: the binary differs by backend and platform and links system libraries (the TPM backend), so the matrix is the upkeep. When a framework asks for `npx`: per-platform packages carrying the binaries, never a download at install |

`[V]` [the registry's package types](https://github.com/modelcontextprotocol/registry/blob/main/docs/modelcontextprotocol-io/package-types.mdx)
(Cargo and MCPB as the two routes for a Rust server); [mcpb](https://github.com/modelcontextprotocol/mcpb)
(binary bundles, `mcpb sign`). The registry lists without review; anyone can list a server under a similar
name, so the docs name the one official entry and the release tags.

One install line per client, in the docs, once released:
`claude mcp add agent-keys -- agent-signer mcp --agent <config> --env-file <env>`; the same for Codex
(`codex mcp add`), and an install link for VS Code (`vscode:mcp/by-name/io.github.postcryptum-research/agent-keys`)
and for Cursor.

**Not a channel:** a container image. The server must reach the machine's chip, which a container does not.
Directories that refuse software moving crypto assets are not a channel either.

## Transport

stdio only, no listening port. A local HTTP server for MCP is the class with the security record (DNS
rebinding reaching a localhost server from a web page); stdio has no port to reach. The phone session's
listener stays where it is: in the owner's commands, which this server does not serve.

## Tests

In `signer/crates/agent-signer/tests/`: the binary started with `mcp` on a local chain (the anvil harness),
driven over stdio with JSON-RPC:
- the wire itself: protocol version negotiation, a request before `initialize`, an unknown method, a
  malformed request, `ping`;
- `tools/list`: exactly the five tools, the annotations as above, no owner tool; a tool added later fails
  this test until the list is updated on purpose;
- each tool called; a refusal by the mandate returned as the tool's error; a call naming a path refused; a
  `root`-shaped argument to `send_call` refused; an amount above `--max-amount` refused before anything is
  registered;
- an RPC that fails: the returned error holds no part of the URL's secret.

## Decided in review

1. **A hand-written loop**, not the `rmcp` SDK, with the wire held by a test (above).
2. **The names stand** (clients prefix them with the server's name); **`x402_reclaim` is in the first step**,
   annotated as an operation that is not destructive and is idempotent.
3. **No npm package in this step**: crates.io and the bundles first.
4. **Signing the bundles is the owner's decision** (which certificate, kept where). The constraints: the
   signing key is not in the repository and not a secret a pull-request workflow can read; the docs say how
   a user verifies a bundle; an unsigned bundle is never attached to a release.
