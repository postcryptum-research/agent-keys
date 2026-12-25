# Audit 8: the product code since the seventh audit, from `a81243a` to `3a438ce`, 2026-12-23

An internal audit, the eighth of its kind, and the fourth *full* audit under
the rule in [`audits/README.md`](../README.md#full-internal-audits): it
covers the product code at one commit by reading everything that changed
since its base. It was asked for in
[#566](https://github.com/postcryptum-research/agent-keys/issues/566), with
the release `v0.1.0-pre.5`. It is not an external audit.

- **Date:** 2026-12-23 (UTC); the report came in at about 17:00. The fixes were
  merged on 2026-12-23 and 2026-12-24; the auditing side re-read them on
  2026-12-24 at `ff529d8c8b429a17b8d23438e13888362bc54e74` (fifteen closed,
  two closed in part, AK8-03 and AK8-17, with a note on AK8-01 and one on
  AK8-10), the follow-ups of that re-read were merged the same day, and the
  auditing side re-read them at `e43ff74dccabb8be9e9c46a72bed673f30c915d6`
  and closed the four: all seventeen closed at that commit, by its
  reading of the code and not of this record. The findings are numbered
  `AK8-01` to `AK8-17`.
- **Three readings.** The range was read three times, independently and under
  different lenses: an adversarial reading of the surfaces that hold value,
  each asked to break an invariant or name the guard that holds it, which
  found the High and two of the Low (AK8-01, AK8-16, AK8-17) and refuted
  three candidates; an independent re-review of the whole difference and the
  code around it, in seven sub-readings, at the head of the range's last pull
  request's branch (`874344e532c8395af66622608fc510dc5b9f0b71`, #563 before
  its merge, without the two pull requests merged to `master` meanwhile,
  #564 and #565), published as
  [#567](https://github.com/postcryptum-research/agent-keys/pull/567) with
  a numbering of its own and kept whole beside this record as
  [`re-review.md`](re-review.md), which found the High and thirteen more; and a
  reading of the whole range from the first line with a proof of concept on
  a local chain, with the real binary and real P-256 keys, which found
  AK8-02. No single reading found all seventeen; the report is their union.
  The auditing side checked AK8-01, AK8-02, AK8-05, AK8-16 and AK8-17 by
  hand at the audited commit, and read the difference from `874344e` to the
  audited commit to carry the re-review's findings to the end of the range:
  none of them was fixed by the two pull requests it did not see.
- **State of the project:** test networks only; no transaction was sent to a
  network by the audit.
- **The base:** `a81243add2d4d4fecc08cda765d7e3b18e6d2e9c`, the commit
  [`audit7`](../audit7/README.md) read. Inside the range lies
  `ff24a564f5b25996fbef04adba812822a9a32578`, the commit the tag
  `v0.1.0-pre.4` is on and the end of audit7's re-read of its fixes; the
  re-review (#567) read from there, so the fixes of audit7 were read by two
  of the three readings here and by audit7's own re-read.
- **The audited commit:** `3a438ce60ea1717a3e28f1b255863403bc5efdf1`,
  `master` at the request. The contracts in it were the ones live on the five
  test networks at the request, deployed on 2026-12-22 from
  `fd7833891db5a21163feeb7060dca434ccfb4d82` (#554, #555): between that
  commit and the audited one no contract's bytecode differs (#563's change to
  three policy files leaves their bytecode as it was) `[V]`, and
  `TimelockedP256RecoveryValidator.sol` (#558) was new in the range and on no
  network. So the audit bound to what was live, and to one contract that was
  not yet.
- **The range of the fixes, re-read:** from the audited commit to
  `e43ff74dccabb8be9e9c46a72bed673f30c915d6`, `master` after the last
  follow-up (#594). In the product paths that difference is 23 files, 1916
  lines added and 244 removed `[V]`: the seventeen fixes and their
  follow-ups. The commit the release tag goes on is named in the release's
  notes (`docs/releases/v0.1.0-pre.5.md`) when the release is made.

## Scope

| Part | Base | Audited head |
|---|---|---|
| The product code at `master`: everything that changed since the seventh audit's commit | `a81243add2d4d4fecc08cda765d7e3b18e6d2e9c` | `3a438ce60ea1717a3e28f1b255863403bc5efdf1` |

The owed set is the product code the rule names: `contracts/src`,
`contracts/foundry.toml`, `contracts/lib`, `signer/Cargo.toml`,
`signer/Cargo.lock`, `signer/crates/hw-signer`, `signer/crates/agent-signer`,
`mobile/owner-core`, `mobile/android`, `mobile/ios`. Between the two commits
that list is 72 files, 15495 lines added and 2099 removed (what
`git diff --stat` prints for those paths) `[V]`. Thirty-seven pull requests
changed them `[V]`; by file:

| File | Changed by |
|---|---|
| `contracts/src/AgentPolicy.sol`, `policy/PolicyInstall.sol`, `policy/PolicyStorage.sol`, `policy/PolicyRules.sol` | #495 (audit7's High), #531: a paymaster's budget beside the venues' (#514), #534, #535: the views and the records behind the fallback, #563: the paymaster's allowance |
| `contracts/src/policy/PolicyViews.sol`, `PolicyLedger.sol`, `PolicyRecords.sol`, `IAgentPolicy.sol` | #534, #535: the policy in parts, under its size limit |
| `contracts/src/TimelockedP256RecoveryValidator.sol` (new) | #558: a recovery key with a delay the owner sees on chain |
| `contracts/src/venues/GatewayIntentDecoder.sol` (new) | #518: Circle Gateway as a venue |
| `signer/crates/agent-signer/src/chain.rs` | #495, #496, #498, #507, #511, #512, #517, #522, #529, #531, #532, #536, #539, #558, #560, #562, #563 |
| `signer/crates/agent-signer/src/main.rs`, `mcp.rs`, `x402.rs` | #496, #510, #511, #517, #522, #529, #539, #558, #560, #563, #564: x402 fetch, the registry's ceilings, the extensions passed through |
| `signer/crates/agent-signer/src/bundler.rs`, `attestation.rs`, `attestation/owner_app.rs`, `owner-release.pem`, `tests/owner_app.rs`, `tests/mcp_ceilings.rs` | #539: the owner app's release identity and certificate pin |
| `signer/crates/agent-signer/src/recovery.rs` (new), `phone.rs`, `agent.rs`, `abi.rs`, `review.rs`, `order.rs`, `gateway.rs` | #558, #565, #539, #507, #522, #529, #531, #496, #498, #517 |
| `signer/crates/agent-signer/tests/anvil_cli.rs`, the fixtures | the pull requests above, #508, #513, #526 |
| `signer/Cargo.lock`, `signer/crates/agent-signer/Cargo.toml`, the licence files of both crates | the version bumps of the range, #539 |
| `mobile/owner-core/src/review.rs` | #495, #500, #511, #516, #522, #529, #531, #532, #552, #555, #558, #559, #563: the review of a rotation against the mandate it replaces (#559), the recovery delay, the paymasters, the venues |
| `mobile/owner-core/src/facts.rs`, `kernel.rs`, `enroll.rs`, `ffi.rs`, `request.rs`, `build.rs` | the redeploys' records (#500, #555), the venues and tokens of the two new networks (#532, #536), #559, #562 |
| `mobile/owner-core/tests/*` (14 files, `rotation.rs`, `recovery_delay.rs`, `gateway.rs` among them), `Cargo.toml`, the lock files | the pull requests above |
| `mobile/android/...` (3 files), `mobile/ios/...` (6 files) | #539: the release application id; #559, #562: the records of what the phone signed; the versions |

Outside by the rule: `experimental/`, and the code that compiles only with
the feature `hybrid-experimental` (#565's change to `recovery.rs` among it,
which the auditing side checked to be inside that feature alone).

## Method

The adversarial reading took each surface that holds value in turn (the
totals and the carry, the fence of the hybrid build, the key model's
fail-closed paths, x402, the recovery) and asked a reader to break it; what
it raised was then read again by a second reader per surface before it was
kept. It kept three findings and refuted three candidates (below). The
re-review (#567) read every path of the list at `874344e`, whole or by its
complete difference with the code around it, in seven read-only
sub-readings (the contracts whole; the phone's core and the rotation; the
signer's payment and network paths; the apps and the release path; the
signer's chain and recovery paths; a challenge of the core and contract
findings; a calibration of the remaining candidates), and reproduced each
finding with a temporary test in an isolated checkout, removed after use. It
ran the contracts' suite (8078 passed, 0 failed, 133 skipped by their own
conditions), both workspaces' tests and the CI-pinned clippy, the local-chain
suite with every operation traced (68 passed, 1 ignored; 329 operations, 0
outside the ERC-7562 gate), the release tooling's self-tests, a dry-run
packaging of the three crates, a macOS arm64 bundle build with its smoke
tests, `cargo audit --deny yanked` on the three lock files, and the fixtures
against the build. The reading of the whole range ran the contracts' suite
(8078 passed), the phone's core (173 with `ffi,test-chains`), the signer (88,
and 61 unit tests of the CLI), `hw-signer` (9), `cargo audit` (nothing),
recomputed the owner app's release certificate digest independently, and
reproduced its finding end to end on a local chain: the real `agent-signer`,
the audited policy and decoder, a mandate installed, revoked, and the venue's
allowance read back. The auditing side then verified five of the findings by
hand at the audited commit and read the two pull requests the re-review had
not seen.

When this record was written, at `e43ff74dccabb8be9e9c46a72bed673f30c915d6`,
the suites were run again: the contracts' (8145 passed, 0 failed, 133 skipped
by their own conditions), the fixtures against the build (every entry
current), the phone's core (176, and 183 with `ffi,test-chains`), the signer
workspace (89, 2 ignored; the CLI with `insecure-software-keys,mcp-test-resolver`
146, 3 ignored), and `cargo audit --deny yanked` on the three lock files (no
vulnerability, no yanked version; the allowed unmaintained-crate warnings
only) `[V]`.

## Verdict

**No Critical. 1 High, 7 Medium, 9 Low in the report; all seventeen fixed
and re-read.** At the re-read the auditing side held AK8-02 at High, which
would read 2 High and 6 Medium; the finding keeps both readings.
The High is in what the owner's phone shows of a rotation, not in what the
chain enforces: a loosening the policy would have honoured was shown as none.
Of the Medium, two are the lifecycle of an allowance a mandate gives (a
venue's and a paymaster's, which the CLI did not always take back), two are
the phone's comparison of a rotation with the mandate it replaces, two are
what the CLI reports to the owner (`health`, and a bundler's word on an
outcome), and one is the release path. Of the Low, three are in contracts
(AK8-11, AK8-16, and AK8-17 since its follow-up), the rest are availability,
validation and hardening items. Nothing in the range opens a path by which a bundler, a venue or the
agent could take funds past the mandate's budget on chain; every finding
needs a privilege (the owner's signature on a rotation, a venue's or a
paymaster's wallet, a write to the repository) or hurts the owner's own
availability. The findings are numbered in the order of the report.

This is a statement about the source at `3a438ce6` and, for the findings,
about their fixes at `e43ff74d`. The findings were tracked on the request
issue (#566) and in their pull requests; the fix stage's own issues are
#577, #579 and #584, and the follow-ups of the re-read got issues of their
own (#586 to #589).

## The findings

### AK8-01 (High): a rotation that dropped a payee list with `increaseAllowance` kept was shown as "Nothing loosens"

Fixed in [#569](https://github.com/postcryptum-research/agent-keys/pull/569),
merged as `1a81f7a022198acb59751bc56a7682948be308ad`. Found by the
adversarial reading and by the re-review (#567, its AK-2026-12-23-03),
independently; confirmed by the auditing side at the audited commit, with
the regression traced to #559 inside the range.

On a rotation that drops a token's payee list, the phone's review asked
whether a path to an allowance stays by looking for `approve` alone
(`mobile/owner-core/src/review.rs`, the dropped-list branch). The policy
holds `increaseAllowance` to the list as it holds `approve`, so a mandate
that drops the list and keeps `increaseAllowance` frees the spender just the
same; the row read "it is paid to nobody now", plain, the summary "Nothing
loosens", and no second confirmation was asked. Under such a rotation the
agent could give an allowance to any spender within the token's budget. It
needs the owner's approval of a rotation under a misleading label: High, not
an unconditional drain.

**The fix:** both selectors count in the one test of the dropped-list branch;
the row is bold, "the spender of its allowance is no longer held to the
list", and the second confirmation is asked. Test
`a_dropped_payee_list_is_bold_with_increase_allowance_kept`
(`tests/rotation.rs`), failing on the code before the fix.

**From the re-read:** the CLI's reading of a direct `increaseAllowance` or
EIP-2612 `permit` sent from the root key showed it as a call it could not
decode, not as an allowance row ([#589](https://github.com/postcryptum-research/agent-keys/issues/589)).
The review names both now, with the spender, the amount and a permit's
holder; what is signed or refused does not change
([#593](https://github.com/postcryptum-research/agent-keys/pull/593),
`0cd3625d50af2fc97995cfb0a5cecd14d074cbb3`; tests
`a_direct_increase_allowance_is_named`,
`a_direct_permit_is_named_with_its_holder`, `another_shape_is_not_named`,
and a step of `phone_owner_signs_a_root_operation` on the local chain) `[V]`.

### AK8-02 (Medium, held at High by the re-read): a removed mandate's allowance at one kind of venue stood after the mandate

Fixed in [#571](https://github.com/postcryptum-research/agent-keys/pull/571),
merged as `37b05c1b22ee8549494529a6af3c13deea11b0a6`. Found by the reading of
the whole range, with a proof of concept on a local chain; confirmed by the
auditing side at the audited commit. The other two readings did not raise it.

`permission revoke` and `permission rotate` take back the allowances a
mandate's venues hold, finding the venues by their decoders: those of the
configs at hand, and those the deployments file names. The file's decoders
were listed by hand in `stale_allowances` (`signer/crates/agent-signer/src/chain.rs`),
four of the five kinds; the fifth, Circle Gateway, was reached only through a
config at hand. A revocation with a config that named the token and not the
venue, and no `--old-config`, never looked at that venue: its spender kept
one budget of the token (in the proof of concept, the whole budget of
10,000,000 units, where 0 was expected). A rotation to a config without the
venue, and without the old config, went through where it should have refused
and asked for `--old-config`. What stands is one token budget to one venue's
wallet, after the mandate is gone; the strict rotation with the old config
was not affected.

**On the severity.** The report of 2026-12-23 and the reading that found it
rate it Medium: what stands is one token budget to one venue's wallet after
the mandate is gone, and no path to an arbitrary drain. At the re-read the
auditing side held it at High: the allowance a mandate gives is part of the
mandate's lifecycle, `revoke` is the owner's move to end it, and value the
owner believed taken back stood where a venue's wallet could take it. Both
readings are recorded; this record does not pick one.

**The fix:** one walk over every venue kind (`VenueKind::ALL`,
`Deployments::venue_decoders`) in place of the list by hand. Tests:
`every_decoder_the_deployments_files_name_is_walked` (a key of a deployments
file ending in `Decoder` that the walk does not return fails it), and the end
of `gateway_transfers_under_a_mandate` on the local chain: the rotation
without the old config refused and the allowance standing; with the old
config, zero after it; the mandate installed again and revoked with a config
that names the token and no venue, the allowance zero. The auditing side
read the fix again at `e43ff74d`: the walk is an enumeration of the venue
kinds at compile time, so a kind added later is walked by construction and
none can be dropped the way this one was.

**Left open, by design and said to the owner:** an allowance that a mandate
gave is not swept when the mandate expires or its period rolls; the CLI takes
it back on `revoke` and `rotate`. The re-read named it as a design question
for the owner, not a defect of the fix. A follow-up of the fix's author
([#579](https://github.com/postcryptum-research/agent-keys/issues/579), open)
would read the venues a removal clears from the transaction that installed
the mandate, as #578 does for the paymasters.

### AK8-03 (Medium): a mandate this phone signed and that was never installed could be the baseline of a rotation's review

Fixed in [#570](https://github.com/postcryptum-research/agent-keys/pull/570),
merged as `90bc869738d8a7ea7fbf992c88c044de2827cc64`, with a follow-up from
the re-read in [#590](https://github.com/postcryptum-research/agent-keys/pull/590),
merged as `68ad5ad7f8ca26c73340653bd5265be4fdfa6382`. Found by the re-review
(#567, its AK-2026-12-23-02); the code did not change between its commit and
the audited one.

The apps keep a record when the phone signs, before the operation's fate is
known: a lost answer, an operation the laptop never submits and one that
reverts leave the same record. Where this phone signed more than one set of
terms for the installation a rotation names, the chain holds one of them at
most and the phone cannot tell which; the comparison took the last signed,
and could print "Nothing loosens" against a broad mandate that was never
installed, a raise over the installed one reading as a cut. It needs a
laptop that obtains a signature on a broad mandate with a chosen epoch hint
and withholds it, then a second rotation.

**The fix:** a bold row "Signed more than once", with the second
confirmation, where this phone signed more than one record for the
installation; the summary row says against which mandate nothing loosens, not
that nothing loosens. Test `a_mandate_signed_and_not_installed_does_not_hide_a_raise`.
Tracking inclusion itself (a record confirmed by the laptop's report) is an
app change beyond the fix and is not done.

**From the re-read:** the third arm, a rotation naming an installation this
phone has no record of, was still compared as certain
([#586](https://github.com/postcryptum-research/agent-keys/issues/586)). Now
the comparison is marked uncertain there too, and the last row names the
bold row that makes it so ("Installation differs" or "Signed more than
once"); tests `another_installation_than_the_one_carried_is_marked`,
`a_rotation_without_a_carry_is_compared_and_the_dropped_carry_marked`,
`the_last_signed_record_counts` `[V]`.

### AK8-04 (Medium): a change of a mandate's period refilled its budgets, and the review said "Nothing loosens"

Fixed in [#570](https://github.com/postcryptum-research/agent-keys/pull/570),
merged as `90bc869738d8a7ea7fbf992c88c044de2827cc64`. Found by the re-review
(#567, its AK-2026-12-23-04); code unchanged to the audited commit.

The policy carries a count only under the same period
(`PolicyInstall._carryOver`), so a rotation that changes the period starts
its budgets from zero, the full new budget at hand at once, whatever the
ended installation spent (90 of 100 spent under an hourly budget, a rotation
to a daily 100: 100 at hand, not 10). The review said so in bold for a period
set or shortened; lengthened and removed were plain rows, and the summary
said "Nothing loosens", without the second confirmation.

**The fix:** all four changes of period are bold, each saying the budgets
start full, and the second confirmation is asked. Test
`a_change_of_period_says_the_budgets_start_full` (hourly to daily, daily to
hourly, the same period for the plain case).

### AK8-05 (Medium): `health` could say "ok mandate" of a mandate it had not read whole, or that held the agent to nothing

Fixed in [#572](https://github.com/postcryptum-research/agent-keys/pull/572),
merged as `813e4b7bcdea44965a4283d6703a07089b2a0f5a`. Found by the re-review
(#567, its AK-2026-12-23-05); the auditing side checked that #565's change to
`recovery.rs`, which the re-review did not see, is inside the hybrid feature
and leaves the regular build's `health` as read.

`health` took the comparison of `permission show`: for each entry the config
names, is it on chain; with no difference it printed `ok mandate` and exited
0. That comparison did not look at what holds the agent to the terms and
could not see what the chain holds beyond them. Each of these was an
all-clear: a permission with no policy (Kernel takes one of a signer alone
and then checks the agent's signature and nothing else); a policy entry
carrying Kernel's flag to pass over it; a signer or policy module the
deployments file does not name; an entry on chain the config does not name;
a token the config pays to nobody and the chain pays to anyone; a paused
module; a view the RPC failed to answer. Two of them were reproduced through
the real CLI on a local chain.

**The fix:** `permission_text` (so `permission show`, `--check` and the MCP
tool `mandate_show` too) reads the permission as Kernel holds it before the
terms (the signer module, the flags, an empty policy list, the policy's place
in the deployments file), each a `DIFF`; a view that does not answer is told
from a read that failed; the payees line compares the effective state;
`health` reads the transaction that installed the permission and holds its
entries to the config's, alarms on a paused module, and where the install
cannot be read makes no check: exit 1, nothing says "ok".

### AK8-06 (Medium): a bundler's word on an outcome was the outcome

Fixed in [#575](https://github.com/postcryptum-research/agent-keys/pull/575),
merged as `2a970d7e73c54aff3c0365f89604a9e470735575`. Found by the re-review
(#567, its AK-2026-12-23-09); code unchanged to the audited commit.

After an operation was handed to a bundler, what the bundler said of it was
taken as fact: its JSON-RPC error to `eth_sendUserOperation` was "not made",
so a bundler that delivered the operation and answered with an error had the
next attempt run the call again under a fresh nonce; its receipt's fields were
printed as they came, and a figure that did not fit failed as an ordinary
error without the words for an operation that went out; its report of an
inclusion was taken with no look at the chain, so an operation never
delivered printed as `included`. All three were reproduced with a fake
bundler against the real EntryPoint on a local chain. Losses stay within the
mandate and need a retry or a dependent next step.

**The fix:** of a bundler's receipt one thing is read, the transaction it
names; that transaction's receipt is read from the chain's own node, and the
outcome is the EntryPoint's `UserOperationEvent` in it for the operation's
hash, sender and nonce; no event or no receipt is an open outcome
(`MayBeIncluded`); after a bundler's refusal the chain is asked for the
operation by every signed form it was given, and a refusal the chain does
not contradict stays a refusal, with the `--nonce` a retry passes. Tests on
the local chain for the three cases.

### AK8-07 (Medium): where the removed mandate's install could not be read, a paymaster it named kept its allowance

Fixed in [#578](https://github.com/postcryptum-research/agent-keys/pull/578),
merged as `e69a69cbafbd86b717e789dc79f97d3bb74b33a9`. Found by the re-review
(#567, its AK-2026-12-23-11); code unchanged to the audited commit.

A mandate's paymasters are read from the transaction that installed it; the
policy keeps no list of them. Where that read failed, for any reason, the CLI
looked at the configs at hand, printed a line and went on: a paymaster the
installed mandate named and neither config did kept its allowance, one
budget of the token at most, which it can take with no operation and through
no policy after the mandate is gone. Reproduced with an RPC that answered
`null` for the install's transaction: the revocation went through and the
allowance stood at 8,000,000 units.

**The fix:** where the install cannot be read, the removal is refused, a
revocation as a rotation, before the owner key is opened; `--from-block`
looks for the install from a block, for an RPC that keeps recent state alone;
`--leave-paymaster-allowances` is the owner's word to go on without the
install, said and recorded. A revocation in a hurry on an RPC that cannot
read the install is held up once, by design, and the refusal names the two
ways out.

### AK8-08 (Medium): the registry's check held a release's bundle to its checksum file alone, not to its attestation

Fixed in [#573](https://github.com/postcryptum-research/agent-keys/pull/573),
merged as `5e4a547309f84ed4df5f29e86a6949854bad3417`. Found by the re-review
(#567, its AK-2026-12-23-15); the auditing side checked that #564's change to
the registry workflow narrowed its triggers only.

`packaging/mcp-registry/check.sh` downloaded a release's bundle and its
`SHA256SUMS` and checked that they matched; it never read the bundle's
attestation. Whoever can write a release's files can replace both, and a
later registry run would list the new file with its correct new hash. A
read-only look at `v0.1.0-pre.4` found the release not immutable, so the
replacement was not excluded by the repository's setting; the release
scripts warned of that and went on. No release or registry entry was
changed by the audit.

**The fix:** the check verifies the bundle's attestation with the same four
conditions the release scripts use (this repository, the workflow, `master`,
no self-hosted runner) and refuses a bundle without one; a release with a
bundle must be immutable, and `release-entry.sh publish` fails where it is
not. The repository's setting is on. No product code.

### AK8-09 (Low): the twenty-three-word mandate form was outside the phone's totals rules

Fixed in [#570](https://github.com/postcryptum-research/agent-keys/pull/570),
merged as `90bc869738d8a7ea7fbf992c88c044de2827cc64`. Found by the re-review
(#567, its AK-2026-12-23-06); the adversarial reading had the same area as an
observation.

The review held the twenty-one-word form, and the twenty-two with totals, to
the policy's totals rules; the twenty-three-word one (paymasters, #514) was
outside the condition, so a mandate the policy refuses at install passed the
review and cost the owner the failed operation's gas. The invalid mandate
never became active.

**The fix:** the condition takes the form. Test
`the_paymaster_form_is_held_to_the_totals_rules`: one such mandate accepted,
four refused for the four rules.

### AK8-10 (Low): the registry's publishing job ran an action at a moving tag, with the right to mint its identity

Fixed in [#573](https://github.com/postcryptum-research/agent-keys/pull/573),
merged as `5e4a547309f84ed4df5f29e86a6949854bad3417`, with a follow-up from
the re-read in [#592](https://github.com/postcryptum-research/agent-keys/pull/592),
merged as `d2272711820c0355015456e2d09b6560f22c6fd4`. Found by the re-review
(#567, its AK-2026-12-23-07).

`mcp-registry.yml` ran `actions/checkout@v4`, a moving tag, in the job that
holds `id-token: write`; the release workflows already pinned their actions
to full commit hashes. A retargeted tag would run changed code with that
identity. A supply-chain prerequisite, not a repository-input exploit.

**The fix:** the five uses in the two workflows that hold a publishing
identity (`mcp-registry.yml`, `publish-crates.yml`) at the hash the release
workflows use; `scripts/pinned-actions.sh` holds every workflow that grants a
write permission to the rule, and CI runs it. **From the re-read:** the five
read-only workflows still named tags, and the guard's grep did not see
`permissions: write-all` ([#587](https://github.com/postcryptum-research/agent-keys/issues/587)).
Now every workflow runs its actions at a full commit hash (each tag's commit
checked against the action's repository by the reviewer) and the guard holds
every workflow file, with four more cases in its test `[V]`.

### AK8-11 (Low): a reclaimed x402 payment in the mandate's native face returned the token's charge and not the native one

Fixed in [#581](https://github.com/postcryptum-research/agent-keys/pull/581),
merged as `5325e5dad71b562423d3202a8e99efb8c6d7b50e`. Found by the re-review
(#567, its AK-2026-12-23-08); the auditing side checked that #564's change to
`x402.rs` is in the pay path, not the reclaim.

A registration of an x402 payment in the mandate's native face charges the
token's limits and, scaled to native units, the native budget and its total
(`_faceMoved`). `x402Reclaim` gave back the token's part alone
(`PolicyRecords._refund`). An agent that registered payments and reclaimed
them after expiry, paying nothing, used the native budget and the native
total up, and its own later operations were refused. No value left the
account past the owner's limits; the owner decided on a fix in the contract,
with the redeploy before the release.

**The fix:** `_refund` returns `value × 10^shift` to the native count while
it is in the period the registration was charged in, and to the native
total where the mandate has one; each gives back at most what it holds and
never reverts. A reclaim after a rotation is refused already, so the two
period markers always belong to one installation. Contract tests on the
cycle and on the lifetime total; the fixture of the CLI rewritten. The
contract's version stays `0.1.0` (house rule 9).

### AK8-12 (Low): the proposed gas ceiling followed the fee estimate and not the node's own price

Fixed in [#575](https://github.com/postcryptum-research/agent-keys/pull/575),
merged as `2a970d7e73c54aff3c0365f89604a9e470735575`. Found by the re-review
(#567, its AK-2026-12-23-10).

`permission add` proposed a ceiling from `estimate_eip1559_fees` alone, while
operation pricing raised the estimate to `eth_gasPrice`. On a chain with no
base fee and empty blocks the two differ by orders of magnitude (1 wei
against 1 gwei on a local chain), and the installed ceiling was unusable
until another rotation.

**The fix:** the proposal is computed from the same node fees the pricing
uses. Test with zero base fee and empty blocks on the local chain.

### AK8-13 (Low): an account created with its first mandate held no allowance to the token paymaster it named

Fixed in [#580](https://github.com/postcryptum-research/agent-keys/pull/580),
merged as `44dbbd3fe3788987f3fdcfc4c7bd9402a0d93811`. Found by the re-review
(#567, its AK-2026-12-23-12).

`permission add`, `permission rotate` and `permission allowance` give a
mandate's paymaster its allowance; the account's initialization installed the
permission and gave none. The agent's first operation paid in the token was
refused, and nothing said so before. No funds lost.

**The fix,** the owner's choice among three: creation still gives no
allowance, since an `approve` in the factory's part of a creating operation
writes the spender's storage slot, which ERC-7562 (house rule 4) refuses, and
would change the init data and so the address of every such config; the CLI
says so where it matters (`account init-data`, `account create`, the creating
operation, `health`), naming the one budget and the command that gives it.
The ERC-7562 checker's test holds the refusal of such a write.

### AK8-14 (Low): the Android release build could delete the test chain's enrollments in one tap

Fixed in [#576](https://github.com/postcryptum-research/agent-keys/pull/576),
merged as `692f6692438b0910afcdaa829437ca6bdc29686c`. Found by the re-review
(#567, its AK-2026-12-23-13).

"Delete test-chain enrollments (anvil 31337)" was on the screen in every
build, deleting every enrollment of chain 31337 with its Keystore key in one
tap, without the two questions and the fingerprint the ordinary deletion
asks. With the release build's own application id (#539), that is a build
meant to be handed over. It needs an unlocked phone and an enrollment of the
test chain.

**The fix:** the button is added only where the core was built with
`test-chains`, the condition the iPhone app already used, and the deletion
itself refuses in a regular build. The development build keeps the one tap
on both phones, by design. Test `build_marker.rs` holds the mark the gate
reads in both builds. Not checked on a device by the audit or the fix.

### AK8-15 (Low): the bundle's packaging accepted uncommitted packaging files while naming a clean commit

Fixed in [#573](https://github.com/postcryptum-research/agent-keys/pull/573),
merged as `5e4a547309f84ed4df5f29e86a6949854bad3417`. Found by the re-review
(#567, its AK-2026-12-23-14).

`pack.sh` refused a change under `signer/` and `mobile/owner-core/` and not
under `packaging/mcpb/`, whose launcher, manifest template and licence
settings go into the bundle that names the commit. A marker added to the
launcher alone went into a bundle whose manifest named a clean commit.

**The fix:** the packaging folder is held to the commit too. No product code,
and nothing in a release made so far.

### AK8-16 (Low): the recovery validator installed the curve's point with x = 0, and read it as no key

Fixed in [#574](https://github.com/postcryptum-research/agent-keys/pull/574),
merged as `383744af836f036e809fd7a09c5a1c39b3671331`; the same rule in the two
other key modules in [#582](https://github.com/postcryptum-research/agent-keys/pull/582)
([#577](https://github.com/postcryptum-research/agent-keys/issues/577)),
merged as `ff529d8c8b429a17b8d23438e13888362bc54e74`. Found by the
adversarial reading; confirmed by the auditing side at the audited commit.

P-256 has two points with x = 0. `P256Point.isOnCurve` lets them through,
and `TimelockedP256RecoveryValidator` read `x == 0` as "no key" in
`_isInitialized` and `_verify`: such a key was installed, its event emitted,
and from then on the module answered for nothing, no start, no takeover, and
`onUninstall` reverted. The account believed it had a recovery. It needs a
provisioning tool that is broken or hostile; the project's own key
generation does not produce it (a chip's key is such a point with a chance
of about 2^-255).

**The fix:** `onInstall` reverts `InvalidPublicKey` for `x == 0`. Tests
install the real point (y = `0x66485c780e2f83d72433bd5d84a06bb6541c2af31dae871728bf856a174f93f4`)
and hold that it is on the curve, so the refusal rests on the new condition.
The fix's author widened it, with the auditing side's agreement, to
`P256Validator` and `P256Signer`, where the same point was stored and read
as "no key" (in `P256Signer`, counted in `usedIds` for good): both refuse it
at install now. Four contracts build otherwise, `P256RecoveryValidator` with
its parent `P256Validator` among them, and rode with the redeploy of
2026-12-24 (below).

### AK8-17 (Low): the recovery validator's least delay was ten minutes on every network

Fixed in [#583](https://github.com/postcryptum-research/agent-keys/pull/583),
merged as `3bf7126b72c36c9dec750e64374edd3e8ae0ceb5`, and
[#585](https://github.com/postcryptum-research/agent-keys/pull/585)
([#584](https://github.com/postcryptum-research/agent-keys/issues/584)),
merged as `ab2964415faa526cb8cc4720f7f0cf56e8172a06`; the follow-up from the
re-read in [#594](https://github.com/postcryptum-research/agent-keys/pull/594)
([#588](https://github.com/postcryptum-research/agent-keys/issues/588)),
merged as `e43ff74dccabb8be9e9c46a72bed673f30c915d6`. Found by the
adversarial reading; confirmed by the auditing side.

`MIN_DELAY` was ten minutes, which a rehearsal needs, and nothing in the
contract told a rehearsal from an account that holds value: a recovery key
could be installed with ten minutes anywhere, too little for an owner to see
a start that is not theirs and to stop it. The CLI warned and went on; the
phone showed the delay inside the install row.

**The fix, in three steps.** First, as the owner decided it: the CLI
(`owner add-recovery`, `owner replace-recovery`) refuses a delay under one
day outside the test networks before anything is signed, the phone shows any
delay under one day in a bold row of its own on every network, and `health`
names a short delay that stands already outside the test networks (#584).
**From the re-read:** the floor was off chain alone, and another tool could
still install ten minutes through the contract (#588). Now the least delay
is fixed when an instance is deployed, by the one argument of its
constructor: one day, or ten minutes where `rehearsal` is true; a missing or
malformed argument deploys nothing and a zero one gives one day. The deploy
script says true on the five test networks and the local chain only and
records the instance's answer beside its address
(`timelockedP256RecoveryValidatorMinDelay`); the CLI asks the instance for
its least before an install, and off the test networks holds one day
whatever the instance answers. Tests `test_theLeastDelayIsFixedAtDeployment`,
`test_theLeastRecoveryDelayIsTenMinutesOnTheTestNetworksOnly`,
`test_theRecordedLeastRecoveryDelayIsTheScripts`, and the three-chain
`a_recovery_delay_under_one_day_is_for_test_networks` on the local chain; the
record's writer broke the constructor and the CLI's own rule once each and
saw the tests fail `[V]`. The validator was on no network before this, so no
deployed instance is left behind by its new address.

## What the readings refuted or recorded as limits

The adversarial reading refuted three candidates: a stale `Config.total`
after a reinstall (no reader reaches it); an open payee list of the old x402
form (the current code refuses to install such a mandate); a preference for
no delay in `recovery_in_use` (the path is unreachable, and `health` alarms
on it already). The re-review recorded, apart from its findings, three
conditional risks (an instant-recovery operation that could validate again
after the same key is reinstalled, since the validator has no install epoch;
an ERC-20 that returns `false` without reverting, which the allowance-closing
check in validation cannot observe; a predecessor whose total view fails
reading as no total), a list of intentional choices and limits it assessed
and did not count (the CLI's x402 DNS resolution between the two requests;
the fee ceiling not applied off chain to the first operation; a failed
record save not stopping the phone's answer; a fresh `x402 fetch` after a lost
answer; `--allow-no-attestation` as the owner's stated downgrade), and one
documentation note (two build-assigned names not in the phone's reserved
list). They are in [`re-review.md`](re-review.md) (#567) with their reasons,
and stand as written.

## What was read, file by file

| What | Result |
|---|---|
| `AgentPolicy.sol`, `PolicyInstall.sol`, `PolicyStorage.sol`, `PolicyRules.sol`, `PolicyViews.sol`, `PolicyLedger.sol`, `PolicyRecords.sol` | the policy in parts behind the fallback, the paymaster's budget and allowance (#514), the carry: read whole by two readings; **AK8-11 is here** (the reclaim's refund), AK8-09's rule is the install's totals check that the phone did not mirror |
| `TimelockedP256RecoveryValidator.sol` (new) | the delayed recovery: **AK8-16 and AK8-17 are here**; the start, the window, the replacement by the owner read against the design |
| `GatewayIntentDecoder.sol`, the other venue decoders | the fifth venue kind, whose cleanup the CLI missed (**AK8-02**); the decoders' bounds otherwise as designed |
| `chain.rs`, `main.rs`, `bundler.rs`, `order.rs`, `recovery.rs`, `review.rs` (agent-signer) | **AK8-02, AK8-05, AK8-06, AK8-07, AK8-12, AK8-13 and AK8-17's CLI part are here**; the venues' strict rotation, the carry's reading of the predecessor, `--version`, the owner app's attestation pin otherwise as read |
| `x402.rs`, `mcp.rs`, `gateway.rs`, `attestation.rs`, `attestation/owner_app.rs` | the extensions passed through (#564), the registry's ceilings, the owner app's release certificate pin, recomputed independently by one reading |
| `review.rs`, `facts.rs`, `kernel.rs`, `request.rs`, `enroll.rs`, `ffi.rs` (owner-core), the tests | the review of a rotation against the mandate it replaces (#559): **AK8-01, AK8-03, AK8-04, AK8-09 are here**; the recovery delay's rows; the redeploys' facts |
| `MainActivity.kt`, `build.gradle.kts`; `Model.swift`, `Store.swift`, `OwnerRobot.swift`, `project.yml`, `install-phone.sh` | the release application id, the records of what the phone signed (AK8-03's origin), **AK8-14 is here** |
| the lock files | `cargo audit --deny yanked`: nothing, by two readings |
| the release and packaging path (outside the owed set, read by the re-review at the request's asking) | **AK8-08, AK8-10, AK8-15 are here** |

## What was not checked

- The 133 Foundry tests that skip themselves without a fork or a device, and
  the Kontrol and Halmos proofs, which no reading ran itself; CI's runs on
  the fix pull requests are the ones relied on. The proofs build `PolicyRecords`,
  which AK8-11's fix changed, and none of them reaches `x402Reclaim`, the
  code that changed.
- Physical TPM, Secure Enclave, YubiKey, Android and iOS: read as source and
  run by their authors on hardware; the audit ran none. AK8-14's fix was not
  checked on a device by the audit or by the fix.
- Live networks, hosted bundlers, Circle's API, DNS: the proofs of concept
  used a local chain and local stand-ins.
- The remainder of third-party `contracts/lib` beyond the Kernel and
  EntryPoint paths the policy relies on, which the re-review read whole or
  in their relevant sections.
- The experiment tree and the feature-gated hybrid code, outside the product
  read-set by the rule.

## The deployment

Five contracts build otherwise after the fixes: the policy's `PolicyRecords`
part (AK8-11), with `AgentPolicy` deployed again since its constructor takes
the part's code hash; `P256Validator`, `P256RecoveryValidator` (which is
`P256Validator` under its own address) and `P256Signer` (the rule of AK8-16,
#577); and `TimelockedP256RecoveryValidator` (AK8-16, AK8-17), which was on
no network: six deployments a chain. The rehearsal from
`e43ff74dccabb8be9e9c46a72bed673f30c915d6` on a fork of each of the five
networks passed on 2026-12-24: the six deployments, `MIN_DELAY()` read back
as 600 and 599 seconds refused, the point with x = 0 refused by the three
verifiers.

The redeploy was done on 2026-12-24, in blocks of 17:03 to 17:14 UTC, by
the project's redeploy procedure (`docs/REDEPLOY.md`), and is recorded in
[#600](https://github.com/postcryptum-research/agent-keys/pull/600): the
deployments files, `docs/DEPLOYMENTS.md` with every transaction, and the
phone core's facts (core 0.4.1, apps 0.4.25). Six contracts went on each of
Base Sepolia, Sepolia, Arc testnet, BNB Smart Chain testnet and Arbitrum
Sepolia, at one address on all five, in thirty transactions, all
successful:

| Contract | Address on the five test networks |
|---|---|
| `P256Validator` | `0xcF7EC314c43E801c358e6e9F23Af183740aDF26e` |
| `P256RecoveryValidator` | `0x44fA0e3F00Cca36cb81fB66bb5941528a44A49c4` |
| `TimelockedP256RecoveryValidator` | `0x3c7DcC103baEeaeBC43b648dB0484f0aC7D88860` |
| `P256Signer` | `0x45bEDc30Fa5096c71A989006aB96d3268974538F` |
| `PolicyRecords` | `0x931204F9968676DcBd6F458eBb31b24CCb4bE1F4` |
| `AgentPolicy` | `0x6C7D35414A2A3Fa1e7C3aa2AeB8f060bed52FF37` |

`PolicyInstall` and `PolicyViews` are those of 2026-12-22, found at their
addresses and left. Read back when this addition was written, on 2026-12-24
from 18:00 to 18:20 UTC, through public nodes and with calls that send
nothing `[V]`: the thirty transactions have status 1 and the block, the gas
used and the gas limit the deployments page records, each sent by the one
wallet to the CREATE2 deployer; the code at each of the thirty addresses is
the build's byte for byte, by the signer's fixture of the current build
(`chain-code.json`), the policy's hashing to
`0xc272c8f29659e782f17b8491e1f755b7000351073831ccd0ca7c68c7d6d05c54` and the
delayed validator's to
`0x058c25d2a0d0d0f1f1dc5811d801ea42bb7b1105260848c56552f4904bddf7d4` on every
chain; `VERSION()` is 0.1.0 on all thirty; `MIN_DELAY()` is 600 on each
chain, the floor of a test network's instance (AK8-17); the policy answers
`INSTALL()`, `VIEWS()`, `RECORDS()` and `NONCE_ASSERT()` with the recorded
addresses; asked to install the curve's own point with x = 0 (y the square
root of b), the new `P256Validator` and `P256RecoveryValidator` answer
`InvalidPublicKey` where the ones they replaced return without error
(AK8-16), on Base Sepolia and Arc testnet. The broadcast's own read-back,
and its probes of all three key modules on each chain, are in #600.

At the read-back no account was on the new instances. The owner began to
move the test accounts the same day, on Base Sepolia from 18:25:31 UTC
(block 76074314,
`0x6503fac30f93ba023533449ac50ecbe178c970c842b9bffee8e75e2df334c7fa`;
three accounts had their root on the new `P256Validator` and their mandates
on the new policy by 18:31 UTC `[V]`); an account stays on the modules and
the policy it was on until its owner moves it. The moves and the runs under
the new instances are recorded apart, in `docs/REDEPLOY.md`.

After the fixes, a further automated reading of what changed since the tag
`v0.1.0-pre.4`, run before the redeploy and reported on #566 (48 files in its
first part, the contracts, their tests and the deploy script among them),
raised two items outside the owed set, neither in a contract: an example's
reading of a bundler's answer to a signed operation (#596, fixed in #598) and
the notices the MCP bundle carries (#597, fixed in #599). Its second part,
the clients' side, came on 2026-12-24 after the redeploy and raised six
items in four issues, none in a contract and all in `agent-signer`: a
mandate not yet rotated after a redeploy was asked for its gas ceiling and
its paymasters of the current policy and not of the one it is installed
with (#602); `gateway transfer` said "booked, not delivered" of every
failed request, and printed nothing to check the transfer with (#603); the
mandate's gas ceiling was not applied to the operation that creates the
account (#604); and three smaller items (#605). They were fixed in #606
(#602 and #604), #607 (#603) and #608 (two of #605's three; the third, the
ceiling asked on every command, is left as it is, with the reason on the
issue), each read by the auditing side, with a break test of its own,
before it merged. These fixes are after the commit the re-read closed at
and before the tag: the release's notes name them.

`[V]` marks what was checked again, at the commits named, when this record
was written, apart from the audit's own readings.
