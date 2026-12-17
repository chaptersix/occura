import Nominal
import ZoneTable

namespace Occura.Streaming
open Denotation Series

/-- Recompute the stopping point from the current retained set before
    each nominal candidate. COUNT is decremented before window filtering. -/
def run (r : Rule) (lo hi maxOffset : Int) (cap : Nat) :
    List Int → Nat → List Int → List Int
  | [], _, kept => kept
  | _ :: _, 0, kept => kept
  | x :: xs, n+1, kept =>
    if hi ≤ x-maxOffset then kept
    else if kept.length = cap ∧ kept.getLast?.any (· ≤ x-maxOffset) then kept
    else
      let g := image r x
      let next := (g.filter (Query.window lo hi)).foldl (Collector.insert cap r.exclusions) kept
      run r lo hi maxOffset cap xs (if g.isEmpty then n+1 else n) next

theorem exact_run (r : Rule) (lo hi maxOffset : Int) (cap : Nat)
    (xs : List Int) (bound : ∀ l ∈ xs, ∀ t ∈ r.resolve l, l-maxOffset ≤ t)
    (order : xs.Pairwise (· < ·)) (n : Nat) (seen extra : List Int) :
    run r lo hi maxOffset cap xs n ((materialize seen extra r.exclusions).take cap) =
      (materialize (seen ++ scan (Query.window lo hi) (xs.map (image r)) n)
        extra r.exclusions).take cap := by
  induction xs generalizing n seen with
  | nil => simp [run,scan]
  | cons x xs ih =>
    obtain ⟨later,sorted⟩ := List.pairwise_cons.mp order
    have lower (t : Int) (h : t ∈ scan (Query.window lo hi) ((x::xs).map (image r)) n) :
        x-maxOffset ≤ t ∧ t < hi := by
      rw [Series.scan_exact] at h
      obtain ⟨mem,window⟩ := List.mem_filter.mp h
      obtain ⟨g,hg,ht⟩ := List.mem_flatten.mp mem
      obtain ⟨l,hl,rfl⟩ := List.mem_map.mp (List.mem_filter.mp (List.mem_of_mem_take hg)).1
      have le : x ≤ l := by
        rcases List.mem_cons.mp hl with rfl | m
        · omega
        exact Int.le_of_lt (later l m)
      have hit : t ∈ r.resolve l := by
        unfold image at ht
        split at ht
        · contradiction
        cases e : r.bound <;> simp [e] at ht <;> grind
      have := bound l hl t hit
      simp [Query.window] at window
      omega
    cases n with
    | zero => simp [run,Series.scan_exact]
    | succ n =>
      rw [run]
      split
      · have empty : scan (Query.window lo hi) ((x::xs).map (image r)) (n+1) = [] := by
          apply List.eq_nil_iff_forall_not_mem.mpr
          intro t ht
          have := lower t ht
          omega
        rw [empty,List.append_nil]
      split
      · rename_i full
        obtain ⟨size,edge⟩ := full
        rw [List.length_take] at size
        cases h : ((materialize seen extra r.exclusions).take cap).getLast? with
        | none => simp [h] at edge
        | some last =>
          have le : last ≤ x-maxOffset := by simpa [h] using edge
          exact (Page.cutoff _ _ _ _ _ last (by omega) h
            (fun t ht => Int.le_trans le (lower t ht).1)).symm
      dsimp only
      rw [Collector.stream,ih (fun l h => bound l (List.mem_cons_of_mem _ h)) sorted,List.map_cons]
      cases image r x <;> simp [scan,List.append_assoc]

open ZoneTable Candidates

/-- A successful table projection of the positioned stream suffices.
    No UTC ordering assumption is made about the images. -/
theorem zone_page (s : Selectors) (base : Rule) (step : Int) (positive : 0 < step)
    (periods items : Nat) (lo hi a minOffset maxOffset : Int) (cs : List Change)
    (g : Resolution.Gap) (f : Resolution.Fold)
    (validA : valid a) (validCs : ∀ c ∈ cs, valid c.offset) (sep : spaced cs)
    (initial : minOffset ≤ a ∧ a ≤ maxOffset)
    (offsets : ∀ c ∈ cs, minOffset ≤ c.offset ∧ c.offset ≤ maxOffset)
    (resolved : ∀ l ∈ Horizon.nominal (expand s base step periods),
      localScan g f l a cs = .ok (base.resolve l)) :
    let r := expand s base step periods
    let keep := Query.window lo hi
    let init := (materialize [] (r.additions.filter keep) r.exclusions).take (items+1)
    Page.page items (run r lo hi maxOffset (items+1) (Horizon.nominal r) (limit r) init) =
      Page.page items ((evaluate r).filter keep) := by
  intro r keep init
  have bound (l : Int) (hl : l ∈ Horizon.nominal r) (t : Int) (ht : t ∈ r.resolve l) :
      l-maxOffset ≤ t := by
    have ok := (ZoneTable.scan_exact g f l a cs validA validCs sep).trans (resolved l hl)
    exact (image_bounds g f l a minOffset maxOffset t cs _ initial offsets ok ht).1
  unfold init keep
  rw [exact_run _ _ _ _ _ _ bound (Nominal.ordered s base step periods positive),
      List.nil_append]
  change Page.page items ((materialize (scan _ (groups r) _) _ _).take _) = _
  rw [Query.filtered,Page.lookahead]

end Occura.Streaming
