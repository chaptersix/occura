import ParsedEvaluation
import ZonedPoints

namespace Occura.ParsedZone
open ZonedCompile ZonedPages ZonedHorizon Denotation RawRule

/-- A decoded start and explicit local dates in the same basis. The
    supplied zone must implement that basis (identity for UTC). -/
structure Source where
  basis : RuleShape.Basis
  seed : Int
  text : Bytes
  zone : Zone
  additions : List Int
  exclusions : List Int

structure Ready (s : Source) (r : StartRule.Input) : Prop where
  parsed : StartRule.accepted s.basis s.seed s.text r
  domain : 0 ≤ s.seed ∧ s.seed < 315537897600
  table : ZoneTable.accepted true s.zone.initial s.zone.changes
  index : ∀ l, ZoneTable.partition s.zone.changes l (s.zone.index l)

def input (s : Source) (r : StartRule.Input) (n : Nat) : Input :=
  ⟨ParsedEvaluation.indexedFields r,r.seed,r.positions,r.bound,r.interval,n,
    s.zone,s.additions,s.exclusions⟩

theorem valid (s : Source) (r : StartRule.Input) (ok : Ready s r) (n : Nat) :
    ValidInput (input s r n) := by
  have eq : r.seed = s.seed := by
    obtain ⟨_,_,_,_,rfl⟩ := ok.parsed.1
    rfl
  have range := ok.domain
  rw [← eq] at range
  exact ⟨range.1,range.2,(StartRule.interval _ _ _ _ ok.parsed.1).1,ok.table,ok.index⟩

theorem until_domain (bs : Bytes) (k : RuleDecoder.Basis) (t : Int)
    (ok : RuleDecoder.bound bs = .ok (.untilValue k t)) :
    t < 315537897600 := by
  unfold RuleDecoder.bound at ok
  generalize (if bs.getLast? = some 90 then (RuleDecoder.Basis.utc,bs)
    else if bs.length = 8 then (.date,bs ++ RuleDecoder.ascii "T000000Z")
    else (.floating,bs ++ [90])) = pair at ok
  obtain ⟨basis,stamp⟩ := pair
  simp only at ok
  split at ok
  · rename_i u h
    cases ok
    have d := ((BasicUTC.exactUTC _ _).mp h).1
    exact d.2
  all_goals contradiction

theorem civil (s : Source) (r : StartRule.Input) (ok : Ready s r) : CivilEnd r.bound := by
  obtain ⟨p,f,h,_,rfl⟩ := ok.parsed.1
  intro t eq
  simp only [StartRule.prepare,StartRule.limit,BoundRule.ending] at eq
  split at eq
  · contradiction
  split at eq <;> try contradiction
  all_goals
    rename_i u found
    split at found <;> simp at found
    all_goals
      rename_i v hit
      obtain ⟨bs,decoded⟩ := StartRule.supplied _ _ _ _ h _ _ hit
      have range := until_domain _ _ _ decoded
      cases eq
      omega

def context (s : Source) : ParsedEvaluation.Context :=
  ⟨imagesFor s.zone,s.additions.flatMap (imagesFor s.zone),
    s.exclusions.flatMap (imagesFor s.zone)⟩

theorem reference_set (s : Source) (r : StartRule.Input) (ok : Ready s r) (n : Nat) :
    evaluate (raw (full (input s r n))) =
      evaluate (ParsedEvaluation.full r (context s)) := by
  exact (Normalization.evaluation (ParsedEvaluation.equivalent _ _ _ _ ok.parsed.1)
    (StartRule.base r (context s).resolve (context s).additions (context s).exclusions)
    r.positions (fun _ => Iff.rfl) r.interval (Horizon.count r.fields.freq)).symm

theorem horizon (s : Source) (r : StartRule.Input) (ok : Ready s r) (hi : Int) :
    ∃ n ≤ Horizon.count r.fields.freq, Stops (expectedPlan (input s r n)) hi n ∧
      ∀ i < n, ¬ Stops (expectedPlan (input s r i)) hi i := by
  have v := valid _ _ ok 0
  exact sufficient (expectedPlan (input s r 0))
    ⟨v.1,v.2.1,v.2.2.1,v.2.2.2.1,v.2.2.2.2,rfl⟩ hi

theorem pages (s : Source) (r : StartRule.Input) (ok : Ready s r) (n : Nat)
    (hi lo : Int) (lower : 0 ≤ lo) (calls : List Pagination.Request)
    (stop : Stops (expectedPlan (input s r n)) hi n) :
    let q := input s r n
    (match compile q with
      | .error e => Except.error e
      | .ok p => Except.ok (ZonedPages.client (fetch p hi) lo calls)) =
    (match diagnosis q with
      | some e => Except.error e
      | none => Except.ok (reference (expectedPlan (full q)) hi lo
          ((evaluate (ParsedEvaluation.full r (context s))).filter (Query.window lo hi)) calls)) := by
  rw [← reference_set _ _ ok n]
  exact ZonedHorizon.pages _ (valid _ _ ok n) (civil _ _ ok) hi lo lower calls stop

theorem reference_predicate (s : Source) (r : StartRule.Input) (ok : Ready s r) (n : Nat) :
    denotes (raw (full (input s r n))) = denotes (ParsedEvaluation.full r (context s)) := by
  funext t
  apply propext
  rw [← exact_set,← exact_set,reference_set _ _ ok]

theorem matches_tick (s : Source) (r : StartRule.Input) (ok : Ready s r) (n : Nat)
    (t : Int) (low : 0 ≤ t) (high : t < 315537897600) (work : Nat)
    (stop : Stops (expectedPlan (input s r n)) (t+1) n) :
    let q := input s r n
    ZonedPoints.contract q t (t+1) work
      (fun hit => hit = true ↔ between (denotes (ParsedEvaluation.full r (context s))) 0 315537897600 t)
      (ZonedPoints.run q t (t+1) work (fun hits => !hits.isEmpty)) := by
  rw [← reference_predicate _ _ ok n]
  exact ZonedPoints.membership _ (valid _ _ ok n) (civil _ _ ok) t low high work stop

theorem successor (s : Source) (r : StartRule.Input) (ok : Ready s r) (n : Nat)
    (cursor : Int) (low : 0 ≤ cursor) (work : Nat)
    (stop : Stops (expectedPlan (input s r n)) 315537897600 n) :
    let q := input s r n
    ZonedPoints.contract q (cursor+1) 315537897600 work
      (Optimization.answers (between (denotes (ParsedEvaluation.full r (context s))) 0 315537897600) cursor)
      (ZonedPoints.run q (cursor+1) 315537897600 work List.head?) := by
  rw [← reference_predicate _ _ ok n]
  exact ZonedPoints.successor _ (valid _ _ ok n) (civil _ _ ok) cursor low work stop

end Occura.ParsedZone
