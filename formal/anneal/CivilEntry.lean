import JanUnit
import Captured
import Wide
import Anneal.MirWp.V2StepShield

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Conversion
noncomputable section
set_option maxHeartbeats 1200000
set_option maxRecDepth 16384

abbrev body := Captured.body_3
abbrev prog := entryProgForBody Captured.program 3
abbrev put (v : Val) := LocalSlot.immediate (some v)
abbrev int (n : Int) := put (Mir.val n)
abbrev state (b i : Nat) (ls : List LocalSlot) := mkState b i ls 3
abbrev init (day : Int) := initLocalsLoop body [Wide.val day] 0 body.locals
abbrev empty := LocalSlot.immediate none
abbrev search (day : Int) (lo hi : Int) : List LocalSlot :=
  [empty,put (Wide.val day),.dead,.dead,.dead,.dead,.dead,.dead,.dead,.dead,
   .dead,int lo,int hi,.dead,put .unit,put .unit,.dead,.dead,.dead,.dead,
   empty,.dead,.dead,.dead,.dead,empty,empty,empty,empty,empty,
   .dead,.dead,.dead,.dead,.dead,.dead,empty,.dead,empty,.dead,
   .dead,.dead,.dead,.dead,empty,empty,.dead,.dead,.dead,.dead,
   .dead,.dead,empty,.dead,.dead,empty,empty,put .unit,.dead,.dead,
   .dead,.dead,empty,.dead,.dead,.dead,.dead,.dead,.dead,empty,
   empty]
abbrev To := RunsToV2 prog

def walk : Nat → State → Option State
  | 0, s => some s
  | n+1, s => match evalStepV2 prog s with
    | .step t => walk n t
    | _ => none

theorem advance {s u : State} (n : Nat) (t : State)
    (steps : walk n s = some t) (next : To t u) : To s u := by
  induction n generalizing s with
  | zero => simp [walk] at steps; exact steps.symm ▸ next
  | succ n ih =>
    rw [walk] at steps
    cases h : evalStepV2 prog s <;> rw [h] at steps
    · exact .step h (ih steps)
    all_goals contradiction

theorem entry (day : Int) :
    initStateV2 prog {args := [Wide.val day]} = .ok (state 0 0 (init day)) ∧
    To (state 0 0 (init day)) (state 10 0 (search day 1 10000)) := by
  have hc : checkArgsMatchV2 [Wide.val day] [.int .i64 true] = true :=
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,
      checkValV2_int_iff.mpr ⟨_,rfl,truncateBits_idem _ _⟩,rfl⟩
  constructor
  · exact initStateV2_ok_of (p := prog) (q := {args := [Wide.val day]})
      (body := body) rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl hc rfl rfl
  · exact advance 18 (state 10 0 (search day 1 10000)) rfl (.refl _)

abbrev atCall (day : Int) (lo hi mid : Int) :=
  ((((((search day lo hi).set 16 empty).set 21 (int mid)).set 30 empty).set 31 empty).set 32 (int mid))

theorem first (day : Int) :
    To (state 10 0 (search day 1 10000)) (state 15 6 (atCall day 1 10000 5000)) := by
  exact advance 37 (state 15 6 (atCall day 1 10000 5000)) rfl (.refl _)

abbrev waiting (day : Int) (lo hi : Int) (mid : Int) :=
  ((((((search day lo hi).set 16 empty).set 21 (put (Mir.val mid))).set 30 empty).set 31 empty).set 32 empty)
abbrev caller (day : Int) (lo hi : Int) (mid : Int) : FrameState :=
  ⟨3,15,6,waiting day lo hi mid,none,none,none⟩
abbrev ctx (day : Int) (lo hi : Int) (mid : Int) :=
  Jan.Context.nested (caller day lo hi mid) ⟨31,[]⟩ 16
abbrev primed (day : Int) (lo hi : Int) (mid : Int) :=
  (waiting day lo hi mid).set 32 (put (Mir.val mid))
abbrev resumed (day : Int) (lo hi : Int) (mid : Int) :=
  (waiting day lo hi mid).set 31 (put (Wide.val (Series.jan mid)))
abbrev bb (b : Nat) (h : b < body.basicBlocks.length) := body.basicBlocks.get ⟨b,h⟩

/-- Execute the midpoint call and restore the date frame with the exact
    January index in local 31. No special case for the first midpoint. -/
theorem midpoint (day : Int) (lo hi : Int) (year : Int32) :
    let y := year.toInt
    To (state 15 6 (primed day lo hi y)) (state 16 0 (resumed day lo hi y)) := by
  let y := year.toInt
  let c := ctx day lo hi y
  let ty := MirTy.int .i32 true
  have chk : checkArgsMatchV2 [Mir.val y] [ty] = true :=
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,
      checkValV2_int_iff.mpr ⟨_,rfl,truncateBits_idem _ _⟩,rfl⟩
  refine .step (s' := Jan.state c 0 0 (Jan.init y)) ?_ ?_
  · exact evalStepV2_call_ok_imm (body := body) (calleeBody := Jan.body)
      (bb := bb 15 (by decide)) (frame := ⟨3,15,6,primed day lo hi y,none,none,none⟩)
      (callee := 2) (args := [.move ⟨32,[]⟩]) (dst := ⟨31,[]⟩) (t := 16)
      (dstTy := Jan.i64) (retTy := Jan.i64)
      (typedArgs := [(ty,Mir.val y)]) (vals := [Mir.val y]) (locals1 := waiting day lo hi y)
      (calleeLocals := Jan.init y) (mem1 := entryMemory) (v := none) (u := .continue_)
      rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl chk rfl rfl rfl rfl rfl rfl
  refine runsToV2_trans (Jan.execute c year) (.step ?_ (.refl _))
  exact evalStepV2_return_call_ok (body := Jan.body) (callerBody := body)
    (bb := Jan.body.basicBlocks.get ⟨18,by decide⟩) (callerBb := bb 15 (by decide))
    (f := Jan.frame c 18 6 (Jan.returned y)) (caller := caller day lo hi y)
    (rest := []) (m1 := entryMemory) (m2 := entryMemory) (retTy := Jan.i64) (dstTy := Jan.i64)
    (retVal := Wide.val (Series.jan y)) (dst := ⟨31,[]⟩) (t := 16)
    (locals2 := resumed day lo hi y) (c := 2) (as := [.move ⟨32,[]⟩])
    (d := ⟨31,[]⟩) (tt := some 16) (uu := .continue_)
    rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl
    (writePlaceV2_immediate_ok (Jan.valid _) (oldOpt := none) rfl rfl)

theorem firstReturn (day : Int) :
    initStateV2 prog {args := [Wide.val day]} = .ok (state 0 0 (init day)) ∧
    To (state 0 0 (init day)) (state 16 0 (resumed day 1 10000 5000)) :=
  ⟨(entry day).1, runsToV2_trans (entry day).2 (runsToV2_trans (first day)
    (midpoint day 1 10000 5000))⟩

#print axioms firstReturn
end
end Occura.Conversion
