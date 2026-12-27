import Accounting.Records

/-!
Properties of whole histories: P5 (the refunds of an authorization never outnumber its
registrations), P7 (conservation: a counter is what was written at the install, plus the
charges, less the refunds, with nothing lost and nothing made) and P8 (the native side of
the face moves by exactly the scaled amount).
-/
namespace Accounting

/-- The sum of what each action of a history gives, the state moving along. -/
def sumOver (f : State → Action → Nat) (s : State) : List Action → Nat
  | [] => 0
  | a :: t => f s a + sumOver f (next s a) t

theorem backed_next {s : State} (hb : Backed s) (a : Action) : Backed (next s a) := by
  cases next_cases s a with
  | inl h => rw [h]; exact hb
  | inr h => exact backed_step s a _ hb h

/-! ## P5: no two refunds of one registration -/

/-- 1 where the action is an accepted operation that registers `g`. -/
def registers (g : Digest) (s : State) : Action → Nat
  | .charge now op => if ChargeOk s now op ∧ g ∈ op.regs.map (·.digest) then 1 else 0
  | _ => 0

/-- 1 where the action is an accepted reclaim of `g`. -/
def reclaims (g : Digest) (s : State) : Action → Nat
  | .reclaim now used g' => if g' = g ∧ (step s (.reclaim now used g')).isSome = true then 1 else 0
  | _ => 0

/-- 1 where the state holds a record of `g`. -/
def isOpen (g : Digest) (s : State) : Nat := if g ∈ s.regs.map (·.1) then 1 else 0

theorem not_mem_erase_self {g : Digest} {l : List (Digest × Reg)} (h : (l.map (·.1)).Nodup) :
    g ∉ (erase g l).map (·.1) := by
  induction l with
  | nil => simp [erase]
  | cons q rest ih =>
    obtain ⟨j, v⟩ := q
    simp only [List.map_cons, List.nodup_cons] at h
    simp only [erase]
    split
    · next hj => subst hj; exact h.1
    · next hj =>
      simp only [List.map_cons, List.mem_cons, not_or]
      exact ⟨fun e => hj e.symm, ih h.2⟩

theorem registers_step (g : Digest) (s : State) (hb : Backed s) (a : Action) :
    reclaims g s a + isOpen g (next s a) ≤ registers g s a + isOpen g s := by
  cases hs : step s a with
  | none =>
    have hn : next s a = s := by simp [next, hs]
    have hr : reclaims g s a = 0 := by cases a <;> simp [reclaims, hs]
    rw [hn, hr]; omega
  | some s' =>
    have hn : next s a = s' := by simp [next, hs]
    rw [hn]
    have hacc := step_eq_some.mp hs
    cases hacc with
    | charge hc =>
      rename_i now op
      have hk : (applyCharge s op).regs.map (·.1) = op.regs.map (·.digest) ++ s.regs.map (·.1) := by
        show (mkRegs _ op.regs ++ s.regs).map (·.1) = _
        rw [List.map_append, mkRegs_keys]
      have hregs := hc.2.2.2.2.2.2.2.2.2.2.1
      have hiff : g ∈ (applyCharge s op).regs.map (·.1) ↔
          (g ∈ op.regs.map (·.digest) ∨ g ∈ s.regs.map (·.1)) := by rw [hk, List.mem_append]
      by_cases hg : g ∈ op.regs.map (·.digest)
      · have hnot : g ∉ s.regs.map (·.1) := by
          obtain ⟨r, hr, rfl⟩ := List.mem_map.mp hg
          exact (hregs r hr).2.2.2.2.2.2
        have h1 : g ∈ (applyCharge s op).regs.map (·.1) := hiff.mpr (Or.inl hg)
        have e1 : isOpen g (applyCharge s op) = 1 := by unfold isOpen; simp only [h1, ↓reduceIte]
        have e2 : isOpen g s = 0 := by unfold isOpen; simp only [hnot, ↓reduceIte]
        have e3 : registers g s (.charge now op) = 1 := by
          show (if ChargeOk s now op ∧ g ∈ op.regs.map (·.digest) then 1 else 0) = 1
          simp only [hc, hg, and_self, ↓reduceIte]
        rw [e1, e2, e3]; exact Nat.le_refl _
      · have h1 : g ∈ (applyCharge s op).regs.map (·.1) ↔ g ∈ s.regs.map (·.1) := by
          rw [hiff]; exact ⟨fun h => h.resolve_left hg, Or.inr⟩
        have e1 : isOpen g (applyCharge s op) = isOpen g s := by unfold isOpen; simp only [h1]
        have e0 : reclaims g s (.charge now op) = 0 := rfl
        rw [e1, e0]; omega
    | reclaim hr hok =>
      rename_i now used g' r
      have hk : (applyReclaim s g' r).regs = erase g' s.regs := rfl
      by_cases hg : g' = g
      · subst hg
        have h1 : g' ∉ (erase g' s.regs).map (·.1) := not_mem_erase_self hb.nodup
        have h2 : g' ∈ s.regs.map (·.1) := List.mem_map.mpr ⟨_, lookup_mem hr, rfl⟩
        simp [reclaims, registers, isOpen, hk, h1, h2, hs]
      · have h1 : g ∈ (erase g' s.regs).map (·.1) → g ∈ s.regs.map (·.1) := key_mem_of_mem_erase
        simp only [reclaims, registers, isOpen, hk, hg, false_and, ↓reduceIte, Nat.zero_add]
        split <;> split <;> simp_all
    | ret _ _ =>
      show 0 + isOpen g (applyRet _ _ _ _) ≤ 0 + isOpen g s
      simp only [isOpen, ret_regs]
      exact Nat.le_refl _
    | install _ _ => simp [reclaims, registers, isOpen, fresh]
    | carry _ _ _ => simp [reclaims, registers, isOpen, applyCarry, fresh]
    | uninstall _ => simp [reclaims, registers, isOpen]

theorem refunds_le_registrations (g : Digest) : ∀ (h : List Action) (s : State), Backed s →
    sumOver (reclaims g) s h + isOpen g (run s h) ≤ sumOver (registers g) s h + isOpen g s
  | [], s, _ => by simp [sumOver, run]
  | a :: t, s, hb => by
    have h1 := registers_step g s hb a
    have h2 := refunds_le_registrations g t (next s a) (backed_next hb a)
    simp only [sumOver, run]
    omega

/-- **P5.** Over any history from an id's first state, an authorization is given back no
more often than it was registered: between two refunds of one digest lies a registration
that charged its value again. -/
theorem no_refund_without_registration (g : Digest) (h : List Action) :
    sumOver (reclaims g) init h ≤ sumOver (registers g) init h := by
  have := refunds_le_registrations g h init backed_init
  have h0 : isOpen g init = 0 := rfl
  omega

/-! ## P7: conservation -/

/-- An action that leaves the installation's configuration as it is: not an install. -/
def Action.inPlace : Action → Prop
  | .install _ => False
  | .carry _ _ => False
  | _ => True

/-- **P3**, after a revoke (4.10): with no installation, no charge, reclaim, venue-reclaim
or uninstall is accepted, so the ended installation's counts, totals and records are moved
by no transition until the next install. -/
theorem frozen_without_installation {s : State} (h : s.installed = false) {a : Action} (hin : a.inPlace) :
    step s a = none := by
  cases a with
  | charge now op => simp [step, ChargeOk, h]
  | reclaim now used g => cases hl : lookup g s.regs <;> simp [step, hl, ReclaimOk, h]
  | ret x k => cases hl : lookup k s.recs <;> simp [step, hl, RetOk, h]
  | uninstall => simp [step, h]
  | install _ => exact hin.elim
  | carry _ _ => exact hin.elim

theorem accepted_cfg {s : State} {a : Action} {s' : State} (h : Accepted s a s') (hin : a.inPlace) :
    s'.cfg = s.cfg := by
  cases h with
  | charge _ => rfl
  | reclaim _ _ => rfl
  | ret _ _ => rfl
  | install _ _ => exact hin.elim
  | carry _ _ _ => exact hin.elim
  | uninstall _ => rfl

theorem next_cfg {s : State} {a : Action} (hin : a.inPlace) : (next s a).cfg = s.cfg := by
  cases next_cases s a with
  | inl e => rw [e]
  | inr hacc => exact accepted_cfg hacc hin

/-- Where each step of a kind keeps `X + given back = X before + charged`, a history of
such steps does. -/
theorem conserved {I : State → Prop} {ok : Action → Prop} {X : State → Nat} {C R : State → Action → Nat}
    (hI : ∀ s a, I s → ok a → I (next s a))
    (hstep : ∀ s a, I s → ok a → X (next s a) + R s a = X s + C s a) :
    ∀ (h : List Action) (s : State), I s → (∀ a ∈ h, ok a) →
      X (run s h) + sumOver R s h = X s + sumOver C s h
  | [], s, _, _ => by simp [sumOver, run]
  | a :: t, s, hs, hok => by
    have ha := hok a (List.mem_cons_self ..)
    have h1 := hstep s a hs ha
    have h2 := conserved hI hstep t (next s a) (hI s a hs ha) (fun b hb => hok b (List.mem_cons_of_mem _ hb))
    simp only [sumOver, run]
    omega

/-- What an accepted operation moves of the asset `x`. -/
def chargedOf (x : Asset) (s : State) : Action → Nat
  | .charge now op => if ChargeOk s now op then op.metered x else 0
  | _ => 0

/-- What an accepted reclaim or return gives back of the token `x`: the value of the
registration, or what the return takes off the record. -/
def refundedOf (x : Asset) (s : State) : Action → Nat
  | .reclaim now used g =>
    match lookup g s.regs with
    | some r => if ReclaimOk s now used r ∧ r.token = x then r.value else 0
    | none => 0
  | .ret y k =>
    match lookup k s.recs with
    | some r => if RetOk s r y ∧ r.token = x then r.back y else 0
    | none => 0
  | _ => 0

/-- What an accepted operation charges to the native side: value, the face's amount, gas. -/
def chargedN (s : State) : Action → Nat
  | .charge now op => if ChargeOk s now op then op.chargeN s.cfg else 0
  | _ => 0

/-- What an accepted reclaim or return gives back on the native side, in wei. -/
def refundedN (s : State) : Action → Nat
  | .reclaim now used g =>
    match lookup g s.regs with
    | some r => if ReclaimOk s now used r then r.value * s.cfg.scaleOf r.token else 0
    | none => 0
  | .ret y k =>
    match lookup k s.recs with
    | some r => if RetOk s r y then r.back y * s.cfg.scaleOf r.token else 0
    | none => 0
  | _ => 0

theorem next_charge_pos {s : State} {now : Nat} {op : Op} (h : ChargeOk s now op) :
    next s (.charge now op) = applyCharge s op := by simp [next, step, h]

theorem next_charge_neg {s : State} {now : Nat} {op : Op} (h : ¬ ChargeOk s now op) :
    next s (.charge now op) = s := by simp [next, step, h]

theorem next_reclaim_none {s : State} {now : Nat} {used : Bool} {g : Digest} (h : lookup g s.regs = none) :
    next s (.reclaim now used g) = s := by simp [next, step, h]

theorem next_reclaim_pos {s : State} {now : Nat} {used : Bool} {g : Digest} {r : Reg}
    (h : lookup g s.regs = some r) (hok : ReclaimOk s now used r) :
    next s (.reclaim now used g) = applyReclaim s g r := by simp [next, step, h, hok]

theorem next_reclaim_neg {s : State} {now : Nat} {used : Bool} {g : Digest} {r : Reg}
    (h : lookup g s.regs = some r) (hok : ¬ ReclaimOk s now used r) :
    next s (.reclaim now used g) = s := by simp [next, step, h, hok]

theorem next_ret_none {s : State} {y : Nat} {k : Key} (h : lookup k s.recs = none) :
    next s (.ret y k) = s := by simp [next, step, h]

theorem next_ret_pos {s : State} {y : Nat} {k : Key} {r : Rec} (h : lookup k s.recs = some r)
    (hi : RetOk s r y) : next s (.ret y k) = applyRet s k r y := by simp [next, step, h, hi]

theorem next_ret_neg {s : State} {y : Nat} {k : Key} {r : Rec} (h : lookup k s.recs = some r)
    (hi : ¬ RetOk s r y) : next s (.ret y k) = s := by simp [next, step, h, hi]

theorem next_uninstall_fields (s : State) :
    (next s .uninstall).totalSpent = s.totalSpent ∧ (next s .uninstall).totalSpentN = s.totalSpentN ∧
    (next s .uninstall).count = s.count ∧ (next s .uninstall).native = s.native := by
  by_cases h : s.installed = true <;> simp [next, step, h]

/-- What a reclaim's exactness says of the record the reclaim itself found. -/
theorem reclaim_exact_of {s : State} {now : Nat} {used : Bool} {g : Digest} {r : Reg} (hb : Backed s)
    (hr : lookup g s.regs = some r) (hok : ReclaimOk s now used r) :
    (∀ a, ((applyReclaim s g r).count a).seen = (s.count a).seen ∧
      ((applyReclaim s g r).count a).spent + (if a = r.token ∧ (s.count a).seen = r.chargedIn then r.value else 0) =
        (s.count a).spent ∧
      (applyReclaim s g r).totalSpent a + (if a = r.token ∧ s.cfg.total a ≠ 0 then r.value else 0) = s.totalSpent a) ∧
    (applyReclaim s g r).native.seen = s.native.seen ∧
    (applyReclaim s g r).native.spent + (if s.native.seen = r.chargedIn then r.value * s.cfg.scaleOf r.token else 0) =
      s.native.spent ∧
    (applyReclaim s g r).totalSpentN + (if s.cfg.totalN ≠ 0 then r.value * s.cfg.scaleOf r.token else 0) =
      s.totalSpentN := by
  obtain ⟨r', hr', h1, h2, h3, h4, -⟩ := reclaim_exact hb (Accepted.reclaim hr hok)
  rw [hr] at hr'
  cases hr'
  exact ⟨h1, h2, h3, h4⟩

/-- What a return's exactness says of the record the return itself found. -/
theorem ret_exact_of {s : State} {k : Key} {r : Rec} (hb : Backed s)
    (hr : lookup k s.recs = some r) (y : Nat) (hi : RetOk s r y) :
    (∀ a, ((applyRet s k r y).count a).seen = (s.count a).seen ∧
      ((applyRet s k r y).count a).spent + (if a = r.token ∧ (s.count a).seen = r.period then r.backPart y else 0) =
        (s.count a).spent ∧
      (applyRet s k r y).totalSpent a + (if a = r.token ∧ s.cfg.total a ≠ 0 then r.back y else 0) = s.totalSpent a) ∧
    (applyRet s k r y).native.seen = s.native.seen ∧
    (applyRet s k r y).native.spent + (if s.native.seen = r.period then r.backPart y * s.cfg.scaleOf r.token else 0) =
      s.native.spent ∧
    (applyRet s k r y).totalSpentN + (if s.cfg.totalN ≠ 0 then r.back y * s.cfg.scaleOf r.token else 0) =
      s.totalSpentN := by
  obtain ⟨r', hr', -, -, -, -, h1, h2, h3, h4, -⟩ := ret_exact hb (Accepted.ret hr hi)
  rw [hr] at hr'
  cases hr'
  exact ⟨h1, h2, h3, h4⟩

theorem total_step (x : Asset) (s : State) (a : Action) (hb : Backed s) (ht : s.cfg.total x ≠ 0)
    (hin : a.inPlace) :
    (next s a).totalSpent x + refundedOf x s a = s.totalSpent x + chargedOf x s a := by
  cases a with
  | charge now op =>
    by_cases hc : ChargeOk s now op
    · rw [next_charge_pos hc]
      show (if s.cfg.total x = 0 then s.totalSpent x else s.totalSpent x + op.metered x) + 0 =
        s.totalSpent x + (if ChargeOk s now op then op.metered x else 0)
      simp only [ht, hc, ↓reduceIte, Nat.add_zero]
    · rw [next_charge_neg hc]
      show s.totalSpent x + 0 = s.totalSpent x + (if ChargeOk s now op then op.metered x else 0)
      simp only [hc, ↓reduceIte]
  | reclaim now used g =>
    cases hr : lookup g s.regs with
    | none =>
      have e : refundedOf x s (.reclaim now used g) = 0 := by simp [refundedOf, hr]
      rw [next_reclaim_none hr, e]; rfl
    | some r =>
      by_cases hok : ReclaimOk s now used r
      · have e : refundedOf x s (.reclaim now used g) = if r.token = x then r.value else 0 := by
          simp [refundedOf, hr, hok]
        have := ((reclaim_exact_of hb hr hok).1 x).2.2
        rw [next_reclaim_pos hr hok, e]
        show _ = s.totalSpent x + 0
        by_cases hx : r.token = x
        · subst hx
          split at this
          · simp only [↓reduceIte]; omega
          · next hneg => exact (hneg ⟨rfl, ht⟩).elim
        · split at this
          · next hpos => exact (hx hpos.1.symm).elim
          · split
            · next h => exact (hx h).elim
            · omega
      · have e : refundedOf x s (.reclaim now used g) = 0 := by simp [refundedOf, hr, hok]
        rw [next_reclaim_neg hr hok, e]; rfl
  | ret y k =>
    cases hr : lookup k s.recs with
    | none =>
      have e : refundedOf x s (.ret y k) = 0 := by simp [refundedOf, hr]
      rw [next_ret_none hr, e]; rfl
    | some r =>
      by_cases hi : RetOk s r y
      · have e : refundedOf x s (.ret y k) = if r.token = x then r.back y else 0 := by
          simp [refundedOf, hr, hi]
        have := ((ret_exact_of hb hr y hi).1 x).2.2
        rw [next_ret_pos hr hi, e]
        show _ = s.totalSpent x + 0
        by_cases hx : r.token = x
        · subst hx
          split at this
          · simp only [↓reduceIte]; omega
          · next hneg => exact (hneg ⟨rfl, ht⟩).elim
        · split at this
          · next hpos => exact (hx hpos.1.symm).elim
          · split
            · next h => exact (hx h).elim
            · omega
      · have e : refundedOf x s (.ret y k) = 0 := by simp [refundedOf, hr, hi]
        rw [next_ret_neg hr hi, e]; rfl
  | install c => exact hin.elim
  | carry c p => exact hin.elim
  | uninstall =>
    rw [(next_uninstall_fields s).1]; rfl

/-- **P7**, a total: over a history that installs nothing, an asset's total is what it
was, plus what the accepted operations moved of the asset, less the values the accepted
reclaims gave back. Nothing else moves it, and no refund is cut short. -/
theorem total_conserved (x : Asset) (h : List Action) (s : State) (hb : Backed s)
    (ht : s.cfg.total x ≠ 0) (hin : ∀ a ∈ h, a.inPlace) :
    (run s h).totalSpent x + sumOver (refundedOf x) s h = s.totalSpent x + sumOver (chargedOf x) s h :=
  conserved (I := fun s => Backed s ∧ s.cfg.total x ≠ 0) (ok := Action.inPlace) (X := fun s => s.totalSpent x)
    (fun s a hI hok => ⟨backed_next hI.1 a, by rw [next_cfg hok]; exact hI.2⟩)
    (fun s a hI hok => total_step x s a hI.1 hI.2 hok) h s ⟨hb, ht⟩ hin

theorem totalN_step (s : State) (a : Action) (hb : Backed s) (ht : s.cfg.totalN ≠ 0) (hin : a.inPlace) :
    (next s a).totalSpentN + refundedN s a = s.totalSpentN + chargedN s a := by
  cases a with
  | charge now op =>
    by_cases hc : ChargeOk s now op
    · rw [next_charge_pos hc]
      show (if s.cfg.totalN = 0 then s.totalSpentN else s.totalSpentN + op.chargeN s.cfg) + 0 =
        s.totalSpentN + (if ChargeOk s now op then op.chargeN s.cfg else 0)
      simp only [ht, hc, ↓reduceIte, Nat.add_zero]
    · rw [next_charge_neg hc]
      show s.totalSpentN + 0 = s.totalSpentN + (if ChargeOk s now op then op.chargeN s.cfg else 0)
      simp only [hc, ↓reduceIte]
  | reclaim now used g =>
    cases hr : lookup g s.regs with
    | none =>
      have e : refundedN s (.reclaim now used g) = 0 := by simp [refundedN, hr]
      rw [next_reclaim_none hr, e]; rfl
    | some r =>
      by_cases hok : ReclaimOk s now used r
      · have e : refundedN s (.reclaim now used g) = r.value * s.cfg.scaleOf r.token := by
          simp [refundedN, hr, hok]
        have := (reclaim_exact_of hb hr hok).2.2.2
        simp only [ne_eq, ht, not_false_eq_true, ↓reduceIte] at this
        rw [next_reclaim_pos hr hok, e]
        show _ = s.totalSpentN + 0
        omega
      · have e : refundedN s (.reclaim now used g) = 0 := by simp [refundedN, hr, hok]
        rw [next_reclaim_neg hr hok, e]; rfl
  | ret y k =>
    cases hr : lookup k s.recs with
    | none =>
      have e : refundedN s (.ret y k) = 0 := by simp [refundedN, hr]
      rw [next_ret_none hr, e]; rfl
    | some r =>
      by_cases hi : RetOk s r y
      · have e : refundedN s (.ret y k) = r.back y * s.cfg.scaleOf r.token := by
          simp [refundedN, hr, hi]
        have := (ret_exact_of hb hr y hi).2.2.2
        simp only [ne_eq, ht, not_false_eq_true, ↓reduceIte] at this
        rw [next_ret_pos hr hi, e]
        show _ = s.totalSpentN + 0
        omega
      · have e : refundedN s (.ret y k) = 0 := by simp [refundedN, hr, hi]
        rw [next_ret_neg hr hi, e]; rfl
  | install c => exact hin.elim
  | carry c p => exact hin.elim
  | uninstall =>
    rw [(next_uninstall_fields s).2.1]; rfl

/-- **P7** and **P8**, the native total: over a history that installs nothing it is what
it was, plus each accepted operation's value, gas and face amount, less each accepted
reclaim's value in wei. The face's part is its amount times the scale, with no rounding. -/
theorem totalN_conserved (h : List Action) (s : State) (hb : Backed s) (ht : s.cfg.totalN ≠ 0)
    (hin : ∀ a ∈ h, a.inPlace) :
    (run s h).totalSpentN + sumOver refundedN s h = s.totalSpentN + sumOver chargedN s h :=
  conserved (I := fun s => Backed s ∧ s.cfg.totalN ≠ 0) (ok := Action.inPlace) (X := fun s => s.totalSpentN)
    (fun s a hI hok => ⟨backed_next hI.1 a, by rw [next_cfg hok]; exact hI.2⟩)
    (fun s a hI hok => totalN_step s a hI.1 hI.2 hok) h s ⟨hb, ht⟩ hin

/-! ### A count of a period, within its window -/

/-- An action of a history that stays in the window of marker `m` under the configuration
`c`: no install, and every operation names that window. -/
def Action.inWindow (c : Config) (m : Nat) : Action → Prop
  | .charge _ op => c.mark op.window = m
  | .install _ => False
  | .carry _ _ => False
  | _ => True

theorem inPlace_of_inWindow {c : Config} {m : Nat} {a : Action} (h : a.inWindow c m) : a.inPlace := by
  cases a <;> first | exact h | trivial

/-- The value an accepted reclaim gives back to the count of `x` that the window of marker
`m` sees: its record is of `x`, of that window, and the token's marker is still that window. -/
def refundedAt (m : Nat) (x : Asset) (s : State) : Action → Nat
  | .reclaim now used g =>
    match lookup g s.regs with
    | some r =>
      if ReclaimOk s now used r ∧ r.token = x ∧ (s.count x).seen = r.chargedIn ∧ r.chargedIn = m then r.value
      else 0
    | none => 0
  | .ret y k =>
    match lookup k s.recs with
    | some r =>
      if RetOk s r y ∧ r.token = x ∧ (s.count x).seen = r.period ∧ r.period = m then r.backPart y
      else 0
    | none => 0
  | _ => 0

theorem count_step (m : Nat) (x : Asset) (s : State) (a : Action) (hb : Backed s)
    (hin : a.inWindow s.cfg m) :
    ((next s a).count x).cur m + refundedAt m x s a = (s.count x).cur m + chargedOf x s a := by
  cases a with
  | charge now op =>
    have hm : s.cfg.mark op.window = m := hin
    by_cases hc : ChargeOk s now op
    · rw [next_charge_pos hc, charge_count]
      show _ + 0 = (s.count x).cur m + (if ChargeOk s now op then op.metered x else 0)
      simp only [hc, ↓reduceIte, hm, Nat.add_zero]
      split
      · simp [Count.cur]
      · next hx => rw [metered_eq_zero hx]; rfl
    · rw [next_charge_neg hc]
      show _ + 0 = (s.count x).cur m + (if ChargeOk s now op then op.metered x else 0)
      simp only [hc, ↓reduceIte]
  | reclaim now used g =>
    cases hr : lookup g s.regs with
    | none =>
      have e : refundedAt m x s (.reclaim now used g) = 0 := by simp [refundedAt, hr]
      rw [next_reclaim_none hr, e]; rfl
    | some r =>
      by_cases hok : ReclaimOk s now used r
      · have e : refundedAt m x s (.reclaim now used g) =
            if r.token = x ∧ (s.count x).seen = r.chargedIn ∧ r.chargedIn = m then r.value else 0 := by
          simp [refundedAt, hr, hok]
        obtain ⟨hseen, hspent, -⟩ := (reclaim_exact_of hb hr hok).1 x
        rw [next_reclaim_pos hr hok, e]
        show _ = (s.count x).cur m + 0
        unfold Count.cur
        rw [hseen]
        by_cases h1 : (s.count x).seen = m
        · simp only [h1, ↓reduceIte] at hspent ⊢
          split at hspent
          · next h2 =>
            split
            · omega
            · next h3 => exact (h3 ⟨h2.1.symm, h2.2, h2.2.symm⟩).elim
          · next h2 =>
            split
            · next h3 => exact (h2 ⟨h3.1.symm, h3.2.1⟩).elim
            · omega
        · have hcond : ¬ (r.token = x ∧ (s.count x).seen = r.chargedIn ∧ r.chargedIn = m) :=
            fun h => h1 (h.2.1.trans h.2.2)
          simp only [h1, hcond, ↓reduceIte]
      · have e : refundedAt m x s (.reclaim now used g) = 0 := by simp [refundedAt, hr, hok]
        rw [next_reclaim_neg hr hok, e]; rfl
  | ret y k =>
    cases hr : lookup k s.recs with
    | none =>
      have e : refundedAt m x s (.ret y k) = 0 := by simp [refundedAt, hr]
      rw [next_ret_none hr, e]; rfl
    | some r =>
      by_cases hi : RetOk s r y
      · have e : refundedAt m x s (.ret y k) =
            if r.token = x ∧ (s.count x).seen = r.period ∧ r.period = m then r.backPart y else 0 := by
          simp [refundedAt, hr, hi]
        obtain ⟨hseen, hspent, -⟩ := (ret_exact_of hb hr y hi).1 x
        rw [next_ret_pos hr hi, e]
        show _ = (s.count x).cur m + 0
        unfold Count.cur
        rw [hseen]
        by_cases h1 : (s.count x).seen = m
        · simp only [h1, ↓reduceIte] at hspent ⊢
          split at hspent
          · next h2 =>
            split
            · omega
            · next h3 => exact (h3 ⟨h2.1.symm, h2.2, h2.2.symm⟩).elim
          · next h2 =>
            split
            · next h3 => exact (h2 ⟨h3.1.symm, h3.2.1⟩).elim
            · omega
        · have hcond : ¬ (r.token = x ∧ (s.count x).seen = r.period ∧ r.period = m) :=
            fun h => h1 (h.2.1.trans h.2.2)
          simp only [h1, hcond, ↓reduceIte]
      · have e : refundedAt m x s (.ret y k) = 0 := by simp [refundedAt, hr, hi]
        rw [next_ret_neg hr hi, e]; rfl
  | install c => exact hin.elim
  | carry c p => exact hin.elim
  | uninstall =>
    rw [(next_uninstall_fields s).2.2.1]; rfl

/-- **P7**, a count of a period: over a history that stays in one window, the count of an
asset as that window sees it is what it was, plus what the accepted operations moved of
the asset, less the refunds of registrations charged in that window and reclaimed while
the asset's marker is still that window. -/
theorem count_conserved (m : Nat) (x : Asset) (h : List Action) (s : State) (hb : Backed s)
    (hin : ∀ a ∈ h, a.inWindow s.cfg m) :
    ((run s h).count x).cur m + sumOver (refundedAt m x) s h = (s.count x).cur m + sumOver (chargedOf x) s h :=
  conserved (I := fun t => Backed t ∧ t.cfg = s.cfg) (ok := Action.inWindow s.cfg m)
    (X := fun t => (t.count x).cur m)
    (fun t a hI hok => ⟨backed_next hI.1 a, by rw [next_cfg (inPlace_of_inWindow hok)]; exact hI.2⟩)
    (fun t a hI hok => count_step m x t a hI.1 (by rw [hI.2]; exact hok)) h s ⟨hb, rfl⟩ hin

/-- The wei an accepted reclaim gives back to the native count that the window of marker
`m` sees: its record is of that window, and the native marker is still that window. -/
def refundedNAt (m : Nat) (s : State) : Action → Nat
  | .reclaim now used g =>
    match lookup g s.regs with
    | some r =>
      if ReclaimOk s now used r ∧ s.native.seen = r.chargedIn ∧ r.chargedIn = m then
        r.value * s.cfg.scaleOf r.token
      else 0
    | none => 0
  | .ret y k =>
    match lookup k s.recs with
    | some r =>
      if RetOk s r y ∧ s.native.seen = r.period ∧ r.period = m then
        r.backPart y * s.cfg.scaleOf r.token
      else 0
    | none => 0
  | _ => 0

theorem native_step (m : Nat) (s : State) (a : Action) (hb : Backed s) (hin : a.inWindow s.cfg m) :
    (next s a).native.cur m + refundedNAt m s a = s.native.cur m + chargedN s a := by
  cases a with
  | charge now op =>
    have hm : s.cfg.mark op.window = m := hin
    by_cases hc : ChargeOk s now op
    · rw [next_charge_pos hc]
      show (if s.cfg.mark op.window = m then s.native.cur (s.cfg.mark op.window) + op.chargeN s.cfg else 0) + 0 =
        s.native.cur m + (if ChargeOk s now op then op.chargeN s.cfg else 0)
      simp only [hc, hm, ↓reduceIte, Nat.add_zero]
    · rw [next_charge_neg hc]
      show _ + 0 = s.native.cur m + (if ChargeOk s now op then op.chargeN s.cfg else 0)
      simp only [hc, ↓reduceIte]
  | reclaim now used g =>
    cases hr : lookup g s.regs with
    | none =>
      have e : refundedNAt m s (.reclaim now used g) = 0 := by simp [refundedNAt, hr]
      rw [next_reclaim_none hr, e]; rfl
    | some r =>
      by_cases hok : ReclaimOk s now used r
      · have e : refundedNAt m s (.reclaim now used g) =
            if s.native.seen = r.chargedIn ∧ r.chargedIn = m then r.value * s.cfg.scaleOf r.token else 0 := by
          simp [refundedNAt, hr, hok]
        obtain ⟨-, hseen, hspent, -⟩ := reclaim_exact_of hb hr hok
        rw [next_reclaim_pos hr hok, e]
        show _ = s.native.cur m + 0
        unfold Count.cur
        rw [hseen]
        by_cases h1 : s.native.seen = m
        · simp only [h1, ↓reduceIte] at hspent ⊢
          split at hspent
          · next h2 =>
            split
            · omega
            · next h3 => exact (h3 ⟨h2, h2.symm⟩).elim
          · next h2 =>
            split
            · next h3 => exact (h2 h3.1).elim
            · omega
        · have hcond : ¬ (s.native.seen = r.chargedIn ∧ r.chargedIn = m) := fun h => h1 (h.1.trans h.2)
          simp only [h1, hcond, ↓reduceIte]
      · have e : refundedNAt m s (.reclaim now used g) = 0 := by simp [refundedNAt, hr, hok]
        rw [next_reclaim_neg hr hok, e]; rfl
  | ret y k =>
    cases hr : lookup k s.recs with
    | none =>
      have e : refundedNAt m s (.ret y k) = 0 := by simp [refundedNAt, hr]
      rw [next_ret_none hr, e]; rfl
    | some r =>
      by_cases hi : RetOk s r y
      · have e : refundedNAt m s (.ret y k) =
            if s.native.seen = r.period ∧ r.period = m then r.backPart y * s.cfg.scaleOf r.token else 0 := by
          simp [refundedNAt, hr, hi]
        obtain ⟨-, hseen, hspent, -⟩ := ret_exact_of hb hr y hi
        rw [next_ret_pos hr hi, e]
        show _ = s.native.cur m + 0
        unfold Count.cur
        rw [hseen]
        by_cases h1 : s.native.seen = m
        · simp only [h1, ↓reduceIte] at hspent ⊢
          split at hspent
          · next h2 =>
            split
            · omega
            · next h3 => exact (h3 ⟨h2, h2.symm⟩).elim
          · next h2 =>
            split
            · next h3 => exact (h2 h3.1).elim
            · omega
        · have hcond : ¬ (s.native.seen = r.period ∧ r.period = m) := fun h => h1 (h.1.trans h.2)
          simp only [h1, hcond, ↓reduceIte]
      · have e : refundedNAt m s (.ret y k) = 0 := by simp [refundedNAt, hr, hi]
        rw [next_ret_neg hr hi, e]; rfl
  | install c => exact hin.elim
  | carry c p => exact hin.elim
  | uninstall =>
    rw [(next_uninstall_fields s).2.2.2]; rfl

/-- **P7** and **P8**, the native count of a period: over a history that stays in one
window, the native count as that window sees it is what it was, plus each accepted
operation's value, gas and face amount, less the wei of the refunds of registrations
charged in that window and reclaimed while the native marker is still that window. -/
theorem native_conserved (m : Nat) (h : List Action) (s : State) (hb : Backed s)
    (hin : ∀ a ∈ h, a.inWindow s.cfg m) :
    (run s h).native.cur m + sumOver (refundedNAt m) s h = s.native.cur m + sumOver chargedN s h :=
  conserved (I := fun t => Backed t ∧ t.cfg = s.cfg) (ok := Action.inWindow s.cfg m)
    (X := fun t => t.native.cur m)
    (fun t a hI hok => ⟨backed_next hI.1 a, by rw [next_cfg (inPlace_of_inWindow hok)]; exact hI.2⟩)
    (fun t a hI hok => native_step m t a hI.1 (by rw [hI.2]; exact hok)) h s ⟨hb, rfl⟩ hin

/-- **P7**, the turn of a period, the native side: an accepted operation that names
another window than the native marker starts the native count from its own charge. -/
theorem turn_drops_the_native_count {s : State} {op : Op} (h : s.native.seen ≠ s.cfg.mark op.window) :
    (applyCharge s op).native = ⟨op.chargeN s.cfg, s.cfg.mark op.window⟩ := by
  show (⟨s.native.cur (s.cfg.mark op.window) + op.chargeN s.cfg, s.cfg.mark op.window⟩ : Count) = _
  simp [Count.cur, h]

/-- **P7**, the turn of a period: an accepted operation that names another window than an
asset's marker starts that asset's count from its own amount; an asset it does not charge
keeps its count and its marker. -/
theorem turn_drops_the_count {s : State} {op : Op} (x : Asset) :
    (x ∈ op.touched → (s.count x).seen ≠ s.cfg.mark op.window →
      (applyCharge s op).count x = ⟨op.metered x, s.cfg.mark op.window⟩) ∧
    (x ∉ op.touched → (applyCharge s op).count x = s.count x) := by
  refine ⟨fun hin hne => ?_, fun hin => ?_⟩
  · simp [charge_count, hin, Count.cur, hne]
  · simp [charge_count, hin]

/-! ### One budget in a window, two across a turn -/

theorem run_append (s : State) (h₁ h₂ : List Action) : run s (h₁ ++ h₂) = run (run s h₁) h₂ := by
  induction h₁ generalizing s with
  | nil => rfl
  | cons a t ih => exact ih (next s a)

theorem reachable_run {s : State} (hs : Reachable s) (h : List Action) : Reachable (run s h) := by
  obtain ⟨h0, rfl⟩ := hs
  exact ⟨h0 ++ h, (run_append init h0 h).symm⟩

theorem run_cfg : ∀ (h : List Action) (s : State), (∀ a ∈ h, a.inPlace) → (run s h).cfg = s.cfg
  | [], _, _ => rfl
  | a :: t, s, hin => by
    have h1 := run_cfg t (next s a) (fun b hb => hin b (List.mem_cons_of_mem _ hb))
    have h2 := next_cfg (s := s) (hin a (List.mem_cons_self ..))
    simp only [run]
    rw [h1, h2]

theorem sumOver_append (f : State → Action → Nat) (s : State) (h₁ h₂ : List Action) :
    sumOver f s (h₁ ++ h₂) = sumOver f s h₁ + sumOver f (run s h₁) h₂ := by
  induction h₁ generalizing s with
  | nil => simp [sumOver, run]
  | cons a t ih => simp only [List.cons_append, sumOver, run, ih (next s a)]; omega

theorem cur_le_spent (c : Count) (m : Nat) : c.cur m ≤ c.spent := by
  unfold Count.cur
  split
  · exact Nat.le_refl _
  · exact Nat.zero_le _

/-- **One budget in a window.** Over a history that stays in one window, from any
reachable state, what the accepted operations charge of an asset is at most its budget and
what that window's reclaims gave back: net of refunds, no sequence of operations and
reclaims, of any length, spends more than one budget of a window. -/
theorem window_spends_one_budget (m : Nat) (x : Asset) (h : List Action) {s : State} (hs : Reachable s)
    (hin : ∀ a ∈ h, a.inWindow s.cfg m) :
    sumOver (chargedOf x) s h ≤ s.cfg.budget x + sumOver (refundedAt m x) s h := by
  have hc := count_conserved m x h s (reachable_backed hs) hin
  have hb := (period_counts_within_budget (reachable_run hs h)).2 x
  rw [run_cfg h s (fun a ha => inPlace_of_inWindow (hin a ha))] at hb
  have hle := cur_le_spent ((run s h).count x) m
  omega

/-- The same on the native side: value, gas and the face's scaled amounts of one window
are within the native budget and that window's refunds in wei. -/
theorem window_spends_one_native_budget (m : Nat) (h : List Action) {s : State} (hs : Reachable s)
    (hin : ∀ a ∈ h, a.inWindow s.cfg m) :
    sumOver chargedN s h ≤ s.cfg.budgetN + sumOver (refundedNAt m) s h := by
  have hc := native_conserved m h s (reachable_backed hs) hin
  have hb := (period_counts_within_budget (reachable_run hs h)).1
  rw [run_cfg h s (fun a ha => inPlace_of_inWindow (hin a ha))] at hb
  have hle := cur_le_spent (run s h).native m
  omega

/-- **Two budgets across a turn.** Over a history that stays in one window and then in
another, the accepted operations charge of an asset at most two budgets and what the
reclaims gave back to each window: the most that the turn of a period lets through. -/
theorem two_windows_two_budgets (m₁ m₂ : Nat) (x : Asset) (h₁ h₂ : List Action) {s : State}
    (hs : Reachable s) (hin₁ : ∀ a ∈ h₁, a.inWindow s.cfg m₁) (hin₂ : ∀ a ∈ h₂, a.inWindow s.cfg m₂) :
    sumOver (chargedOf x) s (h₁ ++ h₂) ≤
      2 * s.cfg.budget x + sumOver (refundedAt m₁ x) s h₁ + sumOver (refundedAt m₂ x) (run s h₁) h₂ := by
  have e := run_cfg h₁ s (fun a ha => inPlace_of_inWindow (hin₁ a ha))
  have a1 := window_spends_one_budget m₁ x h₁ hs hin₁
  have a2 := window_spends_one_budget m₂ x h₂ (reachable_run hs h₁) (by rw [e]; exact hin₂)
  rw [e] at a2
  rw [sumOver_append]
  omega

/-- The same on the native side. -/
theorem two_windows_two_native_budgets (m₁ m₂ : Nat) (h₁ h₂ : List Action) {s : State}
    (hs : Reachable s) (hin₁ : ∀ a ∈ h₁, a.inWindow s.cfg m₁) (hin₂ : ∀ a ∈ h₂, a.inWindow s.cfg m₂) :
    sumOver chargedN s (h₁ ++ h₂) ≤
      2 * s.cfg.budgetN + sumOver (refundedNAt m₁) s h₁ + sumOver (refundedNAt m₂) (run s h₁) h₂ := by
  have e := run_cfg h₁ s (fun a ha => inPlace_of_inWindow (hin₁ a ha))
  have a1 := window_spends_one_native_budget m₁ h₁ hs hin₁
  have a2 := window_spends_one_native_budget m₂ h₂ (reachable_run hs h₁) (by rw [e]; exact hin₂)
  rw [e] at a2
  rw [sumOver_append]
  omega

/-! ### Rotation -/

/-- **P7**, a rotation: an install that carries raises no count. Each starts at or below
what the ended installation held, and within the new limit. -/
theorem carry_raises_no_count (s : State) (c : Config) (p : State) :
    (∀ a, ((applyCarry s c p).count a).spent ≤ (p.count a).spent ∧
      (applyCarry s c p).totalSpent a ≤ p.totalSpent a) ∧
    (applyCarry s c p).native.spent ≤ p.native.spent ∧ (applyCarry s c p).totalSpentN ≤ p.totalSpentN := by
  refine ⟨fun a => ⟨?_, ?_⟩, ?_, ?_⟩
  · show (match c.limit a with
        | some l => if c.period = p.cfg.period then (⟨min (p.count a).spent l.budget, (p.count a).seen⟩ : Count) else ⟨0, 0⟩
        | none => ⟨0, 0⟩).spent ≤ _
    split
    · split
      · exact Nat.min_le_left _ _
      · exact Nat.zero_le _
    · exact Nat.zero_le _
  · show (if c.total a ≠ 0 ∧ p.cfg.total a ≠ 0 then min (p.totalSpent a) (c.total a) else 0) ≤ _
    split
    · exact Nat.min_le_left _ _
    · exact Nat.zero_le _
  · show (if c.period = p.cfg.period ∧ c.face = p.cfg.face then
        (⟨min p.native.spent c.budgetN, p.native.seen⟩ : Count) else ⟨0, 0⟩).spent ≤ _
    split
    · exact Nat.min_le_left _ _
    · exact Nat.zero_le _
  · show (if c.totalN ≠ 0 ∧ p.cfg.totalN ≠ 0 then min p.totalSpentN c.totalN else 0) ≤ _
    split
    · exact Nat.min_le_left _ _
    · exact Nat.zero_le _

/-- **P7**, a rotation: the records end with their installation. After an accepted
install, plain or carrying, no reclaim is accepted until a new registration: what a
registration open at the rotation charged stays in the carried counts, and its refund is lost. -/
theorem no_reclaim_after_install {s s' : State} {a : Action} (h : Accepted s a s') (hin : ¬ a.inPlace)
    (now : Nat) (used : Bool) (g : Digest) : step s' (.reclaim now used g) = none := by
  cases h with
  | charge _ => exact (hin trivial).elim
  | reclaim _ _ => exact (hin trivial).elim
  | ret _ _ => exact (hin trivial).elim
  | install _ _ => rfl
  | carry _ _ _ => rfl
  | uninstall _ => exact (hin trivial).elim

/-- The venue records end with their installation too: after an accepted install, plain
or carrying, no return is accepted until a new funding. -/
theorem no_return_after_install {s s' : State} {a : Action} (h : Accepted s a s') (hin : ¬ a.inPlace)
    (y : Nat) (k : Key) : step s' (.ret y k) = none := by
  cases h with
  | charge _ => exact (hin trivial).elim
  | reclaim _ _ => exact (hin trivial).elim
  | ret _ _ => exact (hin trivial).elim
  | install _ _ => rfl
  | carry _ _ _ => rfl
  | uninstall _ => exact (hin trivial).elim

/-! ## P5, the venue records: a name gives back at most what it was funded -/

/-- The sum of the record under `k`, 0 where there is none. -/
def recSum (k : Key) (s : State) : Nat := recSumL k s.recs

/-- What an accepted operation charges under the name `k`. -/
def fundedOf (k : Key) (s : State) : Action → Nat
  | .charge now op => if ChargeOk s now op then fundsAt k op.funds else 0
  | _ => 0

/-- What an accepted return under the name `k` gives back. -/
def returnedOf (k : Key) (s : State) : Action → Nat
  | .ret y k' =>
    match lookup k' s.recs with
    | some r => if RetOk s r y ∧ k' = k then r.back y else 0
    | none => 0
  | _ => 0

theorem recSum_step (k : Key) (s : State) (a : Action) (hin : a.inPlace) :
    recSum k (next s a) + returnedOf k s a = recSum k s + fundedOf k s a := by
  cases a with
  | charge now op =>
    by_cases hc : ChargeOk s now op
    · rw [next_charge_pos hc]
      show recSumL k (fundRecs (s.cfg.mark op.window) s.recs op.funds) + 0 =
        recSumL k s.recs + (if ChargeOk s now op then fundsAt k op.funds else 0)
      rw [ite_eq_left hc, recSumL_fundRecs, Nat.add_zero]
    · rw [next_charge_neg hc]
      show recSumL k s.recs + 0 = recSumL k s.recs + (if ChargeOk s now op then fundsAt k op.funds else 0)
      rw [ite_eq_right hc]
  | reclaim now used g =>
    cases hr : lookup g s.regs with
    | none => rw [next_reclaim_none hr]; rfl
    | some r =>
      by_cases hok : ReclaimOk s now used r
      · rw [next_reclaim_pos hr hok]; rfl
      · rw [next_reclaim_neg hr hok]; rfl
  | ret y k' =>
    cases hr : lookup k' s.recs with
    | none =>
      have e : returnedOf k s (.ret y k') = 0 := by simp [returnedOf, hr]
      rw [next_ret_none hr, e]; rfl
    | some r =>
      by_cases hi : RetOk s r y
      · have e : returnedOf k s (.ret y k') = if k' = k then r.back y else 0 := by
          simp [returnedOf, hr, hi]
        rw [next_ret_pos hr hi, e]
        show recSumL k ((k', r.after y) :: erase k' s.recs) + _ = recSumL k s.recs + 0
        by_cases hk : k' = k
        · subst hk
          rw [recSumL_cons_self, ite_eq_left rfl]
          have hs : recSumL k' s.recs = r.sum := by simp [recSumL, hr]
          have hb := back_le_sum r y
          show r.sum - r.back y + r.back y = _
          omega
        · rw [recSumL_cons_other hk, recSumL_erase_other hk, ite_eq_right hk]
      · have e : returnedOf k s (.ret y k') = 0 := by simp [returnedOf, hr, hi]
        rw [next_ret_neg hr hi, e]; rfl
  | install c => exact hin.elim
  | carry c p => exact hin.elim
  | uninstall => by_cases h : s.installed = true <;> simp [next, step, h, recSum, returnedOf, fundedOf]

/-- **P5, the records.** Over a history that installs nothing, what the accepted returns
under a name gave back, plus what its record still holds, is what the record held at the
start plus what the accepted operations funded under the name: a name returns at most what
it was funded. -/
theorem returns_le_fundings (k : Key) (h : List Action) (s : State) (hin : ∀ a ∈ h, a.inPlace) :
    recSum k (run s h) + sumOver (returnedOf k) s h = recSum k s + sumOver (fundedOf k) s h :=
  conserved (I := fun _ => True) (ok := Action.inPlace) (X := recSum k)
    (fun _ _ _ _ => trivial) (fun s a _ hok => recSum_step k s a hok) h s trivial hin

/-! ## P8: the scaling -/

theorem faceAmount_some {op : Op} {c : Config} {f : Face} (h : c.face = some f) :
    op.faceAmount c = op.metered f.token * f.scale := by simp [Op.faceAmount, h]

theorem faceAmount_none {op : Op} {c : Config} (h : c.face = none) : op.faceAmount c = 0 := by
  simp [Op.faceAmount, h]

/-- **P8.** An accepted operation adds to the native count, as its window sees it, exactly
its value, its gas and its face amount, which is what it moves of the face times the
face's scale (`faceAmount_some`), with no rounding; and that amount, with the value, is
within the cap of one operation. A reclaim takes exactly the recorded value times the
scale off again (`reclaim_exact`). -/
theorem charge_native_exact {s : State} {now : Nat} {op : Op} (h : ChargeOk s now op) :
    (applyCharge s op).native.cur (s.cfg.mark op.window) =
      s.native.cur (s.cfg.mark op.window) + op.value + op.gas + op.faceAmount s.cfg ∧
    op.value + op.faceAmount s.cfg ≤ s.cfg.capN := by
  refine ⟨?_, h.2.2.2.2.2.2.1⟩
  show (if s.cfg.mark op.window = s.cfg.mark op.window then
      s.native.cur (s.cfg.mark op.window) + op.chargeN s.cfg else 0) = _
  simp only [↓reduceIte, Op.chargeN]
  omega

end Accounting
