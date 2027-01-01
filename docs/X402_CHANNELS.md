# Paying by request through a payment channel (x402 `batch-settlement`)

An x402 payment in the `exact` scheme is one transfer on chain for one request.
For a request that costs a fraction of a cent the transfer costs more than what
it pays for. The `batch-settlement` scheme answers that with a channel: the
payer puts an amount into an escrow once, for one seller, and pays each request
with a voucher, a signature that says how much of it the seller may have
claimed so far. The seller serves at once and claims many requests in one
transaction when it suits it.

An agent with a mandate can be such a payer. The owner says which sellers may
be paid this way, how long the money may be tied up and what it may all cost;
the agent opens channels and signs vouchers inside that. This page is about the
owner's two steps, the agent's command, and what a seller who takes such
vouchers has to know.

**Where it stands.** In the contracts, the command-line tool and the phone's
review, and tested on a local chain, against stand-ins of the escrow and its
collector and against the code of both deployed on Base Sepolia. Its contracts
are on Base Sepolia, Sepolia, Arc testnet and Arbitrum Sepolia since 2026-12-31
([`DEPLOYMENTS.md`](DEPLOYMENTS.md)). On that day an agent under a mandate
opened a channel on Base Sepolia, paid three requests from it, the seller
claimed them through the x402 project's public test service, and the agent took
the rest back ([the run](#a-channel-on-base-sepolia-2026-12-31)).

## How the budget holds

A mandate's budget is counted on chain, and a voucher never touches the chain
until the seller claims. So the budget is charged earlier, at the deposit:

1. **A deposit is charged whole.** The agent registers it with the policy before
   anything is sent, and its amount counts against the token's cap for one
   operation, its budget and its total, like a payment.
2. **A voucher charges nothing**, and is good only up to what was charged. When
   the seller claims, the escrow asks the account whether the voucher is its
   word. The account answers through a small module, `VoucherValidator`, which
   says yes only if the deposits the voucher rests on are registered under the
   mandate in force and add up to at least the voucher's amount.

The sellers together can therefore never claim more than the budget allowed to
pay in, whatever the agent signs.

**Why a module of its own.** The smart account (Kernel v3.3) shows a policy
only the hash of what is being signed, and from a hash nobody can tell a
voucher of one cent from one of a thousand dollars. It hands a validator the
whole signature. The module is installed beside the permission, holds no key,
keeps nothing, and refuses every operation. The rest of the mandate, and the
policy that holds it, do not change
([`CONTRACTS.md`](CONTRACTS.md#vouchervalidator)).

## What the owner does

### Once an account: the validator of vouchers

```sh
agent-signer owner add-vouchers --agent agent.json
```

It is an operation signed with the owner key. `owner remove-vouchers` takes the
module off again, and every voucher given before is then worth nothing until it
is back. It takes off whatever instances the account has of those the
deployments file names, an earlier one and one marked as withdrawn included. A
mandate installed with another policy or signer than the module speaks for pays
through no channel, and neither does any mandate after an owner's
`invalidateNonce`, which ends the module where it stands: `channel pay` finds
both before a deposit is charged, and after the second `owner add-vouchers`
installs the module again. A redeploy that replaces the policy or the signer
is the first case: the owner rotates the mandate, takes the earlier module off
and installs the current one
([`REDEPLOY.md`](REDEPLOY.md#after-the-owners-steps)).

### The mandate

The parts of the config that matter here, for an owner who allows deposits of
at most 5 USDC and 50 in a period of 30 days, to one seller:

```json
"policy": {
  "allow": [
    {"target": "<the AgentPolicy>", "selector": "0x27ddae76"}
  ],
  "tokens": [
    {"token": "<USDC>", "maxPerOp": "5000000", "budget": "50000000", "payees": "none"}
  ],
  "period": 2592000,
  "venues": [
    {
      "kind": "channels",
      "decoder": "<the X402ChannelDecoder>",
      "maxLife": 1800,
      "maxWithdrawDelay": 86400,
      "receivers": ["<the seller's address>"]
    }
  ]
}
```

- **`receivers`**: one to sixteen sellers. One on the list can be paid up to the
  token's whole budget, as a payee can.
- **`maxWithdrawDelay`**: the longest the account may have to wait for money no
  seller claimed, in seconds. The escrow takes 15 minutes to 30 days, and the
  seller names the delay of its channels: a seller that asks for a longer one is
  not paid.
- **`maxLife`**: how long after its registration a deposit can still be taken
  into the escrow, in seconds. It says nothing about the vouchers.
- **`period`** is needed, as for every venue: the budget has to renew, since a
  deposit's charge is not given back.
- **`"payees": "none"`**: a venue takes no token that has a payee list. An agent
  that also pays by `x402 fetch` in the same token, which needs a list, gets a
  second permission for channels.

Installing the mandate gives nobody an allowance, and none should be left to the
escrow or its collector: a deposit is an authorization of its own (EIP-3009).

A mandate under which no deposit could be made is refused at `permission add`
and `rotate`, with the entry that is missing: the limit of the escrow's token,
that token without a payee list, or `orderRegister` (`0x27ddae76`) on the policy
(#785) `[V anvil_cli: requests_paid_through_a_payment_channel]`.

### What the phone shows

| Row | What it says |
|---|---|
| Channels at | the escrow, with the decoder this build knows by address and code |
| **May pay** (bold, one for each seller) | the address, and that channels can pay it up to the token's whole budget |
| A deposit is charged | its amount, when the agent registers it, and by when it is taken; the charge is not given back, also when the money comes back: a budget is whole again when it renews, and a total counts it for good |
| Each request | is paid by a signature that charges nothing: together they are worth no more than the deposits charged |
| **When this mandate ends** (bold) | or is revoked or paused, or its key is replaced: sellers can claim nothing more |
| Money in channels | who holds it, and the longest wait for what no seller claimed |
| Your allowance | none is needed, and none should be left |
| Channels need | the validator of vouchers, installed once |

A bold row asks for the second confirmation. The phone refuses to sign a mandate
that does not limit the channels' token or lists its payees, one that lets the
agent call the escrow or the decoder directly, one that comes with an allowance
to the collector, and a config the decoder would refuse. It shows the module's
installation and its removal by name, and refuses an installation with any data.

## What the agent does

```sh
agent-signer channel pay --agent agent.json --deposit 1000000 --max-amount 2000 <url>
agent-signer channel show --agent agent.json
agent-signer channel withdraw --agent agent.json
```

`channel pay` requests the URL. Where the server asks a price it takes through a
channel, it pays from the channel with that seller and sends the request again;
the body goes to standard output. Where there is no channel, or no room in it,
it pays in what `--deposit` names, and without that option it refuses and says
how much is missing: how much money is tied up is not the server's to say. A
URL with a user or a password in it is refused, and a request that is not a GET
is not sent on where a redirect would make a GET of it, as for `x402 fetch`
([`ERC1271.md`](ERC1271.md#x402--registered-authorizations-implemented-since-agentpolicy-v6)).

**One run charges one deposit at most.** The deposit is signed first and then
registered, which charges it. Whatever goes wrong after that, the message names the
deposit, its transaction and until when it can be used, and a run before then
sends the same one again instead of charging another. Where the node that answers
has not seen the registration yet, the tool asks again for half a minute and then
stops, with nothing more charged. A run cut short between the registration and
the moment its transaction is known leaves the deposit in the state file without
one, with the nonce of the operation that was to register it. Until the chain
shows that nonce used, the next registration takes the same one, so that at most
one of the two is charged (#798). A registration that was refused charged
nothing, and holds up no payment after it.

What was signed and what the seller charged is kept in `<config>.channels.json`
beside the config, for one process at a time. Losing the file loses no money:
`--from-block` finds the account's channels on the chain, and what nobody
claimed can be withdrawn. The agent then opens a new channel.

**The seller's count.** A server may charge less than the voucher allows, and
says so in its answer. That word is taken only within what this side can check:
a charge of at most the price, a total that agrees with the agent's own. Where an
answer was lost, the next request is refused with the server's count, and the
tool pays once more from there if that count is no higher than what it had signed
before this request and no lower than what is claimed on chain. Otherwise it
stops and says why. So one request never signs for more than its price above what
the seller already had, whatever the seller says.

**One channel a seller, and new ones when needed.** A voucher rests on at most
sixteen deposits, so a channel paid into sixteen times is spent to its end and
followed by a new one. The same happens after a withdrawal was asked for, and
under a mandate installed anew. Where there are several with one seller, a
request is paid from one that has room, then from one for which a deposit waits
already, and otherwise the one is paid into that needs least.

### Taking money back

`channel withdraw` asks the escrow for what no seller claimed, less what
vouchers already given still allow (`--amount` names another sum), and the same
command after the channel's delay brings it. While it waits, the seller can
still claim what it holds vouchers for, and no payment is signed in the moment
the withdrawal is sent. A state file older than the chain does not know what was
promised since: the tool says so, and names no amount for it. With the mandate gone, the owner does the
same with `--as-owner`; an owner whose key is on a phone sees there how much is
asked back, and from the channel with which seller.

**The tokens come back and the budget does not.** Only the payer itself may
finish a withdrawal, so the policy cannot make that call and measure what
arrived, as it does for a job's refund. The charge returns when the period
turns, and a token's total counts it for good. So a deposit is best sized to
what the agent will use: money paid in and taken back is budget spent.

## For a seller

A voucher of such an account verifies by ERC-1271: ask the account
`isValidSignature(hash, signature)`, as the scheme's facilitators do. The answer
is the same whoever asks. Four things differ from a voucher signed by a plain
key.

- **It can stop being good.** A voucher is good until the mandate ends, is
  revoked or paused, or its key is replaced. The owner can do each of these
  alone and at once, and taking the module off does the same. What was served
  and not claimed by then can no longer be claimed. **Claim inside the mandate's
  window, and often enough that what is open is an amount you can lose.** Anyone
  can read the window from the chain: `agent-signer permission read`, or the
  policy's `configs`.
- **A deposit's own end does not end its vouchers.** `validBefore` bounds when
  the escrow may take the deposit. After it was taken, the vouchers that rest on
  it are good for as long as the mandate is.
- **A good answer is not yet money.** The account says that the amount was
  charged to its budget. What the escrow holds is the escrow's to say: read the
  channel's balance, as the scheme asks, before serving against a deposit that is
  still on its way.
- **A claim costs more gas**, since the escrow asks a contract instead of
  recovering a key:

| Claim of a channel claimed from before | Gas for each voucher |
|---|---|
| one voucher alone, payer with a plain key | 51,052 |
| ten vouchers in one claim, payers with plain keys | 24,290 |
| one voucher alone, this account | 149,099 |
| ten vouchers in one claim, this account | 81,834 |

These are for vouchers that rest on one deposit. Each further one adds about
12,400, and there are never more than sixteen: a voucher that rests on all of them
adds about 185,000 [V `X402ChannelDeployedTest` with `--isolate`, on the escrow's
code from Base Sepolia, 2026-12-28].

The payer's own withdrawal is the scheme's: the seller has the channel's
`withdrawDelay` to claim what it is owed after one was asked for.

## What is checked, and where

The mandate holds the agent's key; the tool's own checks hold only the tool.
Someone with the agent's key and other software meets the first column alone.

| Rule | On chain, whatever software is used | In `channel pay`, before anything is signed |
|---|---|---|
| the seller is on the owner's list | when a deposit is registered | the same |
| the account is the payer, and no other key may sign its vouchers | when a deposit is registered | the tool names none |
| the withdrawal delay is at most `maxWithdrawDelay` | when a deposit is registered | the same |
| what one deposit and one period may cost | when a deposit is registered | the balance is checked; the mandate's word is taken for the rest |
| a voucher is covered by deposits charged under the mandate in force | when the voucher is asked about | asked of the chain before the voucher is sent |
| a voucher rests on sixteen deposits at most, none twice | when the voucher is asked about | the same |
| the price of one request | **no**: a voucher names a total and no price | `--max-amount` |
| what the seller says it has charged | **no** | held to what was signed before this request and claimed on chain |

**What an owner accepts.** A listed seller can claim everything vouchers allow,
whatever it served, and a misled agent can sign for the whole deposit. The loss
stops at what was paid in, for sellers on the list. What the money rests on
meanwhile is the scheme's escrow, a contract of the x402 project without an
owner or an upgrade path
([`CONTRACTS.md`](CONTRACTS.md#x402channeldecoder)).

## What it does not do

- **Tokens without EIP-3009** (`transferWithAuthorization` with a signature of
  any length), such as USDT: the scheme pays those in by Permit2, and this
  account's word covers registered EIP-3009 authorizations alone.
- **An agent with a second, post-quantum key**: a voucher carries one signature.
  The tool refuses before anything is charged.
- **A refund asked of the seller.** The scheme has a message by which a seller
  returns the rest of a channel at once; the tool withdraws by itself instead,
  and a refund the seller makes anyway arrives at the account.
- **The records of `x402 fetch`** (`--record`, a seller's receipt) and a tool for
  it in the MCP server. Of a seller's signed offer it reads the end alone: an
  option whose own offer has ended is not paid.

## The tests

`requests_paid_through_a_payment_channel`
(`signer/crates/agent-signer/tests/anvil_cli.rs`) runs all of the above on a
local chain with a seller that keeps to the scheme's rules for a server. The
contracts have theirs in `contracts/test/X402Channel.t.sol`, run a second time on
the code deployed on Base Sepolia, and the phone's review in
`mobile/owner-core/tests/channels.rs`.
[`FUZZING.md`](FUZZING.md#requests-paid-through-a-payment-channel-channel) says
what they hold and which rules were broken to see them fail.

## A channel on Base Sepolia, 2026-12-31

One channel was opened, paid from, claimed and emptied on Base Sepolia, with
nothing of this project's on the seller's side.

- **The payer** is the test account
  `0xae7b1a3f214d27C55129896CD92B742C311C8BC8`, its owner's key and its agent's
  key each in secure hardware. The CLI was built from commit
  `4032b6c8880f641c756e99b05bca82b784cc1f1d`.
- **The mandate** is `0x63686e31`, added for this run: one venue of kind
  `channels` at `X402ChannelDecoder`
  `0x7e20036d0fA06E975AF51a729f2C7370f61029e3` with one seller,
  `maxWithdrawDelay` 900 and `maxLife` 1800; of USDC
  `0x036CbD53842c5426634e7929541eC2318f3dCF7e` at most 100000 a deposit, 200000
  a day and 400000 in all (0.10, 0.20 and 0.40 USDC); it ends on 2027-03-31
  00:00 UTC.
- **The seller** is a server made for the run from the x402 project's own
  library for sellers (`@x402/express`, `@x402/core` and `@x402/evm` 2.35.0),
  asking 0.01 USDC a page in the `batch-settlement` scheme, with a key made for
  the run, `0xE0f50a0aF8f03Bc845d8E9CCcdC3E200753F2194`.
- **The service** that verified each payment and sent the deposit, the claim
  and the settlement is the x402 project's public test service,
  `https://x402.org/facilitator`, from its own address
  `0xd407e409E34E0b9afb99EcCeb609bDbcD5e7f1bf`.

| Step | Sent by | Transaction | Block, time (UTC), gas |
|---|---|---|---|
| the owner installs the validator of vouchers (`owner add-vouchers`) | the CLI, an operation signed by the owner's key | `0xe12f13845233cfdff7916d6a0a6c8d3766c6b13ef0e3e91f58f4ad0d337eccbb` | 79081452, 17:29:19, 152,443 |
| the owner adds the mandate (`permission add`) | the CLI, an operation signed by the owner's key | `0x166c60f279332918b4913850d56d5f0f8d236ed0673c5fa9316f12237035f1e3` | 79081482, 17:29:25, 694,399 |
| the first page: the agent registers a deposit of 100000, which charges the budget (`channel pay --deposit 100000`) | the CLI, an operation signed by the agent's key | `0x30de077e4dfeddd0ffa9addbc2bde5a7cdfb17b6225dd2f00cc0b45802c97fd1` | 79081567, 17:29:42, 305,813 |
| the deposit is paid in: the token asks the account about the registered authorization, and the escrow opens the channel `0x81a408e4ff8ace8ce2eec8af98a379fe5deff5e1159ec0905b94d219687f01d6` | the service | `0x31560a48fbf7320a951f961e99e343f36033d21990d2d74402120737b8e08ae3` | 79081578, 17:29:44, 188,719 |
| the second and the third page (`channel pay`): a voucher each, for 20000 and then 30000 in all | nobody: a signature alone | none | |
| the seller claims one voucher, 30000: the escrow asks the account about it | the service | `0x93b406b206fd0177b8bf93e361b46a0151165d7d88d488a48cb61e5a0eaadb0e` | 79081661, 17:30:01, 178,979 |
| the escrow pays the seller 30000 | the service | `0x769398e31379fa01be424252afda1a85bf7e461e3e920ea5ad6376340843f265` | 79081665, 17:30:01, 73,928 |
| the agent asks back the 70000 nobody claimed (`channel withdraw`) | the CLI, an operation signed by the agent's key | `0x01f596ca3a461c048f43f414cfe1119a4e17d7883c60b65863a30dc7a8a7d79c` | 79081709, 17:30:10, 247,094 |
| the agent brings the 70000 home (`channel withdraw` again) | the CLI, an operation signed by the agent's key | `0xf2da61b185944eaa2977561587f320db98c13eca5b6b1c7501f5f25880af1da6` | 79117495, 19:29:27, 263,656 |

Every transaction succeeded. The five of the account's are operations through
the EntryPoint, delivered by the CLI's own `handleOps` and paid by the account
[V each receipt, its block's time and the events of the escrow, the token and
the policy in it, read through a public node on 2026-12-31 at 18:30 and at
19:31 UTC].

**What it showed.**

- **Three requests, one operation.** Each page was answered with status 200. The
  first cost the agent one operation, the registration; the second and the third
  cost a signature and no gas.
- **The scheme's own parts took this account as a payer, unchanged.** The token
  accepted the deposit on the account's answer for a registered EIP-3009
  authorization, and the escrow accepted the voucher on the account's answer
  through `VoucherValidator`. The seller's library, the public service and the
  escrow are the x402 project's, as they are for a payer with a plain key.
- **The claim** of one voucher, the channel's first, used 178,979 gas for the
  whole transaction.
- **The budget kept the deposit.** After the withdrawal the mandate counts
  100000 of the token spent, of 200000 for the period and of 400000 in all,
  though 70000 came back: money paid in and taken back is budget spent, as
  ["Taking money back"](#taking-money-back) says. The channel reads a balance of
  30000, all of it claimed, and no withdrawal waiting [V `permission show
  --check` and `channel show`, 19:29 UTC].
- **The money agrees.** The account holds 30000 less of the token than before
  the run, and the seller's address holds 30000 [V `balanceOf`, 19:31 UTC].
- **The delay was the channel's.** The withdrawal was asked for at 17:30:10 UTC
  and could be made from 17:45:10 UTC, 900 seconds later, as the escrow's event
  says. A first try once the delay had passed was not signed, the key store
  refusing at that moment, and sent nothing; the same command at 19:29 UTC
  brought the money.

**What it did not show.** One seller, one deposit and one claim: no second
deposit into a channel, no claim while a withdrawal waited, no lost answer and
no refusal. Those are the tests' ([above](#the-tests)), on a local chain. The
owner's two steps were signed beside the CLI, so the phone's review of such a
mandate was not part of the run. The service was used as any seller uses it;
what it does beyond these three transactions was not looked at. On Sepolia, Arc
testnet and Arbitrum Sepolia no channel has been opened.
