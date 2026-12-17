import PrefixLookup

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Prefix
noncomputable section
open Date (empty dead advance)
set_option maxRecDepth 16384
set_option maxHeartbeats 800000

abbrev loaded (ls : List LocalSlot) (n : Nat) := (ls.set 7 empty).set 10 (wide n)
abbrev base (ls : List LocalSlot) (n : Nat) := (loaded ls n).set 20 empty

theorem project (c : Option FrameState) (y : Int) (m i a n : Nat) (hn : n = 28 ∨ n = 29 ∨ n = 30 ∨ n = 31) :
    let ls := slots y m i a
    To c (monthReturn c ls n) (state c 6 9 (base ls n)) := by
  refine advance 14 _ ?_ (.refl _)
  cases c <;> rcases hn with rfl|rfl|rfl|rfl <;> rfl

abbrev i64 := MirTy.int .i64 true
abbrev pair := MirTy.tuple [i64,.bool]
abbrev result (x : Int) := Val.tuple [Wide.val x,.bool false]
theorem valid (x : Int) : checkValV2 (Wide.val x) i64 = true :=
  checkValV2_int_iff.mpr ⟨_,rfl,truncateBits_idem _ _⟩

theorem validPair (x : Int) : checkValV2 (result x) pair = true := by
  change checkValV2 (Wide.val x) i64 && true = true
  rw [valid]
  rfl

theorem accumulate (c : Option FrameState) (y : Int) (m i a n : Nat) (ha : a ≤ 366) (hn : n ≤ 31) :
    To c (state c 6 9 (base (slots y m i a) n))
       (state c 8 2 (loaded (slots y m i (a+n)) n)) := by
  let ls := base (slots y m i a) n
  let args := ls.set 20 (wide n)
  let z : Int := ↑(a+n)
  have op := Wide.checked a n z (by unfold Wide.fits; omega)
    (by unfold Wide.fits; omega) (by unfold Wide.fits z; omega) .addWithOverflow
    (.inl ⟨rfl,by omega⟩)
  refine assign c (old := none) (ty := i64) (dst := 20) (mid := ls) (final := args)
    (.use (.copy ⟨10,[]⟩)) (Wide.val n) (valid _) rfl rfl rfl rfl rfl rfl ?_
  refine assign c (old := none) (ty := pair) (dst := 21) (mid := args)
    (final := args.set 21 (put (result z)))
    (.binaryOp .addWithOverflow (.copy ⟨3,[]⟩) (.copy ⟨20,[]⟩))
    (result z) (validPair _) rfl rfl ?_ rfl rfl rfl ?_
  · have left : evalPrimitiveOperandV2 body.locals args entryMemory (.copy ⟨3,[]⟩) =
        .ok (Wide.val a,args,entryMemory) := rfl
    have right : evalPrimitiveOperandV2 body.locals args entryMemory (.copy ⟨20,[]⟩) =
        .ok (Wide.val n,args,entryMemory) := rfl
    delta evalRvalueV2
    dsimp only
    rw [left]
    dsimp only
    rw [right]
    dsimp only
    rw [op]
  refine advance 1 (state c 8 0 (args.set 21 (.partialTuple [some (Wide.val z),none]))) (by cases c <;> rfl) ?_
  refine assign c (old := some (Wide.val a)) (ty := i64) (dst := 3) (mid := args)
    (final := args.set 3 (wide z)) (.use (.move ⟨21,[.field 0 i64]⟩)) (Wide.val z)
    (valid _) rfl rfl rfl rfl rfl rfl ?_
  exact advance 1 (state c 8 2 (loaded (slots y m i (a+n)) n)) (by cases c <;> rfl) (.refl _)

theorem increment (c : Option FrameState) (y : Int) (m i a n : Nat) (hi : 1 ≤ i ∧ i < 12) :
    To c (state c 8 2 (loaded (slots y m i a) n)) (state c 1 0 (slots y m (i+1) a)) := by
  have cases : i = 1 ∨ i = 2 ∨ i = 3 ∨ i = 4 ∨ i = 5 ∨ i = 6 ∨
      i = 7 ∨ i = 8 ∨ i = 9 ∨ i = 10 ∨ i = 11 := by omega
  refine advance 7 _ ?_ (.refl _)
  cases c <;> rcases cases with rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl <;> rfl

end
end Occura.Prefix
