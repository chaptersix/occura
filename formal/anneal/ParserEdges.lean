import ParserReturn

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Parser
noncomputable section
open ParserFrame (put empty dead assign advance)
set_option maxRecDepth 16384
set_option maxHeartbeats 900000

abbrev bytes := MirTy.array Decimal.ty 15
abbrev start (v : Val) := initLocalsLoop body [v] 0 body.locals
abbrev decoding (v : Val) := ((start v).set 9 empty).set 10 empty
abbrev waiting (v : Val) := ParserFrame.frame ctx 0 3 (decoding v)
abbrev decodeCtx (v : Val) : ParserFrame.Context := ⟨8,6,some ⟨9,[]⟩,some 1,[waiting v]⟩
abbrev fieldBody := Captured.body_6

abbrev raw (f : Fin 15 → Fin 256) := Val.array ((List.ofFn f).map (fun b => Decimal.byte b.val))

theorem byteList (xs : List (Fin 256)) :
    checkValUniformV2 (fun v => checkValV2 v Decimal.ty) (xs.map (fun b => Decimal.byte b.val)) = true := by
  induction xs with
  | nil => rfl
  | cons x xs ih =>
    rw [List.map_cons,checkValUniformV2,ih]
    exact Bool.and_eq_true_iff.mpr ⟨Decimal.valid x.val x.isLt,rfl⟩

/-- For every well-typed input array, pass that same array to local_fields. -/
theorem decoderEntry (f : Fin 15 → Fin 256) :
    let v := raw f
    initStateV2 prog {args := [v]} = .ok (state 0 0 (start v)) ∧
    To (state 0 0 (start v)) (ParserFrame.state (decodeCtx v) 0 0
      (initLocalsLoop fieldBody [v] 0 fieldBody.locals)) := by
  let v := raw f
  have ok : checkValV2 v bytes = true := by
    unfold v raw bytes
    rw [checkValV2,List.length_map,List.length_ofFn,byteList]
    rfl
  have hc : checkArgsMatchV2 [v] [bytes] = true :=
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,ok,rfl⟩
  refine ⟨initStateV2_ok_of (p := prog) (q := {args := [v]}) (body := body)
    rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl hc rfl rfl,?_⟩
  refine advance 2 (state 0 2 (decoding v)) rfl ?_
  let ls := (decoding v).set 10 (put v)
  refine assign (body := body) (old := none) (dst := 10) (mid := decoding v) (final := ls)
    rfl (.use (.copy ⟨1,[]⟩)) v ok rfl rfl rfl rfl rfl rfl ?_
  refine .step ?_ (.refl _)
  exact evalStepV2_call_ok_imm (body := body) (calleeBody := fieldBody)
    (bb := body.basicBlocks.get ⟨0,by decide⟩) (frame := ParserFrame.frame ctx 0 3 ls)
    (callee := 6) (args := [.move ⟨10,[]⟩]) (dst := ⟨9,[]⟩) (t := 1)
    (dstTy := Captured.ty_9) (retTy := Captured.ty_9)
    (typedArgs := [(bytes,v)]) (vals := [v]) (locals1 := decoding v)
    (calleeLocals := initLocalsLoop fieldBody [v] 0 fieldBody.locals)
    (mem1 := entryMemory) (v := none) (u := .continue_)
    rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl hc rfl rfl rfl rfl rfl rfl rfl rfl

abbrev rejected (n : Nat) := Val.adtVal n (.tuple [])
abbrev decoded (v r : Val) := state 1 0 ((decoding v).set 9 (put r))

theorem malformed (v : Val) :
    returns (rejected 0) (decoded v (.adtVal 0 (.tuple []))) := by
  exact ⟨8,rfl⟩

abbrev tag (n : Nat) := Val.enumVal
  { id := 3900683333, discrWidth := .isize, discrSigned := true,
    tagRepr := .scalar .i8 false, discriminants := [0,1,2] } n
abbrev classified (f : Fields) (n : Nat) := state 5 0
  ((locals f).take 12 ++ [put .unit,put (tag n),empty,empty,dead,dead,dead,empty,empty,empty,
    empty,empty,empty,dead,dead,dead,dead,dead,dead,dead,dead,dead,dead,dead,dead,dead,dead])

theorem diagnostic (f : Fields) (n : Nat) (h : n = 1 ∨ n = 2) :
    returns (rejected n) (classified f n) := by
  rcases h with rfl | rfl <;> exact ⟨21,rfl⟩

#print axioms decoderEntry
#print axioms malformed
#print axioms diagnostic
end
end Occura.Parser
