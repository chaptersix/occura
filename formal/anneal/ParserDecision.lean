import ParserStatus

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Parser
noncomputable section
open ParserFrame (put empty dead assign advance)
set_option maxRecDepth 16384
set_option maxHeartbeats 900000

abbrev januarySlots (f : Fields) := locals f ++ [empty,empty,put (Mir.val f.year),
  dead,dead,dead,dead,dead,dead,dead,dead,dead,dead,dead]
abbrev januaryReady (f : Fields) := state 7 7 (januarySlots f)
abbrev modelFields (f : Fields) : DateTime.Fields :=
  ((f.year,f.month,f.d),↑f.h,↑f.m,↑f.s)
abbrev dateFlag (f : Fields) : Bool :=
  (Status.input f.year f.month f.d 0 0 0).date

theorem validBranch (f : Fields) : To (classified f 0) (januaryReady f) := by
  let ls := (januarySlots f).set 27 empty
  refine advance 14 (state 7 6 ls) rfl ?_
  exact assign (body := body) (old := none) (ty := Status.signed) (dst := 27)
    (mid := ls) (final := januarySlots f) rfl (.use (.copy ⟨3,[]⟩))
    (Mir.val f.year) (Status.signedOk _) rfl rfl rfl rfl rfl rfl (.refl _)

/-- The only continuation requiring calendar arithmetic is an admissible
    date and time. Both errors terminate at the parser's own return. -/
def decision (f : Fields) : DateTime.Outcome → Prop
  | .invalid => returns (rejected 1) (afterDate f (dateFlag f))
  | .unsupportedLeapSecond => returns (rejected 2) (afterDate f (dateFlag f))
  | .accepted t => To (afterDate f (dateFlag f)) (januaryReady f) ∧
      Clock.domain t ∧ Clock.parts t = modelFields f

theorem statusDecision (f : Fields) (hh : f.h < 256) (hm : f.m < 256) (hs : f.s < 256)
    (lo : 0 ≤ f.year) (hi : f.year ≤ 9999) :
    decision f (DateTime.validate (modelFields f)) := by
  have path : To (afterDate f (dateFlag f))
      (classified f (Status.outcome (DateTime.validate (modelFields f)))) :=
    fromDate f hh hm hs lo hi
  cases eq : DateTime.validate (modelFields f) <;> rw [eq] at path
  · exact runsToV2_runsV2 path (diagnostic f 1 (.inl rfl))
  · exact runsToV2_runsV2 path (diagnostic f 2 (.inr rfl))
  · exact ⟨runsToV2_trans path (validBranch f),(DateTime.accepted _ _).mp eq⟩

#print axioms statusDecision
end
end Occura.Parser
