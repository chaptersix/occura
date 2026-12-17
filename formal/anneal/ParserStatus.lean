import ParserEdges
import StatusUnit

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Parser
noncomputable section
open ParserFrame (put empty dead assign advance)
set_option maxRecDepth 16384
set_option maxHeartbeats 1100000

abbrev statusArgs := [Operand.move ⟨14,[]⟩,.move ⟨15,[]⟩,.move ⟨19,[]⟩,
  .move ⟨20,[]⟩,.move ⟨21,[]⟩]
abbrev statusDst : Place := ⟨13,[]⟩
abbrev statusBB := body.basicBlocks.get ⟨4,by decide⟩
abbrev statusFrame := ParserFrame.frame ctx 4 9
abbrev statusSlots (f : Fields) (y date a b c h m s : LocalSlot) :=
  (locals f).take 12 ++ [put .unit,empty,y,date,a,b,c,h,m,s] ++ (locals f).drop 22 ++
    [dead,dead,dead,dead,dead,dead,dead,dead,dead,dead,dead,dead,dead,dead]
abbrev statusMoved (f : Fields) := statusSlots f empty empty dead dead dead empty empty empty
abbrev suspendedStatus (f : Fields) := some (statusFrame (statusMoved f))
abbrev typedStatus (x : Status.Input) :=
  [(Status.signed,Mir.val x.y),(MirTy.bool,Val.bool x.date),
    (Decimal.ty,Decimal.byte x.h),(Decimal.ty,Decimal.byte x.m),(Decimal.ty,Decimal.byte x.s)]
abbrev statusReady (f : Fields) (x : Status.Input) :=
  statusSlots f (put (Mir.val x.y)) (put (.bool x.date)) dead dead dead
    (Decimal.slot x.h) (Decimal.slot x.m) (Decimal.slot x.s)

theorem enterStatus (f : Fields) (x : Status.Input) :
    To (state 4 9 (statusReady f x))
      (Status.atPc (suspendedStatus f) 0 0 (Status.base x)) := by
  have hc : checkArgsMatchV2 (Status.args x)
      [Status.signed,.bool,Decimal.ty,Decimal.ty,Decimal.ty] = true :=
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,Status.signedOk _,
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,rfl,
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,Decimal.valid _ x.h.isLt,
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,Decimal.valid _ x.m.isLt,
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,Decimal.valid _ x.s.isLt,rfl⟩⟩⟩⟩⟩
  refine .step ?_ (.refl _)
  exact evalStepV2_call_ok_imm (body := body) (calleeBody := Status.body)
    (bb := statusBB) (frame := statusFrame (statusReady f x)) (callee := 7) (args := statusArgs)
    (dst := statusDst) (t := 5) (dstTy := Captured.ty_16) (retTy := Captured.ty_16)
    (typedArgs := typedStatus x) (vals := Status.args x) (locals1 := statusMoved f)
    (calleeLocals := Status.base x) (mem1 := entryMemory) (v := none) (u := .continue_)
    rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl hc rfl rfl rfl rfl rfl rfl rfl rfl

theorem resumeStatus (f : Fields) (x : Status.Input) (n : Nat) (hn : n = 0 ∨ n = 1 ∨ n = 2) :
    To (Status.atPc (suspendedStatus f) 14 1 (Status.done x n)) (classified f n) := by
  refine .step ?_ (.refl _)
  refine evalStepV2_return_call_ok (body := Status.body) (callerBody := body)
    (bb := Status.body.basicBlocks.get ⟨14,by decide⟩) (callerBb := statusBB)
    (f := ParserFrame.frame (Status.context (suspendedStatus f)) 14 1 (Status.done x n))
    (caller := statusFrame (statusMoved f)) (rest := [])
    (m1 := entryMemory) (retTy := Captured.ty_16) (dstTy := Captured.ty_16) (retVal := Status.tag n)
    (dst := statusDst) (t := 5) (c := 7) (as := statusArgs) (d := statusDst)
    (tt := some 5) (uu := .continue_)
    rfl rfl rfl rfl rfl rfl rfl rfl rfl ?_ ?_ rfl rfl rfl rfl rfl rfl rfl rfl ?_
  all_goals rcases hn with rfl | rfl | rfl <;> rfl

theorem statusCall (f : Fields) (x : Status.Input) (hy : Mir.fits x.y) :
    To (state 4 9 (statusReady f x)) (classified f (Status.classification x)) := by
  apply runsToV2_trans (enterStatus f x)
  apply runsToV2_trans (Status.execute (suspendedStatus f) x hy)
  apply resumeStatus
  unfold Status.classification
  split
  · exact .inr (.inr rfl)
  split
  · exact .inr (.inl rfl)
  · exact .inl rfl

abbrev afterDate (f : Fields) (b : Bool) := state 4 0
  (statusSlots f (put (Mir.val f.year)) (put (.bool b)) empty empty empty dead dead dead)
abbrev statusInput (f : Fields) (hh : f.h < 256) (hm : f.m < 256) (hs : f.s < 256) :=
  Status.input f.year f.month f.d ⟨f.h,hh⟩ ⟨f.m,hm⟩ ⟨f.s,hs⟩

theorem fromDate (f : Fields) (hh : f.h < 256) (hm : f.m < 256) (hs : f.s < 256)
    (lo : 0 ≤ f.year) (hi : f.year ≤ 9999) :
    let x := statusInput f hh hm hs
    To (afterDate f x.date) (classified f (Status.outcome
      (DateTime.validate ((f.year,f.month,f.d),↑f.h,↑f.m,↑f.s)))) := by
  let x := statusInput f hh hm hs
  let slots := statusSlots f (put (Mir.val f.year)) (put (.bool x.date)) dead dead dead
  let a := slots empty dead dead
  let b := slots (Decimal.slot f.h) empty dead
  let c := slots (Decimal.slot f.h) (Decimal.slot f.m) empty
  have eq := Status.agrees f.year f.month f.d ⟨f.h,hh⟩ ⟨f.m,hm⟩ ⟨f.s,hs⟩ lo hi
  have call := statusCall f x (by change Mir.fits f.year; unfold Mir.fits; omega)
  change To _ (classified f (Status.classification (Status.input f.year f.month f.d
    ⟨f.h,hh⟩ ⟨f.m,hm⟩ ⟨f.s,hs⟩))) at call
  rw [eq] at call
  refine advance 4 (state 4 4 a) rfl ?_
  refine assign (body := body) (old := none) (ty := Decimal.ty) (dst := 19)
    (mid := a) (final := a.set 19 (Decimal.slot f.h)) rfl (.use (.copy ⟨6,[]⟩))
    (Decimal.byte f.h) (Decimal.valid _ hh) rfl rfl rfl rfl rfl rfl ?_
  refine advance 1 (state 4 6 b) rfl ?_
  refine assign (body := body) (old := none) (ty := Decimal.ty) (dst := 20)
    (mid := b) (final := b.set 20 (Decimal.slot f.m)) rfl (.use (.copy ⟨7,[]⟩))
    (Decimal.byte f.m) (Decimal.valid _ hm) rfl rfl rfl rfl rfl rfl ?_
  refine advance 1 (state 4 8 c) rfl ?_
  exact assign (body := body) (old := none) (ty := Decimal.ty) (dst := 21)
    (mid := c) (final := statusReady f x) rfl (.use (.copy ⟨8,[]⟩))
    (Decimal.byte f.s) (Decimal.valid _ hs) rfl rfl rfl rfl rfl rfl call

#print axioms statusCall
#print axioms fromDate
end
end Occura.Parser
