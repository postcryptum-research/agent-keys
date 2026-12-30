# Examples: existing agent frameworks on a hardware-signed account

Each example takes an open-source agent stack and replaces its wallet layer
— usually a private key in a file or a custodial MPC/TEE wallet — with a
agent-keys agent account: a P-256 key inside a TPM, Secure Enclave or
TROPIC01, an ERC-4337 Kernel account on Base Sepolia, and an on-chain
mandate (`AgentPolicy`) that bounds what a compromised agent host can do.

All of them drive the same seam: `agent-signer op send --json` (one call →
one UserOperation signed in hardware → JSON result on stdout), and the App
Kit adapter also `agent-signer order call` for a call at a venue of rules.
Callers that may retry the same action pass `--nonce` with the nonce of
their first attempt, so a retry can never execute it twice.

| Example | Stack | What changes | Status |
|---|---|---|---|
| [`agentkit/`](agentkit/) | Coinbase AgentKit (TS) + LangChain/Claude | a new `EvmWalletProvider` | smoke test verified on Base Sepolia; run on the local test chain by CI on every pull request, with an x402 payment by the example's own action, calls outside the mandate refused through its action for any call, and two lists of calls that would move value or change rights on the account, fourteen written out and 123 in a file, each refused by the mandate |
| [agent-keys-skills](https://github.com/postcryptum-research/agent-keys-skills) | Claude Code, and any agent that reads the Agent Skills format | four skills that teach the agent the CLI: act within the mandate, review it, pay with x402, respond to a lost device; Claude Code installs them in one line | run by fresh agents on a local fork of Base Sepolia, with test keys and with keys in the Apple Secure Enclave |
| [`jinn/`](jinn/) | Jinn operator (Olas ecosystem) | a Safe broadcaster with a Kernel owner (`v = 1`) | adapter + demo verified on Base Sepolia; integration plan; first patch series for `Jinn-Network/mono`: Jinn's full solution loop (claim → deliver → settle) passes on its hermetic Anvil snapshot with a Kernel-owned Safe and the agent key in TROPIC01 |
| [`olas/`](olas/) | Olas / open-autonomy (Python) | Safe owner and keeper become the Kernel; consensus key stays, without funds | `transaction_settlement_abci` path verified on Base Sepolia; upstream plan |
| [`elizaos/`](elizaos/) | ElizaOS 1.7 (TS, Bun) + Claude | a plugin with its own wallet service instead of `plugin-evm`; `PAY_FOR_URL` pays x402 | smoke test verified on Base Sepolia (call lands, outsider refused, x402 paid) |
| [`x402/`](x402/) | x402 (HTTP 402 payments, USDC) | `agent-signer x402 fetch`: register under the mandate, then sign ERC-1271 | paid and settled on Base Sepolia (x402.org facilitator); reclaim verified |
| [`app-kit/`](app-kit/) | Circle's App Kit (TS), bridging USDC by CCTP | an adapter over the kit's signing strategy: the burn by `order call` under a bridge mandate, the mint by `op send` | tested against the pinned kit with a stand-in CLI and RPC; the live bridge from Base Sepolia into Arc testnet is pending |

Each of these stacks acts under a mandate the owner wrote. For the common
cases that mandate is written out in [`mandates/`](mandates/): six starter
agent configs (pay listed x402 sellers, the same with the gas billed in the
token, the same with feedback about a seller in ERC-8004's reputation
registry, send one token to one address, sell one pair at CoW Swap, call
listed functions) to copy and fill in, each run on a local chain by the CLI's
tests.

Background: `docs/ERC1271.md` — why the agent signs no general off-chain
messages, how Safes (Olas, Jinn) work anyway through `AgentPolicy`'s Safe
pass-through, and how x402 payments get a narrow ERC-1271 by registration.

## What each example shows on Base Sepolia

| Example | What changes | Shown on Base Sepolia |
|---|---|---|
| [Coinbase AgentKit](agentkit/) (TS, Claude via LangChain) | a new `EvmWalletProvider` | an allowed call lands; a transfer to an outsider — what a prompt injection asks for — is refused by `AgentPolicy` |
| [Agent skills](https://github.com/postcryptum-research/agent-keys-skills) (Claude Code and other agents) | four skills that teach the agent the CLI | — (run on a local fork of it: [the record](https://github.com/postcryptum-research/agent-keys-skills#run-on)) |
| [Jinn](jinn/) (Olas-based operator) | a Safe broadcaster whose Safe owner is the Kernel account | a claim-like call and a settlement-like MultiSend batch through the Safe execute; the Safe adding an owner is refused |
| [Olas](olas/) (open-autonomy, Python) | Safe owner and keeper become the Kernel account; the consensus key stays, without funds | a 1-agent service's `transaction_settlement_abci` path, built with open-autonomy's own code, settles through the Kernel; a keeper retry cannot execute twice |
| [ElizaOS](elizaos/) (1.7, Claude) | a plugin (`plugin-agent-keys`) instead of `plugin-evm`'s private key | an allowed call lands, a transfer to an outsider is refused; `PAY_FOR_URL` pays an x402 API from the mandate's USDC budget |
| [x402](x402/) (HTTP 402 payments) | `agent-signer x402 fetch`: each payment registered under the mandate, then signed | a paid API answers 200 and the x402.org facilitator settles the USDC on-chain; expired unused registrations are reclaimed |

The Jinn and Olas folders also hold an integration analysis with file:line
references, a patch plan and proposals for upstream; for Jinn, a first patch
series against `Jinn-Network/mono` (the venue loop on a Kernel-owned Safe,
[`examples/jinn/patches/`](jinn/patches/)).

## Common setup

```sh
cd signer
cargo build -p agent-signer --features tpm,tropic01   # the backends this machine has
```

The examples read `BASE_SEPOLIA_RPC_URL` and `BUNDLER_URL` from the project
`.env` (outside the repo) and the agent config from
`signer/agent.tropic01.base-sepolia.json` by default. The user running the
agent needs group `tss` (TPM) and/or `dialout` (TROPIC01).
