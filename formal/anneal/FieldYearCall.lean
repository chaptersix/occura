import FieldYear

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Field
noncomputable section
open Decimal (put empty dead slot ty)
set_option maxRecDepth 16384
set_option maxHeartbeats 1000000

abbrev yearReturn (f : Bytes) (n : Nat) (v : Val) :=
  after .year (layout .year (yearSlots f n) (yearTail f) (put v) empty empty)

theorem yearCall (f : Bytes) (n : Nat) :
    To (atPos 9 7 (prepared f n)) (yearReturn f n (Decimal.result (f 2) (f 3))) := by
  let first := layout .year (yearSlots f n) (yearTail f) empty (slot (f 2)) dead
  let next := layout .year (yearSlots f n) (yearTail f) empty (slot (f 2)) empty
  refine assign (old := none) (ty := ty) (dst := 35) (mid := prepared f n) (final := first)
    (.use (.copy ⟨5,[]⟩)) (octet (f 2)) (Decimal.valid _ (f 2).isLt)
    rfl rfl rfl rfl rfl rfl ?_
  refine advance 1 (atPos 9 9 next) rfl ?_
  refine assign (old := none) (ty := ty) (dst := 36) (mid := next)
    (final := layout .year (yearSlots f n) (yearTail f) empty (slot (f 2)) (slot (f 3)))
    (.use (.copy ⟨6,[]⟩)) (octet (f 3)) (Decimal.valid _ (f 3).isLt)
    rfl rfl rfl rfl rfl rfl ?_
  exact pairCall .year (f 2) (f 3) (yearSlots f n) (yearTail f)

abbrev digits (a b : Fin 256) := BasicUTC.digit a ∧ BasicUTC.digit b
abbrev centuryValue (f : Bytes) := BasicUTC.pair (f 0) (f 1)

theorem secondPair (f : Bytes) (h : separator (f 8)) (ha : digits (f 0) (f 1)) :
    To (state f 0 0) (yearReturn f (centuryValue f) (Decimal.result (f 2) (f 3))) := by
  have start := firstPair f h
  unfold Decimal.result at start
  rw [ite_eq_left ha] at start
  apply runsToV2_trans start
  apply runsToV2_trans (scale f _ (BasicUTC.decimal _ _ ha.1 ha.2).1)
  exact yearCall f _

theorem rejectYear (f : Bytes) (n : Nat) :
    RunsV2 prog (fun o => o = .returned ⟨.adtVal 0 (.tuple []),⟨[]⟩⟩)
      (yearReturn f n (.optionVal none)) := by
  exact ⟨41,rfl⟩

theorem badYear (f : Bytes) (bad : ¬ (digits (f 0) (f 1) ∧ digits (f 2) (f 3))) :
    WellFormedV2 prog (query f) ∧
    ∀ o, BehaviorV2 prog (query f) o ↔ o = .returned ⟨.adtVal 0 (.tuple []),⟨[]⟩⟩ := by
  by_cases ha : digits (f 0) (f 1)
  · by_cases h : separator (f 8)
    · have steps := secondPair f h ha
      unfold Decimal.result at steps
      rw [ite_eq_right (show ¬ digits (f 2) (f 3) from fun hb => bad ⟨ha,hb⟩)] at steps
      have run := runsToV2_runsV2 steps (rejectYear f _)
      obtain ⟨safe,ret⟩ := wellFormed_and_behaviorV2_of_runsV2 (entry f) run
      refine ⟨safe, fun _ => ⟨behaviorV2_eq_of_runsV2 (entry f) run,?_⟩⟩
      rintro rfl
      exact ret
    · exact badSeparator f h
  · exact badCentury f ha

#print axioms secondPair
#print axioms badYear
end
end Occura.Field
