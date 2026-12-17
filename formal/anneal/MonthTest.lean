import MonthLookup
open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Conversion
noncomputable section
set_option maxRecDepth 16384
set_option maxHeartbeats 500000

def isLength (n : Nat) := n = 28 ∨ n = 29 ∨ n = 30 ∨ n = 31
theorem possible (y : Int) (m : Nat) (h : 1 ≤ m ∧ m ≤ 12) :
    isLength (Civil.length y m) := by
  have cases : m = 1 ∨ m = 2 ∨ m = 3 ∨ m = 4 ∨ m = 5 ∨ m = 6 ∨
      m = 7 ∨ m = 8 ∨ m = 9 ∨ m = 10 ∨ m = 11 ∨ m = 12 := by omega
  unfold isLength Civil.length
  rcases cases with rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl <;>
    cases Gregorian.leapTest y <;> decide

abbrev lengthSlots (day y : Int) (m : Nat) (d : Int) (n : Nat) : List LocalSlot :=
  [empty,Jan.slot day,.dead,.dead,.dead,.dead,.dead,.dead,.dead,.dead,
   .dead,int y,int (y+1),.dead,.dead,put .unit,.dead,.dead,.dead,.dead,
   empty,.dead,.dead,.dead,.dead,empty,empty,empty,empty,empty,
   .dead,.dead,.dead,.dead,.dead,.dead,empty,.dead,empty,Jan.slot d,
   .dead,.dead,.dead,.dead,empty,empty,put (byte m),empty,Jan.slot n,.dead,
   .dead,.dead,empty,.dead,.dead,empty,empty,put .unit,put .unit,empty,
   empty,.dead,empty,.dead,.dead,.dead,.dead,.dead,.dead,empty,
   empty]

/-- The successful Result discriminant leads to block 28, where the
    payload is projected and widened from u8 to signed i64. -/
theorem project (day y : Int) (m : Nat) (d : Int) (n : Nat) (hn : isLength n) :
    To (monthReturn day y m d n) (state 28 11 (lengthSlots day y m d n)) := by
  refine advance 16 _ ?_ (.refl _)
  rcases hn with rfl | rfl | rfl | rfl <;> rfl

abbrev compared (day y : Int) (m : Nat) (d : Int) (n : Nat) :=
  (lengthSlots day y m d n).set 61 empty
abbrev condition (day y : Int) (m : Nat) (d : Int) (n : Nat) :=
  (compared day y m d n).set 59 (put (.bool (decide (d ≤ (n : Int)))))

theorem testDay (day y : Int) (m : Nat) (d : Int) (n : Nat)
    (hd : Wide.fits d) (hn : isLength n) :
    To (state 28 11 (lengthSlots day y m d n)) (state 28 15 (condition day y m d n)) := by
  let ls := lengthSlots day y m d n
  let base := compared day y m d n
  let a := base.set 60 (Jan.slot d)
  let b := a.set 61 (Jan.slot n)
  refine assign (old := none) (ty := Jan.i64) (dst := 60) (mid := ls)
    (final := ls.set 60 (Jan.slot d)) (.use (.copy ⟨39,[]⟩)) (Wide.val d) (Jan.valid _)
    rfl rfl rfl rfl rfl rfl ?_
  refine advance 1 (state 28 13 a) rfl ?_
  refine assign (old := none) (ty := Jan.i64) (dst := 61) (mid := a) (final := b)
    (.use (.copy ⟨48,[]⟩)) (Wide.val n) (Jan.valid _) rfl rfl rfl rfl rfl rfl ?_
  refine assign (old := none) (ty := .bool) (dst := 59) (mid := base)
    (final := condition day y m d n) (.binaryOp .le (.move ⟨60,[]⟩) (.move ⟨61,[]⟩))
    (.bool (decide (d ≤ (n : Int)))) rfl rfl rfl ?_ rfl rfl rfl (.refl _)
  have left : evalPrimitiveOperandV2 body.locals b entryMemory (.move ⟨60,[]⟩) =
      .ok (Wide.val d,base.set 61 (Jan.slot n),entryMemory) := rfl
  have right : evalPrimitiveOperandV2 body.locals (base.set 61 (Jan.slot n)) entryMemory
      (.move ⟨61,[]⟩) = .ok (Wide.val n,base,entryMemory) := rfl
  have cmp : evalBinOp .le (Wide.val d) (Wide.val n) =
      .ok (.bool (decide (d ≤ (n : Int)))) := by
    have fit : Wide.fits n := by unfold isLength at hn; unfold Wide.fits; omega
    unfold Wide.val
    delta evalBinOp
    dsimp only
    rw [ite_bool_false (by rfl), ite_bool_false (by rfl), Wide.decode d hd, Wide.decode n fit]
  delta evalRvalueV2
  dsimp only
  rw [left]
  dsimp only
  rw [right]
  dsimp only
  rw [cmp]
end
end Occura.Conversion
