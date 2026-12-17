import Query

namespace Occura.Work
open Resolution

/-- The trace records only visited periods and attempted candidates.
    An empty period costs one. The first attempt shares the period charge.
    Explicit additions each contribute a separate singleton batch. -/
def charges : List Result → List Result
  | [] => [.ok []]
  | x :: xs => x :: xs

def cost (periods : List (List Result)) :=
  (periods.map (fun p => max 1 p.length)).sum

theorem accounting (periods : List (List Result)) :
    (periods.flatMap charges).length = cost periods := by
  induction periods with
  | nil => rfl
  | cons p ps ih =>
    cases p <;> simp [charges,cost] at ih ⊢ <;> omega

inductive Outcome where
  | budget
  | failure (e : Error)
  | done (hits : List Int)

/-- Debit before examining the outcome, including before a DST error.
    Neither error constructor exposes the accumulated page. -/
def run (cap : Nat) (excluded : List Int) :
    List Result → Nat → List Int → Outcome
  | [], _, kept => .done kept
  | _ :: _, 0, _ => .budget
  | .error e :: _, _+1, _ => .failure e
  | .ok hits :: rest, w+1, kept =>
    run cap excluded rest w (hits.foldl (Collector.insert cap excluded) kept)

theorem prefix_cost (cap : Nat) (excluded : List Int) (past : List (List Int))
    (rest : List Result) (w : Nat) (kept : List Int) :
    run cap excluded (past.map Except.ok ++ rest) w kept =
      if w < past.length then .budget
      else run cap excluded rest (w - past.length)
        (past.flatten.foldl (Collector.insert cap excluded) kept) := by
  induction past generalizing w kept with
  | nil => simp
  | cons hits xs ih =>
    cases w with
    | zero => simp [run]
    | succ w => simp [run,ih,List.foldl_append]

theorem first_failure (cap : Nat) (excluded : List Int) (past : List (List Int))
    (e : Error) (rest : List Result) (w : Nat) (kept : List Int) :
    run cap excluded (past.map Except.ok ++ .error e :: rest) w kept =
      if w ≤ past.length then .budget else .failure e := by
  rw [prefix_cost]
  split
  · rw [ite_eq_left (by omega)]
  · cases h : w - past.length <;> simp only [run] <;> split <;> first | rfl | omega

theorem monotone (cap : Nat) (excluded : List Int) (trace : List Result)
    (w extra : Nat) (kept : List Int) (ok : run cap excluded trace w kept ≠ .budget) :
    run cap excluded trace (w + extra) kept = run cap excluded trace w kept := by
  induction trace generalizing w kept with
  | nil => rfl
  | cons a xs ih =>
    cases w with
    | zero => exact False.elim (ok rfl)
    | succ w =>
      rw [Nat.succ_add]
      cases a with
      | error e => rfl
      | ok hits => exact ih _ _ ok

/-- A successful trace contains all visible hits in its batches, possibly
    with duplicates or reordered images. With insufficient work even an
    already populated initial set cannot escape as a partial result. -/
theorem exact (cap w : Nat) (excluded extras : List Int) (batches : List (List Int)) :
    run cap excluded (batches.map Except.ok) w
      ((materialize [] extras excluded).take cap) =
    if w < batches.length then .budget
    else .done ((materialize batches.flatten extras excluded).take cap) := by
  rw [← List.append_nil (batches.map (Except.ok (ε := Error))),prefix_cost,run,
    Collector.stream,List.nil_append]

/-- Include explicit additions in the same budget. The initial charge
    stream contains the sorted, capped eligible additions, then one batch
    for each period visit or additional candidate. -/
theorem query (r : Denotation.Rule) (keep : Int → Bool) (cap w : Nat)
    (batches : List (List Int))
    (eligible : batches.flatten =
      Series.scan keep (Denotation.groups r) (Denotation.limit r)) :
    let initial := (materialize [] (r.additions.filter keep) r.exclusions).take cap
    let trace := initial.map (fun t => [t]) ++ batches
    run cap r.exclusions (trace.map Except.ok) w [] =
      if w < initial.length + batches.length then .budget
      else .done (((Denotation.evaluate r).filter keep).take cap) := by
  intro initial trace
  have seed : initial.foldl (Collector.insert cap r.exclusions) [] = initial := by
    have eq := Collector.stream cap [] [] r.exclusions initial
    have ord : initial.Pairwise (· < ·) := (materialize_strict _ _ _).take
    have same (t : Int) : t ∈ materialize initial [] r.exclusions ↔ t ∈ initial := by
      rw [materialize_exact]
      simp only [List.not_mem_nil,or_false,and_iff_left_iff_imp]
      intro h
      exact ((materialize_exact _ _ _ _).mp (List.mem_of_mem_take h)).2
    have nd : (materialize initial [] r.exclusions).Nodup :=
      (materialize_strict _ _ _).imp (fun h => Int.ne_of_lt h)
    have size := nd.length_le_of_subset (show materialize initial [] r.exclusions ⊆ initial
      from fun {t} => (same t).mp)
    have e := Page.earliest initial _ ord (materialize_strict initial [] r.exclusions)
      (fun t => (same t).mpr) (fun t h hn => False.elim (hn ((same t).mp h)))
    rw [List.take_of_length_le size] at e
    have small : initial.length ≤ cap := by simp [initial]; omega
    rw [List.nil_append,e,List.take_of_length_le small] at eq
    simpa [materialize,distinct] using eq
  have flat (xs : List Int) : (xs.map (fun t => [t])).flatten = xs := by
    induction xs <;> simp_all only [List.map_cons,List.map_nil,List.flatten_cons,
      List.flatten_nil,List.singleton_append]
  rw [← List.append_nil (trace.map (Except.ok (ε := Error))),prefix_cost,run]
  unfold trace
  rw [List.length_append,List.length_map,List.flatten_append,flat,List.foldl_append,
    seed,eligible,← Query.bounded]
  rfl

end Occura.Work
