import Captured
import Wide
import Clock
import Anneal.MirWp.V2StepShield

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp Occura.Wide
namespace Occura.Unix
noncomputable section
set_option maxRecDepth 8192

abbrev prog := Captured.program
abbrev body := Captured.body_0
abbrev put (v : Val) := LocalSlot.immediate (some v)
abbrev empty := LocalSlot.immediate none
abbrev instant (t : Int) := Val.tuple [val t]
abbrev ty := MirTy.int .i64 true
abbrev result (x : Int) := Val.tuple [val x,.bool false]
abbrev epoch := Operand.constant ⟨ty,.scalar (BitVec.ofNat 128 62135596800)⟩
abbrev state (b i : Nat) (ls : List LocalSlot) := mkState b i ls 0
abbrev start (t : Int) := [empty,put (instant t),LocalSlot.dead,empty]
abbrev live (t : Int) := [empty,put (instant t),empty,empty]
abbrev loaded (t : Int) := [empty,put (instant t),put (val t),empty]

theorem valid (x : Int) : checkValV2 (val x) ty = true :=
  checkValV2_int_iff.mpr ⟨_,rfl,truncateBits_idem _ _⟩

theorem initialized (t : Int) :
    initStateV2 prog {args := [instant t]} = .ok (state 0 0 (start t)) := by
  have ok : checkValV2 (instant t) Captured.ty_0 = true := by
    change checkValV2 (val t) ty && true = true
    rw [valid]
    rfl
  have check : checkArgsMatchV2 [instant t] [Captured.ty_0] = true :=
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,ok,rfl⟩
  exact initStateV2_ok_of (p := prog) (q := {args := [instant t]})
    (body := body) rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl check rfl rfl

theorem run (t : Int) (ht : Clock.domain t) :
    RunsV2 prog (fun o => o = .returned ⟨val (t - Clock.epoch),⟨[]⟩⟩) (state 0 0 (start t)) := by
  let z := t - Clock.epoch
  have safe := Clock.unix_safe t ht
  have op := checked t Clock.epoch z ⟨safe.2.2.1,safe.2.2.2.1⟩ (by decide)
    ⟨safe.1,safe.2.1⟩ .subWithOverflow (.inr (.inl ⟨rfl,rfl⟩))
  let bb := body.basicBlocks.get ⟨0,by decide⟩
  refine runsV2_step (s' := state 0 1 (live t)) rfl ?_
  refine runsV2_step (s' := state 0 2 (loaded t)) ?_ ?_
  · exact evalStepV2_assign_local_callers (f := ⟨0,0,1,live t,none,none,none⟩)
      (body := body) (bb := bb) (lid := 2) (ty := ty)
      (rv := .use (.copy ⟨1,[.field 0 ty]⟩)) (l1 := live t) (l2 := loaded t)
      (v := val t) (m1 := entryMemory) (m2 := entryMemory) rfl rfl rfl rfl rfl
      (writePlaceDestV2_immediate_ok (valid _) (oldOpt := none) rfl rfl) rfl
  let done := (loaded t).set 3 (put (result z))
  have pair : checkValV2 (result z) (.tuple [ty,.bool]) = true := by
    change checkValV2 (val z) ty && true = true
    rw [valid]
    rfl
  refine runsV2_step (s' := state 0 3 done) ?_ ?_
  · refine evalStepV2_assign_local_callers (f := ⟨0,0,2,loaded t,none,none,none⟩)
      (body := body) (bb := bb) (lid := 3) (ty := .tuple [ty,.bool])
      (rv := .binaryOp .subWithOverflow (.copy ⟨2,[]⟩) epoch)
      (l1 := loaded t) (l2 := done) (v := result z) (m1 := entryMemory) (m2 := entryMemory)
      rfl rfl rfl rfl ?_ (writePlaceDestV2_immediate_ok pair (oldOpt := none) rfl rfl) rfl
    have left : evalPrimitiveOperandV2 body.locals (loaded t) entryMemory (.copy ⟨2,[]⟩) =
      .ok (val t,loaded t,entryMemory) := rfl
    have right : evalPrimitiveOperandV2 body.locals (loaded t) entryMemory epoch =
      .ok (val Clock.epoch,loaded t,entryMemory) := rfl
    delta evalRvalueV2
    dsimp only
    rw [left]
    dsimp only
    rw [right]
    dsimp only
    rw [op]
  let moved := (loaded t).set 3 (.partialTuple [some (val z),none])
  refine runsV2_step (s' := state 1 0 moved) rfl ?_
  refine runsV2_step (s' := state 1 1 ((loaded t).set 0 (put (val z)))) ?_ ?_
  · exact evalStepV2_assign_local_callers (f := ⟨0,1,0,moved,none,none,none⟩)
      (body := body) (bb := body.basicBlocks.get ⟨1,by decide⟩) (lid := 0) (ty := ty)
      (rv := .use (.move ⟨3,[.field 0 ty]⟩)) (l1 := loaded t)
      (l2 := (loaded t).set 0 (put (val z))) (v := val z)
      (m1 := entryMemory) (m2 := entryMemory) rfl rfl rfl rfl rfl
      (writePlaceDestV2_immediate_ok (valid _) (oldOpt := none) rfl rfl) rfl
  exact ⟨2,rfl⟩

/-- Whole-second domain of Instant, with exact signed decoding at both ends. -/
theorem unixSeconds (t : Int) (ht : Clock.domain t) :
    let q : Query := {args := [instant t]}
    WellFormedV2 prog q ∧ decodeScalar (scalar t) = t ∧
      decodeScalar (scalar (t - Clock.epoch)) + Clock.epoch = t ∧
      ∀ o, BehaviorV2 prog q o ↔
        o = .returned ⟨val (t - Clock.epoch),⟨[]⟩⟩ := by
  have init := initialized t
  have exec := run t ht
  have bounds := Clock.unix_safe t ht
  obtain ⟨safe, ret⟩ := wellFormed_and_behaviorV2_of_runsV2 init exec
  refine ⟨safe, decode t ⟨bounds.2.2.1,bounds.2.2.2.1⟩, ?_,
    fun _ => ⟨behaviorV2_eq_of_runsV2 init exec, ?_⟩⟩
  · rw [decode _ ⟨bounds.1,bounds.2.1⟩]
    exact bounds.2.2.2.2
  · rintro rfl
    exact ret

#print axioms unixSeconds
end
end Occura.Unix
