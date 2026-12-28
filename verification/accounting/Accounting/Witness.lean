import Accounting.Widths
import Accounting.Clock

/-!
Witnesses: concrete histories that the machine runs, checked by evaluation in the kernel.
They show that the guards the theorems assume can hold together: a registration at the
face is accepted and charged, its reclaim is accepted and gives everything back, a reclaim
in a later window returns to the totals alone, a carry is accepted and keeps the counts.
And that the refusals are refusals: a second reclaim, one before its time, one of a used
nonce, a second registration of an open digest, an amount one unit over its cap, any
operation under a period of one second, an operation in the window that 48-bit time cuts
short, a carry of that window's marker.
-/
namespace Accounting.Witness

/-- Every action of the history is accepted, in turn. -/
def allAccepted (s : State) : List Action → Bool
  | [] => true
  | a :: t => (step s a).isSome && allAccepted (next s a) t

def usdc : Asset := 1

/-- A mandate with a period of an hour, the native face at six decimals, totals, x402. -/
def cfg : Config :=
  { validAfter := 0, validUntil := 10000000, period := 3600,
    capN := 2 * 10 ^ 18, budgetN := 10 * 10 ^ 18, totalN := 40 * 10 ^ 18,
    face := some ⟨usdc, 6⟩,
    limits := [(usdc, ⟨1000000, 5000000, 20000000, true⟩)] }

/-- An operation in the third hour: 5 wei of value, 7 wei of gas, a transfer of 100 units
and a registration of 250 units that ends at second 9000. -/
def pay : Op :=
  { window := 2, value := 5, gas := 7, legs := [(usdc, 100)], regs := [⟨11, usdc, 250, 9000⟩], funds := [], allowed := true }

def registered : List Action := [.install cfg, .charge 7300 pay]

example : cfg.WF := by decide
example : allAccepted init registered = true := by decide
example : (run init registered).count usdc = ⟨350, 3⟩ := by decide
example : (run init registered).native = ⟨350 * 10 ^ 12 + 12, 3⟩ := by decide
example : (run init registered).totalSpent usdc = 350 := by decide
example : (run init registered).totalSpentN = 350 * 10 ^ 12 + 12 := by decide
example : (run init registered).regs = [(11, ⟨usdc, 250, 9000, 3⟩)] := by decide

/-! The reclaim, in the window of the registration: every counter gets its part back. -/

def reclaimed : List Action := registered ++ [.reclaim 9000 false 11]

example : allAccepted init reclaimed = true := by decide
example : (run init reclaimed).count usdc = ⟨100, 3⟩ := by decide
example : (run init reclaimed).native = ⟨100 * 10 ^ 12 + 12, 3⟩ := by decide
example : (run init reclaimed).totalSpent usdc = 100 := by decide
example : (run init reclaimed).totalSpentN = 100 * 10 ^ 12 + 12 := by decide
example : (run init reclaimed).regs = [] := by decide

/-! Refusals of a reclaim: a second one, one before `validBefore`, one of a used nonce. -/

example : (step (run init reclaimed) (.reclaim 9001 false 11)).isSome = false := by decide
example : (step (run init registered) (.reclaim 8999 false 11)).isSome = false := by decide
example : (step (run init registered) (.reclaim 9000 true 11)).isSome = false := by decide

/-! A reclaim in a later window: the counts of the new window stay, the totals fall. -/

def later : List Action :=
  registered ++ [.charge 11000 { window := 3, value := 0, gas := 0, legs := [(usdc, 10)], regs := [], funds := [], allowed := true },
    .reclaim 11001 false 11]

example : allAccepted init later = true := by decide
example : (run init later).count usdc = ⟨10, 4⟩ := by decide
example : (run init later).native = ⟨10 * 10 ^ 12, 4⟩ := by decide
example : (run init later).totalSpent usdc = 110 := by decide
example : (run init later).totalSpentN = 110 * 10 ^ 12 + 12 := by decide

/-! A rotation that carries: the counts and totals are kept, the record is not. -/

def ended : List Action := registered ++ [.uninstall]
def rotated : List Action := ended ++ [.carry cfg (run init ended)]

example : allAccepted init rotated = true := by decide
example : (run init rotated).count usdc = ⟨350, 3⟩ := by decide
example : (run init rotated).native = ⟨350 * 10 ^ 12 + 12, 3⟩ := by decide
example : (run init rotated).totalSpent usdc = 350 := by decide
example : (run init rotated).totalSpentN = 350 * 10 ^ 12 + 12 := by decide
example : (run init rotated).epoch = 1 := by decide
example : (step (run init rotated) (.reclaim 9000 false 11)).isSome = false := by decide

/-! Limits at their edge: the cap of one operation exactly, and one unit over it; a
second registration of a digest whose record is open. -/

def atCap : Op := { window := 2, value := 0, gas := 0, legs := [(usdc, 1000000)], regs := [], funds := [], allowed := true }
def overCap : Op := { window := 2, value := 0, gas := 0, legs := [(usdc, 1000001)], regs := [], funds := [], allowed := true }

example : (step (run init [.install cfg]) (.charge 7300 atCap)).isSome = true := by decide
example : (step (run init [.install cfg]) (.charge 7300 overCap)).isSome = false := by decide
example : (step (run init registered) (.charge 7400 pay)).isSome = false := by decide

/-! A period of one second: the mandate installs, and no operation passes (D4). -/

def everySecond : Config := { cfg with period := 1 }

example : everySecond.WF := by decide
example : (step (run init [.install everySecond])
    (.charge 7300 { window := 7300, value := 0, gas := 0, legs := [], regs := [], funds := [], allowed := true })).isSome = false := by
  decide

/-! The end of 48-bit time (D8): the last hour it holds whole takes an operation, the hour
it cuts short takes none, and a carry refuses the marker of that hour. -/

def toTheEnd : Config := { cfg with validUntil := 2 ^ 48 - 1 }
def lastHour : Nat := 2 ^ 48 / 3600 - 1
def inHour (w : Nat) : Action :=
  .charge (w * 3600) { window := w, value := 0, gas := 0, legs := [], regs := [], funds := [], allowed := true }
/-- An ended installation that answers the marker `seen`. -/
def endedAt (seen : Nat) : State :=
  { run init [.install toTheEnd, .uninstall] with native := ⟨0, seen⟩ }

example : toTheEnd.WF := by decide
example : (step (run init [.install toTheEnd]) (inHour lastHour)).isSome = true := by decide
example : (step (run init [.install toTheEnd]) (inHour (lastHour + 1))).isSome = false := by decide
example : (step (endedAt (lastHour + 1)) (.carry toTheEnd (endedAt (lastHour + 1)))).isSome = true := by decide
example : (step (endedAt (lastHour + 2)) (.carry toTheEnd (endedAt (lastHour + 2)))).isSome = false := by decide

/-! A venue record (#674 and #673, as proposed): a funding under a name is charged as a leg
and recorded; a return gives back to the total in full and to the period's count by at most
the part charged in that period, while the token's marker is still that period; a later
period's return touches the totals alone; a second funding in a new period starts the part
anew; a name keeps its token; an unknown name returns nothing; a rotation loses the record. -/

def job : Nat := 77
def other : Asset := 2
def cfgTwo : Config := { cfg with limits := cfg.limits ++ [(other, ⟨1000000, 5000000, 20000000, false⟩)] }
def fund (w amount : Nat) : Op :=
  { window := w, value := 0, gas := 0, legs := [], regs := [], funds := [⟨job, usdc, amount⟩], allowed := true }
def funded : List Action := [.install cfgTwo, .charge 7300 (fund 2 400)]

example : cfgTwo.WF := by decide
example : allAccepted init funded = true := by decide
example : (run init funded).count usdc = ⟨400, 3⟩ := by decide
example : (run init funded).totalSpent usdc = 400 := by decide
example : (run init funded).native = ⟨400 * 10 ^ 12, 3⟩ := by decide
example : (run init funded).totalSpentN = 400 * 10 ^ 12 := by decide
example : (run init funded).recs = [((job, usdc), ⟨usdc, 400, 400, 3⟩)] := by decide

/-! Two payments under one key in one operation add up in one record, as the contract books
them: the second is checked against the record the first leaves. -/
def fundTwice (w a b : Nat) : Op :=
  { window := w, value := 0, gas := 0, legs := [], regs := [], funds := [⟨job, usdc, a⟩, ⟨job, usdc, b⟩], allowed := true }
def fundedTwice : List Action := [.install cfgTwo, .charge 7300 (fundTwice 2 10 15)]

example : allAccepted init fundedTwice = true := by decide
example : (run init fundedTwice).count usdc = ⟨25, 3⟩ := by decide
example : (run init fundedTwice).totalSpent usdc = 25 := by decide
example : (run init fundedTwice).recs = [((job, usdc), ⟨usdc, 25, 25, 3⟩)] := by decide

/-! A return in the period: every counter gives back, and the record keeps the rest. -/
def returned : List Action := funded ++ [.ret 150 (job, usdc)]

example : allAccepted init returned = true := by decide
example : (run init returned).count usdc = ⟨250, 3⟩ := by decide
example : (run init returned).totalSpent usdc = 250 := by decide
example : (run init returned).native = ⟨250 * 10 ^ 12, 3⟩ := by decide
example : (run init returned).totalSpentN = 250 * 10 ^ 12 := by decide
example : (run init returned).recs = [((job, usdc), ⟨usdc, 250, 250, 3⟩)] := by decide

/-! More comes back than the record holds: the record's sum is the most that returns. -/
def overReturned : List Action := returned ++ [.ret 1000 (job, usdc)]

example : allAccepted init overReturned = true := by decide
example : (run init overReturned).count usdc = ⟨0, 3⟩ := by decide
example : (run init overReturned).totalSpent usdc = 0 := by decide
example : (run init overReturned).native = ⟨0, 3⟩ := by decide
example : (run init overReturned).recs = [((job, usdc), ⟨usdc, 0, 0, 3⟩)] := by decide

/-! A second funding in the next period adds to the sum and starts the part; a return then
gives the count back at most the part, and the total the whole of what came back. -/
def fundedAgain : List Action := funded ++ [.charge 11000 (fund 3 100)]

example : allAccepted init fundedAgain = true := by decide
example : (run init fundedAgain).count usdc = ⟨100, 4⟩ := by decide
example : (run init fundedAgain).totalSpent usdc = 500 := by decide
example : (run init fundedAgain).recs = [((job, usdc), ⟨usdc, 500, 100, 4⟩)] := by decide

def returnedLater : List Action := fundedAgain ++ [.ret 300 (job, usdc)]

example : allAccepted init returnedLater = true := by decide
example : (run init returnedLater).count usdc = ⟨0, 4⟩ := by decide
example : (run init returnedLater).totalSpent usdc = 200 := by decide
example : (run init returnedLater).native = ⟨0, 4⟩ := by decide
example : (run init returnedLater).totalSpentN = 200 * 10 ^ 12 := by decide
example : (run init returnedLater).recs = [((job, usdc), ⟨usdc, 200, 0, 4⟩)] := by decide

/-! A return after the period turned, with no new funding: the totals alone move. -/
def turnedThenReturned : List Action :=
  funded ++ [.charge 11000 { window := 3, value := 0, gas := 0, legs := [(usdc, 10)], regs := [], funds := [], allowed := true },
    .ret 100 (job, usdc)]

example : allAccepted init turnedThenReturned = true := by decide
example : (run init turnedThenReturned).count usdc = ⟨10, 4⟩ := by decide
example : (run init turnedThenReturned).totalSpent usdc = 310 := by decide
example : (run init turnedThenReturned).native = ⟨10 * 10 ^ 12, 4⟩ := by decide
example : (run init turnedThenReturned).totalSpentN = 310 * 10 ^ 12 := by decide
example : (run init turnedThenReturned).recs = [((job, usdc), ⟨usdc, 300, 300, 3⟩)] := by decide

/-! A second token under the same call has a record of its own: the token is part of the key. -/
def twoTokens : List Action := funded ++ [.charge 7301
  { window := 2, value := 0, gas := 0, legs := [], regs := [], funds := [⟨job, other, 5⟩], allowed := true }]

example : allAccepted init twoTokens = true := by decide
example : (run init twoTokens).recs = [((job, other), ⟨other, 5, 5, 3⟩), ((job, usdc), ⟨usdc, 400, 400, 3⟩)] := by
  decide
example : (run init twoTokens).count other = ⟨5, 3⟩ := by decide
example : (run init twoTokens).count usdc = ⟨400, 3⟩ := by decide

/-! Refused: a return under an unknown call; a return that brings nothing back; a return of a
record that holds nothing; a funding of a token without a limit; a funding of nothing (D9: an
approval of 0 leaves the venue's call nothing to take); a return after a rotation. -/
example : (step (run init funded) (.ret 0 (job, usdc))).isSome = false := by decide
example : (step (run init overReturned) (.ret 5 (job, usdc))).isSome = false := by decide
example : (step (run init funded) (.ret 1 (99, usdc))).isSome = false := by decide
example : (step (run init funded) (.charge 7301
    { window := 2, value := 0, gas := 0, legs := [], regs := [], funds := [⟨78, 3, 5⟩], allowed := true })).isSome = false := by
  decide
example : (step (run init funded) (.charge 7301
    { window := 2, value := 0, gas := 0, legs := [], regs := [], funds := [⟨job, usdc, 0⟩], allowed := true })).isSome = false := by
  decide
example : (step (run init (funded ++ [.uninstall, .carry cfgTwo (run init (funded ++ [.uninstall]))])) (.ret 1 (job, usdc))).isSome = false := by
  decide


/-! Two rotations the clock's theorem (D3, `Clock.lean`) has to hold under, from the review of
#730: a history that begins with a carry, whose time is then the first of the history; and a
carry to another period, which takes no marker of the predecessor's. Both are accepted, and
both are `Timed` at their times. -/

def cfgPlain : Config := { cfg with validUntil := 10 ^ 10, face := none, limits := [] }
def day (p : Nat) : Config := { cfgPlain with period := p }
def before (p : Nat) : State := { init with cfg := day p, native := ⟨5, 20001⟩ }
def payAt (now w : Nat) : Action :=
  .charge now { window := w, value := 1, gas := 0, legs := [], regs := [], funds := [], allowed := true }

def rotatedFirst : List Action := [.carry (day 86400) (before 86400), payAt (20001 * 86400 + 5) 20001]
example : allAccepted init rotatedFirst = true := by decide
theorem rotatedFirst_timed : Timed 0 [(20001 * 86400 + 5, .carry (day 86400) (before 86400)),
    (20001 * 86400 + 5, payAt (20001 * 86400 + 5) 20001)] :=
  ⟨Nat.zero_le _, trivial, fun _ => ⟨by decide, fun _ => Nat.zero_le _⟩, Nat.le_refl _, rfl, trivial, trivial⟩

def usedBefore : List Action := [.install (day 3600), payAt (480000 * 3600 + 5) 480000, .uninstall]
def rotatedToDays : List Action := usedBefore ++ [.carry (day 86400) (run init usedBefore)]
example : allAccepted init rotatedToDays = true := by decide
theorem rotatedToDays_timed : Timed 0 [(0, .install (day 3600)), (480000 * 3600 + 5, payAt (480000 * 3600 + 5) 480000),
    (480000 * 3600 + 5, .uninstall), (480000 * 3600 + 5, .carry (day 86400) (run init usedBefore))] :=
  ⟨Nat.le_refl _, trivial, trivial, Nat.zero_le _, rfl, trivial, Nat.le_refl _, trivial, trivial,
    Nat.le_refl _, trivial, fun h => absurd h (by decide), trivial⟩

end Accounting.Witness
