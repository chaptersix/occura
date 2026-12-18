import Pagination
import ParsedEvaluation

namespace Occura.ParsedRank
open StartRule ParsedEvaluation Pagination Ranked Denotation Candidates

/-- Compare both stopping rules at a common extension. The grid visits
    one terminal period while the reference covers the entire civil era. -/
theorem horizons (f : Frequency) (wk step : Int) (b : Rule)
    (fixed : 0 < width f) (pos : 0 < step) (positions : b.positions = [])
    (domain : 0 ≤ b.seed ∧ b.seed < 315537897600) :
    evaluate (gridRule f wk step b) =
      evaluate (expand (simple f wk) b step (Horizon.count f)) := by
  let n := horizon b.seed (width f * step)
  let m := max (n+1) (Horizon.count f)
  rw [← Horizon.results (simple f wk) b step domain pos (Horizon.count f) m
    (Nat.le_refl _) (Nat.le_max_right _ _)]
  have eq := (clipped f wk step b fixed pos positions domain.1 (n+1)
    (Nat.le_succ n)).trans (clipped f wk step b fixed pos positions domain.1 m
      (Nat.le_trans (Nat.le_succ n) (Nat.le_max_left _ _))).symm
  have same : groups (gridRule f wk step b) = groups (expand (simple f wk) b step m) := by
    change (Horizon.nominal (expand (simple f wk) b step (n+1))).map (image b) =
      (Horizon.nominal (expand (simple f wk) b step m)).map (image b)
    rw [eq]
  have quota : Denotation.limit (gridRule f wk step b) =
      Denotation.limit (expand (simple f wk) b step m) := by
    unfold Denotation.limit
    rw [same]
    rfl
  rw [evaluate,evaluate,same,quota]
  rfl

theorem utc_end (seed : Int) (text : RawRule.Bytes) (r : Input)
    (h : ready .utc seed text r) (last : Int) : r.bound ≠ .civil last := by
  obtain ⟨bound,f,ok,_,rfl⟩ := h
  obtain ⟨ps,_,_,_,_,valid,_,rfl⟩ := (BoundRule.success _ _ _ _).mp ok
  change StartRule.limit ps ≠ .civil last
  unfold StartRule.limit
  split
  · simp
  · cases e : BoundRule.ending ps with
    | none => simp
    | some v => cases v <;> simp [e,RuleShape.compatible] at valid ⊢

open PartScan ValidatedRule RuleDecoder

def present (t : Tag) (x : Payload) : Bool :=
  match t,x with
  | .day,.weekdays ws => !ws.isEmpty
  | .month,.numbers ns | .monthDay,.numbers ns | .week,.numbers ns | .yearDay,.numbers ns | .position,.numbers ns => !ns.isEmpty
  | .hour,.clock ns | .minute,.clock ns | .second,.clock ns => !ns.isEmpty
  | _,_ => false

theorem list_payload {α : Type} (f : RawRule.Bytes → Option α) (bs : RawRule.Bytes)
    (xs : List α) (h : (bs.splitOn 44).mapM f = some xs) : xs ≠ [] := by
  cases e : bs.splitOn 44 with
  | nil => exact absurd e (List.splitOn_ne_nil _ _)
  | cons a as =>
    rw [e,List.mapM_cons] at h
    cases ha : f a <;> cases ht : as.mapM f <;> simp_all [Option.bind]
    rw [← h]; simp

theorem decoded_presence (date : Bool) (bs : RawRule.Bytes) (t : Tag) (x : Payload)
    (ok : value date bs t = .ok x)
    (list : t ≠ .freq ∧ t ≠ .interval ∧ t ≠ .count ∧ t ≠ .untilPart ∧ t ≠ .weekStart) :
    present t x = true := by
  have num (p : SelectorToken.Part) (eq : numeric p bs = .ok x) : ∃ ns, x = .numbers ns ∧ ns ≠ [] := by
    unfold numeric at eq
    cases h : (bs.splitOn 44).mapM (SelectorToken.parse p) with
    | none => simp [h,require,Except.map] at eq
    | some xs =>
      simp [h,require,Except.map] at eq
      subst x
      exact ⟨xs,rfl,list_payload _ _ _ h⟩
  have clock (p : ClockSelector.Part) (eq : clockList date p bs = .ok x) : ∃ ns, x = .clock ns ∧ ns ≠ [] := by
    unfold clockList at eq
    cases e : bs.splitOn 44 with
    | nil => exact absurd e (List.splitOn_ne_nil _ _)
    | cons a as =>
      rw [e,List.mapM_cons] at eq
      cases ha : clockItem date p a <;> cases ht : as.mapM (clockItem date p) <;>
        simp [ha,ht,Except.bind,Except.map,Bind.bind,pure,Except.pure] at eq
      subst x
      exact ⟨_,rfl,by simp⟩
  cases t <;> simp only [value] at ok
  all_goals try simp at list
  all_goals try (guard_hyp ok : numeric _ bs = .ok x; obtain ⟨ns,rfl,h⟩ := num _ ok; simp [present,h])
  all_goals try (guard_hyp ok : clockList _ _ bs = .ok x; obtain ⟨ns,rfl,h⟩ := clock _ ok; simp [present,h])
  cases h : (bs.splitOn 44).mapM WeekdayToken.decode with
  | none => simp [h,require,Except.map] at ok
  | some xs =>
    simp [h,require,Except.map] at ok
    subst x
    simp [present,list_payload _ _ _ h]

def lists (s : Selectors) (ps : List Int) : Tag → Bool
  | .month => !s.months.isEmpty
  | .monthDay => !s.monthDays.isEmpty
  | .day => !s.weekdays.isEmpty
  | .yearDay => !s.yearDays.isEmpty
  | .week => !s.weeks.isEmpty
  | .hour => !s.hours.isEmpty
  | .minute => !s.minutes.isEmpty
  | .second => !s.seconds.isEmpty
  | .position => !ps.isEmpty
  | _ => false

theorem flags (b : RuleShape.Basis) (seed : Int) (text : RawRule.Bytes)
    (p : BoundRule.Bound) (f : Frequency) (ok : BoundRule.bind b seed text = .ok p)
    (t : Tag) (list : t ≠ .freq ∧ t ≠ .interval ∧ t ≠ .count ∧ t ≠ .untilPart ∧ t ≠ .weekStart) :
    (p.parts.map Prod.fst).contains t =
      lists (selectors p.parts f) (numbers p.parts .position) t := by
  cases e : p.parts.lookup t with
  | none =>
    have absent : (p.parts.map Prod.fst).contains t = false := by
      simp [List.lookup_eq_none_iff] at e
      simp
      grind
    rw [absent]
    cases t <;> simp [lists,selectors,numbers,e]
  | some x =>
    have found : (p.parts.map Prod.fst).contains t = true := by
      obtain ⟨a,c,h,_⟩ := List.lookup_eq_some_iff.mp e
      rw [h]; simp
    obtain ⟨bs,dec⟩ := supplied _ _ _ _ ok _ _ e
    have valid := decoded_presence _ _ _ _ dec list
    rw [found]
    cases t <;> cases x <;> simp [present] at valid <;>
      simp [lists,selectors,numbers,e,valid]

/-- RFC 5545 §3.3.10 requires another BY part for BYSETPOS.
    Use the effective shape so this also holds after DATE clock erasure. -/
theorem position_guard (b : RuleShape.Basis) (seed : Int) (text : RawRule.Bytes)
    (r : Input) (h : ready b seed text r) :
    r.positions ≠ [] → RuleShape.anyBy (RuleShape.ofSelectors r.fields false false r.positions) := by
  obtain ⟨p,f,ok,hf,rfl⟩ := h
  obtain ⟨_,g,hg,valid⟩ := BoundRule.valid_output _ _ _ _ ok
  have eq := Option.some.inj (hf.symm.trans hg)
  subst g
  have guard := valid.2.2.2.2.2
  simp only [shape,RuleShape.anyBy] at guard
  rw [flags _ _ _ _ f ok .position (by decide),
      flags _ _ _ _ f ok .month (by decide),
      flags _ _ _ _ f ok .monthDay (by decide),
      flags _ _ _ _ f ok .yearDay (by decide),
      flags _ _ _ _ f ok .week (by decide),
      flags _ _ _ _ f ok .day (by decide),
      flags _ _ _ _ f ok .hour (by decide),
      flags _ _ _ _ f ok .minute (by decide),
      flags _ _ _ _ f ok .second (by decide)] at guard
  simpa [lists,prepare,RuleShape.anyBy,RuleShape.ofSelectors] using guard

/-- The eight emptiness checks used by RRule::plain, on the prepared
    selectors. Membership-preserving normalization cannot change dispatch. -/
def plain (s : Selectors) :=
  s.monthDays.isEmpty && s.weekdays.isEmpty && s.months.isEmpty &&
    s.yearDays.isEmpty && s.weeks.isEmpty && s.hours.isEmpty &&
    s.minutes.isEmpty && s.seconds.isEmpty

theorem plain_exact {s t : Selectors} (h : Normalization.Equivalent s t) :
    plain t = true ↔ s = simple s.freq s.wkst := by
  simp only [plain,Bool.and_eq_true,List.isEmpty_iff,
    ← Normalization.omitted h.monthDays,← Normalization.omitted h.weekdays,
    ← Normalization.omitted h.months,← Normalization.omitted h.yearDays,
    ← Normalization.omitted h.weeks,← Normalization.omitted h.hours,
    ← Normalization.omitted h.minutes,← Normalization.omitted h.seconds]
  cases s
  simp [simple]
  grind

structure Plan (r : Input) where
  seed : Int
  text : RawRule.Bytes
  parsed : accepted .utc seed text r
  domain : 0 ≤ seed ∧ seed < 315537897600
  fixed : 0 < width r.fields.freq
  dispatch : plain (indexedFields r) = true

variable {r : Input}
theorem source_plain (p : Plan r) : r.fields = simple r.fields.freq r.fields.wkst :=
  (plain_exact (equivalent _ _ _ _ p.parsed.1)).mp p.dispatch

theorem no_positions (p : Plan r) : r.positions = [] := by
  apply Classical.byContradiction
  intro ne
  have h := position_guard _ _ _ _ p.parsed.1 ne
  rw [source_plain p] at h
  simp [RuleShape.anyBy,RuleShape.ofSelectors,simple] at h

def utc (add drop : List Int) : ParsedEvaluation.Context := ⟨fun x => [x],add,drop⟩

noncomputable def visit (r : Input) (add drop : List Int) (hi lo : Int) (size : Nat) :=
  grid r.fields.freq r.fields.wkst r.interval (base r (fun x => [x]) add drop) hi lo size

theorem parsed_contract (p : Plan r) (add drop : List Int) (hi : Int)
    (endOk : hi ≤ 315537897600) :
    contract (fun lo q => (visit r add drop hi lo q.size).fetch q.work)
      (fun lo size => (visit r add drop hi lo size).cost) (full r (utc add drop)) hi := by
  let b := base r (fun x => [x]) add drop
  have domain : 0 ≤ b.seed ∧ b.seed < 315537897600 := by
    have eq : r.seed = p.seed := by
      obtain ⟨_,_,_,_,hr⟩ := p.parsed.1
      exact congrArg Input.seed hr
    change 0 ≤ r.seed ∧ r.seed < 315537897600
    rw [eq]
    exact p.domain
  have pos := (interval _ _ _ _ p.parsed.1).1
  have eq := horizons _ r.fields.wkst _ b p.fixed pos (no_positions p) domain
  have ref : full r (utc add drop) = expand (simple r.fields.freq r.fields.wkst)
      b r.interval (Horizon.count r.fields.freq) := by
    exact congrArg (fun s => expand s b r.interval (Horizon.count r.fields.freq)) (source_plain p)
  intro lo q
  have h := grid_contract _ r.fields.wkst _ hi b p.fixed pos (no_positions p)
    (fun _ => rfl) domain.1 domain.2 endOk (utc_end _ _ _ p.parsed.1) lo q
  rw [Query.bounded,eq,← ref] at h
  rw [Query.bounded]
  exact h

theorem parsed_pages (p : Plan r) (add drop : List Int) (hi lo : Int)
    (endOk : hi ≤ 315537897600) (calls : List Request)
    (valid : ∀ q ∈ calls, 0 < q.size) (ys : List Int) :
    let xs := (evaluate (full r (utc add drop))).filter (Query.window lo hi)
    run (fun lower q => (visit r add drop hi lower q.size).fetch q.work) lo calls = some ys ↔
      covers (fun lower size => (visit r add drop hi lower size).cost) lo xs calls ∧ ys = xs :=
  reconstruction _ _ _ _ _ _ valid (parsed_contract p add drop hi endOk) ys

end Occura.ParsedRank
