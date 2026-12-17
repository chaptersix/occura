import Resolution
import Clock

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

/-- Adjacent checks performed by the table constructor. -/
def adjacent : List Change → Prop
  | [] | [_] => True
  | c :: d :: cs => c.atUtc + 172800 ≤ d.atUtc ∧ adjacent (d :: cs)

theorem from_adjacent (cs : List Change) (h : adjacent cs) : spaced cs := by
  induction cs with
  | nil => exact .nil
  | cons c cs ih =>
    cases cs with
    | nil => exact .cons (by simp) .nil
    | cons d ds =>
      rw [adjacent] at h
      have tail := ih h.2
      refine .cons ?_ tail
      intro e mem
      rcases List.mem_cons.mp mem with rfl | later
      · exact h.1
      have := (List.pairwise_cons.mp tail).1 e later
      omega

/-- The slice predicate is monotone. Trust the standard library to
    return a partition index with the contract below. -/
theorem monotone_key (cs : List Change) (h : adjacent cs) (l : Int) :
    cs.Pairwise (fun c d => d.atUtc ≤ l-86400 → c.atUtc ≤ l-86400) := by
  apply List.Pairwise.imp _ (from_adjacent cs h)
  intro c d sep before
  omega

def partition (cs : List Change) (l : Int) (i : Nat) :=
  i ≤ cs.length ∧ ∀ j d, cs[j]? = some d → (j < i ↔ d.atUtc ≤ l-86400)

def previous (a : Int) (cs : List Change) : Nat → Int
  | 0 => a
  | j+1 => (cs[j]?.map Change.offset).getD a

theorem predecessor (cs : List Change) (l : Int) (j : Nat)
    (h : partition cs l (j+1)) : ∃ d, cs[j]? = some d ∧ d.atUtc ≤ l-86400 := by
  have hj : j < cs.length := h.1
  have atJ := List.getElem?_eq_getElem hj
  exact ⟨_,atJ,(h.2 j _ atJ).mp (by omega)⟩

theorem partition_tail (c : Change) (cs : List Change) (l : Int) (i : Nat)
    (h : partition (c::cs) l (i+1)) :
    c.atUtc ≤ l-86400 ∧ partition cs l i := by
  refine ⟨(h.2 0 c rfl).mp (by omega),Nat.le_of_succ_le_succ h.1,?_⟩
  intro j d hd
  simpa using h.2 (j+1) d (by simpa using hd)

theorem previous_valid (a l : Int) (cs : List Change) (i : Nat)
    (ha : valid a) (hc : ∀ c ∈ cs, valid c.offset) (h : partition cs l i) :
    valid (previous a cs i) := by
  cases i with
  | zero => exact ha
  | succ j =>
    obtain ⟨d,hd,_⟩ := predecessor cs l j h
    rw [previous,hd]
    exact hc d (List.mem_of_getElem? hd)

/-- Running extrema of the constructor's first pass. -/
def extrema (low high : Int) : List Change → Int × Int
  | [] => (low,high)
  | c :: cs => extrema (min low c.offset) (max high c.offset) cs

/-- The computed pair fits precisely the closed intervals that contain
    every input. In particular the bounds are tight, even for an empty table. -/
theorem extrema_exact (low high lo hi : Int) (cs : List Change) :
    (lo ≤ (extrema low high cs).1 ∧ (extrema low high cs).2 ≤ hi) ↔
    lo ≤ low ∧ high ≤ hi ∧ ∀ c ∈ cs, lo ≤ c.offset ∧ c.offset ≤ hi := by
  induction cs generalizing low high with
  | nil => simp [extrema]
  | cons c cs ih =>
    rw [extrema,ih,List.forall_mem_cons]
    constructor
    · rintro ⟨x,y,z⟩; exact ⟨by omega,by omega,⟨by omega,by omega⟩,z⟩
    · rintro ⟨x,y,⟨w,v⟩,z⟩; exact ⟨by omega,by omega,z⟩

def separated : List Change → Bool
  | [] | [_] => true
  | c :: d :: cs =>
    if d.atUtc ≤ c.atUtc then false
    else if d.atUtc - c.atUtc < 172800 then false
    else separated (d :: cs)

theorem separated_exact (cs : List Change) : separated cs = true ↔ adjacent cs := by
  induction cs with
  | nil => simp [separated,adjacent]
  | cons c cs ih =>
    cases cs with
    | nil => simp [separated,adjacent]
    | cons d ds =>
      rw [separated,adjacent,← ih]
      split <;> simp_all only [Bool.false_eq_true,false_iff]
      · omega
      split
      · simp only [Bool.false_eq_true,false_iff]; omega
      · rw [and_iff_right (by omega)]; exact ih

/-- The metadata predicate represents nonempty name and version. -/
def accepted (identity : Bool) (a : Int) (cs : List Change) : Prop :=
  cs.length ≤ 65536 ∧ identity = true ∧
  -86400 < (extrema a a cs).1 ∧ (extrema a a cs).2 < 86400 ∧ separated cs = true

theorem accepted_exact (identity : Bool) (a : Int) (cs : List Change) :
    accepted identity a cs ↔ cs.length ≤ 65536 ∧ identity = true ∧ valid a ∧
      (∀ c ∈ cs, valid c.offset) ∧ adjacent cs := by
  have eq := extrema_exact a a (-86399) 86399 cs
  simp only [accepted,valid,separated_exact]
  have off : (∀ c ∈ cs, -86399 ≤ c.offset ∧ c.offset ≤ 86399) ↔
      ∀ c ∈ cs, -86400 < c.offset ∧ c.offset < 86400 := by
    constructor <;> intro h c mem <;> have := h c mem <;> omega
  rw [off] at eq
  grind

theorem accepted_bounds (identity : Bool) (a : Int) (cs : List Change)
    (h : accepted identity a cs) :
    let b := extrema a a cs
    valid a ∧ (∀ c ∈ cs, valid c.offset) ∧ spaced cs ∧
    (b.1 ≤ a ∧ a ≤ b.2) ∧ (∀ c ∈ cs, b.1 ≤ c.offset ∧ c.offset ≤ b.2) := by
  intro b
  obtain ⟨_,_,va,vc,adj⟩ := (accepted_exact _ _ _).mp h
  obtain ⟨lo,hi,all⟩ := (extrema_exact a a b.1 b.2 cs).mp ⟨Int.le_refl _,Int.le_refl _⟩
  exact ⟨va,vc,from_adjacent cs adj,⟨lo,hi⟩,all⟩

inductive Problem where
  | size | identity | offset | order | spacing

def pairError : List Change → Option Problem
  | [] | [_] => none
  | c :: d :: cs =>
    if d.atUtc ≤ c.atUtc then some .order
    else if d.atUtc - c.atUtc < 172800 then some .spacing
    else pairError (d :: cs)

/-- The first offending pair determines the diagnosis. The prefix
    includes the left member so the preceding boundary is also checked. -/
theorem pair_diagnosis (cs : List Change) (p : Problem) :
    pairError cs = some p ↔ ∃ pre c d tail, cs = pre ++ c :: d :: tail ∧
      adjacent (pre ++ [c]) ∧ d.atUtc < c.atUtc + 172800 ∧
      p = (if d.atUtc ≤ c.atUtc then .order else .spacing) := by
  induction cs with
  | nil => simp [pairError]
  | cons c cs ih =>
    cases cs with
    | nil =>
      constructor
      · simp [pairError]
      · rintro ⟨pre,x,y,tail,e,_⟩
        have := congrArg List.length e
        simp at this
        omega
    | cons d ds =>
      constructor
      · intro h
        rw [pairError] at h
        split at h
        · exact ⟨[],c,d,ds,rfl,True.intro,by omega,by simpa [*] using (Option.some.inj h).symm⟩
        split at h
        · exact ⟨[],c,d,ds,rfl,True.intro,by omega,by simpa [*] using (Option.some.inj h).symm⟩
        obtain ⟨pre,x,y,tail,e,good,bad,kind⟩ := ih.mp h
        refine ⟨c::pre,x,y,tail,by simp [e],?_,bad,kind⟩
        cases pre with
        | nil =>
          simp at e
          simp [adjacent,← e.1]
          omega
        | cons z zs =>
          simp at e
          exact ⟨by simp only [← e.1]; omega,good⟩
      · rintro ⟨pre,x,y,tail,e,good,bad,kind⟩
        cases pre with
        | nil =>
          simp at e
          obtain ⟨rfl,rfl,rfl⟩ := e
          rw [pairError,kind]
          split <;> simp_all <;> omega
        | cons z zs =>
          simp only [List.cons_append,List.cons.injEq] at e
          have step : c.atUtc + 172800 ≤ d.atUtc := by
            cases zs <;> simp [adjacent] at good e <;> grind
          rw [pairError,ite_eq_right (by omega),ite_eq_right (by omega)]
          apply ih.mpr
          refine ⟨zs,x,y,tail,e.2,?_,bad,kind⟩
          cases zs <;> exact good.2

def diagnosis (identity : Bool) (a : Int) (cs : List Change) : Option Problem :=
  if cs.length > 65536 then some .size
  else if identity = false then some .identity
  else if (extrema a a cs).1 ≤ -86400 ∨ 86400 ≤ (extrema a a cs).2 then some .offset
  else pairError cs

theorem diagnosis_success (identity : Bool) (a : Int) (cs : List Change) :
    diagnosis identity a cs = none ↔ accepted identity a cs := by
  have eq : pairError cs = none ↔ separated cs = true := by
    induction cs with
    | nil => simp [pairError,separated]
    | cons c cs ih =>
      cases cs with
      | nil => simp [pairError,separated]
      | cons d ds =>
        rw [pairError,separated]
        split
        · simp
        split <;> simp [*]
  unfold diagnosis accepted
  grind

theorem diagnosis_pairs (identity : Bool) (a : Int) (cs : List Change)
    (size : cs.length ≤ 65536) (named : identity = true)
    (va : valid a) (vc : ∀ c ∈ cs, valid c.offset) :
    diagnosis identity a cs = pairError cs := by
  have bounds := (extrema_exact a a (-86399) 86399 cs).mpr
    ⟨by unfold valid at va; omega,by unfold valid at va; omega,
      fun c mem => by have := vc c mem; unfold valid at this; omega⟩
  unfold diagnosis
  rw [ite_eq_right (by omega),ite_eq_right (by simp [named]),ite_eq_right (by omega)]

/-- Table lookup after partition_point, with the selected policy applied. -/
def lookup (g : Resolution.Gap) (f : Resolution.Fold) (l a : Int)
    (cs : List Change) (i : Nat) : Resolution.Result :=
  let old := previous a cs i
  match cs[i]? with
  | none => .ok [l-old]
  | some c => Resolution.resolve g f c.atUtc old c.offset l

theorem lookup_project (g : Resolution.Gap) (f : Resolution.Fold) (l a : Int)
    (cs : List Change) (i : Nat) (h : partition cs l i) :
    lookup g f l a cs i = project g f l a cs := by
  induction cs generalizing a i with
  | nil =>
    have : i = 0 := Nat.eq_zero_of_le_zero h.1
    subst i
    rfl
  | cons c cs ih =>
    cases i with
    | zero =>
      have late := mt (h.2 0 c rfl).mpr (Nat.lt_irrefl 0)
      rw [project,ite_eq_right late]
      rfl
    | succ i =>
      obtain ⟨early,rest⟩ := partition_tail c cs l i h
      rw [project,ite_eq_left early,← ih _ i rest]
      have prev : previous a (c::cs) (i+1) = previous c.offset cs i := by
        cases i with
        | zero => rfl
        | succ j =>
          obtain ⟨d,hd,_⟩ := predecessor cs l j rest
          simp [previous,hd]
      simp only [lookup,prev,List.getElem?_cons_succ]

def images (a : Int) (cs : List Change) (idx : Int → Nat) (l : Int) :=
  match lookup .skip .both l a cs (idx l) with
  | .ok hits => hits
  | .error _ => []

theorem lookup_literal (a : Int) (cs : List Change) (idx : Int → Nat) (l : Int) :
    lookup .skip .both l a cs (idx l) = .ok (images a cs idx l) := by
  unfold images lookup
  dsimp only
  cases cs[idx l]? with
  | none => rfl
  | some c => simp only [Resolution.literal_total]

theorem images_exact (a u : Int) (cs : List Change) (idx : Int → Nat)
    (ok : accepted true a cs) (splitAt : ∀ l, partition cs l (idx l)) (ls : List Int) :
    u ∈ ls.flatMap (images a cs idx) ↔ u + offset u a cs ∈ ls := by
  obtain ⟨va,vc,sep,_⟩ := accepted_bounds _ _ _ ok
  have one (l : Int) : u ∈ images a cs idx l ↔ u + offset u a cs = l := by
    rw [← literal l u a cs va vc sep, ← lookup_project _ _ _ _ _ _ (splitAt l),
      lookup_literal]
    simp
  simp [List.mem_flatMap, one]

/-- Compilation observes *every* explicit image, even those excluded
    later. Under literal resolution the only possible projection error
    after zone validation is an image outside the civil domain. -/
def compileExplicit (a : Int) (cs : List Change) (idx : Int → Nat)
    (inc exc : List Int) : Except Resolution.Error (List Int × List Int) :=
  let yes := inc.flatMap (images a cs idx)
  let no := exc.flatMap (images a cs idx)
  if (no ++ yes).all (fun u => decide (0 ≤ u ∧ u < 315537897600)) then .ok (yes,no)
  else .error .outOfRange

theorem compile_failure (a : Int) (cs : List Change) (idx : Int → Nat)
    (ok : accepted true a cs) (splitAt : ∀ l, partition cs l (idx l)) (inc exc : List Int) :
    compileExplicit a cs idx inc exc = .error .outOfRange ↔
      ∃ u, (u + offset u a cs ∈ exc ∨ u + offset u a cs ∈ inc) ∧ ¬ Clock.domain u := by
  unfold compileExplicit
  dsimp only
  have civil (u : Int) : Clock.domain u ↔ 0 ≤ u ∧ u < 315537897600 := by rfl
  split
  · rename_i h
    simp only [List.all_eq_true, List.mem_append, images_exact _ _ _ _ ok splitAt,
      decide_eq_true_eq, ← civil] at h
    grind
  · rename_i h
    simp only [List.all_eq_true, List.mem_append, images_exact _ _ _ _ ok splitAt,
      decide_eq_true_eq, ← civil] at h
    grind

theorem explicit_query (a cursor : Int) (work : Nat) (cs : List Change) (idx : Int → Nat)
    (ok : accepted true a cs) (splitAt : ∀ l, partition cs l (idx l))
    (inc exc yes no : List Int) (compiled : compileExplicit a cs idx inc exc = .ok (yes,no)) :
    explicitSpec (fun u => Clock.domain u ∧ u + offset u a cs ∈ inc ∧
      u + offset u a cs ∉ exc) cursor work (explicitNext yes no cursor work) := by
  have safe := (not_congr (compile_failure a cs idx ok splitAt inc exc)).mp (by simp [compiled])
  unfold compileExplicit at compiled
  dsimp only at compiled
  split at compiled <;> cases compiled
  have eq : (fun u => Clock.domain u ∧ u + offset u a cs ∈ inc ∧ u + offset u a cs ∉ exc) =
      (fun u => u ∈ inc.flatMap (images a cs idx) ∧ u ∉ exc.flatMap (images a cs idx)) := by
    funext u
    simp only [images_exact _ _ _ _ ok splitAt]
    apply propext
    grind
  rw [eq]
  exact explicit_correct _ _ _ _

end Occura.ZoneTable
