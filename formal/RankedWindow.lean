import RankedDates

namespace Occura.RankedWindow
open Pagination ParsedRank RankedDates Denotation ParsedEvaluation

inductive Response where
  | cursor
  | invalid
  | limit
  | budget
  | fault (e : Resolution.Error)
  | success (page : List Int × Option Int)

/-- Model the two public entry points. Resume accepts any in-window
    tick, including one that the recurrence never emits. -/
def request (fetch : Fetch) (start hi : Int) (last : Option Int) (q : Request) : Response :=
  let page := fun lo =>
    if lo > hi ∨ q.size = 0 then Response.invalid
    else if q.size > 65536 then .limit
    else match fetch lo q with
      | .failure e => .fault e
      | .budget => .budget
      | .done hits => .success (Query.finish q.size hits)
  match last with
  | none => page start
  | some x => if start ≤ x ∧ x < hi then page (x+1) else .cursor

def lower (start : Int) (last : Option Int) := last.elim start (· + 1)

/-- Independent contract on the original range. Cursor errors precede
    invalid size, input limit and evaluation errors. -/
noncomputable def reference (spec : Rule) (cost : Int → Nat → Nat) (start hi : Int)
    (last : Option Int) (q : Request) : Response :=
  if last.any (fun x => decide (x < start ∨ hi ≤ x)) then .cursor
  else if hi < start ∨ q.size = 0 then .invalid
  else if 65537 ≤ q.size then .limit
  else if q.work < cost (lower start last) q.size then .budget
  else .success (Page.page q.size ((evaluate spec).filter (fun x =>
    decide (start ≤ x ∧ x < hi) && last.all (fun c => decide (c < x)))))

theorem public_window (fetch : Fetch) (cost : Int → Nat → Nat) (spec : Rule) (start hi : Int)
    (last : Option Int) (q : Request) (ok : contract fetch cost spec hi) :
    request fetch start hi last q = reference spec cost start hi last q := by
  unfold contract at ok
  have threshold : q.size > 65536 ↔ 65537 ≤ q.size := by omega
  cases last with
  | none =>
    by_cases short : q.work < cost start q.size <;>
      simp [request,reference,lower,ok,threshold,short,Query.finish_exact,Query.page]
    simp [show Query.window start hi = (fun x => decide (start ≤ x) && decide (x < hi)) by funext x; simp [Query.window]]
  | some c =>
    by_cases inside : start ≤ c ∧ c < hi
    · have same : Query.window (c+1) hi = fun x =>
          decide (start ≤ x ∧ x < hi) && decide (c < x) := by
        funext x
        apply Bool.eq_iff_iff.mpr
        simp [Query.window]
        omega
      by_cases short : q.work < cost (c+1) q.size <;>
        simp [request,reference,lower,inside,ok,threshold,short,Query.finish_exact,Query.page,
        show ¬ (c < start ∨ hi ≤ c) by omega,show ¬ hi < start by omega,
        show ¬ hi < c+1 by omega]
      simp [same]
    · simp [request,reference,inside,show c < start ∨ hi ≤ c by omega]

theorem decoded_window (s : Source) (seed : Int) (add drop : List Int) (r : StartRule.Input)
    (decoded : decode s = some (seed,add,drop))
    (parsed : StartRule.accepted .utc seed s.rule r)
    (fixed : 0 < Ranked.width r.fields.freq) (dispatch : plain (indexedFields r) = true)
    (start hi : Int) (endOk : hi ≤ 315537897600) (last : Option Int) (q : Request) :
    request (fun lo req => (compiled r add drop hi lo req.size).fetch req.work)
      start hi last q =
    reference (full r (utc add drop)) (fun lo size => (compiled r add drop hi lo size).cost)
      start hi last q := by
  have domain := ((decode_exact _ _ _ _).mp decoded).1.1
  have p : Plan r := ⟨seed,s.rule,parsed,domain,fixed,dispatch⟩
  apply public_window
  intro lo req
  have h := parsed_contract p (extra add drop) (removed drop) hi endOk lo req
  rw [Query.bounded,merged] at h
  rw [Query.bounded]
  exact h

/-- The collector sees an in-domain lower bound and a representable
    lookahead capacity whenever the public guards admit a request. -/
theorem forwarded (start hi : Int) (last : Option Int) (q : Request)
    (low : 0 ≤ start) (high : hi < 315537897600)
    (order : start ≤ hi) (cursor : ∀ c, last = some c → start ≤ c ∧ c < hi)
    (size : 0 < q.size ∧ q.size ≤ 65536) :
    start ≤ lower start last ∧ lower start last ≤ hi ∧
    0 ≤ lower start last ∧ lower start last + 1 ≤ 315537897600 ∧
    2 ≤ q.size + 1 ∧ q.size + 1 ≤ 65537 := by
  cases last with
  | none => simp [lower]; omega
  | some c =>
    have := cursor c rfl
    simp [lower]; omega

end Occura.RankedWindow
