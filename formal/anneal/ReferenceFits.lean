import AppendDigit

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Positive.Mir.Reference
noncomputable section
open ParserFrame (put dead empty advance assign)
set_option maxRecDepth 8192
set_option maxHeartbeats 800000

abbrev body := Captured.body_4
abbrev ctx : ParserFrame.Context := ⟨4,4,none,none,[]⟩
abbrev prog := ParserFrame.prog ctx
abbrev pc := ParserFrame.state ctx
abbrev To := ParserFrame.To ctx
abbrev word := MirTy.int .i64 false
abbrev num (x : Nat) := Val.scalar ⟨.i64,false,BitVec.ofNat 128 x⟩
abbrev constant (x : Nat) := Operand.constant ⟨word,.scalar (BitVec.ofNat 128 x)⟩
abbrev query (a d : Nat) : Query := {args := [num a,num d]}
abbrev base (a d : Nat) := initLocalsLoop body [num a,num d] 0 body.locals

theorem validNum (x : Nat) (h : x < 2^64) : checkValV2 (num x) word = true := by
  refine checkValV2_int_iff.mpr ⟨_,rfl,truncateBits_of_toNat_lt ?_⟩
  rw [BitVec.toNat_ofNat]
  change x % 2^128 < 2^64
  omega

theorem entry (a d : Nat) (ha : a < 2^64) (hd : d < 2^64) :
    initStateV2 prog (query a d) = .ok (pc 0 0 (base a d)) := by
  have hc : checkArgsMatchV2 [num a,num d] [word,word] = true :=
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,validNum _ ha,
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,validNum _ hd,rfl⟩⟩
  exact initStateV2_ok_of (p := prog) (q := query a d)
    (body := body) rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl hc rfl rfl

theorem decode (x : Nat) (h : x < 2^64) :
    decodeScalar ⟨.i64,false,BitVec.ofNat 128 x⟩ = x := by
  rw [decodeScalar_unsigned, BitVec.toNat_ofNat]
  change (((x % 2^128) % 2^64 : Nat) : Int) = x
  omega

theorem compare {ls mid : List LocalSlot} {src rhs : Operand}
    {op : BinOp} {x y : Nat} {p : Prop} [Decidable p]
    (hx : x < 2^64) (hy : y < 2^64)
    (kind : (op = .lt ∧ p = (x < y)) ∨ (op = .eq ∧ p = (x = y)) ∨
      (op = .le ∧ p = (x ≤ y)))
    (left : evalPrimitiveOperandV2 body.locals ls entryMemory src =
      .ok (num x,mid,entryMemory))
    (right : evalPrimitiveOperandV2 body.locals mid entryMemory rhs =
      .ok (num y,mid,entryMemory)) :
    evalRvalueV2 body.locals ls entryMemory .bool (.binaryOp op src rhs) =
      .ok (.bool (decide p),mid,entryMemory) := by
  rcases kind with ⟨rfl,rfl⟩ | ⟨rfl,rfl⟩ | ⟨rfl,rfl⟩ <;>
    delta evalRvalueV2 <;> dsimp only <;> rw [left] <;>
    dsimp only <;> rw [right] <;> dsimp only <;>
    unfold num <;> delta evalBinOp <;> dsimp only <;>
    rw [ite_bool_false (by rfl),ite_bool_false (by rfl),decode x hx,decode y hy] <;>
    simp
  all_goals apply Bool.eq_iff_iff.mpr; simp <;> omega

abbrev first (a d : Nat) := [empty,put (num a),put (num d),empty,empty,dead,dead,dead]
abbrev second (a d : Nat) := [empty,put (num a),put (num d),empty,dead,empty,empty,dead]
abbrev third (a d : Nat) := [empty,put (num a),put (num d),empty,dead,empty,dead,empty]
abbrev flag (ls : List LocalSlot) (i : Nat) (b : Bool) := ls.set i (put (.bool b))

abbrev context (f : Option FrameState) : ParserFrame.Context :=
  match f with
  | none => ctx
  | some caller => ⟨3,4,some ⟨9,[]⟩,some 5,[caller]⟩
abbrev atGuard (f : Option FrameState) := ParserFrame.state (context f)

theorem below (f : Option FrameState) (a d : Nat) (ha : a < 2^64) :
    ParserFrame.To (context f) (atGuard f 0 0 (base a d)) (atGuard f 0 4 (flag (first a d) 3 (decide (a < 214748364)))) := by
  let ls := first a d
  refine advance 2 (atGuard f 0 2 ls) (by cases f <;> rfl) ?_
  refine assign (body := body) (old := none) (ty := word) (dst := 4) (mid := ls)
    (final := ls.set 4 (put (num a))) (by cases f <;> rfl) (.use (copy 1)) (num a) (validNum _ ha)
    rfl rfl rfl rfl rfl rfl ?_
  exact assign (body := body) (old := none) (ty := .bool) (dst := 3) (mid := ls)
    (final := flag ls 3 (decide (a < 214748364))) (by cases f <;> rfl)
    (.binaryOp .lt (.move ⟨4,[]⟩) (constant 214748364)) (.bool (decide (a < 214748364)))
    rfl rfl rfl (compare (y := 214748364) ha (by decide) (.inl ⟨rfl,rfl⟩) rfl rfl)
    rfl rfl rfl (.refl _)

theorem equal (f : Option FrameState) (a d : Nat) (ha : a < 2^64) :
    ParserFrame.To (context f) (atGuard f 0 4 (flag (first a d) 3 false))
      (atGuard f 2 5 (flag (second a d) 5 (decide (a = 214748364)))) := by
  let ls := second a d
  refine advance 4 (atGuard f 2 3 ls) (by cases f <;> rfl) ?_
  refine assign (body := body) (old := none) (ty := word) (dst := 6) (mid := ls)
    (final := ls.set 6 (put (num a))) (by cases f <;> rfl) (.use (copy 1)) (num a) (validNum _ ha)
    rfl rfl rfl rfl rfl rfl ?_
  exact assign (body := body) (old := none) (ty := .bool) (dst := 5) (mid := ls)
    (final := flag ls 5 (decide (a = 214748364))) (by cases f <;> rfl)
    (.binaryOp .eq (.move ⟨6,[]⟩) (constant 214748364)) (.bool (decide (a = 214748364)))
    rfl rfl rfl (compare (y := 214748364) ha (by decide) (.inr (.inl ⟨rfl,rfl⟩)) rfl rfl)
    rfl rfl rfl (.refl _)

theorem lastDigit (f : Option FrameState) (a d : Nat) (hd : d < 2^64) :
    ParserFrame.To (context f) (atGuard f 2 5 (flag (second a d) 5 true))
      (atGuard f 3 4 (flag (third a d) 0 (decide (d ≤ 7)))) := by
  let ls := third a d
  refine advance 3 (atGuard f 3 2 ls) (by cases f <;> rfl) ?_
  refine assign (body := body) (old := none) (ty := word) (dst := 7) (mid := ls)
    (final := ls.set 7 (put (num d))) (by cases f <;> rfl) (.use (copy 2)) (num d) (validNum _ hd)
    rfl rfl rfl rfl rfl rfl ?_
  exact assign (body := body) (old := none) (ty := .bool) (dst := 0) (mid := ls)
    (final := flag ls 0 (decide (d ≤ 7))) (by cases f <;> rfl)
    (.binaryOp .le (.move ⟨7,[]⟩) (constant 7)) (.bool (decide (d ≤ 7)))
    rfl rfl rfl (compare (y := 7) hd (by decide) (.inr (.inr ⟨rfl,rfl⟩)) rfl rfl)
    rfl rfl rfl (.refl _)

theorem referenceFits (a d : Nat) (ha : a < 2^64) (hd : d < 2^64) :
    WellFormedV2 prog (query a d) ∧ ∀ o, BehaviorV2 prog (query a d) o ↔
      o = .returned ⟨.bool (decide (Positive.fits a d)),⟨[]⟩⟩ := by
  have run : RunsV2 prog (fun o => o = .returned ⟨.bool (decide (Positive.fits a d)),⟨[]⟩⟩)
      (pc 0 0 (base a d)) := by
    apply runsToV2_runsV2 (below none a d ha)
    by_cases lo : a < 214748364
    · rw [decide_eq_true lo,decide_eq_true (show Positive.fits a d from Or.inl lo)]
      exact ⟨6,rfl⟩
    rw [decide_eq_false lo]
    apply runsToV2_runsV2 (equal none a d ha)
    by_cases eq : a = 214748364
    · rw [decide_eq_true eq,show decide (Positive.fits a d) = decide (d ≤ 7) by
        apply Bool.eq_iff_iff.mpr; simp [Positive.fits,eq]]
      apply runsToV2_runsV2 (lastDigit none a d hd)
      exact ⟨6,rfl⟩
    rw [decide_eq_false eq,decide_eq_false (show ¬ Positive.fits a d by
      unfold Positive.fits; omega)]
    exact ⟨8,rfl⟩
  obtain ⟨safe,ret⟩ := wellFormed_and_behaviorV2_of_runsV2 (entry a d ha hd) run
  refine ⟨safe,fun _ => ⟨behaviorV2_eq_of_runsV2 (entry a d ha hd) run,?_⟩⟩
  rintro rfl
  exact ret

/-- The two compiled functions make the same decision, even though only
    the production helper computes the sum before checking the bound. -/
theorem agreement (a d : Nat) (ha : a ≤ upper) (hd : d < 10) (ok : Bool) (v : Val) :
    (BehaviorV2 prog (query a d) (.returned ⟨.bool ok,⟨[]⟩⟩) ∧
      BehaviorV2 Mir.prog (Mir.query a d) (.returned ⟨v,⟨[]⟩⟩)) ↔
    ok = decide (10*a+d ≤ upper) ∧
      v = (if ok then success (10*(a:Int)+d) else .optionVal none) := by
  have small : a < 2^64 := by unfold upper at ha; omega
  rw [(referenceFits a d small (by omega)).2, (appendDigit a d ha hd).2]
  by_cases h : Positive.fits a d
  · cases ok <;> simp [output,h,(guard a d hd).mp h]
  · have over := mt (guard a d hd).mpr h
    cases ok <;> simp [output,h,over]

#print axioms referenceFits
#print axioms agreement
end
end Occura.Positive.Mir.Reference
