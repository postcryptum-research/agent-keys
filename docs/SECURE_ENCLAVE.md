# Building and testing on a Mac (Secure Enclave)

> **Status (2026-10-21): runs on a Mac.** First run on an Apple M1
> (macOS 27.0, Swift 6.3.2, rustc 1.94): every step below passed without a
> change to the code, the enclave's signature is `p256_enclave.json` in the
> Solidity tests, and an account whose owner and agent keys both live in the
> enclave ran on Base Sepolia — the outputs are in [Run record](#12-run-record-2026-10-21-apple-m1)
> at the end; the same day that account also went through a public
> bundler, a paymaster, an x402 payment, permission add/rotate/revoke and
> a full owner-key recovery ([section 13](#13-the-rest-of-the-cli-on-the-same-account-2026-10-21)).
> The procedure stays as the guide for the next machine.

## What you are testing

`signer/crates/hw-signer/src/secure_enclave.rs` keeps a P-256 key inside
the Apple Secure Enclave and signs digests with it, through a small Swift
shim (`signer/crates/hw-signer/swift/SecureEnclaveShim.swift`) that
`build.rs` compiles with `swiftc`. The goal: does it build, does the
enclave create and reopen the key, and does its signature verify — the
checks the Linux TPM, Windows TPM and TROPIC01 backends already pass.

Nothing here touches real funds. Steps 1–7 need the network only to
download tools and crates.

### How the key is kept

The enclave generates the key (CryptoKit
`SecureEnclave.P256.Signing.PrivateKey`) and signs inside. What the host
stores is CryptoKit's `dataRepresentation`: an opaque blob that **only
this Mac's Secure Enclave can unwrap**, in
`~/Library/Application Support/tpm_sign/enclave/<label>.se` (mode 0600).
Copied to another machine it is useless; deleted, the key is gone.

Why not a keychain item: a Secure Enclave key can only be stored in the
data-protection keychain, which requires keychain-access entitlements that
an ad-hoc signed command-line tool cannot have. The CryptoKit blob needs
no entitlements, no code-signing identity and no Apple developer account.

## 1. Requirements

- A Mac with a Secure Enclave: **any Apple Silicon Mac (M1 or later)**, or
  an Intel Mac **with a T2 chip** (2018+ MacBook Pro/Air, Mac mini, iMac
  Pro, Mac Pro). Virtual machines do not expose the enclave.
- macOS 13 (Ventura) or newer.
- An administrator account (for installing the command line tools).
- About 3 GB of free disk space.

## 2. Install the tools (all free) and start the log

### Xcode Command Line Tools (compiler, Swift, git, SDK)

```sh
xcode-select --install
```

A dialog appears; accept and wait. The full Xcode app is not needed.

### Rust

```sh
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

Choose the default installation (option 1), then open a **new** Terminal
window.

No Homebrew, CMake or NASM: the one C library in the dependency tree builds
with the Command Line Tools' clang.

### Start recording, then print the environment

Everything from here on goes into one file — that file is what you send
back:

```sh
script -q ~/tpm_sign-mac.log
```

(`script` starts a recorded shell; `exit` at the end stops it.) Then:

```sh
sw_vers                                      # macOS version
uname -m                                     # arm64 = Apple Silicon
sysctl -n machdep.cpu.brand_string           # chip
system_profiler SPiBridgeDataType | grep -i model   # Intel only: "Apple T2"
xcode-select -p
xcrun swiftc --version
rustc --version                              # 1.94.1 or newer (alloy 2.5 needs it)
cargo --version
git --version
```

## 3. Get the code

```sh
cd ~
git clone --recursive https://github.com/postcryptum-research/agent-keys.git
cd agent-keys/signer
```

If the folder already exists from an earlier attempt:
`cd ~/agent-keys && git pull && git submodule update --init --recursive && cd signer`.

## 4. Sanity build (no hardware)

```sh
cargo build -p agent-signer
cargo test
```

Expected: every `test result:` line says `ok` with `0 failed`. The first build compiles
a few hundred crates (5–10 minutes).

## 5. Build with the Secure Enclave backend

```sh
cargo build -p agent-signer --features secure-enclave
cargo test  -p hw-signer    --features secure-enclave --no-run
```

Expected: both end with `Finished`. **If either fails, stop and send the
log** — a Swift compile or link error here is the most useful outcome of
this procedure.

## 6. Hardware test

```sh
cargo test -p hw-signer --features secure-enclave -- --ignored
```

Expected: `secure_enclave::tests::enclave_key_signs_and_verifies ... ok`.
The test creates a key labelled `tpm_sign-test-<pid>`, signs a digest,
verifies the signature, reopens the key from its stored blob and signs
again, checks that a second key with the same label is refused, and deletes
it. No dialog should appear (the key needs no Touch ID or password).

A key signs a probe each time its file is opened (#389), and the
signature must verify under the public key the file holds. CryptoKit reads
a restored key's public key from the file and asks the enclave nothing, so
a file whose public key was exchanged would otherwise open as a key that
reports a public key it cannot sign for. The enclave refuses to sign with
such a file (`unable to sign digest`), and the probe turns that into a
refusal to open it. The test above passes through the probe when it
reopens the key.

So every command that opens an enclave key needs the enclave able to sign,
which it is while the Mac is unlocked: the agent's and the owner's
operations with a config that names one, `key show`, `key check` and
`vector`. A key that is shown is a key that signs. `key evict` alone opens
no key: its target is the file. It names the file, shows the public key it
holds as read from the file and not verified, and with `--yes` removes the
file, also one that no longer opens.

Two more tests, in `tests/secure_enclave.rs`, write a key file whose public
key is another key's (a P-256 key, and with `mldsa65` an ML-DSA-65 key) and
check that it is refused on open. They have the enclave open and sign with
an altered file, so the command above only prints that they did not run.
A third, `a_key_file_is_read_and_removed_without_opening_the_key`, is
ordinary use and runs with the command above. The two run by name:

```sh
AGENT_KEYS_ALTERED_KEY_FILE=1 cargo test -p hw-signer --features secure-enclave,mldsa65 --test secure_enclave -- --ignored --test-threads 1
```

## 7. Create a key and a signature vector

Copy the commands as they are:

```sh
B=target/debug/agent-signer
$B key create --enclave tpm_sign-demo
$B key show   --enclave tpm_sign-demo
$B vector --backend enclave --label tpm_sign-demo \
   --message "TPM_sign: digest signed inside an Apple Secure Enclave" \
   > ../contracts/test/vectors/p256_enclave.json
cat ../contracts/test/vectors/p256_enclave.json
$B verify --file ../contracts/test/vectors/p256_enclave.json     # prints OK
```

`key create` prints the public key; the private key stays in the enclave.
`key show` must print the same `x`, `y` — it reopens the key from the
stored blob. The vector file is what we commit next to the TPM-signed ones,
so the Solidity tests verify a real enclave signature on every run.

If `key create` says the label already exists (from an earlier run), skip
it and continue with `key show`.

## 8. Optional: an agent account on Base Sepolia

The smart account cannot tell a Secure Enclave key from a TPM key. With a
`.env` holding an RPC URL (`BASE_SEPOLIA_RPC_URL`) and a bundler's
(`BUNDLER_URL`; Pimlico's free endpoint `https://public.pimlico.io/v2/84532/rpc`
serves Base Sepolia), never committed, and an agent config with

```json
"owner": { "secure-enclave": "tpm_sign-owner" },
"agent": { "secure-enclave": "tpm_sign-agent" },
```

the flow is the one in the README: `account status` prints the address,
you send it some test ETH from any wallet, and `demo` sends the agent's
first operation, which creates the account. No key of yours is in a file:
the bundler puts the operation on chain from its own wallet (section 14
records such a run). Without a bundler, a funded gas wallet's key file
(`GAS_WALLET_KEYFILE`; ask the project owner, never commit it) submits the
operations instead. Steps 1–7 are the deliverable; this is a nice-to-have.
`signer/agent.enclave.base-sepolia.json` is the config of the account that
ran in the run record below, as it stands today: the agent key is in one
M1's enclave, the owner key has moved to a YubiKey (the update in section
12). On another Mac it serves as a template: set `owner` and `agent` to your
keys, replace both public keys and drop `account`.

## 9. Troubleshooting

| Symptom | Likely cause | What to do |
|---|---|---|
| `xcrun: error: invalid active developer path` | Command Line Tools missing | step 2 |
| `cannot run xcrun swiftc` in the `hw-signer` build script | Command Line Tools missing or broken | `xcode-select --install`, or `sudo xcode-select --reset` |
| `swiftc failed to compile` | Swift / SDK older than the shim assumes | send the log (the Swift error is in it); `xcrun swiftc --version` is in step 2 |
| `ld: library not found for -lswift…` / `Undefined symbols … swift` | Swift runtime libraries not found by the linker | send the log |
| `no Secure Enclave on this Mac` | Intel without T2, or a virtual machine | run on another Mac; `uname -m` should print `arm64` |
| `open: …` on `key show`, `vector` and any other operation | the blob is not from this Mac's enclave (copied, or the Mac was reset), or the file is damaged. The key signs a probe when its file is opened (#389), so `key show` fails on such a blob as every operation does. | `key evict --enclave <label> --yes`, which reads the file and opens no key, then `key create`; or `key create` under another label |
| `…: not a Secure Enclave key file (…): it is damaged or was altered` | the file is not a well-formed key file: cut short, padded, changed in a tag or a length, or changed in the stored public key. It is refused before it reaches CryptoKit, with what is wrong in the brackets (a file damaged in its public key used to end the process with a Swift fatal error). What this check does not see is a change inside a value of a well-formed file (the wrapped key, an identifier, a flag): that one shows as `unable to sign digest`, the row above | restore the file from a copy if there is one; otherwise `key evict --enclave <label> --yes`, which names the file and removes it though it gives no key, and make a new key |
| `…: the enclave does not sign with the key in this file (…)`, or `…: the public key in the file is not the key the enclave signs with: the file was altered` | the probe a key signs at open failed (#389). The first: the enclave will not sign with this file, because the Mac is locked, or the file's public key or wrapped key was changed, or the file is from another Mac or from before a reset. The second: it signed, and the signature does not verify under the public key in the file | restore the file from a copy if there is one; otherwise `key evict --enclave <label> --yes` and make a new key |
| `a key labelled … already exists` | an earlier run left the key | skip `key create`, or `key evict --enclave <label> --yes` first (without `--yes` it shows the key and removes nothing) |
| `verify` prints `INVALID` | wrong file or a mangled copy | rerun step 7 and send the log |

## 10. What to report back

After step 11 (cleanup), stop recording and send the file:

```sh
exit        # ends `script`; the log is ~/tpm_sign-mac.log
```

It must contain, in order:

1. the environment block from step 2 (macOS, chip, Swift, `rustc`);
2. step 4 — the `test result:` lines;
3. step 5 — both commands ending in `Finished` (or the full error);
4. step 6 — `enclave_key_signs_and_verifies ... ok`;
5. step 7 — `key create` and `key show` with the same `x`, `y`, the
   `p256_enclave.json` content, and `verify` printing `OK`;
6. step 11 — `deleted tpm_sign-demo`.

## 11. Cleanup

```sh
$B key evict --enclave tpm_sign-demo --yes
```

deletes the demo key's blob, which destroys the key. The test key from
step 6 deletes itself.

## 12. Run record (2026-10-21, Apple M1)

The first run, on the procedure above, unchanged. Everything below is
pasted from the terminal; cargo warnings and compile progress are cut.

Deviations from the text: the machine's default `stable` Rust was 1.81, so
each cargo command used an installed newer toolchain (`cargo +1.94 …`);
nothing else differed.

### Environment (step 2)

```
ProductName:		macOS
ProductVersion:		27.0
BuildVersion:		26A428
arm64
Apple M1
/Library/Developer/CommandLineTools
swift-driver version: 1.148.6 Apple Swift version 6.3.2 (swiftlang-6.3.2.1.108 clang-2100.1.1.101)
Target: arm64-apple-macosx28.0
cargo 1.94.1 (29ea6fb6a 2026-03-24)
git version 2.50.1 (Apple Git-155)
```

### Sanity build (step 4)

```
$ cargo +1.94 build -p agent-signer
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 1m 21s
$ cargo +1.94 test
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.91s
     Running unittests src/lib.rs (target/debug/deps/hw_signer-072649565deba88d)
test tests::software_roundtrip_rejects_tamper_and_is_low_s ... ok
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s
```

(The agent-signer crate has grown to 9 unit tests since the "1 passed"
in step 4 was written.)

### Secure Enclave build (step 5)

```
$ cargo +1.94 build -p agent-signer --features secure-enclave
   Compiling hw-signer v0.1.0 (…/signer/crates/hw-signer)
   Compiling agent-signer v0.1.0 (…/signer/crates/agent-signer)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 43.88s
$ cargo +1.94 test -p hw-signer --features secure-enclave --no-run
    Finished `test` profile [unoptimized + debuginfo] target(s) in 4.24s
  Executable unittests src/lib.rs (target/debug/deps/hw_signer-2612eb9050ec1d66)
```

The Swift shim compiled and linked with Swift 6.3.2 as written.

### Hardware test (step 6)

```
$ cargo +1.94 test -p hw-signer --features secure-enclave -- --ignored
running 1 test
test secure_enclave::tests::enclave_key_signs_and_verifies ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1 filtered out; finished in 0.08s
```

No dialog appeared.

### Key and vector (step 7)

```
$ $B key create --enclave tpm_sign-demo
{
  "key": "tpm_sign-demo",
  "x": "0x37b8e8aa2ca3bef1522e1b27d16c23454b3beae195562f67ac631952d95c2cd9",
  "y": "0x3cc90d6478511e3007b6d28870ba854d9490ddf209a1ca8b455760ef17b177d3"
}
$ $B key show --enclave tpm_sign-demo
{
  "key": "tpm_sign-demo",
  "x": "0x37b8e8aa2ca3bef1522e1b27d16c23454b3beae195562f67ac631952d95c2cd9",
  "y": "0x3cc90d6478511e3007b6d28870ba854d9490ddf209a1ca8b455760ef17b177d3"
}
$ $B vector --backend enclave --label tpm_sign-demo --message "TPM_sign: digest signed inside an Apple Secure Enclave" > ../contracts/test/vectors/p256_enclave.json
$ cat ../contracts/test/vectors/p256_enclave.json
{
  "backend": "enclave",
  "message": "TPM_sign: digest signed inside an Apple Secure Enclave",
  "digest": "0x6a046a0b54dbdb914760fa8beef4d775678d1f311f5d2869d69759384d3521f7",
  "r": "0x3baf3024f45d6cde9814747e8e29e8bd3820ab4e825b7d605f6e9d616d405495",
  "s": "0x1d64082c14b385f8ec170c7f3dd1bcdbc9d1ce94c9e70a19f07641819fadd8e3",
  "x": "0x37b8e8aa2ca3bef1522e1b27d16c23454b3beae195562f67ac631952d95c2cd9",
  "y": "0x3cc90d6478511e3007b6d28870ba854d9490ddf209a1ca8b455760ef17b177d3"
}
$ $B verify --file ../contracts/test/vectors/p256_enclave.json
OK
```

The file is committed; `P256Vector.t.sol` picks it up with the others.
With forge 1.8 or later, where the precompile comes with the Osaka rules:

```
$ cd ../contracts && forge test --evm-version osaka --match-contract P256Vector
[PASS] test_everyCommittedVector() (gas: 220177)
[PASS] test_precompileAvailable() (gas: 7482)
[PASS] test_softwareVector() (gas: 40323)
[PASS] test_tpmVector() (gas: 40310)
Suite result: ok. 4 passed; 0 failed; 0 skipped
```

### Base Sepolia (step 8)

Two more enclave keys, `tpm_sign-owner` and `tpm_sign-agent`, and the
config `signer/agent.enclave.base-sepolia.json` (permission `0x73653031`,
mandate: the demo counter's `increment()` only, no value, budget 0.001 ETH).
The gas wallet is an ordinary funded EOA from a `.env` outside the
repository.

```
$ $B account status --agent agent.enclave.base-sepolia.json --env-file …
account:        0xD62Dd4afD4e77cDFA6f8eaD1D2655745cF5af628 (derived from keys + mandate)
deployed:       false
$ $B account fund --agent … --wei 2000000000000000
funded 0xD62Dd4afD4e77cDFA6f8eaD1D2655745cF5af628 with 2000000000000000 wei: tx 0x096fd63cc1c0daffe855d3c8c7ccc05f549a41cfbff5444ca5d13aa32b9fdc6b
$ $B demo --agent … --env-file …
path:           permission (agent key)
gas paid by:    the account
userOpHash:     0x0893b341617b0b849fd55a683d8095ae544e0d7fcba92564405cf3b798f84cfc
delivery:       self-bundled via handleOps
included: tx 0xc431bafe3588431c82b96aac7318c3c4340e16be784322bba5d801f3a401300c (block 48414001, 664572 gas)
counter:  26 -> 27
```

The first operation deployed the account and the agent key, inside the
enclave, signed the counter increment
([tx](https://sepolia.basescan.org/tx/0xc431bafe3588431c82b96aac7318c3c4340e16be784322bba5d801f3a401300c),
[account](https://sepolia.basescan.org/address/0xD62Dd4afD4e77cDFA6f8eaD1D2655745cF5af628)).
Then, with the account deployed:

```
$ $B op send --agent … --target 0x000000000000000000000000000000000000dEaD --wei 1
path:           permission (agent key)
Error: EntryPoint rejected the operation: AA23 reverted (op 0), inner revert 0x3e4983f60000000000000000000000000000000000000000000000000000000000000000
```

1 wei to an outsider is refused in simulation — `PolicyFailed(0)`,
`AgentPolicy` rejecting a target outside the allow-list — and no gas is
spent.

```
$ $B op send --agent … --root --target 0xD2Adc331B867435b82Ceba1D4f7f715eeF9FdbC1 --data 0xd09de08a
path:           root (owner key)
userOpHash:     0x406b55a0639b77edf55d56c91d5feaffdda9c813b8e310a156652feaf7024ddd
included: tx 0x547e4fa8caf1b5725f9043ece7df13f3e713c98107f1b1726ac24139674da40c (block 48414016, 144077 gas)
```

The owner key, also inside the enclave, signed a root operation
([tx](https://sepolia.basescan.org/tx/0x547e4fa8caf1b5725f9043ece7df13f3e713c98107f1b1726ac24139674da40c)).
`permission show` reports every field of the on-chain permission `ok`
against the config.

### Cleanup (step 11)

```
$ $B key evict --enclave tpm_sign-demo
deleted tpm_sign-demo
```

The owner and agent keys of the Base Sepolia account stay in that Mac's
enclave.

*Update 2026-11-10:* the account's root moved from the enclave key to a
YubiKey 5C (`YUBIKEY.md`, "A second device"); the agent key stays in the
enclave and still runs.

## 13. The rest of the CLI on the same account (2026-10-21)

Everything `agent-signer` can do on-chain, run once on the enclave account
from section 12 — all signatures from the enclave, nothing changed in the
code. Same conventions: outputs pasted, noise cut, `…` for the env file.

### Through a public bundler

```
$ $B demo --agent … --bundler https://public.pimlico.io/v2/84532/rpc
path:           permission (agent key)
gas paid by:    the account
bundler est.:   preVerification 48207, verification 140687, call 17955
delivery:       bundler accepted, waiting for inclusion
included: tx 0x38cc6c7e8414c6be6d081d8e88bdf7275334af5557f6e2e5209f839701103ad9 (block 48414605, 163422 gas)
counter:  28 -> 29
```

Pimlico's free endpoint ([tx](https://sepolia.basescan.org/tx/0x38cc6c7e8414c6be6d081d8e88bdf7275334af5557f6e2e5209f839701103ad9)).

### Sponsored by a paymaster

The paymaster recorded in `deployments/84532.json` is owned by the wallet
that file names as `paymasterOwner`, so only that key can list new accounts. For a run from another
wallet, deploy your own — the constructor takes the sponsor — and give the
config a deployments file that names it:

```
$ cd contracts && forge create --rpc-url $RPC --private-key … --broadcast \
    src/WhitelistPaymaster.sol:WhitelistPaymaster \
    --constructor-args 0x0000000071727De22E5E9d8BAf0edAc6f37da032 <your gas wallet>
Deployed to: 0x05a97329397200dF8795A882da0b5b1aD894EB97
Transaction hash: 0x9926c60d655280f88ab28127d23d4f0cb313b95ddedaf39b4971c4a9c7980299
```

`deployments/84532.enclave.json` was made as `84532.json` with
`whitelistPaymaster` and `paymasterOwner` replaced by that paymaster and its
owner, and the enclave config points at it. The run below used that
paymaster; today the file keeps it as `whitelistPaymasterV2`, and its
current paymaster is the one of `84532.json`, which has the same owner
([`DEPLOYMENTS.md`](DEPLOYMENTS.md)). Then:

```
$ $B paymaster deposit --agent … --wei 5000000000000000
deposited 5000000000000000 wei for the paymaster: tx 0xf4919728f1e15de32ab58b6573e054887919f4233b965ccb1722915bde073019
$ $B paymaster stake   --agent … --wei 10000000000000000        # public bundlers require it
staked 10000000000000000 wei (unstake delay 86400s): tx 0x3d7d12546869537ec5296570a855222d6d02084c0078e4851761634c05972f5b
$ $B paymaster sponsor --agent … --budget 3000000000000000 --max-per-op 500000000000000
sponsored 0xD62Dd4afD4e77cDFA6f8eaD1D2655745cF5af628 (gas budget 3000000000000000 wei, max 500000000000000 wei per op): tx 0x3cbbaa75de150eb2a654df9cdd25ff5787de33019b4a353038dc1330ac9c4e61
$ $B demo --agent … --sponsored
gas paid by:    paymaster
delivery:       self-bundled via handleOps
included: tx 0x93bb3b1bf314e8f230022e8fc2ee385dbe3e21d315517c43514001fc5159dcbe (block 48414674, 169198 gas)
counter:  29 -> 30
$ $B demo --agent … --sponsored --bundler https://public.pimlico.io/v2/84532/rpc
gas paid by:    paymaster
delivery:       bundler accepted, waiting for inclusion
included: tx 0x18c7c0ff7536f0bb83dca50acfbee67efdd0cc9b93b612df048250e2d16ab047 (block 48414678, 172709 gas)
counter:  30 -> 31
```

Sponsored, self-bundled ([tx](https://sepolia.basescan.org/tx/0x93bb3b1bf314e8f230022e8fc2ee385dbe3e21d315517c43514001fc5159dcbe));
sponsored through the bundler ([tx](https://sepolia.basescan.org/tx/0x18c7c0ff7536f0bb83dca50acfbee67efdd0cc9b93b612df048250e2d16ab047)).

### A new mandate (`permission rotate`), then an x402 payment

The config's policy gained the two `AgentPolicy` entries x402 needs and a
USDC line (`tokens`, as in `agent.x402.base-sepolia.json`), under a new id;
the owner key replaced the old permission with it in one root operation:

```
$ $B permission rotate --agent … --old-id 0x73653031
rotated 0x73653031 -> 0x73653032: tx 0xb6c0e4aa79ca841abb1e8ed099bb7d152987858a5cda634db004041901696a1b (block 48414696, 541243 gas)
$ $B permission show --agent …
  ok agent key       chain 0xb0ec1a6819dfdfc72179067fe96e61dd9ce99c8046470720382d3ded6a8ec5a8, 0x73243d56c5393556b59530341526a0506e611aa2c535a8bb92d791d04048c710 / config 0xb0ec1a6819dfdfc72179067fe96e61dd9ce99c8046470720382d3ded6a8ec5a8, 0x73243d56c5393556b59530341526a0506e611aa2c535a8bb92d791d04048c710
  ok allow           0xD2Adc331B867435b82Ceba1D4f7f715eeF9FdbC1 0xd09de08a
  ok allow           0x8347dBC3d7A71DAFDeED5975ce85638494865F73 0x4993d616
  ok allow           0x8347dBC3d7A71DAFDeED5975ce85638494865F73 0xf3ea183e
  ok token           0x036CbD53842c5426634e7929541eC2318f3dCF7e chain 100000/1000000 (spent 0) / config 100000/1000000
```

USDC for the account came from `scripts/testnet_usdc.py` (0.001 ETH of the
gas wallet's → 3.658287 USDC on Uniswap, straight to the account). The paid
endpoint is `examples/x402/` (`PAY_TO=<gas wallet> npm run server`, the
public x402.org facilitator):

```
$ $B x402 fetch --agent … http://localhost:4021/quote
x402:           pay 1000 of 0x036CbD53842c5426634e7929541eC2318f3dCF7e to 0x52370eE170c0E2767B32687166791973a0dE7966, valid until 1792597986
path:           permission (agent key)
registered:     tx 0x0e40c70d2b2fcbfd01ec66656c7eee5607df06fcc37875b80568f9884432b1c1 (block 48414700)
status:         200
settlement:     {"network":"eip155:84532","payer":"0xD62Dd4afD4e77cDFA6f8eaD1D2655745cF5af628","success":true,"transaction":"0x83fbb009abd8ba37bac001f34d15f3cfa6fd78133361d06f0c8e48387ab0f5a5"}
{"quote":"The key never leaves the chip.","paidAt":"2026-10-21T15:48:14.086Z"}
$ $B x402 reclaim --agent … --from-block 48414650
reclaimed 0 expired authorization(s)
```

Registration ([tx](https://sepolia.basescan.org/tx/0x0e40c70d2b2fcbfd01ec66656c7eee5607df06fcc37875b80568f9884432b1c1))
and the facilitator's settlement ([tx](https://sepolia.basescan.org/tx/0x83fbb009abd8ba37bac001f34d15f3cfa6fd78133361d06f0c8e48387ab0f5a5)).
Note for the public RPC (`sepolia.base.org`): its `eth_getLogs` spans at most
200 blocks. This run needed `--from-block` for that; since then `reclaim`
shrinks its scan chunks on its own when the RPC refuses a range, so the
default (the last 50,000 blocks) works there too, only slower — about a
minute; `--from-block` still shortens it.

### A scheduled window (`permission add` / `revoke`)

A copy of the config with id `0x73653033`, the counter only, and
`validAfter` / `validUntil` set to one hour in 2027:

```
$ $B permission add --agent agent.enclave-window.json
added permission 0x73653033 (valid 1800000000 … 1800003600): tx 0xeac376a23ebd5a96d58fc4aab12a7478c68897d94f3dd3080a7e48b446bcb802 (block 48414704, 425745 gas)
$ $B permission show --agent agent.enclave-window.json
  ok validUntil      chain 1800003600 / config 1800003600
  ok validAfter      chain 1800000000 / config 1800000000
$ $B permission revoke --agent … --id 0x73653033
revoked permission 0x73653033: tx 0xb27d9c4cfedb001839d3bd0de1c755bf53d931f6228b4a1f4b4271d9b2efb7b0 (block 48414708, 157748 gas)
```

### Losing the owner key: the recovery drill

A cold recovery key as an encrypted file (`key create --keyfile`, scrypt +
AES-GCM, passphrase typed at use; `key check --keyfile` printed `OK`),
referenced from a local copy of the config (`"recovery": {"keyfile": …}`,
and today also `"recoveryDelay"`; not committed). Then the whole procedure from `docs/RESILIENCE.md`:

```
$ $B owner status --agent …
root validator: 0xda4cd5c37a5b888826a7a9e09df6a9033a1550c2 (type 0x01)
recovery:       0x63dd80Fc5E109A44fd179F85050487E02c5e6958 (installed = false, may take root = false, is root now = false)
$ $B owner add-recovery --agent …                       # the enclave owner key signs
recovery key installed: tx 0x7f84d9d709321ebc3b9f0686bdc1bf9e23e2dab610feb81b074f4b8738842c45 (block 48414834, 239115 gas)
$ $B owner recover --agent …                            # the key file signs; "the owner key is lost"
path:           recovery validator (changeRootValidator only)
the recovery key is root now: tx 0x4cd09250b48adf81cff6f255153f7651627063357af57f0b76be7688935b276c; next, `owner set-root --as-recovery` to a new owner device
$ $B owner set-root --agent … --as-recovery \
    --validator 0xdA4cd5c37a5B888826A7A9e09dF6A9033A1550c2 --retire 0xdA4cd5c37a5B888826A7A9e09dF6A9033A1550c2 \
    --public-key <x>,<y of a second enclave key, tpm_sign-owner2>      # today also: --not-a-phone --new-key '{"secure-enclave": "tpm_sign-owner2"}'
                                                                       # (the new key signs a challenge first)
path:           root (recovery key)
root handed to 0xdA4cd5c37a5B888826A7A9e09dF6A9033A1550c2: tx 0xa345eed28b1d55fce353e7f2156dd64c304f947cbefb3ceae58bedb590642c75 (block 48414854, 179994 gas)
$ $B owner status --agent …                             # config now names tpm_sign-owner2
root validator: 0xda4cd5c37a5b888826a7a9e09df6a9033a1550c2 (type 0x01)
recovery:       0x63dd80Fc5E109A44fd179F85050487E02c5e6958 (installed = true, may take root = true, is root now = false)
$ $B op send --agent … --root --target 0xD2Adc331B867435b82Ceba1D4f7f715eeF9FdbC1 --data 0xd09de08a   # new owner key
included: tx 0xe0a1748d43153ff08180bbbd2209dcdf6ef8b370c4f10aab47c52fda583d6fa2 (block 48414870, 135736 gas)
$ $B op send --agent <config still naming the old owner key> --root --target … --data 0xd09de08a
Error: EntryPoint rejected the operation: AA24 signature error (op 0)
$ $B demo --agent … --sponsored                         # the agent permission survived
included: tx 0x1a02593eae81ad1c19fc4e0fb5928a236b8a9d427613458a575804dd94355e76 (block 48414874, 169198 gas)
counter:  32 -> 33
```

Install ([tx](https://sepolia.basescan.org/tx/0x7f84d9d709321ebc3b9f0686bdc1bf9e23e2dab610feb81b074f4b8738842c45)),
recover ([tx](https://sepolia.basescan.org/tx/0x4cd09250b48adf81cff6f255153f7651627063357af57f0b76be7688935b276c)),
set-root ([tx](https://sepolia.basescan.org/tx/0xa345eed28b1d55fce353e7f2156dd64c304f947cbefb3ceae58bedb590642c75)),
the new owner's first root operation ([tx](https://sepolia.basescan.org/tx/0xe0a1748d43153ff08180bbbd2209dcdf6ef8b370c4f10aab47c52fda583d6fa2)).
The retired owner key (`tpm_sign-owner`, still in the enclave) signs
nothing the account accepts any more; the config committed then named
`tpm_sign-owner2` (since 2026-11-10 the owner is a YubiKey, section 12).

### Also run

- `cargo test -p agent-signer --features secure-enclave`: 9 passed.
- `cargo build --release -p agent-signer --features secure-enclave`: builds;
  the release binary's `key check --enclave tpm_sign-agent` prints `OK`.

## 14. An account with no gas wallet: a public bundler (2026-12-12)

A new agent key, a new account and its first operation, with no key of
ours in any file: the `.env` holds two variables, `BASE_SEPOLIA_RPC_URL`
and `BUNDLER_URL` (Pimlico's free endpoint). macOS 27.2.1; `agent-signer`
built with `--features secure-enclave` from
`00a5388f91667b35d1ffe35860fd556e70c0b1e5` (`master` at
`bc3cbff324fb3acc0b22acd7630756ae4a2ee048` and a change to
`permission show --installed` that nothing here uses). The config: the new
key as the agent, the public half of an existing owner key (the owner signs
nothing in this run), the permission `0x64656d32`, and a mandate of one call, the demo counter's
`increment`, with a budget of 0.005 ETH for its gas. Options that only name
the config and the `.env` are left out of the commands.

**The key, made inside the enclave:**

```console
$ agent-signer key create --enclave agent-keys-bundler-demo
{
  "key": "agent-keys-bundler-demo",
  "x": "0x277e6df07dc52767e081ccaba579a0e82fead8c269a458606a89e268f64362fe",
  "y": "0x2629041b38e7f33b8fb5aca0276bef536d33cdaa9c6df9a1e0e2a44879d683bd",
  "fingerprint": "5PT5O-JWEO6-5J3OD-SZSSA"
}
```

**The address, before the account exists,** and no gas wallet:

```console
$ agent-signer account status
chain:          84532
node:           reth/v2.5.2-9e380dd/x86_64-unknown-linux-gnu/base/v1.5.6
kernel impl:    0xd6CEDDe84be40893d153Be9d467CD6aD37875b28
account:        0x6bB73920bA44155C76ff9c11bA53c54968b1BF6B (derived from keys + mandate)
deployed:       false
permission:     0x64656d32 not installed
balance:        0 wei
ep deposit:     0 wei
gas wallet:     (none — operations go through the bundler)
```

**The funding:** 0.003 test ETH sent to that address from an ordinary
wallet, the project's test wallet `0x52370eE170c0E2767B32687166791973a0dE7966`:
[`0xbe18e14a756e2d211691b1e0cec1344eec824fe6c993a2bc319bd03c012178d5`](https://sepolia.basescan.org/tx/0xbe18e14a756e2d211691b1e0cec1344eec824fe6c993a2bc319bd03c012178d5).
Any wallet does: the transfer is not the agent's.

**The agent's first operation,** which creates the account and calls the
counter:

```console
$ agent-signer demo
nonce:          0x264656d320000000000000000000000000000000000000000000000000000
gas prices:     from the bundler
gas limits:     verification 1500000, call 300000
bundler est.:   preVerification 61372, verification 862489 (+20% margin), call 17955
path:           permission (agent key)
gas paid by:    the account
userOpHash:     0xe1aece7c9176a17721c9df8d76c71f0e7af12754207d4a7470f8e22cddb2fc9f
delivery:       bundler accepted, waiting for inclusion
included: tx 0xed229edb1a4ba6f1053dbe9c247ece64c2eae635a4464d097b872b38af0f3f99 (block 70898315, 703756 gas)
counter:  15 -> 16
```

[The transaction](https://sepolia.basescan.org/tx/0xed229edb1a4ba6f1053dbe9c247ece64c2eae635a4464d097b872b38af0f3f99)
was sent to the EntryPoint by the bundler's own address,
`0x43379f4e7bFDa04D9B3fA7298DB14C0D9826035a`, and the account's code appears
in its block [V `cast tx`, `cast code`]. The account paid the gas from its
balance, through the EntryPoint (which took what its deposit there lacked),
within the mandate's budget.

**One wei to an outsider, outside the mandate:**

```console
$ agent-signer op send --target 0x000000000000000000000000000000000000dEaD --wei 1
nonce:          0x264656d320000000000000000000000000000000000000000000000000001
gas prices:     from the bundler
gas limits:     verification 300000, call 150000
Error: eth_estimateUserOperationGas

Caused by:
    server returned an error response: error code -32500: UserOperation reverted during simulation with reason: AA23 reverted 0x3e4983f60000000000000000000000000000000000000000000000000000000000000000
```

`0x3e4983f6` is Kernel's `PolicyFailed(uint256)` with index 0, the policy.
Through a bundler the refusal comes from its estimate of the operation's gas,
which runs the account's validation with a stand-in signature: the enclave
was never asked to sign (the `path:` line, printed when it signs, is absent),
and nothing was sent.

