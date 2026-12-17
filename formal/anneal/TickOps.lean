import ParserFrame
import Clock
import Wide

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Tick
noncomputable section
open ParserFrame (put empty dead assign advance)
open Wide (val fits)
set_option maxRecDepth 8192
set_option maxHeartbeats 600000

abbrev ty := MirTy.int .i64 true
abbrev pair := MirTy.tuple [ty,.bool]
abbrev body := Captured.body_9
abbrev context (caller : Option FrameState) : ParserFrame.Context :=
  match caller with
  | none => ⟨9,9,none,none,[]⟩
  | some f => ⟨8,9,some ⟨25,[]⟩,some 12,[f]⟩
abbrev prog := entryProgForBody Captured.program 9
abbrev state (c : Option FrameState) := ParserFrame.state (context c)
abbrev To (c : Option FrameState) := ParserFrame.To (context c)
abbrev slot (x : Int) := put (val x)
abbrev result (x : Int) := Val.tuple [val x,.bool false]
abbrev partialValue (x : Int) := LocalSlot.partialTuple [some (val x),none]
abbrev copy (i : Nat) := Operand.copy ⟨i,[]⟩
abbrev lit (n : Nat) := Operand.constant ⟨ty,.scalar (BitVec.ofNat 128 n)⟩
theorem valid (x : Int) : checkValV2 (val x) ty = true :=
  checkValV2_int_iff.mpr ⟨_,rfl,truncateBits_idem _ _⟩

theorem validPair (x : Int) : checkValV2 (result x) pair = true := by
  change checkValV2 (val x) ty && true = true
  rw [valid]
  rfl

structure Input where
  jan : Int
  prior : Int
  day : Int
  h : Int
  m : Int
  s : Int

abbrev days (x : Input) := x.jan + x.prior + x.day - 1
abbrev tick (x : Input) := Clock.tick (days x) x.h x.m x.s
abbrev args (x : Input) := [val x.jan,val x.prior,val x.day,val x.h,val x.m,val x.s]
abbrev query (x : Input) : Query := {args := args x}
abbrev inputs (x : Input) := [empty,slot x.jan,slot x.prior,slot x.day,slot x.h,slot x.m,slot x.s]
abbrev tail (x : Input) := (initLocalsLoop body (args x) 0 body.locals).drop 16
abbrev initial (x : Input) := inputs x ++
  [dead,dead,dead,dead,dead,empty,dead,empty,empty] ++ tail x

theorem entry (x : Input) :
    initStateV2 prog (query x) = .ok (state none 0 0 (initial x)) := by
  have hc : checkArgsMatchV2 (args x) [ty,ty,ty,ty,ty,ty] = true := by
    iterate 6 refine checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,valid _,?_⟩
    rfl
  exact initStateV2_ok_of (p := prog) (q := query x)
    (body := body) rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl hc rfl rfl

/-- A checked operation, the captured overflow assertion, and the move
    of the value component into its destination in the successor block. -/
theorem operation {ctx : Option FrameState} {b i temp dst : Nat} {ls final : List LocalSlot} {out : State}
    {x y z : Int} (a c : Operand) (op : BinOp)
    (kind : (op = .addWithOverflow ∧ z = x + y) ∨
      (op = .subWithOverflow ∧ z = x - y) ∨ (op = .mulWithOverflow ∧ z = x * y))
    (hx : fits x) (hy : fits y) (hz : fits z)
    (left : evalPrimitiveOperandV2 body.locals ls entryMemory a = .ok (val x,ls,entryMemory))
    (right : evalPrimitiveOperandV2 body.locals ls entryMemory c = .ok (val y,ls,entryMemory))
    (lookup : (Trusted.MirSemantics.getElem? body.basicBlocks b).bind
      (fun bb => Trusted.MirSemantics.getElem? bb.statements i) =
        some (.assign ⟨temp,[]⟩ (.binaryOp op a c)))
    (typeOk : placeStaticTyV2 body.locals ⟨temp,[]⟩ = some pair)
    (live : Trusted.MirSemantics.getElem? ls temp = some empty)
    (write : setElem? ls temp (put (result z)) = some (ls.set temp (put (result z))))
    (haz : checkAssignCopyHazardV2 body.locals ls entryMemory
       (.local temp) pair (.binaryOp op a c) = .ok ())
    (assertion : ParserFrame.walk (context ctx) 1 (state ctx b (i+1) (ls.set temp (put (result z)))) =
      some (state ctx (b+1) 0 (ls.set temp (partialValue z))))
    (move : (Trusted.MirSemantics.getElem? body.basicBlocks (b+1)).bind
      (fun bb => Trusted.MirSemantics.getElem? bb.statements 0) =
        some (.assign ⟨dst,[]⟩ (.use (.move ⟨temp,[.field 0 ty]⟩))))
    (target : placeStaticTyV2 body.locals ⟨dst,[]⟩ = some ty)
    (read : evalRvalueV2 body.locals (ls.set temp (partialValue z)) entryMemory ty
      (.use (.move ⟨temp,[.field 0 ty]⟩)) [] = .ok (val z,ls,entryMemory))
    (live2 : Trusted.MirSemantics.getElem? ls dst = some empty)
    (save : setElem? ls dst (slot z) = some final)
    (haz2 : checkAssignCopyHazardV2 body.locals (ls.set temp (partialValue z)) entryMemory
      (.local dst) ty (.use (.move ⟨temp,[.field 0 ty]⟩)) = .ok ())
    (next : To ctx (state ctx (b+1) 1 final) out) : To ctx (state ctx b i ls) out := by
  refine assign (body := body) (old := none) (by cases ctx <;> rfl) _ _ (validPair z) lookup typeOk ?_ live write haz ?_
  · have eq := Wide.checked _ _ _ hx hy hz op kind
    rcases kind with ⟨rfl,_⟩ | ⟨rfl,_⟩ | ⟨rfl,_⟩ <;>
      delta evalRvalueV2 <;> dsimp only <;> rw [left] <;> dsimp only <;>
      rw [right] <;> dsimp only <;> rw [eq]
  refine advance 1 _ assertion ?_
  exact assign (body := body) (old := none) (by cases ctx <;> rfl) _ _ (valid _) move target read live2 save haz2 next

end
end Occura.Tick
