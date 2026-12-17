import DateFields
import MonthLoop

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Conversion
noncomputable section
set_option maxRecDepth 16384
set_option maxHeartbeats 500000

/-- Date is a struct with year, month, day of month and original day index
    in declaration order. The profile models its field values as a tuple. -/
abbrev dateVal (day y : Int) (m d : Nat) :=
  Val.tuple [Mir.val y,byte m,byte d,Wide.val day]
abbrev operands := [Operand.move ⟨63,[]⟩,.move ⟨64,[]⟩,.move ⟨65,[]⟩,.move ⟨67,[]⟩]
abbrev cleared (day y : Int) (m d : Nat) :=
  ((((fields day y m d).set 63 empty).set 64 empty).set 66 .dead).set 67 empty
abbrev complete (day y : Int) (m d : Nat) : List LocalSlot :=
  [put (dateVal day y m d),Jan.slot day,.dead,.dead,.dead,.dead,.dead,.dead,.dead,.dead,
   .dead,.dead,.dead,.dead,.dead,put .unit,.dead,.dead,.dead,.dead,
   empty,.dead,.dead,.dead,.dead,empty,empty,empty,empty,empty,
   .dead,.dead,.dead,.dead,.dead,.dead,empty,.dead,empty,.dead,
   .dead,.dead,.dead,.dead,empty,empty,.dead,.dead,.dead,.dead,
   .dead,.dead,empty,.dead,.dead,empty,empty,put .unit,.dead,.dead,
   .dead,.dead,empty,.dead,.dead,.dead,.dead,.dead,.dead,empty,
   empty]

theorem validDate (day y : Int) (m d : Nat) (hm : m < 256) (hd : d < 256) :
    checkValV2 (dateVal day y m d) Captured.ty_6 = true := by
  change checkValV2 (Mir.val y) i32 && (checkValV2 (Date.byte m) Date.unsigned &&
    (checkValV2 (Date.byte d) Date.unsigned && (checkValV2 (Wide.val day) Jan.i64 && true))) = true
  rw [validYear, Date.checkMonth _ hm, Date.checkMonth _ hd, Jan.valid]
  rfl

theorem construct (day y : Int) (m d : Nat) (hm : m < 256) (hd : d < 256) :
    To (state 30 13 (readyFields day y m d)) (state 30 26 (complete day y m d)) := by
  let mid := cleared day y m d
  let v := dateVal day y m d
  have valid := validDate day y m d hm hd
  refine assign (old := none) (ty := Captured.ty_6) (dst := 0) (mid := mid)
    (final := mid.set 0 (put v)) (.aggregateStruct Captured.ty_6 operands) v valid
    rfl rfl ?_ rfl rfl rfl ?_
  · have args : evalArgOperandsV2 body.locals (readyFields day y m d) entryMemory operands =
        .ok ([(i32,Mir.val y),(Date.unsigned,byte m),(Date.unsigned,byte d),(Jan.i64,Wide.val day)],
          mid,entryMemory) := rfl
    delta evalRvalueV2
    dsimp only
    rw [ite_bool_false (by rfl), args]
    dsimp only
    change (if false || !checkValV2 (dateVal day y m d) Captured.ty_6 then
      Except.error FaultKind.unsupported else .ok (v,mid,entryMemory)) = _
    rw [valid]
    rfl
  exact advance 12 (state 30 26 (complete day y m d)) rfl (.refl _)

theorem returnDate (day y : Int) (m d : Nat) (hm : m < 256) (hd : d < 256) :
    RunsV2 prog (fun o => o = .returned ⟨dateVal day y m d,⟨[]⟩⟩)
      (selectedDate day y m d) := by
  apply runsToV2_runsV2 (fill day y m d hm hd)
  apply runsToV2_runsV2 (construct day y m d hm hd)
  exact runsV2_done (out := .returned ⟨dateVal day y m d,⟨[]⟩⟩) rfl rfl

end
end Occura.Conversion
