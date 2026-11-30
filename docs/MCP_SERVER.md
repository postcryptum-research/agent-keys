# The MCP server: design

*Proposed 2026-12-01 (UTC), for review before it is built. Not implemented yet.*

An AI agent's framework finds tools as MCP servers more than as command lines. This page proposes how
`agent-signer` serves the agent's own tools over MCP: which tools, what it never offers, how a client
confirms a payment, and how the server is distributed and listed. `[V]` marks a claim checked at the
source given; `[I]` an inference.

## What it is

`agent-signer mcp --agent <config> --env-file <env>`: the same binary, a new subcommand, speaking MCP over
stdio. The config and the env file are fixed when the client starts the server; no tool takes a path, so
the model cannot point the server at another config (an owner's, a test chain's).

It calls the code the CLI's commands call (`Session`), not the CLI as a child process, so a tool's result is
the command's `--json` object and a refusal is the command's error, word for word.

## The tools

| Tool | The command it runs | Annotations | What it returns |
|---|---|---|---|
| `account_status` | `account status` | `readOnlyHint` | the account, its deployment, the permission's state, the paymaster's budget left |
| `mandate_show` | `permission show` | `readOnlyHint` | the mandate as installed on chain: targets, caps, budgets and what is spent, payees, venues, paused modules |
| `send_call` | `op send` (one call: target, value, calldata) | `destructiveHint`, `requiresUserInteraction` | the operation's hash and its transaction, or the refusal |
| `pay_x402` | `x402 fetch` with `--max-amount` (required) | `destructiveHint`, `requiresUserInteraction` | the resource, the amount, the registration and the settlement, or why no offer could be paid |
| `x402_reclaim` | `x402 reclaim` | none | the expired registrations returned to the budget |

A second step adds the trading commands (`order sell`, `order swap`, `order call`) once the first five have
run with real agents.

**Never offered:** anything that changes the account's rights or opens the owner's key: `permission add`,
`rotate`, `revoke`, `guardian`, `pause`; everything under `owner` but `owner status`; `op send --root`;
`paymaster sponsor` and `stake`; `key create` and `key evict`. A tool that is not served cannot be talked
into running. The owner's steps stay the owner's, on the owner's device (house rule 5).

## Confirmation and limits

- `send_call` and `pay_x402` carry `_meta["anthropic/requiresUserInteraction"]: true`: Claude Code then asks
  the user on every call, even in its auto and bypass modes, and refuses to let a permission-prompt tool
  approve it. `[V]` [Claude Code, MCP](https://code.claude.com/docs/en/mcp). Other clients that do not read
  the field still show their own approval for a destructive tool `[I]`.
- The prompt is the second line of defence; the mandate is the first. Whatever a user approves, the policy
  on chain refuses what the mandate does not allow, and the key cannot leave its chip.
- `pay_x402` requires `max_amount`: the model states the most it will pay, and a higher price is refused
  before anything is registered.
- Results that come from outside (an x402 resource's body, a server's error) are returned as data and marked
  as coming from that server; the server adds no instructions of its own to them.

## Being found by an agent

Claude Code loads only tool names and server instructions at the start, and searches them; it cuts
instructions and descriptions at 4,096 characters, so what the tools are for has to come first. `[V]`
[Claude Code, MCP](https://code.claude.com/docs/en/mcp). The server's instructions therefore open with what
no other listed server offers: an agent's key held in hardware (TPM, Secure Enclave, a phone's secure
hardware), its limits enforced on chain by the owner's mandate; then when to use each tool.

## Distribution

| Where | What | Needs |
|---|---|---|
| crates.io | `cargo install agent-signer --features <backend>`, then `agent-signer mcp` | a Rust toolchain on the user's side |
| GitHub Releases | an MCP bundle (`.mcpb`) per platform: a static binary, signed with `mcpb sign`, with checksums | the first release tag; signing material |
| the MCP Registry | `io.github.postcryptum-research/agent-keys`: a `server.json` naming the crate (`registryType: "cargo"`) and the bundles | published by an owner of the organisation through GitHub Actions' OIDC (the interactive login cannot publish to an organisation namespace) |
| npm | `@agent-keys/mcp`, so that `npx @agent-keys/mcp` starts it | only if it ships the platform binaries itself (one package per platform, as esbuild does), never a download at install |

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
driven over stdio with JSON-RPC: `initialize`, `tools/list` (exactly the five tools, the annotations as
above, no owner tool), each tool called, a refusal by the mandate returned as the tool's error, and a call
naming a path refused. A tool added later fails the `tools/list` test until the list is updated on purpose.

## Questions for review

1. The Rust MCP SDK (`rmcp`) as a dependency, or a small hand-written JSON-RPC loop over stdio (five tools,
   no prompts or resources).
2. The tool names, and whether `x402_reclaim` belongs in the first step.
3. The npm package with per-platform binaries: worth its upkeep, or crates.io and the bundles only.
4. Signing the bundles: which certificate, kept where.
