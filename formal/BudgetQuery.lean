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

/-- The observer may suppress a whole group outside the live interval,
    retaining its contribution to the quota. -/
def observes (c : Context) (upper x : Int) (xs : List Int) :=
  ∃ ys, c.observe upper x = .ok (!xs.isEmpty,ys) ∧
    (ys = xs ∨ (ys = [] ∧ ∀ t ∈ xs, c.lo ≤ t → upper ≤ t))

theorem isolated (c : Context) (g : Resolution.Gap) (f : Resolution.Fold)
    (lower upper t a b x : Int) (xs : List Int) (low : lower ≤ c.lo)
    (impl : c.observe upper x = Relevance.observe g f lower upper t a b x)
    (ok : Resolution.resolve g f t a b x = .ok xs) :
    observes c upper x xs := by
  unfold observes
  rw [impl,Relevance.observe,ok]
  by_cases h : Relevance.needed lower upper t a b x
  · exact ⟨xs,by simp [h],.inl rfl⟩
  refine ⟨[],by simp [h],.inr ⟨rfl,?_⟩⟩
  intro u hu le
  have := Relevance.encloses g f t a b x u xs ok hu
  unfold Relevance.needed at h
  omega

def retained (c : Context) (kept : List Int) :=
  ∃ seen extra, kept = (materialize seen extra c.excluded).take c.cap

theorem preserve (c : Context) (kept batch : List Int) (inv : retained c kept) :
    retained c (insertBatch c kept batch) := by
  obtain ⟨seen,extra,rfl⟩ := inv
  exact ⟨seen ++ batch,extra,Collector.stream _ _ _ _ _⟩

theorem hidden (c : Context) (kept xs : List Int) (inv : retained c kept)
    (late : ∀ t ∈ xs, c.lo ≤ t → cutoff c kept ≤ t) :
    insertBatch c kept (xs.filter (Query.window c.lo c.stop)) = kept := by
  have h (t : Int) (ht : t ∈ xs.filter (Query.window c.lo c.stop)) :
      cutoff c kept ≤ t ∧ t < c.stop := by
    obtain ⟨mem,inside⟩ := List.mem_filter.mp ht
    simp [Query.window] at inside
    exact ⟨late t mem inside.1,inside.2⟩
  cases eq : xs.filter (Query.window c.lo c.stop) with
  | nil => rfl
  | cons x rest =>
    rw [eq] at h
    have lt := h x (by simp)
    unfold cutoff at lt
    split at lt
    · rename_i full
      cases edge : kept.getLast? with
      | none => simp [edge] at lt; omega
      | some last =>
        have bound (t : Int) (ht : t ∈ x :: rest) : last ≤ t := by
          have hh := h t ht
          simp [cutoff,full,edge] at hh
          omega
        obtain ⟨seen,extra,rfl⟩ := inv
        rw [List.length_take] at full
        rw [insertBatch,Collector.stream]
        exact Page.cutoff _ _ _ _ _ _ (by omega) edge bound
    · omega

theorem observed_batch (c : Context) (kept xs : List Int) (x : Int)
    (inv : retained c kept) (obs : observes c (cutoff c kept) x xs) :
    ∃ ys, c.observe (cutoff c kept) x = .ok (!xs.isEmpty,ys) ∧
      insertBatch c kept (ys.filter (Query.window c.lo c.stop)) =
      insertBatch c kept (xs.filter (Query.window c.lo c.stop)) := by
  obtain ⟨ys,h,eq⟩ := obs
  refine ⟨ys,h,?_⟩
  rcases eq with rfl|⟨rfl,late⟩
  · rfl
  exact (hidden c kept xs inv late).symm

theorem empty_suffix (c : Context) (r : Rule) (xs : List Int) (n : Nat) (kept : List Int)
    (empty : ∀ x ∈ xs, image r x = []) : stream c r xs n kept = kept := by
  induction xs with
  | nil => rfl
  | cons x xs ih =>
    obtain ⟨head,tail⟩ := List.forall_mem_cons.mp empty
    cases n with
    | zero => rfl
    | succ n =>
      rw [stream,Streaming.run]
      split
      · rfl
      split
      · rfl
      simp [head]
      exact ih tail

theorem complete (c : Context) (r : Rule) (ss : List Slot) (n w : Nat) (kept : List Int)
    (seed : c.seed = r.seed) (excluded : c.excluded = r.exclusions)
    (guard : guards ss) (order : (ticks ss).Pairwise (· < ·))
    (civil : ∀ x ∈ ticks ss, c.civilStop ≤ x → image r x = [])
    (obs : ∀ x ∈ ticks ss, c.seed ≤ x → x < c.civilStop → ∀ upper,
      observes c upper x (image r x))
    (inv : retained c kept)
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
    have recEq := fun k v ys => ih k v ys tail (by
      simp only [ticks,List.filterMap_cons] at order ⊢
      cases h : s.candidate <;> simp [h] at order <;> grind) (fun x h => civil x (sub x h))
      (fun x h => obs x (sub x h))
    rw [loop.eq_def] at paid ⊢
    dsimp only at paid ⊢
    split at *
    · rename_i halt
      rw [ite_eq_left halt]
      rcases halt with zero | late
      · subst n
        cases ticks (s::ss) <;> rfl
      by_cases past : c.civilStop ≤ s.guardTick
      · rw [empty_suffix]
        intro x h
        exact civil x h (Int.le_trans past (lower x h))
      rw [stop]
      intro x h
      have := lower x h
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
        exact recEq n w kept inv paid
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
              exact recEq _ _ _ inv paid
            obtain ⟨ys,hit,batch⟩ := observed_batch c kept _ x inv (obs x mem (by omega) (by simp [active] at live; omega) (cutoff c kept))
            simp [live,early,hit,batch] at paid ⊢
            have next := preserve c kept ((image r x).filter (Query.window c.lo c.stop)) inv
            have recStep := recEq _ _ _ next paid
            simpa [insertBatch,excluded] using recStep
        · simp [live]
          by_cases past : c.civilStop ≤ x
          · rw [empty_suffix]
            intro y hy
            apply civil y (by rw [eq]; exact hy)
            rw [eq] at order
            rcases List.mem_cons.mp hy with rfl|h
            · omega
            have := (List.pairwise_cons.mp order).1 y h
            omega
          simp [active] at live
          rw [stream,Streaming.run.eq_def]
          cases n <;> simp [cutoff] at live ⊢
          all_goals grind

/-- After the addition debits, either the remaining work runs out or
    the loop returns the earliest cap ticks of full set evaluation. -/
theorem budget_query (c : Context) (r : Rule) (ss : List Slot) (w quota : Nat) (rank : quota = limit r ∨ (groups r).length ≤ quota ∧ (groups r).length = limit r)
    (seed : c.seed = r.seed) (excluded : c.excluded = r.exclusions)
    (guard : guards ss) (civil : ∀ x ∈ ticks ss, c.civilStop ≤ x → image r x = [])
    (obs : ∀ x ∈ ticks ss, c.seed ≤ x → x < c.civilStop → ∀ upper,
      observes c upper x (image r x))
    (eq : ticks ss = Horizon.nominal r)
    (order : (ticks ss).Pairwise (· < ·))
    (bound : ∀ l ∈ ticks ss, ∀ t ∈ r.resolve l, l-c.maxOffset ≤ t) :
    let keep := Query.window c.lo c.stop
    let init := (materialize [] (r.additions.filter keep) r.exclusions).take c.cap
    loop c ss quota init w =
      if w < (trace c ss quota init).length then .budget
      else .done (((evaluate r).filter keep).take c.cap) := by
  intro keep init
  split
  · exact (threshold _ _ _ _ _).mpr (by assumption)
  rename_i enough
  have paid := mt (threshold c ss quota init w).mp enough
  rw [complete c r _ _ _ _ seed excluded guard order civil obs ⟨[],r.additions.filter keep,by simp [init,excluded]⟩ paid]
  unfold stream init keep
  rw [Streaming.exact_run _ _ _ _ _ _ bound order,List.nil_append,eq]
  change Outcome.done ((materialize (Series.scan (Query.window c.lo c.stop) (groups r) quota) _ _).take _) = _
  have same : Series.scan (Query.window c.lo c.stop) (groups r) quota =
      Series.scan (Query.window c.lo c.stop) (groups r) (limit r) := by
    rcases rank with rfl|⟨large,eqLen⟩
    · rfl
    rw [Window.unlimited _ _ _ large,eqLen]
  rw [same]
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
    (obs : ∀ x ∈ Horizon.nominal (expand s base stride periods), c.seed ≤ x → x < c.civilStop → ∀ upper,
      observes c upper x (image base x))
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
  apply budget_query c r ss w (limit r) (.inl rfl) seed excluded
    (visit_guards s base stride pos _ List.pairwise_lt_range order) _ _ eq order
  · rw [eq]; exact bound
  · rw [eq,civil]
    intro x hx
    obtain ⟨i,_,j,h,_⟩ := (positioned s base stride periods x).mp hx
    have := ((complete_period s base.seed stride i x).mp (List.mem_of_getElem? h)).2.2.2.1
    intro late; omega
  · rw [eq]; exact obs

open ZoneTable

def table (g : Resolution.Gap) (f : Resolution.Fold) (lower upper x a : Int) :
    List Change → Except Resolution.Error (Bool × List Int)
  | [] => .ok (true,if lower ≤ x-a ∧ x-a < upper then [x-a] else [])
  | d :: ds => if d.atUtc ≤ x-86400 then table g f lower upper x d.offset ds
    else Relevance.observe g f lower upper d.atUtc a d.offset x

theorem table_hidden (c : Context) (g : Resolution.Gap) (f : Resolution.Fold)
    (lower upper x a : Int) (cs : List Change) (xs : List Int) (low : lower ≤ c.lo)
    (impl : c.observe upper x = table g f lower upper x a cs)
    (ok : project g f x a cs = .ok xs) :
    observes c upper x xs := by
  induction cs generalizing a with
  | nil =>
    rw [project] at ok
    cases ok
    unfold observes
    rw [impl,table]
    split
    · exact ⟨_,rfl,.inl rfl⟩
    · refine ⟨[],rfl,.inr ⟨rfl,?_⟩⟩
      simp
      omega
  | cons d ds ih =>
    rw [table] at impl
    rw [project] at ok
    split at ok
    · rename_i old
      rw [ite_eq_left old] at impl
      exact ih _ impl ok
    · rename_i near
      rw [ite_eq_right near] at impl
      exact isolated c g f lower upper d.atUtc a d.offset x xs low impl ok

theorem counted_table (s : Selectors) (base : Rule) (stride : Int) (pos : 0 < stride)
    (periods w quota : Nat) (count : base.bound = .count quota)
    (c : Context) (seed : c.seed = base.seed) (excluded : c.excluded = base.exclusions)
    (civil : c.civilStop = 315537897600) (g : Resolution.Gap) (f : Resolution.Fold)
    (a lower minOffset : Int) (cs : List Change) (low : lower ≤ c.lo)
    (va : valid a) (vc : ∀ d ∈ cs, valid d.offset) (sep : spaced cs)
    (initial : minOffset ≤ a ∧ a ≤ c.maxOffset)
    (offsets : ∀ d ∈ cs, minOffset ≤ d.offset ∧ d.offset ≤ c.maxOffset)
    (impl : ∀ upper x, c.observe upper x = table g f lower upper x a cs)
    (ok : ∀ x ∈ Horizon.nominal (expand s base stride periods),
      localScan g f x a cs = .ok (base.resolve x)) :
    let r := expand s base stride periods
    let ss := visits s base stride (List.range periods)
    let keep := Query.window c.lo c.stop
    let init := (materialize [] (r.additions.filter keep) r.exclusions).take c.cap
    loop c ss quota init w =
      if w < (trace c ss quota init).length then .budget
      else .done (((evaluate r).filter keep).take c.cap) := by
  have correct (x : Int) (hx : x ∈ Horizon.nominal (expand s base stride periods)) :=
    (ZoneTable.scan_exact g f x a cs va vc sep).trans (ok x hx)
  have eq : limit (expand s base stride periods) = quota := by simp [limit,expand,count]
  intro r ss keep init
  rw [← eq]
  apply expanded s base stride pos periods w c seed excluded civil
  · intro x hx after _ upper
    rw [image,ite_eq_right (by omega),count]
    exact table_hidden c g f lower upper x a cs _ low (impl upper x) (correct x hx)
  · intro x hx t ht
    exact (image_bounds g f x a minOffset c.maxOffset t cs _ initial offsets (correct x hx) ht).1

/-- A civil UNTIL is inclusive. The loop uses a nonbinding quota so
    even empty trailing periods have their actual charge. -/
theorem civil_until (s : Selectors) (base : Rule) (stride : Int) (pos : 0 < stride)
    (periods w quota : Nat) (last : Int) (ending : base.bound = .civil last)
    (c : Context) (seed : c.seed = base.seed) (excluded : c.excluded = base.exclusions)
    (civil : c.civilStop = last+1)
    (large : (groups (expand s base stride periods)).length < quota)
    (obs : ∀ x ∈ Horizon.nominal (expand s base stride periods), c.seed ≤ x → x ≤ last →
      ∀ upper, observes c upper x (base.resolve x))
    (bound : ∀ l ∈ Horizon.nominal (expand s base stride periods),
      ∀ t ∈ base.resolve l, l-c.maxOffset ≤ t) :
    let r := expand s base stride periods
    let ss := visits s base stride (List.range periods)
    let keep := Query.window c.lo c.stop
    let init := (materialize [] (r.additions.filter keep) r.exclusions).take c.cap
    loop c ss quota init w =
      if w < (trace c ss quota init).length then .budget
      else .done (((evaluate r).filter keep).take c.cap) := by
  intro r ss keep init
  have eq : ticks ss = Horizon.nominal r := visits_exact _ _ _ _
  have order : (Horizon.nominal r).Pairwise (· < ·) := Nominal.ordered s base stride periods pos
  rw [← eq] at order
  have kind : r.bound = .civil last := ending
  have unlimited : limit r = (groups r).length := by simp [limit,kind]
  apply budget_query c r ss w quota (.inr ⟨Nat.le_of_lt large,unlimited.symm⟩) seed excluded
    (visit_guards s base stride pos _ List.pairwise_lt_range order) _ _ eq order
  · rw [eq]; exact bound
  · intro x _ late
    simp [image,kind,show ¬ x ≤ last by omega]
  · rw [eq]
    intro x hx after before upper
    have le : x ≤ last := by omega
    rw [image,ite_eq_right (show ¬ x < r.seed by change ¬ x < base.seed; omega),kind]
    simpa [le,r,expand] using obs x hx after le upper

end Occura.BudgetQuery
