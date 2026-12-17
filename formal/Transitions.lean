import Std

namespace Occura.Transitions

/-- At the transition instant t, the new offset b already applies. -/
def clock (t a b u : Int) := u + if u < t then a else b

/-- The two tests in classify enumerate precisely the inverse image. -/
theorem inverse (l t a b u : Int) :
    clock t a b u = l ↔
      (l-a < t ∧ u = l-a) ∨ (t ≤ l-b ∧ u = l-b) := by
  unfold clock
  split <;> omega

theorem gap (l t a b : Int) :
    (¬ ∃ u, clock t a b u = l) ↔ t+a ≤ l ∧ l < t+b := by
  simp only [inverse]
  constructor
  · intro h
    apply Classical.byContradiction
    intro bad
    apply h
    by_cases old : l-a < t
    · exact ⟨l-a, Or.inl ⟨old, rfl⟩⟩
    · exact ⟨l-b, Or.inr ⟨by omega, rfl⟩⟩
  · rintro h ⟨u, hu⟩
    omega

theorem overlap (l t a b : Int) :
    (∃ u v, u < v ∧ clock t a b u = l ∧ clock t a b v = l) ↔
      t+b ≤ l ∧ l < t+a := by
  simp only [inverse]
  constructor
  · rintro ⟨u, v, h⟩
    omega
  · intro h
    exact ⟨l-a, l-b, by omega⟩

theorem shifts (l t a b : Int) (h : t+a ≤ l ∧ l < t+b) :
    l-b < t ∧ t ≤ l-a ∧
    clock t a b (l-b) = l-(b-a) ∧ clock t a b (l-a) = l+(b-a) := by
  simp only [clock, ite_eq_left (show l-b < t by omega), ite_eq_right (show ¬ l-a < t by omega)]
  omega

/-- Enclose actual images, both gap shifts and the gap boundary. -/
def possible (l t a b u : Int) : Prop :=
  u = l-a ∨ u = l-b ∨ (t+a ≤ l ∧ l < t+b ∧ u = t)

theorem cutoff (l t a b u upper maxOffset : Int) (ha : a ≤ maxOffset)
    (hb : b ≤ maxOffset) (stop : upper ≤ l-maxOffset)
    (h : possible l t a b u) : upper ≤ u := by
  unfold possible at h
  omega

theorem isolated (l s t day : Int) (hs : l-day < s) (ht : t < l+day)
    (spacing : 2*day ≤ t-s) : False := by omega

/-- Field order follows Mapping. Compare local interval classification
    (the widened Kani oracle) with the two UTC inverse tests. -/
inductive Mapping where
  | unique (u : Int)
  | gap (backward atTick forward : Int)
  | overlap (earlier later : Int)

def intervalMapping (l t a b : Int) : Mapping :=
  if l < t + min a b then .unique (l-a)
  else if l ≥ t + max a b then .unique (l-b)
  else if a < b then .gap (l-max a b) t (l-min a b)
  else .overlap (l-max a b) (l-min a b)

def inverseMapping (l t a b : Int) : Mapping :=
  if l-a < t then
    if l-b < t then .unique (l-a) else .overlap (l-a) (l-b)
  else if l-b < t then .gap (l-b) t (l-a) else .unique (l-b)

theorem interval_inverse (l t a b : Int) :
    intervalMapping l t a b = inverseMapping l t a b := by
  unfold intervalMapping inverseMapping
  repeat' first | rfl | omega | split | (congr 1 <;> omega)

def representable (l a b : Int) : Prop :=
  -9223372036854775808 ≤ l - max a b ∧ l - min a b ≤ 9223372036854775807

theorem two_subtractions (l a b : Int) :
    representable l a b ↔
      (-9223372036854775808 ≤ l-a ∧ l-a ≤ 9223372036854775807) ∧
      (-9223372036854775808 ≤ l-b ∧ l-b ≤ 9223372036854775807) := by
  unfold representable
  omega

theorem civil_images (l a b : Int) (civil : 0 ≤ l ∧ l < 315537897600)
    (old : -2147483648 ≤ a ∧ a ≤ 2147483647)
    (new : -2147483648 ≤ b ∧ b ≤ 2147483647) : representable l a b := by
  unfold representable
  omega

end Occura.Transitions
