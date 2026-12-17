import ParserFrame
import Positive
import Wide

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Positive.Mir
noncomputable section
open ParserFrame (put empty dead advance assign)
open Wide (val checked)
set_option maxRecDepth 8192
set_option maxHeartbeats 600000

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
abbrev query (a d : Int) : Query := {args := [val a,val d]}
abbrev base (a d : Int) := initLocalsLoop body [val a,val d] 0 body.locals

theorem valid (x : Int) : checkValV2 (val x) ty = true :=
  checkValV2_int_iff.mpr ⟨_,rfl,truncateBits_idem _ _⟩

theorem pairOk (x : Int) : checkValV2 (pair x) pairTy = true := by
  change checkValV2 (val x) ty && true = true
  rw [valid]
  rfl

theorem entry (a d : Int) :
    initStateV2 prog (query a d) = .ok (pc 0 0 (base a d)) := by
  have hc : checkArgsMatchV2 [val a,val d] [ty,ty] = true :=
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,valid _,
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,valid _,rfl⟩⟩
  exact initStateV2_ok_of (p := prog) (q := query a d)
    (body := body) rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl hc rfl rfl

theorem binary {ls mid final : List LocalSlot} {a b : Operand} {dst : MirTy}
    {op : BinOp} {x y : Int} {v : Val}
    (kind : op = .gt ∨ op = .mulWithOverflow ∨ op = .addWithOverflow)
    (eq : evalBinOp op (val x) (val y) = .ok v)
    (left : evalPrimitiveOperandV2 body.locals ls entryMemory a =
      .ok (val x,mid,entryMemory))
    (right : evalPrimitiveOperandV2 body.locals mid entryMemory b =
      .ok (val y,final,entryMemory)) :
    evalRvalueV2 body.locals ls entryMemory dst (.binaryOp op a b) =
      .ok (v,final,entryMemory) := by
  rcases kind with rfl | rfl | rfl <;>
    delta evalRvalueV2 <;> dsimp only <;> rw [left] <;>
    dsimp only <;> rw [right] <;> dsimp only <;> rw [eq]

abbrev first (a d : Int) :=
  [empty,slot a,slot d,empty,empty,empty,empty,dead,empty,dead,dead,dead]
abbrev middle (a d : Int) :=
  [empty,slot a,slot d,empty,slot (10*a),dead,empty,empty,empty,dead,dead,dead]
abbrev last (a d : Int) :=
  [empty,slot a,slot d,slot (10*a+d),dead,dead,empty,dead,empty,empty,empty,dead]

theorem multiply (a d : Int) (ha : Wide.fits a) (hm : Wide.fits (10*a)) :
    To (pc 0 0 (base a d)) (pc 1 3 (middle a d)) := by
  let ls := (first a d).set 5 (slot a)
  have op := checked 10 a (10*a) (by decide) ha hm .mulWithOverflow (.inr (.inr ⟨rfl,rfl⟩))
  refine advance 3 (pc 0 3 (first a d)) rfl ?_
  refine assign (body := body) (old := none) (ty := ty) (dst := 5) (mid := first a d)
    (final := ls) rfl (.use (copy 1)) (val a) (valid _) rfl rfl rfl rfl rfl rfl ?_
  refine assign (body := body) (old := none) (ty := pairTy) (dst := 6) (mid := ls)
    (final := ls.set 6 (put (pair (10*a)))) rfl (.binaryOp .mulWithOverflow (lit 10) (copy 5))
    (pair (10*a)) (pairOk _) rfl rfl (binary (mid := ls) (by simp) op rfl rfl) rfl rfl rfl ?_
  refine advance 1 (pc 1 0 (ls.set 6 (.partialTuple [some (val (10*a)),none]))) rfl ?_
  refine assign (body := body) (old := none) (ty := ty) (dst := 4) (mid := ls)
    (final := ls.set 4 (slot (10*a))) rfl (.use (takeNum 6))
    (val (10*a)) (valid _) rfl rfl rfl rfl rfl rfl ?_
  exact advance 2 _ rfl (.refl _)

theorem add (a d : Int) (hd : Wide.fits d) (hm : Wide.fits (10*a))
    (hs : Wide.fits (10*a+d)) :
    To (pc 1 3 (middle a d)) (pc 2 5 (last a d)) := by
  let n := 10*a+d
  let ls := (middle a d).set 7 (slot d)
  have op := checked (10*a) d n hm hd hs .addWithOverflow (.inl ⟨rfl,rfl⟩)
  refine assign (body := body) (old := none) (ty := ty) (dst := 7) (mid := middle a d)
    (final := ls) rfl (.use (copy 2)) (val d) (valid _) rfl rfl rfl rfl rfl rfl ?_
  refine assign (body := body) (old := none) (ty := pairTy) (dst := 8) (mid := ls)
    (final := ls.set 8 (put (pair n))) rfl (.binaryOp .addWithOverflow (copy 4) (copy 7))
    (pair n) (pairOk _) rfl rfl (binary (mid := ls) (by simp) op rfl rfl) rfl rfl rfl ?_
  refine advance 1 (pc 2 0 (ls.set 8 (.partialTuple [some (val n),none]))) rfl ?_
  refine assign (body := body) (old := none) (ty := ty) (dst := 3) (mid := ls)
    (final := ls.set 3 (slot n)) rfl (.use (takeNum 8))
    (val n) (valid _) rfl rfl rfl rfl rfl rfl ?_
  exact advance 4 _ rfl (.refl _)

abbrev flag (a d : Int) (b : Bool) := (last a d).set 9 (put (.bool b))
abbrev done (a d : Int) (v : Val) := pc 5 2 ((base a d).set 0 (put v))

theorem compare (a d : Int) (hs : Wide.fits (10*a+d)) :
    To (pc 2 5 (last a d)) (pc 2 7 (flag a d (decide (10*a+d > 2147483647)))) := by
  let n := 10*a+d
  have cmp : evalBinOp .gt (val n) (val 2147483647) =
      .ok (.bool (decide (n > 2147483647))) := by
    unfold val
    delta evalBinOp
    dsimp only
    rw [ite_bool_false (by rfl),ite_bool_false (by rfl),Wide.decode _ hs,Wide.decode _ (by decide)]
  refine assign (body := body) (old := none) (ty := ty) (dst := 10) (mid := last a d)
    (final := (last a d).set 10 (slot n)) rfl (.use (copy 3)) (val n)
    (valid _) rfl rfl rfl rfl rfl rfl ?_
  exact assign (body := body) (old := none) (ty := .bool) (dst := 9) (mid := last a d)
    (final := flag a d (decide (n > 2147483647))) rfl
    (.binaryOp .gt (.move ⟨10,[]⟩) (lit 2147483647)) (.bool (decide (n > 2147483647)))
    rfl rfl rfl (binary (mid := last a d) (by simp) cmp rfl rfl) rfl rfl rfl (.refl _)

abbrev success (n : Int) := Val.optionVal (some (val n))

theorem accept (a d : Int) :
    To (pc 2 7 (flag a d false)) (done a d (success (10*a+d))) := by
  let n := 10*a+d
  let ls := ((last a d).set 10 dead).set 11 empty
  refine advance 3 (pc 4 2 ls) rfl ?_
  refine assign (body := body) (old := none) (ty := ty) (dst := 11) (mid := ls)
    (final := ls.set 11 (slot n)) rfl (.use (copy 3)) (val n)
    (valid _) rfl rfl rfl rfl rfl rfl ?_
  refine assign (body := body) (old := none) (ty := .option ty) (dst := 0) (mid := ls)
    (final := ls.set 0 (put (success n))) rfl
    (.aggregateOption 1 ty (some (.move ⟨11,[]⟩))) (success n) (valid n)
    rfl rfl ?_ rfl rfl rfl ?_
  · change (if false || !checkValV2 (val n) ty then
      Except.error FaultKind.unsupported else .ok (success n,ls,entryMemory)) = _
    rw [valid]
    rfl
  exact advance 4 _ rfl (.refl _)

def output (a d : Nat) : Val :=
  if Positive.fits a d then success (10*(a:Int)+d) else .optionVal none

/-- Every prefix that can reach the helper fits the public profile. Even
    the first rejected decimal value is representable in signed i64. -/
theorem appendDigit (a d : Nat) (ha : a ≤ upper) (hd : d < 10) :
    WellFormedV2 prog (query a d) ∧ ∀ o, BehaviorV2 prog (query a d) o ↔
      o = .returned ⟨output a d,⟨[]⟩⟩ := by
  unfold upper at ha
  have hm : Wide.fits (10*(a:Int)) := by unfold Wide.fits; omega
  have hs : Wide.fits (10*(a:Int)+d) := by unfold Wide.fits; omega
  have run : RunsV2 prog (fun o => o = .returned ⟨output a d,⟨[]⟩⟩)
      (pc 0 0 (base a d)) := by
    apply runsToV2_runsV2 (multiply a d (by unfold Wide.fits; omega) hm)
    apply runsToV2_runsV2 (add a d (by unfold Wide.fits; omega) hm hs)
    apply runsToV2_runsV2 (compare a d hs)
    have bound := guard a d hd
    unfold upper at bound
    unfold output
    by_cases hi : 10*(a:Int)+d > 2147483647
    · rw [decide_eq_true hi,ite_eq_right (show ¬ Positive.fits a d by rw [bound]; omega)]
      exact ⟨7,rfl⟩
    rw [decide_eq_false hi,ite_eq_left (show Positive.fits a d by rw [bound]; omega)]
    exact runsToV2_runsV2 (accept a d) ⟨1,rfl⟩
  obtain ⟨safe,ret⟩ := wellFormed_and_behaviorV2_of_runsV2 (entry a d) run
  refine ⟨safe,fun _ => ⟨behaviorV2_eq_of_runsV2 (entry a d) run,?_⟩⟩
  rintro rfl
  exact ret

#print axioms appendDigit
end
end Occura.Positive.Mir
