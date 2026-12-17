import Civil

namespace Occura.MonthSum
open Civil Series

/-- One fuel unit per preceding month. The terminating comparison does
    not need fuel. The accumulator is zero before January. -/
def scan (y : Int) (target : Nat) : Nat → Nat → Nat → Option Nat
  | 0, i, acc => if i < target then none else some acc
  | fuel+1, i, acc =>
    if i < target then scan y target fuel (i+1) (acc + length y i) else some acc

theorem exactFuel (y : Int) (target fuel i : Nat) (hi : i ≤ target) :
    scan y target fuel i (before y i) =
      if target - i ≤ fuel then some (before y target) else none := by
  induction fuel generalizing i with
  | zero =>
    rw [scan]
    split
    · rw [ite_eq_right (by omega)]
    · have : i = target := by omega
      subst i
      simp
  | succ fuel ih =>
    rw [scan]
    split
    · rw [← before, ih (i+1) (by omega)]
      split <;> split <;> first | rfl | omega
    · have : i = target := by omega
      subst i
      simp

theorem bounded (y : Int) (i : Nat) (hi : i ≤ 13) : before y i ≤ 366 := by
  have a := monotone y hi
  have b := total y
  have c := year_length y
  split at c <;> omega

theorem ordinalSum {y : Int} {m d : Nat} (h : supported y m d) :
    scan y m 11 1 0 = some (before y m) ∧
    (scan y m 11 1 0).map (fun n => jan y + n + d - 1) = some (ordinal y m d) := by
  have run := exactFuel y m 11 1 h.2.2.1
  rw [ite_eq_left (show m - 1 ≤ 11 by have := h.2.2.2.1; omega)] at run
  change scan y m 11 1 0 = _ at run
  exact ⟨run,by rw [run]; rfl⟩

end Occura.MonthSum
