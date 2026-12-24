import ZoneTable

namespace Occura.Spans
open ZoneTable

/-- The policies that turn one label into one instant. A policy that names
    no single instant gives way to RFC 5545 §3.3.5: the offset before a gap,
    the first pass of an overlap. -/
def gapRule : Resolution.Gap → Resolution.Gap
  | .skip | .reject => .forward
  | g => g

def foldRule : Resolution.Fold → Resolution.Fold
  | .skip | .both | .reject => .earlier
  | f => f

/-- R of the profile. `single` proves that the last branch is never taken. -/
def instant (g : Resolution.Gap) (f : Resolution.Fold) (a : Int)
    (cs : List Change) (l : Int) : Int :=
  match project (gapRule g) (foldRule f) l a cs with
  | .ok [u] => u
  | _ => l-a

/-- Days are counted from label l for an occurrence that starts at s. A timed
    start uses its clock reading. A DATE start uses a midnight that the
    plan's policy resolves to s. -/
def counted (g : Resolution.Gap) (f : Resolution.Fold) (a : Int)
    (cs : List Change) (s l : Int) : Prop :=
  l = s + offset s a cs ∨ ∃ xs, project g f l a cs = .ok xs ∧ s ∈ xs

/-- The end after d days on the clock and then t elapsed seconds. Without
    days nothing is resolved again. Integers have no supported range here. -/
def finish (g : Resolution.Gap) (f : Resolution.Fold) (a : Int)
    (cs : List Change) (s l : Int) (d t : Nat) : Int :=
  if d = 0 then s + t else max s (instant g f a cs (l + 86400*d)) + t

/-- V of the contract: the largest minus the smallest offset of the zone,
    or zero for a length without days. -/
def spread (a : Int) (cs : List Change) (d : Nat) : Int :=
  if d = 0 then 0 else (extrema a a cs).2 - (extrema a a cs).1

theorem single (g : Resolution.Gap) (f : Resolution.Fold) (a l : Int)
    (cs : List Change) :
    project (gapRule g) (foldRule f) l a cs = .ok [instant g f a cs l] := by
  have one : ∃ u, project (gapRule g) (foldRule f) l a cs = .ok [u] := by
    induction cs generalizing a with
    | nil => exact ⟨_,rfl⟩
    | cons c cs ih =>
      rw [project]
      split
      · exact ih _
      unfold Resolution.resolve
      cases g <;> cases f <;> dsimp only [gapRule,foldRule] <;>
        split <;> split <;> exact ⟨_,rfl⟩
  obtain ⟨u,h⟩ := one
  simp only [instant,h]

theorem offset_bounds (u a lo hi : Int) (cs : List Change)
    (ha : lo ≤ a ∧ a ≤ hi) (hc : ∀ c ∈ cs, lo ≤ c.offset ∧ c.offset ≤ hi) :
    lo ≤ offset u a cs ∧ offset u a cs ≤ hi := by
  induction cs generalizing a with
  | nil => exact ha
  | cons c cs ih =>
    obtain ⟨head,tail⟩ := List.forall_mem_cons.mp hc
    rw [offset]
    split
    · exact ha
    · exact ih _ head tail

/-- Fact 1. UTC is the table with offset zero and no change. -/
theorem utc_end (g : Resolution.Gap) (f : Resolution.Fold) (s l : Int) (d t : Nat)
    (h : counted g f 0 [] s l) :
    finish g f 0 [] s l d t = s + 86400*d + t := by
  have eq : l = s := by
    rcases h with h | ⟨xs,ok,mem⟩
    · simpa [offset] using h
    · simp only [project] at ok
      cases ok
      simp at mem
      omega
  subst eq
  unfold finish
  split
  · omega
  · simp only [instant,project]
    omega

/-- Fact 2. In any zone the end is within V of that sum. -/
theorem zone_end (g : Resolution.Gap) (f : Resolution.Fold) (a : Int)
    (cs : List Change) (s l : Int) (d t : Nat) (h : counted g f a cs s l) :
    s + 86400*d + t - spread a cs d ≤ finish g f a cs s l d t ∧
    finish g f a cs s l d t ≤ s + 86400*d + t + spread a cs d := by
  unfold finish spread
  split
  · omega
  obtain ⟨lo,hi,all⟩ := (extrema_exact a a (extrema a a cs).1 (extrema a a cs).2 cs).mp
    ⟨Int.le_refl _,Int.le_refl _⟩
  have start : l - (extrema a a cs).2 ≤ s ∧ s ≤ l - (extrema a a cs).1 := by
    rcases h with h | ⟨xs,ok,mem⟩
    · have := offset_bounds s a _ _ cs ⟨lo,hi⟩ all
      omega
    · exact image_bounds _ _ _ _ _ _ _ _ _ ⟨lo,hi⟩ all ok mem
  have stop := image_bounds _ _ _ _ _ _ _ _ _ ⟨lo,hi⟩ all
    (single g f a (l + 86400*d) cs) (List.mem_singleton.mpr rfl)
  omega

/-- The overlap test of docs/engine.md for whole seconds s and e. The window
    [a,b) enters through its rounded bounds, so it may be fractional. -/
def overlaps (floorA ceilA ceilB s e : Int) : Prop :=
  s < ceilB ∧ (floorA < e ∨ ceilA ≤ s)

/-- Fact 3. An occurrence that meets the window starts at the lower bound of
    the search or later. The minimum keeps a zero length that starts at a. -/
theorem search_bound (g : Resolution.Gap) (f : Resolution.Fold) (a : Int)
    (cs : List Change) (s l : Int) (d t : Nat) (longest floorA ceilA ceilB : Int)
    (h : counted g f a cs s l) (length : 86400*d + t ≤ longest)
    (meets : overlaps floorA ceilA ceilB s (finish g f a cs s l d t)) :
    min ceilA (floorA - longest - spread a cs d + 1) ≤ s := by
  have := zone_end g f a cs s l d t h
  unfold overlaps at meets
  omega

/-- For a whole-second bound the minimum is idle once N + V is positive. -/
theorem whole_bound (g : Resolution.Gap) (f : Resolution.Fold) (a : Int)
    (cs : List Change) (s l : Int) (d t : Nat) (longest start ceilB : Int)
    (h : counted g f a cs s l) (length : 86400*d + t ≤ longest)
    (positive : 1 ≤ longest + spread a cs d)
    (early : s < start - longest - spread a cs d + 1) :
    ¬ overlaps start start ceilB s (finish g f a cs s l d t) := by
  intro meets
  have := search_bound g f a cs s l d t longest start start ceilB h length meets
  omega

end Occura.Spans
