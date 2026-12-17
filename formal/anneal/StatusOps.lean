import ParserFrame
import DecimalOps
import Scalar
import DateTime

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Status
noncomputable section
open Decimal (byte slot ty lit)
open ParserFrame (put empty dead advance assign)
set_option maxRecDepth 8192
set_option maxHeartbeats 500000

abbrev body := Captured.body_7
abbrev context (caller : Option FrameState) : ParserFrame.Context :=
  match caller with
  | none => ⟨7,7,none,none,[]⟩
  | some f => ⟨8,7,some ⟨13,[]⟩,some 5,[f]⟩
abbrev prog := entryProgForBody Captured.program 7
abbrev signed := MirTy.int .i32 true
abbrev zero := Operand.constant ⟨signed,.scalar (BitVec.ofNat 128 0)⟩
abbrev tag (v : Nat) := Val.enumVal
  { id := 3900683333, discrWidth := .isize, discrSigned := true,
    tagRepr := .scalar .i8 false, discriminants := [0,1,2] } v

structure Input where
  y : Int
  date : Bool
  h : Fin 256
  m : Fin 256
  s : Fin 256

abbrev args (x : Input) := [Mir.val x.y,Val.bool x.date,byte x.h,byte x.m,byte x.s]
abbrev query (x : Input) : Query := {args := args x}
abbrev base (x : Input) := initLocalsLoop body (args x) 0 body.locals
abbrev atPc (c : Option FrameState) := ParserFrame.state (context c)

theorem signedOk (y : Int) : checkValV2 (Mir.val y) signed = true :=
  checkValV2_int_iff.mpr ⟨_,rfl,truncateBits_idem _ _⟩

theorem entry (x : Input) :
    initStateV2 prog (query x) = .ok (atPc none 0 0 (base x)) := by
  have hc : checkArgsMatchV2 (args x) [signed,.bool,ty,ty,ty] = true :=
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,signedOk _,
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,rfl,
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,Decimal.valid _ x.h.isLt,
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,Decimal.valid _ x.m.isLt,
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,Decimal.valid _ x.s.isLt,rfl⟩⟩⟩⟩⟩
  exact initStateV2_ok_of (p := prog) (q := query x)
    (body := body) rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl hc rfl rfl

theorem ge (x y : Nat) (hx : x < 256) (hy : y < 256) :
    evalBinOp .ge (byte x) (byte y) = .ok (.bool (decide (x ≥ y))) := by
  unfold byte
  delta evalBinOp
  dsimp only
  rw [ite_bool_false (by rfl), ite_bool_false (by rfl), Decimal.decode x hx, Decimal.decode y hy]
  simp

theorem leap (x : Fin 256) :
    evalBinOp .eq (byte x) (byte 60) = .ok (.bool (decide (x.val = 60))) := by
  unfold byte
  delta evalBinOp
  dsimp only
  rw [ite_bool_false (by rfl), ite_bool_false (by rfl), Decimal.decode x x.isLt,
    Decimal.decode 60 (by decide)]
  simp
  apply Bool.eq_iff_iff.mpr
  simp
  omega

theorem year (x : Int) (hx : Mir.fits x) :
    evalBinOp .eq (Mir.val x) (Mir.val 0) = .ok (.bool (decide (x = 0))) := by
  unfold Mir.val
  delta evalBinOp
  dsimp only
  rw [ite_bool_false (by rfl), ite_bool_false (by rfl), Mir.decode x hx,
    Mir.decode 0 (by decide)]
  simp
  apply Bool.eq_iff_iff.mpr
  simp

abbrev To (c : Option FrameState) := ParserFrame.To (context c)
abbrev place (i : Nat) := Operand.copy ⟨i,[]⟩

/-- Each guard copies an argument into a temporary, compares it to a
    constant and branches on the result. The move consumes the temporary. -/
theorem compareStep {ctx : Option FrameState} {b i src tmp flag : Nat} {ls : List LocalSlot} {out : State}
    {t : MirTy} {v rhs : Val} {op : BinOp} {literal : Operand} {test : Bool}
    (ok : checkValV2 v t = true)
    (operation : evalBinOp op v rhs = .ok (.bool test))
    (kind : op = .eq ∨ op = .ge)
    (stmt : (Trusted.MirSemantics.getElem? body.basicBlocks b).bind
      (fun bb => Trusted.MirSemantics.getElem? bb.statements i) =
      some (.assign ⟨tmp,[]⟩ (.use (place src))))
    (typeOk : placeStaticTyV2 body.locals ⟨tmp,[]⟩ = some t)
    (read : evalRvalueV2 body.locals ls entryMemory t (.use (place src)) [] =
      .ok (v,ls,entryMemory))
    (live : Trusted.MirSemantics.getElem? ls tmp = some empty)
    (save : setElem? ls tmp (put v) = some (ls.set tmp (put v)))
    (haz : checkAssignCopyHazardV2 body.locals ls entryMemory (.local tmp) t
      (.use (place src)) = .ok ())
    (stmt2 : (Trusted.MirSemantics.getElem? body.basicBlocks b).bind
      (fun bb => Trusted.MirSemantics.getElem? bb.statements (i+1)) =
      some (.assign ⟨flag,[]⟩ (.binaryOp op (.move ⟨tmp,[]⟩) literal)))
    (target : placeStaticTyV2 body.locals ⟨flag,[]⟩ = some .bool)
    (move : evalPrimitiveOperandV2 body.locals (ls.set tmp (put v)) entryMemory
      (.move ⟨tmp,[]⟩) = .ok (v,ls,entryMemory))
    (lit : evalPrimitiveOperandV2 body.locals ls entryMemory literal = .ok (rhs,ls,entryMemory))
    (live2 : Trusted.MirSemantics.getElem? ls flag = some empty)
    (save2 : setElem? ls flag (put (.bool test)) = some (ls.set flag (put (.bool test))))
    (haz2 : checkAssignCopyHazardV2 body.locals (ls.set tmp (put v)) entryMemory
      (.local flag) .bool (.binaryOp op (.move ⟨tmp,[]⟩) literal) = .ok ())
    (next : To ctx (atPc ctx b (i+2) (ls.set flag (put (.bool test)))) out) :
    To ctx (atPc ctx b i ls) out := by
  refine assign (body := body) (old := none) (by cases ctx <;> rfl) _ v ok stmt typeOk read live save haz ?_
  refine assign (body := body) (old := none) (by cases ctx <;> rfl) _ (.bool test) rfl stmt2 target ?_ live2 save2 haz2 next
  rcases kind with rfl | rfl <;>
    delta evalRvalueV2 <;> dsimp only <;> rw [move] <;>
    dsimp only <;> rw [lit] <;> dsimp only <;> rw [operation]

end
end Occura.Status
