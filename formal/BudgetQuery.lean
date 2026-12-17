import Debit
import Streaming

namespace Occura.BudgetQuery
open Debit Denotation Work

def ticks (ss : List Slot) := ss.filterMap Slot.candidate

/-- Each visit starts no later than any remaining candidate, including
    when an empty period separates two nonempty periods. -/
def guards : List Slot → Prop
  | [] => True
  | s :: ss => (∀ x ∈ ticks (s :: ss), s.guardTick ≤ x) ∧ guards ss

theorem period_ticks (start : Int) (ls : List Int) : ticks (period start ls) = ls := by
  cases ls <;> simp [ticks,period,List.filterMap_map,Function.comp_def]

def stream (c : Context) (r : Rule) :=
  Streaming.run r c.lo c.stop c.maxOffset c.cap

theorem stop (c : Context) (r : Rule) (xs : List Int) (n : Nat) (kept : List Int)
    (late : ∀ x ∈ xs, cutoff c kept ≤ x-c.maxOffset) :
    stream c r xs n kept = kept := by
  cases xs with
  | nil => rfl
  | cons x xs =>
    cases n with
    | zero => rfl
    | succ n =>
      have h := late x (by simp)
      unfold cutoff at h
      rw [stream,Streaming.run]
      split
      · rfl
      split at h
      · rename_i full
        cases e : kept.getLast? with
        | none => simp [e] at h; omega
        | some t =>
          simp [e] at h
          simp [full,show t ≤ x-c.maxOffset by omega]
      · omega

theorem next_tick (c : Context) (r : Rule) (xs : List Int) (x : Int) (n : Nat)
    (kept : List Int) (ok : active c (cutoff c kept) x = true) :
    stream c r (x::xs) (n+1) kept =
      stream c r xs (if (image r x).isEmpty then n+1 else n)
        (((image r x).filter (Query.window c.lo c.stop)).foldl
          (Collector.insert c.cap r.exclusions) kept) := by
  simp [active,cutoff] at ok
  rw [stream,Streaming.run]
  split
  · split at ok <;> simp at ok <;> omega
  split
  · rename_i edge
    obtain ⟨full,last⟩ := edge
    cases h : kept.getLast? with
    | none => simp [h] at last
    | some t => simp [h] at last; simp [full,h] at ok; omega
  rfl

/-- The observer supplies complete successful images here. A hidden
    successful image may require a separate clipping argument. -/
theorem complete (c : Context) (r : Rule) (ss : List Slot) (n w : Nat) (kept : List Int)
    (seed : c.seed = r.seed) (excluded : c.excluded = r.exclusions)
    (guard : guards ss) (civil : ∀ x ∈ ticks ss, x < c.civilStop)
    (obs : ∀ x ∈ ticks ss, c.seed ≤ x → ∀ upper,
      c.observe upper x = .ok (!(image r x).isEmpty,image r x))
    (paid : loop c ss n kept w ≠ .budget) :
    loop c ss n kept w = .done (stream c r (ticks ss) n kept) := by
  induction ss generalizing n w kept with
  | nil => rfl
  | cons s ss ih =>
    obtain ⟨lower,tail⟩ := (show (∀ x ∈ ticks (s::ss), s.guardTick ≤ x) ∧ guards ss from guard)
    have sub : ∀ x ∈ ticks ss, x ∈ ticks (s::ss) := by
      intro x hx
      simp only [ticks,List.filterMap_cons]
      cases s.candidate <;> simp [ticks] at hx ⊢ <;> simp [hx]
    have recEq := fun k v ys => ih k v ys tail (fun x h => civil x (sub x h))
      (fun x h => obs x (sub x h))
    rw [loop.eq_def] at paid ⊢
    dsimp only at paid ⊢
    split at *
    · rename_i halt
      rw [ite_eq_left halt]
      rcases halt with zero | late
      · subst n
        cases ticks (s::ss) <;> rfl
      rw [stop]
      intro x h
      have := lower x h
      have := civil x h
      simp [active] at late
      omega
    rename_i cont
    rw [ite_eq_right cont]
    cases w with
    | zero => exact False.elim (paid rfl)
    | succ w =>
      cases h : s.candidate with
      | none =>
        simp only [h,ticks,List.filterMap_cons] at paid ⊢
        exact recEq n w kept paid
      | some x =>
        have eq : ticks (s::ss) = x :: ticks ss := by simp [ticks,h]
        have mem : x ∈ ticks (s::ss) := by simp [eq]
        simp only [h,eq] at paid ⊢
        by_cases live : active c (cutoff c kept) x = true
        · cases n with
          | zero => grind
          | succ n =>
            rw [next_tick _ _ _ _ _ _ live]
            by_cases early : x < c.seed
            · have empty : image r x = [] := by simp [image,← seed,early]
              simp [live,early,empty] at paid ⊢
              exact recEq _ _ _ paid
            have hit := obs x mem (by omega) (cutoff c kept)
            simp [live,early,hit,insertBatch,excluded] at paid ⊢
            cases e : image r x <;> simp [e] at paid ⊢ <;> exact recEq _ _ _ paid
        · simp [live]
          have := civil x mem
          simp [active] at live
          rw [stream,Streaming.run.eq_def]
          cases n <;> simp [cutoff] at live ⊢
          all_goals grind

/-- After the addition debits, either the remaining work runs out or
    the loop returns the earliest cap ticks of full set evaluation. -/
theorem budget_query (c : Context) (r : Rule) (ss : List Slot) (w : Nat)
    (seed : c.seed = r.seed) (excluded : c.excluded = r.exclusions)
    (guard : guards ss) (civil : ∀ x ∈ ticks ss, x < c.civilStop)
    (obs : ∀ x ∈ ticks ss, c.seed ≤ x → ∀ upper,
      c.observe upper x = .ok (!(image r x).isEmpty,image r x))
    (eq : ticks ss = Horizon.nominal r)
    (order : (ticks ss).Pairwise (· < ·))
    (bound : ∀ l ∈ ticks ss, ∀ t ∈ r.resolve l, l-c.maxOffset ≤ t) :
    let keep := Query.window c.lo c.stop
    let init := (materialize [] (r.additions.filter keep) r.exclusions).take c.cap
    loop c ss (limit r) init w =
      if w < (trace c ss (limit r) init).length then .budget
      else .done (((evaluate r).filter keep).take c.cap) := by
  intro keep init
  split
  · exact (threshold _ _ _ _ _).mpr (by assumption)
  rename_i enough
  have paid := mt (threshold c ss (limit r) init w).mp enough
  rw [complete c r _ _ _ _ seed excluded guard civil obs paid]
  unfold stream init keep
  rw [Streaming.exact_run _ _ _ _ _ _ bound order,List.nil_append,eq]
  change Outcome.done ((materialize (Series.scan _ (groups r) _) _ _).take _) = _
  rw [Query.filtered]

theorem prepend (start : Int) (ls : List Int) (ss : List Slot)
    (tail : guards ss) (lower : ∀ x ∈ ls ++ ticks ss, start ≤ x)
    (sorted : (ls ++ ticks ss).Pairwise (· < ·)) :
    guards (period start ls ++ ss) := by
  induction ls generalizing start with
  | nil => simpa [period,guards,ticks,tail] using And.intro lower tail
  | cons x xs ih =>
    simp only [List.cons_append,List.pairwise_cons] at sorted
    rw [period,List.cons_append,guards]
    constructor
    · simpa [ticks,List.filterMap_append,List.filterMap_map,Function.comp_def] using lower
    cases xs with
    | nil => exact tail
    | cons y ys =>
      apply ih y _ sorted.2
      intro t ht
      rcases List.mem_cons.mp ht with rfl|h
      · omega
      exact Int.le_of_lt ((List.pairwise_cons.mp sorted.2).1 _ h)

open Candidates
noncomputable def visits (s : Selectors) (r : Rule) (stride : Int) (is : List Nat) :=
  is.flatMap fun i => Debit.period (bounds s r.seed stride i).1
    (select r.positions (Candidates.period s r.seed stride i))

theorem visits_exact (s : Selectors) (r : Rule) (stride : Int) (is : List Nat) :
    ticks (visits s r stride is) =
      (is.map (Candidates.period s r.seed stride)).flatMap (select r.positions) := by
  induction is with
  | nil => rfl
  | cons i is ih =>
    simp only [visits,List.flatMap_cons,List.map_cons]
    rw [ticks,List.filterMap_append]
    exact congr (congrArg List.append (period_ticks _ _)) ih

theorem visit_guards (s : Selectors) (r : Rule) (stride : Int) (pos : 0 < stride)
    (is : List Nat) (ascending : is.Pairwise (· < ·))
    (ordered : (ticks (visits s r stride is)).Pairwise (· < ·)) :
    guards (visits s r stride is) := by
  induction is with
  | nil => exact True.intro
  | cons i is ih =>
    obtain ⟨lt,rest⟩ := List.pairwise_cons.mp ascending
    rw [visits_exact,List.map_cons,List.flatMap_cons,← visits_exact] at ordered
    apply prepend _ _ _ (ih rest (List.pairwise_append.mp ordered).2.1) _ ordered
    intro x hx
    have low (j : Nat) (mem : x ∈ select r.positions (Candidates.period s r.seed stride j)) :=
      ((complete_period s r.seed stride j x).mp
        (List.mem_of_getElem? (selected _ _ _ |>.mp mem).choose_spec.1)).1
    rcases List.mem_append.mp hx with h|h
    · exact low i h
    rw [visits_exact] at h
    obtain ⟨xs,hxs,hx⟩ := List.mem_flatMap.mp h
    obtain ⟨j,hj,rfl⟩ := List.mem_map.mp hxs
    exact Int.le_trans (Window.starts s r.seed stride i j pos (Nat.le_of_lt (lt j hj))) (low j hx)

theorem expanded (s : Selectors) (base : Rule) (stride : Int) (pos : 0 < stride)
    (periods w : Nat) (c : Context) (seed : c.seed = base.seed)
    (excluded : c.excluded = base.exclusions) (civil : c.civilStop = 315537897600)
    (obs : ∀ x ∈ Horizon.nominal (expand s base stride periods), c.seed ≤ x → ∀ upper,
      c.observe upper x = .ok (!(image base x).isEmpty,image base x))
    (bound : ∀ l ∈ Horizon.nominal (expand s base stride periods),
      ∀ t ∈ base.resolve l, l-c.maxOffset ≤ t) :
    let r := expand s base stride periods
    let ss := visits s base stride (List.range periods)
    let keep := Query.window c.lo c.stop
    let init := (materialize [] (r.additions.filter keep) r.exclusions).take c.cap
    loop c ss (limit r) init w =
      if w < (trace c ss (limit r) init).length then .budget
      else .done (((evaluate r).filter keep).take c.cap) := by
  intro r ss keep init
  have eq : ticks ss = Horizon.nominal r := visits_exact _ _ _ _
  have order := Nominal.ordered s base stride periods pos
  change (Horizon.nominal r).Pairwise (· < ·) at order
  rw [← eq] at order
  apply budget_query c r ss w seed excluded
    (visit_guards s base stride pos _ List.pairwise_lt_range order) _ _ eq order
  · rw [eq]; exact bound
  · rw [eq,civil]
    intro x hx
    obtain ⟨i,_,j,h,_⟩ := (positioned s base stride periods x).mp hx
    exact ((complete_period s base.seed stride i x).mp (List.mem_of_getElem? h)).2.2.2.1
  · rw [eq]; exact obs

end Occura.BudgetQuery
