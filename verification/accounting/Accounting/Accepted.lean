import Accounting.Model

/-!
What it is for a transition to be accepted, stated as a relation apart from the function
that runs it, and the proof that the two agree. P3 of the specification follows: a
transition is refused exactly where no guard-passing successor exists, and a refused
transition leaves the state as it was.
-/
namespace Accounting

/-- `Accepted s a s'`: the guard of `a` holds in `s`, and `s'` is its effect. -/
inductive Accepted (s : State) : Action → State → Prop where
  | charge {now : Nat} {op : Op} : ChargeOk s now op → Accepted s (.charge now op) (applyCharge s op)
  | reclaim {now : Nat} {used : Bool} {g : Digest} {r : Reg} :
      lookup g s.regs = some r → ReclaimOk s now used r →
      Accepted s (.reclaim now used g) (applyReclaim s g r)
  | ret {x : Nat} {k : Key} {r : Rec} :
      lookup k s.recs = some r → RetOk s r x → Accepted s (.ret x k) (applyRet s k r x)
  | install {c : Config} : s.installed = false → c.WF → Accepted s (.install c) (fresh s c)
  | carry {c : Config} {p : State} : s.installed = false → c.WF → CarryOk c p →
      Accepted s (.carry c p) (applyCarry s c p)
  | uninstall : s.installed = true →
      Accepted s .uninstall { s with installed := false, epoch := s.epoch + 1 }

/-- The function that runs a transition accepts exactly what the relation accepts. -/
theorem step_eq_some {s : State} {a : Action} {s' : State} : step s a = some s' ↔ Accepted s a s' := by
  constructor
  · intro h
    cases a with
    | charge now op =>
      simp only [step] at h
      split at h
      · next hc => cases h; exact .charge hc
      · cases h
    | reclaim now used g =>
      simp only [step] at h
      split at h
      · cases h
      · next r hr =>
        split at h
        · next hc => cases h; exact .reclaim hr hc
        · cases h
    | ret x k =>
      simp only [step] at h
      split at h
      · cases h
      · next r hr =>
        split at h
        · next hc => cases h; exact .ret hr hc
        · cases h
    | install c =>
      simp only [step] at h
      split at h
      · next hc => cases h; exact .install hc.1 hc.2
      · cases h
    | carry c p =>
      simp only [step] at h
      split at h
      · next hc => cases h; exact .carry hc.1 hc.2.1 hc.2.2
      · cases h
    | uninstall =>
      simp only [step] at h
      split at h
      · next hc => cases h; exact .uninstall hc
      · cases h
  · intro h
    cases h with
    | charge hc => simp [step, hc]
    | reclaim hr hc => simp [step, hr, hc]
    | ret hr hi => simp [step, hr, hi]
    | install h1 h2 => simp [step, h1, h2]
    | carry h1 h2 h3 => simp [step, h1, h2, h3]
    | uninstall h1 => simp [step, h1]

/-- **P3.** A transition is refused exactly where nothing accepts it, and then the state
is what it was: configuration, counts, markers and records. -/
theorem refused_changes_nothing (s : State) (a : Action) :
    (step s a = none ↔ ¬ ∃ s', Accepted s a s') ∧ (step s a = none → next s a = s) := by
  refine ⟨?_, fun h => by simp [next, h]⟩
  constructor
  · intro h ⟨s', hs⟩
    rw [← step_eq_some, h] at hs
    cases hs
  · intro h
    cases hs : step s a with
    | none => rfl
    | some s' => exact (h ⟨s', step_eq_some.mp hs⟩).elim

/-- After one action the state is the one before, or an accepted successor. -/
theorem next_cases (s : State) (a : Action) : next s a = s ∨ Accepted s a (next s a) := by
  cases hs : step s a with
  | none => left; simp [next, hs]
  | some s' => right; simp only [next, hs, Option.getD_some]; exact step_eq_some.mp hs

/-- What every accepted transition keeps, every history keeps. -/
theorem invariant_run {I : State → Prop} (hstep : ∀ s a s', I s → Accepted s a s' → I s')
    {s : State} (hs : I s) : ∀ h : List Action, I (run s h)
  | [] => hs
  | a :: t => by
    refine invariant_run hstep ?_ t
    cases next_cases s a with
    | inl h => rw [h]; exact hs
    | inr h => exact hstep s a _ hs h

theorem invariant_reachable {I : State → Prop} (h0 : I init)
    (hstep : ∀ s a s', I s → Accepted s a s' → I s') {s : State} (h : Reachable s) : I s := by
  obtain ⟨hist, rfl⟩ := h
  exact invariant_run hstep h0 hist

end Accounting
