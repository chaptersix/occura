import MonthAdvance

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Conversion
noncomputable section
set_option maxRecDepth 16384
set_option maxHeartbeats 300000

abbrev selectedDate (day y : Int) (m d : Nat) :=
  state 30 0 (compared day y m d (Civil.length y m))

theorem found (day y : Int) (m d : Nat) (h : d ≤ Civil.length y m) :
    To (atTest day y m d) (selectedDate day y m d) := by
  unfold atTest condition
  rw [decide_eq_true (show (d : Int) ≤ (Civil.length y m : Int) by omega)]
  exact advance 1 (selectedDate day y m d) rfl (.refl _)

theorem modelMonth (y : Int) (fuel m d : Nat) (md : Nat × Nat)
    (h : DateBounds.months y fuel m d = some md) : 1 ≤ m ∧ m ≤ 12 := by
  cases fuel with
  | zero => rw [DateBounds.months] at h; contradiction
  | succ n =>
    rw [DateBounds.months] at h
    split at h
    · assumption
    · contradiction

/-- A successful bounded model run supplies the invariant for each
    month lookup, including the proof that December cannot be skipped. -/
theorem followMonths (day y : Int) (hy : Mir.fits y) (fuel m d : Nat)
    (hd : 1 ≤ d ∧ d ≤ 366) (md : Nat × Nat)
    (model : DateBounds.months y fuel m d = some md) :
    To (monthStart day y m d) (selectedDate day y md.1 md.2) := by
  induction fuel generalizing m d with
  | zero => rw [DateBounds.months] at model; contradiction
  | succ n ih =>
    have hm := modelMonth y _ _ _ _ model
    have fit : Wide.fits d := by unfold Wide.fits; omega
    apply runsToV2_trans (lookupAndTest day y m d hy hm fit)
    rw [DateBounds.months, ite_eq_left hm] at model
    split at model
    next h =>
      cases model
      exact found day y m d h
    next h =>
      have next := modelMonth y _ _ _ _ model
      apply runsToV2_trans (subtractMonth day y m d _ fit (by omega))
      apply runsToV2_trans (incrementMonth day y m _ _ (by omega))
      rw [show (d : Int) - Civil.length y m = ((d - Civil.length y m : Nat) : Int) by omega]
      exact ih _ _ (by omega) model

theorem monthLoop (day : Int) (lo : 0 ≤ day) (hi : day < 3652059) :
    let date := Civil.civil day
    initStateV2 prog {args := [Wide.val day]} = .ok (state 0 0 (init day)) ∧
    To (state 0 0 (init day)) (selectedDate day date.1 date.2.1 date.2.2) := by
  let y := Civil.locate day 1 10000
  let r := (day - Series.jan y).toNat
  obtain ⟨start, run, pos, bound, low, high, limit⟩ := dayIndex day lo hi
  change 1 ≤ day - Series.jan y + 1 at low
  change day - Series.jan y + 1 ≤ Civil.before y 13 at high
  change day - Series.jan y + 1 ≤ 366 at limit
  have first : Civil.before y 1 = 0 := rfl
  have model := DateBounds.months_exact y 12 1 r (by decide) (by decide) (by unfold r; omega)
  have hy : Mir.fits y := by unfold Mir.fits y; omega
  refine ⟨start, runsToV2_trans run ?_⟩
  change To (monthStart day y 1 (day - Series.jan y + 1)) _
  rw [show day - Series.jan y + 1 = ((r+1 : Nat) : Int) by unfold r; omega]
  exact followMonths day y hy 12 1 (r+1) (by unfold r; omega) _ model

#print axioms monthLoop
end
end Occura.Conversion
