# Deployed contracts

agent-keys runs on test networks only and has had no external audit
([`docs/FAQ.md`](FAQ.md#is-it-audited)). This page lists where its contracts
are deployed, chain by chain, with every earlier instance that is still
recorded. How a redeploy is done and recorded: [`docs/REDEPLOY.md`](REDEPLOY.md).

**An account set up before 2027-01-01 still uses instances this page lists
as earlier ones, unless its owner has moved it since.** A permission keeps
its policy and signer, and an account its root validator and its recovery
validator, until the owner moves them (`REDEPLOY.md`, "After: the owner's
steps"). Until then the phone names those instances as superseded and reads
no mandate on them, and a config written before that date names them too.
An account set up or moved between 2026-12-31 and 2027-01-01, and not moved
since, has its mandates on the `AgentPolicy` of 2026-12-31,
`0x21DD7663E60edbf40d8EE6C7c0f77F821F8174f3`, and a recovery key that takes
over at once on the `P256RecoveryValidator` of that day,
`0x0fe27896f355Ff1116e0D4861C6fB94746AA14C4`; what the two do not hold is
[below](#the-instances-of-2026-12-31-that-it-replaced). Its root's
`P256Validator`, its `P256Signer` and a recovery validator behind a delay are
the current ones. A rotation off that policy to the current one carries the
spent amounts and what each total was charged.
An account set up or moved between 2026-12-24 and 2026-12-31, and not moved
since, is on the instances of that day:
its keys on `P256Validator` `0xcF7EC314c43E801c358e6e9F23Af183740aDF26e`,
`P256RecoveryValidator` `0x44fA0e3F00Cca36cb81fB66bb5941528a44A49c4`
or `TimelockedP256RecoveryValidator`
`0x3c7DcC103baEeaeBC43b648dB0484f0aC7D88860`, and `P256Signer`
`0x45bEDc30Fa5096c71A989006aB96d3268974538F`, which have the source of the
current ones, and its mandates on `AgentPolicy`
`0x6C7D35414A2A3Fa1e7C3aa2AeB8f060bed52FF37`, which holds them as before; what that
instance does not hold is [below](#the-instance-of-2026-12-24-that-it-replaced). A
rotation off it to the current one carries the spent amounts and what each
total was charged.
For an account set up between 2026-11-25 and 2026-12-24, and not moved since,
these are the three modules that
hold its keys, `P256Validator` `0x9b6f7A83e10F3360af6B34F672c0AC5295f72d63`,
`P256RecoveryValidator` `0xb7a06e6c7B5cC9852578EF89f38d161C31218047` and
`P256Signer` `0xd88d25Ca3e042A28893781935756ee90Bc2d2769`, which check a
signature as the current ones do
([what they lack](#the-modules-that-hold-keys-as-they-were-before)), and
`AgentPolicy`: its permissions are on one of the instances that the current
one replaced. A
permission installed or moved between the redeploy of 2026-12-22 and that of
2026-12-24 is on the instance of 2026-12-22,
`0x7F6a41092352164d66F0be0D0a5Da7e8df56CD17`, which holds it to its mandate
as before; what that instance does not hold is
[below](#the-instance-of-2026-12-22-that-it-replaced). A rotation off it to
the current one carries the spent amounts and what each total was charged. A
permission installed
or moved between the redeploy of 2026-12-18 (on BNB Smart Chain testnet and
Arbitrum Sepolia, 2026-12-19) and that of 2026-12-22 is on the instance of
2026-12-18, `0x1fCc37F0227046d939cccb04D7Fb89C1774603B4`, which holds it to
its mandate as before; what that instance does not hold is
[below](#the-instance-of-2026-12-18-that-it-replaced). A rotation off it to
the current one carries the spent amounts and what each total was charged,
and the new mandate has to say what the current policy asks for: who each
token is paid to. A permission installed
or moved between the redeploy of 2026-12-17 and that of 2026-12-18 is on
the instance of 2026-12-17,
`0x0cE01e5dC94cCa22db64D9c846ccfb9a5F4B35Aa`, which holds it to its mandate
as before, its totals included. A rotation off it to the current one
carries the spent amounts, and to a mandate with totals what each total
was charged. A permission installed or moved between 2026-12-03 (on Arc
testnet, 2026-12-04) and the redeploy of 2026-12-17, and not moved since,
is on the instance of 2026-12-03,
`0xA093527dD217A4BA397D611F3c3F161358fEEC9c`. That instance takes no total
over a mandate's life; a rotation off it to the current one carries the
spent amounts. Four mandates of the test accounts were moved to the
instance of 2026-12-17 on that day, and one of them was then rotated into
the first mandate with a total
([`REDEPLOY.md`](REDEPLOY.md#moving-permissions-to-the-policy-of-2026-12-17)).
**On 2026-12-18 their owner moved them to the instance of that day,** and with
them four mandates that earlier instances still held, each until
2027-03-31 00:00 UTC, and added a ninth there. Six test accounts then had
every mandate on that instance:
`0xae7b1a3f214d27C55129896CD92B742C311C8BC8` on Arc testnet and on Base
Sepolia, `0xeAb60Ce78Af6e62E268dfF4af9186b7C61c2bcEd` on Sepolia, and
`0xD62Dd4afD4e77cDFA6f8eaD1D2655745cF5af628`,
`0x6bB73920bA44155C76ff9c11bA53c54968b1BF6B` and
`0x2F8bcBc474d842B69b97f6E85e13a7Cf8E0A7CB6` on Base Sepolia [V Kernel's
`permissionConfig` names that policy for each of their nine
permissions, and `usedIds(account)` is 0 on every earlier instance, read
on 2026-12-18 at 08:58 UTC]. The phone signed its four moves from the
owner app 0.4.14 (core 0.3.15), the first build that names that
policy. One test account is left as it is, by its owner's decision:
`0xEdB645B14e2f952C5784e34949b58F0826fBc9E9` on Base Sepolia keeps its
mandates on the earlier instances `agentPolicyV9` and `agentPolicyV5`
there. The accounts of the experiment in `experimental/hybrid` were not
moved either: their mandates are on the instance of 2026-12-03
([`REDEPLOY.md`](REDEPLOY.md#moving-permissions-to-the-policy-of-2026-12-18)).
**On 2026-12-22 their owner moved thirteen mandates to the instance of
that day,** of five of the six accounts and of the accounts on Arbitrum
Sepolia and BNB Smart Chain testnet. Six test mandates stay on the
instance of 2026-12-18: four first mandates, which end by themselves, and
one each of `0x6bB73920bA44155C76ff9c11bA53c54968b1BF6B` and
`0x1204128332071656eb2fc339200E5CeF42301Cda` on Base Sepolia
([`REDEPLOY.md`](REDEPLOY.md#moving-permissions-to-the-policy-of-2026-12-22)).
**On 2026-12-24 and 2026-12-25 their owner moved seven accounts to the
instances of 2026-12-24,** in thirty operations: each root to that day's
`P256Validator`, each recovery key to one of its recovery validators, and
thirteen mandates to its `P256Signer` and `AgentPolicy`
([`REDEPLOY.md`](REDEPLOY.md#moving-accounts-to-the-instances-of-2026-12-24)).
The instance of 2026-12-22 holds no mandate of the test accounts since.
Of the six mandates on the instance of 2026-12-18 three stay there, the
first mandates on Arc testnet, Sepolia and Arbitrum Sepolia, which end by
themselves: the one on BNB Smart Chain testnet was rotated to the instance of
2026-12-24 on 2026-12-25, after the moves [V `usedIds(account)` on every
instance the deployments files name, read on 2026-12-25 at 07:54 UTC, and
for the account on BNB Smart Chain testnet again at 08:57 UTC].
**On 2026-12-26 their owner moved the two accounts named with them,**
`0x6bB73920bA44155C76ff9c11bA53c54968b1BF6B` and
`0x1204128332071656eb2fc339200E5CeF42301Cda` on Base Sepolia, in four
operations: each root to the `P256Validator` and each mandate to
the `P256Signer` and `AgentPolicy` of 2026-12-24, under terms that name Circle's
paymaster and hold its bill to the mandate's USDC limits
([`REDEPLOY.md`](REDEPLOY.md#moving-two-accounts-on-base-sepolia-2026-12-26))
[V each account's root, and `usedIds(account)` on every policy instance
the chain's deployments file names, read on 2026-12-26 at 13:32 UTC].
**On 2026-12-31 their owner moved the mandates of those nine accounts to the
current `P256Signer` and the `AgentPolicy` of that day,** in fifteen operations, seven of
them signed on the phone
([`REDEPLOY.md`](REDEPLOY.md#moving-permissions-to-the-instances-of-2026-12-31)).
Each root stays on the `P256Validator` of 2026-12-24. The five recovery
keys those accounts hold went to the recovery validators of that day the same
day, in ten more operations, eight of them signed on the phone
([`REDEPLOY.md`](REDEPLOY.md#moving-the-recovery-keys-to-the-validators-of-2026-12-31))
[V each key on that day's validator of its kind and none on an earlier
one, read on 2026-12-31 at 20:19 UTC]. The
instance of 2026-12-24 holds one mandate of those accounts since, the wrap
mandate `0x62736335` on BNB Smart Chain testnet, which ends on 2027-01-31,
and the instance of 2026-12-18 still the three first mandates
[V each account's root, and `usedIds(account)` on every policy instance its
chain's deployments file names, read on 2026-12-31 at 16:21 UTC].
**The redeploy of 2027-01-01 replaced that policy and the recovery validator
without a delay, and the validator of vouchers that answers for that policy.**
The mandates, the one recovery key and the one installed validator of vouchers
stay on them until their owner moves them
([`REDEPLOY.md`](REDEPLOY.md#after-the-owners-steps)).

**The current `AgentPolicy`** was deployed on 2027-01-01 on the five test networks
from commit `3b9ce1a843149b4bc276110018a649c45d702728`, at
`0xa644A43C5D1AdF2fa719A3eF4892751fFA8918f8` on each. The redeploy put at a new
address each contract whose code that commit builds anew since the instances of
2026-12-31, and left every other contract where it was; each transaction is in
its chain's section. Each was sent by the gas wallet
`0x52370eE170c0E2767B32687166791973a0dE7966` to the CREATE2 deployer and succeeded
[V each transaction, its receipt and its block, read from the chain on 2027-01-01
through a node the broadcast did not use: status 1, and the hash, the block, the
gas used and the gas limit the broadcast recorded]. What the source had gained
since the instances of 2026-12-31 is the contract fixes of a second reading of
the tree before the tag of `v0.1.0-pre.6`
([`audits/reading-2027-01-01`](../audits/reading-2027-01-01/README.md)):

- **The recovery validator that takes over at once.** `P256RecoveryValidator`
  at `0xDfAc574bC734652BBbaf830A539f597BeD47Cbd0` accepts from the recovery
  key, until it is the account's root, the takeover to itself and no other
  call, whatever selector the owner granted to it (#816). The validator behind
  a delay has held the rule in its own code since it was written, and stays.
- **The policy and two of its parts.** `PolicyInstall` is at
  `0xF85106135c2becaE384C19677927099beC784B7b` and `PolicyRecords` at
  `0xB057b23cd583D79B44205454533c847FaF17fbD3`; `PolicyViews` stays at
  `0xc68dDe069E874E59d4d05a3FB107F1e593d67c7b`, its code the same. The policy
  names each by address and code hash.
  - Install keeps a venue's own contract and its spender as its decoder
    answered them, and a registration, the call after it and a reclaim are
    judged by what was kept. A call a decoder judged is also refused outright
    when it is at the account or at the policy (#817).
  - Install refuses a shape judge named twice in one mandate (#819).
- **The decoders of signed orders, of swaps and of Gateway.** `judge` refuses a
  pair with a token at the zero address, and the Gateway decoder's a route
  without a minter or a destination token (#820). Each is in its chain's table.
- **The validator of vouchers** has the source it had. `VoucherValidator` at
  `0xfd7dA8ce089d9Fb911690a491bA2C0DF55c685A6` is deployed again because the
  policy's address is a constructor argument, and so part of its creation
  code. An account that pays through channels under a mandate on the current
  policy installs this instance in place of the earlier one (`owner
  remove-vouchers`, then `owner add-vouchers`).
- **Every other contract is the instance of 2026-12-31:** `P256Validator`,
  `TimelockedP256RecoveryValidator`, `P256Signer`, `PolicyViews`, `SafeShapes`,
  `SafeNonceAssert`, the paymaster, the demo counter, and the decoders of the
  payment channels and of the job escrow. The deploy script found each at the
  address its creation code gives and left it [V the broadcast sent no
  transaction for them]. The decoders of rules (`CallRulesDecoder`), which
  another script deploys, stay as they were deployed.

**The instances lack nothing the source has at this record** [V
`scripts/source-record.sh 3b9ce1a843149b4bc276110018a649c45d702728` on 2027-01-01, on the
tree this record was written on: `contracts/src` and `foundry.toml` are as at
that commit, so no contract's bytecode differs].

**Since 2027-01-02 the source holds one thing these instances lack** [V
`scripts/source-record.sh 3b9ce1a843149b4bc276110018a649c45d702728` on 2027-01-02, on the
branch that added it: the bytecode of three contracts differs, `AgentPolicy`,
`PolicyInstall` and `PolicyViews`; every other contract's is the same]. A
mandate that continues an installation starts with that installation's
guardian and with its pauses of the modules it keeps, each as whose pause
it was, read by the policy from its own record
([#846](https://github.com/postcryptum-research/agent-keys/issues/846),
[`CONTRACTS.md`](CONTRACTS.md), "Carrying the counts over"). The five
networks carry it with their next redeploy, which also makes the validator
of vouchers again, since it names the policy. Until then, on every network,
a mandate installed on these instances starts with no guardian and nothing
paused, and `permission rotate` puts both into the rotation's own batch from
`--guardian` and `--paused`, the owner's word held against what the node
shows, a pause as the owner's
([#838](https://github.com/postcryptum-research/agent-keys/issues/838)).
The tool and the phone take an instance as one that carries them only when
the build lists it (`BRAKE_POLICIES` in `mobile/owner-core/src/facts.rs`),
and the list is empty until that redeploy's record.

It is the divided policy (#251): a fixed policy whose install, and the
functions `setGuardian` and `pause`, run in `PolicyInstall`, whose views run
in `PolicyViews`, and whose registrations of x402 authorizations and of
orders run in `PolicyRecords`. It has a Safe transaction read by a shape judge the mandate pins
(`SafeShapes`), a guardian per mandate who may pause one of its modules, a
pause that voids a venue's orders registered before it (#259), and one
budget where the native token is an ERC-20 too (#261)
([`ARCHITECTURE.md`](ARCHITECTURE.md#the-policy-on-chain-in-parts)), and
the totals over a mandate's life that the instance of 2026-12-17 brought
(#470): the twenty-one-word install form, which sets a total beside the
native budget, a token's or an id's, and the views `total`, `tokenTotal`,
`idTotal`, `totalSpentBefore` and `tokenTotalSpentBefore`
([`CONTRACTS.md`](CONTRACTS.md#agentpolicy)). It keeps the target rule of
#495 (the third finding of the audit of #486), which came with the instance
of 2026-12-18: a mandate may not name, on its allow-list or as a venue's place or
spender, a validator the account has installed, nor a module's `onInstall`
or `onUninstall` on any target, and an account that does not answer
`validationConfig` gets no mandate (`UnreadValidators`).

**It holds the rules of #514,** which the instance of 2026-12-22 was the
first to hold and which close the ways left for an agent to choose who is
paid:

- **A token is paid to a list of addresses or to nobody.** The install
  refuses a token without a payee list beside a `transfer` or
  `transferFrom` of it, or with x402 in it, and so an ERC-6909 id without
  one beside its contract's transfer; an id takes a payee list of its own.
- **A ceiling on the price per gas,** in the twenty-two-word install form.
- **The paymasters a mandate names,** in the twenty-three-word form: no
  other may sponsor its operations, and what a token paymaster may bill is
  charged to that token's cap, budget and total at the mandate's price.

<a id="the-instances-of-2026-12-31-that-it-replaced"></a>
**The instances of 2026-12-31 that it replaced** were deployed that day on Base
Sepolia, Sepolia, BNB Smart Chain testnet and Arbitrum Sepolia from commit
`4f608cd8eeb52f84671d4c1648e93f3a981e44a5`, the policy at
`0x21DD7663E60edbf40d8EE6C7c0f77F821F8174f3` on each. On Arc testnet the same code is at
the same address since 2026-12-28, from
[a trial](#a-trial-of-the-source-after-v010-pre5-2026-12-28) whose commit builds it
the same. That redeploy put every contract of the deploy script at a new address,
because all of them are compiled through solc's IR since
([`ARCHITECTURE.md`](ARCHITECTURE.md)). Each transaction was sent by the gas wallet
`0x52370eE170c0E2767B32687166791973a0dE7966` to the CREATE2 deployer and succeeded
[V each transaction, its receipt and its block, read from the chain on 2026-12-31
through a node the broadcast did not use: status 1, and the hash, the block, the
gas used and the gas limit the broadcast recorded]. What the source had gained
since the instances of 2026-12-24:

- **The policy and its three parts.** `PolicyInstall` is at
  `0x505E7d9Cd593995F97830be300E71F719d5397EB`, `PolicyViews` at
  `0xc68dDe069E874E59d4d05a3FB107F1e593d67c7b` and `PolicyRecords` at
  `0xC9DBE8adb0B4b99Fe466e8cBeF34cAf31Ac1812F`; the policy names each by
  address and code hash.
  - An x402 payment, an order and a judged call are announced where validation
    books them, so one whose operation fails in execution leaves its event
    (#702; [`ERC1271.md`](ERC1271.md#a-registration-whose-operation-failed)).
  - A venue may give a payment back: `venueReclaim` asks for the refund and
    returns its charge to the budget, and the view `venuePaid` says what was
    paid (#674). A call that names no amount is paid from the same operation's
    approval.
  - The policy's constructor refuses a `SafeNonceAssert` address without code
    (#717).
  - Validation reads fewer storage slots: about 5,000 gas less an operation. No
    mandate's form and no view that was there differs
    ([`CONTRACTS.md`](CONTRACTS.md#agentpolicy), "State per account").
- **Three contracts on a network of record for the first time:**
  `JobEscrowDecoder` on Arc testnet, for work paid through an ERC-8183 escrow
  ([`JOB_ESCROW.md`](JOB_ESCROW.md)), and `X402ChannelDecoder` with
  `VoucherValidator` on all but BNB Smart Chain testnet, for x402's payment
  channels ([`X402_CHANNELS.md`](X402_CHANNELS.md)).
- **Every other contract has the source it had:** the key modules, `SafeShapes`,
  `SafeNonceAssert`, the paymaster, the demo counter and the decoders of CoW,
  1inch, the swap routers, Seaport and Gateway [V `git diff
  e43ff74dccabb8be9e9c46a72bed673f30c915d6
  4f608cd8eeb52f84671d4c1648e93f3a981e44a5` of each file: none]. The decoders of
  rules (`CallRulesDecoder`), which another script deploys, stay as they were
  deployed.

**The instances lacked nothing the source had at that record** [V
`scripts/source-record.sh 4f608cd8eeb52f84671d4c1648e93f3a981e44a5` on 2026-12-31, on the
master that record was written on: no contract's bytecode differs].

**What those instances do not hold, and the current ones do:**

- **The recovery validator that took over at once,**
  `0x0fe27896f355Ff1116e0D4861C6fB94746AA14C4`, and the earlier instances an
  account may still hold a key on, accept from the recovery key, before it is
  the root, any call whose selector the owner granted to it, and so a takeover
  that names another validator of the account (#816). The tools grant it
  `changeRootValidator` alone, and since #826 the CLI signs only the takeover
  to the validator it signs through.
- **`AgentPolicy`** `0x21DD7663E60edbf40d8EE6C7c0f77F821F8174f3` asks a venue's
  decoder for `venue()` and `spender()` again at each registration and each
  reclaim, and has no rule of its own that refuses a call a decoder judged at
  the account or at the policy (#817). Every decoder of this repository holds
  its venue and its spender as immutables, so a mandate over them is not open
  to it; a mandate that pins another's decoder whose venue its code does not
  fix is.
- **`PolicyInstall`** `0x505E7d9Cd593995F97830be300E71F719d5397EB` takes a shape
  judge named twice in one mandate: a judge that answers two lists with no
  selector in common is pinned for both, and a pause of it stops the second
  list alone (#819). `SafeShapes` answers one fixed list, and the tools write
  one entry for a judge.
- **The decoders of 1inch, CoW Swap, the swap routers and Seaport** of that day
  accept in `judge` a pair with a token at the zero address, and the Gateway
  decoder a route without a minter or a destination token (#820): only under a
  config that lists one, which `checkConfig` refuses and the tools do not
  write.

The policy holds every other rule of the current one and answers for an ended
installation's counts and totals, so it is a predecessor.

<a id="the-instance-of-2026-12-24-that-it-replaced"></a>
**The instance of 2026-12-24, which that of 2026-12-31 replaced,**
`0x6C7D35414A2A3Fa1e7C3aa2AeB8f060bed52FF37`, was deployed that day on all five
test networks from commit `e43ff74dccabb8be9e9c46a72bed673f30c915d6`. It announces a
payment, an order and a judged call when the operation runs, so an operation that
fails in execution is charged and leaves no event (#702; `x402 payments` and `x402
reclaim` read both); it refuses a mandate that lists `venueReclaim`
(`ForbiddenTarget`) and a call that names no amount (#674); and its constructor took
a `SafeNonceAssert` address without asking for code there (#717), which the recorded
one has [V `NONCE_ASSERT()` and its code on the five test networks, 2026-12-27]. It
holds every other rule of the one that replaced it and answers for an ended installation's
counts and totals, so it is a predecessor. The redeploy of that
day put six contracts on every chain, each in a transaction of its own and
at one address on all five:

- **The policy and its records code.** `PolicyRecords` at
  `0x931204F9968676DcBd6F458eBb31b24CCb4bE1F4` returns the native charge of a
  reclaimed x402 payment (AK8-11 of the eighth audit,
  [#566](https://github.com/postcryptum-research/agent-keys/issues/566);
  [#581](https://github.com/postcryptum-research/agent-keys/pull/581)). The
  policy names each of its three fixed parts by address and code hash, so a
  changed part is a new policy. The other two parts are those of 2026-12-22,
  `PolicyInstall` at `0x33Ea6608713c08197CD604008eFBF11f6399253E` and
  `PolicyViews` at `0xE0A2D6Dc64b9DEE5C4FE23e45Ff51ABd56c8c660`: the deploy
  script found each at its address and left it.
- **The three modules that hold keys.** `P256Validator` at
  `0xcF7EC314c43E801c358e6e9F23Af183740aDF26e`, `P256RecoveryValidator` at
  `0x44fA0e3F00Cca36cb81fB66bb5941528a44A49c4` and `P256Signer` at
  `0x45bEDc30Fa5096c71A989006aB96d3268974538F` refuse the curve's point with
  x = 0 at install
  ([#577](https://github.com/postcryptum-research/agent-keys/issues/577);
  [#582](https://github.com/postcryptum-research/agent-keys/pull/582)).
- **The recovery validator with a delay,** `TimelockedP256RecoveryValidator`
  at `0x3c7DcC103baEeaeBC43b648dB0484f0aC7D88860`, on a network for the first
  time: a recovery key that takes the account over only after a delay the
  owner chose, counted from a start that is seen on chain (#557;
  [`RESILIENCE.md`](RESILIENCE.md)). A recovery ran through it on Arbitrum
  Sepolia on 2026-12-25
  ([`REDEPLOY.md`](REDEPLOY.md#moving-accounts-to-the-instances-of-2026-12-24)).

`PolicyRecords` goes before the policy, because the policy's constructor
takes each part's address and code hash and refuses a part without that
code:

| Chain | Contract | Transaction | Block | Time (UTC) | Gas used (limit) |
|---|---|---|---|---|---|
| Base Sepolia (84532) | `P256Validator` | [`0x1c48ef7f918adace917746063dea3b102ca50095da3045200bc3ab19de112826`](https://sepolia.basescan.org/tx/0x1c48ef7f918adace917746063dea3b102ca50095da3045200bc3ab19de112826) | 76049669 | 2026-12-24 17:03:22 | 494,276 (655,795) |
| Base Sepolia (84532) | `P256RecoveryValidator` | [`0x2b64ff16ee65eed999bc3d72125fccd64f8180604a3c8d174bbba9179c287abc`](https://sepolia.basescan.org/tx/0x2b64ff16ee65eed999bc3d72125fccd64f8180604a3c8d174bbba9179c287abc) | 76049674 | 2026-12-24 17:03:23 | 487,127 (646,353) |
| Base Sepolia (84532) | `TimelockedP256RecoveryValidator` | [`0x919c60c47f2870ad31ecef0a846a30fab9fd9c06da303e3b71d1b917331f6d6e`](https://sepolia.basescan.org/tx/0x919c60c47f2870ad31ecef0a846a30fab9fd9c06da303e3b71d1b917331f6d6e) | 76049678 | 2026-12-24 17:03:24 | 906,477 (1,200,162) |
| Base Sepolia (84532) | `P256Signer` | [`0xc78849091c7aa49620ef147c36819f74367ab808dad82afd09b727b335c481a9`](https://sepolia.basescan.org/tx/0xc78849091c7aa49620ef147c36819f74367ab808dad82afd09b727b335c481a9) | 76049682 | 2026-12-24 17:03:25 | 574,694 (761,997) |
| Base Sepolia (84532) | `PolicyRecords` | [`0x375695256463ea9b0bdfac96489634713bc6f93d565ff303bcca5343a5678d7c`](https://sepolia.basescan.org/tx/0x375695256463ea9b0bdfac96489634713bc6f93d565ff303bcca5343a5678d7c) | 76049687 | 2026-12-24 17:03:26 | 1,554,595 (2,056,089) |
| Base Sepolia (84532) | `AgentPolicy` | [`0x187618e6323843199b16a4e820c47b280914001be1eaf8d7ab7b730c97266f43`](https://sepolia.basescan.org/tx/0x187618e6323843199b16a4e820c47b280914001be1eaf8d7ab7b730c97266f43) | 76049691 | 2026-12-24 17:03:27 | 3,447,832 (4,556,364) |
| Sepolia (11155111) | `P256Validator` | [`0x1e9ad751be46186ad14dbcdb08746ad0529e295cdbac869de50c5489425733ca`](https://sepolia.etherscan.io/tx/0x1e9ad751be46186ad14dbcdb08746ad0529e295cdbac869de50c5489425733ca) | 12404243 | 2026-12-24 17:05:24 | 3,360,140 (4,440,555) |
| Sepolia (11155111) | `P256RecoveryValidator` | [`0xd9336c7940c26ecbfccbc4109b91f0a771e0dae00f59a3f40be20e5f9a8ade26`](https://sepolia.etherscan.io/tx/0xd9336c7940c26ecbfccbc4109b91f0a771e0dae00f59a3f40be20e5f9a8ade26) | 12404244 | 2026-12-24 17:05:36 | 3,309,095 (4,373,142) |
| Sepolia (11155111) | `TimelockedP256RecoveryValidator` | [`0x74db5db2bb4308f48a8cba597fd8cb854ab5fcce0a3d97491b91ade0519caeaf`](https://sepolia.etherscan.io/tx/0x74db5db2bb4308f48a8cba597fd8cb854ab5fcce0a3d97491b91ade0519caeaf) | 12404245 | 2026-12-24 17:05:48 | 6,294,375 (8,315,608) |
| Sepolia (11155111) | `P256Signer` | [`0x066ce3229513516f81e27bd73203ced713687350db85b2e2ddfbcad63a8deb4e`](https://sepolia.etherscan.io/tx/0x066ce3229513516f81e27bd73203ced713687350db85b2e2ddfbcad63a8deb4e) | 12404246 | 2026-12-24 17:06:00 | 3,934,060 (5,198,493) |
| Sepolia (11155111) | `PolicyRecords` | [`0x970190178d7f4ae7cd7e2471a08064a483fd90b126f92261cef7ef0cec7d63ef`](https://sepolia.etherscan.io/tx/0x970190178d7f4ae7cd7e2471a08064a483fd90b126f92261cef7ef0cec7d63ef) | 12404247 | 2026-12-24 17:06:12 | 10,929,067 (14,436,344) |
| Sepolia (11155111) | `AgentPolicy` | [`0x5385ccdfce1bf091d71c57689d90d5f17aaff8a6acc5c1fbf5e85bde55179ce9`](https://sepolia.etherscan.io/tx/0x5385ccdfce1bf091d71c57689d90d5f17aaff8a6acc5c1fbf5e85bde55179ce9) | 12404248 | 2026-12-24 17:06:36 | 24,340,570 (32,148,043) |
| Arc testnet (5042002) | `P256Validator` | [`0xa85eab3ca426e71dc9b468a65623933a3eeabf1f09d046cf08330597b21f6f99`](https://explorer.testnet.arc.io/tx/0xa85eab3ca426e71dc9b468a65623933a3eeabf1f09d046cf08330597b21f6f99) | 79046396 | 2026-12-24 17:09:04 | 494,276 (655,795) |
| Arc testnet (5042002) | `P256RecoveryValidator` | [`0xfc04862454afc7e08c911737fc489832b68fd43342644722b9a4ec9c2b65c0c2`](https://explorer.testnet.arc.io/tx/0xfc04862454afc7e08c911737fc489832b68fd43342644722b9a4ec9c2b65c0c2) | 79046399 | 2026-12-24 17:09:05 | 487,127 (646,353) |
| Arc testnet (5042002) | `TimelockedP256RecoveryValidator` | [`0xdd8e7d5c0bc86ce657df16b56adfcfabef31e223a90dd8e7306b55efbc09a6a1`](https://explorer.testnet.arc.io/tx/0xdd8e7d5c0bc86ce657df16b56adfcfabef31e223a90dd8e7306b55efbc09a6a1) | 79046401 | 2026-12-24 17:09:06 | 906,477 (1,200,162) |
| Arc testnet (5042002) | `P256Signer` | [`0xe86fe498928244c0fe56fea82ce68fd3036b1f988186dcb83959bb56ccf8df83`](https://explorer.testnet.arc.io/tx/0xe86fe498928244c0fe56fea82ce68fd3036b1f988186dcb83959bb56ccf8df83) | 79046404 | 2026-12-24 17:09:08 | 574,694 (761,997) |
| Arc testnet (5042002) | `PolicyRecords` | [`0xbef576d9cc9f8ec5c383dee34b6289d1c3ca29e74f29bef0e8efde164151ab3f`](https://explorer.testnet.arc.io/tx/0xbef576d9cc9f8ec5c383dee34b6289d1c3ca29e74f29bef0e8efde164151ab3f) | 79046406 | 2026-12-24 17:09:09 | 1,554,595 (2,056,089) |
| Arc testnet (5042002) | `AgentPolicy` | [`0x1052105c8a36075f6092c7c2ed090edb666413e903ac6482234bc5d289d14c4c`](https://explorer.testnet.arc.io/tx/0x1052105c8a36075f6092c7c2ed090edb666413e903ac6482234bc5d289d14c4c) | 79046409 | 2026-12-24 17:09:10 | 3,447,832 (4,556,364) |
| BNB Smart Chain testnet (97) | `P256Validator` | [`0xdd28d90ac5d6eebffa1f9fd4e2aa5b4900425ad0d8da802831dd747b9de6bd28`](https://testnet.bscscan.com/tx/0xdd28d90ac5d6eebffa1f9fd4e2aa5b4900425ad0d8da802831dd747b9de6bd28) | 150381178 | 2026-12-24 17:11:35 | 494,276 (655,795) |
| BNB Smart Chain testnet (97) | `P256RecoveryValidator` | [`0xa0ee564291079934436eb1954d5f47c99db3937c8be5942ef313565306644cf9`](https://testnet.bscscan.com/tx/0xa0ee564291079934436eb1954d5f47c99db3937c8be5942ef313565306644cf9) | 150381183 | 2026-12-24 17:11:38 | 487,127 (646,353) |
| BNB Smart Chain testnet (97) | `TimelockedP256RecoveryValidator` | [`0xff30e05b060aa80c7427bcd1be952308e4d95433744e89f9521e4e6a736f2145`](https://testnet.bscscan.com/tx/0xff30e05b060aa80c7427bcd1be952308e4d95433744e89f9521e4e6a736f2145) | 150381189 | 2026-12-24 17:11:40 | 906,477 (1,200,162) |
| BNB Smart Chain testnet (97) | `P256Signer` | [`0xfd54faca97ca2a91a4c7136c5e076b9450ba7836b5a8bb6d8d2ff3cb76ed2b3c`](https://testnet.bscscan.com/tx/0xfd54faca97ca2a91a4c7136c5e076b9450ba7836b5a8bb6d8d2ff3cb76ed2b3c) | 150381193 | 2026-12-24 17:11:42 | 574,694 (761,997) |
| BNB Smart Chain testnet (97) | `PolicyRecords` | [`0x2b3633f97f6deb9aedffe2869e9c1fa057dc1191fb2b09ca22834748b0777f38`](https://testnet.bscscan.com/tx/0x2b3633f97f6deb9aedffe2869e9c1fa057dc1191fb2b09ca22834748b0777f38) | 150381197 | 2026-12-24 17:11:44 | 1,554,595 (2,056,089) |
| BNB Smart Chain testnet (97) | `AgentPolicy` | [`0xfce2a19599d25c43b9fc3c5e07b5b133f49414bdd9b750db04f65731ebb77fb4`](https://testnet.bscscan.com/tx/0xfce2a19599d25c43b9fc3c5e07b5b133f49414bdd9b750db04f65731ebb77fb4) | 150381202 | 2026-12-24 17:11:46 | 3,447,832 (4,556,364) |
| Arbitrum Sepolia (421614) | `P256Validator` | [`0xb713df0ec1ceb8100d949ed741a1a8239fbbc1ac178b97d819ab216d441de6ad`](https://sepolia.arbiscan.io/tx/0xb713df0ec1ceb8100d949ed741a1a8239fbbc1ac178b97d819ab216d441de6ad) | 340633890 | 2026-12-24 17:14:20 | 494,580 (656,266) |
| Arbitrum Sepolia (421614) | `P256RecoveryValidator` | [`0xb4640a513e02a62f499ff258e4405267e97b1c5eaea27dcab45ebf0d255f28b3`](https://sepolia.arbiscan.io/tx/0xb4640a513e02a62f499ff258e4405267e97b1c5eaea27dcab45ebf0d255f28b3) | 340633901 | 2026-12-24 17:14:23 | 487,418 (646,816) |
| Arbitrum Sepolia (421614) | `TimelockedP256RecoveryValidator` | [`0xc55a10b75aaa61db99ef0ba8014b8518127002a65d7dc12bdcb1ef881e3d91be`](https://sepolia.arbiscan.io/tx/0xc55a10b75aaa61db99ef0ba8014b8518127002a65d7dc12bdcb1ef881e3d91be) | 340633912 | 2026-12-24 17:14:26 | 907,010 (1,200,976) |
| Arbitrum Sepolia (421614) | `P256Signer` | [`0xdd39a1142bc921c9feb861301ce7b3d73bf99f92d32864807914f8423785239c`](https://sepolia.arbiscan.io/tx/0xdd39a1142bc921c9feb861301ce7b3d73bf99f92d32864807914f8423785239c) | 340633923 | 2026-12-24 17:14:29 | 575,033 (762,539) |
| Arbitrum Sepolia (421614) | `PolicyRecords` | [`0xc7cdccf350afaf39c08366d0183b9c5d9bea3c1b49702ee1b10937047ba5d1b4`](https://sepolia.arbiscan.io/tx/0xc7cdccf350afaf39c08366d0183b9c5d9bea3c1b49702ee1b10937047ba5d1b4) | 340633932 | 2026-12-24 17:14:31 | 1,555,417 (2,057,341) |
| Arbitrum Sepolia (421614) | `AgentPolicy` | [`0x508106af5b8617bef7d62f3f0ddfc1fa2396cdb28448e6095156d93c1b14c37f`](https://sepolia.arbiscan.io/tx/0x508106af5b8617bef7d62f3f0ddfc1fa2396cdb28448e6095156d93c1b14c37f) | 340633942 | 2026-12-24 17:14:34 | 3,449,664 (4,559,142) |

Each was sent by the gas wallet `0x52370eE170c0E2767B32687166791973a0dE7966` to the
CREATE2 deployer and succeeded [V each transaction, its receipt and its
block, read from the chain on 2026-12-24 through a node the broadcast did
not use: status 1, and the hash, the block, the gas used and the gas limit
the broadcast recorded].

**What it was the first to hold** is the return of a reclaimed payment's
native charge (AK8-11). Where a mandate names a token as the native token's
face, what its limit of that token charges counts against the native budget
too. A reclaimed x402 payment in the face returns its charge to the token's
budget and, scaled to 18 decimals, to the native budget and its total
([`CONTRACTS.md`](CONTRACTS.md#agentpolicy)). The instance of 2026-12-22
returned the token's alone, so there a payment registered and reclaimed
with nothing paid stayed charged to the native budget, and repeating it
used that budget up. It bears on Arc testnet alone, the one chain with a
native face.

**The three modules that hold keys are the first of theirs to refuse the
point with x = 0.** Each reads `x == 0` as "no key", so such a key would be
stored and then read as none. Read on each chain on 2026-12-24, in calls that
send nothing: asked to install that point, each of the three refuses it with
`InvalidPublicKey`, where the module it replaced would install it [V
`eth_call` of `onInstall` to both, after each chain's transactions]. A key
made in a chip is such a point with a chance of about 2^-255 [I].
`TimelockedP256RecoveryValidator` got the rule with AK8-16, before it was on
any network (`test_installDataIsTheKeyAndADelayInBounds`); on each chain it
answers `MIN_DELAY()` with 600, the ten minutes of a test network's instance
(#588), which is what each file records [V read that day].

**The instances of that day lacked nothing the source had then** [V
`scripts/source-record.sh e43ff74dccabb8be9e9c46a72bed673f30c915d6` on 2026-12-24, on the master of that
record: no contract's bytecode differs]. Against the commit
of the instances before, `fd7833891db5a21163feeb7060dca434ccfb4d82`, four
contracts build otherwise, `PolicyRecords`, `P256Validator`,
`P256RecoveryValidator` and `P256Signer`, and
`TimelockedP256RecoveryValidator` is new [V `scripts/source-record.sh
fd7833891db5a21163feeb7060dca434ccfb4d82` on 2026-12-24]. `AgentPolicy`
builds the same: it is deployed again because its constructor arguments, the
address and the code hash of `PolicyRecords` among them, are part of its
creation code. The deploy script found every other contract at its address
and left it.

<a id="the-instance-of-2026-12-22-that-it-replaced"></a>
**The instance of 2026-12-22 that it replaced,**
`0x7F6a41092352164d66F0be0D0a5Da7e8df56CD17`, with its records code at
`0xBd9882aDC5dacF0c7B4B7aC1a19cE0fceD7dd008`, was deployed that day on all
five test networks from `fd7833891db5a21163feeb7060dca434ccfb4d82`
([#554](https://github.com/postcryptum-research/agent-keys/pull/554)); the
transactions of that day are in the table after this paragraph. It runs in
four contracts as the current one does, and its `PolicyInstall` and
`PolicyViews` are those of the instance of 2026-12-24. It holds every rule that one
holds and differs in the one thing above: a reclaimed x402 payment's native charge is not returned.
It answers for an ended installation's counts and totals, so it is a
predecessor. It was the first to hold the rules of #514. Read on each chain
on 2026-12-22, in calls that send nothing: asked by a Kernel account for a
mandate that allows a token's `transfer` and names no payee, it refused it
with `InvalidConfig`, where the instance of 2026-12-18 installed it [V
`eth_call` of `onInstall` from the account, to both instances, after each
chain's transactions]. Against the commit of the instance before it,
`AgentPolicy` and `PolicyInstall` built otherwise, and `PolicyViews` and
`PolicyRecords` were new [V `scripts/source-record.sh
a6315cf4c74c4d297c589c1c4ceb3a4ce9e37495` on 2026-12-22;
`GatewayIntentDecoder` is newer than that commit too, and was deployed on
2026-12-19]. The transactions of 2026-12-22, those of `PolicyInstall` and
`PolicyViews`, which the instance of 2026-12-24 kept, among them:

| Chain | Contract | Transaction | Block | Time (UTC) | Gas used (limit) |
|---|---|---|---|---|---|
| Base Sepolia (84532) | `PolicyInstall` | [`0xf857da8b5abd7bc2138549db50970da0784585b5088c6762fb0f1545ea13bb52`](https://sepolia.basescan.org/tx/0xf857da8b5abd7bc2138549db50970da0784585b5088c6762fb0f1545ea13bb52) | 75174431 | 2026-12-22 16:25:55 | 4,259,081 (5,627,727) |
| Base Sepolia (84532) | `PolicyViews` | [`0xb55ef11c5444928242cc6f13d1089dd4ebdb2e0990d09a9495bcc1a8c1250690`](https://sepolia.basescan.org/tx/0xb55ef11c5444928242cc6f13d1089dd4ebdb2e0990d09a9495bcc1a8c1250690) | 75174435 | 2026-12-22 16:25:55 | 1,241,123 (1,642,106) |
| Base Sepolia (84532) | `PolicyRecords` | [`0x955678fd82a0c79deaac80e683feb96aa6cef63feaee6ed19a83f111fec85238`](https://sepolia.basescan.org/tx/0x955678fd82a0c79deaac80e683feb96aa6cef63feaee6ed19a83f111fec85238) | 75174440 | 2026-12-22 16:25:56 | 1,422,173 (1,881,207) |
| Base Sepolia (84532) | `AgentPolicy` | [`0x7fa5be76b132cc019d8325cd074e9b03b23ac39ccedc9f448497c712128f3a81`](https://sepolia.basescan.org/tx/0x7fa5be76b132cc019d8325cd074e9b03b23ac39ccedc9f448497c712128f3a81) | 75174444 | 2026-12-22 16:25:57 | 3,447,832 (4,556,364) |
| Sepolia (11155111) | `PolicyInstall` | [`0x9dd23a4912c37ddf85f112b57a9fce00a7394f788e7611ed648fae335bf7fec6`](https://sepolia.etherscan.io/tx/0x9dd23a4912c37ddf85f112b57a9fce00a7394f788e7611ed648fae335bf7fec6) | 12390800 | 2026-12-22 16:27:36 | 30,235,623 (39,933,257) |
| Sepolia (11155111) | `PolicyViews` | [`0x1ece12d2e1303e2a7076d7206e62529670708e21e4e2fce1bd1e6f0dfaf098cd`](https://sepolia.etherscan.io/tx/0x1ece12d2e1303e2a7076d7206e62529670708e21e4e2fce1bd1e6f0dfaf098cd) | 12390801 | 2026-12-22 16:27:48 | 8,689,485 (11,478,673) |
| Sepolia (11155111) | `PolicyRecords` | [`0x0defa25b87402ca5b8d2a66055c95ecf2295c119282f8ee98d4f7f4c7f565f53`](https://sepolia.etherscan.io/tx/0x0defa25b87402ca5b8d2a66055c95ecf2295c119282f8ee98d4f7f4c7f565f53) | 12390802 | 2026-12-22 16:28:00 | 9,983,901 (13,188,125) |
| Sepolia (11155111) | `AgentPolicy` | [`0xd4c59dc452da351f28c8b55689ed847e160ec22ecf650706a000c04d3839a51c`](https://sepolia.etherscan.io/tx/0xd4c59dc452da351f28c8b55689ed847e160ec22ecf650706a000c04d3839a51c) | 12390804 | 2026-12-22 16:28:36 | 24,340,570 (32,148,043) |
| Sepolia (11155111) | `GatewayIntentDecoder` | [`0xffcca12618096d234e22684f74e6b8d85c8c163af4d20a2f58547980f6b5d846`](https://sepolia.etherscan.io/tx/0xffcca12618096d234e22684f74e6b8d85c8c163af4d20a2f58547980f6b5d846) | 12390805 | 2026-12-22 16:28:48 | 8,683,122 (11,470,270) |
| Arc testnet (5042002) | `PolicyInstall` | [`0xc263f5cd0efc81d4547e22893172f256eb4cce634755e5e043c3a7849176b3ad`](https://explorer.testnet.arc.io/tx/0xc263f5cd0efc81d4547e22893172f256eb4cce634755e5e043c3a7849176b3ad) | 78698249 | 2026-12-22 16:30:49 | 4,259,081 (5,627,727) |
| Arc testnet (5042002) | `PolicyViews` | [`0x25349dd875620da29476a6d4bbdff9c46d0d8f4165e0f33de1cdadee114be27a`](https://explorer.testnet.arc.io/tx/0x25349dd875620da29476a6d4bbdff9c46d0d8f4165e0f33de1cdadee114be27a) | 78698251 | 2026-12-22 16:30:50 | 1,241,123 (1,642,106) |
| Arc testnet (5042002) | `PolicyRecords` | [`0xe025cfffb566ad16ee771d44c370433e4da079728794ef7396a2ceb07107dd37`](https://explorer.testnet.arc.io/tx/0xe025cfffb566ad16ee771d44c370433e4da079728794ef7396a2ceb07107dd37) | 78698254 | 2026-12-22 16:30:52 | 1,422,173 (1,881,207) |
| Arc testnet (5042002) | `AgentPolicy` | [`0x9ab3a1caa05b7690d6e74b56c0c8787cacfe3736493c36bfe28c6d0e2e39c3c3`](https://explorer.testnet.arc.io/tx/0x9ab3a1caa05b7690d6e74b56c0c8787cacfe3736493c36bfe28c6d0e2e39c3c3) | 78698256 | 2026-12-22 16:30:53 | 3,447,832 (4,556,364) |
| BNB Smart Chain testnet (97) | `PolicyInstall` | [`0xb9c9e919803bafb967c362b430c5d410c6bd2f9a928f426facaecfea628b8463`](https://testnet.bscscan.com/tx/0xb9c9e919803bafb967c362b430c5d410c6bd2f9a928f426facaecfea628b8463) | 149992685 | 2026-12-22 16:32:48 | 4,259,081 (5,627,727) |
| BNB Smart Chain testnet (97) | `PolicyViews` | [`0xbb6c64cfc1d7ad7413550fc5d656afa5d1f8d922d82a8ae18b7279957779f3bf`](https://testnet.bscscan.com/tx/0xbb6c64cfc1d7ad7413550fc5d656afa5d1f8d922d82a8ae18b7279957779f3bf) | 149992691 | 2026-12-22 16:32:50 | 1,241,123 (1,642,106) |
| BNB Smart Chain testnet (97) | `PolicyRecords` | [`0xf784c8e29550850f4b121c409d8ef88a62b676753f692e3dea06bf3364248ad3`](https://testnet.bscscan.com/tx/0xf784c8e29550850f4b121c409d8ef88a62b676753f692e3dea06bf3364248ad3) | 149992696 | 2026-12-22 16:32:53 | 1,422,173 (1,881,207) |
| BNB Smart Chain testnet (97) | `AgentPolicy` | [`0x35a4d55ab35b93917652b705e857b6e0366dea87aa29593a5dbb2030d8a10786`](https://testnet.bscscan.com/tx/0x35a4d55ab35b93917652b705e857b6e0366dea87aa29593a5dbb2030d8a10786) | 149992700 | 2026-12-22 16:32:55 | 3,447,832 (4,556,364) |
| Arbitrum Sepolia (421614) | `PolicyInstall` | [`0xe26a7b240f8c55a4b40f0c7f9ce589af8113682b41adfbc534c54da90704eb91`](https://sepolia.arbiscan.io/tx/0xe26a7b240f8c55a4b40f0c7f9ce589af8113682b41adfbc534c54da90704eb91) | 339985852 | 2026-12-22 16:34:56 | 4,259,180 (5,627,878) |
| Arbitrum Sepolia (421614) | `PolicyViews` | [`0x8a053ad159a8c152b59df5c5551459a7ab56807dc07d762bc6491bdcb68152a3`](https://sepolia.arbiscan.io/tx/0x8a053ad159a8c152b59df5c5551459a7ab56807dc07d762bc6491bdcb68152a3) | 339985863 | 2026-12-22 16:34:58 | 1,241,153 (1,642,153) |
| Arbitrum Sepolia (421614) | `PolicyRecords` | [`0x64a8cb150c23b1daf18a5af08a39fa900364bb2d77541f259868ab7e7f61d2e9`](https://sepolia.arbiscan.io/tx/0x64a8cb150c23b1daf18a5af08a39fa900364bb2d77541f259868ab7e7f61d2e9) | 339985874 | 2026-12-22 16:35:01 | 1,422,213 (1,881,269) |
| Arbitrum Sepolia (421614) | `AgentPolicy` | [`0x6f89e74c396cce219be799726419328059b46bf4eb1a5426e31b776f36401f6c`](https://sepolia.arbiscan.io/tx/0x6f89e74c396cce219be799726419328059b46bf4eb1a5426e31b776f36401f6c) | 339985884 | 2026-12-22 16:35:04 | 3,447,930 (4,556,511) |

Each was sent by the gas wallet as those of 2026-12-24 were, and succeeded [V
each transaction, its receipt and its block, read from the chain on
2026-12-22 through a node the broadcast did not use: status 1, and the hash,
the block, the gas used and the gas limit the broadcast recorded].

<a id="the-modules-that-hold-keys-as-they-were-before"></a>
**The modules that hold keys, as they were before,** `P256Validator`
`0x9b6f7A83e10F3360af6B34F672c0AC5295f72d63`, `P256RecoveryValidator`
`0xb7a06e6c7B5cC9852578EF89f38d161C31218047` and `P256Signer`
`0xd88d25Ca3e042A28893781935756ee90Bc2d2769`, were deployed on 2026-11-25 on
Base Sepolia and Sepolia, on 2026-11-27 on Arc testnet and on 2026-12-19 on
BNB Smart Chain testnet and Arbitrum Sepolia. They check a signature as the
current ones do, and lack the one rule above: each stores the point with
x = 0 at install and then reads it as no key. An account keeps its root, its
recovery key and its permissions on them until its owner moves them.

<a id="the-instance-of-2026-12-18-that-it-replaced"></a>
**The instance of 2026-12-18, which that of 2026-12-22 replaced,**
`0x1fCc37F0227046d939cccb04D7Fb89C1774603B4`, with its install code at
`0xdaf2F1FE1793A7c551F09dCe6b9731A99c90913b`, was deployed that day on Base
Sepolia, Sepolia and Arc testnet from `a6315cf4c74c4d297c589c1c4ceb3a4ce9e37495`
(#495), and on 2026-12-19 on BNB Smart Chain testnet and Arbitrum Sepolia
from `0a6ac8815240323b35ff1c6f38591715095eb7f0`, which builds it the same; each
transaction is with the chain's earlier instances. It has none of the rules
of #514: it installs a token or an id without a payee list, refuses a list
for an id and the two longer install forms, and accepts any paymaster but
the account, whose take in a token the owner's allowance alone bounds
there. The CLI and the owner app refuse an open token before anything is
signed, whichever instance it is for. It answers for an ended
installation's counts and totals, so it is a predecessor. It was the first
to hold the target rule: on 2026-12-18 it refused, with `ForbiddenTarget`, a
mandate that allows a module's `onInstall` or `onUninstall` on the demo
counter and one that allows a function of the account's own root validator,
which the instance of 2026-12-17 would install [V `eth_call` of `onInstall`
from a test account to both on each of the three chains that day].

**The instance of 2026-12-17 before it,**
`0x0cE01e5dC94cCa22db64D9c846ccfb9a5F4B35Aa`, has every rule of the instance
of 2026-12-18 but that of #495 [V `git diff bcc8515366bd6f62193537a0f008fc70e5c269dd
a6315cf4c74c4d297c589c1c4ceb3a4ce9e37495 -- contracts/src`: the three files
that pull request changed, and no other]. It answers for an ended
installation's counts and totals, so it is a predecessor: a rotation off it
to the current instance carries the spent amounts, and to a mandate with
totals what each total was charged [V by the same diff the views
`spentBefore`, `tokenSpentBefore`, `totalSpentBefore` and
`tokenTotalSpentBefore` are as they were, and so is the install's reading
of them].

**The instance of 2026-12-03 before it,**
`0xA093527dD217A4BA397D611F3c3F161358fEEC9c`, has what the source had
gained by then: the judge asked with a gas bound and its answer checked
(#263), a view of who paused a module (#264), the guards of #282 and #285
(a decoder's call never an allowance, the EntryPoint never a venue, a
charged token limited whatever the amount, a paymaster field naming the
account refused, a delegated judge refused at install), and the carry of
spent amounts at a rotation (#287: the eighteen-word install form and the
views `spentBefore` and `tokenSpentBefore`). It answers for an ended
installation, so it is a predecessor: a rotation off it to the current
instance carries its counts [V read on each chain on 2026-12-17: it
answers `spentBefore` with `NotEnded` for an id never installed, as the
instance of that day does, and has no `total` view]. It kept no total, so a
total of the new mandate starts from zero: what was spent before a total
existed is not counted. The instance of 2026-11-28 has no such views, so
it cannot be a predecessor: a rotation off it starts its counts from zero.
The instances before the division are the whole policy: they read a Safe
transaction themselves and have no guardian.

**The `AgentPolicy` instances from before 2026-11-28 were built before the
fix of #244.**
They count no gas for an operation whose paymaster field names the zero
address, and the account pays it past its native budget
([`audits/audit2`](../audits/audit2/README.md), finding
AK-2026-11-27-01). The instance of 2026-11-28 and the six since refuse
such a field [V commits `0359e51a09c18f1e93902587fc8373c4350668da`,
`db685896acc99c6197cf970369921c4ba6c9011f`,
`bcc8515366bd6f62193537a0f008fc70e5c269dd`,
`a6315cf4c74c4d297c589c1c4ceb3a4ce9e37495`,
`fd7833891db5a21163feeb7060dca434ccfb4d82`,
`e43ff74dccabb8be9e9c46a72bed673f30c915d6` and
`4f608cd8eeb52f84671d4c1648e93f3a981e44a5` each contain #249's head
`ada8939caba8671a9677279b510a510be144a96c`].

The record itself is `contracts/deployments/<chainId>.json`: the CLI reads
it, the phone's build embeds them, and
`contracts/test/DeploymentsRecord.t.sol` fails when an address in it is
missing from this page.

## How the addresses come about

- **The same address on every chain.** The modules are deployed through the
  canonical CREATE2 deployer `0x4e59b44847b379578588920cA78FbF26c0B4956C`
  with salt 0, so an address follows from the creation code alone. The
  creation code depends on the source and the compiler settings, and
  `AgentPolicy`'s also on its constructor arguments: the `SafeNonceAssert`
  address, and its three fixed parts, `PolicyInstall`, `PolicyViews` and
  `PolicyRecords`, each with the code hash of the build, which the script
  deploys first, each by CREATE2 of its own (the instances before that of
  2026-12-22 took the `SafeNonceAssert` address alone) [V
  `contracts/script/Deploy.s.sol`].
- **The recovery validator with a delay has two addresses.**
  `TimelockedP256RecoveryValidator` takes one constructor argument, which
  fixes its least delay: ten minutes on a test network, where a recovery is
  rehearsed, and one day on every other chain. The test networks therefore
  share one address and every other chain shares another, so an address
  says which least delay its instance holds. A file records that delay
  beside the address, in seconds, as the instance answered it when the
  script ran (`timelockedP256RecoveryValidatorMinDelay`)
  ([#588](https://github.com/postcryptum-research/agent-keys/issues/588)) [V
  `test_theLeastRecoveryDelayIsTenMinutesOnTheTestNetworksOnly`,
  `test_theRecordedLeastRecoveryDelayIsTheScripts`].
- **The paymaster is the exception.** `WhitelistPaymaster` takes its owner as
  a constructor argument, so each sponsor's instance has its own address.
  The current instance's owner, and so the sponsor, is the wallet that
  deployed it, `0x52370eE170c0E2767B32687166791973a0dE7966`, on every chain:
  the owner asked for no other.
- **No metadata in the bytecode.** `bytecode_hash = "none"` and
  `cbor_metadata = false`, so comments and paths do not move an address. Each
  file records the compiler settings its current instances were built with:
  `solc` 0.8.38 and `evmVersion` cancun [V `contracts/foundry.toml`].
- **Through the IR since 2026-12-31.** The current instances are compiled through
  solc's IR (`via_ir`), which gives every contract other code and another
  address than the pipeline before, and the script records `viaIR` in the file. The
  earlier instances are from the direct pipeline, and so is a file without that key.
  An instance is checked at the commit it was built from, whose
  `foundry.toml` holds the settings (below). Kernel's `FactoryStaker` stays in
  the direct pipeline, so that the instances of it keep their address.
- **One version in every source file.** Every Solidity file of this
  repository says `pragma solidity ^0.8.38;`, and every build is made with
  the pinned compiler, 0.8.38. The pragma is what a source admits: with
  `^0.8.38` it refuses by itself the compilers with the transient-storage
  bug (0.8.28 to 0.8.33). The line is not in the bytecode: changing it from
  `^0.8.24` moved no address and changed no contract's code [V
  `scripts/source-record.sh`, 2026-11-27]. The instances deployed before
  that change were built from commits whose files said `^0.8.24`, with the
  same compiler; each is recorded with its commit, below.
- **The current instances are built from one commit.** Every contract
  carries `string public constant VERSION`. In development, until the
  first external audit or mainnet deployment, every contract stays at 0.1.0
  and a fix is carried by the next redeploy, not by a version change (house
  rule 9, `CLAUDE.md`). The current instances on
  the five chains are what commit
  `4f608cd8eeb52f84671d4c1648e93f3a981e44a5` builds, every contract at
  `VERSION` 0.1.0, and were deployed from it on 2026-12-31; on Arc testnet fourteen of
  them are the trial's of 2026-12-28, from
  `1bbeadf143ba06240fc92db7a8fd2f30ec7c1423`, which builds each the same: the script
  found them at their addresses, and CREATE2 gives an address only to the same
  creation code. The decoders of rules are of 2026-11-27, from
  `b11adb7cf2dcb2660b4c93c81c62f8945e246706`, and on Arc testnet USYC's of
  2026-12-19.
- **The instances of 2026-12-24 were built from one commit too,**
  `e43ff74dccabb8be9e9c46a72bed673f30c915d6`.
  Six were deployed from it on 2026-12-24: `AgentPolicy`,
  `PolicyRecords`, `P256Validator`, `P256RecoveryValidator`,
  `TimelockedP256RecoveryValidator` and `P256Signer`. `PolicyInstall` and
  `PolicyViews` were deployed on 2026-12-22 from
  `fd7833891db5a21163feeb7060dca434ccfb4d82`, and on Sepolia
  `GatewayIntentDecoder`. Every other
  contract the deploy script builds was found at its address already,
  `SafeShapes` of 2026-11-28 among them, and CREATE2
  gives an address only to the same creation code [V the script's log on
  each chain, "already at"]; the decoders of rules, which another script
  deploys, build the same as well [V `scripts/source-record.sh
  b11adb7cf2dcb2660b4c93c81c62f8945e246706` on 2026-11-28,
  `scripts/source-record.sh db685896acc99c6197cf970369921c4ba6c9011f` on
  2026-12-17, `scripts/source-record.sh
  bcc8515366bd6f62193537a0f008fc70e5c269dd` on 2026-12-18,
  `scripts/source-record.sh a6315cf4c74c4d297c589c1c4ceb3a4ce9e37495` on
  2026-12-22, and `scripts/source-record.sh
  fd7833891db5a21163feeb7060dca434ccfb4d82` on 2026-12-24]. Those were
  deployed from earlier commits: the venue decoders on 2026-11-27 from
  `b11adb7cf2dcb2660b4c93c81c62f8945e246706`, the four of 2026-11-25 that
  were current then (`SafeNonceAssert`, `DemoCounter`, `WhitelistPaymaster` and
  `CowSwapDecoder`), on Sepolia from `60e773be7c7f071a4e5a69f84e7af3697092a4ef`
  and on Base Sepolia from `772e8f1608bcdf8bc966cb81ef27c7446c0677d0`, and
  on Arc testnet those of 2026-11-27 from
  `b11adb7cf2dcb2660b4c93c81c62f8945e246706`. That commit was
  then the head of a stack of pull requests (#219 to #261), and the owner
  chose to deploy it to the test networks before its review; the stack
  merged on 2026-12-01, so the commit is on master [V `git merge-base
  --is-ancestor`, 2026-12-07]. The third internal audit read it on
  2026-11-28 ([`audits/audit3`](../audits/audit3/README.md)): no Critical
  and no High, and its one Medium, in the Jinn example, is fixed (#262,
  #260). Each earlier instance is built by the commit named with it. On BNB
  Smart Chain testnet and Arbitrum Sepolia every other contract was deployed on
  2026-12-19 from `0a6ac8815240323b35ff1c6f38591715095eb7f0`, which builds
  each as `a6315cf4c74c4d297c589c1c4ceb3a4ce9e37495` does.
- **Earlier instances stay recorded** under versioned names (`agentPolicyV1`,
  …). A permission installed with one keeps pointing there until the owner
  rotates it, and an account whose root is an earlier validator keeps it
  until the owner moves it.

To check an instance against the commit it was built from:

```sh
git checkout <commit> && cd contracts
forge inspect AgentPolicy deployedBytecode     # the build
cast code <address> --rpc-url <chain's RPC>   # the chain
```

The two are equal outside a contract's immutable slots. `AgentPolicy`'s hold
the addresses of the `SafeNonceAssert` and of its three parts,
`WhitelistPaymaster`'s the EntryPoint.
`CowSwapDecoder`'s hold CoW's settlement, its EIP-712 domain separator and
its vault relayer, read when the decoder is created: the domain separator
names the chain, so the decoder has the same address and other code on each
chain. So it is with `OneInchLimitOrderDecoder` (the router and its domain
separator) and `SeaportBidDecoder` (Seaport, its domain separator, the
conduit and its key). `SwapRouter02Decoder` holds the router, which has
another address on each chain, and so the decoder does too; a
`CallRulesDecoder` holds the one contract it speaks for and its spender.

## Withdrawn modules

A module found faulty (a policy, a signer, a validator, a venue decoder, a
shape judge) is marked in its chain's deployments file, beside the
contracts' keys ([#316](https://github.com/postcryptum-research/agent-keys/issues/316); [#251](https://github.com/postcryptum-research/agent-keys/issues/251), decision 2):

```json
"withdrawn": {
  "<the module's address>": "<the reason, in one line>"
}
```

The CLI and the owner apps read the mark, and from then on:

- **Nothing is installed with the module.** No mandate that names it, no
  key on a withdrawn validator, no account created with one. The CLI
  refuses before the owner is asked to sign; the phone's review refuses
  with the file's reason.
- **The agent does not use it.** The CLI refuses the agent's operations
  under a mandate that has the module, before the agent key signs.
- **It is said everywhere.** Every command of the CLI that reads the file
  prints the notice, `permission show` marks the installed policy, and the
  phone shows a warning in bold where an operation calls the module or
  continues a mandate's counts from it.
- **The owner's rotation off it goes through.** It is the remedy:
  `permission rotate` with a config for a current module.
- **A validator of vouchers is taken off.** It is the account's and no
  mandate's ([`X402_CHANNELS.md`](X402_CHANNELS.md)), so a rotation leaves
  it where it is, and an account that has it answers for vouchers through
  it. The remedy is `owner remove-vouchers`, which takes off the marked
  instance and every other one of the file; each command says so for as
  long as the account has it
  ([#776](https://github.com/postcryptum-research/agent-keys/issues/776)).

How a mark is kept right [V `mobile/owner-core/tests/withdrawn.rs`,
`contracts/test/DeployScript.t.sol`, `contracts/test/DeploymentsRecord.t.sol`]:

- It is keyed by the module's address, not by its name in the file, so it
  stays with the instance when a redeploy moves that instance's key to
  `<name>V<n>`. The deploy script carries the marks into the file it
  writes.
- It names an address the file records, once, and its reason is one line
  of at most 200 printable ASCII characters. A file that breaks this is
  refused by the CLI and fails the build of the apps: a mark that marks
  nothing would refuse nothing, without a word.
- It is written on this page too, with the address in full and the reason
  word for word, in the table of the chain it belongs to.

What a mark does not do. It reaches the tools with a release: the apps
embed the files, and the CLI takes the marks of its own build and those of
the file its config names, both, so an older file does not hide a mark of
the release. It does not stop an agent key used with other
software. What acts on chain is the guardian's pause and the owner's
rotation ([`PRODUCTION.md`](PRODUCTION.md)). The phone reads no chain and
keeps no list of mandates, so it meets a mandate still installed on a
withdrawn module only in an operation it is shown; `permission show` is
where an installed mandate is read.

**No module is withdrawn** on any of the five networks. [V 2026-12-19:
none of the five files has a `withdrawn` key]

## Base Sepolia (chain 84532)

### This project's contracts

| Contract | Address | What it is |
|---|---|---|
| `P256Validator` | [`0xb273D9a23DaAa333E64db1ab19777E10bAC621D1`](https://sepolia.basescan.org/address/0xb273D9a23DaAa333E64db1ab19777E10bAC621D1) | the owner key: the account's root validator |
| `P256RecoveryValidator` | [`0xDfAc574bC734652BBbaf830A539f597BeD47Cbd0`](https://sepolia.basescan.org/address/0xDfAc574bC734652BBbaf830A539f597BeD47Cbd0) | the cold recovery key, granted only `changeRootValidator` |
| `TimelockedP256RecoveryValidator` | [`0x197D696d5f8001ECFFA033B6c90f5Df5398290Be`](https://sepolia.basescan.org/address/0x197D696d5f8001ECFFA033B6c90f5Df5398290Be) | the recovery key behind a delay the owner chose, between 10 minutes and 30 days: a takeover is started on chain and can be made only once the delay has passed; granted only `changeRootValidator` |
| `P256Signer` | [`0xDe183670683619450b54123e5E922a8A59750493`](https://sepolia.basescan.org/address/0xDe183670683619450b54123e5E922a8A59750493) | the agent key, as one Kernel permission |
| `AgentPolicy` | [`0xa644A43C5D1AdF2fa719A3eF4892751fFA8918f8`](https://sepolia.basescan.org/address/0xa644A43C5D1AdF2fa719A3eF4892751fFA8918f8) | the agent's mandate: targets, caps, budget, window, payees, x402, a budget per period, orders and calls through a venue's decoder, limits per ERC-6909 id, shape judges, a guardian per mandate, one budget where the native token is an ERC-20 too, the counts of an ended installation carried to the next at a rotation (#287), totals over a mandate's life (#470), no validator of the account and no install hook of a module among a mandate's targets (#495), every token and id paid to a list or to nobody, a ceiling on the price per gas and the paymasters a mandate names (#514), the native charge of a reclaimed x402 payment returned (AK8-11) |
| `PolicyInstall` | [`0xF85106135c2becaE384C19677927099beC784B7b`](https://sepolia.basescan.org/address/0xF85106135c2becaE384C19677927099beC784B7b) | the policy's install code, with `setGuardian` and `pause`: the policy runs it by DELEGATECALL; nobody calls it (`INSTALL()` on the policy answers it) |
| `PolicyViews` | [`0xc68dDe069E874E59d4d05a3FB107F1e593d67c7b`](https://sepolia.basescan.org/address/0xc68dDe069E874E59d4d05a3FB107F1e593d67c7b) | the policy's views: the policy's fallback runs it by DELEGATECALL; nobody calls it (`VIEWS()` on the policy answers it) |
| `PolicyRecords` | [`0xB057b23cd583D79B44205454533c847FaF17fbD3`](https://sepolia.basescan.org/address/0xB057b23cd583D79B44205454533c847FaF17fbD3) | the registration of x402 authorizations and of a venue's orders, and the reclaim of an authorization: the policy runs it by DELEGATECALL; nobody calls it (`RECORDS()` on the policy answers it) |
| `SafeShapes` | [`0xCAa4Cfcf96fF2069d4A158C5df625963854dBD14`](https://sepolia.basescan.org/address/0xCAa4Cfcf96fF2069d4A158C5df625963854dBD14) | the shape judge for Safes: where the calls inside a Safe transaction and a `multiSend` batch lie; a mandate pins it by address and code hash |
| `SafeNonceAssert` | [`0x1Ae2E92D00Ec0520dBbF9f6e20bc18C9B9CefCD0`](https://sepolia.basescan.org/address/0x1Ae2E92D00Ec0520dBbF9f6e20bc18C9B9CefCD0) | the replay guard of an agent's Safe transaction |
| `CowSwapDecoder` | [`0x1b002dBb3E58f00de2de635B4A79D0B339F8495a`](https://sepolia.basescan.org/address/0x1b002dBb3E58f00de2de635B4A79D0B339F8495a) | reads a CoW Swap order for the policy |
| `OneInchLimitOrderDecoder` | [`0x9bDa51b71b09422521973d2cddaa1502871E4cFf`](https://sepolia.basescan.org/address/0x9bDa51b71b09422521973d2cddaa1502871E4cFf) | reads a 1inch limit order for the policy |
| `SwapRouter02Decoder` | [`0x6fcc3076ae3A61fD5861a286f922B2b44407eE98`](https://sepolia.basescan.org/address/0x6fcc3076ae3A61fD5861a286f922B2b44407eE98) | judges a swap at Uniswap's SwapRouter02, which the account makes itself |
| `CallRulesDecoder` for Aave V3's pool | [`0x14b82e2cBF35926B6221d008e5A89DB1BD5D4887`](https://sepolia.basescan.org/address/0x14b82e2cBF35926B6221d008e5A89DB1BD5D4887) | holds each argument of a call at the pool to the owner's rule (`callRulesAaveV3Pool` in the file) |
| `CallRulesDecoder` for CCTP's messenger | [`0xC5135aC6A911B692173F2626dD57ff1D80d16F62`](https://sepolia.basescan.org/address/0xC5135aC6A911B692173F2626dD57ff1D80d16F62) | the same for Circle's `TokenMessengerV2` (`callRulesCctpMessenger` in the file) |
| `SeaportBidDecoder` | [`0xD15ebf123367FCa1fdb97034d2f18E3DA5108DD7`](https://sepolia.basescan.org/address/0xD15ebf123367FCa1fdb97034d2f18E3DA5108DD7) | reads a bid for an NFT at Seaport for the policy; a mandate of bids is made and revoked by the CLI and shown by the phone (core 0.3.12 on); no tool of ours builds a bid ([#322](https://github.com/postcryptum-research/agent-keys/issues/322)) |
| `GatewayIntentDecoder` | [`0xB203b623D276c6655d7EB472511956E80cdc4cf0`](https://sepolia.basescan.org/address/0xB203b623D276c6655d7EB472511956E80cdc4cf0) | judges a transfer at Circle's Gateway (a burn intent of the account) and a deposit into its wallet for the policy (`gatewayIntentDecoder` in the file); the phone shows its mandates from core 0.3.18 on |
| `WhitelistPaymaster` | [`0x38Ee9954eF664b6B5CEA0106bba6392E0551410a`](https://sepolia.basescan.org/address/0x38Ee9954eF664b6B5CEA0106bba6392E0551410a) | a gas sponsor with a budget per account; owner [`0x52370eE170c0E2767B32687166791973a0dE7966`](https://sepolia.basescan.org/address/0x52370eE170c0E2767B32687166791973a0dE7966) |
| `DemoCounter` | [`0x8BD66c1d311Dd290565D20f4e99d7CFD6B7E70F3`](https://sepolia.basescan.org/address/0x8BD66c1d311Dd290565D20f4e99d7CFD6B7E70F3) | a demo target, with no rights over anything |
| `X402ChannelDecoder` | [`0x7e20036d0fA06E975AF51a729f2C7370f61029e3`](https://sepolia.basescan.org/address/0x7e20036d0fA06E975AF51a729f2C7370f61029e3) | judges a deposit into a payment channel of x402's `batch-settlement` scheme, and its withdrawal, for the policy (`x402ChannelDecoder` in the file); the phone shows its mandates from core 0.4.4 on |
| `VoucherValidator` | [`0xfd7dA8ce089d9Fb911690a491bA2C0DF55c685A6`](https://sepolia.basescan.org/address/0xfd7dA8ce089d9Fb911690a491bA2C0DF55c685A6) | answers for the vouchers an agent signs on such channels, up to what the mandate was charged for; installed once an account by its owner; it reads the `AgentPolicy` and the `P256Signer` of this table |

As commit `3b9ce1a843149b4bc276110018a649c45d702728` builds them, every contract
at `VERSION` 0.1.0, deployed with `contracts/script/Deploy.s.sol` and
`REDEPLOY=true` by `0x52370eE170c0E2767B32687166791973a0dE7966`,
each through the CREATE2 deployer, every transaction successful.

On 2027-01-01, the nine whose code that commit builds anew since the redeploy of
2026-12-31, and `VoucherValidator`, whose creation code holds the policy's
address:

| Contract | Transaction | Block | Time (UTC) | Gas used (limit) |
|---|---|---|---|---|
| `P256RecoveryValidator` | [`0xa005d3e7ab600c7bf5c4c051487e4e3ae4f247c04fc91350310d2d6208ff51b9`](https://sepolia.basescan.org/tx/0xa005d3e7ab600c7bf5c4c051487e4e3ae4f247c04fc91350310d2d6208ff51b9) | 79500261 | 2027-01-01 16:45:21 | 471,535 (625,762) |
| `PolicyInstall` | [`0xde1bf586bd53227435fc8b88634b9f3e2ef05ff41c6649ada49c27f6c8eb3393`](https://sepolia.basescan.org/tx/0xde1bf586bd53227435fc8b88634b9f3e2ef05ff41c6649ada49c27f6c8eb3393) | 79500265 | 2027-01-01 16:45:21 | 3,227,743 (4,265,706) |
| `PolicyRecords` | [`0xa3a3443b52c32eebd025d99c38e78b1afa756ea3c4433622944a8185d43d7f22`](https://sepolia.basescan.org/tx/0xa3a3443b52c32eebd025d99c38e78b1afa756ea3c4433622944a8185d43d7f22) | 79500269 | 2027-01-01 16:45:22 | 1,828,796 (2,418,209) |
| `AgentPolicy` | [`0x4e8c4ef696d40bbfd638b28f4e9cfb1795e84a7a08342386fd3ca1e0bb1e977d`](https://sepolia.basescan.org/tx/0x4e8c4ef696d40bbfd638b28f4e9cfb1795e84a7a08342386fd3ca1e0bb1e977d) | 79500274 | 2027-01-01 16:45:23 | 2,929,978 (3,872,468) |
| `CowSwapDecoder` | [`0x3ca607852b3cc9e5af9cb07e5a079f2bf2f485ae0efc4b17962cf37059d35af4`](https://sepolia.basescan.org/tx/0x3ca607852b3cc9e5af9cb07e5a079f2bf2f485ae0efc4b17962cf37059d35af4) | 79500278 | 2027-01-01 16:45:24 | 814,797 (1,079,085) |
| `OneInchLimitOrderDecoder` | [`0x7d28bc170e416887c386ebbdc6d35287fe011fc94ef76a8d890710f3def952ef`](https://sepolia.basescan.org/tx/0x7d28bc170e416887c386ebbdc6d35287fe011fc94ef76a8d890710f3def952ef) | 79500282 | 2027-01-01 16:45:25 | 769,566 (1,019,352) |
| `SwapRouter02Decoder` | [`0xe0e26b381ceb7a18bdfe18f1cce68f6ba5d0ed5892c5eabeb8f0a154cf343e32`](https://sepolia.basescan.org/tx/0xe0e26b381ceb7a18bdfe18f1cce68f6ba5d0ed5892c5eabeb8f0a154cf343e32) | 79500286 | 2027-01-01 16:45:26 | 611,306 (810,348) |
| `SeaportBidDecoder` | [`0x1d9cba32f6bf2c7f1a8e32bbc43fca09eaed33d6bf639161a8936f0ea2522ab4`](https://sepolia.basescan.org/tx/0x1d9cba32f6bf2c7f1a8e32bbc43fca09eaed33d6bf639161a8936f0ea2522ab4) | 79500291 | 2027-01-01 16:45:27 | 1,198,360 (1,585,633) |
| `GatewayIntentDecoder` | [`0xe97297677feea7e0207c14e4870f75eccf0d38822c0ef14f0d0beccf4245fe52`](https://sepolia.basescan.org/tx/0xe97297677feea7e0207c14e4870f75eccf0d38822c0ef14f0d0beccf4245fe52) | 79500295 | 2027-01-01 16:45:27 | 1,025,301 (1,357,085) |
| `VoucherValidator` | [`0x4e7780c8e486be08940c256364db3fa87d0382e6d472980eea43cd882436f970`](https://sepolia.basescan.org/tx/0x4e7780c8e486be08940c256364db3fa87d0382e6d472980eea43cd882436f970) | 79500299 | 2027-01-01 16:45:28 | 986,813 (1,306,256) |

On 2026-12-31, from commit `4f608cd8eeb52f84671d4c1648e93f3a981e44a5`, the
others: that commit builds them as this one does, so the redeploy of 2027-01-01
found each at its address and left it.

| Contract | Transaction | Block | Time (UTC) | Gas used (limit) |
|---|---|---|---|---|
| `P256Validator` | [`0xcdf29d51d94b5c1bf20c092bbcf814c957184164501997c5a8e60f18ed7f4fa7`](https://sepolia.basescan.org/tx/0xcdf29d51d94b5c1bf20c092bbcf814c957184164501997c5a8e60f18ed7f4fa7) | 78962659 | 2026-12-31 10:53:20 | 396,622 (526,830) |
| `TimelockedP256RecoveryValidator` | [`0x9767dcd5b2b5dcf7df62ed3078df25d46fec7a28ee3bbaa11315037324902f33`](https://sepolia.basescan.org/tx/0x9767dcd5b2b5dcf7df62ed3078df25d46fec7a28ee3bbaa11315037324902f33) | 78962667 | 2026-12-31 10:53:22 | 755,724 (1,001,072) |
| `P256Signer` | [`0x63dd98c89efb501f09ee4aaa1f9137b7462992dbc36fd9cd24dca16805a674dd`](https://sepolia.basescan.org/tx/0x63dd98c89efb501f09ee4aaa1f9137b7462992dbc36fd9cd24dca16805a674dd) | 78962671 | 2026-12-31 10:53:23 | 445,089 (590,837) |
| `SafeNonceAssert` | [`0xee31db63d98f8a741a439f22f39f3ef536062857462466b80762dad2f219cb2f`](https://sepolia.basescan.org/tx/0xee31db63d98f8a741a439f22f39f3ef536062857462466b80762dad2f219cb2f) | 78962675 | 2026-12-31 10:53:23 | 135,212 (178,687) |
| `SafeShapes` | [`0x50ae29cdea35b1e767b58878fef52792f6cd0519e5ae0b146d0a00a0601710dd`](https://sepolia.basescan.org/tx/0x50ae29cdea35b1e767b58878fef52792f6cd0519e5ae0b146d0a00a0601710dd) | 78962679 | 2026-12-31 10:53:24 | 570,463 (756,410) |
| `PolicyViews` | [`0x82e3c27ba4903948cd93311a42e4b1e67a1c529a57e3cb563922001af191128f`](https://sepolia.basescan.org/tx/0x82e3c27ba4903948cd93311a42e4b1e67a1c529a57e3cb563922001af191128f) | 78962687 | 2026-12-31 10:53:26 | 1,119,782 (1,481,859) |
| `DemoCounter` | [`0x86a22532f70ebb185d66a6c9f8eb313f6897cdc28fac9dbad195791764fa5e3c`](https://sepolia.basescan.org/tx/0x86a22532f70ebb185d66a6c9f8eb313f6897cdc28fac9dbad195791764fa5e3c) | 78962700 | 2026-12-31 10:53:28 | 124,800 (163,641) |
| `WhitelistPaymaster` | [`0x8c6bb8d6eb1c06e1d8daf13df0641e83f4d719ba9fc8dbcfffb75537c45d1135`](https://sepolia.basescan.org/tx/0x8c6bb8d6eb1c06e1d8daf13df0641e83f4d719ba9fc8dbcfffb75537c45d1135) | 78962705 | 2026-12-31 10:53:29 | 660,989 (875,962) |
| `X402ChannelDecoder` | [`0x935252d0ff8bc1991fd0d75e7c548721c2d323efaa746ad93f489e65812e0313`](https://sepolia.basescan.org/tx/0x935252d0ff8bc1991fd0d75e7c548721c2d323efaa746ad93f489e65812e0313) | 78962730 | 2026-12-31 10:53:34 | 990,575 (1,311,224) |

The decoders of rules are not part of the deploy script and stay as they were
(`contracts/script/DeployCallRules.s.sol`). Their transactions, of 2026-11-27:

| Contract | Transaction |
|---|---|
| `CallRulesDecoder` for Aave V3's pool | [`0xfebd467d74a117af218586b2b3a8ad2d0a109763486879d6042e742f10906320`](https://sepolia.basescan.org/tx/0xfebd467d74a117af218586b2b3a8ad2d0a109763486879d6042e742f10906320) |
| `CallRulesDecoder` for CCTP's messenger | [`0x117b3c7a5b47c05bda5cca9ab15a7a4d29c35597bd849c5d31544140b1f3f687`](https://sepolia.basescan.org/tx/0x117b3c7a5b47c05bda5cca9ab15a7a4d29c35597bd849c5d31544140b1f3f687) |

[V] **The code,** read from each chain on 2027-01-01, after that chain's
transactions, through a node the broadcast did not use. These have the same code
on every chain that has them:

| Contract | Runtime code | Its keccak hash |
|---|---|---|
| `AgentPolicy` | 13,203 bytes | `0x1df307c45b3999d8e7e7726d5cc2ef85d4e37bc60711a655c6381f08e9473599` |
| `PolicyInstall` | 14,659 bytes | `0x4fa6125e4621e10e84da11430ba654f5987ae453c0825bacfd7bdd2153b09292` |
| `PolicyViews` | 4,921 bytes | `0x3c5d8c01c8a06e3b2a8fe4c3afc9422a69a8f7faf9956fed2b94c91b4bc9d26d` |
| `PolicyRecords` | 8,196 bytes | `0x0f4c8c9d28551b2e76bdd8e9a7a7df726760900f14a648e0b93ddba10c70f454` |
| `SafeShapes` | 2,387 bytes | `0x207ed8b8691dcbe2de023cf786e4a1bf28d2e59f863e13e5eef7dd38e8af5133` |
| `P256Validator` | 1,586 bytes | `0x31d4f7107aa35ab79f825913c332787d2422575f9a5f8129f7e183faa3a04c35` |
| `P256RecoveryValidator` | 1,932 bytes | `0x06ab061e9a1fd9758aeaf14b0847e28742af3281f2a4601a1fce4cbb014b1935` |
| `TimelockedP256RecoveryValidator` | 3,235 bytes | `0x06f7aa94937d72efa086ad0d7e35351c6e3e704f99ecce9f7611fc640714a646` |
| `P256Signer` | 1,810 bytes | `0x51ec4691b9b915e052e9f48fe768b7b553e0ed043eb0514df4995b52fd8a8b3b` |
| `VoucherValidator` | 4,278 bytes | `0x2e5d2d9ae02d5fd6cc8e76d48f57829d76f93c842868a25c855e14f98a6329bc` |
| `SafeNonceAssert` | 377 bytes | `0x2a3c5e1128cce13c51a0f1b47ba9296db8f0b8834e8ea1b4723edc8aba33149f` |
| `WhitelistPaymaster` | 2,642 bytes | `0x77c6a4e1483a7fafa1fe7049debcfa30b14092e60d768b2cd13a666da0ba52f4` |
| `DemoCounter` | 329 bytes | `0x3d37e1d958cc74045d88d16c19e6b219de305d3ff29e9380a0162ab34b161343` |

Each is what commit `3b9ce1a843149b4bc276110018a649c45d702728` builds, byte for byte
outside its immutable slots, and those were read through its getters: the policy
answers `NONCE_ASSERT()`, `INSTALL()`, `VIEWS()` and `RECORDS()` with the
addresses of the table above, `VoucherValidator` answers `POLICY()` and `SIGNER()`
with this policy and this signer, the paymaster `entryPoint()` and `owner()`, the
delayed recovery validator `MIN_DELAY()` with 600, and every contract `VERSION()`
with 0.1.0. The CLI's test fixtures hold the same code
(`scripts/test-fixtures.py`), and the phone's build names the policy and
`SafeShapes` with these hashes.

[V] **The venue decoders' code,** read on 2027-01-01: the build's outside the
immutable slots, which hold this chain's venue, spender and signing domains, and
the hash the phone's build names, from core 0.4.6 on for the decoders of that day
and from core 0.4.4 on for the others. Each answers `venue()` and
`spender()` with the contracts of the last table of this chain.

| Contract | Runtime code | Its keccak hash |
|---|---|---|
| `CowSwapDecoder` | 3,476 bytes | `0x253d66312a115db447f08a27a3f93fa2b1358874ca610695e68cfa513c5965e3` |
| `OneInchLimitOrderDecoder` | 3,167 bytes | `0xdc6fb04d58cde22af1804dbd079d0b799fbd1c6c4843b3a3f38a2d2c0f12d0d4` |
| `SwapRouter02Decoder` | 2,555 bytes | `0x2023430144987208a23ca08ceca42834f0f28f53449d8f60f1b46ed8609955ad` |
| `SeaportBidDecoder` | 4,985 bytes | `0x89e310f49a243fb29175436c92e980ced6c33a5cc6ecbfe040a623a8465756a1` |
| `GatewayIntentDecoder` | 4,391 bytes | `0x6d05650ce63e275b8f87685b8558f8262b69f4baaec33fb5feaf38eb64417b57` |
| `X402ChannelDecoder` | 4,122 bytes | `0x01879facc9b776795d3e96190eb18fe61895e6acdc70c3c42e106962127e7eda` |

No source was submitted to the explorer with the redeploy.

`contracts/deployments/84532.enclave.json`, the variant the Secure Enclave
runs use ([`SECURE_ENCLAVE.md`](SECURE_ENCLAVE.md)), names the same current
instances. The paymaster it named before the one of 2026-11-25 is
`whitelistPaymasterV2` there: `0x05a97329397200dF8795A882da0b5b1aD894EB97`, owner
`0x52370eE170c0E2767B32687166791973a0dE7966`.

### Earlier instances, still recorded

| Name in the file | Address | First recorded | With |
|---|---|---|---|
| `agentPolicyV20` | [`0x21DD7663E60edbf40d8EE6C7c0f77F821F8174f3`](https://sepolia.basescan.org/address/0x21DD7663E60edbf40d8EE6C7c0f77F821F8174f3) | 2026-12-31, `4f608cd8eeb52f84671d4c1648e93f3a981e44a5` (built from; transaction below) | it asks a venue's decoder for `venue()` and `spender()` again at each registration and each reclaim, where the current one judges by what install kept, and it does not refuse by a rule of its own a call a decoder judged at the account or at the policy (#817). It answers for an ended installation's counts and totals, so a rotation off it carries them |
| `policyInstallV6` | [`0x505E7d9Cd593995F97830be300E71F719d5397EB`](https://sepolia.basescan.org/address/0x505E7d9Cd593995F97830be300E71F719d5397EB) | 2026-12-31, `4f608cd8eeb52f84671d4c1648e93f3a981e44a5` (built from; transaction below) | the install code of `agentPolicyV20`, replaced with it: it takes a shape judge named twice in one mandate (#819) |
| `policyRecordsV3` | [`0xC9DBE8adb0B4b99Fe466e8cBeF34cAf31Ac1812F`](https://sepolia.basescan.org/address/0xC9DBE8adb0B4b99Fe466e8cBeF34cAf31Ac1812F) | 2026-12-31, `4f608cd8eeb52f84671d4c1648e93f3a981e44a5` (built from; transaction below) | the records code of `agentPolicyV20`, replaced with it (#817) |
| `p256RecoveryValidatorV5` | [`0x0fe27896f355Ff1116e0D4861C6fB94746AA14C4`](https://sepolia.basescan.org/address/0x0fe27896f355Ff1116e0D4861C6fB94746AA14C4) | 2026-12-31, `4f608cd8eeb52f84671d4c1648e93f3a981e44a5` (built from; transaction below) | before it is the account's root it accepts from the recovery key any call whose selector the owner granted to it, and so a takeover that names another validator of the account (#816); a key on it takes the account over as before |
| `cowSwapDecoderV2` | [`0xAEF952C21B998D595e49Fc2ee8b3835405076DA0`](https://sepolia.basescan.org/address/0xAEF952C21B998D595e49Fc2ee8b3835405076DA0) | 2026-12-31, `4f608cd8eeb52f84671d4c1648e93f3a981e44a5` (built from; transaction below) | its `judge` accepts a pair with a token at the zero address, under a config that lists one (#820) |
| `oneInchLimitOrderDecoderV2` | [`0x31874ceCB1772ef309AE608960699a29e17fCf04`](https://sepolia.basescan.org/address/0x31874ceCB1772ef309AE608960699a29e17fCf04) | 2026-12-31, `4f608cd8eeb52f84671d4c1648e93f3a981e44a5` (built from; transaction below) | its `judge` accepts a pair with a token at the zero address, under a config that lists one (#820) |
| `swapRouter02DecoderV2` | [`0x8E41C8078Ad38A93C3cCC8BE16730fdFfa40b730`](https://sepolia.basescan.org/address/0x8E41C8078Ad38A93C3cCC8BE16730fdFfa40b730) | 2026-12-31, `4f608cd8eeb52f84671d4c1648e93f3a981e44a5` (built from; transaction below) | its `judge` accepts a pair with a token at the zero address, under a config that lists one (#820) |
| `seaportBidDecoderV2` | [`0x5E79B32F4173C3a6F933f7e0a0b79de4bc564194`](https://sepolia.basescan.org/address/0x5E79B32F4173C3a6F933f7e0a0b79de4bc564194) | 2026-12-31, `4f608cd8eeb52f84671d4c1648e93f3a981e44a5` (built from; transaction below) | its `judge` accepts a pair with a token at the zero address, under a config that lists one (#820) |
| `gatewayIntentDecoderV2` | [`0x3a125c17660468F6f9F6F5757865dF26899bCdf9`](https://sepolia.basescan.org/address/0x3a125c17660468F6f9F6F5757865dF26899bCdf9) | 2026-12-31, `4f608cd8eeb52f84671d4c1648e93f3a981e44a5` (built from; transaction below) | its `judge` accepts a route without a minter or a destination token, under a config that lists one (#820) |
| `voucherValidatorV1` | [`0x06ba489DDe06CAc102082aC6a769F3906AC4597a`](https://sepolia.basescan.org/address/0x06ba489DDe06CAc102082aC6a769F3906AC4597a) | 2026-12-31, `4f608cd8eeb52f84671d4c1648e93f3a981e44a5` (built from; transaction below) | it answers for `agentPolicyV20`, replaced with it; the same source |
| `agentPolicyV19` | [`0x6C7D35414A2A3Fa1e7C3aa2AeB8f060bed52FF37`](https://sepolia.basescan.org/address/0x6C7D35414A2A3Fa1e7C3aa2AeB8f060bed52FF37) | 2026-12-24, `e43ff74dccabb8be9e9c46a72bed673f30c915d6` (built from; transaction below) | it announces an x402 payment, an order or a judged call when the operation runs and not where validation books it (#702), and it has no refund from a venue and refuses a call that names no amount (#674). It answers for an ended installation's counts and totals, so a rotation off it carries them |
| `policyInstallV5` | [`0x33Ea6608713c08197CD604008eFBF11f6399253E`](https://sepolia.basescan.org/address/0x33Ea6608713c08197CD604008eFBF11f6399253E) | 2026-12-22, `fd7833891db5a21163feeb7060dca434ccfb4d82` (built from; transaction below) | the install code of `agentPolicyV19`, replaced with it |
| `policyViewsV1` | [`0xE0A2D6Dc64b9DEE5C4FE23e45Ff51ABd56c8c660`](https://sepolia.basescan.org/address/0xE0A2D6Dc64b9DEE5C4FE23e45Ff51ABd56c8c660) | 2026-12-22, `fd7833891db5a21163feeb7060dca434ccfb4d82` (built from; transaction below) | the views' code of `agentPolicyV19`, replaced with it |
| `policyRecordsV2` | [`0x931204F9968676DcBd6F458eBb31b24CCb4bE1F4`](https://sepolia.basescan.org/address/0x931204F9968676DcBd6F458eBb31b24CCb4bE1F4) | 2026-12-24, `e43ff74dccabb8be9e9c46a72bed673f30c915d6` (built from; transaction below) | the records code of `agentPolicyV19`, replaced with it |
| `p256ValidatorV4` | [`0xcF7EC314c43E801c358e6e9F23Af183740aDF26e`](https://sepolia.basescan.org/address/0xcF7EC314c43E801c358e6e9F23Af183740aDF26e) | 2026-12-24, `e43ff74dccabb8be9e9c46a72bed673f30c915d6` (built from; transaction below) | the redeploy: the same source, compiled through solc's IR since |
| `p256RecoveryValidatorV4` | [`0x44fA0e3F00Cca36cb81fB66bb5941528a44A49c4`](https://sepolia.basescan.org/address/0x44fA0e3F00Cca36cb81fB66bb5941528a44A49c4) | 2026-12-24, `e43ff74dccabb8be9e9c46a72bed673f30c915d6` (built from; transaction below) | the redeploy: the same source, compiled through solc's IR since |
| `timelockedP256RecoveryValidatorV1` | [`0x3c7DcC103baEeaeBC43b648dB0484f0aC7D88860`](https://sepolia.basescan.org/address/0x3c7DcC103baEeaeBC43b648dB0484f0aC7D88860) | 2026-12-24, `e43ff74dccabb8be9e9c46a72bed673f30c915d6` (built from; transaction below) | the redeploy: the same source, compiled through solc's IR since |
| `p256SignerV4` | [`0x45bEDc30Fa5096c71A989006aB96d3268974538F`](https://sepolia.basescan.org/address/0x45bEDc30Fa5096c71A989006aB96d3268974538F) | 2026-12-24, `e43ff74dccabb8be9e9c46a72bed673f30c915d6` (built from; transaction below) | the redeploy: the same source, compiled through solc's IR since |
| `safeNonceAssertV2` | [`0x29f600cBcdC5221a63bD5c88F4a75E20c5CBe219`](https://sepolia.basescan.org/address/0x29f600cBcdC5221a63bD5c88F4a75E20c5CBe219) | 2026-11-25, `772e8f1608bcdf8bc966cb81ef27c7446c0677d0` (built from; transaction below) | the redeploy: the same source, compiled through solc's IR since |
| `safeShapesV1` | [`0xd1c99a6756b691F606a7B97AEF4f1cc8A4d700Ad`](https://sepolia.basescan.org/address/0xd1c99a6756b691F606a7B97AEF4f1cc8A4d700Ad) | 2026-11-28, `0359e51a09c18f1e93902587fc8373c4350668da` (built from; transaction below) | the redeploy: the same source, compiled through solc's IR since |
| `demoCounterV2` | [`0x29da894F3E456CAC92b3EC76710524E74411E99f`](https://sepolia.basescan.org/address/0x29da894F3E456CAC92b3EC76710524E74411E99f) | 2026-11-25, `772e8f1608bcdf8bc966cb81ef27c7446c0677d0` (built from; transaction below) | the redeploy: the same source, compiled through solc's IR since |
| `whitelistPaymasterV3` | [`0x657792557C1D40f2Da031FD7aB277078D2c0a4cb`](https://sepolia.basescan.org/address/0x657792557C1D40f2Da031FD7aB277078D2c0a4cb) | 2026-11-25, `772e8f1608bcdf8bc966cb81ef27c7446c0677d0` (built from; transaction below) | the redeploy: the same source, compiled through solc's IR since; owner [`0x52370eE170c0E2767B32687166791973a0dE7966`](https://sepolia.basescan.org/address/0x52370eE170c0E2767B32687166791973a0dE7966) |
| `cowSwapDecoderV1` | [`0x42F62bF7134F5eF6d46d4BC07d806E77D1Df641a`](https://sepolia.basescan.org/address/0x42F62bF7134F5eF6d46d4BC07d806E77D1Df641a) | 2026-11-25, `772e8f1608bcdf8bc966cb81ef27c7446c0677d0` (built from; transaction below) | the redeploy: the same source, compiled through solc's IR since |
| `oneInchLimitOrderDecoderV1` | [`0xAD754dA240f27dCe0cF79F6d323e56d5C29D08E6`](https://sepolia.basescan.org/address/0xAD754dA240f27dCe0cF79F6d323e56d5C29D08E6) | 2026-11-27, `b11adb7cf2dcb2660b4c93c81c62f8945e246706` (built from; transaction below) | the redeploy: the same source, compiled through solc's IR since |
| `swapRouter02DecoderV1` | [`0xB29a80662d989c1C0E73dB824cD82d5890e795bC`](https://sepolia.basescan.org/address/0xB29a80662d989c1C0E73dB824cD82d5890e795bC) | 2026-11-27, `b11adb7cf2dcb2660b4c93c81c62f8945e246706` (built from; transaction below) | the redeploy: the same source, compiled through solc's IR since |
| `seaportBidDecoderV1` | [`0x713165a6157a4B2952A775A9D1C9948D9a703128`](https://sepolia.basescan.org/address/0x713165a6157a4B2952A775A9D1C9948D9a703128) | 2026-11-27, `b11adb7cf2dcb2660b4c93c81c62f8945e246706` (built from; transaction below) | the redeploy: the same source, compiled through solc's IR since |
| `gatewayIntentDecoderV1` | [`0x2404898Ca32b6c05EB3F0f33cA6a034F69661099`](https://sepolia.basescan.org/address/0x2404898Ca32b6c05EB3F0f33cA6a034F69661099) | 2026-12-19, `3630cd648b3997e4dd52773f757c4cb44c30619f` (built from; transaction below) | the redeploy: the same source, compiled through solc's IR since |
| `agentPolicyV1` | [`0x12854c1C0ce3F7506065111f9d8f73EF19CeD1c7`](https://sepolia.basescan.org/address/0x12854c1C0ce3F7506065111f9d8f73EF19CeD1c7) | 2026-10-20, `2759d0e3a06505a5d5d1d44aae95ef050b7cc814` | the first instance, with the agent account of phase 2 |
| `agentPolicyV2` | [`0xEA80a8bd8a02930b1218fE6cDeF5fE712C52F6C0`](https://sepolia.basescan.org/address/0xEA80a8bd8a02930b1218fE6cDeF5fE712C52F6C0) | 2026-10-20, `791ac53b201cd381e966db1964d3448d3db52928` | recorded in the same commit as `agentPolicyV3`, which superseded it the same day |
| `agentPolicyV3` | [`0x460fD3bcfE23985Bcd5E05bbdb68Ec1789529E24`](https://sepolia.basescan.org/address/0x460fD3bcfE23985Bcd5E05bbdb68Ec1789529E24) | 2026-10-20, `791ac53b201cd381e966db1964d3448d3db52928` | Safe transactions and MultiSend batches held to the mandate |
| `agentPolicyV4` | [`0x3f590A5879B5f28466b6DAeF69FfA9777f84b424`](https://sepolia.basescan.org/address/0x3f590A5879B5f28466b6DAeF69FfA9777f84b424) | 2026-10-20, `96d56ada9969304afafdddc126129dd472febea0` | the fixes of the audit of 2026-10-20 |
| `agentPolicyV5` | [`0xe0f3C8B707Dceff7299DD8E95D57b30aFE0B7c2d`](https://sepolia.basescan.org/address/0xe0f3C8B707Dceff7299DD8E95D57b30aFE0B7c2d) | 2026-10-20, `b0734b16c92b52bf7e7f28d9f7141569d61af856` | mandate time windows |
| `agentPolicyV6` | [`0x8347dBC3d7A71DAFDeED5975ce85638494865F73`](https://sepolia.basescan.org/address/0x8347dBC3d7A71DAFDeED5975ce85638494865F73) | 2026-10-21, `662d77c07cec515dbf93c6aeb8a8c7c7790fb62d` | x402 payments from the agent account |
| `agentPolicyV7` | [`0xdd544A6F0220778Fff16F51B468656e73E32ae85`](https://sepolia.basescan.org/address/0xdd544A6F0220778Fff16F51B468656e73E32ae85) | 2026-11-10, `0e368bdc8f5b593844ec0a75bfc0e056993ea650` | the forbidden-target guard (#11) |
| `agentPolicyV8` | [`0x2E6F47B2F3d0F3E6071eCdBc0b445a2B26d23D95`](https://sepolia.basescan.org/address/0x2E6F47B2F3d0F3E6071eCdBc0b445a2B26d23D95) | 2026-11-20, `933b3d27f3d3bb74d94e535ca815f4765c821912` | payee lists and the per-operation token cap (#66, #76, #79) |
| `agentPolicyV9` | [`0x12b7E79974CC4F4181a40Aa11f9d3170018ae0E2`](https://sepolia.basescan.org/address/0x12b7E79974CC4F4181a40Aa11f9d3170018ae0E2) | 2026-11-21, `50a95a679cb44963263ba97aeb264c421277a323` | storage owned by the account (#83); no budget per period and no venues |
| `agentPolicyV10` | [`0x6b8F14421007FC49251F6B2d48071795A077B2D8`](https://sepolia.basescan.org/address/0x6b8F14421007FC49251F6B2d48071795A077B2D8) | 2026-11-25, `772e8f1608bcdf8bc966cb81ef27c7446c0677d0` (built from; transaction [`0x885578ae77e16c4428481f37b176d9562f223583f3201b5026e067e49ecfc031`](https://sepolia.basescan.org/tx/0x885578ae77e16c4428481f37b176d9562f223583f3201b5026e067e49ecfc031)) | carries #190: a Safe transaction with a nonzero `safeTxGas` lets its inner call fail without reverting the operation; replaced the same day by the instance of #191. Not for a mandate with a Safe |
| `agentPolicyV11` | [`0xe52825D44396d72cA17adF0c0260d468e94F8C94`](https://sepolia.basescan.org/address/0xe52825D44396d72cA17adF0c0260d468e94F8C94) | 2026-11-25, `60e773be7c7f071a4e5a69f84e7af3697092a4ef` (built from; transaction [`0x274bf3dbc4a9745bd743d58499a5b7864a2964bb18c85d3913941b5859b4377a`](https://sepolia.basescan.org/tx/0x274bf3dbc4a9745bd743d58499a5b7864a2964bb18c85d3913941b5859b4377a)) | the fix of #190 (#191); without the batch rule of #206: a batch's pointer array is not held within its `executionData`. What that leaves open is on [`THIRD_PARTIES.md`](THIRD_PARTIES.md); replaced on 2026-11-26 |
| `agentPolicyV12` | [`0x530DD3C000b3939294072409834c4c4dd160BCd9`](https://sepolia.basescan.org/address/0x530DD3C000b3939294072409834c4c4dd160BCd9) | 2026-11-26, `e48b93e001f34f460bd4845d231b8e0ee5d26ad6` (built from; transaction [`0x25bbc3e45e38284145b6cd59690d55091ebf64a525f066ad8b1c30c2dc766a0b`](https://sepolia.basescan.org/tx/0x25bbc3e45e38284145b6cd59690d55091ebf64a525f066ad8b1c30c2dc766a0b)) | the batch rule of #206, and everything master has. It has no call that a venue's decoder judged (#222): a swap at a router and a call held to rules need the instance of 2026-11-27, which replaced it that day. No fault is known in it |
| `agentPolicyV13` | [`0xdA16ba0d5C8aC6D5599A444c1e1e3bCD6c97c0C6`](https://sepolia.basescan.org/address/0xdA16ba0d5C8aC6D5599A444c1e1e3bCD6c97c0C6) | 2026-11-27, `b11adb7cf2dcb2660b4c93c81c62f8945e246706` (built from; transaction [`0xfd9abba93d061fe39ad0902d080706cfa4fada916665186c6eaf313a72abeb23`](https://sepolia.basescan.org/tx/0xfd9abba93d061fe39ad0902d080706cfa4fada916665186c6eaf313a72abeb23)) | the whole policy with calls a venue's decoder judges (#222). Before the fix of #244 (gas past the native budget through a paymaster field naming the zero address) and before the division (#251): no shape judges, no guardian, no one budget. Replaced on 2026-11-28 |
| `agentPolicyV14` | [`0xB9028D3f62B18c2673e7139D7beCa63Dbd5c9cdF`](https://sepolia.basescan.org/address/0xB9028D3f62B18c2673e7139D7beCa63Dbd5c9cdF) | 2026-11-28, `0359e51a09c18f1e93902587fc8373c4350668da` (built from; transaction [`0x270e043999c0b42c926815bf583c21360215676f5d27d8c668a887f3c36c0fc8`](https://sepolia.basescan.org/tx/0x270e043999c0b42c926815bf583c21360215676f5d27d8c668a887f3c36c0fc8)) | the divided policy (#251). Before the guards of #282 and #285, the judge's gas bound (#263) and the view of who paused (#264); it has no views of its counts, so a rotation off it carries nothing (#287) |
| `policyInstallV1` | [`0x4Ff335c1811c6cDfF6CA228f3C438175B2985218`](https://sepolia.basescan.org/address/0x4Ff335c1811c6cDfF6CA228f3C438175B2985218) | 2026-11-28, `0359e51a09c18f1e93902587fc8373c4350668da` (created by `agentPolicyV14` in its transaction) | the install code of `agentPolicyV14` |
| `agentPolicyV15` | [`0xA093527dD217A4BA397D611F3c3F161358fEEC9c`](https://sepolia.basescan.org/address/0xA093527dD217A4BA397D611F3c3F161358fEEC9c) | 2026-12-03, `db685896acc99c6197cf970369921c4ba6c9011f` (built from; transaction [`0x216eca67ca520e40de4d5ee0923a16672a88708c34d357403ea8c7dedb6d55fb`](https://sepolia.basescan.org/tx/0x216eca67ca520e40de4d5ee0923a16672a88708c34d357403ea8c7dedb6d55fb)) | the divided policy with the guards of #282 and #285, the judge's gas bound (#263), the view of who paused (#264) and the views of its counts, so a rotation off it carries them (#287). Before the totals over a mandate's life (#470): it refuses the twenty-one-word install form. Replaced on 2026-12-17 |
| `policyInstallV2` | [`0x3c47a6353D173A369436D5b8617D6AC817c86A45`](https://sepolia.basescan.org/address/0x3c47a6353D173A369436D5b8617D6AC817c86A45) | 2026-12-03, `db685896acc99c6197cf970369921c4ba6c9011f` (created by `agentPolicyV15` in its transaction) | the install code of `agentPolicyV15` |
| `agentPolicyV16` | [`0x0cE01e5dC94cCa22db64D9c846ccfb9a5F4B35Aa`](https://sepolia.basescan.org/address/0x0cE01e5dC94cCa22db64D9c846ccfb9a5F4B35Aa) | 2026-12-17, `bcc8515366bd6f62193537a0f008fc70e5c269dd` (built from; transaction [`0x710f6659a51b1c2efc0bac22ac1740f113cf0c28f30f6ee31e1bd54c4f7cd8aa`](https://sepolia.basescan.org/tx/0x710f6659a51b1c2efc0bac22ac1740f113cf0c28f30f6ee31e1bd54c4f7cd8aa)) | the divided policy with totals over a mandate's life (#470) and the views of its counts and totals, so a rotation off it carries them. Before the target rule of #495: it lets a mandate name a validator the account has installed, and a module's `onInstall` and `onUninstall`. Replaced on 2026-12-18 |
| `policyInstallV3` | [`0xC2e068259b443bfE291453f6762F2e8A89a1a428`](https://sepolia.basescan.org/address/0xC2e068259b443bfE291453f6762F2e8A89a1a428) | 2026-12-17, `bcc8515366bd6f62193537a0f008fc70e5c269dd` (created by `agentPolicyV16` in its transaction) | the install code of `agentPolicyV16` |
| `agentPolicyV17` | [`0x1fCc37F0227046d939cccb04D7Fb89C1774603B4`](https://sepolia.basescan.org/address/0x1fCc37F0227046d939cccb04D7Fb89C1774603B4) | 2026-12-18, `a6315cf4c74c4d297c589c1c4ceb3a4ce9e37495` (built from; transaction [`0xcf1822be204ae1b4fa51271203a7387a78ffaa711e402e518f3ce895f398a962`](https://sepolia.basescan.org/tx/0xcf1822be204ae1b4fa51271203a7387a78ffaa711e402e518f3ce895f398a962)) | the target rule of #495, beside totals over a mandate's life and the views of its counts and totals, so a rotation off it carries them. Before the rules of #514: it installs a token or an id without a payee list, holds no ceiling on the price per gas and names no paymaster. Replaced on 2026-12-22 |
| `policyInstallV4` | [`0xdaf2F1FE1793A7c551F09dCe6b9731A99c90913b`](https://sepolia.basescan.org/address/0xdaf2F1FE1793A7c551F09dCe6b9731A99c90913b) | 2026-12-18, `a6315cf4c74c4d297c589c1c4ceb3a4ce9e37495` (created by `agentPolicyV17` in its transaction) | the install code of `agentPolicyV17` |
| `agentPolicyV18` | [`0x7F6a41092352164d66F0be0D0a5Da7e8df56CD17`](https://sepolia.basescan.org/address/0x7F6a41092352164d66F0be0D0a5Da7e8df56CD17) | 2026-12-22, `fd7833891db5a21163feeb7060dca434ccfb4d82` (built from; transaction [`0x7fa5be76b132cc019d8325cd074e9b03b23ac39ccedc9f448497c712128f3a81`](https://sepolia.basescan.org/tx/0x7fa5be76b132cc019d8325cd074e9b03b23ac39ccedc9f448497c712128f3a81)) | the policy in four contracts, with the rules of #514 beside the target rule of #495, totals over a mandate's life and the views of its counts and totals, so a rotation off it carries them. Its records code returns the token's charge alone when an x402 payment is reclaimed (AK8-11); this chain has no native face. Replaced on 2026-12-24 |
| `policyRecordsV1` | [`0xBd9882aDC5dacF0c7B4B7aC1a19cE0fceD7dd008`](https://sepolia.basescan.org/address/0xBd9882aDC5dacF0c7B4B7aC1a19cE0fceD7dd008) | 2026-12-22, `fd7833891db5a21163feeb7060dca434ccfb4d82` (built from; transaction [`0x955678fd82a0c79deaac80e683feb96aa6cef63feaee6ed19a83f111fec85238`](https://sepolia.basescan.org/tx/0x955678fd82a0c79deaac80e683feb96aa6cef63feaee6ed19a83f111fec85238)) | the records code of `agentPolicyV18` |
| `p256ValidatorV1` | [`0xDe1Af9b0Fcc5Dda03380b069F26EA2bfbd3c24D1`](https://sepolia.basescan.org/address/0xDe1Af9b0Fcc5Dda03380b069F26EA2bfbd3c24D1) | 2026-10-20, `2759d0e3a06505a5d5d1d44aae95ef050b7cc814` | the first owner-key validator |
| `p256ValidatorV2` | [`0xdA4cd5c37a5B888826A7A9e09dF6A9033A1550c2`](https://sepolia.basescan.org/address/0xdA4cd5c37a5B888826A7A9e09dF6A9033A1550c2) | 2026-10-20, `96d56ada9969304afafdddc126129dd472febea0` | the fixes of the audit of 2026-10-20 |
| `p256ValidatorV3` | [`0x9b6f7A83e10F3360af6B34F672c0AC5295f72d63`](https://sepolia.basescan.org/address/0x9b6f7A83e10F3360af6B34F672c0AC5295f72d63) | 2026-11-25, `772e8f1608bcdf8bc966cb81ef27c7446c0677d0` (built from; transaction [`0x17b09e1bb3e937b2ebb9381be132a9c7f8191f31b486bf3cc4b381f6a56355a5`](https://sepolia.basescan.org/tx/0x17b09e1bb3e937b2ebb9381be132a9c7f8191f31b486bf3cc4b381f6a56355a5)) | the owner-key validator of the redeploy of 2026-11-25. Before the rule of #577: it stores the curve's point with x = 0 at install and then reads it as no key. Replaced on 2026-12-24 |
| `p256SignerV1` | [`0x68544284bfDbbd6bDB9F6A1D80D05C387015daA9`](https://sepolia.basescan.org/address/0x68544284bfDbbd6bDB9F6A1D80D05C387015daA9) | 2026-10-20, `2759d0e3a06505a5d5d1d44aae95ef050b7cc814` | the first agent-key signer |
| `p256SignerV2` | [`0xa19e6061b1C193573e5fe46c39363FfDd5CCA22E`](https://sepolia.basescan.org/address/0xa19e6061b1C193573e5fe46c39363FfDd5CCA22E) | 2026-10-20, `96d56ada9969304afafdddc126129dd472febea0` | the fixes of the audit of 2026-10-20 |
| `p256SignerV3` | [`0xd88d25Ca3e042A28893781935756ee90Bc2d2769`](https://sepolia.basescan.org/address/0xd88d25Ca3e042A28893781935756ee90Bc2d2769) | 2026-11-25, `772e8f1608bcdf8bc966cb81ef27c7446c0677d0` (built from; transaction [`0x2bd74f20bf982107a19b97f4ac50de16c583aa45aec5eb0af127be94fb215333`](https://sepolia.basescan.org/tx/0x2bd74f20bf982107a19b97f4ac50de16c583aa45aec5eb0af127be94fb215333)) | the agent-key signer of the redeploy of 2026-11-25. Before the rule of #577: it stores the curve's point with x = 0 at install and then reads it as no key. Replaced on 2026-12-24 |
| `p256RecoveryValidatorV1` | [`0xe1dcC2CC7F5D01931d8Ee2c00A8c2f555b0dA64D`](https://sepolia.basescan.org/address/0xe1dcC2CC7F5D01931d8Ee2c00A8c2f555b0dA64D) | 2026-10-20, `3a0126cbe21f4b2bf7ebb20fce5f98604078cd57` | the first recovery validator |
| `p256RecoveryValidatorV2` | [`0x63dd80Fc5E109A44fd179F85050487E02c5e6958`](https://sepolia.basescan.org/address/0x63dd80Fc5E109A44fd179F85050487E02c5e6958) | 2026-10-20, `3a0126cbe21f4b2bf7ebb20fce5f98604078cd57` | recorded in the same commit as `p256RecoveryValidatorV1`, which it superseded the same day |
| `p256RecoveryValidatorV3` | [`0xb7a06e6c7B5cC9852578EF89f38d161C31218047`](https://sepolia.basescan.org/address/0xb7a06e6c7B5cC9852578EF89f38d161C31218047) | 2026-11-25, `772e8f1608bcdf8bc966cb81ef27c7446c0677d0` (built from; transaction [`0x2c74c492e604d31ac3c0322e26c2d1150491d17a3a794e0c2cc68d6baf221598`](https://sepolia.basescan.org/tx/0x2c74c492e604d31ac3c0322e26c2d1150491d17a3a794e0c2cc68d6baf221598)) | the recovery validator of the redeploy of 2026-11-25. Before the rule of #577: it stores the curve's point with x = 0 at install and then reads it as no key. Replaced on 2026-12-24 |
| `safeNonceAssertV1` | [`0xC14AbFF54D40f4DAf665391E0B7079bd53EB8279`](https://sepolia.basescan.org/address/0xC14AbFF54D40f4DAf665391E0B7079bd53EB8279) | 2026-10-20, `96d56ada9969304afafdddc126129dd472febea0` | the first replay guard |
| `whitelistPaymasterV1` | [`0xe314e95bef9b891c48429aD127D79e601240BB52`](https://sepolia.basescan.org/address/0xe314e95bef9b891c48429aD127D79e601240BB52) | 2026-10-20, `0efbeec32d31d1e92333265d0042c1b49672e763` | the first sponsor paymaster |
| `whitelistPaymasterV2` | [`0x50Ab706dA586895D5775a1e51DcF1a66eAaAE001`](https://sepolia.basescan.org/address/0x50Ab706dA586895D5775a1e51DcF1a66eAaAE001) | 2026-10-20, `96d56ada9969304afafdddc126129dd472febea0` | owner [`0xDf52800CfeBc64951816F958c4E12fD68E4dCC22`](https://sepolia.basescan.org/address/0xDf52800CfeBc64951816F958c4E12fD68E4dCC22) |
| `demoCounterV1` | [`0xD2Adc331B867435b82Ceba1D4f7f715eeF9FdbC1`](https://sepolia.basescan.org/address/0xD2Adc331B867435b82Ceba1D4f7f715eeF9FdbC1) | 2026-10-20, `2759d0e3a06505a5d5d1d44aae95ef050b7cc814` | the first demo target |

[V] First recorded: the commit that added the address to
`contracts/deployments/84532.json` (`git log -S <address>`); for
`agentPolicyV10` to `agentPolicyV18`, `policyRecordsV1`, `p256ValidatorV3`,
`p256RecoveryValidatorV3` and `p256SignerV3`, the commit each was built from. The
code of the first two was compared on chain on 2026-11-25 with that build,
of the third on 2026-11-26 and of the fourth on 2026-11-27: equal outside
the immutable slots. Those of `agentPolicyV15` to `agentPolicyV18` have
the hashes given above for the policies of 2026-12-03, 2026-12-17,
2026-12-18 and 2026-12-22.

[V] The instances the redeploy replaced (`agentPolicyV9`, `p256ValidatorV2`,
`p256RecoveryValidatorV2`, `p256SignerV2`, `safeNonceAssertV1`,
`whitelistPaymasterV2`, `demoCounterV1`) are built from commit
`175acbf3a3127e804a45a3e4dd097165f0a4c922`: compared on chain on 2026-11-24
against a build of it (`docs/ARCHITECTURE.md`, Phase 1). Four contracts are
equal byte for byte: `P256Validator`, `P256RecoveryValidator`, `P256Signer`
and `SafeNonceAssert`. `AgentPolicy` and `WhitelistPaymaster` are equal
outside their immutable slots. `DemoCounter` was deployed before metadata was
turned off: its code is that build's followed by solc's metadata.

What the instances of 2026-11-28 change against them [V `git diff` and `git log`
of `contracts/src` from `175acbf3a3127e804a45a3e4dd097165f0a4c922` to
`0359e51a09c18f1e93902587fc8373c4350668da`]: every contract gains `VERSION`;
`P256Validator` and `P256Signer` take install data of the exact length only
(#154); `AgentPolicy` brings the budget per period and venues (#80), an x402
refund only of the token that was charged (#134), the venue's spender
refused as a target (#149), and then:
- a signed x402 authorization needs an expiry, and a Safe's delegatecall
  target is held to the allow-list (#169);
- a call made through Kernel's hook (`executeUserOp`) is judged as the call
  inside it (#172);
- no standing allowances: an allowance or an operator grant the agent gives
  must be withdrawn later in the same operation (#174, #185);
- a period's end bounded, a metered function allowed only on a token with a
  limit, and operator grants (ERC-721 and ERC-1155) held like allowances
  (#181);
- a guarded Safe's addresses read as whole words (#183);
- ERC-6909 grants held like allowances and ERC-777's operator grant refused
  (#185), and limits per ERC-6909 id (#187);
- a Safe transaction's `safeTxGas` and `baseGas` must be 0, as its
  `gasPrice` is, so that the Safe reverts with its inner call (#191, fixing
  #190);
- a batch's pointer array must end within its `executionData`, so that the
  policy and the account read every call of a batch from the same bytes
  (#206);
- a call that a venue's decoder judged: the account makes it itself, in the
  leg right after its registration, and no other call passes in that place
  (#222); a decoder's "not before" holds for a call as for an order (#228);
- no gas past the native budget through a paymaster field that names the
  zero address (#244);
- the division (#251): the install in `PolicyInstall`, a Safe transaction
  and a batch read by the shape judge the mandate pins, and a guardian per
  mandate who may pause a judge or a venue of it, a pause that voids the
  venue's orders registered before it (#259), and one budget where the
  native token is an ERC-20 too (#261).

#### The instances of 2026-12-31 that the redeploy of 2027-01-01 replaced

As commit `4f608cd8eeb52f84671d4c1648e93f3a981e44a5` built them, deployed on
2026-12-31 with the contracts of that day that stay, by
`0x52370eE170c0E2767B32687166791973a0dE7966`, each through the CREATE2 deployer,
every transaction successful:

| Contract | Transaction | Block | Time (UTC) | Gas used (limit) |
|---|---|---|---|---|
| `P256RecoveryValidator` | [`0xafaeec2a990d0068cc88d78288e65e272220089676c884545fea718abfcff6ca`](https://sepolia.basescan.org/tx/0xafaeec2a990d0068cc88d78288e65e272220089676c884545fea718abfcff6ca) | 78962663 | 2026-12-31 10:53:21 | 387,313 (514,536) |
| `PolicyInstall` | [`0xe01f9f25e37bda41028607c4bad0c9e8bdb4bc9a3007b88342cb188528ddfd79`](https://sepolia.basescan.org/tx/0xe01f9f25e37bda41028607c4bad0c9e8bdb4bc9a3007b88342cb188528ddfd79) | 78962683 | 2026-12-31 10:53:25 | 3,190,237 (4,216,175) |
| `PolicyRecords` | [`0x38997608675a271477b0c095a04b444b608d8cde44fad5875ac0e682a751dff9`](https://sepolia.basescan.org/tx/0x38997608675a271477b0c095a04b444b608d8cde44fad5875ac0e682a751dff9) | 78962691 | 2026-12-31 10:53:27 | 1,860,627 (2,460,246) |
| `AgentPolicy` | [`0xa60381942e3a5ab13f9818b78ef9160e0e068928378aa9380a5fdeceaf2aba65`](https://sepolia.basescan.org/tx/0xa60381942e3a5ab13f9818b78ef9160e0e068928378aa9380a5fdeceaf2aba65) | 78962695 | 2026-12-31 10:53:27 | 2,922,803 (3,862,992) |
| `CowSwapDecoder` | [`0x08fe7ef3bd38a5369680ae722763411caf2693f35bf749774e2a790161d46a7a`](https://sepolia.basescan.org/tx/0x08fe7ef3bd38a5369680ae722763411caf2693f35bf749774e2a790161d46a7a) | 78962709 | 2026-12-31 10:53:30 | 803,307 (1,063,912) |
| `OneInchLimitOrderDecoder` | [`0x91f87aa75288beae9f3880cb6f19b92abda1de308f851db4b1eadb7d15c05535`](https://sepolia.basescan.org/tx/0x91f87aa75288beae9f3880cb6f19b92abda1de308f851db4b1eadb7d15c05535) | 78962713 | 2026-12-31 10:53:31 | 758,082 (1,004,186) |
| `SwapRouter02Decoder` | [`0x43a64791fd981c4d2b6c88d0a99db88c3958637e69d80c610edd4296818d6192`](https://sepolia.basescan.org/tx/0x43a64791fd981c4d2b6c88d0a99db88c3958637e69d80c610edd4296818d6192) | 78962717 | 2026-12-31 10:53:32 | 599,850 (795,219) |
| `SeaportBidDecoder` | [`0xecaadd7a638cfc1af78b07dad6633dc32cd7f559b92a197cfd9797530b39c93b`](https://sepolia.basescan.org/tx/0xecaadd7a638cfc1af78b07dad6633dc32cd7f559b92a197cfd9797530b39c93b) | 78962721 | 2026-12-31 10:53:33 | 1,186,731 (1,570,275) |
| `GatewayIntentDecoder` | [`0x7a69e51594b63938e66eab007d7398e8857c9d67a610e57a003b563b176736a4`](https://sepolia.basescan.org/tx/0x7a69e51594b63938e66eab007d7398e8857c9d67a610e57a003b563b176736a4) | 78962726 | 2026-12-31 10:53:34 | 1,014,687 (1,343,067) |
| `VoucherValidator` | [`0x569df1649cbe354e846d20396712be6d7900c8701bbc88cc10b8546bd8f07eaf`](https://sepolia.basescan.org/tx/0x569df1649cbe354e846d20396712be6d7900c8701bbc88cc10b8546bd8f07eaf) | 78962734 | 2026-12-31 10:53:35 | 986,813 (1,306,256) |

[V] Their code, as read from this chain on 2026-12-31 after its transactions:

| Contract | Runtime code | Its keccak hash |
|---|---|---|
| `AgentPolicy` | 13,170 bytes | `0x4bbb5759e8abb8da14bfc985f01d7f56dab438b6c689e917f5f1135a6a65c3c5` |
| `PolicyInstall` | 14,484 bytes | `0xf4af3c729c41ffa2ba028389302e9f3ca75007b1c295f0a6d639ac76110745a4` |
| `PolicyRecords` | 8,343 bytes | `0x7e06d1644cfbad10c70140ecee01079ba34bc645c3d19d6f8e3a4348b7092a62` |
| `P256RecoveryValidator` | 1,543 bytes | `0x0de082da493fff966ab8227a18f4070bcf0d8a1d0d933fa684d2e29421a7e8f7` |
| `CowSwapDecoder` | 3,423 bytes | `0xda6c42d7999e2444eb96cdbd62f7067d19ceebd069eecc166ed813e1f9bcb31d` |
| `OneInchLimitOrderDecoder` | 3,114 bytes | `0x670dbeca5808e77d11e06fc921a4ab1a259da90573c3c9fd054252f89e5f31c9` |
| `SwapRouter02Decoder` | 2,502 bytes | `0x19ca509168d962e54bd18297dd5dd141bf1b3d65ef069d49dd4ec465ace8847f` |
| `SeaportBidDecoder` | 4,932 bytes | `0x3f44367ed35494c126e97337c952ac85cac9d7590707566d03c33816df1530e3` |
| `GatewayIntentDecoder` | 4,342 bytes | `0x8b8edca83989d1314aca3646673ea3c2b4e8ea3a8d30e6617a0a988734d9cb38` |
| `VoucherValidator` | 4,278 bytes | `0xa8d2740ccd890d71de7c665d078b56028eabf73881b0e3cb0e7d27215f8e9ec9` |

What each lacks is in the table above.

#### The instances current until 2026-12-31, as they were deployed and read back

As commit `e43ff74dccabb8be9e9c46a72bed673f30c915d6` built them, every contract
at `VERSION` 0.1.0, deployed with `contracts/script/Deploy.s.sol` and
`REDEPLOY=true`, and the two decoders of rules with
`contracts/script/DeployCallRules.s.sol`.

Deployed by `0x52370eE170c0E2767B32687166791973a0dE7966`, each through the
CREATE2 deployer, every transaction successful: `AgentPolicy`,
`PolicyRecords`, the three modules that hold keys and
`TimelockedP256RecoveryValidator` on 2026-12-24, `PolicyInstall` and
`PolicyViews` on 2026-12-22, `GatewayIntentDecoder` on 2026-12-19,
`SafeShapes` on 2026-11-28, the five venue decoders on 2026-11-27, the
rest on 2026-11-25.

| Contract | Built from | Transaction |
|---|---|---|
| `PolicyInstall` | `fd78338` | [`0xf857da8b5abd7bc2138549db50970da0784585b5088c6762fb0f1545ea13bb52`](https://sepolia.basescan.org/tx/0xf857da8b5abd7bc2138549db50970da0784585b5088c6762fb0f1545ea13bb52) |
| `PolicyViews` | `fd78338` | [`0xb55ef11c5444928242cc6f13d1089dd4ebdb2e0990d09a9495bcc1a8c1250690`](https://sepolia.basescan.org/tx/0xb55ef11c5444928242cc6f13d1089dd4ebdb2e0990d09a9495bcc1a8c1250690) |
| `PolicyRecords` | `e43ff74` | [`0x375695256463ea9b0bdfac96489634713bc6f93d565ff303bcca5343a5678d7c`](https://sepolia.basescan.org/tx/0x375695256463ea9b0bdfac96489634713bc6f93d565ff303bcca5343a5678d7c) |
| `AgentPolicy` | `e43ff74` | [`0x187618e6323843199b16a4e820c47b280914001be1eaf8d7ab7b730c97266f43`](https://sepolia.basescan.org/tx/0x187618e6323843199b16a4e820c47b280914001be1eaf8d7ab7b730c97266f43) |
| `SafeShapes` | `0359e51` | [`0x6dd26abcd614d9ac6f1c5444f46390be09ec17f1b63cf9ba030cadfbffd9db1f`](https://sepolia.basescan.org/tx/0x6dd26abcd614d9ac6f1c5444f46390be09ec17f1b63cf9ba030cadfbffd9db1f) |
| `P256Validator` | `e43ff74` | [`0x1c48ef7f918adace917746063dea3b102ca50095da3045200bc3ab19de112826`](https://sepolia.basescan.org/tx/0x1c48ef7f918adace917746063dea3b102ca50095da3045200bc3ab19de112826) |
| `P256RecoveryValidator` | `e43ff74` | [`0x2b64ff16ee65eed999bc3d72125fccd64f8180604a3c8d174bbba9179c287abc`](https://sepolia.basescan.org/tx/0x2b64ff16ee65eed999bc3d72125fccd64f8180604a3c8d174bbba9179c287abc) |
| `TimelockedP256RecoveryValidator` | `e43ff74` | [`0x919c60c47f2870ad31ecef0a846a30fab9fd9c06da303e3b71d1b917331f6d6e`](https://sepolia.basescan.org/tx/0x919c60c47f2870ad31ecef0a846a30fab9fd9c06da303e3b71d1b917331f6d6e) |
| `P256Signer` | `e43ff74` | [`0xc78849091c7aa49620ef147c36819f74367ab808dad82afd09b727b335c481a9`](https://sepolia.basescan.org/tx/0xc78849091c7aa49620ef147c36819f74367ab808dad82afd09b727b335c481a9) |
| `SafeNonceAssert` | `772e8f1` | [`0x93aed7d5f10a0dab31ad0f419d77433fcb72332a3e9e14afa21c72a03cc84581`](https://sepolia.basescan.org/tx/0x93aed7d5f10a0dab31ad0f419d77433fcb72332a3e9e14afa21c72a03cc84581) |
| `DemoCounter` | `772e8f1` | [`0x0d95768d66e519a7c1443dcf7d07a1cf747c47e618dd2932481c44d331a3c75a`](https://sepolia.basescan.org/tx/0x0d95768d66e519a7c1443dcf7d07a1cf747c47e618dd2932481c44d331a3c75a) |
| `WhitelistPaymaster` | `772e8f1` | [`0x7bfb78272819a92e3dc4e0224dc6898e0f9b27857b009dda3a5a3542b2255a28`](https://sepolia.basescan.org/tx/0x7bfb78272819a92e3dc4e0224dc6898e0f9b27857b009dda3a5a3542b2255a28) |
| `CowSwapDecoder` | `772e8f1` | [`0x91c71c7b01d236ad37f0e057783c3fbafc6993a6a895ecce40e8439e88658186`](https://sepolia.basescan.org/tx/0x91c71c7b01d236ad37f0e057783c3fbafc6993a6a895ecce40e8439e88658186) |
| `OneInchLimitOrderDecoder` | `b11adb7` | [`0x35e6c2f9125aeb77e85a6a315e88b9163d639b4ccebe76f50112915b5da40b22`](https://sepolia.basescan.org/tx/0x35e6c2f9125aeb77e85a6a315e88b9163d639b4ccebe76f50112915b5da40b22) |
| `SwapRouter02Decoder` | `b11adb7` | [`0x92703ef0f00f37b0a413bd971723d76fb1a9cad7de06f762f32697e3d567c7b4`](https://sepolia.basescan.org/tx/0x92703ef0f00f37b0a413bd971723d76fb1a9cad7de06f762f32697e3d567c7b4) |
| `SeaportBidDecoder` | `b11adb7` | [`0x081120f1da1344640157c28b2bc823e584512400dc89bb4b19adeafa8fe15553`](https://sepolia.basescan.org/tx/0x081120f1da1344640157c28b2bc823e584512400dc89bb4b19adeafa8fe15553) |
| `GatewayIntentDecoder` | `3630cd6` | [`0x0f9590a658e1310470f2b228d737f7c20a74e6db596987d4bc8036fdb11c4fbd`](https://sepolia.basescan.org/tx/0x0f9590a658e1310470f2b228d737f7c20a74e6db596987d4bc8036fdb11c4fbd) |

[V] **The policy, its parts, the modules that hold keys and the judge,**
read on each of the five chains (on 2026-12-24, after that chain's
transactions; `SafeShapes` before on 2026-11-28, and on BNB Smart Chain
testnet and Arbitrum Sepolia on 2026-12-19): `AgentPolicy` has 15,587 bytes
of code with the keccak hash
`0xc272c8f29659e782f17b8491e1f755b7000351073831ccd0ca7c68c7d6d05c54`,
`PolicyInstall` 19,410 bytes with
`0x848957cb7d42eb40b5cbf190dcd4d1ece07cc3df89dc6385b71a4ebe1a89f1f0`,
`PolicyViews` 5,481 bytes with
`0x18aa7c6436d6bad53ca6f6cfd04f5c991ee34fe1a3f7600a2093f550f30a6437`,
`PolicyRecords` 6,929 bytes with
`0x6b032b8e01e7891652d08fbe31f97e1dccd3b311c46a76ba4e05d254198defae`,
`P256Validator` 2,036 bytes with
`0xbaba978494e8179e4bb0aa990c4f7321b893c45fc0c1ce8d187ea43fb80eb177`,
`P256RecoveryValidator` 2,003 bytes with
`0x074da2346150289e27df6e93ea7b84de07f036c564a47a941154e144bcc02eb5`,
`TimelockedP256RecoveryValidator` 3,932 bytes with
`0x058c25d2a0d0d0f1f1dc5811d801ea42bb7b1105260848c56552f4904bddf7d4`,
`P256Signer` 2,407 bytes with
`0x7f682a53a4b298fbd456ec96af213e6e35631f945ade526a1ffe3a96177a8fce`, and
`SafeShapes` 2,844 bytes with
`0x45e87025657cb7ad918ab843712b72632308a29f59c4853a0f9881b8622bef08`, the
same on each chain. Each is the code of the CLI's test fixtures, which
`scripts/test-fixtures.py` holds to the build of `e43ff74dccabb8be9e9c46a72bed673f30c915d6`
with the policy's four immutables filled (the `SafeNonceAssert` above and
its three parts): the deployed code is that
build. The policy answers `INSTALL()`, `VIEWS()` and `RECORDS()` with its
parts' addresses and `VERSION()` with 0.1.0, and the phone's build names the
policy and `SafeShapes` with these code hashes.

[V] The policy of 2026-12-22 that it replaced, read on each of the five
chains that day: 15,587 bytes of code with the keccak hash
`0x86b563c16ae26ccba9f340632a06e357a0e7e87e987950ecdbb42943146bc289`, the
hash the phone's build names for it as a predecessor; its records code,
6,318 bytes with
`0x51c9d3c5b69a6a64bebe7758ad0b8d49bb5d16dd6a2dadad268b7e1b7290368e`.
The policy of 2026-12-18 before it, read on each of the three
chains that day and on the other two on 2026-12-19: 22,858 bytes of code
with the keccak hash
`0xd5db1d6ce1ad43fef4de69de6074a064a8f2e53c216c3f23994acde5a11a2f73`, the
hash the phone's build names for it as a predecessor; its install code,
17,628 bytes with
`0xebe861d243cb28b93e777f068b2fc0d9538e46f2fd453b237f3fecdb0047fad2`.
The policy of 2026-12-17 before it, read again on each of the
three chains on 2026-12-18: 22,745 bytes of code with the keccak hash
`0xd71d4d32001a03d77cadbb3884419a03584b92666f6d0ff9182114665cd584a2`, the
hash the phone's build names for it as a predecessor; its install code,
17,023 bytes with
`0x66156e8acd2649f0b657acbe5b50a6f19e82f3b4899103f51d10cac36e697afc`.
The policy of 2026-12-03 before it, read on each of the three chains on
2026-12-17 and again on 2026-12-18: 21,695 bytes of code with the keccak hash
`0x0216e9659b491254189203b180883fbeb70923758f428505aa9e8fe2e4dd73db`, the
hash the phone's build names for it as a predecessor; its install code,
14,761 bytes with
`0xa46f510713265c3fe55a32303b601c227534bec9f30a7362e86b8a4201a033a2`.

[V] The other instances, compared on chain on 2026-11-27 with the build of
`b11adb7cf2dcb2660b4c93c81c62f8945e246706`: `SafeNonceAssert` and
`DemoCounter` are equal byte for byte, and so were the `P256Validator`,
`P256RecoveryValidator` and `P256Signer` of that time, since replaced;
`WhitelistPaymaster`, `CowSwapDecoder`, the three
decoders new that day and the two decoders of rules are equal outside
their immutable slots. Each decoder answers `venue()` and
`spender()` with the contract the table of others' contracts below names
for it [V read on 2026-11-27]. The code hashes the phone's build names for
this chain's venues, each the keccak hash of the decoder's code read that
day: 1inch
`0xc92a126f6f7e1a4d7e23cb8ac0095583217cf70dee15ba725d437c9e1fb9f5e6`, the
swap decoder
`0xab35fcf0ec7fadd6334fee76ca12de98089a679071f24088508a5f74da2e02bd`, the
rules for Aave's pool
`0x9573c5a426dc99b7897b4ea34e3657bf513e1efd8af85cde845c3bbd4325bf26`, the
rules for CCTP's messenger
`0x225c3d4bd0bd706e394b6341124c19430e7e5ee807bd249e1687664a89aef79b`.

[V] **The Gateway intent decoder.** Read from the chain on 2026-12-19:
its transaction is in block 73778070, of 2026-12-19 10:51:22 UTC, sent by
the gas wallet to the CREATE2 deployer, and used 1,257,806 gas of a limit
of 1,664,139 (the chain's estimate, as the script took it); the receipt is
successful. The code at the address is 5,463 bytes with the keccak hash
`0x4377ac63cec36dd886588beee0a02e3614e9651a5816516128913df2df27ffee`, the
hash a rehearsal of the same deployment on a fork of this chain had that
day, and the hash the phone's build names for it from core 0.3.18 on.
`venue()` and `spender()` answer Circle's Gateway wallet
`0x0077777d7EBA4688BDeF3E311b846F25870A19B9`, `domain()` 6 (Circle's
domain of this chain, an immutable), `VERSION()` 0.1.0, `MAX_LIFE()` 3600,
`DOMAIN_SEPARATOR()` Gateway's
`0x23a37920eca61226c76d13c4462857a362147e4b18da665dba894fa297ae4f34`, and
`checkConfig` takes the config of the mandate the live probe ran under
(one route: USDC into Arc testnet, Circle's domain 26, at Gateway's minter,
to the account itself, at most 2.01 USDC of fee; an hour; deposits),
whose hash is
`0xf68baedf65a85b3b0ab0c31797d4bff76342ae582a28f421effdc041887e7253`
([`CIRCLE.md`](CIRCLE.md#gateway-both-ways-between-base-sepolia-and-arc-testnet-2026-12-19)).
The contract sources of `3630cd648b3997e4dd52773f757c4cb44c30619f` are
those of `bea2be51ba5be70d5e212ff704bc81d0b5d5fed4`, the master this record
was written on [V `git diff` of `contracts/src`, `contracts/script`,
`contracts/lib`, `foundry.toml` and `remappings.txt` between the two:
none]. No source was submitted to the explorer with it.

[V] **Sources on the explorer.** Since 2026-11-27 the explorer shows
verified source for the instances of that day and of 2026-11-25 (its
`getsourcecode` answers for each, compiler 0.8.38): those of 2026-11-27
from `b11adb7cf2dcb2660b4c93c81c62f8945e246706`, and the seven of
2026-11-25 from `60e773be7c7f071a4e5a69f84e7af3697092a4ef`, whose source
files for those seven are the same as at
`772e8f1608bcdf8bc966cb81ef27c7446c0677d0`, the commit they were deployed
from here [V `git diff` of `contracts/src` between the two: only
`AgentPolicy.sol` differs]. The three of 2026-11-28 since that day, from
`0359e51a09c18f1e93902587fc8373c4350668da` [V the explorer's answer
"Pass - Verified" to each submission]. For the policy of 2026-12-03 and its
install code no source was submitted from here, and for those of 2026-12-17,
of 2026-12-18, of 2026-12-22 and of 2026-12-24 none was submitted with the
broadcast [V each script's log]; whether the explorer shows one was not
checked for any of them.

### Contracts of others that the account uses

| Contract | Address | Whose |
|---|---|---|
| EntryPoint v0.7 | [`0x0000000071727De22E5E9d8BAf0edAc6f37da032`](https://sepolia.basescan.org/address/0x0000000071727De22E5E9d8BAf0edAc6f37da032) | eth-infinitism's canonical deployment |
| Kernel v3.3 implementation | [`0xd6CEDDe84be40893d153Be9d467CD6aD37875b28`](https://sepolia.basescan.org/address/0xd6CEDDe84be40893d153Be9d467CD6aD37875b28) | ZeroDev; each account is a proxy to it |
| Kernel v3.3 factory | [`0x2577507b78c2008Ff367261CB6285d44ba5eF2E9`](https://sepolia.basescan.org/address/0x2577507b78c2008Ff367261CB6285d44ba5eF2E9) | ZeroDev; derives an account's address from its data and salt |
| FactoryStaker | [`0xd703aaE79538628d27099B8c4f621bE4CCd142d5`](https://sepolia.basescan.org/address/0xd703aaE79538628d27099B8c4f621bE4CCd142d5) | ZeroDev; staked at the EntryPoint, it creates accounts through Kernel's factory (#102) |
| GPv2Settlement | [`0x9008D19f58AAbD9eD0D60971565AA8510560ab41`](https://sepolia.basescan.org/address/0x9008D19f58AAbD9eD0D60971565AA8510560ab41) | CoW Protocol; its vault relayer [`0xC92E8bdf79f0507f65a392b0ab4667716BFE0110`](https://sepolia.basescan.org/address/0xC92E8bdf79f0507f65a392b0ab4667716BFE0110) takes the sold tokens [V `vaultRelayer()` read on 2026-11-25] |
| 1inch's router (AggregationRouterV6) | [`0x111111125421cA6dc452d289314280a0f8842A65`](https://sepolia.basescan.org/address/0x111111125421cA6dc452d289314280a0f8842A65) | 1inch; it takes the sold tokens itself [V the decoder's `venue()` and `spender()`, 2026-11-27] |
| Uniswap's SwapRouter02 | [`0x94cC0AaC535CCDB3C01d6787D6413C739ae12bc4`](https://sepolia.basescan.org/address/0x94cC0AaC535CCDB3C01d6787D6413C739ae12bc4) | Uniswap; it takes the sold tokens itself [V as above] |
| Aave V3's pool | [`0x8bAB6d1b75f19e9eD9fCe8b9BD338844fF79aE27`](https://sepolia.basescan.org/address/0x8bAB6d1b75f19e9eD9fCe8b9BD338844fF79aE27) | Aave; it takes what is supplied itself [V as above] |
| CCTP's `TokenMessengerV2` | [`0x8FE6B999Dc680CcFDD5Bf7EB0974218be2542DAA`](https://sepolia.basescan.org/address/0x8FE6B999Dc680CcFDD5Bf7EB0974218be2542DAA) | Circle; it takes the USDC it burns itself [V as above] |
| Seaport 1.6 | [`0x0000000000000068F116a894984e2DB1123eB395`](https://sepolia.basescan.org/address/0x0000000000000068F116a894984e2DB1123eB395) | the marketplace protocol; a bid's tokens are taken by the conduit [`0x1E0049783F008A0085193E00003D00cd54003c71`](https://sepolia.basescan.org/address/0x1E0049783F008A0085193E00003D00cd54003c71) (OpenSea's) [V the decoder's `venue()` and `spender()`, 2026-11-27] |
| Circle's Gateway wallet | [`0x0077777d7EBA4688BDeF3E311b846F25870A19B9`](https://sepolia.basescan.org/address/0x0077777d7EBA4688BDeF3E311b846F25870A19B9) | Circle; it takes a deposit itself, and Circle burns there, on its own signature, what it has attested [V the decoder's `venue()` and `spender()`, and Circle's burn of the probe's transfer, 2026-12-19] |
| Circle's Gateway minter | [`0x0022222ABE238Cc2C7Bb1f21003F0a260052475B`](https://sepolia.basescan.org/address/0x0022222ABE238Cc2C7Bb1f21003F0a260052475B) | Circle; where the agent mints what Circle attested for a transfer from another chain (`gatewayMint`) [V the agent's two mints of 2026-12-19, [`CIRCLE.md`](CIRCLE.md#gateway-both-ways-between-base-sepolia-and-arc-testnet-2026-12-19)] |
| The escrow of x402's payment channels (`batch-settlement`) | [`0x4020074e9dF2ce1deE5A9C1b5c3f541D02a10003`](https://sepolia.basescan.org/address/0x4020074e9dF2ce1deE5A9C1b5c3f541D02a10003) | the scheme's own; the venue of the channels' decoder [V `venue()`, 2026-12-31] |
| Its collector, which brings a deposit in | [`0x4020806089470a89826cB9fB1f4059150b550004`](https://sepolia.basescan.org/address/0x4020806089470a89826cB9fB1f4059150b550004) | the same; that decoder's spender [V `spender()`, 2026-12-31] |

## Sepolia (chain 11155111)

The chain the trading mandate was first tried on, and where the first live
order was filled ([`TRADING_WALKTHROUGH.md`](TRADING_WALKTHROUGH.md)). The
tables are written from `contracts/deployments/11155111.json`.

### This project's contracts

| Contract | Address | What it is |
|---|---|---|
| `P256Validator` | [`0xb273D9a23DaAa333E64db1ab19777E10bAC621D1`](https://sepolia.etherscan.io/address/0xb273D9a23DaAa333E64db1ab19777E10bAC621D1) | the owner key: the account's root validator |
| `P256RecoveryValidator` | [`0xDfAc574bC734652BBbaf830A539f597BeD47Cbd0`](https://sepolia.etherscan.io/address/0xDfAc574bC734652BBbaf830A539f597BeD47Cbd0) | the cold recovery key, granted only `changeRootValidator` |
| `TimelockedP256RecoveryValidator` | [`0x197D696d5f8001ECFFA033B6c90f5Df5398290Be`](https://sepolia.etherscan.io/address/0x197D696d5f8001ECFFA033B6c90f5Df5398290Be) | the recovery key behind a delay the owner chose, between 10 minutes and 30 days: a takeover is started on chain and can be made only once the delay has passed; granted only `changeRootValidator` |
| `P256Signer` | [`0xDe183670683619450b54123e5E922a8A59750493`](https://sepolia.etherscan.io/address/0xDe183670683619450b54123e5E922a8A59750493) | the agent key, as one Kernel permission |
| `AgentPolicy` | [`0xa644A43C5D1AdF2fa719A3eF4892751fFA8918f8`](https://sepolia.etherscan.io/address/0xa644A43C5D1AdF2fa719A3eF4892751fFA8918f8) | the agent's mandate: targets, caps, budget, window, payees, x402, a budget per period, orders and calls through a venue's decoder, limits per ERC-6909 id, shape judges, a guardian per mandate, one budget where the native token is an ERC-20 too, the counts of an ended installation carried to the next at a rotation (#287), totals over a mandate's life (#470), no validator of the account and no install hook of a module among a mandate's targets (#495), every token and id paid to a list or to nobody, a ceiling on the price per gas and the paymasters a mandate names (#514), the native charge of a reclaimed x402 payment returned (AK8-11) |
| `PolicyInstall` | [`0xF85106135c2becaE384C19677927099beC784B7b`](https://sepolia.etherscan.io/address/0xF85106135c2becaE384C19677927099beC784B7b) | the policy's install code, with `setGuardian` and `pause`: the policy runs it by DELEGATECALL; nobody calls it (`INSTALL()` on the policy answers it) |
| `PolicyViews` | [`0xc68dDe069E874E59d4d05a3FB107F1e593d67c7b`](https://sepolia.etherscan.io/address/0xc68dDe069E874E59d4d05a3FB107F1e593d67c7b) | the policy's views: the policy's fallback runs it by DELEGATECALL; nobody calls it (`VIEWS()` on the policy answers it) |
| `PolicyRecords` | [`0xB057b23cd583D79B44205454533c847FaF17fbD3`](https://sepolia.etherscan.io/address/0xB057b23cd583D79B44205454533c847FaF17fbD3) | the registration of x402 authorizations and of a venue's orders, and the reclaim of an authorization: the policy runs it by DELEGATECALL; nobody calls it (`RECORDS()` on the policy answers it) |
| `SafeShapes` | [`0xCAa4Cfcf96fF2069d4A158C5df625963854dBD14`](https://sepolia.etherscan.io/address/0xCAa4Cfcf96fF2069d4A158C5df625963854dBD14) | the shape judge for Safes: where the calls inside a Safe transaction and a `multiSend` batch lie; a mandate pins it by address and code hash |
| `CowSwapDecoder` | [`0x1b002dBb3E58f00de2de635B4A79D0B339F8495a`](https://sepolia.etherscan.io/address/0x1b002dBb3E58f00de2de635B4A79D0B339F8495a) | reads a CoW Swap order for the policy |
| `OneInchLimitOrderDecoder` | [`0x9bDa51b71b09422521973d2cddaa1502871E4cFf`](https://sepolia.etherscan.io/address/0x9bDa51b71b09422521973d2cddaa1502871E4cFf) | reads a 1inch limit order for the policy |
| `SwapRouter02Decoder` | [`0xB8dfb83c6d218E01479A6e85AC4476E2127F2da7`](https://sepolia.etherscan.io/address/0xB8dfb83c6d218E01479A6e85AC4476E2127F2da7) | judges a swap at Uniswap's SwapRouter02, which the account makes itself |
| `CallRulesDecoder` for Aave V3's pool | [`0x112b620C87A7C4b9f53566dD422f20704140dbfe`](https://sepolia.etherscan.io/address/0x112b620C87A7C4b9f53566dD422f20704140dbfe) | holds each argument of a call at the pool to the owner's rule (`callRulesAaveV3Pool` in the file) |
| `CallRulesDecoder` for CCTP's messenger | [`0xC5135aC6A911B692173F2626dD57ff1D80d16F62`](https://sepolia.etherscan.io/address/0xC5135aC6A911B692173F2626dD57ff1D80d16F62) | the same for Circle's `TokenMessengerV2` (`callRulesCctpMessenger` in the file) |
| `CallRulesDecoder` for Compound v3's USDC market | [`0x467b0caE921ceEaf64D832eFD242A2260e057E60`](https://sepolia.etherscan.io/address/0x467b0caE921ceEaf64D832eFD242A2260e057E60) | the same for Compound's market [`0xAec1F48e02Cfb822Be958B68C7957156EB3F0b6e`](https://sepolia.etherscan.io/address/0xAec1F48e02Cfb822Be958B68C7957156EB3F0b6e) (`callRulesCompoundV3Usdc` in the file) |
| `CallRulesDecoder` for Uniswap v3's position manager | [`0x1CC3c09765f4867e440Dd9b7F61c227E2338e254`](https://sepolia.etherscan.io/address/0x1CC3c09765f4867e440Dd9b7F61c227E2338e254) | the same for the position manager [`0x1238536071E1c677A632429e3655c799b22cDA52`](https://sepolia.etherscan.io/address/0x1238536071E1c677A632429e3655c799b22cDA52) (`callRulesUniswapV3Positions` in the file) |
| `SeaportBidDecoder` | [`0xD15ebf123367FCa1fdb97034d2f18E3DA5108DD7`](https://sepolia.etherscan.io/address/0xD15ebf123367FCa1fdb97034d2f18E3DA5108DD7) | reads a bid for an NFT at Seaport for the policy; a mandate of bids is made and revoked by the CLI and shown by the phone (core 0.3.12 on); no tool of ours builds a bid ([#322](https://github.com/postcryptum-research/agent-keys/issues/322)) |
| `GatewayIntentDecoder` | [`0xB203b623D276c6655d7EB472511956E80cdc4cf0`](https://sepolia.etherscan.io/address/0xB203b623D276c6655d7EB472511956E80cdc4cf0) | judges a transfer at Circle's Gateway (a burn intent of the account) and a deposit into its wallet for the policy (`gatewayIntentDecoder` in the file); the phone shows its mandates on this chain from core 0.3.24 on |
| `SafeNonceAssert` | [`0x1Ae2E92D00Ec0520dBbF9f6e20bc18C9B9CefCD0`](https://sepolia.etherscan.io/address/0x1Ae2E92D00Ec0520dBbF9f6e20bc18C9B9CefCD0) | the replay guard of an agent's Safe transaction |
| `WhitelistPaymaster` | [`0x38Ee9954eF664b6B5CEA0106bba6392E0551410a`](https://sepolia.etherscan.io/address/0x38Ee9954eF664b6B5CEA0106bba6392E0551410a) | a gas sponsor with a budget per account; owner [`0x52370eE170c0E2767B32687166791973a0dE7966`](https://sepolia.etherscan.io/address/0x52370eE170c0E2767B32687166791973a0dE7966) |
| `DemoCounter` | [`0x8BD66c1d311Dd290565D20f4e99d7CFD6B7E70F3`](https://sepolia.etherscan.io/address/0x8BD66c1d311Dd290565D20f4e99d7CFD6B7E70F3) | a demo target, with no rights over anything |
| `X402ChannelDecoder` | [`0x83e9DB23711e90A011eB02730953523b187c4e6E`](https://sepolia.etherscan.io/address/0x83e9DB23711e90A011eB02730953523b187c4e6E) | judges a deposit into a payment channel of x402's `batch-settlement` scheme, and its withdrawal, for the policy (`x402ChannelDecoder` in the file); the phone shows its mandates from core 0.4.4 on |
| `VoucherValidator` | [`0xfd7dA8ce089d9Fb911690a491bA2C0DF55c685A6`](https://sepolia.etherscan.io/address/0xfd7dA8ce089d9Fb911690a491bA2C0DF55c685A6) | answers for the vouchers an agent signs on such channels, up to what the mandate was charged for; installed once an account by its owner; it reads the `AgentPolicy` and the `P256Signer` of this table |

As commit `3b9ce1a843149b4bc276110018a649c45d702728` builds them, every contract
at `VERSION` 0.1.0, deployed with `contracts/script/Deploy.s.sol` and
`REDEPLOY=true` by `0x52370eE170c0E2767B32687166791973a0dE7966`,
each through the CREATE2 deployer, every transaction successful. The same addresses as on Base
Sepolia where the creation code is the same; `SwapRouter02Decoder` and
`X402ChannelDecoder` are created with this chain's router and USDC, and have
other addresses, as the decoder of rules for Aave's pool has.

The chain runs Glamsterdam ([`REDEPLOY.md`](REDEPLOY.md)), which prices
state creation higher: the largest transaction of 2027-01-01, `PolicyInstall`'s,
used 22,884,567 gas of a limit of
30,225,195.

On 2027-01-01, the nine whose code that commit builds anew since the redeploy of
2026-12-31, and `VoucherValidator`, whose creation code holds the policy's
address:

| Contract | Transaction | Block | Time (UTC) | Gas used (limit) |
|---|---|---|---|---|
| `P256RecoveryValidator` | [`0x177ce725cf6e373fa42a731cd2f9258bab48cf5fc71563d53b5999515b5f9c00`](https://sepolia.etherscan.io/tx/0x177ce725cf6e373fa42a731cd2f9258bab48cf5fc71563d53b5999515b5f9c00) | 12456561 | 2027-01-01 16:48:24 | 3,199,061 (4,227,828) |
| `PolicyInstall` | [`0x66f25294e109779275a1232d9d2128dbbea40624242d9ff4c0be664ff8ba66b0`](https://sepolia.etherscan.io/tx/0x66f25294e109779275a1232d9d2128dbbea40624242d9ff4c0be664ff8ba66b0) | 12456562 | 2027-01-01 16:48:36 | 22,884,567 (30,225,195) |
| `PolicyRecords` | [`0x00e89e1798c630470edd63eafcbe4cecedc74f69436e32a677e93db9854834b7`](https://sepolia.etherscan.io/tx/0x00e89e1798c630470edd63eafcbe4cecedc74f69436e32a677e93db9854834b7) | 12456564 | 2027-01-01 16:49:36 | 12,888,618 (17,024,195) |
| `AgentPolicy` | [`0x262e3114d81923e9ca29e1828d6b821946ada359e8694ba2b69c4eae7fd49851`](https://sepolia.etherscan.io/tx/0x262e3114d81923e9ca29e1828d6b821946ada359e8694ba2b69c4eae7fd49851) | 12456565 | 2027-01-01 16:49:48 | 20,652,046 (27,276,849) |
| `CowSwapDecoder` | [`0xf1132d7c05727958c40d5b12335cfae53185391631e9f23f15bbfa1b45910740`](https://sepolia.etherscan.io/tx/0xf1132d7c05727958c40d5b12335cfae53185391631e9f23f15bbfa1b45910740) | 12456566 | 2027-01-01 16:50:00 | 5,596,531 (7,394,011) |
| `OneInchLimitOrderDecoder` | [`0x16aa922f103a2b5b7ede4dacb7d4d03a4958da134139731549d4c27ab59641c1`](https://sepolia.etherscan.io/tx/0x16aa922f103a2b5b7ede4dacb7d4d03a4958da134139731549d4c27ab59641c1) | 12456567 | 2027-01-01 16:50:12 | 5,140,433 (6,791,671) |
| `SwapRouter02Decoder` | [`0xebc102a2266c6160a28822e9db935b794ae0a5eb330abd4e28ed686a70f5ff51`](https://sepolia.etherscan.io/tx/0xebc102a2266c6160a28822e9db935b794ae0a5eb330abd4e28ed686a70f5ff51) | 12456568 | 2027-01-01 16:50:24 | 4,168,036 (5,507,490) |
| `SeaportBidDecoder` | [`0xfdf281dee207cba092a2dd14b05e62e9796ac1c6b5079875f01233a41d82af41`](https://sepolia.etherscan.io/tx/0xfdf281dee207cba092a2dd14b05e62e9796ac1c6b5079875f01233a41d82af41) | 12456569 | 2027-01-01 16:50:48 | 7,988,146 (10,552,461) |
| `GatewayIntentDecoder` | [`0x3b0c7d085d812a8f391bd74bb70b88f01ca010ae4911fd6adafba7acd68eb734`](https://sepolia.etherscan.io/tx/0x3b0c7d085d812a8f391bd74bb70b88f01ca010ae4911fd6adafba7acd68eb734) | 12456570 | 2027-01-01 16:51:00 | 7,024,659 (9,280,047) |
| `VoucherValidator` | [`0xbf52c0fcae68327ff2489661ebc54da34f6ff26fd334fb3c3f3652b6171dec76`](https://sepolia.etherscan.io/tx/0xbf52c0fcae68327ff2489661ebc54da34f6ff26fd334fb3c3f3652b6171dec76) | 12456571 | 2027-01-01 16:51:12 | 6,835,957 (9,030,840) |

On 2026-12-31, from commit `4f608cd8eeb52f84671d4c1648e93f3a981e44a5`, the
others: that commit builds them as this one does, so the redeploy of 2027-01-01
found each at its address and left it.

| Contract | Transaction | Block | Time (UTC) | Gas used (limit) |
|---|---|---|---|---|
| `P256Validator` | [`0x7be94b29e811afc79217466752ca4e47eb0adf4d1e00289aaba9024f66328259`](https://sepolia.etherscan.io/tx/0x7be94b29e811afc79217466752ca4e47eb0adf4d1e00289aaba9024f66328259) | 12448652 | 2026-12-31 10:56:48 | 2,663,902 (3,521,078) |
| `TimelockedP256RecoveryValidator` | [`0x92378a84fffe5550a195ded14b997b0670e752e006334dceda3f4fb7005be4a7`](https://sepolia.etherscan.io/tx/0x92378a84fffe5550a195ded14b997b0670e752e006334dceda3f4fb7005be4a7) | 12448654 | 2026-12-31 10:57:24 | 5,216,486 (6,892,109) |
| `P256Signer` | [`0xa2c288f33675f1c5bf032f3bff7fa0bacabd51198cf3dacbcaed7b93848a6df6`](https://sepolia.etherscan.io/tx/0xa2c288f33675f1c5bf032f3bff7fa0bacabd51198cf3dacbcaed7b93848a6df6) | 12448655 | 2026-12-31 10:57:36 | 3,010,331 (3,978,585) |
| `SafeNonceAssert` | [`0xa7217ee588639d233f9e49f342fa7b548db42e5a2dda935a9638645cce349ff7`](https://sepolia.etherscan.io/tx/0xa7217ee588639d233f9e49f342fa7b548db42e5a2dda935a9638645cce349ff7) | 12448656 | 2026-12-31 10:57:48 | 794,294 (1,052,009) |
| `SafeShapes` | [`0x2c963127682a7d00d7944c9eb7e530dd8f5aaab80298ad9cbf981f80019522b0`](https://sepolia.etherscan.io/tx/0x2c963127682a7d00d7944c9eb7e530dd8f5aaab80298ad9cbf981f80019522b0) | 12448657 | 2026-12-31 10:58:00 | 3,903,223 (5,157,769) |
| `PolicyViews` | [`0xbd374f4d6972605c25dd7789a6400a767336413e7beced2b0c2fd7512a61fdf4`](https://sepolia.etherscan.io/tx/0xbd374f4d6972605c25dd7789a6400a767336413e7beced2b0c2fd7512a61fdf4) | 12448659 | 2026-12-31 10:58:24 | 7,823,236 (10,334,675) |
| `DemoCounter` | [`0xb1835a04f85488da33af7073b141ad8bcd61534ad9e6a8e2aa5e92f2758aac36`](https://sepolia.etherscan.io/tx/0xb1835a04f85488da33af7073b141ad8bcd61534ad9e6a8e2aa5e92f2758aac36) | 12448662 | 2026-12-31 10:59:00 | 720,036 (953,941) |
| `WhitelistPaymaster` | [`0x0524dcbc4163c7d0c23e703daa3e50e69879c17c4070db6de31b494752374714`](https://sepolia.etherscan.io/tx/0x0524dcbc4163c7d0c23e703daa3e50e69879c17c4070db6de31b494752374714) | 12448663 | 2026-12-31 10:59:24 | 4,421,367 (5,842,047) |
| `X402ChannelDecoder` | [`0xcfdf518b7a4c2c889f3c0ad5c9429125f28c05955f8a8a086be5fd33f45e620c`](https://sepolia.etherscan.io/tx/0xcfdf518b7a4c2c889f3c0ad5c9429125f28c05955f8a8a086be5fd33f45e620c) | 12448669 | 2026-12-31 11:00:36 | 6,632,809 (8,762,556) |

The decoders of rules are not part of the deploy script and stay as they were
(`contracts/script/DeployCallRules.s.sol`). Their transactions, of 2026-11-27:

| Contract | Transaction |
|---|---|
| `CallRulesDecoder` for Aave V3's pool | [`0x33653c1c47013963dac1f45ab17c25be2fe5eb05c5604d455bc7afb4e7ed4368`](https://sepolia.etherscan.io/tx/0x33653c1c47013963dac1f45ab17c25be2fe5eb05c5604d455bc7afb4e7ed4368) |
| `CallRulesDecoder` for CCTP's messenger | [`0x306ebd4bda08d965652a7089f54c3efe613026e2ca266ff9f4c4ac1035fcda9d`](https://sepolia.etherscan.io/tx/0x306ebd4bda08d965652a7089f54c3efe613026e2ca266ff9f4c4ac1035fcda9d) |
| `CallRulesDecoder` for Compound v3's USDC market | [`0x414a520146b01fc731672a5c324db23d64998e155d93c5eff6d999722401865a`](https://sepolia.etherscan.io/tx/0x414a520146b01fc731672a5c324db23d64998e155d93c5eff6d999722401865a) |
| `CallRulesDecoder` for Uniswap v3's position manager | [`0xd0473bc3cd3596bbc1b7e500af0456c6197d27e1ccdff3a02ea6cd308d06c2b8`](https://sepolia.etherscan.io/tx/0xd0473bc3cd3596bbc1b7e500af0456c6197d27e1ccdff3a02ea6cd308d06c2b8) |

[V] The policy, its parts and the other modules, read on 2027-01-01: the code and
hashes given for [Base Sepolia](#base-sepolia-chain-84532).

[V] **The venue decoders' code,** read on 2027-01-01: the build's outside the
immutable slots, which hold this chain's venue, spender and signing domains, and
the hash the phone's build names, from core 0.4.6 on for the decoders of that day
and from core 0.4.4 on for the others. Each answers `venue()` and
`spender()` with the contracts of the last table of this chain.

| Contract | Runtime code | Its keccak hash |
|---|---|---|
| `CowSwapDecoder` | 3,476 bytes | `0x9166020f4b1f4d37e066ffe6176950cc34195645c2003779600bc0639211bb89` |
| `OneInchLimitOrderDecoder` | 3,167 bytes | `0xcf9c64388a8573ba54c5234b4782784d35d0004d7eaf6afc0d093c3b8aa560b5` |
| `SwapRouter02Decoder` | 2,555 bytes | `0xa9befbf30b979a22315d1cc728cad7e3661d223fcfd1e9b2bcdda7edefef3d67` |
| `SeaportBidDecoder` | 4,985 bytes | `0x16acfca5e5e8de55b15138360826bff475ad91786da8a34dc2184583d1f2838b` |
| `GatewayIntentDecoder` | 4,391 bytes | `0x47ef9cd5585fdb9d418105764725b136b6d9bd09c32c815df625e743b94da72e` |
| `X402ChannelDecoder` | 4,122 bytes | `0x37ac3c2d10bcece7d41932fce4307c7138435c6e3b37612a41e1563709bf80b1` |

No source was submitted to the explorer with the redeploy.

### Earlier instances, still recorded

| Key | Address | Why it was replaced |
|---|---|---|
| `agentPolicyV13` | [`0x21DD7663E60edbf40d8EE6C7c0f77F821F8174f3`](https://sepolia.etherscan.io/address/0x21DD7663E60edbf40d8EE6C7c0f77F821F8174f3) | it asks a venue's decoder for `venue()` and `spender()` again at each registration and each reclaim, where the current one judges by what install kept, and it does not refuse by a rule of its own a call a decoder judged at the account or at the policy (#817). It answers for an ended installation's counts and totals, so a rotation off it carries them |
| `policyInstallV6` | [`0x505E7d9Cd593995F97830be300E71F719d5397EB`](https://sepolia.etherscan.io/address/0x505E7d9Cd593995F97830be300E71F719d5397EB) | the install code of `agentPolicyV13`, replaced with it: it takes a shape judge named twice in one mandate (#819) |
| `policyRecordsV3` | [`0xC9DBE8adb0B4b99Fe466e8cBeF34cAf31Ac1812F`](https://sepolia.etherscan.io/address/0xC9DBE8adb0B4b99Fe466e8cBeF34cAf31Ac1812F) | the records code of `agentPolicyV13`, replaced with it (#817) |
| `p256RecoveryValidatorV4` | [`0x0fe27896f355Ff1116e0D4861C6fB94746AA14C4`](https://sepolia.etherscan.io/address/0x0fe27896f355Ff1116e0D4861C6fB94746AA14C4) | before it is the account's root it accepts from the recovery key any call whose selector the owner granted to it, and so a takeover that names another validator of the account (#816); a key on it takes the account over as before |
| `cowSwapDecoderV3` | [`0xAEF952C21B998D595e49Fc2ee8b3835405076DA0`](https://sepolia.etherscan.io/address/0xAEF952C21B998D595e49Fc2ee8b3835405076DA0) | its `judge` accepts a pair with a token at the zero address, under a config that lists one (#820) |
| `oneInchLimitOrderDecoderV2` | [`0x31874ceCB1772ef309AE608960699a29e17fCf04`](https://sepolia.etherscan.io/address/0x31874ceCB1772ef309AE608960699a29e17fCf04) | its `judge` accepts a pair with a token at the zero address, under a config that lists one (#820) |
| `swapRouter02DecoderV2` | [`0x6502D364f90Ab18D4b5F00429e2Ca803A87DE80e`](https://sepolia.etherscan.io/address/0x6502D364f90Ab18D4b5F00429e2Ca803A87DE80e) | its `judge` accepts a pair with a token at the zero address, under a config that lists one (#820) |
| `seaportBidDecoderV2` | [`0x5E79B32F4173C3a6F933f7e0a0b79de4bc564194`](https://sepolia.etherscan.io/address/0x5E79B32F4173C3a6F933f7e0a0b79de4bc564194) | its `judge` accepts a pair with a token at the zero address, under a config that lists one (#820) |
| `gatewayIntentDecoderV2` | [`0x3a125c17660468F6f9F6F5757865dF26899bCdf9`](https://sepolia.etherscan.io/address/0x3a125c17660468F6f9F6F5757865dF26899bCdf9) | its `judge` accepts a route without a minter or a destination token, under a config that lists one (#820) |
| `voucherValidatorV1` | [`0x06ba489DDe06CAc102082aC6a769F3906AC4597a`](https://sepolia.etherscan.io/address/0x06ba489DDe06CAc102082aC6a769F3906AC4597a) | it answers for `agentPolicyV13`, replaced with it; the same source |
| `agentPolicyV12` | [`0x6C7D35414A2A3Fa1e7C3aa2AeB8f060bed52FF37`](https://sepolia.etherscan.io/address/0x6C7D35414A2A3Fa1e7C3aa2AeB8f060bed52FF37) | it announces an x402 payment, an order or a judged call when the operation runs and not where validation books it (#702), and it has no refund from a venue and refuses a call that names no amount (#674). It answers for an ended installation's counts and totals, so a rotation off it carries them |
| `policyInstallV5` | [`0x33Ea6608713c08197CD604008eFBF11f6399253E`](https://sepolia.etherscan.io/address/0x33Ea6608713c08197CD604008eFBF11f6399253E) | the install code of `agentPolicyV12`, replaced with it |
| `policyViewsV1` | [`0xE0A2D6Dc64b9DEE5C4FE23e45Ff51ABd56c8c660`](https://sepolia.etherscan.io/address/0xE0A2D6Dc64b9DEE5C4FE23e45Ff51ABd56c8c660) | the views' code of `agentPolicyV12`, replaced with it |
| `policyRecordsV2` | [`0x931204F9968676DcBd6F458eBb31b24CCb4bE1F4`](https://sepolia.etherscan.io/address/0x931204F9968676DcBd6F458eBb31b24CCb4bE1F4) | the records code of `agentPolicyV12`, replaced with it |
| `p256ValidatorV3` | [`0xcF7EC314c43E801c358e6e9F23Af183740aDF26e`](https://sepolia.etherscan.io/address/0xcF7EC314c43E801c358e6e9F23Af183740aDF26e) | the redeploy: the same source, compiled through solc's IR since |
| `p256RecoveryValidatorV3` | [`0x44fA0e3F00Cca36cb81fB66bb5941528a44A49c4`](https://sepolia.etherscan.io/address/0x44fA0e3F00Cca36cb81fB66bb5941528a44A49c4) | the redeploy: the same source, compiled through solc's IR since |
| `timelockedP256RecoveryValidatorV1` | [`0x3c7DcC103baEeaeBC43b648dB0484f0aC7D88860`](https://sepolia.etherscan.io/address/0x3c7DcC103baEeaeBC43b648dB0484f0aC7D88860) | the redeploy: the same source, compiled through solc's IR since |
| `p256SignerV3` | [`0x45bEDc30Fa5096c71A989006aB96d3268974538F`](https://sepolia.etherscan.io/address/0x45bEDc30Fa5096c71A989006aB96d3268974538F) | the redeploy: the same source, compiled through solc's IR since |
| `safeNonceAssertV2` | [`0x29f600cBcdC5221a63bD5c88F4a75E20c5CBe219`](https://sepolia.etherscan.io/address/0x29f600cBcdC5221a63bD5c88F4a75E20c5CBe219) | the redeploy: the same source, compiled through solc's IR since |
| `safeShapesV1` | [`0xd1c99a6756b691F606a7B97AEF4f1cc8A4d700Ad`](https://sepolia.etherscan.io/address/0xd1c99a6756b691F606a7B97AEF4f1cc8A4d700Ad) | the redeploy: the same source, compiled through solc's IR since |
| `demoCounterV2` | [`0x29da894F3E456CAC92b3EC76710524E74411E99f`](https://sepolia.etherscan.io/address/0x29da894F3E456CAC92b3EC76710524E74411E99f) | the redeploy: the same source, compiled through solc's IR since |
| `whitelistPaymasterV2` | [`0x657792557C1D40f2Da031FD7aB277078D2c0a4cb`](https://sepolia.etherscan.io/address/0x657792557C1D40f2Da031FD7aB277078D2c0a4cb) | the redeploy: the same source, compiled through solc's IR since; owner [`0x52370eE170c0E2767B32687166791973a0dE7966`](https://sepolia.etherscan.io/address/0x52370eE170c0E2767B32687166791973a0dE7966) |
| `cowSwapDecoderV2` | [`0x42F62bF7134F5eF6d46d4BC07d806E77D1Df641a`](https://sepolia.etherscan.io/address/0x42F62bF7134F5eF6d46d4BC07d806E77D1Df641a) | the redeploy: the same source, compiled through solc's IR since |
| `oneInchLimitOrderDecoderV1` | [`0xAD754dA240f27dCe0cF79F6d323e56d5C29D08E6`](https://sepolia.etherscan.io/address/0xAD754dA240f27dCe0cF79F6d323e56d5C29D08E6) | the redeploy: the same source, compiled through solc's IR since |
| `swapRouter02DecoderV1` | [`0x6D7e83461cd295AEf006F9A76009b662d6b06b6b`](https://sepolia.etherscan.io/address/0x6D7e83461cd295AEf006F9A76009b662d6b06b6b) | the redeploy: the same source, compiled through solc's IR since |
| `seaportBidDecoderV1` | [`0x713165a6157a4B2952A775A9D1C9948D9a703128`](https://sepolia.etherscan.io/address/0x713165a6157a4B2952A775A9D1C9948D9a703128) | the redeploy: the same source, compiled through solc's IR since |
| `gatewayIntentDecoderV1` | [`0x2404898Ca32b6c05EB3F0f33cA6a034F69661099`](https://sepolia.etherscan.io/address/0x2404898Ca32b6c05EB3F0f33cA6a034F69661099) | the redeploy: the same source, compiled through solc's IR since |
| `agentPolicyV11` | [`0x7F6a41092352164d66F0be0D0a5Da7e8df56CD17`](https://sepolia.etherscan.io/address/0x7F6a41092352164d66F0be0D0a5Da7e8df56CD17) | its records code returns the token's charge alone when an x402 payment is reclaimed, so where a mandate has a native face the native charge stays (AK8-11); this chain has no native face. It has every other rule of the current instance and answers for an ended installation's counts and totals, so a rotation off it carries them. Built from `fd7833891db5a21163feeb7060dca434ccfb4d82`, deployed on 2026-12-22 in transaction [`0xd4c59dc452da351f28c8b55689ed847e160ec22ecf650706a000c04d3839a51c`](https://sepolia.etherscan.io/tx/0xd4c59dc452da351f28c8b55689ed847e160ec22ecf650706a000c04d3839a51c), replaced on 2026-12-24 |
| `policyRecordsV1` | [`0xBd9882aDC5dacF0c7B4B7aC1a19cE0fceD7dd008`](https://sepolia.etherscan.io/address/0xBd9882aDC5dacF0c7B4B7aC1a19cE0fceD7dd008) | the records code of `agentPolicyV11`, deployed on 2026-12-22 in transaction [`0x0defa25b87402ca5b8d2a66055c95ecf2295c119282f8ee98d4f7f4c7f565f53`](https://sepolia.etherscan.io/tx/0x0defa25b87402ca5b8d2a66055c95ecf2295c119282f8ee98d4f7f4c7f565f53) and replaced with it |
| `agentPolicyV10` | [`0x1fCc37F0227046d939cccb04D7Fb89C1774603B4`](https://sepolia.etherscan.io/address/0x1fCc37F0227046d939cccb04D7Fb89C1774603B4) | it is from before the rules of #514: it installs a token or an id without a payee list, holds no ceiling on the price per gas and names no paymaster. It has the target rule of #495 and answers for an ended installation's counts and totals, so a rotation off it carries them. Built from `a6315cf4c74c4d297c589c1c4ceb3a4ce9e37495`, deployed on 2026-12-18 in transaction [`0xc98f1953cae42abaedb96e418513525482a0f817838c148410e49ae213e84390`](https://sepolia.etherscan.io/tx/0xc98f1953cae42abaedb96e418513525482a0f817838c148410e49ae213e84390) with 63,040,363 gas, replaced on 2026-12-22 |
| `policyInstallV4` | [`0xdaf2F1FE1793A7c551F09dCe6b9731A99c90913b`](https://sepolia.etherscan.io/address/0xdaf2F1FE1793A7c551F09dCe6b9731A99c90913b) | the install code of `agentPolicyV10`, created in its transaction and replaced with it |
| `agentPolicyV9` | [`0x0cE01e5dC94cCa22db64D9c846ccfb9a5F4B35Aa`](https://sepolia.etherscan.io/address/0x0cE01e5dC94cCa22db64D9c846ccfb9a5F4B35Aa) | it is from before the target rule of #495: it lets a mandate name a validator the account has installed, and a module's `onInstall` and `onUninstall`. It has totals over a mandate's life (#470) and answers for an ended installation's counts and totals, so a rotation off it carries them. Built from `bcc8515366bd6f62193537a0f008fc70e5c269dd`, deployed on 2026-12-17 in transaction [`0x92e9cb1e42dab7581bf65737d9a467d92f0a21f1eb9d8c16918c13b6c2462824`](https://sepolia.etherscan.io/tx/0x92e9cb1e42dab7581bf65737d9a467d92f0a21f1eb9d8c16918c13b6c2462824) with 61,929,513 gas, replaced on 2026-12-18 |
| `policyInstallV3` | [`0xC2e068259b443bfE291453f6762F2e8A89a1a428`](https://sepolia.etherscan.io/address/0xC2e068259b443bfE291453f6762F2e8A89a1a428) | the install code of `agentPolicyV9`, created in its transaction and replaced with it |
| `agentPolicyV8` | [`0xA093527dD217A4BA397D611F3c3F161358fEEC9c`](https://sepolia.etherscan.io/address/0xA093527dD217A4BA397D611F3c3F161358fEEC9c) | it has no totals over a mandate's life (#470) and refuses the twenty-one-word install form. It answers for an ended installation's counts, so a rotation off it carries them (#287). Built from `db685896acc99c6197cf970369921c4ba6c9011f`, deployed on 2026-12-03 in transaction [`0xc2eea7effbd863e22fcac849d9000064f1a7370f02bb74cf7fbf6d829166e567`](https://sepolia.etherscan.io/tx/0xc2eea7effbd863e22fcac849d9000064f1a7370f02bb74cf7fbf6d829166e567) with 56,805,520 gas, replaced on 2026-12-17 |
| `policyInstallV2` | [`0x3c47a6353D173A369436D5b8617D6AC817c86A45`](https://sepolia.etherscan.io/address/0x3c47a6353D173A369436D5b8617D6AC817c86A45) | the install code of `agentPolicyV8`, created in its transaction and replaced with it |
| `agentPolicyV7` | [`0xB9028D3f62B18c2673e7139D7beCa63Dbd5c9cdF`](https://sepolia.etherscan.io/address/0xB9028D3f62B18c2673e7139D7beCa63Dbd5c9cdF) | it lacks the guards of #282 and #285, the judge's gas bound (#263) and the view of who paused (#264), and it has no views of its counts, so a rotation off it carries nothing (#287). The divided policy (#251), built from `0359e51a09c18f1e93902587fc8373c4350668da`, deployed on 2026-11-28 in transaction [`0x28c2467102fa5e7a7f277a18e8cadceefd480e801069aacd4cf531cbe0d95b0d`](https://sepolia.etherscan.io/tx/0x28c2467102fa5e7a7f277a18e8cadceefd480e801069aacd4cf531cbe0d95b0d) |
| `policyInstallV1` | [`0x4Ff335c1811c6cDfF6CA228f3C438175B2985218`](https://sepolia.etherscan.io/address/0x4Ff335c1811c6cDfF6CA228f3C438175B2985218) | the install code of `agentPolicyV7`, created in its transaction and replaced with it |
| `agentPolicyV6` | [`0xdA16ba0d5C8aC6D5599A444c1e1e3bCD6c97c0C6`](https://sepolia.etherscan.io/address/0xdA16ba0d5C8aC6D5599A444c1e1e3bCD6c97c0C6) | it is the whole policy, before the division (#251): no shape judges, no guardian, no one budget; and it lets gas pass the native budget through a paymaster field naming the zero address (#244). Built from `b11adb7cf2dcb2660b4c93c81c62f8945e246706`, deployed on 2026-11-27 in transaction [`0x3b6fbc7e258a705261084c3788ab7e755c5b3bc843a5e6dd5f561164a444681a`](https://sepolia.etherscan.io/tx/0x3b6fbc7e258a705261084c3788ab7e755c5b3bc843a5e6dd5f561164a444681a) with 37,919,850 gas, replaced on 2026-11-28 |
| `agentPolicyV5` | [`0x530DD3C000b3939294072409834c4c4dd160BCd9`](https://sepolia.etherscan.io/address/0x530DD3C000b3939294072409834c4c4dd160BCd9) | it has no call that a venue's decoder judged (#222), which a swap at a router and a call held to rules need; no fault is known in it. Built from `e48b93e001f34f460bd4845d231b8e0ee5d26ad6`, deployed on 2026-11-26 in transaction [`0x2d32ef7b1ea810ff4de1a24c441a6c5e336d81ec4bf9717d0d278efcffd56ea8`](https://sepolia.etherscan.io/tx/0x2d32ef7b1ea810ff4de1a24c441a6c5e336d81ec4bf9717d0d278efcffd56ea8), replaced on 2026-11-27 |
| `agentPolicyV4` | [`0xe52825D44396d72cA17adF0c0260d468e94F8C94`](https://sepolia.etherscan.io/address/0xe52825D44396d72cA17adF0c0260d468e94F8C94) | it lacks the batch rule of #206 (a batch's pointer array held within its `executionData`); built from `60e773be7c7f071a4e5a69f84e7af3697092a4ef`, deployed on 2026-11-25 in transaction [`0xb9ef70388a7a9be68ac37a65834b9b55cd47ef610e303d22651ff7bb963208a4`](https://sepolia.etherscan.io/tx/0xb9ef70388a7a9be68ac37a65834b9b55cd47ef610e303d22651ff7bb963208a4), replaced on 2026-11-26 |
| `agentPolicyV3` | [`0x2511FF556aa1534676A34F9B715232917e04FE5e`](https://sepolia.etherscan.io/address/0x2511FF556aa1534676A34F9B715232917e04FE5e) | it does not refuse a venue's spender as a target (#149); the redeploy from `60e773be7c7f071a4e5a69f84e7af3697092a4ef` carries that fix and `VERSION` |
| `agentPolicyV2` | [`0xb15700E18D058BF83f5d9D38b5407f214df5E410`](https://sepolia.etherscan.io/address/0xb15700E18D058BF83f5d9D38b5407f214df5E410) | it refunded an order's charge on the venue's word that the order was unfilled, and the venue lets a filled order's record be cleared |
| `agentPolicyV1` | [`0x5Cfa68d42e4245c9Ba71e6103D4E2D99F3E40b42`](https://sepolia.etherscan.io/address/0x5Cfa68d42e4245c9Ba71e6103D4E2D99F3E40b42) | a registration could outlive its budget period |
| `cowSwapDecoderV1` | [`0x085883DD35e12d32de2F4f9d8CeFBE663ffa7cB0`](https://sepolia.etherscan.io/address/0x085883DD35e12d32de2F4f9d8CeFBE663ffa7cB0) | the redeploy: `VERSION`, and the compiler settings pinned since (#123) |
| `p256ValidatorV1` | [`0xdA4cd5c37a5B888826A7A9e09dF6A9033A1550c2`](https://sepolia.etherscan.io/address/0xdA4cd5c37a5B888826A7A9e09dF6A9033A1550c2) | the redeploy: `VERSION`, and install data of the exact length only (#154) |
| `p256RecoveryValidatorV1` | [`0x63dd80Fc5E109A44fd179F85050487E02c5e6958`](https://sepolia.etherscan.io/address/0x63dd80Fc5E109A44fd179F85050487E02c5e6958) | the redeploy: `VERSION`, and install data of the exact length only (#154) |
| `p256SignerV1` | [`0xa19e6061b1C193573e5fe46c39363FfDd5CCA22E`](https://sepolia.etherscan.io/address/0xa19e6061b1C193573e5fe46c39363FfDd5CCA22E) | the redeploy: `VERSION`, and install data of the exact length only (#154) |
| `safeNonceAssertV1` | [`0xC14AbFF54D40f4DAf665391E0B7079bd53EB8279`](https://sepolia.etherscan.io/address/0xC14AbFF54D40f4DAf665391E0B7079bd53EB8279) | the redeploy: `VERSION` |
| `whitelistPaymasterV1` | [`0x50Ab706dA586895D5775a1e51DcF1a66eAaAE001`](https://sepolia.etherscan.io/address/0x50Ab706dA586895D5775a1e51DcF1a66eAaAE001) | the redeploy: `VERSION`; owner [`0xDf52800CfeBc64951816F958c4E12fD68E4dCC22`](https://sepolia.etherscan.io/address/0xDf52800CfeBc64951816F958c4E12fD68E4dCC22) |
| `demoCounterV1` | [`0x0F5912777DFd7E385c1896b68885d1CC229DF559`](https://sepolia.etherscan.io/address/0x0F5912777DFd7E385c1896b68885d1CC229DF559) | the redeploy: `VERSION` |
| `p256ValidatorV2` | [`0x9b6f7A83e10F3360af6B34F672c0AC5295f72d63`](https://sepolia.etherscan.io/address/0x9b6f7A83e10F3360af6B34F672c0AC5295f72d63) | it is from before the rule of #577: it stores the curve's point with x = 0 at install and then reads it as no key. Built from `60e773be7c7f071a4e5a69f84e7af3697092a4ef`, deployed on 2026-11-25 in transaction [`0xe558cd8d13e4bf3f4f384ea280c0f04ac9ac9c4a0e1fd760fbe414a23dd55e7a`](https://sepolia.etherscan.io/tx/0xe558cd8d13e4bf3f4f384ea280c0f04ac9ac9c4a0e1fd760fbe414a23dd55e7a), replaced on 2026-12-24 |
| `p256RecoveryValidatorV2` | [`0xb7a06e6c7B5cC9852578EF89f38d161C31218047`](https://sepolia.etherscan.io/address/0xb7a06e6c7B5cC9852578EF89f38d161C31218047) | it is from before the rule of #577: it stores the curve's point with x = 0 at install and then reads it as no key. Built from `60e773be7c7f071a4e5a69f84e7af3697092a4ef`, deployed on 2026-11-25 in transaction [`0xc2c7d83f6f22be38668673eb72cf7af039190e1801ccb95805dd2f5ef260d051`](https://sepolia.etherscan.io/tx/0xc2c7d83f6f22be38668673eb72cf7af039190e1801ccb95805dd2f5ef260d051), replaced on 2026-12-24 |
| `p256SignerV2` | [`0xd88d25Ca3e042A28893781935756ee90Bc2d2769`](https://sepolia.etherscan.io/address/0xd88d25Ca3e042A28893781935756ee90Bc2d2769) | it is from before the rule of #577: it stores the curve's point with x = 0 at install and then reads it as no key. Built from `60e773be7c7f071a4e5a69f84e7af3697092a4ef`, deployed on 2026-11-25 in transaction [`0x435e480d64f5a35cc3462bdc5d351e92851f56a0cb847a4f2e3b2187c6fa6a3d`](https://sepolia.etherscan.io/tx/0x435e480d64f5a35cc3462bdc5d351e92851f56a0cb847a4f2e3b2187c6fa6a3d), replaced on 2026-12-24 |

[V] `agentPolicyV3` was read from the chain on 2026-11-24: 20,133 bytes with
the keccak hash
`0xb7badf47dd8d0015de6128859c35990184d114aef0f790bc31d954e25f69a72a`, which is
the runtime code of commit `8904478693c020e40f676b5161c67a1faa39105f` with the
`SafeNonceAssert` address in its immutable slots. It was deployed in transaction
`0x8316c81d2fc68015872cb11d1291fc81bb3d76f15266358565475cb79936f49a`. The
other earlier instances were first recorded in commit
`6fd20fb65f3bc9dd4786405fedd08ce3f1fef1e8` (2026-11-21, `git log -S
<address>`) and were not compared on chain for this page. The validators,
the signer, the replay guard and the paymaster among them have the addresses
of Base Sepolia's instances of `175acbf3a3127e804a45a3e4dd097165f0a4c922`, so
the same creation code [I CREATE2 with the same deployer and salt].

That code does not refuse a venue's spender as a target (for CoW, the vault
relayer `0xC92E8bdf79f0507f65a392b0ab4667716BFE0110`): it marks only the
venue's contract and the decoder [V `_installTrading` at commit
`8904478693c020e40f676b5161c67a1faa39105f`]. The current `AgentPolicy` marks
the spender too (#149). On `agentPolicyV3` the phone refuses a mandate that
names the spender, and so does the CLI when the mandate's config trades at
that venue [V the tests `a_trading_mandate_the_build_cannot_vouch_for_is_refused`
in `mobile/owner-core` and `the_agent_never_targets_a_place_of_its_venues`
in `agent-signer`].

#### The instances of 2026-12-31 that the redeploy of 2027-01-01 replaced

As commit `4f608cd8eeb52f84671d4c1648e93f3a981e44a5` built them, deployed on
2026-12-31 with the contracts of that day that stay, by
`0x52370eE170c0E2767B32687166791973a0dE7966`, each through the CREATE2 deployer,
every transaction successful:

| Contract | Transaction | Block | Time (UTC) | Gas used (limit) |
|---|---|---|---|---|
| `P256RecoveryValidator` | [`0xcc39389305cd23a473f7086d0dce5d65d780aa7bfed98de4ff40bae99a0eb489`](https://sepolia.etherscan.io/tx/0xcc39389305cd23a473f7086d0dce5d65d780aa7bfed98de4ff40bae99a0eb489) | 12448653 | 2026-12-31 10:57:00 | 2,597,397 (3,433,250) |
| `PolicyInstall` | [`0x2b51333ba4ca8ad73c9bc0e0bd44e36eab0972782d670b78ee21f75e552f094e`](https://sepolia.etherscan.io/tx/0x2b51333ba4ca8ad73c9bc0e0bd44e36eab0972782d670b78ee21f75e552f094e) | 12448658 | 2026-12-31 10:58:12 | 22,614,275 (29,868,238) |
| `PolicyRecords` | [`0xb9585e3f915547b62e5275444c07d99f01b73bdd02ed9d331bca169fe2d3ba13`](https://sepolia.etherscan.io/tx/0xb9585e3f915547b62e5275444c07d99f01b73bdd02ed9d331bca169fe2d3ba13) | 12448660 | 2026-12-31 10:58:36 | 13,115,983 (17,324,461) |
| `AgentPolicy` | [`0x46026a7081fde609497eba281a04a056e3bbbdcb49894f2eb3d72f41d4a6b7c7`](https://sepolia.etherscan.io/tx/0x46026a7081fde609497eba281a04a056e3bbbdcb49894f2eb3d72f41d4a6b7c7) | 12448661 | 2026-12-31 10:58:48 | 20,600,975 (27,209,404) |
| `CowSwapDecoder` | [`0xfdf75194b35fda0c615a02b7902298a6e0ded96aa6e18711999ff3611b1f31a0`](https://sepolia.etherscan.io/tx/0xfdf75194b35fda0c615a02b7902298a6e0ded96aa6e18711999ff3611b1f31a0) | 12448664 | 2026-12-31 10:59:36 | 5,514,539 (7,285,729) |
| `OneInchLimitOrderDecoder` | [`0x603b1b338e2b26601cc65fc7ea6ac2bab8bbf1c641045b35b7fe8defb5c72b05`](https://sepolia.etherscan.io/tx/0x603b1b338e2b26601cc65fc7ea6ac2bab8bbf1c641045b35b7fe8defb5c72b05) | 12448665 | 2026-12-31 10:59:48 | 5,058,453 (6,683,406) |
| `SwapRouter02Decoder` | [`0x3a8f9f9e5b5caec335cecc7d46a57d091e5c49b3919c0b4bd285c246e3ff52ea`](https://sepolia.etherscan.io/tx/0x3a8f9f9e5b5caec335cecc7d46a57d091e5c49b3919c0b4bd285c246e3ff52ea) | 12448666 | 2026-12-31 11:00:00 | 4,086,084 (5,399,261) |
| `SeaportBidDecoder` | [`0x19bde9a6b63b6a39d518dae84790f1c2f5c2e15054a84bd05eff6c0bb70ade06`](https://sepolia.etherscan.io/tx/0x19bde9a6b63b6a39d518dae84790f1c2f5c2e15054a84bd05eff6c0bb70ade06) | 12448667 | 2026-12-31 11:00:12 | 7,906,021 (10,444,003) |
| `GatewayIntentDecoder` | [`0x8ee9ef86999ef6429d9abf4d9ac6938f92c7bc2a603bc40e7d437c55b25e2d7d`](https://sepolia.etherscan.io/tx/0x8ee9ef86999ef6429d9abf4d9ac6938f92c7bc2a603bc40e7d437c55b25e2d7d) | 12448668 | 2026-12-31 11:00:24 | 6,948,863 (9,179,947) |
| `VoucherValidator` | [`0x8b9d06e188987fd100f7d9a0f4f15448de0e7ca9857cffefaab8979c48adb099`](https://sepolia.etherscan.io/tx/0x8b9d06e188987fd100f7d9a0f4f15448de0e7ca9857cffefaab8979c48adb099) | 12448670 | 2026-12-31 11:00:48 | 6,835,957 (9,030,840) |

[V] Their code, as read from this chain on 2026-12-31 after its transactions:

| Contract | Runtime code | Its keccak hash |
|---|---|---|
| `AgentPolicy` | 13,170 bytes | `0x4bbb5759e8abb8da14bfc985f01d7f56dab438b6c689e917f5f1135a6a65c3c5` |
| `PolicyInstall` | 14,484 bytes | `0xf4af3c729c41ffa2ba028389302e9f3ca75007b1c295f0a6d639ac76110745a4` |
| `PolicyRecords` | 8,343 bytes | `0x7e06d1644cfbad10c70140ecee01079ba34bc645c3d19d6f8e3a4348b7092a62` |
| `P256RecoveryValidator` | 1,543 bytes | `0x0de082da493fff966ab8227a18f4070bcf0d8a1d0d933fa684d2e29421a7e8f7` |
| `CowSwapDecoder` | 3,423 bytes | `0x829def451aafe5b7dc7a2ce7a01f968c5980dbaac0f40650d9845d7bcf001933` |
| `OneInchLimitOrderDecoder` | 3,114 bytes | `0x5effbcbb224c71f9179a5cedb7c10d5957a74e2373809667718cc36c8fe86f2e` |
| `SwapRouter02Decoder` | 2,502 bytes | `0xed5fa0772e6af1aecf9425b99a283ed841522f3e3cd23f9f87d51032830d14c7` |
| `SeaportBidDecoder` | 4,932 bytes | `0xdf11f1f458cac36f88a3adb7c7e93ca11e0d2f196d87ef4a59a5a420ea69bb4f` |
| `GatewayIntentDecoder` | 4,342 bytes | `0xfada94e3220b8c8fe7eacf3fea5049c5c10f8c8c416ae72677b2b908a000c5e5` |
| `VoucherValidator` | 4,278 bytes | `0xa8d2740ccd890d71de7c665d078b56028eabf73881b0e3cb0e7d27215f8e9ec9` |

What each lacks is in the table above.

#### The instances current until 2026-12-31, as they were deployed and read back

As commit `e43ff74dccabb8be9e9c46a72bed673f30c915d6` built them, every contract
at `VERSION` 0.1.0, deployed with `contracts/script/Deploy.s.sol` and
`REDEPLOY=true`, and the decoders of rules with
`contracts/script/DeployCallRules.s.sol`. The same addresses as on Base
Sepolia where the creation code is the same; `SwapRouter02Decoder` and the
decoder of rules for Aave's pool are created with this chain's router and
pool, and have other addresses.

Deployed by `0x52370eE170c0E2767B32687166791973a0dE7966`, each through the
CREATE2 deployer: `AgentPolicy`, `PolicyRecords`, the three modules that
hold keys and `TimelockedP256RecoveryValidator` on 2026-12-24 from
`e43ff74dccabb8be9e9c46a72bed673f30c915d6`, `PolicyInstall`, `PolicyViews` and `GatewayIntentDecoder`
on 2026-12-22 from `fd7833891db5a21163feeb7060dca434ccfb4d82`, `SafeShapes` on 2026-11-28
from `0359e51a09c18f1e93902587fc8373c4350668da`, the venue decoders on 2026-11-27
from `b11adb7cf2dcb2660b4c93c81c62f8945e246706`, the rest on 2026-11-25
from `60e773be7c7f071a4e5a69f84e7af3697092a4ef`. Every transaction below
was successful.

The chain runs Glamsterdam ([`REDEPLOY.md`](REDEPLOY.md)), which prices
state creation higher. Since 2026-12-22 the policy and its parts go in four
transactions, of which the largest, `PolicyInstall`'s, used
30,235,623 gas of a limit of
39,933,257. Of the six of 2026-12-24 the largest, `AgentPolicy`'s, used
24,340,570 gas of a limit of
32,148,043. Before 2026-12-22, one transaction stored two
contracts' code. The deployment of 2026-12-18 used 63,040,363 gas, sent
with the script's limit of 82,604,406: the chain's estimate plus 30% [V the
transaction and its receipt, block 12361238, 2026-12-18 06:58:00 UTC]. The
one of 2026-12-17 used 61,929,513 gas, sent with the script's limit of
81,148,839 [V its transaction and its receipt, block 12354222, 2026-12-17
05:45:36 UTC]. The one of 2026-12-03 used 56,805,520 gas, sent
with a limit of the chain's estimate plus 30%. The one of 2026-11-28 used
49,854,484 gas, sent with the script's limit of 65,326,718 from the
chain's estimate. A first attempt that day failed: the public RPC it was sent through answers no estimate
past about 50 million gas, the script fell back to forge's own limit of
9,691,531, and the transaction ran out at 9,049,961 gas and reverted,
creating nothing
([`0x977f903bb653ab13776d3e724525d790a6b3d656675bfdcab87b6e63bebb2c7f`](https://sepolia.etherscan.io/tx/0x977f903bb653ab13776d3e724525d790a6b3d656675bfdcab87b6e63bebb2c7f)).
It was sent again through an RPC whose estimate answered.

| Contract | Transaction |
|---|---|
| `PolicyInstall` | [`0x9dd23a4912c37ddf85f112b57a9fce00a7394f788e7611ed648fae335bf7fec6`](https://sepolia.etherscan.io/tx/0x9dd23a4912c37ddf85f112b57a9fce00a7394f788e7611ed648fae335bf7fec6) |
| `PolicyViews` | [`0x1ece12d2e1303e2a7076d7206e62529670708e21e4e2fce1bd1e6f0dfaf098cd`](https://sepolia.etherscan.io/tx/0x1ece12d2e1303e2a7076d7206e62529670708e21e4e2fce1bd1e6f0dfaf098cd) |
| `PolicyRecords` | [`0x970190178d7f4ae7cd7e2471a08064a483fd90b126f92261cef7ef0cec7d63ef`](https://sepolia.etherscan.io/tx/0x970190178d7f4ae7cd7e2471a08064a483fd90b126f92261cef7ef0cec7d63ef) |
| `AgentPolicy` | [`0x5385ccdfce1bf091d71c57689d90d5f17aaff8a6acc5c1fbf5e85bde55179ce9`](https://sepolia.etherscan.io/tx/0x5385ccdfce1bf091d71c57689d90d5f17aaff8a6acc5c1fbf5e85bde55179ce9) |
| `GatewayIntentDecoder` | [`0xffcca12618096d234e22684f74e6b8d85c8c163af4d20a2f58547980f6b5d846`](https://sepolia.etherscan.io/tx/0xffcca12618096d234e22684f74e6b8d85c8c163af4d20a2f58547980f6b5d846) |
| `SafeShapes` | [`0x1aece8ce3b705ffa372afa9109ad2e9fbbe4eaa08d0f6bb21573dd031d22f74d`](https://sepolia.etherscan.io/tx/0x1aece8ce3b705ffa372afa9109ad2e9fbbe4eaa08d0f6bb21573dd031d22f74d) |
| `P256Validator` | [`0x1e9ad751be46186ad14dbcdb08746ad0529e295cdbac869de50c5489425733ca`](https://sepolia.etherscan.io/tx/0x1e9ad751be46186ad14dbcdb08746ad0529e295cdbac869de50c5489425733ca) |
| `P256RecoveryValidator` | [`0xd9336c7940c26ecbfccbc4109b91f0a771e0dae00f59a3f40be20e5f9a8ade26`](https://sepolia.etherscan.io/tx/0xd9336c7940c26ecbfccbc4109b91f0a771e0dae00f59a3f40be20e5f9a8ade26) |
| `TimelockedP256RecoveryValidator` | [`0x74db5db2bb4308f48a8cba597fd8cb854ab5fcce0a3d97491b91ade0519caeaf`](https://sepolia.etherscan.io/tx/0x74db5db2bb4308f48a8cba597fd8cb854ab5fcce0a3d97491b91ade0519caeaf) |
| `P256Signer` | [`0x066ce3229513516f81e27bd73203ced713687350db85b2e2ddfbcad63a8deb4e`](https://sepolia.etherscan.io/tx/0x066ce3229513516f81e27bd73203ced713687350db85b2e2ddfbcad63a8deb4e) |
| `SafeNonceAssert` | [`0x57b39de67de42fabb71488813fdf337b0d3cbb0e2fb7b41c7657f968aaf38d0c`](https://sepolia.etherscan.io/tx/0x57b39de67de42fabb71488813fdf337b0d3cbb0e2fb7b41c7657f968aaf38d0c) |
| `DemoCounter` | [`0x605bca9362a3f2195b432d94c893646ad66b5cddc8845ad362f577fbd967dd62`](https://sepolia.etherscan.io/tx/0x605bca9362a3f2195b432d94c893646ad66b5cddc8845ad362f577fbd967dd62) |
| `WhitelistPaymaster` | [`0xa0e7428b05f6f8bd435be3748e58d2f7d862d8ac507431c647414ba639e650c0`](https://sepolia.etherscan.io/tx/0xa0e7428b05f6f8bd435be3748e58d2f7d862d8ac507431c647414ba639e650c0) |
| `CowSwapDecoder` | [`0x9b6db47bf3edcf3f4d24203485bc9a9c85eff26b184267e9287efd991390f14c`](https://sepolia.etherscan.io/tx/0x9b6db47bf3edcf3f4d24203485bc9a9c85eff26b184267e9287efd991390f14c) |
| `OneInchLimitOrderDecoder` | [`0x80d740d1b64c5b934058927695dbd16b896564c2d833852c17c20cb37ad408bc`](https://sepolia.etherscan.io/tx/0x80d740d1b64c5b934058927695dbd16b896564c2d833852c17c20cb37ad408bc) |
| `SwapRouter02Decoder` | [`0x80802dfe67e207190176ed96473dcec450f4b4723ecd389e81e1970b16ea56c7`](https://sepolia.etherscan.io/tx/0x80802dfe67e207190176ed96473dcec450f4b4723ecd389e81e1970b16ea56c7) |
| `SeaportBidDecoder` | [`0x65c3d31e5c84b052527053a687054edf6c308ae94605b4cc2ecbd44aa33bda8e`](https://sepolia.etherscan.io/tx/0x65c3d31e5c84b052527053a687054edf6c308ae94605b4cc2ecbd44aa33bda8e) |

[V] `AgentPolicy`, its three parts and the four modules that hold keys read
on 2026-12-24, `SafeShapes` on 2026-11-28: the code and hashes given for Base
Sepolia, and so for the policy of 2026-12-22 and its records code, read
that day, and for the policies of 2026-12-18, of 2026-12-17 and of
2026-12-03 and their install code, read on 2026-12-18.

[V] **The Gateway intent decoder.** Read from the chain on 2026-12-22: the
code at the address is 5,463 bytes with the keccak hash
`0xed6dd477a88ebdfa69280b3bcfb3b165ff186aba1d871b5dd484c3b3ce6de75f`, the
hash a rehearsal of the same deployment on a fork of this chain had that
day, and the one the phone's build names from core 0.3.24 on. It differs
from the code on the other chains in the wallet's Circle domain, 0 here.
`venue()` and `spender()` answer Circle's Gateway wallet
`0x0077777d7EBA4688BDeF3E311b846F25870A19B9`, `domain()` 0 and `VERSION()`
0.1.0.

[V] The other instances, compared on chain on 2026-11-27 with the build of
`b11adb7cf2dcb2660b4c93c81c62f8945e246706`: the same result as on Base Sepolia, with CoW's domain separator on
this chain in the decoder, and the decoder's code hash
`0xe11511d23d679dd68a71be1cfd2d6714ba3fb10e077c4db6c4bf3fe96d21e47e`, the
one the phone's build names. The code hashes it names for this chain's
other venues, each read that day: 1inch
`0x8e3d50b49bd323ca9bb0cf19d4e520cae768b92cb895f07c8ca288321a3bbab5`, the
swap decoder
`0x2794dd3a9eb98177a134d50783f43a3ac9bbb643d7ab95310f7b1d532721613f`, the
rules for Aave's pool
`0xe4c94fa9fc749bc6946011db8711411432c433980b0116f9d170358337da8363`, the
rules for CCTP's messenger
`0x225c3d4bd0bd706e394b6341124c19430e7e5ee807bd249e1687664a89aef79b`.

[V] **Two more decoders of rules,** deployed later on 2026-11-27 from the
same commit for a live run of two recipes of [`DAPPS.md`](DAPPS.md): one for
Compound v3's USDC market and one for Uniswap v3's position manager. Read
that day: each answers its contract for `venue()` and `spender()`, and its
code hash is the one the phone's build names, for Compound's
`0x69d1e9bf07069eb098604962272a415811ae4c4f2a6cd7e8af7f7dfada4f159d` and
for the position manager's
`0xc30fbabcfe8545837a22df63b331eec5435e8a00cb92d1044e759b1a1c751ed2`.

[V] **Sources on the explorer.** Since 2026-11-27 the explorer shows
verified source for the instances of that day and of 2026-11-25 (its
`getsourcecode` answers for each, compiler 0.8.38): those of 2026-11-27
from `b11adb7cf2dcb2660b4c93c81c62f8945e246706`, and the seven of
2026-11-25 from `60e773be7c7f071a4e5a69f84e7af3697092a4ef`, the commit they
were deployed from. The three of 2026-11-28 since that day, from
`0359e51a09c18f1e93902587fc8373c4350668da` [V the explorer's answer
"Pass - Verified" to each submission]. For the policy of 2026-12-03 and its
install code no source was submitted from here, and for those of 2026-12-17,
of 2026-12-18, of 2026-12-22 and of 2026-12-24 none was submitted with the
broadcast [V each script's log]; whether the explorer shows one was not
checked for any of them.

### Contracts of others that the account uses

| Contract | Address |
|---|---|
| EntryPoint v0.7 | [`0x0000000071727De22E5E9d8BAf0edAc6f37da032`](https://sepolia.etherscan.io/address/0x0000000071727De22E5E9d8BAf0edAc6f37da032) |
| Kernel v3.3 | [`0xd6CEDDe84be40893d153Be9d467CD6aD37875b28`](https://sepolia.etherscan.io/address/0xd6CEDDe84be40893d153Be9d467CD6aD37875b28) |
| Kernel's factory | [`0x2577507b78c2008Ff367261CB6285d44ba5eF2E9`](https://sepolia.etherscan.io/address/0x2577507b78c2008Ff367261CB6285d44ba5eF2E9) |
| The staked factory in front of it | [`0xd703aaE79538628d27099B8c4f621bE4CCd142d5`](https://sepolia.etherscan.io/address/0xd703aaE79538628d27099B8c4f621bE4CCd142d5) |
| 1inch's router (AggregationRouterV6): the venue and the spender of 1inch's limit orders | [`0x111111125421cA6dc452d289314280a0f8842A65`](https://sepolia.etherscan.io/address/0x111111125421cA6dc452d289314280a0f8842A65) |
| Uniswap's SwapRouter02: the venue and the spender of a swap | [`0x3bFA4769FB09eefC5a80d6E87c3B9C650f7Ae48E`](https://sepolia.etherscan.io/address/0x3bFA4769FB09eefC5a80d6E87c3B9C650f7Ae48E) |
| Aave V3's pool: the venue and the spender of its decoder of rules | [`0x6Ae43d3271ff6888e7Fc43Fd7321a503ff738951`](https://sepolia.etherscan.io/address/0x6Ae43d3271ff6888e7Fc43Fd7321a503ff738951) |
| CCTP's `TokenMessengerV2`: the venue and the spender of its decoder of rules | [`0x8FE6B999Dc680CcFDD5Bf7EB0974218be2542DAA`](https://sepolia.etherscan.io/address/0x8FE6B999Dc680CcFDD5Bf7EB0974218be2542DAA) |
| Seaport 1.6: the venue of a bid | [`0x0000000000000068F116a894984e2DB1123eB395`](https://sepolia.etherscan.io/address/0x0000000000000068F116a894984e2DB1123eB395) |
| The conduit a bid's tokens are taken by (OpenSea's) | [`0x1E0049783F008A0085193E00003D00cd54003c71`](https://sepolia.etherscan.io/address/0x1E0049783F008A0085193E00003D00cd54003c71) |
| The escrow of x402's payment channels (`batch-settlement`): the venue of their decoder | [`0x4020074e9dF2ce1deE5A9C1b5c3f541D02a10003`](https://sepolia.etherscan.io/address/0x4020074e9dF2ce1deE5A9C1b5c3f541D02a10003) |
| Its collector, which brings a deposit in: that decoder's spender | [`0x4020806089470a89826cB9fB1f4059150b550004`](https://sepolia.etherscan.io/address/0x4020806089470a89826cB9fB1f4059150b550004) |

[V] Each venue and spender is what its decoder answers on this chain
(`venue()`, `spender()`), read on 2026-11-27, and again on 2026-12-31 from the
decoders of that day.

## Arc testnet (chain 5042002)

A chain whose gas token is USDC. The same commit as on the other
chains, at the same addresses. The tables are written from
`contracts/deployments/5042002.json`.

### This project's contracts

| Contract | Address | What it is |
|---|---|---|
| `P256Validator` | [`0xb273D9a23DaAa333E64db1ab19777E10bAC621D1`](https://explorer.testnet.arc.io/address/0xb273D9a23DaAa333E64db1ab19777E10bAC621D1) | the owner key: the account's root validator |
| `P256RecoveryValidator` | [`0xDfAc574bC734652BBbaf830A539f597BeD47Cbd0`](https://explorer.testnet.arc.io/address/0xDfAc574bC734652BBbaf830A539f597BeD47Cbd0) | the cold recovery key, granted only `changeRootValidator` |
| `TimelockedP256RecoveryValidator` | [`0x197D696d5f8001ECFFA033B6c90f5Df5398290Be`](https://explorer.testnet.arc.io/address/0x197D696d5f8001ECFFA033B6c90f5Df5398290Be) | the recovery key behind a delay the owner chose, between 10 minutes and 30 days: a takeover is started on chain and can be made only once the delay has passed; granted only `changeRootValidator` |
| `P256Signer` | [`0xDe183670683619450b54123e5E922a8A59750493`](https://explorer.testnet.arc.io/address/0xDe183670683619450b54123e5E922a8A59750493) | the agent key, as one Kernel permission |
| `AgentPolicy` | [`0xa644A43C5D1AdF2fa719A3eF4892751fFA8918f8`](https://explorer.testnet.arc.io/address/0xa644A43C5D1AdF2fa719A3eF4892751fFA8918f8) | the agent's mandate, with every feature of the instance on the other chains |
| `PolicyInstall` | [`0xF85106135c2becaE384C19677927099beC784B7b`](https://explorer.testnet.arc.io/address/0xF85106135c2becaE384C19677927099beC784B7b) | the policy's install code, with `setGuardian` and `pause`: the policy runs it by DELEGATECALL; nobody calls it (`INSTALL()` on the policy answers it) |
| `PolicyViews` | [`0xc68dDe069E874E59d4d05a3FB107F1e593d67c7b`](https://explorer.testnet.arc.io/address/0xc68dDe069E874E59d4d05a3FB107F1e593d67c7b) | the policy's views: the policy's fallback runs it by DELEGATECALL; nobody calls it (`VIEWS()` on the policy answers it) |
| `PolicyRecords` | [`0xB057b23cd583D79B44205454533c847FaF17fbD3`](https://explorer.testnet.arc.io/address/0xB057b23cd583D79B44205454533c847FaF17fbD3) | the registration of x402 authorizations and of a venue's orders, and the reclaim of an authorization: the policy runs it by DELEGATECALL; nobody calls it (`RECORDS()` on the policy answers it) |
| `SafeShapes` | [`0xCAa4Cfcf96fF2069d4A158C5df625963854dBD14`](https://explorer.testnet.arc.io/address/0xCAa4Cfcf96fF2069d4A158C5df625963854dBD14) | the shape judge for Safes; a mandate pins it by address and code hash |
| `CallRulesDecoder` for CCTP's messenger | [`0xC5135aC6A911B692173F2626dD57ff1D80d16F62`](https://explorer.testnet.arc.io/address/0xC5135aC6A911B692173F2626dD57ff1D80d16F62) | holds each argument of a call at Circle's `TokenMessengerV2` to the owner's rule (`callRulesCctpMessenger` in the file) |
| `CallRulesDecoder` for USYC's Teller | [`0x98E846cf22F0Cbe3485C633e44f0A04d67CC1438`](https://explorer.testnet.arc.io/address/0x98E846cf22F0Cbe3485C633e44f0A04d67CC1438) | the same for the Teller where USYC is bought and sold (`callRulesUsycTeller` in the file) |
| `GatewayIntentDecoder` | [`0xB203b623D276c6655d7EB472511956E80cdc4cf0`](https://explorer.testnet.arc.io/address/0xB203b623D276c6655d7EB472511956E80cdc4cf0) | judges a transfer at Circle's Gateway (a burn intent of the account) and a deposit into its wallet for the policy (`gatewayIntentDecoder` in the file); the phone shows its mandates from core 0.3.18 on |
| `SafeNonceAssert` | [`0x1Ae2E92D00Ec0520dBbF9f6e20bc18C9B9CefCD0`](https://explorer.testnet.arc.io/address/0x1Ae2E92D00Ec0520dBbF9f6e20bc18C9B9CefCD0) | the replay guard of an agent's Safe transaction |
| `WhitelistPaymaster` | [`0x38Ee9954eF664b6B5CEA0106bba6392E0551410a`](https://explorer.testnet.arc.io/address/0x38Ee9954eF664b6B5CEA0106bba6392E0551410a) | a gas sponsor with a budget per account; owner [`0x52370eE170c0E2767B32687166791973a0dE7966`](https://explorer.testnet.arc.io/address/0x52370eE170c0E2767B32687166791973a0dE7966) |
| `DemoCounter` | [`0x8BD66c1d311Dd290565D20f4e99d7CFD6B7E70F3`](https://explorer.testnet.arc.io/address/0x8BD66c1d311Dd290565D20f4e99d7CFD6B7E70F3) | a demo target, with no rights over anything |
| `JobEscrowDecoder` | [`0x63C043e2C40E708a92277c080E86Bdd327fa5596`](https://explorer.testnet.arc.io/address/0x63C043e2C40E708a92277c080E86Bdd327fa5596) | judges the calls the account makes as the client of an ERC-8183 job escrow for the policy (`jobEscrowDecoder` in the file); the phone shows its mandates from core 0.4.4 on |
| `X402ChannelDecoder` | [`0x868dF070c2BC1a4B5597402eD7934f89c0Ae0bf0`](https://explorer.testnet.arc.io/address/0x868dF070c2BC1a4B5597402eD7934f89c0Ae0bf0) | judges a deposit into a payment channel of x402's `batch-settlement` scheme, and its withdrawal, for the policy (`x402ChannelDecoder` in the file); the phone shows its mandates from core 0.4.4 on |
| `VoucherValidator` | [`0xfd7dA8ce089d9Fb911690a491bA2C0DF55c685A6`](https://explorer.testnet.arc.io/address/0xfd7dA8ce089d9Fb911690a491bA2C0DF55c685A6) | answers for the vouchers an agent signs on such channels, up to what the mandate was charged for; installed once an account by its owner; it reads the `AgentPolicy` and the `P256Signer` of this table |

As commit `3b9ce1a843149b4bc276110018a649c45d702728` builds them, every contract
at `VERSION` 0.1.0, deployed by `0x52370eE170c0E2767B32687166791973a0dE7966`
through the CREATE2 deployer, every transaction successful.

On 2027-01-01, the five whose code that commit builds anew since the redeploy of
2026-12-31, and `VoucherValidator`, whose creation code holds the policy's
address:

| Contract | Transaction | Block | Time (UTC) | Gas used (limit) |
|---|---|---|---|---|
| `P256RecoveryValidator` | [`0x652fd8371ce8d87241eb359eefae6ca77d33f9f0f6978fe5623a195454faf625`](https://explorer.testnet.arc.io/tx/0x652fd8371ce8d87241eb359eefae6ca77d33f9f0f6978fe5623a195454faf625) | 80426030 | 2027-01-01 16:54:14 | 471,535 (625,762) |
| `PolicyInstall` | [`0x1b4733704fb09b34556cbac9c5fed4c1e9f4f833c022e68a85ad72000eaaac57`](https://explorer.testnet.arc.io/tx/0x1b4733704fb09b34556cbac9c5fed4c1e9f4f833c022e68a85ad72000eaaac57) | 80426033 | 2027-01-01 16:54:15 | 3,227,743 (4,265,706) |
| `PolicyRecords` | [`0xd3f3aaf8af37ac52fa06fc3420e4f9996dca90dd7b42dcc06cc2bb9294f298c7`](https://explorer.testnet.arc.io/tx/0xd3f3aaf8af37ac52fa06fc3420e4f9996dca90dd7b42dcc06cc2bb9294f298c7) | 80426035 | 2027-01-01 16:54:16 | 1,828,796 (2,418,209) |
| `AgentPolicy` | [`0x832bcb9afbce7b0092855857e5263d202e4e3a18a86b15e3630b23872a6f5aa8`](https://explorer.testnet.arc.io/tx/0x832bcb9afbce7b0092855857e5263d202e4e3a18a86b15e3630b23872a6f5aa8) | 80426038 | 2027-01-01 16:54:18 | 2,929,978 (3,872,468) |
| `GatewayIntentDecoder` | [`0xeff0273a4c7fa5f33e646e64eaacfe64a95a9cb007c60dbf4a2babfbb5879d1f`](https://explorer.testnet.arc.io/tx/0xeff0273a4c7fa5f33e646e64eaacfe64a95a9cb007c60dbf4a2babfbb5879d1f) | 80426040 | 2027-01-01 16:54:19 | 1,025,301 (1,357,085) |
| `VoucherValidator` | [`0x97396654d136545c7998f60cc4d830e62e61cf6e6a8cac5f17acb3d5833392fe`](https://explorer.testnet.arc.io/tx/0x97396654d136545c7998f60cc4d830e62e61cf6e6a8cac5f17acb3d5833392fe) | 80426043 | 2027-01-01 16:54:20 | 986,813 (1,306,256) |

Nine of the others are contracts of
[the trial of 2026-12-28](#a-trial-of-the-source-after-v010-pre5-2026-12-28), which
has their transactions, and `X402ChannelDecoder` is of the redeploy of 2026-12-31:
the commit of each builds them as this one does, so the redeploy of 2027-01-01
found them at their addresses and left them.

| Contract | Transaction | Block | Time (UTC) | Gas used (limit) |
|---|---|---|---|---|
| `X402ChannelDecoder` | [`0xc1ac99e3206bd03cad4400c74e0e0f9cbef49ade81560fd8ed9fc3e0d2063a40`](https://explorer.testnet.arc.io/tx/0xc1ac99e3206bd03cad4400c74e0e0f9cbef49ade81560fd8ed9fc3e0d2063a40) | 80211179 | 2026-12-31 11:03:47 | 990,325 (1,310,894) |

The decoders of rules are not part of the deploy script and stay as they were
(`contracts/script/DeployCallRules.s.sol`). Their transactions, of 2026-11-27 (USYC's
2026-12-19):

| Contract | Transaction |
|---|---|
| `CallRulesDecoder` for CCTP's messenger | [`0xc6dd90aa8fe64fa33d098f62ba6ec678bf6260f7389f290a6a32e92a887c4879`](https://explorer.testnet.arc.io/tx/0xc6dd90aa8fe64fa33d098f62ba6ec678bf6260f7389f290a6a32e92a887c4879) |
| `CallRulesDecoder` for USYC's Teller | [`0xe59bb93e9ebf26e9b7ff0d78fd8df16b39fd35e9830286218411d05d65863310`](https://explorer.testnet.arc.io/tx/0xe59bb93e9ebf26e9b7ff0d78fd8df16b39fd35e9830286218411d05d65863310) |

[V] The policy, its parts and the other modules, read on 2027-01-01: the code and
hashes given for [Base Sepolia](#base-sepolia-chain-84532).

[V] **The venue decoders' code,** read on 2027-01-01: the build's outside the
immutable slots, which hold this chain's venue, spender and signing domains, and
the hash the phone's build names, from core 0.4.6 on for the decoders of that day
and from core 0.4.4 on for the others. Each answers `venue()` and
`spender()` with the contracts of the last table of this chain.

| Contract | Runtime code | Its keccak hash |
|---|---|---|
| `GatewayIntentDecoder` | 4,391 bytes | `0x972dc9d7c9532dd4f48dd54aced4ea7c27d1017d6d920f99c1bfc0852c3ce6f8` |
| `X402ChannelDecoder` | 4,122 bytes | `0xeaab0df3c75edc8199930641d35e2b0acb55bf8ca78b815e544b0b3a1e2ca6df` |
| `JobEscrowDecoder` | 3,088 bytes | `0x50163776bd6d2c81e081f689b7c54bddf0920f1be057eb7b1e38411d4082cc5e` |

No source was submitted to the explorer with the redeploy.

[V] **The decoder for USYC's Teller.** Read from the chain on 2026-12-19:
its transaction is in block 78105150, of 2026-12-19 06:07:54 UTC, sent by
the gas wallet to the CREATE2 deployer, and used 826,737 gas of a limit of
1,094,854 (the chain's estimate and 30%); the receipt is successful. The
code at the address is 3,539 bytes with the keccak hash
`0xd493f0f8975180cd1db63eb7b55ae0369b2fb1976946b4b7914b0dfe4d3cad90`, the
build's with the Teller as both immutables, as a rehearsal on a fork of
this chain had it; `venue()` and `spender()` answer the Teller,
`VERSION()` 0.1.0, and `checkConfig` takes the rules of the recipe in
[`DAPPS.md`](DAPPS.md) (their hash
`0xb284ecdf09af85e9b532e1fb278f8cb0c4044c50ae674b0a376ca7f3bac314d4`). No
source was submitted to the explorer with it.

**No trading venue is decoded here.** [V, read on 2026-11-27] CoW's
settlement and 1inch's router have no code at their addresses on this
chain, so the deploy script deployed no decoder for them. Seaport is
there; the conduit the bid decoder is built for is not, so that decoder
was not deployed either. The deploy script's venue decoders here are
Circle's Gateway's, the job escrow's and the payment channels', above.

**The gas token is USDC, and it has two forms over one balance.** [V, read
on 2026-11-27] As the native token it has 18 decimals: value sent and gas
are counted in it. As the token
[`0x3600000000000000000000000000000000000000`](https://explorer.testnet.arc.io/address/0x3600000000000000000000000000000000000000)
it has 6: `transfer`, `approve` and the signed authorizations move the same
balance. A mandate has a limit for each form, and each holds its own: the
native cap and budget hold value and gas, the token's limit holds its
transfers and approvals. An owner sets both. A payee list for the token
holds its transfers, approvals and authorizations, not the gas: gas is paid
by the native form, in the same USDC, to whoever bundles the operation, up
to the native budget (#283). The phone names native
amounts in USDC on this chain and says so on a mandate's review (core
0.3.8 and later). On the current policy a mandate may also name the token
as the native token's face (#261): its movements then count against the
native cap and budget as well, so that the budget bounds all of it. The
CLI accepts a face on this chain only, and the phone shows it as "One
budget" (core 0.3.10 and later). Since the instance of 2026-12-24 an x402
payment in the face that is reclaimed gives its native charge back with the
token's (AK8-11); on the instance of 2026-12-22 the native charge stayed.

### A trial of the source after `v0.1.0-pre.5`, 2026-12-28

The source as it stood after the changes to the contracts since that release
(#702, #717, #674, fewer storage reads, the compiler's newer mode), deployed
beside the instances of that time to be tried on a network before it was audited.
Built from `1bbeadf143ba06240fc92db7a8fd2f30ec7c1423`. **From 2026-12-31 these were the
instances of record here:** `4f608cd8eeb52f84671d4c1648e93f3a981e44a5`, the commit of that
redeploy, builds each of them the same, so its script found them at their
addresses and `contracts/deployments/5042002.json` named them. Nine still are.
The redeploy of 2027-01-01 replaced `P256RecoveryValidator`, `PolicyInstall`,
`PolicyRecords`, `AgentPolicy` and `GatewayIntentDecoder`, which the file keeps
under their versioned keys.

| Contract | Address | Transaction |
|---|---|---|
| `P256Validator` | [`0xb273D9a23DaAa333E64db1ab19777E10bAC621D1`](https://explorer.testnet.arc.io/address/0xb273D9a23DaAa333E64db1ab19777E10bAC621D1) | [`0x03a9b0d817b676671fc920024556a6c4e99a0ace26b4c12eef486f3caffbcfdb`](https://explorer.testnet.arc.io/tx/0x03a9b0d817b676671fc920024556a6c4e99a0ace26b4c12eef486f3caffbcfdb) |
| `P256RecoveryValidator` | [`0x0fe27896f355Ff1116e0D4861C6fB94746AA14C4`](https://explorer.testnet.arc.io/address/0x0fe27896f355Ff1116e0D4861C6fB94746AA14C4) | [`0x5d6cab49c9ffd128a2c635e3630306792778a36a39d763679a7d59d5381f60a9`](https://explorer.testnet.arc.io/tx/0x5d6cab49c9ffd128a2c635e3630306792778a36a39d763679a7d59d5381f60a9) |
| `TimelockedP256RecoveryValidator` | [`0x197D696d5f8001ECFFA033B6c90f5Df5398290Be`](https://explorer.testnet.arc.io/address/0x197D696d5f8001ECFFA033B6c90f5Df5398290Be) | [`0x953c7a697b55e95d3ca5dc6f69c56849a1e538de50a594eabc432057421503f8`](https://explorer.testnet.arc.io/tx/0x953c7a697b55e95d3ca5dc6f69c56849a1e538de50a594eabc432057421503f8) |
| `P256Signer` | [`0xDe183670683619450b54123e5E922a8A59750493`](https://explorer.testnet.arc.io/address/0xDe183670683619450b54123e5E922a8A59750493) | [`0x4cc351e190846758a26265d52577a6a73162c931de01e40ad01ec31d251c869e`](https://explorer.testnet.arc.io/tx/0x4cc351e190846758a26265d52577a6a73162c931de01e40ad01ec31d251c869e) |
| `SafeNonceAssert` | [`0x1Ae2E92D00Ec0520dBbF9f6e20bc18C9B9CefCD0`](https://explorer.testnet.arc.io/address/0x1Ae2E92D00Ec0520dBbF9f6e20bc18C9B9CefCD0) | [`0xb7350e693ca0f24ee49b138776a06b13cea96fc3883a833d3aa03ccd26036b50`](https://explorer.testnet.arc.io/tx/0xb7350e693ca0f24ee49b138776a06b13cea96fc3883a833d3aa03ccd26036b50) |
| `SafeShapes` | [`0xCAa4Cfcf96fF2069d4A158C5df625963854dBD14`](https://explorer.testnet.arc.io/address/0xCAa4Cfcf96fF2069d4A158C5df625963854dBD14) | [`0xf148f4b924db231a1a0b72636ab2a84cbc5fabd3670224673bc5fd220f14da80`](https://explorer.testnet.arc.io/tx/0xf148f4b924db231a1a0b72636ab2a84cbc5fabd3670224673bc5fd220f14da80) |
| `PolicyInstall` | [`0x505E7d9Cd593995F97830be300E71F719d5397EB`](https://explorer.testnet.arc.io/address/0x505E7d9Cd593995F97830be300E71F719d5397EB) | [`0xa14dad4e93b43a1b0b6d6c45bf472463f1e3be89ba13441668fb53c97d0956ba`](https://explorer.testnet.arc.io/tx/0xa14dad4e93b43a1b0b6d6c45bf472463f1e3be89ba13441668fb53c97d0956ba) |
| `PolicyViews` | [`0xc68dDe069E874E59d4d05a3FB107F1e593d67c7b`](https://explorer.testnet.arc.io/address/0xc68dDe069E874E59d4d05a3FB107F1e593d67c7b) | [`0x4164c0879624963413116f1bdf0c52899768f83ff6454d96964a9f7b03d066ab`](https://explorer.testnet.arc.io/tx/0x4164c0879624963413116f1bdf0c52899768f83ff6454d96964a9f7b03d066ab) |
| `PolicyRecords` | [`0xC9DBE8adb0B4b99Fe466e8cBeF34cAf31Ac1812F`](https://explorer.testnet.arc.io/address/0xC9DBE8adb0B4b99Fe466e8cBeF34cAf31Ac1812F) | [`0xbcf5d872c1802806ff50e9fe83a17583e64f365c28010622cff9e0e48c5678d6`](https://explorer.testnet.arc.io/tx/0xbcf5d872c1802806ff50e9fe83a17583e64f365c28010622cff9e0e48c5678d6) |
| `AgentPolicy` | [`0x21DD7663E60edbf40d8EE6C7c0f77F821F8174f3`](https://explorer.testnet.arc.io/address/0x21DD7663E60edbf40d8EE6C7c0f77F821F8174f3) | [`0xfb2181b0d9c34cc6a0b9b3dcb3efa93f8b05ce451eb17acdc9b12a6ecfea9e57`](https://explorer.testnet.arc.io/tx/0xfb2181b0d9c34cc6a0b9b3dcb3efa93f8b05ce451eb17acdc9b12a6ecfea9e57) |
| `DemoCounter` | [`0x8BD66c1d311Dd290565D20f4e99d7CFD6B7E70F3`](https://explorer.testnet.arc.io/address/0x8BD66c1d311Dd290565D20f4e99d7CFD6B7E70F3) | [`0x63136041c6cb14b9c5bc1aa0ada4607d947beb9f1579b9989d92d7b9a46af762`](https://explorer.testnet.arc.io/tx/0x63136041c6cb14b9c5bc1aa0ada4607d947beb9f1579b9989d92d7b9a46af762) |
| `WhitelistPaymaster` | [`0x38Ee9954eF664b6B5CEA0106bba6392E0551410a`](https://explorer.testnet.arc.io/address/0x38Ee9954eF664b6B5CEA0106bba6392E0551410a) | [`0x5f9dfa84b4dda1b238f4ddd562d72cfb2e044847e08d5a446684d99e286011c1`](https://explorer.testnet.arc.io/tx/0x5f9dfa84b4dda1b238f4ddd562d72cfb2e044847e08d5a446684d99e286011c1) |
| `GatewayIntentDecoder` | [`0x3a125c17660468F6f9F6F5757865dF26899bCdf9`](https://explorer.testnet.arc.io/address/0x3a125c17660468F6f9F6F5757865dF26899bCdf9) | [`0x7a4d7c77cf1e927d77158f50ad8f4db05e2d45ff25071edaaa2952054cf2ba72`](https://explorer.testnet.arc.io/tx/0x7a4d7c77cf1e927d77158f50ad8f4db05e2d45ff25071edaaa2952054cf2ba72) |
| `JobEscrowDecoder` | [`0x63C043e2C40E708a92277c080E86Bdd327fa5596`](https://explorer.testnet.arc.io/address/0x63C043e2C40E708a92277c080E86Bdd327fa5596) | [`0xd3df10d89637e8602e5145c374c82cb6dbf915225cadb6d645a74f49e9cb8d03`](https://explorer.testnet.arc.io/tx/0xd3df10d89637e8602e5145c374c82cb6dbf915225cadb6d645a74f49e9cb8d03) |

[V, 2026-12-28, through a second node] Each contract's code equals the build's
outside its immutables, the policy names the three parts and the assert of
this table, and every transaction of this section succeeded.

**What was run.** One account,
[`0x552AA5fEf53c1AbC9b0bCe0a09464A91295Ff7E5`](https://explorer.testnet.arc.io/address/0x552AA5fEf53c1AbC9b0bCe0a09464A91295Ff7E5),
made for the trial with software keys, and two mandates: one for x402, given
with the account's first operation, and one for jobs, added by the owner's key.
The jobs' mandate allowed 0.15 USDC a job and 0.30 USDC a period, at the
ERC-8183 escrow `0x0747EEf0706327138c69792bF28Cd525089e4583`, for one provider
and one evaluator.

| Step | Transaction | What the chain said |
|---|---|---|
| the account's first operation, a call to the demo counter | [`0xd3fe14e37f3597fdffa102b2f716f4d3ef1f6d883c1d3c042d94e33e313d7ae5`](https://explorer.testnet.arc.io/tx/0xd3fe14e37f3597fdffa102b2f716f4d3ef1f6d883c1d3c042d94e33e313d7ae5) | the account exists, with the x402 mandate |
| the jobs' mandate added | [`0xba907969a7d0b551052d80c9d00cd804a66ff116afed77b825555e71c5cc095a`](https://explorer.testnet.arc.io/tx/0xba907969a7d0b551052d80c9d00cd804a66ff116afed77b825555e71c5cc095a) | `permission show --check` finds the config on the chain |
| job 197296 opened, 600 seconds long | [`0x3144159e51a32703eb7f3fc4edcf1612af9b6f429818b0eb07be7a90cbe78fdc`](https://explorer.testnet.arc.io/tx/0x3144159e51a32703eb7f3fc4edcf1612af9b6f429818b0eb07be7a90cbe78fdc) | |
| job 197296 paid | [`0xc15d4edc613a82065a88d51f7e4030c6d80a3a9721a77063c0380020613bae06`](https://explorer.testnet.arc.io/tx/0xc15d4edc613a82065a88d51f7e4030c6d80a3a9721a77063c0380020613bae06) | 0.15 USDC charged |
| job 197297 opened | [`0x4fcf79da9966ecabf95969e839e05349ffd003da9d0ca1e4882e1db9f4210e08`](https://explorer.testnet.arc.io/tx/0x4fcf79da9966ecabf95969e839e05349ffd003da9d0ca1e4882e1db9f4210e08) | |
| job 197297 paid | [`0x6d7672ea11d4f32650905c27ffd59a30cd0bc433be4ad54343457e5a9c119e9f`](https://explorer.testnet.arc.io/tx/0x6d7672ea11d4f32650905c27ffd59a30cd0bc433be4ad54343457e5a9c119e9f) | 0.15 USDC charged: the period's budget is used up |
| job 197297 handed in by the provider | [`0x8fb8dbc3e5adc76e437a846ac75badd6d41402e7b55e7ea006611340008c5b53`](https://explorer.testnet.arc.io/tx/0x8fb8dbc3e5adc76e437a846ac75badd6d41402e7b55e7ea006611340008c5b53) | |
| job 197297 accepted by the evaluator | [`0xc70e6a2a77c041b95885ec217d8b9549c00164ec1ea44e2f69b7fa83f625445b`](https://explorer.testnet.arc.io/tx/0xc70e6a2a77c041b95885ec217d8b9549c00164ec1ea44e2f69b7fa83f625445b) | the escrow pays the provider |
| an x402 payment of 0.01 USDC registered | [`0xe9aace22d6b9ff18b7a1661dda23755d92e42a1aa10c6737562baf77e7ea2195`](https://explorer.testnet.arc.io/tx/0xe9aace22d6b9ff18b7a1661dda23755d92e42a1aa10c6737562baf77e7ea2195) | |
| the seller settles it | [`0x1e9e0b4a2eb184629f39e66f9439cc3c2b101b7a1fbc22efa6014c0f820ae4c0`](https://explorer.testnet.arc.io/tx/0x1e9e0b4a2eb184629f39e66f9439cc3c2b101b7a1fbc22efa6014c0f820ae4c0) | `x402 payments` lists it as settled |
| job 197296, unanswered, taken back after its end (`job refund`) | [`0xa906fde4a144f4daf104ddf6d7059ad2e62a8911d10018ba7cb5415a7d4ef8b9`](https://explorer.testnet.arc.io/tx/0xa906fde4a144f4daf104ddf6d7059ad2e62a8911d10018ba7cb5415a7d4ef8b9) | 0.15 USDC returned, and 0.15 USDC given back to the budget |
| job 197298 opened | [`0x4d8ba3138aceabe4b3ea4629cb6f9b1e7039cc4f3912ffd7a3aeb6553b4dca8a`](https://explorer.testnet.arc.io/tx/0x4d8ba3138aceabe4b3ea4629cb6f9b1e7039cc4f3912ffd7a3aeb6553b4dca8a) | |
| job 197298 paid from the budget that came back | [`0xe3d58ac0f4c23d0ee4dd4b5317b1b849dd4c0acd850325fd7016003a74a83bdb`](https://explorer.testnet.arc.io/tx/0xe3d58ac0f4c23d0ee4dd4b5317b1b849dd4c0acd850325fd7016003a74a83bdb) | 0.15 USDC charged |
| job 197298 handed in | [`0x17227c8209c5b803db6d8139371b2d32ba015913c200939880d24ffb0ba7aca9`](https://explorer.testnet.arc.io/tx/0x17227c8209c5b803db6d8139371b2d32ba015913c200939880d24ffb0ba7aca9) | |
| job 197298 accepted | [`0x5cdc52cdb6fd3eda4d2b199c623fe06f2a7fe5eca7cf6f39623aebf46e539991`](https://explorer.testnet.arc.io/tx/0x5cdc52cdb6fd3eda4d2b199c623fe06f2a7fe5eca7cf6f39623aebf46e539991) | |

The escrow answers for the three jobs what these steps say: 197296 expired,
197297 and 197298 completed [V `getJob`, 2026-12-28]. Paying a job took about
392,000 gas, opening one 381,000 to 401,000, and the refund 263,000.

**What it did not try:** a hardware key, the phone, a paymaster, the Gateway
decoder deployed with it, a rejected job, and a rotation from an instance of
record of that time to these. No source was submitted to the explorer.

### Earlier instances, still recorded

| Key | Address | Why it was replaced |
|---|---|---|
| `agentPolicyV8` | [`0x21DD7663E60edbf40d8EE6C7c0f77F821F8174f3`](https://explorer.testnet.arc.io/address/0x21DD7663E60edbf40d8EE6C7c0f77F821F8174f3) | it asks a venue's decoder for `venue()` and `spender()` again at each registration and each reclaim, where the current one judges by what install kept, and it does not refuse by a rule of its own a call a decoder judged at the account or at the policy (#817). It answers for an ended installation's counts and totals, so a rotation off it carries them |
| `policyInstallV6` | [`0x505E7d9Cd593995F97830be300E71F719d5397EB`](https://explorer.testnet.arc.io/address/0x505E7d9Cd593995F97830be300E71F719d5397EB) | the install code of `agentPolicyV8`, replaced with it: it takes a shape judge named twice in one mandate (#819) |
| `policyRecordsV3` | [`0xC9DBE8adb0B4b99Fe466e8cBeF34cAf31Ac1812F`](https://explorer.testnet.arc.io/address/0xC9DBE8adb0B4b99Fe466e8cBeF34cAf31Ac1812F) | the records code of `agentPolicyV8`, replaced with it (#817) |
| `p256RecoveryValidatorV3` | [`0x0fe27896f355Ff1116e0D4861C6fB94746AA14C4`](https://explorer.testnet.arc.io/address/0x0fe27896f355Ff1116e0D4861C6fB94746AA14C4) | before it is the account's root it accepts from the recovery key any call whose selector the owner granted to it, and so a takeover that names another validator of the account (#816); a key on it takes the account over as before |
| `gatewayIntentDecoderV2` | [`0x3a125c17660468F6f9F6F5757865dF26899bCdf9`](https://explorer.testnet.arc.io/address/0x3a125c17660468F6f9F6F5757865dF26899bCdf9) | its `judge` accepts a route without a minter or a destination token, under a config that lists one (#820) |
| `voucherValidatorV1` | [`0x06ba489DDe06CAc102082aC6a769F3906AC4597a`](https://explorer.testnet.arc.io/address/0x06ba489DDe06CAc102082aC6a769F3906AC4597a) | it answers for `agentPolicyV8`, replaced with it; the same source |
| `agentPolicyV7` | [`0x6C7D35414A2A3Fa1e7C3aa2AeB8f060bed52FF37`](https://explorer.testnet.arc.io/address/0x6C7D35414A2A3Fa1e7C3aa2AeB8f060bed52FF37) | it announces an x402 payment, an order or a judged call when the operation runs and not where validation books it (#702), and it has no refund from a venue and refuses a call that names no amount (#674). It answers for an ended installation's counts and totals, so a rotation off it carries them |
| `policyInstallV5` | [`0x33Ea6608713c08197CD604008eFBF11f6399253E`](https://explorer.testnet.arc.io/address/0x33Ea6608713c08197CD604008eFBF11f6399253E) | the install code of `agentPolicyV7`, replaced with it |
| `policyViewsV1` | [`0xE0A2D6Dc64b9DEE5C4FE23e45Ff51ABd56c8c660`](https://explorer.testnet.arc.io/address/0xE0A2D6Dc64b9DEE5C4FE23e45Ff51ABd56c8c660) | the views' code of `agentPolicyV7`, replaced with it |
| `policyRecordsV2` | [`0x931204F9968676DcBd6F458eBb31b24CCb4bE1F4`](https://explorer.testnet.arc.io/address/0x931204F9968676DcBd6F458eBb31b24CCb4bE1F4) | the records code of `agentPolicyV7`, replaced with it |
| `p256ValidatorV2` | [`0xcF7EC314c43E801c358e6e9F23Af183740aDF26e`](https://explorer.testnet.arc.io/address/0xcF7EC314c43E801c358e6e9F23Af183740aDF26e) | the redeploy: the same source, compiled through solc's IR since |
| `p256RecoveryValidatorV2` | [`0x44fA0e3F00Cca36cb81fB66bb5941528a44A49c4`](https://explorer.testnet.arc.io/address/0x44fA0e3F00Cca36cb81fB66bb5941528a44A49c4) | the redeploy: the same source, compiled through solc's IR since |
| `timelockedP256RecoveryValidatorV1` | [`0x3c7DcC103baEeaeBC43b648dB0484f0aC7D88860`](https://explorer.testnet.arc.io/address/0x3c7DcC103baEeaeBC43b648dB0484f0aC7D88860) | the redeploy: the same source, compiled through solc's IR since |
| `p256SignerV2` | [`0x45bEDc30Fa5096c71A989006aB96d3268974538F`](https://explorer.testnet.arc.io/address/0x45bEDc30Fa5096c71A989006aB96d3268974538F) | the redeploy: the same source, compiled through solc's IR since |
| `safeNonceAssertV1` | [`0x29f600cBcdC5221a63bD5c88F4a75E20c5CBe219`](https://explorer.testnet.arc.io/address/0x29f600cBcdC5221a63bD5c88F4a75E20c5CBe219) | the redeploy: the same source, compiled through solc's IR since |
| `safeShapesV1` | [`0xd1c99a6756b691F606a7B97AEF4f1cc8A4d700Ad`](https://explorer.testnet.arc.io/address/0xd1c99a6756b691F606a7B97AEF4f1cc8A4d700Ad) | the redeploy: the same source, compiled through solc's IR since |
| `demoCounterV1` | [`0x29da894F3E456CAC92b3EC76710524E74411E99f`](https://explorer.testnet.arc.io/address/0x29da894F3E456CAC92b3EC76710524E74411E99f) | the redeploy: the same source, compiled through solc's IR since |
| `whitelistPaymasterV1` | [`0x657792557C1D40f2Da031FD7aB277078D2c0a4cb`](https://explorer.testnet.arc.io/address/0x657792557C1D40f2Da031FD7aB277078D2c0a4cb) | the redeploy: the same source, compiled through solc's IR since; owner [`0x52370eE170c0E2767B32687166791973a0dE7966`](https://explorer.testnet.arc.io/address/0x52370eE170c0E2767B32687166791973a0dE7966) |
| `gatewayIntentDecoderV1` | [`0x2404898Ca32b6c05EB3F0f33cA6a034F69661099`](https://explorer.testnet.arc.io/address/0x2404898Ca32b6c05EB3F0f33cA6a034F69661099) | the redeploy: the same source, compiled through solc's IR since |
| `agentPolicyV6` | [`0x7F6a41092352164d66F0be0D0a5Da7e8df56CD17`](https://explorer.testnet.arc.io/address/0x7F6a41092352164d66F0be0D0a5Da7e8df56CD17) | its records code returns the token's charge alone when an x402 payment is reclaimed, so where a mandate has a native face the native charge stays (AK8-11). It has every other rule of the current instance and answers for an ended installation's counts and totals, so a rotation off it carries them. Built from `fd7833891db5a21163feeb7060dca434ccfb4d82`, deployed on 2026-12-22 in transaction [`0x9ab3a1caa05b7690d6e74b56c0c8787cacfe3736493c36bfe28c6d0e2e39c3c3`](https://explorer.testnet.arc.io/tx/0x9ab3a1caa05b7690d6e74b56c0c8787cacfe3736493c36bfe28c6d0e2e39c3c3), replaced on 2026-12-24 |
| `policyRecordsV1` | [`0xBd9882aDC5dacF0c7B4B7aC1a19cE0fceD7dd008`](https://explorer.testnet.arc.io/address/0xBd9882aDC5dacF0c7B4B7aC1a19cE0fceD7dd008) | the records code of `agentPolicyV6`, deployed on 2026-12-22 in transaction [`0xe025cfffb566ad16ee771d44c370433e4da079728794ef7396a2ceb07107dd37`](https://explorer.testnet.arc.io/tx/0xe025cfffb566ad16ee771d44c370433e4da079728794ef7396a2ceb07107dd37) and replaced with it |
| `agentPolicyV5` | [`0x1fCc37F0227046d939cccb04D7Fb89C1774603B4`](https://explorer.testnet.arc.io/address/0x1fCc37F0227046d939cccb04D7Fb89C1774603B4) | it is from before the rules of #514: it installs a token or an id without a payee list, holds no ceiling on the price per gas and names no paymaster. It has the target rule of #495 and answers for an ended installation's counts and totals, so a rotation off it carries them. Built from `a6315cf4c74c4d297c589c1c4ceb3a4ce9e37495`, deployed on 2026-12-18 in transaction [`0x2872c2b4668a6fdf325452b3ca894b7ab816dae290bac2649a6973a1a5873bfd`](https://explorer.testnet.arc.io/tx/0x2872c2b4668a6fdf325452b3ca894b7ab816dae290bac2649a6973a1a5873bfd), replaced on 2026-12-22 |
| `policyInstallV4` | [`0xdaf2F1FE1793A7c551F09dCe6b9731A99c90913b`](https://explorer.testnet.arc.io/address/0xdaf2F1FE1793A7c551F09dCe6b9731A99c90913b) | the install code of `agentPolicyV5`, created in its transaction and replaced with it |
| `agentPolicyV4` | [`0x0cE01e5dC94cCa22db64D9c846ccfb9a5F4B35Aa`](https://explorer.testnet.arc.io/address/0x0cE01e5dC94cCa22db64D9c846ccfb9a5F4B35Aa) | it is from before the target rule of #495: it lets a mandate name a validator the account has installed, and a module's `onInstall` and `onUninstall`. It has totals over a mandate's life (#470) and answers for an ended installation's counts and totals, so a rotation off it carries them. Built from `bcc8515366bd6f62193537a0f008fc70e5c269dd`, deployed on 2026-12-17 in transaction [`0x18983a6276a63232bcaf1f44bb64e6a40a10a33bdf1837e0126cd639dce49b3a`](https://explorer.testnet.arc.io/tx/0x18983a6276a63232bcaf1f44bb64e6a40a10a33bdf1837e0126cd639dce49b3a), replaced on 2026-12-18 |
| `policyInstallV3` | [`0xC2e068259b443bfE291453f6762F2e8A89a1a428`](https://explorer.testnet.arc.io/address/0xC2e068259b443bfE291453f6762F2e8A89a1a428) | the install code of `agentPolicyV4`, created in its transaction and replaced with it |
| `agentPolicyV3` | [`0xA093527dD217A4BA397D611F3c3F161358fEEC9c`](https://explorer.testnet.arc.io/address/0xA093527dD217A4BA397D611F3c3F161358fEEC9c) | it has no totals over a mandate's life (#470) and refuses the twenty-one-word install form. It answers for an ended installation's counts, so a rotation off it carries them (#287). Built from `db685896acc99c6197cf970369921c4ba6c9011f`, deployed on 2026-12-04 in transaction [`0x6f9a7e9abeb88d4bcb1ab1830dbf10a7c0a2d1302ea6f092bf415725b6e26c6a`](https://explorer.testnet.arc.io/tx/0x6f9a7e9abeb88d4bcb1ab1830dbf10a7c0a2d1302ea6f092bf415725b6e26c6a), replaced on 2026-12-17 |
| `policyInstallV2` | [`0x3c47a6353D173A369436D5b8617D6AC817c86A45`](https://explorer.testnet.arc.io/address/0x3c47a6353D173A369436D5b8617D6AC817c86A45) | the install code of `agentPolicyV3`, created in its transaction and replaced with it |
| `agentPolicyV2` | [`0xB9028D3f62B18c2673e7139D7beCa63Dbd5c9cdF`](https://explorer.testnet.arc.io/address/0xB9028D3f62B18c2673e7139D7beCa63Dbd5c9cdF) | it lacks the guards of #282 and #285, the judge's gas bound (#263) and the view of who paused (#264), and it has no views of its counts, so a rotation off it carries nothing (#287). The divided policy (#251), built from `0359e51a09c18f1e93902587fc8373c4350668da`, deployed on 2026-11-28 in transaction [`0x1885115f436304ff9d9fa39b973c7bf8d971b2fa460907d795b270297d13fa24`](https://explorer.testnet.arc.io/tx/0x1885115f436304ff9d9fa39b973c7bf8d971b2fa460907d795b270297d13fa24) |
| `policyInstallV1` | [`0x4Ff335c1811c6cDfF6CA228f3C438175B2985218`](https://explorer.testnet.arc.io/address/0x4Ff335c1811c6cDfF6CA228f3C438175B2985218) | the install code of `agentPolicyV2`, created in its transaction and replaced with it |
| `agentPolicyV1` | [`0xdA16ba0d5C8aC6D5599A444c1e1e3bCD6c97c0C6`](https://explorer.testnet.arc.io/address/0xdA16ba0d5C8aC6D5599A444c1e1e3bCD6c97c0C6) | the whole policy, before the division (#251): no shape judges, no guardian, and no one budget, which this chain's two forms of USDC call for; and it lets gas pass the native budget through a paymaster field naming the zero address (#244). Built from `b11adb7cf2dcb2660b4c93c81c62f8945e246706`, deployed on 2026-11-27 in transaction [`0xb1a8064d9526827eb6c4a22e6e36a6ba9d9577375f89fe937c7a41114ae60691`](https://explorer.testnet.arc.io/tx/0xb1a8064d9526827eb6c4a22e6e36a6ba9d9577375f89fe937c7a41114ae60691), replaced on 2026-11-28 |
| `p256ValidatorV1` | [`0x9b6f7A83e10F3360af6B34F672c0AC5295f72d63`](https://explorer.testnet.arc.io/address/0x9b6f7A83e10F3360af6B34F672c0AC5295f72d63) | it is from before the rule of #577: it stores the curve's point with x = 0 at install and then reads it as no key. Built from `b11adb7cf2dcb2660b4c93c81c62f8945e246706`, deployed on 2026-11-27 in transaction [`0x7481603778e793e4689c7f198cfecebde5f1fa856dd9a75f0a0a741f00a53acf`](https://explorer.testnet.arc.io/tx/0x7481603778e793e4689c7f198cfecebde5f1fa856dd9a75f0a0a741f00a53acf), replaced on 2026-12-24 |
| `p256RecoveryValidatorV1` | [`0xb7a06e6c7B5cC9852578EF89f38d161C31218047`](https://explorer.testnet.arc.io/address/0xb7a06e6c7B5cC9852578EF89f38d161C31218047) | it is from before the rule of #577: it stores the curve's point with x = 0 at install and then reads it as no key. Built from `b11adb7cf2dcb2660b4c93c81c62f8945e246706`, deployed on 2026-11-27 in transaction [`0xf24b92cd3c6ade2b49fad64e80cd0b5f873461a42aa9ddaa17ce2f7fde9e6579`](https://explorer.testnet.arc.io/tx/0xf24b92cd3c6ade2b49fad64e80cd0b5f873461a42aa9ddaa17ce2f7fde9e6579), replaced on 2026-12-24 |
| `p256SignerV1` | [`0xd88d25Ca3e042A28893781935756ee90Bc2d2769`](https://explorer.testnet.arc.io/address/0xd88d25Ca3e042A28893781935756ee90Bc2d2769) | it is from before the rule of #577: it stores the curve's point with x = 0 at install and then reads it as no key. Built from `b11adb7cf2dcb2660b4c93c81c62f8945e246706`, deployed on 2026-11-27 in transaction [`0xf3306255854ee15e4b8aa0eaacebde088974ed35d377cfff53362ac1935648cd`](https://explorer.testnet.arc.io/tx/0xf3306255854ee15e4b8aa0eaacebde088974ed35d377cfff53362ac1935648cd), replaced on 2026-12-24 |

#### The instances of 2026-12-31 that the redeploy of 2027-01-01 replaced

As commit `4f608cd8eeb52f84671d4c1648e93f3a981e44a5` builds them. Five of them were
deployed by [the trial of 2026-12-28](#a-trial-of-the-source-after-v010-pre5-2026-12-28),
which has their transactions, and `VoucherValidator` by the redeploy of
2026-12-31:

| Contract | Transaction | Block | Time (UTC) | Gas used (limit) |
|---|---|---|---|---|
| `VoucherValidator` | [`0x7217a95b83e7f6adc82952f5a17a0633581365be04c5e70899d829499f634660`](https://explorer.testnet.arc.io/tx/0x7217a95b83e7f6adc82952f5a17a0633581365be04c5e70899d829499f634660) | 80211180 | 2026-12-31 11:03:48 | 986,813 (1,306,256) |

[V] Their code, as read from this chain on 2026-12-31 after its transactions:

| Contract | Runtime code | Its keccak hash |
|---|---|---|
| `AgentPolicy` | 13,170 bytes | `0x4bbb5759e8abb8da14bfc985f01d7f56dab438b6c689e917f5f1135a6a65c3c5` |
| `PolicyInstall` | 14,484 bytes | `0xf4af3c729c41ffa2ba028389302e9f3ca75007b1c295f0a6d639ac76110745a4` |
| `PolicyRecords` | 8,343 bytes | `0x7e06d1644cfbad10c70140ecee01079ba34bc645c3d19d6f8e3a4348b7092a62` |
| `P256RecoveryValidator` | 1,543 bytes | `0x0de082da493fff966ab8227a18f4070bcf0d8a1d0d933fa684d2e29421a7e8f7` |
| `GatewayIntentDecoder` | 4,342 bytes | `0xb1382ec12bca6811dfca9b84fda9ee95176f5592666b3c335e2a77162207b43d` |
| `VoucherValidator` | 4,278 bytes | `0xa8d2740ccd890d71de7c665d078b56028eabf73881b0e3cb0e7d27215f8e9ec9` |

What each lacks is in the table above.

#### The instances current until 2026-12-31, as they were deployed and read back

As commit `e43ff74dccabb8be9e9c46a72bed673f30c915d6` built them, every contract
at `VERSION` 0.1.0, deployed with `contracts/script/Deploy.s.sol` and the
decoders of rules with `contracts/script/DeployCallRules.s.sol`, by
`0x52370eE170c0E2767B32687166791973a0dE7966`, each through the CREATE2
deployer, every transaction successful: `AgentPolicy`, `PolicyRecords`, the
three modules that hold keys and `TimelockedP256RecoveryValidator` on
2026-12-24 from that commit, `PolicyInstall` and `PolicyViews` on 2026-12-22
from `fd7833891db5a21163feeb7060dca434ccfb4d82`, `SafeShapes` on 2026-11-28
from `0359e51a09c18f1e93902587fc8373c4350668da`, the decoder for USYC's
Teller on 2026-12-19 from `8a55776138ee75169d5d2335f7ec1dec4dac60da`,
`GatewayIntentDecoder` on 2026-12-19 from
`3630cd648b3997e4dd52773f757c4cb44c30619f` (with `Deploy.s.sol`, which
found every other contract recorded and deployed nothing else), the
others on 2026-11-27 from `b11adb7cf2dcb2660b4c93c81c62f8945e246706`.
`CallRulesDecoder.sol` is the same source at the three commits.

| Contract | Transaction |
|---|---|
| `PolicyInstall` | [`0xc263f5cd0efc81d4547e22893172f256eb4cce634755e5e043c3a7849176b3ad`](https://explorer.testnet.arc.io/tx/0xc263f5cd0efc81d4547e22893172f256eb4cce634755e5e043c3a7849176b3ad) |
| `PolicyViews` | [`0x25349dd875620da29476a6d4bbdff9c46d0d8f4165e0f33de1cdadee114be27a`](https://explorer.testnet.arc.io/tx/0x25349dd875620da29476a6d4bbdff9c46d0d8f4165e0f33de1cdadee114be27a) |
| `PolicyRecords` | [`0xbef576d9cc9f8ec5c383dee34b6289d1c3ca29e74f29bef0e8efde164151ab3f`](https://explorer.testnet.arc.io/tx/0xbef576d9cc9f8ec5c383dee34b6289d1c3ca29e74f29bef0e8efde164151ab3f) |
| `AgentPolicy` | [`0x1052105c8a36075f6092c7c2ed090edb666413e903ac6482234bc5d289d14c4c`](https://explorer.testnet.arc.io/tx/0x1052105c8a36075f6092c7c2ed090edb666413e903ac6482234bc5d289d14c4c) |
| `SafeShapes` | [`0xe61823281fe35b346cc4415c5ac99c846fb5ffe564d9b8d1550899fee4f6516a`](https://explorer.testnet.arc.io/tx/0xe61823281fe35b346cc4415c5ac99c846fb5ffe564d9b8d1550899fee4f6516a) |
| `P256Validator` | [`0xa85eab3ca426e71dc9b468a65623933a3eeabf1f09d046cf08330597b21f6f99`](https://explorer.testnet.arc.io/tx/0xa85eab3ca426e71dc9b468a65623933a3eeabf1f09d046cf08330597b21f6f99) |
| `P256RecoveryValidator` | [`0xfc04862454afc7e08c911737fc489832b68fd43342644722b9a4ec9c2b65c0c2`](https://explorer.testnet.arc.io/tx/0xfc04862454afc7e08c911737fc489832b68fd43342644722b9a4ec9c2b65c0c2) |
| `TimelockedP256RecoveryValidator` | [`0xdd8e7d5c0bc86ce657df16b56adfcfabef31e223a90dd8e7306b55efbc09a6a1`](https://explorer.testnet.arc.io/tx/0xdd8e7d5c0bc86ce657df16b56adfcfabef31e223a90dd8e7306b55efbc09a6a1) |
| `P256Signer` | [`0xe86fe498928244c0fe56fea82ce68fd3036b1f988186dcb83959bb56ccf8df83`](https://explorer.testnet.arc.io/tx/0xe86fe498928244c0fe56fea82ce68fd3036b1f988186dcb83959bb56ccf8df83) |
| `GatewayIntentDecoder` | [`0xccfdf6813da72c5ccbe6d97e3b3703671720d75735186afe1fc3db8211b8f396`](https://explorer.testnet.arc.io/tx/0xccfdf6813da72c5ccbe6d97e3b3703671720d75735186afe1fc3db8211b8f396) |
| `SafeNonceAssert` | [`0xec36e3e72fca5defac613370ed621c26a8f5bf21965917d6adce746e033c436a`](https://explorer.testnet.arc.io/tx/0xec36e3e72fca5defac613370ed621c26a8f5bf21965917d6adce746e033c436a) |
| `WhitelistPaymaster` | [`0x9c6f164af34b4b04eea3ed7b7ddf8297abda12b6e948d642a5df10f637faefcc`](https://explorer.testnet.arc.io/tx/0x9c6f164af34b4b04eea3ed7b7ddf8297abda12b6e948d642a5df10f637faefcc) |
| `DemoCounter` | [`0xa680890f1d76a45303e96a390c6c59ec88ca934348f09fc8e7aaff53e512d6bd`](https://explorer.testnet.arc.io/tx/0xa680890f1d76a45303e96a390c6c59ec88ca934348f09fc8e7aaff53e512d6bd) |

[V] **The code is the code on Sepolia.** Read on 2026-11-27: the runtime
code of each of the eight of that day has the same hash on this chain and
on Sepolia, and the decoder answers CCTP's messenger for `venue()` and
`spender()`. Three of the eight have been replaced since, on 2026-12-24.
`AgentPolicy`, its three parts and the four modules that hold keys, read on
2026-12-24, and `SafeShapes`, read on 2026-11-28: the code and hashes given
for Base Sepolia, and so for the policy of 2026-12-22 and its records code,
read that day, and for the policies of 2026-12-18, of 2026-12-17 and of
2026-12-04 and their install code, read on 2026-12-18.

[V] **The Gateway intent decoder.** Read from the chain on 2026-12-19:
its transaction is in block 78139490, of 2026-12-19 10:54:28 UTC, sent by
the gas wallet to the CREATE2 deployer, and used 1,257,806 gas of a limit
of 1,664,139 (the chain's estimate, as the script took it); the receipt is
successful. The address is the one on Base Sepolia, since the creation code
and its argument, Circle's Gateway wallet, are the same. The code is 5,463
bytes with the keccak hash
`0x448d9a0e21013426322fbc6f370705c15c9174e2950b92a767f32e9b45d5f457`, the
hash a rehearsal on a fork of this chain had that day and the one the
phone's build names from core 0.3.18 on; it differs from Base Sepolia's
code in two bytes, the wallet's Circle domain (26 here, 6 there) in its two
places. `venue()` and `spender()` answer the wallet
`0x0077777d7EBA4688BDeF3E311b846F25870A19B9`, `domain()` 26, `VERSION()`
0.1.0, `MAX_LIFE()` 3600, `DOMAIN_SEPARATOR()`
`0x23a37920eca61226c76d13c4462857a362147e4b18da665dba894fa297ae4f34`, and
`checkConfig` takes the probe's route the other way (USDC into Base
Sepolia, Circle's domain 6, at Gateway's minter, to the account itself, at
most 2.01 USDC of fee; an hour; deposits), whose hash is
`0x72b8ece56898136475b29bb759311aab8299cdd33aba526d75fccb1dbe6c4fa5`. No
source was submitted to the explorer with it.

[V] **Sources on the explorer.** Since 2026-11-27 the explorer shows verified
source for each of the eight of that day (its `smart-contracts` answer for
each address, compiler 0.8.38), from `b11adb7cf2dcb2660b4c93c81c62f8945e246706`,
and since 2026-11-28 for the three of that day, from
`0359e51a09c18f1e93902587fc8373c4350668da` (its `smart-contracts` answer
read that day: verified, with each contract's name). For the policy of
2026-12-04 and its install code no source was submitted from here, and for
those of 2026-12-17, of 2026-12-18, of 2026-12-22 and of 2026-12-24 none was
submitted with the broadcast [V each script's log]; whether the explorer
shows one was not checked for any of them.

### Contracts of others that the account uses

| Contract | Address |
|---|---|
| EntryPoint v0.7 | [`0x0000000071727De22E5E9d8BAf0edAc6f37da032`](https://explorer.testnet.arc.io/address/0x0000000071727De22E5E9d8BAf0edAc6f37da032) |
| Kernel v3.3 | [`0xd6CEDDe84be40893d153Be9d467CD6aD37875b28`](https://explorer.testnet.arc.io/address/0xd6CEDDe84be40893d153Be9d467CD6aD37875b28) |
| Kernel's factory | [`0x2577507b78c2008Ff367261CB6285d44ba5eF2E9`](https://explorer.testnet.arc.io/address/0x2577507b78c2008Ff367261CB6285d44ba5eF2E9) |
| The factory ZeroDev put in front of it, not staked here; the file keeps it as `kernelFactoryStakerV1` and names [this project's](#a-staker-of-this-projects-own-staked) as `kernelFactoryStaker` | [`0xd703aaE79538628d27099B8c4f621bE4CCd142d5`](https://explorer.testnet.arc.io/address/0xd703aaE79538628d27099B8c4f621bE4CCd142d5) |
| CCTP's `TokenMessengerV2`: the venue and the spender of its decoder of rules | [`0x8FE6B999Dc680CcFDD5Bf7EB0974218be2542DAA`](https://explorer.testnet.arc.io/address/0x8FE6B999Dc680CcFDD5Bf7EB0974218be2542DAA) |
| USYC's Teller: the venue and the spender of its decoder of rules | [`0x9fdF14c5B14173D74C08Af27AebFf39240dC105A`](https://explorer.testnet.arc.io/address/0x9fdF14c5B14173D74C08Af27AebFf39240dC105A) |
| USYC, the share the Teller mints and burns | [`0xe9185F0c5F296Ed1797AaE4238D26CCaBEadb86C`](https://explorer.testnet.arc.io/address/0xe9185F0c5F296Ed1797AaE4238D26CCaBEadb86C) |
| Circle's Gateway wallet: the venue and the spender of its decoder | [`0x0077777d7EBA4688BDeF3E311b846F25870A19B9`](https://explorer.testnet.arc.io/address/0x0077777d7EBA4688BDeF3E311b846F25870A19B9) |
| Circle's Gateway minter: where the agent mints what Circle attested (`gatewayMint`) | [`0x0022222ABE238Cc2C7Bb1f21003F0a260052475B`](https://explorer.testnet.arc.io/address/0x0022222ABE238Cc2C7Bb1f21003F0a260052475B) |
| The escrow of x402's payment channels (`batch-settlement`): the venue of their decoder | [`0x4020074e9dF2ce1deE5A9C1b5c3f541D02a10003`](https://explorer.testnet.arc.io/address/0x4020074e9dF2ce1deE5A9C1b5c3f541D02a10003) |
| Its collector, which brings a deposit in: that decoder's spender | [`0x4020806089470a89826cB9fB1f4059150b550004`](https://explorer.testnet.arc.io/address/0x4020806089470a89826cB9fB1f4059150b550004) |
| The ERC-8183 job escrow: the venue and the spender of its decoder | [`0x0747EEf0706327138c69792bF28Cd525089e4583`](https://explorer.testnet.arc.io/address/0x0747EEf0706327138c69792bF28Cd525089e4583) |

[V, read on 2026-11-27, 2026-12-17 and 2026-12-18] The factory ZeroDev put in
front of Kernel's is **not staked**
at this chain's EntryPoint (`getDepositInfo` answers no stake), unlike on
the other two chains, and only its owner,
`0x9775137314fE595c943712B0b336327dfa80aE8A` (`owner()`), can stake it
[V `contracts/lib/kernel/src/factory/FactoryStaker.sol`, `onlyOwner`]. A
public bundler created the first account here all the same, so it does not enforce that rule [V the account's creation,
[`0x9bf9be3f5d81203d1cf2310f40518cd55c0d649d995911a7e3851cf6574684fc`](https://explorer.testnet.arc.io/tx/0x9bf9be3f5d81203d1cf2310f40518cd55c0d649d995911a7e3851cf6574684fc),
sent by `0x4337cf285a40Cb767FDC6266B3caF8578f466E38`, not a gas wallet of
ours, read from the explorer on 2026-12-01]. A bundler that enforces the
validation rules would refuse an account's first operation that names it.
The deployments file names a second one, staked,
[below](#a-staker-of-this-projects-own-staked), and an account's first
operation names that one; the CLI's own
`handleOps` from a gas wallet does not ask for a stake. CCTP names this chain domain 26. The P-256
precompile answers a valid signature at
`0x0000000000000000000000000000000000000100`.

### A staker of this project's own, staked

Since 2026-12-17 a second instance of Kernel's `FactoryStaker` stands in
front of Kernel's factory on this chain, and this one holds a stake:
[`0x59BFDaFF5Ee421a89a03fc2Ffa8A227c47f54710`](https://explorer.testnet.arc.io/address/0x59BFDaFF5Ee421a89a03fc2Ffa8A227c47f54710).
It is the source in `contracts/lib/kernel` (tag v3.3, commit
`cd697c7e21715d015e0643af22310a99aa17433b`), built with this repository's
compiler settings and deployed with
`contracts/script/DeployFactoryStaker.s.sol` through the CREATE2 deployer
with salt 0. Its creation code ends with its owner, the gas wallet
`0x52370eE170c0E2767B32687166791973a0dE7966` that sent it, so the address is
that owner's, as a paymaster's is its sponsor's. It approves Kernel's
factory and holds 1 USDC (1000000000000000000 wei of the gas token) of
stake at the EntryPoint, with an unstake delay of 86400 s.

| Step | Transaction | Block | Time (UTC) | Gas used |
|---|---|---|---|---|
| The deployment | [`0x02a14fa5e94071af76c9344668d0fe4825b3b790e118377a9e5d46ba3b36baa5`](https://explorer.testnet.arc.io/tx/0x02a14fa5e94071af76c9344668d0fe4825b3b790e118377a9e5d46ba3b36baa5) | 77873814 | 2026-12-17 21:59:39 | 472,337 |
| `approveFactory` for Kernel's factory | [`0x0d2cb9c23b85333c63e74584cecb1d52342af8e98ba7be9e649501c19202a078`](https://explorer.testnet.arc.io/tx/0x0d2cb9c23b85333c63e74584cecb1d52342af8e98ba7be9e649501c19202a078) | 77873816 | 2026-12-17 21:59:40 | 46,339 |
| `stake` with 1 USDC and the delay | [`0xf9b5df30001040433a3c8a47c155f5aed3eae433a3b7a1378d5a0f3a4b378e66`](https://explorer.testnet.arc.io/tx/0xf9b5df30001040433a3c8a47c155f5aed3eae433a3b7a1378d5a0f3a4b378e66) | 77873819 | 2026-12-17 21:59:41 | 60,823 |

[V read from the chain on 2026-12-17: each receipt is successful and from
the gas wallet; the code at the address is 1,811 bytes with the keccak hash
`0x0e5c954ec62f0109b0c4500c890b8c9fa3756f0d9fe0a17c8f78001dd9c583c7`, which
is that of the build's (`forge inspect FactoryStaker deployedBytecode`);
`owner()` answers the gas wallet; `approved` answers true for Kernel's
factory `0x2577507b78c2008Ff367261CB6285d44ba5eF2E9`; and the EntryPoint's
`getDepositInfo` answers no deposit, staked, 1000000000000000000 wei,
86400 s and no withdrawal pending.]

**The deployments file names it.**
`contracts/deployments/5042002.json` names this staker as
`kernelFactoryStaker` and keeps ZeroDev's as `kernelFactoryStakerV1`, as
the file keeps a replaced entry (`<name>V<n>`).
`contracts/script/Deploy.s.sol` writes this staker for this chain, so a run
of the script leaves it there [V a run of the script against this chain on
2026-12-18, without broadcast: from the file before the change it wrote
this change and nothing else, and a second run changed nothing;
`contracts/test/DeploymentsRecord.t.sol`,
`test_eachFileNamesTheStakerTheScriptWrites`].

What changes for a user: the CLI creates a new account on this chain
through this staker, so its first operation names a staked factory, and a
bundler that enforces ERC-7562 accepts it, with the P-256 precompile
allowed, as on the other two chains [I from the checker's verdict on
trace 15 below; no bundler was asked, and one that asks the stake ERC-7562
recommends would refuse it, both under "What this does not show"]. The
phone's build embeds the file and reads no staker from it: it signs for
existing accounts only. The tagged releases up to `v0.1.0-pre.4` carry the
file that names ZeroDev's; a config of theirs reaches this staker through
this repository's file or a copy of it (the `deployments` field,
[`AGENT_CONFIG.md`](AGENT_CONFIG.md)).

An account's address is the same through either staker and through
Kernel's factory itself, which creates the account by CREATE2 from its own
address with a salt made of the init data [V
`contracts/lib/kernel/src/factory/KernelFactory.sol`;
`contracts/test/DeployFactoryStaker.t.sol`; read from the chain on
2026-12-18 with the init data and salt of the account below: Kernel's
factory's `getAddress`, and `deployWithFactory` called on each staker,
answer `0x51BBfc4414ce38e41193362aC4eda37CD3FD6Aed`].

**What its owner can do.** Approve another factory in it or withdraw an
approval, add to the stake, and take the stake back: `unlockStake`, from
which moment the staker counts as unstaked, and after the delay
`withdrawStake`. Nobody else can do any of these, and none of them reaches
an account [V `contracts/lib/kernel/src/factory/FactoryStaker.sol`;
`contracts/test/DeployFactoryStaker.t.sol`].

**A new account's first operation through it, and the verdict of a
bundler's rule checker.** On 2026-12-17 an account was created at
[`0x51BBfc4414ce38e41193362aC4eda37CD3FD6Aed`](https://explorer.testnet.arc.io/address/0x51BBfc4414ce38e41193362aC4eda37CD3FD6Aed)
by its first operation, an increment of the demo counter whose `initCode`
names this staker:

| Step | Transaction | Block | Time (UTC) | Gas used |
|---|---|---|---|---|
| The account's funding, 1 USDC from the gas wallet | [`0xee486f7db92a58f886434cb690431d582040a3d09273fb0986cb63c894fdc9fa`](https://explorer.testnet.arc.io/tx/0xee486f7db92a58f886434cb690431d582040a3d09273fb0986cb63c894fdc9fa) | 77874130 | 2026-12-17 22:02:17 | 21,000 |
| Its first operation (userOpHash `0x4d43d6eb817529169c094de01ec86f8c7acae6ab8635bab1815b9f15a0aa5808`) | [`0xc587da96f40c49246a42b40e42e60c1cd4426ea4d5244fc21a4711fa04e21ecc`](https://explorer.testnet.arc.io/tx/0xc587da96f40c49246a42b40e42e60c1cd4426ea4d5244fc21a4711fa04e21ecc) | 77874141 | 2026-12-17 22:02:22 | 700,600 |

The operation was delivered by the CLI's own `handleOps` from the gas
wallet, not by a bundler, and the account paid for it [V both receipts, the
transaction's sender, the EntryPoint's `UserOperationEvent` and the
account's code, read from the chain on 2026-12-17]. That `handleOps` call
was then run again on a local fork of the state before its block, first
plainly, which succeeded, then under the validation tracer of a bundler
that enforces ERC-7562 (Pimlico's Alto 0.0.21), and the trace was given to
that bundler's rule checker, as `scripts/erc7562` pins it:

| The checker is told | Its verdict |
|---|---|
| nothing: the P-256 precompile taken for an undeployed contract, the factory unstaked | refused: "unstaked factory accessed factory slot 0xc971c53e8faacbe9398308973b81e1992106aec7dde936e40d53f88839fe60a4" |
| the P-256 precompile allowed, the factory unstaked | refused, with the same words: the one known reason (#102) |
| the P-256 precompile allowed, the factory staked | **passes** |

The checker takes a factory's stake as it is told. In the forked state,
that of block 77874140, the EntryPoint's `getDepositInfo` answered for this
staker: staked, 1000000000000000000 wei, 86400 s. So the verdict that
counts is the third [V the replay of 2026-12-17; the trace is
`scripts/erc7562/traces/15-arc-first-operation-factory-staked.json`, and
`npm run check` there gives the three verdicts again
([`scripts/erc7562/README.md`](../scripts/erc7562/README.md))].

The same replay of the first account's creation of 2026-11-27, whose
`initCode` names ZeroDev's staker
([`0x9bf9be3f5d81203d1cf2310f40518cd55c0d649d995911a7e3851cf6574684fc`](https://explorer.testnet.arc.io/tx/0x9bf9be3f5d81203d1cf2310f40518cd55c0d649d995911a7e3851cf6574684fc),
block 74409054), gets the same three verdicts. In its forked state, that of
block 74409053, `getDepositInfo` answered no stake for that staker, so
there the verdict that counts is the refusal [V the replay of 2026-12-17;
the trace is
`scripts/erc7562/traces/14-arc-first-account-factory-unstaked.json`]. A
public bundler included that operation, as said above; the checker would
not have.

**What this does not show.**

- **No bundler accepted the operation over `eth_sendUserOperation`.** A
  bundler in its strict mode traces an operation's validation with
  `debug_traceCall` and a JavaScript tracer, and neither RPC of this chain
  that was tried serves that [V on 2026-12-17: `https://rpc.testnet.arc.io`
  answers "method not supported: debug_traceCall", and
  `https://arc-testnet.drpc.org` "custom js tracers are not allowed on this
  network"]. And Alto 0.0.21, the latest release on that day, has accepted
  no EntryPoint v0.7 operation in safe mode in this project's runs: after
  tracing one it fails on decoding the trace's last call
  ([`scripts/erc7562/README.md`](../scripts/erc7562/README.md#asking-again),
  "A trace of your own") [V the run of 2026-11-20 on a fork of Base
  Sepolia]. It would do so on any node [I the decoding is the bundler's
  own, of a call the EntryPoint makes on every chain].
- **The replay is not this chain's node.** The fork is the standard
  anvil's: the standard EVM with the Osaka rules, on this chain's state at
  the end of the block before the operation's, not at the moment inside its
  block.
- **The stake is 1 USDC, and ERC-7562 recommends more.** It sets the least
  unstake delay at 86400 s, which this stake has, and leaves the least
  stake to each chain, recommending "roughly $1000 equivalent in native
  tokens" [V the constants `MIN_UNSTAKE_DELAY` and `MIN_STAKE_VALUE` of
  `https://eips.ethereum.org/EIPS/eip-7562`, read on 2026-12-17]. The
  checker counts a factory as staked from 1 wei and 1 s [V
  `TracerResultParserV07.js` of Alto 0.0.21, `isStaked`]. A bundler that
  asks the recommended figure would count this staker as unstaked and
  refuse a first operation that names it.
- **The account is a demonstration account.** Its keys are software keys,
  which only a test build of the CLI takes (`insecure-software-keys`); no
  hardware key signed for it.

## BNB Smart Chain testnet (chain 97)

A chain whose gas token is tBNB, the test network's BNB: value sent and gas
are counted in it as they are in ether elsewhere, and it has no ERC-20
face. The phone names native amounts in tBNB on this chain (core 0.3.20 and
later), and amounts of WBNB `0xae13d989daC2f0dEbFf460aC112a837C89BAa7cd`
and BUSD `0xeD24FC36d5Ee211Ea25A80239Fb8C4Cfd80f12Ee` in those tokens, with
the 18 decimals each answered on 2026-12-20 (core 0.3.21 and later; before,
their addresses and raw units). The tables are written from
`contracts/deployments/97.json`.

**First run.** On 2026-12-20 the first account here,
[`0xB6fB5D2C5645b01192C6B4FF9b7c9173c5D581AE`](https://testnet.bscscan.com/address/0xB6fB5D2C5645b01192C6B4FF9b7c9173c5D581AE),
was created by its agent's first operation through
[this project's staker](#this-projects-staker-on-bnb-smart-chain-testnet-staked),
its root went to a phone's owner key (the Android owner app 0.4.18, core
0.3.20), and its agent sold 0.001 WBNB for 10.345685218800598081 BUSD at
PancakeSwap's SmartRouter through the swap decoder below, under a mandate
the owner approved on the phone:
[`0xcbca26e0e2e2404b02d7c3128559972bdd7ec924e9caf8d6c45dd81cc701faf2`](https://testnet.bscscan.com/tx/0xcbca26e0e2e2404b02d7c3128559972bdd7ec924e9caf8d6c45dd81cc701faf2).
Every step, what each of its two mandates allows, and what the run found
are in
[`DAPPS.md`](DAPPS.md#on-a-chain-the-first-run-on-bnb-smart-chain-testnet-2026-12-20).

### This project's contracts

| Contract | Address | What it is |
|---|---|---|
| `P256Validator` | [`0xb273D9a23DaAa333E64db1ab19777E10bAC621D1`](https://testnet.bscscan.com/address/0xb273D9a23DaAa333E64db1ab19777E10bAC621D1) | the owner key: the account's root validator |
| `P256RecoveryValidator` | [`0xDfAc574bC734652BBbaf830A539f597BeD47Cbd0`](https://testnet.bscscan.com/address/0xDfAc574bC734652BBbaf830A539f597BeD47Cbd0) | the cold recovery key, granted only `changeRootValidator` |
| `TimelockedP256RecoveryValidator` | [`0x197D696d5f8001ECFFA033B6c90f5Df5398290Be`](https://testnet.bscscan.com/address/0x197D696d5f8001ECFFA033B6c90f5Df5398290Be) | the recovery key behind a delay the owner chose, between 10 minutes and 30 days: a takeover is started on chain and can be made only once the delay has passed; granted only `changeRootValidator` |
| `P256Signer` | [`0xDe183670683619450b54123e5E922a8A59750493`](https://testnet.bscscan.com/address/0xDe183670683619450b54123e5E922a8A59750493) | the agent key, as one Kernel permission |
| `AgentPolicy` | [`0xa644A43C5D1AdF2fa719A3eF4892751fFA8918f8`](https://testnet.bscscan.com/address/0xa644A43C5D1AdF2fa719A3eF4892751fFA8918f8) | the agent's mandate, the instance current on the other four chains, with every feature it has there |
| `PolicyInstall` | [`0xF85106135c2becaE384C19677927099beC784B7b`](https://testnet.bscscan.com/address/0xF85106135c2becaE384C19677927099beC784B7b) | the policy's install code, with `setGuardian` and `pause`: the policy runs it by DELEGATECALL; nobody calls it (`INSTALL()` on the policy answers it) |
| `PolicyViews` | [`0xc68dDe069E874E59d4d05a3FB107F1e593d67c7b`](https://testnet.bscscan.com/address/0xc68dDe069E874E59d4d05a3FB107F1e593d67c7b) | the policy's views: the policy's fallback runs it by DELEGATECALL; nobody calls it (`VIEWS()` on the policy answers it) |
| `PolicyRecords` | [`0xB057b23cd583D79B44205454533c847FaF17fbD3`](https://testnet.bscscan.com/address/0xB057b23cd583D79B44205454533c847FaF17fbD3) | the registration of x402 authorizations and of a venue's orders, and the reclaim of an authorization: the policy runs it by DELEGATECALL; nobody calls it (`RECORDS()` on the policy answers it) |
| `SafeShapes` | [`0xCAa4Cfcf96fF2069d4A158C5df625963854dBD14`](https://testnet.bscscan.com/address/0xCAa4Cfcf96fF2069d4A158C5df625963854dBD14) | the shape judge for Safes; a mandate pins it by address and code hash |
| `SwapRouter02Decoder` | [`0xA9325C70934886AE64dFc564F71B83B590d005b9`](https://testnet.bscscan.com/address/0xA9325C70934886AE64dFc564F71B83B590d005b9) | judges a swap at PancakeSwap's SmartRouter, which takes SwapRouter02's `exactInputSingle` and which the account calls itself |
| `SeaportBidDecoder` | [`0xD15ebf123367FCa1fdb97034d2f18E3DA5108DD7`](https://testnet.bscscan.com/address/0xD15ebf123367FCa1fdb97034d2f18E3DA5108DD7) | reads a bid for an NFT at Seaport for the policy; no tool of ours builds a bid ([#322](https://github.com/postcryptum-research/agent-keys/issues/322)) |
| `SafeNonceAssert` | [`0x1Ae2E92D00Ec0520dBbF9f6e20bc18C9B9CefCD0`](https://testnet.bscscan.com/address/0x1Ae2E92D00Ec0520dBbF9f6e20bc18C9B9CefCD0) | the replay guard of an agent's Safe transaction |
| `WhitelistPaymaster` | [`0x38Ee9954eF664b6B5CEA0106bba6392E0551410a`](https://testnet.bscscan.com/address/0x38Ee9954eF664b6B5CEA0106bba6392E0551410a) | a gas sponsor with a budget per account; owner [`0x52370eE170c0E2767B32687166791973a0dE7966`](https://testnet.bscscan.com/address/0x52370eE170c0E2767B32687166791973a0dE7966) |
| `DemoCounter` | [`0x8BD66c1d311Dd290565D20f4e99d7CFD6B7E70F3`](https://testnet.bscscan.com/address/0x8BD66c1d311Dd290565D20f4e99d7CFD6B7E70F3) | a demo target, with no rights over anything |

As commit `3b9ce1a843149b4bc276110018a649c45d702728` builds them, every contract
at `VERSION` 0.1.0, deployed with `contracts/script/Deploy.s.sol` and
`REDEPLOY=true` by `0x52370eE170c0E2767B32687166791973a0dE7966`,
each through the CREATE2 deployer, every transaction successful. Every contract is at the address it
has on Base Sepolia but the swap decoder, created with this chain's router.
`X402ChannelDecoder` and `VoucherValidator` are not here: the chain has no USDC of
Circle's for a channel.

On 2027-01-01, the six whose code that commit builds anew since the redeploy of
2026-12-31:

| Contract | Transaction | Block | Time (UTC) | Gas used (limit) |
|---|---|---|---|---|
| `P256RecoveryValidator` | [`0x071d72e0199fadf14dc8e04a5b6980ab6ded586bbeec2425c5cef5b0bbd3c96e`](https://testnet.bscscan.com/tx/0x071d72e0199fadf14dc8e04a5b6980ab6ded586bbeec2425c5cef5b0bbd3c96e) | 151912361 | 2027-01-01 16:57:49 | 471,535 (625,762) |
| `PolicyInstall` | [`0x3065420d4667bef067494ed96034c9a8dd6719d3ed4479e3e21a39cb0fe1b1c8`](https://testnet.bscscan.com/tx/0x3065420d4667bef067494ed96034c9a8dd6719d3ed4479e3e21a39cb0fe1b1c8) | 151912368 | 2027-01-01 16:57:52 | 3,227,743 (4,265,706) |
| `PolicyRecords` | [`0x86dcc95bf98fa6470eca7aac6bbabfc7836b1a4d65ab7c02585fd0fefd7339e2`](https://testnet.bscscan.com/tx/0x86dcc95bf98fa6470eca7aac6bbabfc7836b1a4d65ab7c02585fd0fefd7339e2) | 151912373 | 2027-01-01 16:57:54 | 1,828,796 (2,418,209) |
| `AgentPolicy` | [`0xbbc9a17168ea5e7b4125ce4f925113956522ea0f4d9e444972c390ec9383ec08`](https://testnet.bscscan.com/tx/0xbbc9a17168ea5e7b4125ce4f925113956522ea0f4d9e444972c390ec9383ec08) | 151912377 | 2027-01-01 16:57:56 | 2,929,978 (3,872,468) |
| `SwapRouter02Decoder` | [`0x6f89f348c8713654849d4b74fffdf1cac4e5e2652ef88dfa355392369f7004ab`](https://testnet.bscscan.com/tx/0x6f89f348c8713654849d4b74fffdf1cac4e5e2652ef88dfa355392369f7004ab) | 151912381 | 2027-01-01 16:57:58 | 611,306 (810,348) |
| `SeaportBidDecoder` | [`0x1d8f9713cc61ce27c1132be7b20a49dcfbbc33bb48b4d7ea5ea28f31579f9f1d`](https://testnet.bscscan.com/tx/0x1d8f9713cc61ce27c1132be7b20a49dcfbbc33bb48b4d7ea5ea28f31579f9f1d) | 151912386 | 2027-01-01 16:58:00 | 1,198,360 (1,585,633) |

On 2026-12-31, from commit `4f608cd8eeb52f84671d4c1648e93f3a981e44a5`, the
others: that commit builds them as this one does, so the redeploy of 2027-01-01
found each at its address and left it.

| Contract | Transaction | Block | Time (UTC) | Gas used (limit) |
|---|---|---|---|---|
| `P256Validator` | [`0xeadb5a89ebc7f8954fcd937dafefffb7fd70582d26493872acbedc868bc991af`](https://testnet.bscscan.com/tx/0xeadb5a89ebc7f8954fcd937dafefffb7fd70582d26493872acbedc868bc991af) | 151674089 | 2026-12-31 11:07:13 | 396,622 (526,830) |
| `TimelockedP256RecoveryValidator` | [`0xcbb9912f75993d0ae83deb0db1a7a1f6c94c326382a0ea2a1d4586c140980d0e`](https://testnet.bscscan.com/tx/0xcbb9912f75993d0ae83deb0db1a7a1f6c94c326382a0ea2a1d4586c140980d0e) | 151674100 | 2026-12-31 11:07:18 | 755,724 (1,001,072) |
| `P256Signer` | [`0x73829df48c1fb8d6f9c41565594b3c71a252ccc3d7207c1a7a11f325de9f05dd`](https://testnet.bscscan.com/tx/0x73829df48c1fb8d6f9c41565594b3c71a252ccc3d7207c1a7a11f325de9f05dd) | 151674105 | 2026-12-31 11:07:20 | 445,089 (590,837) |
| `SafeNonceAssert` | [`0x77731d411068fb9baa12d9f0d80b7db2e66d557e5fd6af75e649bb85fbd1c61b`](https://testnet.bscscan.com/tx/0x77731d411068fb9baa12d9f0d80b7db2e66d557e5fd6af75e649bb85fbd1c61b) | 151674108 | 2026-12-31 11:07:22 | 135,212 (178,687) |
| `SafeShapes` | [`0x7669b1374ed0955ada595795f97196c53b112fb4fcd801d4f9628a4d94b7f738`](https://testnet.bscscan.com/tx/0x7669b1374ed0955ada595795f97196c53b112fb4fcd801d4f9628a4d94b7f738) | 151674113 | 2026-12-31 11:07:24 | 570,463 (756,410) |
| `PolicyViews` | [`0x0257baec20e2ed32f2b234951f7ba757ad4811fc8bc41043af0cb40a9777d672`](https://testnet.bscscan.com/tx/0x0257baec20e2ed32f2b234951f7ba757ad4811fc8bc41043af0cb40a9777d672) | 151674123 | 2026-12-31 11:07:28 | 1,119,782 (1,481,859) |
| `DemoCounter` | [`0xaec9c1d79f1a90ae291bd247f3aa0fbe1121c7ca67523ca4d839bbae9e09d0ec`](https://testnet.bscscan.com/tx/0xaec9c1d79f1a90ae291bd247f3aa0fbe1121c7ca67523ca4d839bbae9e09d0ec) | 151674138 | 2026-12-31 11:07:35 | 124,800 (163,641) |
| `WhitelistPaymaster` | [`0x53ef975a1623f69424977b7787bdd5e902f62b42f9eb50b2ffa0a545686ba3b3`](https://testnet.bscscan.com/tx/0x53ef975a1623f69424977b7787bdd5e902f62b42f9eb50b2ffa0a545686ba3b3) | 151674142 | 2026-12-31 11:07:37 | 660,989 (875,962) |

[V] The policy, its parts and the other modules, read on 2027-01-01: the code and
hashes given for [Base Sepolia](#base-sepolia-chain-84532).

[V] **The venue decoders' code,** read on 2027-01-01: the build's outside the
immutable slots, which hold this chain's venue, spender and signing domains, and
the hash the phone's build names from core 0.4.6 on. Each answers `venue()` and
`spender()` with the contracts of the last table of this chain.

| Contract | Runtime code | Its keccak hash |
|---|---|---|
| `SwapRouter02Decoder` | 2,555 bytes | `0x4e5ca3443675f9838204f3bddb7a8208dc97480c0fd42d8964d59820df6d5c0a` |
| `SeaportBidDecoder` | 4,985 bytes | `0x3bc092466c209ac31793104409f254cf8c39ca3db04d845df159ad42ddb81d08` |

No source was submitted to the explorer with the redeploy.

**PancakeSwap's router in place of Uniswap's.** Uniswap lists no router on
this chain, so the swap decoder is built for PancakeSwap's SmartRouter,
which takes SwapRouter02's `exactInputSingle`, with its struct and its
selector `0x04e45aaf`, pays the pool from its caller, reads the recipients
1 and 2 as the caller and the router and 0 as its own balance, and requires
the least bought; its other functions take tokens from the caller or the
router only [V the router's verified source on the explorer, read for
#530 on 2026-12-19]. On a fork of this chain the decoder's own call sold
exactly the amount, paid the quote to the account and left no allowance,
and a least bought above the quote reverted [V the same, a run of
2026-12-19]. The router answers `WETH9()` with WBNB
`0xae13d989daC2f0dEbFf460aC112a837C89BAa7cd` and `factory()` with
`0x0BFbCF9fa4f9C56B0F40a671Ad40E0805A091865` [V read 2026-12-19]. Its other
functions, multi-hop paths among them, were not run.

**What this chain lacks.** [V code read through both nodes on 2026-12-19]
CoW's settlement `0x9008D19f58AAbD9eD0D60971565AA8510560ab41` and 1inch's
router `0x111111125421cA6dc452d289314280a0f8842A65` have no code here, so
the deploy script deployed no decoder for them. Circle's Gateway wallet
`0x0077777d7EBA4688BDeF3E311b846F25870A19B9`, Gateway's minter
`0x0022222ABE238Cc2C7Bb1f21003F0a260052475B` and Circle's paymaster
`0x31BE08D380A21fc740883c0BC434FcFc88740b58` have no code here either, and
the phone's build knows no USDC of Circle's on this chain. CCTP's
`TokenMessengerV2` `0x8FE6B999Dc680CcFDD5Bf7EB0974218be2542DAA` is here,
its transmitter's `localDomain()` 17, and no decoder of ours speaks for it.
No decoder is deployed here for Uniswap's router (above) or for an Aave V3
pool [I: Aave lists no V3 market on this chain; not read here].

### Earlier instances, still recorded

| Key | Address | Why it was replaced |
|---|---|---|
| `agentPolicyV4` | [`0x21DD7663E60edbf40d8EE6C7c0f77F821F8174f3`](https://testnet.bscscan.com/address/0x21DD7663E60edbf40d8EE6C7c0f77F821F8174f3) | it asks a venue's decoder for `venue()` and `spender()` again at each registration and each reclaim, where the current one judges by what install kept, and it does not refuse by a rule of its own a call a decoder judged at the account or at the policy (#817). It answers for an ended installation's counts and totals, so a rotation off it carries them |
| `policyInstallV3` | [`0x505E7d9Cd593995F97830be300E71F719d5397EB`](https://testnet.bscscan.com/address/0x505E7d9Cd593995F97830be300E71F719d5397EB) | the install code of `agentPolicyV4`, replaced with it: it takes a shape judge named twice in one mandate (#819) |
| `policyRecordsV3` | [`0xC9DBE8adb0B4b99Fe466e8cBeF34cAf31Ac1812F`](https://testnet.bscscan.com/address/0xC9DBE8adb0B4b99Fe466e8cBeF34cAf31Ac1812F) | the records code of `agentPolicyV4`, replaced with it (#817) |
| `p256RecoveryValidatorV3` | [`0x0fe27896f355Ff1116e0D4861C6fB94746AA14C4`](https://testnet.bscscan.com/address/0x0fe27896f355Ff1116e0D4861C6fB94746AA14C4) | before it is the account's root it accepts from the recovery key any call whose selector the owner granted to it, and so a takeover that names another validator of the account (#816); a key on it takes the account over as before |
| `swapRouter02DecoderV2` | [`0xF63f9A3E26227E1E5831E39E8fd035ab966bc99D`](https://testnet.bscscan.com/address/0xF63f9A3E26227E1E5831E39E8fd035ab966bc99D) | its `judge` accepts a pair with a token at the zero address, under a config that lists one (#820) |
| `seaportBidDecoderV2` | [`0x5E79B32F4173C3a6F933f7e0a0b79de4bc564194`](https://testnet.bscscan.com/address/0x5E79B32F4173C3a6F933f7e0a0b79de4bc564194) | its `judge` accepts a pair with a token at the zero address, under a config that lists one (#820) |
| `agentPolicyV3` | [`0x6C7D35414A2A3Fa1e7C3aa2AeB8f060bed52FF37`](https://testnet.bscscan.com/address/0x6C7D35414A2A3Fa1e7C3aa2AeB8f060bed52FF37) | it announces an x402 payment, an order or a judged call when the operation runs and not where validation books it (#702), and it has no refund from a venue and refuses a call that names no amount (#674). It answers for an ended installation's counts and totals, so a rotation off it carries them |
| `policyInstallV2` | [`0x33Ea6608713c08197CD604008eFBF11f6399253E`](https://testnet.bscscan.com/address/0x33Ea6608713c08197CD604008eFBF11f6399253E) | the install code of `agentPolicyV3`, replaced with it |
| `policyViewsV1` | [`0xE0A2D6Dc64b9DEE5C4FE23e45Ff51ABd56c8c660`](https://testnet.bscscan.com/address/0xE0A2D6Dc64b9DEE5C4FE23e45Ff51ABd56c8c660) | the views' code of `agentPolicyV3`, replaced with it |
| `policyRecordsV2` | [`0x931204F9968676DcBd6F458eBb31b24CCb4bE1F4`](https://testnet.bscscan.com/address/0x931204F9968676DcBd6F458eBb31b24CCb4bE1F4) | the records code of `agentPolicyV3`, replaced with it |
| `p256ValidatorV2` | [`0xcF7EC314c43E801c358e6e9F23Af183740aDF26e`](https://testnet.bscscan.com/address/0xcF7EC314c43E801c358e6e9F23Af183740aDF26e) | the redeploy: the same source, compiled through solc's IR since |
| `p256RecoveryValidatorV2` | [`0x44fA0e3F00Cca36cb81fB66bb5941528a44A49c4`](https://testnet.bscscan.com/address/0x44fA0e3F00Cca36cb81fB66bb5941528a44A49c4) | the redeploy: the same source, compiled through solc's IR since |
| `timelockedP256RecoveryValidatorV1` | [`0x3c7DcC103baEeaeBC43b648dB0484f0aC7D88860`](https://testnet.bscscan.com/address/0x3c7DcC103baEeaeBC43b648dB0484f0aC7D88860) | the redeploy: the same source, compiled through solc's IR since |
| `p256SignerV2` | [`0x45bEDc30Fa5096c71A989006aB96d3268974538F`](https://testnet.bscscan.com/address/0x45bEDc30Fa5096c71A989006aB96d3268974538F) | the redeploy: the same source, compiled through solc's IR since |
| `safeNonceAssertV1` | [`0x29f600cBcdC5221a63bD5c88F4a75E20c5CBe219`](https://testnet.bscscan.com/address/0x29f600cBcdC5221a63bD5c88F4a75E20c5CBe219) | the redeploy: the same source, compiled through solc's IR since |
| `safeShapesV1` | [`0xd1c99a6756b691F606a7B97AEF4f1cc8A4d700Ad`](https://testnet.bscscan.com/address/0xd1c99a6756b691F606a7B97AEF4f1cc8A4d700Ad) | the redeploy: the same source, compiled through solc's IR since |
| `demoCounterV1` | [`0x29da894F3E456CAC92b3EC76710524E74411E99f`](https://testnet.bscscan.com/address/0x29da894F3E456CAC92b3EC76710524E74411E99f) | the redeploy: the same source, compiled through solc's IR since |
| `whitelistPaymasterV1` | [`0x657792557C1D40f2Da031FD7aB277078D2c0a4cb`](https://testnet.bscscan.com/address/0x657792557C1D40f2Da031FD7aB277078D2c0a4cb) | the redeploy: the same source, compiled through solc's IR since; owner [`0x52370eE170c0E2767B32687166791973a0dE7966`](https://testnet.bscscan.com/address/0x52370eE170c0E2767B32687166791973a0dE7966) |
| `swapRouter02DecoderV1` | [`0x1aa0562c7552e3B8b944f52C7F7ECa902C31416F`](https://testnet.bscscan.com/address/0x1aa0562c7552e3B8b944f52C7F7ECa902C31416F) | the redeploy: the same source, compiled through solc's IR since |
| `seaportBidDecoderV1` | [`0x713165a6157a4B2952A775A9D1C9948D9a703128`](https://testnet.bscscan.com/address/0x713165a6157a4B2952A775A9D1C9948D9a703128) | the redeploy: the same source, compiled through solc's IR since |
| `agentPolicyV2` | [`0x7F6a41092352164d66F0be0D0a5Da7e8df56CD17`](https://testnet.bscscan.com/address/0x7F6a41092352164d66F0be0D0a5Da7e8df56CD17) | its records code returns the token's charge alone when an x402 payment is reclaimed, so where a mandate has a native face the native charge stays (AK8-11); this chain has no native face. It has every other rule of the current instance and answers for an ended installation's counts and totals, so a rotation off it carries them. Built from `fd7833891db5a21163feeb7060dca434ccfb4d82`, deployed on 2026-12-22 in transaction [`0x35a4d55ab35b93917652b705e857b6e0366dea87aa29593a5dbb2030d8a10786`](https://testnet.bscscan.com/tx/0x35a4d55ab35b93917652b705e857b6e0366dea87aa29593a5dbb2030d8a10786), replaced on 2026-12-24 |
| `policyRecordsV1` | [`0xBd9882aDC5dacF0c7B4B7aC1a19cE0fceD7dd008`](https://testnet.bscscan.com/address/0xBd9882aDC5dacF0c7B4B7aC1a19cE0fceD7dd008) | the records code of `agentPolicyV2`, deployed on 2026-12-22 in transaction [`0xf784c8e29550850f4b121c409d8ef88a62b676753f692e3dea06bf3364248ad3`](https://testnet.bscscan.com/tx/0xf784c8e29550850f4b121c409d8ef88a62b676753f692e3dea06bf3364248ad3) and replaced with it |
| `agentPolicyV1` | [`0x1fCc37F0227046d939cccb04D7Fb89C1774603B4`](https://testnet.bscscan.com/address/0x1fCc37F0227046d939cccb04D7Fb89C1774603B4) | it is from before the rules of #514: it installs a token or an id without a payee list, holds no ceiling on the price per gas and names no paymaster. It answers for an ended installation's counts and totals, so a rotation off it carries them. Built from `0a6ac8815240323b35ff1c6f38591715095eb7f0`, deployed on 2026-12-19 in transaction [`0x6b7cf9ad297ca7c4ef3234962c81a613bb41b66ee843bd3a9858930e32851cf7`](https://testnet.bscscan.com/tx/0x6b7cf9ad297ca7c4ef3234962c81a613bb41b66ee843bd3a9858930e32851cf7), replaced on 2026-12-22 |
| `policyInstallV1` | [`0xdaf2F1FE1793A7c551F09dCe6b9731A99c90913b`](https://testnet.bscscan.com/address/0xdaf2F1FE1793A7c551F09dCe6b9731A99c90913b) | the install code of `agentPolicyV1`, created in its transaction and replaced with it |
| `p256ValidatorV1` | [`0x9b6f7A83e10F3360af6B34F672c0AC5295f72d63`](https://testnet.bscscan.com/address/0x9b6f7A83e10F3360af6B34F672c0AC5295f72d63) | it is from before the rule of #577: it stores the curve's point with x = 0 at install and then reads it as no key. Built from `0a6ac8815240323b35ff1c6f38591715095eb7f0`, deployed on 2026-12-19 in transaction [`0x78c403e5f28e4b7019018c59026a7b51ebe1b245d69eb97deceb14fd75838eac`](https://testnet.bscscan.com/tx/0x78c403e5f28e4b7019018c59026a7b51ebe1b245d69eb97deceb14fd75838eac) (block 149445808, 2026-12-19 20:03:34 UTC, 491,672 gas of a limit of 652,355), replaced on 2026-12-24 |
| `p256RecoveryValidatorV1` | [`0xb7a06e6c7B5cC9852578EF89f38d161C31218047`](https://testnet.bscscan.com/address/0xb7a06e6c7B5cC9852578EF89f38d161C31218047) | it is from before the rule of #577: it stores the curve's point with x = 0 at install and then reads it as no key. Built from `0a6ac8815240323b35ff1c6f38591715095eb7f0`, deployed on 2026-12-19 in transaction [`0xf806c2bea4b00f6b0de68ba051b3742aa68a9a1222b752bfc29e234348c89d8c`](https://testnet.bscscan.com/tx/0xf806c2bea4b00f6b0de68ba051b3742aa68a9a1222b752bfc29e234348c89d8c) (block 149445813, 2026-12-19 20:03:36 UTC, 484,535 gas of a limit of 642,930), replaced on 2026-12-24 |
| `p256SignerV1` | [`0xd88d25Ca3e042A28893781935756ee90Bc2d2769`](https://testnet.bscscan.com/address/0xd88d25Ca3e042A28893781935756ee90Bc2d2769) | it is from before the rule of #577: it stores the curve's point with x = 0 at install and then reads it as no key. Built from `0a6ac8815240323b35ff1c6f38591715095eb7f0`, deployed on 2026-12-19 in transaction [`0x0fff95628e7f04806ba85abf9114066e60f436db1e6711a8563a390f17dd240c`](https://testnet.bscscan.com/tx/0x0fff95628e7f04806ba85abf9114066e60f436db1e6711a8563a390f17dd240c) (block 149445818, 2026-12-19 20:03:38 UTC, 572,081 gas of a limit of 758,547), replaced on 2026-12-24 |

#### The instances of 2026-12-31 that the redeploy of 2027-01-01 replaced

As commit `4f608cd8eeb52f84671d4c1648e93f3a981e44a5` built them, deployed on
2026-12-31 with the contracts of that day that stay, by
`0x52370eE170c0E2767B32687166791973a0dE7966`, each through the CREATE2 deployer,
every transaction successful:

| Contract | Transaction | Block | Time (UTC) | Gas used (limit) |
|---|---|---|---|---|
| `P256RecoveryValidator` | [`0xe5a085711671f01cc168d30decd9eb2c58348997c7e46ba6e9bde84af466128a`](https://testnet.bscscan.com/tx/0xe5a085711671f01cc168d30decd9eb2c58348997c7e46ba6e9bde84af466128a) | 151674094 | 2026-12-31 11:07:15 | 387,313 (514,536) |
| `PolicyInstall` | [`0xbcc040b001d6d3da36901ff336d16790c7e6303e47fb572d3ca25f168867345b`](https://testnet.bscscan.com/tx/0xbcc040b001d6d3da36901ff336d16790c7e6303e47fb572d3ca25f168867345b) | 151674120 | 2026-12-31 11:07:27 | 3,190,237 (4,216,175) |
| `PolicyRecords` | [`0x5ec8f85f50a3fdadac690ac51f71de269a89c948a3c942bdcae248676c5ce4b9`](https://testnet.bscscan.com/tx/0x5ec8f85f50a3fdadac690ac51f71de269a89c948a3c942bdcae248676c5ce4b9) | 151674128 | 2026-12-31 11:07:31 | 1,860,627 (2,460,246) |
| `AgentPolicy` | [`0xdbead0a770d8665b4e9976066a32f410196e8affbca6aca10b2af6db950c75c1`](https://testnet.bscscan.com/tx/0xdbead0a770d8665b4e9976066a32f410196e8affbca6aca10b2af6db950c75c1) | 151674133 | 2026-12-31 11:07:33 | 2,922,803 (3,862,992) |
| `SwapRouter02Decoder` | [`0xf9d1d7ac1028c43d9aa675163dcfbb573572c320bbf951a20af77d565ba2a2f6`](https://testnet.bscscan.com/tx/0xf9d1d7ac1028c43d9aa675163dcfbb573572c320bbf951a20af77d565ba2a2f6) | 151674146 | 2026-12-31 11:07:39 | 599,850 (795,219) |
| `SeaportBidDecoder` | [`0x443a93353460e6a2ad55df6484e2318dfed93301b0a23e91702f719d7d74a34d`](https://testnet.bscscan.com/tx/0x443a93353460e6a2ad55df6484e2318dfed93301b0a23e91702f719d7d74a34d) | 151674152 | 2026-12-31 11:07:41 | 1,186,731 (1,570,275) |

[V] Their code, as read from this chain on 2026-12-31 after its transactions:

| Contract | Runtime code | Its keccak hash |
|---|---|---|
| `AgentPolicy` | 13,170 bytes | `0x4bbb5759e8abb8da14bfc985f01d7f56dab438b6c689e917f5f1135a6a65c3c5` |
| `PolicyInstall` | 14,484 bytes | `0xf4af3c729c41ffa2ba028389302e9f3ca75007b1c295f0a6d639ac76110745a4` |
| `PolicyRecords` | 8,343 bytes | `0x7e06d1644cfbad10c70140ecee01079ba34bc645c3d19d6f8e3a4348b7092a62` |
| `P256RecoveryValidator` | 1,543 bytes | `0x0de082da493fff966ab8227a18f4070bcf0d8a1d0d933fa684d2e29421a7e8f7` |
| `SwapRouter02Decoder` | 2,502 bytes | `0x5d0013d636fe71ae7b11b218b4e589171f03533b9ba71e28ca3a817415fcdb5b` |
| `SeaportBidDecoder` | 4,932 bytes | `0x1f8ae46e6fafc762e7446a4d5161b5cc98e630c415cd3b84113603ea7b0b6010` |

What each lacks is in the table above.

#### The instances current until 2026-12-31, as they were deployed and read back

As commit `e43ff74dccabb8be9e9c46a72bed673f30c915d6` built them, every contract at `VERSION` 0.1.0:
`AgentPolicy`, `PolicyRecords`, the three modules that hold keys and
`TimelockedP256RecoveryValidator` deployed from it on 2026-12-24,
`PolicyInstall` and `PolicyViews` on 2026-12-22 from
`fd7833891db5a21163feeb7060dca434ccfb4d82`, the others on 2026-12-19 from
`0a6ac8815240323b35ff1c6f38591715095eb7f0`, each of which builds what it
deployed the same, with `contracts/script/Deploy.s.sol` by
`0x52370eE170c0E2767B32687166791973a0dE7966`, each through the CREATE2 deployer. The commit of 2026-12-19
([#530](https://github.com/postcryptum-research/agent-keys/pull/530)) names
this chain's router and staker in the deploy script and changes no
contract source: it builds every contract as `a6315cf4c74c4d297c589c1c4ceb3a4ce9e37495`,
the commit of the `AgentPolicy` of that day on the other three chains, does [V
`scripts/source-record.sh a6315cf4c74c4d297c589c1c4ceb3a4ce9e37495` on
2026-12-19: no contract's bytecode differs]. So every contract is at the
address and with the code it has on Base Sepolia, but the two decoders that
read this chain's venues: the bid decoder is at Base Sepolia's address with
Seaport's domain separator of this chain in its code, and the swap decoder,
created with this chain's router, has an address of its own. [This project's staker](#this-projects-staker-on-bnb-smart-chain-testnet-staked)
was deployed and staked just before, from the same commit.

| Contract | Transaction | Block | Time (UTC) | Gas used (limit) |
|---|---|---|---|---|
| `P256Validator` | [`0xdd28d90ac5d6eebffa1f9fd4e2aa5b4900425ad0d8da802831dd747b9de6bd28`](https://testnet.bscscan.com/tx/0xdd28d90ac5d6eebffa1f9fd4e2aa5b4900425ad0d8da802831dd747b9de6bd28) | 150381178 | 2026-12-24 17:11:35 | 494,276 (655,795) |
| `P256RecoveryValidator` | [`0xa0ee564291079934436eb1954d5f47c99db3937c8be5942ef313565306644cf9`](https://testnet.bscscan.com/tx/0xa0ee564291079934436eb1954d5f47c99db3937c8be5942ef313565306644cf9) | 150381183 | 2026-12-24 17:11:38 | 487,127 (646,353) |
| `TimelockedP256RecoveryValidator` | [`0xff30e05b060aa80c7427bcd1be952308e4d95433744e89f9521e4e6a736f2145`](https://testnet.bscscan.com/tx/0xff30e05b060aa80c7427bcd1be952308e4d95433744e89f9521e4e6a736f2145) | 150381189 | 2026-12-24 17:11:40 | 906,477 (1,200,162) |
| `P256Signer` | [`0xfd54faca97ca2a91a4c7136c5e076b9450ba7836b5a8bb6d8d2ff3cb76ed2b3c`](https://testnet.bscscan.com/tx/0xfd54faca97ca2a91a4c7136c5e076b9450ba7836b5a8bb6d8d2ff3cb76ed2b3c) | 150381193 | 2026-12-24 17:11:42 | 574,694 (761,997) |
| `SafeNonceAssert` | [`0x8b3c1172525d19ce56ca6db5809972219afed2896a7034b67efd487309fee5c0`](https://testnet.bscscan.com/tx/0x8b3c1172525d19ce56ca6db5809972219afed2896a7034b67efd487309fee5c0) | 149445823 | 2026-12-19 20:03:41 | 146,508 (193,489) |
| `SafeShapes` | [`0xe2d1cdecde65656aeb4b2b5db4f70ac14164be009d785e4ab797777f07a92db1`](https://testnet.bscscan.com/tx/0xe2d1cdecde65656aeb4b2b5db4f70ac14164be009d785e4ab797777f07a92db1) | 149445827 | 2026-12-19 20:03:42 | 669,582 (887,309) |
| `PolicyInstall` | [`0xb9c9e919803bafb967c362b430c5d410c6bd2f9a928f426facaecfea628b8463`](https://testnet.bscscan.com/tx/0xb9c9e919803bafb967c362b430c5d410c6bd2f9a928f426facaecfea628b8463) | 149992685 | 2026-12-22 16:32:48 | 4,259,081 (5,627,727) |
| `PolicyViews` | [`0xbb6c64cfc1d7ad7413550fc5d656afa5d1f8d922d82a8ae18b7279957779f3bf`](https://testnet.bscscan.com/tx/0xbb6c64cfc1d7ad7413550fc5d656afa5d1f8d922d82a8ae18b7279957779f3bf) | 149992691 | 2026-12-22 16:32:50 | 1,241,123 (1,642,106) |
| `PolicyRecords` | [`0x2b3633f97f6deb9aedffe2869e9c1fa057dc1191fb2b09ca22834748b0777f38`](https://testnet.bscscan.com/tx/0x2b3633f97f6deb9aedffe2869e9c1fa057dc1191fb2b09ca22834748b0777f38) | 150381197 | 2026-12-24 17:11:44 | 1,554,595 (2,056,089) |
| `AgentPolicy` | [`0xfce2a19599d25c43b9fc3c5e07b5b133f49414bdd9b750db04f65731ebb77fb4`](https://testnet.bscscan.com/tx/0xfce2a19599d25c43b9fc3c5e07b5b133f49414bdd9b750db04f65731ebb77fb4) | 150381202 | 2026-12-24 17:11:46 | 3,447,832 (4,556,364) |
| `DemoCounter` | [`0xcbc4dcc71bf5cbfbd4d80b6b8440ce4a332da43aa5a545c8dd1d35aa9371e0df`](https://testnet.bscscan.com/tx/0xcbc4dcc71bf5cbfbd4d80b6b8440ce4a332da43aa5a545c8dd1d35aa9371e0df) | 149445838 | 2026-12-19 20:03:47 | 130,638 (171,260) |
| `WhitelistPaymaster` | [`0xce0b0d335c1b809d80d319aaa3c8737a8922f78da105919a9c5ab85677a5348f`](https://testnet.bscscan.com/tx/0xce0b0d335c1b809d80d319aaa3c8737a8922f78da105919a9c5ab85677a5348f) | 149445843 | 2026-12-19 20:03:50 | 745,575 (987,669) |
| `SwapRouter02Decoder` | [`0x2be4a2c23bbb88c210d8e70e0f1211462c2d128f658e1a18cda3987e06f198e6`](https://testnet.bscscan.com/tx/0x2be4a2c23bbb88c210d8e70e0f1211462c2d128f658e1a18cda3987e06f198e6) | 149445848 | 2026-12-19 20:03:52 | 738,547 (978,387) |
| `SeaportBidDecoder` | [`0xae9b8918604035a9286dc40190d12c7875ef9476c8d655c0289dd00a98d3efd2`](https://testnet.bscscan.com/tx/0xae9b8918604035a9286dc40190d12c7875ef9476c8d655c0289dd00a98d3efd2) | 149445851 | 2026-12-19 20:03:53 | 1,472,159 (1,947,221) |

[V] **The policy, its parts and the modules that hold keys,** read from the
chain on 2026-12-24: the addresses, the code and the hashes given for Base
Sepolia, and the transactions as the table gives them; those of
`PolicyInstall` and `PolicyViews` were read on 2026-12-22.

[V] **The other contracts read back** from the chain on 2026-12-19, after 20:20 UTC, through two
nodes, `https://bsc-testnet-rpc.publicnode.com` and
`https://data-seed-prebsc-1-s1.bnbchain.org:8545`, which answered alike.
Each transaction's receipt is successful, sent by the gas wallet to the
CREATE2 deployer, in the block, at the time and with the gas the table
gives, under the limit the script took from the chain's estimate. Each
contract's code is that of the build of `0a6ac8815240323b35ff1c6f38591715095eb7f0`
(`forge build`, `deployedBytecode`) byte for byte outside its immutable
slots, and each answers `VERSION()` with 0.1.0. The nine at Base Sepolia's
addresses had the code hash each had there (read there the same day), the
policy and the install code of that day and the three modules that hold
keys, all since replaced, among them, and
`SafeShapes` 2,844 bytes with
`0x45e87025657cb7ad918ab843712b72632308a29f59c4853a0f9881b8622bef08`, the
hash the phone's build names. The paymaster
answers `entryPoint()` with the EntryPoint and `owner()` with the gas
wallet. The two decoders:

| Decoder | Code | What it answers |
|---|---|---|
| `SwapRouter02Decoder` | 3,139 bytes, `0x86412d1a877ca3f5633f7829804e7c706ac7c4af2f62b705bfda9a4047ea143b` | `venue()` and `spender()`: PancakeSwap's SmartRouter `0x9a489505a00cE272eAa5e07Dba6491314CaE3796` |
| `SeaportBidDecoder` | 6,215 bytes, `0x9699505bb95cadeb49de856be4e966cdbe21690b13edf5169d528b5ca04fb963` | `venue()` Seaport 1.6; `spender()` OpenSea's conduit; `conduitKey()` `0x0000007b02230091a7ed01230072f7006a004d60a8d4e71d599b8104250f0000`; `domainSeparator()` Seaport's on this chain, `0x612964bfbb7d39d8e093e179eb2346d297482288f7befc24551eb8464f05dd50` (its `information()`) |

Each hash is the one a rehearsal of the same deployment on a fork of this
chain had that day and the one the phone's build names from core 0.3.20 on.
No source was submitted to the explorer with these contracts, and whether
it shows one was not checked. The P-256 precompile answers RIP-7212's test
vector at `0x0000000000000000000000000000000000000100` [V `eth_call`
through both nodes].

### Contracts of others that the account uses

| Contract | Address |
|---|---|
| EntryPoint v0.7 | [`0x0000000071727De22E5E9d8BAf0edAc6f37da032`](https://testnet.bscscan.com/address/0x0000000071727De22E5E9d8BAf0edAc6f37da032) |
| Kernel v3.3 | [`0xd6CEDDe84be40893d153Be9d467CD6aD37875b28`](https://testnet.bscscan.com/address/0xd6CEDDe84be40893d153Be9d467CD6aD37875b28) |
| Kernel's factory | [`0x2577507b78c2008Ff367261CB6285d44ba5eF2E9`](https://testnet.bscscan.com/address/0x2577507b78c2008Ff367261CB6285d44ba5eF2E9) |
| [This project's staker](#this-projects-staker-on-bnb-smart-chain-testnet-staked) in front of it, `kernelFactoryStaker` in the file | [`0x59BFDaFF5Ee421a89a03fc2Ffa8A227c47f54710`](https://testnet.bscscan.com/address/0x59BFDaFF5Ee421a89a03fc2Ffa8A227c47f54710) |
| The factory ZeroDev put in front of it, not staked here and not in the file | [`0xd703aaE79538628d27099B8c4f621bE4CCd142d5`](https://testnet.bscscan.com/address/0xd703aaE79538628d27099B8c4f621bE4CCd142d5) |
| PancakeSwap's SmartRouter: the venue and the spender of the swap decoder | [`0x9a489505a00cE272eAa5e07Dba6491314CaE3796`](https://testnet.bscscan.com/address/0x9a489505a00cE272eAa5e07Dba6491314CaE3796) |
| Seaport 1.6: the venue of a bid | [`0x0000000000000068F116a894984e2DB1123eB395`](https://testnet.bscscan.com/address/0x0000000000000068F116a894984e2DB1123eB395) |
| The conduit a bid's tokens are taken by (OpenSea's) | [`0x1E0049783F008A0085193E00003D00cd54003c71`](https://testnet.bscscan.com/address/0x1E0049783F008A0085193E00003D00cd54003c71) |

[V, read through both nodes on 2026-12-19] The EntryPoint, Kernel and its
factory have code here. ZeroDev's staker approves Kernel's factory and holds
**no stake** at the EntryPoint (`getDepositInfo` answers
`(0, false, 0, 0, 0)`); only its owner,
`0x9775137314fE595c943712B0b336327dfa80aE8A` (`owner()`), can stake it, as
on Arc testnet. Each venue and spender is what its decoder answers.

### This project's staker on BNB Smart Chain testnet, staked

The instance of Kernel's `FactoryStaker` that stands in front of Kernel's
factory on Arc testnet stands here too, at the same address and with the
same code:
[`0x59BFDaFF5Ee421a89a03fc2Ffa8A227c47f54710`](https://testnet.bscscan.com/address/0x59BFDaFF5Ee421a89a03fc2Ffa8A227c47f54710).
It is the source in `contracts/lib/kernel` (tag v3.3, commit
`cd697c7e21715d015e0643af22310a99aa17433b`), built with this repository's
compiler settings at `0a6ac8815240323b35ff1c6f38591715095eb7f0` and deployed with
`contracts/script/DeployFactoryStaker.s.sol` through the CREATE2 deployer
with salt 0. Its creation code ends with its owner, the gas wallet that
sent it, so the address is that owner's on every chain. It approves
Kernel's factory and holds 0.1 tBNB (100000000000000000 wei) of stake at the
EntryPoint, with an unstake delay of 86400 s. The deployments file names it
as `kernelFactoryStaker`, and `contracts/script/Deploy.s.sol` writes it for
this chain [V `contracts/test/DeploymentsRecord.t.sol`,
`test_eachFileNamesTheStakerTheScriptWrites`].

| Step | Transaction | Block | Time (UTC) | Gas used (limit) |
|---|---|---|---|---|
| The deployment | [`0x0edda60d037b9dfb2ce07b99104baea6e91e488c949cca1b1d819911fc2371fb`](https://testnet.bscscan.com/tx/0x0edda60d037b9dfb2ce07b99104baea6e91e488c949cca1b1d819911fc2371fb) | 149445661 | 2026-12-19 20:02:27 | 472,337 (626,821) |
| `approveFactory` for Kernel's factory | [`0xee0678a1b723183f97375cc09fbeb10dd235a407dea50730b9b25520dbeffdad`](https://testnet.bscscan.com/tx/0xee0678a1b723183f97375cc09fbeb10dd235a407dea50730b9b25520dbeffdad) | 149445667 | 2026-12-19 20:02:30 | 46,339 (67,770) |
| `stake` with 0.1 tBNB and the delay | [`0x16808cd2685448afa57ffbc4dfdf3bfd7185bd86a8bd4d6ccfdc1a8f86e91882`](https://testnet.bscscan.com/tx/0x16808cd2685448afa57ffbc4dfdf3bfd7185bd86a8bd4d6ccfdc1a8f86e91882) | 149445672 | 2026-12-19 20:02:32 | 60,823 (84,011) |

[V read through both nodes on 2026-12-19: each receipt is successful and
from the gas wallet, the first to the CREATE2 deployer and the other two to
the staker, the third with a value of 100000000000000000 wei; the code at
the address is 1,811 bytes with the keccak hash
`0x0e5c954ec62f0109b0c4500c890b8c9fa3756f0d9fe0a17c8f78001dd9c583c7`, the
build's and Arc testnet's; `owner()` answers the gas wallet; `approved`
answers true for Kernel's factory; and the EntryPoint's `getDepositInfo`
answers no deposit, staked, 100000000000000000 wei, 86400 s and no
withdrawal pending.]

What its owner can do, and what the stake does not show, is as on Arc
testnet: the stake is 0.1 tBNB, which a bundler's rule checker counts as
staked and which is below what ERC-7562 recommends
([above](#a-staker-of-this-projects-own-staked)).

**What this does not show.** No bundler was asked to accept a first
operation that names this staker. The first account here was created
through it on 2026-12-20 by the CLI's own `handleOps` from the gas wallet,
which asks for no stake
([the first run](#bnb-smart-chain-testnet-chain-97)).

## Arbitrum Sepolia (chain 421614)

A rollup on Sepolia whose gas token is ether. The tables are written from
`contracts/deployments/421614.json`.

**First run.** On 2026-12-20 the first account here,
[`0x7aB9A3CCB9DA40483454f1E38e1454A618715dA0`](https://sepolia.arbiscan.io/address/0x7aB9A3CCB9DA40483454f1E38e1454A618715dA0),
was created by its agent's first operation through ZeroDev's staker
(below), its root went to a phone's owner key (the Android owner app
0.4.18, core 0.3.20), and its agent sold 1 USDC for 0.000198823838702024
WETH at Uniswap's SwapRouter02 through the swap decoder below, under a
mandate the owner approved on the phone, the swap's gas paid in USDC
through Circle's paymaster:
[`0x97a25cec9c345c38dd7f7e37105c0fdb1f1aa7dde74ddd5c36d3148f22c81809`](https://sepolia.arbiscan.io/tx/0x97a25cec9c345c38dd7f7e37105c0fdb1f1aa7dde74ddd5c36d3148f22c81809).
Every step, what each of its two mandates allows, and what the run found
are in
[`DAPPS.md`](DAPPS.md#on-a-chain-the-first-run-on-arbitrum-sepolia-2026-12-20).

### This project's contracts

| Contract | Address | What it is |
|---|---|---|
| `P256Validator` | [`0xb273D9a23DaAa333E64db1ab19777E10bAC621D1`](https://sepolia.arbiscan.io/address/0xb273D9a23DaAa333E64db1ab19777E10bAC621D1) | the owner key: the account's root validator |
| `P256RecoveryValidator` | [`0xDfAc574bC734652BBbaf830A539f597BeD47Cbd0`](https://sepolia.arbiscan.io/address/0xDfAc574bC734652BBbaf830A539f597BeD47Cbd0) | the cold recovery key, granted only `changeRootValidator` |
| `TimelockedP256RecoveryValidator` | [`0x197D696d5f8001ECFFA033B6c90f5Df5398290Be`](https://sepolia.arbiscan.io/address/0x197D696d5f8001ECFFA033B6c90f5Df5398290Be) | the recovery key behind a delay the owner chose, between 10 minutes and 30 days: a takeover is started on chain and can be made only once the delay has passed; granted only `changeRootValidator` |
| `P256Signer` | [`0xDe183670683619450b54123e5E922a8A59750493`](https://sepolia.arbiscan.io/address/0xDe183670683619450b54123e5E922a8A59750493) | the agent key, as one Kernel permission |
| `AgentPolicy` | [`0xa644A43C5D1AdF2fa719A3eF4892751fFA8918f8`](https://sepolia.arbiscan.io/address/0xa644A43C5D1AdF2fa719A3eF4892751fFA8918f8) | the agent's mandate, the instance current on the other four chains, with every feature it has there |
| `PolicyInstall` | [`0xF85106135c2becaE384C19677927099beC784B7b`](https://sepolia.arbiscan.io/address/0xF85106135c2becaE384C19677927099beC784B7b) | the policy's install code, with `setGuardian` and `pause`: the policy runs it by DELEGATECALL; nobody calls it (`INSTALL()` on the policy answers it) |
| `PolicyViews` | [`0xc68dDe069E874E59d4d05a3FB107F1e593d67c7b`](https://sepolia.arbiscan.io/address/0xc68dDe069E874E59d4d05a3FB107F1e593d67c7b) | the policy's views: the policy's fallback runs it by DELEGATECALL; nobody calls it (`VIEWS()` on the policy answers it) |
| `PolicyRecords` | [`0xB057b23cd583D79B44205454533c847FaF17fbD3`](https://sepolia.arbiscan.io/address/0xB057b23cd583D79B44205454533c847FaF17fbD3) | the registration of x402 authorizations and of a venue's orders, and the reclaim of an authorization: the policy runs it by DELEGATECALL; nobody calls it (`RECORDS()` on the policy answers it) |
| `SafeShapes` | [`0xCAa4Cfcf96fF2069d4A158C5df625963854dBD14`](https://sepolia.arbiscan.io/address/0xCAa4Cfcf96fF2069d4A158C5df625963854dBD14) | the shape judge for Safes; a mandate pins it by address and code hash |
| `SwapRouter02Decoder` | [`0x8C2cc6b7E88D6C5c878A50D52fC3a76E1fc100dB`](https://sepolia.arbiscan.io/address/0x8C2cc6b7E88D6C5c878A50D52fC3a76E1fc100dB) | judges a swap at Uniswap's SwapRouter02, which the account makes itself |
| `SeaportBidDecoder` | [`0xD15ebf123367FCa1fdb97034d2f18E3DA5108DD7`](https://sepolia.arbiscan.io/address/0xD15ebf123367FCa1fdb97034d2f18E3DA5108DD7) | reads a bid for an NFT at Seaport for the policy; no tool of ours builds a bid ([#322](https://github.com/postcryptum-research/agent-keys/issues/322)) |
| `GatewayIntentDecoder` | [`0xB203b623D276c6655d7EB472511956E80cdc4cf0`](https://sepolia.arbiscan.io/address/0xB203b623D276c6655d7EB472511956E80cdc4cf0) | judges a transfer at Circle's Gateway (a burn intent of the account) and a deposit into its wallet for the policy (`gatewayIntentDecoder` in the file); the phone shows its mandates on this chain from core 0.3.20 on |
| `SafeNonceAssert` | [`0x1Ae2E92D00Ec0520dBbF9f6e20bc18C9B9CefCD0`](https://sepolia.arbiscan.io/address/0x1Ae2E92D00Ec0520dBbF9f6e20bc18C9B9CefCD0) | the replay guard of an agent's Safe transaction |
| `WhitelistPaymaster` | [`0x38Ee9954eF664b6B5CEA0106bba6392E0551410a`](https://sepolia.arbiscan.io/address/0x38Ee9954eF664b6B5CEA0106bba6392E0551410a) | a gas sponsor with a budget per account; owner [`0x52370eE170c0E2767B32687166791973a0dE7966`](https://sepolia.arbiscan.io/address/0x52370eE170c0E2767B32687166791973a0dE7966) |
| `DemoCounter` | [`0x8BD66c1d311Dd290565D20f4e99d7CFD6B7E70F3`](https://sepolia.arbiscan.io/address/0x8BD66c1d311Dd290565D20f4e99d7CFD6B7E70F3) | a demo target, with no rights over anything |
| `X402ChannelDecoder` | [`0x4BccdFaFcb0BFdAD715883E20A60Ab992dD247ed`](https://sepolia.arbiscan.io/address/0x4BccdFaFcb0BFdAD715883E20A60Ab992dD247ed) | judges a deposit into a payment channel of x402's `batch-settlement` scheme, and its withdrawal, for the policy (`x402ChannelDecoder` in the file); the phone shows its mandates from core 0.4.4 on |
| `VoucherValidator` | [`0xfd7dA8ce089d9Fb911690a491bA2C0DF55c685A6`](https://sepolia.arbiscan.io/address/0xfd7dA8ce089d9Fb911690a491bA2C0DF55c685A6) | answers for the vouchers an agent signs on such channels, up to what the mandate was charged for; installed once an account by its owner; it reads the `AgentPolicy` and the `P256Signer` of this table |

As commit `3b9ce1a843149b4bc276110018a649c45d702728` builds them, every contract
at `VERSION` 0.1.0, deployed with `contracts/script/Deploy.s.sol` and
`REDEPLOY=true` by `0x52370eE170c0E2767B32687166791973a0dE7966`,
each through the CREATE2 deployer, every transaction successful. Every contract is at the address it
has on Base Sepolia but `SwapRouter02Decoder` and `X402ChannelDecoder`, created with
this chain's router and USDC.

On 2027-01-01, the seven whose code that commit builds anew since the redeploy of
2026-12-31, and `VoucherValidator`, whose creation code holds the policy's
address:

| Contract | Transaction | Block | Time (UTC) | Gas used (limit) |
|---|---|---|---|---|
| `P256RecoveryValidator` | [`0xd6f1ae81861fd66904320228eca3d7f578a424fec25d319a3b6824dedcf060f8`](https://sepolia.arbiscan.io/tx/0xd6f1ae81861fd66904320228eca3d7f578a424fec25d319a3b6824dedcf060f8) | 343197169 | 2027-01-01 17:01:04 | 471,538 (625,768) |
| `PolicyInstall` | [`0xa6bd09bfb19cb84148c1c2dc812af65c058983fdbcafd3bc86615899dc0bc911`](https://sepolia.arbiscan.io/tx/0xa6bd09bfb19cb84148c1c2dc812af65c058983fdbcafd3bc86615899dc0bc911) | 343197178 | 2027-01-01 17:01:07 | 3,227,764 (4,265,738) |
| `PolicyRecords` | [`0xc7a572d5734e3cc59440abc5d79293076077f2ea394ca61add287201edc241ee`](https://sepolia.arbiscan.io/tx/0xc7a572d5734e3cc59440abc5d79293076077f2ea394ca61add287201edc241ee) | 343197187 | 2027-01-01 17:01:10 | 1,828,808 (2,418,227) |
| `AgentPolicy` | [`0xd8fc2de12a705b146749e93af313d213788077d86f6657298d5f6bafa4f8e92a`](https://sepolia.arbiscan.io/tx/0xd8fc2de12a705b146749e93af313d213788077d86f6657298d5f6bafa4f8e92a) | 343197196 | 2027-01-01 17:01:12 | 2,929,998 (3,872,497) |
| `SwapRouter02Decoder` | [`0x9f32586827fa94589960c30d3ea3d5136a60c8da21574680bb4026085dca00fd`](https://sepolia.arbiscan.io/tx/0x9f32586827fa94589960c30d3ea3d5136a60c8da21574680bb4026085dca00fd) | 343197207 | 2027-01-01 17:01:15 | 611,310 (810,355) |
| `SeaportBidDecoder` | [`0x3ebf8380cff285ea9e0416d9c2f4ee65c79611bed06bbd9429e37c10b2a1668c`](https://sepolia.arbiscan.io/tx/0x3ebf8380cff285ea9e0416d9c2f4ee65c79611bed06bbd9429e37c10b2a1668c) | 343197217 | 2027-01-01 17:01:18 | 1,198,371 (1,585,649) |
| `GatewayIntentDecoder` | [`0x8d769860294c156564af0ec83756845560d752d2df9e8ee2e2fbe8519ee90055`](https://sepolia.arbiscan.io/tx/0x8d769860294c156564af0ec83756845560d752d2df9e8ee2e2fbe8519ee90055) | 343197226 | 2027-01-01 17:01:21 | 1,025,308 (1,357,096) |
| `VoucherValidator` | [`0x575510f324b0a6d07999a4d7b39c4276b959dd49d544a9cafa07db9106293f32`](https://sepolia.arbiscan.io/tx/0x575510f324b0a6d07999a4d7b39c4276b959dd49d544a9cafa07db9106293f32) | 343197235 | 2027-01-01 17:01:23 | 986,820 (1,306,267) |

On 2026-12-31, from commit `4f608cd8eeb52f84671d4c1648e93f3a981e44a5`, the
others: that commit builds them as this one does, so the redeploy of 2027-01-01
found each at its address and left it.

| Contract | Transaction | Block | Time (UTC) | Gas used (limit) |
|---|---|---|---|---|
| `P256Validator` | [`0x9d14fd896836eefb0bd9a06c3c03517e7cab74b9ef3b89c6a3e311e6ccece0e4`](https://sepolia.arbiscan.io/tx/0x9d14fd896836eefb0bd9a06c3c03517e7cab74b9ef3b89c6a3e311e6ccece0e4) | 342794489 | 2026-12-31 11:11:00 | 396,622 (526,830) |
| `TimelockedP256RecoveryValidator` | [`0x0ad9ee4fc9576b6b775c2756c63de5a95488ad9b507dd16bfea18963a5f929a5`](https://sepolia.arbiscan.io/tx/0x0ad9ee4fc9576b6b775c2756c63de5a95488ad9b507dd16bfea18963a5f929a5) | 342794510 | 2026-12-31 11:11:05 | 755,724 (1,001,072) |
| `P256Signer` | [`0x66e72887097737974488e6e882ac4f160039d6eccf2b286bd5218e36b71a6d5d`](https://sepolia.arbiscan.io/tx/0x66e72887097737974488e6e882ac4f160039d6eccf2b286bd5218e36b71a6d5d) | 342794521 | 2026-12-31 11:11:08 | 445,089 (590,837) |
| `SafeNonceAssert` | [`0xf820e794f320ae7de8987d2a194cd6bdd61d48407681cf0b7eb4ea8b1fb5dfcb`](https://sepolia.arbiscan.io/tx/0xf820e794f320ae7de8987d2a194cd6bdd61d48407681cf0b7eb4ea8b1fb5dfcb) | 342794532 | 2026-12-31 11:11:11 | 135,212 (178,687) |
| `SafeShapes` | [`0xd262ed054c8348f068966af42103880cd1b2605504ab6e1285e2e2807bfa775d`](https://sepolia.arbiscan.io/tx/0xd262ed054c8348f068966af42103880cd1b2605504ab6e1285e2e2807bfa775d) | 342794542 | 2026-12-31 11:11:14 | 570,463 (756,410) |
| `PolicyViews` | [`0xf081a257c69affeb654d618e1a5580cab8eaa9d55de10844c162bcd4515ac033`](https://sepolia.arbiscan.io/tx/0xf081a257c69affeb654d618e1a5580cab8eaa9d55de10844c162bcd4515ac033) | 342794564 | 2026-12-31 11:11:19 | 1,119,782 (1,481,859) |
| `DemoCounter` | [`0x93b3490abad991b489912f0c3c72c5d753bdf78275ebb3cf7714f8df358ba29e`](https://sepolia.arbiscan.io/tx/0x93b3490abad991b489912f0c3c72c5d753bdf78275ebb3cf7714f8df358ba29e) | 342794597 | 2026-12-31 11:11:27 | 124,800 (163,641) |
| `WhitelistPaymaster` | [`0x739b4e7630c7322fa903db2e75ef131c6d9aeacaceee840d28924f8210b330f8`](https://sepolia.arbiscan.io/tx/0x739b4e7630c7322fa903db2e75ef131c6d9aeacaceee840d28924f8210b330f8) | 342794607 | 2026-12-31 11:11:30 | 660,989 (875,962) |
| `X402ChannelDecoder` | [`0xda85376ad8bd5cbcfbe073395c0bde1b145db081be0822385a596e8100a07e68`](https://sepolia.arbiscan.io/tx/0xda85376ad8bd5cbcfbe073395c0bde1b145db081be0822385a596e8100a07e68) | 342794650 | 2026-12-31 11:11:41 | 990,575 (1,311,224) |

[V] The policy, its parts and the other modules, read on 2027-01-01: the code and
hashes given for [Base Sepolia](#base-sepolia-chain-84532).

[V] **The venue decoders' code,** read on 2027-01-01: the build's outside the
immutable slots, which hold this chain's venue, spender and signing domains, and
the hash the phone's build names, from core 0.4.6 on for the decoders of that day
and from core 0.4.4 on for the others. Each answers `venue()` and
`spender()` with the contracts of the last table of this chain.

| Contract | Runtime code | Its keccak hash |
|---|---|---|
| `SwapRouter02Decoder` | 2,555 bytes | `0x3a1f35b86e0d3bc4b9ac241d8836d42840f98b4dae1daf3a024513194b71f8b6` |
| `SeaportBidDecoder` | 4,985 bytes | `0xc58af1f9ab5c043cf8929bf7043cc76bdfc831ef2e8f65d4c579554d71af2bda` |
| `GatewayIntentDecoder` | 4,391 bytes | `0x242331b769af7371b76c948df0c3e3b05fbe60706a9278feebb91ee1d40bd83f` |
| `X402ChannelDecoder` | 4,122 bytes | `0x88a44e52509fef573d9250fb46c8de6a9712a55a72850b4871bdeaffb2870a75` |

No source was submitted to the explorer with the redeploy.

**What this chain lacks.** [V code read through both nodes on 2026-12-19]
CoW's settlement `0x9008D19f58AAbD9eD0D60971565AA8510560ab41` and 1inch's
router `0x111111125421cA6dc452d289314280a0f8842A65` have no code here, so
the deploy script deployed no decoder for them. Aave V3's pool and CCTP's
messenger are here (below), and their decoders of rules are not deployed
yet: a mandate with calls at either has no decoder to name on this chain.

### Earlier instances, still recorded

| Key | Address | Why it was replaced |
|---|---|---|
| `agentPolicyV4` | [`0x21DD7663E60edbf40d8EE6C7c0f77F821F8174f3`](https://sepolia.arbiscan.io/address/0x21DD7663E60edbf40d8EE6C7c0f77F821F8174f3) | it asks a venue's decoder for `venue()` and `spender()` again at each registration and each reclaim, where the current one judges by what install kept, and it does not refuse by a rule of its own a call a decoder judged at the account or at the policy (#817). It answers for an ended installation's counts and totals, so a rotation off it carries them |
| `policyInstallV3` | [`0x505E7d9Cd593995F97830be300E71F719d5397EB`](https://sepolia.arbiscan.io/address/0x505E7d9Cd593995F97830be300E71F719d5397EB) | the install code of `agentPolicyV4`, replaced with it: it takes a shape judge named twice in one mandate (#819) |
| `policyRecordsV3` | [`0xC9DBE8adb0B4b99Fe466e8cBeF34cAf31Ac1812F`](https://sepolia.arbiscan.io/address/0xC9DBE8adb0B4b99Fe466e8cBeF34cAf31Ac1812F) | the records code of `agentPolicyV4`, replaced with it (#817) |
| `p256RecoveryValidatorV3` | [`0x0fe27896f355Ff1116e0D4861C6fB94746AA14C4`](https://sepolia.arbiscan.io/address/0x0fe27896f355Ff1116e0D4861C6fB94746AA14C4) | before it is the account's root it accepts from the recovery key any call whose selector the owner granted to it, and so a takeover that names another validator of the account (#816); a key on it takes the account over as before |
| `swapRouter02DecoderV2` | [`0x7f22516F20a69d2Dece842427589A595F41B07DF`](https://sepolia.arbiscan.io/address/0x7f22516F20a69d2Dece842427589A595F41B07DF) | its `judge` accepts a pair with a token at the zero address, under a config that lists one (#820) |
| `seaportBidDecoderV2` | [`0x5E79B32F4173C3a6F933f7e0a0b79de4bc564194`](https://sepolia.arbiscan.io/address/0x5E79B32F4173C3a6F933f7e0a0b79de4bc564194) | its `judge` accepts a pair with a token at the zero address, under a config that lists one (#820) |
| `gatewayIntentDecoderV2` | [`0x3a125c17660468F6f9F6F5757865dF26899bCdf9`](https://sepolia.arbiscan.io/address/0x3a125c17660468F6f9F6F5757865dF26899bCdf9) | its `judge` accepts a route without a minter or a destination token, under a config that lists one (#820) |
| `voucherValidatorV1` | [`0x06ba489DDe06CAc102082aC6a769F3906AC4597a`](https://sepolia.arbiscan.io/address/0x06ba489DDe06CAc102082aC6a769F3906AC4597a) | it answers for `agentPolicyV4`, replaced with it; the same source |
| `agentPolicyV3` | [`0x6C7D35414A2A3Fa1e7C3aa2AeB8f060bed52FF37`](https://sepolia.arbiscan.io/address/0x6C7D35414A2A3Fa1e7C3aa2AeB8f060bed52FF37) | it announces an x402 payment, an order or a judged call when the operation runs and not where validation books it (#702), and it has no refund from a venue and refuses a call that names no amount (#674). It answers for an ended installation's counts and totals, so a rotation off it carries them |
| `policyInstallV2` | [`0x33Ea6608713c08197CD604008eFBF11f6399253E`](https://sepolia.arbiscan.io/address/0x33Ea6608713c08197CD604008eFBF11f6399253E) | the install code of `agentPolicyV3`, replaced with it |
| `policyViewsV1` | [`0xE0A2D6Dc64b9DEE5C4FE23e45Ff51ABd56c8c660`](https://sepolia.arbiscan.io/address/0xE0A2D6Dc64b9DEE5C4FE23e45Ff51ABd56c8c660) | the views' code of `agentPolicyV3`, replaced with it |
| `policyRecordsV2` | [`0x931204F9968676DcBd6F458eBb31b24CCb4bE1F4`](https://sepolia.arbiscan.io/address/0x931204F9968676DcBd6F458eBb31b24CCb4bE1F4) | the records code of `agentPolicyV3`, replaced with it |
| `p256ValidatorV2` | [`0xcF7EC314c43E801c358e6e9F23Af183740aDF26e`](https://sepolia.arbiscan.io/address/0xcF7EC314c43E801c358e6e9F23Af183740aDF26e) | the redeploy: the same source, compiled through solc's IR since |
| `p256RecoveryValidatorV2` | [`0x44fA0e3F00Cca36cb81fB66bb5941528a44A49c4`](https://sepolia.arbiscan.io/address/0x44fA0e3F00Cca36cb81fB66bb5941528a44A49c4) | the redeploy: the same source, compiled through solc's IR since |
| `timelockedP256RecoveryValidatorV1` | [`0x3c7DcC103baEeaeBC43b648dB0484f0aC7D88860`](https://sepolia.arbiscan.io/address/0x3c7DcC103baEeaeBC43b648dB0484f0aC7D88860) | the redeploy: the same source, compiled through solc's IR since |
| `p256SignerV2` | [`0x45bEDc30Fa5096c71A989006aB96d3268974538F`](https://sepolia.arbiscan.io/address/0x45bEDc30Fa5096c71A989006aB96d3268974538F) | the redeploy: the same source, compiled through solc's IR since |
| `safeNonceAssertV1` | [`0x29f600cBcdC5221a63bD5c88F4a75E20c5CBe219`](https://sepolia.arbiscan.io/address/0x29f600cBcdC5221a63bD5c88F4a75E20c5CBe219) | the redeploy: the same source, compiled through solc's IR since |
| `safeShapesV1` | [`0xd1c99a6756b691F606a7B97AEF4f1cc8A4d700Ad`](https://sepolia.arbiscan.io/address/0xd1c99a6756b691F606a7B97AEF4f1cc8A4d700Ad) | the redeploy: the same source, compiled through solc's IR since |
| `demoCounterV1` | [`0x29da894F3E456CAC92b3EC76710524E74411E99f`](https://sepolia.arbiscan.io/address/0x29da894F3E456CAC92b3EC76710524E74411E99f) | the redeploy: the same source, compiled through solc's IR since |
| `whitelistPaymasterV1` | [`0x657792557C1D40f2Da031FD7aB277078D2c0a4cb`](https://sepolia.arbiscan.io/address/0x657792557C1D40f2Da031FD7aB277078D2c0a4cb) | the redeploy: the same source, compiled through solc's IR since; owner [`0x52370eE170c0E2767B32687166791973a0dE7966`](https://sepolia.arbiscan.io/address/0x52370eE170c0E2767B32687166791973a0dE7966) |
| `swapRouter02DecoderV1` | [`0xEE9f07eB167602C2538E5d47091d6fE7C4fcDb52`](https://sepolia.arbiscan.io/address/0xEE9f07eB167602C2538E5d47091d6fE7C4fcDb52) | the redeploy: the same source, compiled through solc's IR since |
| `seaportBidDecoderV1` | [`0x713165a6157a4B2952A775A9D1C9948D9a703128`](https://sepolia.arbiscan.io/address/0x713165a6157a4B2952A775A9D1C9948D9a703128) | the redeploy: the same source, compiled through solc's IR since |
| `gatewayIntentDecoderV1` | [`0x2404898Ca32b6c05EB3F0f33cA6a034F69661099`](https://sepolia.arbiscan.io/address/0x2404898Ca32b6c05EB3F0f33cA6a034F69661099) | the redeploy: the same source, compiled through solc's IR since |
| `agentPolicyV2` | [`0x7F6a41092352164d66F0be0D0a5Da7e8df56CD17`](https://sepolia.arbiscan.io/address/0x7F6a41092352164d66F0be0D0a5Da7e8df56CD17) | its records code returns the token's charge alone when an x402 payment is reclaimed, so where a mandate has a native face the native charge stays (AK8-11); this chain has no native face. It has every other rule of the current instance and answers for an ended installation's counts and totals, so a rotation off it carries them. Built from `fd7833891db5a21163feeb7060dca434ccfb4d82`, deployed on 2026-12-22 in transaction [`0x6f89e74c396cce219be799726419328059b46bf4eb1a5426e31b776f36401f6c`](https://sepolia.arbiscan.io/tx/0x6f89e74c396cce219be799726419328059b46bf4eb1a5426e31b776f36401f6c), replaced on 2026-12-24 |
| `policyRecordsV1` | [`0xBd9882aDC5dacF0c7B4B7aC1a19cE0fceD7dd008`](https://sepolia.arbiscan.io/address/0xBd9882aDC5dacF0c7B4B7aC1a19cE0fceD7dd008) | the records code of `agentPolicyV2`, deployed on 2026-12-22 in transaction [`0x64a8cb150c23b1daf18a5af08a39fa900364bb2d77541f259868ab7e7f61d2e9`](https://sepolia.arbiscan.io/tx/0x64a8cb150c23b1daf18a5af08a39fa900364bb2d77541f259868ab7e7f61d2e9) and replaced with it |
| `agentPolicyV1` | [`0x1fCc37F0227046d939cccb04D7Fb89C1774603B4`](https://sepolia.arbiscan.io/address/0x1fCc37F0227046d939cccb04D7Fb89C1774603B4) | it is from before the rules of #514: it installs a token or an id without a payee list, holds no ceiling on the price per gas and names no paymaster. It answers for an ended installation's counts and totals, so a rotation off it carries them. Built from `0a6ac8815240323b35ff1c6f38591715095eb7f0`, deployed on 2026-12-19 in transaction [`0x95c3d3471941fbbe0a9bf4d0a6020e54675f39857a6a8d01843f2ac04e0662ed`](https://sepolia.arbiscan.io/tx/0x95c3d3471941fbbe0a9bf4d0a6020e54675f39857a6a8d01843f2ac04e0662ed), replaced on 2026-12-22 |
| `policyInstallV1` | [`0xdaf2F1FE1793A7c551F09dCe6b9731A99c90913b`](https://sepolia.arbiscan.io/address/0xdaf2F1FE1793A7c551F09dCe6b9731A99c90913b) | the install code of `agentPolicyV1`, created in its transaction and replaced with it |
| `p256ValidatorV1` | [`0x9b6f7A83e10F3360af6B34F672c0AC5295f72d63`](https://sepolia.arbiscan.io/address/0x9b6f7A83e10F3360af6B34F672c0AC5295f72d63) | it is from before the rule of #577: it stores the curve's point with x = 0 at install and then reads it as no key. Built from `0a6ac8815240323b35ff1c6f38591715095eb7f0`, deployed on 2026-12-19 in transaction [`0x64846001b8ad4634ed5a975845346e480220e46dfef3034bbb995c97722e9c0d`](https://sepolia.arbiscan.io/tx/0x64846001b8ad4634ed5a975845346e480220e46dfef3034bbb995c97722e9c0d) (block 339123553, 2026-12-19 20:06:09 UTC, 491,672 gas of a limit of 652,355), replaced on 2026-12-24 |
| `p256RecoveryValidatorV1` | [`0xb7a06e6c7B5cC9852578EF89f38d161C31218047`](https://sepolia.arbiscan.io/address/0xb7a06e6c7B5cC9852578EF89f38d161C31218047) | it is from before the rule of #577: it stores the curve's point with x = 0 at install and then reads it as no key. Built from `0a6ac8815240323b35ff1c6f38591715095eb7f0`, deployed on 2026-12-19 in transaction [`0xbde35d659df95b809fccf2c278f1fbc8b6fb7bafd275abb742d80f4f5cd6ff30`](https://sepolia.arbiscan.io/tx/0xbde35d659df95b809fccf2c278f1fbc8b6fb7bafd275abb742d80f4f5cd6ff30) (block 339123562, 2026-12-19 20:06:12 UTC, 484,535 gas of a limit of 642,930), replaced on 2026-12-24 |
| `p256SignerV1` | [`0xd88d25Ca3e042A28893781935756ee90Bc2d2769`](https://sepolia.arbiscan.io/address/0xd88d25Ca3e042A28893781935756ee90Bc2d2769) | it is from before the rule of #577: it stores the curve's point with x = 0 at install and then reads it as no key. Built from `0a6ac8815240323b35ff1c6f38591715095eb7f0`, deployed on 2026-12-19 in transaction [`0xeaa0a84979ca48467e5c66ca234f4f2ad8748e9abc04818ba0fc7d6fb3d18884`](https://sepolia.arbiscan.io/tx/0xeaa0a84979ca48467e5c66ca234f4f2ad8748e9abc04818ba0fc7d6fb3d18884) (block 339123572, 2026-12-19 20:06:14 UTC, 572,081 gas of a limit of 758,547), replaced on 2026-12-24 |

#### The instances of 2026-12-31 that the redeploy of 2027-01-01 replaced

As commit `4f608cd8eeb52f84671d4c1648e93f3a981e44a5` built them, deployed on
2026-12-31 with the contracts of that day that stay, by
`0x52370eE170c0E2767B32687166791973a0dE7966`, each through the CREATE2 deployer,
every transaction successful:

| Contract | Transaction | Block | Time (UTC) | Gas used (limit) |
|---|---|---|---|---|
| `P256RecoveryValidator` | [`0xee377ea51534561457589ee4238e7e6b87f4040087bf6e13a8a945555d67439d`](https://sepolia.arbiscan.io/tx/0xee377ea51534561457589ee4238e7e6b87f4040087bf6e13a8a945555d67439d) | 342794499 | 2026-12-31 11:11:03 | 387,313 (514,536) |
| `PolicyInstall` | [`0x5e84818f8e4c0a8714b605b9a258d6d0155f3e24d02962dde1785c7b958236ed`](https://sepolia.arbiscan.io/tx/0x5e84818f8e4c0a8714b605b9a258d6d0155f3e24d02962dde1785c7b958236ed) | 342794553 | 2026-12-31 11:11:16 | 3,190,237 (4,216,175) |
| `PolicyRecords` | [`0x768d912e3aad76163fa07d1f750c00214e899b29e09a22223dac77640bd217d2`](https://sepolia.arbiscan.io/tx/0x768d912e3aad76163fa07d1f750c00214e899b29e09a22223dac77640bd217d2) | 342794575 | 2026-12-31 11:11:22 | 1,860,627 (2,460,246) |
| `AgentPolicy` | [`0xa90dd92731055fd0278860f58ce614e5ef16ae95effae3ffb6b4d2014fc15549`](https://sepolia.arbiscan.io/tx/0xa90dd92731055fd0278860f58ce614e5ef16ae95effae3ffb6b4d2014fc15549) | 342794586 | 2026-12-31 11:11:25 | 2,922,803 (3,862,992) |
| `SwapRouter02Decoder` | [`0xa9220ed68d6411e93d5b726d07890525e12b0d45f0c7c918a1db1a5a13bfddbb`](https://sepolia.arbiscan.io/tx/0xa9220ed68d6411e93d5b726d07890525e12b0d45f0c7c918a1db1a5a13bfddbb) | 342794618 | 2026-12-31 11:11:33 | 599,850 (795,219) |
| `SeaportBidDecoder` | [`0x38d1cc3e8c6e7f6bd9661104dc201065716c39fb128ed6c7e10bf9b155213422`](https://sepolia.arbiscan.io/tx/0x38d1cc3e8c6e7f6bd9661104dc201065716c39fb128ed6c7e10bf9b155213422) | 342794629 | 2026-12-31 11:11:36 | 1,186,731 (1,570,275) |
| `GatewayIntentDecoder` | [`0x5a752a0c000f0d9be4ab9c2d4c92fcbac9c490810345986c025d11ce3cad4138`](https://sepolia.arbiscan.io/tx/0x5a752a0c000f0d9be4ab9c2d4c92fcbac9c490810345986c025d11ce3cad4138) | 342794639 | 2026-12-31 11:11:38 | 1,014,687 (1,343,067) |
| `VoucherValidator` | [`0xf53cce9609deb623ad4ff1e25b4ec3e6da1a7de2e12756a9dc019dc3ff3930f1`](https://sepolia.arbiscan.io/tx/0xf53cce9609deb623ad4ff1e25b4ec3e6da1a7de2e12756a9dc019dc3ff3930f1) | 342794661 | 2026-12-31 11:11:44 | 986,813 (1,306,256) |

[V] Their code, as read from this chain on 2026-12-31 after its transactions:

| Contract | Runtime code | Its keccak hash |
|---|---|---|
| `AgentPolicy` | 13,170 bytes | `0x4bbb5759e8abb8da14bfc985f01d7f56dab438b6c689e917f5f1135a6a65c3c5` |
| `PolicyInstall` | 14,484 bytes | `0xf4af3c729c41ffa2ba028389302e9f3ca75007b1c295f0a6d639ac76110745a4` |
| `PolicyRecords` | 8,343 bytes | `0x7e06d1644cfbad10c70140ecee01079ba34bc645c3d19d6f8e3a4348b7092a62` |
| `P256RecoveryValidator` | 1,543 bytes | `0x0de082da493fff966ab8227a18f4070bcf0d8a1d0d933fa684d2e29421a7e8f7` |
| `SwapRouter02Decoder` | 2,502 bytes | `0x8900bbdef51e6002c878456b5f05bed95ea7e1d31374f789361dad8fba98e53b` |
| `SeaportBidDecoder` | 4,932 bytes | `0x8e90039870e5a2882508eeabdc264b785af31c1f292819bb4219aada178b350b` |
| `GatewayIntentDecoder` | 4,342 bytes | `0x3eb8d937464199de63048e9170011adbc83688431525b8fbccbe5594c1e08289` |
| `VoucherValidator` | 4,278 bytes | `0xa8d2740ccd890d71de7c665d078b56028eabf73881b0e3cb0e7d27215f8e9ec9` |

What each lacks is in the table above.

#### The instances current until 2026-12-31, as they were deployed and read back

As commit `e43ff74dccabb8be9e9c46a72bed673f30c915d6` built them, every contract at `VERSION` 0.1.0:
`AgentPolicy`, `PolicyRecords`, the three modules that hold keys and
`TimelockedP256RecoveryValidator` deployed from it on 2026-12-24,
`PolicyInstall` and `PolicyViews` on 2026-12-22 from
`fd7833891db5a21163feeb7060dca434ccfb4d82`, the others on 2026-12-19 from
`0a6ac8815240323b35ff1c6f38591715095eb7f0`, each of which builds what it
deployed the same, with `contracts/script/Deploy.s.sol` by
`0x52370eE170c0E2767B32687166791973a0dE7966`, each through the CREATE2 deployer: the
commit and the script of [BNB Smart Chain testnet](#bnb-smart-chain-testnet-chain-97),
which name Uniswap's SwapRouter02 and Circle's Gateway wallet on this
chain. Every contract is at the address and with the code it has on Base
Sepolia, but the three decoders: the bid decoder and the Gateway decoder
are at Base Sepolia's addresses with Seaport's domain separator and
Circle's domain of this chain in their code, and the swap decoder, created
with this chain's router, has an address of its own.

| Contract | Transaction | Block | Time (UTC) | Gas used (limit) |
|---|---|---|---|---|
| `P256Validator` | [`0xb713df0ec1ceb8100d949ed741a1a8239fbbc1ac178b97d819ab216d441de6ad`](https://sepolia.arbiscan.io/tx/0xb713df0ec1ceb8100d949ed741a1a8239fbbc1ac178b97d819ab216d441de6ad) | 340633890 | 2026-12-24 17:14:20 | 494,580 (656,266) |
| `P256RecoveryValidator` | [`0xb4640a513e02a62f499ff258e4405267e97b1c5eaea27dcab45ebf0d255f28b3`](https://sepolia.arbiscan.io/tx/0xb4640a513e02a62f499ff258e4405267e97b1c5eaea27dcab45ebf0d255f28b3) | 340633901 | 2026-12-24 17:14:23 | 487,418 (646,816) |
| `TimelockedP256RecoveryValidator` | [`0xc55a10b75aaa61db99ef0ba8014b8518127002a65d7dc12bdcb1ef881e3d91be`](https://sepolia.arbiscan.io/tx/0xc55a10b75aaa61db99ef0ba8014b8518127002a65d7dc12bdcb1ef881e3d91be) | 340633912 | 2026-12-24 17:14:26 | 907,010 (1,200,976) |
| `P256Signer` | [`0xdd39a1142bc921c9feb861301ce7b3d73bf99f92d32864807914f8423785239c`](https://sepolia.arbiscan.io/tx/0xdd39a1142bc921c9feb861301ce7b3d73bf99f92d32864807914f8423785239c) | 340633923 | 2026-12-24 17:14:29 | 575,033 (762,539) |
| `SafeNonceAssert` | [`0x7b3bc3604b8bc31097802a1110bc9f26051d206af8bad8c04743454d13d19340`](https://sepolia.arbiscan.io/tx/0x7b3bc3604b8bc31097802a1110bc9f26051d206af8bad8c04743454d13d19340) | 339123580 | 2026-12-19 20:06:17 | 146,508 (193,489) |
| `SafeShapes` | [`0x2f3d4af47ac2083a7fcbedc4cf97991844913e27dd4efb1807ace624da3fb2b5`](https://sepolia.arbiscan.io/tx/0x2f3d4af47ac2083a7fcbedc4cf97991844913e27dd4efb1807ace624da3fb2b5) | 339123589 | 2026-12-19 20:06:20 | 669,582 (887,309) |
| `PolicyInstall` | [`0xe26a7b240f8c55a4b40f0c7f9ce589af8113682b41adfbc534c54da90704eb91`](https://sepolia.arbiscan.io/tx/0xe26a7b240f8c55a4b40f0c7f9ce589af8113682b41adfbc534c54da90704eb91) | 339985852 | 2026-12-22 16:34:56 | 4,259,180 (5,627,878) |
| `PolicyViews` | [`0x8a053ad159a8c152b59df5c5551459a7ab56807dc07d762bc6491bdcb68152a3`](https://sepolia.arbiscan.io/tx/0x8a053ad159a8c152b59df5c5551459a7ab56807dc07d762bc6491bdcb68152a3) | 339985863 | 2026-12-22 16:34:58 | 1,241,153 (1,642,153) |
| `PolicyRecords` | [`0xc7cdccf350afaf39c08366d0183b9c5d9bea3c1b49702ee1b10937047ba5d1b4`](https://sepolia.arbiscan.io/tx/0xc7cdccf350afaf39c08366d0183b9c5d9bea3c1b49702ee1b10937047ba5d1b4) | 340633932 | 2026-12-24 17:14:31 | 1,555,417 (2,057,341) |
| `AgentPolicy` | [`0x508106af5b8617bef7d62f3f0ddfc1fa2396cdb28448e6095156d93c1b14c37f`](https://sepolia.arbiscan.io/tx/0x508106af5b8617bef7d62f3f0ddfc1fa2396cdb28448e6095156d93c1b14c37f) | 340633942 | 2026-12-24 17:14:34 | 3,449,664 (4,559,142) |
| `DemoCounter` | [`0x168c54351d2bc05bb837965be8f37609e4dc1350e87a70444fad4038c06a4164`](https://sepolia.arbiscan.io/tx/0x168c54351d2bc05bb837965be8f37609e4dc1350e87a70444fad4038c06a4164) | 339123607 | 2026-12-19 20:06:26 | 130,638 (171,260) |
| `WhitelistPaymaster` | [`0x39e2161b47b0ce279f7115131b6e2825597264d1947c06e12b855a1b9f0344d2`](https://sepolia.arbiscan.io/tx/0x39e2161b47b0ce279f7115131b6e2825597264d1947c06e12b855a1b9f0344d2) | 339123616 | 2026-12-19 20:06:28 | 745,575 (987,669) |
| `SwapRouter02Decoder` | [`0xdbdfa329b336ccd238285f49759813891c06190c5607b1869412de6694804e73`](https://sepolia.arbiscan.io/tx/0xdbdfa329b336ccd238285f49759813891c06190c5607b1869412de6694804e73) | 339123624 | 2026-12-19 20:06:31 | 738,547 (978,387) |
| `SeaportBidDecoder` | [`0xa9197b2fcf95ae1276a09b34d11351e4aabcf9b57e8cd43daf4c89001d24c47c`](https://sepolia.arbiscan.io/tx/0xa9197b2fcf95ae1276a09b34d11351e4aabcf9b57e8cd43daf4c89001d24c47c) | 339123632 | 2026-12-19 20:06:34 | 1,472,159 (1,947,221) |
| `GatewayIntentDecoder` | [`0x81d80a282c1c8fad107081a634733bb49f66c73da805ab173f0d5ec6e3aa39a5`](https://sepolia.arbiscan.io/tx/0x81d80a282c1c8fad107081a634733bb49f66c73da805ab173f0d5ec6e3aa39a5) | 339123642 | 2026-12-19 20:06:36 | 1,257,806 (1,664,139) |

[V] **The policy, its parts and the modules that hold keys,** read from the
chain on 2026-12-24: the addresses, the code and the hashes given for Base
Sepolia, and the transactions as the table gives them; those of
`PolicyInstall` and `PolicyViews` were read on 2026-12-22.

[V] **The other contracts read back** from the chain on 2026-12-19, after 20:20 UTC, through two
nodes, `https://sepolia-rollup.arbitrum.io/rpc` and
`https://arbitrum-sepolia-rpc.publicnode.com`, which answered alike, as on
BNB Smart Chain testnet: each receipt successful, from the gas wallet to
the CREATE2 deployer, in the block, at the time and with the gas the table
gives (none of it charged for the parent chain's data: `gasUsedForL1` 0),
under the limit the script took from the chain's estimate; each contract's
code the build's byte for byte outside its immutable slots, `VERSION()`
0.1.0, Base Sepolia's code hashes of that day for the nine at its
addresses, and the same answers from the policy and the paymaster. The three decoders:

| Decoder | Code | What it answers |
|---|---|---|
| `SwapRouter02Decoder` | 3,139 bytes, `0x68dd876aa1933de6e4e04ea5521566adfc82cd63f0307b23d9a20c0fde20fb02` | `venue()` and `spender()`: Uniswap's SwapRouter02 `0x101F443B4d1b059569D643917553c771E1b9663E` |
| `SeaportBidDecoder` | 6,215 bytes, `0xe3ca11d676fd30c436b5e9e1aef2ce6bcc0dcbca93ba0ace2da30286d33dfed5` | `venue()` Seaport 1.6; `spender()` OpenSea's conduit; `conduitKey()` `0x0000007b02230091a7ed01230072f7006a004d60a8d4e71d599b8104250f0000`; `domainSeparator()` Seaport's on this chain, `0xb26ee2e94f42c9d68dc0329f48087381dd04a5e04adfdb32d9d81c01fc208afa` (its `information()`) |
| `GatewayIntentDecoder` | 5,463 bytes, `0x5f80091121e6d6d26b3e567f89870ea3a509fc38ea8f4b15a9d374f9265a3484` | `venue()` and `spender()`: Circle's Gateway wallet `0x0077777d7EBA4688BDeF3E311b846F25870A19B9`; `domain()` 3, the wallet's; `MAX_LIFE()` 3600; `DOMAIN_SEPARATOR()` Gateway's, `0x23a37920eca61226c76d13c4462857a362147e4b18da665dba894fa297ae4f34`, as on Base Sepolia and Arc testnet |

Each hash is the one a rehearsal on a fork of this chain had that day and
the one the phone's build names from core 0.3.20 on. No source was
submitted to the explorer with these contracts, and whether it shows one
was not checked. The P-256 precompile answers RIP-7212's test vector at
`0x0000000000000000000000000000000000000100` [V `eth_call` through both
nodes].

### Contracts of others that the account uses

| Contract | Address |
|---|---|
| EntryPoint v0.7 | [`0x0000000071727De22E5E9d8BAf0edAc6f37da032`](https://sepolia.arbiscan.io/address/0x0000000071727De22E5E9d8BAf0edAc6f37da032) |
| Kernel v3.3 | [`0xd6CEDDe84be40893d153Be9d467CD6aD37875b28`](https://sepolia.arbiscan.io/address/0xd6CEDDe84be40893d153Be9d467CD6aD37875b28) |
| Kernel's factory | [`0x2577507b78c2008Ff367261CB6285d44ba5eF2E9`](https://sepolia.arbiscan.io/address/0x2577507b78c2008Ff367261CB6285d44ba5eF2E9) |
| The staked factory ZeroDev put in front of it, `kernelFactoryStaker` in the file | [`0xd703aaE79538628d27099B8c4f621bE4CCd142d5`](https://sepolia.arbiscan.io/address/0xd703aaE79538628d27099B8c4f621bE4CCd142d5) |
| Uniswap's SwapRouter02: the venue and the spender of the swap decoder | [`0x101F443B4d1b059569D643917553c771E1b9663E`](https://sepolia.arbiscan.io/address/0x101F443B4d1b059569D643917553c771E1b9663E) |
| Seaport 1.6: the venue of a bid | [`0x0000000000000068F116a894984e2DB1123eB395`](https://sepolia.arbiscan.io/address/0x0000000000000068F116a894984e2DB1123eB395) |
| The conduit a bid's tokens are taken by (OpenSea's) | [`0x1E0049783F008A0085193E00003D00cd54003c71`](https://sepolia.arbiscan.io/address/0x1E0049783F008A0085193E00003D00cd54003c71) |
| Circle's USDC | [`0x75faf114eafb1BDbe2F0316DF893fd58CE46AA4d`](https://sepolia.arbiscan.io/address/0x75faf114eafb1BDbe2F0316DF893fd58CE46AA4d) |
| Circle's Gateway wallet: the venue and the spender of its decoder | [`0x0077777d7EBA4688BDeF3E311b846F25870A19B9`](https://sepolia.arbiscan.io/address/0x0077777d7EBA4688BDeF3E311b846F25870A19B9) |
| Circle's Gateway minter: where the agent mints what Circle attested (`gatewayMint`) | [`0x0022222ABE238Cc2C7Bb1f21003F0a260052475B`](https://sepolia.arbiscan.io/address/0x0022222ABE238Cc2C7Bb1f21003F0a260052475B) |
| CCTP's `TokenMessengerV2` | [`0x8FE6B999Dc680CcFDD5Bf7EB0974218be2542DAA`](https://sepolia.arbiscan.io/address/0x8FE6B999Dc680CcFDD5Bf7EB0974218be2542DAA) |
| Circle's paymaster for EntryPoint v0.7 | [`0x31BE08D380A21fc740883c0BC434FcFc88740b58`](https://sepolia.arbiscan.io/address/0x31BE08D380A21fc740883c0BC434FcFc88740b58) |
| Aave V3's pool | [`0xBfC91D59fdAA134A4ED45f7B584cAf96D7792Eff`](https://sepolia.arbiscan.io/address/0xBfC91D59fdAA134A4ED45f7B584cAf96D7792Eff) |
| The escrow of x402's payment channels (`batch-settlement`): the venue of their decoder | [`0x4020074e9dF2ce1deE5A9C1b5c3f541D02a10003`](https://sepolia.arbiscan.io/address/0x4020074e9dF2ce1deE5A9C1b5c3f541D02a10003) |
| Its collector, which brings a deposit in: that decoder's spender | [`0x4020806089470a89826cB9fB1f4059150b550004`](https://sepolia.arbiscan.io/address/0x4020806089470a89826cB9fB1f4059150b550004) |

[V, read through both nodes on 2026-12-19] The EntryPoint, Kernel and its
factory have code here. ZeroDev's staker approves Kernel's factory and is
**staked**: `getDepositInfo` answers no deposit, staked,
100000000000000000 wei (0.1 ETH), 86400 s and no withdrawal pending; its
owner is `0x9775137314fE595c943712B0b336327dfa80aE8A`. Uniswap's router
answers `factory()` with `0x248AB79Bbb9bC29bB72f7Cd42F17e054Fc40188e`.
Circle's USDC answers `symbol()` "USDC", `name()` "USD Coin", `version()`
"2", 6 decimals and `DOMAIN_SEPARATOR()`
`0x85944e1292d007732838d6eadfa67589b78ffcededbd4df60488d0af251308bb`, which
the phone's build holds: an x402 signature here names the token as "USD
Coin", not "USDC" as on the other chains. Gateway's wallet and minter each
answer `domain()` 3, and so does CCTP's transmitter (`localDomain()` of
the messenger's `localMessageTransmitter()`). Circle's paymaster answers
`token()` with that USDC and `entryPoint()` with the EntryPoint. Aave's
pool answers `ADDRESSES_PROVIDER()` with
`0xB25a5D144626a0D488e52AE717A051a2E9997076` and `POOL_REVISION()` 3.

**What this does not show.** No bid and no Gateway transfer have been
made on this chain, and no bundler was asked to accept an operation here:
the first account was created through ZeroDev's staker on 2026-12-20 by
the CLI's own `handleOps` from the gas wallet, which asks for no stake, and
its swap's gas was paid through Circle's paymaster the same way
([the first run](#arbitrum-sepolia-chain-421614)).
