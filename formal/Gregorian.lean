import Std

namespace Occura.Gregorian

/-- Proleptic Gregorian years, including astronomical year zero. -/
def leap (y : Int) : Prop := 400 ∣ y ∨ (4 ∣ y ∧ ¬ 100 ∣ y)

/-- Truncating remainder, as in the Rust expression. -/
def leapTest (y : Int) : Bool :=
  y.tmod 4 == 0 && (y.tmod 100 != 0 || y.tmod 400 == 0)

theorem leapTest_correct (y : Int) : leapTest y = true ↔ leap y := by
  simp only [leapTest, Bool.and_eq_true, Bool.or_eq_true, beq_iff_eq,
    bne_iff_ne, Int.dvd_iff_tmod_eq_zero, leap]
  have h : y.tmod 400 = 0 → y.tmod 4 = 0 := by
    simp only [← Int.dvd_iff_tmod_eq_zero]
    omega
  omega

theorem leap_period (y : Int) : leap (y + 400) ↔ leap y := by
  unfold leap
  omega

/-- Inputs to the signed remainder checks in the Rust MIR. -/
theorem safe_divisor (y d : Int) (hd : d = 4 ∨ d = 100 ∨ d = 400) :
    d ≠ 0 ∧ ¬ (y = -2147483648 ∧ d = -1) := by
  omega


/-- Signed machine-width arithmetic, compared to mathematical divisibility. -/
def machineLeap (y : Int32) : Bool :=
  y % 4 == 0 && (y % 100 != 0 || y % 400 == 0)

theorem machineLeap_correct (y : Int32) : machineLeap y = true ↔ leap y.toInt := by
  rw [← leapTest_correct]
  simp only [machineLeap, leapTest, Bool.and_eq_true, Bool.or_eq_true,
    beq_iff_eq, bne_iff_ne, ne_eq, ← Int32.toInt_inj, Int32.toInt_mod]
  rfl

end Occura.Gregorian
