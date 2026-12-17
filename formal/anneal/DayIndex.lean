import YearOrigin

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Conversion
noncomputable section
set_option maxRecDepth 16384
set_option maxHeartbeats 400000

theorem wideBinary {ls mid : List LocalSlot} {a b : Operand} {ty : MirTy}
    {op : BinOp} {x y : Int} {v : Val}
    (kind : op = .mulWithOverflow ∨ op = .addWithOverflow ∨
      op = .subWithOverflow ∨ op = .div)
    (eq : evalBinOp op (Wide.val x) (Wide.val y) = .ok v)
    (left : evalPrimitiveOperandV2 body.locals ls entryMemory a =
      .ok (Wide.val x,mid,entryMemory))
    (right : evalPrimitiveOperandV2 body.locals mid entryMemory b =
      .ok (Wide.val y,mid,entryMemory)) :
    evalRvalueV2 body.locals ls entryMemory ty (.binaryOp op a b) =
      .ok (v,mid,entryMemory) := by
  rcases kind with rfl | rfl | rfl | rfl <;>
    delta evalRvalueV2 <;> dsimp only <;> rw [left] <;>
    dsimp only <;> rw [right] <;> dsimp only <;> rw [eq]

abbrev byte (n : Nat) := Val.scalar ⟨.i8,false,BitVec.ofNat 128 n⟩
abbrev monthSlots (day y : Int) (m : Nat) (d : Int) :=
  (((((originBase day y).set 39 (Jan.slot d)).set 40 .dead).set 41 .dead).set 46 (put (byte m))).set 47 empty

abbrev differenceSlots (day y : Int) :=
  (((originBase day y).set 41 .dead).set 40 (Jan.slot (day - Series.jan y)))

/-- The first subtraction gives a zero-based residual. -/
theorem subtractOrigin (day y : Int) (hd : Wide.fits day)
    (hj : Wide.fits (Series.jan y)) (hr : Wide.fits (day - Series.jan y)) :
    To (state 21 0 (originResult day y)) (state 22 3 (differenceSlots day y)) := by
  let ls := (originStaged day y).set 42 (Jan.slot (Series.jan y))
  let z := day - Series.jan y
  have op := Wide.checked day (Series.jan y) z hd hj hr
    .subWithOverflow (.inr (.inl ⟨rfl,rfl⟩))
  refine advance 1 (state 21 1 ls) rfl ?_
  refine assign (old := none) (ty := Jan.pair) (dst := 44) (mid := ls)
    (final := ls.set 44 (put (Jan.result z)))
    (.binaryOp .subWithOverflow (.copy ⟨41,[]⟩) (.copy ⟨42,[]⟩))
    (Jan.result z) (Jan.validPair _) rfl rfl (wideBinary (by simp) op rfl rfl) rfl rfl rfl ?_
  refine advance 1 (state 22 0 (ls.set 44 (Jan.partialResult z))) rfl ?_
  refine assign (old := none) (ty := Jan.i64) (dst := 40) (mid := ls)
    (final := ls.set 40 (Jan.slot z)) (Jan.field0 44) (Wide.val z) (Jan.valid _)
    rfl rfl rfl rfl rfl rfl ?_
  exact advance 2 (state 22 3 (differenceSlots day y)) rfl (.refl _)

/-- Block 23 starts month selection at January with a one-based day. -/
theorem addOne (day y : Int) (hr : Wide.fits (day - Series.jan y))
    (hd : Wide.fits (day - Series.jan y + 1)) :
    To (state 22 3 (differenceSlots day y))
      (state 24 0 (monthSlots day y 1 (day - Series.jan y + 1))) := by
  let ls := differenceSlots day y
  let d := day - Series.jan y + 1
  have op := Wide.checked (day - Series.jan y) 1 d hr (by decide) hd
    .addWithOverflow (.inl ⟨rfl,rfl⟩)
  refine assign (old := none) (ty := Jan.pair) (dst := 45) (mid := ls)
    (final := ls.set 45 (put (Jan.result d)))
    (.binaryOp .addWithOverflow (.copy ⟨40,[]⟩) Jan.one)
    (Jan.result d) (Jan.validPair _) rfl rfl (wideBinary (by simp) op rfl rfl) rfl rfl rfl ?_
  refine advance 1 (state 23 0 (ls.set 45 (Jan.partialResult d))) rfl ?_
  refine assign (old := none) (ty := Jan.i64) (dst := 39) (mid := ls)
    (final := ls.set 39 (Jan.slot d)) (Jan.field0 45) (Wide.val d) (Jan.valid _)
    rfl rfl rfl rfl rfl rfl ?_
  exact advance 5 (state 24 0 (monthSlots day y 1 d)) rfl (.refl _)

/-- Composition from the date entry up to the first month lookup. -/
theorem dayIndex (day : Int) (lo : 0 ≤ day) (hi : day < 3652059) :
    let y := Civil.locate day 1 10000
    let d := day - Series.jan y + 1
    initStateV2 prog {args := [Wide.val day]} = .ok (state 0 0 (init day)) ∧
    To (state 0 0 (init day)) (state 24 0 (monthSlots day y 1 d)) ∧
    1 ≤ y ∧ y < 10000 ∧ 1 ≤ d ∧ d ≤ Civil.before y 13 ∧ d ≤ 366 := by
  let y := Civil.locate day 1 10000
  obtain ⟨start, run, pos, bound, lower, upper⟩ := yearSearch day lo hi
  have total := Civil.total y
  have length : Series.jan (y+1) - Series.jan y ≤ 366 := by
    rw [Series.year_length]
    split <;> omega
  change 1 ≤ y at pos
  change y < 10000 at bound
  change Series.jan y ≤ day at lower
  change day < Series.jan (y+1) at upper
  have lookup := lookupOrigin day (Int32.ofInt y)
  dsimp only at lookup
  rw [Int32.toInt_ofInt_of_le (by omega) (by omega)] at lookup
  have diff : Wide.fits (day - Series.jan y) := by unfold Wide.fits; omega
  refine ⟨start, ?_, pos, bound, ?_, ?_, ?_⟩
  · apply runsToV2_trans run
    apply runsToV2_trans (stageOrigin day y)
    apply runsToV2_trans lookup
    apply runsToV2_trans (subtractOrigin day y (by unfold Wide.fits; omega)
      (by unfold Wide.fits; omega) diff)
    exact addOne day y diff (by unfold Wide.fits; omega)
  all_goals unfold y at total length lower upper; omega

#print axioms dayIndex
end
end Occura.Conversion
