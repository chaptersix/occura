import CalendarProbe
import ParsedZone

namespace Occura.CalendarTraversal
open ParsedZone PreparedVisits CalendarProbe CalendarSeek ZonedPages ZonedCompile
  ZonedHorizon ZoneTable BudgetQuery Denotation

structure Grid (s : Source) (r : StartRule.Input) where
  ready : Ready s r
  annual : Bool
  frequency : r.fields.freq = if annual then .yearly else .monthly
  positions : List Int
  same : Normalization.same positions r.positions
  sort : List Nat → List Nat
  sorted : Sorted sort

variable {s : Source} {r : StartRule.Input}

def plan (s : Source) (r : StartRule.Input) (n : Nat) := expectedPlan (input s r n)

def lowerKey (s : Source) (lo : Int) :=
  lo + (extrema s.zone.initial s.zone.initial s.zone.changes).1

/-- A COUNT quota requires replay even when earlier hits were excluded.
    Other rules can seek, and UTC UNTIL can disable the rule altogether. -/
def indices (g : Grid s r) (n : Nat) (lo hi : Int) :=
  let suffix := (List.range n).drop (quotient g.annual r.seed r.interval (lowerKey s lo)).toNat
  match r.bound with
  | .count _ => List.range n
  | .utc last => if lo < min hi (last+1) then suffix else []
  | .civil _ => suffix
  | .unbounded => if lo < hi then suffix else []

theorem prepared (g : Grid s r) (n : Nat) (is : List Nat) :
    stream r g.positions g.sort is =
      visits (plan s r n).selectors (plan s r n).base r.interval is := by
  rw [slots_exact _ _ _ _ g.ready.parsed.1 g.ready.domain.1 _ g.same _ g.sorted is (context s)]
  have eq := funext (Normalization.period_same
    (ParsedEvaluation.equivalent _ _ _ _ g.ready.parsed.1) r.seed r.interval)
  simp only [visits,StartRule.base,plan,expectedPlan,input,eq]
  rfl

theorem dispatch (g : Grid s r) (n : Nat) (lo hi : Int) (size : Nat) :
    stream r g.positions g.sort (indices g n lo hi) =
      (traversal (plan s r n) lo hi size).stream := by
  have seek := start_index (ParsedEvaluation.indexedFields r) g.annual r.seed
    r.interval (lowerKey s lo) g.frequency
  rw [prepared g n]
  unfold lowerKey at seek
  simp only [indices,seek,traversal,plan,expectedPlan,input,lowerKey,Seek.utcContext]
  cases r.bound <;> dsimp only <;>
    first | rfl | split <;> first | rfl | (rename_i h; simp only [h,↓reduceIte] <;> rfl)

/-- The plan supplies the observer, explicit dates and initial quota.
    Construct the actual sequence of debit slots from the calendar grid. -/
noncomputable def execute (g : Grid s r) (n : Nat) (hi : Int) : Pagination.Fetch :=
  fun lo q =>
    if hi ≤ lo then .done [] else
    let t := traversal (plan s r n) lo hi q.size
    Debit.preload t.context (stream r g.positions g.sort (indices g n lo hi))
      t.remaining t.initial [] q.work

theorem fetch_exact (g : Grid s r) (n : Nat) (hi : Int) :
    execute g n hi = fetch (plan s r n) hi := by
  funext lo q
  simp only [execute,dispatch g n lo hi q.size,fetch,Pagination.Traversal.fetch]

theorem funded (g : Grid s r) (n : Nat) (hi lo : Int) (q : Pagination.Request)
    (enough : (traversal (plan s r n) lo hi q.size).initial.length +
      (indices g n lo hi).length * width g.positions ≤ q.work) :
    execute g n hi lo q ≠ .budget := by
  unfold execute
  split
  · simp
  let t := traversal (plan s r n) lo hi q.size
  let ss := stream r g.positions g.sort (indices g n lo hi)
  have cost := trace_bound t.context ss t.remaining t.initial
  have len : ss.length ≤ (indices g n lo hi).length * width g.positions :=
    stream_bound _ _ _ g.sorted _
  dsimp only
  rw [ne_eq,Debit.full_threshold]
  unfold ss t at *
  omega

def Last (g : Grid s r) (n : Nat) :=
  ∀ i, i < n ↔ code g.annual r.seed r.interval i < 119988

theorem finite (g : Grid s r) : ∃ n ≤ 119988, Last g n := by
  have v := ParsedZone.valid _ _ g.ready 0
  obtain ⟨n,le,live,_⟩ := terminal g.annual r.seed r.interval ⟨v.1,v.2.1⟩
    (StartRule.interval _ _ _ _ g.ready.parsed.1)
  exact ⟨n,le,live⟩

theorem stops (g : Grid s r) (n : Nat) (last : Last g n) (hi : Int) :
    Stops (plan s r n) hi n := by
  have v := ParsedZone.valid _ _ g.ready n
  have endCode : 119988 ≤ code g.annual r.seed r.interval n :=
    Int.le_of_not_gt (fun h => Nat.lt_irrefl n ((last n).mpr h))
  have late := Window.months _ _ endCode
  rw [show Candidates.monthStart 119988 = 315537897600 by decide] at late
  unfold Stops key
  change min 315537897600 _ ≤ max 0 (Candidates.bounds (ParsedEvaluation.indexedFields r)
    r.seed r.interval n).1
  rw [boundaries (ParsedEvaluation.indexedFields r) g.annual r.seed r.interval n g.frequency ⟨v.1,v.2.1⟩]
  dsimp only
  omega

theorem pages (g : Grid s r) (n : Nat) (last : Last g n) (hi lo : Int)
    (lower : 0 ≤ lo) (calls : List Pagination.Request) :
    let q := input s r n
    (match compile q with
      | .error e => Except.error e
      | .ok _ => Except.ok (ZonedPages.client (execute g n hi) lo calls)) =
    (match diagnosis q with
      | some e => Except.error e
      | none => Except.ok (reference (expectedPlan (full q)) hi lo
          ((evaluate (ParsedEvaluation.full r (context s))).filter (Query.window lo hi)) calls)) := by
  intro q
  have result := ParsedZone.pages s r g.ready n hi lo lower calls (stops g n last hi)
  rw [fetch_exact]
  unfold q
  dsimp only at result
  refine Eq.trans ?_ result
  rw [compilation _ (ParsedZone.valid _ _ g.ready n)]
  cases diagnosis (input s r n) <;> rfl

noncomputable def point (g : Grid s r) (n : Nat) (lo hi : Int) (work : Nat)
    (read : List Int → α) : ZonedPoints.Result α :=
  match compile (input s r n) with
  | .error e => .invalid e
  | .ok _ => match execute g n hi lo ⟨0,work⟩ with
    | .budget => .budget
    | .failure e => .fault e
    | .done hits => .success (read hits)

theorem point_exact (g : Grid s r) (n : Nat) (lo hi : Int) (work : Nat)
    (read : List Int → α) :
    point g n lo hi work read = ZonedPoints.run (input s r n) lo hi work read := by
  rw [point,fetch_exact,ZonedPoints.run,compilation _ (ParsedZone.valid _ _ g.ready n)]
  cases diagnosis (input s r n) <;> rfl

theorem membership (g : Grid s r) (n : Nat) (last : Last g n)
    (t : Int) (low : 0 ≤ t) (high : t < 315537897600) (work : Nat) :
    ZonedPoints.contract (input s r n) t (t+1) work
      (fun hit => hit = true ↔ between (denotes (ParsedEvaluation.full r (context s))) 0 315537897600 t)
      (point g n t (t+1) work (fun hits => !hits.isEmpty)) := by
  rw [point_exact]
  exact ParsedZone.matches_tick _ _ g.ready n t low high work (stops g n last _)

theorem successor (g : Grid s r) (n : Nat) (last : Last g n)
    (cursor : Int) (low : 0 ≤ cursor) (work : Nat) :
    ZonedPoints.contract (input s r n) (cursor+1) 315537897600 work
      (Optimization.answers (between (denotes (ParsedEvaluation.full r (context s))) 0 315537897600) cursor)
      (point g n (cursor+1) 315537897600 work List.head?) := by
  rw [point_exact]
  exact ParsedZone.successor _ _ g.ready n cursor low work (stops g n last _)

end Occura.CalendarTraversal
