import Wide
import January

open Trusted.MirAst Trusted.MirSemantics
namespace Occura.Wide
noncomputable section

def checkedResult (op : BinOp) (x y z : Int) :=
  evalBinOp op (val x) (val y) = .ok (.tuple [val z, .bool false])

/-- Arithmetic obligations for the January entry, assuming the branch has
    selected k and the correction. Control flow is a separate obligation. -/
theorem january (year : Int32) :
    let y := year.toInt
    let n := y - 1
    let k := if 0 < y then n else y
    let adjust := if 0 < y then 0 else 1
    let a := 365 * n
    let b := a + k.tdiv 4
    let c := b - k.tdiv 100
    let d := c + k.tdiv 400
    checkedResult .subWithOverflow y 1 n ∧
    checkedResult .mulWithOverflow 365 n a ∧
    evalBinOp .div (val k) (val 4) = .ok (val (k.tdiv 4)) ∧
    checkedResult .addWithOverflow a (k.tdiv 4) b ∧
    evalBinOp .div (val k) (val 100) = .ok (val (k.tdiv 100)) ∧
    checkedResult .subWithOverflow b (k.tdiv 100) c ∧
    evalBinOp .div (val k) (val 400) = .ok (val (k.tdiv 400)) ∧
    checkedResult .addWithOverflow c (k.tdiv 400) d ∧
    checkedResult .subWithOverflow d adjust (Series.jan y) := by
  have lo := year.le_toInt
  have hi := year.toInt_lt
  have quot (x : Int) (hx : x.natAbs ≤ 2147483648) (p : Int) : fits (x.tdiv p) := by
    have h := Nat.div_le_self x.natAbs p.natAbs
    change Nat.div x.natAbs p.natAbs ≤ x.natAbs at h
    rw [← Int.natAbs_tdiv] at h
    unfold fits
    omega
  dsimp only
  rw [← January.exact_index]
  obtain ⟨hn,hk,ha,hb,hc,hd,he⟩ := January.safe year
  have small : (if 0 < year.toInt then year.toInt - 1 else year.toInt).natAbs ≤ 2147483648 := by
    split <;> omega
  refine ⟨checked _ _ _ ?_ (by decide) hn _ (.inr (.inl ⟨rfl,rfl⟩)),
    checked _ _ _ (by decide) hn ha _ (.inr (.inr ⟨rfl,rfl⟩)),
    divide _ _ hk (by decide) (by decide),
    checked _ _ _ ha (quot _ small _) hb _ (.inl ⟨rfl,rfl⟩),
    divide _ _ hk (by decide) (by decide),
    checked _ _ _ hb (quot _ small _) hc _ (.inr (.inl ⟨rfl,rfl⟩)),
    divide _ _ hk (by decide) (by decide),
    checked _ _ _ hc (quot _ small _) hd _ (.inl ⟨rfl,rfl⟩),
    checked _ _ _ hd ?_ he _ (.inr (.inl ⟨rfl,rfl⟩))⟩
  · unfold fits
    omega
  · split <;> decide

end
#print axioms january
end Occura.Wide
