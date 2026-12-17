import FirstError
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
theorem suffix_query (c : Context) (r : Rule) (ss : List Slot) (w quota : Nat)
    (seed : c.seed = r.seed) (excluded : c.excluded = r.exclusions)
    (guard : guards ss) (civil : ∀ x ∈ ticks ss, c.civilStop ≤ x → image r x = [])
    (obs : ∀ x ∈ ticks ss, c.seed ≤ x → x < c.civilStop → ∀ upper,
      observes c upper x (image r x))
    (agree : Series.scan (Query.window c.lo c.stop) ((ticks ss).map (image r)) quota =
      Series.scan (Query.window c.lo c.stop) (groups r) (limit r))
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
  rw [Streaming.exact_run _ _ _ _ _ _ bound order,List.nil_append,agree]
  rw [Query.filtered]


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
  apply suffix_query c r ss w quota seed excluded guard civil obs _ order bound
  rw [eq]
  change Series.scan _ (groups r) quota = _
  rcases rank with rfl|⟨large,eqLen⟩
  · rfl
  rw [Window.unlimited _ _ _ large,eqLen]

/-- Seeking without COUNT requires no prefix rank. Earlier civil groups
    are invisible when their latest possible UTC projection is below lo. -/
theorem seek (c : Context) (r : Rule) (ss : List Slot) (past : List Int) (w quota : Nat)
    (seed : c.seed = r.seed) (excluded : c.excluded = r.exclusions)
    (guard : guards ss) (civil : ∀ x ∈ ticks ss, c.civilStop ≤ x → image r x = [])
    (obs : ∀ x ∈ ticks ss, c.seed ≤ x → x < c.civilStop → ∀ upper,
      observes c upper x (image r x))
    (eq : Horizon.nominal r = past ++ ticks ss)
    (order : (Horizon.nominal r).Pairwise (· < ·))
    (unlimited : limit r = (groups r).length)
    (large : (groups r).length < quota)
    (minOffset : Int) (early : ∀ x ∈ past, x < c.lo + minOffset)
    (latest : ∀ x ∈ past, ∀ t ∈ r.resolve x, t ≤ x-minOffset)
    (bound : ∀ l ∈ ticks ss, ∀ t ∈ r.resolve l, l-c.maxOffset ≤ t) :
    let keep := Query.window c.lo c.stop
    let init := (materialize [] (r.additions.filter keep) r.exclusions).take c.cap
    loop c ss quota init w =
      if w < (trace c ss quota init).length then .budget
      else .done (((evaluate r).filter keep).take c.cap) := by
  rw [eq] at order
  apply suffix_query c r ss w quota seed excluded guard civil obs _
    (List.pairwise_append.mp order).2.1 bound
  let pre := past.map (image r)
  let post := (ticks ss).map (image r)
  have parts : groups r = pre ++ post := by
    change (Horizon.nominal r).map _ = _
    rw [eq,List.map_append]
  have silent (g : List Int) (hg : g ∈ pre) (t : Int) (ht : t ∈ g) :
      Query.window c.lo c.stop t = false := by
    obtain ⟨x,hx,rfl⟩ := List.mem_map.mp hg
    have mem : t ∈ r.resolve x := by
      unfold image at ht
      split at ht
      · contradiction
      cases e : r.bound <;> simp [e] at ht <;> grind
    have := latest x hx t mem
    have := early x hx
    simp [Query.window]
    omega
  rw [unlimited,parts,Optimization.skip_counted _ pre post _ (Optimization.rank pre) silent rfl]
  rw [parts,List.length_append] at large
  have size : Optimization.rank pre ≤ pre.length := List.length_filter_le _ _
  exact (Window.unlimited _ post quota (by omega)).trans
    (Window.unlimited _ post _ (by rw [List.length_append]; omega)).symm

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
  is.flatMap fun i => Debit.period (max 0 (bounds s r.seed stride i).1)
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
        (List.mem_of_getElem? (selected _ _ _ |>.mp mem).choose_spec.1))
    rcases List.mem_append.mp hx with h|h
    · have := low i h; omega
    rw [visits_exact] at h
    obtain ⟨xs,hxs,hx⟩ := List.mem_flatMap.mp h
    obtain ⟨j,hj,rfl⟩ := List.mem_map.mp hxs
    have := Window.starts s r.seed stride i j pos (Nat.le_of_lt (lt j hj))
    have := low j hx
    omega

/-- A strict sequence of integer ticks cannot be longer than its span. -/
theorem span (xs : List Int) (lo hi : Int) (range : lo ≤ hi)
    (order : xs.Pairwise (· < ·)) (inside : ∀ x ∈ xs, lo ≤ x ∧ x < hi) :
    (xs.length : Int) ≤ hi-lo := by
  induction xs generalizing lo with
  | nil => simp; omega
  | cons x xs ih =>
    obtain ⟨head,tail⟩ := List.forall_mem_cons.mp inside
    obtain ⟨lt,sorted⟩ := List.pairwise_cons.mp order
    have := ih (x+1) (by omega) sorted (fun y hy => ⟨lt y hy,(tail y hy).2⟩)
    simp only [List.length_cons]
    omega

theorem group_bound (s : Selectors) (base : Rule) (stride : Int) (pos : 0 < stride)
    (periods : Nat) : (groups (expand s base stride periods)).length ≤ 315537897600 := by
  let r := expand s base stride periods
  have inside (x : Int) (hx : x ∈ Horizon.nominal r) : 0 ≤ x ∧ x < 315537897600 := by
    obtain ⟨i,_,j,h,_⟩ := (positioned s base stride periods x).mp hx
    have b := (complete_period s base.seed stride i x).mp (List.mem_of_getElem? h)
    exact ⟨b.2.2.1,b.2.2.2.1⟩
  have := span _ 0 315537897600 (by decide) (Nominal.ordered s base stride periods pos) inside
  change ((Horizon.nominal r).map (image r)).length ≤ _
  rw [List.length_map]
  change ((Horizon.nominal r).length : Int) ≤ _ at this
  omega

def machineQuota (r : Rule) : Nat :=
  match r.bound with
  | .count n => n
  | _ => 9223372036854775807

theorem quota_valid (s : Selectors) (base : Rule) (stride : Int) (pos : 0 < stride)
    (periods : Nat) :
    let r := expand s base stride periods
    machineQuota r = limit r ∨
      (groups r).length < machineQuota r ∧ (groups r).length = limit r := by
  intro r
  have h : (groups r).length ≤ 315537897600 := group_bound s base stride pos periods
  unfold machineQuota limit
  cases r.bound <;> simp <;> omega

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
    loop c ss (machineQuota r) init w =
      if w < (trace c ss (machineQuota r) init).length then .budget
      else .done (((evaluate r).filter keep).take c.cap) := by
  intro r ss keep init
  have eq : ticks ss = Horizon.nominal r := visits_exact _ _ _ _
  have order := Nominal.ordered s base stride periods pos
  change (Horizon.nominal r).Pairwise (· < ·) at order
  rw [← eq] at order
  have valid := quota_valid s base stride pos periods
  apply budget_query c r ss w (machineQuota r) (by
    exact valid.imp_right fun h => ⟨Nat.le_of_lt h.1,h.2⟩) seed excluded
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

/-- Check the entire selected image after envelope relevance but before
    window filtering. A hidden image has no ticks left to validate. -/
def civilCheck : Except Resolution.Error (Bool × List Int) →
    Except Resolution.Error (Bool × List Int)
  | .error e => .error e
  | .ok (used,ys) =>
    if ys.all (fun t => decide (0 ≤ t ∧ t < 315537897600)) then .ok (used,ys)
    else .error .outOfRange

theorem civil_failure (used : Bool) (ys : List Int) :
    civilCheck (.ok (used,ys)) = .error .outOfRange ↔
      ∃ t ∈ ys, t < 0 ∨ 315537897600 ≤ t := by
  simp [civilCheck,List.all_eq_true]
  grind

theorem civil_hidden (g : Resolution.Gap) (f : Resolution.Fold)
    (lower upper t a b x : Int) (xs : List Int)
    (ok : Resolution.resolve g f t a b x = .ok xs)
    (hidden : ¬ Relevance.needed lower upper t a b x) :
    civilCheck (Relevance.observe g f lower upper t a b x) = .ok (!xs.isEmpty,[]) := by
  simp [Relevance.observe,ok,hidden,civilCheck]

theorem civil_visible (g : Resolution.Gap) (f : Resolution.Fold)
    (lower upper t a b x : Int) (xs : List Int)
    (ok : Resolution.resolve g f t a b x = .ok xs) :
    civilCheck (Relevance.observe g f lower upper t a b x) = .error .outOfRange ↔
      Relevance.needed lower upper t a b x ∧
      ∃ u ∈ xs, u < 0 ∨ 315537897600 ≤ u := by
  by_cases see : Relevance.needed lower upper t a b x
  · simp [Relevance.observe,ok,see,civil_failure]
  rw [civil_hidden _ _ _ _ _ _ _ _ _ ok see]
  simp [see]

/-- A visited slot debits work before checking all selected images,
    even if an out-of-era member would be filtered from the page. -/
theorem range_slot (c : Context) (guardTick x : Int) (ss : List Slot)
    (quota w : Nat) (kept ys : List Int) (used : Bool)
    (visit : active c (cutoff c kept) guardTick = true)
    (attempt : active c (cutoff c kept) x = true) (after : c.seed ≤ x)
    (impl : c.observe (cutoff c kept) x = civilCheck (.ok (used,ys)))
    (outside : ∃ t ∈ ys, t < 0 ∨ 315537897600 ≤ t) :
    loop c (⟨guardTick,some x⟩ :: ss) (quota+1) kept w =
      if w = 0 then .budget else .failure .outOfRange := by
  rw [(civil_failure _ _).mpr outside] at impl
  cases w <;> simp [loop,visit,attempt,Int.not_lt.mpr after,impl]

theorem checked_observation (c : Context) (upper x : Int) (xs : List Int)
    {g : Resolution.Gap} {f : Resolution.Fold} {lower a : Int} {cs : List Change}
    (safe : ∀ t ∈ xs, 0 ≤ t ∧ t < 315537897600)
    (impl : ∀ hi l, c.observe hi l = civilCheck (table g f lower hi l a cs))
    (low : lower ≤ c.lo)
    (ok : project g f x a cs = .ok xs) : observes c upper x xs := by
  let raw := { c with observe := fun hi l => table g f lower hi l a cs }
  obtain ⟨ys,eq,shape⟩ := table_hidden raw g f lower upper x a cs xs low rfl ok
  have valid : ∀ t ∈ ys, 0 ≤ t ∧ t < 315537897600 := by
    rcases shape with rfl | ⟨rfl,_⟩
    · exact safe
    · simp
  refine ⟨ys,?_,shape⟩
  change table g f lower upper x a cs = _ at eq
  rw [impl,eq]
  simp [civilCheck,List.all_eq_true]
  exact valid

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
  have eq : machineQuota (expand s base stride periods) = quota := by simp [machineQuota,expand,count]
  intro r ss keep init
  rw [← eq]
  apply expanded s base stride pos periods w c seed excluded civil
  · intro x hx after _ upper
    rw [image,ite_eq_right (by omega),count]
    exact table_hidden c g f lower upper x a cs _ low (impl upper x) (correct x hx)
  · intro x hx t ht
    exact (image_bounds g f x a minOffset c.maxOffset t cs _ initial offsets (correct x hx) ht).1

theorem checked_counted_table (s : Selectors) (base : Rule) (stride : Int) (pos : 0 < stride)
    (periods w quota : Nat) (count : base.bound = .count quota)
    (c : Context) (seed : c.seed = base.seed) (excluded : c.excluded = base.exclusions)
    (civil : c.civilStop = 315537897600) (g : Resolution.Gap) (f : Resolution.Fold)
    (a lower minOffset : Int) (cs : List Change) (low : lower ≤ c.lo)
    (va : valid a) (vc : ∀ d ∈ cs, valid d.offset) (sep : spaced cs)
    (initial : minOffset ≤ a ∧ a ≤ c.maxOffset)
    (offsets : ∀ d ∈ cs, minOffset ≤ d.offset ∧ d.offset ≤ c.maxOffset)
    (impl : ∀ upper x, c.observe upper x = civilCheck (table g f lower upper x a cs))
    (safe : ∀ x ∈ Horizon.nominal (expand s base stride periods),
      ∀ t ∈ base.resolve x, 0 ≤ t ∧ t < 315537897600)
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
  have eq : machineQuota (expand s base stride periods) = quota := by simp [machineQuota,expand,count]
  intro r ss keep init
  rw [← eq]
  apply expanded s base stride pos periods w c seed excluded civil
  · intro x hx after _ upper
    rw [image,ite_eq_right (by omega),count]
    exact checked_observation c upper x _ (safe x hx) impl low (correct x hx)
  · intro x hx t ht
    exact (image_bounds g f x a minOffset c.maxOffset t cs _ initial offsets (correct x hx) ht).1

theorem constructed_table (s : Selectors) (base : Rule) (stride : Int) (pos : 0 < stride)
    (periods w quota : Nat) (count : base.bound = .count quota)
    (c : Context) (seed : c.seed = base.seed) (excluded : c.excluded = base.exclusions)
    (civil : c.civilStop = 315537897600) (g : Resolution.Gap) (f : Resolution.Fold)
    (a lower : Int) (cs : List Change) (low : lower ≤ c.lo)
    (built : accepted true a cs) (maximum : c.maxOffset = (extrema a a cs).2)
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
  obtain ⟨va,vc,sep,initial,offsets⟩ := accepted_bounds true a cs built
  exact counted_table s base stride pos periods w quota count c seed excluded civil g f a lower
    (extrema a a cs).1 cs low va vc sep (maximum.symm ▸ initial) (maximum.symm ▸ offsets) impl ok

/-- A civil UNTIL is inclusive. The loop uses a nonbinding quota so
    even empty trailing periods have their actual charge. -/
theorem civil_until (s : Selectors) (base : Rule) (stride : Int) (pos : 0 < stride)
    (periods w : Nat) (last : Int) (ending : base.bound = .civil last)
    (c : Context) (seed : c.seed = base.seed) (excluded : c.excluded = base.exclusions)
    (civil : c.civilStop = last+1)
    (obs : ∀ x ∈ Horizon.nominal (expand s base stride periods), c.seed ≤ x → x ≤ last →
      ∀ upper, observes c upper x (base.resolve x))
    (bound : ∀ l ∈ Horizon.nominal (expand s base stride periods),
      ∀ t ∈ base.resolve l, l-c.maxOffset ≤ t) :
    let r := expand s base stride periods
    let ss := visits s base stride (List.range periods)
    let keep := Query.window c.lo c.stop
    let init := (materialize [] (r.additions.filter keep) r.exclusions).take c.cap
    loop c ss (machineQuota r) init w =
      if w < (trace c ss (machineQuota r) init).length then .budget
      else .done (((evaluate r).filter keep).take c.cap) := by
  intro r ss keep init
  have eq : ticks ss = Horizon.nominal r := visits_exact _ _ _ _
  have order : (Horizon.nominal r).Pairwise (· < ·) := Nominal.ordered s base stride periods pos
  rw [← eq] at order
  have kind : r.bound = .civil last := ending
  have unlimited : limit r = (groups r).length := by simp [limit,kind]
  have size : (groups r).length ≤ 315537897600 := group_bound s base stride pos periods
  have large : (groups r).length < machineQuota r := by simp [machineQuota,kind]; omega
  apply budget_query c r ss w (machineQuota r) (.inr ⟨Nat.le_of_lt large,unlimited.symm⟩) seed excluded
    (visit_guards s base stride pos _ List.pairwise_lt_range order) _ _ eq order
  · rw [eq]; exact bound
  · intro x _ late
    simp [image,kind,show ¬ x ≤ last by omega]
  · rw [eq]
    intro x hx after before upper
    have le : x ≤ last := by omega
    rw [image,ite_eq_right (show ¬ x < r.seed by change ¬ x < base.seed; omega),kind]
    simpa [le,r,expand] using obs x hx after le upper


/-- For a fixed-width grid the integer quotient skips only periods
    ending at or before the search key, including gaps between periods. -/
theorem fixed_seek (base width stride lo minOffset i x : Int)
    (positive : 0 < stride) (width_le : width ≤ stride) (index : 0 ≤ i)
    (skipped : i < max 0 (lo + minOffset - base) / stride)
    (before_end : x < base + i*stride + width) :
    x < lo + minOffset := by
  have h := (Int.le_ediv_iff_mul_le positive).mp (show i+1 ≤
    max 0 (lo + minOffset - base) / stride by omega)
  have pos := Int.mul_nonneg index (Int.le_of_lt positive)
  rw [Int.add_mul,Int.one_mul] at h
  omega

/-- Indexed lookup implements the recursive observer even when policy
    resolution can fail or the cutoff hides the entire envelope. -/
def indexedObserve (g : Resolution.Gap) (f : Resolution.Fold)
    (lower upper x a : Int) (cs : List Change) (i : Nat) :=
  let old := previous a cs i
  match cs[i]? with
  | none => Except.ok (true, if lower ≤ x-old ∧ x-old < upper then [x-old] else [])
  | some d => Relevance.observe g f lower upper d.atUtc old d.offset x

theorem indexed_table (g : Resolution.Gap) (f : Resolution.Fold)
    (lower upper x a : Int) (cs : List Change) (i : Nat) (h : partition cs x i) :
    indexedObserve g f lower upper x a cs i = table g f lower upper x a cs := by
  induction cs generalizing a i with
  | nil =>
    have : i = 0 := Nat.eq_zero_of_le_zero h.1
    subst i
    rfl
  | cons d ds ih =>
    cases i with
    | zero =>
      have late := mt (h.2 0 d rfl).mpr (Nat.lt_irrefl 0)
      rw [table,ite_eq_right late]
      rfl
    | succ i =>
      obtain ⟨early,rest⟩ := partition_tail d ds x i h
      rw [table,ite_eq_left early,← ih _ i rest]
      have prev : previous a (d::ds) (i+1) = previous d.offset ds i := by
        cases i with
        | zero => rfl
        | succ j =>
          obtain ⟨e,he,_⟩ := predecessor ds x j rest
          simp [previous,he]
      simp only [indexedObserve,prev,List.getElem?_cons_succ]

/-- A concrete COUNT context keeps the full history for quota consumption. -/
def literalContext (base : Rule) (a : Int) (cs : List Change) (idx : Int → Nat)
    (lo hi : Int) (cap : Nat) : Context where
  seed := base.seed
  civilStop := 315537897600
  maxOffset := (extrema a a cs).2
  lo := lo
  stop := hi
  cap := cap
  excluded := base.exclusions
  observe upper x := civilCheck
    (indexedObserve .skip .both (-2^63) upper x a cs (idx x))

/-- No assumption about the observer, resolution success or individual
    UTC images. The offset envelope must fit the civil era for the
    positioned labels in this finite expansion. -/
theorem literal_counted (s : Selectors) (base : Rule) (stride : Int) (pos : 0 < stride)
    (periods w quota : Nat) (count : base.bound = .count quota)
    (a : Int) (cs : List Change) (idx : Int → Nat)
    (built : accepted true a cs) (part : ∀ x, partition cs x (idx x))
    (resolver : base.resolve = images a cs idx)
    (interior : ∀ x ∈ Horizon.nominal (expand s base stride periods),
      (extrema a a cs).2 ≤ x ∧ x < 315537897600 + (extrema a a cs).1)
    (lo hi : Int) (cap : Nat) (start : 0 ≤ lo) :
    let c := literalContext base a cs idx lo hi cap
    let r := expand s base stride periods
    let ss := visits s base stride (List.range periods)
    let keep := Query.window lo hi
    let init := extras c hi r.additions
    preload c ss quota init [] w =
      if w < init.length + (trace c ss quota init).length then .budget
      else .done (((evaluate r).filter keep).take cap) := by
  intro c r ss keep init
  obtain ⟨va,vc,sep,initial,offsets⟩ := accepted_bounds true a cs built
  have exactImage (x : Int) : project .skip .both x a cs = .ok (base.resolve x) := by
    rw [resolver, ← lookup_project _ _ _ _ _ _ (part x), lookup_literal]
  have safe (x : Int) (hx : x ∈ Horizon.nominal r) (u : Int) (hu : u ∈ base.resolve x) :
      0 ≤ u ∧ u < 315537897600 := by
    have := image_bounds .skip .both x a _ _ u cs _ initial offsets (exactImage x) hu
    have := interior x hx
    omega
  have impl (upper x : Int) :
      c.observe upper x = civilCheck (table .skip .both (-2^63) upper x a cs) := by
    exact congrArg civilCheck (indexed_table _ _ _ _ _ _ _ _ (part x))
  have eq := checked_counted_table s base stride pos periods (w-init.length) quota count
    c rfl rfl rfl .skip .both a (-2^63) _ cs (show -2^63 ≤ lo by omega)
    va vc sep initial offsets impl safe
    (fun x _ => (scan_exact _ _ _ _ _ va vc sep).symm.trans (exactImage x))
  rw [preload_cost,List.nil_append]
  split
  · rw [ite_eq_left (by omega)]
  have initialEq : init = (materialize [] (r.additions.filter keep) r.exclusions).take cap := by
    unfold init
    rw [extras_exact]
    rfl
  rw [show loop c ss quota init (w-init.length) =
    (if w-init.length < (trace c ss quota init).length then .budget
      else .done (((evaluate r).filter keep).take cap)) from by
        generalize w - init.length = u at eq ⊢
        rw [initialEq]
        exact eq]
  repeat' first | rfl | omega | split

/-- Count nominal labels with an inverse, independently of the lookup
    algorithm and of the number of UTC instants for each label. -/
def hasInverse (a : Int) (cs : List Change) (seed x : Int) : Prop :=
  seed ≤ x ∧ ∃ u, u + offset u a cs = x

noncomputable def localRank (a : Int) (cs : List Change) (seed : Int) (xs : List Int) :=
  open Classical in (xs.filter (fun x => decide (hasInverse a cs seed x))).length

theorem literal_group (r : Rule) (quota : Nat) (count : r.bound = .count quota)
    (a : Int) (cs : List Change) (idx : Int → Nat)
    (built : accepted true a cs) (part : ∀ x, partition cs x (idx x))
    (resolver : r.resolve = images a cs idx) (x u : Int) :
    u ∈ image r x ↔ r.seed ≤ x ∧ u + offset u a cs = x := by
  have h := images_exact a u cs idx built part [x]
  simp only [List.flatMap_cons,List.flatMap_nil,List.append_nil,List.mem_singleton] at h
  rw [image,count,resolver]
  split <;> simp [h] <;> omega

theorem literal_rank (r : Rule) (quota : Nat) (count : r.bound = .count quota)
    (a : Int) (cs : List Change) (idx : Int → Nat)
    (built : accepted true a cs) (part : ∀ x, partition cs x (idx x))
    (resolver : r.resolve = images a cs idx) (xs : List Int) :
    (survivors (xs.map (image r))).length = localRank a cs r.seed xs := by
  classical
  have test (x : Int) : (image r x).isEmpty = false ↔ hasInverse a cs r.seed x := by
    rw [List.isEmpty_eq_false_iff]
    constructor
    · intro ne
      obtain ⟨u, mem⟩ := List.exists_mem_of_ne_nil _ ne
      obtain ⟨le, eq⟩ := (literal_group r quota count a cs idx built part resolver x u).mp mem
      exact ⟨le,u,eq⟩
    · rintro ⟨le,u,eq⟩ empty
      have := (literal_group r quota count a cs idx built part resolver x u).mpr ⟨le,eq⟩
      simp [empty] at this
  unfold survivors localRank
  induction xs with
  | nil => rfl
  | cons x xs ih =>
    have agree : (!(image r x).isEmpty) = true ↔ hasInverse a cs r.seed x := by
      rw [← test]; cases (image r x).isEmpty <;> simp
    simp only [List.map_cons,List.filter_cons,agree,decide_eq_true_eq]
    split <;> simp [ih]

theorem literal_generated (r : Rule) (quota : Nat) (count : r.bound = .count quota)
    (a : Int) (cs : List Change) (idx : Int → Nat)
    (built : accepted true a cs) (part : ∀ x, partition cs x (idx x))
    (resolver : r.resolve = images a cs idx) (u : Int) :
    generated (groups r) (limit r) u ↔
      r.seed ≤ u + offset u a cs ∧ ∃ past rest,
        Horizon.nominal r = past ++ (u + offset u a cs) :: rest ∧
        localRank a cs r.seed past < quota := by
  have eq : groups r = (Horizon.nominal r).map (image r) := rfl
  rw [generated,eq,limit,count]
  constructor
  · rintro ⟨before,g,after,split,mem,lt⟩
    obtain ⟨past,tail,h,pre,post⟩ := List.map_eq_append_iff.mp split
    cases tail with
    | nil => simp at post
    | cons x rest =>
      simp only [List.map_cons,List.cons.injEq] at post
      rw [← post.1,literal_group r quota count a cs idx built part resolver] at mem
      rw [← pre,literal_rank r quota count a cs idx built part resolver] at lt
      exact ⟨by omega,past,rest,by rw [mem.2]; exact h,lt⟩
  · rintro ⟨le,past,rest,split,lt⟩
    rw [split,List.map_append,List.map_cons]
    exact ⟨_,_,_,rfl,(literal_group r quota count a cs idx built part resolver _ _).mpr ⟨le,rfl⟩,
      by rw [literal_rank r quota count a cs idx built part resolver]; exact lt⟩

theorem literal_membership (r : Rule) (quota : Nat) (count : r.bound = .count quota)
    (a : Int) (cs : List Change) (idx : Int → Nat)
    (built : accepted true a cs) (part : ∀ x, partition cs x (idx x))
    (resolver : r.resolve = images a cs idx) (inc exc : List Int)
    (added : r.additions = inc.flatMap (images a cs idx))
    (removed : r.exclusions = exc.flatMap (images a cs idx)) (u : Int) :
    let x := u + offset u a cs
    u ∈ evaluate r ↔
      ((r.seed ≤ x ∧ ∃ past rest, Horizon.nominal r = past ++ x :: rest ∧
        localRank a cs r.seed past < quota) ∨ x ∈ inc) ∧ x ∉ exc := by
  rw [exact_set,denotes,literal_generated r quota count a cs idx built part resolver,
    added,removed,images_exact _ _ _ _ built part,images_exact _ _ _ _ built part]

/-- Ignore only the final range check. Cutoffs, quota and relevance
    still use the live collector state. -/
def unchecked (base : Rule) (a : Int) (cs : List Change) (idx : Int → Nat)
    (lo hi : Int) (cap : Nat) : Context :=
  { literalContext base a cs idx lo hi cap with
    observe := fun upper x => table .skip .both (-2^63) upper x a cs }

def checked (c : Context) : Context :=
  { c with observe := fun upper x => civilCheck (c.observe upper x) }

theorem clock_checked (base : Rule) (a : Int) (cs : List Change) (idx : Int → Nat)
    (part : ∀ x, partition cs x (idx x)) (lo hi : Int) (cap : Nat) :
    literalContext base a cs idx lo hi cap = checked (unchecked base a cs idx lo hi cap) := by
  have obs : (fun upper x => civilCheck (indexedObserve .skip .both (-2^63) upper x a cs (idx x))) =
      (fun upper x => civilCheck (table .skip .both (-2^63) upper x a cs)) := by
    funext upper x
    rw [indexed_table _ _ _ _ _ _ _ _ (part x)]
  simp only [literalContext,checked,unchecked,obs]

/-- A new range failure is the only possible change when adding
    representability checks to an otherwise identical traversal. -/
theorem checked_loop (c : Context) (ss : List Slot) (quota w : Nat) (kept : List Int)
    (noFault : loop (checked c) ss quota kept w ≠ .failure .outOfRange) :
    loop (checked c) ss quota kept w = loop c ss quota kept w := by
  induction ss generalizing quota kept w with
  | nil => rfl
  | cons s ss ih =>
    rw [loop.eq_def] at noFault
    rw [loop.eq_def, loop.eq_def c]
    have cut : cutoff (checked c) kept = cutoff c kept := rfl
    simp only [cut] at noFault ⊢
    have act (x : Int) : active (checked c) (cutoff c kept) x = active c (cutoff c kept) x := rfl
    simp only [act] at noFault ⊢
    split at noFault <;> rename_i h <;> simp only [h,↓reduceIte] at noFault ⊢
    cases w with
    | zero => rfl
    | succ w =>
      cases cand : s.candidate with
      | none =>
        simp only [cand] at noFault
        exact ih _ _ _ noFault
      | some x =>
        simp only [cand] at noFault
        dsimp only at noFault ⊢
        split at noFault <;> rename_i h <;> simp only [h,Bool.false_eq_true,↓reduceIte] at noFault ⊢
        have seed : (checked c).seed = c.seed := rfl
        simp only [seed] at noFault ⊢
        split at noFault <;> rename_i h <;> simp only [h,↓reduceIte] at noFault ⊢
        · exact ih _ _ _ noFault
        simp only [checked] at noFault ⊢
        generalize c.observe _ x = obs at noFault ⊢
        cases obs with
        | error e => rfl
        | ok pair =>
          obtain ⟨used,ys⟩ := pair
          rw [civilCheck] at noFault ⊢
          by_cases h : ys.all (fun t => decide (0 ≤ t ∧ t < 315537897600)) = true <;>
            simp only [h,↓reduceIte,Bool.false_eq_true] at noFault ⊢
          · exact ih _ _ _ noFault
          · contradiction

/-- Every finite COUNT expansion under literal resolution, including the
    civil endpoints. The error search retains the entire prior history.
    No representability assumption is made on the rule's UTC images. -/
theorem literal_boundary (s : Selectors) (base : Rule) (stride : Int) (pos : 0 < stride)
    (periods w quota : Nat) (count : base.bound = .count quota)
    (a : Int) (cs : List Change) (idx : Int → Nat)
    (built : accepted true a cs) (part : ∀ x, partition cs x (idx x))
    (resolver : base.resolve = images a cs idx)
    (lo hi : Int) (cap : Nat) (start : 0 ≤ lo) (positive : 0 < cap) :
    let c := literalContext base a cs idx lo hi cap
    let r := expand s base stride periods
    let ss := visits s base stride (List.range periods)
    let keep := Query.window lo hi
    let init := extras c hi r.additions
    let fault := FirstError.search c (r.additions.filter keep) ss quota [] 0
    preload c ss quota init [] w =
      if w < init.length + (trace c ss quota init).length then .budget
      else if fault.isSome then .failure .outOfRange
      else .done (((evaluate r).filter keep).take cap) := by
  rw [clock_checked base a cs idx part]
  intro c r ss keep init fault
  let raw := unchecked base a cs idx lo hi cap
  have correct (x : Int) : project .skip .both x a cs = .ok (base.resolve x) := by
    rw [resolver, ← lookup_project _ _ _ _ _ _ (part x),lookup_literal]
  obtain ⟨va,vc,sep,initial,offsets⟩ := accepted_bounds true a cs built
  have eq := counted_table s base stride pos periods (w-init.length) quota count
    raw rfl rfl rfl .skip .both a (-2^63) _ cs (show -2^63 ≤ lo by omega)
    va vc sep initial offsets (fun _ _ => rfl)
    (fun x _ => (scan_exact _ _ _ _ _ va vc sep).symm.trans (correct x))
  have initialEq : init = (materialize [] (r.additions.filter keep) r.exclusions).take cap := by
    unfold init
    rw [extras_exact]
    rfl
  have result (notBudget : preload c ss quota init [] w ≠ .budget)
      (notRange : preload c ss quota init [] w ≠ .failure .outOfRange) :
      preload c ss quota init [] w = .done (((evaluate r).filter keep).take cap) := by
    rw [preload_cost,List.nil_append] at notBudget notRange ⊢
    split at notBudget
    · contradiction
    rename_i funded
    rw [ite_eq_right funded] at notRange ⊢
    rw [checked_loop raw _ _ _ _ notRange] at notBudget ⊢
    have full : loop raw ss quota init (w-init.length) =
        (if w-init.length < (trace raw ss quota init).length then .budget
        else .done (((evaluate r).filter keep).take cap)) := by
      generalize w - init.length = u at eq ⊢
      rw [initialEq]
      exact eq
    rw [full] at notBudget ⊢
    split
    · rename_i short; rw [ite_eq_left short] at notBudget; contradiction
    · rfl
  split
  · exact (full_threshold _ _ _ _ _).mpr (by assumption)
  rename_i enough
  have funded := (not_congr (full_threshold c ss quota init w)).mpr enough
  cases h : fault with
  | none =>
    simp only [Option.isSome_none,Bool.false_eq_true,↓reduceIte]
    apply result funded
    intro bad
    obtain ⟨i,hit,_⟩ := (FirstError.query_failure c hi r.additions ss quota w _ positive).mp bad
    change fault = some (i,_) at hit
    rw [h] at hit
    contradiction
  | some p =>
    obtain ⟨i,e⟩ := p
    simp only [Option.isSome_some,↓reduceIte]
    have bad := FirstError.fault_budget c hi r.additions ss quota w i e positive h
    change preload c ss quota init [] w = (if w ≤ init.length+i then .budget else .failure e) at bad
    split at bad
    · contradiction
    by_cases isRange : e = .outOfRange
    · exact isRange ▸ bad
    have success := result funded (by rw [bad]; simp [isRange])
    rw [bad] at success
    contradiction

/-- The total reference is used only after ruling out observable errors.
    Rejected labels hidden by relevance consume no quota. -/
def totalGap : Resolution.Gap → Resolution.Gap
  | .reject => .skip
  | g => g

def totalFold : Resolution.Fold → Resolution.Fold
  | .reject => .skip
  | f => f

def policyImages (g : Resolution.Gap) (f : Resolution.Fold) (a : Int)
    (cs : List Change) (x : Int) :=
  match localScan g f x a cs with
  | .ok hits => hits
  | .error _ => []

theorem total_scan (g : Resolution.Gap) (f : Resolution.Fold) (a x : Int)
    (cs : List Change) :
    localScan (totalGap g) (totalFold f) x a cs = .ok (policyImages g f a cs x) := by
  unfold policyImages
  induction cs generalizing a with
  | nil => rfl
  | cons d ds ih =>
    simp only [localScan]
    split
    · exact ih _
    unfold Resolution.resolve
    split <;> split
    · rfl
    · cases f <;> rfl
    · cases g <;> rfl
    · rfl

theorem total_observation (g : Resolution.Gap) (f : Resolution.Fold)
    (lower upper x a : Int) (cs : List Change) (p : Bool × List Int)
    (ok : civilCheck (table g f lower upper x a cs) = .ok p) :
    table (totalGap g) (totalFold f) lower upper x a cs = .ok p := by
  have raw : table g f lower upper x a cs = .ok p := by
    cases h : table g f lower upper x a cs with
    | error e => rw [h,civilCheck] at ok; contradiction
    | ok q =>
      obtain ⟨used,ys⟩ := q
      rw [h,civilCheck] at ok
      split at ok <;> first | exact ok | contradiction
  clear ok
  induction cs generalizing a with
  | nil => exact raw
  | cons d ds ih =>
    rw [table] at raw ⊢
    split at raw <;> rename_i h <;> simp only [h,↓reduceIte]
    · exact ih _ raw
    unfold Relevance.observe Resolution.resolve at raw ⊢
    by_cases u : x-a < d.atUtc <;> by_cases v : x-d.offset < d.atUtc <;>
      simp only [u,v,↓reduceIte] at raw ⊢
    · exact raw
    · cases f <;> first | exact raw | skip
      by_cases see : Relevance.needed lower upper d.atUtc a d.offset x <;>
        simp [totalFold,see] at raw ⊢ <;> exact raw
    · cases g <;> first | exact raw | skip
      by_cases see : Relevance.needed lower upper d.atUtc a d.offset x <;>
        simp [totalGap,see] at raw ⊢ <;> exact raw
    · exact raw
    all_goals split at raw <;> simp_all [totalFold,totalGap]

/-- Changing the interpretation of errors cannot change a successful
    traversal if each successful observation is preserved exactly. -/
theorem success_transfer (c : Context)
    (obs : Int → Int → Except Resolution.Error (Bool × List Int))
    (agree : ∀ upper x p, c.observe upper x = .ok p → obs upper x = .ok p)
    (ss : List Slot) (quota w : Nat) (kept out : List Int)
    (done : loop c ss quota kept w = .done out) :
    loop {c with observe := obs} ss quota kept w = .done out := by
  let d := {c with observe := obs}
  change loop d ss quota kept w = _
  induction ss generalizing quota kept w with
  | nil => exact done
  | cons s ss ih =>
    rw [loop.eq_def] at done ⊢
    dsimp only at done ⊢
    have cut : cutoff d kept = cutoff c kept := rfl
    have act (x : Int) : active d (cutoff c kept) x = active c (cutoff c kept) x := rfl
    have seed : d.seed = c.seed := rfl
    simp only [cut,act,seed]
    split at done <;> rename_i h <;> try simp only [h,↓reduceIte]
    · exact done
    cases w with
    | zero => contradiction
    | succ w =>
      cases cand : s.candidate with
      | none =>
        simp only [cand] at done
        exact ih _ _ _ done
      | some x =>
        simp only [cand] at done
        dsimp only at done ⊢
        split at done <;> rename_i h <;> simp only [h,↓reduceIte]
        · exact done
        split at done <;> rename_i h <;> simp only [h,↓reduceIte]
        · exact ih _ _ _ done
        cases hit : c.observe (cutoff c kept) x with
        | error e => rw [hit] at done; contradiction
        | ok p =>
          obtain ⟨used,hits⟩ := p
          rw [hit] at done
          have same : d.observe (cutoff c kept) x = .ok (used,hits) := agree _ _ _ hit
          rw [same]
          exact ih _ _ _ done

def policyContext (g : Resolution.Gap) (f : Resolution.Fold) (base : Rule) (a : Int)
    (cs : List Change) (idx : Int → Nat) (lo hi : Int) (cap : Nat) :=
  { literalContext base a cs idx lo hi cap with
    observe := fun upper x => civilCheck (indexedObserve g f (-2^63) upper x a cs (idx x)) }

/-- All gap and fold policies, including rejection. The reference
    materialization is consulted only when no live observation fails. -/
theorem policy_counted (s : Selectors) (base : Rule) (stride : Int) (pos : 0 < stride)
    (periods w quota : Nat) (count : base.bound = .count quota)
    (g : Resolution.Gap) (f : Resolution.Fold)
    (a : Int) (cs : List Change) (idx : Int → Nat)
    (built : accepted true a cs) (part : ∀ x, partition cs x (idx x))
    (resolver : base.resolve = policyImages g f a cs)
    (lo hi : Int) (cap : Nat) (start : 0 ≤ lo) (positive : 0 < cap) :
    let c := policyContext g f base a cs idx lo hi cap
    let r := expand s base stride periods
    let ss := visits s base stride (List.range periods)
    let keep := Query.window lo hi
    let init := extras c hi r.additions
    let fault := FirstError.search c (r.additions.filter keep) ss quota [] 0
    preload c ss quota init [] w =
      if w < init.length + (trace c ss quota init).length then .budget
      else match fault with
        | some (_,e) => .failure e
        | none => .done (((evaluate r).filter keep).take cap) := by
  intro c r ss keep init fault
  split
  · exact (full_threshold _ _ _ _ _).mpr (by assumption)
  rename_i enough
  have funded := (not_congr (full_threshold c ss quota init w)).mpr enough
  cases h : fault with
  | some p =>
    obtain ⟨i,e⟩ := p
    have bad := FirstError.fault_budget c hi r.additions ss quota w i e positive h
    change preload c ss quota init [] w = (if w ≤ init.length+i then .budget else .failure e) at bad
    split at bad
    · contradiction
    exact bad
  | none =>
    cases answer : preload c ss quota init [] w with
    | budget => contradiction
    | failure e =>
      obtain ⟨i,hit,_⟩ := (FirstError.query_failure c hi r.additions ss quota w e positive).mp answer
      change fault = some (i,e) at hit
      rw [h] at hit
      contradiction
    | done out =>
      rw [preload_cost,List.nil_append] at answer
      split at answer
      · contradiction
      let obs := fun upper x => table (totalGap g) (totalFold f) (-2^63) upper x a cs
      let raw := {c with observe := obs}
      have agree (upper x : Int) (p : Bool × List Int) (ok : c.observe upper x = .ok p) :
          obs upper x = .ok p := by
        apply total_observation g f _ _ _ _ _ _
        change civilCheck (indexedObserve g f (-2^63) upper x a cs (idx x)) = .ok p at ok
        rw [indexed_table _ _ _ _ _ _ _ _ (part x)] at ok
        exact ok
      have same := success_transfer c obs agree ss quota (w-init.length) init out answer
      have full := constructed_table s base stride pos periods (w-init.length) quota count
        raw rfl rfl rfl (totalGap g) (totalFold f) a (-2^63) cs (show -2^63 ≤ lo by omega)
        built rfl (fun _ _ => rfl) (fun x _ => by rw [resolver]; exact total_scan _ _ _ _ _)
      have initialEq : init = (materialize [] (r.additions.filter keep) r.exclusions).take cap := by
        unfold init
        rw [extras_exact]
        rfl
      have ref : loop raw ss quota init (w-init.length) =
          (if w-init.length < (trace raw ss quota init).length then .budget
          else .done (((evaluate r).filter keep).take cap)) := by
        generalize w - init.length = u at full ⊢
        rw [initialEq]
        exact full
      rw [← same,ref]
      split
      · rename_i short
        rw [ite_eq_left short] at ref
        exact False.elim (by have := same.symm.trans ref; contradiction)
      · rfl

/-- The strict-next oracle for the floating SECONDLY checks. The last
    candidate is at the inclusive lower bound, inside one transition.
    A later explicit date has already been selected for preloading. -/
def civilOracle (fold included : Bool) (mode w : Nat) (t width x : Int) : Outcome :=
  if w < 1 + (if included then 1 else 0) then .budget
  else if included && mode == 4 then .failure (if fold then .repeated else .missing)
  else if included && (mode == 2 || (mode == 3 && (fold || x == t))) then .done [x]
  else .done [t+width]

def civilMode : Nat → Resolution.Gap × Resolution.Fold
  | 0 => (.skip,.skip)
  | 1 => (.backward,.earlier)
  | 2 => (.forward,.later)
  | 3 => (.boundary,.both)
  | _ => (.reject,.reject)

theorem civil_insert (x y : Int) (lt : x < y) : Collector.insert 1 [] [y] x = [x] := by
  have eq : materialize [x] [y] [] = [x,y] := by
    have a := materialize_strict [x] [y] []
    have b : [x,y].Pairwise (· < ·) := by simp [lt]
    apply List.Perm.eq_of_pairwise (fun _ _ _ _ _ _ => by omega) a b
    apply (List.perm_ext_iff_of_nodup (a.imp (fun l => Int.ne_of_lt l))
      (b.imp (fun l => Int.ne_of_lt l))).mpr
    simp [materialize_exact]
  rw [Collector.insert,eq]
  rfl

theorem civil_tail (c : Context) (ss : List Slot) (n w : Nat) (kept : List Int)
    (past : ∀ s ∈ ss, c.civilStop ≤ s.guardTick) :
    loop c ss n kept w = .done kept := by
  cases ss with
  | nil => rfl
  | cons s ss =>
    have late := past s (by simp)
    simp [loop,active,Int.not_lt.mpr late]

theorem civil_oracle (fold included : Bool) (mode w : Nat) (seed t width x : Int)
    (tail : List Slot) (later : ∀ s ∈ tail, x < s.guardTick)
    (valid : mode ≤ 4) (start : width ≤ seed) (prior : seed < t)
    (inside : t ≤ x) (before : x < t+width) (high : t+width < 315537897600) :
    let p := civilMode mode
    let a := if fold then width else 0
    let b := if fold then 0 else width
    let c : Context := ⟨seed,if included then x+1 else x,width,x,315537897600,1,[],
      fun hi l => civilCheck (Relevance.observe p.1 p.2 x hi t a b l)⟩
    preload c (⟨x,some x⟩ :: tail) 9223372036854775807 [t+width] [] w =
      civilOracle fold included mode w t width x := by
  intro p a b c
  have stop (d : Context) (n w : Nat) (kept : List Int) (h : d.civilStop = x+1) :
      loop d tail n kept w = .done kept := by
    apply civil_tail
    intro s hs
    have := later s hs
    omega
  have pos : 0 < width := by omega
  have lo : 0 ≤ x-width := by omega
  have lt : x-width < t := by omega
  have cap : min 315537897600 (t+width) = t+width := by omega
  have keep := civil_insert x (t+width) before
  cases w with
  | zero => simp [preload,civilOracle]
  | succ w =>
    cases included with
    | false => simp [preload,loop,active,c,civilOracle]
    | true =>
      cases w with
      | zero => simp [preload,loop,active,cutoff,c,cap,civilOracle,show x-width < t+width by omega]; omega
      | succ w =>
        have options : mode = 0 ∨ mode = 1 ∨ mode = 2 ∨ mode = 3 ∨ mode = 4 := by omega
        have left : ¬ x < t := by omega
        have below : ¬ x < seed := by omega
        have reject : ¬ x ≤ x-width := by omega
        have ok : x-width < t+width := by omega
        have hx : x < 315537897600 := by omega
        have hx' : x-width < 315537897600 := by omega
        have ht : t < 315537897600 := by omega
        have cast : 0 ≤ t := by omega
        have cast' : 0 ≤ x := by omega
        cases fold <;> rcases options with rfl | rfl | rfl | rfl | rfl <;>
          simp [preload,loop,stop,active,cutoff,c,cap,civilOracle,a,b,p,civilMode,
            Relevance.observe,Relevance.needed,Relevance.envelope,Resolution.resolve,
            civilCheck,insertBatch,Query.window,left,below,reject,ok,lt,hx,hx',ht,cast,cast',keep,
            show width ≤ x by omega,show ¬ x+1 ≤ x by omega,show ¬ w+1+1 < 2 by omega]
        by_cases h : x = t
        · subst t; simp [Query.window,hx,keep]
        · simp [Query.window,h,show ¬ x ≤ t by omega]
end Occura.BudgetQuery
