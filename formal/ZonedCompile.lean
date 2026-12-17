import ZonedPages

namespace Occura.ZonedCompile
open Candidates Denotation BudgetQuery ZoneTable Pagination ZonedPages

/-- An already parsed rule with explicit dates still in local coordinates.
    The transition table and its partition index are immutable inputs. -/
structure Input where
  selectors : Selectors
  seed : Int
  positions : List Int
  bound : Bound
  stride : Int
  periods : Nat
  zone : Zone
  additions : List Int
  exclusions : List Int

def ValidInput (s : Input) : Prop :=
  0 ≤ s.seed ∧ s.seed < 315537897600 ∧ 0 < s.stride ∧
  accepted true s.zone.initial s.zone.changes ∧
  ∀ l, partition s.zone.changes l (s.zone.index l)

inductive Problem where
  | projection (e : Resolution.Error)
  | untilBeforeStart

def checked : Resolution.Result → Except Problem (List Int)
  | .error e => .error (.projection e)
  | .ok hits =>
    if hits.all (fun t => decide (0 ≤ t ∧ t < 315537897600)) then .ok hits
    else .error (.projection .outOfRange)

def indexed (z : Zone) (l : Int) :=
  checked (lookup z.gap z.fold l z.initial z.changes (z.index l))

def scanned (z : Zone) (l : Int) :=
  checked (localScan z.gap z.fold l z.initial z.changes)

theorem resolution (z : Zone) (valid : accepted true z.initial z.changes)
    (part : ∀ l, partition z.changes l (z.index l)) : indexed z = scanned z := by
  obtain ⟨a,cs,sp,_⟩ := accepted_bounds _ _ _ valid
  funext l
  unfold indexed scanned
  rw [lookup_project _ _ _ _ _ _ (part l),scan_exact _ _ _ _ _ a cs sp]

def imagesFor (z : Zone) := policyImages z.gap z.fold z.initial z.changes

def expectedPlan (s : Input) : Plan :=
  let removed := s.exclusions.flatMap (imagesFor s.zone)
  let extra := s.additions.flatMap (imagesFor s.zone)
  ⟨s.selectors, ⟨s.seed,[],s.positions,s.bound,imagesFor s.zone,
    materialize [] extra removed,materialize [] removed []⟩, s.stride,s.periods,s.zone⟩

/-- EXDATE precedes RDATE and the start is checked last. No exclusion
    hides a failing addition, even when a preceding label was skipped. -/
def gather (z : Zone) : List Int → Except Problem (List Int)
  | [] => .ok []
  | x :: xs => match indexed z x with
    | .error e => .error e
    | .ok hits => match gather z xs with
      | .error e => .error e
      | .ok rest => .ok (hits ++ rest)

def firstProblem (z : Zone) : List Int → Option Problem
  | [] => none
  | x :: xs => match scanned z x with
    | .error e => some e
    | .ok _ => firstProblem z xs

theorem collected (z : Zone) (eqLookup : indexed z = scanned z) (ls : List Int) :
    gather z ls = match firstProblem z ls with
      | some e => .error e
      | none => .ok (ls.flatMap (imagesFor z)) := by
  induction ls with
  | nil => rfl
  | cons x xs ih =>
    rw [gather,eqLookup,firstProblem,ih]
    cases h : scanned z x with
    | error e => rfl
    | ok ys =>
      have eq : imagesFor z x = ys := by
        unfold scanned checked at h
        unfold imagesFor policyImages
        split at h
        · contradiction
        · split at h <;> simp_all
      cases firstProblem z xs <;> simp [eq]

def startProblem : Bound → List Int → Option Problem
  | .utc last, t :: _ => if last < t then some .untilBeforeStart else none
  | _, _ => none

def compile (s : Input) : Except Problem Plan :=
  match gather s.zone s.exclusions with
  | .error e => .error e
  | .ok removed => match gather s.zone s.additions with
    | .error e => .error e
    | .ok additions => match indexed s.zone s.seed with
      | .error e => .error e
      | .ok start => match startProblem s.bound start with
        | some e => .error e
        | none => .ok ⟨s.selectors, ⟨s.seed,[],s.positions,s.bound,imagesFor s.zone,
            materialize [] additions removed,materialize [] removed []⟩,
            s.stride,s.periods,s.zone⟩

def diagnosis (s : Input) : Option Problem :=
  match firstProblem s.zone (s.exclusions ++ s.additions ++ [s.seed]) with
  | some e => some e
  | none => startProblem s.bound (imagesFor s.zone s.seed)

theorem append (z : Zone) (xs ys : List Int) :
    firstProblem z (xs ++ ys) = (firstProblem z xs).or (firstProblem z ys) := by
  induction xs with
  | nil => rfl
  | cons x xs ih =>
    rw [List.cons_append,firstProblem,firstProblem]
    cases scanned z x <;> simp [ih]

theorem compilation (s : Input) (ok : ValidInput s) :
    compile s = match diagnosis s with
      | some e => .error e
      | none => .ok (expectedPlan s) := by
  have eqLookup := resolution s.zone ok.2.2.2.1 ok.2.2.2.2
  rw [compile,collected _ eqLookup,collected _ eqLookup,eqLookup,diagnosis,append,append,firstProblem]
  cases firstProblem s.zone s.exclusions <;> cases firstProblem s.zone s.additions <;>
    simp [Option.or]
  cases h : scanned s.zone s.seed with
  | error e => rfl
  | ok ys =>
    have eq : imagesFor s.zone s.seed = ys := by
      unfold scanned checked at h
      unfold imagesFor policyImages
      split at h
      · contradiction
      · split at h <;> simp_all
    rw [eq]
    dsimp only [firstProblem]
    cases startProblem s.bound ys <;> rfl

/-- The reference keeps all projected explicit dates, including duplicates
    and excluded additions. Only evaluation merges them. -/
noncomputable def raw (s : Input) : Rule :=
  expand s.selectors
    ⟨s.seed,[],s.positions,s.bound,imagesFor s.zone,
      s.additions.flatMap (imagesFor s.zone),s.exclusions.flatMap (imagesFor s.zone)⟩
    s.stride s.periods

theorem same_set (s : Input) :
    evaluate (rule (expectedPlan s)) = evaluate (raw s) := by
  have l := ordered (rule (expectedPlan s))
  have r := ordered (raw s)
  apply List.Perm.eq_of_pairwise (fun _ _ _ _ _ _ => by omega) l r
  apply (List.perm_ext_iff_of_nodup (l.imp (fun h => Int.ne_of_lt h))
    (r.imp (fun h => Int.ne_of_lt h))).mpr
  intro t
  rw [exact_set,exact_set,denotes,denotes]
  have same : groups (rule (expectedPlan s)) = groups (raw s) := rfl
  have quota : limit (rule (expectedPlan s)) = limit (raw s) := rfl
  rw [same,quota]
  simp only [rule,expectedPlan,raw,expand,materialize_exact,List.not_mem_nil]
  grind

/-- Compilation errors precede requests, even with no available work.
    On success all pages, retries and query errors agree with the
    denotation built from the unmerged local specifications. -/
theorem compiled_pages (s : Input) (ok : ValidInput s) (hi lo : Int) (lower : 0 ≤ lo)
    (calls : List Request) :
    (match compile s with
      | .error e => Except.error e
      | .ok p => Except.ok (client (fetch p hi) lo calls)) =
    (match diagnosis s with
      | some e => Except.error e
      | none => Except.ok (reference (expectedPlan s) hi lo
          ((evaluate (raw s)).filter (Query.window lo hi)) calls)) := by
  have valid : Valid (expectedPlan s) :=
    ⟨ok.1,ok.2.1,ok.2.2.1,ok.2.2.2.1,ok.2.2.2.2,rfl⟩
  rw [compilation s ok]
  cases diagnosis s with
  | some e => rfl
  | none =>
    simp only [ZonedPages.sequence _ valid hi lo lower,same_set]

end Occura.ZonedCompile
