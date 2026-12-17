import Occurrences
import Relevance

namespace Occura.Page

/-- If all of a sorted prefix is present in the full answer, and every
    additional tick is later, that prefix is exactly the retained set. -/
theorem earliest (kept full : List Int)
    (hk : kept.Pairwise (· < ·)) (hf : full.Pairwise (· < ·))
    (included : ∀ t ∈ kept, t ∈ full)
    (later : ∀ t ∈ full, t ∉ kept → ∀ u ∈ kept, u < t) :
    full.take kept.length = kept := by
  induction kept generalizing full with
  | nil => simp
  | cons x xs ih =>
    cases full with
    | nil => simpa using included x (by simp)
    | cons y ys =>
      obtain ⟨a,b⟩ := List.pairwise_cons.mp hk
      obtain ⟨c,d⟩ := List.pairwise_cons.mp hf
      have xy : x = y := by
        have h := included x (by simp)
        rcases List.mem_cons.mp h with eq | mem
        · exact eq
        have lt := c x mem
        by_cases hy : y ∈ x :: xs
        · rcases List.mem_cons.mp hy with e | m
          · exact e.symm
          have := a y m
          omega
        have := later y (by simp) hy x (by simp)
        omega
      subst y
      rw [List.length_cons,List.take_succ_cons]
      congr 1
      apply ih ys b d
      · intro t ht
        have := a t ht
        exact (List.mem_cons.mp (included t (by simp [ht]))).resolve_left (by omega)
      · intro t ht hn u hu
        have := c t ht
        exact later t (by simp [ht]) (by simp [hn]; omega) u (by simp [hu])

/-- The cutoff is the largest retained tick once the set is full.
    A duplicate of that tick is harmless even at equality. -/
theorem cutoff (seen future extra excluded : List Int) (cap : Nat) (last : Int)
    (size : cap ≤ (materialize seen extra excluded).length)
    (edge : ((materialize seen extra excluded).take cap).getLast? = some last)
    (bound : ∀ t ∈ future, last ≤ t) :
    (materialize (seen ++ future) extra excluded).take cap =
      (materialize seen extra excluded).take cap := by
  let old := materialize seen extra excluded
  let kept := old.take cap
  have len : kept.length = cap := by simp [kept,old,size]
  have ord : old.Pairwise (· < ·) := materialize_strict _ _ _
  have h : kept.Pairwise (· < ·) := ord.take
  have sub (t : Int) (ht : t ∈ kept) : t ∈ old := List.mem_of_mem_take ht
  suffices eq : (materialize (seen ++ future) extra excluded).take kept.length = kept by
    rw [len] at eq
    exact eq
  apply earliest _ _ h (materialize_strict _ _ _)
  · intro t ht
    have := (materialize_exact _ _ _ _).mp (sub t ht)
    rw [materialize_exact,List.mem_append]
    grind
  intro t ht hn u hu
  by_cases was : t ∈ old
  · have split := List.take_append_drop cap old
    have order := List.pairwise_append.mp (split.symm ▸ ord :
      (old.take cap ++ old.drop cap).Pairwise (· < ·))
    have tail : t ∈ old.drop cap := by
      have mem : t ∈ old.take cap ++ old.drop cap := by rw [split]; exact was
      exact (List.mem_append.mp mem).resolve_left hn
    exact order.2.2 u hu t tail
  have next : t ∈ future := by
    unfold old at was
    rw [materialize_exact] at was
    rw [materialize_exact,List.mem_append] at ht
    grind
  obtain ⟨pre,hpre⟩ := List.getLast?_eq_some_iff.mp edge
  change kept = pre ++ [last] at hpre
  rw [hpre] at h hn hu
  have le := bound t next
  simp only [List.mem_append,List.mem_singleton] at hn hu
  have before := (List.pairwise_append.mp h).2.2
  rcases hu with hu | rfl
  · have := before u hu last (by simp)
    omega
  · omega

def page (n : Nat) (xs : List Int) :=
  (xs.take n, if n < xs.length then (xs.take n).getLast? else none)

theorem lookahead (n : Nat) (xs : List Int) :
    page n (xs.take (n+1)) = page n xs := by
  unfold page
  rw [List.take_take,List.length_take,Nat.min_eq_left (by omega : n ≤ n+1)]
  split <;> split <;> first | rfl | omega

theorem continuation (n : Nat) (xs : List Int) (cursor : Int)
    (sorted : xs.Pairwise (· < ·)) (more : (page n xs).2 = some cursor) :
    xs.filter (fun t => decide (cursor < t)) = xs.drop n ∧ xs.drop n ≠ [] := by
  unfold page at more
  dsimp only at more
  split at more
  · obtain ⟨pre,e⟩ := List.getLast?_eq_some_iff.mp more
    have full := List.take_append_drop n xs
    rw [e,List.append_assoc,List.singleton_append] at full
    have ord : (pre ++ cursor :: xs.drop n).Pairwise (· < ·) := by rw [full]; exact sorted
    have h := resume_exact pre (xs.drop n) cursor ord
    rw [full] at h
    exact ⟨h,by simp; omega⟩
  · contradiction

/-- Combine the page cutoff with the transition bound. The suffix is
    represented by all successful future images. The error assertion
    applies even to candidates that have no successful image. -/
theorem stop (seen future extra excluded : List Int) (n : Nat) (last lower maxOffset : Int)
    (size : n+1 ≤ (materialize seen extra excluded).length)
    (edge : ((materialize seen extra excluded).take (n+1)).getLast? = some last)
    (enough : last ≤ lower - maxOffset)
    (images : ∀ u ∈ future, ∃ l t a b : Int,
      lower ≤ l ∧ a ≤ maxOffset ∧ b ≤ maxOffset ∧ Transitions.possible l t a b u) :
    page n (materialize (seen ++ future) extra excluded) =
      page n (materialize seen extra excluded) ∧
    ∀ g f lo t a b l, lower ≤ l → a ≤ maxOffset → b ≤ maxOffset →
      ∃ used, Relevance.observe g f lo last t a b l = .ok (used,[]) := by
  constructor
  · have bound : ∀ u ∈ future, last ≤ u := by
      intro u hu
      obtain ⟨l,t,a,b,hl,ha,hb,h⟩ := images u hu
      exact Transitions.cutoff l t a b u last maxOffset ha hb (by omega) h
    rw [← lookahead n (materialize (seen ++ future) extra excluded),
      cutoff seen future extra excluded _ _ size edge bound,lookahead]
  · intro g f lo t a b l hl ha hb
    exact Relevance.suffix g f lo last lower maxOffset t a b l enough hl ha hb

end Occura.Page
