# agent-signer

Not an npm package. [agent-keys](https://github.com/postcryptum-research/agent-keys) gives an AI agent a
signing key held in hardware, limited on chain by its owner; its command line, `agent-signer`, is a Rust
program built from that repository or installed with `cargo install agent-signer --version <a release's
number> --locked` (the number is needed while every published version is a pre-release, which cargo does
not pick by itself; `--locked` builds with the dependency versions the release was tested with). This
package holds the
name so that nothing else can use it; running it prints where the real tool comes from, and installs
nothing.

License: Apache-2.0, the license of the tool this package points to.
