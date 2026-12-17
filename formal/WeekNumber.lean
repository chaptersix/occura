import Civil
import Periods

namespace Occura.WeekNumber
open Series Periods

def first (wk y : Int) := start wk (jan y + 3)

/-- A week belongs to the civil year containing its fourth day. -/
def owns (wk y day : Int) :=
  jan y ≤ start wk day + 3 ∧ start wk day + 3 < jan (y+1)

theorem boundary (wk day yearStart : Int) :
    start wk (yearStart + 3) ≤ start wk day ↔ yearStart ≤ start wk day + 3 := by
  have a := week_partition wk day
  have b := week_partition wk (yearStart+3)
  omega

theorem partition (wk y day : Int) :
    owns wk y day ↔ first wk y ≤ start wk day ∧ start wk day < first wk (y+1) := by
  unfold owns first
  have h := boundary wk day (jan (y+1))
  rw [boundary]
  omega

def owner (wk y day : Int) :=
  if start wk day < first wk y then y-1
  else if first wk (y+1) ≤ start wk day then y+1
  else y

theorem correct_year (wk y day : Int) (lo : jan y ≤ day) (hi : day < jan (y+1)) :
    owns wk (owner wk y day) day := by
  have a := boundary wk day (jan y)
  have b := boundary wk day (jan (y+1))
  have c := week_partition wk day
  have p := year_length (y-1)
  rw [Int.sub_add_cancel] at p
  have q := year_length (y+1)
  unfold owner first owns
  split
  · rw [Int.sub_add_cancel]; omega
  · split <;> omega

theorem unique_year (wk y z day : Int) (a : owns wk y day) (b : owns wk z day) :
    y = z := by
  unfold owns at *
  by_cases lt : y < z
  · have := Civil.jan_mono (y+1) z (by omega); omega
  by_cases gt : z < y
  · have := Civil.jan_mono (z+1) y (by omega); omega
  omega

/-- Count whole weeks before and after this one, inside its week-year. -/
def matchesNumber (wk y day p : Int) : Prop :=
  let w := start wk day
  p = (w - first wk y) / 7 + 1 ∨ p = (w - first wk (y+1)) / 7

theorem signed_rank (wk y day p : Int) (h : owns wk y day) :
    let i := (start wk day - first wk y) / 7
    let n := (first wk (y+1) - first wk y) / 7
    (n = 52 ∨ n = 53) ∧ 0 ≤ i ∧ i < n ∧
      (matchesNumber wk y day p ↔ index p n = i) := by
  have span := week_count wk (jan y) (jan (y+1)-jan y) (by
    rw [year_length]; split <;> omega)
  rw [show jan y + (jan (y+1)-jan y) = jan (y+1) by omega] at span
  have b := (partition wk y day).mp h
  have a := week_partition wk day
  have c := week_partition wk (jan y+3)
  have e := week_partition wk (jan (y+1)+3)
  unfold first at b
  unfold matchesNumber first index
  dsimp only
  split <;> omega

/-- A signed BYWEEKNO matches exactly when the date belongs to a week
    at that position in the unique year containing its fourth day. -/
theorem exact (wk y p : Int) (m d : Nat) (valid : Civil.valid y m d) :
    let day := Civil.ordinal y m d
    matchesNumber wk (owner wk y day) day p ↔
      ∃ z, owns wk z day ∧
        index p ((first wk (z+1) - first wk z) / 7) = (start wk day - first wk z) / 7 := by
  intro day
  have b := Civil.date_bounds valid
  have h := correct_year wk y day b.1 b.2
  rw [(signed_rank wk _ day p h).2.2.2]
  constructor
  · exact fun e => ⟨_,h,e⟩
  · rintro ⟨z,hz,e⟩
    rw [unique_year wk z _ day hz h] at e
    exact e


/-- Count fourth weekdays from the two ends of their civil year.
    Independent of the January 4 boundaries and signed week indices. -/
def counts (y fourth : Int) :=
  (1 + (fourth - jan y) / 7, -1 - (jan (y+1) - 1 - fourth) / 7)

theorem fourth_unique (wk day f : Int) :
    f = start wk day + 3 ↔ day - 3 ≤ f ∧ f ≤ day + 3 ∧ (f - (wk+3)) % 7 = 0 := by
  have := week_partition wk day
  omega

theorem fourth_counts (wk y day : Int) (h : owns wk y day) :
    let w := start wk day
    counts y (w+3) = ((w - first wk y) / 7 + 1, (w - first wk (y+1)) / 7) ∧
    (w - first wk y) % 7 = 0 ∧ (w - first wk (y+1)) % 7 = 0 ∧
    1 ≤ (w - first wk y) / 7 + 1 ∧ (w - first wk y) / 7 + 1 ≤ 53 ∧
    -53 ≤ (w - first wk (y+1)) / 7 ∧ (w - first wk (y+1)) / 7 ≤ -1 := by
  have a := week_partition wk day
  have b := week_partition wk (jan y+3)
  have c := week_partition wk (jan (y+1)+3)
  have len := year_length y
  unfold owns at h
  dsimp only [counts,first]
  refine ⟨Prod.ext ?_ ?_,?_⟩ <;> (try dsimp only) <;> omega

theorem by_fourth (wk y day p : Int) (lo : jan y ≤ day) (hi : day < jan (y+1)) :
    matchesNumber wk (owner wk y day) day p ↔
      ∃ f z, (day - 3 ≤ f ∧ f ≤ day + 3 ∧ (f - (wk+3)) % 7 = 0) ∧
        (jan z ≤ f ∧ f < jan (z+1)) ∧
        (p = (counts z f).1 ∨ p = (counts z f).2) := by
  have h := correct_year wk y day lo hi
  constructor
  · intro hp
    refine ⟨_,_,(fourth_unique wk day _).mp rfl,h,?_⟩
    rw [(fourth_counts wk _ day h).1]
    exact hp
  · rintro ⟨f,z,hf,hz,hp⟩
    rw [(fourth_unique wk day f).mpr hf] at hz hp
    rw [unique_year wk _ z day h hz]
    rw [(fourth_counts wk z day hz).1] at hp
    exact hp

end Occura.WeekNumber
