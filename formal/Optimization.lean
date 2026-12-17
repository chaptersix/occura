import Occurrences
import Series

namespace Occura.Optimization

/-- Count resolved nominal groups before exclusions and query clipping. -/
def rank (prefixGroups : List (List Int)) : Nat :=
  (prefixGroups.filter (fun g => !g.isEmpty)).length

/-- A seek or cached checkpoint may skip a prefix if it contributes no
    observed hits and the checkpoint supplies its exact consumed count.
    Empty groups cost zero. An overlap with two hits consumes one. -/
theorem skip_counted (keep : Int → Bool) (past future : List (List Int)) (limit used : Nat)
    (silent : ∀ g ∈ past, ∀ t ∈ g, keep t = false)
    (counted : used = rank past) :
    Series.scan keep (past ++ future) limit = Series.scan keep future (limit - used) := by
  subst used
  induction past generalizing limit with
  | nil => simp [rank]
  | cons g gs ih =>
    have rest := List.forall_mem_cons.mp silent
    cases g with
    | nil => simpa [rank, Series.scan] using ih limit rest.2
    | cons t ts =>
      have hidden : (t :: ts).filter keep = [] := by
        apply List.filter_eq_nil_iff.mpr
        intro x hx
        simp [rest.1 x hx]
      cases limit with
      | zero => simp [Series.scan_exact]
      | succ n =>
        rw [List.cons_append,Series.scan,hidden,List.nil_append]
        simpa [rank] using ih n rest.2

/-- A successful strict successor search or a proof of exhaustion.
    A work-limit error supplies neither result. -/
def answers (s : Schedule) (cursor : Int) : Option Int → Prop
  | none => Exhausted s cursor
  | some t => IsNext s cursor t

theorem unique {s : Schedule} {cursor : Int} {x y : Option Int}
    (hx : answers s cursor x) (hy : answers s cursor y) : x = y := by
  cases x <;> cases y
  · rfl
  · exact False.elim (exhausted_no_next hx ⟨_,hy⟩)
  · exact False.elim (exhausted_no_next hy ⟨_,hx⟩)
  · exact congrArg some (next_unique hx hy)

/-- An index need only preserve membership strictly beyond the cursor. -/
theorem after_cursor {s r : Schedule} {cursor : Int}
    (same : ∀ t, cursor < t → (s t ↔ r t)) (x : Option Int) :
    answers s cursor x ↔ answers r cursor x := by
  cases x with
  | none =>
    exact ⟨fun h t ht hr => h t ht ((same t ht).mpr hr),
      fun h t ht hs => h t ht ((same t ht).mp hs)⟩
  | some t =>
    change IsNext s cursor t ↔ IsNext r cursor t
    exact ⟨fun h => ⟨h.1,(same t h.1).mp h.2.1,fun u hu hr => h.2.2 u hu ((same u hu).mpr hr)⟩,
      fun h => ⟨h.1,(same t h.1).mpr h.2.1,fun u hu hs => h.2.2 u hu ((same u hu).mp hs)⟩⟩

/-- A counted seek after zone resolution preserves the entire ordered
    suffix, including additions, exclusions, duplicates and overlap hits.
    Each skipped group must be silent even when hit order differs from
    nominal candidate order. -/
theorem seek_results (past future : List (List Int)) (limit used : Nat)
    (extra excluded : List Int) (cursor : Int)
    (silent : ∀ g ∈ past, ∀ t ∈ g, t ≤ cursor ∨ t ∈ excluded)
    (counted : used = rank past) :
    let keep := fun t => decide (cursor < t) && !excluded.contains t
    materialize (Series.scan keep (past ++ future) limit) (extra.filter keep) excluded =
      materialize (Series.scan keep future (limit - used)) (extra.filter keep) excluded := by
  intro keep
  rw [skip_counted keep past future limit used _ counted]
  intro g hg t ht
  rcases silent g hg t ht with before | removed
  · simp [keep,show ¬cursor < t by omega]
  · simp [keep,removed]

/-- First candidate at or after the inclusive query lower bound on a
    fixed grid with no filters or zone. Index zero is DTSTART. -/
def firstIndex (seed lower stride : Int) :=
  (max (lower - seed) 0 + stride - 1) / stride

/-- Exactly the indices below the seek rank have already consumed COUNT.
    This includes windows starting before DTSTART or exactly on a hit. -/
theorem grid_prefix (seed lower stride i : Int) (step : 0 < stride) (hi : 0 ≤ i) :
    i < firstIndex seed lower stride ↔ seed + i * stride < lower := by
  have h := Int.mul_nonneg hi (Int.le_of_lt step)
  rw [firstIndex, ← Int.add_one_le_iff, Int.le_ediv_iff_mul_le step, Int.add_mul, Int.one_mul]
  omega

/-- In the unbounded mathematical grid, a counted rule has a remaining
    hit iff the computed index is below COUNT. No replay is required. -/
theorem grid_remaining (seed lower stride count : Int) (step : 0 < stride) :
    firstIndex seed lower stride < count ↔
    ∃ i : Int, 0 ≤ i ∧ i < count ∧ lower ≤ seed + i * stride := by
  have h : 0 ≤ firstIndex seed lower stride := Int.ediv_nonneg (by omega) (by omega)
  constructor
  · intro hc
    refine ⟨_, h, hc, ?_⟩
    have e := grid_prefix seed lower stride _ step h
    omega
  · rintro ⟨i, hi, hc, hl⟩
    have e := grid_prefix seed lower stride i step hi
    omega

/-- Test only the seek hit for a finite half-open window. The upper
    bound may include the civil horizon and the inclusive UNTIL cutoff. -/
theorem grid_window (seed lower upper stride count : Int) (step : 0 < stride) :
    let k := firstIndex seed lower stride
    (k < count ∧ seed + k * stride < upper) ↔
    ∃ i : Int, 0 ≤ i ∧ i < count ∧ lower ≤ seed + i * stride ∧ seed + i * stride < upper := by
  intro k
  have hk : 0 ≤ k := Int.ediv_nonneg (by omega) (by omega)
  constructor
  · rintro ⟨hc, hu⟩
    refine ⟨k, hk, hc, ?_, hu⟩
    exact Int.le_of_not_gt fun h => (Int.lt_irrefl k) ((grid_prefix seed lower stride k step hk).mpr h)
  · rintro ⟨i, hi, hc, hl, hu⟩
    have le : k ≤ i := Int.le_of_not_gt fun h =>
      (Int.not_lt_of_ge hl) ((grid_prefix seed lower stride i step hi).mp h)
    have mul := Int.mul_le_mul_of_nonneg_right le (Int.le_of_lt step)
    omega

/-- Civil ticks through the exclusive horizon and a stride of at most
    INTERVAL times a week fit the signed seek calculation. -/
theorem grid_bounds (seed lower stride : Int)
    (s : 0 ≤ seed ∧ seed < 315537897600) (l : 0 ≤ lower ∧ lower ≤ 315537897600)
    (d : 0 < stride ∧ stride ≤ 2147483647 * 604800) :
    let delta := lower - seed
    let total := max delta 0 + stride
    let k := firstIndex seed lower stride
    0 - 9223372036854775808 ≤ delta ∧ delta < 9223372036854775808 ∧ 1 ≤ total ∧ total < 9223372036854775808 ∧
      0 ≤ k ∧ k ≤ 315537897600 ∧ seed + k * stride < 9223372036854775808 := by
  intro delta total k
  have hk : 0 ≤ k := Int.ediv_nonneg (by omega) (by omega)
  have h : k * stride ≤ total - 1 := (Int.le_ediv_iff_mul_le d.1).mp (Int.le_refl k)
  have e := grid_prefix seed lower stride 315537897600 d.1 (by decide)
  have m := Int.mul_le_mul_of_nonneg_left (show 1 ≤ stride by omega) (show (0:Int) ≤ 315537897600 by decide)
  dsimp [k, total, delta] at *
  omega

end Occura.Optimization
