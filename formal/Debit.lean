import Work

namespace Occura.Debit
open Resolution Work

/-- One period visit (possibly empty) or an additional candidate. The
    first candidate shares the visit's debit even if beyond the cutoff. -/
structure Slot where
  guardTick : Int
  candidate : Option Int

def period (start : Int) : List Int → List Slot
  | [] => [⟨start,none⟩]
  | l :: ls => ⟨start,some l⟩ :: ls.map fun x => ⟨x,some x⟩

theorem period_cost (start : Int) (ls : List Int) :
    (period start ls).length = max 1 ls.length := by
  cases ls <;> simp [period]

structure Context where
  seed : Int
  civilStop : Int
  maxOffset : Int
  lo : Int
  stop : Int
  cap : Nat
  excluded : List Int
  observe : Int → Int → Except Error (Bool × List Int)

def cutoff (c : Context) (kept : List Int) :=
  if kept.length = c.cap then min c.stop (kept.getLast?.getD c.stop) else c.stop

def active (c : Context) (upper l : Int) :=
  decide (l < c.civilStop ∧ l - c.maxOffset < upper)

inductive Step where
  | halt
  | debitStop
  | fault (e : Error)
  | advance (quota : Nat) (batch : List Int)

def step (c : Context) (s : Slot) (n : Nat) (kept : List Int) : Step :=
  let upper := cutoff c kept
  if n = 0 ∨ !active c upper s.guardTick then .halt
  else match s.candidate with
    | none => .advance n []
    | some l =>
      if !active c upper l then .debitStop
      else if l < c.seed then .advance n []
      else match c.observe upper l with
        | .error e => .fault e
        | .ok (consumes,hits) =>
          .advance (if consumes then n-1 else n) (hits.filter (Query.window c.lo c.stop))

def insertBatch (c : Context) (kept batch : List Int) :=
  batch.foldl (Collector.insert c.cap c.excluded) kept

/-- Generate the unlimited trace from live collector state, including
    the last charge when a period begins but its first candidate is late. -/
def trace (c : Context) : List Slot → Nat → List Int → List Result
  | [], _, _ => []
  | s :: ss, n, kept =>
    match step c s n kept with
    | .halt => []
    | .debitStop => [.ok []]
    | .fault e => [.error e]
    | .advance k batch => .ok batch :: trace c ss k (insertBatch c kept batch)

/-- The budgeted loop stops before observing a candidate when out of work. -/
def loop (c : Context) : List Slot → Nat → List Int → Nat → Outcome
  | [], _, kept, _ => .done kept
  | s :: ss, n, kept, w =>
    let upper := cutoff c kept
    if n = 0 ∨ !active c upper s.guardTick then .done kept
    else match w with
      | 0 => .budget
      | w+1 =>
        match s.candidate with
        | none => loop c ss n kept w
        | some l =>
          if !active c upper l then .done kept
          else if l < c.seed then loop c ss n kept w
          else match c.observe upper l with
            | .error e => .failure e
            | .ok (consumes,hits) =>
              loop c ss (if consumes then n-1 else n)
                (insertBatch c kept (hits.filter (Query.window c.lo c.stop))) w

theorem replay (c : Context) (ss : List Slot) (n : Nat) (kept : List Int) (w : Nat) :
    loop c ss n kept w = Work.run c.cap c.excluded (trace c ss n kept) w kept := by
  induction ss generalizing n kept w with
  | nil => rfl
  | cons s ss ih =>
    rw [loop.eq_def,trace.eq_def]
    dsimp only
    unfold step
    dsimp only
    split
    · rfl
    cases s.candidate with
    | none => cases w with
      | zero => rfl
      | succ w => exact ih n kept w
    | some l =>
      by_cases late : (!active c (cutoff c kept) l) = true
      · cases w <;> simp only [late,↓reduceIte] <;> rfl
      by_cases early : l < c.seed
      · cases w <;> simp only [late,early,↓reduceIte] <;> first | rfl | exact ih _ _ _
      cases h : c.observe (cutoff c kept) l with
      | error e => cases w <;> simp only [late,early,h,Bool.false_eq_true,↓reduceIte] <;> rfl
      | ok p =>
        obtain ⟨b,hits⟩ := p
        cases w <;> simp only [late,early,h,Bool.false_eq_true,↓reduceIte] <;> first | rfl | exact ih _ _ _
      all_goals first | rfl | exact ih _ _ _

theorem stable (c : Context) (ss : List Slot) (n : Nat) (kept : List Int) (w extra : Nat)
    (ok : loop c ss n kept w ≠ .budget) :
    loop c ss n kept (w+extra) = loop c ss n kept w := by
  simp only [replay] at ok ⊢
  exact Work.monotone _ _ _ _ _ _ ok

theorem threshold (c : Context) (ss : List Slot) (n : Nat) (kept : List Int) (w : Nat) :
    loop c ss n kept w = .budget ↔ w < (trace c ss n kept).length := by
  rw [replay]
  induction ss generalizing n kept w with
  | nil => simp [trace,Work.run]
  | cons s ss ih =>
    rw [trace.eq_def]
    dsimp only
    cases step c s n kept with
    | halt => simp [Work.run]
    | fault e => cases w <;> simp [Work.run]
    | debitStop => cases w <;> simp [Work.run]
    | advance k batch =>
      cases w with
      | zero => simp [Work.run]
      | succ w => simpa [Work.run,insertBatch] using ih k (insertBatch c kept batch) w

end Occura.Debit
