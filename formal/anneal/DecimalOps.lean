import Captured
import BasicUTC
import Anneal.MirWp.V2StepShield

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Decimal
noncomputable section
set_option maxRecDepth 8192

abbrev body := Captured.body_5
abbrev prog := entryProgForBody Captured.program 5
abbrev ty := MirTy.int .i8 false
abbrev byte (x : Nat) := Val.scalar ⟨.i8,false,BitVec.ofNat 128 x⟩
abbrev lit (x : Nat) := Operand.constant ⟨ty,.scalar (BitVec.ofNat 128 x)⟩
abbrev put (x : Val) := LocalSlot.immediate (some x)
abbrev slot (x : Nat) := put (byte x)
abbrev empty := LocalSlot.immediate none
abbrev dead := LocalSlot.dead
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

theorem valid (x : Nat) (h : x < 256) : checkValV2 (byte x) ty = true := by
  refine checkValV2_int_iff.mpr ⟨_,rfl,truncateBits_of_toNat_lt ?_⟩
  rw [BitVec.toNat_ofNat]
  change x % 2^128 < 256
  omega

theorem decode (x : Nat) (h : x < 256) :
    decodeScalar ⟨.i8,false,BitVec.ofNat 128 x⟩ = x := by
  rw [decodeScalar_unsigned, BitVec.toNat_ofNat]
  change (((x % 2^128) % 256 : Nat) : Int) = x
  omega

theorem le (x y : Nat) (hx : x < 256) (hy : y < 256) :
    evalBinOp .le (byte x) (byte y) = .ok (.bool (decide (x ≤ y))) := by
  unfold byte
  delta evalBinOp
  dsimp only
  rw [ite_bool_false (by rfl), ite_bool_false (by rfl), decode x hx, decode y hy]
  simp

abbrev checked (x : Nat) := Val.tuple [byte x,.bool false]
theorem arithmetic (op : BinOp) (x y z : Nat) (hx : x < 256) (hy : y < 256) (hz : z < 256)
    (h : (op = .subWithOverflow ∧ (x : Int) - y = z) ∨
      (op = .mulWithOverflow ∧ (x : Int) * y = z) ∨
      (op = .addWithOverflow ∧ (x : Int) + y = z)) :
    evalBinOp op (byte x) (byte y) = .ok (checked z) := by
  have flag := unsigned_overflow_flag_eq .i8 (z : Int)
  have bound : ¬ ((z : Int) < 0 ∨ (z : Int) ≥ Int.ofNat (intWidthModulus .i8)) := by
    change ¬ ((z : Int) < 0 ∨ (z : Int) ≥ 256)
    omega
  rw [decide_eq_false bound] at flag
  have enc : truncateBits .i8 (bvOfInt 128 (z : Int)) = BitVec.ofNat 128 z := by
    apply BitVec.eq_of_toNat_eq
    change (truncateBits .i8 (bvOfInt 128 (Int.ofNat z))).toNat = _
    rw [truncateBits_bvOfInt_ofNat_toNat, BitVec.toNat_ofNat]
    change z % 256 = z % 2^128
    omega
  unfold byte
  rcases h with ⟨rfl,eq⟩ | ⟨rfl,eq⟩ | ⟨rfl,eq⟩ <;>
    delta evalBinOp <;> dsimp only <;>
    rw [ite_bool_false (by rfl), ite_bool_false (by rfl), decode x hx, decode y hy] <;>
    delta evalArithOp <;> dsimp only <;>
    simp only [Bool.false_and, Bool.false_eq_true, ↓reduceIte, truncateScalar_unsigned_eq,
      BinOp.isUnchecked, BinOp.isOverflowing, Bool.and_false, eq, flag] <;> rw [enc] <;> rfl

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
