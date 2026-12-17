import SliceRead
import PositiveStep
import PositiveFinish

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Positive.Slice
noncomputable section
set_option maxRecDepth 8192
set_option maxHeartbeats 800000
open ParserFrame (put empty advance)

theorem signed (a : Nat) : acc a = Wide.val a := by
  have eq : BitVec.ofNat 128 a = bvOfInt 128 (Int.ofNat a) := by
    apply BitVec.eq_of_toNat_eq
    simp [bvOfInt,intEmod]
    change a % 2^128 = (a % 2^128) % 2^128
    omega
  unfold acc
  rw [eq]
  rfl

abbrev stepDst : Place := ⟨10,[]⟩
abbrev stepArgs : List Operand := [.move ⟨11,[]⟩,.move ⟨12,[]⟩]
abbrev suspended (bs : Bytes) (a i : Nat) := (checked bs a i).set 11 empty
abbrev stepCaller (bs : Bytes) (a i : Nat) := frameV2 3 4 1 (suspended bs a i)
abbrev inStep (bs : Bytes) (a i : Nat) (block stmt : Nat) (ls : List LocalSlot) :=
  stackStateV2 [⟨1,block,stmt,ls,none,some stepDst,some 5⟩,stepCaller bs a i] (caller bs) (mem bs)

theorem enterDigit (bs : Bytes) (a i : Nat) (old : Option Val)
    (hi : i < bs.length) (h : bs.length ≤ 65536) :
    RunsToV2 prog (pc bs 1 0 (loopLocals bs a i old))
      (inStep bs a i 0 0 (Mir.Step.base a bs[i].val)) := by
  apply runsToV2_trans (readStep bs a i old hi h)
  let b := bs[i]
  have hc : checkArgsMatchV2 [Wide.val a,byte b] [Mir.ty,elem] = true :=
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,Mir.valid _,
      checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,Decimal.valid _ b.isLt,rfl⟩⟩
  refine .step ?_ (.refl _)
  refine evalStepV2_call_ok_imm (body := body) (calleeBody := Mir.Step.body)
    (bb := body.basicBlocks.get ⟨4,by decide⟩) (frame := frameV2 3 4 1 (loaded bs a i b))
    (callers := []) (callee := 1) (args := stepArgs) (dst := stepDst) (t := 5)
    (dstTy := Mir.Step.opt) (retTy := Mir.Step.opt)
    (typedArgs := [(Mir.ty,Wide.val a),(elem,byte b)]) (vals := [Wide.val a,byte b])
    (locals1 := suspended bs a i) (calleeLocals := Mir.Step.base a b.val)
    (mem1 := mem bs) (v := none) (u := .continue_)
    rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl ?_ rfl rfl hc rfl rfl rfl rfl rfl rfl rfl rfl
  rw [← signed]
  rfl

abbrev finishDst : Place := ⟨24,[]⟩
abbrev finishArgs : List Operand := [.move ⟨25,[]⟩]
abbrev finalLocals (bs : Bytes) (a : Nat) (old : Option Val) :=
  ((((loopLocals bs a bs.length old).set 4 ParserFrame.dead).set 24 empty).set 25 empty)
abbrev finishCaller (bs : Bytes) (a : Nat) (old : Option Val) :=
  frameV2 3 9 10 (finalLocals bs a old)
abbrev inFinish (bs : Bytes) (a : Nat) (old : Option Val) (block stmt : Nat) (ls : List LocalSlot) :=
  stackStateV2 [⟨2,block,stmt,ls,none,some finishDst,some 10⟩,finishCaller bs a old]
    (caller bs) (mem bs)

theorem enterFinish (bs : Bytes) (a : Nat) (old : Option Val) (h : bs.length ≤ 65536) :
    RunsToV2 prog (pc bs 1 0 (loopLocals bs a bs.length old))
      (inFinish bs a old 0 0 (Mir.Finish.base a)) := by
  apply runsToV2_trans (exhausted bs a old h)
  let ls := finalLocals bs a old
  let ready := ls.set 25 (put (acc a))
  let bb := body.basicBlocks.get ⟨9,by decide⟩
  refine advance (c := ctx) 9 (pc bs 9 9 ls) rfl ?_
  refine .step (evalStepV2_assign_local (body := body) (bb := bb)
    (l1 := ls) (l2 := ready) (m1 := mem bs) (m2 := mem bs)
    (lid := 25) (ty := Mir.ty) (v := acc a) (rv := .use (.copy ⟨2,[]⟩))
    rfl rfl rfl rfl rfl (writePlaceDestV2_immediate_ok (oldOpt := none)
      (checkValV2_int_iff.mpr ⟨_,rfl,truncateBits_idem _ _⟩) rfl rfl) rfl) ?_
  have hc : checkArgsMatchV2 [Wide.val a] [Mir.ty] = true :=
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,Mir.valid _,rfl⟩
  refine .step ?_ (.refl _)
  refine evalStepV2_call_ok_imm (body := body) (calleeBody := Mir.Finish.body)
    (bb := bb) (frame := frameV2 3 9 10 ready)
    (callers := []) (callee := 2) (args := finishArgs) (dst := finishDst) (t := 10)
    (dstTy := .option Mir.Finish.unsigned) (retTy := .option Mir.Finish.unsigned)
    (typedArgs := [(Mir.ty,Wide.val a)]) (vals := [Wide.val a])
    (locals1 := ls) (calleeLocals := Mir.Finish.base a)
    (mem1 := mem bs) (v := none) (u := .continue_)
    rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl ?_ rfl rfl hc rfl rfl rfl rfl rfl rfl rfl rfl
  rw [← signed]
  rfl

#print axioms enterDigit
#print axioms enterFinish
end
end Occura.Positive.Slice
