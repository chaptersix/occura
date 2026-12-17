import FieldYearCall

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Field
noncomputable section
variable [mode : Mode]
open Decimal (put empty dead slot ty)
set_option maxRecDepth 16384
set_option maxHeartbeats 900000

abbrev yearBase (f : Bytes) (hi lo : Nat) :=
  loaded f ++ [empty,high hi,dead,dead,flow hi,dead,dead,dead,
    empty,dead,empty,dead,dead,empty,put (Mir.val lo),dead,flow lo,dead,dead,dead] ++ yearTail f

def widen (f : Bytes) (hi lo : Nat) :=
  walk 13 (yearReturn f hi (someByte lo)) = some (atPos 12 6 (yearBase f hi lo))

def widens (f : Bytes) (hi : Nat) : Nat → Prop
  | 0 => True
  | n+1 => widens f hi n ∧ widen f hi n

set_option maxHeartbeats 9500000 in
theorem allLow (f : Bytes) (hi : Nat) : widens f hi 100 := by
  cases mode <;> simp only [widens]
  repeat' first | constructor | rfl

theorem lowPair (f : Bytes) (hi lo : Nat) (hlo : lo < 100) :
    To (yearReturn f hi (someByte lo)) (atPos 12 6 (yearBase f hi lo)) := by
  have get (k : Nat) (h : widens f hi k) (lt : lo < k) : widen f hi lo := by
    induction k with
    | zero => omega
    | succ k ih =>
      rw [widens] at h
      by_cases e : lo = k
      · exact e.symm ▸ h.2
      · exact ih h.1 (by omega)
  exact advance 13 _ (get 100 (allLow f hi) hlo) (.refl _)

end
end Occura.Field
