# Changelog

What changed for a user of agent-keys, a release a section, the newest
first. The rule it is kept by is in
[`docs/RELEASES.md`](docs/RELEASES.md#the-changelog); each release's tagged
commit, the numbers of its parts, the deployments it works against and its
audit are in its notes under [`docs/releases/`](docs/releases/).

An entry names its part in front where it has one (`agent-signer:`,
`contracts:`, `owner app:`). The post-quantum experiment
(`experimental/hybrid/`) has no entries here: a regular build does not
reach it and a release claims nothing about it. Its dated list is in
[`docs/POST_QUANTUM.md`](docs/POST_QUANTUM.md#revisions).

## Unreleased

Since `v0.1.0-pre.3`. This section holds the fixes of findings and what
changes the behaviour of the tagged release; the rest is gathered when the
next release is prepared, from
`git log --merges --first-parent v0.1.0-pre.3..master`.

### Security

Fixes of the findings of the internal audit that follows `v0.1.0-pre.3`;
its record is added under `audits/` when all are closed.

- `contracts`, `agent-signer`, `owner app`: a mandate may not name as a
  target a validator the account has installed, under any function, nor a
  module's `onInstall` or `onUninstall` on any target; nor may a venue's
  decoder open either, so a venue whose place or spender is one of the
  account's validators is refused at install, and a judged call of a hook
  in validation. `AgentPolicy` refuses both at install, reading the
  account's validators from it (an account that does not answer the read
  reverts the install, `UnreadValidators`), and the hooks again in
  validation; the CLI refuses the hooks before anything is signed, as it
  refused the project's modules already; the owner app (core 0.3.14, apps
  0.4.13) refuses both and signs no such install. Before, only the CLI
  held the rule for the modules, and the hooks were held by nothing: a
  mandate prepared elsewhere could name them, and the phone showed its
  rows as ordinary allow-list entries.
- `agent-signer`: `permission spent` and `permission review` read an
  operation from its transaction's call of the EntryPoint in either form,
  `handleOps` or `handleAggregatedOps`, and only where it hashes to the hash
  in the EntryPoint's event; `permission show --installed` reads an install
  from either form too. They read `handleOps` alone before, so an operation a
  bundler delivered through `handleAggregatedOps`, or through another
  contract, was not read, and `permission spent` took it for no charge:
  under a budget per period, a token that only such operations charged in
  the current window showed as `spent 0`, and `--alert-at` did not alert.
  The policy's counts on chain were right; the report was not. Now a token
  that no read operation charged, in a window with an operation the command
  could not read, is written `spent up to` with the policy's own count,
  which is never less than what the window spent, `--alert-at` goes by it,
  and a `not read:` line names the operations by their transactions; the
  review names them the same way and still writes no proposal from them
  (#492, Medium; fixed in #496).
- `agent-signer`: `permission spent` shows a count a permission started
  from in the window that count is of. A rotation starts the new permission
  from what the old one spent (#287), and the command took a token's count
  for the current window's only when an operation of this permission, in
  this window, had charged the token. So right after `permission rotate` to
  a new id, a count carried inside its window showed as `spent 0`, and
  `--alert-at` did not alert; after a rotation that changes the native
  token's face it was so for every token. The policy's counts on chain were
  right; the report was not. Now the command asks whether the permission's
  installation began in the current window (the policy's state in the block
  before the window, then the install in the policy's logs of the window's
  blocks) and asks the installation it continues which window each count is
  of: a count carried inside its window is shown and `--alert-at` goes by
  it, and one carried from an earlier window is nothing spent in this one.
  Where the install cannot be read, the count is written `spent up to` and
  a `carried:` line says why; a log read that fails is an error
  (#497, Medium; fixed in #498).
- `contracts`, the proofs: the list of rules broken one at a time, each to
  see its proof fail, gains the booking of the native total over a
  mandate's life (`native-total-booked-short`). The token total had this
  break and the native one did not, so nothing showed that
  `check_total_native_twoPeriods` fails when the native total is booked
  short (#493, Low; fixed in #494). No contract changes.

### Changed

- `agent-signer`: `permission rotate` refuses an `--old-id` that is not
  installed (revoked, or never added) before the owner signs, and names
  `permission add`; it failed before at the estimate, with the account's
  bare error.
- `agent-signer`: `account status` (and the MCP tool `account_status`)
  names the chain as well as its id, and the kind of each key in the config
  (`agent key:`, `owner key:`, `recovery key:`), so that a test key or an
  owner key on the agent's machine shows without opening the config;
  `owner status` writes the root validator checksummed, as the deployments
  file does.
- `agent-signer`: an account that holds nothing to pay for its creation is
  told to receive some from any wallet, with `account fund` named as the gas
  wallet's way; the message sent a setup with a bundler and no gas wallet to
  a command it cannot run.
- `agent-signer`: `permission show` (and the MCP tool `mandate_show`, which
  returns its text) says for each token whether x402 is on, on chain and in
  the config, and a token whose x402 setting differs is a `DIFF`. Its lines
  name the amounts (`per operation`, `budget`) and their units (`wei` for
  native amounts; a token's smallest units). `permission show --check`
  exits with 2 when the chain and the config differ. `owner status`
  explains `installed`, `may take root` and `is root now` (#405).
- `agent-signer`: `permission show --installed` lists the entries the
  permission was installed with, read from the transaction that installed
  it and each read back from the chain: an entry the chain allows and the
  config does not name is a `DIFF`. The closing line of `permission show`
  (and of `mandate_show`) names the flag (#405).
- `agent-signer --version` prints the commit the binary was built from after
  the number: `agent-signer 0.1.0 (commit <40 characters>)`. A published
  crate takes it from its manifest, a checkout from git (with
  `, with uncommitted changes` when the sources differ from the commit), an
  archive from `AGENT_SIGNER_COMMIT` at build time; without any it says
  `commit not recorded` (#405).
- `agent-signer`: `account status` (and the MCP tool `account_status`,
  which returns its text) has a `node:` line with the client the RPC names,
  and says when the RPC is on this machine, where the chain may be a fork
  with the public network's id. Under `ep deposit` it says that an
  operation's gas comes from the deposit and not from the balance (#405).
- `agent-signer`: when a server refuses an x402 payment as an invalid
  signature, `x402 fetch` adds a `note:` (and `pay_x402` a `note`) that
  the account itself accepted that signature before it was sent, so the
  fault is likely in the settlement: a facilitator that settles with too
  little gas for a smart account's check, or on a node behind the
  registration, reports it so (#435). When the facilitator reports its own
  wallet short of gas (x402's `invalid_exact_evm_facilitator_insufficient_balance`,
  x402-foundation/x402#4708), the note says that instead; the payer's
  `invalid_exact_evm_insufficient_balance` gets no note.
- `agent-signer`: `x402 fetch` and the MCP tool `pay_x402` ask the token
  whether the authorization was used, right after the server's answer, and
  say `booked` by that: a server that reports a successful settlement and
  did not settle no longer silences the line (the token is asked again for
  a few seconds first, and the line says not to pay a second time). Before, the server's
  `success: true` was believed until the authorization expired (the limit
  noted with #417). A payment the token shows as used while the server
  reported none is said as `settled`. `pay_x402` returns the token's
  answer as `usedAtToken` (#405).

## 0.1.0-pre.3, 2026-12-11

Tag `v0.1.0-pre.3`. Notes: [`docs/releases/v0.1.0-pre.3.md`](docs/releases/v0.1.0-pre.3.md).
Audit: [`audits/audit6`](audits/audit6/README.md).

### For a user, in short

- **The two findings known after `0.1.0-pre.2` are fixed in a release:**
  the Secure Enclave key file's public key (#389) and the lock files'
  `serde_json` (#402).
- **An x402 payment that stays booked is said,** by `x402 fetch` and by
  the MCP tool, whenever the server does not report a successful
  settlement; `x402 reclaim` says why it left a registration.
- **`permission revoke --dry-run`** prints the call and sends nothing.
- **The MCP server can be listed in the MCP Registry** once this version's
  crates are published: the crate's README carries the registry's name.
- **One operation from the chip to the chain,** step by step with a worked
  example: [`docs/WALKTHROUGH.md`](docs/WALKTHROUGH.md).

### Security

Fixes of findings, all in the tagged commit: the two known after
`0.1.0-pre.2`, and the one of [`audits/audit6`](audits/audit6/README.md).

- `agent-signer`, `hw-signer`: a Secure Enclave key signs a probe when its
  file is opened, and a file the enclave will not sign with, or whose
  signature does not verify under the public key the file holds, is
  refused. Before, a key file whose public key had been exchanged was
  opened and reported that key, so a command that only read the public key
  could install a key that cannot sign (#389, Low; fixed in #397). Every
  command that opens an enclave key now needs the enclave able to sign.
- `agent-signer`, `owner-core`: the lock files move `serde_json` from
  1.0.154 to 1.0.157. With 1.0.154, a JSON text built for it overflowed the
  parser's stack and ended the process: one line of input ended the MCP
  server (RUSTSEC-2026-0650; with it RUSTSEC-2026-0649 and -0659). It is a
  crash, not a way to move funds. They also move `ecdsa` to 0.17.1, `serde`
  to 1.0.230 and `pin-project-lite` to 0.2.19, all three yanked from
  crates.io since, and `curve25519-dalek` 5.0.0 to 5.1.0
  (RUSTSEC-2026-0620, which a regular build does not compile). CI now
  checks the lock files against the advisory database on every pull
  request and every week (#402, Low).
- `agent-signer`: `x402 fetch` and the MCP tool `pay_x402` say that a
  registered payment stays booked whenever the server does not report a
  successful settlement. They said it only when the server sent no
  settlement at all, so a server that reported a failed one, as an honest
  server does, left the amount booked with no word about it. A settlement
  header that does not decode now ends with an error that names the
  registration and what returns it. No funds were at risk: `x402 reclaim`
  goes by the token and the chain's time. `x402 reclaim` and `x402_reclaim`
  describe `settled` as used or cancelled at the token, which is what the
  token reports (#417, Low).

### Changed

- `agent-signer`: `permission revoke` takes `--dry-run`, as `permission add`
  and `permission rotate` do: it prints the account and the calldata, and
  sends nothing. The permission commands' `--sponsored` is described in
  `--help` (#405).
- `agent-signer`: `key evict --enclave` works on the key file and opens no
  key, so a file that no longer opens can be removed. It shows the file's
  path and the public key the file holds, marked as not verified, and
  removes nothing without `--yes` (#397).
- `agent-signer`: `x402 fetch` ends with a `booked:` line when a payment
  was registered and the server reported no settlement: the amount stays
  booked against the mandate, and `x402 reclaim` returns it once the
  authorization expires. `x402 reclaim` names each registration it found
  and left, with the reason: `settled`, or `not expired` with the chain's
  time. Its `settled:` line is on standard output now and names the
  payment, where it was on standard error and gave a digest. The MCP tools
  carry the same: `booked` in `pay_x402`'s result, `left` and `chainTime`
  in `x402_reclaim`'s (#405).

### By pull request

**The command line.** A Secure Enclave key signs a probe when its file is
opened, and `key evict --enclave` works on the file (#397). The lock files
moved off the versions with advisories (#403). `x402 fetch` and
`x402 reclaim` say what is booked and why a registration was left (#410),
unless the server reports a successful settlement (#418).
`permission revoke --dry-run` (#411).

**Packaging and CI.** The MCP Registry's entry, its check and its
publishing workflow, with the registry's name in the crate's README (#404);
the environment's two rules (#406). The lock files checked against the
advisory database on every pull request and every week (#403).

**Rules and pages.** One operation from the chip to the chain
(`docs/WALKTHROUGH.md`, #401). Four pages brought in step with the code
(#407). The README and the status page name the release and the MCP server
(#409, #412). The changelog's rule (#400). The record of `audit5` (#394)
with its two dated notes (#398, #408), and the notes of `v0.1.0-pre.2`
(#395).

**The post-quantum experiment** (`experimental/hybrid/`). In the tree and
**outside what this release claims**: no regular build compiles it. A
wording pass over its pages (#396), and a dated revision of the page on
what the project wants (#414).

## 0.1.0-pre.2, 2026-12-08

Tag `v0.1.0-pre.2`. Notes: [`docs/releases/v0.1.0-pre.2.md`](docs/releases/v0.1.0-pre.2.md).
Audit: [`audits/audit5`](audits/audit5/README.md).

### Known after the release

Both are fixed in `0.1.0-pre.3`.

- **2026-12-10: the tag's lock files pin `serde_json` 1.0.154, for which
  advisories were published on 2026-12-06 (#402).** A JSON text built for
  it overflows the parser's stack and ends the process: one line of input
  ends the MCP server of a build from this tag with its lock file
  (RUSTSEC-2026-0650). No funds can be moved by it. `cargo install` without
  `--locked` resolves a fixed version; a build from the tag's own lock file
  does not. The lock files of `master` hold 1.0.157.
- **2026-12-09: a Low in the Secure Enclave backend, not fixed in this tag
  (#389, fixed in #397).** A key file whose public key was exchanged is
  restored and reports that public key, though the enclave will not sign
  with it. A command that only reads the public key (`owner add-recovery`,
  or an agent's permission when the config has no `agentPublicKey`) could
  then install a key that cannot sign. It needs write access to the user's
  own key file, and no funds can be moved by it. The fix is in `master` from
  `c343a74f528b1661ebb6801ef4b7988fb680cbe8`; the record is in
  [`audits/audit5`](audits/audit5/README.md#correction-2026-12-09-a-low-found-after-the-report-and-fixed-in-397).
  On this tag, `key check` shows such a file: it signs with the key and
  fails.

### For a user, in short

- **An agent can be given its tools over MCP.** `agent-signer mcp` serves
  five tools over stdio (the account's state, the mandate, a call, an x402
  payment, a reclaim) and none of the owner's. Its fetch reaches public
  addresses only.
- **A rotation keeps what was spent.** A new permission carries the spent
  amounts of the one it replaces, so rotating a key does not refill the
  budget.
- **The policy on the test networks is the divided one,** with the guards
  the audits asked for, on three networks (Arc testnet is new).
- **Bids at Seaport** can be put under a mandate, shown and revoked (stage
  1; placing the bid from the CLI is not built).
- **Requests end.** RPC and bundler requests have a timeout.

### Security

Fixes of the findings of [`audits/audit5`](audits/audit5/README.md), all
in the tagged commit:

- `agent-signer`: RPC and bundler requests end after `RPC_TIMEOUT_SECS`;
  before, the MCP server could wait for good (#370, Medium, availability;
  fixed in #375).
- `agent-signer`: the MCP fetch admits globally routable unicast addresses
  only; before, its filter was a denylist with special-use holes (#372,
  Low; fixed in #376).
- `agent-signer`: tests hold the MCP fetch's refusal of a proxy and its pin
  to the checked addresses (#391, Low; fixed in #392 and #393).

### By pull request

**The policy and its proofs.** The judge asked with a gas bound and its
answer checked (#270). A decoder's call held to the allow-list's guards, a
delegated judge refused at install (#289), with tests for the judge's rules
(#294). Spent amounts carried over at install (#296), an unreachable
carried window refused (#307). Proofs: the venue-call proofs (#229), the
two-operation proofs (#277), the payee proof's witness (#288), the count of
proofs in CI and what they do not prove (#292, #295), the gas benchmark at
both precompile prices (#273). Comments that said more than the code in
three decoders (#343, #347).

**The command line.** Accounts created from the owner's key alone (#256).
A bundler's fee floor (#275, #290), bounded (#308). x402: offers the
account cannot pay passed over (#279), offer checks hardened (#308).
`permission rotate` carries the spent amounts (#297). The token-paymaster
path tested on a local chain (#298). The pairing listener never binds every
interface (#306, #309). Phone sessions: a reachability check, a code for
light terminals (#267, #268). `order call --allow` (#314). A withdrawn
module takes no new mandate (#317). Seaport, stage 1 (#341, #342). RPC and
bundler requests end after `RPC_TIMEOUT_SECS` (#375). `ruint` 1.21.1 in
place of the yanked 1.21.0 (#280). The features the published crates strip
are expected cfg values (#369).

**The MCP server.** Its design (#281), the server (#364), NAT64 and 6to4
judged as the IPv4 they carry (#367), globally routable unicast only
(#376), tests that hold the refusal of a proxy and the pin to the checked
addresses (#392, #393).

**The phone.** The apps try a request's fetch again (#271, app 0.4.9). The
review says what a payee list for the gas token does not hold (#299), warns
of a function that charges no token at a venue of rules (#310), reads the
carry-over form (#297) and checks the predecessor's code hash (#307).

**The test networks.** Arc testnet and Circle's products under a mandate
(#243). The redeploy of `AgentPolicy` recorded (#313), the owner's
migration to it and the runs on it (#329). The bridge mandate on Arc
testnet removed (#331).

**Recipes and examples.** What an agent can do at well-known protocols
(#221). A bridge recipe is for an account as it was created (#323). The
Jinn example: the boot check, the fixes of the audits, a Safe on Safe's own
code, the full loop on the deployed policy (#258, #260, #319, #320).

**Rules and pages.** House rule 9 in development (#254). The names on the
registries and the apps' licence (#278). Pages that said more than is held
(#293, #312, #361). From a finding to a fix on a mainnet (#315). The copies
of other repositories and their check (#334). Releases and full internal
audits (#348), a full audit covers the whole by reading what changed
(#387). The record of `audit4` (#388). The Russian agreed page (#355).

**The post-quantum experiment** (`experimental/hybrid/`, and the CLI's
`hybrid-experimental` feature). In the tree and **outside what this release
claims**: no regular build compiles it. The page on what the project wants
(#321, #328); the hybrid test and its schemes (#324, #326, #327, #330, #332,
#333, #335, #336, #337, #338, #339); in the CLI (#344, #345, #346, #349,
#350, #352, #354, #356, #360, #363); its deploys and live runs (#351, #353,
#358, #362); kept out of a regular build (#357, #365, #368); the migration
hardened after the audit's reading (#377, #380, #384, #386); its
third-party sources reviewed again (#379).

## 0.1.0-pre.1, 2026-11-30

Published to crates.io from `42bc6cf5e821a979295483bce1f721e106bc0f29`,
before releases had a rule, with no tag and no full audit. No list of
changes was kept for it.
