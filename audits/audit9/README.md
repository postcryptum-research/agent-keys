# Audit 9: the product code since the eighth audit, from `b32a7b6` to `0ba3ef6`, 2026-12-28

An internal audit, the ninth of its kind, and the fifth *full* audit under
the rule in [`audits/README.md`](../README.md#full-internal-audits): it
covers the product code at one commit by reading everything that changed
since its base. It was asked for in
[#747](https://github.com/postcryptum-research/agent-keys/issues/747), with
the release `v0.1.0-pre.6`. It is not an external audit.

- **Date:** 2026-12-28 (UTC); the request was opened at 12:19, the report
  came in at about 12:50 and was filed at about 13:05. The fixes were
  made as one set the same day
  ([#749](https://github.com/postcryptum-research/agent-keys/pull/749)); the
  auditing side re-read them at the pull request's head,
  `d24958f102ecdaa63757596e301fe600fd8f8b37` (one commit on the audited
  one), and closed the three, by its reading of the code and not of this
  record. The pull request was merged as
  `725a3f89bb377ca7fefb5a1ca3abe151b6ae1f55`; between the re-read head and
  that merge, `master` had taken #751 (one sentence of an error message of
  `order sell`, with its test), #744 and #754 (outside the product paths).
  On 2026-12-30 the auditing side added a supplementary reading, of the
  signer's lock file against the advisory database at the fix merge (below:
  four advisories of dependencies, each Low, the verdict unchanged), and
  its reading of this range ended with it. The findings are numbered
  `AK9-01` to `AK9-03`, in the order of the report.
- **One reading, in ten parts.** The range was read by one auditing side as
  ten readings of the surfaces that hold or move value, each asked to
  exhibit an input that satisfies the policy and still pays, moves or passes
  it, and each verified against by a second pass before it was kept; what
  remained was then read again by the auditing side itself at the audited
  commit, the clean verdicts of the dangerous surfaces included. The report
  is the union; two of the six raw entries were refuted and two were one
  finding seen from two surfaces, which left three.
- **State of the project:** test networks only; no transaction was sent to a
  network by the audit.
- **The base:** `b32a7b6356d26db4629881d1c08b6a23624866d9`, the commit the
  tag `v0.1.0-pre.5` is on, covered by [`audit8`](../audit8/README.md) with
  its fixes re-read (audit8 read to `3a438ce6` and re-read the fixes to
  `e43ff74d`; the tag's commit is `e43ff74d` with the release's notes).
- **The audited commit:** `0ba3ef65007867cf671758f006f627e4bc05fd4f`,
  `master` at the request, the merge of #746. In the product paths it is
  the tree of `94e689fbc0f34086bd5f6d2e8340afbe0f5f8c25`, the end the plan
  (#675) named: the two merges after it touch the examples' packages and
  the docs. The contracts in it are not the ones live on the five test
  networks, which are of 2026-12-24 from `e43ff74d` (audit8's fixes): every
  contract's bytecode differs, by the changes of the range in eleven files
  of `contracts/src` and by the compiler's mode (#734), which recompiles
  all of them. The range's contracts were run live once, on Arc testnet on
  2026-12-28 from `1bbeadf143ba06240fc92db7a8fd2f30ec7c1423` (#746), a
  commit of the range after which `contracts/src`, `contracts/foundry.toml`
  and `contracts/lib` did not change; that is the one difference from the
  rule's "after a redeploy", said in the request. The redeploy of all five
  networks comes after the channels' range (#752) and its audit, and the
  release `v0.1.0-pre.6` is made on what the networks then carry: the
  order agreed in #747 on 2026-12-28.
- **The range of the fixes, re-read:** from the audited commit to
  `725a3f89bb377ca7fefb5a1ca3abe151b6ae1f55`, `master` after #749. In the
  product paths that difference is five files, 23 lines added and 7
  removed `[V]`: #749's comment in `JobEscrowDecoder.sol` (6 lines), two
  lines of the phone's review (`review.rs`) and their test (`jobs.rs`), and
  #751's one sentence of an error message in `order.rs` with 14 lines of
  its test in `anvil_cli.rs`, which the auditing side did not read: the
  wording of a refusal, no decision. The commit the release tag goes on is
  named in the release's notes (`docs/releases/v0.1.0-pre.6.md`) when the
  release is made.

## Scope

| Part | Base | Audited head |
|---|---|---|
| The product code at `master`: everything that changed since the commit `v0.1.0-pre.5` is on | `b32a7b6356d26db4629881d1c08b6a23624866d9` | `0ba3ef65007867cf671758f006f627e4bc05fd4f` |

The owed set is the product code the rule names: `contracts/src`,
`contracts/foundry.toml`, `contracts/lib`, `signer/Cargo.toml`,
`signer/Cargo.lock`, `signer/crates/hw-signer`, `signer/crates/agent-signer`,
`mobile/owner-core`, `mobile/android`, `mobile/ios`. Between the two commits
that list is 72 files, 26219 lines added and 9406 removed (what
`git diff --stat` prints for those paths) `[V]`; 14842 of the added and
8458 of the removed lines are the CLI's local-chain test file
(`tests/anvil_cli.rs`, whose tests grew and were moved about), and the
generated fixtures of the contracts' code (`chain-code.json`,
`trading-code.json`, `erc8004-code.json`), which CI holds to the build,
changed in 58 lines. Forty-nine pull requests changed the paths `[V]`;
by file:

| File | Changed by |
|---|---|
| `contracts/src/AgentPolicy.sol`, `policy/PolicyRecords.sol`, `policy/IAgentPolicy.sol` | #726: the policy announces a payment and an order where it books them, and refuses a guard without code; #727: a venue call that names no amount is paid from the operation's own approval; #728: a venue's refund returns to the budget (`venueReclaim`, `venuePaid`); #732: fewer storage reads in validation |
| `contracts/src/policy/PolicyLedger.sol`, `PolicyInstall.sol`, `PolicyRules.sol`, `PolicyStorage.sol`, `PolicyViews.sol` | #727, #728, #732 |
| `contracts/src/venues/JobEscrowDecoder.sol` (new), `IVenueRefund.sol` (new), `VenueCalls.sol` | #704: a venue decoder for work paid through an ERC-8183 job escrow; #727; #728 |
| `contracts/foundry.toml` | #734: the contracts and the deploy scripts compiled through solc's IR, the tests in the direct pipeline, joined by `test/Deployed.sol` |
| `signer/crates/agent-signer/src/chain.rs`, `main.rs`, `agent.rs`, `abi.rs` | #619 to #734, thirty pull requests: `permission read` with no config (#692, #694, #699), the account in ERC-8004's registries (#696, #697), the `job` commands (#711), the refund's reading (#728), an operation the native budget does not cover refused before the key signs (#622), a public key held to the curve and the agent's key refused as root or owner (#646, #652, #654), a config value by position refused (#687), the one-second period refused (#628), the removal that reads the mandate's venues from its install (#619), the rotation's review with `--from-block` (#620) |
| `signer/crates/agent-signer/src/x402.rs`, `mcp.rs`, `payments.rs` (new), `offer_receipt.rs` (new) | #677: x402's payment identifier; #678: the seller's signed offer and receipt; #681: `x402 payments` from the chain; #684: `x402 quote`, several sellers in one rotation; #686, #689: the record's error text, a registration whose operation failed; #701; #726 |
| `signer/crates/agent-signer/src/identity.rs` (new), `read.rs` (new), `review.rs`, `job.rs` (new), `order.rs`, `phone.rs`, `recovery.rs` | #696, #697, #699: ERC-8004; #692, #694, #699: the read with no config; #711, #728: jobs; #691: the CoW Swap appData document; #624, #626: `--phone-host` on local addresses alone; #646 |
| `signer/crates/agent-signer/tests/anvil_cli.rs`, `tests/usage.rs`, the fixtures (7 files) | the pull requests above, #631, #633, #643, #650, #651, #655, #660, #661, #688, #690, #700 |
| `signer/Cargo.lock`, `signer/crates/agent-signer/Cargo.toml`, `README.md` | #731: the QR package without its image renderers (`owner-core` 0.4.1 to 0.4.3; `bytemuck`, `byteorder-lite`, `image`, `moxcms`, `pxfm` gone; nothing added); #625, #629, #630, #691 |
| `mobile/owner-core/src/review.rs`, `facts.rs`, `kernel.rs`, `app_data.rs` (new), `request.rs`, `lib.rs`, `build.rs` | #720: the review of a mandate for work paid through a job escrow; #727, #728: what a job's charge and refund mean; #691: the document behind a CoW Swap venue's appData, held to its hash; #628; #692; #711; #734 |
| `mobile/owner-core/tests/*` (6 files: `jobs.rs`, `app_data.rs` new), `Cargo.toml`, the lock files, `fuzz/*` (the `app_data` target and its five seeds), the scanners' reason files | the pull requests above; #742 |
| `mobile/android/...` (4 files), `mobile/ios/...` (2 files) | #630: apps 0.4.26, core 0.4.2; #691: apps 0.4.27, core 0.4.3; #632, #740 (the Gradle wrapper's jar removed, a step in the README) |

No pin under `contracts/lib` moved, and nothing in `signer/crates/hw-signer`
changed `[V]`. Outside the owed set by the rule: `experimental/`, and the
code that compiles only with the experiment's feature (`hybrid-experimental`:
in this range, test code in `anvil_cli.rs` alone). The accounting model
(`verification/accounting`, #729, #741) is outside the paths and inside what
the policy is held to; its replay found that the contract refuses a payment
from an approval of zero where the model accepted one, and the model was
corrected to the contract (#741, D9), which the audit then read as one of its
surfaces.

## Method

The reading took the surfaces that hold or move value in turn and asked each
of ten readers to exhibit a break: a payment from an approval of zero
(`_paidByApproval`, D9 of the model); a refund across a period's end, a
rotation and a native face (`venueReclaim`, `_giveBack`, `venuePaid`); the
allow-list entry that says whether its target has a limit (#732); what the
tool takes from a seller's answer (`x402.rs`, `offer_receipt.rs`) and from a
node's (`chain.rs`, `read.rs`, `identity.rs`) against what it checks on the
chain or the mandate; the decoder of ERC-8183 jobs; the conservation of value
in `venueReclaim` (the credit is the account's real growth in balance, capped
at the recorded sum); the lifetime of an allowance across an operation; the
join of the deployed code compiled through the IR with the tests compiled
without it (#734), and the CI and release path that holds it. Each break
raised was then read against by a second pass before it was kept, and every
finding and every clean verdict on a dangerous surface was read again by the
auditing side at `0ba3ef65`. The readings used the repository's own tests and
checks as written; the audit ran no transaction on a network.

The fixes (#749) were tested as they were made: the new
`scripts/deployed-code-test.py` (19 cases, 6 of which fail against the script
as it was), the guard's two readings over the real `contracts/test/*.sol` and
the two deploy scripts (nothing flagged; the scripts carry 18 and 1 of ours,
as before), the phone core's `tests/jobs.rs` (6 passed). CI on the pull
request's head ran its 69 checks green, the Kontrol proofs and their 39
breaks among them, since a contract's comment changed; at the merge, run
52351045125 of `ci`: nine jobs passed and `source-record` skipped, as it is
before the first tag that fixes versions `[V]`.

## Verdict

**No Critical, no High, no Medium. 2 Low and 1 nit in the report; all three
fixed and re-read. The supplementary reading of the lock file found four
advisories of dependencies, each Low: one pin had moved before it (#757),
one moves in #769, and two stay accepted with their reasons.** Nothing in the range opens a path by which a venue, a
seller, a node or the agent could take funds past the mandate's budget on
chain, and none of the three findings is in what the contracts, the tool or
the phone decide: one is a check in CI that read one spelling of a form and
not its others (AK9-01), one is the emphasis of two rows of the phone's
review, which said more than the chain binds while a plain row beside them
said the rest (AK9-02), and one is a comment (AK9-03). The paths the request
asked to be read hardest held, each tried for a break: the approval of zero
is refused by the contract (the direction the model took in D9); a stale
reclaim across a period's end cannot revive spent budget, since the
per-period counter is reset on the turn before the budget check and the
native face's counter advances with every operation; the limit flag of
#732 is read on every path that needs it; a seller's or a node's answer is
taken only where the chain or the mandate is checked beside it; an
allowance a payment opens is closed before validation ends.

This is a statement about the source at `0ba3ef65` and, for the findings,
about their fixes at `d24958f1`. The findings were tracked on the request
issue (#747) and fixed in one pull request (#749).

## The findings

### AK9-01 (Low): the check that the tests run the deployed code read `new X(` with one space only

Fixed in [#749](https://github.com/postcryptum-research/agent-keys/pull/749),
merged as `725a3f89bb377ca7fefb5a1ca3abe151b6ae1f55`. Found by two of the ten readings independently (the
join of the two compiler modes, and the CI and release path).

Since #734 the deployed code is compiled through solc's IR and the tests
without it, so a test that writes `new X(` for one of our contracts runs code
no chain has; `scripts/deployed-code.py --check` in CI reads every test file
for that form and fails on it (`made_otherwise`). It read `\bnew (\w+)`: one
ASCII space. A test that wrote `new  X(`, `new\tX(`, or wrapped the name onto
the next line passed unread. The carry check of the deploy scripts, which
holds that `Deploy.s.sol` sends the build's code, read `type(X).creationCode`
with no whitespace at all, while the test-side reading of the same form took
`\s*`. No test in the repository used such a spelling; the guard is a layer
of CI, not of the chain, and an evasion needs a developer to write it. Low.

**The fix:** both forms read any whitespace between their tokens
(`\bnew\s+(\w+)\s*(?:\{[^}]*\}\s*)?\(`, and the carry's pattern as the
constant `CARRIES` the check uses). `scripts/deployed-code-test.py` holds
nineteen cases: nine flagged (one space, two, a tab, a wrapped name, a salt,
a spaced salt, `creationCode`, a spaced `runtimeCode`, a wrapped `type`),
six not (through `Deployed.sol`, a stranger's contract, a comment, a word
that ends in `new`, the script comparison test's `creationCode`, which it
may take, and its `new`, which it may not), four of the carry. Six fail
against the script as it was. CI runs it beside the other script tests.

### AK9-02 (Low): the bold rows of a job venue on the phone said more than the chain binds

Fixed in [#749](https://github.com/postcryptum-research/agent-keys/pull/749),
merged as `725a3f89bb377ca7fefb5a1ca3abe151b6ae1f55`. Found by the reading of the ERC-8183 decoder against
the phone's review.

For a venue of jobs paid through an escrow (#704, #720) the review shows one
bold row per provider, "May hire", and one per evaluator, "Judges the work";
the first said "jobs can pay it up to the whole budget", the second "on its
word a job is paid, or the money comes back". `JobEscrowDecoder` holds the
two lists when a job is opened (`createJob`), and at `fund` the job's
provider and evaluator are those of its opening: a job the owner's key
opened, or one of an earlier mandate with other lists, is funded like any
other until it ends. The plain row "Earlier jobs" said exactly that, three
rows below; the bold rows implied a binding at every funding that the chain
does not make. What the phone signs or refuses did not change. Low.

**The fix:** the bold rows say "a job the agent opens under this mandate
can name it, and pay it up to the whole budget" and "a job opened under this
mandate is paid on its word, or the money comes back"; the test
`a_mandate_for_jobs_is_shown_with_everyone_it_pays_or_trusts`
(`mobile/owner-core/tests/jobs.rs`) asserts the lines, and the table in
`docs/JOB_ESCROW.md` follows.

### AK9-03 (nit): the decoder's comment did not name the token among what a new code of the escrow may change

Fixed in [#749](https://github.com/postcryptum-research/agent-keys/pull/749),
merged as `725a3f89bb377ca7fefb5a1ca3abe151b6ae1f55`.

The NatSpec of `JobEscrowDecoder` ("What the rules do not hold") says the
escrow is a proxy whose admin can change its code, and what is in escrow is
then at stake. It did not say that the token the escrow pays in goes with
that: the decoder's `token` is what the escrow answered when the decoder was
made, and a new code of the escrow need not keep it. A comment only; the
decoder's rule (the budget has counted what is in escrow) is unchanged.

**The fix:** the sentence, in the NatSpec and in `docs/CONTRACTS.md`. The
bytecode does not change (`bytecode_hash = "none"`, `cbor_metadata = false`),
which CI's fixtures check holds.

## What the reading refuted

- `contracts/test/SenderStorage.t.sol`, three tests of transient storage
  that run the direct pipeline's code of the contract: raised as a
  divergence between the deployed code and the tested one; refuted, since
  transient storage cannot be read from the IR build by the test tool, the
  behaviour is the same in both, and the five slot-isolation tests of the
  same file do not reach the reader at all. A limit of the tool, recorded.
- The strictness of the carry pattern (`deployed-code.py`, line 77) as a
  cause of a divergence on its own: refuted; it is the asymmetry AK9-01's
  fix removes, not a separate finding.

## The supplementary reading: the signer's lock file against the advisory database

On 2026-12-30 the auditing side filed a `cargo audit` of `signer/Cargo.lock`
at the fix merge as a step of its own: none of the pins below moved in the
range, so a reading of the difference does not reach an advisory on an
unmoved pin, and only a scan of the lock against the database does. Four
advisories resolve; each was assessed for whether the affected code is
reached, and each is Low. The verdict above is unchanged. The state on
`master` at this record `[V 2026-12-30]`:

| Advisory | Pin at the fix merge | The reading | On `master` |
|---|---|---|---|
| RUSTSEC-2026-0729 and RUSTSEC-2026-0730: `tiny_http` 0.12.0, a CR or LF in a header value, and request smuggling through `Transfer-Encoding`; fixed in 0.12.2 | 0.12.0 | the only use is the one-shot phone session (`phone.rs`): the response header is a constant, no request value is copied into a header, the session's MAC is verified and never reflected; the link (`adb reverse`, the local network) has no intermediary that reads a body's length differently, and a request without a valid MAC is refused. No money or signature path. Recommended: 0.12.2 or later | 0.12.2 since #757 (2026-12-29), the fix of #756 in the same session code |
| RUSTSEC-2026-0620: `curve25519-dalek` 4.1.3, a scalar multiplication bug of the AVX-512 backend; fixed in 4.1.4 and 5.1.0 | 4.1.3 beside 5.1.0 | the crate is in the X25519 path of the TROPIC01 backend; the defect is of a backend nothing in the tree selects (no `curve25519_dalek_backend` cfg, no `rustflags`), so a stable build compiles the serial one. Recommended: 4.1.4 or later | accepted in `signer/.cargo/audit.toml` and `signer/osv-scanner.toml` with that reason since 2026-12-10 (#402), when 4.x had no fix; 4.1.4 came out on 2026-12-26, and #769 moves the pin to it under `x25519-dalek` 2, which the TROPIC01 library pins, with the acceptance gone from both files. #769 also adds a weekly step that says when a fix for an accepted advisory comes within reach, which the standing scan cannot: an accepted advisory is silent in it |
| RUSTSEC-2026-0387: `crypto-bigint` 0.5.5, timing variability in operations meant to be constant-time; fixed in 0.7.6 | 0.5.5 beside 0.7.10 | reached through `elliptic-curve` 0.13 and `rfc6979` in the secp256k1 path of `alloy`; a local signing tool gives no remote timing oracle, and the fix is a major step the RustCrypto stack has to take first. Track | accepted in the two files with that reason since 2026-11-19 (#16); our own P-256 code is on `crypto-bigint` 0.7, and the secp256k1 key the old one touches is the gas wallet's, a hot key for gas alone |
| RUSTSEC-2023-0071: `rsa` 0.10.0-rc.19, the Marvin timing side channel | 0.10.0-rc.19 | pulled by the `yubikey` crate only; the backend opens P-256 slots and never decrypts with RSA. Informational | accepted in the two files with that reason since 2026-11-03 |

The reading recommended a standing `cargo audit` step in CI. It is
`.github/workflows/advisories.yml` (#402): `cargo audit --deny yanked` over
the Rust lock files on every pull request, once a week and by hand, with
the accepted advisories and their reasons in `signer/.cargo/audit.toml`,
and the same list in `signer/osv-scanner.toml` for the Scorecard's check
(#737).

## What was read, file by file

| What | Result |
|---|---|
| `AgentPolicy.sol`, `PolicyRecords.sol`, `PolicyLedger.sol`, `PolicyInstall.sol`, `PolicyRules.sol`, `PolicyStorage.sol`, `PolicyViews.sol`, `IAgentPolicy.sol` | the payment from the operation's own approval (#727) and the approval of zero; the refund that returns to the budget (#728) across a period's end, a rotation and a native face; the announcements (#726); the limit flag (#732): clean |
| `JobEscrowDecoder.sol` (new), `IVenueRefund.sol`, `VenueCalls.sol` | the calls of a job judged as designed; **AK9-02's origin and AK9-03 are here** (what the phone says of the lists, and the comment) |
| `foundry.toml`, `test/Deployed.sol`, `scripts/deployed-code.py` (read for the join, outside the owed set) | the join of the two compiler modes; **AK9-01 is here**; the `SenderStorage` candidate refuted |
| `x402.rs`, `offer_receipt.rs`, `payments.rs`, `mcp.rs` | what is taken from a seller's answer against what the chain and the mandate are checked for: clean |
| `chain.rs`, `read.rs`, `identity.rs`, `main.rs`, `agent.rs`, `abi.rs`, `job.rs`, the rest of `agent-signer/src` | what is taken from a node's answer, the rotation and the native face, the refusals before the key signs: clean |
| `review.rs`, `facts.rs`, `kernel.rs`, `app_data.rs`, the tests (owner-core) | the review of a job mandate and of a CoW appData document: **AK9-02 is here**; the rest as designed |
| `MainActivity.kt`, `build.gradle.kts`, the READMEs, `project.yml` | the versions and the records; the wrapper's jar removed |
| the lock files, the scanners' reason files | `owner-core` 0.4.1 to 0.4.3 and five packages gone with the QR renderers (#731); the reasons of #742 |

## What was not checked

- The Foundry tests that skip themselves without a fork or a device, and the
  Kontrol and Halmos proofs, which the reading did not run itself; CI's runs
  on the range's pull requests are the ones relied on: `kontrol` and `halmos`
  green on the heads of #726, #727, #728, #732 and #734 `[V]`.
- Physical TPM, Secure Enclave, YubiKey, Android and iOS: read as source and
  run by their authors on hardware; the audit ran none.
- Live networks, bundlers, sellers, Circle's API, DNS: the reading used the
  repository's tests and local stand-ins. The trial on Arc testnet (#746) was
  the project's, before the audit, and is recorded on the deployments page.
- The remainder of third-party `contracts/lib`, unchanged in the range.
- The experiment tree and the feature-gated hybrid code, outside the product
  read-set by the rule.

## The deployment

No contract of the audited commit is on a network as an instance of record.
The instances of record on the five test networks are of 2026-12-24, from
`e43ff74dccabb8be9e9c46a72bed673f30c915d6` (audit8's fixes); the range's
contracts were deployed once on Arc testnet as a trial, on 2026-12-28 from
`1bbeadf143ba06240fc92db7a8fd2f30ec7c1423`, with the policy at
`0x21DD7663E60edbf40d8EE6C7c0f77F821F8174f3` and `JobEscrowDecoder` at
`0x63C043e2C40E708a92277c080E86Bdd327fa5596`, and fifteen operations were
run against them: jobs opened, paid, one refunded with its charge returned to
the budget, an x402 payment settled
([`DEPLOYMENTS.md`, "A trial of the source after `v0.1.0-pre.5`"](../../docs/DEPLOYMENTS.md#a-trial-of-the-source-after-v010-pre5-2026-12-28)).
Between that commit and the audited one no file of `contracts/src`,
`contracts/foundry.toml` or `contracts/lib` changed `[V]`, and the fixes
change a comment, so the trial ran the code the audit read; the release adds
the channels (#752) and what the next range holds. The redeploy of the five
networks comes after that range and its audit, and the release is tagged on
what the networks then carry (#675; the order of #747); the deployments page
records it when it is done.
