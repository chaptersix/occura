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

end Occura.RuleShape
