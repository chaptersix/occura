import RawRule
import SelectorList
import ClockList

namespace Occura.RuleDecoder
open PartScan RawRule Candidates

def ascii (s : String) : Bytes := s.toList.map Char.toNat

def name : Tag → String
  | .freq => "FREQ"
  | .interval => "INTERVAL"
  | .count => "COUNT"
  | .untilPart => "UNTIL"
  | .month => "BYMONTH"
  | .monthDay => "BYMONTHDAY"
  | .day => "BYDAY"
  | .hour => "BYHOUR"
  | .minute => "BYMINUTE"
  | .second => "BYSECOND"
  | .yearDay => "BYYEARDAY"
  | .week => "BYWEEKNO"
  | .position => "BYSETPOS"
  | .weekStart => "WKST"

def lookup (bs : Bytes) := allTags.find? (fun t => ascii (name t) == bs)

theorem names (t : Tag) : lookup (ascii (name t)) = some t := by
  cases t <;> decide

def frequencies : List (String × Frequency) :=
  [("SECONDLY",.secondly),("MINUTELY",.minutely),("HOURLY",.hourly),
   ("DAILY",.daily),("WEEKLY",.weekly),("MONTHLY",.monthly),("YEARLY",.yearly)]

inductive Basis where
  | utc | floating | date
  deriving DecidableEq

/-- Lists retain source order and multiplicity before normalization. -/
inductive Payload where
  | frequency (f : Frequency)
  | positive (n : Nat)
  | untilValue (basis : Basis) (tick : Int)
  | numbers (ns : List Int)
  | weekdays (ws : List (Option Int × Int))
  | clock (ns : List Nat)
  | weekStart (w : Int)

inductive Issue where
  | unknown | invalid | leap
  deriving DecidableEq

def require {α : Type} (x : Option α) : Except Issue α :=
  match x with
  | some a => .ok a
  | none => .error .invalid

def clockItem (date : Bool) (p : ClockSelector.Part) (bs : Bytes) : Except Issue Nat :=
  match ClockSelector.parse p bs with
  | .invalid => .error .invalid
  | .leap => if date then .ok 60 else .error .leap
  | .value n => .ok n

theorem clock_exact (date : Bool) (p : ClockSelector.Part) (bs : Bytes) (n : Nat) :
    clockItem date p bs = .ok n ↔
    (ClockSelector.spells bs n ∧ n ≤ ClockSelector.limit p ∧ n ≠ 60) ∨
    (date = true ∧ n = 60 ∧ p = .second ∧ bs = [54,48]) := by
  rw [← ClockSelector.valueExact,← ClockSelector.leapExact]
  cases h : ClockSelector.parse p bs <;> cases date <;> simp [clockItem,h,eq_comm]

def bound (bs : Bytes) : Except Issue Payload :=
  let (basis,stamp) : Basis × Bytes :=
    if bs.getLast? = some 90 then (.utc,bs)
    else if bs.length = 8 then (.date,bs ++ ascii "T000000Z")
    else (.floating,bs ++ [90])
  match BasicUTC.parse stamp with
  | some (.accepted t) => .ok (.untilValue basis t)
  | some .unsupportedLeapSecond => .error .leap
  | _ => .error .invalid

def numeric (p : SelectorToken.Part) (bs : Bytes) : Except Issue Payload :=
  (require ((bs.splitOn 44).mapM (SelectorToken.parse p))).map Payload.numbers

def clockList (date : Bool) (p : ClockSelector.Part) (bs : Bytes) : Except Issue Payload :=
  ((bs.splitOn 44).mapM (clockItem date p)).map Payload.clock

def value (date : Bool) (bs : Bytes) : Tag → Except Issue Payload
  | .freq => (require (frequencies.find? (fun x => ascii x.1 == bs))).map
      (fun x => .frequency x.2)
  | .interval | .count => (require (Positive.scan bs 0)).map Payload.positive
  | .untilPart => bound bs
  | .month => numeric .month bs
  | .monthDay => numeric .monthDay bs
  | .week => numeric .week bs
  | .yearDay => numeric .yearDay bs
  | .position => numeric .position bs
  | .day => (require ((bs.splitOn 44).mapM WeekdayToken.decode)).map Payload.weekdays
  | .weekStart => (require (WeekdayToken.code bs)).map Payload.weekStart
  | .hour => clockList date .hour bs
  | .minute => clockList date .minute bs
  | .second => clockList date .second bs

def decode (date : Bool) : Decoder Issue Payload := fun key bs =>
  match lookup key with
  | none => .error .unknown
  | some t => (value date bs t).map (fun x => (t,x))

theorem dispatch (date : Bool) (t : Tag) (bs : Bytes) :
    decode date (ascii (name t)) bs = (value date bs t).map (fun x => (t,x)) := by
  simp [decode,names]

theorem numeric_exact (p : SelectorToken.Part) (bs : Bytes) (xs : List Int) :
    numeric p bs = .ok (.numbers xs) ↔
    (bs.splitOn 44).mapM (SelectorToken.parse p) = some xs := by
  unfold numeric
  cases (bs.splitOn 44).mapM (SelectorToken.parse p) <;> simp [require,Except.map]

theorem positive_exact (date : Bool) (bs : Bytes) (t : Tag)
    (kind : t = .count ∨ t = .interval) (n : Nat) :
    value date bs t = .ok (.positive n) ↔ Positive.accepts bs n := by
  rw [← Positive.exactValue]
  rcases kind with rfl | rfl <;> cases h : Positive.scan bs 0 <;>
    simp [value,h,require,Except.map]

theorem decoded_field (date : Bool) (key bs : Bytes) (t : Tag) (x : Payload) :
    decode date key bs = .ok (t,x) ↔ key = ascii (name t) ∧ value date bs t = .ok x := by
  constructor
  · unfold decode
    cases h : lookup key with
    | none => simp
    | some u =>
      have eq := List.find?_some h
      simp only
      cases hv : value date bs u <;> simp [Except.map] at *
      grind
  · rintro ⟨rfl,h⟩
    rw [dispatch,h]
    rfl

theorem collected_field (date : Bool) (text : Bytes) (ps : List (Tag × Payload))
    (ok : parseRaw (decode date) text = .ok ps) (p : Tag × Payload) :
    p ∈ ps ↔ ∃ token ∈ tokens text, read (decode date) token = .ok p := by
  unfold parseRaw at ok
  split at ok
  · contradiction
  split at ok
  · contradiction
  have eq := payloads _ _ _ _ _ ok
  have h := congrArg (fun xs => Except.ok p ∈ xs) eq
  simpa using (Iff.of_eq h).symm

end Occura.RuleDecoder
