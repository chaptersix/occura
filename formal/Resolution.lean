import Transitions
import Denotation
import Optimization

namespace Occura.Resolution
open Transitions

inductive Gap where
  | skip | forward | backward | boundary | reject

inductive Fold where
  | earlier | later | both | skip | reject

inductive Error where
  | missing | repeated | outOfRange

abbrev Result := Except Error (List Int)

/-- Single isolated transition, with offsets a before and b from t.
    Integer coordinates have no representability limit in this layer. -/
def resolve (gap : Gap) (fold : Fold) (t a b l : Int) : Result :=
  if l-a < t then
    if l-b < t then .ok [l-a]
    else match fold with
      | .earlier => .ok [l-a]
      | .later => .ok [l-b]
      | .both => .ok [l-a,l-b]
      | .skip => .ok []
      | .reject => .error .repeated
  else if l-b < t then
    match gap with
    | .skip => .ok []
    | .forward => .ok [l-a]
    | .backward => .ok [l-b]
    | .boundary => .ok [t]
    | .reject => .error .missing
  else .ok [l-b]

theorem literal (l t a b u : Int) :
    (∃ xs, resolve .skip .both t a b l = .ok xs ∧ u ∈ xs) ↔ clock t a b u = l := by
  rw [inverse]
  unfold resolve
  split <;> split <;> simp <;> omega

/-- RFC 5545 §3.3.5 with erratum 4271. Both exceptional cases use
    the old offset. The overlap image is the least inverse. -/
theorem pre_transition (l t a b : Int) :
    resolve .forward .earlier t a b l =
      .ok [if l < t + max a b then l-a else l-b] := by
  unfold resolve
  dsimp only
  split <;> split <;> split <;> first | rfl | omega

theorem missing (g : Gap) (f : Fold) (l t a b : Int) :
    resolve g f t a b l = .error .missing ↔
      g = .reject ∧ ¬ ∃ u, clock t a b u = l := by
  rw [gap]
  unfold resolve
  cases g <;> cases f <;> split <;> split <;> simp <;> omega

theorem repeated (g : Gap) (f : Fold) (l t a b : Int) :
    resolve g f t a b l = .error .repeated ↔
      f = .reject ∧ ∃ u v, u < v ∧ clock t a b u = l ∧ clock t a b v = l := by
  rw [overlap]
  unfold resolve
  cases g <;> cases f <;> split <;> split <;> simp <;> omega

theorem ordered (g : Gap) (f : Fold) (l t a b : Int) (xs : List Int)
    (h : resolve g f t a b l = .ok xs) :
    xs.Pairwise (· < ·) ∧ xs.length ≤ 2 ∧ ∀ u ∈ xs, possible l t a b u := by
  unfold resolve at h
  split at h <;> split at h
  · cases h; simp [possible]
  · cases f <;> cases h <;> simp [possible] <;> omega
  · cases g <;> cases h <;> simp [possible] <;> omega
  · cases h; simp [possible]

/-- Resolve candidates in nominal order. The caller supplies the candidates
    whose errors are relevant to this observation. A skipped time consumes
    no quota. Once the quota is met the suffix is never inspected. -/
def collect (project : Int → Result) : List Int → Nat → Result
  | [], _ => .ok []
  | _ :: _, 0 => .ok []
  | x :: xs, n+1 =>
    match project x with
    | .error e => .error e
    | .ok [] => collect project xs (n+1)
    | .ok (t :: ts) =>
      match collect project xs n with
      | .error e => .error e
      | .ok rest => .ok (t :: (ts ++ rest))

theorem successful (project : Int → Result) (images : Int → List Int)
    (xs : List Int) (n : Nat) (h : ∀ x ∈ xs, project x = .ok (images x)) :
    collect project xs n =
      .ok (((Denotation.survivors (xs.map images)).take n).flatten) := by
  induction xs generalizing n with
  | nil => simp [collect,Denotation.survivors]
  | cons x xs ih =>
    obtain ⟨hx,hr⟩ := List.forall_mem_cons.mp h
    cases n with
    | zero => simp [collect]
    | succ n =>
      rw [collect,hx]
      cases eq : images x <;> simp [eq,ih _ hr,Denotation.survivors]

/-- The first error is observable precisely when the preceding successful
    candidates have not consumed COUNT. -/
theorem first_error (project : Int → Result) (images : Int → List Int)
    (past : List Int) (x : Int) (rest : List Int) (n : Nat) (e : Error)
    (h : ∀ y ∈ past, project y = .ok (images y)) (bad : project x = .error e) :
    collect project (past ++ x :: rest) n = .error e ↔
      (Denotation.survivors (past.map images)).length < n := by
  induction past generalizing n with
  | nil => cases n <;> simp [collect,bad,Denotation.survivors]
  | cons y ys ih =>
    obtain ⟨hy,hr⟩ := List.forall_mem_cons.mp h
    cases n with
    | zero => simp [collect]
    | succ n =>
      rw [List.cons_append,collect,hy]
      cases eq : images y with
      | nil => simpa [Denotation.survivors,eq] using ih (n+1) hr
      | cons t ts =>
        have p := ih n hr
        cases c : collect project (ys ++ x :: rest) n <;>
          simp [c,eq,Denotation.survivors] at p ⊢ <;> exact p

/-- A COUNT of one or two selects local labels before clock inversion.
    The two earlier images precede both later images. The oracle used
    by collector_fold specializes the new offset to zero. -/
def foldNext (old new a b cursor : Int) (two : Bool) : Option Int :=
  if cursor < a-old then some (a-old)
  else if two ∧ cursor < b-old then some (b-old)
  else if cursor < a-new then some (a-new)
  else if two ∧ cursor < b-new then some (b-new)
  else none

theorem fold_successor (atTick old new a b cursor : Int) (two : Bool)
    (start : atTick + new ≤ a) (ordered : a < b) (finish : b < atTick + old) :
    Optimization.answers
      (fun u => clock atTick old new u = a ∨ (two ∧ clock atTick old new u = b))
      cursor (foldNext old new a b cursor two) := by
  unfold foldNext
  cases two <;> simp only [Bool.false_eq_true, false_and, ↓reduceIte, true_and] <;>
    repeat' split
  all_goals
    simp only [Optimization.answers, IsNext, Exhausted, inverse, or_false]
    grind

/-- Under literal-clock resolution each UTC instant has exactly one local
    label. A skipped label contributes no image and a fold contributes two. -/
def literalImages (t a b l : Int) : List Int :=
  match resolve .skip .both t a b l with
  | .ok hits => hits
  | .error _ => []

theorem literal_total (t a b l : Int) :
    resolve .skip .both t a b l = .ok (literalImages t a b l) := by
  unfold literalImages resolve
  split <;> split <;> rfl

theorem literal_membership (t a b u : Int) (labels : List Int) :
    u ∈ labels.flatMap (literalImages t a b) ↔ clock t a b u ∈ labels := by
  have image (l : Int) : u ∈ literalImages t a b l ↔ clock t a b u = l := by
    rw [← literal l t a b u, literal_total]
    simp
  simp [List.mem_flatMap, image]

/-- Project both lists before set difference. The result agrees with
    testing membership in local coordinates for any finite input. -/
theorem literal_explicit (t a b cursor : Int) (work : Nat) (inc exc : List Int) :
    explicitSpec (fun u => clock t a b u ∈ inc ∧ clock t a b u ∉ exc) cursor work
      (explicitNext (inc.flatMap (literalImages t a b))
        (exc.flatMap (literalImages t a b)) cursor work) := by
  simpa only [literal_membership] using explicit_correct
    (inc.flatMap (literalImages t a b)) (exc.flatMap (literalImages t a b)) cursor work

def repeatedNext (a b l removed cursor : Int) (work : Nat) :=
  if removed = l then ExplicitResult.knownEmpty
  else if l-b ≤ cursor then ExplicitResult.exhausted
  else if work = 0 then ExplicitResult.budget
  else if cursor < l-a then ExplicitResult.atTick (l-a)
  else ExplicitResult.atTick (l-b)

theorem repeated_exact (t a b l removed cursor : Int) (work : Nat)
    (left : t+b ≤ l) (right : l < t+a) :
    repeatedNext a b l removed cursor work =
      explicitNext ([l,l].flatMap (literalImages t a b))
        ([removed].flatMap (literalImages t a b)) cursor work := by
  apply explicit_unique _ (literal_explicit _ _ _ _ _ _ _)
  have other (u : Int) : (clock t a b u ∈ [l,l] ∧ clock t a b u ∉ [removed]) ↔
      (u = l-a ∨ u = l-b) ∧ removed ≠ l := by
    simp only [List.mem_cons, List.not_mem_nil, or_false, or_self]
    have := inverse l t a b u
    grind
  simp only [other, repeatedNext]
  repeat' split
  all_goals simp only [explicitSpec, IsNext, Exhausted] <;> try grind
  all_goals constructor
  all_goals first | grind | exact ⟨l-b, by grind⟩

end Occura.Resolution
