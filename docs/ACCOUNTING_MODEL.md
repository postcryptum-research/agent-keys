# The mandate's accounting: a model in Lean

## 1. What it is, and what it is not

[`ACCOUNTING_SPEC.md`](ACCOUNTING_SPEC.md) states the accounting of a mandate
as transitions: the limits an owner installs, the counters the policy keeps,
and what moves each counter. The contract's tests hold those rules over the
inputs they try, and the proofs under Halmos and Kontrol hold a few of them
for every amount over one or two operations
([`FUZZING.md`](FUZZING.md), "Beyond fuzzing: a proof of the budget"). Neither
reaches a statement about every history: that no sequence of operations,
reclaims, turns of a period and rotations, of any length, takes a count past
its budget or gives one registration two refunds. Such a statement needs an
induction over the history, and a proof assistant checks one.

`verification/accounting/` is that induction, in Lean 4. It holds the
specification's sections 2 to 6, with the corrections of its section 10.2,
as a state machine, and proves the eight properties of its section 5 for
every finite history, with the widths of the contract's storage beside them.
It was written from the specification and not from the Solidity sources, so
that an omission in the code is not copied into the model.

Every theorem here is about the model. None is about the contract's
bytecode: section 7 says what ties the two and what does not.

## 2. Running it

```sh
cd verification/accounting && ./check.sh
```

The script needs the `bin` folder of the Lean release that `lean-toolchain`
names (4.37.1) on the `PATH`. The model has no dependency beyond Lean's own
library: `lake-manifest.json` lists none. CI runs the same script on every
pull request that touches `verification/` (`.github/workflows/lean.yml`),
after it downloads the release's Linux archive and holds it to the SHA-256
the release gives.

`check.sh` runs six checks in order, and stops at the first that fails:

| # | Check | What it refuses |
|---|---|---|
| 1 | the sources are searched for `sorry`, `admit`, `native_decide`, `axiom`, `unsafe`, `implemented_by`, `extern`, `partial` | a proof left open, or one that rests on compiled code or on a new axiom |
| 2 | `lake build`, after the build folder is removed | a proof that does not check |
| 3 | `#print axioms` for every theorem (`Axioms.lean`), and every theorem the sources state is in that list | a theorem that rests on anything but `propext`, `Classical.choice` and `Quot.sound` |
| 4 | `leanchecker` replays each compiled module through the kernel | a compiled file that holds what the kernel did not accept |
| 5 | `leanexport` writes the model's declarations with all of Lean's own that they rest on, and `nanoda_bin` checks them: a type checker written apart from Lean's kernel, in another language, which the release ships | a proof that only Lean's own kernel accepts; an axiom beyond the three is not admitted, so a proof that used one does not check |
| 6 | `mutations.py`: each of 21 rules of the model broken alone (section 6) | a proof that passes whatever the rule says |

`[V]` Run on 2026-12-26 (UTC) on a Linux x86-64 machine with Lean 4.37.1
(commit `6be762c4573d467cf3159beda61a8e74cc269a36`): the build completes; 102
theorems, each on the three axioms or on none; 7 modules replayed;
`nanoda_bin` 0.4.31 "Checked 63144 declarations with no typechecker errors";
21 of 21 mutations caught; 53 seconds in all. Checks 1, 3 and 5 were each
seen to refuse: a `sorry` put into a proof stops check 1; with check 1
weakened it stops check 3 (one theorem fewer on the standard axioms than
were asked); with
checks 1 and 3 both weakened, check 5 refuses the declaration that "depends
on sorryAx". A theorem taken out of `Axioms.lean` stops check 3 by name.

## 3. The model

| File | Lines | What it holds |
|---|---|---|
| `Accounting/Model.lean` | 337 | the state, the inputs, the guards, the effects and the transition function `step`; everything a theorem speaks of is defined here |
| `Accounting/Accepted.lean` | 99 | the transitions again as a relation, `Accepted s a s'`, proven to agree with `step` (`step_eq_some`); P3 |
| `Accounting/Bounds.lean` | 146 | P1 and P2 |
| `Accounting/Records.lean` | 488 | what every open registration is backed by; P4 and P6 |
| `Accounting/History.lean` | 641 | P5, P7 and P8, over whole histories; a budget over a window and a turn |
| `Accounting/Widths.lean` | 208 | the widths (section 5) |
| `Accounting/Witness.lean` | 104 | concrete histories, run by the kernel (section 6) |

To review the model is to read `Model.lean` and the statements of the
theorems of section 4. A proof need not be read: the checks of section 2
accept it or do not.

`step : State → Action → Option State` is a function that runs: it answers
the next state, or `none` for a refusal. The guards are predicates of their
own (`ChargeOk`, `AssetOk`, `RegOk`, `WindowOk`, `ReclaimOk`, `CarryOk`,
`Config.WF`), and the relation `Accepted` states each transition without
the function.

| Specification | In the model |
|---|---|
| 2, the state | `State`: `installed`, `epoch`, the configuration `cfg`, the native count and marker `native`, `totalSpentN`, `count a` and `totalSpent a` for each asset, the records `regs` |
| 2, the configuration and its ranges | `Config`, `Limit`, `Face`; `Config.WF` |
| 3, an operation | `Op`: the window it names, its value, the gas the account pays, the amounts it moves (`legs`), its registrations (`regs`), and one flag, `allowed`, for every rule outside the accounting |
| 4.1, charge | `ChargeOk`, `AssetOk`; `applyCharge` |
| 4.2, the turn of a period | `Config.mark` and `Count.cur`: a count is read as 0 by a window other than its marker's; the marker is the window's index plus one, 0 for none (D6) |
| 4.3, registration | `RegOk` (with D2), and in `ChargeOk` that no digest is twice among an operation's registrations (`Nodup`, D7): the model takes them together, where the contract reads them one after another; `mkRegs` |
| 4.4, reclaim | `ReclaimOk` (with D1); `applyReclaim` |
| 4.5, settle and cancel | the input `used` of a reclaim: the token's word on the nonce |
| 4.6, an order or a priced call | an amount among the operation's `legs`; an order's own end is not modelled |
| 4.7, install | `Config.WF`; `fresh` |
| 4.8, carry | `CarryOk` (with D5); `applyCarry`; the predecessor's answer is an input, the state `p`, and may be any state |
| 4.9, rotation | `uninstall`, then `install` or `carry` |
| 4.10, revoke | `uninstall` |

Three things come from outside and are inputs of an action, so that no
theorem assumes more of them than it says. The time `now` is in each charge
and each reclaim, and no order between two times is assumed: the theorems
hold for any sequence of them. The token's word `used` is in each reclaim.
The predecessor's answer `p` is in each carry.

Left out, as the specification leaves them out: the venue decoders, the
allow-list and the payee lists, signatures, the ceiling on the gas price. A
paymaster's bill is one more amount of its token among the `legs`; its
rounding is not modelled. Two mandates of one account are two machines.

## 4. What is proven

A state is reachable when some history of actions leads to it from an id
before its first install (`Reachable`). A history is a list of actions of
any length; a refused action leaves the state as it was and the history
goes on.

| Property | Theorem | In words |
|---|---|---|
| P1 | `period_counts_within_budget` | in every reachable state the native count is within `budgetN` and each asset's count within its budget |
| P2 | `totals_within_limit` | in every reachable state the native total is within `totalN` and each asset's total within its limit; a total that is not kept stays 0 |
| P3 | `refused_changes_nothing`, `step_eq_some` | a transition is refused exactly where no rule accepts it, and the state is then what it was |
| P4 | `reclaim_exact`, with `reachable_backed` | an accepted reclaim in a reachable state lowers the token's count by exactly the recorded value where the count's marker is the record's window, the token's total by that value where it has one, the native count and the native total by that value times the face's scale under the same two conditions, and changes nothing else but the record, which it deletes. Each is stated as "after, plus the refund, is before", so no `min` of 4.4 binds and the refusal of D1 never comes |
| P5 | `refunds_le_registrations`, `no_refund_without_registration` | over any history the accepted reclaims of a digest, plus one if its record is open at the end, are at most its accepted registrations, plus one if a record was open at the start. From an id's first state: never more refunds than registrations |
| P6 | `reclaim_leaves_other_windows` | an accepted reclaim leaves every count, the native one too, as any window other than the record's sees it |
| P7 | `total_conserved`, `totalN_conserved` | over a history without an install, a total is what it was, plus what the accepted operations charged, less what the accepted reclaims gave back |
| P7 | `count_conserved`, `native_conserved` | over a history that stays in one window, a count as that window sees it is what it was, plus the charges, less the refunds of registrations charged in that window and reclaimed while the marker is still that window |
| P7 | `turn_drops_the_count`, `turn_drops_the_native_count` | an operation that names another window than a count's marker starts that count from its own amount; an asset it does not charge keeps its count and marker |
| P7 | `carry_raises_no_count`, `no_reclaim_after_install` | a carry starts each count and total at or below what the predecessor answered; after an install, plain or carrying, no reclaim is accepted until a new registration |
| a budget over a window and over a turn | `window_spends_one_budget`, `two_windows_two_budgets`, and `window_spends_one_native_budget`, `two_windows_two_native_budgets` for the native side | over a history that stays in one window, from any reachable state, what the accepted operations charge of an asset is at most its budget and what that window's reclaims gave back; over one window and then another, at most two budgets and those refunds. It is the sentence of 4.2: across a boundary up to two budgets can be spent in a short time, and no more |
| P8 | `charge_native_exact`, `faceAmount_some` | an accepted operation adds to the native count exactly its value, its gas and what it moves of the face times `10^(18 - decimals)`, and the value with that scaled amount is within `capN` |
| P8 | `reclaim_exact`, `totalN_conserved` | a refund at the face takes exactly the recorded value times the scale off again; the native total is the scaled charges less the scaled refunds, with the values and the gas |

P4 is the one that needed an invariant found for it. `Backed` says what
every open record is backed by: each count holds at least the open
registrations charged in the window it counts for, each total at least all
the open ones, on the token's side and, scaled, on the native side; one
record for a digest; and a record's window is never later than its token's
marker, which is never later than the native one. `backed_step` proves that
every accepted transition keeps it. The guard of 4.1 that refuses a window
before the native marker is what keeps it: without that guard a count could
leave a window and come back to it without the registrations it still owes
a refund to (the mutation `earlier-window-accepted`).

## 5. Machine widths

The model counts in natural numbers, which never overflow. The contract
stores counts and totals in 128 bits, markers and times in 48, a record's
value in 128, and forms every sum and product in 256 bits with checked
arithmetic, so that one that does not fit reverts
`[V ACCOUNTING_SPEC.md, 10.1, Q8]`. The two agree wherever the model accepts
if nothing the model stores leaves its width and nothing an accepted
transition forms reaches 2^256. `Widths.lean` proves both:

| Theorem | In words |
|---|---|
| `stored_values_fit` | after any history, each count and total is below 2^128, each marker below 2^48, and each record's value below 2^128 with its end and its window below 2^48 |
| `charge_fits` | in an accepted operation the value, the gas, the face's scaled amount, their sum, and what it moves of each asset are below 2^128 |
| `refund_fits` | the product a reclaim forms, a record's value times the scale, is below 2^256 |
| `window_fits`, `carry_fits` | the products that place a window, of an operation or of a carried count, are below 2^256 |
| `mark_lt` | a marker fits 48 bits because a window of one second is refused (D4): under a period, an accepted window is longer than a second, so the period is at least two seconds and the index of the window at most half of 2^48 |

`stored_values_fit` has one assumption, `Action.answersInForm`: the markers
a predecessor answers at a carry are below 2^48. The contract refuses an
answer out of its widths
`[V contracts/test/CarryOver.t.sol, test_refusesWordsOutOfTheirWidths]`.
That the contract keeps each value in the width named is the
specification's reading of the sources, and no theorem of the model.

## 6. Witnesses and mutations

A proof of "every accepted operation keeps the budget" is true, and says
nothing, of a model in which no operation is ever accepted. Two checks hold
that off.

**Witnesses.** `Witness.lean` runs concrete histories through `step`, and
the kernel evaluates each (`decide`). A mandate with a period of an hour,
USDC as the native face at six decimals, totals and x402 is installed; an
operation with a transfer and a registration is accepted and charges
exactly what the tables of 4.11 say; its reclaim is accepted and returns
every counter; a reclaim in a later window returns to the totals alone; a
rotation that carries keeps the counts and loses the record. Each
assumption of a theorem is reached there, and on the contract by a test:

| What a theorem assumes | Reached in the model | Reached on the contract |
|---|---|---|
| a configuration in its ranges, with a face and totals | `cfg.WF` | `Totals.t.sol`, `test_theNativeFacesChargesCountAgainstTheNativeTotal` |
| an accepted operation that registers at the face | `registered` | `NativeFaceCoverage.t.sol`, `test_face_anX402Payment` |
| an accepted reclaim: the same installation, past `validBefore`, the nonce not used | `reclaimed` | `Totals.t.sol`, `test_aReclaimAtTheFaceReturnsTheNativeBudgetAndItsTotal` |
| a reclaim refused: a second one, one before `validBefore`, one of a used nonce | the three refusals after `reclaimed` | `PolicyParts.t.sol`, `test_parts_aReclaimRunsInTheRecordsThroughTheFallback`; `AgentPermission.t.sol`, `test_x402_settledCannotBeReclaimed` |
| a second registration of an open digest refused | the example after `overCap` | `AgentPermission.t.sol`, `test_x402_sameAuthorizationRegistersOnce` |
| an accepted carry, and a registration open at it | `rotated` | `CarryOver.t.sol`, `test_carriesTheCountsOnTheSamePolicyAndId`; `Totals.t.sol`, `test_aReclaimAfterARotationIntoATotal` |
| a period of one second installs and refuses every operation | `everySecond` | `Totals.t.sol`, `test_aWindowOfOneSecondIsRefused` |

**Mutations.** `mutations.py` changes one rule of `Model.lean` in a scratch
copy and builds the copy. A mutation counts where the build fails inside
the declaration named, in a file other than the model's: the rule is what
that proof rests on. The model without a change is built first and has to
pass.

| Mutation | The rule, broken | Property | The build fails in |
|---|---|---|---|
| `budget-off-by-one` | an asset's budget of a period admits one unit more | P1 | `bounded_charge` |
| `native-budget-off-by-one` | the native budget admits one wei more | P1 | `bounded_charge` |
| `carried-count-not-cut` | a carried count is not cut to the new budget | P1 | `bounded_carry` |
| `total-off-by-one` | an asset's total admits one unit more | P2 | `bounded_charge` |
| `native-total-off-by-one` | the native total admits one wei more | P2 | `bounded_charge` |
| `carried-total-not-cut` | a carried total is not cut to the new total | P2 | `bounded_carry` |
| `refused-moves-the-epoch` | a refused transition raises the epoch | P3 | `refused_changes_nothing` |
| `refund-not-scaled` | a reclaim gives the native side the value without the face's scale | P4 | `reclaim_exact` |
| `earlier-window-accepted` | an operation may name a window before the native marker | P4 | `backed_charge` |
| `record-kept-at-reclaim` | a reclaim leaves its record | P5 | `backed_reclaim` |
| `open-digest-registered-again` | a digest registers while its record is open | P5 | `backed_charge` |
| `earlier-window-refunded` | a reclaim lowers the token's count whatever window it counts for | P6 | `reclaim_count` |
| `earlier-window-refunded-native` | the same for the native count | P6 | `reclaim_native` |
| `registration-not-in-total` | a registration is not charged to its token's total | P7 | `backed_charge` |
| `records-survive-install` | an install keeps the records | P7 | `backed_step` |
| `face-charged-without-scale` | the face's amount is charged to the native side without its scale | P8 | `metered_scale_le` |
| `one-second-window` | a window of one second is accepted | widths | `mark_lt` |
| `record-value-over-its-width` | a registration of 2^128 units is accepted | widths | `marksFit_step` |
| `cap-off-by-one` | an asset's cap of one operation admits one unit more | widths | `charge_fits` |
| `reclaim-before-its-time` | a reclaim before `validBefore` is accepted | a witness | an example of `Witness.lean` |
| `reclaim-of-a-used-nonce` | a reclaim of a used nonce is accepted | a witness | an example of `Witness.lean` |

The last two fail no theorem, and that is a limit of the model worth
knowing: it holds the policy's counters and not the token's balances, so
it cannot say that the refund of a payment that settled is a loss. Those
two guards are held by a witness here, and on the contract by its tests.

## 7. What the proofs rest on

- **The checker.** Lean's kernel at 4.37.1 accepts each proof, and a second
  type checker written apart from it accepts the same declarations (check 5
  of section 2). A fault would have to be in both.
- **The axioms.** `propext`, `Classical.choice` and `Quot.sound`, the three
  of Lean's own library, and no other (check 3).
- **The statements.** A proof shows that a statement follows from the
  definitions; whether the definitions say what the mandate means is read,
  not proven. That reading is `Model.lean` against sections 2 to 6 and 10.2
  of the specification, and the theorems' statements against its section 5.
  It is the work of a reviewer who did not write the proofs.
- **The model and the contract.** The model has no semantics of the EVM or
  of Yul in it and no theorem connects it to the compiled code. Three things
  tie the two, and none is a proof. The specification was held against the
  sources of master `82956b218998a998c7445ec28d75f673c88ee951` by reading
  `[V ACCOUNTING_SPEC.md, 10]`. The contract's tests reach what the theorems
  assume (section 6), and the proofs under Halmos and Kontrol hold some of
  the same rules on the contract itself for every amount
  `[V FUZZING.md, "Beyond fuzzing: a proof of the budget"]`; the table below
  says which rule of the model each of twelve holds there, and the lines
  after it what the file's other five hold. A replay of the same
  histories through the model and through the contract is not built
  (section 8).
- **The token.** A reclaim takes the token's word on the nonce as an input,
  and the theorems hold whatever it answers. That the word is true, and that
  a nonce once used stays used, is assumption 3 of the specification and
  outside the model.
- **Time.** Each operation and each reclaim carries its own time, and the
  theorems hold for any times in any order. That an operation is included
  only in the window it names is the EntryPoint's part
  `[V ACCOUNTING_SPEC.md, 7, assumption 1]`; in the model it is the guard
  `WindowOk`.
- **The predecessor.** A carry takes any state as the predecessor's answer.
  P1, P2 and P7 hold whatever it answers; the widths need its markers in
  form (section 5).
- **Arithmetic.** Natural numbers, with `Widths.lean` for the contract's
  widths (section 5).

| Proof on the contract (`contracts/test/BudgetProof.t.sol`) | The rule of the model it holds on the contract |
|---|---|
| `check_tokenTransfer_oneOp`, `check_nativeTransfer_oneOp` | one charge: the cap and the budget of `AssetOk` and `ChargeOk`, and the count after it as `applyCharge` writes it; a refused one books nothing (P3) |
| `check_tokenTransfer_twoOps`, `check_nativeTransfer_twoOps` | two charges in one window: the count is the sum of the accepted ones (`count_conserved` and `native_conserved`, at two steps) and stays within the budget (P1) |
| `check_tokenBatch_twoLegs`, `check_nativeBatch_twoLegs` | `Op.metered`: the amounts of one operation are summed before the cap is held |
| `check_carried_token`, `check_carried_native` | `applyCarry`: a count starts from the predecessor's answer, cut to the budget |
| `check_total_token_twoPeriods`, `check_total_native_twoPeriods` | a total across a turn: `applyCharge` on the totals, and the count that starts afresh (`turn_drops_the_count`) |
| `check_total_carried_token`, `check_total_carried_native` | `applyCarry` on the totals |

The file's five other proofs hold rules the model leaves out, under its one
flag `allowed` or after validation: `check_safe_innerValue` and
`check_safe_multiSend_twoLegs` the value a Safe's transaction sends,
`check_allowance_mustBeWithdrawn` that no allowance of the agent's outlives
its operation, `check_faithful_single` and `check_faithful_batch` that the
account executes what was booked.

The rules of a reclaim (`ReclaimOk`, `applyReclaim`) have no proof of that
kind on master: on the contract they are held by the tests of section 6.

## 8. What is not done

- **A replay against the contract.** The model runs (`step` is a function),
  and the same histories put through it and through the untouched contract
  in Foundry would show where the two part. It is the next piece of #568.
- **A proof about the compiled code.** A refinement from the bytecode to a
  transition of the model, and with it the EVM's semantics in the trusted
  base, is a later and separate piece of #568, for code that no longer
  changes.
- **A carry only refuses more.** The specification says that whatever a
  predecessor answers, the new installation accepts nothing the same
  mandate installed plainly would refuse (4.8). The model proves that a
  carry raises no count above the answer and cuts each to its limit
  (`carry_raises_no_count`, P1, P2), and not that sentence itself, which
  compares two histories. On the contract a fuzz test holds it
  `[V contracts/test/CarryOver.t.sol, testFuzz_aCarryNeverAcceptsWhatAPlainInstallRefuses]`.
- **No marker ahead of the clock.** The invariant the specification's D3
  names is not stated in the model: it needs times that do not run
  backwards, and at a carry it rests on the predecessor's word alone. No
  theorem here uses it.
- **Outside the accounting.** An order's own end, the rounding of a
  paymaster's bill, the ceiling on the gas price, and everything the flag
  `allowed` stands for.
