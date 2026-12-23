# The hybrid test: P-256 and one more signature

**An experiment.** It is on no mainnet. On Base Sepolia and on Arc testnet
its modules are deployed and an account ran on each, recorded under the
experiment's name
([`deployments/`](deployments/README.md)) and in none of the project's
deployments files. On BSC testnet its modules over the chain's own
post-quantum precompiles were deployed on 2026-12-21, recorded the same
way, and an account ran on them on 2026-12-22. No regular build of a command or an app
installs it: one test build of the CLI does, on a local chain and in that live run
(["In the CLI"](#in-the-cli-an-agent-with-two-keys)). The experiment's code
there is in no regular build of the CLI: what such a build keeps of it is
the refusal of a config that names a second key. Nothing here is audited.
It is the first step of what [`docs/POST_QUANTUM.md`](../../docs/POST_QUANTUM.md)
promises: to begin with a hybrid, the present P-256 signature together with a
second one, and to find out whether that is fit to be the project's
transitional scheme.

It lives outside `contracts/src` on purpose. Every contract there is a
deployable one with a `VERSION`, a place in the release tags and in the scope
of an audit (house rules 3 and 9). The contracts here are none of that.

## What is here

| File | What |
|---|---|
| `src/ISecondCheck.sol` | the second scheme's signature check, behind one interface |
| `src/HybridCheck.sol` | what the three modules share: a pair of keys, "both signatures or nothing", and the proof a second key gives before it is installed |
| `src/HybridValidator.sol` | the owner's side: a Kernel validator |
| `src/HybridRecoveryValidator.sol` | the same under its own address, for a cold recovery pair with one right: to change the root |
| `src/HybridSigner.sol` | the agent's side: a permission's signer, beside the policy |
| `src/HybridMigration.sol` | the owner's one operation that moves an existing account to these modules, on to others, or back |
| `src/MlDsa65Check.sol` | **ML-DSA-65 as the second scheme**: it asks a verifier that has the interface proposed for a built-in check |
| `src/LeanSphincsCheck.sol` | **the hash-based scheme of Ethereum's draft as the second scheme**: a verifier of leanSPHINCS written here from its specification |
| `src/P384Check.sol` | **P-384 as the second scheme, a switch and not a default**: ECDSA on the larger curve, through a library of another party ([P-384](#p-384-a-switch-for-one-reading)) |
| `src/SlhDsaArcCheck.sol` | **SLH-DSA through Arc's own precompile, on Arc only**: the NIST hash-based scheme, checked by the chain for about 230,000 gas ([SLH-DSA on Arc](#slh-dsa-through-arcs-precompile-on-arc-only)) |
| `src/BscPqCheck.sol` | **ML-DSA-65 or SLH-DSA through BNB Smart Chain's precompiles (BEP-736)**: one instance a scheme, checked by the chain for 9,000 or 30,000 gas ([BSC's precompiles](#ml-dsa-65-and-slh-dsa-through-bnb-smart-chains-precompiles)) |
| [`third_party/`](third_party/README.md) | two ML-DSA-65 verifiers of other parties, and the test vectors of the hash-based scheme's specification: copied unchanged with their commits, licences and hashes; no code among them is audited |
| [`MIGRATION.md`](MIGRATION.md) | **how an existing account is moved**: what the owner prepares, the operation, what must not be left behind |
| `test/StandInCheck.sol` | **a stand-in** for the second scheme, and a faulty check |
| `test/AccountSetup.sol` | the account as this project creates it today, for the tests |
| `test/HybridValidator.t.sol`, `test/HybridAccount.t.sol`, `test/HybridMigration.t.sol` | the tests of the mechanism and the migration, with the stand-in |
| `test/MlDsa65.t.sol`, `test/MlDsa65Account.t.sol` | the tests with ML-DSA-65: the two verifiers, the check, and an account the whole way |
| `test/vectors/mldsa65/`, `script/mldsa65-vectors.sh` | the ML-DSA-65 keys and signatures the tests read, made by a standard signer, and the script that makes them again |
| `test/LeanSphincs.t.sol`, `test/LeanSphincsAccount.t.sol` | the tests with the hash-based scheme: the specification's vectors, the check's rules, and an account the whole way |
| `test/P384.t.sol`, `test/P384Account.t.sol`, `test/vectors/p384/`, `script/p384-vectors.sh` | the tests with P-384: the check's rules, an account moved one key at a time, and the keys and signatures they read, made by a standard signer |
| `test/SlhDsaArc.t.sol`, `test/SlhDsaArcAccount.t.sol`, `test/SlhDsaVectors.sol`, `test/vectors/slhdsa/`, `script/slhdsa-vectors.sh`, `script/slhdsa-arc.sh`, `script/slhdsa-arc-forge.sh` | the tests with SLH-DSA: the check's rules and an account the whole way, with Arc's precompile stood in, or under Arc's own rules with Arc Foundry; the keys and signatures they read, made by a standard signer; and the script that asks Arc testnet's precompile about the same files |
| `test/BscPqCheck.t.sol`, `test/BscMlDsa65Account.t.sol`, `test/BscPqVectors.sol`, `test/vectors/bsc-openssl/` | the tests with BSC's precompiles: the check's rules with the precompiles stood in, the ML-DSA-65 account test with the check in the verifier's place, and, with `BSC_TESTNET_RPC` set, the check's code run by BSC testnet's own node; a key and a signature of each scheme OpenSSL made |
| `test/LeanSphincsSigner.sol` | the tests' own signer of the hash-based scheme, run inside the EVM; test code, held to the specification's known answers |
| `signer/` | **a signer of the hash-based scheme outside the EVM**, in Rust: key generation and signing, held to the same known answers; `test/vectors/leansphincs/` is a key and a signature it made |
| `script/DeployHybrid.s.sol`, [`deployments/`](deployments/README.md) | **the deployment for a live run on a test network**: the owner's and the recovery's validators over ML-DSA-65 (its verifier deployed from `third_party/eth-act-ml-dsa-fv` as it is), the agent's signer over the hash-based scheme; the record per chain. `script/DeploySlhDsaArc.s.sol`, on Arc only: the check over Arc's SLH-DSA precompile and the three modules over it, added to Arc's record. `script/DeployBscPq.s.sol`, on BSC testnet only: the two checks over BSC's precompiles and the three modules over the ML-DSA-65 one, in a record of its own; deployed there on 2026-12-21, and an account ran on them on 2026-12-22. Installed by no regular build of a tool |
| outside this folder: `signer/crates/agent-signer`, the feature `hybrid-experimental` | **the CLI moves an account to pairs and back, and signs as its owner, its recovery and its agent with two keys**, in a test build: on a local chain, and on Base Sepolia, Arc testnet and BSC testnet ([below](#in-the-cli-an-agent-with-two-keys)) |

## The mechanism

- **Both, or nothing.** A module accepts a hash only with two signatures of
  it: the P-256 key's, as the present modules check it, and a second key's,
  checked by the second scheme. Breaking one scheme, or holding one key, is
  not enough.
- **The second scheme is fixed per instance.** Another scheme is another
  instance of the module. An account moves to it as it moves to any module
  today: the owner's `changeRootValidator` for the owner's and the recovery
  key, the owner's rotation of the permission for the agent's. The address
  does not change.
- **The mandate is untouched.** `AgentPolicy` judges what is signed, not how.
  The hybrid signer stands where `P256Signer` stands.
- **ERC-7562.** Validation may read no storage but the account's own, and a
  post-quantum public key may be thousands of bytes. So the account stores the
  hash of the second key (three words in all, under the account's key), and
  each signature carries the key. The second check holds no state and is
  called by STATICCALL.
- **A second key signs before it is installed.** A pair goes in only with the
  second key's signature of a digest that names the chain, the module, the
  account (and the permission) and both keys. A second key that cannot sign
  would lock what it is installed for: two keys are two ways to lose access.
- **A bad signature is a refusal, not a revert.** The signature is taken
  apart by hand; a second check that reverts, or answers with anything but
  the one word `true`, refuses.

## The second scheme: a stand-in, ML-DSA-65 and a hash-based scheme

**The mechanism and the migration are tested with a stand-in.**
`test/StandInCheck.sol` is ECDSA on secp256k1, the one other scheme the
test framework can sign with. It stands where a post-quantum check does,
behind the same interface, so that every rule of the mechanism can be
broken and tested cheaply.

**One real post-quantum scheme is behind that interface too: ML-DSA-65**
(FIPS 204), the lattice scheme, at the smaller of the two sizes a hardware
key store offers today `[V 2026-12-05, the maker's developer documentation
cited in [`docs/POST_QUANTUM.md`](../../docs/POST_QUANTUM.md)]`.

- **`MlDsa65Check`** hands the key, the signature and the 32-byte hash to
  a verifier with the interface proposed for a built-in check (EIP-8355):
  `publicKey ‖ signature ‖ message` in, one word out. If such a check
  comes, the call is the same; the constructor's test that the verifier
  holds code would have to go, since a built-in check holds none at its
  address.
- **The verifier is another party's**, and so is a second one to compare
  it with ([`third_party/`](third_party/README.md)). Neither is audited.
- **The signatures are a standard signer's**: OpenSSL signs the 32 bytes as
  pure ML-DSA with an empty context, which is what a hardware key store
  does with a message.
- **One signature is a hardware key store's.** A fresh ML-DSA-65 key made
  in a Secure Enclave, by the system's ordinary call, signed a 32-byte
  message, and both verifiers accept the signature as they accept the
  software signer's `[V 2026-12-06: run on an Apple M1, macOS 27.2.1]`.
  `script/se-mldsa65.swift` is the program; the key store signs with fresh
  randomness, so `test/vectors/mldsa65-device/` holds that one run's key and
  signature as they came.
- **The test framework cannot sign ML-DSA**, so the signatures are files.
  `script/mldsa65-vectors.sh` makes them again (it needs OpenSSL 3.5 or
  later); a plain `forge test` only reads them.

**And the other family: a hash-based scheme, leanSPHINCS**, the one the
draft of EIP-8141 names for accounts
([`docs/POST_QUANTUM.md`](../../docs/POST_QUANTUM.md)). It is stateless,
its only hash is Keccak-256, a key is 32 bytes and a signature 7,740.

- **The draft makes it a check of the protocol itself.** `LeanSphincsCheck`
  is the same check as a contract, so that it can stand behind the hybrid
  today: 491 hashes, whatever is signed.
- **The verifier is written here**, from the scheme's definition in the
  `Cryptography/Sphincs` module of `ethereum/EthLib` at the commit the draft
  pins. No code of that repository is used.
- **That repository's test vectors hold it to the scheme**
  ([`third_party/`](third_party/README.md)): its three valid signatures are
  accepted and its twenty-two tampered or wrong ones refused.
- **The tests sign inside the EVM.** `test/LeanSphincsSigner.sol` is key
  generation and signing as that module defines them, about half a million
  hashes a signature. It gives the specification's known answers byte for
  byte: the same key from the known seed, and the same 7,740 bytes for the
  known message, which an independent implementation also produced. It is
  test code: the secret is its argument.
- **A signer outside the EVM** is in [`signer/`](signer/src/lib.rs), in
  Rust: the same key generation and signing, written here from the same
  definition, with one dependency, the Keccak crate this repository already
  uses. It gives every known answer of the specification's vectors byte for
  byte (two keys, three signatures) and refuses their four inputs of a wrong
  length `[V 2026-12-06, `cargo test` in `signer/`]`. The check on chain
  accepts a signature it made, and the tests' signer makes the same bytes of
  the same seed and message. On CI's Linux runner a key takes about 0.2
  seconds to make and a signature about 0.4 `[V 2026-12-06, the `hybrid`
  job of run 47649005577: 219 ms and 435 ms]`. It takes the seed as bytes
  and stores nothing: where a seed is kept is not built.
- **A key is for at most 2^30 signatures**, and nothing in the scheme counts
  them `[V the module's README]`.

### What the two schemes cost

Measured by the tests `[V 2026-12-05, `forge test -vv`]`. Gas is that of
the call named, on the Osaka rules the folder builds for.

| What | P-256 alone | P-256 and ML-DSA-65 | P-256 and the hash-based scheme |
|---|---|---|---|
| One check of the second signature, the key passed in the call | | 3,552,387 gas by the proved verifier; 9,142,591 by the second one | 168,088 gas |
| An agent's operation under its mandate, the bundler's call | 292,312 gas | 3,855,998 gas | 506,794 gas |
| An owner's operation, the bundler's call | | 3,805,769 gas | 447,412 gas |
| A signature | 64 bytes | 5,472 bytes: the two P-256 words, the key of 1,952 bytes and its signature of 3,309 | 7,968 bytes: the two P-256 words, the key of 32 bytes and its signature of 7,740 |
| Moving an account of three keys to the hybrid, one operation | 897,776 gas with the stand-in | 11,593,757 gas | 1,598,846 gas |

- **With ML-DSA-65 an operation costs about thirteen times today's**, and
  almost all of it is the one check. The check runs in validation, so an
  operation needs a verification gas limit above it; the tests give
  5,000,000.
- **With the hash-based scheme it costs less than twice today's**, and its
  signature is half as long again as ML-DSA-65's. Its check is cheap in the
  EVM because it is only Keccak-256, which the EVM has as one instruction.
- **The cost of the hash-based scheme is on the signer**: about half a
  million hashes a signature, and a key that is the root of a tree of 1,024
  one-time keys. No secure chip found signs it
  ([`docs/POST_QUANTUM.md`](../../docs/POST_QUANTUM.md)); the lattice scheme
  is the one a hardware key store offers. That is the gap between the two
  families, now in numbers.
- **A transaction may use 16,777,216 gas (EIP-7825).** One ML-DSA-65 check
  fits four times over; the migration of three ML-DSA-65 pairs fits, and an
  account with more permissions needs it split
  ([`MIGRATION.md`](MIGRATION.md)).
- **The key travels in every signature**, since the account stores only
  its hash: 1,952 bytes with ML-DSA-65, 32 with the hash-based scheme.

### Under a bundler's validation rules

`script/erc7562-trace.sh` moves an account to the split in a test, puts its
state on a local chain, runs the bundler's call for one operation of the
owner and one of the agent, and traces each under the validation tracer of
a rule-enforcing bundler ([`scripts/erc7562`](../../scripts/erc7562/README.md),
traces 12 and 13) `[V 2026-12-06]`.

| Operation | The rule checker as it is | With the P-256 precompile allowed |
|---|---|---|
| The owner's: P-256 and ML-DSA-65, the verifier a contract asked by STATICCALL | refused: it takes the P-256 precompile for a contract that is not deployed | passes |
| The agent's: P-256 and the hash-based scheme, under its mandate | the same | passes |

- **These are the verdicts this project's operations get today.** The second
  check adds nothing the rules refuse: the modules read only the account's
  own storage, and the verifiers read none.
- **Both calls succeed on the local chain's node**, not only in the test
  framework's EVM.
- **The gas an operation may ask for is a bundler's setting, not a rule.**
  The bundler pinned in that folder allows 16,000,000 gas a bundle by
  default `[V its options]`; the owner's operation here asks for about
  7 million in all, of which ML-DSA-65 uses under 4.

### One account, two second schemes

Each module instance has its own second check. So one account can have the
owner's and the recovery pair on one scheme and the agent's on another, and
the migration installs the three as it installs any `[V 2026-12-06,
test_split_theOwnerOnMlDsa65AndTheAgentOnTheHashBasedScheme]`.

| The owner and the recovery on ML-DSA-65, the agent on the hash-based scheme | |
|---|---|
| Moving the account of three keys, one operation | 8,317,465 gas |
| An owner's operation | 3,816,853 gas |
| An agent's operation under its mandate | 527,814 gas |

On Base Sepolia, in the live run of this split `[V 2026-12-07]`: one check
of the second signature costs about 3,548,600 gas for ML-DSA-65 and about
191,500 for the hash-based scheme, and its key and signature in calldata
about 85,000 and 125,100 more; the owner's move took 7,592,240 gas, the
agent's move signed by the owner's pair 4,392,882, and an agent's operation
with its pair 489,556 ([`deployments/`](deployments/README.md#the-live-run-on-base-sepolia-2026-12-07)).

- **The dear check falls on the key that signs seldom**, and the cheap one
  on the key that signs every operation.
- **The owner's second key is of the scheme a hardware key store offers.**
  The agent's is of the scheme no secure chip found signs: it would be held
  in software, beside the chip that holds the agent's P-256 key `[I]`. The
  pair still needs both, so the chip's key stays the guard today; the
  second key answers only the day P-256 is broken.
- **Each key is refused by the other's module**: the agent's hash-based key
  on the owner's validator, the owner's ML-DSA-65 key on the agent's
  signer.
- Whether a split is the transitional scheme is not decided here.

**The agent's second key in the chip, the default since 2026-12-12.** The
owner chose against the split's reasoning for the agent: its second key is
an ML-DSA-65 key that the Secure Enclave makes and holds, as the owner's
is, under `HybridSigner` over `MlDsa65Check` (`hybridSignerMlDsa65`). The
reason is the day P-256 falls: the hash-based seed is then a key in a file
(the seal below rests on P-256), while a key in the chip still cannot be
carried away. The price is gas: an agent's operation costs 3,856,070 gas
with ML-DSA-65, against 527,870 with the hash-based key and 292,312 today
`[V test_account_movesToMlDsa65AndWorksOnBothSignatures,
test_split_theOwnerOnMlDsa65AndTheAgentOnTheHashBasedScheme]`. `key second`
without `--scheme` makes the ML-DSA-65 key; the hash-based key stays an
option for small mandates, under its own name. On a device: an ML-DSA-65
key made by `key second` with no scheme signed an agent's operations on a
local chain, and the P-256 key alone was refused (run on an Apple M1,
macOS 27.2.1) `[V 2026-12-12,
the_agents_ml_dsa_key_in_the_enclave_signs_its_operations]`.

### P-384, a switch for one reading

A second curve instead of a post-quantum scheme: ECDSA on P-384 beside
P-256. It is worth something under one reading only, a classical attack
that breaks 256-bit curves and not 384-bit ones; against a quantum
computer it gives nothing, and if every curve is counted as broken it
gives nothing either (`docs/POST_QUANTUM.md`). Its one advantage is where
its key can live: a YubiKey's PIV applet, many TPMs (P-384 is mandatory
in the PC Client profile since version 1.04, and found in about four of
ten TPM firmwares in one survey) and Android's TEE sign it today; the
Secure Enclave, StrongBox and TROPIC01 do not `[I, the makers'
documentation]`. So it is built as a switch, not a default.

- **The check** is the `ECDSA384` library of Solarity's solidity-lib
  (MIT, copied unchanged into `third_party/`; its audit does not cover
  this file), behind the same interface as the other schemes. The key is
  `x ‖ y`, the signature `r ‖ s` with `s` in the lower half, the message
  the 32-byte hash.
- **What it refuses:** another hash, another key, any changed bit, the
  upper half of `s`, a malformed or short input (answered false, never a
  revert) `[V test/P384.t.sol]`; with one of the curve's constants changed,
  the standard signer's signature fails, which is how a test sees it.
- **What it costs.** One check: 8,708,802 gas, on chains that price
  MODEXP as Fusaka does. An account moved one key at a time, the agent's
  permission first, the owner's root last `[V
  test_account_movesToP384OneKeyAnOperation]`:

| Step | Gas |
|---|---|
| The agent's move to its pair, the owner on P-256 | 9,319,724 |
| The owner's move to its pair | 8,986,786 |
| An owner's operation, P-256 and P-384 | 8,837,708 |
| An agent's operation under its mandate, P-256 and P-384 | 8,931,161 |

- **A limit that follows from the cost.** Once the owner is on P-384, its
  operation checks one P-384 signature in validation, and an operation that
  also installs a P-384 key checks that key's proof in execution: 17,967,908
  gas, over the 16,777,216 one transaction may use since EIP-7825 `[V
  test_withTheOwnerOnP384_installingAnotherP384KeyIsOverTheCap]`. So the
  three keys cannot move in one operation, as they do with ML-DSA-65, and
  the owner moves last; after that, a new P-384 key for the agent or the
  recovery needs a second scheme cheaper than P-384 on the owner's side.
- **Not built:** the CLI's side (a `p384` scheme, keys on a YubiKey or a
  TPM) and a deployment. They wait for someone to need the switch.

### SLH-DSA through Arc's precompile, on Arc only

Arc verifies SLH-DSA-SHA2-128s (FIPS 205, SPHINCS+ as NIST standardized
it) in a precompile of its own, at
`0x1800000000000000000000000000000000000004`. Its interface in Circle's
node calls it experimental and advises pairing it with a classical
signature, which is what the hybrid always does `[V
contracts/src/pq/IPQ.sol of circlefin/arc-node at
205c9f2ef05b809e8fbf0026fae990075b122043]`. It is a hash-based scheme, so
it rests on SHA-256 and on no curve, and the chain checks it instead of
contract code.

- **The check** asks the precompile `verifySlhDsaSha2128s(key, hash,
  signature)`: the key SLH-DSA's 32 bytes, the signature its 7,856, the
  message the 32-byte hash, signed in FIPS 205's pure mode with an empty
  context. Only one word that is exactly 1 is yes. A key or a signature of
  another length is refused before the precompile is asked; a precompile
  that reverts, or answers 2 or two words, is no; and where there is no
  precompile, on every chain but Arc, the check answers false and never
  accepts `[V test/SlhDsaArc.t.sol]`.
- **What the tests can and cannot show.** The test framework's EVM has no
  such precompile, so the tests stand it in with a contract that answers
  yes for exactly the key, message and signature a standard signer made
  (the noble library, `script/slhdsa-sign.mjs`), and no for any change.
  That holds the check's encoding to the byte. Whether Arc's own
  precompile accepts those same signatures, `script/slhdsa-arc.sh` asks it:
  on Arc testnet on 2026-12-15 every one of the tests' 10 signatures
  verified as signed, and each was refused with one bit changed `[V]`.
- **Under Arc's own rules.** Arc Foundry (circlefin/arc-foundry, a fork of
  Foundry whose tools execute against the Arc EVM) runs the same tests with
  Arc's own precompile answering: `script/slhdsa-arc-forge.sh`, and a step of
  CI's hybrid job, which checks the release's archive against a pinned
  checksum first. The tests see which precompile is there by asking it about
  a zero key and signature (Arc's answers one word, an empty address
  nothing), and use the stand-in only where there is none. There the check's
  rules hold against the real precompile, every changed bit included; the
  two cases that replace the precompile's code exist only with the stand-in
  and are skipped `[V Arc Foundry v0.8.0-4, 2026-12-15]`.
- **An account the whole way, with the precompile stood in:** the owner's,
  the recovery's and the agent's keys moved to pairs of P-256 and SLH-DSA
  in one operation; then the owner's operation passes with both signatures
  and not with P-256 alone or another key's SLH-DSA signature; the agent's
  passes under its mandate, charged as before, and a call the mandate does
  not list is refused with both signatures `[V
  test_account_movesToSlhDsaAndWorksOnBothSignatures]`.
- **What it costs on Arc.** The precompile charges 230,000 gas plus 6 per
  32-byte word of message: 230,006 for one hash `[V the interface]`. A whole
  operation, under Arc's rules with its own precompile `[V
  test_account_movesToSlhDsaAndWorksOnBothSignatures, run by
  script/slhdsa-arc-forge.sh on 2026-12-15]`:

| Step | Gas |
|---|---|
| The account's three keys to pairs, one operation | 1,455,171 |
| An owner's operation, P-256 and SLH-DSA | 364,952 |
| An agent's operation under its mandate, P-256 and SLH-DSA | 391,101 |

  Measured in Arc's EVM on this machine, not on a live chain. A call
  of the precompile with a valid signature, sent as a transaction of its
  own, estimates at 382,552 gas on Arc testnet, its 7,856 bytes of calldata
  and the transaction's base included `[V cast estimate, 2026-12-15]`. The
  ML-DSA-65 check, run as contract code, takes millions: about 4.5 million
  gas of validation for an owner's operation above.
- **Each rule broken once:** with any non-zero answer taken as yes, the test
  of a precompile that answers 2 fails; without the length check, the
  test that a malformed input is refused without asking fails, the
  precompile having been asked five times.
- **The CLI's side** (`key second --scheme slhdsa`, `"secondKey":
  {"scheme": "slhdsa", "sealed": "<file>"}`). An SLH-DSA key cannot be held
  by the Secure Enclave, which signs ML-DSA and not SLH-DSA, so its seed is
  a program's secret sealed to the chip, as the leanSPHINCS seed is. It
  signs through RustCrypto's `slh-dsa` crate (`signer/src/slh_dsa.rs`: FIPS
  205's pure mode, an empty context, no added randomness; the crate's own
  README says it was never independently audited). From the same seeds it
  makes, byte for byte, the public keys and signatures of the tests' files,
  which another library made and Arc testnet's precompile accepted `[V
  signer/tests/slh_dsa.rs]`. The CLI names the Arc signer
  (`hybridSignerSlhDsaArc`) and refuses the config where the deployments
  file names none `[V an_slhdsa_second_key_is_a_sealed_seed_for_arcs_signer]`.
- **Deployed on Arc testnet** on 2026-12-15: the check and the three
  modules over it, each verified on chain to be the build's code
  ([`deployments/`](deployments/README.md#slh-dsa-on-arc-testnet-2026-12-15)).
- **Run live on Arc testnet** on 2026-12-16, with the CLI: an account's
  owner, recovery and agent moved to pairs of P-256 and SLH-DSA, and the
  agent paying 0.25 USDC with its pair; on the live chain the owner's move
  took 1,058,353 gas and the agent's payment 574,246 (operations' gas); the
  agent's P-256 key alone, or with another SLH-DSA key, is refused
  ([`deployments/`](deployments/README.md#the-slh-dsa-live-run-on-arc-testnet-2026-12-16)).
- **Not built:** an end-to-end run of the CLI with it in the tests: the
  CLI's local chain has no such precompile. Not traced under the bundlers' rules
  either: the rule checker's local chain has no such precompile. On Arc the
  precompile's address holds one byte of code, so a tracer sees a contract
  with code there, not an empty account `[V cast code on Arc testnet]`.

### ML-DSA-65 and SLH-DSA through BNB Smart Chain's precompiles

BNB Smart Chain's Hooke hard fork adds two precompiles (BEP-736): ML-DSA-65
(FIPS 204) at `0x0000000000000000000000000000000000000071` for 9,000 gas,
and SLH-DSA-SHA2-128s (FIPS 205) at
`0x0000000000000000000000000000000000000072` for 30,000. Each takes
`publicKey ‖ message ‖ signature`, with no selector and no lengths, exactly
5,293 or 7,920 bytes; the message is 32 bytes, verified in the standard's
pure mode with an empty context; the answer is one word, 1 for a valid
signature and 0 otherwise, never a revert `[V BEP-736 in bnb-chain/BEPs]`.
On BSC testnet Hooke came at 2026-12-21 06:30:00 UTC, first in block
149720805 `[V the client's ChapelChainConfig in bnb-chain/bsc at
51bc0a1158d93e30c02113d188dab676c4dd1c7f, and the block by its
timestamp]`. BSC itself has not activated it: its client names no time
for it there `[V]`, and an activation is expected in January 2027 `[I]`.
Until then the two addresses hold no code and answer nothing `[V cast code
and eth_call on BSC, 2026-12-21]`.

- **Our signers sign what the chain checks.** Every signer of the
  experiment signs the 32-byte hash in the pure mode with an empty context:
  OpenSSL for the tests' ML-DSA-65 keys, the Secure Enclave for the CLI's,
  and RustCrypto's crate for the CLI's SLH-DSA keys, which gives the noble
  library's bytes. On 2026-12-21 BSC testnet's precompiles accepted every
  signature of the tests' files: the 15 ML-DSA-65 signatures of
  `test/vectors/mldsa65`, the Secure Enclave's of
  `test/vectors/mldsa65-device`, and the 18 SLH-DSA signatures of
  `test/vectors/slhdsa`, which `signer/tests/slh_dsa.rs` holds the CLI's
  signer to, byte for byte `[V eth_call over
  https://bsc-testnet-rpc.publicnode.com]`. So nothing in a signer or the
  CLI changes; the phone signs no second key. The other way, a key and a signature of each scheme
  that OpenSSL 3.6 made for the precompiles (`test/vectors/bsc-openssl`) are
  accepted by the proved verifier `MlDsa65Check` asks, and by Arc's
  precompile for SLH-DSA `[V test_mlDsa65_ourSignersSignaturesAreAccepted;
  cast call on Arc testnet, 2026-12-21]`.
- **The check**, `BscPqCheck`: one contract, the scheme chosen at
  construction by the precompile's address, behind the interface every
  second scheme has; the modules are unchanged. It holds both lengths, since
  the parts are joined without lengths and another length would move the
  borders between them; it asks by STATICCALL, and only one word that is
  exactly 1 is yes. Where no precompile is, the empty answer is no: it never
  accepts there `[V test/BscPqCheck.t.sol]`.
- **What the tests can and cannot show.** The test framework's EVM has
  neither precompile, and a fork of BSC testnet in it has neither either: a
  fork brings the chain's state, not its precompiles. Forked after Hooke,
  the address answered nothing where the chain's node answered 1 `[V
  test_live_aForkOfTheChainHasItsStateAndNotItsPrecompiles]`. So in the
  framework's EVM the precompiles are stood in: ML-DSA-65 by a real
  verifier behind BEP-736's input (the proved verifier, asked in its own
  order), SLH-DSA by the inputs a standard signer made. And with
  `BSC_TESTNET_RPC` set, three tests have BSC testnet's node run the check's
  own bytecode against the chain's precompiles: an `eth_call` with the code
  put in place by a state override, nothing deployed and nothing sent. A
  plain `forge test`, as CI runs it, skips those three.
- **What it costs**, one check as a module makes it, priced by BSC
  testnet's node `[V 2026-12-21, test_live_theGasOfOneCheck]`:

| One check of the second signature | Gas |
|---|---|
| ML-DSA-65, `BscPqCheck` and the precompile | 16,759 |
| ML-DSA-65, `MlDsa65Check` and the proved verifier, run as contract code | 3,550,300 |
| SLH-DSA-SHA2-128s, `BscPqCheck` and the precompile | 39,574 |

  Of each, the precompile's own price is 9,000 or 30,000; the rest is the
  call around it and the input copied to memory. With ML-DSA-65 an owner's
  operation would then cost about 272,000 gas and an agent's under its
  mandate about 323,000, against 3.8 and 3.9 million with the verifier as
  contract code and 292,000 for an agent today `[I: the account tests'
  figures less the difference above]`. The signature's 5,473 bytes in the
  bundler's transaction are paid besides.
- **An account the whole way:** `BscMlDsa65AccountTest` runs
  `MlDsa65AccountTest` with `BscPqCheck` in the place of `MlDsa65Check`,
  the P-256 half unchanged: the three keys moved to pairs in one operation,
  then the owner's and the agent's operations pass on both signatures and
  are refused with P-256 alone or with another key's ML-DSA-65 signature
  `[V]`. The gas it prints is the stand-in's, which runs the verifier as
  contract code.
- **What the check refuses:** one byte changed in the signature, the
  message or the key; another key's signature; a key or a signature of
  another length, or the border between them moved by one byte, before the
  precompile is asked; an answer that is a revert, a 2, or two words; and
  no answer, where no precompile is. On the live chain, for three
  signatures of each scheme: each accepted as signed, and refused with one
  byte changed in the signature, the message or the key, or with a key one
  byte short `[V 2026-12-21, test_live_theChainsPrecompilesAnswerThroughTheCheck]`.
- **Each rule broken once**, ten breaks, each caught `[V 2026-12-21]`: the
  key's length not held; the signature's not held; any non-zero word taken
  for yes; an answer of any length read; the answer decoded without its
  length checked (it reverts where no precompile is); the input in
  EIP-8355's order, the hash last (caught in the framework, by the account
  test and by the live chain); another address taken for a precompile; the
  two schemes' lengths swapped; the deployment not held to BSC testnet; the
  agent's signer deployed over the SLH-DSA check.
- **Under a bundler's validation rules, a finding to check.** A bundler's
  tracer sees the check STATICCALL
  `0x0000000000000000000000000000000000000071` or
  `0x0000000000000000000000000000000000000072`: addresses that hold no code
  and are not among the precompiles ERC-7562 names (`0x1` to `0x11`, and
  P-256's). The rules allow a precompile only if it is known and accepted
  on the network (OP-062), and refuse a call to an address without code
  (OP-041) `[V ERC-7562 in ethereum/ERCs at
  cab9f75eaf10ffb30d4aa4b4f712e8324a24f4db]`. So a bundler that does not
  count BEP-736's two among BSC's precompiles would refuse the operation
  `[I]`. Whether the public bundlers on BSC do is not checked. The CLI's own
  `handleOps`, sent by the gas wallet with no bundler, is not affected. The
  rule checker of `scripts/erc7562` cannot trace it: its local chain has no
  such precompile.
- **The deployment**, `script/DeployBscPq.s.sol`, for BSC testnet only:
  made there on 2026-12-21 from commit
  `6f48c6e924c8641ef44c38dadcf73b16bea0d6de`. The code on chain is the
  build's, and each deployed check accepts the signature of
  `test/vectors/bsc-openssl` through the chain's precompile and refuses it
  for another hash `[V 2026-12-21]`
  ([`deployments/`](deployments/README.md#bsc-testnet-97-2026-12-21)).
  The modules are recorded under the names the CLI's test build reads for
  an `mldsa65` key, so it can sign for them as it signs for the verifier's:
  the signatures are the same. Its gas allowance for that check, 4.2
  million, is then far above the need; not changed. No modules over the
  SLH-DSA check: the CLI names its SLH-DSA modules for Arc
  (`hybridSignerSlhDsaArc`), and would neither use nor refuse as a
  mandate's target a signer recorded under another name.
- **Run live on BSC testnet** on 2026-12-22, with the CLI: an account
  created as today, its owner, recovery and agent moved to pairs of P-256
  and ML-DSA-65; then the owner's pair moved the agent's mandate onto the
  agent's pair, and the agent acted with it. Each of the five ML-DSA-65
  signatures was checked by the chain's precompile through `BscPqCheck`, at
  12,811 gas a check; the owner's operation on its pair took 694,328 gas
  and the agent's 298,046 (operations' gas). The node's call trace leaves
  calls to precompiles out; its opcode trace shows each check's STATICCALL
  to `0x0000000000000000000000000000000000000071` answering 1. Sent by the
  gas wallet's `handleOps`, no bundler; the CLI was a local build, never
  pushed, of #536 and #544 merged
  ([`deployments/`](deployments/README.md#the-live-run-on-bsc-testnet-2026-12-22)).
- **Not on BSC itself.** The experiment is on no mainnet. Deploying it on
  BSC would need Hooke there, and a decision.
- **Not built:** the CLI's SLH-DSA keys on BSC; an SLH-DSA account test
  through this check (the mechanism is the one Arc's account test runs).
  Not shown: an operation through a public bundler on BSC, so the finding
  above stays open.

## What the tests show

`forge test` in this folder: 85 tests, and four more that are skipped: one that only writes files for the trace below, and three that ask BSC testnet's node and run with `BSC_TESTNET_RPC` set [V 2026-12-21]; `cargo test` in `signer/`: 6 tests [V 2026-12-15].

- **The migration.** An account with an owner key, a recovery key and an
  agent under a mandate, all on P-256, is moved to the hybrid by one
  operation of its present owner key. The mandate starts from what it had
  spent. The same step moves the account on to another scheme, and back.
  Five things a plan must not leave are each shown as the hole they are.
  The page is [`MIGRATION.md`](MIGRATION.md).

- **The owner's side.** One account, through the EntryPoint and Kernel, is
  moved from `P256Validator` to the hybrid by one operation signed with the
  present key, and on to a second instance of the hybrid. The address is the
  same throughout, and the funds with it. Once the hybrid is root the P-256
  signature alone moves nothing. The present validator is then taken off the
  account: left installed, it is a door that needs the P-256 key alone.
- **The agent's side**, on an account set up as this repository's own tests
  set it up, with the real `AgentPolicy`. The owner's rotation moves the
  permission to the hybrid signer. The agent then needs both signatures, the
  policy charges the operation against the budget as before, and a call the
  mandate does not list is refused with both signatures.
- **The recovery.** A hybrid recovery pair, installed with the one right to
  change the root, makes itself root and moves the account to the pair of a
  new device. Neither half of the pair does it alone, the pair moves nothing
  else, and it vouches for no message.
- **The hash-based scheme.** The check accepts the three valid signatures
  of the specification's vectors and refuses the twenty-two others. It
  refuses any flipped bit of the key or the signature, and any other
  message (fuzzed). It refuses a signature whose hashes all fit together
  but whose counter, on one layer, makes no codeword: the rule that keeps a
  signature from being turned into another. It refuses a signature made
  under a key whose root differs from the tree's own in one bit, which only
  the last comparison can refuse. The tests' signer gives the
  specification's known answers. And an account moved to P-256 with the
  hash-based scheme works through the EntryPoint and Kernel: the owner's
  operation, the agent's under its mandate, and the refusals of each half
  alone.
- **ML-DSA-65.** The second verifier gives NIST's verdict on each of the 30
  rows of NIST's own vectors that need no externally computed digest. The
  proved verifier has no context in its interface, so it can be asked the
  one of them with an empty context, and gives NIST's verdict there. It
  answers its repository's 57 vectors as the standard does, and the second
  verifier gives the same verdict on each. A signature a standard signer
  made is accepted by both; another
  hash, another key and any flipped bit of the key or the signature are
  refused by both (fuzzed). A key and a signature made in a hardware key
  store are accepted by both. The hybrid over it takes both signatures or
  nothing. And an account as this project creates it today is moved to
  P-256 with ML-DSA-65 through the EntryPoint and Kernel, then works: the
  owner's operation, the agent's under its mandate, and the refusals of
  each half alone.
- **The modules alone:** install and its refusals, each half alone refused,
  the two signatures of different hashes refused, malformed input and
  arbitrary bytes refused without a revert (fuzzed), a flipped bit refused
  (fuzzed), a faulty second check refused.

Each rule was broken once on purpose and a test caught it, thirty-eight breaks
[V 2026-12-05]. Twelve in `LeanSphincsCheck`: the two lengths not held; the
digits' sum not checked; the codeword verdict of the bottom layer dropped,
of the middle one, of the top one; the top tree's root not compared with the
key's, or compared in its last byte only, in its first byte only, or without
its middle bits; the message left out of the digest; the randomizer left out
of it; a FORS leaf's index not the digest's. A comparison of part of the
root is not found by flipping bits: a changed signature seldom gets that far,
since below the top layer the codeword rule refuses it first. The test for
it has the signer make a signature under a key whose root differs in one
bit, and it tries four of the 128 bits. Five in `MlDsa65Check`: the two lengths not held; any word
but zero taken for a yes; an answer of any length read; the hash left out
of what the verifier is asked; a verifier without code accepted. Ten in the
modules: the second signature not checked; the P-256
one not checked; any second key taken instead of the account's; a second key
installed without having signed; the validator's install digest not naming the
account; a faulty check's answer decoded as a bool; the signer's install
digest not naming the permission, or the account; the P-256 signature alone
taken; the recovery pair vouching for messages. Eleven in the migration, listed
in [`MIGRATION.md`](MIGRATION.md).

## In the CLI: an agent with two keys

The first step of the tools: the project's own command line signs as an
agent with a pair, its P-256 key and a second key of the hash-based scheme,
under a permission whose signer is `HybridSigner` over `LeanSphincsCheck`.
On a local chain, in a test build `[V 2026-12-06,
an_agent_signs_with_two_keys_under_the_hybrid_signer, among the CLI's
local-chain tests]`.

- **Behind a build feature, `hybrid-experimental`, that no regular build
  has.** A build without it refuses a config that names a second key, at
  once and with the reason `[V a_second_key_is_refused_by_a_regular_build]`;
  that refusal is all it holds of the experiment: neither `owner hybrid`
  nor `key second` is among its commands
  `[V the_experiments_commands_are_not_in_a_regular_build]`, and the
  experiment's code is not in its binary
  `[V the_experiments_code_is_not_in_a_regular_build]`.
  The crates.io copy of the CLI does not carry the feature.
- **The config names the second key:** `"secondKey": {"scheme":
  "mldsa65", "secureEnclave": "<label>"}`, the key `key second` had the
  enclave make (the default), or `{"scheme": "leansphincs", "sealed":
  "<file>"}`, the file `key second --scheme leansphincs` made (below), or
  in a test build `"software": "0x…"`; on Arc also `{"scheme": "slhdsa",
  "sealed": "<file>"}` ([SLH-DSA on Arc](#slh-dsa-through-arcs-precompile-on-arc-only));
  and the deployments file names the signer module for the scheme,
  `hybridSignerMlDsa65`, `hybridSignerLeanSphincs` or
  `hybridSignerSlhDsaArc`. No deployments file of the project names one;
  the experiment's own record names those on the test networks
  ([`deployments/`](deployments/README.md)).
- **The owner installs the pair on an existing account** (`permission add`
  or `rotate`, with `account` pinned). The second key signs the module's
  install digest first, and the module installs nothing without it; so the
  test also holds the digest the CLI builds to the module's own. An
  account is not created on the pair: the digest names the account.
- **The agent's operation carries both signatures of its hash**, and
  validation is given the gas for the second check. With another second
  key, or with the P-256 key alone, the operation is refused, and
  `permission show` says which key the chain holds.
- **No hybrid signer is a target of a mandate**, whichever scheme it checks,
  as the P-256 signer is not: an agent that could call it could swap its own
  keys. The CLI refuses each signer the deployments file names, one per
  scheme (`hybridSignerLeanSphincs`, `hybridSignerMlDsa65`,
  `hybridSignerSlhDsaArc`), before anything is signed `[V 2026-12-15,
  no_mandate_targets_the_hybrid_signer_of_any_scheme]`.

**Where the second key is kept.** An ML-DSA-65 key (the default) is made
and held by the Secure Enclave (`secondKey.secureEnclave`, its label): it
signs there and never leaves it, as the agent's P-256 key does. No key
store signs the hash-based scheme, so its seed is a secret of the program,
in one of two places:

- **Sealed to an Apple Secure Enclave** (`secondKey.sealed`).
  `agent-signer key second --scheme leansphincs --out <file>` takes a seed
  from the system's random source, has the enclave make two keys of its
  own, a P-256 key-agreement key and an ML-KEM-768 key, encrypts the seed
  so that opening it needs both (HPKE, RFC 9180, in its PSK mode: P-256,
  HKDF-SHA256, AES-256-GCM, the pre-shared key the secret ML-KEM-768
  encapsulates to the second key; macOS 26 or later), and writes the file,
  mode 0600, never over another. A break of P-256 alone does not open a
  copy of the file, nor a break of ML-KEM alone `[V 2026-12-12,
  a_sealed_second_key_signs_an_agents_operations, run on an Apple M1,
  macOS 27.2.1; the property is by construction of the PSK mode, and is not
  tested by damaging a key]`. A file sealed before 2026-12-12 to the P-256
  key alone (version 1 of the file) still opens, so that its key can be
  replaced (`MIGRATION.md`, "Losing a key"). It prints the second key's public key and the
  line for the config. To sign, the CLI has the enclave open the file; the
  seed is then in the process's memory, in a buffer wiped when it is
  dropped. The copies the Swift side makes on the way are zeroed after use;
  the copies CryptoKit makes inside itself are not ours to reach. The file's form, and the enclave key's blob in it, are checked
  before anything reaches the enclave, as for a key file (#78).
- **In the config, in the clear** (`secondKey.software`): what a test build
  allows and nothing else does (`insecure-software-keys`, the rule for a
  software key of any kind).

**What sealing holds, and what it does not.** The file is of no use on
another machine: only this machine's enclave opens it, and only while the
machine is unlocked (the key is made with that access rule,
`kSecAttrAccessibleWhenUnlockedThisDeviceOnly`, as the agent's P-256 key
is) `[V source, swift/SecureEnclaveShim.swift]`. On this machine it is held as the agent's P-256 key file is:
a process of the same user that can read the file can have the enclave
use the key. The difference is what that yields: the P-256 key never
leaves the enclave, so such a process can sign while it runs there and
not after; the opened seed is in the process's memory each time it signs,
so a process that reads that memory, or asks the enclave to open the file
itself, takes the seed away and can sign anywhere. Both signatures are
needed, so nothing is weaker than it is today: against an attacker who
breaks P-256, the agent is held by the seed and by its mandate. One key
signs at most 2^30 messages, and nothing counts them: out of an agent's
reach, and `key second` says it.

**A seal made before 2026-12-12 rests on P-256 alone.** Its key is a
P-256 key-agreement key in the enclave, whose blob in the file carries the
public point in the clear, beside HPKE's encapsulated key. On the day
P-256 falls, a copy of such a file (a backup, a synced folder, an old
disk) opens without the enclave, and the seed signs anywhere: replace its
key (`MIGRATION.md`, "Losing a key"). A file sealed since needs the
enclave's ML-KEM key as well (above). The default for the agent's second
key stays the one in the chip, an ML-DSA-65 key.

Each rule was broken once on purpose and a test caught it, thirteen breaks
`[V 2026-12-06; the thirteenth 2026-12-07]`: the second key signing another hash than the
operation's; the install digest not naming the account; no gas added for
the second check; `permission show` not comparing the second key; an order
signed under such a permission; a regular build not refusing the setting;
the hybrid signer let through as a mandate's target; the ML-DSA-65 signer
left out of that refusal; in the shared
core, another signer's entry put in the policy's place; and one that went
unnoticed at first and was found in review: a seed in the clear taken by a
build that has the experiment and not the test keys, which no test was
compiled for (`a_seed_in_the_clear_is_refused_without_the_test_keys`, on a
build of its own in CI). And three of the sealing: a file that does not
begin as a sealed secret read as one; a part longer than the file cut to
what is there; a config that names both places for the key taken.

The tests that seal need a Secure Enclave, and no CI runner has one:
`a_secret_sealed_to_the_enclave_opens_as_it_was` (`hw-signer`, features
`secure-enclave,seal`) and `a_sealed_second_key_signs_an_agents_operations`
(the CLI's local-chain tests, features
`insecure-software-keys,hybrid-experimental,secure-enclave`), both with
`-- --ignored` on a Mac with an enclave, unlocked. Both pass `[V 2026-12-06:
run on an Apple M1, macOS 27.2.1, at
`f29ab2811fa95091fc9c2b5ac7b16a5c23657565`]`: a secret sealed and opened as
it was; and `key second`, the pair installed on a local chain, two of the
agent's operations signed with the key the enclave opened. CI builds and
lints the sealing on macOS.

```sh
cd signer
cargo test -p agent-signer --features insecure-software-keys,hybrid-experimental \
  --test anvil_cli an_agent_signs_with_two_keys
```

CI runs every test of `agent-signer` on this build (the job
`cli-and-erc7562`): those of the experiment named on this page, and the
others, which its code must not break. Those that need a device are
ignored there.

### The owner's side: the account moved to pairs

The same test build moves an account as the project creates it today to
pairs, in the split the experiment measured: the owner's and the recovery
key's second keys ML-DSA-65, held by the Secure Enclave, and the agent's
of the hash-based scheme `[V 2026-12-06,
the_owner_moves_the_account_to_pairs and, on a device,
the_owners_ml_dsa_key_in_the_enclave_moves_the_account]`.

- **The owner's and the recovery's second keys:** `agent-signer key second
  --scheme mldsa65 --label <label>` has the enclave make an ML-DSA-65 key
  and keep it, as it keeps a P-256 key (a CryptoKit blob only this device's
  enclave can use; macOS 26). It never leaves the enclave. The config
  names it as `"ownerSecondKey"` or `"recoverySecondKey"`:
  `{"scheme": "mldsa65", "secureEnclave": "<label>"}`.
- **`owner hybrid`: one operation of the present owner key**, steps 1 to 4
  of [`MIGRATION.md`](MIGRATION.md). First the recovery pair is installed
  and given its one right. Then every other validator on the account is
  taken off: the current P-256 ones, the earlier ones a redeploy keeps as
  `p256ValidatorV1`, `p256RecoveryValidatorV1` and so on, and any the
  deployments file does not name. Then the owner's pair is installed and
  made root, and the present root is taken off. Each second key first signs
  its module's install digest, and the module installs nothing without it.
- **Taken off means "has no right".** Kernel keeps a grant of
  `changeRootValidator` after the validator is uninstalled, so `owner
  hybrid` also withdraws every such grant but the recovery pair's,
  installed or not. Left on, an earlier recovery validator would change
  the root with its one P-256 key, and an earlier root validator would
  vouch for a message signed with its one key `[V 2026-12-07,
  owner_hybrid_takes_the_superseded_p256_validators_off_with_their_right]`.
- **The set is read from the account's events.** Kernel keeps no list of
  an account's validators, so the CLI reads the account's
  `ModuleInstalled` and `SelectorSet` events from the block it was
  created in, in chunks, and confirms each candidate against the chain as
  it is now. It finds that block by a search on `eth_getCode` back from the
  latest one, so an RPC that keeps the state of its recent blocks only
  serves an account created within them `[V 2026-12-22,
  owner_hybrid_finds_the_creation_block_on_a_node_that_keeps_little_state]`.
  It refuses, with nothing sent, when the RPC does not serve that history
  or answers with an error, and when the chain shows a validator the
  deployments file names, or a root, that the events do not: the logs were
  cut short. It
  refuses as well when the account's first install, the root's at
  creation, is not in the logs of the block it was created in, as an RPC
  that answers a pruned range with no logs and no error leaves it out
  `[V 2026-12-07, owner_hybrid_takes_off_what_the_accounts_events_show]`
  ([`MIGRATION.md`](MIGRATION.md#what-must-not-be-left-behind)). The scan
  over the public Base Sepolia RPC is recorded beside the live run
  ([`deployments/README.md`](deployments/README.md#the-events-scan-over-the-public-rpc-2026-12-07)).
- **An executor or a fallback handler is refused.** The same events show
  them (module types 2 and 3), and either acts for the account without the
  pair's signatures. The CLI asks the chain whether each is installed now
  (a fallback handler by the selector it routes) and refuses, with nothing
  sent, while one is, naming it and its type; uninstalled, the migration
  goes through `[V 2026-12-07,
  owner_hybrid_refuses_an_executor_or_a_fallback_handler]`. The selector is
  read from the trace of the transaction that installed the handler, the
  `installModule(3)` calls that ran in it at any depth, so a decoy in the
  transaction's input does not hide an install by an inner call (#385);
  where the account's history holds such a transaction and the RPC serves
  no tracing, the command refuses, with nothing sent `[V 2026-12-08,
  owner_hybrid_reads_a_fallback_handlers_install_from_its_trace]`. One
  whose selector neither the trace nor the input gives is refused too
  `[V 2026-12-08,
  owner_hybrid_refuses_a_fallback_handler_whose_selector_it_cannot_read]`.
  An account without a fallback handler's install in its history needs no
  tracing, and migrates on any RPC `[V 2026-12-08,
  owner_hybrid_takes_off_what_the_accounts_events_show]`
  ([`MIGRATION.md`](MIGRATION.md#what-must-not-be-left-behind)).
  What code run by delegatecall from the root writes into the account's
  storage leaves no event, and no scan sees it. So the migration is safe
  for the owner's own account and after a lost key. After a stolen key,
  or for an account received from someone else, the safe path is a new
  account `[I]` ([`MIGRATION.md`](MIGRATION.md#what-must-not-be-left-behind)).
- **`permission rotate`, then, moves the agent** (step 5), and the owner's
  pair signs it. From the moment the root is the hybrid validator, every
  owner operation carries both signatures, and validation is given the gas
  for the second check (about 4.2 million for ML-DSA-65). The owner's P-256
  key alone is refused.
- **On the device** the two install proofs and the owner's operations were
  checked on chain by `MlDsa65Check` over the verifier of
  `third_party/eth-act-ml-dsa-fv`, whose authors report a formal proof
  that is not checked here `[V 2026-12-06: run on an Apple M1,
  macOS 27.2.1]`. In CI the same test runs with the owner's and the
  recovery's second keys of the hash-based scheme, as seeds: the mechanism
  is the same whatever the scheme.

Twenty-four of its rules were broken on purpose and a test caught each: the
present root left on; the present recovery left on; the earlier P-256
validators of the deployments file left on; their grant of
`changeRootValidator` left in place; a validator the deployments file does
not name left on; the grant of a validator already uninstalled left in
place; logs that cannot be read taken for an account with nothing on it;
logs that do not show what the chain does taken for whole; logs without
the account's first install taken for whole; an installed
executor or fallback handler not refused; a fallback handler not looked
at; the selectors of the `SelectorSet` events not asked; a fallback
handler whose selector cannot be read taken for one not installed; a
fallback handler's install not traced; a trace the RPC does not serve
taken for one that shows nothing; a trace answered with nothing taken for
one that shows nothing; an account without a fallback handler's install
refused on an RPC that serves no tracing; the hybrid root's
second key not compared before signing; the recovery pair given no right; the validators'
install digest without the account; an owner's operation signed by the
P-256 key alone though the root is the pair; the pair used before the
root is the pair; no gas added for the owner's second check; and a regular
build reading the owner's or the recovery's second key. One is not caught
by a test of the CLI: Kernel's install nonce at the root's install, which
matters only for a validator the account had before; the experiment's own
test holds it (`test_back_changeRootValidatorAloneDoesNotReturnToAValidatorTheAccountHad`).

**The owner's pair lost** `[V 2026-12-06,
the_recovery_pair_takes_the_account_back]`: `owner recover` has the
recovery pair make itself root, signed by both its keys under its own
nonce key; then `owner hybrid --as-recovery`, from a config naming the new
device's owner key and owner second key, has the recovery pair as root
take the lost pair off and install the new one on the owner's hybrid
validator, at Kernel's install nonce, as root. A recovery second key that
is not the installed one is refused before anything is signed, and the
lost owner's config moves nothing after. On the device the same with the
recovery's and the new device's second keys as ML-DSA-65 keys in the
Secure Enclave, in `the_owners_ml_dsa_key_in_the_enclave_moves_the_account`
`[V 2026-12-06: run on an Apple M1, macOS 27.2.1]`. Six rules broken on purpose,
each caught: the recovery's operation under the P-256 recovery's nonce
key; signed by its P-256 key alone; the move to the new device's pair
without taking the lost pair off; the recovery pair's keys not compared
before signing; that move leaving on an earlier P-256 validator that an
earlier build had left
(`owner_hybrid_takes_the_superseded_p256_validators_off_with_their_right`);
that move leaving on a validator the account's events show and the
deployments file does not name (`owner_hybrid_takes_off_what_the_accounts_events_show`).

**A message signed for the account under a pair** `[V 2026-12-06,
an_order_under_a_pair_is_settled_on_both_signatures]`: an order at a
venue, and an x402 payment, are signed with both keys of the
Kernel-wrapped hash, as `HybridSigner.checkSignature` takes them. A CoW
order under a pair is vouched for by the account and settled on that word;
the same terms signed by the P-256 key alone get no yes. An x402 payment
under a pair is settled by the facilitator stand-in on both signatures,
and refused with the P-256 key alone
(`an_x402_payment_under_a_pair_settles_on_both_signatures`). Whoever checks
the message pays for the second check: a venue's settlement, or an x402
facilitator. Four rules broken on purpose, each caught.

**The way back** `[V 2026-12-06, the_owner_moves_the_account_to_pairs]`:
`owner hybrid --back`, signed by the owner's pair, moves the owner's and
the recovery key back to the P-256 validators in the same order (the P-256
recovery with its one right, the recovery pair off, the P-256 root
installed at Kernel's install nonce and made root, the owner's pair off);
`permission add` from a config without `secondKey` brings the agent back
to one key. It installs the current P-256 validators only, and the earlier
ones stay off
(`owner_hybrid_takes_the_superseded_p256_validators_off_with_their_right`).
Two rules broken on purpose, each caught: the owner's pair, or
the recovery pair, left on. On an account that never had the P-256
recovery (`the_way_back_gives_the_p256_recovery_its_right`), `--back`
before the move is refused with nothing sent, and after the move and back
the P-256 recovery may change the root again, by the way back's own grant.
Two rules more broken on purpose, each caught there: the refusal taken out,
and the grant left out. Kernel's install nonce is followed here too,
and again no test of the CLI reaches an account where it changes the
nonce; the experiment's own test holds it.

**`owner status`** reads the pairs: a root that is the owner's or the
recovery pair shows its P-256 key and its second key's hash (`root key:`,
`root second:`), and a config with `recoverySecondKey` adds the recovery
pair's line: installed, may take the root, is root now, and its keys
`[V 2026-12-07, the_owner_moves_the_account_to_pairs]`. One rule broken on
purpose (the owner's pair read as the recovery pair): caught.

Not built: on to another scheme from the CLI; the split into
one operation (here two, in the table's order, which MIGRATION.md allows);
the phone's review of these modules. An agent's and an owner's operation
under a pair go through a bundler: the tests' stand-in
(`an_agent_signs_with_two_keys_under_the_hybrid_signer`), and Pimlico's on
Base Sepolia, the owner's with about 4.5 million gas of validation
([`deployments/`](deployments/README.md#through-a-public-bundler-the-same-day)).

## Whose work this uses

The experiment stands on the work of others, kept or cited with its source
([`third_party/README.md`](third_party/README.md),
[`docs/THIRD_PARTIES.md`](../../docs/THIRD_PARTIES.md)):

- **`ethereum/EthLib`** (CC0-1.0): the definition of leanSPHINCS, from which
  the hash-based check and the tests' signer are written, and its test
  vectors.
- **`eth-act/ml-dsa-fv`** (Apache-2.0): the proved ML-DSA-65 verifier the
  ML-DSA check asks, and its test vectors, NIST's among them.
- **`skalenetwork/mldsa-solidity`** (MIT): the ML-DSA library that gives
  the second opinion.
- **OpenSSL** made the ML-DSA-65 keys and signatures of the tests, and a
  key and a signature of each scheme for BSC's precompiles.
- **BEP-736** (CC0-1.0, bnb-chain/BEPs): the interface of BNB Smart
  Chain's two post-quantum precompiles, cited, not copied.
- **Circle's `arc-node`** (Apache-2.0): the interface of Arc's post-quantum
  precompile, cited by its commit, not copied; the SLH-DSA check declares
  its one function itself.
- **RustCrypto's `slh-dsa`** (Apache-2.0 or MIT): the CLI's SLH-DSA
  signer; never independently audited, by its own README.
- **Circle's Arc Foundry** (Apache-2.0): its forge runs the SLH-DSA tests
  under Arc's own rules, locally and in CI, from a release whose archive is
  checked against a pinned checksum.
- **`@noble/post-quantum`** (MIT), installed under `script/.noble` only when
  the vectors are made again: it made the SLH-DSA keys and signatures of the
  tests.
- **ZeroDev's Kernel and the ERC-4337 EntryPoint**: the account and its
  road, as in the rest of this repository.

## The order on a real account

One operation moves all three keys ([`MIGRATION.md`](MIGRATION.md)). The
owner's key and the recovery key move together, and the recovery is not
optional: a hybrid root with a recovery validator that needs the P-256 key
alone is bypassed through the recovery, and a validator left installed still
signs messages for the account with the P-256 key alone. The agent's key is
bounded by the mandate; moving it alone protects only what the mandate
already bounds.

## Not built, not measured

- **A key store beyond one.** The owner's and the recovery's ML-DSA-65
  keys are made and held by an Apple Secure Enclave and sign operations, on
  a local chain and in the live run; no other key store was tried for them.
- **Where the hash-based key is kept, beyond one chip.** We know of no
  secure chip that signs this scheme, so the seed is a program's secret,
  sealed to the machine's chip while it rests. Sealing is built for an
  Apple Secure Enclave only; a TPM, Windows' platform provider, a YubiKey
  and the phones' key stores are not.
- **The draft's scheme has changed, and the check here has not.** The
  check follows the version the draft pinned until 2026-12-11. The draft
  now pins another repository and a new parameter set: a 36-byte key, a
  5,646-byte signature, 143 bits, and a limit on one key's signatures set
  by its profile: 340,000 for the standard profile, 32,610,000 for the
  automated one. The check here does not verify it `[V 2026-12-13; the
  two profiles 2026-12-15]`
  ([`third_party/README.md`](third_party/README.md#keeping-track-of-the-sources)).
  Moving the check, the signer and the CLI's keys to it is not done.
- **The second verifier with a key registered beforehand**, which its
  repository reports as much cheaper per check. It reads another contract's
  code in validation, and it is not tried here.
- **The proof of the proved verifier**: its repository's claim, not checked
  here.
- An account created on the hybrid from its first moment: as built, an
  account is created as today and then moved ([`MIGRATION.md`](MIGRATION.md)).
- **Bundlers beyond one.** The rule checker's verdict is above. Pimlico's
  bundler on Base Sepolia took an agent's and an owner's operation under a
  pair, the owner's with about 4.5 million gas of validation
  ([`deployments/`](deployments/README.md#through-a-public-bundler-the-same-day));
  other bundlers, and Pimlico's on other chains, were not tried, and what
  each allows is its own setting.
- Messages signed under a pair, on a live network (x402 authorizations,
  orders): built and tested on a local chain
  (["In the CLI"](#in-the-cli-an-agent-with-two-keys)). The party that checks
  one pays the second check, whose cost on Base Sepolia is above; no live
  venue or facilitator was sent one.
- The tools, beyond a test build of the CLI (the agent's pair, the owner's
  and the recovery's pairs, the migration in two operations, the recovery's
  own operations, the way back): the move on to another scheme, and the
  phone's review, which does not know these modules and refuses them.
