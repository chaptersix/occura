import ParserDecision

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Parser
noncomputable section
open ParserFrame (put empty dead assign advance)
set_option maxRecDepth 16384
set_option maxHeartbeats 1800000

abbrev dateSlots (f : Fields) :=
  statusSlots f (put (Mir.val f.year)) empty empty empty empty dead dead dead
abbrev dateFrame := ParserFrame.frame ctx 2 24
abbrev validateCtx (f : Fields) : ParserFrame.Context :=
  ⟨8,2,some ⟨15,[]⟩,some 4,[dateFrame (dateSlots f)]⟩
abbrev dateArgs (f : Fields) := [Mir.val f.year,Decimal.byte f.month,Decimal.byte f.d]
abbrev validator (f : Fields) := ParserFrame.state (validateCtx f) 0 0
  (initLocalsLoop Captured.body_2 (dateArgs f) 0 Captured.body_2.locals)
abbrev dateReady (f : Fields) :=
  statusSlots f (put (Mir.val f.year)) empty (put (Mir.val f.year))
    (Decimal.slot f.month) (Decimal.slot f.d) dead dead dead
abbrev someTuple (f : Fields) := Val.adtVal 1 (.tuple [.tuple
  [Mir.val f.year,Decimal.byte f.month,Decimal.byte f.d,Decimal.byte f.h,
   Decimal.byte f.m,Decimal.byte f.s]])
abbrev component (n : Nat) (ty : MirTy) :=
  Rvalue.use (.copy ⟨9,[.downcast 1,.field 0 Captured.ty_7,.field n ty]⟩)

theorem enterDate (f : Fields) (hm : f.month < 256) (hd : f.d < 256) :
    To (state 2 24 (dateReady f)) (validator f) := by
  have hc : checkArgsMatchV2 (dateArgs f) [Status.signed,Decimal.ty,Decimal.ty] = true :=
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,Status.signedOk _,
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,Decimal.valid _ hm,
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,Decimal.valid _ hd,rfl⟩⟩⟩
  refine .step ?_ (.refl _)
  exact evalStepV2_call_ok_imm (body := body) (calleeBody := Captured.body_2)
    (bb := body.basicBlocks.get ⟨2,by decide⟩) (frame := dateFrame (dateReady f))
    (callee := 2) (args := [.move ⟨16,[]⟩,.move ⟨17,[]⟩,.move ⟨18,[]⟩])
    (dst := ⟨15,[]⟩) (t := 4) (dstTy := .bool) (retTy := .bool)
    (typedArgs := [(Status.signed,Mir.val f.year),(Decimal.ty,Decimal.byte f.month),
      (Decimal.ty,Decimal.byte f.d)]) (vals := dateArgs f) (locals1 := dateSlots f)
    (calleeLocals := initLocalsLoop Captured.body_2 (dateArgs f) 0 Captured.body_2.locals)
    (mem1 := entryMemory) (v := none) (u := .continue_)
    rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl hc rfl rfl rfl rfl rfl rfl rfl rfl

abbrev unpack (f : Fields) (count : Nat) :=
  (locals f).take (3+count) ++ [empty] ++ List.replicate (5-count) dead ++
  [put (someTuple f)] ++ (start f.source).drop 10

local macro "readByte" f:ident n:num index:num dest:num value:term:max bound:ident : tactic =>
  `(tactic| (
    refine advance 1 (state 2 $index (unpack $f $n)) rfl ?_
    refine assign (body := body) (old := none) (ty := Decimal.ty) (dst := $dest)
      (mid := unpack $f $n) (final := (unpack $f $n).set $dest (Decimal.slot $value))
      rfl (component $n Decimal.ty) (Decimal.byte $value) (Decimal.valid _ $bound)
      rfl rfl rfl rfl rfl rfl ?_))

theorem decodedDate (f : Fields) (hm : f.month < 256) (hd : f.d < 256)
    (hh : f.h < 256) (hi : f.m < 256) (hs : f.s < 256) :
    To (decoded f.source (someTuple f)) (validator f) := by
  refine advance 5 (state 2 1 (unpack f 0)) rfl ?_
  refine assign (body := body) (old := none) (ty := Status.signed) (dst := 3)
    (mid := unpack f 0) (final := (unpack f 0).set 3 (put (Mir.val f.year)))
    rfl (component 0 Status.signed) (Mir.val f.year) (Status.signedOk _)
    rfl rfl rfl rfl rfl rfl ?_
  readByte f 1 3 4 f.month hm
  readByte f 2 5 5 f.d hd
  readByte f 3 7 6 f.h hh
  readByte f 4 9 7 f.m hi
  readByte f 5 11 8 f.s hs
  let slots := fun y a b c => statusSlots f y a b c dead dead dead dead
  let a := slots empty dead dead dead
  let b := slots (put (Mir.val f.year)) empty empty dead
  let c := slots (put (Mir.val f.year)) empty (put (Mir.val f.year)) empty
  refine advance 4 (state 2 16 a) rfl ?_
  refine assign (body := body) (old := none) (ty := Status.signed) (dst := 14)
    (mid := a) (final := a.set 14 (put (Mir.val f.year))) rfl (.use (.copy ⟨3,[]⟩))
    (Mir.val f.year) (Status.signedOk _) rfl rfl rfl rfl rfl rfl ?_
  refine advance 2 (state 2 19 b) rfl ?_
  refine assign (body := body) (old := none) (ty := Status.signed) (dst := 16)
    (mid := b) (final := b.set 16 (put (Mir.val f.year))) rfl (.use (.copy ⟨3,[]⟩))
    (Mir.val f.year) (Status.signedOk _) rfl rfl rfl rfl rfl rfl ?_
  refine advance 1 (state 2 21 c) rfl ?_
  refine assign (body := body) (old := none) (ty := Decimal.ty) (dst := 17)
    (mid := c) (final := c.set 17 (Decimal.slot f.month)) rfl (.use (.copy ⟨4,[]⟩))
    (Decimal.byte f.month) (Decimal.valid _ hm) rfl rfl rfl rfl rfl rfl ?_
  let d := (dateReady f).set 18 empty
  refine advance 1 (state 2 23 d) rfl ?_
  exact assign (body := body) (old := none) (ty := Decimal.ty) (dst := 18)
    (mid := d) (final := dateReady f) rfl (.use (.copy ⟨5,[]⟩))
    (Decimal.byte f.d) (Decimal.valid _ hd) rfl rfl rfl rfl rfl rfl (enterDate f hm hd)

#print axioms decodedDate
end
end Occura.Parser
