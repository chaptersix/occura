import Temporal

/-! Members of a Temporal spec that are written as cron strings. See
docs/temporal.md, section "Cron strings".

* An item of a field selects its progression, and day of week 7 becomes 0
  after the values are selected.
* The ranges that Temporal server 1.33.0 makes from a day-of-week item
  select the same weekdays, except for `1-7`, where Sunday is lost.
* The field form selects the labels of a structured calendar. With
  an exact search for that calendar it can join the members of a spec, and
  `Temporal.next_correct` still gives the least occurrence.
* The seconds of a validated `@every` form a valid interval, and reducing
  the phase modulo the period does not change its set.

Parsing is not modeled. A field is given as its list of items, an item as
its first value, last value and step, and `@every` as two numbers of
nanoseconds. Trimming, names, zone prefixes and comments do not appear.
`serverRanges` is transcribed by hand from the server's `makeRange`. All
numbers are unbounded integers. -/

namespace Occura.TemporalCron
open Occura.Temporal

/-- The item `lo-hi/step`. The parser supplies the end and the step when the
    text omits them. -/
def item (lo hi step : Int) : List Int := (Range.mk lo hi step).values

theorem item_exact (lo hi step v : Int) (order : lo ≤ hi) (pos : 1 ≤ step) :
    v ∈ item lo hi step ↔ lo ≤ v ∧ v ≤ hi ∧ (v - lo) % step = 0 := by
  have last : (Range.mk lo hi step).last = hi := by rw [last_max]; simp only; omega
  have stride : (Range.mk lo hi step).stride = step := by
    unfold Range.stride; simp only; split <;> omega
  unfold item
  rw [values_exact _ (by simp only; omega), last, stride]
  constructor
  · rintro ⟨k, low, rfl, high⟩
    have := Int.mul_nonneg low (show 0 ≤ step by omega)
    refine ⟨by simp only; omega, high, ?_⟩
    simp only
    rw [Int.add_comm, Int.add_sub_cancel, Int.mul_emod_left]
  · rintro ⟨low, high, rem⟩
    have split := Int.emod_add_mul_ediv (v - lo) step
    refine ⟨(v - lo) / step, Int.ediv_nonneg (by omega) (by omega), ?_, high⟩
    rw [Int.mul_comm]
    simp only
    omega

/-- Day of week 7 is Sunday. -/
def fold (v : Int) : Int := if v = 7 then 0 else v

/-- The weekdays that an item selects. -/
def weekdays (lo hi step : Int) : List Int := (item lo hi step).map fold

theorem weekdays_exact (lo hi step d : Int) (low : 0 ≤ lo) (order : lo ≤ hi)
    (high : hi ≤ 7) (pos : 1 ≤ step) :
    d ∈ weekdays lo hi step ↔
      d ≤ 6 ∧ ∃ v ∈ item lo hi step, v = d ∨ (v = 7 ∧ d = 0) := by
  simp only [weekdays, List.mem_map, fold]
  constructor
  · rintro ⟨v, mem, eq⟩
    have := (item_exact lo hi step v order pos).1 mem
    split at eq
    · exact ⟨by omega, v, mem, by omega⟩
    · exact ⟨by omega, v, mem, by omega⟩
  · rintro ⟨small, v, mem, eq⟩
    exact ⟨v, mem, by split <;> omega⟩

theorem weekdays_range (lo hi step d : Int) (low : 0 ≤ lo) (order : lo ≤ hi)
    (high : hi ≤ 7) (pos : 1 ≤ step) (h : d ∈ weekdays lo hi step) :
    0 ≤ d ∧ d ≤ 6 := by
  obtain ⟨small, v, mem, eq⟩ := (weekdays_exact lo hi step d low order high pos).1 h
  have := (item_exact lo hi step v order pos).1 mem
  omega

/-- `1-7` is every day. -/
theorem full_week (d : Int) : d ∈ weekdays 1 7 1 ↔ 0 ≤ d ∧ d ≤ 6 := by
  rw [weekdays_exact 1 7 1 d (by omega) (by omega) (by omega) (by omega)]
  constructor
  · rintro ⟨small, v, mem, eq⟩
    have := (item_exact 1 7 1 v (by omega) (by omega)).1 mem
    omega
  · rintro ⟨low, high⟩
    refine ⟨high, if d = 0 then 7 else d, ?_, by split <;> omega⟩
    rw [item_exact 1 7 1 _ (by omega) (by omega)]
    split <;> omega

/-- The day-of-week branch of `makeRange` in the server's calendar.go. -/
def serverRanges (lo hi step : Int) : List Range :=
  if hi = 7 then
    if (7 - lo) % step = 0 ∧ (1 < step ∨ (step = 1 ∧ 1 < lo)) then
      if lo = 7 then [⟨0, 0, 1⟩] else [⟨0, 0, 1⟩, ⟨lo, 6, step⟩]
    else [⟨lo, 6, step⟩]
  else [⟨lo, hi, step⟩]

/-- For `1-7` the server emits 1 through 6 alone, which leaves out Sunday. -/
theorem server_sunday :
    serverRanges 1 7 1 = [⟨1, 6, 1⟩] ∧ ¬ selects (serverRanges 1 7 1) 0 ∧
      0 ∈ weekdays 1 7 1 := by
  have ranges : serverRanges 1 7 1 = [⟨1, 6, 1⟩] := by simp [serverRanges]
  refine ⟨ranges, ?_, (full_week 0).2 (by omega)⟩
  rw [ranges]
  rintro ⟨r, mem, h⟩
  cases List.mem_singleton.1 mem
  have := (values_bounds ⟨1, 6, 1⟩ (by decide) 0 h).1
  simp at this

theorem server_exact (lo hi step d : Int) (low : 0 ≤ lo) (order : lo ≤ hi)
    (high : hi ≤ 7) (pos : 1 ≤ step) (other : ¬ (lo = 1 ∧ hi = 7 ∧ step = 1)) :
    selects (serverRanges lo hi step) d ↔ d ∈ weekdays lo hi step := by
  have zero : d ∈ item 0 0 1 ↔ d = 0 := by
    rw [item_exact 0 0 1 d (by omega) (by omega)]; omega
  rw [weekdays_exact lo hi step d low order high pos]
  simp only [item_exact lo hi step _ order pos]
  unfold serverRanges
  by_cases seven : hi = 7
  · subst seven
    rw [ite_eq_left rfl]
    by_cases sunday : (7 - lo) % step = 0
    · by_cases last : lo = 7
      · subst last
        rw [ite_eq_left ⟨sunday, by omega⟩, ite_eq_left rfl]
        simp only [selects, List.mem_singleton, exists_eq_left]
        refine zero.trans ⟨fun h => ⟨by omega, 7, by simp, by omega⟩, ?_⟩
        rintro ⟨_, v, _, _⟩
        omega
      · have rest := item_exact lo 6 step d (by omega) pos
        have use7 : (∃ v, (lo ≤ v ∧ v ≤ 7 ∧ (v - lo) % step = 0) ∧
            (v = d ∨ v = 7 ∧ d = 0)) ∧ d ≤ 6 ↔
            d = 0 ∨ (lo ≤ d ∧ d ≤ 6 ∧ (d - lo) % step = 0) := by
          constructor
          · rintro ⟨⟨v, ⟨a, b, c⟩, eq | eq⟩, s⟩
            · subst eq; exact .inr ⟨a, s, c⟩
            · exact .inl eq.2
          · rintro (eq | ⟨a, b, c⟩)
            · exact ⟨⟨7, ⟨by omega, by omega, sunday⟩, .inr ⟨rfl, eq⟩⟩, by omega⟩
            · exact ⟨⟨d, ⟨a, by omega, c⟩, .inl rfl⟩, b⟩
        refine Iff.trans ?_ (and_comm.trans use7).symm
        by_cases emit : 1 < step ∨ (step = 1 ∧ 1 < lo)
        · rw [ite_eq_left ⟨sunday, emit⟩, ite_eq_right last, ← zero, ← rest]
          simp [selects, item]
        · -- Only `0-7` is left. Its range already contains 0.
          have : step = 1 := by omega
          have : lo = 0 := by omega
          subst step lo
          rw [ite_eq_right (fun h => emit h.2), ← rest]
          have : d = 0 → d ∈ item 0 6 1 := fun h => rest.2 (by subst h; decide)
          simpa [selects, item] using this
    · rw [ite_eq_right (fun h => sunday h.1)]
      have : lo ≠ 7 := by rintro rfl; simp at sunday
      have rest := item_exact lo 6 step d (by omega) pos
      simp only [selects, List.mem_singleton, exists_eq_left]
      refine rest.trans ⟨fun ⟨a, b, c⟩ => ⟨b, d, ⟨a, by omega, c⟩, .inl rfl⟩, ?_⟩
      rintro ⟨s, v, ⟨a, b, c⟩, eq | eq⟩
      · subst eq; exact ⟨a, s, c⟩
      · rw [eq.1] at c; exact absurd c sunday
  · rw [ite_eq_right seven]
    simp only [selects, List.mem_singleton, exists_eq_left]
    refine (item_exact lo hi step d order pos).trans
      ⟨fun ⟨a, b, c⟩ => ⟨by omega, d, ⟨a, b, c⟩, .inl rfl⟩, ?_⟩
    rintro ⟨s, v, ⟨a, b, c⟩, eq | eq⟩
    · subst eq; exact ⟨a, b, c⟩
    · omega

/-- `1-7` is the only item that the server reads differently. -/
theorem server_difference (lo hi step : Int) (low : 0 ≤ lo) (order : lo ≤ hi)
    (high : hi ≤ 7) (pos : 1 ≤ step) :
    (∀ d, selects (serverRanges lo hi step) d ↔ d ∈ weekdays lo hi step) ↔
      ¬ (lo = 1 ∧ hi = 7 ∧ step = 1) := by
  constructor
  · rintro same ⟨rfl, rfl, rfl⟩
    exact server_sunday.2.1 ((same 0).2 server_sunday.2.2)
  · exact fun other d => server_exact lo hi step d low order high pos other

/-- The field form, as the items of each field. A year field `*` is the
    empty list, as in a calendar. -/
structure Fields where
  items : Calendar

/-- All seven fields must match. Only the weekday items are folded. -/
def Fields.accepts (c : Fields) (l : Seven Int) : Prop :=
  selects c.items.second l.second ∧ selects c.items.minute l.minute ∧
  selects c.items.hour l.hour ∧ selects c.items.day l.day ∧
  selects c.items.month l.month ∧
  (∃ r ∈ c.items.weekday, l.weekday ∈ r.values.map fold) ∧
  (c.items.year = [] ∨ selects c.items.year l.year)

/-- The structured calendar with one range for each folded weekday. -/
def Fields.calendar (c : Fields) : Calendar :=
  { c.items with weekday := c.items.weekday.flatMap fun r =>
      r.values.map fun v => ⟨fold v, fold v, 1⟩ }

theorem fields_calendar (c : Fields) (l : Seven Int) :
    c.calendar.accepts l ↔ c.accepts l := by
  have single (v : Int) : l.weekday ∈ (Range.mk v v 1).values ↔ l.weekday = v := by
    have := item_exact v v 1 l.weekday (by omega) (by omega)
    exact this.trans ⟨fun h => by omega, fun h => ⟨by omega, by omega, by omega⟩⟩
  have days : selects c.calendar.weekday l.weekday ↔
      ∃ r ∈ c.items.weekday, l.weekday ∈ r.values.map fold := by
    simp only [selects, Fields.calendar, List.mem_flatMap, List.mem_map]
    constructor
    · rintro ⟨_, ⟨r, mem, v, hit, rfl⟩, h⟩
      exact ⟨r, mem, v, hit, ((single _).1 h).symm⟩
    · rintro ⟨r, mem, v, hit, eq⟩
      exact ⟨_, ⟨r, mem, v, hit, rfl⟩, (single _).2 eq.symm⟩
  unfold Seven.accepts Fields.accepts
  rw [days]
  rfl

/-- The instants of a field form's labels below `bound`. -/
def fieldTimes (civil : Int → Seven Int) (resolve : Int → Int → Prop) (c : Fields)
    (bound : Int) : Schedule :=
  Sources.image (fun l => c.accepts (civil l) ∧ l < bound) resolve

theorem fields_times (civil : Int → Seven Int) (resolve : Int → Int → Prop)
    (c : Fields) (bound : Int) :
    fieldTimes civil resolve c bound = times civil resolve c.calendar bound := by
  simp only [fieldTimes, times, fields_calendar]

/-- Nanoseconds in a second. -/
def second : Int := 1000000000

/-- The whole seconds of an `@every` interval and phase in nanoseconds. -/
def everyPeriod (interval : Int) : Int := interval / second
def everyPhase (interval phase : Int) : Int := (phase / second) % everyPeriod interval

theorem every_valid (interval phase : Int) (long : second ≤ interval) :
    1 ≤ everyPeriod interval ∧ 0 ≤ everyPhase interval phase ∧
      everyPhase interval phase < everyPeriod interval := by
  have pos : 1 ≤ everyPeriod interval := by
    unfold everyPeriod second at *
    omega
  exact ⟨pos, Int.emod_nonneg _ (by omega), Int.emod_lt_of_pos _ (by omega)⟩

theorem member_phase (every phase : Int) :
    member every (phase % every) = member every phase := by
  funext u
  have split := Int.emod_add_mul_ediv phase every
  rw [Int.mul_comm] at split
  apply propext
  constructor
  · rintro ⟨n, rfl⟩
    exact ⟨n - phase / every, by rw [Int.sub_mul]; omega⟩
  · rintro ⟨n, rfl⟩
    exact ⟨n + phase / every, by rw [Int.add_mul]; omega⟩

theorem every_member (interval phase : Int) :
    member (everyPeriod interval) (everyPhase interval phase) =
      member (everyPeriod interval) (phase / second) :=
  member_phase _ _

/-- An `@every` member, with the search of its interval. -/
def everyMember (e : Int × Int) : Schedule × Search :=
  (member (everyPeriod e.1) (e.2 / second),
    intervalFirst (everyPeriod e.1) (everyPhase e.1 e.2))

theorem every_exact (e : Int × Int) (long : second ≤ e.1) :
    exact (everyMember e).1 (everyMember e).2 := by
  unfold everyMember
  rw [← every_member]
  exact interval_exact _ _ (every_valid e.1 e.2 long).1

/-- Field forms with a search each, followed by `@every` members. -/
def cronMembers (civil : Int → Seven Int) (resolve : Int → Int → Prop) (bound : Int)
    (fields : List (Fields × Search)) (everys : List (Int × Int)) :
    List (Schedule × Search) :=
  fields.map (fun c => (fieldTimes civil resolve c.1 bound, c.2)) ++ everys.map everyMember

/-- Every cron member has an exact search, given one for the calendar of each
    field form. -/
theorem cron_exact (civil : Int → Seven Int) (resolve : Int → Int → Prop) (bound : Int)
    (fields : List (Fields × Search)) (everys : List (Int × Int))
    (searches : ∀ c ∈ fields, exact (times civil resolve c.1.calendar bound) c.2)
    (long : ∀ e ∈ everys, second ≤ e.1) :
    ∀ m ∈ cronMembers civil resolve bound fields everys, exact m.1 m.2 := by
  intro m mem
  rcases List.mem_append.1 mem with mem | mem
  · obtain ⟨c, at_c, rfl⟩ := List.mem_map.1 mem
    simp only [fields_times]
    exact searches c at_c
  · obtain ⟨e, at_e, rfl⟩ := List.mem_map.1 mem
    exact every_exact e (long e at_e)

/-- `next_correct` for a spec whose calendars and intervals `ms` are followed
    by cron strings. -/
theorem cron_next (civil : Int → Seven Int) (resolve : Int → Int → Prop) (bound : Int)
    (ms : List (Schedule × Search)) (fields : List (Fields × Search))
    (everys : List (Int × Int)) (base : ∀ m ∈ ms, exact m.1 m.2)
    (searches : ∀ c ∈ fields, exact (times civil resolve c.1.calendar bound) c.2)
    (long : ∀ e ∈ everys, second ≤ e.1)
    (lower upper : Int) (exclusions : List Schedule) (excluded : Int → Bool)
    (exc : ∀ t, excluded t = true ↔ ∃ x ∈ exclusions, x t) (after : Int) (fuel : Nat) :
    let all := ms ++ cronMembers civil resolve bound fields everys
    let s : Spec := ⟨lower, upper, all.map (·.1), exclusions⟩
    (∀ t, s.first (all.map (·.2)) excluded (after + 1) (upper + 1) fuel = some (some t) →
      IsNext s.occ after t) ∧
    (s.first (all.map (·.2)) excluded (after + 1) (upper + 1) fuel = some none →
      Exhausted s.occ after) := by
  intro all s
  refine next_correct s all excluded rfl (fun m mem => ?_) exc after fuel
  rcases List.mem_append.1 mem with mem | mem
  · exact base m mem
  · exact cron_exact civil resolve bound fields everys searches long m mem

end Occura.TemporalCron
