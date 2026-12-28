# Security policy

## Status

This project runs on test networks (Base Sepolia, Sepolia and Arc testnet,
[`docs/DEPLOYMENTS.md`](docs/DEPLOYMENTS.md)) and holds no real funds. It
has had internal audits ([`audits/`](audits/README.md)), not a third-party
audit. A third-party audit comes before any mainnet funds. How a finding
is answered once contracts run on a mainnet, and what of that is still to
be decided: [`docs/PRODUCTION.md`](docs/PRODUCTION.md).

## Reporting a vulnerability

Report it privately through GitHub: the **Report a vulnerability** button on
the repository's
[Security tab](https://github.com/postcryptum-research/agent-keys/security/advisories/new).
Only the maintainers see the report. Please do not open a public issue for it.

We aim to acknowledge a report within 5 business days.

## Coordinated disclosure

What a reporter can expect, in business days (UTC) from the report:

- within 5, an acknowledgement;
- within 10, a first assessment: whether the report is in scope and how
  severe we judge it, with the reasons;
- within 30 of confirming a vulnerability, a fix released for the signer,
  the owner apps' core and the tooling. The contracts cannot be changed in
  place: there, within the same 30 days, the owners of the affected accounts
  are told, with the way to stop the exposure (pause or revoke the mandate,
  move the account to an instance without the fault,
  [`docs/REDEPLOY.md`](docs/REDEPLOY.md)); the redeploy of a fixed instance
  is the target, and each account's move is signed by its owner, so its
  date is theirs;
- publication as a GitHub security advisory on this repository when the fix
  is out, with credit to the reporter if they want it. A report we cannot
  fix within 90 days is published then with what we know, unless the
  reporter asks us to wait.

The same applies on the test networks the project runs on today, where no
real funds are at stake.

## Scope

- The contracts in `contracts/`.
- The signer in `signer/` (`hw-signer`, `agent-signer`).
- The owner apps and their shared core in `mobile/`.

The machine the agent runs on is untrusted by design: what a compromised
agent host can and cannot do is the subject of
[`docs/AUDIT-2026-10-20.md`](docs/AUDIT-2026-10-20.md). A report that shows
it can do more than the account's on-chain policy allows is in scope.
