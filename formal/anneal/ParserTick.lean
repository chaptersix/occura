import TickUnit

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Parser
noncomputable section
open ParserFrame (put empty dead assign advance)
set_option maxRecDepth 16384
set_option maxHeartbeats 1000000

abbrev body := Captured.body_8
abbrev ctx : ParserFrame.Context := ⟨8,8,none,none,[]⟩
abbrev prog := ParserFrame.prog ctx
abbrev state := ParserFrame.state ctx
abbrev To := ParserFrame.To ctx
abbrev dst : Place := ⟨25,[]⟩
abbrev operands := [Operand.move ⟨26,[]⟩,.move ⟨28,[]⟩,.move ⟨31,[]⟩,
    .move ⟨33,[]⟩,.move ⟨35,[]⟩,.move ⟨37,[]⟩]
abbrev caller (ls : List LocalSlot) := ParserFrame.frame ctx 11 22 ls
abbrev bb := body.basicBlocks.get ⟨11,by decide⟩
abbrev Prefix := Fin 25 → LocalSlot
abbrev layout (pre : Prefix) (v a b c d e f : LocalSlot) :=
  List.ofFn pre ++ [v,a,dead,b,dead,dead,c,dead,d,dead,e,dead,f,dead]
abbrev moved (pre : Prefix) := layout pre empty empty empty empty empty empty empty
abbrev ready (pre : Prefix) (x : Tick.Input) :=
  layout pre empty (Tick.slot x.jan) (Tick.slot x.prior) (Tick.slot x.day)
    (Tick.slot x.h) (Tick.slot x.m) (Tick.slot x.s)
abbrev resumed (pre : Prefix) (t : Int) :=
  layout pre (Tick.slot t) empty empty empty empty empty empty
abbrev suspended (pre : Prefix) := some (caller (moved pre))
abbrev typed (x : Tick.Input) := (Tick.args x).map (fun v => (Tick.ty,v))

theorem enter (pre : Prefix) (x : Tick.Input) :
    To (state 11 22 (ready pre x)) (Tick.state (suspended pre) 0 0 (Tick.initial x)) := by
  have hc : checkArgsMatchV2 (Tick.args x) [Tick.ty,Tick.ty,Tick.ty,Tick.ty,Tick.ty,Tick.ty] = true := by
    iterate 6 refine checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,Tick.valid _,?_⟩
    rfl
  refine .step ?_ (.refl _)
  exact evalStepV2_call_ok_imm (body := body) (calleeBody := Tick.body)
    (bb := bb) (frame := caller (ready pre x)) (callee := 9) (args := operands)
    (dst := dst) (t := 12) (dstTy := Tick.ty) (retTy := Tick.ty)
    (typedArgs := typed x) (vals := Tick.args x)
    (locals1 := moved pre) (calleeLocals := Tick.initial x)
    (mem1 := entryMemory) (v := none) (u := .continue_)
    rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl hc rfl rfl rfl rfl rfl rfl rfl rfl

abbrev retiring (x : Tick.Input) := (((Tick.done x).set 29 dead).set 16 dead).set 7 dead
abbrev retiringFrame (pre : Prefix) (x : Tick.Input) :=
  ParserFrame.frame (Tick.context (suspended pre)) 9 4 (retiring x)

theorem resume (pre : Prefix) (x : Tick.Input) :
    To (Tick.state (suspended pre) 9 1 (Tick.done x)) (state 12 0 (resumed pre (Tick.tick x))) := by
  refine ParserFrame.advance (c := Tick.context (suspended pre)) 3
    (Tick.state (suspended pre) 9 4 (retiring x)) rfl ?_
  refine .step ?_ (.refl _)
  refine evalStepV2_return_call_ok (body := Tick.body) (callerBody := body)
    (bb := Tick.body.basicBlocks.get ⟨9,by decide⟩) (callerBb := bb)
    (f := retiringFrame pre x) (caller := caller (moved pre)) (rest := [])
    (m1 := entryMemory) (retTy := Tick.ty) (dstTy := Tick.ty) (retVal := Wide.val (Tick.tick x))
    (dst := dst) (t := 12) (c := 9) (as := operands) (d := dst)
    (tt := some 12) (uu := .continue_)
    rfl rfl rfl rfl rfl rfl rfl rfl rfl ?_ ?_ rfl rfl rfl rfl rfl rfl rfl rfl ?_
  · rfl
  · rfl
  · exact writePlaceV2_immediate_ok (oldOpt := none) (Tick.valid _) rfl rfl

theorem tickCall (pre : Prefix) (x : Tick.Input) (ok : Tick.bounds x) :
    To (state 11 22 (ready pre x)) (state 12 0 (resumed pre (Tick.tick x))) :=
  runsToV2_trans (enter pre x) (runsToV2_trans (Tick.ordinal (suspended pre) x ok)
    (runsToV2_trans (Tick.seconds (suspended pre) x ok) (resume pre x)))

#print axioms tickCall
end
end Occura.Parser
