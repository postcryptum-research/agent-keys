# agent-keys

**Generated in the chip. Seen by no one. Bound by the owner.**

Every AI agent needs a key to pay. A key that software can read, whether in a file, an environment variable
or the agent's own memory, can be copied by anything that reaches it and used without limit by whoever
steers the agent.

agent-keys removes both risks. No seed phrase and no file: each agent's key is generated inside its own chip
and works nowhere else, so there is nothing to copy. The agent spends only within the limits its owner sets,
enforced on chain, so whoever steers it can go no further.

[![license: MIT and Apache-2.0](https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-blue)](#license)
[![tests](https://github.com/postcryptum-research/agent-keys/actions/workflows/ci.yml/badge.svg?branch=master)](https://github.com/postcryptum-research/agent-keys/actions/workflows/ci.yml?query=branch%3Amaster)
[![secret scan](https://github.com/postcryptum-research/agent-keys/actions/workflows/gitleaks.yml/badge.svg)](https://github.com/postcryptum-research/agent-keys/actions/workflows/gitleaks.yml)
[![OpenSSF Scorecard](docs/img/openssf-scorecard.svg)](https://scorecard.dev/viewer/?uri=github.com/postcryptum-research/agent-keys)
[![OpenSSF Best Practices](https://www.bestpractices.dev/projects/18875/badge)](https://www.bestpractices.dev/projects/18875)
[![OpenSSF Baseline](https://www.bestpractices.dev/projects/18875/baseline)](https://www.bestpractices.dev/projects/18875)
[![crates.io](https://img.shields.io/crates/v/agent-signer)](https://crates.io/crates/agent-signer)
![status: testnet](https://img.shields.io/badge/status-testnet-orange)
![test networks: Base Sepolia, Sepolia, Arc, BNB testnet, Arbitrum Sepolia](https://img.shields.io/badge/test%20networks-Base%20Sepolia%20%C2%B7%20Sepolia%20%C2%B7%20Arc%20%C2%B7%20BNB%20testnet%20%C2%B7%20Arbitrum%20Sepolia-0052FF)
[![external audit: not yet](https://img.shields.io/badge/external%20audit-not%20yet-red)](#status)

**Standards:** [ERC-4337](docs/ARCHITECTURE.md) account · [ERC-7579](docs/CONTRACTS.md) modules ·
[ERC-1271](docs/ERC1271.md) signatures (registered payments and orders only) ·
[x402](docs/ERC1271.md#x402--registered-authorizations-implemented-since-agentpolicy-v6) `exact` payments ·
[ERC-8004](docs/ERC8004.md) identity (local chain only so far) · [MCP](docs/MCP_SERVER.md) server

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/img/how-it-works-dark.svg">
  <img src="docs/img/how-it-works-light.svg" alt="A key in a file against a key inside a chip, how one action goes, the mandate, and what happens when a device is stolen">
</picture>

## See it work

A run on Base Sepolia with the agent's key in a Mac's Secure Enclave
([the record](docs/SECURE_ENCLAVE.md#14-an-account-with-no-gas-wallet-a-public-bundler-2026-12-12)). A public
bundler delivers the operations, so the `.env` holds the RPC's and the bundler's addresses and no key; without
one, a gas wallet holding only gas money sends them
([FAQ](docs/FAQ.md#do-i-need-a-bundler-or-a-gas-wallet)). Options that only name the config and the `.env` are
left out below.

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

## What you get

- **No agent key file.** The agent's key is generated inside a TPM 2.0, an Apple Secure Enclave or a TROPIC01. It
  cannot be read or copied: not by malware, not by you.
- **Limits the chain enforces.** The owner sets a mandate: which contracts and functions, how much per action,
  a budget for each period and a total over the mandate's whole life, a time window, token limits. Anything
  else is refused on chain, whatever the agent is told to do.
- **One step to stop it.** The owner revokes the agent, or replaces its key, in one transaction.
- **The owner's key on a separate device.** A YubiKey today; phone apps exist as development builds. The
  agent's machine never holds it.
- **A cold recovery key.** It can replace a lost owner key and do nothing else, at once or, if the owner chose
  so, after a delay in which a recovery that is not theirs can be seen and stopped.
- **On top of the agent stack you have.** In Coinbase AgentKit, ElizaOS, Olas, Jinn and x402 payments, one
  command (`agent-signer op send --json`) replaces the key file or the custodial wallet
  ([`examples/`](examples/README.md), and
  [what each showed on Base Sepolia](examples/README.md#what-each-example-shows-on-base-sepolia)). Agent
  skills serve Claude Code and any agent that reads the Agent Skills format
  ([agent-keys-skills](https://github.com/postcryptum-research/agent-keys-skills)), and `agent-signer mcp`
  serves any MCP client the agent's own tools, and none of the owner's
  ([`docs/MCP_SERVER.md`](docs/MCP_SERVER.md)).

**What you do not get yet:** an external audit, and a mainnet deployment. It is testnet only today: see
[Status](#status).

## Quick start

**Install the release** with the feature for the machine's chip. It takes Rust 1.94.1 or later: `alloy`, which
the tool is built on, requires it, and cargo refuses an older one.

```sh
cargo install agent-signer --version 0.1.0-pre.5 --locked --features tpm            # Linux, TPM 2.0 (needs libtss2-dev and libclang-dev)
cargo install agent-signer --version 0.1.0-pre.5 --locked --features secure-enclave # macOS
cargo install agent-signer --version 0.1.0-pre.5 --locked --features windows-tpm    # Windows
```

`--version` is needed while every published version is a pre-release, and `--locked` builds with the
dependency versions the release was tested with, where cargo would otherwise take the newest. The tool reads
an account's config and the modules' addresses on its chain, both files of this repository: an account of
your own on Base Sepolia, through a public bundler,
[step by step](docs/GETTING_STARTED.md#run-an-agent-account-on-base-sepolia).

**Give an agent the skills.** In Claude Code (2.1.275 or later), all four in one step:

```
/plugin install agent-keys --marketplace postcryptum-research/agent-keys-skills
```

Other agents take them as folders:
[agent-keys-skills](https://github.com/postcryptum-research/agent-keys-skills#install).

**Try it without hardware.** A software backend stands in for the chip, for development and CI only:

```sh
git clone --recurse-submodules https://github.com/postcryptum-research/agent-keys
cd agent-keys/signer && cargo test
cargo test -p agent-signer --features insecure-software-keys --test anvil_cli   # the CLI end to end on a local chain
```

The contracts' tests, a TPM on Linux and the other platforms:
[`docs/GETTING_STARTED.md`](docs/GETTING_STARTED.md#quick-start).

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
> ([`docs/FAQ.md`](docs/FAQ.md#is-it-audited)). agent-keys runs on test networks (Base Sepolia, Sepolia, Arc testnet, BNB Smart Chain testnet, Arbitrum Sepolia) and holds no
> real funds. A third-party audit comes before any mainnet funds; until then, use it at your own risk.

**The latest release** is `v0.1.0-pre.5` (2026-12-25, UTC), a pre-release for test
networks on the commit the fourth full internal audit covered, with the fixes of its seventeen findings:
[notes](docs/releases/v0.1.0-pre.5.md) · [the audit](audits/audit8/README.md) ·
[changes since](CHANGELOG.md) · [what runs where, and how it is audited](docs/README.md#status-and-records).

**Formal verification.** Beyond tests and fuzzing, the mandate's budget rules are proved on the contract
with Kontrol and with Halmos, for every amount over one or two operations, and its accounting over
a history of any length is proved in a model in Lean 4, whose histories are replayed on the contract. It is
our own work and does not stand in for the external audit:
[the proofs](docs/FUZZING.md#beyond-fuzzing-a-proof-of-the-budget) · [the model](docs/ACCOUNTING_MODEL.md).

**Checked from outside.** The x402 client passes all six checks of
[x402-conformance](https://github.com/atsp-protocol/x402-conformance) 1.8.0 that apply to it, run by
Ryan Gillespie, Optitransfer, on 2026-12-22. The first run found one fault, which is fixed. It is a check of the
protocol, not a security audit: [the report and the second run](audits/x402-conformance/README.md).

## Docs

New here? [How it works](docs/HOW_IT_WORKS.md), the idea on one page, and
[in technical terms](docs/HOW_IT_WORKS.md#in-technical-terms) for an engineer: the chip, the P-256 check on
chain, why not a plain EOA. Then:
[FAQ](docs/FAQ.md) · [Getting started](docs/GETTING_STARTED.md) · [The agent's config](docs/AGENT_CONFIG.md) ·
[One operation, chip to chain](docs/WALKTHROUGH.md) ·
[Architecture](docs/ARCHITECTURE.md), with the IoT reference design it generalizes ·
[Contracts](docs/CONTRACTS.md) · [MCP server](docs/MCP_SERVER.md) · [Every page](docs/README.md)

## License

Apache-2.0 for `signer/` and `mobile/`, MIT for the rest; by directory, with the reasons:
[`docs/LICENSING.md`](docs/LICENSING.md).

## Contributing · Security · Contact

Improvements and fixes are welcome: [CONTRIBUTING.md](CONTRIBUTING.md) has the build, the tests and what a
pull request needs.

Report a vulnerability privately through the [security policy](SECURITY.md), not in a public issue.

To talk about the project, or about keeping an agent's funds within limits with it, reach out on
[Telegram @kupermind](https://t.me/kupermind).

[![Website](https://img.shields.io/badge/Website-0D9488?logo=data:image/svg%2Bxml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAyNCAyNCIgZmlsbD0ibm9uZSIgc3Ryb2tlPSJ3aGl0ZSIgc3Ryb2tlLXdpZHRoPSIyIiBzdHJva2UtbGluZWNhcD0icm91bmQiIHN0cm9rZS1saW5lam9pbj0icm91bmQiPjxjaXJjbGUgY3g9IjEyIiBjeT0iMTIiIHI9IjEwIi8%2BPHBhdGggZD0iTTIgMTJoMjAiLz48cGF0aCBkPSJNMTIgMmExNS4zIDE1LjMgMCAwIDEgNCAxMCAxNS4zIDE1LjMgMCAwIDEtNCAxMCAxNS4zIDE1LjMgMCAwIDEtNC0xMCAxNS4zIDE1LjMgMCAwIDEgNC0xMHoiLz48L3N2Zz4%3D)](https://postcryptum.io) [![X](https://img.shields.io/badge/X-000000?logo=x&logoColor=white)](https://x.com/PostCryptumHQ) [![Telegram](https://img.shields.io/badge/Telegram-26A5E4?logo=telegram&logoColor=white)](https://t.me/kupermind)
