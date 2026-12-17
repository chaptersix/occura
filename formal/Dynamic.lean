import Window

namespace Occura.Dynamic
open Candidates Denotation Series

/-- Later groups cannot displace earlier groups from a COUNT quota. -/
theorem append (keep : Int → Bool) (past future : List (List Int)) (n : Nat) :
    ∃ tail, scan keep (past ++ future) n = scan keep past n ++ tail ∧
      ∀ t ∈ tail, ∃ g ∈ future, t ∈ g := by
  induction past generalizing n with
  | nil =>
    refine ⟨scan keep future n,by simp [scan],?_⟩
    intro t ht
    rw [scan_exact] at ht
    obtain ⟨g,hg,h⟩ := List.mem_flatten.mp (List.mem_filter.mp ht).1
    exact ⟨g,(List.mem_filter.mp (List.mem_of_mem_take hg)).1,h⟩
  | cons g gs ih =>
    cases g with
    | nil => simpa [scan] using ih n
    | cons x xs =>
      cases n with
      | zero => exact ⟨[],by simp [scan],by simp⟩
      | succ n =>
        obtain ⟨tail,e,h⟩ := ih n
        exact ⟨tail,by simp [scan,e],h⟩

def hits (r : Rule) (lo hi : Int) := scan (Query.window lo hi) (groups r) (limit r)

theorem grow (r : Selectors) (base : Rule) (step lo hi maxOffset last : Int) (i : Nat)
    (bounded : ∀ x, ∀ t ∈ base.resolve x, x - maxOffset ≤ t)
    (stop : last ≤ (bounds r base.seed step i).1 - maxOffset) :
    ∃ tail, hits (expand r base step (i+1)) lo hi = hits (expand r base step i) lo hi ++ tail ∧
      ∀ t ∈ tail, last ≤ t := by
  let old := expand r base step i
  let new := expand r base step (i+1)
  let extra := (select base.positions (period r base.seed step i)).map (image base)
  have eq : groups new = groups old ++ extra := by
    simp only [groups,new,old,expand,List.range_succ,List.map_append,List.map_cons,
      List.map_nil,List.flatMap_append,List.flatMap_cons,List.flatMap_nil,List.append_nil]
    rfl
  let keep := Query.window lo hi
  have past : scan keep (groups old) (limit new) = hits old lo hi := by
    unfold hits limit
    change scan keep (groups old) (match base.bound with
        | .count n => n | _ => (groups new).length) =
      scan keep (groups old) (match base.bound with
        | .count n => n | _ => (groups old).length)
    cases base.bound <;> dsimp only <;> first | rfl |
      exact Window.unlimited _ _ _ (by rw [eq,List.length_append]; omega)
  obtain ⟨tail,e,h⟩ := append keep (groups old) extra (limit new)
  rw [← eq,past] at e
  refine ⟨tail,e,?_⟩
  intro t ht
  obtain ⟨g,hg,mem⟩ := h t ht
  obtain ⟨x,hx,rfl⟩ := List.mem_map.mp hg
  exact Window.outside r base step last maxOffset i bounded stop x hx t mem

theorem retained (r : Rule) (lo hi : Int) (cap : Nat) :
    Query.collect r (Query.window lo hi) cap =
    (materialize (hits r lo hi) (r.additions.filter (Query.window lo hi)) r.exclusions).take cap := by
  rw [Query.bounded,← Query.filtered]
  rfl

/-- If the actual retained set is full and the next period cannot
    improve its last entry, no later expansion changes any retained tick.
    Use cap one for next, or the page size plus one for lookahead. -/
theorem stop (r : Selectors) (base : Rule) (step lo hi maxOffset last : Int)
    (positive : 0 < step) (n m cap : Nat) (more : n ≤ m)
    (bounded : ∀ x, ∀ t ∈ base.resolve x, x - maxOffset ≤ t)
    (enough : last ≤ (bounds r base.seed step n).1 - maxOffset)
    (full : (Query.collect (expand r base step n) (Query.window lo hi) cap).length = cap)
    (edge : (Query.collect (expand r base step n) (Query.window lo hi) cap).getLast? = some last) :
    Query.collect (expand r base step m) (Query.window lo hi) cap =
      Query.collect (expand r base step n) (Query.window lo hi) cap := by
  induction more with
  | refl => rfl
  | @step i le ih =>
    have start := Window.starts r base.seed step n i positive le
    obtain ⟨tail,e,bound⟩ := grow r base step lo hi maxOffset last i bounded (by omega)
    rw [← ih] at full edge ⊢
    rw [retained,List.length_take] at full
    rw [retained] at edge
    rw [retained,retained,e]
    exact Page.cutoff _ tail ((expand r base step i).additions.filter (Query.window lo hi))
      (expand r base step i).exclusions cap last (by omega) edge bound

theorem full_page (r : Selectors) (base : Rule) (step lo hi maxOffset last : Int)
    (positive : 0 < step) (n m items : Nat) (more : n ≤ m)
    (bounded : ∀ x, ∀ t ∈ base.resolve x, x - maxOffset ≤ t)
    (enough : last ≤ (bounds r base.seed step n).1 - maxOffset)
    (full : (Query.collect (expand r base step n) (Query.window lo hi) (items+1)).length = items+1)
    (edge : (Query.collect (expand r base step n) (Query.window lo hi) (items+1)).getLast? = some last) :
    Query.query (expand r base step n) lo hi items =
      Page.page items ((evaluate (expand r base step m)).filter (Query.window lo hi)) := by
  rw [← Query.page]
  unfold Query.query
  rw [stop r base step lo hi maxOffset last positive n m _ more bounded enough full edge]

end Occura.Dynamic
