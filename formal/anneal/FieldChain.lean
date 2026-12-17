import FieldCarry

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Field
noncomputable section
variable [mode : Mode]
open Decimal (put empty dead slot ty)
set_option maxRecDepth 16384
set_option maxHeartbeats 2000000

abbrev front (f : Bytes) (p : Part) : prefixSlots (site p) :=
  fun i => (previous f p ++ [empty])[i.val]'(by cases p <;> exact i.isLt)

abbrev argsPrefix (f : Bytes) (p : Part) : Fin (edge (site p)).dst → LocalSlot :=
  fun i => (previous f p ++ [empty,empty])[i.val]'(by cases p <;> exact i.isLt)

omit mode in
theorem frontEq (f : Bytes) (p : Part) :
    List.ofFn (front f p) = previous f p ++ [empty] := by
  have eq := List.ofFn_getElem (xs := previous f p ++ [empty])
  cases p <;> exact eq

omit mode in
theorem prefixEq (f : Bytes) (p : Part) :
    List.ofFn (argsPrefix f p) = previous f p ++ [empty,empty] := by
  have eq := List.ofFn_getElem (xs := previous f p ++ [empty,empty])
  cases p <;> exact eq

abbrev received (f : Bytes) (p : Part) (v : Val) :=
  after (site p) (previous f p ++ [empty,empty,put v,empty,empty] ++ rest f p)

abbrev readPair (f : Bytes) (p : Part) :=
  received f p (Decimal.result (left f p) (right f p))

theorem storePair (f : Bytes) (p : Part) (h : numeric f p) :
    To (readPair f p) (stored f p (number f p)) := by
  unfold readPair Decimal.result
  rw [ite_eq_left h]
  have hn : number f p < 100 := (BasicUTC.decimal _ _ h.1 h.2).1
  have take := takeSome (site p) (front f p) (rest f p) _ hn
  unfold optionSlots at take
  rw [frontEq] at take
  apply runsToV2_trans (s2 := continued f p (number f p))
  · cases p <;> exact take
  exact carry f p _ hn

inductive Link where
  | day | hour | minute | second

def src : Link → Part
  | .day => .month
  | .hour => .day
  | .minute => .hour
  | .second => .minute

def dest : Link → Part
  | .day => .day
  | .hour => .hour
  | .minute => .minute
  | .second => .second

def inputSlot : Link → Nat
  | .day => 9
  | .hour => 11
  | .minute => 13
  | .second => 15

abbrev argsLayout (f : Bytes) (p : Part) (a b : LocalSlot) :=
  previous f p ++ [empty,empty,empty,a,b] ++ rest f p

theorem chain (f : Bytes) (k : Link) :
    To (stored f (src k) (number f (src k))) (readPair f (dest k)) := by
  let p := dest k
  let s := site p
  let ls := argsLayout f p empty dead
  let first := argsLayout f p (slot (left f p)) dead
  let both := argsLayout f p (slot (left f p)) empty
  refine advance 4 (atPos (block (src k)) 8 ls) (by cases mode <;> cases k <;> rfl) ?_
  refine assign (old := none) (ty := ty) (dst := (edge s).dst+1) (mid := ls) (final := first)
    (.use (.copy ⟨inputSlot k,[]⟩)) (octet (left f p)) (Decimal.valid _ (left f p).isLt)
    ?_ ?_ ?_ ?_ ?_ ?_ ?_
  iterate 6 (focus cases k <;> rfl)
  refine advance 1 (atPos (block (src k)) 10 both) (by cases mode <;> cases k <;> rfl) ?_
  refine assign (old := none) (ty := ty) (dst := (edge s).dst+2) (mid := both)
    (final := argsLayout f p (slot (left f p)) (slot (right f p)))
    (.use (.copy ⟨inputSlot k+1,[]⟩)) (octet (right f p)) (Decimal.valid _ (right f p).isLt)
    ?_ ?_ ?_ ?_ ?_ ?_ ?_
  iterate 6 (focus cases k <;> rfl)
  have call := pairCall s (left f p) (right f p) (argsPrefix f p) (rest f p)
  unfold layout at call
  rw [prefixEq] at call
  unfold s p at *
  cases k <;> exact call

theorem reject (f : Bytes) (p : Part) :
    Result (.adtVal 0 (.tuple []))
      (received f p (.optionVal none)) := by
  cases mode
  · cases p <;> exact ⟨55,rfl⟩
  · cases p
    · exact ParserFrame.advance (c := Parser.ctx) 36 _ rfl (.refl _)
    · exact ParserFrame.advance (c := Parser.ctx) 39 _ rfl (.refl _)
    · exact ParserFrame.advance (c := Parser.ctx) 42 _ rfl (.refl _)
    · exact ParserFrame.advance (c := Parser.ctx) 45 _ rfl (.refl _)
    · exact ParserFrame.advance (c := Parser.ctx) 47 _ rfl (.refl _)

end
end Occura.Field
