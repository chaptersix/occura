import CivilCompare

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp Anneal.Framework.StepWp
namespace Occura.Mir
noncomputable section
theorem divide (x d : Int) (hx : fits x) (hd : 0 < d) (small : d ≤ 400) :
    evalBinOp .div (val x) (val d) = .ok (val (x.tdiv d)) := by
  unfold val scalar
  delta evalBinOp
  dsimp only
  rw [ite_bool_false (show BinOp.isShift .div = false from rfl), ite_bool_false (by rfl)]
  have h1 := decode x hx
  have h2 := decode d (by unfold fits; omega)
  unfold scalar at h1 h2
  rw [h1,h2]
  have h : intTdiv x d = x.tdiv d := by cases x <;> cases d <;> rfl
  have nz : (d == 0) = false := by simp; omega
  have nn : (d == -1) = false := by simp; omega
  delta evalArithOp
  dsimp only
  simp only [nz, nn, Bool.and_false, Bool.true_and, Bool.false_eq_true,
    ↓reduceIte, h, truncateScalar_signed_eq, BinOp.isUnchecked, BinOp.isOverflowing]


theorem checked (x y z : Int) (hx : fits x) (hy : fits y) (hz : fits z)
    (op : BinOp) (h : (op = .addWithOverflow ∧ z = x + y) ∨
      (op = .subWithOverflow ∧ z = x - y)) :
    evalBinOp op (val x) (val y) = .ok (.tuple [val z, .bool false]) := by
  have flag := signed_overflow_flag_eq .i32 z
  have bound : ¬ (z < -Int.ofNat (intWidthHalfModulus .i32) ∨ z ≥ Int.ofNat (intWidthHalfModulus .i32)) := by
    change ¬ (z < -2147483648 ∨ z ≥ 2147483648)
    unfold fits at hz
    omega
  rw [decide_eq_false bound] at flag
  have h1 := decode x hx
  have h2 := decode y hy
  unfold val scalar
  unfold scalar at h1 h2
  rcases h with ⟨rfl,rfl⟩ | ⟨rfl,rfl⟩ <;>
    delta evalBinOp <;> dsimp only <;>
    rw [ite_bool_false (by rfl), ite_bool_false (by rfl), h1, h2] <;>
    delta evalArithOp <;> dsimp only <;>
    simp only [Bool.false_and, Bool.false_eq_true, ↓reduceIte, truncateScalar_signed_eq,
      BinOp.isUnchecked, BinOp.isOverflowing, Bool.and_false, flag]

end
end Occura.Mir

namespace Occura.Conversion
open Occura.Mir
noncomputable section
set_option maxRecDepth 16384
set_option maxHeartbeats 300000

abbrev i32 := MirTy.int .i32 true
abbrev pair := MirTy.tuple [i32,.bool]
abbrev result (x : Int) := Val.tuple [val x,.bool false]
abbrev moved (x : Int) := LocalSlot.partialTuple [some (val x),none]
abbrev field (n : Nat) := Rvalue.use (.move ⟨n,[.field 0 i32]⟩)
abbrev literal (n : Nat) := Operand.constant ⟨i32,.scalar (BitVec.ofNat 128 n)⟩
theorem validPair (x : Int) : checkValV2 (result x) pair = true := by
  change checkValV2 (val x) i32 && true = true
  rw [validYear]
  rfl

theorem binary {ls mid : List LocalSlot} {a b : Operand} {ty : MirTy}
    {op : BinOp} {x y : Int} {v : Val}
    (kind : op = .addWithOverflow ∨ op = .subWithOverflow ∨ op = .div ∨ op = .gt)
    (eq : evalBinOp op (val x) (val y) = .ok v)
    (left : evalPrimitiveOperandV2 body.locals ls entryMemory a =
      .ok (val x,mid,entryMemory))
    (right : evalPrimitiveOperandV2 body.locals mid entryMemory b =
      .ok (val y,mid,entryMemory)) :
    evalRvalueV2 body.locals ls entryMemory ty (.binaryOp op a b) =
      .ok (v,mid,entryMemory) := by
  rcases kind with rfl | rfl | rfl | rfl <;>
    delta evalRvalueV2 <;> dsimp only <;> rw [left] <;>
    dsimp only <;> rw [right] <;> dsimp only <;> rw [eq]

theorem gtOne (x : Int) (hx : fits x) :
    evalBinOp .gt (val x) (val 1) = .ok (.bool (decide (x > 1))) := by
  unfold val
  delta evalBinOp
  dsimp only
  rw [ite_bool_false (by rfl), ite_bool_false (by rfl), decode x hx, decode 1 (by decide)]

end
end Occura.Conversion
