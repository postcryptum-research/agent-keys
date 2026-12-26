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
def lookup {β : Type} (k : Nat) : List (Nat × β) → Option β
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

structure State where
  installed : Bool
  epoch : Nat
  cfg : Config
  native : Count
  totalSpentN : Nat
  count : Asset → Count
  totalSpent : Asset → Nat
  regs : List (Digest × Reg)

/-- An x402 registration, a leg of an operation. -/
structure Registration where
  digest : Digest
  token : Asset
  value : Nat
  validBefore : Nat
  deriving DecidableEq, Repr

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
  /-- every rule outside the accounting passes -/
  allowed : Bool
  deriving Repr

def legsOf (a : Asset) : List (Asset × Nat) → Nat
  | [] => 0
  | (b, n) :: t => (if b = a then n else 0) + legsOf a t

def regsOf (a : Asset) : List Registration → Nat
  | [] => 0
  | r :: t => (if r.token = a then r.value else 0) + regsOf a t

/-- What the operation moves of `a`: `M[a]` of the specification. -/
def Op.metered (op : Op) (a : Asset) : Nat := legsOf a op.legs + regsOf a op.regs

/-- The assets the operation charges. -/
def Op.touched (op : Op) : List Asset := op.legs.map (·.1) ++ op.regs.map (·.token)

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
  (op.regs.map (·.digest)).Nodup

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
    regs := mkRegs m op.regs ++ s.regs }

def erase {β : Type} (k : Nat) : List (Nat × β) → List (Nat × β)
  | [] => []
  | (j, v) :: t => if j = k then t else (j, v) :: erase k t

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

def fresh (s : State) (c : Config) : State :=
  { installed := true, epoch := s.epoch, cfg := c, native := ⟨0, 0⟩, totalSpentN := 0,
    count := fun _ => ⟨0, 0⟩, totalSpent := fun _ => 0, regs := [] }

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
    count := fun _ => ⟨0, 0⟩, totalSpent := fun _ => 0, regs := [] }

def Reachable (s : State) : Prop := ∃ h : List Action, s = run init h

end Accounting
