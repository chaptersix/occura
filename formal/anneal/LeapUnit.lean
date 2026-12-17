import Captured
import Anneal.MirWp.Execution
import Std
import Gregorian

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp Anneal.Framework.StepWp

namespace Occura.Mir
noncomputable section
set_option maxHeartbeats 500000
set_option maxRecDepth 8192

def scalar (x : Int) : ScalarVal := ⟨.i32, true, truncateBits .i32 (bvOfInt 128 x)⟩
def val (x : Int) := Val.scalar (scalar x)
abbrev fits (x : Int) := -2147483648 ≤ x ∧ x < 2147483648

/-- Anneal stores signed i32 arguments in the low bits of a 128-bit scalar. -/
theorem decode (x : Int) (hx : fits x) : decodeScalar (scalar x) = x := by
  unfold fits at hx
  unfold scalar
  cases x with
  | ofNat n =>
    change -2147483648 ≤ (n : Int) ∧ (n : Int) < 2147483648 at hx
    rw [decodeScalar_signed_of_lt_half, truncateBits_bvOfInt_ofNat_toNat]
    · change ((n % 4294967296 : Nat) : Int) = (n : Int)
      omega
    · rw [truncateBits_bvOfInt_ofNat_toNat]
      change n % 4294967296 < 2147483648
      omega
  | negSucc n =>
    rw [decodeScalar_signed_of_ge_half, truncateBits_bvOfInt_negSucc_toNat]
    · change Int.negSucc (4294967296 - (4294967296 - (n % 4294967296 + 1)) - 1) = _
      omega
    · rw [truncateBits_bvOfInt_negSucc_toNat]
      change 2147483648 ≤ 4294967296 - (n % 4294967296 + 1)
      omega
    · rw [truncateBits_bvOfInt_negSucc_toNat]
      change 4294967296 - (n % 4294967296 + 1) < 4294967296
      omega

/-- Discharge both MIR remainder fault conditions for all three divisors. -/
theorem rem (x d : Int) (hx : fits x) (hd : 0 < d) (small : d ≤ 400) :
    evalBinOp .rem (val x) (val d) = .ok (val (x.tmod d)) := by
  unfold val scalar
  delta evalBinOp
  dsimp only
  rw [ite_bool_false (show BinOp.isShift .rem = false from rfl), ite_bool_false (by rfl)]
  have h1 := decode x hx
  have h2 := decode d (by unfold fits; omega)
  unfold scalar at h1 h2
  rw [h1,h2]
  have h : intTmod x d = x.tmod d := by cases x <;> cases d <;> rfl
  have nz : (d == 0) = false := by simp; omega
  have nn : (d == -1) = false := by simp; omega
  delta evalArithOp
  dsimp only
  simp only [nz, nn, Bool.and_false, Bool.true_and, Bool.false_eq_true,
    ↓reduceIte, h, truncateScalar_signed_eq, BinOp.isUnchecked, BinOp.isOverflowing]


abbrev body := Captured.body_0
abbrev ty := MirTy.int .i32 true
abbrev empty := LocalSlot.immediate none
abbrev dead := LocalSlot.dead
abbrev slot (x : Int) := LocalSlot.immediate (some (val x))
abbrev flag (b : Bool) := LocalSlot.immediate (some (.bool b))

/-- Prove a symbolic assignment against the statement at the actual MIR address. -/
theorem assign {b i dst : Nat} {ls mid final : List LocalSlot} {out : Bool}
    (rv : Rvalue) (x : Int)
    (lookup : (Trusted.MirSemantics.getElem? body.basicBlocks b).bind
      (fun bb => Trusted.MirSemantics.getElem? bb.statements i) = some (.assign ⟨dst,[]⟩ rv))
    (typeOk : Trusted.MirSemantics.getElem? body.locals dst = some ty)
    (rhs : evalRvalue body.locals ls entryMemory ty rv = .ok (val x, mid, entryMemory))
    (live : Trusted.MirSemantics.getElem? mid dst = some empty)
    (write : setElem? mid dst (slot x) = some final)
    (later : Executes body (mkState b (i+1) final) (.bool out)) :
    Executes body (mkState b i ls) (.bool out) := by
  have hs : evalStep (bodyProg body) 0 (mkState b i ls) = .step (mkState b (i+1) final) := by
    have step : evalStep (bodyProg body) 0 (mkState b i ls) =
        attachCallers [] (evalStatement body ⟨0,b,i,ls,none,none,none⟩ entryMemory ⟨[]⟩
          (.assign ⟨dst,[]⟩ rv)) := by
      cases he : Trusted.MirSemantics.getElem? body.basicBlocks b with
      | none => simp [he] at lookup
      | some bb =>
        simp only [he, Option.bind_some] at lookup
        dsimp only [evalStep, mkState]
        rw [show activeFrameBody (bodyProg body) ⟨0,b,i,ls,none,none,none⟩ = some body by rfl]
        simp only [he, lookup]
    rw [step]
    have ok : checkVal (val x) ty = true := checkVal_scalar_truncateBits _ _ _
    simp only [evalStatement, List.isEmpty, Bool.not_true, Bool.false_eq_true, ↓reduceIte,
      typeOk, rhs, writePlace, ok, live, write]
    rfl
  exact Executes.next hs later

theorem rhsRem {ls mid : List LocalSlot} {k : Nat} {y d : Int} {c : ConstOperand}
    (left : evalPrimitiveOperand body.locals ls entryMemory (.move ⟨k,[]⟩) =
      .ok (val y,mid,entryMemory))
    (right : evalPrimitiveOperand body.locals mid entryMemory (.constant c) =
      .ok (val d,mid,entryMemory))
    (op : evalBinOp .rem (val y) (val d) = .ok (val (y.tmod d))) :
    evalRvalue body.locals ls entryMemory ty (.binaryOp .rem (.move ⟨k,[]⟩) (.constant c)) =
      .ok (val (y.tmod d),mid,entryMemory) := by
  simp only [evalRvalue, left, right, op]

abbrev start (y : Int) : List LocalSlot :=
  [empty, slot y, empty, empty, empty, empty, empty, empty, empty,
   dead, dead, dead, empty, empty, empty, empty, dead, dead, empty, empty, empty, empty]


/-- Concrete straight-line steps between symbolic checkpoints. A fault or
    early return makes the checkpoint unreachable by this certificate. -/
def walk : Nat → State → Option State
  | 0, s => some s
  | n+1, s => match evalStep (bodyProg body) 0 s with
    | .step t => walk n t
    | _ => none

theorem advance {s : State} {out : Val} (n : Nat) (t : State)
    (steps : walk n s = some t) (next : Executes body t out) :
    Executes body s out := by
  induction n generalizing s with
  | zero => simp [walk] at steps; exact steps.symm ▸ next
  | succ n ih =>
    rw [walk] at steps
    cases h : evalStep (bodyProg body) 0 s <;> rw [h] at steps
    · exact Executes.next h (ih steps)
    all_goals contradiction

theorem fitRem (y d : Int) (hd : 0 < d) (h : d ≤ 400) : fits (y.tmod d) := by
  have ht := Nat.mod_lt y.natAbs (show 0 < d.natAbs by omega)
  rw [← Int.natAbs_tmod] at ht
  unfold fits
  omega

abbrev arg (d : Nat) : ConstOperand := ⟨ty,.scalar (BitVec.ofNat 128 d)⟩
abbrev cmp (x : Int) := decodeScalar (scalar x)
abbrev first (y : Int) :=
  [empty,slot y,dead,dead,dead,empty,empty,empty,empty,dead,dead,dead,empty,empty,
   empty,empty,dead,dead,empty,empty,empty,empty]

abbrev second (y : Int) :=
  [empty,slot y,empty,dead,dead,empty,empty,empty,empty,empty,empty,empty,empty,empty,
   empty,empty,dead,dead,empty,empty,empty,empty]
abbrev third (y : Int) :=
  [empty,slot y,empty,dead,dead,empty,empty,empty,empty,empty,dead,dead,empty,empty,
   empty,empty,empty,empty,empty,empty,empty,empty]

/-- Each checkpoint is a block, statement and list of local slots. The
    kernel reduces the captured steps between them. Only the comparisons
    controlling short-circuit evaluation need case splits. -/
theorem execute (y : Int) (hy : fits y) :
    Executes body (mkState 0 0 (initLocalsLoop body [val y] 0 body.locals))
      (.bool (Occura.Gregorian.leapTest y)) := by
  unfold Occura.Gregorian.leapTest
  refine advance 3 (mkState 0 3 (start y)) rfl ?_
  refine assign (dst := 4) (mid := start y) (final := (start y).set 4 (slot y))
    (.use (.copy ⟨1,[]⟩)) y rfl rfl rfl rfl rfl ?_
  refine advance 6 (mkState 2 0 ((start y).set 4 (slot y))) rfl ?_
  refine assign (dst := 3) (mid := start y) (final := (start y).set 3 (slot (y.tmod 4)))
    (.binaryOp .rem (.move ⟨4,[]⟩) (.constant (arg 4))) (y.tmod 4) rfl rfl
    (rhsRem (y := y) (d := 4) rfl rfl (rem y 4 hy (by decide) (by decide))) rfl rfl ?_
  refine advance 2 (mkState 2 3 ((start y |>.set 4 dead).set 2 (flag (cmp (y.tmod 4) == 0)))) rfl ?_
  unfold cmp
  rw [decode _ (fitRem y 4 (by decide) (by decide))]
  cases h4 : (y.tmod 4 == 0) with
  | false =>
    refine advance 5 (mkState 12 1 ((first y).set 0 (flag false))) rfl ?_
    exact Executes.ret rfl
  | true =>
    refine advance 5 (mkState 3 4 (second y)) rfl ?_
    refine assign (dst := 11) (mid := second y) (final := (second y).set 11 (slot y))
      (.use (.copy ⟨1,[]⟩)) y rfl rfl rfl rfl rfl ?_
    refine advance 6 (mkState 6 0 ((second y).set 11 (slot y))) rfl ?_
    refine assign (dst := 10) (mid := second y) (final := (second y).set 10 (slot (y.tmod 100)))
      (.binaryOp .rem (.move ⟨11,[]⟩) (.constant (arg 100))) (y.tmod 100) rfl rfl
      (rhsRem (y := y) (d := 100) rfl rfl (rem y 100 hy (by decide) (by decide))) rfl rfl ?_
    refine advance 2 (mkState 6 3 (((second y).set 11 dead).set 9 (flag (cmp (y.tmod 100) != 0)))) rfl ?_
    unfold cmp
    rw [decode _ (fitRem y 100 (by decide) (by decide))]
    cases h100 : (y.tmod 100 != 0) with
    | true =>
      refine advance 7 (mkState 12 1 ((first y).set 0 (flag true))) rfl ?_
      exact Executes.ret rfl
    | false =>
      refine advance 4 (mkState 8 3 (third y)) rfl ?_
      refine assign (dst := 17) (mid := third y) (final := (third y).set 17 (slot y))
        (.use (.copy ⟨1,[]⟩)) y rfl rfl rfl rfl rfl ?_
      refine advance 6 (mkState 10 0 ((third y).set 17 (slot y))) rfl ?_
      refine assign (dst := 16) (mid := third y) (final := (third y).set 16 (slot (y.tmod 400)))
        (.binaryOp .rem (.move ⟨17,[]⟩) (.constant (arg 400))) (y.tmod 400) rfl rfl
        (rhsRem (y := y) (d := 400) rfl rfl (rem y 400 hy (by decide) (by decide))) rfl rfl ?_
      refine advance 7 (mkState 12 1 ((first y).set 0 (flag (cmp (y.tmod 400) == 0)))) rfl ?_
      unfold cmp
      rw [decode _ (fitRem y 400 (by decide) (by decide))]
      exact Executes.ret rfl

/-- Every bit pattern admitted by the captured signature represents a year. -/
theorem input {args : List Val} (h : ValidEntryArgs body args) :
    ∃ y : Int, fits y ∧ args = [val y] := by
  change checkArgsMatch args [ty] = true at h
  obtain ⟨v, rest, rfl, hv, hr⟩ := checkArgsMatch_cons_iff.mp h
  obtain rfl := checkArgsMatch_nil_iff.mp hr
  obtain ⟨bits, rfl, hb⟩ := checkVal_int_iff.mp hv
  have ht := toNat_truncateBits .i32 bits
  rw [hb] at ht
  change bits.toNat = bits.toNat % 4294967296 at ht
  have lt : bits.toNat < 4294967296 := by omega
  by_cases low : bits.toNat < 2147483648
  · refine ⟨Int.ofNat bits.toNat, ?_, ?_⟩
    · change -2147483648 ≤ (bits.toNat : Int) ∧ (bits.toNat : Int) < 2147483648
      omega
    · have eq : truncateBits .i32 (bvOfInt 128 (Int.ofNat bits.toNat)) = bits := by
        apply bitVec_eq_of_toNat_eq
        rw [truncateBits_bvOfInt_ofNat_toNat]
        exact ht.symm
      unfold val scalar
      rw [eq]
  · let m := 4294967296 - bits.toNat - 1
    refine ⟨Int.negSucc m, ?_, ?_⟩
    · unfold fits
      dsimp [m]
      omega
    · have eq : truncateBits .i32 (bvOfInt 128 (Int.negSucc m)) = bits := by
        apply bitVec_eq_of_toNat_eq
        rw [truncateBits_bvOfInt_negSucc_toNat]
        change 4294967296 - (m % 4294967296 + 1) = bits.toNat
        dsimp [m]
        omega
      unfold val scalar
      rw [eq]

theorem verified : BodyVerified Captured.program 0 body (fun _ => True) := by
  apply bodyVerified_of_safe (by rfl) (by rfl) _ (by rfl)
  intro args valid _
  obtain ⟨y, hy, rfl⟩ := input valid
  exact executes_safe (execute y hy)

/-- Every Rust i32 admits a normal return. Its unique Boolean result agrees
    with the independent divisibility specification. -/
theorem correspondence (year : Int32) :
    let y := year.toInt
    ValidEntryArgs body [val y] ∧ Safe body [val y] ∧
      (∀ result, Returns body [val y] result ↔ result = .bool (Occura.Gregorian.leapTest y)) ∧
      (Returns body [val y] (.bool true) ↔ Occura.Gregorian.leap y) := by
  have fitsYear : fits year.toInt := ⟨year.le_toInt, year.toInt_lt⟩
  have ex := execute year.toInt fitsYear
  have ret := executes_returns ex
  have unique (result : Val) : Returns body [val year.toInt] result ↔
      result = .bool (Occura.Gregorian.leapTest year.toInt) := by
    constructor
    · exact fun h => (executes_unique ex h).symm
    · rintro rfl
      exact ret
  refine ⟨?_, executes_safe ex, unique, ?_⟩
  · exact checkArgsMatch_cons_iff.mpr ⟨_, [], rfl, checkVal_scalar_truncateBits _ _ _, rfl⟩
  · rw [unique, Val.bool.injEq, eq_comm, Occura.Gregorian.leapTest_correct]

/-- The reviewed unit property is phrased in terms of divisibility, without
    mentioning the captured control flow or the Rust remainder expression. -/
def spec : Specs where
  safety := fun _ _ => True
  property := fun p => ∀ (year : Int32) (result : Val),
    Behavior p {args := [val year.toInt]} (.returned ⟨result, ⟨[]⟩⟩) ↔
      result = .bool (decide (400 ∣ year.toInt ∨ (4 ∣ year.toInt ∧ ¬100 ∣ year.toInt)))

theorem leapUnit : UnitTheorem ⟨Captured.program, spec⟩ := by
  refine ⟨rfl, rfl, rfl, rfl, rfl, rfl, ?_, ?_⟩
  · intro idx fn h
    cases idx with
    | zero =>
      change some body = some fn at h
      cases h
      exact verified
    | succ idx => cases h
  · intro year result
    obtain ⟨valid, _, unique, _⟩ := correspondence year
    have link : Occura.Gregorian.leapTest year.toInt =
        decide (400 ∣ year.toInt ∨ (4 ∣ year.toInt ∧ ¬100 ∣ year.toInt)) := by
      apply Bool.eq_iff_iff.mpr
      rw [decide_eq_true_eq, Occura.Gregorian.leapTest_correct]
      rfl
    rw [← link, ← unique]
    have lookup : Trusted.MirSemantics.getElem? Captured.program.bodies 0 = some body := rfl
    exact ⟨fun h => (returns_of_behavior lookup h rfl).2,
      fun h => behavior_of_returns lookup rfl valid h rfl⟩

end
end Occura.Mir

#print axioms Occura.Mir.leapUnit
