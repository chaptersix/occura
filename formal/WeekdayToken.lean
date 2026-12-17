import SelectorToken
import DateSelection

namespace Occura.WeekdayToken
open SelectorToken Candidates DateSelection

/-- ASCII pairs after uppercasing. Monday has index zero. -/
def code : List Nat → Option Int
  | [77,79] => some 0
  | [84,85] => some 1
  | [87,69] => some 2
  | [84,72] => some 3
  | [70,82] => some 4
  | [83,65] => some 5
  | [83,85] => some 6
  | _ => none

theorem suffix (bs : List Nat) (w : Int) (h : code bs = some w) :
    bs.length = 2 ∧ 0 ≤ w ∧ w ≤ 6 := by
  unfold code at h
  split at h <;> simp_all <;> omega

def parseRank (bs : List Nat) : Option (Option Int) :=
  if bs = [] then some none else (parse .weekday bs).map some

def decode (bs : List Nat) : Option (Option Int × Int) :=
  let i := bs.length - 2
  (code (bs.drop i)).bind fun w =>
    (parseRank (bs.take i)).bind fun rank => some (rank,w)

def grammar (bs : List Nat) (rank : Option Int) (w : Int) :=
  ∃ pre name, bs = pre ++ name ∧ code name = some w ∧
    match rank with
    | none => pre = []
    | some n => spells .weekday pre n

theorem prefix_exact (bs : List Nat) (rank : Option Int) :
    parseRank bs = some rank ↔
    match rank with
    | none => bs = []
    | some n => spells .weekday bs n := by
  cases rank <;> by_cases h : bs = [] <;> simp [parseRank,h,← SelectorToken.exact]
  simp [parse,splitSign,Positive.wide]

theorem decode_exact (bs : List Nat) (rank : Option Int) (w : Int) :
    decode bs = some (rank,w) ↔ grammar bs rank w := by
  simp only [decode,Option.bind_eq_some_iff,Option.some.injEq,Prod.mk.injEq]
  constructor
  · rintro ⟨_,hw,_,hp,rfl,rfl⟩
    exact ⟨_,_,(List.take_append_drop _ _).symm,hw,(prefix_exact _ _).mp hp⟩
  · rintro ⟨pre,name,rfl,hw,hp⟩
    have size := (suffix _ _ hw).1
    simp only [List.length_append,size,Nat.add_sub_cancel,List.drop_left,List.take_left]
    exact ⟨w,hw,rank,(prefix_exact _ _).mpr hp,rfl,rfl⟩

theorem rank_domain (bs : List Nat) (n w : Int)
    (h : decode bs = some (some n,w)) :
    n ≠ 0 ∧ -53 ≤ n ∧ n ≤ 53 ∧ bs.length ≤ 5 := by
  obtain ⟨pre,name,rfl,hw,hp⟩ := (decode_exact _ _ _).mp h
  have size := (suffix _ _ hw).1
  change spells .weekday pre n at hp
  obtain ⟨ds,v,⟨_,bound,_,_,pos,lim⟩,sign⟩ := hp
  simp only [width,limit] at bound lim
  rcases sign with ⟨rfl,rfl⟩ | ⟨_,rfl,rfl⟩ | ⟨_,rfl,rfl⟩ <;>
    simp only [List.length_append,List.length_cons] <;> omega

/-- Any normalized table whose entries came from accepted tokens
    discharges the no-explicit-zero premise of date selection. -/
theorem valid_table (r : Selectors)
    (origin : ∀ entry ∈ r.weekdays, ∃ bs, decode bs = some entry) : validKeys r := by
  intro w hw
  obtain ⟨bs,h⟩ := origin _ hw
  exact (rank_domain bs 0 w h).1 rfl

theorem zero_key (bs : List Nat) (rank : Option Int) (w : Int)
    (h : decode bs = some (rank,w)) :
    rank.getD 0 = 0 ↔ code bs = some w := by
  cases rank with
  | none =>
    obtain ⟨pre,name,rfl,hw,hp⟩ := (decode_exact _ _ _).mp h
    change pre = [] at hp
    simp [hp,hw]
  | some n =>
    have nz := (rank_domain _ _ _ h).1
    have missing : code bs ≠ some w := by
      intro hw
      have plain : decode bs = some (none,w) :=
        (decode_exact _ _ _).mpr ⟨[],bs,rfl,hw,rfl⟩
      rw [plain] at h
      simp at h
    simp [nz,missing]

end Occura.WeekdayToken
