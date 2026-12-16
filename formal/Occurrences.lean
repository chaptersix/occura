import Std

namespace Occura

/-- Predicates over integer ticks after resolution in a fixed context. -/
abbrev Schedule := Int → Prop

def combine (included excluded : Schedule) : Schedule :=
  fun t => included t ∧ ¬ excluded t

def between (s : Schedule) (lo hi : Int) : Schedule :=
  fun t => lo ≤ t ∧ t < hi ∧ s t

/-- A specification of a successful result, independent of a search algorithm. -/
def IsNext (s : Schedule) (cursor t : Int) : Prop :=
  cursor < t ∧ s t ∧ ∀ u, cursor < u → s u → t ≤ u

def Exhausted (s : Schedule) (cursor : Int) : Prop :=
  ∀ t, cursor < t → ¬ s t

theorem next_unique {s : Schedule} {a x y : Int}
    (hx : IsNext s a x) (hy : IsNext s a y) : x = y := by
  exact Int.le_antisymm (hx.2.2 y hy.1 hy.2.1) (hy.2.2 x hx.1 hx.2.1)

theorem exclude_next {s e : Schedule} {a x : Int}
    (hx : IsNext s a x) (he : ¬ e x) : IsNext (combine s e) a x :=
  ⟨hx.1, ⟨hx.2.1, he⟩, fun u hu h => hx.2.2 u hu h.1⟩

theorem empty_exhausted (a : Int) : Exhausted (fun _ => False) a :=
  fun _ _ h => h

theorem exhausted_no_next {s : Schedule} {a : Int} (h : Exhausted s a) :
    ¬ ∃ t, IsNext s a t := by
  rintro ⟨t, ht⟩
  exact h t ht.1 ht.2.1

/-- Adjacent query windows neither lose occurrences nor share their boundary. -/
theorem split_range (s : Schedule) {a b c : Int} (hab : a ≤ b) (hbc : b ≤ c) (t : Int) :
    (between s a c t ↔ between s a b t ∨ between s b c t) ∧
    ¬ (between s a b t ∧ between s b c t) := by
  unfold between
  by_cases h : s t <;> simp [h] <;> omega

/-- Any eligible witness bounds a finite interval containing a least one.
    This is a classical existence proof, not an executable search. -/
theorem next_exists {s : Schedule} {a t : Int} (ht : a < t) (hs : s t) :
    ∃ x, IsNext s a x := by
  by_cases h : ∃ u, a < u ∧ s u ∧ u < t
  · obtain ⟨u, hu, hsu, _⟩ := h
    exact next_exists hu hsu
  · refine ⟨t, ht, hs, fun u hu hsu => ?_⟩
    exact Int.le_of_not_gt fun hlt => h ⟨u, hu, hsu, hlt⟩
termination_by (t - a).toNat
decreasing_by omega

end Occura
