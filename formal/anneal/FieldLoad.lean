import FieldCall

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Field
noncomputable section
variable [mode : Mode]
open Decimal (put empty dead ty slot)
set_option maxRecDepth 16384
set_option maxHeartbeats 350000

abbrev atPos (b i : Nat) (ls : List LocalSlot) := ParserFrame.state ctx b i ls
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
    (later : To (atPos b (i+1) final) u) : To (atPos b i ls) u := by
  cases he : Trusted.MirSemantics.getElem? body.basicBlocks b with
  | none => simp [he] at lookup
  | some bb =>
    simp only [he, Option.bind_some] at lookup
    exact .step (evalStepV2_assign_local_callers (f := ParserFrame.frame ctx b i ls)
      (body := body) (l1 := mid) (l2 := final) (v := x)
      (m1 := entryMemory) (m2 := entryMemory) (by cases mode <;> rfl) he lookup typeOk rhs
      (writePlaceDestV2_immediate_ok valid live write) haz) later
abbrev tailSlots (f : Bytes) := (locals f).drop 25

abbrev raw (f : Bytes) (rest : List LocalSlot) : List LocalSlot :=
  [empty,put (array f),empty,dead,dead,dead,dead,dead,dead,dead,
   dead,dead,dead,dead,dead,dead,dead,dead,dead,dead,dead,dead,dead,dead,dead] ++ rest

omit mode in
theorem initialLayout (f : Bytes) : locals f = raw f (tailSlots f) := by rfl

abbrev staged (f : Bytes) (rest : List LocalSlot) : List LocalSlot :=
  [empty,put (array f),empty,slot (f 0),slot (f 1),slot (f 2),slot (f 3),
   slot (f 4),slot (f 5),slot (f 6),slot (f 7),slot (f 9),slot (f 10),
   slot (f 11),slot (f 12),slot (f 13),slot (f 14),
   dead,dead,dead,dead,dead,dead,dead,dead] ++ rest

/-- A storage-live step and a byte copy. The captured instruction fixes
    both the index into the array and the destination local. -/
theorem load {ls final : List LocalSlot} {i : Nat} {u : State} (dst : Nat) (src : Fin 15)
    (f : Bytes)
    (live : evalStepV2 prog (atPos 2 i ls) = .step (atPos 2 (i+1) (ls.set dst empty)))
    (lookup : (Trusted.MirSemantics.getElem? body.basicBlocks 2).bind
      (fun b => Trusted.MirSemantics.getElem? b.statements (i+1)) =
        some (.assign ⟨dst,[]⟩ (.use (.copy ⟨1,[.constantIndex src.val 15 false]⟩))))
    (typeOk : placeStaticTyV2 body.locals ⟨dst,[]⟩ = some ty)
    (rhs : evalRvalueV2 body.locals (ls.set dst empty) entryMemory ty
      (.use (.copy ⟨1,[.constantIndex src.val 15 false]⟩)) [] =
        .ok (octet (f src),ls.set dst empty,entryMemory))
    (old : Trusted.MirSemantics.getElem? (ls.set dst empty) dst = some empty)
    (write : setElem? (ls.set dst empty) dst (slot (f src)) = some final)
    (haz : checkAssignCopyHazardV2 body.locals (ls.set dst empty) entryMemory
      (.local dst) ty (.use (.copy ⟨1,[.constantIndex src.val 15 false]⟩)) = .ok ())
    (next : To (atPos 2 (i+2) final) u) :
    To (atPos 2 i ls) u :=
  .step live (assign _ _ (Decimal.valid _ (f src).isLt) lookup typeOk rhs old write haz next)

abbrev progress (f : Bytes) (rest : List LocalSlot) (n : Nat) :=
  (staged f rest).take n ++ (raw f rest).drop n

theorem extract (f : Bytes) (rest : List LocalSlot) :
    To (atPos 2 0 (raw f rest)) (atPos 2 28 (staged f rest)) := by
  refine load (final := progress f rest (3+1)) 3 0 f (by cases mode <;> rfl) rfl rfl rfl rfl rfl rfl ?_
  refine load (final := progress f rest (4+1)) 4 1 f (by cases mode <;> rfl) rfl rfl rfl rfl rfl rfl ?_
  refine load (final := progress f rest (5+1)) 5 2 f (by cases mode <;> rfl) rfl rfl rfl rfl rfl rfl ?_
  refine load (final := progress f rest (6+1)) 6 3 f (by cases mode <;> rfl) rfl rfl rfl rfl rfl rfl ?_
  refine load (final := progress f rest (7+1)) 7 4 f (by cases mode <;> rfl) rfl rfl rfl rfl rfl rfl ?_
  refine load (final := progress f rest (8+1)) 8 5 f (by cases mode <;> rfl) rfl rfl rfl rfl rfl rfl ?_
  refine load (final := progress f rest (9+1)) 9 6 f (by cases mode <;> rfl) rfl rfl rfl rfl rfl rfl ?_
  refine load (final := progress f rest (10+1)) 10 7 f (by cases mode <;> rfl) rfl rfl rfl rfl rfl rfl ?_
  refine load (final := progress f rest (11+1)) 11 9 f (by cases mode <;> rfl) rfl rfl rfl rfl rfl rfl ?_
  refine load (final := progress f rest (12+1)) 12 10 f (by cases mode <;> rfl) rfl rfl rfl rfl rfl rfl ?_
  refine load (final := progress f rest (13+1)) 13 11 f (by cases mode <;> rfl) rfl rfl rfl rfl rfl rfl ?_
  refine load (final := progress f rest (14+1)) 14 12 f (by cases mode <;> rfl) rfl rfl rfl rfl rfl rfl ?_
  refine load (final := progress f rest (15+1)) 15 13 f (by cases mode <;> rfl) rfl rfl rfl rfl rfl rfl ?_
  refine load (final := progress f rest (16+1)) 16 14 f (by cases mode <;> rfl) rfl rfl rfl rfl rfl rfl ?_
  exact .refl _

end
end Occura.Field
