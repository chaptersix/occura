import Captured
import Wide
import Clock
import Anneal.MirWp.V2StepShield

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp Occura.Wide
namespace Occura.Input
noncomputable section
set_option maxRecDepth 8192

abbrev prog := Captured.program
abbrev body := Captured.body_0
abbrev put (v : Val) := LocalSlot.immediate (some v)
abbrev empty := LocalSlot.immediate none
abbrev instant (t : Int) := Val.tuple [val t]
abbrev ty := MirTy.int .i64 true
abbrev result (x : Int) := Val.tuple [val x,.bool false]
abbrev epoch := Operand.constant ⟨ty,.scalar (BitVec.ofNat 128 62135596800)⟩
abbrev state (b i : Nat) (ls : List LocalSlot) := mkState b i ls 0
abbrev dead := LocalSlot.dead
abbrev slot (x : Int) := put (val x)
abbrev start (s : Int) := initLocalsLoop body [val s] 0 body.locals
abbrev rejected := Val.adtVal 0 (.tuple [])
abbrev accepted (t : Int) := Val.adtVal 1 (.tuple [instant t])
abbrev first (s : Int) :=
  [empty,slot s,put .unit,empty,empty,dead,empty,dead,dead,dead,empty,empty,dead,dead,dead,empty]
abbrev lowSlots (s : Int) := (first s).set 5 empty
abbrev lowResult (s : Int) :=
  (lowSlots s).set 3 (put (.bool (decide (s < -62135596800))))
abbrev second (s : Int) :=
  [empty,slot s,put .unit,empty,dead,dead,empty,empty,empty,dead,empty,empty,dead,dead,dead,empty]
abbrev highSlots (s : Int) := (second s).set 9 empty
abbrev highResult (s : Int) :=
  (highSlots s).set 7 (put (.bool (decide (s ≥ 253402300800))))
abbrev validSlots (s : Int) :=
  [empty,slot s,dead,dead,dead,dead,empty,dead,dead,dead,empty,empty,empty,empty,empty,empty]

theorem valid (x : Int) : checkValV2 (val x) ty = true :=
  checkValV2_int_iff.mpr ⟨_,rfl,truncateBits_idem _ _⟩

theorem initialized (s : Int) :
    initStateV2 prog {args := [val s]} = .ok (state 0 0 (start s)) := by
  have hc : checkArgsMatchV2 [val s] [ty] = true :=
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,valid s,rfl⟩
  exact initStateV2_ok_of (p := prog) (q := {args := [val s]})
    (body := body) rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl hc rfl rfl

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
    (later : To (state b (i+1) final) u) : To (state b i ls) u := by
  cases he : Trusted.MirSemantics.getElem? body.basicBlocks b with
  | none => simp [he] at lookup
  | some bb =>
    simp only [he, Option.bind_some] at lookup
    exact .step (evalStepV2_assign_local_callers (f := ⟨0,b,i,ls,none,none,none⟩)
      (body := body) (l1 := mid) (l2 := final) (v := x)
      (m1 := entryMemory) (m2 := entryMemory) rfl he lookup typeOk rhs
      (writePlaceDestV2_immediate_ok valid live write) haz) later

theorem binary {ls mid final : List LocalSlot} {a b : Operand} {dst : MirTy}
    {op : BinOp} {x y : Int} {v : Val}
    (kind : op = .lt ∨ op = .ge ∨ op = .addWithOverflow)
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

theorem lower (s : Int) (hs : fits s) :
    To (state 0 0 (start s)) (state 1 2 (lowResult s)) := by
  have cmp : evalBinOp .lt (val s) (val (-62135596800)) =
      .ok (.bool (decide (s < -62135596800))) := by
    unfold val
    delta evalBinOp
    dsimp only
    rw [ite_bool_false (by rfl),ite_bool_false (by rfl),decode _ hs,decode _ (by decide)]
  let rhs := (lowSlots s).set 5 (slot (-62135596800))
  refine advance 3 (state 0 3 (first s)) rfl ?_
  refine assign (ty := ty) (dst := 4) (mid := first s) (final := (first s).set 4 (slot s))
    (.use (.copy ⟨1,[]⟩)) (val s) (valid _) rfl rfl rfl rfl rfl rfl ?_
  refine advance 4 (state 1 1 (rhs.set 4 (slot s))) rfl ?_
  exact assign (ty := .bool) (dst := 3) (mid := lowSlots s) (final := lowResult s)
    (.binaryOp .lt (.move ⟨4,[]⟩) (.move ⟨5,[]⟩)) (.bool (decide (s < -62135596800)))
    rfl rfl rfl (binary (mid := rhs) (by simp) cmp rfl rfl) rfl rfl rfl (.refl _)

theorem upper (s : Int) (hs : fits s) (lo : -62135596800 ≤ s) :
    To (state 1 2 (lowResult s)) (state 4 2 (highResult s)) := by
  have cmp : evalBinOp .ge (val s) (val 253402300800) =
      .ok (.bool (decide (s ≥ 253402300800))) := by
    unfold val
    delta evalBinOp
    dsimp only
    rw [ite_bool_false (by rfl),ite_bool_false (by rfl),decode _ hs,decode _ (by decide)]
  let rhs := (highSlots s).set 9 (slot 253402300800)
  unfold lowResult
  rw [decide_eq_false (show ¬ s < -62135596800 by omega)]
  refine advance 5 (state 3 4 (second s)) rfl ?_
  refine assign (ty := ty) (dst := 8) (mid := second s) (final := (second s).set 8 (slot s))
    (.use (.copy ⟨1,[]⟩)) (val s) (valid _) rfl rfl rfl rfl rfl rfl ?_
  refine advance 4 (state 4 1 (rhs.set 8 (slot s))) rfl ?_
  exact assign (ty := .bool) (dst := 7) (mid := highSlots s) (final := highResult s)
    (.binaryOp .ge (.move ⟨8,[]⟩) (.move ⟨9,[]⟩)) (.bool (decide (s ≥ 253402300800)))
    rfl rfl rfl (binary (mid := rhs) (by simp) cmp rfl rfl) rfl rfl rfl (.refl _)

abbrev returns (s : Int) (v : Val) :=
  RunsV2 prog (fun o => o = .returned ⟨v,⟨[]⟩⟩) (state 0 0 (start s))

/-- Both rejection paths terminate before the signed addition. -/
theorem reject (s : Int) (hs : fits s) (outside : ¬ Clock.domain (s + Clock.epoch)) :
    returns s rejected := by
  rw [Clock.unix_domain] at outside
  apply runsToV2_runsV2 (lower s hs)
  by_cases early : s < -62135596800
  · unfold lowResult
    rw [decide_eq_true early]
    exact ⟨10,rfl⟩
  apply runsToV2_runsV2 (upper s hs (by omega))
  unfold highResult
  rw [decide_eq_true (show s ≥ 253402300800 by omega)]
  exact ⟨10,rfl⟩

theorem inRange (s : Int) (hs : fits s) (inside : Clock.domain (s + Clock.epoch)) :
    To (state 0 0 (start s)) (state 7 9 (validSlots s)) := by
  rw [Clock.unix_domain] at inside
  apply runsToV2_trans (lower s hs)
  apply runsToV2_trans (upper s hs inside.1)
  unfold highResult
  rw [decide_eq_false (show ¬ s ≥ 253402300800 by omega)]
  exact advance 10 _ rfl (.refl _)
end
end Occura.Input
