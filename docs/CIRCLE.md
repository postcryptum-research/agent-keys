# Circle's products under a mandate

What of Circle's stack an agent-keys account uses today, each with the
transaction that shows it, and what could be added, with what each would
take. One page, so that the claims have one place to
be checked.

`[V]` is verified with the source given, `[I]` is inferred. Dates are UTC.
Test networks only: nothing here is on a mainnet, and nothing is audited
([`FAQ.md`](FAQ.md#is-it-audited)).

## In use

| Product | What the account does with it | State |
|---|---|---|
| **USDC** | limits per operation and per period, payee lists, and x402 payments: an EIP-3009 authorization is registered and charged by the policy before the account vouches for it | [V] x402 payments on Base Sepolia ([`STATUS.md`](STATUS.md)); on Arc testnet, 2026-11-27: 0.5 USDC to a listed payee in [`0xde0a3e9931fb731155008e1bdbe5d4d351ed3178dccf3cfd7900398565e09d99`](https://explorer.testnet.arc.io/tx/0xde0a3e9931fb731155008e1bdbe5d4d351ed3178dccf3cfd7900398565e09d99), and refused in validation: another recipient, more than the cap, an approval |
| **USDC as gas** (Arc) | on Arc the gas token is USDC. An account pays its own gas in it, and a mandate bounds it by its native budget | [V] the first account on Arc testnet was created by the agent's own operation, its gas paid in USDC: [`0x9bf9be3f5d81203d1cf2310f40518cd55c0d649d995911a7e3851cf6574684fc`](https://explorer.testnet.arc.io/tx/0x9bf9be3f5d81203d1cf2310f40518cd55c0d649d995911a7e3851cf6574684fc) (2026-11-27) |
| **CCTP** (V2) | `depositForBurn` by rules: the recipient is the account's own address on the other chain, the destination, the token, the fee and the finality are set, the amount is charged ([`DAPPS.md`](DAPPS.md)) | [V] Sepolia to Base Sepolia under a mandate on 2026-11-27: burn [`0xfd8b7209986aed74d7cee6a0534c3af83e6f4033a05c77fb583043ce42c35be9`](https://sepolia.etherscan.io/tx/0xfd8b7209986aed74d7cee6a0534c3af83e6f4033a05c77fb583043ce42c35be9), mint [`0xa145a77742a009b57bb24e51530d22b2c1aae0a9e65fbf40e40a5dfd46d084a5`](https://sepolia.basescan.org/tx/0xa145a77742a009b57bb24e51530d22b2c1aae0a9e65fbf40e40a5dfd46d084a5). Out of Arc testnet to Base Sepolia the same day: burn [`0xdbf8dd582909f0d8f3617125b29fb36e9142d567c94ca0b713ae61a010f80d95`](https://explorer.testnet.arc.io/tx/0xdbf8dd582909f0d8f3617125b29fb36e9142d567c94ca0b713ae61a010f80d95), attested by Circle, mint on Base Sepolia [`0x5b7e5d0e4d158877f12638f6b22443f51a9c6da4c37d1f44ee4069040b42113e`](https://sepolia.basescan.org/tx/0x5b7e5d0e4d158877f12638f6b22443f51a9c6da4c37d1f44ee4069040b42113e) (delivered by our gas wallet, as anyone may): 1 USDC at the account's own address there. Into Arc testnet from Base Sepolia on 2026-12-18, three times, 1 USDC each: every burn the agent's operation under a mandate, every mint delivered on Arc by the agent itself, the account paying the gas in USDC; the first, burn [`0xa46866edc1950ec1adaa0330751101a50a392b0008fa9960efde5791d1563000`](https://sepolia.basescan.org/tx/0xa46866edc1950ec1adaa0330751101a50a392b0008fa9960efde5791d1563000), mint [`0xb036259453ee71d63614a94a1f2292978e4f57176199cdc9daa98d1c37dc9cd8`](https://explorer.testnet.arc.io/tx/0xb036259453ee71d63614a94a1f2292978e4f57176199cdc9daa98d1c37dc9cd8), and the others [below](#cctp-into-arc-testnet-2026-12-18). The rules decoder for the messenger is deployed on Sepolia, Base Sepolia and Arc testnet ([`DEPLOYMENTS.md`](DEPLOYMENTS.md)) |
| **App Kit** (its bridge) | Circle's SDK drives the account through an adapter, [`examples/app-kit/`](../examples/app-kit/): the kit's burn becomes the agent's `order call` under the bridge mandate above, its mint the agent's `op send` under a mandate on the other chain, and its approval is dropped, since the owner gave the messenger its allowance. Chains are passed as `direct(chain)`, so the kit burns at CCTP's messenger and not through its own bridge contract, and transfers are `SLOW`, the recipe's finality | [V] Base Sepolia into Arc testnet through the kit, 2026-12-19, the account `0xae7b1a3f214d27C55129896CD92B742C311C8BC8` on both chains, every operation the agent's: 1 USDC burned under the bridge mandate `0x61726348` in [`0xc05b08db34b606648928aa2306b5fd21a2a15de992efb2db36ad56a16fc51076`](https://sepolia.basescan.org/tx/0xc05b08db34b606648928aa2306b5fd21a2a15de992efb2db36ad56a16fc51076) (block 73727372, 08:02:23 UTC, delivered by the gas wallet, the kit's approval dropped) and the full 1 USDC minted to the account under the payments mandate `0x61726345` in [`0x85dc65cdad80f53dbda75bd1f135bc733b16325b30859aae2cbc1d968fcd9870`](https://explorer.testnet.arc.io/tx/0x85dc65cdad80f53dbda75bd1f135bc733b16325b30859aae2cbc1d968fcd9870) (block 78121235, 08:21:56 UTC, through the bundler, 0.008273 USDC of gas), after Circle's attestation; before it, the same bridge to another recipient was declined by the signer at the mint recipient's word, nothing signed and the mandate's count unmoved. Tested before that against the pinned kit (`@circle-fin/app-kit` 1.24.2, `@circle-fin/adapter-viem-v2` 1.20.7) with a stand-in CLI and RPC: a fast transfer, the kit's own bridge contract and other approvals are refused before the CLI is asked |
| **Paymaster** (gas in USDC where gas is not USDC) | with `GAS_TOKEN_PAYMASTER` set, the agent's operations go with Circle's paymaster, which takes USDC from the account through an allowance the owner gave ([`FAQ.md`](FAQ.md)). No permit is sent: the agent's key cannot sign one, so the owner's allowance is all the paymaster can take, and the mandate's native budget is not touched | [V] Base Sepolia, 2026-11-27: the owner's approval of 5 USDC to the paymaster `0x31BE08D380A21fc740883c0BC434FcFc88740b58` in [`0x9a9a97137d7322590db081e1437880f9019757a7cabf4de27b6973a537fd7f60`](https://sepolia.basescan.org/tx/0x9a9a97137d7322590db081e1437880f9019757a7cabf4de27b6973a537fd7f60); then an agent's operation delivered by a bundler paid 0.006296 USDC for gas and no ETH: [`0x3d7ba1d1bbe8d28f836bd7836ce84ebab457075f6a2704e19faf3193576cae70`](https://sepolia.basescan.org/tx/0x3d7ba1d1bbe8d28f836bd7836ce84ebab457075f6a2704e19faf3193576cae70). [V] Arbitrum Sepolia, 2026-12-20, the first time an agent-keys account paid its gas in USDC through Circle's paymaster on that chain, and the first time an operation through Circle's paymaster was delivered on a chain by the CLI's own `handleOps` and not by a bundler: the owner's approval of 1 USDC to the same paymaster address in [`0x131cfb54cce3624bcb7b4b5c96609e70fbde2b4d80ff45daf84a6c77241edf08`](https://sepolia.arbiscan.io/tx/0x131cfb54cce3624bcb7b4b5c96609e70fbde2b4d80ff45daf84a6c77241edf08); then the agent's swap of 1 USDC at Uniswap, under a mandate approved on the phone, paid 0.033012 USDC for gas and no ETH: [`0x97a25cec9c345c38dd7f7e37105c0fdb1f1aa7dde74ddd5c36d3148f22c81809`](https://sepolia.arbiscan.io/tx/0x97a25cec9c345c38dd7f7e37105c0fdb1f1aa7dde74ddd5c36d3148f22c81809) ([below](#gas-in-usdc-through-circles-paymaster-on-arbitrum-sepolia-2026-12-20)). [V] Base Sepolia, 2026-12-19 to 2026-12-26: 85 operations of one agent, one every two hours for seven days, each paid in USDC through the same paymaster address and none in ETH, 0.427674 USDC in all ([below](#gas-only-in-usdc-for-seven-days-on-base-sepolia-2026-12-19-to-2026-12-26)). For EntryPoint v0.7, which these accounts use, Circle lists its paymaster on Base and Arbitrum and their test networks. On the instances deployed before #514 the owner's allowance is outside the mandate's limits, and an agent that sets its own fee and bundles its own operations can take it as the bundler's refund in a few operations ([`FAQ.md`](FAQ.md#do-i-need-a-bundler-or-a-gas-wallet)); since the instance of 2026-12-22 the mandate names the paymaster with a price per ether in USDC, and each operation's most cost is charged to the USDC limits, and the CLI gives and takes back the allowance with the mandate, one budget of USDC ([`AGENT_CONFIG.md`](AGENT_CONFIG.md#the-gas-a-ceiling-on-its-price), [#561](https://github.com/postcryptum-research/agent-keys/issues/561)). The CLI's side is also held by a local-chain test against a stand-in paymaster ([#291](https://github.com/postcryptum-research/agent-keys/issues/291)) |
| **EURC**, **cirBTC** (Arc testnet) | a mandate's limits hold any ERC-20: a limit per operation and per period and a payee list for each. The phone names both there: EURC `0x89B50855Aa3bE2F677cD6303Cec089B5F319D72a` (6 decimals) and cirBTC `0xf0C4a4CE82A5746AbAAd9425360Ab04fbBA432BF` (8 decimals), each with the signing domain its name and version give | [V] Arc testnet, 2026-11-27: 0.5 EURC to the listed payee in [`0x25393df680297f3fe5969d2523a0d5eaedf4b4d3f5c25cf5b47de17ecd1487d1`](https://explorer.testnet.arc.io/tx/0x25393df680297f3fe5969d2523a0d5eaedf4b4d3f5c25cf5b47de17ecd1487d1), 0.00005 cirBTC in [`0xe2ffbf8c8640f2a69b35d4b822d50df2d9999db4edf1bc6cfd7f3e03db42c618`](https://explorer.testnet.arc.io/tx/0xe2ffbf8c8640f2a69b35d4b822d50df2d9999db4edf1bc6cfd7f3e03db42c618); EURC to an address that is not its payee was refused. Both again on 2026-12-15 ([below](#runs-on-arc-testnet-2026-12-15)) |
| **x402 Facilitator Service** | Circle's hosted x402 facilitator is the seller's side of a payment: it verifies the buyer's EIP-3009 authorization and settles it through its own relayer. The account is the buyer: it registers the authorization under the mandate and vouches for it by ERC-1271 | [V] Arc testnet, 2026-11-27, with a seller of our own in the facilitator's keyless trial: the authorization of 0.01 USDC registered in [`0x1a634ce402cbeda626bd540781559cc493f85c20669ccddc90f98bd71e5247ef`](https://explorer.testnet.arc.io/tx/0x1a634ce402cbeda626bd540781559cc493f85c20669ccddc90f98bd71e5247ef); `/verify` answered valid with the account as payer; `/settle` settled it in [`0xbd8a9bdd9ae9e2fa44a1b8b82113d6e9afb8a8936b1b2de25fa5e210b5b5a987`](https://explorer.testnet.arc.io/tx/0xbd8a9bdd9ae9e2fa44a1b8b82113d6e9afb8a8936b1b2de25fa5e210b5b5a987), sent by Circle's relayer. Again on 2026-12-15 ([below](#runs-on-arc-testnet-2026-12-15)) |
| **USYC** (Arc testnet) | buying the fund at its Teller with the account's USDC and selling it back to the account, by rules: the receiver of a deposit, and the receiver and the account of a redemption, are the account ([`DAPPS.md`](DAPPS.md)) | [V] on a fork of Arc testnet, 2026-12-18; the decoder for the Teller deployed on Arc testnet on 2026-12-19, [`0xe59bb93e9ebf26e9b7ff0d78fd8df16b39fd35e9830286218411d05d65863310`](https://explorer.testnet.arc.io/tx/0xe59bb93e9ebf26e9b7ff0d78fd8df16b39fd35e9830286218411d05d65863310); run on Arc testnet on 2026-12-19: the owner's mandate approved on the phone, a deposit of 1 USDC and its redemption by the agent, and the two refusals ([below](#usyc-at-its-teller-on-arc-testnet)) |
| **Gateway** | a balance of USDC in Circle's Gateway wallet, spendable on other chains: the agent registers each transfer, a burn intent, with the policy, `GatewayIntentDecoder` judges it against the owner's routes, the policy charges its value and its fee cap, and the account vouches for exactly that intent until it ends; the agent deposits through the same decoder, uncharged, within the owner's allowance to the wallet, and mints on the destination as its own operation ([below](#gateway-both-ways-between-base-sepolia-and-arc-testnet-2026-12-19)) | [V] both ways between Base Sepolia and Arc testnet, 2026-12-19, five transfers of 1 USDC, the account `0xae7b1a3f214d27C55129896CD92B742C311C8BC8` on both chains, every operation after the owner's mandates the agent's, each attested by Circle on the account's 70-byte signature. Three from Base Sepolia into Arc testnet: the first after 5 USDC deposited in [`0x4e2a541647d6e915375944585afb7d926831f1f9d60ca6abb1bce242c128d8c9`](https://sepolia.basescan.org/tx/0x4e2a541647d6e915375944585afb7d926831f1f9d60ca6abb1bce242c128d8c9), registered in [`0x79b7a40b242346d83bd498a1b1112f4073277d89b390fa77296ed02529ac1670`](https://sepolia.basescan.org/tx/0x79b7a40b242346d83bd498a1b1112f4073277d89b390fa77296ed02529ac1670) for a fee of 0.01 USDC, minted to the account on Arc testnet in [`0x12ec987033e27c1c00f342bc9562e82521c9f301944581d789199a8e2ac6c69b`](https://explorer.testnet.arc.io/tx/0x12ec987033e27c1c00f342bc9562e82521c9f301944581d789199a8e2ac6c69b) and burned by Circle on Base Sepolia in [`0x37c93ccb9638212cafbbc6d3eff87f812b95faac26804fd938e0c35eefd6e6be`](https://sepolia.basescan.org/tx/0x37c93ccb9638212cafbbc6d3eff87f812b95faac26804fd938e0c35eefd6e6be). Two from Arc testnet into Base Sepolia under a mandate approved on the phone: the first deposited in [`0xa34394d1f6dd926dd96c2af5f0803d52c6fb6460781165a6acaefc7698724c9a`](https://explorer.testnet.arc.io/tx/0xa34394d1f6dd926dd96c2af5f0803d52c6fb6460781165a6acaefc7698724c9a) and counted by Circle within seconds, registered in [`0x64334bf079b01fc6e20448120fb90c5e1e864779a4bd67368561a1181cf1ec99`](https://explorer.testnet.arc.io/tx/0x64334bf079b01fc6e20448120fb90c5e1e864779a4bd67368561a1181cf1ec99) for a fee of 0.0035 USDC and minted by the agent on Base Sepolia in [`0x4d201a1815ebf09ac5deccd11dfef55c300c9f1d3a43bcc0d58458c27b1e958b`](https://sepolia.basescan.org/tx/0x4d201a1815ebf09ac5deccd11dfef55c300c9f1d3a43bcc0d58458c27b1e958b), burned by Circle on Arc testnet in [`0xe6490c8cac566122f265f4d6b853ea13e101a4952c3bd165be28302387a80588`](https://explorer.testnet.arc.io/tx/0xe6490c8cac566122f265f4d6b853ea13e101a4952c3bd165be28302387a80588). The others [below](#gateway-both-ways-between-base-sepolia-and-arc-testnet-2026-12-19). The decoder is deployed on both chains ([`DEPLOYMENTS.md`](DEPLOYMENTS.md)) |
| **Arc's SLH-DSA precompile** (Arc testnet), `0x1800000000000000000000000000000000000004` | in the post-quantum experiment, a second key beside each P-256 key: the owner's, the recovery's and the agent's operations carry both signatures, and the account checks the SLH-DSA one through the precompile (`SlhDsaArcCheck`, about 230,000 gas a signature). Outside the regular builds of the tools | [V] an account moved to such pairs and its agent paying 0.25 USDC with both signatures, live on 2026-12-16 ([below](#slh-dsa-through-arcs-own-precompile-2026-12-16)) |

**On Arc, USDC is one balance behind two doors.** [V, read from Arc testnet
on 2026-11-27] As the native token it has 18 decimals: value sent and gas
are counted in it. As the token
`0x3600000000000000000000000000000000000000` it has 6: transfers,
approvals and signed authorizations move the same balance. A mandate has a
limit for each door and an owner sets both. The owner's phone names native
amounts in USDC there and says on a mandate's review that the limits spend
one balance. Since the policy deployed on 2026-11-28 (#251), a mandate can
make it one budget: it names that token as the native token's face
(`policy.nativeFace`), and what the token's limit charges counts against
the native limits too, so the native budget bounds the value sent, the gas
and the token's transfers, payments and orders together
([`ARCHITECTURE.md`](ARCHITECTURE.md#one-budget-where-the-native-token-is-an-erc-20-too)). Run on
Arc testnet on 2026-11-28 (below), on the policy instance of that day,
`0xB9028D3f62B18c2673e7139D7beCa63Dbd5c9cdF`. Every run on this page before
2026-12-05 was made on that instance or an earlier one; the runs on the
instance of 2026-12-04,
`0xA093527dD217A4BA397D611F3c3F161358fEEC9c`, are in their own sections:
[2026-12-05](#the-policy-of-2026-12-04-on-arc-testnet-2026-12-05) and
[2026-12-15](#runs-on-arc-testnet-2026-12-15). The instance of
2026-12-17, `0x0cE01e5dC94cCa22db64D9c846ccfb9a5F4B35Aa`, had the payments
mandate for a day, and a payment under it:
[2026-12-17](#the-policy-of-2026-12-17-on-arc-testnet). The instance
of 2026-12-18, `0x1fCc37F0227046d939cccb04D7Fb89C1774603B4`
([`DEPLOYMENTS.md`](DEPLOYMENTS.md)), had it for four days, as permission
`0x61726345`, and the agent's three deliveries of CCTP's messages under
it: [2026-12-18](#cctp-into-arc-testnet-2026-12-18). The instance of
2026-12-22, `0x7F6a41092352164d66F0be0D0a5Da7e8df56CD17`, had it from that
day, as permission `0x61726349`, and so had the mandates for Gateway and
USYC there and the one for CCTP on Base Sepolia. A run of each that day:
[`REDEPLOY.md`](REDEPLOY.md#moving-permissions-to-the-policy-of-2026-12-22).
The instance of 2026-12-24,
`0x6C7D35414A2A3Fa1e7C3aa2AeB8f060bed52FF37`, had them from 2026-12-25 on
Arc testnet, the payments mandate as permission `0x6172634f`, and from
2026-12-24 on Base Sepolia, until 2026-12-31. A run of each, CCTP's on 2026-12-25 under
`0x61726350`, after the owner raised the total its mandate had arrived
with used up:
[`REDEPLOY.md`](REDEPLOY.md#moving-accounts-to-the-instances-of-2026-12-24).
It is the first instance that returns a reclaimed x402 payment's native
charge on Arc (AK8-11, [`DEPLOYMENTS.md`](DEPLOYMENTS.md)). The instance
of 2026-12-31, `0x21DD7663E60edbf40d8EE6C7c0f77F821F8174f3`, has them since
that day, the payments mandate as permission `0x61726351`, each with what
it had spent carried over:
[`REDEPLOY.md`](REDEPLOY.md#moving-permissions-to-the-instances-of-2026-12-31).

**A payee list for USDC on Arc covers transfers, not gas.** The list holds
the token's door: the recipient of a transfer, the spender of an approval,
the payee of an authorization. Gas goes by the native door, in the same
USDC, to whoever bundles the operation, up to the native budget. One budget
bounds the sum of the two doors; it does not change who can be paid. The
phone's review says so where a mandate has a payee list for that token: its
note on the one balance adds that the list holds transfers, approvals and
x402 payments only, and not the gas paid to whoever bundles (#283; in the
phone builds made from this change on).

**A transfer by CCTP goes to the same address on the other chain.** An
account has the same address on every chain where the contracts are at the
same addresses and it is created from the same keys and first mandate, or
from the same owner key alone with `ownerKeyOnly`
([`AGENT_CONFIG.md`](AGENT_CONFIG.md)) [V: the first Arc account has the address
`0xae7b1a3f214d27C55129896CD92B742C311C8BC8` on Arc testnet and on Base
Sepolia, where it was created on 2026-11-27]. Whether an account may be
given a bridge recipe depends on what stands at that address on the
destination chain: whether the account exists there, and whose root it
has.

- **No account there yet.** Then the address is the account as it was
  created, not as it is now. An account created on the other chain from
  the same creation data starts there with the **first** root key and the
  **first** mandate for the **first** agent key, whatever was changed
  since on the chain the funds come from. After a root handover, a key
  rotation or a revoke on the source chain, the bridged funds sit under
  the root key of creation time, and the first mandate is live there with
  fresh budgets: the first agent key alone can deploy the account there
  and act in it. The loss is bounded by what the source chain's token
  limit lets the agent bridge in a period [I, for the creation-time root
  and first mandate: read from what the creation data holds; no test
  creates a counterpart after a change]. So towards a chain where the
  account does not exist, a bridge recipe is for an account as it was
  created; for an account whose root or mandate has changed since its
  creation it is not offered
  ([#283](https://github.com/postcryptum-research/agent-keys/issues/283);
  [`DAPPS.md`](DAPPS.md#with-a-rule-for-each-argument-deployed-for-two-contracts-and-run-on-sepolia)).
- **The account exists there.** An address that holds code is not created
  again, so the creation data decides nothing any more: the funds arrive in
  the account as it is on that chain, under the root key it has there, and
  the agent can do with them what the mandates installed there allow. What
  was changed since on the chain the funds come from, a mandate rotated or
  the root handed over, does not move where they land. The condition is
  the destination's root: it must be a key of the owner. The owner checks
  it before giving the recipe, by the account's code and its root
  validator's key on the destination chain [I that an address with code
  cannot be created anew: the factory deploys by CREATE2, which fails at
  an address that holds code; V for the transfers of 2026-12-18,
  [below](#cctp-into-arc-testnet-2026-12-18)].

The transfers between Arc testnet and Base Sepolia on this page each went
to an account that existed. Out of Arc testnet, the burns of 2026-11-27
(19:22:12 UTC) and of 2026-11-28 went to the counterpart on Base Sepolia,
created at 18:17:01 UTC on 2026-11-27 under the owner key of its creation,
which is its root still [V
[`0x9a9a97137d7322590db081e1437880f9019757a7cabf4de27b6973a537fd7f60`](https://sepolia.basescan.org/tx/0x9a9a97137d7322590db081e1437880f9019757a7cabf4de27b6973a537fd7f60),
whose data holds that key, and the first burn, each with its block's time;
the root validator's key for the account on Base Sepolia, read on
2026-12-18]. Into Arc testnet on 2026-12-18, the sender was that
counterpart, whose mandate has been rotated since its creation, and the
recipient the account below, which has existed since 2026-11-27 with its
root on the owner's phone. The transfer of the trading account from
Sepolia to Base Sepolia, in the table above, is the other case: no account
stands at its address there, and the 5 USDC wait at it [V no code at the
address and 5000000 units of USDC, read on 2026-12-18]. What that means
for them is in
[`DAPPS.md`](DAPPS.md#on-a-chain-the-runs-on-sepolia-of-2026-11-27).

## The account these runs used on Arc testnet

[`0xae7b1a3f214d27C55129896CD92B742C311C8BC8`](https://explorer.testnet.arc.io/address/0xae7b1a3f214d27C55129896CD92B742C311C8BC8). Its owner key is on a phone
since [`0x4c413b8fd76ea601799182f3b6c808cc1aa8142352123806ffbdaa3b830f7a81`](https://explorer.testnet.arc.io/tx/0x4c413b8fd76ea601799182f3b6c808cc1aa8142352123806ffbdaa3b830f7a81);
the agent's key is in the secure hardware of the machine the agent runs
on. The owner approved two mandates on the phone (Android owner app 0.4.6,
core 0.3.7): payments, with a payee list for each token, in
[`0xf8b9dbc226b1f2713fb669f67b292e3a6c09291a4d6366edbf7ce9179320002a`](https://explorer.testnet.arc.io/tx/0xf8b9dbc226b1f2713fb669f67b292e3a6c09291a4d6366edbf7ce9179320002a), and the
bridge in [`0x5e18bdf13240d06d4a0749089b6134a69d64e2d79e8f7d077ac2f3f15ccc8b30`](https://explorer.testnet.arc.io/tx/0x5e18bdf13240d06d4a0749089b6134a69d64e2d79e8f7d077ac2f3f15ccc8b30).
After the runs below the payments mandate was installed again, unchanged,
with app 0.4.7 (core 0.3.8):
[`0x3bee588be33d2435214cba38dbfcf5b277e665c7552fd2a6d666364e79450ed9`](https://explorer.testnet.arc.io/tx/0x3bee588be33d2435214cba38dbfcf5b277e665c7552fd2a6d666364e79450ed9).
They are two because the phone does not let a venue charge a token whose
payees a mandate lists: what a venue takes does not go to a listed payee.
The agent's operations went through a public bundler, the account paying
its gas in USDC; no gas wallet of ours was in their path. Each receipt was
read afterwards: every one succeeded.

## The divided policy on Arc testnet, 2026-11-28

[V] The same account, after the policy divided into modules was deployed
that day ([`DEPLOYMENTS.md`](DEPLOYMENTS.md)). The owner approved each
step on the phone (the Android owner app 0.4.8, core 0.3.10); the agent's
operations went through a public bundler, the account paying its gas in
USDC; the guardian's two transactions were sent from the guardian's own
address. Each receipt was read afterwards.

| Step | Transaction |
|---|---|
| The payments mandate moves to the divided policy (permission `0x61726331` removed, `0x61726333` installed) with one budget: USDC `0x3600000000000000000000000000000000000000` as the native token's face, 1 USDC an operation and 7 USDC a day for value, payments and gas together. The phone's review showed "One budget" in bold | [`0x4b9c840065559d1158a50de27051ad03f0c68fcad8516b9a4b3598e1c0f72d21`](https://explorer.testnet.arc.io/tx/0x4b9c840065559d1158a50de27051ad03f0c68fcad8516b9a4b3598e1c0f72d21) |
| The agent pays 0.5 USDC to the listed payee under it. The mandate's native spending then reads 0.871 USDC: the payment with the operation's most gas | [`0xb3901eb365c55676d49e3f783562c9843f64d4140262823f37191427171f98a0`](https://explorer.testnet.arc.io/tx/0xb3901eb365c55676d49e3f783562c9843f64d4140262823f37191427171f98a0) |
| The bridge mandate moves too (`0x61726332` removed, `0x61726334` installed): CCTP's rules, with one budget | [`0xcaa56dc2331c33f11a267f6c21ff6beb3a3adbe5e8e8cc988717649c388ee04f`](https://explorer.testnet.arc.io/tx/0xcaa56dc2331c33f11a267f6c21ff6beb3a3adbe5e8e8cc988717649c388ee04f) |
| The owner names a guardian for the bridge mandate: `0x52370eE170c0E2767B32687166791973a0dE7966`, the project's gas wallet, for this run | [`0xcff4c6ff86accfdf87111fe0e8f651740f40ab7d9e1d15ab6f9aabce7ba8d15b`](https://explorer.testnet.arc.io/tx/0xcff4c6ff86accfdf87111fe0e8f651740f40ab7d9e1d15ab6f9aabce7ba8d15b) |
| The guardian pauses CCTP's rules decoder `0xC5135aC6A911B692173F2626dD57ff1D80d16F62` in that mandate | [`0x2bdad751b2e329a73453badf596e340835700f654d2edb3d81fcb4ba6296ad47`](https://explorer.testnet.arc.io/tx/0x2bdad751b2e329a73453badf596e340835700f654d2edb3d81fcb4ba6296ad47) |
| While paused, the agent's 0.1 USDC transfer by CCTP is refused in validation: the bundler's simulation answered `AA23` with Kernel's `PolicyFailed(0)`, the policy's refusal. Nothing was sent | none |
| While paused, the agent pays 0.1 USDC under the payments mandate | [`0x82bcc7ba9406f10c65b64a0ce29fceee255615772c4007f64cef3b9eea50e853`](https://explorer.testnet.arc.io/tx/0x82bcc7ba9406f10c65b64a0ce29fceee255615772c4007f64cef3b9eea50e853) |
| The guardian lifts its pause | [`0xc3547fdde6aeca66ad926767b7a66d0b3f39845cfe6c14680984aadf82c422ae`](https://explorer.testnet.arc.io/tx/0xc3547fdde6aeca66ad926767b7a66d0b3f39845cfe6c14680984aadf82c422ae) |
| The same transfer by CCTP goes through: 0.1 USDC burned for the account's own address on Base Sepolia, attested by Circle | [`0x68118e79e11c4aca855c2b5374923d004341eef379a794b87ef7b7cdec76c818`](https://explorer.testnet.arc.io/tx/0x68118e79e11c4aca855c2b5374923d004341eef379a794b87ef7b7cdec76c818) |
| Its mint on Base Sepolia, delivered by our gas wallet as anyone may: 0.1 USDC at the account's own address there | [`0x3ea7e6d82d208bed22719a498bbf4cd49bd04e77f2e94af449f5da5fe240feea`](https://sepolia.basescan.org/tx/0x3ea7e6d82d208bed22719a498bbf4cd49bd04e77f2e94af449f5da5fe240feea) |
| On Base Sepolia, the account's counterpart moves its own mandate (`0x61726330` removed, `0x61726335` installed), signed by its owner key there | [`0xfec5ac5e095aa90daa49c7ef3fef06088690c0c1713e42371af5d45d4a80df69`](https://sepolia.basescan.org/tx/0xfec5ac5e095aa90daa49c7ef3fef06088690c0c1713e42371af5d45d4a80df69) |

Payments and the bridge are two mandates, as before: the phone does not let
a venue charge a token whose payees a mandate lists. The pause therefore
stopped one mandate's module while the other mandate went on; a mandate
with a venue and other calls of its own keeps those calls while its venue
is paused [V `test_guardian_pausesAModuleAndTheRestRuns` in
`contracts/test/AgentPermission.t.sol`].

## The policy of 2026-12-04 on Arc testnet, 2026-12-05

[V] The same account, moved to the policy instance deployed on 2026-12-04
([`DEPLOYMENTS.md`](DEPLOYMENTS.md); the steps of that day on the other
two networks are in
[`REDEPLOY.md`](REDEPLOY.md#moving-permissions-to-the-policy-of-2026-12-03-2026-12-05)).
The owner approved the two steps on the phone (the Android owner app
0.4.10, core 0.3.11); the agent's operation went through a public bundler,
the account paying its gas in USDC. Each receipt was read afterwards.

| Step | Transaction |
|---|---|
| The payments mandate moves (permission `0x61726333` removed, `0x61726337` installed), the terms as before. Its counts start from zero this once: the instance it leaves cannot be asked for them | [`0xb382ce076d04740288e09ae55333877c1c708c5b5e8993bb191515879e23548a`](https://explorer.testnet.arc.io/tx/0xb382ce076d04740288e09ae55333877c1c708c5b5e8993bb191515879e23548a) |
| The bridge mandate moves (`0x61726334` removed, `0x61726338` installed), its guardian named again in the same operation | [`0xda8bbf7f4331a84ab77a84b735a64c14456d9b415a5e76bd1458493a15ac2602`](https://explorer.testnet.arc.io/tx/0xda8bbf7f4331a84ab77a84b735a64c14456d9b415a5e76bd1458493a15ac2602) |
| The agent pays 0.1 USDC to the listed payee under `0x61726337` | [`0x32e48e933a7e01f55ed5a3149d42b962703438b2ef846045a97a32383db4a623`](https://explorer.testnet.arc.io/tx/0x32e48e933a7e01f55ed5a3149d42b962703438b2ef846045a97a32383db4a623) |
| The agent's 0.1 USDC to an address the payee list does not hold is refused in validation: the bundler's simulation answered `AA23` with Kernel's `PolicyFailed(0)`. Nothing was sent | none |
| A transfer by CCTP to another recipient than the account is refused by the venue's decoder, which the CLI asks before the operation is signed. Nothing was sent | none |
| The owner removes the bridge mandate (`0x61726338`) and takes back the allowance it gave CCTP's messenger | [`0x5dae3b4cb395c168e4bfd248f40372ef8f80e8d340e3adc34283fa648a2f212d`](https://explorer.testnet.arc.io/tx/0x5dae3b4cb395c168e4bfd248f40372ef8f80e8d340e3adc34283fa648a2f212d) |

No transfer by CCTP was made under the moved bridge mandate. The account's
root key had changed since its creation, and for such an account the
bridge recipe was not offered then (what decides it is above, and in
[`DAPPS.md`](DAPPS.md#with-a-rule-for-each-argument-deployed-for-two-contracts-and-run-on-sepolia)).
So the owner removed the mandate, in the last row above: since then the
account on Arc testnet has no bridge mandate, and CCTP's messenger has no
allowance from it [V read on 2026-12-05, and again on 2026-12-18]. Beside
the payments mandate it kept the first mandate of its creation,
`0x61726330`, the demo counter alone, which stayed on the policy of
2026-11-27 until 2026-12-18
([`REDEPLOY.md`](REDEPLOY.md#moving-permissions-to-the-policy-of-2026-12-18)).

## The hybrid experiment on Arc testnet, 2026-12-07

[V] The post-quantum experiment ([`POST_QUANTUM.md`](POST_QUANTUM.md)) on
Arc: its modules deployed, and an account created as the project creates
accounts today, moved to pairs of keys, its agent paying USDC with both
signatures, P-256 and a hash-based one. The owner's and the recovery's
second keys are ML-DSA-65 keys held by a Secure Enclave. Every transaction,
its gas and what was checked on chain:
[`experimental/hybrid/deployments/`](../experimental/hybrid/deployments/README.md#the-live-run-on-arc-testnet-2026-12-07).
It is an experiment, outside the regular builds of the tools, and the
owner's steps were signed on the Mac, not on the phone, whose review does
not know these modules.

| Step | Transaction |
|---|---|
| The owner's and the recovery key moved to pairs, in one owner operation | [`0x9a5fa04898beff6d1ad3ac650c28889b8f8cc5fb325b990b48f6d98f8053ae6e`](https://explorer.testnet.arc.io/tx/0x9a5fa04898beff6d1ad3ac650c28889b8f8cc5fb325b990b48f6d98f8053ae6e) |
| The payments mandate moved to the agent's pair, signed by the owner's pair | [`0x1062ae8522b1e657130ae2f97aeb8451f2bd7a152e28519b875a0fdd3f726099`](https://explorer.testnet.arc.io/tx/0x1062ae8522b1e657130ae2f97aeb8451f2bd7a152e28519b875a0fdd3f726099) |
| The agent pays 0.25 USDC to the listed payee with both signatures, the account paying its gas in USDC | [`0xd34e69f39a1f810fe2aaf55539ff4881dc53f7e3fd7c765e6e4aac01bcf09cab`](https://explorer.testnet.arc.io/tx/0xd34e69f39a1f810fe2aaf55539ff4881dc53f7e3fd7c765e6e4aac01bcf09cab) |

Since 2026-12-13 the agent's second key there is an ML-DSA-65 key held by
the Secure Enclave as well, in place of the hash-based one
([`experimental/hybrid/deployments/`](../experimental/hybrid/deployments/README.md#the-agents-signer-over-ml-dsa-65-2026-12-13)).

## Runs on Arc testnet, 2026-12-15

[V] Both accounts above, on the policy instance of 2026-12-04
(`0xA093527dD217A4BA397D611F3c3F161358fEEC9c`), with the tools built from
`master` at `5b7fda97c48d825465003a255b43118707169c81`: the regular build
for the payments account, the experiment's build for the hybrid one. The
payments account's operations went through a public bundler, the account
paying its gas in USDC; the hybrid account's operations were delivered by
our gas wallet. The owner approved the last step on the phone (the Android
owner app 0.4.11, core 0.3.12). The transactions are of 07:21 to 07:30
UTC; each receipt, each operation's `UserOperationEvent` and each token
transfer was read afterwards, the same day.

| Step | Transaction |
|---|---|
| The agent pays 0.01 USDC to the listed payee `0x52370eE170c0E2767B32687166791973a0dE7966` | [`0x060cb3814d77e589b3800a519a9fffe59a54ae6498c9ec6171a8a9ca58af846f`](https://explorer.testnet.arc.io/tx/0x060cb3814d77e589b3800a519a9fffe59a54ae6498c9ec6171a8a9ca58af846f) |
| 0.01 EURC to the same payee | [`0xc8eb98a8f374e3d67156bf1820a7c59f584a39be5ed73701a3d3c9df629c90b6`](https://explorer.testnet.arc.io/tx/0xc8eb98a8f374e3d67156bf1820a7c59f584a39be5ed73701a3d3c9df629c90b6) |
| 0.00001 cirBTC to the same payee | [`0x1f1bce50dda625097d0a8a1d253c5a5c1302f71491888372c7109ff266ff1a0d`](https://explorer.testnet.arc.io/tx/0x1f1bce50dda625097d0a8a1d253c5a5c1302f71491888372c7109ff266ff1a0d) |
| The agent's 0.01 USDC to an address the payee list does not hold is refused in validation: the bundler's simulation answered `AA23` with Kernel's `PolicyFailed(0)`. Nothing was sent: the next operation, below, took its nonce | none |
| x402: a seller (a local stand-in that settles through Circle's hosted facilitator) answers 402; the agent registers an authorization of 0.01 USDC under the mandate | [`0xfa89694893379a4d0e8ef9d44eb2fc67a98c51c64f6007f731fe0f67f654a562`](https://explorer.testnet.arc.io/tx/0xfa89694893379a4d0e8ef9d44eb2fc67a98c51c64f6007f731fe0f67f654a562) |
| Circle's facilitator verifies it (`/verify`: valid, the account as payer) and settles it from an address of its own, `0x06159FfEEEcb472c0b085824Dc7Fcc343cBc7BFE`: 0.01 USDC to the seller `0xCAf5AE06f3249c30ED3deFc41863198dF183e780` | [`0x1070d9bad2dd20f69fd931e7df87cde4afa327e31115062fbfd63693b01ee95e`](https://explorer.testnet.arc.io/tx/0x1070d9bad2dd20f69fd931e7df87cde4afa327e31115062fbfd63693b01ee95e) |
| The hybrid account `0xAB002fbec211F6D91a51Dc5C296908E9c97CB167`: the agent pays 0.01 USDC to the listed payee with both signatures, P-256 and ML-DSA-65, each made by the Secure Enclave | [`0x0285ccddf242ac7b83775397b1b17a818157911312f67e16a488024c3b76d5af`](https://explorer.testnet.arc.io/tx/0x0285ccddf242ac7b83775397b1b17a818157911312f67e16a488024c3b76d5af) |
| Its 0.01 USDC to an address the payee list does not hold is refused in validation (`AA23` with `PolicyFailed(0)`), and nothing was sent: the agent key's next nonce is still the refused operation's | none |
| The owner installs the payments mandate again in place (`0x61726337` rotated onto itself), its spent amounts carried over. The phone's review showed the three calls, the caps and payees for USDC, EURC and cirBTC, and the one-budget note | [`0xcb51dabcac51479c6d65c672f9d506641221ddc22b88f1d982d40a2c856dd92c`](https://explorer.testnet.arc.io/tx/0xcb51dabcac51479c6d65c672f9d506641221ddc22b88f1d982d40a2c856dd92c) |

## SLH-DSA through Arc's own precompile, 2026-12-16

[V] Arc verifies SLH-DSA, the NIST hash-based signature, in a precompile of
its own, and Circle advises pairing it with a classical signature. The
experiment does that: an account created as the project creates accounts
today, its owner, recovery and agent each moved to a pair of a P-256 key in
the Secure Enclave and an SLH-DSA key, the second checked by Arc's
precompile. The CLI built from `master` at
`75b57a0afa237fd15ed6b848efe99c26ef618395`; the agent's payment cost the
account 0.171412 USDC of gas. Every transaction, its gas and what was
checked on chain, and what the account refuses:
[`experimental/hybrid/deployments/`](../experimental/hybrid/deployments/README.md#the-slh-dsa-live-run-on-arc-testnet-2026-12-16).
It is an experiment, outside the regular builds of the tools.

| Step | Transaction |
|---|---|
| The owner's and the recovery key moved to P-256 and SLH-DSA pairs, in one owner operation | [`0xc6e53ff7cd6d2c6fcf0a675019d9461c3592a71ff58cd0c04f1a7fa333a80138`](https://explorer.testnet.arc.io/tx/0xc6e53ff7cd6d2c6fcf0a675019d9461c3592a71ff58cd0c04f1a7fa333a80138) |
| The payments mandate moved to the agent's pair, signed by the owner's pair | [`0x61563dc29cbe8e314b756e707adca90344a60deaae15dd2a2bd9441d6a1b9bee`](https://explorer.testnet.arc.io/tx/0x61563dc29cbe8e314b756e707adca90344a60deaae15dd2a2bd9441d6a1b9bee) |
| The agent pays 0.25 USDC to the listed payee with both signatures, the account paying its gas in USDC | [`0xe153f216a234f62137bf97322e4bc08cf80b9f6b1d6dcf1643ef74b43d3d37c5`](https://explorer.testnet.arc.io/tx/0xe153f216a234f62137bf97322e4bc08cf80b9f6b1d6dcf1643ef74b43d3d37c5) |

## The policy of 2026-12-17 on Arc testnet

[V] The payments account, moved on 2026-12-17 to the policy instance
deployed that day ([`DEPLOYMENTS.md`](DEPLOYMENTS.md); the steps of that
day on the other two networks, and each block and time, are in
[`REDEPLOY.md`](REDEPLOY.md#moving-permissions-to-the-policy-of-2026-12-17)).
The owner approved the step on the phone (the Android owner app 0.4.12,
core 0.3.13); the agent's operation went through a bundler, the account
paying its gas in USDC. Each receipt was read afterwards, the same day.

| Step | Transaction |
|---|---|
| The payments mandate moves (permission `0x61726337` removed, `0x61726342` installed), its counts carried from the old permission's installation 1 | [`0x61b37582f2ea9c359f5ef45fa8b9d5336cab64612300006781e70dd7c52b6704`](https://explorer.testnet.arc.io/tx/0x61b37582f2ea9c359f5ef45fa8b9d5336cab64612300006781e70dd7c52b6704) |
| The agent pays 0.01 USDC to the listed payee `0x52370eE170c0E2767B32687166791973a0dE7966` under `0x61726342` | [`0xced766c7caa9208a5ce1dbaf8749d64d9311285c6ebc484bd53043364f158c88`](https://explorer.testnet.arc.io/tx/0xced766c7caa9208a5ce1dbaf8749d64d9311285c6ebc484bd53043364f158c88) |
| The agent's transfer of 1 unit of USDC to `0x000000000000000000000000000000000000dEaD`, which the payee list does not hold, is refused in validation: the bundler's simulation answered `AA23` with Kernel's `PolicyFailed(0)`. Nothing was sent | none |

This mandate has no total over its life: the first one with a total is on
Base Sepolia (`REDEPLOY.md`, the same section). On 2026-12-18 it moved to
the instance deployed that day, as `0x61726345`
([below](#cctp-into-arc-testnet-2026-12-18)).

## Ten payments to a service listed in Circle's Agent Stack marketplace, 2026-12-17 and 2026-12-19

[V] The marketplace's list of x402 services is public
(`https://api.circle.com/v2/x402/discovery/resources`, read on 2026-12-17):
3857 listings. On Base Sepolia 132 of them offer a payment that is not
Circle's batched settlement, and all 132 are one service: Quicknode's RPC
through x402 (`x402.quicknode.com`, a listing for each network it serves),
at 1000 units, 0.001 USDC, a request. On Arc testnet 134 of the 135
listings take the batched settlement alone, which asks for a plain key's
signature and not a smart account's ([`ERC1271.md`](ERC1271.md)); the
one other names a scheme the CLI does not speak. Read again on 2026-12-19
at 14:24 UTC: 3857 entries, and on Base Sepolia 132 listings of the one
service, every option there paying the same address.

The account `0xD62Dd4afD4e77cDFA6f8eaD1D2655745cF5af628` on Base Sepolia
paid that service ten times, each time 1000 units to the seller
`0xF46394adDdA95A3d5bCC1124605E3d15D204623C` at a listing it had not paid
before: three times on 2026-12-17 under a mandate that let its USDC go to
any payee, seven times on 2026-12-19 under one that pays its USDC to that
seller alone. On 2026-12-19 one authorization more was registered and not
settled, since the seller's server failed: the CLI paid nothing for it and
returned its amount to the budget once it expired (below).

**2026-12-17: three payments.** [V] The account paid that service three
times under its permission `0x73653036`
(USDC: 100000 units an operation, a budget of 1000000, x402 payments on,
any payee), each time 1000 units to the seller for one `eth_blockNumber`.
The CLI was the build of `18f0a53094fb1c71bbe71b4e1f62c99ced7d3d06`, whose
x402 code is the same as at this record's `master`. The operations were
delivered by our gas wallet, the account paying its gas. The transactions
are of 21:50 UTC; each receipt and each token transfer was read
afterwards, the same day, and the token answers `authorizationState` true
for each of the three authorizations. After them the mandate's count for
USDC stood at 4000 of 1000000 (1000 before the run). On 2026-12-18 the
mandate moved to the policy instance of that day as `0x73653037`, with
that count
([`REDEPLOY.md`](REDEPLOY.md#moving-permissions-to-the-policy-of-2026-12-18)).

| Step | Transaction |
|---|---|
| The agent registers the first authorization under the mandate: 1000 units to the seller | [`0xc8041cb34804b66a876b3d54b6407a4288e0068e453d9f7578a7ab38966a73d6`](https://sepolia.basescan.org/tx/0xc8041cb34804b66a876b3d54b6407a4288e0068e453d9f7578a7ab38966a73d6) |
| The seller's settler `0x17b709Ed7d8786A6A8d32a33A57177D24DD81de2` sends it to the token, which asks the account (ERC-1271) and moves 1000 units from the account to the seller: 133077 gas under a limit of 162360. The service answers with Base Sepolia's block number | [`0x3f66c3905b87f1e205b5442c5210dc14597bef905a0f19205874df3418d1c192`](https://sepolia.basescan.org/tx/0x3f66c3905b87f1e205b5442c5210dc14597bef905a0f19205874df3418d1c192) |
| The second authorization registered, for Sepolia's block number | [`0x99e75b7e484c5bef31fc314880f31b1de3768222be7c2a9118c6443b65c046ca`](https://sepolia.basescan.org/tx/0x99e75b7e484c5bef31fc314880f31b1de3768222be7c2a9118c6443b65c046ca) |
| Settled the same way: 133101 gas under a limit of 162390 | [`0x91078838cf6b3603dd64606073808b6e9da883aae2a74c2f8f7b6465adc50ab2`](https://sepolia.basescan.org/tx/0x91078838cf6b3603dd64606073808b6e9da883aae2a74c2f8f7b6465adc50ab2) |
| The third authorization registered, for Arc testnet's block number | [`0xfa4e97fbe7dfb0a64519c42e4caeca9ade865ee73659f8531d49cb3d7cd6ce72`](https://sepolia.basescan.org/tx/0xfa4e97fbe7dfb0a64519c42e4caeca9ade865ee73659f8531d49cb3d7cd6ce72) |
| Settled the same way: 133101 gas under a limit of 162390 | [`0x9a145758cd3b7f3f5c6adbeb51a4d815129eebb61a4a919ab2e3049c9a00b77b`](https://sepolia.basescan.org/tx/0x9a145758cd3b7f3f5c6adbeb51a4d815129eebb61a4a919ab2e3049c9a00b77b) |

**2026-12-19: seven payments, to the seller alone.** [V] First the owner
closed the mandate's USDC to the seller: `0x73653037` rotated in place to
`0x73653038` on the same policy instance,
`0x1fCc37F0227046d939cccb04D7Fb89C1774603B4`, with the same terms but for
USDC, which goes to the seller alone, 1000 units an operation and a budget
of 15000 over the mandate's life, x402 payments on. The counts were
carried: 4000 units of USDC and 74734301200000 wei. The owner key, the
account's root, signed it; our gas wallet delivered it and the account
paid its gas. Then the agent paid seven listings of the service, one
request each: a `POST` of
`{"jsonrpc":"2.0","id":1,"method":"eth_chainId","params":[]}`, which the
service answers with the chain id of the listing's network. No stand-in
this time: since #488 the CLI sends the `POST` itself (`x402 fetch
--method POST --data`) and takes the cheapest option it can pay within
`--max-amount 1000`, here option 1 of the 22 each listing offers (1000
units of USDC, `exact`, `eip155:84532`), passing over the purchase of
credits for 1 USDC and Circle Gateway's batched option. Each payment is the
agent's operation under `0x73653038`, which registers the authorization
with the policy; the account vouches for it by ERC-1271 with the
permission's 70-byte signature, made by the agent's key in the secure
hardware of the machine it runs on; the seller's settler
`0x17b709Ed7d8786A6A8d32a33A57177D24DD81de2` settles it at the token. Our
gas wallet delivered the operations, the account paying their gas: from
1773234000000 to 1875834000000 wei a registration. The CLI was built from
the sources of `af35a773ab90d7de5122e5fd60f73dd550b7fcf0`, master at 14:17
UTC that day; its x402 code differs from that of master at the time of the
payments, `3344dd5b01384b6dccc8ca3f99355335b04d9552`, only in the words
with which it refuses a seller off the payee list (#514), and the
contracts' sources not at all [V `git diff` of the two]. The times are of
2026-12-19, UTC.

| Step | Transaction |
|---|---|
| The owner rotates `0x73653037` to `0x73653038`: USDC to the seller alone, 1000 units an operation, a budget of 15000 over its life, 4000 of them spent already. Block 73949688, 20:23:26 | [`0x69fcc9ffe255d7715828ddb80a5b8d4e899228e4437b1591ca7f8faccb15fca6`](https://sepolia.basescan.org/tx/0x69fcc9ffe255d7715828ddb80a5b8d4e899228e4437b1591ca7f8faccb15fca6) |
| `x402.quicknode.com/optimism-sepolia/`: the agent registers the authorization under the mandate, 1000 units to the seller. Block 73950103, 20:24:49 | [`0x0d7bfc16f134e71e4eb7c6a661d75bacdadf6635bdf8727f6714d9f5bb946b82`](https://sepolia.basescan.org/tx/0x0d7bfc16f134e71e4eb7c6a661d75bacdadf6635bdf8727f6714d9f5bb946b82) |
| The seller's settler sends it to the token, which asks the account (ERC-1271) and moves 1000 units from the account to the seller: 133089 gas under a limit of 162375. Block 73950120, 20:24:52. The service answers `0xaa37dc`, the chain id 11155420 | [`0xa59978ad8dca3f2442f354f8667f4c0594b9ed4bea660bd8a0b68044a3bb0ed6`](https://sepolia.basescan.org/tx/0xa59978ad8dca3f2442f354f8667f4c0594b9ed4bea660bd8a0b68044a3bb0ed6) |
| `x402.quicknode.com/arbitrum-sepolia/`: registered. Block 73950272, 20:25:23 | [`0x5b9641bf07333d241a97f257486d0ed057268425c52a1c86a6f623f61b6cdd58`](https://sepolia.basescan.org/tx/0x5b9641bf07333d241a97f257486d0ed057268425c52a1c86a6f623f61b6cdd58) |
| Settled the same way: 133089 gas under a limit of 162375. Block 73950286, 20:25:26. The answer `0x66eee`, 421614 | [`0x0a0a3cbb90b75ce827c4f905a28de2a9cb31fc0ef1d9b7d15f8f041de09e8788`](https://sepolia.basescan.org/tx/0x0a0a3cbb90b75ce827c4f905a28de2a9cb31fc0ef1d9b7d15f8f041de09e8788) |
| `x402.quicknode.com/unichain-sepolia/`: registered. Block 73950416, 20:25:52 | [`0x59e17775e9ffae4f5ca740138a2b205342fa054b831f77f4dca0b78b716aebc2`](https://sepolia.basescan.org/tx/0x59e17775e9ffae4f5ca740138a2b205342fa054b831f77f4dca0b78b716aebc2) |
| Settled the same way: 133101 gas under a limit of 162390. Block 73950427, 20:25:54. The answer `0x515`, 1301 | [`0x739eb474a4e941dbd9cc72f4d8e3ff6558c6359a0aa713989ce427c5b1abe91f`](https://sepolia.basescan.org/tx/0x739eb474a4e941dbd9cc72f4d8e3ff6558c6359a0aa713989ce427c5b1abe91f) |
| `x402.quicknode.com/worldchain-sepolia/`: registered. Block 73950530, 20:26:14 | [`0xa84c45dc8220f68d1779efddd42eb5d6ce4865460a20409cdd20a31a9d3160fb`](https://sepolia.basescan.org/tx/0xa84c45dc8220f68d1779efddd42eb5d6ce4865460a20409cdd20a31a9d3160fb) |
| Settled the same way: 133065 gas under a limit of 162345. Block 73950543, 20:26:17. The answer `0x12c1`, 4801 | [`0xb61c635146c793bfdf763b3ab2fce5f42130cc9cdb40300fd906a7cc4d3d95cd`](https://sepolia.basescan.org/tx/0xb61c635146c793bfdf763b3ab2fce5f42130cc9cdb40300fd906a7cc4d3d95cd) |
| `x402.quicknode.com/matic-amoy/`: registered. Block 73950645, 20:26:37 | [`0xe2d054e4c3570e46f9258d99931fe5e163cc86dce767b563a244730c0b8e5beb`](https://sepolia.basescan.org/tx/0xe2d054e4c3570e46f9258d99931fe5e163cc86dce767b563a244730c0b8e5beb) |
| Settled the same way: 133101 gas under a limit of 162390. Block 73950656, 20:26:40. The answer `0x13882`, 80002 | [`0x6c0bc4a72ce1a1e3248b02aa980a59d58a1794f42c592a24b8d447fb6b92485a`](https://sepolia.basescan.org/tx/0x6c0bc4a72ce1a1e3248b02aa980a59d58a1794f42c592a24b8d447fb6b92485a) |
| `x402.quicknode.com/ethereum-hoodi/`: registered. Block 73950754, 20:26:59 | [`0xb9bc79991a4af518c0d18a49370f97ad99f4749e13a0d85169eee6a1c14a09b1`](https://sepolia.basescan.org/tx/0xb9bc79991a4af518c0d18a49370f97ad99f4749e13a0d85169eee6a1c14a09b1) |
| Settled the same way: 133089 gas under a limit of 162375. Block 73950763, 20:27:01. The answer `0x88bb0`, 560048 | [`0x3f6f2f12f46d1bbf127ed67b65d037a6b06111827ac63e04ea12ff184ffcfd86`](https://sepolia.basescan.org/tx/0x3f6f2f12f46d1bbf127ed67b65d037a6b06111827ac63e04ea12ff184ffcfd86) |
| `x402.quicknode.com/scroll-testnet/`: registered. Block 73950903, 20:27:29. The paid request was answered with HTTP status 526 and no settlement; nothing was paid (below) | [`0xbbb28c4a966c7c8437f8eb54d80c12efcd6a13a08b2ca76ee053db918c381ab5`](https://sepolia.basescan.org/tx/0xbbb28c4a966c7c8437f8eb54d80c12efcd6a13a08b2ca76ee053db918c381ab5) |
| After that authorization expired unused, the agent's `x402 reclaim` returns its 1000 units to the mandate's budget. Block 73951579, 20:29:44 | [`0x03273fb9747472412f22ab5230e6c03265270f79f9760657b2259dffdec5f140`](https://sepolia.basescan.org/tx/0x03273fb9747472412f22ab5230e6c03265270f79f9760657b2259dffdec5f140) |
| `x402.quicknode.com/bsc-testnet/`: registered. Block 73951684, 20:30:05 | [`0xa0b8b2ced30feee822275bc96616a9b4c7a9c7f33d43eada1c595f9d267cccf8`](https://sepolia.basescan.org/tx/0xa0b8b2ced30feee822275bc96616a9b4c7a9c7f33d43eada1c595f9d267cccf8) |
| Settled the same way: 133101 gas under a limit of 162390. Block 73951699, 20:30:08. The answer `0x61`, 97 | [`0x8f25530524cce88e0d65c4d000bd8765853be69894abe9de870fa8ce0daf10be`](https://sepolia.basescan.org/tx/0x8f25530524cce88e0d65c4d000bd8765853be69894abe9de870fa8ce0daf10be) |

After the seven the mandate's USDC stood at 11000 of 15000 spent: the 4000
carried and the seven payments (`permission spent` at 20:30:16 UTC). The
account held 3646287 units of USDC, 7000 fewer than before the rotation.

**How the record of 2026-12-19 was checked.** [V, read from Base Sepolia
through `https://sepolia.base.org` on 2026-12-19 between 20:30 and 20:45
UTC, with `cast`, reads only] Every receipt above: status 1, its block and
the block's time. The rotation: the operation's nonce key is 0, the root's
path; the policy emits `AgentPolicySet` for `0x73653038`; at its block
`tokenLimit` of USDC under `0x73653038` answers 1000 an operation, a budget
of 15000, 4000 spent, the payee list on and the token's domain set (x402
payments on), and `configs` gives the 74734301200000 wei spent; the block
before, the USDC of `0x73653037` had 100000 an operation, a budget of
1000000 and no payee list; since the rotation `0x73653037` is uninstalled.
Each registration, the reclaim included: the EntryPoint's
`UserOperationEvent` with the account as sender and success true, the key
of its nonce the permission `0x73653038`, and its `actualGasCost`, the gas
the account paid; for each registration the policy's `X402Authorized` with
the account, USDC, the seller, 1000, the authorization's nonce and
`validBefore`. Each settlement: sent by the
settler to USDC, its input `transferWithAuthorization` with the account as
`from` and a signature of 70 bytes, one USDC `Transfer` of 1000 from the
account to the seller, and the token's `authorizationState` true for the
authorization's nonce. The account's ERC-1271 answer: for each settlement,
the EIP-712 digest was rebuilt from the input's terms and the account asked
`isValidSignature` with that digest and that signature at the block before
the settlement: `0x1626ba7e`, each time; asked the same for the first
payment at the block before its registration, it refused with
`PolicyFailed(0)`. After the run: `payeeAllowed` under `0x73653038` true
for the seller, false for the settler and for
`0x000000000000000000000000000000000000dEaD`; `tokenLimit` 11000 spent of
15000; the account's USDC `balanceOf` 3646287, against 3653287 at the
block before the rotation. The answers and the 526 are the CLI's output;
the listings are Circle's discovery list as read at 14:24 UTC, each of the
eight paid here among them.

**A seller that failed, and what the client did.** [V] The listing
`x402.quicknode.com/scroll-testnet/` answered the first request with its
402: 22 options, among them the same payable one as at the other
listings. The CLI registered the authorization (nonce
`0x6f9c23a766aeeda73b8f0cc43561a4a0438bbccc4c6d5e2283b3726547137f24`,
valid before 1797712107, 20:28:27 UTC), signed it and sent the request
again with the payment; the answer was HTTP status 526 with the body
`error code: 526` and no settlement named. The CLI went by the token and
not by the server: the token did not show the authorization as used, so
the CLI ended with `booked:`, the 1000 units staying booked against the
mandate until the authorization expired, and exited with an error. The
mandate's USDC count went from 10000 to 11000 at the registration. After
the expiry the agent's `x402 reclaim` returned them: the policy's
`X402Reclaimed` names the authorization's EIP-712 digest
`0xfa1b9f3acf14141d124b45757320cb225487d4d9a372b4fbbc45966bd546738c`,
which is this authorization's, rebuilt from its terms, and the count went
back to 10000. The same reclaim found the six authorizations before it
used at the token and left their charges. No USDC left the account for
the failed request: the account's balance fell by the seven settlements'
7000 and no more, and the token still answers `authorizationState` false
for that nonce, now past its `validBefore`, after which EIP-3009 settles
nothing [V the count by `tokenLimit` at the blocks before and of the
registration and the reclaim; the rest as above]. The service answers through Cloudflare
(`server: cloudflare` in this listing's 402 answer, read on 2026-12-19 at
14:27 UTC), and 526 is Cloudflare's code for an origin server whose TLS
certificate it could not validate: a failure on the seller's side [I, from
the code alone; the seller's side was not looked into, and that listing was
not tried again].

**What the runs needed, and what they do not show.**

- **On 2026-12-17, a stand-in between the CLI and the service.** Of the
  options a seller offered the CLI took the first it could pay, here a
  purchase of credits for 1 USDC that goes with a sign-in, and it asked
  with GET where this service takes POST
  ([#488](https://github.com/postcryptum-research/agent-keys/issues/488)).
  A program on the same machine turned the request into the service's
  form and handed the CLI the service's own option of 1000 units alone,
  and nothing when that option was not the one pinned (the seller, the
  token, the amount). It holds no key: the registration, the signature
  and the account's ERC-1271 answer are the CLI's. On 2026-12-19 the CLI
  spoke to the service itself.
- **Circle's facilitator is not in this path.** The seller settles through
  a settler of its own; who runs it was not established. Its gas limit
  follows the settlement (about 1.2 times what was used), where the public
  x402.org facilitator's fixed limit refused such a payment on 2026-12-12
  ([#435](https://github.com/postcryptum-research/agent-keys/issues/435)).
- **One seller.** Every listing on a test network that a smart account can
  pay is this one service. The ten payments went to ten of its listings,
  all to one payee.
- **What the service answered is its own word.** Whether each chain id came
  from the network the listing names was not checked, nor that Circle's
  public discovery list is all that "listed in the Agent Stack marketplace"
  means.

## CCTP into Arc testnet, 2026-12-18

[V] Three transfers of 1 USDC from Base Sepolia into Arc testnet, between
the two instances of the account
`0xae7b1a3f214d27C55129896CD92B742C311C8BC8`, on the policy instance
deployed that day ([`DEPLOYMENTS.md`](DEPLOYMENTS.md)). Both sides of each
transfer are the agent's own operations, each under a mandate. The burn on
Base Sepolia runs under a bridge mandate added that day; our gas wallet
delivered it and the account paid its gas. The mint on Arc testnet runs
under the payments mandate, whose allow-list holds `receiveMessage` at
CCTP's MessageTransmitterV2
`0xE737e5cEBEEBa77EFE34D4aa090756590b1CE275`; it went through a bundler,
the account paying its gas in USDC, with no gas wallet of ours and no
owner key in its path. The CLI was built from the sources of commit
`f10a22b12744660948b4b98809a0f4247a852a6e`. The owner approved the Arc
account's two steps on the phone (the Android owner app 0.4.14, core
0.3.15) and signed the counterpart's two with its owner key there. Each
receipt and each event named below was read afterwards, the same day;
each block and time is in
[`REDEPLOY.md`](REDEPLOY.md#moving-permissions-to-the-policy-of-2026-12-18).

| Step | Transaction |
|---|---|
| On Arc testnet the payments mandate moves to the instance of that day (permission `0x61726342` removed, `0x61726345` installed), its counts carried, valid until 2027-03-31 00:00 UTC | [`0x04c7c8fd83834e250ad3214924b760205b7eb5b04fdfe04efd22d3cc6096940f`](https://explorer.testnet.arc.io/tx/0x04c7c8fd83834e250ad3214924b760205b7eb5b04fdfe04efd22d3cc6096940f) |
| The account's first mandate there, the demo counter alone, moves too (`0x61726330` removed, `0x61726347` installed) | [`0x2971ad5e9664efba756ed422ac60cdb5bfd6b61351ff2e9a32f3a960d3098a23`](https://explorer.testnet.arc.io/tx/0x2971ad5e9664efba756ed422ac60cdb5bfd6b61351ff2e9a32f3a960d3098a23) |
| On Base Sepolia the counterpart's own mandate moves (`0x61726344` removed, `0x61726346` installed), its count, its total and its guardian carried | [`0xdd7ae5263c347f0777f893569e22ea4c0a0e1e03133e759c6de51ff2218e714b`](https://sepolia.basescan.org/tx/0xdd7ae5263c347f0777f893569e22ea4c0a0e1e03133e759c6de51ff2218e714b) |
| A bridge mandate is added beside it, `0x61726348`: `depositForBurn` at CCTP's messenger by rules, the destination exactly 26 (Arc testnet), the recipient the account, the token USDC, no caller named for the other side, no fee, standard finality; 1 USDC an operation, 5 a day and 5 over the mandate's life; and an allowance of 5 USDC to the messenger | [`0x40c2e2713aa943adc6e42743a5889fae2ea7c981f95f8e3bfb3f9a3532ed3b92`](https://sepolia.basescan.org/tx/0x40c2e2713aa943adc6e42743a5889fae2ea7c981f95f8e3bfb3f9a3532ed3b92) |
| The agent burns 1 USDC under `0x61726348`. The messenger's event names the account as depositor and as recipient, destination 26, no fee, finality 2000 | [`0xa46866edc1950ec1adaa0330751101a50a392b0008fa9960efde5791d1563000`](https://sepolia.basescan.org/tx/0xa46866edc1950ec1adaa0330751101a50a392b0008fa9960efde5791d1563000) |
| Circle attests it, and the agent delivers the message and the attestation on Arc testnet under `0x61726345`, 18 minutes 47 seconds after the burn. The transmitter's event names the account as the caller and source domain 6; 1 USDC is minted to the account, no fee taken | [`0xb036259453ee71d63614a94a1f2292978e4f57176199cdc9daa98d1c37dc9cd8`](https://explorer.testnet.arc.io/tx/0xb036259453ee71d63614a94a1f2292978e4f57176199cdc9daa98d1c37dc9cd8) |
| The second burn, the same | [`0xb4f0e5cd27467007800b205f2c837ce2b019cf74c2776a8cf1e7ddeae50cc5f4`](https://sepolia.basescan.org/tx/0xb4f0e5cd27467007800b205f2c837ce2b019cf74c2776a8cf1e7ddeae50cc5f4) |
| Its mint, delivered the same way, 21 minutes 23 seconds after | [`0x6eee329644ee62746d1e07deb910e5a2c5aba50b0fc55327d32ed13e8b3d0985`](https://explorer.testnet.arc.io/tx/0x6eee329644ee62746d1e07deb910e5a2c5aba50b0fc55327d32ed13e8b3d0985) |
| The third burn, the same | [`0xfcf84b44b5df305230945dfc63d641fe8e28a176730a1774b763eedcd8755a7e`](https://sepolia.basescan.org/tx/0xfcf84b44b5df305230945dfc63d641fe8e28a176730a1774b763eedcd8755a7e) |
| Its mint, delivered the same way, 21 minutes 6 seconds after | [`0x80c0227b0e2a1a5769c243f9cec6c2f3e8aea59fe6eb63603e0b0e82b49fe2bf`](https://explorer.testnet.arc.io/tx/0x80c0227b0e2a1a5769c243f9cec6c2f3e8aea59fe6eb63603e0b0e82b49fe2bf) |
| The same burn for another recipient, `0x52370eE170c0E2767B32687166791973a0dE7966`, is refused by the venue's decoder, which the CLI asks before the operation is signed: `WordRefused(2)`, `0xd5de82780000000000000000000000000000000000000000000000000000000000000002`. Nothing was signed or sent | none |
| That call sent straight to the messenger, outside the rules, is signed by the agent's key and refused in validation, at `handleOps`: `AA23` with Kernel's `PolicyFailed(0)`, `0x3e4983f60000000000000000000000000000000000000000000000000000000000000000`. Nothing was included | none |

After the three, the bridge mandate had charged 3000000 units of USDC to
its budget of the day and 3000000 to its total, of 5000000 each; the
account held 18093704 units on Base Sepolia, 3000000 fewer than before;
and the three mints had cost it 0.0085, 0.0080 and 0.0080 USDC of gas on
Arc testnet [V `tokenLimit` and `tokenTotal` on the policy and the token's
balance, read at 08:58 UTC, the balance also at 07:22 UTC; `actualGasCost`
in each mint's `UserOperationEvent`].

**Why this account may send to its own address on Arc.** The sender's
mandate has been rotated since its creation, and towards a chain where the
account did not exist the rule above would refuse it the recipe. On Arc
testnet the account exists: the address holds its code, and its root
validator holds the key of the owner's phone, the one that signed the two
steps above [V the code at the address and `accountId()`, `rootValidator()`
and the key that validator holds for the account, read at 08:58 UTC; the
handover to that key is
[`0x4c413b8fd76ea601799182f3b6c808cc1aa8142352123806ffbdaa3b830f7a81`](https://explorer.testnet.arc.io/tx/0x4c413b8fd76ea601799182f3b6c808cc1aa8142352123806ffbdaa3b830f7a81)].
So the USDC arrived under the owner's root, in an account where the agent
is held by the mandates installed there: under payments, 1 USDC an
operation and 5 a day to the listed payees, inside one budget of 7 USDC a
day with the gas.

**What the run does not show.**

- **The recipient's rule refusing in validation.** The CLI asks the
  decoder first, so the operation for another recipient was never signed.
  The refusal that reached validation is the allow-list's: the messenger is
  no target of the bridge mandate, whoever the recipient is. That the
  policy asks the same decoder in validation is shown by the contracts'
  test of the recipe ([`DAPPS.md`](DAPPS.md)), and by no live run.
- **Circle's timing beyond these three.** Each mint followed its burn by
  19 to 22 minutes, at standard finality.
- **One pair of accounts, small amounts,** and a total that was not
  reached.

## USYC at its Teller on Arc testnet

Built, deployed and run on Arc testnet on 2026-12-19. USYC, the tokenized money-market
fund Circle issues, is bought at its Teller
`0x9fdF14c5B14173D74C08Af27AebFf39240dC105A` with USDC and sold back there
for USDC. Its `deposit(assets, receiver)` and `redeem(shares, receiver,
account)` take the rules of an ERC-4626 vault: the deposit charged in USDC
with the receiver the account; the redemption of any number of shares, with
the receiver and the account the account; nothing else of the Teller
([`DAPPS.md`](DAPPS.md#with-a-rule-for-each-argument-deployed-for-two-contracts-and-run-on-sepolia),
where the test of the recipe is). The issuer admits an address at a time,
and has admitted the account
`0xae7b1a3f214d27C55129896CD92B742C311C8BC8` [V a deposit simulated from it
on 2026-12-18 stops only at the missing allowance of USDC, where on
2026-11-27 it reverted with `NotPermissioned`]. The fund is for qualified
investors outside the United States.

**The decoder, and what is prepared for this account.** A decoder of
rules for the Teller,
[`0x98E846cf22F0Cbe3485C633e44f0A04d67CC1438`](https://explorer.testnet.arc.io/address/0x98E846cf22F0Cbe3485C633e44f0A04d67CC1438),
deployed on 2026-12-19 like the one for CCTP's messenger
(`contracts/script/DeployCallRules.s.sol`, its source unchanged since that
one; [`DEPLOYMENTS.md`](DEPLOYMENTS.md)); the phone's core knows it from
0.3.16 on. And a mandate of its own beside the payments mandate, since
the phone does not let a venue charge a token whose payees a mandate lists
([above](#the-account-these-runs-used-on-arc-testnet)): the Teller by those
rules and nothing else; USDC 1 an operation, 2 a day and 5 over the
mandate's life, which the agent can pay to nobody, since no transfer or
approval of the token is on the mandate's allow-list and its x402 payments
are off, so that what these limits bound is what the Teller takes; the
token named as the native token's face, so that one budget of 3 USDC a day
holds the deposits and the gas; and, in the owner's step, an allowance of
one budget of USDC to the Teller, as the bridge mandate gives CCTP's
messenger.

**Rehearsed on a local fork of Arc testnet on 2026-12-18** [V, with no key
of ours: the agent's operations were asked of the account's validation as
the EntryPoint asks it, with a placeholder for the agent's signature]: the
decoder deployed through the CREATE2 deployer; the owner's batch installed
the mandate exactly as its config says, with the allowance of 2 USDC; the
deposit of 1 USDC gave the account 871245 units of USYC and charged 1 USDC
to the token's budget and, through the face, to the one budget; the
redemption of all of them paid back 999660 units of USDC and charged
nothing; a deposit or a redemption for another address, another account's
shares, more than the cap of an operation, `withdraw`, and the Teller or
USYC called past the rules were each refused in validation with Kernel's
`PolicyFailed(0)`.

| Step | Transaction |
|---|---|
| The decoder for the Teller is deployed, by the gas wallet `0x52370eE170c0E2767B32687166791973a0dE7966` through the CREATE2 deployer: block 78105150, 2026-12-19 06:07:54 UTC, 826,737 gas | [`0xe59bb93e9ebf26e9b7ff0d78fd8df16b39fd35e9830286218411d05d65863310`](https://explorer.testnet.arc.io/tx/0xe59bb93e9ebf26e9b7ff0d78fd8df16b39fd35e9830286218411d05d65863310) |
| The owner adds the mandate 0x75737963, approved on the phone (the owner app 0.4.15, core 0.3.16) and sent by the gas wallet: block 78116537, 2026-12-19 07:42:47 UTC, 737,449 gas | [`0x2ed705c4cbf53b01062989ce427a02df52804ddbb37ab677544fd3e8c9af3543`](https://explorer.testnet.arc.io/tx/0x2ed705c4cbf53b01062989ce427a02df52804ddbb37ab677544fd3e8c9af3543) |
| The agent deposits 1 USDC for the account (`order call`, through Arc's bundler): block 78117190, 07:48:14 UTC; 871245 units of USYC to the account | [`0x61e81d17bcf8d975cc36617a62aa4845cdba9bfae7df0a445859cd1352fedf58`](https://explorer.testnet.arc.io/tx/0x61e81d17bcf8d975cc36617a62aa4845cdba9bfae7df0a445859cd1352fedf58) |
| The agent redeems the shares, the USDC to the account: block 78117215, 07:48:26 UTC; the 871245 units burned, 999660 units of USDC back | [`0x11946a72c0c245192c0bec1800a2373786914d026c02e039d3ec9965f2676f23`](https://explorer.testnet.arc.io/tx/0x11946a72c0c245192c0bec1800a2373786914d026c02e039d3ec9965f2676f23) |
| A deposit for another receiver (the gas wallet's address): refused by the decoder before anything is signed, `WordRefused(1)`, the receiver; the same deposit sent straight to the Teller: refused in validation at the bundler's simulation, `AA23` with `PolicyFailed(0)` | none: nothing was signed or included |

**What the runs showed** [V each receipt and the policy's counts, read
from Arc testnet on 2026-12-19]. The phone showed the venue as "USYC
Teller (decoder 0x98E846cf22F0Cbe3485C633e44f0A04d67CC1438 verified in this build)", the deposit's receiver and
the redemption's receiver and account each as "this account", the
redemption's shares in bold as the agent's choice and its charge as
nothing, and the allowance of 2 USDC to the Teller; the install read back
from the chain as the config says. The deposit took 1000000 units of the
account's USDC to `0xe287ac3c71f2effcc77d02d628eabe9f6ee8515a` (where the
deposit's USDC went and the redemption's came from) and minted 871245 units of USYC
to the account, and the policy charged 1000000 units to the token's budget;
the redemption burned all of them and paid 999660 units back to the
account, charging nothing to the token's budget, as the fork had shown.
Each operation's gas was paid by the account in USDC inside the one
budget: 0.012971 USDC for the deposit and 0.010693 USDC for the
redemption. The account holds no USYC after the runs.

**One setting the runs needed.** The first deposit was refused by the
CLI before it signed: Arc's bundler asked a `maxFeePerGas` of 109.2 gwei,
more than twice the node's 45 gwei, the ceiling the CLI keeps by default.
The agent config's `bundlerFeeFloorWei`, set to 150 gwei, let the agent's
operations go through that bundler
([`AGENT_CONFIG.md`](AGENT_CONFIG.md), [`FAQ.md`](FAQ.md)); what they pay
for gas is still charged to the mandate's one budget.

**What this does not show.** A strict bundler's acceptance (Arc's bundler
took the operations at its own price); more than one account and one
small round trip; and the fund's own terms, its price, fees and hours,
which are the issuer's: one day's figures are no quote.

## Gateway both ways between Base Sepolia and Arc testnet, 2026-12-19

Built, deployed on Base Sepolia and Arc testnet, and run five times on
2026-12-19, 1 USDC each: three transfers from Base Sepolia into Arc testnet
and two from Arc testnet into Base Sepolia, every one under a mandate of
the account's owner. Circle's Gateway keeps a balance of USDC (EURC
later) in its Gateway wallet, spendable on other chains. A transfer is a
burn intent the account signs: the agent registers it with the policy,
`GatewayIntentDecoder` judges it against the owner's routes (the
destination's domain, minter and token, and the recipient: the account
itself or an address the owner listed for that route; no open recipient),
the policy charges its value and its fee cap, and the account then vouches
for exactly that intent's digest until the intent's own `vouchUntil`,
which is at most the mandate's `maxLife` after the registration; the
decoder refuses a `maxLife` above one hour, and the CLI asks for 15 minutes
unless told otherwise. The agent may also deposit into the wallet, through
the same decoder: a deposit is not charged, and the owner's allowance to
the wallet bounds it. The mint on the destination is the agent's own
operation there, under a mandate that lists Gateway's minter. The CLI's
commands are `gateway deposit`, `transfer`, `mint`, `balance` and `status`
([`AGENT_CONFIG.md`](AGENT_CONFIG.md#which-commands-read-what-and-what-they-change)).

**Before the runs.** The decoder, its tests and its deploy script are in
the repository ([`CONTRACTS.md`](CONTRACTS.md#gatewayintentdecoder)) [V
`contracts/test/GatewayIntentDecoder.t.sol`, `GatewayTrading.t.sol`]; its
digest equals the one the deployed wallet on Arc testnet computes [V
`getTypedDataHash`, read on 2026-12-19]. The CLI's commands run end to end
on a local chain against stand-ins of Circle's wallet, minter and API,
hostile answers of the API among them [V
`gateway_transfers_under_a_mandate`].

**The decoder** is
[`0x2404898Ca32b6c05EB3F0f33cA6a034F69661099`](https://sepolia.basescan.org/address/0x2404898Ca32b6c05EB3F0f33cA6a034F69661099)
on both chains in these runs, deployed on 2026-12-19 from
`3630cd648b3997e4dd52773f757c4cb44c30619f`, the merge of #518 (the current
instance, from the same source, is in [`DEPLOYMENTS.md`](DEPLOYMENTS.md)). Its code
differs by chain only in the wallet's Circle domain, an immutable (6 on
Base Sepolia, 26 on Arc testnet), so the phone's build knows it by two code
hashes ([`DEPLOYMENTS.md`](DEPLOYMENTS.md)). The phone's core reads a
Gateway mandate from 0.3.17 on and knows the deployed decoder from 0.3.18
on (apps 0.4.16): the owner approved the Gateway mandate on Arc testnet
below with the app 0.4.16. A first request of the same mandate went to an
app 0.4.15, which refused it, the decoder being "not one this build
knows": a build reviews only the decoders its facts name, and that one
named none of Gateway's [V the app's answer during the run; nothing was
signed or sent].

**The mandates.** On the account
`0xae7b1a3f214d27C55129896CD92B742C311C8BC8` on both chains, each beside
the account's other mandates, on the policy
`0x1fCc37F0227046d939cccb04D7Fb89C1774603B4`, valid until 2027-03-31
00:00 UTC, with budgets per UTC day:

- On Base Sepolia, the Gateway mandate `0x67777031`, signed with the
  account's owner key there: one allowed call, the policy's
  `orderRegister`, so that the agent transfers or approves nothing itself;
  no value sent, 0.001 ETH a day for gas and 0.003 over the mandate's
  life; USDC 4 an operation, 10 a day and 20 over its life, with no payee
  list; one venue, the decoder pinned by its code hash on Base Sepolia,
  with one route: USDC to Arc testnet (Circle's domain 26) at Gateway's
  minter `0x0022222ABE238Cc2C7Bb1f21003F0a260052475B`, as USDC
  `0x3600000000000000000000000000000000000000` there, to the account
  itself, at most 2.01 USDC of Circle's fee a transfer; the account vouches
  for a transfer at most an hour; deposits allowed. In the same operation
  the account approved the wallet
  `0x0077777d7EBA4688BDeF3E311b846F25870A19B9` for 10 USDC, one budget.
- On Arc testnet, the mint mandate `0x67776d31`, approved on the phone
  (the owner app 0.4.15, core 0.3.16): one allow-list entry, `gatewayMint`
  (`0x9fb01cc5`) at the minter, and 0.5 USDC a day of gas, 2 over the
  mandate's life. It names no venue, so a build that knows no Gateway
  decoder reviews it.

For the way back, two more, added after the second transfer:

- On Arc testnet, the Gateway mandate `0x67777031`, approved on the phone
  (the owner app 0.4.16, core 0.3.18): one allowed call, the policy's
  `orderRegister`; no value sent, 1 USDC a day for gas and 4 over the
  mandate's life; USDC (the token
  `0x3600000000000000000000000000000000000000`) 1.05 an operation, 3 a day
  and 6 over its life, with no payee list and no native face; one venue,
  the decoder pinned by its code hash on Arc testnet, with one route: USDC
  to Base Sepolia (Circle's domain 6) at Gateway's minter
  `0x0022222ABE238Cc2C7Bb1f21003F0a260052475B`, as USDC
  `0x036CbD53842c5426634e7929541eC2318f3dCF7e` there, to the account
  itself, at most 0.05 USDC of Circle's fee a transfer; the account vouches
  for a transfer at most an hour; deposits allowed. In the same operation
  the account approved the wallet for 3 USDC, one budget. A transfer is
  charged its amount and its fee cap, so 1.05 an operation holds a
  transfer of 1 USDC with any fee up to the route's cap. The phone's review
  named the decoder as one its build knows, the route with its chain,
  recipient and fee cap, the allowance to Circle's wallet, and that Circle
  asks the account once; it warned that a transfer to Base Sepolia reaches
  the account only if the account exists there with the owner's key as its
  root, as it does.
- On Base Sepolia, the mint mandate `0x67776d31`, signed with the account's
  owner key there: one allow-list entry, `gatewayMint` (`0x9fb01cc5`) at
  the minter, and 0.001 ETH a day of gas, 0.003 over the mandate's life.

[V read from the chains on 2026-12-19: on Base Sepolia the policy's
`tokenLimit`, `tokenTotal`, `period`, `isAllowed` and `venue`, whose pin is
the decoder's code hash and the hash of the config above,
`0xf68baedf65a85b3b0ab0c31797d4bff76342ae582a28f421effdc041887e7253`,
which the decoder's `checkConfig` takes; on Arc testnet `isAllowed` of
`gatewayMint` at the minter; and the CLI's `permission show --check` of
each mandate after its install, every line as the config says. For the
two added later: on Arc testnet `isAllowed` of `orderRegister`, `total`,
the allowance of 3000000 units in the install's `Approval`, and `venue`,
whose pin is the decoder's code hash there,
`0x448d9a0e21013426322fbc6f370705c15c9174e2950b92a767f32e9b45d5f457`, and
the config's hash
`0xa4bdfddca30eda3a78543f76f2fe19d66204a7918ce3f392c20935a6362335ed`; on
Base Sepolia `isAllowed` of `gatewayMint` at the minter and `total`;
`permission show --check` after each install, 13 lines and 9, every one as
the config says; the review as the CLI printed it before the phone's QR,
from the same core 0.3.18.]

**The runs.** Every operation after the owner's mandates is the agent's,
signed by its key in the secure hardware of the machine it runs on. The
first transfer ran with the CLI built from the sources of
`bea2be51ba5be70d5e212ff704bc81d0b5d5fed4`, the other four with the CLI
built from `f00d8fff7f854e807a435286fe10cd1b4c0c88cc`, the merge of #524,
whose signer differs only in the phone's core it links, 0.3.18, so that
the review the CLI prints before the phone's QR is the phone's own [V `git
diff` of `signer/` between the two commits: the lock file's version of
`owner-core`]. On Base Sepolia our gas wallet delivered the agent's
operations and the owner's, and the account paid their gas in ETH; on Arc
testnet the agent's operations, the mints, the deposits and the
registrations, went through Arc's bundler, the account paying its gas in
USDC, and the owner's went by the gas wallet. The gas each step cost the
account is the EntryPoint's `actualGasCost`; the policy charges an
operation's gas to the mandate at the most it could cost, which is more.
[V each receipt, block, event and `UserOperationEvent` read from the two
chains on 2026-12-19, every one successful; Circle's answers as the CLI
recorded them, and Circle's record of the first transfer
(`/v1/transfer/75e354d6-519b-4f87-87a7-7b333570d557`) read again after the
run: finalized, with the mint's transaction and the fee below; the records
of the other four read from 13:39 UTC on, until each said finalized, with
its mint's transaction and its fee.]

**The first transfer, Base Sepolia into Arc testnet.**

| Step | Transaction |
|---|---|
| The decoder is deployed on Base Sepolia, by the gas wallet `0x52370eE170c0E2767B32687166791973a0dE7966` through the CREATE2 deployer: block 73778070, 2026-12-19 10:51:22 UTC, 1,257,806 gas | [`0x0f9590a658e1310470f2b228d737f7c20a74e6db596987d4bc8036fdb11c4fbd`](https://sepolia.basescan.org/tx/0x0f9590a658e1310470f2b228d737f7c20a74e6db596987d4bc8036fdb11c4fbd) |
| The same on Arc testnet: block 78139490, 10:54:28 UTC, 1,257,806 gas | [`0xccfdf6813da72c5ccbe6d97e3b3703671720d75735186afe1fc3db8211b8f396`](https://explorer.testnet.arc.io/tx/0xccfdf6813da72c5ccbe6d97e3b3703671720d75735186afe1fc3db8211b8f396) |
| The owner adds the Gateway mandate `0x67777031` on Base Sepolia, with the allowance of 10 USDC to the wallet: block 73780878, 11:00:44 UTC, 714,841 gas | [`0x285ce4521180d4e37dafbac27520ad2ecd5d2d0fa814feacebab6cf0fe478a6d`](https://sepolia.basescan.org/tx/0x285ce4521180d4e37dafbac27520ad2ecd5d2d0fa814feacebab6cf0fe478a6d) |
| The owner adds the mint mandate `0x67776d31` on Arc testnet, approved on the phone and sent by the gas wallet: block 78141313, 11:09:39 UTC, 493,350 gas | [`0xb8f58a6b044d1720344f1a72cdcfa82bc9e992f383bbdc28dc636085c15826f6`](https://explorer.testnet.arc.io/tx/0xb8f58a6b044d1720344f1a72cdcfa82bc9e992f383bbdc28dc636085c15826f6) |
| The agent deposits 5 USDC into the wallet (`gateway deposit`), not charged: block 73783764, 11:10:21 UTC; the wallet's `Deposited` event names the account | [`0x4e2a541647d6e915375944585afb7d926831f1f9d60ca6abb1bce242c128d8c9`](https://sepolia.basescan.org/tx/0x4e2a541647d6e915375944585afb7d926831f1f9d60ca6abb1bce242c128d8c9) |
| Circle counts the deposit: its API gives the account 5 USDC on Base Sepolia at 11:27:47 UTC, about 17 minutes after the deposit's block (the CLI asked every minute) | none: Circle's API (`/v1/balances`) |
| The agent registers a transfer of 1 USDC to the account on Arc testnet (`gateway transfer`), with at most 0.011 USDC of Circle's fee, Circle's estimate; the policy charges 1011000 units, the amount and the fee cap: block 73789062, 11:28:01 UTC | [`0x79b7a40b242346d83bd498a1b1112f4073277d89b390fa77296ed02529ac1670`](https://sepolia.basescan.org/tx/0x79b7a40b242346d83bd498a1b1112f4073277d89b390fa77296ed02529ac1670) |
| The CLI asks Circle's API for the transfer with the account's 70-byte signature (`contractSigner: true`): the first answer is a 400, the signature not yet seen; 15 seconds later Circle attests it, transfer `75e354d6-519b-4f87-87a7-7b333570d557`, spec hash `0xaff4a662b98659def4947fcbc5607b079ed7822f6930c78fd792dfc3ccd16944`, fee 0.01 USDC | none: Circle's API (`/v1/transfer`) |
| The agent mints on Arc testnet under `0x67776d31` (`gateway mint`), through Arc's bundler: block 78143565, 11:28:25 UTC; 1000000 units of USDC to the account, the minter's `AttestationUsed` naming that spec hash; 0.008004 USDC of gas | [`0x12ec987033e27c1c00f342bc9562e82521c9f301944581d789199a8e2ac6c69b`](https://explorer.testnet.arc.io/tx/0x12ec987033e27c1c00f342bc9562e82521c9f301944581d789199a8e2ac6c69b) |
| Circle burns the spec on Base Sepolia on its own signature, sent by `0x7e2829F91Af5d5211f5Bd1143E21fd158aA9A8Aa`, not by us: block 73789215, 11:28:31 UTC; the wallet's `GatewayBurned` takes 1000000 units and a fee of 10000 from the account's balance | [`0x37c93ccb9638212cafbbc6d3eff87f812b95faac26804fd938e0c35eefd6e6be`](https://sepolia.basescan.org/tx/0x37c93ccb9638212cafbbc6d3eff87f812b95faac26804fd938e0c35eefd6e6be) |

**The owner's mandates for the way back.**

| Step | Transaction |
|---|---|
| The owner adds the Gateway mandate `0x67777031` on Arc testnet, with the allowance of 3 USDC to the wallet, approved on the phone and sent by the gas wallet: block 78157288, 13:22:47 UTC, 714,206 gas; 0.046584 USDC of gas, the account's | [`0xe9d6fdb7dd6cf5d9df159edf71a9adcc0e41ee918232d9570fd2f170e61093ed`](https://explorer.testnet.arc.io/tx/0xe9d6fdb7dd6cf5d9df159edf71a9adcc0e41ee918232d9570fd2f170e61093ed) |
| The owner adds the mint mandate `0x67776d31` on Base Sepolia, signed with the account's owner key and sent by the gas wallet: block 73824162, 13:25:01 UTC, 493,326 gas; 0.0000033 ETH of gas, the account's | [`0x4f2fe8d86a9b9c704775a2f1e35285fe6fcd26e047cae82e1e2024f61fa987fa`](https://sepolia.basescan.org/tx/0x4f2fe8d86a9b9c704775a2f1e35285fe6fcd26e047cae82e1e2024f61fa987fa) |

**The second transfer, Base Sepolia into Arc testnet,** out of the balance
the first deposit left in the wallet, with no deposit of its own.

| Step | Transaction |
|---|---|
| The agent registers a transfer of 1 USDC to the account on Arc testnet under `0x67777031`, with at most 0.011 USDC of Circle's fee, Circle's estimate; the policy charges 1011000 units: block 73821683, 13:16:45 UTC; 0.0000022 ETH of gas | [`0x56f965862278e6bf7875202095aba505a8e88d8c80c7152abcf637e8377ae252`](https://sepolia.basescan.org/tx/0x56f965862278e6bf7875202095aba505a8e88d8c80c7152abcf637e8377ae252) |
| The CLI asks Circle's API with the account's 70-byte signature: a 400 first, the signature not yet seen; 15 seconds later Circle attests it, transfer `0159f779-82e0-4b9c-a503-829705d07dda`, spec hash `0x828a62430803b3a1cf2d4f9b1dd603cdf678cbc75e94ea8b3df7f17f39ed2409`, fee 0.01 USDC | none: Circle's API (`/v1/transfer`) |
| The agent mints on Arc testnet under `0x67776d31`, through Arc's bundler: block 78156645, 13:17:25 UTC; 1000000 units of USDC to the account, the minter's `AttestationUsed` naming that spec hash; 0.007665 USDC of gas | [`0x2657c22e75f8626fdaccf3c82fd525a69840465f15cf58ca275955735e5a11f9`](https://explorer.testnet.arc.io/tx/0x2657c22e75f8626fdaccf3c82fd525a69840465f15cf58ca275955735e5a11f9) |
| Circle burns the spec on Base Sepolia, sent by `0x7e2829F91Af5d5211f5Bd1143E21fd158aA9A8Aa`: block 73821914, 13:17:31 UTC; `GatewayBurned` takes 1000000 units and a fee of 10000 | [`0xf79df2eb50c9db0fe6d9c43989c363b73a96ae233f628fce65b1becc21fb8002`](https://sepolia.basescan.org/tx/0xf79df2eb50c9db0fe6d9c43989c363b73a96ae233f628fce65b1becc21fb8002) |

**The third transfer, the same way.**

| Step | Transaction |
|---|---|
| The agent registers a transfer of 1 USDC to the account on Arc testnet, as the second; the policy charges 1011000 units: block 73823865, 13:24:01 UTC; 0.0000022 ETH of gas | [`0x1a283e5d5e3e1b1722819c2eaaab209098e92aa8ecdb267772926ac20b71bb40`](https://sepolia.basescan.org/tx/0x1a283e5d5e3e1b1722819c2eaaab209098e92aa8ecdb267772926ac20b71bb40) |
| Circle's API: a 400 first, then, 15 seconds later, the attestation: transfer `40f9221f-2cbc-4e6c-b203-1d9c4e6c67ce`, spec hash `0x88fb7bf3b005af15aa71145b65de35ff3f9169bf628aba1708795ebc50431ff3`, fee 0.01 USDC | none: Circle's API (`/v1/transfer`) |
| The agent mints on Arc testnet under `0x67776d31`, through Arc's bundler: block 78157486, 13:24:26 UTC; 1000000 units to the account, the minter's `AttestationUsed` naming that spec hash; 0.007490 USDC of gas | [`0xf400a921b570c4395f3a7f9a593c60c47d04a3eabc8d8e8f07b71d1fbc5ffcdd`](https://explorer.testnet.arc.io/tx/0xf400a921b570c4395f3a7f9a593c60c47d04a3eabc8d8e8f07b71d1fbc5ffcdd) |
| Circle burns the spec on Base Sepolia, sent by another key of Circle's, `0x32311BA582D6F4864a47f5ef9AA41c7D5e63f9aE`: block 73824015, 13:24:31 UTC; `GatewayBurned` takes 1000000 units and a fee of 10000 | [`0xd80f0e77711f568e173b7e3a40df6532dbe903f5be100e3425fea5b5d8e957f4`](https://sepolia.basescan.org/tx/0xd80f0e77711f568e173b7e3a40df6532dbe903f5be100e3425fea5b5d8e957f4) |

**The fourth transfer, Arc testnet into Base Sepolia,** the first with Arc
testnet as the source.

| Step | Transaction |
|---|---|
| The agent deposits 1.05 USDC into the wallet on Arc testnet (`gateway deposit`) by the token `0x3600000000000000000000000000000000000000`, the amount and the route's fee cap, not charged, through Arc's bundler: block 78157640, 13:25:43 UTC; the wallet's `Deposited` names the account; 0.007927 USDC of gas | [`0xa34394d1f6dd926dd96c2af5f0803d52c6fb6460781165a6acaefc7698724c9a`](https://explorer.testnet.arc.io/tx/0xa34394d1f6dd926dd96c2af5f0803d52c6fb6460781165a6acaefc7698724c9a) |
| Circle counts the deposit: its API gives the account 1.05 USDC on Arc testnet at the CLI's first ask, by 13:25:49 UTC, six seconds after the deposit's block | none: Circle's API (`/v1/balances`) |
| The agent registers a transfer of 1 USDC to the account on Base Sepolia under `0x67777031` on Arc testnet, with at most 0.00385 USDC of Circle's fee, Circle's estimate; the policy charges 1003850 units: block 78157682, 13:26:04 UTC, through Arc's bundler; 0.007992 USDC of gas | [`0x64334bf079b01fc6e20448120fb90c5e1e864779a4bd67368561a1181cf1ec99`](https://explorer.testnet.arc.io/tx/0x64334bf079b01fc6e20448120fb90c5e1e864779a4bd67368561a1181cf1ec99) |
| Circle attests it at the first ask, with the account's 70-byte signature checked against Arc testnet: transfer `0f5386db-61a3-4738-8891-431deeb358cf`, spec hash `0x0a2192b2832fbe44f7d87c762d2063a8549035b5d441491055e340faa1f295ae`, fee 0.0035 USDC | none: Circle's API (`/v1/transfer`) |
| The agent mints on Base Sepolia under `0x67776d31`, delivered by the gas wallet, the account paying the gas in ETH: block 73824521, 13:26:13 UTC; 1000000 units of USDC (`0x036CbD53842c5426634e7929541eC2318f3dCF7e`) to the account, the minter's `AttestationUsed` naming that spec hash; 0.0000022 ETH of gas | [`0x4d201a1815ebf09ac5deccd11dfef55c300c9f1d3a43bcc0d58458c27b1e958b`](https://sepolia.basescan.org/tx/0x4d201a1815ebf09ac5deccd11dfef55c300c9f1d3a43bcc0d58458c27b1e958b) |
| Circle burns the spec on Arc testnet, sent by `0x32311BA582D6F4864a47f5ef9AA41c7D5e63f9aE`: block 78160258, 13:47:32 UTC, 21 minutes after the mint; `GatewayBurned` takes 1000000 units and a fee of 3500 from the account's balance | [`0xe6490c8cac566122f265f4d6b853ea13e101a4952c3bd165be28302387a80588`](https://explorer.testnet.arc.io/tx/0xe6490c8cac566122f265f4d6b853ea13e101a4952c3bd165be28302387a80588) |

**The fifth transfer, the same way.**

| Step | Transaction |
|---|---|
| The agent deposits 1.05 USDC into the wallet on Arc testnet, as the fourth: block 78158019, 13:28:52 UTC; 0.006984 USDC of gas | [`0xbbd843e304a7a393622135350b9229cc1d61d4c75aa205bf456f0c1f3e985f75`](https://explorer.testnet.arc.io/tx/0xbbd843e304a7a393622135350b9229cc1d61d4c75aa205bf456f0c1f3e985f75) |
| Circle counts it at the CLI's first ask, by 13:29:00 UTC, eight seconds after the block: 1.0965 USDC of the account's on Arc testnet, the 0.0465 the fourth transfer left and this deposit | none: Circle's API (`/v1/balances`) |
| The agent registers a transfer of 1 USDC to the account on Base Sepolia, as the fourth; the policy charges 1003850 units: block 78158067, 13:29:16 UTC; 0.007699 USDC of gas | [`0x2922f9650d2884b589a7627ae2485fdef90ef2bcbf00804254481b260ea1d3ab`](https://explorer.testnet.arc.io/tx/0x2922f9650d2884b589a7627ae2485fdef90ef2bcbf00804254481b260ea1d3ab) |
| Circle attests it at the first ask: transfer `f84dca7a-8766-493f-aae5-c892b0c90faa`, spec hash `0x146bcaa32588e822ca0f827112f0bd8add471e61ce7317e553feccbde539a3a7`, fee 0.0035 USDC | none: Circle's API (`/v1/transfer`) |
| The agent mints on Base Sepolia under `0x67776d31`, delivered by the gas wallet: block 73825488, 13:29:26 UTC; 1000000 units of USDC to the account, the minter's `AttestationUsed` naming that spec hash; 0.0000021 ETH of gas | [`0x50b0f7387c6e86ca739d7b69704fdffeec3f24d2e022bab86efb1ccae0a76972`](https://sepolia.basescan.org/tx/0x50b0f7387c6e86ca739d7b69704fdffeec3f24d2e022bab86efb1ccae0a76972) |
| Circle burns the spec on Arc testnet, sent by `0x7e2829F91Af5d5211f5Bd1143E21fd158aA9A8Aa`: block 78160297, 13:47:51 UTC, 18 minutes after the mint; `GatewayBurned` takes 1000000 units and a fee of 3500 | [`0xc4cfbbbccdb445551356ef90f49fd744e6965c630fd51593e9486998161d9885`](https://explorer.testnet.arc.io/tx/0xc4cfbbbccdb445551356ef90f49fd744e6965c630fd51593e9486998161d9885) |

**What the runs showed.**

- **Circle's service takes the account's 70-byte Kernel signature for a
  registered intent, with either chain as the source.** The account is a
  contract and holds no key of its own: what Circle was given is the
  permission's signature (`0x02 ‖ permissionId ‖ 0xff ‖ r ‖ s`) over the
  intent's digest, for which the account answers `isValidSignature` with
  yes only while the policy holds that intent registered and not yet ended
  ([`ERC1271.md`](ERC1271.md#gateway--a-registered-burn-intent)). Circle
  attested all five transfers on it: the three registered on Base Sepolia
  and the two registered on Arc testnet, where Circle checked the
  signature against Arc's state. Until the first run that was inferred,
  and until the fourth for Arc testnet.
- **Circle sees a registration on Base Sepolia a moment late, on Arc
  testnet at once.** For each of the three transfers from Base Sepolia,
  Circle's first answer, a moment after the registration's block, was that
  it had not seen the signature; the second, 15 seconds later, the
  attestation: within 16 to 17 seconds of the block. For the two from Arc
  testnet, the first answer was the attestation, within about three
  seconds of the block [V the blocks' times and the times the CLI wrote
  Circle's answers].
- **Circle counts a deposit on Arc testnet within seconds,** against about
  17 minutes on Base Sepolia: both deposits on Arc testnet were counted at
  the CLI's first ask, six and eight seconds after their blocks (it asks
  every 5 seconds), the first deposit on Base Sepolia after about 17
  minutes. Circle's own table of confirmation times gives about one block
  on Arc and about 13 to 19 minutes on Base [I: Circle's documentation,
  read on 2026-12-19].
- **Circle attested exactly what the policy registered.** For the first
  transfer the spec inside Circle's attestation is byte for byte the one in
  the intent the policy registered (the order in the policy's
  `OrderRegistered` event of the registration), with the hash
  `0xaff4a662b98659def4947fcbc5607b079ed7822f6930c78fd792dfc3ccd16944`.
  For each of the five, the order in the `OrderRegistered` event is the one
  the CLI recorded, and Gateway's minter on the destination names in its
  `AttestationUsed` the hash of that intent's spec and marks it used [V
  the bytes compared, the events, and `isTransferSpecHashUsed` on both
  minters, read on 2026-12-19, the last at 13:33 UTC].
- **Circle's fee depends on the source chain.** From Base Sepolia (domain
  6) 0.01 USDC a transfer, under the 0.011 each intent allowed; from Arc
  testnet (domain 26) 0.0035, under the 0.00385 allowed. Each is the
  source domain's base fee in Circle's record of the transfer, with no
  transfer fee on top [V `/v1/transfer/<id>` of the five].
- **Each mint was the agent's own operation.** Into Arc testnet under the
  mint mandate there, through Arc's bundler, the account paying 0.0075 to
  0.0080 USDC of gas; into Base Sepolia under the mint mandate added there,
  delivered by the gas wallet, the account paying 0.0000021 to 0.0000022
  ETH. The gas wallet's key signed only the transactions that carried the
  agent's operations: no key but the agent's signed a mint.
- **The mint came before the burn, every time,** as Gateway's design has
  it: whether an intent was used cannot be read for good from the source
  chain until Circle burns it there. Into Arc testnet, Circle burned on
  Base Sepolia five to six seconds after each mint; into Base Sepolia, it
  burned on Arc testnet 21 and 18 minutes after the mints, within twenty
  seconds of each other. Circle burned from two addresses of its own,
  `0x7e2829F91Af5d5211f5Bd1143E21fd158aA9A8Aa` and
  `0x32311BA582D6F4864a47f5ef9AA41c7D5e63f9aE`, on both chains.
- **Circle works on Base Sepolia's blocks about 20 minutes late.** Its
  `/v1/info` gave Base Sepolia's processed height as the chain's block of
  13:18:27 UTC when read at 13:39:48, of 13:29:03 at 13:47:44, and of
  13:31:47 at 13:52:19: 19 to 21 minutes behind; for Arc testnet, at the
  first reading, a block two seconds old. At the first reading Circle's
  records of the fourth and the fifth transfer said `pending`, with no
  mint, though both mints were on chain. By the second, the fourth's block
  was processed, its record said `finalized`, and its burn had come at
  13:47:32; the fifth's block was not processed yet, and its burn came at
  13:47:51. So Circle marks a transfer done, and burns on the
  source, once it has processed the destination's block of the mint, as it
  counts a deposit on Base Sepolia once it has processed that block [I from
  these readings and the 17 minutes of the first deposit]. Until it burns,
  the wallet's `availableBalance` on the source keeps the transferred
  amount and the fee, while Circle no longer counts them as the account's
  [V on Arc testnet: 2100000 units at 13:35 UTC against Circle's 0.093
  USDC, and 93000 units, as Circle counts, at 13:52 UTC].
- **What it cost, and what it charged.** Read at 13:35 UTC, after the
  five: on Base Sepolia the Gateway mandate has charged 3033000 units, the
  three transfers' amounts and fee caps, to the day's budget and to its
  total, of 10000000 and 20000000, and nothing for the deposit; the
  account's balance in the wallet is 1970000 units, the 5 USDC deposited
  less three transfers and their fees, as Circle counts it too; the
  allowance to the wallet is 5000000. On Arc testnet the Gateway mandate
  has charged 2007700 units, of 3000000 a day and 6000000 in all, and
  0.0889 USDC of gas of its 1 a day and 4 in all, against 0.0306 the four
  operations cost; the allowance to the wallet is down to 900000 units;
  after Circle's burns the account's balance in the wallet there is 93000
  units, the 2.1 USDC deposited less two transfers and their fees, as
  Circle counts it [V the policy's `tokenLimit`, `tokenTotal`, `configs`
  and `total`, the wallet's `availableBalance`, the token's `allowance` and
  Circle's `/v1/balances`, read again at 13:52 UTC, unchanged but for the
  burns]. The fee cap's part of a charge is not given back: the budget is
  whole again when its period turns, and a total counts it for good.

**What Circle's Gateway does with the account's answer.** Circle asks the
account once: when the agent requests a transfer, Circle's service checks
the account's signature (`isValidSignature`) against a recent block, up to
about five minutes old, and from then on signs the burn with its own key
and does not ask the account again [V Circle's documentation of ERC-1271
for Gateway, read on 2026-12-18; the runs above: Circle burned on its own
signature]. So **a revoke or a pause of the mandate does not stop a
transfer Circle has already accepted**: it stops the intents Circle has
not accepted yet. This differs from x402, where USDC asks the account
again at settlement. **Deposits sit in Circle's upgradeable wallet** (an
EIP-1967 proxy with an owner [V its implementation slot and `owner()`,
read on Arc testnet on 2026-12-19]), and come back by a Gateway transfer or
by a withdrawal of the depositor's own that waits about seven days [V the
wallet's `withdrawalDelay()` read on the three test networks on
2026-12-19: 3,024,000 blocks on Base Sepolia, 50,400 on Sepolia, 1,209,600
on Arc testnet; I for the days, from the chains' block times]. Each
transfer's charge, its value and its fee cap, is not given back: the
budget is whole again when the mandate's period turns, and a token's total
counts it for good, as with an order [I: whether an
intent was used cannot be read for good from the source chain, since
Gateway mints on the destination before it burns here].

**What this does not show yet.**

- **More accounts, larger amounts.** Five transfers of 1 USDC each, one
  account, between two chains, on one day.
- **A strict bundler.** On Arc testnet the deposits and the registrations
  went through Arc's bundler, and on Base Sepolia through our gas wallet;
  whether a bundler that holds every rule of ERC-7562 takes a registration,
  whose validation asks the decoder, is not shown by these runs, and no
  ERC-7562 trace of a registration was taken
  ([`FUZZING.md`](FUZZING.md)).
- **Circle's refusal.** No intent the policy did not register, and no
  signature that is not the account's, was put to Circle's API: the CLI
  signs no such intent. That the account's "no" stops a transfer is shown
  against the stand-in of Circle's API only [V
  `gateway_transfers_under_a_mandate`].
- **EURC, forwarding by Circle, and Sepolia**, where no decoder is
  deployed.
- **Circle's timing beyond these five transfers on one day:** a deposit
  counted after about 17 minutes on Base Sepolia and within seconds on Arc
  testnet, an attestation within about 17 seconds of a registration on
  Base Sepolia and 3 on Arc testnet, a burn on the source seconds after a
  mint on Arc testnet and about 20 minutes after one on Base Sepolia.

## Gas in USDC through Circle's paymaster on Arbitrum Sepolia, 2026-12-20

The first account on Arbitrum Sepolia (chain 421614),
[`0x7aB9A3CCB9DA40483454f1E38e1454A618715dA0`](https://sepolia.arbiscan.io/address/0x7aB9A3CCB9DA40483454f1E38e1454A618715dA0),
paid the gas of its agent's swap at Uniswap in USDC through Circle's
paymaster `0x31BE08D380A21fc740883c0BC434FcFc88740b58`. It is the first
time an agent-keys account paid its gas through Circle's paymaster on
Arbitrum Sepolia. It is also the first time the CLI's own `handleOps`, sent
from the gas wallet `0x52370eE170c0E2767B32687166791973a0dE7966`, delivered
an operation through Circle's paymaster on a chain: the earlier run, on
Base Sepolia on 2026-11-27, went through a bundler
([In use](#in-use), "Paymaster"; [V its transaction's sender,
`0x43378de03f621668044cfc798b712a2fc2d991f2`, is not the gas wallet]).
The whole run, with every step, its two mandates and the refusals
rehearsed on a fork, is in
[`DAPPS.md`](DAPPS.md#on-a-chain-the-first-run-on-arbitrum-sepolia-2026-12-20).

| | Base Sepolia, 2026-11-27 | Arbitrum Sepolia, 2026-12-20 |
|---|---|---|
| Delivered by | a bundler | the CLI's own `handleOps`, from the gas wallet |
| The operation | an agent's operation | the agent's swap of 1 USDC for WETH at Uniswap, under a mandate whose native budget is 0, approved on the phone |
| The owner's allowance to the paymaster | 5 USDC | 1 USDC, signed by the first owner key before root went to the phone |
| Paid for gas | 0.006296 USDC, no ETH | 0.033012 USDC, no ETH |
| What the allowance fell by | 0.0139 USDC | 0.110695 USDC |
| Transaction | [`0x3d7ba1d1bbe8d28f836bd7836ce84ebab457075f6a2704e19faf3193576cae70`](https://sepolia.basescan.org/tx/0x3d7ba1d1bbe8d28f836bd7836ce84ebab457075f6a2704e19faf3193576cae70) | [`0x97a25cec9c345c38dd7f7e37105c0fdb1f1aa7dde74ddd5c36d3148f22c81809`](https://sepolia.arbiscan.io/tx/0x97a25cec9c345c38dd7f7e37105c0fdb1f1aa7dde74ddd5c36d3148f22c81809) |

[V, Arbitrum Sepolia: the swap's receipt, read through two nodes after the
run] In validation the paymaster took 110695 USDC-units from the account,
the operation's most cost; in its `postOp` it gave 77683 back and named its
bill, 33012, at its price of 3,000 USDC an ETH, in its
`UserOperationSponsored`. The `UserOperationEvent` names the paymaster and
success. The account's ETH and its deposit at the EntryPoint did not move
in the swap's block, and the paymaster's deposit at the EntryPoint fell by
the operation's `actualGasCost`, 10281221395962 wei. The paymaster's
allowance went from 1000000 to 889305 USDC-units: the unused part came back
as USDC, not as allowance. Every receipt of the run gives `gasUsedForL1` 0:
Arbitrum charged nothing for the parent chain's data that day.

**What it showed of the mandate.** The mandate's native budget is 0, so
every operation of the agent's must name a paymaster, and the phone's
review showed "Budget: 0 ETH" without saying so; it showed neither the
paymaster nor the allowance, both outside the mandate. The paymaster's
33012 USDC-units are not counted against the mandate's USDC limits: the
policy counted the 1 USDC sold and nothing for gas, so 1.033012 USDC left
the account in one operation under a cap of 1 USDC an operation, and only
the owner's allowance bounds the gas
([`ARCHITECTURE.md`](ARCHITECTURE.md#the-policy-is-the-attack-surface)).
Since [#531](https://github.com/postcryptum-research/agent-keys/pull/531) a
mandate names its paymasters, and a token paymaster's bill is charged to
the token's cap, budget and total; the policy deployed on 2026-12-22 holds
it, and no run under it is recorded here yet. The
owner's operations and the account's creation were paid in ETH: the CLI
sends only the agent's operations through a token paymaster, and an
account that does not exist has given no allowance.

## Gas only in USDC for seven days on Base Sepolia, 2026-12-19 to 2026-12-26

An account on Base Sepolia (chain 84532),
[`0x1204128332071656eb2fc339200E5CeF42301Cda`](https://sepolia.basescan.org/address/0x1204128332071656eb2fc339200E5CeF42301Cda),
sent one operation of its agent every two hours for seven days, 85 in
all, and paid the gas of each in USDC through Circle's paymaster
`0x31BE08D380A21fc740883c0BC434FcFc88740b58`. Every slot gave an included
operation, every operation was executed, and the account's ETH did not
move. No person took part in an operation: the agent's key is a TPM 2.0
key on a Linux machine, and the owner's part was one approval before the
run.

| | |
|---|---|
| The account | created on 2026-12-19 by its agent's first operation, [`0x7ce15a0221943731c49e34912d35fdc6ded112977893260b6b2daec6a3ab550a`](https://sepolia.basescan.org/tx/0x7ce15a0221943731c49e34912d35fdc6ded112977893260b6b2daec6a3ab550a), which it paid in ETH: an account that does not exist has given no allowance |
| The agent's key | P-256, in a TPM 2.0: `agent-signer` with its `tpm` backend, built from commit `77d2b35fbfb6e6aaff9e2e31e26d56b075301d38` |
| The mandate | permission `0x74706d31` on the policy instance of 2026-12-18, `0x1fCc37F0227046d939cccb04D7Fb89C1774603B4`: one call, `increment()` of the counter `0x29da894F3E456CAC92b3EC76710524E74411E99f`, with no value, a native budget of 0.005 ETH, until 2027-03-31 00:00 UTC |
| The owner's allowance to the paymaster | 3 USDC, given on 2026-12-19 before the first slot, in [`0xe7df9886ae2ada5c202c14e5d07824cd42773768088221cf6ed1f2c975881229`](https://sepolia.basescan.org/tx/0xe7df9886ae2ada5c202c14e5d07824cd42773768088221cf6ed1f2c975881229) |
| Delivered by | a bundler |
| Operations | 85, one in each of 85 slots 7,200 s apart: the first in block 73711424 at 2026-12-19T07:09:13Z, the last in block 76735419 at 2026-12-26T07:09:12Z |
| Paid for gas | 0.427674 USDC in all and no ETH: 5,030 to 5,061 USDC-units an operation, 5,031 on average, 5,030 in 74 of the 85 |
| What the allowance fell by | 1.037754 USDC, each operation's prefund: what the paymaster gave back came as USDC, not as allowance |

[V, each operation's receipt read from the chain again after the run, on
2026-12-26 at 07:47 UTC, through one public node; a read that timed out
was repeated]

- **Who paid.** In all 85 the EntryPoint's `UserOperationEvent` names the
  account as the sender and Circle's paymaster as the paymaster, with
  success: the transaction succeeded and the operation's call did not
  revert.
- **What it cost.** The USDC the paymaster took from the account in
  validation, less what it sent back in its `postOp`, summed over the 85.
- **No ETH.** The account's ETH balance and its deposit at the EntryPoint
  are the same in the block before each operation and in its own block,
  and the same in the block before the first operation and in the block of
  the last.
- **Nothing else in between.** The sequence of the permission's nonce went
  from 1 to 86 and the root's did not move: the 85 are all the operations
  the account sent in those seven days, the agent's or the owner's.
- **The mandate's native budget was not charged.** It reads 8280651692640
  wei spent, charged for the operation that created the account, before
  the run and after it [V `permission show --check`, on 2026-12-19 and on
  2026-12-26 at 07:11 UTC]. The allowance reads 1962246 USDC-units after
  the run, 3000000 less the 1037754 above [V the same minute].

**What the run met.** The bundler and the paymaster took every operation
they were given. The public node the agent reads through did not answer
four times. Twice that was before signing (slots 63 and 77): the slot's
operation went out at the next attempt and was included 11 min 30 s and
11 min 58 s into its slot, where the other 83 were included within two
minutes. Twice
it was the run's own reading of the balances after an inclusion (slots 54
and 55), which the reading above repeated. The base fee stayed under the
run's own limit of 0.05 gwei at every slot, so none waited for a fee.

**What bounded the gas.** The account's mandate is on the instance of
2026-12-18, deployed before a mandate could name its paymasters
([#531](https://github.com/postcryptum-research/agent-keys/pull/531)): the
owner's allowance of 3 USDC was all the paymaster could take, outside the
mandate's limits, and the mandate's native budget bounded nothing here.
The account stayed on that instance for the seven days, which is why the
moves of [2026-12-22](REDEPLOY.md#moving-permissions-to-the-policy-of-2026-12-22)
and of [2026-12-24](REDEPLOY.md#moving-accounts-to-the-instances-of-2026-12-24)
left it where it was.
On the instances since 2026-12-22 a token paymaster's bill is charged to
the token's limits; no run of this length under them is recorded here.
After the run, on 2026-12-26, its owner moved the account to the instances
of 2026-12-24, under a mandate that names this paymaster and limits its
USDC, and the agent sent one operation under it: the paymaster billed 6215
units of USDC, and the mandate counted 22989, the most that operation
could cost
([`REDEPLOY.md`](REDEPLOY.md#moving-two-accounts-on-base-sepolia-2026-12-26)).

**What it does not show.** One account, one kind of call that moves no
value, one test network, and a bundler and a paymaster that answered every
time: it says nothing of what an agent does when either is down, nor of a
week on a chain whose fee swings. The readings went through one node.

| Slot | Its block's time | Block | Transaction | USDC-units for gas |
|---|---|---|---|---|
| 0 | 2026-12-19T07:09:13Z | 73711424 | [`0xf1ef323723853bfdb85efbd3a45088ca386896755b202e92be9e07db57b8497f`](https://sepolia.basescan.org/tx/0xf1ef323723853bfdb85efbd3a45088ca386896755b202e92be9e07db57b8497f) | 5032 |
| 1 | 2026-12-19T09:09:11Z | 73747413 | [`0x8eaee61c227bd8d387b2557de95d39ffd6ef9ada96cd9c4577491cd5cffa1a68`](https://sepolia.basescan.org/tx/0x8eaee61c227bd8d387b2557de95d39ffd6ef9ada96cd9c4577491cd5cffa1a68) | 5030 |
| 2 | 2026-12-19T11:09:11Z | 73783414 | [`0x71d4e819ad849e6340bb1be6f0a3c7c89bdbb01708066662ca5d9818966c6161`](https://sepolia.basescan.org/tx/0x71d4e819ad849e6340bb1be6f0a3c7c89bdbb01708066662ca5d9818966c6161) | 5030 |
| 3 | 2026-12-19T13:09:12Z | 73819416 | [`0xf8e6e54b41b091551940e5c3275fa7e58b3b1bf4c02ad12932ab2fceb33154b8`](https://sepolia.basescan.org/tx/0xf8e6e54b41b091551940e5c3275fa7e58b3b1bf4c02ad12932ab2fceb33154b8) | 5030 |
| 4 | 2026-12-19T15:09:12Z | 73855416 | [`0x0dfe8e4e2388dea4735ae8892ec82a92430c71b1df593e072e807541e7bfe085`](https://sepolia.basescan.org/tx/0x0dfe8e4e2388dea4735ae8892ec82a92430c71b1df593e072e807541e7bfe085) | 5030 |
| 5 | 2026-12-19T17:09:12Z | 73891416 | [`0x91cc1c1a27397e8bc85e390b89be3353b23b82b8ec963f1056b4c04e855887e9`](https://sepolia.basescan.org/tx/0x91cc1c1a27397e8bc85e390b89be3353b23b82b8ec963f1056b4c04e855887e9) | 5030 |
| 6 | 2026-12-19T19:09:12Z | 73927416 | [`0x70b39d2a71586e5750b0ed158f60870b3130d5d51c4d8c9fac5e49f0793164b2`](https://sepolia.basescan.org/tx/0x70b39d2a71586e5750b0ed158f60870b3130d5d51c4d8c9fac5e49f0793164b2) | 5030 |
| 7 | 2026-12-19T21:09:12Z | 73963416 | [`0xf891f81316a8bb3c5381a596279e98eca7e08a7f41fb9a2a2881a0f9d0d0df8a`](https://sepolia.basescan.org/tx/0xf891f81316a8bb3c5381a596279e98eca7e08a7f41fb9a2a2881a0f9d0d0df8a) | 5030 |
| 8 | 2026-12-19T23:09:11Z | 73999412 | [`0xe3460395ed4547c2d44517447754f0e7fe5c9bded038147f4e01124998a80797`](https://sepolia.basescan.org/tx/0xe3460395ed4547c2d44517447754f0e7fe5c9bded038147f4e01124998a80797) | 5030 |
| 9 | 2026-12-20T01:09:12Z | 74035416 | [`0x30630b2516a2ded50c6fcd2088b1fdfdcae5c003a741ac8be548093521f9e925`](https://sepolia.basescan.org/tx/0x30630b2516a2ded50c6fcd2088b1fdfdcae5c003a741ac8be548093521f9e925) | 5030 |
| 10 | 2026-12-20T03:09:11Z | 74071414 | [`0x9b08e87238ee60c59a13b640c9c42f966dab4df6840c9de7f34f7db5a022a7a8`](https://sepolia.basescan.org/tx/0x9b08e87238ee60c59a13b640c9c42f966dab4df6840c9de7f34f7db5a022a7a8) | 5030 |
| 11 | 2026-12-20T05:09:11Z | 74107412 | [`0x6353c2577dfd202d5ea268c0e97d98b789749a4c8f32db96b9deb35adc7ad66b`](https://sepolia.basescan.org/tx/0x6353c2577dfd202d5ea268c0e97d98b789749a4c8f32db96b9deb35adc7ad66b) | 5030 |
| 12 | 2026-12-20T07:09:11Z | 74143414 | [`0x7595909512c73ab5b8faaf15e1e5ebe85b479419648705c339dce9250ff8a800`](https://sepolia.basescan.org/tx/0x7595909512c73ab5b8faaf15e1e5ebe85b479419648705c339dce9250ff8a800) | 5052 |
| 13 | 2026-12-20T09:09:12Z | 74179417 | [`0xd23f68451792fb795ba1cbf74d4bcd714bdca4cb5be01b9465b87aa52bf0de4f`](https://sepolia.basescan.org/tx/0xd23f68451792fb795ba1cbf74d4bcd714bdca4cb5be01b9465b87aa52bf0de4f) | 5030 |
| 14 | 2026-12-20T11:09:11Z | 74215412 | [`0xbd1cc915c2276c46cade7a214733765a332422ce31b83c84b1ad1cc71caf3d25`](https://sepolia.basescan.org/tx/0xbd1cc915c2276c46cade7a214733765a332422ce31b83c84b1ad1cc71caf3d25) | 5030 |
| 15 | 2026-12-20T13:09:11Z | 74251412 | [`0xd84ca561b86661c628e16f76d8a45b202eda248fee97f6395d4cdc4baf03da9c`](https://sepolia.basescan.org/tx/0xd84ca561b86661c628e16f76d8a45b202eda248fee97f6395d4cdc4baf03da9c) | 5030 |
| 16 | 2026-12-20T15:09:11Z | 74287413 | [`0x9f46523a15f3087edbb5e1534f260d1e6bb885adbdd130694f154dec3e3fe70e`](https://sepolia.basescan.org/tx/0x9f46523a15f3087edbb5e1534f260d1e6bb885adbdd130694f154dec3e3fe70e) | 5030 |
| 17 | 2026-12-20T17:09:11Z | 74323413 | [`0xdcd99fc1c0a62f1830867c20a91ec8da83be46c5a10ffe13e3473b01f34bc27d`](https://sepolia.basescan.org/tx/0xdcd99fc1c0a62f1830867c20a91ec8da83be46c5a10ffe13e3473b01f34bc27d) | 5030 |
| 18 | 2026-12-20T19:09:11Z | 74359414 | [`0xdb142a0d7ea2e337dc6a4ab727a742942512c3ccb2007209b1a1550a08df9841`](https://sepolia.basescan.org/tx/0xdb142a0d7ea2e337dc6a4ab727a742942512c3ccb2007209b1a1550a08df9841) | 5030 |
| 19 | 2026-12-20T21:09:12Z | 74395416 | [`0x23ba45353f29adfc29c24b1dcc8e9d8b61da96454e568f5759d1bd97b8319677`](https://sepolia.basescan.org/tx/0x23ba45353f29adfc29c24b1dcc8e9d8b61da96454e568f5759d1bd97b8319677) | 5030 |
| 20 | 2026-12-20T23:09:11Z | 74431413 | [`0xf005e3bab40da07b46111c90def71d6d91cc67fa47c375117ee68cd0371a3913`](https://sepolia.basescan.org/tx/0xf005e3bab40da07b46111c90def71d6d91cc67fa47c375117ee68cd0371a3913) | 5030 |
| 21 | 2026-12-21T01:09:11Z | 74467413 | [`0x045224b1d9159b3a305dbad8cf68ef0b435af46153bf41786ba38c00d8e82ced`](https://sepolia.basescan.org/tx/0x045224b1d9159b3a305dbad8cf68ef0b435af46153bf41786ba38c00d8e82ced) | 5030 |
| 22 | 2026-12-21T03:09:11Z | 74503414 | [`0xbc117576f9073ed7618ae2b13d5c33e8c0c7c1bdfcc14cc2d4dc980e2d53e688`](https://sepolia.basescan.org/tx/0xbc117576f9073ed7618ae2b13d5c33e8c0c7c1bdfcc14cc2d4dc980e2d53e688) | 5030 |
| 23 | 2026-12-21T05:09:11Z | 74539415 | [`0x8adbb343a28e537d60bb22be1fd9427cd95d0ad6929f08d3409c29ec1c99b6d6`](https://sepolia.basescan.org/tx/0x8adbb343a28e537d60bb22be1fd9427cd95d0ad6929f08d3409c29ec1c99b6d6) | 5030 |
| 24 | 2026-12-21T07:09:12Z | 74575417 | [`0x2ae4c7ab24e072de4ce44b76225d84a07f841bb76010b67b687b136799c64a36`](https://sepolia.basescan.org/tx/0x2ae4c7ab24e072de4ce44b76225d84a07f841bb76010b67b687b136799c64a36) | 5030 |
| 25 | 2026-12-21T09:09:11Z | 74611414 | [`0xd9f9168c3c8762227defa1eab3b674a3587a94f0468ffb34d4e6f31d2a4f20cd`](https://sepolia.basescan.org/tx/0xd9f9168c3c8762227defa1eab3b674a3587a94f0468ffb34d4e6f31d2a4f20cd) | 5030 |
| 26 | 2026-12-21T11:09:22Z | 74647466 | [`0x06c7de85ea81d7414775b2b34d1b26f6a8e3544a2c9e131bf2a8c219860257d4`](https://sepolia.basescan.org/tx/0x06c7de85ea81d7414775b2b34d1b26f6a8e3544a2c9e131bf2a8c219860257d4) | 5030 |
| 27 | 2026-12-21T13:09:12Z | 74683416 | [`0xcc02e1f8c87ba60e856f53dff108896a05887d3e551e4755587c23614802ac16`](https://sepolia.basescan.org/tx/0xcc02e1f8c87ba60e856f53dff108896a05887d3e551e4755587c23614802ac16) | 5030 |
| 28 | 2026-12-21T15:09:11Z | 74719412 | [`0x0cae4502c2a39d71a7d44c8cfbbe2cfe4c7cd39c7b01e1de6872756d63a95e81`](https://sepolia.basescan.org/tx/0x0cae4502c2a39d71a7d44c8cfbbe2cfe4c7cd39c7b01e1de6872756d63a95e81) | 5030 |
| 29 | 2026-12-21T17:09:11Z | 74755412 | [`0x7c126c520f7d7feb829846e427661409fe693ab0d9262557a5c62317d121cd25`](https://sepolia.basescan.org/tx/0x7c126c520f7d7feb829846e427661409fe693ab0d9262557a5c62317d121cd25) | 5030 |
| 30 | 2026-12-21T19:09:11Z | 74791413 | [`0x4296175914c9d59a42cb3e1082702f5b3e45b2d05c85865a6f6f69605575e7cc`](https://sepolia.basescan.org/tx/0x4296175914c9d59a42cb3e1082702f5b3e45b2d05c85865a6f6f69605575e7cc) | 5030 |
| 31 | 2026-12-21T21:09:12Z | 74827416 | [`0x8529b53be808aca314a2253e4adeed946fcd70d6e969997144f805667ed446f9`](https://sepolia.basescan.org/tx/0x8529b53be808aca314a2253e4adeed946fcd70d6e969997144f805667ed446f9) | 5030 |
| 32 | 2026-12-21T23:09:11Z | 74863413 | [`0x93c1a869c143a8331395eb41b90184231b5560eeae7384a034c78df87b48f8bd`](https://sepolia.basescan.org/tx/0x93c1a869c143a8331395eb41b90184231b5560eeae7384a034c78df87b48f8bd) | 5030 |
| 33 | 2026-12-22T01:09:11Z | 74899415 | [`0x95769c75afd454752a2c3d093ebf156f7a0c4f2978a71b4950f9837b6f58fed9`](https://sepolia.basescan.org/tx/0x95769c75afd454752a2c3d093ebf156f7a0c4f2978a71b4950f9837b6f58fed9) | 5030 |
| 34 | 2026-12-22T03:09:11Z | 74935414 | [`0x35a2347419a05e5d7320e45d631941fa2037393acdf58d97886c288fa40b4ed9`](https://sepolia.basescan.org/tx/0x35a2347419a05e5d7320e45d631941fa2037393acdf58d97886c288fa40b4ed9) | 5030 |
| 35 | 2026-12-22T05:09:11Z | 74971412 | [`0x71723aa7cb1277be46bdf021672577d83c9460c0c8208561a3e3fa366ec3ab6e`](https://sepolia.basescan.org/tx/0x71723aa7cb1277be46bdf021672577d83c9460c0c8208561a3e3fa366ec3ab6e) | 5030 |
| 36 | 2026-12-22T07:09:11Z | 75007415 | [`0x018b3e161082d18efdcbe447c84f5448666e547892f0bcb91173966b9fae9c92`](https://sepolia.basescan.org/tx/0x018b3e161082d18efdcbe447c84f5448666e547892f0bcb91173966b9fae9c92) | 5030 |
| 37 | 2026-12-22T09:09:11Z | 75043413 | [`0xfce8441402d11e041ab3988a9a687c68cca58b7e790d3edf43c90bdb24616bf5`](https://sepolia.basescan.org/tx/0xfce8441402d11e041ab3988a9a687c68cca58b7e790d3edf43c90bdb24616bf5) | 5030 |
| 38 | 2026-12-22T11:09:12Z | 75079416 | [`0x7885db6ec1c4853ecc101b0228854dcf4c86c47fe1287f3c459af89f5e4a86aa`](https://sepolia.basescan.org/tx/0x7885db6ec1c4853ecc101b0228854dcf4c86c47fe1287f3c459af89f5e4a86aa) | 5030 |
| 39 | 2026-12-22T13:09:15Z | 75115433 | [`0xb93938f33b5290b1d6e250c6a7f25b6385914a6f29f5080d4921341e8f250fca`](https://sepolia.basescan.org/tx/0xb93938f33b5290b1d6e250c6a7f25b6385914a6f29f5080d4921341e8f250fca) | 5030 |
| 40 | 2026-12-22T15:09:14Z | 75151429 | [`0xcbfd47941afe0f244f21fef96bec546cdabada51ca7583682e54a7c27e910ec7`](https://sepolia.basescan.org/tx/0xcbfd47941afe0f244f21fef96bec546cdabada51ca7583682e54a7c27e910ec7) | 5030 |
| 41 | 2026-12-22T17:10:14Z | 75187729 | [`0x44726ed5dfa6ccc62c045bfd77f6d71018c32d2ad19f048be7f2fc93f61d173f`](https://sepolia.basescan.org/tx/0x44726ed5dfa6ccc62c045bfd77f6d71018c32d2ad19f048be7f2fc93f61d173f) | 5030 |
| 42 | 2026-12-22T19:09:14Z | 75223426 | [`0x16c4cf5c423a71ba00b3571eaf307d48cfada01f798bbbf322cc0776df362bfa`](https://sepolia.basescan.org/tx/0x16c4cf5c423a71ba00b3571eaf307d48cfada01f798bbbf322cc0776df362bfa) | 5030 |
| 43 | 2026-12-22T21:09:47Z | 75259595 | [`0x55529d533a6c68c9c97f98bcc459eadd92cd5e6377630bccb070301625e18d9f`](https://sepolia.basescan.org/tx/0x55529d533a6c68c9c97f98bcc459eadd92cd5e6377630bccb070301625e18d9f) | 5030 |
| 44 | 2026-12-22T23:09:12Z | 75295419 | [`0xd21a75fc7e5bec284d3090418bcffd22585b81a053751dd6d098ca28999b8a3a`](https://sepolia.basescan.org/tx/0xd21a75fc7e5bec284d3090418bcffd22585b81a053751dd6d098ca28999b8a3a) | 5030 |
| 45 | 2026-12-23T01:09:42Z | 75331567 | [`0xbeaff5fb245b4e0948a9ff1897085ea775dd45967fd6f3727fdc4543a26ac8ae`](https://sepolia.basescan.org/tx/0xbeaff5fb245b4e0948a9ff1897085ea775dd45967fd6f3727fdc4543a26ac8ae) | 5030 |
| 46 | 2026-12-23T03:09:41Z | 75367565 | [`0xfb0c34ed807da1b474d889893cae99f3acd995a89d4e3953249aeb4415f6555a`](https://sepolia.basescan.org/tx/0xfb0c34ed807da1b474d889893cae99f3acd995a89d4e3953249aeb4415f6555a) | 5061 |
| 47 | 2026-12-23T05:09:11Z | 75403415 | [`0x816db13f1605055c7d1a32fee2a6777f8ac1b6cc78dbb539a24c13ab84565ba2`](https://sepolia.basescan.org/tx/0x816db13f1605055c7d1a32fee2a6777f8ac1b6cc78dbb539a24c13ab84565ba2) | 5041 |
| 48 | 2026-12-23T07:09:12Z | 75439418 | [`0x1225c82b8ba356d2e75f3590c54127457d37567f943e69b9adc88b1d2e191994`](https://sepolia.basescan.org/tx/0x1225c82b8ba356d2e75f3590c54127457d37567f943e69b9adc88b1d2e191994) | 5030 |
| 49 | 2026-12-23T09:10:14Z | 75475729 | [`0x093a0ee199d1803b08a85584cee6b7e59486ae123f666e5e829bda0ed443b431`](https://sepolia.basescan.org/tx/0x093a0ee199d1803b08a85584cee6b7e59486ae123f666e5e829bda0ed443b431) | 5030 |
| 50 | 2026-12-23T11:10:13Z | 75511723 | [`0x1762c5bb5314ac8b8d785ac1a762416bd3f9b3124961b65f048e50cb8bb7914c`](https://sepolia.basescan.org/tx/0x1762c5bb5314ac8b8d785ac1a762416bd3f9b3124961b65f048e50cb8bb7914c) | 5030 |
| 51 | 2026-12-23T13:10:12Z | 75547720 | [`0x2e1dbbed98255550efac546f0a72dfe6404e82b7e9b81b5bd9b9e0d4ca6b3b0a`](https://sepolia.basescan.org/tx/0x2e1dbbed98255550efac546f0a72dfe6404e82b7e9b81b5bd9b9e0d4ca6b3b0a) | 5030 |
| 52 | 2026-12-23T15:09:13Z | 75583422 | [`0xe65d1971f1e92abd0c0341c17d437c90d71f9ff58ef51fbab541a0c95aaa7de3`](https://sepolia.basescan.org/tx/0xe65d1971f1e92abd0c0341c17d437c90d71f9ff58ef51fbab541a0c95aaa7de3) | 5030 |
| 53 | 2026-12-23T17:09:12Z | 75619417 | [`0x3c60fc34820d43ebf77b6a00e906e645eb759986c2c8693e6a7022caf35b9619`](https://sepolia.basescan.org/tx/0x3c60fc34820d43ebf77b6a00e906e645eb759986c2c8693e6a7022caf35b9619) | 5030 |
| 54 | 2026-12-23T19:09:41Z | 75655565 | [`0xc4924a2afdc7d73b4b69c4c6187de5999fc6aae6d3d5f1c910c9d0114bc8738b`](https://sepolia.basescan.org/tx/0xc4924a2afdc7d73b4b69c4c6187de5999fc6aae6d3d5f1c910c9d0114bc8738b) | 5030 |
| 55 | 2026-12-23T21:10:43Z | 75691871 | [`0xf0be0e6e7a274bda89511c326d37c5a277840a2fd588618292f6873d3ff8ae93`](https://sepolia.basescan.org/tx/0xf0be0e6e7a274bda89511c326d37c5a277840a2fd588618292f6873d3ff8ae93) | 5030 |
| 56 | 2026-12-23T23:09:42Z | 75727568 | [`0xaf4f2de6643d677b853f46c0cba0ec51d9cec8fc2700cd9312f5aec6b73b8f07`](https://sepolia.basescan.org/tx/0xaf4f2de6643d677b853f46c0cba0ec51d9cec8fc2700cd9312f5aec6b73b8f07) | 5030 |
| 57 | 2026-12-24T01:09:42Z | 75763569 | [`0x98930196ef04bc3af53c2f852cb695aa4617c1772e7826721d4f57c2437e4658`](https://sepolia.basescan.org/tx/0x98930196ef04bc3af53c2f852cb695aa4617c1772e7826721d4f57c2437e4658) | 5030 |
| 58 | 2026-12-24T03:10:12Z | 75799719 | [`0x7ec49e3d313d65bdddc7ff120e930a5efcb2ca1db79d30f4d430c803c29537d7`](https://sepolia.basescan.org/tx/0x7ec49e3d313d65bdddc7ff120e930a5efcb2ca1db79d30f4d430c803c29537d7) | 5030 |
| 59 | 2026-12-24T05:09:42Z | 75835568 | [`0xf3adf67be72fb3646893e05ded405a4e0f1fc5fbc1ebd41ad0dbf154dc963e28`](https://sepolia.basescan.org/tx/0xf3adf67be72fb3646893e05ded405a4e0f1fc5fbc1ebd41ad0dbf154dc963e28) | 5032 |
| 60 | 2026-12-24T07:09:42Z | 75871568 | [`0x3dbc316416f6232f164349f75c411f5410a9fc6be601d9a97bad404576ff4901`](https://sepolia.basescan.org/tx/0x3dbc316416f6232f164349f75c411f5410a9fc6be601d9a97bad404576ff4901) | 5030 |
| 61 | 2026-12-24T09:10:12Z | 75907720 | [`0xcc43546adabbbc2d001e89878d29521ff703ef2f6232981f892376c7ca85a392`](https://sepolia.basescan.org/tx/0xcc43546adabbbc2d001e89878d29521ff703ef2f6232981f892376c7ca85a392) | 5030 |
| 62 | 2026-12-24T11:09:42Z | 75943570 | [`0xf44e0c404006b589d7c8800389c8ccf6982d924a4f70466de603fa1399e75b82`](https://sepolia.basescan.org/tx/0xf44e0c404006b589d7c8800389c8ccf6982d924a4f70466de603fa1399e75b82) | 5030 |
| 63 | 2026-12-24T13:20:32Z | 75982819 | [`0x7c321c5a6490100c07aa48c955645a96496ed4491965b6967e1f1365a05e0d1e`](https://sepolia.basescan.org/tx/0x7c321c5a6490100c07aa48c955645a96496ed4491965b6967e1f1365a05e0d1e) | 5030 |
| 64 | 2026-12-24T15:09:43Z | 76015574 | [`0xa441e022b049e864b9237c2edff0eb160b5def432ede315f74db8584b0979708`](https://sepolia.basescan.org/tx/0xa441e022b049e864b9237c2edff0eb160b5def432ede315f74db8584b0979708) | 5031 |
| 65 | 2026-12-24T17:09:15Z | 76051433 | [`0x72f0c7b7650e8657200d6377ab9fdea65fa0c714175ca299773ced535775d9b5`](https://sepolia.basescan.org/tx/0x72f0c7b7650e8657200d6377ab9fdea65fa0c714175ca299773ced535775d9b5) | 5057 |
| 66 | 2026-12-24T19:09:43Z | 76087572 | [`0xb3dc0e0ef36a3f238c2ecbaacd6dcbc1b7e001f70421e03ddfe3d847ebf3a98e`](https://sepolia.basescan.org/tx/0xb3dc0e0ef36a3f238c2ecbaacd6dcbc1b7e001f70421e03ddfe3d847ebf3a98e) | 5030 |
| 67 | 2026-12-24T21:10:13Z | 76123722 | [`0x21ecf4837c5a8412f7093a54af901003129a3daa60a3d876e3ca36839f8e5d02`](https://sepolia.basescan.org/tx/0x21ecf4837c5a8412f7093a54af901003129a3daa60a3d876e3ca36839f8e5d02) | 5030 |
| 68 | 2026-12-24T23:09:42Z | 76159568 | [`0x4bf3b9cd7e350353702039839356b0930b7c6f7170a5928acaa60e75a027a8f7`](https://sepolia.basescan.org/tx/0x4bf3b9cd7e350353702039839356b0930b7c6f7170a5928acaa60e75a027a8f7) | 5030 |
| 69 | 2026-12-25T01:09:42Z | 76195567 | [`0xc1c72e0cd188f36320b66e23c6e59ea8ba76cae0022df79eab8bf6bf8d1ca252`](https://sepolia.basescan.org/tx/0xc1c72e0cd188f36320b66e23c6e59ea8ba76cae0022df79eab8bf6bf8d1ca252) | 5030 |
| 70 | 2026-12-25T03:09:11Z | 76231414 | [`0x9f5680535fb9d6fc74aafad9c46aac5f5b48d2075d0eb35f6e7c6e8e5e2cef57`](https://sepolia.basescan.org/tx/0x9f5680535fb9d6fc74aafad9c46aac5f5b48d2075d0eb35f6e7c6e8e5e2cef57) | 5048 |
| 71 | 2026-12-25T05:09:12Z | 76267417 | [`0xc5386ee42f26e074e66390628c0fe183b9b6c56cf43e7f56c12b8f0eef5781c5`](https://sepolia.basescan.org/tx/0xc5386ee42f26e074e66390628c0fe183b9b6c56cf43e7f56c12b8f0eef5781c5) | 5037 |
| 72 | 2026-12-25T07:10:12Z | 76303719 | [`0xbe12b770aacff81d93f887fd3b3de1b446ff1dc9217540b5ac09b336960f0565`](https://sepolia.basescan.org/tx/0xbe12b770aacff81d93f887fd3b3de1b446ff1dc9217540b5ac09b336960f0565) | 5030 |
| 73 | 2026-12-25T09:09:12Z | 76339416 | [`0x8abcbd100801ca2858e9e255511fa1caad3c7dfebdfb0de5406ab9c0d1263811`](https://sepolia.basescan.org/tx/0x8abcbd100801ca2858e9e255511fa1caad3c7dfebdfb0de5406ab9c0d1263811) | 5030 |
| 74 | 2026-12-25T11:10:44Z | 76375880 | [`0xd04853568e2d594afdc0f8811bcae0aa94417241f3de530215cf7728bc6219f2`](https://sepolia.basescan.org/tx/0xd04853568e2d594afdc0f8811bcae0aa94417241f3de530215cf7728bc6219f2) | 5030 |
| 75 | 2026-12-25T13:10:13Z | 76411724 | [`0x090b297a1d59c488dbbe11b874c8cfd0fb7013f89026fa354d49625cc117ca85`](https://sepolia.basescan.org/tx/0x090b297a1d59c488dbbe11b874c8cfd0fb7013f89026fa354d49625cc117ca85) | 5030 |
| 76 | 2026-12-25T15:09:16Z | 76447437 | [`0x93fd316d2c43de79b75a7aff3acb2e47365bcad390faf1b534c4b1afcd61b3f8`](https://sepolia.basescan.org/tx/0x93fd316d2c43de79b75a7aff3acb2e47365bcad390faf1b534c4b1afcd61b3f8) | 5030 |
| 77 | 2026-12-25T17:21:00Z | 76486956 | [`0x75bdb296b1eb433777310e4b3e2d3cc5635af0a25eb534eb5e106e516947ecac`](https://sepolia.basescan.org/tx/0x75bdb296b1eb433777310e4b3e2d3cc5635af0a25eb534eb5e106e516947ecac) | 5030 |
| 78 | 2026-12-25T19:09:14Z | 76519429 | [`0x2695b67f4378a7ff06e3ef0ad98f9455ed9c6ca33b872b4b0606ac3e885a361f`](https://sepolia.basescan.org/tx/0x2695b67f4378a7ff06e3ef0ad98f9455ed9c6ca33b872b4b0606ac3e885a361f) | 5030 |
| 79 | 2026-12-25T21:09:43Z | 76555571 | [`0xa4275241748e48840e6a256cddadbd9c0bc2cdb56554cf2763ebfe1ee6f12482`](https://sepolia.basescan.org/tx/0xa4275241748e48840e6a256cddadbd9c0bc2cdb56554cf2763ebfe1ee6f12482) | 5030 |
| 80 | 2026-12-25T23:09:12Z | 76591417 | [`0xb9976a1445cb0392d7d922112953cf908254c6c08bca3ffd800dd41224b5af93`](https://sepolia.basescan.org/tx/0xb9976a1445cb0392d7d922112953cf908254c6c08bca3ffd800dd41224b5af93) | 5030 |
| 81 | 2026-12-26T01:09:11Z | 76627413 | [`0x1592056b1ed6d626c28bc7c2dd8d8939fbb43cd282c585ae2b48f08a823d9599`](https://sepolia.basescan.org/tx/0x1592056b1ed6d626c28bc7c2dd8d8939fbb43cd282c585ae2b48f08a823d9599) | 5030 |
| 82 | 2026-12-26T03:09:42Z | 76663566 | [`0x6acd3a8aadae894c8a3eb8b23cf18eda4ee23b375739e52e9f0e16f25191007b`](https://sepolia.basescan.org/tx/0x6acd3a8aadae894c8a3eb8b23cf18eda4ee23b375739e52e9f0e16f25191007b) | 5032 |
| 83 | 2026-12-26T05:09:12Z | 76699418 | [`0x6b45b1358da1531f449b7aee75244635b98cfda664a342b32c99a8a4acaa15b6`](https://sepolia.basescan.org/tx/0x6b45b1358da1531f449b7aee75244635b98cfda664a342b32c99a8a4acaa15b6) | 5030 |
| 84 | 2026-12-26T07:09:12Z | 76735419 | [`0xbdaa6f625e3d3d2e1e5950c325234ab279e1d5e9d149adf3533a8922ad311648`](https://sepolia.basescan.org/tx/0xbdaa6f625e3d3d2e1e5950c325234ab279e1d5e9d149adf3533a8922ad311648) | 5031 |


## Could be added

| Product | How it would fit | What it takes |
|---|---|---|
| **StableFX** | USDC against EURC on Arc: a venue with a decoder of its own, like an order book's. What a taker signs is a Permit2 transfer with the trade as its witness (the two tokens, both amounts, the fee, the deadline, the recipient): each a field a decoder can hold | admission (it is a permissioned platform for vetted institutions), and a change on Circle's side: its [technical guide](https://developers.circle.com/stablefx/concepts/technical-guide) says "Trade and funding signatures must come from an externally owned account (EOA). Smart contract wallets (EIP-1271) are not supported" [V read 2026-12-17]. The code behind its escrow on Arc testnet ([`0xd68256f4D69C6BbEcB873D8588AE0Dc6B8E22E10`](https://explorer.testnet.arc.io/address/0xd68256f4D69C6BbEcB873D8588AE0Dc6B8E22E10), a proxy to [`0xa9fF42a8Bd70E73012AE4777Ad0d192F72021958`](https://explorer.testnet.arc.io/address/0xa9fF42a8Bd70E73012AE4777Ad0d192F72021958)) holds no `isValidSignature` selector, while Permit2 there does [V the code of both, read 2026-12-17]. So an agent-keys account cannot be a taker until that changes, and nothing is built before it |
| **App Kits beyond the bridge** | Swap, Earn and Unified Balance (Gateway) ask the signer for typed data: permits, ERC-3009 authorizations, burn intents | the agent's key signs no general typed data ([`ERC1271.md`](ERC1271.md)): each needs a registration under the mandate of its own, as x402's authorizations have; the adapter refuses typed data at dispatch. The kit's own bridge contract as a venue would need a rules decoder for its `bridgeWithPreapproval` and the owner's allowance to that upgradeable contract. Not started |

**Each product is a module of a mandate.** CCTP's rules and a venue's
decoder are contracts of their own, which a mandate pins by address and
code hash. The policy is divided so that it stays as it is when one is
added ([#251](https://github.com/postcryptum-research/agent-keys/issues/251),
deployed on 2026-11-28, [`ARCHITECTURE.md`](ARCHITECTURE.md#the-policy-on-chain-in-parts)):
a product added later is a new module that owners pin, as Gateway's
decoder was on 2026-12-19 and StableFX's would be; only the mandates that use a module pay the gas of reading it; and a
guardian the owner names can pause one module of a mandate, CCTP's rules
say, while the rest goes on [V run on Arc testnet on 2026-11-28, below].

Not in scope: Circle's wallets (this project is another way to hold an
agent's key: in the device's own chip, with the limits on the chain),
Circle Contracts and Circle Mint.

## What this page does not show

- **No mainnet and no audit.** Every address above is on a test network.
- **One run of each, two of Circle's paymaster and one of 85 operations
  over seven days, three of CCTP into Arc, five of Gateway, ten x402
  payments to one listed service.** The transactions are single runs with
  small amounts.
- **Circle's side is read, not tested by us beyond what is stated.** Where
  a row cites Circle's documentation, the claim is theirs [I] until a run
  here confirms it.
