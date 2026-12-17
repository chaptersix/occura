import ParserFrame
import DateUnit
import Wide
import MonthSum

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Prefix
noncomputable section
set_option maxRecDepth 16384
set_option maxHeartbeats 700000

abbrev body := Captured.body_4
abbrev prog := entryProgForBody Captured.program 4
abbrev context : Option FrameState → ParserFrame.Context
  | none => ⟨4,4,none,none,[]⟩
  | some f => ⟨8,4,some ⟨28,[]⟩,some 11,[f]⟩
abbrev state (c : Option FrameState) := ParserFrame.state (context c)
abbrev put (v : Val) := LocalSlot.immediate (some v)
abbrev wide (x : Int) := put (Wide.val x)
abbrev small (i : Nat) := put (Date.byte i)
abbrev To (c : Option FrameState) := Date.To (context c).root
open Date (empty dead advance)
abbrev slots (y : Int) (m i a : Nat) : List LocalSlot :=
  [empty,Date.slot y,small m,wide a,small i,put .unit,put .unit,dead,dead,dead,
   dead,dead,dead,dead,empty,dead,dead,empty,empty,put .unit,dead,empty,empty,empty,dead,empty]

abbrev start (y : Int) (m : Nat) :=
  state none 0 0 (initLocalsLoop body [Mir.val y, Date.byte m] 0 body.locals)

theorem entry (y : Int) (m : Nat) (hm : m ≤ 12) :
    initStateV2 prog {args := [Mir.val y,Date.byte m]} = .ok (start y m) ∧
    To none (start y m) (state none 1 0 (slots y m 1 0)) := by
  have hc : checkArgsMatchV2 [Mir.val y,Date.byte m] [Date.signed,Date.unsigned] = true :=
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,Date.checkYear y,
      checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,Date.checkMonth m (by omega),rfl⟩⟩
  constructor
  · exact initStateV2_ok_of (p := prog) (q := {args := [Mir.val y,Date.byte m]})
      (body := body) rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl hc rfl rfl
  · exact advance 6 (state none 1 0 (slots y m 1 0)) rfl (.refl _)

theorem assign (c : Option FrameState) {old : Option Val} {ty : MirTy} {b i dst : Nat} {ls mid final : List LocalSlot}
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
    (later : To c (state c b (i+1) final) u) : To c (state c b i ls) u := by
  cases he : Trusted.MirSemantics.getElem? body.basicBlocks b with
  | none => simp [he] at lookup
  | some bb =>
    simp only [he, Option.bind_some] at lookup
    exact .step (evalStepV2_assign_local_callers (f := ParserFrame.frame (context c) b i ls)
      (body := body) (l1 := mid) (l2 := final) (v := x)
      (m1 := entryMemory) (m2 := entryMemory) (by cases c <;> rfl) he lookup typeOk rhs
      (writePlaceDestV2_immediate_ok valid live write) haz) later

theorem lt (i m : Nat) (hi : i ≤ 12) (hm : m ≤ 12) :
    evalBinOp .lt (Date.byte i) (Date.byte m) = .ok (.bool (decide (i < m))) := by
  unfold Date.byte
  delta evalBinOp
  dsimp only
  rw [ite_bool_false (by rfl), ite_bool_false (by rfl)]
  have dec (x : Nat) (hx : x ≤ 12) :
      decodeScalar ⟨.i8,false,BitVec.ofNat 128 x⟩ = x := by
    have h : (BitVec.ofNat 128 x).toNat < 256 := by rw [BitVec.toNat_ofNat]; omega
    change Int.ofNat (truncateBits .i8 (BitVec.ofNat 128 x)).toNat = _
    rw [truncateBits_of_toNat_lt (w := .i8) h, BitVec.toNat_ofNat]
    change ((x % 2^128 : Nat) : Int) = (x : Int)
    omega
  rw [dec i hi,dec m hm]
  simp

abbrev compared (ls : List LocalSlot) := ((ls.set 7 empty).set 8 empty).set 9 empty
abbrev guard (ls : List LocalSlot) (b : Bool) := (compared ls).set 7 (Date.flag b)

theorem compare (c : Option FrameState) (y : Int) (m i a : Nat)
    (hi : i ≤ 12) (hm : m ≤ 12) :
    let ls := slots y m i a
    To c (state c 1 0 ls) (state c 1 6 (guard ls (decide (i < m)))) := by
  let ls := slots y m i a
  let base := (ls.set 7 empty).set 8 empty
  let first := base.set 8 (small i)
  let both := (first.set 9 empty).set 9 (small m)
  refine advance 2 (state c 1 2 base) (by cases c <;> rfl) ?_
  refine assign c (old := none) (ty := Date.unsigned) (dst := 8) (mid := base) (final := first)
    (.use (.copy ⟨4,[]⟩)) (Date.byte i) (Date.checkMonth i (by omega))
    rfl rfl rfl rfl rfl rfl ?_
  refine advance 1 (state c 1 4 (first.set 9 empty)) (by cases c <;> rfl) ?_
  refine assign c (old := none) (ty := Date.unsigned) (dst := 9) (mid := first.set 9 empty)
    (final := both) (.use (.copy ⟨2,[]⟩)) (Date.byte m) (Date.checkMonth m (by omega))
    rfl rfl rfl rfl rfl rfl ?_
  refine assign c (old := none) (ty := .bool) (dst := 7) (mid := compared ls)
    (final := guard ls (decide (i < m))) (.binaryOp .lt (.move ⟨8,[]⟩) (.move ⟨9,[]⟩))
    (.bool (decide (i < m))) rfl rfl rfl ?_ rfl rfl rfl (.refl _)
  have left : evalPrimitiveOperandV2 body.locals both entryMemory (.move ⟨8,[]⟩) =
      .ok (Date.byte i,(compared ls).set 9 (small m),entryMemory) := rfl
  have right : evalPrimitiveOperandV2 body.locals ((compared ls).set 9 (small m)) entryMemory
      (.move ⟨9,[]⟩) = .ok (Date.byte m,compared ls,entryMemory) := rfl
  delta evalRvalueV2
  dsimp only
  rw [left]
  dsimp only
  rw [right]
  dsimp only
  rw [lt i m hi hm]

end
end Occura.Prefix
