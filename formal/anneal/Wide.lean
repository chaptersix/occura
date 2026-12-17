import Anneal.MirWp.Execution
import Std

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp Anneal.Framework.StepWp

namespace Occura.Wide
noncomputable section
set_option maxHeartbeats 500000
set_option maxRecDepth 8192

def scalar (x : Int) : ScalarVal := ⟨.i64, true, truncateBits .i64 (bvOfInt 128 x)⟩
def val (x : Int) := Val.scalar (scalar x)
abbrev fits (x : Int) := -9223372036854775808 ≤ x ∧ x < 9223372036854775808

/-- Anneal stores signed i64 arguments in the low bits of a 128-bit scalar. -/
theorem decode (x : Int) (hx : fits x) : decodeScalar (scalar x) = x := by
  unfold fits at hx
  unfold scalar
  cases x with
  | ofNat n =>
    change -9223372036854775808 ≤ (n : Int) ∧ (n : Int) < 9223372036854775808 at hx
    rw [decodeScalar_signed_of_lt_half, truncateBits_bvOfInt_ofNat_toNat]
    · change ((n % 18446744073709551616 : Nat) : Int) = (n : Int)
      omega
    · rw [truncateBits_bvOfInt_ofNat_toNat]
      change n % 18446744073709551616 < 9223372036854775808
      omega
  | negSucc n =>
    rw [decodeScalar_signed_of_ge_half, truncateBits_bvOfInt_negSucc_toNat]
    · change Int.negSucc (18446744073709551616 - (18446744073709551616 - (n % 18446744073709551616 + 1)) - 1) = _
      omega
    · rw [truncateBits_bvOfInt_negSucc_toNat]
      change 9223372036854775808 ≤ 18446744073709551616 - (n % 18446744073709551616 + 1)
      omega
    · rw [truncateBits_bvOfInt_negSucc_toNat]
      change 18446744073709551616 - (n % 18446744073709551616 + 1) < 18446744073709551616
      omega

/-- Discharge both MIR division fault conditions for a positive signed divisor. -/
theorem divide (x d : Int) (hx : fits x) (hd : 0 < d) (small : d < 9223372036854775808) :
    evalBinOp .div (val x) (val d) = .ok (val (x.tdiv d)) := by
  unfold val scalar
  delta evalBinOp
  dsimp only
  rw [ite_bool_false (show BinOp.isShift .div = false from rfl), ite_bool_false (by rfl)]
  have h1 := decode x hx
  have h2 := decode d (by unfold fits; omega)
  unfold scalar at h1 h2
  rw [h1,h2]
  have h : intTdiv x d = x.tdiv d := by cases x <;> cases d <;> rfl
  have nz : (d == 0) = false := by simp; omega
  have nn : (d == -1) = false := by simp; omega
  delta evalArithOp
  dsimp only
  simp only [nz, nn, Bool.and_false, Bool.true_and, Bool.false_eq_true,
    ↓reduceIte, h, truncateScalar_signed_eq, BinOp.isUnchecked, BinOp.isOverflowing]


theorem checked (x y z : Int) (hx : fits x) (hy : fits y) (hz : fits z)
    (op : BinOp) (h : (op = .addWithOverflow ∧ z = x + y) ∨
      (op = .subWithOverflow ∧ z = x - y) ∨ (op = .mulWithOverflow ∧ z = x * y)) :
    evalBinOp op (val x) (val y) = .ok (.tuple [val z, .bool false]) := by
  have flag := signed_overflow_flag_eq .i64 z
  have bound : ¬ (z < -Int.ofNat (intWidthHalfModulus .i64) ∨ z ≥ Int.ofNat (intWidthHalfModulus .i64)) := by
    change ¬ (z < -9223372036854775808 ∨ z ≥ 9223372036854775808)
    unfold fits at hz
    omega
  rw [decide_eq_false bound] at flag
  have h1 := decode x hx
  have h2 := decode y hy
  unfold val scalar
  unfold scalar at h1 h2
  rcases h with ⟨rfl,rfl⟩ | ⟨rfl,rfl⟩ | ⟨rfl,rfl⟩ <;>
    delta evalBinOp <;> dsimp only <;>
    rw [ite_bool_false (by rfl), ite_bool_false (by rfl), h1, h2] <;>
    delta evalArithOp <;> dsimp only <;>
    simp only [Bool.false_and, Bool.false_eq_true, ↓reduceIte, truncateScalar_signed_eq,
      BinOp.isUnchecked, BinOp.isOverflowing, Bool.and_false, flag]

end
end Occura.Wide
