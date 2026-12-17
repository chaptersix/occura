import Gregorian
import Series

namespace Occura.Civil
open Occura.Series

/-- Gregorian month lengths, indexed from January = 1. Zero denotes an
    invalid month in this mathematical table, never a valid calendar length. -/
def length (y : Int) (m : Nat) : Nat :=
  [0, 31, if Gregorian.leapTest y then 29 else 28, 31, 30, 31, 30,
   31, 31, 30, 31, 30, 31][m]?.getD 0

def before (y : Int) : Nat → Nat
  | 0 => 0
  | m+1 => before y m + length y m

def valid (y : Int) (m d : Nat) : Prop :=
  1 ≤ m ∧ m ≤ 12 ∧ 1 ≤ d ∧ d ≤ length y m

def ordinal (y : Int) (m d : Nat) : Int :=
  jan y + before y m + d - 1

theorem february (y : Int) : length y 2 = 29 ↔ Gregorian.leap y := by
  rw [← Gregorian.leapTest_correct]
  unfold length
  cases Gregorian.leapTest y <;> decide

theorem total (y : Int) : jan y + before y 13 = jan (y+1) := by
  have h := year_length y
  by_cases leap : 400 ∣ y ∨ (4 ∣ y ∧ ¬100 ∣ y)
  · have e := (Gregorian.leapTest_correct y).mpr leap
    have days : before y 13 = 366 := by simp [before, length, e]
    rw [ite_eq_left leap] at h
    omega
  · have e : Gregorian.leapTest y = false := by
      apply Bool.eq_false_iff.mpr
      exact fun he => leap ((Gregorian.leapTest_correct y).mp he)
    have days : before y 13 = 365 := by simp [before, length, e]
    rw [ite_eq_right leap] at h
    omega

theorem monotone (y : Int) {m n : Nat} (h : m ≤ n) : before y m ≤ before y n := by
  induction h with
  | refl => exact Nat.le_refl _
  | step _ ih => rw [before]; omega

theorem jan_mono (a b : Int) (h : a ≤ b) : jan a ≤ jan b := by
  simp only [jan]
  omega

/-- Binary search between bracketing January boundaries. -/
def locate (day lo hi : Int) : Int :=
  if hi - lo > 1 then
    let mid := (lo + hi) / 2
    if jan mid ≤ day then locate day mid hi else locate day lo mid
  else lo
termination_by (hi - lo).toNat
decreasing_by all_goals omega

theorem bracket (day lo hi : Int) (a : jan lo ≤ day) (b : day < jan hi) :
    let y := locate day lo hi
    lo ≤ y ∧ y < hi ∧ jan y ≤ day ∧ day < jan (y+1) := by
  have lt : lo < hi := by
    by_cases h : hi ≤ lo
    · have := jan_mono _ _ h; omega
    · omega
  rw [locate]
  split
  · dsimp only
    split
    · have := bracket day ((lo+hi)/2) hi (by assumption) b
      dsimp only at *
      omega
    · have := bracket day lo ((lo+hi)/2) a (by omega)
      dsimp only at *
      omega
  · have : hi = lo+1 := by omega
    subst hi
    exact ⟨Int.le_refl _, lt, a, b⟩
termination_by (hi - lo).toNat
decreasing_by all_goals omega

/-- Consume complete months with a zero-based residual. The domain proof
    below shows the month 13 fallback is unreachable for supported days. -/
def consume (y : Int) (m r : Nat) : Nat × Nat :=
  if m ≤ 12 ∧ length y m ≤ r then
    consume y (m+1) (r - length y m)
  else (m, r+1)
termination_by 13 - m
decreasing_by omega

theorem consumed (y : Int) (m r : Nat) (hm : 1 ≤ m)
    (h : before y m + r < before y 13) :
    valid y (consume y m r).1 (consume y m r).2 ∧
      before y (consume y m r).1 + (consume y m r).2 = before y m + r + 1 := by
  have upper : m ≤ 12 := by
    by_cases h' : 13 ≤ m
    · have := monotone y h'; omega
    · omega
  rw [consume]
  split
  · have ih := consumed y (m+1) (r - length y m) (by omega) (by rw [before]; omega)
    rw [show before y (m+1) = before y m + length y m by rfl] at ih
    rw [show before y m + r = before y m + length y m + (r - length y m) by omega]
    exact ih
  · simp only [valid]
    omega
termination_by 13 - m
decreasing_by omega

def civil (day : Int) : Int × Nat × Nat :=
  let y := locate day 1 10000
  (y, consume y 1 (day - jan y).toNat)

def supported (y : Int) (m d : Nat) := 1 ≤ y ∧ y ≤ 9999 ∧ valid y m d

theorem date_bounds {y : Int} {m d : Nat} (h : valid y m d) :
    jan y ≤ ordinal y m d ∧ ordinal y m d < jan (y+1) := by
  obtain ⟨_, hi, _, _⟩ := h
  have ht := monotone y (show m+1 ≤ 13 by omega)
  rw [before] at ht
  have := total y
  unfold ordinal
  omega

theorem decode_day (day : Int) (lo : 0 ≤ day) (hi : day < 3652059) :
    let (y,m,d) := civil day
    supported y m d ∧ ordinal y m d = day := by
  have b := bracket day 1 10000 lo hi
  let y := locate day 1 10000
  change 1 ≤ y ∧ y < 10000 ∧ jan y ≤ day ∧ day < jan (y+1) at b
  have ht := total y
  have h1 : before y 1 = 0 := rfl
  have c := consumed y 1 (day - jan y).toNat (by decide) (by omega)
  unfold civil
  change (let (m,d) := consume y 1 (day - jan y).toNat
          supported y m d ∧ ordinal y m d = day)
  cases he : consume y 1 (day - jan y).toNat with
  | mk m d =>
    rw [he] at c
    simp only at c
    simp only [supported, ordinal]
    exact ⟨⟨b.1, by omega, c.1⟩, by omega⟩

theorem unique {y z : Int} {m n d e : Nat} (h : valid y m d) (k : valid z n e)
    (eq : ordinal y m d = ordinal z n e) : y = z ∧ m = n ∧ d = e := by
  have a := date_bounds h
  have b := date_bounds k
  have yz : y = z := by
    by_cases lt : y < z
    · have := jan_mono (y+1) z (by omega); omega
    by_cases gt : z < y
    · have := jan_mono (z+1) y (by omega); omega
    omega
  subst z
  unfold ordinal at eq
  unfold valid at h k
  by_cases lt : m < n
  · have bound := monotone y (show m+1 ≤ n by omega)
    rw [before] at bound
    omega
  by_cases gt : n < m
  · have bound := monotone y (show n+1 ≤ m by omega)
    rw [before] at bound
    omega
  have : m = n := by omega
  subst n
  exact ⟨rfl, rfl, by omega⟩

theorem encode_date {y : Int} {m d : Nat} (h : supported y m d) :
    0 ≤ ordinal y m d ∧ ordinal y m d < 3652059 ∧
      civil (ordinal y m d) = (y,m,d) := by
  have a := date_bounds h.2.2
  have lo := Int.le_trans (jan_mono 1 y h.1) a.1
  have hi := Int.lt_of_lt_of_le a.2 (jan_mono (y+1) 10000 (by unfold supported at h; omega))
  refine ⟨lo, hi, ?_⟩
  have dec := decode_day _ lo hi
  cases he : civil (ordinal y m d) with
  | mk z md =>
    obtain ⟨n,e⟩ := md
    rw [he] at dec
    obtain ⟨rfl,rfl,rfl⟩ := unique dec.1.2.2 h.2.2 dec.2
    rfl

end Occura.Civil
