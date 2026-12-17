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

structure Plan (r : Input) where
  seed : Int
  text : RawRule.Bytes
  parsed : accepted .utc seed text r
  domain : 0 ≤ seed ∧ seed < 315537897600
  fixed : 0 < width r.fields.freq
  plain : r.fields = simple r.fields.freq r.fields.wkst
  positions : r.positions = []

variable {r : Input}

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
  have eq := horizons _ r.fields.wkst _ b p.fixed pos p.positions domain
  have ref : full r (utc add drop) = expand (simple r.fields.freq r.fields.wkst)
      b r.interval (Horizon.count r.fields.freq) := by
    exact congrArg (fun s => expand s b r.interval (Horizon.count r.fields.freq)) p.plain
  intro lo q
  have h := grid_contract _ r.fields.wkst _ hi b p.fixed pos p.positions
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
