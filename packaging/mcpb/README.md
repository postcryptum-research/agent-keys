# The MCP bundle

An MCP bundle (`.mcpb`) is a zip holding a `manifest.json` and the server's files, which a client such
as Claude for macOS installs by opening the file, with a review screen
`[V https://claude.com/docs/connectors/building/mcpb, read 2026-12-20]`. This folder builds agent-keys'
bundle from a built `agent-signer`: the server `agent-signer mcp` ([`docs/MCP_SERVER.md`](../../docs/MCP_SERVER.md#the-bundle)),
its two files picked by the user, its ceilings in two optional fields.

**macOS on Apple silicon (arm64) only, for now.** A Windows bundle waits for a code-signing
certificate: Smart App Control blocks an unsigned executable that has no reputation
`[V https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/smartscreen-reputation, updated 2026-08-17]`.
A manifest can name the operating system (`compatibility.platforms: ["darwin"]`) and not the CPU: the
format has no key for it `[V github.com/modelcontextprotocol/mcpb MANIFEST.md, read 2026-12-20]`. So
the file name says `darwin-arm64`, the description says Apple silicon, and the launcher refuses to start
on another Mac with that reason.

| File | What it is |
|---|---|
| `manifest.template.json` | the manifest (version `0.3`, `server.type: "binary"`), with `@VERSION@` and `@COMMIT@` for `pack.sh` to fill |
| `launcher.sh` | `server/launcher.sh` in the bundle: sets the binary's execute bit and `exec`s it |
| `pack.sh` | `pack.sh <agent-signer binary> <version> [<out dir>]`: checks the binary and the checkout, fills the template, validates and packs; prints the bundle's path, size and SHA-256 |
| `pack-test.sh` | the cases of `pack.sh`'s hold on its inputs, on a scratch repository with stand-ins for the binary and the tools: no build, no network; macOS arm64 only |
| `smoke.sh` | `smoke.sh <bundle.mcpb>`: unpacks it and starts the server as a client does, with every file at mode 0600 |
| `about.toml`, `about.hbs` | cargo-about's config (the licences accepted, the target) and the template of `THIRD-PARTY-LICENSES.txt` |
| `client.mjs` | the client `smoke.sh` runs: the launch command built by the mcpb library from the manifest, then `initialize`, `tools/list` and, with a ceiling set, one call above it |
| `package.json`, `package-lock.json` | `@anthropic-ai/mcpb` 2.1.2, pinned with its lock file, installed with `npm ci --ignore-scripts` |

## The manifest

- **The command.** `/bin/sh <bundle>/server/launcher.sh <bundle>/server/agent-signer mcp --agent
  <agent config> --env-file <env file>`. Claude Desktop has been seen to extract a bundle's files at mode
  0600, so a `binary` server fails to start for want of its execute bit `[V mcpb issue #294, 2026-07-16,
  open]`. The launcher, run by `/bin/sh` so that it needs no execute bit itself, sets the bit and
  `exec`s the binary. Every path reaches it as a positional parameter, substituted by the client as one
  argument each, and never as part of a script's text, so a path cannot become a command `[V the mcpb
  library's src/shared/config.ts, read 2026-12-20]`.
- **The two files**, required, picked by the user: the agent config (`--agent`) and the env file
  (`--env-file`). The server reads both once, when it starts.
- **The ceilings**, optional: `max_wei` and `max_payment`, passed through the environment as
  `AGENT_SIGNER_MCP_MAX_WEI` and `AGENT_SIGNER_MCP_MAX_PAYMENT`. An optional field left empty would stay
  in `args` as the literal text `${user_config.max_wei}`, while in `env`, with a default of `""`, it
  arrives as an empty variable, which the server reads as unset
  ([`MCP_SERVER.md`](../../docs/MCP_SERVER.md#what-it-is)).
- **The tools** are listed by name; `smoke.sh` holds them equal to the server's `tools/list`.
- **The version and the commit.** `pack.sh` writes the version given, which must be the binary's own
  (`agent-signer --version`) or a pre-release of it, and links the documentation to the commit the
  binary names. A binary built with uncommitted changes, or that names no commit, is refused. So is a
  checkout that is not at that commit, or has a change in a tracked file under `signer/`,
  `mobile/owner-core/` or this folder: the launcher, the manifest and the licence list come from the
  checkout, and the manifest says they are that commit's. `pack.sh` looks before it starts and again
  before it packs, after cargo-about and npm have run.
- **The license** is the crate's, `Apache-2.0` (`signer/Cargo.toml`). The bundle carries `signer/LICENSE`,
  `signer/NOTICE`, the NOTICE of owner-core, which the binary holds as well, as `NOTICE-owner-core`
  (`mobile/owner-core/NOTICE`; its LICENSE is the same file as the signer's), and
  `THIRD-PARTY-LICENSES.txt`, which `pack.sh` makes with cargo-about 0.9.3
  (`cargo install --locked --features cli cargo-about@0.9.3`): every crate compiled into the binary, with
  its version, its licence and that licence's text as the crate ships it; a licence `about.toml` does not
  accept, or any warning, stops the pack, and the manifest format has no field that names these files.

## The binary

A bundle is handed to people, so the binary inside is a `distribution` build, on the auditor's condition
that only such a build is ever distributed (issue #35); with the Mac's backends:

```sh
cd signer && cargo build --release --locked -p agent-signer --features distribution,secure-enclave,yubikey
```

`pack.sh` refuses a binary that is not a macOS arm64 executable. The binary is not signed with a
Developer ID here: there is none yet. A server the client starts from a file it extracted itself is not
quarantined, and an ad-hoc signed binary that is not quarantined runs `[I from mcpb issue #294's report
of no quarantine attribute on an extracted binary; not tested with an install here]`.

## Running it

```sh
packaging/mcpb/pack.sh signer/target/release/agent-signer 0.1.0-dev.1 /tmp/bundle
packaging/mcpb/smoke.sh /tmp/bundle/agent-keys-0.1.0-dev.1-darwin-arm64.mcpb
```

`smoke.sh` starts the server twice through the launcher, from the bundle unpacked by `mcpb unpack` with
every file set to 0600: once with both ceilings left empty (the server must start, answer `initialize`
with `agent-keys` and the manifest's version, and list exactly the manifest's five tools), once with
`max_wei` set to 500, where a `send_call` of 501 wei must be refused by
`AGENT_SIGNER_MCP_MAX_WEI`. The config's keys are a Secure Enclave label that does not exist, the env
file names endpoints nothing serves, and `HOME` is an empty folder, which must stay empty: no key is
opened, since neither message reaches a key or a chain (`signer/crates/agent-signer/src/mcp.rs`). The
binary must be at mode 0700 afterwards.

CI runs the same on every pull request that touches this folder, `signer/` or `mobile/owner-core/`
(`.github/workflows/mcpb.yml`, on `macos-latest`, Apple silicon), and keeps the bundle and its
`SHA256SUMS` as the run's artifact for three days. Started by hand without a tag
(`gh workflow run mcpb.yml --ref <branch>`) it does that and no more: the rehearsal of a release.

## The release

For a release the same workflow builds the bundle from the tagged commit, with that commit's copy of this
folder, attests it, and after an approval publishes it on the release's entry with the attestation and
`SHA256SUMS`: [`docs/RELEASES.md`](../../docs/RELEASES.md#the-mcp-bundle), with the commands that check a
bundle. Its version is the release's (`0.1.0-pre.N`), while the binary inside says `0.1.0` and the tagged
commit: the version is not written into the checkout before the build, since `pack.sh` packs only a binary
built from a clean commit, and that rule is what ties the binary to the tag.

## Not here yet

- **`mcpb sign`** is not used. `mcpb verify` reports every bundle as unsigned, signed or not, since the
  library's check calls node-forge's PKCS#7 verification, which is not implemented and throws, and maps
  the throw to "unsigned" `[V mcpb issue #260, last confirmed 2026-12-18 with 2.1.2]`; and 2.1.2's
  `sign` writes a file a strict zip reader refuses `[V mcpb issue #278]`.
- **Windows**, waiting for the certificate (above).
