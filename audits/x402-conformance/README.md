# x402 conformance: the check of the x402 client

Run on 2026-12-22 by Ryan Gillespie, Optitransfer, with
[x402-conformance](https://github.com/atsp-protocol/x402-conformance) 1.8.0,
free of charge and by arrangement. It is a check of how `agent-signer x402
fetch` keeps to the x402 protocol. It is not a security audit.

- **The report:** [`report-2026-12-22.md`](report-2026-12-22.md), whole and as
  its author wrote it. It was sent to us as confidential and is published with
  its author's agreement. Six checks of the client were graded at
  `28bf0e0ba650905403417cf2541605fc75d0fe2d`: five passed and one failed, C7.
- **The second run, the same day:** after the fixes, at
  `35a6aab1160c9bb21a34edbd56b6f6cbd69db52c`. All six passed.

The release `v0.1.0-pre.5` contains that second commit.

## What the report found, and what became of it

| Point | In the report | Fixed in | In the second run |
|---|---|---|---|
| C7, the one finding (low) | the paid request followed a redirect to another origin and sent the signed payment along | [#546](https://github.com/postcryptum-research/agent-keys/pull/546) | passes: the other server received nothing; the command showed the redirect, kept the amount booked, named `x402 reclaim` and ended with exit code 1 |
| C2, a note | an offer above the mandate's cap per operation was not named as such; a cheaper one was taken | [#547](https://github.com/postcryptum-research/agent-keys/pull/547) | passes: the offer above the cap is passed over by name. As the only offer, 2000000 and 1000001 are refused under a cap of 1000000, with nothing registered; 1000000 is paid |
| C5, a note | for an answer of status 200 with an offer in its header alone, the command said nothing of the offer | [#548](https://github.com/postcryptum-research/agent-keys/pull/548) | not graded, as before, since the command hands back the answer it got; it now prints that only a 402 is paid and that nothing was paid |

C1, C3, C6 and C8 passed in both runs. The second run came to us as a message
and not as a report; this page gives its result in our words.

## What it does not show

The checks run on a private chain, against the suite's stand-in for a
facilitator. That stand-in checks no signature and settles nothing, so neither
run shows a payment settled on a token. The report's own list of limits is in
its section 4. Payments settled on test networks are recorded in
[`docs/ERC1271.md`](../../docs/ERC1271.md).

An earlier run, on 2026-12-19, graded no check of the suite. It found that two
tests of ours failed with a newer version of the local test chain
([#525](https://github.com/postcryptum-research/agent-keys/issues/525), fixed
in [#526](https://github.com/postcryptum-research/agent-keys/pull/526)).
