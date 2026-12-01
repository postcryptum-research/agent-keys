# agent-keys

The core of [agent-keys](https://github.com/postcryptum-research/agent-keys): an AI agent signs its
on-chain actions with a key held in hardware (a TPM, Apple's Secure Enclave, a phone's secure hardware),
and its ERC-4337 smart account holds it to the owner's mandate on chain.

This crate is what the command line ([`agent-signer`](https://crates.io/crates/agent-signer)) and the
owner's phone apps share: Kernel v3.3 encodings, ERC-4337 hashing, and the owner's review of a mandate.
In the repository it is `mobile/owner-core`.

**Status: pre-release, test networks only, not externally audited.** Versions follow the project's
release tags; a `-pre.N` version is built from a recorded commit of `master` (its manifest names it).

Licence: Apache-2.0.
