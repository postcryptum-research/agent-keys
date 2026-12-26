#!/usr/bin/env node
// This package installs nothing: it only says where the real tool comes from.
console.error(
  "agent-signer is not distributed through npm.\n" +
  "agent-keys gives an AI agent a signing key held in hardware, limited on chain by its owner.\n" +
  "Its command line, agent-signer, is a Rust program: build it from\n" +
  "  https://github.com/postcryptum-research/agent-keys\n" +
  "or install it with:  cargo install agent-signer --version <a release's number> --locked --features <your backend>\n" +
  "The number is needed while every published version is a pre-release, which cargo does not pick\n" +
  "by itself; the repository's release tags name them. --locked builds with the dependency versions\n" +
  "the release was tested with.\n" +
  "Official sources are that repository, its release tags and the crates it names. Anything else using\n" +
  "this name is not ours."
);
process.exitCode = 1;
