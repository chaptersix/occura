import DecimalUnit
import ClockSelector

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.ClockSelector
noncomputable section
open BasicUTC
set_option maxRecDepth 8192

abbrev Byte := Fin 256
abbrev codes (xs : List Byte) := xs.map Fin.val

def pad : List Byte → Option (Byte × Byte)
  | [b] => some (48,b)
  | [a,b] => some (a,b)
  | _ => none

def classify (p : Part) (n : Nat) : Outcome :=
  if n > limit p then .invalid else if n = 60 then .leap else .value n

def readResult (p : Part) : Val → Option Outcome
  | .optionVal none => some .invalid
  | .optionVal (some (.scalar s)) => some (classify p (decodeScalar s).toNat)
  | _ => none

def call (a b : Byte) (v : Val) :=
  BehaviorV2 Decimal.prog {args := [Decimal.byte a.val,Decimal.byte b.val]}
    (.returned ⟨v,⟨[]⟩⟩)

/-- The slice match and diagnostic mapping are modeled. The decimal
    computation is a return of the actual captured MIR body. -/
def Adapter (p : Part) (xs : List Byte) (out : Outcome) :=
  match pad xs with
  | none => out = Outcome.invalid
  | some (a,b) => ∃ v, call a b v ∧ readResult p v = some out

theorem pairExact (p : Part) (a b : Byte) (out : Outcome) :
    (∃ v, call a b v ∧ readResult p v = some out) ↔
      parse p [a.val,b.val] = out := by
  obtain ⟨_,_,_,dec,beh⟩ := Decimal.decimalPair a.val b.val a.isLt b.isLt
  have exactCall : ∀ v, call a b v ↔ v = Decimal.result a.val b.val := by
    intro v
    unfold call
    rw [beh]
    simp [Decimal.result]
  simp only [exactCall,exists_eq_left]
  by_cases h : digit a.val ∧ digit b.val
  · simp [Decimal.result,h,Decimal.success,Decimal.byte,readResult,dec h.1 h.2,
          parse,number,classify]
  · simp [Decimal.result,h,readResult,parse,number]

theorem adapterExact (p : Part) (xs : List Byte) (out : Outcome) :
    Adapter p xs out ↔ parse p (codes xs) = out := by
  match xs with
  | [] => exact eq_comm
  | [b] =>
    change (∃ v, call 48 b v ∧ readResult p v = some out) ↔ _
    rw [pairExact]
    change parse p [48,b.val] = out ↔ parse p [b.val] = out
    simp [parse,number,show digit 48 by decide,pair]
  | [a,b] => exact pairExact p a b out
  | _::_::_::_ => exact eq_comm

#print axioms adapterExact
end
end Occura.ClockSelector
