import Accounting.Funds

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

theorem lookup_mem {α β : Type} [DecidableEq α] {k : α} {v : β} {l : List (α × β)} (h : lookup k l = some v) : (k, v) ∈ l := by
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
  exact Or.inl (Or.inr (List.mem_map.mpr ⟨r, h, rfl⟩))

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

/-- Every counter a reclaim or a return would lower holds at least what it would give
back: on a window's count, the registrations of the window and the parts of the venue
records charged in it; on a total, every registration and every record's sum. -/
structure Backed (s : State) : Prop where
  /-- one record for a digest -/
  nodup : (s.regs.map (·.1)).Nodup
  /-- a record is of a window no later than its token's marker, which is no later than the native one -/
  marks : ∀ p ∈ s.regs, p.2.chargedIn ≤ (s.count p.2.token).seen ∧ (s.count p.2.token).seen ≤ s.native.seen
  count : ∀ t, openAt t (s.count t).seen s.regs + partsAt t (s.count t).seen s.recs ≤ (s.count t).spent
  total : ∀ t, s.cfg.total t ≠ 0 → openAll t s.regs + sumsAll t s.recs ≤ s.totalSpent t
  native : ∀ t, (openAt t s.native.seen s.regs + partsAt t s.native.seen s.recs) * s.cfg.scaleOf t ≤ s.native.spent
  totalN : ∀ t, s.cfg.totalN ≠ 0 → (openAll t s.regs + sumsAll t s.recs) * s.cfg.scaleOf t ≤ s.totalSpentN
  /-- one venue record for a name -/
  recNodup : (s.recs.map (·.1)).Nodup
  /-- a venue record's period is no later than its token's marker, which is no later than the native one -/
  recMarks : ∀ q ∈ s.recs, q.2.period ≤ (s.count q.2.token).seen ∧ (s.count q.2.token).seen ≤ s.native.seen
  /-- the part of a record charged in its period is within its sum -/
  parts : ∀ q ∈ s.recs, q.2.part ≤ q.2.sum
  /-- a venue record's token is the one its key names -/
  recTokens : ∀ q ∈ s.recs, q.2.token = q.1.2

theorem backed_of_none {s : State} (h : s.regs = []) (h2 : s.recs = []) : Backed s where
  nodup := by simp [h]
  marks := by simp [h]
  count := by simp [h, h2, openAt, partsAt]
  total := by simp [h, h2, openAll, sumsAll]
  native := by simp [h, h2, openAt, partsAt]
  totalN := by simp [h, h2, openAll, sumsAll]
  recNodup := by simp [h2]
  recMarks := by simp [h2]
  parts := by simp [h2]
  recTokens := by simp [h2]

theorem charge_count (s : State) (op : Op) (a : Asset) :
    (applyCharge s op).count a =
      if a ∈ op.touched then ⟨(s.count a).cur (s.cfg.mark op.window) + op.metered a, s.cfg.mark op.window⟩
      else s.count a := rfl

theorem charge_recs (s : State) (op : Op) :
    (applyCharge s op).recs = fundRecs (s.cfg.mark op.window) s.recs op.funds := rfl

theorem backed_charge {s : State} {now : Nat} {op : Op} (hb : Backed s) (h : ChargeOk s now op) :
    Backed (applyCharge s op) := by
  obtain ⟨-, -, -, hseen, -, -, -, -, -, -, hregs, hnd, hfunds⟩ := h
  have hfit : FundsFit (s.cfg.mark op.window) s.recs op.funds := fundsFit_of_ok hfunds hb.recTokens
  have hregsE : (applyCharge s op).regs = mkRegs (s.cfg.mark op.window) op.regs ++ s.regs := rfl
  have hrecsE : (applyCharge s op).recs = fundRecs (s.cfg.mark op.window) s.recs op.funds := rfl
  have hnatE : (applyCharge s op).native = ⟨s.native.cur (s.cfg.mark op.window) + op.chargeN s.cfg, s.cfg.mark op.window⟩ := rfl
  have hcfgE : (applyCharge s op).cfg = s.cfg := rfl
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
  have holdP : ∀ t, (s.count t).seen ≠ s.cfg.mark op.window → partsAt t (s.cfg.mark op.window) s.recs = 0 := by
    intro t hne
    refine partsAt_eq_zero (fun q hq ht => ?_)
    have := hb.recMarks q hq
    rw [ht] at this
    omega
  have holdPN : s.native.seen ≠ s.cfg.mark op.window → ∀ t, partsAt t (s.cfg.mark op.window) s.recs = 0 := by
    intro hne t
    refine partsAt_eq_zero (fun q hq _ => ?_)
    have := hb.recMarks q hq
    omega
  have hmet : ∀ t, regsOf t op.regs + fundsOf t op.funds ≤ op.metered t := by
    intro t; unfold Op.metered; omega
  refine ⟨?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_⟩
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
      rw [e, hregsE, hrecsE, openAt_append]
      show openAt t (s.cfg.mark op.window) (mkRegs (s.cfg.mark op.window) op.regs) +
          openAt t (s.cfg.mark op.window) s.regs +
          partsAt t (s.cfg.mark op.window) (fundRecs (s.cfg.mark op.window) s.recs op.funds) ≤
          (s.count t).cur (s.cfg.mark op.window) + op.metered t
      have hnew := openAt_mkRegs_le t (s.cfg.mark op.window) (s.cfg.mark op.window) op.regs
      have hP := partsAt_fundRecs_le (m := s.cfg.mark op.window) t hfit
      have hm := hmet t
      have hcur : openAt t (s.cfg.mark op.window) s.regs + partsAt t (s.cfg.mark op.window) s.recs ≤
          (s.count t).cur (s.cfg.mark op.window) := by
        unfold Count.cur
        split
        · next hs => have := hb.count t; rw [hs] at this; exact this
        · next hs => rw [hold t hs, holdP t hs]; exact Nat.le_refl _
      omega
    · have e : (applyCharge s op).count t = s.count t := by simp [charge_count, hin]
      rw [e, hregsE, hrecsE, openAt_append]
      have hnew := openAt_mkRegs_le t (s.count t).seen (s.cfg.mark op.window) op.regs
      have hz : regsOf t op.regs = 0 :=
        regsOf_eq_zero (fun hmem => hin (by simp only [Op.touched, List.mem_append]; exact Or.inl (Or.inr hmem)))
      have hfz : fundsOf t op.funds = 0 := fundsOf_eq_zero_of_not_touched hin
      have hP := partsAt_fundRecs_le_any (m := s.cfg.mark op.window) t (s.count t).seen hfit
      have := hb.count t
      omega
  · intro t ht
    rw [hregsE, hrecsE, openAll_append, openAll_mkRegs]
    have ht' : s.cfg.total t ≠ 0 := ht
    show _ ≤ (if s.cfg.total t = 0 then s.totalSpent t else s.totalSpent t + op.metered t)
    simp only [ht', ↓reduceIte]
    have := hb.total t ht'
    have hS := sumsAll_fundRecs_le (m := s.cfg.mark op.window) t hfit
    have hm := hmet t
    omega
  · intro t
    rw [hregsE, hrecsE, hnatE, hcfgE]
    show (openAt t (s.cfg.mark op.window) (mkRegs (s.cfg.mark op.window) op.regs ++ s.regs) +
        partsAt t (s.cfg.mark op.window) (fundRecs (s.cfg.mark op.window) s.recs op.funds)) * s.cfg.scaleOf t ≤
        s.native.cur (s.cfg.mark op.window) + op.chargeN s.cfg
    have hsum : openAt t (s.cfg.mark op.window) (mkRegs (s.cfg.mark op.window) op.regs ++ s.regs) +
        partsAt t (s.cfg.mark op.window) (fundRecs (s.cfg.mark op.window) s.recs op.funds) ≤
        op.metered t + (openAt t (s.cfg.mark op.window) s.regs + partsAt t (s.cfg.mark op.window) s.recs) := by
      rw [openAt_append]
      have hnew := openAt_mkRegs_le t (s.cfg.mark op.window) (s.cfg.mark op.window) op.regs
      have hP := partsAt_fundRecs_le (m := s.cfg.mark op.window) t hfit
      have hm := hmet t
      omega
    have h1 : (openAt t (s.cfg.mark op.window) (mkRegs (s.cfg.mark op.window) op.regs ++ s.regs) +
        partsAt t (s.cfg.mark op.window) (fundRecs (s.cfg.mark op.window) s.recs op.funds)) * s.cfg.scaleOf t ≤
        op.metered t * s.cfg.scaleOf t +
        (openAt t (s.cfg.mark op.window) s.regs + partsAt t (s.cfg.mark op.window) s.recs) * s.cfg.scaleOf t := by
      rw [← Nat.add_mul]; exact Nat.mul_le_mul_right _ hsum
    have h2 := metered_scale_le op s.cfg t
    have h3 : (openAt t (s.cfg.mark op.window) s.regs + partsAt t (s.cfg.mark op.window) s.recs) * s.cfg.scaleOf t ≤
        s.native.cur (s.cfg.mark op.window) := by
      unfold Count.cur
      split
      · next hs => have := hb.native t; rw [hs] at this; exact this
      · next hs => rw [holdN hs t, holdPN hs t]; simp
    have h4 : op.chargeN s.cfg = op.value + op.faceAmount s.cfg + op.gas := rfl
    omega
  · intro t ht
    have ht' : s.cfg.totalN ≠ 0 := ht
    rw [hregsE, hrecsE, hcfgE]
    show _ ≤ (if s.cfg.totalN = 0 then s.totalSpentN else s.totalSpentN + op.chargeN s.cfg)
    simp only [ht', ↓reduceIte]
    have hsum : openAll t (mkRegs (s.cfg.mark op.window) op.regs ++ s.regs) +
        sumsAll t (fundRecs (s.cfg.mark op.window) s.recs op.funds) ≤
        op.metered t + (openAll t s.regs + sumsAll t s.recs) := by
      rw [openAll_append, openAll_mkRegs]
      have hS := sumsAll_fundRecs_le (m := s.cfg.mark op.window) t hfit
      have hm := hmet t
      omega
    have h1 : (openAll t (mkRegs (s.cfg.mark op.window) op.regs ++ s.regs) +
        sumsAll t (fundRecs (s.cfg.mark op.window) s.recs op.funds)) * s.cfg.scaleOf t ≤
        op.metered t * s.cfg.scaleOf t + (openAll t s.regs + sumsAll t s.recs) * s.cfg.scaleOf t := by
      rw [← Nat.add_mul]; exact Nat.mul_le_mul_right _ hsum
    have h2 := metered_scale_le op s.cfg t
    have h3 := hb.totalN t ht'
    have h4 : op.chargeN s.cfg = op.value + op.faceAmount s.cfg + op.gas := rfl
    omega
  · rw [hrecsE]; exact fundRecs_keys_nodup hb.recNodup
  · intro q hq
    rw [hrecsE] at hq
    rw [hnatE]
    rcases mem_fundRecs hq with hq | hq
    · have := hb.recMarks q hq
      rw [charge_count]
      split
      · exact ⟨by show q.2.period ≤ s.cfg.mark op.window; omega, Nat.le_refl _⟩
      · exact ⟨this.1, by show (s.count q.2.token).seen ≤ s.cfg.mark op.window; omega⟩
    · obtain ⟨hp, htok⟩ := hq
      have hin : q.2.token ∈ op.touched := by
        simp only [Op.touched, List.mem_append]; exact Or.inr htok
      rw [charge_count, ite_eq_left hin, hp]
      exact ⟨Nat.le_refl _, Nat.le_refl _⟩
  · intro q hq
    rw [hrecsE] at hq
    exact partsOk_fundRecs hb.parts q hq
  · intro q hq
    rw [hrecsE] at hq
    exact tokens_fundRecs hb.recTokens q hq

theorem reclaim_count (s : State) (g : Digest) (r : Reg) (a : Asset) :
    (applyReclaim s g r).count a =
      if a = r.token ∧ (s.count a).seen = r.chargedIn then ⟨(s.count a).spent - r.value, (s.count a).seen⟩
      else s.count a := rfl

theorem reclaim_native (s : State) (g : Digest) (r : Reg) :
    (applyReclaim s g r).native =
      if s.native.seen = r.chargedIn then
        ⟨s.native.spent - min (r.value * s.cfg.scaleOf r.token) s.native.spent, s.native.seen⟩
      else s.native := rfl

theorem reclaim_recs (s : State) (g : Digest) (r : Reg) : (applyReclaim s g r).recs = s.recs := rfl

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
  have hv := value_le_openAt hr
  have hV := value_le_openAll hr
  refine ⟨fun hs => ?_, fun ht => ?_, fun hs => ?_, fun ht => ?_⟩
  · have := hb.count r.token; rw [hs] at this; omega
  · have := hb.total r.token ht; omega
  · have := hb.native r.token; rw [hs] at this
    exact Nat.le_trans (Nat.mul_le_mul_right _ (by omega)) this
  · exact Nat.le_trans (Nat.mul_le_mul_right _ (by omega)) (hb.totalN r.token ht)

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
  have hrecT : ∀ q ∈ (applyReclaim s g r).recs, q.2.token = q.1.2 := hb.recTokens
  have hregsE : (applyReclaim s g r).regs = erase g s.regs := rfl
  have hrecsE : (applyReclaim s g r).recs = s.recs := rfl
  have hcfg : (applyReclaim s g r).cfg = s.cfg := rfl
  refine ⟨?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_⟩
  · rw [hregsE]; exact erase_keys_nodup hb.nodup
  · intro p hp
    rw [hregsE] at hp
    rw [reclaim_seen, reclaim_native_seen]
    exact hb.marks p (mem_of_mem_erase hp)
  · intro t
    rw [reclaim_seen, hregsE, hrecsE, reclaim_count]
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
    rw [hregsE, hrecsE]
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
    rw [reclaim_native_seen, hregsE, hrecsE, hcfg, reclaim_native]
    have he := openAt_erase t s.native.seen hr
    have := hb.native t
    split
    · next hk =>
      have hcond : (r.token = t ∧ r.chargedIn = s.native.seen) ↔ r.token = t :=
        ⟨And.left, fun h => ⟨h, hk.symm⟩⟩
      simp only [hcond] at he
      have he' : openAt t s.native.seen (erase g s.regs) + partsAt t s.native.seen s.recs +
          (if r.token = t then r.value else 0) = openAt t s.native.seen s.regs + partsAt t s.native.seen s.recs := by
        omega
      exact refund_keeps s.cfg he' this
    · have hE : openAt t s.native.seen (erase g s.regs) + partsAt t s.native.seen s.recs ≤
          openAt t s.native.seen s.regs + partsAt t s.native.seen s.recs := by omega
      exact Nat.le_trans (Nat.mul_le_mul_right _ hE) this
  · intro t ht
    have ht' : s.cfg.totalN ≠ 0 := ht
    rw [hregsE, hrecsE, hcfg]
    have he := openAll_erase t hr
    have := hb.totalN t ht'
    show _ ≤ (if s.cfg.totalN ≠ 0 then s.totalSpentN - min (r.value * s.cfg.scaleOf r.token) s.totalSpentN
        else s.totalSpentN)
    simp only [ne_eq, ht', not_false_eq_true, ↓reduceIte]
    have he' : openAll t (erase g s.regs) + sumsAll t s.recs + (if r.token = t then r.value else 0) =
        openAll t s.regs + sumsAll t s.recs := by omega
    exact refund_keeps s.cfg he' this
  · rw [hrecsE]; exact hb.recNodup
  · intro q hq
    rw [hrecsE] at hq
    rw [reclaim_seen, reclaim_native_seen]
    exact hb.recMarks q hq
  · intro q hq
    rw [hrecsE] at hq
    exact hb.parts q hq
  · exact hrecT

/-! ## Returns -/

theorem ret_count (s : State) (k : Key) (r : Rec) (x : Nat) (a : Asset) :
    (applyRet s k r x).count a =
      if a = r.token ∧ (s.count a).seen = r.period then ⟨(s.count a).spent - r.backPart x, (s.count a).seen⟩
      else s.count a := rfl

theorem ret_native (s : State) (k : Key) (r : Rec) (x : Nat) :
    (applyRet s k r x).native =
      if s.native.seen = r.period then
        ⟨s.native.spent - min (r.backPart x * s.cfg.scaleOf r.token) s.native.spent, s.native.seen⟩
      else s.native := rfl

theorem ret_regs (s : State) (k : Key) (r : Rec) (x : Nat) : (applyRet s k r x).regs = s.regs := rfl
theorem ret_cfg (s : State) (k : Key) (r : Rec) (x : Nat) : (applyRet s k r x).cfg = s.cfg := rfl
theorem ret_recs (s : State) (k : Key) (r : Rec) (x : Nat) :
    (applyRet s k r x).recs = (k, r.after x) :: erase k s.recs := rfl

/-- A return moves no marker. -/
theorem ret_seen (s : State) (k : Key) (r : Rec) (x : Nat) (a : Asset) :
    ((applyRet s k r x).count a).seen = (s.count a).seen := by
  rw [ret_count]; split <;> rfl

theorem ret_native_seen (s : State) (k : Key) (r : Rec) (x : Nat) :
    (applyRet s k r x).native.seen = s.native.seen := by
  rw [ret_native]; split <;> rfl

theorem partsAt_ret (s : State) (k : Key) (r : Rec) (x : Nat) (t j : Nat) :
    partsAt t j (applyRet s k r x).recs =
      (if r.token = t ∧ r.period = j then r.part - r.backPart x else 0) + partsAt t j (erase k s.recs) := rfl

theorem sumsAll_ret (s : State) (k : Key) (r : Rec) (x : Nat) (t : Nat) :
    sumsAll t (applyRet s k r x).recs =
      (if r.token = t then r.sum - r.back x else 0) + sumsAll t (erase k s.recs) := rfl

theorem back_le_x (r : Rec) (x : Nat) : r.back x ≤ x := Nat.min_le_left _ _
theorem back_le_sum (r : Rec) (x : Nat) : r.back x ≤ r.sum := Nat.min_le_right _ _
theorem backPart_le_back (r : Rec) (x : Nat) : r.backPart x ≤ r.back x := Nat.min_le_left _ _
theorem backPart_le_part (r : Rec) (x : Nat) : r.backPart x ≤ r.part := Nat.min_le_right _ _

/-- In a backed state every counter a return is to lower holds what it gives back. -/
theorem ret_held {s : State} (hb : Backed s) {k : Key} {r : Rec} (hr : lookup k s.recs = some r) (x : Nat) :
    ((s.count r.token).seen = r.period → r.backPart x ≤ (s.count r.token).spent) ∧
    (s.cfg.total r.token ≠ 0 → r.back x ≤ s.totalSpent r.token) ∧
    (s.native.seen = r.period → r.backPart x * s.cfg.scaleOf r.token ≤ s.native.spent) ∧
    (s.cfg.totalN ≠ 0 → r.back x * s.cfg.scaleOf r.token ≤ s.totalSpentN) := by
  have hp := Nat.le_trans (backPart_le_part r x) (part_le_partsAt hr)
  have hs := Nat.le_trans (back_le_sum r x) (sum_le_sumsAll hr)
  refine ⟨fun hk => ?_, fun ht => ?_, fun hk => ?_, fun ht => ?_⟩
  · have := hb.count r.token; rw [hk] at this; omega
  · have := hb.total r.token ht; omega
  · have := hb.native r.token; rw [hk] at this
    exact Nat.le_trans (Nat.mul_le_mul_right _ (by omega)) this
  · exact Nat.le_trans (Nat.mul_le_mul_right _ (by omega)) (hb.totalN r.token ht)

theorem backed_ret {s : State} {k : Key} {r : Rec} {x : Nat} (hb : Backed s) (hr : lookup k s.recs = some r) :
    Backed (applyRet s k r x) := by
  have hqm : r.period ≤ (s.count r.token).seen ∧ (s.count r.token).seen ≤ s.native.seen :=
    hb.recMarks (k, r) (lookup_mem' hr)
  have hps : r.part ≤ r.sum := hb.parts (k, r) (lookup_mem' hr)
  have hc := backPart_le_part r x
  have hbs := back_le_sum r x
  refine ⟨?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_⟩
  · rw [ret_regs]; exact hb.nodup
  · intro p hp
    rw [ret_regs] at hp
    rw [ret_seen, ret_native_seen]
    exact hb.marks p hp
  · intro t
    rw [ret_seen, ret_regs, partsAt_ret, ret_count]
    have he := partsAt_erase t (s.count t).seen hr
    have := hb.count t
    by_cases htk : t = r.token
    · subst htk
      by_cases hk : (s.count r.token).seen = r.period
      · have hx : r.token = r.token ∧ (s.count r.token).seen = r.period := ⟨rfl, hk⟩
        have hy : r.token = r.token ∧ r.period = (s.count r.token).seen := ⟨rfl, hk.symm⟩
        rw [ite_eq_left hy] at he
        rw [ite_eq_left hy, ite_eq_left hx]
        show _ ≤ (s.count r.token).spent - r.backPart x
        omega
      · have hx : ¬ (r.token = r.token ∧ (s.count r.token).seen = r.period) := fun h => hk h.2
        have hy : ¬ (r.token = r.token ∧ r.period = (s.count r.token).seen) := fun h => hk h.2.symm
        rw [ite_eq_right hy] at he
        rw [ite_eq_right hy, ite_eq_right hx]
        omega
    · have hx : ¬ (t = r.token ∧ (s.count t).seen = r.period) := fun h => htk h.1
      have hy : ¬ (r.token = t ∧ r.period = (s.count t).seen) := fun h => htk h.1.symm
      rw [ite_eq_right hy] at he
      rw [ite_eq_right hy, ite_eq_right hx]
      omega
  · intro t ht
    have ht' : s.cfg.total t ≠ 0 := ht
    rw [ret_regs, sumsAll_ret]
    have he := sumsAll_erase t hr
    have := hb.total t ht'
    show _ ≤ (if t = r.token ∧ s.cfg.total t ≠ 0 then s.totalSpent t - min (r.back x) (s.totalSpent t)
        else s.totalSpent t)
    by_cases htk : t = r.token
    · subst htk
      have hx : r.token = r.token ∧ s.cfg.total r.token ≠ 0 := ⟨rfl, ht'⟩
      rw [ite_eq_left (Eq.refl r.token)] at he
      rw [ite_eq_left (Eq.refl r.token), ite_eq_left hx]
      have := Nat.min_le_left (r.back x) (s.totalSpent r.token)
      omega
    · have hx : ¬ (t = r.token ∧ s.cfg.total t ≠ 0) := fun h => htk h.1
      have hy : ¬ r.token = t := fun h => htk h.symm
      rw [ite_eq_right hy] at he
      rw [ite_eq_right hy, ite_eq_right hx]
      omega
  · intro t
    rw [ret_native_seen, ret_regs, ret_cfg, partsAt_ret, ret_native]
    have he := partsAt_erase t s.native.seen hr
    have := hb.native t
    by_cases hk : s.native.seen = r.period
    · rw [ite_eq_left hk]
      show (openAt t s.native.seen s.regs +
          ((if r.token = t ∧ r.period = s.native.seen then r.part - r.backPart x else 0) +
            partsAt t s.native.seen (erase k s.recs))) * s.cfg.scaleOf t ≤
          s.native.spent - min (r.backPart x * s.cfg.scaleOf r.token) s.native.spent
      have he' : openAt t s.native.seen s.regs +
          ((if r.token = t ∧ r.period = s.native.seen then r.part - r.backPart x else 0) +
            partsAt t s.native.seen (erase k s.recs)) +
          (if r.token = t then r.backPart x else 0) = openAt t s.native.seen s.regs + partsAt t s.native.seen s.recs := by
        by_cases htk : r.token = t
        · have hy : r.token = t ∧ r.period = s.native.seen := ⟨htk, hk.symm⟩
          rw [ite_eq_left hy] at he
          rw [ite_eq_left hy, ite_eq_left htk]
          omega
        · have hy : ¬ (r.token = t ∧ r.period = s.native.seen) := fun h => htk h.1
          rw [ite_eq_right hy] at he
          rw [ite_eq_right hy, ite_eq_right htk]
          omega
      exact refund_keeps s.cfg he' this
    · rw [ite_eq_right hk]
      have hy : ¬ (r.token = t ∧ r.period = s.native.seen) := fun h => hk h.2.symm
      rw [ite_eq_right hy] at he
      rw [ite_eq_right hy]
      have hE : openAt t s.native.seen s.regs + (0 + partsAt t s.native.seen (erase k s.recs)) ≤
          openAt t s.native.seen s.regs + partsAt t s.native.seen s.recs := by omega
      exact Nat.le_trans (Nat.mul_le_mul_right _ hE) this
  · intro t ht
    have ht' : s.cfg.totalN ≠ 0 := ht
    rw [ret_regs, ret_cfg, sumsAll_ret]
    have he := sumsAll_erase t hr
    have := hb.totalN t ht'
    show _ ≤ (if s.cfg.totalN ≠ 0 then s.totalSpentN - min (r.back x * s.cfg.scaleOf r.token) s.totalSpentN
        else s.totalSpentN)
    rw [ite_eq_left ht']
    have he' : openAll t s.regs + ((if r.token = t then r.sum - r.back x else 0) + sumsAll t (erase k s.recs)) +
        (if r.token = t then r.back x else 0) = openAll t s.regs + sumsAll t s.recs := by
      by_cases htk : r.token = t
      · rw [ite_eq_left htk] at he
        rw [ite_eq_left htk, ite_eq_left htk]
        omega
      · rw [ite_eq_right htk] at he
        rw [ite_eq_right htk, ite_eq_right htk]
        omega
    exact refund_keeps s.cfg he' this
  · rw [ret_recs]
    simp only [List.map_cons, List.nodup_cons]
    exact ⟨not_mem_erase_self' hb.recNodup, erase_keys_nodup' hb.recNodup⟩
  · intro q hq
    rw [ret_recs] at hq
    rw [ret_seen, ret_native_seen]
    rcases List.mem_cons.mp hq with hq | hq
    · subst hq; exact hqm
    · exact hb.recMarks q (mem_of_mem_erase' hq)
  · intro q hq
    rw [ret_recs] at hq
    rcases List.mem_cons.mp hq with hq | hq
    · subst hq
      show r.part - r.backPart x ≤ r.sum - r.back x
      have hmin : r.backPart x = min (r.back x) r.part := rfl
      rw [Nat.min_def] at hmin
      split at hmin <;> omega
    · exact hb.parts q (mem_of_mem_erase' hq)
  · intro q hq
    rw [ret_recs] at hq
    rcases List.mem_cons.mp hq with hq | hq
    · subst hq; exact hb.recTokens (k, r) (lookup_mem' hr)
    · exact hb.recTokens q (mem_of_mem_erase' hq)

theorem backed_init : Backed init := backed_of_none rfl rfl

theorem backed_step (s : State) (a : Action) (s' : State) (hb : Backed s) (h : Accepted s a s') : Backed s' := by
  cases h with
  | charge hc => exact backed_charge hb hc
  | reclaim hr _ => exact backed_reclaim hb hr
  | ret hr _ => exact backed_ret hb hr
  | install _ _ => exact backed_of_none rfl rfl
  | carry _ _ _ => exact backed_of_none rfl rfl
  | uninstall _ =>
    exact ⟨hb.nodup, hb.marks, hb.count, hb.total, hb.native, hb.totalN, hb.recNodup, hb.recMarks, hb.parts,
      hb.recTokens⟩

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


/-- **P4, a return.** A successful return lowers each counter the rules name for it by
exactly what the record gives back, or that in wei on the native side, and changes no
other: the total by `r.back x`, the period's count by `r.backPart x` where the token's
marker is still the record's period, and nothing elsewhere. What returns is never more
than came in and never more than the record holds; the period's share never more than the
part charged in it. So no clamp of the rules binds in a reachable state. -/
theorem ret_exact {s s' : State} {x : Nat} {k : Key} (hb : Backed s) (h : Accepted s (.ret x k) s') :
    ∃ r, lookup k s.recs = some r ∧
      r.back x ≤ x ∧ r.back x ≤ r.sum ∧ r.backPart x ≤ r.back x ∧ r.backPart x ≤ r.part ∧
      (∀ a, (s'.count a).seen = (s.count a).seen ∧
        (s'.count a).spent + (if a = r.token ∧ (s.count a).seen = r.period then r.backPart x else 0) =
          (s.count a).spent ∧
        s'.totalSpent a + (if a = r.token ∧ s.cfg.total a ≠ 0 then r.back x else 0) = s.totalSpent a) ∧
      s'.native.seen = s.native.seen ∧
      s'.native.spent + (if s.native.seen = r.period then r.backPart x * s.cfg.scaleOf r.token else 0) =
        s.native.spent ∧
      s'.totalSpentN + (if s.cfg.totalN ≠ 0 then r.back x * s.cfg.scaleOf r.token else 0) = s.totalSpentN ∧
      s'.cfg = s.cfg ∧ s'.installed = s.installed ∧ s'.epoch = s.epoch ∧ s'.regs = s.regs ∧
      s'.recs = (k, r.after x) :: erase k s.recs := by
  cases h with
  | @ret _ _ r hr hi =>
    have hh := ret_held hb hr x
    refine ⟨r, hr, back_le_x r x, back_le_sum r x, backPart_le_back r x, backPart_le_part r x,
      fun a => ⟨ret_seen .., ?_, ?_⟩, ret_native_seen .., ?_, ?_, rfl, rfl, rfl, rfl, rfl⟩
    · rw [ret_count]
      split
      · next hc =>
        obtain ⟨rfl, hk⟩ := hc
        have := hh.1 hk
        show (s.count r.token).spent - r.backPart x + r.backPart x = _
        omega
      · show (s.count a).spent + 0 = _; omega
    · show (if a = r.token ∧ s.cfg.total a ≠ 0 then s.totalSpent a - min (r.back x) (s.totalSpent a) else s.totalSpent a) +
          (if a = r.token ∧ s.cfg.total a ≠ 0 then r.back x else 0) = s.totalSpent a
      split
      · next hc =>
        obtain ⟨rfl, ht⟩ := hc
        have := hh.2.1 ht
        rw [Nat.min_eq_left this]; omega
      · omega
    · rw [ret_native]
      split
      · next hk =>
        have := hh.2.2.1 hk
        show s.native.spent - min (r.backPart x * s.cfg.scaleOf r.token) s.native.spent + _ = _
        rw [Nat.min_eq_left this]; omega
      · show s.native.spent + 0 = _; omega
    · show (if s.cfg.totalN ≠ 0 then s.totalSpentN - min (r.back x * s.cfg.scaleOf r.token) s.totalSpentN
          else s.totalSpentN) + (if s.cfg.totalN ≠ 0 then r.back x * s.cfg.scaleOf r.token else 0) = s.totalSpentN
      split
      · next ht =>
        have := hh.2.2.2 ht
        rw [Nat.min_eq_left this]; omega
      · omega

/-- **P6, a return.** A return changes no period count as a window other than the record's
period sees it: in a later period it returns to the totals alone. -/
theorem ret_leaves_other_windows {s s' : State} {x : Nat} {k : Key} (h : Accepted s (.ret x k) s') :
    ∃ r, lookup k s.recs = some r ∧ ∀ m, m ≠ r.period →
      (∀ a, (s'.count a).cur m = (s.count a).cur m) ∧ s'.native.cur m = s.native.cur m := by
  cases h with
  | @ret _ _ r hr _ =>
    refine ⟨r, hr, fun m hm => ⟨fun a => ?_, ?_⟩⟩
    · rw [ret_count]
      split
      · next hc =>
        have hne : ¬ (s.count a).seen = m := fun e => hm (e.symm.trans hc.2)
        simp [Count.cur, hne]
      · rfl
    · rw [ret_native]
      split
      · next hc =>
        have hne : ¬ s.native.seen = m := fun e => hm (e.symm.trans hc)
        simp [Count.cur, hne]
      · rfl

end Accounting
