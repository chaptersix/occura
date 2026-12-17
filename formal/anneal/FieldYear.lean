import FieldCentury
import Scalar

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Field
noncomputable section
variable [mode : Mode]
open Decimal (put empty dead slot ty)
set_option maxRecDepth 16384
set_option maxHeartbeats 900000

abbrev flow (n : Nat) := put (.adtVal 0 (.tuple [Decimal.byte n]))
abbrev high (n : Nat) := put (Mir.val (100 * (n : Int)))
abbrev someByte (n : Nat) := Val.optionVal (some (Decimal.byte n))
abbrev yearTail (f : Bytes) := (locals f).drop 37
abbrev loaded (f : Bytes) :=
  [empty,put (array f),empty,slot (f 0),slot (f 1),slot (f 2),slot (f 3),
   slot (f 4),slot (f 5),slot (f 6),slot (f 7),slot (f 9),slot (f 10),
   slot (f 11),slot (f 12),slot (f 13),slot (f 14)]

abbrev yearSlots (f : Bytes) (n : Nat) : Fin (edge .year).dst → LocalSlot :=
  fun i => (loaded f ++ [empty,high n,dead,dead,flow n,dead,dead,dead,
    empty,dead,empty,dead,dead,empty,empty,empty,empty])[i.val]'(by exact i.isLt)

abbrev prepared (f : Bytes) (n : Nat) :=
  layout .year (yearSlots f n) (yearTail f) empty empty dead

def scaling (f : Bytes) (n : Nat) :=
  walk 22 (returned f (tailSlots f) (someByte n)) = some (atPos 9 7 (prepared f n))

def scales (f : Bytes) : Nat → Prop
  | 0 => True
  | n+1 => scales f n ∧ scaling f n

set_option maxHeartbeats 9500000 in
/-- Only the century value is enumerated. Every input byte remains symbolic.
    Replay the Option branch, widening cast, checked product and assertion. -/
theorem allCenturies (f : Bytes) : scales f 100 := by
  cases mode <;> simp only [scales]
  repeat' first | constructor | rfl

theorem scale (f : Bytes) (n : Nat) (hn : n < 100) :
    To (returned f (tailSlots f) (someByte n)) (atPos 9 7 (prepared f n)) := by
  have get (k : Nat) (h : scales f k) (lt : n < k) : scaling f n := by
    induction k with
    | zero => omega
    | succ k ih =>
      rw [scales] at h
      by_cases e : n = k
      · exact e.symm ▸ h.2
      · exact ih h.1 (by omega)
  exact advance 22 _ (get 100 (allCenturies f) hn) (.refl _)

end
end Occura.Field
