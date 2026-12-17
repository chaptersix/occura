import DecimalOps

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Decimal
noncomputable section
set_option maxRecDepth 8192
set_option maxHeartbeats 500000

abbrev initial (a b : Nat) := initLocalsLoop body [byte a,byte b] 0 body.locals
abbrev slots (a b : Nat) : List LocalSlot :=
  [empty,slot a,slot b,dead,dead,dead,empty,empty,empty,empty,
   dead,dead,dead,dead,empty,empty,dead,dead,empty,empty]
abbrev packed (a b : Nat) := Val.tuple [byte a,byte b]
abbrev ready (a b : Nat) := (slots a b).set 3 (put (packed a b))

theorem entry (a b : Nat) (ha : a < 256) (hb : b < 256) :
    initStateV2 prog {args := [byte a,byte b]} = .ok (state standalone 0 0 (initial a b)) := by
  have hc : checkArgsMatchV2 [byte a,byte b] [ty,ty] = true :=
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,valid a ha,
      checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,valid b hb,rfl⟩⟩
  exact initStateV2_ok_of (p := prog) (q := {args := [byte a,byte b]})
      (body := body) rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl hc rfl rfl

theorem pack (c : Context) (a b : Nat) (ha : a < 256) (hb : b < 256) :
    To c (state c 0 0 (initial a b)) (state c 0 9 (ready a b)) := by
  let ls := ((slots a b).set 3 empty).set 4 empty
  let first := (ls.set 4 (slot a)).set 5 empty
  let both := first.set 5 (slot b)
  let mid := ls.set 5 empty
  refine advance 2 (state c 0 2 ls) (by obtain ⟨_,_,_,_|_⟩ := c <;> rfl) ?_
  refine assign (old := none) (ty := ty) (dst := 4) (mid := ls) (final := ls.set 4 (slot a))
    (.use (.copy ⟨1,[]⟩)) (byte a) (valid a ha) rfl rfl rfl rfl rfl rfl ?_
  refine advance 1 (state c 0 4 first) (by obtain ⟨_,_,_,_|_⟩ := c <;> rfl) ?_
  refine assign (old := none) (ty := ty) (dst := 5) (mid := first) (final := both)
    (.use (.copy ⟨2,[]⟩)) (byte b) (valid b hb) rfl rfl rfl rfl rfl rfl ?_
  have fields : checkValV2List [byte a,byte b] [ty,ty] = true := by
    change (checkValV2 (byte a) ty && (checkValV2 (byte b) ty && true)) = true
    rw [valid a ha,valid b hb]
    rfl
  have ok : checkValV2 (packed a b) Captured.ty_0 = true := fields
  refine assign (old := none) (ty := Captured.ty_0) (dst := 3) (mid := mid)
    (final := mid.set 3 (put (packed a b))) (.aggregateStruct Captured.ty_0
      [.move ⟨4,[]⟩,.move ⟨5,[]⟩]) (packed a b) ok rfl rfl ?_ rfl rfl rfl ?_
  · have args : evalArgOperandsV2 body.locals both entryMemory [.move ⟨4,[]⟩,.move ⟨5,[]⟩] =
        .ok ([(ty,byte a),(ty,byte b)],mid,entryMemory) := rfl
    delta evalRvalueV2
    dsimp only
    rw [args]
    dsimp only
    change (if false || !checkValV2List [byte a,byte b] [ty,ty] then
      Except.error FaultKind.unsupported else .ok (packed a b,mid,entryMemory)) = _
    rw [fields]
    rfl
  exact advance 3 (state c 0 9 (ready a b)) (by obtain ⟨_,_,_,_|_⟩ := c <;> rfl) (.refl _)

end
end Occura.Decimal
