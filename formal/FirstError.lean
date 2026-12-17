import Debit

namespace Occura.FirstError
open Debit Resolution Work

/-- A reference search retains every previous hit, recomputes the
    distinct unexcluded set and selects the cutoff by rank. A witness
    records the zero-based slot index, independent of the work budget. -/
def retained (c : Context) (extra seen : List Int) :=
  (materialize seen extra c.excluded).take c.cap

def upper (c : Context) (extra seen : List Int) :=
  min c.stop (((materialize seen extra c.excluded)[c.cap-1]?).getD c.stop)

def search (c : Context) (extra : List Int) :
    List Slot → Nat → List Int → Nat → Option (Nat × Error)
  | [], _, _, _ => none
  | s :: ss, quota, seen, index =>
    let hi := upper c extra seen
    if quota = 0 ∨ c.civilStop ≤ s.guardTick ∨ hi ≤ s.guardTick - c.maxOffset then none
    else match s.candidate with
    | none => search c extra ss quota seen (index+1)
    | some x =>
      if c.civilStop ≤ x ∨ hi ≤ x - c.maxOffset then none
      else if x < c.seed then search c extra ss quota seen (index+1)
      else match c.observe hi x with
        | .error e => some (index,e)
        | .ok (used,hits) =>
          search c extra ss (quota - used.toNat)
            (seen ++ hits.filter (Query.window c.lo c.stop)) (index+1)

theorem cutoff_rank (c : Context) (extra seen : List Int) (cap : 0 < c.cap) :
    cutoff c (retained c extra seen) = upper c extra seen := by
  unfold cutoff retained upper
  generalize materialize seen extra c.excluded = xs
  rw [List.length_take]
  by_cases full : c.cap ≤ xs.length
  · rw [Nat.min_eq_left full,ite_eq_left rfl,List.getLast?_eq_getElem?]
    rw [List.length_take,Nat.min_eq_left full,List.getElem?_take]
    simp [show c.cap-1 < c.cap by omega]
  · rw [ite_eq_right (by omega),List.getElem?_eq_none (by omega)]
    simp

theorem batch (c : Context) (extra seen xs : List Int) :
    insertBatch c (retained c extra seen) xs = retained c extra (seen ++ xs) :=
  Collector.stream _ _ _ _ _

theorem guard (c : Context) (hi x : Int) :
    ((!active c hi x) = true) = (c.civilStop ≤ x ∨ hi ≤ x - c.maxOffset) := by
  apply propext
  simp [active]

theorem lower (c : Context) (extra : List Int) (ss : List Slot) (quota : Nat)
    (seen : List Int) (index i : Nat) (e : Error)
    (h : search c extra ss quota seen index = some (i,e)) : index ≤ i := by
  induction ss generalizing quota seen index with
  | nil => simp [search] at h
  | cons s ss ih =>
    rw [search.eq_def] at h
    dsimp only at h
    repeat' first | contradiction | split at h | exact Nat.le_trans (Nat.le_succ _) (ih _ _ _ h) | (cases h; exact Nat.le_refl _)

/-- Characterize a returned error in both directions, including the
    exact amount of work necessary to expose the failing slot. -/
theorem failure_iff (c : Context) (extra : List Int) (ss : List Slot)
    (quota : Nat) (seen : List Int) (w index : Nat) (e : Error) (cap : 0 < c.cap) :
    loop c ss quota (retained c extra seen) w = .failure e ↔
      ∃ i, search c extra ss quota seen index = some (i,e) ∧ i < index + w := by
  induction ss generalizing quota seen w index with
  | nil => simp [loop,search]
  | cons s ss ih =>
    rw [loop.eq_def,search.eq_def]
    dsimp only
    rw [cutoff_rank _ _ _ cap]
    simp only [guard]
    split
    · simp
    cases w with
    | zero =>
      simp only [Nat.add_zero]
      constructor
      · intro h; contradiction
      rintro ⟨i,hit,lt⟩
      have h : search c extra (s::ss) quota seen index = some (i,e) := by
        rw [search.eq_def]; dsimp only; split <;> first | contradiction | exact hit
      exact False.elim (Nat.not_lt_of_le (lower _ _ _ _ _ _ _ _ h) lt)
    | succ w =>
      cases s.candidate with
      | none =>
        rw [ih quota seen w (index+1)]
        simp [Nat.add_comm,Nat.add_left_comm]
      | some x =>
        dsimp only
        split
        · simp
        split
        · rw [ih quota seen w (index+1)]
          simp [Nat.add_comm,Nat.add_left_comm]
        cases c.observe (upper c extra seen) x with
        | error err => simp [eq_comm]; grind
        | ok p =>
          obtain ⟨used,hits⟩ := p
          cases used <;> simp only [Bool.toNat,↓reduceIte,Bool.false_eq_true,
            batch] <;> rw [ih _ _ w (index+1)] <;> simp [Nat.add_comm,Nat.add_left_comm]

theorem query_failure (c : Context) (hi : Int) (xs : List Int) (ss : List Slot)
    (quota w : Nat) (e : Error) (cap : 0 < c.cap) :
    let extra := xs.filter (Query.window c.lo hi)
    let init := extras c hi xs
    preload c ss quota init [] w = .failure e ↔
      ∃ i, search c extra ss quota [] 0 = some (i,e) ∧ init.length + i < w := by
  intro extra init
  have eq : init = retained c extra [] := extras_exact c hi xs
  rw [preload_cost,List.nil_append,eq]
  split
  · constructor
    · intro h; contradiction
    · rintro ⟨i,_,lt⟩; omega
  rw [failure_iff _ _ _ _ _ _ 0 _ cap,Nat.zero_add]
  exact exists_congr fun i => and_congr_right fun _ => by omega

end Occura.FirstError
