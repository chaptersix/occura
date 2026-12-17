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

end Occura.Optimization
