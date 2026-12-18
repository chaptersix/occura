import Positive

namespace Occura.SelectorToken
open BasicUTC Positive

/-- Numeric productions of RFC 5545 §3.3.10. The weekday production
    here describes only its optional numeric prefix when present. -/
inductive Part where
  | month | monthDay | week | weekday | yearDay | position
  deriving DecidableEq

def limit : Part → Nat
  | .month => 12
  | .monthDay => 31
  | .week | .weekday => 53
  | .yearDay | .position => 366

def width : Part → Nat
  | .yearDay | .position => 3
  | _ => 2

def magnitude (p : Part) (ds : List Nat) (n : Nat) :=
  ds ≠ [] ∧ ds.length ≤ width p ∧ (∀ b ∈ ds, digit b) ∧
  value ds = n ∧ 1 ≤ n ∧ n ≤ limit p

def spells (p : Part) (bs : List Nat) (x : Int) :=
  ∃ ds n, magnitude p ds n ∧
    ((bs = ds ∧ x = n) ∨ (p ≠ .month ∧ bs = 43 :: ds ∧ x = n) ∨
     (p ≠ .month ∧ bs = 45 :: ds ∧ x = -(n : Int)))

def splitSign (p : Part) (bs : List Nat) : Bool × List Nat :=
  match bs with
  | 43 :: ds => (false, if p = .month then bs else ds)
  | 45 :: ds => if p = .month then (false,bs) else (true,ds)
  | _ => (false,bs)

def parse (p : Part) (bs : List Nat) : Option Int :=
  let (negative,ds) := splitSign p bs
  let n := wide ds 0
  if ds.length ≤ width p ∧ (∀ b ∈ ds, digit b) ∧ 0 < n ∧ n ≤ limit p
  then some (if negative then -(n : Int) else n) else none

theorem unsigned (p : Part) (ds : List Nat) (n : Nat) (h : magnitude p ds n) :
    splitSign p ds = (false,ds) := by
  cases ds with
  | nil => rfl
  | cons b bs =>
    have hb := h.2.2.1 b (by simp)
    unfold digit at hb
    unfold splitSign
    split <;> grind

theorem exact (p : Part) (bs : List Nat) (x : Int) :
    parse p bs = some x ↔ spells p bs x := by
  unfold parse
  simp only [wideExact,Nat.zero_mul,Nat.zero_add]
  constructor
  · cases eq : splitSign p bs with
    | mk neg ds =>
      dsimp only
      split
      · rename_i h
        intro e
        have nonempty : ds ≠ [] := by
          intro empty
          simp [empty,value] at h
        refine ⟨ds,value ds,⟨nonempty,h.1,h.2.1,rfl,h.2.2⟩,?_⟩
        unfold splitSign at eq
        split at eq <;> by_cases m : p = .month <;> simp_all
      · simp
  · rintro ⟨ds,n,h,sign⟩
    have plain := unsigned p ds n h
    obtain ⟨_,size,digits,eq,pos,upper⟩ := h
    have ok : ds.length ≤ width p ∧ (∀ b ∈ ds, digit b) ∧ 0 < value ds ∧ value ds ≤ limit p :=
      ⟨size,digits,by omega,by omega⟩
    rcases sign with ⟨rfl,rfl⟩ | ⟨m,rfl,rfl⟩ | ⟨m,rfl,rfl⟩
    · rw [plain]; dsimp only; rw [ite_eq_left ok,eq]; rfl
    all_goals simp only [splitSign,m,ite_false]; rw [ite_eq_left ok,eq]; rfl

theorem rejection (p : Part) (bs : List Nat) :
    parse p bs = none ↔ ¬ ∃ x, spells p bs x := by
  simp only [← exact]
  cases parse p bs <;> simp

theorem domain (p : Part) (bs : List Nat) (x : Int) (ok : parse p bs = some x) :
    bs.length ≤ 4 ∧ x ≠ 0 ∧ -(limit p : Int) ≤ x ∧ x ≤ limit p ∧
    (p = .month → 0 < x) := by
  obtain ⟨ds,n,⟨_,size,_,_,pos,upper⟩,sign⟩ := (exact p bs x).mp ok
  have : width p ≤ 3 := by cases p <;> decide
  rcases sign with ⟨rfl,rfl⟩ | ⟨m,rfl,rfl⟩ | ⟨m,rfl,rfl⟩ <;>
    (try simp only [List.length_cons]) <;> refine ⟨by omega,by omega,by omega,by omega,?_⟩ <;> grind

end Occura.SelectorToken
