# iPhone owner app — P4

The second platform of [`docs/MOBILE_OWNER_PLAN.md`](../../docs/MOBILE_OWNER_PLAN.md)
(phase P4): the same loop as `mobile/android`, on the same `owner-core`. A
QR opens a session with the laptop; the core checks the request, decides
the verdict and gives the screen and the digest from one parse; the key
signs that digest; the laptop's confirmation is the only thing that makes
an enrollment permanent. The design is
[`docs/MOBILE_OWNER_DESIGN.md`](../../docs/MOBILE_OWNER_DESIGN.md) (§2,
§5.3, §6.6); development without an Apple organisation is
[`docs/MOBILE_DEV_MODE.md`](../../docs/MOBILE_DEV_MODE.md) §3.

**Status (2026-11-13): it passes the loop in the iOS simulator and on an
iPhone**, end to end against the real CLI on a local anvil. On the phone
the key lives in the Secure Enclave and signs after Face ID; the QR comes
through the camera. Nothing has run on Base Sepolia.

**Licence: Apache-2.0** ([`mobile/LICENSE`](../LICENSE)), as
`mobile/owner-core` (`docs/MOBILE_LICENSE_STUDY.md`). The bundle id of
the Debug (development) configuration is `dev.tpmsign.owner.spike`, the id
the keys of an installed development app are bound to; the Release
configuration is `io.postcryptum.agentkeys.owner` (the owner's decision of
2026-12-20, `docs/APP_ATTEST_ORG.md` §8).

| File | What |
|---|---|
| `build-core.sh` | `owner-core` as an `xcframework` (phone and simulator, arm64) and its Swift bindings |
| `project.yml` | the Xcode project as an `xcodegen` spec; the generated project is not committed |
| `OwnerApp/Model.swift` | the session: fetch, hand to the core, sign, answer. No rule lives here |
| `OwnerApp/Keys.swift` | the key: Secure Enclave on a phone, software in the simulator |
| `OwnerApp/Store.swift` | what the phone keeps per enrollment (§5.4), out of backups |
| `OwnerApp/Http.swift` | the two requests of a session, with the answer's MAC and the laptop's confirmation |
| `OwnerApp/Views.swift` | the screens: accounts, the enrollment prompt, the review |
| `OwnerApp/Scanner.swift` | the QR through the camera (phones only) |
| `OwnerAppUITests/OwnerRobot.swift` | the owner's hands for the simulator run, and its checks of the screen |
| `run-simulator.sh` | the whole loop in the simulator, one command |
| `install-phone.sh` | build, sign, install and start on a connected iPhone |

## Run it in the simulator

```sh
cd mobile/ios
./run-simulator.sh        # CARGO="cargo +1.94" if needed
```

Needs Xcode with an iOS simulator, `xcodegen`, `anvil`, and the Rust
targets `aarch64-apple-ios` and `aarch64-apple-ios-sim` (an Apple-silicon
Mac). No phone and no Apple account. It builds the core with the test
chain's facts, builds the app, and runs agent-signer's phone test
(`phone_owner_real_device` in `signer/crates/agent-signer/tests/anvil_cli.rs`)
against the app on a local anvil:

1. **Enrollment.** `key create --phone … --allow-no-attestation`; the app
   shows the account, the notice about its key and asks; a new key; the
   laptop confirms.
2. **The app shows that it holds the new key** (`owner set-root …
   --to-phone`, design §2.2): it signs a check value both sides contribute
   to. Only then the **handover**, signed by the account's current
   software key, to the app's key.
3. **A new agent permission, signed in the app.** The review names
   AgentPolicy, P256Signer and the demo counter from the build's own
   table, and shows the whole mandate.
4. **A change of the root key, signed in the app** (design §2.2): four
   calls, each effect in bold, and a second confirmation that lists them.
   Root then is the software key's again, which the test proves by using
   it.

The script runs the loop twice. The second time a host on the path
replaces the laptop's confirmation of the enrollment (issue #38): the
laptop says "enrolled", the app saw no confirmation. The app must keep its
key, unconfirmed, say so at the top of its screen, show the key when the
handover asks, and go on; the script checks the app's own log and the
robot's record of that notice.

Last, a session that fails (issue #215): the robot hands the app a QR that
is no session. The app must put the reason at the top of its screen, the
same one as in its log, and take it away on OK.

`ROBOT=0 ./run-simulator.sh` leaves the taps to you, in the Simulator
window. By default a UI test is the owner's hands. It taps what a person
would and checks what only the screen can show:

- every row the core produced for a review is on the screen, the
  emphasised ones marked `⚠` and no others;
- Sign is not enabled before the end of the review is on screen (§6.6);
- a second confirmation appears for the review with bold effects, and only
  for that one;
- the app is asked to show its key once, before any signature.

It keeps a screenshot of each step in `build/robot-screens-<run>`, and its
log (`build/robot-<run>.log`) has each review as the screen showed it. The script
fails if either half fails: the CLI's test, or the robot's checks.

### What is different in the simulator

Everything here is compiled only for the simulator
(`#if targetEnvironment(simulator)`); a phone build has none of it.

- **The key is software**, kept in the app's files, with no hardware and
  no biometric check. Its tier is `simulator`, the app says so on every
  screen that matters, and the laptop takes it only with
  `--allow-no-attestation`.
- **No camera.** agent-signer writes each QR's text to a file
  (`--phone-qr-file`) in the simulated device's `tmp` directory, and the
  app takes it from there.
- **The app's log** also goes to a file in that directory, for the robot.

## On an iPhone

What `docs/MOBILE_DEV_MODE.md` §3 describes, as it went on 2026-11-13 with
a free personal Apple Account:

1. Sign the Apple Account in to Xcode (Settings → Accounts). It need not be
   the account the phone itself uses.
2. Plug the phone in, tap "Trust This Computer", and turn on Developer
   Mode (Settings → Privacy & Security; the phone restarts).
3. Pick the team once. `xcodegen generate`, open `OwnerApp.xcodeproj`,
   target OwnerApp → Signing & Capabilities → Team. Xcode writes the
   team's id into the generated project (`grep DEVELOPMENT_TEAM
   OwnerApp.xcodeproj/project.pbxproj`). Keep it somewhere of your own: it
   is not in the repository and the project is regenerated.
4. Build, install and start:
   ```sh
   OWNER_CORE_FEATURES=ffi,test-chains ./build-core.sh     # the anvil run needs the test chain's facts
   DEVELOPMENT_TEAM=<your team id> ./install-phone.sh
   ```
   The first time, the phone refuses to start the app until the developer
   is trusted there: Settings → General → VPN & Device Management.
5. Run the loop from `signer/`, phone and Mac on the same Wi-Fi:
   ```sh
   TPMSIGN_PHONE_NO_ATTESTATION=1 TPMSIGN_PHONE_HANDOVER_BACK=1 \
     cargo test -p agent-signer --features insecure-software-keys \
     --test anvil_cli phone_owner_real_device -- --ignored --nocapture
   ```
   Five QR codes follow (enrollment, showing the key, three signatures); for
   each, "Scan the laptop's QR" in the app.
   `--allow-no-attestation` is what the first variable adds: there is no
   App Attest without an organisation (§3.5).

On a phone the key is a CryptoKit Secure Enclave key, usable only after
Face ID or Touch ID on every signature and invalidated by a change of the
enrolled biometrics; its handle (not the key) is kept in the app's files,
as the CLI's Mac backend does.

What the phone run showed, beyond the loop passing:

- **The first fetch fails while iOS asks for the local network.** The app
  logs "offline"; scanning the same QR again works, and the question comes
  once per install. A known rough edge, not yet smoothed.
- **A failed biometric check is a refusal.** When Face ID did not
  recognise the owner, nothing was signed and the laptop got "the phone
  refused: user", with the system's message.
- **A reinstall keeps the enrollments.** After installing a new build over
  the app, with the same team and bundle id, the stored records and key
  handles were still there. Signing with a key from before a reinstall
  was not exercised.

Still open on a phone: the 7-day expiry of a free account's profile and
what a rebuild after it keeps, a key after a change of the enrolled
biometrics, Touch ID, and everything about distribution.

## Fetching the request again (version 0.4.9)

A fetch of the request from the laptop that does not reach it (no
connection, a network still joining, the first use of the local network
held by its permission prompt) is tried again: each try may wait 5
seconds, with a pause of one second, for 30 seconds from the first; an
answer from the laptop, whatever it is, is final, and the laptop serves
the request to every fetch that carries the session's token. 0.4.8 made
one try of 10 seconds. On an iPhone the retry itself has not been made to
happen yet; the same change on Android was tested with the phone's Wi-Fi
switched off and back on (`mobile/android/README.md`).

[V] 0.4.9 with core 0.3.10 on an iPhone, 2026-11-29, installed in place
over 0.4.8 (`install-phone.sh`; the enrollments file is the one from
before), its first line "owner-core 0.3.10 loaded; key tier on this
device: secure-enclave". Before it, the simulator's whole loop
(`run-simulator.sh`) passed with the change: a signature, the laptop's
confirmation replaced on the way, and a failed session shown as one.

## The divided policy (version 0.4.8, core 0.3.10)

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

[V] 0.4.8 with core 0.3.10 on an iPhone, 2026-11-29, installed in place
over the earlier build (`install-phone.sh`): the enrollments file is the
one from before, and the app's first line read "owner-core 0.3.10 loaded;
key tier on this device: secure-enclave". It signed nothing on a test
network that day: its enrollments are for the local test chain.

## The policy of 2026-12-03 (version 0.4.10, core 0.3.11)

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

No run of this build is recorded here yet.

## Bids at Seaport (version 0.4.11, core 0.3.12)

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

No run of this build is recorded here yet.

## The policy of 2026-12-17 (version 0.4.12, core 0.3.13)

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

No run of this build is recorded here yet.

## The policy of 2026-12-18 (version 0.4.14, core 0.3.15)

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

## USYC's Teller on Arc testnet (version 0.4.15, core 0.3.16)

The build knows the decoder of rules for USYC's Teller on Arc testnet,
`0x98E846cf22F0Cbe3485C633e44f0A04d67CC1438`, deployed on 2026-12-19
([`docs/DEPLOYMENTS.md`](../../docs/DEPLOYMENTS.md)), with everything the
build before it knew. A mandate with calls at the Teller shows "Calls at:
USYC Teller", each function with the rule for each of its arguments, and
the owner's allowance of USDC to the Teller as "Allowance to the venue". An
earlier build refuses such a mandate: the decoder is not one it knows.

No run of this build is recorded here yet.

## Circle's Gateway on Base Sepolia and Arc testnet (version 0.4.16, core 0.3.18)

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

## A token paid to a list or to nobody (version 0.4.17, core 0.3.19)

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

## BNB Smart Chain testnet and Arbitrum Sepolia (version 0.4.18, core 0.3.20)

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

No run of this build is recorded here yet.

## WBNB and BUSD on BNB Smart Chain testnet (version 0.4.19, core 0.3.21)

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

## A token id paid to a list or to nobody (version 0.4.20, core 0.3.22)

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

## The policy's records part named (version 0.4.21, core 0.3.23)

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

## The policy of 2026-12-22 (version 0.4.22, core 0.3.24)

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

## A recovery key with a delay (version 0.4.23, core 0.3.25)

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

## A rotation against the mandate it replaces (version 0.4.24, core 0.4.0)

The mandates this phone signs are kept with their enrollment, and a
rotation is compared with the one it replaces, under "Against the mandate it
replaces" (#514, item 2;
[`MOBILE_OWNER_DESIGN.md`](../../docs/MOBILE_OWNER_DESIGN.md#63-decoding-the-calldata)):
each term that lets the agent do more is in bold and asks a second time, and
a rotation that loosens nothing is one tap. Deleting the enrollment deletes
them. After the update from an earlier version the app has none, so the
first rotation of a mandate reads "Not one this phone signed".

[V] In the iOS simulator (iPhone 17e, iOS 27.2), 2026-12-23,
`run-simulator.sh` with the `test-chains` core: the app signed a permission,
then a rotation of it to the same terms, which it compared with the record
it had kept of the first: "Nothing loosens", and Sign did not ask a second
time. The next signature, a change of the root key, did. The run on a phone
is not recorded here yet.

## A budget period of one second (version 0.4.26, core 0.4.2)

The review refuses the install of a mandate whose budget period is one
second ([#568](https://github.com/postcryptum-research/agent-keys/issues/568),
[#628](https://github.com/postcryptum-research/agent-keys/pull/628)). The
policy takes an operation only in a window of two seconds or more, so such
a mandate would install and nothing would ever validate under it: the
owner would have confirmed a mandate that can never be used. A mandate of
that period already on chain is still read, so that the review of its
removal can say what ends. The build knows the modules of the build before
it and nothing else changes.

No run of this build is recorded here yet.

## The modules of 2026-12-24 (version 0.4.25, core 0.4.1)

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

No run of this build is recorded here yet.

## The document behind a CoW Swap venue's appData (version 0.4.27, core 0.4.3)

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

## The modules of 2026-12-31 (version 0.4.28, core 0.4.4)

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

## A replaced decoder keeps its venue's name (version 0.4.29, core 0.4.5)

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

## The modules of 2027-01-01 (version 0.4.30, core 0.4.6)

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

## A chain whose gas token is not ether (version 0.4.7)

The core this app is built on knows Arc testnet (chain 5042002), where the
gas token is USDC: native amounts are named in the chain's token, a
mandate's review says that the gas token and the token spend one balance,
and the default gas cap is the chain's (3 USDC there). What changed is in
the Android page
([`../android/README.md`](../android/README.md#a-chain-whose-gas-token-is-not-ether-versions-045-to-047)).
[I] Not built and not run on an iPhone or in the simulator with this core:
the app's one changed line passes the chain to the core's default gas cap.

## A failure is shown at the top of the screen (version 0.4.4, issue #215)

A failure is shown at the top of the screen, under "That did not work",
until it is dismissed, and stays in the log as before: an error of a
session or of an action, a key the phone cannot show when the handover asks
for it, an enrollment that could not be deleted, and stored enrollments
that could not be read at start. What is accepted or refused does not
change. The simulator run
checks it: its robot hands the app a QR that is no session and looks for
the reason on the screen (`testAFailedSessionIsShown`).

## Deleting an enrollment (version 0.4.2, issue #40)

Each enrolled account has **Delete…**. The app asks twice in
`owner-core`'s words (the same as on Android, and the same for a key the
laptop never confirmed): which key and account, that the phone cannot see
whether the key is root, that deleting the root key takes the account
with it unless a recovery key is installed, and to look at `agent-signer
owner status` on the laptop first, which prints the root key's
fingerprint. Then Face ID or Touch ID. The key's handle lives in the
record, so one write removes both or neither. The simulator run ends with
this delete, and its robot checks the words, that one tap deletes
nothing, and that the enrollment is gone afterwards.

### Run record — deleting an enrollment on an iPhone (2026-11-13, app 0.4.2)

On the iPhone of the earlier runs, which held five enrollments left by
them, all confirmed. No laptop session is involved; the app was started
with its console captured, and its records were read off the phone before
and after. Two things were done by hand:

1. **Delete…** on an account, both questions answered, then Face ID
   **cancelled**;
2. **Delete…** on the first account, both questions answered, Face ID
   passed.

The app's log:

```
owner-core 0.3.1+test-chains loaded; key tier on this device: secure-enclave
not deleted: Authentication canceled.
deleted the key IKQLB-AR4JF-EW5CB-NUJD4 and its record (account 0x472934c09B6fCc9EEFff2cdD5C6976600d91Fbb1, chain 31337)
```

The records: five before, four after. The one deleted is gone, with the
handle of its Secure Enclave key; the other four are byte for byte what
they were, so the attempt that stopped at Face ID deleted nothing. The
biometric check stands between the second answer and the delete on the
device as well.

Not exercised: a failed write of the records, which restores the list
and says that nothing was deleted.

## A release build is refused

The Release configuration is the one that can be handed to someone, and
carries the bundle id `io.postcryptum.agentkeys.owner`. It fails while the
bundle id ends in `.spike` or the core was built with `test-chains`
(`project.yml`, issue #35), as on Android:

```
$ xcodebuild build -project OwnerApp.xcodeproj -scheme OwnerApp -configuration Release …
error: owner-core was built with test-chains: run ./build-core.sh without OWNER_CORE_FEATURES
** BUILD FAILED **
```

## Run record — the loop on an iPhone (2026-11-13, app 0.4.0)

A development build under a free personal team, the phone on the same
Wi-Fi as the laptop. Session addresses, tokens and paths are masked. The
transaction hashes were on the test's local chain, which was not kept,
and are left out. A first run stopped at the first signature, because
Face ID did not recognise the owner:

```
waiting up to 180s for the phone…
Error: key unavailable: phone "owner-phone": the phone refused: user (<the system's message for a cancelled check>)
```

The second run:

```
enrolled phone owner key "owner-phone" for account 0x2e13d3d04D09a38c6F3f7D735c6071F36a69B729 (chain 31337)
  public key     x = 0x1ae9a2ba487af015d3e9c1864cf310d79f2e9f6b8ca8057182aee15038977194
                 y = 0x57d32b8a40abc29a733e08adf57a0d2c78f3f0cd4d1188188f37e642108910a1
  fingerprint    6SQSW-VSOWR-SSGGR-EG3LE   ← not confirmed here (--phone-skip-fingerprint): the phone shows the same one
  security level secure-enclave (the phone's own word)
  attestation    none — the laptop cannot place this key in hardware
  app            ios 0.4.0 (core 0.2.0+test-chains)
…
root handed to the phone key 6SQSW-VSOWR-SSGGR-EG3LE.
…
tpmsign:1?u=http://192.168.x.x:61213/s/<token>&h=<commitment>&k=<in the QR only>
waiting up to 180s for the phone…
phone:          signed, signature verified against the owner key
path:           root (owner key)
gas paid by:    the account
userOpHash:     0x003f58dead0c9a1c09e3983f6f76f199458d173810f5a726f8b5e4cdec010729
added permission 0x74657332 (valid 0 … 1826095043): tx <not kept> (block 5, 399078 gas)
the permission the phone installed is on-chain; the agent runs under it:

Now the phone signs a change of the root key, to 36YE2-V45UT-KFLGX-7H5BF: scan the QR below. The review shows the new
key's fingerprint in bold, and Sign asks a second time.
…
phone:          signed, signature verified against the owner key
userOpHash:     0x523a482a732d34823afd0b5d3516a75e16091a68b39b262f1ec72045404d5edf
root handed to 0xdA4cd5c37a5B888826A7A9e09dF6A9033A1550c2: tx <not kept> (block 8, 171252 gas)
test phone_owner_real_device ... ok
```

The app's own log of that run, as the launching console kept it:

```
owner-core 0.2.0+test-chains loaded; key tier on this device: secure-enclave
new key: tier secure-enclave
  FINGERPRINT  6SQSW-VSOWR-SSGGR-EG3LE
enrollment confirmed by the laptop. Next there: owner set-root … --expect-fingerprint 6SQSW-VSOWR-SSGGR-EG3LE
signed 0x003f58dead0c9a1c09e3983f6f76f199458d173810f5a726f8b5e4cdec010729 and posted: confirmed by the laptop
signed 0x523a482a732d34823afd0b5d3516a75e16091a68b39b262f1ec72045404d5edf and posted: confirmed by the laptop
```

So the Secure Enclave signs the raw 32-byte `userOpHash` in the form
`P256Validator` accepts, twice through root operations on the chain; the
laptop's "what the phone will show" for both operations is the text the
core gave the phone. What the screen itself showed is checked in the
simulator, by the robot; nobody recorded the phone's screen.

## Run record — an iPhone, with the laptop's confirmation lost (2026-11-13, app 0.4.1, issue #38)

The same test with `TPMSIGN_PHONE_PATH_ATTACKER=1` and four QR codes: a
stand-in for a host on the network shows its own QR in place of the
laptop's, forwards the phone's requests untouched and replaces the
laptop's reply to the enrollment answer. Private values are masked. The
transaction hashes were on the test's local chain, which was not kept,
and are left out.

```
(this QR leads to a host on the path, not to the laptop; waiting for the phone…)
…
enrolled phone owner key "owner-phone" for account 0xa0EC41e400ae606C4068Dd56509a4a37E83Efb31 (chain 31337)
  fingerprint    P7ZGR-UAU3G-X6J5U-64J74   ← not confirmed here (--phone-skip-fingerprint): the phone shows the same one
  security level secure-enclave (the phone's own word)
  attestation    none — the laptop cannot place this key in hardware
  app            ios 0.4.1 (core 0.3.0+test-chains)

Nothing changed on-chain. Next, signed by the current owner key:
  agent-signer owner set-root --agent …/owner.json --validator <P256Validator> --public-key 0xde7c16ff3f1f6ab6d32b337a8594ed8fedbc803c091d8ac554ccf82a00e12853,0x0a9088f811c85e1848c0940bf5be0a4c3578d139e4a518b6dfcc8c965620b18d --expect-fingerprint P7ZGR-UAU3G-X6J5U-64J74 --to-phone owner-phone [--retire <validator>]
--to-phone makes the handover wait for the phone: one more QR, on which the phone shows that it holds this key.
Do not hand root to a phone key without it: if the phone did not keep the key, the account goes with it.
…
A host on the path replaced the laptop's reply: the laptop says "enrolled" above, the phone saw no confirmation
and says so. It must have kept the key all the same.

Before root goes to the phone's key, the phone shows that it holds it: scan the QR below and confirm on the phone.

new root key:   fingerprint P7ZGR-UAU3G-X6J5U-64J74
phone key "owner-phone" for account 0xa0EC41e400ae606C4068Dd56509a4a37E83Efb31 on chain 31337: scan this with the owner app and confirm there. The phone shows that it holds the key P7ZGR-UAU3G-X6J5U-64J74; nothing goes to the chain.
tpmsign:1?u=http://192.168.x.x:50288/s/<token>&h=<commitment>&k=<in the QR only>
waiting up to 180s for the phone…
phone:          holds the key P7ZGR-UAU3G-X6J5U-64J74 (signed a fresh digest)
nonce:          0x1
…
root handed to 0xdA4cd5c37a5B888826A7A9e09dF6A9033A1550c2: tx <not kept> (block 4, 171180 gas)

root handed to the phone key P7ZGR-UAU3G-X6J5U-64J74.
…
phone:          signed, signature verified against the owner key
added permission 0x74657332 (valid 0 … 1826113854): tx <not kept> (block 5, 399042 gas)
…
phone:          signed, signature verified against the owner key
root handed to 0xdA4cd5c37a5B888826A7A9e09dF6A9033A1550c2: tx <not kept> (block 8, 171192 gas)
test phone_owner_real_device ... ok
```

The app's own log of that run, as the launching console kept it:

```
owner-core 0.3.0+test-chains loaded; key tier on this device: secure-enclave
new key: tier secure-enclave
  FINGERPRINT  P7ZGR-UAU3G-X6J5U-64J74
enrollment NOT confirmed (HTTP 200 without the laptop's confirmation — not the laptop's answer). The key is kept, unconfirmed: …
PROOF asked: key P7ZGR-UAU3G-X6J5U-64J74, account 0xa0EC41e400ae606C4068Dd56509a4a37E83Efb31
showed the key P7ZGR-UAU3G-X6J5U-64J74 and posted: confirmed by the laptop
signed 0x9f61814b069f2319c066695bdfa9858560d67db5c5d941a36cb6e78015db8f27 and posted: confirmed by the laptop
signed 0x29f2cdd2cdf37ebcd60482d4097072f198186d6a8a755040c67ed7ed4a388947 and posted: confirmed by the laptop
```

So the Secure Enclave key that the app kept without the laptop's
confirmation was shown to the laptop, became root, and signed twice. Face
ID was asked three times, once for each use of the key: the proof and the
two signatures. Creating the key asks for none.

### The same on the iPhone with the confirmation arriving

The run without the host on the path, right after it (app 0.4.1): the
first QR is the laptop's own, the laptop's confirmation reaches the app,
and the handover still waits for the phone to show the key. Its
transaction hashes are left out for the same reason.

```
enrolled phone owner key "owner-phone" for account 0x202c2962d06Fd7c1B68c279eB42b584c1BF20C6D (chain 31337)
  fingerprint    VT4SN-YQ5KF-WARDA-IUKSP   ← not confirmed here (--phone-skip-fingerprint): the phone shows the same one
  security level secure-enclave (the phone's own word)
  attestation    none — the laptop cannot place this key in hardware
  app            ios 0.4.1 (core 0.3.0+test-chains)
…
Before root goes to the phone's key, the phone shows that it holds it: scan the QR below and confirm on the phone.

new root key:   fingerprint VT4SN-YQ5KF-WARDA-IUKSP
…
waiting up to 180s for the phone…
phone:          holds the key VT4SN-YQ5KF-WARDA-IUKSP (signed a fresh digest)
nonce:          0x1
…
root handed to 0xdA4cd5c37a5B888826A7A9e09dF6A9033A1550c2: tx <not kept> (block 4, 171252 gas)

root handed to the phone key VT4SN-YQ5KF-WARDA-IUKSP.
…
phone:          signed, signature verified against the owner key
added permission 0x74657332 (valid 0 … 1826114247): tx <not kept> (block 5, 399078 gas)
…
phone:          signed, signature verified against the owner key
root handed to 0xdA4cd5c37a5B888826A7A9e09dF6A9033A1550c2: tx <not kept> (block 8, 171240 gas)
test phone_owner_real_device ... ok
```

The app's log:

```
new key: tier secure-enclave
  FINGERPRINT  VT4SN-YQ5KF-WARDA-IUKSP
enrollment confirmed by the laptop. Next there: owner set-root … --expect-fingerprint VT4SN-YQ5KF-WARDA-IUKSP --to-phone owner-phone
PROOF asked: key VT4SN-YQ5KF-WARDA-IUKSP, account 0x202c2962d06Fd7c1B68c279eB42b584c1BF20C6D
showed the key VT4SN-YQ5KF-WARDA-IUKSP and posted: confirmed by the laptop
signed 0xef95eae466decb421490ddb4e1f7abd4a849f824c65375b2b3cf4b6074e15697 and posted: confirmed by the laptop
signed 0x5769afe1759e6756915ce1958c621d88b4511f590e44a38ed8949983d45d9b5e and posted: confirmed by the laptop
```

In both runs the handover back to the software key carried
`--not-a-phone`, and the one to the phone `--to-phone`.

## Run record — the loop in the simulator (2026-11-13, app 0.4.0)

`./run-simulator.sh` on an Apple-silicon Mac, Xcode 27.2, the iPhone 17e
simulator on iOS 27.2. Session addresses and tokens are masked. The
simulator's public key and the transaction hashes, on the test's local
chain, were not kept, and are left out.

```
enrolled phone owner key "owner-phone" for account 0xF62A4511Dc19C4CDBb7e8b1614D3e9A5B455d02E (chain 31337)
  public key     x = <not kept>
                 y = <not kept>
  fingerprint    KLZCW-O3BAT-P6PX5-CWWNK   ← not confirmed here (--phone-skip-fingerprint): the phone shows the same one
  security level simulator (the phone's own word)
  attestation    none — the laptop cannot place this key in hardware
  app            ios 0.4.0 (core 0.2.0+test-chains)
…
root handed to the phone key KLZCW-O3BAT-P6PX5-CWWNK.
…
tpmsign:1?u=http://192.168.x.x:57499/s/<token>&h=<commitment>&k=<in the QR only>
waiting up to 180s for the phone…
phone:          signed, signature verified against the owner key
path:           root (owner key)
added permission 0x74657332 (valid 0 … 1826083215): tx <not kept> (block 5, 399066 gas)
the permission the phone installed is on-chain; the agent runs under it:
…
Now the phone signs a change of the root key, to 36YE2-V45UT-KFLGX-7H5BF: scan the QR below. The review shows the new
key's fingerprint in bold, and Sign asks a second time.
…
phone:          signed, signature verified against the owner key
root handed to 0xdA4cd5c37a5B888826A7A9e09dF6A9033A1550c2: tx <not kept> (block 8, 171252 gas)
test phone_owner_real_device ... ok
the robot's checks passed; the screens it saw are in mobile/ios/build/robot-screens
```

The second review as the screen showed it, from the robot's log:

```
OPERATION
Account: 0xF62A4511Dc19C4CDBb7e8b1614D3e9A5B455d02E
Chain: 31337
The laptop says: "owner operation (root)" (from the laptop — unverified)
CALL 1 OF 4
⚠ Hand control of this account to validator: 0x63dd80Fc5E109A44fd179F85050487E02c5e6958 — P256RecoveryValidator (verified in this build)
Root validator: 0x63dd80Fc5E109A44fd179F85050487E02c5e6958 — P256RecoveryValidator (verified in this build)
CALL 2 OF 4
⚠ Remove validator: 0xdA4cd5c37a5B888826A7A9e09dF6A9033A1550c2 — P256Validator (verified in this build) — this may be the validator holding this phone's key
CALL 3 OF 4
⚠ Install a key on a validator: 36YE2-V45UT-KFLGX-7H5BF — it controls this account once it is root or is granted access
Validator: 0xdA4cd5c37a5B888826A7A9e09dF6A9033A1550c2 — P256Validator (verified in this build)
Validation nonce: 3
CALL 4 OF 4
⚠ Hand control of this account to key: 36YE2-V45UT-KFLGX-7H5BF
Root validator: 0xdA4cd5c37a5B888826A7A9e09dF6A9033A1550c2 — P256Validator (verified in this build)
COST
Maximum gas cost: 0.00050181092445 ETH
DETAILS
nonce: key 0 (root), sequence 3
…
userOpHash: 0x039badbc645686d6be3bf2023a1928f19ced79b57304d3d32274c343913eb381
```

Two defects of the first version of the review screen were found by this
run and are what the robot's checks are for. Rows whose list id repeated
one from an earlier section were not drawn at all, the bold ones among
them; and Sign was enabled as the review opened. The screen now numbers
its rows across the whole review and measures where its end is. A third
was cosmetic but matters on this screen: iOS hyphenated the addresses it
wrapped, which put a character on screen that is in no address.
