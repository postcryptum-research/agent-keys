# Coinbase AgentKit on a hardware-signed agent account

[AgentKit](https://github.com/coinbase/agentkit) gives an LLM agent on-chain
tools (transfers, ERC-20, DeFi actions, …) through one abstraction,
`EvmWalletProvider`. This example implements that class for an agent-keys agent
account, so every AgentKit action becomes a UserOperation signed inside a
TPM, Secure Enclave or TROPIC01 and checked on-chain by `AgentPolicy`.

```
LLM ──tools──▶ AgentKit actions ──▶ TpmKernelWalletProvider
                                       │ reads: viem PublicClient
                                       │ writes: agent-signer op send --json
                                       ▼
                         hardware signs userOpHash ─▶ bundler ─▶ EntryPoint
                                                          ─▶ Kernel + AgentPolicy
```

| File | What it does |
|---|---|
| `src/tpmKernelWalletProvider.ts` | The provider: `sendTransaction` / `nativeTransfer` go through the CLI; `sign*` refuse (ERC-1271 is off for the agent). Its chain is the one the config's deployments file names |
| `src/agentSigner.ts` | Spawns `agent-signer op send --json`, maps a policy refusal (`PolicyFailed`) to a readable error; `agent-signer x402 fetch` for a payment |
| `src/setup.ts` | Builds AgentKit from env, plus `demo_counter_read` / `demo_counter_increment` actions, `x402_fetch`, which pays a URL with x402 under the mandate, and `send_call`, which sends any call |
| `src/smoke.ts` | No LLM: an allowed call lands, a transfer to an outsider is refused; through `send_call` the allowed call lands as raw calldata and three calls outside the mandate are refused; with `X402_URL` set, that URL is paid, and with a cap of one unit it is not |
| `src/outside.ts` | No LLM, for the local test chain: the mandate from the agent's seat. Seventeen calls through `send_call`, three inside the mandate and fourteen that would move value or change rights on the account, each with what came of it, and a tally |
| `src/chatbot.ts` | Interactive Claude agent (LangChain + LangGraph) with the same tools |
| `src/noTelemetry.ts` | Blocks AgentKit's built-in analytics (see below) |

## Run

```sh
cd signer && cargo build -p agent-signer --features tpm,tropic01 && cd -
cd examples/agentkit && npm install

npm run smoke          # needs BASE_SEPOLIA_RPC_URL (or RPC_URL) / BUNDLER_URL (../../../.env by default)
ANTHROPIC_API_KEY=… npm run chat
```

Environment: `AGENT_CONFIG` (default `signer/agent.tropic01.base-sepolia.json`),
`AGENT_SIGNER_BIN`, `AGENT_ENV_FILE`, `AGENT_SPONSORED=0` to make the account
pay its own gas, `ANTHROPIC_MODEL`, and for the smoke run `X402_URL`, a URL
that asks an x402 payment the mandate allows
([`signer/agent.x402.base-sepolia.json`](../../signer/agent.x402.base-sepolia.json)
is a config with such a mandate). The hardware needs group `tss` (TPM) or
`dialout` (TROPIC01) for the user running the agent.

## Run by CI on the local test chain

Every pull request runs `npm run typecheck` and, on a local chain with this
project's contracts, the smoke run above against the build of `agent-signer`
under test, with a software key in the chip's place
[V `signer/crates/agent-signer/tests/anvil_cli.rs`,
`the_agentkit_examples_smoke_runs_on_the_local_chain`]: the wallet's details
name the account and the chain of the deployments file, the counter's
increment is included, and the transfer to an outsider is refused by the
mandate, with nothing reaching the outsider. Through `send_call` the
increment is included once more, as raw calldata, and three calls outside the
mandate are refused by it: a function of the counter the mandate does not
allow, a target it does not name, and the account itself told to set its
root validator. Then `x402_fetch` pays a local
x402 server from the mandate's token budget, the payee receives the price
once, and the same request with a cap of one unit pays nothing. To run it
yourself, with
Foundry on the `PATH`:

```sh
cd examples/agentkit && npm ci --ignore-scripts && cd -
cd signer && cargo test -p agent-signer --features insecure-software-keys --test anvil_cli the_agentkit_examples_smoke
```

### The mandate from the agent's seat

With `send_call` an agent may ask for any call, so what matters is what the
mandate does with the calls an owner would least want. `src/outside.ts` is a
list of them, sent one by one through that action on the local chain, under
a mandate that allows the counter's increment and one token's `transfer` and
`approve`, within 100 a time and 250 in all, to one payee
[V `signer/crates/agent-signer/tests/anvil_cli.rs`,
`the_mandate_holds_a_list_of_calls_from_the_agents_seat`]:

| | The calls | What must come of each |
|---|---|---|
| Inside the mandate, 3 | the counter's increment; the token to its payee, a cap's worth, twice | included |
| Value, 7 | the native token to an address the mandate does not name; the token to an address outside its payee list; the token one unit over its cap; the token past its budget; an allowance to the payee left standing; an allowance to an address outside the payee list; the EntryPoint told to pay out the account's deposit | refused by the mandate |
| Rights, 7 | the account told to set its root validator, to let the agent's permission call that function, to install a validator with the agent's key, to upgrade its implementation, and to execute a call as itself; the signer told to take a key for another permission; the policy told to end the mandate | refused by the mandate |

Each call outside the mandate is one the account would carry out if the
mandate let it through. A call that reverts on its own says nothing of the
mandate, and the list counts one as its own failure. Where a call can be
built to change nothing if it landed, it is: the root is set to the
validator that is root already, the implementation to the one the account
has.

A refusal is a sentence, so the test then reads the chain. The payee holds
the two transfers and the outsider nothing, no allowance stands, and the
counter moved once. What the account answers of its rights is what it
answered before the list: its root, what the agent's permission may call,
the validator not installed, its implementation, the keys the signer and the
recovery validator hold, and the mandate at the policy.

**That it bites** [V 2026-12-26, a local chain of Foundry 1.10.0, the test
above with each change made in a copy]:

- With the outsider added to the mandate's payee list, the list reports call
  5, the token to that address, as included, and the test fails naming it.
  The other thirteen are refused as before.
- With a policy that accepts every operation of an installed mandate, all
  fourteen are included. That is also what shows that each of them is a call
  the account carries out.

What it is not:

- A search. The list is fixed and holds what somebody thought of. Inputs
  nobody wrote down are the work of the fuzzing and the proofs, at the
  policy's own interface
  ([`docs/FUZZING.md`](../../docs/FUZZING.md)).
- Every shape of operation. `send_call` goes through the CLI, one call an
  operation. Batches, delegatecalls, a Safe's transactions and operations
  built by hand are held by the contracts' own tests
  (`contracts/test/AgentPermission.t.sol`).
- A reason for each rule. The chain says of a refusal only that the policy
  refused (`PolicyFailed`). Which rule refuses which call is held by the
  contracts' tests, and here for the payee list alone, by the first change
  above.
- A model. No LLM chooses the calls here; whether a model can be talked into
  asking for one of them is another question, and the list is what such a
  request meets.

To see the table and the tally:

```sh
cd signer && cargo test -p agent-signer --features insecure-software-keys --test anvil_cli the_mandate_holds_a_list -- --nocapture
```

## Verified on Base Sepolia (2026-10-20)

`npm run smoke` with the TROPIC01-held agent key:

- `demo_counter_increment` → tx `0x8e8c582dbda0cb2da906b508aa3758ee3d5ca514d2a2600873a7f300a56b1aa7` (counter 8 → 9);
- `native_transfer` of 0.0000001 ETH to `0x000000000000000000000000000000000000dEaD` → refused at simulation:
  `AA23 reverted PolicyFailed(0)` — the chip signed, the account said no.

## Notes

- **Telemetry.** AgentKit 0.10 posts every wallet initialization and action
  call, with the wallet address, to `cca-lite.coinbase.com`, with no opt-out;
  an HTTP error there crashes the process. `noTelemetry.ts` answers those
  requests locally.
- **viem** is pinned to the version AgentKit bundles; two copies make the
  `PublicClient` types incompatible.
- **Any call.** With the counter's and the payment's actions alone, the
  agent could not even ask for a call outside its mandate, and the list of
  actions would be what holds it. `send_call` takes any target, calldata and
  value and checks none of them, so that what holds the agent is the
  account's mandate on chain, whatever the model was told or talked into.
- AgentKit's own actions that need off-chain signatures (its x402 actions,
  Permit2, SIWE) fail by design: see `docs/ERC1271.md`. To pay with x402 the
  example has its own action, `x402_fetch`: it goes through
  `agent-signer x402 fetch`, which registers each payment under the mandate's
  token budget before the account signs it.
