import DecimalValue

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Decimal
noncomputable section
set_option maxRecDepth 8192
set_option maxHeartbeats 500000

abbrev success (a b : Nat) := Val.optionVal (some (byte (BasicUTC.pair a b)))

abbrev doneState (c : Context) (a b : Nat) (v : Val) :=
  state c 10 1 ((slots a b).set 0 (put v))

theorem accept (c : Context) (a b : Nat) (ha : BasicUTC.digit a) (hb : BasicUTC.digit b) :
    To c (accepts c a b) (doneState c a b (success a b)) := by
  apply runsToV2_trans (first c a b ha)
  apply runsToV2_trans (second c a b hb)
  apply runsToV2_trans (add c a b ha hb)
  let mid := work a b
  let done := mid.set 0 (put (success a b))
  have ok := valid (BasicUTC.pair a b) (by have := (BasicUTC.decimal a b ha hb).1; omega)
  have step : To c (state c 9 3 (total a b)) (state c 9 4 done) := by
    refine assign (old := none) (ty := .option ty) (dst := 0) (mid := mid) (final := done)
      (.aggregateOption 1 ty (some (.move ⟨10,[]⟩))) (success a b) ok
      rfl rfl ?_ rfl rfl rfl (.refl _)
    change (if false || !checkValV2 (byte (BasicUTC.pair a b)) ty then
      Except.error FaultKind.unsupported else .ok (success a b,mid,entryMemory)) = _
    rw [ok]
    rfl
  apply runsToV2_trans step
  exact advance 3 (doneState c a b (success a b)) (by obtain ⟨_,_,_,_|_⟩ := c <;> rfl) (.refl _)

abbrev result (a b : Nat) :=
  if BasicUTC.digit a ∧ BasicUTC.digit b then success a b else Val.optionVal none

/-- Execute up to the return terminator. Only the final return depends on
    whether the caller is present and where it expects its result. -/
theorem evaluate (c : Context) (a b : Nat) (ha : a < 256) (hb : b < 256) :
    To c (state c 0 0 (initial a b)) (doneState c a b (result a b)) := by
  apply runsToV2_trans (pack c a b ha hb)
  apply runsToV2_trans (guards c a b ha hb)
  unfold result
  split
  · rename_i h
    exact accept c a b h.1 h.2
  · exact advance 3 (doneState c a b (.optionVal none))
      (by obtain ⟨_,_,_,_|_⟩ := c <;> rfl) (.refl _)

#print axioms evaluate

/-- All pairs of Rust bytes, including non-ASCII and malformed input.
    On success the output is the exact base-ten value without truncation. -/
theorem decimalPair (a b : Nat) (ha : a < 256) (hb : b < 256) :
    let q : Query := {args := [byte a,byte b]}
    let out := if BasicUTC.digit a ∧ BasicUTC.digit b then success a b else .optionVal none
    WellFormedV2 prog q ∧
    decodeScalar ⟨.i8,false,BitVec.ofNat 128 a⟩ = a ∧
    decodeScalar ⟨.i8,false,BitVec.ofNat 128 b⟩ = b ∧
    (BasicUTC.digit a → BasicUTC.digit b →
      decodeScalar ⟨.i8,false,BitVec.ofNat 128 (BasicUTC.pair a b)⟩ = BasicUTC.pair a b) ∧
    ∀ o, BehaviorV2 prog q o ↔ o = .returned ⟨out,⟨[]⟩⟩ := by
  have init := entry a b ha hb
  have run : RunsV2 prog (fun o => o = .returned ⟨result a b,⟨[]⟩⟩)
      (state standalone 0 0 (initial a b)) :=
    runsToV2_runsV2 (evaluate standalone a b ha hb) ⟨1,by unfold result; split <;> rfl⟩
  obtain ⟨safe,ret⟩ := wellFormed_and_behaviorV2_of_runsV2 init run
  refine ⟨safe,decode a ha,decode b hb,?_,fun _ => ⟨behaviorV2_eq_of_runsV2 init run,?_⟩⟩
  · intro da db
    exact decode _ (by have := (BasicUTC.decimal a b da db).1; omega)
  · rintro rfl
    exact ret

#print axioms decimalPair
end
end Occura.Decimal
