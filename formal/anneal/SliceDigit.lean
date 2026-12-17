import SliceFinish

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Positive.Slice
noncomputable section
open ParserFrame (put dead empty advance)
open BasicUTC (digit)
set_option maxRecDepth 8192
set_option maxHeartbeats 800000

abbrev digitSlot (a b : Nat) :=
  (Mir.Step.base a b).set 0 (put (Mir.Step.expected a b))
abbrev afterDigit (bs : Bytes) (a i : Nat) (v : Val) :=
  (suspended bs a i).set 10 (put v)

theorem evaluateDigit (bs : Bytes) (a i : Nat) (b : Fin 256) (ha : a ≤ upper) :
    RunsToV2 prog (inStep bs a i 0 0 (Mir.Step.base a b.val))
      (inStep bs a i 6 0 (digitSlot a b.val)) := by
  let f := some (stepCaller bs a i)
  apply runsToV2_trans (Mir.Step.test f (caller bs) (mem bs) a b.val b.isLt)
  unfold digitSlot Mir.Step.expected
  by_cases db : digit b.val
  · rw [ite_eq_left db,ite_eq_left db]
    apply runsToV2_trans (Mir.Step.prepare f (caller bs) (mem bs) a b.val db)
    apply runsToV2_trans (Mir.Step.enter f (caller bs) (mem bs) a b.val)
    have hd : b.val - 48 < 10 := by unfold digit at db; omega
    apply runsToV2_trans (Mir.evaluate (Mir.Step.nested f a b.val) (caller bs) (mem bs) a _ ha hd)
    apply runsToV2_trans (Mir.Step.resume f (caller bs) (mem bs) a b.val)
    exact advance (c := ctx) 3 (inStep bs a i 6 0
      ((Mir.Step.base a b.val).set 0 (put (Mir.Step.result a b.val)))) rfl (.refl _)
  rw [ite_eq_right db,ite_eq_right db]
  exact advance (c := ctx) 2 (inStep bs a i 6 0
    ((Mir.Step.base a b.val).set 0 (put (.optionVal none)))) rfl (.refl _)

theorem resumeDigit (bs : Bytes) (a i : Nat) (b : Fin 256) :
    RunsToV2 prog (inStep bs a i 6 0 (digitSlot a b.val))
      (pc bs 5 0 (afterDigit bs a i (Mir.Step.expected a b.val))) := by
  refine .step ?_ (.refl _)
  refine evalStepV2_return_call_ok (body := Mir.Step.body) (callerBody := body)
    (bb := Mir.Step.body.basicBlocks.get ⟨6,by decide⟩)
    (callerBb := body.basicBlocks.get ⟨4,by decide⟩)
    (f := ⟨1,6,0,digitSlot a b.val,none,some stepDst,some 5⟩)
    (caller := stepCaller bs a i) (rest := []) (m1 := mem bs)
    (retTy := Mir.Step.opt) (dstTy := Mir.Step.opt) (retVal := Mir.Step.expected a b.val)
    (dst := stepDst) (t := 5) (c := 1) (as := stepArgs) (d := stepDst)
    (tt := some 5) (uu := .continue_)
    rfl rfl rfl rfl rfl rfl rfl rfl rfl ?_ ?_ rfl rfl rfl rfl rfl rfl rfl rfl ?_
  · unfold Mir.Step.expected Mir.Step.result Mir.output
    split <;> first | rfl | split <;> rfl
  · unfold Mir.Step.expected Mir.Step.result Mir.output
    split <;> first | rfl | split <;> rfl
  · refine writePlaceV2_immediate_ok (oldOpt := none) ?_ rfl rfl
    unfold Mir.Step.expected Mir.Step.result Mir.output
    split
    · split
      · exact Mir.valid _
      · rfl
    · rfl

theorem digitStep (bs : Bytes) (a i : Nat) (old : Option Val)
    (ha : a ≤ upper) (hi : i < bs.length) (h : bs.length ≤ 65536) :
    RunsToV2 prog (pc bs 1 0 (loopLocals bs a i old))
      (pc bs 5 0 (afterDigit bs a i (Mir.Step.expected a bs[i].val))) := by
  apply runsToV2_trans (enterDigit bs a i old hi h)
  apply runsToV2_trans (evaluateDigit bs a i bs[i] ha)
  exact resumeDigit bs a i bs[i]

#print axioms digitStep

/-- A bad byte or an overflowing decimal prefix stops the scan immediately,
    independently of the length and contents of the remaining suffix. -/
theorem rejectDigit (bs : Bytes) (a i : Nat) (old : Option Val)
    (ha : a ≤ upper) (hi : i < bs.length) (h : bs.length ≤ 65536)
    (bad : ¬ (digit bs[i].val ∧ Positive.fits a (bs[i].val-48))) :
    RunsV2 prog (returns bs (.optionVal none)) (pc bs 1 0 (loopLocals bs a i old)) := by
  apply runsToV2_runsV2 (digitStep bs a i old ha hi h)
  have reject : Mir.Step.expected a bs[i].val = .optionVal none := by
    by_cases db : digit bs[i].val
    · have over : ¬ Positive.fits a (bs[i].val-48) := fun ok => bad ⟨db,ok⟩
      simp [Mir.Step.expected,Mir.Step.result,Mir.output,db,over]
    simp [Mir.Step.expected,db]
  rw [reject]
  let done := (((base bs).set 0 (put (.optionVal none))).set 14 (put (index bs.length)))
  apply runsToV2_runsV2 (s2 := pc bs 11 0 done)
  · exact advance (c := ctx) 13 (pc bs 11 0 done) rfl (.refl _)
  exact runsV2_done (out := .returned ⟨.optionVal none,caller bs⟩)
    (evalStepV2_return_entry_ok (p := prog) (body := body)
      (bb := body.basicBlocks.get ⟨11,by decide⟩) (defId := 3) (b := 11) (i := 0)
      (l := done) (retTy := .option Mir.Finish.unsigned) (valid bs h)
      rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl) rfl

#print axioms rejectDigit
end
end Occura.Positive.Slice
