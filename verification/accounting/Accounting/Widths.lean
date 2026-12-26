import Accounting.History

/-!
The model counts in natural numbers; the contract stores counts and totals in 128 bits,
markers and times in 48, and forms every sum and product in 256 bits with checked
arithmetic, so that one that does not fit reverts. This file says why the two agree on
every reachable state: nothing the model stores leaves its width, and nothing an accepted
transition adds or multiplies reaches 2^256. So the contract's checked arithmetic never
reverts where the model accepts, and where it would wrap, the model refuses too.

One assumption enters, named `Action.answersInForm`: the markers a predecessor answers at
a carry are 48-bit values, as the contract reads them.
-/
namespace Accounting

theorem limits_fit {c : Config} (h : c.WF) :
    c.budgetN < 2 ^ 128 ∧ c.totalN < 2 ^ 128 ∧ ∀ a, c.budget a < 2 ^ 128 ∧ c.total a < 2 ^ 128 := by
  obtain ⟨-, -, -, -, hb, ht, -, -, hl⟩ := h
  refine ⟨hb, ht, fun a => ?_⟩
  unfold Config.budget Config.total Config.limit
  cases hlk : lookup a c.limits with
  | none => exact ⟨Nat.two_pow_pos 128, Nat.two_pow_pos 128⟩
  | some l =>
    have := hl (a, l) (lookup_mem hlk)
    exact ⟨this.2.1, this.2.2.1⟩

/-- The marker of a window an accepted operation names fits 48 bits: under a period the
window is longer than one second (D4), so the period is at least two seconds. -/
theorem mark_lt {c : Config} {now w : Nat} (hu : c.validUntil < 2 ^ 48) (hnow : now ≤ c.validUntil)
    (hw : WindowOk c now w) : c.mark w < 2 ^ 48 := by
  unfold Config.mark
  split
  · exact Nat.two_pow_pos 48
  · next hp =>
    cases hw with
    | inl h0 => exact (hp h0).elim
    | inr h =>
      obtain ⟨hdiv, hlt, _⟩ := h
      have h2 : 2 ≤ c.period := by
        have e : (w + 1) * c.period = w * c.period + c.period := by rw [Nat.add_mul, Nat.one_mul]
        rw [e] at hlt
        have := Nat.le_max_right c.validAfter (w * c.period)
        have := Nat.min_le_right c.validUntil (w * c.period + c.period - 1)
        omega
      have h3 : now / c.period ≤ now / 2 := Nat.div_le_div_left h2 (by omega)
      omega

/-- The markers and the records are within their widths, and an installed mandate's
configuration is within its ranges. -/
structure MarksFit (s : State) : Prop where
  cfg : s.cfg.WF ∨ (s.cfg = noConfig ∧ s.installed = false)
  native : s.native.seen < 2 ^ 48
  count : ∀ a, (s.count a).seen < 2 ^ 48
  regs : ∀ p ∈ s.regs, p.2.value < 2 ^ 128 ∧ p.2.validBefore < 2 ^ 48 ∧ p.2.chargedIn < 2 ^ 48

/-- A predecessor's answer at a carry is in form: its markers are 48-bit values. -/
def Action.answersInForm : Action → Prop
  | .carry _ p => p.native.seen < 2 ^ 48 ∧ ∀ a, (p.count a).seen < 2 ^ 48
  | _ => True

theorem installed_wf {s : State} (h : MarksFit s) (hi : s.installed = true) : s.cfg.WF := by
  cases h.cfg with
  | inl h => exact h
  | inr h => rw [h.2] at hi; cases hi

theorem marksFit_init : MarksFit init where
  cfg := Or.inr ⟨rfl, rfl⟩
  native := Nat.two_pow_pos 48
  count := fun _ => Nat.two_pow_pos 48
  regs := by intro p hp; cases hp

theorem marksFit_step (s : State) (a : Action) (s' : State) (hf : MarksFit s) (ha : a.answersInForm)
    (h : Accepted s a s') : MarksFit s' := by
  cases h with
  | charge hc =>
    rename_i now op
    have hwf := installed_wf hf hc.1
    have hm : s.cfg.mark op.window < 2 ^ 48 := mark_lt hwf.2.1 hc.2.2.1 hc.2.2.2.2.1
    have hregs := hc.2.2.2.2.2.2.2.2.2.2.1
    refine ⟨Or.inl hwf, hm, fun a => ?_, ?_⟩
    · rw [charge_count]
      split
      · exact hm
      · exact hf.count a
    · intro p hp
      have e : (applyCharge s op).regs = mkRegs (s.cfg.mark op.window) op.regs ++ s.regs := rfl
      rw [e, List.mem_append] at hp
      cases hp with
      | inl hnew =>
        obtain ⟨r, hr, rfl⟩ := List.mem_map.mp hnew
        have := hregs r hr
        exact ⟨this.2.2.1, this.2.2.2.2.1, hm⟩
      | inr hold => exact hf.regs p hold
  | reclaim hr hok =>
    rename_i now used g r
    refine ⟨hf.cfg, ?_, fun a => ?_, fun p hp => hf.regs p (mem_of_mem_erase hp)⟩
    · rw [reclaim_native_seen]; exact hf.native
    · rw [reclaim_seen]; exact hf.count a
  | install _ hwf =>
    exact ⟨Or.inl hwf, Nat.two_pow_pos 48, fun _ => Nat.two_pow_pos 48, by intro p hp; cases hp⟩
  | carry h1 hwf h3 =>
    rename_i c p
    have hp : p.native.seen < 2 ^ 48 ∧ ∀ a, (p.count a).seen < 2 ^ 48 := ha
    refine ⟨Or.inl hwf, ?_, fun a => ?_, by intro q hq; cases hq⟩
    · show (if c.period = p.cfg.period ∧ c.face = p.cfg.face then
          (⟨min p.native.spent c.budgetN, p.native.seen⟩ : Count) else ⟨0, 0⟩).seen < 2 ^ 48
      split
      · exact hp.1
      · exact Nat.two_pow_pos 48
    · show (match c.limit a with
          | some l => if c.period = p.cfg.period then (⟨min (p.count a).spent l.budget, (p.count a).seen⟩ : Count) else ⟨0, 0⟩
          | none => ⟨0, 0⟩).seen < 2 ^ 48
      split
      · split
        · exact hp.2 a
        · exact Nat.two_pow_pos 48
      · exact Nat.two_pow_pos 48
  | uninstall hi =>
    have hwf : s.cfg.WF := installed_wf hf hi
    exact ⟨Or.inl hwf, hf.native, hf.count, hf.regs⟩

theorem marksFit_run : ∀ (h : List Action) (s : State), MarksFit s → (∀ a ∈ h, a.answersInForm) →
    MarksFit (run s h)
  | [], _, hs, _ => hs
  | a :: t, s, hs, hok => by
    refine marksFit_run t (next s a) ?_ (fun b hb => hok b (List.mem_cons_of_mem _ hb))
    cases next_cases s a with
    | inl e => rw [e]; exact hs
    | inr hacc => exact marksFit_step s a _ hs (hok a (List.mem_cons_self ..)) hacc

/-- **Widths.** After any history whose predecessors answer in form, every stored value
is within the width the contract stores it in: counts and totals in 128 bits, markers in
48, a record's value in 128 and its times in 48. -/
theorem stored_values_fit (h : List Action) (hok : ∀ a ∈ h, a.answersInForm) :
    let s := run init h
    (s.native.spent < 2 ^ 128 ∧ s.native.seen < 2 ^ 48 ∧ s.totalSpentN < 2 ^ 128) ∧
    (∀ a, (s.count a).spent < 2 ^ 128 ∧ (s.count a).seen < 2 ^ 48 ∧ s.totalSpent a < 2 ^ 128) ∧
    ∀ p ∈ s.regs, p.2.value < 2 ^ 128 ∧ p.2.validBefore < 2 ^ 48 ∧ p.2.chargedIn < 2 ^ 48 := by
  intro s
  have hm : MarksFit s := marksFit_run h init marksFit_init hok
  have hb : Bounded s := invariant_run bounded_step bounded_init h
  have hl : s.cfg.budgetN < 2 ^ 128 ∧ s.cfg.totalN < 2 ^ 128 ∧
      ∀ a, s.cfg.budget a < 2 ^ 128 ∧ s.cfg.total a < 2 ^ 128 := by
    cases hm.cfg with
    | inl hwf => exact limits_fit hwf
    | inr hno =>
      rw [hno.1]
      exact ⟨Nat.two_pow_pos 128, Nat.two_pow_pos 128, fun _ => ⟨Nat.two_pow_pos 128, Nat.two_pow_pos 128⟩⟩
  refine ⟨⟨Nat.lt_of_le_of_lt hb.1 hl.1, hm.native, Nat.lt_of_le_of_lt hb.2.1 hl.2.1⟩, fun a => ?_, hm.regs⟩
  exact ⟨Nat.lt_of_le_of_lt (hb.2.2 a).1 (hl.2.2 a).1, hm.count a, Nat.lt_of_le_of_lt (hb.2.2 a).2 (hl.2.2 a).2⟩

/-- **Widths**, a charge: in an accepted operation of an installed mandate, the value, the
gas, the face's scaled amount, their sum and every asset's amount are below 2^128. -/
theorem charge_fits {s : State} {now : Nat} {op : Op} (hwf : s.cfg.WF) (h : ChargeOk s now op) :
    op.value < 2 ^ 128 ∧ op.faceAmount s.cfg < 2 ^ 128 ∧ op.gas < 2 ^ 128 ∧ op.chargeN s.cfg < 2 ^ 128 ∧
    ∀ a ∈ op.touched, op.metered a < 2 ^ 128 := by
  obtain ⟨-, -, -, -, -, -, hcap, hbud, -, hassets, -, -⟩ := h
  have hl := limits_fit hwf
  have hcapN : s.cfg.capN < 2 ^ 128 := hwf.2.2.2.1
  have e : op.chargeN s.cfg = op.value + op.faceAmount s.cfg + op.gas := rfl
  refine ⟨by omega, by omega, by omega, by omega, fun a ha => ?_⟩
  have hok := hassets a ha
  unfold AssetOk at hok
  split at hok
  · exact hok.elim
  · next l hlk =>
    have := hwf.2.2.2.2.2.2.2.2 (a, l) (lookup_mem hlk)
    exact Nat.lt_of_le_of_lt hok.1 this.1

/-- A scale is at most 10^18, whatever decimals the face states. -/
theorem scaleOf_le (c : Config) (a : Asset) : c.scaleOf a ≤ 10 ^ 18 := by
  unfold Config.scaleOf
  split
  · next f _ =>
    split
    · exact Nat.pow_le_pow_right (by decide) (Nat.sub_le 18 f.decimals)
    · exact Nat.zero_le _
  · exact Nat.zero_le _

/-- **Widths**, a refund: the product a reclaim forms, a record's value times the face's
scale, is below 2^256. -/
theorem refund_fits {s : State} (hf : MarksFit s) {g : Digest} {r : Reg}
    (hr : lookup g s.regs = some r) : r.value * s.cfg.scaleOf r.token < 2 ^ 256 := by
  have hv := (hf.regs (g, r) (lookup_mem hr)).1
  have hs := scaleOf_le s.cfg r.token
  calc r.value * s.cfg.scaleOf r.token ≤ r.value * 10 ^ 18 := Nat.mul_le_mul_left _ hs
    _ < 2 ^ 128 * 10 ^ 18 := Nat.mul_lt_mul_of_pos_right hv (by decide)
    _ < 2 ^ 256 := by decide

/-- **Widths**, the window: the product that places the window of an accepted operation,
and bounds a registration's `validBefore`, is below 2^256. -/
theorem window_fits {c : Config} {now w : Nat} (hwf : c.WF) (hnow : now ≤ c.validUntil)
    (hw : WindowOk c now w) : (w + 1) * c.period < 2 ^ 256 := by
  cases hw with
  | inl h0 => rw [h0, Nat.mul_zero]; exact Nat.two_pow_pos 256
  | inr h =>
    have hu : c.validUntil < 2 ^ 48 := hwf.2.1
    have hle : w ≤ now := by rw [← h.1]; exact Nat.div_le_self now c.period
    calc (w + 1) * c.period ≤ 2 ^ 48 * 2 ^ 32 := Nat.mul_le_mul (by omega) (Nat.le_of_lt hwf.2.2.1)
      _ < 2 ^ 256 := by decide

/-- **Widths**, a carry: the product that places a carried native window is below 2^256. -/
theorem carry_fits {c : Config} {p : State} (hwf : c.WF) (hp : p.native.seen < 2 ^ 48) :
    (p.native.seen - 1) * c.period < 2 ^ 256 :=
  calc (p.native.seen - 1) * c.period ≤ 2 ^ 48 * 2 ^ 32 := Nat.mul_le_mul (by omega) (Nat.le_of_lt hwf.2.2.1)
    _ < 2 ^ 256 := by decide

/-- **Widths**, below zero: Lean's subtraction stops at zero where the contract's reverts,
so `18 - decimals` would be 0 for a face of more than 18 decimals, and its scale 1. A
mandate in form has a face of at most 18, as the contract refuses any other, and one unit
of it is then exactly the wei its decimals say. -/
theorem scale_exact {c : Config} (hwf : c.WF) {f : Face} (hf : c.face = some f) :
    f.scale * 10 ^ f.decimals = 10 ^ 18 := by
  have hok := hwf.2.2.2.2.2.2.2.1
  simp only [Config.FaceOk, hf] at hok
  unfold Face.scale
  rw [← Nat.pow_add, Nat.sub_add_cancel hok.1]

end Accounting
