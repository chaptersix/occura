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

theorem cursor_bounds (r : Rule) (lo hi c : Int) (n : Nat)
    (more : (query r lo hi n).2 = some c) : lo ≤ c ∧ c < hi := by
  rw [page] at more
  have mem : c ∈ (evaluate r).filter (window lo hi) := by
    unfold Page.page at more
    dsimp only at more
    split at more
    · obtain ⟨pre,eq⟩ := List.getLast?_eq_some_iff.mp more
      apply List.mem_of_mem_take (i := n)
      rw [eq]
      simp
    contradiction
  exact of_decide_eq_true (List.mem_filter.mp mem).2

theorem resume (r : Rule) (lo hi cursor : Int) (n : Nat)
    (more : (query r lo hi n).2 = some cursor) :
    let xs := (evaluate r).filter (window lo hi)
    (evaluate r).filter (window (cursor+1) hi) = xs.drop n ∧ xs.drop n ≠ [] := by
  have low := cursor_bounds r lo hi cursor n more
  rw [page] at more
  let xs := (evaluate r).filter (window lo hi)
  have ord : xs.Pairwise (· < ·) := (ordered r).filter _
  have h := Page.continuation n xs cursor ord more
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

/-- Successful page conversion in Rust removes the largest retained
    element once if there was lookahead, then reads the new maximum. -/
def finish (n : Nat) (xs : List Int) : List Int × Option Int :=
  if n < xs.length then (xs.dropLast, xs.dropLast.getLast?) else (xs, none)

theorem finish_exact (r : Rule) (lo hi : Int) (n : Nat) :
    finish n (collect r (window lo hi) (n+1)) = query r lo hi n := by
  unfold query
  rw [bounded]
  generalize (evaluate r).filter (window lo hi) = xs
  have bound : (xs.take (n+1)).length ≤ n+1 := by rw [List.length_take]; omega
  generalize xs.take (n+1) = ys at *
  unfold finish Page.page
  by_cases h : n < ys.length
  · rw [ite_eq_left h, ite_eq_left h, List.dropLast_eq_take, show ys.length - 1 = n by omega]
  · rw [ite_eq_right h, ite_eq_right h, List.take_of_length_le (by omega : ys.length ≤ n)]

/-- A client issuing at most fuel successful requests. None means the
    supplied call budget ran out while a continuation was pending. -/
def drain (r : Rule) (hi : Int) (n : Nat) (lo : Int) : Nat → Option (List Int)
  | 0 => none
  | fuel+1 =>
    let p := finish n (collect r (window lo hi) (n+1))
    match p.2 with
    | none => some p.1
    | some c => (drain r hi n (c+1) fuel).map (p.1 ++ ·)

theorem drain_exact (r : Rule) (hi : Int) (n fuel : Nat) (lo : Int) (positive : 0 < n)
    (calls : 0 < fuel)
    (enough : ((evaluate r).filter (window lo hi)).length ≤ fuel * n) :
    drain r hi n lo fuel = some ((evaluate r).filter (window lo hi)) := by
  induction fuel generalizing lo with
  | zero => omega
  | succ fuel ih =>
    rw [drain, finish_exact]
    simp only [Nat.succ_mul] at enough
    let xs := (evaluate r).filter (window lo hi)
    change xs.length ≤ fuel * n + n at enough
    have items : (query r lo hi n).1 = xs.take n := by rw [page]; rfl
    cases h : (query r lo hi n).2 with
    | none =>
      have short : xs.length ≤ n := by
        rw [page] at h
        change (Page.page n xs).2 = none at h
        by_cases long : n < xs.length
        case neg => omega
        simp [Page.page,long] at h
        grind
      rw [items,List.take_of_length_le short]
    | some c =>
      obtain ⟨suffix,more⟩ := resume r lo hi c n h
      change (evaluate r).filter (window (c+1) hi) = xs.drop n at suffix
      have left : n < xs.length := by
        apply Nat.lt_of_not_ge
        intro small
        exact more (List.drop_eq_nil_of_le small)
      have next := ih (c+1) (by cases fuel <;> simp at * <;> omega)
        (by rw [suffix,List.length_drop]; omega)
      simp only [items,next,suffix,Option.map_some,List.take_append_drop]
      rfl

/-- A completed traversal cannot return more than n ticks per call.
    A nonempty continuation requires at least one further call. -/
theorem drain_capacity (r : Rule) (hi : Int) (n fuel : Nat) (lo : Int) (xs : List Int)
    (done : drain r hi n lo fuel = some xs) :
    0 < fuel ∧ xs.length ≤ fuel * n := by
  induction fuel generalizing lo xs with
  | zero => simp [drain] at done
  | succ fuel ih =>
    refine ⟨by omega, ?_⟩
    rw [drain,finish_exact,page] at done
    let ys := (evaluate r).filter (window lo hi)
    have bound : (Page.page n ys).1.length ≤ n := by
      change (ys.take n).length ≤ n
      rw [List.length_take]
      omega
    rw [Nat.succ_mul]
    change (match (Page.page n ys).2 with
      | none => some (Page.page n ys).1
      | some c => (drain r hi n (c+1) fuel).map ((Page.page n ys).1 ++ ·)) = some xs at done
    split at done
    · cases done
      omega
    · rename_i c _
      cases rest : drain r hi n (c+1) fuel with
      | none => simp [rest] at done
      | some zs =>
        have cap := (ih _ _ rest).2
        simp only [rest,Option.map_some,Option.some.injEq] at done
        rw [← done,List.length_append]
        omega

theorem drain_iff (r : Rule) (hi : Int) (n fuel : Nat) (lo : Int) (positive : 0 < n) :
    drain r hi n lo fuel = some ((evaluate r).filter (window lo hi)) ↔
      0 < fuel ∧ ((evaluate r).filter (window lo hi)).length ≤ fuel * n :=
  ⟨drain_capacity r hi n fuel lo _, fun h => drain_exact r hi n fuel lo positive h.1 h.2⟩

theorem drain_stable (r : Rule) (hi : Int) (n fuel extra : Nat) (lo : Int) (xs : List Int)
    (done : drain r hi n lo fuel = some xs) :
    drain r hi n lo (fuel + extra) = some xs := by
  induction fuel generalizing lo xs with
  | zero => simp [drain] at done
  | succ fuel ih =>
    rw [Nat.succ_add,drain]
    rw [drain] at done
    split at done
    · exact done
    · rename_i c _
      cases rest : drain r hi n (c+1) fuel with
      | none => simp [rest] at done
      | some zs =>
        rw [rest] at done
        simp only [ih _ _ rest]
        exact done

/-- In particular, stopping early never reports a partial page sequence
    as a completed result. -/
theorem drain_sound (r : Rule) (hi : Int) (n fuel : Nat) (lo : Int) (xs : List Int)
    (positive : 0 < n) (done : drain r hi n lo fuel = some xs) :
    xs = (evaluate r).filter (window lo hi) := by
  let k := ((evaluate r).filter (window lo hi)).length
  have big := drain_stable r hi n fuel (k+1) lo xs done
  have enough : k ≤ (fuel + (k+1)) * n :=
    Nat.le_trans (by omega : k ≤ fuel + (k+1)) (Nat.le_mul_of_pos_right _ positive)
  exact Option.some.inj (big.symm.trans (drain_exact r hi n _ lo positive (by omega) enough))

/-- Changing page size at a returned cursor preserves both contents
    and the continuation of a single combined request. This compares
    successful requests only. Their work budgets need not agree. -/
theorem merge_pages (r : Rule) (lo hi cursor : Int) (n m : Nat)
    (more : (query r lo hi n).2 = some cursor) (positive : 0 < m) :
    query r lo hi (n+m) =
      ((query r lo hi n).1 ++ (query r (cursor+1) hi m).1,
       (query r (cursor+1) hi m).2) := by
  obtain ⟨suffix,nonempty⟩ := resume r lo hi cursor n more
  simp only [page,suffix]
  generalize (evaluate r).filter (window lo hi) = xs at *
  have last : ((xs.drop n).take m).getLast? ≠ none := by
    rw [Ne,List.getLast?_eq_none_iff,List.take_eq_nil_iff]
    exact not_or.mpr ⟨Nat.ne_of_gt positive,nonempty⟩
  simp only [Page.page,List.take_add,List.length_drop,List.getLast?_append]
  simp only [show (n+m < xs.length) = (m < xs.length-n) by apply propext; omega]
  cases h : ((xs.drop n).take m).getLast? with
  | none => contradiction
  | some t => rfl

end Occura.Query
