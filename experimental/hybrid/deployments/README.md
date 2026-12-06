# The hybrid experiment's deployments

Where the experiment's modules are deployed on a test network, one file per
chain, written by [`script/DeployHybrid.s.sol`](../script/DeployHybrid.s.sol):
the owner's and the recovery's validators over ML-DSA-65
(`hybridValidatorMlDsa65`, `hybridRecoveryValidatorMlDsa65`), the agent's
signer over the hash-based scheme (`hybridSignerLeanSphincs`), the two checks
and the ML-DSA-65 verifier.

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

No account uses these modules yet, and nothing installs them but the CLI's
`hybrid-experimental` build, from a deployments file that names them.

