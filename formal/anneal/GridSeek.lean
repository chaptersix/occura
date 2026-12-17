import ParserFrame
import Optimization
import Wide

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.GridSeek
noncomputable section
open ParserFrame (put empty dead advance assign)
open Wide (val checked fits)
open Optimization (firstIndex)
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
abbrev query (s l d : Int) : Query := {args := [val s,val l,val d]}
abbrev base (s l d : Int) := initLocalsLoop body [val s,val l,val d] 0 body.locals
theorem valid (x : Int) : checkValV2 (val x) ty = true :=
  checkValV2_int_iff.mpr ⟨_,rfl,truncateBits_idem _ _⟩

theorem pairOk (x : Int) : checkValV2 (pair x) pairTy = true := by
  change checkValV2 (val x) ty && true = true
  rw [valid]
  rfl

theorem entry (a l d : Int) :
    initStateV2 prog (query a l d) = .ok (pc 0 0 (base a l d)) := by
  have hc : checkArgsMatchV2 [val a,val l,val d] [ty,ty,ty] = true :=
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,valid _,
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,valid _,checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,valid _,rfl⟩⟩⟩
  exact initStateV2_ok_of (p := prog) (q := query a l d)
    (body := body) rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl hc rfl rfl

theorem binary {m : MemoryState} {ls mid final : List LocalSlot} {a b : Operand} {dst : MirTy}
    {op : BinOp} {x y : Int} {v : Val}
    (kind : op = .le ∨ op = .subWithOverflow ∨ op = .addWithOverflow ∨ op = .eq ∨ op = .div)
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

abbrev start (s l d : Int) :=
  [empty,slot s,slot l,slot d,put .unit,empty,empty,empty,empty,dead,dead,dead,dead,dead,
   empty,dead,empty,empty,dead,empty,empty,empty,empty]
abbrev flag (s l d : Int) (b : Bool) := (start s l d).set 5 (put (.bool b))

theorem guard (s l d : Int) (hs : fits s) (hl : fits l) :
    To (pc 0 0 (base s l d)) (pc 0 7 (flag s l d (decide (l ≤ s)))) := by
  have cmp : evalBinOp .le (val l) (val s) = .ok (.bool (decide (l ≤ s))) := by
    unfold val
    delta evalBinOp
    dsimp only
    rw [ite_bool_false (by rfl),ite_bool_false (by rfl),Wide.decode _ hl,Wide.decode _ hs]
  let a := (start s l d).set 7 dead
  let b := (start s l d).set 6 (slot l)
  refine advance 3 (pc 0 3 a) rfl ?_
  refine assign (body := body) (old := none) (ty := ty) (dst := 6) (mid := a)
    (final := a.set 6 (slot l)) rfl (.use (copy 2)) (val l) (valid _) rfl rfl rfl rfl rfl rfl ?_
  refine advance 1 (pc 0 5 b) rfl ?_
  refine assign (body := body) (old := none) (ty := ty) (dst := 7) (mid := b)
    (final := b.set 7 (slot s)) rfl (.use (copy 1)) (val s) (valid _) rfl rfl rfl rfl rfl rfl ?_
  exact assign (body := body) (old := none) (ty := .bool) (dst := 5) (mid := start s l d)
    (final := flag s l d (decide (l ≤ s))) rfl (.binaryOp .le (.move ⟨6,[]⟩) (.move ⟨7,[]⟩))
    _ rfl rfl rfl (binary (mid := (start s l d).set 7 (slot s)) (by simp) cmp rfl rfl)
    rfl rfl rfl (.refl _)

abbrev work (s l d : Int) :=
  [empty,slot s,slot l,slot d,dead,dead,dead,dead,empty,empty,empty,empty,empty,empty,
   empty,dead,empty,empty,dead,empty,empty,empty,empty]
abbrev numerator (s l d : Int) :=
  ((base s l d).set 9 (slot (l-s+d-1))).set 18 (slot d)

theorem arithmetic (s l d : Int) (hs : fits s) (hl : fits l) (hd : fits d)
    (h1 : fits (l-s)) (h2 : fits (l-s+d)) (h3 : fits (l-s+d-1)) :
    To (pc 0 7 (flag s l d false)) (pc 5 4 (numerator s l d)) := by
  let a := (work s l d).set 13 dead
  let b := (work s l d).set 12 (slot l)
  let c := b.set 13 (slot s)
  let e := (((work s l d).set 12 dead).set 13 dead).set 11 (slot (l-s))
  let f := e.set 15 (slot d)
  let g := ((base s l d).set 9 empty).set 10 (slot (l-s+d))
  let j := ((base s l d).set 9 (slot (l-s+d-1))).set 18 empty
  have sub := checked l s (l-s) hl hs h1 .subWithOverflow (.inr (.inl ⟨rfl,rfl⟩))
  have add := checked (l-s) d (l-s+d) h1 hd h2 .addWithOverflow (.inl ⟨rfl,rfl⟩)
  have dec := checked (l-s+d) 1 (l-s+d-1) h2 (by decide) h3 .subWithOverflow (.inr (.inl ⟨rfl,rfl⟩))
  refine advance 10 (pc 2 9 a) rfl ?_
  refine assign (body := body) (old := none) (ty := ty) (dst := 12) (mid := a)
    (final := a.set 12 (slot l)) rfl (.use (copy 2)) (val l) (valid _) rfl rfl rfl rfl rfl rfl ?_
  refine advance 1 (pc 2 11 b) rfl ?_
  refine assign (body := body) (old := none) (ty := ty) (dst := 13) (mid := b)
    (final := c) rfl (.use (copy 1)) (val s) (valid _) rfl rfl rfl rfl rfl rfl ?_
  refine assign (body := body) (old := none) (ty := pairTy) (dst := 14) (mid := c)
    (final := c.set 14 (put (pair (l-s)))) rfl (.binaryOp .subWithOverflow (copy 12) (copy 13))
    _ (pairOk _) rfl rfl (binary (mid := c) (by simp) sub rfl rfl) rfl rfl rfl ?_
  refine advance 1 (pc 3 0 (c.set 14 (.partialTuple [some (val (l-s)),none]))) rfl ?_
  refine assign (body := body) (old := none) (ty := ty) (dst := 11) (mid := c)
    (final := c.set 11 (slot (l-s))) rfl (.use (takeNum 14)) (val (l-s)) (valid _) rfl rfl rfl rfl rfl rfl ?_
  refine advance 3 (pc 3 4 (e.set 15 empty)) rfl ?_
  refine assign (body := body) (old := none) (ty := ty) (dst := 15) (mid := e.set 15 empty)
    (final := f) rfl (.use (copy 3)) (val d) (valid _) rfl rfl rfl rfl rfl rfl ?_
  refine assign (body := body) (old := none) (ty := pairTy) (dst := 16) (mid := f)
    (final := f.set 16 (put (pair (l-s+d)))) rfl (.binaryOp .addWithOverflow (copy 11) (copy 15))
    _ (pairOk _) rfl rfl (binary (mid := f) (by simp) add rfl rfl) rfl rfl rfl ?_
  refine advance 1 (pc 4 0 (f.set 16 (.partialTuple [some (val (l-s+d)),none]))) rfl ?_
  refine assign (body := body) (old := none) (ty := ty) (dst := 10) (mid := f)
    (final := f.set 10 (slot (l-s+d))) rfl (.use (takeNum 16)) (val (l-s+d)) (valid _) rfl rfl rfl rfl rfl rfl ?_
  refine advance 2 (pc 4 3 g) rfl ?_
  refine assign (body := body) (old := none) (ty := pairTy) (dst := 17) (mid := g)
    (final := g.set 17 (put (pair (l-s+d-1)))) rfl (.binaryOp .subWithOverflow (copy 10) (lit 1))
    _ (pairOk _) rfl rfl (binary (mid := g) (by simp) dec rfl rfl) rfl rfl rfl ?_
  refine advance 1 (pc 5 0 (g.set 17 (.partialTuple [some (val (l-s+d-1)),none]))) rfl ?_
  refine assign (body := body) (old := none) (ty := ty) (dst := 9) (mid := g)
    (final := g.set 9 (slot (l-s+d-1))) rfl (.use (takeNum 17)) (val (l-s+d-1)) (valid _) rfl rfl rfl rfl rfl rfl ?_
  refine advance 2 (pc 5 3 j) rfl ?_
  exact assign (body := body) (old := none) (ty := ty) (dst := 18) (mid := j)
    (final := numerator s l d) rfl (.use (copy 3)) (val d) (valid _) rfl rfl rfl rfl rfl rfl (.refl _)

theorem unequal (a b : Int) (ha : fits a) (hb : fits b) (ne : a ≠ b) :
    evalBinOp .eq (val a) (val b) = .ok (.bool false) := by
  unfold val
  delta evalBinOp
  dsimp only
  rw [ite_bool_false (by rfl),ite_bool_false (by rfl),Wide.decode _ ha,Wide.decode _ hb]
  simp [ne]

abbrev done (s l d k : Int) := pc 8 0 ((base s l d).set 0 (slot k))

theorem quotient (s l d : Int) (hd : 0 < d) (small : d < 9223372036854775808)
    (hn : 0 ≤ l-s+d-1) (fit : fits (l-s+d-1)) :
    To (pc 5 4 (numerator s l d)) (done s l d ((l-s+d-1)/d)) := by
  let n := l-s+d-1
  let ls := numerator s l d
  let a := ls.set 20 (put (.bool false))
  let b := a.set 21 (put (.bool false))
  have fd : fits d := by unfold fits; omega
  have zero := unequal d 0 fd (by decide) (by omega)
  have neg := unequal d (-1) fd (by decide) (by omega)
  have min := unequal n (-9223372036854775808) fit (by decide) (by unfold n; omega)
  have div := Wide.divide n d fit hd small
  rw [Int.tdiv_eq_ediv_of_nonneg hn] at div
  refine assign (body := body) (old := none) (ty := .bool) (dst := 19) (mid := ls)
    (final := ls.set 19 (put (.bool false))) rfl (.binaryOp .eq (copy 18) (lit 0))
    (.bool false) rfl rfl rfl (binary (mid := ls) (by simp) zero rfl rfl) rfl rfl rfl ?_
  refine advance 1 (pc 6 0 ls) rfl ?_
  refine assign (body := body) (old := none) (ty := .bool) (dst := 20) (mid := ls)
    (final := a) rfl (.binaryOp .eq (copy 18) (lit 18446744073709551615))
    (.bool false) rfl rfl rfl (binary (mid := ls) (by simp) neg rfl rfl) rfl rfl rfl ?_
  refine assign (body := body) (old := none) (ty := .bool) (dst := 21) (mid := a)
    (final := b) rfl (.binaryOp .eq (copy 9) (lit 9223372036854775808))
    (.bool false) rfl rfl rfl (binary (mid := a) (by simp) min rfl rfl) rfl rfl rfl ?_
  refine advance 2 (pc 7 0 ls) rfl ?_
  let mid := ls.set 9 empty
  let final := mid.set 18 empty
  refine assign (body := body) (old := none) (ty := ty) (dst := 0) (mid := final)
    (final := final.set 0 (slot (n/d))) rfl (.binaryOp .div (.move ⟨9,[]⟩) (.move ⟨18,[]⟩))
    (val (n/d)) (valid _) rfl rfl (binary (mid := mid) (by simp) div rfl rfl) rfl rfl rfl ?_
  exact advance 3 _ rfl (.refl _)

/-- The captured helper terminates with the unique mathematical rank.
    The caller must justify the fixed grid and these input bounds. -/
theorem rank (s l d : Int) (hs : 0 ≤ s ∧ s < 315537897600)
    (hl : 0 ≤ l ∧ l ≤ 315537897600) (hd : 0 < d ∧ d ≤ 2147483647 * 604800) :
    WellFormedV2 prog (query s l d) ∧ ∀ o, BehaviorV2 prog (query s l d) o ↔
      o = .returned ⟨val (firstIndex s l d),⟨[]⟩⟩ := by
  have path : To (pc 0 0 (base s l d)) (done s l d (firstIndex s l d)) := by
    apply runsToV2_trans (guard s l d (by unfold fits; omega) (by unfold fits; omega))
    by_cases early : l ≤ s
    · have h := Optimization.grid_prefix s l d 0 hd.1 (by decide)
      rw [Int.zero_mul] at h
      have nonneg : 0 ≤ firstIndex s l d := Int.ediv_nonneg (by omega) (by omega)
      rw [decide_eq_true early,show firstIndex s l d = 0 by omega]
      exact advance 7 _ rfl (.refl _)
    rw [decide_eq_false early,firstIndex,show max (l-s) 0 = l-s by omega]
    apply runsToV2_trans (arithmetic s l d (by unfold fits; omega) (by unfold fits; omega)
      (by unfold fits; omega) (by unfold fits; omega) (by unfold fits; omega) (by unfold fits; omega))
    exact quotient s l d hd.1 (by omega) (by omega) (by unfold fits; omega)
  have run : RunsV2 prog (fun o => o = .returned ⟨val (firstIndex s l d),⟨[]⟩⟩)
      (pc 0 0 (base s l d)) := by
    apply runsToV2_runsV2 path
    exact runsV2_done (out := .returned ⟨val (firstIndex s l d),⟨[]⟩⟩)
      (evalStepV2_return_entry_ok (p := prog) (body := body)
        (bb := body.basicBlocks.get ⟨8,by decide⟩) (defId := 0) (b := 8) (i := 0)
        (l := (base s l d).set 0 (slot (firstIndex s l d))) (retTy := ty)
        rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl) rfl
  obtain ⟨safe,ret⟩ := wellFormed_and_behaviorV2_of_runsV2 (entry s l d) run
  refine ⟨safe,fun _ => ⟨behaviorV2_eq_of_runsV2 (entry s l d) run,?_⟩⟩
  rintro rfl
  exact ret

/-- Use the decoded MIR result directly to decide whether a counted
    grid contributes any pre-exclusion candidate to [l, upper). -/
theorem window (s l d upper count : Int) (hs : 0 ≤ s ∧ s < 315537897600)
    (hl : 0 ≤ l ∧ l ≤ 315537897600) (hd : 0 < d ∧ d ≤ 2147483647 * 604800)
    (v : ScalarVal) (out : BehaviorV2 prog (query s l d) (.returned ⟨.scalar v,⟨[]⟩⟩)) :
    let k := decodeScalar v
    (∀ i : Int, 0 ≤ i → (i < k ↔ s + i*d < l)) ∧
    ((k < count ∧ s + k*d < upper) ↔
      ∃ i : Int, 0 ≤ i ∧ i < count ∧ l ≤ s + i*d ∧ s + i*d < upper) := by
  have he := ((rank s l d hs hl hd).2 _).mp out
  cases he
  have bounds := Optimization.grid_bounds s l d hs hl hd
  dsimp only at bounds ⊢
  rw [Wide.decode _ (by unfold fits; omega)]
  exact ⟨fun i hi => Optimization.grid_prefix s l d i hd.1 hi,
    Optimization.grid_window s l upper d count hd.1⟩

#print axioms rank
#print axioms window
end
end Occura.GridSeek
