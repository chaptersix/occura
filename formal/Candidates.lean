import WeekNumber
import Denotation

namespace Occura.Candidates
open Series Civil

inductive Frequency where
  | secondly | minutely | hourly | daily | weekly | monthly | yearly
  deriving DecidableEq

/-- Validated lists. An empty list means the selector was omitted.
    Weekdays use Monday = 0 and an absent ordinal means every occurrence. -/
structure Selectors where
  freq : Frequency
  wkst : Int
  months : List Nat
  weeks : List Int
  yearDays : List Int
  monthDays : List Int
  weekdays : List (Option Int × Int)
  hours : List Int
  minutes : List Int
  seconds : List Int

def signed (ps : List Int) (beforeCount afterCount : Int) : Prop :=
  ps = [] ∨ ∃ p ∈ ps, Periods.selects p beforeCount afterCount

/-- Defaults inherited from DTSTART when no BYDAY was specified. -/
def inheritDay (r : Selectors) (seed day : Int) (m d : Nat) : Prop :=
  let (_,sm,sd) := civil seed
  match r.freq with
  | .weekly => weekday day = weekday seed
  | .monthly | .yearly =>
    if r.freq = .yearly ∧ r.weeks ≠ [] ∧ r.monthDays = [] ∧ r.yearDays = [] then
      weekday day = weekday seed
    else
      r.monthDays ≠ [] ∨ r.yearDays ≠ [] ∨ r.weeks ≠ [] ∨
        (d = sd ∧ (r.freq = .monthly ∨ r.months ≠ [] ∨ m = sm))
  | _ => True

/-- Ordinals count same weekdays within the original month or year,
    independently of other filters. -/
def byDay (r : Selectors) (seed day y : Int) (m d : Nat) : Prop :=
  let annual := r.freq = .yearly ∧ r.months = []
  let left := if annual then day - jan y else (d : Int) - 1
  let right := if annual then jan (y+1) - 1 - day else (length y m : Int) - d
  if r.weekdays = [] then inheritDay r seed day m d
  else (none,weekday day) ∈ r.weekdays ∨
    ∃ p, (some p,weekday day) ∈ r.weekdays ∧ Periods.selects p (left / 7) (right / 7)

def dates (r : Selectors) (seed day : Int) : Prop :=
  let (y,m,d) := civil day
  (r.months = [] ∨ m ∈ r.months) ∧
  (r.weeks = [] ∨ ∃ p ∈ r.weeks,
    WeekNumber.matchesNumber r.wkst (WeekNumber.owner r.wkst y day) day p) ∧
  signed r.yearDays (day - jan y) (jan (y+1) - 1 - day) ∧
  signed r.monthDays ((d : Int) - 1) ((length y m : Int) - d) ∧
  byDay r seed day y m d

/-- Within a complete frequency period, subunits expand from DTSTART.
    At the period granularity or above they only constrain membership. -/
def field (values : List Int) (expand : Bool) (seed x : Int) : Prop :=
  if values = [] then expand = false ∨ x = seed else x ∈ values

def accepts (r : Selectors) (seed t : Int) : Prop :=
  dates r (seed / 86400) (t / 86400) ∧
  field r.hours (r.freq != .secondly && r.freq != .minutely && r.freq != .hourly)
    (seed / 3600 % 24) (t / 3600 % 24) ∧
  field r.minutes (r.freq != .secondly && r.freq != .minutely)
    (seed / 60 % 60) (t / 60 % 60) ∧
  field r.seconds (r.freq != .secondly) (seed % 60) (t % 60)

/-- Mathematical enumeration over all civil seconds. No product indexing,
    period seeking or query clipping is assumed. -/
noncomputable def slots (r : Selectors) (seed lo hi : Int) : List Int := by
  classical
  exact ((List.range (hi-lo).toNat).map (fun i : Nat => lo + (i : Int))).filter
    (fun t => decide (0 ≤ t ∧ t < 315537897600 ∧ accepts r seed t))

theorem membership (r : Selectors) (seed lo hi t : Int) :
    t ∈ slots r seed lo hi ↔
    lo ≤ t ∧ t < hi ∧ 0 ≤ t ∧ t < 315537897600 ∧ accepts r seed t := by
  classical
  simp only [slots,List.mem_filter,List.mem_map,List.mem_range,decide_eq_true_eq]
  constructor
  · rintro ⟨⟨i,h,e⟩,a⟩
    exact ⟨by omega,by omega,a⟩
  · rintro ⟨h,k,a⟩
    exact ⟨⟨(t-lo).toNat,by omega,by omega⟩,a⟩

theorem strict (r : Selectors) (seed lo hi : Int) :
    (slots r seed lo hi).Pairwise (· < ·) := by
  unfold slots
  apply List.Pairwise.filter
  rw [List.pairwise_map]
  exact List.pairwise_lt_range.imp (by intro i j h; omega)

/-- Absolute month zero starts January of year one. -/
def monthStart (n : Int) : Int :=
  let y := n / 12 + 1
  (jan y + before y ((n % 12).toNat + 1)) * 86400

/-- The interval counts whole frequency periods. The first period may
    begin before the supported era when WKST is not Monday. -/
def bounds (r : Selectors) (seed step : Int) (i : Nat) : Int × Int :=
  let (y,m,_) := civil (seed / 86400)
  let k := step * (i : Int)
  let fixed := fun width : Int =>
    let a := (seed / width + k) * width
    (a,a+width)
  match r.freq with
  | .secondly => fixed 1
  | .minutely => fixed 60
  | .hourly => fixed 3600
  | .daily => fixed 86400
  | .weekly =>
    let a := (Periods.start r.wkst (seed / 86400) + 7*k) * 86400
    (a,a+604800)
  | .monthly =>
    let a := (y-1)*12 + m - 1 + k
    (monthStart a,monthStart (a+1))
  | .yearly => (jan (y+k)*86400,jan (y+k+1)*86400)

noncomputable def period (r : Selectors) (seed step : Int) (i : Nat) :=
  let b := bounds r seed step i
  slots r seed b.1 b.2

/-- Supply the rule model with a finite prefix of complete periods.
    Completeness for a particular query requires a sufficient horizon. -/
noncomputable def expand (r : Selectors) (base : Denotation.Rule) (step : Int) (n : Nat) :=
  {base with periods := (List.range n).map (period r base.seed step)}

theorem complete_period (r : Selectors) (seed step : Int) (i : Nat) (t : Int) :
    let b := bounds r seed step i
    t ∈ period r seed step i ↔
      b.1 ≤ t ∧ t < b.2 ∧ 0 ≤ t ∧ t < 315537897600 ∧ accepts r seed t :=
  membership _ _ _ _ _

theorem positioned (r : Selectors) (base : Denotation.Rule) (step : Int) (n : Nat) (t : Int) :
    t ∈ (expand r base step n).periods.flatMap (Denotation.select base.positions) ↔
      ∃ i < n, ∃ j : Nat, let xs := period r base.seed step i
        xs[j]? = some t ∧ (base.positions = [] ∨
          ∃ p ∈ base.positions, Periods.selects p j ((xs.length : Int)-1-j)) := by
  simp [expand,List.mem_flatMap,Denotation.selected]
  constructor
  · rintro ⟨_,⟨i,hi,rfl⟩,h⟩
    exact ⟨i,hi,h⟩
  · rintro ⟨i,hi,h⟩
    exact ⟨_,⟨i,hi,rfl⟩,h⟩

theorem valid_date (r : Selectors) (seed step : Int) (i : Nat) (t : Int)
    (h : t ∈ period r seed step i) :
    let (y,m,d) := civil (t / 86400)
    supported y m d ∧ ordinal y m d = t / 86400 := by
  have b := (complete_period r seed step i t).mp h
  exact decode_day _ (by omega) (by omega)

end Occura.Candidates
