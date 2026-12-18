import Candidates

namespace Occura.Normalization
open Candidates Denotation

/-- Contract of successful element parsing followed by sorting and
    deduplication. Order of the input and multiplicities are unrestricted. -/
def same {α : Type} (xs ys : List α) := ∀ x, x ∈ xs ↔ x ∈ ys

theorem omitted {α : Type} {xs ys : List α} (h : same xs ys) :
    xs = [] ↔ ys = [] := by
  cases xs <;> cases ys <;> simp_all [same]
  all_goals grind

structure Equivalent (r s : Selectors) : Prop where
  freq : r.freq = s.freq
  wkst : r.wkst = s.wkst
  months : same r.months s.months
  weeks : same r.weeks s.weeks
  yearDays : same r.yearDays s.yearDays
  monthDays : same r.monthDays s.monthDays
  weekdays : same r.weekdays s.weekdays
  hours : same r.hours s.hours
  minutes : same r.minutes s.minutes
  seconds : same r.seconds s.seconds

theorem dates_same {r s : Selectors} (h : Equivalent r s) (seed day : Int) :
    dates r seed day ↔ dates s seed day := by
  unfold dates
  cases Civil.civil day with
  | mk y md =>
    obtain ⟨m,d⟩ := md
    unfold byDay inheritDay
    cases Civil.civil seed with
    | mk sy sd =>
      obtain ⟨sm,sd⟩ := sd
      simp only [signed,h.freq,h.wkst,ne_eq,omitted h.months,omitted h.weeks,
        omitted h.yearDays,omitted h.monthDays,omitted h.weekdays,
        h.months _,h.weeks _,h.yearDays _,h.monthDays _,h.weekdays _]

theorem period_same {r s : Selectors} (h : Equivalent r s) (seed step : Int) (i : Nat) :
    period r seed step i = period s seed step i := by
  classical
  have b : bounds r seed step i = bounds s seed step i := by
    simp only [bounds,h.freq,h.wkst]
  unfold period
  rw [b]
  unfold slots
  apply List.filter_congr
  intro t _
  apply Bool.eq_iff_iff.mpr
  rw [decide_eq_true_eq,decide_eq_true_eq]
  simp only [accepts,dates_same h,h.freq,field,
    omitted h.hours,omitted h.minutes,omitted h.seconds,h.hours _,h.minutes _,h.seconds _]

theorem positions_same {ps qs : List Int} (h : same ps qs) (xs : List Int) :
    select ps xs = select qs xs := by
  unfold select Periods.enumerate
  congr 1
  apply List.filter_congr
  intro i _
  apply Bool.eq_iff_iff.mpr
  simp only [Bool.and_eq_true,Bool.or_eq_true,List.isEmpty_iff,List.any_eq_true,
    omitted h,h _]

theorem evaluation {r s : Selectors} (h : Equivalent r s)
    (base : Rule) (qs : List Int) (hp : same base.positions qs) (step : Int) (n : Nat) :
    evaluate (expand r base step n) =
      evaluate (expand s {base with positions := qs} step n) := by
  have eq : period r base.seed step = period s base.seed step :=
    funext (period_same h base.seed step)
  have pos : select base.positions = select qs := funext (positions_same hp)
  simp only [evaluate,limit,groups,expand,eq,pos]
  rfl

end Occura.Normalization
