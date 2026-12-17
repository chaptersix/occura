import Series

namespace Occura.January

/-- For a positive divisor and a nonpositive year, truncation toward zero
    on y is one greater than floor division on y-1. -/
theorem shift (y : Int) (hy : y ≤ 0) (k : Int) (hk : k = 4 ∨ k = 100 ∨ k = 400) :
    y.tdiv k = (y - 1) / k + 1 := by
  have eq : y.tdiv k = -((-y) / k) := by
    rw [← Int.tdiv_eq_ediv_of_nonneg (show 0 ≤ -y by omega), Int.neg_tdiv, Int.neg_neg]
  rw [eq]
  rcases hk with rfl | rfl | rfl <;> omega

/-- The three floor-division adjustments contribute 1 - 1 + 1 = 1. -/
def index (y : Int) :=
  let n := y - 1
  let k := if 0 < y then n else y
  let adjust := if 0 < y then 0 else 1
  365 * n + k.tdiv 4 - k.tdiv 100 + k.tdiv 400 - adjust

theorem exact_index (y : Int) : index y = Series.jan y := by
  simp only [index, Series.jan]
  split
  · simp only [Int.tdiv_eq_ediv_of_nonneg (show 0 ≤ y - 1 by omega), Int.sub_zero]
  · have h : y ≤ 0 := by omega
    rw [shift y h 4 (by decide), shift y h 100 (by decide), shift y h 400 (by decide)]
    omega

def fits (x : Int) := -2^63 ≤ x ∧ x < 2^63

/-- i64 bounds for the intermediate results, including i32::MIN - 1
    after widening. All divisors are positive non-unit constants. -/
theorem safe (year : Int32) :
    let y := year.toInt
    let n := y - 1
    let k := if 0 < y then n else y
    let a := 365 * n
    let b := a + k.tdiv 4
    let c := b - k.tdiv 100
    let d := c + k.tdiv 400
    fits n ∧ fits k ∧ fits a ∧ fits b ∧ fits c ∧ fits d ∧ fits (index y) := by
  have lo := year.le_toInt
  have hi := year.toInt_lt
  simp only [fits, index]
  split
  · simp only [Int.tdiv_eq_ediv_of_nonneg (show 0 ≤ year.toInt - 1 by omega)]
    omega
  · have h : year.toInt ≤ 0 := by omega
    rw [shift _ h 4 (by decide), shift _ h 100 (by decide), shift _ h 400 (by decide)]
    omega

end Occura.January
