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

Earlier internal reviews, kept where they were written:
[`docs/AUDIT-2026-10-20.md`](../docs/AUDIT-2026-10-20.md) (the first
contracts and the signer) and
[`docs/audit/REVIEW-SCOPE-2026-11-19.md`](../docs/audit/REVIEW-SCOPE-2026-11-19.md)
(what the internal review covered by that date).

## External audits

None yet. An external audit comes before any deployment to a mainnet: a
release is tagged for it and its report is kept here with that tag
([`docs/RELEASES.md`](../docs/RELEASES.md#versions), house rule 9).

## Full internal audits

Agreed in [#340](https://github.com/postcryptum-research/agent-keys/issues/340).
A full audit reads the whole product code at one commit; a partial reading
(a pull request, a difference, a question to the auditing side) is part of
the development cycle and needs no rule. A full audit and a release are one
event ([`docs/RELEASES.md`](../docs/RELEASES.md#when-a-release-is-made)).

- **When one is made.** Once per generation of the contracts: after a
  redeploy of the test networks has been run live, and before the next
  round of contract changes begins. Where no redeploy comes, no later than
  about six weeks of changes to the product code. Whichever comes first.
  An audit then never reads more than one generation, and it reads code
  that has already run, so its time goes to what tests and live runs do not
  find.
- **What it reads: the product code.** The contracts (`contracts/src`), the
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
- Each finding gets an issue. The pull request that fixes it comes with a
  test that fails without the fix, and the report is updated with both.
- A finding that is accepted and not fixed says so, with the reason and
  where an owner reads about it.
- Dates are UTC.
