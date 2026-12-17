import ParserFrame
import Periods
import Wide

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.PositionRank
noncomputable section
open ParserFrame (put empty dead advance assign)
open Wide (val checked fits)
set_option maxRecDepth 12288
set_option maxHeartbeats 900000

abbrev ctx : ParserFrame.Context := ⟨0,0,none,none,[]⟩
abbrev prog := ParserFrame.prog ctx
abbrev body := Captured.body_0
abbrev pc := ParserFrame.state ctx
abbrev To := ParserFrame.To ctx
abbrev ty := MirTy.int .i64 true
abbrev pairTy := MirTy.tuple [ty,.bool]
abbrev slot (n : Int) := put (val n)
abbrev pair (n : Int) := Val.tuple [val n,.bool false]
abbrev lit (n : Nat) := Operand.constant ⟨ty,.scalar (BitVec.ofNat 128 n)⟩
abbrev copy (i : Nat) := Operand.copy ⟨i,[]⟩
abbrev takeNum (i : Nat) := Operand.move ⟨i,[.field 0 ty]⟩
theorem valid (x : Int) : checkValV2 (val x) ty = true :=
  checkValV2_int_iff.mpr ⟨_,rfl,truncateBits_idem _ _⟩

theorem pairOk (x : Int) : checkValV2 (pair x) pairTy = true := by
  change checkValV2 (val x) ty && true = true
  rw [valid]
  rfl

theorem binary {m : MemoryState} {ls mid final : List LocalSlot} {a b : Operand} {dst : MirTy}
    {op : BinOp} {x y : Int} {v : Val}
    (kind : op = .le ∨ op = .subWithOverflow ∨ op = .addWithOverflow ∨ op = .gt ∨ op = .lt)
    (eq : evalBinOp op (val x) (val y) = .ok v)
    (left : evalPrimitiveOperandV2 body.locals ls m a =
      .ok (val x,mid,m))
    (right : evalPrimitiveOperandV2 body.locals mid m b =
      .ok (val y,final,m)) :
    evalRvalueV2 body.locals ls m dst (.binaryOp op a b) =
      .ok (v,final,m) := by
  rcases kind with rfl | rfl | rfl | rfl | rfl <;>
    delta evalRvalueV2 <;> dsimp only <;> rw [left] <;>
    dsimp only <;> rw [right] <;> dsimp only <;> rw [eq]


abbrev start (a b : Val) (n p : Int) :=
  [empty,put a,put b,slot n,dead,slot p,dead,empty,empty,empty,dead,empty,dead,dead,
   empty,dead,dead,dead,dead,dead,dead,dead]
abbrev flag (a b : Val) (n p : Int) (yes : Bool) :=
  (start a b n p).set 8 (put (.bool yes))

theorem sign (a b : Val) (n p : Int) (hp : fits p) :
    To (pc 0 13 (start a b n p)) (pc 0 15 (flag a b n p (decide (p > 0)))) := by
  have cmp : evalBinOp .gt (val p) (val 0) = .ok (.bool (decide (p > 0))) := by
    unfold val
    delta evalBinOp
    dsimp only
    rw [ite_bool_false (by rfl),ite_bool_false (by rfl),Wide.decode _ hp,Wide.decode 0 (by decide)]
  let t := start a b n p
  refine assign (body := body) (old := none) (ty := ty) (dst := 9) (mid := t)
    (final := t.set 9 (slot p)) rfl (.use (copy 5)) (val p) (valid _) rfl rfl rfl rfl rfl rfl ?_
  exact assign (body := body) (old := none) (ty := .bool) (dst := 8) (mid := t)
    (final := flag a b n p (decide (p > 0))) rfl (.binaryOp .gt (.move ⟨9,[]⟩) (lit 0))
    _ rfl rfl rfl (binary (mid := t) (by simp) cmp rfl rfl) rfl rfl rfl (.refl _)

abbrev joined (a b : Val) (n p j : Int) :=
  ((start a b n p).set 9 dead).set 7 (slot j)

theorem translate (a b : Val) (n p : Int) (hn : 0 ≤ n ∧ n ≤ 31622400)
    (hp : -366 ≤ p ∧ p ≤ 366) :
    To (pc 0 15 (flag a b n p (decide (p > 0))))
      (pc 5 0 (joined a b n p (Periods.index p n))) := by
  have fp : fits p := by unfold fits; omega
  unfold Periods.index
  by_cases h : p > 0
  · rw [decide_eq_true h,ite_eq_left h]
    let t := ((start a b n p).set 9 dead).set 10 empty
    let u := t.set 10 (slot p)
    have sub := checked p 1 (p-1) fp (by decide) (by unfold fits; omega)
      .subWithOverflow (.inr (.inl ⟨rfl,rfl⟩))
    refine advance 3 (pc 1 2 t) rfl ?_
    refine assign (body := body) (old := none) (ty := ty) (dst := 10) (mid := t)
      (final := u) rfl (.use (copy 5)) (val p) (valid _) rfl rfl rfl rfl rfl rfl ?_
    refine assign (body := body) (old := none) (ty := pairTy) (dst := 11) (mid := u)
      (final := u.set 11 (put (pair (p-1)))) rfl (.binaryOp .subWithOverflow (copy 10) (lit 1))
      _ (pairOk _) rfl rfl (binary (mid := u) (by simp) sub rfl rfl) rfl rfl rfl ?_
    refine advance 1 (pc 2 0 (u.set 11 (.partialTuple [some (val (p-1)),none]))) rfl ?_
    refine assign (body := body) (old := none) (ty := ty) (dst := 7) (mid := u)
      (final := u.set 7 (slot (p-1))) rfl (.use (takeNum 11)) (val (p-1)) (valid _) rfl rfl rfl rfl rfl rfl ?_
    exact advance 2 _ rfl (.refl _)
  · rw [decide_eq_false h,ite_eq_right h]
    let t := ((start a b n p).set 9 dead).set 12 empty
    let u := (t.set 12 (slot n)).set 13 empty
    let w := u.set 13 (slot p)
    have add := checked n p (n+p) (by unfold fits; omega) fp (by unfold fits; omega)
      .addWithOverflow (.inl ⟨rfl,rfl⟩)
    refine advance 3 (pc 3 2 t) rfl ?_
    refine assign (body := body) (old := none) (ty := ty) (dst := 12) (mid := t)
      (final := t.set 12 (slot n)) rfl (.use (copy 3)) (val n) (valid _) rfl rfl rfl rfl rfl rfl ?_
    refine advance 1 (pc 3 4 u) rfl ?_
    refine assign (body := body) (old := none) (ty := ty) (dst := 13) (mid := u)
      (final := w) rfl (.use (copy 5)) (val p) (valid _) rfl rfl rfl rfl rfl rfl ?_
    refine assign (body := body) (old := none) (ty := pairTy) (dst := 14) (mid := w)
      (final := w.set 14 (put (pair (n+p)))) rfl (.binaryOp .addWithOverflow (copy 12) (copy 13))
      _ (pairOk _) rfl rfl (binary (mid := w) (by simp) add rfl rfl) rfl rfl rfl ?_
    refine advance 1 (pc 4 0 (w.set 14 (.partialTuple [some (val (n+p)),none]))) rfl ?_
    refine assign (body := body) (old := none) (ty := ty) (dst := 7) (mid := w)
      (final := w.set 7 (slot (n+p))) rfl (.use (takeNum 14)) (val (n+p)) (valid _) rfl rfl rfl rfl rfl rfl ?_
    exact advance 3 _ rfl (.refl _)

abbrev tested (a b : Val) (n p j : Int) :=
  ((joined a b n p j).set 8 dead).set 15 empty
abbrev lower (a b : Val) (n p j : Int) (ok : Bool) :=
  ((tested a b n p j).set 16 empty).set 15 (put (.bool ok))
abbrev upper (a b : Val) (n p j : Int) (ok : Bool) :=
  ((((tested a b n p j).set 17 empty).set 18 empty).set 19 empty).set 17 (put (.bool ok))

theorem bounds (a b : Val) (n p j : Int) (hn : fits n) (hj : fits j) :
    To (pc 5 0 (joined a b n p j))
      (if 0 ≤ j ∧ j < n then pc 7 0 ((upper a b n p j true).set 17 empty)
       else pc 10 0 (if 0 ≤ j then (tested a b n p j).set 17 empty else tested a b n p j)) := by
  have cmp : evalBinOp .le (val 0) (val j) = .ok (.bool (decide (0 ≤ j))) := by
    unfold val
    delta evalBinOp
    dsimp only
    rw [ite_bool_false (by rfl),ite_bool_false (by rfl),Wide.decode _ hj,Wide.decode 0 (by decide)]
  let t := (tested a b n p j).set 16 empty
  refine advance 3 (pc 5 3 t) rfl ?_
  refine assign (body := body) (old := none) (ty := ty) (dst := 16) (mid := t)
    (final := t.set 16 (slot j)) rfl (.use (copy 7)) (val j) (valid _) rfl rfl rfl rfl rfl rfl ?_
  refine assign (body := body) (old := none) (ty := .bool) (dst := 15) (mid := t)
    (final := lower a b n p j (decide (0 ≤ j))) rfl (.binaryOp .le (lit 0) (.move ⟨16,[]⟩))
    _ rfl rfl rfl (binary (mid := t.set 16 (slot j)) (by simp) cmp rfl rfl) rfl rfl rfl ?_
  by_cases h : 0 ≤ j
  · rw [decide_eq_true h,ite_eq_left h]
    have lt : evalBinOp .lt (val j) (val n) = .ok (.bool (decide (j < n))) := by
      unfold val
      delta evalBinOp
      dsimp only
      rw [ite_bool_false (by rfl),ite_bool_false (by rfl),Wide.decode _ hj,Wide.decode _ hn]
    let u := ((tested a b n p j).set 17 empty).set 18 empty
    let v := (u.set 18 (slot j)).set 19 empty
    let w := u.set 19 empty
    refine advance 4 (pc 6 3 u) rfl ?_
    refine assign (body := body) (old := none) (ty := ty) (dst := 18) (mid := u)
      (final := u.set 18 (slot j)) rfl (.use (copy 7)) (val j) (valid _) rfl rfl rfl rfl rfl rfl ?_
    refine advance 1 (pc 6 5 v) rfl ?_
    refine assign (body := body) (old := none) (ty := ty) (dst := 19) (mid := v)
      (final := v.set 19 (slot n)) rfl (.use (copy 3)) (val n) (valid _) rfl rfl rfl rfl rfl rfl ?_
    refine assign (body := body) (old := none) (ty := .bool) (dst := 17) (mid := w)
      (final := upper a b n p j (decide (j < n))) rfl (.binaryOp .lt (.move ⟨18,[]⟩) (.move ⟨19,[]⟩))
      _ rfl rfl rfl (binary (mid := w.set 19 (slot n)) (by simp) lt rfl rfl) rfl rfl rfl ?_
    by_cases k : j < n
    · rw [decide_eq_true k,ite_eq_left ⟨h,k⟩]
      exact advance 1 _ rfl (.refl _)
    · rw [decide_eq_false k,ite_eq_right (by omega)]
      exact advance 4 _ rfl (.refl _)
  · rw [decide_eq_false h,ite_eq_right (by omega),ite_eq_right h]
    exact advance 3 _ rfl (.refl _)

/-- From the two widened inputs through the decision to construct Some or
    None. The branch criterion is membership in the signed-position model. -/
theorem decision (a b : Val) (n p : Int) (hn : 0 ≤ n ∧ n ≤ 31622400)
    (hp : -366 ≤ p ∧ p ≤ 366) :
    let j := Periods.index p n
    To (pc 0 13 (start a b n p))
      (if p ≠ 0 ∧ -n ≤ p ∧ p ≤ n then pc 7 0 ((upper a b n p j true).set 17 empty)
       else pc 10 0 (if 0 ≤ j then (tested a b n p j).set 17 empty else tested a b n p j)) := by
  dsimp only
  apply runsToV2_trans (sign a b n p (by unfold fits; omega))
  apply runsToV2_trans (translate a b n p hn hp)
  simp only [← Periods.in_bounds p n hn.1]
  exact bounds a b n p _ (by unfold fits; omega)
    (by unfold Periods.index fits; split <;> omega)

end
end Occura.PositionRank

#print axioms Occura.PositionRank.decision
