# Code and test vectors of other parties, used by the hybrid test

Files copied unchanged from four repositories, for the experiment in this
folder only. Nothing here is deployed by this project, and no code among
them is audited. Each keeps its own licence, which is beside it.

| Folder | From | Commit | Licence | What is used |
|---|---|---|---|---|
| `eth-act-ml-dsa-fv/` | [`eth-act/ml-dsa-fv`](https://github.com/eth-act/ml-dsa-fv) | `2483b01eba979610fc845ce617af61fb5df93401` | Apache-2.0 | `MlDsaOpt/65/opt.hex`: frozen EVM bytecode that verifies an ML-DSA-65 signature, proved in Lean 4 in that repository to compute `ML-DSA.Verify` of FIPS 204 with a gas bound. And two files of vectors from `vectors/mldsa65/`: `calldata.txt`, its 57 test calls, and `acvp_internal.txt`, the 30 rows of NIST's ACVP vectors for ML-DSA-65 that need no externally computed digest |
| `skale-mldsa-solidity/` | [`skalenetwork/mldsa-solidity`](https://github.com/skalenetwork/mldsa-solidity) | `088fee22dcacfc788fbf79bcc1b62daf4f26a5cf` | MIT | `src/MLDSA.sol` and the file of types it imports: a Solidity library that verifies ML-DSA, here as the second opinion on what the first accepts and refuses |

| `ethereum-ethlib/` | [`ethereum/EthLib`](https://github.com/ethereum/EthLib) | `f0e41b61ed6349f7ae35e8a4528c7da847bf27a8` | CC0-1.0 | **Test vectors only**, `tests/cryptography/sphincs/`: the cases of key generation, signing and verification of leanSPHINCS, with the files that describe their format. No code is taken: the scheme's definition in its `Cryptography/Sphincs` module was read, and `src/LeanSphincsCheck.sol` and the tests' signer are written here from it |
| `solarity-solidity-lib/` | [`dl-solarity/solidity-lib`](https://github.com/dl-solarity/solidity-lib) | `9a159ff6a8f667c736b331ed5547c57d9e676724` (release v3.4.1) | MIT | `contracts/libs/crypto/ECDSA384.sol` and the two files it imports (`bn/U512.sol`, `utils/MemoryUtils.sol`): ECDSA verification over a 384-bit curve, behind `src/P384Check.sol`, the P-384 switch. Its audit (2025-11-18) reads `U512.sol` and not this file |

- **Unchanged, and checked.** `SHA256SUMS` lists every file; CI runs
  `sha256sum -c SHA256SUMS` in this folder (on a Mac: `shasum -a 256 -c
  SHA256SUMS`). `check-upstream.sh` compares each file with its repository
  at the commit above.
- **Only what the tests need.** The first repository is a Lean project of
  about 100 MB; one file of bytecode and two files of vectors are taken.
  From the second, the library and its types; its key registry, its
  factory and its verifier contract are not.
- **Not audited.** The first states no audit; the second says of itself
  "Unaudited" `[V read 2026-12-05, each repository's README]`. The proof of
  the first is its repository's claim; it was not checked here. What was
  checked here is in [`../README.md`](../README.md): the second gives
  NIST's verdict on NIST's vectors, and the two give the same verdict on
  every vector both can be asked and on signatures a standard signer made.
- **Nothing of theirs is run but EVM code.** No script or build step of
  either repository is used. The tests run with `ffi` off; it is on only
  in the profile of `script/mldsa65-vectors.sh`, where the tests call this
  folder's own signer script, which calls OpenSSL.
- **The second builds only through the compiler's IR pipeline**, as in its
  own project; `foundry.toml` builds it and its wrapper that way and
  nothing else.

## Keeping track of the sources

The three repositories go on after the commits above, and a copy does not
follow them. So this folder records what it holds and when its sources
were last looked at.

- **`SOURCES`** is the list: for each source its repository, the commit the
  files were copied from, the paths copied, the paths that were read to
  write code here, and the commit of its main branch at which its history
  of those paths was last reviewed.
- **`check-upstream.sh`** asks three questions of it. Is each copy, byte
  for byte, its source's at the commit it was copied from? Has a source
  changed one of the paths since the last review? Does the draft of
  EIP-8141 still pin the commit the hash-based scheme is taken from?
- **CI asks them once a week**, and on a pull request that changes this
  folder (`.github/workflows/third-party.yml`). A red run on the schedule
  is no fault of this repository: a source has moved. Someone then reads
  what changed, writes it in the table below, decides whether the copy or
  the code written from it has to follow, and moves "reviewed at" in
  `SOURCES`.

Reviewed on 2026-12-06 (UTC) `[V: the script's run that day, and each
source's history of the paths]`:

| Source | Its main branch that day | What had changed in the paths |
|---|---|---|
| `eth-act/ml-dsa-fv` | at the commit copied from | nothing |
| `skalenetwork/mldsa-solidity` | at the commit copied from | nothing |
| `ethereum/EthLib` | `2e78be45eaf379dbcef4e97a659e470aac9b8bf2`, 1,226 commits later | **It removed leanSPHINCS on 2026-12-04**, in `037d772f68b8e61413f2e7972567362d26148eff`: the definition, its proofs and these test vectors. The reason it gives is that the work that used them now lives in another repository, so nothing there needs them. Before that the definition's files changed in nine commits and the vectors in none, so what the scheme signs and accepts did not change. **The draft of EIP-8141 still pins the commit copied from**, where all of it is |

What follows for the hash-based check: it is the scheme as the draft pins
it today, and the copy here is that pin's. The definition has no place on
that repository's main branch any more.

**Where the scheme lives now** `[V read on 2026-12-06, at
`efe5a080c1738b5f2aff34677fea49957074f5aa` of that repository]`:
`leanEthereum/leanVM` (Apache-2.0), the repository the removal names.
Nothing is copied from it; `SOURCES` watches three of its paths.

| There | What it is |
|---|---|
| `doc/lean_sphincs/main.tex` | the scheme's specification as a document |
| `crates/lean_sphincs` | an implementation in Rust: key generation, signing and verification |
| `formal/lean_sphincs` | a formalization in Lean |
| `crates/lean_sphincs/tests/lean_sphincs/ethlib` | a copy of the same test vectors, with the list of their hashes |

- **The same scheme, by its vectors:** the hashes that copy lists for its
  vectors are the hashes the copy here lists for its own, file for file. So
  what is signed and accepted there is what `LeanSphincsCheck` accepts.
- **The same parameters, by its own description:** Keccak-256, 24 FORS
  trees, three layers of heights 8, 8 and 10, a key of 32 bytes, a signature
  of 7,740, a verification of 515 permutations.
- **The draft of EIP-8141 does not name it.** It still pins the commit of
  `ethereum/EthLib`; the weekly run says when that pin moves, and when one
  of the three watched paths changes.

Reviewed again on 2026-12-07 (UTC), after the weekly run of that day went
red on a watched path `[V: the run of 2026-12-07 17:28 UTC, and each
source's history of the paths]`:

| Source | Its main branch that day | What had changed in the paths |
|---|---|---|
| `ethereum/EthLib` | `9f9fbc381d222ecfa658f88d481e8e6ad735456c`, 75 commits later | nothing; the draft of EIP-8141 still pins the commit copied from |
| `leanEthereum/leanVM` | `b813e6792f81be77b6b6bef8baae539a0426fe48`, 10 commits later | **`formal/lean_sphincs` only.** The formalization now states the schemes on bytes: messages, keys and signatures are byte vectors, with their layouts and decoders added to its trusted base and each decoding proved a bijection, so its games are equivalent to the earlier ones (`471cdc5`, #1037 there); the rest is a faster build and a reorganization of the same proofs (`7784c66`, #1042 there, and earlier commits). `crates/lean_sphincs` and `doc/lean_sphincs` did not change, so the scheme as implemented and specified there did not either |

What follows here: nothing to follow. `LeanSphincsCheck` takes the scheme
of the draft's pin, and the vectors the copy here holds are unchanged.
