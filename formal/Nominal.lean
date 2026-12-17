import Dynamic

namespace Occura.Nominal
open Candidates Denotation Series

theorem separated (r : Selectors) (seed step : Int) (i j : Nat)
    (positive : 0 < step) (later : i < j) :
    (bounds r seed step i).2 ≤ (bounds r seed step j).1 := by
  have delta := Int.mul_le_mul_of_nonneg_left
    (show (i : Int)+1 ≤ j by omega) (show 0 ≤ step by omega)
  rw [Int.mul_add,Int.mul_one] at delta
  unfold bounds
  cases Civil.civil (seed/86400) with
  | mk y date =>
    obtain ⟨m,d⟩ := date
    cases r.freq <;> dsimp only
    · omega
    · omega
    · omega
    · omega
    · omega
    · apply Window.months; omega
    · have := Civil.jan_mono (y+step*i+1) (y+step*j) (by omega)
      omega

theorem positioned_order (ps xs : List Int) (sorted : xs.Pairwise (· < ·)) :
    (select ps xs).Pairwise (· < ·) := by
  unfold select
  apply List.Pairwise.filterMap _ _ (Periods.strict _ _ _ _ _)
  intro i j lt x hx y hy
  obtain ⟨hi,rfl⟩ := List.getElem?_eq_some_iff.mp hx
  obtain ⟨hj,rfl⟩ := List.getElem?_eq_some_iff.mp hy
  exact List.pairwise_iff_getElem.mp sorted i j hi hj lt

theorem ordered (r : Selectors) (base : Rule) (step : Int) (n : Nat)
    (positive : 0 < step) :
    (Horizon.nominal (expand r base step n)).Pairwise (· < ·) := by
  rw [Horizon.nominal,List.pairwise_flatMap]
  constructor
  · intro xs h
    obtain ⟨i,_,rfl⟩ := List.mem_map.mp h
    exact positioned_order _ _ (Candidates.strict _ _ _ _)
  · unfold expand
    dsimp only
    rw [List.pairwise_map]
    apply List.pairwise_lt_range.imp
    intro i j lt x hx y hy
    obtain ⟨_,hx,_⟩ := (selected _ _ _).mp hx
    obtain ⟨_,hy,_⟩ := (selected _ _ _).mp hy
    have a := (complete_period r base.seed step i x).mp (List.mem_of_getElem? hx)
    have b := (complete_period r base.seed step j y).mp (List.mem_of_getElem? hy)
    have := separated r base.seed step i j positive lt
    omega

/-- Scan a prefix of the already positioned stream, retaining the full
    rule's quota. Never recompute positions on a partially visited period. -/
def retained (r : Rule) (keep : Int → Bool) (cap : Nat) (xs : List Int) :=
  (materialize (scan keep (xs.map (image r)) (limit r))
    (r.additions.filter keep) r.exclusions).take cap

theorem stop (r : Rule) (keep : Int → Bool) (cap : Nat) (past future : List Int)
    (x last maxOffset : Int)
    (split : Horizon.nominal r = past ++ x :: future)
    (order : (Horizon.nominal r).Pairwise (· < ·))
    (bounded : ∀ l, ∀ t ∈ r.resolve l, l - maxOffset ≤ t)
    (enough : last ≤ x - maxOffset)
    (full : (retained r keep cap past).length = cap)
    (edge : (retained r keep cap past).getLast? = some last) :
    Query.collect r keep cap = retained r keep cap past := by
  rw [split] at order
  have after := (List.pairwise_cons.mp (List.pairwise_append.mp order).2.1).1
  obtain ⟨tail,eq,h⟩ := Dynamic.append keep (past.map (image r))
    ((x :: future).map (image r)) (limit r)
  have late (t : Int) (ht : t ∈ tail) : last ≤ t := by
    obtain ⟨g,hg,mem⟩ := h t ht
    obtain ⟨l,hl,rfl⟩ := List.mem_map.mp hg
    have le : x ≤ l := by
      rcases List.mem_cons.mp hl with rfl | later
      · omega
      exact Int.le_of_lt (after l later)
    have hit : t ∈ r.resolve l := by
      unfold image at mem
      split at mem
      · contradiction
      cases e : r.bound <;> simp [e] at mem <;> grind
    have := bounded l t hit
    omega
  have gs : groups r = past.map (image r) ++ (x :: future).map (image r) := by
    change (Horizon.nominal r).map _ = _
    rw [split,List.map_append]
  unfold retained at full edge ⊢
  rw [List.length_take] at full
  rw [Query.bounded,← Query.filtered,gs,eq]
  exact Page.cutoff _ _ _ _ _ _ (by omega) edge late

end Occura.Nominal
