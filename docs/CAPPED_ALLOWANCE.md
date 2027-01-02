# A capped allowance for an agent at an exchange

An agent that trades at an exchange signs its orders there with a key the
exchange gave it, and the exchange alone decides what that key may do. No
contract of this project is asked about such an order. What the mandate can
hold is the money on its way there: the funds stay on the account, and the
agent may send one token to one address, so much a transfer, so much a week
and so much over the mandate's whole life. The chain refuses the rest,
whatever the agent is told to do, so an agent that goes wrong at the exchange
costs what was sent there and nothing more of the account's.

`[V]` is verified with the source given, `[I]` is inferred. Dates are UTC. The
contracts are on test networks and have had no external audit
([`STATUS.md`](STATUS.md)), so nothing below is advice to put money behind them.

## What holds what

| | Held by | With |
|---|---|---|
| where the money may go | the mandate, on chain | one address in the token's `payees` |
| how much at once, in a week, in all, and until when | the mandate, on chain | `maxPerOp`, `budget` with `period`, `total`, `validUntil` |
| what may be traded there, and whether money may leave | the exchange | the rights of the key the owner makes there for the agent |
| how well the agent trades | nobody | it can lose all it has at the exchange |

The most that can be lost is therefore the total, and in one week a week's
budget. The weeks are fixed and not rolling, so up to two budgets can go in a
short time across the turn of a week, never past the total
([choosing the window and the budget](AGENT_CONFIG.md#choosing-the-window-and-the-budget)).

An exchange that settles on chain can be held more closely than this: there the
mandate judges the order itself, its pair, its price and its size
([`TRADING_WALKTHROUGH.md`](TRADING_WALKTHROUGH.md), [`DAPPS.md`](DAPPS.md)).

## Setting it up

**1. At the exchange.** The owner makes a separate account or subaccount for
the agent and keeps its login. The agent's key there gets the right to trade
and no right to withdraw or to move money between accounts, and is bound to
that subaccount, as far as the exchange offers it. Where withdrawals can be
limited to listed addresses, the agent-keys account is the one to list.

**2. The deposit address.** It has to be one that is yours alone, for this
token on this chain. A deposit is lost, or lands where nobody can use it, in
these cases:

- **The address is shared.** Some venues take all deposits at one contract and
  credit whoever sent them. That would be the agent-keys account, which holds
  no key the venue accepts. Such a venue does not fit this guide.
- **The token, the network or the amount is wrong.** Exchanges name the tokens
  and networks they take and may have a least deposit.
- **The exchange does not see the transfer.** It comes from a contract account,
  inside a transaction that somebody else sent, and an exchange may look for
  plain transfers only `[I]`.

So the owner sends a small amount first, from the same account, and waits until
the exchange shows it:

```sh
agent-signer op send --root --agent allowance.json --target <TOKEN> \
  --data $(cast calldata "transfer(address,uint256)" <DEPOSIT_ADDRESS> 1000000)
```

**3. The mandate.** The starter file
[`capped-allowance.json`](../examples/mandates/README.md#capped-allowancejson)
is this mandate with your values left open: copy it as `allowance.json` and
fill them in. For a token with six decimals such as USDC, at most 100 a
transfer, 300 a week and 1,000 in all, its policy reads:

```json
"policy": {
  "allow": [{ "target": "<TOKEN>", "selector": "0xa9059cbb" }],
  "maxValuePerOp": "0",
  "budget": "3000000000000000",
  "period": 604800,
  "validUntil": <VALID_UNTIL>,
  "tokens": [{
    "token": "<TOKEN>",
    "maxPerOp": "100000000",
    "budget": "300000000",
    "total": "1000000000",
    "payees": ["<DEPOSIT_ADDRESS>"]
  }]
}
```

`0xa9059cbb` is the token's `transfer`, the only function listed. With
`maxValuePerOp` at `"0"` the agent sends no native coin, and the first `budget`
is only for the gas of its operations. The rest of the file, and what each
field means, is in [`AGENT_CONFIG.md`](AGENT_CONFIG.md).

**4. The owner installs it** beside the account's other mandates, and reads it
back from the chain:

```sh
agent-signer permission add --agent allowance.json
agent-signer permission show --agent allowance.json --check
```

## Running it

The agent sends money when it needs some there, up to the cap each time:

```sh
agent-signer op send --agent allowance.json --target <TOKEN> \
  --data $(cast calldata "transfer(address,uint256)" <DEPOSIT_ADDRESS> 100000000)
```

An agent on the MCP server does the same with `send_call`
([`MCP_SERVER.md`](MCP_SERVER.md)). `agent-signer permission spent --agent
allowance.json --alert-at 80` shows what the week and the total have left, and
exits with 2 once either is 80% used, so that a scheduler can tell you. An
exit with 3 is no alert: the node gave no one block to read at, nothing was
established, and the scheduler runs it again.

- **Money that comes back does not renew the allowance.** The mandate counts
  what went out. An agent that withdraws its gains to the account can send no
  more for it, this week or in all.
- **To stop,** the owner revokes the mandate with `agent-signer permission
  revoke --agent allowance.json --id <the file's permissionId>`. No more money
  goes out. What is at the exchange is still in reach of the agent's key there:
  the owner removes that key and withdraws at the exchange.
- **To raise or renew it,** the owner installs a new mandate in its place with
  `permission rotate`. What was spent is carried over unless the owner says
  otherwise (`--no-carry`), and a rotation that cannot read it is refused
  ([a total](AGENT_CONFIG.md#a-total-over-the-mandates-life)).

## What was run

The starter file on a local chain, with a cap of 100,000 units, 300,000 a week
and 500,000 in all, by the CLI's own commands as above `[V anvil_cli:
a_starter_mandate_tops_up_one_address_within_its_allowance]`:

- **Sent:** a transfer of exactly the cap; the week's budget to the unit; the
  next week again, until the total was reached to the unit.
- **Refused by the policy,** with nothing included and nothing charged: one
  unit over the cap; one unit to another address or to the account itself; the
  token's `approve` and `transferFrom`; a call to another contract; native coin
  to the listed address; one unit past the week's budget, also with the same
  amount come back to the account and three days later; one unit past the total,
  though the week's budget had room, and in the week after as well.
- **Stopped:** a unit the total still had could not be sent after the owner's
  revoke, nor a second after `validUntil`.

With the file changed on purpose the test fails each time: with a second
address listed, with a day in place of the week, and with `transferFrom`
allowed.

No exchange was part of the run. Whether an exchange credits a transfer from a
contract account is for the small first deposit to show.
