import MonthCall
open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp Occura.Date Occura.Mir
namespace Occura.Valid
noncomputable section
set_option maxHeartbeats 5000000
set_option maxRecDepth 8192
abbrev init (y : Int) (m d : Nat) :=
  mkState 0 0 (initLocalsLoop Captured.body_2 [val y,byte m,byte d] 0 Captured.body_2.locals) 2

theorem init_ok (y : Int) (m d : Nat) (hm : m < 256) (hd : d < 256) :
    initStateV2 p {args := [val y,byte m,byte d]} = .ok (init y m d) := by
  have hc : checkArgsMatchV2 [val y,byte m,byte d] [signed,unsigned,unsigned] = true :=
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,checkYear y,
      checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,checkMonth m hm,
        checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,checkMonth d hd,rfl⟩⟩⟩
  exact initStateV2_ok_of (p := p) (q := {args := [val y,byte m,byte d]})
    (body := Captured.body_2) rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl hc rfl rfl

abbrev bb0 := Captured.body_2.basicBlocks.get ⟨0,by decide⟩

theorem enter (y : Int) (m d : Nat) (hm : m < 256) :
    To 2 (init y m d) (inner (val y) m (byte d)) := by
  let ls := base (val y) (byte m) (byte d)
  let before := ls.set 6 dead
  let copied := before.set 5 (slot y)
  let live := ls.set 5 (slot y)
  let args := live.set 6 (put (byte m))
  refine advance 2 (mkState 0 2 before 2) rfl ?_
  have cy : evalStepV2 p (mkState 0 2 before 2) = .step (mkState 0 3 copied 2) :=
    evalStepV2_assign_local_callers
      (f := ⟨2,0,2,before,none,none,none⟩) (body := Captured.body_2)
      (bb := bb0) (lid := 5) (ty := ty) (rv := .use (.copy ⟨1,[]⟩))
      (l1 := before) (l2 := copied) (v := val y)
      (m1 := entryMemory) (m2 := entryMemory) rfl rfl rfl rfl rfl
      (writePlaceDestV2_immediate_ok (checkYear y) (oldOpt := none) rfl rfl) rfl
  refine .step cy (advance 1 (mkState 0 4 live 2) rfl ?_)
  have cm : evalStepV2 p (mkState 0 4 live 2) = .step (mkState 0 5 args 2) :=
    evalStepV2_assign_local_callers
      (f := ⟨2,0,4,live,none,none,none⟩) (body := Captured.body_2)
      (bb := bb0) (lid := 6) (ty := unsigned) (rv := .use (.copy ⟨2,[]⟩))
      (l1 := live) (l2 := args) (v := byte m)
      (m1 := entryMemory) (m2 := entryMemory) rfl rfl rfl rfl rfl
      (writePlaceDestV2_immediate_ok (checkMonth m hm) (oldOpt := none) rfl rfl) rfl
  refine .step cm (.step ?_ (.refl _))
  have hc : checkArgsMatchV2 [val y,byte m] [ty,unsigned] = true :=
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,checkYear y,
      checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,checkMonth m hm,rfl⟩⟩
  exact evalStepV2_call_ok_imm (body := Captured.body_2) (calleeBody := Captured.body_1)
    (bb := bb0) (frame := ⟨2,0,5,args,none,none,none⟩) (callee := 1)
    (args := [.move ⟨5,[]⟩, .move ⟨6,[]⟩])
    (dst := ⟨4,[]⟩) (t := 1) (dstTy := Captured.ty_4) (retTy := Captured.ty_4)
    (typedArgs := [(ty,val y),(unsigned,byte m)]) (vals := [val y,byte m]) (locals1 := ls)
    (calleeLocals := initLocalsLoop Captured.body_1 [val y,byte m] 0 Captured.body_1.locals)
    (mem1 := entryMemory) (v := none) (u := .continue_)
    rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl hc rfl rfl rfl rfl rfl rfl

/-- Keep both caller frames while checking the leap-year callee. -/
theorem leapMonth (y : Int) (hy : fits y) (d : Val) :
    To 2 (inner (val y) 2 d) (resume (val y) (byte 2) d (expected y 2)) := by
  let tailFrames := [outer (val y) (byte 2) d]
  let dst : Option Place := some ⟨4,[]⟩
  refine runsToV2_trans (invoke y 2 dst (some 1) tailFrames) ?_
  refine runsToV2_trans (execute 2 (caller y dst (some 1)) tailFrames y hy) ?_
  refine advance 7 _ ?_ (.refl _)
  unfold expected Civil.length
  cases Gregorian.leapTest y <;> rfl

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
    returns false. Ok reads the payload through a checked shared reference. -/
theorem validate (y : Int) (hy : fits y) (m d : Nat) (hm : m < 256) (hd : d < 256) :
    RunsV2 p (result (decide (Civil.valid y m d))) (init y m d) := by
  apply runsToV2_runsV2 (enter y m d hm)
  have month : To 2 (inner (val y) m (byte d))
      (resume (val y) (byte m) (byte d) (expected y m)) := by
    by_cases h : m = 2
    · subst m
      exact leapMonth y hy _
    · exact simple _ _ _ _ hm h
  apply runsToV2_runsV2 month
  by_cases good : 1 ≤ m ∧ m ≤ 12
  · have yes : decide (Civil.valid y m d) = decide (1 ≤ d ∧ d ≤ Civil.length y m) := by
      simp [Civil.valid,good.1,good.2]
    rw [yes,expected,ite_eq_left good]
    exact bounds _ _ _ _ hd (possible y m good)
  · have no : ¬Civil.valid y m d := fun h => good ⟨h.1,h.2.1⟩
    rw [decide_eq_false no,expected,ite_eq_right good]
    exact ⟨12, by rfl⟩

/-- The actual captured validator returns exactly Gregorian membership for
    every signed year and both full byte domains, with no fault or other outcome. -/
theorem is_valid_date (year : Int32) (month day : UInt8) :
    let q : Query := {args := [val year.toInt,byte month.toNat,byte day.toNat]}
    WellFormedV2 p q ∧ ∀ o, BehaviorV2 p q o ↔
      o = .returned ⟨.bool (decide (Civil.valid year.toInt month.toNat day.toNat)),⟨[]⟩⟩ := by
  have start := init_ok year.toInt month.toNat day.toNat month.toNat_lt day.toNat_lt
  have run := validate year.toInt ⟨year.le_toInt,year.toInt_lt⟩ month.toNat day.toNat
    month.toNat_lt day.toNat_lt
  obtain ⟨safe, ret⟩ := wellFormed_and_behaviorV2_of_runsV2 start run
  refine ⟨safe, fun _ => ⟨behaviorV2_eq_of_runsV2 start run, ?_⟩⟩
  rintro rfl
  exact ret

end
end Occura.Valid
#print axioms Occura.Valid.is_valid_date
