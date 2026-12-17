import ZonedPages

namespace Occura.CollisionReplay
open Candidates Denotation Debit BudgetQuery Work ZoneTable ZonedPages

abbrev Answer := Option (List Int × Option Int)

/-- None represents budget exhaustion. Compilation and resolution must
    succeed for every replay input. -/
def expected (x d : Int) (ls : List Int) (resume three : Bool) (w : Nat) : Answer :=
  let hidden := ls.contains x || ls.contains (x+d)
  let visible := three && !ls.contains (x+d+d)
  if w < (if three then 3 else 2) then none else
    some (if resume || hidden then (if visible then [x+d] else []) else [x],
          if !resume && !hidden && visible then some x else none)

def index (t l : Int) : Nat := if t ≤ l-86400 then 1 else 0

theorem indexed (t d l : Int) : partition [⟨t,d⟩] l (index t l) := by
  constructor
  · simp [index]; split <;> decide
  intro j c h
  cases j with
  | zero =>
    simp at h
    subst c
    simp [index]; split <;> omega
  | succ n => simp at h

def agrees (observed : Answer) (result : Outcome) : Prop :=
  match observed with
  | none => result = .budget
  | some page => ∃ hits, result = .done hits ∧ Query.finish 1 hits = page

def certified (t d clock : Int) (ls : List Int) (resume three : Bool) (w : Nat)
    (observed : Answer) : Prop :=
    ∀ (base : Rule) (wk : Int) (n : Nat) (_enough : 3 ≤ n)
    (_seed : base.seed = t+clock) (_positions : base.positions = []),
    let resolve := fun l => lookup .forward .earlier l 0 [⟨t,d⟩] (index t l)
    ∃ removed, compileRemoved resolve base.seed ls = .ok removed ∧
      (let c := collisionContext removed resume t d clock
       let ss := visits (Ranked.simple .secondly wk) base d (List.range n)
       let result := loop c ss (if three then 3 else 2) [] w
       agrees observed result)

/-- Link a recorded answer to EXDATE compilation and the budgeted
    traversal for every expansion containing the counted prefix. -/
theorem certify (t d clock : Int) (ls : List Int) (resume three : Bool) (w : Nat)
    (observed : Answer)
    (civil : ls.all (fun l => decide (0 ≤ l ∧ l < 315537897600)) = true)
    (low : 0 ≤ t) (start : 0 ≤ clock) (inside : clock < d) (small : d < 86400)
    (high : t+clock+3*d+1 < 315537897600)
    (record : expected (t+clock) d ls resume three w = observed)
    : certified t d clock ls resume three w observed := by
  simp only [List.all_eq_true,decide_eq_true_eq] at civil
  intro base wk n enough seed positions
  obtain ⟨removed,compiled,answer⟩ := compiled_collision base wk t d clock resume three n w
    ls (index t) (indexed t d) civil enough seed positions low start inside small high
  refine ⟨removed,compiled,?_⟩
  rw [← record,← seed]
  unfold expected
  dsimp only at answer ⊢
  by_cases short : w < (if three then 3 else 2)
  · rw [ite_eq_left short] at answer ⊢; exact answer
  · rw [ite_eq_right short] at answer ⊢; exact answer

end Occura.CollisionReplay
