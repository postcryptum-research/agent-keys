# Documentation

Where to start in `docs/`, and the pages on what runs, where it is deployed, and how
it is audited and released. The repository's front page is [`README.md`](../README.md).

## Where to start

New here? Start with [`docs/HOW_IT_WORKS.md`](HOW_IT_WORKS.md) — the idea on one page. [`docs/FAQ.md`](FAQ.md) walks through two setups (a Linux
laptop with $100, a Mac with a scheduled $100k budget) and common questions;
[`docs/AGENT_CONFIG.md`](AGENT_CONFIG.md) specifies the agent config file
and how it maps to what the contracts enforce.
[`docs/WALKTHROUGH.md`](WALKTHROUGH.md) follows one operation from the
chip to the chain, step by step, with the bytes of a real run.
See [`docs/ARCHITECTURE.md`](ARCHITECTURE.md) for the design and
[`docs/BENCHMARK.md`](BENCHMARK.md) for what each authorization method
costs — P-256 through the precompile costs about what `ecrecover` does at
RIP-7212's price and half again as much at Ethereum's (EIP-7951), and the
whole agent path adds about 86k to 89k gas per operation.
Each contract, who calls it, what it keeps and what it refuses:
[`docs/CONTRACTS.md`](CONTRACTS.md).
The mandate's accounting as a transition specification, every count and
what moves it, written from these pages and then held against the
contract, with the questions that leaves open:
[`docs/ACCOUNTING_SPEC.md`](ACCOUNTING_SPEC.md).
That specification as a model in Lean, with its properties proven for
every history of operations, reclaims and rotations, the model's histories
replayed on the contract, what the proofs rest on and what they do not
reach:
[`docs/ACCOUNTING_MODEL.md`](ACCOUNTING_MODEL.md).
The product's protocols, the exchanges between the tool, a node, the chip,
the phone, the account's modules, the venues and the record across
deployments: the parties, what each can get wrong, what holds today and
where, and where nothing does:
[`docs/PROTOCOLS.md`](PROTOCOLS.md).
The fuzzing of the contracts, the CLI and the phone's review, the lists of
calls sent from an agent's seat through the whole stack, each rule broken
once to see a test catch it, and the budget rules proved on the contract
itself for every amount, with Kontrol and with Halmos:
[`docs/FUZZING.md`](FUZZING.md), the proofs in its section
["Beyond fuzzing: a proof of the budget"](FUZZING.md#beyond-fuzzing-a-proof-of-the-budget).
What an agent can do at well-known protocols under a mandate — Aave on
Ethereum, Base and four more networks, Compound, Morpho, Lido and other
staking, vaults, Curve, Circle's bridge and Base's — which calls to allow,
which need a rule for their arguments, and which never:
[`docs/DAPPS.md`](DAPPS.md).
An agent that trades at an exchange off the chain, with a capped allowance:
one token, to one deposit address, so much a transfer, a week and in all:
[`docs/CAPPED_ALLOWANCE.md`](CAPPED_ALLOWANCE.md).
Circle's products under a mandate — USDC, EURC, CCTP, gas in USDC through
Circle's paymaster, its x402 facilitator — what is in use, with its
transactions, and what could be added:
[`docs/CIRCLE.md`](CIRCLE.md).
The account in an ERC-8004 identity registry: registered as its own agent's
wallet, with a registration file that names the mandate, so that a
counterparty reads from the chain what the agent's key may do; and what a
payment to another agent was worth, said in the reputation registry with
the payment as its proof:
[`docs/ERC8004.md`](ERC8004.md).
Paying for another agent's work through an escrow (ERC-8183, a draft): the
mandate that says whom the agent may hire and who judges the work, and the
commands that open, pay and take back a job:
[`docs/JOB_ESCROW.md`](JOB_ESCROW.md).
Paying a seller by signatures out of an amount paid in once (x402's
`batch-settlement` scheme): the owner's two steps, the agent's command, and
what a seller who takes such vouchers has to know:
[`docs/X402_CHANNELS.md`](X402_CHANNELS.md).
A trading agent end to end — an account created by the agent, its owner key
moved to a phone, a trading mandate approved there, and an order filled on
CoW Swap — step by step, with every transaction:
[`docs/TRADING_WALKTHROUGH.md`](TRADING_WALKTHROUGH.md).
How an agent's framework reaches these tools over MCP — `agent-signer
mcp`, a server of the agent's own tools on standard input and output, with
no owner tool; listed in the MCP Registry since 2026-12-11:
[`docs/MCP_SERVER.md`](MCP_SERVER.md).
How this compares with what else exists — old-phone signers such as Cake
Wallet's Cupcake, hosted agent-wallet platforms, passkey accounts and the
nearest open-source projects: [`docs/related/`](related/README.md).

## Status and records

What runs today, phase by phase and backend by backend, with the transactions:
[`docs/STATUS.md`](STATUS.md).
Where the contracts are deployed, chain by chain, with every earlier instance:
[`docs/DEPLOYMENTS.md`](DEPLOYMENTS.md). How a redeploy is done and
recorded: [`docs/REDEPLOY.md`](REDEPLOY.md). How a finding will be
answered once contracts run on a mainnet:
[`docs/PRODUCTION.md`](PRODUCTION.md). What the project wants and
can do about post-quantum signatures:
[`docs/POST_QUANTUM.md`](POST_QUANTUM.md). The third-party code it
builds on, with versions and audits: [`docs/THIRD_PARTIES.md`](THIRD_PARTIES.md).
The internal audits of this repository, with what became of each finding:
[`audits/`](../audits/README.md). How releases are tagged and when a full
audit freezes the product code: [`docs/RELEASES.md`](RELEASES.md).
What changed in each release: [`CHANGELOG.md`](../CHANGELOG.md).
