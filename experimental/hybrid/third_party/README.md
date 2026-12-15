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

Reviewed on 2026-12-13 (UTC) `[V: the script's run that day, each source's
history of the paths, and the draft of EIP-8141 as it reads that day]`:

| Source | Its main branch that day | What had changed in the paths |
|---|---|---|
| `eth-act/ml-dsa-fv` | at the commit copied from | nothing |
| `skalenetwork/mldsa-solidity` | at the commit copied from | nothing |
| `ethereum/EthLib` | `dc1c182e240130c0a42a2890be740105758b84af` | nothing in the paths, which it removed on 2026-12-04; **the draft no longer pins it** |
| `leanEthereum/leanVM` | `05d8a464e96ee79132fdfc3ca9323ea6b427f76f` | **a new parameter set** for leanXMSS and leanSPHINCS, its #1076 (`ae8153db6b1d4e1baa47e4921bbf64352d99e7f0`, 2026-12-11): 18-byte hash values, keys and messages of 36 bytes, signatures of 5,646 bytes (7,740 before), 143 bits (127), at most 340,000 signatures for a key, in the one profile it keeps: the same change drops the automated profile (about 1.18 billion before), and earlier keys and signatures no longer verify; and the formal statement's CI (`7456d33ce9522dea8bc8d0d9f7f2cffc40241cfc`, 2026-12-12) |

**The draft pins another repository now** `[V the draft read on
2026-12-13]`: leanSPHINCS "specified in `formal/Scheme/Spec.lean` of the
ethereum/lean-sphincs repository at commit
`e03316dff00781c6e11a9ddaba15d3f6b63a87d5`", the new parameter set: a
36-byte key, a 5,646-byte signature, the 32-byte hash followed by four zero
bytes as the message, checked by a protocol verifier at 21,200 gas.
`SOURCES` watches that repository now, and the script's third question
reads that pin. The repository says of itself that it is under audit and
may change; it carries the normative specification in Lean, a reference
signer in Python and a reference verifier in Solidity, whose README gives
at most 82,952 gas for a check `[V its README at the pinned commit]`.
Nothing is copied from it. Between the pin and its main branch that day,
eleven commits changed the reference verifier's generator, its tests and
its gas record, not the specification and not the verifier's source.

**What follows for the hash-based check here:** it is the superseded
version, the one the draft pinned until 2026-12-11. It checks that version
correctly, against that version's vectors, and checks no signature of the
draft's present version: the key, the message and the signature are of
other lengths, and the parameters differ. Moving the check, the signer in
`signer/` and the CLI's `leansphincs` keys to the new version is a piece
of work of its own, not done here. Until then the hash-based option is the
earlier version; the agent's default second key is an ML-DSA-65 key in the
chip (#443), which this does not touch.

**The limit on one key's signatures** `[V the draft, and the pinned
commit's README and formal/Scheme/Spec.lean, read on 2026-12-15]`: the
draft gives two, by the profile fixed when the key is made, 340,000 for
the standard profile and 32,610,000 for the automated one, and its
verifier treats both alike. The pinned repository gives the same two, as
"standard users" and "automated users" (`Profile.limit`). leanVM's #1076
above gives 340,000 alone, because it keeps the standard profile only;
the review of 2026-12-13 took that figure. Nothing counts the signatures:
the draft leaves the count to the signer. For an agent's key, which signs
every operation, the profile decides `[I]`: at one operation a minute the
standard profile's 340,000 are spent in about eight months, the automated
profile's 32,610,000 in about sixty years. A signer moved to the new
version makes an agent's key of the automated profile.


Reviewed on 2026-12-15 (UTC) `[V: the script's run that day, each
source's history of the paths, and the draft of EIP-8141 as it reads that
day]`:

| Source | Its main branch that day | What had changed in the paths |
|---|---|---|
| `eth-act/ml-dsa-fv` | at the commit copied from | nothing |
| `skalenetwork/mldsa-solidity` | at the commit copied from | nothing |
| `ethereum/EthLib` | `03956647e46875290b48bd29edad8aa3c193f16a` | nothing in the paths |
| `leanEthereum/leanVM` | `bc52cb9742ab423a57ce3322114b0e38b413270f` | nothing in the watched paths |
| `ethereum/lean-sphincs` | `27c690a43fef4df2077002ab50bbbd0fd5c79f49` | **another parameter set**, its #90 (`b8baf1bfaf5037632236cad4cb3479dfc36985fb`, 2026-12-14), in the specification and the reference verifier: 20-byte hash values, keys and messages of 40 bytes (36 at the pin), FORS of 17 trees (16), signatures of 6,772 bytes (5,646), 159 bits (143), at most 91,330 gas for the reference verifier's check (82,952), and limits of 130,687 signatures for a key of the standard profile and 33,981,680 for one of the automated profile (340,000 and 32,610,000) |

What follows here: nothing new. The draft still pins
`e03316dff00781c6e11a9ddaba15d3f6b63a87d5`, so the scheme it specifies is
the one the review of 2026-12-13 describes; the change is on the
repository's main branch, which says of itself that it may change while
under audit. The check here is of the superseded version either way.
Moving it waits for the draft to pin a version `[I]`: the main branch has
carried two parameter sets in four days.
