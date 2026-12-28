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
as a state machine, and proves the nine properties of its section 5 for
every finite history, with the widths of the contract's storage beside them.
The ninth is of the transition the contract gained last, a venue's refund
(the specification's 4.12; #674 and #673): its rules were stated on the
issue, written into the code of #728 and proven here. Two statements more
are proven that no single history shows: that a carry only refuses more
(4.8) and that no marker is ahead of the clock (D3).
It was written from the specification and not from the Solidity sources, so
that an omission in the code is not copied into the model.

Every theorem here is about the model. None is about the contract's
bytecode: section 7 puts the same histories through the model and through
the contract, and section 8 says what ties the two and what does not.

## 2. Running it

```sh
cd verification/accounting && ./check.sh
```

The script needs the `bin` folder of the Lean release that `lean-toolchain`
names (4.37.1) on the `PATH`. The model has no dependency beyond Lean's own
library: `lake-manifest.json` lists none. CI runs the same script on every
pull request that touches `verification/` or the histories of section 7
(`.github/workflows/lean.yml`), after it downloads the release's Linux
archive and holds it to the SHA-256 the release gives.

`check.sh` runs seven checks in order, and stops at the first that fails:

| # | Check | What it refuses |
|---|---|---|
| 1 | the sources are searched for `sorry`, `admit`, `native_decide`, `axiom`, `unsafe`, `implemented_by`, `extern`, `partial`, and `Model.lean` for a subtraction beyond the thirteen that section 5 accounts for | a proof left open, or one that rests on compiled code or on a new axiom; a subtraction that stops at zero where the contract's reverts and nobody looked |
| 2 | `lake build`, after the build folder is removed | a proof that does not check |
| 3 | `#print axioms` for every theorem (`Axioms.lean`), and every theorem the sources state is in that list | a theorem that rests on anything but `propext`, `Classical.choice` and `Quot.sound` |
| 4 | `leanchecker` replays each compiled module through the kernel | a compiled file that holds what the kernel did not accept |
| 5 | `leanexport` writes the model's declarations with all of Lean's own that they rest on, and `nanoda_bin` checks them: a type checker written apart from Lean's kernel, in another language, which the release ships | a proof that only Lean's own kernel accepts; an axiom beyond the three is not admitted, so a proof that used one does not check |
| 6 | `lake exe corpus` is compared with `contracts/test/vectors/accounting-histories.txt` (section 7) | histories on the contract's side that are not the model's own, or carry answers the model no longer gives |
| 7 | `mutations.py`: each of 40 rules of the model broken alone (section 6) | a proof that passes whatever the rule says |

`[V]` Run on 2026-12-26 (UTC) on a Linux x86-64 machine with Lean 4.37.1
(commit `6be762c4573d467cf3159beda61a8e74cc269a36`): the build completes; 103
theorems, each on the three axioms or on none; 7 modules replayed;
`nanoda_bin` 0.4.31 "Checked 63152 declarations with no typechecker errors";
the 68 histories as the model prints them; 24 of 24 mutations caught; 57
seconds in all. Checks 1, 3, 5 and 6 were each seen to refuse: a `sorry` put
into a proof stops check 1; with check 1 weakened it stops check 3 (one
theorem fewer on the standard axioms than were asked); with
checks 1 and 3 both weakened, check 5 refuses the declaration that "depends
on sorryAx". A theorem taken out of `Axioms.lean` stops check 3 by name, and
one digit changed in the file of histories stops check 6 at that line. A
subtraction added to a definition of `Model.lean` stops check 1: "Model.lean
subtracts in 8 lines".

`[V]` Run again on 2026-12-27 (UTC), on the same machine and release, with
the venue's refund of section 4.12 in the model and the two theorems of
section 4 that compare histories or speak of the clock: the build
completes; 204 theorems, each on the three axioms or on none; 10 modules
replayed; `nanoda_bin` "Checked 63590 declarations with no typechecker
errors"; the 68 histories unchanged; 39 of 39 mutations caught; 2 minutes 27 seconds in
all, under a memory limit of 6 GB.

`[V]` Run again on 2026-12-28 (UTC), on the same machine and release, with
the payments into a venue and its refunds in the histories and the guard
of D9 in the model: the build completes; 204 theorems, each on the three
axioms or on none; 10 modules replayed; `nanoda_bin` "Checked 63590
declarations with no typechecker errors"; the 82 histories as the model
prints them; 40 of 40 mutations caught; 2 minutes 32 seconds in all, under
the same limit.

## 3. The model

| File | Lines | What it holds |
|---|---|---|
| `Accounting/Model.lean` | 463 | the state, the inputs, the guards, the effects and the transition function `step`; everything a theorem speaks of is defined here |
| `Accounting/Accepted.lean` | 110 | the transitions again as a relation, `Accepted s a s'`, proven to agree with `step` (`step_eq_some`); P3 |
| `Accounting/Bounds.lean` | 170 | P1 and P2 |
| `Accounting/Funds.lean` | 485 | the records of what a venue was paid, under the payments of an operation: what the records of a token and a window sum to, that a payment keeps each record's form and its keys distinct; lemmas, no property of its own |
| `Accounting/Records.lean` | 851 | what every open registration and every venue record is backed by; P4 and P6, and P9's exactness |
| `Accounting/History.lean` | 892 | P5, P7 and P8, over whole histories, with the refunds of P9 beside the reclaims; a budget over a window and a turn |
| `Accounting/Carry.lean` | 327 | a carry only refuses more (4.8): a simulation, `Dom`, between a plain install and a carry of the same mandate, and the sentence itself over any history |
| `Accounting/Clock.lean` | 129 | no marker ahead of the clock (D3), along histories with the time of each step |
| `Accounting/Widths.lean` | 272 | the widths, and subtraction (section 5) |
| `Accounting/Witness.lean` | 255 | concrete histories, run by the kernel (section 6) |
| `Corpus.lean` | 559 | the histories of the replay, printed with the answer `step` gives after each step (section 7); a program, and no theorem rests on it |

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
| 2, the state | `State`: `installed`, `epoch`, the configuration `cfg`, the native count and marker `native`, `totalSpentN`, `count a` and `totalSpent a` for each asset, the records `regs`, and the records `recs` of what a venue was paid (`paid[p]`, 4.12), keyed by the venue's call and the token |
| 2, the configuration and its ranges | `Config`, `Limit`, `Face`; `Config.WF` |
| 3, an operation | `Op`: the window it names, its value, the gas the account pays, the amounts it moves (`legs`), its registrations (`regs`), what its venue calls take from its own approval (`funds`, 4.12), and one flag, `allowed`, for every rule outside the accounting |
| 4.1, charge | `ChargeOk`, `AssetOk`, and `WindowOk` for the window named (with D4 and D8); `applyCharge` |
| 4.2, the turn of a period | `Config.mark` and `Count.cur`: a count is read as 0 by a window other than its marker's; the marker is the window's index plus one, 0 for none (D6) |
| 4.3, registration | `RegOk` (with D2), and in `ChargeOk` that no digest is twice among an operation's registrations (`Nodup`, D7): the model takes them together, where the contract reads them one after another; `mkRegs` |
| 4.4, reclaim | `ReclaimOk` (with D1); `applyReclaim` |
| 4.5, settle and cancel | the input `used` of a reclaim: the token's word on the nonce |
| 4.6, an order or a priced call | an amount among the operation's `legs`; an order's own end is not modelled |
| 4.7, install | `Config.WF`; `fresh` |
| 4.8, carry | `CarryOk` (with D5 and D8); `applyCarry`; the predecessor's answer is an input, the state `p`, and may be any state |
| 4.9, rotation | `uninstall`, then `install` or `carry` |
| 4.10, revoke | `uninstall` |
| 4.12, the record | `FundsOk` in `ChargeOk`: the payments of an operation, each of something (D9), checked one after the other, each against the records the ones before it leave, so that two under one key add up as the contract books them; `fundRecs` writes `paid[p]` with the charge |
| 4.12, venue-reclaim | `RetOk`: a mandate stands and `min(x, sum) > 0` (`NothingPaid`, `NothingCameBack`); `applyRet`; the growth `x` of the account's balance is an input; the venue's own guards (named, pinned, not paused, one refund at a time) are outside the accounting |

Four things come from outside and are inputs of an action, so that no
theorem assumes more of them than it says. The time `now` is in each charge
and each reclaim, and no order between two times is assumed: the theorems
hold for any sequence of them, but for the one of D3 (section 4), which
says what it asks of the times. The token's word `used` is in each reclaim.
The predecessor's answer `p` is in each carry. The growth `x` of the
account's balance is in each venue-reclaim, and may be any number: the
record caps what comes back.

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
| P3, after a revoke | `frozen_without_installation` | with no installation no charge, reclaim, venue-reclaim or uninstall is accepted: the ended installation's counts, totals and records are moved by no transition until the next install (4.10) |
| P9 | `ret_exact`, with `reachable_backed` | an accepted venue-reclaim in a reachable state lowers the token's count by exactly `q = min(v, part)` where the count's marker is the record's period, the token's total by exactly `v = min(x, sum)` where it has one, the native count and total by those times the scale under the same conditions, and changes no other counter; the record keeps `sum - v` and `part - q` |
| P9 | `returns_le_fundings` | over any history the accepted refunds under a key are at most its accepted payments plus what its record held at the start |
| P9 | `ret_leaves_other_windows`, `no_return_after_install` | an accepted venue-reclaim leaves every count as any window other than the record's period sees it; after an install no refund is accepted until a new payment |
| P7 with P9 | `total_conserved`, `totalN_conserved`, `count_conserved`, `native_conserved` | the conservation theorems carry the venue's refunds beside the reclaims: less what both gave back |
| 4.8 | `carry_only_refuses_more`, by `dom_step` | whatever the predecessor answers, a history the installation that carries from it accepts is accepted by the same mandate installed plainly, and along it the plain installation's counters stay at or below the carrying one's |
| D3 | `no_marker_ahead_of_the_clock`, by `clock_step` | along a history with the time of each step, whose times do not run backwards and whose carries under the same period, the one that carries the markers, take a predecessor whose markers are within the clock, no marker, the native one or an asset's, names a window after the one the clock is in |

P4 is the one that needed an invariant found for it, and P9 rides on the
same one. `Backed` says what every open record is backed by: each count
holds at least the open registrations charged in the window it counts for,
plus the parts of the venue records whose period is that window; each total
at least all the open ones plus the venue records' sums, on the token's side
and, scaled, on the native side; one record for a digest and one for a key;
a venue record's part is at most its sum and its token is the one its key
names; and a record's window is never later than its token's marker, which
is never later than the native one. `backed_step` proves that
every accepted transition keeps it. The guard of 4.1 that refuses a window
before the native marker is what keeps it: without that guard a count could
leave a window and come back to it without the registrations it still owes
a refund to (the mutation `earlier-window-accepted`).

The two last rows compare histories or speak of the clock, which no other
theorem does. `Dom s₂ s₁` holds `s₂` at least as permissive as `s₁`: the
same installation, configuration and records, every counter at or below,
and `Backed s₂`, because the guard D1 of a reclaim is the one guard that
asks a counter to be large enough; the lower state holds the refund too,
since the refund is backed by its own record. `dom_step` is the
simulation: what `s₁` accepts, `s₂` accepts, and the results stay in the
order; a plain install is below every carry of the same mandate
(`dom_fresh_carry`), and the sentence of 4.8 follows over any history.
`Clock s t` says that no marker names a window after the one `t` is in.
It has what the specification's D3 says it needs: the time of each step,
and times that do not run backwards along the history (`Timed`); and at a
carry under the predecessor's period, the one that carries the markers, a
predecessor whose markers are within the clock under the new
configuration (`Action.answersWithin`), which the policy cannot check
against a clock it may not read. Under another period a carry takes no
marker and is asked nothing. The install starts every marker from none;
an accepted operation writes the window its time is in (`mark_of_window`,
by `WindowOk`); a reclaim and a venue-reclaim keep the markers; a carry
takes the predecessor's. Two rotations hold the hypothesis to this
(section 6): a history that begins with a carry, whose time is then the
first of the history, and a carry to another period.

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
| `stored_values_fit` | after any history, each count and total is below 2^128, each marker below 2^48, each registration's value below 2^128 with its end and its window below 2^48, and each venue record's sum and part below 2^128 with its period below 2^48 |
| `charge_fits` | in an accepted operation the value, the gas, the face's scaled amount, their sum, and what it moves of each asset are below 2^128 |
| `refund_fits` | the product a reclaim forms, a record's value times the scale, is below 2^256 |
| `ret_fits` | the two products a venue-reclaim forms, what comes back and the part of it times the scale, are below 2^256 |
| `window_fits`, `carry_fits` | the products that place a window, of an operation or of a carried count, are below 2^256 |
| `mark_lt` | a marker fits 48 bits because a window of one second is refused (D4): under a period, an accepted window is longer than a second, so the period is at least two seconds and the index of the window at most half of 2^48. The proof does not use the guard on a window's last second (D8), which gives the same bound on the contract |

`stored_values_fit` has one assumption, `Action.answersInForm`: the markers
a predecessor answers at a carry are below 2^48. The contract refuses an
answer out of its widths
`[V contracts/test/CarryOver.t.sol, test_refusesWordsOutOfTheirWidths]`.
That the contract keeps each value in the width named is the
specification's reading of the sources, and no theorem of the model.

**Below zero.** The model's numbers do not go below zero either, and here
Lean does not refuse: a subtraction of more than there is gives 0, where the
contract's checked arithmetic reverts. A subtraction in the model's
definitions is therefore a place where the two can part with every proof
still passing, each of them true of a model that is no longer the contract.
`Model.lean` subtracts in thirteen lines, and check 1 refuses a fourteenth
until it is accounted for here:

| The model | The contract | Why the model's does not stop at zero where the contract's would revert |
|---|---|---|
| `Face.scale`: `10 ^ (18 - decimals)` | `_installFace` refuses a face of more than 18 decimals (`InvalidConfig`) and stores `18 - decimals` | a mandate in form has `decimals ≤ 18` (`Config.FaceOk`), and `scale_exact` rests on it: `scale * 10 ^ decimals = 10 ^ 18` |
| `WindowOk`: a window's last second, `(w + 1) * period - 1` | `_enterPeriod`: `start + c.period - 1`, under a period | under a period the product is at least 1; without one the other arm of `WindowOk` decides |
| `CarryOk`: `(seen - 1) * period` | `_carryOver`: `before.seen != 0 && uint256(before.seen - 1) * c.period >= c.validUntil` | both stand under a marker that is not 0 |
| `applyReclaim`, the token's count: `spent - value` | `_refund`: `t.spent -= value`, checked | in a reachable state the count holds the value of every record charged in its window (`refund_held`), which is what `reclaim_exact` (P4) states: the count falls by exactly the value |
| `applyReclaim`, the token's total, the native count and the native total: each `x - min v x` | `_refund`: `held > v ? held - v : 0`, three times | the clamp is written out on both sides |
| `Rec.after`: `sum - back x` and `part - backPart x` (4.12) | `venueReclaim`: the record's sum less `v` and its part less `q` | `back x = min x sum` is at most `sum` and `backPart x = min (back x) part` at most `part` (`back_le_sum`, `backPart_le_part`): neither stops at zero, and the contract's `v` and `q` are the same minimums |
| `applyRet`, the token's count: `spent - backPart x` | `_giveBack`: the token's count by a checked subtraction | in a reachable state the count holds the part of every venue record of its window (`ret_held`), which is what `ret_exact` (P9) states |
| `applyRet`, the token's total, the native count and the native total: each `x - min v x` | `_giveBack`: the clamp, as at a reclaim | the clamp is written out on both sides |

`[V contracts/src/policy/PolicyInstall.sol, contracts/src/policy/PolicyRecords.sol, contracts/src/AgentPolicy.sol, the functions named]`

| Theorem | In words |
|---|---|
| `scale_exact` | one unit of the face of a mandate in form is exactly the wei its decimals say: `scale * 10 ^ decimals = 10 ^ 18`. `scaleOf_le`, the bound the widths use, holds whatever the decimals, so this is the theorem that rests on the 18 |

On the contract's side the replay installs a face of 19 decimals and sees it
refused (`refusedConfigs` of `Corpus.lean`, section 7).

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
rotation that carries keeps the counts and loses the record; the last hour
that 48-bit time holds whole takes an operation and the hour it cuts short
takes none (D8). For the venue's refund of 4.12: a payment at a venue is
charged and recorded; a refund in the period gives every counter back and
the record keeps the rest; more than the record holds returns the record's
sum and no more; a second payment in the next period adds to the sum and
starts the part, and a refund then gives the count back the part at most
and the total the whole; a refund after the period turned moves the totals
alone; a second token under the same call has a record of its own; two
payments under one key in one operation add up in one record; a refund
under an unknown key, one that brings nothing back, one of a record that
holds nothing, a payment in a token without a limit, a payment of nothing
(D9) and a refund after a rotation are refused. Two rotations the clock's
theorem (D3, section 4)
has to admit are run as well: a history that begins with a carry, whose
time is then the first of the history, and a carry to another period,
which takes no marker of the predecessor's; both are accepted, and both
are `Timed` at their times. Each assumption of a theorem is reached there,
and on the contract by a test:

| What a theorem assumes | Reached in the model | Reached on the contract |
|---|---|---|
| a configuration in its ranges, with a face and totals | `cfg.WF` | `Totals.t.sol`, `test_theNativeFacesChargesCountAgainstTheNativeTotal` |
| an accepted operation that registers at the face | `registered` | `NativeFaceCoverage.t.sol`, `test_face_anX402Payment` |
| an accepted reclaim: the same installation, past `validBefore`, the nonce not used | `reclaimed` | `Totals.t.sol`, `test_aReclaimAtTheFaceReturnsTheNativeBudgetAndItsTotal` |
| a reclaim refused: a second one, one before `validBefore`, one of a used nonce | the three refusals after `reclaimed` | `PolicyParts.t.sol`, `test_parts_aReclaimRunsInTheRecordsThroughTheFallback`; `AgentPermission.t.sol`, `test_x402_settledCannotBeReclaimed` |
| a second registration of an open digest refused | the example after `overCap` | `AgentPermission.t.sol`, `test_x402_sameAuthorizationRegistersOnce` |
| an accepted carry, and a registration open at it | `rotated` | `CarryOver.t.sol`, `test_carriesTheCountsOnTheSamePolicyAndId`; `Totals.t.sol`, `test_aReclaimAfterARotationIntoATotal` |
| a period of one second installs and refuses every operation | `everySecond` | `Totals.t.sol`, `test_aWindowOfOneSecondIsRefused` |
| a payment recorded at a charge, its refund in the period, one past the record, one after a turn, a second payment, a second token, and two payments under one key in one operation | `funded`, `returned`, `overReturned`, `fundedAgain`, `returnedLater`, `turnedThenReturned`, `twoTokens`, `fundedTwice` | `VenueReclaim.t.sol`, `test_reclaim_whatTheAccountReceived`, `test_reclaim_inParts`, `test_reclaim_inALaterPeriod`, `test_reclaim_paidInTwoPeriods`, `test_reclaim_thePartAlone`, `test_reclaim_inTheNativeFace`, `test_reclaim_paidTwiceInOneOperation` |
| a refund refused: of nothing, of a record that holds nothing, under a later installation | the refusals after `twoTokens` | `VenueReclaim.t.sol`, `test_reclaim_nothingCameBack`, `test_reclaim_whatWasNotPaid`, `test_reclaim_notUnderALaterInstallation` |
| a payment of nothing refused (D9) | the refusal after `twoTokens` with `funds := [⟨job, usdc, 0⟩]` | `AccountingReplay.t.sol`, the history "a payment of nothing" (section 7) |
| the clock's hypothesis (D3): a history that begins with a carry, and a carry to another period, each accepted and `Timed` | `rotatedFirst`, `rotatedToDays`, with `rotatedFirst_timed` and `rotatedToDays_timed` | `CarryOver.t.sol`, `test_carriesTheCountsOnTheSamePolicyAndId`, `test_anotherPeriodStartsAfresh` |
| a window whose last second is not before the last of 48-bit time refuses every operation, and a carry refuses its marker | `toTheEnd` | `AccountingReplay.t.sol`, the history "the end of 48-bit time" (section 7); `CarryOver.t.sol`, `test_refusesAWindowNoOperationCanReach` |

**Mutations.** `mutations.py` changes one rule of `Model.lean` in a scratch
copy and builds the copy. A mutation counts where the build fails in the
file, or files, it names, none the model's, and inside the declaration
named: the rule is what that proof rests on. The model without a change is
built first and has to pass.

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
| `records-survive-install` | an install keeps the registrations | P7 | `backed_step` |
| `venue-records-survive-install` | an install keeps the venue records | P7 | `backed_step` |
| `return-counted-in-any-period` | a venue-reclaim lowers the token's count whatever window it counts for | P9 | `ret_count` |
| `return-counted-in-any-period-native` | the same for the native count | P9 | `ret_native` |
| `return-not-scaled` | a venue-reclaim gives the native side what came back without the face's scale | P9 | `backed_ret`, `ret_exact` |
| `part-kept-at-a-return` | a venue-reclaim leaves the record's part | P9 | `backed_ret`, `partsAt_ret` |
| `sum-kept-at-a-return` | a venue-reclaim leaves the record's sum | P9 | `backed_ret`, `sumsAll_ret` |
| `funding-not-recorded` | a payment at a venue is charged and not recorded | P9 | `backed_charge`, `charge_recs` |
| `record-of-another-token-funded` | a payment is recorded under a key of another token | P9 | `fundsFit_of_ok`, `tokens_fundRecs` |
| `install-not-from-zero` | a plain install starts the native marker at 1, not at none | 4.8, D3 | `dom_fresh_carry`; also `clock_step`, `marksFit_step` |
| `window-after-the-clock` | an operation may name a window after the one its time is in | D3 | `mark_of_window`; also `window_fits`, `mark_lt` |
| `marker-without-a-period` | without a period a marker is the window named plus one, which nothing holds to the clock (D6) | D3 | `mark_of_window`; also `mark_lt` |
| `funded-sum-over-its-width` | a record's sum may reach 2^128 | widths | `fundsFit_of_ok` |
| `funded-sum-checked-before-the-operation` | each payment of an operation is checked against the records before the operation, so two under one key may pass the width together | the records | `fundsFit_of_ok` |
| `return-without-an-installation` | a venue-reclaim is accepted with no mandate | P3 | `frozen_without_installation` |
| `face-charged-without-scale` | the face's amount is charged to the native side without its scale | P8 | `metered_scale_le` |
| `face-of-any-decimals` | a face of more than 18 decimals is in form | widths | `scale_exact` |
| `one-second-window` | a window of one second is accepted | widths | `mark_lt` |
| `record-value-over-its-width` | a registration of 2^128 units is accepted | widths | `marksFit_step` |
| `cap-off-by-one` | an asset's cap of one operation admits one unit more | widths | `charge_fits` |
| `reclaim-before-its-time` | a reclaim before `validBefore` is accepted | a witness | an example of `Witness.lean` |
| `reclaim-of-a-used-nonce` | a reclaim of a used nonce is accepted | a witness | an example of `Witness.lean` |
| `last-window-accepted` | an operation is accepted in the window that 48-bit time cuts short | a witness | an example of `Witness.lean` |
| `carried-last-window-accepted` | a carry takes the marker of that window | a witness | an example of `Witness.lean` |
| `return-of-nothing-accepted` | a venue-reclaim that brings nothing back is accepted | a witness | an example of `Witness.lean` |
| `funding-of-nothing-accepted` | a payment of nothing into a venue is accepted and recorded (D9) | a witness | an example of `Witness.lean` |

The last six fail no theorem. For the two of a reclaim that is a limit of
the model worth knowing: it holds the policy's counters and not the
token's balances, so it cannot say that the refund of a payment that
settled is a loss. The two of the last window bound nothing a theorem
states: the marker's width follows without them (`mark_lt`). The one of a
refund of nothing is a transition that would change no counter, which no
theorem forbids; the contract refuses it (`NothingPaid`, `NothingCameBack`)
so that a refund is never announced where nothing came back. The one of a
payment of nothing would write a record of nothing, which no theorem
forbids and `RetOk` refuses to pay from; the contract refuses the payment
before it writes (D9, section 7). All six
guards are held by a witness here, and on the contract by its tests and by
the replay of section 7; the two of a reclaim also by a proof each
(`check_reclaim_live`, `check_reclaim_settled`, section 8).

## 7. The replay on the contract

The model runs: `step` is a function, and a program can call it. The replay
uses that to hold the contract against the model directly. `Corpus.lean`
writes histories and prints each step with the model's answer after it,
and a Foundry test makes the same steps on the policy and compares. This is
differential testing: it shows that the two agree on the histories tried,
and it proves nothing of any other history. No theorem of section 4 becomes
a theorem about the contract by it.

**The histories.** `lake exe corpus` prints
`contracts/test/vectors/accounting-histories.txt`, and check 6 of section 2
holds that file to what the model prints now. It has 82 histories and 1,721
steps, of which the model accepts 1,029 and refuses 692: 972 operations
(577 accepted), 363 reclaims (158), 121 refunds by the venue (77), 144
installs (98), 51 carries (50) and 70 uninstalls (69). 354 of the
operations pay into the venue, 474 payments in all, 275 of them in
operations that are accepted.

- 42 are written by hand, one for each case with a name: a reclaim in the
  period of its registration and in a later one, a nonce used or cancelled
  at the token, each budget, cap and total at its last unit and one past
  it, a registration out of form, rotations that keep the period, change it
  or drop the face, a carried count cut to a smaller budget, a face of no
  decimals and one of eighteen, the mandate's first and last second (D4), a
  period of one second, the end of 48-bit time (D8), fifteen configurations
  outside their ranges, and every limit at the last value its width holds;
  and, of the payments into a venue and its refunds (4.12), a refund in the
  period and in a later one, in parts and of more than is left, two
  payments under one name in one operation, one name paid in two periods,
  a refund of a name never paid, in another token and of nothing, a payment
  of nothing (D9), a payment at the face, payments without totals, the
  venue token's cap, budget and total each to its last unit and one past
  it, a rotation that carries the counts and loses the record, a payment in
  a token the mandate does not limit, and a record's sum at the last value
  its width holds.
- 40 come from a generator with a fixed seed, 36 steps each, over the same
  mandates. About three steps in ten are drawn without regard to the
  limits: any amount, any window, a reclaim of any authorization at any
  time, a refund of any record or of a name never paid, of the sum and one
  past it, the part and one past it, one unit or nothing. The others stay
  within what a budget has left, so that a history keeps being accepted and
  reaches the states that come late.

A line is a step, its numbers in decimal, and the `E` line after it is the
model's answer:

| Line | Its fields, in order |
|---|---|
| `T` | the history's name. A history starts on an id that was never installed |
| `I`, `K` | an install, and an install that carries from the id's own ended installation: `validAfter`, `validUntil`, the period, the native cap, budget and total, the face's asset and decimals (`0 0` for none), the number of limits, and for each its asset, cap, budget, total and whether it takes x402 |
| `U` | an uninstall |
| `C` | an operation: its time, the window it names, its native value, the gas the account pays for, the number of metered amounts and each as asset and amount, the number of registrations and each as digest, asset, value and `validBefore`, and the number of payments into the venue and each as name, asset and amount |
| `R` | a reclaim: its time, the token's word on the nonce (0 not used, 1 used, 2 cancelled), and the authorization as digest, asset, value and `validBefore` |
| `V` | a venue's refund: what the account's balance grows by in the venue's refund call, and the record as name and asset |
| `E` | accepted (1) or refused (0), installed or not, the epoch, the native count, marker and total, the count, marker and total of assets 1, 2 and 3, the number of open records and their digests, and the number of venue records and each as name, asset, sum, part and the period of its last payment |

**The test.** `contracts/test/AccountingReplay.t.sol` builds the policy from
the sources as they are and makes each step through an account that stands
where Kernel and the EntryPoint stand. An install is the twenty-two-word
form with every number in a full word, so that a value past its width
reaches the policy's own decoder. An operation is the account's batch: the
value to an allowed target, each metered amount as a `transfer` to the
listed payee, each registration as `x402Authorize`, each payment into the venue as the four
legs a job's payment takes (#674): the approval to the venue's spender,
`orderRegister` with an order that names the token and the name, the call
at the venue that takes the approval, and the approval withdrawn; then six
bytes of signature that name the window, and its gas at 1 wei. The venue's
token is the third asset, and the mandate names the venue under a period
only, as install requires. The account reverts where the
policy answers 1, and where the block's time is outside the window the
policy returns, read as EntryPoint v0.7 reads it. A reclaim is
`x402Reclaim`, after a stand-in for the token was told the nonce's word. A
venue's refund is `venueReclaim`, after a stand-in for the venue was told
what to pay the account; the decoder is a stand-in too, whose every order
is a call that takes the approval. After every step the test holds two
things:

- **The model's answer.** Accepted or refused, and every field of the `E`
  line against the contract's views: `configs`, `period`, `total`,
  `tokenLimit`, `tokenTotal`, `x402Pending`, `venuePaid`, and after an
  uninstall the views a successor reads. A token's marker has no view while its
  installation stands; it is read from its storage slot, and held to
  `tokenSpentBefore` once the installation has ended.
- **Rules the test states itself, without the model.** No count is past
  its budget and no total past its limit. A refused step changes nothing
  that is read. An accepted operation is within its caps and books exactly
  what it moved, each count from its own window's. A reclaim is accepted
  only of a record that stands, at or after its end, with its nonce not
  used, and gives back exactly what its registration charged. A payment
  into the venue is in a token with a limit and without x402, is of
  something, and leaves its record with the sum, the part and the period
  the history itself counts. A venue's refund is accepted only of a record
  with something in it and of something; it returns at most what the
  record holds, gives the token's count the part at most and only while the
  count is in the record's period, gives the totals the whole as far as
  each holds, the native side alike at the face, and moves no x402 record
  and no other token. The events of an accepted operation are its
  registrations and then its payments, as the orders they register; a
  refund's is one, with what returned. A plain install starts from zero,
  and a carry raises no count.

`[V]` Run on 2026-12-26 (UTC), with Foundry 1.8.5 on macOS and with Foundry
1.10.0 on Linux x86-64, on the policy's sources of
`82956b218998a998c7445ec28d75f673c88ee951`: all 1,642 steps agree, in about
a second. Run again on 2026-12-28 (UTC), Foundry 1.10.0 on Linux x86-64,
on the policy's sources of `d3ba9692454c0402749bfb7087b5e5f84c2af650`, with
the payments into a venue and its refunds in the histories: all 1,721 steps
agree, in about a second.

**What it found.** Two differences. One at the end of 48-bit time. Under a
period the contract refuses a window whose last second is not before
`2^48 - 1` (`AgentPolicy._enterPeriod`), so that the marker and the next
window's first second fit 48 bits. A mandate valid to that last second
therefore takes no operation in the window that time cuts short. The
specification did not say so, and the model written from it accepted
there: the history "the end of 48-bit time" failed at its third step, where
the contract refused and the model answered accepted. The contract stays
as it is. The specification has the correction D8
`[V ACCOUNTING_SPEC.md, 10.2]`, the model has the guard in `WindowOk` and
its counterpart for a carried marker in `CarryOk`, and the history is in
the corpus.

The other in the payments into a venue (4.12). The contract takes a call
that pays from the operation's approval only where that approval is of
something: an approval of 0 leaves nothing to take, and the call, and the
operation with it, is refused (`PolicyRecords._paidByApproval`). The
specification wrote the record for `x` of the token with no bound on `x`,
and the model written from it accepted a payment of nothing and wrote a
record of nothing. The history "a payment of nothing" failed at its second
step, where the contract refused and the model answered accepted `[V]`
(2026-12-28, as above). The contract stays as it is. The specification has
the correction D9 `[V ACCOUNTING_SPEC.md, 10.2]`, the model has `0 <
amount` in `FundsOk`, and the history is in the corpus. No theorem rests on
that guard: a record of nothing is one `RetOk` refuses to pay from. An
example of `Witness.lean` refuses the payment, the mutation
`funding-of-nothing-accepted` breaks the guard against it, and the replay
holds it on the contract.

**Each rule broken.** `scripts/replay-breaks.py` breaks one rule of the
ledger at a time in a copy of the policy, with the replacements of
`scripts/kontrol-break.py`, and runs the replay on the copy twice: held to
the model's answers alone, and to the test's own rules alone
(`REPLAY_HOLD=model` and `rules`). The first has to fail. CI runs the
script on every pull request that touches the contracts
(`.github/workflows/replay.yml`).

| Break | Where the contract first differs from the model | The test's own rules fail too |
|---|---|---|
| `native-cap`, `native-budget`, `native-total-passed` | an operation the model refuses is accepted | yes |
| `token-cap`, `token-budget`, `token-total-passed` | an operation the model refuses is accepted | yes |
| `token-sum-per-operation`, `batch-legs-summed`, `call-value-counted` | the native count | yes |
| `token-amount-booked-short` | a token's count | yes |
| `token-total-booked-short`, `native-total-booked-short` | that total | yes |
| `carried-token-count-ignored`, `carried-native-count-ignored` | that count, after the carry | no |
| `carried-token-total-ignored`, `carried-native-total-ignored` | that total, after the carry | no |
| `face-charge-not-native`, `face-refund-not-native`, `face-refund-short`, `earlier-period-refunded` | the native count | yes |
| `native-total-not-refunded`, `face-total-refund-short` | the native total | yes |
| `reclaimed-while-live`, `reclaimed-though-settled` | a reclaim the model refuses is accepted | yes |
| `reclaimed-twice` | the number of records that stand | yes |
| `funding-of-nothing-accepted` | an operation the model refuses is accepted | yes |
| `refund-count-gets-the-whole` | a refund the model accepts is refused, where the count holds less than the whole; the count, where it holds more ("one name paid in two periods") | yes |
| `refund-total-gets-the-part` | a token's total | yes |
| `refund-counted-in-any-period` | a token's count | yes |
| `record-kept-over-installations` | a venue record's sum | yes |

The four of a carry pass the test's own rules because those hold a carry
only to raising no count, and these breaks lower one: what a carried count
has to be is the model's to say. Nine breaks of `scripts/kontrol-break.py`
are outside the corpus and are named in the script with the reason: the
two of a Safe's transaction, the two of a payee list, and the one of an
allowance and the four of a venue's call, which the histories' payments
into the venue do not reach: every approval is the venue's and is withdrawn
in its operation, every call at the venue carries no value and is the one
its registration named, every registration has its call, and no order is
priced. A break added to that file is caught by the replay or named there,
or the script fails.

Six more are the script's own, since no proof over the code states their
rules. `x402-not-announced` takes the policy's `X402Authorized` out of the
registration (#702). The five others break the payments into a venue and
its refunds (4.12), whose theorems are the model's and not a prover's:
`funding-of-nothing-accepted` lets an approval of nothing through (D9);
`refund-count-gets-the-whole` gives the period's count the whole of a
refund and not the part; `refund-total-gets-the-part` gives the total the
part and not the whole; `refund-counted-in-any-period` lowers the count
whatever period it is in; `record-kept-over-installations` keys the
record without the mandate, so that a record outlives its installation.
The replay holds the events of every accepted
operation to its registrations, one each, in order and with their terms,
and then to its payments into the venue, as the orders they register; a
refund's event is one, with what returned.
It runs the validation and no execution, so what it finds after an
operation is what stands of one whose execution reverts: booked, charged
and announced.

`[V]` Run on 2026-12-26 (UTC), Foundry 1.10.0 on Linux x86-64, three copies
at a time: the replay passes on the policy as it is and fails on each of
the 24 copies, 25 of 25 as they must be, in 38 seconds. Run again on
2026-12-27, Foundry 1.8.5 on macOS arm64, with the breaks added since and
`x402-not-announced`: 33 of 33, the replay and 32 breaks. Run again on
2026-12-28, Foundry 1.10.0 on Linux x86-64, one copy at a time under a
memory limit of 6 GB, with the histories that pay into a venue and take
its refunds, and the five breaks of 4.12: 39 of 39, the replay and 38
breaks, in 2 minutes 47 seconds.

**What it does not reach.** A history has one account and one id, the
native asset and three tokens, one payee, one venue with its decoder and
its spender, and gas the account pays. It has no order a venue fills later
and no priced call, no Safe, no approval but the venue's, no limit of an
id, no paymaster and no pause: everything the flag `allowed` stands for is
outside the model and so outside the replay. The payee rule (#514) is one
of those: the histories pay into the venue in the third token alone, which
they never transfer, and transfer the first two, which they never pay into
the venue; a payment in a token with a payee list, which the contract
refuses and the model does not know, is in no history, nor is a payment
into the venue under a mandate without a period, where install refuses the
venue itself. A carry names the id's own ended
installation on the same policy, so no history carries from another id,
another policy, or a predecessor that answers what this policy never
stores; those are `CarryOver.t.sol`'s. Each mandate names a token once: the
contract refuses a second limit for a token at install, where the model
reads the first. And the records of an ended installation, which the model
keeps listed until the next install, are compared only while an
installation stands; after an uninstall the test holds that none can be
read.

To write the histories again after a change to the model or to
`Corpus.lean`, and to run both sides:

```sh
cd verification/accounting && lake exe corpus > ../../contracts/test/vectors/accounting-histories.txt
cd ../../contracts && forge test --evm-version osaka --match-contract AccountingReplayTest
cd .. && scripts/replay-breaks.py
```

## 8. What the proofs rest on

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
  of Yul in it and no theorem connects it to the compiled code. Four things
  tie the two, and none is a proof. The specification was held against the
  sources of master `82956b218998a998c7445ec28d75f673c88ee951` by reading
  `[V ACCOUNTING_SPEC.md, 10]`. The contract's tests reach what the theorems
  assume (section 6). The replay makes the model's own histories on the
  contract and finds the same answer after every step (section 7). And the
  proofs under Halmos and Kontrol hold some of the same rules on the
  contract itself for every amount
  `[V FUZZING.md, "Beyond fuzzing: a proof of the budget"]`; the table below
  says which rule of the model each of twelve holds there, the lines
  after it what the file's other five hold, and a second table the ten of
  the native face and of a reclaim.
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
  widths and for subtraction, which in Lean stops at zero (section 5).

| Proof on the contract (`contracts/test/BudgetProof.t.sol`) | The rule of the model it holds on the contract |
|---|---|
| `check_tokenTransfer_oneOp`, `check_nativeTransfer_oneOp` | one charge: the cap and the budget of `AssetOk` and `ChargeOk`, and the count after it as `applyCharge` writes it; a refused one books nothing (P3) |
| `check_tokenTransfer_twoOps`, `check_nativeTransfer_twoOps` | two charges in one window: the count is the sum of the accepted ones (`count_conserved` and `native_conserved`, at two steps) and stays within the budget (P1) |
| `check_tokenBatch_twoLegs`, `check_nativeBatch_twoLegs` | `Op.metered`: the amounts of one operation are summed before the cap is held |
| `check_carried_token`, `check_carried_native` | `applyCarry`: a count starts from the predecessor's answer, cut to the budget |
| `check_total_token_twoPeriods`, `check_total_native_twoPeriods` | a total across a turn: `applyCharge` on the totals, and the count that starts afresh (`turn_drops_the_count`) |
| `check_total_carried_token`, `check_total_carried_native` | `applyCarry` on the totals |
| `check_nativeTransfer_gasCharged` | `Op.gas`: the gas the account pays is in the native charge of `ChargeOk` and `applyCharge`, beside the value (`charge_native_exact`, P8) |
| `check_period_native_sameDay`, `check_period_token_sameDay` | two charges under a period in one window: the marker (`Config.mark`, `Count.cur`) keeps the count, which is the sum of the accepted ones and within the budget (`native_conserved`, `count_conserved`, P1) |
| `check_period_native_nextDay`, `check_period_token_nextDay` | the turn: an operation naming another window than the marker's starts the count from its own amount (`turn_drops_the_native_count`, `turn_drops_the_count`, P7), and the cap alone refuses it |
| `check_period_native_noEarlierDay` | `WindowOk`: no operation names a window before the native marker (the mutation `earlier-window-accepted` of section 6) |

The file's five other proofs hold rules the model leaves out, under its one
flag `allowed` or after validation: `check_safe_innerValue` and
`check_safe_multiSend_twoLegs` the value a Safe's transaction sends,
`check_allowance_mustBeWithdrawn` that no allowance of the agent's outlives
its operation, `check_faithful_single` and `check_faithful_batch` that the
account executes what was booked. `contracts/test/SafeFaithfulProof.t.sol`
holds the last of these for a Safe the account owns, under Halmos
`[V FUZZING.md, "Faithfulness inside a Safe"]`.

The rules of the native face and of a reclaim have their own file of
proofs. Each follows one authorization, with one transfer beside it where an
earlier charge is needed
`[V FUZZING.md, "An authorization in the native token's face"]`:

| Proof on the contract (`contracts/test/NativeFaceProof.t.sol`) | The rule of the model it holds on the contract |
|---|---|
| `check_register_oneOp`, `check_register_twoOps` | a registration at the face: `Op.faceAmount` in the native cap and the native budget of `ChargeOk`, and all four counts as `applyCharge` writes them (`charge_native_exact`, P8); a refused one books nothing (P3) |
| `check_reclaim_exactlyOnce` | `applyReclaim`: every count back by exactly what the registration charged (`reclaim_exact`, P4), and no second reclaim of it (`refunds_le_registrations`, P5) |
| `check_reclaim_live`, `check_reclaim_settled` | the two guards of `ReclaimOk` that fail no theorem when left out (section 6): no reclaim before `validBefore`, and none of a nonce the token calls used |
| `check_reclaim_earlierPeriod` | a reclaim in a later window than the registration's: the counts of the current window keep what they have (`reclaim_leaves_other_windows`, P6) and both totals get the value back (`reclaim_exact`, P4) |
| `check_reclaim_carriedTotals` | `applyCarry` on the totals, and over a registration and its reclaim the totals are again what was carried (`total_conserved`, `totalN_conserved`, P7) |
| `check_reclaim_earlierInstallation` | a registration of an ended installation is not reclaimed under the next (`no_reclaim_after_install`, P7) |
| `check_scale_eighteenDecimals`, `check_scale_noDecimals` | `Face.scale` at its two ends, a wei and 10^18 wei for a unit, in the charge (`faceAmount_some`) and in the refund (`reclaim_exact`), P8 |

Kontrol proves six of the ten and Halmos all of them; which, and under what
assumption, is on that page. A history of reclaims longer than these is the
replay's (section 7), whose histories reclaim 375 times, in the period of a
registration and after it.

## 9. What is not done

- **More of the contract under the replay.** The histories of section 7
  stay within what the model has: venues, Safes, ids, a paymaster's bill
  and a predecessor on another policy are not in them.
- **A proof about the compiled code.** A refinement from the bytecode to a
  transition of the model, and with it the EVM's semantics in the trusted
  base, is a later and separate piece of #568, for code that no longer
  changes.
- **Outside the accounting.** An order's own end, the rounding of a
  paymaster's bill, the ceiling on the gas price, and everything the flag
  `allowed` stands for.
