# Paying for work through an escrow (ERC-8183)

[ERC-8183](https://eips.ethereum.org/EIPS/eip-8183) (a draft) lets one agent
hire another without either going first. A client opens a job for a provider
and names an evaluator. The client's money waits in the escrow, and the
evaluator's word pays the provider or sends it back.

An agent with a mandate can be such a client. The owner says who may be given
work, who may judge it, how long a job may run and what it may all cost; the
agent opens and pays for jobs inside that. The rules are held on chain by a
decoder the mandate pins
([`CONTRACTS.md`](CONTRACTS.md#jobescrowdecoder)), and this page is about the
two sides around it: what the owner approves on the phone, and the
command-line tool's mandate, its four commands, and what each of them checks
before it sends anything.

**Where it stands.** In the tool and tested on a local chain, against a
stand-in of the escrow and against the code of the one deployed on Arc
testnet. On 2026-12-28 it was tried on that network, with a policy and a decoder
deployed for the trial: one job done and paid, one left unanswered whose money
came back to the account and to the budget, and a third paid from that budget
([`DEPLOYMENTS.md`](DEPLOYMENTS.md#a-trial-of-the-source-after-v010-pre5-2026-12-28)).
On 2026-12-31 that policy and that decoder became the current ones on Arc
testnet. The decoder still is. The policy was replaced on 2027-01-01 by the
instance of that day ([`DEPLOYMENTS.md`](DEPLOYMENTS.md)), and the phone's
build knows it from its core 0.4.6 on: it reviews such a mandate and signs
it. An earlier build refuses it there.

## The mandate

The parts of the config that matter here, for an owner who allows 5 USDC a job
and 50 in a period of 30 days:

```json
"policy": {
  "allow": [
    {"target": "<the AgentPolicy>", "selector": "0x27ddae76"},
    {"target": "<the escrow's token>", "selector": "0x095ea7b3"},
    {"target": "<the AgentPolicy>", "selector": "0x9278fcc9"}
  ],
  "tokens": [
    {"token": "<the escrow's token>", "maxPerOp": "5000000", "budget": "50000000", "payees": "none"}
  ],
  "period": 2592000,
  "venues": [
    {
      "kind": "jobs",
      "decoder": "<the JobEscrowDecoder>",
      "maxLife": 604800,
      "providers": ["<who may be hired>"],
      "evaluators": ["<who may judge>"]
    }
  ]
}
```

- **`providers`** and **`evaluators`**: one to sixteen addresses each. A
  provider on the list can be paid up to the token's budget, as a payee can.
  An evaluator decides that payment, so this is the list of whom the owner
  trusts to judge.
- **`maxLife`**: the longest a job may run, in seconds, more than 300. It is
  also the longest the money of an unanswered job stays in escrow.
- **`approve` on the token** (`0x095ea7b3`), because a job is paid through an
  allowance the agent gives for that one operation. The policy refuses an
  operation that leaves one open, and one that pays a job from any other
  allowance.
- **`venueReclaim` on the policy** (`0x9278fcc9`), so that a refund returns to
  the budget ([below](#when-the-money-comes-back)). It can be left out: a
  refund then brings back the tokens alone, and a budget is spent once.
- **`"payees": "none"`**: a venue takes no token that has a payee list. An
  agent that also pays by x402 in the same token, which needs a list, gets a
  second permission for jobs.

Installing the mandate gives the escrow no allowance, unlike the other venues.
No job would be paid from it, and whoever administers the escrow could take it.

A mandate under which no job could be paid is refused at `permission add` and
`rotate`, with the entry that is missing: the limit of the escrow's token, that
token without a payee list, `approve` on it, or `orderRegister` (`0x27ddae76`)
on the policy (#785) `[V anvil_cli:
jobs_paid_through_an_escrow_under_a_mandate]`.

## What the owner approves on the phone

The phone reads the config the mandate pins, by the decoder's own rules, and
shows it. For the mandate above, the rows of this venue are:

| Row | What it says |
|---|---|
| **May hire** (bold, one for each provider) | the address; a job the agent opens under this mandate can name it, and pay it up to the token's whole budget |
| **Judges the work** (bold, one for each evaluator) | the address; a job opened under this mandate is paid on its word, or the money comes back |
| What is asked | the agent writes what a job asks for, and nothing reads it |
| A job ends | at most 7 days after it is opened |
| A job is charged | its price, when it is paid into the escrow; what comes back when the agent asks for it can be spent again, and any other charge is not given back: a budget is whole again when it renews, and a total counts it for good. Without `venueReclaim` in the mandate: not given back, also when the money comes back |
| Earlier jobs | one opened before can be paid under this mandate until it ends |
| Your allowance | none is needed, and none should be left to the escrow |
| **Money in escrow** (bold) | the escrow holds it, and its administrator can replace its rules; a revoke or a pause stops the next job, not one already paid in |

A bold row asks for the second confirmation. It refuses to sign:

- a mandate without a limit for the token the escrow is paid in, or with a
  payee list for it. The config does not name that token; the build knows it
  with the decoder's code;
- any allowance to the escrow in the operation that installs the mandate. In
  any other operation the owner sends, such an allowance is signed with a
  warning;
- a mandate that lets the agent call the escrow or the decoder directly;
- a config the decoder's `checkConfig` would refuse, or one in another
  encoding than the usual one.

## A job, step by step

| Step | Who | How |
|---|---|---|
| 1. open the job | the agent | `job open` |
| 2. set the price | the provider | at the escrow (`setBudget`) |
| 3. pay the price in | the agent | `job fund` |
| 4. hand in the work | the provider | at the escrow (`submit`) |
| 5. accept or reject it | the evaluator | at the escrow (`complete`, `reject`) |
| 6. if nobody answered, take the money back after the end | the agent, through the policy; or anyone, at the escrow | `job refund` |

```sh
agent-signer job open --agent agent.json --provider <address> --evaluator <address> \
    --valid-for 86400 --description "a report on …"
agent-signer job show --agent agent.json 1
agent-signer job fund --agent agent.json 1 --amount 3000000
agent-signer job refund --agent agent.json 1
```

`job open` prints the job's number. The description is stored at the escrow for
anyone to read, so nothing private belongs in it. `--valid-for` is 360 seconds or
more: the escrow wants more than 300 left in the block the operation lands in.

**The price is the provider's to set, and to change until the job is paid.**
The escrow's `fund` names no amount: it takes whatever stands there. So
`job fund` takes the price that was agreed as `--amount` and refuses a job that
asks for any other. The allowance it gives is exactly that amount, so a price
raised in the last moment reverts, and nothing is paid. The allowance is also
what the budget is charged, and the policy pays a job from nothing else.

### When the money comes back

A job that ends without its evaluator's word leaves its price in the escrow,
and the escrow returns it to the account whoever asks. Who asks decides what
happens to the budget:

- **The agent, by `job refund`.** The policy itself makes the escrow's call and
  measures what the account received. That much of the job's charge is given
  back: to the token's total always, and to its budget where the job was paid
  in the current period. The agent can then hire again with it. The command
  prints both, `returned` and `uncharged`.
- **Anyone else, or the account at the escrow directly.** The tokens come back
  and the charge stays, since nobody measured it. The same holds for the money
  an evaluator's rejection returns. The budget renews with its period, and the
  total counts the job for good.

So an agent that wants its budget back asks soon after the job's end. Anyone can
ask first, and all it costs the account is that part of the budget: the tokens
are its own either way. `job refund` falls back to the plain call, and says why,
where the mandate does not allow `venueReclaim`, did not pay the job, or is
installed on a policy from before refunds.

The policy believes no word of the escrow's here. It returns at most what it
recorded for that job, and at most what arrived
([`CONTRACTS.md`](CONTRACTS.md#agentpolicy), "A venue's refund").

## What is checked, and where

The mandate holds the agent's key; the tool's own checks hold only the tool.
Someone with the agent's key and other software meets the first column alone.

| Rule | On chain, whatever software is used | In `job`, before anything is sent |
|---|---|---|
| provider and evaluator on the owner's lists | when a job is opened | when it is opened, and again when it is paid |
| the evaluator is neither the account nor the provider | when a job is opened | the same, both times |
| no hook (a contract the escrow would call around each step) | when a job is opened | when it is opened and paid |
| a job ends within `maxLife` | when a job is opened | when it is opened |
| what one job and one period may cost | when it is paid | the mandate's word is taken |
| a job is paid from the approval of the same operation, one approval for one job | when it is paid | the tool gives it, exactly the price |
| the price is the one agreed | no: the allowance is its ceiling | when it is paid |
| only the account's own jobs are paid | by the escrow | when it is paid or taken back |
| a refund returns to the budget no more than was paid for the job, and no more than came back | when it is asked for through the policy | the tool asks that way where it can |
| only an open job is paid, and before its end | by the escrow | when it is paid |

The second column is wider at one point for a reason. In validation the decoder
may not read the job, so on chain a job the owner opened, or one from an earlier
mandate with other lists, can be paid until it ends. `job fund` reads the job
and refuses it. An owner who narrows the lists still has the open jobs of the
wider ones to think of.

What an owner accepts with this venue, among it that the escrow's admin can
change the escrow's code, is in
[`CONTRACTS.md`](CONTRACTS.md#jobescrowdecoder).

## The tests

`jobs_paid_through_an_escrow_under_a_mandate`
(`signer/crates/agent-signer/tests/anvil_cli.rs`) runs all of the above on a
local chain; [`FUZZING.md`](FUZZING.md#jobs-paid-through-an-escrow-job) says what
it holds and which rules were broken to see it fail. The phone's review has its
own tests (`mobile/owner-core/tests/jobs.rs`), and its reader is held to the
decoder on a local chain, on the same page.
