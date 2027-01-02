# The MCP server

*Designed 2026-12-01 (UTC), with the review's answers folded in below; built 2026-12-07 (UTC): the
`mcp` command, its five tools and its test; listed in the MCP Registry since 2026-12-11 (UTC); the macOS
bundle packed and started from the unpacked file since 2026-12-20 (UTC). Not done yet: the bundle's
release, an npm package and a code-signing certificate ([Not done yet](#not-done-yet)).*

An AI agent's framework finds tools as MCP servers more than as command lines. This page says how
`agent-signer` serves the agent's own tools over MCP: which tools, what it never offers, how a client
confirms a payment, and how the server is to be distributed and listed. `[V]` marks a claim checked at
the source given; `[I]` an inference.

## What it is

```
agent-signer mcp --agent <config> --env-file <env> [--max-wei <wei>] [--max-payment <token>:<amount>]...
                 [--fetch-timeout <seconds>] [--allow-private-urls]
                 [--x402-record <file>]
```

The same binary, a subcommand, speaking MCP over standard input and output. The config and the env file
are read once, when the client starts the server, and kept for its life: a wrong path or a config that
does not parse stops it there, and no tool takes a path, so the model cannot point the server at another
config (an owner's, a test chain's). A change to either file needs a restart: each tool call works from
the copy read at the start, not from the file as it is now. The files the config names (the deployments
file, the agent key's handle) are read where each command reads them. The mandate itself is read from
the chain at each call, so a change the owner made on chain is seen at once; a config changed with it
(a rotation's new permission) is seen after a restart.

Two ceilings, each optional, each in one unit, that no tool argument can raise: the user's own numbers,
below the mandate's.

- `--max-wei <wei>`: the most one `send_call` carries as its value, in wei. A call above it is refused
  before it is signed.
- `--max-payment <token>:<amount>`: the most one `pay_x402` pays in that token, in the token's smallest
  units (`1000000` is 1 USDC). One per token, repeatable. When any is given, a payment in a token none
  names is refused. The price is checked before anything is registered.

Each can also be set in the environment the server is started with, for a client that passes an
optional setting only there, as an MCP bundle does:

| Flag | Variable, read when the flag is not given |
|---|---|
| `--max-wei <wei>` | `AGENT_SIGNER_MCP_MAX_WEI=<wei>` |
| `--max-payment <token>:<amount>`, repeated | `AGENT_SIGNER_MCP_MAX_PAYMENT=<token>:<amount>,<token>:<amount>` |

`--x402-record <file>` keeps each `pay_x402` payment as one JSON line appended to that file, as
`x402 fetch --record` does ([`docs/ERC1271.md`](ERC1271.md)): the payment, its registration, the
server's answer, what the token said, and the seller's signed offer and receipt with who signed each.
The file is opened when the server starts, so a path that cannot be written stops it there, and again
before each payment's registration. A line that then cannot be written, on a full disk say, does not undo
the payment: the tool's result says so under `notRecorded` (#781). It is the user's setting: no tool names the file, reads it or
changes where it is.

- **The flag wins.** Given, its variable is not read, so the two are never combined.
- **An empty variable is unset.** A bundle's optional field left empty reaches the server's environment
  as an empty string `[V mcpb src/shared/config.ts, read 2026-12-20]`. clap's own `env` attribute was
  not used for this: clap 4.6.7 passes an empty variable on as the value `""`, and U256's parser reads
  `""` as 0, a ceiling of 0 that nobody set `[V a run of clap 4.6.7 and ruint 1.21.1, 2026-12-20 UTC]`.
- **A blank or malformed value is refused** when the server starts, flag or variable, and the refusal
  names where it came from (`AGENT_SIGNER_MCP_MAX_WEI: a whole number of wei`). Before, a blank
  `--max-wei ""` was read as 0.
- **Which one holds** is named in a tool's refusal: `more than this server's --max-wei 500`, or
  `more than this server's AGENT_SIGNER_MCP_MAX_WEI 500`.
- The variables are read from the server's own environment, not from `--env-file`, which is read after
  them.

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
  the model reads why;
- a tool call reads the chain at one block and gives its text out only if that block stayed part of the
  chain ([One block behind every decision](AGENT_CONFIG.md#one-block-behind-every-decision)). A call that
  ends `indeterminate` before anything was signed or sent is made once more by the server, from a fresh
  block; a second time is the tool's error, which says `indeterminate` and why.

Requests are answered one at a time: a `ping` sent while an operation is on its way is answered after it.
A `pay_x402` request is bounded by `--fetch-timeout`, so a URL that never answers holds the server that
long at most ([What `pay_x402` reaches](#what-pay_x402-reaches)).

It calls the code the CLI's commands call (`Session`), not the CLI as a child process, so a tool's result
is the command's output or its `--json` object, and a refusal is the command's error, word for word.

## The tools

| Tool | The command it runs | Annotations | What it returns |
|---|---|---|---|
| `account_status` | `account status` | `readOnlyHint` | the text the command prints: the chain (its id and name), the node that answered (and whether the RPC is on this machine), the account and whether it is deployed, the kind of each key in the config, whether the config's permission is installed, its balance and EntryPoint deposit, the gas wallet, the paymaster's budget left |
| `mandate_show` | `permission show` | `readOnlyHint` | the text the command prints: the mandate as installed on chain next to the config: the agent's key, targets, caps, budgets and what is spent (each amount with its unit), whether x402 is on for each token, payees, venues, the guardian and what is paused. It starts from the config's entries; what the chain allows beyond them is listed by the command's `--installed`, which the tool does not run |
| `send_call` | `op send` on the agent's path: `target`, `value` in wei (0 when left out), `data` (empty when left out), `sponsored` | `destructiveHint`, `requiresUserInteraction` | `op send --json`'s object: the account, the operation's hash, its nonce, the transaction, its block and gas; or the refusal |
| `pay_x402` | `x402 fetch`: `url` (https only; http for an address of this machine alone), `max_amount` (required), `method` (`GET`, `POST`, `PUT`, `PATCH` or `DELETE`; GET when left out, POST when `data` is given), `data` (the body, JSON, sent as `application/json` with both requests), `option` (the index of the option to pay in the server's list, counted from 0; the cheapest the account can pay when left out), `sponsored` | `destructiveHint`, `requiresUserInteraction` | an object: the account, the URL, the payment (the option paid, token, payee, amount, `validBefore`, nonce, and `paymentId`: the idempotency key sent where the server announced x402's `payment-identifier`, `null` otherwise), `signedOffer` and `receipt`, this server's reading of what the seller signed under x402's `offer-receipt` (`null` where the seller sent none): `check` (`payee`: signed by the key of the option's payee; `another key`: a valid signature of a key that is named and not judged; `not valid`; `not checked`: the `jws` format, whose signature this server does not check) and the `signer` recovered, for the offer `forThisUrl` and `validUntil`, for the receipt `ofThisPayment` (signed by the payee, and its payer, network, URL, transaction and time those of this payment); they carry none of the seller's own text, and neither says that a payment took place, which is `usedAtToken` ([`docs/ERC1271.md`](ERC1271.md)); its registration (as `op send --json`), and under `fromServer` the server's status, settlement and body as it sent them, the body cut at 64 KiB, with `bodyCut` saying whether it was; `notRecorded`, why the file of `--x402-record` has no line of this payment (`null` otherwise); `usedAtToken`, what the token said of the authorization right after the server's answer (`true`: used; `false`: not used; `null`: nothing to ask, or the token did not answer); `note`, set when the server refused the payment as an invalid signature, which the account itself had accepted: the fault is then likely in the settlement ([`docs/ERC1271.md`](ERC1271.md)), and when the server answered other than 402 and still sent `PAYMENT-REQUIRED`: nothing was paid, since only a 402 is (an external conformance check of the x402 client, C5), and the content is returned as it came; `settled`, set when the token shows the authorization as used while the server reported no successful settlement: the charge stays and it is not to be paid again; `booked`, set when a payment was registered and is not known to be paid, with the reason: the token does not show it as used (whatever the server reported; with `success: true` reported the token is asked again for a few seconds first, and `booked` then says not to pay a second time, since the settlement may still arrive), or the token could not be asked and the server reported no successful settlement, or reported one that could then not be confirmed. The amount stays booked against the mandate until the server settles or `x402_reclaim` returns it; or why no offer could be paid, or why the URL was refused. A seller not on the token's payee list is never paid: its option is passed over, and the reason, when none is left, says so in one sentence, "the seller <address> is not on the mandate's payee list for <token>; the owner adds it with `agent-signer permission rotate --agent <config> --old-id <id> --guardian <address or none> --paused <modules or none> --add-payee <token> <address>`", a step for the user to take to the owner, not one the tool takes ([#514](https://github.com/postcryptum-research/agent-keys/issues/514); [`AGENT_CONFIG.md`](AGENT_CONFIG.md#who-a-token-may-be-paid-to)). A status of 400 or more is the tool's error, as the command exits with 1 on it |
| `x402_reclaim` | `x402 reclaim`: `from_block`, `sponsored` | `readOnlyHint: false`, `destructiveHint: false`, `idempotentHint: true` | the expired registrations returned to the budget (token, payee, amount, nonce, transaction); under `left` the registrations found and not returned, each with `why`: `settled` (the token says the authorization was used or cancelled: the charge stays) `not expired` (the time of the chain's latest block, `chainTime`, has not passed its `validBefore`) or `the token does not say whether it was used`; `failedOperationsNotRead`, the transactions of the account's failed operations that could not be read under an AgentPolicy from before #702, each of which may have booked a payment, and `searchCutShort`, why the search for such operations did not end (`null` where it did); and the blocks looked at (it sends an operation and spends gas from the budget, so it is not a read) |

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
- `pay_x402` requires `max_amount`: the model states the most it will pay, and an option at a higher price
  is passed over before anything is registered, as is one above the token's `maxPerOp` in the config (an
  external conformance check of the x402 client, C2); with none left, nothing is registered and the error
  names each option's reason. Of the options left, the cheapest is paid, or the one `option` names, or nothing
  (#488; how the cheapest is found is in [`ERC1271.md`](ERC1271.md#x402--registered-authorizations-implemented-since-agentpolicy-v6)).
  The model chooses that number, so an injected model chooses a large one:
  the server's `--max-payment`, fixed at start, caps it whatever the model asks, and an option in a token
  it does not name is passed over. `--max-wei` does the same for a call's value.
- `send_call` is the agent's path only. A tool takes only the arguments its schema names, so an owner
  operation cannot be expressed: an argument `root` is refused, as is any other the schema does not name
  (`agent`, `config` and every path among them). `pay_x402` takes an https URL only, never a file
  of the machine, and reaches public addresses only ([below](#what-pay_x402-reaches)).
- Errors are returned as the command's, but never with the env file's contents: an HTTP client's error
  carries the request's URL, and an RPC or bundler URL can carry a key, while a tool's result goes to the
  model's provider. The server removes from every tool's text each URL of the env (the RPC's, the
  bundler's) and each part of its user, password, path and query of six characters or more, so a key put
  in such a URL must be at least six characters long to be taken out. Both as the env gives the URL and as
  the HTTP client prints it, which drops a line break at its end and writes some characters as their codes
  (#780); a test network's id in a URL (`421614`) is no key and stays. The parts
  matter where the whole URL is not in the text: a provider's error that names the key it refuses
  ("invalid key ...") carries the key alone. A test makes the RPC fail both ways and checks that the
  returned error holds no part of the URL's secret. The `error` text of a line of `--x402-record` is
  written by the same rule, since a record's lines are handed on (`x402 payments --record`).
- Results that come from outside (an x402 resource's body, its settlement, its status) are returned as
  data under `fromServer`; the server adds no instructions of its own to them.

## What `pay_x402` reaches

The model names `pay_x402`'s URL, and may take it from a body it read before, so a page can ask the
server to fetch what only this machine reaches: a service on its loopback, a router on its network, a
cloud's metadata service on a link-local address, whose answer would then go into the tool's result.
The server therefore holds this tool tighter than the CLI's `x402 fetch`, whose URL the person names:

- **Globally routable unicast only.** The host is resolved by the server itself, and a URL is refused,
  with its reason and before anything is fetched or registered, unless every address it resolves to is
  globally routable unicast. The rule is an allowlist written out from IANA's IPv4 and IPv6
  special-purpose address registries ([V] `not_public` in `signer/crates/agent-signer/src/mcp.rs`):
  - IPv4: refused are the registry's blocks that are not globally reachable, loopback (127.0.0.0/8),
    private (10.0.0.0/8, 172.16.0.0/12, 192.168.0.0/16, the shared 100.64.0.0/10), link-local
    (169.254.0.0/16), unspecified (0.0.0.0/8), documentation (192.0.2.0/24, 198.51.100.0/24,
    203.0.113.0/24), benchmarking (198.18.0.0/15), not globally routable (192.0.0.0/24, the deprecated
    6to4 relay anycast 192.88.99.0/24), and multicast (224.0.0.0/4), reserved (240.0.0.0/4) and
    broadcast (255.255.255.255).
  - IPv6: only `2000::/3` can pass, less the IETF protocol assignments `2001::/23` (Teredo,
    benchmarking, ORCHID and the rest) and the documentation `2001:db8::/32` and `3fff::/20`. Outside
    it everything is refused: `::1`, `::`, the unique local `fc00::/7`, `fe80::/10`, the deprecated
    site-local `fec0::/10`, multicast `ff00::/8`, the local-use NAT64 prefix `64:ff9b:1::/48`, the
    discard-only `100::/64` and the space not assigned.
  - An IPv4 address carried in IPv6 is judged as itself: the mapped `::ffff:0:0/96`, the compatible
    `::/96`, the well-known NAT64 `64:ff9b::/96` and 6to4 `2002::/16`, which a gateway turns into that
    IPv4 address. An address written another way (`http://2130706433/`) is judged as the address it is.

  An address that is in fact global may be refused (the anycast addresses inside `192.0.0.0/24` and
  `2001::/23`, for one); that only narrows what the model can fetch, while a non-global one let through
  would reach this machine's networks.
- **Pinned to what was checked.** The connection goes to the addresses checked, not to a second answer
  of the name's DNS, so a name cannot resolve to a public address for the check and to a private one for
  the connection (DNS rebinding). No proxy from the environment is used, since a proxy would resolve the
  name itself.
- **`https` only.** A URL over `http` is refused before anything is fetched, unless its address is of
  this machine (issue #836). On an unencrypted connection to another machine nothing says that the `402`
  came from the seller: a party on the path answers with terms of its own, and the mandate alone bounds
  what they cost. The rule is `x402 fetch`'s, by the same code. With the refusal of this machine's
  addresses above, the tool pays over `https` alone unless the server was started with
  `--allow-private-urls`; under that flag an address of the user's network is still refused over `http`,
  and only this machine's own is taken.
- **No redirect.** A 3xx is returned as the server sent it, with its status, and is not followed, so a
  public address cannot send the request on to a private one, and a payment goes to no server but the
  one that asked the price. A 3xx answered to the paid request is the tool's error, with `booked`
  saying what stays booked.
- **The method and the body widen nothing.** `method` and `data` (#488) shape the request and not where
  it goes: the address is the URL's, checked and pinned as above, for every method, and the body goes to
  that address only. The reach set at start has no notion of method, and none was added: the tool sends
  GET, POST, PUT, PATCH and DELETE, what a paid resource is asked with, and refuses any other (CONNECT,
  TRACE, OPTIONS, HEAD) before anything is fetched. A body must be JSON, sent as `application/json`; the
  tool takes no path, so there is no file form here.
- **A timeout on each request**, its body included: 30 s, or `--fetch-timeout <seconds>`. Past it the
  tool returns the timeout as its error, and the server answers the next request. Both requests of a
  payment, the first and the paid one, are bounded so; a paid retry that times out says that the
  payment was registered, and `x402_reclaim` returns it to the budget once it expires unsettled.
- **A body of 64 KiB at most.** The body is read chunk by chunk up to 64 KiB, the rest is left unread,
  and the result's `bodyCut` says whether it was cut.

`--allow-private-urls`, given when the server starts, lifts the refusal of addresses, for a resource on
the user's own machine or network (a local x402 server under test); the timeout, the cap, the refusal
of redirects and the `https` rule stay. A model cannot give it: no tool takes it.

The CLI's `x402 fetch` keeps reaching any address, follows redirects on its first request and reads the
whole body, since the person names its URL; its paid request follows no redirect, as here
([`ERC1271.md`](ERC1271.md#x402--registered-authorizations-implemented-since-agentpolicy-v6)). It takes
the timeout too (`--timeout`, 120 s by default, since its paid retry waits for the settlement).

## Being found by an agent

With tool search on (the default), Claude Code loads only tool names and server instructions at the
start, and searches them. It cuts server instructions and upfront tool descriptions at 4,096 characters,
and a description loaded through tool search at 16,384; both are configurable. `[V]`
[Claude Code, MCP](https://code.claude.com/docs/en/mcp), read 2026-12-01. So what the tools are for comes
first. The server's instructions (about 2,000 characters; a test holds them within 4,096) therefore open
with what no other listed server offers: an agent's key held in hardware (a TPM, the Secure Enclave, a
YubiKey or another secure element), its limits enforced on chain by the owner's mandate; then when to use
each tool.

## Distribution

| Where | What | Needs |
|---|---|---|
| crates.io | `cargo install agent-signer --version <a release's number> --locked --features <backend>` (the number is needed while every published version is a pre-release: without it cargo finds no version; `--locked` builds with the dependency versions the release was tested with), then `agent-signer mcp` | a release of the crate that carries the command (the owner publishes, `scripts/publish-crates.sh`); a Rust toolchain on the user's side |
| GitHub Releases | the MCP bundle (`.mcpb`) for macOS on Apple silicon ([below](#the-bundle)), with its attestation and `SHA256SUMS`, on every release from `v0.1.0-pre.5` on | a release from `v0.1.0-pre.5` (2026-12-25) on, whose workflow builds it from the tag ([`RELEASES.md`](RELEASES.md#the-mcp-bundle)); a Windows bundle waits for a code-signing certificate |
| the MCP Registry | `io.github.postcryptum-research/agent-keys`: [`packaging/mcp-registry/server.json`](../packaging/mcp-registry/server.json) names the crate (`registryType: "cargo"`) and the `mcp` command with its flags; since `v0.1.0-pre.5` also the bundle (`registryType: "mcpb"`), by its URL and `fileSha256` | a published version of the crate whose README shows `mcp-name: io.github.postcryptum-research/agent-keys` (the registry reads crates.io's rendered README to check who owns the crate, so the first version that can be listed is the first one published with that line); then the workflow `mcp-registry`, run by hand with that version and approved by an owner of the organisation ([`RELEASES.md`](RELEASES.md#publishing-the-owners-steps)). **Listed since 2026-12-11 (UTC)**, with the version `0.1.0-pre.3` then, `0.1.0-pre.4` as the latest from 2026-12-18 19:43 UTC, and `0.1.0-pre.5`, the first with the bundle, as the latest since 2026-12-25 14:16 UTC `[V the registry's own answer, read on each day]` |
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

**Other catalogues**, as read on 2026-12-16 (UTC):

- **PulseMCP** takes no new servers for now, and says it picks them up from the MCP Registry when it reopens
  `[V https://www.pulsemcp.com/submit, last updated 2026-09-03]`.
- **Glama** shows a server in its search once it has built it in a container in its own sandbox and listed
  its tools `[V https://glama.ai/mcp/methodology]`. A container cannot reach the chip (above), so a build
  there would answer `tools/list` and sign nothing: a listing for discovery only. Not listed.
- **Smithery** stopped its connection services on 2026-10-31 and keeps a curated directory with no way to
  submit `[V https://smithery.ai/future]`.
- **Docker's MCP Catalog** runs servers as containers, and the repository it took submissions through has
  been archived since 2026-12-16 `[V github.com/docker/mcp-registry, read-only]`.

## The bundle

An MCP bundle (`.mcpb`) is one file that Claude for macOS installs when the user opens it, after a
review screen `[V https://claude.com/docs/connectors/building/mcpb, read 2026-12-20]`: a zip with a
manifest and the server's files. `packaging/mcpb/` builds it ([its README](../packaging/mcpb/README.md)),
and the workflow `mcpb` packs and starts it on every pull request that changes the packaging or the
workflow, and in the rehearsal before a release ([`RELEASES.md`](RELEASES.md#the-mcp-bundle)). `v0.1.0-pre.5` (2026-12-25) is the first release that carries it.

- **What it holds:** `server/agent-signer`, a `distribution` build (the auditor's condition for any
  build handed to people, issue #35) with the Secure Enclave and YubiKey backends
  (`--features distribution,secure-enclave,yubikey`); `server/launcher.sh`; and `manifest.json`, which
  starts the server as `agent-signer mcp` through the launcher. The launcher sets the binary's execute
  bit and runs it, since Claude Desktop has been seen to extract a bundle's files at mode 0600 `[V mcpb
  issue #294, open]`; every path reaches it as an argument, never as part of a script. Beside them go
  `signer/`'s `LICENSE` and `NOTICE`, owner-core's `NOTICE` as `NOTICE-owner-core` (the binary holds
  that crate as well), and `THIRD-PARTY-LICENSES.txt`, made by cargo-about when the bundle is
  packed: every crate compiled into the binary, with its version, its licence and that licence's text.
- **Two file pickers, both required:** the agent config and the env file, passed as `--agent` and
  `--env-file`, read once when the server starts, as above.
- **The ceilings, two optional fields:** "Most wei per call" and "Most per x402 payment"
  (`<token>:<amount>` entries, comma-separated), passed as `AGENT_SIGNER_MCP_MAX_WEI` and
  `AGENT_SIGNER_MCP_MAX_PAYMENT` ([What it is](#what-it-is)). A field left empty sets no ceiling of
  the user's; the mandate holds either way.
- **macOS on Apple silicon (arm64) only, for now.** A manifest names the operating system and not the
  CPU `[V the mcpb MANIFEST.md, read 2026-12-20]`, so the file name says `darwin-arm64` and the launcher
  refuses another Mac with that reason. A Windows bundle waits for a code-signing certificate, since
  Smart App Control blocks an unsigned executable without reputation `[V learn.microsoft.com,
  smartscreen-reputation, updated 2026-08-17]`. Linux has no Claude Desktop; `cargo install` stays the
  way there.
- **`mcpb verify` reports every bundle as unsigned**, this one and any other, signed or not: the mcpb
  library's check calls node-forge's PKCS#7 verification, which is not implemented and throws, and it
  maps the throw to "unsigned" `[V mcpb issue #260, last confirmed 2026-12-18 with mcpb 2.1.2]`. The
  released `mcpb sign` (2.1.2) also writes a file that strict zip readers refuse `[V mcpb issue #278]`.
  So the bundle is not signed with `mcpb sign`: it would add nothing a user or a client can check today.

What makes a released bundle checkable:

- **a Sigstore build-provenance attestation**, made by the workflow that built it from the release's
  tagged commit; `gh attestation verify` checks it;
- **an immutable release**, whose files and tag never change after publication; `gh release verify-asset`
  checks a file against it (once the repository's setting is on);
- **its SHA-256** in the release's `SHA256SUMS` and in the MCP Registry entry (`fileSha256`), which a client
  must check before it runs the file `[V the registry's package-types.mdx and the schema of 2025-12-11,
  read 2026-12-22]`.

The commands, with what each one proves, are in [`RELEASES.md`](RELEASES.md#checking-a-bundle), and so is
how a release builds and publishes the bundle. The official one is the file on this repository's
[Releases page](https://github.com/postcryptum-research/agent-keys/releases); a bundle from anywhere else,
or one the attestation does not hold for, is not ours. The bundle a pull request's run keeps for three
days is for review, not for installing.

## Transport

stdio only, no listening port. A local HTTP server for MCP is the class with the security record (DNS
rebinding reaching a localhost server from a web page); stdio has no port to reach. The phone session's
listener stays where it is: in the owner's commands, which this server does not serve.

Each request to the chain's RPC and to the bundler ends after `RPC_TIMEOUT_SECS` (the env file; 120 by
default), as in every command (issue #370). The server answers one request at a time and nobody can
interrupt it, so an endpoint that accepts and never answers would otherwise stop it for good: past the
timeout the tool returns the error, and the server answers the next request.
`a_silent_rpc_or_bundler_ends_in_an_error_not_a_hang` holds it.

Where operations are sent from a gas wallet and not through a bundler, the wait for the transaction to be
in a block ends after `TX_WAIT_SECS` (the env file; 300 by default; issue #840): a node that takes a
transaction and does not mine it answers every request, and the tool then returns the transaction's hash,
the wallet and the nonce as its error. `a_transaction_the_node_does_not_mine_ends_the_command_and_nothing_is_sent_behind_it`
holds it.

A tool that sends an operation and does not see it included, a bundler that timed out or dropped the
connection among the reasons, returns the command's error: the operation went out and may still be
included, with its hash and its EntryPoint nonce. No tool takes a nonce, so calling the same tool again
is a new operation and can do the thing twice: whether the first was included is read first, and a retry
that cannot run twice is the command's (`op send --nonce`). The same holds after a bundler's own refusal:
the error then says that the chain holds no such operation and names the nonce, since the bundler was
given the signed operation ([`WALKTHROUGH.md`](WALKTHROUGH.md), "Through a bundler").
`the_mcp_server_serves_the_agents_tools_and_no_other` holds the error.

## Tests

`the_mcp_server_serves_the_agents_tools_and_no_other` in
`signer/crates/agent-signer/tests/anvil_cli.rs`: the binary started with `mcp` on a local chain (the anvil
harness), driven over its standard input and output with JSON-RPC, and every line it writes read as JSON:
- the wire itself: a request before `initialize` and a `ping` before it; a line that is not JSON, a batch,
  a message without the version; protocol version negotiation, a version the server speaks and one it
  does not; a notification left unanswered; an unknown method; the instructions' opening and length;
- `tools/list`: exactly the five tools, in order, the annotations as above, no owner tool, and
  `send_call`'s four fields and `pay_x402`'s six; a tool added later fails this test until the list is
  updated on purpose; an owner's command called by name is a protocol error;
- each tool called; a refusal by the mandate returned as the tool's error; a call naming a path refused; a
  `root`-shaped argument to `send_call` refused; a `file:` URL refused; a value above `--max-wei` refused,
  and nothing signed for any of these; a price above `max_amount`, above `--max-payment`, and in a token
  that `AGENT_SIGNER_MCP_MAX_PAYMENT` does not name refused, and nothing registered; a payment the server does not settle
  returned as the tool's error, then reclaimed, and a second reclaim finding nothing;
- what `pay_x402` reaches, with nothing signed: a redirect returned as sent; a body of 200,000 bytes cut
  at 65,536 and `bodyCut` true; a server that takes the connection and never answers, whose timeout is
  the tool's error, after which the server answers a `ping` and a tool call. The server under test is
  started with `--allow-private-urls`, since its stand-ins listen on 127.0.0.1;
- a server started without that flag: a global IPv4 and a global IPv6 address let through (the fetch then
  fails on a port that serves nothing, and only the refusal is asserted absent), and forty-two URLs refused
  with their reason, one or more of each kind
  above (the x402 stand-in on 127.0.0.1, `localhost` resolved, `2130706433`, `::ffff:127.0.0.1`,
  169.254.169.254 among them; the forms of #372: `64:ff9b:1::/48` carrying 10.0.0.1, 169.254.169.254
  and 127.0.0.1, `fec0::1` and 198.18.0.1; an address of each block refused above, in IPv4 and IPv6;
  and each transition form carrying an IPv4 address not public), and nothing signed; then its config
  file overwritten, and the next tool call still working from the copy read at the start;
- a server started with `HTTP_PROXY`, `http_proxy` and `ALL_PROXY` naming a stand-in that counts what
  reaches it: the fetch of a global address goes there directly, and the proxy sees nothing (#391; the
  local chain is exempted by `NO_PROXY`, since the RPC client takes a proxy from the environment as any
  client does);
- the pin to the checked addresses (#391), on the test build's feature `mcp-test-resolver`, which gives
  the resolver's answer for one name from `AGENT_SIGNER_TEST_ONLY_RESOLVE`. The answer is checked as any
  answer is: `pinned.test` answered with 127.0.0.1 is refused. Then a rebinding: `localhost` answered
  with the global 1.1.1.1, the URL naming a stand-in's port on 127.0.0.1. Pinned, the connection goes to
  1.1.1.1 and the stand-in sees nothing; without the pin the client would resolve `localhost` itself and
  reach it. The feature is in no regular or distribution build and not in the crates.io copy, and
  `regular_build` holds the variable's name absent from a regular binary and present in the feature's;
- an RPC that names the key it refuses (in its error, the key from its URL's path, without the URL): the
  key is not in the returned error;
- an RPC that fails: the returned error holds no part of the URL's secret.

The ceilings' variables are held by `signer/crates/agent-signer/tests/mcp_ceilings.rs`, with no chain
(the RPC and the bundler at an address nothing listens at; a ceiling refuses before either is reached):
`AGENT_SIGNER_MCP_MAX_WEI` alone refuses a call above it, naming itself; with `--max-wei` too, the
flag's number holds and the variable's lower one does not; `AGENT_SIGNER_MCP_MAX_PAYMENT` is split at its
commas (a token named twice is refused) and not read when `--max-payment` is given; both variables empty
start a server with no ceiling; a malformed value of either (not a number, blank, negative; an entry
without an amount, with an empty amount, a trailing comma, a short address) stops the server at its
start with a refusal that names the variable. The payment's variable refusing a token on a chain is in
the test above.

The bundle is held by `packaging/mcpb/smoke.sh` in the workflow `mcpb`, on the bundle `pack.sh` made
from the `distribution` build: unpacked, every file set to 0600, the server started through the launcher
with the command the mcpb library builds from the manifest, as a client builds it; `initialize` answers
`agent-keys` with the manifest's version, `tools/list` names exactly the manifest's tools; with `max_wei`
set to 500, a `send_call` of 501 wei is refused by `AGENT_SIGNER_MCP_MAX_WEI`; the binary is at 0700
afterwards and the empty `HOME` it was given stays empty.

The CLI's `--timeout` is held by `x402_pay_and_reclaim`: a server that never answers ends `x402 fetch`
with the timeout.

The choice of an option, the request and the lifetime (#488) are held by
`x402_pays_the_option_chosen_with_the_request_asked`, for `x402 fetch` and `pay_x402`, against a stand-in
seller that records each request's method and body: of seven options, the cheapest the account can pay
within the cap is paid, not the first, while the cheaper ones on another network, in a token the mandate
does not limit, to a payee off the token's list and of amount 0 are passed over by name; an option named
is paid, or refused with its reason (above the cap or `--max-payment`, off the payee list, not in the
list); the paid request carries the first one's method and body (POST, PUT from `--data-file`, GET);
a method other than the five and a body that is not JSON are refused with nothing fetched; a seller that
echoes the body's payee, amount or token into a cheaper option ahead of its own, and answers the paid
request with a dearer list to another payee, gets its own option paid, and nothing else, and when it does
not settle, one registration stays booked and no third request is made; an option of 60 s gets an
authorization of 60 s, and one of 0 s or of `"3600"` (a string) a minute, with the line saying so; and a
server started without `--allow-private-urls` refuses a POST with a body to the loopback stand-in as it
refuses a GET. The same test holds the seller the owner has not approved (#514): `x402 fetch` and
`pay_x402` refuse a server whose one option pays a seller off the list, with nothing registered, both
naming the seller and the owner's command; `permission rotate --add-payee` refuses a token the mandate
does not limit and an address listed already, prints the batch with `--dry-run` and writes nothing, and
then rotates in place with the counts carried and writes the widened list; after it the same server is
paid. Asking a price without paying is the CLI's `x402 quote` (#668), which the server has no tool for:
the list of its tools is part of its packaged manifests.

`x402_passes_over_an_option_above_the_mandates_cap` holds the cap per operation (C2): of two options, the
first in a token whose `maxPerOp` it exceeds, the second in another token, `x402 fetch` passes over the
first, naming the cap, and pays the second, without `--max-amount` and with one above the cap; with
`--max-amount` below the cap, an option between the two is passed over by `--max-amount`; a server whose
only option is over the cap is refused by `x402 fetch`, the option named or not, and by `pay_x402`, the
cap named, with no transaction, nothing signed and no payment sent.

`x402_an_offer_beside_a_200_is_named_and_not_paid` holds an answer other than 402 that carries an offer
(C5): a stand-in that answers `200` with the body `{}` and a `PAYMENT-REQUIRED` the account could pay;
`x402 fetch` prints the body and the status, says on a line of its own that only a 402 is paid and nothing
was, and exits 0; `pay_x402` returns the content with a `note` saying the same; one request each, no
payment sent, no transaction, nothing signed, nothing spent.

## Not done yet

- **The first release with the bundle**: the workflow is there ([`RELEASES.md`](RELEASES.md#the-mcp-bundle)),
  and its attesting and publishing jobs run for the first time at that tag; the registry entry gains its
  `mcpb` package then.
- **npm**: not in this step (decided in review, below).
- **A code-signing certificate**: none for now (below); a Windows bundle waits for one.
- **The trading tools**: the second step, above.

## Decided in review

1. **A hand-written loop**, not the `rmcp` SDK, with the wire held by a test (above).
2. **The names stand** (clients prefix them with the server's name); **`x402_reclaim` is in the first step**,
   annotated as an operation that is not destructive and is idempotent.
3. **No npm package in this step**: crates.io and the bundles first.
4. **Signing the bundles is the owner's decision** (which certificate, kept where). The constraints: the
   signing key is not in the repository and not a secret a pull-request workflow can read; the docs say how
   a user verifies a bundle; an unsigned bundle is never attached to a release. Decided on 2026-12-20
   (UTC): no code-signing certificate for now, so the first bundles are for macOS on Apple silicon only,
   and a bundle is attached to a release only with the Sigstore attestation of the release workflow, on
   an immutable release, with `SHA256SUMS` and its `fileSha256` in the registry entry
   ([The bundle](#the-bundle)).
5. **One unit per ceiling**: `--max-amount` mixed a token's base units with wei, so the server takes
   `--max-wei` for a call's value and `--max-payment <token>:<amount>` per token for a payment (above).
