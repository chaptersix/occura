import Candidates

namespace Occura.DateSelection
open Candidates Civil Series

/-- Enumerate other dates at distances one through n from the candidate.
    The sign selects the earlier or later side of the original period. -/
def count (day sign : Int) : Nat → Nat
  | 0 => 0
  | n+1 => count day sign n +
      if weekday (day + sign * ((n : Int)+1)) = weekday day then 1 else 0

theorem count_weekdays (day sign : Int) (side : sign = -1 ∨ sign = 1) (n : Nat) :
    count day sign n = n / 7 := by
  induction n with
  | zero => rfl
  | succ n ih =>
    rw [count,ih]
    unfold weekday
    rcases side with rfl|rfl <;> split <;> omega

theorem ordinal (day left right p : Int) (l : 0 ≤ left) (r : 0 ≤ right) :
    Periods.selects p (left / 7) (right / 7) ↔
    Periods.selects p (count day (-1) left.toNat) (count day 1 right.toNat) := by
  rw [count_weekdays _ _ (by simp), count_weekdays _ _ (by simp)]
  unfold Periods.selects
  omega

/-- Rust stores a missing ordinal as zero. Explicit zero ordinals are
    rejected before constructing the selector table. -/
def keys (r : Selectors) :=
  r.weekdays.map (fun e => (e.1.getD 0,e.2))

def validKeys (r : Selectors) := ∀ w, (some 0,w) ∉ r.weekdays

theorem unnumbered (r : Selectors) (ok : validKeys r) (w : Int) :
    (0,w) ∈ keys r ↔ (none,w) ∈ r.weekdays := by
  simp only [keys,List.mem_map]
  constructor
  · rintro ⟨⟨_|p,u⟩,h,e⟩
    · simp at e
      exact e ▸ h
    · simp at e
      obtain ⟨rfl,rfl⟩ := e
      exact False.elim (ok _ h)
  · exact fun h => ⟨(none,w),h,rfl⟩

theorem numbered (r : Selectors) (p w : Int) (nz : p ≠ 0) :
    (p,w) ∈ keys r ↔ (some p,w) ∈ r.weekdays := by
  simp only [keys,List.mem_map]
  constructor
  · rintro ⟨⟨_|q,u⟩,h,e⟩
    · simp at e
      exact False.elim (nz e.1.symm)
    · simp at e
      obtain ⟨rfl,rfl⟩ := e
      exact h
  · exact fun h => ⟨(some p,w),h,rfl⟩

def probes (r : Selectors) (w l u : Int) :=
  (0,w) ∈ keys r ∨ (l/7+1,w) ∈ keys r ∨ (-(u/7+1),w) ∈ keys r

theorem lookup (r : Selectors) (ok : validKeys r) (w l u : Int) (hl : 0 ≤ l) (hu : 0 ≤ u) :
    probes r w l u ↔ (none,w) ∈ r.weekdays ∨
      ∃ p, (some p,w) ∈ r.weekdays ∧ Periods.selects p (l/7) (u/7) := by
  rw [probes, unnumbered r ok, numbered _ _ _ (by omega), numbered _ _ _ (by omega)]
  simp only [Periods.selects,and_or_left,exists_or,exists_eq_right]

def defaults (r : Selectors) (seed day : Int) (m d : Nat) :=
  let (_,sm,sd) := civil seed
  if r.freq = Frequency.weekly ∨ (r.freq = Frequency.yearly ∧ r.weeks ≠ [] ∧
      r.monthDays = [] ∧ r.yearDays = []) then weekday seed = weekday day
  else if (r.freq = Frequency.monthly ∨ r.freq = Frequency.yearly) ∧
      r.monthDays = [] ∧ r.yearDays = [] ∧ r.weeks = [] then
    sd = d ∧ (r.freq = Frequency.monthly ∨ r.months ≠ [] ∨ sm = m)
  else True

theorem inherited (r : Selectors) (seed day : Int) (m d : Nat) :
    defaults r seed day m d ↔ inheritDay r seed day m d := by
  unfold defaults inheritDay
  cases civil seed with
  | mk y date =>
    obtain ⟨sm,sd⟩ := date
    cases r.freq <;> simp [eq_comm]
    all_goals
      by_cases a : r.monthDays = [] <;> by_cases b : r.yearDays = [] <;>
        by_cases c : r.weeks = [] <;> simp_all

def dayTest (r : Selectors) (seed day y : Int) (m d : Nat) :=
  if r.weekdays = [] then defaults r seed day m d
  else if r.freq = Frequency.yearly ∧ r.months = [] then
    probes r (weekday day) (day - jan y) (jan (y+1)-1-day)
  else probes r (weekday day) (d-1 : Int) ((length y m : Int)-d)

theorem day_equiv (r : Selectors) (ok : validKeys r) (seed day y : Int) (m d : Nat)
    (v : valid y m d) (e : Civil.ordinal y m d = day) :
    dayTest r seed day y m d ↔ byDay r seed day y m d := by
  have bounds := date_bounds v
  unfold valid at v
  unfold dayTest byDay
  dsimp only
  split
  · exact inherited _ _ _ _ _
  split <;> exact lookup _ ok _ _ _ (by omega) (by omega)

def pair (xs : List Int) (a b : Int) := xs = [] ∨ a ∈ xs ∨ b ∈ xs

theorem signed_pair (xs : List Int) (a b : Int) :
    pair xs (a+1) (-(b+1)) ↔ signed xs a b := by
  simp only [pair,signed,Periods.selects,and_or_left,exists_or,exists_eq_right]

def test (r : Selectors) (seed day : Int) :=
  let (y,m,d) := civil day
  let z := WeekNumber.owner r.wkst y day
  let w := Periods.start r.wkst day
  (r.months = [] ∨ m ∈ r.months) ∧
  pair r.yearDays (day - jan y + 1) (day - jan (y+1)) ∧
  pair r.weeks ((w - WeekNumber.first r.wkst z) / 7 + 1)
    ((w - WeekNumber.first r.wkst (z+1)) / 7) ∧
  pair r.monthDays d ((d : Int) - length y m - 1) ∧
  dayTest r seed day y m d

theorem composition (r : Selectors) (ok : validKeys r) (seed day : Int)
    (lo : 0 ≤ day) (hi : day < 3652059) :
    test r seed day ↔ dates r seed day := by
  have h := decode_day day lo hi
  unfold test dates
  cases e : civil day with
  | mk y date =>
    obtain ⟨m,d⟩ := date
    rw [e] at h
    simp only at *
    rw [day_equiv r ok _ _ _ _ _ h.1.2.2 h.2, ← signed_pair, ← signed_pair]
    rw [show -(jan (y+1)-1-day+1) = day - jan (y+1) by omega,
        show (d : Int)-1+1 = d by omega,
        show -((length y m : Int)-d+1) = (d : Int) - length y m - 1 by omega]
    simp only [WeekNumber.matchesNumber,and_or_left,exists_or,exists_eq_right,pair]
    exact and_congr_right fun _ => and_left_comm

/-- Contract for the yearly predicate harness. Zero encodes an omitted
    year day or an unnumbered weekday in the validated representation. -/
def yearlyHit (day y : Int) (m d : Nat) (localMonth : Bool) (p n w : Int) :=
  let offset := day - jan y
  let width := jan (y+1) - jan y
  let left := if localMonth then (d : Int) - 1 else offset
  let right := if localMonth then (length y m : Int) - d else width - 1 - offset
  (p = 0 ∨ p = offset + 1 ∨ p = offset - width) ∧
    (n = 0 ∨ n = left / 7 + 1 ∨ n = -(right / 7 + 1)) ∧ w = weekday day

theorem yearly_contract (r : Selectors) (seed day y : Int) (m d : Nat)
    (label : civil day = (y,m,d)) (lo : 0 ≤ day) (hi : day < 3652059)
    (localMonth : Bool) (p n w : Int)
    (freq : r.freq = .yearly) (months : r.months = if localMonth then [m] else [])
    (years : r.yearDays = if p = 0 then [] else [p])
    (weeks : r.weeks = []) (monthDays : r.monthDays = [])
    (weekdays : r.weekdays = [(if n = 0 then none else some n,w)]) :
    yearlyHit day y m d localMonth p n w ↔ dates r seed day := by
  have ok : validKeys r := by
    intro u
    by_cases hz : n = 0 <;> simp [weekdays,hz,eq_comm]
  rw [← composition r ok seed day lo hi]
  have offset : day - jan y - (jan (y+1) - jan y) = day - jan (y+1) := by omega
  have right : jan (y+1) - jan y - 1 - (day - jan y) = jan (y+1) - 1 - day := by omega
  have key : keys r = [(n,w)] := by
    by_cases hz : n = 0 <;> simp [keys,weekdays,hz]
  cases localMonth <;> by_cases hp : p = 0 <;>
    simp [yearlyHit,test,dayTest,probes,pair,label,offset,right,freq,months,years,weeks,
      monthDays,weekdays,key,hp,eq_comm] <;> grind

end Occura.DateSelection
