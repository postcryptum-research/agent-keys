import Accounting.History

/-!
# No marker ahead of the clock (D3)

A marker names the window a count is for. The specification's D3 says that no marker is
ever ahead of the clock: no count is for a window that has not begun. The model has no
clock of its own; each operation and each reclaim carries its time, so the statement needs
a history with the time of each step, times that do not run backwards, and at a carry under
the same period, where the predecessor's markers are carried, it rests on the predecessor's
answer, which the policy cannot check against a clock it may not read. Under another period
a carry takes no marker of the predecessor's, and asks nothing of it.
-/
namespace Accounting

/-- Every marker is at or before the clock `t`: none names a window after the one `t` is in. -/
def Clock (s : State) (t : Nat) : Prop :=
  s.native.seen ≤ s.cfg.mark (t / s.cfg.period) ∧ ∀ a, (s.count a).seen ≤ s.cfg.mark (t / s.cfg.period)

/-- An action at time `t`: a charge and a reclaim carry their time, which is `t`; the rest
carry none and are at any time. -/
def Action.isAt (t : Nat) : Action → Prop
  | .charge now _ => now = t
  | .reclaim now _ _ => now = t
  | _ => True

/-- What a carry at time `t` asks of the predecessor's answer: where the period is the same,
so that the markers are carried, they are at or before the clock. Under another period
nothing of them is carried, and nothing is asked. Every other action asks nothing. -/
def Action.answersWithin (t : Nat) : Action → Prop
  | .carry c p => c.period = p.cfg.period →
      p.native.seen ≤ c.mark (t / c.period) ∧ ∀ a, (p.count a).seen ≤ c.mark (t / c.period)
  | _ => True

theorem mark_mono (c : Config) {w₁ w₂ : Nat} (h : w₁ ≤ w₂) : c.mark w₁ ≤ c.mark w₂ := by
  unfold Config.mark
  split
  · exact Nat.le_refl _
  · omega

theorem clock_mono {s : State} {t t' : Nat} (h : Clock s t) (ht : t ≤ t') : Clock s t' :=
  ⟨Nat.le_trans h.1 (mark_mono _ (Nat.div_le_div_right ht)),
    fun a => Nat.le_trans (h.2 a) (mark_mono _ (Nat.div_le_div_right ht))⟩

/-- The marker an accepted operation writes is the clock's own: its window is the one its
time is in (`WindowOk`). -/
theorem mark_of_window {c : Config} {now w : Nat} (h : WindowOk c now w) : c.mark w = c.mark (now / c.period) := by
  rcases h with h0 | ⟨hdiv, -, -⟩
  · simp [Config.mark, h0]
  · rw [hdiv]

theorem clock_step {s s' : State} {t t' : Nat} {a : Action} (hc : Clock s t) (h : Accepted s a s')
    (ht : t ≤ t') (ha : a.isAt t') (hp : a.answersWithin t') : Clock s' t' := by
  have hc' := clock_mono hc ht
  cases h with
  | @charge now op hok =>
    have hnow : now = t' := ha
    subst hnow
    have hm := mark_of_window hok.2.2.2.2.1
    show Clock (applyCharge s op) now
    refine ⟨Nat.le_of_eq hm, fun a => ?_⟩
    rw [charge_count]
    split
    · exact Nat.le_of_eq hm
    · exact hc'.2 a
  | @reclaim now used g r hr hok =>
    show Clock (applyReclaim s g r) t'
    exact ⟨by rw [reclaim_native_seen]; exact hc'.1, fun a => by rw [reclaim_seen]; exact hc'.2 a⟩
  | @ret x k r hr hi =>
    show Clock (applyRet s k r x) t'
    exact ⟨by rw [ret_native_seen]; exact hc'.1, fun a => by rw [ret_seen]; exact hc'.2 a⟩
  | install _ _ => exact ⟨Nat.zero_le _, fun _ => Nat.zero_le _⟩
  | @carry c p _ _ _ =>
    have hp' : c.period = p.cfg.period →
        p.native.seen ≤ c.mark (t' / c.period) ∧ ∀ a, (p.count a).seen ≤ c.mark (t' / c.period) := hp
    show Clock (applyCarry s c p) t'
    refine ⟨?_, fun a => ?_⟩
    · show (if c.period = p.cfg.period ∧ c.face = p.cfg.face then
          (⟨min p.native.spent c.budgetN, p.native.seen⟩ : Count) else ⟨0, 0⟩).seen ≤ c.mark (t' / c.period)
      split
      · next hsame => exact (hp' hsame.1).1
      · exact Nat.zero_le _
    · show (match c.limit a with
          | some l => if c.period = p.cfg.period then (⟨min (p.count a).spent l.budget, (p.count a).seen⟩ : Count) else ⟨0, 0⟩
          | none => ⟨0, 0⟩).seen ≤ c.mark (t' / c.period)
      split
      · split
        · next hsame => exact (hp' hsame).2 a
        · exact Nat.zero_le _
      · exact Nat.zero_le _
  | uninstall _ => exact hc'

/-- A history with the time of each step: times that do not run backwards, each action at
its time, and each carry with a predecessor within the clock where it carries the markers. -/
def Timed : Nat → List (Nat × Action) → Prop
  | _, [] => True
  | t, (t', a) :: h => t ≤ t' ∧ a.isAt t' ∧ a.answersWithin t' ∧ Timed t' h

/-- The clock after the history: the time of its last step, or `t` where there is none. -/
def timeAfter : Nat → List (Nat × Action) → Nat
  | t, [] => t
  | _, (t', _) :: h => timeAfter t' h

theorem clock_run {s : State} {t : Nat} (hc : Clock s t) :
    ∀ {h : List (Nat × Action)}, Timed t h → Clock (run s (h.map (·.2))) (timeAfter t h)
  | [], _ => hc
  | (t', a) :: h, ⟨ht, ha, hp, hrest⟩ => by
    show Clock (run (next s a) (h.map (·.2))) (timeAfter t' h)
    cases hs : step s a with
    | none =>
      have e : next s a = s := by simp [next, hs]
      rw [e]
      exact clock_run (clock_mono hc ht) hrest
    | some s' =>
      have e : next s a = s' := by simp [next, hs]
      rw [e]
      exact clock_run (clock_step hc (step_eq_some.mp hs) ht ha hp) hrest

theorem clock_init : Clock init 0 := ⟨Nat.zero_le _, fun _ => Nat.zero_le _⟩

/-- **No marker ahead of the clock** (D3). Along any history with the time of each step,
whose times do not run backwards and whose carries under the same period take a predecessor
within the clock, no marker, the native one or an asset's, names a window after the one the
clock is in at the end. -/
theorem no_marker_ahead_of_the_clock (h : List (Nat × Action)) (ht : Timed 0 h) :
    Clock (run init (h.map (·.2))) (timeAfter 0 h) :=
  clock_run clock_init ht

end Accounting
