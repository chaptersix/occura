import DecimalUnit
import ClockStatus

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.ClockSelector
noncomputable section
open BasicUTC
set_option maxRecDepth 8192

abbrev codes (xs : List Byte) := xs.map Fin.val

def pad : List Byte → Option (Byte × Byte)
  | [b] => some (48,b)
  | [a,b] => some (a,b)
  | _ => none

def call (a b : Byte) (v : Val) :=
  BehaviorV2 Decimal.prog {args := [Decimal.byte a.val,Decimal.byte b.val]}
    (.returned ⟨v,⟨[]⟩⟩)

def fromTag (n : Nat) : Nat → Option Outcome
  | 0 => some (.value n)
  | 1 => some .invalid
  | 2 => some .leap
  | _ => none

def readResult (p : Part) (v : Val) (out : Outcome) : Prop :=
  match v with
  | .optionVal none => out = Outcome.invalid
  | .optionVal (some value) =>
    ∃ (n : Byte) (t : Nat), value = Decimal.byte n ∧
      BehaviorV2 Status.prog (Status.query n (Status.bound p))
        (.returned ⟨Status.tag t,⟨[]⟩⟩) ∧ fromTag n t = some out
  | _ => False

theorem tagClassify (p : Part) (n : Nat) :
    fromTag n (Status.code (classify p n)) = some (classify p n) := by
  unfold classify
  split
  · rfl
  split <;> rfl

theorem checkedValue (p : Part) (n : Nat) (hn : n < 256) (out : Outcome) :
    readResult p (.optionVal (some (Decimal.byte n))) out ↔ classify p n = out := by
  constructor
  · rintro ⟨x,t,same,run,h⟩
    have eq : n = x.val := by
      have d := congrArg (fun v => match v with
        | Val.scalar s => decodeScalar s
        | _ => 0) same
      simp [Decimal.decode n hn,Decimal.decode x x.isLt] at d
      omega
    have ret := ((Status.clockStatus p x).2 _).mp run
    simp only [Status.tag] at ret
    cases ret
    rw [eq]
    rw [tagClassify] at h
    exact Option.some.inj h
  · rintro rfl
    refine ⟨⟨n,hn⟩,_,rfl,((Status.clockStatus p ⟨n,hn⟩).2 _).mpr rfl,?_⟩
    exact tagClassify p n

/-- The slice match, handoff and diagnostic mapping are modeled. Both
    the decimal decode and status decision use captured MIR returns. -/
def Adapter (p : Part) (xs : List Byte) (out : Outcome) :=
  match pad xs with
  | none => out = Outcome.invalid
  | some (a,b) => ∃ v, call a b v ∧ readResult p v out

theorem pairExact (p : Part) (a b : Byte) (out : Outcome) :
    (∃ v, call a b v ∧ readResult p v out) ↔
      parse p [a.val,b.val] = out := by
  obtain ⟨_,_,_,_,beh⟩ := Decimal.decimalPair a.val b.val a.isLt b.isLt
  have exactCall : ∀ v, call a b v ↔ v = Decimal.result a.val b.val := by
    intro v
    unfold call
    rw [beh]
    simp [Decimal.result]
  simp only [exactCall,exists_eq_left]
  by_cases h : digit a.val ∧ digit b.val
  · have small := (decimal _ _ h.1 h.2).1
    simp only [Decimal.result,ite_eq_left h,Decimal.success]
    rw [checkedValue p _ (by omega)]
    simp [parse,number,h,classify]
  · simp [Decimal.result,h,readResult,parse,number,eq_comm]

theorem adapterExact (p : Part) (xs : List Byte) (out : Outcome) :
    Adapter p xs out ↔ parse p (codes xs) = out := by
  match xs with
  | [] => exact eq_comm
  | [b] =>
    change (∃ v, call 48 b v ∧ readResult p v out) ↔ _
    rw [pairExact]
    change parse p [48,b.val] = out ↔ parse p [b.val] = out
    simp [parse,number,show digit 48 by decide,pair]
  | [a,b] => exact pairExact p a b out
  | _::_::_::_ => exact eq_comm

#print axioms adapterExact
end
end Occura.ClockSelector
