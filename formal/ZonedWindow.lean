import RankedWindow
import CalendarTraversal

namespace Occura.ZonedWindow
open RankedWindow Pagination ZonedPages CalendarTraversal ParsedZone ZonedCompile Denotation

/-- Preserve each public response. A budget failure keeps the cursor,
    while a resolution error terminates the sequence. -/
def calls (get : Fetch) (start hi : Int) (last : Option Int) :
    List Request → List Response
  | [] => []
  | q :: qs =>
    let reply := request get start hi last q
    reply :: match reply with
      | .budget => calls get start hi last qs
      | .success (_,some c) => calls get start hi (some c) qs
      | _ => []

def response : Event → Response
  | .short => .budget
  | .fault e => .fault e
  | .page xs c => .success (xs,c)

theorem public_client (p : Plan) (ok : Valid p) (start hi : Int)
    (low : 0 ≤ start) (order : start ≤ hi) (last : Option Int)
    (cursor : ∀ c, last = some c → start ≤ c ∧ c < hi)
    (qs : List Request) (sizes : ∀ q ∈ qs, 0 < q.size ∧ q.size ≤ 65536) :
    calls (fetch p hi) start hi last qs =
      (client (fetch p hi) (lower start last) qs).map response := by
  induction qs generalizing last with
  | nil => rfl
  | cons q qs ih =>
    have size := sizes q (by simp)
    have tail : ∀ x ∈ qs, 0 < x.size ∧ x.size ≤ 65536 :=
      fun x h => sizes x (by simp [h])
    have bound : start ≤ lower start last := by
      cases last with
      | none => exact Int.le_refl _
      | some c =>
        have := cursor c rfl
        simp [lower]; omega
    rw [calls,forward_request _ _ _ _ _ order cursor size,client,
      one p ok hi _ (by omega)]
    cases gate p hi (lower start last) q with
    | short => simp only [List.map_cons,response,ih last cursor tail]
    | fault => rfl
    | ready =>
      simp only [Query.finish_exact]
      generalize hp : Query.query (rule p) (lower start last) hi q.size = page
      obtain ⟨items,_ | c⟩ := page
      · rfl
      · have inside := Query.cursor_bounds (rule p) (lower start last) hi c q.size (by rw [hp])
        have next : ∀ x, some c = some x → start ≤ x ∧ x < hi := by
          intro x eq
          cases eq
          omega
        simp only [List.map_cons,response,ih (some c) next tail,lower,Option.elim]

/-- Compiling precedes the first public request. After each successful
    page the reference drops the returned prefix of the full denotation.
    The public client instead resumes in the unchanged original window. -/
theorem parsed_sequence {s : Source} {r : StartRule.Input}
    (g : Grid s r) (n : Nat) (stop : Last g n)
    (start hi : Int) (low : 0 ≤ start) (order : start ≤ hi) (last : Option Int)
    (cursor : ∀ c, last = some c → start ≤ c ∧ c < hi)
    (qs : List Request) (sizes : ∀ q ∈ qs, 0 < q.size ∧ q.size ≤ 65536) :
    let q := input s r n
    let lo := lower start last
    (match compile q with
      | .error e => Except.error e
      | .ok _ => Except.ok (calls (execute g n hi) start hi last qs)) =
    (match diagnosis q with
      | some e => Except.error e
      | none => Except.ok ((ZonedPages.reference (expectedPlan (ZonedHorizon.full q)) hi lo
          ((evaluate (ParsedEvaluation.full r (context s))).filter (Query.window lo hi)) qs).map
          response)) := by
  intro q lo
  have nonneg : 0 ≤ lo := by
    unfold lo
    cases last with
    | none => exact low
    | some c =>
      have := cursor c rfl
      simp [lower]; omega
  have ok := ParsedZone.valid s r g.ready n
  have built : Valid (plan s r n) :=
    ⟨ok.1,ok.2.1,ok.2.2.1,ok.2.2.2.1,ok.2.2.2.2,rfl⟩
  have eq := CalendarTraversal.pages g n stop hi lo nonneg qs
  change (match compile q with
    | .error e => Except.error e
    | .ok _ => Except.ok (client (execute g n hi) lo qs)) = _ at eq
  rw [fetch_exact,compilation q ok] at eq ⊢
  cases h : diagnosis q with
  | some e => rfl
  | none =>
    rw [h] at eq
    simp only [Except.ok.injEq] at eq
    rw [public_client _ built start hi low order last cursor qs sizes]
    exact congrArg (fun events => Except.ok (events.map response)) eq

/-- One request with arbitrary bounds, cursor and size. Validation
    precedes the work threshold, which precedes a live resolution error. -/
noncomputable def expected (p : Plan) (start hi : Int) (last : Option Int)
    (q : Request) : Response :=
  if last.any (fun c => decide (c < start ∨ hi ≤ c)) then .cursor
  else if hi < start ∨ q.size = 0 then .invalid
  else if 65537 ≤ q.size then .limit
  else match gate p hi (lower start last) q with
    | .short => .budget
    | .fault e => .fault e
    | .ready => .success (Page.page q.size ((evaluate (rule p)).filter
        (fun x => decide (start ≤ x ∧ x < hi) && last.all (fun c => decide (c < x)))))

theorem public_request (p : Plan) (ok : Valid p) (start hi : Int) (low : 0 ≤ start)
    (last : Option Int) (q : Request) :
    request (fetch p hi) start hi last q = expected p start hi last q := by
  have threshold : q.size > 65536 ↔ 65537 ≤ q.size := by omega
  cases last with
  | none =>
    have same : Query.window start hi = (fun x => decide (start ≤ x) && decide (x < hi)) := by
      funext x
      simp [Query.window]
    simp [request,expected,lower,threshold,one p ok hi start low]
    cases gate p hi start q <;> simp only [Query.finish_exact,Query.page]
    simp [same]
  | some c =>
    by_cases inside : start ≤ c ∧ c < hi
    · have same : Query.window (c+1) hi = fun x =>
          decide (start ≤ x ∧ x < hi) && decide (c < x) := by
        funext x
        apply Bool.eq_iff_iff.mpr
        simp [Query.window]
        omega
      simp [request,expected,lower,threshold,one p ok hi (c+1) (by omega),inside,
        show ¬ (c < start ∨ hi ≤ c) by omega,show ¬ hi < start by omega,
        show ¬ hi < c+1 by omega]
      cases gate p hi (c+1) q <;> simp only [Query.finish_exact,Query.page]
      simp [same]
    · simp [request,expected,inside,show c < start ∨ hi ≤ c by omega]

end Occura.ZonedWindow
