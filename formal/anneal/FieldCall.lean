import FieldEntry

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Field
noncomputable section
variable [mode : Mode]
set_option maxRecDepth 16384
set_option maxHeartbeats 1200000

inductive Site where
  | century | year | month | day | hour | minute | second

structure Edge where
  block : Nat
  index : Nat
  dst : Nat
  next : Nat

/-- Caller coordinates in the captured local_fields body. The call and
    return lemmas check these coordinates against the MIR. -/
def edge : Site → Edge
  | .century => ⟨2,38,22,3⟩
  | .year => ⟨9,10,34,10⟩
  | .month => ⟨15,15,47,16⟩
  | .day => ⟨18,11,57,21⟩
  | .hour => ⟨23,11,67,26⟩
  | .minute => ⟨28,11,77,31⟩
  | .second => ⟨33,11,87,36⟩

abbrev bb (s : Site) := body.basicBlocks.get ⟨(edge s).block, by cases s <;> decide⟩
abbrev dst (s : Site) : Place := ⟨(edge s).dst,[]⟩
abbrev args (s : Site) : List Operand :=
  [.move ⟨(edge s).dst+1,[]⟩,.move ⟨(edge s).dst+2,[]⟩]
abbrev frame (s : Site) (ls : List LocalSlot) : FrameState :=
  ParserFrame.frame ctx (edge s).block (edge s).index ls
abbrev context (s : Site) (ls : List LocalSlot) : Decimal.Context :=
  ⟨ctx.root,some (dst s),some (edge s).next,frame s ls :: ctx.callers⟩
abbrev opt := MirTy.option Decimal.ty
abbrev before (s : Site) (ls : List LocalSlot) :=
  ParserFrame.state ctx (edge s).block (edge s).index ls
abbrev after (s : Site) (ls : List LocalSlot) := ParserFrame.state ctx (edge s).next 0 ls

theorem enter (s : Site) (a b : Fin 256) (ls mid : List LocalSlot)
    (read : evalArgOperandsV2 body.locals ls entryMemory (args s) =
      .ok ([(Decimal.ty,octet a),(Decimal.ty,octet b)],mid,entryMemory))
    (live : Trusted.MirSemantics.getElem? mid (edge s).dst = some Decimal.empty)
    (direct : callInPlaceArgsV2 ls (args s) = false)
    (localDst : localIsIndirectV2 ls (edge s).dst = false) :
    RunsToV2 prog (before s ls)
      (Decimal.state (context s mid) 0 0 (Decimal.initial a.val b.val)) := by
  have hc : checkArgsMatchV2 [octet a,octet b] [Decimal.ty,Decimal.ty] = true :=
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,Decimal.valid _ a.isLt,
      checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,Decimal.valid _ b.isLt,rfl⟩⟩
  refine .step ?_ (.refl _)
  refine evalStepV2_call_ok_imm (body := body) (calleeBody := Decimal.body)
    (bb := bb s) (frame := frame s ls) (callee := 5) (args := args s)
    (dst := dst s) (t := (edge s).next) (dstTy := opt) (retTy := opt)
    (typedArgs := [(Decimal.ty,octet a),(Decimal.ty,octet b)]) (vals := [octet a,octet b])
    (locals1 := mid) (calleeLocals := Decimal.initial a.val b.val)
    (mem1 := entryMemory) (v := none) (u := .continue_)
    (by cases mode <;> rfl) ?_ ?_ ?_ ?_ ?_ rfl rfl rfl rfl read rfl rfl hc rfl rfl rfl rfl ?_ live direct localDst
  all_goals cases mode <;> cases s <;> rfl

abbrev returning (s : Site) (a b : Fin 256) : FrameState :=
  ⟨5,10,1,(Decimal.slots a b).set 0 (Decimal.put (Decimal.result a b)),
    none,some (dst s),some (edge s).next⟩

theorem resume (s : Site) (a b : Fin 256) (mid final : List LocalSlot)
    (write : writePlaceV2 body.locals mid entryMemory (dst s) opt (Decimal.result a b) =
      .ok (final,entryMemory)) :
    RunsToV2 prog (Decimal.doneState (context s mid) a b (Decimal.result a b)) (after s final) := by
  refine .step ?_ (.refl _)
  refine evalStepV2_return_call_ok (body := Decimal.body) (callerBody := body)
    (bb := Decimal.body.basicBlocks.get ⟨10,by decide⟩) (callerBb := bb s)
    (f := returning s a b) (caller := frame s mid) (rest := ctx.callers)
    (m1 := entryMemory) (retTy := opt) (dstTy := opt) (retVal := Decimal.result a b)
    (dst := dst s) (t := (edge s).next) (c := 5) (as := args s) (d := dst s)
    (tt := some (edge s).next) (uu := .continue_)
    rfl rfl rfl rfl rfl rfl rfl rfl rfl ?_ ?_ rfl rfl (by cases mode <;> rfl) ?_ ?_ ?_ ?_ rfl write
  · unfold Decimal.result; split <;> rfl
  · unfold Decimal.result; split <;> rfl
  all_goals cases mode <;> cases s <;> rfl

/-- Execute one complete call, given the caller's operand moves and
    destination layout. The byte values are arbitrary at every site. -/
theorem invoke (s : Site) (a b : Fin 256) (ls mid final : List LocalSlot)
    (read : evalArgOperandsV2 body.locals ls entryMemory (args s) =
      .ok ([(Decimal.ty,octet a),(Decimal.ty,octet b)],mid,entryMemory))
    (live : Trusted.MirSemantics.getElem? mid (edge s).dst = some Decimal.empty)
    (direct : callInPlaceArgsV2 ls (args s) = false)
    (localDst : localIsIndirectV2 ls (edge s).dst = false)
    (write : writePlaceV2 body.locals mid entryMemory (dst s) opt (Decimal.result a b) =
      .ok (final,entryMemory)) :
    RunsToV2 prog (before s ls) (after s final) := by
  apply runsToV2_trans (enter s a b ls mid read live direct localDst)
  apply runsToV2_trans (Decimal.evaluate (context s mid) a b a.isLt b.isLt)
  exact resume s a b mid final write

abbrev layout (s : Site) (pre : Fin (edge s).dst → LocalSlot) (post : List LocalSlot)
    (dest left right : LocalSlot) :=
  List.ofFn pre ++ dest :: left :: right :: post

/-- No evaluation hypotheses. All seven sites use three consecutive slots.
    The call consumes both arguments, initializes the destination, and
    preserves every other local. -/
theorem pairCall (s : Site) (a b : Fin 256) (pre : Fin (edge s).dst → LocalSlot)
    (post : List LocalSlot) :
    RunsToV2 prog
      (before s (layout s pre post Decimal.empty (Decimal.slot a) (Decimal.slot b)))
      (after s (layout s pre post (Decimal.put (Decimal.result a b)) Decimal.empty Decimal.empty)) := by
  let mid := layout s pre post Decimal.empty Decimal.empty Decimal.empty
  refine invoke s a b _ mid _ ?_ ?_ ?_ ?_ ?_
  · cases s <;> rfl
  · cases s <;> rfl
  · cases s <;> rfl
  · cases s <;> rfl
  · refine writePlaceDestV2_immediate_ok (oldOpt := none) ?_ ?_ ?_
    · unfold Decimal.result
      split
      · rename_i h
        have bound := (BasicUTC.decimal _ _ h.1 h.2).1
        exact Decimal.valid _ (by omega)
      · rfl
    · cases s <;> rfl
    · cases s <;> rfl

#print axioms pairCall
end
end Occura.Field
