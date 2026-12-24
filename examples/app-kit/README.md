# Circle's App Kit on an agent-keys account

[App Kit](https://docs.arc.io/app-kit) (formerly Bridge Kit) is Circle's SDK
for moving USDC between chains: it builds each step of a CCTP transfer,
waits for Circle's attestation and delivers it on the other chain. It asks a
wallet adapter to sign and send each step. This example is such an adapter
for an agent-keys account: every step becomes an ERC-4337 operation that
the agent's key signs in hardware and the owner's mandate holds on chain.
The kit decides the steps, the mandate decides what passes, and the adapter
only routes one to the other.

```
kit.bridge(...) ──▶ AgentKeysAdapter (viem adapter, /next, externalSigning)
                      │ reads: a viem PublicClient per chain
                      │ the burn at CCTP's messenger:  agent-signer order call
                      │ any other call (the mint):     agent-signer op send --json
                      ▼
        hardware signs the userOpHash ─▶ handleOps / bundler ─▶ Kernel + AgentPolicy
```

| File | What it does |
|---|---|
| `src/adapter.ts` | `createAgentKeysAdapter({ bin, chains })`: the kit's viem adapter over a signing strategy (`externalSigning({ sign, broadcasts: true, atomicBatch: true })` of `@circle-fin/adapter-viem-v2/next`) that hands each step to the CLI; `direct(chain)` |
| `src/agentSigner.ts` | starts `agent-signer` and reads its answer; names a refusal (`PolicyFailed`, and `WordRefused(n)` with the word of `depositForBurn`) |
| `src/bridge.ts` | the demonstration: 1 USDC from Base Sepolia into Arc testnet |
| `test/adapter.test.ts` | the adapter under the pinned kit, with no chain and no network (below) |

## How a step reaches the account

- **A call at a venue of rules** of that chain's agent config goes to
  `agent-signer order call --venue <decoder> --data <calldata>`: one
  operation that registers the call with the policy and makes it. The
  venue's contract (for CCTP, the messenger
  `0x8FE6B999Dc680CcFDD5Bf7EB0974218be2542DAA`) is never a target of the
  allow-list and is reached only this way. The adapter finds it by asking
  each `rules` decoder of the config for its `venue()` and `spender()`.
- **Any other call** goes to `agent-signer op send --json`, judged by the
  mandate's allow-list. The mint on the other chain is one:
  `receiveMessage` at CCTP's transmitter.
- **The kit's approval is dropped** when it comes in the same batch as the
  venue's call and is exactly the approval of that venue's spender
  (`approve` or `increaseAllowance`, at the chain's USDC, no value). The
  agent approves nothing: the owner gave the spender its allowance with the
  mandate, and `order call` refuses, with the owner's remedy (`permission
  allowance`), when it does not cover the charge. Dropping it gives nothing
  away; it is refused only so that an approval some other call needs is
  not lost in silence. Any other approval, and an approval alone, is
  refused.
- **Each chain has its own agent config** and `.env`; all of them pin the
  same `account`, or the adapter refuses to start.
- **"Signer declined" means nothing is on its way.** The failed step's
  error is Circle's `createSigningRejectedError` (`isSigningRejected(error)`
  is true), with the CLI's reason in `error.cause.trace.reason`, only for a
  refusal that leaves nothing on its way to the chain: by the mandate in
  validation (`PolicyFailed`, the EntryPoint's simulation or a bundler's
  estimate answering `AA23`), by the venue's rules (`WordRefused`), by a
  bundler that refused at the estimate, when the key had signed nothing
  yet, or by the CLI's own checks before the key signs (a function or
  word the rules refuse, an allowance or balance short of the charge).
- **Anything else is an unknown outcome, never "declined".** A CLI that
  failed after a bundler accepted the operation (`delivery: bundler
  accepted, waiting for inclusion`) or after it sent `handleOps` (`delivery:
  self-bundled via handleOps`), a bundler that answered the signed
  operation with an error (it holds the operation and can still deliver it
  while the nonce is unused, which is why the CLI's error names the nonce a
  retry passes), a CLI stopped by the adapter's timeout, an
  answer the adapter cannot read, and any failure it cannot classify, fail
  the step with a plain error that says the operation may still be
  included, with its user operation hash and EntryPoint nonce where the CLI
  printed them, and how to find out: `agent-signer permission review
  --agent <config>` lists the agent's operations since the mandate's
  install; a bundler's `eth_getUserOperationReceipt` reads the hash. A
  "declined" there would invite a new attempt with a new nonce, and so a
  second burn.
- **A retry cannot burn twice.** The adapter keeps the EntryPoint nonce the
  CLI printed for a step whose outcome is unknown, and gives a retry of the
  same calls that nonce (`--nonce`, for `op send` and `order call`): the
  operation is then the same one, included once at most, and refused as
  `already used` once it was. A retry's own failure is an unknown outcome
  too, whatever it says, since the attempt it repeats may be the one that
  was included. A step that finished, or was declined, forgets its nonce,
  so the next transfer of the same amount is a new one. The nonces live as
  long as the adapter object: a new process does not know them.
- **No typed data.** The strategy declares none, so the kit refuses a
  permit, an ERC-3009 authorization or a Gateway burn intent at dispatch,
  before anything reaches the CLI. A standard bridge asks for none.

## The three settings, and why

1. **`direct(chain)` for every chain the account bridges from.** On Base
   Sepolia, Sepolia, Arc testnet and 46 other chains the kit burns through
   Circle's own bridge contract (`0xC5567a5E3370d4DBfB0540025078e283e36A363d`
   on the test networks, `bridgeWithPreapproval`), which is no venue of the
   mandate. `direct()` returns the kit's chain definition without that
   contract; the kit then calls `depositForBurn` at CCTP's messenger, word
   for word what the deployed recipe allows. The adapter refuses a call to
   the kit's contract with the hint to pass `direct(chain)`.
2. **`config: { transferSpeed: 'SLOW' }`.** The kit's default is FAST
   (finality 1000, a fee from Circle's fee API); the recipe holds standard
   finality (2000) and no fee. The adapter refuses a fast burn before the
   CLI is started, and says to bridge with `'SLOW'`. Fast transfers would
   need a second recipe with a fee cap, which is the owner's decision.
3. **The kit's telemetry off:** `new AppKit({ disableAnalytics: true,
   disableErrorReporting: true })`. Otherwise the kit posts the chains, the
   amount and the burn's hash to Circle's `api.circle.com/v1/stablecoinKits/logs`,
   and error reports. Even with telemetry off, the kit fetches Circle's
   public list of CCTPx tokens (`/v2/cctpx/tokens`) from both the sandbox
   and the mainnet API, for its other provider; nothing about the account
   is in those requests.

Batching stays on (the kit's default): with it, the approval arrives with
the burn, as one operation.

## What the mandate must allow

**On the chain the USDC leaves** (Base Sepolia here), a bridge mandate: a
permission of its own, since a venue and a payee list do not share a token
([`docs/AGENT_CONFIG.md`](../../docs/AGENT_CONFIG.md)). The recipe of
[`docs/DAPPS.md`](../../docs/DAPPS.md) unchanged:

```json
"tokens": [{ "token": "<USDC>", "maxPerOp": "1000000", "budget": "5000000", "total": "5000000", "payees": "none" }],
"venues": [{ "kind": "rules", "decoder": "0xC5135aC6A911B692173F2626dD57ff1D80d16F62", "codeHash": "<its code hash>",
  "functions": [{ "selector": "0x8e0250ee", "words": [{"charged": "<USDC>"}, {"is": "<destination domain>"}, "account",
                  {"is": "<USDC>"}, {"is": "0"}, {"atMost": "0"}, {"is": "2000"}] }] }],
"period": 86400
```

with `orderRegister` of the policy on its allow-list, and the owner's
allowance of one budget to the messenger, given with the install
(`permission add`) and renewed with `permission allowance`.

**On the chain the USDC arrives** (Arc testnet here), a mandate with
`receiveMessage(bytes,bytes)` (`0x57ecfd28`) at CCTP's transmitter
`0xE737e5cEBEEBa77EFE34D4aa090756590b1CE275` on its allow-list, so the
agent delivers its own mint. The account must stand at its address there
under the owner's root; [`docs/CIRCLE.md`](../../docs/CIRCLE.md) says why.

## Run

Node 22 or later (`engines` in `package.json`). On Node 20 the tests fail: it reads `--env-file`
past `--` in the stand-in CLI's command line, and the kit's read of the token through the stand-in RPC
then fails with `INPUT_UNSUPPORTED_TOKEN`.

```sh
cd signer && cargo build --release -p agent-signer --features secure-enclave && cd -   # the backend that holds the agent's key
cd examples/app-kit && npm ci --ignore-scripts

AGENT_SIGNER_BIN=../../signer/target/release/agent-signer \
BASE_SEPOLIA_AGENT=<bridge mandate config> BASE_SEPOLIA_ENV=<its .env> BASE_SEPOLIA_RPC=<RPC URL> \
ARC_TESTNET_AGENT=<Arc config> ARC_TESTNET_ENV=<its .env> ARC_TESTNET_RPC=<RPC URL> \
npm run bridge                         # 1 USDC to the account's own address on Arc testnet
npm run bridge -- --recipient <address>   # another recipient: refused before signing
```

The `.env` of each chain is what the CLI reads (its RPC, a bundler or the
gas wallet). At standard finality Circle's attestation of a burn from Base
Sepolia took 19 to 22 minutes on 2026-12-18; the kit waits for it.

## Tests

```sh
npm test         # node's test runner, through tsx
npm run typecheck
```

The tests run the pinned kit against the adapter with no chain and no
network: a stand-in for `agent-signer` records the arguments it is started
with and answers as told, a stand-in RPC answers the kit's reads, Circle's
attestation API is answered in the process, and any other request out of
it fails the test. They show: a bridge of 1 USDC under `direct()` and
`'SLOW'` reaches the CLI as one `order call` whose `depositForBurn` is the
recipe word for word, the kit's approval dropped, then one `op send` of
`receiveMessage` on the other chain, the kit ending in `success` with the
CLI's hashes; the kit reaches no telemetry and no fee API; the approval is
dropped only when it is exact; a fast transfer, the kit's own bridge
contract, a lone approval, another sender and a chain without a config are
refused before the CLI is started; the CLI's refusals (the recipient's word,
`PolicyFailed` from the EntryPoint's simulation or a bundler's estimate)
reach the kit as "signer declined" with their reason and leave no nonce
behind; a bundler's refusal of the signed operation, an exit after a
bundler accepted it, or after a timeout, is an
unknown outcome and not "declined", and its retries carry its nonce and
are never "declined" either, an `already used` among them. Each of the
adapter's rules was broken once on purpose to see a test fail (house
rule 2).

What they do not show: the mandate itself. The stand-in CLI judges nothing.
That the CLI refuses another recipient before signing, and the policy in
validation (`AA23`) when the decoder is not asked, is shown by the CLI's
and the contracts' tests and by the runs of 2026-12-18
([`docs/CIRCLE.md`](../../docs/CIRCLE.md#cctp-into-arc-testnet-2026-12-18));
`order call --nonce` by `calls_with_rules_under_a_mandate` in
`signer/crates/agent-signer/tests/anvil_cli.rs`. No example here has
tests against a local chain or a fork, and this one has none either.
`kit.send` is not tested.

## What to trust, and what not

- **The direct path is how the kit's code behaves, not a documented
  promise.** It rests on two things read in the pinned versions: a chain
  given as an object is used unchanged, and a chain without
  `kitContracts.bridge` burns at the messenger. A kit release that resolves
  chains by name would send every burn through its own contract, which the
  mandate refuses: safe, and the adapter stops working until that contract
  gets a recipe of its own.
- **`@circle-fin/adapter-viem-v2/next` is new** (1.12.0) and changes often;
  its signing strategies are documented in the package's types, not on
  Circle's site. The versions are pinned exactly: `@circle-fin/app-kit`
  1.24.2, `@circle-fin/adapter-viem-v2` 1.20.7, `viem` 2.38.3.
- **The kit's gas estimates are low** for an operation: it estimates a plain
  call from the account, without the operation's own validation.
- **The kit reads Circle's public list of CCTPx tokens** for its other
  provider, from the sandbox and the mainnet API alike, telemetry off or
  on, and the attestation of the burn. Neither carries the account in the
  request; the attestation request carries the burn's hash.
- **The kit takes the first message** Circle lists for the burn's
  transaction. A shared bundle with another CCTP burn could make it the
  wrong one; the kit's own check then fails the mint, and the funds stay at
  the account. Our gas wallet and the CLI's own `handleOps` carry one
  operation a transaction.

## Status

Built, tested as above, and run on 2026-12-19 (UTC): 1 USDC from Base Sepolia
into Arc testnet through the kit, the burn in
`0xc05b08db34b606648928aa2306b5fd21a2a15de992efb2db36ad56a16fc51076` and the mint in
`0x85dc65cdad80f53dbda75bd1f135bc733b16325b30859aae2cbc1d968fcd9870`, after the same
bridge to another recipient was declined by the signer with nothing sent
([`docs/CIRCLE.md`](../../docs/CIRCLE.md), the row "App Kit").
