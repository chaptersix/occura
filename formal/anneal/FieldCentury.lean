import FieldLoad

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Field
noncomputable section
open Decimal (put empty dead slot ty)
set_option maxRecDepth 16384
set_option maxHeartbeats 1200000

abbrev centurySlots (f : Bytes) : Fin (edge .century).dst → LocalSlot :=
  fun i => ([empty,put (array f),empty,slot (f 0),slot (f 1),slot (f 2),slot (f 3),
    slot (f 4),slot (f 5),slot (f 6),slot (f 7),slot (f 9),slot (f 10),
    slot (f 11),slot (f 12),slot (f 13),slot (f 14),
    empty,empty,empty,empty,empty] : List LocalSlot)[i.val]'(by change i.val < 22; exact i.isLt)

abbrev returned (f : Bytes) (rest : List LocalSlot) (v : Val) :=
  after .century (layout .century (centurySlots f) rest (put v) empty empty)

theorem century (f : Bytes) (rest : List LocalSlot) :
    To (atPos 2 28 (staged f rest))
      (returned f rest (Decimal.result (f 0) (f 1))) := by
  let ls := layout .century (centurySlots f) rest empty empty dead
  let first := layout .century (centurySlots f) rest empty (slot (f 0)) dead
  let next := layout .century (centurySlots f) rest empty (slot (f 0)) empty
  refine advance 7 (atPos 2 35 ls) rfl ?_
  refine assign (old := none) (ty := ty) (dst := 23) (mid := ls) (final := first)
    (.use (.copy ⟨3,[]⟩)) (octet (f 0)) (Decimal.valid _ (f 0).isLt)
    rfl rfl rfl rfl rfl rfl ?_
  refine advance 1 (atPos 2 37 next) rfl ?_
  refine assign (old := none) (ty := ty) (dst := 24) (mid := next)
    (final := layout .century (centurySlots f) rest empty (slot (f 0)) (slot (f 1)))
    (.use (.copy ⟨4,[]⟩)) (octet (f 1)) (Decimal.valid _ (f 1).isLt)
    rfl rfl rfl rfl rfl rfl ?_
  exact pairCall .century (f 0) (f 1) (centurySlots f) rest

/-- Follow all fourteen byte projections, skipping only the separator,
    then execute the first decimal call with the two leading year bytes. -/
theorem firstPair (f : Bytes) (h : separator (f 8)) :
    RunsToV2 prog (state f 0 0)
      (returned f (tailSlots f) (Decimal.result (f 0) (f 1))) := by
  have d := dispatch f
  rw [ite_eq_left h] at d
  apply runsToV2_trans d
  change To (atPos 2 0 (locals f)) _
  rw [initialLayout]
  exact runsToV2_trans (extract f _) (century f _)

theorem rejectCentury (f : Bytes) :
    RunsV2 prog (fun o => o = .returned ⟨.adtVal 0 (.tuple []),⟨[]⟩⟩)
      (returned f (tailSlots f) (.optionVal none)) := by
  exact ⟨40,rfl⟩

theorem badCentury (f : Bytes) (bad : ¬ (BasicUTC.digit (f 0) ∧ BasicUTC.digit (f 1))) :
    WellFormedV2 prog (query f) ∧
    ∀ o, BehaviorV2 prog (query f) o ↔ o = .returned ⟨.adtVal 0 (.tuple []),⟨[]⟩⟩ := by
  by_cases h : separator (f 8)
  · have steps := firstPair f h
    unfold Decimal.result at steps
    rw [ite_eq_right bad] at steps
    have run := runsToV2_runsV2 steps (rejectCentury f)
    obtain ⟨safe,ret⟩ := wellFormed_and_behaviorV2_of_runsV2 (entry f) run
    refine ⟨safe, fun _ => ⟨behaviorV2_eq_of_runsV2 (entry f) run,?_⟩⟩
    rintro rfl
    exact ret
  · exact badSeparator f h

#print axioms firstPair
#print axioms badCentury
end
end Occura.Field
