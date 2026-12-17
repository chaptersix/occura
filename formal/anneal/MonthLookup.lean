import DayIndex
import DateUnit

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Conversion
noncomputable section
set_option maxRecDepth 16384
set_option maxHeartbeats 700000

abbrev lookupSlots (day y : Int) (m : Nat) (d : Int) : List LocalSlot :=
  [empty,Jan.slot day,.dead,.dead,.dead,.dead,.dead,.dead,.dead,.dead,
   .dead,int y,int (y+1),.dead,.dead,put .unit,.dead,.dead,.dead,.dead,
   empty,.dead,.dead,.dead,.dead,empty,empty,empty,empty,empty,
   .dead,.dead,.dead,.dead,.dead,.dead,empty,.dead,empty,Jan.slot d,
   .dead,.dead,.dead,.dead,empty,empty,put (byte m),empty,empty,empty,
   empty,empty,empty,.dead,.dead,empty,empty,put .unit,.dead,.dead,
   .dead,.dead,empty,.dead,.dead,.dead,.dead,.dead,.dead,empty,
   empty]
abbrev suspended (day y : Int) (m : Nat) (d : Int) : FrameState :=
  ⟨3,24,6,lookupSlots day y m d,none,none,none⟩
abbrev monthEntry (day y : Int) (m : Nat) (d : Int) :=
  let ls := initLocalsLoop Captured.body_1 [Mir.val y,byte m] 0 Captured.body_1.locals
  stackStateV2 [⟨1,0,0,ls,none,some ⟨49,[]⟩,some 25⟩, suspended day y m d] ⟨[]⟩ entryMemory
abbrev monthReturn (day y : Int) (m : Nat) (d : Int) (n : Nat) :=
  state 25 0 ((lookupSlots day y m d).set 49 (put (Date.ok n)))

/-- Transfer the year and month into the captured days_in_month frame. -/
theorem enterMonth (day y : Int) (m : Nat) (d : Int) (hm : m < 256) :
    To (state 24 0 (monthSlots day y m d)) (monthEntry day y m d) := by
  let ls := lookupSlots day y m d
  let before := ls.set 51 .dead
  let live := ls.set 50 (int y)
  let args := live.set 51 (put (byte m))
  refine advance 3 (state 24 3 before) rfl ?_
  refine assign (old := none) (ty := i32) (dst := 50) (mid := before)
    (final := before.set 50 (int y)) (.use (.copy ⟨11,[]⟩)) (Mir.val y) (validYear _)
    rfl rfl rfl rfl rfl rfl ?_
  refine advance 1 (state 24 5 live) rfl ?_
  refine assign (old := none) (ty := Date.unsigned) (dst := 51) (mid := live)
    (final := args) (.use (.copy ⟨46,[]⟩)) (byte m) (Date.checkMonth m hm)
    rfl rfl rfl rfl rfl rfl ?_
  have hc : checkArgsMatchV2 [Mir.val y,byte m] [i32,Date.unsigned] = true :=
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,validYear y,
      checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,Date.checkMonth m hm,rfl⟩⟩
  refine .step ?_ (.refl _)
  exact evalStepV2_call_ok_imm (body := body) (calleeBody := Captured.body_1)
    (bb := bb 24 (by decide)) (frame := ⟨3,24,6,args,none,none,none⟩) (callee := 1)
    (args := [.move ⟨50,[]⟩, .move ⟨51,[]⟩])
    (dst := ⟨49,[]⟩) (t := 25) (dstTy := Captured.ty_4) (retTy := Captured.ty_4)
    (typedArgs := [(i32,Mir.val y),(Date.unsigned,byte m)]) (vals := [Mir.val y,byte m])
    (locals1 := ls)
    (calleeLocals := initLocalsLoop Captured.body_1 [Mir.val y,byte m] 0 Captured.body_1.locals)
    (mem1 := entryMemory) (v := none) (u := .continue_)
    rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl hc rfl rfl rfl rfl rfl rfl

theorem monthLength (day y : Int) (m : Nat) (d : Int)
    (hy : Mir.fits y) (hm : 1 ≤ m ∧ m ≤ 12) :
    To (monthEntry day y m d) (monthReturn day y m d (Civil.length y m)) := by
  by_cases feb : m = 2
  · subst m
    let rest := [suspended day y 2 d]
    let dst : Option Place := some ⟨49,[]⟩
    refine runsToV2_trans (Date.invoke y 3 dst (some 25) rest) ?_
    refine runsToV2_trans (Date.execute 3 (Date.caller y dst (some 25)) rest y hy) ?_
    refine advance 7 _ ?_ (.refl _)
    unfold Civil.length
    cases Gregorian.leapTest y <;> rfl
  · have cases : m = 1 ∨ m = 3 ∨ m = 4 ∨ m = 5 ∨ m = 6 ∨ m = 7 ∨
        m = 8 ∨ m = 9 ∨ m = 10 ∨ m = 11 ∨ m = 12 := by omega
    refine advance 5 _ ?_ (.refl _)
    rcases cases with rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl <;> rfl

end
end Occura.Conversion
