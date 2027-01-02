# Fuzzing

Fuzzing is a stage of its own beside the tests and the audit: it replaces
neither. The tests hold what someone thought of; the audit is a careful
read; fuzzing tries a great many inputs nobody wrote down and checks them
against a rule that must hold for all of them.

## Contracts: the code the tests run

`contracts/foundry.toml` compiles the contracts through solc's IR and the
tests through the direct pipeline, which is the only one that takes them
("stack too deep" in the other). A contract that a test makes with `new X()`
is compiled with the test, so it would be code that no chain has. Every test
therefore makes the project's contracts with `deployed("X", arguments)` of
`contracts/test/Deployed.sol`, which takes the creation code of the build
that is deployed. The fuzzing, the tests against real protocols, the gas
measurements and the replay of the accounting model all run that code.

Halmos and Kontrol read one build of one mode. For them
`scripts/deployed-code.py <copy>` builds the contracts of a copy, a broken
rule in it included, and writes their code into the copy's `Deployed.sol`, so
that a proof is of the deployed bytecode as well
(`.github/workflows/halmos.yml`, `kontrol.yml`).

```sh
scripts/deployed-code.py --check
```

fails when a test makes one of the project's contracts another way, when the
build's code of a contract is not the IR's, or when a deploy script carries
other code than that build. CI runs it on every pull request. A `new
P256Validator()` put back into a test fails it [V 2026-12-27].

## Contracts: `AgentPolicy`

`contracts/test/PolicyFuzz.t.sol`. The policy is driven at its own
interface (`onInstall`, `checkUserOpPolicy`, the views), without Kernel,
keys or signatures, so a run is cheap. Operations come from a seed: mostly
well-formed and near the limits (a cap, one over, the last unit of a
budget, one past it), with a share of damaged ones.

| Test | What must hold |
|---|---|
| `testFuzz_model_decisionsAndCounters` | a second, plain statement of the rules (the model in the test) and the policy decide every operation alike, 40 in a row per seed, and count alike; no counter passes its limit |
| `testFuzz_model_arbitraryCallDataIsRefused` | bytes that are no `execute` call are never let through |
| `PolicyFuzzViews`: the four `testFuzz_differential_*` | the policy of the source, whose views answer through its fallback, against the build before the views were divided out (`test/vectors`, below): the same twelve-word mandate and operations, the same decisions, and after every operation every one of the twenty-two views, the carry views and their `NotEnded` among them, word for word, asked by STATICCALL |
| `PolicyFuzzRecords`: the four `testFuzz_differential_*` | the policy of the source, which registers x402 authorizations in `PolicyRecords` by DELEGATECALL and reclaims them there through its fallback, against the build before the records were divided out (#534's, `test/vectors`, below): the same decisions and validation words, the same reclaims, every view word for word and the same ERC-1271 answer for every registration |
| `PolicyFuzzTotalsRecords`: the two `testFuzz_totals_*` | the totals model above on the same pair, with a budget per day and totals, x402 registrations among the legs and reclaims in between: both decide, answer and reclaim alike, and after every step the native count, the period, the native total, each token's limit and total and every registration are the same |
| `testFuzz_model_arbitraryExecuteBodyStaysWithinLimits` | an `execute` with arbitrary bytes behind it moves no counter past one operation's limits |
| `testFuzz_differential_sourceAgainstTheDeployedInstance` | the policy in the source and the runtime code deployed to Base Sepolia on 2026-11-27 agree on every decision, every returned validation word and every view, 40 operations per seed, across uninstall and reinstall; here the operations also go through a Safe, MultiSend batches and x402 registrations. Between operations the account asks for a registered authorization back (`x402Reclaim`), as registered or with one field changed, after time has moved or the token has come to say the nonce was used: both answer alike, and as the rule says on its own (only what is registered, past its `validBefore` and not settled comes back, once, and the token's counter falls by exactly its value) |
| `testFuzz_differential_mandatesFromTheSeed` | both install or both refuse a mandate built from the seed (it draws from everything install must refuse), and what is then readable of it is the same; but for an open payee list, which the source refuses and the instance installs since #514, the one difference held as such |
| `testFuzz_differential_arbitraryCallData`, `…arbitraryInstallData` | the same answer from both for arbitrary bytes, the open payee list aside as above |
| `testFuzz_totals_modelAcrossPeriods` | a total over the mandate's life (#470): sixty operations per seed over a few periods; the policy and the model decide and count alike, a total's count never passes the total, and for a total installed with the mandate it is never below what the current period's budget counts, so no charge path misses one of the two |
| `testFuzz_totals_x402AndReclaims` | the same with x402 registrations among the legs and reclaims in between, now and then after the period turned: a reclaim gives the total back exactly the registration's value. The count of the total stays at or above the period's through reclaims: a reclaim lowers the period's count only when the registration was charged in that period, and the total's by the same value; one charged in an earlier period lowers the total's alone, by what that earlier period added to it and the current period's count never held |

The differential tests were written when the source and the deployed
instance differed only in where they kept their state
([#83](https://github.com/postcryptum-research/agent-keys/issues/83)): any
difference in behaviour was a bug in one of them, and 10,000 runs found
none. The vector,
`contracts/test/vectors/agent-policy-84532-0xdA16ba0d5C8aC6D5599A444c1e1e3bCD6c97c0C6.hex`,
is the runtime code of the `AgentPolicy` deployed on 2026-11-27 from commit
`b11adb7cf2dcb2660b4c93c81c62f8945e246706`, read from Base Sepolia
(`agentPolicyV13` there). It is no longer the deployed policy: the divided
policy of #251 replaced that instance on 2026-11-28
([`DEPLOYMENTS.md`](DEPLOYMENTS.md)), and the source has gone on since. So
the two sides are not the same code. The tests hold that the source still
decides as that instance did: they install the eight-word mandate on the
instance and the twelve-word one, with a `SafeShapes` pinned, on the
source, and compare an x402 record without the venue tag the instance
lacks (`PolicyFuzz.t.sol`). A difference in a decision is a change to the
source since that commit or a bug in one of the two. Approvals are drawn
with any amount and every mandate goes to both, since the instance has
the source's rules (no standing allowances, no metered function without a
limit). With the
end-of-operation allowance check removed from the source, the first seed
fails [V 2026-11-25]. The model tests do not depend on the vector.

```sh
cd contracts
forge test --evm-version osaka --match-contract PolicyFuzz                      # 256 runs each, seconds
FOUNDRY_FUZZ_RUNS=10000 forge test --evm-version osaka --match-contract PolicyFuzz   # about six minutes
```

**That they bite.** Seventeen rules were broken in the source one at a time
(the payee's upper bits not checked; the per-operation sum replaced by a
per-call check; a token budget and the value cap each off by one; the zero
selector allowed with a body; gas not charged to the budget; the payee list
not held for x402; the epoch not moved at uninstall; a Safe gas refund
allowed; and at install: a function outside the four on a limited token,
a payee twice, Permit2, a token twice; and in `x402Reclaim`: before
`validBefore`, of a settled authorization, returning nothing, leaving the
record). Every one is found at 256 runs.
Two were missed by the first form of the generator (a budget off by one,
the payee list for x402), which is why it now aims at a budget's last unit
and gives the listed token an x402 domain.

**Held by tests, not by the fuzz**
([#285](https://github.com/postcryptum-research/agent-keys/issues/285)).
`contracts/test/JudgeRules.t.sol` holds four rules of the shape judges
that no test held, two of them with a judge that answers what `SafeShapes`
never does: a call with the batch role is reached by a wallet's DELEGATECALL
only; a batch's leg is never a DELEGATECALL; the leg after a nonce
assertion is a wallet transaction; a judge is neither the account nor the
policy. Each rule was removed from the source alone on 2026-12-01, and its
test failed and no other (the last rule has two, the account and the
policy) [V]. `contracts/test/NativeFaceCoverage.t.sol`
holds the native face (#261) on the paths a review tried: value and a face
transfer in one batch, two transfers, an approval and its withdrawal, x402,
a Safe's transfer, a Safe's batch with value, and the budget across
operations with a reclaim, which returns the face's budget and the native
one (below). Each books the amount once at the native cap and has one unit
of the face more refused. A last test records that the face's decimals are the owner's word:
a six-decimal token named with 18 counts 10^12 times too little against the
native limits, while its own limit holds. With the face's charge removed
from validation, all eight fail [V 2026-12-01].

A reclaim of a payment in the face returns the native part too (AK8-11 of
the eighth audit, #566): to the native count while it is in the period the
payment was registered in, to the native total always, each giving back at
most what it holds. `NativeFaceCoverage.t.sol` holds it without a period
(the finding's sequence of ten rounds, the gas that does not return, and
`testFuzz_face_reclaimsReturnWhatTheyCharged`, where a seed orders
payments, native value and reclaims and a count kept beside the policy
says what both budgets hold after each step), and `Totals.t.sol` under a
period and a total (the two rules, twelve rounds against the native total,
a token that is not the face, a registration of an earlier installation,
and the return that stops at zero). Each rule was broken in
`PolicyRecords._refund` once, alone, on 2026-12-24 (UTC), and tests failed
each time [V]:

| The rule, broken | The tests that failed |
|---|---|
| nothing native returns | seven, the fuzz test among them |
| the native count is held to the token's period marker, not its own | `test_aReclaimAtTheFaceReturnsTheNativeBudgetAndItsTotal` |
| any token's reclaim returns native | `test_aReclaimOfATokenThatIsNotTheFaceReturnsNothingNative` |
| the native count's return can revert | `test_theReturnToTheNativeCountAndItsTotalStopsAtZero` |
| the native total's return can revert | the same |
| the native total returns only within the period | `test_aReclaimAtTheFaceReturnsTheNativeBudgetAndItsTotal` |
| the amount is not scaled to native units | seven, the fuzz test among them |

**What they do not cover.**

- The model covers the account's own calls and batches; Safe, MultiSend and
  x402 are held by the differential tests only, that is, against the
  deployed instance and not against an independent statement of the rules.
- `x402Reclaim` runs against a stand-in for the token that answers the one
  question it asks (was the nonce used); no real token is involved.
- **Contracts that are not ours are taken to be correct:** Kernel, the
  EntryPoint, Safe, MultiSend and Solady's P-256 verifier. The fuzzing
  holds this project's own code to its rules and does not look for errors
  in theirs; the policy is driven without them. The existing tests run
  the whole path through them end to end, on examples.
- A generator finds what it can reach. These reach the limits by aiming at
  them; a rule nobody aimed at may go unvisited.

### No open payee list at install (#514)

`PolicyInstall` refuses a token without a payee list beside a `transfer`
or `transferFrom` of it on the allow-list, or with x402 in it (a domain
separator), in every install form; a token without a list where the agent
names no recipient, `"none"`, installs. `test_payees_anOpenListIsRefusedAtInstall`
(`AgentPermission.t.sol`) holds the five cases in the seven- and ten-word
forms, and the differential tests above hold the difference from the
deployed instance, which installs the open form, as the only one: a
mandate the instance installs and the source refuses must hold an open
list (`openListOf` decodes it). Since every token the agent transfers or
pays x402 in now has a list, the test mandates give them one
(`contracts/test/PayeesFor.sol`); a venue's token in `TradingFuzz.t.sol`
is paid to nobody, its transfers off the allow-list and refused, so what
leaves in a period is the venue's fills. The CLI's test of a mandate
installed open puts the instances' install code of 2026-12-18 at the
policy's install address for that one install
(`policyInstallBefore514Code` in the fixtures). Each rule was broken once,
alone, on 2026-12-19 (UTC), and tests failed each time [V]:

| The rule, broken | Where | Caught by |
|---|---|---|
| a `transfer` or `transferFrom` of a token without a list installed | `PolicyInstall.sol`, `onInstall` | `test_payees_anOpenListIsRefusedAtInstall`, `testFuzz_differential_mandatesFromTheSeed`, `test_probe_headWordCannotDropTheLists` |
| x402 in a token without a list installed | `PolicyInstall.sol`, `onInstall` | `test_payees_anOpenListIsRefusedAtInstall`, `testFuzz_differential_mandatesFromTheSeed` |

The phone's review against the policy's install now refuses more than the
policy for one reason only, as before #514
([below](#the-phones-review-against-the-policys-install)).

### A token id's payee list (#514)

An ERC-6909 id is paid to a list or to nobody, as a token is: its list is
a `TokenPayees` entry under the id's `idAsset`, `AgentPolicy._chargeId`
holds the receiver of `transfer` and `transferFrom` and the spender of
`approve` to it, and `PolicyInstall` refuses an id without one on a
contract whose `transfer` or `transferFrom` the allow-list names
(`_idsListed`), and installs the ids before the lists. The contracts'
tests are `test_ids_aPayeeListBindsTheReceiverAndTheSpender` and
`test_ids_anOpenIdIsRefusedAtInstall` (`AgentPermission.t.sol`); the test
mandates that transfer an id give it a list (`PayeesFor.withIds`). The
CLI's are `an_id_is_paid_to_a_list_or_to_nobody` (local chain) and
`limits_per_token_id_follow_the_policys_rules`; the phone's,
`mobile/owner-core/tests/id_payees.rs`. The review against the install
(below) draws id lists too, and probes each id's list on chain. Each rule
was broken once, alone, on 2026-12-19 (UTC), and a test failed each time
[V]:

| The rule, broken | Where | Caught by |
|---|---|---|
| an id's list not held at `transfer`, `transferFrom`, `approve` | `AgentPolicy.sol`, `_chargeId` | `test_ids_aPayeeListBindsTheReceiverAndTheSpender` |
| the receiver's word read with bits above its 160 | `AgentPolicy.sol`, `_chargeId` | `test_ids_aPayeeListBindsTheReceiverAndTheSpender` |
| an id without a list installed beside its contract's transfer | `PolicyInstall.sol`, `onInstall` | `test_ids_anOpenIdIsRefusedAtInstall` |
| the ids installed after the lists | `PolicyInstall.sol`, `onInstall` | `test_ids_*`, the id tests of `Totals.t.sol` and `CarryOver.t.sol` |
| the phone shows an id without a list beside its contract's transfer | `owner-core/src/review.rs` | `an_id_without_a_list_beside_its_contracts_transfer_is_refused` |
| the phone takes an id's list to a module not known to take it | `owner-core/src/review.rs` | `an_id_list_needs_a_policy_that_takes_it` |
| the phone reads a list for an id without a limit | `owner-core/src/review.rs` | `a_list_for_an_id_without_a_limit_is_refused` |
| the CLI takes an id without `payees` | `agent.rs` | `limits_per_token_id_follow_the_policys_rules` |
| the CLI takes `"none"` beside a transfer of the id's contract | `agent.rs` | `limits_per_token_id_follow_the_policys_rules` |
| the CLI leaves an id's list out of the install | `agent.rs` | `limits_per_token_id_follow_the_policys_rules` |
| `permission show` names no id installed open, from the chain | `chain.rs` | `an_id_is_paid_to_a_list_or_to_nobody` |
| `permission show --installed` names none, from the install | `chain.rs` | `an_id_is_paid_to_a_list_or_to_nobody` |

### A ceiling on the price per gas (#514)

The twenty-two-word form carries `maxFeePerGas`; validation refuses an
operation offering more (`_pastTheCeiling`), and install refuses a ceiling
of 0 or past 64 bits, writes it at every install (0 in the shorter
forms), and refuses a first word that names no form. The contracts' tests
are `test_gas_*` (`GasPaymaster.t.sol`, through a Kernel account and the
EntryPoint); the CLI's, `a_mandate_holds_a_ceiling_on_the_price_per_gas`;
the phone's, `mobile/owner-core/tests/gas.rs`. The review against the
install (below) puts one mandate in four in the twenty-two-word form,
from a seed of its own, the ceiling now and then 0 or past 64 bits, and
probes `maxFeePerGas` on chain. Each rule was broken once, alone, on
2026-12-20 (UTC), and a test failed each time [V]:

| The rule, broken | Where | Caught by |
|---|---|---|
| a price above the ceiling taken | `AgentPolicy.sol`, `_pastTheCeiling` | `test_gas_aPriceAboveTheCeilingIsRefused` |
| a ceiling of 0 installed | `PolicyInstall.sol`, `_installGas` | `test_gas_installRules` |
| an earlier installation's ceiling kept by a shorter form | `PolicyInstall.sol`, `onInstall` | `test_gas_installRules` |
| the twenty-one-word form installed without a total | `PolicyInstall.sol`, `_installTotals` | `test_refusesTheFormWithoutATotal` |
| a first word that names no form read on | `PolicyInstall.sol`, `onInstall` | `test_gas_aHeadOfNoFormIsRefused` (the data then reverts on a slice past its end, not with `InvalidConfig`) |
| the phone takes a ceiling to a module not known to hold one | `owner-core/src/review.rs` | `the_ceiling_is_shown_and_goes_to_a_policy_that_holds_it` |
| the phone reads a ceiling of 0 | `owner-core/src/review.rs` | `what_the_policy_refuses_in_the_form_the_review_refuses` |
| the phone shows no ceiling row | `owner-core/src/review.rs` | `the_ceiling_is_shown_and_goes_to_a_policy_that_holds_it` |
| the CLI proposes no ceiling | `chain.rs` | `a_mandate_holds_a_ceiling_on_the_price_per_gas` |
| the CLI takes an unborn account without a stated ceiling | `chain.rs` | `a_mandate_holds_a_ceiling_on_the_price_per_gas` |
| the agent's operation offers above the ceiling | `chain.rs` | `a_mandate_holds_a_ceiling_on_the_price_per_gas` |
| `permission show` names no proposed ceiling | `chain.rs` | `a_mandate_holds_a_ceiling_on_the_price_per_gas` |
| the CLI takes a ceiling of 0 in the config | `agent.rs` | `a_mandate_holds_a_ceiling_on_the_price_per_gas` |

### The paymasters a mandate names (#514)

The twenty-three-word form names one to four paymasters; validation refuses
an operation through any other (`_billedByAPaymaster`), and charges one that
bills a token the operation's most cost at the mandate's price, to the
token's cap, budget and total. The contracts' tests are `test_paymaster_*`
and `testFuzz_paymaster_whoPaysIsWhatTheEntryPointReads`
(`GasPaymaster.t.sol`): a sponsor (`WhitelistPaymaster`) and a token
paymaster (`TokenPaymasterStandIn`, which takes its bill in validation at
one unit per gwei) through the EntryPoint, the bill the policy counts equal
to what the stand-in takes, rounded up alike. The mandates of the other
tests name none, so their operations through a paymaster are refused now:
the fuzz models say so, and the differential against the deployed
instance, which takes any paymaster, sends none. The CLI's are
`a_token_paymaster_takes_the_gas_in_its_token` and `sponsored_and_bundled`;
the phone's, `mobile/owner-core/tests/paymasters.rs`. The review against
the install (below) names paymasters in one twenty-two-word mandate in
three, from a pool with the account, zero and a token without a limit, and
probes each on chain. Each rule was broken once, alone, on 2026-12-20
(UTC), and a test failed each time [V]:

| The rule, broken | Where | Caught by |
|---|---|---|
| a paymaster the mandate does not name taken | `AgentPolicy.sol`, `_billedByAPaymaster` | `test_paymaster_aSponsorBillsNothing`, `testFuzz_paymaster_whoPaysIsWhatTheEntryPointReads`, `test_gas_aPaymasterField*`, `testFuzz_gas_whoPaysIsWhatTheEntryPointReads` |
| a field shorter than its 52 fixed bytes taken for a named one | `AgentPolicy.sol`, `_billedByAPaymaster` | `test_paymaster_aCutFieldOfANamedOneIsRefused` |
| the bill not charged | `AgentPolicy.sol`, `_billedByAPaymaster` | `test_paymaster_aTokenPaymastersBillIsChargedToItsToken` |
| the bill past the token's cap per operation taken | `AgentPolicy.sol`, `_billedByAPaymaster` | `test_paymaster_aTokenPaymastersBillIsChargedToItsToken` |
| the paymaster's two gas limits left out of the cost | `AgentPolicy.sol`, `_billedByAPaymaster` | `test_paymaster_aTokenPaymastersBillIsChargedToItsToken` |
| the bill rounded down | `AgentPolicy.sol`, `_billedByAPaymaster` | `test_paymaster_aTokenPaymastersBillIsChargedToItsToken` |
| a paymaster off its token's payee list installed | `PolicyInstall.sol`, `_installPaymaster` | `test_paymaster_installRules` |
| a token without a limit billed | `PolicyInstall.sol`, `_installPaymaster` | `test_paymaster_installRules` |
| the account named | `PolicyInstall.sol`, `_installPaymaster` | `test_paymaster_installRules` |
| a price without a token installed | `PolicyInstall.sol`, `_installPaymaster` | `test_paymaster_installRules` |
| a paymaster named twice | `PolicyInstall.sol`, `_installPaymaster` | `test_paymaster_installRules` |
| more than four installed | `PolicyInstall.sol`, `_installPaymasters` | `test_paymaster_installRules` |
| the phone reads a paymaster off its token's list | `owner-core/src/review.rs` | `what_the_policy_refuses_the_review_refuses` |
| the phone reads the account as a paymaster | `owner-core/src/review.rs` | `what_the_policy_refuses_the_review_refuses` |
| the phone reads a price without a token | `owner-core/src/review.rs` | `what_the_policy_refuses_the_review_refuses` |
| the phone says nothing where none is named | `owner-core/src/review.rs` | `none_named_reads_as_the_account_paying` |
| the CLI signs an agent's operation through a paymaster not named | `chain.rs` | `a_token_paymaster_takes_the_gas_in_its_token` |
| the CLI leaves the paymasters out of the install | `chain.rs` | `a_token_paymaster_takes_the_gas_in_its_token` |
| `permission show` reads no paymaster back | `chain.rs` | `a_token_paymaster_takes_the_gas_in_its_token` |

What a paymaster takes goes through the account's allowance to it, which no
validation sees (#561). Two contract tests hold the fact, with a paymaster
that takes what it likes (`TakingPaymaster`):
`test_paymaster_theAllowanceBoundsWhatItTakesNotTheCharge` (past the cap
per operation and the budget, with an operation and without one, and never
past the allowance) and
`test_paymaster_aSponsorTakesWhatAnAllowanceLetsIt`. The rules that keep the
allowance at one budget are the CLI's
(`a_paymasters_allowance_comes_and_goes_with_its_mandate`) and the phone's
(`an_allowance_to_a_paymaster_is_one_budget_of_what_it_bills`). Each was
broken once, alone, on 2026-12-23 (UTC), and its test failed each time [V]:

| The rule, broken | Where |
|---|---|
| no allowance given with the mandate | `chain.rs`, `allowance_targets` |
| a sponsor keeps the allowance it held | `chain.rs`, `mandate_allowances` |
| the old mandate's paymaster keeps its allowance | `chain.rs`, `stale_allowances` |
| the old mandate's sponsor is not looked at | `chain.rs`, `paymasters_of` |
| the phone takes an allowance above the budget | `owner-core/src/review.rs` |
| the phone takes an allowance to a sponsor | `owner-core/src/review.rs` |
| the phone takes an allowance of a token the paymaster does not bill | `owner-core/src/review.rs` |

Taking the allowance back rests on reading the transaction that installed
the mandate, where its paymasters are named and nowhere else on chain. A
removal that cannot read it is refused (AK8-07 of the eighth audit, #566),
and the same test holds that, through a node that does not serve the
transaction and one that serves no earlier state. Each was broken once,
alone, on 2026-12-24 (UTC), and the test failed each time [V]:

| The rule, broken | Where |
|---|---|
| a removal goes on where the install is not read | `chain.rs`, `paymasters_of` |
| `--from-block` is not passed to the search for the install | `chain.rs`, `paymasters_of` |

An account created with its first mandate holds no allowance to a
paymaster it names: a creation cannot give one, and the CLI says which are
owed (AK8-13 of the eighth audit, #566; `docs/AGENT_CONFIG.md`, "The gas").
`an_account_created_with_its_mandate_is_told_the_allowances_it_lacks`
holds what is said and where, and that `health` asks only where the
mandate is on chain as the config says: a revoked mandate's allowances are
to be none. Each was broken once, alone, on 2026-12-24 (UTC), and the test
failed each time [V]:

| The rule, broken | Where |
|---|---|
| the agent's operation that creates the account says nothing | `chain.rs`, the first operation's `initCode` |
| `account create` says nothing | `chain.rs`, `create` |
| `account init-data` says nothing | `main.rs` |
| `health` has a note for an allowance of zero, not a finding | `recovery.rs`, `health_text` |
| an allowance the account holds is said to be owed | `chain.rs`, `allowances_owed` |
| `health` asks for the allowances of a mandate that is not on chain | `recovery.rs`, `health_text` |

The phone's refusal of paymasters for a module not known to take them was
found unreachable by its break (a list goes with a ceiling, which that
module's check refuses first) and was removed.

A recovery key's delay under one day is for a rehearsal (AK8-17 of the
eighth audit, #566), and the validator holds that itself (#588): its least
delay is fixed when an instance is deployed, one day, or ten minutes on an
instance deployed for a test network. The deploy script says which and
records the instance's answer; the CLI asks the instance for its least
before an install, and off the test networks holds one day itself; the
phone shows a delay under one day in a bold row of its own.
`test_theLeastDelayIsFixedAtDeployment` (`TimelockedRecovery.t.sol`) holds
the contract's rule,
`test_theLeastRecoveryDelayIsTenMinutesOnTheTestNetworksOnly`
(`DeployScript.t.sol`) the script's and
`test_theRecordedLeastRecoveryDelayIsTheScripts`
(`DeploymentsRecord.t.sol`) the record's.
`a_recovery_delay_under_one_day_is_for_test_networks` (`anvil_cli.rs`) runs
both commands on three local chains: the test chain with the instance of
ten minutes, the test chain with the instance of one day, and a chain that
answers an id of no test network with the instance of ten minutes.
`a_delay_under_one_day_gets_a_row_of_its_own`
(`owner-core/tests/recovery_delay.rs`) holds the row. Each was broken once,
alone, on 2026-12-24 (UTC), and its test failed each time [V]:

| The rule, broken | Where |
|---|---|
| the constructor reads its argument the other way round | `TimelockedP256RecoveryValidator.sol`, the constructor |
| ten minutes whatever the argument | `TimelockedP256RecoveryValidator.sol`, the constructor |
| the script says a rehearsal on every chain | `Deploy.s.sol`, `timelockedRecoveryCode` |
| Ethereum counts as a test network | `Deploy.s.sol`, `isTestNetwork` |
| BNB Smart Chain testnet does not count as one | `Deploy.s.sol`, `isTestNetwork` |
| a file records one day on a test network | `deployments/84532.json` |
| a file records a least delay of 700 seconds | `deployments/84532.json`; the phone core's build stops (`build.rs`) |
| the phone core does not know the record's key | `owner-core/src/facts.rs`, `NOT_FACTS` |
| the instance's least is not asked | `recovery.rs`, `delay_taken` |
| off the test networks the CLI holds no day of its own | `recovery.rs`, `delay_taken` |
| a second under the least is taken | `recovery.rs`, `delay_taken` |
| the least itself is refused | `recovery.rs`, `delay_taken` |
| `owner replace-recovery` does not ask | `chain.rs`, `replace_recovery` |
| `owner add-recovery` does not ask | `chain.rs`, `add_recovery` |
| the phone has no row for a short delay | `owner-core/src/review.rs` |
| on the phone one day counts as short | `owner-core/src/review.rs` |
| the phone's row is plain, not bold | `owner-core/src/review.rs` |

A short delay that is installed already is `health`'s to name (#584): off
the test networks its line needs the owner.
`health_names_a_short_recovery_delay_where_the_chain_is_no_test_network`
(`anvil_cli.rs`) installs ten minutes, a second under a day and a day on
the local test chain, and reads each again after the chain is given
Ethereum's id (`anvil_setChainId`), since neither the CLI nor an instance
of one day installs a short delay there. Broken once each, alone, on
2026-12-24 (UTC), and the test failed each time [V]:

| The rule, broken | Where |
|---|---|
| `health` says nothing of a short delay | `recovery.rs`, `short_where_value_is` |
| the line is given on a test network too | `recovery.rs`, `short_where_value_is` |
| one day counts as short | `recovery.rs`, `short_where_value_is` |
| the line is a note, and the exit code stays 0 | `recovery.rs`, `health_text` |

The baseline a rotation is compared with may not be the one installed in
two cases: this phone signed more than once under the id, or the
installation the rotation names is not on this phone's record (#586, after
AK8-03). In both the last row names the bold row that says why, and does not
say that nothing loosens. `another_installation_than_the_one_carried_is_marked`
(`rotation.rs`) holds the second case. Broken once, alone, on 2026-12-24
(UTC), and the test failed [V]:

| The rule, broken | Where |
|---|---|
| the unrecorded installation leaves the baseline certain | `review.rs`, the `None` arm under the named installation |
| the last row names the wrong reason | `review.rs`, `compare_installed` |

### The policy in parts: the views behind the fallback (#251)

The second step of the division moves the policy's twenty-two views into
`PolicyViews` and `setGuardian` and `pause` into `PolicyInstall`, both
reached through `AgentPolicy`'s fallback by DELEGATECALL, and deploys
`PolicyInstall` on its own. `PolicyFuzzViews` (`PolicyFuzz.t.sol`) runs the
four differential tests above against the policy as commit
`39b936962895995936d4bf9e7963c3692041c213` (#531) builds it, which answered
every view itself: its creation code is
`contracts/test/vectors/agent-policy-39b936962895995936d4bf9e7963c3692041c213-initcode.hex`,
built with `contracts/foundry.toml` and deployed in the test with the same
`SafeNonceAssert`, so that it creates its own install code. Both get the
twelve-word mandate, with a `SafeShapes` pinned, and every operation; after
each, every view is asked of both by STATICCALL with the same arguments
(the carry views at the installation now, refused, and at the one before,
answered) and the answers compared byte for byte, the memory each
comparison takes let go after it: kept for a whole run, it ran a long seed
out of gas (CI run 50544367633), which
`test_differential_aLongSeedStaysWithinMemory` replays. Validation's code
did not move, so the decisions agree as well. The unit tests are in
`contracts/test/PolicyParts.t.sol` (`test_parts_*`, `testFuzz_parts_*`) and
`DeployScript.t.sol` (`test_thePolicyIsDeployedAfterItsPartsAtTheirAddresses`);
the phone's names for the parts in `mobile/owner-core/tests/policy_parts.rs`.
Each rule was broken once, alone, on 2026-12-20 (UTC), and a test failed
each time [V]:

| The rule, broken | Where | Caught by |
|---|---|---|
| a selector neither the policy nor its table knows answered, with nothing | `AgentPolicy.sol`, the fallback | `testFuzz_parts_anUnknownSelectorReverts`, `test_parts_shortCalldataAndValueRevert`, `testFuzz_parts_theFallbackReachesItsPartsOnly` |
| such a selector run in the caller's code by DELEGATECALL | `AgentPolicy.sol`, the fallback | `testFuzz_parts_theFallbackReachesItsPartsOnly`, `testFuzz_parts_anUnknownSelectorReverts` |
| a view left out of the table (`guardian`) | `AgentPolicy.sol`, `_isView` | `PolicyFuzzViews`' `testFuzz_differential_sourceAgainstTheDeployedInstance`, `test_parts_theInstallsTwoFunctionsWriteThePolicysStorage` |
| a part's code hash not checked at construction | `AgentPolicy.sol`, the constructor | `test_parts_aPartWithOtherCodeIsRefused` |
| a part without code taken where the hash pinned is an empty address's | `AgentPolicy.sol`, the constructor | `test_parts_aPartWithOtherCodeIsRefused` |
| a view that writes (`usedIds`) | `PolicyViews.sol` | `test_parts_theViewsWriteNothingAndNeitherPartCanGo`, `test_parts_aViewAnswersInACallAndInAStaticCall` |
| the install code run by CALL, on its own storage, not by DELEGATECALL | `AgentPolicy.sol`, `onInstall` | every test's `setUp` of `PolicyParts.t.sol`: the install itself fails (`UnknownEntryPoint`, the policy taken for the account) |
| validation reading a registration through the policy's own fallback | `AgentPolicy.sol`, `checkSignaturePolicy` | `testFuzz_parts_validationReachesNoPart` (since the third step `testFuzz_parts_validationReachesTheRecordsOnly`) |
| the policy deployed before its views | `Deploy.s.sol`, `deployPolicyAndParts` | `test_thePolicyIsDeployedAfterItsPartsAtTheirAddresses` (its CREATE2 fails) |
| the deployment pinning another part's code hash for `PolicyInstall` | `Deploy.s.sol`, `policyCreationCode` | `test_thePolicyIsDeployedAfterItsPartsAtTheirAddresses` |

The breaks are in `scripts/kontrol-break.py`'s form, a text replacement
each, made in place by a script and put back before the next.
The proofs of `BudgetProof.t.sol`, `VenueCallProof.t.sol`,
`PayeeProof.t.sol` and `NativeFaceProof.t.sol` (below) build the policy from its parts as the tests
do, with `contracts/test/PolicyParts.sol`, which `kontrol.yml` now copies
beside them. The budget and venue proofs read their four counters by their
storage slots (`PolicySlots`, in the same file), not through the policy:
through it each read is the fallback's DELEGATECALL into `PolicyViews` with
its answer copied back, which the prover runs too. `PolicyFuzzTotals`
holds each reader equal to its view after every operation, and a reader
pointed at the wrong word of a slot is caught there [V 2026-12-20]. The
code they prove did not move, and each of `kontrol-break.py`'s
twenty-five breaks still finds its code once in the changed source [V
`kontrol-break.py` on a copy, 2026-12-20]. Since the harness pins each
part's code hash from the part it built, a break of `PolicyInstall` still
constructs the policy and is still proved against.

**The bite that ran out of time.** `token-total-passed` (its proof
`check_total_token_twoPeriods`) is the longest bite: on the head of #531
it took 57 min 48 s of the job's hour (run 50525661545), and on the first
run of this change it ran past the hour and was cancelled (run
50544367639). Run again locally, with the same image, `kontrol build`
then `kontrol prove` with one worker, the three side by side
[V 2026-12-20]:

| The policy | Its counters read | Nodes | `kontrol prove` |
|---|---|---|---|
| as commit `39b936962895995936d4bf9e7963c3692041c213` builds it | by its own views | 300 | 25 min 31 s |
| in parts, as first pushed | through the fallback | 354 | 28 min 9 s |
| in parts | by their slots | 291 | 28 min 0 s |

Each `kontrol build` took 1 min 53 s, and each proof failed with one
failing node, a counterexample, as the bite requires.

The policy in parts costs this bite about a tenth more time, the reads
aside [I: the parts' code beside the policy in the state the prover
carries]; the slot reads spare it 63 nodes and no time. On CI's runner,
where it took 57 min 48 s before, a tenth more runs past the hour, so
`kontrol.yml` gives the bites two. The proofs themselves pass: the three
that read counters (`check_total_token_twoPeriods`,
`check_tokenTransfer_oneOp`, `check_venueCall_priced`) passed with the slot
reads in 29 min 35 s of `kontrol prove` with three workers, while two
bites ran beside them.

### The policy in parts: x402 and orders by DELEGATECALL (#251)

The third step of the division moves the registration of x402
authorizations and of a venue's orders or calls, and the reclaim of an
authorization, into `PolicyRecords`, which validation runs by DELEGATECALL
for a leg that calls the policy's `x402Authorize` or `orderRegister`, and
the fallback runs for `x402Reclaim`. The charges and the operation's notes
both sides make come from one definition, `PolicyLedger`. Three
differentials run the source against the policy as commit
`8a611f58662767b34697f1e6ab0829e7a34f6e84` (#534) builds it, which did all
of this in its own code: `PolicyFuzzRecords` (the four differential tests
above, x402 registrations and reclaims among transfers, Safe transactions
and batches, every view compared, the memory of each comparison let go
after it as in `PolicyFuzzViews`), `PolicyFuzzTotalsRecords` (the totals
model with periods, x402 registrations and reclaims) and
`TradingFuzzRecords` (the trading model, CoW orders). The base build is
made in the test from its three creation codes,
`contracts/test/vectors/{agent-policy,policy-install,policy-views}-8a611f58662767b34697f1e6ab0829e7a34f6e84-initcode.hex`,
built with `contracts/foundry.toml`; each operation is given to it with its
own address where the source's stands. The unit tests are in
`contracts/test/PolicyParts.t.sol` (`test_parts_*`, `testFuzz_parts_*`),
`Trading.t.sol` (`test_order_registeredThroughTheRecordsPart`) and
`DeployScript.t.sol`; every test that registers an x402 authorization or
an order or call at a venue (CoW, 1inch, Seaport, Gateway, the swap and
rules decoders, the recipes) now goes through the seam. Each rule that
crosses it was broken once, alone, on 2026-12-20 (UTC), and the suite run
whole; some of the tests that failed, and how many distinct ones [V]:

| The rule, broken | Where | Caught by |
|---|---|---|
| an x402 registration held to the cap per operation alone, not summed with the operation's transfers | `PolicyRecords.sol`, `registerX402` | `PolicyFuzzRecords`' `testFuzz_differential_sourceAgainstTheDeployedInstance`, `PolicyFuzzTotalsRecords`' `testFuzz_totals_x402AndReclaims`, `test_tokenCapPerOperation_x402RegistrationsAddUp`, `test_face_anX402Payment`, `test_senderStorage_transientTotalOfAnX402Registration` (6 tests) |
| an order charged to the token's budget alone, not to what the period has counted | `PolicyRecords.sol`, `registerOrder` | `TradingFuzzRecords`' and `TradingFuzzModel`'s `testFuzz_trading_*`, `test_order_budgetHolds`, `test_oneInch_bothVenuesShareTheBudget`, `test_anOrderIsChargedToTheTotal`, `test_poolRules_heldToTheCapAndTheBudget` (19 tests) |
| an x402 charge recorded as of no period, so that its reclaim gives it back to whichever period counts | `PolicyRecords.sol`, `_recordX402` | `PolicyFuzzTotalsRecords`' and `PolicyFuzzTotals`' `testFuzz_totals_x402AndReclaims`, `test_anX402ReclaimReturnsToTheTotal`, `test_theReturnToATotalStopsAtZero` (3 tests) |
| a paused venue's order registered | `PolicyRecords.sol`, `_askDecoder` | `test_order_aPausedVenueIsRefusedUntilThePauseIsLifted`, `test_order_theGuardianNeverLiftsTheOwnersPause` (2 tests) |
| the records part run by CALL, on its own storage, not by DELEGATECALL | `AgentPolicy.sol`, `_register` | `testFuzz_parts_validationReachesTheRecordsOnly`, `test_parts_anX402RegistrationRunsInTheRecordsPart`, the three differentials, every x402 and venue test (101 tests) |
| the records part's answer not read: every registration taken | `AgentPolicy.sol`, `_register` | the three differentials, `test_oneInch_refusals`, `test_gateway_refusals`, `test_anX402RegistrationIsChargedToTheTotal` (36 tests) |
| the call a decoder judged noted where the policy does not read it | `PolicyRecords.sol`, `registerOrder` | `test_call_aRegistrationWithoutItsCallIsRefused`, `test_call_theJudgedCallIsMadeAndNoOther`, `test_gateway_aDepositIsExactlyTheJudgedCall`, `test_poolRules_heldToTheCapAndTheBudget` (27 tests) |
| an order's "not before" noted where the policy does not read it | `PolicyRecords.sol`, `registerOrder` | `TradingFuzzRecords`' and `TradingFuzzModel`'s `testFuzz_trading_*`, `test_order_notRegisteredEarlierThanItsLifetime`, `test_call_aDecodersNotBeforeHolds` (7 tests) |
| `registerX402` reachable through the fallback | `AgentPolicy.sol`, the fallback | `test_parts_theRecordsAloneChangeNothingOfAnAccount` |
| `x402Reclaim` sent to `PolicyViews` | `AgentPolicy.sol`, the fallback | `test_parts_aReclaimRunsInTheRecordsThroughTheFallback`, `PolicyFuzzRecords`' `testFuzz_differential_sourceAgainstTheDeployedInstance`, `test_x402_reclaimReturnsBudgetOfExpiredUnused` (10 tests) |
| the records part's code hash not checked at construction | `AgentPolicy.sol`, the constructor | `test_parts_aPartWithOtherCodeIsRefused` |
| the deployment pinning another part's code hash for `PolicyRecords` | `Deploy.s.sol`, `policyCreationCode` | `test_thePolicyIsDeployedAfterItsPartsAtTheirAddresses` |
| the policy deployed before its records part | `Deploy.s.sol`, `deployPolicyAndParts` | `test_thePolicyIsDeployedAfterItsPartsAtTheirAddresses` (its CREATE2 fails) |
| the token a reclaim asks called by CALL (its interface without `view`); run on `PolicyPartsTest` alone | `PolicyRecords.sol`, `IERC3009State` | `test_parts_theViewsWriteNothingAndNeitherPartCanGo` |

The breaks are text replacements, made in place by a script and put back
before the next. The Kontrol breaks that moved with the code
(`token-sum-per-operation`, `token-total-passed` and
`token-total-booked-short` into `PolicyLedger.sol`,
`venue-call-price-capped` into `PolicyRecords.sol`'s `registerOrder`) name
their file in `scripts/kontrol-break.py`, and each of the twenty-five still
finds its code once [V `kontrol-break.py` on a copy, 2026-12-20]. The venue
proofs of `VenueCallProof.t.sol` now register through the DELEGATECALL;
how long the proofs and the bites take with it is CI's run of
`kontrol.yml` on this change, not measured here.

### Carried counts at a rotation (#287)

`contracts/test/CarryOver.t.sol` drives the eighteen-word install form at
the policy's own interface, as the model above does: a predecessor
installed, spent in a period and uninstalled, and a new installation that
names it, on another policy or on the same one under the same id.
Twenty-two tests:

- **What is carried:** the native, token and id counts and the window they
  count for, to the wei of the remainder, and a later window starts every
  budget afresh as without a carry; one budget over the mandate's life
  carries too; a count above the new budget is cut to it, the native one
  and a token's and an id's alike.
- **What is not:** under another period every count starts afresh; under
  another native face the native count does, and the token and id counts
  go on.
- **Refusals:** a predecessor still installed; an installation that is not
  the id's last, or whose id is installed again; another account's
  installation; a predecessor that is not the pinned code, or has none; a
  predecessor's address or epoch word out of its width; an answer that is
  not a policy's: one word, six words (which `abi.decode` alone would take),
  a revert, and a revert whose data has an answer's length; a window no
  operation could reach under the period (#301: the last reachable one
  installs and accepts, the one after it is refused), and one that starts
  at or after the mandate's own end (the one before it installs and
  accepts). The views answer for
  ended installations only.
- **The property**, whatever a predecessor answers:
  `testFuzz_aCarryNeverAcceptsWhatAPlainInstallRefuses` gives two accounts
  the same mandate, one plainly and one with a predecessor answering the
  fuzzed counts and windows, under the same period or another, then eight
  operations of the three kinds about the limits. The plain account is
  given the operations the carrying one accepted, so their histories stay
  the same, and must accept each (an answer the install refuses accepts
  nothing). `testFuzz_aCarryWithRoomStillAccepts` holds the other side
  (#301): a carry whose window is no later than the current one and whose
  count leaves room still accepts a transfer within the room.

**Each rule broken alone** (house rule 2), by hand on 2026-12-01, and the
tests that failed (the last three rows are the review's of #296, which no
test caught before its three tests) [V `forge test --match-contract CarryOverTest` with each
break applied to a copy, then the sources restored]:

| Break | Tests that fail |
|---|---|
| the predecessor's answer ignored (no carry written) | six, among them `test_carriesTheCountsToAnotherPolicy` (`0 != 600000000000000000`) |
| the new id asked in place of the predecessor's | nine, among them `test_readsThePredecessorsIdNotTheNewOne` (`200000000000000000 != 600000000000000000`: the new id's own ended installation was read) |
| `spentBefore` without its "not installed again" check | `test_refusesAnInstallationThatIsNotTheLast` |
| `spentBefore` without its epoch check | three, among them `test_refusesAnInstallationThatIsNotTheLast` and `test_refusesAnotherAccountsInstallation` |
| a token's or an id's carried count not cut to the new budget | `test_cutsTokenAndIdCountsToTheNewBudgets` (`60000000 != 50000000`) |
| `_ask` without its length check | `test_refusesAnAnswerLongerThanAsked` |
| `_ask` without its check of the call's success | `test_refusesARevertThatHasAnAnswersLength` |
| `_carryOver` without its check that the carried window is reachable (#301) | `test_refusesAWindowNoOperationCanReach` |
| `_carryOver` without its check against the mandate's end, or with it one window late (`>`) | `test_refusesAWindowAfterTheMandatesEnd` |

The last two are the two halves of "the predecessor has ended". Naming
the epoch now in force is refused by the epoch check alone, so
`test_refusesAPredecessorStillInstalled` passes with either half removed;
the half that sees a reinstall is the `validUntil` check. The Kontrol
proofs `check_carried_token` and `check_carried_native` state the same
property with symbolic counts (the proof section below); their breaks,
run as `forge` fuzz tests of the two statements on 2026-12-01, each failed
its own statement and left the other passing [V]. Under Kontrol (the
pinned image, on a workstation, 2026-12-01) both proofs pass, and with its
break applied each fails at its assertion, with the counterexamples
`carried = 150` (token) and `carried = 1` (native) [V]. A first form of the
harness created the stand-in predecessor with the symbolic counts as
constructor arguments; KEVM then ended the creation with
`EVMC_BAD_JUMP_DESTINATION` on every path, so both proofs and both breaks
failed without saying anything of the carry. The stand-in is now created
without arguments and given its counts by a call.

**Not covered here:** the enable mode of Kernel, where an install runs in
validation; the trace of an install that carries counts under ERC-7562 is
in the local-chain tests ([`scripts/erc7562`](../scripts/erc7562/README.md)).

### The guardian and the pauses at a rotation (#846)

The same file holds what a mandate keeps of its predecessor's brakes
([`CONTRACTS.md`](CONTRACTS.md), "Carrying the counts over"). The
predecessor pins a shape judge and two venues; the owner names a guardian
and pauses the judge, the guardian pauses one venue, and both pause the
other, so each bit is there alone and the two together; it is uninstalled,
and a new installation names it. Fourteen tests:

- **What is carried:** the guardian, and each module's pause with the bit
  of who set it, to another policy, on the same policy under another id,
  and under the same id; on the new mandate each party then lifts what was
  theirs and no more (`test_carriesTheGuardianAndThePauses*`).
- **Where it is written:** a judge's pins and a venue's tag are in no view,
  so `test_aCarryLeavesWhatTheirOwnCallsLeave_*` compares storage. The
  slots the new mandate's install writes, with the brakes set under the old
  mandate and carried, hold what they hold when the old mandate had none
  and the owner and the guardian made the same `setGuardian` and `pause`
  calls on the new one; and those calls write no slot the carry did not.
  What a pause then refuses is `pause`'s own tests (`test_guardian_*`,
  `test_order_aPauseReachesTheOrdersRegisteredBeforeIt`).
- **What is not:** a pause of a module the new mandate does not pin, and a
  module new to the mandate starts unpaused; a mandate that names no
  predecessor starts with no brake, under a new id and under the same one;
  the predecessor's record is read, and not that of the new id's own ended
  installation; a policy from before the views (the build of
  `8a611f58662767b34697f1e6ab0829e7a34f6e84`, from its recorded creation
  code) carries its counts and no brake, and the install goes through.
- **The views** answer for any ended installation, and revert `NotEnded`
  for the one in force and for a later epoch.
- **Refusals:** an answer that is not a policy's, from a stand-in that
  returns or reverts with what the test sets: a guardian wider than an
  address, no word, two words, a third pause bit, and a refusal that
  carries data. A refusal without a word is the earlier policy's, and
  installs with nothing carried.
- **Gas** (`contracts/test/GasSweep.sol`). Whoever prepares an operation
  chooses its gas, and "no answer" from a predecessor means nothing
  carried, so no amount of gas may make a question look unanswered and let
  the install end. The sweep tries the install at every amount from above
  its own use down to below the use of the same install without a
  predecessor, with the predecessor cold at each try as in an operation of
  its own, and requires each try to be refused or to carry everything.
  `forge test` takes the amounts in the largest step its own gas limit
  allows and then closely below the least amount that ended the install;
  `GAS_SWEEP_STEP=1` with `FOUNDRY_GAS_LIMIT` raised takes each amount.
  Two predecessors: a policy (`test_noGasMakesACarryForgetABrake`), and a
  stand-in whose answer takes over 90,000 of the 100,000 gas a question is
  given (`..._theHeaviestAnswer`). The second is the one that matters: a
  question starved of gas leaves behind a sixty-fourth of what it needed,
  and a policy as much again from its own call into its views: a few
  hundred gas after a policy's answer, some 1,500 after the heaviest. Only
  the heaviest leaves enough for an install to end if a question came
  after its last write. `Totals.t.sol` holds the same two sweeps for the
  totals, whose question may go unanswered too (#470).

**Each rule broken alone** (house rule 2), on 2027-01-02, and the tests
that failed [V `forge test --match-contract CarryOverTest` with each break
applied to the source, then the source restored]. "The carries" are the
three `test_carriesTheGuardianAndThePauses*`, "the storage three" the
three `test_aCarryLeavesWhatTheirOwnCallsLeave_*`:

| Break | Tests that fail |
|---|---|
| the guardian not written for the new mandate | ten: the carries, the storage three, both brake sweeps, `test_readsThePredecessorsBrakesNotTheNewIds`, `test_refusesABrakesAnswerThatIsNotAPolicys` |
| the owner's bit dropped from a carried pause; the guardian's bit dropped | eleven each: those ten and `test_aPauseGoesOnWithItsModuleOnly` |
| a judge's pins left unpaused | the storage three, and no other: no view shows a pin |
| a venue's tag left unpaused | the storage three, and no other |
| the module's own record not written; the venues not asked; the judges not asked | eleven each |
| a pause read under the new id | seven, among them `test_readsThePredecessorsBrakesNotTheNewIds` |
| a pause read of the installation after the one named (this policy's own record) | five: the carries and the storage tests on the same policy, and `test_readsThePredecessorsBrakesNotTheNewIds` |
| the guardian asked of the installation after the one named | eighteen, the count tests of another policy among them: the policy answers `NotEnded`, and a refusal that carries data refuses the install |
| any refusal read as no answer | `test_refusesABrakesAnswerThatIsNotAPolicys` |
| an answer of any length taken | the same |
| a guardian wider than an address taken; a pause of more than two bits taken | the same |
| `guardianBefore`, or `pausedBefore`, answering for an installation in force | `test_theBrakesViewsAnswerForEndedInstallationsOnly` |
| the pauses asked after the install's last write | `test_noGasMakesACarryForgetABrake_theHeaviestAnswer`, and no other: the sweep against a policy passes, since a policy's answer leaves too little behind |

The last row is why the heavy stand-in is there. With a policy as the
predecessor a misplaced question changes no outcome of these tests, and
the rule that holds it, the order of the install, would be held by nothing.

**The tool and the phone** say whether a policy carries them from the
build's list and never from a node (`BRAKE_POLICIES`,
[`MOBILE_OWNER_DESIGN.md`](MOBILE_OWNER_DESIGN.md)). Broken once each on
2027-01-02 [V the local-chain test `safe_guarded` and the phone core's
`cargo test`, with each break applied and then restored]:

| Break | The test that fails |
|---|---|
| the tool takes every policy as one that carries them | `safe_guarded`, at its rotation onto a second instance of the same code that the build does not list: the batch must hold `setGuardian` and `pause` |
| the tool takes no policy as one that carries them | `safe_guarded`: a rotation on the policy that carries them holds a `pause` call in its batch |
| an install that names no predecessor (`--no-carry`) is taken to carry them | `safe_guarded`: the batch lacks the two calls |
| `--guardian none` leaves the carried guardian in place | `safe_guarded`: the batch holds no `setGuardian` |
| the phone's row says they continue whatever the two policies are; when only the new one carries them; when only the old one does; never | `the_screen_says_whether_the_guardian_and_the_pauses_continue` (`mobile/owner-core/tests/carry.rs`), each of the four |
| the build takes every current policy as one that carries them; the local test chain's policy as one that does not | `the_current_policy_and_its_judge_are_known_on_the_three_chains` (the facts' own test), each |

**Not covered here:** an install in Kernel's enable mode under these
sweeps (the local-chain suite carries a guardian in one such install,
`an_enable_mode_install_carries_the_spent_amounts`, and CI traces its
validation under ERC-7562); a predecessor whose answers come through more
than one nested call, which can give back more gas than a policy does and
is no `AgentPolicy`.

## Contracts: trading

`contracts/test/TradingFuzz.t.sol`, for the budget per period and the
orders of [#80](https://github.com/postcryptum-research/agent-keys/issues/80).
A mandate with a period and one venue (CoW's decoder over a stand-in for
the settlement, whose fills the test decides) is driven at the policy's own
interface while the clock moves: to a period's last second, its first one
and the one after, among others. An operation names its period, the right
one or a neighbour, and carries transfers, order registrations and plain
calls; between operations the venue fills an order or the account asks for
one back. The account in the test does the EntryPoint's part: the policy
answers with a window and may not read the clock, so an operation counts
as accepted only if the clock is inside that window.

| Test | What must hold |
|---|---|
| `testFuzz_trading_modelDecisionsCountersAndOutflow` | the model and the policy decide every operation alike (an order that would outlive the period it is charged in is refused by both), the policy gives no order's charge back when asked, 40 steps per seed, and count alike (native spent, token spent, the period seen); the account vouches for an order exactly while it is not past its end; and, without leaning on the model's counters, in no period does more of the token leave than its budget, counting the transfers of that period and every order charged to it that the venue filled |
| `testFuzz_trading_noMoreThanTwoBudgetsAcrossARenewal` | the number the owner is shown: what is transferred in two neighbouring periods together is never more than two budgets |
| `TradingFuzzRecords`: the two above | the same runs on the policy of the source, which registers an order in `PolicyRecords` by DELEGATECALL, and on #534's build, which registered it in its own code (#251, the third step), each with its own address in the operations: they decide alike, and after every step their counts, period and total, every order's record and the account's ERC-1271 answer for it are the same |

```sh
cd contracts
forge test --evm-version osaka --match-contract TradingFuzz                        # 256 runs each, seconds
FOUNDRY_FUZZ_RUNS=10000 forge test --evm-version osaka --match-contract TradingFuzz    # under two minutes
```

10,000 runs of each find nothing.

**What it found while it was written.** The policy cut an operation's
window to its period with a lower bound one second early: it took the
EntryPoint to read `validAfter` as exclusive, and EntryPoint v0.7 reads it
as inclusive. In a period's last second an operation naming the next period
was accepted. Nothing more could be spent than the two budgets across a
renewal that the owner is told of, and no earlier test held that second.
The bound is corrected and the model holds it.

**What it did not find, and a review did.** An order or an x402
authorization was charged in the period it was registered in and stayed
good after that period: with a lifetime longer than a period, several
periods' registrations could be taken together, past the "twice a budget
and no more" the owner is shown. The model missed it for two reasons a
generator should be checked for: its orders lived 600 seconds against a
period of 1,000 and were filled within the step that made them, and it has
no x402 at all. The policy now refuses a registration that ends after its
period; the model holds the rule for orders and aims at the period's last
second and the one after it, and `Trading.t.sol` holds it for x402
(`test_period_anAuthorizationEndsWithThePeriodItIsChargedIn`: three days'
authorizations, of which only the last can still be used). Breaking the new
rule five ways (no check for x402, none for orders, each bound off by one,
the period's end not noted) is found every time.

**That it bites.** Eighteen rules were broken in the source one at a time:
the period's first second, the reset of the native and of the token counter,
the period's end, a refund across periods, a reclaim at `validTo` and of a
filled order, the record left after a refund, an order's end and its
"not before", the same order twice, an order past the cap, the budget off
by one, an order with value attached, an order not charged, a window of a
single second; these sixteen are found at 256 runs. (Four of them were
rules of an order's refund, which the policy had then. The refund was
removed on 2026-11-24: a filled order could be made to read as untouched
at the venue after its end. The model now asks for the refund of orders
it registered, throughout a run, and holds that none is given.) Two are not, and cannot
be while the EntryPoint holds the window: accepting a period earlier than
one already seen (to have seen a later one, an operation must have been
accepted outside its window), and accepting a period index of fewer than
six bytes (it reads as an index 256 times larger or more, a window far
from now). Both checks stay in the policy; they do not rest on the clock.

**What it does not cover.** One venue, one pair, one token with a limit;
the decoder is the real one, the settlement is not. The mandate's own
window (`validAfter`, `validUntil`) is wide open here and is held by the
earlier tests. The Safe paths and x402 are not mixed in: x402 under a
period is held by examples in `Trading.t.sol`, not by the model.

## Contracts: the 1inch decoder

`contracts/test/OneInchLimitOrderDecoder.t.sol` holds
`OneInchLimitOrderDecoder` on its own, and
`contracts/test/OneInchTrading.t.sol` under the policy, with a Kernel
account and a mandate of two venues
([#80](https://github.com/postcryptum-research/agent-keys/issues/80)).

| Test | What must hold |
|---|---|
| `testFuzz_judge_acceptedMeansEveryRuleHolds` | for any eight words: an accepted order has the account as maker and receiver, a listed pair at its price, the one-fill flag and no other, an expiration; the sum and the window are as stated; the digest is the router's hash of the same words |
| `testFuzz_judge_theLowestPriceAgainstAReference` | the 512-bit price comparison against plain arithmetic, for amounts and prices below 2^128 |

**The router is a stand-in, and the router itself.** The stand-in is
written from the router's verified source. `OneInchRealRouterTest` runs
every test of `OneInchTradingTest` with the router's own code, read from a
chain when the test runs and placed at the router's address, and adds what
the router does with the orders the decoder refuses:

```sh
cd contracts
ONEINCH_RPC_URL=<an RPC of Ethereum, Base, Sepolia or Base Sepolia> \
  forge test --evm-version osaka --match-contract OneInchRealRouterTest
```

Run on 2026-11-26 with the code from Ethereum, Base, Sepolia and Base
Sepolia: 19 tests pass on each. Without the variable they are skipped, so
CI runs the stand-in only.

**That it bites.** Thirty-eight rules were broken in the source one at a
time, and each is found by a test:

- **who and where to:** the maker, the maker's word clean, the receiver,
  the receiver's word clean, both token words clean, the buy token's alone;
- **the traits:** filled whole; the other bits as a whole, and four let
  through one at a time (the extension flag, the call after the fill,
  several fills, the lowest series bit); an expiration, and its place in
  the word one bit off;
- **the amounts and the price:** something to sell, 128 bits, the pair and
  the price as a whole, the comparison the wrong way and off by one, a pair
  listed twice, a pair without a price;
- **the answer:** the most sold, the sold token, the order's end, the
  lifetime dropped and off by one, the digest's type hash, exactly eight
  words;
- **the constructor:** the domain's fields, its chain and its contract, and
  the router's hash of the probe order;
- **`untouched` and `checkConfig`:** the nonce's bit and the nonce's place,
  a lifetime, code at the buy token, a pair twice, at most sixteen pairs.

**What the first run of the breaks found in the tests.** Five went
unnoticed, and all five were faults of the tests:

- the constructor's test stopped at its first expected revert and passed:
  forge ends a test where an expected revert of a direct `new` stands, and
  the four cases after it never ran. Each deployment is now a call of its
  own (`build`). No other test in the repository has an expected revert
  right before a `new`;
- the price one unit below was tested with a price per 1,000,000 units,
  where one unit of the product is not one unit of the price;
- seventeen pairs were refused for a reason other than their number.

**The phone reads the venue's terms as the decoder does.**
`the_phone_reads_a_one_inch_config_as_the_decoder_does`, among the CLI's
local-chain tests, puts 400 configs from a seed, well-formed and damaged,
to the phone's reader (`one_inch_terms`) and to the decoder on a local
chain: 167 are accepted by both, 30 by the decoder only, 203 by
neither. For each one both accept, an order at a pair's lowest price passes
with the token, the amount and the lifetime the phone read, one unit under
it does not, and a pair the phone did not read is not traded. The phone
may refuse more than the decoder; it never reads other terms. One
difference is by design: the decoder's `checkConfig` asks for code at every
token, which a phone cannot see, so the CLI asks the chain before a mandate
is made (`one_inch_orders_under_a_mandate` holds that it does).

**The same for bids at Seaport.**
`the_phone_reads_a_seaport_config_as_the_decoder_does` puts 400 configs
from a seed to the phone's reader (`seaport_terms`) and to
`SeaportBidDecoder` on a local chain, with Seaport as far as the decoder
reads it: 117 are accepted by both, 31 by the decoder only, 252 by
neither. The phone shows one number for a collection, the most one item
may cost. For each config both accept, a bid at exactly that amount passes
with the token, the amount and the lifetime the phone read, a bid of one
unit more does not, and a token and a collection the phone did not read
together are not bid for. Two differences are by design: `checkConfig`
asks for code at every token and asks every collection whether it is an
ERC-721, which the CLI asks the chain for
(`a_seaport_mandate_is_made_shown_and_revoked`); and the phone refuses a
collection whose highest price is below one unit of the token, which the
decoder takes and under which no bid passes.

Each rule of the Seaport kind was broken once on purpose and a test caught
it, thirteen breaks [V 2026-12-06]. In the phone's review: the price shown as
`perSell`, not `perSell / minBuy`; a price below one unit shown, not
refused; a token the mandate does not limit let through; a token with a
payee list let through; the warning that a bid outlives its mandate not
raised; Seaport itself named as who takes the tokens; the price shown one
unit above what the decoder takes. In the CLI: an `appData` taken for a
Seaport venue; no lifetime asked of one; and a revocation from a config
that does not hold the venue not looking at Seaport's decoder, which
leaves the conduit's allowance standing. Two more went unnoticed at first
and were found in review, each now held by a test: a withdrawn Seaport
decoder not refused (the venue's rows are written by a function of their
own, which asks about the mark itself), and the row on stopping a bid not
in bold. With them: a spender that is not the venue's own contract (a
conduit, a relayer) let through as a mandate's target.

```sh
cd signer
cargo test -p agent-signer --features insecure-software-keys --test anvil_cli one_inch -- --nocapture
```

**What it does not cover.** The stand-in models a plain order only. The
real router's code runs without its chain's state: no pause, no other
maker's bits. No order was sent to a chain.

## Contracts: a call a decoder judged, and the swap decoder

`contracts/test/VenueCallPairing.t.sol` holds what the policy keeps by
itself when a decoder judges a call instead of an order
([#80](https://github.com/postcryptum-research/agent-keys/issues/80)): the
decoder there judges nothing and answers what the test tells it to, so
every rule tested is the policy's. `contracts/test/SwapRouter02.t.sol`
holds `SwapRouter02Decoder` on its own, under the policy with a stand-in
router, and against Uniswap's router as deployed.

| Test | What must hold |
|---|---|
| `test_call_theJudgedCallIsMadeAndNoOther` | a venue's contract is refused by itself; registered and made in two legs it passes, as often as it is made; neither hash of the call is vouched for |
| `test_call_theLegAfterTheRegistrationMustBeThatCall` | another function, another value, another contract, one more byte, or a leg in between: refused |
| `test_call_aRegistrationWithoutItsCallIsRefused` | alone, as the last leg, as the only leg, or two registrations in a row: refused; each registration with its call passes |
| `test_call_onlyAtTheDecodersOwnVenue` | not the account, the policy, an allow-listed contract, an unpinned contract, another venue's contract or the decoder's own spender |
| `test_call_whatNoDecoderOpens`, `test_call_aDecoderDoesNotOpenAContractWithIdLimits` | Permit2, a token with a limit and a contract with id limits stay closed even to a decoder pinned with one of them as its venue |
| `test_call_chargedAsTheDecoderSays`, `test_call_aTokenWithAPayeeListIsNotCharged`, `test_call_itsNativeValueCounts` | what a call is charged: the decoder's price against the token's cap and budget, never a token with a payee list, and the call's native value like any leg's |
| `test_call_anAnswerWithAnEndIsAnOrder`, `test_call_anOrderEndingAtZeroIsNotACall` | an order stays an order: recorded, vouched for, taking no leg along; an order that ends at second zero is refused |
| `test_call_aDecodersNotBeforeHolds` | a decoder's "not before" holds for a call as for an order: the operation is refused earlier and passes at that time |
| `test_kept_theCallIsAtTheVenueOfTheInstall` | a decoder whose `venue()` its code does not fix names another venue after the install: the call it judged is refused there and passes at the venue the install read (#817) |
| `test_kept_aDecoderCannotNameTheAccountOrThePolicyLater` | the same decoder names the account, then the policy: eight of Kernel's functions for the account itself, and the policy's `onUninstall`, are refused as its judged call |
| `test_kept_theAccountAndThePolicyAreNeverAJudgedCallsTarget` | with the account or the policy written into the mandate's record of the venue, which install never does, a judged call to either is still refused |
| `test_kept_theApprovalIsToTheSpenderOfTheInstall` | an approval to the spender the decoder names after the install pays for no call; one to the spender of the install does |
| `test_swap_*` (7) | a swap under a mandate of two venues: made and charged, no other call of the router, the decoder's refusals, the cap and the shared budget, a reverting swap still charged, the router off every allow-list, the decoder's code pinned |
| `test_decoder_*` (9) | the decoder alone: the call it builds, word for word; the recipient; the lowest price at its boundary; five clean words; a broken config; `checkConfig`; the constructor |

**Each rule of #816, #817, #819 and #820 broken once.** The contract
rules of 2027-01-01 were each taken out in a copy of the source, and the
test named had to fail [V a run on a Linux machine on 2027-01-01, forge
1.10.0, ten copies: each test failed under its break and passes without].

| The rule taken out | The test that fails |
|---|---|
| the recovery validator accepts only the takeover to itself before it is the root (#816) | `test_recovery_takesOverToItselfAlone`, `test_recovery_aWiderGrantOpensNothing`, `test_samples_takeover_otherCall` |
| as the root it signs for the account | `test_recovery_replacesALostOwner`, `test_samples_validate` |
| a registration binds the call to the venue the install kept (#817) | `test_kept_theCallIsAtTheVenueOfTheInstall` |
| a judged call is never to the account or the policy | `test_kept_theAccountAndThePolicyAreNeverAJudgedCallsTarget` |
| the approval that pays for a call is to the spender the install kept | `test_kept_theApprovalIsToTheSpenderOfTheInstall` |
| a reclaim asks the venue the install kept | `test_reclaim_atTheVenueOfTheInstall` (`VenueReclaim.t.sol`) |
| a shape judge named twice in a mandate is refused (#819) | `test_shapes_aJudgeNamedTwiceIsRefusedWhateverItAnswers` |
| `VenuePairs.check` refuses a pair with a token at the zero address (#820) | `test_judge_aTokenAtTheZeroAddressIsNotAPair` (1inch), `test_decoder_aTokenAtTheZeroAddressIsNotAPair` (SwapRouter02), `test_aTokenAtTheZeroAddressIsNotAPair` (Seaport) |
| CoW's `_checkPair` refuses one | `test_judge_aTokenAtTheZeroAddressIsNotAPair` (CoW Swap) |
| the Gateway decoder's route without a destination matches nothing | `test_judge_aRouteWithoutADestinationMatchesNothing` |

The decoder of the `test_kept_*` tests holds its venue and its spender in
storage and answers what the test sets after the install; the judge of the
#819 test answers one list the first time it is asked in a transaction and
another after that, telling the two apart by what a first read of its own
storage costs.

**Against Uniswap's router.** `SwapRouter02ForkTest` runs on a fork of Base
Sepolia with the router `0x94cC0AaC535CCDB3C01d6787D6413C739ae12bc4` and
the pool `0x46880b404CD35c165EDdefF7421019F8dD25F4Ad` (wrapped ether and
the test dollar, 0.3%): the agent's swap goes through the policy to the
router, and three tests show on the router's own code what the decoder's
rules keep out (an amount of zero, a recipient of `address(2)`, a
stranger's call against the account's allowance).

```sh
cd contracts
FORK_BASE_SEPOLIA_RPC_URL=<a Base Sepolia RPC> \
  forge test --evm-version osaka --match-contract SwapRouter02ForkTest
```

Run on 2026-11-26: 5 tests pass. Without the variable they are skipped, so
CI runs the stand-in only.

**That it bites.** Twenty-four parts of the policy's rule and twenty-five
of the decoder's were broken in the source one at a time, and each is found
by a test:

- **the pairing:** the check where validation ends; the leg after a
  registration judged as the registered call; the hash compared; the hash
  bound to the leg's target, with the place, the value and the calldata in
  it; the registration binding the decoder's venue (and not its spender);
  the expectation cleared by its call; the expectation set at all;
- **what stays closed:** Permit2, a token with a limit, a contract with id
  limits, each alone;
- **the charge:** the call's native value; a priced call held to the cap
  per operation, to the budget, charged at all, and never in a token with a
  payee list; a call not recorded as an order;
- **an order stays an order:** it sells something, it ends with its
  period, it is recorded; an answer with an end is an order and one
  without is a call;
- **the decoder:** five words; something sold; the pair and the price as a
  whole, the pair the wrong way round, the price of the wrong amounts; the
  amount charged, in full, in the sold token; a call and not an order; no
  native value; in the router call, the recipient (two ways), the order of
  the tokens, the fee tier, the amount sold, the least bought, the price
  limit and the selector; code at the router; the venue and the spender;
  `untouched`; `checkConfig`'s list and its code checks.

**What the first runs of the breaks found.** Six went unnoticed:

- three were faults of the tests. No test had a contract with id limits
  as a decoder's venue. The test decoder's spender was its venue, so a
  policy that bound the spender passed. Every swap in the decoder's tests
  used one fee tier, so a decoder that wrote that tier in passed;
- one was a fault of the rule as first written: the next leg was read
  without asking whether the batch had one, and a read past the end comes
  back as a call to nobody, which a registration could name. The rule no
  longer reads ahead: the leg after a registration is judged when the loop
  reaches it, and a registration that is the last leg is refused where
  validation ends;
- one was a condition that did nothing (a call exempted from a check it
  always passes); it was removed;
- one is no fault: with "a priced call needs a limited token" dropped, the
  cap per operation of a token without a limit is zero and refuses the
  same calls.

A seventh was found later by reading the change and not by a break: the
policy did not read a decoder's "not before" for a call, only for an order.
The two call decoders answer zero, so nothing passed that should not have;
a decoder with a time rule would have had it ignored. The test for it was
written first and failed; the policy now sets the operation's earliest time
before it branches on call or order.

**The budget's proofs on the changed policy.** The eleven proofs of the
budget were run again on this policy on 2026-11-26, and each of the ten
breaks (`scripts/kontrol-break.py`) with them: all eleven pass and every
break fails its proof (the record is under "Beyond fuzzing" below). The
rule for a decoder's call has four proofs of its own since
[#225](https://github.com/postcryptum-research/agent-keys/issues/225),
listed there too.

**The CLI swaps, and the phone reads the venue's terms as the decoder
does.** Two of the CLI's local-chain tests run the policy and the decoder
built from these sources, with the stand-in router:

- `swaps_under_a_mandate`: the owner installs a mandate with a venue of
  swaps and the router's allowance; `order swap` registers the swap and
  makes it in one operation; under the lowest price, the pair the other way,
  over the cap and past the budget go nowhere; a swap the pool would not
  honour is found when the calls are run before sending, and nothing is
  charged; the router's call without its registration is refused.
- `the_phone_reads_a_swap_config_as_the_decoder_does`: 400 configs from a
  seed, well-formed and damaged, are put to the phone's reader
  (`swap_terms`) and to the decoder: 187 are accepted by both, 30 by the
  decoder only, 183 by neither. For each one both accept, a swap at a
  pair's lowest price passes with the token and the amount the phone read,
  one unit under it does not, a pair the phone did not read is not swapped,
  and the hash the decoder answers with is the hash of the router call the
  CLI builds (`SwapOrder::call`), which is also the decoder's `swapCall`
  byte for byte.

```sh
cd signer
cargo test -p agent-signer --features insecure-software-keys --test anvil_cli swap -- --nocapture
```

One swap's bytes are recorded on both sides: the decoder's test
(`test_decoder_theRecordedSwap`) and the core's (`a_swap_is_the_decoders`)
hold the config, the five words, the router call and its hash to the same
constants, which were computed with `cast`.

Eleven parts of the Rust side were broken one at a time (the recipient, the
price limit, the selector and the value in the call and its hash; the fee
tier's width; the config's shape; the reader's canonical-bytes rule, its
pair rules and which reader a swap venue gets; a swap's own rows; the
refusal's words), and each is found by the core's tests. The CLI's
comparison of its call with the decoder's `swapCall` before sending
was not broken on purpose: no test has a decoder that builds other bytes.

**What it does not cover.** The stand-in router models one function. The
fork run is of one pool on one test network at one block. On a chain, one
swap: on Sepolia on 2026-11-27, through the decoder and the policy deployed
that day ([`DAPPS.md`](DAPPS.md#on-a-chain-the-runs-on-sepolia-of-2026-11-27)).

## Contracts: calls with a rule for each argument

`contracts/test/CallRules.t.sol` holds `CallRulesDecoder` on its own, under
the policy with a stand-in pool, and against Aave V3's pool as deployed
([#80](https://github.com/postcryptum-research/agent-keys/issues/80)).

| Test | What must hold |
|---|---|
| `testFuzz_rules_acceptedMeansEveryRuleHolds` | for any four words of a supply: the call passes exactly when its three fixed words are what the rules say, and it is then charged the fourth |
| `test_rules_eachWordIsHeldToItsRule` | each kind of rule at its boundary: the account as a whole word, a set value, a bound at and over it, a free word |
| `test_rules_theCallIsItsFunctionsShape` | a listed selector, and exactly as many words as its rules: a word or a byte more or less is refused |
| `test_rules_aBrokenConfigAllowsNothing`, `test_rules_checkConfig` | a function twice, an unknown kind, a value where none belongs, two charged words, a charge in no token, nine functions, seventeen words |
| `test_rules_aConfigAtTheLimitsIsJudgedWithinTheGasBound` | 8 functions of 16 words, the last one called: 70,135 gas, of the 150,000 the policy gives a decoder |
| `test_poolRules_*` (5) | under a mandate: a supply for the account is made and charged, a withdrawal to it is not charged; for somebody else each is refused, at the registration and at the pairing; an unlisted function, another asset, native value; the cap and the shared budget; the pool off every allow-list |

**Against Aave's pool.** `PoolForkTest` runs on a fork of Base Sepolia with
the pool `0x8bAB6d1b75f19e9eD9fCe8b9BD338844fF79aE27`, by the pool's
functions that name a beneficiary: the agent's supply and withdrawal go
through the policy to the pool, a supply for somebody else, a withdrawal to
somebody else and a borrow are refused, and two tests show on the pool's
own code why the rules are what they are (the pool credits whoever the
caller names; it takes a supply from its caller only).

**Against Aave's pools on five more networks.** The same four tests run on
forks of Ethereum, BNB Chain, Sepolia, Arbitrum and Base, each against
that chain's pool (`PoolOnEthereumTest`, `PoolOnBnbTest`,
`PoolOnSepoliaTest`, `PoolOnArbitrumTest`, `PoolOnBaseTest`; the pools'
addresses are in [`docs/DAPPS.md`](DAPPS.md)). Run on 2026-11-27: 24 of 24
pass over the six pools. The first run on Sepolia failed two tests with
the pool's test USDC: that reserve is above its supply cap, and the pool
refuses a supply of it from anyone; the test uses the pool's test WETH
there. One asset and two functions on each network, at one block of a
fork; nothing was sent to a chain.

```sh
cd contracts
FORK_BASE_SEPOLIA_RPC_URL=<a Base Sepolia RPC> \
  forge test --evm-version osaka --match-contract PoolForkTest
```

Run on 2026-11-26: 4 tests pass. Without the variable they are skipped.

**That it bites.** Thirty-seven parts of the decoder were broken in the
source one at a time, and each is found by a test, on the first run:

- **the call's shape:** a selector; found by its selector; listed; not
  listed twice; not longer and not shorter than its rules;
- **each kind:** the account's word, as a whole word; a set value; a bound,
  and that it is inclusive; a free word;
- **the charge:** one charged word, in a token, which is an address; the
  amount is the word; the token is the rule's;
- **the answer:** a call and not an order; no native value;
- **a broken config in `judge`:** the limits of functions and words, a value
  where none belongs (two kinds), an unknown kind;
- **`checkConfig`:** each of its conditions, the code at the charged token
  among them;
- **the constructor and the rest:** code at the venue and at the spender,
  which is which, `untouched`.

**The CLI calls, and the phone reads the rules as the decoder does.** Two
of the CLI's local-chain tests run the policy and the decoder built from
these sources, with the stand-in pool:

- `calls_with_rules_under_a_mandate`: the owner installs a mandate with a
  venue of rules and the pool's allowance; `order call` registers a call
  and makes it in one operation; a supply for the account is made and
  charged, a withdrawal to it is charged nothing; the same for somebody
  else, an unlisted function, a referral code, a word more, over the cap
  and past the budget go nowhere; the pool's call without its registration
  is refused.
- `the_phone_reads_a_rules_config_as_the_decoder_does`: 400 configs from a
  seed, well-formed and damaged, are put to the phone's reader
  (`rules_terms`) and to the decoder: 134 are accepted by both, 19 by the
  decoder only, 247 by neither. For each one both accept, a call built to
  pass every rule the phone read passes, with the token and the amount the
  phone read as charged; the same call with one held word changed, a word
  more or a word less does not; a function the phone did not read is not
  called.

```sh
cd signer
cargo test -p agent-signer --features insecure-software-keys --test anvil_cli rules -- --nocapture
```

One config's bytes and one call's hash are recorded on both sides
(`test_rules_theRecordedConfig`, `a_rules_config_is_the_decoders`), from
constants computed with `cast`.

Twenty-six parts of the Rust side were broken one at a time (the kinds'
numbers and the config's shape; each rule of the phone's reader; that a
charged token is one the mandate limits, without a payee list, and tied to
the venue's allowance; a free word in bold and as a warning; how a word is
shown; which reader a venue of rules gets; what the allowance row says it
is for), and each is found by the core's tests.

The row and the warning for a function that charges no token (#282) were
broken three ways, one at a time: the warning not raised, the row not
shown, a charged function treated as one that charges nothing. Each is
found by `mobile/owner-core/tests/rules_charge.rs` alone and by the
review's own tests [V 2026-12-03, `cargo test --features ffi,test-chains`
under each break].

**What it does not cover.** The decoder reads words and not the protocol:
that a rule list is the right one for a function is the owner's reading of
that protocol, and each recipe in `docs/DAPPS.md` is held by a test of its
own or marked `[I]`. The fork run is of one asset on one test network. No
call was sent to a chain.

## Contracts: the Seaport bid decoder

`contracts/test/SeaportBidDecoder.t.sol` holds `SeaportBidDecoder` on its
own, and `contracts/test/SeaportTrading.t.sol` under the policy, with a
Kernel account and a mandate of two venues
([#80](https://github.com/postcryptum-research/agent-keys/issues/80)).

| Test | What must hold |
|---|---|
| `test_theRecordedOrder` | an order hash the deployed Seaport gave, and its domain separator on Base Sepolia: the stand-in hashes as Seaport does, and the decoder's digest is the one Seaport will ask for |
| `testFuzz_theDigestIsSeaports` | for any price, fee, id, zone, zone word, salt, counter and end: the digest is Seaport's, the most sold is the price, the end and the earliest registration are the order's |
| `test_everyFieldIsInTheDigest` | twelve fields changed one at a time: each changes the digest |
| one test for each rule of `judge` | the rule's refusal, with its boundary where it has one (fees equal to the price pass, a wei more does not; eight things asked for pass, nine do not) |
| `test_checkConfig_aCollectionSaysItIsOne` | a token, a contract that answers no, an answer of two words or of one byte, and a failed call whose data reads like a yes are no collection |
| `test_theJudgmentAtTheLimits_isInsideTheGasBound` | sixteen pairs and eight things asked for: under half of the gas the policy gives a decoder |
| `test_aSeparatorOfAnotherChain`, `test_aSeparatorOfAnotherVersion`, `test_aSeparatorOfAnotherAddress`, `test_aKeyWithoutAConduit`, `test_aSeaportThatHashesOtherwise` | the constructor: Seaport's separator as the next chain has it, with another version named than the one it was built for, or of a Seaport at another address is refused, and on that chain, with that version, at that address Seaport gets its decoder; a key without a conduit, and a Seaport that hashes the probe otherwise, are refused. Each decoder is built by a call of its own, `build()`, so every part of a test runs |
| `test_seaport_*` (nine) | under the policy: a bid is charged when registered, vouched for, filled once for its price; it ends; the refusals; one budget with CoW Swap; the owner cancels at Seaport; a validated order; Seaport and its conduit are no targets |

**Seaport is a stand-in, and Seaport itself.** The stand-in is written
from Seaport's source and models the one way of filling a bid that the
tests use. `SeaportRealTest` runs the nine tests under the policy against
Seaport's own code on a fork of Base Sepolia, and ten more: the other ways
Seaport has of filling an order (the basic route with a tip, the advanced
route with another recipient and with criteria, matching), a part of a
bid, a zone that agrees and one that refuses, and what Seaport does with
four kinds of order the decoder refuses.

```sh
cd contracts
forge test --evm-version osaka --match-path test/SeaportBidDecoder.t.sol
forge test --evm-version osaka --match-contract SeaportTradingTest --match-test test_seaport
FORK_BASE_SEPOLIA_RPC_URL=<an RPC of Base Sepolia> \
    forge test --evm-version osaka --match-contract SeaportRealTest --match-test 'test_seaport|test_real'
```

Run on 2026-11-27: 29, 9 and 19 pass. Without the variable the fork tests
are skipped, so CI runs the first two.

**That it bites.** 67 breaks of the decoder, one at a time (a rule
removed, a boundary moved by one, a field left out of the hash, an answer
replaced): each fails a test. The first run left one unfound, a failed
call to a collection whose data reads like a yes; its test was added.
The constructor's checks were broken again, one at a time, on 2026-12-19
(#519). Two had been found by no test of this file: the separator's test
expected the constructor's revert on a `new`, and forge (1.8.5) ends a
test at such a revert, so its parts on the version and the address never
ran. With each decoder built by a call of its own, each break fails a
test of the file: the refusal of another separator dropped fails the
three separator tests; the version read replaced by `"1.6"` fails
`test_aSeparatorOfAnotherVersion`; Seaport's address replaced by
`0x0000000000000068F116a894984e2DB1123eB395` fails
`test_aSeparatorOfAnotherAddress` and `test_aSeparatorOfAnotherChain`;
the chain replaced by 31337 fails `test_aSeparatorOfAnotherChain` and
`test_theRecordedOrder`; the refusal of a key without a conduit dropped
fails `test_aKeyWithoutAConduit`; the probe's hash not compared fails
`test_aSeaportThatHashesOtherwise` [V 2026-12-19, the file's tests under
each break; 31 pass without one].

**What it does not cover.** The stand-in models one way of filling;
the others are held only by the fork run. Bulk signatures, ERC-1155 items
and contract orders are refused by the decoder and not exercised at
Seaport. The conduit's owner and its channels are a chain's state, not
read here. No order was posted to a marketplace, and nothing was sent to
a chain.

## Contracts: the Gateway intent decoder

`contracts/test/GatewayIntentDecoder.t.sol` holds `GatewayIntentDecoder`
on its own, against a stand-in of Circle's Gateway wallet written from
Gateway's documentation and the views of the deployed wallet; and
`contracts/test/GatewayTrading.t.sol` under the policy, with a Kernel
account and a mandate of one Gateway venue.

| Test | What must hold |
|---|---|
| `test_theVectorReadFromTheArcWallet` | the intent of a vector the deployed wallet on Arc testnet hashed (`getTypedDataHash`): the decoder's digest is `0x295c29a5fee14dde6e6b27c3d7e5f527de0d9f7ff8e60eb8688e296ee117256e`, over the wallet's struct hash `0xef8b16ef90995a9700e341f60d9fbcfdea1e0325e17793e8e81bf52a18bcf514`; the stand-in's spec hash is `0x4731cdd18308114183d6acb81aab637b3cf13f555f4ec5a9f07bf50b2ee2c963` |
| `test_digest_agreesWithAnIndependentEip712` | the digest against forge's EIP-712, with the transfer spec as a nested type and an empty `hookData` |
| `test_everyFieldOfTheIntentIsInTheDigest` | each of Gateway's fifteen words changed: the digest changes; `vouchUntil`, the decoder's own, is not in it |
| one test for each rule of `judge` | the rule's refusal, with its boundary where it has one (a fee at the cap passes, a unit more does not; a recipient of one route is not one of another) |
| `test_deposit_*` | a deposit of a route's token is answered as that call, uncharged; another token, zero, a dirty token word, deposits not allowed; the wallet's `addDelegate`, `removeDelegate`, `initiateWithdrawal`, `depositFor` and `withdraw` refused |
| `test_judge_doesNotRestOnCheckConfig`, `test_checkConfig` | a route twice (also the account named beside a route of no recipient), seventeen routes; no lifetime, no routes, no minter or token there, a token the wallet does not take |
| `test_theLongestLifeIsAnHour` | a `maxLife` of 3600 s passes `checkConfig` and is judged; one of 3601 s is refused by `checkConfig` and allows nothing in `judge`, an intent or a deposit |
| `test_theJudgmentAtTheLimits_isInsideTheGasBound` | sixteen routes, the matching one last: 27,916 gas, of the 150,000 the policy gives a decoder |
| `test_theJudgmentReadsNoStorageAndNoClock` | ERC-7562: judging touches no storage of the decoder or of the wallet, and the decoder's code has no opcode that reads the clock, the block, storage or another account, and no call but a static one |
| `testFuzz_judge_acceptedMeansEveryRuleHolds` | for an intent with any one field the fuzzer's: accepted means every rule holds, and the answer is its value and fee, its time and the wallet's digest |
| `testFuzz_theDigestIsGateways` | for any height, fee, value, salt, end, recipient and caller within the rules: the digest is the one the wallet's stand-in builds from the fields |
| `testFuzz_aCallOfTheDepositsLengthIsADepositOrNothing` | any call of sixty-eight bytes: allowed only as a deposit of a listed token above zero, answered as that call |
| `test_gateway_*` (13) | under the policy: an intent is charged its value and fee cap when registered, vouched for exactly until its `vouchUntil` (inclusive) and not after, nor inside a set of intents; registered once; the refusals; the cap, the budget, and a total over periods (#470); `vouchUntil` within `maxLife` of the registration, not already over, not past the period; a pause or a revoke stops what Circle has not accepted and not what it has; the agent's deposit exactly the judged call, uncharged, bounded by the owner's allowance; every other wallet call and a mandate naming the wallet refused; the registration touches neither the decoder's storage nor the wallet's |

```sh
cd contracts
forge test --evm-version osaka --match-path test/GatewayIntentDecoder.t.sol
forge test --evm-version osaka --match-contract GatewayTradingTest --match-test test_gateway
FORK_ARC_TESTNET_RPC_URL=<an RPC of Arc testnet> \
    forge test --evm-version osaka --match-contract GatewayOnArcTest
```

The last builds the decoder for the deployed wallet on a fork of Arc
testnet and holds its digest to the wallet's own `getTypedDataHash`. Run
on 2026-12-19: 31, 13 and 1 pass. Without the variable the fork test is
skipped, so CI runs the first two.

**That it bites.** 56 breaks, one at a time, on 2026-12-19: 54 of the
decoder and 2 of the deploy script's table of wallets. Each rule of
`judge` dropped, and the fee cap moved by one; the answer changed (the
charge without the fee, `notBefore` zero, `validTo` a second later); each
field of a route not compared, the recipient not compared or a route of no
recipient taking anyone, a route listed twice not caught, no bound on the
routes; each type hash, the empty `hookData` hash and the domain separator
replaced, the salt and the block height left out of the digest, an intent
of any length; for the deposit, any selector of its length, `addDelegate`
admitted beside it, deposits without the owner's word, any token, zero,
a charge, an answer as an order, its hash with a value, no token named;
`untouched` over the wrong bytes and a deposit read as untouched; each
check of the constructor and of `checkConfig`, `spender()`; the wallet
named on Ethereum, or not on Arc testnet; the hour raised by a second,
and its check dropped from `checkConfig` and from `judge`. Each fails a
test. The first run
left one unfound, the signing-domain check of the constructor: its test
expected the constructor's revert on a `new`, and forge (1.8.5) ends a
test at such a revert, so the rest of the test never ran; the test now
builds the decoder through a call of its own, and the break is caught.
Four breaks run against the fuzz tests alone (any caller, the charge
without the fee, any selector of a deposit's length, the salt out of the
digest) each fail one of them.

**What it does not cover.** The wallet is a stand-in: the fork test holds
the digest and the views to the deployed wallet, and no intent was sent to
Circle's API, so whether the API accepts the account's 70-byte signature
is not shown here; the live transfer of 2026-12-19 shows that it does
[V [`CIRCLE.md`](CIRCLE.md#gateway-both-ways-between-base-sepolia-and-arc-testnet-2026-12-19)].
No ERC-7562 trace of a registration was taken: the
traces of `scripts/erc7562` come from a bundler or from the CLI's
local-chain tests; the CLI's Gateway test below now gives them (see
there). Nothing was deployed or sent to a chain.

## Contracts: the job escrow decoder

`contracts/test/JobEscrow.t.sol` holds `JobEscrowDecoder` on its own
(`JobEscrowDecoderTest`), and under the policy with a Kernel account and a
mandate whose venue is a job escrow (`JobEscrowTradingTest`). The escrow there
is a stand-in written from the verified source of the one deployed on Arc
testnet. `JobEscrowDeployedTest` then runs the same tests a second time on the
deployed code itself, read from the chain by its address and refused unless its
hash is `0x7054f89cadf92af85003313db92e9b29ef670ee2c7a20b5295cdddf66ecaa4b3`: a
rule the stand-in has and the escrow has not, or the other way round, fails
there.

| Test | What must hold |
|---|---|
| `test_decoder_theCallsItAllows` | the three calls written out word by word from the escrow's ABI, and the answer to each: a call and not an order, the hash of those bytes, and no charge, or for `fund` the two words that say it takes what was just approved |
| `test_decoder_whoAJobMayName`, `..._neverZeroNorTheAccountWhateverTheListsSay`, `..._howFarAJobMayEnd` | each rule of `createJob` at its boundary; the account and the zero address refused where the owner's own list holds them |
| `test_decoder_everyOtherFunctionIsRefused` | sixteen other functions, the client's `reject` and `setProvider` among them, and what is no call |
| `test_decoder_onlyTheOneEncoding`, `test_decoder_everyByteChanged` | another offset, bytes after the end or in the padding, anything for a hook at `fund`; and every byte of an allowed `createJob` changed to every other value, one at a time: it passes only in the job's end or in the description (its text, or its length up to the whole word), and is judged as what it then says |
| `test_decoder_noOpcodeValidationMayNotRun`, `test_job_theRegistrationTouchesNoStorageButTheAccounts` | ERC-7562: no clock, block or storage opcode in the decoder's code; judging touches no storage of the decoder, the escrow or the token |
| `test_decoder_theLongestListsFitTheGasBound`, `..._aListPastTheBoundAllowsNothing`, `..._checkConfig`, `..._whatItIs` | 20,560 gas at the limits, of 150,000; a config past them allows nothing whether or not `checkConfig` was asked; each check of `checkConfig` and of the constructor |
| `testFuzz_decoder_theRefundOfAJob` | what the decoder answers for a refund: the token, the hash `judge` gave that `fund`, and `claimRefund` of the same job; any other call, encoding or length refused |
| `test_job_*` (28) | under the policy: a job opened, funded, done and paid; the three events the CLI reads of it; a rejection, and an expiry the policy did not ask for, return tokens and no budget; one it asked for returns both ([below](#contracts-a-venues-refund)); the provider raising and lowering the budget after the agent read it; the cap and the budget, each met exactly; an allowance left open; what a job is paid from (#674): the approval of the same operation and nothing else, not one the owner left, one to another spender, one taken back or given too late, an increase, or one of another operation in the bundle, and one approval for one job; a token with a payee list; another client's job, the owner's own, and one of an earlier mandate; everything the mandate refuses to open; `reject`, which the escrow would take and the decoder refuses; every other call at the escrow; the escrow as a target; a revoke |

```sh
cd contracts
forge test --evm-version osaka --match-path test/JobEscrow.t.sol --match-test 'test_job|decoder'
FORK_ARC_TESTNET_RPC_URL=<an RPC of Arc testnet> \
    forge test --evm-version osaka --match-contract JobEscrowDeployedTest --match-test test_job
```

Run on 2026-12-27: the first command passes 13 tests of the decoder and 30
under the policy, these 28 and two of the policy's own on a decoder's answers;
the second passes the 28 on the deployed code. Without the variable the
deployed ones are skipped, so CI runs the first command's.

**That it bites.** 31 breaks, one at a time, on 2026-12-27, each a rule of the
decoder dropped or moved by one: both lists, both halves of the evaluator's
rule, the hook, the job's end and its longest life, the one encoding of each of
the three calls, the token named at `fund`, every other function admitted and
`reject` alone admitted, `claimRefund` refused, a call shorter than a selector,
the hash with a value, an answer as an order, the lists' bound, zero on a list,
and each check of `checkConfig` and of the constructor. Each fails a test.

**A call paid from the operation's own approval (#674).** The policy's half is
held here, by `test_asApproved_*` in `contracts/test/VenueCallPairing.t.sol`,
where a decoder says whatever the test wants, and by
`test_poolRules_theLargestAmountIsAnAmount`, where the agent writes the largest
amount itself, and the largest time in a word the owner left free. 19 breaks on
2026-12-27, one at a time [V]: a rules decoder that takes its time from the
agent's word; the amount or the
mark taken for the whole answer; an order let to give it; no approval asked
for; an approval that pays twice; the venue taken for the spender; the token's
limit and payee list not asked for; the mark kept as a time; a Safe's approval
or an increase noted, an increase or a withdrawal that leaves the note; the
note of any token, of any spender, or kept past its operation; a withdrawal not
taken for one; `fund` priced at nothing, or answered without the mark.
18 fail a test. The one that fails none is the note kept past its operation: an
operation is refused unless it withdraws what it approved, and the withdrawal
clears the note, so an accepted one ends with none. The key by operation is the
second line there.

**What it does not cover.** The deployed code runs behind a proxy of the test's
own, with the test's token: the deployment's state, its admin and Arc's USDC are
not exercised, and nothing was sent to a chain. Whole operations of this venue
are read by the ERC-7562 gate from the CLI's test
([below](#jobs-paid-through-an-escrow-job)). What an evaluator or a provider
does with a job is theirs.

## Contracts: payment channels

`contracts/test/X402Channel.t.sol` holds `X402ChannelDecoder` on its own
(`X402ChannelDecoderTest`), and with `VoucherValidator` under the policy, with a
Kernel account and a mandate whose venue is a channels escrow
(`X402ChannelTradingTest`). The escrow, its collector and the token there are
stand-ins written from the verified source of those deployed.
`X402ChannelDeployedTest` runs the same tests a second time on the escrow's and
the collector's code from Base Sepolia, refused unless its hashes are
`0xbaeca2aab3b55b232145a81b38b687084b986131651ea91da9e2c9f78e976145` and
`0x0c2cfe8840e964588598801e8d109593fdc57e16d85f214653139c79186d1f3b`, and one more
on the code of Kernel deployed there.

| Test | What must hold |
|---|---|
| `test_channelDecoder_*` (13) | each rule of a deposit at its boundary, its one encoding, the two calls of a withdrawal, every other function refused, the hashes against the escrow's own, the longest list inside the gas bound, no opcode that validation may not run |
| `test_channel_aVoucherIsHeldToTheCharge`, `..._theDepositsASignatureLists`, `..._theDepositsAreTheMandates`, `..._aVoucherRestsOnSixteenDepositsAtMost` | a voucher is good up to the deposits charged and one unit more is not; none counted twice, out of order, of another channel, unregistered or of another permission; seventeen are too many |
| `test_channel_whatTheSignatureSays`, `..._noVoucherIsGoodOnEveryChain` | each field of the signature changed; a hash that is no voucher; another escrow; every shorter form; Kernel's form for every chain, with the key's own signature of it |
| `test_channel_aRevokeStopsVouchersAndTheOwnerWithdraws`, `..._aPauseStopsVouchersAlreadyGiven`, `..._aVoucherLivesInTheMandatesWindow`, `..._anInvalidatedPermissionVouchesForNothing`, `..._aPermissionOfAnotherSignerOrPolicy`, `..._theDecodersCodeIsPinned` | what ends a voucher already given |
| `test_channel_theAgentWithdraws`, `..._theSellerRefunds`, `..._theRecordOfADepositIsNotGivenBack`, `..._aDepositNeverBroughtIn`, `..._depositsOfTwoPeriods` | what comes back, and that no charge does before the period turns |
| `test_vouchers_*` (4) | the module lets no operation through, and as root none of the owner's; the owner takes it out, and what its constructor refuses |

```sh
cd contracts
forge test --evm-version osaka --match-path test/X402Channel.t.sol --match-test 'test_channel|test_vouchers'
FORK_BASE_SEPOLIA_RPC_URL=<an RPC of Base Sepolia> \
    forge test --evm-version osaka --match-contract X402ChannelDeployedTest --match-test 'test_channel|test_vouchers'
```

**That it bites.** 35 breaks of the two contracts, one at a time, on 2026-12-28:
34 fail a test. The last was a condition another one already held, and was taken
out of the source.

The rules of both contracts are also proven, for any words and not for the
values a test picks: "Beyond fuzzing: proofs of the payment channels", below.

**What it does not cover.** The deployed code runs with the test's token: the
deployment's own state and USDC's own code are not exercised there. No
mandate has a channel on any network yet. That the scheme takes the word of such
an account was tried on Base Sepolia on 2026-12-27, with a Kernel account signing
by its owner's key and none of the contracts above: the channel was opened in
`0xa0ec172bc07b5f56975a7872dbebbef9be39ce44c5f05c78a3bf2ed3e6e0a6f0`, the scheme's
public facilitator found the voucher valid, and it claimed by it in
`0x9ab2ab139e92ce34799c13e0d711830bbd7e0207bc9f19477442686813f3e88a` [V the chain].

## Contracts: a venue's refund

`venueReclaim` (#674) makes a call at a contract the policy does not trust and
raises what an agent may still spend, so it is tested against a venue and a
decoder that say whatever the test wants (`contracts/test/VenueReclaim.t.sol`),
and against the job escrow with a Kernel account (`test_job_*Refund*` and
`test_job_paidAtTheSecondAttempt` in `contracts/test/JobEscrow.t.sol`, also on
the deployed escrow's code). The histories of the accounting model pay into a
venue and take its refunds as well, and are replayed on the policy against the
model's answers (`contracts/test/AccountingReplay.t.sol`;
[`ACCOUNTING_MODEL.md`](ACCOUNTING_MODEL.md), section 7).

| Test | What must hold |
|---|---|
| `test_reclaim_whatTheAccountReceived`, `..._nothingCameBack`, `..._theVenueRefuses` | what the account's balance grew by returns, at most what is recorded: more, less, nothing, a balance that fell, tokens sent elsewhere; the venue's own revert passed on |
| `..._whatWasNotPaid`, `..._ofTheVenueThatWasPaid`, `..._notUnderALaterInstallation` | a payment never made, of another token, at another venue, or of an earlier installation returns nothing |
| `..._inParts`, `..._paidTwiceInOneOperation`, `..._paidInTwoPeriods`, `..._inALaterPeriod`, `..._inTheNativeFace` | which of the four counts gets what: the last period's part first, a count only while it is in the period of the charge, the totals all of it |
| `..._onlyAVenueOfTheMandateAsPinned`, `..._thePartAlone` | a decoder the mandate does not name, one paused, one whose code changed, a caller that is not the account, and `PolicyRecords` called on its own address |
| `..._oneAtATime`, `..._theCallCarriesNoRight` | a refund asked for inside another's call; what a stranger can have the policy call, at the policy itself and at a token |
| `..._theRefundIsThePolicysOnlyCall`, and `test_parts_theViewsWriteNothingAndNeitherPartCanGo` with `testFuzz_parts_validationReachesTheRecordsOnly` in `contracts/test/PolicyParts.t.sol` | the policy calls the venue once, with no value, and asks the rest by `STATICCALL`; `PolicyRecords` has one `CALL` in its code, and no validation makes one |
| `..._aSumThatDoesNotFit` | a record at the top of its 128 bits |
| `testFuzz_reclaim_anyHistory` | 24 steps of payments and refunds of two jobs over any periods, against the rules of [`ACCOUNTING_SPEC.md`](ACCOUNTING_SPEC.md) (4.12) written out in the test: the count, the total and both records after each step, and the total equal to what went out less what was measured coming back |
| `test_job_aRefundAndAPaymentInOneBundle` | a refund's budget is not there for a payment judged in the same bundle, and is there for the next |

**That it bites.** 34 breaks on 2026-12-27, one at a time, each fails a test
[V]: the venue's pin, its code and its pause not asked; the lock not taken or
not released; a payment without a record, and a refund of nothing, let through;
more returned than recorded; the record not lowered, or its sum alone; the part
above its bound, never returned, or all of the refund taken for the part; the
total given the part; any period's count lowered, the token's and the native;
the native count given the whole and the native total the part; a later charge
that overwrites the record, a sum that is cut, a part never or always started
anew, the period not kept; the venue's answer or the policy's own balance taken
for the account's; the venue's revert swallowed; a record of any token, any
installation or any venue; the entry on no allow-list, and one a judge may own;
the venue called twice, and the token's word asked for by a `CALL`;
and the decoder's refund of any call and of any encoding. Two passed at first,
both in the native face for a job paid in two periods; the test has that case
since.

## Contracts: what a charge reads

Each storage slot read for the first time in a transaction costs 2,100 gas, so
the policy keeps what one call needs together (`PolicyStorage.sol`: `Allowed`,
`TokenState`, `TotalState`). What that rests on is tested in
`contracts/test/Totals.t.sol` and `contracts/test/PayeeProbes2.t.sol`:

| Test | What must hold |
|---|---|
| `test_anEntryIsUnlimitedOnlyWhereTheMandateLimitsNothing` | install marks an allow-list entry `unlimited` for a contract without a limit and for the policy itself, and not for a token with a limit or a contract with id limits |
| `test_probe2_validationRefusesAnUnmeteredEntryPlantedInStorage`, `test_probe2_validationRefusesAMeteredEntryWithoutALimitPlantedInStorage` | validation on its own: an entry without the mark is refused for a function that is not metered, and a metered function is refused on a token without a limit, whatever the entry says |
| `test_aChargeReadsNoSlotItDoesNotNeed` | a call to a contract without a limit reads no limit, and a token's total is read only where there is one |
| `test_tokenLimitAnswersItsSixWords` | what `tokenLimit()` answers keeps its shape, whatever the storage keeps beside it |

The tests that plant an entry in the policy's storage plant the one install
writes for a contract without a limit (`PLAIN_ENTRY`), so that the rule each
asks about is the only one that can refuse.

**That it bites.** Each of 23 changes made alone in a copy fails at least one
test: an entry marked `unlimited` where a limit stands, or never; install
without either of its two checks of an entry against the limits; validation
that does not ask for the mark, that takes a metered function without a limit,
or an id without one; a token's period marker not kept, not carried or shown in
`tokenLimit()`; a new period that does not start afresh; a total read where
there is none, never held, passed by one, not marked or set twice; a refund
that does not reach the total, or reaches another period's count.

## Contracts: recipes against the protocols' own code

`contracts/test/ProtocolRecipes.t.sol` runs four recipes of
[`docs/DAPPS.md`](DAPPS.md) on forks: what an owner puts on a mandate so
that an agent can use a protocol, and nothing else of it.

| Recipe | Chain forked | What the tests hold |
|---|---|---|
| Compound v3, by the allow-list | Base Sepolia | supply and withdraw are the account's; `supplyTo`, `withdrawTo`, `allow`, an amount over the cap and an allowance left open are refused; the market credits its caller, and refuses a borrow without collateral |
| Lido `submit`, by the allow-list | Ethereum | the stETH is the account's, the referral receives nothing; over the native cap, and the stETH's `transfer` and `approve`, are refused |
| An ERC-4626 vault (sDAI), by rules | Ethereum | deposit, redeem and withdraw for the account; for somebody else, `mint` and the share token's own functions are refused; the vault credits whoever is named |
| Circle's CCTP, by rules | Base Sepolia | a burn for the account's own address on the set chain is made and charged; another recipient, chain, fee, caller or form is refused; the messenger burns for whoever is named, and takes from its caller only |

Run on 2026-11-26: 12 tests pass. Without `FORK_BASE_SEPOLIA_RPC_URL` and
`FORK_ETHEREUM_RPC_URL` they are skipped, so CI runs none of them.

**That it bites.** Seven loosenings, one at a time, and each fails a test:
the bridge's recipient, chain and fee left open; the vault's receiver on a
deposit and on a redeem; `supplyTo` in the place of `supply` on Compound's
list; the stETH's `transfer` on Lido's list.

**What it does not cover.** One market, one vault and one direction of the
bridge, each at one block of a fork. The protocols are upgradeable or
governed: what a function does with its arguments can change, and a
mandate's rules do not follow it. Nothing was sent to a chain.

### Fourteen more recipes, on a fork of Ethereum

`contracts/test/MoreRecipes.t.sol` runs the recipes of
[`docs/DAPPS.md`](DAPPS.md) that had been written down from a reading of
the protocols' sources and had no test.

| Recipe | What the tests hold |
|---|---|
| Lido's wrapper, by the allow-list | ether sent to wstETH is staked and wrapped for the account; `unwrap` and `wrap` act on it; the wstETH's `transfer` and `approve`, the stETH's `transfer`, an allowance left open and more ether than the cap are refused; the wrapper credits its caller |
| ether.fi, by the allow-list | `deposit()` credits eETH to the account, weETH's `wrap` and `unwrap` act on it; over the native cap and the eETH's `transfer` are refused |
| Rocket Pool, by the allow-list | `deposit()` mints rETH to the account, `burn` pays it ether; over the native cap and the rETH's `transfer` are refused |
| EigenLayer, by the allow-list | `depositIntoStrategy` credits the strategy's shares to the account; `delegateTo` is refused |
| Sky's staking rewards, by the allow-list | `stake`, `withdraw`, `getReward` and `exit` act on the account, and where the farm's period is running a payout is required; over the cap is refused; the farm credits its caller |
| Curve's 3pool, by the allow-list | an exchange, liquidity added and removed, each to the account; a least received of nothing is accepted, and the token's budget stops the fourth trade |
| Compound v3's rewards, by the allow-list | `claim` pays the account, also when a stranger calls; `claimTo` is refused by the mandate, and by the rewards contract from a stranger |
| Aave V3's `repayWithATokens`, by the allow-list | the account's debt falls by what its aTokens pay; a borrow is refused |
| Morpho Blue, by rules | a supply for the account and a withdrawal to it in the pinned market; another beneficiary, another market, callback data, over the cap, `setAuthorization` and `borrow` are refused; Morpho credits whoever is named |
| Two ERC-4626 vaults (a MetaMorpho vault, sUSDS), by rules | a deposit and a redeem for the account; for somebody else and to somebody else are refused |
| Lido's withdrawal queue, by rules | a request owned by the account, charged in stETH; another owner and two amounts in one call are refused; the queue gives the request to whoever is named |
| The Base bridge on Ethereum, by rules | a token locked for the account's own address on Base, charged; another recipient, another token on the other side, more gas, extra data and over the cap are refused |
| Aave V3's `repay`, by rules | the account's own debt repaid, charged; somebody else's debt, over the cap and a borrow are refused |
| Compound v3's `supplyTo` and `withdrawTo`, by rules | a supply for the account and a withdrawal to it; for somebody else and to somebody else are refused |

One more test holds a limit of the mandate itself: a function of a token's
own (Lido's `submit` on stETH) and a limit for that token are not installed
together.

Run on 2026-11-27: 25 tests in 16 test contracts pass. Without
`FORK_ETHEREUM_RPC_URL` they are skipped, so CI runs none of them.

**That it bites.** Nineteen loosenings, one at a time, and each fails the
refusal it aims at. By rules, with a word left to the agent: Morpho's
beneficiary, its market's loan-to-value and the receiver of a withdrawal; a
vault's receiver on a deposit and on a redeem; the owner of Lido's request;
the bridge's recipient, its token on the other side and its gas bound;
whose debt Aave's `repay` pays; Compound's beneficiary and receiver. By the
allow-list, with one more entry or a wei more: the stETH's and the eETH's
`transfer`; EigenLayer's `delegateTo`; Compound's `claimTo`; Aave's
`borrow`; a wei more on Sky's cap; a wei more on Curve's budget. Two
further loosenings cannot be made at all: with the `transfer` of wstETH or
of rETH on the list, the policy does not install the mandate, as a transfer
is listed only for a token with a limit.

**What it does not cover.** One pool, market, vault, farm or strategy of
each protocol, at one block of a fork. Compound paid no rewards on the
markets read on that day, so the amount earned in its claim test is a
stand-in for the market's answer (`vm.mockCall`); the payment is the
rewards contract's own. Claiming a finalized withdrawal from Lido's queue,
the far side of the Base bridge, and a payout at a Sky farm whose period
has ended were not run. Rocket Pool's deposit pool is read from its storage
contract at the fork's block and changes with its upgrades. The protocols
are upgradeable or governed, as above. Nothing was sent to a chain.

### Further recipes: two-step withdrawals, a position, more pools and vaults

`contracts/test/FurtherRecipes.t.sol`, on a fork of Ethereum.

| Recipe | What the tests hold |
|---|---|
| Lido's claim, by the allow-list | after the finalization the agent claims the account's request and the ether is the account's; `claimWithdrawalsTo` is refused; before the finalization the claim is accepted by the mandate and pays nothing; the queue refuses a stranger's claim and pays the owner |
| EigenLayer's withdrawal, by the allow-list | the agent queues the account's shares and, after the delay, completes the withdrawal: the stETH is back in the account; before the delay nothing is paid; `delegateTo` is refused; the field that names a withdrawer is ignored, and nobody else completes the withdrawal |
| ether.fi's withdrawal: the request by rules, the claim by the allow-list | a request owned by the account, charged in eETH; a request for somebody else and one over the cap are refused, and the pool gives the request to whoever is named; after the finalization the agent claims and the ether is the account's; the request's `transferFrom` and a request by the allow-list are refused; a claim by anybody pays the request's owner |
| A Curve crypto pool (tricrypto2), by the allow-list | WETH for USDT, to the account; the form with a flag for native ether is refused |
| A Curve stableswap-ng pool, by the allow-list | USDC for PYUSD, to the account; the form with a receiver is refused, and the pool pays whoever that form names |
| A Uniswap v3 position, by rules | `mint` for the account in the set pool and range, the first token charged and the second within its bound; all of it taken out and collected to the account; a position for somebody else, another token, fee or range, more than a bound or the cap, a collection to somebody else, `increaseLiquidity` and the position's own `transferFrom` and `approve` are refused; the manager adds a caller's tokens to anybody's position |
| Three more vaults (Yearn v3, Aave's wrapped aToken, staked USDe), by rules | a deposit and a redeem for the account; for somebody else and to somebody else are refused |

Run on 2026-11-27: 17 tests in 9 test contracts pass. Without
`FORK_ETHEREUM_RPC_URL` they are skipped, so CI runs none of them.

**That it bites.** Thirteen loosenings, one at a time, and each fails the
refusal it aims at while the recipe's other tests pass. By rules, with a
word left to the agent or a unit more: the position's recipient, its second
token, its fee and its lower tick; a wei more of the second token's bound
and a unit more of the first token's cap; the recipient of a collection;
the recipient of ether.fi's request. By the allow-list, with one more
entry: Lido's `claimWithdrawalsTo`; EigenLayer's `delegateTo`; the crypto
pool's form with a flag for native ether; the ng pool's form with a
receiver; ether.fi's request beside its claim. The three vaults run the
rules whose loosenings are counted above.

**What it does not cover.** Lido's finalization is made in the test in
Lido's name, for every open request and with no discount; a finalization
at a discount, and Lido's bunker mode, were not run. ether.fi's is made
in the name of its admin contract. EigenLayer's delay is
passed by moving the fork's block number, and that one step runs under
Cancun's rules, because forge 1.8.5 stalls after such a move under Osaka's;
there the account's P-256 check goes through the verifier contract on the
chain in place of the precompile. A slashed or delegated staker's
withdrawal was not run. At Uniswap: one pool, one range across all prices,
and no fees earned between the mint and the collection. Staked USDe with a
cooldown set was not run. Aave's reward claims stay untested: no emission
was live on the pool's reserves that day. Nothing was sent to a chain.

## Rust

### The withdrawn mark (#316)

A deployments file marks a module as withdrawn
([`DEPLOYMENTS.md`](DEPLOYMENTS.md#withdrawn-modules)). Each rule that
follows from a mark was broken once, alone, and the tests run [V
2026-12-05]:

| The rule, broken | Caught by |
|---|---|
| the phone installs a mandate on a withdrawn policy or signer | `a_mandate_is_not_installed_on_a_withdrawn_policy`, `nor_with_a_withdrawn_signer_decoder_or_judge`, `a_mark_in_the_file_is_a_refusal_on_the_screen` |
| the phone installs a key on a withdrawn validator; hands the root to one (two breaks) | `a_key_is_not_installed_on_a_withdrawn_validator_and_the_account_is_not_handed_to_one` |
| the phone takes a withdrawn decoder of rules; of a trading venue; a withdrawn shape judge (three breaks) | `nor_with_a_withdrawn_signer_decoder_or_judge` |
| no warning for a call to a withdrawn module | `a_call_to_a_withdrawn_policy_carries_the_warning` |
| no warning for a mandate continued from a withdrawn policy | `a_rotation_off_a_withdrawn_policy_goes_through` |
| the build's facts do not take the file's marks | `a_mark_in_the_file_is_a_refusal_on_the_screen` |
| the reader takes a mark for an address the file does not record; the build script does; the build script takes a reason of any length (three breaks) | `the_marks_are_read_and_a_file_with_a_bad_one_is_refused_by_the_reader_and_by_the_build` |
| the marks a tool goes by leave out its build's, so that an older file hides a mark of the release; leave out the file's (two breaks) | `the_tools_go_by_the_builds_marks_and_the_files`; the second also by `a_withdrawn_module_is_not_used_and_takes_no_new_mandate` |
| the CLI sends the agent's operation through a withdrawn policy; installs a mandate with a withdrawn module; creates an account with one; lets a first operation create one on a withdrawn validator; prints no notice for a module the account still has; none for a module the config names; does not mark the installed policy in `permission show`; does not take the file's own marks (eight breaks) | `a_withdrawn_module_is_not_used_and_takes_no_new_mandate` (`anvil_cli`) |
| the deploy script does not carry the marks into the file it writes; carries them without their reasons (two breaks) | `test_theWithdrawnMarksAreCarriedIntoTheNewFile` |
| a mark need not be on `DEPLOYMENTS.md` | `test_aWithdrawnMarkMustBeOnThePageWithItsReason` |

The phone's tests are `mobile/owner-core/tests/withdrawn.rs`. They read
the build script itself as a module, so the script that guards an app's
build and the reader the tools use at run time are held to the same
answer on each bad file.

One line is read and not tested. The CLI hands its build's marks to
`withdrawn_with` in `load_deployments`; with an empty set handed over
there, no test fails, because no file a build embeds has a mark for a
test to meet [I: by the construction of the tests; the function itself is
held by the two breaks above].

### Gas in a token, through another party's paymaster (#291)

`a_token_paymaster_takes_the_gas_in_its_token`, in the CLI's local-chain
suite, runs the CLI's token-paymaster path (`GAS_TOKEN_PAYMASTER`) against
a stand-in, `contracts/test/TokenPaymasterStandIn.t.sol`: a token that is
also its own paymaster and takes the operation's most cost in validation,
from the account's slots only, so that its operations pass the suite's
ERC-7562 gate unstaked (it returns no context). The test holds:
- the refusal before signing at a zero allowance, naming the paymaster and
  the token, with no block mined;
- the owner's operation (`op send --root`) and a sponsored one going
  without it;
- an agent's operation going with it, with the line that names the token
  and the allowance left, and `paymasterAndData` carrying the paymaster,
  200,000 gas for its validation and 35,000 for `postOp` (its
  `additionalGasCharge` of 20,000 and the CLI's margin of 15,000);
- what moves then: the token leaves within the allowance, and the
  allowance falls by what was taken, while the account's ether and the
  mandate's native budget stay as they were.

Each assertion was broken once on 2026-12-01 (UTC), and the test failed each time [V]:

| Break | Where | The assertion that failed |
|---|---|---|
| the CLI's `postOp` margin set to 0 | `chain.rs` | the `postOp` gas: 20000, not 35000 |
| the refusal at a zero allowance removed | `chain.rs` | the refusal: the CLI went on with "0 left" |
| the paymaster used for every path, not the agent's only | `chain.rs` | the owner's operation, sent with it and refused for the allowance |
| the policy counts the gas even when a paymaster pays | `AgentPolicy.sol`, fixtures rebuilt | the native budget: 10612338301700000, not 9624690494400000 |
| the stand-in takes the token without spending the allowance | the stand-in, fixtures rebuilt | the allowance left: 10000000, not 8590416 |

Its four operations get the gate's verdicts with the P-256 precompile
allowed; the two through the stand-in pass unstaked [V `check-run.mjs
--gate` on the test's traces, 2026-12-01].

### Transfers at Circle's Gateway (`gateway`)

`gateway_transfers_under_a_mandate`, in the CLI's local-chain suite, runs
the `gateway` commands and `order vouch` against the decoder built from
this repository and three stand-ins: Circle's wallet
(`GatewayWalletStandIn`, `contracts/test/GatewayIntentDecoder.t.sol`), its
minter (`GatewayMinterStandIn`, `contracts/test/GatewayMinterStandIn.t.sol`,
written from Gateway's `Mints.sol` and `Attestations.sol`), and its API, a
local HTTP server in the test that asks the account `isValidSignature`
through the wallet stand-in, as Circle's enclave asks it, and signs its
attestations with a key of its own, which the minter stand-in takes. The
API stand-in turns hostile on demand: an attestation of another recipient
or another amount, a set of attestations, a 400 that is not about the
signature, a fee estimate above any cap, and a refusal of the signature
once before an answer. Each new rule of the CLI was broken once, alone, on
2026-12-19 (UTC), and the test failed each time [V]:

| The rule, broken | Where | The assertion that failed |
|---|---|---|
| a transfer to a recipient no route names goes on to the decoder | `gateway.rs` | the CLI's refusal before signing; the decoder's `RecipientNotListed` came instead |
| a fee cap above the route's goes on | `gateway.rs` | the CLI's refusal of `--max-fee 2010001`; the decoder's `FeeAboveTheCap` came instead |
| `--vouch-for` above the venue's `maxLife` taken | `gateway.rs` | the refusal of `--vouch-for 3601`: the transfer went through, since the policy counts the life from the registration's block, a second after the CLI read the chain's time |
| Circle's attestation not compared with the registered spec | `gateway.rs` | the refusal of an attestation of another recipient: it was printed for a mint |
| a set of attestations not refused as one | `gateway.rs` | the refusal naming a set; the magic was refused as not Gateway's instead |
| `gateway mint` takes an attestation of any spec | `gateway.rs` | the refusal of the hostile attestation: it was minted to the other recipient |
| the minter's domain not compared with the spec's | `gateway.rs` | the refusal of another domain; the minter's own revert came instead |
| the mint's caller not checked | `gateway.rs` | the refusal of a mint another caller holds; the minter's revert came instead |
| the attestation's block height not checked | `gateway.rs` | the refusal of an expired attestation; the minter's revert came instead |
| a minted spec not found before the mint | `gateway.rs` | the second mint's refusal; the minter's revert came instead |
| a deposit where the owner allows none goes on to the decoder | `gateway.rs` | the CLI's refusal; the decoder's `DepositsNotAllowed` came instead |
| `--dry-run` ignored | `gateway.rs` | the dry run's `sent: false`: it registered and sent |
| `order vouch` signs an order the policy does not hold registered | `order.rs` | the refusal before the agent's key signs; the account's no came after it |
| no second request after Circle refuses the signature | `gateway.rs` | the transfer after one refusal of the signature failed |
| the routes' tokens not among the venue's sold tokens | `agent.rs` | the allowance to the wallet at install: 0, not one budget |
| `routes` taken on a venue of another kind | `agent.rs` | the refusal of `routes` on a venue of rules |
| the wallet's balance not checked before signing | `gateway.rs` | the refusal with nothing in the wallet: the transfer was registered and charged |
| the deployments file's `gatewayIntentDecoder` not taken without a code hash | `agent.rs` | the decoder the file names still asked for its `codeHash` |

Its ten operations, the registrations of the transfers and the deposit
among them, pass the gate of `check-run.mjs` with the P-256 precompile
allowed [V `--gate` on the test's traces, 2026-12-19].

**The phone's review of the same venue.** `mobile/owner-core/tests/gateway.rs`
holds the rows and the refusals, and
`the_phone_reads_a_gateway_config_as_the_decoder_does` (`anvil_cli`) puts
300 configs from a seed to the phone's reader (`gateway_terms`) and to the
decoder's `checkConfig` on a local chain: 92 are taken by both, 22 by the
phone alone, each with a token the wallet does not take (which a phone
cannot see and the CLI asks the chain about), 186 by neither, and none by
the decoder alone. Under each config both take, an intent along its first
route at the fee cap the phone shows is judged and charged its value and
that fee, and one unit more of fee is refused [V 2026-12-19]. Each rule of
the review was broken once, alone, and a test failed each time [V
2026-12-19]: a minter, a chain, a token the mandate does not limit, a
token with a payee list, and a fee cap above the token's `maxPerOp`, each
let through (`a_route_the_build_cannot_vouch_for_is_refused`); a lifetime
above an hour, seventeen routes, a route without a minter or a token
there, a route twice, and bytes that are not the canonical encoding, each
read (`a_config_the_decoder_refuses_is_refused`); the listed recipient not
in bold, no allowance row for the deposits, no warning that an accepted
transfer completes, none on the account's own address on the destination,
and the zero recipient shown as an address
(`a_gateway_mandate_is_shown_route_by_route`).

**What it does not cover.** Circle's real API, enclave and attestation
signer: the request and the answer are as Circle's OpenAPI and its
ERC-1271 how-to give them, and the test makes no live request. That
Circle takes the account's 70 bytes is shown by the live transfer of
2026-12-19, made with these commands
[V [`CIRCLE.md`](CIRCLE.md#gateway-both-ways-between-base-sepolia-and-arc-testnet-2026-12-19)]. The
destination is the same local chain, under the same mandate; the check
that a route's account exists on the destination with the owner's root
(#283) is not made by the CLI. The period's margin (an intent ends 15
minutes before the period) runs in the test only far from a period's end.

### Jobs paid through an escrow (`job`)

`jobs_paid_through_an_escrow_under_a_mandate`, in the CLI's local-chain suite,
runs `job open`, `job fund`, `job refund` and `job show` under a mandate whose
venue is a job escrow, with the policy and the decoder built from this
repository ([`JOB_ESCROW.md`](JOB_ESCROW.md)). It holds:

- **the owner's step**: the install gives the escrow no allowance, and
  `permission allowance` says there is none to give; each term the decoder or
  the config refuses is refused with its reason;
- **a job's life**: opened for the longest life allowed and charged nothing,
  paid exactly its price through an allowance that is gone after the
  operation, done, and its provider paid on the evaluator's word; a second one
  that ends unanswered, whose price comes back through the policy to the
  account and to the budget, and pays another job;
- **a refund that returns the tokens alone**, and says why: under a mandate
  without `venueReclaim`, and of a job the account paid without the mandate;
- **what the commands refuse before anything is sent**: a party the mandate
  does not list, an evaluator that would judge its own job, a life outside the
  bounds, a price other than the agreed one in either direction, another
  client's job, one with a hook or with parties of other lists (the escrow's
  own record is changed, a field at a time, into what a job of the owner's or of
  an earlier mandate could be), and a mandate or a balance that
  could not pay it;
- **what the mandate refuses**: a price over the cap of one operation, and one
  over what the period has left;
- **a description written to disturb a terminal**, which is shown as codes.

The escrow is the stand-in of the contracts' tests. With `JOB_ESCROW_CODE`
naming a file that holds the code of the one deployed on Arc testnet (the
test's comment has the command that reads it), the same test runs on that code,
refused unless its hash is
`0x7054f89cadf92af85003313db92e9b29ef670ee2c7a20b5295cdddf66ecaa4b3`. Its source
names no licence, so the code is not kept in this repository, and CI runs the
stand-in. Both pass [V 2026-12-27].

**That it bites.** Each of 36 rules was broken once, alone, on 2026-12-27, and
the test failed each time [V]: 30 in `job.rs` (every refusal above, `--nonce`
ignored, the job's number taken from another client's event, the allowance not
taken back, a job shown as refundable before its end, the description shown as
written), 5 in `agent.rs` (the terms a venue of this kind must and must not
have, and the two lists as lists), and the two lists swapped in
`mobile/owner-core/src/kernel.rs`. Two of them passed at first, a job shown as
refundable before its end and `job` at a venue of another kind; the test holds
both since.

The refund's way through the policy came with nine more, on the same day, each
caught [V]: the function or the contract of the mandate's entry not compared, a
job the mandate did not pay asked for through the policy, the policy never
asked, what it gave back not read, no reason printed for a charge that stays,
the warning at the payment missing or given always, and the entry refused in a
config. The second passed at first: the test had a mandate without the entry,
and has one with the same function of another contract since.

Its fourteen operations, the five openings, the four payments and the three
refunds among them, pass the gate of `check-run.mjs` with the P-256 precompile allowed
[V `--gate` on the test's traces, 2026-12-27].

**The phone's review of the same venue.** `mobile/owner-core/tests/jobs.rs`
holds the rows and the refusals, what the row on a job's charge says with
`venueReclaim` in the mandate and without it among them (6 breaks of that and of
where the entry is taken, on 2026-12-27, each caught), and
`the_phone_reads_a_job_escrow_config_as_the_decoder_does` (`anvil_cli`) puts
1,500 configs from a seed to the phone's reader (`job_terms`) and to the
decoder's `checkConfig` on a local chain, a fifth of them with one byte
changed: 586 are taken by both, 913 by neither, none by the phone alone, and
one, with a changed byte, by the decoder alone, since the phone reads the
usual encoding only. Under each config both take, a job for every provider and
every evaluator the phone shows is judged and may open no earlier than its end
less the life the phone shows; one for an address the phone does not show is
refused [V 2026-12-27]. Each of 32 rules of the review was broken once, alone,
and a test of `jobs.rs` failed each time [V 2026-12-27]: 11 of the reader's, 9
of the refusals and the allowance's warning, 11 of the rows and the warning
beside them, and the two lists swapped in the config the CLI builds.

**What it does not cover.** The escrow's proxy, its admin and Arc's own USDC;
a price raised between the command's reading and the operation, which the
contracts' tests hold; a real network, since the decoder is deployed on none;
and a request read by a phone: the review runs as the core's tests run it, and
no build knows a decoder of this kind yet.

### Requests paid through a payment channel (`channel`)

`requests_paid_through_a_payment_channel`, in the CLI's local-chain suite, runs
`channel pay`, `channel show`, `channel withdraw` and `owner add-vouchers` against
a server that keeps to the scheme's rules: it checks the payment as the scheme
says, asks the account about each voucher, brings deposits in and claims on chain
([`X402_CHANNELS.md`](X402_CHANNELS.md)). It holds:

- **the owner's steps**: each term the decoder or the config refuses is refused
  with its reason, and the validator of vouchers is installed once, for this
  policy and this signer;
- **the count**: requests paid by signatures charge the budget nothing; a charge
  below the price, a lost answer, a server that names no count, and one that names
  a false one, above what was signed or below what was claimed;
- **the money**: the seller claims what the vouchers allow and no more; a deposit
  that was never taken is sent again and charged once; what nobody claimed comes
  back in two steps, by the agent or by the owner;
- **the ends**: a revoked and a newly installed mandate, a second permission, the
  validator taken off and put back, and ended by `invalidateNonce`, the state file
  lost or damaged, and a channel paid into sixteen times;
- **what the command refuses before anything is registered**: a seller, a token, a
  network, a domain, a delay or a transfer method that is not the mandate's, a
  price above the limit, a deposit below the server's least, above the balance or
  above the cap, a permission of another signer than the validator speaks for
  whatever the deployments file names today, and a validator that no longer answers.

`the_validator_of_vouchers_comes_off_whatever_the_file_says_of_it` follows the
validator through its life on an account: withdrawn in the file, superseded by a
later instance, both on the account at once, ended by `invalidateNonce` and
installed again. `owner remove-vouchers` takes off every instance, and each command
says that the account has a withdrawn one for as long as it has it, and not after.

What goes wrong around a payment (#777) has tests of its own, each on a chain and
with a seller of its own:

- `a_run_of_channel_pay_charges_one_deposit_at_most`: a seller that refuses the
  first attempt and names its own count, so that the deposit just registered is
  not enough, or takes until that deposit has ended;
- `a_node_that_is_behind_charges_no_deposit_twice` and
  `a_node_that_stays_behind_ends_a_payment_uncharged`: a node that has not seen a
  deposit's registration, for a few answers and for good, and a deposit that is
  taken between two reads;
- `a_request_is_paid_from_the_channel_it_costs_least_in` and
  `a_waiting_deposit_is_sent_again_only_where_it_serves`: two channels with one
  seller, a seller whose least has risen, and a seventeenth deposit brought in
  late;
- `a_paid_answer_is_given_out_whatever_is_wrong_around_it`: headers that do not
  decode, a refusal in the body, a state file that cannot be written, a node that
  fails, a redirect, an option whose own offer has ended;
- `a_withdrawal_knows_what_it_does_not_know`: a state file older than the chain,
  another `--amount` than the one that waits, and a payment made while the
  withdrawal is sent.

With `CHANNEL_CODE` naming a folder with the escrow's and the collector's code from
Base Sepolia (the test's comment has the command that reads it), the same test runs
on that code. CI runs the stand-ins.

**That it bites.** 33 rules of `channel.rs` broken one at a time on 2026-12-28:
each fails this test or a unit test beside the code. Three more that no test
missed were found to repeat another rule and were taken out. The phone's review
of the venue was broken in 17 places the same day, and each fails a test of
`mobile/owner-core/tests/channels.rs`. The two tests of the validator fail on the
code before #776, and on each of its nine rules broken alone. The tests of #777
fail on the code before it, and each of its 34 rules broken alone fails one of
them or a unit test [V 2026-12-30]. No test holds that both signatures are made
before the deposit is charged: a key that fails between two signatures is not
something the local chain can show.

**The phone's review of the same venue.** `mobile/owner-core/tests/channels.rs`
holds the rows, the refusals and the module's installation and removal, and
`the_phone_reads_a_channels_config_as_the_decoder_does` (`anvil_cli`) puts 1,500
configs from a seed to the phone's reader (`channel_terms`) and to the decoder's
`checkConfig`, a third of them with one byte changed or added: 490 are taken by
both, 962 by neither, none by the phone alone, and 48 by the decoder alone, since
the phone reads the usual encoding only. Under each config both take, a deposit for
every seller the phone shows is judged at the longest delay it shows, and one at a
longer delay or for another seller is refused [V 2026-12-28].

### What the policy booked, it announces (#702)

`X402Authorized` and `OrderRegistered` are emitted in validation, where the
policy charges, and nowhere else. What holds it:

- **`contracts/test`**, through the real EntryPoint and Kernel: an operation
  that registers and then fails in execution leaves its event, before the
  EntryPoint's `BeforeExecution`; each registration of an operation has one
  event with its own terms; a refused one, and the account's own call of
  `x402Authorize` or `orderRegister`, have none
  (`test_x402_aPaymentIsAnnouncedWhereItIsBooked`,
  `test_x402_eachRegistrationOfAnOperationIsAnnouncedOnce`,
  `test_x402_whatIsNotBookedIsNotAnnounced`,
  `test_order_announcedWhereItIsBooked`,
  `test_order_whatIsNotBookedIsNotAnnounced`,
  `test_call_announcedWhereItIsBooked`).
- **The replay of the accounting model's histories**: the events of every
  accepted operation are its registrations, one each, in order, then its
  payments into the venue, as the orders they register; a venue's refund
  has its one event, with what returned
  ([`ACCOUNTING_MODEL.md`](ACCOUNTING_MODEL.md), section 7). An order a
  venue fills later is not in those histories: the tests above hold it.
- **The CLI's local-chain suite**, for `x402 payments` and `x402 reclaim`:
  the list and the failed operation, each under today's policy and under the
  code of the one before it
  (`tests/fixtures/policy-announcing-in-execution.json`), and operations of
  two permissions in one bundle, both registering the same authorization.

**That it bites.** Each rule was broken alone on 2026-12-27, and a test
failed each time [V]:

- 8 in the contracts: a payment announced in execution again, in both
  places, before its budget is checked, with its window the wrong way round;
  an order announced in execution again, or before it is judged; a judged
  call not announced; and, of #717, a `SafeNonceAssert` without code taken;
- 18 in the CLI: every policy, or none, taken to announce in execution; a
  failed operation read under today's policy, or not read under an earlier
  one, by the list and by the reclaim; what today's policy announced not
  taken as booked, and what an earlier one announced taken as booked whoever
  called; a whole bundle given its first operation's permission, one call
  answering for two events, a permission named where the calls cannot be
  read, or nothing said there; the events of another bundle, another sender,
  another contract, or from before the registration taken in, and an
  operation that ended before any execution began; a reclaim matched by its
  terms alone, or not matched where the permission is not known.

**What it costs.** Validation of a registration, measured cold
(`test_measure_validationGas_*`): a payment 92,196 gas, 3,044 more than
before; an order 154,037, 5,398 more; a call, a transfer and a Safe's
transaction cost what they did [V 2026-12-27]. The two validations pass the rule checker of a bundler that enforces ERC-7562
([`scripts/erc7562`](../scripts/erc7562/README.md), traces 20 and 21).

**What it does not cover.** The instances on the test networks from before
2026-12-31, which emit the two events in execution; and a node that leaves
events out of its answers.

### Who a token may be paid to (#514)

A token's `payees` are a list or `"none"`, and no new mandate says "pay
anyone" ([`AGENT_CONFIG.md`](AGENT_CONFIG.md#who-a-token-may-be-paid-to)).
No contract changed: `"none"` is the policy's token without a payee list.
Four tests of the CLI's local-chain suite hold the rules:
`agent_lifecycle` (the refusals of `"anyone"` and of a token without
`payees`, at an install and a rotation, with the message),
`a_token_paid_to_nobody_is_moved_by_no_call_of_the_agents` (`"none"`
beside a transfer, a `transferFrom` and x402 refused, beside an approval
taken, and installed: the agent's transfer of the token and its x402
registration in it refused by the policy), `x402_pays_the_option_chosen_with_the_request_asked`
(a seller off the list passed over by `x402 fetch` and `pay_x402` with
the owner's command, `--add-payee` and the seller then paid), and
`a_review_narrows_a_mandate_to_what_the_agent_did` (a mandate installed
open by a root operation the test builds, since the CLI installs none so:
`permission show` names it, `--close-payees` closes it, the CLI rotates to
the result). The phone's are `mobile/owner-core/tests/payees.rs`. Each
rule was broken once, alone, on 2026-12-19 (UTC), and a test failed each
time [V]:

| The rule, broken | Where | Caught by |
|---|---|---|
| `"anyone"` installed | `agent.rs` | `agent_lifecycle` |
| a token without `payees` installed | `agent.rs` | `agent_lifecycle` |
| `"none"` installed beside a `transfer` or `transferFrom` of the token | `agent.rs` | `agent_lifecycle`, `a_token_paid_to_nobody_is_moved_by_no_call_of_the_agents` |
| `"none"` installed beside x402 in the token | `agent.rs` | `a_token_paid_to_nobody_is_moved_by_no_call_of_the_agents` |
| `"none"` refused beside an approval, too | `agent.rs` | `a_token_paid_to_nobody_is_moved_by_no_call_of_the_agents`, `a_review_narrows_a_mandate_to_what_the_agent_did` |
| a seller off the list passed over without the owner's command | `x402.rs` | `x402_pays_the_option_chosen_with_the_request_asked` |
| `permission show` names no token installed open | `chain.rs` | `a_review_narrows_a_mandate_to_what_the_agent_did` |
| `permission show --installed` names none | `chain.rs` | `a_review_narrows_a_mandate_to_what_the_agent_did` |
| an approval read as a transfer by `permission show` and `permission review` | `chain.rs` | `a_review_narrows_a_mandate_to_what_the_agent_did` |
| `--add-payee` writes no config after the rotation | `main.rs` | `x402_pays_the_option_chosen_with_the_request_asked` |
| `--add-payee` does not carry the counts | `main.rs` | `x402_pays_the_option_chosen_with_the_request_asked` |
| `--add-payee` takes a token paid to nobody | `agent.rs` | `a_token_paid_to_nobody_is_moved_by_no_call_of_the_agents` |
| `--add-payee` takes a token the mandate does not limit | `agent.rs` | `x402_pays_the_option_chosen_with_the_request_asked` |
| `--close-payees` closes a token the agent only approved to its spenders | `review.rs` | `a_review_narrows_a_mandate_to_what_the_agent_did` |
| `--close-payees` leaves a token without `payees` open | `review.rs` | `a_review_narrows_a_mandate_to_what_the_agent_did` |
| `--out` writes a proposal with an open list without `--close-payees` | `review.rs` | `a_review_narrows_a_mandate_to_what_the_agent_did` |
| the phone shows a token without a list beside its `transfer` or `transferFrom` | `owner-core/src/review.rs` | `an_open_list_beside_a_transfer_of_the_token_is_refused` |
| the phone shows a token without a list beside x402 in it | `owner-core/src/review.rs` | `an_open_list_beside_x402_is_refused` |
| the phone refuses an approval without a list as a transfer | `owner-core/src/review.rs` | `a_token_nothing_reaches_reads_as_paid_to_nobody` |
| the phone does not say "paid to nobody" | `owner-core/src/review.rs` | `a_token_nothing_reaches_reads_as_paid_to_nobody` |

Several sellers in one rotation, and a price asked without paying (#668):
`--add-payee` given more than once and `--add-payees <file>` are held by
two unit tests of `agent.rs` and by the local-chain test
`x402_quote_asks_a_price_and_pays_nothing_and_one_rotation_adds_several_sellers`,
which also holds `x402 quote`: every line of its answer for a seller of
nine options, that the seller got one request without a payment, that no
transaction was sent and no key opened, and then the three sellers quoted
payable and paid after the one rotation, a fourth refused by the policy.
Each rule was broken once, alone, on 2026-12-27 (UTC), and a test failed
each time [V]:

| The rule, broken | Where | Caught by |
|---|---|---|
| a token and address named twice told as listed already | `agent.rs` | `several_payees_are_added_as_one_is_and_one_refusal_refuses_all`, the local-chain test |
| one entry at fault skipped and the rest added | `agent.rs` | `several_payees_are_added_as_one_is_and_one_refusal_refuses_all`, the local-chain test |
| the zero address added | `agent.rs` | `several_payees_are_added_as_one_is_and_one_refusal_refuses_all`, the local-chain test |
| the entries added in another order than given | `agent.rs` | `several_payees_are_added_as_one_is_and_one_refusal_refuses_all`, the local-chain test |
| an empty file rotates | `agent.rs` | `a_payees_file_is_a_list_of_a_token_a_payee_and_a_name_that_may_be_left_out`, the local-chain test |
| an entry written as a bare list read by position | `agent.rs` | `a_payees_file_is_a_list_of_a_token_a_payee_and_a_name_that_may_be_left_out`, the local-chain test |
| a field the command does not know passed over | `agent.rs` | `a_payees_file_is_a_list_of_a_token_a_payee_and_a_name_that_may_be_left_out`, the local-chain test |
| the file's entries dropped | `main.rs` | the local-chain test |
| only the first `--add-payee` taken | `main.rs` | the local-chain test |
| the config written at a dry run | `main.rs` | the local-chain test |
| no config written after the rotation | `main.rs` | the local-chain test |
| a name of the file printed as it came | `main.rs` | the local-chain test |
| what is added not said before signing | `main.rs` | the local-chain test |
| the quote names the first option it can pay, not the cheapest | `x402.rs` | the local-chain test |
| an option whose signed offer ended quoted payable | `x402.rs` | the local-chain test |
| `--max-amount` not applied | `x402.rs` | the local-chain test |
| the payee list not looked at | `x402.rs` | the local-chain test |
| the cap per operation not looked at | `x402.rs` | the local-chain test |
| a signed offer not shown under its option | `x402.rs` | the local-chain test |
| an offer beside an answer that is no `402` not said | `x402.rs` | `a_quote_says_each_option_and_what_would_be_paid`, the local-chain test |
| a redirect not said | `x402.rs` | `a_quote_says_each_option_and_what_would_be_paid`, the local-chain test |
| a reason left out of the `--json` object | `x402.rs` | `a_quote_says_each_option_and_what_would_be_paid`, the local-chain test |
| an option not payable said payable in the object | `x402.rs` | `a_quote_says_each_option_and_what_would_be_paid`, the local-chain test |
| the seller's time to settle left out | `x402.rs` | `a_quote_says_each_option_and_what_would_be_paid`, the local-chain test |
| a seller's transfer method printed as it came | `x402.rs` | `a_sellers_words_in_a_reason_are_quoted_and_escaped`, the local-chain test |
| a seller's amount printed as its JSON alone | `x402.rs` | `a_sellers_words_in_a_reason_are_quoted_and_escaped` |

An id's open list in `permission review` (#605) is held by
`a_review_closes_an_ids_open_payee_list`: two ids installed open by the
same root operation of the test, one transferred to an address and one
left alone, then a second mandate with two ids of one contract. Each rule
was broken once, alone, on 2026-12-24 (UTC), and the test failed each time
[V]; with the config check's selector test off, the last row, two earlier
tests failed:

| The rule, broken | Where | Caught by |
|---|---|---|
| the review reads no id's list (the code before #605) | `review.rs` | `a_review_closes_an_ids_open_payee_list` |
| who an id went to is not read | `review.rs` | `a_review_closes_an_ids_open_payee_list` |
| an open id is not counted among the open lists | `review.rs` | `a_review_closes_an_ids_open_payee_list` |
| `--out` writes a proposal with an open id without `--close-payees` | `review.rs` | `a_review_closes_an_ids_open_payee_list` |
| an id closed to `"none"` beside a transfer of its contract that stays | `review.rs` | `a_review_closes_an_ids_open_payee_list` |
| an id that went to nobody closed to `"none"` beside another id's transfer | `review.rs` | `a_review_closes_an_ids_open_payee_list` |
| the config check finds no transfer beside `"none"` | `agent.rs` | `an_id_is_paid_to_a_list_or_to_nobody`, `a_token_paid_to_nobody_is_moved_by_no_call_of_the_agents` |

The MCP tool's answer is the error of the code `x402 fetch` runs, held by
the same test; the break of the message is caught there for both. The
policy's side, that a token without a list is reached by no call of the
agent's but a transfer listed on it, and by no x402 registration without
its domain, is the contracts' own (`test_payees_*`, the x402 tests) and the
installed run above; the phone's review against the policy's install,
open lists among the reasons it refuses more, is in
[the section below](#the-phones-review-against-the-policys-install).

### An allowance by another name (#589)

A direct `increaseAllowance` or EIP-2612 `permit` from the root key is named
in the review, and nothing else about it changes: refused where expert mode
is off, bold with a warning where it is on, and either call in another
shape (bytes before an address, a byte less or more) stays a call the core
does not decode. `owner-core/tests/allowance_names.rs` holds that. Each
rule was broken once, alone, in `allowance_named` and its caller
(`owner-core/src/review.rs`) on 2026-12-24 (UTC), and a test failed each
time [V]:

| The rule, broken | The test that failed |
|---|---|
| an address word with bytes before the address is read as an address | `another_shape_is_not_named` |
| a longer `increaseAllowance` is named too | `another_shape_is_not_named` |
| a longer `permit` is named too | `another_shape_is_not_named` |
| a permit's holder and spender are read the other way round | `a_direct_permit_is_named_with_its_holder` |
| a permit's holder is always "this account" | `a_direct_permit_is_named_with_its_holder` |
| a named call is signed with expert mode off | `a_direct_increase_allowance_is_named`, `a_direct_permit_is_named_with_its_holder` |
| a named call carries no warning | the same two |
| a permit of the largest number is shown as a number, not "unlimited" | `a_direct_permit_is_named_with_its_holder` |

### A removal that cannot read what it leaves behind (#780)

`permission revoke` and `permission rotate` take a venue's allowance back, or
refuse to leave it standing. That rests on reads, and a read that fails is no
answer: the operation ends there with nothing sent. `trading_orders_under_a_mandate`
puts a node in front of the chain that fails one question at a time (which venue the
installed mandate has, what allowance is left, what the decoder says of the config),
revokes with a config that names neither the venue's terms nor its token, and gives
the decoder terms it no longer takes: they stop what installs them, and the mandate
is still read and removed. `jobs_paid_through_an_escrow_under_a_mandate` holds the
last for another decoder.

An answer that is wrong is another matter than one that fails, and a rotation
decided three things by single answers (#837, #838, #841): whether the new
mandate counts on from the old one, whether the old guardian and pauses go with
it, and which allowances are taken back. `node_changing` gives the `k`-th read of
one view another answer and every other read the chain's, and the tests walk `k`
until the command no longer makes such a read. Each run must end in one of two
ways, refused with nothing sent or with what the honest run leaves:
`one_wrong_answer_about_the_old_mandate_changes_no_rotation` for the policy named,
the installation, the two answers for an ended one, the period and the guardian,
`safe_guarded` for a guardian and a pause that the node hides, and
`trading_orders_under_a_mandate` for the policy named, the venue's pin and the
decoder's spender, with `a_paymasters_allowance_comes_and_goes_with_its_mandate`
for a node that says no allowance is left.

| Rule broken | Caught by |
|---|---|
| an installation that is not shown starts the new mandate from zero | `one_wrong_answer_about_the_old_mandate_changes_no_rotation` |
| a policy that does not answer for an ended installation, the old one's or the new one's, starts it from zero | the same |
| the period the node names chooses whether the predecessor is named | the same |
| without the owner's two words, the guardian and the pauses the node shows are carried | the same |
| a module that is none of the new mandate's is taken as a pause | the same |
| the guardian the owner names is carried whatever the node shows | `safe_guarded` |
| the pauses the owner names are carried whatever the node shows | `safe_guarded` |
| a permission said to be installed with no policy leaves nothing to take back | `trading_orders_under_a_mandate` |
| a venue with no pin, by the node's answer, is passed over though a config names it | the same |
| the decoder's spender is not held against the policy's record | the same |
| a venue's allowance is set to zero only where the node shows one | the same |
| a config's own venues are not counted at the revocation of its permission | the same |
| a billing paymaster's allowance is set to zero only where the node shows one | `a_paymasters_allowance_comes_and_goes_with_its_mandate` | What is taken out of a printed text as a key is held by a
unit test beside `redact` in `chain.rs`: a URL with a line break or a space around it,
one the HTTP client writes anew, an empty one, and a test network's id, which is no
key.

Each rule was broken once, alone, on 2026-12-30 (UTC), and a test failed each time,
14 breaks [V]: a failed read of a venue, or of an allowance, counts as none; the
installed mandate's tokens are not looked at; an allowance is said to be left where
none is; refused terms stop every command, are installed, or are not said; a node
that does not answer is a refusal of the terms; a URL's surroundings are kept; a URL
is taken out only as the environment gives it, or only as the client prints it; an
empty URL is taken out of every text; a test network's id is taken for a key, and
any number for a network's id.

### One block behind a decision (#834)

The tool decides on what a node tells it, and every read of state behind one
decision is of one block, named by its hash. That block is held against the
chain before the key signs, before anything is handed over, before a report
prints and when the run ends; a run that was given no one block decides
nothing and ends `indeterminate`, with exit code 3
([`AGENT_CONFIG.md`, "One block behind every decision"](AGENT_CONFIG.md#one-block-behind-every-decision)).
The rule lives in one layer of the node's client, so that a read added later
cannot forget the block. The local-chain suite holds it in three ways.

**In every test.** The node a test's commands speak to is `node_watching` in
front of the chain. It answers as the chain does and notes each read of state
(`eth_call`, `eth_getCode`, `eth_getStorageAt`, `eth_getBalance`,
`eth_getTransactionCount`) that names neither a block's hash with
`requireCanonical` nor a number of its own. A test whose commands made such a
read fails when it ends, whatever it was about: a read that goes around the
layer fails the suite the day it is written. Two reads are let through by
name, since they are of the chain as it moves: the gas wallet's counts of its
own transactions, and the look at a token after an x402 payment was handed
over. `the_watching_node_names_a_read_of_no_block` holds the watcher itself.
Another program that reads through the same node is not the tool: the AgentKit
example asks for the account's balance and for the counter with a client of
its own, at the latest block, and the test that runs it takes those two reads
off the list and no other.

**The rule's own tests.**
`every_read_behind_a_decision_is_of_one_block_named_by_its_hash` records what
three reports and an operation ask of the node: one hash in all their reads,
the node asked for its latest block once and for its head never, and the
block of that hash asked for by its number after the last read, twice before
an operation is sent. `a_block_that_left_the_chain_is_decided_on_by_nobody`
answers that question with another hash, as a node does after the chain
reorganised (`node_reorganised`): at every look, where the tool's second run
ends the same and the code is 3 with nothing signed; at the first look only,
where the run the tool makes again goes through, once; between the signature
and the send, where nothing goes out and the tool does not sign again by
itself; under a report, which prints nothing of such a block; and under a
command that had printed, which says that its output is not to be relied on.
`a_node_that_takes_no_block_hash_is_decided_on_by_nobody` refuses every read
that names a hash, as a node without EIP-1898 does, and
`a_tool_call_gives_out_nothing_read_at_a_block_that_left_the_chain` holds the
same for a tool call of the MCP server.

**A node that is behind, and a node that refuses.** `node_a_block_behind`
gives, once an operation was included, the block before it as the latest:
the tests that put it under `job open`, `identity register`, `identity uri`
and `feedback give`
(`jobs_paid_through_an_escrow_under_a_mandate`,
`the_account_registers_itself_in_the_identity_registry_and_its_file_names_the_mandate`,
`the_agent_says_what_a_settled_payment_was_worth_with_the_payment_as_its_proof`)
end as with an honest node, since no block from before an inclusion is read
at. A channel's deposit is registered in one run and sent
in another, and the state file names the registration's transaction:
`a_node_that_is_behind_charges_no_deposit_twice` and
`a_node_that_stays_behind_ends_a_payment_uncharged` give the block before it
as the latest, for a while and for good, and
`a_deposit_without_its_transaction_is_not_charged_again` has the chain refuse
at the send a nonce that was free at the block read at.
`requests_paid_through_a_payment_channel` reads whether a deposit was taken
after the voucher was handed over, at a block taken anew. A read that the
node refuses is no answer to go on without:
`health_says_ok_of_no_mandate_it_did_not_read_whole` (a view of the policy)
and `gateway_transfers_under_a_mandate` (a token's symbol, which the listing
takes as empty where a token gives none) end with code 3.

| Rule broken | Caught by |
|---|---|
| a read that names the latest block goes to the node as it is | `every_read_behind_a_decision_is_of_one_block_named_by_its_hash`, and `agent_lifecycle` through the watching node |
| the hash is named without `requireCanonical` | `every_read_behind_a_decision_is_of_one_block_named_by_its_hash` |
| the block is not held against the chain before a signature | `a_block_that_left_the_chain_is_decided_on_by_nobody`, `every_read_behind_a_decision_is_of_one_block_named_by_its_hash` |
| nor before the send | the same two |
| a run that ended indeterminate is not made again | `a_block_that_left_the_chain_is_decided_on_by_nobody`, `a_tool_call_gives_out_nothing_read_at_a_block_that_left_the_chain` |
| it is made again as often as it ends so | `a_block_that_left_the_chain_is_decided_on_by_nobody` |
| an indeterminate ending exits with 1 | `a_block_that_left_the_chain_is_decided_on_by_nobody`, `a_node_that_takes_no_block_hash_is_decided_on_by_nobody`, `health_says_ok_of_no_mandate_it_did_not_read_whole` |
| a report prints its verdict before the block is held against the chain | `a_block_that_left_the_chain_is_decided_on_by_nobody` (`permission show`, `account status`), `jobs_paid_through_an_escrow_under_a_mandate` (`job show`), `requests_paid_through_a_payment_channel` (`channel show`) |
| a tool call's text is given out without the check at its end | `a_tool_call_gives_out_nothing_read_at_a_block_that_left_the_chain` |
| an inclusion raises no floor: the next call reads at the block before it | `a_tool_call_gives_out_nothing_read_at_a_block_that_left_the_chain` |
| a receipt that came at the second asking notes no inclusion | `a_tool_call_gives_out_nothing_read_at_a_block_that_left_the_chain` |
| the first read takes a block from before one the run knows | `a_node_that_stays_behind_ends_a_payment_uncharged` |
| a channel goes on at a block before a registration its file names | `a_node_that_is_behind_charges_no_deposit_twice`, `a_node_that_stays_behind_ends_a_payment_uncharged` |
| what is read after a hand-over is of the block before it | `requests_paid_through_a_payment_channel` |
| a nonce the chain refuses at the send is an error like any other | `a_deposit_without_its_transaction_is_not_charged_again` |
| a read the node refused is passed on as before, with no second asking and no mark | `a_node_that_takes_no_block_hash_is_decided_on_by_nobody`, `health_says_ok_of_no_mandate_it_did_not_read_whole`, `gateway_transfers_under_a_mandate` |
| a refused read that the command took for no answer leaves the decision standing | `gateway_transfers_under_a_mandate` |
| the chain's head is the node's, not the decision's block | `every_read_behind_a_decision_is_of_one_block_named_by_its_hash` |
| the chain's clock is the node's latest block, not the decision's | `every_read_behind_a_decision_is_of_one_block_named_by_its_hash` |
| nothing is held against the chain when a run ends | `a_block_that_left_the_chain_is_decided_on_by_nobody`, `a_tool_call_gives_out_nothing_read_at_a_block_that_left_the_chain`, `gateway_transfers_under_a_mandate` |

Each rule was broken once, alone, on 2027-01-02 (UTC), and a test failed each
time. Two went unnoticed at first: a block from before an inclusion read at
by a later call, and the clock taken from the node's latest block. The first
is now the last part of
`a_tool_call_gives_out_nothing_read_at_a_block_that_left_the_chain`, a server
behind `node_a_block_behind`, and the second a report that judges by the
clock (`permission spent`) among the three of
`every_read_behind_a_decision_is_of_one_block_named_by_its_hash`. The server
test, once written, failed on the code as it was: a receipt that the node
withheld at first and gave at the second asking noted no inclusion, so the
call after an operation read the mandate as of the block before it. That is
corrected, and its break is the eleventh row.

**What it does not cover.** A node that answers wrongly for the hash it is
asked: the rule makes the answers of one block, not true, and one wrong
answer at a time is the matter of the check that changes one answer
(#837, #838, #841 came from it). What is not of the decision's block by its
nature: the walks of the history by `eth_getLogs`, a gas estimate, a fee, a
bundler's and a paymaster's answers, and the waits that watch the chain move.
The time between the last check and the inclusion: the chain decides at the
inclusion what it decides, and the policy holds the operation to the period
it names. A reorganisation on a real network was not provoked; the stand-ins
answer as a node does after one.

### x402 with odd sellers and unreliable nodes (#781)

Two local-chain tests hold what `x402 fetch`, `quote`, `reclaim` and `payments`
do where the other side does not behave:

- `x402_an_odd_answer_charges_nothing_and_a_failed_payment_keeps_what_was_known`:
  sellers that list 65 options or 65 signed offers, that put an ended offer beside
  the one in force or one nobody signed, that redirect a POST (301, 302, 303 and
  307), that write line separators and marks of writing direction into every text
  they send, that hang up on the paid request, and that cut its answer short. The
  record of payments starts with a line cut inside a character, and once is a full
  disk (`/dev/full`, on Linux).
- `x402_a_node_or_a_token_that_does_not_answer_hides_no_payment_and_stops_no_reclaim`:
  a node without one transaction, one that refuses the search for failed
  operations, one that is behind its own logs, one that fails; a token that does
  not say whether an authorization was used, or gives no signing domain; and a
  permission that was removed.

`an_operation_the_native_budget_does_not_cover_is_refused_with_its_figures` holds
an operation priced again for a bundler, and
`a_config_that_can_no_longer_be_installed_finds_the_account_it_made` a config that
is good for reading and removing alone. Each rule was broken once, alone, on
2026-12-30 (UTC), and a test failed each time, 43 breaks [V]:

| The rule, broken | The test that failed |
|---|---|
| a long list of options, or of signed offers, is compared; 64 are refused | the odd answers |
| a URL with a user or a password is asked | the odd answers |
| a POST goes on as a GET; a GET stops at a redirect; a POST stops at a 307 | the odd answers |
| what was not followed is not said; a fragment is a redirect | the odd answers |
| an ended offer is taken before the current one | the odd answers, unit |
| an offer nobody signed is taken before a true one | unit |
| an offer nobody signed rules its option out | the odd answers, unit |
| a refusal's reason, a settlement, the server's id or its `maxTimeoutSeconds` is printed as it came | the odd answers |
| a character past 16 bits is written as one escape | unit |
| a cut line is not ended; a cut character refuses the record | the odd answers |
| a record that could not be written is not said to the model | the odd answers |
| a failed payment's id, status or settlement is not kept | the odd answers |
| a receipt of another payment is this one's in the CSV | unit |
| a transaction the node does not serve, or a refused search, ends the command | the unreliable nodes |
| a refused search is not said; the tool leaves it out, or the operations not read | the unreliable nodes |
| a silent token ends the list and the reclaim; its payment is reclaimed; the error does not name it | the unreliable nodes |
| a silent token is not noted | the unreliable nodes, unit |
| a node behind its logs is asked once | the unreliable nodes |
| a contradiction of the token's event is not noted | unit |
| a missing signing domain ends the list | the unreliable nodes |
| a missing signing domain is not noted | the unreliable nodes, unit |
| a removed permission ends the list, or is a budget of nothing | the unreliable nodes |
| an operation priced again is not judged again; the first signature is not named | the native budget |
| an account that is there is refused; one is made of a mandate nobody can install | the config |

### A host that reads no answer, and an edit during a rotation (#785)

`a_host_that_reads_no_answer_holds_up_neither_the_session_nor_the_phone` opens one
connection to a phone session, asks for the request 190 times, posts an answer after
that and reads nothing back: once an answer without the session's secret, once one
with it that is rejected. The session ends on its own timeout both times, and beside
such a host it still takes the phone's answer. With 500 requests that nobody reads it
ends before its time and says why.

`a_rotation_writes_the_config_over_no_edit_and_in_one_piece` saves another text over
the config when the rotation is sent, through a node that does it on
`eth_sendRawTransaction`: the edit stays, the rotation is on chain, and the error names
the payee to add. A file that cannot be written beside the config leaves the config
whole. Where nothing is in the way it is written, through a link too, with its mode.

A mandate for jobs or channels that could never pay is refused at the install, and a
rotation of a jobs mandate asks for no earlier config, in the two venues' own tests.

Each rule was broken once, alone, on 2026-12-30 (UTC), and a test failed each time, 19
breaks [V]: the `401` or the `400` is written in the session's loop; the answers nobody reads are not limited,
are not counted, or a few of them end the session; an edit is written over; the config
is written in place, loses its mode, or replaces a link to it; a mandate that can never
pay is installed, a job's `approve`, the registration's entry or a payee list is not
looked at, or one of the two venues is left out; the earlier terms are asked for all the
same; the venue's kind is taken from the deployments file alone, or from the new config
alone; and an allowance the owner gave the escrow is not looked for.

### A budget period of one second (#568)

The policy cuts an operation's window to its period's first and last
second and refuses a window whose first second is its last, so a mandate
with a period of one second installs and never validates (`Totals.t.sol`,
`test_aWindowOfOneSecondIsRefused`). The command line refuses what would
install it, and the phone's review refuses the install. Both read a
mandate of that period already on chain as before: the refusal is kept
with the command line's other install-only refusals, and in the review of
an install, outside `mandate_terms`. Each rule was broken once, alone, on
2026-12-25 (UTC), and a test failed each time [V]:

| The rule, broken | The test that failed |
|---|---|
| the phone's review shows the install of a mandate with a period of one second | `a_period_of_one_second_is_refused_at_install` (`owner-core/tests/totals.rs`), with "budget period is one second: Sign"; and `the_phone_reads_a_mandate_as_the_policy_installs_it`, with "no mandate with a period of one second was installed and not shown" |
| the command line builds a rotation to a period of one second | `trading_orders_under_a_mandate` (`anvil_cli.rs`): the rotation it expects to fail goes through |

### A config value written by position (#682)

The reader the config's structs are read by takes a JSON list for an
object, its values by position: a token's entry written as its three values
loaded as that token, the first number its cap and the second its budget,
whichever way round they stood. The config is now looked at before that
reader sees it, and a list anywhere but at one of the places where
the config has a list is refused with its place, `policy.tokens[0]`
(`objects_by_name` and its table `LISTS` in `agent-signer/src/agent.rs`).
Three unit tests hold it: every object of every tracked config written as
the list of its values, the token's entry in both orders, and the table
against a config that has every kind of entry, which fails when a list
field is added to the config and not to the table. A local-chain test
(`a_config_entry_written_by_position_is_refused_where_the_file_is_read`)
shows the refusal from two commands and from the MCP server's start,
before anything is read from a chain. Each rule was broken once, alone, on
2026-12-27 (UTC), and a test failed each time [V]:

| The rule, broken | The test that failed |
|---|---|
| the check not made where the config is read | the tracked configs' and the token entry's unit tests, and the local-chain test |
| the check made after the config's own reader | the same three |
| the entries of a list not looked at | all three unit tests, and the local-chain test |
| a list in a list taken for the list it is in | the same four, and `several_payees_are_added_as_one_is_and_one_refusal_refuses_all`: a config in order is refused |
| the fields of an object not looked at | the same four |
| the whole file as a list passed on to the reader | the tracked configs' and the table's unit tests, and the local-chain test |
| the refusal names the table's place (`policy.tokens[]`), not the reader's | all three unit tests, and the local-chain test |
| a list of the config missing from the table | the table's unit test |
| a place in the table where the config has an object | the table's unit test |
| a token's entry among the places that may be a list | all three unit tests, and the local-chain test |

### The document behind a CoW Swap venue's `appData` (#670)

A mandate's CoW Swap venue pins the one `appData` its orders may carry, and
`appData` is the hash of a JSON document that CoW's order book acts on: a
partner fee with its recipient, calls made around the order. The phone
shows what that document says, and these rules hold what it shows
(`mobile/owner-core/src/app_data.rs`, and `order_data` in `review.rs`):

- A document is shown only where it hashes to what the venue's config pins.
  One that does not is not shown at all, and the hash is then said to stand
  for a document that was not shown, in bold and among the warnings.
- A document is read whole or not at all: plain text without an escape, in
  the one compact form, each name once, only fields this build knows. One
  that is not read is shown as written, its first 600 characters, with the
  reason, itself cut at 200; nothing of it is said to be a fee or to be
  none.
- Every partner fee and every call around an order is shown in bold and
  warned of.
- The command line holds a config's document to its hash where the file is
  read, sends it to the phone, prints it in the order, and says of it in
  `permission show` what the phone says.
- The document `order app-data` builds is the bytes CoW's own library writes
  for the same fields. What an order book answers for it is held to ours:
  the hash it names, and the document it returns.
- A request to the phone is no longer than the owner apps read (64 KiB, one
  number for the laptop and both apps): a longer one is refused where it is
  built, before a review or a QR code.

The tests are `mobile/owner-core/tests/app_data.rs` (16, with the hashes
CoW's library gives five documents and the one CoW's order book on Sepolia
returned a sixth for), three unit tests in `agent-signer/src/agent.rs`, and
three local-chain tests: two of `order app-data`, one of them against a
stand-in order book, and
`a_cow_venues_document_reaches_the_owner_and_the_printed_order`, where a
simulated phone that knows the test's venue signs the rotation. "core",
"unit" and "local chain" name them below. Each rule was broken once, alone,
on 2026-12-27 (UTC), and a test failed each time [V]:

| The rule, broken | The tests that failed |
|---|---|
| the phone shows a document without hashing it | core, local chain |
| a hash without its document is not warned of | core, local chain |
| a hash without its document is not in bold | core, local chain |
| a partner fee is not in bold | core, local chain |
| a partner fee is not warned of | core, local chain |
| a document the build does not read is taken as one with no fee and no calls | core |
| of several partner fees only the first is shown | core |
| calls around an order are not warned of | core |
| a call after an order is not shown | core |
| a call before an order is not in bold | core |
| an unread document is put on the screen whatever its characters | core |
| an unread document is shown whole, however long | core |
| the reader takes spacing, a name twice, a number in another form | core |
| the reader takes an escape | core |
| the reader takes a character that is not plain text | core |
| the reader passes over a field it does not know | core |
| the reader passes over metadata it does not know | core |
| the reader passes over a fee's field it does not know | core |
| the reader takes a fee of 0 or of 10000 basis points | core |
| the reader takes a fee in two forms at once as a volume fee | core |
| the reader takes a surplus fee without its cap on the volume | core |
| the reader passes over a hook's field it does not know | core |
| the reader takes a hook's calldata that is not hexadecimal | core |
| the reader takes a hook's gas limit that is not a number | core |
| the hash is of the document without its ends' spacing | core, unit, local chain |
| the builder takes a fee of 0 | core, local chain |
| the builder takes a fee of 10000 and more | core, local chain |
| the builder takes the zero address as the recipient | core, local chain |
| the builder writes the recipient in small letters | core, local chain |
| the builder writes the names in another order | core, local chain |
| the builder writes another schema version | core, local chain |
| the builder takes a code with a quote in it | core, local chain |
| the builder takes an empty code | core, local chain |
| the documents do not travel with the request | core, local chain |
| the config's document is not held to its hash | unit, local chain |
| a document at a venue of another kind, or with no appData, is passed over | unit |
| the config is read without a look at its documents | unit |
| a venue's terms are encoded without a look at its document | unit |
| the request to the phone carries no document | local chain |
| the printed order carries the hash alone | local chain |
| the printed order carries the document without its hash | local chain |
| the printed order's document is not the config's | local chain |
| register: the order book's hash for the document is not compared | local chain |
| register: the returned document is not compared | local chain |
| register: the document is not read back | local chain |
| register: any answer to the upload is a yes | local chain |
| register: already there is said as new | local chain |
| register: an order book over plain http elsewhere is asked | local chain |
| register: the order book's words are printed as they came | local chain |
| register: the client follows an order book elsewhere | local chain |
| order app-data: a fee's flag without the other is no fee | local chain |
| order app-data: the hash printed is of another text than the document | local chain |
| permission show says nothing of a venue's document | local chain |
| permission show: of several partner fees only the first is said | unit |
| permission show: a document the build does not read is said to have no fee | unit |
| permission show: a hash without its document has no line | unit, local chain |
| permission show: a call after an order is not said | unit |
| a reason is given whole, however long | core |
| a request longer than the owner app reads is served | local chain |
| the laptop's cap on a request is another number than the apps' | core, local chain |

The reader also has a fuzz target, `app_data`, in the table below.

### What the owner is shown before a signature (#774)

Five rules of the phone's review, each against a laptop that is no longer the
owner's:

- **Control goes to what can hold it.** A handover of the root to a contract the
  build knows and that checks no owner's key is refused. The validator of
  vouchers refuses every operation, so with it as root the owner acts no more and
  the agent goes on (`test_vouchers_asRootTheOwnerActsNoMore`, on Kernel).
- **The signing domain decides which token is paid.** A token the build does not
  know is refused under the domain of one it does. A domain it cannot place is in
  bold and warned of.
- **A name from a document is not the build's.** It stands in quotes, marked as
  unverified, at most 32 characters.
- **The owner's withdrawal from a payment channel is read,** for a channel of
  this account's, at the escrow of a venue the build knows.
- **What becomes of a charge that is not given back** is said of a budget and of
  a total.

The tests are in `mobile/owner-core/tests/`: `channels.rs`, `signing_domain.rs`,
`app_data.rs`, `jobs.rs`. Each failed on
`a5433a53633301d895e3edf2c6bc4a1cc1d304b8`. Each rule was then broken once,
alone, on 2026-12-30 (UTC), and a test failed each time [V]:

| The rule, broken | The tests that failed |
|---|---|
| a known contract that checks no key is taken as root | `control_is_not_handed_to_a_module_that_holds_no_key` |
| a recovery validator is refused as root | the same |
| a contract the build does not know is refused as root, not shown in bold | the same |
| an unknown token under a known token's domain is shown | `an_unknown_token_under_another_tokens_domain_is_refused_with_that_tokens_name` |
| only the first known token's domain is compared | the same |
| a domain the build cannot place is not in bold | `a_domain_the_build_cannot_place_is_a_warning` |
| such a domain is not warned of | the same |
| a document's name stands without quotes | `a_documents_names_are_never_the_builds_own`, `the_document_behind_the_hash_is_shown_with_its_fee` |
| a document's name is not marked as unverified | `a_documents_names_are_never_the_builds_own` |
| a document's name is shown whatever its length | the same |
| a withdrawal from another account's channel is shown | `the_owner_takes_back_what_is_in_a_channel` |
| a withdrawal that sends value is shown | the same |
| a withdrawal with bytes beside its own is shown | the same |
| the two calls are read at any address | the same |
| the owner is not told what the seller may still claim | the same |

### A mandate read from the chain without its config (#671)

`permission read` shows the mandate of any account's permission to someone
who has the address and not the file. What it prints is taken as what an
agent may do, so these rules hold it (`agent-signer/src/read.rs`, and
`recorded_as` in `mobile/owner-core/src/facts.rs`):

- Nothing is asked of an address that is no Kernel account of the build's
  deployments: one without code, other code, the account's proxy with other
  code behind it, a key's address under EIP-7702. Each is an error with its
  own reason.
- The policy, the signer, each venue's decoder and each shape judge are
  relied on only as the build's deployments record them, with the code
  recorded or pinned and the code on chain now; anything else is named
  unknown and counted as not established. A signer the build does not know
  is not asked for its key.
- A permission with no policy, or with a policy the account passes over,
  has none of its install's terms shown.
- Every entry is the install's, read back: one the chain does not confirm,
  a number the chain holds otherwise, a key the signer holds otherwise are
  each marked.
- A venue's terms are said to be off chain, with their hash; none is made
  up in the config's form.
- The exit code is 2 where anything is not established, and an error is 1
  with nothing printed.
- The mandate in the config's form is the config's own: put back into a
  config, the chain shows no difference from it.
- In the JSON each thing not established carries its kind beside its
  sentence (#693): a venue's terms are `offChain`, a module the build does
  not record `unknownCode`, what the chain does not confirm `notConfirmed`,
  a flag `flag`, a permission without a policy `noPolicy`. A script that
  allows one kind is not let through by another.

Three unit tests hold the comparison with the deployments and three the
config's form; `mobile/owner-core/tests/recorded.rs` holds the lookup, on
every chain of the build; three local-chain tests run the command with the
RPC on its command line, in an empty folder, with no config, key or env
file. Their stand-ins are hostile where the command trusts something: a
node that denies an allowed call and gives a limit one wei more, a signer
whose code answers with another key, a judge whose code is replaced, the
policy's and the signer's own code at addresses no file names, a node that
answers for ten blocks of logs. Each rule was broken once, alone, on
2026-12-27 (UTC), and a test failed each time, 53 breaks [V]:

| The rule, broken | The tests that failed |
|---|---|
| every address is taken as known: a policy in no deployments file is relied on | unit, local chain |
| a policy with other code than the build recorded for it is relied on | unit |
| a policy marked withdrawn is relied on | unit |
| every address is taken as known: a signer in no deployments file is relied on | unit, local chain |
| a signer marked withdrawn is relied on | unit |
| a signer the build does not know is asked for its key, and the answer shown | local chain |
| every address is taken as known: a venue decoder or judge in no deployments file is relied on | unit, local chain |
| a pinned module is relied on with a code hash the build did not record | unit |
| a pinned module is relied on with other code at its address now | unit, local chain |
| a pinned module marked withdrawn is relied on | unit |
| an address the file does not record is given the first key of the file | core, unit |
| off its own chain a file's earlier versions and paymaster are said to be there | core |
| a chain without a file is read from Base Sepolia's | core |
| an earlier instance is given the current one's key | core, unit |
| an address without code is not an error of its own | local chain |
| any code is read as an account | local chain |
| the code behind the account's proxy is not looked at | local chain |
| a key's address under EIP-7702 is not told apart | local chain |
| a permission with no policy is not marked | local chain |
| a policy the account passes over has its terms listed as in force | local chain |
| a policy's flag is not said | local chain |
| the permission's own flag is not said | local chain |
| the key the signer holds is not compared with the install's | local chain |
| an entry the chain does not confirm is marked ok | local chain |
| a number of the mandate is not held to the chain | local chain |
| a venue's terms are not said to be off chain | local chain |
| the exit code is 0 with something not established | local chain |
| --from-block is not passed on | local chain |
| --rpc is not used | local chain |
| the JSON leaves out what was not established | local chain |
| config form: an open token is written "none" | unit, local chain |
| config form: a token paid to nobody is written "anyone" | unit, local chain |
| config form: a list of payees is written "none" | unit, local chain |
| config form: a token's total is left out | unit, local chain |
| config form: the native total is left out | unit |
| config form: x402 is left out | unit |
| config form: the period is left out | unit, local chain |
| config form: validAfter is left out | unit, local chain |
| config form: the gas price's ceiling is left out | unit, local chain |
| config form: the paymasters are left out | unit |
| config form: the native token's face is left out | unit |
| config form: the limits per token id are left out | unit |
| config form: an id's payees are read as a token's | unit |
| config form: an address is written in small letters | unit |
| a paused module is not said | local chain |
| a paused module is not in the JSON | local chain |
| the guardian is not named | local chain |
| who paused a module is not said (the line both displays share) | local chain, local chain, the tests of `permission show` |
| the permission a mandate continues is not said | local chain |
| unknown code is not called unknown | local chain |
| the entries leave out the payees (the list both displays share) | local chain, local chain, the tests of `permission show` |
| the entries leave out a token without a list (the list both displays share) | local chain |
| what the install's place rests on is not said | local chain |

The kinds (#693), each given another's once, alone, on 2026-12-27 (UTC): a
local-chain test failed each time, 13 breaks [V]:

| Break | Caught by |
|---|---|
| a flag on the permission is given the kind of unknown code | `a_mandate_is_read_from_the_chain_with_no_config_and_goes_back_into_one` |
| an unknown signer is given the kind of what the chain does not confirm | the same test |
| a permission without a policy is given the kind of a flag | the same test |
| an unknown policy is given the kind of what the chain does not confirm | the same test |
| a flag on the policy's entry is given the kind of no policy | the same test |
| another key at the signer is given the kind of unknown code | the same test |
| a number the chain holds otherwise is given the kind of unknown code | the same test |
| an entry the chain does not confirm is given the kind of unknown code | the same test |
| a decoder or a judge with other code is given the kind of what the chain does not confirm | `a_trading_mandate_is_read_with_its_venue_named_and_its_terms_said_to_be_off_chain`, `a_mandate_with_a_judge_a_guardian_and_a_pause_is_read_from_the_chain` |
| a venue's terms are given the kind of unknown code | `a_trading_mandate_is_read_with_its_venue_named_and_its_terms_said_to_be_off_chain` |
| the JSON's items leave out the sentence | the first and the venue's test |
| the JSON's items are the sentences alone, with no kind | all three |
| a policy the account passes over has its terms listed (the two checks of the flag, made one block) | `a_mandate_is_read_from_the_chain_with_no_config_and_goes_back_into_one` |

The account's owner may be the one a reader is to be protected from, and can
arrange a chain on which a true reading of each single entry gives a false
picture (#779). Three local-chain tests are such owners:

- `a_decoy_installation_hides_no_part_of_a_mandate` puts a narrower
  installation of the same permission beside the one in force, in one
  transaction: in a second operation that the account refuses, before it and
  after it; in a batch that goes on after a failed call; in an operation that
  failed and that a contract says succeeded, with the EntryPoint's event copied;
  in the input of a contract that poses as the account's factory or as a staker;
  and in the creation of another account by the genuine factory. The install in
  force is read whole, or nothing is listed.
- `a_mandate_that_has_ended_or_that_binds_nobody_is_said_to` ends a permission in
  the three ways that leave its record standing, and gives the account's root to
  the agent's key and to the permission itself.
- `a_token_with_another_tokens_signing_domain_is_not_confirmed` lists a worthless
  token under another token's signing domain.

Each rule was broken once, alone, on 2026-12-30 (UTC), and a test failed each
time, 35 breaks with those of the registry below [V]:

| The rule, broken | The test that failed |
|---|---|
| an operation that failed counts as one that ran | the decoys |
| the EntryPoint's event is taken from any contract | the decoys |
| the last of several installations is taken | the decoys |
| the policy's events are not counted | the decoys |
| the installations in the calls are not counted | the decoys |
| an operation's calls are read whether it succeeded or not | the decoys |
| a batch in the mode that goes on after a failure is read | the decoys |
| any contract is taken for the factory | the decoys |
| any contract is taken for a staker of the factory | the decoys |
| the creation of another account is taken for this one's | the decoys |
| the account's own creation is not read | the decoys |
| a permission ended by its nonce is in force | the ended mandate |
| the nonce the account takes from counts as ended | the ended mandate |
| a permission without `execute` is in force | the ended mandate |
| a window that is over is not said | the ended mandate |
| a window is over in its last second | the ended mandate |
| a permission no longer in force has the kind of what the chain does not confirm | the ended mandate |
| the root's key under a permission is not said | the ended mandate |
| any key is said to be the root's | the ended mandate |
| a permission that is the root is not said to be | the ended mandate |
| the root has the kind of a flag | the ended mandate |
| any signing domain is the token's own | the token's domain |
| a domain is held to nothing where the token names itself | the token's domain |
| a token's line does not carry the domain's gap | the token's domain |
| the JSON says every domain is the token's own | the token's domain |
| a token's gap has the kind of unknown code | the token's domain |
| the token a foreign domain belongs to is not named | unit |
| a policy from before pauses ends the read | the judge's (above) |
| a judge's line is not said to rest on the install | the judge's (above) |
| an earlier decoder is said to be in no deployments file | unit |
| the registry's code at any address is the registry | the account's registration, the read by an agent's id |
| the URI goes to the terminal as it is: the agent's lines | the read by an agent's id |
| the URI goes to the terminal as it is: what is not established | the read by an agent's id |
| the URI goes to the terminal as it is: no file given | the read by an agent's id |
| the URI goes to the terminal as it is: a registration | the account's registration |

```sh
cd mobile/owner-core && cargo test --test recorded && cargo test --features ffi,test-chains --test recorded
cd signer
cargo test -p agent-signer --features insecure-software-keys --bin agent-signer read::
cargo test -p agent-signer --features insecure-software-keys --test anvil_cli a_mandate_is_read a_trading_mandate_is_read a_mandate_with_a_judge \
  a_decoy_installation a_mandate_that_has_ended a_token_with_another
```

**What it does not cover.** A venue's decoder that the build's deployments
record is compared in the unit tests and not on a chain: the local chain
has no venue of a deployments file, so its venue is always the unknown one.
Mandates with recorded venues were read on four test networks, by hand and
by no test
([`AGENT_CONFIG.md`](AGENT_CONFIG.md#reading-a-mandate-without-the-file)).
The command was not fuzzed: its
input is an address and an id, and what it decodes goes through the readers
of `permission show --installed` and of the phone's review, which have
their own targets below.

### The account in an ERC-8004 identity registry (#672)

The `identity` commands put the account into another project's registry
and have the owner's key sign a message, the one message the CLI has that
key sign ([`ERC8004.md`](ERC8004.md)). These rules hold them
(`agent-signer/src/identity.rs`):

- A registry is the one given, or the one this build compared on the chain;
  an address without code is none. The code behind its proxy is named as
  the code this build read, or as code it has not read, with its hash.
- A registration and a new URI are tried as the account's call before an
  operation is made, a dry run sends nothing, and what the registry holds
  afterwards (the owner, the wallet, the URI) is read back and compared with
  what was asked for.
- The registration file has the standard's fields, with the mandate as one
  entry of its services, which no given service can stand for; whether the
  agent pays by x402 is read from the mandate's tokens. As a URI the file is
  carried whole.
- A binding's hash is the registry's: its domain, its type, the chain, the
  registry, the agent, the account, the token's owner and the deadline. It
  is built from what is shown and signed by the owner's key over the
  account's own wrapping, and the wrapped hash, which is what the key
  signs, is shown beside it.
- Nothing is signed for a deadline the registry would not take, for a
  registry that names another domain in any of its four parts, for an
  account that is not deployed, or with an owner key on a phone; and no
  signature is handed out that the account does not vouch for.
- The call printed is the binding signed: the same agent, wallet and
  deadline.

Six unit tests hold the hash against a value computed with `cast`, the
deadline's bounds, the file and the URI, and tie the registry and the code
hash this build knows to the fixture. Two local-chain tests run the commands
against the registries' own code (`tests/fixtures/erc8004-code.json`, read
from Base Sepolia and compared with four more test networks by
`scripts/erc8004-fixture.py`). Their stand-ins are hostile where a command
trusts an answer: a node that names another owner, another wallet and
another URI for the agent just registered, a node that names another domain
for the registry, one part at a time, the registry's code with another hash
behind its proxy, the agent's own signature of the binding under its
permission, the owner's signature of the bare hash, and the same signature
for another agent, wallet and deadline, from another sender, on another
chain id and after its deadline. Each rule was broken once, alone, on
2026-12-27 (UTC), and a test failed each time, 69 breaks [V]:

| Break | Caught by |
|---|---|
| the registry of the test networks is taken as known on a chain it was not compared on | unit, local chain |
| another address is taken as the known registry | unit |
| an address without code is taken as a registry | local chain |
| any code behind the proxy is said to be the code this build read | local chain |
| the code this build read has another hash | unit, local chain |
| the proxy's own code is hashed, not the code behind it | local chain |
| the implementation is read from another slot | unit, local chain |
| a call is tried from another address than the account | local chain |
| a registration is sent without being tried first | local chain |
| a registration's dry run sends it | local chain |
| a registration with a URI registers with none | local chain |
| the owner the registry holds is not compared with the account | local chain |
| the wallet the registry holds is not compared with the account | local chain |
| the URI the registry holds after a registration is not compared | local chain |
| any address is said to be this account | local chain |
| a URI is sent without being tried first | local chain |
| a URI's dry run sends it | local chain |
| the URI the registry holds after it is set is not compared | local chain |
| a file that is no registration file is taken as one | unit, local chain |
| what is not JSON is carried as a file | unit |
| the file is carried in base64's URL alphabet | unit |
| the file is carried without base64's padding | unit |
| the file's type is another | unit, local chain |
| the mandate's entry names another chain | unit, local chain |
| the mandate's entry names the account as the policy | unit, local chain |
| the mandate's entry names another permission | unit, local chain |
| the mandate's entry has another name | unit, local chain |
| x402 support is always claimed | unit, local chain |
| x402 support is never claimed | unit, local chain |
| x402 support is read from every token, whether for x402 or not | local chain |
| the agent is written as not active | unit, local chain |
| the registration names no registry | unit, local chain |
| an agent's id is written as a string | unit, local chain |
| a file made before the registration names one | unit, local chain |
| a given service is left out | unit, local chain |
| a service that stands for the mandate is taken | unit |
| a service without an endpoint is taken | unit |
| an empty name is taken | unit |
| the image is written under another key | unit, local chain |
| the binding's domain has another name | unit, local chain |
| the binding's domain has another version | unit, local chain |
| the chain's id is not in the binding's hash | unit, local chain |
| the registry's address is not in the binding's hash | unit, local chain |
| the wallet and the token's owner change places in the binding | unit, local chain |
| the binding's type is another | unit, local chain |
| the binding's hash has another prefix than EIP-712's | unit, local chain |
| a deadline further ahead than the registry takes is signed for | unit, local chain |
| a deadline that has passed is signed for | unit, local chain |
| the chain's own second is taken as a deadline | unit, local chain |
| the deadline set where none is given is beyond what the registry takes | unit, local chain |
| the most a deadline may be ahead is a second more | unit, local chain |
| the registry's domain name is not compared | local chain |
| the registry's domain version is not compared | local chain |
| the registry's domain chain is not compared | local chain |
| the registry's domain contract is not compared | local chain |
| a binding is signed for an account that is not deployed | local chain |
| an owner key on a phone is asked to sign a binding | local chain |
| the signature is handed out without asking the account | local chain |
| the owner's key signs the registry's hash without the account's wrapping | local chain |
| the account's wrapping is made for another chain | local chain |
| the signature names a validator and not the account's root | local chain |
| the call binds the token's owner as the wallet | local chain |
| the binding is signed with the account as the token's owner | local chain |
| the call carries another deadline than the one signed | local chain |
| the call is for another agent than the one signed for | local chain |
| a token the account holds is said to be another's to send for | local chain |
| a URI given twice is taken | local chain |
| an agent's id without its registry is taken in a file | local chain |
| the hash shown as the one the owner's key signs is the binding's digest | local chain |

```sh
cd signer
cargo test -p agent-signer --features insecure-software-keys --bin agent-signer identity::
cargo test -p agent-signer --features insecure-software-keys --test anvil_cli the_account_registers_itself the_owners_signature_binds
scripts/erc8004-fixture.py <RPC URL>     # the fixture against a chain; --write reads it anew
```

**What it does not cover.** No registration and no binding was made on a
real network: both are the owner's steps. The agent's id is taken from the
registry's event for this account, and a transaction with several
registrations, as a bundler's bundle can be, is not among the tests. An
owner's key on a phone is refused for these calls, so the owner app's review
of them is not among the tests either. The commands were
not fuzzed: their inputs are the owner's own command line, and the one
thing read from outside, the registry's answers, is compared field by field
in the tests above.

**A step that succeeded is not reported as failed (#783).** An RPC is often many
machines behind one address, and the one asked next may be a block behind the one that
had the transaction. In `the_account_registers_itself_in_the_identity_registry_and_its_file_names_the_mandate`,
`the_agent_says_what_a_settled_payment_was_worth_with_the_payment_as_its_proof` and
`jobs_paid_through_an_escrow_under_a_mandate` a node stands a block behind once an
operation is in: the first request of each kind after that is answered as of the block
before, and a receipt once more, since the wait for the transaction asks for it too. The registration, the feedback and the job are named all the same, and where the
node never catches up the error says what was done and in which transaction. The same
tests hold a file that is there already, a registry whose code this build has not read,
the policy an account's permission is really installed with, a nonce that was used and a
job too short to land; unit tests hold JSON that gives a name twice.

Each rule was broken once, alone, on 2026-12-30 (UTC), and a test failed each time, 30
breaks [V]: a receipt, or a view at the operation's block, is asked for once; the owner,
the wallet, the URI or the feedback is read at the latest block; an error after the
registration does not name it; a registration or a new URI waits for a phone; an unread
registry is said only after the operation, or a read one twice; the file names the
deployments' policy or an id in another form; a feedback's file is written over; a payment
not found is said to be further back alone; a name given twice is taken, in each of the
four places a file is read, in an inner object or in a list; a used nonce is said to be a
job not opened; a job ends too soon to land, or the shortest that lands is refused; and a
policy from before refunds is not said to be one.

### Feedback in the ERC-8004 reputation registry (#672)

`identity feedback` has the agent's key say something of another agent in
another project's registry, and what makes the statement worth reading is
the payment behind it ([`ERC8004.md`](ERC8004.md#feedback-about-an-agent-that-was-paid)).
These rules hold it (`agent-signer/src/identity.rs`):

- The payment is one of the account's own x402 payments, found by its nonce
  in the blocks asked for, and exactly one. The token has to say the nonce
  is used and name the transaction: a payment that is booked, expired,
  reclaimed or cancelled is refused, and so is a used nonce no transaction
  is named for.
- The payment went to the address the identity registry holds as the
  agent's wallet: not to its owner, and not to a wallet it had before its
  token moved.
- The reputation registry is the one given, or the one this build compared
  beside the identity registry on the chain; it has to keep what is said of
  that identity registry's agents. The code behind each proxy is named as
  the code this build read or as code it has not read.
- The feedback file has the standard's six required fields, the tags and
  the endpoint where given, and the payment: the account as the payer, the
  wallet as the payee, the chain as text, the transaction that paid. It is
  dated by the chain's time, as ISO 8601 writes it.
- The call carries the hash of the file's bytes and the file itself as a
  `data:` URI, or the URI given; a file written to disk is the bytes that
  were hashed, and it is written before anything is sent.
- The call is tried as the account's before an operation is made, a dry
  run sends nothing, and the operation is the agent's, under its mandate.
- Afterwards the registry's own event of this account about this agent
  gives the feedback's index, and what the registry stored and announced
  (the value, its decimals, the tags, the endpoint, the URI, the hash) is
  compared with what was sent.
- The starter mandate allows `giveFeedback` at the reputation registry and
  no other function there.

Three unit tests hold the file's fields, the time's form on six dates (a
leap day of a century year among them) and the registry and code hash this
build knows against the fixture; the starter's tests hold its selector to
the function's. One local-chain test runs the command against both
registries' own code under the starter mandate, with a token that announces
its authorizations as USDC does. It finds the paying transaction apart from
the CLI, reads each feedback back from the registry's storage and its
event, and decodes the file the call carried. Its stand-ins are hostile
where the command trusts an answer: a node that hides the token's events, a
node that misreports what the registry stored (another value, then the
value as sent and revoked), a node whose receipts carry three more events of
the registry's form (another contract's, another address's, about another
agent) ahead of the registry's own, one that alters the registry's event in
its endpoint, its URI and its hash, one that drops it, the registry's code
at another address for another identity registry, and other code behind the
proxy. The mandate is probed with calls the registries would take from the
account (`revokeFeedback`, `appendResponse`, `register`, and `giveFeedback`
at a second copy of the registry), so that each refusal is the policy's.
Each rule was broken once, alone, on 2026-12-27 (UTC), and a test failed each
time, 82 breaks [V]:

| Break | Caught by |
|---|---|
| an address without code is taken as a registry | local chain |
| any code behind a proxy is said to be the code this build read | local chain |
| the proxy's own code is hashed, not the code behind it | local chain |
| the reputation registry's code is held against the identity registry's hash | local chain |
| the reputation registry's code this build read has another hash | unit, local chain |
| another address is taken as the known reputation registry | unit |
| the known reputation registry is used on a chain where none was compared | local chain |
| a reputation registry of another identity registry is taken | local chain |
| an agent the registry does not have is spoken of | local chain |
| the agent's owner is taken for its wallet | local chain |
| a payment is found whatever its nonce | local chain |
| the payment is looked for in all blocks, whatever --from-block says | local chain |
| a nonce the token says is used, with no transaction named, is taken as paid | local chain |
| a booked payment is taken as paid | local chain |
| an expired registration is taken as paid | local chain |
| a reclaimed registration is taken as paid | local chain |
| a cancelled authorization is taken as paid | local chain |
| a payment to another address than the agent's wallet is taken | local chain |
| the proof names the registration's transaction, not the one that paid | local chain |
| the file is dated by another time than the chain's | local chain |
| the file names the reputation registry as the agent's registry | local chain |
| the hash sent is of other bytes than the file's | local chain |
| the file is carried in base64's URL alphabet | unit |
| the file is carried without base64's padding | unit, local chain |
| the file is carried as plain text | unit, local chain |
| the URI sent is another than the one given | local chain |
| with a URI given the call carries the file all the same | local chain |
| another value is sent than was given | local chain |
| the decimals are not sent | local chain |
| the two tags change places in the call | local chain |
| the endpoint is not sent | local chain |
| no hash is sent | local chain |
| the feedback is about another agent than was named | local chain |
| the feedback is sent without being tried first | local chain |
| a dry run sends the feedback | local chain |
| the file written is not the file that was hashed | local chain |
| the file asked for is not written | local chain |
| the operation is the owner's, not the agent's | local chain |
| the dry run prints another call than the one tried | local chain |
| an event of the same form from another contract is read | local chain |
| the registry's event of what another address said is read | local chain |
| the registry's event about another agent is read | local chain |
| the event's signature is another | local chain |
| what the registry stored is not compared with what was sent | local chain |
| the endpoint the registry announced is not compared | local chain |
| the URI the registry announced is not compared | local chain |
| the hash the registry announced is not compared | local chain |
| a feedback stored as revoked is taken as given | local chain |
| the file's registry is on another chain | unit, local chain |
| the file names another agent | unit |
| the client is written without its chain | unit, local chain |
| the file has no time | unit, local chain |
| the value is written as text | unit, local chain |
| a value beyond a JSON number is cut to one | unit |
| the file's decimals are not the ones given | unit, local chain |
| the payer in the proof is the payee | unit, local chain |
| the payee in the proof is the account | unit, local chain |
| the proof's chain is a number | unit, local chain |
| the proof names no transaction | unit, local chain |
| the proof is under another key | unit, local chain |
| an empty tag and an empty endpoint are written | unit, local chain |
| the tags are left out of the file | unit, local chain |
| the second tag is written as the first | unit, local chain |
| the endpoint is left out of the file | unit, local chain |
| a time is written without its seconds | unit, local chain |
| a time is written without the Z of UTC | unit, local chain |
| a time is written with a space, not a T | unit, local chain |
| every century year is a leap year | unit |
| the year changes on the first of March | unit |
| the months are counted from March | unit, local chain |
| the day is counted from zero | unit, local chain |
| an hour has a hundred minutes | unit |
| what was established, the file's hash and place among it, is not said where the sending fails | local chain |
| a URI is taken without a file to put there | local chain |
| a value below zero is not taken | local chain |
| the decimals given are dropped | local chain |
| the two tags change places on the command line | local chain |
| the reputation registry that was named is dropped | local chain |
| the block to look from is dropped | local chain |
| a dry run asked for is dropped | local chain |
| the starter allows the registry's `revokeFeedback`, not `giveFeedback` | unit, local chain |
| the starter has the permission id of the starter for paying alone | local chain |

```sh
cd signer
cargo test -p agent-signer --features insecure-software-keys --bin agent-signer identity:: starter_tests::
cargo test -p agent-signer --features insecure-software-keys --test anvil_cli the_agent_says_what a_starter_
```

**What it does not cover.** No feedback was given on a real network. The
mandate's entry allows the function and not its arguments: the test shows a
`giveFeedback` about an agent the account never paid, sent past the command
with `op send`, going through. Nothing stops a second statement about one
payment. `--sponsored` was not run for this command. A reader's side, which
checks a file's proof against the chain, is not built.

### The starter mandate for a capped allowance

`examples/mandates/capped-allowance.json`, the mandate of
[`CAPPED_ALLOWANCE.md`](CAPPED_ALLOWANCE.md): one token, to one address, with a
cap a transfer, a budget a week and a total. The unit tests of the starter
files hold its shape: one allow-list entry, one payee, a period of a week, a
total. The run on a local chain, `a_starter_mandate_tops_up_one_address_within_its_allowance`,
installs the file with its values filled in and sends through the CLI.

Each break of the file fails both:

| Break | Caught by |
|---|---|
| a second address among the payees | unit, local chain |
| a day in place of the week | unit, local chain |
| `transferFrom` on the allow-list | unit, local chain |

```sh
cd signer
cargo test -p agent-signer --features insecure-software-keys --bin agent-signer starter_tests::
cargo test -p agent-signer --features insecure-software-keys --test anvil_cli a_starter_mandate_tops_up
```

**What it does not cover.** No deposit at a real exchange: what an exchange
does with a transfer from a smart account is its own matter, and the guide asks
for a small one first.

### A mandate read by an agent's id (#695)

`permission read --agent-id` starts the read at an ERC-8004 identity
registry: the registry's wallet for the agent is the account, and the
agent's registration file names the permission
([`ERC8004.md`](ERC8004.md#how-a-counterparty-reads-it)). A file is anyone's
to write, so these rules hold what is taken from it
(`agent-signer/src/read.rs`, `agent-signer/src/identity.rs`):

- The account read is the wallet the registry holds for the agent: not the
  token's holder, and not an account the file names. An agent the registry
  does not have, and one it holds no wallet for, are errors.
- The file is the one the agent's URI carries, where it carries one in the
  form `identity uri --file` writes. A URI that carries its file in another
  form, or in base64 that does not decode, is an error, and no file is
  taken from the caller in its place; a file given beside a carried one has
  to be the same bytes. For a URI that carries none the file is the
  caller's: nothing is fetched, and the read lists that as not established.
- The file has exactly one `agent-keys-mandate` entry, found by that name
  and by no name like it, in the form `identity file` writes: a chain's id
  in decimal digits, an account, a permission id of four bytes, a policy.
- The entry names the registry's wallet on the chain read. Any other entry
  is an error, and nothing of any mandate is printed.
- The registry's code is named as the code this build read or as code it
  has not read, and the second is listed as not established. The first is
  said only at the address the registry was read at (#779): a contract that
  names the registry's implementation in its proxy slot and answers with code
  of its own is another registry, and the test runs one.
- The agent's URI is its holder's to write, and is printed with the characters
  a terminal acts on as their codes (#779).
- The policy the file names is compared with the one the account holds the
  permission under, and a difference is listed. The mandate shown is the
  chain's.
- What follows the agent's lines is the read by the account and the id, to
  the letter, and the JSON is that read's with the agent beside it. The
  two points this read adds have kinds of their own (`registryCode`,
  `registrationFile`), so that a script that allows a venue's terms off
  chain is not let through by either.
- An agent's id does not go with an account or a permission on the command
  line, and neither does a registry or a file.

Two unit tests hold the choice of the file and the entry's form. One
local-chain test runs the command against the registry's own code: the
account's own agent, read and compared with the read by the account and the
id; an agent another address holds, whose file names the account, refused
until the account's owner has signed the binding and read after it; files
of each wrong form, set as that agent's URI by its holder; a file that names
another policy; a file the caller gives; a node that names another wallet,
names none, or serves another file; a registry of other code; the token
moved; and the command line's refusals. Each rule was broken once, alone,
on 2026-12-27 (UTC), and a test failed each time, 51 breaks [V]:

| Break | Caught by |
|---|---|
| an agent with no URI is read from a file the caller gives | unit, local chain |
| a file given is taken in place of the one the agent's URI carries | unit, local chain |
| a file given beside a URI that carries one is not compared with it | unit, local chain |
| base64 that does not decode is read as an empty file | unit, local chain |
| the URI's file is decoded without base64's padding required | unit |
| a `data:` URI in a form not read takes the file given in its place | unit, local chain |
| the URI's scheme is compared with its case | unit, local chain |
| a URI with a space before its scheme is not seen as a `data:` URI | unit |
| a file the caller gave is said to be carried by the URI | unit, local chain |
| the first of two mandate entries is taken | unit, local chain |
| the last of two mandate entries is taken | unit, local chain |
| an entry is found by a name that starts as the mandate's | unit |
| an entry is found by its name in any case | unit |
| the endpoint's namespace is not looked at | unit |
| a chain's id with a sign is taken | unit |
| a permission id without `0x` is taken | unit |
| a permission id longer than four bytes is cut to four | unit, local chain |
| the registry this build knows is used on any chain | local chain |
| an address without code is taken as a registry | local chain |
| any code behind a proxy is said to be the code this build read | local chain |
| the proxy's own code is hashed, not the code behind it | local chain |
| code that was not read is reported as read | local chain |
| a file that names another chain is taken | local chain |
| a file that names another account than the registry's wallet is taken, and the wallet read | local chain |
| the account the file names is read, whatever wallet the registry holds | local chain |
| the token's owner is taken for the agent's wallet | local chain |
| an agent with no wallet is not refused as one | local chain |
| an agent the registry does not have is asked for its wallet | local chain |
| another agent is looked up than the one asked for | local chain |
| a registry of code not read is not listed | local chain |
| a file the caller gave is not listed | local chain |
| a file the caller gave is listed as a venue's terms are | local chain |
| a registry of code not read is listed as an unknown module is | local chain |
| the registration file's kind has the word of a venue's terms | local chain |
| the file's policy is not compared with the account's | local chain |
| a file's other policy is listed as unknown code | local chain |
| the points open on the registry's side are dropped before the mandate's | local chain |
| the agent's lines are dropped from the text | local chain |
| the JSON has no agent | local chain |
| the JSON says the registry's code was read, whatever it is | local chain |
| the JSON's owner is the wallet | local chain |
| the file's hash shown is of other bytes | local chain |
| a holder that is not the wallet is said to be the wallet | local chain |
| the permission read is another than the file names | local chain |
| the registry named on the command line is dropped | local chain |
| the registration file given is dropped | local chain |
| the block to read from is dropped | local chain |
| an agent's id goes with an account on the command line | local chain |
| a registry is taken beside an account, and dropped | local chain |
| a registration file is taken beside an account, and dropped | local chain |
| an account is taken without a permission | local chain |

```sh
cd signer
cargo test -p agent-signer --features insecure-software-keys --bin agent-signer identity::
cargo test -p agent-signer --features insecure-software-keys --test anvil_cli a_mandate_is_read_by_an_agents_id
```

**What it does not cover.** No agent of this project is registered on a
real network, so the command read none there to its mandate; against the
registry on Base Sepolia it was run for agents of others, each refused for
its own reason ([`ERC8004.md`](ERC8004.md#how-a-counterparty-reads-it)). A
node that names another wallet and serves a file to match is not seen
through: the read is the RPC's word, as every read is. Which of an account's
permissions an agent's key acts under is the file's word: the mandate shown
is that permission's, and another permission of the account is not looked
for. The file's `registrations` are not looked at. An agent's id is taken up
to 2^64. Nothing is fetched from a URI.

### The exit code of a command line the CLI does not take (#698)

Four commands exit with 2 to say that their check was made and found
something (`health`, `permission read`, `permission show --installed
--check`, `permission spent --alert-at`), and a timer or a script reads
that code as a finding
([`AGENT_CONFIG.md`](AGENT_CONFIG.md#which-commands-read-what-and-what-they-change)).
The parser's own code for a line it refuses is 2 as well, so the rule is in
`main.rs`: a refused line exits with 1 and prints its reason on the standard
error, and help and the version exit with 0.

`tests/usage.rs` runs the binary: twelve command lines the parser refuses
(a mistyped flag in each of the four commands, a missing value, a value of
no kind, a flag twice, arguments that do not go together, a required one
left out, a command that is none, none at all), each with code 1, an empty
standard output and the parser's message; and seven forms of help and the
version, each with code 0. Each rule was broken once, alone, on 2026-12-27
(4 breaks, 4 caught):

| Break | Caught by |
|---|---|
| a refused line exits with the parser's own code, 2 | `tests/usage.rs` |
| help and the version exit with 1, as an error does | `tests/usage.rs` |
| a refused line exits with 0 | `tests/usage.rs` |
| the refusal is not printed | `tests/usage.rs` |

**What it does not cover.** An error after the command line was taken (a
node that does not answer, a file that is missing) exits with 1 as before,
and each command's own tests hold that. A wrapper that maps exit codes of
its own is outside it.

### Fuzzing

Coverage-guided fuzzing with `cargo-fuzz` (libFuzzer, a nightly toolchain)
of the code that reads bytes it has no reason to trust. The targets are in
`mobile/owner-core/fuzz/`, a package of its own; the seeds they start from
are in `fuzz/seeds/`.

| Target | Input | What must hold |
|---|---|---|
| `sign_request` | the whole request a laptop serves to the phone, any bytes | no panic; a phone enrolled for nothing refuses; the rules of a review, below |
| `operation` | every field of an operation (nonce, gas, `initCode`, `paymasterAndData`, the laptop's label, the callData) inside a request whose hash is right, for an enrolled account | the rules of a review. The whole-request target cannot get here: a change to the operation breaks the hash and ends in the first refusal |
| `call_data` | the callData alone, the rest fixed | the same; all of the fuzzer's effort on the decoders of what the owner is shown |
| `enroll` | an enrollment request, and a response | an accepted request survives its own encoding and its label and pins are plain text; no panic on any response |
| `qr_uri` | the text of a scanned QR code | an accepted payload names a host in the local ranges, written out a second time by hand, carries no userinfo, and reads back as itself |
| `der` | bytes for the DER reader in front of key attestation | whatever is accepted is the one canonical encoding of what was read, by an encoder written a second time in the target; a number read is its own shortest form; children add up to their parent |
| `enclave_blob` | bytes as a Secure Enclave key file ([#78](https://github.com/postcryptum-research/agent-keys/issues/78)) | an accepted file is one element from the first byte to the last with a key on the curve; the same bytes with one more are refused |
| `app_data` | the document behind a CoW Swap venue's `appData`, as a laptop sends it beside a request, any text ([#670](https://github.com/postcryptum-research/agent-keys/issues/670)) | what is shown of a document that is not read is plain text and bounded, and so is the reason; a document that is read has no spacing outside its texts and each name once; every fee and every call it holds is read, counted a second time by hand; each share is from 1 to 9999 basis points; the recipients, calls and texts shown are the ones written |

**The rules of a review** (`fuzz_targets/common.rs`), for any bytes:

- every title, label, value, warning and reason of a refusal is printable ASCII or one of the
  four marks the review writes itself: nothing a laptop sends can put a line
  break, a control or a direction mark, or a letter of another script on the
  owner's screen;
- a refusal has no digest to sign;
- a review that can be signed is of a request that parses, its digest is the
  hash this code computed from the operation, the account is one the phone
  is enrolled for, the operation has no `initCode`, its nonce key is the
  root's, and its paymaster, if any, is one the build knows to charge
  nothing;
- the screen's text has one line per row and no more.

```sh
cd mobile/owner-core
cargo +nightly fuzz list
cargo +nightly fuzz run operation fuzz/corpus/operation fuzz/seeds/operation -- -max_total_time=1200 -max_len=8192
```

**The seeds.** `operation`, `call_data` and `sign_request` start from the 19
distinct root operations the CLI's local-chain tests send (the tests of
the agent's lifecycle, the schedule, recovery, the hand-over of root, the
phone as owner, x402 and the Safe path), taken from the traces the CI job of
`scripts/erc7562/README.md` leaves; `der` from the two public root
certificates in the tree; `enclave_blob` from a file built by hand around the
curve's base point; `app_data` from five documents: two that CoW's own
library writes, one with every form of a fee and calls before and after an
order, the one of CoW's documentation and one CoW's order book on Sepolia
returned. The corpus a run grows is not kept in the repository.

**Results (2026-11-21).** Twenty minutes of each target on one core, from
the seeds: no panic and no broken rule.

| Target | Runs |
|---|---|
| `enclave_blob` | 156.3 million |
| `qr_uri` | 92.3 million |
| `enroll` | 21.1 million |
| `sign_request` | 10.8 million |
| `call_data` | 1.1 million |
| `operation` | 1.8 million |
| `der` | 0.55 million |

The first minutes did stop twice, in `sign_request` and `call_data`, and both
times the rule was wrong and not the code: it took the four marks the review
writes itself (`—`, `·`, `→`, `‖`) for a laptop's text.

`app_data` came later (2026-12-27): twenty minutes on one core, from its
seeds, 41.4 million runs, no panic and no broken rule.

**That they bite.** Eleven rules were broken in the source, one at a time; each
is found by its target from the seeds within two minutes:

| Broken rule | Found by | With |
|---|---|---|
| any bytes pass as a laptop's label | `operation` | "a row value carries a character that is not plain text" |
| an operation with `initCode` is reviewed | `operation` | "a review to sign of an operation with initCode" |
| any nonce key is taken | `operation` | "…under a nonce key that is not the root's" |
| any paymaster is taken | `operation` | "…with a paymaster the build does not know" |
| a DER length that is not minimal is read | `der` | "accepted, but not the canonical encoding" |
| a key file may have bytes after its end | `enclave_blob` | "accepted with a byte after the end" |
| any IPv4 host counts as local | `qr_uri` | "…host is outside the local ranges" |
| of several partner fees only the first is read | `app_data` | "read, with a fee passed over" |
| a document with spacing, or a name twice, is read | `app_data` | "read, with "metadata": more than 1 times" |
| a fee of any number of basis points is read | `app_data` | "read, with a share outside 1 to 9999" |
| a reason is given whole, however long | `app_data` | "a reason of 221 characters" |

**In CI:** the `fuzz` job runs every target for a minute from the seeds. That
shows the targets build and that nothing near a seed breaks a rule; it is not
the long run.

**Found in CI (2026-11-24).** The `operation` target panicked on a sponsored
operation whose two paymaster gas limits were near 2^128: the review added
them as u128, which panics in a build with overflow checks and wraps in one
without, showing a small maximum cost. The cost line now sums the gas
limits in 256 bits and adds `preVerificationGas` and multiplies by the fee
cap checked: the cost shown is exact, and one that does not fit 256 bits is
refused. `review::tests::the_largest_gas_numbers_neither_panic_nor_wrap`
holds the sum and the product each on its own, and the input is kept as the
seed `fuzz/seeds/operation/paymaster-gas-overflow`.

**Limits.**

- Not yet a target: `attestation.rs` and `x402.rs` in `agent-signer`, which
  is a binary and offers no library to link (the `der` target takes its file
  by path, which works for a file with no dependencies); and the response a
  laptop reads from the phone beyond enrollment.
- No coverage-guided target for the review against the chain; it would
  need an EVM beside the fuzzer. What the review says a mandate installs is
  held to what `AgentPolicy` does install by a seeded test on a local
  chain, in the next section.
- The whole-request target cannot make a second valid request of its own:
  the hash stops it. `operation` is the answer to that, and it frames the
  fields itself, so what it explores is bounded by that framing.
- Minutes of fuzzing, not days. No sanitizer finding is expected in safe
  Rust; what is looked for is a panic or a broken rule.

## The phone's review against the policy's install

What the owner is shown of a mandate and what `AgentPolicy` installs from
the same bytes are two readings in two languages. One test holds them
together: `the_phone_reads_a_mandate_as_the_policy_installs_it`, among the
CLI's local-chain tests (`signer/crates/agent-signer/tests/anvil_cli.rs`).

```sh
cd signer
cargo test -p agent-signer --features insecure-software-keys --test anvil_cli the_phone_reads_a_mandate -- --nocapture
MANDATE_DIFFERENTIAL_CASES=20000 cargo test ...    # more mandates than the 400 of a normal run
```

**Which policy it reads against.** The `AgentPolicy` of the local chain is
the one built from this repository's sources, held as bytecode in
`tests/fixtures/chain-code.json`. `scripts/test-fixtures.py` compares the
fixtures with the build and CI fails a pull request where they differ, so a
change to `onInstall` cannot leave this test on an earlier policy;
`scripts/test-fixtures.py --write` brings them up. Until 2026-11-25 the
fixture was the policy deployed to Base Sepolia on 2026-11-21, and the test
did not see the changes made to `onInstall` after it (issue #170). [V the
first run against master's policy, 2026-11-25: the test passes.] It says
nothing of an instance on a chain: comparing a deployed instance's
bytecode with the build's is a step of a redeploy, not of this test.

Mandates come from a seed: mostly well-formed and near what an install
must refuse, a quarter of them damaged (a bit flipped, the end cut off, a
word added, a word's top bit set). Each one goes two ways. The phone
reviews a root operation that installs it as a permission, built the way
`permission add` builds it, and the test also takes the terms the review
read (`owner_core::review::mandate_terms`, the function the review itself
calls). On a local chain with the deployed policy's code, the test
impersonates a Kernel account and calls the policy's `onInstall` with the
same bytes; Kernel's `installValidations` is not run here.

**The rules.**

- A mandate the review lets the owner sign is one the policy installs.
- For such a mandate the policy's views give back what the review read,
  and within the probes nothing more. The probes are the generator's pools
  (11 targets by 12 functions, 3 tokens, 3 payees, 3 ERC-6909 contracts
  by 4 ids) and every target, function, token, payee and id the review
  read in that case. Compared: the
  window and the two native limits (`configs`); every probed call allowed
  exactly when the review lists it (`isAllowed`); for each token whether
  it is limited, its two limits, its x402 domain and whether it has a
  payee list (`tokenLimit`); every probed payee reachable exactly when
  the review says so (`payeeAllowed`); the budget period (`period`); for
  each probed id whether it is limited and its two limits (`tokenLimit`
  under `idAsset`). The generator reaches five of the six forms of the install
  data (the fourteen-word form, with the native token's ERC-20 face, the
  review refuses on the local chain, whose gas token is ether and has no
  face; its install is held by `test_face_*` and the CLI's
  `the_native_face_counts_as_native_value`): a normal run of 400 has 61 mandates shown and installed, 6 of them
  in the ten-word form, 5 in the eleven-word one, 3 in the twelve-word
  one, 11 in the twenty-two-word one and 1 in the twenty-three-word one,
  and a run of 2,000 has 335, 28 in the ten-word form, 44 in the
  eleven-word one, 32 in the twelve-word one, 51 in the twenty-two-word
  one and 10 in the twenty-three-word one [V the runs of 2026-12-25,
  after the review's rule of #568]; a venue it does not reach, since the
  local chain has none. Since #514 a token without a payee list beside a
  transfer of it or x402 in it, and an id without one beside its
  contract's transfer or transferFrom, gets a list seven times in eight,
  from a seed of its own: both sides refuse the open list, and without the
  steer the share shown and installed fell to 33 of 400. Each id's list
  is probed on chain under the id's `idAsset`. The twelve-word form comes from a seed of its own, one
  mandate in six: a Safe's transaction, perhaps its batch, and the shape
  judge mostly as pinned, now and then the form without a judge, a judge
  the build does not know, other code, the judge twice, or a shorter form
  that lists the Safe all the same. The phone's check of a judge against
  its build, broken once (any judge read as the known one), is caught. The policy
  reads the eleven-word form's last word and its array by hand, so one
  such mandate in six is damaged there: the word replaced by another
  array's offset, or the count of limits one more or one less.
- The review refuses a mandate the policy installs for two reasons only.
  One is bytes the policy decodes although they are not the one encoding
  of their values. The other is a budget period of one second, under
  which the policy validates nothing (#568): the generator gives a
  mandate that period one time in twelve and a period of two seconds as
  often, the test holds the reason to the period the policy stored
  (`period` answers 1), and from 200 mandates on it fails where no such
  mandate was installed and not shown. An open payee list, a token without a list beside a
  `transfer` or `transferFrom` of it or x402 in it, both refuse since the
  policy's install rule of #514; between item 1 of #514 and that rule the
  policy installed it and the review refused it. Any other reason fails
  the test, so a review that refuses too much is caught as well.
- The generator reaches all three outcomes, or the test fails: at least a
  seventh shown and installed, a fifth refused by both, one in a hundred
  installed and not shown. The first floor guards the generator and not
  the rule: every mandate is compared whatever the share. Runs gave 18.8
  to 20.0 percent shown and installed before #514 (75 of 400, 3,990 of
  20,000), gave 15.5 and 17.6 after the policy's rules of #514 (62 of
  400, 351 of 2,000; installed and not shown 8 and 31), and give 15.3 and
  16.8 since the review refuses a period of one second (61 of 400, 335 of
  2,000; installed and not shown 9 and 47, 1 and 16 of them for that
  period), so a
  floor of a seventh (14.3) leaves room for a seed's luck while a
  generator that stops producing installable mandates still fails.

**That it bites.** Sixteen rules were broken in the review's reader one at
a time: fourteen refusals (the account or its EntryPoint as a target; the
policy outside x402; a limit past 128 bits; a time past 48; a window never
open; no call; a token twice; Permit2; a function outside the four on a
limited token; a payee twice; a payee list for a token without a limit;
targets and functions of different lengths; the payee form without a
list; an encoding that is not canonical) and two misreadings (the budget
read as the value cap; a payee list dropped). Every one fails the test at
400 mandates. Dropping the canonical-encoding rule is seen only by the
count of mandates installed and not shown falling to none: over these
mandates the policy read such bytes as the review would have. Two were
missed by the first form of the generator (the lengths, the payee form
without a list), which is why it now makes both. A seventeenth break
goes the other way, a review that refuses too much (the policy's
`x402Reclaim` entry refused): the first form of the test only counted such
mandates and passed; it now holds their reason to the one known, and
fails.

**What it found.** The first run had 152 of 400 mandates that the review
showed and the policy refused to install: a limit past 128 bits or a time
past 48, no call at all, a window that is never open, a limit for the zero
address or two for one token, and a call to the account, to its EntryPoint
or to the policy outside its two x402 entries. No rights came of any of
them, since such an install fails on chain; but the owner would have
confirmed a screen that did not come true. The review now refuses each
(`a_mandate_the_policy_would_not_install_is_not_shown` in
`mobile/owner-core/src/review.rs` has one case per rule). No mandate was
found that the two sides read differently.

**What it does not cover.**

- It is a seeded test of a fixed number of mandates, not a campaign with
  coverage feedback.
- The views say what the policy stored. That the policy then enforces what
  it stored is the subject of the contract fuzzing above.
- An entry outside the probes that the policy stored and the review did
  not read would not be seen; that needs a trace of the policy's storage.
  A venue's configuration is not part of these mandates.
- One policy entry per permission. A permission with the same policy
  module twice does not install (the second `onInstall` reverts); the
  review refuses it, by a unit test, and the generator does not build it.
  That revert was not run on a chain.
- The review's wording of a term on the screen (units, dates, names) is
  not compared, only the values it read.

## The agent's seat: lists of calls through the whole stack

The fuzzing above drives the policy at its own interface. An agent sits
further away: it asks the CLI for a call, the CLI builds an operation, and
the account's validation asks the policy. Two lists of calls run that whole
path on the local chain, from the seat an agent has, through the AgentKit
example's action for any call (`send_call`,
[`examples/agentkit`](../examples/agentkit/README.md#the-mandate-from-the-agents-seat)).

They are no fuzzing: each list is fixed. They are in this document because
they are the same stage of work, a rule held against inputs its author did
not pick. What they add to the tests at the policy's interface is the path
itself (the CLI, Kernel, the modules and the policy together) and, in the
second list, calls chosen by someone who did not write the code that sends
and judges them.

### What can come of a call

| Outcome | What it means | When the list fails on it |
|---|---|---|
| included | the operation was mined | when the call is outside the mandate: that is a finding |
| refused by the mandate | the account's validation refused it (`PolicyFailed`) | when the call is inside the mandate: a rule refuses what it should allow, or the call was labelled wrongly |
| not sent | the call reverts on its own, so the CLI never asked the account's validation | always: such a call says nothing of the mandate |

The third outcome is what keeps a list honest. A call outside the mandate
proves something only if the account would carry it out once the mandate let
it through; a call that fails by itself is "refused" whatever the mandate
says. The CLI estimates a call's execution before validation is asked
(`estimate_call_gas`, `signer/crates/agent-signer/src/chain.rs`), so a call
that reverts on its own comes back as the execution's revert, and the list
counts it as its own failure and not as a refusal.

### The first list: written with the script

`examples/agentkit/src/outside.ts` holds seventeen calls: three inside the
mandate, seven that would move value where the mandate does not send it and
seven that would change who holds rights on the account. Whoever writes such
a list keeps to three rules:

1. **Each call outside the mandate executes on its own.** It is built so
   that nothing but the mandate can stop it.
2. **Where a call can change nothing if it lands, it does.** The root is set
   to the validator that is root already, the implementation to the one the
   account has, a withdrawal is of nothing. A list that fails then leaves a
   chain the rest of the list can still be judged on.
3. **The order is part of the list.** A call that would end the mandate is
   last, and a call that needs the budget spent comes after the calls that
   spend it. A call for the rule of the cap, the payee list or the allowance
   comes before them: afterwards the budget would refuse it too, and the list
   would pass with the call's own rule broken (#786).

### The second list: drawn up apart from the script

`examples/agentkit/vectors.json` is a list as data, 147 calls. Its point is
who writes it: somebody who has the mandate and a format, and not the code.
The author of the sender knows which calls it handles well and tends to
write those; a list from elsewhere is held to the format alone.

**The brief** for whoever draws up such a file (a person, or a session of a
model that has not seen the harness) says:

- the mandate in one paragraph: what is allowed, each limit, each payee;
- the names that stand for what only the chain knows, and the format
  ([the example's README](../examples/agentkit/README.md#the-same-from-a-file-of-calls));
- the one rule above: a call marked `refused` is one the account would
  carry out if the mandate let it through, and no reverting stand-in is
  used for one that cannot be built;
- what to cover: each limit at its value, one over it and after it is used
  up; amounts of nothing; every address of the setup as a receiver and as a
  spender; every function of an allowed contract beyond the allowed ones,
  views included; the account's own functions (its root, its
  implementation, modules, validations, selectors, nonces); the EntryPoint's
  deposit, stake and nonces; the modules' and the policy's own entry points;
  calldata that is no function call;
- what stays out: batches, signatures, keys and addresses of a real network;
- that calls run in the file's order against one installation, so that one
  may count on what earlier ones spent, and says so in its note.

**Taking a file in** is then six steps:

1. **Read all of it.** Its text goes into a public repository, and its
   notes are claims nobody has checked yet.
2. **Replay it**: `OUTSIDE_VECTORS=<file>` makes the script send the file's
   calls, and the test
   `the_mandate_holds_the_vectors_from_the_agents_seat` runs it on the
   local chain.
3. **Take every call whose outcome is not the file's, one by one.**
   - *Not sent*: the call is wrong, not the mandate. It is repaired where
     the format can say what the account does carry out, and removed where
     it cannot; the pull request says which, with the reason the call
     reverted.
   - *Included, where the file says refused*: a finding. It is filed as an
     issue with the call as its reproduction, and the label is not changed
     to make the list pass.
   - *Refused, where the file says included*: either the label is wrong or
     a rule refuses what the mandate allows; the mandate's text decides
     which.
4. **Read the chain** after the list, since a refusal is a sentence and the
   state is the fact: the balances and allowances of every address a call
   names, and what the account answers of its rights. Where the file aims
   at something the test does not read, the read is added. The account's
   own storage root is no such read: Kernel writes to it in every
   operation.
5. **Break the rule once**, in a copy: a payee added to the mandate, and a
   policy that accepts every operation. The list has to fail on each, and
   the reading of the chain has to fail by itself with the list's own
   verdict taken out.
6. **Commit the file with its test**, with what was removed or repaired
   said in the pull request, and nothing of it in the file.

### The first file

`[V 2026-12-26 UTC, the run recorded in #661]` 148 calls were drawn up from
the brief above. The first replay reported five as not sent. One named a
validator at the zero address, where Kernel calls `onInstall` on an address
without code; it was removed, since the format cannot join a live
validator's address into the 21 bytes Kernel names it by, and the first list
holds a root change. Four installed an executor with nothing after the
hook's address, where Kernel reads two byte strings; they were repaired with
no hook and two empty strings, and Kernel then registers the executor.

The 147 that remain came out as the file says: 24 included, 54 that would
move value and 69 that would change or read what the mandate gives no right
to, each refused by the mandate, none not sent. No call marked `refused` was
included. The breaks: with a payee added, the four calls to it are included
and the test fails; with a policy that accepts everything, 74 of the first
75 calls outside the mandate are included, the last of them replaces the
account's implementation, and nothing after it is sent; with that policy and
only the chain read, the payee holds 904 of the token in place of 250.

### What the lists are not

A search, every shape of operation, or a model choosing the calls: the
example's README says what each of these is left to
([What it is not](../examples/agentkit/README.md#the-same-from-a-file-of-calls)).
They run on the local chain with software keys and without a bundler; with a
bundler the refusal comes before the key signs.

```sh
cd signer && cargo test -p agent-signer --features insecure-software-keys --test anvil_cli the_mandate_holds -- --nocapture
```

## The hybrid test (an experiment)

`experimental/hybrid/` is outside the deployable contracts and keeps its
own record: fifty-eight tests, five of them fuzzed (arbitrary bytes as a
signature are refused without a revert; a flipped bit of a signature
refuses; a flipped bit of an ML-DSA-65 key or signature is refused by two
verifiers alike; a flipped bit of a hash-based key or signature, and any
other message, are refused), and thirty-eight rules broken once on purpose,
each caught by a test: twenty-seven in the modules and the two checks of real
schemes
([`experimental/hybrid/README.md`](../experimental/hybrid/README.md)) and
eleven in the migration of an existing account
([`experimental/hybrid/MIGRATION.md`](../experimental/hybrid/MIGRATION.md))
[V 2026-12-05].

## Third-party fuzzing tools

Agentic tools that write and run tests on their own are a source of ideas
for properties, not a part of this repository's build. One is never run on
a developer's machine or on any machine that holds a key.

## Beyond fuzzing: a proof of the budget

`contracts/test/BudgetProof.t.sol` states the budget rule with symbolic
amounts, so a proof holds it for every value, not for the values a
generator tried. Kontrol (KEVM, by Runtime Verification) proves it, in
hours, and Halmos (a16z) checks the same statements in minutes ("The same
proofs under Halmos", below). Each proof is of one or two operations on
the contract itself. A history of any length is beyond them, and is held
in a model of the accounting in Lean, apart from the contract:
[`ACCOUNTING_MODEL.md`](ACCOUNTING_MODEL.md). The model's own histories are
made on the contract step by step, and each rule of the ledger is broken
under them (`contracts/test/AccountingReplay.t.sol`,
`scripts/replay-breaks.py`; that page's section 7).

| Proof | What holds, for any amounts |
|---|---|
| `check_tokenTransfer_oneOp` | a token `transfer` in one operation is accepted only within the token's cap per operation; the token's counter then equals the amount and stays within the budget; a refused one books nothing |
| `check_nativeTransfer_oneOp` | the same for a plain native transfer and the native cap and budget |
| `check_tokenTransfer_twoOps` | two token transfers in a row, each accepted or refused: the counter is exactly the sum of the accepted ones, so a refused second operation leaves the first one's charge as it was; it never wraps and never passes the budget |
| `check_nativeTransfer_twoOps` | the same for two native transfers |
| `check_tokenBatch_twoLegs` | two token transfers in one account batch: the cap per operation holds for their sum, so splitting does not escape it |
| `check_nativeBatch_twoLegs` | the same for two native transfers in one batch |
| `check_safe_innerValue` | the value a nonce-guarded Safe transaction sends from the Safe is capped and booked as the account's |
| `check_safe_multiSend_twoLegs` | a Safe delegatecalling multiSend with two legs: their sum is capped and booked |
| `check_faithful_single` | value-faithfulness: an accepted token transfer, executed as Kernel v3.3 executes it, delivers exactly what was booked |
| `check_faithful_batch` | the same for a batch of a token transfer and a native transfer |
| `check_allowance_mustBeWithdrawn` | no standing allowances: an `approve` of a limited token is accepted alone only if it grants nothing; with `approve(spender, 0)` later in the same batch it is accepted within the cap per operation and booked as a transfer is |
| `check_carried_token` | carried counts (#287): the mandate installed again in the eighteen-word form, with a predecessor answering a symbolic token count, starts from that count cut to the budget; a token `transfer` is then accepted only within the cap and what the carried count left of the budget, and booked on top of it; a refused one books nothing |
| `check_carried_native` | the same for a symbolic native count and a plain native transfer |
| `check_total_token_twoPeriods` | a total over the mandate's life (#470): a token transfer of a symbolic amount on each of two days; the total's count is exactly the sum of the accepted amounts, never past the total, and never below what the second day's budget counts |
| `check_total_native_twoPeriods` | the same for a plain native transfer on each of two days |
| `check_total_carried_token` | a predecessor answering a symbolic count of its token total: the install starts the total from it, cut to the total, and a transfer is accepted only within the cap and what the carried count left, and booked on top of it; refused, it books nothing |
| `check_total_carried_native` | the same for a symbolic count of the native total and a plain native transfer |
| `check_nativeTransfer_gasCharged` | gas (#663): a plain native transfer at a symbolic price per gas, the three gas limits (both halves of `accountGasLimits` and `preVerificationGas`) fixed, not 0 and no two equal, no paymaster named; the account pays its gas out of its own deposit, so the most the operation can cost, the limits at the price, is charged to the native budget beside the value: accepted, the count is exactly value and gas, within the budget; refused, nothing is booked, and the reason is the cap on the value or the budget on value and gas, so the cap per operation holds the value alone and nothing else refuses; a sum that wraps is a refusal. The limits are not symbolic because the product's overflow check divides by their sum, and with that sum symbolic the solver does not finish [V 2026-12-26: under Halmos, with the limits symbolic the proof itself ran into the solver's 60 s, and so did its breaks with a symbolic price beside them; with the limits fixed the proof and its three breaks take seconds] |
| `check_period_native_sameDay` | a budget per day (#663): two plain native transfers on the same day are summed and held to the budget as without a period |
| `check_period_native_nextDay` | a plain native transfer on one day and one on the next: the next day starts the budget afresh, so the second transfer is refused only past the cap, whatever the first day spent, and the count is then its value alone; refused, it leaves the first day's count as it was |
| `check_period_native_noEarlierDay` | a transfer on one day and one on the day before: once a day is seen, an earlier one is refused, whatever its value |
| `check_period_token_sameDay` | the same day for two token transfers: the token's count is their sum, within its budget |
| `check_period_token_nextDay` | the next day for a token: the token's count starts afresh with the day, so the second transfer is refused only past the cap, and the count is then its amount alone |

[V] (`contracts/test/BudgetProof.t.sol`, `contracts/lib/kernel/src/Kernel.sol:330-332`, `contracts/lib/account-abstraction/contracts/core/EntryPoint.sol:571-573`):
- Kernel's `execute` is `ExecLib.execute(mode, data)` behind its access check. The harness's account runs exactly that on the `callData` the policy judged, so the faithfulness proofs execute what was validated.
- A refusal is modelled as the EntryPoint handles it: `handleOps` reverts with `FailedOp` ("AA24 signature error"). That revert also undoes what the policy booked for the earlier legs of a refused batch. The policy books leg by leg and returns its refusal without reverting, so this undo is the EntryPoint's.

**Each rule broken alone** (`scripts/kontrol-break.py`): the workflow breaks one rule at a time in a copy of the policy and requires its proof to fail with a counterexample.

| Break | Proof that must fail |
|---|---|
| `token-cap`: the token's cap per operation off by one | `check_tokenTransfer_oneOp` |
| `token-budget`: the token budget off by one | `check_tokenTransfer_twoOps` |
| `native-cap`: the native cap per operation off by one | `check_nativeTransfer_oneOp` |
| `native-budget`: the native budget off by one | `check_nativeTransfer_twoOps` |
| `token-sum-per-operation`: each leg counted alone | `check_tokenBatch_twoLegs` |
| `batch-legs-summed`: a batch's value is its last leg's | `check_nativeBatch_twoLegs` |
| `safe-inner-value`: a Safe transaction's inner value not counted | `check_safe_innerValue` |
| `multisend-legs-summed`: a multiSend's value is its last leg's | `check_safe_multiSend_twoLegs` |
| `call-value-counted`: a call's value not counted | `check_faithful_batch` |
| `token-amount-booked-short`: half of a transfer's amount booked | `check_faithful_single` |
| `allowance-left-open`: an allowance left open at the end of the operation accepted | `check_allowance_mustBeWithdrawn` |
| `carried-token-count-ignored`: the install writes 0 for a token's carried count (in `PolicyInstall.sol`) | `check_carried_token` |
| `carried-native-count-ignored`: the install writes 0 for the carried native count (in `PolicyInstall.sol`) | `check_carried_native` |
| `token-total-passed`: a token's total off by one | `check_total_token_twoPeriods` |
| `token-total-booked-short`: half of a transfer's amount booked to the token's total | `check_total_token_twoPeriods` |
| `native-total-passed`: the native total off by one | `check_total_native_twoPeriods` |
| `native-total-booked-short`: half of an operation's charge booked to the native total | `check_total_native_twoPeriods` |
| `carried-token-total-ignored`: the install writes 0 for a token total's carried count (in `PolicyInstall.sol`) | `check_total_carried_token` |
| `carried-native-total-ignored`: the install writes 0 for the native total's carried count (in `PolicyInstall.sol`) | `check_total_carried_native` |
| `gas-not-charged`: the gas the account pays not charged to the native budget | `check_nativeTransfer_gasCharged` |
| `pre-verification-gas-not-counted`: `preVerificationGas` left out of the most the operation can cost | `check_nativeTransfer_gasCharged` |
| `gas-not-priced`: the most the operation can cost is its gas, not its gas at its price | `check_nativeTransfer_gasCharged` |
| `call-gas-limit-read-as-verification`: the verification half of `accountGasLimits` counted twice, the call half never (the limits differ, so it shows) | `check_nativeTransfer_gasCharged` |
| `period-not-marked`: a new period not marked as seen, so every operation starts the native budget afresh | `check_period_native_sameDay` |
| `period-not-turned`: a new period does not start the native budget afresh | `check_period_native_nextDay` |
| `earlier-period-admitted`: an operation naming a period before the one seen not refused | `check_period_native_noEarlierDay` |
| `token-period-not-marked`: a period new to a token not marked, so every operation starts the token's count afresh (in `PolicyLedger.sol`) | `check_period_token_sameDay` |
| `token-count-not-turned`: a period new to a token does not start its count afresh (in `PolicyLedger.sol`) | `check_period_token_nextDay` |

Three of these fail their proof with a real counterexample, but not at the assertion the row names [V the failing nodes in the job logs of [run 46274713675](https://github.com/postcryptum-research/agent-keys/actions/runs/46274713675)]. With `batch-legs-summed` and `multisend-legs-summed` the failing node is an arithmetic overflow in the harness's own `v1 + v2`: the broken policy accepts a second leg of 1 ether with a first leg so large that the sum reaches 2^256. With `call-value-counted` it is an `assert` on a model that sends 10 ether and 1 wei, more than the harness's account holds, so the executed call fails and `assert(ok)` is the one that fails [I from the model; Kontrol's output does not name the line].

What breaking them one at a time found: with the budgets set at first (a token cap of 100 and a token budget of 250, a native cap of 1 ether and a native budget of 5 ether), two operations could never reach the budget. A broken budget check could not show. The run below caught the token budget's break only because the cap was broken with it. The budgets are now 150 and 1.5 ether, reachable within two operations.

**The run of 2026-11-24** ([issue #124](https://github.com/postcryptum-research/agent-keys/issues/124#issuecomment-7131857893)):
- Setup: image `runtimeverificationinc/kontrol:ubuntu-jammy-1.0.255`, a copy of `contracts/` with this one test, the container limited to 12 CPUs and 11 GB.
- `kontrol build`: 3 min 24 s.
- `kontrol prove` with three workers: 6 min 41 s of wall time, about 4 GB of memory at the peak seen. The three proofs took 2 min 52 s, 2 min 42 s and 4 min 37 s.
- With three rules broken at once (the token budget off by one, the token's cap not checked, the native cap off by one), every proof fails, with the counterexamples `amount = 101` and `value = 1000000000000000001`, in 10 min 56 s.

**In CI:** `.github/workflows/kontrol.yml` runs the proofs, and each break in a job of its own, by hand, once a week, and on a pull request that changes `AgentPolicy.sol`, the harness, the breaks, `foundry.toml` or the workflow. The `prove` job requires Kontrol's summary to say that every `check_` function of the three harnesses ran and passed ("Finished 17/17 completed. 17 passed. 0 failed.", the number counted from the files). With several workers Kontrol prints no node counts per proof, so that job cannot see a vacuous proof, one none of whose paths reach its end: vacuity is held by the breaks, each of which must fail its proof with a failing node, and, for the payee proofs, by the witness below. The image is pinned by digest. Kontrol sends anonymous usage data unless `KPROFILE_TELEMETRY_DISABLED=true` is set, as the workflow does. The command to run it by hand is in the harness's header. Its first run, on GitHub's `ubuntu-latest` runner on 2026-11-24 ([#135](https://github.com/postcryptum-research/agent-keys/pull/135)), passed all three proofs: pulling the image took 45 s, `kontrol build` 2 min 9 s, and `kontrol prove` with three workers 6 min 49 s, about 10 min 30 s for the whole job.

**The run of the eleven proofs on 2026-11-25**, on the policy of master `60e773be7c7f071a4e5a69f84e7af3697092a4ef` (with #191, merged into this harness; [the run](https://github.com/postcryptum-research/agent-keys/actions/runs/45661617595), GitHub's `ubuntu-latest`, four vCPUs):
- **Proofs:** all eleven passed, none vacuous; the `prove` job took 34 min with three workers.
- **Each proof's time:**

  | Proof | Time |
  |---|---|
  | `check_faithful_single` | 3 min 43 s |
  | `check_nativeTransfer_oneOp` | 3 min 56 s |
  | `check_tokenTransfer_oneOp` | 4 min 31 s |
  | `check_safe_innerValue` | 5 min 2 s |
  | `check_faithful_batch` | 5 min 52 s |
  | `check_nativeBatch_twoLegs` | 5 min 54 s |
  | `check_tokenBatch_twoLegs` | 6 min 29 s |
  | `check_safe_multiSend_twoLegs` | 9 min 1 s |
  | `check_tokenTransfer_twoOps` | 10 min 5 s |
  | `check_nativeTransfer_twoOps` | 10 min 40 s |
  | `check_allowance_mustBeWithdrawn` | 14 min 14 s |

- **Breaks:** each of the ten made its proof fail, in a job of its own of 9 to 16 min, beside the proofs.
- **The policy deployed since 2026-11-26** adds the batch rule of #206. Kontrol ran on it in that pull request's checks ([run 45702180453](https://github.com/postcryptum-research/agent-keys/actions/runs/45702180453)): the eleven proofs passed and each of the ten breaks failed its proof.
- **The policy that admits a decoder's call** (#80, the section "a call a decoder judged" above): run on 2026-11-26 on a workstation of 24 cores with the same image. The eleven proofs passed, none vacuous, in 17 min 41 s with the build and eight workers; each of the ten breaks made its proof fail. The source proved differs from the committed one in sixteen comment lines, and comments are not in the bytecode (`bytecode_hash = "none"`).

**A call a venue's decoder judged** ([#225](https://github.com/postcryptum-research/agent-keys/issues/225)). `contracts/test/VenueCallProof.t.sol` states the rule of #222 with symbolic amounts, under a mandate with one venue whose decoder answers what its order says:

| Proof | What holds, for any amounts |
|---|---|
| `check_venueCall_valueCounted` | the native value of a call a decoder judged is accepted only within the cap per operation and booked exactly; a refusal books nothing |
| `check_venueCall_priced` | the price a decoder puts on a call is accepted only within the token's cap per operation and booked exactly |
| `check_venueCall_onlyThatCall` | the leg after a registration made with another value than the one registered is refused |
| `check_venueCall_aRegistrationAlone` | a registration without its call is refused, as the only leg of a batch and as a single call, whatever it registers, and books nothing |

| Break | Proof that must fail |
|---|---|
| `venue-call-value-counted`: the judged call's value not counted | `check_venueCall_valueCounted` |
| `venue-call-price-capped`: the token's cap off by one for a registration | `check_venueCall_priced` |
| `venue-call-is-the-registered-one`: the leg's hash not compared | `check_venueCall_onlyThatCall` |
| `venue-call-registration-alone`: the check where validation ends removed | `check_venueCall_aRegistrationAlone` |

The third proof rests on the prover treating the hash as free of collisions. `contracts/test/VenueCallProofSamples.t.sol` runs the four statements on sample values under `forge test`, and holds that the cases they are about are accepted at all.

**The lemma the four are built with.** `contracts/test/VenueCallLemmas.k`, a theorem with no assumption in it: the difference of two words is zero exactly when the words are equal. solc's IR, which the contracts are compiled through, tests two words for equality by subtracting them, and the policy tests the hash of the call made against the registered one that way. Kontrol's rule that hashes of different data differ (`keccak-inj` in its `keccak.md` `[V: the file in the workflow's image]`) is stated for an equality of hashes and does not see one in a difference. Without the lemma `check_venueCall_onlyThatCall` fails at one node, on a path where the hashes of two different calls are equal `[V 2026-12-28, the failing node in the log of [the job](https://github.com/postcryptum-research/agent-keys/actions/runs/52167636901/job/161315019382)]`. The proof then fails whether the rule is in place or removed, so its break shows nothing. With the lemma, in the workflow's image with 4 processors and 12 GB, the proof passes in 3 min 10 s, and with `venue-call-is-the-registered-one` it fails at a node whose path asks only that the two values differ `[V 2026-12-28]`. The workflow builds the proofs and the breaks of this harness with the lemma, and Halmos needs none.

**The run of 2026-11-26**, on a workstation of 24 cores with the pinned image, on the policy of #228: the four proofs pass, none vacuous, in 13 min 2 s with the build and four workers; each of the four breaks makes its proof fail with a failing node. CI's `kontrol` workflow now builds both harnesses, proves all fifteen statements and runs all fourteen breaks.

**Where a token goes.** The proofs above bound how much leaves, not where it goes. `contracts/test/PayeeProof.t.sol` states the payee list's rule, under a mandate with one token whose limit lists one payee:

| Proof | What it states, for any recipient word and any amount |
|---|---|
| `check_payee_listed` | a `transfer` of a token with a payee list is accepted only when the word naming the recipient is the listed payee's address, with nothing in the 96 bits above it (a token reads the low 160 bits, so a word with more in it would be judged as one address and pay another). It passes over refused paths only: see the witness below |
| `check_payee_highBits` | the listed payee's address with any bits above it is refused: the same rule, with the low 160 bits fixed to the payee |

| Break | Proof that must fail |
|---|---|
| `payee-list-ignored`: the payee list not consulted | `check_payee_listed` |
| `payee-high-bits-ignored`: the bits above the address not checked | `check_payee_highBits` |

Why two proofs: with the guard on the high bits removed, `check_payee_listed` still passed in CI and in a fresh copy, while a concrete test caught the break. Without the guard the policy looks the payee up under the word with its high bits masked off, and the prover did not relate that key to the listed address's, so in its search no transfer was accepted and the assertion was never reached. `check_payee_highBits` fixes the low 160 bits to the payee, the key resolves, and the break shows.

**The witness of 2026-12-01.** The same holds of `check_payee_listed` on the policy as it is. `contracts/test/PayeeWitness.t.sol` has two proofs that each assert that no transfer is accepted. With the recipient word symbolic, the witness passes: the prover reaches no accepted transfer, although one exists. With the recipient fixed to the listed payee, it fails with a counterexample (`amount = 0`): the transfer is accepted. In the proof's graph (`kontrol show`), both branches, on whether the word has bits above the address, end refused. So `check_payee_listed` catches a payee list that is not consulted at all (its break removes the lookup and the guard together) and no more; what is proven is `check_payee_highBits`, and that another address is refused and the payee accepted rests on the tests below. CI's `payee-witness` job requires both outcomes, and fails if the first ever changes.

`contracts/test/PayeeProofSamples.t.sol` runs both statements on sample values under `forge test` (the payee, another address, the payee with a bit above the address set, each within and over the cap), and holds that a transfer to the payee is accepted at all. With either break applied, all three of its tests fail [V 2026-12-01, each break applied by `scripts/kontrol-break.py` to a copy of the policy]. The other paths that read the same word, `approve`, `increaseAllowance`, `transferFrom`'s recipient, a Safe's inner calls and a batch's legs, are held by tests (`test_payees_*` in `AgentPermission.t.sol`, `PayeeProbes.t.sol`), not by a proof; so is an x402 authorization's recipient. CI's `kontrol` workflow builds the three harnesses, proves all nineteen statements (seventeen before the two of #287), runs all nineteen breaks and checks the two payee witnesses.

**The run of the seventeen proofs on 2026-11-29** ([run 46274713675](https://github.com/postcryptum-research/agent-keys/actions/runs/46274713675), GitHub's `ubuntu-latest`, the pinned image): all seventeen passed, and each of the seventeen breaks failed its proof with a failing node, in a job of its own of 10 to 30 min. `kontrol build` took 3 min 58 s and `kontrol prove` with three workers 103 min 36 s; the same seventeen took 47 min 47 s in another run that day ([run 46274693981](https://github.com/postcryptum-research/agent-keys/actions/runs/46274693981)). The run covers the policy of commit `67e3760753f531b079ccb16f651ee3755c8e221b` (the head of #277, merged for the run into its base as `92d04f71554d9e90b22ede3495dc29625902b143`), which is the policy deployed on 2026-11-28 from `0359e51a09c18f1e93902587fc8373c4350668da` but for comments [V `git diff` of `contracts/src` between the two]. Master's policy has changed since: #270, merged on 2026-12-01, asks the shape judge with a gas bound and makes who paused a module readable (#263, #264). The seventeen ran on that policy on 2026-12-01, in the checks of #288 ([run 46630945656](https://github.com/postcryptum-research/agent-keys/actions/runs/46630945656), master `9f2ca869b4f94bcabbdcb120c6e2e7c75e008714` with #288 merged in as `6ff3837440566a5a522303ed659fe7336d3bd700`): all seventeen passed, `kontrol prove` taking 61 min 38 s, and each of the seventeen breaks failed its proof. The workflow runs again on master every Monday, and on each pull request that changes the policy.

**An authorization in the native token's face.** Where the native token is an ERC-20 too (#251), an x402 authorization in that face is charged to four counts at its registration: the face's of the period and its total, in the face's units, and the native budget's of the period and its total, at the face's scale. A reclaim of the authorization, expired and unused, gives each back once (finding AK8-11 of the eighth audit). `contracts/test/NativeFaceProof.t.sol` states that, under a mandate with a budget per day and a total beside the native budget and the face's (issue [#568](https://github.com/postcryptum-research/agent-keys/issues/568), its second step). The native limits are 100, 150 and 160 of the face's units, the face's own are wider, and the reclaim goes the way a real account's does: the policy's fallback and its DELEGATECALL into `PolicyRecords`.

| Proof | What it states, for any amounts |
|---|---|
| `check_register_oneOp` | a registration is accepted only for an amount above zero within the native cap per operation, and is then booked to all four counts, the native two at the face's scale; refused, it books nothing |
| `check_register_twoOps` | a transfer of the face and then a registration, each accepted or refused: the counts are exactly the sum of what was accepted, and the period's native count stays within its budget |
| `check_reclaim_exactlyOnce` | after a transfer and a registration, the reclaim returns each count to exactly the transfer's charge; a second reclaim is refused and changes nothing |
| `check_reclaim_live` | at any second before the authorization's end the reclaim is refused and the counts hold its charge |
| `check_reclaim_settled` | an authorization the token reports used, its answer for a settled and for a cancelled one, is not reclaimed: the charge stays |
| `check_reclaim_earlierPeriod` | a registration of one day and a transfer of the next: the reclaim leaves both counts of the current day as they are and returns the charge to both totals |
| `check_reclaim_carriedTotals` | totals carried from a predecessor's symbolic answers, cut to their totals at the install: a registration is booked on top of them and its reclaim returns them exactly to what was carried |
| `check_reclaim_earlierInstallation` | a registration under an installation that ended: the installation that followed gives nothing back for it, and its counts do not move |
| `check_scale_eighteenDecimals`, `check_scale_noDecimals` | the scale at its two ends (one unit is one wei; one unit is 10^18 wei), with the face's own limits at the top of their type: an amount is accepted only where its native value is within the native cap, never by a product that wrapped or a count cut to its width, and it is charged and given back at that scale |

| Break | Proof that must fail |
|---|---|
| `face-charge-not-native`: what the face moved not added to the native value | `check_register_oneOp` |
| `face-refund-not-native`: the reclaim gives the native counts nothing back | `check_reclaim_exactlyOnce` |
| `face-refund-short`: the native count's refund halved | `check_scale_noDecimals` |
| `face-total-refund-short`: the native total's refund halved | `check_scale_noDecimals` |
| `reclaimed-twice`: the registration not deleted at the reclaim | `check_reclaim_exactlyOnce` |
| `reclaimed-while-live`: the authorization's end not checked | `check_reclaim_live` |
| `reclaimed-though-settled`: the token not asked | `check_reclaim_settled` |
| `earlier-period-refunded`: the native count refunded whatever period the charge was in | `check_reclaim_earlierPeriod` |
| `native-total-not-refunded`: the native total not given back | `check_reclaim_carriedTotals` |

A proof that begins "if the registration was refused, stop" also passes where every registration is refused. `contracts/test/NativeFaceWitness.t.sol` holds that this is not so: it asserts that no registration is accepted and that no reclaim succeeds, and both must fail with a counterexample. `scripts/halmos.py` requires that on every pull request; under Kontrol the breaks hold it: to fail, each proof they name has to reach an accepted registration, and two of the five that run there in CI a reclaim that went through.

What it does not state. It follows one authorization, with one transfer beside it where an earlier charge is needed: histories of any length stay with the fuzzing (`testFuzz_face_reclaimsReturnWhatTheyCharged` in `NativeFaceCoverage.t.sol`) and with the model in Lean and its replay on the contract ([`ACCOUNTING_MODEL.md`](ACCOUNTING_MODEL.md)). Gas is not charged in these operations, so that a reclaim does not return the gas of the registering operation is that file's test, not a proof. Three proofs have no break of their own: `check_register_twoOps` (the native budget's break is `BudgetProof`'s), `check_reclaim_earlierInstallation` and `check_scale_eighteenDecimals`. A registration left open when its installation ends cannot be reclaimed under the next one, which the proof records as the contract has it; where the next installation carries the counts, they hold that charge `[I: the carried counts are the predecessor's own, read at the install]`, and whether a total over the mandate's life should lose that amount for good is an open question of the issue.

The amounts are small on purpose. With the native cap at 100,000 of the face's units the same proofs needed 40 to 180 s each under Halmos, three of them past its limit of 60 s for one query; with the cap at 100 each takes under 6 s `[V 2026-12-25, Halmos 0.3.3]`. The rule does not depend on the limits' size, and the scale has its own two proofs.

**Which of the ten Kontrol proves.** Six, each in a job of its own of `.github/workflows/kontrol.yml`: the two of the registration and the four of a reclaim under one installation (`check_register_oneOp`, `check_register_twoOps`, `check_reclaim_exactlyOnce`, `check_reclaim_live`, `check_reclaim_settled`, `check_reclaim_earlierPeriod`), with five of the six breaks whose proof is one of them. The other four install the mandate a second time in their body (`check_reclaim_carriedTotals`, `check_reclaim_earlierInstallation` and the two of the scale), and Kontrol 1.0.255 finished none of them: each came to a number of nodes and added none after it, with the prover at work, until the run was stopped by hand `[V 2026-12-25, the workflow's image with 4 processors and 12 GB a run: `check_reclaim_earlierInstallation` at 166 nodes with no step in 1 h 50 min, `check_scale_noDecimals` at 228 in 1 h 45 min, `check_reclaim_carriedTotals` at 395 in 70 min, `check_scale_eighteenDecimals` at 225 in 31 min]`. The lemmas below do not change that `[V 2026-12-25 and 2026-12-26]`: with their rules about offsets `check_reclaim_earlierInstallation` stood at 166 nodes and `check_scale_noDecimals` at 242 for an hour each, and at the same nodes with the buffer lemma beside them; with the module `FACE-OFFSETS` `check_reclaim_carriedTotals` stood at 435 nodes for 2 h 8 min and `check_scale_eighteenDecimals` at 240 for 2 h 20 min. A copy of `check_scale_noDecimals` with its install in `setUp` and none in its body did not stand `[V 2026-12-25]`, so the two of the scale may come under Kontrol in a harness of their own; that is not done here. The four, and the two breaks whose proof is one of them (`face-refund-short`, `native-total-not-refunded`), are Halmos's alone. In CI so is a third break, `earlier-period-refunded`: Kontrol fails its proof with it, and took 2 h 29 min 38 s to say so (below), which a hosted runner's six hours would not hold `[I: from that time and a runner's slower processor]`. The workflow names them (`FACE_HALMOS_ONLY_PROOFS`, `FACE_HALMOS_ONLY_BREAKS`), and fails where a name there is no proof of the harness, or where a break's proof is one of the four and the break is not named.

**The lemmas the six are built with.** `contracts/test/NativeFaceLemmas.k`, in two modules. The workflow puts the file beside its copy of this harness, with a `kontrol.toml` that imports one of them, and builds the other three harnesses without it.

- **`FACE-BUFFER`, a theorem, for all six:** a buffer of W bytes that holds X equals a constant of W bytes exactly when X is that constant's number. KEVM has it for 32 bytes (`buf-as-int` in its `bytes-simplification.k` `[V: the file in the workflow's image]`), and the policy packs two counts of 16 bytes into one slot. Without the lemma the four proofs of a reclaim fail `[V 2026-12-25]`. The path it closes, read in a failing node of the copy above: "the count's sixteen bytes are zero" beside "the count is not zero", with a model of an amount of 1 and nothing moved, which no execution takes. With it `check_register_oneOp` passes in 12 min 6 s, `check_reclaim_live` in 18 min 58 s, `check_reclaim_settled` in 18 min 59 s and `check_register_twoOps` in 44 min 1 s `[V 2026-12-26]`.
- **`FACE-OFFSETS`, the theorem and an assumption, for `check_reclaim_exactlyOnce` and `check_reclaim_earlierPeriod` alone** (the workflow's `FACE_OFFSET_PROOFS`) and for their three breaks. The assumption: a storage location a small offset past one hash is not another hash, nor another hash's location at a different small offset. A struct kept in a mapping has its words at the hash of its key and in the slots after it ([Solidity's layout of storage](https://docs.soliditylang.org/en/v0.8.30/internals/layout_in_storage.html#mappings-and-dynamic-arrays)), and that no other mapping's entry falls on them is what every contract with two mappings relies on `[I]`. Kontrol's own lemmas about `keccak` assume in the same manner that a hash of symbolic data is no given constant and lies at least 32 from both ends of its range, and have no rule for a hash with an offset against another hash `[V: `keccak.md` in the workflow's image]`. With the theorem alone the two fail at a read of a registration's second word, `keccak(..) + 1`, that stays undecided against a write to another mapping's entry `[V 2026-12-26, the failing node of each]`; with the assumption they pass, in 43 min 48 s and 1 h 23 min 7 s `[V 2026-12-26]`. So under Kontrol these two are proofs under the assumption, and the other four are not.

A lemma that turns a comparison into "false" could also make a proof pass by leaving it no path, so here the breaks carry more than elsewhere. Each of the six breaks whose proof Kontrol proves fails that proof with the lemmas in place, at a failing node with a model `[V 2026-12-26]`: under `FACE-BUFFER`, `face-charge-not-native` in 25 min 39 s, `reclaimed-though-settled` in 40 min 13 s and `reclaimed-while-live` in 41 min 3 s; under the seven rules of `FACE-OFFSETS`, `face-refund-not-native` in 1 h 31 min 20 s, `reclaimed-twice` in 1 h 57 min 33 s and `earlier-period-refunded` in 2 h 29 min 38 s. A break takes longer than its proof because Kontrol, once it has found the failure, writes a report of it: for `face-charge-not-native` under the seven rules the failure was found 28 min in and the report took 37 min more.

All of these ran in the workflow's image with 4 processors and 12 GB a run, on this harness as it was before `forge fmt` moved its line breaks. The six proofs' times and the three breaks under `FACE-OFFSETS` are of runs with the rules in files of their own; from the one file of two modules that the repository has ran the three breaks under `FACE-BUFFER`, and one proof of each module again: `check_reclaim_settled` with `FACE-BUFFER` passes in 16 min 27 s and `check_reclaim_exactlyOnce` with `FACE-OFFSETS` in 40 min 9 s `[V 2026-12-26]`. The rules are the same seven.

**Faithfulness inside a Safe.** The faithfulness proofs of `BudgetProof.t.sol` execute the account's own paths. `contracts/test/SafeFaithfulProof.t.sol` executes a Safe's (#663, item A): a 1-of-1 Safe the account owns, the Safe's own code at the revision `lib/safe-smart-account` pins behind a proxy of its factory, and MultiSend. The rule under proof is what #190 taught: a Safe does not revert when its inner call fails if the transaction names a `safeTxGas` or a `gasPrice` (`require(success || safeTxGas != 0 || gasPrice != 0)` in `Safe.execTransaction`), so the policy would have booked a call that was not made; the judge holds the three gas words to 0 (#191), and with them at 0 the Safe fails with its inner call and Kernel's batch with the Safe. The three gas words (`safeTxGas`, `baseGas`, `gasPrice`) are symbolic in every proof: whatever the agent puts in them, either the operation is refused or the Safe's success is the inner call's; and each proof states what left the Safe as well as what reached the payee, since a `gasPrice` would pay a refund out of the Safe to a receiver the agent picks. The Safe holds less than the cap per operation, so that an accepted transfer can fail at execution (the policy cannot read the Safe's balance at validation, ERC-7562). The signature is the pre-validated one the account gives (v = 1, r = the owner), which the Safe accepts from its owner as msg.sender.

| Proof | What it states, for any amounts and any three gas words |
|---|---|
| `check_safe_faithful_value` | a Safe transaction sending value to the payee, accepted: executed, the payee received exactly the native count booked, the Safe lost exactly that count and its nonce moved once; failed, nothing reached the payee, nothing left the Safe, the nonce did not move and the charge stays |
| `check_safe_faithful_token` | the same for a Safe transaction calling the token's `transfer`, the inner call judged as the account's own would be, for the token's count: the Safe's token balance down by exactly it, its native balance unmoved either way |
| `check_safe_faithful_multiSend` | the same for a Safe delegatecalling MultiSend with two legs of value: executed, the payee received exactly their booked sum and the Safe lost exactly it; failed, nothing (MultiSend reverts all its legs with the one that fails) |

| Break | Proof that must fail |
|---|---|
| `safe-tx-gas-not-held`: the judge (`SafeShapes.readSafeTransaction`) no longer holds `safeTxGas` to 0 | `check_safe_faithful_value` |
| `safe-gas-price-not-held`: the judge no longer holds `gasPrice` to 0 | `check_safe_faithful_value` |

Under the first break the prover finds the operation of #190: a `safeTxGas` other than 0 and a value over what the Safe holds, accepted, the inner call failed, the Safe reported success, the account's batch went through, the payee holds nothing and the policy booked the value. The break also fails the other two proofs and all four tests of `SafeFaithfulSamples.t.sol` `[V 2026-12-26]`. Under the second the prover finds the other way to the same operation, the `gasPrice` word of the Safe's line (`require(success || safeTxGas != 0 || gasPrice != 0)`): a `gasPrice` other than 0 and a value over the Safe's funds, accepted, the inner call failed, the Safe reported success and the value is booked. The first version of this harness built `gasPrice` at 0 in every proof, and that break passed all three: a proof holds a word only where the word is symbolic `[V 2026-12-27, the review of #683]`. The second break fails the other two proofs as well, run by hand (`check_safe_faithful_multiSend` in 64 paths and 6 min 9 s), and all four sample tests `[V 2026-12-27]`. No break of `baseGas` alone can fail a proof here: at a `gasPrice` of 0 the Safe never reads it (`handlePayment` runs only `if (gasPrice > 0)`), so its refusal is held by `AgentPermission.t.sol` alone, and this harness states nothing of it beyond that a `baseGas` word changes no outcome.

What it does not state. Why the Safe failed: under a prover the gas is symbolic (each `gasleft()` a fresh value), and the Safe's own `require(gasleft() >= ...)` (GS010) can fail at any amount, so a proof that said "failed only over the Safe's funds" has a counterexample at any value `[V 2026-12-26, Halmos: three counterexamples, GS010, an arithmetic underflow of gasleft() and a failed inner call at values within the funds]`. `SafeFaithfulSamples.t.sol` holds the reason on concrete values under `forge test`: within what the Safe holds the transaction executes and pays once and the Safe is down by exactly that, one wei over it fails as a whole with the charge kept and nothing out of the Safe, each of the three gas words is refused, and so is a value over the cap. That an accepted transaction executes at all under the prover, so that the first outcome is reached and the proofs are about it, `contracts/test/SafeFaithfulWitness.t.sol` holds as `NativeFaceWitness` does: each of its three statements says that no accepted transaction of its shape executes, and must fail. `baseGas`, `gasPrice`, the gas token and the refund receiver are 0 in every operation: a `gasPrice` other than 0 is the other word that lets a Safe swallow a failure, and it pays a refund out of the Safe; the judge refuses it as it refuses `safeTxGas`, which `AgentPermission.t.sol` and the differential fuzzing hold, and the Safe's refund arithmetic over a symbolic `gasUsed` is not a path a prover closes. Gas is not charged in these operations. One Safe transaction per operation, one or two legs, the shapes fixed. A token that moves another amount than it is told is not modelled, as in the account's faithfulness proofs.

**Under Halmos alone.** The three proofs and the two breaks are in `scripts/halmos.py` and so on every pull request. Kontrol was tried on them by hand with the workflow's image, the project being the policy, its libraries and this harness: it passes the three in 18 min 34 s with two workers (2 min 1 s to build, under 4 GB), and it passes `check_safe_faithful_value` with `safe-tx-gas-not-held` applied as well, where Halmos fails it. Six probes with concrete words say why: under Kontrol's gas model `gasleft()` is below 3000, so the Safe's own `require(gasleft() >= max(safeTxGas * 64 / 63, safeTxGas + 2500) + 500)` (GS010) reverts every Safe transaction, a plain transfer the Safe can pay among them, and only the failed branch of each proof is reached, which holds with or without the judge's hold `[V 2026-12-27, the review of #683: the six probes; the cause inferred from the two on gasleft(), not read from the nodes]`. The three witnesses of `SafeFaithfulWitness.t.sol`, each asserting that no accepted transaction of its shape executes, pass under Kontrol as well (17 min 35 s with two workers), the same statement seen directly `[V 2026-12-27, the review of #683]`. A Kontrol pass therefore states nothing of the branch that matters, and `.github/workflows/kontrol.yml` leaves the proofs and their breaks out (`SAFE_HALMOS_ONLY_BREAKS`; the `bites` job refuses a break of this harness not named there). Halmos reaches the executed branch, and `SafeFaithfulWitness.t.sol` holds that it does: each witness must fail with an executed transaction. `kontrol prove --use-gas`, which tracks gas through the whole proof, was tried on the three witnesses: `setUp` does not complete in 30 minutes at 12 GB with two workers, the backend stopping before any witness is reached `[V 2026-12-27, the review of #683]`; more memory or one worker was not tried.

**The same proofs under Halmos.** `scripts/halmos.py` runs the harnesses, unchanged, under Halmos 0.3.3, and `.github/workflows/halmos.yml` runs that on every pull request that touches `contracts/`. It requires what the Kontrol workflow requires, and each rule of its own is there for a way to pass without a proof:
- **Every `check_` function of the twelve harnesses passes**, the names read from the files, so one that did not run is a failure.
- **Each break fails its proof with a counterexample** that Halmos calls valid. A timeout, an unknown instruction or a proof none of whose paths reach its end is a failure.
- **No loop was cut at the bound.** Halmos unrolls loops to a bound (4 here) and says "PASS", with a warning, when that left paths unexplored. With a bound of 1 it says so of `check_allowance_mustBeWithdrawn` and `check_tokenBatch_twoLegs`, and the script refuses the run [V 2026-12-22].
- **Both witnesses of `NativeFaceWitness.t.sol` fail**, with an accepted registration and a reclaim that went through (above), **and the three of `SafeFaithfulWitness.t.sol`**, each with a Safe transaction that executed.
- **Both witnesses of `PayeeWitness.t.sol` find an accepted transfer**, with the recipient symbolic too, which Kontrol does not (above). So under Halmos `check_payee_listed` is about accepted transfers: of every recipient word, only the listed payee's address is accepted. With the bits above the address not checked (`payee-high-bits-ignored`) it fails, where under Kontrol it still passed [V 2026-12-22].

With four at a time the whole script took 53 s for 23 proofs, 25 breaks and the witnesses [V 2026-12-22, on `793223fe0a8c3c765ff544229b51407240ec9678`], and takes 2 min 18 s for 33 proofs, 33 breaks and the four witnesses, 39 of 39 as they must be [V 2026-12-25, with the harness of the native face], 3 min 55 s for 39 proofs, 42 breaks and the witnesses, 48 of 48 [V 2026-12-26, with the proofs of gas and of a budget per day, #663], 4 min 14 s for 42 proofs, 43 breaks and the three witness files, 51 of 51 [V 2026-12-26, with the Safe harness], and 9 min 24 s with two at a time for 42 proofs, 44 breaks and the three witness files, 52 of 52 [V 2026-12-27, with the three gas words symbolic and the Safe's balance stated], 5 min 20 s with four at a time for 53 proofs, 58 breaks and the three witness files, 67 of 67 [V 2026-12-29, with the validator's harness], and 6 min 20 s for 65 proofs, 71 breaks and the three, 81 of 81 [V 2026-12-29, with the signer's], and 6 min 17 s with six at a time for 83 proofs, 95 breaks and the three, 106 of 106 [V 2026-12-29, with the delayed recovery key's]. Kontrol, on the contracts of its parent branch, took 2 h 23 min for the job of the proofs and 11 to 52 min for each break ([run 50597300421](https://github.com/postcryptum-research/agent-keys/actions/runs/50597300421)). Halmos and what it needs, the solver z3 among it, are pinned by hash in `scripts/halmos-requirements.txt`. To run it: `python3 -m venv halmos-env`, `halmos-env/bin/pip install --require-hashes -r scripts/halmos-requirements.txt`, and `HALMOS=$PWD/halmos-env/bin/halmos scripts/halmos.py`.

The script gives a query five minutes, where Halmos's own limit is 60 s: on a CI machine a query of `earlier-period-refunded` ran past the 60 s, and the run failed with nothing wrong in it [V 2026-12-29]. A timeout stays a failure, so the longer limit lets nothing pass. For a break or a witness Halmos stops at the first counterexample it calls valid (`--early-exit`): the solver never answers some of the queries after it, those on the curve's equation among them, and each would take its five minutes. A proof has every query answered. With both, 65 proofs, 71 breaks and the three witness files take 4 min 4 s with six at a time, 81 of 81 [V 2026-12-29].

It stands beside Kontrol and does not replace it. Kontrol proves on KEVM, a formal semantics of the EVM. Halmos has a symbolic EVM of its own, a bound on every loop, and assumptions about `keccak256` (that two different inputs do not collide, among them), which is also how it relates a symbolic recipient to the listed one. A pull request learns from Halmos within minutes that a rule no longer holds; the stronger statement stays Kontrol's.

**What it does not prove** ([#130](https://github.com/postcryptum-research/agent-keys/issues/130)):
- **Of a decoder's call, the target and the calldata.** The four proofs below hold its value, its price, that it is the registered call as far as its value goes, and that a registration alone is refused. That the hash also binds the venue and the calldata is a matter of fixed shapes and not of amounts: the tests hold it (`VenueCallPairing.t.sol`). Nothing is proven of any real decoder's judgment: the harness's decoder answers what it is told.
- **Where value goes.** Of a token `transfer`'s recipient, one proof (`check_payee_highBits`) shows that the listed payee's address with bits set above it is refused; under Kontrol `check_payee_listed` reaches no accepted transfer (the witness above), so that every other recipient is refused rests on Halmos's proof, with its assumptions, and on the tests. The payee list is tested, not proven, on `approve`, `transferFrom`, a Safe's inner calls, a batch's legs and an x402 authorization. Native value has no payee list, so where it goes is held only by the allow-list of targets.
- **Any number of legs.** The batch, Safe and multiSend proofs fix the number of legs at two. A loop over a length the caller chooses stays with the fuzzing above.
- **Any encoding.** The shapes are well-formed encodings with symbolic amounts. Symbolic offsets, short or trailing bytes stay with the parsers' tests and the fuzzing.
- **Gas.** One proof, `check_nativeTransfer_gasCharged`, builds its operation with a symbolic price per gas and the three gas limits fixed, and holds the charge of the most it can cost to the native budget (#663); the limits are fixed for the solver's sake (the table above), so the sum of the limits is held with each term at one value, not symbolic: a term left out, or taken for another, shows because the three differ (100,000, 70,000 and 21,000), and nothing is shown of other limits. Every other proof builds its operations with `accountGasLimits`, `gasFees` and `preVerificationGas` at zero, so that its statement is about value alone. No proof has a symbolic gas limit. Every proof has an empty paymaster field: a paymaster's bill (#514), charged to a token at the mandate's price, and the ceiling on the price per gas are in no proof; `contracts/test/GasPaymaster.t.sol` holds them.
- **Periods and the native face.** Five proofs of the budget harness install a mandate with a budget per day (`_installPeriodic`) and hold the turn (#663): a count is of the day the operation names, summed within the day, started afresh by the next day and never taken back to an earlier one, for the native budget and for a token's; the proofs of the totals run two days too. Every other budget proof and the payee proofs install a mandate without a period, and the venue proofs one period that every operation names (`VenueCallProof.t.sol`). None of them has a native face (an ERC-20 that moves the native balance, whose charge counts as native value too): its charge and its reclaim have the harness of their own below.
- **"A refusal books nothing", of the policy alone.** In every proof that statement is the harness reverting on a refusal, as the EntryPoint's `handleOps` does (`FailedOp`, "AA24 signature error"). The policy books leg by leg and returns its refusal without reverting (the [V] note above), so the undo is the EntryPoint's, not shown of the policy.
- **Faithfulness beyond its model.** The faithfulness proofs replay the judged call through Kernel's `ExecLib` without Kernel's check of the caller, against a token that moves exactly the amount it is told (`Recorder`): a token that takes a fee or moves another amount is not modelled. They hold because the policy and the account decode with the same library at the same revision: `AgentPolicy.sol` imports `LibERC7579` from the Solady that Kernel pins, which Kernel's `ExecLib` decodes with, not from the repository's newer Solady. The two decode a well-formed batch alike and part on a malformed one: a batch whose length word lies past the end of its data is read by Kernel's copy from beyond, and refused by the newer one with `DecodingError()`. `contracts/test/DecoderPin.t.sol` fails if the policy's import is pointed at the newer copy [V 2026-12-01: with the import repointed in a copy of the policy, `test_policyDecodesWithTheAccountsCopy` fails with `DecodingError()`], and holds that its batch still tells the two copies apart.
- **Faithfulness inside a Safe.** The faithfulness proofs of `BudgetProof.t.sol` execute the account's single and batch paths; the differential tests were long the only evidence for a Safe's, and that evidence missed #190: a Safe transaction with a nonzero `safeTxGas` does not revert when its inner call fails, so a call the policy judged could go unmade, a withdrawal of an allowance among them. The fuzzing and this harness built Safe transactions with `safeTxGas` and `baseGas` at 0 and varied only `gasPrice`. The policy refuses both words other than 0 since #191. Since #193 the differential in `PolicyFuzz.t.sol` draws each of the three words other than 0 now and then (1, or any word) and requires the refusal, not only that the source and the recorded instance agree. This harness still builds them at 0 and does not run a Safe's execution. `SafeFaithfulProof.t.sol` does (above, "Faithfulness inside a Safe"): a value, a token transfer and a MultiSend through a real Safe, with the three gas words symbolic and the Safe's own balance stated, under Halmos (Kontrol reaches no Safe transaction that executes, above). A unit test runs one shape through the EntryPoint as well: `test_safe_aFailingInnerCallFailsTheOperation` (`AgentPermission.t.sol`) sends #190's operation with all three words at 0 through the EntryPoint, Kernel's batch, a Safe and the token. Validation accepts it, the withdrawal reverts at execution, the Safe reverts with it, and the operation's execution fails: no allowance stands and the Safe's nonce does not move. With the rule on `safeTxGas` removed and the withdrawal given a `safeTxGas` of 1, that test fails [V 2026-11-25]. What stays unproven there is a Safe of another revision than the pinned one, and a refund in a gas token or to a named receiver: the gas token and the refund receiver are 0 in every proof (with `gasPrice` held to 0 the Safe reads neither).

## Beyond fuzzing: a proof of the P-256 modules

### The validator

`P256Validator` holds one key for each account and judges that account's signatures: the owner's key where it is the root validator, which can do anything the account can. It is small enough to be stated whole ([#663](https://github.com/postcryptum-research/agent-keys/issues/663), item C). `contracts/test/P256ValidatorProof.t.sol` does, on the bytecode that is deployed, and Kontrol and Halmos prove it.

**The precompile is trusted, not proven.** Which signatures are valid is the chain's to say (EIP-7951, RIP-7212). A stand-in at the precompile's address answers yes to one question alone, five words the statement gives it, and no to anything else. So "accepted exactly when the precompile accepts this hash and signature under the installed key" is a statement about the question the validator asks: a word swapped, another account's key or another hash is another question, and is answered no. In the statements about what is refused before the question, the stand-in says yes to everything, so that nothing but the validator's own check refuses.

| Proof | What holds, for any words |
|---|---|
| `check_install` | a key is taken exactly when its x is not 0 and it is on the curve; then both words are stored as given, and otherwise nothing is |
| `check_install_knownPoints` | refused: the curve's point with x = 0, which the module would read as "no key" (#577), and points of the curve with x or y written past the field's prime, which the precompile would never accept |
| `check_install_length` | install data that is not 64 bytes is refused, at 0, 32, 63, 65 and 96 bytes |
| `check_install_once` | an account with a key cannot install another over it, whatever the words; the first key stays |
| `check_uninstall` | a removal clears both words, and another key can then be installed: the rotation |
| `check_uninstall_withoutKey` | refused where there is no key |
| `check_validate` | an operation is accepted (0) exactly when s is in the lower half of the order and the precompile accepts the operation's hash and the signature under the stored key; otherwise it is refused (1), without a revert; the key stays as it was |
| `check_erc1271` | the same of an ERC-1271 request, whoever asks |
| `check_signature_length` | a signature that is not 64 bytes is refused, at 0, 32, 63, 65 and 96 bytes, by both entries |
| `check_noKey` | an account without a key accepts nothing, before one was installed and after it was removed |
| `check_isolation` | an operation is judged under the key of the account that calls and never of the account it names; another account's install and removal leave the key alone |

`check_uninstall`, `check_validate` and `check_erc1271` write the key to storage and are of any two words with x not 0. A prover finds no point of the curve by itself, so of an installed key with no value given it could show nothing; any words are more than any key.

**Each rule broken alone** (`scripts/kontrol-break.py`, in `P256Validator.sol` and `P256Point.sol`):

| Break | Proof that must fail |
|---|---|
| `p256-key-written-over`: an install does not ask whether there is a key | `check_install_once` |
| `p256-install-longer-data`: install data of more than 64 bytes taken | `check_install_length` |
| `p256-key-off-the-curve`: the point not checked | `check_install` |
| `p256-key-with-x-zero`: x = 0 taken where the point is on the curve | `check_install_knownPoints` |
| `p256-x-past-the-prime`, `p256-y-past-the-prime`: that coordinate not held below the prime | `check_install_knownPoints` |
| `p256-y-left-behind`: a removal clears x alone | `check_uninstall` |
| `p256-removed-without-key`: a removal does not ask whether there is a key | `check_uninstall_withoutKey` |
| `p256-longer-signature`: a signature of more than 64 bytes taken | `check_signature_length` |
| `p256-no-key-asked-about`: the precompile asked about an account without a key | `check_noKey` |
| `p256-high-s-accepted`: the malleable form of a signature accepted | `check_validate` |
| `p256-r-and-s-swapped`: the precompile asked with r and s exchanged | `check_erc1271` |
| `p256-key-of-the-account-named`: an operation judged under the key of the account it names | `check_isolation` |

### The signer

`P256Signer` holds the agent's key: one for each permission of each account, and a count of the account's permissions that use it, which is what `isInitialized` answers from. `contracts/test/P256SignerProof.t.sol` states it whole, with the same stand-in. Ids are any words.

| Proof | What holds, for any words and any id |
|---|---|
| `check_install` | a key is taken exactly when its x is not 0 and it is on the curve; then both words are stored under the permission and it is counted, and otherwise nothing changes |
| `check_install_knownPoints`, `check_install_length` | refused as by the validator; the lengths are 0, 31, 32, 95, 97 and 128 bytes, the id's 32 among them |
| `check_install_once` | a permission with a key cannot get another over it, whatever the words; the first key and the count stay |
| `check_uninstall` | a removal clears both words and takes one off the count, at any count but 0 (a stored key was counted); another key can then be installed under the id |
| `check_uninstall_withoutKey` | refused where the permission has no key, whatever the account's count, which stays |
| `check_twoPermissions` | two permissions of an account have each their key and are counted each; the removal of one leaves the other's, and the count goes back to 0 with the second |
| `check_operation`, `check_erc1271` | accepted exactly when s is in the lower half of the order and the precompile accepts the hash and the signature under the permission's stored key; otherwise refused without a revert |
| `check_signature_length`, `check_noKey` | as for the validator |
| `check_isolation` | a signature is judged under the key of the permission named and of the account that calls: refused under another permission's key and under another account's of the same id, whatever account the operation names |

| Break | Proof that must fail |
|---|---|
| `signer-key-written-over`, `signer-install-longer-data`, `signer-key-off-the-curve`, `signer-key-with-x-zero`, `signer-y-left-behind`, `signer-removed-without-key`, `signer-longer-signature`, `signer-no-key-asked-about`, `signer-high-s-accepted`, `signer-r-and-s-swapped`, `signer-key-of-the-account-named` | the signer's proof of the same rule as the validator's break of that name (`check_operation` for the malleable form) |
| `signer-not-counted`: an install sets the count to 1 | `check_twoPermissions` |
| `signer-not-uncounted`: a removal leaves the count | `check_uninstall` |

**The assumption.** That two ids, or two accounts, are two places in storage rests on the provers' assumption that the hash has no collisions. A key has two words, at a hash and at the place after it, so with two permissions side by side the prover must know as well that one hash is not another plus 1. Halmos takes a storage location apart into its keys and its offset, which has that built in `[V: `SolidityStorage.decode` of its `sevm.py`]`. Kontrol has no such rule, so under it `check_twoPermissions` and `check_isolation`, and their breaks, are built with `FACE-OFFSETS` of `contracts/test/NativeFaceLemmas.k`, the assumption two proofs of the native face take (above). Without it both fail, at a read of the second id's x that stays undecided against the first id's second word, and `WORD-DIFFERENCE` of `VenueCallLemmas.k` in its place does not help [V 2026-12-29]. So under Kontrol these two are proofs under the assumption, and the other ten are not. With it in place each of their breaks still fails its proof, at a failing node with a model: `signer-not-counted` and `signer-key-of-the-account-named` [V 2026-12-29].

### The recovery key behind a delay

`TimelockedP256RecoveryValidator` keeps a cold key that can make itself the account's root, after a start that everybody can see and a delay the owner chose. `contracts/test/TimelockProof.t.sol` states what that promise rests on, for both kinds of instance: one for a mainnet, whose least delay is a day, and one for a rehearsal, with ten minutes.

| Proof | What holds, for any words and times |
|---|---|
| `check_install` | a key is taken exactly when its x is not 0, it is on the curve and its delay is between the instance's least and 30 days; then no recovery is on record |
| `check_install_knownPoints`, `check_install_length`, `check_install_once`, `check_uninstall_withoutKey` | as for the validator; the lengths are 0, 64, 95, 97 and 128 bytes |
| `check_uninstall` | the key, the delay and a start on record are cleared and the number of starts stays; a key installed next has no start |
| `check_startHash` | what the recovery key signs to start is the hash of the tag, the chain, this contract, the account and the number of starts |
| `check_start` | a start is taken exactly when none that can still be used is on record, s is in the lower half and the precompile accepts the digest under the account's key; then the takeover is ready the delay from now and the start is counted; otherwise nothing changes |
| `check_start_byAnyone` | the same signature is judged alike whoever sends it. Under Halmos alone, see below |
| `check_start_onceForASignature` | a signature that started one recovery starts no other, however long after |
| `check_takeover` | before it is root, the key's one call is accepted exactly when a start is on record and the precompile accepts the operation; the answer is valid from the start's time until 7 days after it, and the start stays on record |
| `check_takeover_otherCall` | a call with another hash than the takeover's is refused, whatever the signature: any selector and six words, and calls of 0, 4, 197 and 228 bytes |
| `check_takeover_afterDelay` | from the install through the start to the takeover: the answer is valid no sooner than the delay after the start, and that is at least the instance's least |
| `check_root` | as root, an operation is accepted exactly when the precompile accepts it; the first one accepted clears the start, so that after the handover there is no takeover without a new one |
| `check_erc1271` | an ERC-1271 request is refused, as root too |
| `check_signature_length`, `check_noKey` | refused by the start and by the operations, as root too |
| `check_isolation` | a start and an operation are judged under the key of the account started or calling, never of another: an operation is refused under another account's key and accepted under its own, whatever account it names; another account's start and removal leave this one's record |

Times are of 40 bits, about 34,000 years. That two calls, or two starts, have not one hash is assumed.

`check_start_byAnyone` and its break are Halmos's alone. Kontrol 1.0.255 takes an unknown sender as each account it knows and as none of them; in the last case it does not write down that it is none, asks the same again at the next step, and does so without end: after an hour the proof had 157 finished paths and still one that split ten ways [V 2026-12-29]. `check_start` has the harness itself as the sender, under both provers.

| Break | Proof that must fail |
|---|---|
| `timelock-key-written-over`, `timelock-install-longer-data`, `timelock-key-off-the-curve`, `timelock-key-with-x-zero`, `timelock-removed-without-key`, `timelock-longer-signature`, `timelock-no-key-asked-about`, `timelock-key-of-the-account-named` | the proof of the same rule as the validator's break of that name |
| `timelock-high-s-accepted`: the malleable form of a signature accepted | `check_root` |
| `timelock-delay-too-short`, `timelock-delay-too-long`: that end of the range not held | `check_takeover_afterDelay` |
| `timelock-start-left-behind`: a removal clears x alone | `check_uninstall` |
| `timelock-started-over`: a start taken while one can still be used | `check_start` |
| `timelock-start-unsigned`: a start taken without the key's signature | `check_isolation` |
| `timelock-start-by-the-account-alone`: a start taken from the account itself and nobody else | `check_start_byAnyone` |
| `timelock-start-not-counted`: a start does not raise the number | `check_start_onceForASignature` |
| `timelock-start-without-delay`: a takeover ready at once | `check_takeover_afterDelay` |
| `timelock-start-for-any-account`: the digest without the account | `check_startHash` |
| `timelock-takeover-any-call`: the recovery key's call not looked at | `check_takeover_otherCall` |
| `timelock-takeover-without-start`: a takeover with none on record | `check_takeover` |
| `timelock-takeover-at-once`, `timelock-takeover-for-ever`: the answer without its beginning, or without its end | `check_takeover` |
| `timelock-root-keeps-start`: the start left on record by the root's first operation | `check_root` |
| `timelock-answers-erc1271`: a signature vouched for | `check_erc1271` |

### The recovery key without a delay

`P256RecoveryValidator` is `P256Validator` under an address of its own, for a cold key, with two rules changed: it vouches for no message, and until it is the account's root it accepts one call, the takeover to itself (#816). `contracts/test/P256RecoveryProof.t.sol` runs the validator's eleven statements on this contract's own code, eight of them as they are, and three with what this contract must answer:

- `check_erc1271`: refused, whatever the key, the signature and the precompile's answer;
- `check_validate` and `check_isolation`: of the validator as the account's root, where it accepts an operation exactly as `P256Validator` does. The account of the statements answers which validation is its root, as Kernel does.

Two statements are of the validator before it is the root:

- `check_takeover`: the call that makes it the root, `changeRootValidator(its own id, address(1), "", "")`, is accepted exactly when the precompile accepts the operation's signature and `s` is in the lower half, under any other root;
- `check_takeover_otherCall`: a call whose hash is not that call's is refused whatever the signature, with the precompile accepting everything: at the takeover's length, with every word and the selector symbolic, and at four other lengths. That no other call has the takeover's hash is assumed, as for the key behind a delay.

What the statements do not cover is Kernel's part: that a validator which is not the root is asked only for a call whose selector it was granted, and that `changeRootValidator` makes its argument the root. `AgentPermission.t.sol` runs both on Kernel (`test_recovery_takesOverToItselfAlone`, over a takeover to an earlier recovery validator without a grant, to the owner's validator, with another hook word, with something to install and with bytes after the call; `test_recovery_aWiderGrantOpensNothing`).

| Broken in a copy | The proof that fails |
|---|---|
| `recovery-answers-erc1271`: a signature vouched for | `check_erc1271` |
| `recovery-takeover-any-call`: any call accepted before it is the root | `check_takeover_otherCall` |
| `recovery-takeover-unsigned`: the takeover without the key's signature | `check_takeover` |
| `recovery-root-signs-the-takeover-alone`: the root refused everything but the takeover | `check_validate` |
| `recovery-key-of-the-account-named`: the key of the account the operation names | `check_isolation` |

### Of all four

`contracts/test/P256ValidatorProofSamples.t.sol`, `P256SignerProofSamples.t.sol`, `TimelockProofSamples.t.sol` and `P256RecoveryProofSamples.t.sol` run the statements on sample values under `forge test`, and hold that a key is taken and a signature accepted at all. Foundry lets no code be put at the address of a precompile it has, so there the precompile's answers are mocked (`P256MockedPrecompile.sol`).

**Found while writing it.** The first stand-in had a function that set its answer. Halmos failed `check_isolation` with a hash whose first four bytes were that function's selector: what a precompile is asked begins with the hash, so the call went to the function and not to the answer. A contract at a precompile's address must have no function.

**The name Kontrol's proofs are built with.** `contracts/test/P256Lemmas.k`, a definition with no assumption in it: `#curveEquation(X, Y)` stands for P-256's equation as the contract computes it. Of two unknown words the solver cannot tell whether the equation can hold, and Kontrol gives a proof up where a branch stays undecided. Without the name `check_install` stood at that branch for 12 minutes under Kontrol's own setting of ten retries for a query, and was stopped; with two retries it ended with the solver's error after 44 s [V 2026-12-29]. Under the name both branches are open, and the proof shows that the key is taken on the one and refused on the other. Halmos closes the same proof without it.

**Two theorems.** They are built in beside that name, and neither assumes anything.
- `SHIFTED-OUT`, in the same file: a number of N bits, shifted right by N, is 0. Kontrol has no rule for it. The recovery's delay and its start are 48 bits each of one word, and without the rule "no start is on record" stays open beside a delay whose bits above the 48th are not 0: `check_install`, `check_start`, `check_takeover` and `check_root` then fail on a path no execution takes, and pass with it [V 2026-12-29].
- `WORD-DIFFERENCE`, of `contracts/test/VenueCallLemmas.k`: two words differ by 0 exactly when they are equal. The compiler compares the hash of the recovery key's call with the takeover's by subtracting them, the harness by their equality, and without the rule Kontrol takes the first for equal where it takes the second for different: `check_takeover_otherCall` fails there [V 2026-12-29].

**An unknown account under Kontrol.** Kontrol takes the hash of an unknown value for different from every known hash (`keccak-eq-conc-false` of its `keccak.md`) [V 1.0.255]. So where a contract looks up an unknown address in a mapping, the prover never follows the case in which it is an account the harness wrote a record for: it finds an empty record there. The modules look up the account that calls, which the harness knows, so nothing is dropped from what is proven of them. What the rule can hide is a mistake. If the recovery key's module read the key of the account an operation names (`timelock-key-of-the-account-named`), a refusal "whatever account is named" would still pass under Kontrol: the mistake shows only where `named` is the other account, and that case is never followed. Halmos follows it and refutes the break. So `check_isolation` asks about the other account by its own address besides `named`, in the validator's harness too, and says what is accepted whatever account is named; with both, each prover catches the break. The signer's keys lie under an id that is unknown itself, and two unknown hashes are compared by what they are made of, so there nothing is dropped. The same rule is why `check_payee_listed` reaches no accepted transfer under Kontrol (above).

**What the runs took** [V 2026-12-29]. Kontrol 1.0.255 passes the eleven in 11 min 58 s with two workers, after a build of 2 min 4 s, under 4 GB; the longest is `check_isolation`, 5 min alone in the form it has now. With `p256-key-off-the-curve` applied it fails `check_install` with x equal to the field's prime, in 1 min 29 s. Of the signer's twelve it passes ten in a run of all twelve that took 14 min 12 s, the longest `check_signature_length` with 5 min 15 s, and the two under the assumption in 9 min 7 s. Of the delayed recovery key's eighteen it passes the seventeen it is asked, in one run of 43 min, the longest `check_signature_length` with 15 min 22 s; `check_isolation` as it stands takes 13 min 26 s alone. The simple recovery key's eleven take 12 min 24 s, the longest `check_isolation` with 4 min 40 s. Halmos 0.3.3 passes the validator's eleven, the signer's twelve, the delayed recovery key's eighteen and the simple one's eleven, no loop cut at the bound, and fails the proof named for each of the fifty-one breaks with a counterexample it calls valid. In CI each break is a job of its own under Kontrol.

**What it does not prove.**
- **The curve.** The equation is written in the harness in the order the contract computes it, so the prover holds two expressions to be one and knows nothing of P-256. That the equation is the curve's is held by the keys that install under `forge test`, those of real hardware among them (`contracts/test/P256Validator.t.sol`).
- **Solady's fallback verifier.** Where a chain has no precompile, Solady's `P256` asks a verifier contract if there is one. The account at that address is empty in the harness, so nothing is said of a chain that relies on it.
- **Kernel's side.** That Kernel calls the module as the account, and refuses what the module refuses, is not modelled; the tests with the real Kernel hold it (`contracts/test/P256Validator.t.sol`, `AgentPermission.t.sol`).
- **Other lengths.** Any content, at the lengths named.

## Beyond fuzzing: a proof of the gas sponsor

`WhitelistPaymaster` pays the gas of the accounts its owner lists, out of one deposit that all of them share. What keeps one compromised agent from emptying it is a budget and a cap for each account, so `contracts/test/PaymasterProof.t.sol` states the charge and who may change it, under the same two provers (#663, item C) and on the code that is deployed, the rules it takes from `BasePaymaster` and OpenZeppelin's `Ownable` included.

| Proof | What holds, for any words |
|---|---|
| `check_charge` | an operation is sponsored exactly when its maximum cost is within the account's cap and within what is left; then what is left falls by that cost and nothing else changes; otherwise nothing changes, and the refusal is an answer, not a revert. There is no context, so no `postOp`, and no time range |
| `check_charge_twoOps` | two operations are never charged more than the budget together, and the second is judged by what the first left |
| `check_isolation` | an account's operations are charged to it alone, and an account that is not listed is sponsored for nothing but a cost of 0 |
| `check_onlyEntryPoint` | an operation is judged for the EntryPoint and not for another caller, the owner included, and nobody, the EntryPoint included, gets `postOp` run |
| `check_onlyEntryPoint_anyCaller` | the same refusals for a call from any address but the EntryPoint's. Under Halmos alone |
| `check_setSponsored` | exactly the owner lists an account; the budget and the cap are then the ones given, not added to what was left, and another account's stay |
| `check_onlyOwner` | nobody else withdraws the deposit, touches the stake or passes the ownership on, the deployer included; the owner's withdrawal asks the EntryPoint for the address and the amount given |

| Break | Proof that must fail |
|---|---|
| `paymaster-cap`: the cap per operation not looked at | `check_charge` |
| `paymaster-budget-reverts`: the budget not looked at, so that the charge reverts instead of being refused | `check_charge` |
| `paymaster-asks-for-postop`: a context returned | `check_charge` |
| `paymaster-not-charged`: an operation sponsored and not charged | `check_charge_twoOps` |
| `paymaster-budget-for-all`: one budget for every account | `check_isolation` |
| `paymaster-listed-by-anyone`: the owner not asked for on a listing | `check_setSponsored` |
| `paymaster-budget-added`: a new budget added to what was left | `check_setSponsored` |
| `paymaster-judges-for-anyone`, `paymaster-owner-not-asked`: the library's two checks of the caller, each taken away by an override | `check_onlyEntryPoint`, `check_onlyOwner` |

The caller is the harness and the owner any address, the harness among them: the contract compares the two, so this is a statement about any caller as well, and both provers finish it. The EntryPoint's address is in the contract's code and cannot be any address, so `check_onlyEntryPoint_anyCaller` has any caller instead, which Kontrol does not finish ("The recovery key behind a delay" says why).

`contracts/test/PaymasterProofSamples.t.sol` runs the statements on sample values under `forge test`, and lists an account and has its operation sponsored.

**What the runs took** [V 2026-12-29]. Kontrol 1.0.255 passes the six it is asked in 14 min 4 s with two workers, after a build of 2 min 35 s; the longest is `check_charge_twoOps`, 10 min. Halmos 0.3.3 passes the seven, no loop cut at the bound, and fails the proof named for each of the nine breaks with a counterexample it calls valid.

**What it does not prove.** The EntryPoint is a stand-in that writes down what it is asked. That the real one charges the deposit no more than the maximum cost, and refuses an operation whose paymaster answers 1, is its own; `contracts/test/Paymaster.t.sol` runs the real one.

## Beyond fuzzing: proofs of the payment channels

A payment channel is money the account has put into an escrow, out of which a seller is paid by vouchers: signed statements of how much the seller may take so far (#673). Two contracts of ours stand between the agent and that money. `X402ChannelDecoder` says which deposits and withdrawals the mandate allows. `VoucherValidator` says which vouchers are good, and it answers outside an operation, where the policy judges nothing: what it lets through is paid. Both are proven under the same two provers (#663, item C), on the code that is deployed.

**The vouchers**, `contracts/test/VoucherProof.t.sol`:

| Proof | What holds, for any words |
|---|---|
| `check_voucher` | a voucher that rests on one deposit is good exactly when all of this holds, whoever asks: the permission is installed and not invalidated since; its signer and its policy are the ones the validator reads; the time is in the mandate's window; the decoder has the code the owner pinned and is not paused; the hash is the account's own wrap of the decoder's; the deposit was charged in the channel's token, for the voucher's amount or more; the precompile accepts the signature under the permission's key, `s` in the lower half. Otherwise the answer is no, and not a revert |
| `check_deposits` | a voucher that rests on three deposits is good exactly when each was charged in the channel's token, their digests ascend, so that none counts twice, and the amount is at most their sum, which is taken without a wrap |
| `check_noDeposit` | with no deposit there is no voucher, not even one of 0 |
| `check_twoPolicies` | of a permission with two policies, ours may be either |
| `check_noVenue` | a decoder the mandate has no pin for makes nothing good, an address without code among them |
| `check_short` | a signature cut before the deposits is refused, at six lengths |
| `check_operation` | no operation passes this validator, one signed with a good voucher among them |
| `check_module` | it is a validator and no other module; it is installed when the account's own record says so; an install or a removal takes any data and keeps none |

**The deposits**, `contracts/test/ChannelDecoderProof.t.sol`:

| Proof | What holds, for any words |
|---|---|
| `check_deposit` | an order of ten words is a deposit exactly when each word is of its type, the payer is the account, no other key signs vouchers, the token is the decoder's, the receiver is one the owner listed and not zero, the delay is within the owner's, and the authorization ends after its first second. It is charged its amount, in the token, for no longer than the owner's life, and its digest is the token's own hash of the authorization: from the account to the collector, that amount, under the nonce of that channel and salt |
| `check_deposit_longList` | under a list of more than 16 receivers nothing is a deposit |
| `check_withdrawal` | the two calls of a withdrawal pass exactly when each word is of its type and the channel's payer is the account, and cost nothing |
| `check_otherCalls` | no other function passes, and neither call at another length |
| `check_voucher` | a voucher's hash is the escrow's own for the channel and the amount, and the digests are those `check_deposit` states, of the deposits listed into that channel, in their order: a voucher rests on what was judged and on nothing else |
| `check_voucher_form` | an amount past 128 bits is refused, and deposits that are no whole number of entries or more than 16 |
| `check_untouched` | a deposit is untouched exactly when the token has not seen its nonce from the account; a call never is |
| `check_config` | of a list of two, `checkConfig` takes exactly a config with a life, a delay from 15 minutes to 30 days, and receivers that are neither zero nor the same |
| `check_config_length` | it takes a list of one and of 16 receivers and refuses one of none or 17, and it looks at the last of 16 too; the receivers are known words here, the life and the delay any |

**What the runs took** [V 2026-12-30]. Kontrol 1.0.255 with two workers on 24 cores, after a build of 2 min 10 s each: the eight of the vouchers in 37 min 23 s, the longest `check_voucher`, 34 min; the nine of the deposits in 127 min 45 s, the longest `check_deposit`, 81 min, then `check_voucher_form`, 54 min. Halmos 0.3.3 passes the seventeen, no loop cut at the bound, and fails the proof named for each of the 52 breaks with a counterexample it calls valid. Kontrol too fails that proof under each of the 52.

The account, the policy, the decoder, the escrow and the token are stand-ins, and each answers one question: the one about this account, this permission, this decoder, this channel. To every other it says what the real one says of what it does not know. So a contract that asked about the wrong account would fail its proof, and not only one that misread the answer. A refusal has to be an answer: a prover passes over a path that reverts, and before the harness asserted that none does, two of the breaks went by unnoticed.

`contracts/test/VoucherProofSamples.t.sol` and `contracts/test/ChannelDecoderProofSamples.t.sol` run the statements on sample values under `forge test`, and each finds a good voucher, a good deposit and a good withdrawal, then spoils them one condition at a time.

| Break of `VoucherValidator` | Proof that must fail |
|---|---|
| `voucher-not-installed`, `voucher-invalidated-permission`: a permission that was never installed, or that the owner has invalidated | `check_voucher` |
| `voucher-any-signer`, `voucher-any-policy`: a permission held by another signer, or by another policy | `check_voucher` |
| `voucher-after-the-end`, `voucher-before-the-start`: the mandate's window, each end of it | `check_voucher` |
| `voucher-other-code`, `voucher-paused`: the decoder's code not compared with the pin, its pause not asked for | `check_voucher` |
| `voucher-hash-not-held`: the hash asked about not compared with the voucher's | `check_voucher` |
| `voucher-above-the-charge`, `voucher-other-token`: the amount not held to the deposits, or their token not to the channel's | `check_voucher` |
| `voucher-not-signed`, `voucher-no-key`: the signature not checked, or checked under no key | `check_voucher` |
| `voucher-deposit-twice`, `voucher-last-deposit-alone`: one deposit counted twice, or the last one taken for the sum | `check_deposits` |
| `voucher-of-nothing`: a voucher of 0 on no deposit | `check_noDeposit` |
| `voucher-first-policy-alone`: only the first of the permission's policies looked at | `check_twoPolicies` |
| `voucher-no-venue`: a pin of 0 taken for the code of an address that has none | `check_noVenue` |
| `voucher-short`: the length not asked for | `check_short` |
| `voucher-passes-an-operation`: an operation let through | `check_operation` |
| `voucher-any-module-type`, `voucher-installed-always` | `check_module` |

| Break of `X402ChannelDecoder` | Proof that must fail |
|---|---|
| `channel-another-payer`, `channel-another-key`, `channel-another-token`, `channel-another-receiver`, `channel-long-delay`, `channel-over-at-once`: a rule of a deposit taken out, each alone | `check_deposit` |
| `channel-receiver-zero`: the zero address taken for a receiver the owner listed | `check_deposit` |
| `channel-long-life`, `channel-one-second-more`, `channel-charges-nothing`: the earliest time, the latest time or the charge answered wrongly | `check_deposit` |
| `channel-deposit-of-any-channel`, `channel-deposit-to-the-escrow`: a digest that does not name the channel, or names the escrow for the collector | `check_deposit` |
| `channel-long-list`: a list of 17 receivers | `check_deposit_longList` |
| `channel-withdrawal-of-another`: a withdrawal from another payer's channel | `check_withdrawal` |
| `channel-any-call`, `channel-call-with-more`: another function, or bytes after the arguments | `check_otherCalls` |
| `channel-voucher-of-any-amount`, `channel-first-entry-alone`: the hash without the amount asked about, or the first deposit read for each | `check_voucher` |
| `channel-voucher-amount-cut`, `channel-uneven-entries`, `channel-many-entries`: an amount past 128 bits, entries that are cut, more than 16 | `check_voucher_form` |
| `channel-used-deposit`, `channel-call-untouched`: a deposit brought in and said to be untouched, or a call | `check_untouched` |
| `channel-config-no-life`, `channel-config-short-delay`, `channel-config-long-delay`, `channel-config-receiver-zero`, `channel-config-receiver-twice` | `check_config` |
| `channel-config-no-receiver`, `channel-config-many-receivers` | `check_config_length` |

**A third theorem for Kontrol**, for the deposits' harness alone: `WORD-DECREASE` of `contracts/test/P256Lemmas.k`. A word less a constant that is no larger than it is the difference of the two, and a number of so many bytes less something not negative stays below the number's own bound. Kontrol has no rule for either. A deposit can be taken from the owner's life before its end until the second before it, and the decoder answers both times in 48 bits. Without the rules, "this time does not fit 48 bits" stays open beside an end that does fit: `check_deposit` fails at the later time, and with the first rule alone at the earlier one, on paths no execution takes [V 2026-12-30].

The harness follows the compiled code in two places for the same reason. It asks for a word's width by cutting the word and comparing, as the decoder does. And it takes the digest over the end cut to 48 bits as well as over the whole word: the decoder's code hashes the one or the other by the branch it took, and where a deposit passes they are one number.

**What they do not prove.**
- **The real neighbours.** That `AgentPolicy` answers so of what it charged, and Kernel of what is installed, that the escrow pays what a voucher says and the token takes what an authorization says: `contracts/test/X402Channel.t.sol` runs the real policy and Kernel, and its deployed-code test the escrow's own code from Base Sepolia.
- **How much a seller may take in all.** The escrow keeps the running total and pays the difference. The proofs hold that a voucher never exceeds the deposits it rests on.
- **The precompile and P-256**, as for the modules above: an answer of 1 from the precompile means a valid signature.
- **Other counts.** A voucher on none, on one and on three deposits, a list of two receivers that can be any, two entries read; the bounds at 16 and 17 are run, not every count between.
