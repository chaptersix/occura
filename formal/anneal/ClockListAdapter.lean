import ClockList
import ClockAdapter

namespace Occura.ClockSelector
noncomputable section

/-- A trace records only the prefix of item calls through the first
    failure, or all successful calls in source order. -/
inductive Trace (p : Part) : List (List Byte) → Except Issue (List Nat) → Prop
  | done : Trace p [] (.ok [])
  | invalid {x xs} : Adapter p x .invalid → Trace p (x::xs) (.error .invalid)
  | leap {x xs} : Adapter p x .leap → Trace p (x::xs) (.error .leap)
  | step {x xs n rest} : Adapter p x (.value n) → Trace p xs rest →
      Trace p (x::xs) (rest.map (n :: ·))

def collect (p : Part) : List (List Nat) → Except Issue (List Nat)
  | [] => .ok []
  | x :: xs =>
    match parse p x with
    | .invalid => .error .invalid
    | .leap => .error .leap
    | .value n => (collect p xs).map (n :: ·)

theorem traceExact (p : Part) (xs : List (List Byte)) (out : Except Issue (List Nat)) :
    Trace p xs out ↔ collect p (xs.map codes) = out := by
  constructor
  · intro h
    induction h with
    | done => rfl
    | invalid a | leap a => simp [collect,(adapterExact _ _ _).mp a]
    | step a _ ih => simp [collect,(adapterExact _ _ _).mp a,ih]
  · rintro rfl
    induction xs with
    | nil => exact .done
    | cons x xs ih =>
      rw [List.map_cons,collect]
      cases h : parse p (codes x) with
      | invalid => exact .invalid ((adapterExact _ _ _).mpr h)
      | leap => exact .leap ((adapterExact _ _ _).mpr h)
      | value n => exact .step ((adapterExact _ _ _).mpr h) ih

theorem collectIssue (p : Part) (xs : List (List Nat)) (e : Issue) :
    collect p xs = .error e ↔ issue p xs = some e := by
  induction xs with
  | nil => simp [collect,issue]
  | cons x xs ih =>
    rw [collect,issue]
    cases parse p x with
    | invalid | leap => simp
    | value n => rw [← ih]; cases collect p xs <;> simp [Except.map]

theorem collectValues (p : Part) (xs : List (List Nat)) (ns : List Nat)
    (h : collect p xs = .ok ns) (n : Nat) :
    n ∈ ns ↔ n ∈ values p xs := by
  rw [membership]
  simp only [← valueExact]
  induction xs generalizing ns with
  | nil => simp [collect] at h; simp [h]
  | cons x xs ih =>
    rw [collect] at h
    cases eq : parse p x <;> rw [eq] at h
    · contradiction
    · contradiction
    cases rest : collect p xs <;> rw [rest] at h
    · contradiction
    · cases h
      simp [eq,ih _ rest,eq_comm]

theorem traceError (p : Part) (xs : List (List Byte)) (e : Issue) :
    Trace p xs (.error e) ↔ issue p (xs.map codes) = some e :=
  (traceExact p xs _).trans (collectIssue p _ e)

theorem traceValues (p : Part) (xs : List (List Byte)) (ns : List Nat)
    (h : Trace p xs (.ok ns)) (n : Nat) :
    n ∈ ns ↔ n ∈ values p (xs.map codes) :=
  collectValues p _ ns ((traceExact p xs _).mp h) n

theorem traceNormalized (p : Part) (xs : List (List Byte)) (raw sorted : List Nat)
    (h : Trace p xs (.ok raw)) (perm : sorted.Perm raw) (asc : sorted.Pairwise (· ≤ ·)) :
    collapse sorted = values p (xs.map codes) :=
  normalize p _ raw sorted (traceValues p xs raw h) perm asc

theorem splitCodes (text : List Byte) :
    (List.splitOn 44 text).map codes = List.splitOn 44 (codes text) := by
  unfold List.splitOn codes
  induction text with
  | nil => rfl
  | cons b bs ih =>
    rw [List.map_cons,List.splitOnP_cons_eq_ite_modifyHead,List.splitOnP_cons_eq_ite_modifyHead (Fin.val b)]
    have eq : (b == 44) = (b.val == 44) := by
      rfl
    simp only [eq,← ih]
    split
    · rfl
    · cases List.splitOnP (fun x : Byte => x == 44) bs <;> rfl

theorem traceSpelling (p : Part) (text : List Byte) :
    (∃ raw, Trace p (List.splitOn 44 text) (.ok raw)) ↔ spelling p (codes text) := by
  rw [← spellingExact,← splitCodes]
  simp only [traceExact]
  generalize (List.splitOn 44 text).map codes = xs
  cases h : collect p xs with
  | error e => simp [(collectIssue p xs e).mp h]
  | ok ns =>
    cases he : issue p xs with
    | none => simp
    | some e => have := (collectIssue p xs e).mpr he; simp [h] at this

#print axioms traceExact
#print axioms traceError
#print axioms traceValues
#print axioms traceNormalized
#print axioms traceSpelling
end
end Occura.ClockSelector
