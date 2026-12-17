import ZonedCompile

namespace Occura.ZonedExplicit
open ZoneTable ZonedPages ZonedCompile Pagination

structure Dates where
  zone : Zone
  start : Option Int
  additions : List Int
  exclusions : List Int

def Accepted (s : Dates) :=
  accepted true s.zone.initial s.zone.changes ∧
  ∀ l, partition s.zone.changes l (s.zone.index l)

/-- Explicit plans insert the start after resolving all additions. -/
def included (s : Dates) := s.additions ++ s.start.toList

def fault (s : Dates) := firstProblem s.zone (s.exclusions ++ included s)

def yes (s : Dates) := (included s).flatMap (imagesFor s.zone)
def no (s : Dates) := s.exclusions.flatMap (imagesFor s.zone)

def denotes (s : Dates) (t : Int) :=
  (∃ l ∈ included s, t ∈ imagesFor s.zone l) ∧
  ¬ ∃ l ∈ s.exclusions, t ∈ imagesFor s.zone l

def compileDates (s : Dates) : Except ZonedCompile.Problem (List Int) :=
  match gather s.zone s.exclusions with
  | .error e => .error e
  | .ok removed => match gather s.zone (included s) with
    | .error e => .error e
    | .ok hits => .ok (materialize [] hits removed)

theorem compilation (s : Dates) (ok : Accepted s) :
    compileDates s = match fault s with
      | some e => .error e
      | none => .ok (materialize [] (yes s) (no s)) := by
  have eq := resolution s.zone ok.1 ok.2
  rw [compileDates,collected _ eq,collected _ eq,fault,ZonedCompile.append]
  cases firstProblem s.zone s.exclusions <;> cases firstProblem s.zone (included s) <;> rfl

theorem exact_dates (s : Dates) (t : Int) :
    t ∈ materialize [] (yes s) (no s) ↔ denotes s t := by
  simp [materialize_exact,yes,no,denotes,List.mem_flatMap]

def nextFrom (xs : List Int) (cursor : Int) (work : Nat) : ExplicitResult :=
  if xs = [] then .knownEmpty
  else match xs.filter (fun t => decide (cursor < t)) with
    | [] => .exhausted
    | t :: _ => if work = 0 then .budget else .atTick t

/-- All four classifications, including zero budget at an empty suffix. -/
theorem successor (s : Dates) (ok : Accepted s) (cursor : Int) (work : Nat) :
    (match compileDates s with
      | .error e => fault s = some e
      | .ok xs => fault s = none ∧
        ∀ answer, nextFrom xs cursor work = answer ↔ explicitSpec (denotes s) cursor work answer) := by
  rw [compilation s ok]
  cases fault s with
  | some e => rfl
  | none =>
    have eq : denotes s = (fun t => t ∈ yes s ∧ t ∉ no s) := by
      funext t
      simp [denotes,yes,no,List.mem_flatMap]
    have h := explicit_correct (yes s) (no s) cursor work
    rw [← eq] at h
    refine ⟨rfl,fun answer => ⟨?_,fun spec => explicit_unique h spec⟩⟩
    rintro rfl
    exact h

def member (xs : List Int) (t : Int) (work : Nat) : Option Bool :=
  match (xs.filter (Query.window t (t+1))).take 1 with
  | [] => some false
  | _ :: _ => if work = 0 then none else some true

theorem membership (s : Dates) (ok : Accepted s) (t : Int) (work : Nat) :
    (match compileDates s with
      | .error e => fault s = some e
      | .ok xs => fault s = none ∧
        (member xs t work = some false ↔ ¬ denotes s t) ∧
        (member xs t work = some true ↔ denotes s t ∧ 0 < work) ∧
        (member xs t work = none ↔ denotes s t ∧ work = 0)) := by
  rw [compilation s ok]
  cases fault s with
  | some e => rfl
  | none =>
    let xs := materialize [] (yes s) (no s)
    have anyHit : xs.filter (Query.window t (t+1)) ≠ [] ↔ denotes s t := by
      rw [← exact_dates,Ne,List.filter_eq_nil_iff]
      simp only [Query.window,xs]
      grind
    refine ⟨rfl,?_⟩
    change (member xs _ _ = _ ↔ _) ∧ _
    simp only [← anyHit,member]
    cases xs.filter (Query.window t (t+1)) <;> cases work <;> simp

def fetchDates (xs : List Int) (hi : Int) : Fetch := fun lo q =>
  let hits := (xs.filter (Query.window lo hi)).take (q.size+1)
  if q.work < hits.length then .budget else .done hits

theorem pages (s : Dates) (ok : Accepted s) (hi lo : Int) (calls : List Request)
    (valid : ∀ q ∈ calls, 0 < q.size) (ys : List Int) :
    (match compileDates s with
      | .error e => fault s = some e
      | .ok xs => fault s = none ∧
        (run (fetchDates xs hi) lo calls = some ys ↔
          covers (fun lower n => ((xs.filter (Query.window lower hi)).take (n+1)).length)
            lo (xs.filter (Query.window lo hi)) calls ∧ ys = xs.filter (Query.window lo hi)) ∧
        ∀ t, t ∈ xs ↔ denotes s t) := by
  rw [compilation s ok]
  cases fault s with
  | some e => rfl
  | none => exact ⟨rfl,explicit_pages (yes s) (no s) hi lo calls valid ys,exact_dates s⟩

end Occura.ZonedExplicit
