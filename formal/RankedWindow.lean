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

/-- Keep the original window throughout. A short budget retries the same
    public cursor. Only a terminal success completes the sequence. -/
def publicRun (fetch : Fetch) (start hi : Int) (last : Option Int) :
    List Request → Option (List Int)
  | [] => none
  | q :: qs =>
    match request fetch start hi last q with
    | .budget => publicRun fetch start hi last qs
    | .success (xs,none) => some xs
    | .success (xs,some c) => (publicRun fetch start hi (some c) qs).map (xs ++ ·)
    | _ => none

theorem forward_request (fetch : Fetch) (start hi : Int) (last : Option Int) (q : Request)
    (order : start ≤ hi) (cursor : ∀ c, last = some c → start ≤ c ∧ c < hi)
    (size : 0 < q.size ∧ q.size ≤ 65536) : request fetch start hi last q =
    match fetch (lower start last) q with
    | .failure e => Response.fault e
    | .budget => .budget
    | .done hits => .success (Query.finish q.size hits) := by
  have small : ¬ q.size > 65536 := by omega
  cases last with
  | none => simp [request,lower,Int.not_lt.mpr order,Nat.ne_of_gt size.1,small]
  | some c =>
    have inside := cursor c rfl
    simp [request,lower,inside,show ¬ hi < c+1 by omega,Nat.ne_of_gt size.1,small]

theorem retry (fetch : Fetch) (cost : Int → Nat → Nat) (r : Rule) (start hi : Int)
    (ok : contract fetch cost r hi) (order : start ≤ hi) (last : Option Int)
    (cursor : ∀ c, last = some c → start ≤ c ∧ c < hi)
    (calls : List Request) (valid : ∀ q ∈ calls, 0 < q.size ∧ q.size ≤ 65536) :
    publicRun fetch start hi last calls = run fetch (lower start last) calls := by
  induction calls generalizing last with
  | nil => rfl
  | cons q qs ih =>
    have size := valid q (by simp)
    have tail : ∀ p ∈ qs, 0 < p.size ∧ p.size ≤ 65536 :=
      fun p h => valid p (by simp [h])
    have bounds : start ≤ lower start last ∧ lower start last ≤ hi := by
      cases last with
      | none => exact ⟨Int.le_refl _,order⟩
      | some c =>
        have := cursor c rfl
        simp [lower]; omega
    rw [publicRun,forward_request fetch start hi last q order cursor size,run,ok]
    by_cases short : q.work < cost (lower start last) q.size
    · rw [ite_eq_left short]
      exact ih last cursor tail
    · rw [ite_eq_right short]
      simp only [Query.finish_exact]
      generalize hp : Query.query r (lower start last) hi q.size = page
      obtain ⟨items,_ | c⟩ := page
      · rfl
      · have inside := Query.cursor_bounds r (lower start last) hi c q.size (by rw [hp])
        have next : ∀ x, some c = some x → start ≤ x ∧ x < hi := by
          intro x eq
          cases eq
          omega
        simp only [ih (some c) next tail,lower,Option.elim]

/-- Start with between or a valid resume. Completion depends on work
    and capacity at each reached cursor, including the empty suffix. -/
theorem decoded_sequence (s : Source) (seed : Int) (add drop : List Int) (r : StartRule.Input)
    (decoded : decode s = some (seed,add,drop))
    (parsed : StartRule.accepted .utc seed s.rule r)
    (fixed : 0 < Ranked.width r.fields.freq) (dispatch : plain (indexedFields r) = true)
    (start hi : Int) (endOk : hi ≤ 315537897600) (order : start ≤ hi) (last : Option Int)
    (cursor : ∀ c, last = some c → start ≤ c ∧ c < hi)
    (calls : List Request) (valid : ∀ q ∈ calls, 0 < q.size ∧ q.size ≤ 65536) (ys : List Int) :
    let lo := lower start last
    let xs := (evaluate (full r (utc add drop))).filter (Query.window lo hi)
    publicRun (fun l q => (compiled r add drop hi l q.size).fetch q.work)
      start hi last calls = some ys ↔
      covers (fun l n => (compiled r add drop hi l n).cost) lo xs calls ∧ ys = xs := by
  intro lo xs
  have domain := ((decode_exact _ _ _ _).mp decoded).1.1
  have p : Plan r := ⟨seed,s.rule,parsed,domain,fixed,dispatch⟩
  have ok := parsed_contract p (extra add drop) (removed drop) hi endOk
  unfold compiled
  rw [retry _ _ _ _ _ ok order last cursor calls valid]
  exact RankedDates.pages s seed add drop r decoded parsed fixed dispatch hi lo endOk calls
    (fun q h => (valid q h).1) ys

/-- Preserve every response, including a failed resume. Both attempts
    use the cursor from the first page and the original bounds. -/
def retryTrace (fetch : Fetch) (start hi : Int) (size : Nat) : List Response :=
  let first := request fetch start hi none ⟨1,2⟩
  match first with
  | .success (_,some c) =>
    [first, request fetch start hi (some c) ⟨1,0⟩, request fetch start hi (some c) ⟨size,1⟩]
  | _ => [first]

noncomputable def suffixTrace (seed last add hi : Int) (size : Nat) :=
  retryTrace (fun lo q =>
    (grid .secondly 0 1 (suffixRule seed last add) hi lo q.size).fetch q.work) last hi size

theorem suffix_retry (seed last add hi : Int) (size : Nat)
    (low : 0 ≤ seed) (prior : seed ≤ last) (later : last < add)
    (inside : add < hi) (high : hi < 315537897600) (valid : 0 < size ∧ size ≤ 65536) :
    suffixTrace seed last add hi size =
      [.success ([last],some last), .budget, .success ([add],none)] := by
  have first := suffix_result seed last add hi 1 2 false low prior later inside high (by decide)
  have short := suffix_result seed last add hi 1 0 true low prior later inside high (by decide)
  have paid := suffix_result seed last add hi size 1 true low prior later inside high valid.1
  simp only [Bool.false_eq_true,ite_false,ite_true] at first short paid
  simp [suffixTrace,retryTrace,request,first,short,paid,Query.finish,
    show last < hi by omega, show ¬ hi < last by omega, show ¬ hi < last+1 by omega,
    show ¬ size < 1 by omega, show size ≠ 0 by omega, show ¬ size > 65536 by omega]

end Occura.RankedWindow
