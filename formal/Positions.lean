import Clipping

namespace Occura.Positions
open Candidates Fields

/-- Translate only the submitted positions, discarding out-of-range indices. -/
def requested (n : Nat) (ps : List Int) :=
  ps.filterMap fun p =>
    let j := Periods.index p n
    if 0 ≤ j ∧ j < n then some j.toNat else none

/-- Contract of sorting then deduplicating the requested indices. -/
def normalized (n : Nat) (ps : List Int) (stored : List Nat) :=
  stored.Pairwise (· < ·) ∧ ∀ i, i ∈ stored ↔ i ∈ requested n ps

/-- The Rust iterator chooses its length from the original selector,
    even when the stored list is empty after range checks. -/
def ranks (n : Nat) (ps : List Int) (stored : List Nat) :=
  (List.range (if ps = [] then n else stored.length)).map
    (fun i => stored[i]?.getD i)

theorem translated (n : Nat) (ps : List Int) (i : Nat) :
    i ∈ requested n ps ↔
      i < n ∧ ∃ p ∈ ps, Periods.selects p i ((n : Int)-1-i) := by
  simp only [requested,List.mem_filterMap]
  constructor
  · rintro ⟨p,hp,h⟩
    split at h
    · simp only [Option.some.injEq] at h
      exact ⟨by omega,p,hp,(Periods.rank_iff p i n (by omega)).mp (by omega)⟩
    · contradiction
  · rintro ⟨hi,p,hp,h⟩
    have eq := (Periods.rank_iff p i n (by omega)).mpr h
    exact ⟨p,hp,by simp [eq,hi]⟩

theorem iteration (n : Nat) (ps : List Int) (stored : List Nat)
    (ok : normalized n ps stored) :
    ranks n ps stored = if ps = [] then List.range n else stored := by
  by_cases h : ps = []
  · have empty : stored = [] := by
      cases e : stored with
      | nil => rfl
      | cons a l =>
        have := (ok.2 a).mp (by simp [e])
        simp [requested,h] at this
    simp [ranks,h,empty]
  simp only [ranks,ite_eq_right h]
  apply List.ext_getElem (by simp)
  intro i _ hi
  simp only [List.getElem_map,List.getElem_range,List.getElem?_eq_getElem hi,Option.getD_some]

theorem same_ranks (n : Nat) (ps : List Int) (stored : List Nat)
    (ok : normalized n ps stored) :
    ranks n ps stored = Periods.enumerate n ps 0 n (fun _ => false) := by
  rw [iteration n ps stored ok]
  have left : (if ps = [] then List.range n else stored).Pairwise (· < ·) := by
    split
    · exact List.pairwise_lt_range
    · exact ok.1
  have right := Periods.strict n ps 0 n (fun _ => false)
  apply List.Perm.eq_of_pairwise (by intros; omega) left right
  apply (List.perm_ext_iff_of_nodup (left.imp (by intros; omega))
    (right.imp (by intros; omega))).mpr
  intro i
  rw [Periods.sound_complete]
  split <;> simp_all only [List.mem_range,ok.2,translated,true_or,false_or,
    Nat.zero_le,true_and,and_true,and_self]
  exact ⟨fun a => ⟨a.1,a.2,a.1⟩,fun a => ⟨a.1,a.2.1⟩⟩

theorem safe (n : Nat) (ps : List Int) (stored : List Nat)
    (ok : normalized n ps stored) (i : Nat) (hi : i ∈ ranks n ps stored) :
    i < n := by
  rw [same_ranks n ps stored ok] at hi
  exact ((Periods.sound_complete _ _ _ _ _ _).mp hi).1

theorem positioned (r : Selectors) (seed step : Int) (i : Nat)
    (hs : 0 ≤ seed) (hp : 0 < step)
    (hours : clean r.hours 24) (minutes : clean r.minutes 60) (seconds : clean r.seconds 60)
    (ps : List Int) (stored : List Nat)
    (ok : normalized (Clipping.indexed r seed step i).length ps stored) :
    let xs := Clipping.indexed r seed step i
    (ranks xs.length ps stored).filterMap (fun j => xs[j]?) =
      Denotation.select ps (period r seed step i) := by
  dsimp only
  rw [same_ranks _ _ _ ok, Clipping.exact r seed step i hs hp hours minutes seconds]
  rfl


/-- Local contract checked separately on Rust position_rank by Kani. -/
def rankContract (n : Nat) (p : Int) (out : Option Nat) :=
  (∀ i, out = some i → i < n) ∧
  ∀ i : Nat, i < n → (out = some i ↔ Periods.selects p i ((n : Int)-1-i))

/-- A loop appending successful translations establishes the membership
    required of the input to sorting. It may still contain aliases. -/
theorem collected (n : Nat) (ps : List Int) (resolve : Int → Option Nat)
    (contract : ∀ p ∈ ps, rankContract n p (resolve p)) (i : Nat) :
    i ∈ ps.filterMap resolve ↔ i ∈ requested n ps := by
  rw [List.mem_filterMap,translated]
  constructor
  · rintro ⟨p,hp,r⟩
    have h := contract p hp
    have bound := h.1 i r
    exact ⟨bound,p,hp,(h.2 i bound).mp r⟩
  · rintro ⟨bound,p,hp,h⟩
    exact ⟨p,hp,((contract p hp).2 i bound).mpr h⟩

theorem assembled (n : Nat) (ps : List Int) (resolve : Int → Option Nat)
    (contract : ∀ p ∈ ps, rankContract n p (resolve p))
    (stored : List Nat) (strict : stored.Pairwise (· < ·))
    (preserve : ∀ i, i ∈ stored ↔ i ∈ ps.filterMap resolve) :
    ranks n ps stored = Periods.enumerate n ps 0 n (fun _ => false) :=
  same_ranks n ps stored ⟨strict,fun i => (preserve i).trans (collected n ps resolve contract i)⟩

/-- Occura's synchronization requirement (§3.8.5.3 leaves mismatch undefined).
    Count candidates on each side of DTSTART in the complete local period.
    No query cutoff, exclusion or time-zone resolution enters this decision. -/
def synchronized (seed : Int) (ps slots : List Int) : Prop :=
  ∃ earlier later : List Int, slots = earlier ++ seed :: later ∧
    (ps = [] ∨ ((earlier.length : Int) + 1) ∈ ps ∨ -((later.length : Int) + 1) ∈ ps)

theorem sync_iff (seed : Int) (ps slots : List Int) :
    seed ∈ Denotation.select ps slots ↔ synchronized seed ps slots := by
  rw [Denotation.selected]
  constructor
  · rintro ⟨i,hit,hp⟩
    obtain ⟨hi,eq⟩ := List.getElem?_eq_some_iff.mp hit
    have split := List.take_append_drop i slots
    rw [List.drop_eq_getElem_cons hi,eq] at split
    refine ⟨_,_,split.symm,?_⟩
    rw [List.length_take_of_le (by omega),List.length_drop]
    rcases hp with h | ⟨p,h,hp⟩
    · exact Or.inl h
    unfold Periods.selects at hp
    rcases hp with h₁ | h₂
    · exact Or.inr (Or.inl (h₁ ▸ h))
    · right; right
      rw [show -(((slots.length - (i + 1) : Nat) : Int) + 1) = p by omega]
      exact h
  · rintro ⟨a,b,rfl,h⟩
    refine ⟨a.length,by rw [List.getElem?_append_right (by omega)]; simp,?_⟩
    rcases h with h | h | h
    · exact Or.inl h
    · exact Or.inr ⟨_,h,Or.inl rfl⟩
    · exact Or.inr ⟨_,h,Or.inr (by simp; omega)⟩

theorem sync_indexed (r : Selectors) (seed step : Int)
    (hs : 0 ≤ seed) (hp : 0 < step)
    (hours : clean r.hours 24) (minutes : clean r.minutes 60) (seconds : clean r.seconds 60)
    (ps : List Int) (stored : List Nat)
    (ok : normalized (Clipping.indexed r seed step 0).length ps stored) :
    let xs := Clipping.indexed r seed step 0
    seed ∈ (ranks xs.length ps stored).filterMap (fun j => xs[j]?) ↔
      synchronized seed ps (period r seed step 0) := by
  dsimp only
  rw [positioned r seed step 0 hs hp hours minutes seconds ps stored ok, sync_iff]

/-- Every possible comparison trace for a sorted product is represented
    by the insertion rank and a single membership bit. -/
def trace (xs : List Int) (seed : Int) (cut : Nat) (hit : Bool) :=
  cut ≤ xs.length ∧ (hit → cut < xs.length) ∧ (hit = true ↔ seed ∈ xs) ∧
  ∀ i (hi : i < xs.length), compare xs[i] seed =
    if i < cut then .lt else if i = cut ∧ hit then .eq else .gt

theorem trace_exists (xs : List Int) (seed : Int) (sorted : xs.Pairwise (· < ·)) :
    ∃ cut hit, trace xs seed cut hit := by
  induction xs with
  | nil => exact ⟨0,false,by simp [trace]⟩
  | cons x xs ih =>
    obtain ⟨first,rest⟩ := List.pairwise_cons.mp sorted
    by_cases h : x < seed
    · obtain ⟨cut,hit,le,lt,mem,cmp⟩ := ih rest
      refine ⟨cut+1,hit,by simp [le],by simpa using lt,?_,?_⟩
      · simp [mem,show seed ≠ x by omega]
      intro i hi
      cases i with
      | zero => simp [h,Int.compare_eq_lt]
      | succ j => simpa using cmp j (by simpa using hi)
    · have absent : seed ∉ xs := fun m => by have := first seed m; omega
      refine ⟨0,decide (seed = x),by simp,by simp,by simp [absent],?_⟩
      intro i hi
      cases i with
      | zero =>
        by_cases eq : seed = x
        · simp [eq]
        · simp [eq,Int.compare_eq_gt,show seed < x by omega]
      | succ j =>
        have hj : j < xs.length := by simpa using hi
        have := first xs[j] (List.getElem_mem hj)
        simp [Int.compare_eq_gt,show seed < xs[j] by omega]

theorem first_trace (r : Selectors) (seed step : Int)
    (hs : 0 ≤ seed) (hp : 0 < step)
    (hours : clean r.hours 24) (minutes : clean r.minutes 60) (seconds : clean r.seconds 60) :
    ∃ cut hit, trace (Clipping.indexed r seed step 0) seed cut hit ∧
      (hit = true ↔ synchronized seed [] (period r seed step 0)) := by
  rw [Clipping.exact r seed step 0 hs hp hours minutes seconds]
  obtain ⟨cut,hit,h⟩ := trace_exists (period r seed step 0) seed (Candidates.strict _ _ _ _)
  refine ⟨cut,hit,h,?_⟩
  rw [h.2.2.1,← sync_iff,Denotation.selected]
  simp [List.mem_iff_getElem?,eq_comm]

end Occura.Positions
