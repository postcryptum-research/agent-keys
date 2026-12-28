import Accounting.History

/-!
# A carry only refuses more (4.8)

Whatever a predecessor answers, the installation that carries from it accepts no history
that the same mandate installed plainly would refuse. The proof is a simulation: a state
whose counters are at or below another's, with the same installation, configuration and
records, accepts every action the other accepts, and its result stays at or below. The
plain install starts every counter at zero, below every carry.
-/
namespace Accounting

/-- A count at or below another: no more spent, and the same marker or none at all. -/
def DomC (c₂ c₁ : Count) : Prop := c₂.spent ≤ c₁.spent ∧ (c₂.seen = c₁.seen ∨ c₂ = ⟨0, 0⟩)

theorem DomC.refl (c : Count) : DomC c c := ⟨Nat.le_refl _, Or.inl rfl⟩

theorem DomC.seen_le {c₂ c₁ : Count} (h : DomC c₂ c₁) : c₂.seen ≤ c₁.seen := by
  rcases h.2 with e | e
  · exact Nat.le_of_eq e
  · rw [e]; exact Nat.zero_le _

theorem DomC.cur_le {c₂ c₁ : Count} (h : DomC c₂ c₁) (m : Nat) : c₂.cur m ≤ c₁.cur m := by
  rcases h with ⟨hle, e | e⟩
  · unfold Count.cur
    rw [e]
    split
    · exact hle
    · exact Nat.le_refl _
  · rw [e]
    unfold Count.cur
    show (if 0 = m then 0 else 0) ≤ _
    rw [ite_self]
    exact Nat.zero_le _

/-- A count lowered on both sides by the same rule, where its marker is `k`: the order
holds if the rule is monotone and takes 0 to 0. -/
theorem DomC.lower {c₂ c₁ : Count} (hd : DomC c₂ c₁) (k : Nat) (f : Nat → Nat)
    (hf : ∀ x y, x ≤ y → f x ≤ f y) (h0 : f 0 = 0) :
    DomC (if c₂.seen = k then ⟨f c₂.spent, c₂.seen⟩ else c₂)
      (if c₁.seen = k then ⟨f c₁.spent, c₁.seen⟩ else c₁) := by
  rcases hd with ⟨hle, e | e⟩
  · rw [e]
    split
    · exact ⟨hf _ _ hle, Or.inl rfl⟩
    · exact ⟨hle, Or.inl e⟩
  · rw [e]
    have hz : (if (⟨0, 0⟩ : Count).seen = k then (⟨f 0, 0⟩ : Count) else ⟨0, 0⟩) = ⟨0, 0⟩ := by
      split <;> simp [h0]
    rw [hz]
    exact ⟨Nat.zero_le _, Or.inr rfl⟩

theorem sub_min_mono {x y v : Nat} (h : x ≤ y) : x - min v x ≤ y - min v y := by omega

/-- `s₂` is at least as permissive as `s₁`: the same installation, configuration and
records, and every counter at or below. `Backed s₂` is carried for the guard D1 of a
reclaim, which asks the count to hold the refund. -/
structure Dom (s₂ s₁ : State) : Prop where
  installed : s₂.installed = s₁.installed
  epoch : s₂.epoch = s₁.epoch
  cfg : s₂.cfg = s₁.cfg
  regs : s₂.regs = s₁.regs
  recs : s₂.recs = s₁.recs
  native : DomC s₂.native s₁.native
  count : ∀ a, DomC (s₂.count a) (s₁.count a)
  totalN : s₂.totalSpentN ≤ s₁.totalSpentN
  total : ∀ a, s₂.totalSpent a ≤ s₁.totalSpent a
  backed : Backed s₂

theorem assetOk_of_dom {s₂ s₁ : State} {op : Op} {a : Asset} (hd : Dom s₂ s₁) (h : AssetOk s₁ op a) :
    AssetOk s₂ op a := by
  have hc := (hd.count a).cur_le (s₁.cfg.mark op.window)
  have ht := hd.total a
  revert h
  unfold AssetOk
  rw [hd.cfg]
  cases s₁.cfg.limit a with
  | none => exact id
  | some l =>
    intro h
    obtain ⟨h1, h2, h3⟩ := h
    refine ⟨h1, Nat.le_trans (Nat.add_le_add_right hc _) h2, ?_⟩
    rcases h3 with h3 | h3
    · exact Or.inl h3
    · exact Or.inr (Nat.le_trans (Nat.add_le_add_right ht _) h3)

theorem chargeOk_of_dom {s₂ s₁ : State} {now : Nat} {op : Op} (hd : Dom s₂ s₁) (h : ChargeOk s₁ now op) :
    ChargeOk s₂ now op := by
  obtain ⟨hi, hva, hvu, hseen, hwin, hal, hcap, hbud, htot, hassets, hregs, hnd, hfunds⟩ := h
  have hcur := hd.native.cur_le (s₁.cfg.mark op.window)
  refine ⟨by rw [hd.installed]; exact hi, by rw [hd.cfg]; exact hva, by rw [hd.cfg]; exact hvu, ?_,
    by rw [hd.cfg]; exact hwin, hal, by rw [hd.cfg]; exact hcap, ?_, ?_,
    fun a ha => assetOk_of_dom hd (hassets a ha), fun r hr => ?_, hnd, ?_⟩
  · rw [hd.cfg]; exact Nat.le_trans hd.native.seen_le hseen
  · rw [hd.cfg]; exact Nat.le_trans (Nat.add_le_add_right hcur _) hbud
  · rw [hd.cfg]
    rcases htot with htot | htot
    · exact Or.inl htot
    · exact Or.inr (Nat.le_trans (Nat.add_le_add_right hd.totalN _) htot)
  · have := hregs r hr
    unfold RegOk at this ⊢
    rw [hd.cfg, hd.regs]; exact this
  · show FundsOk s₂.cfg (s₂.cfg.mark op.window) s₂.recs op.funds
    rw [hd.cfg, hd.recs]; exact hfunds

theorem dom_charge {s₂ s₁ : State} {now : Nat} {op : Op} (hd : Dom s₂ s₁) (h : ChargeOk s₁ now op) :
    Dom (applyCharge s₂ op) (applyCharge s₁ op) where
  installed := hd.installed
  epoch := hd.epoch
  cfg := hd.cfg
  regs := by show mkRegs (s₂.cfg.mark op.window) op.regs ++ s₂.regs = mkRegs (s₁.cfg.mark op.window) op.regs ++ s₁.regs
             rw [hd.cfg, hd.regs]
  recs := by show fundRecs (s₂.cfg.mark op.window) s₂.recs op.funds = fundRecs (s₁.cfg.mark op.window) s₁.recs op.funds
             rw [hd.cfg, hd.recs]
  native := by
    show DomC ⟨s₂.native.cur (s₂.cfg.mark op.window) + op.chargeN s₂.cfg, s₂.cfg.mark op.window⟩
      ⟨s₁.native.cur (s₁.cfg.mark op.window) + op.chargeN s₁.cfg, s₁.cfg.mark op.window⟩
    rw [hd.cfg]
    exact ⟨Nat.add_le_add_right (hd.native.cur_le _) _, Or.inl rfl⟩
  count := fun a => by
    rw [charge_count, charge_count, hd.cfg]
    split
    · exact ⟨Nat.add_le_add_right ((hd.count a).cur_le _) _, Or.inl rfl⟩
    · exact hd.count a
  totalN := by
    show (if s₂.cfg.totalN = 0 then s₂.totalSpentN else s₂.totalSpentN + op.chargeN s₂.cfg) ≤
      (if s₁.cfg.totalN = 0 then s₁.totalSpentN else s₁.totalSpentN + op.chargeN s₁.cfg)
    rw [hd.cfg]
    split
    · exact hd.totalN
    · exact Nat.add_le_add_right hd.totalN _
  total := fun a => by
    show (if s₂.cfg.total a = 0 then s₂.totalSpent a else s₂.totalSpent a + op.metered a) ≤
      (if s₁.cfg.total a = 0 then s₁.totalSpent a else s₁.totalSpent a + op.metered a)
    rw [hd.cfg]
    split
    · exact hd.total a
    · exact Nat.add_le_add_right (hd.total a) _
  backed := backed_charge hd.backed (chargeOk_of_dom hd h)

theorem dom_reclaim {s₂ s₁ : State} {g : Digest} {r : Reg} (hd : Dom s₂ s₁) (hr : lookup g s₂.regs = some r) :
    Dom (applyReclaim s₂ g r) (applyReclaim s₁ g r) where
  installed := hd.installed
  epoch := hd.epoch
  cfg := hd.cfg
  regs := by show erase g s₂.regs = erase g s₁.regs; rw [hd.regs]
  recs := hd.recs
  native := by
    rw [reclaim_native, reclaim_native, hd.cfg]
    exact hd.native.lower r.chargedIn (fun x => x - min (r.value * s₁.cfg.scaleOf r.token) x)
      (fun x y h => sub_min_mono h) (by simp)
  count := fun a => by
    rw [reclaim_count, reclaim_count]
    by_cases ht : a = r.token
    · simp only [ht, true_and]
      exact (hd.count r.token).lower r.chargedIn (fun x => x - r.value) (fun x y h => Nat.sub_le_sub_right h _)
        (Nat.zero_sub _)
    · simp only [ht, false_and, ite_false]
      exact hd.count a
  totalN := by
    show (if s₂.cfg.totalN ≠ 0 then s₂.totalSpentN - min (r.value * s₂.cfg.scaleOf r.token) s₂.totalSpentN
        else s₂.totalSpentN) ≤
      (if s₁.cfg.totalN ≠ 0 then s₁.totalSpentN - min (r.value * s₁.cfg.scaleOf r.token) s₁.totalSpentN
        else s₁.totalSpentN)
    rw [hd.cfg]
    split
    · exact sub_min_mono hd.totalN
    · exact hd.totalN
  total := fun a => by
    show (if a = r.token ∧ s₂.cfg.total a ≠ 0 then s₂.totalSpent a - min r.value (s₂.totalSpent a)
        else s₂.totalSpent a) ≤
      (if a = r.token ∧ s₁.cfg.total a ≠ 0 then s₁.totalSpent a - min r.value (s₁.totalSpent a)
        else s₁.totalSpent a)
    rw [hd.cfg]
    split
    · exact sub_min_mono (hd.total a)
    · exact hd.total a
  backed := backed_reclaim hd.backed hr

theorem dom_ret {s₂ s₁ : State} {k : Key} {r : Rec} {x : Nat} (hd : Dom s₂ s₁) (hr : lookup k s₂.recs = some r) :
    Dom (applyRet s₂ k r x) (applyRet s₁ k r x) where
  installed := hd.installed
  epoch := hd.epoch
  cfg := hd.cfg
  regs := hd.regs
  recs := by show (k, r.after x) :: erase k s₂.recs = (k, r.after x) :: erase k s₁.recs; rw [hd.recs]
  native := by
    rw [ret_native, ret_native, hd.cfg]
    exact hd.native.lower r.period (fun y => y - min (r.backPart x * s₁.cfg.scaleOf r.token) y)
      (fun y z h => sub_min_mono h) (by simp)
  count := fun a => by
    rw [ret_count, ret_count]
    by_cases ht : a = r.token
    · simp only [ht, true_and]
      exact (hd.count r.token).lower r.period (fun y => y - r.backPart x) (fun y z h => Nat.sub_le_sub_right h _)
        (Nat.zero_sub _)
    · simp only [ht, false_and, ite_false]
      exact hd.count a
  totalN := by
    show (if s₂.cfg.totalN ≠ 0 then s₂.totalSpentN - min (r.back x * s₂.cfg.scaleOf r.token) s₂.totalSpentN
        else s₂.totalSpentN) ≤
      (if s₁.cfg.totalN ≠ 0 then s₁.totalSpentN - min (r.back x * s₁.cfg.scaleOf r.token) s₁.totalSpentN
        else s₁.totalSpentN)
    rw [hd.cfg]
    split
    · exact sub_min_mono hd.totalN
    · exact hd.totalN
  total := fun a => by
    show (if a = r.token ∧ s₂.cfg.total a ≠ 0 then s₂.totalSpent a - min (r.back x) (s₂.totalSpent a)
        else s₂.totalSpent a) ≤
      (if a = r.token ∧ s₁.cfg.total a ≠ 0 then s₁.totalSpent a - min (r.back x) (s₁.totalSpent a)
        else s₁.totalSpent a)
    rw [hd.cfg]
    split
    · exact sub_min_mono (hd.total a)
    · exact hd.total a
  backed := backed_ret hd.backed hr

/-- Two states that differ in nothing but the epoch, with the new installation's fields. -/
theorem dom_fresh {s₂ s₁ : State} (he : s₂.epoch = s₁.epoch) (c : Config) : Dom (fresh s₂ c) (fresh s₁ c) where
  installed := rfl
  epoch := he
  cfg := rfl
  regs := rfl
  recs := rfl
  native := DomC.refl _
  count := fun _ => DomC.refl _
  totalN := Nat.le_refl _
  total := fun _ => Nat.le_refl _
  backed := backed_of_none rfl rfl

theorem dom_carry {s₂ s₁ : State} (he : s₂.epoch = s₁.epoch) (c : Config) (p : State) :
    Dom (applyCarry s₂ c p) (applyCarry s₁ c p) where
  installed := rfl
  epoch := he
  cfg := rfl
  regs := rfl
  recs := rfl
  native := DomC.refl _
  count := fun _ => DomC.refl _
  totalN := Nat.le_refl _
  total := fun _ => Nat.le_refl _
  backed := backed_of_none rfl rfl

theorem dom_uninstall {s₂ s₁ : State} (hd : Dom s₂ s₁) (hi : s₂.installed = true) :
    Dom { s₂ with installed := false, epoch := s₂.epoch + 1 } { s₁ with installed := false, epoch := s₁.epoch + 1 } where
  installed := rfl
  epoch := by show s₂.epoch + 1 = s₁.epoch + 1; rw [hd.epoch]
  cfg := hd.cfg
  regs := hd.regs
  recs := hd.recs
  native := hd.native
  count := hd.count
  totalN := hd.totalN
  total := hd.total
  backed := backed_step _ _ _ hd.backed (Accepted.uninstall hi)

/-- The simulation: what `s₁` accepts, `s₂` accepts, and the results stay in the order. -/
theorem dom_step {s₂ s₁ s₁' : State} {a : Action} (hd : Dom s₂ s₁) (h : Accepted s₁ a s₁') :
    ∃ s₂', Accepted s₂ a s₂' ∧ Dom s₂' s₁' := by
  cases h with
  | charge hc => exact ⟨_, Accepted.charge (chargeOk_of_dom hd hc), dom_charge hd hc⟩
  | @reclaim now used g r hr hok =>
    have hr₂ : lookup g s₂.regs = some r := by rw [hd.regs]; exact hr
    obtain ⟨hi, hvb, hu, -⟩ := hok
    have hok₂ : ReclaimOk s₂ now used r :=
      ⟨by rw [hd.installed]; exact hi, hvb, hu, (refund_held hd.backed hr₂).1⟩
    exact ⟨_, Accepted.reclaim hr₂ hok₂, dom_reclaim hd hr₂⟩
  | @ret x k r hr hi =>
    have hr₂ : lookup k s₂.recs = some r := by rw [hd.recs]; exact hr
    have hi₂ : RetOk s₂ r x := ⟨by rw [hd.installed]; exact hi.1, hi.2⟩
    exact ⟨_, Accepted.ret hr₂ hi₂, dom_ret hd hr₂⟩
  | install hi hwf =>
    exact ⟨_, Accepted.install (by rw [hd.installed]; exact hi) hwf, dom_fresh hd.epoch _⟩
  | carry hi hwf hok =>
    exact ⟨_, Accepted.carry (by rw [hd.installed]; exact hi) hwf hok, dom_carry hd.epoch _ _⟩
  | uninstall hi =>
    have hi₂ : s₂.installed = true := by rw [hd.installed]; exact hi
    exact ⟨_, Accepted.uninstall hi₂, dom_uninstall hd hi₂⟩

/-- Every action of the history is accepted, one after the other. -/
def AcceptsAll (s : State) : List Action → Prop
  | [] => True
  | a :: h => ∃ s', step s a = some s' ∧ AcceptsAll s' h

theorem dom_accepts {s₂ s₁ : State} (hd : Dom s₂ s₁) :
    ∀ {h : List Action}, AcceptsAll s₁ h → AcceptsAll s₂ h
  | [], _ => trivial
  | _ :: t, ⟨_, h1, ht⟩ => by
    obtain ⟨s₂', h2, hd'⟩ := dom_step hd (step_eq_some.mp h1)
    exact ⟨s₂', step_eq_some.mpr h2, dom_accepts hd' ht⟩

/-- Along a history both accept, the order holds between the states reached. -/
theorem dom_run {s₂ s₁ : State} (hd : Dom s₂ s₁) :
    ∀ {h : List Action}, AcceptsAll s₁ h → Dom (run s₂ h) (run s₁ h)
  | [], _ => hd
  | a :: t, ⟨s₁', h1, ht⟩ => by
    obtain ⟨s₂', h2, hd'⟩ := dom_step hd (step_eq_some.mp h1)
    have e1 : next s₁ a = s₁' := by simp [next, h1]
    have e2 : next s₂ a = s₂' := by simp [next, step_eq_some.mpr h2]
    show Dom (run (next s₂ a) t) (run (next s₁ a) t)
    rw [e1, e2]
    exact dom_run hd' ht

/-- The plain install is at or below every carry of the same mandate. -/
theorem dom_fresh_carry (s : State) (c : Config) (p : State) : Dom (fresh s c) (applyCarry s c p) where
  installed := rfl
  epoch := rfl
  cfg := rfl
  regs := rfl
  recs := rfl
  native := ⟨Nat.zero_le _, Or.inr rfl⟩
  count := fun _ => ⟨Nat.zero_le _, Or.inr rfl⟩
  totalN := Nat.zero_le _
  total := fun _ => Nat.zero_le _
  backed := backed_of_none rfl rfl

/-- **A carry only refuses more** (4.8). Whatever the predecessor `p` answers, a history the
installation that carries from it accepts is accepted by the same mandate installed plainly;
and along it the plain installation's counters stay at or below the carrying one's. -/
theorem carry_only_refuses_more (s : State) (c : Config) (p : State) (h : List Action)
    (hc : AcceptsAll (applyCarry s c p) h) :
    AcceptsAll (fresh s c) h ∧ Dom (run (fresh s c) h) (run (applyCarry s c p) h) :=
  ⟨dom_accepts (dom_fresh_carry s c p) hc, dom_run (dom_fresh_carry s c p) hc⟩

end Accounting
