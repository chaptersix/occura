import ZonedWindow

namespace Occura.CollectorLoop
open Debit Work CalendarTraversal PreparedVisits ParsedZone

abbrev Continue := Nat → List Int → Nat → Outcome

/-- The product loop receives work after charging the period. It can
    break both loops before charging for a late additional candidate. -/
def product (c : Context) (limit : Nat) (next : Continue) :
    List Int → Bool → Nat → List Int → Nat → Outcome
  | [], _, used, kept, work => next used kept work
  | localTick :: rest, first, used, kept, work =>
    let upper := cutoff c kept
    if localTick ≥ c.civilStop ∨ used ≥ limit ∨ localTick - c.maxOffset ≥ upper then .done kept
    else if !first && work == 0 then .budget
    else
      let left := if first then work else work-1
      if localTick < c.seed then product c limit next rest false used kept left
      else match c.observe upper localTick with
        | .error e => .failure e
        | .ok (consumes,hits) =>
          product c limit next rest false (if consumes then used+1 else used)
            (insertBatch c kept (hits.filter (Query.window c.lo c.stop))) left

abbrev Period := Int × List Int

def periods (c : Context) (limit : Nat) : List Period → Continue
  | [], _, kept, _ => .done kept
  | (start,locals) :: rest, used, kept, work =>
    if start ≥ c.civilStop ∨ used ≥ limit ∨ start - c.maxOffset ≥ cutoff c kept then .done kept
    else match work with
      | 0 => .budget
      | w+1 => product c limit (periods c limit rest) locals true used kept w

def slots (ps : List Period) := ps.flatMap fun p => period p.1 p.2

theorem stop (c : Context) (t upper : Int) (limit used : Nat) :
    (t ≥ c.civilStop ∨ used ≥ limit ∨ t - c.maxOffset ≥ upper) ↔
    (limit-used = 0 ∨ !active c upper t) := by
  simp [active]
  omega

theorem additional (c : Context) (limit : Nat) (next : Continue) (ss : List Slot)
    (ih : ∀ used kept w, next used kept w = loop c ss (limit-used) kept w)
    (ls : List Int) (used : Nat) (kept : List Int) (work : Nat) :
    product c limit next ls false used kept work =
    loop c ((ls.map fun x => Slot.mk x (some x)) ++ ss) (limit-used) kept work := by
  induction ls generalizing used kept work with
  | nil => exact ih _ _ _
  | cons t ts recStep =>
    rw [product,List.map_cons,List.cons_append,loop.eq_def]
    simp only [stop]

    split
    · rfl
    rename_i live
    have act := (not_or.mp live).2
    cases work with
    | zero => rfl
    | succ w =>
      simp [act,recStep]
      split
      · rfl
      cases c.observe (cutoff c kept) t with
      | error e => rfl
      | ok pair =>
        obtain ⟨b,hits⟩ := pair
        cases b <;> simp only [Bool.false_eq_true,↓reduceIte,Nat.sub_add_eq]

theorem flatten (c : Context) (limit : Nat) (ps : List Period)
    (used : Nat) (kept : List Int) (work : Nat) :
    periods c limit ps used kept work = loop c (slots ps) (limit-used) kept work := by
  induction ps generalizing used kept work with
  | nil => rfl
  | cons p ps ih =>
    obtain ⟨start,ls⟩ := p
    rw [periods.eq_def,show slots ((start,ls)::ps) = period start ls ++ slots ps by simp [slots]]
    have rest := additional c limit _ _ ih
    cases ls with
    | nil =>
      rw [period,List.singleton_append,loop.eq_def]
      simp only [stop]
      split
      · rfl
      cases work with
      | zero => rfl
      | succ w => exact ih _ _ _
    | cons t ts =>
      rw [period,List.cons_append,loop.eq_def]
      simp only [stop]
      split
      · rfl
      cases work with
      | zero => rfl
      | succ w =>
        dsimp only
        rw [product.eq_def]
        simp only [stop]
        rename_i live
        have quota := (not_or.mp live).1
        simp [quota,rest]
        split
        · rfl
        split
        · rfl
        cases c.observe (cutoff c kept) t with
        | error e => rfl
        | ok pair =>
          obtain ⟨b,hits⟩ := pair
          cases b <;> simp only [Bool.false_eq_true,↓reduceIte,Nat.sub_add_eq]

variable {s : Source} {r : StartRule.Input}

noncomputable def products (g : Grid s r) (is : List Nat) : List Period :=
  let fields := ParsedEvaluation.indexedFields r
  is.map fun i =>
    (max 0 (Candidates.bounds fields r.seed r.interval i).1,
     PreparedVisits.read (Positions.table fields r.seed r.interval i) g.positions g.sort)

noncomputable def collect (g : Grid s r) (n : Nat) (hi : Int) : Pagination.Fetch :=
  fun lo q =>
    if hi ≤ lo then .done [] else
    let t := ZonedPages.traversal (plan s r n) lo hi q.size
    if q.work < t.initial.length then .budget else
    periods t.context t.remaining (products g (indices g n lo hi)) 0 t.initial
      (q.work - t.initial.length)

theorem execute_exact (g : Grid s r) (n : Nat) (hi : Int) :
    collect g n hi = execute g n hi := by
  funext lo q
  have eq (is : List Nat) : slots (products g is) = stream r g.positions g.sort is := by
    simp [slots,products,stream,List.flatMap_map]
  simp only [collect,execute,flatten,eq,preload_cost,List.nil_append,Nat.sub_zero]

theorem budget_exact (g : Grid s r) (n : Nat) (hi lo : Int) (q : Pagination.Request)
    (nonempty : lo < hi) :
    let t := ZonedPages.traversal (plan s r n) lo hi q.size
    collect g n hi lo q = .budget ↔
      q.work < t.initial.length + (trace t.context t.stream t.remaining t.initial).length := by
  rw [execute_exact,execute,ite_eq_right (by omega)]
  simp only [dispatch g n lo hi q.size,full_threshold]

open ZonedCompile Denotation RankedWindow ZonedWindow

theorem parsed_sequence
    (g : Grid s r) (n : Nat) (stop : Last g n)
    (start hi : Int) (low : 0 ≤ start) (order : start ≤ hi) (last : Option Int)
    (cursor : ∀ c, last = some c → start ≤ c ∧ c < hi)
    (qs : List Pagination.Request) (sizes : ∀ q ∈ qs, 0 < q.size ∧ q.size ≤ 65536) :
    let q := input s r n
    let lo := lower start last
    (match compile q with
      | .error e => Except.error e
      | .ok _ => Except.ok (calls (collect g n hi) start hi last qs)) =
    (match diagnosis q with
      | some e => Except.error e
      | none => Except.ok ((ZonedPages.reference (expectedPlan (ZonedHorizon.full q)) hi lo
          ((evaluate (ParsedEvaluation.full r (context s))).filter (Query.window lo hi)) qs).map
          response)) := by
  rw [execute_exact]
  exact ZonedWindow.parsed_sequence g n stop start hi low order last cursor qs sizes

end Occura.CollectorLoop
