import ParserTick
import DecimalOps
import Scalar

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Parser
noncomputable section
open ParserFrame (put empty dead assign advance)
set_option maxRecDepth 16384
set_option maxHeartbeats 1600000

structure Fields where
  source : Val
  year : Int
  month : Nat
  d : Nat
  h : Nat
  m : Nat
  s : Nat

abbrev locals (f : Fields) := [empty,put f.source,empty,put (Mir.val f.year),Decimal.slot f.month,
  Decimal.slot f.d,Decimal.slot f.h,Decimal.slot f.m,Decimal.slot f.s,dead,dead,empty,
  dead,dead,dead,dead,dead,dead,dead,dead,dead,dead,empty,empty,empty]
abbrev front (f : Fields) : Prefix := fun i => (locals f)[i.val]'(by exact i.isLt)
abbrev numeric (f : Fields) := Tick.calendar f.year f.month f.d f.h f.m f.s
abbrev offsets (f : Fields) := locals f ++
  [empty,Tick.slot (Series.jan f.year),dead,Tick.slot (Civil.before f.year f.month)]
abbrev afterMonth (f : Fields) := offsets f ++
  [empty,empty,dead,dead,dead,dead,dead,dead,dead,dead]
abbrev stage (f : Fields) (a b c d e g i j : LocalSlot) :=
  offsets f ++ [dead,dead,a,b,c,d,e,g,i,j]

abbrev accepted (t : Int) := Val.adtVal 3 (.tuple [Wide.val t])
abbrev returns (v : Val) := RunsV2 prog (fun o => o = .returned ⟨v,⟨[]⟩⟩)
abbrev suffixSlots (pre : Prefix) (v : LocalSlot) :=
  List.ofFn pre ++ [v,dead,dead,dead,dead,dead,dead,dead,dead,dead,dead,dead,dead,dead]

theorem finish (f : Fields) (t : Int) :
    returns (accepted t) (state 12 0 (resumed (front f) t)) := by
  let ls := suffixSlots (front f) (Tick.slot t)
  let mid := suffixSlots (front f) empty
  let done := mid.set 0 (put (accepted t))
  have ok : checkValV2 (accepted t) Captured.ty_21 = true := by
    change checkValV2 (Wide.val t) Tick.ty && true = true
    rw [Tick.valid]
    rfl
  refine runsToV2_runsV2 (s2 := state 12 7 done) ?_ ?_
  · refine advance 6 (state 12 6 ls) rfl ?_
    refine assign (body := body) (old := none) (ty := Captured.ty_21) (dst := 0)
      (mid := mid) (final := done) rfl (.aggregateAdtEnum Captured.ty_21 3 [.move ⟨25,[]⟩])
      (accepted t) ok rfl rfl ?_ ?_ rfl rfl (.refl _)
    · have args : evalArgOperandsV2 body.locals ls entryMemory [.move ⟨25,[]⟩] =
          .ok ([(Tick.ty,Wide.val t)],mid,entryMemory) := rfl
      delta evalRvalueV2
      dsimp only
      rw [args]
      dsimp only
      change (if false || !checkValV2 (accepted t) Captured.ty_21 then
        Except.error FaultKind.unsupported else .ok (accepted t,mid,entryMemory)) = _
      rw [ok]
      rfl
    · rfl
  · exact ⟨9,rfl⟩

theorem castByte (n : Nat) (h : n < 256) :
    BitVec.ofNat 128 (truncateBits .i8 (BitVec.ofNat 128 n)).toNat =
      bvOfInt 128 n := by
  rw [truncateBits_of_toNat_lt,BitVec.ofNat_toNat]
  · apply BitVec.eq_of_toNat_eq
    simp [bvOfInt,intEmod]
    change n % 2^128 = (n % 2^128) % 2^128
    omega
  rw [BitVec.toNat_ofNat]
  change n % 2^128 < 256
  omega

local macro "widen" src:num tmp:num dest:num ls:term:max x:term:max bound:term:max : tactic =>
  `(tactic| (
    refine assign (body := body) (old := none) (ty := Decimal.ty) (dst := $tmp)
      (mid := $ls) (final := List.set $ls $tmp (Decimal.slot $x)) rfl
      (.use (.copy ⟨$src,[]⟩)) (Decimal.byte $x) (Decimal.valid _ $bound)
      rfl rfl rfl rfl rfl rfl ?_
    refine assign (body := body) (old := none) (ty := Tick.ty) (dst := $dest)
      (mid := $ls) (final := List.set $ls $dest (Tick.slot $x)) rfl
      (.cast .intToInt (.move ⟨$tmp,[]⟩) Tick.ty) (Wide.val $x) (Tick.valid _)
      rfl rfl ?_ rfl rfl rfl ?_
    · unfold Wide.val Wide.scalar
      rw [← castByte $x $bound]
      rfl))

theorem prepare (f : Fields) (hd : f.d < 256) (hh : f.h < 256)
    (hm : f.m < 256) (hs : f.s < 256) :
    To (state 11 0 (afterMonth f)) (state 11 22 (ready (front f) (numeric f))) := by
  let a := stage f empty empty dead dead dead dead dead dead
  let b := stage f (Tick.slot f.d) dead empty empty dead dead dead dead
  let c := stage f (Tick.slot f.d) dead (Tick.slot f.h) dead empty empty dead dead
  let d := stage f (Tick.slot f.d) dead (Tick.slot f.h) dead (Tick.slot f.m) dead empty empty
  refine advance 4 (state 11 4 a) rfl ?_
  widen 5 32 31 a f.d hd
  refine advance 3 (state 11 9 b) rfl ?_
  widen 6 34 33 b f.h hh
  refine advance 3 (state 11 14 c) rfl ?_
  widen 7 36 35 c f.m hm
  refine advance 3 (state 11 19 d) rfl ?_
  widen 8 38 37 d f.s hs
  exact advance 1 (state 11 22 (ready (front f) (numeric f))) rfl (.refl _)

/-- Start immediately after days_before_month has returned. Both offsets
    must already be correct. The remaining execution is fully checked. -/
theorem acceptedTail (f : Fields) (date : Civil.supported f.year f.month f.d)
    (time : Clock.validTime f.h f.m f.s) :
    let t := Clock.tick (Civil.ordinal f.year f.month f.d) f.h f.m f.s
    Clock.domain t ∧ Clock.parts t = ((f.year,f.month,f.d),↑f.h,↑f.m,↑f.s) ∧
      returns (accepted t) (state 11 0 (afterMonth f)) := by
  have model := Clock.encode date time
  have ok : Tick.bounds (numeric f) :=
    ⟨Civil.jan_mono 1 _ date.1,Int.natCast_nonneg _,
      by change 1 ≤ (f.d : Int); exact_mod_cast date.2.2.2.2.1,(Civil.encode_date date).2.1,time⟩
  have bound := BasicUTC.dayBound f.year f.month date.2.2.2.1
  have last := date.2.2.2.2.2
  unfold Clock.validTime at time
  refine ⟨model.1,model.2,?_⟩
  apply runsToV2_runsV2 (prepare f (by omega) (by omega) (by omega) (by omega))
  apply runsToV2_runsV2 (tickCall (front f) (numeric f) ok)
  exact finish f _

#print axioms acceptedTail
end
end Occura.Parser
