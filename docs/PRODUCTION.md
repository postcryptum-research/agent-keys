# Production: from a finding to a fix on a mainnet

agent-keys runs on test networks only and has had no external audit
([`DEPLOYMENTS.md`](DEPLOYMENTS.md), [`FAQ.md`](FAQ.md#is-it-audited)). This
page is how the project answers a finding once its contracts hold real
funds on a mainnet: from the report to the fix in the hands of every
owner.

It is written before that day so that it exists on it. **Read it again at
every release tag and after every incident.** The test networks are not its
subject: there a fix waits for the next redeploy
([`REDEPLOY.md`](REDEPLOY.md)).

Each rule below is marked **decided**, with where it was decided, or
**open**: an open rule carries a proposal and is settled by the owner
before the first deployment to a mainnet. The list at the end of the page
gathers what is open: decisions and matters of organization only. Code
does not wait for a mainnet: it is written and tested on the test
networks, as every other rule of this project is.

## What the project can and cannot do

The contracts have no admin key. Nothing in them can be upgraded in place,
and nothing can be paused for every account at once: validation reads only
the account's own storage (ERC-7562), so there is no global switch to read
([`ARCHITECTURE.md`](ARCHITECTURE.md#the-policy-on-chain-in-parts)). A
deployed contract's source is the release it was built from and never
changes (house rule 3, [`CLAUDE.md`](../CLAUDE.md)).

So a fix never changes a deployed contract. It reaches an account in one
way only: **the account's owner signs.** Everything on this page serves
that: limiting the harm until the owner has signed, telling the owner, and
making the signature safe to give.

## The levers

Decided in [#251](https://github.com/postcryptum-research/agent-keys/issues/251)
(decision 2, 2026-11-27).

| Lever | Who pulls it | Reach | Limit | Exists |
|---|---|---|---|---|
| The owner removes or replaces a module: a rotation of the mandate | each owner | that account, at once | not project-wide | yes: `permission rotate`, which keeps the spent amounts (#287) |
| A guardian pauses one module of a mandate | the guardian the owner named for that mandate | the mandates that named it | only where an owner named one; it can refuse and never widen | yes: `permission guardian`, `permission pause` ([`AGENT_CONFIG.md`](AGENT_CONFIG.md)) |
| The tools refuse a module their build marks as withdrawn | the project, by a release of the CLI and the apps | every agent and owner who runs the released tools | does not stop a stolen agent key that uses other software | yes: a `withdrawn` entry in the chain's deployments file, with the reason ([`DEPLOYMENTS.md`](DEPLOYMENTS.md#withdrawn-modules), #316) |
| A new version of a module or of the policy, and mandates rotated to it | the project deploys; each owner rotates | as fast as owners sign | the ordinary path | yes: a release tag, a deployment, a rotation |

What is not a lever: a hook that reads a project registry when an
operation executes was considered and not taken (#251).

**Open: who is the guardian.** A mandate has a guardian only if its owner
names one. Whether the project offers one for owners to name, and who
holds its key, is not decided. Proposal: the project offers a guardian
held by more than one person, the phone shows it by name when an owner
names it, and an owner may name another or none.

## Severity and time

**Open.** Proposal:

| Level | What it means | First answer | A lever pulled | The fix released |
|---|---|---|---|---|
| Critical | funds can leave an account, or a mandate's limits can be passed, without the owner's signature | 24 hours | within 24 hours of confirming it | as soon as its review allows |
| High | the same under conditions an owner would plausibly meet; or the phone's review can show other than what is signed | 3 days | within 3 days of confirming it | the next release |
| Medium | a guard is missing and its absence needs an unusual configuration; or the agent can be stopped from working | 5 business days | not needed | a planned release |
| Low, note | no loss follows | 5 business days | not needed | with other work |

Today's promise is the last row's alone: an acknowledgement within 5
business days ([`SECURITY.md`](../SECURITY.md)).

Who sets the level: the maintainers together. While they disagree, the
higher level holds.

## Telling owners

What exists:

- **A pause** is visible on chain: `permission show` names the paused
  module and who paused it (#264), and the agent's operations through that
  module are refused in validation.
- **A superseded instance** is named as such by the phone, which then
  reads no mandate on it.
- **A withdrawn module** is named by the tools, with the reason its
  deployments file gives: the CLI prints the notice at every command,
  refuses the agent's use of the module and tells the operator to have
  the owner rotate; the phone refuses a mandate that names it, and warns
  where an operation calls it or continues a mandate from it
  ([`DEPLOYMENTS.md`](DEPLOYMENTS.md#withdrawn-modules), #316).
- **A report's own channel** is the repository's private advisory
  ([`SECURITY.md`](../SECURITY.md)).

**Open: how an owner is reached.** The project holds no list of owners and
no contact for an account. Proposal: every notice goes out as a published
security advisory of the repository and in the release notes of the tools.

## What a fix needs before it reaches a mainnet

Decided by house rules 2, 3 and 9:

- a change to a contract's bytecode raises its `VERSION`;
- only an audited release tag is deployed to a mainnet, through the tags
  `vX.Y.Z-pre-external-audit`, `vX.Y.Z-post-external-audit` and `vX.Y.Z`;
- a rule added to a contract or to the phone's review is broken once on
  purpose and a test must catch it ([`FUZZING.md`](FUZZING.md)).

**Open: the review a fix gets.** Proposal: for a Critical or High finding,
the fix's diff is read by the external auditor before deployment; for the
others an internal audit of the diff is enough; in both cases the proofs
are run again where the policy changed, and `scripts/source-record.sh`
shows which contracts' bytecode moved.

## The version a fix replaces

A replaced instance stays on chain for good, with every mandate still
installed on it.

**Open: how long the tools keep reading it.** Proposal: for a replacement
that carries no fix of a finding, the tools read mandates on the replaced
instance for 30 days and then name it superseded, as they do on the test
networks today. For an instance replaced because of a Critical or High
finding, the tools mark it withdrawn with the release that carries the
fix.

## Disclosure

**Open.** Proposal:

1. A report stays private in the repository's advisory while it is
   confirmed and fixed.
2. The fixed release is deployed and announced without the finding's
   detail: owners are told to rotate, and to what.
3. The detail is published 14 days after that release for a Critical or
   High finding, sooner for the others: the advisory, the issue, and the
   report in `audits/`.

A finding in another project's code is reported to that project first and
privately.

## Records

Decided by house rules 3, 6 and 9:

| What | Where |
|---|---|
| The finding, its issue and its pull request | [`audits/`](../audits/README.md) |
| The deployment, its commit or tag, its transactions in full, the replaced instance | [`DEPLOYMENTS.md`](DEPLOYMENTS.md), `contracts/deployments/<chainId>.json` |
| The incident: what was reported and when (UTC), which lever was pulled, when owners were told, what was learned | **open:** proposal, one page for each incident under `docs/incidents/` |

## Bounties

**Open.** No bounty runs today. Whether to run one, from when, and on what
terms is the owner's decision; it follows the external audit at the
earliest.

## Before the first deployment to a mainnet

- [ ] The external audit is done and its fix review is tagged (house
      rule 9).
- [ ] Decided: whether the project offers a guardian, and who holds its
      key.
- [ ] Decided: the levels and the times of "Severity and time", and
      [`SECURITY.md`](../SECURITY.md) says them.
- [ ] Decided: how owners are reached.
- [ ] Decided: the review a fix gets, how long a replaced version is
      read, the disclosure schedule, where an incident is recorded, and
      whether a bounty runs.
- [ ] This page is read again, and what it calls open is no longer open.
