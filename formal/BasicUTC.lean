import DateTime

namespace Occura.BasicUTC
open Occura.DateTime Occura.Clock

/-- ASCII byte codes as naturals. Follow RFC 5234 §2.3 for the quoted
    literals of RFC 5545 §§3.3.5, 3.3.12, accepting
    lowercase literal letters on input. The UTC form requires a Z suffix. -/
def digit (b : Nat) := 48 ≤ b ∧ b ≤ 57
instance (b : Nat) : Decidable (digit b) := by unfold digit; infer_instance

def pair (a b : Nat) := 10 * (a - 48) + (b - 48)

def lexical : List Nat → Option Fields
  | [a,b,c,d,e,f,g,h,t,i,j,k,l,m,n,z] =>
    if digit a ∧ digit b ∧ digit c ∧ digit d ∧ digit e ∧ digit f ∧ digit g ∧ digit h ∧
       (t = 84 ∨ t = 116) ∧ digit i ∧ digit j ∧ digit k ∧ digit l ∧ digit m ∧ digit n ∧
       (z = 90 ∨ z = 122) then
      some ((↑(100 * pair a b + pair c d), pair e f, pair g h), ↑(pair i j), ↑(pair k l), ↑(pair m n))
    else none
  | _ => none

def two (x : Nat) := [48 + x / 10, 48 + x % 10]

def spelling (f : Fields) (t z : Nat) :=
  two (f.1.1.toNat / 100) ++ two (f.1.1.toNat % 100) ++ two f.1.2.1 ++ two f.1.2.2 ++
  [t] ++ two f.2.1.toNat ++ two f.2.2.1.toNat ++ two f.2.2.2.toNat ++ [z]

def letters (t z : Nat) := (t = 84 ∨ t = 116) ∧ (z = 90 ∨ z = 122)

theorem decimal (a b : Nat) (ha : digit a) (hb : digit b) :
    pair a b < 100 ∧ two (pair a b) = [a,b] := by
  unfold digit at *
  simp [pair, two, List.cons.injEq]
  omega

theorem shape (xs : List Nat) (f : Fields) (h : lexical xs = some f) :
    ∃ t z, letters t z ∧ xs = spelling f t z := by
  unfold lexical at h
  split at h
  · rename_i a b c d e g i j t k l m n p q z
    split at h
    · rename_i ok
      obtain ⟨ha,hb,hc,hd,he,hg,hi,hj,ht,hk,hl,hm,hn,hp,hq,hz⟩ := ok
      cases h
      refine ⟨t,z,⟨ht,hz⟩,?_⟩
      have y : (100 * pair a b + pair c d) / 100 = pair a b ∧
          (100 * pair a b + pair c d) % 100 = pair c d := by
        have := (decimal c d hc hd).1
        omega
      simp only [spelling, Int.toNat_natCast, y.1, y.2, (decimal a b ha hb).2,
        (decimal c d hc hd).2, (decimal e g he hg).2, (decimal i j hi hj).2,
        (decimal k l hk hl).2, (decimal m n hm hn).2, (decimal p q hp hq).2]
      rfl
    · contradiction
  · contradiction

theorem writePair (x : Nat) (h : x < 100) :
    digit (48 + x / 10) ∧ digit (48 + x % 10) ∧
    pair (48 + x / 10) (48 + x % 10) = x := by
  unfold digit pair
  omega

theorem dayBound (y : Int) (m : Nat) (h : m ≤ 12) : Civil.length y m ≤ 31 := by
  unfold Civil.length
  cases Gregorian.leapTest y <;>
    have : m = 0 ∨ m = 1 ∨ m = 2 ∨ m = 3 ∨ m = 4 ∨ m = 5 ∨ m = 6 ∨
      m = 7 ∨ m = 8 ∨ m = 9 ∨ m = 10 ∨ m = 11 ∨ m = 12 := by omega
  all_goals rcases this with (_|_|_|_|_|_|_|_|_|_|_|_|_) <;> subst m <;> decide

theorem readSpelling (f : Fields) (t z : Nat) (hf : admissible f) (hl : letters t z) :
    lexical (spelling f t z) = some f := by
  obtain ⟨⟨y,m,d⟩,h,i,s⟩ := f
  change Civil.supported y m d ∧ validTime h i s at hf
  unfold Civil.supported Civil.valid validTime at hf
  have bd := dayBound y m hf.1.2.2.2.1
  obtain ⟨a,b,c⟩ := writePair (y.toNat / 100) (by omega)
  obtain ⟨e,g,j⟩ := writePair (y.toNat % 100) (by omega)
  obtain ⟨k,l,n⟩ := writePair m (by omega)
  obtain ⟨o,p,q⟩ := writePair d (by omega)
  obtain ⟨r,u,v⟩ := writePair h.toNat (by omega)
  obtain ⟨w,x,aa⟩ := writePair i.toNat (by omega)
  obtain ⟨ab,ac,ad⟩ := writePair s.toNat (by omega)
  simp only [spelling, two, List.cons_append, List.nil_append, lexical, a,b,c,e,g,j,k,l,n,o,p,q,
    r,u,v,w,x,aa,ab,ac,ad, hl.1, hl.2, and_self, and_true, ↓reduceIte, Option.some.injEq, Prod.mk.injEq]
  omega

def parse (xs : List Nat) := (lexical xs).map validate

theorem exactUTC (xs : List Nat) (tick : Int) :
    parse xs = some (.accepted tick) ↔
    domain tick ∧ ∃ t z, letters t z ∧ xs = spelling (parts tick) t z := by
  unfold parse
  rw [Option.map_eq_some_iff]
  constructor
  · rintro ⟨f,h,v⟩
    obtain ⟨hd,rfl⟩ := (accepted f tick).mp v
    exact ⟨hd,shape xs _ h⟩
  · rintro ⟨hd,t,z,hl,rfl⟩
    have h := decode tick hd
    exact ⟨parts tick,readSpelling _ _ _ ⟨h.1,h.2.1⟩ hl,(accepted _ _).mpr ⟨hd,rfl⟩⟩

def utcSuffix (xs : List Nat) := xs.getLast? = some 90 ∨ xs.getLast? = some 122

instance (xs : List Nat) : Decidable (utcSuffix xs) := by
  unfold utcSuffix
  infer_instance

/-- The public Instant parser requires a UTC marker before considering
    other diagnostics. None denotes an unsupported time basis. -/
def instant (xs : List Nat) : Option Outcome :=
  if utcSuffix xs then some ((parse xs).getD .invalid) else none

theorem suffix (xs : List Nat) (f : Fields) (h : lexical xs = some f) :
    utcSuffix xs ∧ xs.length = 16 := by
  obtain ⟨t,z,hl,rfl⟩ := shape xs f h
  refine ⟨?_,rfl⟩
  change some z = some 90 ∨ some z = some 122
  simpa using hl.2

theorem malformed (xs : List Nat) (h : lexical xs = none) :
    instant xs = if utcSuffix xs then some .invalid else none := by
  simp [instant,parse,h]

theorem instantAccepted (xs : List Nat) (tick : Int) :
    instant xs = some (.accepted tick) ↔
    domain tick ∧ ∃ t z, letters t z ∧ xs = spelling (parts tick) t z := by
  rw [← exactUTC]
  unfold instant
  cases h : lexical xs with
  | none => simp [parse,h]
  | some f => simp [parse,h,(suffix xs f h).1]

theorem instantLeap (xs : List Nat) :
    instant xs = some .unsupportedLeapSecond ↔
    ∃ f, lexical xs = some f ∧ f.2.2.2 = 60 := by
  cases h : lexical xs with
  | none => simp [malformed xs h]
  | some f => simp [instant,parse,h,(suffix xs f h).1,unsupported]

theorem instantInvalid (xs : List Nat) :
    instant xs = some .invalid ↔
    (utcSuffix xs ∧ lexical xs = none) ∨
    ∃ f, lexical xs = some f ∧ f.2.2.2 ≠ 60 ∧ ¬ admissible f := by
  cases h : lexical xs with
  | none => simp [malformed xs h]
  | some f => simp [instant,parse,h,(suffix xs f h).1,invalid]

theorem missingSuffix (xs : List Nat) : instant xs = none ↔ ¬ utcSuffix xs := by
  simp [instant]

/-- All syntactically valid tokens are ASCII, even when the numeric fields
    fail validation. A non-ASCII byte therefore precludes a leap diagnostic. -/
theorem lexicalASCII (xs : List Nat) (f : Fields) (h : lexical xs = some f) :
    ∀ b ∈ xs, b < 128 := by
  unfold lexical at h
  split at h
  · split at h
    · rename_i valid
      simp only [digit] at valid
      intro b member
      simp only [List.mem_cons,List.not_mem_nil,or_false] at member
      omega
    · contradiction
  · contradiction

theorem nonASCII (xs : List Nat) (h : ∃ b ∈ xs, 128 ≤ b) :
    instant xs = if utcSuffix xs then some .invalid else none := by
  apply malformed
  cases eq : lexical xs with
  | none => rfl
  | some f =>
    obtain ⟨b,mem,hi⟩ := h
    exact False.elim (Nat.not_lt_of_ge hi (lexicalASCII xs f eq b mem))

end Occura.BasicUTC
