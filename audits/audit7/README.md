# Audit 7: the product code since `v0.1.0-pre.3`, from `0280438` to `a81243a`, 2026-12-18

An internal audit, the seventh of its kind, and the third *full* audit under
the rule in [`audits/README.md`](../README.md#full-internal-audits): it
covers the product code at one commit by reading everything that changed
since its base. It was asked for in
[#486](https://github.com/postcryptum-research/agent-keys/issues/486), with
the release `v0.1.0-pre.4`. It is not an external audit.

- **Date:** 2026-12-18 (UTC); the report came in at 01:20, the re-read of the
  fixes was done the same day. The findings are numbered `AK-2026-12-18-01`
  to `-04`.
- **Three readings.** The range was read three times, independently and under
  different lenses: a reading of the difference, file by file against a
  checklist, which found nothing; an adversarial reading of the surfaces that
  hold value, each asked to break an invariant or name the guard that holds
  it, which found the High and the Low below; and a reading of the whole
  range from the first line with a proof of concept on a local chain, which
  found the first Medium. No single reading found all three; the report is
  their union. A fourth finding was made by the author of the first fix while
  writing it, and added to the audit by the auditing side.
- **State of the project:** test networks only; no transaction was sent to a
  network by the audit.
- **The base:** `0280438f740f317a59bc14714296afa39d99a11a`, the commit the
  tag `v0.1.0-pre.3` is on, which [`audit6`](../audit6/README.md) covers with
  its fix re-read `[V]`.
- **The audited commit:** `a81243add2d4d4fecc08cda765d7e3b18e6d2e9c`. The
  contracts in it are the ones that were deployed on the three test networks
  on 2026-12-17 from `bcc8515366bd6f62193537a0f008fc70e5c269dd`: between the
  two commits `contracts/src`, `contracts/foundry.toml` and `contracts/lib`
  have no difference `[V]`, so the audit bound to what was live.
- **The range of the fixes, re-read:** from the audited commit to
  `ff24a564f5b25996fbef04adba812822a9a32578`, `master` after the record of
  the redeploy (#500). In the product paths that difference is 25 files,
  1185 lines added and 193 removed `[V]`: the four fixes, and the record of
  the redeploy, which changes the phone's facts and the versions. The commit
  the release tag goes on is named in the release's notes
  (`docs/releases/v0.1.0-pre.4.md`); after `ff24a56` only docs have moved
  (#501, the record of the mandates' moves).

## Scope

| Part | Base | Audited head |
|---|---|---|
| The product code at `master`: everything that changed since the tagged release | `0280438f740f317a59bc14714296afa39d99a11a` | `a81243add2d4d4fecc08cda765d7e3b18e6d2e9c` |

The owed set is the product code the rule names: `contracts/src`,
`contracts/foundry.toml`, `contracts/lib`, `signer/Cargo.toml`,
`signer/Cargo.lock`, `signer/crates/hw-signer`, `signer/crates/agent-signer`,
`mobile/owner-core`, `mobile/android`, `mobile/ios`. Between the two commits
that list is 40 files, 4998 lines added and 336 removed (what
`git diff --stat` prints for those paths) `[V]`. The pull requests that
changed them, 27, are listed in the request; by file:

| File | Changed by |
|---|---|
| `contracts/src/AgentPolicy.sol`, `policy/PolicyInstall.sol`, `policy/PolicyStorage.sol` | #473: a total over a mandate's life beside its budget per period (#470) |
| `signer/crates/agent-signer/src/review.rs` (new) | #462, #463, #465, #478, #482: `permission review` and `permission spent` |
| `signer/crates/agent-signer/src/chain.rs` | #424, #426, #428, #434, #440, #441, #452, #462, #478 |
| `signer/crates/agent-signer/src/main.rs` | #424, #425, #427, #428, #436, #443, #444, #458, #462, #464 |
| `signer/crates/agent-signer/src/x402.rs`, `src/mcp.rs` | #427, #436, #462, #464: settlement asked of the token, the facilitator's answers |
| `signer/crates/agent-signer/src/abi.rs`, `src/agent.rs` | #428, #441, #462, #478 |
| `signer/crates/agent-signer/src/hybrid.rs` | #443, #447, #458: the agent's second key (what a regular build compiles of it) |
| `signer/crates/agent-signer/build.rs`, `build_commit.rs`, `tests/version.rs` | #425: `--version` names the commit |
| `signer/crates/agent-signer/tests/anvil_cli.rs`, the two fixtures, `README.md` | the pull requests above, #421, #473, #481 |
| `signer/crates/hw-signer/src/sealed.rs`, `enclave_blob.rs`, `secure_enclave.rs`, `swift/SecureEnclaveShim.swift`, two tests | #445: the hash-based seed sealed to two enclave keys |
| `signer/Cargo.lock` | #458, #481 |
| `mobile/owner-core/src/facts.rs`, `kernel.rs`, `review.rs`, `enroll.rs`, `ffi.rs`, `tests/carry.rs`, `tests/totals.rs` (new), `Cargo.toml`, the two lock files | #468, #477, #481: the bound a window sets, totals encoded and reviewed, the redeploy of 2026-12-17 |
| `mobile/android/...` (3 files), `mobile/ios/...` (2 files) | #481, #485: versions and the records of the runs |

Outside by the rule: `experimental/`, and the code that compiles only with
the feature `hybrid-experimental` (parts of #443, #445 and #458).

## Method

Each file of the list was read at the audited commit by the three readings
described above; the reading of the difference kept a checklist per file and
covered all 34 code files of the list (the rest are build inputs and the
phones' pages). The contracts were read from the first line and not as a
difference only: the policy is a new generation in one respect (every charge
path also counts against a total, the install has a twenty-one-word form,
and a carry asks a predecessor for two more views), which the request named
as a reason to read further. The reading of the whole range ran the suites
at the audited commit, on Linux: the contracts' Foundry suite (7157 passed,
0 failed, 128 skipped by their own conditions), the CLI's fixtures against
the build, the phone's core (111, and 117 with `ffi,test-chains`), the
signer's tests (71 plain, 112 with `insecure-software-keys,mcp-test-resolver`),
`hw-signer` (9, 4 with `seal`, 7 with `mldsa65`), clippy on both workspaces,
and `cargo audit --deny yanked` on every lock file (no vulnerability, no
yanked version); and it reproduced its finding on a local chain with the
real binary and the deployed policy's code. Two of the readings read the
deployed policy's code from Base Sepolia and Arc testnet and found its hash
equal to the audited build (`0xd71d4d32001a03d77cadbb3884419a03584b92666f6d0ff9182114665cd584a2`,
22745 bytes); Sepolia's public endpoints did not answer that reading, and the
hash was not assumed from the other two.

## Verdict

**No Critical. 1 High, 2 Medium, 1 Low; all four fixed, re-read and
deployed.** The two Medium are in what `permission spent` reports to the
owner, not in what the chain enforces; the Low is the symmetry of a list of
proof breaks. The High is pre-existing: a rule that bounds what a mandate
may name was held by the CLI alone, which runs on the host this project
treats as untrusted, and one path it did not hold at all. Nothing in the
range opens a path to funds that a bundler, an x402 server or the agent could
take past the mandate's budget on chain. The findings are numbered in the
order of the report.

This is a statement about the source at `a81243ad` and, for the findings,
about their fixes at `ff24a56`.

## The findings

### AK-2026-12-18-01 (Medium): `permission spent` did not read an operation delivered through `handleAggregatedOps`, and took it for no charge

[#492](https://github.com/postcryptum-research/agent-keys/issues/492), fixed
in [#496](https://github.com/postcryptum-research/agent-keys/pull/496). Found
by the reading of the whole range, with a proof of concept on a local chain.

`permission spent` and `permission review` read the agent's operations from
the EntryPoint's events and decoded the transaction that carried each one as
`handleOps` only. An operation that reached the EntryPoint through
`handleAggregatedOps` with the zero aggregator, which EntryPoint v0.7 accepts
for an account without one and which an ordinary bundler may send, stayed
unread; `review` refused to write a proposal then, but `spent` did not check
the unread count: a token that only such operations had charged in the window
showed as `spent 0`, and `--alert-at` did not alert. So a bundler could
silence the owner's monitoring of the operations it delivered without
changing an operation or a signature.

**No funds were at risk.** The policy's counts on chain were right; the
report of them was not.

**The fix:** one reader of a carrying transaction, `handleOps` or
`handleAggregatedOps` with every group, shared by `spent`, `review` and
`permission show --installed`; the event matched to its operation by the
operation's hash, which binds sender, nonce and calldata; and an operation
that is not read is never taken for no charge: the count is written
`spent up to` with the policy's own, `--alert-at` goes by it, and a `not read:`
line names the operations by their transactions. Two tests on the local
chain, failing on the code before the fix
(`an_operation_through_handle_aggregated_ops_is_read` among them) `[V]`.

### AK-2026-12-18-02 (Low): no proof break for the booking of the native total

[#493](https://github.com/postcryptum-research/agent-keys/issues/493), fixed
in [#494](https://github.com/postcryptum-research/agent-keys/pull/494). Found
by the adversarial reading, in its look at whether the tests are vacuous.

`scripts/kontrol-break.py` breaks each proved rule once and expects its proof
to fail. The token total had a break for a short booking; the native total
had only the off-by-one of its check. The proof itself,
`BudgetProof.check_total_native_twoPeriods`, is not vacuous: a short booking
fails its assertion. What was missing was the entry that shows it.

**The fix:** the break `native-total-booked-short`; the `kontrol` workflow run
on it showed the proof failing at the assertion meant `[V]`. No contract
changed.

### AK-2026-12-18-03 (High): a mandate could name the account's own validator, with a module's hook, as its target

[#502](https://github.com/postcryptum-research/agent-keys/issues/502), fixed
in [#495](https://github.com/postcryptum-research/agent-keys/pull/495). Found
by the adversarial reading, under the lens of a compromised host; confirmed
by the auditing side on the code as High, with the two-call path read
through `execute`. Pre-existing: the rule's code did not change in the range.
Its detail stayed out of public text until the fix was merged and re-read;
the issue was filed with this record.

`PolicyRules.targetAllowed` refused as a target the account, Permit2, a
venue's place and the policy; `PolicyInstall` added the EntryPoint. The
account's own modules were refused by the CLI alone (`forbidden_target`), and
a module's `onInstall(bytes)` and `onUninstall(bytes)`, which a module keys on
`msg.sender`, the account, were refused by nothing. A mandate prepared outside
the CLI could name the account's root validator with those selectors; the
policy installed it, and the owner app showed the rows as ordinary `Allow`
entries. Under such a mandate the agent's key could have made the root
validator take a new key: the account's.

**The fix** holds the rule where the project's threat model puts it, on
chain and on the phone: `targetAllowed` refuses the two hook selectors on
any target, at install and again in validation; `PolicyInstall` reads the
account's `validationConfig` for each allow-list target and each venue's
place and spender and refuses a validator the account holds, and an account
that does not answer the read gets no mandate (`UnreadValidators`); the
policy's judge of a venue's call refuses the hooks; the CLI refuses the hooks
before anything is signed; the owner app refuses the hooks and the project's
validators, recovery validators and signers as targets and signs no such
install (core 0.3.14, apps 0.4.13). Five contract tests, the owner app's
install test and the CLI guard's test hold it; the re-read broke the
contract's refusal again and saw two of the tests fail `[V]`. What stays, by
design and said in `docs/CONTRACTS.md`: a validator installed after the
mandate is not seen by the install-time read; the owner app's list of the
project's validators covers it on the phone.

**Deployed:** the test networks carry the rule since 2026-12-18 06:57 UTC,
`AgentPolicy` `0x1fCc37F0227046d939cccb04D7Fb89C1774603B4` and
`PolicyInstall` `0xdaf2F1FE1793A7c551F09dCe6b9731A99c90913b`, built from
`a6315cf4c74c4d297c589c1c4ceb3a4ce9e37495`; the auditing side and this
record's writer each read the code back and found it equal to the build
(`0xd5db1d6ce1ad43fef4de69de6074a064a8f2e53c216c3f23994acde5a11a2f73`,
22858 bytes; the install code
`0xebe861d243cb28b93e777f068b2fc0d9538e46f2fd453b237f3fecdb0047fad2`,
17628 bytes) `[V]`. Every test mandate was moved onto it the same day
([#500](https://github.com/postcryptum-research/agent-keys/pull/500),
[#501](https://github.com/postcryptum-research/agent-keys/pull/501)).

### AK-2026-12-18-04 (Medium): after a rotation inside the window, `permission spent` showed a carried count as 0

[#497](https://github.com/postcryptum-research/agent-keys/issues/497), fixed
in [#498](https://github.com/postcryptum-research/agent-keys/pull/498). Found
by the author of the first fix while writing it; added to the audit by the
auditing side and rated Medium with the first.

Under a budget per period the command took a token's count as the current
window's only when an operation of this permission, in this window, had
charged the token. A permission rotated to a new id inside the window starts
from the count of the one it continues, and no operation of the new id had
charged yet: `spent 0`, and `--alert-at` silent; after a rotation that changes
the native token's face, so for every token.

**No funds were at risk.** The policy's counts on chain were right.

**The fix:** the command asks whether the installation began in the current
window (the policy's state in the block before the window, then the install
in the policy's logs of the window's blocks) and asks the installation it
continues which window each count is of, through the view the policy itself
asks at install; a count carried inside its window is shown and alerted on,
one carried from an earlier window is nothing spent in this one, and what
cannot be read is written `spent up to` with a `carried:` line. One test on
the local chain, `a_carried_count_is_shown_in_the_window_it_is_of`, failing on
the code before the fix, with nine deliberate breaks of the fix each caught;
the older tests of the carry (`a_rotation_carries_the_spent_amounts`,
`a_failure_to_ask_the_predecessor_stops_the_rotation`) and of a node that
dropped its blocks still pass `[V]`.

## What was read, file by file

| What | Result |
|---|---|
| `AgentPolicy.sol`, `PolicyInstall.sol`, `PolicyStorage.sol` (#473) | the total over a mandate's life: every charge path counts against it (`_tokenSpent`, the native block of `checkUserOpPolicy`), the twenty-one-word install form, the carry's two predecessor views; the four `check_total_*` proofs and their breaks. **The High above is in `PolicyRules.sol` and `PolicyInstall.sol`**, in code the range did not change |
| `review.rs`, `chain.rs`, `abi.rs`, `main.rs` (agent-signer) | `permission review` and `permission spent`: **the two Medium above are here.** Otherwise: the bound `validUntil` sets on a window, shares below 1%, a node that dropped old blocks, `permission show --installed` reading an install back from the chain, `account status` and `owner status` |
| `x402.rs`, `mcp.rs` | whether a payment took place is asked of the token, not taken from the server (#427); a facilitator short of gas said so (#464); a refused signature attributed to the settlement (#436) |
| `hybrid.rs`, `sealed.rs`, `enclave_blob.rs`, `secure_enclave.rs`, the Swift shim | the agent's second key in the chip by default, the hash-based seed sealed to a P-256 and an ML-KEM-768 key, the warning for a seed sealed to P-256 alone; what a regular build compiles of it |
| `build.rs`, `build_commit.rs`, `tests/version.rs` | `--version` names the commit the binary was built from |
| `facts.rs`, `kernel.rs`, `review.rs` (owner-core), `tests/totals.rs`, `tests/carry.rs` | totals encoded and reviewed on the phone, the policies that take them, a superseded policy as a predecessor of a carry under its code hash |
| the lock files | `cargo audit --deny yanked`: nothing |
| the phones' build files and pages | versions 0.4.12 and the records of the runs; no code |
| the deployed policy of 2026-12-17 | code hash equal to the audited build on Base Sepolia and Arc testnet; Sepolia not read (see "What was not checked") |

## What was not checked

- The hash of the deployed policy on Sepolia at the audited commit: the
  public endpoints did not answer the reading. The redeploy of 2026-12-18
  was read back on all three networks, Sepolia included.
- The Secure Enclave paths of #445 were read as source; the device tests were
  run by their author on Apple hardware. A physical TPM, Windows and the
  phones were not run by the audit.
- The signer's `tpm` feature did not build in the reading's environment (no
  `tss2-sys`); a limit of the environment, not a result about the code.
- The 128 Foundry tests that skip themselves without a fork or a device. The
  `kontrol` proofs were not run by the audit itself; the workflow's run on
  #494 is the one cited above.
- The experiment tree and the feature-gated hybrid code, outside the product
  read-set by the rule.

`[V]` marks what was checked again, at the commits named, when this record
was written, apart from the audit's own reading.
