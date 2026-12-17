import FieldOption

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Field
noncomputable section
variable [mode : Mode]
open Decimal (put empty dead slot ty)
set_option maxRecDepth 16384
set_option maxHeartbeats 1800000

/-- The five trailing fields have identical control flow until the
    tuple construction. Each row owns ten consecutive locals. -/
inductive Part where
  | month | day | hour | minute | second

def site : Part → Site
  | .month => .month
  | .day => .day
  | .hour => .hour
  | .minute => .minute
  | .second => .second

def offset : Part → Fin 15
  | .month => 4
  | .day => 6
  | .hour => 9
  | .minute => 11
  | .second => 13

abbrev left (f : Bytes) (p : Part) := f (offset p)
abbrev right (f : Bytes) (p : Part) := f (offset p + 1)
abbrev number (f : Bytes) (p : Part) := BasicUTC.pair (left f p) (right f p)
abbrev numeric (f : Bytes) (p : Part) := digits (left f p) (right f p)
abbrev row (n : Nat) := [slot n,flow n,dead,dead,dead,empty,dead,empty,dead,dead]
abbrev baseSlots (f : Bytes) :=
  loaded f ++ [put (Mir.val (yearNumber f)),dead,dead,dead,dead,dead,dead,dead,
    empty,dead,empty,dead,dead,empty,dead,dead,dead,dead,dead,dead,
    empty,dead,empty,dead,dead,empty,empty,put (Mir.val (yearNumber f))]
abbrev previous (f : Bytes) (p : Part) :=
  let m := baseSlots f ++ row (number f .month)
  let d := m ++ row (number f .day)
  let h := d ++ row (number f .hour)
  match p with
  | .month => baseSlots f
  | .day => m
  | .hour => d
  | .minute => h
  | .second => h ++ row (number f .minute)

abbrev rest (f : Bytes) (p : Part) := (locals f).drop ((edge (site p)).dst + 3)
abbrev block (p : Part) := (edge (site p)).next + 2
abbrev pos (p : Part) := (edge (site p)).dst - 2
abbrev continued (f : Bytes) (p : Part) (n : Nat) :=
  atPos ((edge (site p)).next + 1) 0
    (previous f p ++ [empty,flow n,empty,dead,dead] ++ rest f p)
abbrev stored (f : Bytes) (p : Part) (n : Nat) :=
  atPos (block p) 4 (previous f p ++ row n ++ (rest f p).drop 5)

theorem carry (f : Bytes) (p : Part) (n : Nat) (hn : n < 100) :
    To (continued f p n) (stored f p n) := by
  let ls := previous f p ++ [empty,flow n,dead,dead,dead,empty,dead,empty,dead,empty] ++
    (rest f p).drop 5
  let tmp := ls.set (pos p + 9) (slot n)
  have ok := Decimal.valid n (by omega)
  refine advance 5 (atPos (block p) 1 ls) (by cases mode <;> cases p <;> rfl) ?_
  refine assign (old := none) (ty := ty) (dst := pos p + 9) (mid := ls) (final := tmp)
    (.use (.copy ⟨pos p + 1,[.downcast 0,.field 0 ty]⟩)) (Decimal.byte n) ok
    ?_ ?_ ?_ ?_ ?_ ?_ ?_
  iterate 6 (focus cases p <;> rfl)
  refine assign (old := none) (ty := ty) (dst := pos p) (mid := tmp)
    (final := tmp.set (pos p) (slot n))
    (.use (.copy ⟨pos p + 9,[]⟩)) (Decimal.byte n) ok ?_ ?_ ?_ ?_ ?_ ?_ ?_
  iterate 6 (focus cases p <;> rfl)
  exact advance 1 (stored f p n) (by cases mode <;> cases p <;> rfl) (.refl _)

end
end Occura.Field
