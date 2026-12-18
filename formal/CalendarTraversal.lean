import CalendarProbe
import ParsedZone

namespace Occura.CalendarTraversal
open ParsedZone PreparedVisits CalendarProbe CalendarSeek ZonedPages ZonedCompile
  ZonedHorizon ZoneTable BudgetQuery Denotation

structure Grid (s : Source) (r : StartRule.Input) where
  ready : Ready s r
  positions : List Int
  same : Normalization.same positions r.positions
  sort : List Nat → List Nat
  sorted : Sorted sort

variable {s : Source} {r : StartRule.Input}
/-- The general traversal path. Plain fixed UTC plans can instead use
    the separately modeled rank optimization in Pagination.grid. -/
def first (r : StartRule.Input) (lower : Int) : Nat :=
  let f := r.fields.freq
  let w := Ranked.width f
  let base := if f = .weekly then Periods.start r.fields.wkst (r.seed/86400) * 86400
              else r.seed / w * w
  if 0 < w then (max 0 (lower - base) / (w * r.interval)).toNat
  else (quotient (decide (f = .yearly)) r.seed r.interval lower).toNat

theorem first_exact (r : StartRule.Input) (lower : Int) :
    first r lower = Seek.index (ParsedEvaluation.indexedFields r) r.seed r.interval lower := by
  cases h : r.fields.freq <;>
    simp [first,Seek.index,ParsedEvaluation.indexedFields,h,Ranked.width,quotient,origin,CalendarSeek.span]


def plan (s : Source) (r : StartRule.Input) (n : Nat) := expectedPlan (input s r n)

def lowerKey (s : Source) (lo : Int) :=
  lo + (extrema s.zone.initial s.zone.initial s.zone.changes).1

/-- A COUNT quota requires replay even when earlier hits were excluded.
    Other rules can seek, and UTC UNTIL can disable the rule altogether. -/
def indices (_g : Grid s r) (n : Nat) (lo hi : Int) :=
  let suffix := (List.range n).drop (first r (lowerKey s lo))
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
  have seek := first_exact r (lowerKey s lo)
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

/-- The calendar grid stops in month units. The fixed grid stops in
    seconds, even for a partial week at either end of the era. -/
def live (r : StartRule.Input) (i : Nat) : Prop :=
  if 0 < Ranked.width r.fields.freq then
    (Candidates.bounds r.fields r.seed r.interval i).1 < 315537897600
  else code (decide (r.fields.freq = .yearly)) r.seed r.interval i < 119988

def Last (_g : Grid s r) (n : Nat) := ∀ i, i < n ↔ live r i
/-- The initial seek can land beyond the civil era when the minimum
    offset is positive. It must still satisfy the Rust probe bounds. -/
theorem fixed_probes (g : Grid s r) (fixed : 0 < Ranked.width r.fields.freq)
    (lower : Int) (range : -86400 ≤ lower ∧ lower ≤ 315537984000) (i : Nat)
    (probe : i = 0 ∨ i = first r lower ∨ ∃ j, i = j+1 ∧ live r j) :
    let w := Ranked.width r.fields.freq
    let d := w * r.interval
    (i : Int) ≤ 315537984001 ∧ (i : Int)*d ≤ 315537984000 + 2*d := by
  have v := ParsedZone.valid _ _ g.ready 0
  have hs : 0 ≤ r.seed ∧ r.seed < 315537897600 := ⟨v.1,v.2.1⟩
  have valid := StartRule.interval _ _ _ _ g.ready.parsed.1
  intro w d
  let b := if r.fields.freq = .weekly then Periods.start r.fields.wkst (r.seed/86400)*86400
           else r.seed / w * w
  obtain ⟨bl,bu,bs,sb,aligned,wu,wd,du⟩ :=
    Ranked.constructor_domain r.fields.freq r.fields.wkst r.seed r.interval fixed hs valid
  change b ≤ r.seed at bs
  change r.seed < b+w at sb
  change w ≤ d at wd
  change 0 < w at fixed
  have dp : 0 < d := by omega
  have ge := Int.mul_le_mul_of_nonneg_left (show 1 ≤ d by omega) (Int.natCast_nonneg i)
  rw [Int.mul_one] at ge
  have twice (large : 2 ≤ d) : (i : Int)*2 ≤ i*d :=
    Int.mul_le_mul_of_nonneg_left large (Int.natCast_nonneg i)
  rcases probe with zero | initial | ⟨j,rfl,liveAt⟩
  · subst i; simp; omega
  · have q : (i : Int) = max 0 (lower-b) / d := by
      rw [initial,first,ite_eq_left fixed,Int.toNat_of_nonneg]
      exact Int.ediv_nonneg (by omega) (Int.le_of_lt dp)
    have bound := (Int.le_ediv_iff_mul_le dp).mp (Int.le_of_eq q)
    -- Offset slack can exceed a full stride on subdaily grids.
    by_cases large : 2 ≤ d
    · have := twice large; omega
    have one : d = 1 := by omega
    rw [one, Int.mul_one] at bound
    rw [one] at wd
    rw [one,Int.mul_one]
    omega
  · rw [live,ite_eq_left fixed] at liveAt
    have bound : Candidates.bounds r.fields r.seed r.interval j =
        (b+j*d,b+j*d+w) := Ranked.grid_bounds_exact _ _ _ _ _ _ fixed ⟨bs,sb⟩ aligned
    rw [bound] at liveAt
    dsimp only at liveAt
    have prev := Int.mul_le_mul_of_nonneg_left (show 1 ≤ d by omega) (Int.natCast_nonneg j)
    rw [Int.mul_one] at prev
    simp only [Int.natCast_succ,Int.add_mul,Int.one_mul]
    by_cases large : 2 ≤ d
    · have stronger := Int.mul_le_mul_of_nonneg_left large (Int.natCast_nonneg j)
      omega
    have one : d = 1 := by omega
    rw [one] at wd
    omega


theorem finite (g : Grid s r) : ∃ n ≤ Horizon.count r.fields.freq, Last g n := by
  have v := ParsedZone.valid _ _ g.ready 0
  have hs : 0 ≤ r.seed ∧ r.seed < 315537897600 := ⟨v.1,v.2.1⟩
  have pos := StartRule.interval _ _ _ _ g.ready.parsed.1
  by_cases fixed : 0 < Ranked.width r.fields.freq
  · have endBound := Horizon.after r.fields r.seed r.interval (Horizon.count r.fields.freq)
      hs pos.1 (Nat.le_refl _)
    obtain ⟨n,lim,stop,earlier⟩ := Seek.least_stop
      (fun i => 315537897600 ≤ (Candidates.bounds r.fields r.seed r.interval i).1)
      (Horizon.count r.fields.freq) endBound
    refine ⟨n,lim,?_⟩
    intro i
    rw [live,ite_eq_left fixed]
    refine ⟨fun lt => Int.lt_of_not_ge (earlier i lt),fun h => ?_⟩
    apply Nat.lt_of_not_ge
    intro ge
    have := Window.starts r.fields r.seed r.interval n i pos.1 ge
    omega
  obtain ⟨n,lim,ok,_⟩ := terminal (decide (r.fields.freq = .yearly)) r.seed r.interval hs pos
  refine ⟨n,?_,by simpa only [Last,live,ite_eq_right fixed] using ok⟩
  cases h : r.fields.freq <;> simp [Ranked.width,h,Horizon.count] at fixed ⊢
  · exact lim
  · have bound := Int.mul_le_mul_of_nonneg_left (show 12 ≤ 12*r.interval by omega)
      (Int.natCast_nonneg 9999)
    have := (Seek.containing r.seed hs.1 hs.2).1
    apply Nat.le_of_not_lt
    intro lt
    have bad := (ok 9999).mp lt
    simp [code,h,origin,CalendarSeek.span] at bad
    omega

theorem stops (g : Grid s r) (n : Nat) (last : Last g n) (hi : Int) :
    Stops (plan s r n) hi n := by
  have v := ParsedZone.valid _ _ g.ready n
  have done : ¬ live r n := fun h => Nat.lt_irrefl n ((last n).mpr h)
  unfold Stops key
  change min 315537897600 _ ≤ max 0 (Candidates.bounds (ParsedEvaluation.indexedFields r)
    r.seed r.interval n).1
  unfold live at done
  split at done
  · have eq : Candidates.bounds (ParsedEvaluation.indexedFields r) r.seed r.interval n =
        Candidates.bounds r.fields r.seed r.interval n := rfl
    rw [eq]
    omega
  rename_i nonfixed
  let annual := decide (r.fields.freq = .yearly)
  have freq : r.fields.freq = if annual then .yearly else .monthly := by
    cases h : r.fields.freq <;> simp [Ranked.width,annual,h] at nonfixed ⊢
  have late := Window.months _ _ (Int.le_of_not_gt done)
  rw [show Candidates.monthStart 119988 = 315537897600 by decide] at late
  rw [boundaries (ParsedEvaluation.indexedFields r) annual r.seed r.interval n freq ⟨v.1,v.2.1⟩]
  dsimp only [annual]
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
