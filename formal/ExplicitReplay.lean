import ZonedExplicit

namespace Occura.ExplicitReplay
open ZoneTable ZonedPages ZonedCompile ZonedExplicit

/-- A gap on January 2 and a fold on January 5 of civil year one.
    Each offset change is 30 minutes. -/
def fixture (gap : Resolution.Gap) (fold : Resolution.Fold)
    (dropStart dropFold : Bool) : Dates :=
  let changes := [Change.mk 86400 1800, Change.mk 345600 0]
  let idx := fun l => if l < 172800 then 0 else if l < 432000 then 1 else 2
  ⟨⟨gap,fold,0,changes,idx⟩,some 87300,[346500,346500],
    (if dropStart then [87300] else []) ++ (if dropFold then [346500] else [])⟩

theorem acceptedFixture (g : Resolution.Gap) (f : Resolution.Fold) (a b : Bool) :
    Accepted (fixture g f a b) := by
  constructor
  · change accepted true 0 [⟨86400,1800⟩,⟨345600,0⟩]
    unfold accepted
    decide
  intro l
  simp only [fixture,partition,List.length_cons,List.length_nil]
  constructor
  · split <;> first | decide | split <;> decide
  intro j c h
  match j with
  | 0 | 1 =>
    simp at h
    subst c
    dsimp only
    split <;> first | omega | split <;> omega
  | _+2 => simp at h

abbrev Trace := List (ExplicitResult × Option Bool)

def probes : List (Int × Nat) :=
  [85499,85500,86400,87300,344700,346500].flatMap fun t => [(t,0),(t,1)]

def observe (s : Dates) : Except ZonedCompile.Problem Trace :=
  match compileDates s with
  | .error e => .error e
  | .ok xs => .ok (probes.map fun (t,w) => (nextFrom xs t w,member xs t w))

def validTrace (s : Dates) (observed : Except ZonedCompile.Problem Trace) : Prop :=
  match observed with
  | .error e => fault s = some e
  | .ok results => fault s = none ∧ results.length = probes.length ∧
    ∀ (i : Nat) t w answer hit, probes[i]? = some (t,w) → results[i]? = some (answer,hit) →
      explicitSpec (ZonedExplicit.denotes s) t w answer ∧
      (hit = some false ↔ ¬ ZonedExplicit.denotes s t) ∧
      (hit = some true ↔ ZonedExplicit.denotes s t ∧ 0 < w) ∧
      (hit = none ↔ ZonedExplicit.denotes s t ∧ w = 0)

theorem replay (g : Resolution.Gap) (f : Resolution.Fold) (a b : Bool)
    (record : Except ZonedCompile.Problem Trace)
    (eq : observe (fixture g f a b) = record) :
    validTrace (fixture g f a b) record := by
  subst record
  let s := fixture g f a b
  have ok := acceptedFixture g f a b
  have next := ZonedExplicit.successor s ok
  have mem := membership s ok
  change validTrace s (observe s)
  unfold observe
  cases h : compileDates s with
  | error e =>
    have spec := next 0 0
    rw [h] at spec
    exact spec
  | ok xs =>
    have spec := next 0 0
    rw [h] at spec
    refine ⟨spec.1,List.length_map _,?_⟩
    intro i t w answer hit probe result
    simp [List.getElem?_map,probe] at result
    obtain ⟨rfl,rfl⟩ := result
    have n := next t w
    have m := mem t w
    rw [h] at n m
    exact ⟨(n.2 _).mp rfl,m.2⟩


/-- A sorted witness lets the kernel check the finite set without
    reducing the internal well-founded recursion of mergeSort. -/
theorem witness (g : Resolution.Gap) (f : Resolution.Fold) (a b : Bool)
    (xs : List Int) (record : Trace)
    (clean : fault (fixture g f a b) = none)
    (strict : xs.Pairwise (· < ·))
    (keys : let s := fixture g f a b
            let labels := (yes s).filter (fun t => !(no s).contains t)
            labels.all xs.contains = true ∧ xs.all labels.contains = true)
    (eq : probes.map (fun (t,w) => (nextFrom xs t w, member xs t w)) = record) :
    validTrace (fixture g f a b) (.ok record) := by
  let s := fixture g f a b
  have sorted := materialize_strict [] (yes s) (no s)
  have same : materialize [] (yes s) (no s) = xs := by
    apply List.Perm.eq_of_pairwise (fun _ _ _ _ _ _ => by omega) sorted strict
    apply (List.perm_ext_iff_of_nodup (sorted.imp (fun h => Int.ne_of_lt h))
      (strict.imp (fun h => Int.ne_of_lt h))).mpr
    intro t
    rw [materialize_exact]
    change (let labels := (yes s).filter (fun t => !(no s).contains t)
            labels.all xs.contains = true ∧ xs.all labels.contains = true) at keys
    simp [List.all_eq_true] at keys
    simp
    grind
  apply replay
  unfold observe
  rw [ZonedExplicit.compilation _ (acceptedFixture g f a b),clean]
  unfold s at same
  rw [same]
  exact congrArg Except.ok eq
end Occura.ExplicitReplay
