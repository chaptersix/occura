import Resolution

namespace Occura.ZoneTable

structure Change where
  atUtc : Int
  offset : Int

def valid (a : Int) := -86400 < a ∧ a < 86400

/-- Full piecewise clock, independent of the local-time lookup. -/
def offset (u a : Int) : List Change → Int
  | [] => a
  | c :: cs => if u < c.atUtc then a else offset u c.offset cs

def spaced (cs : List Change) := cs.Pairwise (fun c d => c.atUtc + 172800 ≤ d.atUtc)

/-- Only the first transition strictly after l minus one day matters.
    With no remaining transition, use a constant offset. -/
def project (g : Resolution.Gap) (f : Resolution.Fold) (l a : Int) :
    List Change → Resolution.Result
  | [] => .ok [l-a]
  | c :: cs => if c.atUtc ≤ l-86400 then project g f l c.offset cs
    else Resolution.resolve g f c.atUtc a c.offset l

theorem bounded (u a : Int) (cs : List Change) (ha : valid a)
    (hc : ∀ c ∈ cs, valid c.offset) : valid (offset u a cs) := by
  induction cs generalizing a with
  | nil => exact ha
  | cons c cs ih =>
    obtain ⟨head,tail⟩ := List.forall_mem_cons.mp hc
    rw [offset]
    split
    · exact ha
    · exact ih _ head tail

theorem isolated_clock (l u a : Int) (c : Change) (cs : List Change)
    (ha : valid a) (hc : ∀ d ∈ c :: cs, valid d.offset)
    (hs : spaced (c :: cs)) (near : l-86400 < c.atUtc) :
    u + offset u a (c :: cs) = l ↔ Transitions.clock c.atUtc a c.offset u = l := by
  have h := bounded u a (c :: cs) ha hc
  have hb := hc c (by simp)
  have sep := (List.pairwise_cons.mp hs).1
  unfold valid at ha hb h
  by_cases far : l+86400 ≤ u
  · unfold Transitions.clock
    split <;> omega
  rw [offset]
  unfold Transitions.clock
  split
  · rfl
  cases cs with
  | nil => rfl
  | cons d ds =>
    have := sep d (by simp)
    rw [offset,ite_eq_left (by omega : u < d.atUtc)]

theorem literal (l u a : Int) (cs : List Change) (ha : valid a)
    (hc : ∀ c ∈ cs, valid c.offset) (hs : spaced cs) :
    (∃ xs, project .skip .both l a cs = .ok xs ∧ u ∈ xs) ↔
      u + offset u a cs = l := by
  induction cs generalizing a with
  | nil => simp [project,offset]; omega
  | cons c cs ih =>
    rw [project]
    split
    · obtain ⟨head,tail⟩ := List.forall_mem_cons.mp hc
      rw [ih _ head tail (List.pairwise_cons.mp hs).2,offset]
      have h := bounded u c.offset cs head tail
      unfold valid at ha h
      split <;> omega
    · rw [Resolution.literal,isolated_clock l u a c cs ha hc hs (by omega)]


/-- Scan local intervals, advancing when both offset images have passed
    the transition. This definition has no search window. -/
def localScan (g : Resolution.Gap) (f : Resolution.Fold) (l a : Int) :
    List Change → Resolution.Result
  | [] => .ok [l-a]
  | c :: cs =>
    if c.atUtc + max a c.offset ≤ l then localScan g f l c.offset cs
    else Resolution.resolve g f c.atUtc a c.offset l

theorem scan_exact (g : Resolution.Gap) (f : Resolution.Fold) (l a : Int)
    (cs : List Change) (ha : valid a) (hc : ∀ c ∈ cs, valid c.offset)
    (hs : spaced cs) : project g f l a cs = localScan g f l a cs := by
  induction cs generalizing a with
  | nil => rfl
  | cons c cs ih =>
    obtain ⟨head,tail⟩ := List.forall_mem_cons.mp hc
    obtain ⟨sep,rest⟩ := List.pairwise_cons.mp hs
    have recEq := ih c.offset head tail rest
    unfold valid at ha head
    rw [project, localScan]
    split
    · rw [ite_eq_left (by omega),recEq]
    split
    · rw [← recEq]
      have h : Resolution.resolve g f c.atUtc a c.offset l = .ok [l-c.offset] := by
        unfold Resolution.resolve
        rw [ite_eq_right (by omega),ite_eq_right (by omega)]
      rw [h]
      cases cs with
      | nil => rfl
      | cons d ds =>
        have := sep d (by simp)
        have hd := tail d (by simp)
        unfold valid at hd
        rw [project,ite_eq_right (by omega)]
        unfold Resolution.resolve
        rw [ite_eq_left (by omega),ite_eq_left (by omega)]
    · rfl

theorem image_bounds (g : Resolution.Gap) (f : Resolution.Fold) (l a lo hi u : Int)
    (cs : List Change) (xs : List Int) (ha : lo ≤ a ∧ a ≤ hi)
    (hc : ∀ c ∈ cs, lo ≤ c.offset ∧ c.offset ≤ hi)
    (ok : project g f l a cs = .ok xs) (mem : u ∈ xs) :
    l-hi ≤ u ∧ u ≤ l-lo := by
  induction cs generalizing a with
  | nil => simp [project] at ok; subst xs; simp at mem; omega
  | cons c cs ih =>
    obtain ⟨head,tail⟩ := List.forall_mem_cons.mp hc
    rw [project] at ok
    split at ok
    · exact ih _ head tail ok
    unfold Resolution.resolve at ok
    split at ok <;> split at ok
    · cases ok; simp at mem; omega
    · cases f <;> cases ok <;> simp at mem <;> omega
    · cases g <;> cases ok <;> simp at mem <;> omega
    · cases ok; simp at mem; omega

end Occura.ZoneTable
