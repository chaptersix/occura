import DayGuard
open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp Occura.Date Occura.Mir
namespace Occura.Valid
noncomputable section
set_option maxHeartbeats 5000000
set_option maxRecDepth 8192

abbrev outer (y m d : Val) : FrameState := ⟨2,0,5,base y m d,none,none,none⟩
abbrev monthFrame (b i : Nat) (locals : List LocalSlot) : FrameState :=
  ⟨1,b,i,locals,none,some ⟨4,[]⟩,some 1⟩
abbrev monthStack (f : FrameState) (y m d : Val) :=
  stackStateV2 [f,outer y m d] ⟨[]⟩ entryMemory
abbrev inner (y : Val) (m : Nat) (d : Val) :=
  monthStack (monthFrame 0 0 (initLocalsLoop Captured.body_1 [y,byte m] 0 Captured.body_1.locals))
    y (byte m) d

/-- After the call to days_in_month, the validator must resume at block 1.
    Five steps return a valid non-February length. Eleven construct and
    return InvalidMonth. February takes the separate nested call path. -/
def branch (yr : Int) (y d : Val) (m : Nat) :=
  if m = 2 then True else
    walk 2 (if 1 ≤ m ∧ m ≤ 12 then 5 else 11) (inner y m d) =
      some (resume y (byte m) d (expected yr m))


def casesThrough (yr : Int) (y d : Val) : Nat → Prop
  | 0 => True
  | k+1 => casesThrough yr y d k ∧ branch yr y d k

theorem bytes (yr : Int) (y d : Val) : casesThrough yr y d 256 := by
  simp only [casesThrough]
  repeat' first | constructor | rfl

theorem simple (yr : Int) (y d : Val) (m : Nat) (hm : m < 256) (hne : m ≠ 2) :
    To 2 (inner y m d) (resume y (byte m) d (expected yr m)) := by
  have get (k : Nat) (h : casesThrough yr y d k) (lt : m < k) : branch yr y d m := by
    induction k with
    | zero => omega
    | succ k ih =>
      rw [casesThrough] at h
      by_cases hmk : m = k
      · exact hmk.symm ▸ h.2
      · exact ih h.1 (by omega)
  have eq := get 256 (bytes yr y d) hm
  simp only [branch, hne, ↓reduceIte] at eq
  exact advance _ _ eq (.refl _)

end
end Occura.Valid
