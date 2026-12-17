import Captured
import Wide

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp Anneal.Framework.StepWp
namespace Occura.FloorSeek
noncomputable section
open Wide (val fits)
set_option maxRecDepth 16384
set_option maxHeartbeats 1500000

abbrev ty := MirTy.int .i64 true
abbrev lit (n : Nat) := Operand.constant ⟨ty,.scalar (BitVec.ofNat 128 n)⟩
abbrev read (i : Nat) := Operand.copy ⟨i,[]⟩
abbrev take (i : Nat) := Operand.move ⟨i,[]⟩
abbrev field (i : Nat) (t : MirTy) := Operand.copy ⟨1,[.deref,.field i t]⟩
abbrev set (i : Nat) (v : Rvalue) := StatementKind.assign ⟨i,[]⟩ v
abbrev block (i : Nat) := Captured.body_0.basicBlocks[i]?

/-- Pin the entire fixed path. Block 1 starts the omitted month path. -/
def fixedPath : Prop :=
    Captured.body_0.isExternal = false ∧
    block 0 = some ⟨[.storageLive 3,.storageLive 4,set 4 (.use (field 3 .bool))],
      .switchInt (take 4) ⟨[(0,7)],1⟩,false⟩ ∧
    block 7 = some ⟨[set 3 (.use (read 2))],.goto 8,false⟩ ∧
    block 8 = some ⟨[.storageDead 4,.storageLive 14,.storageLive 15,.storageLive 16,
      set 16 (.use (read 3)),.storageLive 17,set 17 (.use (field 0 ty)),
      set 18 (.binaryOp .subWithOverflow (read 16) (read 17))],
      .assert (.move ⟨18,[.field 1 .bool]⟩) false (.overflow .sub) 9 .continue_,false⟩ ∧
    block 9 = some ⟨[set 15 (.use (.move ⟨18,[.field 0 ty]⟩)),.storageDead 17,.storageDead 16],
      .coreCall (.cmpMax .i64 true) [take 15,lit 0] ⟨14,[]⟩ (some 10) .continue_,false⟩ ∧
    block 10 = some ⟨[.storageDead 15,.storageLive 19,set 19 (.use (field 1 ty)),
      set 20 (.binaryOp .eq (read 19) (lit 0))],
      .assert (take 20) false .divByZero 11 .continue_,false⟩ ∧
    block 11 = some ⟨[set 21 (.binaryOp .eq (read 19) (lit 18446744073709551615)),
      set 22 (.binaryOp .eq (read 14) (lit 9223372036854775808)),
      set 23 (.binaryOp .bitAnd (take 21) (take 22))],
      .assert (take 23) false (.overflow .div) 12 .continue_,false⟩ ∧
    block 12 = some ⟨[set 0 (.binaryOp .div (take 14) (take 19)),.storageDead 19,
      .storageDead 14,.storageDead 3],.return_,false⟩

theorem path : fixedPath := by
  exact ⟨rfl,rfl,rfl,rfl,rfl,rfl,rfl,rfl⟩

theorem maximum (m : MemoryState) (x : Int) (hx : fits x) :
    execCoreContractOpInfallible m (.cmpMax .i64 true) [(ty,val x),(ty,val 0)] ty =
      .ok (val (max 0 x),m) := by
  unfold val
  delta execCoreContractOpInfallible
  dsimp only
  rw [ite_bool_false (by rfl),Wide.decode 0 (by decide),Wide.decode x hx]
  by_cases pos : 0 < x
  · rw [show max 0 x = x by omega]; simp [pos]
  · rw [show max 0 x = 0 by omega]; simp [pos]

theorem unequal (a b : Int) (ha : fits a) (hb : fits b) (ne : a ≠ b) :
    evalBinOp .eq (val a) (val b) = .ok (.bool false) := by
  unfold val
  delta evalBinOp
  dsimp only
  rw [ite_bool_false (by rfl),ite_bool_false (by rfl),Wide.decode _ ha,Wide.decode _ hb]
  simp [ne]

/-- Extract the actual operators from the capture. The scalar inputs
    stand for the loaded fields. Frame and reference semantics are separate. -/
def binary (bb i : Nat) (a b : Val) : Except FaultKind Val :=
  match block bb with
  | some code =>
    match code.statements[i]? with
    | some (.assign _ (.binaryOp op _ _)) => evalBinOp op a b
    | _ => .error .unsupported
  | _ => .error .unsupported

def clamp (m : MemoryState) (x : Val) : Except FaultKind (Val × MemoryState) :=
  match block 9 with
  | some ⟨_,.coreCall op _ _ _ _,_⟩ =>
    execCoreContractOpInfallible m op [(ty,x),(ty,val 0)] ty
  | _ => .error .unsupported

def compute (m : MemoryState) (base lower stride : Int) : Except FaultKind Val :=
  match binary 8 7 (val lower) (val base) with
  | .ok (.tuple [delta,.bool false]) =>
    match clamp m delta with
    | .ok (num,_) =>
      match binary 10 3 (val stride) (val 0) with
      | .ok (.bool false) =>
        match binary 11 0 (val stride) (val (-1)),binary 11 1 num (val (-9223372036854775808)) with
        | .ok a,.ok b =>
          match binary 11 2 a b with
          | .ok (.bool false) => binary 12 0 num (val stride)
          | _ => .error .unsupported
        | _,_ => .error .unsupported
      | _ => .error .unsupported
    | _ => .error .unsupported
  | _ => .error .unsupported

theorem subOp (x y : Val) : binary 8 7 x y = evalBinOp .subWithOverflow x y := rfl
theorem maxOp (m : MemoryState) (x : Val) :
    clamp m x = execCoreContractOpInfallible m (.cmpMax .i64 true) [(ty,x),(ty,val 0)] ty := rfl
theorem zeroOp (x y : Val) : binary 10 3 x y = evalBinOp .eq x y := rfl
theorem negOp (x y : Val) : binary 11 0 x y = evalBinOp .eq x y := rfl
theorem minOp (x y : Val) : binary 11 1 x y = evalBinOp .eq x y := rfl
theorem andOp : binary 11 2 (.bool false) (.bool false) = .ok (.bool false) := rfl
theorem divOp (x y : Val) : binary 12 0 x y = evalBinOp .div x y := rfl

theorem finish (m : MemoryState) (base lower stride n : Int)
    (sub : binary 8 7 (val lower) (val base) = .ok (.tuple [val (lower-base),.bool false]))
    (mx : clamp m (val (lower-base)) = .ok (val n,m))
    (nz : binary 10 3 (val stride) (val 0) = .ok (.bool false))
    (nm : binary 11 0 (val stride) (val (-1)) = .ok (.bool false))
    (low : binary 11 1 (val n) (val (-9223372036854775808)) = .ok (.bool false))
    (div : binary 12 0 (val n) (val stride) = .ok (val (n/stride))) :
    compute m base lower stride = .ok (val (n/stride)) := by
  unfold compute
  rw [sub]
  simp only [mx,nz,nm,low,andOp]
  exact div

theorem quotient (m : MemoryState) (base lower stride : Int)
    (hb : -518400 ≤ base ∧ base < 315537897600)
    (hl : -86400 ≤ lower ∧ lower ≤ 315537984000)
    (hd : 0 < stride ∧ stride ≤ 604800*2147483647) :
    compute m base lower stride = .ok (val (max 0 (lower-base) / stride)) := by
  let n := max 0 (lower-base)
  have hs : fits stride := by unfold fits; omega
  have hx : fits (lower-base) := by unfold fits; omega
  have hn : fits n := by unfold fits n; omega
  have sub : binary 8 7 (val lower) (val base) =
      .ok (.tuple [val (lower-base),.bool false]) :=
    (subOp _ _).trans <| Wide.checked _ _ _ (by unfold fits; omega) (by unfold fits; omega) hx
      .subWithOverflow (.inr (.inl ⟨rfl,rfl⟩))
  have mx : clamp m (val (lower-base)) = .ok (val n,m) := (maxOp _ _).trans (maximum m _ hx)
  have nz : binary 10 3 (val stride) (val 0) = .ok (.bool false) :=
    (zeroOp _ _).trans <| unequal _ _ hs (by decide) (by omega)
  have nm : binary 11 0 (val stride) (val (-1)) = .ok (.bool false) :=
    (negOp _ _).trans <| unequal _ _ hs (by decide) (by omega)
  have low : binary 11 1 (val n) (val (-9223372036854775808)) = .ok (.bool false) :=
    (minOp _ _).trans <| unequal _ _ hn (by decide) (by unfold n; omega)
  have div : binary 12 0 (val n) (val stride) = .ok (val (n.tdiv stride)) :=
    (divOp _ _).trans <| Wide.divide _ _ hn hd.1 hs.2
  rw [Int.tdiv_eq_ediv_of_nonneg (show 0 ≤ n by unfold n; omega)] at div
  exact finish m base lower stride n sub mx nz nm low div

/-- Every skipped period ends at or before the lower search key.
    This concerns scalar evaluation of the pinned path only. -/
theorem safe_skip (m : MemoryState) (base lower stride width : Int)
    (hb : -518400 ≤ base ∧ base < 315537897600)
    (hl : -86400 ≤ lower ∧ lower ≤ 315537984000)
    (hd : 0 < stride ∧ stride ≤ 604800*2147483647) (hw : 0 < width ∧ width ≤ stride) :
    fixedPath ∧ ∃ k, compute m base lower stride = .ok (val k) ∧
      0 ≤ k ∧ base + (k+1)*stride > lower ∧
      ∀ i : Int, 0 ≤ i → i < k → base + i*stride + width ≤ lower := by
  let k := max 0 (lower-base) / stride
  refine ⟨path,k,quotient m _ _ _ hb hl hd,Int.ediv_nonneg (by omega) (Int.le_of_lt hd.1),?_,?_⟩
  · have h := mt (Int.le_ediv_iff_mul_le hd.1).mpr
      (show ¬ k+1 ≤ max 0 (lower-base) / stride by unfold k; omega)
    omega
  · intro i hi lt
    have h := (Int.le_ediv_iff_mul_le hd.1).mp (show i+1 ≤ k by omega)
    rw [Int.add_mul,Int.one_mul] at h
    have := Int.mul_nonneg hi (Int.le_of_lt hd.1)
    omega

end
end Occura.FloorSeek
#print axioms Occura.FloorSeek.safe_skip
