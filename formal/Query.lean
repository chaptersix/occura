import Collector
import Optimization

namespace Occura.Query
open Denotation

/-- Successful queries observe resolved hits through a predicate. This
    filter must not affect the number of groups consuming COUNT. -/
def collect (r : Rule) (keep : Int → Bool) (cap : Nat) :=
  (Series.scan keep (groups r) (limit r)).foldl (Collector.insert cap r.exclusions)
    ((materialize [] (r.additions.filter keep) r.exclusions).take cap)

theorem filtered (r : Rule) (keep : Int → Bool) :
    materialize (Series.scan keep (groups r) (limit r)) (r.additions.filter keep) r.exclusions =
      (evaluate r).filter keep := by
  let xs := materialize (Series.scan keep (groups r) (limit r))
    (r.additions.filter keep) r.exclusions
  let ys := (evaluate r).filter keep
  have hx : xs.Pairwise (· < ·) := materialize_strict _ _ _
  have hy : ys.Pairwise (· < ·) := (ordered r).filter _
  have same (t : Int) : t ∈ xs ↔ t ∈ ys := by
    unfold xs ys
    rw [materialize_exact,List.mem_filter,List.mem_filter,exact_set,denotes,Series.scan_exact,← counted,
      List.mem_filter]
    unfold survivors
    grind
  have nd : ys.Nodup := hy.imp (fun h => Int.ne_of_lt h)
  have size := nd.length_le_of_subset (show ys ⊆ xs from fun {t} => (same t).mpr)
  have e := Page.earliest xs ys hx hy (fun t => (same t).mp)
    (fun t h hn => False.elim (hn ((same t).mpr h)))
  rw [List.take_of_length_le size] at e
  exact e.symm

theorem bounded (r : Rule) (keep : Int → Bool) (cap : Nat) :
    collect r keep cap = ((evaluate r).filter keep).take cap := by
  rw [collect,Collector.stream,List.nil_append,filtered]

def window (lo hi t : Int) := decide (lo ≤ t ∧ t < hi)

def query (r : Rule) (lo hi : Int) (n : Nat) :=
  Page.page n (collect r (window lo hi) (n+1))

theorem page (r : Rule) (lo hi : Int) (n : Nat) :
    query r lo hi n = Page.page n ((evaluate r).filter (window lo hi)) := by
  rw [query,bounded,Page.lookahead]

theorem resume (r : Rule) (lo hi cursor : Int) (n : Nat)
    (more : (query r lo hi n).2 = some cursor) :
    let xs := (evaluate r).filter (window lo hi)
    (evaluate r).filter (window (cursor+1) hi) = xs.drop n ∧ xs.drop n ≠ [] := by
  rw [page] at more
  let xs := (evaluate r).filter (window lo hi)
  have ord : xs.Pairwise (· < ·) := (ordered r).filter _
  have h := Page.continuation n xs cursor ord more
  have mem : cursor ∈ xs := by
    change (Page.page n xs).2 = _ at more
    unfold Page.page at more
    dsimp only at more
    split at more
    · obtain ⟨pre,eq⟩ := List.getLast?_eq_some_iff.mp more
      apply List.mem_of_mem_take (i := n)
      rw [eq]
      simp
    contradiction
  have low := (of_decide_eq_true (List.mem_filter.mp mem).2 : lo ≤ cursor ∧ cursor < hi)
  refine ⟨?_,h.2⟩
  rw [← h.1]
  unfold xs
  rw [List.filter_filter]
  congr 1
  funext t
  apply Bool.eq_iff_iff.mpr
  simp [window]
  omega

theorem matches_tick (r : Rule) (t : Int) :
    collect r (window t (t+1)) 1 ≠ [] ↔ denotes r t := by
  rw [bounded]
  have h : ((evaluate r).filter (window t (t+1))).take 1 = [] ↔
      (evaluate r).filter (window t (t+1)) = [] := by
    cases (evaluate r).filter (window t (t+1)) <;> simp
  rw [Ne,h,List.filter_eq_nil_iff]
  simp only [window,exact_set]
  grind

/-- Collecting a single hit answers strict next or exhaustion. The
    API's known-empty classification is handled before this operation. -/
theorem next (r : Rule) (cursor : Int) :
    Optimization.answers (denotes r) cursor
      (collect r (fun t => decide (cursor < t)) 1).head? := by
  rw [bounded]
  cases h : (evaluate r).filter (fun t => decide (cursor < t)) with
  | nil => exact (exhausted r cursor).mp h
  | cons t ts => exact successor r cursor t ts h

end Occura.Query
