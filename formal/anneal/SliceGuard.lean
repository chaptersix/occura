import PositiveSlice

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Positive.Slice
noncomputable section
set_option maxRecDepth 8192
set_option maxHeartbeats 800000
open ParserFrame (put empty dead advance)

theorem decodeIndex (i : Nat) (hi : i ≤ 65536) :
    decodeScalar ⟨.isize,false,truncateBits .isize (BitVec.ofNat 128 i)⟩ = i := by
  have small : (BitVec.ofNat 128 i).toNat < intWidthModulus .isize := by
    rw [BitVec.toNat_ofNat]
    change i % 2^128 < 2^64
    omega
  rw [truncateBits_of_toNat_lt small,decodeScalar_unsigned_of_lt small,BitVec.toNat_ofNat]
  rw [Nat.mod_eq_of_lt (show i < 2^128 by omega)]
  rfl

theorem compareIndex (i n : Nat) (hi : i ≤ n) (hn : n ≤ 65536) :
    evalBinOp .lt (index i) (index n) = .ok (.bool (decide (i < n))) := by
  unfold index
  delta evalBinOp
  dsimp only
  rw [ite_bool_false (by rfl),ite_bool_false (by rfl),decodeIndex i (by omega),decodeIndex n hn]
  simp

theorem compareOperands {ls mid final : List LocalSlot} {x y : Operand}
    {bs : Bytes} {i : Nat} (hi : i ≤ bs.length) (h : bs.length ≤ 65536)
    (left : evalPrimitiveOperandV2 body.locals ls (mem bs) x =
      .ok (index i,mid,mem bs))
    (right : evalPrimitiveOperandV2 body.locals mid (mem bs) y =
      .ok (index bs.length,final,mem bs)) :
    evalRvalueV2 body.locals ls (mem bs) .bool (.binaryOp .lt x y) =
      .ok (.bool (decide (i < bs.length)),final,mem bs) := by
  delta evalRvalueV2
  dsimp only
  rw [left]
  dsimp only
  rw [right]
  dsimp only
  rw [compareIndex i bs.length hi h]

abbrev tested (bs : Bytes) (a i : Nat) (old : Option Val) :=
  (((loopLocals bs a i old).set 6 empty).set 7 empty).set 8 empty
abbrev branch (bs : Bytes) (a i : Nat) (old : Option Val) :=
  pc bs (if i < bs.length then 3 else 9) 0 (tested bs a i old)

theorem guard (bs : Bytes) (a i : Nat) (old : Option Val)
    (hi : i ≤ bs.length) (h : bs.length ≤ 65536) :
    RunsToV2 prog (pc bs 1 0 (loopLocals bs a i old)) (branch bs a i old) := by
  apply runsToV2_trans (borrow bs a i old h)
  apply runsToV2_trans (measure bs a i old h)
  let ls := (measured bs a i old).set 9 dead
  let mid := ls.set 7 empty
  let done := tested bs a i old
  let flag := decide (i < bs.length)
  refine advance (c := ctx) 1 (pc bs 2 1 ls) rfl ?_
  refine .step (evalStepV2_assign_local (body := body) (bb := body.basicBlocks.get ⟨2,by decide⟩)
    (l1 := done) (l2 := done.set 6 (put (.bool flag))) (m1 := mem bs) (m2 := mem bs)
    (lid := 6) (ty := .bool) (v := .bool flag)
    (rv := .binaryOp .lt (.move ⟨7,[]⟩) (.move ⟨8,[]⟩)) rfl rfl rfl rfl
    (compareOperands (mid := mid) hi h rfl rfl) rfl rfl) ?_
  unfold branch flag
  by_cases lt : i < bs.length
  · rw [decide_eq_true lt,ite_eq_left lt]
    exact .step rfl (.refl _)
  rw [decide_eq_false lt,ite_eq_right lt]
  exact .step rfl (.refl _)

#print axioms guard

abbrev staging (bs : Bytes) (a i : Nat) (old : Option Val) :=
  ((((loopLocals bs a i old).set 6 empty).set 10 empty).set 11 empty)
abbrev copied (bs : Bytes) (a i : Nat) (old : Option Val) :=
  ((((staging bs a i old).set 11 (put (acc a))).set 12 empty).set 13 (put (index i)))
abbrev checked (bs : Bytes) (a i : Nat) :=
  (copied bs a i none).set 14 (put (index bs.length))
abbrev checkBlock := body.basicBlocks.get ⟨3,by decide⟩

theorem metadata (bs : Bytes) (a i : Nat) (old : Option Val) (h : bs.length ≤ 65536) :
    evalRvalueV2 body.locals (copied bs a i old) (mem bs) (.int .isize false)
      (.unaryOp .ptrMetadata (.copy ⟨1,[]⟩)) =
      .ok (index bs.length,copied bs a i old,mem bs) := by
  have valid : refValidInMem (mem bs) .shared (.slice elem) (arg bs) = .ok () :=
    refValid bs h
  change (match refValidInMem (mem bs) .shared (.slice elem) (arg bs) with
    | .error k => Except.error k
    | .ok () => .ok (index (size bs).toNat,copied bs a i old,mem bs)) = _
  rw [valid,len bs h]

theorem stage (bs : Bytes) (a i : Nat) (old : Option Val) :
    RunsToV2 prog (pc bs 3 0 (tested bs a i old)) (pc bs 3 8 (copied bs a i old)) := by
  let ls := staging bs a i old
  let mid := ls.set 11 (put (acc a))
  let next := (mid.set 12 empty).set 13 empty
  refine advance (c := ctx) 4 (pc bs 3 4 ls) rfl ?_
  refine .step (evalStepV2_assign_local (body := body) (bb := checkBlock)
    (l1 := ls) (l2 := mid) (m1 := mem bs) (m2 := mem bs)
    (lid := 11) (ty := .int .i64 true) (v := acc a) (rv := .use (.copy ⟨2,[]⟩))
    rfl rfl rfl rfl rfl (writePlaceDestV2_immediate_ok (oldOpt := none)
      (checkValV2_int_iff.mpr ⟨_,rfl,truncateBits_idem _ _⟩) rfl rfl) rfl) ?_
  refine advance (c := ctx) 2 (pc bs 3 7 next) rfl ?_
  refine .step ?_ (.refl _)
  exact evalStepV2_assign_local (body := body) (bb := checkBlock)
    (l1 := next) (m1 := mem bs) (lid := 13) (ty := .int .isize false) (v := index i)
    (rv := .use (.copy ⟨3,[]⟩)) rfl rfl rfl rfl rfl
    (writePlaceDestV2_immediate_ok (oldOpt := none)
      (checkValV2_int_iff.mpr ⟨_,rfl,truncateBits_idem _ _⟩) rfl rfl) rfl

/-- On a nonempty suffix the compiler's second comparison succeeds.
    Both the index and the accumulator are preserved for positive_step. -/
theorem bounds (bs : Bytes) (a i : Nat) (old : Option Val)
    (hi : i < bs.length) (h : bs.length ≤ 65536) :
    RunsToV2 prog (pc bs 1 0 (loopLocals bs a i old)) (pc bs 4 0 (checked bs a i)) := by
  apply runsToV2_trans (guard bs a i old (Nat.le_of_lt hi) h)
  rw [branch,ite_eq_left hi]
  apply runsToV2_trans (stage bs a i old)
  let ls := checked bs a i
  refine .step (evalStepV2_assign_local (body := body) (bb := checkBlock)
    (l1 := copied bs a i old) (l2 := ls) (m1 := mem bs) (m2 := mem bs)
    (lid := 14) (ty := .int .isize false) (v := index bs.length)
    (rv := .unaryOp .ptrMetadata (.copy ⟨1,[]⟩))
    rfl rfl rfl rfl (metadata bs a i old h)
    (writePlaceDestV2_immediate_ok (oldOpt := old)
      (checkValV2_int_iff.mpr ⟨_,rfl,truncateBits_idem _ _⟩) rfl rfl) rfl) ?_
  refine .step (evalStepV2_assign_local (body := body) (bb := checkBlock)
    (l1 := ls) (l2 := ls.set 15 (put (.bool (decide (i < bs.length)))))
    (m1 := mem bs) (m2 := mem bs) (lid := 15) (ty := .bool)
    (v := .bool (decide (i < bs.length)))
    (rv := .binaryOp .lt (.copy ⟨13,[]⟩) (.copy ⟨14,[]⟩)) rfl rfl rfl rfl
    (compareOperands (mid := ls) (Nat.le_of_lt hi) h rfl rfl) rfl rfl) ?_
  rw [decide_eq_true hi]
  exact advance (c := ctx) 1 (pc bs 4 0 ls) rfl (.refl _)

theorem exhausted (bs : Bytes) (a : Nat) (old : Option Val) (h : bs.length ≤ 65536) :
    RunsToV2 prog (pc bs 1 0 (loopLocals bs a bs.length old))
      (pc bs 9 0 (tested bs a bs.length old)) := by
  have run := guard bs a bs.length old (Nat.le_refl _) h
  rw [branch,ite_eq_right (Nat.lt_irrefl _)] at run
  exact run

#print axioms bounds
#print axioms exhausted
end
end Occura.Positive.Slice
