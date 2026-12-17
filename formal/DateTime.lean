import Clock

namespace Occura.DateTime
open Occura.Civil Occura.Clock

/-- Numeric fields after lexical recognition of RFC 5545 §3.3.5 basic
    DATE-TIME, before any zone interpretation. -/
abbrev Fields := (Int × Nat × Nat) × Int × Int × Int

inductive Outcome where
  | invalid
  | unsupportedLeapSecond
  | accepted (tick : Int)
  deriving DecidableEq

def admissible (f : Fields) : Prop :=
  supported f.1.1 f.1.2.1 f.1.2.2 ∧ validTime f.2.1 f.2.2.1 f.2.2.2

instance (f : Fields) : Decidable (admissible f) := by
  unfold admissible supported valid validTime
  infer_instance

/-- Occura's whole-second profile reserves second 60 even when another
    field is out of range. This diagnostic precedence is a profile choice.
    The tick is a civil coordinate until a time basis has been selected. -/
def validate (f : Fields) : Outcome :=
  if f.2.2.2 = 60 then .unsupportedLeapSecond
  else if admissible f then
    .accepted (tick (ordinal f.1.1 f.1.2.1 f.1.2.2) f.2.1 f.2.2.1 f.2.2.2)
  else .invalid

theorem unsupported (f : Fields) :
    validate f = .unsupportedLeapSecond ↔ f.2.2.2 = 60 := by
  unfold validate
  split <;> simp_all
  split <;> simp

theorem invalid (f : Fields) :
    validate f = .invalid ↔ f.2.2.2 ≠ 60 ∧ ¬ admissible f := by
  unfold validate
  split <;> simp_all

/-- Acceptance is exactly inverse decoding on the supported tick domain. -/
theorem accepted (f : Fields) (t : Int) :
    validate f = .accepted t ↔ domain t ∧ parts t = f := by
  constructor
  · unfold validate
    split
    · simp
    split
    · rename_i h
      intro eq
      cases eq
      exact encode h.1 h.2
    · simp
  · rintro ⟨ht,rfl⟩
    have h := decode t ht
    have ok : admissible (parts t) := ⟨h.1,h.2.1⟩
    have ne : (parts t).2.2.2 ≠ 60 := Int.ne_of_lt h.2.1.2.2.2.2.2
    unfold validate
    rw [ite_eq_right ne, ite_eq_left ok]
    exact congrArg Outcome.accepted h.2.2

theorem unique (f : Fields) (a b : Int)
    (ha : domain a ∧ parts a = f) (hb : domain b ∧ parts b = f) : a = b := by
  exact Outcome.accepted.inj (((accepted f a).mpr ha).symm.trans ((accepted f b).mpr hb))

end Occura.DateTime
