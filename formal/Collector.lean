import Page

namespace Occura.Collector

/-- The retained ticks suffice for every later insertion, even if the
    next input precedes every previously retained tick. -/
theorem discarded (xs : List Int) (cap : Nat) (order : xs.Pairwise (· < ·))
    (t : Int) (mem : t ∈ xs) (gone : t ∉ xs.take cap) :
    cap ≤ xs.length ∧ ∀ u ∈ xs.take cap, u < t := by
  have split := List.take_append_drop cap xs
  have h : t ∈ xs.take cap ++ xs.drop cap := by rw [split]; exact mem
  have tail := (List.mem_append.mp h).resolve_left gone
  have ord : (xs.take cap ++ xs.drop cap).Pairwise (· < ·) := by rw [split]; exact order
  constructor
  · apply Classical.byContradiction
    intro h
    rw [List.take_of_length_le (by omega : xs.length ≤ cap)] at gone
    contradiction
  · exact fun u hu => (List.pairwise_append.mp ord).2.2 u hu t tail

/-- A tick with at least cap distinct earlier witnesses cannot be kept. -/
theorem crowded (xs witnesses : List Int) (cap : Nat) (t : Int)
    (order : xs.Pairwise (· < ·)) (unique : witnesses.Nodup)
    (enough : cap ≤ witnesses.length)
    (before : ∀ u ∈ witnesses, u ∈ xs ∧ u < t) : t ∉ xs.take cap := by
  intro ht
  have sub : (t :: witnesses) ⊆ xs.take cap := by
    intro u hu
    rcases List.mem_cons.mp hu with rfl | hu
    · exact ht
    obtain ⟨mem,lt⟩ := before u hu
    apply Classical.byContradiction
    intro gone
    have := (discarded xs cap order u mem gone).2 t ht
    omega
  have nd : (t :: witnesses).Nodup := List.nodup_cons.mpr
    ⟨fun h => Int.lt_irrefl _ (before t h).2,unique⟩
  have := nd.length_le_of_subset sub
  simp only [List.length_cons,List.length_take] at this
  omega

/-- Compressing an already observed set preserves the first cap elements
    of its union with any further set. -/
theorem compress (old small full : List Int) (cap : Nat)
    (ho : old.Pairwise (· < ·)) (hs : small.Pairwise (· < ·))
    (hf : full.Pairwise (· < ·))
    (sub : ∀ t ∈ small, t ∈ full)
    (past : ∀ t ∈ old, t ∈ full)
    (kept : ∀ t ∈ old.take cap, t ∈ small)
    (loss : ∀ t ∈ full, t ∉ small → t ∈ old) :
    small.take cap = full.take cap := by
  have included : ∀ t ∈ full.take cap, t ∈ small := by
    intro t ht
    apply Classical.byContradiction
    intro miss
    obtain ⟨size,before⟩ := discarded old cap ho t
      (loss t (List.mem_of_mem_take ht) miss) (fun h => miss (kept t h))
    have nd : (old.take cap).Nodup := ho.take.imp (fun h => Int.ne_of_lt h)
    exact crowded full (old.take cap) cap t hf nd (by simp [size])
      (fun u hu => ⟨past u (List.mem_of_mem_take hu),before u hu⟩) ht
  have e := Page.earliest (full.take cap) small hf.take hs included
    (fun t ht gone => (discarded full cap hf t (sub t ht) gone).2)
  by_cases enough : cap ≤ full.length
  · simpa [enough] using e
  have nd : small.Nodup := hs.imp (fun h => Int.ne_of_lt h)
  have size := nd.length_le_of_subset (show small ⊆ full from fun {_} h => sub _ h)
  rw [List.take_of_length_le (by omega : full.length ≤ cap)] at e ⊢
  rw [List.take_of_length_le size] at e
  rw [List.take_of_length_le (by omega : small.length ≤ cap),e]

/-- Insert one visible hit into a sorted set and remove the largest if
    necessary. Exclusion is applied before insertion. -/
def insert (cap : Nat) (excluded kept : List Int) (x : Int) :=
  (materialize [x] kept excluded).take cap

theorem step (cap : Nat) (seen extra excluded : List Int) (x : Int) :
    insert cap excluded ((materialize seen extra excluded).take cap) x =
      (materialize (seen ++ [x]) extra excluded).take cap := by
  unfold insert
  apply compress (materialize seen extra excluded) _ _ cap
    (materialize_strict _ _ _) (materialize_strict _ _ _) (materialize_strict _ _ _)
  · intro t h
    rw [materialize_exact] at h
    rw [materialize_exact,List.mem_append]
    rcases h with ⟨h|h,ne⟩
    · exact ⟨.inl (.inr h),ne⟩
    have := (materialize_exact _ _ _ _).mp (List.mem_of_mem_take h)
    grind
  · intro t h
    rw [materialize_exact] at h
    rw [materialize_exact,List.mem_append]
    grind
  · intro t h
    have := (materialize_exact _ _ _ _).mp (List.mem_of_mem_take h)
    exact (materialize_exact _ _ _ _).mpr ⟨.inr h,this.2⟩
  · intro t h miss
    rw [materialize_exact,List.mem_append] at h
    rw [materialize_exact] at miss ⊢
    grind

theorem stream (cap : Nat) (seen extra excluded incoming : List Int) :
    incoming.foldl (insert cap excluded) ((materialize seen extra excluded).take cap) =
      (materialize (seen ++ incoming) extra excluded).take cap := by
  induction incoming generalizing seen with
  | nil => simp
  | cons x xs ih =>
    rw [List.foldl_cons,step,ih,List.append_assoc,List.singleton_append]

theorem page_exact (n : Nat) (extra excluded incoming : List Int) :
    Page.page n (incoming.foldl (insert (n+1) excluded)
      ((materialize [] extra excluded).take (n+1))) =
    Page.page n (materialize incoming extra excluded) := by
  rw [stream,List.nil_append,Page.lookahead]

end Occura.Collector
