import Captured
import Anneal.MirWp.V2StepShield

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.ParserFrame
noncomputable section
set_option maxRecDepth 8192

/-- Keep the entry, current body and suspended caller explicit. -/
structure Context where
  root : Nat
  active : Nat
  dest : Option Place
  target : Option BasicBlockId
  callers : List FrameState

abbrev prog (c : Context) := entryProgForBody Captured.program c.root
abbrev frame (c : Context) (b i : Nat) (ls : List LocalSlot) : FrameState :=
  ⟨c.active,b,i,ls,none,c.dest,c.target⟩
abbrev stateWith (cm : CallerMemory) (m : MemoryState) (c : Context) (b i : Nat) (ls : List LocalSlot) :=
  stackStateV2 (frame c b i ls :: c.callers) cm m
abbrev state (c : Context) (b i : Nat) (ls : List LocalSlot) :=
  stateWith ⟨[]⟩ entryMemory c b i ls
abbrev To (c : Context) := RunsToV2 (prog c)
abbrev put (v : Val) := LocalSlot.immediate (some v)
abbrev empty := LocalSlot.immediate none
abbrev dead := LocalSlot.dead

def walk (c : Context) : Nat → State → Option State
  | 0, s => some s
  | n+1, s => match evalStepV2 (prog c) s with
    | .step t => walk c n t
    | _ => none

theorem advance {c : Context} {s u : State} (n : Nat) (t : State)
    (steps : walk c n s = some t) (next : To c t u) : To c s u := by
  induction n generalizing s with
  | zero => simp [walk] at steps; exact steps.symm ▸ next
  | succ n ih =>
    rw [walk] at steps
    cases h : evalStepV2 (prog c) s <;> rw [h] at steps
    · exact .step h (ih steps)
    all_goals contradiction

theorem assignWith {cm : CallerMemory} {m : MemoryState} {c : Context} {body : Body} {old : Option Val} {ty : MirTy} {b i dst : Nat} {ls mid final : List LocalSlot}
    {u : State}
    (active : Trusted.MirSemantics.getElem? Captured.program.bodies c.active = some body)
    (rv : Rvalue) (x : Val) (valid : checkValV2 x ty = true)
    (lookup : (Trusted.MirSemantics.getElem? body.basicBlocks b).bind
      (fun bb => Trusted.MirSemantics.getElem? bb.statements i) = some (.assign ⟨dst,[]⟩ rv))
    (typeOk : placeStaticTyV2 body.locals ⟨dst,[]⟩ = some ty)
    (rhs : evalRvalueV2 body.locals ls m ty rv body.vtables =
       .ok (x, mid, m))
    (live : Trusted.MirSemantics.getElem? mid dst = some (.immediate old))
    (write : setElem? mid dst (put x) = some final)
    (haz : checkAssignCopyHazardV2 body.locals ls m
       (.local dst) ty rv = .ok ())
    (later : To c (stateWith cm m c b (i+1) final) u) : To c (stateWith cm m c b i ls) u := by
  cases he : Trusted.MirSemantics.getElem? body.basicBlocks b with
  | none => simp [he] at lookup
  | some bb =>
    simp only [he, Option.bind_some] at lookup
    exact .step (evalStepV2_assign_local_callers (f := frame c b i ls)
      (body := body) (l1 := mid) (l2 := final) (v := x)
      (m1 := m) (m2 := m) active he lookup typeOk rhs
      (writePlaceDestV2_immediate_ok valid live write) haz) later

theorem assign {c : Context} {body : Body} {old : Option Val} {ty : MirTy} {b i dst : Nat} {ls mid final : List LocalSlot}
    {u : State}
    (active : Trusted.MirSemantics.getElem? Captured.program.bodies c.active = some body)
    (rv : Rvalue) (x : Val) (valid : checkValV2 x ty = true)
    (lookup : (Trusted.MirSemantics.getElem? body.basicBlocks b).bind
      (fun bb => Trusted.MirSemantics.getElem? bb.statements i) = some (.assign ⟨dst,[]⟩ rv))
    (typeOk : placeStaticTyV2 body.locals ⟨dst,[]⟩ = some ty)
    (rhs : evalRvalueV2 body.locals ls entryMemory ty rv body.vtables =
       .ok (x, mid, entryMemory))
    (live : Trusted.MirSemantics.getElem? mid dst = some (.immediate old))
    (write : setElem? mid dst (put x) = some final)
    (haz : checkAssignCopyHazardV2 body.locals ls entryMemory
       (.local dst) ty rv = .ok ())
    (later : To c (state c b (i+1) final) u) : To c (state c b i ls) u := by
  exact assignWith active rv x valid lookup typeOk rhs live write haz later
end
end Occura.ParserFrame
