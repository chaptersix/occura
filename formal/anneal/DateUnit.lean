import Month
import Scalar
import Anneal.MirWp.V2StepShield

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp Occura.Mir
namespace Occura.Date
noncomputable section
set_option maxHeartbeats 400000
set_option maxRecDepth 8192

abbrev prog := entryProgForBody Captured.program 1
abbrev signed := MirTy.int .i32 true
abbrev unsigned := MirTy.int .i8 false

theorem checkYear (y : Int) : checkValV2 (val y) signed = true :=
  checkValV2_int_iff.mpr ⟨_,rfl,truncateBits_idem _ _⟩

theorem checkMonth (m : Nat) (h : m < 256) : checkValV2 (byte m) unsigned = true := by
  refine checkValV2_int_iff.mpr ⟨_, rfl, truncateBits_of_toNat_lt ?_⟩
  rw [BitVec.toNat_ofNat]
  change m % 2^128 < 256
  omega

theorem initialized (y : Int) (m : Nat) (h : m < 256) :
    initStateV2 prog {args := [val y,byte m]} = .ok (entry (val y) m) := by
  have hc : checkArgsMatchV2 [val y,byte m] [signed,unsigned] = true :=
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,checkYear y,
      checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,checkMonth m h,rfl⟩⟩
  exact initStateV2_ok_of (p := prog) (q := {args := [val y,byte m]})
    (body := Captured.body_1) rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl hc rfl rfl

abbrev body := Captured.body_0
abbrev ty := MirTy.int .i32 true
abbrev empty := LocalSlot.immediate none
abbrev dead := LocalSlot.dead
abbrev slot (x : Int) := LocalSlot.immediate (some (val x))
abbrev flag (b : Bool) := LocalSlot.immediate (some (.bool b))

abbrev frame (b i : Nat) (ls : List LocalSlot) : FrameState :=
  ⟨0,b,i,ls,none,some ⟨4,[]⟩,some 5⟩
abbrev stack (callers : List FrameState) (b i : Nat) (ls : List LocalSlot) :=
  stackStateV2 (frame b i ls :: callers) ⟨[]⟩ entryMemory
abbrev To (id : Nat) (s t : State) := RunsToV2 (entryProgForBody Captured.program id) s t

/-- Replay straight-line Profile v2 steps with the caller frame preserved. -/
def walk (id : Nat) : Nat → State → Option State
  | 0, s => some s
  | n+1, s => match evalStepV2 (entryProgForBody Captured.program id) s with
    | .step t => walk id n t
    | _ => none

theorem advance {id : Nat} {s u : State} (n : Nat) (t : State)
    (steps : walk id n s = some t) (next : To id t u) : To id s u := by
  induction n generalizing s with
  | zero => simp [walk] at steps; exact steps.symm ▸ next
  | succ n ih =>
    rw [walk] at steps
    cases h : evalStepV2 (entryProgForBody Captured.program id) s <;> rw [h] at steps
    · exact .step h (ih steps)
    all_goals contradiction

theorem assign {id : Nat} {b i dst : Nat} {ls mid final : List LocalSlot}
    {cs : List FrameState} {u : State}
    (rv : Rvalue) (x : Int)
    (lookup : (Trusted.MirSemantics.getElem? body.basicBlocks b).bind
      (fun bb => Trusted.MirSemantics.getElem? bb.statements i) = some (.assign ⟨dst,[]⟩ rv))
    (typeOk : placeStaticTyV2 body.locals ⟨dst,[]⟩ = some ty)
    (rhs : evalRvalueV2 body.locals ls entryMemory ty rv [] =
       .ok (val x, mid, entryMemory))
    (live : Trusted.MirSemantics.getElem? mid dst = some empty)
    (write : setElem? mid dst (slot x) = some final)
    (haz : checkAssignCopyHazardV2 body.locals ls entryMemory
       (.local dst) ty rv = .ok ())
    (later : To id (stack cs b (i+1) final) u) : To id (stack cs b i ls) u := by
  cases he : Trusted.MirSemantics.getElem? body.basicBlocks b with
  | none => simp [he] at lookup
  | some bb =>
    simp only [he, Option.bind_some] at lookup
    exact .step (evalStepV2_assign_local_callers (f := frame b i ls)
      (body := body) (l1 := mid) (l2 := final) (v := val x)
      (m1 := entryMemory) (m2 := entryMemory) rfl he lookup typeOk rhs
      (writePlaceDestV2_immediate_ok (checkYear x) live write) haz) later
theorem rhsRem {ls mid : List LocalSlot} {k : Nat} {y d : Int} {c : ConstOperand}
    (left : evalPrimitiveOperandV2 body.locals ls entryMemory (.move ⟨k,[]⟩) =
      .ok (val y,mid,entryMemory))
    (right : evalPrimitiveOperandV2 body.locals mid entryMemory (.constant c) =
      .ok (val d,mid,entryMemory))
    (op : evalBinOp .rem (val y) (val d) = .ok (val (y.tmod d))) :
    evalRvalueV2 body.locals ls entryMemory ty (.binaryOp .rem (.move ⟨k,[]⟩) (.constant c)) =
      .ok (val (y.tmod d),mid,entryMemory) := by
  delta evalRvalueV2
  dsimp only
  rw [left]
  dsimp only
  rw [right]
  dsimp only
  rw [op]

abbrev start (y : Int) : List LocalSlot :=
  [empty, slot y, empty, empty, empty, empty, empty, empty, empty,
   dead, dead, dead, empty, empty, empty, empty, dead, dead, empty, empty, empty, empty]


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
theorem execute (id : Nat) (caller : FrameState) (rest : List FrameState) (y : Int) (hy : fits y) :
    To id (stack (caller :: rest) 0 0 (initLocalsLoop body [val y] 0 body.locals))
       (stack (caller :: rest) 12 1 ((first y).set 0 (flag (Gregorian.leapTest y)))) := by
  unfold Occura.Gregorian.leapTest
  refine advance 3 (stack (caller :: rest) 0 3 (start y)) rfl ?_
  refine assign (dst := 4) (mid := start y) (final := (start y).set 4 (slot y))
    (.use (.copy ⟨1,[]⟩)) y rfl rfl rfl rfl rfl rfl ?_
  refine advance 6 (stack (caller :: rest) 2 0 ((start y).set 4 (slot y))) rfl ?_
  refine assign (dst := 3) (mid := start y) (final := (start y).set 3 (slot (y.tmod 4)))
    (.binaryOp .rem (.move ⟨4,[]⟩) (.constant (arg 4))) (y.tmod 4) rfl rfl
    (rhsRem (y := y) (d := 4) rfl rfl (rem y 4 hy (by decide) (by decide))) rfl rfl rfl ?_
  refine advance 2 (stack (caller :: rest) 2 3 ((start y |>.set 4 dead).set 2 (flag (cmp (y.tmod 4) == 0)))) rfl ?_
  unfold cmp
  rw [decode _ (fitRem y 4 (by decide) (by decide))]
  cases h4 : (y.tmod 4 == 0) with
  | false =>
    refine advance 5 (stack (caller :: rest) 12 1 ((first y).set 0 (flag false))) rfl ?_
    exact .refl _
  | true =>
    refine advance 5 (stack (caller :: rest) 3 4 (second y)) rfl ?_
    refine assign (dst := 11) (mid := second y) (final := (second y).set 11 (slot y))
      (.use (.copy ⟨1,[]⟩)) y rfl rfl rfl rfl rfl rfl ?_
    refine advance 6 (stack (caller :: rest) 6 0 ((second y).set 11 (slot y))) rfl ?_
    refine assign (dst := 10) (mid := second y) (final := (second y).set 10 (slot (y.tmod 100)))
      (.binaryOp .rem (.move ⟨11,[]⟩) (.constant (arg 100))) (y.tmod 100) rfl rfl
      (rhsRem (y := y) (d := 100) rfl rfl (rem y 100 hy (by decide) (by decide))) rfl rfl rfl ?_
    refine advance 2 (stack (caller :: rest) 6 3 (((second y).set 11 dead).set 9 (flag (cmp (y.tmod 100) != 0)))) rfl ?_
    unfold cmp
    rw [decode _ (fitRem y 100 (by decide) (by decide))]
    cases h100 : (y.tmod 100 != 0) with
    | true =>
      refine advance 7 (stack (caller :: rest) 12 1 ((first y).set 0 (flag true))) rfl ?_
      exact .refl _
    | false =>
      refine advance 4 (stack (caller :: rest) 8 3 (third y)) rfl ?_
      refine assign (dst := 17) (mid := third y) (final := (third y).set 17 (slot y))
        (.use (.copy ⟨1,[]⟩)) y rfl rfl rfl rfl rfl rfl ?_
      refine advance 6 (stack (caller :: rest) 10 0 ((third y).set 17 (slot y))) rfl ?_
      refine assign (dst := 16) (mid := third y) (final := (third y).set 16 (slot (y.tmod 400)))
        (.binaryOp .rem (.move ⟨17,[]⟩) (.constant (arg 400))) (y.tmod 400) rfl rfl
        (rhsRem (y := y) (d := 400) rfl rfl (rem y 400 hy (by decide) (by decide))) rfl rfl rfl ?_
      refine advance 7 (stack (caller :: rest) 12 1 ((first y).set 0 (flag (cmp (y.tmod 400) == 0)))) rfl ?_
      unfold cmp
      rw [decode _ (fitRem y 400 (by decide) (by decide))]
      exact .refl _

abbrev febLocals (y : Int) :=
  [empty,slot y,.immediate (some (byte 2)),empty,empty,empty,dead,dead]
abbrev caller (y : Int) (dest : Option Place) (ret : Option BasicBlockId) : FrameState := ⟨1,2,3,febLocals y,none,dest,ret⟩
abbrev bb2 := Captured.body_1.basicBlocks.get ⟨2,by decide⟩
abbrev temp (y : Int) (dest : Option Place) (ret : Option BasicBlockId) : FrameState :=
  ⟨1,2,3,(febLocals y).set 5 (slot y),none,dest,ret⟩

/-- Reconstruct the year argument from the outer frame, then enter the
    captured leap-year callee with its actual return destination. -/
theorem invoke (y : Int) (id : Nat) (dest : Option Place) (ret : Option BasicBlockId)
    (cs : List FrameState) :
    To id (stackStateV2 (⟨1,0,0,initLocalsLoop Captured.body_1 [val y,byte 2] 0 Captured.body_1.locals,none,dest,ret⟩ :: cs) ⟨[]⟩ entryMemory)
      (stack (caller y dest ret :: cs) 0 0 (initLocalsLoop body [val y] 0 body.locals)) := by
  refine advance 4 (stackStateV2 (⟨1,2,2,febLocals y,none,dest,ret⟩ :: cs) ⟨[]⟩ entryMemory) (by cases cs <;> rfl) ?_
  have copy : evalStepV2 (entryProgForBody Captured.program id) (stackStateV2 (⟨1,2,2,febLocals y,none,dest,ret⟩ :: cs) ⟨[]⟩ entryMemory) =
      .step (stackStateV2 (temp y dest ret :: cs) ⟨[]⟩ entryMemory) :=
    evalStepV2_assign_local_callers
      (f := ⟨1,2,2,febLocals y,none,dest,ret⟩) (body := Captured.body_1)
      (bb := bb2) (lid := 5) (ty := ty) (rv := .use (.copy ⟨1,[]⟩))
      (l1 := febLocals y) (l2 := (febLocals y).set 5 (slot y)) (v := val y)
      (m1 := entryMemory) (m2 := entryMemory) rfl rfl rfl rfl rfl
      (writePlaceDestV2_immediate_ok (checkYear y) (oldOpt := none) rfl rfl) rfl
  have chk : checkArgsMatchV2 [val y] [ty] = true :=
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,checkYear y,rfl⟩
  refine .step copy (.step ?_ (.refl _))
  exact evalStepV2_call_ok_imm (body := Captured.body_1) (calleeBody := body)
    (bb := bb2) (frame := temp y dest ret) (callee := 0) (args := [.move ⟨5,[]⟩])
    (dst := ⟨4,[]⟩) (t := 5) (dstTy := .bool) (retTy := .bool)
    (typedArgs := [(ty,val y)]) (vals := [val y]) (locals1 := febLocals y)
    (calleeLocals := initLocalsLoop body [val y] 0 body.locals)
    (mem1 := entryMemory) (v := none) (u := .continue_)
    rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl chk rfl rfl rfl rfl rfl rfl

theorem february (y : Int) (hy : fits y) :
    RunsV2 prog (fun o => o = .returned ⟨expected y 2,⟨[]⟩⟩) (entry (val y) 2) := by
  apply runsToV2_runsV2 (runsToV2_trans (invoke y 1 none none []) (execute 1 (caller y none none) [] y hy))
  refine runsV2_step (s' := febResume (val y) (Gregorian.leapTest y)) ?_ ⟨8, februaryTail y (val y)⟩
  cases Gregorian.leapTest y <;> rfl

/-- A complete run of the captured days_in_month entry, including the nested
    is_leap_year call for February and the error payload on invalid input. -/
theorem monthRuns (y : Int) (hy : fits y) (m : Nat) (hm : m < 256) :
    RunsV2 prog (fun o => o = .returned ⟨expected y m,⟨[]⟩⟩) (entry (val y) m) := by
  by_cases h : m = 2
  · subst m
    exact february y hy
  · exact ⟨12, nonFebruary y (val y) m hm h⟩

theorem days_in_month (year : Int32) (month : UInt8) :
    let q : Query := {args := [val year.toInt, byte month.toNat]}
    WellFormedV2 prog q ∧
      ∀ o, BehaviorV2 prog q o ↔
        o = .returned ⟨expected year.toInt month.toNat,⟨[]⟩⟩ := by
  have hm : month.toNat < 256 := month.toNat_lt
  have init := initialized year.toInt month.toNat hm
  have run := monthRuns year.toInt ⟨year.le_toInt,year.toInt_lt⟩ month.toNat hm
  obtain ⟨safe, ret⟩ := wellFormed_and_behaviorV2_of_runsV2 init run
  refine ⟨safe, fun _ => ⟨behaviorV2_eq_of_runsV2 init run, ?_⟩⟩
  rintro rfl
  exact ret

end
end Occura.Date

#print axioms Occura.Date.days_in_month
