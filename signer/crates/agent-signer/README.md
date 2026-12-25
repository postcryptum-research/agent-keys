# agent-signer

The command line of [agent-keys](https://github.com/postcryptum-research/agent-keys): an AI agent signs
its on-chain actions with a key held in hardware, and its ERC-4337 smart account (Kernel v3.3) holds it to
the owner's mandate, checked on chain in every operation.

```sh
cargo install agent-signer --version 0.1.0-pre.5 --locked --features tpm            # Linux, TPM 2.0 (needs libtss2-dev and libclang-dev)
cargo install agent-signer --version 0.1.0-pre.5 --locked --features secure-enclave # macOS
cargo install agent-signer --version 0.1.0-pre.5 --locked --features windows-tpm    # Windows
```

`--version` is needed while every published version is a pre-release, which `cargo install` does not pick
by itself. `--locked` builds with the dependency versions the release was tested with, where cargo would
otherwise take the newest. Rust 1.94.1 or later: `alloy`, which the tool is built on, requires it, and cargo
refuses an older one.

The setup, the commands and the mandate's rules are in the repository's README and `docs/`.

With `mcp`, the same binary serves the agent's own tools to an MCP client over standard input and output:
`agent-signer mcp --agent <config> --env-file <env>` (`docs/MCP_SERVER.md` in the repository).

- MCP Registry name: `mcp-name: io.github.postcryptum-research/agent-keys`

**Status: pre-release, test networks only, not externally audited.** Licence: Apache-2.0.
