import ParserEdges
import ParserFrame
import DecimalUnit
import Anneal.MirWp.ProofErgonomics

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Field
noncomputable section
/-- Keep a single execution proof for standalone and parser-owned calls. -/
class inductive Mode where
  | direct
  | nested (source : Val)

variable [mode : Mode]
set_option maxRecDepth 16384
set_option maxHeartbeats 1200000

abbrev Bytes := Fin 15 → Fin 256
abbrev body := Captured.body_6
abbrev ctx [m : Mode] : ParserFrame.Context := match m with
  | .direct => ⟨6,6,none,none,[]⟩
  | .nested f => Parser.decodeCtx f
abbrev prog := ParserFrame.prog ctx
abbrev octet (x : Fin 256) := Decimal.byte x.val
abbrev array (f : Bytes) := Val.array ((List.ofFn f).map octet)
abbrev locals (f : Bytes) := initLocalsLoop body [array f] 0 body.locals
abbrev state (f : Bytes) (b i : Nat) := ParserFrame.state ctx b i (locals f)
abbrev query (f : Bytes) : Query := {args := [array f]}

omit mode in
theorem bytesValid (xs : List (Fin 256)) :
    checkValUniformV2 (fun v => checkValV2 v Decimal.ty) (xs.map octet) = true := by
  induction xs with
  | nil => rfl
  | cons x xs ih =>
    rw [List.map_cons,checkValUniformV2,ih]
    exact Bool.and_eq_true_iff.mpr ⟨Decimal.valid x.val x.isLt,rfl⟩

omit mode in
theorem entry (f : Bytes) : initStateV2 (@prog .direct) (query f) = .ok (@state .direct f 0 0) := by
  have ok : checkValV2 (array f) (.array Decimal.ty 15) = true := by
    unfold array
    rw [checkValV2,List.length_map,List.length_ofFn,bytesValid]
    rfl
  have hc : checkArgsMatchV2 [array f] [.array Decimal.ty 15] = true :=
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,ok,rfl⟩
  exact initStateV2_ok_of (p := @prog .direct) (q := query f)
    (body := body) rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl hc rfl rfl

abbrev targets : SwitchTargets := ⟨[(84#128,2),(116#128,2)],1⟩
def separator (x : Fin 256) := x.val = 84 ∨ x.val = 116
instance (x : Fin 256) : Decidable (separator x) := by unfold separator; infer_instance

omit mode in
theorem branch (x : Fin 256) :
    evalSwitchBranches .i8 (BitVec.ofNat 128 x.val) targets.otherwise targets.branches =
      .ok (if separator x then 2 else 1) := by
  have small : (BitVec.ofNat 128 x.val).toNat < 256 := by rw [BitVec.toNat_ofNat]; omega
  have trunc := truncateBits_of_toNat_lt (w := .i8) small
  simp only [evalSwitchBranches,trunc,
    show truncateBits .i8 84#128 = 84#128 from rfl,
    show truncateBits .i8 116#128 = 116#128 from rfl, bne_self_eq_false,
    Bool.false_eq_true, ↓reduceIte, beq_iff_eq, separator]
  have eq (k : Nat) (hk : k < 256) : BitVec.ofNat 128 x.val = BitVec.ofNat 128 k ↔ x.val = k := by
    constructor
    · intro h
      have n := congrArg BitVec.toNat h
      simp only [BitVec.toNat_ofNat] at n
      omega
    · intro h; rw [h]
  simp only [eq 84 (by decide), eq 116 (by decide)]
  split <;> split <;> simp_all

theorem dispatch (f : Bytes) :
    RunsToV2 prog (state f 0 0) (state f (if separator (f 8) then 2 else 1) 0) := by
  refine .step (s' := state f 0 1) (by cases mode <;> rfl) ?_
  refine .step ?_ (.refl _)
  exact evalStepV2_switchInt_scalar_callers (f := ParserFrame.frame ctx 0 1 (locals f)) (body := body) (bb := body.basicBlocks.get ⟨0,by decide⟩)
    (discr := .copy ⟨1,[.constantIndex 8 15 false]⟩)
    (sv := ⟨.i8,false,BitVec.ofNat 128 (f 8).val⟩) (targets := targets)
    (by cases mode <;> rfl) rfl rfl rfl rfl rfl (branch (f 8))

/-- A normal return either ends the query or resumes the suspended parser. -/
def Result [m : Mode] (v : Val) (s : State) : Prop :=
  match m with
  | .direct => RunsV2 (@prog .direct) (fun o => o = .returned ⟨v,⟨[]⟩⟩) s
  | .nested source => RunsToV2 Parser.prog s (Parser.decoded source v)

theorem prepend {a b : State} {v : Val} (path : RunsToV2 prog a b)
    (rest : Result v b) : Result v a := by
  cases mode
  · exact runsToV2_runsV2 path rest
  · exact runsToV2_trans path rest

theorem badSeparator (f : Bytes) (h : ¬ separator (f 8)) :
    Result (.adtVal 0 (.tuple [])) (state f 0 0) := by
  have steps := dispatch f
  rw [ite_eq_right h] at steps
  apply prepend steps
  cases mode
  · exact ⟨3,rfl⟩
  · exact ParserFrame.advance (c := Parser.ctx) 3 _ rfl (.refl _)

#print axioms badSeparator
#print axioms dispatch
end
end Occura.Field
