import AppendDigit
import ByteOps

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Positive.Mir.Step
noncomputable section
open ParserFrame (put dead empty advance assignWith)
open Decimal (byte)
open BasicUTC (digit)
set_option maxRecDepth 8192
set_option maxHeartbeats 700000

abbrev body := Captured.body_1
abbrev ctx : ParserFrame.Context := ⟨1,1,none,none,[]⟩
abbrev prog := ParserFrame.prog ctx
abbrev location : Option FrameState → ParserFrame.Context
  | none => ctx
  | some outer => ⟨3,1,some ⟨10,[]⟩,some 5,[outer]⟩
abbrev pc (outer : Option FrameState) (cm : CallerMemory) (m : MemoryState) :=
  ParserFrame.stateWith cm m (location outer)
abbrev To (outer : Option FrameState) := ParserFrame.To (location outer)
abbrev query (a b : Nat) : Query := {args := [Wide.val a,byte b]}
abbrev base (a b : Nat) := initLocalsLoop body [Wide.val a,byte b] 0 body.locals

theorem entry (a b : Nat) (hb : b < 256) :
    initStateV2 prog (query a b) = .ok (pc none ⟨[]⟩ entryMemory 0 0 (base a b)) := by
  have hc : checkArgsMatchV2 [Wide.val a,byte b] [ty,Decimal.ty] = true :=
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,valid _,
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,Decimal.valid _ hb,rfl⟩⟩
  exact initStateV2_ok_of (p := prog) (q := query a b)
    (body := body) rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl hc rfl rfl

theorem op {m : MemoryState} {ls : List LocalSlot} {a b : Operand} {dst : MirTy}
    {op : BinOp} {x y : Nat} {v : Val}
    (kind : op = .le ∨ op = .subWithOverflow)
    (eq : evalBinOp op (byte x) (byte y) = .ok v)
    (left : evalPrimitiveOperandV2 body.locals ls m a =
      .ok (byte x,ls,m))
    (right : evalPrimitiveOperandV2 body.locals ls m b =
      .ok (byte y,ls,m)) :
    evalRvalueV2 body.locals ls m dst (.binaryOp op a b) =
      .ok (v,ls,m) := by
  rcases kind with rfl | rfl <;>
    delta evalRvalueV2 <;> dsimp only <;> rw [left] <;>
    dsimp only <;> rw [right] <;> dsimp only <;> rw [eq]

abbrev rejected (outer : Option FrameState) (cm : CallerMemory) (m : MemoryState) (a b : Nat) := pc outer cm m 1 0 (base a b)
abbrev accepted (outer : Option FrameState) (cm : CallerMemory) (m : MemoryState) (a b : Nat) := pc outer cm m 2 0 (base a b)

theorem test (outer : Option FrameState) (cm : CallerMemory) (m : MemoryState) (a b : Nat) (hb : b < 256) :
    To outer (pc outer cm m 0 0 (base a b)) (if digit b then accepted outer cm m a b else rejected outer cm m a b) := by
  let ls := base a b
  refine advance 1 (pc outer cm m 0 1 ls) (by cases outer <;> rfl) ?_
  refine assignWith (body := body) (old := none) (ty := .bool) (dst := 3) (mid := ls)
    (final := ls.set 3 (put (.bool (decide (48 ≤ b))))) (by cases outer <;> rfl)
    (.binaryOp .le (Decimal.lit 48) (copy 2)) (.bool (decide (48 ≤ b))) rfl rfl rfl
    (op (.inl rfl) (Decimal.le _ _ (by decide) hb) rfl rfl) rfl rfl rfl ?_
  by_cases lo : 48 ≤ b
  · rw [decide_eq_true lo]
    refine advance 1 (pc outer cm m 3 0 ls) (by cases outer <;> rfl) ?_
    refine assignWith (body := body) (old := none) (ty := .bool) (dst := 4) (mid := ls)
      (final := ls.set 4 (put (.bool (decide (b ≤ 57))))) (by cases outer <;> rfl)
      (.binaryOp .le (copy 2) (Decimal.lit 57)) (.bool (decide (b ≤ 57))) rfl rfl rfl
      (op (.inl rfl) (Decimal.le _ _ hb (by decide)) rfl rfl) rfl rfl rfl ?_
    by_cases hi : b ≤ 57
    · rw [decide_eq_true hi,ite_eq_left (show digit b from ⟨lo,hi⟩)]
      exact advance 1 _ (by cases outer <;> rfl) (.refl _)
    rw [decide_eq_false hi,ite_eq_right (show ¬digit b from fun h => hi h.2)]
    exact advance 1 _ (by cases outer <;> rfl) (.refl _)
  rw [decide_eq_false lo,ite_eq_right (show ¬digit b from fun h => lo h.1)]
  exact advance 1 _ (by cases outer <;> rfl) (.refl _)

abbrev args (a b : Nat) :=
  ((base a b).set 5 (slot a)).set 6 (slot (b-48 : Nat))
abbrev ready (outer : Option FrameState) (cm : CallerMemory) (m : MemoryState) (a b : Nat) := pc outer cm m 4 4 (args a b)

theorem prepare (outer : Option FrameState) (cm : CallerMemory) (m : MemoryState) (a b : Nat) (h : digit b) :
    To outer (accepted outer cm m a b) (ready outer cm m a b) := by
  have db := h
  unfold BasicUTC.digit at db
  have hb : b < 256 := by omega
  let d := b - 48
  have hd : d < 256 := by unfold d; omega
  let init := (base a b).set 5 empty
  let ls := ((((base a b).set 5 (slot a)).set 6 empty).set 7 empty).set 8 empty
  let src := ls.set 8 (Decimal.slot b)
  let mid := ls.set 8 dead
  have pairOk : checkValV2 (Decimal.checked d) (.tuple [Decimal.ty,.bool]) = true := by
    change checkValV2 (byte d) Decimal.ty && true = true
    rw [Decimal.valid _ hd]
    rfl
  refine advance 1 (pc outer cm m 2 1 init) (by cases outer <;> rfl) ?_
  refine assignWith (body := body) (old := none) (ty := ty) (dst := 5) (mid := init)
    (final := init.set 5 (slot a)) (by cases outer <;> rfl) (.use (copy 1)) (Wide.val a) (valid _)
    rfl rfl rfl rfl rfl rfl ?_
  refine advance 3 (pc outer cm m 2 5 ls) (by cases outer <;> rfl) ?_
  refine assignWith (body := body) (old := none) (ty := Decimal.ty) (dst := 8) (mid := ls)
    (final := src) (by cases outer <;> rfl) (.use (copy 2)) (byte b) (Decimal.valid _ hb)
    rfl rfl rfl rfl rfl rfl ?_
  have sub := Decimal.arithmetic .subWithOverflow b 48 d hb (by decide) hd
    (.inl ⟨rfl,by unfold d; omega⟩)
  refine assignWith (body := body) (old := none) (ty := .tuple [Decimal.ty,.bool]) (dst := 9)
    (mid := src) (final := src.set 9 (put (Decimal.checked d))) (by cases outer <;> rfl)
    (.binaryOp .subWithOverflow (copy 8) (Decimal.lit 48)) (Decimal.checked d)
    pairOk rfl rfl (op (.inr rfl) sub rfl rfl) rfl rfl rfl ?_
  refine advance 1 (pc outer cm m 4 0 (src.set 9 (.partialTuple [some (byte d),none]))) (by cases outer <;> rfl) ?_
  refine assignWith (body := body) (old := none) (ty := Decimal.ty) (dst := 7) (mid := src)
    (final := src.set 7 (Decimal.slot d)) (by cases outer <;> rfl) (.use (.move ⟨9,[.field 0 Decimal.ty]⟩))
    (byte d) (Decimal.valid _ hd) rfl rfl rfl rfl rfl rfl ?_
  refine advance 1 (pc outer cm m 4 2 (mid.set 7 (Decimal.slot d))) (by cases outer <;> rfl) ?_
  refine assignWith (body := body) (old := none) (ty := ty) (dst := 6) (mid := mid)
    (final := mid.set 6 (slot d)) (by cases outer <;> rfl) (.cast .intToInt (.move ⟨7,[]⟩) ty)
    (Wide.val d) (valid _) rfl rfl ?_ rfl rfl rfl ?_
  · unfold Wide.val Wide.scalar
    rw [← Decimal.castByte d hd]
    rfl
  exact advance 1 _ (by cases outer <;> rfl) (.refl _)

abbrev bb := body.basicBlocks.get ⟨4,by decide⟩
abbrev dst : Place := ⟨0,[]⟩
abbrev operands : List Operand := [.move ⟨5,[]⟩,.move ⟨6,[]⟩]
abbrev suspended (a b : Nat) := ((base a b).set 5 empty).set 6 empty
abbrev caller (outer : Option FrameState) (a b : Nat) := ParserFrame.frame (location outer) 4 4 (suspended a b)
abbrev nested (outer : Option FrameState) (a b : Nat) : AppendCaller :=
  match outer with
  | none => .step (caller none a b)
  | some f => .scan (caller (some f) a b) f
abbrev opt := MirTy.option ty

theorem enter (outer : Option FrameState) (cm : CallerMemory) (m : MemoryState) (a b : Nat) :
    To outer (ready outer cm m a b) (Mir.pc (nested outer a b) cm m 0 0 (Mir.base a (↑(b-48 : Nat)))) := by
  let d := (↑(b-48 : Nat) : Int)
  have hc : checkArgsMatchV2 [Wide.val a,Wide.val d] [ty,ty] = true :=
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,valid _,
      checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,valid _,rfl⟩⟩
  refine .step ?_ (.refl _)
  have move := evalStepV2_call_ok_imm (p := ParserFrame.prog (location outer))
    (callers := (location outer).callers) (cm := cm) (mem := m) (body := body) (calleeBody := Mir.body)
    (bb := bb) (frame := ParserFrame.frame (location outer) 4 4 (args a b)) (callee := 0) (args := operands)
    (dst := dst) (t := 5) (dstTy := opt) (retTy := opt)
    (typedArgs := [(ty,Wide.val a),(ty,Wide.val d)]) (vals := [Wide.val a,Wide.val d])
    (locals1 := suspended a b) (calleeLocals := Mir.base a d)
    (mem1 := m) (v := none) (u := .continue_)
    (by cases outer <;> rfl) rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl hc rfl rfl rfl rfl rfl rfl rfl rfl
  cases outer <;> exact move

abbrev result (a b : Nat) := output a (b-48)

theorem resume (outer : Option FrameState) (cm : CallerMemory) (m : MemoryState) (a b : Nat) :
    To outer (done (nested outer a b) cm m a (↑(b-48 : Nat)) (result a b))
      (pc outer cm m 5 0 ((suspended a b).set 0 (put (result a b)))) := by
  let d := (↑(b-48 : Nat) : Int)
  let f := ParserFrame.frame (Mir.ctx (nested outer a b)) 5 2
    ((Mir.base a d).set 0 (put (result a b)))
  refine .step ?_ (.refl _)
  suffices back : evalStepV2 (ParserFrame.prog (location outer))
      (stackStateV2 (f :: caller outer a b :: (location outer).callers) cm m) =
      .step (pc outer cm m 5 0 ((suspended a b).set 0 (put (result a b)))) by
    cases outer <;> exact back
  refine evalStepV2_return_call_ok (p := ParserFrame.prog (location outer)) (body := Mir.body) (callerBody := body)
    (bb := Mir.body.basicBlocks.get ⟨5,by decide⟩) (callerBb := bb)
    (f := f) (caller := caller outer a b) (rest := (location outer).callers)
    (m1 := m) (retTy := opt) (dstTy := opt) (retVal := result a b)
    (dst := dst) (t := 5) (c := 0) (as := operands) (d := dst)
    (tt := some 5) (uu := .continue_)
    (by cases outer <;> rfl) rfl rfl rfl rfl rfl rfl rfl rfl ?_ ?_
    (by cases outer <;> rfl) (by cases outer <;> rfl) (by cases outer <;> rfl) rfl rfl rfl rfl rfl ?_
  · unfold result output; split <;> rfl
  · unfold result output; split <;> rfl
  · refine writePlaceV2_immediate_ok (oldOpt := none) ?_ rfl rfl
    unfold result output
    split
    · exact valid _
    · rfl

def expected (a b : Nat) :=
  if digit b then result a b else Val.optionVal none

/-- The caller checks the raw byte, subtracts the ASCII origin, widens,
    invokes append_digit, and returns its Option without reinterpretation. -/
theorem positiveStep (a b : Nat) (ha : a ≤ upper) (hb : b < 256) :
    WellFormedV2 prog (query a b) ∧ ∀ o, BehaviorV2 prog (query a b) o ↔
      o = .returned ⟨expected a b,⟨[]⟩⟩ := by
  have run : RunsV2 prog (fun o => o = .returned ⟨expected a b,⟨[]⟩⟩)
      (pc none ⟨[]⟩ entryMemory 0 0 (base a b)) := by
    apply runsToV2_runsV2 (test none ⟨[]⟩ entryMemory a b hb)
    unfold expected
    by_cases db : digit b
    · rw [ite_eq_left db,ite_eq_left db]
      apply runsToV2_runsV2 (prepare none ⟨[]⟩ entryMemory a b db)
      apply runsToV2_runsV2 (enter none ⟨[]⟩ entryMemory a b)
      have hd : b - 48 < 10 := by unfold digit at db; omega
      apply runsToV2_runsV2 (evaluate (nested none a b) ⟨[]⟩ entryMemory a _ ha hd)
      apply runsToV2_runsV2 (resume none ⟨[]⟩ entryMemory a b)
      exact ⟨4,by unfold result output; split <;> rfl⟩
    rw [ite_eq_right db,ite_eq_right db]
    exact ⟨3,rfl⟩
  obtain ⟨safe,ret⟩ := wellFormed_and_behaviorV2_of_runsV2 (entry a b hb) run
  refine ⟨safe,fun _ => ⟨behaviorV2_eq_of_runsV2 (entry a b hb) run,?_⟩⟩
  rintro rfl
  exact ret

#print axioms positiveStep
end
end Occura.Positive.Mir.Step
