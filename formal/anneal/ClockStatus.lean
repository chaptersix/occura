import DecimalOps
import ParserFrame
import ClockSelector

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.ClockSelector
noncomputable section
open Decimal (byte slot ty lit)
open ParserFrame (put empty dead advance assign)
set_option maxRecDepth 8192
set_option maxHeartbeats 800000

abbrev Byte := Fin 256

def classify (p : Part) (n : Nat) : Outcome :=
  if n > limit p then .invalid else if n = 60 then .leap else .value n

namespace Status

abbrev body := Captured.body_10
abbrev ctx : ParserFrame.Context := ⟨10,10,none,none,[]⟩
abbrev prog := ParserFrame.prog ctx
abbrev pc := ParserFrame.state ctx
abbrev To := ParserFrame.To ctx
abbrev tag (v : Nat) := Val.enumVal
  { id := 2170394423, discrWidth := .isize, discrSigned := true,
    tagRepr := .scalar .i8 false, discriminants := [0,1,2] } v

abbrev args (x m : Byte) := [byte x,byte m]
abbrev query (x m : Byte) : Query := {args := args x m}
abbrev base (x m : Byte) := initLocalsLoop body (args x m) 0 body.locals

theorem entry (x m : Byte) :
    initStateV2 prog (query x m) = .ok (pc 0 0 (base x m)) := by
  have hc : checkArgsMatchV2 (args x m) [ty,ty] = true :=
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,Decimal.valid _ x.isLt,
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,Decimal.valid _ m.isLt,rfl⟩⟩
  exact initStateV2_ok_of (p := prog) (q := query x m)
    (body := body) rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl hc rfl rfl

theorem greater (x m : Byte) :
    evalBinOp .gt (byte x) (byte m) = .ok (.bool (decide (x.val > m.val))) := by
  unfold byte
  delta evalBinOp
  dsimp only
  rw [ite_bool_false (by rfl), ite_bool_false (by rfl), Decimal.decode x x.isLt, Decimal.decode m m.isLt]
  simp

theorem leap (x : Fin 256) :
    evalBinOp .eq (byte x) (byte 60) = .ok (.bool (decide (x.val = 60))) := by
  unfold byte
  delta evalBinOp
  dsimp only
  rw [ite_bool_false (by rfl), ite_bool_false (by rfl), Decimal.decode x x.isLt,
    Decimal.decode 60 (by decide)]
  simp
  apply Bool.eq_iff_iff.mpr
  simp
  omega

abbrev first (x m : Byte) :=
  [empty,slot x,slot m,empty,empty,empty,dead,dead]
abbrev second (x m : Byte) :=
  [empty,slot x,slot m,empty,dead,dead,empty,empty]
abbrev done (x m : Byte) (n : Nat) := pc 6 1 ((base x m).set 0 (put (tag n)))

theorem rangeTest (x m : Byte) :
    To (pc 0 0 (base x m))
      (pc 0 6 ((first x m).set 3 (put (.bool (decide (x.val > m.val)))))) := by
  refine advance 2 (pc 0 2 [empty,slot x,slot m,empty,empty,dead,dead,dead]) rfl ?_
  refine assign (body := body) (old := none) (ty := ty) (dst := 4)
    (mid := [empty,slot x,slot m,empty,empty,dead,dead,dead])
    (final := [empty,slot x,slot m,empty,slot x,dead,dead,dead])
    rfl (.use (.copy ⟨1,[]⟩)) (byte x) (Decimal.valid _ x.isLt) rfl rfl rfl rfl rfl rfl ?_
  refine advance 1 (pc 0 4 ((first x m).set 4 (slot x))) rfl ?_
  refine assign (body := body) (old := none) (ty := ty) (dst := 5)
    (mid := (first x m).set 4 (slot x))
    (final := ((first x m).set 4 (slot x)).set 5 (slot m))
    rfl (.use (.copy ⟨2,[]⟩)) (byte m) (Decimal.valid _ m.isLt) rfl rfl rfl rfl rfl rfl ?_
  refine assign (body := body) (old := none) (ty := .bool) (dst := 3)
    (mid := first x m) (final := (first x m).set 3 (put (.bool (decide (x.val > m.val)))))
    rfl (.binaryOp .gt (.move ⟨4,[]⟩) (.move ⟨5,[]⟩))
    (.bool (decide (x.val > m.val))) rfl rfl rfl ?_ rfl rfl rfl (.refl _)
  delta evalRvalueV2
  dsimp only
  rw [show evalPrimitiveOperandV2 body.locals _ entryMemory (.move ⟨4,[]⟩) =
    .ok (byte x,(first x m).set 5 (slot m),entryMemory) from rfl]
  dsimp only
  rw [show evalPrimitiveOperandV2 body.locals ((first x m).set 5 (slot m)) entryMemory (.move ⟨5,[]⟩) =
    .ok (byte m,first x m,entryMemory) from rfl]
  dsimp only
  rw [greater]

theorem leapTest (x m : Byte) :
    To (pc 0 6 ((first x m).set 3 (put (.bool false))))
      (pc 2 6 ((second x m).set 6 (put (.bool (decide (x.val = 60)))))) := by
  refine advance 5 (pc 2 4 (second x m)) rfl ?_
  refine assign (body := body) (old := none) (ty := ty) (dst := 7)
    (mid := second x m) (final := (second x m).set 7 (slot x))
    rfl (.use (.copy ⟨1,[]⟩)) (byte x) (Decimal.valid _ x.isLt) rfl rfl rfl rfl rfl rfl ?_
  refine assign (body := body) (old := none) (ty := .bool) (dst := 6)
    (mid := second x m) (final := (second x m).set 6 (put (.bool (decide (x.val = 60)))))
    rfl (.binaryOp .eq (.move ⟨7,[]⟩) (lit 60))
    (.bool (decide (x.val = 60))) rfl rfl rfl ?_ rfl rfl rfl (.refl _)
  delta evalRvalueV2
  dsimp only
  rw [show evalPrimitiveOperandV2 body.locals _ entryMemory (.move ⟨7,[]⟩) =
    .ok (byte x,second x m,entryMemory) from rfl]
  dsimp only
  rw [show evalPrimitiveOperandV2 body.locals (second x m) entryMemory (lit 60) =
    .ok (byte 60,second x m,entryMemory) from rfl]
  dsimp only
  rw [leap]

abbrev bound (p : Part) : Byte := ⟨limit p, by cases p <;> decide⟩

def code : Outcome → Nat
  | .invalid => 1
  | .leap => 2
  | .value _ => 0

theorem execute (p : Part) (x : Byte) :
    To (pc 0 0 (base x (bound p))) (done x (bound p) (code (classify p x))) := by
  apply runsToV2_trans (rangeTest x (bound p))
  unfold classify
  by_cases hi : x.val > (bound p).val
  · rw [decide_eq_true hi,ite_eq_left hi]
    exact advance 6 (done x (bound p) 1) rfl (.refl _)
  rw [decide_eq_false hi,ite_eq_right hi]
  apply runsToV2_trans (leapTest x (bound p))
  by_cases h : x.val = 60
  · rw [decide_eq_true h,ite_eq_left h]
    exact advance 7 (done x (bound p) 2) rfl (.refl _)
  rw [decide_eq_false h,ite_eq_right h]
  exact advance 7 (done x (bound p) 0) rfl (.refl _)

theorem clockStatus (p : Part) (x : Byte) :
    let q := query x (bound p)
    WellFormedV2 prog q ∧ ∀ o, BehaviorV2 prog q o ↔
      o = .returned ⟨tag (code (classify p x)),⟨[]⟩⟩ := by
  have run : RunsV2 prog (fun o => o = .returned ⟨tag (code (classify p x)),⟨[]⟩⟩)
      (pc 0 0 (base x (bound p))) := by
    apply runsToV2_runsV2 (execute p x)
    cases classify p x <;> exact ⟨1,rfl⟩
  obtain ⟨safe,ret⟩ := wellFormed_and_behaviorV2_of_runsV2 (entry x (bound p)) run
  refine ⟨safe,fun _ => ⟨behaviorV2_eq_of_runsV2 (entry x (bound p)) run,?_⟩⟩
  rintro rfl
  exact ret

#print axioms clockStatus
end Status
end
end Occura.ClockSelector
