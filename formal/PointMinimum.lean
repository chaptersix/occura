import Collector

namespace Occura.PointMinimum

def keep (excluded : List Int) (first : Option Int) (t : Int) :=
  if t ∈ excluded then first else some (min t (first.getD t))

/-- A one-item collector needs no transient second slot. This includes
    a later local label that maps to an earlier UTC instant. -/
theorem step (excluded : List Int) (first : Option Int) (t : Int)
    (clean : ∀ x ∈ first, x ∉ excluded) :
    (keep excluded first t).toList = Collector.insert 1 excluded first.toList t := by
  let xs := materialize [t] first.toList excluded
  have ord : xs.Pairwise (· < ·) := materialize_strict _ _ _
  have mem (x : Int) : x ∈ xs ↔ (x = t ∨ x ∈ first) ∧ x ∉ excluded := by
    simp [xs,materialize_exact]
  change _ = xs.take 1
  generalize xs = ys at ord mem ⊢
  cases ys with
  | nil =>
    have ht := mem t
    cases first <;> simp [keep] at * <;> grind
  | cons a rest =>
    have ha := (mem a).mp (by simp)
    have least (x : Int) (inSet : (x = t ∨ x ∈ first) ∧ x ∉ excluded) : a ≤ x := by
      have hx := (mem x).mpr inSet
      rcases List.mem_cons.mp hx with rfl | h
      · exact Int.le_refl _
      exact Int.le_of_lt ((List.pairwise_cons.mp ord).1 x h)
    cases first with
    | none => simp at ha; obtain ⟨rfl,h⟩ := ha; simp [keep,h]
    | some b =>
      have hb := least b ⟨.inr rfl,clean b rfl⟩
      by_cases h : t ∈ excluded
      · simp [keep,h] at ⊢; simp at ha; grind
      · have ht := least t ⟨.inl rfl,h⟩
        simp [keep,h]; simp at ha; omega

theorem stream (excluded incoming : List Int) (first : Option Int)
    (clean : ∀ x ∈ first, x ∉ excluded) :
    (incoming.foldl (keep excluded) first).toList =
    incoming.foldl (Collector.insert 1 excluded) first.toList := by
  induction incoming generalizing first with
  | nil => rfl
  | cons t ts ih =>
    rw [List.foldl_cons,List.foldl_cons,← step _ _ _ clean]
    apply ih
    intro x hx
    by_cases h : t ∈ excluded
    · simp [keep,h] at hx
      exact clean _ hx
    cases first with
    | none => simp [keep,h] at hx; subst x; exact h
    | some b =>
      have hb := clean b rfl
      simp [keep,h] at hx
      rw [← hx]
      rcases Int.le_total t b with ht|ht
      · rwa [show min t b = t by omega]
      · rwa [show min t b = b by omega]

end Occura.PointMinimum
