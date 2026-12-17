import BasicUTC

namespace Occura.Positive
open BasicUTC

/-- Occura's numeric domain for COUNT and INTERVAL. -/
def upper : Nat := 2147483647

/-- Positional value over unbounded naturals. Syntax is checked separately. -/
def value : List Nat → Nat
  | [] => 0
  | b :: bs => (b - 48) * 10 ^ bs.length + value bs

def accepts (bs : List Nat) (n : Nat) :=
  bs ≠ [] ∧ (∀ b ∈ bs, digit b) ∧ value bs = n ∧ 0 < n ∧ n ≤ upper

/-- Decimal append with a bound checked before multiplication. -/
def fits (acc d : Nat) := acc < 214748364 ∨ (acc = 214748364 ∧ d ≤ 7)
instance (acc d : Nat) : Decidable (fits acc d) := by unfold fits; infer_instance

theorem guard (acc d : Nat) (hd : d < 10) :
    fits acc d ↔ 10 * acc + d ≤ upper := by
  unfold fits upper
  omega

theorem safe (acc d : Nat) (hd : d < 10) (h : fits acc d) :
    10 * acc ≤ upper ∧ 10 * acc + d ≤ upper := by
  have := (guard acc d hd).mp h
  omega

def scan : List Nat → Nat → Option Nat
  | [], acc => if 0 < acc then some acc else none
  | b :: bs, acc =>
    if digit b ∧ fits acc (b - 48) then scan bs (10 * acc + (b - 48))
    else none

theorem grows (acc : Nat) (bs : List Nat) : acc ≤ acc * 10 ^ bs.length + value bs := by
  have h : 1 ≤ 10 ^ bs.length := Nat.one_le_pow _ _ (by decide)
  have := Nat.mul_le_mul_left acc h
  omega

theorem place (acc b : Nat) (bs : List Nat) :
    acc * 10 ^ (b::bs).length + value (b::bs) =
      (10 * acc + (b-48)) * 10 ^ bs.length + value bs := by
  rw [List.length_cons,value,Nat.pow_succ,Nat.add_mul]
  ac_rfl

theorem scanExact (bs : List Nat) (acc n : Nat) (ha : acc ≤ upper) :
    scan bs acc = some n ↔ (∀ b ∈ bs, digit b) ∧
      acc * 10 ^ bs.length + value bs = n ∧ 0 < n ∧ n ≤ upper := by
  induction bs generalizing acc with
  | nil =>
    simp [scan,value]
    omega
  | cons b bs ih =>
    rw [scan,place,List.forall_mem_cons]
    split
    · rename_i h
      have small : b - 48 < 10 := by have := h.1; unfold digit at this; omega
      rw [ih _ (safe _ _ small h.2).2]
      simp [h.1]
    · rename_i bad
      simp only [reduceCtorEq,false_iff]
      rintro ⟨⟨db,_⟩,rfl,_,bound⟩
      have small : b - 48 < 10 := by unfold digit at db; omega
      exact bad ⟨db,(guard _ _ small).mpr (Nat.le_trans (grows _ _) bound)⟩

theorem exactValue (bs : List Nat) (n : Nat) :
    scan bs 0 = some n ↔ accepts bs n := by
  rw [scanExact bs 0 n (Nat.zero_le _)]
  cases bs <;> simp [accepts,value] <;> omega

theorem rejected (bs : List Nat) :
    scan bs 0 = none ↔ ¬ ∃ n, accepts bs n := by
  simp only [← exactValue]
  cases scan bs 0 <;> simp

/-- The independent widened accumulator used by the bounded Rust check. -/
def wide (bs : List Nat) (acc : Nat) :=
  bs.foldl (fun a b => 10 * a + (b - 48)) acc

theorem wideExact (bs : List Nat) (acc : Nat) :
    wide bs acc = acc * 10 ^ bs.length + value bs := by
  induction bs generalizing acc with
  | nil => simp [wide,value]
  | cons b bs ih =>
    rw [place]
    exact ih _

theorem wideBound (bs : List Nat) (digits : ∀ b ∈ bs, digit b) :
    value bs < 10 ^ bs.length := by
  induction bs with
  | nil => decide
  | cons b bs ih =>
    obtain ⟨db,rest⟩ := List.forall_mem_cons.mp digits
    have smaller := ih rest
    have h := Nat.mul_le_mul_right (10 ^ bs.length) (show b - 48 ≤ 9 by unfold digit at db; omega)
    rw [value,List.length_cons,Nat.pow_succ]
    omega

theorem wideSafe (bs : List Nat) (digits : ∀ b ∈ bs, digit b) (h : bs.length ≤ 11) :
    wide bs 0 < 2 ^ 64 := by
  have bound := Nat.pow_le_pow_right (show 0 < 10 by decide) h
  have := wideBound bs digits
  rw [wideExact,Nat.zero_mul,Nat.zero_add]
  omega

/-- A second check compares only low bits on successful inputs. -/
def low (bs : List Nat) (acc : Nat) :=
  bs.foldl (fun a b => (10 * a + (b - 48)) % 2^32) acc

theorem lowExact (bs : List Nat) (acc : Nat) :
    low bs (acc % 2^32) = wide bs acc % 2^32 := by
  induction bs generalizing acc with
  | nil => rfl
  | cons b bs ih =>
    change low bs ((10 * (acc % 2^32) + (b-48)) % 2^32) = wide bs (10 * acc + (b-48)) % 2^32
    rw [← ih]
    congr 1
    omega

theorem lowAccepted (bs : List Nat) (n : Nat) (h : accepts bs n) :
    low bs 0 = n := by
  have eq := lowExact bs 0
  rw [wideExact,Nat.zero_mul,Nat.zero_add,h.2.2.1] at eq
  have bound := h.2.2.2.2
  unfold upper at bound
  exact eq.trans (Nat.mod_eq_of_lt (by omega))

end Occura.Positive
