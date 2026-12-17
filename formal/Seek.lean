import BudgetQuery

namespace Occura.Seek
open Candidates Civil Series BudgetQuery Denotation Debit Work

def month (tick : Int) : Int :=
  let (y,m,_) := civil (tick / 86400)
  (y-1)*12 + m - 1

def key (lower : Int) := month (max 0 (min lower 315537897599))

theorem containing (x : Int) (lo : 0 ≤ x) (hi : x < 315537897600) :
    0 ≤ month x ∧ month x < 119988 ∧ monthStart (month x) ≤ x := by
  have h := decode_day (x/86400) (by omega) (by omega)
  unfold month
  cases e : civil (x/86400) with
  | mk y date =>
    obtain ⟨m,d⟩ := date
    rw [e] at h
    simp only [supported,valid,ordinal] at h
    simp only
    refine ⟨by omega,by omega,?_⟩
    unfold monthStart
    rw [show ((y-1)*12+m-1)/12+1 = y by omega,
        show (((y-1)*12+m-1)%12).toNat+1 = m by omega]
    simp only
    omega

theorem month_seek (base width stride lower i x : Int)
    (positive : 0 < stride) (width_le : width ≤ stride) (index : 0 ≤ i)
    (skipped : i < max 0 (key lower - base) / stride)
    (before_end : x < monthStart (base + i*stride + width)) (validX : 0 ≤ x) :
    x < lower := by
  have h := (Int.le_ediv_iff_mul_le positive).mp (show i+1 ≤
    max 0 (key lower - base) / stride by omega)
  have pos := Int.mul_nonneg index (Int.le_of_lt positive)
  rw [Int.add_mul,Int.one_mul] at h
  have edge := Window.months (base+i*stride+width) (key lower) (by omega)
  have start := (containing (max 0 (min lower 315537897599)) (by omega) (by omega)).2.2
  unfold key at edge
  omega

def index (s : Selectors) (seed stride lower : Int) : Nat :=
  let fixed := fun width : Int =>
    max 0 (lower - seed/width*width) / (width*stride)
  (match s.freq with
    | .secondly => fixed 1
    | .minutely => fixed 60
    | .hourly => fixed 3600
    | .daily => fixed 86400
    | .weekly => max 0 (lower - Periods.start s.wkst (seed/86400)*86400) / (604800*stride)
    | .monthly => max 0 (key lower - month seed) / stride
    | .yearly => max 0 (key lower - month seed / 12 * 12) / (12*stride)).toNat

theorem january (y : Int) : monthStart ((y-1)*12) = jan y * 86400 := by
  unfold monthStart
  rw [show (y-1)*12/12+1 = y by omega,show (y-1)*12%12 = 0 by omega]
  change (jan y + 0)*86400 = _
  omega

theorem skipped (s : Selectors) (seed stride lower x : Int) (i : Nat)
    (lo : 0 ≤ seed) (hi : seed < 315537897600) (pos : 0 < stride)
    (past : i < index s seed stride lower)
    (mem : x ∈ Candidates.period s seed stride i) : x < lower := by
  have b := (complete_period s seed stride i x).mp mem
  have h := decode_day (seed/86400) (by omega) (by omega)
  unfold index month at past
  unfold bounds at b
  cases e : civil (seed/86400) with
  | mk y date =>
    obtain ⟨m,d⟩ := date
    rw [e] at h b past
    simp only [supported,valid] at h
    have mul : (i : Int)*stride = stride*i := Int.mul_comm _ _
    cases freq : s.freq <;> simp only [freq] at b past
    · simpa only [Int.add_zero] using fixed_seek (seed/1*1) 1 (1*stride) lower 0 i x (by omega) (by omega)
        (by omega) (by rw [Int.add_zero]; omega) (by rw [Int.mul_left_comm]; omega)
    · simpa only [Int.add_zero] using fixed_seek (seed/60*60) 60 (60*stride) lower 0 i x (by omega) (by omega)
        (by omega) (by rw [Int.add_zero]; omega) (by rw [Int.mul_left_comm]; omega)
    · simpa only [Int.add_zero] using fixed_seek (seed/3600*3600) 3600 (3600*stride) lower 0 i x (by omega) (by omega)
        (by omega) (by rw [Int.add_zero]; omega) (by rw [Int.mul_left_comm]; omega)
    · simpa only [Int.add_zero] using fixed_seek (seed/86400*86400) 86400 (86400*stride) lower 0 i x (by omega) (by omega)
        (by omega) (by rw [Int.add_zero]; omega) (by rw [Int.mul_left_comm]; omega)
    · simpa only [Int.add_zero] using fixed_seek (Periods.start s.wkst (seed/86400)*86400) 604800 (604800*stride)
        lower 0 i x (by omega) (by omega) (by omega) (by rw [Int.add_zero]; omega) (by rw [Int.mul_left_comm]; omega)
    · exact month_seek ((y-1)*12+m-1) 1 stride lower i x (by omega) (by omega)
        (by omega) (by omega) (by rw [mul]; exact b.2.1) b.2.2.1
    · have year : ((y-1)*12+m-1)/12 = y-1 := by omega
      rw [year] at past
      apply month_seek ((y-1)*12) 12 (12*stride) lower i x (by omega) (by omega)
        (by omega) (by omega) _ b.2.2.1
      rw [Int.mul_left_comm,show (y-1)*12+12*(↑i*stride)+12 =
        (y+stride*i+1-1)*12 by omega,january]
      exact b.2.1

theorem split_visits (s : Selectors) (r : Rule) (stride lower : Int) (n : Nat)
    (lo : 0 ≤ r.seed) (hi : r.seed < 315537897600) (pos : 0 < stride) :
    let k := index s r.seed stride lower
    let ss := visits s r stride ((List.range n).drop k)
    guards ss ∧ ∃ past, Horizon.nominal (expand s r stride n) = past ++ ticks ss ∧
      ∀ x ∈ past, x < lower := by
  intro k ss
  let past := ticks (visits s r stride ((List.range n).take k))
  have eq : Horizon.nominal (expand s r stride n) = past ++ ticks ss := by
    unfold past ss
    rw [visits_exact,visits_exact,← List.flatMap_append,← List.map_append,List.take_append_drop]
    rfl
  have order := Nominal.ordered s r stride n pos
  rw [eq] at order
  refine ⟨visit_guards _ _ _ pos _ List.pairwise_lt_range.drop
    (List.pairwise_append.mp order).2.1,past,eq,?_⟩
  intro x hx
  unfold past at hx
  rw [visits_exact] at hx
  obtain ⟨xs,hxs,mem⟩ := List.mem_flatMap.mp hx
  obtain ⟨i,hi',rfl⟩ := List.mem_map.mp hxs
  rw [List.take_range,List.mem_range] at hi'
  exact skipped s r.seed stride lower x i lo hi pos (by change i < k; omega)
    (List.mem_of_getElem? ((selected _ _ _).mp mem).choose_spec.1)

theorem query (s : Selectors) (base : Rule) (stride minOffset : Int) (n w : Nat)
    (lo : 0 ≤ base.seed) (hi : base.seed < 315537897600) (pos : 0 < stride)
    (c : Context) (seed : c.seed = base.seed) (excluded : c.excluded = base.exclusions)
    (uncounted : ∀ k, base.bound ≠ .count k)
    (civil : ∀ x ∈ Horizon.nominal (expand s base stride n), c.civilStop ≤ x → image base x = [])
    (obs : ∀ x ∈ Horizon.nominal (expand s base stride n), c.seed ≤ x → x < c.civilStop →
      ∀ upper, observes c upper x (image base x))
    (bounds : ∀ x ∈ Horizon.nominal (expand s base stride n),
      ∀ t ∈ base.resolve x, x-c.maxOffset ≤ t ∧ t ≤ x-minOffset) :
    let r := expand s base stride n
    let k := index s base.seed stride (c.lo + minOffset)
    let ss := visits s base stride ((List.range n).drop k)
    let keep := Query.window c.lo c.stop
    let init := (materialize [] (r.additions.filter keep) r.exclusions).take c.cap
    loop c ss (machineQuota r) init w =
      if w < (trace c ss (machineQuota r) init).length then .budget
      else .done (((evaluate r).filter keep).take c.cap) := by
  intro r k ss keep init
  obtain ⟨guard,past,eq,early⟩ := split_visits s base stride (c.lo+minOffset) n lo hi pos
  have sub (x : Int) (hx : x ∈ ticks ss) : x ∈ Horizon.nominal r :=
    eq.symm ▸ List.mem_append_right past hx
  have size : (groups r).length ≤ 315537897600 := group_bound s base stride pos n
  have kind (k : Nat) : r.bound ≠ .count k := uncounted k
  have unlimited : limit r = (groups r).length ∧ (groups r).length < machineQuota r := by
    unfold limit machineQuota
    cases h : r.bound with
    | count k => exact False.elim (kind k h)
    | _ => simp; omega
  apply seek c r ss past w _ seed excluded guard
    (fun x hx => civil x (sub x hx)) (fun x hx => obs x (sub x hx)) eq
    (Nominal.ordered s base stride n pos) unlimited.1 unlimited.2 minOffset early
  · intro x hx t ht
    exact (bounds x (eq.symm ▸ List.mem_append_left _ hx) t ht).2
  · intro x hx t ht
    exact (bounds x (sub x hx) t ht).1

/-- A fixed grid may begin up to six days before year one. Bound both
    the first multiplication and the final probe past the civil era. -/
def safeProbe (base stride i : Int) :=
  0 ≤ i ∧ i < 9223372036854775807 ∧
  0 ≤ i*stride ∧ i*stride ≤ 9223372036854775807 ∧
  -518400 ≤ base+i*stride ∧ base+i*stride ≤ 9223372036854775807-604800

theorem first_probe (base lower stride : Int)
    (b : -518400 ≤ base ∧ base < 315537897600)
    (l : -86400 ≤ lower ∧ lower ≤ 315537897600+86400)
    (d : 0 < stride ∧ stride ≤ 604800*2147483647) :
    -9223372036854775808 ≤ lower-base ∧ lower-base ≤ 9223372036854775807 ∧
    safeProbe base stride (max 0 (lower-base) / stride) := by
  let i := max 0 (lower-base) / stride
  have hi : 0 ≤ i := Int.ediv_nonneg (by omega) (by omega)
  have prod := (Int.le_ediv_iff_mul_le d.1).mp (Int.le_refl i)
  have ge := Int.mul_le_mul_of_nonneg_left (show 1 ≤ stride by omega) hi
  rw [Int.mul_one] at ge
  unfold safeProbe
  unfold i at *
  omega

theorem next_probe (base stride i : Int)
    (b : -518400 ≤ base) (d : 0 < stride ∧ stride ≤ 604800*2147483647)
    (idx : 0 ≤ i) (live : base + i*stride < 315537897600) :
    safeProbe base stride (i+1) := by
  have ge := Int.mul_le_mul_of_nonneg_left (show 1 ≤ stride by omega) idx
  rw [Int.mul_one] at ge
  unfold safeProbe
  rw [Int.add_mul,Int.one_mul]
  omega

end Occura.Seek
