# Audit 5: the full product code, from `0359e51` to `e91c2b5`, 2026-12-08

An internal audit, the fifth of its kind, and the first *full* audit under the
rule agreed in [#340](https://github.com/postcryptum-research/agent-keys/issues/340)
and amended in [#387](https://github.com/postcryptum-research/agent-keys/pull/387)
([`audits/README.md`](../README.md#full-internal-audits)): it covers the whole
product code at one commit by reading everything that changed since its
base. The base is the last head [`audit3`](../audit3/README.md) recorded;
the range of [`audit4`](../audit4/README.md) starts at the same commit and
lies inside this one, so what `audit4` left unread is read here. It is not
an external audit.

- **Date:** 2026-12-08 (UTC). The finding this reading raised is numbered
  `AK-2026-12-08-01`; the findings the 2026-12-07 reading of this range raised
  are carried here by their issues.
- **State of the project:** test networks only; no transaction was sent to a
  network by the audit. The audited commit `e91c2b5d` is `master` at the full
  audit, and "fixed" below names source commits and pull requests only. The
  commit a release tag goes on is
  `91e75dccc513be1adc3f065bcf211dfd9b944c40`, which is `e91c2b5d` with the two pull
  requests that close the one finding this reading left open (`#392`, `#393`)
  and nothing else. The difference between the two commits is those two pull
  requests, re-read for this report: `signer/crates/agent-signer/src/mcp.rs`
  (the test build's resolver answer, +29 −5), the test-only feature and the
  `check-cfg` list in the two manifests, `scripts/publish-crates.sh`,
  `docs/MCP_SERVER.md`, `.github/workflows/ci.yml` and two test files.

## Scope

| Part | Base | Audited head |
|---|---|---|
| The whole product code (the contracts, the Rust signer, the phone's core and the native apps) at `master`: everything that changed since the base, and the findings and fixes of the 2026-12-07 reading that this range carries | `0359e51a09c18f1e93902587fc8373c4350668da` | `e91c2b5dc48530449dfd8b38a041d4db7c70538f` |

The owed set is the product code the rule names: `contracts/src`,
`contracts/foundry.toml`, `contracts/lib`, `signer/Cargo.toml`,
`signer/Cargo.lock`, `signer/crates/hw-signer`, `signer/crates/agent-signer`,
`mobile/owner-core`, `mobile/android`, `mobile/ios`. Of the whole difference
between the two commits (277 files), that list is 55 files (what
`git diff --name-only` prints for those paths between the two commits); the
rest is the experiment's tree, documentation, scripts and tests outside
those paths, which the rule puts outside a full audit.

Read and gone over as an attacker would, each at `e91c2b5d`:

- `contracts/src`: `AgentPolicy.sol` (the router, `checkUserOpPolicy`,
  `_enterPeriod` and `_refund`, `_judgeExecute` and `_judgeVenueCall`,
  `_registerOrder` and `_registerX402`, `_shapeOk` and `_readAnswer`,
  `spentBefore` and `tokenSpentBefore`, the paymaster and the 7702-designator
  refusals), `policy/PolicyInstall.sol` (the carry-over install and the
  code-hash-pinned read of the predecessor), `policy/PolicyRules.sol`,
  `policy/PolicyStorage.sol`, and the venue decoders
  `venues/SeaportBidDecoder.sol`, `venues/OneInchLimitOrderDecoder.sol`,
  `venues/SwapRouter02Decoder.sol`.
- `signer/crates/agent-signer/src`: `chain.rs` (the operation build and sign
  path, the `SignAs` and the nonce key it binds, the withdrawn-module refusal
  on the agent path, the Safe-nonce discipline, the counterfactual create),
  `agent.rs`, `mcp.rs` (the fetch's address filter and the send-as-agent-only
  tools), `x402.rs` (reclaim through a closed period, the offer refusal),
  `order.rs`, `bundler.rs` (the fee floor), `phone.rs` (the pairing bind),
  `abi.rs`, `main.rs` (the dispatch and the flags).
- `signer/crates/hw-signer/src`: `secure_enclave.rs`, `enclave_blob.rs` (the
  DER parser), `lib.rs`, and `swift/SecureEnclaveShim.swift` (the Secure
  Enclave create and sign). `sealed.rs` and the parts of the other files
  under the `seal` and `mldsa65` features are the experiment's: read, and
  outside scope.
- `mobile/owner-core/src`: `review.rs` (the owner's review and the "Continues"
  line), `facts.rs` (the install forms and `CARRY_POLICIES`), `kernel.rs` (the
  calldata builders), `enroll.rs`, `ffi.rs`.
- `mobile/android`'s `MainActivity.kt` and `mobile/ios`'s `Http.swift` (the
  retry-fetch loop).
- The build inputs: `signer/Cargo.toml`, `signer/Cargo.lock`,
  `signer/crates/{agent-signer,hw-signer}/Cargo.toml`,
  `mobile/owner-core/{Cargo.toml,Cargo.lock,build.rs}`,
  `mobile/android/app/build.gradle.kts`, `mobile/ios/project.yml`.
  `contracts/foundry.toml` and `contracts/lib` do not differ between the two
  commits.
  What moves in `signer/Cargo.lock`, each read as the rule asks:
  - `ruint` (the big-integer library under the signer's `U256`) from 1.21.0
    to 1.21.1. Its own difference between the two versions was read: twelve
    commits, fixes only. Two correct edge cases of arithmetic the signer does
    not use (`mul_mod`, `to_base_be`); the rest make decoders refuse input
    they accepted wrongly (non-canonical RLP and SCALE, values over the
    width in SSZ, bincode and rkyv, malformed Postgres and Python input).
    None changes the result for a valid value.
  - `windows-sys`: three packages (`quinn-udp`, `rustls-platform-verifier`,
    `winapi-util`) are bound to 0.52.0 where they were bound to 0.61.2. Both
    versions were in the lock file before and are after, so no package enters
    or leaves the build. They are generated bindings to the Windows API,
    used here by the network and TLS layer; the Windows TPM backend goes
    through the `windows` crate, which does not move.
  - `owner-core` from 0.3.9 to 0.3.12: this repository's own, read as source.
  - `leansphincs-signer` added: the experiment's signer, an optional
    dependency behind `hybrid-experimental`, outside scope.
- The changed tests, for what they assert and whether each regression test
  fails in both directions: `signer/crates/agent-signer/tests/{regular_build,anvil_cli}.rs`
  and its fixtures, `mobile/owner-core/tests/{carry,native_balance,rules_charge,signer_bytes,withdrawn}.rs`,
  `signer/crates/hw-signer/tests/{enclave_blob,sealed}.rs`.
- The five README files among the 55 (`mobile/android`, `mobile/ios`,
  `mobile/owner-core`, `signer/crates/agent-signer`, `signer/crates/hw-signer`).

Not read by this audit, by the rule:

- The experiment tree and any code a regular build does not compile.
  `agent-signer`'s `default` feature set is empty; the post-quantum
  second-key experiment (`hybrid-experimental`), the in-memory key backend
  (`insecure-software-keys`, tests only) and each hardware backend (`tpm`,
  `secure-enclave`, `windows-tpm`, `tropic01`, `yubikey`) are each off a
  regular build. `hybrid.rs` is wholly under the experiment's feature save its
  `cfg(not(...))` refusal, which is in scope; the hybrid blocks of `chain.rs`,
  `main.rs`, `agent.rs`, `x402.rs` and `order.rs` are out, and their
  `cfg(not(...))` refusals in. That the experiment is compiled out, not merely unreached, is
  held by `tests/regular_build.rs`.
- The hardware backends, as a run on a device: the audit reads their source
  and their feature gating, not an exercise on real hardware.
- The contracts' Foundry tests under `contracts/test`, which are outside the
  product read-set the rule names.

## Method

The difference from the base was read first, then the whole of each
product file at the audited commit. The carry-over's custody and liveness, the
install-time refusals, the mandate the signer enforces on every value path
(the operation's `SignAs` and the nonce key it is bound to, the x402 reclaim,
the bundler's fee floor, the pairing bind), the address filter of the MCP
fetch, and the Secure Enclave's create and sign were tried by hand against the
guards an agent, a bundler, an x402 server, a resolver or a predecessor
contract can reach. The 2026-12-07 reading's findings were confirmed fixed at
the audited commit, and each fix's regression test was read for whether it
fails when the fix is removed. Tests ran in separate copies of the repository.

## Verdict

**No Critical, no High. 1 Medium and 2 Low, each fixed; one reported item
was found not to be a fault.** The Medium is one of availability (a call
with no timeout), not of funds. Across the whole product code at the
audited commit, no path lets an untrusted party (the agent, a bundler, an
x402 server, a resolver, a predecessor contract) drain or refill a mandate,
exceed it, or lose funds. The changes from the base are hardenings;
several close agent-reachable drain or refill vectors (a paymaster that is the
account, the EntryPoint named as a venue, a decoder's approve selector, the
rotation's refill, the shape judge's gas bound and its canonical read), each
verified with its regression test.

One finding (Low) was raised by this reading and is now fixed; the 2026-12-07
reading's findings (one Medium, one Low) are carried here by their issues,
both fixed at the audited commit; one reported item is not a fault; and a set of findings on the
post-quantum experiment are recorded as the experiment's, outside a full
audit's scope, and are also fixed.

**Added 2026-12-09:** one more Low was found after this report, in the Secure
Enclave backend's reading of a key file, and is fixed in #397; it is set out
under [the note on #389](#a-note-not-a-finding-the-secure-enclave-keys-file-point-389).
The counts above are as the report was published.

**Added 2026-12-10:** this audit read the lock files as build inputs and ran
no advisory check on them. Advisories were live on the versions they pinned;
one of them reaches the product code, a Low, and is fixed in #403. It is set
out under [what was not checked](#added-2026-12-10-the-advisory-check-was-not-run-402).

This is a statement about the source at `e91c2b5d` and, for the one finding
this reading left open, at `91e75dcc`. It is not one about deployed bytecode.

| # | Severity | Where | Summary | Issue | Fix | State |
|---|---|---|---|---|---|---|
| AK-2026-12-08-01 | Low | the MCP fetch's address pin | The fetch admits only globally routable unicast and pins the connection to the vetted addresses, but no test held the pin against DNS rebinding, nor that the fetch takes no proxy from the environment | #391 | #392, #393 | fixed |
| the reading of 2026-12-07 | Medium (availability) | the MCP server's and the CLI's RPC calls | The chain RPC and bundler calls had no request timeout, so the stdio MCP server could wait for good, with nothing to cancel it | #370 | #375 | fixed at the audited commit |
| the reading of 2026-12-07 | Low | the MCP fetch's filter | The public-address filter was a denylist with special-use holes: the local-use NAT64 prefix `64:ff9b:1::/48`, the deprecated site-local `fec0::/10`, the benchmarking block `198.18.0.0/15` | #372 | #376 | fixed at the audited commit |
| the reading of 2026-12-07 | none | the CLI's read of `policyData` | Reported again as a panic on a short `policyData`; not a fault: `policyData` is `bytes22[]`, a fixed-width element, so the slice is always 20 bytes | #371 | none | withdrawn |
| found after the report, 2026-12-08 | Low | the Secure Enclave key file's public key | A restored key reports the public key in the file's clear part, and nothing held it to the key the enclave signs with: a command that only reads the public key could install a key that cannot sign. See the correction under the note below | #389 | #397 | fixed on 2026-12-09, after the tag |
| found after the report, 2026-12-10 | Low | the lock files' `serde_json` 1.0.154 | A JSON text built for it overflows the parser's stack and ends the process (RUSTSEC-2026-0650): one line of input ended the MCP server. The advisory was published two days before this audit's reading, which ran no advisory check. See the addition under "What was not checked" | #402 | #403 | fixed on 2026-12-10, after the tag |
| the reading of 2026-12-07 and after | outside scope | the post-quantum experiment (`owner hybrid`) | Superseded P-256 validators left by the migration, the forbidden-target set, and the reading of the account's modules and grants from events or a trace; all off a regular build | #373, #374, #378, #381, #382, #385 | #377, #380, #384, #386 | fixed; outside a full audit's scope |

## The findings

### AK-2026-12-08-01 (Low): the MCP fetch's address pin, held by no test

The MCP server's `pay_x402` fetch resolves a URL's host, admits only an
address that is globally routable unicast, and pins the connection to those
vetted addresses while taking no proxy from the environment, so that a name
which passes the check cannot be rebound to a private address between the check
and the connection. The filter and the pin are correct, and the earlier
reading's holes in the filter are closed (#372, below). What was missing was a
test: the filter's classification was exercised through the tool over the whole
non-routable taxonomy, but the DNS-rebinding pin and the no-proxy behaviour
were held by none. The original miss in this area happened for lack of a
regression test, so the pin without one could regress in silence. There was
no live risk, since the code is correct; it was a guard of security, lately
corrected, with no test.

**Fixed in #392 and #393.** #392 adds a test that a server given an
environment proxy fetches a global address directly and the proxy sees nothing.
#393 adds a test, behind a test-only feature that answers the resolver for one
name, that a name answered with a public address but standing in for a loopback
service is reached at the vetted address and not at the service; removing the
pin fails it. The test-only feature is in neither a regular nor a distribution
build nor the published crate, and `tests/regular_build.rs` holds its one
string absent from a regular binary, the same bar as the experiment's strings.

### The 2026-12-07 reading of this range (fixed at the audited commit)

- **The MCP fetch's filter (#372), Low, fixed in #376.** The filter that
  decides whether the fetch may reach an address was a denylist, and
  special-use ranges slipped its holes: an address in the local-use NAT64
  prefix `64:ff9b:1::/48` carrying a private, link-local or loopback IPv4
  was judged public, and so were the deprecated site-local `fec0::/10` and
  the benchmarking block `198.18.0.0/15`. No internal read was shown; the
  filter's defect was. (The well-known NAT64 prefix and 6to4 were already
  judged as the IPv4 they carry, since #367, merged before this audit's
  first reading.) It was rewritten as an allowlist
  that admits only globally routable unicast (public IPv4 and the IPv6
  `2000::/3` global-unicast block, with the documentation and protocol
  carve-outs ordered ahead of it) and judges each transition form as the IPv4
  it embeds.
- **The RPC calls' timeout (#370), Medium, fixed in #375.** The chain RPC
  and bundler calls had no request timeout, so the stdio MCP server, which
  has no Ctrl-C, could wait for good on a node that stops answering. One
  HTTP client with a timeout now serves both (`RPC_TIMEOUT_SECS`, 120
  seconds unless set).

### Not a fault: the CLI's read of `policyData` (#371, withdrawn)

Reported again, as in `audit4`, as a panic where the CLI reads an address out
of a permission's `policyData` entry shorter than expected. It is not a fault:
the CLI's ABI declares `policyData` as `bytes22[]`, a fixed-width element, so
each entry decodes as exactly 22 bytes or the permission's decode fails with an
error; the slice read is always 20 bytes. Withdrawn.

### Outside scope: the post-quantum experiment (#373, #374, #378, #381, #382, #385)

A set of findings on the `owner hybrid` migration: superseded P-256 validators
left installed, a signer scheme not covered by the forbidden-target set, the
reading of the account's installed modules and grants from events or a
transaction's trace, and the bounding of that scan against an RPC that answers
a pruned range with no logs. They are on code a regular build does not compile
(the `hybrid-experimental` feature), so they are outside a full audit's scope
by the rule; they are recorded here because the range carries them, and they
are fixed in #377, #380, #384 and #386.

## A note, not a finding: the Secure Enclave key's file point (#389)

The Secure Enclave P-256 backend writes a key file and signs inside the
enclave. The public point in the key file is not cross-checked against the
point the enclave answers for that key. This is hardening, not a fault: the
key the signer uses is the one the enclave answers, not the one in the file,
and a file whose wrapped key was exchanged is caught by the public key the
config pins. It is not a gate on the release. It is tracked in #389, with #390 open, held for a run on
Apple hardware.

### Correction, 2026-12-09: a Low, found after the report and fixed in #397

The note above is wrong in its second sentence, and what it describes is a
finding, not a note. It was found on 2026-12-08 (UTC), after this report,
when the check of #390 was run on Apple hardware, and settled on 2026-12-09.

- **What is so `[V on a device, 2026-12-08 and 2026-12-09]`:** CryptoKit
  restores a key file and reports the public key written in the file's clear
  part; it does not ask the enclave. A file whose public key was exchanged,
  the wrapped key left as written, therefore reports that other public key.
  On the hardware tested, the enclave then refuses to sign with such a file
  at all (a CryptoTokenKit error, "unable to sign digest"), for the P-256 key
  and for the ML-DSA-65 key of the experiment alike.
- **The fault:** before the fix nothing refused such a file when it was
  opened only to read its public key. The P-256 `open` had no check, and the
  comparison in the ML-DSA-65 `open` set the clear part against itself. So a
  command that reads the public key and does not sign with it would install a
  key that can never be signed for: `owner add-recovery` (a recovery key that
  does not work, found only when it is needed), and an agent's permission
  when the config has no `agentPublicKey`. `owner set-root` and
  `owner replace-recovery` were not open to it: each has the new key sign a
  fresh challenge first, unless told not to with `--no-proof-of-possession`
  or `--skip-key-check`. Account creation takes the owner's key from the
  config, not from a file.
- **Severity: Low.** It needs write access to the user's own key file, which
  is also enough to delete the key. The result is a key that cannot sign, not
  a signature under another key: nothing is moved and no mandate is exceeded.
- **#390** compared the file's point with what CryptoKit returns, which is
  the same bytes; it could not fire and was closed unmerged.
- **The fix, #397** (merged 2026-12-09 as
  `c343a74f528b1661ebb6801ef4b7988fb680cbe8`): at `open`, a key of either
  kind signs a fixed 32-byte probe, and the file is refused if the enclave
  will not sign it or, on a system that does sign, if the signature does not
  verify under the file's public key. `key evict` no longer opens the key, so
  a file that is refused can still be removed. Shown on the device: real keys
  pass the probe, an altered file of each kind is refused, and with the probe
  removed the altered file opens. The second refusal (the verification) is
  reached by no device test on that hardware.
- **The tag:** `v0.1.0-pre.2` is on `91e75dccc513be1adc3f065bcf211dfd9b944c40`,
  which does not have this fix. It is in `master` from `c343a74f`.
- `[I]` This also explains the troubleshooting row of `docs/SECURE_ENCLAVE.md`
  where a key was shown that the enclave would then not sign with: the
  enclave holds the public key to what it signs with, and CryptoKit's read of
  the file does not. That is a reading of the two runs, not something either
  showed by itself.

## What was not checked

The hardware backends were read as source and for their feature gating, but
not run on a device; the Secure Enclave and the other hardware paths were not
exercised on real hardware. The experiment tree is outside the audit by the
rule. The contracts' Foundry tests under `contracts/test` are outside the
product read-set.

### Added 2026-12-10: the advisory check was not run (#402)

This audit read `signer/Cargo.lock` as a build input on 2026-12-08: what
had moved in it since the base, each moved package as its own difference.
It did not run an advisory check on the versions the lock files pin, and no
workflow ran one. `cargo audit` on 2026-12-10, on the same lock files, found
advisories that were live at the time of the reading
`[V cargo audit 0.22.2, 2026-12-10; the advisories' own dates]`.

- **Reaches the product code: RUSTSEC-2026-0650** (`serde_json` 1.0.154,
  published 2026-12-06): a JSON text built for it passes the parser's depth
  limit and overflows the stack, and the process ends. Text from outside is
  parsed into a `Value` in the MCP server (each line of its input) and in the
  x402 code (a server's `PAYMENT-REQUIRED` header and a 402's body), and the
  `raw_value` feature the advisory needs is on in the signer's tree. Shown
  on the MCP server: with 1.0.154 one line of input ends it; with 1.0.157 the
  line is answered as one the server does not take `[V
  the_mcp_server_serves_the_agents_tools_and_no_other]`.
- **Severity: Low.** It is a crash, with no memory unsafety and no path to
  funds or custody; a registered x402 payment is returned by the reclaim as
  after any failure. The parties who can reach such a parse are the MCP
  client that already drives the signer and a server the user chose to
  call, not an unprivileged remote party.
- **Live and not reached:** RUSTSEC-2026-0649 and -0659 (`serde_json`: no
  `RawValue` read from a `Map` and no `bool` map key in our code);
  RUSTSEC-2026-0620 (`curve25519-dalek`, the AVX-512 backend: a nightly
  compiler or a build flag, and no normal dependency edge in a regular
  build).
- **Yanked from crates.io:** `pin-project-lite` 0.2.17 on 2026-12-02,
  before the reading; `serde` 1.0.229 on 2026-12-08; `ecdsa` 0.17.0 on
  2026-12-09, after it (its fix is for P-521 prehashes, and the product
  verifies P-256 with 32-byte digests only). No advisory names them.
- **The fix, #403** (merged 2026-12-10 as
  `802bc821650102b44dc79273b3d3b16981553c33`): the lock files moved to the
  fixed versions; `curve25519-dalek` 4.1.3, which the TROPIC01 backend's
  library pins and which has no fix, accepted with its reason; the
  advisory's own input in the MCP server's test; and
  `.github/workflows/advisories.yml`, which runs `cargo audit` on every
  pull request and once a week. So an advisory published after a reading
  is now seen without one.
- **The tag:** the lock files of `v0.1.0-pre.2`
  (`91e75dccc513be1adc3f065bcf211dfd9b944c40`) pin `serde_json` 1.0.154.

What this adds to the audit's rule: a lock file is read as what moved in it
since the base, and that does not see an advisory on a version that did not
move. The advisory check is a step of its own.
