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

end Occura.Pagination
