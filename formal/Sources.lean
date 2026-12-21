import Occurrences

namespace Occura.Sources

/-- A source owns its civil language and its projection relation.
    An already resolved source may use the identity relation. -/
def image (labels : Int → Prop) (resolve : Int → Int → Prop) : Schedule :=
  fun t => ∃ l, labels l ∧ resolve l t

def union (sources : List Schedule) : Schedule :=
  fun t => ∃ s ∈ sources, s t

theorem join_image (p q : Int → Prop) (r : Int → Int → Prop) (t : Int) :
    image (fun l => p l ∨ q l) r t ↔ image p r t ∨ image q r t := by
  constructor
  · rintro ⟨l,h,hlt⟩
    exact h.elim (fun hp => .inl ⟨l,hp,hlt⟩) (fun hq => .inr ⟨l,hq,hlt⟩)
  · rintro (⟨l,h,hlt⟩ | ⟨l,h,hlt⟩)
    · exact ⟨l,.inl h,hlt⟩
    · exact ⟨l,.inr h,hlt⟩

/-- The minimum of the available source successors is the next union hit. -/
theorem merge (ss : List Schedule) (cursor t : Int)
    (hit : ∃ s ∈ ss, IsNext s cursor t)
    (lower : ∀ s ∈ ss, Exhausted s cursor ∨ ∃ u, IsNext s cursor u ∧ t ≤ u) :
    IsNext (union ss) cursor t := by
  obtain ⟨s,mem,h⟩ := hit
  refine ⟨h.1,⟨s,mem,h.2.1⟩,?_⟩
  rintro v later ⟨q,m,hv⟩
  rcases lower q m with done | ⟨u,first,le⟩
  · exact False.elim (done v later hv)
  · exact Int.le_trans le (first.2.2 v later hv)

/-- Excluded minimum permits a strict retry even when several sources
    produce that same instant. -/
theorem retry (inc exc : Schedule) (cursor t : Int) (h : IsNext inc cursor t)
    (removed : exc t) (u : Int) :
    (cursor < u ∧ combine inc exc u) ↔ (t < u ∧ combine inc exc u) := by
  constructor
  · rintro ⟨after,incU,no⟩
    have := h.2.2 u after incU
    have : t ≠ u := by rintro rfl; exact no removed
    exact ⟨by omega,incU,no⟩
  · rintro ⟨after,kept⟩
    exact ⟨Int.lt_trans h.1 after,kept⟩

theorem all_done (ss : List Schedule) (a : Int)
    (h : ∀ s ∈ ss, Exhausted s a) : Exhausted (union ss) a := by
  rintro t later ⟨s,m,hit⟩
  exact h s m t later hit

/-- Clip members before merging. An exclusion is only queried inside the window. -/
theorem clip_union (ss : List Schedule) (exc : Schedule) (lo hi t : Int) :
    between (combine (union ss) exc) lo hi t ↔
    combine (union (ss.map (fun s => between s lo hi))) exc t := by
  constructor
  · rintro ⟨l,h,⟨s,m,u⟩,e⟩
    exact ⟨⟨between s lo hi, List.mem_map.mpr ⟨s,m,rfl⟩,l,h,u⟩,e⟩
  · rintro ⟨⟨q,m,u⟩,e⟩
    obtain ⟨s,mem,rfl⟩ := List.mem_map.mp m
    exact ⟨u.1,u.2.1,⟨s,mem,u.2.2⟩,e⟩

end Occura.Sources
