import DecimalValue

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Decimal
noncomputable section
set_option maxRecDepth 8192
set_option maxHeartbeats 500000

abbrev success (a b : Nat) := Val.optionVal (some (byte (BasicUTC.pair a b)))

theorem accept (a b : Nat) (ha : BasicUTC.digit a) (hb : BasicUTC.digit b) :
    RunsV2 prog (fun o => o = .returned ⟨success a b,⟨[]⟩⟩) (accepts a b) := by
  apply runsToV2_runsV2 (first a b ha)
  apply runsToV2_runsV2 (second a b hb)
  apply runsToV2_runsV2 (add a b ha hb)
  let mid := work a b
  let done := mid.set 0 (put (success a b))
  have ok := valid (BasicUTC.pair a b) (by have := (BasicUTC.decimal a b ha hb).1; omega)
  have step : To (state 9 3 (total a b)) (state 9 4 done) := by
    refine assign (old := none) (ty := .option ty) (dst := 0) (mid := mid) (final := done)
      (.aggregateOption 1 ty (some (.move ⟨10,[]⟩))) (success a b) ok
      rfl rfl ?_ rfl rfl rfl (.refl _)
    change (if false || !checkValV2 (byte (BasicUTC.pair a b)) ty then
      Except.error FaultKind.unsupported else .ok (success a b,mid,entryMemory)) = _
    rw [ok]
    rfl
  exact runsToV2_runsV2 step ⟨4,rfl⟩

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
  obtain ⟨init,start⟩ := entry a b ha hb
  have test := guards a b ha hb
  let out := if BasicUTC.digit a ∧ BasicUTC.digit b then success a b else .optionVal none
  have run : RunsV2 prog (fun o => o = .returned ⟨out,⟨[]⟩⟩) (state 0 0 (initial a b)) := by
    apply runsToV2_runsV2 start
    apply runsToV2_runsV2 test
    unfold out
    split
    · rename_i h
      exact accept a b h.1 h.2
    · exact reject a b
  obtain ⟨safe,ret⟩ := wellFormed_and_behaviorV2_of_runsV2 init run
  refine ⟨safe,decode a ha,decode b hb,?_,fun _ => ⟨behaviorV2_eq_of_runsV2 init run,?_⟩⟩
  · intro da db
    exact decode _ (by have := (BasicUTC.decimal a b da db).1; omega)
  · rintro rfl
    exact ret

#print axioms decimalPair
end
end Occura.Decimal
