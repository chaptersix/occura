import Captured
import Resolution
import ZoneTable

namespace Occura.PolicyCapture
open Trusted.MirAst Resolution
set_option maxRecDepth 8192
set_option maxHeartbeats 2000000

/- Value-level projection of the captured, call-free enum dispatch.
   Fields are symbolic indices, so no sampling of timestamp values is
   needed. Assume typed, initialized inputs and ordinary enum layouts.
   This does not model the frame, byte representation or move validity. -/
inductive Value where
  | tag (n : Nat)
  | field (i : Nat)
  | variant (tag : Nat) (fields : List Value)

abbrev Env := Nat → Option Value
structure Args where
  mapping : Nat
  gap : Nat
  fold : Nat

def readPlace (a : Args) (env : Env) : Place → Option Value
  | ⟨i,[]⟩ => env i
  | ⟨2,[.downcast v,.field i _]⟩ => if v = a.mapping then some (.field i) else none
  | _ => none

def operand (a : Args) (env : Env) : Operand → Option Value
  | .copy p | .move p => readPlace a env p
  | _ => none

def rhs (a : Args) (env : Env) : Rvalue → Option Value
  | .discriminant ⟨2,[]⟩ => some (.tag a.mapping)
  | .discriminant ⟨1,[.field 0 _]⟩ => some (.tag a.gap)
  | .discriminant ⟨1,[.field 1 _]⟩ => some (.tag a.fold)
  | .use op => operand a env op
  | .aggregateAdtEnum _ v fields => (fields.mapM (operand a env)).map (.variant v)
  | _ => none

def statement (a : Args) (env : Env) : StatementKind → Option Env
  | .assign ⟨i,[]⟩ r => do
    let v ← rhs a env r
    return fun j => if i = j then some v else env j
  | .storageLive i | .storageDead i => some fun j => if i = j then none else env j
  | .nop | .placeMention _ => some env
  | _ => none

def execute (a : Args) : Nat → Nat → Env → Option Value
  | 0, _, _ => none
  | fuel+1, pc, env => do
    let b ← Captured.body_0.basicBlocks[pc]?
    let env ← b.statements.foldlM (statement a) env
    match b.terminator with
    | .goto j => execute a fuel j env
    | .switchInt op targets =>
      let .tag n ← operand a env op | none
      let j := (targets.branches.lookup (BitVec.ofNat 128 n)).getD targets.otherwise
      execute a fuel j env
    | .return_ => env 0
    | _ => none

def gap : Gap → Nat
  | .skip => 0 | .forward => 1 | .backward => 2 | .boundary => 3 | .reject => 4

def fold : Fold → Nat
  | .earlier => 0 | .later => 1 | .both => 2 | .skip => 3 | .reject => 4

def dispatch (g : Gap) (f : Fold) (m : Nat) :=
  execute ⟨m,gap g,fold f⟩ 6 0 (fun _ => none)

def decode (fields : List Int) : Option Value → Option Resolution.Result
  | some (.variant 0 [.variant 0 []]) => some (.ok [])
  | some (.variant 0 [.variant 1 [.field i]]) => do
    let x ← fields[i]?
    return .ok [x]
  | some (.variant 0 [.variant 2 [.field i,.field j]]) => do
    let x ← fields[i]?
    let y ← fields[j]?
    return .ok [x,y]
  | some (.variant 1 [.variant 0 []]) => some (.error .missing)
  | some (.variant 1 [.variant 1 []]) => some (.error .repeated)
  | _ => none

theorem unique (g : Gap) (f : Fold) (x : Int) :
    decode [x] (dispatch g f 0) = some (.ok [x]) := by rfl

theorem missing (g : Gap) (f : Fold) (x t y : Int) :
    decode [x,t,y] (dispatch g f 1) = some (match g with
      | .skip => .ok [] | .forward => .ok [y] | .backward => .ok [x]
      | .boundary => .ok [t] | .reject => .error .missing) := by
  cases g <;> rfl

theorem repeated (g : Gap) (f : Fold) (x y : Int) :
    decode [x,y] (dispatch g f 2) = some (match f with
      | .earlier => .ok [x] | .later => .ok [y] | .both => .ok [x,y]
      | .skip => .ok [] | .reject => .error .repeated) := by
  cases f <;> rfl

/-- The caller supplies the inverse classification and fields in Mapping
    declaration order. Every path returns within six captured blocks. -/
def observed (g : Gap) (f : Fold) (t a b l : Int) :=
  if l-a < t then
    if l-b < t then decode [l-a] (dispatch g f 0)
    else decode [l-a,l-b] (dispatch g f 2)
  else if l-b < t then decode [l-b,t,l-a] (dispatch g f 1)
  else decode [l-b] (dispatch g f 0)

theorem agreement (g : Gap) (f : Fold) (t a b l : Int) :
    observed g f t a b l = some (resolve g f t a b l) := by
  unfold observed resolve
  split <;> split
  · exact unique _ _ _
  · exact repeated _ _ _ _
  · exact missing _ _ _ _ _
  · exact unique _ _ _

def applyMapping (g : Gap) (f : Fold) : Transitions.Mapping → Option Resolution.Result
  | .unique x => decode [x] (dispatch g f 0)
  | .gap x t y => decode [x,t,y] (dispatch g f 1)
  | .overlap x y => decode [x,y] (dispatch g f 2)

/-- The Kani oracle uses the interval form. Its Rust translation and
    the encoding of Mapping are trusted across the tool boundary. -/
theorem interval_agreement (g : Gap) (f : Fold) (t a b l : Int)
    (civil : 0 ≤ l ∧ l < 315537897600)
    (old : -2147483648 ≤ a ∧ a ≤ 2147483647)
    (new : -2147483648 ≤ b ∧ b ≤ 2147483647) :
    Transitions.representable l a b ∧
    applyMapping g f (Transitions.intervalMapping l t a b) = some (resolve g f t a b l) := by
  refine ⟨Transitions.civil_images l a b civil old new,?_⟩
  rw [Transitions.interval_inverse,← agreement]
  unfold Transitions.inverseMapping observed
  split <;> split <;> rfl

open ZoneTable

/-- Lookup by the returned slice index, including the constant tail. -/
def indexed (g : Gap) (f : Fold) (l a : Int) (cs : List Change) (i : Nat) :=
  let old := previous a cs i
  match cs[i]? with
  | none => applyMapping g f (.unique (l-old))
  | some c => applyMapping g f (Transitions.intervalMapping l c.atUtc old c.offset)

theorem indexed_project (g : Gap) (f : Fold) (l a : Int) (cs : List Change) (i : Nat)
    (civil : 0 ≤ l ∧ l < 315537897600)
    (ha : valid a) (hc : ∀ c ∈ cs, valid c.offset) (h : partition cs l i) :
    indexed g f l a cs i = some (project g f l a cs) := by
  induction cs generalizing a i with
  | nil =>
    have : i = 0 := Nat.eq_zero_of_le_zero h.1
    subst i
    exact unique g f (l-a)
  | cons c cs ih =>
    obtain ⟨head,tail⟩ := List.forall_mem_cons.mp hc
    cases i with
    | zero =>
      have late : ¬ c.atUtc ≤ l-86400 := mt (h.2 0 c rfl).mpr (Nat.lt_irrefl 0)
      rw [project,ite_eq_right late]
      unfold valid at head ha
      exact (interval_agreement g f c.atUtc a c.offset l civil (by omega) (by omega)).2
    | succ i =>
      obtain ⟨early,rest⟩ := partition_tail c cs l i h
      rw [project,ite_eq_left early,← ih _ i head tail rest]
      have prev : previous a (c::cs) (i+1) = previous c.offset cs i := by
        cases i with
        | zero => rfl
        | succ j =>
          obtain ⟨d,hd,_⟩ := predecessor cs l j rest
          simp [previous,hd]
      simp only [indexed,prev,List.getElem?_cons_succ]

theorem table_agreement (g : Gap) (f : Fold) (l a : Int) (cs : List Change) (i : Nat)
    (civil : 0 ≤ l ∧ l < 315537897600)
    (ha : valid a) (hc : ∀ c ∈ cs, valid c.offset) (spacing : adjacent cs)
    (h : partition cs l i) :
    -9223372036854775808 ≤ l-86400 ∧ l-86400 ≤ 9223372036854775807 ∧
    Transitions.representable l (previous a cs i) ((cs[i]?.map Change.offset).getD a) ∧
    indexed g f l a cs i = some (localScan g f l a cs) := by
  have old := previous_valid a l cs i ha hc h
  unfold valid at old
  have nextValid : valid ((cs[i]?.map Change.offset).getD a) := by
    cases he : cs[i]? with
    | none => exact ha
    | some d => exact hc d (List.mem_of_getElem? he)
  unfold valid at nextValid
  refine ⟨by omega,by omega,Transitions.civil_images _ _ _ civil (by omega) (by omega),?_⟩
  rw [indexed_project g f l a cs i civil ha hc h,scan_exact g f l a cs ha hc (from_adjacent cs spacing)]

#print axioms Occura.PolicyCapture.agreement
#print axioms Occura.PolicyCapture.interval_agreement
#print axioms Occura.PolicyCapture.table_agreement
end Occura.PolicyCapture
