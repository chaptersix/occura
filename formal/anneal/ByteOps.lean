import BasicUTC
import Anneal.MirWp.V2StepShield

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Decimal
noncomputable section
set_option maxRecDepth 8192

abbrev ty := MirTy.int .i8 false
abbrev byte (x : Nat) := Val.scalar ⟨.i8,false,BitVec.ofNat 128 x⟩
abbrev lit (x : Nat) := Operand.constant ⟨ty,.scalar (BitVec.ofNat 128 x)⟩
abbrev put (x : Val) := LocalSlot.immediate (some x)
abbrev slot (x : Nat) := put (byte x)
abbrev empty := LocalSlot.immediate none
abbrev dead := LocalSlot.dead

theorem valid (x : Nat) (h : x < 256) : checkValV2 (byte x) ty = true := by
  refine checkValV2_int_iff.mpr ⟨_,rfl,truncateBits_of_toNat_lt ?_⟩
  rw [BitVec.toNat_ofNat]
  change x % 2^128 < 256
  omega

theorem decode (x : Nat) (h : x < 256) :
    decodeScalar ⟨.i8,false,BitVec.ofNat 128 x⟩ = x := by
  rw [decodeScalar_unsigned, BitVec.toNat_ofNat]
  change (((x % 2^128) % 256 : Nat) : Int) = x
  omega

theorem le (x y : Nat) (hx : x < 256) (hy : y < 256) :
    evalBinOp .le (byte x) (byte y) = .ok (.bool (decide (x ≤ y))) := by
  unfold byte
  delta evalBinOp
  dsimp only
  rw [ite_bool_false (by rfl), ite_bool_false (by rfl), decode x hx, decode y hy]
  simp

abbrev checked (x : Nat) := Val.tuple [byte x,.bool false]
theorem arithmetic (op : BinOp) (x y z : Nat) (hx : x < 256) (hy : y < 256) (hz : z < 256)
    (h : (op = .subWithOverflow ∧ (x : Int) - y = z) ∨
      (op = .mulWithOverflow ∧ (x : Int) * y = z) ∨
      (op = .addWithOverflow ∧ (x : Int) + y = z)) :
    evalBinOp op (byte x) (byte y) = .ok (checked z) := by
  have flag := unsigned_overflow_flag_eq .i8 (z : Int)
  have bound : ¬ ((z : Int) < 0 ∨ (z : Int) ≥ Int.ofNat (intWidthModulus .i8)) := by
    change ¬ ((z : Int) < 0 ∨ (z : Int) ≥ 256)
    omega
  rw [decide_eq_false bound] at flag
  have enc : truncateBits .i8 (bvOfInt 128 (z : Int)) = BitVec.ofNat 128 z := by
    apply BitVec.eq_of_toNat_eq
    change (truncateBits .i8 (bvOfInt 128 (Int.ofNat z))).toNat = _
    rw [truncateBits_bvOfInt_ofNat_toNat, BitVec.toNat_ofNat]
    change z % 256 = z % 2^128
    omega
  unfold byte
  rcases h with ⟨rfl,eq⟩ | ⟨rfl,eq⟩ | ⟨rfl,eq⟩ <;>
    delta evalBinOp <;> dsimp only <;>
    rw [ite_bool_false (by rfl), ite_bool_false (by rfl), decode x hx, decode y hy] <;>
    delta evalArithOp <;> dsimp only <;>
    simp only [Bool.false_and, Bool.false_eq_true, ↓reduceIte, truncateScalar_unsigned_eq,
      BinOp.isUnchecked, BinOp.isOverflowing, Bool.and_false, eq, flag] <;> rw [enc] <;> rfl

theorem castByte (n : Nat) (h : n < 256) :
    BitVec.ofNat 128 (truncateBits .i8 (BitVec.ofNat 128 n)).toNat =
      bvOfInt 128 n := by
  rw [truncateBits_of_toNat_lt,BitVec.ofNat_toNat]
  · apply BitVec.eq_of_toNat_eq
    simp [bvOfInt,intEmod]
    change n % 2^128 = (n % 2^128) % 2^128
    omega
  rw [BitVec.toNat_ofNat]
  change n % 2^128 < 256
  omega

end
end Occura.Decimal
