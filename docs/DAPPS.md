# What an agent can do at well-known protocols

An agent's key signs only what its mandate allows. This page says, protocol
by protocol, which calls an owner can put on a mandate today, which need
more than the mandate has, and which should never be given to an agent. It
is the working list of
[issue #80](https://github.com/postcryptum-research/agent-keys/issues/80).

`[V]` is verified with the source given, `[I]` is inferred. Dates are UTC.
Everything here is on test networks or read from sources: nothing below is
advice to put money behind an unaudited policy.

## The one question

The mandate allows calls by `(contract, function)` and does not read their
arguments, with three exceptions: a token with a limit (its `transfer`,
`approve` and their kin are counted), native value, and what a trading
venue's decoder judged: an order, or a call
([`AGENT_CONFIG.md`](AGENT_CONFIG.md)).

So for a function of some protocol the question is one:

> **Whatever its arguments, do its effects land on the account that calls it?**

- **Yes:** it takes at most what the account approved in the same
  operation, or the value sent, and credits or pays the caller. It can go
  on a mandate as it is.
- **No:** it has a `receiver`, `to`, `onBehalfOf`, `owner` or `recipient`
  argument, and an agent could name another address. It goes through a
  venue's decoder that holds that argument to the account: the policy
  admits a call a decoder judged. The swap and the calls with a rule for
  each argument, below, are such decoders.

An exchange that takes orders off the chain, with a key of its own, is not on
this page: there the mandate can hold only what the agent sends to it
([`CAPPED_ALLOWANCE.md`](CAPPED_ALLOWANCE.md)).

## How an agent uses a protocol that pulls tokens

A lending pool or a staking contract takes tokens through an allowance. The
mandate accepts an approval only with its withdrawal in the same operation,
so that no allowance outlives the operation. A supply is therefore three
calls in one operation: the allowance, the call that uses it, the allowance
taken back. `op batch` sends them:

```sh
agent-signer op batch --agent agent.json \
    --allow <token>:<pool>:<amount> \
    --call  <pool>:0:<calldata of the supply>
```

- **`--allow <token>:<spender>:<amount>`** opens the operation with
  `approve(spender, amount)` and closes it with `approve(spender, 0)`.
- **`--call <target>:<wei>:<calldata>`** is one call; repeat it for several.
- **All or nothing:** the mandate judges every call, and one refused call
  refuses the operation.
- **What is charged:** the amount allowed, to the token's `maxPerOp` and
  budget, whether or not the protocol takes all of it. A withdrawal gives
  nothing back to the budget: the budget is what the agent may move, not
  what it may hold in the protocol. With a `period` it renews.
- **In the config,** the token's `approve` is named in `allow` like any
  other call (`{"target": <token>, "selector": "0x095ea7b3"}`), and the
  token has an entry in `tokens` with its limit.

[V `a_batch_gives_an_allowance_for_one_operation` in the CLI's local-chain
tests: the allowance, a pull by a stand-in pool, the allowance back; an
allowance left standing, a call outside the mandate and an amount over the
cap are each refused.]

## Works with the mandate as it is

Each row was read in the protocol's source or its verified deployed source
on 2026-11-26. A row is `[V]` when a test here runs it against the
protocol's own code; the others are `[I]` until their test exists.

| Protocol | What to allow | Where | Status |
|---|---|---|---|
| **Aave V3** | the pool's compact forms `supply(bytes32)` `0xf7a73840`, `withdraw(bytes32)` `0x8e19899e`, `repay(bytes32)` `0x563dd613`: the pool uses its own caller as beneficiary | Base, Arbitrum, Base Sepolia (the pools there are L2 pools); on Ethereum, BNB Chain and Sepolia the pool has no compact forms, and Aave goes by rules (the table of networks below) | **[V]** on Base Sepolia, see below |
| **Aave V3** | `repayWithATokens(asset, amount, rateMode)` `0x2dad97d4`: the caller's own debt, paid with its own aTokens | every chain | **[V]** on Ethereum, see below; rewards `claimRewardsToSelf`, `claimAllRewardsToSelf` [I]: no emission was live on any of the pool's 68 reserves on Ethereum on 2026-11-27, so a payout could not be shown |
| **Compound v3** | `supply(address,uint256)` `0xf2b9fdb8`, `withdraw(address,uint256)` `0xf3fef3a3`, with the base token's `approve` and a limit for it; rewards `claim(comet, src, shouldAccrue)` `0xb7034f7e` | Ethereum, Base, Arbitrum, Sepolia, Base Sepolia | **[V]** on Base Sepolia; the rewards claim **[V]** on Ethereum, see below |
| **Lido** | `submit(address)` `0xa1903eab` (stake), under the native cap and budget; or a plain transfer of ether to wstETH, which stakes and wraps in one; wstETH `wrap` `0xea598cb0` and `unwrap` `0xde0e9a3e`; the queue's `claimWithdrawal(uint256)` `0xf8444436` and `claimWithdrawals(uint256[],uint256[])` `0xe3afe0a3` | Ethereum | **[V]** on Ethereum, see below |
| **Rocket Pool** | the deposit pool's `deposit()` `0xd0e30db0`, rETH `burn(uint256)` `0x42966c68` | Ethereum | **[V]**, see below |
| **ether.fi** | the pool's `deposit()` `0xd0e30db0`, weETH `wrap` and `unwrap`; the claim of a withdrawal, `claimWithdraw(uint256)` `0xb13acedd` and `batchClaimWithdraw(uint256[])` `0x24fccdcf` (the request itself names a recipient and goes by rules, below) | Ethereum | **[V]**, see below; `deposit(address)` [I] |
| **EigenLayer** | `depositIntoStrategy` `0xe7a050aa`; `queueWithdrawals` `0x0dd8dd02` and `completeQueuedWithdrawal` `0xe4cc3f90` at the delegation manager | Ethereum, Sepolia | **[V]** on Ethereum, see below |
| **Sky** | staking rewards `stake` `0xa694fc3a`, `withdraw` `0x2e1a7d4d`, `getReward` `0x3d18b912`, `exit` `0xe9fad8ee` | Ethereum | **[V]**, see below |
| **Curve** | a classic or stableswap-ng pool's `exchange(int128,int128,uint256,uint256)` `0x3df02124`, `add_liquidity` `0x4515cef3`, `remove_liquidity` `0xecb586a5`; a crypto pool's `exchange(uint256,uint256,uint256,uint256)` `0x5b41b908` | per pool | **[V]** for the 3pool, a stableswap-ng pool and tricrypto2, see below; the forms with a receiver or a flag for native ether stay off the mandate |
| Others | a Governor's `castVote`; a Merkle distributor's `claim`; a mint to the caller, under the native cap | per project | [I] |

Four things need a word of care:

- **Compound's `withdraw` borrows.** Asking for more of the base asset
  than the account supplied leaves a debt, while the account's collateral in
  that market covers it. With no collateral there it cannot borrow.
- **EigenLayer without `delegateTo`.** Deposits and withdrawals act on the
  caller; delegation to an operator exposes everything restaked to that
  operator's slashing, with no amount to bound it.
- **Curve's price is the agent's.** The minimum-out argument is the
  agent's own, so a bad trade loses up to what was allowed. The token's
  budget bounds it; nothing holds a price [V `CurveRecipeTest`: a least of
  nothing is accepted, and the budget stops the fourth trade].
- **A token with a limit has its metered functions and no other.** A
  protocol's own function on the token (Lido's `submit` on stETH) cannot be
  on a mandate that also gives that token a limit, which the allowance of
  a wrap needs: the policy does not install such a mandate [V
  `LidoSubmitWithALimitTest`]. Stake through the wrapper there (a plain
  transfer of ether to wstETH), or keep the two on separate mandates.

### Compound v3 and Lido, verified

[V `contracts/test/ProtocolRecipes.t.sol`, run on forks on 2026-11-26.]

- **Compound v3, the USDC market on Base Sepolia**
  (`0x571621Ce60Cebb0c1D442B5afb38B1663C6Bf017`): a supply of 100 USDC as
  three calls (the allowance, the supply, the allowance back) is the
  account's and is charged; 40 back by one call charges nothing.
  `supplyTo`, `withdrawTo` and `allow` are not listed and are refused. On
  the market's own code: a supply by another caller is credited to that
  caller, and a withdrawal of more than was supplied, with no collateral
  there, is refused by the market.
- **Lido on Ethereum** (`0xae7ab96520DE3A18E5e111B5EaAb095312D7fE84`):
  `submit` with the value of the native cap mints stETH to the account. The
  referral argument is the agent's to choose: the referral receives
  nothing. One wei over the cap, and the stETH's `transfer` or `approve`,
  are refused.

```sh
cd contracts
FORK_BASE_SEPOLIA_RPC_URL=<a Base Sepolia RPC> FORK_ETHEREUM_RPC_URL=<an Ethereum RPC> \
    forge test --evm-version osaka --match-path test/ProtocolRecipes.t.sol --match-test 'test_recipe|test_real'
```

### Eight more by the allow-list, verified on Ethereum

[V `contracts/test/MoreRecipes.t.sol`, run on a fork of Ethereum on
2026-11-27. Where a protocol pulls a token, the agent's operation is three
calls: the allowance, the call, the allowance taken back.]

- **Lido's wrapper** (`0x7f39C581F595B53c5cb19bD0b3f8dA6c935E2Ca0`): ether
  sent to wstETH is staked and wrapped for the sender (in the config a
  plain transfer is the selector `0x00000000` at the wrapper); `unwrap`
  gives the account stETH; `wrap` takes it back. The wstETH's and the
  stETH's `transfer`, an allowance left open, and `submit` on the limited
  stETH are refused.
- **ether.fi** (pool `0x308861A430be4cce5502d0A12724771Fc6DaF216`, weETH
  `0xCd5fE23C85820F7B72D0926FC9b05b43E359b7ee`): `deposit()` with value
  credits eETH to the account; `wrap` and `unwrap` act on it.
- **Rocket Pool** (rETH `0xae78736Cd615f374D3085123A210448E74Fc6393`; the
  deposit pool's address is read from Rocket Pool's storage contract
  `0x1d8f8f00cfa6758d7bE78336684788Fb0ee0Fa46`, and changes with its
  upgrades): `deposit()` mints rETH to the account; `burn` pays it ether.
- **EigenLayer** (strategy manager
  `0x858646372CC42E1A627fcE94aa7A7033e7CF075A`, the stETH strategy):
  `depositIntoStrategy` credits the shares to the account. `delegateTo` is
  not listed and is refused.
- **Sky's staking rewards** (`0x173e314C7635B45322cd8Cb14f44b312e079F3af`,
  USDS staked, SPK paid): `stake`, `withdraw`, `getReward` and `exit` act
  on the account, and a payout of SPK reached it; the farm credits its
  caller. A farm pays in periods its project renews: the farm that paid SKY
  (`0x0650CAF159C5A49f711e8169D4336ECB9b950275`) had ended its period on
  that day, and there the same calls go through and pay nothing [V
  `SkyEndedFarmRecipeTest`, on a fork of Ethereum on 2026-12-01: the
  period ended on 2026-01-26 14:00:35 UTC; a stake, a claim and an exit go
  through, everything staked comes back, and no SKY is paid; since
  2026-12-03 the claim is held by the EntryPoint's own report of the
  operation, since a reverted claim would leave the same balance].
- **Curve's 3pool** (`0xbEbc44782C7dB0a1A60Cb6fe97d0b483032FF1C7`): an
  exchange of DAI for USDC, liquidity added and removed, each to the
  account.
- **Compound v3's rewards** (`0x1B0e765F6224C21223AeA2af16c1C46E38885a40`):
  `claim` pays what the account earned to the account, whoever calls;
  `claimTo`, which names a recipient, is refused, and the rewards contract
  itself refuses it from a stranger. No market read on that day paid
  rewards (the speeds were zero on five markets of Ethereum and three of
  Base), so the amount earned is a stand-in for the market's answer; the
  payment is the rewards contract's own code.
- **Aave V3's `repayWithATokens`** (the pool on Ethereum): the account's
  debt falls by what its aTokens pay; a borrow is refused.

```sh
cd contracts
FORK_ETHEREUM_RPC_URL=<an Ethereum RPC> \
    forge test --evm-version osaka --match-path test/MoreRecipes.t.sol --match-test 'test_recipe|test_real'
```

### Withdrawals in two steps, and two more kinds of Curve pool, verified on Ethereum

[V `contracts/test/FurtherRecipes.t.sol`, run on a fork of Ethereum on
2026-11-27; run again on 2026-12-01 with the claims of several requests at
once, and with the stranger's claim at ether.fi and the withdrawer field
at EigenLayer each held to the one outcome stated here.]

- **Lido's claim.** After Lido finalizes a request,
  `claimWithdrawal(uint256)` and `claimWithdrawals(uint256[],uint256[])`
  pay its ether to the request's owner, who has to be the caller: the
  agent claims the account's request and the ether is the account's (two
  requests in one `claimWithdrawals`, with the hints the queue's own
  `findCheckpointHints` gives).
  `claimWithdrawalsTo` names a recipient and is refused. A stranger's claim
  of the account's request is refused by the queue. Before the
  finalization the mandate accepts the claim and the queue refuses it: the
  operation is included, nothing is paid, and its gas is spent. The
  finalization itself is Lido's step and is made in the test in Lido's
  name.
- **EigenLayer's way out.** `queueWithdrawals` takes the account's own
  shares into a withdrawal of the account's; after the delay (100,800
  blocks on that day) `completeQueuedWithdrawal` pays the stETH back to the
  account. The field that names a withdrawer is ignored: the withdrawal
  stays its staker's, and nobody else completes it. `delegateTo` is not
  listed and is refused.
- **ether.fi's claim.** After ether.fi finalizes a request (an NFT at
  `0x7d5706f6ef3F89B3951E23e557CDFBC3239D4E2c`), `claimWithdraw(uint256)`
  pays its ether to the request's owner, and `batchClaimWithdraw(uint256[])`
  does so for several (two in the test): the agent claims the account's
  requests and the ether is the account's. Whoever makes the claim, the
  owner is paid: a stranger's claim of the account's request goes through
  and pays the account. The request's own `transferFrom`, and a new
  request by the allow-list, are refused. The finalization is ether.fi's
  step and is made in the test in the name of its admin contract.
- **A Curve crypto pool** (tricrypto2,
  `0xD51a44d3FaE010294C616388b506AcdA1bfAAE46`): WETH for USDT by
  `exchange(uint256,uint256,uint256,uint256)`, to the account. The form
  with a flag for native ether is not listed.
- **A Curve stableswap-ng pool** (PYUSD and USDC,
  `0x383E6b4437b59fff47B619CBA855CA29342A8559`): USDC for PYUSD by the
  classic `exchange`, to the account. The form with a receiver is not
  listed: the pool pays whoever is named there.

```sh
cd contracts
FORK_ETHEREUM_RPC_URL=<an Ethereum RPC> \
    forge test --evm-version osaka --match-path test/FurtherRecipes.t.sol --match-test 'test_recipe|test_real'
```

### Aave V3 on Base Sepolia, verified

An agent supplies test USDC to Aave's pool and withdraws it, under a
mandate that lists the token's `approve` (within 100 USDC an operation and
300 in all) and the pool's two compact calls, and nothing else
[V `contracts/test/AaveRecipe.t.sol`, run on a fork of Base Sepolia on
2026-11-26 against the pool `0x8bAB6d1b75f19e9eD9fCe8b9BD338844fF79aE27`
and its reserve `0xba50Cd2A20f6DA35D788639E581bca8d0B5d4D5f`: 4 tests pass].

| What the test shows | Result |
|---|---|
| A supply of 100 USDC, as three calls in one operation | the aTokens are the account's; no allowance stands; 100 is charged |
| A withdrawal of 40, then of everything, each one call | the USDC is the account's again; nothing is charged |
| Over the cap an operation; over the budget after three supplies | refused, although the account holds the money |
| The supply without the closing `approve(pool, 0)` | refused |
| `supply(asset, amount, onBehalfOf, …)` for somebody else, or for the account itself | refused: the function is not on the list |
| `withdraw(asset, amount, to)` to somebody else; a borrow; a transfer of the aToken | refused |
| The compact forms called by another address | they act for that caller: there is no argument to point elsewhere |
| The form with `onBehalfOf` put on the list, once, on purpose | the supply for somebody else goes through, and the test fails |

```sh
cd contracts
FORK_BASE_SEPOLIA_RPC_URL=<an RPC of Base Sepolia> \
    forge test --evm-version osaka --match-contract AaveRecipeTest
```

Without the variable the tests are skipped; CI has no RPC.

**The compact argument** is one word (Aave's `CalldataLogic`): the
reserve's id in the low 16 bits, the amount in the next 128. USDC is
reserve 0 on Base Sepolia, so a supply of 100 USDC (100,000,000 units) is
`0xf7a73840` followed by the word `100000000 << 16`. The widest amount in a
withdrawal means "everything".

**The compact forms were not run on a chain:** this test runs on a fork.
Aave by rules was run on Sepolia itself
([the runs of 2026-11-27](#on-a-chain-the-runs-on-sepolia-of-2026-11-27)).

## A swap at Uniswap's router: deployed, and run on Sepolia

A swap names a recipient, so it cannot go on an allow-list. It goes through
a venue instead, like an order: the mandate names a decoder with the
owner's pairs and their lowest prices, and the decoder
(`SwapRouter02Decoder`) judges a call instead of an order
([`CONTRACTS.md`](CONTRACTS.md#swaprouter02decoder)).

- **What the agent names:** the two tokens, the pool's fee tier, the
  amount sold and the least bought. Nothing else.
- **What is written in:** the bought token goes to the account; no native
  value; no price limit.
- **Two calls in one operation:** the swap's registration at the policy,
  then the router call the decoder built, byte for byte. Any other call at
  the router, or the same call with another recipient or for less, is
  refused.
- **The owner approves the router once,** as for CoW's relayer. The router
  takes tokens from its own caller only, and the agent reaches it through
  the decoder alone.
- **What is charged:** the amount sold, to the sold token's `maxPerOp` and
  budget, when the swap is registered. A swap that reverts (the market
  moved under the least bought) is still charged; with a `period` the
  budget renews.

[V `contracts/test/SwapRouter02.t.sol`: under a mandate with a stand-in
router, and `SwapRouter02ForkTest` on a fork of Base Sepolia on 2026-11-26
against Uniswap's router `0x94cC0AaC535CCDB3C01d6787D6413C739ae12bc4` and
the pool `0x46880b404CD35c165EDdefF7421019F8dD25F4Ad`: wrapped ether sold
for the test dollar, to the account, charged; another recipient, the
router's `multicall` around the same swap, an amount of zero, more than the
cap and a price under the owner's lowest are each refused.]

```sh
cd contracts
FORK_BASE_SEPOLIA_RPC_URL=<a Base Sepolia RPC> \
    forge test --evm-version osaka --match-contract SwapRouter02ForkTest
```

The CLI makes the swap, and the phone's core shows the venue's terms to the
owner [V `swaps_under_a_mandate` and
`the_phone_reads_a_swap_config_as_the_decoder_does` in the CLI's local-chain
tests, with a stand-in router]:

```sh
agent-signer order swap --agent agent.json \
    --sell <token> --buy <token> --sell-amount <units> --buy-amount <least units> --fee 3000
```

In the config the venue is `{"kind": "uniswap", "decoder": …, "pairs": […]}`
([`AGENT_CONFIG.md`](AGENT_CONFIG.md)).

**Deployed on Sepolia and Base Sepolia on 2026-11-27,** with the policy
that admits a decoder's call; the phone's core names the venue there
([`DEPLOYMENTS.md`](DEPLOYMENTS.md)). The first swap through it on a
chain was made on Sepolia on 2026-11-27
([the runs](#on-a-chain-the-runs-on-sepolia-of-2026-11-27)). On BNB
Smart Chain testnet the same decoder, built for PancakeSwap's SmartRouter,
made the first swap there on 2026-12-20
([the run](#on-a-chain-the-first-run-on-bnb-smart-chain-testnet-2026-12-20)).
On Arbitrum Sepolia the decoder created with that chain's router made the
first swap there the same day, its gas paid in USDC through Circle's
paymaster ([the run](#on-a-chain-the-first-run-on-arbitrum-sepolia-2026-12-20)).
One pool and an exact amount sold only: paths through several
pools, exact-output swaps and the router's v2 functions are not allowed.

## With a rule for each argument: deployed for two contracts, and run on Sepolia

These are the same protocols' other functions, and whole families of
protocols, whose calls name a beneficiary. `CallRulesDecoder` holds each
argument word of a call to a rule the owner wrote: the word is the account,
or a value the owner set, or at most a bound, or an amount that is charged,
or the agent's to choose ([`CONTRACTS.md`](CONTRACTS.md#callrulesdecoder)).
One decoder is deployed for each contract; the mandate names it as a venue
with its rules, and a call is two legs of one operation, like a swap.

**Aave's functions that name a beneficiary, verified.** `supply(asset,
amount, onBehalfOf, referralCode)` with the asset set, the amount charged,
`onBehalfOf` the account and no referral; `withdraw(asset, amount, to)`
with the asset set and `to` the account
[V `contracts/test/CallRules.t.sol`, `PoolForkTest` and the five
`PoolOn…Test` contracts, each on a fork of its chain against Aave's pool
there: the agent supplies and the aTokens are the account's; a supply for
somebody else, a withdrawal to somebody else, a borrow and an amount over
the cap are refused]. These are the only forms the pools of Ethereum, BNB
Chain and Sepolia have, so with the rules an agent can use Aave there too.

**Aave V3, network by network.** Which forms a pool has was read in the
code of each pool's implementation on 2026-11-27 (the selectors
`0xf7a73840` and `0x617ba037`).

| Network | Aave V3's pool | Compact forms: the allow-list alone | Forms with a beneficiary: rules |
|---|---|---|---|
| Ethereum | `0x87870Bca3F3fD6335C3F4ce8392D69350B4fA4E2` | not in the pool | **[V]** with USDC, 2026-11-27 |
| BNB Chain | `0x6807dc923806fE8Fd134338EABCA509979a7e0cB` | not in the pool | **[V]** with USDC, 2026-11-27, supplying 100e6 base units of a token of 18 decimals there (0.0000000001 USDC): it shows the rules, not an amount |
| Sepolia | `0x6Ae43d3271ff6888e7Fc43Fd7321a503ff738951` | not in the pool | **[V]** with the pool's test WETH, 2026-11-27, supplying 100e6 base units of a token of 18 decimals (0.0000000001 WETH): it shows the rules, not an amount |
| Arbitrum | `0x794a61358D6845594F94dc1DB02A252b5b4814aD` | in the pool; not run [I] | **[V]** with USDC, 2026-11-27 |
| Base | `0xA238Dd80C259a72e81d7e4664a9801593F98d1c5` | in the pool; not run [I] | **[V]** with USDC, 2026-11-27 |
| Base Sepolia | `0x8bAB6d1b75f19e9eD9fCe8b9BD338844fF79aE27` | **[V]** with the pool's test USDC, 2026-11-26 | **[V]** with the pool's test USDC, 2026-11-26 |

- **Verified means on a fork,** with this build's policy and a rules
  decoder deployed in the test for that pool: one asset, supply and
  withdraw. Nothing was sent to those chains.
- **What it takes on a chain:** a `CallRulesDecoder` deployed for that
  chain's pool (`contracts/script/DeployCallRules.s.sol`), named in the
  mandate with its code hash. Sepolia and Base Sepolia have one for their
  pool since 2026-11-27 ([`DEPLOYMENTS.md`](DEPLOYMENTS.md)); no other
  chain has, and a mainnet gets one only from an audited release (house
  rule 3).
- **On Sepolia the pool's test USDC, DAI and USDT cannot be supplied:**
  they are above their supply caps (4.9, 6.1 and 4.7 billion supplied
  against caps of 2 billion, read on 2026-11-27), and the pool refuses a
  supply of them whoever makes it. Its test WETH and LINK have no cap.
- **Not verified on any network:** `repay`, the gateway for native ETH,
  the rewards controller.

```sh
cd contracts
FORK_BASE_SEPOLIA_RPC_URL=<a Base Sepolia RPC> \
    forge test --evm-version osaka --match-contract PoolForkTest
FORK_ETHEREUM_RPC_URL=<an Ethereum RPC> FORK_SEPOLIA_RPC_URL=<Sepolia> FORK_ARBITRUM_RPC_URL=<Arbitrum> \
FORK_BNB_RPC_URL=<BNB Chain> FORK_BASE_RPC_URL=<Base> \
    forge test --evm-version osaka --match-contract PoolOn --match-test 'test_fork|test_real'
```

**An ERC-4626 vault, verified.** sDAI on Ethereum
(`0x83F20F44975D03b1b09e64809B757c47f942BEeA`): `deposit(assets,
receiver)` with the assets charged and the receiver the account;
`redeem(shares, receiver, owner)` and `withdraw(assets, receiver, owner)`
with both the receiver and the owner the account, of any amount
[V `ProtocolRecipes.t.sol` `VaultRecipeTest`, on a fork of Ethereum on
2026-11-26: the shares are the account's and the deposit is charged; a
deposit for somebody else, a redeem or a withdrawal to somebody else,
`mint`, and the share token's `transfer` and `approve` are refused. A
redeem or a withdrawal that names another owner is refused too, added
and run on 2026-12-01; with the owner's rule loosened once on purpose,
that test failed].

```json
{"selector": "0x6e553f65", "words": [{"charged": "<asset>"}, "account"]},
{"selector": "0xba087652", "words": ["any", "account", "account"]},
{"selector": "0xb460af94", "words": ["any", "account", "account"]}
```

**USYC, the same rules at a fund's Teller, verified on a fork and run on Arc testnet.** USYC,
the tokenized money-market fund Circle issues, is bought and sold on Arc
testnet at its Teller (`0x9fdF14c5B14173D74C08Af27AebFf39240dC105A`),
whose two functions are the vault's: `deposit(assets, receiver)` takes
USDC and mints USYC (`0xe9185F0c5F296Ed1797AaE4238D26CCaBEadb86C`) to the
receiver, and `redeem(shares, receiver, account)` burns the account's
USYC and pays USDC to the receiver [V the Teller's `asset()` and
`share()`, read on 2026-12-18]. The recipe is the vault's without
`withdraw`: the deposit charged in USDC with the receiver the account; the
redemption of any number of shares, with the receiver and the account the
account. The Teller's other functions, `withdraw` and `mint` among them,
are left out
[V `ProtocolRecipes.t.sol` `UsycRecipeTest`, on a fork of Arc testnet on
2026-12-18: the agent deposits 1 USDC, the shares are the account's and
the deposit is charged, and the redemption brings the USDC back with
nothing charged; a deposit for somebody else, one over the cap, a
redemption to somebody else or of another account's shares, `withdraw`,
`mint`, the Teller called past the rules and the share's own `transfer`
are refused. With the receiver of the deposit, the receiver of the
redemption and its account each loosened once on purpose, that test
failed]. On Arc testnet on 2026-12-19 the agent of the Arc account deposited 1 USDC under these rules and
redeemed the 871245 units it got for 999660 units of USDC, and a deposit for another receiver was refused
([`CIRCLE.md`](CIRCLE.md#usyc-at-its-teller-on-arc-testnet), with each transaction).

```json
{"selector": "0x6e553f65", "words": [{"charged": "<USDC>"}, "account"]},
{"selector": "0xba087652", "words": ["any", "account", "account"]}
```

What sets the fund apart from a vault is that its issuer admits whom it
deals with. The Teller asks Circle's list of permissions
(`0xCC205224862C7641930c87679E98999d23C26113`) about the caller and about
the receiver, and refuses an address it has not admitted with
`NotPermissioned`. On chain the issuer has admitted the address of the Arc account
`0xae7b1a3f214d27C55129896CD92B742C311C8BC8` [V a deposit simulated from
it on 2026-12-18 stops only at the missing allowance of USDC, where on
2026-11-27 it reverted with `NotPermissioned`; from an address never
admitted, and from that account for a receiver never admitted, it reverts
with `NotPermissioned`; and
`test_real_usyc_theTellerRefusesWhomTheIssuerDidNotAdmit`]. That gate does
not replace the receiver's rule: among the addresses the issuer admitted,
the Teller credits and pays whichever one the caller names
[V `test_real_usyc_theTellerCreditsWhoeverIsNamed`]. The test's account
is new, so in the test the list answers yes for it, and for a second
address. The fund is for qualified investors outside the United States; this
recipe says what an agent can do once an account is admitted, not who may
hold it.

The allowance goes as for CCTP below: the owner's install approves the
Teller for one budget of USDC, and the agent approves nothing. Arc moves
USDC through a precompile of its own, so the test runs under Arc's
Foundry, not the standard one:

```sh
cd contracts
FORK_ARC_TESTNET_RPC_URL=https://rpc.testnet.arc.io \
    arc-forge test --network arc --evm-version osaka --match-contract UsycRecipeTest --match-test 'test_recipe|test_real'
```

On Arc testnet the decoder for the Teller is deployed since 2026-12-19,
`0x98E846cf22F0Cbe3485C633e44f0A04d67CC1438` ([`DEPLOYMENTS.md`](DEPLOYMENTS.md)),
and the phone's core names it from 0.3.16 on; the mandate and the agent's
runs are prepared and not yet made: [`CIRCLE.md`](CIRCLE.md#usyc-at-its-teller-on-arc-testnet).

**Circle's CCTP, verified.** `depositForBurn` at the V2 messenger on Base
Sepolia (`0x8FE6B999Dc680CcFDD5Bf7EB0974218be2542DAA`): the amount charged,
the destination chain set, the recipient the account's own address there,
the token set, no caller named for the other side, no fee, standard
finality [V `ProtocolRecipes.t.sol` `CctpRecipeTest`, on a fork of Base
Sepolia on 2026-11-26: 50 USDC leave the account and the token's supply,
and are charged; another recipient, another chain, a fee, a caller for the
other side, the form with a hook and an amount over the cap are refused].
The recipient "the account" is the same address on the other chain.
Transfers out of Arc testnet to the account's own address on Base Sepolia,
and three from Base Sepolia into Arc testnet, each burned and minted, are
on [`CIRCLE.md`](CIRCLE.md#cctp-into-arc-testnet-2026-12-18).

**What stands at the account's own address on the other chain decides.**
Two cases, and the owner reads which one holds before putting a bridge on
a mandate: the code at the address on the destination chain, and the key
of its root validator there.

**No account there yet: the address is the account as it was created, not
as it is now.** An account created on the other chain from the same
creation data starts there with the **first** root key and the **first**
mandate for the **first** agent key, whatever was changed since on the
chain the funds come from. After a root handover, a key rotation or a
revoke on the source chain:

- the bridged funds sit under the root key of creation time, not the
  current one;
- the first mandate is live there with fresh budgets: the first agent key
  alone can deploy the account there and act in it, and a rotation or a
  revoke made on the source chain does not hold there.

The loss is bounded by what the source chain's token limit lets the agent
bridge in a period. An account created from the owner's key alone
(`ownerKeyOnly`, [`AGENT_CONFIG.md`](AGENT_CONFIG.md)) has no mandate in
its creation data, which narrows this to the root key of creation time; it
does not remove it [I, for this paragraph and the list above: read from
what the creation data holds; no test creates a counterpart after a
change].

**So towards a chain where the account does not exist, a bridge recipe is
for an account as it was created.** For an account whose root or mandate
has changed since its creation it is not offered: leave the bridge out of
such a mandate. Its recipient on the other chain would be an account under
the root key of creation time, with the first mandate live. A rule that
held the recipient to another address the owner names was weighed and is
not built
([#283](https://github.com/postcryptum-research/agent-keys/issues/283)).

**The account exists there: the funds arrive in it as it is on that
chain.** An address that holds code is not created again, so the creation
data decides nothing any more [I: the factory deploys by CREATE2, which
fails at an address that holds code]. The funds sit under the root key the
account has on the destination chain, and the agent can do with them what
the mandates installed there allow; a mandate rotated or a root handed
over on the source chain does not move where they land. The condition is
then the destination's root: it must be a key of the owner. Where it is,
the recipe is offered whatever has changed on the source chain since the
account's creation. Run so on 2026-12-18: an account on Base Sepolia whose
mandate had been rotated since its creation sent USDC three times to its
own address on Arc testnet, where the account has stood since 2026-11-27
with its root on the owner's phone [V
[`CIRCLE.md`](CIRCLE.md#cctp-into-arc-testnet-2026-12-18)].

```json
{"selector": "0x8e0250ee", "words": [{"charged": "<USDC>"}, {"is": "<destination domain>"}, "account",
                                    {"is": "<USDC>"}, {"is": "0"}, {"atMost": "0"}, {"is": "2000"}]}
```

With one rule of a recipe loosened at a time (the recipient, the chain or
the fee of the bridge; a receiver of the vault), its test fails: the
refusals are the rules' doing.

**A bid for an NFT at Seaport, verified in the contracts.**
`SeaportBidDecoder` lets an agent bid for one item of a collection the
owner listed, at no more than the collection's highest price, within the
token's cap and budget: a named item or any item of the collection, with
any fees inside the price. Their recipients and amounts are the agent's to
write: a fee may be the whole price, paid to anyone, and the decoder does
not hold that it goes to a marketplace or a creator; the account never pays
more than the price. Whichever way the bid is filled,
the account pays the price and gets the item [V `SeaportTrading.t.sol`
`SeaportRealTest`, against Seaport's own code on a fork of Base Sepolia on
2026-11-27]. The owner lists a collection as a pair: the token paid, the
collection, and "at least one item for each <highest price> of the token".
A collection must say itself that it is an ERC-721: Seaport does not check,
and would take a token listed as a collection in its units. The decoder's
`checkConfig` asks each collection; neither `judge` nor the policy's
install calls it, and the CLI does, before a mandate with a Seaport venue
is made (#341). What else the owner should know is in
[`docs/CONTRACTS.md`](CONTRACTS.md#seaportbiddecoder): an order can be
validated at Seaport and then no longer asks the account, so what stops it
is taking the conduit's allowance back, which `permission revoke` does; the
allowance goes to a marketplace's conduit; with a bid for any item the
seller picks the item. The decoder is deployed on Sepolia and Base Sepolia
since 2026-11-27; the phone shows a mandate of bids from its core 0.3.12
on, and no tool of ours builds a bid (#359).

**Six more by rules, verified on Ethereum** [V
`contracts/test/MoreRecipes.t.sol`, on a fork of Ethereum on 2026-11-27;
each also with what the rules refuse].

- **Morpho Blue** (`0xBBBBBbbBBb9cC5e90e3b3Af64bdAF62C37EEFFCb`). Markets
  are permissionless, so the rules pin the market itself, its five words.
  A supply for the account with no callback data; a withdrawal from the
  account's position to the account. Another market, another beneficiary,
  callback data, `setAuthorization` and `borrow` are refused; Morpho itself
  credits whoever is named.

```json
{"selector": "0xa99aad89", "words": [{"is": "<loan token>"}, {"is": "<collateral token>"}, {"is": "<oracle>"},
                                    {"is": "<rate model>"}, {"is": "<loan-to-value>"}, {"charged": "<loan token>"},
                                    {"is": "0"}, "account", {"is": "0x120"}, {"is": "0"}]},
{"selector": "0x5c2bea49", "words": [{"is": "<loan token>"}, {"is": "<collateral token>"}, {"is": "<oracle>"},
                                    {"is": "<rate model>"}, {"is": "<loan-to-value>"}, "any", "any", "account", "account"]}
```

- **Two more ERC-4626 vaults** by the three rules of sDAI above: a
  MetaMorpho vault (`0xBEEF01735c132Ada46AA9aA4c54623cAA92A64CB`, USDC) and
  Sky's savings vault (`0xa3931d71877C0E7a3148CB7Eb4463524FEc27fbD`, USDS).
  For these and the three vaults below, a foreign receiver (of a deposit,
  a redeem and a withdrawal) and a foreign owner are each refused (the
  owner since 2026-12-01, the withdrawal's receiver since 2026-12-03).
- **Lido's withdrawal queue** (`0x889edC2eDab5f40e902b864aD4d7AdE8E412F9B1`):
  `requestWithdrawals(amounts, owner)` with the request held to the account
  and the list to one amount, charged in stETH. The queue gives the request
  to whoever is named. Claiming it later needs Lido's finalization and was
  not run.

```json
{"selector": "0xd6681042", "words": [{"is": "0x40"}, "account", {"is": "1"}, {"charged": "<stETH>"}]}
```

- **The Base bridge on Ethereum**
  (`0x3154Cf16ccdb4C6d922629664174b904d80F2C35`): `bridgeERC20To` with both
  tokens set, the recipient the account's own address on Base, a bound on
  the gas for the other side and no extra data; the amount charged. As
  with CCTP above, where no account stands at that address on Base yet, it
  is the account as it was created: its first root key and its first
  mandate, whatever changed since on Ethereum [I, as for CCTP above]. The
  test sees the token locked in the bridge on Ethereum; the mint on Base
  was not run.

```json
{"selector": "0x540abf73", "words": [{"is": "<token here>"}, {"is": "<token on Base>"}, "account",
                                    {"charged": "<token here>"}, {"atMost": "200000"}, {"is": "0xc0"}, {"is": "0"}]}
```

- **Aave V3's `repay`** with the debt held to the account's own.

```json
{"selector": "0x573ade81", "words": [{"is": "<asset>"}, {"charged": "<asset>"}, {"is": "2"}, "account"]}
```

- **Compound v3's `supplyTo` and `withdrawTo`,** each held to the account.

```json
{"selector": "0x4232cd63", "words": ["account", {"is": "<asset>"}, {"charged": "<asset>"}]},
{"selector": "0xc3b35a7e", "words": ["account", {"is": "<asset>"}, "any"]}
```

**A liquidity position at Uniswap v3, verified** [V
`FurtherRecipes.t.sol` `UniswapPositionRecipeTest`, on a fork of Ethereum
on 2026-11-27, at the position manager
`0xC36442b4a4522E871399CD717aBDD847Ab11FE88` and the pool of USDC and WETH
at 0.05%]. `mint` with the pool (both tokens and the fee), the range and
the recipient set: the position is the account's. `collect` with the
recipient the account. `decreaseLiquidity` names nobody: what it frees
stays owed to the position until it is collected. The agent provides,
takes all of it out and collects it, and the tokens are back in the
account. A position for somebody else, another token, fee or range, more
than a bound, a collection to somebody else, and the position's own
`transferFrom` and `approve` are refused.

```json
{"selector": "0x88316456", "words": [{"is": "<token0>"}, {"is": "<token1>"}, {"is": "<fee>"},
                                    {"is": "<lower tick>"}, {"is": "<upper tick>"},
                                    {"charged": "<token0>"}, {"atMost": "<the most of token1>"},
                                    "any", "any", "account", "any"]},
{"selector": "0xfc6f7865", "words": ["any", "account", "any", "any"]},
{"selector": "0x0c49ccbe", "words": ["any", "any", "any", "any", "any"]}
```

Three things to know about it:

- **A `mint` pulls two tokens and a call charges one.** The first token's
  amount is charged against its limit. The second token's is held by the
  bound on its word, for one call. Its allowance comes one of two ways:
  the owner gives the position manager a standing one, which is then its
  budget in all; or the agent's operation opens it and takes it back,
  `order call --allow <second token>:<position manager>:<amount>`, and the
  mandate charges that amount under the second token's own limit, so both
  tokens are bounded by the policy. For the second way the mandate limits
  the second token and lets the agent approve it
  ([#242](https://github.com/postcryptum-research/agent-keys/issues/242)).
  [V for the CLI and the policy on a local chain, with a stand-in venue
  that pulls a token its rules do not charge:
  `a_call_with_rules_brings_the_allowance_of_a_token_it_does_not_charge`
  in the CLI's `anvil_cli` tests. A two-token `mint` at Uniswap's own
  position manager was not run this way.]
- **A tick is a signed number.** Its word is the 256-bit two's complement:
  a negative tick is written as that number in the config.
- **`increaseLiquidity` is left out.** The position manager takes the
  caller's tokens into any position, whoever owns it [V
  `test_real_uniswapPosition_anIncreaseFeedsAnybodysPosition`]. Give it
  only with the position's number set as a value.

**ether.fi's withdrawal request, verified** [V `FurtherRecipes.t.sol`
`EtherFiRequestRecipeTest`, the same day]. `requestWithdraw(recipient,
amount)` at the pool `0x308861A430be4cce5502d0A12724771Fc6DaF216` takes
eETH from the account and gives the request to `recipient`: the rules hold
the recipient to the account and charge the amount. A request for
somebody else and one over the cap are refused; the pool gives the request
to whoever is named. Its claim is on the allow-list, above.

```json
{"selector": "0x397a1b28", "words": ["account", {"charged": "<eETH>"}]}
```

**Three more vaults by the rules of sDAI, verified** [V
`FurtherRecipes.t.sol`, the same day]: a Yearn v3 vault
(`0xBe53A109B494E5c9f97b9Cd39Fe969BE68BF6204`, USDC), Aave's wrapped aToken
for USDC (`0xD4fa2D31b7968E448877f69A96DE69f5de8cD23E`) and Ethena's staked
USDe (`0x9D39A5DE30e57443BfF2A8307A4256c8797A3497`). Staked USDe's `redeem`
and `withdraw` work while its cooldown is zero, as it was that day; with a
cooldown set, leaving goes by `cooldownShares` and `unstake(receiver)`,
which these rules do not hold.

**What is left,** each `[I]` until its test exists, or struck:

| Opens with | What |
|---|---|
| One word = the account | staked USDe's `unstake(receiver)` after a cooldown |
| **Not possible with rules as they are** | Aave's gateway for native ETH and the Base bridge's `bridgeETHTo`: they are paid in native value, and a call under rules carries none [V `test_poolRules_whatIsNotListedIsRefused` in `contracts/test/CallRules.t.sol`]. They need a decoder that judges a value |
| A decoder of its own | other swaps at a router (several pools, exact output, v2 pools, other routers); Seaport listings (a bid has its decoder, below); GMX orders; Uniswap v4; Balancer; Pendle |

The CLI makes such calls, and the phone's core shows the owner each
function with the rule for every argument [V
`calls_with_rules_under_a_mandate` and
`the_phone_reads_a_rules_config_as_the_decoder_does` in the CLI's
local-chain tests, with a stand-in pool]. Aave's supply for one asset and
the account only, in a config's `venues`:

```json
{"kind": "rules", "decoder": "<the decoder for the pool>", "codeHash": "<its code hash>",
 "functions": [
   {"selector": "0x617ba037", "words": [{"is": "<asset>"}, {"charged": "<asset>"}, "account", {"is": "0"}]},
   {"selector": "0x69328dec", "words": [{"is": "<asset>"}, "any", "account"]}]}
```

```sh
agent-signer order call --agent agent.json --data <calldata of the supply>
```

The owner's screen then reads, for the supply: the first argument exactly
the asset, the second an amount charged to the asset's budget, the third
this account, the fourth exactly 0; and for the withdrawal's amount, in
bold, "anything — the agent picks it", with a warning. The withdrawal
charges no token, so the screen also says under it, in bold, "Charged:
nothing — this call counts against no budget", with a warning of its own
(#282).

**Deployed for two contracts on each test network on 2026-11-27:** Aave
V3's pool and CCTP's messenger, on Sepolia and on Base Sepolia; the phone's
core names both ([`DEPLOYMENTS.md`](DEPLOYMENTS.md)). Both were used on
Sepolia on 2026-11-27: a supply and a withdrawal at Aave, a transfer by
CCTP ([the runs](#on-a-chain-the-runs-on-sepolia-of-2026-11-27)).

Without its rules none of these is safe on a mandate. A pull-side function
(`supply`, `deposit`) left unpinned loses at most what the token's budget
charged, but it turns the budget into a payment to anyone, past the payee
list. A release-side function (`withdraw`, `redeem`, `claim` with a
recipient) moves what the account already holds in the protocol, and
nothing in the mandate bounds that.

## On a chain: the runs on Sepolia of 2026-11-27

Everything above this section's date was shown on forks. On 2026-11-27
(UTC) it ran on Sepolia itself, through the policy and the decoders
deployed that day ([`DEPLOYMENTS.md`](DEPLOYMENTS.md)), on the account of
the first live order, `0xeAb60Ce78Af6e62E268dfF4af9186b7C61c2bcEd`
([`TRADING_WALKTHROUGH.md`](TRADING_WALKTHROUGH.md)).

**The owner's step, once.** One operation, approved on the phone (the
Android owner app 0.4.4, core 0.3.5), removed the account's earlier
permission and installed a mandate on the policy
`0xdA16ba0d5C8aC6D5599A444c1e1e3bCD6c97c0C6` with five venues: CoW Swap,
1inch, Uniswap, rules for Aave V3's pool, rules for CCTP's messenger; a
cap and a budget for WETH, USDC and Aave's test LINK; one allowance to
each venue's spender; and Aave's test faucet on the allow-list. The phone
showed each venue from its build's facts, the two tokens it knows by name
and the third by its address, and one warning: the amount of a withdrawal
from Aave is the agent's to choose
[V [`0x3c140c6b36dec2d83586930ec517cf7c4d23c9177444cb140b6ac1f569ea20b0`](https://sepolia.etherscan.io/tx/0x3c140c6b36dec2d83586930ec517cf7c4d23c9177444cb140b6ac1f569ea20b0), 5,331,697 gas].

**The agent's steps,** each signed by the agent's key in the secure
hardware of the machine it runs on, each through the policy [V the
transactions; every one succeeded]:

| What the agent did | Transaction | What it did on the chain |
|---|---|---|
| a call on the allow-list: Aave's test faucet | [`0x0f3e6e678c49366f0f1b2aa5f1acced2c36abed1a8912c8fef0ce6ab279c040a`](https://sepolia.etherscan.io/tx/0x0f3e6e678c49366f0f1b2aa5f1acced2c36abed1a8912c8fef0ce6ab279c040a) | 200 test LINK minted to the account |
| a supply to Aave V3, by rules | [`0x426a010da476eb45302025724b2b1bf62538478a87da52cc32dd6d1ecba65e59`](https://sepolia.etherscan.io/tx/0x426a010da476eb45302025724b2b1bf62538478a87da52cc32dd6d1ecba65e59) | 100 LINK supplied with the account as beneficiary; the aLINK is the account's; 100 LINK charged |
| a withdrawal from Aave V3, by rules | [`0xb51f058a1cca46fd55ccf9de33592b2d9d4da1cb2010e54dfb950029b6409c99`](https://sepolia.etherscan.io/tx/0xb51f058a1cca46fd55ccf9de33592b2d9d4da1cb2010e54dfb950029b6409c99) | 40 LINK back to the account; nothing charged |
| a bridge transfer by CCTP, by rules | [`0xfd8b7209986aed74d7cee6a0534c3af83e6f4033a05c77fb583043ce42c35be9`](https://sepolia.etherscan.io/tx/0xfd8b7209986aed74d7cee6a0534c3af83e6f4033a05c77fb583043ce42c35be9) | 5 USDC burned for the account's own address on Base Sepolia (CCTP's domain 6) [V the messenger's event in that transaction: the depositor and the recipient are the account, the destination is 6]; 5 USDC charged |
| a swap at Uniswap's SwapRouter02 | [`0x19c78c6a8cd1dd8a873ea612ad887e51f60298de9ffd22ef9355781b6e7e9706`](https://sepolia.etherscan.io/tx/0x19c78c6a8cd1dd8a873ea612ad887e51f60298de9ffd22ef9355781b6e7e9706) | 0.0002 WETH for 8.583915 USDC through the 0.05% pool, the least accepted being 4 USDC; 0.0002 WETH charged |
| a 1inch limit order | [`0x8a5705b688ff989d68f8a39e85ed5698fbe4b521f6891a4948f9e29ef85f5537`](https://sepolia.etherscan.io/tx/0x8a5705b688ff989d68f8a39e85ed5698fbe4b521f6891a4948f9e29ef85f5537) | the order registered and charged; the account answers `isValidSignature` for its hash `0x1e361b72b3bb06be8c9a7bedcad4ac70c49cb7ce03225f416f5b7494cd8423ba` with the magic value, and refuses another digest with the same signature |
| a CoW Swap order under the new policy | [`0x2bde34e2dbbf492e91812951baa5f188250b32d19412e0d9b5ac7b3be7ad9582`](https://sepolia.etherscan.io/tx/0x2bde34e2dbbf492e91812951baa5f188250b32d19412e0d9b5ac7b3be7ad9582) | the order registered and charged; CoW's order book took it, and a solver filled it within a minute: 0.0002 WETH for 7.903168 USDC [V [`0x8e7a877606cad11b83792a08e41432030d6a1eae312b18694a000f042dda069b`](https://sepolia.etherscan.io/tx/0x8e7a877606cad11b83792a08e41432030d6a1eae312b18694a000f042dda069b)] |

**Refused, before anything was sent** (the CLI puts a call to the venue's
decoder first, and the decoder refused): a supply to Aave on behalf of
another address; a CCTP transfer for another recipient; a CCTP transfer to
another chain than the one the owner set.

**The other side of the bridge.** Circle attested the burn about an hour
later, and the attestation was delivered to the message transmitter on Base
Sepolia, which anyone may do: 5 USDC were minted there to the account's
address [V
[`0xa145a77742a009b57bb24e51530d22b2c1aae0a9e65fbf40e40a5dfd46d084a5`](https://sepolia.basescan.org/tx/0xa145a77742a009b57bb24e51530d22b2c1aae0a9e65fbf40e40a5dfd46d084a5),
2026-11-27 10:15:43 UTC; the balance read afterwards]. The account does not
exist on Base Sepolia yet: the USDC waits at its address, which the same
creation data gives there. That creation data names the account's first
owner key, and on Sepolia root went to the phone's key after the account
was created ([`TRADING_WALKTHROUGH.md`](TRADING_WALKTHROUGH.md), step 4).
An account created on Base Sepolia from it starts with that first owner
key as root and the first mandate live for the first agent key: the USDC
there is under the creation-time root, not the phone's key that is root on
Sepolia now [I: no account was created on Base Sepolia from it] ([above](#with-a-rule-for-each-argument-deployed-for-two-contracts-and-run-on-sepolia)).

**The mandate's counters afterwards** [V `permission show`]: WETH 0.0006 of
0.001, USDC 5 of 10, LINK 100 of 300, and 0.000111 ETH of gas against the
native budget.

**Not done in this run.**
- The 1inch order was sent to no order book and had no taker: its fill at
  the router is shown on a fork only.
- No ERC-7562 trace was taken of these operations on the chain; the same
  kinds of operation are traced on a local chain
  ([`FUZZING.md`](FUZZING.md)).
- One account, one chain, small amounts, one run of each.

## On a chain: three recipes on Sepolia, later that day

[V] The same account, `0xeAb60Ce78Af6e62E268dfF4af9186b7C61c2bcEd`, under a
new mandate its owner approved on the phone on 2026-11-27 (the Android
owner app 0.4.6, core 0.3.7): [`0xfd5600c4dba49acaab5697749ce2e776dc66961d2efd38d128cb5e5868ee1b97`](https://sepolia.etherscan.io/tx/0xfd5600c4dba49acaab5697749ce2e776dc66961d2efd38d128cb5e5868ee1b97).
It replaced the mandate of the runs above, took back the allowances of the
two venues that left (CoW Swap, 1inch), and added calls by rules at two
contracts whose decoders were deployed that day
([`DEPLOYMENTS.md`](DEPLOYMENTS.md)): Compound v3's USDC market
`0xAec1F48e02Cfb822Be958B68C7957156EB3F0b6e` and Uniswap v3's position
manager `0x1238536071E1c677A632429e3655c799b22cDA52`; and, on the
allow-list, Lido's wrapper on Sepolia
`0xB82381A3fBD3FaFA77B3a7bE693342618240067b`.

**The agent, eight times:**

| What | Transaction | Result |
|---|---|---|
| Lido: 0.001 ETH sent to the wrapper | [`0x09ba34e6f0ebc930f01e6e102d92dcfbf4993e83a85e71067b1b7b41cd5f9fad`](https://sepolia.etherscan.io/tx/0x09ba34e6f0ebc930f01e6e102d92dcfbf4993e83a85e71067b1b7b41cd5f9fad) | staked and wrapped: 0.000963653100270615 wstETH to the account |
| Lido: `unwrap`, all of it | [`0x393e52ac78ec0e80fb67c9e9de0cb899e3f58778061806b779eba8a3a2fdab15`](https://sepolia.etherscan.io/tx/0x393e52ac78ec0e80fb67c9e9de0cb899e3f58778061806b779eba8a3a2fdab15) | 0.000999999999999998 stETH to the account |
| Lido: `wrap`, with the allowance for one operation | [`0x6492a62c92d1c8ad9662a73923f867da15f277f6c72c07a32afcae22bca28947`](https://sepolia.etherscan.io/tx/0x6492a62c92d1c8ad9662a73923f867da15f277f6c72c07a32afcae22bca28947) | wstETH again; no allowance left |
| Compound v3 by rules: `supplyTo`, 5 USDC for the account | [`0x5b7a13fe4a8050ff52872db4b950d8d52351b565af95b4d1598088de48b82b8f`](https://sepolia.etherscan.io/tx/0x5b7a13fe4a8050ff52872db4b950d8d52351b565af95b4d1598088de48b82b8f) | the supply is the account's; charged |
| Compound v3 by rules: `withdrawTo`, 2 USDC to the account | [`0x8c2953f7235c79165384b59daf039cf20c1cdc21937f3bd84d2cbff3dfd0612f`](https://sepolia.etherscan.io/tx/0x8c2953f7235c79165384b59daf039cf20c1cdc21937f3bd84d2cbff3dfd0612f) | 2 USDC back |
| Uniswap v3 by rules: `mint`, 5 USDC in the set range | [`0xd56ce389caf36469a0833ba2e34d51663b1b900f25d8b28d145e5cab5d415ac0`](https://sepolia.etherscan.io/tx/0xd56ce389caf36469a0833ba2e34d51663b1b900f25d8b28d145e5cab5d415ac0) | position 235079 is the account's; charged |
| Uniswap v3 by rules: `decreaseLiquidity`, all of it | [`0xaba6daab76621f2292e231b0d3e941c4e059c64236e7b53d72ff79015f1eadb0`](https://sepolia.etherscan.io/tx/0xaba6daab76621f2292e231b0d3e941c4e059c64236e7b53d72ff79015f1eadb0) | the position is empty |
| Uniswap v3 by rules: `collect`, to the account | [`0x1a292d4d07c20baf32320790aaf09a822ab931088a4e71676487b1083a231767`](https://sepolia.etherscan.io/tx/0x1a292d4d07c20baf32320790aaf09a822ab931088a4e71676487b1083a231767) | 4.999999 USDC back in the account |

Each receipt was read afterwards: every operation succeeded. Refused
before sending, by the rules: a supply for another address (its first
argument) and a position for another recipient (its tenth).

**What it does not show.** The position is one-sided: a range above the
price, which takes the first token only, with the second token's word held
to zero. A position of two tokens was not run: at the time a call under
rules brought no allowance of a second token from the CLI; `order call
--allow` does since
([#242](https://github.com/postcryptum-research/agent-keys/issues/242)),
and that run has not been repeated with it.
Lido's withdrawal queue is paused on Sepolia, so a request and a claim
cannot be run there. One run of each, small amounts.

**Moved to the divided policy.** [V] On 2026-11-28 the owner moved this
mandate, with the same terms, to the policy deployed that day
([`DEPLOYMENTS.md`](DEPLOYMENTS.md)), approved on the phone (the Android
owner app 0.4.8, core 0.3.10): permission `0x72637031` removed and
`0x72637032` installed, with each venue's allowance given again, in
[`0xb841f315f7e346fb4bd2e554e005c5830788ec2b96692649d3d27b1ff9861c57`](https://sepolia.etherscan.io/tx/0xb841f315f7e346fb4bd2e554e005c5830788ec2b96692649d3d27b1ff9861c57).

**A venue's pause voids the orders registered before it (#259).** [V] The
same day the owner added CoW Swap to that mandate (`0x72637032` removed,
`0x72637033` installed: WETH for USDC, never below 20 USDC per 0.001 WETH,
orders living at most 30 minutes) and named a guardian, both approved on
the phone. The agent's operations were signed by its key, paid by the
account and relayed by the CLI's own `handleOps`; the guardian's two
transactions came from the guardian's address. The order asked 100 USDC
for 0.0002 WETH, far above the market, so that it would stay unfilled and
end by itself.

| Step | Result |
|---|---|
| CoW Swap added to the mandate | [`0xf0768dc7b1c86efe84dd98fd2cb70fbe74c7f468dabca972e01ac86df4a6930f`](https://sepolia.etherscan.io/tx/0xf0768dc7b1c86efe84dd98fd2cb70fbe74c7f468dabca972e01ac86df4a6930f) |
| A guardian named: `0x52370eE170c0E2767B32687166791973a0dE7966`, the project's gas wallet, for this run | [`0xe584def0386b18d4251726f54ba381319e29d74f4b90194e461fecb55c81ad7f`](https://sepolia.etherscan.io/tx/0xe584def0386b18d4251726f54ba381319e29d74f4b90194e461fecb55c81ad7f) |
| The agent registers the order (digest `0x91644f67b416b0d3cb47a093a169be1e122d9c967d524c4b77ce7b229ac488a0`) | [`0x818fe1607ef5750eb59dc7cb0e4a9c782bc8212b54a62de02cc019e53fe66231`](https://sepolia.etherscan.io/tx/0x818fe1607ef5750eb59dc7cb0e4a9c782bc8212b54a62de02cc019e53fe66231) |
| The account vouches for it: `isValidSignature` answers `0x1626ba7e`, what CoW checks before it settles | read |
| The guardian pauses CoW Swap's decoder in the mandate | [`0x73fe11df0729c0e92ffcd77363be99290bc4603821336b9e76880bc4b9b32935`](https://sepolia.etherscan.io/tx/0x73fe11df0729c0e92ffcd77363be99290bc4603821336b9e76880bc4b9b32935) |
| The account no longer vouches for the registered order: `isValidSignature` reverts with Kernel's `PolicyFailed(0)` | read |
| The agent registers another order: refused in validation (`AA23`, `PolicyFailed(0)`); nothing sent | none |
| The guardian lifts its pause | [`0x15fb05bc080c8a9038eb2fee76fe06ccf96e1f19fba0f2a20e0826aa7d35a44a`](https://sepolia.etherscan.io/tx/0x15fb05bc080c8a9038eb2fee76fe06ccf96e1f19fba0f2a20e0826aa7d35a44a) |
| The account vouches for the first order again, inside its life | read |

The gas wallet, which relayed the operations and sent the guardian's two
transactions, sent only the five above in that window: the refused order
sent nothing. The pause flag reads `true` from the pause's block to the
block before the lift and `false` from the lift's block [V `paused` at
each block].

## On a chain: the first run on BNB Smart Chain testnet, 2026-12-20

On 2026-12-20 (UTC) the first account on BNB Smart Chain testnet (chain
97) was created by its agent's first operation, through this project's
staker; its root went to a phone's owner key; and its agent sold 0.001
WBNB for BUSD at PancakeSwap, under a mandate the owner approved on the
phone. The contracts are those deployed there the day before
([`DEPLOYMENTS.md`](DEPLOYMENTS.md#bnb-smart-chain-testnet-chain-97)).
PancakeSwap's SmartRouter takes SwapRouter02's `exactInputSingle`, so the
swap decoder of [the section above](#a-swap-at-uniswaps-router-deployed-and-run-on-sepolia)
judges a swap there. The CLI was built from
`4423f731f0cdefcba69de5e92076e794300e7d5a` (#532), and the phone ran the
Android owner app 0.4.18 (core 0.3.20). Every operation was delivered by
the CLI's own `handleOps` from the gas wallet
`0x52370eE170c0E2767B32687166791973a0dE7966`, and the account paid its own
gas: no bundler and no paymaster took part.

| Part | What it is |
|---|---|
| The account | [`0xB6fB5D2C5645b01192C6B4FF9b7c9173c5D581AE`](https://testnet.bscscan.com/address/0xB6fB5D2C5645b01192C6B4FF9b7c9173c5D581AE), a ZeroDev Kernel v3.3 account; its address follows from the first owner key, the agent key and the first mandate |
| The first owner key | a hardware-held P-256 key, fingerprint `BGLDH-JLLOO-5AQHG-NIR7J`: root from the account's creation until step 5 |
| The phone's owner key | made in the phone's key hardware by the Android owner app 0.4.18 (core 0.3.20), fingerprint `BN22K-LXC2E-TN746-LD74Z`; it signs only after a biometric check |
| The agent key | a P-256 key in the secure hardware of the machine the agent runs on, fingerprint `ZNKJL-BAJT3-H6DG5-OIKWD` |
| The recovery key | a cold key file, allowed only to take over root, fingerprint `CJZ2R-4FSTX-6YGXU-2XT4S` |
| The pool | PancakeSwap's WBNB/BUSD pool of fee tier 2500, [`0x994fA482580Fe98C53cF79be61768eb3d01795b8`](https://testnet.bscscan.com/address/0x994fA482580Fe98C53cF79be61768eb3d01795b8), of the router's factory `0x0BFbCF9fa4f9C56B0F40a671Ad40E0805A091865` |

**Two mandates, and why.** A token with a limit is callable through its
four metered functions only (`transfer`, `transferFrom`, `approve`,
`increaseAllowance`): the policy refuses a mandate that lists another
function of such a token (`InvalidConfig`), and so do the CLI and the
phone ([above](#works-with-the-mandate-as-it-is);
[`AGENT_CONFIG.md`](AGENT_CONFIG.md), `tokens`). WBNB needs a limit to be
sold at a venue, so its `deposit()` cannot be on the swap's mandate. The
wrap went into the account's creation as its first mandate, and the phone
approved the swap's mandate alone.

- **`0x62736330`, the wrap mandate, installed with the account.** One
  call: WBNB
  [`0xae13d989daC2f0dEbFf460aC112a837C89BAa7cd`](https://testnet.bscscan.com/address/0xae13d989daC2f0dEbFf460aC112a837C89BAa7cd)
  `deposit()` (`0xd0e30db0`). At most 0.001 tBNB of value an operation,
  and a budget of 0.0015 tBNB over the mandate's life (no period), value
  and gas together: enough for the wrap of 0.001 tBNB with the first
  operation's most gas, and not for a second wrap of that size. Valid until
  2027-01-31 00:00 UTC (1801353600). All it allows is turning the
  account's own tBNB into the account's own WBNB. The owner chose it in its
  config and the phone did not review it: the phone signs for existing
  accounts only
  ([`MOBILE_OWNER_DESIGN.md`](MOBILE_OWNER_DESIGN.md#55-why-no-initcode)).
- **`0x62736331`, the swap mandate, approved on the phone.** One call:
  `orderRegister` (`0x27ddae76`) on the policy. No value, and gas at most
  0.0003 tBNB an hour and 0.0006 tBNB in all. WBNB at most 0.001 an
  operation, 0.001 an hour and 0.002 in all, paid to nobody
  (`"payees": "none"`). One venue, the swap decoder
  `0x1aa0562c7552e3B8b944f52C7F7ECa902C31416F`, pinned by its code hash
  `0x86412d1a877ca3f5633f7829804e7c706ac7c4af2f62b705bfda9a4047ea143b`, with
  one pair: WBNB sold for BUSD
  [`0xeD24FC36d5Ee211Ea25A80239Fb8C4Cfd80f12Ee`](https://testnet.bscscan.com/address/0xeD24FC36d5Ee211Ea25A80239Fb8C4Cfd80f12Ee),
  never for less than 10 BUSD per 0.001 WBNB, what is bought going to the
  account. With it, an allowance of one budget, 0.001 WBNB, to PancakeSwap's
  SmartRouter `0x9a489505a00cE272eAa5e07Dba6491314CaE3796`. Windows of an
  hour, from the full hour UTC (why an hour: the third finding below).
  Valid until 2026-12-31 00:00 UTC (1798675200). No guardian.

**The run.** Block times, UTC, on 2026-12-20:

| # | Step | Signed by | Transaction | Block | Time | Gas used |
|---|---|---|---|---|---|---|
| 1 | 0.002 tBNB to the account's address, before the account exists | the gas wallet | [`0x44c75e5267feb42b88530fcb795e7d067bfff891f01dfa826d4747ad8b963620`](https://testnet.bscscan.com/tx/0x44c75e5267feb42b88530fcb795e7d067bfff891f01dfa826d4747ad8b963620) | 149569832 | 11:35:16 | 21,000 |
| 2 | The agent's first operation: the account created through the staker `0x59BFDaFF5Ee421a89a03fc2Ffa8A227c47f54710`, the wrap mandate installed with it, 0.001 tBNB wrapped into WBNB | the agent key | [`0x9289af354860a2a9a6b2e3530397230a25bcde894952febece971555735ef8e9`](https://testnet.bscscan.com/tx/0x9289af354860a2a9a6b2e3530397230a25bcde894952febece971555735ef8e9) | 149569919 | 11:35:55 | 729,476 |
| 3 | The phone enrolls a key | nobody on chain | none | | | |
| 4 | The recovery key is installed | the first owner key | [`0x06fb7b16ddf421c70479a49233966e3524b59bd668fc7adf127d74162f65a7cd`](https://testnet.bscscan.com/tx/0x06fb7b16ddf421c70479a49233966e3524b59bd668fc7adf127d74162f65a7cd) | 149580409 | 12:54:45 | 247,420 |
| 5 | Root goes to the phone's key, after the phone showed that it holds it | the first owner key | [`0x729b07d9c223710bd1995b10a0a2c40977eb381bf5015da6deeab1987f6ce37c`](https://testnet.bscscan.com/tx/0x729b07d9c223710bd1995b10a0a2c40977eb381bf5015da6deeab1987f6ce37c) | 149580531 | 12:55:40 | 171,228 |
| 6 | The swap mandate is installed, with its allowance to the router | the phone's key, after its review | [`0xf536605f2acd6c1bd919314a3003cd6879b4a43b959ae8370e07e914853d2236`](https://testnet.bscscan.com/tx/0xf536605f2acd6c1bd919314a3003cd6879b4a43b959ae8370e07e914853d2236) | 149580680 | 12:56:47 | 705,437 |
| 7 | The agent's swap: 0.001 WBNB for 10.345685218800598081 BUSD | the agent key | [`0xcbca26e0e2e2404b02d7c3128559972bdd7ec924e9caf8d6c45dd81cc701faf2`](https://testnet.bscscan.com/tx/0xcbca26e0e2e2404b02d7c3128559972bdd7ec924e9caf8d6c45dd81cc701faf2) | 149581047 | 12:59:33 | 406,037 |

[V] Read from the chain after the run, at 13:07 UTC, through two nodes,
`https://bsc-testnet-rpc.publicnode.com` and
`https://data-seed-prebsc-1-s1.bnbchain.org:8545`, which answered alike.
Every receipt is successful and sent by the gas wallet: the first to the
account with 2000000000000000 wei, the other five to the EntryPoint
`0x0000000071727De22E5E9d8BAf0edAc6f37da032`. The blocks, their times and
the gas are as the table gives. The gas wallet's nonce went from 13 before
the run to 19 after it: these six transactions and no other. In each of the
five operations, the EntryPoint's `UserOperationEvent` names the account as
the sender, no paymaster, and success, and the nonce's key is the one the
table's signer goes with: the permission `0x62736330` in step 2 and
`0x62736331` in step 7, root (key 0) with sequences 0, 1 and 2 in steps 4
to 6. The steps, with what each transaction's events show:

- **Step 2.** `AccountDeployed` names the staker as the factory.
  `P256KeyRegistered` puts the first owner key on `P256Validator`, and
  `RootValidatorUpdated` makes it root. `AgentPolicySet` installs
  `0x62736330` with valid until 1801353600, 1000000000000000 wei an
  operation and a budget of 1500000000000000 wei. `P256SignerRegistered`
  holds the agent key for it, and `SelectorSet` lets it call `execute`
  (`0xe9ae5c53`). WBNB's `Deposit` credits 1000000000000000 to the
  account.
- **Step 3**, off the chain. The CLI took the phone's key after checking
  its attestation: five certificates up to Google's remote-provisioning
  root (P-384); made for this request; the key the one enrolled, generated
  in the hardware, held in the processor's trusted mode (TEE, not a
  separate secure chip), signing only after a biometric check; none of the
  chain on Google's revocation list, fetched at that moment; the app signed
  with the expected certificate, reporting `android 0.4.18 (core 0.3.20)`.
  The owner typed the fingerprint the phone showed, and the CLI matched it
  to the key [V the CLI's output]. Attestation is evidence of where the key
  lives, not of whose phone it is.
- **Step 4.** `P256RecoveryValidator`
  `0xb7a06e6c7B5cC9852578EF89f38d161C31218047` is installed with the
  recovery key (`ModuleInstalled`, `P256KeyRegistered`) and allowed one
  function, `changeRootValidator` (`0x52141cd9`).
- **Step 5.** Before the first owner key signed, the phone signed a fresh
  digest with its key, over a second QR code: root goes only to a key shown
  to be usable [V the CLI's output]. In the operation, root passes to the
  recovery validator for the moment, `P256Validator` is uninstalled and
  installed again with the phone's key (`P256KeyRegistered`), and root
  comes back to it.
- **Step 6.** The review, as the CLI printed it with the phone's core
  before the phone's session, showed three calls: the permission's install,
  with the policy, the agent key, the caps, budgets and totals, budgets
  renewed every hour, the venue with its pair and lowest price, and the
  router, each contract "verified in this build"; the permission's leave to
  call `execute`; and the allowance to the router. The phone signed after
  its own review. The events: `AgentPolicySet` installs `0x62736331` with
  valid until 1798675200, no value and a budget of 300000000000000 wei;
  `P256SignerRegistered` holds the same agent key for it; `SelectorSet`
  lets it call `execute`; and WBNB's `Approval` gives the router
  1000000000000000 from the account.
- **Step 7.** Just before it, PancakeSwap's QuoterV2
  `0xbC203d7f83677c7ed3F7acEc959963E7F4ECC5C2` (of the same factory)
  answered 10345685218800598081 BUSD-wei for 1000000000000000 WBNB-wei,
  and the agent asked for at least that less 0.5%, 10293956792706595090,
  above the mandate's lowest, 10000000000000000000. The policy's
  `OrderRegistered`, from the decoder, names WBNB sold, BUSD bought, fee
  2500, 1000000000000000 sold and 10293956792706595090 at least. WBNB's
  `Transfer` moves exactly 1000000000000000 from the account to the pool;
  BUSD's `Transfer` moves 10345685218800598081 from the pool to the
  account, the quote to the wei; and the pool's `Swap` runs from the
  router to the account. The operation used 477,782 gas.

**After the run** [V read at 13:07 UTC through both nodes].
`P256Validator.publicKeys(account)` answers
`0x65763d2f2024cd3c63e0ea56ce0a10974a93f40e372b821e7f716bc1393e64e5` and
`0xa5acfd17d66f45b660a9f399df8840da96b065f3798f3b3444c6ac47ba130798`, the
phone's key (fingerprint `BN22K-LXC2E-TN746-LD74Z`), and the account's
`rootValidator()` is `P256Validator`. `isModuleInstalled` answers true for
the recovery validator, which holds the recovery key. The account holds 0
WBNB, 10345685218800598081 BUSD-wei, 763888600000000 wei of tBNB and
17311200000000 wei at the EntryPoint, and the router's allowance of its
WBNB is 0. Of the 0.002 tBNB it was funded with, 0.001 became WBNB and went
to the pool, and the five operations' gas came out of the rest:
218800200000000 wei, the sum of their `actualGasCost`.

`permission spent` read the two mandates at block 149581089, in the hour
from 13:00 UTC. The swap's charges fell in the hour before, so this hour's
budgets show nothing spent, and the totals hold the run:

```
  native: spent 0 of 300000000000000 (0%); at most 534910600000000 more
  native total: spent 65089400000000 of 600000000000000 (10%) over the mandate's life
  token 0xae13d989daC2f0dEbFf460aC112a837C89BAa7cd: spent 0 of 1000000000000000 (0%); at most 1000000000000000 more
  token 0xae13d989daC2f0dEbFf460aC112a837C89BAa7cd total: spent 1000000000000000 of 2000000000000000 (50%) over the mandate's life
```

The wrap mandate, without a period: 1190000000000000 of 1500000000000000
(79%), the wrap's 0.001 tBNB and the first operation's most gas, 1,900,000
gas at 0.1 gwei. The policy charges an operation's most gas, not what it
used: the swap's 650,894 at 0.1 gwei is the 65089400000000 above, where it
used 477,782 [V the policy's `configs`, `total` and `tokenTotal` at 13:07
UTC give the same counts, the swap mandate's in the window of 12:00 UTC].

**Refused on a fork, before the run.** [V the rehearsal of 2026-12-20,
11:12 UTC: every step of the run, on a fork of chain 97 at block
149566732, with stand-in software keys and so another account; none of
this is on chain 97.] After the swap mandate's install and before the swap,
six attempts were refused, and the fork's gas wallet's nonce was the same
after each, so nothing was sent:

| Attempt | Refused by | Why |
|---|---|---|
| a swap asking 9 BUSD for 0.001 WBNB | the CLI, before signing | under the mandate's lowest price |
| a swap selling 0.002 WBNB | the CLI, before signing | the router may take 0.001 WBNB, one budget, and the swap sells more |
| BUSD sold for WBNB | the CLI, before signing | not a pair of the mandate, which has one direction |
| a `transfer` of WBNB | the policy, in validation: `AA23` with Kernel's `PolicyFailed(0)` | not on the allow-list |
| the swap's call sent to the router directly | the policy, in validation, the same | a venue's place is never a target: the agent reaches it through the decoder only |
| a second wrap, 0.0003 tBNB | the policy, in validation, the same | over what is left of the wrap mandate's budget, with the operation's most gas |

**What the run found, each with its fix.** The first two are fixed in
[#536](https://github.com/postcryptum-research/agent-keys/pull/536), the
third by the swap mandate's window:

- **The CLI priced gas at 1 wei on this chain.** The base fee here is 0,
  and most blocks carry only the chain's system transactions, at price 0.
  alloy's estimate, which the CLI used, was then 1 wei over about a quarter
  of the ten-block windows of the 1024 blocks read, while the nodes'
  `eth_gasPrice` was 0.1 to 0.11 gwei [V `eth_feeHistory` through both
  nodes, 2026-12-20]. A transaction at 1 wei is not seen mined there [I:
  none under 0.05 gwei but the system ones was seen, and none at 1 wei was
  sent]. So the run went through a small local relay in front of the public
  node, which lifted each `eth_feeHistory` tip to the node's
  `eth_gasPrice`: the six transactions paid 0.072 to 0.1 gwei a gas [V
  each receipt's `effectiveGasPrice`]. The fix: an operation's fees, and
  those of every transaction the CLI sends, are never under the node's
  `eth_gasPrice`
  ([`FAQ.md`](FAQ.md#do-i-need-a-bundler-or-a-gas-wallet)).
- **The phone named neither token, and named the decoder after Uniswap.**
  Core 0.3.20 knew no token on chain 97, so the review of step 6 showed
  WBNB and BUSD by their addresses, and their amounts in raw units
  ("unverified decimals"). It named the swap decoder "Uniswap swap
  decoder", after its key in the deployments file, although the venue it
  judges is PancakeSwap's router. The fix (core 0.3.21, app 0.4.19): WBNB
  and BUSD by name in their 18 decimals, and the "PancakeSwap swap decoder"
  [V `the_first_swap_mandate_on_bsc_testnet_reads_in_wbnb_and_busd` and
  `each_decoder_is_named_after_its_venue` in
  `mobile/owner-core/tests/bsc_arbitrum.rs`, each failing on the build
  before]. The decoder that the redeploy of 2026-12-31 replaced,
  `0x1aa0562c7552e3B8b944f52C7F7ECa902C31416F`, then read "Uniswap swap
  decoder v1 (superseded)": the name by venue was given to the current
  decoder alone. From core 0.4.5 (app 0.4.29) a superseded decoder is
  named after its venue too, here "PancakeSwap swap decoder v1
  (superseded)", and a rotation off a mandate that named it says so (#822)
  [V `a_superseded_decoder_keeps_its_venues_name` and
  `a_rotation_off_the_earlier_swap_decoder_names_pancakeswap` in the same
  file, each failing without the fix].
- **`permission spent` with a window of a day failed on the public
  node.** Under a period it reads the agent's operations of the current
  window from the node's logs. A block comes here about every 0.45 s, so a
  day's window can begin some 192,000 blocks back, and the public node
  serves logs about 10,000 blocks back [V `eth_getLogs` through
  `https://bsc-testnet-rpc.publicnode.com` on 2026-12-20: 9,000 blocks back
  answered, 12,000 "error code 4444: pruned history unavailable"]. In a
  rehearsal with a day's window, `permission spent` failed with that error.
  The swap mandate therefore has windows of an hour, which the node's logs
  reach. That is the node's limit, not the mandate's: a node that keeps
  more history reads a day's window
  ([`AGENT_CONFIG.md`](AGENT_CONFIG.md#choosing-the-window-and-the-budget)).

**Not shown by this run.** No bundler was asked: every operation went by
the CLI's own `handleOps`, which asks for no stake, so a bundler's
acceptance of a first operation through this staker is not shown. The
refusals were shown on a fork, not on chain 97. The wrap mandate stays
installed, with 310000000000000 wei of its budget left, which can only
turn the account's tBNB into its own WBNB until 2027-01-31. One account,
one swap, small amounts.

## On a chain: the first run on Arbitrum Sepolia, 2026-12-20

On 2026-12-20 (UTC) the first account on Arbitrum Sepolia (chain 421614)
was created by its agent's first operation, through ZeroDev's staker; its
root went to a phone's owner key; and its agent sold 1 USDC for WETH at
Uniswap, under a mandate the owner approved on the phone, **paying the
swap's gas in USDC through Circle's paymaster**. It is the first time an
agent-keys account paid its gas in USDC through Circle's paymaster on
Arbitrum Sepolia, and the first time an operation through Circle's
paymaster was delivered by the CLI's own `handleOps` on a chain: the one
before, on Base Sepolia on 2026-11-27, went through a bundler
([`CIRCLE.md`](CIRCLE.md#in-use); [V its sender,
`0x43378de03f621668044cfc798b712a2fc2d991f2`, is not the gas wallet]). The
contracts are those deployed there the day before
([`DEPLOYMENTS.md`](DEPLOYMENTS.md#arbitrum-sepolia-chain-421614)), and the
swap decoder is [the one above](#a-swap-at-uniswaps-router-deployed-and-run-on-sepolia),
created with this chain's router. The CLI was built from
`4b7dff3b999a20e6d06b92b51e9138ed35d824ab` (#536), whose fees are never
under the node's `eth_gasPrice`, so no relay stood in front of the node as
on BNB Smart Chain testnet; the phone ran the Android owner app 0.4.18
(core 0.3.20). Every operation was delivered by the CLI's own `handleOps`
from the gas wallet `0x52370eE170c0E2767B32687166791973a0dE7966`: no
bundler took part. The account paid in ETH for its creation and the
owner's four operations, and in USDC, through the paymaster, for the
agent's swap.

| Part | What it is |
|---|---|
| The account | [`0x7aB9A3CCB9DA40483454f1E38e1454A618715dA0`](https://sepolia.arbiscan.io/address/0x7aB9A3CCB9DA40483454f1E38e1454A618715dA0), a ZeroDev Kernel v3.3 account; its address follows from the first owner key, the agent key and the first mandate |
| The first owner key | a hardware-held P-256 key, fingerprint `BGLDH-JLLOO-5AQHG-NIR7J`: root from the account's creation until step 7 |
| The phone's owner key | made in the phone's key hardware by the Android owner app 0.4.18 (core 0.3.20), fingerprint `WGRJR-3IBFA-D2S5L-ND5YJ`; it signs only after a biometric check |
| The agent key | a P-256 key in the secure hardware of the machine the agent runs on, fingerprint `ZNKJL-BAJT3-H6DG5-OIKWD` |
| The recovery key | a cold key file, allowed only to take over root, fingerprint `CJZ2R-4FSTX-6YGXU-2XT4S` |
| The pool | Uniswap's USDC/WETH pool of fee tier 3000, [`0x66EEAB70aC52459Dd74C6AD50D578Ef76a441bbf`](https://sepolia.arbiscan.io/address/0x66EEAB70aC52459Dd74C6AD50D578Ef76a441bbf), of the router's factory `0x248AB79Bbb9bC29bB72f7Cd42F17e054Fc40188e` |
| Circle's paymaster | [`0x31BE08D380A21fc740883c0BC434FcFc88740b58`](https://sepolia.arbiscan.io/address/0x31BE08D380A21fc740883c0BC434FcFc88740b58), for EntryPoint v0.7: it takes USDC from the account through an allowance the owner gave it, and pays the gas out of its own deposit at the EntryPoint |

The first owner key, the agent key and the recovery key are those of
[the run on BNB Smart Chain testnet](#on-a-chain-the-first-run-on-bnb-smart-chain-testnet-2026-12-20);
the first mandate is another, and so is the address.

**Two mandates, and why.** A mandate with a venue goes to an existing
account only: the CLI refuses one in a creation, since the owner's
allowance to the venue is given in the same operation [V
`signer/crates/agent-signer/src/chain.rs`, "a mandate with venues goes to
an existing account"], and the phone signs for existing accounts only
([`MOBILE_OWNER_DESIGN.md`](MOBILE_OWNER_DESIGN.md#55-why-no-initcode)).
So the account was created by the agent's first operation under a first
mandate of its own, and the phone approved the swap's mandate afterwards.

- **`0x61726230`, the first mandate, installed with the account.** One
  call: this project's demo counter
  [`0x29da894F3E456CAC92b3EC76710524E74411E99f`](https://sepolia.arbiscan.io/address/0x29da894F3E456CAC92b3EC76710524E74411E99f)
  `increment()` (`0xd09de08a`), with no value. A budget of 0.0005 ETH over
  the mandate's life (no period), for gas: enough for the creation's most
  gas at the highest fee the run's scripts allowed. Valid until 2027-01-31
  00:00 UTC (1801353600). All it allows is a call that moves nothing of the
  account's: the smallest mandate there is. The owner chose it in its
  config and the phone did not review it: the phone signs for existing
  accounts only.
- **`0x61726231`, the swap mandate, approved on the phone.** One call:
  `orderRegister` (`0x27ddae76`) on the policy. No value, and a native
  budget of 0: the agent may spend no ETH at all, not even for gas (the
  first finding below). USDC
  [`0x75faf114eafb1BDbe2F0316DF893fd58CE46AA4d`](https://sepolia.arbiscan.io/address/0x75faf114eafb1BDbe2F0316DF893fd58CE46AA4d)
  at most 1 an operation, 1 an hour and 2 in all, paid to nobody
  (`"payees": "none"`). One venue, the swap decoder
  `0xEE9f07eB167602C2538E5d47091d6fE7C4fcDb52`, pinned by its code hash
  `0x68dd876aa1933de6e4e04ea5521566adfc82cd63f0307b23d9a20c0fde20fb02`, with
  one pair: USDC sold for WETH
  [`0x980B62Da83eFf3D4576C647993b0c1D7faf17c73`](https://sepolia.arbiscan.io/address/0x980B62Da83eFf3D4576C647993b0c1D7faf17c73)
  (the router's `WETH9()`), never for less than 0.00019 WETH per USDC, what
  is bought going to the account. With it, an allowance of one budget, 1
  USDC, to Uniswap's SwapRouter02
  `0x101F443B4d1b059569D643917553c771E1b9663E`. Windows of an hour, from the
  full hour UTC, as on BNB Smart Chain testnet. Valid until 2026-12-31
  00:00 UTC (1798675200). No guardian.

Outside both mandates, the owner allowed Circle's paymaster 1 USDC of the
account's (step 6). The first owner key signed it while it was root,
before the handover, so that the phone had one operation less to sign;
from then on a top-up is the phone's to sign.

**The run.** Block times, UTC, on 2026-12-20:

| # | Step | Signed by | Transaction | Block | Time | Gas used | Of it for L1 |
|---|---|---|---|---|---|---|---|
| 1 | 20 USDC from Circle's testnet faucet to the account's address, before the account exists | the faucet | [`0x0a5fb5e8f64edb774580cb3a22e05830547ef7005650107cc2d8803f774b65e7`](https://sepolia.arbiscan.io/tx/0x0a5fb5e8f64edb774580cb3a22e05830547ef7005650107cc2d8803f774b65e7) | 339333954 | 13:42:00 | 62,159 | 0 |
| 2 | 0.001 ETH to the account's address | the gas wallet | [`0xc4e9d4d5ee8dc0de9d6ebc07a8ad731672f9bb6333c21e843e1539f10dad2777`](https://sepolia.arbiscan.io/tx/0xc4e9d4d5ee8dc0de9d6ebc07a8ad731672f9bb6333c21e843e1539f10dad2777) | 339334140 | 13:42:52 | 21,000 | 0 |
| 3 | The agent's first operation: the account created through ZeroDev's staker `0xd703aaE79538628d27099B8c4f621bE4CCd142d5`, the first mandate installed with it, the demo counter incremented | the agent key | [`0x1cf3513d532ffb69cf4c38dbbd7f70613ad9dbc83f3210a486aaed7435b594ef`](https://sepolia.arbiscan.io/tx/0x1cf3513d532ffb69cf4c38dbbd7f70613ad9dbc83f3210a486aaed7435b594ef) | 339334241 | 13:43:20 | 722,594 | 0 |
| 4 | The phone enrolls a key | nobody on chain | none | | | | |
| 5 | The recovery key is installed | the first owner key | [`0x61613700aa343bae4f200cebeea58a4c29184b28077e52449a0721bdb53bc7e0`](https://sepolia.arbiscan.io/tx/0x61613700aa343bae4f200cebeea58a4c29184b28077e52449a0721bdb53bc7e0) | 339336798 | 13:56:03 | 247,465 | 0 |
| 6 | 1 USDC allowed to Circle's paymaster | the first owner key | [`0x131cfb54cce3624bcb7b4b5c96609e70fbde2b4d80ff45daf84a6c77241edf08`](https://sepolia.arbiscan.io/tx/0x131cfb54cce3624bcb7b4b5c96609e70fbde2b4d80ff45daf84a6c77241edf08) | 339336961 | 13:56:51 | 154,707 | 0 |
| 7 | Root goes to the phone's key, after the phone showed that it holds it | the first owner key | [`0x9710bc5d8cfe5314a17b959c1f464006ebd9446848dbac59d84faea2a42f2a64`](https://sepolia.arbiscan.io/tx/0x9710bc5d8cfe5314a17b959c1f464006ebd9446848dbac59d84faea2a42f2a64) | 339337139 | 13:57:42 | 171,249 | 0 |
| 8 | The swap mandate is installed, with its allowance to the router | the phone's key, after its review | [`0x3c2b47dee9904f2c3ae3cf4be301d70f85bee527c166184778598d8ded029530`](https://sepolia.arbiscan.io/tx/0x3c2b47dee9904f2c3ae3cf4be301d70f85bee527c166184778598d8ded029530) | 339337314 | 13:58:35 | 672,055 | 0 |
| 9 | The agent's swap: 1 USDC for 0.000198823838702024 WETH, its gas paid in USDC through Circle's paymaster | the agent key | [`0x97a25cec9c345c38dd7f7e37105c0fdb1f1aa7dde74ddd5c36d3148f22c81809`](https://sepolia.arbiscan.io/tx/0x97a25cec9c345c38dd7f7e37105c0fdb1f1aa7dde74ddd5c36d3148f22c81809) | 339337599 | 14:00:03 | 446,469 | 0 |

[V] Read from the chain after the run, from 14:02 to 14:14 UTC, through
two nodes, `https://sepolia-rollup.arbitrum.io/rpc` and
`https://arbitrum-sepolia-rpc.publicnode.com`, which answered alike.
Every receipt is successful. The faucet's transaction moves 20000000
USDC-units to the account; the other seven are sent by the gas wallet: the first to the
account with 1000000000000000 wei, the other six to the EntryPoint
`0x0000000071727De22E5E9d8BAf0edAc6f37da032`. The blocks, their times and
the gas are as the table gives, and each receipt's `gasUsedForL1` is 0.
The gas wallet's nonce went from 83 before the run to 90 after it: these
seven transactions and no other. In each of the six operations, the
EntryPoint's `UserOperationEvent` names the account as the sender and
success, and no paymaster but in step 9, where it names Circle's; the
nonce's key is the one the table's signer goes with: the permission
`0x61726230` in step 3 and `0x61726231` in step 9, root (key 0) with
sequences 0 to 3 in steps 5 to 8. The steps, with what each transaction's
events show:

- **Step 3.** `AccountDeployed` names ZeroDev's staker as the factory.
  `P256KeyRegistered` puts the first owner key on `P256Validator`, and
  `RootValidatorUpdated` makes it root. `AgentPolicySet` installs
  `0x61726230` with valid until 1801353600, no value an operation and a
  budget of 500000000000000 wei. `P256SignerRegistered` holds the agent key
  for it, and `SelectorSet` lets it call `execute` (`0xe9ae5c53`). The
  counter's `Incremented` gives 1. `Deposited` puts 76000001900000 wei
  into the account's deposit at the EntryPoint, the operation's most gas
  cost (1,900,000 gas at 40000001 wei), which the policy charged to the
  mandate's budget.
- **Step 4**, off the chain. The CLI took the phone's key after checking
  its attestation: five certificates up to Google's remote-provisioning
  root (P-384); made for this request; the key the one enrolled, generated
  in the hardware, held in the processor's trusted mode (TEE, not a
  separate secure chip), signing only after a biometric check; none of the
  chain on Google's revocation list, fetched at that moment; the app signed
  with the expected certificate, reporting `android 0.4.18 (core 0.3.20)`.
  The owner typed the fingerprint the phone showed, and the CLI matched it
  to the key [V the CLI's output]. Attestation is evidence of where the key
  lives, not of whose phone it is.
- **Step 5.** `P256RecoveryValidator`
  `0xb7a06e6c7B5cC9852578EF89f38d161C31218047` is installed with the
  recovery key (`ModuleInstalled`, `P256KeyRegistered`) and allowed one
  function, `changeRootValidator` (`0x52141cd9`).
- **Step 6.** USDC's `Approval` gives Circle's paymaster 1000000 from the
  account. The phone neither signed nor showed it.
- **Step 7.** Before the first owner key signed, the phone signed a fresh
  digest with its key, over a second QR code: root goes only to a key shown
  to be usable [V the CLI's output]. In the operation, root passes to the
  recovery validator for the moment, `P256Validator` is uninstalled and
  installed again with the phone's key (`P256KeyRegistered`), and root
  comes back to it.
- **Step 8.** The review, as the CLI printed it with the phone's core
  before the phone's session, showed three calls: the permission's install,
  with the policy, the agent key, "Budget: 0 ETH", USDC's cap, budget and
  total in USDC, its payee "none — paid to nobody", budgets renewed
  every hour, the venue with its pair and lowest price, and the router, each
  contract "verified in this build"; the permission's leave to call
  `execute`; and the allowance of 1 USDC to the router. It named WETH by its
  address and the lowest price in its raw units ("unverified decimals"): no
  build names WETH on this chain. The CLI's core is 0.3.21, whose review of
  this mandate is 0.3.20's word for word but for its version line and the
  times [V both printed on the fork of the rehearsal below]. The phone
  signed after its own review. The events: `AgentPolicySet` installs
  `0x61726231` with valid until 1798675200, no value and a budget of 0;
  `P256SignerRegistered` holds the same agent key for it; `SelectorSet`
  lets it call `execute`; and USDC's `Approval` gives the router 1000000
  from the account.
- **Step 9.** Uniswap's QuoterV2 `0x2779a0CC1c3e0E44D2542EC3e79e3864Ae93Ef0B`
  (of the same factory) answered 199435185345085 WETH-wei for 1000000
  USDC-units, and the agent asked for at least that less 0.5%,
  198438009418359, above the mandate's lowest, 190000000000000. Another
  address's swap in the same pool at block 339337575 (13:59:55), eight
  seconds before this one, moved the price: the quoter answers
  199435185345085 at block 339337560 and 198823838702024 at block 339337590
  [V `eth_call` at each block]. The events, in order. In validation,
  USDC's `Transfer` moves 110695 from the account to Circle's paymaster,
  the most the operation could cost. In the execution, the policy's
  `OrderRegistered`, from the decoder, names USDC sold, WETH bought, fee
  3000, 1000000 sold and 198438009418359 at least; USDC's `Transfer` moves
  exactly 1000000 from the account to the pool; WETH's `Transfer` moves
  198823838702024 from the pool to the account, the quoter's later answer
  to the wei, 0.31% under the first and above the least asked; and the
  pool's `Swap` runs from the router to the account. In the paymaster's
  `postOp`, USDC's `Transfer` moves 77683 back to the account, and the
  paymaster's `UserOperationSponsored` names USDC, the account and the
  operation's hash, with its price, 3000000000 USDC-units an ETH, and its
  bill, 33012 USDC-units. Last, `UserOperationEvent` names Circle's
  paymaster, success, an `actualGasCost` of 10281221395962 wei and 511,962
  gas. The account paid 0.033012 USDC for the gas and no ETH: its balance,
  922634156611640 wei, and its deposit at the EntryPoint, 31710670642617
  wei, are the same at block 339337598 and at the swap's block, while the
  paymaster's deposit at the EntryPoint fell by exactly the
  `actualGasCost`, from 1052100647640282813 to 1052090366418886851 wei. The
  EntryPoint repaid the gas wallet out of the paymaster's deposit.

**After the run** [V read at block 339338704, 14:05 UTC, through both
nodes]. `P256Validator.publicKeys(account)` answers
`0x4027833f373e11809626654f91e178077a8eb060ce47e4107cc0e61875218610` and
`0xda05c37dd72ac2808f14f1d811c6d4d56e6bf2e5b948135a9b84a4ab0753292c`, the
phone's key (fingerprint `WGRJR-3IBFA-D2S5L-ND5YJ`), and the account's
`rootValidator()` is `P256Validator`. `isModuleInstalled` answers true for
the recovery validator, whose `publicKeys(account)` is the recovery key.
The account holds 922634156611640 wei of ETH and 31710670642617 wei at the
EntryPoint, 18966988 USDC-units and 198823838702024 WETH-wei; the router's
allowance of its USDC is 0, Circle's paymaster's 889305. Of the 0.001 ETH
it was funded with, the five operations it paid for in ETH took
45655172745743 wei, the sum of their `actualGasCost`. Of its 20 USDC, 1
went to the pool and 0.033012 to the paymaster.

`permission spent` read the two mandates at block 339337706, in the hour
from 14:00 UTC, in which the swap fell:

```
  native: spent 0 of 0; at most 0 more
  token 0x75faf114eafb1BDbe2F0316DF893fd58CE46AA4d: spent 1000000 of 1000000 (100%); at most 1000000 more
  token 0x75faf114eafb1BDbe2F0316DF893fd58CE46AA4d total: spent 1000000 of 2000000 (50%) over the mandate's life
```

The first mandate, without a period: 76000001900000 of 500000000000000
(15%), the creation's most gas. The policy's own counts are the same [V
`configs`, `tokenLimit` and `tokenTotal` at 14:05 UTC: the swap mandate's
native `spent` 0, USDC 1000000 in the window of 14:00 UTC and 1000000 of
the total 2000000; the first mandate's 76000001900000]. The paymaster's
33012 USDC-units are in none of them (the second finding below).

**Refused on a fork, around the swap.** [V the rehearsal of 2026-12-20,
13:27 UTC: every step of the run, on a fork of chain 421614 at block
339330825, with stand-in software keys and so another account; Circle's
paymaster, USDC, Uniswap and this project's contracts were the chain's own;
none of this is on chain 421614.] Eleven attempts were refused, and the
fork's gas wallet's nonce was the same after each, so nothing was sent.
The first eight came after the swap mandate's install and before the swap,
the last three after it:

| Attempt | Refused by | Why |
|---|---|---|
| a swap asking 0.00015 WETH for 1 USDC | the CLI, before signing | under the mandate's lowest price |
| a swap selling 2 USDC | the CLI, before signing | the router may take 1 USDC, one budget, and the swap sells more |
| WETH sold for USDC | the CLI, before signing | not a pair of the mandate, which has one direction |
| a `transfer` of USDC | the policy, in validation: `AA23` with Kernel's `PolicyFailed(0)` | not on the allow-list |
| the agent's own `approve` of USDC to Circle's paymaster | the policy, in validation, the same | not on the allow-list: the agent cannot raise what it may spend on gas |
| the swap's call sent to the router directly | the policy, in validation, the same | a venue's place is never a target: the agent reaches it through the decoder only |
| the counter's `increment()` under the swap mandate | the policy, in validation, the same | on the first mandate's list, not on this one's |
| the swap with its gas paid in ETH, no paymaster named | the policy, in validation, the same | the native budget is 0, and the operation's most gas counts against it when no paymaster pays |
| a second swap after the first | the CLI, before signing | the router's allowance is used up: 0 |
| a second swap in the same hour, once the owner renewed the router's allowance | the policy, in validation, the same | over the hour's USDC budget |
| a third swap, two hours after the first | the policy, in validation, the same | over the total of 2 USDC: a second swap had gone through in the hour after the first |

**What the run found.**

- **A native budget of 0 makes every operation of the agent's go through a
  paymaster, and the phone's review does not say so.** The policy charges
  an operation's most gas to the native budget only when no paymaster pays
  it [V `contracts/src/AgentPolicy.sol`, where it reads the paymaster
  field], so under `0x61726231` an operation without one is refused [V the
  fork, above], and the swap went with Circle's paymaster. The phone (0.4.18,
  core 0.3.20) showed "Budget: 0 ETH" without saying that this is what it
  means. It showed neither Circle's paymaster nor the owner's allowance to
  it: both are outside the mandate, which names no paymaster, and the
  allowance was signed by the first owner key in step 6. Had Circle's
  paymaster refused, the agent's operations under this mandate would have
  needed another paymaster, or the owner's rotation of the mandate on the
  phone. With
  [#531](https://github.com/postcryptum-research/agent-keys/pull/531) a
  mandate names its paymasters and the phone shows each and what it may
  bill.
- **The paymaster's bill is not counted against the mandate's USDC
  limits.** Under the policy of this run,
  `0x1fCc37F0227046d939cccb04D7Fb89C1774603B4`, a mandate names no
  paymaster, and the policy counts nothing for gas paid through one
  ([`ARCHITECTURE.md`](ARCHITECTURE.md#the-policy-is-the-attack-surface),
  "Not fully met"). The swap's 33012 USDC-units for gas, 0.033 USDC, are in
  neither the USDC budget nor its total [V the counts above: 1000000 each,
  the amount sold]. So 1.033012 USDC left the account in one operation
  under a cap of 1 USDC an operation, and the paymaster took 0.110695 USDC
  in validation before it gave 0.077683 back. Only the owner's allowance to
  the paymaster bounds what gas can cost the account in USDC: 1 USDC given,
  889305 USDC-units left. Each operation takes its most cost out of it, and
  the unused part comes back as USDC, not as allowance.
  Since [#531](https://github.com/postcryptum-research/agent-keys/pull/531) a
  mandate names its paymasters, and a token paymaster's bill is charged to
  the token's cap, budget and total. The policy deployed here on 2026-12-22,
  `0x7F6a41092352164d66F0be0D0a5Da7e8df56CD17`, holds it.
- **Arbitrum charged nothing for the parent chain's data on this run.** On
  Arbitrum a transaction can pay, beside its execution, for its share of
  the data posted to Sepolia, as gas added to its own and shown in the
  receipt as `gasUsedForL1` [I: Arbitrum's fee model]; the fork of the
  rehearsal has no such part. Every receipt of the run gives
  `gasUsedForL1` 0, and ArbGasInfo
  `0x000000000000000000000000000000000000006C` answers
  `getL1BaseFeeEstimate()` 0 at the blocks of steps 3 and 9 [V `eth_call`
  at each]. So the gas wallet paid for each transaction its `gasUsed` at
  its `effectiveGasPrice` and nothing more: 48476521141832 wei for the six
  `handleOps`, while the EntryPoint repaid it 55936394141705 wei as their
  beneficiary, 7459872999873 wei more than it spent [V its balance at the
  block before each and at the block of each]. Where the part is not 0,
  the gas wallet pays it, and the EntryPoint repays it only as far as the
  operation's `preVerificationGas`, 100,000 gas in each here, covers it [I:
  the EntryPoint repays the gas it measures plus `preVerificationGas`; not
  run].
- **Owner operations are paid in ETH.** The CLI sends only the agent's
  operations through a token paymaster: an owner's operation goes without
  it, since the phone accepts no paymaster it does not know [V
  `signer/crates/agent-signer/src/chain.rs`, where `GAS_TOKEN_PAYMASTER` is
  taken for the agent's key only]. The account's first operation could not
  go through it either: an account that does not exist has given no
  allowance, and the CLI sends no permit, which the agent's key cannot
  sign. So the account needed ETH beside its USDC: its creation and the
  owner's four operations took 45655172745743 wei of it, and only the
  agent's swap paid in USDC.

**Not shown by this run.** No bundler was asked: every operation went by
the CLI's own `handleOps`, so neither a bundler's acceptance of a first
operation through ZeroDev's staker here nor of this account's operation
through Circle's paymaster is shown. The refusals were shown on a fork, not
on chain 421614. A day when Arbitrum's charge for the parent chain's data
is not 0. Gateway, whose decoder is deployed here, was not run. The first
mandate stays installed, with 423999998100000 wei of its budget left, which
can only call the counter until 2027-01-31. One account, one swap, small
amounts.

## Never for an agent key

Whatever the policy learns to read, these hand something over that no
amount bounds:

- **Rights given to a third party:** Aave `approveDelegation` and
  `approvePositionManager`, Compound `allow`, Morpho `setAuthorization`,
  EigenLayer `delegateTo`, every `permit`, approvals of position NFTs.
- **Calls that hide other calls:** every `multicall`, flash loans,
  Compound's Bulker, any call with a callback argument that is not empty.
- **Borrowing,** until it has a rule of its own. The loss of a borrow is
  bounded by the collateral in that market, not by an amount: prices move,
  and a liquidation takes the collateral with a bonus.
- **Signatures.** Several of these protocols accept a contract account's
  signature (sUSDS and stETH `permit`, a Governor's `castVoteBySig`, a
  bridge's change of recipient). The policy vouches only for what the agent
  registered under the mandate, which keeps all of them closed
  ([`ERC1271.md`](ERC1271.md)).

**Value the budget does not see.** Some protocols take value without an
allowance: a bridged token burned by its bridge, a position held as an NFT,
a balance kept inside the protocol. The token's limit counts `transfer` and
`approve` only, so such a call is outside it. Each is marked in the notes
of #80, and a rule for one has to count the amount itself.

## What the owner sees

A mandate names contracts and functions; the phone shows a contract it
knows by name and any other by its address. Under a venue of rules the phone
names Aave V3's pool, CCTP's messenger, Compound v3's USDC market,
Uniswap's position manager and router, and USYC's Teller, on the chains whose deployments
file has their decoders (`mobile/owner-core/src/facts.rs`). On a plain
allow-list their calls still appear as an address and a selector, with the
token's limit in the token's units when the build knows the token.

## Sources

The functions, their arguments and the addresses were read in the
protocols' repositories and their verified deployed sources on 2026-11-26;
the summary and what was not checked are on
[issue #80](https://github.com/postcryptum-research/agent-keys/issues/80).
For Aave, the compact forms were also read here in
`aave-v3-origin` at `8305565ae342f1773c42cd2e4593f175fe5968a0`
(`src/contracts/protocol/pool/L2Pool.sol`), and their selectors are in the
code of Base Sepolia's pool implementation
`0xE9fb54369E85b9714F9d86366D918c5C7C87783A`.
