import YearStep
import DateBounds

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Conversion
noncomputable section
set_option maxRecDepth 16384
set_option maxHeartbeats 400000

abbrev headState (day lo hi : Int) := state 10 0 (search day lo hi)
abbrev exitState (day y : Int) := state 20 0 (guardSlots day y (y+1))

theorem singleton (day lo hi : Int) (p : 1 ≤ lo) (q : lo < hi) (r : hi ≤ 10000)
    (stop : ¬ hi - lo > 1) :
    To (headState day lo hi) (exitState day lo) := by
  apply runsToV2_trans (guardWidth day lo hi p q r)
  unfold guardResult
  rw [decide_eq_false stop, show hi = lo + 1 by omega]
  exact advance 1 (exitState day lo) rfl (.refl _)

/-- The binary search makes a nested call on the representable midpoint,
    compares the returned index and rejoins the same loop head. -/
theorem iteration (day lo hi : Int) (hd : Wide.fits day)
    (p : 1 ≤ lo) (q : hi - lo > 1) (r : hi ≤ 10000) :
    To (headState day lo hi) (state 10 0 (nextBounds day lo hi ((lo+hi)/2))) := by
  apply runsToV2_trans (guardWidth day lo hi p (by omega) r)
  apply runsToV2_trans (sumYears day lo hi p q r)
  apply runsToV2_trans (halve day lo hi p q r)
  have run := narrow day hd lo hi (Int32.ofInt ((lo+hi)/2))
  dsimp only at run
  rw [Int32.toInt_ofInt_of_le (by omega) (by omega)] at run
  exact run

/-- Each recursive model step discharges one full captured iteration.
    The terminal guard uses no midpoint fuel. -/
theorem followYears (day : Int) (hd : Wide.fits day) (fuel : Nat) (lo hi y : Int)
    (p : 1 ≤ lo) (q : lo < hi) (r : hi ≤ 10000)
    (model : DateBounds.years day fuel lo hi = some y) :
    To (headState day lo hi) (exitState day y) := by
  induction fuel generalizing lo hi with
  | zero =>
    rw [DateBounds.years] at model
    split at model
    · contradiction
    · cases model
      exact singleton day y hi p q r (by assumption)
  | succ n ih =>
    rw [DateBounds.years] at model
    split at model
    next more =>
      apply runsToV2_trans (iteration day lo hi hd p more r)
      dsimp only at model
      rw [Int.tdiv_eq_ediv_of_nonneg (by omega)] at model
      unfold nextBounds
      split
      next h =>
        rw [ite_eq_left h] at model
        exact ih _ _ (by omega) (by omega) r model
      next h =>
        rw [ite_eq_right h] at model
        exact ih _ _ p (by omega) (by omega) model
    next stop =>
      cases model
      exact singleton day y hi p q r stop

/-- Entry through loop exit, with the exact January bracket. -/
theorem yearSearch (day : Int) (lo : 0 ≤ day) (hi : day < 3652059) :
    let y := Civil.locate day 1 10000
    initStateV2 prog {args := [Wide.val day]} = .ok (state 0 0 (init day)) ∧
    To (state 0 0 (init day)) (exitState day y) ∧
    1 ≤ y ∧ y < 10000 ∧ Series.jan y ≤ day ∧ day < Series.jan (y+1) := by
  have model := DateBounds.years_exact day 14 1 10000 (by decide) (by decide) (by decide)
  have run := followYears day (by unfold Wide.fits; omega) 14 1 10000 _
    (by decide) (by decide) (by decide) model
  exact ⟨(entry day).1, runsToV2_trans (entry day).2 run, Civil.bracket day 1 10000 lo hi⟩

#print axioms yearSearch
end
end Occura.Conversion
