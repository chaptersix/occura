import DecimalUnit
import Anneal.MirWp.ProofErgonomics

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Field
noncomputable section
set_option maxRecDepth 16384
set_option maxHeartbeats 1200000

abbrev Bytes := Fin 15 → Fin 256
abbrev body := Captured.body_1
abbrev prog := entryProgForBody Captured.program 1
abbrev octet (x : Fin 256) := Decimal.byte x.val
abbrev array (f : Bytes) := Val.array ((List.ofFn f).map octet)
abbrev locals (f : Bytes) := initLocalsLoop body [array f] 0 body.locals
abbrev state (f : Bytes) (b i : Nat) := mkState b i (locals f) 1
abbrev query (f : Bytes) : Query := {args := [array f]}

theorem bytesValid (xs : List (Fin 256)) :
    checkValUniformV2 (fun v => checkValV2 v Decimal.ty) (xs.map octet) = true := by
  induction xs with
  | nil => rfl
  | cons x xs ih =>
    rw [List.map_cons,checkValUniformV2,ih]
    exact Bool.and_eq_true_iff.mpr ⟨Decimal.valid x.val x.isLt,rfl⟩

theorem entry (f : Bytes) : initStateV2 prog (query f) = .ok (state f 0 0) := by
  have ok : checkValV2 (array f) (.array Decimal.ty 15) = true := by
    unfold array
    rw [checkValV2,List.length_map,List.length_ofFn,bytesValid]
    rfl
  have hc : checkArgsMatchV2 [array f] [.array Decimal.ty 15] = true :=
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,ok,rfl⟩
  exact initStateV2_ok_of (p := prog) (q := query f)
    (body := body) rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl hc rfl rfl

abbrev targets : SwitchTargets := ⟨[(84#128,2),(116#128,2)],1⟩
def separator (x : Fin 256) := x.val = 84 ∨ x.val = 116
instance (x : Fin 256) : Decidable (separator x) := by unfold separator; infer_instance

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
  refine .step (s' := state f 0 1) rfl ?_
  refine .step ?_ (.refl _)
  exact evalStepV2_switchInt_scalar (body := body) (bb := body.basicBlocks.get ⟨0,by decide⟩)
    (discr := .copy ⟨1,[.constantIndex 8 15 false]⟩)
    (sv := ⟨.i8,false,BitVec.ofNat 128 (f 8).val⟩) (targets := targets)
    rfl rfl rfl rfl rfl rfl (branch (f 8))

/-- The separator is checked before any calls to decimal_pair. No
    restrictions are imposed on the fourteen other bytes. -/
theorem badSeparator (f : Bytes) (h : ¬ separator (f 8)) :
    WellFormedV2 prog (query f) ∧
    ∀ o, BehaviorV2 prog (query f) o ↔ o = .returned ⟨.adtVal 0 (.tuple []),⟨[]⟩⟩ := by
  have init := entry f
  have steps := dispatch f
  rw [ite_eq_right h] at steps
  have run : RunsV2 prog (fun o => o = .returned ⟨.adtVal 0 (.tuple []),⟨[]⟩⟩)
      (state f 0 0) := runsToV2_runsV2 steps ⟨3,rfl⟩
  obtain ⟨safe,ret⟩ := wellFormed_and_behaviorV2_of_runsV2 init run
  refine ⟨safe, fun _ => ⟨behaviorV2_eq_of_runsV2 init run,?_⟩⟩
  rintro rfl
  exact ret

#print axioms dispatch
#print axioms badSeparator
end
end Occura.Field
