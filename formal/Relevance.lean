import Resolution

namespace Occura.Relevance
open Resolution

/-- The image envelope contains the unique inverse, or spans the two
    offsets in a gap or overlap. A boundary snap lies between them. -/
def envelope (t a b l : Int) : Int × Int :=
  if l-a < t then
    if l-b < t then (l-a,l-a) else (l-a,l-b)
  else if l-b < t then (l-b,l-a) else (l-b,l-b)

def needed (lo hi t a b l : Int) : Prop :=
  lo ≤ (envelope t a b l).2 ∧ (envelope t a b l).1 < hi

instance (lo hi t a b l : Int) : Decidable (needed lo hi t a b l) := by
  unfold needed
  infer_instance

theorem encloses (g : Gap) (f : Fold) (t a b l u : Int) (xs : List Int)
    (h : resolve g f t a b l = .ok xs) (mem : u ∈ xs) :
    (envelope t a b l).1 ≤ u ∧ u ≤ (envelope t a b l).2 := by
  unfold resolve at h
  unfold envelope
  split <;> split <;> rename_i p q <;> simp only [p,q,↓reduceIte] at h
  · cases h; simp at mem; omega
  · cases f <;> cases h <;> simp at mem <;> omega
  · cases g <;> cases h <;> simp at mem <;> omega
  · cases h; simp at mem; omega

/-- An error is a separate outcome. Hidden successes retain their
    contribution to COUNT even when their visible image is empty. -/
def observe (g : Gap) (f : Fold) (lo hi t a b l : Int) :
    Except Error (Bool × List Int) :=
  match resolve g f t a b l with
  | .error e => if needed lo hi t a b l then .error e else .ok (false,[])
  | .ok xs => .ok (!xs.isEmpty, if needed lo hi t a b l then xs else [])

theorem success (g : Gap) (f : Fold) (lo hi t a b l : Int) (xs : List Int)
    (h : resolve g f t a b l = .ok xs) :
    ∃ ys, observe g f lo hi t a b l = .ok (!xs.isEmpty,ys) ∧
      ∀ u, lo ≤ u → u < hi → (u ∈ ys ↔ u ∈ xs) := by
  rw [observe,h]
  by_cases see : needed lo hi t a b l
  · exact ⟨xs,by simp [see],by simp⟩
  refine ⟨[],by simp [see],?_⟩
  intro u low high
  simp only [List.not_mem_nil,false_iff]
  intro mem
  have bound := encloses g f t a b l u xs h mem
  exact see ⟨by omega,by omega⟩

theorem error_iff (g : Gap) (f : Fold) (lo hi t a b l : Int) (e : Error) :
    observe g f lo hi t a b l = .error e ↔
      resolve g f t a b l = .error e ∧ needed lo hi t a b l := by
  unfold observe
  cases resolve g f t a b l <;> by_cases see : needed lo hi t a b l <;> simp [see]

/-- An earlier cutoff can only suppress errors. A counted query which
    extends its lower bound into history can expose earlier errors. -/
theorem nested (g : Gap) (f : Fold) (lo hi outerLo outerHi t a b l : Int)
    (lower : outerLo ≤ lo) (upper : hi ≤ outerHi) (e : Error)
    (h : observe g f lo hi t a b l = .error e) :
    observe g f outerLo outerHi t a b l = .error e := by
  rw [error_iff] at h ⊢
  obtain ⟨bad,low,high⟩ := h
  exact ⟨bad,by omega,by omega⟩

/-- Once the earliest possible image of the next local candidate is at
    the exclusive cutoff, no later candidate can trigger a policy error.
    The transition and offsets may differ for every later candidate. -/
theorem suffix (g : Gap) (f : Fold) (lo hi lower maxOffset t a b l : Int)
    (stop : hi ≤ lower - maxOffset) (later : lower ≤ l)
    (old : a ≤ maxOffset) (new : b ≤ maxOffset) :
    ∃ used, observe g f lo hi t a b l = .ok (used,[]) := by
  have invisible : ¬ needed lo hi t a b l := by
    unfold needed envelope
    split <;> split <;> simp <;> omega
  unfold observe
  cases resolve g f t a b l <;> simp [invisible] <;> grind

/-- Conservative relevance can report a fold error even when neither
    possible hit falls in the window. This is an explicit profile choice. -/
theorem interior :
    observe .skip .reject 0 1 0 1800 0 900 = .error .repeated ∧
    observe .skip .both 0 1 0 1800 0 900 = .ok (true,[-900,900]) ∧
    (∀ u ∈ ([-900,900] : List Int), ¬ (0 ≤ u ∧ u < 1)) := by
  refine ⟨rfl,rfl,?_⟩
  simp

/-- A valid seed, one nonexistent label and the first supplied label
    after a forward jump. COUNT two is applied before deduplication. -/
def gapPair (g : Gap) (t old new a x b : Int) : Result :=
  match g with
  | .skip => .ok [a-old,b-new]
  | .forward => .ok [a-old,x-old]
  | .backward => .ok [a-old,x-new]
  | .boundary => .ok [a-old,t]
  | .reject => .error .missing

theorem gap_count (g : Gap) (t old new a x b : Int)
    (seed : a < t+old) (left : t+old ≤ x) (right : x < t+new)
    (later : t+new ≤ b) :
    collect (resolve g .both t old new) [a,x,b] 2 = gapPair g t old new a x b := by
  have first : resolve g .both t old new a = .ok [a-old] := by
    simp [resolve, show a-old < t by omega, show a-new < t by omega]
  rw [collect,first]
  cases g <;> simp [collect,gapPair,resolve,show ¬ x-old < t by omega,
    show x-new < t by omega,show ¬ b-old < t by omega,show ¬ b-new < t by omega]

/-- The counted observer sees history. A retained seed hides a missing
    time precisely when even the backward shift cannot improve it. -/
theorem gap_cutoff (t old new a x cursor lower upper : Int)
    (left : t+old ≤ x) (right : x < t+new)
    (low : lower ≤ x-old) (high : x-new < upper) :
    observe .reject .both lower (if cursor < a-old then a-old else upper) t old new x =
      .error .missing ↔ ¬ (cursor < a-old ∧ a-old ≤ x-new) := by
  rw [error_iff]
  simp [resolve,needed,envelope,show ¬ x-old < t by omega,show x-new < t by omega,low]
  split <;> omega

/-- A backward adjustment can precede or duplicate the first hit. -/
def pairNext (a b cursor : Int) : Option Int :=
  if cursor < a ∧ (b ≤ cursor ∨ a ≤ b) then some a
  else if cursor < b then some b else none

theorem pair_successor (a b cursor : Int) :
    Optimization.answers (fun u => u ∈ [a,b]) cursor (pairNext a b cursor) := by
  unfold pairNext
  split
  · simp [Optimization.answers,IsNext]
    grind
  split <;> simp [Optimization.answers, IsNext, Exhausted] <;> grind

end Occura.Relevance
