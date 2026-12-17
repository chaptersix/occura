import CivilEntry

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Conversion
noncomputable section
set_option maxHeartbeats 350000
set_option maxRecDepth 16384

theorem assign {old : Option Val} {ty : MirTy} {b i dst : Nat} {ls mid final : List LocalSlot}
    {u : State}
    (rv : Rvalue) (x : Val) (valid : checkValV2 x ty = true)
    (lookup : (Trusted.MirSemantics.getElem? body.basicBlocks b).bind
      (fun bb => Trusted.MirSemantics.getElem? bb.statements i) = some (.assign ⟨dst,[]⟩ rv))
    (typeOk : placeStaticTyV2 body.locals ⟨dst,[]⟩ = some ty)
    (rhs : evalRvalueV2 body.locals ls entryMemory ty rv [] =
       .ok (x, mid, entryMemory))
    (live : Trusted.MirSemantics.getElem? mid dst = some (.immediate old))
    (write : setElem? mid dst (put x) = some final)
    (haz : checkAssignCopyHazardV2 body.locals ls entryMemory
       (.local dst) ty rv = .ok ())
    (later : To (state b (i+1) final) u) : To (state b i ls) u := by
  cases he : Trusted.MirSemantics.getElem? body.basicBlocks b with
  | none => simp [he] at lookup
  | some bb =>
    simp only [he, Option.bind_some] at lookup
    exact .step (evalStepV2_assign_local_callers (f := ⟨3,b,i,ls,none,none,none⟩)
      (body := body) (l1 := mid) (l2 := final) (v := x)
      (m1 := entryMemory) (m2 := entryMemory) rfl he lookup typeOk rhs
      (writePlaceDestV2_immediate_ok valid live write) haz) later

abbrev compareSlots (day : Int) (lo hi : Int) (y : Int) :=
  (((waiting day lo hi y).set 32 .dead).set 33 empty)
abbrev decided (day : Int) (lo hi : Int) (y : Int) :=
  (compareSlots day lo hi y).set 30 (put (.bool (decide (Series.jan y ≤ day))))

theorem compareDay (day : Int) (hd : Wide.fits day) (lo hi : Int) (year : Int32) :
    let y := year.toInt
    To (state 16 0 (resumed day lo hi y)) (state 16 4 (decided day lo hi y)) := by
  let y := year.toInt
  let ls := compareSlots day lo hi y
  let before := ls.set 31 (put (Wide.val (Series.jan y)))
  let loaded := before.set 33 (put (Wide.val day))
  refine advance 2 (state 16 2 before) rfl ?_
  refine assign (old := none) (ty := Jan.i64) (dst := 33) (mid := before) (final := loaded)
    (.use (.copy ⟨1,[]⟩)) (Wide.val day) (Jan.valid _) rfl rfl rfl rfl rfl rfl ?_
  refine assign (old := none) (ty := .bool) (dst := 30) (mid := ls)
    (final := decided day lo hi y) (.binaryOp .le (.move ⟨31,[]⟩) (.move ⟨33,[]⟩))
    (.bool (decide (Series.jan y ≤ day))) rfl rfl rfl ?_ rfl rfl rfl (.refl _)
  have left : evalPrimitiveOperandV2 body.locals loaded entryMemory (.move ⟨31,[]⟩) =
      .ok (Wide.val (Series.jan y),ls.set 33 (put (Wide.val day)),entryMemory) := rfl
  have right : evalPrimitiveOperandV2 body.locals (ls.set 33 (put (Wide.val day))) entryMemory
      (.move ⟨33,[]⟩) = .ok (Wide.val day,ls,entryMemory) := rfl
  have cmp : evalBinOp .le (Wide.val (Series.jan y)) (Wide.val day) =
      .ok (.bool (decide (Series.jan y ≤ day))) := by
    have h := (Jan.january year).2.1
    unfold Wide.val
    delta evalBinOp
    dsimp only
    rw [ite_bool_false (by rfl), ite_bool_false (by rfl), h, Wide.decode day hd]
  delta evalRvalueV2
  dsimp only
  rw [left]
  dsimp only
  rw [right]
  dsimp only
  rw [cmp]

abbrev selected (day lo hi y : Int) (tmp : Nat) :=
  ((((search day lo hi).set 16 empty).set 21 (int y)).set 30 empty).set tmp empty

theorem validYear (y : Int) : checkValV2 (Mir.val y) (.int .i32 true) = true :=
  checkValV2_int_iff.mpr ⟨_,rfl,truncateBits_idem _ _⟩

abbrev nextBounds (day lo hi y : Int) :=
  if Series.jan y ≤ day then search day y hi else search day lo y

/-- Equality belongs to the later year. Each branch changes just one
    endpoint and restores the same loop-head slot layout. -/
theorem update (day lo hi y : Int) :
    To (state 16 4 (decided day lo hi y)) (state 10 0 (nextBounds day lo hi y)) := by
  unfold nextBounds decided
  split
  next h =>
    rw [decide_eq_true h]
    let ls := selected day lo hi y 34
    refine advance 4 (state 17 3 ls) rfl ?_
    refine assign (old := none) (ty := .int .i32 true) (dst := 34) (mid := ls)
      (final := ls.set 34 (int y)) (.use (.copy ⟨21,[]⟩)) (Mir.val y) (validYear y)
      rfl rfl rfl rfl rfl rfl ?_
    refine assign (old := some (Mir.val lo)) (ty := .int .i32 true) (dst := 11) (mid := ls)
      (final := ls.set 11 (int y)) (.use (.move ⟨34,[]⟩)) (Mir.val y) (validYear y)
      rfl rfl rfl rfl rfl rfl ?_
    exact advance 7 (state 10 0 (search day y hi)) rfl (.refl _)
  next h =>
    rw [decide_eq_false h]
    let ls := selected day lo hi y 35
    refine advance 4 (state 18 3 ls) rfl ?_
    refine assign (old := none) (ty := .int .i32 true) (dst := 35) (mid := ls)
      (final := ls.set 35 (int y)) (.use (.copy ⟨21,[]⟩)) (Mir.val y) (validYear y)
      rfl rfl rfl rfl rfl rfl ?_
    refine assign (old := some (Mir.val hi)) (ty := .int .i32 true) (dst := 12) (mid := ls)
      (final := ls.set 12 (int y)) (.use (.move ⟨35,[]⟩)) (Mir.val y) (validYear y)
      rfl rfl rfl rfl rfl rfl ?_
    exact advance 7 (state 10 0 (search day lo y)) rfl (.refl _)

theorem narrow (day : Int) (hd : Wide.fits day) (lo hi : Int) (year : Int32) :
    let y := year.toInt
    To (state 15 6 (primed day lo hi y)) (state 10 0 (nextBounds day lo hi y)) :=
  runsToV2_trans (midpoint day lo hi year)
    (runsToV2_trans (compareDay day hd lo hi year) (update day lo hi year.toInt))

theorem firstIteration (day : Int) (hd : 0 ≤ day) (endDay : day < 3652059) :
    initStateV2 prog {args := [Wide.val day]} = .ok (state 0 0 (init day)) ∧
    To (state 0 0 (init day)) (state 10 0 (nextBounds day 1 10000 5000)) :=
  ⟨(entry day).1, runsToV2_trans (entry day).2 (runsToV2_trans (first day)
    (narrow day (by unfold Wide.fits; omega) 1 10000 5000))⟩

#print axioms firstIteration
end
end Occura.Conversion
