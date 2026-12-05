# Code and test vectors of other parties, used by the hybrid test

Files copied unchanged from three repositories, for the experiment in this
folder only. Nothing here is deployed by this project, and no code among
them is audited. Each keeps its own licence, which is beside it.

| Folder | From | Commit | Licence | What is used |
|---|---|---|---|---|
| `eth-act-ml-dsa-fv/` | [`eth-act/ml-dsa-fv`](https://github.com/eth-act/ml-dsa-fv) | `2483b01eba979610fc845ce617af61fb5df93401` | Apache-2.0 | `MlDsaOpt/65/opt.hex`: frozen EVM bytecode that verifies an ML-DSA-65 signature, proved in Lean 4 in that repository to compute `ML-DSA.Verify` of FIPS 204 with a gas bound. And two files of vectors from `vectors/mldsa65/`: `calldata.txt`, its 57 test calls, and `acvp_internal.txt`, the 30 rows of NIST's ACVP vectors for ML-DSA-65 that need no externally computed digest |
| `skale-mldsa-solidity/` | [`skalenetwork/mldsa-solidity`](https://github.com/skalenetwork/mldsa-solidity) | `088fee22dcacfc788fbf79bcc1b62daf4f26a5cf` | MIT | `src/MLDSA.sol` and the file of types it imports: a Solidity library that verifies ML-DSA, here as the second opinion on what the first accepts and refuses |

| `ethereum-ethlib/` | [`ethereum/EthLib`](https://github.com/ethereum/EthLib) | `f0e41b61ed6349f7ae35e8a4528c7da847bf27a8` | CC0-1.0 | **Test vectors only**, `tests/cryptography/sphincs/`: the cases of key generation, signing and verification of leanSPHINCS, with the files that describe their format. No code is taken: the scheme's definition in its `Cryptography/Sphincs` module was read, and `src/LeanSphincsCheck.sol` and the tests' signer are written here from it |

- **Unchanged, and checked.** `SHA256SUMS` lists every file; CI runs
  `sha256sum -c SHA256SUMS` in this folder (on a Mac: `shasum -a 256 -c
  SHA256SUMS`). To compare with the source: check out the commit above and
  hash the same paths.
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
