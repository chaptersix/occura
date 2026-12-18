import Fields
import DateSelection

namespace Occura.Clipping
open Candidates Fields Axes

/-- Inclusive day scan after clipping to the supported civil era.
    Candidate dates still use the original DTSTART for defaults. -/
noncomputable def days (r : Selectors) (seed lo hi : Int) : List Int := by
  classical
  let first := max lo 0 / 86400
  let last := (min hi 315537897600 - 1) / 86400
  exact ((List.range (last+1-first).toNat).map (fun i : Nat => first + i)).filter
    (fun d => decide (dates r (seed / 86400) d))

theorem scan (r : Selectors) (seed lo hi : Int) :
    daysCorrect (days r seed lo hi) r seed lo hi := by
  classical
  intro d
  simp only [days,List.mem_filter,List.mem_map,List.mem_range,decide_eq_true_eq]
  constructor
  · rintro ⟨⟨i,hi,rfl⟩,hd⟩
    exact ⟨by omega,by omega,by omega,by omega,hd⟩
  · rintro ⟨a,b,c,e,f⟩
    exact ⟨⟨(d-max lo 0 / 86400).toNat,by omega,by omega⟩,f⟩

theorem sorted (r : Selectors) (seed lo hi : Int) :
    (days r seed lo hi).Pairwise (· < ·) := by
  unfold days
  apply List.Pairwise.filter
  rw [List.pairwise_map]
  exact List.pairwise_lt_range.imp (by intro i j h; omega)

/-- At sub-day frequencies truncating the lower endpoint could alter a
    filter. A nonnegative seed and positive stride rule out that case.
    At coarser frequencies every clock unit expands. -/
theorem origin (ds : List Int) (r : Selectors) (seed step : Int) (i : Nat)
    (hs : 0 ≤ seed) (hp : 0 < step) :
    let lo := (bounds r seed step i).1
    build ds r seed (max lo 0) = build ds r seed lo := by
  have progress := Int.mul_nonneg (show 0 ≤ step by omega) (Int.natCast_nonneg i)
  unfold bounds
  cases Civil.civil (seed/86400) with
  | mk y date =>
    obtain ⟨m,d⟩ := date
    cases e : r.freq <;> dsimp only
    · rw [Int.max_eq_left (by omega)]
    · rw [Int.max_eq_left (by omega)]
    · rw [Int.max_eq_left (by omega)]
    all_goals simp [build,e,choose]

noncomputable def indexed (r : Selectors) (seed step : Int) (i : Nat) :=
  let b := bounds r seed step i
  ticks (build (days r seed b.1 b.2) r seed (max b.1 0))

theorem exact (r : Selectors) (seed step : Int) (i : Nat)
    (hs : 0 ≤ seed) (hp : 0 < step)
    (hours : clean r.hours 24) (minutes : clean r.minutes 60) (seconds : clean r.seconds 60) :
    indexed r seed step i = period r seed step i := by
  unfold indexed
  dsimp only
  rw [origin _ r seed step i hs hp]
  exact exact_period _ r seed step i (scan _ _ _ _) (sorted _ _ _ _) hours minutes seconds

/-- Replace every civil scan by a clipped day scan and indexed clock
    product. Equality of the complete rule preserves BYSETPOS and every
    downstream operation for any finite horizon. -/
noncomputable def expandIndexed (r : Selectors) (base : Denotation.Rule) (step : Int) (n : Nat) :=
  {base with periods := (List.range n).map (indexed r base.seed step)}

theorem replacement (r : Selectors) (base : Denotation.Rule) (step : Int) (n : Nat)
    (hs : 0 ≤ base.seed) (hp : 0 < step)
    (hours : clean r.hours 24) (minutes : clean r.minutes 60) (seconds : clean r.seconds 60) :
    expandIndexed r base step n = expand r base step n := by
  have same : indexed r base.seed step = period r base.seed step :=
    funext fun i => exact r base.seed step i hs hp hours minutes seconds
  unfold expandIndexed expand
  rw [same]

/-- A day predicate is only called inside the clipped civil domain.
    Its behavior on out-of-era labels is unconstrained. -/
def scanWith (accept : Int → Bool) (lo hi : Int) :=
  let first := max lo 0 / 86400
  let last := (min hi 315537897600 - 1) / 86400
  ((List.range (last+1-first).toNat).map (fun i : Nat => first + i)).filter accept

theorem scan_contract (r : Selectors) (valid : DateSelection.validKeys r)
    (seed lo hi : Int) (accept : Int → Bool)
    (tested : ∀ day, 0 ≤ day → day < 3652059 →
      (accept day = true ↔ DateSelection.test r (seed / 86400) day)) :
    scanWith accept lo hi = days r seed lo hi := by
  classical
  unfold scanWith days
  dsimp only
  apply List.filter_congr
  intro day member
  simp only [List.mem_map,List.mem_range] at member
  obtain ⟨i,hi,rfl⟩ := member
  apply Bool.eq_iff_iff.mpr
  rw [decide_eq_true_eq,tested _ (by omega) (by omega)]
  exact DateSelection.composition r valid _ _ (by omega) (by omega)

/-- Lift the date lookup contract through clock expansion and all complete
    periods. Positions and the remaining rule fields are preserved. -/
theorem scan_expansion (r : Selectors) (valid : DateSelection.validKeys r)
    (base : Denotation.Rule) (step : Int) (n : Nat)
    (hs : 0 ≤ base.seed) (hp : 0 < step)
    (hours : clean r.hours 24) (minutes : clean r.minutes 60) (seconds : clean r.seconds 60)
    (accept : Int → Bool)
    (tested : ∀ day, 0 ≤ day → day < 3652059 →
      (accept day = true ↔ DateSelection.test r (base.seed / 86400) day)) :
    {base with periods := (List.range n).map (fun i =>
      let b := bounds r base.seed step i
      ticks (build (scanWith accept b.1 b.2) r base.seed (max b.1 0)))} =
    expand r base step n := by
  rw [← replacement r base step n hs hp hours minutes seconds]
  simp only [scan_contract r valid base.seed _ _ accept tested,expandIndexed]
  rfl

end Occura.Clipping
