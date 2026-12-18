import RuleShape

namespace Occura.PartScan
open RuleShape

/-- One outcome per part after dispatch, before applying the frequency
    table. Tag equality ignores the decoded payload. -/
inductive Tag where
  | freq | interval | count | untilPart | month | monthDay | day
  | hour | minute | second | yearDay | week | position | weekStart
  deriving DecidableEq

inductive Failure where
  | token (index : Nat)
  | duplicate (index : Nat) (tag : Tag)
  deriving DecidableEq

def scan : List Tag → Nat → List (Option Tag) → Option Failure
  | _, _, [] => none
  | _, i, none :: _ => some (.token i)
  | seen, i, some t :: rest =>
      if t ∈ seen then some (.duplicate i t)
      else scan (seen ++ [t]) (i+1) rest

theorem success (seen : List Tag) (distinct : seen.Nodup) (i : Nat)
    (tokens : List (Option Tag)) :
    scan seen i tokens = none ↔
      ∃ tags, tokens = tags.map some ∧ (seen ++ tags).Nodup := by
  induction tokens generalizing seen i with
  | nil => exact ⟨fun _ => ⟨[],rfl,by simpa⟩,fun _ => rfl⟩
  | cons tok rest ih =>
    cases tok with
    | none =>
      constructor
      · intro h; contradiction
      · rintro ⟨_|⟨t,ts⟩,e,_⟩ <;> simp at e
    | some t =>
      rw [scan]
      constructor
      · split
        · intro h; contradiction
        · rename_i fresh
          have nd : (seen ++ [t]).Nodup := by simp [List.nodup_append,distinct]; grind
          intro ok
          obtain ⟨ts,rfl,h⟩ := (ih _ nd _).mp ok
          exact ⟨t::ts,rfl,by simpa using h⟩
      · rintro ⟨_|⟨u,ts⟩,e,h⟩
        · contradiction
        simp only [List.map_cons,List.cons.injEq,Option.some.injEq] at e
        obtain ⟨rfl,rfl⟩ := e
        have nd : ((seen ++ [t]) ++ ts).Nodup := by simpa using h
        have first := (List.nodup_append.mp nd).1
        have fresh : t ∉ seen := fun ht => (List.nodup_append.mp first).2.2 t ht t (by simp) rfl
        rw [ite_eq_right fresh]
        exact (ih _ first _).mpr ⟨_,rfl,nd⟩

/-- An arbitrary valid prefix pushes the first possible failure past it. -/
theorem advance (seen pre : List Tag) (nd : (seen ++ pre).Nodup)
    (i : Nat) (rest : List (Option Tag)) :
    scan seen i (pre.map some ++ rest) = scan (seen ++ pre) (i + pre.length) rest := by
  induction pre generalizing seen i with
  | nil => simp
  | cons t ts ih =>
    have next : ((seen ++ [t]) ++ ts).Nodup := by simpa using nd
    have first := (List.nodup_append.mp next).1
    have fresh : t ∉ seen := fun ht => (List.nodup_append.mp first).2.2 t ht t (by simp) rfl
    simp only [List.map_cons,List.cons_append,scan,ite_eq_right fresh]
    rw [ih _ next]
    simp only [List.append_assoc,List.singleton_append,List.length_cons]
    congr 1; omega

theorem precedence (pre : List Tag) (nd : pre.Nodup) (t : Tag) (dup : t ∈ pre)
    (rest : List (Option Tag)) :
    scan [] 0 (pre.map some ++ none :: rest) = some (.token pre.length) ∧
    scan [] 0 (pre.map some ++ some t :: rest) = some (.duplicate pre.length t) := by
  have step := advance [] pre (by simpa) 0
  rw [step,step]
  simp [scan,dup]

/-- Frequency may occur anywhere. Semantic checks come after the
    complete syntax scan and require a frequency. -/
def accepted (xs : List (Option Tag)) (shape : Shape) :=
  scan [] 0 xs = none ∧ some Tag.freq ∈ xs ∧ diagnose shape = none

theorem acceptance (xs : List (Option Tag)) (shape : Shape) :
    accepted xs shape ↔ ∃ tags : List Tag, xs = tags.map some ∧ tags.Nodup ∧
      Tag.freq ∈ tags ∧ allowed shape := by
  rw [accepted,success [] (by simp),RuleShape.acceptance]
  constructor
  · rintro ⟨⟨tags,rfl,nd⟩,freq,ok⟩
    exact ⟨tags,rfl,by simpa using nd,by simpa using freq,ok⟩
  · rintro ⟨tags,rfl,nd,freq,ok⟩
    exact ⟨⟨tags,rfl,by simpa⟩,by simpa,ok⟩

theorem order (xs ys : List (Option Tag)) (perm : xs.Perm ys) (shape : Shape) :
    accepted xs shape ↔ accepted ys shape := by
  have cleanScan (ts : List (Option Tag)) :
      scan [] 0 ts = none ↔ none ∉ ts ∧ ts.Nodup := by
    rw [success [] (by simp)]
    constructor
    · rintro ⟨tags,rfl,nd⟩
      exact ⟨by simp,by simpa [List.Nodup,List.pairwise_map] using nd⟩
    · rintro ⟨valid,nd⟩
      induction ts with
      | nil => exact ⟨[],rfl,by simp⟩
      | cons t ts ih =>
        cases t with
        | none => simp at valid
        | some t =>
          obtain ⟨tags,rfl,_⟩ := ih (by simp_all) (List.nodup_cons.mp nd).2
          have h : ((t::tags).map some).Nodup := nd
          exact ⟨t::tags,rfl,by simpa [List.Nodup,List.pairwise_map] using h⟩
  simp only [accepted,cleanScan,perm.mem_iff,perm.nodup_iff]

def allTags : List Tag := [.freq,.interval,.count,.untilPart,.month,.monthDay,.day,
    .hour,.minute,.second,.yearDay,.week,.position,.weekStart]

/-- The parser's duplicate scan can retain at most fourteen decoded
    parts. COUNT and UNTIL cannot both survive validation. -/
theorem capacity (xs : List (Option Tag)) (shape : Shape)
    (count : shape.count = true ↔ some Tag.count ∈ xs)
    (untilPresent : shape.hasUntil = true ↔ some Tag.untilPart ∈ xs)
    (ok : accepted xs shape) : xs.length ≤ 13 := by
  obtain ⟨tags,rfl,nd,_,good⟩ := (acceptance xs shape).mp ok
  have all (t : Tag) : t ∈ allTags := by cases t <;> decide
  have missing : Tag.count ∉ tags ∨ Tag.untilPart ∉ tags := by
    have := good.1
    simp only [List.mem_map,Option.some.injEq,exists_eq_right] at count untilPresent
    grind
  rw [List.length_map]
  have bound (t : Tag) (absent : t ∉ tags) : tags.length ≤ 13 := by
    have unique := List.nodup_cons.mpr ⟨absent,nd⟩
    have size := unique.length_le_of_subset (show t::tags ⊆ allTags from fun x _ => all x)
    change (t::tags).length ≤ 14 at size
    simp only [List.length_cons] at size
    omega
  exact missing.elim (bound _) (bound _)

/-- The caller has already bound FREQ and supplied the defaults.
    Payloads may include whole selector lists. -/
def assign {α : Type} (fields : Tag → α) (part : Tag × α) (key : Tag) : α :=
  if key = part.1 ∧ key ≠ .freq then part.2 else fields key

theorem unchanged {α : Type} (parts : List (Tag × α)) (fields : Tag → α)
    (key : Tag) (h : key = .freq ∨ key ∉ parts.map Prod.fst) :
    parts.foldl assign fields key = fields key := by
  induction parts generalizing fields with
  | nil => rfl
  | cons p ps ih =>
    simp only [List.map_cons,List.mem_cons] at h
    rw [List.foldl_cons,ih _ (by grind)]
    unfold assign
    grind

theorem assigned {α : Type} (parts : List (Tag × α)) (fields : Tag → α)
    (nd : (parts.map Prod.fst).Nodup) (key : Tag) (value : α)
    (mem : (key,value) ∈ parts) (other : key ≠ .freq) :
    parts.foldl assign fields key = value := by
  induction parts generalizing fields with
  | nil => contradiction
  | cons p ps ih =>
    simp only [List.map_cons,List.nodup_cons] at nd
    rw [List.foldl_cons]
    rcases List.mem_cons.mp mem with rfl | tail
    · rw [unchanged _ _ _ (.inr nd.1)]
      simp [assign,other]
    · exact ih _ nd.2 tail

theorem assembly_order {α : Type} {xs ys : List (Tag × α)} (perm : xs.Perm ys)
    (nd : (xs.map Prod.fst).Nodup) (fields : Tag → α) :
    xs.foldl assign fields = ys.foldl assign fields := by
  funext k
  by_cases h : k = .freq ∨ k ∉ xs.map Prod.fst
  · rw [unchanged _ _ _ h, unchanged ys fields k (by rwa [← (perm.map Prod.fst).mem_iff])]
  · simp [List.mem_map] at h
    obtain ⟨other,v,mem⟩ := h
    exact (assigned xs fields nd k v mem other).trans
      (assigned ys fields ((perm.map Prod.fst).nodup_iff.mp nd) k v
        (perm.mem_iff.mp mem) other).symm

/-- Syntax scanning is bounded before any applicability checks. -/
theorem syntax_bound (xs : List (Option Tag)) (ok : scan [] 0 xs = none) :
    xs.length ≤ 14 := by
  obtain ⟨tags,rfl,h⟩ := (success [] (by simp) 0 xs).mp ok
  have all (t : Tag) : t ∈ allTags := by cases t <;> decide
  simp only [List.nil_append] at h
  rw [List.length_map]
  exact h.length_le_of_subset (show tags ⊆ allTags from fun x _ => all x)

theorem failure_prefix (seen : List Tag) (i : Nat) (xs ys : List (Option Tag))
    (failed : scan seen i xs ≠ none) :
    scan seen i (xs ++ ys) = scan seen i xs := by
  induction xs generalizing seen i with
  | nil => exact (failed rfl).elim
  | cons x xs ih =>
    cases x with
    | none => rfl
    | some t =>
      simp only [List.cons_append,scan] at failed ⊢
      split
      · rfl
      · rename_i fresh
        exact ih _ _ (by simpa [fresh] using failed)

/-- The fifteenth token can still determine which error is returned.
    No later token can change the result on the decoded stream. -/
theorem scan_horizon (xs : List (Option Tag)) :
    scan [] 0 xs = scan [] 0 (xs.take 15) := by
  by_cases h : xs.length ≤ 15
  · rw [List.take_of_length_le h]
  have failed : scan [] 0 (xs.take 15) ≠ none := by
    intro ok
    have bound := syntax_bound _ ok
    rw [List.length_take] at bound
    omega
  simpa using failure_prefix [] 0 (xs.take 15) (xs.drop 15) failed

end Occura.PartScan
