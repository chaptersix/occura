import Candidates

namespace Occura.RuleShape
open Candidates

/-- Presence after syntax, list grammar, and part uniqueness checks.
    Numeric BYDAY implies a nonempty weekday list. -/
structure Shape where
  freq : Frequency
  count : Bool
  hasUntil : Bool
  months : Bool
  monthDays : Bool
  yearDays : Bool
  weeks : Bool
  weekdays : Bool
  ordinal : Bool
  hours : Bool
  minutes : Bool
  seconds : Bool
  positions : Bool

def anyBy (s : Shape) :=
  s.months || s.monthDays || s.yearDays || s.weeks || s.weekdays ||
    s.hours || s.minutes || s.seconds

/-- RFC 5545 §3.3.10, pp. 38–44. The positive applicability table is
    independent of the order chosen for diagnostics. -/
def allowed (s : Shape) : Prop :=
  (s.count → ¬ s.hasUntil) ∧
  (s.monthDays → s.freq ≠ .weekly) ∧
  (s.ordinal → s.freq = .monthly ∨ (s.freq = .yearly ∧ ¬ s.weeks)) ∧
  (s.weeks → s.freq = .yearly) ∧
  (s.yearDays → s.freq = .secondly ∨ s.freq = .minutely ∨
    s.freq = .hourly ∨ s.freq = .yearly) ∧
  (s.positions → anyBy s)

inductive Reason where
  | bounds | weeklyDay | ordinalDay | weekNumber | yearDay | lonePosition
  deriving DecidableEq

def diagnose (s : Shape) : Option Reason :=
  if s.hasUntil && s.count then some .bounds
  else if s.freq == .weekly && s.monthDays then some .weeklyDay
  else if (!(s.freq == .monthly || s.freq == .yearly) || s.weeks) && s.ordinal then some .ordinalDay
  else if s.freq != .yearly && s.weeks then some .weekNumber
  else if (s.freq == .daily || s.freq == .weekly || s.freq == .monthly) && s.yearDays then some .yearDay
  else if s.positions && !anyBy s then some .lonePosition
  else none

theorem acceptance (s : Shape) : diagnose s = none ↔ allowed s := by
  cases h : s.freq <;> simp [diagnose,allowed,h] <;> grind

def ofSelectors (r : Selectors) (count hasUntil : Bool) (ps : List Int) : Shape :=
  ⟨r.freq,count,hasUntil,!r.months.isEmpty,!r.monthDays.isEmpty,!r.yearDays.isEmpty,
    !r.weeks.isEmpty,!r.weekdays.isEmpty,r.weekdays.any (fun p => p.1.isSome),
    !r.hours.isEmpty,!r.minutes.isEmpty,!r.seconds.isEmpty,!ps.isEmpty⟩

theorem ordinal_present (r : Selectors) (count hasUntil : Bool) (ps : List Int) :
    let s := ofSelectors r count hasUntil ps
    s.ordinal = true ↔ ∃ n d, (some n,d) ∈ r.weekdays := by
  simp [ofSelectors,List.any_eq_true,Option.isSome_iff_exists]
  grind

theorem plain (r : Selectors) (count hasUntil : Bool) (ps : List Int) :
    anyBy (ofSelectors r count hasUntil ps) = false ↔
      r.months = [] ∧ r.monthDays = [] ∧ r.yearDays = [] ∧ r.weeks = [] ∧
      r.weekdays = [] ∧ r.hours = [] ∧ r.minutes = [] ∧ r.seconds = [] := by
  simp [ofSelectors,anyBy,and_assoc]

inductive Basis where
  | utc | zoned | floating | date
  deriving DecidableEq

inductive Ending where
  | utc (t : Int) | floating (t : Int) | date (t : Int)

inductive BindError where
  | mismatch | subdaily | noDateSelector
  deriving DecidableEq

def erase (s : Shape) := { s with hours := false, minutes := false, seconds := false }

/-- RFC 5545 §3.3.10, and a local time on a DATE start, whose date counts.
    A bound before the start is valid and leaves no candidate. -/
def compatible (b : Basis) : Option Ending → Prop
  | none => True
  | some (.utc _) => b = .zoned ∨ b = .utc
  | some (.floating _) => b = .floating ∨ b = .date
  | some (.date _) => b = .date

def checkEnd (b : Basis) (e : Option Ending) : Option BindError :=
  match b,e with
  | _,none | .zoned,some (.utc _) | .utc,some (.utc _) | .floating,some (.floating _)
  | .date,some (.floating _) | .date,some (.date _) => none
  | _,_ => some .mismatch

theorem end_acceptance (b : Basis) (e : Option Ending) :
    checkEnd b e = none ↔ compatible b e := by
  cases e with
  | none => cases b <;> simp [checkEnd,compatible]
  | some e => cases e <;> cases b <;> simp [checkEnd,compatible]

def binding (s : Shape) (b : Basis) (e : Option Ending) : Option BindError :=
  (checkEnd b e).orElse fun _ =>
    if b ≠ .date then none
    else if s.freq = .secondly ∨ s.freq = .minutely ∨ s.freq = .hourly then some .subdaily
    else if s.positions && !anyBy (erase s) then some .noDateSelector
    else none

theorem bind_acceptance (s : Shape) (b : Basis) (e : Option Ending) :
    binding s b e = none ↔ compatible b e ∧
      (b = .date → (s.freq = .daily ∨ s.freq = .weekly ∨ s.freq = .monthly ∨
        s.freq = .yearly) ∧ (s.positions → anyBy (erase s))) := by
  rw [← end_acceptance]
  unfold binding
  cases checkEnd b e with
  | some _ => simp [Option.orElse]
  | none => cases h : s.freq <;> simp [Option.orElse] <;> grind

theorem preserves_allowed (s : Shape) (b : Basis) (e : Option Ending)
    (ha : allowed s) (hb : binding s b e = none) :
    allowed (if b = .date then erase s else s) := by
  split
  · rename_i hd
    exact ⟨ha.1,ha.2.1,ha.2.2.1,ha.2.2.2.1,ha.2.2.2.2.1,
      ((bind_acceptance s b e).mp hb |>.2 hd).2⟩
  · exact ha

theorem erase_selectors (r : Selectors) (count hasUntil : Bool) (ps : List Int) :
    ofSelectors {r with hours := [], minutes := [], seconds := []} count hasUntil ps =
      erase (ofSelectors r count hasUntil ps) := by rfl

end Occura.RuleShape
