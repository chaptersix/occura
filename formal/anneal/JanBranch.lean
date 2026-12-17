import JanOps
import Scalar
import Captured
import Anneal.MirWp.V2StepShield

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Jan
noncomputable section
set_option maxHeartbeats 180000
set_option maxRecDepth 16384

/-- The four-body date conversion and eleven-body parser captures place jan
    at different indices. The Rust replay checks every selected path and index. -/
abbrev parserCapture := Captured.program.bodies.length = 11
abbrev index := if parserCapture then 3 else 2
abbrev body := if parserCapture then Captured.body_3 else Captured.body_2

/-- The captured body runs alone or with date conversion or parsing suspended. -/
inductive Context where
  | standalone
  | nested (caller : FrameState) (destination : Place) (resume : BasicBlockId)

abbrev prog (ctx : Context) := entryProgForBody Captured.program
  (match ctx with | .standalone => index | .nested .. => if parserCapture then 8 else 3)

abbrev callers : Context → List FrameState
  | .standalone => []
  | .nested f _ _ => [f]

abbrev frame (ctx : Context) (b i : Nat) (ls : List LocalSlot) : FrameState :=
  ⟨index,b,i,ls,none,match ctx with | .standalone => none | .nested _ p _ => some p,
    match ctx with | .standalone => none | .nested _ _ t => some t⟩
abbrev empty := LocalSlot.immediate none
abbrev dead := LocalSlot.dead
abbrev put (v : Val) := LocalSlot.immediate (some v)
abbrev slot (x : Int) := put (Wide.val x)
abbrev init (y : Int) : List LocalSlot :=
  [empty,put (Mir.val y),dead,dead,dead,empty,dead,dead,dead,dead,
   dead,dead,dead,dead,dead,dead,dead,dead,empty,dead,
   dead,empty,empty,empty,empty,empty,dead,dead,empty,empty,
   empty,empty,empty,dead,dead,empty,empty,empty,empty,empty,dead,empty]
abbrev state (ctx : Context) (b i : Nat) (ls : List LocalSlot) :=
  stackStateV2 (frame ctx b i ls :: callers ctx) ⟨[]⟩ entryMemory
abbrev To (ctx : Context) := RunsToV2 (prog ctx)

variable (ctx : Context)

def walk (ctx : Context) : Nat → State → Option State
  | 0, s => some s
  | n+1, s => match evalStepV2 (prog ctx) s with
    | .step t => walk ctx n t
    | _ => none

theorem advance {s u : State} (n : Nat) (t : State)
    (steps : walk ctx n s = some t) (next : To ctx t u) : To ctx s u := by
  induction n generalizing s with
  | zero => simp [walk] at steps; exact steps.symm ▸ next
  | succ n ih =>
    rw [walk] at steps
    cases h : evalStepV2 (prog ctx) s <;> rw [h] at steps
    · exact .step h (ih steps)
    all_goals contradiction

theorem assign {ty : MirTy} {b i dst : Nat} {ls mid final : List LocalSlot}
    {u : State}
    (rv : Rvalue) (x : Val) (valid : checkValV2 x ty = true)
    (lookup : (Trusted.MirSemantics.getElem? body.basicBlocks b).bind
      (fun bb => Trusted.MirSemantics.getElem? bb.statements i) = some (.assign ⟨dst,[]⟩ rv))
    (typeOk : placeStaticTyV2 body.locals ⟨dst,[]⟩ = some ty)
    (rhs : evalRvalueV2 body.locals ls entryMemory ty rv [] =
       .ok (x, mid, entryMemory))
    (live : Trusted.MirSemantics.getElem? mid dst = some empty)
    (write : setElem? mid dst (put x) = some final)
    (haz : checkAssignCopyHazardV2 body.locals ls entryMemory
       (.local dst) ty rv = .ok ())
    (later : To ctx (state ctx b (i+1) final) u) : To ctx (state ctx b i ls) u := by
  cases he : Trusted.MirSemantics.getElem? body.basicBlocks b with
  | none => simp [he] at lookup
  | some bb =>
    simp only [he, Option.bind_some] at lookup
    exact .step (evalStepV2_assign_local_callers (f := frame ctx b i ls)
      (body := body) (l1 := mid) (l2 := final) (v := x)
      (m1 := entryMemory) (m2 := entryMemory) rfl he lookup typeOk rhs
      (writePlaceDestV2_immediate_ok valid live write) haz) later
abbrev beforeSub (y : Int) := (((init y).set 2 empty).set 3 (slot y)).set 4 dead

theorem widen (y : Int) (hy : Mir.fits y) :
    To ctx (state ctx 0 0 (init y)) (state ctx 0 6 (beforeSub y)) := by
  refine advance ctx 3 (state ctx 0 3 ((((init y).set 2 empty).set 3 empty).set 4 empty)) (by cases ctx <;> rfl) ?_
  let ls := (((init y).set 2 empty).set 3 empty).set 4 empty
  refine assign ctx (ty := .int .i32 true) (dst := 4) (mid := ls) (final := ls.set 4 (put (Mir.val y)))
    (.use (.copy ⟨1,[]⟩)) (Mir.val y) (checkValV2_int_iff.mpr ⟨_,rfl,truncateBits_idem _ _⟩)
    rfl rfl rfl rfl rfl rfl ?_
  refine assign ctx (ty := .int .i64 true) (dst := 3) (mid := ls) (final := ls.set 3 (slot y))
    (.cast .intToInt (.move ⟨4,[]⟩) (.int .i64 true)) (Wide.val y)
    (checkValV2_int_iff.mpr ⟨_,rfl,truncateBits_idem _ _⟩) rfl rfl ?_ rfl rfl rfl ?_
  case refine_2 => exact advance ctx 1 (state ctx 0 6 (beforeSub y)) (by cases ctx <;> rfl) (.refl _)
  let x := bvOfInt 128 (decodeScalar (Mir.scalar y))
  have eq : BitVec.ofNat 128 x.toNat = bvOfInt 128 y := by
    unfold x
    rw [Mir.decode y hy, BitVec.ofNat_toNat]
    rfl
  unfold Wide.val Wide.scalar
  rw [← eq]
  rfl

abbrev i64 := MirTy.int .i64 true
abbrev pair := MirTy.tuple [i64,.bool]
abbrev result (x : Int) := Val.tuple [Wide.val x,.bool false]
abbrev one := Operand.constant ⟨i64,.scalar (BitVec.ofNat 128 1)⟩
theorem valid (x : Int) : checkValV2 (Wide.val x) i64 = true :=
  checkValV2_int_iff.mpr ⟨_,rfl,truncateBits_idem _ _⟩

theorem validPair (x : Int) : checkValV2 (result x) pair = true := by
  change checkValV2 (Wide.val x) i64 && true = true
  rw [valid]
  rfl

abbrev afterSub (y : Int) := (beforeSub y).set 5 (put (result (y-1)))
abbrev asserted (y : Int) := (afterSub y).set 5 (.partialTuple [some (Wide.val (y-1)),none])
theorem subtract (year : Int32) :
    let y := year.toInt
    To ctx (state ctx 0 6 (beforeSub y)) (state ctx 1 0 (asserted y)) := by
  let y := year.toInt
  refine assign ctx (ty := pair) (dst := 5) (mid := beforeSub y) (final := afterSub y)
    (.binaryOp .subWithOverflow (.copy ⟨3,[]⟩) one) (result (y-1)) (validPair _)
    rfl rfl ?_ rfl rfl rfl ?_
  · have op := (Wide.january year).1
    unfold Wide.checkedResult at op
    have left : evalPrimitiveOperandV2 body.locals (beforeSub y) entryMemory (.copy ⟨3,[]⟩) =
      .ok (Wide.val y,beforeSub y,entryMemory) := rfl
    have right : evalPrimitiveOperandV2 body.locals (beforeSub y) entryMemory one =
      .ok (Wide.val 1,beforeSub y,entryMemory) := rfl
    delta evalRvalueV2
    dsimp only
    rw [left]
    dsimp only
    rw [right]
    dsimp only
    rw [op]
  · exact advance ctx 1 (state ctx 1 0 (asserted y)) (by cases ctx <;> rfl) (.refl _)

abbrev yearVal (y : Int) := put (Mir.val y)
abbrev preTest (y : Int) : List LocalSlot :=
  [empty,yearVal y,slot (y-1),dead,dead,empty,empty,empty,empty,dead,
   dead,dead,dead,dead,dead,dead,dead,dead,empty,dead,
   dead,empty,empty,empty,empty,empty,dead,dead,empty,empty,
   empty,empty,empty,dead,dead,empty,empty,empty,empty,empty,dead,empty]
abbrev tested (y : Int) (p : Bool) := (preTest y).set 7 (put (.bool p))

abbrev zero := Operand.constant ⟨.int .i32 true,.scalar (BitVec.ofNat 128 0)⟩
theorem greater {ls mid : List LocalSlot} {n : Nat} (y : Int) (hy : Mir.fits y)
    (left : evalPrimitiveOperandV2 body.locals ls entryMemory (.move ⟨n,[]⟩) =
      .ok (Mir.val y,mid,entryMemory))
    (right : evalPrimitiveOperandV2 body.locals mid entryMemory zero =
      .ok (Mir.val 0,mid,entryMemory)) :
    evalRvalueV2 body.locals ls entryMemory .bool (.binaryOp .gt (.move ⟨n,[]⟩) zero) =
      .ok (.bool (decide (0 < y)),mid,entryMemory) := by
  delta evalRvalueV2
  dsimp only
  rw [left]
  dsimp only
  rw [right]
  dsimp only
  have h : evalBinOp .gt (Mir.val y) (Mir.val 0) = .ok (.bool (decide (0 < y))) := by
    have h1 := Mir.decode y hy
    have h2 := Mir.decode 0 (by decide)
    unfold Mir.val
    delta evalBinOp
    dsimp only
    rw [ite_bool_false (by rfl), ite_bool_false (by rfl), h1, h2]
  rw [h]

theorem testOne (y : Int) (hy : Mir.fits y) :
    To ctx (state ctx 1 0 (asserted y)) (state ctx 1 7 (tested y (decide (0 < y)))) := by
  let mid := (asserted y).set 5 empty
  refine assign ctx (ty := i64) (dst := 2) (mid := mid) (final := mid.set 2 (slot (y-1)))
    (.use (.move ⟨5,[.field 0 i64]⟩)) (Wide.val (y-1)) (valid _) rfl rfl rfl rfl rfl rfl ?_
  refine advance ctx 4 (state ctx 1 5 (preTest y)) (by cases ctx <;> rfl) ?_
  refine assign ctx (ty := .int .i32 true) (dst := 8) (mid := preTest y)
    (final := (preTest y).set 8 (yearVal y)) (.use (.copy ⟨1,[]⟩)) (Mir.val y)
    (checkValV2_int_iff.mpr ⟨_,rfl,truncateBits_idem _ _⟩) rfl rfl rfl rfl rfl rfl ?_
  exact assign ctx (ty := .bool) (dst := 7) (mid := preTest y) (final := tested y (decide (0 < y)))
    (.binaryOp .gt (.move ⟨8,[]⟩) zero) (.bool (decide (0 < y))) rfl rfl rfl
    (greater y hy rfl rfl) rfl rfl rfl (.refl _)

abbrev dividend (y : Int) := if 0 < y then y-1 else y
abbrev chosen (y k : Int) := ((preTest y).set 8 dead).set 6 (slot k)
theorem choose (y : Int) (hy : Mir.fits y) :
    To ctx (state ctx 1 7 (tested y (decide (0 < y)))) (state ctx 4 0 (chosen y (dividend y))) := by
  unfold dividend
  split
  next h =>
    rw [decide_eq_true h]
    let ls := (preTest y).set 8 dead
    refine advance ctx 2 (state ctx 2 1 ls) (by cases ctx <;> rfl) ?_
    refine assign ctx (ty := i64) (dst := 6) (mid := ls) (final := chosen y (y-1))
      (.use (.copy ⟨2,[]⟩)) (Wide.val (y-1)) (valid _) rfl rfl rfl rfl rfl rfl ?_
    exact advance ctx 1 (state ctx 4 0 (chosen y (y-1))) (by cases ctx <;> rfl) (.refl _)
  next h =>
    rw [decide_eq_false h]
    let ls := ((preTest y).set 8 dead).set 9 empty
    refine advance ctx 3 (state ctx 3 2 ls) (by cases ctx <;> rfl) ?_
    refine assign ctx (ty := .int .i32 true) (dst := 9) (mid := ls)
      (final := ls.set 9 (yearVal y)) (.use (.copy ⟨1,[]⟩)) (Mir.val y)
      (checkValV2_int_iff.mpr ⟨_,rfl,truncateBits_idem _ _⟩) rfl rfl rfl rfl rfl rfl ?_
    refine assign ctx (ty := i64) (dst := 6) (mid := ls) (final := ls.set 6 (slot y))
      (.cast .intToInt (.move ⟨9,[]⟩) i64) (Wide.val y) (valid _) rfl rfl ?_ rfl rfl rfl ?_
    · have eq : BitVec.ofNat 128 (bvOfInt 128 (decodeScalar (Mir.scalar y))).toNat =
          bvOfInt 128 y := by rw [Mir.decode y hy, BitVec.ofNat_toNat]; rfl
      unfold Wide.val Wide.scalar
      rw [← eq]
      rfl
    · exact advance ctx 2 (state ctx 4 0 (chosen y y)) (by cases ctx <;> rfl) (.refl _)

abbrev second (y : Int) :=
  ((((chosen y (dividend y)).set 7 dead).set 10 empty).set 11 empty).set 12 empty
abbrev correction (y : Int) : Int := if 0 < y then 0 else 1
abbrev ready (y : Int) := ((second y).set 12 dead).set 10 (slot (correction y))

theorem adjust (y : Int) (hy : Mir.fits y) :
    To ctx (state ctx 4 0 (chosen y (dividend y))) (state ctx 7 0 (ready y)) := by
  refine advance ctx 4 (state ctx 4 4 (second y)) (by cases ctx <;> rfl) ?_
  refine assign ctx (ty := .int .i32 true) (dst := 12) (mid := second y)
    (final := (second y).set 12 (yearVal y)) (.use (.copy ⟨1,[]⟩)) (Mir.val y)
    (checkValV2_int_iff.mpr ⟨_,rfl,truncateBits_idem _ _⟩) rfl rfl rfl rfl rfl rfl ?_
  refine assign ctx (ty := .bool) (dst := 11) (mid := second y)
    (final := (second y).set 11 (put (.bool (decide (0 < y)))))
    (.binaryOp .gt (.move ⟨12,[]⟩) zero) (.bool (decide (0 < y))) rfl rfl rfl
    (greater y hy rfl rfl) rfl rfl rfl ?_
  refine advance ctx 4 (state ctx 7 0 (ready y)) ?_ (.refl _)
  unfold ready correction
  split
  next h => rw [decide_eq_true h]; cases ctx <;> rfl
  next h => rw [decide_eq_false h]; cases ctx <;> rfl

/-- From the captured entry to the join after both signed comparisons. -/
theorem branches (year : Int32) :
    let y := year.toInt
    To ctx (state ctx 0 0 (init y)) (state ctx 7 0 (ready y)) := by
  let y := year.toInt
  have hy : Mir.fits y := ⟨year.le_toInt,year.toInt_lt⟩
  exact runsToV2_trans (widen ctx y hy) (runsToV2_trans (subtract ctx year)
    (runsToV2_trans (testOne ctx y hy) (runsToV2_trans (choose ctx y hy) (adjust ctx y hy))))

#print axioms branches
end
end Occura.Jan
