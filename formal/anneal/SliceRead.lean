import SliceGuard

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Positive.Slice
noncomputable section
set_option maxRecDepth 8192
set_option maxHeartbeats 800000

abbrev byte (b : Fin 256) := Val.scalar ⟨.i8,false,BitVec.ofNat 128 b.val⟩
abbrev stored (b : Fin 256) := AllocByte.init (UInt8.ofNat b.val)

theorem oneByte (bs : Bytes) (i : Nat) (hi : i < bs.length) :
    ((data bs).drop i).take 1 = [stored bs[i]] := by
  induction bs generalizing i with
  | nil => simp at hi
  | cons b bs ih =>
    cases i with
    | zero => rfl
    | succ i => exact ih i (Nat.lt_of_succ_lt_succ hi)

theorem inBounds (bs : Bytes) (i : Nat) (hi : i < bs.length) :
    isInBounds (alloc bs) i 1 = true := by
  change Nat.ble (i+1) (data bs).length = true
  rw [data,List.length_map,Nat.ble_eq]
  exact hi

theorem aligned (bs : Bytes) (i : Nat) : isAligned (alloc bs) i 0 = true := by
  change (true && Nat.beq (i % 1) 0) = true
  rw [Nat.mod_one]
  rfl

theorem readByte (bs : Bytes) (i : Nat) (hi : i < bs.length) :
    readBytes (mem bs) ⟨1,i⟩ 1 0 = .ok [stored bs[i]] := by
  rw [readBytes_ok_of_alloc (a := alloc bs) rfl rfl (inBounds bs i hi) (aligned bs i)]
  exact congrArg Except.ok (oneByte bs i hi)

theorem small (b : Fin 256) :
    truncateBits .i8 (BitVec.ofNat 128 b.val) = BitVec.ofNat 128 b.val := by
  apply truncateBits_of_toNat_lt
  rw [BitVec.toNat_ofNat]
  change b.val % 2^128 < 256
  omega

theorem decodeByte (b : Fin 256) :
    decodeValV2 profileV2TargetEndian elem [stored b] = .ok (some (byte b)) := by
  have little : decodeUInt .little [UInt8.ofNat b.val] = b.val := by
    change b.val % 256 + 256 * 0 = b.val
    omega
  change (match evalConstLit elem (.scalar (BitVec.ofNat 128
      (decodeUInt .little [UInt8.ofNat b.val]))) with
    | .ok v => Except.ok (some v)
    | .error k => .error k) = _
  rw [little]
  change (match (if (truncateBits .i8 (BitVec.ofNat 128 b.val) != BitVec.ofNat 128 b.val)
      then Except.error FaultKind.unsupported
      else Except.ok (Val.scalar ⟨.i8,false,truncateBits .i8 (BitVec.ofNat 128 b.val)⟩)) with
    | .ok v => Except.ok (some v)
    | .error k => .error k) = _
  rw [small]
  simp [byte]

theorem loadAt (bs : Bytes) (i : Nat) (hi : i < bs.length) :
    loadIndirectV2 (mem bs) elem ⟨1,i⟩ = .ok (some (byte bs[i])) := by
  change (match readBytes (mem bs) ⟨1,i⟩ 1 0 with
    | .error k => Except.error k
    | .ok xs => decodeValV2 profileV2TargetEndian elem xs) = _
  rw [readByte bs i hi]
  exact decodeByte _

abbrev projection (i : Nat) := [ProjectionElem.constantIndex i (i+1) false]
abbrev source : Place := ⟨1,[.deref,.index 13]⟩

theorem resolve (bs : Bytes) (a i : Nat) (hi : i < bs.length) (h : bs.length ≤ 65536) :
    resolveIndexProjsV2 body.locals (checked bs a i) (mem bs) [.index 13] =
      .ok (projection i) := by
  have idx : readIndexLocalV2 body.locals (checked bs a i) (mem bs) 13 = .ok i := by
    change Except.ok (truncateBits .isize (BitVec.ofNat 128 i)).toNat = _
    have small : (BitVec.ofNat 128 i).toNat < intWidthModulus .isize := by
      rw [BitVec.toNat_ofNat]
      change i % 2^128 < 2^64
      omega
    rw [truncateBits_of_toNat_lt small,BitVec.toNat_ofNat,Nat.mod_eq_of_lt (by omega)]
  rw [resolveIndexProjsV2,idx]
  rfl

theorem address (bs : Bytes) (i : Nat) (hi : i < bs.length) (h : bs.length ≤ 65536) :
    sliceElemAddrV2 (mem bs) elem ptr (size bs).toNat (projection i) =
      .ok (elem,1,i) := by
  have offset : constantIndexOffset bs.length i (i+1) false = .ok i := by
    unfold constantIndexOffset
    rw [Nat.ble_eq.mpr hi,Nat.blt_eq.mpr hi]
    rfl
  rw [len bs h,projection,sliceElemAddrV2]
  dsimp only
  rw [offset]
  change (if !isInBounds (alloc bs) (0+i*1) 1 || !isAligned (alloc bs) (0+i*1) 0 then
      Except.error FaultKind.undefined else .ok (elem,1,0+i*1+0)) = _
  rw [Nat.mul_one,Nat.zero_add,inBounds bs i hi,aligned,Nat.add_zero]
  rfl

theorem read (bs : Bytes) (a i : Nat) (hi : i < bs.length) (h : bs.length ≤ 65536) :
    readPlaceV2 body.locals (checked bs a i) (mem bs) false source =
      .ok (elem,some (byte bs[i]),checked bs a i,mem bs) := by
  change (match resolveIndexProjsV2 body.locals (checked bs a i) (mem bs) [.index 13] with
    | .error k => Except.error k
    | .ok rest => readDerefSliceV2 (checked bs a i) (mem bs) (.slice elem)
        (ParserFrame.put (arg bs)) rest) = _
  rw [resolve bs a i hi h]
  change (match sliceElemAddrV2 (mem bs) elem ptr (size bs).toNat (projection i) with
    | .error k => Except.error k
    | .ok (ty,aid,off) => match loadIndirectV2 (mem bs) ty ⟨aid,off⟩ with
      | .error k => Except.error k
      | .ok v => .ok (ty,v,checked bs a i,mem bs)) = _
  rw [address bs i hi h]
  dsimp only
  rw [loadAt bs i hi]

abbrev loaded (bs : Bytes) (a i : Nat) (b : Fin 256) :=
  (checked bs a i).set 12 (ParserFrame.put (byte b))

/-- The index comparison, bounds check and copy select the same byte
    as list indexing and leave the caller allocation unchanged. -/
theorem readStep (bs : Bytes) (a i : Nat) (old : Option Val)
    (hi : i < bs.length) (h : bs.length ≤ 65536) :
    RunsToV2 prog (pc bs 1 0 (loopLocals bs a i old))
      (pc bs 4 1 (loaded bs a i bs[i])) := by
  apply runsToV2_trans (bounds bs a i old hi h)
  refine .step ?_ (.refl _)
  refine evalStepV2_assign_local (body := body) (bb := body.basicBlocks.get ⟨4,by decide⟩)
    (l1 := checked bs a i) (m1 := mem bs) (lid := 12) (ty := elem) (v := byte bs[i])
    (rv := .use (.copy source)) rfl rfl rfl rfl ?_
    (writePlaceDestV2_immediate_ok (oldOpt := none)
      (checkValV2_int_iff.mpr ⟨_,rfl,small _⟩) rfl rfl) ?_
  · unfold evalRvalueV2 evalOperandToSlotV2
    dsimp only
    rw [read bs a i hi h]
    rfl
  · rfl

#print axioms loadAt
#print axioms readStep
end
end Occura.Positive.Slice
