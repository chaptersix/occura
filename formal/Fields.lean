import Axes

namespace Occura.Fields
open Candidates Axes Civil Series

/-- Field::select with rejection represented by an empty axis. -/
def choose (xs : List Int) (seed current : Int) (expand : Bool) : List Int :=
  if expand then (if xs = [] then [seed] else xs)
  else if xs = [] ∨ current ∈ xs then [current] else []

theorem chosen (xs : List Int) (seed current x : Int) (expand : Bool) :
    x ∈ choose xs seed current expand ↔
    field xs expand seed x ∧ (expand = true ∨ x = current) := by
  cases expand <;> by_cases h : xs = [] <;> simp [choose,field,h]
  rintro rfl
  rfl

theorem month_span (n : Int) : 86400 ≤ monthStart (n+1) - monthStart n ∧
    monthStart (n+1) - monthStart n ≤ 31 * 86400 := by
  let y := n / 12 + 1
  let m := (n % 12).toNat + 1
  have pos : 1 ≤ length y m ∧ length y m ≤ 31 := by
    have : m = 1 ∨ m = 2 ∨ m = 3 ∨ m = 4 ∨ m = 5 ∨ m = 6 ∨ m = 7 ∨
        m = 8 ∨ m = 9 ∨ m = 10 ∨ m = 11 ∨ m = 12 := by unfold m; omega
    rcases this with h|h|h|h|h|h|h|h|h|h|h|h <;>
      rw [h] <;> unfold length <;> cases Gregorian.leapTest y <;> decide
  have next : monthStart (n+1) = (jan y + before y (m+1)) * 86400 := by
    unfold monthStart
    by_cases last : m = 12
    · rw [last, show (n+1)/12+1 = y+1 by unfold m y at *; omega,
          show ((n+1)%12).toNat = 0 by unfold m at *; omega, total]
      simp [before,length]
    · rw [show (n+1)/12+1 = y by unfold m y at *; omega,
          show ((n+1)%12).toNat = m by unfold m at *; omega]
  rw [next,before]
  change 86400 ≤ _ - (jan y + before y m) * 86400 ∧
    _ - (jan y + before y m) * 86400 ≤ 31 * 86400
  omega

theorem month_width (n : Int) : 86400 ≤ monthStart (n+1) - monthStart n := (month_span n).1

theorem widths (r : Selectors) (seed step : Int) (i : Nat) :
    let b := bounds r seed step i
    let w := b.2 - b.1
    ((r.freq != .secondly && r.freq != .minutely && r.freq != .hourly) = true ↔ w ≥ 86400) ∧
    ((r.freq != .secondly && r.freq != .minutely) = true ↔ w ≥ 3600) ∧
    ((r.freq != .secondly) = true ↔ w ≥ 60) := by
  unfold bounds
  cases civil (seed/86400) with
  | mk y date =>
    obtain ⟨m,d⟩ := date
    have hm := month_width ((y-1)*12 + m - 1 + step*i)
    have hy := year_length (y+step*i)
    cases r.freq <;> simp <;> split at hy <;> omega

def read (xs : List Int) (i : Nat) := xs[i]?.getD 0

def build (ds : List Int) (r : Selectors) (seed lo : Int) : Table :=
  let hs := choose r.hours (seed / 3600 % 24) (lo / 3600 % 24)
    (r.freq != .secondly && r.freq != .minutely && r.freq != .hourly)
  let ms := choose r.minutes (seed / 60 % 60) (lo / 60 % 60)
    (r.freq != .secondly && r.freq != .minutely)
  let ss := choose r.seconds (seed % 60) (lo % 60) (r.freq != .secondly)
  ⟨⟨ds.length,hs.length,ms.length,ss.length⟩, read ds, read hs, read ms, read ss⟩

theorem lookup (xs : List Int) (v : Int) :
    contains (read xs) xs.length v ↔ v ∈ xs := by
  unfold contains
  rw [List.mem_iff_getElem]
  apply exists_congr
  intro i
  constructor
  · rintro ⟨h,rfl⟩
    exact ⟨h,by simp [read,List.getElem?_eq_getElem h]⟩
  · rintro ⟨h,rfl⟩
    exact ⟨h,by simp [read,List.getElem?_eq_getElem h]⟩

def daysCorrect (ds : List Int) (r : Selectors) (seed lo hi : Int) :=
  ∀ d, d ∈ ds ↔ lo / 86400 ≤ d ∧ d ≤ (hi-1) / 86400 ∧
    0 ≤ d ∧ d < 3652059 ∧ dates r (seed / 86400) d

theorem selected (ds : List Int) (r : Selectors) (seed step : Int) (i : Nat)
    (hd : daysCorrect ds r seed (bounds r seed step i).1 (bounds r seed step i).2) :
    Selected (build ds r seed (bounds r seed step i).1) r seed
      (bounds r seed step i).1 (bounds r seed step i).2 := by
  obtain ⟨h,m,s⟩ := widths r seed step i
  constructor
  · intro d
    exact (lookup ds d).trans (hd d)
  all_goals intro v; simp only [build,lookup,chosen,h,m,s]

def clean (xs : List Int) (limit : Int) :=
  xs.Pairwise (· < ·) ∧ ∀ x ∈ xs, 0 ≤ x ∧ x < limit

theorem axis (xs : List Int) (seed current limit : Int) (expand : Bool)
    (inputs : clean xs limit) (hs : 0 ≤ seed ∧ seed < limit)
    (hc : 0 ≤ current ∧ current < limit) :
    let ys := choose xs seed current expand
    increasing (read ys) ys.length ∧ ∀ i < ys.length, 0 ≤ read ys i ∧ read ys i < limit := by
  have good : clean (choose xs seed current expand) limit := by
    unfold choose
    split
    · split
      · simp [clean,hs]
      · exact inputs
    · split <;> simp [clean,hc]
  constructor
  · intro i j lt hj
    have hi := Nat.lt_trans lt hj
    simp only [read,List.getElem?_eq_getElem hi,List.getElem?_eq_getElem hj,Option.getD_some]
    exact List.pairwise_iff_getElem.mp good.1 _ _ hi hj lt
  · intro i hi
    apply good.2
    exact (lookup _ _).mp ⟨i,hi,rfl⟩

theorem exact_period (ds : List Int) (r : Selectors) (seed step : Int) (i : Nat)
    (hd : daysCorrect ds r seed (bounds r seed step i).1 (bounds r seed step i).2)
    (sorted : ds.Pairwise (· < ·))
    (hours : clean r.hours 24) (minutes : clean r.minutes 60) (seconds : clean r.seconds 60) :
    ticks (build ds r seed (bounds r seed step i).1) = period r seed step i := by
  let lo := (bounds r seed step i).1
  obtain ⟨oh,bh⟩ := axis r.hours (seed / 3600 % 24) (lo / 3600 % 24) 24
    (r.freq != .secondly && r.freq != .minutely && r.freq != .hourly) hours (by omega) (by omega)
  obtain ⟨om,bm⟩ := axis r.minutes (seed / 60 % 60) (lo / 60 % 60) 60
    (r.freq != .secondly && r.freq != .minutely) minutes (by omega) (by omega)
  obtain ⟨os,bs⟩ := axis r.seconds (seed % 60) (lo % 60) 60
    (r.freq != .secondly) seconds (by omega) (by omega)
  apply enumeration _ _ _ _ _ _ _ (aligned_bounds r seed step i) (selected ds r seed step i hd)
  · refine ⟨?_,oh,om,os⟩
    change increasing (read ds) ds.length
    intro j k lt hk
    have hj := Nat.lt_trans lt hk
    simp only [read,List.getElem?_eq_getElem hj,List.getElem?_eq_getElem hk,Option.getD_some]
    exact List.pairwise_iff_getElem.mp sorted j k hj hk lt
  · rintro x ⟨_,h,m,s⟩
    exact ⟨(bh _ h).1,(bh _ h).2,(bm _ m).1,(bm _ m).2,bs _ s⟩

/-- An empty axis justifies skipping the whole period before BYSETPOS. -/
theorem rejected (ds : List Int) (r : Selectors) (seed step : Int) (i : Nat)
    (hd : daysCorrect ds r seed (bounds r seed step i).1 (bounds r seed step i).2)
    (sorted : ds.Pairwise (· < ·))
    (hours : clean r.hours 24) (minutes : clean r.minutes 60) (seconds : clean r.seconds 60)
    (empty : let p := (build ds r seed (bounds r seed step i).1).p
             p.days = 0 ∨ p.hours = 0 ∨ p.minutes = 0 ∨ p.seconds = 0) :
    period r seed step i = [] := by
  rw [← exact_period ds r seed step i hd sorted hours minutes seconds]
  rcases empty with h|h|h|h <;> simp [ticks,Product.size,h]

theorem clock_capacity (xs : List Int) (limit : Nat) (good : clean xs limit)
    (seed current : Int) (expand : Bool) (pos : 0 < limit) :
    (choose xs seed current expand).length ≤ limit := by
  have unique : xs.Nodup := good.1.imp (by intros; omega)
  have sub : xs ⊆ (List.range limit).map Int.ofNat := by
    intro x hx
    have := good.2 x hx
    exact List.mem_map.mpr ⟨x.toNat,List.mem_range.mpr (by omega),Int.toNat_of_nonneg this.1⟩
  have bound := unique.length_le_of_subset sub
  simp only [List.length_map,List.length_range] at bound
  unfold choose
  split <;> split <;> simp <;> omega

theorem day_span (r : Selectors) (seed step : Int) (i : Nat) :
    let b := bounds r seed step i
    (b.2 - 1) / 86400 - b.1 / 86400 + 1 ≤ 366 := by
  unfold bounds
  cases civil (seed/86400) with
  | mk y date =>
    obtain ⟨m,d⟩ := date
    have hm := (month_span ((y-1)*12 + m - 1 + step*i)).2
    have hy := year_length (y+step*i)
    cases r.freq <;> dsimp only <;> split at hy <;> omega

end Occura.Fields
