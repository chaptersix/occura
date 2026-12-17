import DateUnit
import ParserFrame
open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp Occura.Date Occura.Mir
namespace Occura.Valid
noncomputable section
set_option maxHeartbeats 900000
set_option maxRecDepth 8192

/-- The validator runs standalone or under parse_basic with its return slot live. -/
abbrev context : Option FrameState → ParserFrame.Context
  | none => ⟨2,2,none,none,[]⟩
  | some f => ⟨8,2,some ⟨15,[]⟩,some 4,[f]⟩
abbrev root (c : Option FrameState) := (context c).root
abbrev state (c : Option FrameState) := ParserFrame.state (context c)
abbrev p := entryProgForBody Captured.program 2
abbrev put := ParserFrame.put
abbrev base (y m d : Val) :=
  [empty,put y,put m,put d,empty,empty,empty,empty,dead,dead,dead,dead,dead]
abbrev resume (c : Option FrameState) (y m d v : Val) :=
  state c 1 0 ((base y m d).set 4 (put v))
abbrev done (c : Option FrameState) (y m d : Val) (b : Bool) :=
  state c 8 1 [flag b,put y,put m,put d,dead,dead,dead,empty,dead,dead,dead,dead,dead]
def lengthCase (n : Nat) := n = 28 ∨ n = 29 ∨ n = 30 ∨ n = 31
abbrev dec (b : Nat) := decodeScalar ⟨.i8,false,BitVec.ofNat 128 b⟩
theorem dec_eq (d : Nat) (hd : d < 256) : dec d = (d : Int) := by
  unfold dec
  rw [decodeScalar_unsigned_of_lt]
  · rw [BitVec.toNat_ofNat, Nat.mod_eq_of_lt (by omega)]
    rfl
  · rw [BitVec.toNat_ofNat]
    change d % 2^128 < 256
    omega

abbrev lower (y m d : Val) (n : Nat) :=
  [empty,put y,put m,put d,put (ok n),dead,dead,empty,put (byte n),empty,empty,dead,dead]
abbrev upper (y m d : Val) (n : Nat) :=
  ((lower y m d n).set 10 dead).set 11 empty

/-- Symbolic day comparisons after a by-value projection of Ok(last). -/
theorem bounds (c : Option FrameState) (y m : Val) (d n : Nat) (hd : d < 256)
    (hn : lengthCase n) :
    To (root c) (resume c y m (byte d) (ok n))
      (done c y m (byte d) (decide (1 ≤ d ∧ d ≤ n))) := by
  let a := lower y m (byte d) n
  let b := upper y m (byte d) n
  refine advance 9 (state c 4 4 a) ?_ ?_
  · cases c <;> rcases hn with rfl|rfl|rfl|rfl <;> rfl
  refine ParserFrame.assign (c := context c) (body := Captured.body_2)
    (old := none) (dst := 10) (mid := a) (final := a.set 10 (put (byte d)))
    (by cases c <;> rfl) (.use (.copy ⟨3,[]⟩)) (byte d) (checkMonth d hd)
    rfl rfl rfl rfl rfl rfl ?_
  refine advance 1 (state c 4 6 (a.set 9 (flag (decide (dec d ≥ 1)))))
    (by cases c <;> rfl) ?_
  rw [dec_eq d hd]
  by_cases lo : 1 ≤ d
  · rw [decide_eq_true (show (d : Int) ≥ 1 by omega)]
    refine advance 3 (state c 5 2 b) (by cases c <;> rfl) ?_
    refine ParserFrame.assign (c := context c) (body := Captured.body_2)
      (old := none) (dst := 11) (mid := b) (final := b.set 11 (put (byte d)))
      (by cases c <;> rfl) (.use (.copy ⟨3,[]⟩)) (byte d) (checkMonth d hd)
      rfl rfl rfl rfl rfl rfl ?_
    refine advance 3 (state c 5 6 ((b.set 12 empty).set 0 (flag (decide (dec d ≤ dec n))))) ?_ ?_
    · cases c <;> rcases hn with rfl|rfl|rfl|rfl <;> rfl
    rw [dec_eq d hd, dec_eq n (by unfold lengthCase at hn; omega)]
    simp only [lo,true_and,Int.ofNat_le]
    exact advance 7 _ (by cases c <;> rfl) (.refl _)
  · rw [decide_eq_false (show ¬(d : Int) ≥ 1 by omega),decide_eq_false (fun h => lo h.1)]
    exact advance 8 _ (by cases c <;> rfl) (.refl _)

end
end Occura.Valid
