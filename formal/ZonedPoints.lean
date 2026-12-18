import ZonedHorizon

namespace Occura.ZonedPoints
open Denotation BudgetQuery Work Pagination ZonedPages ZonedCompile ZonedHorizon

/-- Rule-backed queries only. A successful empty suffix means exhaustion.
    The explicit-only known-empty branch is handled separately. -/
inductive Result (α : Type) where
  | invalid (e : Problem)
  | budget
  | fault (e : Resolution.Error)
  | success (value : α)

/-- A request size of zero selects collector capacity one internally.
    No public zero-size page request is made. -/
noncomputable def run (s : Input) (lo hi : Int) (work : Nat)
    (read : List Int → α) : Result α :=
  match compile s with
  | .error e => .invalid e
  | .ok plan => match fetch plan hi lo ⟨0,work⟩ with
    | .budget => .budget
    | .failure e => .fault e
    | .done hits => .success (read hits)

noncomputable def contract (s : Input) (lo hi : Int) (work : Nat)
    (post : α → Prop) (out : Result α) : Prop :=
  match diagnosis s with
  | some e => out = .invalid e
  | none => match gate (expectedPlan (full s)) hi lo ⟨0,work⟩ with
    | .short => out = .budget
    | .fault e => out = .fault e
    | .ready => ∃ a, out = .success a ∧ post a

theorem point (s : Input) (ok : ValidInput s) (civil : CivilEnd s.bound)
    (lo hi : Int) (lower : 0 ≤ lo) (work : Nat)
    (stop : Stops (expectedPlan s) hi s.periods) (read : List Int → α) (post : α → Prop)
    (correct : post (read (Query.collect (raw (full s)) (Query.window lo hi) 1))) :
    contract s lo hi work post (run s lo hi work read) := by
  have valid : Valid (expectedPlan s) :=
    ⟨ok.1,ok.2.1,ok.2.2.1,ok.2.2.2.1,ok.2.2.2.2,rfl⟩
  have eq : fetch (expectedPlan s) hi = fetch (expectedPlan (full s)) hi :=
    stable (expectedPlan s) valid civil hi stop
  have vf : Valid (expectedPlan (full s)) := valid
  unfold run contract
  rw [compilation s ok]
  cases diagnosis s with
  | some e => rfl
  | none =>
    dsimp only
    rw [eq,one _ vf hi lo lower]
    cases gate (expectedPlan (full s)) hi lo ⟨0,work⟩ with
    | short => rfl
    | fault => rfl
    | ready =>
      refine ⟨_,rfl,?_⟩
      rw [Query.bounded,same_set]
      rw [Query.bounded] at correct
      exact correct

theorem membership (s : Input) (ok : ValidInput s) (civil : CivilEnd s.bound)
    (t : Int) (low : 0 ≤ t) (high : t < 315537897600) (work : Nat)
    (stop : Stops (expectedPlan s) (t+1) s.periods) :
    contract s t (t+1) work (fun b => b = true ↔ between (denotes (raw (full s))) 0 315537897600 t)
      (run s t (t+1) work (fun hits => !hits.isEmpty)) := by
  apply point s ok civil t (t+1) low work stop
  simp [between,low,high,Query.matches_tick]

theorem least (r : Rule) (cursor : Int) (low : 0 ≤ cursor) :
    Optimization.answers (between (denotes r) 0 315537897600) cursor
      (Query.collect r (Query.window (cursor+1) 315537897600) 1).head? := by
  rw [Query.bounded]
  cases h : (evaluate r).filter (Query.window (cursor+1) 315537897600) with
  | nil =>
    rw [List.filter_eq_nil_iff] at h
    simp only [Query.window,exact_set] at h
    change Exhausted _ _
    unfold Exhausted between
    grind
  | cons t ts =>
    have mem (x : Int) : x ∈ t :: ts ↔ cursor < x ∧ between (denotes r) 0 315537897600 x := by
      rw [← h,List.mem_filter,exact_set]
      simp [Query.window,between]
      grind
    have order := (ordered r).filter (Query.window (cursor+1) 315537897600)
    rw [h,List.pairwise_cons] at order
    change IsNext _ _ t
    have hit := (mem t).mp (by simp)
    refine ⟨hit.1,hit.2,?_⟩
    intro u later eligible
    rcases List.mem_cons.mp ((mem u).mpr ⟨later,eligible⟩) with rfl | rest
    · omega
    · exact Int.le_of_lt (order.1 u rest)

theorem successor (s : Input) (ok : ValidInput s) (civil : CivilEnd s.bound)
    (cursor : Int) (low : 0 ≤ cursor) (work : Nat)
    (stop : Stops (expectedPlan s) 315537897600 s.periods) :
    contract s (cursor+1) 315537897600 work
      (Optimization.answers (between (denotes (raw (full s))) 0 315537897600) cursor)
      (run s (cursor+1) 315537897600 work List.head?) := by
  apply point s ok civil _ _ (by omega) work stop
  exact least _ cursor low

end Occura.ZonedPoints
