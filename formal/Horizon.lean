import Candidates
import Query

namespace Occura.Horizon
open Candidates Civil Series Denotation

/-- Conservative period counts for the entire supported civil domain.
    These are mathematical bounds, never a recommendation to scan. -/
def count : Frequency → Nat
  | .secondly => 315537897600
  | .minutely => 5258964960
  | .hourly => 87649416
  | .daily => 3652059
  | .weekly => 521724
  | .monthly => 119988
  | .yearly => 9999

theorem after (r : Selectors) (seed step : Int) (i : Nat)
    (hs : 0 ≤ seed ∧ seed < 315537897600) (positive : 0 < step)
    (late : count r.freq ≤ i) :
    315537897600 ≤ (bounds r seed step i).1 := by
  have progress := Int.mul_le_mul_of_nonneg_right (show 1 ≤ step by omega)
    (show 0 ≤ (i : Int) by omega)
  rw [Int.one_mul] at progress
  have dec := decode_day (seed/86400) (by omega) (by omega)
  obtain ⟨y,m,d,eq⟩ : ∃ y m d, civil (seed/86400) = (y,m,d) :=
    ⟨_,_,_,rfl⟩
  rw [eq] at dec
  simp only [supported,valid] at dec
  have week := Periods.week_partition r.wkst (seed/86400)
  have endDay : jan 10000 = 3652059 := by decide
  unfold bounds
  rw [eq]
  cases e : r.freq <;> rw [e] at late <;> simp only [count] at late <;> dsimp only
  · omega
  · omega
  · omega
  · omega
  · omega
  · let n := (y-1)*12 + (m : Int) - 1 + step*i
    have h := jan_mono 10000 (n/12+1) (by unfold n; omega)
    unfold monthStart
    dsimp only
    unfold n at h
    omega
  · have := jan_mono 10000 (y+step*i) (by omega)
    omega

theorem empty (r : Selectors) (seed step : Int) (i : Nat)
    (hs : 0 ≤ seed ∧ seed < 315537897600) (positive : 0 < step)
    (late : count r.freq ≤ i) :
    period r seed step i = [] := by
  apply List.eq_nil_iff_forall_not_mem.mpr
  intro t h
  have a := after r seed step i hs positive late
  have b := (complete_period r seed step i t).mp h
  omega

def nominal (r : Rule) := r.periods.flatMap (select r.positions)

theorem stable (r : Selectors) (base : Rule) (step : Int)
    (hs : 0 ≤ base.seed ∧ base.seed < 315537897600) (positive : 0 < step)
    (n m : Nat) (late : count r.freq ≤ n) (more : n ≤ m) :
    nominal (expand r base step m) = nominal (expand r base step n) := by
  induction more with
  | refl => rfl
  | step le ih =>
    rw [← ih]
    have zero := empty r base.seed step _ hs positive (Nat.le_trans late le)
    have none : select base.positions [] = [] := by
      simp [select,Periods.enumerate]
    simp only [nominal,expand,List.range_succ,List.map_append,List.map_cons,List.map_nil,
      List.flatMap_append,List.flatMap_cons,List.flatMap_nil,zero,none,List.append_nil]

theorem results (r : Selectors) (base : Rule) (step : Int)
    (hs : 0 ≤ base.seed ∧ base.seed < 315537897600) (positive : 0 < step)
    (n m : Nat) (late : count r.freq ≤ n) (more : n ≤ m) :
    evaluate (expand r base step m) = evaluate (expand r base step n) := by
  have eq := stable r base step hs positive n m late more
  have same : groups (expand r base step m) = groups (expand r base step n) := by
    change (nominal (expand r base step m)).map (image base) =
      (nominal (expand r base step n)).map (image base)
    rw [eq]
  have quota : limit (expand r base step m) = limit (expand r base step n) := by
    unfold limit
    rw [same]
    rfl
  rw [evaluate,evaluate,same,quota]
  rfl

/-- No finite continuation of the recurrence can supply a later hit. -/
theorem exhausted_forever (r : Selectors) (base : Rule) (step cursor : Int)
    (hs : 0 ≤ base.seed ∧ base.seed < 315537897600) (positive : 0 < step)
    (n : Nat) (late : count r.freq ≤ n)
    (none : (Query.collect (expand r base step n) (fun t => decide (cursor < t)) 1).head? = Option.none) :
    ∀ m ≥ n, Exhausted (denotes (expand r base step m)) cursor := by
  intro m more
  have h := Query.next (expand r base step n) cursor
  rw [none] at h
  rw [← Denotation.exhausted,results r base step hs positive n m late more]
  exact (Denotation.exhausted _ _).mpr h

end Occura.Horizon
