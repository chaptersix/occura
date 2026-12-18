import Optimization

namespace Occura.DenseSeek
open Optimization

/-- For a constant offset on the searched neighborhood, the first
    eligible image is within one stride of the lower bound. -/
theorem earliest (seed lo offset stride : Int) (d : 0 < stride)
    (before : seed ≤ lo + offset) :
    let k := firstIndex seed (lo + offset) stride
    let hit := seed + k * stride - offset
    0 ≤ k ∧ lo ≤ hit ∧ hit < lo + stride ∧
      ∀ i : Int, 0 ≤ i → lo ≤ seed + i * stride - offset → hit ≤ seed + i * stride - offset := by
  intro k hit
  have pos : 0 ≤ k := Int.ediv_nonneg (by omega) (by omega)
  have ge := grid_prefix seed (lo + offset) stride k d pos
  have upper := (Int.le_ediv_iff_mul_le d).mp (Int.le_refl k)
  refine ⟨pos,by omega,by omega,?_⟩
  intro i hi good
  have le : k ≤ i := by
    have := grid_prefix seed (lo + offset) stride i d hi
    omega
  have := Int.mul_le_mul_of_nonneg_right le (Int.le_of_lt d)
  omega

/-- The day-wide guards use the period start before debiting, and
    the inherited clock after debiting. Every earlier period's clock
    precedes the current start, so it cannot already have stopped us. -/
theorem debit (base seed stride bound i : Int) (d : 0 < stride)
    (aligned : base ≤ seed ∧ seed < base + stride) (hi : 0 ≤ i) :
    i < firstIndex base bound stride ↔
      base + i * stride < bound ∧
        ∀ j : Int, 0 ≤ j → j < i → seed + j * stride < bound := by
  have prior (j : Int) (lt : j < i) : seed + j * stride < base + i * stride := by
    have h := Int.mul_le_mul_of_nonneg_right (show j+1 ≤ i by omega) (Int.le_of_lt d)
    rw [Int.add_mul,Int.one_mul] at h
    omega
  rw [grid_prefix _ _ _ _ d hi]
  exact ⟨fun h => ⟨h,fun j _ lt => Int.lt_trans (prior j lt) h⟩,fun h => h.1⟩

theorem neighborhood (base seed lo stride offset : Int)
    (d : 0 < stride ∧ stride ≤ 86400) (aligned : base ≤ seed ∧ seed < base + stride)
    (before : seed ≤ lo - 86400) (zone : -86400 < offset ∧ offset < 86400) :
    let first := (lo - 86400 - base) / stride
    let hit := seed + firstIndex seed (lo+offset) stride * stride - offset
    let stop := firstIndex base (hit + 86400) stride
    0 ≤ first ∧ first < stop ∧
    ∀ i : Int, first ≤ i → i < stop →
      lo - 2*86400 < seed + i*stride ∧ seed + i*stride < lo + 3*86400 := by
  intro first hit stop
  obtain ⟨_,low,high,_⟩ := earliest seed lo offset stride d.1 (by omega)
  have pos : 0 ≤ first := Int.ediv_nonneg (by omega) (by omega)
  have le := (Int.le_ediv_iff_mul_le d.1).mp (Int.le_refl first)
  have gt := (Int.ediv_lt_iff_lt_mul d.1).mp (show first < first+1 by omega)
  rw [Int.add_mul,Int.one_mul] at gt
  refine ⟨pos,(grid_prefix _ _ _ _ d.1 pos).mpr (by omega),?_⟩
  intro i ge lt
  have early := Int.mul_le_mul_of_nonneg_right ge (Int.le_of_lt d.1)
  have start := (grid_prefix base (hit+86400) stride i d.1 (by omega)).mp lt
  by_cases prev : i = first
  · subst i
    omega
  have clock : seed + (i-1)*stride < base + i*stride := by
    rw [Int.sub_mul,Int.one_mul]
    omega
  rw [Int.sub_mul,Int.one_mul] at clock
  omega

/-- If every visited label consumes one slot, quota truncates the
    charged prefix independently of whether the winning label survives.
    Earlier offsets may differ. Only the first eligible rank matters. -/
theorem counted (eligible : Nat → Prop) (rank stop quota : Nat)
    (winner : eligible rank) (least : ∀ i, eligible i → rank ≤ i)
    (charged : rank < stop) :
    (∀ i, i < min stop quota ↔ i < stop ∧ i < quota) ∧
    ((∃ i, i < min stop quota ∧ eligible i) ↔ rank < quota) ∧
    (rank < quota → ∀ i, i < quota → eligible i → rank ≤ i) := by
  refine ⟨fun i => by omega, ⟨?_,?_⟩, fun _ i _ h => least i h⟩
  · rintro ⟨i, seen, hit⟩
    have := least i hit
    omega
  · intro live
    exact ⟨rank, by omega, winner⟩

end Occura.DenseSeek
