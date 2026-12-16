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


/-- Reference enumeration from already ordered, distinct candidate slots.
    Positions are evaluated before any window or exclusion filter. -/
def enumerate (n : Nat) (ps : List Int) (lo hi : Nat) (excluded : Nat → Bool) :=
  (List.range n).filter fun (i : Nat) =>
    (ps.isEmpty || ps.any fun p => index p n == (i : Int)) &&
    decide (lo ≤ i ∧ i < hi) && !excluded i

theorem sound_complete (n : Nat) (ps : List Int) (lo hi i : Nat) (e : Nat → Bool) :
    i ∈ enumerate n ps lo hi e ↔
      i < n ∧ (ps = [] ∨ ∃ p ∈ ps, selects p i ((n : Int)-1-i)) ∧
      lo ≤ i ∧ i < hi ∧ e i = false := by
  simp only [enumerate, List.mem_filter, List.mem_range, Bool.and_eq_true,
    Bool.or_eq_true, List.isEmpty_iff, List.any_eq_true, beq_iff_eq,
    decide_eq_true_eq, Bool.not_eq_true']
  by_cases h : i < n
  · have eq : ∀ p, index p n = i ↔ selects p i ((n : Int)-1-i) :=
      fun p => rank_iff p i n (by omega)
    simp only [eq, and_assoc]
  · simp [h]

theorem strict (n : Nat) (ps : List Int) (lo hi : Nat) (e : Nat → Bool) :
    (enumerate n ps lo hi e).Pairwise (· < ·) := by
  exact List.pairwise_lt_range.filter _

/-- A civil bound is tested before projection. A fixed offset can be
    translated to UTC, but a later offset need not give the same test. -/
theorem fixed_offset (localTime bound offset : Int) :
    localTime ≤ bound ↔ localTime-offset ≤ bound-offset := by omega

theorem changing_offset :
    ∃ x y a b : Int, x < y ∧ y-b < x-a := by
  exact ⟨0, 1, 0, 2, by decide⟩

/-- For any week start and either Gregorian year length, consecutive
    first weeks are exactly 52 or 53 weeks apart. -/
theorem week_count (wk jan days : Int) (h : days = 365 ∨ days = 366) :
    let span := start wk (jan+days+3) - start wk (jan+3)
    span = 52*7 ∨ span = 53*7 := by
  unfold start
  omega

/-- Lexicographic order of a flattened date × clock product. -/
theorem rank_order (i j k l w : Nat) (hj : j < w) (hl : l < w) :
    i*w+j < k*w+l ↔ (i < k ∨ (i = k ∧ j < l)) := by
  have step : ∀ a b : Nat, a < b → a*w + w ≤ b*w := by
    intro a b hab
    rw [← Nat.succ_mul]
    exact Nat.mul_le_mul_right w hab
  rcases Nat.lt_trichotomy i k with h|h|h
  · have := step i k h
    omega
  · subst k
    omega
  · have := step k i h
    omega

end Occura.Periods
