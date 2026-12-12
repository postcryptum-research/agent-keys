# agent-keys

**Generated in the chip. Seen by no one. Bound by the owner.**

Every AI agent needs a key to pay. A key that software can read, whether in a file, an environment variable
or the agent's own memory, can be copied by anything that reaches it and used without limit by whoever
steers the agent.

agent-keys removes both risks. No seed phrase and no file: each agent's key is generated inside its own chip
and works nowhere else, so there is nothing to copy. The agent spends only within the limits its owner sets,
enforced on chain, so whoever steers it can go no further.

[![license: MIT and Apache-2.0](https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-blue)](#license)
[![secret scan](https://github.com/postcryptum-research/agent-keys/actions/workflows/gitleaks.yml/badge.svg)](https://github.com/postcryptum-research/agent-keys/actions/workflows/gitleaks.yml)
![status: testnet](https://img.shields.io/badge/status-testnet-orange)
![chain: Base Sepolia](https://img.shields.io/badge/chain-Base%20Sepolia-0052FF)
[![external audit: not yet](https://img.shields.io/badge/external%20audit-not%20yet-red)](#status)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/img/how-it-works-dark.svg">
  <img src="docs/img/how-it-works-light.svg" alt="A key in a file against a key inside a chip, how one action goes, the mandate, and what happens when a device is stolen">
</picture>

## What you get

- **No key file.** The agent's key is generated inside a TPM 2.0, an Apple Secure Enclave or a TROPIC01. It
  cannot be read or copied: not by malware, not by you.
- **Limits the chain enforces.** The owner sets a mandate: which contracts and functions, how much per action,
  a budget, a time window, token limits. Anything else is refused on chain, whatever the agent is told to do.
- **One step to stop it.** The owner revokes the agent, or replaces its key, in one transaction.
- **The owner's key on a separate device.** A YubiKey today; phone apps exist as development builds. The
  agent's machine never holds it.
- **A cold recovery key.** It can replace a lost owner key and do nothing else.
- **On top of the agent stack you have.** Coinbase AgentKit, ElizaOS, Olas, Jinn, a Claude Code skill, x402
  payments ([`examples/`](examples/README.md)), and any MCP client: `agent-signer mcp` serves the agent's
  own tools, and none of the owner's ([`docs/MCP_SERVER.md`](docs/MCP_SERVER.md)).

**What you do not get yet:** an external audit, and a mainnet deployment. It is testnet only today: see
[Status](#status).

## See it work

A run on Base Sepolia with the agent's key in a Mac's Secure Enclave, from the record in
[`docs/SECURE_ENCLAVE.md`](docs/SECURE_ENCLAVE.md#14-an-account-with-no-gas-wallet-a-public-bundler-2026-12-12).
The operations go through a public bundler, so the `.env` holds two addresses, the RPC's and the bundler's,
and no key. Options that only name the config and the `.env` are left out of the commands. (A setup that
submits its own operations uses a gas wallet instead: an ordinary hot wallet that holds gas money only and is
outside what agent-keys protects; [FAQ](docs/FAQ.md#do-i-need-a-bundler-or-a-gas-wallet).)

**1. The key is made inside the chip.** Only its public half ever comes out.

```console
$ agent-signer key create --enclave agent-keys-bundler-demo
{
  "key": "agent-keys-bundler-demo",
  "x": "0x277e6df07dc52767e081ccaba579a0e82fead8c269a458606a89e268f64362fe",
  "y": "0x2629041b38e7f33b8fb5aca0276bef536d33cdaa9c6df9a1e0e2a44879d683bd",
  "fingerprint": "5PT5O-JWEO6-5J3OD-SZSSA"
}
```

**2. The account has its address before it exists.** The owner sends it some test ETH from any wallet
([the transfer](https://sepolia.basescan.org/tx/0xbe18e14a756e2d211691b1e0cec1344eec824fe6c993a2bc319bd03c012178d5)).

```console
$ agent-signer account status
account:        0x6bB73920bA44155C76ff9c11bA53c54968b1BF6B (derived from keys + mandate)
deployed:       false
gas wallet:     (none — operations go through the bundler)
```

**3. The agent's first operation creates the account and acts within its mandate.** It increments a counter;
the bundler puts the operation on chain from its own wallet, and the account pays the gas
([the transaction](https://sepolia.basescan.org/tx/0xed229edb1a4ba6f1053dbe9c247ece64c2eae635a4464d097b872b38af0f3f99)).

```console
$ agent-signer demo
path:           permission (agent key)
gas paid by:    the account
userOpHash:     0xe1aece7c9176a17721c9df8d76c71f0e7af12754207d4a7470f8e22cddb2fc9f
delivery:       bundler accepted, waiting for inclusion
included: tx 0xed229edb1a4ba6f1053dbe9c247ece64c2eae635a4464d097b872b38af0f3f99 (block 70898315, 703756 gas)
counter:  15 -> 16
```

**4. A prompt injection asks for one wei to an outsider.** The bundler's simulation runs the policy, which
refuses it (`PolicyFailed(0)`): nothing is signed, and no gas is spent.

```console
$ agent-signer op send --target 0x000000000000000000000000000000000000dEaD --wei 1
Error: eth_estimateUserOperationGas
    UserOperation reverted during simulation with reason: AA23 reverted 0x3e4983f60000000000000000000000000000000000000000000000000000000000000000
```

## In technical terms

An AI agent (or any unattended process) signs its on-chain actions with a key
that lives in a secure element — a TPM 2.0 on Linux or Windows, a Tropic
Square TROPIC01, Apple's Secure Enclave — and never exists as a file. Its account is an
ERC-4337 smart account that verifies the chip's **P-256** signature on-chain
through the RIP-7212 precompile. No secp256k1 key, no MPC, no custodian: the
only on-chain owner is the public key of the chip.

Why a smart account and not a plain EOA: every secure element speaks NIST
P-256 and none speaks secp256k1, which an EOA needs. Account abstraction
removes that wall: the chip stays a P-256 signer, and the account checks its
signature itself.

## Quick start

No hardware is needed: a software backend stands in for the chip, for development and CI only. The blocks
continue one another, so paste them in order.

**Get the code**, with the contracts' dependencies:

```sh
git clone --recurse-submodules https://github.com/postcryptum-research/agent-keys
cd agent-keys
```

**Test the signer**, and the core it shares with the phone apps (a crate outside the signer's workspace):

```sh
cd signer && cargo test
cd ../mobile/owner-core && cargo test
```

**Run the CLI end to end** on a local anvil: the real CLI against EntryPoint, Kernel, our modules, a Safe, a
paymaster, a fake bundler and an x402 server. The keys are software keys, which only this test-only build
accepts.

```sh
cd ../../signer
cargo test -p agent-signer --features insecure-software-keys --test anvil_cli
```

**Test the contracts.** From Foundry 1.8 the P-256 precompile (RIP-7212) comes with the Osaka EVM:

```sh
cd ../contracts && forge test --evm-version osaka
```

Foundry 1.8 or later: the P-256 precompile the tests need comes with the Osaka rules.

Linux with a TPM, the `vector` command and the other platforms:
[`docs/GETTING_STARTED.md`](docs/GETTING_STARTED.md#quick-start).
An account of your own on Base Sepolia, step by step:
[`docs/GETTING_STARTED.md`](docs/GETTING_STARTED.md#run-an-agent-account-on-base-sepolia).

## If the worst happens

| What happens | A&nbsp;key&nbsp;in&nbsp;a&nbsp;file | agent-keys |
|---|---|---|
| Malware reads the disk | all&nbsp;funds&nbsp;gone | nothing of the account's — its keys are not in files |
| Prompt injection: "send everything to 0xdead" | sent | refused on-chain, unless the mandate allows that transfer — then at most its limits |
| Malware takes over the agent itself | all&nbsp;funds&nbsp;gone | at most what the mandate allows, until the owner revokes the agent |
| The laptop is stolen | the&nbsp;key&nbsp;is&nbsp;copied | the key cannot be copied out of the chip; a thief who gets the machine running can sign as the agent, held to the mandate, until the owner revokes ([more](docs/HOW_IT_WORKS.md#if-a-device-is-stolen)) |

More, including a stolen device: [`docs/HOW_IT_WORKS.md`](docs/HOW_IT_WORKS.md).

## Status

> [!WARNING]
> **No external audit yet.** The reviews so far are internal, not a professional third-party audit
> ([`docs/FAQ.md`](docs/FAQ.md#is-it-audited)). agent-keys runs on test networks (Base Sepolia, Sepolia, Arc testnet) and holds no
> real funds. A third-party audit comes before any mainnet funds; until then, use it at your own risk.

**The latest release** is `v0.1.0-pre.3` (2026-12-11): a pre-release for test networks, tagged on the
commit the second full internal audit covered with the fix of its one finding, re-read by the auditing
side. Its notes:
[`docs/releases/v0.1.0-pre.3.md`](docs/releases/v0.1.0-pre.3.md); the audit's record:
[`audits/audit6`](audits/audit6/README.md); what changed since the tag, the fixes of findings first:
[`CHANGELOG.md`](CHANGELOG.md).

What runs today, phase by phase and backend by backend, with the transactions:
[`docs/STATUS.md`](docs/STATUS.md).
Where the contracts are deployed, chain by chain, with every earlier instance:
[`docs/DEPLOYMENTS.md`](docs/DEPLOYMENTS.md). How a redeploy is done and
recorded: [`docs/REDEPLOY.md`](docs/REDEPLOY.md). How a finding will be
answered once contracts run on a mainnet:
[`docs/PRODUCTION.md`](docs/PRODUCTION.md). What the project wants and
can do about post-quantum signatures:
[`docs/POST_QUANTUM.md`](docs/POST_QUANTUM.md). The third-party code it
builds on, with versions and audits: [`docs/THIRD_PARTIES.md`](docs/THIRD_PARTIES.md).
The internal audits of this repository, with what became of each finding:
[`audits/`](audits/README.md). How releases are tagged and when a full
audit freezes the product code: [`docs/RELEASES.md`](docs/RELEASES.md).
What changed in each release: [`CHANGELOG.md`](CHANGELOG.md).

## Docs

New here? Start with [`docs/HOW_IT_WORKS.md`](docs/HOW_IT_WORKS.md) — the idea on one page. [`docs/FAQ.md`](docs/FAQ.md) walks through two setups (a Linux
laptop with $100, a Mac with a scheduled $100k budget) and common questions;
[`docs/AGENT_CONFIG.md`](docs/AGENT_CONFIG.md) specifies the agent config file
and how it maps to what the contracts enforce.
[`docs/WALKTHROUGH.md`](docs/WALKTHROUGH.md) follows one operation from the
chip to the chain, step by step, with the bytes of a real run.
See [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) for the design and
[`docs/BENCHMARK.md`](docs/BENCHMARK.md) for what each authorization method
costs — P-256 through the precompile costs about what `ecrecover` does at
RIP-7212's price and half again as much at Ethereum's (EIP-7951), and the
whole agent path adds about 86k to 89k gas per operation.
Each contract, who calls it, what it keeps and what it refuses:
[`docs/CONTRACTS.md`](docs/CONTRACTS.md).
What an agent can do at well-known protocols under a mandate — Aave on
Ethereum, Base and four more networks, Compound, Morpho, Lido and other
staking, vaults, Curve, Circle's bridge and Base's — which calls to allow,
which need a rule for their arguments, and which never:
[`docs/DAPPS.md`](docs/DAPPS.md).
Circle's products under a mandate — USDC, EURC, CCTP, gas in USDC through
Circle's paymaster, its x402 facilitator — what is in use, with its
transactions, and what could be added:
[`docs/CIRCLE.md`](docs/CIRCLE.md).
A trading agent end to end — an account created by the agent, its owner key
moved to a phone, a trading mandate approved there, and an order filled on
CoW Swap — step by step, with every transaction:
[`docs/TRADING_WALKTHROUGH.md`](docs/TRADING_WALKTHROUGH.md).
How an agent's framework reaches these tools over MCP — `agent-signer
mcp`, a server of the agent's own tools on standard input and output, with
no owner tool; not yet released as a bundle or listed in a registry:
[`docs/MCP_SERVER.md`](docs/MCP_SERVER.md).
How this compares with what else exists — old-phone signers such as Cake
Wallet's Cupcake, hosted agent-wallet platforms, passkey accounts and the
nearest open-source projects: [`docs/related/`](docs/related/README.md).

## Examples

Open-source agent stacks with their wallet layer — a key file or a custodial
wallet — replaced by a hardware-signed agent account. All of them go through
one seam, `agent-signer op send --json` (x402 payments through
`agent-signer x402 fetch`); details in
[`examples/README.md`](examples/README.md).

[Coinbase AgentKit](examples/agentkit/) · [Claude Code / OpenClaw skill](examples/claude-skill/) ·
[Jinn](examples/jinn/) · [Olas](examples/olas/) · [ElizaOS](examples/elizaos/) · [x402](examples/x402/).
What each one changes and what it showed on Base Sepolia:
[`examples/README.md`](examples/README.md#what-each-example-shows-on-base-sepolia).

## Reference

Y. Madhwal, *Integrating Secure Elements with Account Abstraction for
Autonomous IoT Blockchain Agents* (Skoltech research seminar, 2026) — the same
design with an ATECC608A; this project generalizes it to the TPM / Secure
Enclave in ordinary machines and to AI agents.

## License

The repository is under two permissive licenses, by directory:

| Path | License | Files |
|---|---|---|
| `signer/` — `hw-signer`, `agent-signer`, the Swift shim | Apache-2.0 | [`signer/LICENSE`](signer/LICENSE), [`signer/NOTICE`](signer/NOTICE) |
| `mobile/` — `owner-core` and the owner apps | Apache-2.0 | [`mobile/LICENSE`](mobile/LICENSE), [`mobile/NOTICE`](mobile/NOTICE) |
| everything else — `contracts/`, `examples/`, `scripts/`, `legacy/`, `docs/` | MIT | [`LICENSE`](LICENSE) |

The signer is Apache-2.0 for its explicit patent grant and contribution
terms, which matter for security software adopted by companies; versions
published before the change were MIT and stay available under MIT. The
contracts stay MIT so that any account, module or framework can import them,
and their SPDX headers match the verified on-chain sources. Contributions are
accepted under the license of the directory they change. Third-party code —
the git submodules under `contracts/lib`, crates and npm packages, and the
files under `experimental/hybrid/third_party` — keeps its own license; each
is listed with its source in [`docs/THIRD_PARTIES.md`](docs/THIRD_PARTIES.md).

## Contributing · Security · Contact

Improvements and fixes are welcome: [CONTRIBUTING.md](CONTRIBUTING.md) has the build, the tests and what a
pull request needs.

Report a vulnerability privately through the [security policy](SECURITY.md), not in a public issue.

To talk about the project, or about keeping an agent's funds within limits with it, reach out on
[Telegram @kupermind](https://t.me/kupermind).

[![Website](https://img.shields.io/badge/Website-0D9488?logo=data:image/svg%2Bxml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAyNCAyNCIgZmlsbD0ibm9uZSIgc3Ryb2tlPSJ3aGl0ZSIgc3Ryb2tlLXdpZHRoPSIyIiBzdHJva2UtbGluZWNhcD0icm91bmQiIHN0cm9rZS1saW5lam9pbj0icm91bmQiPjxjaXJjbGUgY3g9IjEyIiBjeT0iMTIiIHI9IjEwIi8%2BPHBhdGggZD0iTTIgMTJoMjAiLz48cGF0aCBkPSJNMTIgMmExNS4zIDE1LjMgMCAwIDEgNCAxMCAxNS4zIDE1LjMgMCAwIDEtNCAxMCAxNS4zIDE1LjMgMCAwIDEtNC0xMCAxNS4zIDE1LjMgMCAwIDEgNC0xMHoiLz48L3N2Zz4%3D)](https://postcryptum.io) [![X](https://img.shields.io/badge/X-000000?logo=x&logoColor=white)](https://x.com/PostCryptumHQ) [![Telegram](https://img.shields.io/badge/Telegram-26A5E4?logo=telegram&logoColor=white)](https://t.me/kupermind)
