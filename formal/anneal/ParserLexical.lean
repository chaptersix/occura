import ParserMonth

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Parser
noncomputable section
set_option maxHeartbeats 1000000
set_option maxRecDepth 16384

/-- Append Z only to reuse the grammar. The resulting tick remains local. -/
abbrev lexical (f : Fin 15 → Fin 256) :=
  BasicUTC.lexical ((List.ofFn f).map Fin.val ++ [90])

def encodedFields (v : Val) : Option DateTime.Fields → Val
  | none => .adtVal 0 (.tuple [])
  | some ((y,m,d),h,i,s) => someTuple ⟨v,y,m,d,h.toNat,i.toNat,s.toNat⟩

def expected : Option DateTime.Fields → Val
  | none => rejected 0
  | some fields => encodedOutcome (DateTime.validate fields)

/-- Account for malformed input as well as every numeric case. -/
theorem lexicalReturn (v : Val) (xs : List Nat) :
    returns (expected (BasicUTC.lexical xs))
      (decoded v (encodedFields v (BasicUTC.lexical xs))) := by
  unfold BasicUTC.lexical
  split
  · rename_i a b c d e g i j t k l m n p q z
    split
    · rename_i ok
      obtain ⟨ha,hb,hc,hd,he,hg,hi,hj,_,hk,hl,hm,hn,hp,hq,_⟩ := ok
      have ab := (BasicUTC.decimal a b ha hb).1
      have cd := (BasicUTC.decimal c d hc hd).1
      exact decodedReturn ⟨v,↑(100 * BasicUTC.pair a b + BasicUTC.pair c d),
        BasicUTC.pair e g,BasicUTC.pair i j,BasicUTC.pair k l,
        BasicUTC.pair m n,BasicUTC.pair p q⟩
        (by dsimp; omega) (by dsimp; omega)
        (Nat.lt_trans (BasicUTC.decimal e g he hg).1 (by decide))
        (Nat.lt_trans (BasicUTC.decimal i j hi hj).1 (by decide))
        (Nat.lt_trans (BasicUTC.decimal k l hk hl).1 (by decide))
        (Nat.lt_trans (BasicUTC.decimal m n hm hn).1 (by decide))
        (Nat.lt_trans (BasicUTC.decimal p q hp hq).1 (by decide))
    · exact malformed v
  · exact malformed v

/-- Open obligation for the nested decoder, including its return to parse_basic. -/
def decoderPath (f : Fin 15 → Fin 256) :=
  let v := raw f
  To (ParserFrame.state (decodeCtx v) 0 0 (initLocalsLoop fieldBody [v] 0 fieldBody.locals))
    (decoded v (encodedFields v (lexical f)))

theorem parserOfDecoder (f : Fin 15 → Fin 256) (path : decoderPath f) :
    let q : Query := {args := [raw f]}
    WellFormedV2 prog q ∧ ∀ o, BehaviorV2 prog q o ↔
      o = .returned ⟨expected (lexical f),⟨[]⟩⟩ := by
  obtain ⟨init,entry⟩ := decoderEntry f
  have run := runsToV2_runsV2 (runsToV2_trans entry path)
    (lexicalReturn (raw f) ((List.ofFn f).map Fin.val ++ [90]))
  obtain ⟨safe,ret⟩ := wellFormed_and_behaviorV2_of_runsV2 init run
  refine ⟨safe,fun _ => ⟨behaviorV2_eq_of_runsV2 init run,?_⟩⟩
  rintro rfl
  exact ret

#print axioms lexicalReturn
#print axioms parserOfDecoder
end
end Occura.Parser
