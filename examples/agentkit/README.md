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
