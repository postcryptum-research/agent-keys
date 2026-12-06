# Releases and published names

Where agent-keys is published, under which names, and how a release goes out. The official sources are
this repository, its release tags, and the packages below published by the project's owners; anything
else using these names is not ours.

## The names

| Registry | Name | What it is |
|---|---|---|
| crates.io | `hw-signer` | P-256 signing with a key held in hardware (`signer/crates/hw-signer`) |
| crates.io | `agent-keys` | the core shared by the CLI and the owner apps (`mobile/owner-core`, published under this name) |
| crates.io | `agent-signer` | the command line (`signer/crates/agent-signer`) |
| npm | `agent-signer`, `hw-signer` | pointers only (`packaging/npm/`): they install nothing and say where the real tool comes from |
| npm | `@agent-keys` | the scope for our npm packages (an MCP server, framework adapters) |
| PyPI | `agent-signer`, `hw-signer` | pointers only (`packaging/pypi/`): importing from them raises `ImportError`; the commands print where the real tool comes from |

The npm scopes `@agent-signer` and `@hw-signer` are held empty, so that no one else can publish under
them; nothing is ever published there.

The name `agent-keys` is refused to everyone on npm and on PyPI, as too similar to an existing project,
`agentkeys` (an unrelated API key manager); our npm packages live under `@agent-keys`.

PyPI has no scopes: a Python package of ours will be named `agent-keys-<what>` (`agent-keys-mcp`,
`agent-keys-langchain`), importable as `agent_keys`; the module name is not registered on PyPI. The prefix
cannot be reserved there, so the README of each such package names the official ones.

## Versions

The crates and the agent skills carry one version, the agent-keys release's: the tags of house rule 9
(`vX.Y.Z-pre-internal-audit`, `-pre-external-audit`, `-post-external-audit`, `vX.Y.Z`). Until the
first tag, a version is a pre-release, `X.Y.Z-pre.N`, built from a recorded commit of `master`: each
published manifest names it under `[package.metadata.source]`. A pre-release is never what
`cargo install` picks by default.

## What the published crates differ in

`scripts/publish-crates.sh` assembles the copies from the committed tree and packages the three together:

- one version for the three;
- `hw-signer` has no TROPIC01 backend: its vendor library comes from git, which crates.io refuses, so that
  backend builds from this repository only;
- `agent-keys` is `mobile/owner-core` under its published name, with the deployment files it embeds
  copied into the crate: every `contracts/deployments/<chain id>.json` that `src/facts.rs` names, which
  `build.rs` must check too (the script refuses to package when the two name different sets);
- `agent-signer` has no `hybrid-experimental` feature: the feature's one dependency is the experiment's
  signer (`experimental/hybrid/signer`), which is in no registry;
- path dependencies carry the version.

The code is otherwise the repository's. CI runs the script's check on every pull request, so a change
that would no longer package fails there.

## Publishing (the owner's steps)

1. **Crates.** `cargo login` with a crates.io token, then from a clean checkout of the commit to publish:
   `scripts/publish-crates.sh` (the check), then `scripts/publish-crates.sh --publish`. A version can be
   yanked but never deleted. Then make the crates owned by a team of the organisation, not by one person:
   `for c in hw-signer agent-keys agent-signer; do cargo owner --add github:postcryptum-research:devs "$c"; done`
   (`cargo owner` takes one crate at a time). Published as `0.1.0-pre.1` on 2026-11-30 (UTC, crates.io).
2. **npm.** Create the organisations `agent-keys`, `agent-signer` and `hw-signer` on npmjs.com (free for
   public packages). Then, logged in with two-factor authentication, in each folder under
   `packaging/npm/`: `npm publish --access public` (done for `agent-signer` and `hw-signer` on 2026-11-30, UTC).
3. **PyPI.** With a PyPI account (two-factor authentication) and an API token whose scope is the whole
   account (a new project cannot be named in a token before it exists), in each folder under
   `packaging/pypi/`: `uv build`, then `uv publish --token <token>` (done for `agent-signer` and `hw-signer`
   on 2026-11-30, UTC). Revoke the token afterwards, and add a second owner to each project.
