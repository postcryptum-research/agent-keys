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
([the runs](#on-a-chain-the-runs-on-sepolia-of-2026-11-27)). One pool and an exact amount sold only: paths through several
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
