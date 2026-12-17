import ParserFrame

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Positive.Slice
noncomputable section
set_option maxRecDepth 8192
set_option maxHeartbeats 600000

abbrev Bytes := List (Fin 256)
abbrev body := Captured.body_3
abbrev prog := entryProgForBody Captured.program 3
abbrev elem := MirTy.int .i8 false
abbrev param := MirTy.ref .shared (.slice elem)
abbrev ptr : PtrVal := ⟨some 1,0,.isize⟩
abbrev size (bs : Bytes) := UInt64.ofNat bs.length
abbrev arg (bs : Bytes) := Val.slicePtr ptr (size bs)
abbrev data (bs : Bytes) := bs.map (fun b => AllocByte.init (UInt8.ofNat b.val))
abbrev alloc (bs : Bytes) : Allocation := ⟨1,0,.shared,data bs,true⟩
abbrev caller (bs : Bytes) : CallerMemory := ⟨[alloc bs]⟩
abbrev query (bs : Bytes) : Query := { args := [arg bs], callerMem := caller bs }
abbrev mem (bs : Bytes) := entryMemoryForArgsV2 (caller bs) [param] [arg bs]
abbrev base (bs : Bytes) := initLocalsLoop body [arg bs] 0 body.locals
abbrev pc (bs : Bytes) (block idx : Nat) (ls : List LocalSlot) : State :=
  ⟨[⟨3,block,idx,ls,none,none,none⟩],caller bs,mem bs⟩

theorem initBytes (bs : Bytes) : isSliceAllInit (data bs) = true := by
  induction bs with
  | nil => rfl
  | cons b bs ih => exact ih

theorem len (bs : Bytes) (h : bs.length ≤ 65536) : (size bs).toNat = bs.length := by
  change bs.length % 2^64 = bs.length
  omega

theorem bound (bs : Bytes) (h : bs.length ≤ 65536) :
    Nat.blt bs.length isizeMaxBytes = true := by
  apply Nat.blt_eq.mpr
  change bs.length < 2^63
  omega

theorem valid (bs : Bytes) (h : bs.length ≤ 65536) :
    validCallerMemory (caller bs) = true := by
  change Nat.blt (data bs).length isizeMaxBytes && true && true = true
  rw [data,List.length_map,bound bs h]
  rfl

theorem raw (bs : Bytes) (h : bs.length ≤ 65536) :
    sliceRefRawCheck (entryMemoryWithCaller (caller bs)) false 1 0 ptr (size bs) =
      .ok (some (alloc bs)) := by
  unfold sliceRefRawCheck
  simp only [len bs h,Nat.mul_one,bound bs h,Bool.not_true,Bool.false_eq_true,↓reduceIte]
  have ok : isInBounds (alloc bs) 0 bs.length = true := by
    change Nat.ble (0 + bs.length) (data bs).length = true
    rw [Nat.zero_add,data,List.length_map,Nat.ble_eq]
    exact Nat.le_refl _
  change (if !isInBounds (alloc bs) 0 bs.length || false then
    Except.error FaultKind.undefined else .ok (some (alloc bs))) = _
  rw [ok]
  rfl

theorem refValid (bs : Bytes) (h : bs.length ≤ 65536) :
    refValidInMem (entryMemoryWithCaller (caller bs)) .shared (.slice elem) (arg bs) = .ok () := by
  have ok : sliceFromRawPartsCheck (entryMemoryWithCaller (caller bs)) false 1 0 ptr (size bs) =
      .ok (arg bs) := by
    unfold sliceFromRawPartsCheck
    rw [raw bs h]
    change (if !isSliceAllInit (((data bs).drop 0).take ((size bs).toNat * 1)) then
      Except.error FaultKind.undefined else .ok (arg bs)) = _
    rw [len bs h,Nat.mul_one,List.drop_zero,List.take_of_length_le (by simp [data]),initBytes]
    rfl
  change (match sliceFromRawPartsCheck (entryMemoryWithCaller (caller bs)) false 1 0 ptr (size bs) with
    | .error k => Except.error k
    | .ok _ => .ok ()) = _
  rw [ok]

theorem entry (bs : Bytes) (h : bs.length ≤ 65536) :
    initStateV2 prog (query bs) = .ok (pc bs 0 0 (base bs)) := by
  have refs : refsValidInMemList (entryMemoryWithCaller (caller bs)) [param] [arg bs] = true := by
    unfold refsValidInMemList refsValidInMem
    rw [refValid bs h]
    rfl
  exact initStateV2_ok_of (p := prog) (q := query bs) (body := body)
    rfl rfl (valid bs h) rfl rfl rfl rfl rfl rfl rfl rfl rfl refs rfl

open ParserFrame (put empty)
abbrev index (n : Nat) := Val.scalar ⟨.isize,false,truncateBits .isize (BitVec.ofNat 128 n)⟩
abbrev acc (a : Nat) := Val.scalar ⟨.i64,true,truncateBits .i64 (BitVec.ofNat 128 a)⟩

/-- Slot 14 retains the metadata read on the previous iteration. -/
abbrev loopLocals (bs : Bytes) (a i : Nat) (old : Option Val) :=
  ((((base bs).set 2 (put (acc a))).set 3 (put (index i))).set 4 (liveUninitSlot .unit)).set 14
    (.immediate old)
abbrev initial (bs : Bytes) := loopLocals bs 0 0 none
abbrev ctx : ParserFrame.Context := ⟨3,3,none,none,[]⟩
theorem start (bs : Bytes) : RunsToV2 prog (pc bs 0 0 (base bs)) (pc bs 1 0 (initial bs)) := by
  exact ParserFrame.advance (c := ctx) 6 (pc bs 1 0 (initial bs)) rfl (.refl _)

abbrev pending (bs : Bytes) (a i : Nat) (old : Option Val) :=
  ((((loopLocals bs a i old).set 6 empty).set 7 (put (index i))).set 8 empty).set 9 empty
abbrev borrowed (bs : Bytes) (a i : Nat) (old : Option Val) :=
  (pending bs a i old).set 9 (put (arg bs))
abbrev measured (bs : Bytes) (a i : Nat) (old : Option Val) :=
  (pending bs a i old).set 8 (put (index bs.length))
abbrev header := body.basicBlocks.get ⟨1,by decide⟩

theorem borrow (bs : Bytes) (a i : Nat) (old : Option Val) (h : bs.length ≤ 65536) :
    RunsToV2 prog (pc bs 1 0 (loopLocals bs a i old)) (pc bs 1 6 (borrowed bs a i old)) := by
  let ls := ((loopLocals bs a i old).set 6 empty).set 7 empty
  refine ParserFrame.advance (c := ctx) 2 (pc bs 1 2 ls) rfl ?_
  refine .step (evalStepV2_assign_local (body := body) (bb := header)
    (l1 := ls) (l2 := ls.set 7 (put (index i))) (m1 := mem bs) (m2 := mem bs)
    (lid := 7) (ty := .int .isize false) (v := index i) (rv := .use (.copy ⟨3,[]⟩))
    rfl rfl rfl rfl rfl (writePlaceDestV2_immediate_ok (oldOpt := none)
      (checkValV2_int_iff.mpr ⟨_,rfl,truncateBits_idem _ _⟩) rfl rfl) rfl) ?_
  refine ParserFrame.advance (c := ctx) 2 (pc bs 1 5 (pending bs a i old)) rfl ?_
  refine .step ?_ (.refl _)
  exact evalStepV2_assign_local (body := body) (bb := header)
    (l1 := pending bs a i old) (m1 := mem bs) (lid := 9) (ty := param) (v := arg bs)
    (rv := .ref .shared ⟨1,[.deref]⟩) rfl rfl rfl rfl
    (evalRvalueV2_ref_deref_ok (srcMut := .shared) rfl rfl rfl (refValid bs h))
    rfl rfl

theorem measure (bs : Bytes) (a i : Nat) (old : Option Val) (h : bs.length ≤ 65536) :
    RunsToV2 prog (pc bs 1 6 (borrowed bs a i old)) (pc bs 2 0 (measured bs a i old)) := by
  refine .step ?_ (.refl _)
  refine evalStepV2_coreCall_ok (body := body) (bb := header)
    (f := frameV2 3 1 6 (borrowed bs a i old)) (callers := [])
    (m1 := mem bs) (m2 := mem bs) (op := .sliceLen) (args := [.move ⟨9,[]⟩])
    (dst := ⟨8,[]⟩) (target := 2) (uw := .continue_) (dstTy := .int .isize false)
    (typedArgs := [(param,arg bs)]) (resVal := index bs.length)
    (locals1 := pending bs a i old) (locals2 := measured bs a i old)
    rfl rfl rfl rfl rfl rfl rfl ?_ ?_ ?_
  · rfl
  · have result : execCoreCallOp (mem bs) .sliceLen [(param,arg bs)] (.int .isize false) =
        .ok (index bs.length) := by
      change (match refValidInMem (entryMemoryWithCaller (caller bs)) .shared (.slice elem) (arg bs) with
        | .error k => Except.error k
        | .ok () => .ok (index (size bs).toNat)) = _
      rw [refValid bs h,len bs h]
    change execCoreCallWithMemOutcome (mem bs) .sliceLen [(param,arg bs)] (.int .isize false) = _
    unfold execCoreCallWithMemOutcome
    rw [result]
  · exact writePlaceV2_immediate_ok (oldOpt := none)
      (checkValV2_int_iff.mpr ⟨_,rfl,truncateBits_idem _ _⟩) rfl rfl

/-- The first loop guard receives the exact length of the caller's byte
    list. The slice reborrow and length call preserve caller memory. -/
theorem firstLength (bs : Bytes) (h : bs.length ≤ 65536) :
    ∃ s, initStateV2 prog (query bs) = .ok s ∧
      RunsToV2 prog s (pc bs 2 0 (measured bs 0 0 none)) := by
  exact ⟨_,entry bs h,runsToV2_trans (start bs)
    (runsToV2_trans (borrow bs 0 0 none h) (measure bs 0 0 none h))⟩

#print axioms entry
#print axioms firstLength
end
end Occura.Positive.Slice
