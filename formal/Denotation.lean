import Occurrences
import Periods
import Series

namespace Occura.Denotation

/-- RFC 5545 §3.3.10. Validation rules out simultaneous COUNT and UNTIL.
    A DATE or floating bound is in local coordinates. -/
inductive Bound where
  | unbounded
  | count (n : Nat)
  | civil (last : Int)
  | utc (last : Int)

/-- Successful resolution in a fixed profile. Complete periods contain
    distinct local ticks in civil order after all selectors except BYSETPOS.
    Empty images represent skips. Resolution errors are outside this model. -/
structure Rule where
  seed : Int
  periods : List (List Int)
  positions : List Int
  bound : Bound
  resolve : Int → List Int
  additions : List Int
  exclusions : List Int

/-- Assign positions in the full period, even when DTSTART lies inside it. -/
def select (ps slots : List Int) :=
  (Periods.enumerate slots.length ps 0 slots.length (fun _ => false)).filterMap
    (fun i => slots[i]?)

theorem selected (ps slots : List Int) (x : Int) :
    x ∈ select ps slots ↔ ∃ i : Nat, slots[i]? = some x ∧
      (ps = [] ∨ ∃ p ∈ ps, Periods.selects p i ((slots.length : Int)-1-i)) := by
  rw [select, List.mem_filterMap]
  constructor
  · rintro ⟨i,hi,hx⟩
    exact ⟨i,hx,(Periods.sound_complete _ _ _ _ _ _ |>.mp hi).2.1⟩
  · rintro ⟨i,hx,hp⟩
    have hi := (List.getElem?_eq_some_iff.mp hx).choose
    exact ⟨i,(Periods.sound_complete _ _ _ _ _ _).mpr ⟨hi,hp,by omega,hi,rfl⟩,hx⟩

def image (r : Rule) (x : Int) : List Int :=
  if x < r.seed then [] else
    match r.bound with
    | .civil u => if x ≤ u then r.resolve x else []
    | .utc u => (r.resolve x).filter (· ≤ u)
    | _ => r.resolve x

def groups (r : Rule) :=
  (r.periods.flatMap (select r.positions)).map (image r)

def survivors (gs : List (List Int)) := gs.filter (fun g => !g.isEmpty)

def limit (r : Rule) : Nat :=
  match r.bound with
  | .count n => n
  | _ => (groups r).length

/-- Membership witnesses a nominal occurrence with fewer than n earlier
    nonempty images. Two instants from one fold have the same rank. -/
def generated (gs : List (List Int)) (n : Nat) (t : Int) : Prop :=
  ∃ before g after, gs = before ++ g :: after ∧ t ∈ g ∧ (survivors before).length < n

/-- §3.8.5. Explicit dates are already resolved in the same profile. -/
def denotes (r : Rule) : Schedule :=
  fun t => (generated (groups r) (limit r) t ∨ t ∈ r.additions) ∧ t ∉ r.exclusions

theorem counted (gs : List (List Int)) (n : Nat) (t : Int) :
    t ∈ ((survivors gs).take n).flatten ↔ generated gs n t := by
  induction gs generalizing n with
  | nil => simp [survivors, generated]
  | cons g gs ih =>
    have split : generated (g :: gs) n t ↔
        (t ∈ g ∧ 0 < n) ∨ generated gs (if g.isEmpty then n else n-1) t := by
      constructor
      · rintro ⟨before,h,after,eq,ht,rank⟩
        cases before with
        | nil =>
          simp at eq
          exact .inl ⟨eq.1.symm ▸ ht,by simpa [survivors] using rank⟩
        | cons a pre =>
          simp at eq
          refine .inr ⟨pre,h,after,eq.2,ht,?_⟩
          rw [← eq.1] at rank
          cases g <;> simp [survivors] at rank ⊢ <;> omega
      · rintro (⟨ht,h⟩ | ⟨pre,a,post,eq,ha,h⟩)
        · exact ⟨[],g,gs,rfl,ht,h⟩
        · refine ⟨g :: pre,a,post,by simp [eq],ha,?_⟩
          cases g <;> simp [survivors] at h ⊢ <;> omega
    rw [split, ← ih]
    cases g with
    | nil => simp [survivors]
    | cons x xs => cases n <;> simp [survivors,or_assoc]

/-- Successful finite evaluation, independent of any seek or page size. -/
def evaluate (r : Rule) :=
  materialize (Series.scan (fun _ => true) (groups r) (limit r)) r.additions r.exclusions

theorem exact_set (r : Rule) (t : Int) :
    t ∈ evaluate r ↔ denotes r t := by
  rw [evaluate,materialize_exact,Series.scan_exact,denotes,← counted]
  rw [List.filter_eq_self.mpr (by intros; rfl)]
  rfl

theorem ordered (r : Rule) : (evaluate r).Pairwise (· < ·) :=
  materialize_strict _ _ _

theorem range_exact (r : Rule) (lo hi t : Int) :
    t ∈ (evaluate r).filter (fun x => decide (lo ≤ x ∧ x < hi)) ↔
      between (denotes r) lo hi t := by
  rw [List.mem_filter,exact_set,decide_eq_true_eq,between]
  grind

theorem successor (r : Rule) (cursor x : Int) (rest : List Int)
    (h : (evaluate r).filter (fun t => decide (cursor < t)) = x :: rest) :
    IsNext (denotes r) cursor x := by
  have same : denotes r = fun t =>
      (t ∈ Series.scan (fun _ => true) (groups r) (limit r) ∨ t ∈ r.additions) ∧
      t ∉ r.exclusions := by
    funext t
    apply propext
    rw [← exact_set,evaluate,materialize_exact]
  rw [same]
  exact first_next _ _ _ _ _ _ h

theorem exhausted (r : Rule) (cursor : Int) :
    (evaluate r).filter (fun t => decide (cursor < t)) = [] ↔
      Exhausted (denotes r) cursor := by
  simp only [List.filter_eq_nil_iff,exact_set,Exhausted]
  grind

/-- In the absence of COUNT, no eligible image is lost to the finite
    evaluation horizon. -/
theorem without_count (gs : List (List Int)) (t : Int) :
    generated gs gs.length t ↔ ∃ g ∈ gs, t ∈ g := by
  have h : (survivors gs).length ≤ gs.length := List.length_filter_le _ _
  rw [← counted,List.take_of_length_le h,List.mem_flatten]
  constructor
  · rintro ⟨g,hg,ht⟩
    exact ⟨g,(List.mem_filter.mp hg).1,ht⟩
  · rintro ⟨g,hg,ht⟩
    refine ⟨g,List.mem_filter.mpr ⟨hg,?_⟩,ht⟩
    cases g <;> simp_all

/-- The first period includes pre-seed dates when computing positions.
    Cutting it first would choose day 5 instead of the synchronized seed. -/
theorem first_period :
    select [2] [1,3,5] = [3] ∧ select [2] [3,5] = [5] := by decide

/-- A skip, a fold and a collision. Removing one branch cannot replenish
    COUNT. An explicit inclusion can still contribute a later tick. -/
theorem fold_and_exclusion :
    let r : Rule := ⟨1,[[1,2,3,4,5]],[],.count 3,
      fun x => match x with
        | 1 => [10]
        | 2 => []
        | 3 => [20,30]
        | 4 => [20]
        | _ => [40], [30,50], [30]⟩
    ∀ t, denotes r t ↔ t = 10 ∨ t = 20 ∨ t = 50 := by
  intro r t
  have data : groups r = [[10],[],[20,30],[20],[40]] := by rfl
  rw [denotes,← counted,data]
  change (t ∈ [[10],[20,30],[20]].flatten ∨ t ∈ [30,50]) ∧ t ∉ [30] ↔ _
  simp
  omega

/-- UTC UNTIL restricts individual resolved RRULE hits. Explicit dates
    are independent of that test and exclusions apply to both sources. -/
theorem utc_membership (r : Rule) (last t : Int) (bound : r.bound = .utc last) :
    denotes r t ↔
      ((t ≤ last ∧ ∃ x ∈ r.periods.flatMap (select r.positions),
        r.seed ≤ x ∧ t ∈ r.resolve x) ∨ t ∈ r.additions) ∧ t ∉ r.exclusions := by
  have size : limit r = (groups r).length := by simp [limit,bound]
  rw [denotes,size,without_count]
  suffices h : (∃ g ∈ groups r, t ∈ g) ↔
      (t ≤ last ∧ ∃ x ∈ r.periods.flatMap (select r.positions),
        r.seed ≤ x ∧ t ∈ r.resolve x) by rw [h]
  constructor
  · rintro ⟨g,hg,ht⟩
    obtain ⟨x,hx,rfl⟩ := List.mem_map.mp hg
    simp [image,bound] at ht
    grind
  · rintro ⟨le,x,hx,anchor,hit⟩
    exact ⟨image r x,List.mem_map.mpr ⟨x,hx,rfl⟩,
      by simp [image,bound,Int.not_lt.mpr anchor,hit,le]⟩

theorem after_until (r : Rule) (last cursor : Int)
    (bound : r.bound = .utc last) (late : last ≤ cursor) :
    (evaluate r).filter (fun t => decide (cursor < t)) =
    (materialize [] r.additions r.exclusions).filter (fun t => decide (cursor < t)) := by
  have h (t : Int) (ht : cursor < t) :
      t ∈ evaluate r ↔ t ∈ materialize [] r.additions r.exclusions := by
    rw [exact_set,utc_membership r last t bound,materialize_exact]
    simp [show ¬ t ≤ last by omega]
  let keep := fun t => decide (cursor < t)
  have a := (ordered r).filter keep
  have b := (materialize_strict [] r.additions r.exclusions).filter keep
  apply List.Perm.eq_of_pairwise (fun _ _ _ _ _ _ => by omega) a b
  apply (List.perm_ext_iff_of_nodup (a.imp (fun lt => Int.ne_of_lt lt))
    (b.imp (fun lt => Int.ne_of_lt lt))).mpr
  intro t
  by_cases ht : cursor < t
  · simp [keep,ht,h t ht]
  · simp [keep,ht]

/-- A civil UNTIL tests the local label once. All of that label's
    resolved images survive the bound even if their UTC ticks differ. -/
theorem civil_membership (r : Rule) (last t : Int) (bound : r.bound = .civil last) :
    denotes r t ↔
      ((∃ x ∈ r.periods.flatMap (select r.positions),
        r.seed ≤ x ∧ x ≤ last ∧ t ∈ r.resolve x) ∨ t ∈ r.additions) ∧ t ∉ r.exclusions := by
  have size : limit r = (groups r).length := by simp [limit,bound]
  rw [denotes,size,without_count]
  suffices h : (∃ g ∈ groups r, t ∈ g) ↔
      (∃ x ∈ r.periods.flatMap (select r.positions),
        r.seed ≤ x ∧ x ≤ last ∧ t ∈ r.resolve x) by rw [h]
  constructor
  · rintro ⟨g,hg,ht⟩
    obtain ⟨x,hx,rfl⟩ := List.mem_map.mp hg
    simp [image,bound] at ht
    grind
  · rintro ⟨x,hx,anchor,le,hit⟩
    exact ⟨image r x,List.mem_map.mpr ⟨x,hx,rfl⟩,
      by simp [image,bound,Int.not_lt.mpr anchor,hit,le]⟩

end Occura.Denotation
