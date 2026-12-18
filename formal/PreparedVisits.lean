import ParsedEvaluation
import BudgetQuery

namespace Occura.PreparedVisits
open Candidates Positions ParsedEvaluation StartRule Debit BudgetQuery

/-- Contract for the standard sort and dedup operations on translated ranks. -/
def Sorted (sort : List Nat → List Nat) :=
  ∀ xs, (sort xs).Pairwise (· < ·) ∧ ∀ i, i ∈ sort xs ↔ i ∈ xs

def rank (size : Nat) (p : Int) : Option Nat :=
  let j := Periods.index p size
  if 0 ≤ j ∧ j < size then some j.toNat else none

theorem translation (size : Nat) (p : Int) : rankContract size p (rank size p) := by
  unfold rankContract rank
  dsimp only
  constructor
  · intro i hi
    split at hi <;> simp_all <;> omega
  · intro i hi
    rw [← Periods.rank_iff p i size (by omega)]
    split <;> simp <;> omega

/-- Read the prepared product in iterator order, including the fallback
    index used when no position selector was supplied. -/
def read (a : Axes.Table) (ps : List Int) (sort : List Nat → List Nat) : List Int :=
  match prepare a ps rank sort with
  | none => []
  | some (stored,n) => (List.range n).map fun j =>
    Axes.tick a (Product.decode a.p (stored[j]?.getD j))

theorem read_exact (a : Axes.Table) (ps : List Int) (sort : List Nat → List Nat)
    (std : Sorted sort) :
    read a ps sort = Denotation.select ps (Axes.ticks a) := by
  rw [read,prepare_size]
  by_cases empty : Product.size a.p = 0
  · simp [Axes.ticks,empty,Denotation.select,Periods.enumerate]
  · rw [ite_eq_right empty]
    exact collection_reads _ ps _ (collection (Product.size a.p) ps rank sort
      (fun p _ => translation _ p) std) (fun i => Axes.tick a (Product.decode a.p i))

noncomputable def stream (r : Input) (ps : List Int) (sort : List Nat → List Nat)
    (indices : List Nat) :=
  let s := indexedFields r
  indices.flatMap fun i =>
    Debit.period (max 0 (bounds s r.seed r.interval i).1)
      (read (table s r.seed r.interval i) ps sort)

theorem slots_exact (b : RuleShape.Basis) (seed : Int) (text : RawRule.Bytes) (r : Input)
    (h : ready b seed text r) (low : 0 ≤ seed)
    (ps : List Int) (same : Normalization.same ps r.positions)
    (sort : List Nat → List Nat) (std : Sorted sort) (indices : List Nat)
    (ctx : ParsedEvaluation.Context) :
    stream r ps sort indices =
      visits r.fields (base r ctx.resolve ctx.additions ctx.exclusions) r.interval indices := by
  have hs : 0 ≤ r.seed := by
    obtain ⟨_,_,_,_,rfl⟩ := h
    exact low
  have eq := equivalent _ _ _ _ h
  unfold stream visits
  dsimp only [base]
  apply congrArg (fun f : Nat → List Slot => indices.flatMap f)
  funext i
  have full : Axes.ticks (table (indexedFields r) r.seed r.interval i) =
      Candidates.period (indexedFields r) r.seed r.interval i :=
    Clipping.exact _ _ _ _ hs (interval _ _ _ _ h).1 (clean _ 24) (clean _ 60) (clean _ 60)
  rw [read_exact _ _ _ std,full,← Normalization.period_same eq,
    Normalization.positions_same same]
  rfl

/-- An explicit position list caps the number of reads, even when several
    signed positions name the same candidate. -/
def width (ps : List Int) : Nat :=
  if ps = [] then 31622400 else min ps.length 31622400

theorem read_bound (a : Axes.Table) (cap : Product.size a.p ≤ 31622400)
    (ps : List Int) (sort : List Nat → List Nat) (std : Sorted sort) :
    (read a ps sort).length ≤ width ps := by
  have all : (read a ps sort).length ≤ 31622400 := by
    rw [read_exact _ _ _ std]
    unfold Denotation.select Periods.enumerate
    apply Nat.le_trans (List.length_filterMap_le _ _)
    apply Nat.le_trans (List.length_filter_le _ _)
    simpa [Axes.ticks] using cap
  unfold width
  split
  · exact all
  rename_i somePos
  refine Nat.le_min.mpr ⟨?_,all⟩
  rw [read,prepare_size]
  by_cases empty : Product.size a.p = 0
  · simp [empty]
  let xs := ps.filterMap (rank (Product.size a.p))
  have nd : (sort xs).Nodup := (std xs).1.imp Nat.ne_of_lt
  have sub : sort xs ⊆ xs := fun {i} hi => ((std xs).2 i).mp hi
  simp only [ite_eq_right empty,collectPositions,ite_eq_right somePos,List.length_map,List.length_range]
  exact Nat.le_trans (nd.length_le_of_subset sub) (List.length_filterMap_le _ _)

theorem stream_bound (r : Input) (ps : List Int) (sort : List Nat → List Nat)
    (std : Sorted sort) (indices : List Nat) :
    (stream r ps sort indices).length ≤ indices.length * width ps := by
  induction indices with
  | nil => simp [stream]
  | cons i is ih =>
    have cap := (table_capacity (indexedFields r) r.seed r.interval i
      (clean _ 24) (clean _ 60) (clean _ 60)).2.2.2.2
    have one : 1 ≤ width ps := by cases ps <;> simp [width] <;> omega
    simp only [stream,List.flatMap_cons,List.length_append,period_cost,List.length_cons,
      Nat.succ_mul] at ih ⊢
    have := read_bound _ cap ps sort std
    omega

theorem trace_bound (c : Debit.Context) (ss : List Slot) (quota : Nat) (kept : List Int) :
    (Debit.trace c ss quota kept).length ≤ ss.length := by
  induction ss generalizing quota kept with
  | nil => simp [Debit.trace]
  | cons s ss ih =>
    rw [Debit.trace.eq_def]
    dsimp only
    cases Debit.step c s quota kept <;> simp [ih]

/-- Swapping in prepared iteration preserves the entire budgeted result,
    including error precedence, for every observation policy and initial set. -/
theorem execution (b : RuleShape.Basis) (seed : Int) (text : RawRule.Bytes) (r : Input)
    (h : ready b seed text r) (low : 0 ≤ seed)
    (ps : List Int) (same : Normalization.same ps r.positions)
    (sort : List Nat → List Nat) (std : Sorted sort) (indices : List Nat)
    (ctx : ParsedEvaluation.Context) (c : Debit.Context) (quota : Nat) (xs : List Int) (w : Nat) :
    let ss := stream r ps sort indices
    let reference := visits r.fields (base r ctx.resolve ctx.additions ctx.exclusions) r.interval indices
    preload c ss quota xs [] w = preload c reference quota xs [] w ∧
    (xs.length + indices.length * width ps ≤ w → preload c reference quota xs [] w ≠ .budget) := by
  intro ss reference
  have eq : ss = reference := slots_exact b seed text r h low ps same sort std indices ctx
  rw [← eq]
  refine ⟨rfl,?_⟩
  intro enough
  rw [ne_eq,full_threshold]
  have length : ss.length ≤ indices.length * width ps := stream_bound r ps sort std indices
  have := trace_bound c ss quota xs
  omega

end Occura.PreparedVisits
