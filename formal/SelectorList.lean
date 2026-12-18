import WeekdayToken
import Normalization

namespace Occura.SelectorList
open SelectorToken Normalization

abbrev Token := List Nat
variable {α : Type}

/-- The first failed item prevents any partial table from escaping. -/
theorem first_failure (read : Token → Option α) (xs : List Token) :
    xs.mapM read = none ↔ ∃ pre bad rest, xs = pre ++ bad :: rest ∧
      (∀ t ∈ pre, read t ≠ none) ∧ read bad = none := by
  constructor
  · induction xs with
    | nil => simp
    | cons t ts ih =>
      cases h : read t with
      | none => exact fun _ => ⟨[],t,ts,rfl,by simp,h⟩
      | some v =>
        intro fail
        have tail : ts.mapM read = none := by
          cases e : ts.mapM read <;> simp_all
        obtain ⟨pre,bad,rest,rfl,good,failed⟩ := ih tail
        exact ⟨t::pre,bad,rest,rfl,List.forall_mem_cons.mpr ⟨by simp [h],good⟩,failed⟩
  · rintro ⟨pre,bad,rest,rfl,_,fail⟩
    rw [List.mapM_append,List.mapM_cons,fail]
    cases pre.mapM read <;> rfl

theorem table (read : Token → Option α) (xs : List Token) (raw : List α)
    (ok : xs.mapM read = some raw) :
    ∀ x, x ∈ raw ↔ ∃ t ∈ xs, read t = some x := by
  induction xs generalizing raw with
  | nil => simp at ok; simp [ok]
  | cons t ts ih =>
    cases h : read t <;> cases e : ts.mapM read <;> simp [h,e] at ok
    subst raw
    intro x
    simp [ih _ e,h,eq_comm]

def spelling (read : Token → Option α) (text : Token) :=
  ∃ xs : List Token, xs ≠ [] ∧ (∀ t ∈ xs, read t ≠ none) ∧ text = [44].intercalate xs

theorem grammar (read : Token → Option α)
    (clean : ∀ t, read t ≠ none → 44 ∉ t) (text : Token) :
    (∃ raw, (text.splitOn 44).mapM read = some raw) ↔ spelling read text := by
  constructor
  · rintro ⟨raw,h⟩
    refine ⟨_,List.splitOn_ne_nil 44 text,?_,(List.intercalate_splitOn 44).symm⟩
    intro t ht bad
    obtain ⟨pre,rest,e⟩ := List.append_of_mem ht
    rw [e,List.mapM_append,List.mapM_cons,bad] at h
    cases e' : pre.mapM read <;> simp_all
  · rintro ⟨xs,ne,good,rfl⟩
    rw [List.splitOn_intercalate 44 (fun t ht => clean t (good t ht)) ne]
    cases h : xs.mapM read with
    | some raw => exact ⟨raw,rfl⟩
    | none =>
      obtain ⟨pre,bad,rest,rfl,_,fail⟩ := (first_failure read xs).mp h
      exact False.elim (good bad (by simp) fail)

theorem numeric_clean (p : Part) (t : Token) (ok : parse p t ≠ none) : 44 ∉ t := by
  obtain ⟨n,h⟩ := Option.ne_none_iff_exists'.mp ok
  obtain ⟨ds,v,⟨_,_,digits,_⟩,sign⟩ := (SelectorToken.exact _ _ _).mp h
  have no : 44 ∉ ds := by
    intro m
    have := digits 44 m
    unfold BasicUTC.digit at this
    omega
  rcases sign with ⟨rfl,_⟩ | ⟨_,rfl,_⟩ | ⟨_,rfl,_⟩ <;> simp [no]

theorem weekday_clean (t : Token) (ok : WeekdayToken.decode t ≠ none) : 44 ∉ t := by
  obtain ⟨⟨rank,w⟩,h⟩ := Option.ne_none_iff_exists'.mp ok
  obtain ⟨pre,name,rfl,hw,hp⟩ := (WeekdayToken.decode_exact _ _ _).mp h
  have suffix : 44 ∉ name := by
    unfold WeekdayToken.code at hw
    split at hw <;> simp_all
  have start : 44 ∉ pre := by
    cases rank with
    | none => simp_all
    | some n => exact numeric_clean .weekday pre (by
        rw [(SelectorToken.exact _ _ n).mpr hp]; simp)
  simp [start,suffix]

/-- Successful normalized lists contain exactly the spelled values.
    The sort and deduplication membership contract is supplied by the caller. -/
theorem numeric_table (p : Part) (text : Token) (raw stored : List Int)
    (ok : (text.splitOn 44).mapM (parse p) = some raw) (keep : same raw stored) :
    spelling (parse p) text ∧ ∀ n, n ∈ stored ↔ ∃ t ∈ text.splitOn 44, spells p t n := by
  refine ⟨(grammar _ (numeric_clean p) _).mp ⟨_,ok⟩,?_⟩
  intro n
  rw [← keep n,table _ _ _ ok]
  simp only [SelectorToken.exact]

theorem weekday_table (text : Token) (raw : List (Option Int × Int))
    (r : Candidates.Selectors)
    (ok : (text.splitOn 44).mapM WeekdayToken.decode = some raw)
    (keep : same raw r.weekdays) :
    spelling WeekdayToken.decode text ∧ DateSelection.validKeys r ∧
    ∀ n w, (n,w) ∈ r.weekdays ↔ ∃ t ∈ text.splitOn 44, WeekdayToken.grammar t n w := by
  refine ⟨(grammar _ weekday_clean _).mp ⟨_,ok⟩,WeekdayToken.valid_table r ?_,?_⟩
  · intro entry h
    obtain ⟨t,_,decoded⟩ := (table _ _ _ ok entry).mp ((keep entry).mpr h)
    exact ⟨t,decoded⟩
  · intro n w
    rw [← keep _,table _ _ _ ok]
    simp only [WeekdayToken.decode_exact]

end Occura.SelectorList
