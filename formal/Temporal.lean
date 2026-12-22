import CronCycle
import Sources

/-! Nominal times of a Temporal schedule spec. See docs/temporal.md.

* The Euclidean remainder that the evaluator computes for an interval is
  the distance to its least member at or after an instant.
* A range selects exactly its arithmetic progression, starting with its
  first value, and a validated range selects only values of its field.
* Searching the inclusions inside the clipped window, and retrying after
  each excluded instant, returns exactly the least occurrence. It reports
  none only when the window holds none.

Instants and labels are whole seconds. The map from labels to field values
and the resolution relation are parameters. Bounded machine arithmetic is
not modeled. -/

namespace Occura.Temporal
open Occura.CronCycle (minOpt least oracle loop diff)

/-- The instants `n * every + phase` for every integer `n`. -/
def member (every phase : Int) : Schedule :=
  fun u => ∃ n : Int, u = n * every + phase

/-- `Interval::wait`. `Int.emod` is `rem_euclid` for a positive period. -/
def wait (every phase t : Int) : Int := (phase - t) % every

theorem member_mod (e p u : Int) : member e p u ↔ (u - p) % e = 0 := by
  constructor
  · rintro ⟨n, rfl⟩
    rw [Int.add_sub_cancel, Int.mul_emod_left]
  · intro h
    have split := Int.emod_add_mul_ediv (u - p) e
    exact ⟨(u - p) / e, by rw [Int.mul_comm]; omega⟩

theorem wait_range (e p t : Int) (pos : 1 ≤ e) : 0 ≤ wait e p t ∧ wait e p t < e :=
  ⟨Int.emod_nonneg _ (by omega), Int.emod_lt_of_pos _ (by omega)⟩

theorem wait_member (e p t : Int) : member e p (t + wait e p t) := by
  have split := Int.emod_add_mul_ediv (p - t) e
  refine ⟨-((p - t) / e), ?_⟩
  rw [Int.neg_mul, Int.mul_comm]
  unfold wait
  omega

/-- No member lies in `[t, t + wait)`. -/
theorem wait_gap (e p t u : Int) (pos : 1 ≤ e) (lo : t ≤ u)
    (hi : u < t + wait e p t) : ¬ member e p u := by
  rintro ⟨n, at_u⟩
  obtain ⟨m, at_wait⟩ := wait_member e p t
  have range := wait_range e p t pos
  have later : n < m := Int.lt_of_mul_lt_mul_right (a := e) (by omega) (by omega)
  have apart := Int.mul_le_mul_of_nonneg_right (show n + 1 ≤ m from later) (show 0 ≤ e by omega)
  rw [Int.add_mul, Int.one_mul] at apart
  omega

theorem wait_least (e p t u : Int) (pos : 1 ≤ e) (lo : t ≤ u) (h : member e p u) :
    t + wait e p t ≤ u :=
  Int.le_of_not_gt fun hi => wait_gap e p t u pos lo hi h

/-- `Interval::matches`. -/
theorem wait_zero (e p t : Int) (pos : 1 ≤ e) : wait e p t = 0 ↔ member e p t := by
  constructor
  · intro h
    simpa [h] using wait_member e p t
  · intro h
    have := wait_least e p t t pos (Int.le_refl t) h
    have := wait_range e p t pos
    omega

/-- A range as supplied. `stop` is the protobuf field `end`. -/
structure Range where
  start : Int
  stop : Int
  step : Int

def Range.last (r : Range) : Int := if r.stop < r.start then r.start else r.stop
def Range.stride (r : Range) : Int := if r.step = 0 then 1 else r.step

/-- The list that stepping from `start` through `last` visits. -/
def Range.values (r : Range) : List Int :=
  (List.range (((r.last - r.start) / r.stride).toNat + 1)).map
    fun k : Nat => r.start + k * r.stride

theorem last_max (r : Range) : r.last = max r.start r.stop := by
  unfold Range.last
  split <;> omega

theorem values_exact (r : Range) (step : 0 ≤ r.step) (v : Int) :
    v ∈ r.values ↔ ∃ k : Int, 0 ≤ k ∧ v = r.start + k * r.stride ∧ v ≤ r.last := by
  have pos : 0 < r.stride := by unfold Range.stride; split <;> omega
  have span : 0 ≤ r.last - r.start := by rw [last_max]; omega
  have count := Int.ediv_nonneg span (Int.le_of_lt pos)
  simp only [Range.values, List.mem_map, List.mem_range]
  constructor
  · rintro ⟨k, bound, rfl⟩
    have := (Int.le_ediv_iff_mul_le (a := (k : Int)) (b := r.last - r.start) pos).1 (by omega)
    exact ⟨k, by omega, rfl, by omega⟩
  · rintro ⟨k, low, rfl, high⟩
    have := (Int.le_ediv_iff_mul_le (a := k) (b := r.last - r.start) pos).2 (by omega)
    exact ⟨k.toNat, by omega, by rw [Int.toNat_of_nonneg low]⟩

theorem start_selected (r : Range) : r.start ∈ r.values :=
  List.mem_map.2 ⟨0, by simp, by simp⟩

theorem values_bounds (r : Range) (step : 0 ≤ r.step) (v : Int) (h : v ∈ r.values) :
    r.start ≤ v ∧ v ≤ max r.start r.stop := by
  obtain ⟨k, low, eq, high⟩ := (values_exact r step v).1 h
  have pos : 0 ≤ r.stride := by unfold Range.stride; split <;> omega
  have := Int.mul_nonneg low pos
  rw [last_max] at high
  omega

/-- The checks of `Range::values` for a field with values `lo` through `hi`. -/
def Range.valid (r : Range) (lo hi : Int) : Prop :=
  lo ≤ r.start ∧ r.start ≤ hi ∧ (r.stop = 0 ∨ r.start ≤ r.stop ∧ r.stop ≤ hi) ∧ 0 ≤ r.step

theorem valid_within (r : Range) (lo hi : Int) (low : 0 ≤ lo) (ok : r.valid lo hi)
    (v : Int) (h : v ∈ r.values) : lo ≤ v ∧ v ≤ hi := by
  obtain ⟨a, b, c, step⟩ := ok
  have := values_bounds r step v h
  omega

/-- A field selects the values of any of its ranges. -/
def selects (rs : List Range) (v : Int) : Prop := ∃ r ∈ rs, v ∈ r.values

/-- `Calendar::never` tests the selected values. The document speaks of the
    list of ranges. Both are empty together, whatever the ranges. -/
theorem selects_none (rs : List Range) : (∀ v, ¬ selects rs v) ↔ rs = [] := by
  constructor
  · intro h
    cases rs with
    | nil => rfl
    | cons r rs => exact False.elim (h r.start ⟨r, by simp, start_selected r⟩)
  · rintro rfl v ⟨r, mem, _⟩
    simp at mem

/-- One value of type `α` for each calendar field. -/
structure Seven (α : Type) where
  second : α
  minute : α
  hour : α
  day : α
  month : α
  weekday : α
  year : α

abbrev Calendar := Seven (List Range)

def Seven.accepts (c : Calendar) (l : Seven Int) : Prop :=
  selects c.second l.second ∧ selects c.minute l.minute ∧ selects c.hour l.hour ∧
  selects c.day l.day ∧ selects c.month l.month ∧ selects c.weekday l.weekday ∧
  (c.year = [] ∨ selects c.year l.year)

/-- Some field other than the year is empty. -/
def Seven.never (c : Calendar) : Prop :=
  c.second = [] ∨ c.minute = [] ∨ c.hour = [] ∨ c.day = [] ∨ c.month = [] ∨ c.weekday = []

theorem never_accepts (c : Calendar) (h : c.never) (l : Seven Int) : ¬ c.accepts l := by
  rintro ⟨a, b, d, e, f, g, _⟩
  rcases h with h | h | h | h | h | h
  · exact (selects_none _).2 h _ a
  · exact (selects_none _).2 h _ b
  · exact (selects_none _).2 h _ d
  · exact (selects_none _).2 h _ e
  · exact (selects_none _).2 h _ f
  · exact (selects_none _).2 h _ g

/-- The instants of a calendar's labels below `bound`. Inclusions and
    exclusions differ only in the bound. -/
def times (civil : Int → Seven Int) (resolve : Int → Int → Prop) (c : Calendar)
    (bound : Int) : Schedule :=
  Sources.image (fun l => c.accepts (civil l) ∧ l < bound) resolve

/-- A half-open window search. -/
abbrev Search := Int → Int → Option Int

/-- The search returns the least element of the window, or none if the
    window has no element. -/
def exact (s : Schedule) (f : Search) : Prop :=
  ∀ lo hi, (∀ t, f lo hi = some t → between s lo hi t ∧ ∀ u, between s lo hi u → t ≤ u) ∧
    (f lo hi = none → ∀ u, ¬ between s lo hi u)

/-- Skipping a calendar with an empty field is an exact search. -/
theorem never_exact (civil : Int → Seven Int) (resolve : Int → Int → Prop) (c : Calendar)
    (bound : Int) (h : c.never) : exact (times civil resolve c bound) (fun _ _ => none) := by
  refine fun lo hi => ⟨fun t r => (by cases r), ?_⟩
  rintro _ u ⟨_, _, l, ⟨ok, _⟩, _⟩
  exact never_accepts c h _ ok

/-- `Interval::first_in`. -/
def intervalFirst (every phase : Int) : Search := fun lo hi =>
  if lo + wait every phase lo < hi then some (lo + wait every phase lo) else none

theorem interval_exact (e p : Int) (pos : 1 ≤ e) :
    exact (member e p) (intervalFirst e p) := by
  intro lo hi
  have range := wait_range e p lo pos
  unfold intervalFirst
  split
  · rename_i inside
    refine ⟨fun t r => ?_, fun r => by cases r⟩
    cases r
    exact ⟨⟨by omega, inside, wait_member e p lo⟩,
      fun u h => wait_least e p lo u pos h.1 h.2.2⟩
  · rename_i outside
    refine ⟨fun t r => (by cases r), fun _ u h => ?_⟩
    have := wait_least e p lo u pos h.1 h.2.2
    have := h.2.1
    omega

theorem exact_oracle (s : Schedule) (f : Search) (h : exact s f) (hi : Int) :
    oracle (fun u => u < hi ∧ s u) (fun a => f (a + 1) hi) := by
  intro a
  obtain ⟨found, empty⟩ := h (a + 1) hi
  constructor
  · intro t r
    obtain ⟨⟨low, high, hit⟩, first⟩ := found t r
    exact ⟨⟨high, hit⟩, by omega, fun u hu later => first u ⟨by omega, hu.1, hu.2⟩⟩
  · intro r u hu
    exact Int.le_of_not_gt fun later => empty r u ⟨by omega, hu.1, hu.2⟩

/-- `SpecPlan::first_included`: keep the least hit over the members. -/
def firstIncluded (fs : List Search) : Search := fun lo hi =>
  fs.foldl (fun best f => minOpt best (f lo hi)) none

theorem fold_oracle (hi : Int) (ms : List (Schedule × Search))
    (h : ∀ m ∈ ms, exact m.1 m.2) (A : Schedule) (best : Int → Option Int)
    (first : oracle A best) :
    oracle (fun u => A u ∨ (u < hi ∧ Sources.union (ms.map (·.1)) u))
      (fun a => (ms.map (·.2)).foldl (fun b f => minOpt b (f (a + 1) hi)) (best a)) := by
  induction ms generalizing A best with
  | nil => simpa [Sources.union] using first
  | cons m ms ih =>
    have step := CronCycle.union A _ best _ first
      (exact_oracle m.1 m.2 (h m (by simp)) hi)
    have rest := ih (fun q mem => h q (by simp [mem])) _ _ step
    have same : (fun u => A u ∨ (u < hi ∧ Sources.union ((m :: ms).map (·.1)) u)) =
        fun u => (A u ∨ (u < hi ∧ m.1 u)) ∨ (u < hi ∧ Sources.union (ms.map (·.1)) u) := by
      funext u
      simp [Sources.union, and_or_left, or_assoc]
    rw [same]
    exact rest

theorem included_oracle (hi : Int) (ms : List (Schedule × Search))
    (h : ∀ m ∈ ms, exact m.1 m.2) :
    oracle (fun u => u < hi ∧ Sources.union (ms.map (·.1)) u)
      (fun a => firstIncluded (ms.map (·.2)) (a + 1) hi) := by
  have none : oracle (fun _ => False) (fun _ => none) :=
    fun _ => ⟨fun _ r => (by cases r), fun _ _ no => no.elim⟩
  simpa [firstIncluded] using fold_oracle hi ms h _ _ none

/-- Calendars and intervals are both inclusions. Both bounds are inclusive. -/
structure Spec where
  lower : Int
  upper : Int
  inclusions : List Schedule
  exclusions : List Schedule

def Spec.occ (s : Spec) : Schedule := fun t =>
  s.lower ≤ t ∧ t ≤ s.upper ∧ (∃ m ∈ s.inclusions, m t) ∧ ¬ ∃ x ∈ s.exclusions, x t

/-- `Next::KnownEmpty`. -/
theorem no_inclusions (s : Spec) (h : s.inclusions = []) (t : Int) : ¬ s.occ t := by
  rintro ⟨_, _, ⟨m, mem, _⟩, _⟩
  simp [h] at mem

/-- Clipping a window to the domain leaves the union minus the exclusions. -/
theorem occ_window (s : Spec) (a b t : Int) :
    between s.occ a b t ↔
      between (combine (Sources.union s.inclusions) (Sources.union s.exclusions))
        (max a s.lower) (min b (s.upper + 1)) t := by
  unfold between combine Spec.occ Sources.union
  constructor
  · rintro ⟨h1, h2, h3, h4, inc, exc⟩
    exact ⟨by omega, by omega, inc, exc⟩
  · rintro ⟨h1, h2, inc, exc⟩
    exact ⟨by omega, by omega, by omega, by omega, inc, exc⟩

/-- `SpecPlan::first`. The loop cursor is the instant before the remaining
    window. `none` means that `fuel` ran out and `some none` that the
    window has no occurrence. -/
def Spec.first (s : Spec) (fs : List Search) (excluded : Int → Bool) (a b : Int)
    (fuel : Nat) : Option (Option Int) :=
  loop (fun c => firstIncluded fs (c + 1) (min b (s.upper + 1))) excluded fuel
    (max a s.lower - 1)

theorem first_found (s : Spec) (ms : List (Schedule × Search)) (excluded : Int → Bool)
    (inc : s.inclusions = ms.map (·.1)) (searches : ∀ m ∈ ms, exact m.1 m.2)
    (exc : ∀ t, excluded t = true ↔ ∃ x ∈ s.exclusions, x t) (a b : Int) (fuel : Nat)
    (t : Int) (run : s.first (ms.map (·.2)) excluded a b fuel = some (some t)) :
    between s.occ a b t ∧ ∀ u, between s.occ a b u → t ≤ u := by
  obtain ⟨⟨⟨high, hit⟩, kept⟩, later, first⟩ :=
    CronCycle.loop_found _ _ excluded (included_oracle _ ms searches) _ _ _ run
  constructor
  · refine (occ_window s a b t).2 ⟨by omega, high, inc ▸ hit, fun x => ?_⟩
    rw [(exc t).2 x] at kept
    cases kept
  · intro u hu
    obtain ⟨low, high, hit, keep⟩ := (occ_window s a b u).1 hu
    exact first u ⟨⟨high, inc ▸ hit⟩, Bool.eq_false_iff.2 fun x => keep ((exc u).1 x)⟩
      (by omega)

theorem first_none (s : Spec) (ms : List (Schedule × Search)) (excluded : Int → Bool)
    (inc : s.inclusions = ms.map (·.1)) (searches : ∀ m ∈ ms, exact m.1 m.2)
    (exc : ∀ t, excluded t = true ↔ ∃ x ∈ s.exclusions, x t) (a b : Int) (fuel : Nat)
    (run : s.first (ms.map (·.2)) excluded a b fuel = some none) (u : Int) :
    ¬ between s.occ a b u := by
  intro hu
  obtain ⟨low, high, hit, keep⟩ := (occ_window s a b u).1 hu
  have := CronCycle.loop_none _ _ excluded (included_oracle _ ms searches) _ _ run u
    ⟨⟨high, inc ▸ hit⟩, Bool.eq_false_iff.2 fun x => keep ((exc u).1 x)⟩
  omega

/-- `SpecPlan::next` searches from the second after its cursor to the end of
    the domain. -/
theorem next_correct (s : Spec) (ms : List (Schedule × Search)) (excluded : Int → Bool)
    (inc : s.inclusions = ms.map (·.1)) (searches : ∀ m ∈ ms, exact m.1 m.2)
    (exc : ∀ t, excluded t = true ↔ ∃ x ∈ s.exclusions, x t) (after : Int) (fuel : Nat) :
    (∀ t, s.first (ms.map (·.2)) excluded (after + 1) (s.upper + 1) fuel = some (some t) →
      IsNext s.occ after t) ∧
    (s.first (ms.map (·.2)) excluded (after + 1) (s.upper + 1) fuel = some none →
      Exhausted s.occ after) := by
  constructor
  · intro t run
    obtain ⟨⟨low, _, hit⟩, first⟩ :=
      first_found s ms excluded inc searches exc _ _ fuel t run
    refine ⟨by omega, hit, fun u later hu => first u ⟨by omega, ?_, hu⟩⟩
    have := hu.2.1
    omega
  · intro run u later hu
    have := hu.2.1
    exact first_none s ms excluded inc searches exc _ _ fuel run u ⟨by omega, by omega, hu⟩

end Occura.Temporal
