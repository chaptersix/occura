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

/-- Resuming after the last delivered tick recovers exactly the remaining
    suffix of a chronologically ordered, duplicate-free result. -/
theorem resume_exact (prefixItems rest : List Int) (cursor : Int)
    (sorted : (prefixItems ++ cursor :: rest).Pairwise (· < ·)) :
    (prefixItems ++ cursor :: rest).filter (fun t => decide (cursor < t)) = rest := by
  obtain ⟨_, tailOrder, cross⟩ := List.pairwise_append.mp sorted
  have before : prefixItems.filter (fun t => decide (cursor < t)) = [] := by
    apply List.filter_eq_nil_iff.mpr
    intro t ht
    have h := cross t ht cursor (by simp)
    simp [show ¬cursor < t by omega]
  have after : rest.filter (fun t => decide (cursor < t)) = rest := by
    apply List.filter_eq_self.mpr
    intro t ht
    exact decide_eq_true (List.pairwise_cons.mp tailOrder |>.1 t ht)
  rw [List.filter_append, before, List.filter_cons, after]
  simp

/-- Independent finite reference set. Keep only the last copy of each tick. -/
def distinct : List Int → List Int
  | [] => []
  | x :: xs => if x ∈ xs then distinct xs else x :: distinct xs

@[simp] theorem distinct_mem (xs : List Int) (t : Int) :
    t ∈ distinct xs ↔ t ∈ xs := by
  induction xs with
  | nil => simp [distinct]
  | cons x xs ih =>
    rw [distinct]
    split <;> simp [ih] <;> grind

theorem distinct_unique (xs : List Int) : (distinct xs).Nodup := by
  induction xs with
  | nil => simp [distinct]
  | cons x xs ih =>
    rw [distinct]
    split <;> simp_all

/-- Inputs may arrive out of order and contain duplicates. -/
def materialize (rule extra excluded : List Int) : List Int :=
  (distinct ((rule ++ extra).filter (fun t => !excluded.contains t))).mergeSort

theorem materialize_exact (rule extra excluded : List Int) (t : Int) :
    t ∈ materialize rule extra excluded ↔
    (t ∈ rule ∨ t ∈ extra) ∧ t ∉ excluded := by
  simp [materialize, or_and_right]

theorem materialize_strict (rule extra excluded : List Int) :
    (materialize rule extra excluded).Pairwise (· < ·) := by
  have nd : (materialize rule extra excluded).Nodup :=
    (List.mergeSort_perm _ _).symm.nodup (distinct_unique _)
  have ordered : (materialize rule extra excluded).Pairwise (· ≤ ·) := by
    unfold materialize
    have sorted := List.pairwise_mergeSort (le := fun a b : Int => decide (a ≤ b))
      (by simp; omega) (by simp; omega) (distinct ((rule ++ extra).filter (fun t => !excluded.contains t)))
    simpa using sorted
  exact (ordered.and nd).imp (by intro a b h; obtain ⟨le, ne⟩ := h; change a ≠ b at ne; omega)

/-- The first element after filtering by the strict cursor is a least witness. -/
theorem first_next (rule extra excluded : List Int) (cursor x : Int) (rest : List Int)
    (page : (materialize rule extra excluded).filter (fun t => decide (cursor < t)) = x :: rest) :
    IsNext (fun t => (t ∈ rule ∨ t ∈ extra) ∧ t ∉ excluded) cursor x := by
  have mem (t : Int) : t ∈ x :: rest ↔
      ((t ∈ rule ∨ t ∈ extra) ∧ t ∉ excluded) ∧ cursor < t := by
    rw [← page, List.mem_filter, materialize_exact, decide_eq_true_eq]
  have hx := (mem x).mp (by simp)
  refine ⟨hx.2, hx.1, ?_⟩
  intro u hu hs
  have order := (materialize_strict rule extra excluded).filter (fun t => decide (cursor < t))
  rw [page] at order
  rcases List.mem_cons.mp ((mem u).mpr ⟨hs, hu⟩) with rfl | h
  · exact Int.le_refl _
  · exact Int.le_of_lt ((List.pairwise_cons.mp order).1 u h)

/-- Rule-free plans distinguish global cancellation from an empty suffix.
    Work is charged only for the first visible explicit instant. -/
inductive ExplicitResult where
  | knownEmpty
  | exhausted
  | budget
  | atTick (t : Int)

def explicitNext (included excluded : List Int) (cursor : Int) (work : Nat) :=
  let plan := materialize [] included excluded
  if plan = [] then ExplicitResult.knownEmpty
  else match plan.filter (fun t => decide (cursor < t)) with
    | [] => ExplicitResult.exhausted
    | t :: _ => if work = 0 then ExplicitResult.budget else ExplicitResult.atTick t

def explicitSpec (s : Schedule) (cursor : Int) (work : Nat) : ExplicitResult → Prop
  | .knownEmpty => ∀ t, ¬ s t
  | .exhausted => (∃ t, s t) ∧ Exhausted s cursor
  | .budget => work = 0 ∧ ∃ t, cursor < t ∧ s t
  | .atTick t => 0 < work ∧ IsNext s cursor t

theorem explicit_correct (included excluded : List Int) (cursor : Int) (work : Nat) :
    explicitSpec (fun t => t ∈ included ∧ t ∉ excluded) cursor work
      (explicitNext included excluded cursor work) := by
  let plan := materialize [] included excluded
  have mem (t : Int) : t ∈ plan ↔ t ∈ included ∧ t ∉ excluded := by
    simp [plan, materialize_exact]
  unfold explicitNext
  dsimp only
  split
  · intro h
    exact fun ht => by simpa [show plan = [] by assumption] using (mem h).mpr ht
  · rename_i ne
    have existsHit : ∃ t, t ∈ included ∧ t ∉ excluded := by
      obtain ⟨t,ht⟩ := List.exists_mem_of_ne_nil plan ne
      exact ⟨t,(mem t).mp ht⟩
    split
    · rename_i empty
      refine ⟨existsHit, fun t later hit => ?_⟩
      have present : t ∈ plan.filter (fun u => decide (cursor < u)) :=
        List.mem_filter.mpr ⟨(mem t).mpr hit, decide_eq_true later⟩
      rw [show plan.filter (fun u => decide (cursor < u)) = [] from empty] at present
      contradiction
    · rename_i t rest page
      have least := first_next [] included excluded cursor t rest page
      simp only [List.not_mem_nil, false_or] at least
      split
      · exact ⟨by assumption,t,least.1,least.2.1⟩
      · exact ⟨by omega,least⟩

theorem explicit_unique {s : Schedule} {c : Int} {w : Nat} {x y : ExplicitResult}
    (hx : explicitSpec s c w x) (hy : explicitSpec s c w y) : x = y := by
  cases x <;> cases y <;> simp only [explicitSpec, Exhausted, IsNext] at * <;> grind

/-- Closed formula used by the Rust compilation check. -/
def pairNext (seed add remove cursor : Int) (work : Nat) :=
  let lo := min seed add
  let hi := max seed add
  let eligible := fun t => cursor < t ∧ t ≠ remove
  if lo = remove ∧ hi = remove then ExplicitResult.knownEmpty
  else if ¬ eligible lo ∧ ¬ eligible hi then ExplicitResult.exhausted
  else if work = 0 then ExplicitResult.budget
  else ExplicitResult.atTick (if eligible lo then lo else hi)

theorem pair_exact (seed add remove cursor : Int) (work : Nat) :
    pairNext seed add remove cursor work =
      explicitNext [seed,add] [remove] cursor work := by
  apply explicit_unique _ (explicit_correct _ _ _ _)
  unfold pairNext
  dsimp only
  repeat' split
  all_goals simp [explicitSpec, Exhausted, IsNext] <;> try grind
  refine ⟨by assumption, ?_⟩
  by_cases lo : cursor < min seed add ∧ min seed add ≠ remove
  · exact ⟨min seed add, by grind⟩
  · exact ⟨max seed add, by grind⟩

end Occura
