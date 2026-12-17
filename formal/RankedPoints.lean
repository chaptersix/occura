import RankedDates

namespace Occura.RankedPoints
open RankedDates ParsedRank ParsedEvaluation Denotation Candidates Pagination

theorem dates_in_domain {bs : List RawRule.Bytes} {ts : List Int} (h : Reads bs ts) :
    ∀ t ∈ ts, Clock.domain t := by
  induction h with
  | nil => simp
  | cons head _ ih => exact List.forall_mem_cons.mpr ⟨head.1,ih⟩

/-- The UTC reference itself has no out-of-era witnesses. This works
    for all frequencies, selectors and interval lengths. -/
theorem domain (r : StartRule.Input) (add drop : List Int)
    (dates : ∀ x ∈ add, Clock.domain x) (t : Int)
    (hit : denotes (full r (utc add drop)) t) : 0 ≤ t ∧ t < 315537897600 := by
  let spec := full r (utc add drop)
  rcases hit.1 with gen | extra
  · obtain ⟨before,g,after,eq,mem,_⟩ := gen
    have group : g ∈ groups spec := by rw [show groups spec = _ from eq]; simp
    obtain ⟨x,hx,rfl⟩ := List.mem_map.mp group
    have same : t = x := by
      change t ∈ image spec x at mem
      unfold image at mem
      split at mem
      · contradiction
      · have id : spec.resolve x = [x] := rfl
        cases e : spec.bound <;> simp [e,id] at mem <;> grind
    subst x
    obtain ⟨i,_,j,atIndex,_⟩ := (positioned r.fields
      (StartRule.base r (fun y => [y]) add drop) r.interval (Horizon.count r.fields.freq) t).mp hx
    have valid := (complete_period r.fields r.seed r.interval i t).mp
      (List.mem_of_getElem? atIndex)
    exact ⟨valid.2.2.1,valid.2.2.2.1⟩
  · exact dates t extra

/-- The collector uses capacity one for point operations. Its internal
    page size zero does not authorize a public zero-size page. -/
theorem one (p : Plan r) (add drop : List Int) (lo hi : Int) (w : Nat)
    (endOk : hi ≤ 315537897600) :
    let t := compiled r add drop hi lo 0
    t.fetch w = if w < t.cost then .budget
      else .done (Query.collect (full r (utc add drop)) (Query.window lo hi) 1) := by
  have h := parsed_contract p (extra add drop) (removed drop) hi endOk lo ⟨0,w⟩
  rw [Query.bounded,merged] at h
  rw [Query.bounded]
  exact h

theorem membership (p : Plan r) (add drop : List Int) (x : Int)
    (high : x < 315537897600) (w : Nat) :
    let t := compiled r add drop (x+1) x 0
    if w < t.cost then t.fetch w = .budget
    else ∃ hits, t.fetch w = .done hits ∧
      ((!hits.isEmpty) = true ↔ denotes (full r (utc add drop)) x) := by
  intro t
  have eq := one p add drop x (x+1) w (by omega)
  change t.fetch w = if w < t.cost then _ else _ at eq
  split <;> rename_i h <;> simp only [h,ite_true,ite_false] at eq
  · exact eq
  · exact ⟨_,eq,by simp [Query.matches_tick]⟩

theorem successor (p : Plan r) (add drop : List Int) (dates : ∀ x ∈ add, Clock.domain x)
    (cursor : Int) (w : Nat) :
    let t := compiled r add drop 315537897600 (cursor+1) 0
    if w < t.cost then t.fetch w = .budget
    else ∃ hits, t.fetch w = .done hits ∧
      Optimization.answers (denotes (full r (utc add drop))) cursor hits.head? := by
  intro t
  have eq := one p add drop (cursor+1) 315537897600 w (by omega)
  change t.fetch w = if w < t.cost then _ else _ at eq
  split <;> rename_i h <;> simp only [h,ite_true,ite_false] at eq
  · exact eq
  · refine ⟨_,eq,?_⟩
    have same : (evaluate (full r (utc add drop))).filter (Query.window (cursor+1) 315537897600) =
        (evaluate (full r (utc add drop))).filter (fun x => decide (cursor < x)) := by
      apply List.filter_congr
      intro x hx
      have := domain r add drop dates x ((exact_set _ _).mp hx)
      unfold Query.window; congr 1; apply propext; omega
    have next := Query.next (full r (utc add drop)) cursor
    rw [Query.bounded] at next ⊢
    rw [same]
    exact next

theorem final_second (r : StartRule.Input) (add drop : List Int) :
    let t := compiled r add drop 315537897600 315537897600 0
    t.cost = 0 ∧ t.fetch 0 = .done [] := by
  intro t
  have stop : ∀ last : Int, ¬ 315537897600 < min 315537897600 (last+1) := by omega
  have empty : Query.window 315537897600 315537897600 = fun _ => false := by
    funext x
    simp [Query.window]
  have none (xs : List Int) : xs.filter (fun _ => false) = [] := by
    induction xs <;> simp_all
  cases e : r.bound <;>
    simp [t,compiled,visit,grid,Traversal.cost,Traversal.fetch,StartRule.base,e,stop,
      Debit.extras,Filtered.utc,empty,none,Debit.preload,Debit.trace,Debit.loop]

/-- Connect the two collector requests to the same original UTC property
    values, with independent budgets and no requirement to fund both. -/
theorem decoded_points (s : Source) (seed : Int) (add drop : List Int) (r : StartRule.Input)
    (decoded : decode s = some (seed,add,drop))
    (parsed : StartRule.accepted .utc seed s.rule r)
    (fixed : 0 < Ranked.width r.fields.freq) (dispatch : plain (indexedFields r) = true)
    (x : Int) (valid : Clock.domain x) (wm wn : Nat) :
    let spec := denotes (full r (utc add drop))
    let m := compiled r add drop (x+1) x 0
    let n := compiled r add drop 315537897600 (x+1) 0
    (if wm < m.cost then m.fetch wm = .budget
      else ∃ hits, m.fetch wm = .done hits ∧ ((!hits.isEmpty) = true ↔ spec x)) ∧
    (if wn < n.cost then n.fetch wn = .budget
      else ∃ hits, n.fetch wn = .done hits ∧ Optimization.answers spec x hits.head?) := by
  obtain ⟨start,dates,_⟩ := (decode_exact _ _ _ _).mp decoded
  have p : Plan r := ⟨seed,s.rule,parsed,start.1,fixed,dispatch⟩
  exact ⟨membership p add drop x valid.2 wm,successor p add drop (dates_in_domain dates) x wn⟩

end Occura.RankedPoints
