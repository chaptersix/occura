import PositiveFinish
import ReferenceFits
import PositiveStep
import ByteOps

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Positive.Mir.RefDigit
open Reference (num word validNum)
noncomputable section
open ParserFrame (put dead empty advance assign)
open Decimal (byte)
open BasicUTC (digit)
set_option maxRecDepth 8192
set_option maxHeartbeats 700000

abbrev body := Captured.body_3
abbrev ctx : ParserFrame.Context := ⟨3,3,none,none,[]⟩
abbrev prog := ParserFrame.prog ctx
abbrev pc := ParserFrame.state ctx
abbrev To := ParserFrame.To ctx
abbrev query (a b : Nat) : Query := {args := [num a,byte b]}
abbrev base (a b : Nat) := initLocalsLoop body [num a,byte b] 0 body.locals

theorem entry (a b : Nat) (ha : a < 2^64) (hb : b < 256) :
    initStateV2 prog (query a b) = .ok (pc 0 0 (base a b)) := by
  have hc : checkArgsMatchV2 [num a,byte b] [word,Decimal.ty] = true :=
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,validNum _ ha,
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,Decimal.valid _ hb,rfl⟩⟩
  exact initStateV2_ok_of (p := prog) (q := query a b)
    (body := body) rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl hc rfl rfl

theorem op {ls : List LocalSlot} {a b : Operand} {dst : MirTy}
    {op : BinOp} {x y : Nat} {v : Val}
    (kind : op = .le ∨ op = .subWithOverflow)
    (eq : evalBinOp op (byte x) (byte y) = .ok v)
    (left : evalPrimitiveOperandV2 body.locals ls entryMemory a =
      .ok (byte x,ls,entryMemory))
    (right : evalPrimitiveOperandV2 body.locals ls entryMemory b =
      .ok (byte y,ls,entryMemory)) :
    evalRvalueV2 body.locals ls entryMemory dst (.binaryOp op a b) =
      .ok (v,ls,entryMemory) := by
  rcases kind with rfl | rfl <;>
    delta evalRvalueV2 <;> dsimp only <;> rw [left] <;>
    dsimp only <;> rw [right] <;> dsimp only <;> rw [eq]

abbrev rejected (a b : Nat) := pc 1 0 (base a b)
abbrev accepted (a b : Nat) := pc 2 0 (base a b)

theorem test (a b : Nat) (hb : b < 256) :
    To (pc 0 0 (base a b)) (if digit b then accepted a b else rejected a b) := by
  let ls := base a b
  refine advance 1 (pc 0 1 ls) rfl ?_
  refine assign (body := body) (old := none) (ty := .bool) (dst := 3) (mid := ls)
    (final := ls.set 3 (put (.bool (decide (48 ≤ b))))) rfl
    (.binaryOp .le (Decimal.lit 48) (copy 2)) (.bool (decide (48 ≤ b))) rfl rfl rfl
    (op (.inl rfl) (Decimal.le _ _ (by decide) hb) rfl rfl) rfl rfl rfl ?_
  by_cases lo : 48 ≤ b
  · rw [decide_eq_true lo]
    refine advance 1 (pc 3 0 ls) rfl ?_
    refine assign (body := body) (old := none) (ty := .bool) (dst := 4) (mid := ls)
      (final := ls.set 4 (put (.bool (decide (b ≤ 57))))) rfl
      (.binaryOp .le (copy 2) (Decimal.lit 57)) (.bool (decide (b ≤ 57))) rfl rfl rfl
      (op (.inl rfl) (Decimal.le _ _ hb (by decide)) rfl rfl) rfl rfl rfl ?_
    by_cases hi : b ≤ 57
    · rw [decide_eq_true hi,ite_eq_left (show digit b from ⟨lo,hi⟩)]
      exact advance 1 _ rfl (.refl _)
    rw [decide_eq_false hi,ite_eq_right (show ¬digit b from fun h => hi h.2)]
    exact advance 1 _ rfl (.refl _)
  rw [decide_eq_false lo,ite_eq_right (show ¬digit b from fun h => lo h.1)]
  exact advance 1 _ rfl (.refl _)

theorem prepare (a b : Nat) (h : digit b) :
    To (accepted a b) (pc 4 2 ((((base a b).set 5 empty).set 6 (Decimal.slot (b-48))))) := by
  have db := h
  unfold BasicUTC.digit at db
  have hb : b < 256 := by omega
  let d := b - 48
  have hd : d < 256 := by unfold d; omega
  let ls := (((base a b).set 5 empty).set 6 empty).set 7 empty
  let src := ls.set 7 (Decimal.slot b)
  let mid := ls.set 7 dead
  have pairOk : checkValV2 (Decimal.checked d) (.tuple [Decimal.ty,.bool]) = true := by
    change checkValV2 (byte d) Decimal.ty && true = true
    rw [Decimal.valid _ hd]
    rfl
  refine advance 3 (pc 2 3 ls) rfl ?_
  refine assign (body := body) (old := none) (ty := Decimal.ty) (dst := 7) (mid := ls)
    (final := src) rfl (.use (copy 2)) (byte b) (Decimal.valid _ hb)
    rfl rfl rfl rfl rfl rfl ?_
  have sub := Decimal.arithmetic .subWithOverflow b 48 d hb (by decide) hd
    (.inl ⟨rfl,by unfold d; omega⟩)
  refine assign (body := body) (old := none) (ty := .tuple [Decimal.ty,.bool]) (dst := 8)
    (mid := src) (final := src.set 8 (put (Decimal.checked d))) rfl
    (.binaryOp .subWithOverflow (copy 7) (Decimal.lit 48)) (Decimal.checked d)
    pairOk rfl rfl (op (.inr rfl) sub rfl rfl) rfl rfl rfl ?_
  refine advance 1 (pc 4 0 (src.set 8 (.partialTuple [some (byte d),none]))) rfl ?_
  refine assign (body := body) (old := none) (ty := Decimal.ty) (dst := 6) (mid := src)
    (final := src.set 6 (Decimal.slot d)) rfl (.use (.move ⟨8,[.field 0 Decimal.ty]⟩))
    (byte d) (Decimal.valid _ hd) rfl rfl rfl rfl rfl rfl ?_
  refine advance 1 (pc 4 2 (mid.set 6 (Decimal.slot d))) rfl ?_
  exact .refl _

abbrev locals (a b : Nat) := (base a b).set 5 (put (num (b-48)))
abbrev suspended (a b : Nat) := (((locals a b).set 9 empty).set 10 empty).set 11 empty
abbrev args (a b : Nat) := ((suspended a b).set 10 (put (num a))).set 11 (put (num (b-48)))
abbrev ready (a b : Nat) := pc 4 9 (args a b)

theorem widen (a b : Nat) (ha : a < 2^64) (db : digit b) :
    To (accepted a b) (ready a b) := by
  apply runsToV2_trans (prepare a b db)
  unfold digit at db
  let d := b-48
  have hd : d < 2^64 := by unfold d; omega
  let mid := ((base a b).set 5 empty).set 6 empty
  refine assign (body := body) (old := none) (ty := word) (dst := 5) (mid := mid)
    (final := mid.set 5 (put (num d))) rfl (.cast .intToInt (.move ⟨6,[]⟩) word)
    (num d) (validNum _ hd) rfl rfl ?_ rfl rfl rfl ?_
  · have cast : truncateBits .i64 (BitVec.ofNat 128
        (truncateBits .i8 (BitVec.ofNat 128 d)).toNat) = BitVec.ofNat 128 d := by
      rw [Decimal.castByte d (by unfold d; omega)]
      apply BitVec.eq_of_toNat_eq
      change (truncateBits .i64 (bvOfInt 128 (Int.ofNat d))).toNat = _
      rw [truncateBits_bvOfInt_ofNat_toNat,BitVec.toNat_ofNat]
      change d % 2^64 = d % 2^128
      omega
    change Except.ok (Val.scalar ⟨.i64,false,truncateBits .i64 (BitVec.ofNat 128
      (truncateBits .i8 (BitVec.ofNat 128 d)).toNat)⟩,mid,entryMemory) = _
    rw [cast]
  let ls := ((locals a b).set 9 empty).set 10 empty
  refine advance 3 (pc 4 6 ls) rfl ?_
  refine assign (body := body) (old := none) (ty := word) (dst := 10) (mid := ls)
    (final := ls.set 10 (put (num a))) rfl (.use (copy 1)) (num a) (validNum _ ha)
    rfl rfl rfl rfl rfl rfl ?_
  let both := (suspended a b).set 10 (put (num a))
  refine advance 1 (pc 4 8 both) rfl ?_
  exact assign (body := body) (old := none) (ty := word) (dst := 11) (mid := both)
    (final := args a b) rfl (.use (copy 5)) (num d) (validNum _ hd)
    rfl rfl rfl rfl rfl rfl (.refl _)

abbrev bb := body.basicBlocks.get ⟨4,by decide⟩
abbrev dst : Place := ⟨9,[]⟩
abbrev operands : List Operand := [.move ⟨10,[]⟩,.move ⟨11,[]⟩]
abbrev caller (a b : Nat) := ParserFrame.frame ctx 4 9 (suspended a b)
abbrev nested (a b : Nat) := some (caller a b)

theorem enter (a b : Nat) (ha : a < 2^64) (hb : b < 256) :
    To (ready a b) (Reference.atGuard (nested a b) 0 0 (Reference.base a (b-48))) := by
  let d := b-48
  have hc : checkArgsMatchV2 [num a,num d] [word,word] = true :=
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,validNum _ ha,
      checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,validNum _ (by unfold d; omega),rfl⟩⟩
  refine .step ?_ (.refl _)
  exact evalStepV2_call_ok_imm (body := body) (calleeBody := Reference.body)
    (bb := bb) (frame := ParserFrame.frame ctx 4 9 (args a b)) (callee := 4) (args := operands)
    (dst := dst) (t := 5) (dstTy := .bool) (retTy := .bool)
    (typedArgs := [(word,num a),(word,num d)]) (vals := [num a,num d])
    (locals1 := suspended a b) (calleeLocals := Reference.base a d)
    (mem1 := entryMemory) (v := none) (u := .continue_)
    rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl hc rfl rfl rfl rfl rfl rfl rfl rfl

abbrev resumed (a b : Nat) (ok : Bool) := pc 5 0 (Reference.flag (suspended a b) 9 ok)

theorem check (a b : Nat) (ha : a < 2^64) (db : digit b) :
    To (accepted a b) (resumed a b (decide (Positive.fits a (b-48)))) := by
  apply runsToV2_trans (widen a b ha db)
  unfold digit at db
  apply runsToV2_trans (enter a b ha (by omega))
  apply runsToV2_trans (Reference.below (nested a b) a (b-48) ha)
  by_cases lo : a < 214748364
  · rw [decide_eq_true lo,decide_eq_true (show Positive.fits a (b-48) from Or.inl lo)]
    exact advance 6 _ rfl (.refl _)
  rw [decide_eq_false lo]
  apply runsToV2_trans (Reference.equal (nested a b) a (b-48) ha)
  by_cases eq : a = 214748364
  · rw [decide_eq_true eq,show decide (Positive.fits a (b-48)) = decide (b-48 ≤ 7) by
      apply Bool.eq_iff_iff.mpr; simp [Positive.fits,eq]]
    apply runsToV2_trans (Reference.lastDigit (nested a b) a (b-48) (by omega))
    exact advance 6 _ rfl (.refl _)
  rw [decide_eq_false eq,decide_eq_false (show ¬ Positive.fits a (b-48) by
    unfold Positive.fits; omega)]
  exact advance 8 _ rfl (.refl _)

abbrev pair (x : Nat) := Val.tuple [num x,.bool false]
abbrev pairTy := MirTy.tuple [word,.bool]
theorem pairOk (x : Nat) (hx : x < 2^64) : checkValV2 (pair x) pairTy = true := by
  change checkValV2 (num x) word && true = true
  rw [validNum _ hx]
  rfl

open Reference (decode)
theorem arithmetic (op : BinOp) (x y z : Nat) (hx : x < 2^64) (hy : y < 2^64) (hz : z < 2^64)
    (h :
      (op = .mulWithOverflow ∧ (x : Int) * y = z) ∨
      (op = .addWithOverflow ∧ (x : Int) + y = z)) :
    evalBinOp op (num x) (num y) = .ok (pair z) := by
  have flag := unsigned_overflow_flag_eq .i64 (z : Int)
  have bound : ¬ ((z : Int) < 0 ∨ (z : Int) ≥ Int.ofNat (intWidthModulus .i64)) := by
    change ¬ ((z : Int) < 0 ∨ (z : Int) ≥ 2^64)
    omega
  rw [decide_eq_false bound] at flag
  have enc : truncateBits .i64 (bvOfInt 128 (z : Int)) = BitVec.ofNat 128 z := by
    apply BitVec.eq_of_toNat_eq
    change (truncateBits .i64 (bvOfInt 128 (Int.ofNat z))).toNat = _
    rw [truncateBits_bvOfInt_ofNat_toNat, BitVec.toNat_ofNat]
    change z % 2^64 = z % 2^128
    omega
  unfold num
  rcases h with ⟨rfl,eq⟩ | ⟨rfl,eq⟩ <;>
    delta evalBinOp <;> dsimp only <;>
    rw [ite_bool_false (by rfl), ite_bool_false (by rfl), decode x hx, decode y hy] <;>
    delta evalArithOp <;> dsimp only <;>
    simp only [Bool.false_and, Bool.false_eq_true, ↓reduceIte, truncateScalar_unsigned_eq,
      BinOp.isUnchecked, BinOp.isOverflowing, Bool.and_false, eq, flag] <;> rw [enc] <;> rfl

theorem binary {ls : List LocalSlot} {a b : Operand} {dst : MirTy}
    {op : BinOp} {x y : Nat} {v : Val}
    (kind : op = .mulWithOverflow ∨ op = .addWithOverflow)
    (eq : evalBinOp op (num x) (num y) = .ok v)
    (left : evalPrimitiveOperandV2 body.locals ls entryMemory a =
      .ok (num x,ls,entryMemory))
    (right : evalPrimitiveOperandV2 body.locals ls entryMemory b =
      .ok (num y,ls,entryMemory)) :
    evalRvalueV2 body.locals ls entryMemory dst (.binaryOp op a b) =
      .ok (v,ls,entryMemory) := by
  rcases kind with rfl | rfl <;>
    delta evalRvalueV2 <;> dsimp only <;> rw [left] <;>
    dsimp only <;> rw [right] <;> dsimp only <;> rw [eq]

abbrev first (a b : Nat) :=
  (((((locals a b).set 9 empty).set 12 empty).set 13 empty).set 14 empty)
abbrev middle (a b : Nat) :=
  (((first a b).set 14 dead).set 13 (put (num (10*a)))).set 16 empty
abbrev last (a b : Nat) :=
  ((locals a b).set 9 empty).set 12 (put (num (10*a+(b-48))))
abbrev field (i : Nat) := Operand.move ⟨i,[.field 0 word]⟩
abbrev someNum (n : Nat) := Val.optionVal (some (num n))

theorem multiply (a b : Nat) (ha : a ≤ upper) :
    To (resumed a b true) (pc 7 3 (middle a b)) := by
  unfold upper at ha
  have hm : 10*a < 2^64 := by omega
  let ls := (first a b).set 14 (put (num a))
  have mul := arithmetic .mulWithOverflow 10 a (10*a) (by decide) (by omega) hm
    (.inl ⟨rfl,by omega⟩)
  refine advance 6 (pc 6 5 (first a b)) rfl ?_
  refine assign (body := body) (old := none) (ty := word) (dst := 14) (mid := first a b)
    (final := ls) rfl (.use (copy 1)) (num a) (validNum _ (by omega)) rfl rfl rfl rfl rfl rfl ?_
  refine assign (body := body) (old := none) (ty := pairTy) (dst := 15) (mid := ls)
    (final := ls.set 15 (put (pair (10*a)))) rfl (.binaryOp .mulWithOverflow (Reference.constant 10) (copy 14))
    (pair (10*a)) (pairOk _ hm) rfl rfl (binary (.inl rfl) mul rfl rfl) rfl rfl rfl ?_
  refine advance 1 (pc 7 0 (ls.set 15 (.partialTuple [some (num (10*a)),none]))) rfl ?_
  refine assign (body := body) (old := none) (ty := word) (dst := 13) (mid := ls)
    (final := ls.set 13 (put (num (10*a)))) rfl (.use (field 15))
    (num (10*a)) (validNum _ hm) rfl rfl rfl rfl rfl rfl ?_
  exact advance 2 _ rfl (.refl _)

theorem add (a b : Nat) (ha : a ≤ upper) (hb : b < 256) :
    To (pc 7 3 (middle a b)) (pc 8 3 (last a b)) := by
  unfold upper at ha
  let d := b-48
  let n := 10*a+d
  have hd : d < 2^64 := by unfold d; omega
  have hn : n < 2^64 := by unfold n d; omega
  let ls := (middle a b).set 16 (put (num d))
  have sum := arithmetic .addWithOverflow (10*a) d n (by omega) hd hn
    (.inr ⟨rfl,by unfold n; omega⟩)
  refine assign (body := body) (old := none) (ty := word) (dst := 16) (mid := middle a b)
    (final := ls) rfl (.use (copy 5)) (num d) (validNum _ hd) rfl rfl rfl rfl rfl rfl ?_
  refine assign (body := body) (old := none) (ty := pairTy) (dst := 17) (mid := ls)
    (final := ls.set 17 (put (pair n))) rfl (.binaryOp .addWithOverflow (copy 13) (copy 16))
    (pair n) (pairOk _ hn) rfl rfl (binary (.inr rfl) sum rfl rfl) rfl rfl rfl ?_
  refine advance 1 (pc 8 0 (ls.set 17 (.partialTuple [some (num n),none]))) rfl ?_
  refine assign (body := body) (old := none) (ty := word) (dst := 12) (mid := ls)
    (final := ls.set 12 (put (num n))) rfl (.use (field 17))
    (num n) (validNum _ hn) rfl rfl rfl rfl rfl rfl ?_
  exact advance 2 _ rfl (.refl _)

end
end Occura.Positive.Mir.RefDigit
