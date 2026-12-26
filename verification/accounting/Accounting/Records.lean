import Accounting.Bounds

/-!
The records of registered x402 authorizations and the counters that hold their charges.
The invariant `Backed` says that every counter a reclaim is to lower holds at least the
values of the open records it would give back. From it, P4 of the specification: a
successful reclaim lowers each counter it names by exactly the recorded value, and no
`min` of the specification's 4.4 ever binds.
-/
namespace Accounting

/-- The values of the open records of token `t` charged in the window of marker `k`. -/
def openAt (t : Asset) (k : Nat) : List (Digest × Reg) → Nat
  | [] => 0
  | p :: rest => (if p.2.token = t ∧ p.2.chargedIn = k then p.2.value else 0) + openAt t k rest

/-- The values of all open records of token `t`. -/
def openAll (t : Asset) : List (Digest × Reg) → Nat
  | [] => 0
  | p :: rest => (if p.2.token = t then p.2.value else 0) + openAll t rest

theorem openAt_append (t k : Nat) (l₁ l₂ : List (Digest × Reg)) :
    openAt t k (l₁ ++ l₂) = openAt t k l₁ + openAt t k l₂ := by
  induction l₁ with
  | nil => simp [openAt]
  | cons p rest ih => simp only [List.cons_append, openAt, ih]; omega

theorem openAll_append (t : Nat) (l₁ l₂ : List (Digest × Reg)) :
    openAll t (l₁ ++ l₂) = openAll t l₁ + openAll t l₂ := by
  induction l₁ with
  | nil => simp [openAll]
  | cons p rest ih => simp only [List.cons_append, openAll, ih]; omega

theorem openAt_mkRegs_le (t k m : Nat) (l : List Registration) : openAt t k (mkRegs m l) ≤ regsOf t l := by
  induction l with
  | nil => exact Nat.le_refl _
  | cons r rest ih =>
    have e : mkRegs m (r :: rest) = (r.digest, ⟨r.token, r.value, r.validBefore, m⟩) :: mkRegs m rest := rfl
    rw [e]; simp only [openAt, regsOf]
    split <;> split <;> simp_all <;> omega

theorem openAll_mkRegs (t m : Nat) (l : List Registration) : openAll t (mkRegs m l) = regsOf t l := by
  induction l with
  | nil => rfl
  | cons r rest ih =>
    have e : mkRegs m (r :: rest) = (r.digest, ⟨r.token, r.value, r.validBefore, m⟩) :: mkRegs m rest := rfl
    rw [e]; simp only [openAll, regsOf, ih]

theorem openAt_eq_zero {t k : Nat} {l : List (Digest × Reg)}
    (h : ∀ p ∈ l, p.2.token = t → p.2.chargedIn ≠ k) : openAt t k l = 0 := by
  induction l with
  | nil => rfl
  | cons p rest ih =>
    have h1 := h p (List.mem_cons_self ..)
    have h2 := ih (fun q hq => h q (List.mem_cons_of_mem _ hq))
    simp only [openAt, h2]
    split
    · next hc => exact (h1 hc.1 hc.2).elim
    · rfl

theorem openAt_erase {g : Digest} {r : Reg} (t k : Nat) {l : List (Digest × Reg)} (h : lookup g l = some r) :
    openAt t k (erase g l) + (if r.token = t ∧ r.chargedIn = k then r.value else 0) = openAt t k l := by
  induction l with
  | nil => cases h
  | cons p rest ih =>
    obtain ⟨j, v⟩ := p
    simp only [lookup] at h
    simp only [erase]
    split at h
    · next hj => cases h; simp only [hj, ↓reduceIte, openAt]; omega
    · next hj => simp only [hj, ↓reduceIte, openAt]; have := ih h; omega

theorem openAll_erase {g : Digest} {r : Reg} (t : Nat) {l : List (Digest × Reg)} (h : lookup g l = some r) :
    openAll t (erase g l) + (if r.token = t then r.value else 0) = openAll t l := by
  induction l with
  | nil => cases h
  | cons p rest ih =>
    obtain ⟨j, v⟩ := p
    simp only [lookup] at h
    simp only [erase]
    split at h
    · next hj => cases h; simp only [hj, ↓reduceIte, openAll]; omega
    · next hj => simp only [hj, ↓reduceIte, openAll]; have := ih h; omega

theorem mem_of_mem_erase {g : Digest} {p : Digest × Reg} {l : List (Digest × Reg)} (h : p ∈ erase g l) : p ∈ l := by
  induction l with
  | nil => cases h
  | cons q rest ih =>
    obtain ⟨j, v⟩ := q
    simp only [erase] at h
    split at h
    · exact List.mem_cons_of_mem _ h
    · cases h with
      | head => exact List.mem_cons_self ..
      | tail _ h' => exact List.mem_cons_of_mem _ (ih h')

theorem lookup_mem {β : Type} {k : Nat} {v : β} {l : List (Nat × β)} (h : lookup k l = some v) : (k, v) ∈ l := by
  induction l with
  | nil => cases h
  | cons q rest ih =>
    obtain ⟨j, w⟩ := q
    simp only [lookup] at h
    split at h
    · next hj => cases h; subst hj; exact List.mem_cons_self ..
    · exact List.mem_cons_of_mem _ (ih h)

theorem key_mem_of_mem_erase {g k : Digest} {l : List (Digest × Reg)} (h : k ∈ (erase g l).map (·.1)) :
    k ∈ l.map (·.1) := by
  obtain ⟨p, hp, rfl⟩ := List.mem_map.mp h
  exact List.mem_map.mpr ⟨p, mem_of_mem_erase hp, rfl⟩

theorem erase_keys_nodup {g : Digest} {l : List (Digest × Reg)} (h : (l.map (·.1)).Nodup) :
    ((erase g l).map (·.1)).Nodup := by
  induction l with
  | nil => exact h
  | cons q rest ih =>
    obtain ⟨j, v⟩ := q
    simp only [List.map_cons, List.nodup_cons] at h
    simp only [erase]
    split
    · exact h.2
    · simp only [List.map_cons, List.nodup_cons]
      exact ⟨fun hin => h.1 (key_mem_of_mem_erase hin), ih h.2⟩

theorem mkRegs_keys (m : Nat) (l : List Registration) : (mkRegs m l).map (·.1) = l.map (·.digest) := by
  simp [mkRegs]

theorem token_mem_touched {op : Op} {r : Registration} (h : r ∈ op.regs) : r.token ∈ op.touched := by
  simp only [Op.touched, List.mem_append]
  exact Or.inr (List.mem_map.mpr ⟨r, h, rfl⟩)

theorem regsOf_le_metered (op : Op) (t : Asset) : regsOf t op.regs ≤ op.metered t := by
  simp only [Op.metered]; omega

/-- What an operation moves of an asset counts on the native side for no more than the
face's amount: all of it for the face, nothing for any other asset. -/
theorem metered_scale_le (op : Op) (c : Config) (t : Asset) : op.metered t * c.scaleOf t ≤ op.faceAmount c := by
  unfold Config.scaleOf Op.faceAmount
  split
  · next f _ =>
    split
    · next hf => rw [hf]; exact Nat.le_refl _
    · simp
  · simp

/-- Every counter a reclaim would lower holds at least the open records it would give back. -/
structure Backed (s : State) : Prop where
  /-- one record for a digest -/
  nodup : (s.regs.map (·.1)).Nodup
  /-- a record is of a window no later than its token's marker, which is no later than the native one -/
  marks : ∀ p ∈ s.regs, p.2.chargedIn ≤ (s.count p.2.token).seen ∧ (s.count p.2.token).seen ≤ s.native.seen
  count : ∀ t, openAt t (s.count t).seen s.regs ≤ (s.count t).spent
  total : ∀ t, s.cfg.total t ≠ 0 → openAll t s.regs ≤ s.totalSpent t
  native : ∀ t, openAt t s.native.seen s.regs * s.cfg.scaleOf t ≤ s.native.spent
  totalN : ∀ t, s.cfg.totalN ≠ 0 → openAll t s.regs * s.cfg.scaleOf t ≤ s.totalSpentN

theorem backed_of_no_regs {s : State} (h : s.regs = []) : Backed s where
  nodup := by simp [h]
  marks := by simp [h]
  count := by simp [h, openAt]
  total := by simp [h, openAll]
  native := by simp [h, openAt]
  totalN := by simp [h, openAll]

theorem charge_count (s : State) (op : Op) (a : Asset) :
    (applyCharge s op).count a =
      if a ∈ op.touched then ⟨(s.count a).cur (s.cfg.mark op.window) + op.metered a, s.cfg.mark op.window⟩
      else s.count a := rfl

theorem backed_charge {s : State} {now : Nat} {op : Op} (hb : Backed s) (h : ChargeOk s now op) :
    Backed (applyCharge s op) := by
  obtain ⟨-, -, -, hseen, -, -, -, -, -, -, hregs, hnd⟩ := h
  have hregsE : (applyCharge s op).regs = mkRegs (s.cfg.mark op.window) op.regs ++ s.regs := rfl
  have hnatE : (applyCharge s op).native = ⟨s.native.cur (s.cfg.mark op.window) + op.chargeN s.cfg, s.cfg.mark op.window⟩ := rfl
  -- an earlier record of a token whose marker is not the window named is not of that window
  have hold : ∀ t, (s.count t).seen ≠ s.cfg.mark op.window → openAt t (s.cfg.mark op.window) s.regs = 0 := by
    intro t hne
    refine openAt_eq_zero (fun p hp ht => ?_)
    have := hb.marks p hp
    rw [ht] at this
    omega
  have holdN : s.native.seen ≠ s.cfg.mark op.window → ∀ t, openAt t (s.cfg.mark op.window) s.regs = 0 := by
    intro hne t
    refine openAt_eq_zero (fun p hp _ => ?_)
    have := hb.marks p hp
    omega
  refine ⟨?_, ?_, ?_, ?_, ?_, ?_⟩
  · rw [hregsE, List.map_append, mkRegs_keys, List.nodup_append]
    refine ⟨hnd, hb.nodup, ?_⟩
    intro a ha b hb' hab
    obtain ⟨r, hr, rfl⟩ := List.mem_map.mp ha
    exact (hregs r hr).2.2.2.2.2.2 (hab ▸ hb')
  · intro p hp
    rw [hregsE, List.mem_append] at hp
    rw [hnatE]
    cases hp with
    | inl hnew =>
      obtain ⟨r, hr, rfl⟩ := List.mem_map.mp hnew
      simp only [charge_count, token_mem_touched hr, ↓reduceIte]
      exact ⟨Nat.le_refl _, Nat.le_refl _⟩
    | inr hold' =>
      have := hb.marks p hold'
      rw [charge_count]
      split
      · exact ⟨by show p.2.chargedIn ≤ s.cfg.mark op.window; omega, Nat.le_refl _⟩
      · exact ⟨this.1, by show (s.count p.2.token).seen ≤ s.cfg.mark op.window; omega⟩
  · intro t
    by_cases hin : t ∈ op.touched
    · have e : (applyCharge s op).count t =
          ⟨(s.count t).cur (s.cfg.mark op.window) + op.metered t, s.cfg.mark op.window⟩ := by
        simp [charge_count, hin]
      rw [e, hregsE, openAt_append]
      show openAt t (s.cfg.mark op.window) (mkRegs (s.cfg.mark op.window) op.regs) +
          openAt t (s.cfg.mark op.window) s.regs ≤ (s.count t).cur (s.cfg.mark op.window) + op.metered t
      have hnew := openAt_mkRegs_le t (s.cfg.mark op.window) (s.cfg.mark op.window) op.regs
      have hm := regsOf_le_metered op t
      have hcur : openAt t (s.cfg.mark op.window) s.regs ≤ (s.count t).cur (s.cfg.mark op.window) := by
        unfold Count.cur
        split
        · next hs => have := hb.count t; rw [hs] at this; exact this
        · next hs => rw [hold t hs]; exact Nat.le_refl _
      omega
    · have e : (applyCharge s op).count t = s.count t := by simp [charge_count, hin]
      rw [e, hregsE, openAt_append]
      have hnew := openAt_mkRegs_le t (s.count t).seen (s.cfg.mark op.window) op.regs
      have hz : regsOf t op.regs = 0 :=
        regsOf_eq_zero (fun hmem => hin (by simp only [Op.touched, List.mem_append]; exact Or.inr hmem))
      have := hb.count t
      omega
  · intro t ht
    rw [hregsE, openAll_append, openAll_mkRegs]
    have ht' : s.cfg.total t ≠ 0 := ht
    show _ ≤ (if s.cfg.total t = 0 then s.totalSpent t else s.totalSpent t + op.metered t)
    simp only [ht', ↓reduceIte]
    have := hb.total t ht'
    have hm := regsOf_le_metered op t
    omega
  · intro t
    rw [hregsE, hnatE, openAt_append, Nat.add_mul]
    show _ ≤ s.native.cur (s.cfg.mark op.window) + op.chargeN s.cfg
    have h1 := Nat.mul_le_mul_right (s.cfg.scaleOf t)
      (Nat.le_trans (openAt_mkRegs_le t (s.cfg.mark op.window) (s.cfg.mark op.window) op.regs) (regsOf_le_metered op t))
    have h2 := metered_scale_le op s.cfg t
    have h3 : openAt t (s.cfg.mark op.window) s.regs * s.cfg.scaleOf t ≤ s.native.cur (s.cfg.mark op.window) := by
      unfold Count.cur
      split
      · next hs => have := hb.native t; rw [hs] at this; exact this
      · next hs => rw [holdN hs t]; simp
    have h4 : op.chargeN s.cfg = op.value + op.faceAmount s.cfg + op.gas := rfl
    show openAt t (s.cfg.mark op.window) (mkRegs (s.cfg.mark op.window) op.regs) * (applyCharge s op).cfg.scaleOf t +
        openAt t (s.cfg.mark op.window) s.regs * (applyCharge s op).cfg.scaleOf t ≤ _
    have hc : (applyCharge s op).cfg = s.cfg := rfl
    rw [hc]
    omega
  · intro t ht
    have ht' : s.cfg.totalN ≠ 0 := ht
    have hc : (applyCharge s op).cfg = s.cfg := rfl
    rw [hregsE, hc, openAll_append, openAll_mkRegs, Nat.add_mul]
    show _ ≤ (if s.cfg.totalN = 0 then s.totalSpentN else s.totalSpentN + op.chargeN s.cfg)
    simp only [ht', ↓reduceIte]
    have h1 := Nat.mul_le_mul_right (s.cfg.scaleOf t) (regsOf_le_metered op t)
    have h2 := metered_scale_le op s.cfg t
    have h3 := hb.totalN t ht'
    have h4 : op.chargeN s.cfg = op.value + op.faceAmount s.cfg + op.gas := rfl
    omega

theorem reclaim_count (s : State) (g : Digest) (r : Reg) (a : Asset) :
    (applyReclaim s g r).count a =
      if a = r.token ∧ (s.count a).seen = r.chargedIn then ⟨(s.count a).spent - r.value, (s.count a).seen⟩
      else s.count a := rfl

theorem reclaim_native (s : State) (g : Digest) (r : Reg) :
    (applyReclaim s g r).native =
      if s.native.seen = r.chargedIn then
        ⟨s.native.spent - min (r.value * s.cfg.scaleOf r.token) s.native.spent, s.native.seen⟩
      else s.native := rfl

/-- A reclaim moves no marker. -/
theorem reclaim_seen (s : State) (g : Digest) (r : Reg) (a : Asset) :
    ((applyReclaim s g r).count a).seen = (s.count a).seen := by
  rw [reclaim_count]; split <;> rfl

theorem reclaim_native_seen (s : State) (g : Digest) (r : Reg) :
    (applyReclaim s g r).native.seen = s.native.seen := by
  rw [reclaim_native]; split <;> rfl

theorem value_le_openAt {g : Digest} {r : Reg} {l : List (Digest × Reg)} (h : lookup g l = some r) :
    r.value ≤ openAt r.token r.chargedIn l := by
  have := openAt_erase r.token r.chargedIn h
  simp only [and_self, ↓reduceIte] at this
  omega

theorem value_le_openAll {g : Digest} {r : Reg} {l : List (Digest × Reg)} (h : lookup g l = some r) :
    r.value ≤ openAll r.token l := by
  have := openAll_erase r.token h
  simp only [↓reduceIte] at this
  omega

/-- Only one asset counts on the native side. -/
theorem scaleOf_two (c : Config) {a b : Asset} (h : a ≠ b) : c.scaleOf a = 0 ∨ c.scaleOf b = 0 := by
  unfold Config.scaleOf
  split
  · next f _ =>
    by_cases ha : f.token = a
    · right
      have : ¬ f.token = b := fun hb => h (ha.symm.trans hb)
      simp [this]
    · left; simp [ha]
  · left; rfl

/-- In a backed state every counter a reclaim is to lower holds the refund. -/
theorem refund_held {s : State} (hb : Backed s) {g : Digest} {r : Reg} (hr : lookup g s.regs = some r) :
    ((s.count r.token).seen = r.chargedIn → r.value ≤ (s.count r.token).spent) ∧
    (s.cfg.total r.token ≠ 0 → r.value ≤ s.totalSpent r.token) ∧
    (s.native.seen = r.chargedIn → r.value * s.cfg.scaleOf r.token ≤ s.native.spent) ∧
    (s.cfg.totalN ≠ 0 → r.value * s.cfg.scaleOf r.token ≤ s.totalSpentN) := by
  refine ⟨fun hs => ?_, fun ht => ?_, fun hs => ?_, fun ht => ?_⟩
  · have := hb.count r.token; rw [hs] at this
    exact Nat.le_trans (value_le_openAt hr) this
  · exact Nat.le_trans (value_le_openAll hr) (hb.total r.token ht)
  · have := hb.native r.token; rw [hs] at this
    exact Nat.le_trans (Nat.mul_le_mul_right _ (value_le_openAt hr)) this
  · exact Nat.le_trans (Nat.mul_le_mul_right _ (value_le_openAll hr)) (hb.totalN r.token ht)

/-- Lowering a native counter by a refund keeps what backs the records that stay. -/
theorem refund_keeps (c : Config) {t tok : Asset} {E O v X : Nat}
    (he : E + (if tok = t then v else 0) = O) (hO : O * c.scaleOf t ≤ X) :
    E * c.scaleOf t ≤ X - min (v * c.scaleOf tok) X := by
  have hmin := Nat.min_le_left (v * c.scaleOf tok) X
  by_cases htok : tok = t
  · subst htok
    simp only [↓reduceIte] at he
    rw [← he, Nat.add_mul] at hO
    omega
  · simp only [htok, ↓reduceIte, Nat.add_zero] at he
    subst he
    cases scaleOf_two c htok with
    | inl h0 => rw [h0]; simpa using hO
    | inr h0 => rw [h0]; simp

theorem backed_reclaim {s : State} {g : Digest} {r : Reg} (hb : Backed s) (hr : lookup g s.regs = some r) :
    Backed (applyReclaim s g r) := by
  have hregsE : (applyReclaim s g r).regs = erase g s.regs := rfl
  have hcfg : (applyReclaim s g r).cfg = s.cfg := rfl
  refine ⟨?_, ?_, ?_, ?_, ?_, ?_⟩
  · rw [hregsE]; exact erase_keys_nodup hb.nodup
  · intro p hp
    rw [hregsE] at hp
    rw [reclaim_seen, reclaim_native_seen]
    exact hb.marks p (mem_of_mem_erase hp)
  · intro t
    rw [reclaim_seen, hregsE, reclaim_count]
    have he := openAt_erase t (s.count t).seen hr
    have := hb.count t
    split
    · next hc =>
      obtain ⟨rfl, hk⟩ := hc
      have hx : (if r.token = r.token ∧ r.chargedIn = (s.count r.token).seen then r.value else 0) = r.value := by
        simp [hk]
      rw [hx] at he
      show _ ≤ (s.count r.token).spent - r.value
      omega
    · show _ ≤ (s.count t).spent
      omega
  · intro t ht
    have ht' : s.cfg.total t ≠ 0 := ht
    rw [hregsE]
    have he := openAll_erase t hr
    have := hb.total t ht'
    show _ ≤ (if t = r.token ∧ s.cfg.total t ≠ 0 then s.totalSpent t - min r.value (s.totalSpent t) else s.totalSpent t)
    split
    · next hc =>
      obtain ⟨rfl, -⟩ := hc
      simp only [↓reduceIte] at he
      have := Nat.min_le_left r.value (s.totalSpent r.token)
      omega
    · omega
  · intro t
    rw [reclaim_native_seen, hregsE, hcfg, reclaim_native]
    have he := openAt_erase t s.native.seen hr
    have := hb.native t
    split
    · next hk =>
      have hcond : (r.token = t ∧ r.chargedIn = s.native.seen) ↔ r.token = t :=
        ⟨And.left, fun h => ⟨h, hk.symm⟩⟩
      simp only [hcond] at he
      exact refund_keeps s.cfg he this
    · have hE : openAt t s.native.seen (erase g s.regs) ≤ openAt t s.native.seen s.regs := by omega
      exact Nat.le_trans (Nat.mul_le_mul_right _ hE) this
  · intro t ht
    have ht' : s.cfg.totalN ≠ 0 := ht
    rw [hregsE, hcfg]
    have he := openAll_erase t hr
    have := hb.totalN t ht'
    show _ ≤ (if s.cfg.totalN ≠ 0 then s.totalSpentN - min (r.value * s.cfg.scaleOf r.token) s.totalSpentN
        else s.totalSpentN)
    simp only [ne_eq, ht', not_false_eq_true, ↓reduceIte]
    exact refund_keeps s.cfg he this

theorem backed_init : Backed init := backed_of_no_regs rfl

theorem backed_step (s : State) (a : Action) (s' : State) (hb : Backed s) (h : Accepted s a s') : Backed s' := by
  cases h with
  | charge hc => exact backed_charge hb hc
  | reclaim hr _ => exact backed_reclaim hb hr
  | install _ _ => exact backed_of_no_regs rfl
  | carry _ _ _ => exact backed_of_no_regs rfl
  | uninstall _ => exact ⟨hb.nodup, hb.marks, hb.count, hb.total, hb.native, hb.totalN⟩

theorem reachable_backed {s : State} (h : Reachable s) : Backed s :=
  invariant_reachable backed_init backed_step h

/-- **P4.** A successful reclaim lowers each counter the specification names for it by
exactly the recorded value, or that value in wei on the native side, and changes no other:
each "after, plus the refund" is the "before". So no `min` of the specification's 4.4
binds, and the refusal of its correction D1 never comes. -/
theorem reclaim_exact {s s' : State} {now : Nat} {used : Bool} {g : Digest} (hb : Backed s)
    (h : Accepted s (.reclaim now used g) s') :
    ∃ r, lookup g s.regs = some r ∧
      (∀ a, (s'.count a).seen = (s.count a).seen ∧
        (s'.count a).spent + (if a = r.token ∧ (s.count a).seen = r.chargedIn then r.value else 0) =
          (s.count a).spent ∧
        s'.totalSpent a + (if a = r.token ∧ s.cfg.total a ≠ 0 then r.value else 0) = s.totalSpent a) ∧
      s'.native.seen = s.native.seen ∧
      s'.native.spent + (if s.native.seen = r.chargedIn then r.value * s.cfg.scaleOf r.token else 0) =
        s.native.spent ∧
      s'.totalSpentN + (if s.cfg.totalN ≠ 0 then r.value * s.cfg.scaleOf r.token else 0) = s.totalSpentN ∧
      s'.cfg = s.cfg ∧ s'.installed = s.installed ∧ s'.epoch = s.epoch ∧ s'.regs = erase g s.regs := by
  cases h with
  | reclaim hr hok =>
    rename_i r
    have hh := refund_held hb hr
    refine ⟨r, hr, fun a => ⟨reclaim_seen .., ?_, ?_⟩, reclaim_native_seen .., ?_, ?_, rfl, rfl, rfl, rfl⟩
    · rw [reclaim_count]
      split
      · next hc =>
        obtain ⟨rfl, hk⟩ := hc
        have := hh.1 hk
        show (s.count r.token).spent - r.value + r.value = _
        omega
      · show (s.count a).spent + 0 = _; omega
    · show (if a = r.token ∧ s.cfg.total a ≠ 0 then s.totalSpent a - min r.value (s.totalSpent a) else s.totalSpent a) +
          (if a = r.token ∧ s.cfg.total a ≠ 0 then r.value else 0) = s.totalSpent a
      split
      · next hc =>
        obtain ⟨rfl, ht⟩ := hc
        have := hh.2.1 ht
        rw [Nat.min_eq_left this]; omega
      · omega
    · rw [reclaim_native]
      split
      · next hk =>
        have := hh.2.2.1 hk
        show s.native.spent - min (r.value * s.cfg.scaleOf r.token) s.native.spent + _ = _
        rw [Nat.min_eq_left this]; omega
      · show s.native.spent + 0 = _; omega
    · show (if s.cfg.totalN ≠ 0 then s.totalSpentN - min (r.value * s.cfg.scaleOf r.token) s.totalSpentN
          else s.totalSpentN) + (if s.cfg.totalN ≠ 0 then r.value * s.cfg.scaleOf r.token else 0) = s.totalSpentN
      split
      · next ht =>
        have := hh.2.2.2 ht
        rw [Nat.min_eq_left this]; omega
      · omega

/-- **P6.** A reclaim changes no period count as a window other than the record's sees
it: a registration of an earlier window returns to the totals alone. -/
theorem reclaim_leaves_other_windows {s s' : State} {now : Nat} {used : Bool} {g : Digest}
    (h : Accepted s (.reclaim now used g) s') :
    ∃ r, lookup g s.regs = some r ∧ ∀ m, m ≠ r.chargedIn →
      (∀ a, (s'.count a).cur m = (s.count a).cur m) ∧ s'.native.cur m = s.native.cur m := by
  cases h with
  | reclaim hr hok =>
    rename_i r
    refine ⟨r, hr, fun m hm => ⟨fun a => ?_, ?_⟩⟩
    · rw [reclaim_count]
      split
      · next hc =>
        have hne : ¬ (s.count a).seen = m := fun e => hm (e.symm.trans hc.2)
        simp [Count.cur, hne]
      · rfl
    · rw [reclaim_native]
      split
      · next hc =>
        have hne : ¬ s.native.seen = m := fun e => hm (e.symm.trans hc)
        simp [Count.cur, hne]
      · rfl

end Accounting
