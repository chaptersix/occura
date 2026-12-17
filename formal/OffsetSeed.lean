import Filtered

namespace Occura.OffsetSeed
open Candidates Denotation Debit BudgetQuery Work Filtered

def base (last : Bool) : Rule :=
  { rule 1 false false with seed := 2, positions := if last then [-1] else [] }

def cost (last : Bool) (t : Int) : Nat := if last ∨ t < 2 then 1 else 2

theorem prefix_slots (last : Bool) (n : Nat) (more : 1 ≤ n) :
    ∃ tail, visits minute (base last) 1 (List.range n) =
      (if last then [⟨0,some 2⟩] else [⟨0,some 0⟩,⟨2,some 2⟩]) ++ tail := by
  have splitAt := List.take_append_drop 1 (List.range n)
  rw [List.take_range,Nat.min_eq_left more] at splitAt
  rw [← splitAt,visits,List.flatMap_append]
  refine ⟨visits minute (base last) 1 ((List.range n).drop 1),?_⟩
  simp only [show List.range 1 = [0] from rfl,List.flatMap_cons,List.flatMap_nil,
    base,first_minute 2 (by decide) (by decide)]
  cases last <;> rfl

theorem exact (last : Bool) (n w : Nat) (more : 1 ≤ n) (t : Int) (low : 0 ≤ t) :
    let c := utc (base last) t (t+1) 1
    let ss := visits minute (base last) 1 (List.range n)
    loop c ss 1 [] w =
      if w < cost last t then .budget else .done (if t = 2 then [2] else []) := by
  intro c ss
  obtain ⟨tail,eq⟩ := prefix_slots last n more
  have exhausted (d : Context) (kept : List Int) (work : Nat) :
      loop d tail 0 kept work = .done kept := by
    cases tail <;> simp [loop]
  change ss = _ at eq
  rw [eq]
  have pos : 0 < t+1 := by omega
  have casesT : t < 2 ∨ t = 2 ∨ 2 < t := by omega
  rcases casesT with h|h|h
  · have late : t+1 ≤ 2 := by omega
    cases last <;> (match w with
      | 0 | _+1 => simp [loop,c,utc,base,rule,active,cutoff,pos,cost,h,late,show t ≠ 2 by omega])
  · subst t
    cases last <;> (match w with
      | 0 | 1 | _+2 =>
        simp [loop,c,utc,base,rule,active,cutoff,cost,exhausted,Query.window,
          insertBatch,Collector.insert,materialize,distinct] <;> omega)
  · cases last <;> (match w with
      | 0 | 1 | _+2 =>
        simp [loop,c,utc,base,rule,active,cutoff,pos,cost,exhausted,Query.window,
          insertBatch,show ¬ t < 2 by omega,show t ≠ 2 by omega,
          show 2 < t+1 by omega,show ¬ t ≤ 2 by omega] <;> omega)

theorem membership_at_cost (last : Bool) (n : Nat) (more : 1 ≤ n) (t : Int) (low : 0 ≤ t) :
    denotes (expand minute (base last) 1 n) t ↔ t = 2 := by
  have result := (utc_point minute (base last) 1 (by decide) 1 n (cost last t) t
    rfl (fun _ => rfl)).2
  have run := exact last n (cost last t) more t low
  rw [ite_eq_right (Nat.lt_irrefl _)] at run
  have empty : extras (utc (base last) t (t+1) 1) (t+1) (base last).additions = [] := by
    simp [extras,base,rule,materialize,distinct]
  rw [empty,preload] at result
  have iff := result (if t = 2 then [2] else []) run
  rw [← iff]
  split <;> simp_all

/-- A public membership observation. Outer none records an unexpected failure,
    inner none records an exhausted work budget. -/
def observe : Outcome → Option (Option Bool)
  | .budget => some none
  | .done xs => some (some (!xs.isEmpty))
  | .failure _ => none

def point (last : Bool) (t : Int) (w : Nat) : Option Bool :=
  if w < cost last t then none else some (decide (t = 2))

theorem public_result (last : Bool) (n w : Nat) (more : 1 ≤ n) (t : Int) (low : 0 ≤ t) :
    let c := utc (base last) t (t+1) 1
    let ss := visits minute (base last) 1 (List.range n)
    observe (loop c ss 1 [] w) = some (point last t w) := by
  intro c ss
  rw [show loop c ss 1 [] w = _ from exact last n w more t low]
  unfold point
  split
  · rfl
  split <;> simp_all [observe]

end Occura.OffsetSeed
