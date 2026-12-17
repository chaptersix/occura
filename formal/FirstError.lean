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

/-- When the independent search finds a fault, every smaller budget
    fails with budget exhaustion. No partial answer can escape. -/
theorem fault_budget (c : Context) (hi : Int) (xs : List Int) (ss : List Slot)
    (quota w i : Nat) (e : Error) (cap : 0 < c.cap)
    (found : search c (xs.filter (Query.window c.lo hi)) ss quota [] 0 = some (i,e)) :
    let init := extras c hi xs
    preload c ss quota init [] w =
      if w ≤ init.length + i then .budget else .failure e := by
  intro init
  have funded (v : Nat) (enough : init.length + i < v) :
      preload c ss quota init [] v = .failure e :=
    (query_failure c hi xs ss quota v e cap).mpr ⟨i,found,enough⟩
  split
  · rename_i short
    by_cases spent : w < init.length
    · rw [preload_cost,ite_eq_left spent]
    apply Classical.byContradiction
    intro other
    have more := funded (w + (init.length + i + 1)) (by omega)
    have same : preload c ss quota init [] w = .failure e := by
      rw [preload_cost,ite_eq_right spent,List.nil_append] at other ⊢
      rw [preload_cost,ite_eq_right (by omega),List.nil_append,
        show w + (init.length + i + 1) - init.length =
          w - init.length + (init.length + i + 1) by omega,
        stable _ _ _ _ _ _ other] at more
      exact more
    obtain ⟨j,eq,lt⟩ := (query_failure c hi xs ss quota w e cap).mp same
    rw [found] at eq
    have : i = j := (Prod.mk.inj (Option.some.inj eq)).1
    unfold init at short
    omega
  · exact funded w (by omega)

/-- Appending any batch can only tighten the cutoff. This includes
    out-of-order hits and explicit dates beyond the rule's UNTIL. -/
theorem tightening (c : Context) (extra seen xs : List Int) :
    cutoff c (insertBatch c (retained c extra seen) xs) ≤
      cutoff c (retained c extra seen) := by
  rw [batch]
  let old := retained c extra seen
  let all := materialize (seen ++ xs) extra c.excluded
  have ord : old.Pairwise (· < ·) := (materialize_strict _ _ _).take
  have included : old ⊆ all := by
    intro t ht
    have prev := (materialize_exact _ _ _ _).mp (List.mem_of_mem_take ht)
    unfold all
    rw [materialize_exact,List.mem_append]
    grind
  have nd : old.Nodup := ord.imp (fun h => Int.ne_of_lt h)
  change cutoff c (all.take c.cap) ≤ cutoff c old
  unfold cutoff
  by_cases full : old.length = c.cap
  · have size : c.cap ≤ all.length := full ▸ nd.length_le_of_subset included
    rw [ite_eq_left full,ite_eq_left (by simp [size])]
    cases edge : old.getLast? with
    | none => simp; omega
    | some last =>
      obtain ⟨pre,e⟩ := List.getLast?_eq_some_iff.mp edge
      cases high : (all.take c.cap).getLast? with
      | none =>
        have empty := List.getLast?_eq_none_iff.mp high
        have := congrArg List.length empty
        rw [List.length_take] at this
        simp [e] at full
        simp only [List.length_nil] at this
        omega
      | some x =>
        have le : x ≤ last := by
          apply Int.le_of_not_gt
          intro gt
          apply Collector.crowded all old c.cap x (materialize_strict _ _ _) nd (by omega)
          · intro u hu
            refine ⟨included hu,?_⟩
            rw [e] at hu ord
            rcases List.mem_append.mp hu with mem | mem
            · exact Int.lt_trans ((List.pairwise_append.mp ord).2.2 _ mem last (by simp)) gt
            · simp at mem
              omega
          · obtain ⟨ys,eq⟩ := List.getLast?_eq_some_iff.mp high
            simp [eq]
        simp only [Option.getD_some]
        omega
  · rw [ite_eq_right full]
    split <;> omega

/-- If the first omitted period or candidate is already beyond the
    initial cutoff, processing the prefix cannot make it relevant.
    Even a failing observer in the omitted suffix cannot add a debit. -/
theorem prune_trace (c : Context) (extra seen : List Int) (prefixSlots : List Slot)
    (s : Slot) (tail : List Slot) (quota : Nat)
    (late : cutoff c (retained c extra seen) ≤ s.guardTick - c.maxOffset) :
    trace c (prefixSlots ++ s :: tail) quota (retained c extra seen) =
      trace c prefixSlots quota (retained c extra seen) := by
  induction prefixSlots generalizing seen quota with
  | nil =>
    have inactive : active c (cutoff c (retained c extra seen)) s.guardTick = false := by
      simp [active]
      omega
    simp [trace,step,inactive]
  | cons a rest ih =>
    rw [List.cons_append,trace.eq_def,trace.eq_def c (a :: rest)]
    dsimp only
    cases step c a quota (retained c extra seen) with
    | advance k xs =>
      have bound := Int.le_trans (tightening c extra seen xs) late
      rw [batch] at bound
      simp only [batch,ih _ k bound]
    | _ => rfl

theorem prune_loop (c : Context) (extra seen : List Int) (prefixSlots : List Slot)
    (s : Slot) (tail : List Slot) (quota work : Nat)
    (late : cutoff c (retained c extra seen) ≤ s.guardTick - c.maxOffset) :
    loop c (prefixSlots ++ s :: tail) quota (retained c extra seen) work =
      loop c prefixSlots quota (retained c extra seen) work := by
  rw [replay,replay,prune_trace c extra seen prefixSlots s tail quota late]

/-- The bound can also be learned from a completed prefix. A suffix
    whose first guard fails at the *new* cutoff needs no remaining
    work, including when the prefix used the entire budget. -/
theorem learned_cutoff (c : Context) (kept result : List Int) (past : List Slot)
    (s : Slot) (tail : List Slot) (quota work : Nat)
    (done : loop c past quota kept work = .done result)
    (late : cutoff c result ≤ s.guardTick - c.maxOffset) :
    loop c (past ++ s :: tail) quota kept work = .done result := by
  induction past generalizing kept quota work with
  | nil =>
    simp [loop] at done
    subst kept
    have inactive : active c (cutoff c result) s.guardTick = false := by
      simp [active]
      omega
    simp [loop,inactive]
  | cons a rest ih =>
    rw [List.cons_append]
    rw [loop.eq_def] at done ⊢
    dsimp only at done ⊢
    split at done <;> rename_i h <;> simp only [h,↓reduceIte]
    · exact done
    · cases work with
      | zero => contradiction
      | succ w =>
        cases cand : a.candidate with
        | none =>
          simp only [cand] at done
          exact ih _ _ _ done
        | some x =>
          simp only [cand] at done
          split at done <;> rename_i h <;> simp only [h,↓reduceIte]
          · exact done
          · split at done <;> rename_i h <;> simp only [h,↓reduceIte]
            · exact ih _ _ _ done
            · cases obs : c.observe (cutoff c kept) x with
              | error e => simp [obs] at done
              | ok pair =>
                obtain ⟨used,hits⟩ := pair
                simp only [obs] at done
                exact ih _ _ _ done

end Occura.FirstError
