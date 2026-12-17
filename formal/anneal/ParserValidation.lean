import ParserDate
import ValidUnit

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Parser
noncomputable section
set_option maxRecDepth 16384
set_option maxHeartbeats 900000

/-- The suspended parser receives precisely the Gregorian membership bit. -/
theorem validatorCall (f : Fields) (hy : Mir.fits f.year) (hm : f.month < 256)
    (hd : f.d < 256) : To (validator f) (afterDate f (dateFlag f)) := by
  refine runsToV2_trans (Valid.validate (some (dateFrame (dateSlots f)))
    f.year hy f.month f.d hm hd) ?_
  exact .step (by rfl) (.refl _)

abbrev janCaller (f : Fields) :=
  ParserFrame.frame ctx 7 7 ((januarySlots f).set 27 ParserFrame.empty)
abbrev janCtx (f : Fields) : ParserFrame.Context :=
  ⟨8,3,some ⟨26,[]⟩,some 10,[janCaller f]⟩
abbrev janEntry (f : Fields) := ParserFrame.state (janCtx f) 0 0
  (initLocalsLoop Captured.body_3 [Mir.val f.year] 0 Captured.body_3.locals)

/-- Transfer the original signed year into the calendar computation. -/
theorem enterJanuary (f : Fields) : To (januaryReady f) (janEntry f) := by
  have hc : checkArgsMatchV2 [Mir.val f.year] [Status.signed] = true :=
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,Status.signedOk _,rfl⟩
  refine .step ?_ (.refl _)
  exact evalStepV2_call_ok_imm (body := body) (calleeBody := Captured.body_3)
    (bb := body.basicBlocks.get ⟨7,by decide⟩)
    (frame := ParserFrame.frame ctx 7 7 (januarySlots f))
    (callee := 3) (args := [.move ⟨27,[]⟩])
    (dst := ⟨26,[]⟩) (t := 10) (dstTy := Tick.ty) (retTy := Tick.ty)
    (typedArgs := [(Status.signed,Mir.val f.year)]) (vals := [Mir.val f.year])
    (locals1 := (januarySlots f).set 27 ParserFrame.empty)
    (calleeLocals := initLocalsLoop Captured.body_3 [Mir.val f.year] 0 Captured.body_3.locals)
    (mem1 := entryMemory) (v := none) (u := .continue_)
    rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl hc rfl rfl rfl rfl rfl rfl rfl rfl

def fromTuple (f : Fields) : DateTime.Outcome → Prop
  | .invalid => returns (rejected 1) (decoded f.source (someTuple f))
  | .unsupportedLeapSecond => returns (rejected 2) (decoded f.source (someTuple f))
  | .accepted t => To (decoded f.source (someTuple f)) (janEntry f) ∧
      Clock.domain t ∧ Clock.parts t = modelFields f

/-- From the raw decoder tuple through both nested calls, including all
    diagnostic returns. No date validity or status bit is assumed. -/
theorem validateTuple (f : Fields) (lo : 0 ≤ f.year) (hi : f.year ≤ 9999)
    (hm : f.month < 256) (hd : f.d < 256) (hh : f.h < 256)
    (hi' : f.m < 256) (hs : f.s < 256) :
    fromTuple f (DateTime.validate (modelFields f)) := by
  have path := runsToV2_trans (decodedDate f hm hd hh hi' hs)
    (validatorCall f (by unfold Mir.fits; omega) hm hd)
  have result := statusDecision f hh hi' hs lo hi
  cases eq : DateTime.validate (modelFields f) <;> rw [eq] at result
  · exact runsToV2_runsV2 path result
  · exact runsToV2_runsV2 path result
  · exact ⟨runsToV2_trans path (runsToV2_trans result.1 (enterJanuary f)),result.2⟩

#print axioms validatorCall
#print axioms validateTuple
end
end Occura.Parser
