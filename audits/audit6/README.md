# Audit 6: the product code since `v0.1.0-pre.2`, from `91e75dc` to `4395cc0`, 2026-12-10

An internal audit, the sixth of its kind, and the second *full* audit under
the rule in [`audits/README.md`](../README.md#full-internal-audits): it
covers the product code at one commit by reading everything that changed
since its base. It was asked for in
[#415](https://github.com/postcryptum-research/agent-keys/issues/415), with
the release `v0.1.0-pre.3`. It is not an external audit.

- **Date:** 2026-12-10 (UTC).
- **State of the project:** test networks only; no transaction was sent to a
  network by the audit.
- **The base:** `91e75dccc513be1adc3f065bcf211dfd9b944c40`, the commit the
  tag `v0.1.0-pre.2` is on, which [`audit5`](../audit5/README.md) covers with
  its fixes re-read. The tag points at that commit, so the base is the
  audited state of the earlier release `[V]`.
- **The audited commit, and the commit the release tag goes on:**
  `4395cc0d2899bde071abf2844f9c98865a30bf81`. `master` moved once more while
  the audit ran, by [#414](https://github.com/postcryptum-research/agent-keys/pull/414):
  two pages of documentation and no code. That pull request is outside the
  range.

## Scope

| Part | Base | Audited head |
|---|---|---|
| The product code at `master`: everything that changed since the tagged release | `91e75dccc513be1adc3f065bcf211dfd9b944c40` | `4395cc0d2899bde071abf2844f9c98865a30bf81` |

The owed set is the product code the rule names: `contracts/src`,
`contracts/foundry.toml`, `contracts/lib`, `signer/Cargo.toml`,
`signer/Cargo.lock`, `signer/crates/hw-signer`, `signer/crates/agent-signer`,
`mobile/owner-core`, `mobile/android`, `mobile/ios`. Between the two commits
that list is 14 files, 515 lines added and 81 removed (what `git diff --stat`
prints for those paths) `[V]`:

| File | Changed by |
|---|---|
| `signer/Cargo.lock`, `mobile/owner-core/Cargo.lock`, `mobile/owner-core/fuzz/Cargo.lock`, `mobile/owner-core/fuzz/.cargo/audit.toml` | #403 |
| `signer/crates/hw-signer/src/secure_enclave.rs`, `signer/crates/hw-signer/swift/SecureEnclaveShim.swift`, `signer/crates/hw-signer/tests/secure_enclave.rs`, `signer/crates/agent-signer/tests/enclave_evict.rs` | #397 |
| `signer/crates/agent-signer/src/main.rs` | #397, #410, #411 |
| `signer/crates/agent-signer/src/x402.rs`, `signer/crates/agent-signer/src/mcp.rs` | #410 |
| `signer/crates/agent-signer/src/chain.rs` | #411 |
| `signer/crates/agent-signer/tests/anvil_cli.rs` | #403, #410, #411 |
| `signer/crates/agent-signer/README.md` | #404 |

No contract, no library pin, no `foundry.toml`, no `signer/Cargo.toml` and
nothing of the phone's apps changed. No instance on a test network changes
with this release.

Read besides, since they decide what is published: `scripts/publish-crates.sh`
(unchanged since the base `[V]`), `packaging/mcp-registry/`,
`.github/workflows/mcp-registry.yml` (#404, #406) and
`.github/workflows/advisories.yml` (#403); and the settings of the repository's
environment `mcp-registry`, read through the API.

## Method

Each file of the list was read at the audited commit, as its difference from
the base. **The advisory check was run as a step of its own:**
`cargo audit --deny yanked` on every lock file. This is the step
[`audit5`](../audit5/README.md#added-2026-12-10-the-advisory-check-was-not-run-402)
did not run: reading a lock file as what moved since the base does not see an
advisory on a version that did not move.

## Verdict

**No finding: no Critical, no High, no Medium, no Low. One remark on
tidiness.** The changes since the tagged release are the fixes of the two
findings known after it (#389, #402), a check in CI that would have shown the
second, the packaging for the MCP Registry, and two changes to what the CLI
and the MCP tools print. None of them opens a path to funds or custody.

This is a statement about the source at `4395cc0d`.

## What was read, file by file

| What | Result |
|---|---|
| `secure_enclave.rs` (#397, the fix of #389) | `open` now binds the public key in the file's clear part to the key that signs: it signs a fixed probe, set apart by its own text, and verifies the signature against that public key. The earlier check compared the clear public key with itself, which was the fault of #389. A key that does not sign is refused. The new `stored_public_key`, `remove` and `key_file` read or delete the file without verifying, which is right for removing a file that no longer opens. A label is held to 1 to 64 characters of `[A-Za-z0-9._-]`, not starting with a dot, so the removal cannot leave the key directory `[V]` |
| `SecureEnclaveShim.swift` | the ML-DSA-65 verification builds the public key from its bytes, with the sizes of FIPS 204 (1952 and 3309) and the empty context the signing side uses `[V]` |
| `chain.rs` (#411) | `revoke_calldata` builds the call and sends nothing; `revoke_permission` sends what it returns, as before |
| `x402.rs` (#410) | the reclaim's guard is intact: an authorization is reclaimed only when the token says it was not used and it has expired. The reordering adds what is reported (`settled`, `not expired`, the chain's time) and moves no value |
| `mcp.rs` (#410) | what the tools report only: `booked`, `left`, `why`, `chainTime` |
| `main.rs` (#397, #410, #411) | `permission revoke --dry-run` returns before anything is sent; `key evict` names the file and the stored public key as not verified, asks for `--yes`, and handles a file that does not open or does not exist |
| the crate's `README.md` (#404) | the `mcp` usage and the registry's name, consistent with `server.json` |
| the three lock files and the fuzz harness's `audit.toml` (#403) | `cargo audit --deny yanked`: no vulnerability and no yanked version, on 579, 326 and 286 locked crates `[V]`. Three advisories are accepted, each with a reason that holds: RUSTSEC-2023-0071 (`rsa`, under the YubiKey library; the product uses P-256 only), RUSTSEC-2026-0387 (`crypto-bigint` 0.5.5 through alloy; the hardware backends do the key's arithmetic on the device), RUSTSEC-2026-0620 (`curve25519-dalek` 4.1.3, only under `x25519-dalek` 2; a regular build compiles neither version). RUSTSEC-2026-0650, the one `audit5` missed, is gone with `serde_json` 1.0.157. Warnings for unmaintained crates are shown, not hidden |
| `hw-signer/tests/secure_enclave.rs` | the probe is broken in both directions: a file with an exchanged public key is refused, a true one opens. These tests need the device |
| `agent-signer/tests/enclave_evict.rs` | `--yes` in both directions, a file that does not open, a label that does not exist; run in CI |
| `agent-signer/tests/anvil_cli.rs` | the dry run sends nothing and the real revocation sends the dry run's call; a reclaim returns nothing before the expiry and one registration after it; the advisory's own input on the MCP server's line is answered as an error and the server goes on |
| `scripts/publish-crates.sh` | unchanged since the base `[V]` |
| `.github/workflows/advisories.yml` (#403) | the advisory check on every lock file, on every pull request and weekly; the tool pinned, no credentials kept, read-only permissions |
| `packaging/mcp-registry/server.json`, `check.sh` | the entry is consistent with the crate. `check.sh`, given a version, asks crates.io whether it serves that version with the registry's name in its README |
| `.github/workflows/mcp-registry.yml` (#404, #406) | publishing is by hand only, behind the environment, with the registry's tool pinned and its signature verified, signed in with the run's own identity and no stored secret |
| the environment `mcp-registry` (#413) | read through the API: two required reviewers, self-review prevented, the branch `master` only `[V]` |

**The one remark, not a finding:** `server.json` carries the version
`0.1.0-pre.2`. The publishing step overwrites it and checks it against
crates.io, so nothing depends on the committed value; it could be moved to
the version being released for tidiness.

## What was not checked

- The Secure Enclave paths were read as source and not run on a device by the
  audit; the device tests of #397 were run by the author of that pull request
  on Apple hardware.
- The `publish` job of `mcp-registry.yml` has never run: it cannot before a
  crate version with the registry's name in its README is published.
- The upstream differences of the crates the lock files moved to (`serde_json`,
  `serde`, `pin-project-lite`, `curve25519-dalek`) beyond their advisories;
  `ecdsa` 0.17.1 was read for the ruling on #402.
- The experiment tree and the contracts' Foundry tests, outside the product
  read-set by the rule. The open items of #405 are outside this range.

`[V]` marks what was checked again, at the audited commit, when this record
was written, apart from the audit's own reading.
