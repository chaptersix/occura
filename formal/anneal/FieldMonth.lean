import FieldYearUnit

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Field
noncomputable section
open Decimal (put empty dead slot ty)
set_option maxRecDepth 16384
set_option maxHeartbeats 900000

abbrev monthSlots (f : Bytes) (y : Int) : Fin (edge .month).dst → LocalSlot :=
  fun i => (loaded f ++ [put (Mir.val y),dead,dead,dead,dead,dead,dead,dead,
    empty,dead,empty,dead,dead,empty,dead,dead,dead,dead,dead,dead,
    empty,dead,empty,dead,dead,empty,empty,put (Mir.val y),empty,empty])[i.val]'(by exact i.isLt)

abbrev monthTail (f : Bytes) := (locals f).drop 50
abbrev monthReturn (f : Bytes) (y : Int) (v : Val) :=
  after .month (layout .month (monthSlots f y) (monthTail f) (put v) empty empty)

theorem monthCall (f : Bytes) (y : Int) :
    To (atPos 15 5 (saved f y)) (monthReturn f y (Decimal.result (f 4) (f 5))) := by
  let base := ((saved f y).set 43 empty).set 44 empty
  let ls := layout .month (monthSlots f y) (monthTail f) empty empty dead
  let first := layout .month (monthSlots f y) (monthTail f) empty (slot (f 4)) dead
  let next := layout .month (monthSlots f y) (monthTail f) empty (slot (f 4)) empty
  refine advance 2 (atPos 15 7 base) rfl ?_
  refine assign (old := none) (ty := signed) (dst := 44) (mid := base)
    (final := base.set 44 (put (Mir.val y))) (.use (.copy ⟨17,[]⟩)) (Mir.val y) (validInt y)
    rfl rfl rfl rfl rfl rfl ?_
  refine advance 4 (atPos 15 12 ls) rfl ?_
  refine assign (old := none) (ty := ty) (dst := 48) (mid := ls) (final := first)
    (.use (.copy ⟨7,[]⟩)) (octet (f 4)) (Decimal.valid _ (f 4).isLt)
    rfl rfl rfl rfl rfl rfl ?_
  refine advance 1 (atPos 15 14 next) rfl ?_
  refine assign (old := none) (ty := ty) (dst := 49) (mid := next)
    (final := layout .month (monthSlots f y) (monthTail f) empty (slot (f 4)) (slot (f 5)))
    (.use (.copy ⟨8,[]⟩)) (octet (f 5)) (Decimal.valid _ (f 5).isLt)
    rfl rfl rfl rfl rfl rfl ?_
  exact pairCall .month (f 4) (f 5) (monthSlots f y) (monthTail f)

theorem rejectMonth (f : Bytes) (y : Int) :
    RunsV2 prog (fun o => o = .returned ⟨.adtVal 0 (.tuple []),⟨[]⟩⟩)
      (monthReturn f y (.optionVal none)) := by
  exact ⟨40,rfl⟩

abbrev yearNumber (f : Bytes) : Int :=
  ↑(100 * BasicUTC.pair (f 0) (f 1) + BasicUTC.pair (f 2) (f 3))

theorem thirdPair (f : Bytes) (h : separator (f 8))
    (hy : digits (f 0) (f 1) ∧ digits (f 2) (f 3)) :
    To (state f 0 0) (monthReturn f (yearNumber f) (Decimal.result (f 4) (f 5))) :=
  runsToV2_trans (yearValue f h hy.1 hy.2).2.1 (monthCall f _)

theorem badMonth (f : Bytes)
    (bad : ¬ ((digits (f 0) (f 1) ∧ digits (f 2) (f 3)) ∧ digits (f 4) (f 5))) :
    WellFormedV2 prog (query f) ∧
    ∀ o, BehaviorV2 prog (query f) o ↔ o = .returned ⟨.adtVal 0 (.tuple []),⟨[]⟩⟩ := by
  by_cases hy : digits (f 0) (f 1) ∧ digits (f 2) (f 3)
  · by_cases h : separator (f 8)
    · have steps := thirdPair f h hy
      unfold Decimal.result at steps
      rw [ite_eq_right (show ¬ digits (f 4) (f 5) from fun hm => bad ⟨hy,hm⟩)] at steps
      have run := runsToV2_runsV2 steps (rejectMonth f _)
      obtain ⟨safe,ret⟩ := wellFormed_and_behaviorV2_of_runsV2 (entry f) run
      refine ⟨safe, fun _ => ⟨behaviorV2_eq_of_runsV2 (entry f) run,?_⟩⟩
      rintro rfl
      exact ret
    · exact badSeparator f h
  · exact badYear f hy

#print axioms thirdPair
#print axioms badMonth
end
end Occura.Field
