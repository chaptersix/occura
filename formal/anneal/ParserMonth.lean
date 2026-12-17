import ParserJanuary
import PrefixUnit

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Parser
noncomputable section
set_option maxRecDepth 16384
set_option maxHeartbeats 1000000

/-- The month loop preserves the January offset across every nested lookup.
    Its final return writes the number of preceding days to local 28. -/
theorem monthCall (f : Fields) (hy : Mir.fits f.year)
    (hm : 1 ≤ f.month ∧ f.month ≤ 12) :
    To (monthEntry f) (state 11 0 (afterMonth f)) := by
  let c := some (monthCaller f)
  have run := Occura.Prefix.loop c f.year f.month 1 hy hm.2 (by decide) hm.1
  refine ParserFrame.advance 6 (Occura.Prefix.state c 1 0
    (Occura.Prefix.slots f.year f.month 1 0)) rfl ?_
  refine runsToV2_trans run ?_
  let n := Civil.before f.year f.month
  let ls := (Occura.Prefix.slots f.year f.month f.month n).set 5 ParserFrame.dead
  let result := (((ls.set 0 (Tick.slot n)).set 4 ParserFrame.dead).set 3 ParserFrame.dead)
  refine ParserFrame.advance 2 (ParserFrame.state (monthCtx f) 10 10 result) rfl ?_
  refine .step ?_ (.refl _)
  exact evalStepV2_return_call_ok (body := Captured.body_4) (callerBody := body)
    (bb := Captured.body_4.basicBlocks.get ⟨10,by decide⟩)
    (callerBb := body.basicBlocks.get ⟨10,by decide⟩)
    (f := ParserFrame.frame (monthCtx f) 10 10 result) (caller := monthCaller f)
    (rest := []) (m1 := entryMemory) (m2 := entryMemory) (retTy := Tick.ty) (dstTy := Tick.ty)
    (retVal := Wide.val n) (dst := ⟨28,[]⟩) (t := 11)
    (locals2 := afterMonth f) (c := 4) (as := [.move ⟨29,[]⟩,.move ⟨30,[]⟩])
    (d := ⟨28,[]⟩) (tt := some 11) (uu := .continue_)
    rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl
    (writePlaceV2_immediate_ok (Jan.valid _) (oldOpt := none) rfl rfl)

/-- Every decoded field tuple in the lexical numeric domain determines
    the parser return. Neither validation nor either offset is assumed. -/
theorem decodedReturn (f : Fields) (lo : 0 ≤ f.year) (hi : f.year ≤ 9999)
    (hm : f.month < 256) (hd : f.d < 256) (hh : f.h < 256)
    (hmin : f.m < 256) (hs : f.s < 256) :
    returns (encodedOutcome (DateTime.validate (modelFields f)))
      (decoded f.source (someTuple f)) := by
  apply tupleReturn f lo hi hm hd hh hmin hs
  intro ok
  exact monthCall f (by unfold Mir.fits; omega) ⟨ok.1.2.2.1,ok.1.2.2.2.1⟩

#print axioms monthCall
#print axioms decodedReturn
end
end Occura.Parser
