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

/-- The same fourteen years as the Rust ordinal harness, ordered by
    January weekday within common and leap years. -/
def samples : List Int := [1,2,3,9,10,11,6,24,8,20,4,16,28,12]

def sameCalendar (y z : Int) :=
  Gregorian.leapTest y = Gregorian.leapTest z ∧ weekday (jan y) = weekday (jan z)

theorem representatives (y : Int) : ∃ z ∈ samples, sameCalendar y z := by
  have cover : ∀ leap : Bool, ∀ w : Fin 7, ∃ z ∈ samples,
      Gregorian.leapTest z = leap ∧ weekday (jan z) = (w.val : Int) := by decide
  let w : Fin 7 := ⟨(weekday (jan y)).toNat,by unfold weekday; omega⟩
  obtain ⟨z,hz,leap,day⟩ := cover (Gregorian.leapTest y) w
  have hw : (w.val : Int) = weekday (jan y) := Int.toNat_of_nonneg (by unfold weekday; omega)
  exact ⟨z,hz,leap.symm,(day.trans hw).symm⟩

theorem same_lengths (y z : Int) (same : sameCalendar y z) (m : Nat) :
    length y m = length z m ∧ before y m = before z m := by
  have len (k : Nat) : length y k = length z k := by simp only [length,same.1]
  refine ⟨len m,?_⟩
  induction m with
  | zero => rfl
  | succ m ih => rw [before,before,ih,len]

theorem same_offsets (y z : Int) (same : sameCalendar y z) (m d : Nat) :
    let a := Civil.ordinal y m d
    let b := Civil.ordinal z m d
    a - jan y = b - jan z ∧ jan (y+1) - a = jan (z+1) - b ∧ weekday a = weekday b := by
  have h := same.2
  have endY := total y
  have endZ := total z
  have := (same_lengths y z same 13).2
  have := (same_lengths y z same m).2
  unfold Civil.ordinal weekday at *
  dsimp only
  omega

/-- Yearly date filters with explicit BYDAY have no anchor defaults.
    Exclude BYWEEKNO because its week-year may depend on adjacent years. -/
theorem yearly_reduction (r : Selectors) (freq : r.freq = .yearly)
    (weeks : r.weeks = []) (explicit : r.weekdays ≠ [])
    (y : Int) (m d : Nat) (validY : supported y m d) :
    ∃ z ∈ samples, supported z m d ∧ ∀ seed other,
      (dates r seed (Civil.ordinal y m d) ↔ dates r other (Civil.ordinal z m d)) := by
  obtain ⟨z,hz,same⟩ := representatives y
  have range : ∀ t ∈ samples, 1 ≤ t ∧ t ≤ 9999 := by decide
  have len := (same_lengths y z same m).1
  have validZ : supported z m d := by
    refine ⟨(range _ hz).1,(range _ hz).2,?_⟩
    simpa only [valid,len] using validY.2.2
  refine ⟨z,hz,validZ,?_⟩
  intro seed other
  obtain ⟨left,right,wd⟩ := same_offsets y z same m d
  have back : jan (y+1)-1-Civil.ordinal y m d = jan (z+1)-1-Civil.ordinal z m d := by omega
  simp only [dates,(encode_date validY).2.2,(encode_date validZ).2.2,weeks,true_or,true_and,
    byDay,explicit,ite_false,freq,left,back,wd,len]

/-- The fourth day of a boundary week may lie in the adjacent year. -/
def sameWindow (y z : Int) :=
  sameCalendar y z ∧ Gregorian.leapTest (y-1) = Gregorian.leapTest (z-1) ∧
    Gregorian.leapTest (y+1) = Gregorian.leapTest (z+1)

theorem window_cover (y : Int) : ∃ z, 1 ≤ z ∧ z ≤ 28 ∧ sameWindow y z := by
  have cover : ∀ w : Fin 7, ∀ k : Fin 4, ∃ i : Fin 28,
      let z := (i.val : Int) + 1
      weekday (jan z) = w.val ∧
      Gregorian.leapTest (z-1) = (k.val == 1) ∧
      Gregorian.leapTest z = (k.val == 2) ∧
      Gregorian.leapTest (z+1) = (k.val == 3) := by decide
  let w : Fin 7 := ⟨(weekday (jan y)).toNat,by unfold weekday; omega⟩
  have hw : (w.val : Int) = weekday (jan y) := Int.toNat_of_nonneg (by unfold weekday; omega)
  have pattern : ∃ k : Fin 4, Gregorian.leapTest (y-1) = (k.val == 1) ∧
      Gregorian.leapTest y = (k.val == 2) ∧ Gregorian.leapTest (y+1) = (k.val == 3) := by
    by_cases a : Gregorian.leapTest (y-1) = true
    · refine ⟨1,?_⟩
      simp [Bool.eq_false_iff, Gregorian.leapTest_correct, Gregorian.leap] at a ⊢
      omega
    by_cases b : Gregorian.leapTest y = true
    · refine ⟨2,?_⟩
      simp [Bool.eq_false_iff, Gregorian.leapTest_correct, Gregorian.leap] at a b ⊢
      omega
    by_cases c : Gregorian.leapTest (y+1) = true
    · exact ⟨3,by simp [a,b,c]; decide⟩
    · exact ⟨0,by simp [a,b,c]⟩
  obtain ⟨k,p,q,s⟩ := pattern
  obtain ⟨i,h,u,v,t⟩ := cover w k
  exact ⟨i.val+1,by omega,by omega,⟨q.trans v.symm,(h.trans hw).symm⟩,
    p.trans u.symm,s.trans t.symm⟩

theorem width_eq (y z : Int) (h : Gregorian.leapTest y = Gregorian.leapTest z) :
    jan (y+1) - jan y = jan (z+1) - jan z := by
  have iff : Gregorian.leap y ↔ Gregorian.leap z := by
    rw [← Gregorian.leapTest_correct,← Gregorian.leapTest_correct,h]
  unfold Gregorian.leap at iff
  simp only [year_length,iff]

theorem week_transfer (y z a b wk p : Int) (same : sameWindow y z)
    (offset : a - jan y = b - jan z) :
    WeekNumber.matchesNumber wk (WeekNumber.owner wk y a) a p ↔
    WeekNumber.matchesNumber wk (WeekNumber.owner wk z b) b p := by
  have prev := width_eq _ _ same.2.1
  rw [Int.sub_add_cancel,Int.sub_add_cancel] at prev
  have curr := width_eq _ _ same.1.1
  have next := width_eq _ _ same.2.2
  have wd := same.1.2
  unfold weekday at wd
  have shift (x t : Int) (h : x - t = jan y - jan z) :
      Periods.start wk x - Periods.start wk t = jan y - jan z := by
    unfold Periods.start
    omega
  have w := shift a b (by omega)
  have first := shift (jan y + 3) (jan z + 3) (by omega)
  have last := shift (jan (y+1) + 3) (jan (z+1) + 3) (by omega)
  have earlier := shift (jan (y-1) + 3) (jan (z-1) + 3) (by omega)
  have later := shift (jan (y+1+1) + 3) (jan (z+1+1) + 3) (by omega)
  unfold WeekNumber.owner WeekNumber.matchesNumber WeekNumber.first
  dsimp only
  all_goals (repeat' split) <;> (try simp only [Int.sub_add_cancel]) <;> omega

/-- Preserve the seed weekday for an omitted BYDAY. A month day or
    year day suppresses this inheritance when week numbers are present. -/
theorem numbered_reduction (r : Selectors) (freq : r.freq = .yearly)
    (weeks : r.weeks ≠ []) (y : Int) (m d : Nat) (validY : supported y m d) :
    ∃ z, 1 ≤ z ∧ z ≤ 28 ∧ supported z m d ∧ ∀ seed other,
      weekday seed = weekday other →
      (dates r seed (Civil.ordinal y m d) ↔ dates r other (Civil.ordinal z m d)) := by
  obtain ⟨z,lo,hi,same⟩ := window_cover y
  have len := (same_lengths y z same.1 m).1
  have validZ : supported z m d := by
    refine ⟨lo,by omega,?_⟩
    simpa only [valid,len] using validY.2.2
  refine ⟨z,lo,hi,validZ,?_⟩
  intro seed other seedDay
  obtain ⟨left,right,wd⟩ := same_offsets y z same.1 m d
  have transfer := fun p => week_transfer y z _ _ r.wkst p same left
  have back : jan (y+1)-1-Civil.ordinal y m d = jan (z+1)-1-Civil.ordinal z m d := by omega
  unfold dates
  rw [(encode_date validY).2.2,(encode_date validZ).2.2]
  unfold byDay inheritDay
  cases civil seed with
  | mk sy sd =>
    obtain ⟨sm,sd⟩ := sd
    cases civil other with
    | mk oy od =>
      obtain ⟨om,od⟩ := od
      simp [freq,weeks,transfer,left,back,wd,len,seedDay]

/-- Emptiness is observed separately from membership. Missing all keys
    in a nonempty table must never enable an inherited default. -/
structure Answers where
  noMonth : Prop
  noYearDay : Prop
  noWeek : Prop
  noMonthDay : Prop
  noWeekday : Prop
  month : Prop
  yearFront : Prop
  yearBack : Prop
  weekFront : Prop
  weekBack : Prop
  monthFront : Prop
  monthBack : Prop
  plain : Prop
  ordinalFront : Prop
  ordinalBack : Prop

def observe (r : Selectors) (day : Int) : Answers :=
  let (y,m,d) := civil day
  let z := WeekNumber.owner r.wkst y day
  let w := Periods.start r.wkst day
  let annual := r.freq = Frequency.yearly ∧ r.months = []
  let left := if annual then day - jan y else (d : Int) - 1
  let right := if annual then jan (y+1)-1-day else (length y m : Int) - d
  ⟨r.months = [], r.yearDays = [], r.weeks = [], r.monthDays = [], r.weekdays = [],
    m ∈ r.months, day - jan y + 1 ∈ r.yearDays, day - jan (y+1) ∈ r.yearDays,
    (w - WeekNumber.first r.wkst z) / 7 + 1 ∈ r.weeks,
    (w - WeekNumber.first r.wkst (z+1)) / 7 ∈ r.weeks,
    (d : Int) ∈ r.monthDays, (d : Int) - length y m - 1 ∈ r.monthDays,
    (0,weekday day) ∈ keys r, (left/7+1,weekday day) ∈ keys r,
    (-(right/7+1),weekday day) ∈ keys r⟩

open Classical in
def accepts (q : Answers) (freq : Frequency) (seed day : Int) :=
  let (_,m,d) := civil day
  let (_,sm,sd) := civil seed
  let inherited :=
    if freq = Frequency.weekly ∨ (freq = Frequency.yearly ∧ ¬q.noWeek ∧ q.noMonthDay ∧ q.noYearDay)
    then weekday seed = weekday day
    else if (freq = Frequency.monthly ∨ freq = Frequency.yearly) ∧ q.noMonthDay ∧ q.noYearDay ∧ q.noWeek
    then sd = d ∧ (freq = Frequency.monthly ∨ ¬q.noMonth ∨ sm = m)
    else True
  (q.noMonth ∨ q.month) ∧ (q.noYearDay ∨ q.yearFront ∨ q.yearBack) ∧
    (q.noWeek ∨ q.weekFront ∨ q.weekBack) ∧ (q.noMonthDay ∨ q.monthFront ∨ q.monthBack) ∧
    (if q.noWeekday then inherited else q.plain ∨ q.ordinalFront ∨ q.ordinalBack)

theorem observed (r : Selectors) (ok : validKeys r) (seed day : Int)
    (lo : 0 ≤ day) (hi : day < 3652059) :
    accepts (observe r day) r.freq seed day ↔ dates r seed day := by
  rw [← composition r ok seed day lo hi]
  unfold accepts observe test
  cases civil day with
  | mk y date =>
    obtain ⟨m,d⟩ := date
    by_cases h : r.freq = Frequency.yearly ∧ r.months = [] <;>
      simp only [dayTest,defaults,probes,pair,ne_eq,h,ite_true,ite_false,true_and]
    all_goals cases civil seed with
    | mk sy sd => obtain ⟨sm,sd⟩ := sd; rfl

theorem interchangeable (r s : Selectors) (hr : validKeys r) (hs : validKeys s)
    (seed day : Int) (lo : 0 ≤ day) (hi : day < 3652059)
    (freq : r.freq = s.freq) (answers : observe r day = observe s day) :
    dates r seed day ↔ dates s seed day := by
  rw [← observed r hr seed day lo hi, ← observed s hs seed day lo hi, freq, answers]

end Occura.DateSelection
