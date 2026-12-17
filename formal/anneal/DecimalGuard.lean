import DecimalEntry

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Decimal
noncomputable section
set_option maxRecDepth 8192
set_option maxHeartbeats 500000

abbrev field (i : Nat) := Operand.copy ⟨3,[.field i ty]⟩
abbrev branch (ls : List LocalSlot) (dst : Nat) (p : Bool) :=
  ls.set dst (put (.bool p))
abbrev rejects (c : Context) (a b : Nat) := state c 1 0 (ready a b)
abbrev accepts (c : Context) (a b : Nat) := state c 3 0 (ready a b)

/-- Follow short-circuit evaluation in the captured match. Every failed
    bound jumps to the same None constructor with both inputs untouched. -/
theorem guards (c : Context) (a b : Nat) (ha : a < 256) (hb : b < 256) :
    To c (state c 0 9 (ready a b))
      (if BasicUTC.digit a ∧ BasicUTC.digit b then accepts c a b else rejects c a b) := by
  let ls := ready a b
  refine assign (old := none) (ty := .bool) (dst := 8) (mid := ls)
    (final := branch ls 8 (decide (48 ≤ a))) (.binaryOp .le (lit 48) (field 0))
    (.bool (decide (48 ≤ a))) rfl rfl rfl
    (binary (by simp) (le 48 a (by decide) ha) rfl rfl) rfl rfl rfl ?_
  unfold BasicUTC.digit
  by_cases al : 48 ≤ a
  case neg =>
    rw [decide_eq_false al, ite_eq_right (by omega)]
    exact advance 1 (rejects c a b) (by obtain ⟨_,_,_,_|_⟩ := c <;> rfl) (.refl _)
  rw [decide_eq_true al]
  refine advance 1 (state c 5 0 ls) (by obtain ⟨_,_,_,_|_⟩ := c <;> rfl) ?_
  refine assign (old := none) (ty := .bool) (dst := 9) (mid := ls)
    (final := branch ls 9 (decide (a ≤ 57))) (.binaryOp .le (field 0) (lit 57))
    (.bool (decide (a ≤ 57))) rfl rfl rfl
    (binary (by simp) (le a 57 ha (by decide)) rfl rfl) rfl rfl rfl ?_
  by_cases ah : a ≤ 57
  case neg =>
    rw [decide_eq_false ah, ite_eq_right (by omega)]
    exact advance 1 (rejects c a b) (by obtain ⟨_,_,_,_|_⟩ := c <;> rfl) (.refl _)
  rw [decide_eq_true ah]
  refine advance 1 (state c 2 0 ls) (by obtain ⟨_,_,_,_|_⟩ := c <;> rfl) ?_
  refine assign (old := none) (ty := .bool) (dst := 6) (mid := ls)
    (final := branch ls 6 (decide (48 ≤ b))) (.binaryOp .le (lit 48) (field 1))
    (.bool (decide (48 ≤ b))) rfl rfl rfl
    (binary (by simp) (le 48 b (by decide) hb) rfl rfl) rfl rfl rfl ?_
  by_cases bl : 48 ≤ b
  case neg =>
    rw [decide_eq_false bl, ite_eq_right (by omega)]
    exact advance 1 (rejects c a b) (by obtain ⟨_,_,_,_|_⟩ := c <;> rfl) (.refl _)
  rw [decide_eq_true bl]
  refine advance 1 (state c 4 0 ls) (by obtain ⟨_,_,_,_|_⟩ := c <;> rfl) ?_
  refine assign (old := none) (ty := .bool) (dst := 7) (mid := ls)
    (final := branch ls 7 (decide (b ≤ 57))) (.binaryOp .le (field 1) (lit 57))
    (.bool (decide (b ≤ 57))) rfl rfl rfl
    (binary (by simp) (le b 57 hb (by decide)) rfl rfl) rfl rfl rfl ?_
  by_cases bh : b ≤ 57
  · rw [decide_eq_true bh, ite_eq_left ⟨⟨al,ah⟩,bl,bh⟩]
    exact advance 1 (accepts c a b) (by obtain ⟨_,_,_,_|_⟩ := c <;> rfl) (.refl _)
  · rw [decide_eq_false bh, ite_eq_right (by omega)]
    exact advance 1 (rejects c a b) (by obtain ⟨_,_,_,_|_⟩ := c <;> rfl) (.refl _)

end
end Occura.Decimal
