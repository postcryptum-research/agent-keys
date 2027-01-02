# Audits

The audits of this repository: each report with the commit it covers, its
findings, and the issue and the pull request of each finding.

**None of these is an external, third-party audit.** They are internal
audits, made apart from the sessions that write the code. The project runs
on test networks and holds no real funds
([`docs/FAQ.md`](../docs/FAQ.md#is-it-audited)).

## Internal audits

| Audit | Covers | Findings | State |
|---|---|---|---|
| [`audit1`](audit1/README.md), 2026-11-24 | `73a707ca2cc573b85f117bab929f4528f61c2be2`: the contracts, the Rust signer, the phone's core, the ERC-7562 checker | 1 High, 1 Medium, 5 Low, 8 notes | every finding resolved and its issue closed (#147 to #154) |
| [`audit2`](audit2/README.md), 2026-11-27 | `4295e00bcf7ef19a2cde92b191d6ad40604a543b`: the same, with the native phone apps and the integrations of `examples/` | 2 High, 1 Medium, 1 Low | the findings filed (#244 to #247); #244 and #247 answered in #249, #245 and #246 in #252; the fixes confirmed in the source by audit3 and merged on 2026-12-01; every issue closed |
| [`audit3`](audit3/README.md), 2026-11-28 | a re-audit of #252, #255, #257 and #258 at their heads, then of #259, #260 and #261: the division of `AgentPolicy`, the Jinn fixes, a venue's pause over registered orders, one budget on Arc | 1 Medium | filed as #262, fixed in #260 (merged 2026-12-01); the delta of #259 and #261 has no finding, and its head is cleared for the test networks |
| [`audit4`](audit4/README.md), 2026-12-02 | from `0359e51a09c18f1e93902587fc8373c4350668da` to `c1b13e970af9f523f909761966bbd4c9afae8170`: the carry-over install, the install-time refusals, the signer's value paths | 2 Low, 1 Info, 2 notes; one reported item not a fault | filed as #301 to #305; fixed in #306, #307 and #308 (merged 2026-12-02); #302 closed as not a fault; every issue closed |
| [`audit5`](audit5/README.md), 2026-12-08 | from `0359e51a09c18f1e93902587fc8373c4350668da` to `e91c2b5dc48530449dfd8b38a041d4db7c70538f`: the first full audit under the rule below; the product code and what it is built from, 55 files | 1 Medium (availability), 2 Low; one reported item not a fault; the experiment's findings recorded as outside scope | #370 fixed in #375 and #372 in #376, both at the audited commit; #391 fixed in #392 and #393 (merged 2026-12-08); #371 withdrawn; the experiment's #373, #374, #378, #381, #382 and #385 fixed in #377, #380, #384 and #386; every issue closed. The commit with the fixes re-read: `91e75dccc513be1adc3f065bcf211dfd9b944c40`. Added 2026-12-09: one more Low found after the report (#389, the Secure Enclave key file's public key), fixed in #397, in `master` from `c343a74f528b1661ebb6801ef4b7988fb680cbe8` and not in the tagged commit. Added 2026-12-10: the audit ran no advisory check on the lock files; one live advisory reaches the product code (#402, Low, `serde_json` 1.0.154), fixed in #403, in `master` from `802bc821650102b44dc79273b3d3b16981553c33` and not in the tagged commit |
| [`audit6`](audit6/README.md), 2026-12-10 | from `91e75dccc513be1adc3f065bcf211dfd9b944c40` (the commit `v0.1.0-pre.2` is on) to `4395cc0d2899bde071abf2844f9c98865a30bf81`: the second full audit; the product code changed since the tagged release, 14 files, read twice and independently, with the advisory check run as a step of its own | no Critical, High or Medium; 1 Low (#417), found by the second reading; one remark on tidiness | the Low is fixed in #418; asked for in #415 with the release `v0.1.0-pre.3`, whose tag goes on `0280438f740f317a59bc14714296afa39d99a11a` (the audited commit with #414 and #418, the difference re-read) |
| [`audit7`](audit7/README.md), 2026-12-18 | from `0280438f740f317a59bc14714296afa39d99a11a` (the commit `v0.1.0-pre.3` is on) to `a81243add2d4d4fecc08cda765d7e3b18e6d2e9c`: the third full audit; the product code changed since the tagged release, 40 files; three independent readings | 1 High (pre-existing), 2 Medium, 1 Low | all four fixed (#494, #495, #496, #498), re-read, and deployed on the three test networks on 2026-12-18 |
| [`audit8`](audit8/README.md), 2026-12-23 | from `a81243add2d4d4fecc08cda765d7e3b18e6d2e9c` (the commit audit7 read) to `3a438ce60ea1717a3e28f1b255863403bc5efdf1`: the fourth full audit; the product code changed since the seventh audit, 72 files; three independent readings, one of them the re-review published as #567 and kept as `audit8/re-review.md` | 1 High, 7 Medium, 9 Low (AK8-02 held at High by the re-read) | all seventeen fixed (#569 to #594), re-read twice by the auditing side, closed at `e43ff74dccabb8be9e9c46a72bed673f30c915d6`; the five test networks redeployed from that commit on 2026-12-24 (#600) |
| [`audit9`](audit9/README.md), 2026-12-28 | from `b32a7b6356d26db4629881d1c08b6a23624866d9` (the commit `v0.1.0-pre.5` is on) to `0ba3ef65007867cf671758f006f627e4bc05fd4f`: the fifth full audit; the product code changed since the eighth audit, 72 files; one reading in ten parts, each verified against, and a supplementary reading of the signer's lock file against the advisory database (2026-12-30) | 2 Low, 1 nit; four advisories of dependencies, each Low | all three fixed as one set (#749), re-read by the auditing side at `d24958f102ecdaa63757596e301fe600fd8f8b37` and merged as `725a3f89bb377ca7fefb5a1ca3abe151b6ae1f55`; of the advisories one pin had moved (#757), one moves in #769 and two stay accepted with reasons; the release `v0.1.0-pre.6` follows with the channels' range (#752), which gets a request and a record of its own |
| [`audit10`](audit10/README.md), 2026-12-30 | from `725a3f89bb377ca7fefb5a1ca3abe151b6ae1f55` (the ninth audit's fixes) to `0f903d8ea74fc3cb6538b2e23c9575dfc35ce661`: the sixth full audit; the x402 payment channels (#752: `VoucherValidator`, `X402ChannelDecoder`, the CLI's `channel` commands, the phone's review), two moved pins (#757, #769), the starter mandates' tests (#771); five readings of the surfaces that hold or move value, the voucher path first, then the invariant read again by the auditing side; the lock file against the advisory database; a supplementary reading of the range by the auditing side | none in the reading; 1 Medium in the supplementary reading (`AK10-01`, #798: the CLI charged a channel deposit kept without its transaction a second time), fixed by #799; two advisories of dependencies stay accepted with their reasons, each Low | the one finding fixed and merged (`4f608cd8eeb52f84671d4c1648e93f3a981e44a5`); two notes of scope (the scheme's escrow is outside the range and the owner's choice when a mandate pins the venue; the two contracts have not run on a network); the redeploy made on 2026-12-31 (#804); one fix of the CLI merged before the tag, #814 for #812, re-read by the auditing side on 2027-01-01 at `31c5d92694fa1dfa14edab632baf39bd62731d29`, clear, and the phone core's table of instances of #804 read by it the same day, no finding; then a second reading of the tree on the project's side (the table of other readings below, `reading-2027-01-01`): nine findings, one of them (#816, High) in the code that re-read had passed, fixed by #825, #826, #827 and #829, the fixes of #826 and #829 read by the auditing side at `5745cb144af882da87805add6357615d0b909f8d`, each closing its finding, nothing new, two notes (#831, #832); the contract fixes redeployed on 2027-01-01 (#830, `f1455ebf11833a6012d7a541436beeabe1d8a943`); the release `v0.1.0-pre.6` follows with both audits and the reading in its notes |

Other readings, beside the audits and in the place of none of them:

| Reading | Covers | Findings | State |
|---|---|---|---|
| 2026-12-23, the report in [#561](https://github.com/postcryptum-research/agent-keys/issues/561) | `7acca589a310f4010b6faad119ba1277c54f8f1b` against `ff24a564f5b25996fbef04adba812822a9a32578` (the commit `v0.1.0-pre.4` is on): the contracts only. The full audit before the next release is still to be made | 1 Medium, one note on comments | filed as #561 and fixed with it: a paymaster's allowance is given with the mandate, held to one budget, and taken back with it |
| 2027-01-01, [`reading-2027-01-01`](reading-2027-01-01/README.md) | `31c5d92694fa1dfa14edab632baf39bd62731d29` against `4f608cd8eeb52f84671d4c1648e93f3a981e44a5` (the end of the tenth audit's fixes): a second reading of the tree on the project's side before the tag of `v0.1.0-pre.6`, the changed product code and all of `contracts/src` | 1 High, 1 Medium, 6 Low, 1 Info | filed as #816 to #824 and all fixed: #825, #826, #827 and #829 |

Earlier internal reviews, kept where they were written:
[`docs/AUDIT-2026-10-20.md`](../docs/AUDIT-2026-10-20.md) (the first
contracts and the signer) and
[`docs/audit/REVIEW-SCOPE-2026-11-19.md`](../docs/audit/REVIEW-SCOPE-2026-11-19.md)
(what the internal review covered by that date).

## External audits

None yet. An external audit comes before any deployment to a mainnet.
Its report is kept here with the commit or tag it read, and the release's
notes name it as they name the internal audit
([`docs/RELEASES.md`](../docs/RELEASES.md#versions), house rule 9); a
tag's name says nothing of it.

## Checks by others

Made outside the project, of one part of it, and no audit:

| Check | Covers | Findings | State |
|---|---|---|---|
| [`x402-conformance`](x402-conformance/README.md), 2026-12-22, by Ryan Gillespie, Optitransfer | how `x402 fetch` keeps to the x402 protocol, at `28bf0e0ba650905403417cf2541605fc75d0fe2d` and again at `35a6aab1160c9bb21a34edbd56b6f6cbd69db52c` | 1 Low (C7), two notes | all three fixed (#546, #547, #548); the second run passes all six graded checks |

## Full internal audits

Agreed in [#340](https://github.com/postcryptum-research/agent-keys/issues/340).
A full audit covers the whole product code at one commit; a partial reading
(a pull request, a question to the auditing side) is part of the
development cycle and needs no rule. A full audit and a release are one
event ([`docs/RELEASES.md`](../docs/RELEASES.md#when-a-release-is-made)).

- **How it covers the whole.** By reading everything in the product code,
  and in what it is built from, that changed since its base. The base is
  the commit the last full audit's tag is on, which carries that audit's
  fixes, re-read; before the first such tag, the base is named in the
  request.
  What did not change since the base was read by the audits before it and
  is not read again by rule. The whole was read from the first line twice,
  by [`audit1`](audit1/README.md) and, apart from it, by
  [`audit2`](audit2/README.md); the audits since rest on those. The
  auditing side reads further than the difference wherever a change touches
  what the unchanged code relies on, and says where it did.
- **What counts as read.** A reading made between the two commits (of a
  pull request, of an earlier difference) counts for the lines it read, at
  the commit it read them, where they did not change again before the
  audited commit. A file whose reading by an earlier audit cannot be shown
  is read whole once.
- **What it is built from.** Inputs that change what the product compiles
  to without a line of it changing: `contracts/foundry.toml` (the
  compiler, the EVM version, the optimizer), the library pins under
  `contracts/lib`, `signer/Cargo.toml` (the workspace and its profiles)
  and `signer/Cargo.lock`. The phone core's and the apps' own build files
  are inside their paths. A moved library pin is read as the library's own
  difference, in the files the product uses; a moved version in a lock
  file, as that package's difference.
- **The list to read** is what this prints, with the experiment's code
  taken out of it:
  `git diff --stat <base>..<commit> -- contracts/src contracts/foundry.toml contracts/lib signer/Cargo.toml signer/Cargo.lock signer/crates/hw-signer signer/crates/agent-signer mobile/owner-core mobile/android mobile/ios`.
  A report's list of what was read is checked against it.
- **How one is asked for.** As "from commit M to commit N", never as "at
  commit N" alone: M is the base, N the commit to be tagged. The request
  is the agreement on what is read; the auditing side says before it
  starts if it takes a different base, and why.
- **What the report must say for the tag to follow.** The two commits of
  its request and the audit that covered the base, and that the whole
  difference in that list from the base to the audited commit was read. A file of that
  difference that was not read is named, and no tag follows until it is
  read: a reading with such a gap is a partial one.
- **When the whole is read again from the first line.** When the auditing
  side judges that the difference no longer tells what the code does (a
  part rewritten or divided, a new generation of the contracts), and for an
  external audit, which reads what it chooses.

- **When one is made.** Once per generation of the contracts: after a
  redeploy of the test networks has been run live, and before the next
  round of contract changes begins. Where no redeploy comes, no later than
  about six weeks of changes to the product code. Whichever comes first.
  An audit then never reads more than one generation, and it reads code
  that has already run, so its time goes to what tests and live runs do not
  find.
- **What it covers: the product code.** The contracts (`contracts/src`), the
  two product crates (`signer/crates/hw-signer`, `signer/crates/agent-signer`),
  the phone's core (`mobile/owner-core`) and the owner apps (`mobile/android`,
  `mobile/ios`). `examples/` only where an example ships a patch to someone
  else's code. Experiments are outside, and so is code that compiles only
  with an experiment's feature; what a regular build compiles is inside.
- **While it runs.** `master` goes on, and the product code is not touched
  until the report is in: docs, tests, experiments and tools outside those
  paths continue. The bound is three days, to be corrected after the first
  audit under this rule: past it the paths open again, and the audit
  re-reads what moved.
- **What a finding blocks.** A High or a Medium blocks every change to the
  product code but its fix (the `blocker` label). A Low or a note does not.
- **When it is closed.** Every finding fixed, or accepted with its reason;
  the fixes re-read by the auditing side; the report updated. The tag
  follows.

## How a report is kept

- A report names the commit it read. A finding names the file and what an
  attacker or a mistake can do with it; a person is never named.
- A report made outside the project is kept as its author wrote it. Its
  author is credited by name where they asked for it or agreed to it.
- Each finding gets an issue. The pull request that fixes it comes with a
  test that fails without the fix, and the report is updated with both.
- A finding that is accepted and not fixed says so, with the reason and
  where an owner reads about it.
- Dates are UTC.
