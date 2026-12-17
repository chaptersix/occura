import DayGuard
open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp Occura.Date Occura.Mir
namespace Occura.Valid
noncomputable section
set_option maxHeartbeats 5000000
set_option maxRecDepth 8192

abbrev outer (c : Option FrameState) (y m d : Val) : FrameState := ParserFrame.frame (context c) 0 5 (base y m d)
abbrev monthFrame (b i : Nat) (locals : List LocalSlot) : FrameState :=
  ⟨1,b,i,locals,none,some ⟨4,[]⟩,some 1⟩
abbrev monthStack (c : Option FrameState) (f : FrameState) (y m d : Val) :=
  stackStateV2 (f :: outer c y m d :: (context c).callers) ⟨[]⟩ entryMemory
abbrev inner (c : Option FrameState) (y : Val) (m : Nat) (d : Val) :=
  monthStack c (monthFrame 0 0 (initLocalsLoop Captured.body_1 [y,byte m] 0 Captured.body_1.locals))
    y (byte m) d

/-- After the call to days_in_month, the validator must resume at block 1.
    Five steps return a valid non-February length. Eleven construct and
    return InvalidMonth. February takes the separate nested call path. -/
def branch (c : Option FrameState) (yr : Int) (y d : Val) (m : Nat) :=
  if m = 2 then True else
    walk (root c) (if 1 ≤ m ∧ m ≤ 12 then 5 else 11) (inner c y m d) =
      some (resume c y (byte m) d (expected yr m))


def casesThrough (c : Option FrameState) (yr : Int) (y d : Val) : Nat → Prop
  | 0 => True
  | k+1 => casesThrough c yr y d k ∧ branch c yr y d k

theorem bytes (c : Option FrameState) (yr : Int) (y d : Val) : casesThrough c yr y d 256 := by
  cases c <;> simp only [casesThrough]
  repeat' first | constructor | rfl

theorem simple (c : Option FrameState) (yr : Int) (y d : Val) (m : Nat) (hm : m < 256) (hne : m ≠ 2) :
    To (root c) (inner c y m d) (resume c y (byte m) d (expected yr m)) := by
  have get (k : Nat) (h : casesThrough c yr y d k) (lt : m < k) : branch c yr y d m := by
    induction k with
    | zero => omega
    | succ k ih =>
      rw [casesThrough] at h
      by_cases hmk : m = k
      · exact hmk.symm ▸ h.2
      · exact ih h.1 (by omega)
  have eq := get 256 (bytes c yr y d) hm
  simp only [branch, hne, ↓reduceIte] at eq
  exact advance _ _ eq (.refl _)

end
end Occura.Valid
