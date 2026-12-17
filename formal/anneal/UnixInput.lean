import UnixGuard

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp Occura.Wide
namespace Occura.Input
noncomputable section
set_option maxRecDepth 8192

abbrev afterAdd (s : Int) := (validSlots s).set 14 dead
abbrev stored (s : Int) := (afterAdd s).set 13 (slot (s + Clock.epoch))
abbrev wrapped (s : Int) := (afterAdd s).set 12 (put (instant (s + Clock.epoch)))

theorem addEpoch (s : Int) (hs : fits s) (inside : Clock.domain (s + Clock.epoch)) :
    To (state 7 9 (validSlots s)) (state 8 2 (stored s)) := by
  let t := s + Clock.epoch
  let ls := (validSlots s).set 14 (slot s)
  have safe := Clock.unix_safe t inside
  have op := checked s Clock.epoch t hs (by decide) ⟨safe.2.2.1,safe.2.2.2.1⟩
    .addWithOverflow (.inl ⟨rfl,rfl⟩)
  have pair : checkValV2 (result t) (.tuple [ty,.bool]) = true := by
    change checkValV2 (val t) ty && true = true
    rw [valid]
    rfl
  refine assign (ty := ty) (dst := 14) (mid := validSlots s) (final := ls)
    (.use (.copy ⟨1,[]⟩)) (val s) (valid _) rfl rfl rfl rfl rfl rfl ?_
  refine assign (ty := .tuple [ty,.bool]) (dst := 15) (mid := ls)
    (final := ls.set 15 (put (result t))) (.binaryOp .addWithOverflow (.copy ⟨14,[]⟩) epoch)
    (result t) pair rfl rfl (binary (mid := ls) (by simp) op rfl rfl) rfl rfl rfl ?_
  refine advance 1 (state 8 0 (ls.set 15 (.partialTuple [some (val t),none]))) rfl ?_
  refine assign (ty := ty) (dst := 13) (mid := ls) (final := ls.set 13 (slot t))
    (.use (.move ⟨15,[.field 0 ty]⟩)) (val t) (valid _) rfl rfl rfl rfl rfl rfl ?_
  exact advance 1 _ rfl (.refl _)

theorem wrap (s : Int) :
    To (state 8 2 (stored s)) (state 8 4 ((wrapped s).set 13 dead)) := by
  let t := s + Clock.epoch
  have ok : checkValV2 (instant t) Captured.ty_1 = true := by
    change checkValV2 (val t) ty && true = true
    rw [valid]
    rfl
  refine assign (ty := Captured.ty_1) (dst := 12) (mid := afterAdd s) (final := wrapped s)
    (.aggregateStruct Captured.ty_1 [.move ⟨13,[]⟩]) (instant t) ok rfl rfl ?_ rfl rfl rfl ?_
  · have args : evalArgOperandsV2 body.locals (stored s) entryMemory [.move ⟨13,[]⟩] =
        .ok ([(ty,val t)],afterAdd s,entryMemory) := rfl
    delta evalRvalueV2
    dsimp only
    rw [ite_bool_false (by rfl), args]
    dsimp only
    change (if false || !checkValV2 (instant t) Captured.ty_1 then
      Except.error FaultKind.unsupported else .ok (instant t,afterAdd s,entryMemory)) = _
    rw [ok]
    rfl
  exact advance 1 _ rfl (.refl _)

theorem accept (s : Int) (hs : fits s) (inside : Clock.domain (s + Clock.epoch)) :
    returns s (accepted (s + Clock.epoch)) := by
  apply runsToV2_runsV2 (inRange s hs inside)
  apply runsToV2_runsV2 (addEpoch s hs inside)
  apply runsToV2_runsV2 (wrap s)
  let t := s + Clock.epoch
  let mid := (afterAdd s).set 13 dead
  let done := mid.set 0 (put (accepted t))
  have ok : checkValV2 (accepted t) Captured.ty_3 = true := by
    change (checkValV2 (val t) ty && true) && true = true
    rw [valid]
    rfl
  refine runsV2_step (s' := state 8 5 done) ?_ ⟨3,rfl⟩
  refine evalStepV2_assign_local_callers
    (f := ⟨0,8,4,(wrapped s).set 13 dead,none,none,none⟩)
    (body := body) (bb := body.basicBlocks.get ⟨8,by decide⟩) (lid := 0) (ty := Captured.ty_3)
    (rv := .aggregateAdtEnum Captured.ty_3 1 [.move ⟨12,[]⟩])
    (l1 := mid) (l2 := done) (v := accepted t) (m1 := entryMemory) (m2 := entryMemory)
    rfl rfl rfl rfl ?_ (writePlaceDestV2_immediate_ok ok (oldOpt := none) rfl rfl) rfl
  have args : evalArgOperandsV2 body.locals ((wrapped s).set 13 dead) entryMemory [.move ⟨12,[]⟩] =
      .ok ([(Captured.ty_1,instant t)],mid,entryMemory) := rfl
  delta evalRvalueV2
  dsimp only
  rw [args]
  dsimp only
  change (if false || !checkValV2 (accepted t) Captured.ty_3 then
    Except.error FaultKind.unsupported else .ok (accepted t,mid,entryMemory)) = _
  rw [ok]
  rfl

local instance (t : Int) : Decidable (Clock.domain t) := by
  unfold Clock.domain
  infer_instance

/-- The helper returns Some exactly when the unbounded mathematical
    sum is a supported tick. This includes both signed i64 endpoints
    in the input domain. The public error mapping is a separate call. -/
theorem convert (seconds : Int64) :
    let s := seconds.toInt
    let t := s + Clock.epoch
    let q : Query := {args := [val s]}
    let out := if Clock.domain t then accepted t else rejected
    WellFormedV2 prog q ∧ decodeScalar (scalar s) = s ∧
      (Clock.domain t → decodeScalar (scalar t) = t) ∧
      ∀ o, BehaviorV2 prog q o ↔ o = .returned ⟨out,⟨[]⟩⟩ := by
  let s := seconds.toInt
  have hs : fits s := ⟨seconds.le_toInt,seconds.toInt_lt⟩
  have run : returns s (if Clock.domain (s + Clock.epoch) then
      accepted (s + Clock.epoch) else rejected) := by
    split
    · exact accept s hs (by assumption)
    · exact reject s hs (by assumption)
  have init := initialized s
  obtain ⟨safe, ret⟩ := wellFormed_and_behaviorV2_of_runsV2 init run
  refine ⟨safe, decode s hs, ?_, fun _ => ⟨behaviorV2_eq_of_runsV2 init run, ?_⟩⟩
  · intro inside
    have bounds := Clock.unix_safe _ inside
    exact decode _ ⟨bounds.2.2.1,bounds.2.2.2.1⟩
  · rintro rfl
    exact ret

#print axioms convert
end
end Occura.Input
