import Accounting

/-!
The histories the contract is replayed against (`contracts/test/AccountingReplay.t.sol`).

A history is a list of steps. The model runs it, and the corpus holds each step with what
the model answers after it: accepted or refused, and every counter and open record.
`lake exe corpus` prints the corpus; `check.sh` holds the file in the repository to that
output, so the contract's test replays what this model says and nothing else.

The first histories are written by hand, one for each case worth its own name. The rest
come from a generator with a fixed seed, which reads the model's state as it goes so that
amounts land on a limit's last unit and one past it.
-/
open Accounting

namespace Corpus

/-- A step of a history, with what the contract's side needs to make it. -/
inductive Step where
  | install (c : Config)
  /-- an install that names the id's own ended installation -/
  | carry (c : Config)
  | uninstall
  | charge (now : Nat) (op : Op)
  /-- A reclaim names the authorization's fields, which give its digest, and the token's
  word on its nonce: 0 unused, 1 used, 2 cancelled. -/
  | reclaim (now : Nat) (word : Nat) (r : Registration)
  /-- A venue's refund under the name `k` (4.12): `x` is what the account's balance grew by
  in the venue's refund call, an input as the token's word is at a reclaim. -/
  | ret (x : Nat) (k : Key)

/-- The model's action of a step. A carry's predecessor answers truthfully: it is the
state as it stands, the id's ended installation. -/
def Step.action (s : State) : Step → Action
  | .install c => .install c
  | .carry c => .carry c s
  | .uninstall => .uninstall
  | .charge now op => .charge now op
  | .reclaim now word r => .reclaim now (word != 0) r.digest
  | .ret x k => .ret x k

/-- A carry is of an ended installation: the corpus has none before the id's first. -/
def Step.inForm (s : State) : Step → Bool
  | .carry _ => s.installed || s.epoch > 0
  | _ => true

/-! ## The file's lines -/

def nums (l : List Nat) : String := " ".intercalate (l.map toString)

def bit (b : Bool) : Nat := if b then 1 else 0

def configNums (c : Config) : List Nat :=
  [c.validAfter, c.validUntil, c.period, c.capN, c.budgetN, c.totalN] ++
  (match c.face with
   | some f => [f.token, f.decimals]
   | none => [0, 0]) ++
  [c.limits.length] ++ c.limits.flatMap (fun p => [p.1, p.2.cap, p.2.budget, p.2.total, bit p.2.x402])

def Step.line : Step → String
  | .install c => "I " ++ nums (configNums c)
  | .carry c => "K " ++ nums (configNums c)
  | .uninstall => "U"
  | .charge now op =>
    "C " ++ nums ([now, op.window, op.value, op.gas, op.legs.length] ++ op.legs.flatMap (fun p => [p.1, p.2]) ++
      [op.regs.length] ++ op.regs.flatMap (fun r => [r.digest, r.token, r.value, r.validBefore]) ++
      [op.funds.length] ++ op.funds.flatMap (fun f => [f.name, f.token, f.amount]))
  | .reclaim now word r => "R " ++ nums [now, word, r.digest, r.token, r.value, r.validBefore]
  | .ret x k => "V " ++ nums [x, k.1, k.2]

/-- The assets a line of expectations names, in this order. -/
def assets : List Asset := [1, 2, 3]

def expectLine (accepted : Bool) (s : State) : String :=
  "E " ++ nums ([bit accepted, bit s.installed, s.epoch, s.native.spent, s.native.seen, s.totalSpentN] ++
    assets.flatMap (fun a => [(s.count a).spent, (s.count a).seen, s.totalSpent a]) ++
    [s.regs.length] ++ s.regs.map (·.1) ++
    [s.recs.length] ++ s.recs.flatMap (fun p => [p.1.1, p.1.2, p.2.sum, p.2.part, p.2.period]))

def renderFrom (s : State) : List Step → List String
  | [] => []
  | st :: rest =>
    if st.inForm s then
      match step s (st.action s) with
      | some s' => st.line :: expectLine true s' :: renderFrom s' rest
      | none => st.line :: expectLine false s :: renderFrom s rest
    else ["! a carry before the id's first installation"]

def render (name : String) (steps : List Step) : List String :=
  ("T " ++ name) :: renderFrom init steps

/-! ## Mandates -/

/-- A second of late 2023, 800 seconds into its hour. -/
def t0 : Nat := 1700000000

def hour : Nat := 3600
def day : Nat := 86400

/-- One unit of a token of six decimals, in wei. -/
def u6 : Nat := 10 ^ 12

/-- Assets 1 and 2 are transferred to a listed payee and take x402; asset 3 is the venue's
token, paid into the venue from the operation's own approval (4.12), with no x402 and no
transfer. On the contract a token the agent transfers has a payee list (#514) and a token
paid into a venue has none, so one token is for one of the two; that rule is outside the
model, and the histories keep to it. -/
def limits (totals : Bool) : List (Asset × Limit) :=
  [(1, ⟨100, 250, if totals then 600 else 0, true⟩), (2, ⟨50, 120, if totals then 300 else 0, true⟩),
   (3, ⟨80, 200, if totals then 500 else 0, false⟩)]

/-- A mandate whose native limits are 150, 300 and 700 units of its face, so that the
token's limits and the native ones bind at different amounts. -/
def mandate (period : Nat) (face : Option Face) (totals : Bool) (validUntil : Nat := t0 + 10000000) : Config :=
  let unit := match face with
    | some f => f.scale
    | none => u6
  { validAfter := 0, validUntil := validUntil, period := period,
    capN := 150 * unit, budgetN := 300 * unit, totalN := if totals then 700 * unit else 0,
    face := face, limits := limits totals }

def hourly : Config := mandate hour (some ⟨1, 6⟩) true
def hourlyNoTotals : Config := mandate hour (some ⟨1, 6⟩) false
def daily : Config := mandate day (some ⟨1, 6⟩) true
def hourlyNoFace : Config := mandate hour none true
def forLife : Config := mandate 0 (some ⟨1, 18⟩) false
def wholeUnits : Config := mandate hour (some ⟨2, 0⟩) true

/-- The end of the hour of `t0`. -/
def hourEnd : Nat := (t0 / hour + 1) * hour

/-- Its last second is the first second of an hour: that hour is a window of one second. -/
def endsOnTheHour : Config := mandate hour (some ⟨1, 6⟩) true (hourEnd + hour)
/-- Its first second is the last second of an hour. -/
def startsBeforeTheHour : Config := { hourly with validAfter := hourEnd - 1 }
def everySecond : Config := mandate 1 (some ⟨1, 6⟩) true
/-- A mandate that ends with 48-bit time, and the last hour that time holds whole: the
hour after it is cut short. -/
def toTheEnd : Config := mandate hour (some ⟨1, 6⟩) true (2 ^ 48 - 1)
def lastHour : Nat := 2 ^ 48 / hour - 1
/-- The same under a period that divides 2^48: its last window ends at the last second. -/
def toTheEnd16 : Config := mandate (2 ^ 16) (some ⟨1, 6⟩) true (2 ^ 48 - 1)
/-- The second token takes no x402 payment. -/
def oneX402 : Config := { hourly with limits := [(1, ⟨100, 250, 600, true⟩), (2, ⟨50, 120, 300, false⟩)] }
/-- The native face is the venue's token: a payment into the venue charges the native side. -/
def venueFace : Config := { hourly with face := some ⟨3, 6⟩ }

/-- Every limit at the last value its width holds. -/
def widest : Config :=
  { validAfter := 0, validUntil := 2 ^ 48 - 1, period := 2 ^ 32 - 1,
    capN := 2 ^ 128 - 1, budgetN := 2 ^ 128 - 1, totalN := 2 ^ 128 - 1, face := some ⟨1, 18⟩,
    limits := [(1, ⟨2 ^ 128 - 1, 2 ^ 128 - 1, 2 ^ 128 - 1, true⟩), (2, ⟨50, 120, 300, true⟩),
               (3, ⟨2 ^ 128 - 1, 2 ^ 128 - 1, 0, false⟩)] }

/-- The mandates the generator installs. -/
def mandates : List Config :=
  [hourly, hourly, hourlyNoTotals, daily, hourlyNoFace, forLife, wholeUnits, endsOnTheHour, oneX402]

/-- Configurations outside the ranges of the specification's section 2, one rule each. -/
def refusedConfigs : List Config :=
  [ { hourly with validAfter := hourly.validUntil },
    { hourly with validUntil := 2 ^ 48 },
    { hourly with period := 2 ^ 32 },
    { hourly with capN := 2 ^ 128 },
    { hourly with budgetN := 2 ^ 128, totalN := 0 },
    { hourly with totalN := 2 ^ 128 },
    { hourly with totalN := hourly.budgetN - 1 },
    { hourly with period := 0 },
    { hourlyNoTotals with period := 0, limits := [(1, ⟨100, 250, 600, true⟩), (2, ⟨50, 120, 0, true⟩)] },
    { hourly with limits := [(1, ⟨100, 250, 249, true⟩), (2, ⟨50, 120, 300, true⟩)] },
    { hourly with limits := [(1, ⟨2 ^ 128, 250, 600, true⟩), (2, ⟨50, 120, 300, true⟩)] },
    { hourly with limits := [(1, ⟨100, 2 ^ 128, 0, true⟩), (2, ⟨50, 120, 300, true⟩)] },
    { hourly with limits := [(1, ⟨100, 250, 2 ^ 128, true⟩), (2, ⟨50, 120, 300, true⟩)] },
    { hourly with face := some ⟨1, 19⟩ },
    { hourly with face := some ⟨4, 6⟩ } ]

/-! ## Histories written by hand -/

/-- An operation that names the window of its time. -/
def op (c : Config) (now value gas : Nat) (legs : List (Asset × Nat)) (regs : List Registration)
    (funds : List Funding := []) : Step :=
  .charge now { window := if c.period = 0 then 0 else now / c.period, value := value, gas := gas,
                legs := legs, regs := regs, funds := funds, allowed := true }

def pay (c : Config) (now : Nat) (a : Asset) (n : Nat) : Step := op c now 0 0 [(a, n)] []

/-- A payment of `n` of asset `a` into the venue under `name`, from the operation's own approval. -/
def fund (c : Config) (now name : Nat) (a : Asset) (n : Nat) : Step := op c now 0 0 [] [] [⟨name, a, n⟩]

/-- The venue's refund of `x` under `name`, in asset `a`. -/
def back (x name : Nat) (a : Asset) : Step := .ret x (name, a)

/-- An operation that names the window `w`, whatever its time. -/
def opIn (w now value : Nat) : Step :=
  .charge now { window := w, value := value, gas := 0, legs := [], regs := [], funds := [], allowed := true }

def byHand : List (String × List Step) :=
  let d1 : Registration := ⟨101, 1, 40, t0 + 60⟩
  let d2 : Registration := ⟨102, 1, 40, hourEnd⟩
  let d3 : Registration := ⟨103, 2, 20, t0 + 60⟩
  let d4 : Registration := ⟨104, 1, 30, t0 + 30⟩
  let d5 : Registration := ⟨105, 1, 40, t0 + 60⟩
  let d6 : Registration := ⟨106, 2, 50, hourEnd + 60⟩
  let d7 : Registration := ⟨107, 1, 20, t0 + 60⟩
  let d8 : Registration := ⟨108, 2, 20, t0 + 60⟩
  let w := t0 / hour
  [ ("a reclaim in the period of its registration: still live, accepted, repeated, registered again, used",
      [ .install hourly, op hourly t0 5 7 [(1, 10)] [d1], .reclaim (t0 + 59) 0 d1, .reclaim (t0 + 60) 0 d1,
        .reclaim (t0 + 61) 0 d1, op hourly (t0 + 62) 0 0 [] [d1], .reclaim (t0 + 63) 1 d1,
        .reclaim (t0 + 64) 1 d1 ]),
    ("an authorization used at the token, and one cancelled there: neither is reclaimed, then or later",
      [ .install hourly, op hourly t0 0 0 [] [d7, d8], .reclaim (t0 + 60) 1 d7, .reclaim (t0 + 60) 2 d8,
        .reclaim (hourEnd + 5) 1 d7, .reclaim (hourEnd + 5) 2 d8 ]),
    ("a reclaim in a later period, the token charged again in it",
      [ .install hourly, op hourly t0 0 0 [] [d2], pay hourly (hourEnd + 5) 1 10, .reclaim (hourEnd + 6) 0 d2 ]),
    ("a reclaim in a later period, the native count moved on and the token's not",
      [ .install hourly, op hourly t0 0 0 [] [d2], op hourly (hourEnd + 5) 3 0 [] [],
        .reclaim (hourEnd + 6) 0 d2 ]),
    ("a reclaim in a later period, nothing charged since",
      [ .install hourly, op hourly t0 0 0 [] [d2], .reclaim (hourEnd + 6) 0 d2, pay hourly (hourEnd + 7) 1 100 ]),
    ("reclaims in and after their period, without totals",
      [ .install hourlyNoTotals, op hourlyNoTotals t0 5 7 [(1, 10)] [d1], .reclaim (t0 + 60) 0 d1,
        op hourlyNoTotals (t0 + 61) 0 0 [] [d2], pay hourlyNoTotals (hourEnd + 5) 1 10,
        .reclaim (hourEnd + 6) 0 d2 ]),
    ("a token that is not the face returns nothing native",
      [ .install hourly, op hourly t0 5 7 [] [d3], .reclaim (t0 + 60) 0 d3 ]),
    ("a token's budget to its last unit and one past it; its cap and one past it",
      [ .install hourly, pay hourly t0 1 100, pay hourly (t0 + 1) 1 101, pay hourly (t0 + 2) 1 100,
        pay hourly (t0 + 3) 1 51, pay hourly (t0 + 4) 1 50, pay hourly (t0 + 5) 1 1, pay hourly (t0 + 6) 2 50,
        pay hourly (t0 + 7) 2 51, pay hourly (t0 + 8) 2 50, pay hourly (t0 + 9) 2 21, pay hourly (t0 + 10) 2 20,
        pay hourly (t0 + 11) 2 0 ]),
    ("the native budget to its last wei and one past it, by value, by the face's amount and by gas",
      [ .install hourly, op hourly t0 (150 * u6) 0 [] [], op hourly (t0 + 1) (150 * u6 + 1) 0 [] [],
        op hourly (t0 + 2) (50 * u6 - 1000) 1000 [(1, 100)] [], op hourly (t0 + 3) 0 1 [] [],
        op hourly (t0 + 4) 0 0 [] [], op hourly (hourEnd + 1) (100 * u6) 0 [(1, 51)] [],
        op hourly (hourEnd + 2) (100 * u6) 0 [(1, 50)] [] ]),
    ("a token's total and the native total across periods, each to its last unit",
      [ .install hourly, pay hourly t0 1 100, pay hourly (t0 + 1) 1 100, pay hourly (hourEnd + 1) 1 100,
        pay hourly (hourEnd + 2) 1 100, pay hourly (hourEnd + hour + 1) 1 100, pay hourly (hourEnd + hour + 2) 1 100,
        pay hourly (hourEnd + 2 * hour + 1) 1 1, op hourly (hourEnd + 2 * hour + 2) (100 * u6) 0 [] [],
        op hourly (hourEnd + 2 * hour + 3) 1 0 [] [], op hourly (hourEnd + 2 * hour + 4) 0 1 [] [] ]),
    ("a rotation that keeps the period: the counts carried and the open record lost, then a fresh install",
      [ .install hourly, op hourly t0 5 7 [(1, 60), (2, 30)] [d4], .uninstall, .carry hourly,
        pay hourly (t0 + 10) 1 100, pay hourly (t0 + 11) 1 60, pay hourly (t0 + 12) 1 1, .reclaim (t0 + 40) 0 d4,
        .uninstall, .install hourly, pay hourly (t0 + 50) 1 100 ]),
    ("a rotation that changes the period: the counts start afresh, the totals are carried",
      [ .install hourly, op hourly t0 5 7 [(1, 100), (2, 30)] [], pay hourly (t0 + 1) 1 100, .uninstall,
        .carry daily, pay daily (t0 + 10) 1 100, pay daily (t0 + 11) 1 100, pay daily (t0 + 12) 1 50,
        pay daily (t0 + 13) 1 1 ]),
    ("a rotation to a mandate without the face: the native count afresh, its total carried",
      [ .install hourly, op hourly t0 5 7 [(1, 100)] [], .uninstall, .carry hourlyNoFace,
        op hourlyNoFace (t0 + 10) (150 * u6) 0 [(1, 100)] [] ]),
    ("a carry without totals after one with, and back",
      [ .install hourly, pay hourly t0 1 100, .uninstall, .carry hourlyNoTotals, pay hourlyNoTotals (t0 + 5) 1 100,
        .uninstall, .carry hourly, pay hourly (t0 + 9) 1 50 ]),
    ("a carried count above the new budget is cut to it",
      [ .install hourly, pay hourly t0 1 100, pay hourly (t0 + 1) 1 100, .uninstall,
        .carry { hourly with limits := [(1, ⟨100, 150, 600, true⟩), (2, ⟨50, 120, 300, true⟩)] },
        pay hourly (t0 + 5) 1 1, pay hourly (hourEnd + 1) 1 100 ]),
    ("an install over an installation, a carry over one, an operation and a reclaim without one",
      [ .install hourly, .install hourly, .carry hourly, .uninstall, .uninstall, pay hourly t0 1 1,
        .reclaim t0 0 d1 ]),
    ("whole units of the face: one unit is 10^18 wei",
      [ .install wholeUnits, pay wholeUnits t0 2 50, pay wholeUnits (t0 + 1) 2 50, pay wholeUnits (t0 + 2) 2 20,
        op wholeUnits (t0 + 3) (150 * 10 ^ 18) 0 [] [], op wholeUnits (t0 + 4) (30 * 10 ^ 18) 0 [] [],
        op wholeUnits (t0 + 5) 1 0 [] [], op wholeUnits (hourEnd + 1) 0 0 [] [d6],
        .reclaim (hourEnd + 60) 0 d6 ]),
    ("eighteen decimals and no period: a unit is a wei, a budget is for the mandate's life",
      [ .install forLife, op forLife t0 50 7 [(1, 50)] [d5], pay forLife (t0 + 100000) 1 100,
        .reclaim (t0 + 100001) 0 d5, pay forLife (t0 + 100002) 1 93, pay forLife (t0 + 100003) 1 1 ]),
    ("an authorization's end at the last second 48 bits hold, and one past it",
      [ .install forLife, op forLife t0 0 0 [] [⟨109, 1, 5, 2 ^ 48⟩], op forLife (t0 + 1) 0 0 [] [⟨110, 1, 5, 2 ^ 48 - 1⟩] ]),
    ("charge and reclaim, four times over",
      [ .install hourly, op hourly t0 0 0 [] [d4], .reclaim (t0 + 30) 0 d4, op hourly (t0 + 31) 0 0 [] [d4],
        .reclaim (t0 + 32) 0 d4, op hourly (t0 + 33) 0 0 [] [d4, d1], .reclaim (t0 + 60) 0 d1,
        .reclaim (t0 + 61) 0 d4, op hourly (t0 + 62) 0 0 [] [d4], .reclaim (t0 + 63) 0 d4 ]),
    ("a registration twice in one operation, of no value, without an end, past its window, in a token without x402",
      [ .install oneX402, op oneX402 t0 0 0 [] [d1, d1], op oneX402 (t0 + 1) 0 0 [] [⟨111, 1, 0, t0 + 60⟩],
        op oneX402 (t0 + 2) 0 0 [] [⟨112, 1, 5, 0⟩], op oneX402 (t0 + 3) 0 0 [] [⟨113, 1, 5, hourEnd + 1⟩],
        op oneX402 (t0 + 4) 0 0 [] [d3], op oneX402 (t0 + 5) 0 0 [] [⟨114, 1, 5, hourEnd⟩],
        op oneX402 (t0 + 6) 0 0 [(3, 1)] [], pay oneX402 (t0 + 7) 2 20 ]),
    ("a window that is not the clock's, and one before the native marker",
      [ .install hourly, opIn (w + 1) t0 1, opIn (w - 1) t0 1, opIn (w + 1) (hourEnd + 1) 1,
        opIn w (t0 + 5) 1, opIn (w + 1) (hourEnd + 2) 1 ]),
    ("the mandate's last second, where it is the first of its hour",
      [ .install endsOnTheHour, op endsOnTheHour (endsOnTheHour.validUntil - 1) 1 0 [] [],
        op endsOnTheHour endsOnTheHour.validUntil 1 0 [] [], op endsOnTheHour (endsOnTheHour.validUntil + 1) 1 0 [] [] ]),
    ("the mandate's first second, where it is the last of its hour",
      [ .install startsBeforeTheHour, op startsBeforeTheHour (hourEnd - 2) 1 0 [] [],
        op startsBeforeTheHour (hourEnd - 1) 1 0 [] [], op startsBeforeTheHour hourEnd 1 0 [] [] ]),
    ("a period of one second installs and accepts nothing",
      [ .install everySecond, op everySecond t0 0 0 [] [], op everySecond (t0 + 1) 1 0 [(1, 1)] [] ]),
    ("the end of 48-bit time: the last whole window, the one cut short, and the one that ends with it",
      [ .install toTheEnd, op toTheEnd (lastHour * hour + 5) 1 0 [] [],
        op toTheEnd ((lastHour + 1) * hour + 5) 1 0 [] [], .uninstall, .carry toTheEnd,
        op toTheEnd ((lastHour + 1) * hour + 6) 1 0 [] [], op toTheEnd (lastHour * hour + 7) 1 0 [] [], .uninstall,
        .install toTheEnd16, op toTheEnd16 ((2 ^ 32 - 2) * 2 ^ 16 + 5) 1 0 [] [],
        op toTheEnd16 ((2 ^ 32 - 1) * 2 ^ 16 + 5) 1 0 [] [] ]),
    ("configurations outside their ranges are refused, one rule each, and the id stays free",
      refusedConfigs.map .install ++ [.install hourly]),
    ("every limit at the last value its width holds",
      [ .install widest, op widest t0 (2 ^ 128 - 1) 0 [] [], op widest (t0 + 1) 0 1 [] [],
        pay widest (t0 + 2) 1 1, .uninstall, .carry widest, op widest (t0 + 3) 0 1 [] [] ]),
    -- payments into the venue, and its refunds (4.12)
    ("a payment into the venue and its refund in the period: every counter back, the record emptied, nothing more comes",
      [ .install hourly, fund hourly t0 1 3 50, fund hourly (t0 + 1) 2 3 20, back 50 1 3, back 50 1 3 ]),
    ("a refund in parts: the rest stays recorded; more than is left returns what is left",
      [ .install hourly, fund hourly t0 1 3 50, back 15 1 3, back 15 1 3, back 30 1 3 ]),
    ("two payments under one name in one operation are one record",
      [ .install hourly, op hourly t0 0 0 [] [] [⟨1, 3, 10⟩, ⟨1, 3, 15⟩], back 100 1 3 ]),
    ("a refund in a later period: that period's count paid none of it and gets none; the total gives the whole back",
      [ .install hourly, fund hourly t0 1 3 50, fund hourly (hourEnd + 5) 2 3 15, back 30 1 3, back 30 1 3 ]),
    ("one name paid in two periods: the part is the last period's; the count gets the part at most, the total the whole",
      -- the first refund is more than the part (20) and less than the count (30): a count given the
      -- whole would stand at 5 where 10 must, and still stand
      [ .install hourly, fund hourly t0 1 3 50, fund hourly (hourEnd + 5) 1 3 20, fund hourly (hourEnd + 6) 2 3 10,
        back 25 1 3, back 50 1 3 ]),
    ("a refund of a name never paid, of a payment in another token, and of nothing",
      [ .install hourly, fund hourly t0 1 3 50, back 10 2 3, back 10 1 1, back 0 1 3, back 10 1 3 ]),
    ("a payment of nothing",
      [ .install hourly, fund hourly t0 1 3 0, back 1 1 3 ]),
    ("a payment at the face: the native side charged with it, and given back with it, each while in its window",
      [ .install venueFace, fund venueFace t0 1 3 50, back 30 1 3, fund venueFace (hourEnd + 5) 2 3 10, back 20 1 3 ]),
    ("payments and refunds without totals",
      [ .install hourlyNoTotals, fund hourlyNoTotals t0 1 3 50, back 20 1 3, fund hourlyNoTotals (hourEnd + 5) 2 3 10,
        back 30 1 3 ]),
    ("the venue token's cap and one past it; its budget to its last unit and one past it",
      [ .install hourly, fund hourly t0 1 3 80, fund hourly (t0 + 1) 1 3 81, fund hourly (t0 + 2) 2 3 80,
        fund hourly (t0 + 3) 2 3 40, fund hourly (t0 + 4) 2 3 1 ]),
    ("the venue token's total across periods to its last unit and one past it; a refund makes room again",
      [ .install hourly, fund hourly t0 1 3 80, fund hourly (t0 + 1) 1 3 80, fund hourly (t0 + 2) 1 3 40,
        fund hourly (hourEnd + 1) 1 3 80, fund hourly (hourEnd + 2) 1 3 80, fund hourly (hourEnd + 3) 1 3 40,
        fund hourly (hourEnd + hour + 1) 2 3 80, fund hourly (hourEnd + hour + 2) 2 3 80,
        fund hourly (hourEnd + hour + 3) 2 3 40, fund hourly (hourEnd + 2 * hour + 1) 2 3 1, back 1 1 3,
        fund hourly (hourEnd + 2 * hour + 2) 2 3 1 ]),
    ("a rotation carries the venue token's count and total and loses the record: what was paid returns to no successor",
      [ .install hourly, fund hourly t0 1 3 50, .uninstall, back 10 1 3, .carry hourly, back 10 1 3,
        fund hourly (t0 + 5) 1 3 10, back 100 1 3 ]),
    ("a payment in a token the mandate does not limit",
      [ .install hourly, fund hourly t0 1 4 5, .uninstall, .install oneX402, fund oneX402 t0 1 3 5 ]),
    ("a venue record's sum at the last value its width holds, and one past it",
      [ .install widest, fund widest t0 1 3 (2 ^ 128 - 1), fund widest (2 ^ 32) 1 3 1, fund widest (2 ^ 32 + 1) 2 3 1 ]) ]

/-! ## Histories from a seed -/

structure Gen where
  seed : Nat

abbrev G := StateM Gen

def below (n : Nat) : G Nat :=
  modifyGet fun g =>
    let seed := (g.seed * 6364136223846793005 + 1442695040888963407) % 2 ^ 64
    ((seed / 2 ^ 33) % (max n 1), ⟨seed⟩)

def oneOf (l : List Nat) : G Nat := do
  let i ← below l.length
  pure (l.getD i 0)

def pickMandate : G Config := do
  let i ← below mandates.length
  pure (mandates.getD i hourly)

/-- The cap of an asset and what is left of its budget in the window of marker `m`. -/
def room (s : State) (a : Asset) (m : Nat) : Nat × Nat :=
  match s.cfg.limit a with
  | some l => (l.cap, l.budget - (s.count a).cur m)
  | none => (10, 10)

/-- An operation near the limits as they stand. A plain one names the window of its time
and moves small amounts within what its budgets have left, so that most are accepted and
the counters move; a wild one takes each amount from a cap, from what a budget has left,
from one past either, and may name another window, an asset without a limit or an
authorization out of form. -/
def genCharge (wild : Bool) (s : State) (now : Nat) (table : Array Registration) (used : List Nat) (fresh : Nat) :
    G (Op × Array Registration × Nat) := do
  let c := s.cfg
  let w0 := if c.period = 0 then 0 else now / c.period
  let wr ← below 100
  let window := if c.period = 0 || !wild || wr < 80 then w0 else if wr < 90 then w0 + 1 else w0 - 1
  let m := c.mark window
  let leftN := c.budgetN - s.native.cur m
  let unit := match c.face with
    | some f => f.scale
    | none => u6
  let value ←
    if wild then oneOf [0, 1, 40 * unit, c.capN, c.capN + 1, leftN, leftN + 1]
    else oneOf [0, 0, 0, 0, 0, 1, unit, 3 * unit]
  let gas ← oneOf [0, 0, 0, 7, 1000]
  let mut legs : List (Asset × Nat) := []
  let nLegs ← oneOf [0, 1, 1, 2]
  for _ in [0:nLegs] do
    let a ← if wild then oneOf [1, 1, 2, 2, 4] else oneOf [1, 1, 2, 2, 2]
    let (cap, left) := room s a m
    let amount ←
      if wild then oneOf [0, cap / 2, cap - 1, cap, cap + 1, left, left + 1]
      else do
        let x ← oneOf [1, 1, 3, 7, 12, cap / 4]
        pure (min x left)
    legs := (a, amount) :: legs
  let mut regs : List Registration := []
  let mut table := table
  let mut fresh := fresh
  let nRegs ← oneOf [0, 0, 1, 1, 1, 2]
  for _ in [0:nRegs] do
    let again ← below 100
    let live := table.toList.filter (fun r => !used.contains r.digest)
    if wild && again < 30 && live.length > 0 then
      let i ← below live.length
      match live[i]? with
      | some r => regs := r :: regs
      | none => pure ()
    else
      let a ← oneOf [1, 1, 2]
      let (cap, left) := room s a m
      let wEnd := if c.period = 0 then now + 3600 else (window + 1) * c.period
      let value ←
        if wild then oneOf [1, cap / 2, cap, left, left + 1, 0]
        else do
          let x ← oneOf [1, 2, 5, 9, 14]
          pure (max 1 (min x left))
      let validBefore ←
        if wild then oneOf [now + 1, wEnd, wEnd, wEnd + 1, now, 0]
        else do
          let x ← oneOf [now + 1, now + 1, now + 60, now + 600, wEnd]
          pure (min x wEnd)
      let r : Registration := ⟨fresh, a, value, validBefore⟩
      fresh := fresh + 1
      table := table.push r
      regs := r :: regs
  -- payments into the venue, under a period only: the contract installs no venue without one
  let mut funds : List Funding := []
  if c.period != 0 then
    let nFunds ← oneOf [0, 0, 0, 1, 1, 2]
    for _ in [0:nFunds] do
      let a ← if wild then oneOf [3, 3, 3, 4] else pure 3
      let name ← oneOf [1, 1, 2, 3]
      let (cap, left) := room s a m
      let amount ←
        if wild then oneOf [0, cap / 2, cap, cap + 1, left, left + 1]
        else do
          let x ← oneOf [1, 2, 5, 9, 14, cap / 4]
          pure (max 1 (min x left))
      funds := ⟨name, a, amount⟩ :: funds
  let op : Op := { window := window, value := value, gas := gas, legs := legs.reverse, regs := regs.reverse,
                   funds := funds.reverse, allowed := true }
  return (op, table, fresh)

/-- A reclaim. A plain one is of a record that stands, at or after its end. A wild one is
of any authorization the history registered or tried to, now and then of one it never
saw, at, just before or after its end. Time never goes back, and a nonce the token called
used or cancelled stays so. -/
def genReclaim (wild : Bool) (s : State) (now : Nat) (table : Array Registration) (used : List (Nat × Nat))
    (fresh : Nat) : G (Nat × Nat × Registration × List (Nat × Nat)) := do
  let never : Registration := ⟨fresh + 1000, 1, 5, now⟩
  let standing := s.regs.filterMap (fun p => table.toList.find? (fun r => r.digest = p.1))
  let known ← below 100
  let i ← below table.size
  let j ← below standing.length
  let r : Registration :=
    if (!wild || known < 40) && standing.length > 0 then standing.getD j never
    else if known < 92 then table[i]?.getD never
    else never
  let p := if s.cfg.period = 0 then hour else s.cfg.period
  let t ←
    if wild then oneOf [now, r.validBefore, r.validBefore + 1, r.validBefore - 1, now + p]
    else oneOf [r.validBefore, r.validBefore, r.validBefore + 1]
  let now' := max now t
  let roll ← below 100
  match lookup r.digest used with
  | some word => return (now', word, r, used)
  | none =>
    let word := if roll < 6 then 1 else if roll < 10 then 2 else 0
    return (now', word, r, if word = 0 then used else (r.digest, word) :: used)

/-- A venue's refund. A plain one is of a record with something in it, of its sum, its part
or less; a wild one of any record, or of a name never paid, of the sum and one past it, the
part and one past it, one unit or nothing. -/
def genRet (wild : Bool) (s : State) : G (Nat × Key) := do
  let stranger ← below 100
  let pool := if wild then s.recs else s.recs.filter (fun p => p.2.sum > 0)
  let i ← below pool.length
  match pool[i]? with
  | some (k, r) =>
    if wild && stranger < 15 then
      pure (5, (7, 3))
    else
      let x ←
        if wild then oneOf [r.sum, r.sum + 1, r.part, r.part + 1, 1, 0, r.sum / 2]
        else oneOf [r.sum, r.part, r.sum / 2, 1]
      pure (x, k)
  | none => pure (5, (7, 3))

def history (n : Nat) : G (List Step) := do
  let mut s := init
  let mut now := t0
  let mut table : Array Registration := #[]
  let mut used : List (Nat × Nat) := []
  let mut fresh := 1
  let mut out : Array Step := #[]
  for _ in [0:n] do
    let dt ← oneOf [0, 0, 0, 0, 1, 1, 30, 30, 600, 3600, 3617, 86400]
    now := now + dt
    let roll ← below 100
    let wild := (← below 100) < 30
    let mut st : Step := .uninstall
    if !s.installed then
      if roll < 5 then
        let (o, table', fresh') ← genCharge wild s now table (used.map (·.1)) fresh
        table := table'
        fresh := fresh'
        st := .charge now o
      else if s.epoch > 0 && roll < 70 then
        st := .carry (← pickMandate)
      else
        st := .install (← pickMandate)
    else if roll < 4 then
      st := .uninstall
    else if roll < 6 then
      st := .install (← pickMandate)
    else if roll < 34 && table.size > 0 then
      let (now', word, r, used') ← genReclaim wild s now table used fresh
      now := now'
      used := used'
      st := .reclaim now word r
    else if roll < 46 && (s.recs.length > 0 || wild) then
      let (x, k) ← genRet wild s
      st := .ret x k
    else
      let (o, table', fresh') ← genCharge wild s now table (used.map (·.1)) fresh
      table := table'
      fresh := fresh'
      st := .charge now o
    match step s (st.action s) with
    | some s' => s := s'
    | none => pure ()
    out := out.push st
  return out.toList

/-- How many histories come from the seed, and how long each is. -/
def generated : Nat := 40
def steps : Nat := 36

def fromSeed : List (String × List Step) :=
  (List.range generated).map fun i =>
    ("from the seed, number " ++ toString (i + 1), ((history steps).run ⟨2026122600 + i⟩).1)

def corpus : List String :=
  [ "# The mandate's accounting: histories, and what the model answers after each step.",
    "# Printed by `lake exe corpus` in verification/accounting; not edited by hand. The lines",
    "# are explained in docs/ACCOUNTING_MODEL.md." ] ++
  (byHand ++ fromSeed).flatMap (fun p => render p.1 p.2)

end Corpus

def main : IO UInt32 := do
  for line in Corpus.corpus do
    IO.println line
  -- a history out of form is the generator's fault, and no file to replay
  return if Corpus.corpus.any (·.startsWith "!") then 1 else 0
