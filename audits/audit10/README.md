# Audit 10: the x402 payment channels and what else came after the ninth audit's range, from `725a3f8` to `0f903d8`, 2026-12-30

An internal audit, the tenth of its kind, and the sixth *full* audit under
the rule in [`audits/README.md`](../README.md#full-internal-audits): it
covers the product code at one commit by reading everything that changed
since its base. It was asked for in
[#772](https://github.com/postcryptum-research/agent-keys/issues/772), the
second of two ranges before the release `v0.1.0-pre.6`
([`audit9`](../audit9/README.md) covered the first). It is not an external
audit.

- **Date:** 2026-12-30 (UTC); the request was opened at 02:53, the reading
  started at about 03:50 and its report came in at about 04:15. The
  reading itself had nothing to fix. On 2026-12-30 at about 21:35 the
  auditing side added a supplementary reading of the range, as under the
  ninth audit, which found one Medium in the CLI's accounting of a channel
  deposit, numbered `AK10-01`
  ([#798](https://github.com/postcryptum-research/agent-keys/issues/798));
  its fix, [#799](https://github.com/postcryptum-research/agent-keys/pull/799),
  was merged on 2026-12-31 at 06:02 as
  `4f608cd8eeb52f84671d4c1648e93f3a981e44a5` (below, "The supplementary
  reading"); the auditing side re-read the fix at that commit on
  2026-12-31 and found it sound. The fixes of issues opened the same day in
  the range's files, and their re-read, are below ("After the reading"). On
  2027-01-01 the auditing side re-read one more fix, merged before the tag
  after the records of the redeploy: #814 for #812, clear; a second
  reading of the tree on the project's side then found nine things in the
  same range, one of them in the code the re-read had passed, and the
  auditing side read their fixes on 2027-01-01 at
  `5745cb144af882da87805add6357615d0b909f8d`: each closes its finding,
  nothing new (below, "Before the tag").
- **One reading, in five parts.** The range was read by one auditing side
  as five readings of the surfaces that hold or move value in the range,
  each asked to exhibit an input that satisfies the policy and still pays,
  moves or releases value wrongly, and each verified against by a second
  pass; what remained was then read again by the auditing side itself at
  the audited commit, the invariant the vouchers rest on first. The report
  is the union: no finding. The supplementary reading that followed found
  one (`AK10-01`).
- **State of the project:** test networks only; no transaction was sent to a
  network by the audit.
- **The base:** `725a3f89bb377ca7fefb5a1ca3abe151b6ae1f55`, `master` after
  the ninth audit's fixes (#749), the commit that audit re-read to.
- **The audited commit:** `0f903d8ea74fc3cb6538b2e23c9575dfc35ce661`,
  `master` at the request, the merge of #771. No contract of it is on a
  network: the channels come with the next deployment, and the instances of
  record on the five test networks are of 2026-12-24 (below, "The
  deployment").

## Scope

| Part | Base | Audited head |
|---|---|---|
| The product code at `master`: everything that changed since the ninth audit's fixes | `725a3f89bb377ca7fefb5a1ca3abe151b6ae1f55` | `0f903d8ea74fc3cb6538b2e23c9575dfc35ce661` |

The owed set is the product code the rule names: `contracts/src`,
`contracts/foundry.toml`, `contracts/lib`, `signer/Cargo.toml`,
`signer/Cargo.lock`, `signer/crates/hw-signer`, `signer/crates/agent-signer`,
`mobile/owner-core`, `mobile/android`, `mobile/ios`. Between the two commits
that list is 20 files, 3500 lines added and 74 removed (what
`git diff --stat` prints for those paths) `[V]`; 891 of the added lines are
the CLI's local-chain test file (`tests/anvil_cli.rs`) and 279 the phone
core's new test file (`tests/channels.rs`). Four pull requests changed the
paths `[V]`; by file:

| File | Changed by |
|---|---|
| `contracts/src/VoucherValidator.sol` (new, 255 lines), `venues/X402ChannelDecoder.sol` (new, 393), `venues/IVenueChannel.sol` (new, 27) | #752: x402 payment channels under the mandate: the account pays a seller by vouchers out of an amount paid into the scheme's escrow, the deposit judged by the policy as a venue call and charged to the token's budget, the vouchers answered through the account's ERC-1271 path by a validator module that passes no operation |
| `signer/crates/agent-signer/src/channel.rs` (new, 1172 lines), `main.rs`, `agent.rs`, `chain.rs`, `abi.rs`, `x402.rs`, `job.rs`, `order.rs` | #752: `channel pay`, `channel show`, `channel withdraw`, `owner add-vouchers` and `owner remove-vouchers`, the venue kind `channels`; #771: the tests of the six starter mandates in `agent.rs` (no product code) |
| `signer/crates/agent-signer/src/phone.rs`, `Cargo.toml`, `signer/Cargo.lock` | #757: `tiny_http` 0.12.0 to 0.12.2 (RUSTSEC-2026-0729) and the session's answers to anything but the phone's answer on a thread of their own; #769: `curve25519-dalek` 4.1.3 to 4.1.4 (RUSTSEC-2026-0620) |
| `signer/crates/agent-signer/tests/anvil_cli.rs`, `tests/fixtures/trading-code.json` | #752, #757, #771 |
| `mobile/owner-core/src/review.rs`, `facts.rs`, `kernel.rs`, `tests/channels.rs` (new) | #752: the review of a mandate for channels (the sellers, the longest life and the longest withdrawal delay the config allows, the token held to the mandate), the validator's installation and removal under its name |

No pin under `contracts/lib` moved, nothing in `signer/crates/hw-signer`,
`mobile/android` or `mobile/ios` changed, and no contract of the range
before this one was edited: the three contracts are new files `[V]`. Outside
the owed set by the rule: `experimental/`, the tests and proofs
(`contracts/test`, which the range grew by `X402Channel.t.sol` and the
proofs of #760, #761 and #763: `P256ValidatorProof`, `P256SignerProof` and
`TimelockProof` with their samples, the shared `P256ProofBase.sol`, the
mocked precompile and `P256Lemmas.k`), the scripts and the docs.

## Method

The reading took the five surfaces of the range that hold or move value and
asked each of five readers to exhibit a break: what makes a voucher good
(`VoucherValidator.isValidSignatureWithSender`, the ERC-1271 path, which the
policy's validation never sees); the bound of the vouchers across a rotation,
a revoke, a pause and the end of a period; the module's installation and
removal, and what an operation can do through it; the value a withdrawal
returns and the seller's count in `channel.rs`; and what the owner is shown
of a channels mandate against what the decoder enforces. Each break raised
was read against by a second pass before it was kept, and the invariant the
vouchers rest on was then read again by the auditing side itself at
`0f903d8e`. The readings used the repository's own tests and checks as
written; the audit ran no transaction on a network. A reading of the
signer's lock file against the advisory database closed it, as under the
ninth audit.

## Verdict

**The reading: no Critical, no High, no Medium, no Low and no nit, nothing
to fix. The supplementary reading: one Medium, `AK10-01`, in the CLI's
accounting of a channel deposit, fixed by #799 and no finding in the
contracts.** The headline concern of the request, a voucher answered
outside an operation that releases value the per-operation policy never
gated, is closed by the
contract's own accounting: every unit a voucher may release is tied to a
deposit the policy judged and charged to the token's budget when it was
registered, in ascending order with no repeat, in the channel's token, the
sum as the bound and no voucher without a deposit. The paths the request
asked to be read hardest held, each tried for a break:

- **The module passes no operation.** `validateUserOp` answers failure
  unconditionally, for every selector, so an installation cannot open a
  path and a removal only tightens; the module keeps no storage of its own,
  and once removed, Kernel refuses the ERC-1271 path with
  `InvalidValidator`.
- **The bound outlives nothing it should not.** The mandate's window, the
  decoder's code pinned by the owner, the pause flag and the nonce floor
  (`validNonceFrom`, which a revoke and a rotation raise) are read on the
  voucher path, and the pending deposits are keyed by the epoch, which an
  uninstall advances: a deposit of a rotated, revoked, paused or ended
  mandate backs no voucher.
- **A withdrawal restores no budget and is restored once.** It is judged as
  a call, not an order, so it charges nothing and has nothing to give back;
  there is no reclaim path for a channel deposit, since the policy's reclaim
  rebuilds the digest of a `TransferWithAuthorization` and a channel deposit
  is a `ReceiveWithAuthorization` to the collector, and the two digests never
  collide. The seller's
  count and the withdrawal are bounded by what was charged and by the
  escrow's balance.
- **The phone shows what the chain binds.** Every field of the review is
  bound to the signed mandate, to the pinned config hash (the config is
  refused unless its hash is the mandate's) or to the build's facts; the
  sellers, the longest life and the longest withdrawal delay shown are the
  ones the decoder enforces, and the token is pinned by its code hash. A
  seeded comparison of the phone's reader with the decoder on a local chain
  (`the_phone_reads_a_channels_config_as_the_decoder_does`: 1500 configs on
  both sides of each rule of the decoder's `checkConfig`, a third of them
  with a byte changed) holds the two together, and the auditing side read
  it as such.

This is a statement about the source at `0f903d8e`. The one finding of the
supplementary reading was tracked as #798 and is below.

## The lock file against the advisory database

The signer's lock file at the audited commit, read against the advisory
database on 2026-12-30: the two pins the ninth audit's supplementary reading
named as moving have moved in this range (`tiny_http` 0.12.2 by #757,
`curve25519-dalek` 4.1.4 by #769), and the two it named as accepted stay
accepted with their reasons, each Low and neither on a path the product
exercises:

| Package | Advisory | Where it stands |
|---|---|---|
| `crypto-bigint` 0.5.5 | RUSTSEC-2026-0387 | the ECDSA path through `elliptic-curve`; accepted since 2026-11-19 (#16) with the reason in `signer/.cargo/audit.toml`: the only key a host process holds is a hot key for gas alone; the fix is a major move of the RustCrypto stack, which the weekly step of `advisories.yml` (#769) watches for |
| `rsa` 0.10.0-rc.19 | RUSTSEC-2023-0071 | pulled by `yubikey` alone; the hardware backends sign with elliptic-curve keys and no RSA decryption runs; accepted since 2026-11-03 |

The report's one recommendation, a standing check of the lock files in CI,
is in place since #402 (`advisories.yml`, on every pull request and weekly)
and grew by the weekly step of #769 in this range.

## Two notes of scope, not findings

- **The escrow.** The channel's safety against a replayed or an over-claimed
  voucher rests on the scheme's escrow at
  `0x4020074e9dF2ce1deE5A9C1b5c3f541D02a10003` and its collector at
  `0x4020806089470a89826cB9fB1f4059150b550004` being correct custodians of
  a payment channel. The decoder checks them at construction (the channel
  id, the voucher digest and the collector's link to the escrow), their code
  hashes are pinned, and the contracts' tests run a second time on the code
  of both read from Base Sepolia; the escrow itself is outside this range,
  and the owner's choice when a mandate pins the venue
  ([`THIRD_PARTIES.md`](../../docs/THIRD_PARTIES.md)).
- **Not run on a network.** At the audited commit the two new contracts
  had no proof (both are proven since #801, merged on 2026-12-31 as
  `d996f411ab50499f5a934eea9b84606902e8426e`, in this record's base) and
  they have no instance on a network; the channel's tests ran on a local
  chain, against stand-ins and against the escrow's and the collector's code
  read from Base Sepolia. This is a verdict on a reading, not on a run.

## The supplementary reading: a deposit kept without its transaction

On 2026-12-30, at about 21:35 (UTC), the auditing side added a supplementary
reading of the range, as under the ninth audit, and its reading of this
range ended with it. It found one thing, numbered `AK10-01`, Medium, and
read everything else in the range as reconciling with the reading above.

- **The finding** (`signer/crates/agent-signer/src/channel.rs`;
  [#798](https://github.com/postcryptum-research/agent-keys/issues/798)).
  `register_deposit` keeps a deposit in the state file before it sends the
  registration, on purpose, and writes the transaction's hash only once the
  operation is included. A run cut short between the two leaves a live
  deposit without its transaction. `channel_seen` read such a deposit, when
  the node did not show it registered, as none at all: the catch-all arm
  dropped it, the caller recomputed what the channel needs, and a second
  deposit was registered and charged. So a run cut short at that point,
  then a node behind the registration's block, charged the period's budget
  and the token's lifetime total twice for one intended deposit. No token is
  lost: the first deposit stays registered and withdrawable. The sibling
  case, a deposit whose transaction is known and whose block the node
  lacks, already failed closed (#777, in the fixes above). Confirmed on
  both sides on a local chain against the code of `2ba18df0`, the fixes'
  end `[V]`: a deposit of 500 registered, its transaction removed from the
  file, a node one block behind, then `channel pay --deposit 500`: 1,000
  charged.
- **The fix** ([#799](https://github.com/postcryptum-research/agent-keys/pull/799),
  merged on 2026-12-31 as `4f608cd8eeb52f84671d4c1648e93f3a981e44a5`). The
  deposit keeps the EntryPoint nonce its registration is signed for, written
  in the first save, and the registration is sent pinned to it. A deposit
  without a transaction that the chain does not show at the block read is
  decided by the agent's next nonce at that block: above the kept one, or
  under another permission's key (a rotation between the two runs), the
  registration can never be included and the entry counts for nothing;
  equal, the registration is open, and the next one takes the same nonce,
  so that at most one of the two can ever be included, the second refused
  by the EntryPoint's own record of the nonce; below, or a file without a
  nonce from a version before this one, the read fails closed as the
  sibling does, and is retried. A first fix that refused alone was dropped
  in review: a registration the mandate refuses leaves the same entry, and
  that refusal held every payment to the seller for the deposit's life
  (`requests_paid_through_a_payment_channel` failed in CI at the first
  commit of the pull request). The auditing side re-read the fix as merged,
  at `4f608cd8`, on 2026-12-31: the arm that lacked its sibling's guard now
  carries the registration's nonce and resolves it at the block the channel
  is read at; a nonce consumed by an operation whose inner call reverted is
  skipped, since the arm fires only for a deposit the chain does not show
  registered; the entries pinned are bounded by the deposit's life and
  cleared once the nonce lands; and the deposit is never lost. Its verdict:
  the fix is sound, the finding closed in code, a Medium of the accounting
  reached by a run cut short and a node behind, not by an attacker; nothing
  else owed on this record.
- **Its tests**, broken once on purpose by each side: with the pin removed,
  `a_deposit_without_its_transaction_is_not_charged_again` fails at the
  refusal it expects, a second registration going through; against the code
  before the fix it fails at the double charge. The reviewing side broke
  the rules twice more on its branch: with no pin, the first test fails;
  with a used nonce still waited for, the second,
  `a_refused_registration_holds_no_payment_up`, which holds that a
  registration the mandate refused charges nothing and holds no payment
  up.
- **What moved after the fixes' end.** From `2ba18df0` to `4f608cd8` the
  product paths changed by `channel.rs` and the CLI's local-chain test file
  alone `[V]`. From `0f903d8e` to `4f608cd8`, by `git diff --name-only`,
  `contracts/src`, `contracts/lib`, `contracts/foundry.toml`,
  `signer/crates/hw-signer`, `signer/Cargo.toml`, both Cargo lock files,
  `mobile/android` and `mobile/ios` are the same `[V]`; `mobile/owner-core`
  moved by #775, #784 and #791 (the tables below), and `contracts/test`
  grew by proofs. The changelog's Unreleased section carries the entry
  under this audit's supplementary reading.

## After the reading: fixes in the range's files

On 2026-12-30, after the report, four issues opened the same day were fixed
in files of this range, and two more changes of the CLI's product code
followed them (#792, and #794 for a point the re-read of #792 raised). None touches `contracts/`, and none widens what an
agent may do: each adds a refusal or makes a read exact. The reading had
not raised them, and its verdict on the source at `0f903d8e` stands as
written; they are named here so that the record says what the range's
files held when the release was cut.

| Issue | Fix | Merge on `master` | In the range |
|---|---|---|---|
| #774 | #775 | `50030be34ee12032cb3df3c8bb55140aef2128ac` | the phone's review (`owner-core`: `review.rs`, `abi.rs`, `app_data.rs`): a handover of the root to a contract that checks no owner's key is refused, an x402 token whose signing domain is another known token's is refused, the sentence on a charge that is not given back says that a budget without a period and a total never renew, and a channel's withdrawal is shown as the owner's own |
| #776 | #778 | `f62ebfca23f2de40e3e1d83cacb2112fea19318e` | `owner remove-vouchers` takes off every instance of the voucher module, withdrawn and superseded ones included; `add-vouchers` and `channel pay` ask the module itself whether it is installed on the account; the signer compared is the one the installed permission names on chain |
| #777 | #782 | `60231195ecb473f528c0198baff1c979183a29c9` | `channel pay` charges one deposit a run, reads the channel's state at one block, refuses to go on where the node has not seen the registering transaction at that block, and reuses a deposit the seller did not take; `channel withdraw` holds the state lock; the state is written whole |
| #785, two of its parts | #790 | `20515ba21be84091c66cbd956740d3191c585c56` | the phone session's answers, put on threads of their own by #756, are counted and capped at 200 (the loop's part is older than the range); a channels mandate that could never pay is refused before the owner signs, and the channels' state file is written by the function the config is written with |
| the review of #792 | #792 | `4876a63fcb67246ca9c40451b2de6c16274eec93` | `permission spent` under a budget per period takes any JSON-RPC refusal of an old block by the node, and not error 4444 alone, as a block the node does not serve; a rate limit or a transport error still ends the search, and where the node does not reach back to the window the refusal carries the node's words (`first_block_at` in `review.rs`, a read the owner makes, no signing path) |
| #793 | #794 | `2ba18df09ceddbc8d4bbabffe64c48a323ae8f6c` | the same function: where the block right before the answer was refused, the command refuses in every case, without comparing the answer's time with the window's start, so that a refused block in the window's first second is never missed; a pruned node whose first served block is the window's first now refuses although nothing was missed |

Five more pull requests of that day changed product code in files the
scope's table lists, in lines older than the range: #784, #787, #788, #789
and #791. The rest of #785 lies in lines older than the range as well. The
tag carries them. They were read by the project's review of each at its
head, approved by the other side before the merge, and not by this audit's
re-read `[V]`:

| Issue | Fix | Merge on `master` | What |
|---|---|---|---|
| #779 | #784 | `17d43c93648c3df91b867ebf70c608b94288c5c3` | `permission read` shows the mandate in force, or says why it cannot (`chain.rs`, `abi.rs`, `identity.rs`, `read.rs`; `kernel.rs` of the phone's core: `decode_execute` answers nothing for a batch in the mode that goes on after a failed call) |
| #780 | #787 | `81a063abb5bfb8e90a4612feadac1abe3f7e8dc2` | a removal of a mandate counts no failed read as nothing, and no key in a URL stays readable (`chain.rs`) |
| #781 | #788 | `d5c1a318eee860f7507b00ed2dc39901fddb35d5` | x402 and its records: an odd answer stalls, misleads or charges for nothing no longer (`chain.rs`, `main.rs`, `mcp.rs`, `offer_receipt.rs`, `payments.rs`, `x402.rs`) |
| #783 | #789 | `6d831214c5577dd16a1d9a314475cd43e5e65c0a` | identity and job: a step that succeeded is said to have, and no file on record is written over (`agent.rs`, `chain.rs`, `identity.rs`, `job.rs`, `main.rs`, `order.rs`, `recovery.rs`) |
| #786 | #791 | `e40c7903c970024cb7e8b8f6421e4b1b9fc60ceb` | texts that say what the code does, and four calls before the budget that hid them (`gateway.rs`, `job.rs`, `main.rs`, `order.rs`; `review.rs` of the phone's core: one `pub`) |

The auditing side re-read the six at `e40c7903c970024cb7e8b8f6421e4b1b9fc60ceb`,
`4876a63fcb67246ca9c40451b2de6c16274eec93` and `2ba18df09ceddbc8d4bbabffe64c48a323ae8f6c`,
the end of the fixes' range before the supplementary reading, on 2026-12-30 (UTC), the merges alone and no
new reading of the range `[V]`: none widens what an agent may do or weakens a refusal of the audited
commit; each is a tightening, a correctness or a resilience fix. The one
loosening by form, that a mandate for jobs or channels passes the check of
the venue's terms at the install (`comes_with_none`), is a correction, since
those venues carry their terms with each operation and not up front, and it
comes with the refusal of a mandate that could never pay. `contracts/src`,
`contracts/lib`, `contracts/foundry.toml`, `signer/crates/hw-signer` and
the Cargo lock files are the same from `0f903d8e` to `2ba18df0` `[V]`
(`mobile/owner-core` is not: #775 in the table, and #784 and #791 below);
the invariant the vouchers rest on is untouched, and no fix reached the
chain's refusal. One pre-existing point the re-read of #792 noted, not a finding
of this audit and not worsened by it: at a node whose first served block is
the window's first block to the second, a refused block before it could
carry the same second, which the check `first > time` could not see; a
possible under-count of one block at that boundary, filed as #793 and
fixed by #794 the same day (the row above).

## Before the tag: what moved after the records

After the fixes' end at `4f608cd8eeb52f84671d4c1648e93f3a981e44a5` came the
redeploy of the five test networks and eight merges to
`31c5d92694fa1dfa14edab632baf39bd62731d29`: six of docs alone (this record,
#802; the manifesto, #803; a house rule, #808; the records of the test
accounts' moves, #809, #811, #813), the redeploy's record with the phone
core's table (#804, below), and one change of the CLI's product code:
[#814](https://github.com/postcryptum-research/agent-keys/pull/814), the
fix of [#812](https://github.com/postcryptum-research/agent-keys/issues/812)
(Medium, found by the project on a local fork after the redeploy), merged
on 2027-01-01 at 11:13 (UTC) as
`31c5d92694fa1dfa14edab632baf39bd62731d29`. The issue: the CLI looked for an
account's recovery key on the current recovery validators only, so an
account whose key stayed on an earlier instance, kept in the deployments
file under its versioned name, got "no recovery key" from `owner recover`
and a hint to `owner add-recovery`, a command the lost owner key signs; on
the chain the key was whole and the account recoverable. The fix, in
`signer/crates/agent-signer` (`recovery.rs`, `agent.rs`, `chain.rs`,
`main.rs`): `owner recover` uses the validator `--validator` names where
the deployments file names it and it holds a key of the account, else a
current one, else an earlier one, the newest first; where two or more
earlier ones hold a key it lists them, each with its key's fingerprint and
its delay, and asks for `--validator`, guessing none; where none holds one
the message names `health` and advises no command that needs the owner
key; `health` and `owner status` name an earlier validator that holds a
key. Its tests: the order of the versioned names, and two local-chain runs
with stand-ins for redeployed instances; its docs: `AGENT_CONFIG.md`,
`RECOVERY_DRILL.md`, `REDEPLOY.md`, `RESILIENCE.md` and its Russian
original, the changelog. `contracts/src`, `contracts/lib`,
`contracts/foundry.toml` and `signer/crates/hw-signer` are the same from
`4f608cd8` to `31c5d926` `[V]`. `mobile/owner-core` is not: the redeploy's
record, [#804](https://github.com/postcryptum-research/agent-keys/pull/804)
(merged 2026-12-31 as
`4032b6c8880f641c756e99b05bca82b784cc1f1d`), carried the phone core's
table of the instances it knows (`facts.rs`: the new policy, key modules
and decoders of the five networks with their code hashes, the replaced
ones as predecessors), lines in the test modules of `enroll.rs`,
`review.rs` and `ffi.rs`, the core's version `0.4.3` to `0.4.4`, its
tests, and the addresses in the tests of the CLI's `read.rs`; the lock
files carry that version alone. In those three files, as in `read.rs`,
every changed line is inside `mod tests`: outside the test modules,
`mobile/owner-core/src` changed in `facts.rs` alone, and that table is the
whole of the product code that moved in the range beside #814 `[V]`.
Outside `docs/`, `audits/` and the Markdown pages the range changes 40
files. Twenty are the ones above: the CLI's five source files and its
local-chain tests, the phone core's four source files, its six test files,
its manifest and the three lock files. The other twenty, none of them
product code under house rule 10, are: the six deployments files, six
agent configs under `signer/`, the phone apps' version `0.4.27` to
`0.4.28` (`build.gradle.kts` with `versionCode` 37 to 38, `APP_VERSION` in
`MainActivity.kt`, `project.yml`), five expected names in
`contracts/test/DeployScript.t.sol`, the CLI's test fixtures
(`chain-code.json`, `policy-announcing-in-execution.json`) and one line of
`tests/mcp_ceilings.rs`, and one address in `examples/olas` `[V]`. The
phone core's change was read by
the project's review at its head, which read the code at every instance
the table names on its chain and matched all 29 venue entries, `SafeShapes`
and the policy's code hash on the five networks `[V]`. The auditing side
read `facts.rs` itself on 2027-01-01 (UTC), before the tag, as the table
the phone's trust rests on: no logic changed in it, the constant tables,
their comments and the test module alone; the decoders it names run on the
chain and the phone checks their code hash; the lists of policies are each
a contiguous newest tail ending in the current one, as the carry test
walks them; the 19 lines of `review.rs` are fixture addresses in its
tests. No finding; the match against the chain is the check a table of
addresses takes, and it is the project's `[V]`. The tag carries it.

The auditing side re-read the change on 2027-01-01 (UTC) at `31c5d926`,
the four files of the CLI and the absence of a contract change, and found
no new finding `[V]`: among two or more earlier validators holding a key
nothing is chosen silently; the `--validator` path enforces both of its
conditions, named in the file and holding a key of the account, each with
its own refusal, and the recovery stays gated by that key; the alarm of
`health` for a key on an earlier validator masks no alarm for a current
one that still holds a key, both fire when both hold; the versioned names
order newest first, and a versioned name that is no address stops the
file's read. The local-chain tests were not run by the auditing side: they
rest on CI and on the project's review of the pull request (clippy in the
four feature sets, 137 unit tests, 14 local-chain tests of recovery).
That re-read stands qualified by what followed: a second reading of the
tree on the project's side, the same day, found in the same code what the
re-read had not (RA-01, #816, High: the recovery validator was chosen
three times, for the call, for the nonce key and for the key's check, and
Kernel does not compare the validator that signs with the one the call
names; the three choices are older than #814, which widened what they
choose among). It is fixed and re-read, below.

### The second reading of the tree, its fixes, and the auditing side's pass

On 2027-01-01 the project ran one more review of the tree at `31c5d926`
before the tag: the whole change from `4f608cd8` and all of
`contracts/src` again. Its page is
[`audits/reading-2027-01-01/README.md`](../reading-2027-01-01/README.md):
nine findings, 1 High, 1 Medium, 6 Low and 1 Info, each filed as an issue
(#816 to #824) with what it takes and how it was shown, and two notes that
are no findings (#828). Their fixes, each with its test broken once on
purpose:

| Fix | Merged as | What it closes |
|---|---|---|
| [#825](https://github.com/postcryptum-research/agent-keys/pull/825) | `c4e64b90dabae4d0dd97edd1a1a50f6795df7ace` | RA-09 (#824): the ERC-7562 check's lock file |
| [#826](https://github.com/postcryptum-research/agent-keys/pull/826) | `30f4c8bb4345325fcb82e65ae0ef92b039896ca1` | the CLI's part of RA-01 (#816), RA-03 (#818), RA-06 (#821): a recovery names and signs through one validator, chosen once; one that can sign nothing is not chosen; `health` says a started recovery on an earlier validator |
| [#827](https://github.com/postcryptum-research/agent-keys/pull/827) | `2b263446f362c6a02166fbf2ff2febd81d9498ce` | RA-07 (#822), RA-08 (#823): the phone core's venue names and its development fixture |
| [#829](https://github.com/postcryptum-research/agent-keys/pull/829) | `5745cb144af882da87805add6357615d0b909f8d` | the contracts' part of RA-01 (#816), RA-02 (#817), RA-04 (#819), RA-05 (#820): `P256RecoveryValidator` accepts, while it is not the root, the takeover to itself alone; the policy judges the venue and the spender by what it kept at install, behind the decoder's pin; a judge named twice is refused at install, and a mandate's storage is keyed by its epoch; a zero token address is refused by `VenuePairs`, the CoW decoder and the Gateway route |

The auditing side read the fixes of #826 and #829 on 2027-01-01 at
`5745cb144af882da87805add6357615d0b909f8d` (#825 and #827 as context),
one pass asked to see each fix close its finding and nothing new opened
`[V]`: the recovery validator's `validateUserOp` accepts, while not root,
only a call whose whole `callData` hashes to `changeRootValidator(id,
address(1), "", "")`, every field pinned, and the signature binds the
operation's hash, so the broad signing comes only after the handover (the
Halmos and Kontrol proofs of #829 were read beside it); the policy binds
the venue call's target to the `VenueAt` kept at install and rejects the
account, the policy, Permit2 and a metered target, the decoder being
called live at install alone and pinned by its code hash on register and
reclaim; `PolicyInstall` refuses a repeat judge before it asks the
judge's `shapes()` a second time, one judge per selector, the `(id,
epoch)` key is injective and an uninstall bumps the epoch; `VenuePairs`,
the CoW decoder and the Gateway route refuse or skip a zero address, and
the digest binds the judged tokens; in the CLI the three reads are one
value carried through, and a validator that cannot sign is filtered out.
No High or Critical, nothing new introduced: the fixes close their
findings. Two notes, neither a finding and neither a gate on this record:
the docstring of `PolicyInstall.pause` says it reads the judge's
`shapes()` where the body reads the selectors recorded at install, the
path that makes the fix of #819 hold against a judge that changes its
answer later
([#831](https://github.com/postcryptum-research/agent-keys/issues/831));
and `health` enumerates the recovery validators it looks at from the
deployments file, so one installed on the account and absent from the file
is not seen, a gap of detection and not of authorization, since installing
a validator takes the root key
([#832](https://github.com/postcryptum-research/agent-keys/issues/832)).

The four contract fixes change the bytecode of nine contracts, and
`VoucherValidator` names the policy in its code, so the five test networks
carry them only since a redeploy: made on 2027-01-01 in blocks of 16:45 to
17:01 UTC from `3b9ce1a843149b4bc276110018a649c45d702728`, the head of
#829, whose tree the merge commit has; the policy with its install and
records parts, `P256RecoveryValidator`, the five trading decoders and
`VoucherValidator`, 40 transactions, each new instance's code read back as
the build's; recorded by
[#830](https://github.com/postcryptum-research/agent-keys/pull/830),
merged as `f1455ebf11833a6012d7a541436beeabe1d8a943`, with what the
instances of 2026-12-31 it replaced lack
([`DEPLOYMENTS.md`](../../docs/DEPLOYMENTS.md)). The test accounts'
mandates stay on the earlier instances until their owner moves them. The
tag of `v0.1.0-pre.6` goes on `f1455ebf`, or on a later commit that
changes no product code (the release's notes).

## What was read, file by file

| What | Result |
|---|---|
| `VoucherValidator.sol` (new) | the operation path refuses everything; the voucher path's bound (`_charged`), the window, the pinned decoder, the pause and the nonce floor, the epoch of the pending deposits, the install and the uninstall: clean |
| `X402ChannelDecoder.sol` (new), `IVenueChannel.sol` (new) | the deposit judged as a venue call and charged whole; a withdrawal judged as a call that charges nothing; the escrow and the collector checked at construction; `checkConfig`: clean |
| `channel.rs` (new), `main.rs`, `agent.rs`, `chain.rs`, `abi.rs`, `x402.rs`, `job.rs`, `order.rs` | the seller's count against what was charged, the withdrawal against the escrow's balance, the refusals before the key signs; the starter tests of #771: clean by the reading; **`AK10-01` is in `channel.rs`**, found by the supplementary reading and fixed by #799 |
| `phone.rs`, `Cargo.toml`, `Cargo.lock` | the dropped request's body (#757) and the two pins: clean |
| `review.rs`, `facts.rs`, `kernel.rs`, `tests/channels.rs` (owner-core) | what the owner is shown against what the decoder enforces, the module's name on install and removal: clean |
| `tests/anvil_cli.rs`, `tests/fixtures/trading-code.json` | the comparison of the phone's reader with the decoder read as evidence; the fixture held to the build by CI |

## What was not checked

- The Foundry tests that skip themselves without a fork, and the Kontrol and
  Halmos proofs, which the reading did not run itself; CI's runs on the
  range's pull requests are the ones relied on: #752's 20 checks green at
  its head and run 52666150319 of `ci` green at its merge `[V]`. At the
  audited commit no proof covered the two new contracts (a note of the
  request, #663): the proofs merged in this range (#760, #761, #763, with
  #764's limits) are of `P256Validator`, `P256Signer` and
  `TimelockedP256RecoveryValidator`; those of the recovery key (#767), the
  gas sponsor (#773) and the two contracts themselves (#801,
  `VoucherValidator` and `X402ChannelDecoder` under Kontrol and Halmos, with
  52 breaks) came after the audited commit.
- Physical TPM, Secure Enclave, YubiKey, Android and iOS: read as source and
  run by their authors on hardware; the audit ran none.
- Live networks, bundlers, sellers, the escrow and its collector as deployed:
  the reading used the repository's tests, local stand-ins and the code read
  from Base Sepolia.
- The remainder of third-party `contracts/lib`, unchanged in the range.
- The experiment tree and the feature-gated hybrid code, outside the product
  read-set by the rule.

## The deployment

No contract of the audited commit is on a network as an instance of record;
the channels in particular are on none, and nobody can use them until the
next deployment ([`X402_CHANNELS.md`](../../docs/X402_CHANNELS.md), "Where
it stands"). The instances of record on the five test networks are of
2026-12-24, from `e43ff74dccabb8be9e9c46a72bed673f30c915d6` (the eighth
audit's fixes); the contracts of the ninth audit's range ran once on Arc
testnet as a trial on 2026-12-28 (its record). The redeploy of the five
networks, built from `4f608cd8eeb52f84671d4c1648e93f3a981e44a5` (the
commit this record names as the end of the fixes' range; the contracts'
bytecode is the audited commit's), and the release `v0.1.0-pre.6` follow
this audit, in the order agreed in #747: the release is made on what the
networks then carry, and its notes name both audits and the commit the tag
goes on
(`docs/releases/v0.1.0-pre.6.md`). The redeploy was made on 2026-12-31 from
`4f608cd8eeb52f84671d4c1648e93f3a981e44a5` (#804,
[`REDEPLOY.md`](../../docs/REDEPLOY.md)), and again on 2027-01-01 for what
the second reading's fixes changed, from
`3b9ce1a843149b4bc276110018a649c45d702728` (#830; above, "Before the
tag"); the instances of record are those since. What the replaced ones
lack is on the deployments page
([`DEPLOYMENTS.md`](../../docs/DEPLOYMENTS.md)).
