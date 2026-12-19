import Relevance
import DenseSeek

/-! Constant-time successor across one isolated offset change.

Local labels lie on the grid `seed + i * stride`. One change at `t` takes
the offset from `a` to `b`, as in `Resolution.resolve`. Below
`t + min a b` every label has the single image `l - a`; from `t + max a b`
every label has the single image `l - b`; in between, labels fall in a gap
(`a < b`) or an overlap (`b < a`) and the policy decides. Within each run
an image is the label minus a constant, or the transition instant, so the
least image at or after a cursor comes from one `firstIndex` per branch.

`closed` mirrors `Lattice::successor` in src/recurrence/transition.rs.
`sound` and `complete` prove it is the least resolved image at or after
`lo` over the indices `first ≤ i < cap`. `fault_first` proves the reported
index is the first visited label whose policy error is relevant against
the cutoff accumulated from earlier labels, as in `Relevance.observe`.
`DenseSeek.debit` identifies the final charged period, independently of
the offset. -/

namespace Occura.TransitionSeek
open Optimization Resolution Relevance

/-- Resolved images. An error contributes none. -/
def images (g : Gap) (f : Fold) (t a b l : Int) : List Int :=
  match resolve g f t a b l with
  | .ok xs => xs
  | .error _ => []

def gapImages (g : Gap) (t a b l : Int) : List Int :=
  match g with
  | .skip => []
  | .forward => [l-a]
  | .backward => [l-b]
  | .boundary => [t]
  | .reject => []

def foldImages (f : Fold) (a b l : Int) : List Int :=
  match f with
  | .earlier => [l-a]
  | .later => [l-b]
  | .both => [l-a,l-b]
  | .skip => []
  | .reject => []

/-- The three runs of the local axis. -/
theorem runs (g : Gap) (f : Fold) (t a b l : Int) :
    images g f t a b l =
      if l < t + min a b then [l-a]
      else if t + max a b ≤ l then [l-b]
      else if a < b then gapImages g t a b l
      else foldImages f a b l := by
  unfold images resolve
  by_cases h1 : l - a < t <;> by_cases h2 : l - b < t <;>
    simp only [h1, h2, ↓reduceIte]
  · simp only [show l < t + min a b by omega, ↓reduceIte]
  · simp only [show ¬ l < t + min a b by omega, show ¬ t + max a b ≤ l by omega,
      show ¬ a < b by omega, ↓reduceIte]
    cases f <;> rfl
  · simp only [show ¬ l < t + min a b by omega, show ¬ t + max a b ≤ l by omega,
      show a < b by omega, ↓reduceIte]
    cases g <;> rfl
  · simp only [show ¬ l < t + min a b by omega, show t + max a b ≤ l by omega, ↓reduceIte]

/-- Least of the present values. -/
def optMin : List (Option Int) → Option Int
  | [] => none
  | none :: xs => optMin xs
  | some x :: xs => some (match optMin xs with | none => x | some y => min x y)

theorem optMin_le (xs : List (Option Int)) (x : Int) (mem : some x ∈ xs) :
    ∃ h, optMin xs = some h ∧ h ≤ x := by
  induction xs with
  | nil => simp at mem
  | cons o xs ih =>
    cases o with
    | none =>
      simp only [List.mem_cons, reduceCtorEq, false_or] at mem
      exact ih mem
    | some y =>
      simp only [List.mem_cons, Option.some.injEq] at mem
      simp only [optMin]
      rcases mem with e | mem
      · subst e
        cases optMin xs with
        | none => exact ⟨_, rfl, Int.le_refl _⟩
        | some z => exact ⟨_, rfl, Int.min_le_left _ _⟩
      · obtain ⟨h, eq, le⟩ := ih mem
        rw [eq]
        exact ⟨_, rfl, by simp only; omega⟩

theorem optMin_mem (xs : List (Option Int)) (h : Int) (eq : optMin xs = some h) :
    some h ∈ xs := by
  induction xs with
  | nil => simp [optMin] at eq
  | cons o xs ih =>
    cases o with
    | none => exact List.mem_cons_of_mem _ (ih eq)
    | some y =>
      simp only [optMin, Option.some.injEq] at eq
      revert eq
      cases e : optMin xs with
      | none => intro eq; subst eq; simp
      | some z =>
        intro eq
        simp only at eq
        by_cases le : y ≤ z
        · rw [Int.min_eq_left le] at eq; subst eq; simp
        · rw [Int.min_eq_right (by omega)] at eq; subst eq
          exact List.mem_cons_of_mem _ (ih e)

/-- Least `seed + j * stride - c` at or after `lo` over `lower ≤ j < upper`. -/
def least (seed stride lo c lower upper : Int) : Option Int :=
  let j := max lower (firstIndex seed (lo + c) stride)
  if j < upper then some (seed + j * stride - c) else none

theorem least_sound (seed stride lo c lower upper v : Int) (step : 0 < stride)
    (eq : least seed stride lo c lower upper = some v) :
    ∃ j, lower ≤ j ∧ j < upper ∧ v = seed + j * stride - c ∧ lo ≤ v := by
  unfold least at eq
  dsimp only at eq
  split at eq
  · rename_i lt
    cases eq
    have nonneg : 0 ≤ firstIndex seed (lo + c) stride :=
      Int.ediv_nonneg (by omega) (by omega)
    have k := grid_prefix seed (lo + c) stride (max lower (firstIndex seed (lo + c) stride))
      step (by omega)
    exact ⟨_, by omega, lt, rfl, by omega⟩
  · cases eq

theorem least_complete (seed stride lo c lower upper i : Int) (step : 0 < stride)
    (lo_i : lower ≤ i) (hi_i : i < upper) (nonneg : 0 ≤ i)
    (late : lo ≤ seed + i * stride - c) :
    ∃ v, least seed stride lo c lower upper = some v ∧ v ≤ seed + i * stride - c := by
  have k := grid_prefix seed (lo + c) stride i step nonneg
  have le : firstIndex seed (lo + c) stride ≤ i := by omega
  unfold least
  dsimp only
  simp only [show max lower (firstIndex seed (lo + c) stride) < upper by omega, ↓reduceIte]
  refine ⟨_, rfl, ?_⟩
  have := Int.mul_le_mul_of_nonneg_right
    (show max lower (firstIndex seed (lo + c) stride) ≤ i by omega) (Int.le_of_lt step)
  omega

/-- Branch values of the run between `t + min a b` and `t + max a b`. -/
def middle (g : Gap) (f : Fold) (t a b seed stride lo mid upper : Int) :
    List (Option Int) :=
  if a < b then
    match g with
    | .skip => []
    | .forward => [least seed stride lo a mid upper]
    | .backward => [least seed stride lo b mid upper]
    | .boundary => [if mid < upper ∧ lo ≤ t then some t else none]
    | .reject => []
  else if b < a then
    match f with
    | .earlier => [least seed stride lo a mid upper]
    | .later => [least seed stride lo b mid upper]
    | .both => [least seed stride lo a mid upper, least seed stride lo b mid upper]
    | .skip => []
    | .reject => []
  else []

def midIndex (t a b seed stride first : Int) :=
  max first (firstIndex seed (t + min a b) stride)

def lateIndex (t a b seed stride first : Int) :=
  max first (firstIndex seed (t + max a b) stride)

def branches (g : Gap) (f : Fold) (t a b seed stride lo first cap : Int) :
    List (Option Int) :=
  let mid := midIndex t a b seed stride first
  let late := lateIndex t a b seed stride first
  [least seed stride lo a first (min mid cap)] ++
    middle g f t a b seed stride lo mid (min late cap) ++
    [least seed stride lo b late cap]

/-- `Lattice::successor` before the window and debit checks. -/
def closed (g : Gap) (f : Fold) (t a b seed stride lo first cap : Int) : Option Int :=
  optMin (branches g f t a b seed stride lo first cap)

theorem below (seed stride x i : Int) (step : 0 < stride) (nonneg : 0 ≤ i) (first : Int)
    (ge : first ≤ i) :
    i < max first (firstIndex seed x stride) ↔ seed + i * stride < x := by
  have := grid_prefix seed x stride i step nonneg
  omega

theorem early_run (g : Gap) (f : Fold) (t a b seed stride first : Int)
    (step : 0 < stride) (start : 0 ≤ first) (j : Int) (lj : first ≤ j) (hj : j < midIndex t a b seed stride first) :
    images g f t a b (seed + j * stride) = [seed + j * stride - a] := by
  have := (below seed stride (t + min a b) j step (by omega) first lj).mp hj
  rw [runs, ite_eq_left this]

theorem late_run (g : Gap) (f : Fold) (t a b seed stride first : Int)
    (step : 0 < stride) (start : 0 ≤ first) (j : Int) (lj : lateIndex t a b seed stride first ≤ j) :
    images g f t a b (seed + j * stride) = [seed + j * stride - b] := by
  have f0 : first ≤ j := Int.le_trans (Int.le_max_left _ _) lj
  have b0 := below seed stride (t + max a b) j step (by omega) first f0
  have : ¬ seed + j * stride < t + max a b := fun h => by
    unfold lateIndex at lj; have := b0.mpr h; omega
  rw [runs, ite_eq_right (by omega), ite_eq_left (by omega)]

theorem mid_run (g : Gap) (f : Fold) (t a b seed stride first : Int)
    (step : 0 < stride) (start : 0 ≤ first) (j : Int) (lj : midIndex t a b seed stride first ≤ j)
    (hj : j < lateIndex t a b seed stride first) :
    images g f t a b (seed + j * stride) =
      if a < b then gapImages g t a b (seed + j * stride)
      else foldImages f a b (seed + j * stride) := by
  have f0 : first ≤ j := Int.le_trans (Int.le_max_left _ _) lj
  have b0 := below seed stride (t + min a b) j step (by omega) first f0
  have m : ¬ seed + j * stride < t + min a b := fun h => by
    unfold midIndex at lj; have := b0.mpr h; omega
  have l := (below seed stride (t + max a b) j step (by omega) first f0).mp hj
  rw [runs, ite_eq_right m, ite_eq_right (by omega)]

/-- Every branch value is a resolved image at or after `lo` of a label
    with index in `[first, cap)`. -/
theorem sound (g : Gap) (f : Fold) (t a b seed stride lo first cap h : Int)
    (step : 0 < stride) (start : 0 ≤ first)
    (eq : closed g f t a b seed stride lo first cap = some h) :
    ∃ i, first ≤ i ∧ i < cap ∧ lo ≤ h ∧
      h ∈ images g f t a b (seed + i * stride) := by
  have mem := optMin_mem _ _ eq
  unfold branches at mem
  simp only [List.mem_append, List.mem_singleton] at mem
  -- A middle value from `least` over the run.
  have via : ∀ c, some h = least seed stride lo c (midIndex t a b seed stride first)
        (min (lateIndex t a b seed stride first) cap) →
      (∀ j, midIndex t a b seed stride first ≤ j → j < lateIndex t a b seed stride first →
        seed + j * stride - c ∈ images g f t a b (seed + j * stride)) →
      ∃ i, first ≤ i ∧ i < cap ∧ lo ≤ h ∧ h ∈ images g f t a b (seed + i * stride) := by
    intro c e img
    obtain ⟨j, lj, hj, v, lv⟩ := least_sound _ _ _ _ _ _ _ step e.symm
    have : first ≤ j := Int.le_trans (Int.le_max_left _ _) lj
    exact ⟨j, this, by omega, lv, v ▸ img j lj (by omega)⟩
  rcases mem with (e | e) | e
  · obtain ⟨j, lj, hj, v, lv⟩ := least_sound _ _ _ _ _ _ _ step e.symm
    refine ⟨j, lj, by omega, lv, ?_⟩
    rw [early_run g f t a b seed stride first step start j lj (by omega)]
    simp [v]
  · unfold middle at e
    by_cases rise : a < b
    · simp only [rise, ↓reduceIte] at e
      cases g with
      | skip => simp at e
      | reject => simp at e
      | forward =>
        simp only [List.mem_singleton] at e
        refine via a e fun j lj hj => ?_
        rw [mid_run _ f t a b seed stride first step start j lj hj]
        simp [rise, gapImages]
      | backward =>
        simp only [List.mem_singleton] at e
        refine via b e fun j lj hj => ?_
        rw [mid_run _ f t a b seed stride first step start j lj hj]
        simp [rise, gapImages]
      | boundary =>
        simp only [List.mem_singleton] at e
        by_cases c : midIndex t a b seed stride first <
            min (lateIndex t a b seed stride first) cap ∧ lo ≤ t
        · rw [ite_eq_left c] at e
          cases e
          have f0 : first ≤ midIndex t a b seed stride first := Int.le_max_left _ _
          refine ⟨_, f0, by omega, c.2, ?_⟩
          rw [mid_run _ f t a b seed stride first step start _ (Int.le_refl _) (by omega)]
          simp [rise, gapImages]
        · rw [ite_eq_right c] at e
          cases e
    · by_cases fall : b < a
      · simp only [rise, fall, ↓reduceIte] at e
        have fold : ∀ j, midIndex t a b seed stride first ≤ j →
            j < lateIndex t a b seed stride first →
            images g f t a b (seed + j * stride) = foldImages f a b (seed + j * stride) := by
          intro j lj hj
          rw [mid_run g f t a b seed stride first step start j lj hj]
          simp [rise]
        cases f with
        | skip => simp at e
        | reject => simp at e
        | earlier =>
          simp only [List.mem_singleton] at e
          exact via a e fun j lj hj => by rw [fold j lj hj]; simp [foldImages]
        | later =>
          simp only [List.mem_singleton] at e
          exact via b e fun j lj hj => by rw [fold j lj hj]; simp [foldImages]
        | both =>
          simp only [List.mem_cons, List.not_mem_nil, or_false] at e
          rcases e with e | e
          · exact via a e fun j lj hj => by rw [fold j lj hj]; simp [foldImages]
          · exact via b e fun j lj hj => by rw [fold j lj hj]; simp [foldImages]
      · simp [rise, fall] at e
  · obtain ⟨j, lj, hj, v, lv⟩ := least_sound _ _ _ _ _ _ _ step e.symm
    have : first ≤ j := Int.le_trans (Int.le_max_left _ _) lj
    refine ⟨j, this, hj, lv, ?_⟩
    rw [late_run g f t a b seed stride first step start j lj]
    simp [v]

/-- No resolved image at or after `lo` of a label with index in
    `[first, cap)` precedes the closed form. -/
theorem complete (g : Gap) (f : Fold) (t a b seed stride lo first cap i u : Int)
    (step : 0 < stride) (start : 0 ≤ first) (lower : first ≤ i) (upper : i < cap)
    (mem : u ∈ images g f t a b (seed + i * stride)) (late_u : lo ≤ u) :
    ∃ h, closed g f t a b seed stride lo first cap = some h ∧ h ≤ u := by
  suffices ∃ v, some v ∈ branches g f t a b seed stride lo first cap ∧ v ≤ u by
    obtain ⟨v, m, le⟩ := this
    obtain ⟨h, e, hv⟩ := optMin_le _ v m
    exact ⟨h, e, by omega⟩
  unfold branches
  simp only [List.mem_append, List.mem_singleton]
  have nonneg : 0 ≤ i := by omega
  by_cases early : i < midIndex t a b seed stride first
  · rw [early_run g f t a b seed stride first step start i lower early] at mem
    simp only [List.mem_singleton] at mem
    subst mem
    obtain ⟨v, e, le⟩ := least_complete seed stride lo a first
      (min (midIndex t a b seed stride first) cap) i step lower (by omega) nonneg late_u
    exact ⟨v, Or.inl (Or.inl e.symm), le⟩
  by_cases final : lateIndex t a b seed stride first ≤ i
  · rw [late_run g f t a b seed stride first step start i final] at mem
    simp only [List.mem_singleton] at mem
    subst mem
    obtain ⟨v, e, le⟩ := least_complete seed stride lo b
      (lateIndex t a b seed stride first) cap i step final upper nonneg late_u
    exact ⟨v, Or.inr e.symm, le⟩
  have lj : midIndex t a b seed stride first ≤ i := by omega
  have hj : i < lateIndex t a b seed stride first := by omega
  rw [mid_run g f t a b seed stride first step start i lj hj] at mem
  have run := fun c (img : u = seed + i * stride - c) =>
    least_complete seed stride lo c (midIndex t a b seed stride first)
      (min (lateIndex t a b seed stride first) cap) i step lj (by omega) nonneg (img ▸ late_u)
  unfold middle
  by_cases rise : a < b
  · simp only [rise, ↓reduceIte] at mem ⊢
    cases g with
    | skip => simp [gapImages] at mem
    | reject => simp [gapImages] at mem
    | forward =>
      simp only [gapImages, List.mem_singleton] at mem
      obtain ⟨v, e, le⟩ := run a mem
      exact ⟨v, Or.inl (Or.inr (by simp [e])), by omega⟩
    | backward =>
      simp only [gapImages, List.mem_singleton] at mem
      obtain ⟨v, e, le⟩ := run b mem
      exact ⟨v, Or.inl (Or.inr (by simp [e])), by omega⟩
    | boundary =>
      simp only [gapImages, List.mem_singleton] at mem
      refine ⟨t, Or.inl (Or.inr ?_), by omega⟩
      have c : midIndex t a b seed stride first <
          min (lateIndex t a b seed stride first) cap ∧ lo ≤ t := ⟨by omega, by omega⟩
      simp [c]
  · by_cases fall : b < a
    · simp only [rise, fall, ↓reduceIte] at mem ⊢
      cases f with
      | skip => simp [foldImages] at mem
      | reject => simp [foldImages] at mem
      | earlier =>
        simp only [foldImages, List.mem_singleton] at mem
        obtain ⟨v, e, le⟩ := run a mem
        exact ⟨v, Or.inl (Or.inr (by simp [e])), by omega⟩
      | later =>
        simp only [foldImages, List.mem_singleton] at mem
        obtain ⟨v, e, le⟩ := run b mem
        exact ⟨v, Or.inl (Or.inr (by simp [e])), by omega⟩
      | both =>
        simp only [foldImages, List.mem_cons, List.not_mem_nil, or_false] at mem
        rcases mem with mem | mem
        · obtain ⟨v, e, le⟩ := run a mem
          exact ⟨v, Or.inl (Or.inr (by simp [e])), by omega⟩
        · obtain ⟨v, e, le⟩ := run b mem
          exact ⟨v, Or.inl (Or.inr (by simp [e])), by omega⟩
    · -- Equal offsets leave no run between the two unique runs.
      exfalso
      simp only [midIndex, lateIndex] at lj hj
      have : min a b = max a b := by omega
      rw [this] at lj
      omega

/-- The policy rejects the labels between the two unique runs. -/
def rejects (g : Gap) (f : Fold) (a b : Int) : Prop :=
  (a < b ∧ g = .reject) ∨ (b < a ∧ f = .reject)

theorem errs_iff (g : Gap) (f : Fold) (t a b seed stride first j : Int)
    (step : 0 < stride) (start : 0 ≤ first) (lj : first ≤ j) :
    (∃ e, resolve g f t a b (seed + j * stride) = .error e) ↔
      midIndex t a b seed stride first ≤ j ∧ j < lateIndex t a b seed stride first ∧
        rejects g f a b := by
  have m := below seed stride (t + min a b) j step (by omega) first lj
  have l := below seed stride (t + max a b) j step (by omega) first lj
  simp only [midIndex, lateIndex]
  unfold rejects resolve
  by_cases h1 : seed + j * stride - a < t <;> by_cases h2 : seed + j * stride - b < t <;>
    simp only [h1, h2, ↓reduceIte]
  · simp; omega
  · cases f <;> simp <;> omega
  · cases g <;> simp <;> omega
  · simp; omega

theorem needed_iff (t a b lo hi l : Int) (run : t + min a b ≤ l ∧ l < t + max a b) :
    needed lo hi t a b l ↔ lo ≤ l - min a b ∧ l - max a b < hi := by
  unfold needed envelope
  by_cases h1 : l - a < t <;> by_cases h2 : l - b < t <;>
    simp only [h1, h2, ↓reduceIte] <;> omega

/-- Under a rejecting policy the cutoff on reaching any label of the
    middle run is the least image of the run before it. -/
theorem cut_in_run (g : Gap) (f : Fold) (t a b seed stride lo first i : Int)
    (rej : rejects g f a b) (lj : midIndex t a b seed stride first ≤ i)
    (hj : i < lateIndex t a b seed stride first) :
    closed g f t a b seed stride lo first i =
      least seed stride lo a first (midIndex t a b seed stride first) := by
  unfold closed branches
  have none_late : least seed stride lo b (lateIndex t a b seed stride first) i = none := by
    unfold least
    simp only
    rw [ite_eq_right (by omega)]
  have empty : middle g f t a b seed stride lo (midIndex t a b seed stride first)
      (min (lateIndex t a b seed stride first) i) = [] := by
    unfold middle
    rcases rej with ⟨r, e⟩ | ⟨r, e⟩
    · subst e; simp [r]
    · subst e; simp [r, show ¬ a < b by omega]
  simp only [none_late, empty, Int.min_eq_left lj, List.append_nil, List.cons_append,
    List.nil_append]
  cases least seed stride lo a first (midIndex t a b seed stride first) <;> rfl

/-- The fault reported by `Lattice::successor` without COUNT. `cut i` is
    the collector's cutoff on reaching label `i`: the least image at or
    after `lo` of the visited labels `first ≤ k < i`, else `stop`. The
    reported index is the first whose error is relevant, and if none is
    reported no visited label has a relevant error. -/
theorem fault_first (g : Gap) (f : Fold) (t a b seed stride lo first stop : Int)
    (step : 0 < stride) (start : 0 ≤ first) (rej : rejects g f a b) :
    let cut := fun i => (closed g f t a b seed stride lo first i).getD stop
    let relevant := fun i =>
      (∃ e, resolve g f t a b (seed + i * stride) = .error e) ∧
        needed lo (cut i) t a b (seed + i * stride)
    let upper := (least seed stride lo a first (midIndex t a b seed stride first)).getD stop
    let j := max (midIndex t a b seed stride first) (firstIndex seed (lo + min a b) stride)
    (j < lateIndex t a b seed stride first ∧ seed + j * stride - max a b < upper →
        relevant j ∧ ∀ i, first ≤ i → i < j → ¬ relevant i) ∧
    (¬ (j < lateIndex t a b seed stride first ∧ seed + j * stride - max a b < upper) →
        ∀ i, first ≤ i → ¬ relevant i) := by
  intro cut relevant upper j
  have midFirst : first ≤ midIndex t a b seed stride first := Int.le_max_left _ _
  -- In the run, relevance depends only on the label and the fixed cutoff.
  have char : ∀ i, first ≤ i → (relevant i ↔
      midIndex t a b seed stride first ≤ i ∧ i < lateIndex t a b seed stride first ∧
        lo ≤ seed + i * stride - min a b ∧ seed + i * stride - max a b < upper) := by
    intro i fi
    simp only [relevant, errs_iff g f t a b seed stride first i step start fi]
    constructor
    · rintro ⟨⟨lm, hl, _⟩, need⟩
      have m := below seed stride (t + min a b) i step (by omega) first fi
      have l := below seed stride (t + max a b) i step (by omega) first fi
      simp only [midIndex, lateIndex] at lm hl
      have run : t + min a b ≤ seed + i * stride ∧ seed + i * stride < t + max a b :=
        ⟨Int.le_of_not_gt fun h => by have := m.mpr h; omega, l.mp hl⟩
      rw [needed_iff _ _ _ _ _ _ run] at need
      simp only [cut, cut_in_run g f t a b seed stride lo first i rej lm hl] at need
      exact ⟨lm, hl, need⟩
    · rintro ⟨lm, hl, need⟩
      refine ⟨⟨lm, hl, rej⟩, ?_⟩
      have m := below seed stride (t + min a b) i step (by omega) first fi
      have l := below seed stride (t + max a b) i step (by omega) first fi
      simp only [midIndex, lateIndex] at lm hl
      have run : t + min a b ≤ seed + i * stride ∧ seed + i * stride < t + max a b :=
        ⟨Int.le_of_not_gt fun h => by have := m.mpr h; omega, l.mp hl⟩
      rw [needed_iff _ _ _ _ _ _ run]
      simp only [cut, cut_in_run g f t a b seed stride lo first i rej lm hl]
      exact need
  have reach := fun i (n : 0 ≤ i) => grid_prefix seed (lo + min a b) stride i step n
  have mono : ∀ i k, i ≤ k → seed + i * stride ≤ seed + k * stride := fun i k le => by
    have := Int.mul_le_mul_of_nonneg_right le (Int.le_of_lt step); omega
  refine ⟨fun ⟨hj, below_upper⟩ => ⟨?_, ?_⟩, fun none i fi => ?_⟩
  · have fj : first ≤ j := by omega
    rw [char j fj]
    have := reach j (by omega)
    refine ⟨Int.le_max_left _ _, hj, ?_, below_upper⟩
    have : ¬ j < firstIndex seed (lo + min a b) stride := by omega
    omega
  · intro i fi lt rel
    rw [char i fi] at rel
    have := reach i (by omega)
    omega
  · intro rel
    rw [char i fi] at rel
    obtain ⟨lm, hl, lo_i, up_i⟩ := rel
    have := reach i (by omega)
    have ji : j ≤ i := by omega
    have := mono j i ji
    exact none ⟨by omega, by omega⟩

/-- Every image lies between the label minus the larger and the label
    minus the smaller offset. With offsets below one day, labels at or
    after `lo + 4d` cannot have an image before `lo + 3d`. -/
theorem enclosed (g : Gap) (f : Fold) (t a b l u : Int)
    (mem : u ∈ images g f t a b l) : l - max a b ≤ u ∧ u ≤ l - min a b := by
  rw [runs] at mem
  split at mem
  · simp at mem; omega
  split at mem
  · simp at mem; omega
  split at mem
  · cases g <;> simp [gapImages] at mem <;> omega
  · cases f <;> simp [foldImages] at mem <;> omega

/-- Charged periods precede the first period starting at or after
    `h + 1d` (`DenseSeek.debit`). Their labels lie in `(lo-2d, lo+4d)`
    when `h < lo + 2d`, the stride is at most a day and the seed is a day
    before the cursor, so the two offsets around the single change in
    `(lo-3d, lo+5d]` determine every image visited. -/
theorem window (base seed lo stride h : Int)
    (d : 0 < stride ∧ stride ≤ 86400) (aligned : base ≤ seed ∧ seed < base + stride)
    (before : seed ≤ lo - 86400) (near : h < lo + 2 * 86400) :
    let first := (lo - 86400 - base) / stride
    ∀ i : Int, first ≤ i → i < firstIndex base (h + 86400) stride →
      lo - 2 * 86400 < seed + i * stride ∧ seed + i * stride < lo + 4 * 86400 := by
  intro first i ge lt
  have pos : 0 ≤ first := Int.ediv_nonneg (by omega) (by omega)
  have gt := (Int.ediv_lt_iff_lt_mul d.1).mp (show first < first + 1 by omega)
  rw [Int.add_mul, Int.one_mul] at gt
  have early := Int.mul_le_mul_of_nonneg_right ge (Int.le_of_lt d.1)
  have start := (grid_prefix base (h + 86400) stride i d.1 (by omega)).mp lt
  omega

end Occura.TransitionSeek
