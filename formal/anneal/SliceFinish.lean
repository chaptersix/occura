import SliceCalls

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Positive.Slice
noncomputable section
open ParserFrame (put dead advance)
open Mir.Finish (result someWord unsigned)
set_option maxRecDepth 8192
set_option maxHeartbeats 800000

abbrev finalSlot (a : Nat) := (Mir.Finish.base a).set 0 (put (result a))
abbrev resumed (bs : Bytes) (a : Nat) (old : Option Val) :=
  (finalLocals bs a old).set 24 (put (result a))

theorem evaluateFinish (bs : Bytes) (a : Nat) (old : Option Val) (ha : a ≤ upper) :
    RunsToV2 prog (inFinish bs a old 0 0 (Mir.Finish.base a))
      (inFinish bs a old 3 1 (finalSlot a)) := by
  let f := some (finishCaller bs a old)
  apply runsToV2_trans (Mir.Finish.checkZero f (caller bs) (mem bs) a ha)
  unfold finalSlot result
  by_cases zero : a = 0
  · rw [decide_eq_true zero,ite_eq_left zero]
    exact advance (c := ctx) 5 (inFinish bs a old 3 1
      ((Mir.Finish.base a).set 0 (put (.optionVal none)))) rfl (.refl _)
  rw [decide_eq_false zero,ite_eq_right zero]
  exact Mir.Finish.emit f (caller bs) (mem bs) a ha

theorem resultValid (a : Nat) (ha : a ≤ upper) :
    checkValV2 (result a) (.option unsigned) = true := by
  unfold result
  split
  · rfl
  change checkValV2 (Mir.Finish.word a) unsigned = true
  refine checkValV2_int_iff.mpr ⟨_,rfl,truncateBits_of_toNat_lt ?_⟩
  rw [BitVec.toNat_ofNat]
  change a % 2^128 < 4294967296
  unfold upper at ha
  omega

theorem resumeFinish (bs : Bytes) (a : Nat) (old : Option Val) (ha : a ≤ upper) :
    RunsToV2 prog (inFinish bs a old 3 1 (finalSlot a))
      (pc bs 10 0 (resumed bs a old)) := by
  refine .step ?_ (.refl _)
  refine evalStepV2_return_call_ok (body := Mir.Finish.body) (callerBody := body)
    (bb := Mir.Finish.body.basicBlocks.get ⟨3,by decide⟩)
    (callerBb := body.basicBlocks.get ⟨9,by decide⟩)
    (f := ⟨2,3,1,finalSlot a,none,some finishDst,some 10⟩)
    (caller := finishCaller bs a old) (rest := []) (m1 := mem bs)
    (retTy := .option unsigned) (dstTy := .option unsigned) (retVal := result a)
    (dst := finishDst) (t := 10) (c := 2) (as := finishArgs) (d := finishDst)
    (tt := some 10) (uu := .continue_)
    rfl rfl rfl rfl rfl rfl rfl rfl rfl ?_ ?_ rfl rfl rfl rfl rfl rfl rfl rfl ?_
  · unfold result; split <;> rfl
  · unfold result; split <;> rfl
  · exact writePlaceV2_immediate_ok (oldOpt := none) (resultValid a ha) rfl rfl

abbrev returns (bs : Bytes) (v : Val) := fun o : TerminalOut => o = .returned ⟨v,caller bs⟩

theorem returnScan (bs : Bytes) (a : Nat) (old : Option Val)
    (ha : a ≤ upper) (h : bs.length ≤ 65536) :
    RunsV2 prog (returns bs (result a)) (pc bs 10 0 (resumed bs a old)) := by
  let ls := (resumed bs a old).set 25 dead
  let copied := ls.set 0 (put (result a))
  let done := ((copied.set 24 dead).set 3 dead).set 2 dead
  apply runsToV2_runsV2 (s2 := pc bs 11 0 done)
  · refine advance (c := ctx) 1 (pc bs 10 1 ls) rfl ?_
    refine .step (evalStepV2_assign_local (body := body)
      (bb := body.basicBlocks.get ⟨10,by decide⟩) (l1 := ls) (l2 := copied)
      (m1 := mem bs) (m2 := mem bs) (lid := 0) (ty := .option unsigned)
      (v := result a) (rv := .use (.copy ⟨24,[]⟩)) rfl rfl rfl rfl rfl
      (writePlaceDestV2_immediate_ok (oldOpt := none) (resultValid a ha) rfl rfl) rfl) ?_
    exact advance (c := ctx) 4 (pc bs 11 0 done) rfl (.refl _)
  refine runsV2_done (out := .returned ⟨result a,caller bs⟩) ?_ rfl
  refine evalStepV2_return_entry_ok (p := prog) (body := body)
    (bb := body.basicBlocks.get ⟨11,by decide⟩) (defId := 3) (b := 11) (i := 0)
    (l := done) (retTy := .option unsigned) (valid bs h)
    rfl rfl rfl rfl rfl rfl rfl rfl ?_ ?_ ?_
  all_goals unfold result; split <;> rfl

/-- End of input delegates to the actual nested finalizer. Both exits
    return the original caller memory and the exact Option value. -/
theorem finishScan (bs : Bytes) (a : Nat) (old : Option Val)
    (ha : a ≤ upper) (h : bs.length ≤ 65536) :
    RunsV2 prog (returns bs (result a)) (pc bs 1 0 (loopLocals bs a bs.length old)) ∧
    Mir.Finish.decode (result a) = scan [] a := by
  refine ⟨?_,Mir.Finish.exactResult a ha⟩
  apply runsToV2_runsV2 (enterFinish bs a old h)
  apply runsToV2_runsV2 (evaluateFinish bs a old ha)
  apply runsToV2_runsV2 (resumeFinish bs a old ha)
  exact returnScan bs a old ha h

/-- The empty numeric token is rejected by the captured scan itself. -/
theorem emptyInput :
    WellFormedV2 prog (query []) ∧ ∀ o, BehaviorV2 prog (query []) o ↔
      o = .returned ⟨.optionVal none,caller []⟩ := by
  have init := entry [] (by decide)
  have run := runsToV2_runsV2 (start []) (finishScan [] 0 none (by decide) (by decide)).1
  obtain ⟨safe,ret⟩ := wellFormed_and_behaviorV2_of_runsV2 init run
  refine ⟨safe,fun _ => ⟨behaviorV2_eq_of_runsV2 init run,?_⟩⟩
  rintro rfl
  exact ret

#print axioms finishScan
#print axioms emptyInput
end
end Occura.Positive.Slice
