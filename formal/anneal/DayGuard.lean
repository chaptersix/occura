import DateUnit
open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp Occura.Date Occura.Mir
namespace Occura.Valid
noncomputable section
set_option maxHeartbeats 180000
set_option maxRecDepth 8192
abbrev p := entryProgForBody Captured.program 2
abbrev put (v : Val) := LocalSlot.immediate (some v)
abbrev base (y m d : Val) :=
  [empty,put y,put m,put d,empty,empty,empty,empty,empty,dead,dead,dead,dead,dead,dead,dead]
abbrev resume (y m d v : Val) := mkState 1 0 ((base y m d).set 4 (put v)) 2
/-- The match guard promotes the Result to a two-byte allocation in
    the Profile v2 model. Byte zero is the Ok tag, byte one the length. -/
def mem (len : Nat) : MemoryState :=
  {nextAllocId := 3, allocations := [⟨2,0,.mut,[.init 0,.init len.toUInt8],true⟩]}
abbrev ls (y m d : Val) :=
  [empty,put y,put m,put d,.indirect ⟨2,0⟩,dead,dead,empty,empty,dead,
    put (.ptr ⟨some 2,1,.isize⟩),empty,empty,dead,dead,dead]
abbrev atPc (n b i : Nat) (l : List LocalSlot) := mkState b i l 2 (mem n)
abbrev raw (y m d : Val) (n : Nat) :=
  mkState 3 1 [empty,put y,put m,put d,put (ok n),dead,dead,empty,empty,dead,empty,dead,dead,dead,dead,dead] 2
abbrev rawls (y m d : Val) (n : Nat) :=
  [empty,put y,put m,put d,put (ok n),dead,dead,empty,empty,dead,empty,dead,dead,dead,dead,dead]
abbrev moved (y m d : Val) :=
  [empty,put y,put m,put d,.indirect ⟨2,0⟩,dead,dead,empty,empty,dead,empty,dead,dead,dead,dead,dead]
abbrev proj := [ProjectionElem.downcast 0, ProjectionElem.field 0 unsigned]
abbrev rv := Rvalue.ref .shared ⟨4,proj⟩
abbrev borrowed (y m d : Val) := ((ls y m d).set 11 dead).set 12 dead
def lengthCase (n : Nat) := n = 28 ∨ n = 29 ∨ n = 30 ∨ n = 31
/-- Check the actual reference projection and the resulting stack and memory. -/
theorem borrow (y m d : Val) (n : Nat) (h : lengthCase n) :
    evalStepV2 p (raw y m d n) = .step (atPc n 3 2 (borrowed y m d)) := by
  refine evalStepV2_assign_local_callers
    (f := ⟨2,3,1,rawls y m d n,none,none,none⟩) (body := Captured.body_2)
    (bb := Captured.body_2.basicBlocks.get ⟨3,by decide⟩) (lid := 10)
    (ty := .ref .shared unsigned) (rv := rv) (l1 := moved y m d) (l2 := borrowed y m d)
    (v := .ptr ⟨some 2,1,.isize⟩) (m1 := mem n) (m2 := mem n)
    rfl rfl rfl rfl ?_ rfl rfl
  rcases h with rfl | rfl | rfl | rfl <;> rfl

abbrev dec (b : Nat) := decodeScalar ⟨.i8,false,BitVec.ofNat 128 b⟩
theorem dec_eq (d : Nat) (hd : d < 256) : dec d = (d : Int) := by
  unfold dec
  rw [decodeScalar_unsigned_of_lt]
  · rw [BitVec.toNat_ofNat, Nat.mod_eq_of_lt (by omega)]
    rfl
  · rw [BitVec.toNat_ofNat]
    change d % 2^128 < 256
    omega

abbrev upper (y m d : Val) :=
  [empty,put y,put m,put d,.indirect ⟨2,0⟩,dead,dead,empty,empty,dead,
    put (.ptr ⟨some 2,1,.isize⟩),dead,dead,empty,empty,dead]
abbrev after (y m d : Val) (b : Bool) :=
  (((upper y m d).set 13 (flag b)).set 15 empty)

abbrev result (b : Bool) := fun o => o = TerminalOut.returned ⟨.bool b,⟨[]⟩⟩
theorem via {s : State} {post : TerminalOut → Prop} (n : Nat) (t : State)
    (steps : walk 2 n s = some t) (later : RunsV2 p post t) : RunsV2 p post s :=
  runsToV2_runsV2 (advance n t steps (.refl _)) later

theorem copyDay {b i dst : Nat} {l l' : List LocalSlot} {memory : MemoryState}
    {post : TerminalOut → Prop} (d : Nat) (hd : d < 256)
    (lookup : (Trusted.MirSemantics.getElem? Captured.body_2.basicBlocks b).bind
      (fun bb => Trusted.MirSemantics.getElem? bb.statements i) =
      some (.assign ⟨dst,[]⟩ (.use (.copy ⟨3,[]⟩))))
    (ht : placeStaticTyV2 Captured.body_2.locals ⟨dst,[]⟩ = some unsigned)
    (read : evalRvalueV2 Captured.body_2.locals l memory unsigned (.use (.copy ⟨3,[]⟩)) [] =
      .ok (byte d,l,memory))
    (live : Trusted.MirSemantics.getElem? l dst = some empty)
    (set : setElem? l dst (put (byte d)) = some l')
    (haz : checkAssignCopyHazardV2 Captured.body_2.locals l memory (.local dst) unsigned
      (.use (.copy ⟨3,[]⟩)) = .ok ())
    (rest : RunsV2 p post (mkState b (i+1) l' 2 memory)) :
    RunsV2 p post (mkState b i l 2 memory) := by
  cases he : Trusted.MirSemantics.getElem? Captured.body_2.basicBlocks b with
  | none => simp [he] at lookup
  | some bb =>
    simp only [he, Option.bind_some] at lookup
    exact runsV2_step (evalStepV2_assign_local_callers (f := ⟨2,b,i,l,none,none,none⟩)
      (body := Captured.body_2) (l1 := l) (l2 := l') (v := byte d)
      (m1 := memory) (m2 := memory) rfl he lookup ht read
      (writePlaceDestV2_immediate_ok (checkMonth d hd) live set) haz) rest

/-- Symbolic comparisons against the borrowed month length for every u8 day. -/
theorem bounds (y m : Val) (d n : Nat) (hd : d < 256) (hn : lengthCase n) :
    RunsV2 p (result (decide (1 ≤ d ∧ d ≤ n))) (resume y m (byte d) (ok n)) := by
  refine via 6 (raw y m (byte d) n) ?_ ?_
  · rcases hn with rfl|rfl|rfl|rfl <;> rfl
  refine runsV2_step (borrow y m (byte d) n hn) ?_
  refine via 2 (atPc n 3 4 (ls y m (byte d))) rfl ?_
  refine copyDay (dst := 12) (l' := (ls y m (byte d)).set 12 (put (byte d))) d hd
    rfl rfl rfl rfl rfl rfl ?_
  refine via 1 (atPc n 3 6 ((ls y m (byte d)).set 11 (flag (decide (dec d ≥ 1))))) rfl ?_
  rw [dec_eq d hd]
  by_cases lo : 1 ≤ d
  · rw [decide_eq_true (show (d : Int) ≥ 1 by omega)]
    refine via 5 (atPc n 4 4 (upper y m (byte d))) rfl ?_
    refine copyDay (dst := 14) (l' := (upper y m (byte d)).set 14 (put (byte d))) d hd
      rfl rfl rfl rfl rfl rfl ?_
    refine via 3 (atPc n 4 8 (after y m (byte d) (decide (dec d ≤ dec n)))) ?_ ?_
    · rcases hn with rfl|rfl|rfl|rfl <;> rfl
    rw [dec_eq d hd, dec_eq n (by unfold lengthCase at hn; omega)]
    by_cases hi : d ≤ n
    · rw [decide_eq_true (show (d : Int) ≤ n by omega), decide_eq_true (And.intro lo hi)]
      refine ⟨16, ?_⟩
      rcases hn with rfl|rfl|rfl|rfl <;> rfl
    · rw [decide_eq_false (show ¬(d : Int) ≤ n by omega), decide_eq_false (show ¬(1 ≤ d ∧ d ≤ n) by omega)]
      exact ⟨16, by rfl⟩
  · rw [decide_eq_false (show ¬(d : Int) ≥ 1 by omega), decide_eq_false (show ¬(1 ≤ d ∧ d ≤ n) by omega)]
    exact ⟨16, by rfl⟩

end
end Occura.Valid
