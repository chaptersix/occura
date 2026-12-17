import ClockSelector

namespace Occura.ClockSelector

/-- Input after splitting a nonempty rule-part value on commas. Empty
    items remain present. The recursion stops at the first rejected item. -/
inductive Issue where
  | invalid | leap
  deriving DecidableEq

def issue (p : Part) : List (List Nat) → Option Issue
  | [] => none
  | x :: xs =>
    match parse p x with
    | .invalid => some .invalid
    | .leap => some .leap
    | .value _ => issue p xs

def validItem (p : Part) (x : List Nat) :=
  ∃ n, spells x n ∧ n ≤ limit p ∧ n ≠ 60

theorem clean (p : Part) (xs : List (List Nat)) :
    issue p xs = none ↔ ∀ x ∈ xs, validItem p x := by
  induction xs with
  | nil => simp [issue]
  | cons x xs ih =>
    simp only [List.forall_mem_cons,← ih]
    unfold validItem
    simp only [← valueExact]
    cases eq : parse p x <;> simp [issue,eq]

theorem firstError (p : Part) (xs : List (List Nat)) (e : Issue) :
    issue p xs = some e ↔ ∃ before x after, xs = before ++ x :: after ∧
      (∀ y ∈ before, validItem p y) ∧
      parse p x = (match e with | .invalid => .invalid | .leap => .leap) := by
  constructor
  · induction xs with
    | nil => simp [issue]
    | cons x xs ih =>
      rw [issue]
      cases eq : parse p x with
      | invalid => intro h; cases h; exact ⟨[],x,xs,rfl,by simp,eq⟩
      | leap => intro h; cases h; exact ⟨[],x,xs,rfl,by simp,eq⟩
      | value n =>
        intro h
        obtain ⟨a,b,c,rfl,good,bad⟩ := ih h
        exact ⟨x::a,b,c,rfl,List.forall_mem_cons.mpr
          ⟨⟨n,(valueExact p x n).mp eq⟩,good⟩,bad⟩
  · rintro ⟨a,x,b,rfl,good,bad⟩
    induction a with
    | nil => cases e <;> simp_all [issue]
    | cons y ys ih =>
      obtain ⟨⟨n,ok⟩,rest⟩ := List.forall_mem_cons.mp good
      simp [issue,(valueExact p y n).mpr ok,ih rest]

/-- Enumerate the finite value domain independently of sorting or dedup. -/
def values (p : Part) (xs : List (List Nat)) :=
  (List.range (limit p + 1)).filter fun n => xs.any fun x => decide (parse p x = .value n)

theorem ordered (p : Part) (xs : List (List Nat)) :
    (values p xs).Pairwise (· < ·) :=
  List.pairwise_lt_range.filter _

theorem membership (p : Part) (xs : List (List Nat)) (n : Nat) :
    n ∈ values p xs ↔ ∃ x ∈ xs, spells x n ∧ n ≤ limit p ∧ n ≠ 60 := by
  simp only [values,List.mem_filter,List.mem_range,List.any_eq_true,decide_eq_true_eq,valueExact]
  exact ⟨And.right,fun h => ⟨by obtain ⟨_,_,_,h,_⟩ := h; omega,h⟩⟩

/-- Keep one representative from each run of equal sorted numbers. -/
def collapse : List Nat → List Nat
  | [] => []
  | [x] => [x]
  | x::y::xs =>
    if x = y then collapse (y::xs) else x :: collapse (y::xs)

theorem collapseMem (ns : List Nat) (n : Nat) :
    n ∈ collapse ns ↔ n ∈ ns := by
  induction ns with
  | nil => simp [collapse]
  | cons x xs ih =>
    cases xs with
    | nil => simp [collapse]
    | cons y ys =>
      rw [collapse]
      split <;> simp_all

theorem collapseOrder (ns : List Nat) (h : ns.Pairwise (· ≤ ·)) :
    (collapse ns).Pairwise (· < ·) := by
  induction ns with
  | nil => simp [collapse]
  | cons x xs ih =>
    cases xs with
    | nil => simp [collapse]
    | cons y ys =>
      obtain ⟨hx,hs⟩ := List.pairwise_cons.mp h
      rw [collapse]
      split
      · exact ih hs
      · refine List.pairwise_cons.mpr ⟨?_,ih hs⟩
        intro z hz
        have xy := hx y (by simp)
        rcases List.mem_cons.mp ((collapseMem _ _).mp hz) with rfl | mem
        · omega
        · have := (List.pairwise_cons.mp hs).1 z mem
          omega

/-- Any sort meeting the order and permutation contracts suffices. -/
theorem normalize (p : Part) (xs : List (List Nat)) (raw sorted : List Nat)
    (selected : ∀ n, n ∈ raw ↔ n ∈ values p xs)
    (perm : sorted.Perm raw) (asc : sorted.Pairwise (· ≤ ·)) :
    collapse sorted = values p xs := by
  have a := collapseOrder sorted asc
  have b := ordered p xs
  apply List.Perm.eq_of_pairwise (fun _ _ _ _ h k => by omega) a b
  apply (List.perm_ext_iff_of_nodup (a.imp Nat.ne_of_lt) (b.imp Nat.ne_of_lt)).mpr
  exact fun n => (collapseMem sorted n).trans (perm.mem_iff.trans (selected n))

/-- RFC 5545 §3.3.10 requires a first item followed by zero or more
    comma-item pairs. A leading, trailing or repeated comma cannot
    represent an empty set of selectors. -/
def spelling (p : Part) (text : List Nat) :=
  ∃ parts, parts ≠ [] ∧ (∀ x ∈ parts, validItem p x) ∧
    text = [44].intercalate parts

theorem noComma (p : Part) (x : List Nat) (h : validItem p x) : 44 ∉ x := by
  obtain ⟨n,(⟨_,rfl⟩|⟨_,rfl⟩),_⟩ := h
  · simp; omega
  · simp [BasicUTC.two]; omega

theorem spellingExact (p : Part) (text : List Nat) :
    issue p (List.splitOn 44 text) = none ↔ spelling p text := by
  rw [clean]
  constructor
  · intro h
    exact ⟨_,List.splitOn_ne_nil 44 text,h,(List.intercalate_splitOn 44).symm⟩
  · rintro ⟨parts,ne,good,rfl⟩
    rw [List.splitOn_intercalate 44 (fun x hx => noComma p x (good x hx)) ne]
    exact good

/-- RFC 5545 §3.3.10. A DATE reader checks the clock grammar but
    discards the resulting axis. A valid second 60 needs no projection.
    Invalid items anywhere in the list still invalidate the input. -/
def dateAxis (p : Part) (xs : List (List Nat)) : Option (List Nat) :=
  if xs.any (fun x => decide (parse p x = .invalid)) then none else some []

theorem dateAxisExact (p : Part) (xs : List (List Nat)) :
    dateAxis p xs = some [] ↔ ∀ x ∈ xs, ∃ n, spells x n ∧ n ≤ limit p := by
  simp [dateAxis, List.any_eq_true, invalidExact]

theorem dateAxisLeap (p : Part) (xs : List (List Nat)) :
    dateAxis p xs = some [] ↔
      ∀ x ∈ xs, validItem p x ∨ (p = .second ∧ x = [54,48]) := by
  rw [dateAxisExact]
  apply forall_congr'
  intro x
  apply forall_congr'
  intro _
  have ok := not_congr (invalidExact p x)
  rw [Classical.not_not] at ok
  rw [← leapExact, ← ok]
  unfold validItem
  simp only [← valueExact]
  cases parse p x <;> simp

end Occura.ClockSelector
