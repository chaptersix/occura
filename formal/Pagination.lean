import Filtered

namespace Occura.Pagination
open Denotation Candidates Debit BudgetQuery Work

structure Request where
  size : Nat
  work : Nat

abbrev Fetch := Int → Request → Outcome

/-- A budget error consumes a request but preserves the lower bound.
    None denotes an unfinished sequence. A terminal page ignores unused requests. -/
def run (fetch : Fetch) (lo : Int) : List Request → Option (List Int)
  | [] => none
  | q :: qs =>
    match fetch lo q with
    | .failure _ => none
    | .budget => run fetch lo qs
    | .done hits =>
      let p := Query.finish q.size hits
      match p.2 with
      | none => some p.1
      | some cursor => (run fetch (cursor+1) qs).map (p.1 ++ ·)

/-- Independent completion criterion. Only funded requests contribute
    capacity, and even an empty window needs one funded request. -/
def covers (cost : Int → Nat → Nat) (lo : Int) (xs : List Int) : List Request → Prop
  | [] => False
  | q :: qs =>
    if q.work < cost lo q.size then covers cost lo xs qs
    else if xs.length ≤ q.size then True
    else covers cost ((xs.take q.size).getLast?.getD lo + 1) (xs.drop q.size) qs

def contract (fetch : Fetch) (cost : Int → Nat → Nat) (r : Rule) (hi : Int) :=
  ∀ lo q, fetch lo q = if q.work < cost lo q.size then .budget
    else .done (Query.collect r (Query.window lo hi) (q.size+1))

theorem reconstruction (fetch : Fetch) (cost : Int → Nat → Nat) (r : Rule) (hi lo : Int)
    (calls : List Request) (valid : ∀ q ∈ calls, 0 < q.size)
    (spec : contract fetch cost r hi) (ys : List Int) :
    let xs := (evaluate r).filter (Query.window lo hi)
    run fetch lo calls = some ys ↔ covers cost lo xs calls ∧ ys = xs := by
  induction calls generalizing lo ys with
  | nil => simp [run,covers]
  | cons q qs ih =>
    intro xs
    have pos := valid q (by simp)
    have tail : ∀ p ∈ qs, 0 < p.size := fun p h => valid p (by simp [h])
    rw [run,spec,covers]
    by_cases short : q.work < cost lo q.size
    · rw [ite_eq_left short,ite_eq_left short]
      exact ih lo tail ys
    rw [ite_eq_right short,ite_eq_right short]
    simp only [Query.finish_exact,Query.page]
    change (match (Page.page q.size xs).2 with
      | none => some (Page.page q.size xs).1
      | some c => (run fetch (c+1) qs).map ((Page.page q.size xs).1 ++ ·)) = some ys ↔ _
    by_cases last : xs.length ≤ q.size
    · simp [Page.page,last,Nat.not_lt.mpr last,List.take_of_length_le last,eq_comm]
    have long := Nat.lt_of_not_ge last
    obtain ⟨c, hc⟩ : ∃ c, (xs.take q.size).getLast? = some c := by
      cases h : (xs.take q.size).getLast? with
      | none =>
        rw [List.getLast?_eq_none_iff] at h
        have := congrArg List.length h
        simp only [List.length_take,List.length_nil] at this
        omega
      | some c => exact ⟨c,rfl⟩
    have more : (Query.query r lo hi q.size).2 = some c := by
      rw [Query.page]
      change (Page.page q.size xs).2 = _
      simp [Page.page,long,hc]
    have suffix : (evaluate r).filter (Query.window (c+1) hi) = xs.drop q.size :=
      (Query.resume r lo hi c q.size more).1
    simp only [Page.page,long,ite_true,hc,last,ite_false,Option.getD_some,Option.map_eq_some_iff]
    constructor
    · rintro ⟨zs,done,rfl⟩
      have h := (ih (c+1) tail zs).mp done
      rw [suffix] at h
      exact ⟨h.1,by rw [h.2,List.take_append_drop]⟩
    · rintro ⟨paid,rfl⟩
      refine ⟨xs.drop q.size,?_,List.take_append_drop _ _⟩
      apply (ih (c+1) tail _).mpr
      rw [suffix]
      exact ⟨paid,rfl⟩

noncomputable def counted (s : Selectors) (base : Rule) (stride : Int)
    (count periods : Nat) (hi : Int) : Fetch := fun lo q =>
  if hi ≤ lo then .done [] else
  let c := Filtered.utc base lo hi (q.size+1)
  let ss := visits s base stride (List.range periods)
  preload c ss count (extras c hi base.additions) [] q.work

noncomputable def required (s : Selectors) (base : Rule) (stride : Int)
    (count periods : Nat) (hi lo : Int) (size : Nat) :=
  if hi ≤ lo then 0 else
  let c := Filtered.utc base lo hi (size+1)
  let ss := visits s base stride (List.range periods)
  let init := extras c hi base.additions
  init.length + (trace c ss count init).length

theorem counted_utc (s : Selectors) (base : Rule) (stride : Int) (pos : 0 < stride)
    (count periods : Nat) (hi lo : Int) (quota : base.bound = .count count)
    (identity : ∀ x, base.resolve x = [x]) (calls : List Request)
    (valid : ∀ q ∈ calls, 0 < q.size) (ys : List Int) :
    let xs := (evaluate (expand s base stride periods)).filter (Query.window lo hi)
    run (counted s base stride count periods hi) lo calls = some ys ↔
      covers (required s base stride count periods hi) lo xs calls ∧ ys = xs := by
  apply reconstruction _ _ _ _ _ _ valid
  intro lower q
  by_cases empty : hi ≤ lower
  · have noHits : Query.window lower hi = fun _ => false := by
      funext t
      simp [Query.window]
      omega
    simp [counted,required,empty,Query.bounded,noHits]
  unfold counted required
  rw [ite_eq_right empty,ite_eq_right empty]
  exact Filtered.utc_counted s base stride pos count periods q.work (q.size+1)
    lower hi quota identity

/-- If every request can pay for every possible cursor, just the total
    capacity matters. A finite list of requests always terminates. -/
theorem funded (cost : Int → Nat → Nat) (lo : Int) (xs : List Int)
    (calls : List Request) (paid : ∀ q ∈ calls, ∀ lower, cost lower q.size ≤ q.work) :
    covers cost lo xs calls ↔ calls ≠ [] ∧ xs.length ≤ (calls.map Request.size).sum := by
  induction calls generalizing lo xs with
  | nil => simp [covers]
  | cons q qs ih =>
    have tail : ∀ p ∈ qs, ∀ lower, cost lower p.size ≤ p.work :=
      fun p h => paid p (by simp [h])
    rw [covers,ite_eq_right (Nat.not_lt.mpr (paid q (by simp) lo))]
    simp only [List.map_cons,List.sum_cons,ne_eq,List.cons_ne_nil,not_false_eq_true,true_and]
    split
    · simp; omega
    · rw [ih _ _ tail,List.length_drop]
      cases qs <;> simp <;> omega

/-- Already-resolved DTSTART and RDATE values are all explicit inclusions
    when there is no rule. Duplicates and exclusions precede charging. -/
def explicitRule (inc exc : List Int) : Rule :=
  ⟨0,[],[],.unbounded,fun x => [x],inc,exc⟩

def retained (inc exc : List Int) (hi lo : Int) (size : Nat) :=
  ((materialize [] inc exc).filter (Query.window lo hi)).take (size+1)

def explicitFetch (inc exc : List Int) (hi : Int) : Fetch := fun lo q =>
  let hits := retained inc exc hi lo q.size
  if q.work < hits.length then .budget else .done hits

theorem explicit_pages (inc exc : List Int) (hi lo : Int) (calls : List Request)
    (valid : ∀ q ∈ calls, 0 < q.size) (ys : List Int) :
    let xs := (materialize [] inc exc).filter (Query.window lo hi)
    run (explicitFetch inc exc hi) lo calls = some ys ↔
      covers (fun lower n => (retained inc exc hi lower n).length) lo xs calls ∧ ys = xs := by
  have eq : evaluate (explicitRule inc exc) = materialize [] inc exc := by
    simp [evaluate,explicitRule,groups,Series.scan]
  intro xs
  unfold xs
  rw [← eq]
  apply reconstruction _ _ _ _ _ _ valid
  intro lower q
  rw [Query.bounded,eq]
  rfl

/-- Four calls matching the Rust compile-and-retry check, including a
    short first attempt at each lower bound. -/
theorem explicit_retry (a b : Int) (lt : a < b) (size : Nat) (pos : 0 < size)
    (exc : List Int) (keepA : a ∉ exc) (keepB : b ∉ exc) :
    run (explicitFetch [a,b] exc (b+1)) a [⟨size,1⟩,⟨1,2⟩,⟨1,0⟩,⟨size,1⟩] =
      some [a,b] := by
  have sorted : materialize [] [a,b] exc = [a,b] := by
    have x := materialize_strict [] [a,b] exc
    have y : [a,b].Pairwise (· < ·) := by simp [lt]
    apply List.Perm.eq_of_pairwise (fun _ _ _ _ _ _ => by omega) x y
    apply (List.perm_ext_iff_of_nodup (x.imp (fun h => Int.ne_of_lt h))
      (y.imp (fun h => Int.ne_of_lt h))).mpr
    simp [materialize_exact]; grind
  have keep : [a,b].filter (Query.window a (b+1)) = [a,b] := by
    simp [Query.window,show b < b+1 by omega,show a < b+1 by omega,show a ≤ b by omega]
  have rest : [a,b].filter (Query.window (a+1) (b+1)) = [b] := by
    simp [Query.window,show b < b+1 by omega,show ¬ a+1 ≤ a by omega,show a+1 ≤ b by omega]
  cases size with
  | zero => omega
  | succ k =>
    simp [run,explicitFetch,retained,sorted,keep,rest,Query.finish]

/-- The plain UTC fast path seeks again after each returned cursor.
    Generated dates use the rule stop. Explicit dates use the query end. -/
structure Traversal where
  context : Context
  stream : List Slot
  remaining : Nat
  initial : List Int

def Traversal.cost (t : Traversal) :=
  t.initial.length + (trace t.context t.stream t.remaining t.initial).length

def Traversal.fetch (t : Traversal) (w : Nat) :=
  preload t.context t.stream t.remaining t.initial [] w

open Ranked Optimization

noncomputable def gridRule (f : Frequency) (wk step : Int) (base : Rule) :=
  expand (simple f wk) base step (horizon base.seed (width f * step) + 1)

noncomputable def grid (f : Frequency) (wk step : Int) (base : Rule)
    (hi lo : Int) (size : Nat) : Traversal :=
  let stop := match base.bound with
    | .utc last => min hi (last+1)
    | _ => hi
  let c := Filtered.utc base lo stop (size+1)
  let stride := width f * step
  let n := horizon base.seed stride
  let start := fun i => max 0 (bounds (simple f wk) base.seed step i).1
  let k := (firstIndex base.seed lo stride).toNat
  let ss := if lo < stop then
    Ranked.slots start base.seed stride ((List.range n).drop k) ++ terminal start n else []
  ⟨c,ss,machineQuota base - k,extras c hi base.additions⟩

theorem grid_contract (f : Frequency) (wk step hi : Int) (base : Rule)
    (fixed : 0 < width f) (pos : 0 < step) (positions : base.positions = [])
    (identity : ∀ x, base.resolve x = [x]) (low : 0 ≤ base.seed)
    (high : base.seed < 315537897600) (endOk : hi ≤ (315537897600 : Int))
    (kind : ∀ last, base.bound ≠ .civil last) :
    contract (fun lo q => (grid f wk step base hi lo q.size).fetch q.work)
      (fun lo size => (grid f wk step base hi lo size).cost)
      (gridRule f wk step base) hi := by
  intro lo q
  rw [Query.bounded]
  by_cases empty : hi ≤ lo
  · have noHits : Query.window lo hi = fun _ => false := by
      funext t
      simp [Query.window]; omega
    have gone (xs : List Int) : xs.filter (fun _ => false) = [] := by
      induction xs <;> simp_all
    have clipped (last : Int) : ¬ lo < min hi (last+1) := by omega
    cases h : base.bound <;>
      simp [Traversal.fetch,Traversal.cost,grid,h,extras,Filtered.utc,noHits,gone,clipped,
        show ¬ lo < hi by omega,preload,loop,trace]
  have lower : lo ≤ 315537897600 := by omega
  cases h : base.bound with
  | civil last => exact False.elim (kind last h)
  | utc last =>
    let c := Filtered.utc base lo (min hi (last+1)) (q.size+1)
    have eq := ranked_until f wk step last hi base q.work fixed pos positions h identity low c
      rfl rfl rfl rfl rfl lower (fun _ _ _ => rfl)
    unfold Traversal.fetch Traversal.cost grid
    rw [h]
    exact eq
  | unbounded =>
    let c := Filtered.utc base lo hi (q.size+1)
    have eq := ranked_unbounded f wk step hi base q.work fixed pos positions h identity low c
      rfl rfl rfl rfl rfl lower (fun _ _ _ => rfl)
    unfold Traversal.fetch Traversal.cost grid
    rw [h]
    exact eq
  | count count =>
    let c := Filtered.utc base lo hi (q.size+1)
    have eq := (expanded_query f wk step base count q.work fixed pos positions h identity
      low high c rfl rfl rfl rfl lower (fun _ _ => rfl)).2.2.2
    simp only [Traversal.fetch,Traversal.cost,grid,h,machineQuota,ite_eq_left (Int.lt_of_not_ge empty)]
    exact eq

/-- Across retries and cursor changes the rank and remaining quota are
    recomputed at each lower bound. Only funded pages advance the cursor. -/
theorem grid_pages (f : Frequency) (wk step hi lo : Int) (base : Rule)
    (fixed : 0 < width f) (pos : 0 < step) (positions : base.positions = [])
    (identity : ∀ x, base.resolve x = [x]) (low : 0 ≤ base.seed)
    (high : base.seed < 315537897600) (endOk : hi ≤ 315537897600)
    (kind : ∀ last, base.bound ≠ .civil last)
    (calls : List Request) (valid : ∀ q ∈ calls, 0 < q.size) (ys : List Int) :
    let xs := (evaluate (gridRule f wk step base)).filter (Query.window lo hi)
    run (fun lower q => (grid f wk step base hi lower q.size).fetch q.work) lo calls = some ys ↔
      covers (fun lower size => (grid f wk step base hi lower size).cost) lo xs calls ∧ ys = xs :=
  reconstruction _ _ _ _ _ _ valid
    (grid_contract f wk step hi base fixed pos positions identity low high endOk kind) ys

def suffixRule (seed last add : Int) : Rule :=
  ⟨seed,[],[],.utc last,fun x => [x],[add],[]⟩

theorem suffix_result (seed last add hi : Int) (size work : Nat) (resume : Bool)
    (low : 0 ≤ seed) (prior : seed ≤ last) (later : last < add)
    (inside : add < hi) (high : hi < 315537897600) (positive : 0 < size) :
    let lo := if resume then last+1 else last
    let t := grid .secondly 0 1 (suffixRule seed last add) hi lo size
    t.fetch work = if work < (if resume then 1 else 2) then .budget
      else .done (if resume then [add] else [last,add]) := by
  intro lo t
  let c := t.context
  have init : t.initial = [add] := by
    change extras c hi [add] = _
    have after : lo ≤ add := by unfold lo; split <;> omega
    have lower : c.lo = lo := rfl
    have exc : c.excluded = [] := rfl
    simp [extras,lower,exc,materialize,distinct,Query.window,after,inside]
    rw [show c.cap = size+1 from rfl,List.take_of_length_le (by simp)]
  change preload c t.stream t.remaining t.initial [] work = _
  rw [init]
  cases resume with
  | true =>
    have none : t.stream = [] := by
      simp [t,grid,suffixRule,lo,show min hi (last+1) = last+1 by omega]
    rw [none]
    cases work <;> simp [preload,loop]
  | false =>
    let n := horizon seed 1
    let k := (firstIndex seed last 1).toNat
    let start := fun i => max 0 (bounds (simple .secondly 0) seed 1 i).1
    have hit : seed + k = last := by simp [k,firstIndex]; omega
    have liveK : k < n := (live _ _ (by decide : (0:Int) < 1) _).mpr (by simp [tick,hit]; omega)
    have starts (i : Nat) : start i = seed + i := by
      unfold start bounds
      cases Civil.civil (seed/86400) with
      | mk y date =>
        obtain ⟨m,d⟩ := date
        simp [simple]
        omega
    have indices : (List.range n).drop k = k :: List.range' (k+1) (n-k-1) := by
      rw [List.range_eq_range',List.drop_range']
      simp only [Nat.mul_one,Nat.zero_add]
      rw [show n-k = (n-k-1)+1 by omega,List.range'_succ]
      simp
    have shape : ∃ tail, t.stream = ⟨last,some last⟩ :: tail ∧
        ∀ v ∈ tail, last < v.guardTick := by
      change ∃ tail, (if last < min hi (last+1) then
        Ranked.slots start seed 1 ((List.range n).drop k) ++ terminal start n else []) =
          ⟨last,some last⟩ :: tail ∧ _
      rw [ite_eq_left (by omega),indices]
      simp only [Ranked.slots,List.map_cons,starts,hit,tick,Int.mul_one,List.cons_append]
      refine ⟨_,rfl,?_⟩
      intro v hv
      rcases List.mem_append.mp hv with hv | hv
      · obtain ⟨i,hi,rfl⟩ := List.mem_map.mp hv
        obtain ⟨j,_,rfl⟩ := List.mem_range'.mp hi
        simp only
        omega
      · unfold terminal at hv
        split at hv
        · obtain rfl := List.mem_singleton.mp hv
          simp only [starts]
          omega
        contradiction
    obtain ⟨tail,streamEq,late⟩ := shape
    have stop : c.stop = last+1 := by change min hi (last+1) = _; omega
    have halt (kept : List Int) (quota w : Nat) : loop c tail quota kept w = .done kept := by
      cases tail with
      | nil => rfl
      | cons v vs =>
        have past := late v (by simp)
        have offset : c.maxOffset = 0 := rfl
        have ended : cutoff c kept ≤ last+1 := by unfold cutoff; rw [stop]; split <;> omega
        simp [loop,active,offset,show ¬ v.guardTick < cutoff c kept by omega]
    have paid : t.remaining ≠ 0 := by
      change 9223372036854775807 - k ≠ 0
      omega
    have sorted : materialize [last] [add] [] = [last,add] := by
      have x := materialize_strict [last] [add] []
      have y : [last,add].Pairwise (· < ·) := by simp [later]
      apply List.Perm.eq_of_pairwise (fun _ _ _ _ _ _ => by omega) x y
      apply (List.perm_ext_iff_of_nodup (x.imp (fun h => Int.ne_of_lt h))
        (y.imp (fun h => Int.ne_of_lt h))).mpr
      simp [materialize_exact]
    rw [streamEq]
    change preload c _ _ _ _ work = _
    have ctx : c = Filtered.utc (suffixRule seed last add) last (last+1) (size+1) := by
      unfold c t grid
      simp [lo,suffixRule,show min hi (last+1) = last+1 by omega,Filtered.utc]
    rw [ctx] at halt ⊢
    cases size with
    | zero => omega
    | succ s =>
      match work with
      | 0 | 1 | _+2 =>
        simp [preload,loop,paid,cutoff,active,Filtered.utc,suffixRule,
          show last < 315537897600 by omega,show last < last+1 by omega,Int.not_lt.mpr prior,
          insertBatch,Query.window,Collector.insert,sorted] <;> (rw [ite_eq_right (by omega)]; exact halt _ _ _)

/-- Successful output and cursor for the symbolic Rust boundary case.
    The last generated tick is inclusive and the later addition survives. -/
theorem suffix_page (seed last add hi : Int) (size work : Nat) (resume : Bool)
    (low : 0 ≤ seed) (prior : seed ≤ last) (later : last < add)
    (inside : add < hi) (high : hi < 315537897600) (positive : 0 < size) :
    let lo := if resume then last+1 else last
    let t := grid .secondly 0 1 (suffixRule seed last add) hi lo size
    (t.fetch work = .budget ↔ work < (if resume then 1 else 2)) ∧
    (∀ hits, t.fetch work = .done hits →
      Query.finish size hits =
        (if resume then [add] else if size = 1 then [last] else [last,add],
         if !resume && size == 1 then some last else none)) := by
  intro lo t
  have answer : t.fetch work = _ :=
    suffix_result seed last add hi size work resume low prior later inside high positive
  rw [answer]
  by_cases funded : work < (if resume then 1 else 2)
  · rw [ite_eq_left funded]; simp [funded]
  rw [ite_eq_right funded]
  refine ⟨iff_of_false (by simp) funded,?_⟩
  intro hits eq
  cases eq
  cases resume <;> by_cases one : size = 1
  all_goals first
    | subst size; rfl
    | simp [Query.finish,one,show ¬ size < 2 by omega,show ¬ size < 1 by omega]

end Occura.Pagination
