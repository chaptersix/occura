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

/-- Storage bounds for normalized ranks. Each surviving rank is both
    an index in the full product and the image of a submitted position. -/
theorem storage_bounds (n : Nat) (ps : List Int) (stored : List Nat)
    (ok : normalized n ps stored) :
    stored.length ≤ n ∧ stored.length ≤ ps.length := by
  have unique : stored.Nodup := ok.1.imp (by intros; omega)
  have sub : stored ⊆ requested n ps := fun i hi => (ok.2 i).mp hi
  have inRange : stored ⊆ List.range n := by
    intro i hi
    exact List.mem_range.mpr ((translated _ _ _).mp (sub hi)).1
  exact ⟨by simpa using unique.length_le_of_subset inRange,
    Nat.le_trans (unique.length_le_of_subset sub) (List.length_filterMap_le _ ps)⟩

theorem read_indices (n : Nat) (ps : List Int) (stored : List Nat)
    (ok : normalized n ps stored) (f : Nat → Int) :
    (ranks n ps stored).map f = Denotation.select ps ((List.range n).map f) := by
  unfold Denotation.select
  simp only [List.length_map,List.length_range]
  rw [← same_ranks n ps stored ok]
  have aux (xs : List Nat) (bound : ∀ i ∈ xs, i < n) :
      xs.map f = xs.filterMap (fun i => ((List.range n).map f)[i]?) := by
    induction xs with
    | nil => rfl
    | cons x xs ih =>
      have hx := bound x (by simp)
      have tail := ih (by intro i hi; exact bound i (by simp [hi]))
      simp only [List.map_cons,List.filterMap_cons,List.getElem?_map,
        List.getElem?_range hx,Option.map_some,tail]
  exact aux _ (safe n ps stored ok)

/-- Evaluate only selected indices, including an empty explicit selection.
    The evaluator never needs to construct the full list on the right. -/
theorem sparse_period (a : Axes.Table) (read : Nat → Axes.Reads)
    (run : Nat → Axes.Reads → Int)
    (reads : Axes.clockContract a read) (caller : Axes.callerContract a run)
    (r : Selectors) (seed step : Int) (n : Nat) (ps : List Int) (stored : List Nat)
    (ok : normalized (Product.size a.p) ps stored)
    (ord : Axes.ordered a) (bd : Axes.bounded a)
    (sel : Axes.Selected a r seed (bounds r seed step n).1 (bounds r seed step n).2)
    (nd : a.p.days ≤ 366) (nh : a.p.hours ≤ 24)
    (nm : a.p.minutes ≤ 60) (ns : a.p.seconds ≤ 60) :
    (ranks (Product.size a.p) ps stored).map (fun i => run i (read i)) =
      Denotation.select ps (period r seed step n) := by
  rw [read_indices _ _ _ ok]
  exact (Axes.composed_period a read run reads caller r seed step n ps ord bd sel nd nh nm ns).2

theorem signed_capacity (ps : List Int) (unique : ps.Nodup)
    (domain : ∀ p ∈ ps, -366 ≤ p ∧ p ≤ 366 ∧ p ≠ 0) : ps.length ≤ 732 := by
  let choices := (List.range 366).map (fun i : Nat => (i : Int) - 366) ++
    (List.range 366).map (fun i : Nat => (i : Int) + 1)
  have sub : ps ⊆ choices := by
    intro p hp
    have := domain p hp
    simp only [choices,List.mem_append,List.mem_map,List.mem_range]
    by_cases neg : p < 0
    · exact Or.inl ⟨(p+366).toNat,by omega,by omega⟩
    · exact Or.inr ⟨(p-1).toNat,by omega,by omega⟩
  simpa [choices] using unique.length_le_of_subset sub

/-- Source-level model of collect_positions. The audit pins the Rust body
    alongside this transcription. normalize models sort_unstable + dedup. -/
def collectPositions (n : Nat) (ps : List Int) (resolve : Nat → Int → Option Nat)
    (normalize : List Nat → List Nat) : List Nat × Nat :=
  if ps = [] then ([], n) else
    let rs := normalize (ps.filterMap (fun p => resolve n p))
    (rs, rs.length)

def collectionOK (n : Nat) (ps : List Int) (out : List Nat × Nat) :=
  normalized n ps out.1 ∧ out.2 = if ps = [] then n else out.1.length

theorem collection (n : Nat) (ps : List Int) (resolve : Nat → Int → Option Nat)
    (normalize : List Nat → List Nat)
    (h : ∀ p ∈ ps, rankContract n p (resolve n p))
    (std : ∀ xs, (normalize xs).Pairwise (· < ·) ∧ ∀ i, i ∈ normalize xs ↔ i ∈ xs) :
    collectionOK n ps (collectPositions n ps resolve normalize) := by
  by_cases empty : ps = []
  · subst ps
    simp [collectionOK,collectPositions,normalized,requested]
  · have sorted := std (ps.filterMap (resolve n))
    simp only [collectionOK,collectPositions,ite_eq_right empty]
    exact ⟨⟨sorted.1,fun i => (sorted.2 i).trans (collected n ps (resolve n) h i)⟩,True.intro⟩

theorem collection_reads (n : Nat) (ps : List Int) (out : List Nat × Nat)
    (ok : collectionOK n ps out) (f : Nat → Int) :
    (List.range out.2).map (fun i => f (out.1[i]?.getD i)) =
      Denotation.select ps ((List.range n).map f) := by
  rw [ok.2, ← read_indices n ps out.1 ok.1 f]
  simp [ranks,List.map_map,Function.comp_def]

/-- Discharge storage and probe preconditions of positioned_lookup. -/
theorem lookup_bounds (n : Nat) (ps : List Int) (out : List Nat × Nat)
    (ok : collectionOK n ps out) (unique : ps.Nodup)
    (domain : ∀ p ∈ ps, -366 ≤ p ∧ p ≤ 366 ∧ p ≠ 0) :
    out.1.length ≤ 732 ∧ out.1.length ≤ n ∧ (ps = [] → out.1.length = 0) ∧
    ∀ i, i < out.2 → (ps ≠ [] → i < out.1.length) ∧ out.1[i]?.getD i < n := by
  obtain ⟨full,short⟩ := storage_bounds n ps out.1 ok.1
  refine ⟨Nat.le_trans short (signed_capacity ps unique domain),full,?_,?_⟩
  · intro h
    simpa [h] using short
  · intro i hi
    rw [ok.2] at hi
    refine ⟨fun h => by simpa [h] using hi, safe n ps out.1 ok.1 _ ?_⟩
    exact List.mem_map.mpr ⟨i,List.mem_range.mpr hi,rfl⟩

/-- Search receives the iterator length. For an explicit empty selection
    this is zero even if the underlying product is nonempty. -/
def binaryContract (search : Nat → (Nat → Int) → Int → Bool) :=
  ∀ n f seed cut hit, n ≤ 31622400 →
    trace ((List.range n).map f) seed cut hit → search n f seed = hit

def contains (search : Nat → (Nat → Int) → Int → Bool)
    (out : List Nat × Nat) (f : Nat → Int) (seed : Int) : Bool :=
  if out.1.isEmpty then search out.2 f seed
  else (List.range out.2).any fun i => f (out.1[i]?.getD i) == seed

theorem dispatch (search : Nat → (Nat → Int) → Int → Bool) (binary : binaryContract search)
    (n : Nat) (cap : n ≤ 31622400) (ps : List Int) (out : List Nat × Nat)
    (ok : collectionOK n ps out) (f : Nat → Int)
    (ord : ((List.range n).map f).Pairwise (· < ·)) (seed : Int) :
    contains search out f seed = true ↔ synchronized seed ps ((List.range n).map f) := by
  rw [← sync_iff, ← collection_reads n ps out ok f]
  unfold contains
  split
  · rename_i empty
    have e := List.isEmpty_iff.mp empty
    have size : out.2 = n ∨ out.2 = 0 := by
      rw [ok.2,e]
      split <;> simp
    have sorted : ((List.range out.2).map f).Pairwise (· < ·) := by
      rcases size with h | h
      · rwa [h]
      · simp [h]
    obtain ⟨cut,hit,tr⟩ := trace_exists _ seed sorted
    rw [binary out.2 f seed cut hit (by omega) tr,tr.2.2.1]
    simp [e]
  · simp [List.any_eq_true]

theorem first_membership (search : Nat → (Nat → Int) → Int → Bool)
    (binary : binaryContract search)
    (a : Axes.Table) (read : Nat → Axes.Reads) (run : Nat → Axes.Reads → Int)
    (reads : Axes.clockContract a read) (caller : Axes.callerContract a run)
    (r : Selectors) (seed step : Int) (ps : List Int)
    (ord : Axes.ordered a) (bd : Axes.bounded a)
    (sel : Axes.Selected a r seed (bounds r seed step 0).1 (bounds r seed step 0).2)
    (nd : a.p.days ≤ 366) (nh : a.p.hours ≤ 24)
    (nm : a.p.minutes ≤ 60) (ns : a.p.seconds ≤ 60)
    (resolve : Nat → Int → Option Nat) (normalize : List Nat → List Nat)
    (h : ∀ p ∈ ps, rankContract (Product.size a.p) p (resolve (Product.size a.p) p))
    (std : ∀ xs, (normalize xs).Pairwise (· < ·) ∧ ∀ i, i ∈ normalize xs ↔ i ∈ xs) :
    contains search (collectPositions (Product.size a.p) ps resolve normalize)
      (fun i => run i (read i)) seed = true ↔ synchronized seed ps (period r seed step 0) := by
  have full := (Axes.composed_period a read run reads caller r seed step 0 ps ord bd sel nd nh nm ns).1
  rw [← full]
  exact dispatch search binary _ (Product.capacity a.p nd nh nm ns).1 ps _
    (collection _ ps resolve normalize h std) _ (by rw [full]; exact Candidates.strict _ _ _ _) seed

/-- Field::select rejection is an empty clock axis. Only the size before
    collecting positions determines whether there is a product. -/
def prepare (a : Axes.Table) (ps : List Int) (resolve : Nat → Int → Option Nat)
    (normalize : List Nat → List Nat) : Option (List Nat × Nat) :=
  if a.p.hours = 0 then none
  else if a.p.minutes = 0 then none
  else if a.p.seconds = 0 then none
  else if Product.size a.p = 0 then none
  else some (collectPositions (Product.size a.p) ps resolve normalize)

theorem prepare_size (a : Axes.Table) (ps : List Int) (resolve : Nat → Int → Option Nat)
    (normalize : List Nat → List Nat) :
    prepare a ps resolve normalize =
      if Product.size a.p = 0 then none
      else some (collectPositions (Product.size a.p) ps resolve normalize) := by
  unfold prepare
  split
  · rename_i e; simp [Product.size,e]
  split
  · rename_i e; simp [Product.size,e]
  split
  · rename_i e; simp [Product.size,e]
  rfl

noncomputable def table (r : Selectors) (seed step : Int) (i : Nat) :=
  let b := bounds r seed step i
  build (Clipping.days r seed b.1 b.2) r seed (max b.1 0)

theorem prepare_none (r : Selectors) (seed step : Int) (i : Nat)
    (hs : 0 ≤ seed) (hp : 0 < step)
    (hours : clean r.hours 24) (minutes : clean r.minutes 60) (seconds : clean r.seconds 60)
    (ps : List Int) (resolve : Nat → Int → Option Nat) (normalize : List Nat → List Nat) :
    prepare (table r seed step i) ps resolve normalize = none ↔ period r seed step i = [] := by
  rw [prepare_size,← Clipping.exact r seed step i hs hp hours minutes seconds]
  change _ ↔ Axes.ticks (table r seed step i) = []
  simp [Axes.ticks]

theorem table_capacity (r : Selectors) (seed step : Int) (i : Nat)
    (hours : clean r.hours 24) (minutes : clean r.minutes 60) (seconds : clean r.seconds 60) :
    let a := table r seed step i
    a.p.days ≤ 366 ∧ a.p.hours ≤ 24 ∧ a.p.minutes ≤ 60 ∧ a.p.seconds ≤ 60 ∧
      Product.size a.p ≤ 31622400 := by
  let b := bounds r seed step i
  have span := day_span r seed step i
  change (b.2 - 1) / 86400 - b.1 / 86400 + 1 ≤ 366 at span
  have nd : (Clipping.days r seed b.1 b.2).length ≤ 366 := by
    unfold Clipping.days
    apply Nat.le_trans (List.length_filter_le _ _)
    simp only [List.length_map,List.length_range]
    omega
  let lo := max b.1 0
  have nh := clock_capacity r.hours 24 hours (seed / 3600 % 24) (lo / 3600 % 24)
    (r.freq != .secondly && r.freq != .minutely && r.freq != .hourly) (by decide)
  have nm := clock_capacity r.minutes 60 minutes (seed / 60 % 60) (lo / 60 % 60)
    (r.freq != .secondly && r.freq != .minutely) (by decide)
  have ns := clock_capacity r.seconds 60 seconds (seed % 60) (lo % 60)
    (r.freq != .secondly) (by decide)
  exact ⟨nd,nh,nm,ns,(Product.capacity (table r seed step i).p nd nh nm ns).1⟩

theorem prepared_start (search : Nat → (Nat → Int) → Int → Bool)
    (binary : binaryContract search) (r : Selectors) (seed step : Int)
    (hs : 0 ≤ seed) (hp : 0 < step)
    (hours : clean r.hours 24) (minutes : clean r.minutes 60) (seconds : clean r.seconds 60)
    (ps : List Int) (resolve : Nat → Int → Option Nat) (normalize : List Nat → List Nat)
    (std : ∀ xs, (normalize xs).Pairwise (· < ·) ∧ ∀ i, i ∈ normalize xs ↔ i ∈ xs) :
    let a := table r seed step 0
    let n := Product.size a.p
    (∀ p ∈ ps, rankContract n p (resolve n p)) →
    ((prepare a ps resolve normalize).any (fun out =>
      contains search out (fun i => Axes.tick a (Product.decode a.p i)) seed) = true ↔
        synchronized seed ps (period r seed step 0)) := by
  intro a n h
  have cap := (table_capacity r seed step 0 hours minutes seconds).2.2.2.2
  have full : Axes.ticks a = period r seed step 0 :=
    Clipping.exact r seed step 0 hs hp hours minutes seconds
  rw [prepare_size]
  split
  · rename_i empty
    rw [← full]
    simp [Axes.ticks,empty,synchronized]
  · have ord : (Axes.ticks a).Pairwise (· < ·) := by
      rw [full]
      exact Candidates.strict _ _ _ _
    rw [← full]
    exact dispatch search binary n cap ps _ (collection n ps resolve normalize h std) _ ord seed

end Occura.Positions
