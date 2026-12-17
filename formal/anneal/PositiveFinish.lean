import AppendDigit

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Positive.Mir.Finish
noncomputable section
open ParserFrame (put dead empty advance assign)
open Wide (val)
set_option maxRecDepth 8192
set_option maxHeartbeats 600000

abbrev body := Captured.body_2
abbrev ctx : ParserFrame.Context := ⟨2,2,none,none,[]⟩
abbrev prog := ParserFrame.prog ctx
abbrev pc := ParserFrame.state ctx
abbrev To := ParserFrame.To ctx
abbrev query (a : Nat) : Query := {args := [val a]}
abbrev base (a : Nat) := initLocalsLoop body [val a] 0 body.locals
abbrev unsigned := MirTy.int .i32 false
abbrev word (a : Nat) := Val.scalar ⟨.i32,false,BitVec.ofNat 128 a⟩

theorem entry (a : Nat) :
    initStateV2 prog (query a) = .ok (pc 0 0 (base a)) := by
  have hc : checkArgsMatchV2 [val a] [ty] = true :=
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,valid _,rfl⟩
  exact initStateV2_ok_of (p := prog) (q := query a)
    (body := body) rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl hc rfl rfl

theorem cast (a : Nat) (ha : a ≤ upper) :
    truncateBits .i32 (BitVec.ofNat 128 (bvOfInt 128 (decodeScalar (Wide.scalar a))).toNat) =
      BitVec.ofNat 128 a := by
  unfold upper at ha
  rw [Wide.decode _ (by unfold Wide.fits; omega),BitVec.ofNat_toNat]
  change truncateBits .i32 (bvOfInt 128 (Int.ofNat a)) = _
  apply BitVec.eq_of_toNat_eq
  rw [truncateBits_bvOfInt_ofNat_toNat,BitVec.toNat_ofNat]
  change a % 4294967296 = a % 2^128
  omega

abbrev first (a : Nat) := [empty,slot a,empty,empty,dead,dead]
abbrev flag (a : Nat) (b : Bool) := (first a).set 2 (put (.bool b))

abbrev location : Option FrameState → ParserFrame.Context
  | none => ctx
  | some f => ⟨3,2,some ⟨24,[]⟩,some 10,[f]⟩

abbrev atFrame (c : ParserFrame.Context) (cm : CallerMemory) (m : MemoryState) :=
  ParserFrame.stateWith cm m c

theorem checkZero (f : Option FrameState) (cm : CallerMemory) (m : MemoryState) (a : Nat) (ha : a ≤ upper) :
    ParserFrame.To (location f) (atFrame (location f) cm m 0 0 (base a)) (atFrame (location f) cm m 0 4 (flag a (decide (a = 0)))) := by
  unfold upper at ha
  have eq : evalBinOp .eq (val a) (val 0) = .ok (.bool (decide (a = 0))) := by
    unfold val
    delta evalBinOp
    dsimp only
    rw [ite_bool_false (by rfl),ite_bool_false (by rfl),
      Wide.decode _ (by unfold Wide.fits; omega),Wide.decode _ (by decide)]
    simp
    apply Bool.eq_iff_iff.mpr
    simp
  refine advance 2 (atFrame (location f) cm m 0 2 (first a)) (by cases f <;> rfl) ?_
  refine ParserFrame.assignWith (body := body) (old := none) (ty := ty) (dst := 3) (mid := first a)
    (final := (first a).set 3 (slot a)) (by cases f <;> rfl) (.use (copy 1)) (val a)
    (valid _) rfl rfl rfl rfl rfl rfl ?_
  refine ParserFrame.assignWith (body := body) (old := none) (ty := .bool) (dst := 2) (mid := first a)
    (final := flag a (decide (a = 0))) (by cases f <;> rfl) (.binaryOp .eq (.move ⟨3,[]⟩) (lit 0))
    (.bool (decide (a = 0))) rfl rfl rfl ?_ rfl rfl rfl (.refl _)
  delta evalRvalueV2
  dsimp only
  rw [show evalPrimitiveOperandV2 body.locals _ m (.move ⟨3,[]⟩) =
    .ok (val a,first a,m) from rfl]
  dsimp only
  rw [show evalPrimitiveOperandV2 body.locals (first a) m (lit 0) =
    .ok (val 0,first a,m) from rfl]
  dsimp only
  rw [eq]

abbrev someWord (a : Nat) := Val.optionVal (some (word a))

theorem emit (f : Option FrameState) (cm : CallerMemory) (m : MemoryState) (a : Nat) (ha : a ≤ upper) :
    ParserFrame.To (location f) (atFrame (location f) cm m 0 4 (flag a false)) (atFrame (location f) cm m 3 1 ((base a).set 0 (put (someWord a)))) := by
  let ls := [empty,slot a,empty,dead,empty,empty]
  let mid := ls.set 5 dead
  have ok : checkValV2 (word a) unsigned = true := by
    refine checkValV2_int_iff.mpr ⟨_,rfl,truncateBits_of_toNat_lt ?_⟩
    rw [BitVec.toNat_ofNat]
    change a % 2^128 < 4294967296
    unfold upper at ha
    omega
  refine advance 4 (atFrame (location f) cm m 2 3 ls) (by cases f <;> rfl) ?_
  refine ParserFrame.assignWith (body := body) (old := none) (ty := ty) (dst := 5) (mid := ls)
    (final := ls.set 5 (slot a)) (by cases f <;> rfl) (.use (copy 1)) (val a) (valid _) rfl rfl rfl rfl rfl rfl ?_
  refine ParserFrame.assignWith (body := body) (old := none) (ty := unsigned) (dst := 4) (mid := ls)
    (final := ls.set 4 (put (word a))) (by cases f <;> rfl) (.cast .intToInt (.move ⟨5,[]⟩) unsigned)
    (word a) ok rfl rfl ?_ rfl rfl rfl ?_
  · unfold word
    rw [← cast a ha]
    rfl
  refine advance 1 (atFrame (location f) cm m 2 6 (mid.set 4 (put (word a)))) (by cases f <;> rfl) ?_
  refine ParserFrame.assignWith (body := body) (old := none) (ty := .option unsigned) (dst := 0) (mid := mid)
    (final := mid.set 0 (put (someWord a))) (by cases f <;> rfl)
    (.aggregateOption 1 unsigned (some (.move ⟨4,[]⟩))) (someWord a) ok
    rfl rfl ?_ rfl rfl rfl ?_
  · change (if false || !checkValV2 (word a) unsigned then
      Except.error FaultKind.unsupported else .ok (someWord a,mid,m)) = _
    rw [ok]
    rfl
  exact advance 3 _ (by cases f <;> rfl) (.refl _)

def result (a : Nat) := if a = 0 then Val.optionVal none else someWord a

theorem positiveFinish (a : Nat) (ha : a ≤ upper) :
    WellFormedV2 prog (query a) ∧ ∀ o, BehaviorV2 prog (query a) o ↔
      o = .returned ⟨result a,⟨[]⟩⟩ := by
  have run : RunsV2 prog (fun o => o = .returned ⟨result a,⟨[]⟩⟩)
      (pc 0 0 (base a)) := by
    apply runsToV2_runsV2 (checkZero none ⟨[]⟩ entryMemory a ha)
    unfold result
    by_cases zero : a = 0
    · rw [decide_eq_true zero,ite_eq_left zero]
      exact ⟨6,rfl⟩
    rw [decide_eq_false zero,ite_eq_right zero]
    exact runsToV2_runsV2 (emit none ⟨[]⟩ entryMemory a ha) ⟨1,rfl⟩
  obtain ⟨safe,ret⟩ := wellFormed_and_behaviorV2_of_runsV2 (entry a) run
  refine ⟨safe,fun _ => ⟨behaviorV2_eq_of_runsV2 (entry a) run,?_⟩⟩
  rintro rfl
  exact ret

def decode : Val → Option Nat
  | .optionVal (some (.scalar s)) => some (decodeScalar s).toNat
  | _ => none

theorem exactResult (a : Nat) (ha : a ≤ upper) :
    decode (result a) = if 0 < a then some a else none := by
  by_cases zero : a = 0
  · subst a; rfl
  rw [result,ite_eq_right zero,ite_eq_left (by omega)]
  unfold upper at ha
  simp only [decode,decodeScalar_unsigned,BitVec.toNat_ofNat]
  change some ((a % 2^128) % 4294967296) = some a
  congr 1
  omega

#print axioms positiveFinish
end
end Occura.Positive.Mir.Finish
