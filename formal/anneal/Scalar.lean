import Anneal.MirWp.Execution
import Std
import Gregorian

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp Anneal.Framework.StepWp

namespace Occura.Mir
noncomputable section
set_option maxHeartbeats 500000
set_option maxRecDepth 8192

def scalar (x : Int) : ScalarVal := ⟨.i32, true, truncateBits .i32 (bvOfInt 128 x)⟩
def val (x : Int) := Val.scalar (scalar x)
abbrev fits (x : Int) := -2147483648 ≤ x ∧ x < 2147483648

/-- Anneal stores signed i32 arguments in the low bits of a 128-bit scalar. -/
theorem decode (x : Int) (hx : fits x) : decodeScalar (scalar x) = x := by
  unfold fits at hx
  unfold scalar
  cases x with
  | ofNat n =>
    change -2147483648 ≤ (n : Int) ∧ (n : Int) < 2147483648 at hx
    rw [decodeScalar_signed_of_lt_half, truncateBits_bvOfInt_ofNat_toNat]
    · change ((n % 4294967296 : Nat) : Int) = (n : Int)
      omega
    · rw [truncateBits_bvOfInt_ofNat_toNat]
      change n % 4294967296 < 2147483648
      omega
  | negSucc n =>
    rw [decodeScalar_signed_of_ge_half, truncateBits_bvOfInt_negSucc_toNat]
    · change Int.negSucc (4294967296 - (4294967296 - (n % 4294967296 + 1)) - 1) = _
      omega
    · rw [truncateBits_bvOfInt_negSucc_toNat]
      change 2147483648 ≤ 4294967296 - (n % 4294967296 + 1)
      omega
    · rw [truncateBits_bvOfInt_negSucc_toNat]
      change 4294967296 - (n % 4294967296 + 1) < 4294967296
      omega

/-- Discharge both MIR remainder fault conditions for all three divisors. -/
theorem rem (x d : Int) (hx : fits x) (hd : 0 < d) (small : d ≤ 400) :
    evalBinOp .rem (val x) (val d) = .ok (val (x.tmod d)) := by
  unfold val scalar
  delta evalBinOp
  dsimp only
  rw [ite_bool_false (show BinOp.isShift .rem = false from rfl), ite_bool_false (by rfl)]
  have h1 := decode x hx
  have h2 := decode d (by unfold fits; omega)
  unfold scalar at h1 h2
  rw [h1,h2]
  have h : intTmod x d = x.tmod d := by cases x <;> cases d <;> rfl
  have nz : (d == 0) = false := by simp; omega
  have nn : (d == -1) = false := by simp; omega
  delta evalArithOp
  dsimp only
  simp only [nz, nn, Bool.and_false, Bool.true_and, Bool.false_eq_true,
    ↓reduceIte, h, truncateScalar_signed_eq, BinOp.isUnchecked, BinOp.isOverflowing]


theorem fitRem (y d : Int) (hd : 0 < d) (h : d ≤ 400) : fits (y.tmod d) := by
  have ht := Nat.mod_lt y.natAbs (show 0 < d.natAbs by omega)
  rw [← Int.natAbs_tmod] at ht
  unfold fits
  omega

end
end Occura.Mir
