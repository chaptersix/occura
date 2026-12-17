import BasicUTC

namespace Occura.ClockSelector
open BasicUTC

/-- RFC 5545 §3.3.10 allows one or two decimal digits for each clock
    list item. Occura reserves a spelled second 60 as unsupported. -/
inductive Part where
  | hour | minute | second
  deriving DecidableEq

def limit : Part → Nat
  | .hour => 23
  | .minute => 59
  | .second => 60

inductive Outcome where
  | invalid | leap | value (n : Nat)
  deriving DecidableEq

def number : List Nat → Option Nat
  | [a] => if digit a then some (a - 48) else none
  | [a,b] => if digit a ∧ digit b then some (pair a b) else none
  | _ => none

def parse (p : Part) (xs : List Nat) : Outcome :=
  match number xs with
  | none => .invalid
  | some n =>
    if limit p < n then .invalid
    else if n = 60 then .leap else .value n

/-- Inverse grammar, allowing a leading zero on single-digit values. -/
def spells (xs : List Nat) (n : Nat) :=
  (n < 10 ∧ xs = [48+n]) ∨ (n < 100 ∧ xs = two n)

theorem numberExact (xs : List Nat) (n : Nat) :
    number xs = some n ↔ spells xs n := by
  constructor
  · intro h
    unfold number at h
    split at h
    · rename_i a
      split at h
      · rename_i d
        cases h
        unfold digit at d
        exact .inl ⟨by omega,by simp [show 48 + (a-48) = a by omega]⟩
      · contradiction
    · rename_i a b
      split at h
      · rename_i d
        cases h
        have ok := decimal a b d.1 d.2
        exact .inr ⟨ok.1,ok.2.symm⟩
      · contradiction
    · contradiction
  · rintro (⟨h,rfl⟩|⟨h,rfl⟩)
    · simp [number,digit,show 48 + n ≤ 57 by omega]
    · obtain ⟨x,y,z⟩ := writePair n h
      simp [two,number,x,y,z]

theorem valueExact (p : Part) (xs : List Nat) (n : Nat) :
    parse p xs = .value n ↔ spells xs n ∧ n ≤ limit p ∧ n ≠ 60 := by
  rw [← numberExact]
  unfold parse
  cases number xs with
  | none => simp
  | some v =>
    by_cases hi : limit p < v
    · simp [hi]; omega
    · by_cases leap : v = 60
      · subst v; simp [hi]; omega
      · simp [hi,leap]; omega

theorem leapExact (p : Part) (xs : List Nat) :
    parse p xs = .leap ↔ p = .second ∧ xs = [54,48] := by
  have eq : xs = [54,48] ↔ number xs = some 60 := by
    rw [numberExact]
    simp [spells,two]
  rw [eq]
  unfold parse
  cases number xs with
  | none => simp
  | some v =>
    by_cases h : v = 60
    · subst v; cases p <;> decide
    · by_cases hi : limit p < v <;> simp [h,hi]

theorem invalidExact (p : Part) (xs : List Nat) :
    parse p xs = .invalid ↔ ¬ ∃ n, spells xs n ∧ n ≤ limit p := by
  simp only [← numberExact]
  unfold parse
  cases number xs with
  | none => simp
  | some v =>
    by_cases hi : limit p < v
    · simp [hi]
    · by_cases h : v = 60 <;> simp [hi,h] <;> omega

end Occura.ClockSelector
