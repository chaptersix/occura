import YearSearch

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Conversion
noncomputable section
set_option maxRecDepth 16384
set_option maxHeartbeats 400000

abbrev originBase (day y : Int) : List LocalSlot :=
  [empty,put (Wide.val day),.dead,.dead,.dead,.dead,.dead,.dead,.dead,.dead,
   .dead,int y,int (y+1),.dead,.dead,put .unit,.dead,.dead,.dead,.dead,
   empty,.dead,.dead,.dead,.dead,empty,empty,empty,empty,empty,
   .dead,.dead,.dead,.dead,.dead,.dead,empty,.dead,empty,empty,
   empty,empty,.dead,.dead,empty,empty,.dead,.dead,.dead,.dead,
   .dead,.dead,empty,.dead,.dead,empty,empty,put .unit,.dead,.dead,
   .dead,.dead,empty,.dead,.dead,.dead,.dead,.dead,.dead,empty,
   empty]
abbrev originStaged (day y : Int) := (originBase day y).set 41 (Jan.slot day)
abbrev originWait (day y : Int) := ((originStaged day y).set 42 empty).set 43 empty
abbrev originReady (day y : Int) := (originWait day y).set 43 (int y)
abbrev originResult (day y : Int) := (originWait day y).set 42 (Jan.slot (Series.jan y))
abbrev originCaller (day y : Int) : FrameState :=
  ⟨3,20,13,originWait day y,none,none,none⟩

theorem stageOrigin (day y : Int) :
    To (exitState day y) (state 20 13 (originReady day y)) := by
  refine advance 9 (state 20 9 (originBase day y)) rfl ?_
  refine assign (old := none) (ty := Jan.i64) (dst := 41) (mid := originBase day y)
    (final := originStaged day y) (.use (.copy ⟨1,[]⟩)) (Wide.val day) (Jan.valid _)
    rfl rfl rfl rfl rfl rfl ?_
  refine advance 2 (state 20 12 (originWait day y)) rfl ?_
  exact assign (old := none) (ty := i32) (dst := 43) (mid := originWait day y)
    (final := originReady day y) (.use (.copy ⟨11,[]⟩)) (Mir.val y) (validYear _)
    rfl rfl rfl rfl rfl rfl (.refl _)

/-- After bisection the second call site looks up the first day of
    the selected year. Its result is written to local 42. -/
theorem lookupOrigin (day : Int) (year : Int32) :
    let y := year.toInt
    To (state 20 13 (originReady day y)) (state 21 0 (originResult day y)) := by
  let y := year.toInt
  let c := Jan.Context.nested (originCaller day y) ⟨42,[]⟩ 21
  let ty := MirTy.int .i32 true
  have chk : checkArgsMatchV2 [Mir.val y] [ty] = true :=
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,
      checkValV2_int_iff.mpr ⟨_,rfl,truncateBits_idem _ _⟩,rfl⟩
  refine .step (s' := Jan.state c 0 0 (Jan.init y)) ?_ ?_
  · exact evalStepV2_call_ok_imm (body := body) (calleeBody := Jan.body)
      (bb := bb 20 (by decide)) (frame := ⟨3,20,13,originReady day y,none,none,none⟩)
      (callee := 2) (args := [.move ⟨43,[]⟩]) (dst := ⟨42,[]⟩) (t := 21)
      (dstTy := Jan.i64) (retTy := Jan.i64)
      (typedArgs := [(ty,Mir.val y)]) (vals := [Mir.val y]) (locals1 := originWait day y)
      (calleeLocals := Jan.init y) (mem1 := entryMemory) (v := none) (u := .continue_)
      rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl chk rfl rfl rfl rfl rfl rfl
  refine runsToV2_trans (Jan.execute c year) (.step ?_ (.refl _))
  exact evalStepV2_return_call_ok (body := Jan.body) (callerBody := body)
    (bb := Jan.body.basicBlocks.get ⟨18,by decide⟩) (callerBb := bb 20 (by decide))
    (f := Jan.frame c 18 6 (Jan.returned y)) (caller := originCaller day y)
    (rest := []) (m1 := entryMemory) (m2 := entryMemory) (retTy := Jan.i64) (dstTy := Jan.i64)
    (retVal := Wide.val (Series.jan y)) (dst := ⟨42,[]⟩) (t := 21)
    (locals2 := originResult day y) (c := 2) (as := [.move ⟨43,[]⟩])
    (d := ⟨42,[]⟩) (tt := some 21) (uu := .continue_)
    rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl
    (writePlaceV2_immediate_ok (Jan.valid _) (oldOpt := none) rfl rfl)

end
end Occura.Conversion
