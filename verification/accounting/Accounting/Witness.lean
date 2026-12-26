import Accounting.Widths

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
  { window := 2, value := 5, gas := 7, legs := [(usdc, 100)], regs := [⟨11, usdc, 250, 9000⟩], allowed := true }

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
  registered ++ [.charge 11000 { window := 3, value := 0, gas := 0, legs := [(usdc, 10)], regs := [], allowed := true },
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

def atCap : Op := { window := 2, value := 0, gas := 0, legs := [(usdc, 1000000)], regs := [], allowed := true }
def overCap : Op := { window := 2, value := 0, gas := 0, legs := [(usdc, 1000001)], regs := [], allowed := true }

example : (step (run init [.install cfg]) (.charge 7300 atCap)).isSome = true := by decide
example : (step (run init [.install cfg]) (.charge 7300 overCap)).isSome = false := by decide
example : (step (run init registered) (.charge 7400 pay)).isSome = false := by decide

/-! A period of one second: the mandate installs, and no operation passes (D4). -/

def everySecond : Config := { cfg with period := 1 }

example : everySecond.WF := by decide
example : (step (run init [.install everySecond])
    (.charge 7300 { window := 7300, value := 0, gas := 0, legs := [], regs := [], allowed := true })).isSome = false := by
  decide

/-! The end of 48-bit time (D8): the last hour it holds whole takes an operation, the hour
it cuts short takes none, and a carry refuses the marker of that hour. -/

def toTheEnd : Config := { cfg with validUntil := 2 ^ 48 - 1 }
def lastHour : Nat := 2 ^ 48 / 3600 - 1
def inHour (w : Nat) : Action :=
  .charge (w * 3600) { window := w, value := 0, gas := 0, legs := [], regs := [], allowed := true }
/-- An ended installation that answers the marker `seen`. -/
def endedAt (seen : Nat) : State :=
  { run init [.install toTheEnd, .uninstall] with native := ⟨0, seen⟩ }

example : toTheEnd.WF := by decide
example : (step (run init [.install toTheEnd]) (inHour lastHour)).isSome = true := by decide
example : (step (run init [.install toTheEnd]) (inHour (lastHour + 1))).isSome = false := by decide
example : (step (endedAt (lastHour + 1)) (.carry toTheEnd (endedAt (lastHour + 1)))).isSome = true := by decide
example : (step (endedAt (lastHour + 2)) (.carry toTheEnd (endedAt (lastHour + 2)))).isSome = false := by decide

end Accounting.Witness
