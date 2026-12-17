import PrefixGuard

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Prefix
noncomputable section
open Date (empty dead advance)
set_option maxRecDepth 16384
set_option maxHeartbeats 700000

abbrev waiting (ls : List LocalSlot) :=
  ((((ls.set 7 empty).set 10 empty).set 11 empty).set 12 empty).set 13 empty
abbrev suspended (ls : List LocalSlot) : FrameState := ⟨2,2,8,waiting ls,none,none,none⟩
abbrev monthEntry (ls : List LocalSlot) (y : Int) (i : Nat) :=
  let args := initLocalsLoop Captured.body_1 [Mir.val y, Date.byte i] 0 Captured.body_1.locals
  stackStateV2 [⟨1,0,0,args,none,some ⟨11,[]⟩,some 3⟩, suspended ls] ⟨[]⟩ entryMemory
abbrev monthReturn (ls : List LocalSlot) (n : Nat) :=
  state 3 0 ((waiting ls).set 11 (put (Date.ok n)))

theorem call (y : Int) (m i a : Nat) (hi : i < 12) :
    let ls := slots y m i a
    To (state 1 6 (guard ls true)) (monthEntry ls y i) := by
  let ls := slots y m i a
  let w := waiting ls
  let before := w.set 13 dead
  let live := w.set 12 (Date.slot y)
  let args := live.set 13 (small i)
  refine advance 6 (state 2 5 before) rfl ?_
  refine assign (old := none) (ty := Date.signed) (dst := 12) (mid := before)
    (final := before.set 12 (Date.slot y)) (.use (.copy ⟨1,[]⟩)) (Mir.val y) (Date.checkYear _)
    rfl rfl rfl rfl rfl rfl ?_
  refine advance 1 (state 2 7 live) rfl ?_
  refine assign (old := none) (ty := Date.unsigned) (dst := 13) (mid := live)
    (final := args) (.use (.copy ⟨4,[]⟩)) (Date.byte i) (Date.checkMonth i (by omega))
    rfl rfl rfl rfl rfl rfl ?_
  have hc : checkArgsMatchV2 [Mir.val y,Date.byte i] [Date.signed,Date.unsigned] = true :=
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,Date.checkYear y,
      checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,Date.checkMonth i (by omega),rfl⟩⟩
  refine .step ?_ (.refl _)
  exact evalStepV2_call_ok_imm (body := body) (calleeBody := Captured.body_1)
    (bb := body.basicBlocks.get ⟨2,by decide⟩) (frame := ⟨2,2,8,args,none,none,none⟩) (callee := 1)
    (args := [.move ⟨12,[]⟩, .move ⟨13,[]⟩])
    (dst := ⟨11,[]⟩) (t := 3) (dstTy := Captured.ty_4) (retTy := Captured.ty_4)
    (typedArgs := [(Date.signed,Mir.val y),(Date.unsigned,Date.byte i)]) (vals := [Mir.val y,Date.byte i])
    (locals1 := w)
    (calleeLocals := initLocalsLoop Captured.body_1 [Mir.val y,Date.byte i] 0 Captured.body_1.locals)
    (mem1 := entryMemory) (v := none) (u := .continue_)
    rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl hc rfl rfl rfl rfl rfl rfl

theorem lookup (y : Int) (m i a : Nat)
    (hy : Mir.fits y) (hi : 1 ≤ i ∧ i < 12) :
    let ls := slots y m i a
    To (monthEntry ls y i) (monthReturn ls (Civil.length y i)) := by
  let ls := slots y m i a
  by_cases feb : i = 2
  · subst i
    let rest := [suspended ls]
    let dst : Option Place := some ⟨11,[]⟩
    refine runsToV2_trans (Date.invoke y 2 dst (some 3) rest) ?_
    refine runsToV2_trans (Date.execute 2 (Date.caller y dst (some 3)) rest y hy) ?_
    refine advance 7 _ ?_ (.refl _)
    unfold Civil.length
    cases Gregorian.leapTest y <;> rfl
  · have cases : i = 1 ∨ i = 3 ∨ i = 4 ∨ i = 5 ∨ i = 6 ∨ i = 7 ∨
        i = 8 ∨ i = 9 ∨ i = 10 ∨ i = 11 := by omega
    refine advance 5 _ ?_ (.refl _)
    rcases cases with rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl <;> rfl

end
end Occura.Prefix
