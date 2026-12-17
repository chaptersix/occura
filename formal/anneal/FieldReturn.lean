import FieldCarry

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Field
noncomputable section
open Decimal (put empty dead slot ty byte)
set_option maxRecDepth 16384
set_option maxHeartbeats 1200000

abbrev value (f : Bytes) (p : Part) := byte (number f p)
abbrev tuple (f : Bytes) := Val.tuple [Mir.val (yearNumber f),value f .month,value f .day,
    value f .hour,value f .minute,value f .second]
abbrev someFields (f : Bytes) := Val.adtVal 1 (.tuple [tuple f])
abbrev moves := [Operand.move ⟨44,[]⟩,.move ⟨45,[]⟩,.move ⟨55,[]⟩,
    .move ⟨65,[]⟩,.move ⟨75,[]⟩,.move ⟨85,[]⟩]
abbrev ready (f : Bytes) := previous f .second ++ row (number f .second)
abbrev movedRow (n : Nat) (a : LocalSlot) :=
  [a,flow n,dead,dead,dead,empty,dead,empty,dead,dead]
abbrev moved (f : Bytes) (a b : LocalSlot) :=
  (baseSlots f).take 43 ++ [a,b] ++ movedRow (number f .month) b ++
  movedRow (number f .day) b ++ movedRow (number f .hour) b ++
  movedRow (number f .minute) b ++ movedRow (number f .second) b
abbrev cleared (f : Bytes) := moved f empty empty
abbrev packed (f : Bytes) := moved f (put (tuple f)) dead

theorem assemble (f : Bytes) (h : ∀ p, numeric f p) :
    RunsV2 prog (fun o => o = .returned ⟨someFields f,⟨[]⟩⟩)
      (stored f .second (number f .second)) := by
  have ok (p : Part) : checkValV2 (value f p) ty = true := by
    have bound : number f p < 100 := (BasicUTC.decimal _ _ (h p).1 (h p).2).1
    exact Decimal.valid _ (by omega)
  have valid : checkValV2 (tuple f) Captured.ty_2 = true := by
    change checkValV2 (Mir.val (yearNumber f)) signed && (checkValV2 (value f .month) ty &&
      (checkValV2 (value f .day) ty && (checkValV2 (value f .hour) ty &&
      (checkValV2 (value f .minute) ty && (checkValV2 (value f .second) ty && true))))) = true
    rw [validInt,ok,ok,ok,ok,ok]
    rfl
  have wrap : checkValV2 (someFields f) Captured.ty_4 = true := by
    change checkValV2 (tuple f) Captured.ty_2 && true = true
    rw [valid]
    rfl
  let mid := moved f empty dead
  let done := mid.set 0 (put (someFields f))
  change RunsV2 _ _ (atPos 38 4 (ready f))
  refine runsToV2_runsV2 (s2 := atPos 38 12 done) ?_ ?_
  · refine assign (old := none) (ty := Captured.ty_2) (dst := 43) (mid := cleared f)
      (final := moved f (put (tuple f)) empty) (.aggregateStruct Captured.ty_2 moves)
      (tuple f) valid rfl rfl ?_ rfl rfl rfl ?_
    · have args : evalArgOperandsV2 body.locals (ready f) entryMemory moves =
          .ok ([(signed,Mir.val (yearNumber f)),(ty,value f .month),(ty,value f .day),
            (ty,value f .hour),(ty,value f .minute),(ty,value f .second)],cleared f,entryMemory) := rfl
      delta evalRvalueV2
      dsimp only
      rw [ite_bool_false (by rfl), args]
      dsimp only
      change (if false || !checkValV2 (tuple f) Captured.ty_2 then
        Except.error FaultKind.unsupported else .ok (tuple f,cleared f,entryMemory)) = _
      rw [valid]
      rfl
    refine advance 6 (atPos 38 11 (packed f)) rfl ?_
    refine assign (old := none) (ty := Captured.ty_4) (dst := 0) (mid := mid)
      (final := done) (.aggregateAdtEnum Captured.ty_4 1 [.move ⟨43,[]⟩])
      (someFields f) wrap rfl rfl ?_ rfl rfl rfl (.refl _)
    have args : evalArgOperandsV2 body.locals (packed f) entryMemory [.move ⟨43,[]⟩] =
        .ok ([(Captured.ty_2,tuple f)],mid,entryMemory) := rfl
    delta evalRvalueV2
    dsimp only
    rw [args]
    dsimp only
    change (if false || !checkValV2 (someFields f) Captured.ty_4 then
      Except.error FaultKind.unsupported else .ok (someFields f,mid,entryMemory)) = _
    rw [wrap]
    rfl
  · exact ⟨25,rfl⟩

end
end Occura.Field
