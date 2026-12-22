# The hybrid experiment's deployments

Where the experiment's modules are deployed on a test network, one file per
chain, written by [`script/DeployHybrid.s.sol`](../script/DeployHybrid.s.sol):
the owner's and the recovery's validators over ML-DSA-65
(`hybridValidatorMlDsa65`, `hybridRecoveryValidatorMlDsa65`), the agent's
signer over the hash-based scheme (`hybridSignerLeanSphincs`), the two checks
and the ML-DSA-65 verifier. Since 2026-12-12 the script also deploys the
agent's signer over ML-DSA-65 (`hybridSignerMlDsa65`), the default for the
agent's second key; on a network deployed before,
[`script/AddAgentSignerMlDsa65.s.sol`](../script/AddAgentSignerMlDsa65.s.sol)
deploys that one signer over the check already there and adds it to the
file. Done on Base Sepolia and Arc testnet on 2026-12-13
([below](#the-agents-signer-over-ml-dsa-65-2026-12-13)).

On Arc alone, [`script/DeploySlhDsaArc.s.sol`](../script/DeploySlhDsaArc.s.sol)
deploys the modules over SLH-DSA, which Arc's own precompile verifies:
`SlhDsaArcCheck` and the owner's validator, the recovery's validator and the
agent's signer over it. It adds them to the file as `slhDsaArcCheck`,
`hybridValidatorSlhDsaArc`, `hybridRecoveryValidatorSlhDsaArc` and
`hybridSignerSlhDsaArc`, and changes nothing else in it. It runs under Arc
Foundry (`arc-forge script --network arc`); a standard forge's EVM has no
such precompile, and there the script stops before it deploys anything
`[V test/DeploySlhDsaArc.t.sol; a dry run over Arc testnet's RPC on
2026-12-15 under each]`. Deployed on Arc testnet on 2026-12-15
([below](#slh-dsa-on-arc-testnet-2026-12-15)).

On BSC testnet alone, [`script/DeployBscPq.s.sol`](../script/DeployBscPq.s.sol)
deploys the modules over BNB Smart Chain's post-quantum precompiles
(BEP-736): two `BscPqCheck`s, for ML-DSA-65 and for SLH-DSA, and over the
ML-DSA-65 one the owner's and the recovery's validators and the agent's
signer, in a record of its own, [`97.json`](97.json). Deployed on BSC
testnet on 2026-12-21 ([below](#bsc-testnet-97-2026-12-21)).

**An experiment's deployment, not the product's.** No regular build of a tool
installs these modules: only the CLI's `hybrid-experimental` build reads
them, from a deployments file that names them. They are not audited, and the
project's own deployments (`contracts/deployments/`) do not list them.

## Base Sepolia (84532), 2026-12-06

Deployed by `script/DeployHybrid.s.sol` from commit
`e3beb3ff3d202e68edea73bc593bfc529c638f15`, from the project's gas wallet
`0x52370eE170c0E2767B32687166791973a0dE7966`, in blocks 68362548 to 68362574
(2026-12-06, from 21:59:38 UTC). Record: [`84532.json`](84532.json).

| Contract | Address | Transaction | Runtime code hash on chain |
|---|---|---|---|
| ML-DSA-65 verifier | [`0x342f7bf72d0449010351a1314CA858EC074F9B4F`](https://sepolia.basescan.org/address/0x342f7bf72d0449010351a1314CA858EC074F9B4F) | [`0x23a4fcd4c428ebcd8ce517f72ca91ba6abed52c9dd9d6ef3f2a83bad2481ae63`](https://sepolia.basescan.org/tx/0x23a4fcd4c428ebcd8ce517f72ca91ba6abed52c9dd9d6ef3f2a83bad2481ae63) | `0x09e363e311b1564a9d96d288992b9c6e80e17b89dea8665e47f4fa9764fbe802` |
| `MlDsa65Check` | [`0x79A469c291cF7867eba1882e9F05E84A14dC378F`](https://sepolia.basescan.org/address/0x79A469c291cF7867eba1882e9F05E84A14dC378F) | [`0x36dc9b3d42c3f98cd1bc66025b8f686ec8b2c5453111201bd224092b906a1807`](https://sepolia.basescan.org/tx/0x36dc9b3d42c3f98cd1bc66025b8f686ec8b2c5453111201bd224092b906a1807) | `0x4ed7d0f6b974f5a11a08964c0cf1193f5d42ac5f808da014845e926657f27dbd` |
| `LeanSphincsCheck` | [`0x42362B08f7D588ee6F9132C38520cb2ed2eD69B9`](https://sepolia.basescan.org/address/0x42362B08f7D588ee6F9132C38520cb2ed2eD69B9) | [`0x8e9c4e20b2b4e86840c244584f660e7e07990561b8903af425100a899315ef19`](https://sepolia.basescan.org/tx/0x8e9c4e20b2b4e86840c244584f660e7e07990561b8903af425100a899315ef19) | `0xa860cf7c49b80e445b3a3c7db9c04008b3b7e1cfac6b3d6487d8581ffc92f20e` |
| `HybridValidator` (the owner) | [`0xD7Dd95c9EF697e06B0f69B2480fBacAb281D45b8`](https://sepolia.basescan.org/address/0xD7Dd95c9EF697e06B0f69B2480fBacAb281D45b8) | [`0xc07b59110052556259df734bc5c466d033a3b1bb70c445ceba8e6790c84da41e`](https://sepolia.basescan.org/tx/0xc07b59110052556259df734bc5c466d033a3b1bb70c445ceba8e6790c84da41e) | `0xc131b4ee495d208310f7668da2d8ae7b635e15a3fd42a98075484577b92ba907` |
| `HybridRecoveryValidator` | [`0x1588c4dAC29B84Db02461027D4c517D7FFF581B0`](https://sepolia.basescan.org/address/0x1588c4dAC29B84Db02461027D4c517D7FFF581B0) | [`0xdf8b91e2abd2cbae09d1d15332824b27fe16d5ecbbc2d72d5623fe6f3711ba5a`](https://sepolia.basescan.org/tx/0xdf8b91e2abd2cbae09d1d15332824b27fe16d5ecbbc2d72d5623fe6f3711ba5a) | `0xd90e2e72ab26beb397d2ecaeef8707fcdc02fabcf73ab657d043555b32ab1f26` |
| `HybridSigner` (the agent) | [`0xDd1ce1C1Da8B7bef935c1610626753738A9C0065`](https://sepolia.basescan.org/address/0xDd1ce1C1Da8B7bef935c1610626753738A9C0065) | [`0x270906bfe31bf3250a5b614131a65ae6cd243b0cfbd73ad185092d6bf347f26e`](https://sepolia.basescan.org/tx/0x270906bfe31bf3250a5b614131a65ae6cd243b0cfbd73ad185092d6bf347f26e) | `0xaf783fef3237c9bc35aeba0b4a07f14b9fabf7a502cdaa514937e18b54c05d0d` |

**The verifier is someone else's bytecode, unaudited, on a public network
under this project's name.** It is the file `MlDsaOpt/65/opt.hex` of
`eth-act/ml-dsa-fv` at commit `2483b01eba979610fc845ce617af61fb5df93401`
(Apache-2.0; [`third_party/SOURCES`](../third_party/SOURCES)), deployed as
it is. Its authors report a formal proof of it, which we have not checked.
Anyone can hold it to the file: the runtime code hash on chain,
`0x09e363e311b1564a9d96d288992b9c6e80e17b89dea8665e47f4fa9764fbe802`, is the
`keccak256` of the file's bytes `[V 2026-12-06]`.

What was checked on chain `[V 2026-12-06, over https://sepolia.base.org]`:

- every address holds code, and every transaction succeeded;
- `MlDsa65Check.VERIFIER()` is the verifier; `SECOND()` of the owner's and
  the recovery's validators is `MlDsa65Check`, and of the agent's signer
  `LeanSphincsCheck`;
- `MlDsa65Check.verify` accepts the hardware key store's ML-DSA-65
  signature of `test/vectors/mldsa65-device`, and refuses it for another
  message; `LeanSphincsCheck.verify` accepts the hash-based signature made
  outside the EVM (`test/vectors/leansphincs`), and refuses it for another
  message.

One account uses them: the live run below.

## The live run on Base Sepolia, 2026-12-07

An account created as the project creates accounts today was moved to pairs
with the modules above, and its agent then acted with its pair, from
09:10:14 to 09:10:57 UTC (blocks 68563726 to 68563942). The steps are the
CLI's ([`../README.md`](../README.md#the-owners-side-the-account-moved-to-pairs)),
in a build of `master` at `070f79b27ec2dc788a726d7b0d8da580926fa0b4` with
the features `secure-enclave,hybrid-experimental` and no software keys.
Each operation went to the EntryPoint in a transaction of the project's gas
wallet `0x52370eE170c0E2767B32687166791973a0dE7966`, with no bundler.

- **The account:** [`0x14De5c86ce42CfAC810A8DcBC3ac57a2717190d3`](https://sepolia.basescan.org/address/0x14De5c86ce42CfAC810A8DcBC3ac57a2717190d3).
- **Its keys, all in one Secure Enclave** `[V 2026-12-07: run on an Apple
  M1, macOS 27.2.1]`: the P-256 owner, agent and recovery keys; the owner's
  and the recovery's ML-DSA-65 keys, which never leave it; and the agent's
  hash-based seed, sealed to it and opened for each signature.

| Step | Signed by | Transaction | Gas of the transaction | Gas of the operation |
|---|---|---|---|---|
| the account funded with 0.01 of the chain's gas token | the gas wallet | [`0xadda44777b91bfbdfb62f9863a17e87d5c2a33ae2a78fab04bf294f051e64452`](https://sepolia.basescan.org/tx/0xadda44777b91bfbdfb62f9863a17e87d5c2a33ae2a78fab04bf294f051e64452) | 21,000 | |
| `demo`: the account created by the agent's first operation, as today | the agent's P-256 key | [`0xc59431c420f399226a5a45f51903105b420e635f5726f3a921bb858636eb6265`](https://sepolia.basescan.org/tx/0xc59431c420f399226a5a45f51903105b420e635f5726f3a921bb858636eb6265) | 699,547 | 770,588 |
| `owner add-recovery`: the P-256 recovery, as an account has it today | the owner's P-256 key | [`0xc351c70a27d4858869bf9e1843080789a175adf885992e20dc15961ead080ce6`](https://sepolia.basescan.org/tx/0xc351c70a27d4858869bf9e1843080789a175adf885992e20dc15961ead080ce6) | 247,441 | 303,603 |
| `owner hybrid`: the owner's and the recovery key moved to pairs, each pair's install proof checked by ML-DSA-65 | the owner's P-256 key, alone for the last time | [`0xcbeea867c3e67adec6bf79415a4ec58ba698f4c2a854881f74681812a6b087ac`](https://sepolia.basescan.org/tx/0xcbeea867c3e67adec6bf79415a4ec58ba698f4c2a854881f74681812a6b087ac) | 7,592,240 | 7,766,986 |
| `permission rotate`: the agent moved to its pair, the mandate's spent amounts carried over | the owner's pair: P-256 and ML-DSA-65 | [`0x1a8ee46a711f179af00fe0d6617579e884dc60170185e042898114ecff2fd722`](https://sepolia.basescan.org/tx/0x1a8ee46a711f179af00fe0d6617579e884dc60170185e042898114ecff2fd722) | 4,392,882 | 4,293,157 |
| `demo`: the counter from 11 to 12, under the mandate | the agent's pair: P-256 and the hash-based scheme | [`0x25e5f79ab715c5adacffbb1b405f1694e24b76dfcb72c35b0fcd8e6294fbccfe`](https://sepolia.basescan.org/tx/0x25e5f79ab715c5adacffbb1b405f1694e24b76dfcb72c35b0fcd8e6294fbccfe) | 489,556 | 433,105 |

The gas of the operation is the `actualGasUsed` of its `UserOperationEvent`.

What was checked on chain `[V 2026-12-07, over https://sepolia.base.org]`:

- every transaction succeeded and was sent by the gas wallet, and each
  operation's `UserOperationEvent` says it succeeded;
- the account's root is `HybridValidator`
  `0xD7Dd95c9EF697e06B0f69B2480fBacAb281D45b8`, and the demo counter reads
  12;
- `permission show`: the agent's P-256 key and its second key's hash,
  `0xf0ba3a96c9e0bcd2b7a66e0c17dc328fab0de50f9c975a8978f8d7289a75b583`, are
  the config's on chain, and so are the mandate's terms.

**What one second check costs here**, estimated over the deployed checks
with the signatures of the record above `[V 2026-12-07, cast estimate over
https://sepolia.base.org]`:

| | ML-DSA-65 | the hash-based scheme |
|---|---|---|
| `verify`, estimated as a transaction | 3,654,562 gas | 337,677 gas |
| of it, the key and the signature in calldata (5,444 and 7,940 bytes) | about 85,000 gas | about 125,100 gas |
| of it, the check itself, after the 21,000 of any transaction | about 3,548,600 gas | about 191,500 gas |

In an operation the signature's bytes are paid in the bundler's
transaction. A message signed under a pair, an order or an x402
authorization, is checked by another party, which pays both parts.

Not in this run: a bundler; the way back and the recovery's own
operations, tested on a local chain only; and the `owner status` that reads
pairs, which came after this build (#354), so that it printed the root pair
as not readable here: the root's address on chain stands in for it.

### Through a public bundler, the same day

An agent's operation of the same account, signed by its pair, was sent to
Pimlico's bundler for Base Sepolia instead of the gas wallet's
`handleOps`, and included `[V 2026-12-07, over https://sepolia.base.org]`:
transaction [`0x30e8546ae9deaa920a2e789c87a07a47a70ed16d2cda7495678a98f3473efb39`](https://sepolia.basescan.org/tx/0x30e8546ae9deaa920a2e789c87a07a47a70ed16d2cda7495678a98f3473efb39), block 68581521 at 10:09:33 UTC, sent by the
bundler's own address `0x433776374d31ad80faf3631a0df5956755b828f9`, the
operation's `UserOperationEvent` a success with 490,089 gas, the counter
from 12 to 13.

The first attempt was refused with `AA23`: the account's validation ran out
of gas in the bundler's simulation. The cause was the CLI's: it estimates
with a placeholder signature, a pair's placeholder fails its P-256 half,
so the bundler's figure (180,238 gas) left the second check out, and the
CLI took that figure plus 20% as the limit. Fixed in the CLI: for a pair,
its own figure, which holds the second check's gas, is the floor. The
operation that went through was sent by a build of `master` at
`3f215d1d62f05ed7747261e9c8df31c792386943` with that fix, commit
`d0d283e16a277b101fd689240c799adeb9c2a569`.

An owner's operation went the same way the same day, its ML-DSA-65 check
about 4.5 million gas of validation: an operation of the owner's pair that
changes no rights (the demo counter from 13 to 14, through the root path),
delivered by Pimlico and included `[V 2026-12-07]`: transaction
[`0x2ea4cbc1171228d8b08c71561e92b1bbbe86c8ac83fe9764bfd5dab335cb65e2`](https://sepolia.basescan.org/tx/0x2ea4cbc1171228d8b08c71561e92b1bbbe86c8ac83fe9764bfd5dab335cb65e2),
block 68586388 at 10:25:46 UTC, sent by the bundler's address
`0x4337ee1378d86aef8f8572275df3af8f9425dcb7`, the operation a success with
3,708,631 gas. The bundler's own estimate for the placeholder was 111,024;
the CLI sent 4,500,000, its own figure for a pair over ML-DSA-65, and the
bundler took it. Other bundlers' limits were not tried.

### The events scan over the public RPC, 2026-12-07

`owner hybrid` and `owner hybrid --as-recovery` read an account's validators, grants,
executors and fallback handlers from its `ModuleInstalled` and
`SelectorSet` events (#378, #381), and refuse when the account's first
install, the root's at creation, is not in the logs of the block it was
created in (#382). The scan was replayed for the account above over
`https://sepolia.base.org`, read-only, by a script that makes the CLI's
calls in the CLI's order: the first block by a binary search on
`eth_getCode`, then `eth_getLogs` from it to the latest block in chunks of
10,000 blocks, each refused chunk halved, down to 50. Nothing was signed or
sent `[V 2026-12-07, 20:48 to 20:56 UTC, over https://sepolia.base.org,
latest block 68773093, 1,384 requests]`:

- **Out of its range, an error, not an empty list.** `eth_getLogs` over
  401 blocks is answered with HTTP 413 and the JSON-RPC error `-32614`,
  "eth_getLogs is limited to a 200 range"; a range of 200 blocks is
  answered (no logs there, no error). A range past the head is answered with the error
  `-32602`, "block range extends beyond current head block". The CLI
  halves a refused chunk and goes on; it never takes an error for "no
  logs".
- **The first block found is the account's creation block.** The search
  gives block 68563747, the block of the account's creation transaction
  `0xc59431c420f399226a5a45f51903105b420e635f5726f3a921bb858636eb6265`
  in the record above. Every `eth_getCode` at an earlier block was answered.
- **The scan has every install event of the record.** Twelve logs, read in
  chunks of 156 blocks after six refused ones; the twelve
  `ModuleInstalled` and `SelectorSet` logs of the account in the receipts
  of the record's four operations (the creation, `owner add-recovery`,
  `owner hybrid`, `permission rotate`) are all among them, and the scan
  has no other. The first is the root's install in block 68563747:
  `ModuleInstalled(1, 0x9b6f7A83e10F3360af6B34F672c0AC5295f72d63)`,
  `P256Validator`, so the command's check of the first install passes for
  this account.

| Block | Event | Module or selector |
|---|---|---|
| 68563747 | `ModuleInstalled` type 1 | `P256Validator` `0x9b6f7A83e10F3360af6B34F672c0AC5295f72d63`, the root at creation |
| 68563747 | `ModuleInstalled` types 5 and 6 | `AgentPolicy` `0xA093527dD217A4BA397D611F3c3F161358fEEC9c`, `P256Signer` `0xd88d25Ca3e042A28893781935756ee90Bc2d2769`: the agent's permission |
| 68563747 | `SelectorSet` | `execute` (`0xe9ae5c53`) granted to the agent's permission |
| 68563832 | `ModuleInstalled` type 1, `SelectorSet` | `P256RecoveryValidator` `0xb7a06e6c7B5cC9852578EF89f38d161C31218047`, granted `changeRootValidator` (`0x52141cd9`) |
| 68563859 | `ModuleInstalled` type 1, `SelectorSet` | `HybridRecoveryValidator` `0x1588c4dAC29B84Db02461027D4c517D7FFF581B0`, granted `changeRootValidator` |
| 68563859 | `ModuleInstalled` type 1 | `HybridValidator` `0xD7Dd95c9EF697e06B0f69B2480fBacAb281D45b8` |
| 68563904 | `ModuleInstalled` types 5 and 6, `SelectorSet` | `AgentPolicy`, `HybridSigner` `0xDd1ce1C1Da8B7bef935c1610626753738A9C0065`, `execute` granted: the agent's pair |

The events show no executor and no fallback handler (no `ModuleInstalled`
of type 2 or 3). What this does not show: whether this RPC answers a pruned range with no logs.
It served the whole range asked here; an RPC that cuts the history and
says nothing is the case the first-install check refuses
(`owner_hybrid_takes_off_what_the_accounts_events_show`, on a local chain).

## Arc testnet (5042002), 2026-12-07

Deployed by the same script from the same commit,
`e3beb3ff3d202e68edea73bc593bfc529c638f15`, from the gas wallet
`0x52370eE170c0E2767B32687166791973a0dE7966`, in blocks 76063725 to
76063740 (2026-12-07, from 10:23:16 UTC), gas paid in USDC, Arc's gas
token. Record: [`5042002.json`](5042002.json).

| Contract | Address | Transaction | Runtime code hash on chain |
|---|---|---|---|
| ML-DSA-65 verifier | [`0x0A99582559fd1a13F1910687Dd102cF4C50a6EEE`](https://explorer.testnet.arc.io/address/0x0A99582559fd1a13F1910687Dd102cF4C50a6EEE) | [`0x81fc6de9f983ce448f03f0ead240f70733b848b28e09b046c0f7dfc18dd8b925`](https://explorer.testnet.arc.io/tx/0x81fc6de9f983ce448f03f0ead240f70733b848b28e09b046c0f7dfc18dd8b925) | `0x09e363e311b1564a9d96d288992b9c6e80e17b89dea8665e47f4fa9764fbe802` |
| `MlDsa65Check` | [`0x118173028162C1b7c6Bf8488bd5dA2abd7c30F9D`](https://explorer.testnet.arc.io/address/0x118173028162C1b7c6Bf8488bd5dA2abd7c30F9D) | [`0x33f73659151a01c0474d88432c16e7127c3c9572f50e4590767abbeba67e3c0f`](https://explorer.testnet.arc.io/tx/0x33f73659151a01c0474d88432c16e7127c3c9572f50e4590767abbeba67e3c0f) | `0xac14981a6ba21cf7871c71070aff2a81a2df6c6ca85c4a7e9492f35723247aa8` |
| `LeanSphincsCheck` | [`0x131b5551c81e9B3E89E9ACE30A5B3D45144E3e42`](https://explorer.testnet.arc.io/address/0x131b5551c81e9B3E89E9ACE30A5B3D45144E3e42) | [`0x443c8ee3420076fda14bd442f4272bb412b10d15688a9ebc901e55ca1a7a29c5`](https://explorer.testnet.arc.io/tx/0x443c8ee3420076fda14bd442f4272bb412b10d15688a9ebc901e55ca1a7a29c5) | `0xa860cf7c49b80e445b3a3c7db9c04008b3b7e1cfac6b3d6487d8581ffc92f20e` |
| `HybridValidator` (the owner) | [`0xE16adc7777B7C2a0d35033bd3504C028AB28EE8b`](https://explorer.testnet.arc.io/address/0xE16adc7777B7C2a0d35033bd3504C028AB28EE8b) | [`0x1846994642f965905378845508fe5dd27d2eabf3a46582e309b212bbfc30371c`](https://explorer.testnet.arc.io/tx/0x1846994642f965905378845508fe5dd27d2eabf3a46582e309b212bbfc30371c) | `0x0a3217190296e3b418fc2b73c48535e5a71acd44a10aa379677652d042c8d400` |
| `HybridRecoveryValidator` | [`0xab217B10Fb8800Aa709fEECa19341eDF41853018`](https://explorer.testnet.arc.io/address/0xab217B10Fb8800Aa709fEECa19341eDF41853018) | [`0x3e77c7a730f778bef906f8aade6ae3bcfa588fa1a6d1164d3f7674ff36f3d1d3`](https://explorer.testnet.arc.io/tx/0x3e77c7a730f778bef906f8aade6ae3bcfa588fa1a6d1164d3f7674ff36f3d1d3) | `0xd49afc91fbb3511cc496f5596d6c3dbfd8c2a572d2b4e9032a4ab84fd03340f7` |
| `HybridSigner` (the agent) | [`0x5FBdd09E1eF1dcF051640Ce88B08B067E235e234`](https://explorer.testnet.arc.io/address/0x5FBdd09E1eF1dcF051640Ce88B08B067E235e234) | [`0xeb56fae868759d82055e4b376da8b924209003733057898f449ad70fadd1d867`](https://explorer.testnet.arc.io/tx/0xeb56fae868759d82055e4b376da8b924209003733057898f449ad70fadd1d867) | `0xdac6ded7474e519f1e6b9b11b4466d8ff79bf7a1af928330ca5d3c6347070dda` |

The verifier's code hash is the file's, as on Base Sepolia. The modules'
hashes differ from Base Sepolia's: each holds its check's address in its
code, and the checks are at other addresses here. What was checked on chain
`[V 2026-12-07, over https://arc-testnet.drpc.org]`: every transaction
succeeded; the wiring is as on Base Sepolia; and on Arc's EVM
`MlDsa65Check.verify` accepts the hardware key store's ML-DSA-65 signature
of `test/vectors/mldsa65-device` and `LeanSphincsCheck.verify` the
hash-based one, each refusing it for another message, at the same gas as
on Base Sepolia (3,654,562 and 337,677, estimated as transactions).

## The live run on Arc testnet, 2026-12-07

The same steps as on Base Sepolia, from 10:23 to 10:25 UTC, with the same
keys in the same Secure Enclave `[V 2026-12-07: run on an Apple M1, macOS
27.2.1]`, and a mandate of USDC payments to one listed payee, with Arc's
native USDC counted in the same budget (`nativeFace`). The account's
address differs from the Base Sepolia run's, since an account's address
also depends on the mandate it is created with. The CLI was a build of
`d0d283e16a277b101fd689240c799adeb9c2a569` (the fix of #360) with
`secure-enclave,hybrid-experimental`; each operation went to the
EntryPoint from the gas wallet, the account paying its gas in USDC.

- **The account:** [`0xAB002fbec211F6D91a51Dc5C296908E9c97CB167`](https://explorer.testnet.arc.io/address/0xAB002fbec211F6D91a51Dc5C296908E9c97CB167).

| Step | Signed by | Transaction | Gas of the transaction | Gas of the operation |
|---|---|---|---|---|
| the account funded with 3 USDC | the gas wallet | [`0xa3ea7a033c6eeabb00933660a4b9620781894529d146092c3ce589cab7f6b899`](https://explorer.testnet.arc.io/tx/0xa3ea7a033c6eeabb00933660a4b9620781894529d146092c3ce589cab7f6b899) | 21,000 | |
| `demo`: the account created by the agent's first operation, as today | the agent's P-256 key | [`0x7ad24db6ee3c3a69e73ea104e01da143b6c80a34839919c0201999bffdab4a3a`](https://explorer.testnet.arc.io/tx/0x7ad24db6ee3c3a69e73ea104e01da143b6c80a34839919c0201999bffdab4a3a) | 871,139 | 938,572 |
| `owner add-recovery` | the owner's P-256 key | [`0x61c08c8b7aee8eb527e1082ecce13dff7d8df7f333c6209de8c7376d48cfa65c`](https://explorer.testnet.arc.io/tx/0x61c08c8b7aee8eb527e1082ecce13dff7d8df7f333c6209de8c7376d48cfa65c) | 247,465 | 303,600 |
| `owner hybrid`: the owner's and the recovery key moved to pairs | the owner's P-256 key, alone for the last time | [`0x9a5fa04898beff6d1ad3ac650c28889b8f8cc5fb325b990b48f6d98f8053ae6e`](https://explorer.testnet.arc.io/tx/0x9a5fa04898beff6d1ad3ac650c28889b8f8cc5fb325b990b48f6d98f8053ae6e) | 7,591,171 | 7,766,187 |
| `permission rotate`: the payments mandate moved to the agent's pair | the owner's pair: P-256 and ML-DSA-65 | [`0x1062ae8522b1e657130ae2f97aeb8451f2bd7a152e28519b875a0fdd3f726099`](https://explorer.testnet.arc.io/tx/0x1062ae8522b1e657130ae2f97aeb8451f2bd7a152e28519b875a0fdd3f726099) | 4,562,118 | 4,466,027 |
| the agent pays 0.25 USDC to the listed payee | the agent's pair: P-256 and the hash-based scheme | [`0xd34e69f39a1f810fe2aaf55539ff4881dc53f7e3fd7c765e6e4aac01bcf09cab`](https://explorer.testnet.arc.io/tx/0xd34e69f39a1f810fe2aaf55539ff4881dc53f7e3fd7c765e6e4aac01bcf09cab) | 547,277 | 488,645 |

What was checked on chain `[V 2026-12-07, over https://arc-testnet.drpc.org]`:
every transaction succeeded and was sent by the gas wallet; each
operation's `UserOperationEvent` says it succeeded; the payment's USDC
`Transfer` is 250,000 (0.25 USDC) from the account to
`0x52370eE170c0E2767B32687166791973a0dE7966`; the account's root is
`HybridValidator` `0xE16adc7777B7C2a0d35033bd3504C028AB28EE8b`; and
`owner status` read the root pair's keys and the recovery pair, installed
and allowed to take the root.

No regular build of a tool installs these modules; the CLI's
`hybrid-experimental` build does, from a deployments file that names them.

## The agent's signer over ML-DSA-65, 2026-12-13

The agent's second key in the chip, the default since 2026-12-12 (#443),
needs `HybridSigner` over the `MlDsa65Check` each network already has.
Deployed by [`script/AddAgentSignerMlDsa65.s.sol`](../script/AddAgentSignerMlDsa65.s.sol)
from `master` at `5b7fda97c48d825465003a255b43118707169c81` (#443 and #445
merged), from the gas wallet `0x52370eE170c0E2767B32687166791973a0dE7966`,
one contract creation on each network, 981,461 gas each. Rehearsed first on
a fork of each, as the same sender. The script added `hybridSignerMlDsa65`
to each record and changed nothing else in it.

| Network | `HybridSigner` over ML-DSA-65 | Transaction | Block (UTC) | Runtime code hash on chain |
|---|---|---|---|---|
| Base Sepolia (84532) | [`0x6Adfd6736f37AC88356e862B962d1737EA7104d4`](https://sepolia.basescan.org/address/0x6Adfd6736f37AC88356e862B962d1737EA7104d4) | [`0xbe1a6c7486d07e39faa612b724de26d387c83f49571a21ba1acab8686e0dad71`](https://sepolia.basescan.org/tx/0xbe1a6c7486d07e39faa612b724de26d387c83f49571a21ba1acab8686e0dad71) | 71179403 (2026-12-13 10:29:09) | `0xc020425412ae8c218df52fae2fe218682fc98e010637972b19fa5db7c97bde04` |
| Arc testnet (5042002) | [`0x0338893fB1A1D9Df03F72CC53D8f786487d3D03E`](https://explorer.testnet.arc.io/address/0x0338893fB1A1D9Df03F72CC53D8f786487d3D03E) | [`0x6463e03632b922fbe5efcc4cbbc34a110fa9d0b67f15193a647b320af24d76b1`](https://explorer.testnet.arc.io/tx/0x6463e03632b922fbe5efcc4cbbc34a110fa9d0b67f15193a647b320af24d76b1) | 77104137 (2026-12-13 11:04:31) | `0x4ac2c247d452fee9931ec1a4a4fb804f244b358b6b30e2415e8d04a1e6391f5c` |

What was checked on chain `[V 2026-12-13]`:

- **Each signer's `SECOND()` is its network's `MlDsa65Check`:**
  `0x79A469c291cF7867eba1882e9F05E84A14dC378F` on Base Sepolia and
  `0x118173028162C1b7c6Bf8488bd5dA2abd7c30F9D` on Arc testnet, as the
  records name them.
- **Code size:** each signer's code is 4,272 bytes, the length of
  `HybridSigner`'s runtime in the build. The two code hashes differ because
  the check's address is an immutable in the code.

An agent's permission moves to it with the owner's `permission rotate`,
with `secondKey` an ML-DSA-65 key in the Secure Enclave. On Arc testnet the
hybrid account of 2026-12-07, `0xAB002fbec211F6D91a51Dc5C296908E9c97CB167`,
moved its agent's payments mandate `0x68796231` onto such a key in place,
signed by the owner's pair, on 2026-12-13 at 19:27:49 UTC:
[`0x526ffa8983d90794e7eb69a24d410e136320660543b417f40317e9c7000d59fa`](https://explorer.testnet.arc.io/tx/0x526ffa8983d90794e7eb69a24d410e136320660543b417f40317e9c7000d59fa)
(block 77164533, 7,705,809 gas; run on an Apple M1, macOS 27.2.1).
`permission show` then read `ok second key` for the new key's hash. The
same move, rehearsed first on a fork of Arc, was followed there by an
agent's operation with both signatures (3.78 million gas) and the old
hash-based key refused (`AA24`). The move on Base Sepolia's signer is not
made: no account uses it.

## SLH-DSA on Arc testnet, 2026-12-15

The modules over SLH-DSA, which Arc's own precompile verifies
(`SlhDsaArcCheck`, [SLH-DSA on Arc](../README.md#slh-dsa-through-arcs-precompile-on-arc-only)).
Deployed by [`script/DeploySlhDsaArc.s.sol`](../script/DeploySlhDsaArc.s.sol)
from `master` at `75b57a0afa237fd15ed6b848efe99c26ef618395` (#459 merged),
under Arc Foundry v0.8.0-4, from the gas wallet
`0x52370eE170c0E2767B32687166791973a0dE7966`, in blocks 77540909 to
77540920 (2026-12-15, 23:44:52 to 23:44:58 UTC). Rehearsed first by a dry
run over Arc testnet's RPC and by a broadcast to a fork of it under Arc
Foundry's own node, as the same sender. The script added the four keys
below to [`5042002.json`](5042002.json) and changed nothing else in it.

| Contract | Address | Transaction | Block | Gas | Runtime code hash on chain |
|---|---|---|---|---|---|
| `SlhDsaArcCheck` | [`0x18B658d56305E6c6509A107914d5281C6B766b5A`](https://explorer.testnet.arc.io/address/0x18B658d56305E6c6509A107914d5281C6B766b5A) | [`0xf22bb40ff5f9480f97d63360d98171e026f6b96e4770adc344eca04df7273607`](https://explorer.testnet.arc.io/tx/0xf22bb40ff5f9480f97d63360d98171e026f6b96e4770adc344eca04df7273607) | 77540909 | 248,984 | `0x0635f6bcee1f1ec4e08b4789bc27eacaaba1c1f99b88d1ad1b71fffc9c8f5c4d` |
| `HybridValidator` (the owner) | [`0x5b03476a21e9c7cEB8dB1Bd9F24664e480FDcc43`](https://explorer.testnet.arc.io/address/0x5b03476a21e9c7cEB8dB1Bd9F24664e480FDcc43) | [`0x01f4ed9d8b657e8c8af588b2c67090bc378726fae0dc816489e84350dc5297d6`](https://explorer.testnet.arc.io/tx/0x01f4ed9d8b657e8c8af588b2c67090bc378726fae0dc816489e84350dc5297d6) | 77540914 | 910,000 | `0x8ec312288beac36e158c96e40219885e2d84e64b6532c8ff18fd7ca265c3d2f6` |
| `HybridRecoveryValidator` | [`0xC4b5E3Ab63DaF627E40D8c68f1eF05cFaBA4929f`](https://explorer.testnet.arc.io/address/0xC4b5E3Ab63DaF627E40D8c68f1eF05cFaBA4929f) | [`0x6cac76d75fefa8af1ce794afb42bf3acf72f39069a7f3f143adf0cb8461df0f2`](https://explorer.testnet.arc.io/tx/0x6cac76d75fefa8af1ce794afb42bf3acf72f39069a7f3f143adf0cb8461df0f2) | 77540918 | 891,466 | `0xd8f09a9bf31e929bb014e8f8b6f8ebae7031b68375133ce613c2762ff36d148d` |
| `HybridSigner` (the agent) | [`0x04A0afD079F14D539B17253Ea93563934A024165`](https://explorer.testnet.arc.io/address/0x04A0afD079F14D539B17253Ea93563934A024165) | [`0x0f5e10a35d5b15ec470f54e48cc5bcee111defda39c986cd0be2fb7bffb97152`](https://explorer.testnet.arc.io/tx/0x0f5e10a35d5b15ec470f54e48cc5bcee111defda39c986cd0be2fb7bffb97152) | 77540920 | 981,461 | `0x44ff2de81779425d07961e64b7cce1524aec2e7c97ca8ef8cb8a3a428fe54164` |

What was checked on chain `[V 2026-12-15, over https://rpc.testnet.arc.io]`:

- every transaction succeeded, sent by the gas wallet;
- **the code is the build's:** `SlhDsaArcCheck`'s runtime is byte for byte
  that of `master` at the commit above, and so is each module's once its
  one immutable, the check's address, is filled in (three places in each);
- **each module's `SECOND()` is `SlhDsaArcCheck`**;
- **the deployed check asks Arc's precompile:** it accepts a standard
  signer's signature from the tests' files (`test/vectors/slhdsa`, the key
  `alice`) and refuses it for another hash.

One account uses them: [the live run below](#the-slh-dsa-live-run-on-arc-testnet-2026-12-16).

## The SLH-DSA live run on Arc testnet, 2026-12-16

An account created as the project creates accounts today, then its owner,
its recovery and its agent each moved to a pair of a P-256 key and an
SLH-DSA key, the second checked by Arc's own precompile through the modules
above. The agent then paid with its pair. From 01:47:37 to 01:48:44 UTC
(blocks 77555636 to 77555770), with the CLI built from `master` at
`75b57a0afa237fd15ed6b848efe99c26ef618395` with the features
`secure-enclave,hybrid-experimental` and no software keys. Each operation
went to the EntryPoint in a transaction of the gas wallet
`0x52370eE170c0E2767B32687166791973a0dE7966`, with no bundler; the account
paid each operation's gas in USDC. Rehearsed first, end to end with
software keys, on a fork of Arc testnet under Arc Foundry's node, which has
the precompile.

- **The account:** [`0xCb0d8260D4F1C2B7b12A90f69228128E3640D90A`](https://explorer.testnet.arc.io/address/0xCb0d8260D4F1C2B7b12A90f69228128E3640D90A).
- **Its keys:** the P-256 owner, agent and recovery keys in one Secure
  Enclave, as in the run of 2026-12-07; three SLH-DSA seeds, each sealed to
  it (`key second --scheme slhdsa`) and opened for each signature `[V
  2026-12-16: run on an Apple M1, macOS 27.2.1]`. The Secure Enclave does
  not sign SLH-DSA.

| Step | Signed by | Transaction | Gas of the transaction | Gas of the operation | USDC the operation cost |
|---|---|---|---|---|---|
| the account funded with 3 USDC, Arc's gas token | the gas wallet | [`0xa8321d599038801f04778ab509af43c683d1c21f8595230a51fe637ffd2d8caa`](https://explorer.testnet.arc.io/tx/0xa8321d599038801f04778ab509af43c683d1c21f8595230a51fe637ffd2d8caa) | 21,000 |  |  |
| `demo`: the account created by the agent's first operation, as today | the agent's P-256 key | [`0xdc4f13501f78c6a46a198c2267756c326e4cefd76f463e0fc652c5315714d725`](https://explorer.testnet.arc.io/tx/0xdc4f13501f78c6a46a198c2267756c326e4cefd76f463e0fc652c5315714d725) | 871,151 | 938,572 | 0.495423 |
| `owner add-recovery`: the P-256 recovery, as today | the owner's P-256 key | [`0x53013e343e7a04e7d700eef2600da0f18ac3d45bfd58edb5a09862de9896c45e`](https://explorer.testnet.arc.io/tx/0x53013e343e7a04e7d700eef2600da0f18ac3d45bfd58edb5a09862de9896c45e) | 247,489 | 303,603 | 0.178397 |
| `owner hybrid`: the owner's and the recovery's keys moved to pairs, each second key having signed its module's install digest | the owner's P-256 key, its last operation alone | [`0xc6e53ff7cd6d2c6fcf0a675019d9461c3592a71ff58cd0c04f1a7fa333a80138`](https://explorer.testnet.arc.io/tx/0xc6e53ff7cd6d2c6fcf0a675019d9461c3592a71ff58cd0c04f1a7fa333a80138) | 1,191,219 | 1,058,353 | 0.288401 |
| `permission rotate`: the payments mandate `0x74657331` moved to `0x68796231` on the agent's pair, its spent amounts carried over | the owner's pair | [`0x61563dc29cbe8e314b756e707adca90344a60deaae15dd2a2bd9441d6a1b9bee`](https://explorer.testnet.arc.io/tx/0x61563dc29cbe8e314b756e707adca90344a60deaae15dd2a2bd9441d6a1b9bee) | 1,463,069 | 1,326,213 | 0.799972 |
| `op send`: the agent pays 0.25 USDC to the listed payee `0x52370eE170c0E2767B32687166791973a0dE7966` | the agent's pair | [`0xe153f216a234f62137bf97322e4bc08cf80b9f6b1d6dcf1643ef74b43d3d37c5`](https://explorer.testnet.arc.io/tx/0xe153f216a234f62137bf97322e4bc08cf80b9f6b1d6dcf1643ef74b43d3d37c5) | 634,746 | 574,246 | 0.171412 |

What was checked on chain `[V 2026-12-16, over https://rpc.testnet.arc.io]`:

- every transaction succeeded, sent by the gas wallet, and each
  operation's `UserOperationEvent` says success; the gas and cost of each
  operation above are that event's;
- **the account's root** is `HybridValidator` over SLH-DSA,
  `0x5b03476a21e9c7cEB8dB1Bd9F24664e480FDcc43`; the recovery pair
  `0xC4b5E3Ab63DaF627E40D8c68f1eF05cFaBA4929f` is installed and may take
  root; the P-256 recovery `0xb7a06e6c7B5cC9852578EF89f38d161C31218047` is
  uninstalled;
- **the agent's mandate** `0x68796231` has the signer
  `0x04A0afD079F14D539B17253Ea93563934A024165` and the policy
  `0xA093527dD217A4BA397D611F3c3F161358fEEC9c`; `0x74657331` is gone;
- **the payment:** a USDC `Transfer` of 250,000 (0.25 USDC) from the
  account to the payee; the calldata of each transaction carries its
  signatures: 8,932 bytes for the agent's payment (one SLH-DSA signature
  is 7,856), 20,004 for `owner hybrid` and 19,908 for the rotation;
- **the money adds up:** of the 3 USDC, 0.25 went to the payee and
  1.933605 to the five operations' gas; the account holds 0.463195 and its
  deposit at the EntryPoint 0.353199. The mandate's native budget counts
  1.5934855369114 USDC spent: what the agent's two operations could have
  cost in gas at most, as the budget counts it (`docs/AGENT_CONFIG.md`,
  `budget`), not what they cost.

**What the account refuses,** on a fork of Arc testnet at block 77556018,
under Arc Foundry's node, with the same keys and the CLI above: the agent's
payment with its P-256 key alone, and with its P-256 key and another
SLH-DSA key (the owner's), are each refused by the EntryPoint with `AA24`
(signature error); the same payment with the agent's pair is included
there, block 77556019 `[V 2026-12-16]`.

## BSC testnet (97), 2026-12-21

The modules over BNB Smart Chain's post-quantum precompiles
([BSC's precompiles](../README.md#ml-dsa-65-and-slh-dsa-through-bnb-smart-chains-precompiles)),
on BSC testnet (chain 97) only, where Hooke brought them on 2026-12-21.
Deployed by [`script/DeployBscPq.s.sol`](../script/DeployBscPq.s.sol) from
commit `6f48c6e924c8641ef44c38dadcf73b16bea0d6de` (the head of #543), from
the gas wallet `0x52370eE170c0E2767B32687166791973a0dE7966`: five legacy
transactions at 0.1 gwei, in blocks 149775138 to 149775158 (2026-12-21,
13:18:21 to 13:18:30 UTC), 3,288,695 gas in all, 0.0003288695 tBNB. The
script wrote [`97.json`](97.json), kept here byte for byte as it wrote it.

| Key in `97.json` | Contract | Address | Transaction | Block (UTC) | Gas | Runtime code hash on chain |
|---|---|---|---|---|---|---|
| `bscMlDsa65Check` | `BscPqCheck` over `0x0000000000000000000000000000000000000071` (ML-DSA-65) | [`0x34235f9D447f9F54167e2Ac7A0F4283cB3fAD669`](https://testnet.bscscan.com/address/0x34235f9D447f9F54167e2Ac7A0F4283cB3fAD669) | [`0x472fca1a4c9ea3713fe30bd3ed9f48f9a49c35851b2cbe8c4eb06edb29dc3493`](https://testnet.bscscan.com/tx/0x472fca1a4c9ea3713fe30bd3ed9f48f9a49c35851b2cbe8c4eb06edb29dc3493) | 149775138 (13:18:21) | 252,862 | `0x571007992d9c7a3e9e915626c7bf5a5b0c18fd0d5165a37e3f810dd38e0dc764` |
| `bscSlhDsaCheck` | `BscPqCheck` over `0x0000000000000000000000000000000000000072` (SLH-DSA-SHA2-128s) | [`0x94676070018ff7D09BC32DAc6bb01Ae67282b8E8`](https://testnet.bscscan.com/address/0x94676070018ff7D09BC32DAc6bb01Ae67282b8E8) | [`0x7bf2b3ac7023b99b7adad9eb3ec98f3012107d299eb1ebf7d98f575ef652cfcc`](https://testnet.bscscan.com/tx/0x7bf2b3ac7023b99b7adad9eb3ec98f3012107d299eb1ebf7d98f575ef652cfcc) | 149775143 (13:18:23) | 252,906 | `0xf0d0dbf9163327535b923547dbdcae44e321df2045f5e33e2b75b9355ee99ad4` |
| `hybridValidatorMlDsa65` | `HybridValidator` over `bscMlDsa65Check` (the owner) | [`0x6f7661F52fE1919996d0A4F68D09B344093a349d`](https://testnet.bscscan.com/address/0x6f7661F52fE1919996d0A4F68D09B344093a349d) | [`0xbf80163c58f6c1fe8c0496cd87a144941cba90d826cdd4943fcd93c0d37f3c6f`](https://testnet.bscscan.com/tx/0xbf80163c58f6c1fe8c0496cd87a144941cba90d826cdd4943fcd93c0d37f3c6f) | 149775149 (13:18:26) | 910,000 | `0xd3025f1b8d7e1ab490a72ba37ff5f4451411cb33287440780ee3acbc1fcf5bdc` |
| `hybridRecoveryValidatorMlDsa65` | `HybridRecoveryValidator` over `bscMlDsa65Check` | [`0xc2c7E40674f1C7Bb99eFe5680Efd79842502bED4`](https://testnet.bscscan.com/address/0xc2c7E40674f1C7Bb99eFe5680Efd79842502bED4) | [`0x1e3574b6ebc487b59ca3cf9f14ffa96506e94b5d29a96ad37b5ccc22f344071c`](https://testnet.bscscan.com/tx/0x1e3574b6ebc487b59ca3cf9f14ffa96506e94b5d29a96ad37b5ccc22f344071c) | 149775153 (13:18:28) | 891,466 | `0x6b680b834a7ef1079e350d3121431c7781d98d1425847fdf4b55531ba859995f` |
| `hybridSignerMlDsa65` | `HybridSigner` over `bscMlDsa65Check` (the agent) | [`0xc965a32185590Eb5a5fffDba29E96126b7650eDe`](https://testnet.bscscan.com/address/0xc965a32185590Eb5a5fffDba29E96126b7650eDe) | [`0x4c901dadf48400a1a95612974615bdf818303d2dd33a325f1ec98febdd8217a1`](https://testnet.bscscan.com/tx/0x4c901dadf48400a1a95612974615bdf818303d2dd33a325f1ec98febdd8217a1) | 149775158 (13:18:30) | 981,461 | `0x0a53694b6d63cfb91b6e8c2737be497c9f22275b3d37680af2bee2b4fa1bcb46` |

The modules carry the names the CLI's `hybrid-experimental` build reads for
an `mldsa65` key; no modules are over the SLH-DSA check
([why](../README.md#ml-dsa-65-and-slh-dsa-through-bnb-smart-chains-precompiles)).
The script refuses any chain but BSC testnet, BSC itself included, and,
with `97.json` here, it refuses to run again.

**The rehearsal** `[V 2026-12-21]`: on an anvil fork of BSC testnet at
block 149757788, after Hooke, from anvil's own first account
`0xf39Fd6e51aad88F6F4ce6aB8827279cffFb92266` (`--unlocked --sender`), with
the script as committed. The five transactions succeeded, 3,288,695 gas in
all: each check 252,862 and 252,906, the modules 910,000, 891,466 and
981,461, as on Arc. That is about 0.00033 tBNB at the 0.1 gwei BSC
testnet's node quoted that day. Each module's `SECOND()` is
`bscMlDsa65Check`, and each check's `PRECOMPILE()` is its precompile. On
the fork, which has no precompile, the SLH-DSA check refuses a valid
signature. The checks' runtime code as the fork holds it, 913 bytes each,
run by BSC testnet's own node with a state override (`cast call
--override-code`, nothing sent): each accepts a standard signer's
signature from the tests' files (`test/vectors/mldsa65`, the key `owner`;
`test/vectors/slhdsa`, the key `alice`) and refuses it for another hash.
The rehearsal's record and broadcast files were removed.

**The broadcast**, the owner's step: the run built the commit above, found
in the four contracts' runtime code no opcode beyond Cancun's (the
experiment compiles for Osaka, whose one new opcode, `CLZ`, none of them
holds; whether BSC testnet's EVM runs `CLZ` was not checked), and simulated
the five transactions against the chain before it sent them. Then the
script as committed, `forge script script/DeployBscPq.s.sol --broadcast
--slow --legacy --with-gas-price 100000000`, over BSC testnet's RPC with
the gas wallet's account. Each transaction used the gas the rehearsal had
measured.

What was checked on chain `[V 2026-12-21, read-only, over
https://bsc-testnet-rpc.publicnode.com and
https://data-seed-prebsc-1-s1.bnbchain.org:8545, which gave the same
receipts and the same code]`:

- **every transaction succeeded**, a legacy transaction at 0.1 gwei sent by
  the gas wallet with the nonces 19 to 23, each creating the address the
  record names, with the gas above;
- **the code is the build's:** each contract's runtime code is byte for
  byte that of the commit above, built with its `foundry.toml` (solc
  0.8.38, Osaka), once its immutables are filled in: in each check the
  precompile's address and the two lengths, each in two places; in each
  module the ML-DSA-65 check's address, in three places. Each creation
  transaction's input is the build's creation code followed by the
  constructor's one argument. The two checks' code differs only in those
  immutables;
- **the wiring:** each check's `PRECOMPILE()` is its precompile, and its
  `PUBLIC_KEY_BYTES()` and `SIGNATURE_BYTES()` are 1,952 and 3,309 for
  ML-DSA-65, 32 and 7,856 for SLH-DSA; each module's `SECOND()` is
  `bscMlDsa65Check`, `0x34235f9D447f9F54167e2Ac7A0F4283cB3fAD669`;
- **each deployed check asks the chain's precompile:** through each,
  `verify(bytes32,bytes,bytes)` with the key and the signature OpenSSL 3.6
  made for the precompiles (`test/vectors/bsc-openssl`) answers true for
  their message, and false for another hash (zero), for the message with
  its last byte changed, and for the signature or the key with one byte
  changed. The ML-DSA-65 check answers false for the SLH-DSA key and
  signature, which have other lengths. The test framework's EVM has no
  such precompile, so the script could not ask this: the chain was asked.

One account uses them: [the live run below](#the-live-run-on-bsc-testnet-2026-12-22),
each of its operations sent to the EntryPoint by the gas wallet's
`handleOps`.

**Not shown:** an operation through a bundler. And one question stays
open: a bundler's tracer sees the check STATICCALL
`0x0000000000000000000000000000000000000071` or
`0x0000000000000000000000000000000000000072`, addresses without code that
ERC-7562 does not name, and whether the public bundlers on BSC count them
among the network's precompiles is not checked
([the finding](../README.md#ml-dsa-65-and-slh-dsa-through-bnb-smart-chains-precompiles)).
The CLI's own `handleOps`, sent by the gas wallet with no bundler, does not
depend on it.

## The live run on BSC testnet, 2026-12-22

An account created as the project creates accounts today, then its owner,
its recovery and its agent each moved to a pair of a P-256 key and an
ML-DSA-65 key, the second checked by BSC testnet's own precompile
`0x0000000000000000000000000000000000000071` through the modules above.
Then an owner's operation and an agent's operation, each on both
signatures. From 03:54:21 to 04:09:53 UTC (blocks 149891755 to
149893824). Each operation went to the EntryPoint
`0x0000000071727De22E5E9d8BAf0edAc6f37da032` in a transaction of the gas
wallet `0x52370eE170c0E2767B32687166791973a0dE7966`, with no bundler; the
account paid each operation's gas in tBNB. Rehearsed first on a fork of BSC
testnet ([below](#the-rehearsal-on-a-fork)).

- **The CLI was a local build of a merge that was never pushed:** two
  open pull requests, merged by git with no file resolved by hand, #536 at
  `4b7dff3b999a20e6d06b92b51e9138ed35d824ab` (the CLI's fees never under
  the node's `eth_gasPrice`; stacked on #533, on #532, which brings chain
  97, and on #530) and #544 at `d8effa63a873a2507dffb73c1dbe76c2d015da42`
  (the record above, on #543). Both start from `master` at
  `3344dd5b01384b6dccc8ca3f99355335b04d9552`. #543 and #544 change nothing
  under `signer/` or `mobile/owner-core/`, so the binary's code is #536's.
  Built with `--locked`, the features the run used among its own
  (`secure-enclave`, `hybrid-experimental`), and no software keys. It read
  the modules from its config's deployments file: that merge's
  `contracts/deployments/97.json` with the five entries of
  [`97.json`](97.json) added.
- **The account:** [`0xF0C9d1551Ea2736710d40d5734E7a21b1FFC52B1`](https://testnet.bscscan.com/address/0xF0C9d1551Ea2736710d40d5734E7a21b1FFC52B1),
  created through the project's factory staker
  `0x59BFDaFF5Ee421a89a03fc2Ffa8A227c47f54710` (staked at the EntryPoint:
  0.1 tBNB, 86,400 seconds), which calls Kernel's factory
  `0x2577507b78c2008Ff367261CB6285d44ba5eF2E9`.
- **Its keys:** the six that the Arc testnet account of 2026-12-07,
  `0xAB002fbec211F6D91a51Dc5C296908E9c97CB167`, holds since its agent
  moved to an ML-DSA-65 key on 2026-12-13 `[V read on Arc testnet,
  2026-12-22]`, all made in one Secure Enclave and signing there `[V
  2026-12-22: run on an Apple M1, macOS 27.2.1]`; none was made for this
  run, and the phone signed nothing. By role, the P-256 keys by
  their fingerprints and the ML-DSA-65 ones by the hash the modules hold:

| Role | P-256 fingerprint | ML-DSA-65, its hash on chain |
|---|---|---|
| the owner | `7ZSSJ-2M37N-EFBDP-BKTHC` | `0x331463c3b80360c810ee8893a4e47060d5709d6c1df100814a8a91c12ebe7199` |
| the recovery | `4DTNO-YJWFP-JZHEI-FUXKO` | `0x4d2df221566fd2fc7be8cba435fe3573aca358d7adc9f3d6eb086dc1429fa0bb` |
| the agent | `2NRYY-3U53U-YOTFD-2AWKC` | `0x4f411abdc4b55c42ba3c387fc8feb77cf9fa5073dfd389e0fa1070e71c4a467c` |

| Step | Signed by | Transaction | Block (UTC) | Gas of the transaction | Gas of the operation | ML-DSA-65 checks | tBNB the operation cost |
|---|---|---|---|---|---|---|---|
| the account funded with 0.003 tBNB | the gas wallet | [`0x744902d8f1721fa04599ddb240c3e8974e9ae425c836967b369e137f8b9a3236`](https://testnet.bscscan.com/tx/0x744902d8f1721fa04599ddb240c3e8974e9ae425c836967b369e137f8b9a3236) | 149891755 (03:54:21) | 21,000 | | | |
| `demo`: the account created by the agent's first operation, the mandate `0x74657331` installed, the demo counter from 0 to 1 | the agent's P-256 key | [`0xe3fcf9eb6122df26f1249aa2483612aed0fd0cf6a12ce8c034576d4c736c0095`](https://testnet.bscscan.com/tx/0xe3fcf9eb6122df26f1249aa2483612aed0fd0cf6a12ce8c034576d4c736c0095) | 149891835 (03:54:57) | 722,634 | 791,957 | | 0.0000791957 |
| `owner add-recovery`: the P-256 recovery, as today | the owner's P-256 key | [`0x9d43ab17f35433f4d225085e6151e8929c5dbdd2c53d4cb050d6c3692b022ea2`](https://testnet.bscscan.com/tx/0x9d43ab17f35433f4d225085e6151e8929c5dbdd2c53d4cb050d6c3692b022ea2) | 149893234 (04:05:27) | 247,456 | 303,573 | | 0.000031875165 |
| `owner hybrid`: the owner's and the recovery's keys moved to pairs, each ML-DSA-65 key having signed its module's install digest; the P-256 recovery off | the owner's P-256 key, its last operation alone | [`0x04a11c47562a95f57d8bd486d02d0c5184a39ad3a4d3130ae8387368830a00fe`](https://testnet.bscscan.com/tx/0x04a11c47562a95f57d8bd486d02d0c5184a39ad3a4d3130ae8387368830a00fe) | 149893402 (04:06:43) | 643,167 | 570,052 | 2: the two install proofs | 0.0000570052 |
| `permission rotate`: the mandate `0x74657331` moved to `0x68796231` on the agent's pair, its spent amount carried over | the owner's pair | [`0x049fbfdb9103e608f3f59ffec3c5d35521a9ccc3dce83c253404f96e038e530f`](https://testnet.bscscan.com/tx/0x049fbfdb9103e608f3f59ffec3c5d35521a9ccc3dce83c253404f96e038e530f) | 149893580 (04:08:03) | 762,542 | 694,328 | 2: the owner's signature of the operation, the agent's install proof | 0.0000694328 |
| `demo`: the counter from 1 to 2, under the mandate | the agent's pair | [`0x2c473046d74995bc6add72ed37df87475b3fdd1b410ade92c5e3b7861fc1c2d1`](https://testnet.bscscan.com/tx/0x2c473046d74995bc6add72ed37df87475b3fdd1b410ade92c5e3b7861fc1c2d1) | 149893824 (04:09:53) | 314,425 | 298,046 | 1: the agent's signature of the operation | 0.0000298046 |

The gas and the cost of an operation are its `UserOperationEvent`'s
`actualGasUsed` and `actualGasCost`. The funding paid 0.125 gwei a gas,
the five `handleOps` transactions 0.1 gwei, the node's `eth_gasPrice`.

What was checked on chain `[V 2026-12-22, read-only, over
https://bsc-testnet-rpc.publicnode.com (reth-bsc v1.0.1) and
https://data-seed-prebsc-1-s1.bnbchain.org:8545 (BSC's geth v1.8.3), which
gave the same transactions, receipts, block times and state]`:

- **every transaction succeeded**, sent by the gas wallet with the nonces
  24 to 29: the funding a transfer of 3,000,000,000,000,000 wei to the
  account, the other five calls to the EntryPoint;
- **each operation's `UserOperationEvent`** names the account as its
  sender, no paymaster, and success. Its nonce key is Kernel's for the
  agent's permission in the agent's two,
  `0x000274657331000000000000000000000000000000000000` and
  `0x000268796231000000000000000000000000000000000000`, each at sequence 0,
  and 0, the root's, in the owner's three, at sequences 0, 1 and 2; the
  EntryPoint paid each operation's cost to the gas wallet, the bundle's
  beneficiary;
- **the creation:** the first operation's `AccountDeployed` names the
  factory staker and no paymaster; its trace has the EntryPoint's sender
  creator call the staker, the staker Kernel's factory, and the factory
  create the account. Its events install the root `P256Validator`
  `0x9b6f7A83e10F3360af6B34F672c0AC5295f72d63` and the agent's permission
  `0x74657331`: `P256Signer` `0xd88d25Ca3e042A28893781935756ee90Bc2d2769`,
  `AgentPolicy` `0x1fCc37F0227046d939cccb04D7Fb89C1774603B4`, `execute`
  granted;
- **`owner hybrid`'s events, in order:** the recovery pair installed and
  granted `changeRootValidator`; that grant taken from the P-256 recovery
  `0xb7a06e6c7B5cC9852578EF89f38d161C31218047` and the module uninstalled;
  the owner's pair installed and made the root; `P256Validator`
  uninstalled;
- **the account now:** its root is `HybridValidator`
  `0x6f7661F52fE1919996d0A4F68D09B344093a349d`, holding the owner's P-256
  point and the owner's ML-DSA-65 hash above; `HybridRecoveryValidator`
  `0xc2c7E40674f1C7Bb99eFe5680Efd79842502bED4` is installed, may take the
  root, and holds the recovery's point and hash; `P256Validator` and the
  P-256 recovery are uninstalled and hold no point for the account;
- **the agent's mandate** `0x68796231` has the signer `HybridSigner`
  `0xc965a32185590Eb5a5fffDba29E96126b7650eDe`, holding the agent's point
  and hash, and the policy `AgentPolicy`, which allows `increment()`
  (`0xd09de08a`) on the demo counter
  `0x29da894F3E456CAC92b3EC76710524E74411E99f`; `0x74657331` is
  uninstalled, with no signer, and `P256Signer` holds no point for it;
- **the counter** reads 2, and the first and last operations' `Incremented`
  events say 1 and 2;
- **the mandate's spend:** the policy counts 665,000,000,000,000 wei
  (0.000665 tBNB) spent of its budget of 0.003 tBNB over its whole life:
  190,000,000,000,000 under `0x74657331`, carried over, and
  475,000,000,000,000 under `0x68796231`. That is what the agent's two
  operations could have cost at most, as the budget counts it
  (`docs/AGENT_CONFIG.md`, `budget`), not the 109,000,300,000,000 wei they
  cost;
- **the money adds up:** the five operations cost 267,313,465,000,000 wei
  (0.000267313465 tBNB); the account holds 2,287,491,135,000,000 and its
  deposit at the EntryPoint 445,195,400,000,000, which with that cost make
  the 3,000,000,000,000,000 it was funded with;
- the three modules' and the ML-DSA-65 check's code hashes on chain are
  the ones the record above names.

### The ML-DSA-65 checks: the chain's precompile

Each of the five ML-DSA-65 signatures in the table was checked by
`bscMlDsa65Check` `0x34235f9D447f9F54167e2Ac7A0F4283cB3fAD669`, which asks
`0x0000000000000000000000000000000000000071`. What shows it `[V 2026-12-22,
read-only, over https://bsc-testnet-rpc.publicnode.com]`:

- **The node's call trace** (`trace_transaction`) lists each
  `verify(bytes32,bytes,bytes)` call to the check, with a 1,952-byte key
  and a 3,309-byte signature: two in `owner hybrid`, two in
  `permission rotate` and one in the agent's operation, each answering true
  (the word 1) at 12,811 gas. The `keccak256` of each carried key is the
  hash its module holds, as the table of keys gives them. **It lists no
  call to `0x0000000000000000000000000000000000000071`**, and none to the
  P-256 precompile either: this tracer leaves calls to precompiles out by
  design. reth builds `trace_transaction`'s traces with revm-inspectors'
  `TracingInspectorConfig::default_parity()`, "a config for parity style
  traces", which sets `exclude_precompile_calls` ("Whether to ignore
  precompile calls") to true `[V revm-inspectors' src/tracing/config.rs
  at fb8147a77ae0ff44431e3aad71f555e117048826, reth's
  crates/rpc/rpc/src/trace.rs at 7cb4016f9f6d5de8587186e9cc2378e2b3fa399a;
  that reth-bsc v1.0.1 builds on the same is [I]]`. The same node's
  `trace_transactionOpcodeGas` counts three STATICCALLs in the agent's
  operation, where `trace_transaction` lists one.
- **The opcode trace shows the call** (`trace_replayTransaction` with
  `vmTrace`, the same node, the three transactions). In each of the five
  frames of the check, 913 bytes of code, there is one STATICCALL, at
  offset 509 (`0x1fd`). The values the trace records as pushed just before
  it are its input's length, 5,293 bytes, BEP-736's, and its address,
  `0x0000000000000000000000000000000000000071`: the immutable `PRECOMPILE`,
  which the code pushes at offset 406 (`0x196`). The call costs 9,100 gas:
  100 for an address already warm, as a precompile is from the start
  (EIP-2929), and BEP-736's 9,000. It succeeds; the frame it opens has no
  code and no steps, the form this tracer gives a precompile's call
  (revm-inspectors #532); then `RETURNDATASIZE` gives 32 and
  `RETURNDATACOPY` copies the word
  `0x0000000000000000000000000000000000000000000000000000000000000001`. The
  address holds no code on chain 97 (`eth_getCode` over both nodes): no
  contract answered there.
- **What the code alone says.** `BscPqCheck.verify` answers true only when
  its STATICCALL to `PRECOMPILE` succeeds with exactly one 32-byte word,
  and that word is 1 ([`src/BscPqCheck.sol`](../src/BscPqCheck.sol)); the
  deployed check's code is the build's, with `PRECOMPILE()`
  `0x0000000000000000000000000000000000000071`
  ([above](#bsc-testnet-97-2026-12-21); its code hash re-read on
  2026-12-22). And 12,811 gas a check rules out the verifier run as
  contract code, which takes about 3.55 million: 3,530,913 to 3,561,138 gas
  for these operations' checks on the rehearsal's fork. (The 16,759 of
  [the experiment's README](../README.md#ml-dsa-65-and-slh-dsa-through-bnb-smart-chains-precompiles)
  is one check with the call into it, as a module makes it.)
- **The signatures, asked again:** the five, read from the node's trace,
  given to the deployed check by `eth_call` with the hash and the key they
  were carried with: each accepted; each refused with one byte of the
  signature changed, and refused for the hash with its last byte changed
  `[V 2026-12-22, 04:23 and 04:24 UTC, over each node]`.

### The gas against the rehearsal

| Step | Gas of the transaction: estimated, on chain 97 | Gas of the operation: estimated, on chain 97 |
|---|---|---|
| `demo`, the creation | 722,634, 722,634 | 791,957, 791,957 |
| `owner add-recovery` | 247,444, 247,456 | 303,558, 303,573 |
| `owner hybrid` | 638,191, 643,167 | 824,362, 570,052 |
| `permission rotate` | 757,422, 762,542 | 833,521, 694,328 |
| the agent's operation | 314,569, 314,425 | 298,046, 298,046 |

The estimate is the fork's figure less, for each ML-DSA-65 check, the
stand-in's gas over the chain's: 3,530,913 to 3,561,138 against 16,759,
each measured with the operation's own calldata. The transactions came
within 5,200 gas of it. The two owner operations' own gas came lower, by
254,310 and 139,193: their call gas limits were 735,334 and 761,997 on
the chain against 10,390,335 and 5,713,087 on the fork, where they held
the stand-in's checks, and the EntryPoint (v0.7) charges an operation a
tenth of the call gas it leaves unused `[I]`. The agent's operation,
298,046 gas with both signatures, is under the README's estimate of about
323,000; `permission rotate` is not the README's 272,000 for an owner's
operation that changes nothing, since it also uninstalls one permission and
installs another with its own ML-DSA-65 proof. The CLI gave each operation
signed by a pair 4,500,000 gas of validation, its allowance for the
verifier as contract code, far above the need here; the EntryPoint charges
nothing for unused validation gas `[I]`, so it asked only a larger prefund
of the account.

### The history `owner hybrid` reads

`owner hybrid` reads the account's validators and grants from its events,
from the block the account was created in, which it finds by a binary
search on `eth_getCode` between block 0 and the latest
([the scan](#the-events-scan-over-the-public-rpc-2026-12-07)). BSC
testnet's public nodes keep little old state: on 2026-12-22 publicnode's
node answered `eth_getCode` 10,000 blocks back and refused it 20,000 back
("pruned history unavailable"), the BNB Chain node answered 100 blocks
back and refused 1,000 ("missing trie node") `[V]`. The search's first
probe, some 75 million blocks back, would have been refused, and the
command would have refused with nothing sent, although the account had
been created 1,567 blocks (12 minutes) before. So the run gave the CLI a
local relay: every request, the transactions included, to publicnode's
node, except `eth_getCode` more than 4,000 blocks back and `eth_getLogs`
from more than 8,000 back, which went to a public archive endpoint,
`https://97.rpc.thirdweb.com`. It took 16 reads there, 15 of the account's
code in the search and one of the EntryPoint's; each answer was the
answering node's own, and the logs came from publicnode's node. The search
needs no block older than one where the account has no code yet; the CLI
is not changed yet.

### The rehearsal on a fork

`[V 2026-12-21, 14:17 to 14:19 UTC]`: end to end, the same scripts in the
same order, on an anvil 1.8.5 fork of BSC testnet at block 149782945,
with the CLI of the same merge built with software keys allowed. **The
precompile there was a stand-in.** A fork carries the chain's state, not
its precompiles, so `0x0000000000000000000000000000000000000071` was given
the code of the experiment's test stand-in `Bep736MlDsa65StandIn`
([`test/BscPqVectors.sol`](../test/BscPqVectors.sol)): BEP-736's input and
answer, with the verdict of the proved verifier, eth-act's `MlDsaOpt/65`
(runtime code hash
`0x09e363e311b1564a9d96d288992b9c6e80e17b89dea8665e47f4fa9764fbe802`), run
as contract code. So the fork verified ML-DSA-65 for real, at the
verifier's price. The keys were stand-ins too: software P-256 keys, and
three ML-DSA-65 keys made for the rehearsal in the Secure Enclave. The
fork's account, `0x847c140416A6A330fAe79c8DFB1c4F4f06b56D27`, and its
transactions exist on no network.

- Every step passed, with the run's own funding.
- On the fork the account refused, each with `AA24`: the agent's operation
  with its P-256 key alone, and with its P-256 key and another ML-DSA-65
  key (the owner's); and, once the root was the pair, the owner's operation
  with its P-256 key alone. The old mandate `0x74657331` was refused after
  the rotation (`AA23`). The owner's pair with another ML-DSA-65 key was
  refused by the CLI itself, before it signed: that key's hash is not the
  root's. The fork's gas wallet sent nothing for any of them.
- BSC testnet's node, through the deployed check and its own precompile,
  accepted the five ML-DSA-65 signatures the fork's operations carried and
  refused each changed.

**Not shown:** a bundler. Every operation went through the CLI's own
`handleOps`, sent by the gas wallet, and no bundler simulated one, so the
ERC-7562 question [above](#bsc-testnet-97-2026-12-21) stays open. On the
live chain: the refusals, shown on the fork only; the recovery pair's own
operation and the way back, tested on a local chain only, as on the other
networks.
