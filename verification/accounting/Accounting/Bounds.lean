import Accounting.Accepted

/-!
P1 and P2 of the specification: in every reachable state no count of a period passes its
budget and no total passes its limit.
-/
namespace Accounting

/-- The asset's budget, 0 where it has no limit. -/
def Config.budget (c : Config) (a : Asset) : Nat :=
  match c.limit a with
  | some l => l.budget
  | none => 0

theorem legsOf_eq_zero {a : Asset} : ∀ {l : List (Asset × Nat)}, a ∉ l.map (·.1) → legsOf a l = 0
  | [], _ => rfl
  | (b, n) :: t, h => by
    simp only [List.map_cons, List.mem_cons, not_or] at h
    have := legsOf_eq_zero (l := t) h.2
    have hne : ¬ b = a := fun e => h.1 e.symm
    simp [legsOf, this, hne]

theorem regsOf_eq_zero {a : Asset} : ∀ {l : List Registration}, a ∉ l.map (·.token) → regsOf a l = 0
  | [], _ => rfl
  | r :: t, h => by
    simp only [List.map_cons, List.mem_cons, not_or] at h
    have := regsOf_eq_zero (l := t) h.2
    have hne : ¬ r.token = a := fun e => h.1 e.symm
    simp [regsOf, this, hne]

theorem fundsOf_eq_zero {a : Asset} : ∀ {l : List Funding}, a ∉ l.map (·.token) → fundsOf a l = 0
  | [], _ => rfl
  | f :: t, h => by
    simp only [List.map_cons, List.mem_cons, not_or] at h
    have := fundsOf_eq_zero (l := t) h.2
    have hne : ¬ f.token = a := fun e => h.1 e.symm
    simp [fundsOf, this, hne]

/-- An operation moves nothing of an asset it does not charge. -/
theorem metered_eq_zero {op : Op} {a : Asset} (h : a ∉ op.touched) : op.metered a = 0 := by
  simp only [Op.touched, List.mem_append, not_or] at h
  simp [Op.metered, legsOf_eq_zero h.1.1, regsOf_eq_zero h.1.2, fundsOf_eq_zero h.2]

/-- P1 and P2 as one invariant. -/
def Bounded (s : State) : Prop :=
  s.native.spent ≤ s.cfg.budgetN ∧ s.totalSpentN ≤ s.cfg.totalN ∧
  ∀ a, (s.count a).spent ≤ s.cfg.budget a ∧ s.totalSpent a ≤ s.cfg.total a

theorem bounded_init : Bounded init := by
  refine ⟨Nat.le_refl _, Nat.le_refl _, fun a => ⟨Nat.zero_le _, Nat.zero_le _⟩⟩

theorem bounded_charge {s : State} {now : Nat} {op : Op} (hb : Bounded s) (h : ChargeOk s now op) :
    Bounded (applyCharge s op) := by
  obtain ⟨hn, ht, ha⟩ := hb
  obtain ⟨-, -, -, -, -, -, -, hbud, htot, hassets, -, -⟩ := h
  refine ⟨hbud, ?_, fun a => ⟨?_, ?_⟩⟩
  · show (if s.cfg.totalN = 0 then s.totalSpentN else s.totalSpentN + op.chargeN s.cfg) ≤ s.cfg.totalN
    split <;> omega
  · show (if a ∈ op.touched then (⟨(s.count a).cur (s.cfg.mark op.window) + op.metered a, s.cfg.mark op.window⟩ : Count)
        else s.count a).spent ≤ s.cfg.budget a
    split
    · next hin =>
      have := hassets a hin
      unfold AssetOk at this
      unfold Config.budget
      split at this
      · exact this.elim
      · next l hl => simp only [hl]; exact this.2.1
    · exact (ha a).1
  · have hle : (applyCharge s op).totalSpent a ≤
        (if s.cfg.total a = 0 then s.totalSpent a else s.totalSpent a + op.metered a) := by
      unfold applyCharge Op.metered
      dsimp only
      by_cases hc : s.cfg.total a = 0 <;> simp only [hc, ↓reduceIte] <;> omega
    refine Nat.le_trans hle ?_
    show (if s.cfg.total a = 0 then s.totalSpent a else s.totalSpent a + op.metered a) ≤ s.cfg.total a
    split
    · exact (ha a).2
    · next hne =>
      by_cases hin : a ∈ op.touched
      · have := hassets a hin
        unfold AssetOk at this
        unfold Config.total at hne ⊢
        split at this
        · exact this.elim
        · next l hl => simp only [hl] at hne ⊢; omega
      · have := (ha a).2; rw [metered_eq_zero hin]; omega

/-- A reclaim raises no counter, whatever it gives back. -/
theorem reclaim_lowers (s : State) (g : Digest) (r : Reg) :
    (applyReclaim s g r).native.spent ≤ s.native.spent ∧ (applyReclaim s g r).totalSpentN ≤ s.totalSpentN ∧
    ∀ a, ((applyReclaim s g r).count a).spent ≤ (s.count a).spent ∧
      (applyReclaim s g r).totalSpent a ≤ s.totalSpent a := by
  unfold applyReclaim
  dsimp only
  refine ⟨?_, ?_, fun a => ⟨?_, ?_⟩⟩ <;> split <;> first | exact Nat.sub_le _ _ | exact Nat.le_refl _

theorem bounded_reclaim {s : State} {g : Digest} {r : Reg} (hb : Bounded s) : Bounded (applyReclaim s g r) := by
  obtain ⟨hn, ht, ha⟩ := hb
  obtain ⟨ln, lt, la⟩ := reclaim_lowers s g r
  exact ⟨Nat.le_trans ln hn, Nat.le_trans lt ht,
    fun a => ⟨Nat.le_trans (la a).1 (ha a).1, Nat.le_trans (la a).2 (ha a).2⟩⟩

/-- A return raises no counter either, whatever it gives back. -/
theorem ret_lowers (s : State) (k : Key) (r : Rec) (x : Nat) :
    (applyRet s k r x).native.spent ≤ s.native.spent ∧ (applyRet s k r x).totalSpentN ≤ s.totalSpentN ∧
    ∀ a, ((applyRet s k r x).count a).spent ≤ (s.count a).spent ∧
      (applyRet s k r x).totalSpent a ≤ s.totalSpent a := by
  unfold applyRet
  dsimp only
  refine ⟨?_, ?_, fun a => ⟨?_, ?_⟩⟩ <;> split <;> first | exact Nat.sub_le _ _ | exact Nat.le_refl _

theorem bounded_ret {s : State} {k : Key} {r : Rec} {x : Nat} (hb : Bounded s) : Bounded (applyRet s k r x) := by
  obtain ⟨hn, ht, ha⟩ := hb
  obtain ⟨ln, lt, la⟩ := ret_lowers s k r x
  exact ⟨Nat.le_trans ln hn, Nat.le_trans lt ht,
    fun a => ⟨Nat.le_trans (la a).1 (ha a).1, Nat.le_trans (la a).2 (ha a).2⟩⟩

theorem bounded_fresh (s : State) (c : Config) : Bounded (fresh s c) :=
  ⟨Nat.zero_le _, Nat.zero_le _, fun _ => ⟨Nat.zero_le _, Nat.zero_le _⟩⟩

theorem bounded_carry (s : State) (c : Config) (p : State) : Bounded (applyCarry s c p) := by
  refine ⟨?_, ?_, fun a => ⟨?_, ?_⟩⟩
  · show (if c.period = p.cfg.period ∧ c.face = p.cfg.face then
        (⟨min p.native.spent c.budgetN, p.native.seen⟩ : Count) else ⟨0, 0⟩).spent ≤ c.budgetN
    split
    · exact Nat.min_le_right _ _
    · exact Nat.zero_le _
  · show (if c.totalN ≠ 0 ∧ p.cfg.totalN ≠ 0 then min p.totalSpentN c.totalN else 0) ≤ c.totalN
    split
    · exact Nat.min_le_right _ _
    · exact Nat.zero_le _
  · show (match c.limit a with
        | some l => if c.period = p.cfg.period then (⟨min (p.count a).spent l.budget, (p.count a).seen⟩ : Count) else ⟨0, 0⟩
        | none => ⟨0, 0⟩).spent ≤ c.budget a
    unfold Config.budget
    split
    · next l hl =>
      split
      · exact Nat.min_le_right _ _
      · exact Nat.zero_le _
    · exact Nat.zero_le _
  · show (if c.total a ≠ 0 ∧ p.cfg.total a ≠ 0 then min (p.totalSpent a) (c.total a) else 0) ≤ c.total a
    split
    · exact Nat.min_le_right _ _
    · exact Nat.zero_le _

theorem bounded_step (s : State) (a : Action) (s' : State) (hb : Bounded s) (h : Accepted s a s') :
    Bounded s' := by
  cases h with
  | charge hc => exact bounded_charge hb hc
  | reclaim _ _ => exact bounded_reclaim hb
  | ret _ _ => exact bounded_ret hb
  | install _ _ => exact bounded_fresh s _
  | carry _ _ _ => exact bounded_carry s _ _
  | uninstall _ => exact hb

/-- **P1.** In every reachable state no count of a period passes its budget. -/
theorem period_counts_within_budget {s : State} (h : Reachable s) :
    s.native.spent ≤ s.cfg.budgetN ∧ ∀ a, (s.count a).spent ≤ s.cfg.budget a := by
  have := invariant_reachable bounded_init bounded_step h
  exact ⟨this.1, fun a => (this.2.2 a).1⟩

/-- **P2.** In every reachable state no total passes its limit; one that is not kept stays 0. -/
theorem totals_within_limit {s : State} (h : Reachable s) :
    s.totalSpentN ≤ s.cfg.totalN ∧ ∀ a, s.totalSpent a ≤ s.cfg.total a := by
  have := invariant_reachable bounded_init bounded_step h
  exact ⟨this.2.1, fun a => (this.2.2 a).2⟩

end Accounting
