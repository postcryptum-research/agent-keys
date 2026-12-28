/-
The accounting of one mandate as a state machine: the limits an owner installs, the
counters the policy keeps, and every transition that moves a counter.

Written from `docs/ACCOUNTING_SPEC.md` (sections 2 to 6, with the corrections of its
section 10.2), not from the Solidity sources. Amounts are natural numbers; `Widths.lean`
says why no accepted transition leaves the widths the contract stores them in.

Left out, as the specification leaves them out: the venue decoders, the allow-list and the
payee lists, signatures, paymasters (a bill is one more metered amount of its token), the
gas price ceiling. An operation carries one flag, `allowed`, for all of those rules.
-/
namespace Accounting

/-- A limited asset: an ERC-20 token, or one id of an ERC-6909 contract. -/
abbrev Asset := Nat
/-- The EIP-712 digest of an x402 authorization. -/
abbrev Digest := Nat
/-- The key of a venue's record (#674, #673), the contract's `paid[p]`: the venue's call
(the call's hash for a job, the channel for a channel, bound to the venue by the decoder)
and the token paid. -/
abbrev Key := Nat × Asset

/-- The limits of one asset. `total = 0`: no total over the mandate's life. -/
structure Limit where
  cap : Nat
  budget : Nat
  total : Nat
  x402 : Bool
  deriving DecidableEq, Repr

/-- The ERC-20 that moves the native balance, and its decimals. -/
structure Face where
  token : Asset
  decimals : Nat
  deriving DecidableEq, Repr

/-- One unit of the face is `scale` wei. -/
def Face.scale (f : Face) : Nat := 10 ^ (18 - f.decimals)

/-- What the owner installs. `period = 0`: a budget is for the mandate's life.
`totalN = 0`: no native total. -/
structure Config where
  validAfter : Nat
  validUntil : Nat
  period : Nat
  capN : Nat
  budgetN : Nat
  totalN : Nat
  face : Option Face
  limits : List (Asset × Limit)
  deriving DecidableEq, Repr

/-- The first entry under a key. -/
def lookup {α β : Type} [DecidableEq α] (k : α) : List (α × β) → Option β
  | [] => none
  | (j, v) :: t => if j = k then some v else lookup k t

def Config.limit (c : Config) (a : Asset) : Option Limit := lookup a c.limits

/-- The asset's total, 0 where it has none or has no limit at all. -/
def Config.total (c : Config) (a : Asset) : Nat :=
  match c.limit a with
  | some l => l.total
  | none => 0

/-- The wei one unit of `a` counts for on the native side: the face's scale, 0 for any other asset. -/
def Config.scaleOf (c : Config) (a : Asset) : Nat :=
  match c.face with
  | some f => if f.token = a then f.scale else 0
  | none => 0

/-- A count of a period and the window it counts for. The marker is the window's index
plus one; 0 says no window was seen, and is the only marker without a period. -/
structure Count where
  spent : Nat
  seen : Nat
  deriving DecidableEq, Repr

/-- The record of a registered x402 authorization. -/
structure Reg where
  token : Asset
  value : Nat
  validBefore : Nat
  chargedIn : Nat
  deriving DecidableEq, Repr

/-- The record of what the mandate charged into a venue under one name (#674, #673): the
sum of it, the part charged in the latest period, and that period's marker. -/
structure Rec where
  token : Asset
  sum : Nat
  part : Nat
  period : Nat
  deriving DecidableEq, Repr

structure State where
  installed : Bool
  epoch : Nat
  cfg : Config
  native : Count
  totalSpentN : Nat
  count : Asset → Count
  totalSpent : Asset → Nat
  regs : List (Digest × Reg)
  recs : List (Key × Rec)

/-- An x402 registration, a leg of an operation. -/
structure Registration where
  digest : Digest
  token : Asset
  value : Nat
  validBefore : Nat
  deriving DecidableEq, Repr

/-- A funding, a leg of an operation: a call the decoder judges as taking what the
operation approved, which is charged as the approval and recorded under the name. -/
structure Funding where
  name : Nat
  token : Asset
  amount : Nat
  deriving DecidableEq, Repr

/-- The record a funding writes to: the call and the token. -/
def Funding.key (f : Funding) : Key := (f.name, f.token)

/-- An operation of the agent's, as the accounting sees it. -/
structure Op where
  /-- the window it names -/
  window : Nat
  /-- the native value its calls send -/
  value : Nat
  /-- the gas the account pays itself, at the operation's own price; 0 under a paymaster -/
  gas : Nat
  /-- metered amounts: transfers, approvals, orders, a paymaster's bill -/
  legs : List (Asset × Nat)
  regs : List Registration
  /-- the approvals venues take as fundings, recorded under their names -/
  funds : List Funding
  /-- every rule outside the accounting passes -/
  allowed : Bool
  deriving Repr

def legsOf (a : Asset) : List (Asset × Nat) → Nat
  | [] => 0
  | (b, n) :: t => (if b = a then n else 0) + legsOf a t

def regsOf (a : Asset) : List Registration → Nat
  | [] => 0
  | r :: t => (if r.token = a then r.value else 0) + regsOf a t

def fundsOf (a : Asset) : List Funding → Nat
  | [] => 0
  | f :: t => (if f.token = a then f.amount else 0) + fundsOf a t

/-- What the operation moves of `a`: `M[a]` of the specification. -/
def Op.metered (op : Op) (a : Asset) : Nat := legsOf a op.legs + regsOf a op.regs + fundsOf a op.funds

/-- The assets the operation charges. -/
def Op.touched (op : Op) : List Asset :=
  op.legs.map (·.1) ++ op.regs.map (·.token) ++ op.funds.map (·.token)

/-- The marker of the window an operation names. -/
def Config.mark (c : Config) (w : Nat) : Nat := if c.period = 0 then 0 else w + 1

/-- A period count as the window of marker `m` sees it. -/
def Count.cur (c : Count) (m : Nat) : Nat := if c.seen = m then c.spent else 0

/-- `F`: what the operation moves of the face, in wei. -/
def Op.faceAmount (op : Op) (c : Config) : Nat :=
  match c.face with
  | some f => op.metered f.token * f.scale
  | none => 0

/-- `chargeN`: the value, the face's amount and the gas the account pays. -/
def Op.chargeN (op : Op) (c : Config) : Nat := op.value + op.faceAmount c + op.gas

/-! ## Guards -/

def Limit.WF (period : Nat) (l : Limit) : Prop :=
  l.cap < 2 ^ 128 ∧ l.budget < 2 ^ 128 ∧ l.total < 2 ^ 128 ∧
  (l.total ≠ 0 → 0 < period ∧ l.budget ≤ l.total)

instance (period : Nat) (l : Limit) : Decidable (l.WF period) := by
  unfold Limit.WF; infer_instance

def Config.FaceOk (c : Config) : Prop :=
  match c.face with
  | none => True
  | some f => f.decimals ≤ 18 ∧ (c.limit f.token).isSome = true

instance (c : Config) : Decidable c.FaceOk := by
  unfold Config.FaceOk; split <;> infer_instance

/-- The configuration is within the ranges of the specification's section 2. -/
def Config.WF (c : Config) : Prop :=
  c.validAfter < c.validUntil ∧ c.validUntil < 2 ^ 48 ∧ c.period < 2 ^ 32 ∧
  c.capN < 2 ^ 128 ∧ c.budgetN < 2 ^ 128 ∧ c.totalN < 2 ^ 128 ∧
  (c.totalN ≠ 0 → 0 < c.period ∧ c.budgetN ≤ c.totalN) ∧
  c.FaceOk ∧ ∀ p ∈ c.limits, p.2.WF c.period

instance (c : Config) : Decidable c.WF := by
  unfold Config.WF; infer_instance

/-- With a period: the clock is in the window named, that window, cut to the mandate's,
is longer than one second (D4), and its last second is before the last that 48 bits hold
(D8). -/
def WindowOk (c : Config) (now w : Nat) : Prop :=
  c.period = 0 ∨
    (now / c.period = w ∧
      max c.validAfter (w * c.period) < min c.validUntil ((w + 1) * c.period - 1) ∧
      (w + 1) * c.period < 2 ^ 48)

instance (c : Config) (now w : Nat) : Decidable (WindowOk c now w) := by
  unfold WindowOk; infer_instance

/-- Guard 9 of a charge, for one asset the operation charges. -/
def AssetOk (s : State) (op : Op) (a : Asset) : Prop :=
  match s.cfg.limit a with
  | none => False
  | some l =>
    op.metered a ≤ l.cap ∧
    (s.count a).cur (s.cfg.mark op.window) + op.metered a ≤ l.budget ∧
    (l.total = 0 ∨ s.totalSpent a + op.metered a ≤ l.total)

instance (s : State) (op : Op) (a : Asset) : Decidable (AssetOk s op a) := by
  unfold AssetOk; split <;> infer_instance

def Config.x402 (c : Config) (a : Asset) : Bool :=
  match c.limit a with
  | some l => l.x402
  | none => false

/-- The guards of a registration beyond those of its charge (4.3, with D2). -/
def RegOk (s : State) (op : Op) (r : Registration) : Prop :=
  s.cfg.x402 r.token = true ∧ 0 < r.value ∧ r.value < 2 ^ 128 ∧
  r.validBefore ≠ 0 ∧ r.validBefore < 2 ^ 48 ∧
  (s.cfg.period = 0 ∨ r.validBefore ≤ (op.window + 1) * s.cfg.period) ∧
  r.digest ∉ s.regs.map (·.1)

instance (s : State) (op : Op) (r : Registration) : Decidable (RegOk s op r) := by
  unfold RegOk; infer_instance

def erase {α β : Type} [DecidableEq α] (k : α) : List (α × β) → List (α × β)
  | [] => []
  | (j, v) :: t => if j = k then t else (j, v) :: erase k t

/-- The record after a funding of `f` in the window of marker `m`: a new charge adds to
the sum, and to the part where the period is the same, else starts it. -/
def fundRec (m : Nat) (recs : List (Key × Rec)) (f : Funding) : List (Key × Rec) :=
  match lookup f.key recs with
  | some r => (f.key, ⟨f.token, r.sum + f.amount, (if r.period = m then r.part + f.amount else f.amount), m⟩) :: erase f.key recs
  | none => (f.key, ⟨f.token, f.amount, f.amount, m⟩) :: recs

def fundRecs (m : Nat) (recs : List (Key × Rec)) : List Funding → List (Key × Rec)
  | [] => recs
  | f :: t => fundRecs m (fundRec m recs f) t

/-- The guard of one funding beyond those of its charge: the record's sum, which the
contract keeps in 128 bits, within them after it. -/
def FundFits (recs : List (Key × Rec)) (f : Funding) : Prop :=
  match lookup f.key recs with
  | some r => r.sum + f.amount < 2 ^ 128
  | none => f.amount < 2 ^ 128

instance (recs : List (Key × Rec)) (f : Funding) : Decidable (FundFits recs f) := by
  unfold FundFits; split <;> infer_instance

/-- The guards of an operation's fundings: each a token with a limit (and, outside the
model, without a payee list), each of something (D9: an approval of nothing admits no
call), and each within the width, checked one after the other against the records the
ones before it leave, as the contract books them: two payments under one key in an
operation add up in one record. -/
def FundsOk (c : Config) (m : Nat) : List (Key × Rec) → List Funding → Prop
  | _, [] => True
  | recs, f :: t =>
    (c.limit f.token).isSome = true ∧ 0 < f.amount ∧ FundFits recs f ∧ FundsOk c m (fundRec m recs f) t

instance decFundsOk (c : Config) (m : Nat) :
    (recs : List (Key × Rec)) → (fs : List Funding) → Decidable (FundsOk c m recs fs)
  | _, [] => isTrue trivial
  | recs, f :: t =>
    have : ∀ l, Decidable (FundsOk c m l t) := fun l => decFundsOk c m l t
    by show Decidable ((c.limit f.token).isSome = true ∧ _ ∧ FundFits recs f ∧ _); exact inferInstance

/-- The guard of a charge (4.1, with D3, D4 and D8). -/
def ChargeOk (s : State) (now : Nat) (op : Op) : Prop :=
  s.installed = true ∧ s.cfg.validAfter ≤ now ∧ now ≤ s.cfg.validUntil ∧
  s.native.seen ≤ s.cfg.mark op.window ∧ WindowOk s.cfg now op.window ∧
  op.allowed = true ∧
  op.value + op.faceAmount s.cfg ≤ s.cfg.capN ∧
  s.native.cur (s.cfg.mark op.window) + op.chargeN s.cfg ≤ s.cfg.budgetN ∧
  (s.cfg.totalN = 0 ∨ s.totalSpentN + op.chargeN s.cfg ≤ s.cfg.totalN) ∧
  (∀ a ∈ op.touched, AssetOk s op a) ∧
  (∀ r ∈ op.regs, RegOk s op r) ∧
  (op.regs.map (·.digest)).Nodup ∧
  FundsOk s.cfg (s.cfg.mark op.window) s.recs op.funds

instance (s : State) (now : Nat) (op : Op) : Decidable (ChargeOk s now op) := by
  unfold ChargeOk; infer_instance

/-- The guard of a reclaim (4.4, with D1): a record of the current installation, past its
`validBefore`, its nonce not used; and the token's count of the period holds the refund
where it is to give it back. -/
def ReclaimOk (s : State) (now : Nat) (used : Bool) (r : Reg) : Prop :=
  s.installed = true ∧ r.validBefore ≤ now ∧ used = false ∧
  ((s.count r.token).seen = r.chargedIn → r.value ≤ (s.count r.token).spent)

instance (s : State) (now : Nat) (used : Bool) (r : Reg) : Decidable (ReclaimOk s now used r) := by
  unfold ReclaimOk; infer_instance

/-- The guard of a carry beyond that of an install (4.8, with D5 and D8): the predecessor
has ended, and a carried native window ends within 48-bit time and starts before the
mandate ends. -/
def CarryOk (c : Config) (p : State) : Prop :=
  p.installed = false ∧
  (c.period = p.cfg.period → c.face = p.cfg.face → p.native.seen ≠ 0 →
    p.native.seen * c.period < 2 ^ 48 ∧ (p.native.seen - 1) * c.period < c.validUntil)

instance (c : Config) (p : State) : Decidable (CarryOk c p) := by
  unfold CarryOk; infer_instance

/-! ## Effects -/

/-- The records an operation's registrations leave, charged in the window of marker `m`. -/
def mkRegs (m : Nat) (l : List Registration) : List (Digest × Reg) :=
  l.map (fun r => (r.digest, ⟨r.token, r.value, r.validBefore, m⟩))

def applyCharge (s : State) (op : Op) : State :=
  let m := s.cfg.mark op.window
  { s with
    native := ⟨s.native.cur m + op.chargeN s.cfg, m⟩
    totalSpentN := if s.cfg.totalN = 0 then s.totalSpentN else s.totalSpentN + op.chargeN s.cfg
    count := fun a => if a ∈ op.touched then ⟨(s.count a).cur m + op.metered a, m⟩ else s.count a
    totalSpent := fun a => if s.cfg.total a = 0 then s.totalSpent a else s.totalSpent a + op.metered a
    regs := mkRegs m op.regs ++ s.regs
    recs := fundRecs m s.recs op.funds }

def applyReclaim (s : State) (g : Digest) (r : Reg) : State :=
  let n := r.value * s.cfg.scaleOf r.token
  { s with
    count := fun a =>
      if a = r.token ∧ (s.count a).seen = r.chargedIn then ⟨(s.count a).spent - r.value, (s.count a).seen⟩
      else s.count a
    totalSpent := fun a =>
      if a = r.token ∧ s.cfg.total a ≠ 0 then s.totalSpent a - min r.value (s.totalSpent a)
      else s.totalSpent a
    native :=
      if s.native.seen = r.chargedIn then ⟨s.native.spent - min n s.native.spent, s.native.seen⟩
      else s.native
    totalSpentN :=
      if s.cfg.totalN ≠ 0 then s.totalSpentN - min n s.totalSpentN else s.totalSpentN
    regs := erase g s.regs }

/-- What a return of `x`, the measured growth of the account's balance, gives back of the
record: at most its sum. -/
def Rec.back (r : Rec) (x : Nat) : Nat := min x r.sum

/-- What of it the period's count gives back: at most the part charged in the period. -/
def Rec.backPart (r : Rec) (x : Nat) : Nat := min (r.back x) r.part

/-- The record after a return of `x`: it keeps what has not returned. A record whose sum
reaches 0 stays, and returns nothing more; it keeps its token for the name. -/
def Rec.after (r : Rec) (x : Nat) : Rec :=
  { token := r.token
    sum := r.sum - r.back x
    part := r.part - r.backPart x
    period := r.period }

/-- The guard of a venue's refund (4.12): a mandate stands, and something comes back,
`min x sum > 0`: a record of nothing and a balance that did not grow are refused
(`NothingPaid`, `NothingCameBack`). -/
def RetOk (s : State) (r : Rec) (x : Nat) : Prop := s.installed = true ∧ 0 < r.back x

instance (s : State) (r : Rec) (x : Nat) : Decidable (RetOk s r x) := by unfold RetOk; infer_instance

/-- A venue's refund under the key `k` of the record `r` (4.12; #674, step 4; #673,
section 3): `x` is the measured growth of the account's balance of the token, an input as
the token's word `used` is at a reclaim. What returns, `r.back x`, goes to the total in
full and to the period's count by at most the part charged in it, `r.backPart x`, while
the token's marker is still that period; the native side as at a reclaim, in wei, each
clamped as `_refund` clamps. -/
def applyRet (s : State) (k : Key) (r : Rec) (x : Nat) : State :=
  let n := r.back x * s.cfg.scaleOf r.token
  let nc := r.backPart x * s.cfg.scaleOf r.token
  { s with
    count := fun a =>
      if a = r.token ∧ (s.count a).seen = r.period then ⟨(s.count a).spent - r.backPart x, (s.count a).seen⟩
      else s.count a
    totalSpent := fun a =>
      if a = r.token ∧ s.cfg.total a ≠ 0 then s.totalSpent a - min (r.back x) (s.totalSpent a)
      else s.totalSpent a
    native :=
      if s.native.seen = r.period then ⟨s.native.spent - min nc s.native.spent, s.native.seen⟩
      else s.native
    totalSpentN :=
      if s.cfg.totalN ≠ 0 then s.totalSpentN - min n s.totalSpentN else s.totalSpentN
    recs := (k, r.after x) :: erase k s.recs }

def fresh (s : State) (c : Config) : State :=
  { installed := true, epoch := s.epoch, cfg := c, native := ⟨0, 0⟩, totalSpentN := 0,
    count := fun _ => ⟨0, 0⟩, totalSpent := fun _ => 0, regs := [], recs := [] }

def applyCarry (s : State) (c : Config) (p : State) : State :=
  { fresh s c with
    count := fun a =>
      match c.limit a with
      | some l => if c.period = p.cfg.period then ⟨min (p.count a).spent l.budget, (p.count a).seen⟩ else ⟨0, 0⟩
      | none => ⟨0, 0⟩
    native :=
      if c.period = p.cfg.period ∧ c.face = p.cfg.face then ⟨min p.native.spent c.budgetN, p.native.seen⟩
      else ⟨0, 0⟩
    totalSpentN := if c.totalN ≠ 0 ∧ p.cfg.totalN ≠ 0 then min p.totalSpentN c.totalN else 0
    totalSpent := fun a =>
      if c.total a ≠ 0 ∧ p.cfg.total a ≠ 0 then min (p.totalSpent a) (c.total a) else 0 }

/-! ## The machine -/

inductive Action where
  /-- an operation of the agent's, included at `now` -/
  | charge (now : Nat) (op : Op)
  /-- `x402Reclaim` of the digest at `now`; `used` is the token's word on the nonce -/
  | reclaim (now : Nat) (used : Bool) (g : Digest)
  /-- the policy's return under the name `k`; `x` is what the account's balance grew by -/
  | ret (x : Nat) (k : Key)
  | install (c : Config)
  /-- an install that names an ended installation, which answers `p` -/
  | carry (c : Config) (p : State)
  | uninstall

/-- One transition. `none`: refused. -/
def step (s : State) : Action → Option State
  | .charge now op => if ChargeOk s now op then some (applyCharge s op) else none
  | .reclaim now used g =>
    match lookup g s.regs with
    | none => none
    | some r => if ReclaimOk s now used r then some (applyReclaim s g r) else none
  | .ret x k =>
    match lookup k s.recs with
    | none => none
    | some r => if RetOk s r x then some (applyRet s k r x) else none
  | .install c => if s.installed = false ∧ c.WF then some (fresh s c) else none
  | .carry c p => if s.installed = false ∧ c.WF ∧ CarryOk c p then some (applyCarry s c p) else none
  | .uninstall => if s.installed = true then some { s with installed := false, epoch := s.epoch + 1 } else none

/-- A refused transition changes nothing (assumption 2 of the specification). -/
def next (s : State) (a : Action) : State := (step s a).getD s

def run (s : State) : List Action → State
  | [] => s
  | a :: t => run (next s a) t

def noConfig : Config :=
  { validAfter := 0, validUntil := 0, period := 0, capN := 0, budgetN := 0, totalN := 0, face := none, limits := [] }

/-- An id before its first install. -/
def init : State :=
  { installed := false, epoch := 0, cfg := noConfig, native := ⟨0, 0⟩, totalSpentN := 0,
    count := fun _ => ⟨0, 0⟩, totalSpent := fun _ => 0, regs := [], recs := [] }

def Reachable (s : State) : Prop := ∃ h : List Action, s = run init h

end Accounting
