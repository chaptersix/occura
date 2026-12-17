import PositiveStep
import PositiveFinish

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Positive.Mir
noncomputable section
open BasicUTC
set_option maxRecDepth 8192

abbrev Bytes := List (Fin 256)
abbrev codes (bs : Bytes) := bs.map Fin.val

/-- The loop model inspects one byte by executing the captured Rust
    step. Only a successful return allows the trace to continue. -/
inductive Run : Bytes → Nat → Option Nat → Nat → Prop
  | finish (a : Nat) {v : Val} :
      BehaviorV2 Finish.prog (Finish.query a) (.returned ⟨v,⟨[]⟩⟩) →
      Run [] a (Finish.decode v) 0
  | rejected {b : Fin 256} {bs a} :
      BehaviorV2 Step.prog (Step.query a b) (.returned ⟨.optionVal none,⟨[]⟩⟩) →
      Run (b::bs) a none 1
  | next {b : Fin 256} {bs a} {s : ScalarVal} {result steps} :
      BehaviorV2 Step.prog (Step.query a b)
        (.returned ⟨.optionVal (some (.scalar s)),⟨[]⟩⟩) →
      Run bs (decodeScalar s).toNat result steps → Run (b::bs) a result (steps + 1)

theorem traceSound {bs a out steps} (h : Run bs a out steps) (ha : a ≤ upper) :
    scan (codes bs) a = out := by
  induction h with
  | finish a run =>
    have eq := ((Finish.positiveFinish a ha).2 _).mp run
    cases eq
    exact (Finish.exactResult a ha).symm
  | @rejected b bs a run =>
    have eq := ((Step.positiveStep a _ ha b.isLt).2 _).mp run
    rw [codes,List.map_cons,scan]
    split
    · rename_i ok; simp [Step.expected,Step.result,output,ok.1,ok.2,success] at eq
    · rfl
  | @next b bs a s out steps run _ ih =>
    have eq := ((Step.positiveStep a _ ha b.isLt).2 _).mp run
    have db : digit b.val := by
      apply Classical.byContradiction; intro bad
      simp [Step.expected,bad] at eq
    have ok : Positive.fits a (b.val-48) := by
      apply Classical.byContradiction; intro bad
      simp [Step.expected,db,Step.result,output,bad] at eq
    have v : s = Wide.scalar (10*(a:Int) + ↑(b.val-48 : Nat)) := by
      simpa [Step.expected,Step.result,db,output,ok,success,Wide.val] using eq
    have hd : b.val - 48 < 10 := by unfold digit at db; omega
    have hn := (guard _ _ hd).mp ok
    have val : (decodeScalar s).toNat = 10*a + (b.val-48) := by
      rw [v,Wide.decode _ (by unfold Wide.fits; unfold upper at ha; omega)]
      omega
    rw [codes,List.map_cons,scan,ite_eq_left ⟨db,ok⟩,← val]
    exact ih (val.symm ▸ hn)

def Trace (bs : Bytes) (a : Nat) (out : Option Nat) := ∃ steps, Run bs a out steps

theorem work {bs a out steps} (h : Run bs a out steps) :
    steps ≤ bs.length ∧ (out ≠ none → steps = bs.length) := by
  induction h <;> simp_all <;> omega

theorem traceTotal (bs : Bytes) (a : Nat) (ha : a ≤ upper) :
    Trace bs a (scan (codes bs) a) := by
  induction bs generalizing a with
  | nil =>
    change Trace [] a (if 0 < a then some a else none)
    rw [← Finish.exactResult a ha]
    exact ⟨0,.finish a (((Finish.positiveFinish a ha).2 _).mpr rfl)⟩
  | cons b bs ih =>
    rw [codes,List.map_cons,scan]
    have ret := (Step.positiveStep a _ ha b.isLt).2
    split
    · rename_i ok
      have hd : b.val - 48 < 10 := by have := ok.1; unfold digit at this; omega
      obtain ⟨k,tail⟩ := ih _ ((guard _ _ hd).mp ok.2)
      refine ⟨k+1,.next (s := Wide.scalar (10*(a:Int) + ↑(b.val-48 : Nat))) ((ret _).mpr ?_) ?_⟩
      · simp [Step.expected,Step.result,ok.1,ok.2,output,success,Wide.val]
      · rw [Wide.decode _ (by unfold Wide.fits; unfold upper at ha; omega)]
        rw [show (10*(a:Int) + ↑(b.val-48 : Nat)).toNat = 10*a+(b.val-48) by omega]
        exact tail
    · rename_i bad
      refine ⟨1,.rejected ((ret _).mpr ?_)⟩
      by_cases db : digit b.val
      · have over : ¬ Positive.fits a (b.val-48) := fun fit => bad ⟨db,fit⟩
        simp [Step.expected,Step.result,db,output,over]
      · simp [Step.expected,db]

theorem traceExact (bs : Bytes) (out : Option Nat) :
    Trace bs 0 out ↔ scan (codes bs) 0 = out := by
  refine ⟨fun ⟨_,h⟩ => traceSound h (Nat.zero_le _),?_⟩
  rintro rfl
  exact traceTotal bs 0 (Nat.zero_le _)

theorem traceAccepted (bs : Bytes) (n : Nat) :
    Trace bs 0 (some n) ↔ accepts (codes bs) n :=
  (traceExact bs _).trans (exactValue (codes bs) n)

theorem traceRejected (bs : Bytes) :
    Trace bs 0 none ↔ ¬ ∃ n, accepts (codes bs) n :=
  (traceExact bs _).trans (Positive.rejected (codes bs))

#print axioms work
#print axioms traceExact
#print axioms traceAccepted
#print axioms traceRejected
end
end Occura.Positive.Mir
