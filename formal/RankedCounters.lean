import CollectorCounters

namespace Occura.RankedCounters
open CollectorCounters CollectorLoop Debit Work ParsedRank Pagination Optimization Ranked
  StartRule BudgetQuery

variable {r : Input}

def rank (r : Input) (lo : Int) :=
  (firstIndex r.seed lo (width r.fields.freq * r.interval)).toNat

def quota (r : Input) := machineQuota (base r (fun x => [x]) [] [])

theorem initial (p : Plan r) (lo : Int) (range : 0 ≤ lo ∧ lo ≤ 315537897600) :
    rank r lo ≤ 315537897600 ∧ quota r ≤ 9223372036854775807 := by
  have eq : r.seed = p.seed := by
    obtain ⟨_,_,_,_,hr⟩ := p.parsed.1
    exact congrArg Input.seed hr
  have seed := p.domain
  rw [← eq] at seed
  have step := interval _ _ _ _ p.parsed.1
  have fixed := p.fixed
  have stride : 0 < width r.fields.freq * r.interval ∧
      width r.fields.freq * r.interval ≤ 2147483647 * 604800 := by
    cases h : r.fields.freq <;> simp [h,width] at fixed ⊢ <;> omega
  have index := (grid_bounds _ _ _ seed range stride).2.2.2.2.2.1
  constructor
  · unfold rank; omega
  · simp only [quota,machineQuota,base]
    cases h : r.bound with
    | count k =>
      have := count_range _ _ _ _ p.parsed.1 k h
      change k ≤ 9223372036854775807
      omega
    | _ => exact Nat.le_refl _

/-- Plain fixed rules have one candidate per live period. The final
    clipped period may be empty, which still costs a period debit. -/
def singletonPeriods (ss : List Slot) : List Period :=
  ss.map fun s => (s.guardTick,s.candidate.toList)

theorem singleton_exact (ss : List Slot) :
    CollectorLoop.slots (singletonPeriods ss) = ss := by
  induction ss with
  | nil => rfl
  | cons s ss ih =>
    obtain ⟨start,_ | t⟩ := s <;>
      simp [CollectorLoop.slots,singletonPeriods,period] at ih ⊢ <;> exact ih

/-- The rank can exceed COUNT. Rust keeps it as the consumed counter
    and checks exhaustion before the period debit. Explicit dates are
    charged independently before that check. -/
noncomputable def checked (r : Input) (add drop : List Int) (hi lo : Int)
    (maxWork : Nat) (q : Request) : Option Outcome :=
  let t := visit r add drop hi lo q.size
  if q.work > maxWork then none else
  preloadChecked (fun _ => outer t.context (quota r) maxWork
    (singletonPeriods t.stream) (rank r lo)) t.initial [] q.work

theorem safe (p : Plan r) (add drop : List Int) (hi lo : Int)
    (range : 0 ≤ lo ∧ lo ≤ 315537897600) (maxWork : Nat) (q : Request)
    (w : q.work ≤ maxWork) :
    checked r add drop hi lo maxWork q =
      some ((visit r add drop hi lo q.size).fetch q.work) := by
  let t := visit r add drop hi lo q.size
  let ps := singletonPeriods t.stream
  obtain ⟨small,bound⟩ := initial p lo range
  have ok := outer_safe t.context (quota r) maxWork bound ps
  have start : agrees maxWork
      (fun _ => outer t.context (quota r) maxWork ps (rank r lo))
      (fun _ => periods t.context (quota r) ps (rank r lo)) := by
    intro _ kept work _ enough
    exact ok _ kept work (by omega) enough
  have eq := preload_safe _ _ _ start t.initial [] q.work w
  rw [checked,ite_eq_right (by omega)]
  simp only [List.nil_append,flatten,ps,singleton_exact] at eq
  rw [Traversal.fetch,preload_cost,List.nil_append]
  exact eq

theorem parsed (p : Plan r) (add drop : List Int) (hi lo : Int)
    (range : 0 ≤ lo ∧ lo ≤ hi) (endOk : hi ≤ 315537897600)
    (maxWork : Nat) (q : Request) (w : q.work ≤ maxWork) :
    checked r add drop hi lo maxWork q =
    some (if q.work < (visit r add drop hi lo q.size).cost then .budget
      else .done (Query.collect (ParsedEvaluation.full r (utc add drop))
        (Query.window lo hi) (q.size+1))) := by
  rw [safe p add drop hi lo (by omega) maxWork q w]
  exact congrArg some (parsed_contract p add drop hi endOk lo q)

theorem past_count (p : Plan r) (add drop : List Int) (hi lo : Int)
    (range : 0 ≤ lo ∧ lo ≤ 315537897600) (maxWork : Nat) (q : Request)
    (w : q.work ≤ maxWork) (k : Nat) (count : r.bound = .count k) (past : k ≤ rank r lo) :
    let xs := (visit r add drop hi lo q.size).initial
    checked r add drop hi lo maxWork q =
      some (if q.work < xs.length then .budget else .done xs) := by
  intro xs
  have zero : (visit r add drop hi lo q.size).remaining = 0 := by
    change quota r - rank r lo = 0
    have eq : quota r = k := by simp [quota,machineQuota,base,count]
    omega
  rw [safe p add drop hi lo range maxWork q w,Traversal.fetch,preload_cost,List.nil_append,zero]
  cases (visit r add drop hi lo q.size).stream <;> simp [loop,xs]

end Occura.RankedCounters
