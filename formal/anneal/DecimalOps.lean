import Captured
import ByteOps

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Decimal
noncomputable section
set_option maxRecDepth 8192

abbrev body := Captured.body_5
abbrev prog := entryProgForBody Captured.program 5
/-- Preserve the caller stack and the return edge throughout decimal evaluation. -/
structure Context where
  root : Nat
  dest : Option Place
  target : Option BasicBlockId
  callers : List FrameState

abbrev standalone : Context := ⟨5,none,none,[]⟩
abbrev state (c : Context) (b i : Nat) (ls : List LocalSlot) :=
  stackStateV2 (⟨5,b,i,ls,none,c.dest,c.target⟩ :: c.callers) ⟨[]⟩ entryMemory
abbrev To (c : Context) := RunsToV2 (entryProgForBody Captured.program c.root)

def walk (c : Context) : Nat → State → Option State
  | 0, s => some s
  | n+1, s => match evalStepV2 (entryProgForBody Captured.program c.root) s with
    | .step t => walk c n t
    | _ => none

theorem advance {c : Context} {s u : State} (n : Nat) (t : State)
    (steps : walk c n s = some t) (next : To c t u) : To c s u := by
  induction n generalizing s with
  | zero => simp [walk] at steps; exact steps.symm ▸ next
  | succ n ih =>
    rw [walk] at steps
    cases h : evalStepV2 (entryProgForBody Captured.program c.root) s <;> rw [h] at steps
    · exact .step h (ih steps)
    all_goals contradiction

theorem assign {c : Context} {old : Option Val} {ty : MirTy} {b i dst : Nat} {ls mid final : List LocalSlot}
    {u : State}
    (rv : Rvalue) (x : Val) (valid : checkValV2 x ty = true)
    (lookup : (Trusted.MirSemantics.getElem? body.basicBlocks b).bind
      (fun bb => Trusted.MirSemantics.getElem? bb.statements i) = some (.assign ⟨dst,[]⟩ rv))
    (typeOk : placeStaticTyV2 body.locals ⟨dst,[]⟩ = some ty)
    (rhs : evalRvalueV2 body.locals ls entryMemory ty rv [] =
       .ok (x, mid, entryMemory))
    (live : Trusted.MirSemantics.getElem? mid dst = some (.immediate old))
    (write : setElem? mid dst (put x) = some final)
    (haz : checkAssignCopyHazardV2 body.locals ls entryMemory
       (.local dst) ty rv = .ok ())
    (later : To c (state c b (i+1) final) u) : To c (state c b i ls) u := by
  cases he : Trusted.MirSemantics.getElem? body.basicBlocks b with
  | none => simp [he] at lookup
  | some bb =>
    simp only [he, Option.bind_some] at lookup
    exact .step (evalStepV2_assign_local_callers (f := ⟨5,b,i,ls,none,c.dest,c.target⟩)
      (body := body) (l1 := mid) (l2 := final) (v := x)
      (m1 := entryMemory) (m2 := entryMemory) rfl he lookup typeOk rhs
      (writePlaceDestV2_immediate_ok valid live write) haz) later

theorem binary {ls : List LocalSlot} {a b : Operand} {dst : MirTy}
    {op : BinOp} {x y : Nat} {v : Val}
    (kind : op = .mulWithOverflow ∨ op = .addWithOverflow ∨
      op = .subWithOverflow ∨ op = .le)
    (eq : evalBinOp op (byte x) (byte y) = .ok v)
    (left : evalPrimitiveOperandV2 body.locals ls entryMemory a =
      .ok (byte x,ls,entryMemory))
    (right : evalPrimitiveOperandV2 body.locals ls entryMemory b =
      .ok (byte y,ls,entryMemory)) :
    evalRvalueV2 body.locals ls entryMemory dst (.binaryOp op a b) =
      .ok (v,ls,entryMemory) := by
  rcases kind with rfl | rfl | rfl | rfl <;>
    delta evalRvalueV2 <;> dsimp only <;> rw [left] <;>
    dsimp only <;> rw [right] <;> dsimp only <;> rw [eq]

end
end Occura.Decimal
