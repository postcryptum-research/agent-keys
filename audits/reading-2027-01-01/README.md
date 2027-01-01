# A second reading of the tree before the tag of `v0.1.0-pre.6`, at `31c5d92`, 2027-01-01

A reading made on the project's side, independent of the tenth audit and
of the auditing side that made it, after that audit's fixes and before the
tag. It is not one of the numbered audits of
[`audits/README.md`](../README.md), it stands in the place of none of
them, and it is not an external audit. It is kept here because it found
nine things, one of them High, that the release would have carried.

- **Date:** 2027-01-01 (UTC).
- **The commit read:** `31c5d92694fa1dfa14edab632baf39bd62731d29`,
  `master` after the fix of #812 (#814).
- **The base:** `4f608cd8eeb52f84671d4c1648e93f3a981e44a5`, the end of the
  tenth audit's fixes and the commit the instances on the five test
  networks were built from on that day.
- **State of the project:** test networks only. The reading sent no
  transaction to a network and opened no real key; what it ran, it ran on
  a local chain with the keys of the tests.
- **The result:** 1 High, 1 Medium, 6 Low and 1 Info. All nine are fixed
  (below, "The findings and their fixes").

## What was read

| Part | How |
|---|---|
| The product code that changed between the two commits: 28 files, 846 lines added and 321 removed (`git diff --shortstat` over the paths the rule of full audits names) `[V]` | read as a diff, and each touched function with its callers; `recovery.rs` of the CLI and `facts.rs` of the phone's core in full |
| `contracts/src`, all 33 files, which the range did not change `[V]` | read in full, twice, independently: the policy and its parts, the validators, the recovery validators, the voucher validator, the judge, the venue decoders and the demo contracts |

The reading was made as several readings in parallel, each of one surface,
and a second pass over every finding whose severity was in doubt. Each
finding but RA-09, which is what `npm audit` prints, was shown by a test
written for it, on the local chain, in Foundry or in the phone core's
tests, and the tests were removed afterwards: the tree was left as it was
read.

**What it does not say.**

- The Rust and phone code outside the range and the functions it touches
  was not read again line by line.
- Kernel, the EntryPoint, Safe and the venues' own contracts were read
  only where a finding rests on what they do; they were not audited.
- No secure hardware, no phone and no phone build was run.
- No live node, no fork test, and none of Kontrol, Halmos or Lean was used
  for a conclusion: Foundry and the local chain were the evidence.

## The findings and their fixes

| ID | Severity | What | Issue | Fixed by |
|---|---|---|---|---|
| RA-01 | High | `owner recover` chose the recovery validator three times, for the call, for the nonce key and for the key's check; Kernel does not compare the validator that signs with the one the call names, so a node that changed its answer between the reads had one recovery key make another validator the root, even one whose right to take over was withdrawn | [#816](https://github.com/postcryptum-research/agent-keys/issues/816) | the CLI: [#826](https://github.com/postcryptum-research/agent-keys/pull/826), merged as `30f4c8bb4345325fcb82e65ae0ef92b039896ca1`; the contract, which now accepts only the takeover to itself: [#829](https://github.com/postcryptum-research/agent-keys/pull/829) |
| RA-02 | Medium | a decoder with the pinned code whose `venue()` that code does not fix could name one address at install and the account itself in validation: the policy asked again each time, and the call it then let through was the account's call to itself | [#817](https://github.com/postcryptum-research/agent-keys/issues/817) | [#829](https://github.com/postcryptum-research/agent-keys/pull/829) |
| RA-03 | Low | a recovery validator that is installed and can sign nothing was chosen ahead of one that works | [#818](https://github.com/postcryptum-research/agent-keys/issues/818) | [#826](https://github.com/postcryptum-research/agent-keys/pull/826) |
| RA-04 | Low | a shape judge named twice in a mandate, answering two lists, was pinned for both, and a pause of it stopped one | [#819](https://github.com/postcryptum-research/agent-keys/issues/819) | [#829](https://github.com/postcryptum-research/agent-keys/pull/829) |
| RA-05 | Low | the decoders' `judge` accepted a pair with a token at the zero address, which `checkConfig` refuses | [#820](https://github.com/postcryptum-research/agent-keys/issues/820) | [#829](https://github.com/postcryptum-research/agent-keys/pull/829) |
| RA-06 | Low | `health` did not say that a recovery was started on an earlier recovery validator | [#821](https://github.com/postcryptum-research/agent-keys/issues/821) | [#826](https://github.com/postcryptum-research/agent-keys/pull/826) |
| RA-07 | Low | the phone's review named a superseded decoder of BNB Smart Chain testnet after another venue | [#822](https://github.com/postcryptum-research/agent-keys/issues/822) | [#827](https://github.com/postcryptum-research/agent-keys/pull/827), merged as `2b263446f362c6a02166fbf2ff2febd81d9498ce` |
| RA-08 | Info | a development build of the phone's core took contracts as known on the local test chain that the tests do not install there | [#823](https://github.com/postcryptum-research/agent-keys/issues/823) | [#827](https://github.com/postcryptum-research/agent-keys/pull/827) |
| RA-09 | Low | the lock file of the ERC-7562 check held `ws` 8.23.1 with four advisories and no recorded decision | [#824](https://github.com/postcryptum-research/agent-keys/issues/824) | [#825](https://github.com/postcryptum-research/agent-keys/pull/825), merged as `c4e64b90dabae4d0dd97edd1a1a50f6795df7ace` |

RA-01 was shown end to end: the CLI on a local chain, behind a node that
answered one validator at the first read and another after, and the
second validator's key made the first the root. RA-02, RA-04 and RA-05
rest on a config or a decoder that the tools of this repository do not
write: every decoder here holds its venue as an immutable, `SafeShapes`
answers one fixed list, and `checkConfig` refuses a zero token. They were
open to an owner who pins a decoder or a judge of another's making.

**Each fix has its test, and each rule was broken once** to see the test
fail: [`docs/FUZZING.md`](../../docs/FUZZING.md), "Each rule of #816,
#817, #819 and #820 broken once", for the contracts, and the pull requests
of the others for theirs.

**The four contract fixes change bytecode, and are on the test networks.**
They were deployed on the five on 2027-01-01, in blocks of 16:45 to 17:01
UTC, from `3b9ce1a843149b4bc276110018a649c45d702728`, the head of #829: the
policy at `0xa644A43C5D1AdF2fa719A3eF4892751fFA8918f8` with its install and
records parts, the recovery validator without a delay at
`0xDfAc574bC734652BBbaf830A539f597BeD47Cbd0`, and the decoders. Each was read
back as the build's code, and
[`docs/DEPLOYMENTS.md`](../../docs/DEPLOYMENTS.md#the-instances-of-2026-12-31-that-it-replaced)
says what the instances they replaced lack `[V` that page, "The current
`AgentPolicy`", with every transaction`]`. The test accounts' mandates stay
on the earlier instances until their owner moves them.

## Looked at, and no finding

| What | What came of it |
|---|---|
| Under the experimental hybrid feature, `owner recover --validator` was passed over where a hybrid recovery pair was installed | outside the product code; fixed with #826 all the same |
| The Gateway decoder's `judge` did not repeat `checkConfig`'s refusal of a route without a minter or a destination token; a loss depends on the minter and was not shown | closed with RA-05's fix: such a route matches nothing |
| The zero-token gap in the shared pair check reaches the decoders of Seaport and SwapRouter02 as well as 1inch, and CoW Swap has its own; an effect was reproduced for one | one test per decoder with the fix |
| `VoucherValidator` does not read the signature flag Kernel keeps with a permission's signer; the phone's review refuses a permission with one | [#828](https://github.com/postcryptum-research/agent-keys/issues/828), after the release |
| `owner recover` does not read the deployments file's `withdrawn` marks for a recovery validator; none is marked today | [#828](https://github.com/postcryptum-research/agent-keys/issues/828) |

## Tried, and held

What the reading tried against the tree and could not get through:

- **The recovery path.** A `--validator` outside the deployments file's
  current and earlier lists is refused before anything is signed, and among
  several earlier candidates the CLI asks for the choice and prints each
  key and delay. The digest of a recovery's start binds the chain, the
  validator, the account and the time; the validator behind a delay takes
  the takeover to itself, byte for byte, and nothing earlier or twice. The
  handover after a recovery goes by the root's nonce and the validator
  that is the root, with no second choice.
- **The policy's parts.** `AgentPolicy` delegates only to its parts, by
  code hashes fixed at its deployment, through a fixed table of selectors.
- **The accounting.** One account's records against another's, the epoch
  of an uninstall, a carry-over from an installation that has not ended,
  the sums of one operation per token, an allowance left open, a
  paymaster's ceiling and a pending record spent twice gave no new way
  around a budget.
- **The decoders.** Calldata cut short, bits set above an address, another
  selector and nested calls that do not match are refused or leave what
  was signed as it is.
- **Vouchers.** An amount or a deposit used again is stopped by the
  strictly rising order, the token, the mandate's window, a pause and the
  nonce floor; the voucher validator passes no user operation.
- **The phone's review.** It compares the chain, the account and the
  EntryPoint, the code hashes, the tokens' domains, the canonical encoding
  and the hash of the mandate's config, and refuses a module or a call it
  does not know.
- **A Safe.** A replay is stopped by the nonce check that goes with the
  execution and by the refusal of a batch that may fail in part; Permit2,
  a token with a limit and an install hook stay closed on a venue's path.

## What the reading ran

As its report gives them `[I]`, on the commit read, before any fix:

| Check | Result |
|---|---|
| `forge test --evm-version osaka` | 9,178 passed, 0 failed, 196 skipped (the skipped ones need a fork or another environment) |
| `cargo test` in `signer/` | exit 0 |
| `cargo test --features ffi,test-chains` in `mobile/owner-core/` | 222 passed, 0 failed |
| the CLI's local-chain suite (`anvil_cli`) | 137 passed, 0 failed, 1 ignored |
| `scripts/deployed-code.py --check`, `scripts/test-fixtures.py` | both passed |
| `cargo clippy` in `signer/` and in `mobile/owner-core/` | exit 0 in both |
| `cargo audit` against a local copy of the advisory database | no vulnerability that is not already named with its reason; the check for yanked crates did not finish (the registry timed out) |
| `gitleaks` over the whole history | no leak |
| the ERC-7562 check (`npm run check`) | passed; `npm audit` beside it gave RA-09 |

What was run on each fix is in its pull request.
