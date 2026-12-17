import MonthCall
open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp Occura.Date Occura.Mir
namespace Occura.Valid
noncomputable section
set_option maxHeartbeats 5000000
set_option maxRecDepth 8192
abbrev result (b : Bool) := fun o => o = TerminalOut.returned ⟨.bool b,⟨[]⟩⟩
abbrev init (c : Option FrameState) (y : Int) (m d : Nat) :=
  state c 0 0 (initLocalsLoop Captured.body_2 [val y,byte m,byte d] 0 Captured.body_2.locals)

theorem init_ok (y : Int) (m d : Nat) (hm : m < 256) (hd : d < 256) :
    initStateV2 p {args := [val y,byte m,byte d]} = .ok (init none y m d) := by
  have hc : checkArgsMatchV2 [val y,byte m,byte d] [signed,unsigned,unsigned] = true :=
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,checkYear y,
      checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,checkMonth m hm,
        checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,checkMonth d hd,rfl⟩⟩⟩
  exact initStateV2_ok_of (p := p) (q := {args := [val y,byte m,byte d]})
    (body := Captured.body_2) rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl hc rfl rfl

abbrev bb0 := Captured.body_2.basicBlocks.get ⟨0,by decide⟩

theorem enter (c : Option FrameState) (y : Int) (m d : Nat) (hm : m < 256) :
    To (root c) (init c y m d) (inner c (val y) m (byte d)) := by
  let ls := base (val y) (byte m) (byte d)
  let before := ls.set 6 dead
  let copied := before.set 5 (slot y)
  let live := ls.set 5 (slot y)
  let args := live.set 6 (put (byte m))
  refine advance 2 (state c 0 2 before) (by cases c <;> rfl) ?_
  have cy : evalStepV2 (entryProgForBody Captured.program (root c)) (state c 0 2 before) = .step (state c 0 3 copied) :=
    evalStepV2_assign_local_callers
      (f := ParserFrame.frame (context c) 0 2 before) (body := Captured.body_2)
      (bb := bb0) (lid := 5) (ty := ty) (rv := .use (.copy ⟨1,[]⟩))
      (l1 := before) (l2 := copied) (v := val y)
      (m1 := entryMemory) (m2 := entryMemory) (by cases c <;> rfl) rfl rfl rfl rfl
      (writePlaceDestV2_immediate_ok (checkYear y) (oldOpt := none) rfl rfl) rfl
  refine .step cy (advance 1 (state c 0 4 live) (by cases c <;> rfl) ?_)
  have cm : evalStepV2 (entryProgForBody Captured.program (root c)) (state c 0 4 live) = .step (state c 0 5 args) :=
    evalStepV2_assign_local_callers
      (f := ParserFrame.frame (context c) 0 4 live) (body := Captured.body_2)
      (bb := bb0) (lid := 6) (ty := unsigned) (rv := .use (.copy ⟨2,[]⟩))
      (l1 := live) (l2 := args) (v := byte m)
      (m1 := entryMemory) (m2 := entryMemory) (by cases c <;> rfl) rfl rfl rfl rfl
      (writePlaceDestV2_immediate_ok (checkMonth m hm) (oldOpt := none) rfl rfl) rfl
  refine .step cm (.step ?_ (.refl _))
  have hc : checkArgsMatchV2 [val y,byte m] [ty,unsigned] = true :=
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,checkYear y,
      checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,checkMonth m hm,rfl⟩⟩
  exact evalStepV2_call_ok_imm (body := Captured.body_2) (calleeBody := Captured.body_1)
    (bb := bb0) (frame := ParserFrame.frame (context c) 0 5 args) (callee := 1)
    (args := [.move ⟨5,[]⟩, .move ⟨6,[]⟩])
    (dst := ⟨4,[]⟩) (t := 1) (dstTy := Captured.ty_4) (retTy := Captured.ty_4)
    (typedArgs := [(ty,val y),(unsigned,byte m)]) (vals := [val y,byte m]) (locals1 := ls)
    (calleeLocals := initLocalsLoop Captured.body_1 [val y,byte m] 0 Captured.body_1.locals)
    (mem1 := entryMemory) (v := none) (u := .continue_)
    (by cases c <;> rfl) rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl hc rfl rfl rfl rfl rfl rfl

/-- Keep both caller frames while checking the leap-year callee. -/
theorem leapMonth (c : Option FrameState) (y : Int) (hy : fits y) (d : Val) :
    To (root c) (inner c (val y) 2 d) (resume c (val y) (byte 2) d (expected y 2)) := by
  let tailFrames := outer c (val y) (byte 2) d :: (context c).callers
  let dst : Option Place := some ⟨4,[]⟩
  refine runsToV2_trans (invoke y (root c) dst (some 1) tailFrames) ?_
  refine runsToV2_trans (execute (root c) (caller y dst (some 1)) tailFrames y hy) ?_
  refine advance 7 _ ?_ (.refl _)
  unfold expected Civil.length
  cases c <;> cases Gregorian.leapTest y <;> rfl

theorem possible (y : Int) (m : Nat) (h : 1 ≤ m ∧ m ≤ 12) :
    lengthCase (Civil.length y m) := by
  have cases : m = 1 ∨ m = 2 ∨ m = 3 ∨ m = 4 ∨ m = 5 ∨ m = 6 ∨
      m = 7 ∨ m = 8 ∨ m = 9 ∨ m = 10 ∨ m = 11 ∨ m = 12 := by omega
  unfold lengthCase Civil.length
  rcases cases with rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl <;>
    cases Gregorian.leapTest y <;> decide

local instance (y : Int) (m d : Nat) : Decidable (Civil.valid y m d) := by
  unfold Civil.valid
  infer_instance

/-- Compose all three captured functions. An Err skips the guard and
    returns false. Ok checks both bounds on the day. -/
theorem validate (c : Option FrameState) (y : Int) (hy : fits y) (m d : Nat) (hm : m < 256) (hd : d < 256) :
    To (root c) (init c y m d) (done c (val y) (byte m) (byte d) (decide (Civil.valid y m d))) := by
  apply runsToV2_trans (enter c y m d hm)
  have month : To (root c) (inner c (val y) m (byte d))
      (resume c (val y) (byte m) (byte d) (expected y m)) := by
    by_cases h : m = 2
    · subst m
      exact leapMonth c y hy _
    · exact simple c _ _ _ _ hm h
  apply runsToV2_trans month
  by_cases good : 1 ≤ m ∧ m ≤ 12
  · have yes : decide (Civil.valid y m d) = decide (1 ≤ d ∧ d ≤ Civil.length y m) := by
      simp [Civil.valid,good.1,good.2]
    rw [yes,expected,ite_eq_left good]
    exact bounds c _ _ _ _ hd (possible y m good)
  · have no : ¬Civil.valid y m d := fun h => good ⟨h.1,h.2.1⟩
    rw [decide_eq_false no,expected,ite_eq_right good]
    exact advance 8 _ (by cases c <;> rfl) (.refl _)

/-- The actual captured validator returns exactly Gregorian membership for
    every signed year and both full byte domains, with no fault or other outcome. -/
theorem is_valid_date (year : Int32) (month day : UInt8) :
    let q : Query := {args := [val year.toInt,byte month.toNat,byte day.toNat]}
    WellFormedV2 p q ∧ ∀ o, BehaviorV2 p q o ↔
      o = .returned ⟨.bool (decide (Civil.valid year.toInt month.toNat day.toNat)),⟨[]⟩⟩ := by
  have start := init_ok year.toInt month.toNat day.toNat month.toNat_lt day.toNat_lt
  have path := validate none year.toInt ⟨year.le_toInt,year.toInt_lt⟩ month.toNat day.toNat
    month.toNat_lt day.toNat_lt
  have run := runsToV2_runsV2 (post := result (decide (Civil.valid year.toInt month.toNat day.toNat))) path ⟨1,rfl⟩
  obtain ⟨safe, ret⟩ := wellFormed_and_behaviorV2_of_runsV2 start run
  refine ⟨safe, fun _ => ⟨behaviorV2_eq_of_runsV2 start run, ?_⟩⟩
  rintro rfl
  exact ret

end
end Occura.Valid
#print axioms Occura.Valid.is_valid_date
