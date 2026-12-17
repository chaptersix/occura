import FieldMonth

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Field
noncomputable section
variable [mode : Mode]
open Decimal (put empty dead slot ty)
set_option maxRecDepth 16384
set_option maxHeartbeats 900000
abbrev cont (n : Nat) := Val.adtVal 0 (.tuple [Decimal.byte n])
omit mode in
theorem accept (n : Nat) (hn : n < 100) :
    checkValV2 (cont n) Captured.ty_15 = true := by
  change checkValV2 (Decimal.byte n) ty && true = true
  rw [Decimal.valid _ (by omega)]
  rfl

abbrev prefixSlots (s : Site) := Fin ((edge s).dst - 1) → LocalSlot
abbrev optionSlots (s : Site) (pre : prefixSlots s) (rest : List LocalSlot)
    (a b c d : LocalSlot) := List.ofFn pre ++ a :: b :: c :: d :: rest

/-- The captured Try::branch on Some preserves the decoded byte at all seven
    sites. The other local slots remain symbolic. -/
theorem takeSome (s : Site) (pre : prefixSlots s) (rest : List LocalSlot)
    (n : Nat) (hn : n < 100) :
    To (after s (optionSlots s pre rest empty (put (someByte n)) empty empty))
      (atPos ((edge s).next+1) 0 (optionSlots s pre rest (flow n) empty dead dead)) := by
  let ls := optionSlots s pre rest empty (put (someByte n)) dead dead
  let mid := optionSlots s pre rest empty empty dead dead
  refine advance 2 (atPos (edge s).next 2 ls) (by cases mode <;> cases s <;> rfl) ?_
  refine .step ?_ (.refl _)
  refine evalStepV2_coreCall_contract_ok (body := body)
    (bb := body.basicBlocks.get ⟨(edge s).next,by cases s <;> decide⟩)
    (f := ParserFrame.frame ctx (edge s).next 2 ls) (m1 := entryMemory) (m2 := entryMemory)
    (op := .tryBranchOption ty) (args := [.move (dst s)]) (dst := ⟨(edge s).dst-1,[]⟩)
    (target := (edge s).next+1) (uw := .continue_) (dstTy := Captured.ty_15)
    (typedArgs := [(opt,someByte n)]) (resVal := cont n)
    (locals1 := mid) (locals2 := optionSlots s pre rest (flow n) empty dead dead)
    (by cases mode <;> rfl) ?_ ?_ ?_ ?_ rfl ?_ ?_ rfl ?_ rfl ?_ rfl
  all_goals try refine writePlaceV2_immediate_ok (oldOpt := none) (accept n hn) ?_ ?_
  all_goals cases s <;> rfl

abbrev beforeMonthFlow (f : Bytes) (y : Int) : prefixSlots .month :=
  fun i => monthSlots f y ⟨i.val,by exact Nat.lt_trans i.isLt (by decide)⟩

theorem monthSuccess (f : Bytes) (h : separator (f 8))
    (hy : digits (f 0) (f 1) ∧ digits (f 2) (f 3))
    (hm : digits (f 4) (f 5)) :
    To (state f 0 0) (atPos 17 0
      (optionSlots .month (beforeMonthFlow f (yearNumber f)) (monthTail f)
        (flow (BasicUTC.pair (f 4) (f 5))) empty dead dead)) := by
  have steps := thirdPair f h hy
  unfold Decimal.result at steps
  rw [ite_eq_left hm] at steps
  apply runsToV2_trans steps
  exact takeSome .month (beforeMonthFlow f (yearNumber f)) (monthTail f) _
    (BasicUTC.decimal _ _ hm.1 hm.2).1

#print axioms takeSome
#print axioms monthSuccess
end
end Occura.Field
