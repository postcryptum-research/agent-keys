# Starter mandates

[`docs/AGENT_CONFIG.md`](../../docs/AGENT_CONFIG.md) describes every field of
an agent config, and a mandate for a common case still has to be put together
from it. The six files here are those cases written out: each is a complete
agent config whose mandate does one thing, with every value that is yours to
choose left as a placeholder between angle brackets. You copy one, write your
values in, and the owner installs it.

A placeholder left in cannot be installed by mistake. Every command of the
CLI reads the config first and refuses one that still holds a placeholder,
naming each place and nothing else of the file `[V agent.rs:
a_placeholder_left_in_a_starter_config_is_refused_with_its_place; anvil_cli:
a_starter_config_with_a_placeholder_left_is_refused_and_nothing_is_sent]`:

```
Error: one place of the config still holds a placeholder for a value: policy.validUntil is <VALID_UNTIL>. Write each value in its place: the README beside the starter configs (examples/mandates/) says what each one stands for
```

| File | The agent may | It may not |
|---|---|---|
| [`x402-sellers.json`](x402-sellers.json) | pay the listed x402 sellers in one token: so much a payment, so much a week, so much over the mandate's life, until its end | pay anyone else, transfer the token, send native value, call any other contract |
| [`x402-sellers-gas-in-token.json`](x402-sellers-gas-in-token.json) | the same, with the gas of its operations billed in that token by one paymaster, so that the account needs no native coin | the same, and pay for gas in any other way: with the account's own coin, or through another paymaster |
| [`x402-sellers-feedback.json`](x402-sellers-feedback.json) | the same as `x402-sellers.json`, and say in ERC-8004's reputation registry what a payment to a seller was worth | the same, and call any other function of that registry or of the identity registry |
| [`capped-allowance.json`](capped-allowance.json) | send one token to one address, such as its own deposit address at an exchange: so much a transfer, so much a week, so much over the mandate's life, until its end | send it anywhere else, approve it for anyone, send native value, call any other contract |
| [`sell-one-pair.json`](sell-one-pair.json) | place sell orders of one token for one other at CoW Swap, never under a lowest price: so much an order, so much a day | sell another pair or the other way round, use another venue, transfer either token, call any contract |
| [`calls-only.json`](calls-only.json) | call the listed functions of one contract | send native value with a call, move a token, call anything else |

In all six `maxValuePerOp` is `"0"`: no operation of the agent's sends the
account's native coin anywhere. The limits are held by the `AgentPolicy`
contract on chain, not by the CLI, so they hold for an agent that is taken
over as well ([`docs/HOW_IT_WORKS.md`](../../docs/HOW_IT_WORKS.md)). The CLI
stops some operations earlier, before anything is signed, where it can say
why; the sections below say which refusal was the policy's and which the
CLI's in the tests.

## Using one

1. Copy the file to where your configs are and fill it in
   ([the placeholders](#the-placeholders)). `agent-signer permission show
   --agent <file>` loads it and changes nothing: it says what is still to
   fill in, and then how the file differs from the chain.
2. The owner installs it, with the owner key: `agent-signer permission add
   --agent <file>` beside the account's other permissions, or `agent-signer
   permission rotate --agent <file> --old-id <id> --guardian <address or
   none> --paused <modules or none>` in place of one, the two options being
   the owner's word on what is kept of that one's guardian and pauses. The file
   names no `maxFeePerGas`, the most an operation of the agent's may offer per
   gas: the command proposes one from the chain's fees and prints it, and
   that number goes into the file as `policy.maxFeePerGas` if you want the
   file to state it
   ([the gas](../../docs/AGENT_CONFIG.md#the-gas-a-ceiling-on-its-price)).
3. `agent-signer permission show --agent <file> --check` then reads the
   mandate back from the chain and fails where it is not as the file says.
   From here the agent's host uses the same file.

A starter mandate goes on an account that exists, which is why each file
names its `account`. The account's first mandate is the one it was created
with ([`docs/GETTING_STARTED.md`](../../docs/GETTING_STARTED.md)).

## The placeholders

Each is replaced whole, with its quotes where the value is not a string: a
key spec is an object and the end date a number.

| Placeholder | In | What goes there |
|---|---|---|
| `<DEPLOYMENTS_FILE>` | all | the path of your chain's file under `contracts/deployments/`, absolute or relative to the config |
| `<OWNER_KEY>`, `<AGENT_KEY>` | all | the two key specs, each an object such as `{"tpm": "0x81010010"}`, as in the config the account was created with ([key specs](../../docs/AGENT_CONFIG.md#key-specs)) |
| `<ACCOUNT>` | all | the account's address |
| `<VALID_UNTIL>` | all | the end of the mandate in Unix seconds, a number without quotes (`date -u -d 2027-03-01 +%s` on Linux) |
| `<AGENT_POLICY>` | the three for x402, and the sale | the `agentPolicy` address of the deployments file: the agent registers payments and orders there |
| `<TOKEN>` | the three for x402, `capped-allowance.json` | the token paid in, for x402 one with EIP-3009 authorizations as USDC has them; the token sent |
| `<SELLER>` | the three for x402 | the address the seller is paid at; `agent-signer x402 quote --agent <file> <url>` shows what a URL asks and for whom. More sellers are more addresses in the list |
| `<CAP_PER_PAYMENT>` | `x402-sellers.json`, `x402-sellers-feedback.json` | the most one payment may be, in the token's smallest units (USDC has six decimals: `"1000000"` is 1 USDC) |
| `<DEPOSIT_ADDRESS>` | `capped-allowance.json` | the one address the token may go to. At an exchange: a deposit address that is yours alone, for this token on this chain ([`docs/CAPPED_ALLOWANCE.md`](../../docs/CAPPED_ALLOWANCE.md)) |
| `<CAP_PER_TRANSFER>` | `capped-allowance.json` | the most one transfer may be, in the token's smallest units |
| `<CAP_PER_PAYMENT_WITH_ITS_GAS>` | `x402-sellers-gas-in-token.json` | the most one operation may take of the token: a payment and the gas of registering it together |
| `<BUDGET_PER_WEEK>` | the three for x402, `capped-allowance.json` | the most in one week, in the same units. The weeks are fixed, each from a Thursday 00:00 UTC |
| `<TOTAL>` | the three for x402, `capped-allowance.json` | the most over the mandate's whole life, at least one week's budget |
| `<GAS_BUDGET_PER_WEEK>`, `<GAS_BUDGET_PER_DAY>`, `<GAS_BUDGET>` | where the account pays its own gas | the native coin the agent's operations may use for gas, in wei: a week's, a day's, or for the mandate's whole life in `calls-only.json`. Each operation is charged the most its gas can cost, so this holds as many times that figure as the agent is to make operations ([what the native budget has to cover](../../docs/AGENT_CONFIG.md#the-gas-a-ceiling-on-its-price)) |
| `<REPUTATION_REGISTRY>` | `x402-sellers-feedback.json` | ERC-8004's reputation registry on your chain: `0x8004B663056A597Dffe9eCcC1965A193B7388713` on the test networks of [`docs/ERC8004.md`](../../docs/ERC8004.md#the-registries) |
| `<PAYMASTER>` | `x402-sellers-gas-in-token.json` | the paymaster that bills the token for gas, as Circle's bills USDC |
| `<TOKEN_PER_NATIVE_COIN>` | `x402-sellers-gas-in-token.json` | the most of the token, in its smallest units, the paymaster may bill for one native coin of gas: above the paymaster's own price, with a margin |
| `<SELL_TOKEN>`, `<BUY_TOKEN>` | `sell-one-pair.json` | the token sold and the token bought |
| `<COWSWAP_DECODER>` | `sell-one-pair.json` | the `cowSwapDecoder` address of the deployments file |
| `<CAP_PER_ORDER>`, `<BUDGET_PER_DAY>` | `sell-one-pair.json` | the most of the sold token in one order, and in one day (from 00:00 UTC), in its smallest units |
| `<LEAST_BOUGHT>`, `<FOR_EACH_SOLD>` | `sell-one-pair.json` | the lowest price: at least `<LEAST_BOUGHT>` of the bought token for each `<FOR_EACH_SOLD>` of the sold one, both in smallest units. For WETH sold at no less than 2,000 USDC: `"2000000000"` for each `"1000000000000000000"` |
| `<CONTRACT>`, `<FUNCTION_SELECTOR>` | `calls-only.json` | the contract and the four-byte selector of a function the agent may call there (`cast sig "increment()"` prints `0xd09de08a`); one entry of `allow` for each function |

What is not a placeholder is the mandate's shape, and changing it changes
what the table above says: the entries of `allow`, `maxValuePerOp`, `period`
(a week is `604800`, a day `86400`), `"x402": true`, `"payees"`, and for the
sale the venue's terms (`maxLife`, the longest an order may live, 30
minutes; `appData`, which an order carries exactly as given: all zeros for
no document, or the hash that `agent-signer order app-data` prints, with its
document beside it as `appDataDocument`,
[`docs/AGENT_CONFIG.md`](../../docs/AGENT_CONFIG.md)). `permissionId`
is four bytes of your choice, different from the account's other
permissions.

## What each one holds

How large to make a budget and how long a mandate is the subject of
[choosing the window and the budget](../../docs/AGENT_CONFIG.md#choosing-the-window-and-the-budget):
a budget is what an agent that has been taken over can spend in one window,
and across the turn of a window up to two.

### `x402-sellers.json`

The agent pays with `agent-signer x402 fetch --agent <file> <url>`. Each
payment is registered with the policy before it is signed, and the policy
refuses a registration over the cap, over what is left of the week's budget
or of the total, or to an address off the list; after the mandate's end the
EntryPoint takes no operation signed under it. An authorization that was
registered and not used gives its amount back with `agent-signer x402
reclaim` once it has expired ([`docs/ERC1271.md`](../../docs/ERC1271.md)).
The account pays the gas of these operations in its native coin, within the
gas budget.

`[V anvil_cli: a_starter_mandate_pays_listed_x402_sellers_within_its_limits]`
A payment of exactly the cap to the listed seller is paid and settled, and
the CLI passes over a seller's offer one unit above the cap. Sent past the
CLI as the agent's own call, a registration one unit over the cap, one to
another address and one to the account itself are each refused by the
policy, and so are a transfer of the token, a call to another contract and
a transfer of native value; a refusal charges nothing and no transaction is
included. The week's budget is spent to the unit and one unit more is
refused, three days later in the same week as well; the next week it is
paid again. Once the total is reached a
payment of one unit is refused though the week's budget has room, and in
the week after as well. A unit the total still had is not payable a second
after the end: the EntryPoint answers `AA22 expired or not due`.

### `x402-sellers-gas-in-token.json`

The same mandate for an account that holds no native coin. The native budget
is `"0"`, so no operation of the agent's pays for its own gas, and the
mandate names the one paymaster that may bill the token instead. With
`GAS_TOKEN_PAYMASTER=<the paymaster>` in the environment the agent's
operations go through it. The policy charges the token's cap, budget and
total the most the gas can cost at the price the mandate states, together
with the payment, so the cap is for a payment with its gas. The paymaster
takes the token through an allowance of one week's budget, which the
install gives with the mandate. The weeks renew the budget and not the
allowance: when it is used up the owner gives it again with `agent-signer
permission allowance --agent <file>`
([paymasters](../../docs/AGENT_CONFIG.md#the-gas-a-ceiling-on-its-price)).

`[V anvil_cli: a_starter_mandate_pays_x402_and_its_gas_in_one_token]` The
install leaves the paymaster an allowance of exactly one week's budget. An
x402 payment is registered, paid and settled with the account's native
balance at zero before and after, and the token's count is the payment and
the gas bill together. Without the paymaster the CLI signs nothing (`the
mandate's native budget does not cover this operation`), with native coin in
the account. Nor does it through another paymaster: a token paymaster with
no allowance from the owner, the same once it has one, and a sponsor, the
last two because the mandate does not name them. A payment that fits the
cap alone and not with its gas is refused by the policy. The paymaster of
this test is a stand-in that is its own token; one that bills another
contract's token was not run with this file.

### `x402-sellers-feedback.json`

The mandate of `x402-sellers.json` with one entry more in `allow`:
`giveFeedback` (`0x3c036a7e`) at ERC-8004's reputation registry. With it the
agent says what a payment was worth, with `agent-signer identity feedback
--agent <file> --agent-id <the seller's agent> --payment <the payment's
nonce> --value <n>`: the command takes one of the account's payments that
the token says is settled, to the address the identity registry holds as
that agent's wallet, and names its transaction in the feedback file as the
proof of payment ([`docs/ERC8004.md`](../../docs/ERC8004.md#feedback-about-an-agent-that-was-paid)).

The entry allows the function and not its arguments. An agent that has been
taken over can leave feedback in the account's name about any agent, with
or without a payment, for as long as the gas budget lasts: what it risks is
the account's word in that registry, and none of its funds. The command
holds itself to a settled payment; the mandate cannot.

`[V anvil_cli:
the_agent_says_what_a_settled_payment_was_worth_with_the_payment_as_its_proof]`
Against the reputation registry's own code: a payment is made and settled,
and the feedback about the seller's agent is stored under the account, with
the file in the call and the payment's transaction in it. Sent past the CLI
as the agent's own call, `revokeFeedback` at the reputation registry,
`setAgentURI` and `register` at the identity registry, and `giveFeedback` at
another address are each refused by the policy; `giveFeedback` at the
registry about an agent the account never paid is taken, as said above.
Under `x402-sellers.json`, beside it on the same account, the same command
is refused by the policy.

### `capped-allowance.json`

The agent sends the token with `agent-signer op send --agent <file> --target
<token> --data <transfer calldata>`, to the one address listed. What it is
for, and what it cannot hold once the money has arrived, is in
[`docs/CAPPED_ALLOWANCE.md`](../../docs/CAPPED_ALLOWANCE.md).

`[V anvil_cli: a_starter_mandate_tops_up_one_address_within_its_allowance]`
A transfer of exactly the cap arrives. One a unit over it, one to another
address and one to the account itself are refused by the policy, and so are
the token's `approve` and `transferFrom`, a call to another contract and a
transfer of native value to the listed address; a refusal charges nothing.
The week's budget is spent to the unit and one unit more is refused, with
the same amount come back to the account and three days later as well; the
next week it is sent again. Once the total is reached a transfer of one
unit is refused though the week's budget has room, and in the week after as
well. A unit the total still had cannot be sent after the owner's revoke,
nor a second after the end: the EntryPoint answers `AA22 expired or not
due`.

### `sell-one-pair.json`

The agent places an order with `agent-signer order sell --agent <file> --sell
<token> --buy <token> --sell-amount <units> --buy-amount <least>`. The
order is registered with the policy, which asks the venue's decoder whether
it is within the terms, and is then printed signed in the form CoW Swap's
order book takes. The agent never calls the venue and never transfers the
token: the venue takes the sold token through an allowance of one day's
budget, which the install gives with the mandate. The days renew the budget
and not the allowance: when the venue has taken it the owner gives it again
with `agent-signer permission allowance --agent <file>`
([`docs/TRADING_WALKTHROUGH.md`](../../docs/TRADING_WALKTHROUGH.md) follows
one such mandate through a real order). An order is charged to the day's
budget when it is registered, filled or not.

`[V anvil_cli: a_starter_mandate_sells_one_pair_above_its_lowest_price]` The
install leaves the venue an allowance of exactly one day's budget. An order
of exactly the cap at exactly the lowest price is registered, and settled
by a stand-in for the venue on the account's signature; the order the CLI
prints is the one it registered. An order one unit over the cap is refused
by the policy, and one a unit under the lowest price is stopped by the CLI
before any operation. Sent past the CLI as the agent's own call, a
registration is refused by the policy for each of: a unit under the lowest
price, the pair the other way round, another token bought, another token
sold, another receiver, a partial fill, a fee, another `appData`; the same
registration within the terms is taken. One whose order would live longer
than the 30 minutes is not due yet, by the EntryPoint (`AA22 expired or not
due`). The day's budget is spent to the unit and an order past it is
refused, six hours later in the same day as well, and the next day an order
is registered again; a transfer of the sold token, a call to another contract and a
transfer of native value are refused by the policy. The decoder is the one
of this repository's sources; CoW's own settlement contract and order book
were not part of this test.

### `calls-only.json`

The agent calls with `agent-signer op send --agent <file> --target
<contract> --data <calldata>`. If the contract is a token, its `transfer`,
`transferFrom`, `approve` and `increaseAllowance` cannot be listed here: a
mandate lists those only for a token it gives a limit, and the CLI refuses
the file otherwise, as the policy refuses the mandate.

`[V anvil_cli: a_starter_mandate_calls_listed_functions_and_moves_nothing]`
The listed function is called. Another function of the same contract, a
transfer of native value to it and to another address, the same function of
the same code at another address, and a batch of the listed call with one
more are each refused by the policy, with nothing included. A second after
the end the listed call is not taken either: the EntryPoint answers `AA22
expired or not due`.

Each of these tests fills the file's placeholders and nothing else, so the
mandate it installs on the local chain is the file's own: `calls-only.json`
and `capped-allowance.json` by `permission add`, the other four by
`permission rotate`, and each read back with `permission show --check`. That
each file loads once filled, and that the page names every placeholder of the files
and no other, is held by `agent.rs:
each_starter_config_loads_once_filled_and_is_the_mandate_its_page_says` and
`the_starter_page_names_every_placeholder_of_the_files_and_no_other`.
