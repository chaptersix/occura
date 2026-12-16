import Std

namespace Occura.Series

/-- Days before January 1, with January 1 of year 1 numbered zero (Monday). -/
def jan (y : Int) : Int :=
  let n := y - 1
  365*n + n/4 - n/100 + n/400

def weekday (d : Int) := d % 7

theorem cycle (y : Int) : jan (y+400) = jan y + 146097 := by
  simp only [jan]
  omega

theorem weekday_cycle (d : Int) : weekday (d+146097) = weekday d := by
  unfold weekday
  omega

theorem year_length (y : Int) : jan (y+1) - jan y =
    if 400 ∣ y ∨ (4 ∣ y ∧ ¬100 ∣ y) then 366 else 365 := by
  simp only [jan]
  split <;> omega

/-- Each surviving nominal candidate contributes a nonempty group of instants.
    Order here is candidate order, before instant union and deduplication. -/
def bounded (groups : List (List Int)) (bound : Int) (count : Nat) :=
  ((groups.map (fun g => g.filter (· ≤ bound))).filter (fun g => !g.isEmpty)).take count

theorem bounded_count (gs : List (List Int)) (u : Int) (n : Nat) :
    (bounded gs u n).length ≤ n := by
  simp [bounded]
  omega

theorem bounded_until {gs : List (List Int)} {u : Int} {n : Nat} {t : Int}
    (h : t ∈ (bounded gs u n).flatten) : t ≤ u := by
  obtain ⟨g, hg, ht⟩ := List.mem_flatten.mp h
  have h' := List.mem_of_mem_take hg
  obtain ⟨_, _, rfl⟩ := List.mem_map.mp (List.mem_filter.mp h').1
  exact of_decide_eq_true (List.mem_filter.mp ht).2

theorem skip (gs : List (List Int)) (u : Int) (n : Nat) :
    bounded ([] :: gs) u n = bounded gs u n := by simp [bounded]

/-- A closed form for the first strict successor on an unfiltered grid. -/
theorem seek (a b k : Int) (step : 0 < k) :
    let n := (b-a)/k + 1
    b < a+n*k ∧ ∀ m : Int, b < a+m*k → n ≤ m := by
  intro n
  constructor
  · have h := Int.emod_add_mul_ediv (b-a) k
    have h' := Int.emod_lt_of_pos (b-a) step
    dsimp [n]
    rw [Int.add_mul, Int.one_mul, Int.mul_comm ((b-a)/k)]
    omega
  · intro m hm
    exact (Int.ediv_lt_iff_lt_mul step).mpr (by omega)

/-- Two possible offsets around an isolated transition yield ordered hits. -/
theorem overlap_order (l a b t : Int) (old : l-a < t) (new : t ≤ l-b) :
    l-a < l-b := by omega

theorem shift_gap (l a b : Int) : l + (b-a) - b = l-a := by omega

/-- A counted stream consumes one slot per nonempty group, even when
    all of its hits are rejected by the observer. -/
def scan (keep : Int → Bool) : List (List Int) → Nat → List Int
  | [], _ => []
  | [] :: rest, n => scan keep rest n
  | (_ :: _) :: _, 0 => []
  | (t :: ts) :: rest, n+1 => ((t :: ts).filter keep) ++ scan keep rest n

theorem scan_exact (keep : Int → Bool) (gs : List (List Int)) (n : Nat) :
    scan keep gs n =
      (((gs.filter (fun g => !g.isEmpty)).take n).flatten.filter keep) := by
  induction gs generalizing n with
  | nil => simp [scan]
  | cons g gs ih =>
    cases g with
    | nil => simp [scan, ih]
    | cons t ts =>
      cases n <;> simp [scan, ih, List.filter_cons, List.filter_append, -List.filter_flatten] <;>
        split <;> simp_all

theorem bounded_observation (keep : Int → Bool) (gs : List (List Int)) (n : Nat) (u : Int) :
    scan keep (gs.map (fun g => g.filter (· ≤ u))) n =
    (bounded gs u n).flatten.filter keep := by
  rw [scan_exact]
  rfl

/-- Filtering out a group before counting changes the answer on reordered hits. -/
theorem clipping_counterexample :
    scan (· < 2) [[2], [1]] 1 = [] ∧
    scan (· < 2) [[2].filter (· < 2), [1].filter (· < 2)] 1 = [1] := by decide

end Occura.Series
