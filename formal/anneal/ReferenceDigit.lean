import ReferenceByte
open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Positive.Mir.RefDigit
open Reference (num word validNum)
noncomputable section
open ParserFrame (put dead empty advance assign)
open Decimal (byte)
open BasicUTC (digit)
set_option maxRecDepth 8192
set_option maxHeartbeats 700000

def expected (a b : Nat) :=
  if digit b ∧ Positive.fits a (b-48) then someNum (10*a+(b-48)) else .optionVal none

theorem emit (a b : Nat) (h : 10*a+(b-48) ≤ upper) :
    RunsV2 prog (fun o => o = .returned ⟨someNum (10*a+(b-48)),⟨[]⟩⟩)
      (pc 8 3 (last a b)) := by
  let n := 10*a+(b-48)
  have ok := validNum n (by unfold upper at h; unfold n; omega)
  let ls := (last a b).set 12 empty
  refine runsToV2_runsV2 (s2 := pc 8 4 (ls.set 0 (put (someNum n)))) ?_ ?_
  · refine assign (body := body) (old := none) (ty := .option word) (dst := 0) (mid := ls)
      (final := ls.set 0 (put (someNum n))) rfl
      (.aggregateOption 1 word (some (.move ⟨12,[]⟩))) (someNum n) ok
      rfl rfl ?_ rfl rfl rfl (.refl _)
    change (if false || !checkValV2 (num n) word then
        Except.error FaultKind.unsupported else .ok (someNum n,ls,entryMemory)) = _
    rw [ok]
    rfl
  exact ⟨6,rfl⟩

theorem referenceDigit (a b : Nat) (ha : a ≤ upper) (hb : b < 256) :
    WellFormedV2 prog (query a b) ∧ ∀ o, BehaviorV2 prog (query a b) o ↔
      o = .returned ⟨expected a b,⟨[]⟩⟩ := by
  have small : a < 2^64 := by unfold upper at ha; omega
  have run : RunsV2 prog (fun o => o = .returned ⟨expected a b,⟨[]⟩⟩)
      (pc 0 0 (base a b)) := by
    apply runsToV2_runsV2 (test a b hb)
    by_cases db : digit b
    · rw [ite_eq_left db]
      apply runsToV2_runsV2 (check a b small db)
      by_cases fit : Positive.fits a (b-48)
      · rw [decide_eq_true fit,expected,ite_eq_left ⟨db,fit⟩]
        apply runsToV2_runsV2 (multiply a b ha)
        apply runsToV2_runsV2 (add a b ha hb)
        exact emit a b ((guard _ _ (by unfold digit at db; omega)).mp fit)
      rw [decide_eq_false fit,expected,ite_eq_right (fun h => fit h.2)]
      exact ⟨9,rfl⟩
    rw [ite_eq_right db,expected,ite_eq_right (fun h => db h.1)]
    exact ⟨3,rfl⟩
  obtain ⟨safe,ret⟩ := wellFormed_and_behaviorV2_of_runsV2 (entry a b small hb) run
  refine ⟨safe,fun _ => ⟨behaviorV2_eq_of_runsV2 (entry a b small hb) run,?_⟩⟩
  rintro rfl
  exact ret

/-- Decode the unsigned reference and the signed production value independently. -/
theorem stepAgreement (a b : Nat) (ha : a ≤ upper) (hb : b < 256) (v w : Val)
    (refRun : BehaviorV2 prog (query a b) (.returned ⟨v,⟨[]⟩⟩))
    (prodRun : BehaviorV2 Step.prog (Step.query a b) (.returned ⟨w,⟨[]⟩⟩)) :
    Finish.decode v = Finish.decode w ∧
    Finish.decode v = if digit b ∧ 10*a+(b-48) ≤ upper then some (10*a+(b-48)) else none := by
  have e := ((referenceDigit a b ha hb).2 _).mp refRun
  have f := ((Step.positiveStep a b ha hb).2 _).mp prodRun
  cases e
  cases f
  by_cases db : digit b
  · have hd : b-48 < 10 := by unfold digit at db; omega
    by_cases fit : Positive.fits a (b-48)
    · have hn := (guard _ _ hd).mp fit
      simp only [expected,Step.expected,Step.result,output,db,fit,hn,true_and,↓reduceIte,
        someNum,success,Wide.val,num,Finish.decode]
      unfold upper at hn
      rw [Reference.decode _ (by omega),Wide.decode _ (by unfold Wide.fits; omega)]
      simp
      omega
    have over := mt (guard _ _ hd).mpr fit
    simp [expected,Step.expected,Step.result,output,db,fit,over,Finish.decode]
  simp [expected,Step.expected,db,Finish.decode]

#print axioms referenceDigit
#print axioms stepAgreement
end
end Occura.Positive.Mir.RefDigit
