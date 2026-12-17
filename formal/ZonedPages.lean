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

end Occura.ZonedPages
