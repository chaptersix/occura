import MonthTest
open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Conversion
noncomputable section
set_option maxRecDepth 16384
set_option maxHeartbeats 600000

abbrev monthStart (day y : Int) (m : Nat) (d : Int) :=
  state 24 0 (monthSlots day y m d)
abbrev atTest (day y : Int) (m : Nat) (d : Int) :=
  state 28 15 (condition day y m d (Civil.length y m))

theorem lookupAndTest (day y : Int) (m : Nat) (d : Int)
    (hy : Mir.fits y) (hm : 1 ≤ m ∧ m ≤ 12) (hd : Wide.fits d) :
    To (monthStart day y m d) (atTest day y m d) := by
  apply runsToV2_trans (enterMonth day y m d (by omega))
  apply runsToV2_trans (monthLength day y m d hy hm)
  apply runsToV2_trans (project day y m d _ (possible y m hm))
  exact testDay day y m d _ hd (possible y m hm)

abbrev skipBase (day y : Int) (m : Nat) (d : Int) (n : Nat) :=
  (monthSlots day y m d).set 48 (Jan.slot n)

/-- A residual strictly beyond the last day takes the subtraction branch. -/
theorem subtractMonth (day y : Int) (m : Nat) (d : Int) (n : Nat)
    (hd : Wide.fits d) (beyond : (n : Int) < d) :
    To (state 28 15 (condition day y m d n))
      (state 32 2 (skipBase day y m (d - n) n)) := by
  let base := skipBase day y m d n
  let ls := base.set 68 (Jan.slot n)
  let z := d - n
  have fit : Wide.fits n := by unfold Wide.fits at *; omega
  have op := Wide.checked d n z hd fit (by unfold Wide.fits at *; unfold z; omega)
    .subWithOverflow (.inr (.inl ⟨rfl,rfl⟩))
  unfold condition
  rw [decide_eq_false (show ¬ d ≤ (n : Int) by omega)]
  refine advance 7 (state 31 6 (base.set 68 empty)) rfl ?_
  refine assign (old := none) (ty := Jan.i64) (dst := 68) (mid := base.set 68 empty)
    (final := ls) (.use (.copy ⟨48,[]⟩)) (Wide.val n) (Jan.valid _) rfl rfl rfl rfl rfl rfl ?_
  refine assign (old := none) (ty := Jan.pair) (dst := 69) (mid := ls)
    (final := ls.set 69 (put (Jan.result z)))
    (.binaryOp .subWithOverflow (.copy ⟨39,[]⟩) (.copy ⟨68,[]⟩))
    (Jan.result z) (Jan.validPair _) rfl rfl (wideBinary (by simp) op rfl rfl) rfl rfl rfl ?_
  refine advance 1 (state 32 0 (ls.set 69 (Jan.partialResult z))) rfl ?_
  refine assign (old := some (Wide.val d)) (ty := Jan.i64) (dst := 39) (mid := ls)
    (final := ls.set 39 (Jan.slot z)) (Jan.field0 69) (Wide.val z) (Jan.valid _)
    rfl rfl rfl rfl rfl rfl ?_
  exact advance 1 (state 32 2 (skipBase day y m z n)) rfl (.refl _)

/-- Check the captured u8 increment and overflow assertion only on
    reachable inputs. There is no transition past December. -/
theorem incrementMonth (day y : Int) (m : Nat) (d : Int) (n : Nat)
    (hm : 1 ≤ m ∧ m < 12) :
    To (state 32 2 (skipBase day y m d n)) (monthStart day y (m+1) d) := by
  have cases : m = 1 ∨ m = 2 ∨ m = 3 ∨ m = 4 ∨ m = 5 ∨ m = 6 ∨
      m = 7 ∨ m = 8 ∨ m = 9 ∨ m = 10 ∨ m = 11 := by omega
  refine advance 6 _ ?_ (.refl _)
  rcases cases with rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl <;> rfl

end
end Occura.Conversion
