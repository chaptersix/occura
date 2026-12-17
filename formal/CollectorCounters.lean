import CollectorLoop

namespace Occura.CollectorCounters
open CollectorLoop Debit Work CalendarTraversal ParsedZone ZonedPages

theorem count_range (b : RuleShape.Basis) (seed : Int) (text : RawRule.Bytes)
    (r : StartRule.Input) (h : StartRule.ready b seed text r) (n : Nat)
    (bound : r.bound = .count n) : 0 < n ∧ n ≤ 2147483647 := by
  obtain ⟨p,f,parsed,_,rfl⟩ := h
  simp only [StartRule.prepare,StartRule.limit] at bound
  split at bound
  · rename_i k found
    cases bound
    obtain ⟨bs,decoded⟩ := StartRule.supplied _ _ _ _ parsed _ _ found
    have ok := (RuleDecoder.positive_exact _ _ _ (.inl rfl) _).mp decoded
    unfold Positive.accepts Positive.upper at ok
    omega
  · split at bound <;> contradiction

variable {s : Source} {r : StartRule.Input}

theorem initial_limit (g : Grid s r) (n : Nat) (lo hi : Int) (size : Nat) :
    let limit := (traversal (plan s r n) lo hi size).remaining
    0 < limit ∧ limit ≤ 9223372036854775807 := by
  simp only [traversal,plan,ZonedCompile.expectedPlan,input,BudgetQuery.machineQuota,
    rule,Candidates.expand]
  cases h : r.bound with
  | count k =>
    have := count_range _ _ _ _ g.ready.parsed.1 k h
    change 0 < k ∧ k ≤ 9223372036854775807
    omega
  | _ => change 0 < (9223372036854775807 : Nat) ∧ (9223372036854775807 : Nat) ≤ 9223372036854775807; decide

/-- None is a counter violation, distinct from the expected budget
    error. Check each recursive entry and every actual subtraction. -/
abbrev Checked := Nat → List Int → Nat → Option Outcome

def fits (maxWork used work : Nat) :=
  decide (used ≤ 9223372036854775807 ∧ work ≤ maxWork)

def charge : Nat → Option Nat
  | 0 => none
  | w+1 => some w

def inner (c : Context) (limit maxWork : Nat) (next : Checked) :
    List Int → Bool → Checked
  | [], _, used, kept, work => next used kept work
  | t :: ts, first, used, kept, work =>
    if !fits maxWork used work then none else
    let upper := cutoff c kept
    if t ≥ c.civilStop ∨ used ≥ limit ∨ t - c.maxOffset ≥ upper then some (.done kept)
    else match (if first then some work else charge work) with
      | none => some .budget
      | some left =>
        if t < c.seed then inner c limit maxWork next ts false used kept left
        else match c.observe upper t with
          | .error e => some (.failure e)
          | .ok (consumes,hits) =>
            if consumes && used == 9223372036854775807 then none else
            inner c limit maxWork next ts false (if consumes then used+1 else used)
              (insertBatch c kept (hits.filter (Query.window c.lo c.stop))) left

def outer (c : Context) (limit maxWork : Nat) : List Period → Checked
  | [], used, kept, work =>
    if fits maxWork used work then some (.done kept) else none
  | (start,ls) :: ps, used, kept, work =>
    if !fits maxWork used work then none else
    if start ≥ c.civilStop ∨ used ≥ limit ∨ start - c.maxOffset ≥ cutoff c kept then some (.done kept)
    else match charge work with
      | none => some .budget
      | some w => inner c limit maxWork (outer c limit maxWork ps) ls true used kept w

def agrees (maxWork : Nat) (checked : Checked) (run : Continue) : Prop :=
  ∀ used kept work, used ≤ 9223372036854775807 → work ≤ maxWork →
    checked used kept work = some (run used kept work)

theorem inner_safe (c : Context) (limit maxWork : Nat) (bound : limit ≤ 9223372036854775807)
    (next : Checked) (run : Continue) (ok : agrees maxWork next run) (ls : List Int)
    (first : Bool) :
    agrees maxWork (inner c limit maxWork next ls first) (product c limit run ls first) := by
  induction ls generalizing first with
  | nil => exact ok
  | cons t ts ih =>
    intro used kept work u w
    rw [inner.eq_def,product.eq_def]
    simp only [fits,u,w,and_self,decide_true,Bool.not_true,Bool.false_eq_true,↓reduceIte]
    split
    · rfl
    rename_i active
    have inc : used+1 ≤ 9223372036854775807 := by omega
    have ne : used ≠ 9223372036854775807 := by omega
    have step (left : Nat) (le : left ≤ maxWork) (b : Bool) (xs : List Int) :
        inner c limit maxWork next ts false (if b then used+1 else used) xs left =
          some (product c limit run ts false (if b then used+1 else used) xs left) :=
      ih false _ _ _ (by split <;> omega) le
    have stay (left : Nat) (le : left ≤ maxWork) :=
      ih false used kept left u le
    cases first <;> cases work <;> simp [charge,ne]
    all_goals
      split
      · exact stay _ (by omega)
      cases c.observe (cutoff c kept) t with
      | error e => rfl
      | ok pair =>
        obtain ⟨b,hits⟩ := pair
        exact step _ (by omega) b _

theorem outer_safe (c : Context) (limit maxWork : Nat) (bound : limit ≤ 9223372036854775807)
    (ps : List Period) :
    agrees maxWork (outer c limit maxWork ps) (periods c limit ps) := by
  induction ps with
  | nil =>
    intro used kept work u w
    simp [outer,periods,fits,u,w]
  | cons p ps ih =>
    obtain ⟨start,ls⟩ := p
    intro used kept work u w
    rw [outer.eq_def,periods.eq_def]
    simp only [fits,u,w,and_self,decide_true,Bool.not_true,Bool.false_eq_true,↓reduceIte]
    split
    · rfl
    cases work with
    | zero => rfl
    | succ k => exact inner_safe c limit maxWork bound _ _ ih ls true used kept k u (by omega)

/-- Charge explicit dates individually, including before testing whether
    UNTIL has already ended the rule. -/
def preloadChecked (next : Checked) : List Int → List Int → Nat → Option Outcome
  | [], kept, work => next 0 kept work
  | t :: ts, kept, work =>
    match charge work with
    | none => some .budget
    | some w => preloadChecked next ts (kept ++ [t]) w

theorem preload_safe (maxWork : Nat) (checked : Checked) (run : Continue)
    (ok : agrees maxWork checked run) (xs kept : List Int) (work : Nat) (w : work ≤ maxWork) :
    preloadChecked checked xs kept work =
      some (if work < xs.length then .budget else run 0 (kept ++ xs) (work-xs.length)) := by
  induction xs generalizing kept work with
  | nil => simpa [preloadChecked] using ok 0 kept work (by decide) w
  | cons t ts ih =>
    cases work with
    | zero => simp [preloadChecked,charge]
    | succ k => simp [preloadChecked,charge,ih _ k (by omega)]

noncomputable def checkedCollect (g : Grid s r) (n : Nat) (hi lo : Int) (maxWork : Nat)
    (q : Pagination.Request) : Option Outcome :=
  if q.work > maxWork then none else
  if hi ≤ lo then some (.done []) else
  let t := traversal (plan s r n) lo hi q.size
  preloadChecked (outer t.context t.remaining maxWork (products g (indices g n lo hi)))
    t.initial [] q.work

theorem safe (g : Grid s r) (n : Nat) (hi lo : Int) (maxWork : Nat)
    (q : Pagination.Request) (w : q.work ≤ maxWork) :
    checkedCollect g n hi lo maxWork q = some (execute g n hi lo q) := by
  rw [← execute_exact,checkedCollect,ite_eq_right (by omega),collect]
  split
  · rfl
  let t := traversal (plan s r n) lo hi q.size
  have ok := outer_safe t.context t.remaining maxWork (initial_limit g n lo hi q.size).2
    (products g (indices g n lo hi))
  simpa only [List.nil_append] using preload_safe _ _ _ ok t.initial [] q.work w

end Occura.CollectorCounters
