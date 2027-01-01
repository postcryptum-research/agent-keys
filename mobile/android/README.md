# Android owner app — P0 spike, P1 signing loop

The first phase of [`docs/MOBILE_OWNER_PLAN.md`](../../docs/MOBILE_OWNER_PLAN.md):
does the phone's secure hardware sign a raw 32-byte digest with a P-256 key,
behind a biometric check, in the form `P256Validator` accepts? One screen,
three buttons, no network permission. The design is
[`docs/MOBILE_OWNER_DESIGN.md`](../../docs/MOBILE_OWNER_DESIGN.md); this app
implements §5.2 (key parameters) and §5.6 (the StrongBox / TEE notice) and
nothing of the protocol yet.

**Licence: Apache-2.0** ([`mobile/LICENSE`](../LICENSE)), as
`mobile/owner-core` (`docs/MOBILE_LICENSE_STUDY.md`). The application id
of a debug (development) build is `dev.tpmsign.owner.spike`, the id the
keys of an installed development app are bound to; a release build is
`io.postcryptum.agentkeys.owner` (the owner's decision of 2026-12-20,
`docs/APP_ATTEST_ORG.md` §8, `docs/RELEASES.md`).

## Build and run (plan B, no vendor accounts: `docs/MOBILE_DEV_MODE.md`)

```sh
export ANDROID_HOME=/opt/homebrew/share/android-commandlinetools   # or your SDK
export JAVA_HOME=$(/usr/libexec/java_home -v 21)                   # JDK 17 or 21
cd mobile/android
./build-core.sh          # owner-core for arm64 + its Kotlin bindings (cargo-ndk, the NDK; CARGO="cargo +1.94" if needed)
                         # OWNER_CORE_FEATURES=ffi,test-chains for a development phone that signs on the local anvil
d=$(mktemp -d) && touch "$d/settings.gradle" && gradle -p "$d" wrapper && cp "$d/gradle/wrapper/gradle-wrapper.jar" gradle/wrapper/
                         # once, with any installed Gradle: a first wrapper jar, built outside the project; the repository
                         # carries no executable (issue #739)
./gradlew wrapper        # the pinned 8.14.6 then writes its own jar over it
echo "ad16bca46cb71bb5887c546860d93992aeee35c1fdaf4a242b0a612375d937e0  gradle/wrapper/gradle-wrapper.jar" | shasum -a 256 -c
                         # the checksum Gradle publishes for 8.14.6 (services.gradle.org/distributions/gradle-8.14.6-wrapper.jar.sha256)
./gradlew assembleDebug
adb install -r app/build/outputs/apk/debug/app-debug.apk
adb shell am start -n dev.tpmsign.owner.spike/.MainActivity
```

A development phone runs the debug build. A release build is one that can
be handed to someone: it carries `io.postcryptum.agentkeys.owner`, comes
out unsigned (`app/build/outputs/apk/release/app-release-unsigned.apk`),
and is signed by the owner with the release key (`docs/RELEASES.md`).
Gradle refuses it while its application id ends in `.spike` or the core
was built with `test-chains` (`app/build.gradle.kts`, issue #35):

```
$ ./gradlew assembleRelease
not a build to hand to anyone:
  - owner-core was built with test-chains: run ./build-core.sh without OWNER_CORE_FEATURES
```

On the phone: **1. Create the owner key** (the notice tells you the tier),
then **2. Sign the golden digest** and put your finger on the sensor. Then:

```sh
adb pull /sdcard/Android/data/dev.tpmsign.owner.spike/files/ ./p0-out/
cd ../../signer && cargo run -p agent-signer -- verify --file ../mobile/android/p0-out/files/p0-vector.json   # OK
```

The vector has the layout of `contracts/test/vectors/*.json`; `attest-*.der`
is the key's attestation chain, verified against Google's roots on the laptop
(§5.2). Neither file goes into the repository from a personal phone.

## Run record — P0 on a TEE-only phone (2026-11-07)

Android 16 (API 36), no StrongBox feature, a Class 3 fingerprint sensor.
The phone's make, model and patch level are left out on purpose (plan rule).
Install: the vendor's "Installation via USB" guard refused `adb install`, so
the APK was pushed to `Download/` and installed from the Files app.

```
StrongBox feature: false
BIOMETRIC_STRONG available: true (code 0)
StrongBox unavailable (Failed to generated key pair.); retrying in the TEE
key created; tier by creation path: tee
isInsideSecureHardware: true
KeyInfo.securityLevel (API 31+): TRUSTED_ENVIRONMENT
user auth required: true, validity 0s, auth type 2
NOTICE — this phone keeps keys in its processor's trusted mode (TEE), not in a separate secure chip. …
attestation chain: 5 certificates
signed after biometric; DER 71 bytes
```

Laptop side (a scratch script, not in the repository):

| Check | Result |
|---|---|
| `agent-signer verify --file p0-vector.json` | `OK` |
| the vector through the RIP-7212 precompile (`cast call 0x0000000000000000000000000000000000000100`, Base Sepolia) | returns 1 |
| low-s | true (normalized on the phone) |
| attestation chain | 5 certificates: `Android Keystore Key ← <TEE CA> ← Droid CA3 ← Droid CA2 ← Key Attestation CA1`; `openssl verify` against Google's published root → `OK`; the root is byte-identical to the second entry of `https://android.googleapis.com/attestation/root` (the remote-provisioning root) |
| attestation extension | `attestationVersion 400`, `attestationSecurityLevel TrustedEnvironment`, `keyMintVersion 400`, `keyMintSecurityLevel TrustedEnvironment`; `attestationChallenge` = `sha256("TPM_sign/P0/enroll")` |
| revocation | no certificate of the chain in Google's status list (1,771 entries that day) |
| `forge test --evm-version osaka` | the vector, committed as `contracts/test/vectors/p256_android.json`, passes `P256VectorTest.test_everyCommittedVector` and `P256ValidatorTest.test_androidVector_passesValidator` |

What this proves for P0: the phone's secure hardware signs a raw 32-byte
`userOpHash` with a P-256 key, only after a biometric check, in the exact
form `P256Validator` accepts; the laptop can verify from the attestation
where the key lives and which challenge it was created for. What it does not
yet do: the phone signs a **real** root operation on anvil through the CLI.
That needs the signing hook of the design's §8.3 (P1).

## P1: the signing loop with the laptop (2026-11-11)

Button **3. Scan the laptop's QR and sign** (version 0.0.2-p1): the app
scans the QR `agent-signer` prints for a `phone` owner key, refuses a
session host that is not a private / link-local address, fetches the sign
request, checks the SHA-256 commitment from the QR, checks the request's
shape (type, version, expiry, a root-path nonce, no `initCode`), shows the
account, nonce, calldata prefix and the laptop's `userOpHash`, signs that
hash with `NONEwithECDSA` behind the fingerprint prompt, and posts the
response. This is P1's **blind** signing: the phone does not yet decode the
calldata or recompute the hash itself — that is P2, with `owner-core` on
the phone through `uniffi`. A refused biometric prompt posts a refusal, so
the laptop stops at once instead of waiting for the timeout.

QR scanning is `zxing-android-embedded` + `zxing:core` (Apache-2.0); the
LAN session is plain HTTP, permitted in `res/xml/network_security_config.xml`
because the QR commitment provides the integrity (design §3.1). An update
of an already installed app goes through `adb install -r`; only a fresh
install trips the vendor's USB-install guard.

### P1: enrollment (version 0.0.3-p1)

Button **4. Enroll this phone for an account**: scan the QR that
`agent-signer key create --phone <label> --agent <cfg>` prints, same
transport and commitment check as a sign request. The app shows the chain,
the account, the label and the §5.6 notice for this phone's tier; on a
TEE-only phone the button reads "I understand, enroll". On yes it creates a
**new** key for that account (alias by chain and account, design §5.1) with
the attestation challenge `sha256("TPM_sign/v1/enroll" ‖ commitment)`
(§5.2), shows the key's **fingerprint** in a dialog that stays — the laptop
asks the owner to type at least its first two groups, because nothing else
authenticates an enrollment answer until P3 and a host in the path could
grind a one-group match — and posts the public key, the tier, and the
attestation chain as base64 DER. The laptop answers that POST only after
the owner confirmed the fingerprint there, so the app waits up to five
minutes for it. The enrollment record (§5.4: label, chain, account, tier,
key — nothing secret) is *pending* until the laptop answers 200; on any
failure (a timeout, a rejected answer, a tier the laptop would refuse) the
key and the record are deleted, so the account can be enrolled again; a
relaunch shows the fingerprint of a pending enrollment again. Confirmed records
are listed at launch, a missing key flagged. On no it posts a refusal.
Button 3 then signs with the account's enrolled key and, for now, falls
back to the P0 key for accounts enrolled by hand (to go with P2).

The laptop writes the enrollment (request, answer, `attest-*.der`) with
`--out <dir>`; verifying the chain there is P3.

## P2: owner-core on the phone (version 0.1.0-p2)

`build-core.sh` builds `mobile/owner-core` with `--features ffi` for
`arm64-v8a` through `cargo-ndk` (about 1.2 MB, into `app/src/main/jniLibs`,
not committed) and generates the Kotlin bindings with `uniffi` 0.32 into
`app/build/generated/uniffi` (a source set of the app). The bindings load
the library through JNA. The surface is design §7.2: `parseQr`,
`openRequest` → a `ReviewHandle` with `verdict`, `sections`, `text`,
`needsSecondConfirmation`, `effects`, `digestToSign`, `finish` and
`refuse`; `fingerprintOf`, `attestationChallenge`, `defaultGasCapWei`,
`coreVersion`.

Button **3** now does what §6 asks: owner-core parses the request once,
with the phone's confirmed enrollments as the enrolled accounts; a refusal
posts a refusal with the core's reason; otherwise the decoded operation is
shown in a dialog with one Sign action, bold effects get a second
confirmation in plain words, and the fingerprint prompt signs the
`userOpHash` the core recomputed — never the laptop's number. The core
converts the DER signature, normalizes low-s, verifies it and builds the
response. The P0-key fallback is gone: an account must be enrolled. The QR
is parsed by the core too (`parseQr`, which refuses loopback on the phone).

Since 0.2.0-p2 the core names the project's contracts from the table it
embeds (`owner-core/src/facts.rs`, design §6.7): on Base Sepolia the
canonical deployments and USDC; in a development build
(`OWNER_CORE_FEATURES=ffi,test-chains`) also the CLI's local anvil chain,
and the launch line then shows `+test-chains`. Where the build has no
facts the review errs on the side of emphasis and refusal, as before.
Button 4 opens the enrollment through the core (`openEnrollment`): the
dialog lists the laptop's pins as unverified names and the ones ignored
because the app knows those addresses itself, and says when the app has
no facts for the chain. The review dialog renders the core's sections
with titles and effects in bold, and its Sign button is enabled only once
the text has been scrolled to its end (§6.6).

### P2 run record — the phone decodes, recomputes and signs (2026-11-12, app 0.1.0-p2)

The same script. The phone enrolled a new key (fingerprint over USB), root
was handed to it, and on the second QR the app showed the review built by
owner-core on the phone — the call `increment()` on the counter's address,
the maximum gas cost, every hash-covered field — and signed the
`userOpHash` the core recomputed; the laptop verified that signature over
its own hash, so the two parses agreed byte for byte:

```
phone:          signed, signature verified against the owner key
path:           root (owner key)
included: tx 0xbd1b018c40b624002dde0c82189a20c8e402ba0e1c2cea7c4d3918cda3bf0ac4 (block 5, 126989 gas)
phone-signed root operation included on anvil; the agent still runs:
test phone_owner_real_device ... ok
```

## Showing a key, and keeping one (version 0.4.0-p4, issue #38)

An enrollment could end with the laptop saying "enrolled" and the phone
having deleted the key: the laptop's confirmation lost on the way, or
replaced by a host on the path, which needs no secret. The handover then
gave root to a key nobody held. Two changes in the app, one on the laptop:

- **The key is kept.** A missing or foreign reply to the enrollment answer
  says nothing about what the laptop has, so the app keeps the key as
  unconfirmed and says so in a dialog of its own: the first device run
  showed that a line in the log, under the fingerprint dialog, is not
  seen. Only a key that never left the phone (its
  creation failed) is deleted. An unconfirmed key is replaced by the next
  enrollment of the same account, after the owner's yes.
- **The phone can show a key** (design §2.2, §2.4). Either scan button
  answers a `health-request`: the core checks it and decides whether this
  phone can answer, the dialog says which key and account, and after the
  fingerprint the key signs `sha256("TPM_sign/v1/health" ‖ laptopNonce ‖
  phoneNonce)`, with a nonce the core draws. It is never an operation. A
  key the phone has shown is confirmed from then on: the laptop may make
  it root on that answer.
- **The laptop asks before the handover**: `owner set-root … --to-phone
  <label>`, and `key check --phone <label>` at any time. The CLI accepts
  this app from version code 11.

### Fetching the request again (version 0.4.9)

A fetch of the request from the laptop that does not reach it is tried
again: each try may take 3 seconds to connect, with a pause of one second,
for 30 seconds from the first; an answer from the laptop, whatever it is,
is final, and the laptop serves the request to every fetch that carries
the session's token. While it waits the app says "the laptop did not
answer yet (…); trying again". It covers a phone whose Wi-Fi is still
joining when the code is scanned, and a phone that falls back to mobile
data for a moment. 0.4.8 made one try of 10 seconds and then showed the
failure dialog.

[V] 0.4.9 on a phone, 2026-11-29, updated in place over 0.4.8 (the
enrollments kept). With its Wi-Fi switched off over USB before the code
was scanned and back on four seconds after, the app's first try, over
mobile data, failed ("SocketTimeoutException; trying again"), the next one
reached the laptop, the review showed, and the refusal reached the laptop
("the phone refused: user"); nothing was signed. A first build, with tries
of 10 seconds and a window of 20, gave up: its second try, still over
mobile data, outlasted the window.

### The divided policy (version 0.4.8, core 0.3.10)

The build knows the divided `AgentPolicy` (#251), deployed on 2026-11-28
at `0xB9028D3f62B18c2673e7139D7beCa63Dbd5c9cdF` on Base Sepolia, Sepolia
and Arc testnet, and its Safe judge `SafeShapes` at
`0xd1c99a6756b691F606a7B97AEF4f1cc8A4d700Ad` with the code hash read from
each chain ([`docs/DEPLOYMENTS.md`](../../docs/DEPLOYMENTS.md)).

- A mandate that allows a Safe's `execTransaction` or `multiSend` pins the
  judge: "Shape judge: SafeShapes (judge … verified in this build)". One
  that allows them without a judge, or pins a judge or code the build does
  not know, is refused.
- Naming a mandate's guardian (`setGuardian`) is shown in bold, with what a
  guardian may do: pause a shape judge or a venue of that mandate and lift
  its own pauses, never the owner's. A pause names the module and the
  permission; lifting one is shown in bold.
- On Arc testnet a mandate may count USDC's ERC-20 face as native value:
  "One budget". A face that is not the chain's gas token, or at other
  decimals, is refused.
- The instance it replaced, `0xdA16ba0d5C8aC6D5599A444c1e1e3bCD6c97c0C6`,
  is named as superseded, and a mandate for it is refused, as for every
  superseded instance.

[V] 0.4.8 with core 0.3.10 on a phone, 2026-11-28, updated in place over
0.4.7 (`adb install -r`; the enrollments were kept). It approved four
owner operations, each reviewed as the CLI's preview printed it: on Arc
testnet the payments mandate moved to the divided policy with "One budget"
in bold, the bridge mandate likewise, and a guardian for the bridge
mandate in bold; on Sepolia the recipes mandate with its five venues, each
decoder "verified in this build", then that mandate with CoW Swap added
and a guardian for it. The transactions are on
[`docs/CIRCLE.md`](../../docs/CIRCLE.md) and [`docs/DAPPS.md`](../../docs/DAPPS.md).

### The policy of 2026-12-03 (version 0.4.10, core 0.3.11)

The build knows the `AgentPolicy` deployed on 2026-12-03 on Base
Sepolia and Sepolia and on 2026-12-04 on Arc testnet at
`0xA093527dD217A4BA397D611F3c3F161358fEEC9c`
([`docs/DEPLOYMENTS.md`](../../docs/DEPLOYMENTS.md)), with everything the
build before it knew of the divided policy.

- It is the first policy the build accepts as a predecessor: a mandate
  that continues an ended installation on it shows "Continues: permission
  … on … (code hash …, the one this build knows)", and one that pins
  another code hash for it is refused (#287, #304).
- At a venue of rules, a function that charges no token is shown in bold,
  "Charged: nothing — this call counts against no budget", with a warning
  for the venue (#282).
- The instance it replaced, `0xB9028D3f62B18c2673e7139D7beCa63Dbd5c9cdF`,
  is named as superseded, and a mandate for it is refused, as for every
  superseded instance.

[V] 0.4.10 with core 0.3.11 on a phone, 2026-12-05, updated in place over
0.4.9 (`adb install -r`; the enrollments were kept). It approved three
owner operations, the CLI having printed beforehand the review the phone
shows for each: on Arc testnet the payments mandate moved to the policy of
2026-12-04 with "One budget" in bold, and the bridge mandate with its
guardian in bold; on Sepolia the trading mandate with its six venues, the
withdrawals at three of them shown "Charged: nothing — this call counts
against no budget". For that one the phone asked a second time before it
signed, listing the marked arguments [the owner's report of the run]. The
"Continues:" line was not met on a phone: the instance these mandates
left cannot be a predecessor. The transactions are on
[`docs/REDEPLOY.md`](../../docs/REDEPLOY.md#moving-permissions-to-the-policy-of-2026-12-03-2026-12-05).

### Bids at Seaport (version 0.4.11, core 0.3.12)

The build reads a mandate of bids at Seaport
([#322](https://github.com/postcryptum-research/agent-keys/issues/322)):
the decoder `0x713165a6157a4B2952A775A9D1C9948D9a703128` on Base Sepolia
and Sepolia is a venue it knows by address and code, where the builds
before it refused a mandate that named it.

- The rows are a bid's own: "Bids at", "Items go to: this account only",
  "May bid: for one item of the collection …: at most … for it" for each
  collection, the bids' longest life, when a bid is charged, who may fill
  it, and the conduit that takes the tokens.
- **A bid can outlive its mandate**, and the phone says so in bold and as
  a warning, so the verdict is one with warnings: a bid Seaport has
  validated is filled without asking the account again until it ends;
  removing the mandate does not stop it, taking the allowance back does.
- A collection whose highest price is below one unit of the token is
  refused: no bid could be made for it.

No run of this build on a phone is recorded here yet.

### The policy of 2026-12-17 (version 0.4.12, core 0.3.13)

The build knows the `AgentPolicy` deployed on 2026-12-17 on Base
Sepolia, Sepolia and Arc testnet at
`0x0cE01e5dC94cCa22db64D9c846ccfb9a5F4B35Aa`
([`docs/DEPLOYMENTS.md`](../../docs/DEPLOYMENTS.md)), with everything the
build before it knew.

- It is the first deployed policy the build knows to take totals over a
  mandate's life (#470): a mandate with totals for it shows a row for each
  ("Total", "Token total", "Token id total"), and "At most in all" takes
  them into its bound. An earlier build refuses such a mandate on the
  three networks.
- The instance it replaced, `0xA093527dD217A4BA397D611F3c3F161358fEEC9c`,
  is named as superseded, and a mandate for it is refused, as for every
  superseded instance. It stays a predecessor: a mandate for the current
  policy that continues an ended installation on it shows "Continues:
  permission … on … (code hash …, the one this build knows)", so a
  rotation off it is shown with its spent amounts carried, and one that
  pins another code hash for it is refused (#287, #304).

[V] 0.4.12 with core 0.3.13 on a phone, 2026-12-17, the regular build,
updated in place over 0.4.11 (the enrollments were kept: its keys signed
both operations below). It approved two owner operations, each the
rotation of a mandate off the instance of 2026-12-03 to the policy of
2026-12-17:

- on Arc testnet the payments mandate, `0x61726337` → `0x61726342`, in
  three calls:
  [`0x61b37582f2ea9c359f5ef45fa8b9d5336cab64612300006781e70dd7c52b6704`](https://explorer.testnet.arc.io/tx/0x61b37582f2ea9c359f5ef45fa8b9d5336cab64612300006781e70dd7c52b6704)
  (block 77773423, 08:03:02 UTC);
- on Sepolia the mandate with six venues and a guardian, `0x72637034` →
  `0x72637035`, in ten calls:
  [`0x6c11c6d140145d5a5aeb89183b9b7d30e1ee6e7171b6d4176daeb89e91ca9543`](https://sepolia.etherscan.io/tx/0x6c11c6d140145d5a5aeb89183b9b7d30e1ee6e7171b6d4176daeb89e91ca9543)
  (block 12354856, 08:03:48 UTC).

What its review showed for each:

- the new policy by name, "AgentPolicy (verified in this build)";
- the row "Continues" for the permission left behind, "on
  0xA093527dD217A4BA397D611F3c3F161358fEEC9c — AgentPolicy v3
  (superseded) (verified in this build) (code hash
  0x0216e9659b491254189203b180883fbeb70923758f428505aa9e8fe2e4dd73db, the
  one this build knows)", with "v8" for "v3" on Sepolia;
- the row "At most in all: each budget above at most 15 times over: 15
  periods from … until Valid until, the first and the last included"
  (#468).

On Sepolia the laptop printed the warning that the agent picks some
arguments at three venues and that some calls are charged to no budget.
The rows of a total were not met on the phone: neither of these mandates
has one. The whole run, with the agent's operations under the new
mandates, is on
[`docs/REDEPLOY.md`](../../docs/REDEPLOY.md#moving-permissions-to-the-policy-of-2026-12-17).

### The policy of 2026-12-18 (version 0.4.14, core 0.3.15)

The build knows the `AgentPolicy` deployed on 2026-12-18 on Base
Sepolia, Sepolia and Arc testnet at
`0x1fCc37F0227046d939cccb04D7Fb89C1774603B4`
([`docs/DEPLOYMENTS.md`](../../docs/DEPLOYMENTS.md)), with everything the
build before it knew.

- The policy holds on chain what the review has refused since core 0.3.14
  (#495): a mandate that names a validator of the account as a target, or
  a module's `onInstall` or `onUninstall` on any target. The review
  refuses such a mandate whichever policy it is for.
- It takes totals over a mandate's life (#470), as the instance it
  replaced did: a mandate with totals for it shows the rows of a total.
- The instance it replaced, `0x0cE01e5dC94cCa22db64D9c846ccfb9a5F4B35Aa`,
  is named as superseded, and a mandate for it is refused, as for every
  superseded instance. It stays a predecessor, and so does the one before
  it, `0xA093527dD217A4BA397D611F3c3F161358fEEC9c`: a mandate for the current
  policy that continues an ended installation on either shows "Continues:
  permission … on … (code hash …, the one this build knows)", so a
  rotation off either is shown with its spent amounts carried, and one
  that pins another code hash for it is refused (#287, #304).

No run of this build is recorded here yet.

### USYC's Teller on Arc testnet (version 0.4.15, core 0.3.16)

The build knows the decoder of rules for USYC's Teller on Arc testnet,
`0x98E846cf22F0Cbe3485C633e44f0A04d67CC1438`, deployed on 2026-12-19
([`docs/DEPLOYMENTS.md`](../../docs/DEPLOYMENTS.md)), with everything the
build before it knew. A mandate with calls at the Teller shows "Calls at:
USYC Teller", each function with the rule for each of its arguments, and
the owner's allowance of USDC to the Teller as "Allowance to the venue". An
earlier build refuses such a mandate: the decoder is not one it knows.

No run of this build is recorded here yet.

### Circle's Gateway on Base Sepolia and Arc testnet (version 0.4.16, core 0.3.18)

The build knows Circle's Gateway intent decoder,
`0x2404898Ca32b6c05EB3F0f33cA6a034F69661099`, deployed on 2026-12-19 on
Base Sepolia and on Arc testnet, each with that chain's code
([`docs/DEPLOYMENTS.md`](../../docs/DEPLOYMENTS.md)), with everything the
build before it knew; it reads a Gateway mandate as core 0.3.17 does. A
mandate with transfers at Gateway shows "Transfers at: Circle Gateway",
each route with the chain it goes to, its recipient and Circle's fee cap,
how long the account vouches for a transfer, the deposits and the owner's
allowance of USDC to Circle's Gateway wallet as "Allowance to the venue",
and in bold that Circle asks the account once. An earlier build refuses
such a mandate: the decoder is not one it knows. The transfers from Arc
testnet into Base Sepolia need a Gateway mandate on Arc testnet approved
with this build or a later one
([`docs/CIRCLE.md`](../../docs/CIRCLE.md#gateway-both-ways-between-base-sepolia-and-arc-testnet-2026-12-19)).

No run of this build is recorded here yet.

### A token paid to a list or to nobody (version 0.4.17, core 0.3.19)

A token is paid to a list of addresses or to nobody (#514). The core
refuses an install whose token has no payee list beside a `transfer` or
`transferFrom` of it on the allow-list, or beside x402 payments in it: the
agent would pick who is paid. The refusal names the function or the x402
payment and the token. A token without a list that the agent can neither
transfer nor pay x402 in, a venue's token, reads "none — paid to nobody",
with what an approval of it reaches where the mandate lists one. An
earlier build showed the refused mandates with a "Token payee: anyone"
row ([`docs/AGENT_CONFIG.md`](../../docs/AGENT_CONFIG.md#who-a-token-may-be-paid-to)).

No run of this build is recorded here yet.

### BNB Smart Chain testnet and Arbitrum Sepolia (version 0.4.18, core 0.3.20)

The build knows two more test networks, where this project's contracts
were deployed on 2026-12-19
([`docs/DEPLOYMENTS.md`](../../docs/DEPLOYMENTS.md)): BNB Smart Chain
testnet (chain 97) and Arbitrum Sepolia (chain 421614), with everything the
build before it knew. On each the current policy, its signer, its
validators and `SafeShapes` are at the addresses of the other chains. On
chain 97 the venues are a swap at PancakeSwap's router through the swap
decoder `0x1aa0562c7552e3B8b944f52C7F7ECa902C31416F` and bids at Seaport,
and the gas token is tBNB: a mandate's native cap and budget and an
operation's gas are named in tBNB, with no note on a second form of the
balance, since tBNB has no ERC-20 face. On chain 421614 the venues are a
swap at Uniswap's SwapRouter02, bids at Seaport and Circle's Gateway, and
the build knows Circle's USDC there; a Gateway route from any of the four
Gateway chains may go to Arbitrum Sepolia (Circle's domain 3). An earlier
build names nothing on these two chains and refuses what it cannot
classify.

[V] 0.4.18 with core 0.3.20 on a phone, 2026-12-20: the first run on BNB
Smart Chain testnet. Over three QR codes it enrolled a key for the account
there, showed that it holds that key before root was handed to it, and
approved the swap mandate after its review, which named the policy, the
router and the decoder "verified in this build", and showed WBNB and BUSD
by address in raw units and the swap decoder as Uniswap's, which 0.4.19
corrects (below). The transactions are on
[`docs/DAPPS.md`](../../docs/DAPPS.md#on-a-chain-the-first-run-on-bnb-smart-chain-testnet-2026-12-20).

[V] The same build, the same day: the first run on Arbitrum Sepolia. Over
three QR codes it enrolled a key for the account there, showed that it
holds that key before root was handed to it, and approved the swap mandate
after its review, which named the policy, the Uniswap router and the
decoder "verified in this build" and USDC in USDC, and showed WETH by
address in raw units, which no build names on this chain yet. The review
showed "Budget: 0 ETH" without saying that the agent's gas must then be
paid by a paymaster, and showed neither Circle's paymaster nor the owner's
allowance to it, which are outside the mandate. The transactions and these
findings are on
[`docs/DAPPS.md`](../../docs/DAPPS.md#on-a-chain-the-first-run-on-arbitrum-sepolia-2026-12-20).

### WBNB and BUSD on BNB Smart Chain testnet (version 0.4.19, core 0.3.21)

The build knows two tokens on chain 97, read from the chain on 2026-12-20:
WBNB `0xae13d989daC2f0dEbFf460aC112a837C89BAa7cd` and BUSD
`0xeD24FC36d5Ee211Ea25A80239Fb8C4Cfd80f12Ee`, each with 18 decimals and no
signing domain. A mandate's limits and totals of either, a swap's lowest
price and an allowance to the venue read in WBNB and BUSD, where the build
before it showed their addresses and raw units. Each venue's decoder is
named after its venue: on chain 97 the swap decoder is the "PancakeSwap
swap decoder", which the build before it called Uniswap's; on the other
chains every decoder keeps its name.

No run of this build is recorded here yet.

### A token id paid to a list or to nobody (version 0.4.20, core 0.3.22)

An ERC-6909 id is paid to a list of addresses or to nobody, as a token is
(#514). The core shows an id's payee list, named by the id's `idAsset` in
the install data, as "only to" rows, and refuses an id without one beside
its contract's `transfer` or `transferFrom` on the allow-list: the agent
would pick who receives it. An id with `approve` alone reads "none — paid
to nobody". A list for an id goes only to a policy module the build knows
to take one, which the instance of 2026-12-22 is the first deployed to be.
An earlier build showed every id contract with a bold "Token id payee:
anyone" row. The same build shows a mandate's ceiling on the price per
gas, `maxFeePerGas`, in gwei and in wei, or "no ceiling", and refuses a
ceiling for a policy module it does not know to hold one (#514). And each
paymaster the mandate names: a sponsor that bills nothing, or one that
bills a limited token at the mandate's price per native coin, or "none:
the account pays its own gas"; it refuses what the policy refuses at
install, and paymasters for a module not known to take them.

No run of this build is recorded here yet.

### The policy's records part named (version 0.4.21, core 0.3.23)

The core names the policy's third fixed part, `policyRecords` in a
deployments file, "AgentPolicy records code", and a superseded one as
"AgentPolicy records code v<n> (superseded)", as it names `policyInstall`
and `policyViews` (#251): the policy runs it by DELEGATECALL, for the
registration of an x402 authorization or an order and for an x402
reclaim, so it is never a module the review reads, and an account
installs the policy alone. What the review shows of a mandate does not
change: the install data, and the policy's interface at its address, are
the same. The test networks' files name the records code since the
redeploy of 2026-12-22.

No run of this build is recorded here yet.

### The policy of 2026-12-22 (version 0.4.22, core 0.3.24)

The build knows the `AgentPolicy` deployed on 2026-12-22 on the
five test networks at `0x7F6a41092352164d66F0be0D0a5Da7e8df56CD17`
([`docs/DEPLOYMENTS.md`](../../docs/DEPLOYMENTS.md)), with everything the build before it knew.

- The policy takes what the review has shown since core 0.3.22:
  a payee list for an ERC-6909 id, a ceiling on the price per gas and the
  paymasters a mandate names (#514). Until now only the local test chain's
  policy did, so this is the first build that shows such a mandate on a
  test network.
- Its three parts are named, each at one address on every network, and none
  is ever a module the review reads.
- The instance of 2026-12-18 that it replaced is named as superseded. No new
  mandate is read on it, and a rotation off it to the current one carries
  its counts, held to its code hash, as off those of 2026-12-17 and
  2026-12-03.
- On Sepolia, Circle's Gateway decoder is read from the build's facts.

No run of this build is recorded here yet.

### A recovery key with a delay (version 0.4.23, core 0.3.25)

The review of an installed recovery key says when it could take the account
over (#557): "at once, with no delay" on `P256RecoveryValidator`, or, on
`TimelockedP256RecoveryValidator`, "3 days after a start that is seen on
chain", the delay being the one in the install data. Install data every
instance of the validator would refuse is refused here: a delay under 10
minutes or over 30 days, no delay, or more behind it. A delay under one day
gets a bold row of its own, "Short recovery delay"; an instance deployed
for a network that is no test network refuses it on chain (#588). No mandate may name that validator as a
target, as none may name the other. The delayed validator was on no network
before 2026-12-24: a build knows its address from the first deployments
file that names it, and version 0.4.25 is the first with such a file.

No run of this build is recorded here yet.

### A rotation against the mandate it replaces (version 0.4.24, core 0.4.0)

The mandates this phone signs are kept with their enrollment, and a
rotation is compared with the one it replaces, under "Against the mandate it
replaces" (#514, item 2;
[`MOBILE_OWNER_DESIGN.md`](../../docs/MOBILE_OWNER_DESIGN.md#63-decoding-the-calldata)):
each term that lets the agent do more is in bold and asks a second time, and
a rotation that loosens nothing is one tap. Deleting the enrollment deletes
them. After the update from an earlier version the app has none, so the
first rotation of a mandate reads "Not one this phone signed".

No run of this build is recorded here yet.

### A budget period of one second (version 0.4.26, core 0.4.2)

The review refuses the install of a mandate whose budget period is one
second ([#568](https://github.com/postcryptum-research/agent-keys/issues/568),
[#628](https://github.com/postcryptum-research/agent-keys/pull/628)). The
policy takes an operation only in a window of two seconds or more, so such
a mandate would install and nothing would ever validate under it: the
owner would have confirmed a mandate that can never be used. A mandate of
that period already on chain is still read, so that the review of its
removal can say what ends. The build knows the modules of the build before
it and nothing else changes.

What was run, on 2026-12-25 (UTC), with the regular build of this version
(commit `b6930ade1e91795cf20cdbeeaf4f96420b6401da`) put over version 0.4.25
in place:

- **The refusal, on a fork.** A rotation of `0x61726234`, the swap mandate
  of `0x7aB9A3CCB9DA40483454f1E38e1454A618715dA0` on Arbitrum Sepolia
  ([`docs/REDEPLOY.md`](../../docs/REDEPLOY.md#moving-accounts-to-the-instances-of-2026-12-24)),
  to the same terms under another id with a budget period of one second
  was prepared against a local fork of that chain, so nothing went to a
  real one. It was prepared with `agent-signer` 0.1.0-pre.5, the release
  before the rule: the tool of today refuses such a config itself and
  would have asked the phone nothing. That tool's own print of the review
  read "Budgets renew: every 1 seconds" and refused nothing. The phone
  refused, and the tool ended with status 1 and the phone's reason:
  "the phone refused: core (this mandate's budget period is one second:
  the policy takes an operation only in a window of two seconds or more,
  so the mandate would install and never be used; refused)". On the fork
  the mandate `0x61726234` was as before `[V the tool's output; the
  phone's screen was not recorded]`.
- **A health check through the cable.** The phone showed that it holds the
  account's owner key and signed a fresh digest, in a session whose code
  the tool drew itself with `--phone-host`
  ([`docs/PHONE_SESSION.md`](../../docs/PHONE_SESSION.md#over-the-usb-cable-android))
  `[V the tool's output]`.

Not run: a mandate of that period that is already on chain, read at its
removal; the same refusal for a first install, with no mandate replaced.

### The modules of 2026-12-24 (version 0.4.25, core 0.4.1)

The build knows the instances deployed on 2026-12-24 on the five test
networks ([`docs/DEPLOYMENTS.md`](../../docs/DEPLOYMENTS.md)), each at one
address on all of them, with everything the build before it knew.

- The `AgentPolicy` of that day is at
  `0x6C7D35414A2A3Fa1e7C3aa2AeB8f060bed52FF37`. It holds what the instance
  of 2026-12-22 held, and its records code returns the native charge of a
  reclaimed x402 payment where the mandate has a native face (AK8-11 of the
  eighth audit,
  [#566](https://github.com/postcryptum-research/agent-keys/issues/566)).
  The instance of 2026-12-22 is named as superseded, and so is its records
  code. No new mandate is read on it, and a rotation off it to the current
  one carries its counts, held to its code hash, as off those of
  2026-12-18, 2026-12-17 and 2026-12-03.
- `P256Validator`, `P256RecoveryValidator` and `P256Signer` are the
  instances that refuse the curve's point with x = 0 at install, a key the
  ones before them would store and then read as none
  ([#577](https://github.com/postcryptum-research/agent-keys/issues/577)).
  Those they replaced are named as superseded. No mandate may name a
  validator of either age as a target, a recovery key on the superseded
  validator is read as one that can take the account over, and a mandate is
  read with the current signer alone.
- `TimelockedP256RecoveryValidator` is at
  `0x3c7DcC103baEeaeBC43b648dB0484f0aC7D88860`, on a network for the first
  time, so this is the first build that reads a recovery key with a delay on
  a test network. A delay under one day has a row of its own in bold,
  "Short recovery delay" (AK8-17).
- It is the first numbered build with what the eighth audit asked of the
  review; [`CHANGELOG.md`](../../CHANGELOG.md) names each fix.

Its runs are in [`docs/REDEPLOY.md`](../../docs/REDEPLOY.md#moving-accounts-to-the-instances-of-2026-12-24):
nineteen operations signed on the phone on 2026-12-25 (UTC), on four test
networks.

### The document behind a CoW Swap venue's appData (version 0.4.27, core 0.4.3)

The review shows what the orders of a CoW Swap venue commit to
([#670](https://github.com/postcryptum-research/agent-keys/issues/670)). A
venue's config pins `appData`, the hash of a document that CoW's order book
acts on: a partner fee and who receives it, calls made around an order.
Where the laptop sends that document beside the request, the phone hashes
what it was sent, and for the document that hashes to the pinned value it
shows the application, each partner fee with its recipient and each call
around an order, the fees and the calls in bold and among the warnings. A
document it does not read whole is shown as written, with the reason.
Without the document the review says, in bold, that the document the hash
stands for was not shown; the build before this one said that it does not
know what the hash stands for. The build knows the modules of the build
before it and nothing else changes.

No run of this build is recorded here yet.

### The modules of 2026-12-31 (version 0.4.28, core 0.4.4)

The build knows the instances deployed on 2026-12-31 on the five test
networks ([`docs/DEPLOYMENTS.md`](../../docs/DEPLOYMENTS.md)), with
everything the build before it knew.

- The current `AgentPolicy` is at
  `0x21DD7663E60edbf40d8EE6C7c0f77F821F8174f3`. The instance of 2026-12-24
  and its three parts are named as superseded. No new mandate is read on it,
  and a rotation off it to the current one carries its counts, held to its
  code hash, as off those of 2026-12-22, 2026-12-18, 2026-12-17 and
  2026-12-03.
- `P256Validator`, `P256RecoveryValidator`, `TimelockedP256RecoveryValidator`
  and `P256Signer` are the instances of the same day. Those they replaced
  are named as superseded: no mandate may name a validator of any age as a
  target, a recovery key on a superseded validator is read as one that can
  take the account over, and a mandate is read with the current signer
  alone.
- Every venue's decoder but those of rules is the instance of that day, held
  to the code hash read from each chain. A mandate that names a replaced
  decoder is refused.
- Two kinds of venue are known on a network for the first time: work paid
  through the job escrow of ERC-8183 on Arc testnet
  ([`docs/JOB_ESCROW.md`](../../docs/JOB_ESCROW.md)), and payment channels at
  x402's escrow on the four networks with a USDC of Circle's
  ([`docs/X402_CHANNELS.md`](../../docs/X402_CHANNELS.md)). With the second
  the build knows `VoucherValidator`, the module a channel's vouchers are
  signed through.
- It is the first numbered build with what the ninth audit
  ([#747](https://github.com/postcryptum-research/agent-keys/issues/747)) and
  the automated review after it asked of the phone's review;
  [`CHANGELOG.md`](../../CHANGELOG.md) names each fix.

No run of this build is recorded here yet.

### A replaced decoder keeps its venue's name (version 0.4.29, core 0.4.5)

The review names a decoder that a later one replaced after its venue
([#822](https://github.com/postcryptum-research/agent-keys/issues/822)). On
BNB Smart Chain testnet the swap decoder is PancakeSwap's, and so was the
one before it, `0x1aa0562c7552e3B8b944f52C7F7ECa902C31416F`: it reads
"PancakeSwap swap decoder v1 (superseded)". The build before this one
called it "Uniswap swap decoder v1 (superseded)", and a rotation off a
mandate that named it then showed a Uniswap venue removed and a PancakeSwap
one added. On the other four networks every name is as it was. The build
knows the modules of the build before it and nothing else changes.

A build with `test-chains`, the one for the CLI's local test chain, knows
there only the contracts that the CLI's tests install
([#823](https://github.com/postcryptum-research/agent-keys/issues/823)). It
took the rest of Base Sepolia's list as known at addresses that hold no
code on the local chain, the module of the payment channels among them.

No run of this build is recorded here yet.

### The modules of 2027-01-01 (version 0.4.30, core 0.4.6)

The build knows the instances deployed on 2027-01-01 on the five test
networks ([`docs/DEPLOYMENTS.md`](../../docs/DEPLOYMENTS.md)), with
everything the build before it knew. They carry the contract fixes of a
second reading of the tree before the tag of `v0.1.0-pre.6`
([`audits/reading-2027-01-01`](../../audits/reading-2027-01-01/README.md)).

- The current `AgentPolicy` is at
  `0xa644A43C5D1AdF2fa719A3eF4892751fFA8918f8`. The instance of 2026-12-31
  and its install and records parts are named as superseded; its views part
  did not change and is the current policy's too. No new mandate is read on
  the instance of 2026-12-31, and a rotation off it to the current one
  carries its counts, held to its code hash, as off those of 2026-12-24,
  2026-12-22, 2026-12-18, 2026-12-17 and 2026-12-03.
- `P256RecoveryValidator`, the recovery validator without a delay, is the
  instance of that day, at `0xDfAc574bC734652BBbaf830A539f597BeD47Cbd0`: until
  it is the account's root it accepts the takeover to itself and no other
  call ([#816](https://github.com/postcryptum-research/agent-keys/issues/816)).
  The one it replaced is named as superseded, and a recovery key on it is
  read as one that can take the account over. `P256Validator`, `P256Signer`
  and `TimelockedP256RecoveryValidator` did not change and stay the
  instances of 2026-12-31.
- The decoders of CoW Swap, of 1inch, of the swap router, of Seaport and of
  Circle's Gateway are the instances of that day, each held to the code hash
  read from its chain. A mandate that names a replaced decoder is refused,
  and the replaced one keeps its venue's name. The decoders of rules, of the
  job escrow and of the payment channels did not change.
- The validator of vouchers for the payment channels is the instance of that
  day, at `0xfd7dA8ce089d9Fb911690a491bA2C0DF55c685A6`: its code names the
  policy it speaks for.

No run of this build is recorded here yet.

### A chain whose gas token is not ether (versions 0.4.5 to 0.4.7)

The build knows Arc testnet (chain 5042002), where the gas token is USDC,
beside Base Sepolia and Sepolia.

- Every native amount on the review is named in the chain's gas token: on
  Arc "Maximum gas cost: … USDC", "Budget: … USDC".
- A mandate's review there says that USDC is the gas token and also a
  token, that each has its limit, and that both spend one balance.
- The default cap on an owner operation's gas cost is the chain's: 0.005
  of ether, and 3 USDC on Arc testnet (1 before 0.4.7). On 2026-11-27 the
  fee there moved between 30 and 566 gwei, and a mandate's install came to
  a maximum of 0.83 USDC.
- An allowance set to zero for the spender of a venue that leaves a mandate
  is accepted with the mandate that follows: it takes an allowance back and
  grants nothing. Before 0.4.6 the phone refused such an operation.
- The policy's two calls for x402 are named on a mandate's allow-list
  (`x402Authorize`, `x402Reclaim`), from 0.4.7. Before, they were shown as
  `0x4993d616` and `0xf3ea183e`.
- The app states its own version to the laptop as the build's, from 0.4.7:
  0.4.5 and 0.4.6 said "0.4.4".

[V] 0.4.6 with core 0.3.7 approved two mandates on Arc testnet and one on
Sepolia on 2026-11-27 ([`docs/CIRCLE.md`](../../docs/CIRCLE.md),
[`docs/DAPPS.md`](../../docs/DAPPS.md)).

[V] 0.4.7 with core 0.3.8 on a phone, 2026-11-27, updated in place over
0.4.6 (`adb install -r`; the enrollments were kept). The app's first line
read "owner-core 0.3.8 loaded". The payments mandate of the account on Arc
testnet was sent to the phone twice, to be installed again as it was. The
review, read from the phone's screen over USB, named both calls:
`AgentPolicy (verified in this build) · x402Authorize (0x4993d616)` and
`· x402Reclaim (0xf3ea183e)`, with the maximum gas cost in USDC and the
"One balance" line. The first was refused on the phone and nothing was
sent. The second was confirmed, and the operation the phone signed ran:
[`0x3bee588be33d2435214cba38dbfcf5b277e665c7552fd2a6d666364e79450ed9`](https://explorer.testnet.arc.io/tx/0x3bee588be33d2435214cba38dbfcf5b277e665c7552fd2a6d666364e79450ed9).
A third party's call on an allow-list is still shown by its selector: the
phone names what its build can vouch for.

### A failure is shown as a dialog (version 0.4.4, issue #215)

A failure opens a dialog "That did not work" with the reason, and stays in
the text area as before. Until this version it was only printed there,
under the buttons, and on the screen nothing seemed to happen. The dialog
opens for:

- an error after a scan or in any of the buttons' actions;
- a signature or a shown key that did not reach the laptop ("POST failed");
- a key the phone cannot show when the handover asks for it;
- an enrollment that could not be deleted, or was deleted in part.

When a request to the laptop's session does not get through, the dialog
adds that both must be on the same local network and that a VPN on the
phone can stand in the way. What is accepted or refused does not change.
The app has no automated test of its screens
([#218](https://github.com/postcryptum-research/agent-keys/issues/218)):
the dialog is checked by hand on a device.

### Deleting an enrollment (version 0.4.1-p4, issue #40)

**Delete an enrollment…** lists every key the phone holds a record of,
confirmed by the laptop or not. For the one picked, the app asks twice in
`owner-core`'s words (the same as on the iPhone): which key and account,
that the phone cannot see whether the key is root, that deleting the root
key takes the account with it unless a recovery key is installed, and to
look at `agent-signer owner status` on the laptop first, which prints the
root key's fingerprint. Then the fingerprint sensor. The Keystore entry
goes first and its record after it; if either cannot be removed the app
says which, and a record without its key shows as KEY MISSING.

**Delete test-chain enrollments (anvil 31337)** is the development build's
own action (`OWNER_CORE_FEATURES=ffi,test-chains`): one tap deletes every
enrollment of the local chain with its key, with no question and no
fingerprint, since a local chain is made anew on every run and its
accounts recur with new owners. A regular build does not show the button,
and the function behind it refuses there: in a regular build a key is
deleted by the list above alone, a test chain's key too (AK8-14 of the
eighth audit,
[#566](https://github.com/postcryptum-research/agent-keys/issues/566)). The
iPhone app shows its button on the same condition
`[V mobile/ios/OwnerApp/Views.swift]`. Until this change the Android
button was in every build, the release build of
`io.postcryptum.agentkeys.owner` included.

### Run record — deleting enrollments on the phone (2026-11-13, app 0.4.1-p4)

On the same TEE-only phone, which held ten enrollments left by the test
runs on the local chain, nine confirmed by the laptop and one not. No
laptop session is involved. Three things were done by hand:

1. an enrollment picked, **Delete…** on the first question, then **Keep
   the key** on the second;
2. the unconfirmed enrollment deleted: both questions, then the
   fingerprint;
3. a confirmed one deleted the same way.

The app's records, read off the phone before and after: ten, then eight,
the two deleted ones gone and the other eight as they were, so the
abandoned attempt deleted nothing. The app's log:

```
deleted the key RYVI6-CC4HZ-G5CWK-IVUMW and its record (account 0x3BEa5c36ED3bBa80b2Ae49d1967ea8969A17533c, chain 31337)
deleted the key 2GIQE-7OPFS-4IGNR-I23XP and its record (account 0xD4aB6e91eBCc742fd034Ee0fbe3BDFe3DFaAd713, chain 31337)
```

The first question as the phone showed it, for a third enrollment that
was then kept:

```
Delete this key?

Key CG3HB-VGOPQ-YPM2R-FQ7IO of account 0x5194787bC062021321f04Cf78E9dd022c678B9D3 on chain 31337 (owner-phone).

This phone cannot see whether the key is the account's root key. If it is, deleting it takes the account with it, unless a recovery key is installed.

Look on the laptop first: "agent-signer owner status" prints the root key's fingerprint and whether a recovery key is installed. Delete only when the root key there is another one than CG3HB-VGOPQ-YPM2R-FQ7IO.

A deleted key cannot be brought back.

                                   KEEP THE KEY    DELETE…
```

Not exercised on the device: a Keystore that refuses the delete, and a
record that cannot be removed after its key is gone. Since that run the
third paragraph of the question says "for this account" twice, so the
owner does not compare with the status of another account.

### Run record — the key shown before the handover (2026-11-13, app 0.4.0-p4)

The real-device test on the same TEE-only phone, three QR codes: the
enrollment, the phone showing the key, a signature. Private values are
masked. The transaction hashes were on the test's local chain, which was
not kept, and are left out. The enrollment, now with the boot state and
the handover's flag:

```
enrolled phone owner key "owner-phone" for account 0x38c09e253D5351767D6A512b3ed7dEd10B049A29 (chain 31337)
  public key     x = 0x5665946ca9f042d38f9b1484ce35cbb36954f3f0700a8fe4dbe967892a5f1dff
                 y = 0x181dce8fd06132f05b5eea1e91ceeeacd61bdb562f18f196bb3591352001d8a7
  fingerprint    2V7PJ-3M6BV-TAXVQ-7TH6L   ← not confirmed here (--phone-skip-fingerprint): the phone shows the same one
  security level tee — the processor's trusted mode, not a separate secure chip (attested)
  attestation    verified: 5 certificates to Google's remote-provisioning root (P-384); made for this request; the key is the one above; generated in the hardware, signs only after a biometric check
  made by        dev.tpmsign.owner.spike version code 11, signing certificate <sha256 of the developer's debug certificate> (accepted by --android-app-digest)
  boot state     verified (the phone's operating system, as its verified boot reports it)
  revocation     none of the chain is on Google's list (1773 entries, fetched now)
  note           attestation is evidence of where the key lives, not of whose phone it is; that is the QR's secret
  app            android 0.4.0-p4 (core 0.3.0+test-chains)

Nothing changed on-chain. Next, signed by the current owner key:
  agent-signer owner set-root --agent …/owner.json --validator <P256Validator> --public-key 0x5665946ca9f042d38f9b1484ce35cbb36954f3f0700a8fe4dbe967892a5f1dff,0x181dce8fd06132f05b5eea1e91ceeeacd61bdb562f18f196bb3591352001d8a7 --expect-fingerprint 2V7PJ-3M6BV-TAXVQ-7TH6L --to-phone owner-phone [--retire <validator>]
--to-phone makes the handover wait for the phone: one more QR, on which the phone shows that it holds this key.
Do not hand root to a phone key without it: if the phone did not keep the key, the account goes with it.
then point the config's owner at the phone (ownerPublicKey stays the account's creation key):
{ "owner": { "phone": { "label": "owner-phone", "platform": "android", "attestation": "tee", "revocation": "checked",
                        "bootState": "verified", "deviceCredential": false,
                        "publicKey": { … }, "fingerprint": "2V7PJ-3M6BV-TAXVQ-7TH6L" } } }
```

The handover, which waited for the phone (the second QR: "Show the key",
then the fingerprint), and the signature after it:

```
new root key:   fingerprint 2V7PJ-3M6BV-TAXVQ-7TH6L
…
tpmsign:1?u=http://192.168.x.x:54783/s/<token>&h=<commitment>&k=<in the QR only>
waiting up to 180s for the phone…
phone:          holds the key 2V7PJ-3M6BV-TAXVQ-7TH6L (signed a fresh digest)
nonce:          0x1
…
root handed to 0xdA4cd5c37a5B888826A7A9e09dF6A9033A1550c2: tx <not kept> (block 4, 171228 gas)

root handed to the phone key 2V7PJ-3M6BV-TAXVQ-7TH6L.
…
phone:          signed, signature verified against the owner key
added permission 0x74657332 (valid 0 … 1826105903): tx <not kept> (block 5, 399078 gas)
the permission the phone installed is on-chain; the agent runs under it:
test phone_owner_real_device ... ok
```

Nothing was built or sent for the handover before the phone's answer: the
`nonce` line of the `set-root` operation comes after `phone: holds the
key`.

### Run record — the laptop's confirmation lost on the way (2026-11-13, app 0.4.0-p4)

The same test with `TPMSIGN_PHONE_PATH_ATTACKER=1`: a stand-in for a host
on the network shows its own QR in place of the laptop's, forwards the
phone's requests to the laptop untouched and replaces the laptop's reply
to the enrollment answer. The laptop accepted the enrollment; the phone
got no confirmation, so its key stayed unconfirmed. The transaction
hashes were on the test's local chain, which was not kept, and are left
out.

```
(this QR leads to a host on the path, not to the laptop; waiting for the phone…)

enrolling phone owner key "owner-phone" for account 0xD4aB6e91eBCc742fd034Ee0fbe3BDFe3DFaAd713 on chain 31337: …
waiting up to 180s for the phone…
enrolled phone owner key "owner-phone" for account 0xD4aB6e91eBCc742fd034Ee0fbe3BDFe3DFaAd713 (chain 31337)
  fingerprint    2GIQE-7OPFS-4IGNR-I23XP   ← not confirmed here (--phone-skip-fingerprint): the phone shows the same one
  security level tee — the processor's trusted mode, not a separate secure chip (attested)
  …

A host on the path replaced the laptop's reply: the laptop says "enrolled" above, the phone saw no confirmation
and says so. It must have kept the key all the same.

Before root goes to the phone's key, the phone shows that it holds it: scan the QR below and confirm on the phone.

new root key:   fingerprint 2GIQE-7OPFS-4IGNR-I23XP
phone key "owner-phone" for account 0xD4aB6e91eBCc742fd034Ee0fbe3BDFe3DFaAd713 on chain 31337: scan this with the owner app and confirm there. The phone shows that it holds the key 2GIQE-7OPFS-4IGNR-I23XP; nothing goes to the chain.
tpmsign:1?u=http://192.168.x.x:58687/s/<token>&h=<commitment>&k=<in the QR only>
waiting up to 180s for the phone…
phone:          holds the key 2GIQE-7OPFS-4IGNR-I23XP (signed a fresh digest)
…
root handed to 0xdA4cd5c37a5B888826A7A9e09dF6A9033A1550c2: tx <not kept> (block 4, 171240 gas)

root handed to the phone key 2GIQE-7OPFS-4IGNR-I23XP.
…
phone:          signed, signature verified against the owner key
added permission 0x74657332 (valid 0 … 1826106472): tx <not kept> (block 5, 399078 gas)
test phone_owner_real_device ... ok
```

So the Keystore key that the app kept without the laptop's confirmation
was shown to the laptop, became root and signed. With the app before
0.4.0 the key would have been deleted at the first step and root handed
to it regardless. The phone's own words for the unconfirmed enrollment
were only a line in its log, under the fingerprint dialog, and the person
running the test did not see them. The app now says it in a dialog.

The run was repeated with that build (account
0xCd6e30783b6fe51c0722Dba1363dc8F8F2b5B8b3, key SMSGE-22ERB-P2SES-E3PZF,
the same lines and the same outcome): right after Enroll the phone showed
"The laptop did not confirm this enrollment" on top of the fingerprint
dialog, it was acknowledged, and the key was then shown, made root and
used to sign. An earlier attempt of that run was abandoned at the second
QR, whose session of 180 seconds ran out while the person was away from
the phone; the handover then stops with "no answer from the phone",
nothing is sent, and the phone is left with one more unconfirmed key for
an account that no longer exists.

## P3: authenticated answers (version 0.3.1-p3)

The QR now carries the session's secret (`&k=…`, design §3.2). The core's
`parseQr` returns it, the app keeps it in memory for the session only, and
every POST — a signature, a refusal, an enrollment answer — carries
`X-TpmSign-Mac`, computed by the core's `answerMac` over the exact body.
The laptop ignores an answer without it, and answers an accepted one with
a confirmation MAC under the same secret: the app keeps a new key only on
that (`verifyConfirmation`), never on a bare `200`, and shows the laptop's
reason when an answer is turned down. The laptop still asks for the
fingerprint at enrollment by default, so the dialog says "type"; with
`--phone-skip-fingerprint` nothing is typed. The app needs agent-signer of
the same version: a QR without `k` is refused.

### P3: what the laptop checks in the attestation

The app has returned the Keystore's certificate chain since P1. From P3 on
`agent-signer key create --phone` verifies it (design §5.2) before it
accepts the answer: the chain to Google's root, the challenge bound to the
enrollment request, the key itself, where it lives (StrongBox or TEE), that
it was generated there and signs only after a biometric check, the locked
bootloader, and which app made it. A refusal ends the session with its
reason and the app deletes the key.

The phone's verified boot state decides how much "which app made it" is
worth, since the operating system is what names the app (issue #35).
Verified: accepted. SelfSigned, a custom system on a locked bootloader
such as GrapheneOS: accepted with a warning. Unverified: refused, unless
the enrollment passes `--allow-unverified-boot`, which gives up the app's
identity and the trust in the screen the fingerprint is read from; the
hardware facts still hold. Failed: refused. The result prints the state
(`boot state     verified`) and the config snippet records it
(`"bootState"`), beside `"attestation"` and `"revocation"`.

The attestation names the certificate the app was signed with. A debug
build is signed with the developer's own debug key, which no CLI can pin,
so the developer names it: the CLI prints the digest it saw when it
refuses, and `--android-app-digest <sha256>` accepts it. The flag is a
development build's: a `distribution` build of the CLI has none and
accepts the pinned release certificate alone (`docs/RELEASES.md`). For the
real-device test, `TPMSIGN_ANDROID_APP_DIGEST` carries it. To check a kept
enrollment again offline:

```sh
cd signer
TPMSIGN_ATTESTATION_DIR=<dir written by --out> TPMSIGN_ANDROID_APP_DIGEST=<sha256> \
  cargo test -p agent-signer a_real_enrollment -- --ignored --nocapture
```

Phones with remotely provisioned attestation keys carry a certificate that
lives about two weeks, so that check uses the request's own time.

### P3 run record — an authenticated, attested enrollment (2026-11-13, app 0.3.1-p3)

The same script on the P3 stack after its review. The QR carried the
session's secret, which the terminal no longer prints; the phone's
answers carried their MAC; the laptop verified the key attestation and
the revocation list before it accepted the enrollment, and answered with
its own MAC, on which alone the app kept the key. The script passes
`--phone-skip-fingerprint`, so nothing was typed; without it the CLI asks
for the fingerprint. The enrollment:

```
tpmsign:1?u=http://192.168.x.x:52726/s/<token>&h=<commitment>&k=<in the QR only>
waiting up to 180s for the phone…
enrolled phone owner key "owner-phone" for account 0x90aB6a48975CE55297c9A35CBC77F63f049E9716 (chain 31337)
  public key     x = 0x7e5d97fdb4db9426b8b7b2701fcf09ea68ceb26a5a909bfaf97a1af07f03ac2b
                 y = 0x45cc5cd1414d4774fa92adebd592d02b02672821b8c88d84c0fff6b915cab1ba
  fingerprint    DKIWB-JLPIT-FGQ6T-MQYZA   ← not confirmed here (--phone-skip-fingerprint): the phone shows the same one
  security level tee — the processor's trusted mode, not a separate secure chip (attested)
  attestation    verified: 5 certificates to Google's remote-provisioning root (P-384); made for this request; the key is the one above; generated in the hardware, signs only after a biometric check
  made by        dev.tpmsign.owner.spike version code 10, signing certificate <sha256 of the developer's debug certificate> (accepted by --android-app-digest)
  revocation     none of the chain is on Google's list (1773 entries, fetched now)
  note           attestation is evidence of where the key lives, not of whose phone it is; that is the QR's secret
  app            android 0.3.1-p3 (core 0.2.0+test-chains)

Nothing changed on-chain. Next, signed by the current owner key:
  agent-signer owner set-root --agent …/owner.json --validator <P256Validator> --public-key 0x7e5d97fdb4db9426b8b7b2701fcf09ea68ceb26a5a909bfaf97a1af07f03ac2b,0x45cc5cd1414d4774fa92adebd592d02b02672821b8c88d84c0fff6b915cab1ba --expect-fingerprint DKIWB-JLPIT-FGQ6T-MQYZA [--retire <validator>]
then point the config's owner at the phone (ownerPublicKey stays the account's creation key):
{ "owner": { "phone": { "label": "owner-phone", "platform": "android", "attestation": "tee", "deviceCredential": false,
                        "publicKey": { … }, "fingerprint": "DKIWB-JLPIT-FGQ6T-MQYZA" } } }
```

This is the output as that run printed it. The snippet has since gained
two records of what the result above already says, `"revocation":
"checked"` and `"bootState"`, and the result a `boot state` line; the run
was not repeated for them.

The handover followed, then the permission install, previewed on the
laptop and signed on the phone:

```
root handed to the phone key DKIWB-JLPIT-FGQ6T-MQYZA.

what the phone will show (owner-core 0.2.0+test-chains; pins as this config would send them now):
## Operation
Account: 0x90aB6a48975CE55297c9A35CBC77F63f049E9716
Chain: 31337
The laptop says: "owner operation (root)" (from the laptop — unverified)
## Call 1 of 2
Install agent permission: 0x74657332
Policy module: 0x12b7E79974CC4F4181a40Aa11f9d3170018ae0E2 — AgentPolicy (verified in this build)
Allow: 0xD2Adc331B867435b82Ceba1D4f7f715eeF9FdbC1 — demo counter (verified in this build) · increment (0xd09de08a)
Max value per operation: 0.000000000000001 ETH
Budget: 1 ETH
Valid from: now
Valid until: 2027-11-12 19:25:49 UTC (1826047549)
Signer module: 0xa19e6061b1C193573e5fe46c39363FfDd5CCA22E — P256Signer (verified in this build)
Agent key: OIPTD-GKQWZ-L7OXL-IVB5C
Validation nonce: 2
## Call 2 of 2
Allow permission 0x74657332 to call: execute (0xe9ae5c53)
## Cost
Maximum gas cost: 0.001094076619631145 ETH
## Details
nonce: key 0 (root), sequence 2
verificationGasLimit: 300000
callGasLimit: 409065
preVerificationGas: 100000
maxFeePerGas: 1352272833 wei
maxPriorityFeePerGas: 1 wei
EntryPoint: 0x0000000071727De22E5E9d8BAf0edAc6f37da032
expires: 2026-11-12 19:28:59 UTC (1794511739)
userOpHash: 0x4f0a98d711d3b38c164d54b79f110aebc13055145d4de6a571fc4fcb179dbfcc

tpmsign:1?u=http://192.168.x.x:52751/s/<token>&h=<commitment>&k=<in the QR only>
phone:          signed, signature verified against the owner key
path:           root (owner key)
added permission 0x74657332 (valid 0 … 1826047549): tx 0x67374e7b3cf25711fc822b16b6944e9ee6becc54a1d6c4acacc04bff4470a664 (block 5, 399078 gas)
the permission the phone installed is on-chain; the agent runs under it:
test phone_owner_real_device ... ok
```

That the phone signed at all shows the confirmation at work: the app
keeps a new key only when the laptop's reply is its MAC under the session
secret, and it had the key. The evidence the run kept was verified again
offline with the ignored test `a_real_enrollment`, with the same result.
An earlier run the same day, on the stack before its review, went the
same way with app 0.3.0-p3; it printed the session secret under the QR
and its enrollment answer said `core: none`, both since fixed.

### P2 run record — the phone names the mandate it signs (2026-11-13, app 0.2.0-p2)

The same script, with the app built as `OWNER_CORE_FEATURES=ffi,test-chains`
(launch line: `owner-core 0.2.0+test-chains loaded`). After the enrollment
and the handover, the operation was `permission add` for a new agent key.
The phone's review, built from the facts embedded in owner-core, showed the
install with its mandate; Sign became active at the end of the scroll; the
fingerprint signed; the agent then ran under the new permission:

```
phone:          signed, signature verified against the owner key
path:           root (owner key)
added permission 0x74657332 (valid 0 … 1826044451): tx 0x5f2ec1b3f9a31defc3375d82b656dd19928099130ee6b922ffc725b19ed63458 (block 5, 399078 gas)
the permission the phone installed is on-chain; the agent runs under it:
test phone_owner_real_device ... ok
```

The phone's log had rolled over before it could be read back, so the
screen's text is not quoted here. The laptop's preview before the QR is the
same review on the same embedded facts, and the anvil suite asserts its
rows for this operation: "Install agent permission", the policy and signer
modules "verified in this build", the allowed call on the demo counter, the
agent key's fingerprint.

### P2 run record, after review — a refusal and a payment (2026-11-12, app 0.1.0-p2)

With the review's rules from PR #30 and #31 on the phone and no build facts
yet, two runs of the same script:

- the counter increment was **refused on the phone**, and the laptop
  printed the phone's reason verbatim, before anything was signed:

  ```
  Error: key unavailable: phone "owner-phone": the phone refused: core (a call to 0x… with
  function 0xd09de08a this version cannot decode; from the root key it can move everything the
  account holds (expert mode is off))
  ```

- a payment of 0.001 ETH to an address the build does not know was shown
  in bold, needed the second confirmation, then the fingerprint, and
  landed:

  ```
  phone:          signed, signature verified against the owner key
  included: tx 0x4efc7ada24cbbefe054772bd9aa07b3b75c862c1c229dcf1174fc982a3b861b5 (block 5, 151714 gas)
  test phone_owner_real_device ... ok
  ```

The real-device test now sends that payment; the increment comes back
once slice 3 lets the phone know the counter.

### P1 run record — a real root operation on anvil, signed on the phone

`~/… phone-anvil-run.sh` (the ignored test `phone_owner_real_device`, the
phone's P0 key as the owner of a fresh anvil account, the Mac and the phone
on one Wi-Fi), 2026-11-11, app 0.0.2-p1:

```
tpmsign:1?u=http://192.168.x.x:56181/s/<token>&h=<commitment>
waiting up to 180s for the phone…
phone:          signed, signature verified against the owner key
path:           root (owner key)
gas paid by:    the account
userOpHash:     0xa728e32c6a39e5b1c49f54772d2360878826cc6800c9c67e863ca56f7e95f32b
delivery:       self-bundled via handleOps
included: tx 0x139037bb13352c1ab52d3f27adf119eb2fd2e3188512ef39960efd5c4b1e2e41 (block 3, 144077 gas)

phone-signed root operation included on anvil; the agent still runs:
done.
test phone_owner_real_device ... ok
```

On the phone: the QR scanned at once, the review showed the account, nonce
and hash, the fingerprint prompt signed, `signed and posted: HTTP 200`.

### P1 run record — enrollment, handover, a phone-signed operation

The same script with app 0.0.3-p1, later on 2026-11-11: the test now
enrolls first. A fresh anvil account owned by a software key; the phone
enrolls a new key for it (button 4, the TEE notice acknowledged), the
laptop hands root to that key with the fingerprint check, the phone signs a
root operation (button 3), the agent still runs:

```
tpmsign:1?u=http://192.168.x.x:50324/s/<token>&h=<commitment>
waiting up to 180s for the phone…
enrollment written to …/enrollment (5 attestation certificates)
enrolled phone owner key "owner-phone" for account 0xdc0fa0c9AA445eFE417d1C07Da7CdA4a934072C6 (chain 31337)
  public key     x = 0xa6a22946b6546621392368bf5aeec01d2432ac5b871ad9d36fc13fb444c0eed5
                 y = 0x216799da099495a257f2a9fa0d92ea94dcf3195ab88ac6d46ee99e183c4bf585
  fingerprint    ZOLH5-D2DIS-66ZBB-4T6NL   ← compare with the phone's screen
  security level tee (self-reported)
  attestation    5 certificates; verification against the platform's roots is the next step (design §5.2), …
  app            android 0.0.3-p1 (core none)

Nothing changed on-chain. Next, signed by the current owner key:
  agent-signer owner set-root --agent …/owner.json --validator <P256Validator> --public-key 0xa6a22946b6546621392368bf5aeec01d2432ac5b871ad9d36fc13fb444c0eed5,0x216799da099495a257f2a9fa0d92ea94dcf3195ab88ac6d46ee99e183c4bf585 --expect-fingerprint ZOLH5-D2DIS-66ZBB-4T6NL [--retire <validator>]
then point the config's owner at the phone (ownerPublicKey stays the account's creation key):
{ "owner": { "phone": { "label": "owner-phone", "publicKey": { … }, "fingerprint": "ZOLH5-D2DIS-66ZBB-4T6NL" } } }

root handed to the phone key ZOLH5-D2DIS-66ZBB-4T6NL.

phone owner "owner-phone": scan this with the owner app, review the operation, confirm.
key fingerprint: ZOLH5-D2DIS-66ZBB-4T6NL   userOpHash: 0x0dd703e590a76073d85f01a3a5159da0b0888355588867fa766c5e700f95865f
tpmsign:1?u=http://192.168.x.x:50362/s/<token>&h=<commitment>
phone:          signed, signature verified against the owner key
path:           root (owner key)
included: tx 0x5adc76bd46e3e9680fa57cc6dda6ca8fe37e10c76855cfa3cdf3847a6d061438 (block 5, 126989 gas)

phone-signed root operation included on anvil; the agent still runs:
test phone_owner_real_device ... ok
```

The phone showed the same fingerprint after enrolling, and listed the
enrollment at the next launch. The key enrolled here is a new Keystore
entry for that anvil account; the P0 key is untouched. The attestation
chain came back as five base64 DER certificates and was stored, not
verified: that check, with the challenge
`sha256("TPM_sign/v1/enroll" ‖ commitment)`, is P3. The test keeps the
evidence only when `TPMSIGN_PHONE_OUT` names a directory.

### P1 run record — the confirmed-fingerprint flow (2026-11-12, app 0.0.5-p1)

After the review of the enrollment PR: the laptop accepts an enrollment
answer only once the owner confirmed the fingerprint the phone shows, and
the app keeps the record pending until the laptop answers. Two things
surfaced on the real phone before this run passed, both fixed: the
fingerprint was printed only into the app's text area and was lost when
the activity was recreated (now a dialog that stays, and the pending record
keeps it); and the app gave its POST 10 seconds while the laptop held it
open during the prompt, so the app read the timeout as a refusal and deleted
the key (now the POST waits for the laptop's answer).

The run, with the fingerprint supplied over USB (`adb` reading the debug
app's pending record through `--phone-fingerprint-cmd`, a development flag
that was removed in P3, when the session secret made the typing optional):

```
waiting up to 180s for the phone…
an answer arrived; reading the fingerprint the phone shows through `…/phone-fingerprint-adb.sh`…
root handed to the phone key <fingerprint>.
…
phone:          signed, signature verified against the owner key
path:           root (owner key)
included: tx 0x1db3a33b4b6bc1a25231493a81957d4930a5c4d0b95912251980bbb2eed73dc3 (block 5, 126989 gas)
phone-signed root operation included on anvil; the agent still runs:
test phone_owner_real_device ... ok
```

Off-device, on the kept evidence (a preview of P3; a scratch check, not in
the repository):

| Check | Result |
|---|---|
| `openssl verify` of the five-certificate chain | `OK` against Google's remote-provisioning root (the second entry of `https://android.googleapis.com/attestation/root`), as in P0 |
| `attestationChallenge` in the key's certificate | equals `sha256("TPM_sign/v1/enroll" ‖ commitment)` recomputed from `enroll-request.json` |
| `attestationSecurityLevel`, `keyMintSecurityLevel` | both `TrustedEnvironment`, matching the answer's self-reported `tee`; `attestationVersion` and `keyMintVersion` 400 |
| `attestationApplicationId` | names the app's package |
