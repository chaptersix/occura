import ZonedCompile

namespace Occura.ZonedHorizon
open Candidates Denotation Debit BudgetQuery Work ZoneTable Pagination ZonedPages ZonedCompile

def key (p : Plan) (hi : Int) :=
  min 315537897600 (hi + (extrema p.zone.initial p.zone.initial p.zone.changes).2)

def Stops (p : Plan) (hi : Int) (n : Nat) :=
  key p hi ≤ max 0 (bounds p.selectors p.base.seed p.stride n).1

def CivilEnd (b : Bound) := ∀ t, b = .civil t → t < 315537897600

theorem sufficient (p : Plan) (valid : Valid p) (hi : Int) :
    ∃ n ≤ Horizon.count p.selectors.freq, Stops p hi n ∧ ∀ i < n, ¬ Stops p hi i := by
  apply Seek.least_stop
  have last := Horizon.after p.selectors p.base.seed p.stride (Horizon.count p.selectors.freq)
    ⟨valid.1,valid.2.1⟩ valid.2.2.1 (Nat.le_refl _)
  unfold Stops key
  omega

theorem stable (p : Plan) (valid : Valid p) (civil : CivilEnd p.base.bound)
    (hi : Int) (stop : Stops p hi p.periods) :
    fetch p hi = fetch {p with periods := Horizon.count p.selectors.freq} hi := by
  funext lo q
  have bound (c : Context) (quota k : Nat)
      (inRange : c.civilStop ≤ 315537897600)
      (early : Seek.horizonKey c ≤ key p hi) :
      preload c (visits p.selectors p.base p.stride ((List.range p.periods).drop k))
          quota (extras c hi p.base.additions) [] q.work =
      preload c (visits p.selectors p.base p.stride
          ((List.range (Horizon.count p.selectors.freq)).drop k))
          quota (extras c hi p.base.additions) [] q.work :=
    Seek.full_horizon p.selectors p.base p.stride valid.2.2.1 ⟨valid.1,valid.2.1⟩
      c inRange k p.periods quota q.work _ (Int.le_trans early stop)
  unfold fetch
  split
  · rfl
  rename_i before
  have lt : lo < hi := by omega
  simp only [traversal,Traversal.fetch,machineQuota,rule,expand]
  cases h : p.base.bound with
  | count n =>
    have b := bound (policyContext p.zone.gap p.zone.fold p.base p.zone.initial p.zone.changes
      p.zone.index lo hi (q.size+1)) n 0 (by exact Int.le_refl _) (by exact Int.le_refl _)
    simpa only [List.drop_zero] using b
  | utc t =>
    dsimp only
    split
    · apply bound
      · exact Int.le_refl _
      · simp only [Seek.horizonKey,key,Seek.utcContext,policyContext,literalContext]; omega
    · rfl
  | civil t =>
    dsimp only
    apply bound
    · have := civil t h; simp only; omega
    · have := civil t h; simp only [Seek.horizonKey,key,policyContext,literalContext]; omega
  | unbounded =>
    simp only [ite_eq_left lt]
    apply bound
    · exact Int.le_refl _
    · exact Int.le_refl _

def full (s : Input) : Input := {s with periods := Horizon.count s.selectors.freq}

/-- A single horizon serves every retry and cursor for the original
    upper endpoint. Compile failures bypass traversal entirely. -/
theorem pages (s : Input) (ok : ValidInput s) (civil : CivilEnd s.bound)
    (hi lo : Int) (lower : 0 ≤ lo) (calls : List Request)
    (stop : Stops (expectedPlan s) hi s.periods) :
    (match compile s with
      | .error e => Except.error e
      | .ok p => Except.ok (client (fetch p hi) lo calls)) =
    (match diagnosis s with
      | some e => Except.error e
      | none => Except.ok (reference (expectedPlan (full s)) hi lo
          ((evaluate (raw (full s))).filter (Query.window lo hi)) calls)) := by
  have valid : Valid (expectedPlan s) :=
    ⟨ok.1,ok.2.1,ok.2.2.1,ok.2.2.2.1,ok.2.2.2.2,rfl⟩
  have eq : fetch (expectedPlan s) hi = fetch (expectedPlan (full s)) hi :=
    stable (expectedPlan s) valid civil hi stop
  have fullOk : ValidInput (full s) := ok
  have ans := compiled_pages (full s) fullOk hi lo lower calls
  rw [compilation _ fullOk,show diagnosis (full s) = diagnosis s from rfl] at ans
  rw [compilation s ok]
  cases h : diagnosis s <;> rw [h] at ans
  · simp only [eq]; exact ans

end Occura.ZonedHorizon
