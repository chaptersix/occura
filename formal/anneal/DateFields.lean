import MonthTest
open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Conversion
noncomputable section
set_option maxRecDepth 16384
set_option maxHeartbeats 500000

/-- Exact i64 to u8 cast on the day field, before filling the Date. -/
theorem dayBits (d : Nat) (hd : d < 256) :
    truncateBits .i8 (BitVec.ofNat 128 (bvOfInt 128 (decodeScalar (Wide.scalar d))).toNat) =
      BitVec.ofNat 128 d := by
  rw [Wide.decode _ (by unfold Wide.fits; omega), BitVec.ofNat_toNat]
  change truncateBits .i8 (bvOfInt 128 (Int.ofNat d)) = _
  apply BitVec.eq_of_toNat_eq
  rw [truncateBits_bvOfInt_ofNat_toNat, BitVec.toNat_ofNat]
  change d % 256 = d % 2^128
  omega

abbrev fields (day y : Int) (m d : Nat) : List LocalSlot :=
  [empty,Jan.slot day,.dead,.dead,.dead,.dead,.dead,.dead,.dead,.dead,
   .dead,int y,int (y+1),.dead,.dead,put .unit,.dead,.dead,.dead,.dead,
   empty,.dead,.dead,.dead,.dead,empty,empty,empty,empty,empty,
   .dead,.dead,.dead,.dead,.dead,.dead,empty,.dead,empty,Jan.slot d,
   .dead,.dead,.dead,.dead,empty,empty,put (byte m),empty,Jan.slot (Civil.length y m),.dead,
   .dead,.dead,empty,.dead,.dead,empty,empty,put .unit,put .unit,empty,
   .dead,.dead,empty,int y,put (byte m),empty,empty,.dead,.dead,empty,
   empty]
abbrev readyFields (day y : Int) (m d : Nat) :=
  ((((fields day y m d).set 65 (put (byte d))).set 66 .dead).set 67 (Jan.slot day))

theorem fill (day y : Int) (m d : Nat) (hm : m < 256) (hd : d < 256) :
    To (state 30 0 (compared day y m d (Civil.length y m)))
      (state 30 13 (readyFields day y m d)) := by
  let base := fields day y m d
  let a := (((base.set 63 empty).set 64 .dead).set 65 .dead).set 66 .dead
  let b := ((base.set 64 empty).set 65 .dead).set 66 .dead
  let c := ((base.set 65 (put (byte d))).set 66 .dead).set 67 empty
  refine advance 3 (state 30 3 a) rfl ?_
  refine assign (old := none) (ty := i32) (dst := 63) (mid := a)
    (final := a.set 63 (int y)) (.use (.copy ⟨11,[]⟩)) (Mir.val y) (validYear _)
    rfl rfl rfl rfl rfl rfl ?_
  refine advance 1 (state 30 5 b) rfl ?_
  refine assign (old := none) (ty := Date.unsigned) (dst := 64) (mid := b)
    (final := b.set 64 (put (byte m))) (.use (.copy ⟨46,[]⟩)) (byte m) (Date.checkMonth m hm)
    rfl rfl rfl rfl rfl rfl ?_
  refine advance 2 (state 30 8 base) rfl ?_
  refine assign (old := none) (ty := Jan.i64) (dst := 66) (mid := base)
    (final := base.set 66 (Jan.slot d)) (.use (.copy ⟨39,[]⟩)) (Wide.val d) (Jan.valid _)
    rfl rfl rfl rfl rfl rfl ?_
  refine assign (old := none) (ty := Date.unsigned) (dst := 65) (mid := base)
    (final := base.set 65 (put (byte d))) (.cast .intToInt (.move ⟨66,[]⟩) Date.unsigned)
    (byte d) (Date.checkMonth d hd) rfl rfl ?_ rfl rfl rfl ?_
  · unfold byte
    rw [← dayBits d hd]
    rfl
  refine advance 2 (state 30 12 c) rfl ?_
  exact assign (old := none) (ty := Jan.i64) (dst := 67) (mid := c)
    (final := readyFields day y m d) (.use (.copy ⟨1,[]⟩)) (Wide.val day) (Jan.valid _)
    rfl rfl rfl rfl rfl rfl (.refl _)
end
end Occura.Conversion
