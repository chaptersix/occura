import ParserUnit

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Parser
noncomputable section
set_option maxHeartbeats 600000
set_option maxRecDepth 8192

/-- Decode a returned LocalResult as the public status. The outer Option
    distinguishes malformed MIR values from the modeled error outcomes. -/
def publicStatus : Val → Option DateTime.Outcome
  | .adtVal 0 (.tuple []) | .adtVal 1 (.tuple []) => some .invalid
  | .adtVal 2 (.tuple []) => some .unsupportedLeapSecond
  | .adtVal 3 (.tuple [.scalar s]) => some (.accepted (decodeScalar s))
  | _ => none

theorem decodeExpected (fields : Option DateTime.Fields) :
    publicStatus (expected fields) = some ((fields.map DateTime.validate).getD .invalid) := by
  cases fields with
  | none => rfl
  | some f =>
    simp only [expected,Option.map_some,Option.getD_some]
    cases eq : DateTime.validate f with
    | invalid | unsupportedLeapSecond => rfl
    | accepted t =>
      have ht := ((DateTime.accepted f t).mp eq).1
      change some (DateTime.Outcome.accepted (decodeScalar (Wide.scalar t))) = _
      have safe := Clock.unix_safe t ht
      rw [Wide.decode t (by unfold Wide.fits; omega)]

abbrev Bytes := List (Fin 256)
abbrev codes (xs : Bytes) := xs.map Fin.val
abbrev marker (z : Fin 256) := z.val = 90 ∨ z.val = 122

/-- Specification of the adapter around the actual captured parser.
    The suffix check precedes length checking. Missing UTC maps to none.
    The wrapper's string operations are outside the captured program. -/
inductive Adapter : Bytes → Option DateTime.Outcome → Prop
  | missing {xs} (h : ¬BasicUTC.utcSuffix (codes xs)) : Adapter xs none
  | length {xs z} (hz : marker z) (h : xs.length ≠ 15) :
      Adapter (xs ++ [z]) (some .invalid)
  | call {f : Fin 15 → Fin 256} {z v} (hz : marker z)
      (run : BehaviorV2 prog {args := [raw f]} (.returned ⟨v,⟨[]⟩⟩)) :
      Adapter (List.ofFn f ++ [z]) (publicStatus v)

theorem hasSuffix (xs : Bytes) (z : Fin 256) (hz : marker z) :
    BasicUTC.utcSuffix (codes (xs ++ [z])) := by
  simp [BasicUTC.utcSuffix,codes,List.getLast?_append,marker] at *
  exact hz

theorem sameLexical (f : Fin 15 → Fin 256) (z : Fin 256) (hz : marker z) :
    BasicUTC.lexical (codes (List.ofFn f ++ [z])) = lexical f := by
  change BasicUTC.lexical [(f 0).val,(f 1).val,(f 2).val,(f 3).val,(f 4).val,
    (f 5).val,(f 6).val,(f 7).val,(f 8).val,(f 9).val,(f 10).val,(f 11).val,
    (f 12).val,(f 13).val,(f 14).val,z.val] =
    BasicUTC.lexical [(f 0).val,(f 1).val,(f 2).val,(f 3).val,(f 4).val,
    (f 5).val,(f 6).val,(f 7).val,(f 8).val,(f 9).val,(f 10).val,(f 11).val,
    (f 12).val,(f 13).val,(f 14).val,90]
  unfold marker at hz
  simp only [BasicUTC.lexical,hz,true_or]

theorem adapterSound {xs : Bytes} {out} (h : Adapter xs out) :
    BasicUTC.instant (codes xs) = out := by
  cases h with
  | missing h => exact (BasicUTC.missingSuffix _).mpr h
  | @length xs z hz h =>
    have bad : BasicUTC.lexical (codes (xs ++ [z])) = none := by
      cases eq : BasicUTC.lexical (codes (xs ++ [z])) with
      | none => rfl
      | some f =>
        have len := (BasicUTC.suffix _ f eq).2
        simp [codes] at len
        omega
    rw [BasicUTC.malformed _ bad,ite_eq_left (hasSuffix xs z hz)]
  | @call f z v hz run =>
    have eq := ((parseBasic f).2 _).mp run
    cases eq
    rw [BasicUTC.instant,ite_eq_left (hasSuffix _ _ hz),BasicUTC.parse,
      sameLexical f z hz,decodeExpected]

theorem adapterTotal (xs : Bytes) : ∃ out, Adapter xs out := by
  by_cases hz : BasicUTC.utcSuffix (codes xs)
  · obtain ⟨z,last,mark⟩ : ∃ z, xs.getLast? = some z ∧ marker z := by
      unfold BasicUTC.utcSuffix codes at hz
      rw [List.getLast?_map] at hz
      cases e : xs.getLast? with
      | none => simp [e] at hz
      | some z =>
        refine ⟨z,rfl,?_⟩
        simpa [e,marker] using hz
    obtain ⟨ys,rfl⟩ := List.getLast?_eq_some_iff.mp last
    by_cases len : ys.length = 15
    · let f : Fin 15 → Fin 256 := fun i => ys[i.val]'(by omega)
      have same : List.ofFn f = ys := by
        apply List.ext_getElem
        · simp [len]
        · intro i a b
          rw [List.getElem_ofFn]
      rw [← same]
      exact ⟨_,Adapter.call mark (((parseBasic f).2 _).mpr rfl)⟩
    · exact ⟨_,Adapter.length mark len⟩
  · exact ⟨_,Adapter.missing hz⟩

/-- Total and exact for any byte sequence, assuming the wrapper implements
    Adapter. Only the fixed-width call in this relation is captured MIR. -/
theorem adapterExact (xs : Bytes) (out : Option DateTime.Outcome) :
    Adapter xs out ↔ BasicUTC.instant (codes xs) = out := by
  refine ⟨adapterSound,fun eq => ?_⟩
  obtain ⟨y,h⟩ := adapterTotal xs
  exact ((adapterSound h).symm.trans eq) ▸ h

theorem adapterAccepted (xs : Bytes) (t : Int) :
    Adapter xs (some (.accepted t)) ↔ Clock.domain t ∧
      ∃ sep z, BasicUTC.letters sep z ∧ codes xs = BasicUTC.spelling (Clock.parts t) sep z :=
  (adapterExact xs _).trans (BasicUTC.instantAccepted _ _)

#print axioms adapterExact
#print axioms adapterAccepted
end
end Occura.Parser
