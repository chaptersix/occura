import ParserValidation
import JanUnit

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Parser
noncomputable section
open ParserFrame (put empty dead assign advance)
set_option maxRecDepth 16384
set_option maxHeartbeats 1000000

abbrev janResult (f : Fields) :=
  ((januarySlots f).set 27 empty).set 26 (Tick.slot (Series.jan f.year))

/-- Reuse the arithmetic execution with the parser frame suspended.
    The return must write the exact January offset to local 26. -/
theorem januaryCall (f : Fields) (hy : Mir.fits f.year) :
    To (janEntry f) (state 10 0 (janResult f)) := by
  let c := Jan.Context.nested (janCaller f) ⟨26,[]⟩ 10
  have run := Jan.execute c (Int32.ofInt f.year)
  rw [Int32.toInt_ofInt_of_le (by unfold Mir.fits at hy; omega)
    (by unfold Mir.fits at hy; omega)] at run
  refine runsToV2_trans run (.step ?_ (.refl _))
  exact evalStepV2_return_call_ok (body := Jan.body) (callerBody := body)
    (bb := Jan.body.basicBlocks.get ⟨18,by decide⟩)
    (callerBb := body.basicBlocks.get ⟨7,by decide⟩)
    (f := Jan.frame c 18 6 (Jan.returned f.year)) (caller := janCaller f)
    (rest := []) (m1 := entryMemory) (m2 := entryMemory) (retTy := Jan.i64) (dstTy := Jan.i64)
    (retVal := Wide.val (Series.jan f.year)) (dst := ⟨26,[]⟩) (t := 10)
    (locals2 := janResult f) (c := 3) (as := [.move ⟨27,[]⟩])
    (d := ⟨26,[]⟩) (tt := some 10) (uu := .continue_)
    rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl
    (writePlaceV2_immediate_ok (Jan.valid _) (oldOpt := none) rfl rfl)

abbrev monthSlots (f : Fields) :=
  (((janResult f).set 27 dead).set 28 empty).set 29 empty
abbrev monthCaller (f : Fields) :=
  ParserFrame.frame ctx 10 6 ((monthSlots f).set 30 empty)
abbrev monthCtx (f : Fields) : ParserFrame.Context :=
  ⟨8,4,some ⟨28,[]⟩,some 11,[monthCaller f]⟩
abbrev monthArgs (f : Fields) := [Mir.val f.year,Decimal.byte f.month]
abbrev monthEntry (f : Fields) := ParserFrame.state (monthCtx f) 0 0
  (initLocalsLoop Captured.body_4 (monthArgs f) 0 Captured.body_4.locals)

theorem toMonth (f : Fields) (hy : Mir.fits f.year) (hm : f.month < 256) :
    To (janEntry f) (monthEntry f) := by
  refine runsToV2_trans (januaryCall f hy) ?_
  let a := monthSlots f
  let b := a.set 29 (put (Mir.val f.year))
  let d := b.set 30 empty
  let ready := d.set 30 (Decimal.slot f.month)
  refine advance 3 (state 10 3 a) rfl ?_
  refine assign (body := body) (old := none) (ty := Status.signed) (dst := 29)
    (mid := a) (final := b) rfl (.use (.copy ⟨3,[]⟩))
    (Mir.val f.year) (Status.signedOk _) rfl rfl rfl rfl rfl rfl ?_
  refine advance 1 (state 10 5 d) rfl ?_
  refine assign (body := body) (old := none) (ty := Decimal.ty) (dst := 30)
    (mid := d) (final := ready) rfl (.use (.copy ⟨4,[]⟩))
    (Decimal.byte f.month) (Decimal.valid _ hm) rfl rfl rfl rfl rfl rfl ?_
  have hc : checkArgsMatchV2 (monthArgs f) [Status.signed,Decimal.ty] = true :=
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,Status.signedOk _,
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,Decimal.valid _ hm,rfl⟩⟩
  refine .step ?_ (.refl _)
  exact evalStepV2_call_ok_imm (body := body) (calleeBody := Captured.body_4)
    (bb := body.basicBlocks.get ⟨10,by decide⟩)
    (frame := ParserFrame.frame ctx 10 6 ready)
    (callee := 4) (args := [.move ⟨29,[]⟩,.move ⟨30,[]⟩])
    (dst := ⟨28,[]⟩) (t := 11) (dstTy := Tick.ty) (retTy := Tick.ty)
    (typedArgs := [(Status.signed,Mir.val f.year),(Decimal.ty,Decimal.byte f.month)])
    (vals := monthArgs f) (locals1 := a.set 30 empty)
    (calleeLocals := initLocalsLoop Captured.body_4 (monthArgs f) 0 Captured.body_4.locals)
    (mem1 := entryMemory) (v := none) (u := .continue_)
    rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl hc rfl rfl rfl rfl rfl rfl rfl rfl

def encodedOutcome : DateTime.Outcome → Val
  | .invalid => rejected 1
  | .unsupportedLeapSecond => rejected 2
  | .accepted t => accepted t

/-- The only remaining execution obligation between the decoded tuple and
    the parser return is the month loop, on an admissible date and time. -/
theorem tupleReturn (f : Fields) (lo : 0 ≤ f.year) (hi : f.year ≤ 9999)
    (hm : f.month < 256) (hd : f.d < 256) (hh : f.h < 256)
    (hmin : f.m < 256) (hs : f.s < 256)
    (month : DateTime.admissible (modelFields f) →
      To (monthEntry f) (state 11 0 (afterMonth f))) :
    returns (encodedOutcome (DateTime.validate (modelFields f)))
      (decoded f.source (someTuple f)) := by
  have path := validateTuple f lo hi hm hd hh hmin hs
  cases eq : DateTime.validate (modelFields f) <;> rw [eq] at path
  · exact path
  · exact path
  · rename_i t
    change To _ (janEntry f) ∧ Clock.domain t ∧ Clock.parts t = modelFields f at path
    have ok : DateTime.admissible (modelFields f) := by
      rw [← path.2.2]
      have h := Clock.decode t path.2.1
      exact ⟨h.1,h.2.1⟩
    obtain ⟨dom,parts,ret⟩ := acceptedTail f ok.1 ok.2
    have same := DateTime.unique (modelFields f) t _ path.2 ⟨dom,parts⟩
    rw [same]
    exact runsToV2_runsV2 path.1 (runsToV2_runsV2
      (toMonth f (by unfold Mir.fits; omega) hm) (runsToV2_runsV2 (month ok) ret))

#print axioms januaryCall
#print axioms toMonth
#print axioms tupleReturn
end
end Occura.Parser
