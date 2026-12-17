import JanBranch

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Jan
noncomputable section
set_option maxHeartbeats 100000
set_option maxRecDepth 16384
variable (ctx : Context)

/-- Lift the scalar equations to assignments. Only the division moves
    its first operand. The right operand never changes the local slots. -/
theorem binary {ls mid : List LocalSlot} {a b : Operand} {ty : MirTy}
    {op : BinOp} {x y : Int} {v : Val}
    (kind : op = .mulWithOverflow ∨ op = .addWithOverflow ∨
      op = .subWithOverflow ∨ op = .div)
    (eq : evalBinOp op (Wide.val x) (Wide.val y) = .ok v)
    (left : evalPrimitiveOperandV2 body.locals ls entryMemory a =
      .ok (Wide.val x,mid,entryMemory))
    (right : evalPrimitiveOperandV2 body.locals mid entryMemory b =
      .ok (Wide.val y,mid,entryMemory)) :
    evalRvalueV2 body.locals ls entryMemory ty (.binaryOp op a b) =
      .ok (v,mid,entryMemory) := by
  rcases kind with rfl | rfl | rfl | rfl <;>
    delta evalRvalueV2 <;> dsimp only <;> rw [left] <;>
    dsimp only <;> rw [right] <;> dsimp only <;> rw [eq]

abbrev constant64 (n : Nat) := Operand.constant ⟨i64,.scalar (BitVec.ofNat 128 n)⟩
abbrev field0 (n : Nat) := Rvalue.use (.move ⟨n,[.field 0 i64]⟩)
abbrev partialResult (z : Int) := LocalSlot.partialTuple [some (Wide.val z),none]
abbrev product (y : Int) := 365 * (y-1)
abbrev work (y : Int) : List LocalSlot :=
  [empty,yearVal y,slot (y-1),dead,dead,empty,slot (dividend y),dead,dead,dead,
   slot (correction y),dead,dead,empty,empty,empty,empty,empty,empty,dead,
   dead,empty,empty,empty,empty,empty,dead,dead,empty,empty,
   empty,empty,empty,dead,dead,empty,empty,empty,empty,empty,dead,empty]
abbrev multiplied (y : Int) := ((work y).set 17 (slot (y-1))).set 16 (slot (product y))

theorem multiply (year : Int32) :
    let y := year.toInt
    To ctx (state ctx 7 0 (ready y)) (state ctx 8 1 (multiplied y)) := by
  let y := year.toInt
  let ls := (work y).set 17 (slot (y-1))
  let z := product y
  refine advance ctx 6 (state ctx 7 6 (work y)) (by cases ctx <;> rfl) ?_
  refine assign ctx (ty := i64) (dst := 17) (mid := work y) (final := ls)
    (.use (.copy ⟨2,[]⟩)) (Wide.val (y-1)) (valid _) rfl rfl rfl rfl rfl rfl ?_
  refine assign ctx (ty := pair) (dst := 18) (mid := ls) (final := ls.set 18 (put (result z)))
    (.binaryOp .mulWithOverflow (constant64 365) (.copy ⟨17,[]⟩))
    (result z) (validPair _) rfl rfl
    (binary (Or.inl rfl) (Wide.january year).2.1 rfl rfl) rfl rfl rfl ?_
  refine advance ctx 1 (state ctx 8 0 (ls.set 18 (partialResult z))) (by cases ctx <;> rfl) ?_
  exact assign ctx (ty := i64) (dst := 16) (mid := ls) (final := multiplied y)
    (field0 18) (Wide.val z) (valid _) rfl rfl rfl rfl rfl rfl (.refl _)

abbrev quarters (y : Int) := product y + (dividend y).tdiv 4
abbrev before4 (y : Int) : List LocalSlot :=
  [empty,yearVal y,slot (y-1),dead,dead,empty,slot (dividend y),dead,dead,dead,
   slot (correction y),dead,dead,empty,empty,empty,slot (product y),dead,empty,empty,
   empty,empty,empty,empty,empty,empty,dead,dead,empty,empty,
   empty,empty,empty,dead,dead,empty,empty,empty,empty,empty,
   dead,empty]
abbrev fourth (y : Int) :=
  (((before4 y).set 20 dead).set 19 (slot ((dividend y).tdiv 4))).set 15 (slot (quarters y))

/-- Each division stage checks the divisor, discharges the signed overflow
    guard, then combines the quotient with the running day count. The
    numbered locals and program counters refer to the captured MIR. -/
theorem by4 (year : Int32) :
    let y := year.toInt
    To ctx (state ctx 8 1 (multiplied y)) (state ctx 11 1 (fourth y)) := by
  let y := year.toInt
  let k := dividend y
  let ls := before4 y
  let tmp := ls.set 20 (slot k)
  let quotient := slot (k.tdiv 4)
  let mid := (ls.set 19 quotient).set 20 dead
  let z := quarters y
  refine advance ctx 3 (state ctx 8 4 ls) (by cases ctx <;> rfl) ?_
  refine assign ctx (ty := i64) (dst := 20) (mid := ls) (final := tmp)
    (.use (.copy ⟨6,[]⟩)) (Wide.val k) (valid _) rfl rfl rfl rfl rfl rfl ?_
  refine advance ctx 6 (state ctx 10 0 tmp) (by cases ctx <;> rfl) ?_
  refine assign ctx (ty := i64) (dst := 19) (mid := ls) (final := ls.set 19 quotient)
    (.binaryOp .div (.move ⟨20,[]⟩) (constant64 4)) (Wide.val (k.tdiv 4)) (valid _)
    rfl rfl (binary (by simp) (Wide.january year).2.2.1 rfl rfl) rfl rfl rfl ?_
  refine advance ctx 1 (state ctx 10 2 mid) (by cases ctx <;> rfl) ?_
  refine assign ctx (ty := pair) (dst := 25) (mid := mid) (final := mid.set 25 (put (result z)))
    (.binaryOp .addWithOverflow (.copy ⟨16,[]⟩) (.copy ⟨19,[]⟩))
    (result z) (validPair _) rfl rfl
    (binary (by simp) (Wide.january year).2.2.2.1 rfl rfl) rfl rfl rfl ?_
  refine advance ctx 1 (state ctx 11 0 (mid.set 25 (partialResult z))) (by cases ctx <;> rfl) ?_
  exact assign ctx (ty := i64) (dst := 15) (mid := mid) (final := fourth y)
    (field0 25) (Wide.val z) (valid _) rfl rfl rfl rfl rfl rfl (.refl _)

abbrev centuries (y : Int) := quarters y - (dividend y).tdiv 100
abbrev before100 (y : Int) : List LocalSlot :=
  [empty,yearVal y,slot (y-1),dead,dead,empty,slot (dividend y),dead,dead,dead,
   slot (correction y),dead,dead,empty,empty,slot (quarters y),dead,dead,empty,dead,
   dead,empty,empty,empty,empty,empty,empty,empty,empty,empty,
   empty,empty,empty,dead,dead,empty,empty,empty,empty,empty,
   dead,empty]
abbrev hundredth (y : Int) :=
  (((before100 y).set 27 dead).set 26 (slot ((dividend y).tdiv 100))).set 14 (slot (centuries y))

theorem by100 (year : Int32) :
    let y := year.toInt
    To ctx (state ctx 11 1 (fourth y)) (state ctx 14 1 (hundredth y)) := by
  let y := year.toInt
  let k := dividend y
  let ls := before100 y
  let tmp := ls.set 27 (slot k)
  let quotient := slot (k.tdiv 100)
  let mid := (ls.set 26 quotient).set 27 dead
  let z := centuries y
  refine advance ctx 4 (state ctx 11 5 ls) (by cases ctx <;> rfl) ?_
  refine assign ctx (ty := i64) (dst := 27) (mid := ls) (final := tmp)
    (.use (.copy ⟨6,[]⟩)) (Wide.val k) (valid _) rfl rfl rfl rfl rfl rfl ?_
  refine advance ctx 6 (state ctx 13 0 tmp) (by cases ctx <;> rfl) ?_
  refine assign ctx (ty := i64) (dst := 26) (mid := ls) (final := ls.set 26 quotient)
    (.binaryOp .div (.move ⟨27,[]⟩) (constant64 100)) (Wide.val (k.tdiv 100)) (valid _)
    rfl rfl (binary (by simp) (Wide.january year).2.2.2.2.1 rfl rfl) rfl rfl rfl ?_
  refine advance ctx 1 (state ctx 13 2 mid) (by cases ctx <;> rfl) ?_
  refine assign ctx (ty := pair) (dst := 32) (mid := mid) (final := mid.set 32 (put (result z)))
    (.binaryOp .subWithOverflow (.copy ⟨15,[]⟩) (.copy ⟨26,[]⟩))
    (result z) (validPair _) rfl rfl
    (binary (by simp) (Wide.january year).2.2.2.2.2.1 rfl rfl) rfl rfl rfl ?_
  refine advance ctx 1 (state ctx 14 0 (mid.set 32 (partialResult z))) (by cases ctx <;> rfl) ?_
  exact assign ctx (ty := i64) (dst := 14) (mid := mid) (final := hundredth y)
    (field0 32) (Wide.val z) (valid _) rfl rfl rfl rfl rfl rfl (.refl _)

abbrev cycles (y : Int) := centuries y + (dividend y).tdiv 400
abbrev before400 (y : Int) : List LocalSlot :=
  [empty,yearVal y,slot (y-1),dead,dead,empty,slot (dividend y),dead,dead,dead,
   slot (correction y),dead,dead,empty,slot (centuries y),dead,dead,dead,empty,dead,
   dead,empty,empty,empty,empty,empty,dead,dead,empty,empty,
   empty,empty,empty,empty,empty,empty,empty,empty,empty,empty,
   dead,empty]
abbrev fourHundredth (y : Int) :=
  (((before400 y).set 34 dead).set 33 (slot ((dividend y).tdiv 400))).set 13 (slot (cycles y))

/-- Each division stage checks the divisor, discharges the signed overflow
    guard, then combines the quotient with the running day count. The
    numbered locals and program counters refer to the captured MIR. -/
theorem by400 (year : Int32) :
    let y := year.toInt
    To ctx (state ctx 14 1 (hundredth y)) (state ctx 17 1 (fourHundredth y)) := by
  let y := year.toInt
  let k := dividend y
  let ls := before400 y
  let tmp := ls.set 34 (slot k)
  let quotient := slot (k.tdiv 400)
  let mid := (ls.set 33 quotient).set 34 dead
  let z := cycles y
  refine advance ctx 4 (state ctx 14 5 ls) (by cases ctx <;> rfl) ?_
  refine assign ctx (ty := i64) (dst := 34) (mid := ls) (final := tmp)
    (.use (.copy ⟨6,[]⟩)) (Wide.val k) (valid _) rfl rfl rfl rfl rfl rfl ?_
  refine advance ctx 6 (state ctx 16 0 tmp) (by cases ctx <;> rfl) ?_
  refine assign ctx (ty := i64) (dst := 33) (mid := ls) (final := ls.set 33 quotient)
    (.binaryOp .div (.move ⟨34,[]⟩) (constant64 400)) (Wide.val (k.tdiv 400)) (valid _)
    rfl rfl (binary (by simp) (Wide.january year).2.2.2.2.2.2.1 rfl rfl) rfl rfl rfl ?_
  refine advance ctx 1 (state ctx 16 2 mid) (by cases ctx <;> rfl) ?_
  refine assign ctx (ty := pair) (dst := 39) (mid := mid) (final := mid.set 39 (put (result z)))
    (.binaryOp .addWithOverflow (.copy ⟨14,[]⟩) (.copy ⟨33,[]⟩))
    (result z) (validPair _) rfl rfl
    (binary (by simp) (Wide.january year).2.2.2.2.2.2.2.1 rfl rfl) rfl rfl rfl ?_
  refine advance ctx 1 (state ctx 17 0 (mid.set 39 (partialResult z))) (by cases ctx <;> rfl) ?_
  exact assign ctx (ty := i64) (dst := 13) (mid := mid) (final := fourHundredth y)
    (field0 39) (Wide.val z) (valid _) rfl rfl rfl rfl rfl rfl (.refl _)

abbrev last (y : Int) : List LocalSlot :=
  [empty,yearVal y,slot (y-1),dead,dead,empty,slot (dividend y),dead,dead,dead,
   slot (correction y),dead,dead,slot (cycles y),dead,dead,dead,dead,empty,dead,
   dead,empty,empty,empty,empty,empty,dead,dead,empty,empty,
   empty,empty,empty,dead,dead,empty,empty,empty,empty,empty,empty,empty]
abbrev returned (y : Int) : List LocalSlot :=
  [slot (Series.jan y),yearVal y,dead,dead,dead,empty,dead,dead,dead,dead,
   dead,dead,dead,dead,dead,dead,dead,dead,empty,dead,
   dead,empty,empty,empty,empty,empty,dead,dead,empty,empty,
   empty,empty,empty,dead,dead,empty,empty,empty,empty,empty,dead,empty]

theorem finish (year : Int32) :
    let y := year.toInt
    To ctx (state ctx 17 1 (fourHundredth y)) (state ctx 18 6 (returned y)) := by
  let y := year.toInt
  let z := Series.jan y
  let ls := (last y).set 40 (slot (correction y))
  refine advance ctx 3 (state ctx 17 4 (last y)) (by cases ctx <;> rfl) ?_
  refine assign ctx (ty := i64) (dst := 40) (mid := last y) (final := ls)
    (.use (.copy ⟨10,[]⟩)) (Wide.val (correction y)) (valid _) rfl rfl rfl rfl rfl rfl ?_
  refine assign ctx (ty := pair) (dst := 41) (mid := ls) (final := ls.set 41 (put (result z)))
    (.binaryOp .subWithOverflow (.copy ⟨13,[]⟩) (.copy ⟨40,[]⟩))
    (result z) (validPair _) rfl rfl
    (binary (by simp) (Wide.january year).2.2.2.2.2.2.2.2 rfl rfl) rfl rfl rfl ?_
  refine advance ctx 1 (state ctx 18 0 (ls.set 41 (partialResult z))) (by cases ctx <;> rfl) ?_
  refine assign ctx (ty := i64) (dst := 0) (mid := ls) (final := ls.set 0 (slot z))
    (field0 41) (Wide.val z) (valid _) rfl rfl rfl rfl rfl rfl ?_
  exact advance ctx 5 (state ctx 18 6 (returned y)) (by cases ctx <;> rfl) (.refl _)

/-- Execute up to the return terminator while preserving a suspended caller. -/
theorem execute (year : Int32) :
    To ctx (state ctx 0 0 (init year.toInt)) (state ctx 18 6 (returned year.toInt)) := by
  apply runsToV2_trans (branches ctx year)
  apply runsToV2_trans (multiply ctx year)
  apply runsToV2_trans (by4 ctx year)
  apply runsToV2_trans (by100 ctx year)
  apply runsToV2_trans (by400 ctx year)
  exact finish ctx year

/-- Exact behavior of the captured recurrence::calendar::jan entry. -/
theorem january (year : Int32) :
    let y := year.toInt
    let q : Query := {args := [Mir.val y]}
    WellFormedV2 (prog .standalone) q ∧ decodeScalar (Wide.scalar (Series.jan y)) = Series.jan y ∧
    ∀ o, BehaviorV2 (prog .standalone) q o ↔
      o = .returned ⟨Wide.val (Series.jan y),⟨[]⟩⟩ := by
  let y := year.toInt
  have hc : checkArgsMatchV2 [Mir.val y] [.int .i32 true] = true :=
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,
      checkValV2_int_iff.mpr ⟨_,rfl,truncateBits_idem _ _⟩,rfl⟩
  have start : initStateV2 (prog .standalone) {args := [Mir.val y]} =
      .ok (state .standalone 0 0 (init y)) :=
    initStateV2_ok_of (p := prog .standalone) (q := {args := [Mir.val y]})
      (body := body) rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl hc rfl rfl
  have run : RunsV2 (prog .standalone) (fun o => o = .returned ⟨Wide.val (Series.jan y),⟨[]⟩⟩)
      (state .standalone 0 0 (init y)) := by
    apply runsToV2_runsV2 (execute .standalone year)
    exact runsV2_done (out := .returned ⟨Wide.val (Series.jan y),⟨[]⟩⟩) rfl rfl
  obtain ⟨safe, ret⟩ := wellFormed_and_behaviorV2_of_runsV2 start run
  have bound : Wide.fits (Series.jan y) := by
    rw [← January.exact_index]
    exact (January.safe year).2.2.2.2.2.2
  refine ⟨safe, Wide.decode _ bound, fun _ => ⟨behaviorV2_eq_of_runsV2 start run, ?_⟩⟩
  rintro rfl
  exact ret

#print axioms january
end
end Occura.Jan
