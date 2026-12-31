# agent-keys: notes for AI coding agents

Read by every agent session in this repository, and a fair summary of the
house rules for people. It is kept short on purpose: details live in the docs
it points to.

## What this is

An AI agent signs its on-chain actions with a key held in a secure element.
Its ERC-4337 smart account (ZeroDev Kernel v3.3) checks the chip's P-256
signature on chain, and `AgentPolicy` holds the agent to the owner's mandate.
The idea on one page: `docs/HOW_IT_WORKS.md`. The design:
`docs/ARCHITECTURE.md`.

| Where | What |
|---|---|
| `contracts/` | Foundry: the modules (`P256Validator`, `P256Signer`, `AgentPolicy` with its `PolicyInstall`, `P256RecoveryValidator`, `TimelockedP256RecoveryValidator`, `WhitelistPaymaster`), the judges a mandate pins (`SafeShapes`, the venue decoders), their tests, `deployments/<chainId>.json` |
| `signer/` | Rust workspace: `hw-signer` (the hardware backends) and `agent-signer` (the CLI) |
| `mobile/` | `owner-core` (shared with the phone apps, outside the signer workspace), `android/`, `ios/` |
| `examples/` | agent frameworks on top of the CLI |
| `scripts/erc7562/` | the ERC-7562 check of validation traces |
| `docs/` | platform guides, FAQ, resilience, the agent config (`AGENT_CONFIG.md`) |
| `audits/` | the reports of the audits, each with its commit and the issue and pull request of each finding; checks made by others (`audits/x402-conformance/`) |
| `experimental/` | experiments, each a project of its own: on no mainnet, on a test network only as an experiment's deployment under its own name, installed by no regular build, outside the deployable contracts (`hybrid/`: the test of [`docs/POST_QUANTUM.md`](docs/POST_QUANTUM.md)) |
| `verification/` | `accounting/`: the mandate's accounting as a model in Lean 4, with its proofs, their checks and the histories replayed on the contract ([`docs/ACCOUNTING_MODEL.md`](docs/ACCOUNTING_MODEL.md)) |

## Commands that work

```sh
git submodule update --init --recursive          # contracts/lib
cd contracts && forge test --evm-version osaka    # forge 1.8 or later: the P-256 precompile comes with Osaka
cd signer && cargo test                           # software backend, no hardware
cargo test -p agent-signer --features insecure-software-keys --test anvil_cli   # the CLI end to end on a local anvil
cd mobile/owner-core && cargo test                # add --features ffi,test-chains for the phone's side
cargo clippy                                      # in signer/ and in mobile/owner-core/: unchecked arithmetic fails (house rule 10); add a backend's --features to lint it
cd scripts/erc7562 && npm install && npm run check
gitleaks git . --redact --log-opts="--all" --exit-code 1    # what CI runs, over the whole history
cargo audit --deny yanked                         # in signer/, mobile/owner-core/ and its fuzz/: the lock file against the advisory database (CI: every pull request, and weekly)
scripts/source-record.sh                          # every contract's bytecode and VERSION against origin/master (house rules 3 and 9)
scripts/deployed-code.py --check                  # the tests run the code that is deployed (compiled through the IR), never `new X()` of a contract of ours
scripts/test-fixtures.py                          # the contract code in the CLI's test fixtures against the build; --write after changing a contract
verification/accounting/check.sh                  # the Lean model: build, axioms, both type checkers, the replay's histories, mutations; needs the Lean release of its lean-toolchain on the PATH
scripts/replay-breaks.py                          # the model's histories replayed on the policy, and each rule of the ledger broken under them
```

- Rust 1.94.1 or newer.
- `forge test` rewrites `contracts/benchmarks/gas.json`. Restore it unless the
  change is about gas.
- Each `anvil_cli` test starts a local chain. If several fail with "anvil did
  not start", run them with `-- --test-threads 2`.
- Hardware tests are `--features <backend> -- --ignored` and need the device:
  see the platform's doc (`docs/WINDOWS.md`, `SECURE_ENCLAVE.md`,
  `TROPIC01.md`, `YUBIKEY.md`).

## House rules

1. **Start from fresh `master`.** Fetch and branch from it, or merge it into
   the branch before adding to it. Say in the pull request which commit it
   was built on.
2. **A change comes with its test and its docs.** A rule added to a contract
   or to the phone's review is broken once on purpose, to see a test catch it
   (`docs/FUZZING.md` shows how). Docs change in the same pull request; where
   a doc has a Russian original (`*_ru.md`), both do.
3. **A deployed contract's source is the release it was built from.**
   Nothing is deployed to a mainnet but a release tag an external audit
   has read (`audits/README.md`, "External audits"; #475). Instances
   on test networks are pre-audit and are recorded with the commit they
   were built from: `contracts/deployments/<chainId>.json` lists them,
   earlier ones under a versioned name, and `docs/DEPLOYMENTS.md` names the
   tag or commit. Master may differ from every deployment. A tagged
   release's source never changes, comments included.
   `scripts/source-record.sh <tag or commit>` compares a build with
   another's, contract by contract.
4. **Validation runs under ERC-7562.** No clock and no storage but the
   account's (`keccak(account ‖ x) + n`) in validator, signer and policy
   code. `scripts/erc7562/` checks a trace.
5. **What changes rights on a real chain is the owner's step.** Installing,
   rotating or revoking a mandate, changing the root key, moving funds: an
   agent session prepares the command and explains it, and the owner signs
   with the owner key.
6. **Claims carry their source.** In docs, `[V]` is verified with the source
   given and `[I]` is inferred. A pull request says what was run, what it
   showed and what was not checked. Dates are UTC.
7. **Stage files by path.** Build outputs (`target/`, `out/`, `build/`,
   compiled libraries) never go in.
8. **Addresses and transaction hashes are written in full.** All 42
   characters of an address and all 66 of a hash, in docs, commit messages,
   pull requests and issues; never cut with an ellipsis. A cut value cannot
   be searched for or checked against the chain. Text moved or quoted from
   elsewhere gets its cut values restored from the link target or the chain.
9. **Versions and releases.** Every deployable contract carries
   `string public constant VERSION = "x.y.z"` (semantic versioning, per
   contract, from `0.1.0`). **In development**, until the first deployment
   to a mainnet, every contract stays at `0.1.0`: a fix or a refactor
   changes the code and not the version. The
   test networks carry it with their next redeploy, which gathers what
   changed since the last one; until then `docs/DEPLOYMENTS.md` says what
   their instances lack. Code of this time never goes to a mainnet: each
   change supersedes it. A full internal audit and a release are one
   event: the commit it covered, with its fixes re-read, is tagged
   `v0.1.0-pre.N` and fixes no version; when one is made, and the freeze
   of the product code while it runs, are in `audits/README.md` (#340).
   **The commit deployed first to a mainnet is tagged and fixes those
   versions**; from then on a change to a contract's bytecode raises its
   version: CI's `source-record` job then fails a pull request where a
   contract's bytecode differs from the base's and its version does not.
   From then on a release is `vX.Y.Z`, and a pre-release of a version
   `vX.Y.Z-pre.N`, as before it; an audit is a property of a release, named
   in its notes with the report's place, never a part of a tag's name or a
   condition of a version (#475). Audit reports are kept in `audits/` with
   the commit or tag they cover. What changed is in
   `CHANGELOG.md`: a release's section is gathered when the release is
   prepared, and a pull request edits that file only when it fixes a
   finding or lands after a tag and alters what the tagged release does
   (`docs/RELEASES.md`, "The changelog", #399).
10. **Arithmetic in Rust is checked, in product code.** Product code is
    `signer/crates/hw-signer/src`, `signer/crates/agent-signer/src` and
    `mobile/owner-core/src`, outside their `#[cfg(test)]` modules. Test
    harnesses are excluded by name: `tests/` directories, `#[cfg(test)]`
    modules and `mobile/owner-core/fuzz/`. A harness has to build any
    value freely (overflowing, false, oversized), that is its work, and it
    is not in the product. In product code an integer is never added,
    subtracted, multiplied,
    divided by a variable or shifted by a variable with a bare operator:
    `a = b + x` is forbidden. Write `checked_add` and its kin and handle
    `None` as a refusal with a reason; `saturating_*` only where the
    clamped value is the right answer (a counter, a number of seconds
    left). A conversion that can lose bits is `try_from`, never `as`, and
    never `.to::<T>()` or its wrapping and saturating forms on a 256-bit value. Clippy holds the operators and
    the casts (`arithmetic_side_effects` and the three `cast_*` lints,
    denied in the `Cargo.toml` files): `cargo clippy` fails on a violation
    and CI runs it on every pull request; `clippy.toml` adds the three
    `.to::<T>()` forms to what it refuses. No `#[allow]` of these lints. A shift by a variable
    it does not see: that stays with the review. Release builds keep
    `overflow-checks` on as the second line.

## Never in the repository, a pull request or an issue

- Keys, seed phrases, PINs, RPC URLs that carry a key, `.env` files.
- A person's name beside a finding, a review, a mistake or a decision. Write
  "the owner", "the reviewer", "the auditor", and cite a finding by its
  number. Credit by name for something good is welcome anywhere, with that
  person's consent: the author of an outside report in `audits/`, say.
- An account handle, except to address a collaborator of this project
  directly in an issue or pull request comment: handing over or splitting a
  task, asking for a review or an answer, thanking. Never in code, docs or
  commit messages, and never to say in the third person who made a mistake,
  broke something or decided something: those stay "the review", "the
  owner" and the issue's number. A maintainer's or a credited person's own
  handle, with their consent, is the exception (`CONTRIBUTING.md`, "Who
  maintains this").
- Anything from a private repository: its paths, issue numbers or wording.
- Statements about anyone's devices or holdings: what someone owns, has at
  hand, ordered or lacks. The record of a test names the model and the
  software version it ran on, and nothing else. An amount that the account
  under test holds on a test network, read from the chain and given as the
  test's evidence, is not a statement on holdings (#806). The wallets that
  pay for the tests are not such accounts: their balances and what was put
  into them stay out.
- Device data: serial numbers, device names, local network addresses,
  home-directory paths.

## Phones

- The owner app holds key handles. Update it in place (`adb install -r`,
  `mobile/ios/install-phone.sh`) and never uninstall it
  (`docs/MOBILE_DEV_MODE.md`).
- The regular build does not know the local test chain.
  `OWNER_CORE_FEATURES=ffi,test-chains ./build-core.sh` builds the
  development variant for local-chain runs; put the regular build back
  afterwards.

If a task and a rule here disagree, stop and ask before going on.
