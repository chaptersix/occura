import Pagination

namespace Occura.ZonedPages
open Candidates Denotation Debit BudgetQuery Work ZoneTable Pagination

structure Zone where
  gap : Resolution.Gap
  fold : Resolution.Fold
  initial : Int
  changes : List Change
  index : Int → Nat

structure Plan where
  selectors : Selectors
  base : Rule
  stride : Int
  periods : Nat
  zone : Zone

def Valid (p : Plan) : Prop :=
  0 ≤ p.base.seed ∧ p.base.seed < 315537897600 ∧ 0 < p.stride ∧
  accepted true p.zone.initial p.zone.changes ∧
  (∀ x, partition p.zone.changes x (p.zone.index x)) ∧
  p.base.resolve = policyImages p.zone.gap p.zone.fold p.zone.initial p.zone.changes

noncomputable def rule (p : Plan) :=
  expand p.selectors p.base p.stride p.periods

/-- COUNT replays the prefix. Other bounds seek using the zone minimum.
    Explicit dates have already been resolved by compilation. -/
noncomputable def traversal (p : Plan) (lo hi : Int) (size : Nat) : Traversal :=
  let z := p.zone
  let cap := size+1
  let c := policyContext z.gap z.fold p.base z.initial z.changes z.index lo hi cap
  let seek := Seek.index p.selectors p.base.seed p.stride (lo + (extrema z.initial z.initial z.changes).1)
  let all := List.range p.periods
  let suffix := all.drop seek
  let observe := fun upper x => civilCheck
    (indexedObserve z.gap z.fold lo upper x z.initial z.changes (z.index x))
  let make := fun (ctx : Context) ss n =>
    Traversal.mk ctx ss n (extras ctx hi p.base.additions)
  match p.base.bound with
  | .count n => make c (visits p.selectors p.base p.stride all) n
  | .utc last =>
    let ctx := Seek.utcContext p.base z.gap z.fold z.initial z.changes z.index lo hi last cap
    make ctx (if lo < ctx.stop then visits p.selectors p.base p.stride suffix else []) (machineQuota (rule p))
  | .civil last => make { c with civilStop := last+1, observe } (visits p.selectors p.base p.stride suffix) (machineQuota (rule p))
  | .unbounded => make { c with observe } (if lo < hi then visits p.selectors p.base p.stride suffix else []) (machineQuota (rule p))

noncomputable def fetch (p : Plan) (hi : Int) : Fetch := fun lo q =>
  if hi ≤ lo then .done [] else (traversal p lo hi q.size).fetch q.work

inductive Gate where
  | short
  | fault (e : Resolution.Error)
  | ready

noncomputable def gate (p : Plan) (hi lo : Int) (q : Request) : Gate :=
  if hi ≤ lo then .ready else
  let t := traversal p lo hi q.size
  if q.work < t.cost then .short else
  match FirstError.search t.context (p.base.additions.filter (Query.window lo hi))
      t.stream t.remaining [] 0 with
  | some (_,e) => .fault e
  | none => .ready

theorem one (p : Plan) (valid : Valid p) (hi lo : Int) (lower : 0 ≤ lo) (q : Request) :
    fetch p hi lo q =
      match gate p hi lo q with
      | .short => .budget
      | .fault e => .failure e
      | .ready => .done (Query.collect (rule p) (Query.window lo hi) (q.size+1)) := by
  obtain ⟨low,high,pos,built,part,resolver⟩ := valid
  rw [Query.bounded]
  by_cases empty : hi ≤ lo
  · have noHits : Query.window lo hi = fun _ => false := by
      funext t
      simp [Query.window]; omega
    simp [fetch,gate,empty,noHits]
  unfold fetch gate
  rw [ite_eq_right empty,ite_eq_right empty]
  dsimp only
  let z := p.zone
  let cap := q.size+1
  have positive : 0 < cap := by unfold cap; omega
  have outcome : (traversal p lo hi q.size).fetch q.work =
      if q.work < (traversal p lo hi q.size).cost then .budget else
      match FirstError.search (traversal p lo hi q.size).context
        (p.base.additions.filter (Query.window lo hi)) (traversal p lo hi q.size).stream
        (traversal p lo hi q.size).remaining [] 0 with
      | some (_,e) => .failure e
      | none => .done (((evaluate (rule p)).filter (Query.window lo hi)).take cap) := by
    unfold traversal
    cases h : p.base.bound with
    | count n =>
      exact policy_counted p.selectors p.base p.stride pos p.periods q.work n h
        z.gap z.fold z.initial z.changes z.index built part resolver lo hi cap lower positive
    | utc last =>
      exact Seek.utc_policy p.selectors p.base p.stride last p.periods q.work low high pos h
        z.gap z.fold z.initial z.changes z.index built part resolver lo hi cap positive
    | civil last =>
      exact Seek.civil_policy p.selectors p.base p.stride last p.periods q.work low high pos h
        z.gap z.fold z.initial z.changes z.index built part resolver lo hi cap positive
    | unbounded =>
      exact Seek.unbounded_policy p.selectors p.base p.stride p.periods q.work low high pos h
        z.gap z.fold z.initial z.changes z.index built part resolver lo hi cap positive
  by_cases short : q.work < (traversal p lo hi q.size).cost
  · rw [ite_eq_left short] at outcome ⊢
    exact outcome
  rw [ite_eq_right short] at outcome ⊢
  rw [outcome]
  cases FirstError.search (traversal p lo hi q.size).context
    (p.base.additions.filter (Query.window lo hi)) (traversal p lo hi q.size).stream
    (traversal p lo hi q.size).remaining [] 0 <;> rfl

/-- A client can retry a short budget with a different size. An observed
    resolution failure ends the sequence. Previously returned pages remain
    visible in either case. -/
inductive Event where
  | short
  | fault (e : Resolution.Error)
  | page (items : List Int) (cursor : Option Int)

def client (get : Fetch) (lo : Int) : List Request → List Event
  | [] => []
  | q :: rest =>
    match get lo q with
    | .budget => .short :: client get lo rest
    | .failure e => [.fault e]
    | .done hits =>
      let (items,cursor) := Query.finish q.size hits
      .page items cursor :: match cursor with
        | none => []
        | some x => client get (x+1) rest

/-- Reference pages come from the complete, ordered denotation. Only
    the work threshold and first live error depend on the traversal. -/
noncomputable def reference (p : Plan) (hi lo : Int) (xs : List Int) :
    List Request → List Event
  | [] => []
  | q :: rest =>
    match gate p hi lo q with
    | .short => .short :: reference p hi lo xs rest
    | .fault e => [.fault e]
    | .ready =>
      let (items,cursor) := Page.page q.size xs
      .page items cursor :: match cursor with
        | none => []
        | some x => reference p hi (x+1) (xs.drop q.size) rest

theorem sequence (p : Plan) (valid : Valid p) (hi lo : Int) (lower : 0 ≤ lo)
    (calls : List Request) :
    client (fetch p hi) lo calls =
      reference p hi lo ((evaluate (rule p)).filter (Query.window lo hi)) calls := by
  induction calls generalizing lo with
  | nil => rfl
  | cons q rest ih =>
    rw [client,reference,one p valid hi lo lower]
    cases gate p hi lo q with
    | short => simp only [ih lo lower]
    | fault => rfl
    | ready =>
      simp only [Query.finish_exact,Query.page]
      let xs := (evaluate (rule p)).filter (Query.window lo hi)
      cases h : (Page.page q.size xs).2 with
      | none => rfl
      | some cursor =>
        have more : (Query.query (rule p) lo hi q.size).2 = some cursor := by
          rw [Query.page]
          exact h
        have suffix := (Query.resume (rule p) lo hi cursor q.size more).1
        have mem : cursor ∈ xs := by
          unfold Page.page at h
          dsimp only at h
          split at h
          · obtain ⟨pre,eq⟩ := List.getLast?_eq_some_iff.mp h
            apply List.mem_of_mem_take (i := q.size)
            rw [eq]
            simp
          contradiction
        have bound : lo ≤ cursor ∧ cursor < hi := of_decide_eq_true (List.mem_filter.mp mem).2
        have next := ih (cursor+1) (by omega)
        rw [suffix] at next
        simp only [next]

/-- The first two daily labels have a unique inverse. The third is the
    first affected label of a forward or backward offset change. -/
theorem reject_boundary (fold : Bool) (t d : Int) (pos : 0 < d) (small : d < 86400)
    (low : 3*86400 ≤ t) (high : t+86400 < 315537897600) :
    let a := if fold then d else 0
    let b := if fold then 0 else d
    let obs := fun x => civilCheck (Relevance.observe .reject .reject (-2^63) (t+86400) t a b x)
    (∀ x, t-2*86400 ≤ x → x ≤ t-86400 → obs x = .ok (true,[x-a])) ∧
      obs t = .error (if fold then .repeated else .missing) := by
  intro a b obs
  constructor
  · intro x hx hy
    have before : x-a < t := by unfold a; split <;> omega
    have prior : x-b < t := by unfold b; split <;> omega
    have start : 0 ≤ x-a := by unfold a; split <;> omega
    simp [obs,Relevance.observe,Relevance.needed,Relevance.envelope,Resolution.resolve,
      before,prior,civilCheck,show a ≤ x by omega,show x-a < 315537897600 by omega,
      show x-a < t+86400 by omega,show (-9223372036854775808:Int) ≤ x-a by omega]
  · cases fold <;>
      simp [obs,a,b,Relevance.observe,Relevance.needed,Relevance.envelope,Resolution.resolve,
        civilCheck,show t-d < t by omega,show t-d < t+86400 by omega,
        show (-9223372036854775808:Int) ≤ t by omega]

def rejectContext (fold resume : Bool) (t d : Int) (size : Nat) : Context :=
  let a := if fold then d else 0
  let b := if fold then 0 else d
  let seed := t-2*86400
  ⟨seed,315537897600,d,seed-a+(if resume then 1 else 0),t+86400,size+1,[],
    fun upper x => civilCheck (Relevance.observe .reject .reject (-2^63) upper t a b x)⟩

theorem reject_page (fold resume : Bool) (t d : Int) (pos : 0 < d) (small : d < 86400)
    (low : 3*86400 ≤ t) (high : t+86400 < 315537897600)
    (size w : Nat) (positive : 0 < size) :
    let c := rejectContext fold resume t d size
    let x := t-2*86400
    let y := t-86400
    let a := if fold then d else 0
    let early := resume = false ∧ size = 1
    loop c [⟨x,some x⟩,⟨y,some y⟩,⟨t,some t⟩] 3 [] w =
      if w < (if early then 2 else 3) then .budget
      else if early then .done [x-a,y-a]
      else .failure (if fold then .repeated else .missing) := by
  intro c x y a early
  have bounds : 0 ≤ a ∧ a ≤ d := by unfold a; split <;> omega
  have hx : x < y := by unfold x y; omega
  have hy : y < t := by unfold y; omega
  have late : y-a ≤ t-d := by unfold y; omega
  have lt : x-a < y-a := by omega
  have pair : materialize [y-a] [x-a] [] = [x-a,y-a] := by
    have l := materialize_strict [y-a] [x-a] []
    have r : [x-a,y-a].Pairwise (· < ·) := by simp [lt]
    apply List.Perm.eq_of_pairwise (fun _ _ _ _ _ _ => by omega) l r
    apply (List.perm_ext_iff_of_nodup (l.imp (fun h => Int.ne_of_lt h))
      (r.imp (fun h => Int.ne_of_lt h))).mpr
    simp [materialize_exact]; grind
  have ins (n : Nat) (hn : 2 ≤ n) : Collector.insert n [] [x-a] (y-a) = [x-a,y-a] := by
    rw [Collector.insert,pair,List.take_of_length_le (by simp; omega)]
  have single (n : Nat) (z : Int) : Collector.insert (n+1) [] [] z = [z] := by
    simp [Collector.insert,materialize,distinct]
  have resolve := reject_boundary fold t d pos small low high
  have ox : c.observe (t+86400) x = .ok (true,[x-a]) := resolve.1 x (by omega) (by omega)
  have oy : c.observe (t+86400) y = .ok (true,[y-a]) := resolve.1 y (by omega) (by omega)
  have ot : c.observe (t+86400) t = .error (if fold then .repeated else .missing) := resolve.2
  have stop : c.stop = t+86400 := rfl
  have seed : c.seed = x := rfl
  have capacity : c.cap = size+1 := rfl
  have exc : c.excluded = [] := rfl
  have ax (z : Int) (h : z ≤ t) : active c (t+86400) z = true := by
    simp [active,show c.civilStop = 315537897600 from rfl,show c.maxOffset = d from rfl]; omega
  have endAt : active c (min (t+86400) (y-a)) t = false := by
    simp [active,show c.maxOffset = d from rfl]; omega
  have wx : Query.window c.lo (t+86400) (x-a) = !resume := by
    change decide (x-a+(if resume then 1 else 0) ≤ x-a ∧ x-a < t+86400) = _
    cases resume <;> simp <;> omega
  have wy : Query.window c.lo (t+86400) (y-a) = true := by
    change decide (x-a+(if resume then 1 else 0) ≤ y-a ∧ y-a < t+86400) = _
    simp; split <;> omega
  have nz : size ≠ 0 := by omega
  cases resume <;> by_cases one : size = 1 <;>
    match w with
    | 0 | 1 | 2 | _+3 =>
      simp [early,one,nz,loop,cutoff,stop,capacity,exc,seed,ax x (by omega),ax y (by omega),ax t (by omega),
        ox,oy,ot,wx,wy,insertBatch,single,ins 2 (by decide),ins (size+1) (by omega),endAt,
        show ¬ y < x by omega,show ¬ t < x by omega] <;> try omega

theorem reject_fields (fold resume : Bool) (t d : Int) (pos : 0 < d) (small : d < 86400)
    (low : 3*86400 ≤ t) (high : t+86400 < 315537897600)
    (size w : Nat) (positive : 0 < size) :
    let c := rejectContext fold resume t d size
    let x := t-2*86400
    let y := t-86400
    let first := x-(if fold then d else 0)
    let early := resume = false ∧ size = 1
    let result := loop c [⟨x,some x⟩,⟨y,some y⟩,⟨t,some t⟩] 3 [] w
    if w < (if early then 2 else 3) then result = .budget
    else if early then ∃ hits, result = .done hits ∧ Query.finish size hits = ([first],some first)
    else result = .failure (if fold then .repeated else .missing) := by
  intro c x y first early result
  have eq : result = _ := reject_page fold resume t d pos small low high size w positive
  rw [eq]
  by_cases short : w < (if early then 2 else 3)
  · rw [ite_eq_left short,ite_eq_left short]
  rw [ite_eq_right short,ite_eq_right short]
  by_cases ready : early
  · rw [ite_eq_left ready,ite_eq_left ready]
    refine ⟨_,rfl,?_⟩
    rw [ready.2]
    rfl
  rw [ite_eq_right ready,ite_eq_right ready]

/-- Midnight at t moves back from offset d to zero. The selected clock
    is inside the fold. A single group produces both inverses. -/
def pairContext (resume : Bool) (t d clock : Int) : Context :=
  let x := t+clock
  ⟨x,315537897600,d,x-d+(if resume then 1 else 0),x+86401,2,[],
    fun upper l => civilCheck (Relevance.observe .skip .both (-2^63) upper t d 0 l)⟩

theorem append_later (a b : Int) (lt : a < b) :
    Collector.insert 2 [] [a] b = [a,b] := by
  have pair : materialize [b] [a] [] = [a,b] := by
    have l := materialize_strict [b] [a] []
    have r : [a,b].Pairwise (· < ·) := by simp [lt]
    apply List.Perm.eq_of_pairwise (fun _ _ _ _ _ _ => by omega) l r
    apply (List.perm_ext_iff_of_nodup (l.imp (fun h => Int.ne_of_lt h))
      (r.imp (fun h => Int.ne_of_lt h))).mpr
    simp [materialize_exact]; grind
  rw [Collector.insert,pair]
  rfl

theorem pair_work (resume two : Bool) (t d clock : Int) (w : Nat)
    (low : d ≤ t) (small : d < 86400) (start : 0 ≤ clock) (inside : clock < d)
    (high : t+clock+86401 < 315537897600) (tail : List Slot) :
    let x := t+clock
    let c := pairContext resume t d clock
    let hits := if resume then (if two then [x,x+86400] else [x]) else [x-d,x]
    let cost := if two ∧ (resume ∨ clock+d > 86400) then 2 else 1
    loop c (⟨t,some x⟩ :: ⟨t+86400,some (x+86400)⟩ :: tail) (if two then 2 else 1) [] w =
      if w < cost then .budget else .done hits := by
  intro x c hits cost
  have s : c.seed = x := rfl
  have endAt : c.stop = x+86401 := rfl
  have cap : c.cap = 2 := rfl
  have exc : c.excluded = [] := rfl
  have halt (kept : List Int) (work : Nat) : loop c tail 0 kept work = .done kept := by
    cases tail <;> simp [loop]
  have lt : x-d < x := by omega
  have fold : c.observe (x+86401) x = .ok (true,[x-d,x]) := by
    change civilCheck (Relevance.observe .skip .both (-2^63) (x+86401) t d 0 x) = _
    simp [Relevance.observe,Relevance.needed,Relevance.envelope,Resolution.resolve,civilCheck,
      show x-d < t by omega,show ¬ x < t by omega,show (-9223372036854775808:Int) ≤ x by omega,
      show x-d < x+86401 by omega,show d ≤ x by omega,show 0 ≤ x by omega,
      show x-d < 315537897600 by omega,show x < 315537897600 by omega]
  have next : c.observe (x+86401) (x+86400) = .ok (true,[x+86400]) := by
    change civilCheck (Relevance.observe .skip .both (-2^63) (x+86401) t d 0 (x+86400)) = _
    simp [Relevance.observe,Relevance.needed,Relevance.envelope,Resolution.resolve,civilCheck,
      show ¬ x+86400-d < t by omega,show ¬ x+86400 < t by omega,
      show (-9223372036854775808:Int) ≤ x+86400 by omega,show 0 ≤ x+86400 by omega,
      show x+86400 < x+86401 by omega,show x+86400 < 315537897600 by omega]
  have first : Query.window c.lo (x+86401) (x-d) = !resume := by
    change decide (x-d+(if resume then 1 else 0) ≤ x-d ∧ x-d < x+86401) = _
    cases resume <;> simp <;> omega
  have keep (u : Int) (h : x ≤ u) (k : u ≤ x+86400) : Query.window c.lo (x+86401) u = true := by
    change decide (x-d+(if resume then 1 else 0) ≤ u ∧ u < x+86401) = _
    simp; split <;> omega
  have live (u : Int) (h : u ≤ x+86400) : active c (x+86401) u = true := by
    simp [active,show c.civilStop = 315537897600 from rfl,show c.maxOffset = d from rfl]; omega
  have guard : active c x (t+86400) = decide (clock+d > 86400) := by
    apply Bool.eq_iff_iff.mpr
    simp [active,show c.civilStop = 315537897600 from rfl,show c.maxOffset = d from rfl]; omega
  have stop : active c x (x+86400) = false := by
    simp [active,show c.maxOffset = d from rfl]; omega
  have single (z : Int) : Collector.insert 2 [] [] z = [z] := by
    simp [Collector.insert,materialize,distinct]
  cases resume <;> cases two <;> by_cases wide : clock+d > 86400 <;>
    match w with
    | 0 | 1 | _+2 =>
      simp [hits,cost,wide,loop,cutoff,s,endAt,cap,exc,fold,next,first,insertBatch,single,
        append_later _ _ lt,append_later x (x+86400) (by omega),halt,stop,guard,
        show min (x+86401) x = x by omega,show ¬ x+86400 < x by omega,
        keep x (by omega) (by omega),keep (x+86400) (by omega) (by omega),
        live t (by omega),live x (by omega),live (t+86400) (by omega),
        live (x+86400) (by omega)] <;> try omega

theorem pair_page (resume two : Bool) (t d clock : Int) (w : Nat)
    (low : d ≤ t) (small : d < 86400) (start : 0 ≤ clock) (inside : clock < d)
    (high : t+clock+86401 < 315537897600) (tail : List Slot) :
    let x := t+clock
    let c := pairContext resume t d clock
    let cost := if two ∧ (resume ∨ clock+d > 86400) then 2 else 1
    let hit := if resume then x else x-d
    let result := loop c (⟨t,some x⟩ :: ⟨t+86400,some (x+86400)⟩ :: tail)
      (if two then 2 else 1) [] w
    if w < cost then result = .budget else ∃ hits, result = .done hits ∧
      Query.finish 1 hits = ([hit], if !resume || two then some hit else none) := by
  intro x c cost hit result
  have eq : result = _ := pair_work resume two t d clock w low small start inside high tail
  rw [eq]
  by_cases short : w < cost
  · rw [ite_eq_left short,ite_eq_left short]
  rw [ite_eq_right short,ite_eq_right short]
  refine ⟨_,rfl,?_⟩
  cases resume <;> cases two <;> rfl

/-- Derive daily guards and candidates from the selectors for every
    complete prefix whose final candidate is representable. -/
theorem daily_slots (base : Rule) (wk t clock : Int) (n k : Nat) (enough : k ≤ n)
    (seed : base.seed = t+clock) (positions : base.positions = [])
    (low : 0 ≤ t) (midnight : t % 86400 = 0) (start : 0 ≤ clock) (small : clock < 86400)
    (high : t+clock+((k:Int)-1)*86400 < 315537897600) :
    ∃ tail, visits (Ranked.simple .daily wk) base 1 (List.range n) =
      Ranked.slots (fun i => t+i*86400) base.seed 86400 (List.range k) ++ tail := by
  have splitAt := List.take_append_drop k (List.range n)
  rw [List.take_range,Nat.min_eq_left enough] at splitAt
  let s := Ranked.simple .daily wk
  have days (i : Nat) : max 0 (bounds s base.seed 1 i).1 = t + i * 86400 := by
    unfold bounds
    cases Civil.civil (base.seed / 86400) with
    | mk y date =>
      obtain ⟨m,d⟩ := date
      simp [s,Ranked.simple]
      omega
  have first := Ranked.slot_visits .daily wk 1 base (by decide) (by decide) positions
    (by omega) (List.range k) (by
      intro i h
      apply (Ranked.live _ _ (by decide : (0:Int) < Ranked.width .daily * 1) i).mpr
      simp [Ranked.tick,Ranked.width]
      have := List.mem_range.mp h
      omega)
  change visits s base 1 _ = Ranked.slots (fun i => max 0 (bounds s base.seed 1 i).1) _ _ _ at first
  rw [← splitAt]
  refine ⟨visits s base 1 ((List.range n).drop k),?_⟩
  change visits s base 1 (_ ++ _) = _
  rw [visits,List.flatMap_append,← visits,first]
  simp [Ranked.slots,days,Ranked.width,visits]

/-- Derive the two guards and clock readings from full daily periods
    rather than assuming a supplied prefix. -/
theorem daily_prefix (base : Rule) (wk t clock : Int) (n : Nat) (enough : 2 ≤ n)
    (seed : base.seed = t+clock) (positions : base.positions = [])
    (low : 0 ≤ t) (midnight : t % 86400 = 0) (start : 0 ≤ clock) (small : clock < 86400)
    (high : t+clock+86401 < 315537897600) :
    ∃ tail, visits (Ranked.simple .daily wk) base 1 (List.range n) =
      ⟨t,some base.seed⟩ :: ⟨t+86400,some (base.seed+86400)⟩ :: tail := by
  obtain ⟨tail,eq⟩ := daily_slots base wk t clock n 2 enough seed positions low midnight start small (by omega)
  exact ⟨tail,by simpa [Ranked.slots,Ranked.tick,show List.range 2 = [0,1] by decide] using eq⟩

theorem daily_fold (base : Rule) (wk t d clock : Int) (resume two : Bool) (n w : Nat)
    (enough : 2 ≤ n) (seed : base.seed = t+clock) (positions : base.positions = [])
    (low : d ≤ t) (midnight : t % 86400 = 0) (small : d < 86400)
    (start : 0 ≤ clock) (inside : clock < d) (high : t+clock+86401 < 315537897600) :
    let c := pairContext resume t d clock
    let cost := if two ∧ (resume ∨ clock+d > 86400) then 2 else 1
    let hit := if resume then base.seed else base.seed-d
    let ss := visits (Ranked.simple .daily wk) base 1 (List.range n)
    let result := loop c ss (if two then 2 else 1) [] w
    if w < cost then result = .budget else ∃ hits, result = .done hits ∧
      Query.finish 1 hits = ([hit], if !resume || two then some hit else none) := by
  intro c cost hit ss result
  obtain ⟨tail,eq⟩ := daily_prefix base wk t clock n enough seed positions
    (by omega) midnight start (by omega) high
  unfold result ss hit
  rw [eq,seed]
  exact pair_page resume two t d clock w low small start inside high tail

def gapContext (resume : Bool) (t d clock : Int) : Context :=
  let x := t+clock
  ⟨x,315537897600,d,x+(if resume then 1 else 0),x+259201,2,[],
    fun upper l => civilCheck (Relevance.observe .skip .both (-2^63) upper (t+86400) 0 d l)⟩

/-- The second visit is a skipped gap. Its empty group consumes one
    work unit and no quota. Resuming clips the first hit only after COUNT. -/
theorem gap_work (resume two : Bool) (t d clock : Int) (w : Nat)
    (low : 0 ≤ t) (small : d < 86400) (start : 0 ≤ clock) (inside : clock < d)
    (high : t+clock+259201 < 315537897600) (tail : List Slot) :
    let x := t+clock
    let y := x+172800-d
    let c := gapContext resume t d clock
    let hits := (if resume then [] else [x]) ++ (if two then [y] else [])
    loop c (⟨t,some x⟩ :: ⟨t+86400,some (x+86400)⟩ ::
      ⟨t+172800,some (x+172800)⟩ :: tail) (if two then 2 else 1) [] w =
      if w < (if two then 3 else 1) then .budget else .done hits := by
  intro x y c hits
  have s : c.seed = x := rfl
  have endAt : c.stop = x+259201 := rfl
  have cap : c.cap = 2 := rfl
  have exc : c.excluded = [] := rfl
  have halt (kept : List Int) (work : Nat) : loop c tail 0 kept work = .done kept := by
    cases tail <;> simp [loop]
  have before : c.observe (x+259201) x = .ok (true,[x]) := by
    change civilCheck (Relevance.observe .skip .both (-2^63) (x+259201) (t+86400) 0 d x) = _
    simp [Relevance.observe,Relevance.needed,Relevance.envelope,Resolution.resolve,civilCheck,
      show x < t+86400 by omega,show x-d < t+86400 by omega,
      show (-9223372036854775808:Int) ≤ x by omega,show x < x+259201 by omega,
      show 0 ≤ x by omega,show x < 315537897600 by omega]
  have skip : c.observe (x+259201) (x+86400) = .ok (false,[]) := by
    change civilCheck (Relevance.observe .skip .both (-2^63) (x+259201) (t+86400) 0 d (x+86400)) = _
    simp [Relevance.observe,Resolution.resolve,civilCheck,show ¬ x < t by omega,
      show x+86400-d < t+86400 by omega]
  have after : c.observe (x+259201) (x+172800) = .ok (true,[y]) := by
    change civilCheck (Relevance.observe .skip .both (-2^63) (x+259201) (t+86400) 0 d (x+172800)) = _
    simp [Relevance.observe,Relevance.needed,Relevance.envelope,Resolution.resolve,civilCheck,y,
      show ¬ x+172800 < t+86400 by omega,show ¬ x+172800-d < t+86400 by omega,
      show (-9223372036854775808:Int) ≤ x+172800-d by omega,show d ≤ x+172800 by omega,
      show x+172800-d < x+259201 by omega,show x+172800-d < 315537897600 by omega]
  have first : Query.window c.lo (x+259201) x = !resume := by
    change decide (x+(if resume then 1 else 0) ≤ x ∧ x < x+259201) = _
    cases resume <;> simp <;> omega
  have keep : Query.window c.lo (x+259201) y = true := by
    change decide (x+(if resume then 1 else 0) ≤ y ∧ y < x+259201) = _
    simp; split <;> omega
  have live (u : Int) (h : u ≤ x+172800) : active c (x+259201) u = true := by
    simp [active,show c.civilStop = 315537897600 from rfl,show c.maxOffset = d from rfl]; omega
  have single (z : Int) : Collector.insert 2 [] [] z = [z] := by
    simp [Collector.insert,materialize,distinct]
  cases resume <;> cases two <;>
    match w with
    | 0 | 1 | 2 | _+3 =>
      simp [hits,loop,cutoff,s,endAt,cap,exc,before,skip,after,first,keep,insertBatch,single,
        append_later x y (by omega),halt,show ¬ x+86400 < x by omega,show ¬ x+172800 < x by omega,
        live t (by omega),live x (by omega),live (t+86400) (by omega),live (x+86400) (by omega),
        live (t+172800) (by omega),live (x+172800) (by omega)] <;> try omega

theorem daily_gap (base : Rule) (wk t d clock : Int) (resume two : Bool) (n w : Nat)
    (enough : 3 ≤ n) (seed : base.seed = t+clock) (positions : base.positions = [])
    (low : 0 ≤ t) (midnight : t % 86400 = 0) (small : d < 86400)
    (start : 0 ≤ clock) (inside : clock < d) (high : t+clock+259201 < 315537897600) :
    let c := gapContext resume t d clock
    let next := base.seed+172800-d
    let ss := visits (Ranked.simple .daily wk) base 1 (List.range n)
    let result := loop c ss (if two then 2 else 1) [] w
    if w < (if two then 3 else 1) then result = .budget else ∃ hits, result = .done hits ∧
      Query.finish 1 hits =
        (if resume then (if two then [next] else []) else [base.seed],
         if !resume && two then some base.seed else none) := by
  intro c next ss result
  obtain ⟨tail,eq⟩ := daily_slots base wk t clock n 3 enough seed positions low midnight start
    (by omega) (by omega)
  simp [Ranked.slots,Ranked.tick,show List.range 3 = [0,1,2] by decide] at eq
  unfold result ss next
  rw [eq,seed]
  have answer := gap_work resume two t d clock w low small start inside high tail
  dsimp only at answer
  unfold c
  rw [answer]
  by_cases short : w < (if two then 3 else 1)
  · rw [ite_eq_left short,ite_eq_left short]
  rw [ite_eq_right short,ite_eq_right short]
  refine ⟨_,rfl,?_⟩
  cases resume <;> cases two <;> rfl

def collisionContext (excluded : List Int) (resume : Bool) (t d clock : Int) : Context :=
  let x := t+clock
  ⟨x,315537897600,d,x+(if resume then 1 else 0),x+3*d+1,2,excluded,
    fun upper l => civilCheck (Relevance.observe .forward .earlier (-2^63) upper t 0 d l)⟩

/-- A shifted gap label and the next valid label spend separate quota
    units even though their images coincide. -/
theorem collision_work (excluded : List Int) (resume three : Bool) (t d clock : Int) (w : Nat)
    (low : 0 ≤ t) (start : 0 ≤ clock) (inside : clock < d)
    (high : t+clock+3*d+1 < 315537897600) (tail : List Slot) :
    let x := t+clock
    let c := collisionContext excluded resume t d clock
    let hits := (if resume || excluded.contains x then [] else [x]) ++
      (if three && !excluded.contains (x+d) then [x+d] else [])
    loop c (⟨x,some x⟩ :: ⟨x+d,some (x+d)⟩ ::
      ⟨x+d+d,some (x+d+d)⟩ :: tail) (if three then 3 else 2) [] w =
      if w < (if three then 3 else 2) then .budget else .done hits := by
  intro x c hits
  let hi := x+3*d+1
  have s : c.seed = x := rfl
  have endAt : c.stop = hi := rfl
  have cap : c.cap = 2 := rfl
  have exc : c.excluded = excluded := rfl
  have halt (kept : List Int) (work : Nat) : loop c tail 0 kept work = .done kept := by
    cases tail <;> simp [loop]
  have shifted : c.observe hi x = .ok (true,[x]) := by
    change civilCheck (Relevance.observe .forward .earlier (-2^63) hi t 0 d x) = _
    simp [Relevance.observe,Relevance.needed,Relevance.envelope,Resolution.resolve,civilCheck,
      show ¬ x < t by omega,show x-d < t by omega,
      show (-9223372036854775808:Int) ≤ x by omega,show x-d < hi by omega,
      show 0 ≤ x by omega,show x < 315537897600 by omega]
  have normal (u : Int) (a : x ≤ u) (b : u ≤ x+d) : c.observe hi (u+d) = .ok (true,[u]) := by
    change civilCheck (Relevance.observe .forward .earlier (-2^63) hi t 0 d (u+d)) = _
    simp [Relevance.observe,Relevance.needed,Relevance.envelope,Resolution.resolve,civilCheck,
      show ¬ u+d < t by omega,show ¬ u < t by omega,
      show (-9223372036854775808:Int) ≤ u by omega,show u < hi by omega,
      show 0 ≤ u by omega,show u < 315537897600 by omega]
  have first : Query.window c.lo hi x = !resume := by
    change decide (x+(if resume then 1 else 0) ≤ x ∧ x < hi) = _
    cases resume <;> simp <;> omega
  have keep : Query.window c.lo hi (x+d) = true := by
    change decide (x+(if resume then 1 else 0) ≤ x+d ∧ x+d < hi) = _
    simp; split <;> omega
  have live (u : Int) (h : u ≤ x+d+d) : active c hi u = true := by
    simp [active,show c.civilStop = 315537897600 from rfl,show c.maxOffset = d from rfl]; omega
  have add (z : Int) : Collector.insert 2 excluded [] z =
      if excluded.contains z then [] else [z] := by
    cases h : excluded.contains z <;> simp [-List.contains_eq_mem,Collector.insert,materialize,distinct,h]
  have dup : Collector.insert 2 excluded [x] x =
      if excluded.contains x then [] else [x] := by
    cases h : excluded.contains x <;> simp [-List.contains_eq_mem,Collector.insert,materialize,distinct,h]
  have later (h : excluded.contains x = false) :
      Collector.insert 2 excluded [x] (x+d) =
      if excluded.contains (x+d) then [x] else [x,x+d] := by
    cases k : excluded.contains (x+d)
    · have p := append_later x (x+d) (by omega)
      simpa [-List.contains_eq_mem,Collector.insert,materialize,h,k] using p
    · simp [-List.contains_eq_mem,Collector.insert,materialize,h,k,distinct]
  cases resume <;> cases three <;> cases a : excluded.contains x <;> cases b : excluded.contains (x+d) <;>
    match w with
    | 0 | 1 | 2 | _+3 =>
      simp [-List.contains_eq_mem,b,hits,loop,cutoff,s,endAt,cap,exc,shifted,normal x (by omega) (by omega),
        normal (x+d) (by omega) (by omega),first,keep,insertBatch,add,dup,a,
        later,halt,show ¬ x+d < x by omega,show ¬ x+d+d < x by omega,
        live x (by omega),live (x+d) (by omega),live (x+d+d) (by omega)] <;> try omega

theorem gap_collision (excluded : List Int) (base : Rule) (wk t d clock : Int) (resume three : Bool) (n w : Nat)
    (enough : 3 ≤ n) (seed : base.seed = t+clock) (positions : base.positions = [])
    (low : 0 ≤ t) (start : 0 ≤ clock) (inside : clock < d)
    (high : t+clock+3*d+1 < 315537897600) :
    let c := collisionContext excluded resume t d clock
    let ss := visits (Ranked.simple .secondly wk) base d (List.range n)
    let result := loop c ss (if three then 3 else 2) [] w
    if w < (if three then 3 else 2) then result = .budget else ∃ hits, result = .done hits ∧
      Query.finish 1 hits =
        (if resume || excluded.contains base.seed then
           (if three && !excluded.contains (base.seed+d) then [base.seed+d] else []) else [base.seed],
         if !resume && !excluded.contains base.seed && three && !excluded.contains (base.seed+d) then
           some base.seed else none) := by
  intro c ss result
  let s := Ranked.simple .secondly wk
  have ticks (i : Nat) : max 0 (bounds s base.seed d i).1 = base.seed + i*d := by
    unfold bounds
    cases Civil.civil (base.seed / 86400) with
    | mk y date =>
      obtain ⟨m,day⟩ := date
      simp [s,Ranked.simple,Int.mul_comm d (i:Int)]
      have := Int.mul_nonneg (show (0:Int) ≤ i by omega) (show 0 ≤ d by omega)
      omega
  have first := Ranked.slot_visits .secondly wk d base (by decide) (by omega) positions
    (by omega) (List.range 3) (by
      intro i h
      apply (Ranked.live _ _ (show 0 < Ranked.width .secondly * d by simp [Ranked.width]; omega) i).mpr
      simp [show List.range 3 = [0,1,2] by decide] at h
      rcases h with rfl | rfl | rfl <;> simp [Ranked.tick,Ranked.width] <;> omega)
  change visits s base d _ = Ranked.slots (fun i => max 0 (bounds s base.seed d i).1) _ _ _ at first
  simp [Ranked.slots,ticks,Ranked.width,Ranked.tick,show List.range 3 = [0,1,2] by decide,
    show base.seed+2*d = base.seed+d+d by omega] at first
  have splitAt := List.take_append_drop 3 (List.range n)
  rw [List.take_range,Nat.min_eq_left enough] at splitAt
  unfold result ss
  rw [← splitAt,visits,List.flatMap_append,← visits,← visits,show List.range 3 = [0,1,2] by decide,
    first,seed]
  have answer := collision_work excluded resume three t d clock w low start inside high
    (visits s base d ((List.range n).drop 3))
  dsimp only at answer
  unfold c
  simp only [List.cons_append,List.nil_append]
  rw [answer]
  by_cases short : w < (if three then 3 else 2)
  · rw [ite_eq_left short,ite_eq_left short]
  rw [ite_eq_right short,ite_eq_right short]
  refine ⟨_,rfl,?_⟩
  cases resume <;> cases three <;> cases a : excluded.contains (t+clock) <;>
    cases b : excluded.contains (t+clock+d) <;> rfl

/-- Resolve EXDATE labels in order, followed by the mandatory start
    check. A counted rule supplies its own start during expansion. -/
def compileRemoved (resolve : Int → Resolution.Result) (seed : Int) :
    List Int → Resolution.Result
  | [] => match resolve seed with
    | .error e => .error e
    | .ok ys => if ys.all (fun u => decide (0 ≤ u ∧ u < 315537897600))
      then .ok [] else .error .outOfRange
  | l :: ls => match resolve l with
    | .error e => .error e
    | .ok ys => if ys.all (fun u => decide (0 ≤ u ∧ u < 315537897600)) then
        match compileRemoved resolve seed ls with
        | .ok rest => .ok (ys ++ rest)
        | .error e => .error e
      else .error .outOfRange

theorem removed_map (resolve : Int → Resolution.Result) (image : Int → Int)
    (seed : Int) (ls : List Int)
    (ok : ∀ l ∈ seed :: ls, resolve l = .ok [image l] ∧
      0 ≤ image l ∧ image l < 315537897600) :
    compileRemoved resolve seed ls = .ok (ls.map image) := by
  induction ls with
  | nil =>
    obtain ⟨eq,lo,hi⟩ := ok seed (by simp)
    simp [compileRemoved,eq,lo,hi]
  | cons l ls ih =>
    obtain ⟨eq,lo,hi⟩ := ok l (by simp)
    have tail := ih (by intro u h; apply ok; simp at h ⊢; grind)
    simp [compileRemoved,eq,lo,hi,tail]

/-- The shared instant has two local preimages under the pre-transition
    policy. The next instant has just one. -/
theorem compiled_collision (base : Rule) (wk t d clock : Int) (resume three : Bool)
    (n w : Nat) (ls : List Int) (idx : Int → Nat)
    (splitAt : ∀ l, partition [⟨t,d⟩] l (idx l))
    (civil : ∀ l ∈ ls, 0 ≤ l ∧ l < 315537897600)
    (enough : 3 ≤ n) (seed : base.seed = t+clock) (positions : base.positions = [])
    (low : 0 ≤ t) (start : 0 ≤ clock) (inside : clock < d) (small : d < 86400)
    (high : t+clock+3*d+1 < 315537897600) :
    let x := base.seed
    let resolve := fun l => lookup .forward .earlier l 0 [⟨t,d⟩] (idx l)
    let hidden := ls.contains x || ls.contains (x+d)
    let visible := three && !ls.contains (x+d+d)
    ∃ removed, compileRemoved resolve x ls = .ok removed ∧
      (let c := collisionContext removed resume t d clock
       let ss := visits (Ranked.simple .secondly wk) base d (List.range n)
       let result := loop c ss (if three then 3 else 2) [] w
       if w < (if three then 3 else 2) then result = .budget else ∃ hits, result = .done hits ∧
         Query.finish 1 hits =
           (if resume || hidden then (if visible then [x+d] else []) else [x],
            if !resume && !hidden && visible then some x else none)) := by
  intro x resolve hidden visible
  let image := fun l => if l < t+d then l else l-d
  have eq (l : Int) : resolve l = .ok [image l] := by
    unfold resolve
    rw [lookup_project _ _ _ _ _ _ (splitAt l),project]
    dsimp only
    split
    · rw [project]
      simp [image,show ¬ l < t+d by omega]
    · rw [Resolution.pre_transition]
      simp [image,show max 0 d = d by omega]
  refine ⟨ls.map image,removed_map resolve image x ls ?_,?_⟩
  · intro l h
    refine ⟨eq l,?_⟩
    have bounds : 0 ≤ l ∧ l < 315537897600 := by
      rcases List.mem_cons.mp h with rfl | mem
      · omega
      · exact civil l mem
    unfold image; split <;> omega
  have first : (ls.map image).contains x = hidden := by
    rw [Bool.eq_iff_iff]; simp [hidden,List.mem_map,image]
    constructor
    · rintro ⟨l,h,e⟩
      split at e <;> grind
    · rintro (h | h)
      · exact ⟨x,h,by split <;> omega⟩
      · exact ⟨x+d,h,by split <;> omega⟩
  have last : (ls.map image).contains (x+d) = ls.contains (x+d+d) := by
    rw [Bool.eq_iff_iff]; simp [List.mem_map,image]
    constructor
    · rintro ⟨l,h,e⟩
      split at e <;> grind
    · exact fun h => ⟨x+d+d,h,by split <;> omega⟩
  have ans := gap_collision (ls.map image) base wk t d clock resume three n w enough
    seed positions low start inside high
  dsimp only at ans
  unfold x at first last
  rw [first,last,Bool.and_assoc] at ans
  exact ans

end Occura.ZonedPages
