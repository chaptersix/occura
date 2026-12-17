import FieldUnit
import ParserLexical

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Parser
noncomputable section
set_option maxRecDepth 16384
set_option maxHeartbeats 1000000

/-- The captured decoder returns exactly the lexical result to local 9. -/
theorem decoderCall (f : Fin 15 → Fin 256) : decoderPath f := by
  have path := @Field.executeFields (.nested (raw f)) f
  have eq : Field.encode (Field.reference f) = encodedFields (raw f) (lexical f) := by
    change Field.encode (lexical f) = _
    cases lexical f with
    | none => rfl
    | some fields =>
      obtain ⟨⟨y,m,d⟩,h,i,s⟩ := fields
      rfl
  rw [eq] at path
  exact path

/-- All 15-byte arrays, including non-ASCII inputs. A successful result
    is a civil tick. No UTC offset or time zone has been applied. -/
theorem parseBasic (f : Fin 15 → Fin 256) :
    let q : Query := {args := [raw f]}
    WellFormedV2 prog q ∧ ∀ o, BehaviorV2 prog q o ↔
      o = .returned ⟨expected (lexical f),⟨[]⟩⟩ :=
  parserOfDecoder f (decoderCall f)

#print axioms decoderCall
#print axioms parseBasic
end
end Occura.Parser
