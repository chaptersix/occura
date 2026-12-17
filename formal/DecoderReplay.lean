import ValidatedRule

namespace Occura.DecoderReplay
open RuleDecoder PartScan RawRule Candidates

/-- One slot for each name in allTags order. Empty slots denote absence.
    UNTIL carries basis then civil tick. BYDAY stores ordinal/day pairs. -/
def frequency : Frequency → Int
  | .secondly => 0
  | .minutely => 1
  | .hourly => 2
  | .daily => 3
  | .weekly => 4
  | .monthly => 5
  | .yearly => 6

def put {α : Type} (le : α → α → Bool) (x : α) : List α → List α
  | [] => [x]
  | y :: ys => if le x y then x :: y :: ys else y :: put le x ys

def canonical {α : Type} (le : α → α → Bool) (xs : List α) [BEq α] :=
  xs.eraseDups.foldr (put le) []

theorem put_mem (le : Int → Int → Bool) (x y : Int) (xs : List Int) :
    x ∈ put le y xs ↔ x = y ∨ x ∈ xs := by
  induction xs with
  | nil => simp [put]
  | cons z zs ih =>
    rw [put]
    split <;> simp [ih] <;> grind
def ordered (xs : List Int) := canonical (· ≤ ·) xs

def days (xs : List (Option Int × Int)) :=
  let pairs := xs.map (fun x => (x.1.getD 0,x.2))
  let sorted := canonical (fun a b =>
    decide (a.1 < b.1 ∨ (a.1 = b.1 ∧ a.2 ≤ b.2))) pairs
  sorted.flatMap (fun p => [p.1,p.2])

def encode : Payload → List Int
  | .frequency f => [frequency f]
  | .positive n => [n]
  | .untilValue b t => [match b with | .utc => 0 | .floating => 1 | .date => 2,t]
  | .numbers ns => ordered ns
  | .weekdays ws => days ws
  | .clock ns => ordered (ns.map Int.ofNat)
  | .weekStart w => [w]

def defaults : Tag → List Int
  | .interval => [1]
  | .weekStart => [0]
  | _ => []

def slot (ps : List (Tag × Payload)) (t : Tag) :=
  match ps.lookup t with
  | some p => encode p
  | none => defaults t

def snapshot (text : String) :=
  ((ValidatedRule.parse false (ascii text)).toOption).map fun ps => allTags.map (slot ps)

theorem membership (xs : List Int) (x : Int) :
    x ∈ ordered xs ↔ x ∈ xs := by
  unfold ordered canonical
  rw [← List.mem_eraseDups (a := x) (l := xs)]
  induction xs.eraseDups with
  | nil => simp
  | cons y ys ih => simp [put_mem,ih]

theorem present (ps : List (Tag × Payload)) (t : Tag) (p : Payload)
    (unique : (ps.map Prod.fst).Nodup) (h : (t,p) ∈ ps) :
    slot ps t = encode p := by
  induction ps with
  | nil => contradiction
  | cons a ps ih =>
    simp only [List.map_cons,List.nodup_cons] at unique
    rcases List.mem_cons.mp h with rfl | tail
    · simp [slot]
    · have ne : t ≠ a.1 := by
        intro eq
        exact unique.1 (eq ▸ List.mem_map.mpr ⟨(t,p),tail,rfl⟩)
      simpa [slot,List.lookup,show (t == a.1) = false by exact beq_eq_false_iff_ne.mpr ne] using ih unique.2 tail

end Occura.DecoderReplay
