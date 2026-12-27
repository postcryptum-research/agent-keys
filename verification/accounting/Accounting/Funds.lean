import Accounting.Bounds

/-!
The venue records (#674, #673): what the fundings of an operation leave, and what a
return takes. The lemmas `Records.lean` needs of `fundRecs`, `partsAt` and `sumsAll`.
-/
namespace Accounting

/-! ## Association lists, for any value -/

theorem lookup_mem' {α β : Type} [DecidableEq α] {k : α} {v : β} {l : List (α × β)} (h : lookup k l = some v) :
    (k, v) ∈ l := by
  induction l with
  | nil => cases h
  | cons q rest ih =>
    obtain ⟨j, w⟩ := q
    simp only [lookup] at h
    split at h
    · next hj => cases h; subst hj; exact List.mem_cons_self ..
    · exact List.mem_cons_of_mem _ (ih h)

theorem not_mem_of_lookup_none {α β : Type} [DecidableEq α] {k : α} {l : List (α × β)} (h : lookup k l = none) :
    k ∉ l.map (·.1) := by
  induction l with
  | nil => simp
  | cons q rest ih =>
    obtain ⟨j, w⟩ := q
    simp only [lookup] at h
    split at h
    · cases h
    · next hj =>
      simp only [List.map_cons, List.mem_cons, not_or]
      exact ⟨fun e => hj e.symm, ih h⟩

theorem mem_of_mem_erase' {α β : Type} [DecidableEq α] {g : α} {p : α × β} {l : List (α × β)} (h : p ∈ erase g l) : p ∈ l := by
  induction l with
  | nil => simp [erase] at h
  | cons q rest ih =>
    obtain ⟨j, w⟩ := q
    simp only [erase] at h
    split at h
    · exact List.mem_cons_of_mem _ h
    · rcases List.mem_cons.mp h with h | h
      · exact h ▸ List.mem_cons_self ..
      · exact List.mem_cons_of_mem _ (ih h)

theorem not_mem_erase_self' {α β : Type} [DecidableEq α] {g : α} {l : List (α × β)} (h : (l.map (·.1)).Nodup) :
    g ∉ (erase g l).map (·.1) := by
  induction l with
  | nil => simp [erase]
  | cons q rest ih =>
    obtain ⟨j, w⟩ := q
    simp only [List.map_cons, List.nodup_cons] at h
    simp only [erase]
    split
    · next hj => subst hj; exact h.1
    · next hj =>
      simp only [List.map_cons, List.mem_cons, not_or]
      exact ⟨fun e => hj e.symm, ih h.2⟩

theorem erase_keys_nodup' {α β : Type} [DecidableEq α] {g : α} {l : List (α × β)} (h : (l.map (·.1)).Nodup) :
    ((erase g l).map (·.1)).Nodup := by
  induction l with
  | nil => simp [erase]
  | cons q rest ih =>
    obtain ⟨j, w⟩ := q
    simp only [List.map_cons, List.nodup_cons] at h
    simp only [erase]
    split
    · exact h.2
    · simp only [List.map_cons, List.nodup_cons]
      refine ⟨fun hm => h.1 ?_, ih h.2⟩
      obtain ⟨p, hp, e⟩ := List.mem_map.mp hm
      exact List.mem_map.mpr ⟨p, mem_of_mem_erase' hp, e⟩

theorem lookup_erase_other {α β : Type} [DecidableEq α] {g k : α} (hne : k ≠ g) (l : List (α × β)) :
    lookup k (erase g l) = lookup k l := by
  induction l with
  | nil => rfl
  | cons q rest ih =>
    obtain ⟨j, w⟩ := q
    simp only [erase, lookup]
    split
    · next hj =>
      subst hj
      have : ¬ j = k := fun e => hne e.symm
      simp [this]
    · simp only [lookup]
      split
      · rfl
      · exact ih

/-! ## The parts and the sums of the records -/

/-- The parts of the records of `t` charged in the window of marker `k`. -/
def partsAt (t : Asset) (k : Nat) : List (Key × Rec) → Nat
  | [] => 0
  | (_, r) :: l => (if r.token = t ∧ r.period = k then r.part else 0) + partsAt t k l

/-- The sums of the records of `t`. -/
def sumsAll (t : Asset) : List (Key × Rec) → Nat
  | [] => 0
  | (_, r) :: l => (if r.token = t then r.sum else 0) + sumsAll t l

theorem partsAt_eq_zero {t k : Nat} {l : List (Key × Rec)}
    (h : ∀ q ∈ l, q.2.token = t → q.2.period ≠ k) : partsAt t k l = 0 := by
  induction l with
  | nil => rfl
  | cons q rest ih =>
    obtain ⟨j, r⟩ := q
    simp only [partsAt]
    rw [ih (fun p hp => h p (List.mem_cons_of_mem _ hp))]
    have h1 := h (j, r) (List.mem_cons_self ..)
    split
    · next hc => exact (h1 hc.1 hc.2).elim
    · rfl

theorem partsAt_erase {g : Key} {r : Rec} (t k : Nat) {l : List (Key × Rec)} (h : lookup g l = some r) :
    partsAt t k (erase g l) + (if r.token = t ∧ r.period = k then r.part else 0) = partsAt t k l := by
  induction l with
  | nil => cases h
  | cons q rest ih =>
    obtain ⟨j, v⟩ := q
    simp only [lookup] at h
    simp only [erase]
    split
    · next hj =>
      simp only [hj, ↓reduceIte] at h
      cases h
      simp only [partsAt]
      omega
    · next hj =>
      simp only [hj, ↓reduceIte] at h
      simp only [partsAt]
      have := ih h
      omega

theorem sumsAll_erase {g : Key} {r : Rec} (t : Nat) {l : List (Key × Rec)} (h : lookup g l = some r) :
    sumsAll t (erase g l) + (if r.token = t then r.sum else 0) = sumsAll t l := by
  induction l with
  | nil => cases h
  | cons q rest ih =>
    obtain ⟨j, v⟩ := q
    simp only [lookup] at h
    simp only [erase]
    split
    · next hj =>
      simp only [hj, ↓reduceIte] at h
      cases h
      simp only [sumsAll]
      omega
    · next hj =>
      simp only [hj, ↓reduceIte] at h
      simp only [sumsAll]
      have := ih h
      omega

theorem part_le_partsAt {g : Key} {r : Rec} {l : List (Key × Rec)} (h : lookup g l = some r) :
    r.part ≤ partsAt r.token r.period l := by
  have := partsAt_erase r.token r.period h
  simp only [and_self, ↓reduceIte] at this
  omega

theorem sum_le_sumsAll {g : Key} {r : Rec} {l : List (Key × Rec)} (h : lookup g l = some r) :
    r.sum ≤ sumsAll r.token l := by
  have := sumsAll_erase r.token h
  simp only [↓reduceIte] at this
  omega

theorem partsAt_cons (t k : Nat) (g : Key) (r : Rec) (l : List (Key × Rec)) :
    partsAt t k ((g, r) :: l) = (if r.token = t ∧ r.period = k then r.part else 0) + partsAt t k l := rfl

theorem sumsAll_cons (t : Nat) (g : Key) (r : Rec) (l : List (Key × Rec)) :
    sumsAll t ((g, r) :: l) = (if r.token = t then r.sum else 0) + sumsAll t l := rfl

/-! ## What the fundings of an operation leave -/

/-- The fundings of an operation name each key once; a record under a key, if any, is of
the funding's token and its sum stays within 128 bits; a new record's does: the shape
`ChargeOk` holds them to, carried through the fold. -/
def FundsFit (l : List (Key × Rec)) : List Funding → Prop
  | [] => True
  | f :: t => (∀ r, lookup f.key l = some r → r.token = f.token ∧ r.sum + f.amount < 2 ^ 128) ∧
    (lookup f.key l = none → f.amount < 2 ^ 128) ∧ f.key ∉ t.map (·.key) ∧ FundsFit l t

theorem fundsFit_of_ok {s : State} {fs : List Funding} (hok : ∀ f ∈ fs, FundOk s f)
    (hnd : (fs.map (·.key)).Nodup) (ht : ∀ q ∈ s.recs, q.2.token = q.1.2) : FundsFit s.recs fs := by
  induction fs with
  | nil => trivial
  | cons f t ih =>
    simp only [List.map_cons, List.nodup_cons] at hnd
    refine ⟨fun r hr => ?_, fun hn => ?_, hnd.1, ih (fun g hg => hok g (List.mem_cons_of_mem _ hg)) hnd.2⟩
    · have := (hok f (List.mem_cons_self ..)).2
      have htk : r.token = f.token := ht (f.key, r) (lookup_mem' hr)
      simp only [hr] at this
      exact ⟨htk, this⟩
    · have := (hok f (List.mem_cons_self ..)).2
      simp only [hn] at this
      exact this

theorem lookup_fundRec_other {m : Nat} {l : List (Key × Rec)} {f : Funding} {k : Key} (hne : k ≠ f.key) :
    lookup k (fundRec m l f) = lookup k l := by
  have hk : ¬ f.key = k := fun e => hne e.symm
  unfold fundRec
  split
  · simp only [lookup, hk, ↓reduceIte]
    exact lookup_erase_other hne l
  · simp [lookup, hk]

theorem fundsFit_step {m : Nat} {l : List (Key × Rec)} {f : Funding} :
    ∀ {t : List Funding}, FundsFit l (f :: t) → FundsFit (fundRec m l f) t
  | [], _ => trivial
  | g :: rest, h => by
    obtain ⟨hf, hfn, hnot, hg, hgn, hgrest, hrest⟩ := h
    simp only [List.map_cons, List.mem_cons, not_or] at hnot
    have hne : g.key ≠ f.key := fun e => hnot.1 e.symm
    refine ⟨fun r hr => hg r ?_, fun hn => hgn ?_, hgrest, fundsFit_step (m := m) ⟨hf, hfn, hnot.2, hrest⟩⟩
    · rwa [lookup_fundRec_other hne] at hr
    · rwa [lookup_fundRec_other hne] at hn

/-- The sums of the records stay within 128 bits through the fundings. -/
theorem sum_lt_fundRec {m : Nat} {l : List (Key × Rec)} {f : Funding}
    (hf : ∀ r, lookup f.key l = some r → r.sum + f.amount < 2 ^ 128) (hn : lookup f.key l = none → f.amount < 2 ^ 128)
    (h : ∀ q ∈ l, q.2.sum < 2 ^ 128) : ∀ q ∈ fundRec m l f, q.2.sum < 2 ^ 128 := by
  intro q hq
  unfold fundRec at hq
  split at hq
  · next r hr =>
    rcases List.mem_cons.mp hq with hq | hq
    · subst hq; exact hf r hr
    · exact h q (mem_of_mem_erase' hq)
  · next hnone =>
    rcases List.mem_cons.mp hq with hq | hq
    · subst hq; exact hn hnone
    · exact h q hq

theorem sum_lt_fundRecs {m : Nat} : ∀ {fs : List Funding} {l : List (Key × Rec)},
    FundsFit l fs → (∀ q ∈ l, q.2.sum < 2 ^ 128) → ∀ q ∈ fundRecs m l fs, q.2.sum < 2 ^ 128
  | [], _, _, h => h
  | _ :: t, _, hfit, h =>
    sum_lt_fundRecs (fs := t) (fundsFit_step (m := m) hfit) (sum_lt_fundRec (fun r hr => (hfit.1 r hr).2) hfit.2.1 h)

theorem mem_fundRec {m : Nat} {l : List (Key × Rec)} {f : Funding} {q : Key × Rec} (h : q ∈ fundRec m l f) :
    q ∈ l ∨ (q.2.period = m ∧ q.2.token = f.token) := by
  unfold fundRec at h
  split at h
  · rcases List.mem_cons.mp h with h | h
    · subst h; exact Or.inr ⟨rfl, rfl⟩
    · exact Or.inl (mem_of_mem_erase' h)
  · rcases List.mem_cons.mp h with h | h
    · subst h; exact Or.inr ⟨rfl, rfl⟩
    · exact Or.inl h

/-- A record after a funding is one of before or the funding's own, under its key. -/
theorem mem_fundRec_key {m : Nat} {l : List (Key × Rec)} {f : Funding} {q : Key × Rec} (h : q ∈ fundRec m l f) :
    q ∈ l ∨ (q.1 = f.key ∧ q.2.token = f.token) := by
  unfold fundRec at h
  split at h
  · rcases List.mem_cons.mp h with h | h
    · subst h; exact Or.inr ⟨rfl, rfl⟩
    · exact Or.inl (mem_of_mem_erase' h)
  · rcases List.mem_cons.mp h with h | h
    · subst h; exact Or.inr ⟨rfl, rfl⟩
    · exact Or.inl h

/-- Every record's token is its key's: a funding writes its own token under its own key. -/
theorem tokens_fundRecs {m : Nat} : ∀ {fs : List Funding} {l : List (Key × Rec)},
    (∀ q ∈ l, q.2.token = q.1.2) → ∀ q ∈ fundRecs m l fs, q.2.token = q.1.2
  | [], _, h => h
  | f :: t, l, h => tokens_fundRecs (fs := t) (fun q hq => by
      rcases mem_fundRec_key hq with hq | hq
      · exact h q hq
      · rw [hq.2, hq.1]; rfl)

theorem mem_fundRecs {m : Nat} : ∀ {fs : List Funding} {l : List (Key × Rec)} {q : Key × Rec},
    q ∈ fundRecs m l fs → q ∈ l ∨ (q.2.period = m ∧ q.2.token ∈ fs.map (·.token))
  | [], _, _, h => Or.inl h
  | f :: t, l, q, h => by
    rcases mem_fundRecs (fs := t) h with h | h
    · rcases mem_fundRec h with h | h
      · exact Or.inl h
      · exact Or.inr ⟨h.1, List.mem_map.mpr ⟨f, List.mem_cons_self .., h.2.symm⟩⟩
    · obtain ⟨g, hg, e⟩ := List.mem_map.mp h.2
      exact Or.inr ⟨h.1, List.mem_map.mpr ⟨g, List.mem_cons_of_mem _ hg, e⟩⟩

theorem fundRec_keys_nodup {m : Nat} {l : List (Key × Rec)} (h : (l.map (·.1)).Nodup) (f : Funding) :
    ((fundRec m l f).map (·.1)).Nodup := by
  unfold fundRec
  split
  · simp only [List.map_cons, List.nodup_cons]
    exact ⟨not_mem_erase_self' h, erase_keys_nodup' h⟩
  · next hn =>
    simp only [List.map_cons, List.nodup_cons]
    exact ⟨not_mem_of_lookup_none hn, h⟩

theorem fundRecs_keys_nodup {m : Nat} : ∀ {fs : List Funding} {l : List (Key × Rec)},
    (l.map (·.1)).Nodup → ((fundRecs m l fs).map (·.1)).Nodup
  | [], _, h => h
  | f :: t, _, h => fundRecs_keys_nodup (fs := t) (fundRec_keys_nodup h f)

/-- The parts of the window funded in: what was there, and the fundings of the token. -/
theorem partsAt_fundRec_le {m : Nat} (t : Nat) {l : List (Key × Rec)} {f : Funding}
    (hfit : ∀ r, lookup f.key l = some r → r.token = f.token) :
    partsAt t m (fundRec m l f) ≤ partsAt t m l + (if f.token = t then f.amount else 0) := by
  unfold fundRec
  split
  · next r hr =>
    have he := partsAt_erase t m hr
    have htok := hfit r hr
    rw [partsAt_cons]
    by_cases hft : f.token = t
    · have hrt : r.token = t := htok.trans hft
      by_cases hp : r.period = m
      · simp only [hft, hrt, hp, and_self, ↓reduceIte] at he ⊢
        omega
      · simp only [hft, hrt, hp, and_self, and_false, ↓reduceIte] at he ⊢
        omega
    · have hrt : ¬ r.token = t := fun e => hft (htok.symm.trans e)
      simp only [hft, hrt, false_and, ↓reduceIte] at he ⊢
      omega
  · rw [partsAt_cons]
    by_cases hft : f.token = t
    · simp only [hft, and_self, ↓reduceIte]; omega
    · simp only [hft, false_and, ↓reduceIte]; omega

/-- Another window's parts do not grow: a funded record is of the window funded in. -/
theorem partsAt_fundRec_other {m k : Nat} (hk : k ≠ m) (t : Nat) (l : List (Key × Rec)) (f : Funding) :
    partsAt t k (fundRec m l f) ≤ partsAt t k l := by
  unfold fundRec
  split
  · next r hr =>
    have he := partsAt_erase t k hr
    rw [partsAt_cons]
    have : ¬ (f.token = t ∧ m = k) := fun h => hk h.2.symm
    simp only [this, ↓reduceIte, Nat.zero_add]
    omega
  · rw [partsAt_cons]
    have : ¬ (f.token = t ∧ m = k) := fun h => hk h.2.symm
    simp only [this, ↓reduceIte, Nat.zero_add]
    exact Nat.le_refl _

theorem sumsAll_fundRec_le {m : Nat} (t : Nat) {l : List (Key × Rec)} {f : Funding}
    (hfit : ∀ r, lookup f.key l = some r → r.token = f.token) :
    sumsAll t (fundRec m l f) ≤ sumsAll t l + (if f.token = t then f.amount else 0) := by
  unfold fundRec
  split
  · next r hr =>
    have he := sumsAll_erase t hr
    have htok := hfit r hr
    rw [sumsAll_cons]
    by_cases hft : f.token = t
    · have hrt : r.token = t := htok.trans hft
      simp only [hft, hrt, ↓reduceIte] at he ⊢
      omega
    · have hrt : ¬ r.token = t := fun e => hft (htok.symm.trans e)
      simp only [hft, hrt, ↓reduceIte] at he ⊢
      omega
  · rw [sumsAll_cons]
    by_cases hft : f.token = t
    · simp only [hft, ↓reduceIte]; omega
    · simp only [hft, ↓reduceIte]; omega

theorem partsAt_fundRecs_le {m : Nat} (t : Nat) : ∀ {fs : List Funding} {l : List (Key × Rec)},
    FundsFit l fs → partsAt t m (fundRecs m l fs) ≤ partsAt t m l + fundsOf t fs
  | [], _, _ => by simp [fundRecs, fundsOf]
  | f :: rest, l, hfit => by
    have h1 := partsAt_fundRecs_le (m := m) t (fs := rest) (l := fundRec m l f) (fundsFit_step (m := m) hfit)
    have h2 := partsAt_fundRec_le (m := m) t (fun r hr => (hfit.1 r hr).1)
    simp only [fundRecs, fundsOf]
    omega

theorem partsAt_fundRecs_other {m k : Nat} (hk : k ≠ m) (t : Nat) : ∀ (fs : List Funding) (l : List (Key × Rec)),
    partsAt t k (fundRecs m l fs) ≤ partsAt t k l
  | [], _ => Nat.le_refl _
  | f :: rest, l => by
    have h1 := partsAt_fundRecs_other hk t rest (fundRec m l f)
    have h2 := partsAt_fundRec_other hk t l f
    simp only [fundRecs]
    omega

/-- The parts of any window: what was there, and at most the fundings of the token. -/
theorem partsAt_fundRecs_le_any {m : Nat} (t k : Nat) {fs : List Funding} {l : List (Key × Rec)}
    (hfit : FundsFit l fs) : partsAt t k (fundRecs m l fs) ≤ partsAt t k l + fundsOf t fs := by
  by_cases hk : k = m
  · subst hk; exact partsAt_fundRecs_le t hfit
  · exact Nat.le_trans (partsAt_fundRecs_other hk t fs l) (Nat.le_add_right _ _)

theorem sumsAll_fundRecs_le {m : Nat} (t : Nat) : ∀ {fs : List Funding} {l : List (Key × Rec)},
    FundsFit l fs → sumsAll t (fundRecs m l fs) ≤ sumsAll t l + fundsOf t fs
  | [], _, _ => by simp [fundRecs, fundsOf]
  | f :: rest, l, hfit => by
    have h1 := sumsAll_fundRecs_le (m := m) t (fs := rest) (l := fundRec m l f) (fundsFit_step (m := m) hfit)
    have h2 := sumsAll_fundRec_le (m := m) t (fun r hr => (hfit.1 r hr).1)
    simp only [fundRecs, fundsOf]
    omega

/-- A funded record has its part within its sum, where every record had before. -/
theorem partsOk_fundRec {m : Nat} {l : List (Key × Rec)} {f : Funding}
    (h : ∀ q ∈ l, q.2.part ≤ q.2.sum) : ∀ q ∈ fundRec m l f, q.2.part ≤ q.2.sum := by
  intro q hq
  unfold fundRec at hq
  split at hq
  · next r hr =>
    rcases List.mem_cons.mp hq with hq | hq
    · subst hq
      show (if r.period = m then r.part + f.amount else f.amount) ≤ r.sum + f.amount
      have hle : r.part ≤ r.sum := h (f.key, r) (lookup_mem' hr)
      split <;> omega
    · exact h q (mem_of_mem_erase' hq)
  · rcases List.mem_cons.mp hq with hq | hq
    · subst hq; exact Nat.le_refl _
    · exact h q hq

theorem partsOk_fundRecs {m : Nat} : ∀ {fs : List Funding} {l : List (Key × Rec)},
    (∀ q ∈ l, q.2.part ≤ q.2.sum) → ∀ q ∈ fundRecs m l fs, q.2.part ≤ q.2.sum
  | [], _, h => h
  | _ :: t, _, h => partsOk_fundRecs (fs := t) (partsOk_fundRec h)

/-- A record not of the window funded in was there before the fundings. -/
theorem mem_of_mem_fundRecs_other {m : Nat} : ∀ {fs : List Funding} {l : List (Key × Rec)} {q : Key × Rec},
    q ∈ fundRecs m l fs → q.2.period ≠ m → q ∈ l
  | [], _, _, h, _ => h
  | _ :: t, _, _, h, hne => by
    have h1 := mem_of_mem_fundRecs_other (fs := t) h hne
    rcases mem_fundRec h1 with h1 | h1
    · exact h1
    · exact (hne h1.1).elim

theorem fundsOf_le_metered (op : Op) (t : Asset) : fundsOf t op.funds ≤ op.metered t := by
  unfold Op.metered; omega

theorem token_mem_touched_of_fund {op : Op} {f : Funding} (h : f ∈ op.funds) : f.token ∈ op.touched := by
  simp only [Op.touched, List.mem_append]
  exact Or.inr (List.mem_map.mpr ⟨f, h, rfl⟩)

theorem fundsOf_eq_zero_of_not_touched {op : Op} {t : Asset} (h : t ∉ op.touched) : fundsOf t op.funds = 0 := by
  simp only [Op.touched, List.mem_append, not_or] at h
  exact fundsOf_eq_zero h.2

end Accounting

namespace Accounting

/-! ## The sum under a name -/

/-- The sum of the record under `k`, 0 where there is none. -/
def recSumL (k : Key) (l : List (Key × Rec)) : Nat :=
  match lookup k l with
  | some r => r.sum
  | none => 0

/-- What the fundings of an operation charge under the name `k`. -/
def fundsAt (k : Key) : List Funding → Nat
  | [] => 0
  | f :: t => (if f.key = k then f.amount else 0) + fundsAt k t

theorem recSumL_fundRec (m : Nat) (k : Key) (l : List (Key × Rec)) (f : Funding) :
    recSumL k (fundRec m l f) = recSumL k l + (if f.key = k then f.amount else 0) := by
  by_cases hk : f.key = k
  · subst hk
    unfold fundRec
    cases hl : lookup f.key l with
    | some r => simp [recSumL, lookup, hl]
    | none => simp [recSumL, lookup, hl]
  · rw [ite_eq_right hk, Nat.add_zero]
    unfold recSumL
    rw [lookup_fundRec_other (fun e => hk e.symm)]

theorem recSumL_fundRecs (m : Nat) (k : Key) : ∀ (fs : List Funding) (l : List (Key × Rec)),
    recSumL k (fundRecs m l fs) = recSumL k l + fundsAt k fs
  | [], _ => by simp [fundRecs, fundsAt]
  | f :: t, l => by
    simp only [fundRecs, fundsAt]
    rw [recSumL_fundRecs m k t (fundRec m l f), recSumL_fundRec]
    omega

theorem recSumL_cons_self (k : Key) (r : Rec) (l : List (Key × Rec)) : recSumL k ((k, r) :: l) = r.sum := by
  simp [recSumL, lookup]

theorem recSumL_cons_other {k j : Key} (hne : j ≠ k) (r : Rec) (l : List (Key × Rec)) :
    recSumL k ((j, r) :: l) = recSumL k l := by
  simp [recSumL, lookup, hne]

theorem recSumL_erase_other {k j : Key} (hne : j ≠ k) (l : List (Key × Rec)) :
    recSumL k (erase j l) = recSumL k l := by
  unfold recSumL
  rw [lookup_erase_other (fun e => hne e.symm)]

end Accounting
