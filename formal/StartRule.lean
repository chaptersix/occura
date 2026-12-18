import BoundRule
import Positions

namespace Occura.StartRule
open RawRule PartScan ValidatedRule Candidates RuleShape Normalization

/-- Source lists are retained with their original order and multiplicity.
    Expansion uses membership, including for signed positions. -/
def numbers (ps : Parts) (t : Tag) : List Int :=
  match ps.lookup t with
  | some (.numbers ns) => ns
  | some (.clock ns) => ns.map Int.ofNat
  | _ => []

def selectors (ps : Parts) (f : Frequency) : Selectors where
  freq := f
  wkst := match ps.lookup Tag.weekStart with
    | some (.weekStart w) => w
    | _ => 0
  months := (numbers ps .month).map Int.toNat
  weeks := numbers ps .week
  yearDays := numbers ps .yearDay
  monthDays := numbers ps .monthDay
  weekdays := match ps.lookup Tag.day with
    | some (.weekdays ws) => ws
    | _ => []
  hours := numbers ps .hour
  minutes := numbers ps .minute
  seconds := numbers ps .second

def step (ps : Parts) : Int :=
  match ps.lookup Tag.interval with
  | some (.positive n) => n
  | _ => 1

def limit (ps : Parts) : Denotation.Bound :=
  match ps.lookup Tag.count with
  | some (.positive n) => .count n
  | _ => match BoundRule.ending ps with
    | some (.utc t) => .utc t
    | some (.floating t) | some (.date t) => .civil t
    | none => .unbounded

structure Input where
  seed : Int
  fields : Selectors
  positions : List Int
  interval : Int
  bound : Denotation.Bound

def prepare (seed : Int) (ps : Parts) (f : Frequency) : Input :=
  ⟨seed,selectors ps f,numbers ps .position,step ps,limit ps⟩

def ready (b : Basis) (seed : Int) (text : Bytes) (r : Input) : Prop :=
  ∃ bound f, BoundRule.bind b seed text = .ok bound ∧
    frequency bound.parts = some f ∧ r = prepare seed bound.parts f

def matchesStart (r : Input) :=
  Positions.synchronized r.seed r.positions (period r.fields r.seed r.interval 0)

def accepted (b : Basis) (seed : Int) (text : Bytes) (r : Input) :=
  ready b seed text r ∧ matchesStart r

theorem deterministic (b : Basis) (seed : Int) (text : Bytes) (r s : Input)
    (hr : ready b seed text r) (hs : ready b seed text s) : r = s := by
  obtain ⟨p,f,h,hf,rfl⟩ := hr
  obtain ⟨q,g,k,hg,rfl⟩ := hs
  grind

theorem prepares (b : Basis) (seed : Int) (text : Bytes) (p : BoundRule.Bound)
    (h : BoundRule.bind b seed text = .ok p) : ∃ r, ready b seed text r := by
  obtain ⟨_,f,hf,_⟩ := BoundRule.valid_output _ _ _ _ h
  exact ⟨_,p,f,h,hf,rfl⟩

theorem date_fields (seed : Int) (text : Bytes) (r : Input) (h : ready .date seed text r) :
    r.fields.hours = [] ∧ r.fields.minutes = [] ∧ r.fields.seconds = [] := by
  obtain ⟨p,f,bound,_,rfl⟩ := h
  obtain ⟨ps,_,_,_,_,_,_,rfl⟩ := (BoundRule.success _ _ _ _).mp bound
  simp [prepare,selectors,numbers,BoundRule.lookup,BoundRule.keep]

theorem normalized_start (r : Input) (s : Selectors) (qs : List Int)
    (he : Equivalent r.fields s) (hp : same r.positions qs) :
    r.seed ∈ Denotation.select qs (period s r.seed r.interval 0) ↔ matchesStart r := by
  rw [← period_same he,← positions_same hp,Positions.sync_iff]
  rfl

def base (r : Input) (resolve : Int → List Int) (add drop : List Int) : Denotation.Rule :=
  ⟨r.seed,[],r.positions,r.bound,resolve,add,drop⟩

/-- Selected local labels in the first complete period precede resolution,
    clipping, counting, additions and exclusions. -/
theorem first (b : Basis) (seed : Int) (text : Bytes) (r : Input)
    (resolve : Int → List Int) (add drop : List Int) (n : Nat) :
    accepted b seed text r ↔ ready b seed text r ∧
      ∃ xs, (expand r.fields (base r resolve add drop) r.interval (n+1)).periods.head? =
        some xs ∧ seed ∈ Denotation.select r.positions xs := by
  have head : (expand r.fields (base r resolve add drop) r.interval (n+1)).periods.head? =
      some (period r.fields r.seed r.interval 0) := by
    simp [expand,base,List.range_succ_eq_map]
  unfold accepted
  rw [head]
  by_cases hr : ready b seed text r
  · have eq : r.seed = seed := by
      obtain ⟨_,_,_,_,rfl⟩ := hr
      rfl
    simp [matchesStart,Positions.sync_iff,eq]
  · simp [hr]

theorem supplied (b : Basis) (seed : Int) (text : Bytes) (p : BoundRule.Bound)
    (h : BoundRule.bind b seed text = .ok p) (t : Tag) (x : RuleDecoder.Payload)
    (found : p.parts.lookup t = some x) :
    ∃ bs, RuleDecoder.value (b == .date) bs t = .ok x := by
  obtain ⟨ps,_,raw,_,_,_,_,rfl⟩ := (BoundRule.success _ _ _ _).mp h
  have hit : (t,x) ∈ (BoundRule.Bound.mk text (BoundRule.effective b ps)).parts := by
    obtain ⟨a,c,e,_⟩ := List.lookup_eq_some_iff.mp found
    rw [e]; simp
  have mem := (BoundRule.retained b ps (t,x)).mp hit
  obtain ⟨token,_,dec⟩ := (RuleDecoder.collected_field _ _ _ raw _).mp mem.1
  simp only [RawRule.read] at dec
  split at dec
  · contradiction
  · rename_i a bs he
    split at dec
    · contradiction
    · cases hv : RuleDecoder.decode (b == .date) (token.takeWhile (· != 61)) bs with
      | error err => simp [hv,Except.mapError] at dec
      | ok pair =>
        simp [hv,Except.mapError] at dec
        subst pair
        exact ⟨bs,((RuleDecoder.decoded_field _ _ _ _ _).mp hv).2⟩

theorem interval (b : Basis) (seed : Int) (text : Bytes) (r : Input)
    (h : ready b seed text r) : 0 < r.interval ∧ r.interval ≤ 2147483647 := by
  obtain ⟨p,f,bound,_,rfl⟩ := h
  simp only [prepare,step]
  split
  · rename_i n found
    obtain ⟨bs,decoded⟩ := supplied _ _ _ _ bound _ _ found
    have ok := (RuleDecoder.positive_exact _ _ _ (.inr rfl) _).mp decoded
    unfold Positive.accepts Positive.upper at ok
    omega
  · decide

theorem indexed_start (b : Basis) (seed : Int) (text : Bytes) (r : Input)
    (h : ready b seed text r) (hs : 0 ≤ seed) (s : Selectors)
    (eq : Equivalent r.fields s) (qs : List Int) (pos : same r.positions qs)
    (hours : Fields.clean s.hours 24) (minutes : Fields.clean s.minutes 60)
    (seconds : Fields.clean s.seconds 60) :
    seed ∈ Denotation.select qs (Clipping.indexed s seed r.interval 0) ↔
      accepted b seed text r := by
  have sameSeed : r.seed = seed := by
    obtain ⟨_,_,_,_,rfl⟩ := h
    rfl
  rw [Clipping.exact _ _ _ _ hs (interval _ _ _ _ h).1 hours minutes seconds]
  simpa only [sameSeed,accepted,h,true_and] using normalized_start r s qs eq pos

end Occura.StartRule
