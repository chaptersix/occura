import PrefixAdd

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Prefix
noncomputable section
open Date (empty dead advance)
set_option maxRecDepth 16384
set_option maxHeartbeats 600000

abbrev done (c : Option FrameState) (y : Int) (m a : Nat) :=
  state c 10 8 (((slots y m m a).set 5 dead).set 0 (wide a))

theorem finish (c : Option FrameState) (y : Int) (m a : Nat) :
    To c
      (state c 1 6 (guard (slots y m m a) false)) (done c y m a) := by
  let ls := (slots y m m a).set 5 dead
  have steps : To c (state c 1 6 (guard (slots y m m a) false))
      (state c 10 8 (ls.set 0 (wide a))) := by
    refine advance 8 (state c 10 7 ls) (by cases c <;> rfl) ?_
    exact assign c (old := none) (ty := i64) (dst := 0) (mid := ls)
      (final := ls.set 0 (wide a)) (.use (.copy ⟨3,[]⟩)) (Wide.val a)
      (valid _) rfl rfl rfl rfl rfl rfl (.refl _)
  exact steps

theorem possible (y : Int) (i : Nat) (hi : 1 ≤ i ∧ i < 12) :
    let n := Civil.length y i
    n = 28 ∨ n = 29 ∨ n = 30 ∨ n = 31 := by
  have cases : i = 1 ∨ i = 2 ∨ i = 3 ∨ i = 4 ∨ i = 5 ∨ i = 6 ∨
      i = 7 ∨ i = 8 ∨ i = 9 ∨ i = 10 ∨ i = 11 := by omega
  unfold Civil.length
  rcases cases with rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl <;>
    cases Gregorian.leapTest y <;> decide

/-- At comparison i the accumulator is the number of days before i.
    Each taken branch uses one month lookup and decreases m - i. -/
theorem loop (c : Option FrameState) (y : Int) (m i : Nat) (hy : Mir.fits y) (hm : m ≤ 12)
    (hi : 1 ≤ i) (le : i ≤ m) :
    To c
      (state c 1 0 (slots y m i (Civil.before y i))) (done c y m (Civil.before y m)) := by
  have test := compare c y m i (Civil.before y i) (by omega) hm
  apply runsToV2_trans test
  by_cases h : i < m
  · rw [decide_eq_true h]
    have range : 1 ≤ i ∧ i < 12 := by omega
    have hn := possible y i range
    apply runsToV2_trans (call c y m i _ range.2)
    apply runsToV2_trans (lookup c y m i _ hy range)
    apply runsToV2_trans (project c y m i _ _ hn)
    apply runsToV2_trans (accumulate c y m i _ _ (MonthSum.bounded y i (by omega)) (by omega))
    apply runsToV2_trans (increment c y m i _ _ range)
    exact loop c y m (i+1) hy hm (by omega) h
  · rw [decide_eq_false h]
    have eq : i = m := by omega
    subst i
    exact finish c y m _
termination_by m - i
decreasing_by omega

theorem daysBeforeMonth (year : Int32) (m : Nat) (hm : 1 ≤ m ∧ m ≤ 12) :
    let y := year.toInt
    let q : Query := {args := [Mir.val y,Date.byte m]}
    WellFormedV2 prog q ∧ decodeScalar (Mir.scalar y) = y ∧
      decodeScalar ⟨.i8,false,BitVec.ofNat 128 m⟩ = m ∧
      decodeScalar (Wide.scalar (Civil.before y m)) = Civil.before y m ∧
      ∀ o, BehaviorV2 prog q o ↔ o = .returned ⟨Wide.val (Civil.before y m),⟨[]⟩⟩ := by
  let y := year.toInt
  have hy : Mir.fits y := ⟨year.le_toInt,year.toInt_lt⟩
  obtain ⟨init,steps⟩ := entry y m hm.2
  have path := runsToV2_trans steps (loop none y m 1 hy hm.2 (by decide) hm.1)
  have run := runsToV2_runsV2 (post := fun o => o = .returned ⟨Wide.val (Civil.before y m),⟨[]⟩⟩) path ⟨3,rfl⟩
  obtain ⟨safe,ret⟩ := wellFormed_and_behaviorV2_of_runsV2 init run
  refine ⟨safe,Mir.decode y hy,?_,Wide.decode _ ?_,fun _ => ⟨behaviorV2_eq_of_runsV2 init run,?_⟩⟩
  · rw [decodeScalar_unsigned, BitVec.toNat_ofNat]
    change (((m % 2^128) % 256 : Nat) : Int) = m
    omega
  · have := MonthSum.bounded year.toInt m (by omega)
    unfold Wide.fits
    omega
  · rintro rfl
    exact ret

#print axioms daysBeforeMonth
end
end Occura.Prefix
