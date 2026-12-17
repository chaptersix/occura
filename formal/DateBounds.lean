import Civil

namespace Occura.DateBounds
open Civil Series

/-- Each unit pays for one midpoint evaluation. A singleton interval
    requires no midpoint. Rust divides the positive sum toward zero. -/
def years (day : Int) : Nat → Int → Int → Option Int
  | 0, lo, hi => if hi - lo > 1 then none else some lo
  | fuel+1, lo, hi =>
    if hi - lo > 1 then
      let mid := (lo + hi).tdiv 2
      if jan mid ≤ day then years day fuel mid hi else years day fuel lo mid
    else some lo

theorem years_exact (day : Int) (fuel : Nat) (lo hi : Int)
    (pos : 1 ≤ lo) (ord : lo < hi) (size : hi - lo ≤ 2^fuel) :
    years day fuel lo hi = some (locate day lo hi) := by
  induction fuel generalizing lo hi with
  | zero =>
    simp only [Int.pow_zero] at size
    rw [years, locate, ite_eq_right (by omega), ite_eq_right (by omega)]
  | succ n ih =>
    rw [Int.pow_succ] at size
    rw [years, locate]
    split
    · dsimp only
      rw [Int.tdiv_eq_ediv_of_nonneg (by omega)]
      split <;> apply ih <;> omega
    · rfl

/-- One unit pays for one month-length lookup. The residual is one-based,
    as in Rust. Attempting to read an invalid month fails explicitly. -/
def months (y : Int) : Nat → Nat → Nat → Option (Nat × Nat)
  | 0, _, _ => none
  | fuel+1, m, d =>
    if 1 ≤ m ∧ m ≤ 12 then
      if d ≤ length y m then some (m,d)
      else months y fuel (m+1) (d - length y m)
    else none

theorem months_exact (y : Int) (fuel m r : Nat) (start : 1 ≤ m)
    (room : 13 ≤ m + fuel) (inside : before y m + r < before y 13) :
    months y fuel m (r+1) = some (consume y m r) := by
  induction fuel generalizing m r with
  | zero =>
    have := monotone y (show 13 ≤ m by omega)
    omega
  | succ n ih =>
    have last : m ≤ 12 := by
      by_cases h : m ≤ 12
      · exact h
      have := monotone y (show 13 ≤ m by omega)
      omega
    rw [months, ite_eq_left ⟨start,last⟩, consume]
    by_cases h : r + 1 ≤ length y m
    · rw [ite_eq_left h, ite_eq_right (by omega)]
    · rw [ite_eq_right h, ite_eq_left (by omega),
        show r + 1 - length y m = r - length y m + 1 by omega]
      exact ih _ _ (by omega) (by omega) (by rw [before]; omega)

def bounded (day : Int) : Option (Int × Nat × Nat) := do
  let y ← years day 14 1 10000
  let md ← months y 12 1 (day - jan y + 1).toNat
  return (y,md)

theorem bounded_exact (day : Int) (lo : 0 ≤ day) (hi : day < 3652059) :
    bounded day = some (civil day) := by
  let y := locate day 1 10000
  have b := bracket day 1 10000 lo hi
  change 1 ≤ y ∧ y < 10000 ∧ jan y ≤ day ∧ day < jan (y+1) at b
  have ht := total y
  have h1 : before y 1 = 0 := rfl
  unfold bounded
  rw [years_exact day 14 1 10000 (by decide) (by decide) (by decide)]
  change (months y 12 1 (day - jan y + 1).toNat >>= fun md => some (y,md)) = _
  rw [show (day - jan y + 1).toNat = (day - jan y).toNat + 1 by omega,
    months_exact y 12 1 _ (by decide) (by decide) (by omega)]
  rfl

end Occura.DateBounds
