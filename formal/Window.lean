import Horizon

namespace Occura.Window
open Candidates Denotation Civil Series

theorem months (a b : Int) (le : a ≤ b) : monthStart a ≤ monthStart b := by
  let y := a / 12 + 1
  let z := b / 12 + 1
  let m := (a % 12).toNat + 1
  let n := (b % 12).toNat + 1
  change (jan y + before y m)*86400 ≤ (jan z + before z n)*86400
  by_cases same : y = z
  · have h := monotone z (show m ≤ n by unfold m n; unfold y z at same; omega)
    rw [same]
    omega
  have bound := monotone y (show m ≤ 13 by unfold m; omega)
  have next := jan_mono (y+1) z (by unfold y z at *; omega)
  have := total y
  omega

theorem starts (r : Selectors) (seed step : Int) (n m : Nat)
    (positive : 0 < step) (more : n ≤ m) :
    (bounds r seed step n).1 ≤ (bounds r seed step m).1 := by
  have h := Int.mul_le_mul_of_nonneg_left (show (n : Int) ≤ m by omega)
    (show 0 ≤ step by omega)
  unfold bounds
  cases civil (seed / 86400) with
  | mk y date =>
    obtain ⟨month,day⟩ := date
    cases r.freq <;> dsimp only
    · omega
    · omega
    · omega
    · omega
    · omega
    · apply months; omega
    · have := jan_mono (y+step*n) (y+step*m) (by omega)
      omega

theorem silent (keep : Int → Bool) (past future : List (List Int)) (n : Nat)
    (hidden : ∀ g ∈ future, ∀ t ∈ g, keep t = false) :
    scan keep (past ++ future) n = scan keep past n := by
  induction past generalizing n with
  | nil =>
    rw [List.nil_append,scan_exact,scan]
    apply List.filter_eq_nil_iff.mpr
    intro t ht
    obtain ⟨g,hg,h⟩ := List.mem_flatten.mp ht
    simp [hidden g (List.mem_filter.mp (List.mem_of_mem_take hg)).1 t h]
  | cons g gs ih =>
    cases g with
    | nil => simpa [scan] using ih n
    | cons t ts => cases n <;> simp [scan,ih]

theorem unlimited (keep : Int → Bool) (gs : List (List Int)) (n : Nat)
    (large : gs.length ≤ n) :
    scan keep gs n = scan keep gs gs.length := by
  have h := List.length_filter_le (fun g : List Int => !g.isEmpty) gs
  rw [scan_exact,scan_exact,List.take_of_length_le (Nat.le_trans h large),
    List.take_of_length_le h]

/-- A maximum offset must cover every successful policy image,
    including shifted gaps and transition snaps. -/
theorem outside (r : Selectors) (base : Rule) (step hi maxOffset : Int) (i : Nat)
    (bounded : ∀ x, ∀ t ∈ base.resolve x, x - maxOffset ≤ t)
    (stop : hi ≤ (bounds r base.seed step i).1 - maxOffset)
    (x : Int) (hx : x ∈ select base.positions (period r base.seed step i))
    (t : Int) (ht : t ∈ image base x) : hi ≤ t := by
  obtain ⟨j,hj,_⟩ := (selected _ _ _).mp hx
  have mem := List.mem_of_getElem? hj
  have low := (complete_period _ _ _ _ _).mp mem
  have hit : t ∈ base.resolve x := by
    unfold image at ht
    split at ht
    · contradiction
    cases e : base.bound <;> simp [e] at ht <;> grind
  have := bounded x t hit
  omega

theorem extend (r : Selectors) (base : Rule) (step lo hi maxOffset : Int) (i : Nat)
    (bounded : ∀ x, ∀ t ∈ base.resolve x, x - maxOffset ≤ t)
    (stop : hi ≤ (bounds r base.seed step i).1 - maxOffset) :
    let keep := Query.window lo hi
    let old := expand r base step i
    let new := expand r base step (i+1)
    scan keep (groups new) (limit new) = scan keep (groups old) (limit old) := by
  intro keep old new
  let extra := (select base.positions (period r base.seed step i)).map (image base)
  have eq : groups new = groups old ++ extra := by
    simp only [groups,new,old,expand,List.range_succ,List.map_append,List.map_cons,
      List.map_nil,List.flatMap_append,List.flatMap_cons,List.flatMap_nil,List.append_nil]
    rfl
  have hidden : ∀ g ∈ extra, ∀ t ∈ g, keep t = false := by
    intro g hg t ht
    obtain ⟨x,hx,rfl⟩ := List.mem_map.mp hg
    have := outside r base step hi maxOffset i bounded stop x hx t ht
    simp [keep,Query.window]; omega
  rw [eq,silent keep _ _ _ hidden]
  unfold limit
  change scan keep (groups old) (match base.bound with
      | .count n => n | _ => (groups new).length) =
    scan keep (groups old) (match base.bound with
      | .count n => n | _ => (groups old).length)
  cases base.bound <;> dsimp only <;> first | rfl | exact unlimited _ _ _ (by rw [eq,List.length_append]; omega)

/-- Stop at the first period whose earliest possible projection lies
    outside the window. All later expansions give the identical page. -/
theorem page (r : Selectors) (base : Rule) (step lo hi maxOffset : Int)
    (positive : 0 < step) (n m items : Nat) (more : n ≤ m)
    (bounded : ∀ x, ∀ t ∈ base.resolve x, x - maxOffset ≤ t)
    (stop : hi ≤ (bounds r base.seed step n).1 - maxOffset) :
    Query.query (expand r base step m) lo hi items =
      Query.query (expand r base step n) lo hi items := by
  induction more with
  | refl => rfl
  | @step k le ih =>
    have start := starts r base.seed step n _ positive le
    have eq := extend r base step lo hi maxOffset k bounded (by omega)
    rw [← ih]
    unfold Query.query Query.collect
    rw [eq]
    rfl

end Occura.Window
