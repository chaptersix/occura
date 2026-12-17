import AppendDigit

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Positive.Mir
noncomputable section
open BasicUTC
set_option maxRecDepth 8192

/-- Model of the loop around the captured function. Non-digits stop
    before a call. Rejected prefixes stop before consuming another byte.
    A successful return must supply the accumulator to the next call. -/
inductive Run : List Nat → Nat → Option Nat → Nat → Prop
  | finish (a : Nat) : Run [] a (if 0 < a then some a else none) 0
  | malformed {b bs a} : ¬ digit b → Run (b::bs) a none 1
  | rejected {b bs} {a : Nat} : digit b →
      BehaviorV2 prog (query a (↑(b-48 : Nat)))
        (.returned ⟨.optionVal none,⟨[]⟩⟩) → Run (b::bs) a none 1
  | next {b bs} {a : Nat} {s : ScalarVal} {result steps} : digit b →
      BehaviorV2 prog (query a (↑(b-48 : Nat)))
        (.returned ⟨.optionVal (some (.scalar s)),⟨[]⟩⟩) →
      Run bs (decodeScalar s).toNat result steps → Run (b::bs) a result (steps + 1)

theorem traceSound {bs a out steps} (h : Run bs a out steps) (ha : a ≤ upper) :
    scan bs a = out := by
  induction h with
  | finish => rfl
  | malformed bad => simp [scan,bad]
  | @rejected b bs a db run =>
    have hd : b - 48 < 10 := by unfold digit at db; omega
    have eq := ((appendDigit a _ ha hd).2 _).mp run
    unfold output at eq
    split at eq
    · simp [success] at eq
    · rename_i bad; simp [scan,db,bad]
  | @next b bs a s out steps db run _ ih =>
    have hd : b - 48 < 10 := by unfold digit at db; omega
    have eq := ((appendDigit a _ ha hd).2 _).mp run
    unfold output at eq
    split at eq
    · rename_i ok
      have v : s = Wide.scalar (10*(a:Int) + ↑(b-48 : Nat)) := by
        simpa [success,Wide.val] using eq
      have hn := (guard _ _ hd).mp ok
      have val : (decodeScalar s).toNat = 10*a + (b-48) := by
        rw [v,Wide.decode _ (by unfold Wide.fits; unfold upper at ha; omega)]
        omega
      rw [scan,ite_eq_left ⟨db,ok⟩,← val]
      exact ih (val.symm ▸ hn)
    · simp at eq

def Trace (bs : List Nat) (a : Nat) (out : Option Nat) := ∃ steps, Run bs a out steps

theorem work {bs a out steps} (h : Run bs a out steps) :
    steps ≤ bs.length ∧ (out ≠ none → steps = bs.length) := by
  induction h <;> simp_all <;> omega

theorem traceTotal (bs : List Nat) (a : Nat) (ha : a ≤ upper) :
    Trace bs a (scan bs a) := by
  induction bs generalizing a with
  | nil => exact ⟨_,.finish a⟩
  | cons b bs ih =>
    rw [scan]
    by_cases db : digit b
    · have hd : b - 48 < 10 := by unfold digit at db; omega
      have ret := (appendDigit a _ ha hd).2
      by_cases ok : Positive.fits a (b-48)
      · rw [ite_eq_left ⟨db,ok⟩]
        have hn := (guard _ _ hd).mp ok
        obtain ⟨k,tail⟩ := ih _ hn
        refine ⟨k+1,.next (s := Wide.scalar (10*(a:Int) + ↑(b-48 : Nat))) db ((ret _).mpr ?_) ?_⟩
        · simp [output,ok,success,Wide.val]
        · rw [Wide.decode _ (by unfold Wide.fits; unfold upper at ha; omega)]
          rw [show (10*(a:Int) + ↑(b-48 : Nat)).toNat = 10*a+(b-48) by omega]
          exact tail
      · rw [ite_eq_right (by simp [ok])]
        exact ⟨1,.rejected db ((ret _).mpr (by simp [output,ok]))⟩
    · rw [ite_eq_right (by simp [db])]
      exact ⟨1,.malformed db⟩

theorem traceExact (bs : List Nat) (out : Option Nat) :
    Trace bs 0 out ↔ scan bs 0 = out := by
  refine ⟨fun ⟨_,h⟩ => traceSound h (Nat.zero_le _),?_⟩
  rintro rfl
  exact traceTotal bs 0 (Nat.zero_le _)

theorem traceAccepted (bs : List Nat) (n : Nat) :
    Trace bs 0 (some n) ↔ accepts bs n :=
  (traceExact bs _).trans (exactValue bs n)

theorem traceRejected (bs : List Nat) :
    Trace bs 0 none ↔ ¬ ∃ n, accepts bs n :=
  (traceExact bs _).trans (Positive.rejected bs)

#print axioms work
#print axioms traceExact
#print axioms traceAccepted
#print axioms traceRejected
end
end Occura.Positive.Mir
