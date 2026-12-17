import DecimalGuard

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Decimal
noncomputable section
set_option maxRecDepth 8192
set_option maxHeartbeats 650000

abbrev pairTy := MirTy.tuple [ty,.bool]
abbrev partialSlot (x : Nat) := LocalSlot.partialTuple [some (byte x),none]
abbrev valueOf (n : Nat) := Rvalue.use (.move ⟨n,[.field 0 ty]⟩)

theorem validPair (x : Nat) (h : x < 256) : checkValV2 (checked x) pairTy = true := by
  change checkValV2 (byte x) ty && true = true
  rw [valid x h]
  rfl

abbrev work (a b : Nat) := (ready a b).set 10 empty
abbrev tens (a b : Nat) := (work a b).set 11 (slot (10 * (a - 48)))
abbrev digits (a b : Nat) := (tens a b).set 16 (slot (b - 48))

theorem first (c : Context) (a b : Nat) (ha : BasicUTC.digit a) :
    To c (accepts c a b) (state c 7 2 (tens a b)) := by
  unfold BasicUTC.digit at ha
  let x := a - 48
  let z := 10 * x
  have hx : x < 10 := by unfold x; omega
  have hz : z < 100 := by unfold z; omega
  let base := (work a b).set 11 empty
  let raw := (base.set 12 empty).set 13 empty
  let copied := raw.set 13 (slot a)
  let digit := base.set 12 (slot x)
  refine advance 4 (state c 3 4 raw) (by obtain ⟨_,_,_,_|_⟩ := c <;> rfl) ?_
  refine assign (old := none) (ty := ty) (dst := 13) (mid := raw) (final := copied)
    (.use (.copy ⟨1,[]⟩)) (byte a) (valid _ (by omega)) rfl rfl rfl rfl rfl rfl ?_
  have sub := arithmetic .subWithOverflow a 48 x (by omega) (by decide) (by omega)
    (.inl ⟨rfl,by unfold x; omega⟩)
  refine assign (old := none) (ty := pairTy) (dst := 14) (mid := copied)
    (final := copied.set 14 (put (checked x))) (.binaryOp .subWithOverflow (.copy ⟨13,[]⟩) (lit 48))
    (checked x) (validPair _ (by omega)) rfl rfl (binary (by simp) sub rfl rfl) rfl rfl rfl ?_
  refine advance 1 (state c 6 0 (copied.set 14 (partialSlot x))) (by obtain ⟨_,_,_,_|_⟩ := c <;> rfl) ?_
  refine assign (old := none) (ty := ty) (dst := 12) (mid := copied)
    (final := copied.set 12 (slot x)) (valueOf 14) (byte x) (valid _ (by omega))
    rfl rfl rfl rfl rfl rfl ?_
  refine advance 1 (state c 6 2 digit) (by obtain ⟨_,_,_,_|_⟩ := c <;> rfl) ?_
  have mul := arithmetic .mulWithOverflow 10 x z (by decide) (by omega) (by omega)
    (.inr (.inl ⟨rfl,by unfold z; omega⟩))
  refine assign (old := none) (ty := pairTy) (dst := 15) (mid := digit)
    (final := digit.set 15 (put (checked z))) (.binaryOp .mulWithOverflow (lit 10) (.copy ⟨12,[]⟩))
    (checked z) (validPair _ (by omega)) rfl rfl (binary (by simp) mul rfl rfl) rfl rfl rfl ?_
  refine advance 1 (state c 7 0 (digit.set 15 (partialSlot z))) (by obtain ⟨_,_,_,_|_⟩ := c <;> rfl) ?_
  refine assign (old := none) (ty := ty) (dst := 11) (mid := digit)
    (final := digit.set 11 (slot z)) (valueOf 15) (byte z) (valid _ (by omega))
    rfl rfl rfl rfl rfl rfl ?_
  exact advance 1 (state c 7 2 (tens a b)) (by obtain ⟨_,_,_,_|_⟩ := c <;> rfl) (.refl _)

theorem second (c : Context) (a b : Nat) (hb : BasicUTC.digit b) :
    To c (state c 7 2 (tens a b)) (state c 8 2 (digits a b)) := by
  unfold BasicUTC.digit at hb
  let x := b - 48
  have hx : x < 10 := by unfold x; omega
  let raw := ((tens a b).set 16 empty).set 17 empty
  let copied := raw.set 17 (slot b)
  refine advance 2 (state c 7 4 raw) (by obtain ⟨_,_,_,_|_⟩ := c <;> rfl) ?_
  refine assign (old := none) (ty := ty) (dst := 17) (mid := raw) (final := copied)
    (.use (.copy ⟨2,[]⟩)) (byte b) (valid _ (by omega)) rfl rfl rfl rfl rfl rfl ?_
  have sub := arithmetic .subWithOverflow b 48 x (by omega) (by decide) (by omega)
    (.inl ⟨rfl,by unfold x; omega⟩)
  refine assign (old := none) (ty := pairTy) (dst := 18) (mid := copied)
    (final := copied.set 18 (put (checked x))) (.binaryOp .subWithOverflow (.copy ⟨17,[]⟩) (lit 48))
    (checked x) (validPair _ (by omega)) rfl rfl (binary (by simp) sub rfl rfl) rfl rfl rfl ?_
  refine advance 1 (state c 8 0 (copied.set 18 (partialSlot x))) (by obtain ⟨_,_,_,_|_⟩ := c <;> rfl) ?_
  refine assign (old := none) (ty := ty) (dst := 16) (mid := copied)
    (final := copied.set 16 (slot x)) (valueOf 18) (byte x) (valid _ (by omega))
    rfl rfl rfl rfl rfl rfl ?_
  exact advance 1 (state c 8 2 (digits a b)) (by obtain ⟨_,_,_,_|_⟩ := c <;> rfl) (.refl _)

abbrev total (a b : Nat) := (ready a b).set 10 (slot (BasicUTC.pair a b))

theorem add (c : Context) (a b : Nat) (ha : BasicUTC.digit a) (hb : BasicUTC.digit b) :
    To c (state c 8 2 (digits a b)) (state c 9 3 (total a b)) := by
  let z := BasicUTC.pair a b
  have hz : z < 100 := (BasicUTC.decimal a b ha hb).1
  unfold BasicUTC.digit at ha hb
  let ls := digits a b
  have sum := arithmetic .addWithOverflow (10 * (a - 48)) (b - 48) z
    (by omega) (by omega) (by omega) (.inr (.inr ⟨rfl,by unfold z BasicUTC.pair; omega⟩))
  refine assign (old := none) (ty := pairTy) (dst := 19) (mid := ls)
    (final := ls.set 19 (put (checked z))) (.binaryOp .addWithOverflow (.copy ⟨11,[]⟩) (.copy ⟨16,[]⟩))
    (checked z) (validPair _ (by omega)) rfl rfl (binary (by simp) sum rfl rfl) rfl rfl rfl ?_
  refine advance 1 (state c 9 0 (ls.set 19 (partialSlot z))) (by obtain ⟨_,_,_,_|_⟩ := c <;> rfl) ?_
  refine assign (old := none) (ty := ty) (dst := 10) (mid := ls)
    (final := ls.set 10 (slot z)) (valueOf 19) (byte z) (valid _ (by omega))
    rfl rfl rfl rfl rfl rfl ?_
  exact advance 2 (state c 9 3 (total a b)) (by obtain ⟨_,_,_,_|_⟩ := c <;> rfl) (.refl _)

end
end Occura.Decimal
