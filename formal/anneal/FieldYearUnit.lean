import FieldYearLow

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Field
noncomputable section
variable [mode : Mode]
open Decimal (put empty dead slot ty)
set_option maxRecDepth 16384
set_option maxHeartbeats 1200000

abbrev signed := MirTy.int .i32 true
abbrev saved (f : Bytes) (year : Int) :=
  loaded f ++ [put (Mir.val year),dead,dead,dead,dead,dead,dead,dead,
    empty,dead,empty,dead,dead,empty,dead,dead,dead,dead,dead,dead] ++ yearTail f

omit mode in
theorem validInt (x : Int) : checkValV2 (Mir.val x) signed = true :=
  checkValV2_int_iff.mpr ⟨_,rfl,truncateBits_idem _ _⟩

theorem combine (f : Bytes) (hi lo : Nat) (hh : hi < 100) (hl : lo < 100) :
    To (atPos 12 6 (yearBase f hi lo)) (atPos 15 5 (saved f (100 * (hi : Int) + lo))) := by
  let x := 100 * (hi : Int)
  let z := x + lo
  let ls := yearBase f hi lo
  let v := Val.tuple [Mir.val z,.bool false]
  have ok : checkValV2 v (.tuple [signed,.bool]) = true := by
    change checkValV2 (Mir.val z) signed && true = true
    rw [validInt]
    rfl
  have op := Mir.checked x lo z (by unfold Mir.fits x; omega) (by unfold Mir.fits; omega)
    (by unfold Mir.fits z x; omega) .addWithOverflow (.inl ⟨rfl,rfl⟩)
  refine assign (old := none) (ty := .tuple [signed,.bool]) (dst := 42)
    (mid := ls) (final := ls.set 42 (put v))
    (.binaryOp .addWithOverflow (.copy ⟨18,[]⟩) (.copy ⟨31,[]⟩)) v ok
    rfl rfl ?_ rfl rfl rfl ?_
  · have left : evalPrimitiveOperandV2 body.locals ls entryMemory (.copy ⟨18,[]⟩) =
        .ok (Mir.val x,ls,entryMemory) := rfl
    have right : evalPrimitiveOperandV2 body.locals ls entryMemory (.copy ⟨31,[]⟩) =
        .ok (Mir.val lo,ls,entryMemory) := rfl
    delta evalRvalueV2
    dsimp only
    rw [left]
    dsimp only
    rw [right]
    dsimp only
    rw [op]
  refine advance 1 (atPos 15 0 (ls.set 42 (.partialTuple [some (Mir.val z),none]))) (by cases mode <;> rfl) ?_
  refine assign (old := none) (ty := signed) (dst := 17) (mid := ls)
    (final := ls.set 17 (put (Mir.val z))) (.use (.move ⟨42,[.field 0 signed]⟩))
    (Mir.val z) (validInt _) rfl rfl rfl rfl rfl rfl ?_
  exact advance 4 (atPos 15 5 (saved f z)) (by cases mode <;> rfl) (.refl _)

/-- Every well-shaped year, including 0000, reaches the field assembly
    path with the exact mathematical value. Calendar validation occurs later. -/
theorem yearValue (f : Bytes) (h : separator (f 8))
    (ha : digits (f 0) (f 1)) (hb : digits (f 2) (f 3)) :
    let year : Int := ↑(100 * BasicUTC.pair (f 0) (f 1) + BasicUTC.pair (f 2) (f 3))
    To (state f 0 0) (atPos 15 5 (saved f year)) ∧
    decodeScalar (Mir.scalar year) = year ∧ 0 ≤ year ∧ year ≤ 9999 := by
  have hi := (BasicUTC.decimal _ _ ha.1 ha.2).1
  have lo := (BasicUTC.decimal _ _ hb.1 hb.2).1
  refine ⟨?_,Mir.decode _ (by unfold Mir.fits; omega),by omega,by omega⟩
  have steps := secondPair f h ha
  unfold Decimal.result at steps
  rw [ite_eq_left hb] at steps
  apply runsToV2_trans steps
  apply runsToV2_trans (lowPair f _ _ lo)
  rw [Int.natCast_add, Int.natCast_mul]
  exact combine f _ _ hi lo

#print axioms yearValue
end
end Occura.Field
