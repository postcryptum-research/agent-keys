# Moving an existing account to the hybrid

**An experiment**, like everything in this folder ([`README.md`](README.md)):
on a test network only as an experiment's deployment
([`deployments/`](deployments/README.md)), installed by no regular build of
a tool, not audited. The second scheme in
the tests of this page is a stand-in; one test runs the migration with a
real one, ML-DSA-65.

**The answer in short.** An account that exists today can be moved to the
hybrid by its owner, in one operation signed with the key the account has
now. The address, the funds, the mandates and what each mandate has spent
stay. The same step moves the account on to another scheme later, or back.
All of it is tested here against Kernel and the project's own `AgentPolicy`
`[V: test/HybridMigration.t.sol, 2026-12-05]`.

It happens when the owner asks for it, account by account. Nothing moves an
account by default
([`docs/POST_QUANTUM.md`](../../docs/POST_QUANTUM.md), "What we promise").

**A recovery key with a delay loses it.** `HybridRecoveryValidator` lets the
recovery pair take root at once, as `P256RecoveryValidator` does. The CLI
therefore refuses to move an account, there or back, under a config whose
`recoveryDelay` is a number of seconds (#557); `"none"` accepts it.

## What moves, and what stays

Three keys sign for an account, each checked by a module. The migration
replaces the module of each.

| Whose key | Checked today by | Checked after by | How it moves |
|---|---|---|---|
| the owner's (the root) | `P256Validator` | `HybridValidator` | the next validator is installed and made root, the present one is taken off |
| the recovery key | `P256RecoveryValidator` | `HybridRecoveryValidator` | the next one is installed with its one right (to change the root), the present one is taken off |
| the agent's, under each mandate | `P256Signer`, beside `AgentPolicy` | `HybridSigner`, beside the same `AgentPolicy` | the permission is taken off and installed again under a new id, with the same mandate |

What stays as it is: the account's address and code, its funds, the policy
contract and its judges, and each mandate's terms. Each P-256 key may stay
too: a pair adds a second key to it and replaces none.

## Before the operation

The owner's tools prepare five things.

1. **A second key for each of the three roles**, held where that role's
   P-256 key is held. Which hardware can hold one is the open question of
   [`docs/POST_QUANTUM.md`](../../docs/POST_QUANTUM.md).
2. **Each second key signs once before it is installed.** It signs a digest
   that names the chain, the module, the account (and the permission) and
   both keys of the pair: `installDigest` on each module. A pair whose
   second key did not sign this is refused. The reason: a second key that
   cannot sign would lock what it is installed for.
3. **An id for each permission: the one it has, or a new one.** The same
   id is taken off and installed again in the one operation, so an agent's
   config that names the id stays as it is `[V:
   test_migration_aPermissionKeepsItsId]`. A kept id keeps the rights it
   was granted; a plan that narrows them takes a new id.
4. **Each mandate restated as it is, naming the present one as its
   predecessor** (the policy, its code hash, the id and its epoch:
   `AgentPolicy.Predecessor`). The new installation then starts from what
   the present one has spent, not from zero.
5. **The plan lists every validator and every permission the account
   has.** Whatever it does not list stays on the account, and
   ["What must not be left behind"](#what-must-not-be-left-behind) says what
   each of them is worth to an attacker. Kernel does not list an account's
   validators, so the tools have to know them.

## The operation

`HybridMigration.calls(account, plan)` builds one batch, in this order:

| Step | Call | Why here |
|---|---|---|
| 1 | the next recovery validator installed, and given its one right | before anything is taken off, so that the account is never without a recovery |
| 2 | the present recovery validator taken off | |
| 3 | the next root validator installed, then made root | in two calls: Kernel's `changeRootValidator` alone does not accept a validator the account has had before, see ["On to another scheme, and back"](#on-to-another-scheme-and-back) |
| 4 | the present root validator taken off | Kernel allows it only once it is not the root |
| 5 | for each permission: the present one taken off, the next one installed, its rights granted | the present one first: the policy gives its spent amounts to a successor only once it has ended |

- **The present owner key signs it, alone.** It is an ordinary owner's
  operation, validated by the validator the account has today. It is the
  last thing that key does alone.
- **All or nothing.** If one call fails, none of the batch has happened and
  the account works as before
  `[V: test_migration_isAllOrNothing]`. The operation itself still runs and
  its gas is paid, so the tools must read the root afterwards and not take
  an included operation for a done migration.
- **Gas.** 897,776 for the bundler's call with this one operation, on an
  account with one recovery key and one permission `[V 2026-12-05, with the
  stand-in as the second scheme]`. A real second scheme adds the cost of
  checking each pair's proof at install. With ML-DSA-65 the same move of
  three pairs is 11,593,757 gas `[V 2026-12-05,
  test_account_movesToMlDsa65AndWorksOnBothSignatures]`, and with the
  hash-based scheme 1,598,846 `[V 2026-12-05,
  test_account_movesToTheHashBasedSchemeAndWorksOnBothSignatures]`.
- **The limit of a transaction.** A transaction may use 16,777,216 gas
  (EIP-7825), and each ML-DSA-65 proof is about 3.7 million. Three pairs
  fit one operation. An account with more permissions does not move in
  one: the owner's and the recovery pair go first, in one operation, and
  the permissions after, as ["If it is split"](#if-it-is-split-into-several-operations)
  orders them `[I: from the measured cost of a proof; a split is not run]`.

## After it: what to check

All of these are read from the chain, and the test reads each
`[V: test_migration_oneOperationOfThePresentKeyMovesEveryRole]`:

- the account's root is the hybrid validator;
- each module the account left answers `isInitialized(account)` with
  `false`: the P-256 validator, the P-256 recovery validator and, once every
  permission has moved, the P-256 signer;
- each hybrid module answers `true`;
- each new permission's spent amount equals what the present one had spent.

From then on, in the same test: the owner's P-256 signature alone moves
nothing and both signatures do; the account vouches for a message only with
both; the agent needs both, is charged against the same budget and is
refused a call the mandate does not list; the P-256 recovery key alone no
longer changes the root, and the recovery pair does.

## What must not be left behind

Each row is a migration that looks done, the root being the hybrid, and is
not. Each is shown by a test as the hole it is.

| Left on the account | What it allows | Test |
|---|---|---|
| the P-256 recovery validator | the recovery key, alone, makes itself root and moves the account: the hybrid root is walked around | `test_left_theP256RecoveryTakesTheAccountWithOneKey` |
| the P-256 validator that was the root | by an operation, nothing; but the account still vouches for a **message** signed with the P-256 key alone (ERC-1271: permits, orders, sign-ins) | `test_left_thePresentRootValidatorStillSignsMessagesWithOneKey` |
| a permission with the P-256 signer | the agent's P-256 key alone still acts, inside its mandate | `test_left_thePresentPermissionStillActsWithOneKey` |
| a mandate that names no predecessor | not a way in, but a loss: the mandate starts from zero, so the migration gives the agent a full budget again | `test_left_aMandateWithoutItsPredecessorStartsWithAFullBudget` |
| a right of the present permission, where its id is kept and the plan means to narrow its rights | Kernel keeps a right granted to an id when the id is taken off, so the next permission under the same id can call on the account what the present one could, whatever the plan grants. A plan that narrows the rights gives the permission a new id | `test_left_aKeptIdKeepsTheRightsItWasGranted` |

`HybridMigration` always takes the present root validator off, takes off the
recovery validator and the permissions the plan names, and installs what
the plan gives. It cannot see what the plan omits, and it takes no right
away. A validator keeps its granted rights in the same way: taken off, it
is still allowed what it was granted, and installed again later it has
those rights without a new grant. So "taken off" does not mean "has no
right", and the CLI's `owner hybrid` withdraws the right as well. In its
one operation it takes off every validator on the account but the pairs,
and withdraws every grant of `changeRootValidator` but the recovery
pair's, whether the validator is installed or not: the current
`P256Validator` and `P256RecoveryValidator`, the earlier instances a
redeploy keeps under a versioned name (`p256ValidatorV1`,
`p256RecoveryValidatorV1`), and a validator the deployments file does not
name at all. Left on, an earlier recovery validator would change the root
with its one P-256 key, and an earlier root validator would vouch for a
message signed with its one key `[V 2026-12-07, the CLI's
owner_hybrid_takes_the_superseded_p256_validators_off_with_their_right,
owner_hybrid_takes_off_what_the_accounts_events_show and
the_owner_moves_the_account_to_pairs]`. The way back grants the P-256
recovery its right again (`the_way_back_gives_the_p256_recovery_its_right`),
withdraws the recovery pair's right as it takes the pair off
(`the_owner_moves_the_account_to_pairs`), and installs none of the earlier
instances.

**What the CLI reads, and when it refuses.** Kernel keeps no list of an
account's validators, but the account's events are the list. Before any
key signs, the CLI reads the account's `ModuleInstalled(uint256,address)`
events of module type 1 (a validator) and its
`SelectorSet(bytes4,bytes21,bool)` events granting `changeRootValidator`,
from the block the account was created in to the latest. It finds that
block by a search on `eth_getCode`: back from the latest block in doubling
distances to a block where the account has no code, then by halves between
the two. A public RPC may keep the state of its recent blocks only (two of
BSC testnet's, read on 2026-12-22: one answered 120 blocks back and
refused 200, the other answered 5,000 and refused 11,000). An account
created within them is found on it; for an older one the command refuses
and asks for an RPC that keeps older state `[V 2026-12-22,
owner_hybrid_finds_the_creation_block_on_a_node_that_keeps_little_state]`.
It reads the logs in chunks within the RPC's range limit, as `x402
reclaim` does. The events give the candidates; the chain as it is now
gives the state: a grant is withdrawn where `isAllowedSelector` still
answers yes, and a validator is uninstalled where Kernel still records it
(`validationConfig`). The recovery pair installed by the same operation,
the next root and the present root (taken off after the root has changed)
are left installed.
The command refuses, with nothing sent and the reason given, when the set
cannot be read: an RPC that does not serve the account's history (its
code back to its creation, or its logs over the range), or answers with an
error. It refuses as well when the chain shows a validator the
deployments file names, or a root, installed or granted while the events
do not show it: then the logs were cut short `[V 2026-12-07,
owner_hybrid_takes_off_what_the_accounts_events_show]`. And it refuses
when the account's first install is not in the logs. Kernel's
`initialize` installs the first root, with a `ModuleInstalled`, in the
block the account is created in, the block the search finds; logs without
it there are a history cut short, as an RPC gives them that answers a
pruned range with no logs and no error. A validator the deployments file
does not name, installed and granted before such a cut, would otherwise
be missed `[V 2026-12-07,
owner_hybrid_takes_off_what_the_accounts_events_show]`. How the public
Base Sepolia RPC answers out of its range, and the scan of the live run's
account over it, are recorded in
[`deployments/README.md`](deployments/README.md#the-events-scan-over-the-public-rpc-2026-12-07).

The same events show the account's executors (module type 2) and fallback
handlers (type 3), and the command refuses, with nothing sent, while one is
installed, naming it and its type: a module type the hybrid migration does
not handle. An executor makes the account act through
`executeFromExecutor`, and a fallback handler answers calls to the account,
neither with the pair's signatures, so one left on breaks "a P-256 key and
a second key, or nothing" as a validator left on would. This account model
installs neither: the owner uninstalls it first, by a root operation, and
the migration goes through. Each one ever installed is asked of the chain
as it is now: an executor by Kernel's `isModuleInstalled`; a fallback
handler by the selector it routes (`selectorConfig`), which its
`ModuleInstalled` does not carry and the CLI reads from the trace of the
transaction that installed it, as the next paragraph says. Every selector
a `SelectorSet` names is asked too, since an install in enable mode grants
the selector it routes, and one of call type delegatecall emits no
`ModuleInstalled` `[V 2026-12-07,
owner_hybrid_refuses_an_executor_or_a_fallback_handler]`. The recovery's
move to a new device's pair, after `owner recover` (`--as-recovery`),
reads and refuses the same way
`[V 2026-12-08, owner_hybrid_refuses_an_executor_or_a_fallback_handler and
owner_hybrid_reads_a_fallback_handlers_install_from_its_trace]`.

**The fallback's selector is read from a trace** (#385). Kernel's
`installModule` emits a `ModuleInstalled(3)` for every fallback handler it
installs, so the transactions that hold one are the ones traced:
`debug_traceTransaction` with the call tracer, or `trace_transaction`
where that is not served. Every frame of the call tree that is a call of
`installModule(3, module, initData)` gives the selector `initData[0..4]`,
at any depth and whatever its target: the account calling itself from a
helper it runs by delegatecall, a call whose calldata is nowhere in the
transaction's input. A decoy `installModule(3)` pattern placed in the
input is no frame, so it does not hide the call that ran: with one, the
input alone gives a selector routed nowhere and the routed one is never
asked, and the trace names the routed one `[V 2026-12-08,
owner_hybrid_reads_a_fallback_handlers_install_from_its_trace]`. The
input is still scanned as a cross-check, and a selector found there is
asked too. Enable mode routes a selector with no `installModule` call: its
trace shows none (with call type delegatecall, no call at all), and the
`SelectorSet` that grants the selector names it, which is what is asked
`[V 2026-12-08, owner_hybrid_refuses_an_executor_or_a_fallback_handler]`.
The command refuses, with nothing sent:
- when such a transaction exists and the RPC does not serve tracing,
  answers it with an error, or answers it with no call `[V 2026-12-08,
  owner_hybrid_reads_a_fallback_handlers_install_from_its_trace]`;
- when neither the trace nor the input gives the selector of a fallback
  handler the events show: whether it is still installed cannot be told
  `[V 2026-12-08,
  owner_hybrid_refuses_a_fallback_handler_whose_selector_it_cannot_read]`.
  An install in enable mode of call type single is one: it emits a
  `ModuleInstalled(3)` with no `installModule` call, and is refused, though
  its `SelectorSet` names the selector `[I: from Kernel's
  _configureSelector; no test installs one]`.

An account whose history holds no `ModuleInstalled(3)` needs no tracing,
and migrates on any RPC, the public ones that serve none included
`[V 2026-12-08, owner_hybrid_takes_off_what_the_accounts_events_show]`.
These are the accounts this project makes. A `SelectorSet` alone does not
make a transaction traced: its trace could hold no `installModule(3)` call,
which would have emitted a `ModuleInstalled(3)`, and every account this
project makes has one, the agent's permission granted `execute` when the
account is created.

**What no scan sees, and so whom the migration is safe for.** Kernel's
`execute` takes call type delegatecall from the root
(`onlyEntryPointOrSelfOrRoot`, `Kernel.sol:330`; `_execute`,
`Kernel.sol:210-211`). Code run that way writes the account's storage
itself: a selector's routing, an executor's entry, a validator's
configuration, a grant of `changeRootValidator`. It does so with no event
of any kind and no call to `installModule`, so neither the events nor a
call trace shows it. The chain answers only for an id already known
(`selectorConfig`, `executorConfig`, `isAllowedSelector`), and these are
mappings, which cannot be listed. So the events are the account's list
only if its root never ran, by delegatecall, code it did not choose
itself `[I: from Kernel's source at cd697c7e; no test writes the storage
that way]`. That bounds what the migration can promise:
- **The owner's own account:** `owner hybrid` moves it safely. The owner
  did not plant against themselves what no event shows.
- **After a key is lost:** the same for `owner recover` and then
  `owner hybrid --as-recovery`. Nobody else held the root.
- **After a key is stolen, or for an account received from someone
  else:** whoever held the root could have left such a write, and no
  scan of this account can rule it out. Tracing does not change this: the
  transaction that wrote it may carry no event to trace. The safe path is
  a new account, made with fresh keys, with the assets moved to it.
  On the old account, the recovery serves to move them out `[I]`.

So the owner's key and the recovery key move together, and the recovery is
not optional. The agent's key is bounded by its mandate; moving it alone,
with the owner's side left on P-256, protects only what the mandate already
bounds.

## If it is split into several operations

One batch is the way. If a tool has to send several operations, the order
of the table above is the order to keep. At each point between them the
account accepts no more than it accepted before the first one `[I: from the
tests above; the split itself is not run]`:

- after steps 1 and 2 the root is still the P-256 key, as before;
- after step 3 the P-256 key alone still signs messages, until step 4;
- after step 4 the agent's P-256 key alone still acts inside its mandate,
  until step 5.

The account is only as strong as the hybrid once all five are done.

## On to another scheme, and back

The second scheme is fixed per instance of a module, so another scheme is
another set of instances, and the account moves to it by the same step.
`HybridMigration` names no scheme: it takes addresses.

- **On.** From one hybrid to another, with new second keys, the spent
  amounts carried again `[V:
  test_onward_theSameStepMovesTheAccountToAnotherScheme]`. This is the step
  to whatever scheme the chain and the hardware agree on, if that scheme
  comes as modules of this kind.
- **Back** to the P-256 modules, if a second scheme has to be given up `[V:
  test_back_thePairMovesTheAccountBackAndOneKeyCannot]`. A test build of
  the CLI does it with `owner hybrid --back`, signed by the owner's pair.
- **Both take the pair.** Once the root is a hybrid, the operation that
  moves the account on or back needs both signatures. Whoever holds the
  P-256 key alone cannot undo the migration; the same two tests refuse it.
- **A validator the account has had before** is installed by an explicit
  call and then made root. Kernel installs a validator at the account's
  install nonce, moves that nonce on by one when the validator was on the
  account at it before, and `changeRootValidator` reads the nonce before
  that move, so alone it fails for such a validator: the operation runs and
  the root stays `[V:
  test_back_changeRootValidatorAloneDoesNotReturnToAValidatorTheAccountHad]`.

## Losing a key

A pair is two keys, and two keys are two ways to lose access.

- **Either half lost is the pair lost.** One valid signature of the two is
  refused everywhere `[V: test_oneValidSignatureIsNotEnough,
  test/HybridValidator.t.sol]`.
- **The owner's pair lost:** the recovery pair makes itself root and moves
  the account to the pair of a new device `[V:
  test_recovery_theHybridRecoveryPairTakesTheAccountBack,
  test/HybridAccount.t.sol]`. A test build of the CLI does it with
  `owner recover` and then `owner hybrid --as-recovery`
  ([`README.md`](README.md#the-owners-side-the-account-moved-to-pairs)).
  That move also takes off, with its right, any other validator the
  account's events show, such as one an earlier build left on the account,
  and refuses as `owner hybrid` does when it cannot read them `[V
  2026-12-07, owner_hybrid_takes_the_superseded_p256_validators_off_with_their_right,
  owner_hybrid_takes_off_what_the_accounts_events_show]`.
  After it the recovery pair is still installed with its one
  right: Kernel keeps a validator and its grant across root changes, so it
  can take the account back again `[V: the_recovery_pair_takes_the_account_back]`.
- **The recovery is itself a pair.** Both of its halves are needed.
- **The agent's pair lost:** the owner rotates the permission, as today.
- **The agent's second key replaced alone,** after an incident on the
  agent's machine or on a schedule the owner keeps: the owner rotates the
  permission onto itself, `permission rotate --old-id <the config's own
  id>`, with the new second key in the config. The id, the mandate, its
  guardian and what it has spent go on, and the old second key signs
  nothing more `[V 2026-12-12,
  an_agent_signs_with_two_keys_under_the_hybrid_signer]`. It is one owner
  operation: with the owner's pair on ML-DSA-65, 4,392,882 gas on Base
  Sepolia and 4,562,118 on Arc testnet (the agent's move in the two live
  runs, `[V 2026-12-07, deployments/README.md]`).
  - **When a hash-based seed needs it:** after anyone else ran on the
    agent's machine, since the seed is in memory while it signs and the
    enclave opens its file for any process of the user; and when a copy of
    its file may have left the machine, since the seal rests on P-256.
  - **An ML-DSA-65 key in the enclave** never leaves it, so removing the
    intruder is enough for it, as for the P-256 key.
  - **The old key's handle is a file:** the sealed file, or the enclave's
    key file under its label. Delete it once the rotation is in.

## What this does not do

- **The tests of this page use a stand-in** (ECDSA on secp256k1) as the
  second scheme. The migration is the same whatever stands behind the
  interface; its cost is not. One test runs it with ML-DSA-65 and one with
  the hash-based scheme, the keys and signatures software signers'
  ([`README.md`](README.md)).
- **A test build of the CLI builds the plan, in two operations**
  ([`README.md`](README.md#the-owners-side-the-account-moved-to-pairs)):
  `owner hybrid` (steps 1 to 4, signed by the present owner key) and then
  `permission rotate` (step 5, signed by the owner's pair), in the order of
  the table, as ["If it is split"](#if-it-is-split-into-several-operations)
  allows. It ran on Base Sepolia and on Arc testnet
  ([`deployments/`](deployments/README.md#the-live-run-on-base-sepolia-2026-12-07)).
  No regular build does, and the phone's review does not know these
  modules and refuses them. `HybridMigration` remains the statement of the
  calls in one batch.
- **Each chain separately.** A second key's signature names the chain. And
  on a chain where the account does not exist yet, its address is the
  account as it was created, with the P-256 key as root, whatever was
  migrated elsewhere `[I: from what the creation data holds, as for the
  bridge recipes in [`docs/DAPPS.md`](../../docs/DAPPS.md)]`.
- **An account is not created on the hybrid.** A second key signs the
  account's address before it is installed, and an account's address
  follows from its creation data, which would have to hold that signature
  `[I]`. As built, an account is created as today and then moved.
- **Signed messages registered under the present permission are not
  carried.** An order or an x402 authorization registered under the
  permission that is taken off stays behind with it; what it charged is in
  the carried amount `[V: the policy's install,
  contracts/src/policy/PolicyInstall.sol]`.
- **Carried amounts follow the policy's rule.** The test here shows the
  native amount. Token and id amounts, and the cases where nothing is
  carried (another budget period), are in `contracts/test/CarryOver.t.sol`.
- **Validation under ERC-7562 is not checked.** The migration itself is
  validated by the present validator, so it asks nothing new of a bundler
  `[I]`. The operations after it are validated by the hybrid modules: no
  trace of theirs has been checked, and no bundler has been asked.

## Run it

```sh
cd experimental/hybrid
forge test --match-contract HybridMigrationTest -vv
```

Eleven tests `[V 2026-12-05]`. Each rule of `HybridMigration` was broken once
on purpose and a test caught it, eleven breaks `[V 2026-12-05]`: the present
recovery validator not taken off; the present root validator not taken off;
the present permission not taken off; the next permission installed before
the present one is taken off; the next recovery validator given no right;
the next permission given no right; the next root installed and not made
root; the root changed by `changeRootValidator` alone; and Kernel's install
nonce not followed at the recovery validator's install, at the root
validator's, or at a permission's.
