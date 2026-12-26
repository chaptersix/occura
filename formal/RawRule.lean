import PartScan

namespace Occura.RawRule
open PartScan

abbrev Bytes := List Nat
variable {α : Type} {ε : Type}

inductive Problem (ε : Type) where
  | limit | nonAscii | missingEquals | empty | decoder (e : ε) | duplicate (tag : Tag)

def upper (b : Nat) := if 97 ≤ b ∧ b ≤ 122 then b - 32 else b

abbrev Decoder (ε α : Type) := Bytes → Bytes → Except ε (Tag × α)

def read (decode : Decoder ε α) (token : Bytes) : Except (Problem ε) (Tag × α) :=
  let name := token.takeWhile (· != 61)
  match token.dropWhile (· != 61) with
  | [] => .error .missingEquals
  | _ :: value =>
    if name.isEmpty || value.isEmpty then .error .empty
    else (decode name value).mapError Problem.decoder

/-- Only the first equals separates the two fields. -/
theorem fields (decode : Decoder ε α) (name value : Bytes) (clean : 61 ∉ name) :
    read decode (name ++ 61 :: value) =
      if name.isEmpty || value.isEmpty then .error .empty
      else (decode name value).mapError Problem.decoder := by
  have h : ∀ b ∈ name, (b != 61) = true := by simp; grind
  simp [read,List.takeWhile_append_of_pos h,List.dropWhile_append_of_pos h]

theorem no_separator (decode : Decoder ε α) (token : Bytes) (clean : 61 ∉ token) :
    read decode token = .error .missingEquals := by
  have h : ∀ b ∈ token, (b != 61) = true := by simp; grind
  have d := List.dropWhile_append_of_pos (l₂ := []) h
  simp at d
  simp [read,d]

abbrev Result (ε α : Type) := Except (Nat × Problem ε) (List (Tag × α))

def collect (decode : Decoder ε α) (seen : List Tag) (i : Nat) :
    List Bytes → Result ε α
  | [] => .ok []
  | t :: rest =>
    match read decode t with
    | .error e => .error (i,e)
    | .ok p =>
      if p.1 ∈ seen then .error (i,.duplicate p.1)
      else (collect decode (seen ++ [p.1]) (i+1) rest).map (p :: ·)

def outcome : Result ε α → Option Failure
  | .ok _ => none
  | .error (i,.duplicate t) => some (.duplicate i t)
  | .error (i,_) => some (.token i)

def tagOf (decode : Decoder ε α) (t : Bytes) :=
  (read decode t).toOption.map Prod.fst

theorem correspondence (decode : Decoder ε α) (seen : List Tag) (i : Nat)
    (ts : List Bytes) :
    outcome (collect decode seen i ts) = scan seen i (ts.map (tagOf decode)) := by
  induction ts generalizing seen i with
  | nil => rfl
  | cons t ts ih =>
    simp only [List.map_cons,tagOf,collect]
    cases h : read decode t with
    | error e =>
      have ht : ∀ k, e ≠ .duplicate k := by
        intro k eq
        subst e
        simp only [read] at h
        split at h
        · cases h
        · rename_i a value he
          split at h
          · cases h
          · cases hd : decode (t.takeWhile (· != 61)) value <;> simp [hd,Except.mapError] at h
      cases e <;> try rfl
      exact (ht _ rfl).elim
    | ok p =>
      change outcome _ = scan seen i (some p.1 :: ts.map (tagOf decode))
      simp only [scan]
      split
      · rfl
      · rw [← ih]
        cases collect decode (seen ++ [p.1]) (i+1) ts <;> rfl

/-- One separator at the end adds no part. -/
def trimmed (text : Bytes) :=
  if text.getLast? = some 59 then text.dropLast else text

def tokens (text : Bytes) := (trimmed (text.map upper)).splitOn 59

def parseRaw (decode : Decoder ε α) (text : Bytes) : Result ε α :=
  if text.length > 65536 then .error (0,.limit)
  else if text.any (· ≥ 128) then .error (0,.nonAscii)
  else collect decode [] 0 (tokens text)

theorem raw_scan (decode : Decoder ε α) (text : Bytes)
    (size : text.length ≤ 65536) (ascii : text.any (· ≥ 128) = false) :
    outcome (parseRaw decode text) =
      scan [] 0 (((tokens text).take 15).map (tagOf decode)) := by
  simp only [parseRaw,ite_eq_right (Nat.not_lt.mpr size),ascii,Bool.false_eq_true,ite_false]
  rw [correspondence,scan_horizon,List.map_take]

theorem payloads (decode : Decoder ε α) (ts : List Bytes)
    (seen : List Tag) (i : Nat) (ps : List (Tag × α))
    (h : collect decode seen i ts = .ok ps) :
    ts.map (read decode) = ps.map Except.ok := by
  induction ts generalizing seen i ps with
  | nil => simp [collect] at h; simp [← h]
  | cons t ts ih =>
    simp only [collect] at h
    split at h
    · contradiction
    · rename_i p hp
      split at h
      · contradiction
      · cases e : collect decode (seen ++ [p.1]) (i+1) ts with
        | error err => simp [e,Except.map] at h
        | ok rest =>
          simp [e,Except.map] at h
          subst ps
          simp [hp,ih _ _ _ e]

end Occura.RawRule
