# hw-signer

P-256 signing with a key held in hardware: TPM 2.0 (Linux, Windows), Apple's Secure Enclave, YubiKey PIV,
and a software backend for tests. Part of [agent-keys](https://github.com/postcryptum-research/agent-keys),
where it signs an AI agent's ERC-4337 operations; the key never leaves the chip.

Backends are features: `tpm`, `windows-tpm`, `secure-enclave`, `yubikey-piv`, `software` (default). The
TROPIC01 backend builds from the repository only: its vendor library is not on crates.io.

**Status: pre-release, not externally audited.** Licence: Apache-2.0.
