import StatusOps

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Status
noncomputable section
open Decimal (byte slot put ty lit empty dead state standalone advance assign body)
set_option maxRecDepth 8192
set_option maxHeartbeats 900000

abbrev initialSlots (x : Input) :=
  [empty,put (Mir.val x.y),put (.bool x.date),slot x.h,slot x.m,slot x.s,empty]
abbrev secTest (x : Input) := initialSlots x ++ [empty,dead,dead,dead,dead,dead,dead,dead,dead,dead]
abbrev yearTest (x : Input) := initialSlots x ++ [dead,empty,empty,dead,dead,dead,dead,dead,dead,dead]
abbrev dateTest (x : Input) := initialSlots x ++ [dead,empty,dead,empty,dead,dead,dead,dead,dead,dead]
abbrev hourTest (x : Input) := initialSlots x ++ [dead,empty,dead,empty,empty,empty,dead,dead,dead,dead]
abbrev minTest (x : Input) := initialSlots x ++ [dead,empty,dead,empty,empty,dead,empty,empty,dead,dead]
abbrev lastTest (x : Input) := initialSlots x ++ [dead,empty,dead,empty,empty,dead,empty,dead,empty,empty]
abbrev flag (ls : List LocalSlot) (i : Nat) (v : Bool) := ls.set i (put (.bool v))

def classification (x : Input) :=
  if x.s.val = 60 then 2
  else if x.y = 0 ∨ x.date = false ∨ x.h.val ≥ 24 ∨ x.m.val ≥ 60 ∨ x.s.val ≥ 60 then 1
  else 0

theorem run (x : Input) (hy : Mir.fits x.y) :
    RunsV2 Captured.program (fun o => o = .returned ⟨tag (classification x),⟨[]⟩⟩)
      (atPc 0 0 (base x)) := by
  have head : To (atPc 0 0 (base x))
      (atPc 0 4 (flag (secTest x) 6 (decide (x.s.val = 60)))) := by
    refine advance 2 (atPc 0 2 (secTest x)) rfl ?_
    exact compareStep (src := 5) (tmp := 7) (flag := 6) (literal := lit 60)
      (Decimal.valid _ x.s.isLt) (leap x.s) (.inl rfl)
      rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl (.refl _)
  apply runsToV2_runsV2 head
  unfold classification
  by_cases hs : x.s.val = 60
  · rw [decide_eq_true hs,ite_eq_left hs]
    exact ⟨8,rfl⟩
  rw [decide_eq_false hs,ite_eq_right hs]
  have y : To (atPc 0 4 (flag (secTest x) 6 false))
      (atPc 2 5 (flag (yearTest x) 8 (decide (x.y = 0)))) := by
    refine advance 4 (atPc 2 3 (yearTest x)) rfl ?_
    exact compareStep (src := 1) (tmp := 9) (flag := 8) (literal := zero)
      (signedOk _) (year x.y hy) (.inl rfl)
      rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl (.refl _)
  apply runsToV2_runsV2 y
  by_cases hz : x.y = 0
  · rw [decide_eq_true hz,ite_eq_left (.inl hz)]
    exact ⟨16,rfl⟩
  rw [decide_eq_false hz]
  have date : To (atPc 2 5 (flag (yearTest x) 8 false))
      (atPc 4 3 (flag (dateTest x) 10 x.date)) := by
    refine advance 3 (atPc 4 2 (dateTest x)) rfl ?_
    exact assign (old := none) (ty := .bool) (dst := 10) (mid := dateTest x)
      (.use (place 2)) (.bool x.date) rfl rfl rfl rfl rfl rfl rfl (.refl _)
  apply runsToV2_runsV2 date
  cases hd : x.date with
  | false =>
    rw [ite_eq_left (.inr (.inl rfl))]
    exact ⟨16,rfl⟩
  | true =>
    have hour : To (atPc 4 3 (flag (dateTest x) 10 true))
        (atPc 5 4 (flag (hourTest x) 11 (decide (x.h.val ≥ 24)))) := by
      refine advance 3 (atPc 5 2 (hourTest x)) rfl ?_
      exact compareStep (src := 3) (tmp := 12) (flag := 11) (literal := lit 24)
        (Decimal.valid _ x.h.isLt) (ge _ 24 x.h.isLt (by decide)) (.inr rfl)
        rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl (.refl _)
    apply runsToV2_runsV2 hour
    by_cases hh : x.h.val ≥ 24
    · rw [decide_eq_true hh,ite_eq_left (by simp [hh])]
      exact ⟨16,rfl⟩
    rw [decide_eq_false hh]
    have minute : To (atPc 5 4 (flag (hourTest x) 11 false))
        (atPc 7 5 (flag (minTest x) 13 (decide (x.m.val ≥ 60)))) := by
      refine advance 4 (atPc 7 3 (minTest x)) rfl ?_
      exact compareStep (src := 4) (tmp := 14) (flag := 13) (literal := lit 60)
        (Decimal.valid _ x.m.isLt) (ge _ 60 x.m.isLt (by decide)) (.inr rfl)
        rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl (.refl _)
    apply runsToV2_runsV2 minute
    by_cases hm : x.m.val ≥ 60
    · rw [decide_eq_true hm,ite_eq_left (by simp [hm])]
      exact ⟨16,rfl⟩
    rw [decide_eq_false hm]
    have second : To (atPc 7 5 (flag (minTest x) 13 false))
        (atPc 9 5 (flag (lastTest x) 15 (decide (x.s.val ≥ 60)))) := by
      refine advance 4 (atPc 9 3 (lastTest x)) rfl ?_
      exact compareStep (src := 5) (tmp := 16) (flag := 15) (literal := lit 60)
        (Decimal.valid _ x.s.isLt) (ge _ 60 x.s.isLt (by decide)) (.inr rfl)
        rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl (.refl _)
    apply runsToV2_runsV2 second
    by_cases h : x.s.val ≥ 60
    · rw [decide_eq_true h,ite_eq_left (by simp [h])]
      exact ⟨16,rfl⟩
    rw [decide_eq_false h,ite_eq_right (by simp [hz,hh,hm,h])]
    exact ⟨16,rfl⟩

def outcome : DateTime.Outcome → Nat
  | .accepted _ => 0
  | .invalid => 1
  | .unsupportedLeapSecond => 2

abbrev fields (y : Int) (m d : Nat) (hour minute second : Fin 256) : DateTime.Fields :=
  ((y,m,d),hour.val,minute.val,second.val)
local instance (y : Int) (m d : Nat) : Decidable (Civil.valid y m d) := by
  unfold Civil.valid
  infer_instance

abbrev input (y : Int) (m d : Nat) (hour minute second : Fin 256) : Input :=
  ⟨y,decide (Civil.valid y m d),hour,minute,second⟩

theorem agrees (y : Int) (m d : Nat) (h i s : Fin 256) (lo : 0 ≤ y) (hi : y ≤ 9999) :
    classification (input y m d h i s) =
      outcome (DateTime.validate (fields y m d h i s)) := by
  unfold classification input DateTime.validate fields
  dsimp only
  by_cases leapSecond : s.val = 60
  · simp [leapSecond,outcome]
  have no : (s.val : Int) ≠ 60 := by omega
  rw [ite_eq_right leapSecond,ite_eq_right no]
  split <;> split <;> try rfl
  all_goals
    unfold DateTime.admissible Civil.supported Clock.validTime at *
    simp only [decide_eq_false_iff_not] at *
    by_cases ok : Civil.valid y m d <;> simp only [ok,not_true_eq_false,not_false_eq_true,
      and_false,false_and,and_true,or_true,true_or,false_or] at * <;> omega

/-- The date predicate is supplied as a Boolean. The theorem is about
    diagnostic classification, before calculation of a civil tick. -/
theorem localStatus (y : Int) (m d : Nat) (h i s : Fin 256) (lo : 0 ≤ y) (hi : y ≤ 9999) :
    let q := query (input y m d h i s)
    WellFormedV2 Captured.program q ∧ ∀ o, BehaviorV2 Captured.program q o ↔
      o = .returned ⟨tag (outcome (DateTime.validate (fields y m d h i s))),⟨[]⟩⟩ := by
  let x := input y m d h i s
  have steps := run x (by change Mir.fits y; unfold Mir.fits; omega)
  rw [← agrees y m d h i s lo hi]
  obtain ⟨safe,ret⟩ := wellFormed_and_behaviorV2_of_runsV2 (entry x) steps
  refine ⟨safe, fun _ => ⟨behaviorV2_eq_of_runsV2 (entry x) steps,?_⟩⟩
  rintro rfl
  exact ret

#print axioms localStatus
end
end Occura.Status
