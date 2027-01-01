# Status: what runs today

**Status: it runs on Base Sepolia.** An account whose owner key and agent key
both live in a TPM 2.0 executed its first operation on 2026-10-20 — the agent
key, bound by `AgentPolicy`, incremented the demo counter; the operation was
built and submitted by `agent-signer`, with no bundler, paymaster or custodian
in between:
account [`0xEdB645B14e2f952C5784e34949b58F0826fBc9E9`](https://sepolia.basescan.org/address/0xEdB645B14e2f952C5784e34949b58F0826fBc9E9),
tx [`0x785332105fd8085d50e542ff9f677eba964399bbc0d71333ddd71fed03e669bb`](https://sepolia.basescan.org/tx/0x785332105fd8085d50e542ff9f677eba964399bbc0d71333ddd71fed03e669bb).

- Phase 0 — a signature produced inside a real TPM verifies on-chain (RIP-7212).
- Phase 1 — on ZeroDev Kernel v3.3 (ERC-7579): `P256Validator` makes the chip
  the account's root; `P256Signer` + `AgentPolicy` make it an *agent
  permission* bound by a call allow-list, value cap, budget and expiry.
- Phase 2 — `agent-signer` (Rust) derives the account, builds the
  UserOperation, signs its hash in the TPM and submits it through
  `EntryPoint.handleOps` itself.
- Phase 3 — `WhitelistPaymaster` sponsors listed accounts, so an agent
  account need not hold ETH at all (`demo --sponsored`,
  tx [`0xae73b53d17b74ad8c7b6d65f8cc98abd40c513a808b09764828dff8a3a5f2106`](https://sepolia.basescan.org/tx/0xae73b53d17b74ad8c7b6d65f8cc98abd40c513a808b09764828dff8a3a5f2106));
  the owner key rotates or revokes the agent's mandate in one root operation
  (tx [`0x4519a35b5acdc19ffe713326964b5214677825d11040684f9869adbd8b195370`](https://sepolia.basescan.org/tx/0x4519a35b5acdc19ffe713326964b5214677825d11040684f9869adbd8b195370));
  TPM keys can be sealed to the measured boot state (`key create --pcrs
  0,2,4,7`) and a sealed agent key ran on-chain
  (tx [`0xc8117420694a9c17d3c91a14df3ce70f00298d2bc0fcd38f55997c1bfc75db4b`](https://sepolia.basescan.org/tx/0xc8117420694a9c17d3c91a14df3ce70f00298d2bc0fcd38f55997c1bfc75db4b));
  operations can also go through an ERC-4337 bundler instead of our own
  `handleOps` — a public bundler accepted and included one
  (tx [`0xb42e30ae72ac8d676c33198b65ae85e8ef06936d15b28cda5832ed4cc0527675`](https://sepolia.basescan.org/tx/0xb42e30ae72ac8d676c33198b65ae85e8ef06936d15b28cda5832ed4cc0527675)).
- More hardware — the agent permission was rotated onto a key inside a
  **TROPIC01** open-architecture secure element, which then signed a
  sponsored operation
  (tx [`0x6c1060b43c1a40e3d123fe766adad914edccac8e9596cc1dc658617cf53622b5`](https://sepolia.basescan.org/tx/0x6c1060b43c1a40e3d123fe766adad914edccac8e9596cc1dc658617cf53622b5));
  the **Windows TPM** backend (CNG) ran on a Windows 11 PC and its signature
  is one of the test vectors; the **Apple Secure Enclave** backend ran on an
  M1 Mac — an account whose owner and agent keys both live in the enclave
  executed an agent operation
  (tx [`0xc431bafe3588431c82b96aac7318c3c4340e16be784322bba5d801f3a401300c`](https://sepolia.basescan.org/tx/0xc431bafe3588431c82b96aac7318c3c4340e16be784322bba5d801f3a401300c))
  and a root operation
  (tx [`0x547e4fa8caf1b5725f9043ece7df13f3e713c98107f1b1726ac24139674da40c`](https://sepolia.basescan.org/tx/0x547e4fa8caf1b5725f9043ece7df13f3e713c98107f1b1726ac24139674da40c)),
  and its signature is one of the test vectors.
- The policy in parts — deployed on Base Sepolia, Sepolia and Arc testnet
  on 2026-11-28 from commit `0359e51a09c18f1e93902587fc8373c4350668da`, a
  stack of pull requests then not yet merged, merged on 2026-12-01 ([`docs/DEPLOYMENTS.md`](DEPLOYMENTS.md)):
  `AgentPolicy` divided into a fixed policy, its install code, and judges
  each mandate pins (the Safe judge, the venue decoders), with a guardian
  per mandate who may pause one of them; 19,554 of the 24,576 bytes a
  contract may hold as deployed (20,525 in the source since #263 and #264),
  from 24,437
  ([`docs/ARCHITECTURE.md`](ARCHITECTURE.md#the-policy-on-chain-in-parts),
  [#251](https://github.com/postcryptum-research/agent-keys/issues/251)).
  Run on it the same day: on Arc testnet one budget for USDC and a
  guardian pausing CCTP's rules while payments went on
  ([`docs/CIRCLE.md`](CIRCLE.md)); on Base Sepolia a Safe driven through
  the Safe judge, and the judge paused and lifted by a guardian
  ([`docs/CONTRACTS.md`](CONTRACTS.md#safeshapes)); on Sepolia a guardian's
  pause of CoW Swap voiding an order the agent had registered
  ([`docs/DAPPS.md`](DAPPS.md)); the mandates of the
  test accounts moved to it ([`docs/REDEPLOY.md`](REDEPLOY.md)).
  Redeployed on 2026-12-03 (on Arc testnet, 2026-12-04) from commit
  `db685896acc99c6197cf970369921c4ba6c9011f`, now on `master`: the same
  division with what the source had gained since (the guards of #282 and
  #285, the judge's gas bound, the view of who paused a module, the carry
  of spent amounts at a rotation); 21,695 bytes as deployed
  ([#311](https://github.com/postcryptum-research/agent-keys/issues/311)).
  The runs named above were made on the instance of 2026-11-28. On
  2026-12-05 the owner moved the test accounts' mandates to the instance of
  2026-12-03, and the agent ran on it, a carry of spent amounts across a
  rotation included ([`docs/REDEPLOY.md`](REDEPLOY.md), #329).
  Redeployed on 2026-12-17 on the three networks from commit
  `bcc8515366bd6f62193537a0f008fc70e5c269dd`, then the head of `master`: the
  same policy with totals over a mandate's life beside its budgets per
  period
  ([#470](https://github.com/postcryptum-research/agent-keys/issues/470));
  22,745 bytes as deployed, at
  `0x0cE01e5dC94cCa22db64D9c846ccfb9a5F4B35Aa`. The CLI writes and reads
  totals, and the phone's core shows them on these networks from 0.3.13
  on. The same day the owner moved four mandates of the test accounts to
  it, and the agent ran under each: the counter under the two on Base
  Sepolia, a payment on Arc testnet, a supply to Compound and a withdrawal
  on Sepolia. One of them, rotated once more into permission `0x61726344`
  of the account `0xae7b1a3f214d27C55129896CD92B742C311C8BC8` on Base
  Sepolia, is the first mandate on a test network with a total over its
  life
  (tx [`0xae2139a7a3100b44340d26e3e23ac34db8bc5c8f11941dec2cb7f2c1fb278f4d`](https://sepolia.basescan.org/tx/0xae2139a7a3100b44340d26e3e23ac34db8bc5c8f11941dec2cb7f2c1fb278f4d)):
  2000000000000000000 wei, of which its first operation charged
  6050000000000. No run has shown a total refusing a charge; the tests
  and proofs of #473 and #478 cover that
  ([`docs/REDEPLOY.md`](REDEPLOY.md#moving-permissions-to-the-policy-of-2026-12-17)).
  Redeployed on 2026-12-18 on the three networks from commit
  `a6315cf4c74c4d297c589c1c4ceb3a4ce9e37495`: the same policy with the target
  rule of #495, under which a mandate may name neither a validator the
  account has installed nor a module's `onInstall` or `onUninstall`, on its
  allow-list or through a venue; 22,858 bytes as deployed, at
  `0x1fCc37F0227046d939cccb04D7Fb89C1774603B4`. The same day the owner moved
  eight mandates of the test accounts to it, each until 2027-03-31: the
  four of the instance of 2026-12-17 and four that earlier instances still
  held, four of the eight signed on the phone, from the owner app 0.4.14
  (core 0.3.15). The mandate with a total kept what its total had been
  charged, the first total carried from one instance to another
  (tx [`0xdd7ae5263c347f0777f893569e22ea4c0a0e1e03133e759c6de51ff2218e714b`](https://sepolia.basescan.org/tx/0xdd7ae5263c347f0777f893569e22ea4c0a0e1e03133e759c6de51ff2218e714b)).
  A ninth mandate, added on Base Sepolia, holds the agent to one kind of
  call, a transfer of USDC by CCTP to the account's own address on Arc
  testnet, and the agent made three, delivering each mint on Arc itself
  ([`docs/CIRCLE.md`](CIRCLE.md#cctp-into-arc-testnet-2026-12-18)). The
  account of the first operation,
  `0xEdB645B14e2f952C5784e34949b58F0826fBc9E9`, is left as it is, by its
  owner's decision: its mandates stay on the earlier instances
  ([`docs/REDEPLOY.md`](REDEPLOY.md#moving-permissions-to-the-policy-of-2026-12-18)).
- Two more test networks — on 2026-12-19 every contract of the deploy
  script was deployed on BNB Smart Chain testnet (chain 97), whose gas
  token is tBNB, and on Arbitrum Sepolia (chain 421614), from commit
  `0a6ac8815240323b35ff1c6f38591715095eb7f0`, which builds each as
  `a6315cf4c74c4d297c589c1c4ceb3a4ce9e37495` does: the policy of 2026-12-18 at
  `0x1fCc37F0227046d939cccb04D7Fb89C1774603B4` on both, a swap at
  PancakeSwap's router on the first and at Uniswap's on the second, bids at
  Seaport on both and Circle's Gateway on the second. On BNB Smart Chain
  testnet a staker of this project's own, staked with 0.1 tBNB, stands in
  front of Kernel's factory, as on Arc testnet. The phone knows both
  networks from core 0.3.20 on. On BNB Smart Chain testnet the first
  account ran on 2026-12-20: created through that staker by its agent's
  first operation, its root on a phone's key, and a swap at PancakeSwap by
  its agent under a mandate approved on the phone
  ([`docs/DAPPS.md`](DAPPS.md#on-a-chain-the-first-run-on-bnb-smart-chain-testnet-2026-12-20)).
  On Arbitrum Sepolia the first account ran the same day: created through
  ZeroDev's staker by its agent's first operation, its root on a phone's
  key, and a swap at Uniswap by its agent under a mandate approved on the
  phone, the swap's gas paid in USDC through Circle's paymaster
  ([`docs/DAPPS.md`](DAPPS.md#on-a-chain-the-first-run-on-arbitrum-sepolia-2026-12-20)).
- The policy that pays no one the owner did not name — on 2026-12-22 the
  `AgentPolicy` of that day was deployed on all five test networks from commit
  `fd7833891db5a21163feeb7060dca434ccfb4d82`, at
  `0x7F6a41092352164d66F0be0D0a5Da7e8df56CD17` on each. It is the first
  instance with the rules of #514: a token, or an ERC-6909 id, is paid to a
  list of addresses or to nobody, and a mandate sets a ceiling on the price
  per gas and names the paymasters that may sponsor it. It is also the
  first in four contracts, 15,587 bytes in the policy itself, with its
  install, its views and its registrations in fixed parts it calls by
  DELEGATECALL (#251). Circle's Gateway decoder reached Sepolia in the same
  run ([`docs/DEPLOYMENTS.md`](DEPLOYMENTS.md)). The same day the owner
  moved thirteen mandates of the test accounts to it, seven of them signed
  on the phone, from the owner app 0.4.22 (core 0.3.24), and the agent has
  since run under each: among others an x402 payment, a CCTP transfer into
  Arc testnet, Gateway transfers both ways between it and Base Sepolia,
  USYC, and swaps on Sepolia, Arbitrum Sepolia and BNB Smart Chain testnet
  ([`docs/REDEPLOY.md`](REDEPLOY.md#moving-permissions-to-the-policy-of-2026-12-22)).
- The fixes of the eighth audit on the test networks — on 2026-12-24 six
  contracts were deployed on all five from commit
  `e43ff74dccabb8be9e9c46a72bed673f30c915d6`. That day's `AgentPolicy`, at
  `0x6C7D35414A2A3Fa1e7C3aa2AeB8f060bed52FF37` on each, has a new
  `PolicyRecords`, which returns the native charge of a reclaimed x402
  payment (AK8-11). `P256Validator`, `P256RecoveryValidator` and
  `P256Signer` are at new addresses and refuse the curve's point with
  x = 0 at install (#577). `TimelockedP256RecoveryValidator`, the recovery
  key behind a delay, is on a network for the first time, at
  `0x3c7DcC103baEeaeBC43b648dB0484f0aC7D88860` (#557). The owner app 0.4.25
  (core 0.4.1) knows them. On 2026-12-24 and 2026-12-25 the owner of the
  test accounts moved seven of them to these instances in thirty
  operations, nineteen signed on the phone, and the agent has since run
  under the moved mandates: among others an x402 payment, Gateway
  transfers both ways between Arc testnet and Base Sepolia, a CCTP
  transfer into Arc testnet, USYC, and swaps on Sepolia, Arbitrum Sepolia
  and BNB Smart Chain testnet. On 2026-12-25 a recovery ran through the
  validator with a delay on Arbitrum Sepolia: the start, the takeover
  after ten minutes and the root handed back to the phone's key
  ([`docs/REDEPLOY.md`](REDEPLOY.md#moving-accounts-to-the-instances-of-2026-12-24)).
- Safes — `AgentPolicy` v3 lets the agent drive a Safe its account owns
  (Olas / Jinn service Safes) and still judges the Safe transaction's
  *inner* call, or every leg of a MultiSend batch, against the mandate
  ([`docs/ERC1271.md`](ERC1271.md)).
- x402 payments — `AgentPolicy` v6 gives the agent a narrow ERC-1271: it
  vouches only for USDC payment authorizations the agent registered first,
  inside the mandate's token budget. An agent with its key in a TROPIC01
  paid an x402 API through the public x402.org facilitator
  (settlement tx [`0xd3535c28f33cc63de48733332e8c37c9ca9b2d559097b56b5d4b81e06379a31d`](https://sepolia.basescan.org/tx/0xd3535c28f33cc63de48733332e8c37c9ca9b2d559097b56b5d4b81e06379a31d))
  ([`docs/ERC1271.md`](ERC1271.md#x402--registered-authorizations-implemented-since-agentpolicy-v6)).
- Trading — the agent places orders at a venue within terms the owner set:
  a pair, a lowest price, a cap per order and a budget per period. On
  Sepolia an agent key sold 0.001 WETH for 47.258592 USDC through CoW Swap,
  under a mandate approved in the Android owner app
  (settlement tx [`0xc7cc5d07e3156edde4cb85ac264544f508f931e4f1fdaf1eb0811622a3f98fa0`](https://sepolia.etherscan.io/tx/0xc7cc5d07e3156edde4cb85ac264544f508f931e4f1fdaf1eb0811622a3f98fa0));
  the whole run, step by step:
  [`docs/TRADING_WALKTHROUGH.md`](TRADING_WALKTHROUGH.md).
- Protocols — an agent supplies to Aave V3 and withdraws from it under a
  mandate with a token limit and the pool's two compact calls, shown against
  the pool's own code on a fork of Base Sepolia; a swap at Uniswap's
  router within the owner's pairs and lowest prices, as a call a venue's
  decoder judged, shown against the router's own code on the same fork,
  deployed on both test networks and made once on Sepolia; a pool's
  functions that name a beneficiary, each
  argument held to a rule the owner wrote, shown against Aave's pools on
  Ethereum, BNB Chain, Arbitrum, Base, Sepolia and Base Sepolia, each on a
  fork (the pools of Ethereum, BNB Chain and Sepolia have no other
  functions to supply by), and run on Sepolia itself with a transfer by
  Circle's CCTP, a 1inch order and a CoW order under the new policy, all
  under one mandate approved on a phone; a bid for an NFT at Seaport within the owner's collections and
  highest prices, in the contracts and their tests, shown against
  Seaport's own code on the same fork, with the mandate made and revoked
  by the CLI and shown by the phone, and no bid built by either (#322); recipes for Compound, Lido, Morpho,
  ether.fi, Rocket Pool, EigenLayer, Curve, Sky, ERC-4626 vaults and the
  Base bridge, each shown against the protocol's own code on a fork and
  not sent to a chain; which calls of these and others can go on a
  mandate, and which never:
  [`docs/DAPPS.md`](DAPPS.md).
- A chain whose gas token is USDC, and Circle's products — the same
  contracts on Arc testnet; an account created there by the agent's own
  operation through a public bundler, paying its gas in USDC; payments in
  USDC, EURC and cirBTC to listed payees under a mandate approved on a
  phone; CCTP transfers out of Arc and into it, burned and minted; an x402
  payment verified and settled by Circle's hosted facilitator; on
  Base Sepolia and on Arbitrum Sepolia, an agent's operation whose gas was
  paid in USDC through Circle's paymaster, the second delivered by the
  CLI's own `handleOps`; and, on Base Sepolia from 2026-12-19 to
  2026-12-26, 85 operations of one agent, one every two hours for seven
  days, each paid in USDC through that paymaster and none in ETH. Each
  with its transaction: [`docs/CIRCLE.md`](CIRCLE.md).
- Existing agent frameworks on top — Coinbase AgentKit, Jinn, Olas and
  ElizaOS, each run on Base Sepolia, and agent skills for Claude Code
  ([agent-keys-skills](https://github.com/postcryptum-research/agent-keys-skills)), run on a local fork of it; the
  ElizaOS agent also pays for APIs with x402
  (tx [`0x344e94449df0a5fbb363136b8de4f02f4b78850992e7fc16352aaa10d46f1757`](https://sepolia.basescan.org/tx/0x344e94449df0a5fbb363136b8de4f02f4b78850992e7fc16352aaa10d46f1757);
  see [Examples](../examples/README.md)).
- Post-quantum, as an experiment — on Base Sepolia an account was moved
  from P-256 to pairs of P-256 and a second scheme: the owner's and the
  recovery's second keys ML-DSA-65 keys in a Secure Enclave, the agent's a
  hash-based key sealed to it; the agent then acted with both signatures
  under its mandate
  (tx [`0x25e5f79ab715c5adacffbb1b405f1694e24b76dfcb72c35b0fcd8e6294fbccfe`](https://sepolia.basescan.org/tx/0x25e5f79ab715c5adacffbb1b405f1694e24b76dfcb72c35b0fcd8e6294fbccfe));
  the same on Arc testnet, the agent's pair paying USDC
  (tx [`0xd34e69f39a1f810fe2aaf55539ff4881dc53f7e3fd7c765e6e4aac01bcf09cab`](https://explorer.testnet.arc.io/tx/0xd34e69f39a1f810fe2aaf55539ff4881dc53f7e3fd7c765e6e4aac01bcf09cab));
  and the agent's and the owner's operations under a pair delivered by a
  public bundler.
  In no regular build (what such a build keeps of it is the refusal of a
  config that names a second key), on no mainnet, not audited:
  [`docs/POST_QUANTUM.md`](POST_QUANTUM.md),
  [`experimental/hybrid/deployments/`](../experimental/hybrid/deployments/README.md#the-live-run-on-base-sepolia-2026-12-07).
- An MCP server: `agent-signer mcp` serves the agent's own five tools (the
  account, the mandate, a call, an x402 payment and its reclaim) to an MCP
  client over standard input and output, and none of the owner's. Run on a
  local chain by its test; listed in the MCP Registry as
  `io.github.postcryptum-research/agent-keys` since 2026-12-11 (UTC), with
  `0.1.0-pre.5`, the crate and the bundle, as its latest version since
  2026-12-25:
  [`docs/MCP_SERVER.md`](MCP_SERVER.md).
- Since the release `v0.1.0-pre.5`, on `master` and in no published version
  yet. The contracts are on the five test networks since 2026-12-31, every one of
  them at a new address, from commit `4f608cd8eeb52f84671d4c1648e93f3a981e44a5`: the
  policy with a venue's refund, compiled through solc's IR, and for the first
  time the job escrow's decoder (Arc testnet), the payment channels' decoder
  and `VoucherValidator` (all but BNB Smart Chain testnet). That day's
  `AgentPolicy` is at `0x21DD7663E60edbf40d8EE6C7c0f77F821F8174f3` on each. What the
  instances before them lack is listed in
  [`docs/DEPLOYMENTS.md`](DEPLOYMENTS.md); the owner app 0.4.28 (core 0.4.4)
  was the first to know them. The same day the owner of the test accounts moved the
  mandates of nine of them to the new `P256Signer` and `AgentPolicy` in
  fifteen operations, seven signed on the phone
  ([`docs/REDEPLOY.md`](REDEPLOY.md#moving-permissions-to-the-instances-of-2026-12-31)),
  and the five recovery keys they hold to the new recovery validators in
  ten more, eight signed on the phone
  ([`docs/REDEPLOY.md`](REDEPLOY.md#moving-the-recovery-keys-to-the-validators-of-2026-12-31));
  their roots stay on the `P256Validator` of 2026-12-24.
  On 2027-01-01 the contracts that a second reading of the tree changed
  (#816, #817, #819, #820) were deployed again on the five networks, from
  commit `3b9ce1a843149b4bc276110018a649c45d702728`: the policy with its install and records parts, the
  recovery validator that takes over at once, the decoders of signed
  orders, of swaps and of Gateway, and the validator of vouchers, whose code
  names the policy. The current `AgentPolicy` is at
  `0xa644A43C5D1AdF2fa719A3eF4892751fFA8918f8` on each; every other contract
  is the instance of 2026-12-31, whose code did not change. The owner app
  0.4.30 (core 0.4.6) knows the new ones
  ([`docs/DEPLOYMENTS.md`](DEPLOYMENTS.md)).
  The source without the channels was tried first on Arc
  testnet on 2026-12-28, with an account of the trial's own
  ([the record](DEPLOYMENTS.md#a-trial-of-the-source-after-v010-pre5-2026-12-28)).
  Each is tested on a local chain; what was also run against a test network
  is on its page.
  - x402: a seller's payment identifier answered, its signed offer and
    receipt checked and kept with the payment, the account's payments listed
    from the chain (`x402 payments`), a price asked without paying
    (`x402 quote`), several sellers added in one rotation
    ([`docs/ERC1271.md`](ERC1271.md)).
  - Six starter mandates, complete configs with the owner's values left
    open ([`examples/mandates/`](../examples/mandates/README.md)).
  - CoW Swap: the document behind an order's `appData` built, registered and
    shown to the owner
    ([`docs/TRADING_WALKTHROUGH.md`](TRADING_WALKTHROUGH.md#what-an-orders-appdata-commits-to)).
  - A mandate read from the chain by anyone, with no config and no key
    (`permission read`, [`docs/AGENT_CONFIG.md`](AGENT_CONFIG.md)), also by
    an agent's id in an ERC-8004 registry. The commands that register the
    account there with its mandate named, and that leave feedback on an
    agent that was paid, have run on a local chain only
    ([`docs/ERC8004.md`](ERC8004.md)).
  - Work paid through an escrow (ERC-8183, a draft standard): a venue
    decoder, the CLI's `job` commands, with which an agent opens and pays
    for jobs with the providers and evaluators the owner lists, the refund of
    a job nobody judged returned to the budget by the policy, and the
    phone's review of such a mandate. It is for test networks only
    ([`docs/JOB_ESCROW.md`](JOB_ESCROW.md)).
  - Requests paid through a payment channel (x402's `batch-settlement`
    scheme): a venue decoder and a validator that answers for the agent's
    vouchers up to what the budget was charged for, the CLI's `channel`
    commands, and the phone's review of such a mandate. Tested on a local
    chain; its contracts are on four test networks, and on 2026-12-31 one
    channel was opened, paid from, claimed through the x402 project's public
    test service and emptied on Base Sepolia
    ([`docs/X402_CHANNELS.md`](X402_CHANNELS.md#a-channel-on-base-sepolia-2026-12-31)).
  - The mandate's accounting proved in a model in Lean 4 for a history of
    any length, its histories replayed on the contract
    ([`docs/ACCOUNTING_MODEL.md`](ACCOUNTING_MODEL.md)); and two lists of
    calls sent from the agent's place through the whole stack
    ([`docs/FUZZING.md`](FUZZING.md#the-agents-seat-lists-of-calls-through-the-whole-stack)).
- Releases: `v0.1.0-pre.5` (2026-12-25, UTC) is the
  latest, a pre-release for test networks, tagged on the commit the fourth
  full internal audit covered with the fixes of its seventeen findings,
  re-read by the auditing side:
  [`docs/releases/v0.1.0-pre.5.md`](releases/v0.1.0-pre.5.md),
  [`audits/audit8`](../audits/audit8/README.md). Before it,
  `v0.1.0-pre.4` (2026-12-18), after the third such audit,
  `v0.1.0-pre.3` (2026-12-11), after the second, and
  `v0.1.0-pre.2` (2026-12-08), after the first. What changed since the
  tag: [`CHANGELOG.md`](../CHANGELOG.md).

## Backends

| Backend | Platform | Status |
|---|---|---|
| `tpm` | Linux, TPM 2.0 (tss-esapi) | on-chain since phase 0; PCR-sealed keys |
| `windows-tpm` | Windows, TPM 2.0 via CNG | run on Windows 11; vector in the tests ([`docs/WINDOWS.md`](WINDOWS.md)) |
| `tropic01` | any, TROPIC01 USB DevKit | on-chain agent key ([`docs/TROPIC01.md`](TROPIC01.md)) |
| `yubikey-piv` | any, YubiKey 5 over PC/SC | owner key with PIN + touch per signature; attestation certificate written by the CLI, its chain to Yubico's root checked off-device by hand; root of the Base Sepolia account since 2026-11-02 ([`docs/YUBIKEY.md`](YUBIKEY.md)) |
| `secure-enclave` | macOS, Secure Enclave via CryptoKit | run on an Apple M1 Mac: hardware test, vector in the tests, owner + agent keys on-chain — sponsored, via a bundler, x402, recovery drill ([`docs/SECURE_ENCLAVE.md`](SECURE_ENCLAVE.md)) |
| `software` | any | dev/CI only |
