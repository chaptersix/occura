import YearOps

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp Occura.Mir
namespace Occura.Conversion
noncomputable section
set_option maxRecDepth 16384
set_option maxHeartbeats 400000

abbrev guardSlots (day lo hi : Int) :=
  ((search day lo hi).set 16 empty).set 17 empty
abbrev guardResult (day lo hi : Int) :=
  (guardSlots day lo hi).set 16 (put (.bool (decide (hi - lo > 1))))

/-- Blocks 10 and 11 test the signed interval width. -/
theorem guardWidth (day lo hi : Int) (p : 1 ≤ lo) (q : lo < hi) (r : hi ≤ 10000) :
    To (state 10 0 (search day lo hi)) (state 11 4 (guardResult day lo hi)) := by
  let base := guardSlots day lo hi
  let a := base.set 18 empty
  let b := (a.set 18 (int hi)).set 19 empty
  let ls := b.set 19 (int lo)
  let z := hi - lo
  have hz : fits z := by unfold fits z; omega
  have op := checked hi lo z (by unfold fits; omega) (by unfold fits; omega) hz
    .subWithOverflow (.inr ⟨rfl,rfl⟩)
  refine advance 3 (state 10 3 a) rfl ?_
  refine assign (old := none) (ty := i32) (dst := 18) (mid := a) (final := a.set 18 (int hi))
    (.use (.copy ⟨12,[]⟩)) (val hi) (validYear _) rfl rfl rfl rfl rfl rfl ?_
  refine advance 1 (state 10 5 b) rfl ?_
  refine assign (old := none) (ty := i32) (dst := 19) (mid := b) (final := ls)
    (.use (.copy ⟨11,[]⟩)) (val lo) (validYear _) rfl rfl rfl rfl rfl rfl ?_
  refine assign (old := none) (ty := pair) (dst := 20) (mid := ls)
    (final := ls.set 20 (put (result z)))
    (.binaryOp .subWithOverflow (.copy ⟨18,[]⟩) (.copy ⟨19,[]⟩)) (result z) (validPair _)
    rfl rfl (binary (by simp) op rfl rfl) rfl rfl rfl ?_
  refine advance 1 (state 11 0 (ls.set 20 (moved z))) rfl ?_
  refine assign (old := none) (ty := i32) (dst := 17) (mid := ls) (final := ls.set 17 (int z))
    (field 20) (val z) (validYear _) rfl rfl rfl rfl rfl rfl ?_
  refine advance 2 (state 11 3 (base.set 17 (int z))) rfl ?_
  exact assign (old := none) (ty := .bool) (dst := 16) (mid := base)
    (final := guardResult day lo hi) (.binaryOp .gt (.move ⟨17,[]⟩) (literal 1))
    (.bool (decide (z > 1))) rfl rfl rfl (binary (by simp) (gtOne z hz) rfl rfl)
    rfl rfl rfl (.refl _)

abbrev sumSlots (day lo hi : Int) :=
  (((search day lo hi).set 16 empty).set 21 empty).set 22 empty

/-- Compute the sum and check the divisor before the midpoint division. -/
theorem sumYears (day lo hi : Int) (p : 1 ≤ lo) (q : hi - lo > 1) (r : hi ≤ 10000) :
    To (state 11 4 (guardResult day lo hi))
      (state 15 0 ((sumSlots day lo hi).set 22 (int (lo + hi)))) := by
  let base := sumSlots day lo hi
  let a := base.set 23 empty
  let b := (a.set 23 (int lo)).set 24 empty
  let ls := b.set 24 (int hi)
  let z := lo + hi
  have op := checked lo hi z (by unfold fits; omega) (by unfold fits; omega)
    (by unfold fits z; omega) .addWithOverflow (.inl ⟨rfl,rfl⟩)
  unfold guardResult
  rw [decide_eq_true q]
  refine advance 5 (state 12 4 a) rfl ?_
  refine assign (old := none) (ty := i32) (dst := 23) (mid := a) (final := a.set 23 (int lo))
    (.use (.copy ⟨11,[]⟩)) (val lo) (validYear _) rfl rfl rfl rfl rfl rfl ?_
  refine advance 1 (state 12 6 b) rfl ?_
  refine assign (old := none) (ty := i32) (dst := 24) (mid := b) (final := ls)
    (.use (.copy ⟨12,[]⟩)) (val hi) (validYear _) rfl rfl rfl rfl rfl rfl ?_
  refine assign (old := none) (ty := pair) (dst := 25) (mid := ls)
    (final := ls.set 25 (put (result z)))
    (.binaryOp .addWithOverflow (.copy ⟨23,[]⟩) (.copy ⟨24,[]⟩)) (result z) (validPair _)
    rfl rfl (binary (by simp) op rfl rfl) rfl rfl rfl ?_
  refine advance 1 (state 13 0 (ls.set 25 (moved z))) rfl ?_
  refine assign (old := none) (ty := i32) (dst := 22) (mid := ls) (final := ls.set 22 (int z))
    (field 25) (val z) (validYear _) rfl rfl rfl rfl rfl rfl ?_
  exact advance 8 (state 15 0 (base.set 22 (int z))) rfl (.refl _)

theorem halve (day lo hi : Int) (p : 1 ≤ lo) (q : hi - lo > 1) (r : hi ≤ 10000) :
    To (state 15 0 ((sumSlots day lo hi).set 22 (int (lo+hi))))
      (state 15 6 (primed day lo hi ((lo+hi)/2))) := by
  let base := sumSlots day lo hi
  let m := (lo+hi)/2
  have div := divide (lo+hi) 2 (by unfold fits; omega) (by decide) (by decide)
  rw [Int.tdiv_eq_ediv_of_nonneg (by omega)] at div
  refine assign (old := none) (ty := i32) (dst := 21) (mid := base)
    (final := base.set 21 (int m)) (.binaryOp .div (.move ⟨22,[]⟩) (literal 2))
    (val m) (validYear _) rfl rfl (binary (by simp) div rfl rfl) rfl rfl rfl ?_
  refine advance 4 (state 15 5 (waiting day lo hi m)) rfl ?_
  exact assign (old := none) (ty := i32) (dst := 32) (mid := waiting day lo hi m)
    (final := primed day lo hi m) (.use (.copy ⟨21,[]⟩)) (val m) (validYear _)
    rfl rfl rfl rfl rfl rfl (.refl _)
end
end Occura.Conversion
