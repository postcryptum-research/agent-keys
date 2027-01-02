# x402: an agent pays for an API from a hardware-signed account

[x402](https://x402.org) turns `HTTP 402 Payment Required` into a payment:
the server names a price, the client signs a USDC
`transferWithAuthorization` (EIP-3009), a facilitator settles it. The payer
here is the agent's Kernel account, so the signature is checked with
ERC-1271 — and `AgentPolicy` vouches only for payments the agent registered
first, inside the mandate's USDC budget. How and why:
[`docs/ERC1271.md`](../../docs/ERC1271.md#x402--registered-authorizations-implemented-since-agentpolicy-v6).

The server below is an ordinary x402 server (`@x402/express`, the public
x402.org facilitator): nothing on its side knows about smart accounts.

## Run it

```sh
# 1. a paid endpoint: GET /quote for 0.001 USDC on Base Sepolia
cd examples/x402
npm install
PAY_TO=0x<your address> npm run server

# 2. the owner installs a mandate that may pay x402 (once); the token's
#    "payees" in the config lists the sellers it may pay: put PAY_TO there
cd signer
agent-signer permission add --agent agent.x402.base-sepolia.json --env-file ../../.env

# 3. the account needs Base Sepolia USDC: https://faucet.circle.com, or swap
#    a little of the gas wallet's ETH on Uniswap straight to the account:
python3 scripts/testnet_usdc.py --to 0x<account> --eth 0.0005

# 4. the agent pays
agent-signer x402 fetch --agent agent.x402.base-sepolia.json --env-file ../../.env \
    http://localhost:4021/quote
```

A seller the mandate does not list is not paid: `x402 fetch` passes over
its option and names the owner's command that adds it, `agent-signer
permission rotate --agent agent.x402.base-sepolia.json --old-id 0x78347031
--guardian <address or none> --paused <modules or none> --add-payee <token>
<seller>`, in which the owner fills in `--guardian` and `--paused`, as in
every rotation ([`docs/AGENT_CONFIG.md`](../../docs/AGENT_CONFIG.md#who-a-token-may-be-paid-to)).
To see what a URL asks before paying it, and whether this mandate could
pay each option:

```sh
agent-signer x402 quote --agent agent.x402.base-sepolia.json --env-file ../../.env http://localhost:4021/quote
```

It sends the one request, registers and signs nothing, and for a seller
off the list prints that command; `--add-payee` given several times, or
`--add-payees <file>`, adds several sellers in one rotation.

`x402 fetch` prints the progress on stderr and the paid response on stdout
(a real run on Base Sepolia, 2026-10-21, agent key in TROPIC01):

```
x402:           pay 1000 of 0x036CbD53842c5426634e7929541eC2318f3dCF7e to 0xDf52800CfeBc64951816F958c4E12fD68E4dCC22, valid until 1792582472
path:           permission (agent key)
registered:     tx 0x0ef44083b82fa7e5a9796cc8ef35a5904218575eaac9d624040501a4681c520a (block 48406947)
status:         200
settlement:     {"network":"eip155:84532","payer":"0xEdB645B14e2f952C5784e34949b58F0826fBc9E9","success":true,"transaction":"0xd3535c28f33cc63de48733332e8c37c9ca9b2d559097b56b5d4b81e06379a31d"}
{"quote":"The key never leaves the chip.","paidAt":"2026-10-21T11:29:46.809Z"}
```

What the mandate in `signer/agent.x402.base-sepolia.json` allows: two calls
on the policy (`x402Authorize`, `x402Reclaim`) and USDC with
`"x402": true` — at most 0.1 USDC per payment, 1 USDC in total. A payment
outside that is refused when it is registered, before any signature exists.

Payments that expired unused (the server never settled them) stay booked
against the budget until the agent returns them:

```sh
agent-signer x402 reclaim --agent agent.x402.base-sepolia.json --env-file ../../.env --from-block <the block x402 fetch printed>
```

`x402 fetch` prints the block it registered in (`registered: tx … (block N)`).
Without `--from-block`, `x402 reclaim` looks at the last 50,000 blocks, a
little over a day on Base; either way its result names the blocks it looked
at, so that `reclaimed 0` is not read as nothing being booked.
It also names each registration it found and left, with the reason:
`settled` (the token says it was paid), or `not expired` (its `valid before`
beside the time of the chain's latest block, which the contract judges by).
A registration whose operation was included and then failed is charged all
the same and has no event of the policy: both this command and the list
below read it from the failed operation
([`docs/ERC1271.md`](../../docs/ERC1271.md#a-registration-whose-operation-failed)).

What the account paid, and what became of each payment, is read from the
chain:

```sh
agent-signer x402 payments --agent agent.x402.base-sepolia.json --env-file ../../.env --from-block <the block x402 fetch printed>
```

One line for each registration, with its state (`settled`, `cancelled`,
`reclaimed`, `booked`, `expired`, `not booked`), the transaction of that
state, and the sums by token and state; `--json` or `--csv` for a program
([`docs/ERC1271.md`](../../docs/ERC1271.md#x402--registered-authorizations-implemented-since-agentpolicy-v6)).

## Cost

Each payment costs one UserOperation (the registration, ~231k gas on Base
Sepolia, a fraction of a cent on Base) plus the facilitator's settlement, which the server
side pays. x402 through this account makes sense for payments well above
the gas of one operation.
