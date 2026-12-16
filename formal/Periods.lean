import Std

namespace Occura.Periods

/-- Monday is day 0. Division must round down even for the first partial week. -/
def start (wk day : Int) := day - (day - wk) % 7

theorem week_partition (wk day : Int) :
    start wk day ≤ day ∧ day < start wk day + 7 ∧
    (start wk day - wk) % 7 = 0 := by
  unfold start
  omega

theorem week_unique (wk day s : Int) (aligned : (s-wk)%7 = 0)
    (inWeek : s ≤ day ∧ day < s+7) : s = start wk day := by
  unfold start
  omega

/-- The week containing January 4 meets the four-day criterion. -/
theorem first_week (wk jan : Int) :
    let w := start wk (jan+3)
    jan-3 ≤ w ∧ w ≤ jan+3 ∧ w+7 ≥ jan+4 ∧ w-7 < jan-3 := by
  unfold start
  omega

/-- Position is one-based from either end. The reference definition
    counts strictly earlier and later elements separately. -/
def selects (p before after : Int) : Prop :=
  p = before+1 ∨ p = -(after+1)

def index (p size : Int) := if p > 0 then p-1 else size+p

theorem rank_iff (p i size : Int) (hi : 0 ≤ i ∧ i < size) :
    index p size = i ↔ selects p i (size-1-i) := by
  unfold index selects
  split <;> omega

theorem in_bounds (p n : Int) (hn : 0 ≤ n) :
    (0 ≤ index p n ∧ index p n < n) ↔ (p ≠ 0 ∧ -n ≤ p ∧ p ≤ n) := by
  unfold index
  split <;> omega

/-- Row-major indexing of a Cartesian product of dates and clock slots.
    Reapply the same lemma to hours, minutes and seconds. -/
theorem unrank (n width : Nat) (hw : 0 < width) :
    n / width * width + n % width = n ∧ n % width < width := by
  exact ⟨Nat.div_add_mod' n width, Nat.mod_lt n hw⟩

theorem rank_unique (i j k l w : Nat) (hj : j < w) (hl : l < w)
    (h : i*w + j = k*w + l) : i = k ∧ j = l := by
  have eq : i = k := by
    have hij := congrArg (· / w) h
    rw [Nat.add_comm (i*w), Nat.add_comm (k*w), Nat.mul_comm i, Nat.mul_comm k,
        Nat.add_mul_div_left _ _ (by omega), Nat.add_mul_div_left _ _ (by omega),
        Nat.div_eq_of_lt hj, Nat.div_eq_of_lt hl] at hij
    omega
  subst k
  exact ⟨rfl, Nat.add_left_cancel h⟩

end Occura.Periods
