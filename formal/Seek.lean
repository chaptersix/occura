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

/-- UTC UNTIL cuts the rule window only. The seek suffix uses raw
    resolution, so either image of a repeated label can survive. -/
theorem utc_materialize (r : Rule) (last lo hi : Int) (bound : r.bound = .utc last)
    (past post : List Int) (splitAt : Horizon.nominal r = past ++ post)
    (silent : ∀ x ∈ past, ∀ u ∈ r.resolve x, u < lo)
    (quota : Nat) (large : post.length ≤ quota) :
    let raw := { r with bound := Bound.unbounded }
    let hits := scan (Query.window lo (min hi (last+1))) (post.map (image raw)) quota
    materialize hits (r.additions.filter (Query.window lo hi)) r.exclusions =
      (evaluate r).filter (Query.window lo hi) := by
  intro raw hits
  have a := materialize_strict hits (r.additions.filter (Query.window lo hi)) r.exclusions
  have b := (Denotation.ordered r).filter (Query.window lo hi)
  apply List.Perm.eq_of_pairwise (fun _ _ _ _ _ _ => by omega) a b
  apply (List.perm_ext_iff_of_nodup (a.imp (fun lt => Int.ne_of_lt lt))
    (b.imp (fun lt => Int.ne_of_lt lt))).mpr
  intro t
  have mem : t ∈ hits ↔ (∃ x ∈ post, r.seed ≤ x ∧ t ∈ r.resolve x) ∧
      lo ≤ t ∧ t < hi ∧ t ≤ last := by
    unfold hits
    rw [scan_exact,List.take_of_length_le (Nat.le_trans (List.length_filter_le _ _)
      (by simpa using large : (post.map (image raw)).length ≤ quota)), List.mem_filter,
      List.mem_flatten]
    simp only [List.mem_filter,List.mem_map,Query.window,decide_eq_true_eq]
    constructor
    · rintro ⟨⟨g,⟨⟨x,hx,rfl⟩,_⟩,ht⟩,win⟩
      simp [raw,image] at ht
      exact ⟨⟨x,hx,by grind⟩,by omega⟩
    · rintro ⟨⟨x,hx,le,ht⟩,win⟩
      have h : t ∈ image raw x := by simp [raw,image,Int.not_lt.mpr le,ht]
      refine ⟨⟨_,⟨⟨x,hx,rfl⟩,?_⟩,h⟩,by omega⟩
      cases e : image raw x <;> simp_all
  rw [materialize_exact,mem,List.mem_filter,List.mem_filter,exact_set,utc_membership r last t bound]
  unfold Horizon.nominal at splitAt
  rw [splitAt]
  simp only [Query.window,decide_eq_true_eq,List.mem_append]
  grind

/-- An expired rule leaves independently supplied dates in the query. -/
theorem after_until (r : Rule) (lo hi last : Int) (ending : r.bound = .utc last)
    (late : ¬ lo < min hi (last+1)) :
    (evaluate r).filter (Query.window lo hi) =
      materialize [] (r.additions.filter (Query.window lo hi)) r.exclusions := by
  have first := (Denotation.ordered r).filter (Query.window lo hi)
  have second := materialize_strict [] (r.additions.filter (Query.window lo hi)) r.exclusions
  apply List.Perm.eq_of_pairwise (fun _ _ _ _ _ _ => by omega) first second
  apply (List.perm_ext_iff_of_nodup (first.imp (fun lt => Int.ne_of_lt lt))
    (second.imp (fun lt => Int.ne_of_lt lt))).mpr
  intro t
  rw [List.mem_filter,exact_set,utc_membership r last t ending,materialize_exact,List.mem_filter]
  simp only [Query.window,decide_eq_true_eq,List.not_mem_nil,false_or]
  grind

/-- A funded traversal after seeking agrees with the full UTC-bounded
    denotation even if an explicit addition falls after UNTIL. -/
theorem utc_success (s : Selectors) (base : Rule) (stride minOffset last hi : Int)
    (n w : Nat) (loSeed : 0 ≤ base.seed) (hiSeed : base.seed < 315537897600)
    (pos : 0 < stride) (ending : base.bound = .utc last)
    (c : Context) (seed : c.seed = base.seed) (excluded : c.excluded = base.exclusions)
    (civil : c.civilStop = 315537897600) (stop : c.stop = min hi (last+1))
    (obs : ∀ x ∈ Horizon.nominal (expand s base stride n), c.seed ≤ x → x < c.civilStop →
      ∀ upper, observes c upper x (base.resolve x))
    (bounds : ∀ x ∈ Horizon.nominal (expand s base stride n),
      ∀ t ∈ base.resolve x, x-c.maxOffset ≤ t ∧ t ≤ x-minOffset) :
    let r := expand s base stride n
    let k := index s base.seed stride (c.lo + minOffset)
    let ss := visits s base stride ((List.range n).drop k)
    let init := extras c hi r.additions
    loop c ss (machineQuota r) init w ≠ .budget →
    loop c ss (machineQuota r) init w =
      .done (((evaluate r).filter (Query.window c.lo hi)).take c.cap) := by
  intro r k ss init paid
  let raw := {r with bound := Bound.unbounded}
  obtain ⟨guard,past,eq,early⟩ := split_visits s base stride (c.lo+minOffset) n loSeed hiSeed pos
  have sub (x : Int) (hx : x ∈ ticks ss) : x ∈ Horizon.nominal r :=
    eq.symm ▸ List.mem_append_right past hx
  have order := Nominal.ordered s base stride n pos
  rw [eq] at order
  have sorted : (ticks ss).Pairwise (· < ·) := (List.pairwise_append.mp order).2.1
  have range (x : Int) (hx : x ∈ ticks ss) : x < c.civilStop := by
    obtain ⟨i,_,j,h,_⟩ := (positioned s base stride n x).mp (sub x hx)
    rw [civil]
    exact ((complete_period s base.seed stride i x).mp (List.mem_of_getElem? h)).2.2.2.1
  have initial : init = (materialize [] (r.additions.filter (Query.window c.lo hi))
      raw.exclusions).take c.cap := by
    unfold init
    rw [extras_exact,excluded]
    rfl
  rw [complete c raw ss _ _ _ seed excluded guard sorted
    (fun x hx late => False.elim (Int.not_lt_of_ge late (range x hx)))
    (fun x hx after before upper => by
      rw [image,ite_eq_right (show ¬ x < raw.seed by change ¬ x < base.seed; omega)]
      exact obs x (sub x hx) after before upper) ⟨[],r.additions.filter (Query.window c.lo hi),extras_exact _ _ _⟩ paid]
  have size : (groups r).length ≤ 315537897600 := group_bound s base stride pos n
  have len : (groups r).length = past.length + (ticks ss).length := by
    change ((Horizon.nominal r).map _).length = _
    rw [List.length_map,show Horizon.nominal r = _ from eq,List.length_append]
  have quota : (ticks ss).length ≤ machineQuota r := by
    simp only [machineQuota,show r.bound = .utc last from ending]
    omega
  have silent (x : Int) (hx : x ∈ past) (u : Int) (hu : u ∈ r.resolve x) : u < c.lo := by
    have := (bounds x (eq.symm ▸ List.mem_append_left _ hx) u hu).2
    have := early x hx
    omega
  unfold stream
  unfold init at initial
  rw [initial,Streaming.exact_run raw _ _ _ _ _ (fun x hx u hu => (bounds x (sub x hx) u hu).1)
    sorted,List.nil_append,stop]
  exact congrArg (fun xs => Outcome.done (xs.take c.cap))
    (utc_materialize r last c.lo hi ending past (ticks ss) eq silent _ quota)

open ZoneTable

def utcContext (base : Rule) (g : Resolution.Gap) (f : Resolution.Fold)
    (a : Int) (cs : List Change) (idx : Int → Nat) (lo hi last : Int) (cap : Nat) : Context :=
  { policyContext g f base a cs idx lo hi cap with
    stop := min hi (last+1)
    observe := fun upper x => civilCheck (indexedObserve g f lo upper x a cs (idx x)) }

/-- Once successful traversal is connected to the denotation, the same
    first-error and budget argument applies to either UNTIL basis. -/
theorem policy_result (c : Context) (hi : Int) (r : Rule) (ss : List Slot)
    (w : Nat) (positive : 0 < c.cap)
    (success : ∀ out, loop c ss (machineQuota r) (extras c hi r.additions)
      (w - (extras c hi r.additions).length) = .done out →
      Outcome.done out = .done (((evaluate r).filter (Query.window c.lo hi)).take c.cap)) :
    let init := extras c hi r.additions
    let fault := FirstError.search c (r.additions.filter (Query.window c.lo hi)) ss (machineQuota r) [] 0
    preload c ss (machineQuota r) init [] w =
      if w < init.length + (trace c ss (machineQuota r) init).length then .budget
      else match fault with
        | some (_,e) => .failure e
        | none => .done (((evaluate r).filter (Query.window c.lo hi)).take c.cap) := by
  intro init fault
  split
  · exact (full_threshold _ _ _ _ _).mpr (by assumption)
  rename_i enough
  have funded := (not_congr (full_threshold c ss (machineQuota r) init w)).mpr enough
  cases h : fault with
  | some p =>
    obtain ⟨i,e⟩ := p
    have bad := FirstError.fault_budget c hi r.additions ss (machineQuota r) w i e positive h
    change preload c ss (machineQuota r) init [] w =
      (if w ≤ init.length+i then .budget else .failure e) at bad
    split at bad
    · contradiction
    exact bad
  | none =>
    cases answer : preload c ss (machineQuota r) init [] w with
    | budget => contradiction
    | failure e =>
      obtain ⟨i,hit,_⟩ := (FirstError.query_failure c hi r.additions ss _ w e positive).mp answer
      change fault = some (i,e) at hit
      rw [h] at hit
      contradiction
    | done out =>
      rw [preload_cost,List.nil_append] at answer
      split at answer
      · contradiction
      exact success out answer

theorem utc_policy (s : Selectors) (base : Rule) (stride last : Int) (n w : Nat)
    (loSeed : 0 ≤ base.seed) (hiSeed : base.seed < 315537897600)
    (pos : 0 < stride) (ending : base.bound = .utc last)
    (g : Resolution.Gap) (f : Resolution.Fold)
    (a : Int) (cs : List Change) (idx : Int → Nat)
    (built : accepted true a cs) (part : ∀ x, partition cs x (idx x))
    (resolver : base.resolve = policyImages g f a cs)
    (lo hi : Int) (cap : Nat) (positive : 0 < cap) :
    let c := utcContext base g f a cs idx lo hi last cap
    let r := expand s base stride n
    let k := index s base.seed stride (lo + (extrema a a cs).1)
    let ss := if lo < c.stop then visits s base stride ((List.range n).drop k) else []
    let init := extras c hi r.additions
    let fault := FirstError.search c (r.additions.filter (Query.window lo hi)) ss (machineQuota r) [] 0
    preload c ss (machineQuota r) init [] w =
      if w < init.length + (trace c ss (machineQuota r) init).length then .budget
      else match fault with
        | some (_,e) => .failure e
        | none => .done (((evaluate r).filter (Query.window lo hi)).take cap) := by
  intro c r k ss init fault
  apply policy_result c hi r ss w positive
  intro out answer
  unfold ss at answer
  split at answer
  · let obs := fun upper x => table (totalGap g) (totalFold f) lo upper x a cs
    let raw := {c with observe := obs}
    have agree (upper x : Int) (p : Bool × List Int) (ok : c.observe upper x = .ok p) :
        obs upper x = .ok p := by
      apply total_observation g f _ _ _ _ _ _
      change civilCheck (indexedObserve g f lo upper x a cs (idx x)) = .ok p at ok
      rw [indexed_table _ _ _ _ _ _ _ _ (part x)] at ok
      exact ok
    have same := success_transfer c obs agree _ _ _ _ _ answer
    obtain ⟨va,vc,sep,initial,offsets⟩ := accepted_bounds true a cs built
    have correct (x : Int) :
        project (totalGap g) (totalFold f) x a cs = .ok (base.resolve x) := by
      rw [scan_exact _ _ _ _ _ va vc sep,resolver,total_scan]
    have full := utc_success s base stride (extrema a a cs).1 last hi n (w-init.length)
      loSeed hiSeed pos ending raw rfl rfl rfl rfl
      (fun x _ _ _ upper => table_hidden raw _ _ lo upper x a cs _ (Int.le_refl lo) rfl (correct x))
      (fun x _ t ht => image_bounds _ _ x a _ _ t cs _ initial offsets (correct x) ht)
    exact same.symm.trans (full (fun budget => by have := same.symm.trans budget; contradiction))
  · rename_i late
    rw [loop] at answer
    rw [← answer]
    rw [after_until r c.lo hi last ending late]
    exact congrArg Outcome.done (extras_exact c hi r.additions)

/-- Civil UNTIL guards the local label before either image is observed.
    This models traversal after the empty-window check. -/
theorem civil_policy (s : Selectors) (base : Rule) (stride last : Int) (n w : Nat)
    (loSeed : 0 ≤ base.seed) (hiSeed : base.seed < 315537897600)
    (pos : 0 < stride) (ending : base.bound = .civil last)
    (g : Resolution.Gap) (f : Resolution.Fold)
    (a : Int) (cs : List Change) (idx : Int → Nat)
    (built : accepted true a cs) (part : ∀ x, partition cs x (idx x))
    (resolver : base.resolve = policyImages g f a cs)
    (lo hi : Int) (cap : Nat) (positive : 0 < cap) :
    let c := { policyContext g f base a cs idx lo hi cap with
      civilStop := last+1
      observe := fun upper x => civilCheck (indexedObserve g f lo upper x a cs (idx x)) }
    let r := expand s base stride n
    let k := index s base.seed stride (lo + (extrema a a cs).1)
    let ss := visits s base stride ((List.range n).drop k)
    let init := extras c hi r.additions
    let fault := FirstError.search c (r.additions.filter (Query.window lo hi)) ss (machineQuota r) [] 0
    preload c ss (machineQuota r) init [] w =
      if w < init.length + (trace c ss (machineQuota r) init).length then .budget
      else match fault with
        | some (_,e) => .failure e
        | none => .done (((evaluate r).filter (Query.window lo hi)).take cap) := by
  intro c r k ss init fault
  apply policy_result c hi r ss w positive
  intro out answer
  let obs := fun upper x => table (totalGap g) (totalFold f) lo upper x a cs
  let raw := {c with observe := obs}
  have agree (upper x : Int) (p : Bool × List Int) (ok : c.observe upper x = .ok p) :
      obs upper x = .ok p := by
    apply total_observation g f _ _ _ _ _ _
    change civilCheck (indexedObserve g f lo upper x a cs (idx x)) = .ok p at ok
    rw [indexed_table _ _ _ _ _ _ _ _ (part x)] at ok
    exact ok
  have same := success_transfer c obs agree _ _ _ _ _ answer
  obtain ⟨va,vc,sep,initial,offsets⟩ := accepted_bounds true a cs built
  have correct (x : Int) :
      project (totalGap g) (totalFold f) x a cs = .ok (base.resolve x) := by
    rw [scan_exact _ _ _ _ _ va vc sep,resolver,total_scan]
  have full := query s base stride (extrema a a cs).1 n (w-init.length)
    loSeed hiSeed pos raw rfl rfl (by simp [ending])
    (fun x _ late => by
      change last+1 ≤ x at late
      simp [image,ending,show ¬ x ≤ last by omega])
    (fun x _ after before upper => by
      change base.seed ≤ x at after
      change x < last+1 at before
      rw [image,ite_eq_right (Int.not_lt.mpr after),ending]
      simp only [show x ≤ last by omega,ite_true]
      exact table_hidden raw _ _ lo upper x a cs _ (Int.le_refl lo) rfl (correct x))
    (fun x _ t ht => image_bounds _ _ x a _ _ t cs _ initial offsets (correct x) ht)
  change loop raw ss (machineQuota r) init (w-init.length) = .done out at same
  have initial_eq : init =
      (materialize [] (r.additions.filter (Query.window raw.lo raw.stop)) r.exclusions).take raw.cap :=
    extras_exact c hi r.additions
  generalize w - init.length = remaining at same full
  rw [initial_eq] at same
  dsimp only at full
  split at full
  · have bad := same.symm.trans full
    contradiction
  exact same.symm.trans full

/-- Restricting generated instants to the last tick in a half-open window
    cannot change the window, even when resolution reorders local labels. -/
theorem unbounded_window (r : Rule) (lo hi : Int) (kind : r.bound = .unbounded) :
    let capped := {r with bound := Bound.utc (hi-1)}
    (evaluate capped).filter (Query.window lo hi) =
      (evaluate r).filter (Query.window lo hi) := by
  intro capped
  have a := (Denotation.ordered capped).filter (Query.window lo hi)
  have b := (Denotation.ordered r).filter (Query.window lo hi)
  apply List.Perm.eq_of_pairwise (fun _ _ _ _ _ _ => by omega) a b
  apply (List.perm_ext_iff_of_nodup (a.imp (fun lt => Int.ne_of_lt lt))
    (b.imp (fun lt => Int.ne_of_lt lt))).mpr
  intro t
  rw [List.mem_filter,List.mem_filter,exact_set,exact_set,utc_membership capped (hi-1) t rfl,
    denotes,show limit r = (groups r).length by simp [limit,kind],without_count]
  have hits : (∃ g ∈ groups r, t ∈ g) ↔
      ∃ x ∈ r.periods.flatMap (select r.positions), r.seed ≤ x ∧ t ∈ r.resolve x := by
    constructor
    · rintro ⟨g,hg,ht⟩
      obtain ⟨x,hx,rfl⟩ := List.mem_map.mp hg
      exact ⟨x,hx,by simp [image,kind] at ht; grind⟩
    · rintro ⟨x,hx,anchor,hit⟩
      exact ⟨image r x,List.mem_map.mpr ⟨x,hx,rfl⟩,
        by simp [image,kind,Int.not_lt.mpr anchor,hit]⟩
  rw [hits]
  simp only [capped,Query.window,decide_eq_true_eq]
  grind

/-- No COUNT or UNTIL. Only the query cutoff limits observations. -/
theorem unbounded_policy (s : Selectors) (base : Rule) (stride : Int) (n w : Nat)
    (loSeed : 0 ≤ base.seed) (hiSeed : base.seed < 315537897600)
    (pos : 0 < stride) (ending : base.bound = .unbounded)
    (g : Resolution.Gap) (f : Resolution.Fold)
    (a : Int) (cs : List Change) (idx : Int → Nat)
    (built : accepted true a cs) (part : ∀ x, partition cs x (idx x))
    (resolver : base.resolve = policyImages g f a cs)
    (lo hi : Int) (cap : Nat) (positive : 0 < cap) :
    let c := { policyContext g f base a cs idx lo hi cap with
    observe := fun upper x => civilCheck (indexedObserve g f lo upper x a cs (idx x)) }
    let r := expand s base stride n
    let k := index s base.seed stride (lo + (extrema a a cs).1)
    let ss := if lo < c.stop then visits s base stride ((List.range n).drop k) else []
    let init := extras c hi r.additions
    let fault := FirstError.search c (r.additions.filter (Query.window lo hi)) ss (machineQuota r) [] 0
    preload c ss (machineQuota r) init [] w =
      if w < init.length + (trace c ss (machineQuota r) init).length then .budget
      else match fault with
        | some (_,e) => .failure e
        | none => .done (((evaluate r).filter (Query.window lo hi)).take cap) := by
  intro c r k ss init fault
  let capped := {base with bound := Bound.utc (hi-1)}
  have eq := utc_policy s capped stride (hi-1) n w loSeed hiSeed pos rfl g f a cs idx
    built part resolver lo hi cap positive
  have ctx : utcContext capped g f a cs idx lo hi (hi-1) cap = c := by
    unfold utcContext
    rw [show min hi (hi-1+1) = hi by omega]
    rfl
  have quota : machineQuota (expand s capped stride n) = machineQuota r := by
    simp [machineQuota,r,expand,capped,ending]
  have same : (evaluate (expand s capped stride n)).filter (Query.window lo hi) =
      (evaluate r).filter (Query.window lo hi) := unbounded_window r lo hi ending
  dsimp only at eq
  rw [ctx,quota,same] at eq
  exact eq

/-- An omitted period whose start fails the civil or UTC guard can
    never add a debit, regardless of prior insertions or policy faults. -/
theorem inactive_trace (c : Context) (pre : List Slot) (s : Slot) (tail : List Slot)
    (quota : Nat) (kept : List Int)
    (late : c.civilStop ≤ s.guardTick ∨ c.stop ≤ s.guardTick - c.maxOffset) :
    trace c (pre ++ s :: tail) quota kept = trace c pre quota kept := by
  induction pre generalizing quota kept with
  | nil =>
    have bound : cutoff c kept ≤ c.stop := by unfold cutoff; split <;> omega
    have off : active c (cutoff c kept) s.guardTick = false := by simp [active]; omega
    simp [trace,step,off]
  | cons x xs ih =>
    rw [List.cons_append,trace.eq_def,trace.eq_def c (x :: xs)]
    dsimp only
    cases step c x quota kept with
    | advance k batch => simp only [ih]
    | _ => rfl

def horizonKey (c : Context) := min c.civilStop (c.stop + c.maxOffset)

noncomputable def suffix (s : Selectors) (base : Rule) (stride : Int) (k n : Nat) :=
  visits s base stride ((List.range n).drop k)

theorem suffix_trace (s : Selectors) (base : Rule) (stride : Int) (pos : 0 < stride)
    (c : Context) (quota : Nat) (kept : List Int) (k n m : Nat) (more : n ≤ m)
    (stop : horizonKey c ≤ max 0 (bounds s base.seed stride n).1) :
    trace c (suffix s base stride k m) quota kept =
      trace c (suffix s base stride k n) quota kept := by
  induction more with
  | refl => rfl
  | @step j le ih =>
    rw [← ih]
    have start := Window.starts s base.seed stride n j pos le
    unfold suffix visits
    rw [List.range_succ]
    by_cases past : k ≤ j
    · rw [List.drop_append_of_le_length (by simpa using past : k ≤ (List.range j).length),
        List.flatMap_append,List.flatMap_cons,List.flatMap_nil,List.append_nil]
      unfold horizonKey at stop
      cases select base.positions (Candidates.period s base.seed stride j) <;>
        rw [Debit.period] <;> apply inactive_trace <;> simp only <;> omega
    · rw [List.drop_eq_nil_of_le (by simp; omega),List.drop_eq_nil_of_le (by simp; omega)]

theorem suffix_preload (s : Selectors) (base : Rule) (stride : Int) (pos : 0 < stride)
    (c : Context) (quota w : Nat) (init : List Int) (k n m : Nat) (more : n ≤ m)
    (stop : horizonKey c ≤ max 0 (bounds s base.seed stride n).1) :
    preload c (suffix s base stride k m) quota init [] w =
      preload c (suffix s base stride k n) quota init [] w := by
  rw [preload_cost,preload_cost]
  split
  · rfl
  rw [replay,replay,suffix_trace s base stride pos c quota _ k n m more stop]

/-- Existence of a least omitted index follows from an explicit bound.
    This is a specification of a stopping point, not a linear search. -/
theorem least_stop (p : Nat → Prop) (bound : Nat) (last : p bound) :
    ∃ n ≤ bound, p n ∧ ∀ i < n, ¬ p i := by
  cases bound with
  | zero => exact ⟨0,by omega,last,by intros; omega⟩
  | succ b =>
    by_cases smaller : ∃ i ≤ b, p i
    · obtain ⟨i,le,ok⟩ := smaller
      obtain ⟨n,hn,hit,minimal⟩ := least_stop p i ok
      exact ⟨n,by omega,hit,minimal⟩
    · exact ⟨b+1,by omega,last,fun i lt h => smaller ⟨i,by omega,h⟩⟩
termination_by bound
decreasing_by omega

theorem sufficient_horizon (s : Selectors) (base : Rule) (stride : Int) (pos : 0 < stride)
    (seed : 0 ≤ base.seed ∧ base.seed < 315537897600)
    (c : Context) (civil : c.civilStop ≤ 315537897600) :
    ∃ n ≤ Horizon.count s.freq,
      (∀ i, i < n ↔ max 0 (bounds s base.seed stride i).1 < horizonKey c) ∧
      ∀ k m, n ≤ m → ∀ quota init w,
        preload c (suffix s base stride k n) quota init [] w =
          preload c (suffix s base stride k m) quota init [] w := by
  have last := Horizon.after s base.seed stride (Horizon.count s.freq) seed pos (Nat.le_refl _)
  obtain ⟨n,size,stop,least⟩ := least_stop
    (fun i => horizonKey c ≤ max 0 (bounds s base.seed stride i).1) (Horizon.count s.freq)
    (by unfold horizonKey; omega)
  refine ⟨n,size,?_,fun k m more quota init w =>
    (suffix_preload s base stride pos c quota w init k n m more stop).symm⟩
  intro i
  constructor
  · exact fun lt => Int.lt_of_not_ge (least i lt)
  · intro before
    apply Nat.lt_of_not_ge
    intro ge
    have := Window.starts s base.seed stride n i pos (by omega)
    omega

/-- A table offset may put the UTC stopping point before local year
    one. Rust clamps a partial first week to zero. When the key is
    nonpositive, even this clipped first visit is inactive. -/
theorem clipped_stop (c : Context) (start : Int) :
    (c.civilStop ≤ max 0 start ∨ c.stop ≤ max 0 start - c.maxOffset) ↔
      horizonKey c ≤ 0 ∨ horizonKey c ≤ start := by
  unfold horizonKey
  omega

/-- If a smaller horizon meets the guard, the entire unbounded outcome
    equals evaluation to the proven civil bound. This applies after
    seeking, and also to COUNT rules starting at index zero. -/
theorem full_horizon (s : Selectors) (base : Rule) (stride : Int) (pos : 0 < stride)
    (seed : 0 ≤ base.seed ∧ base.seed < 315537897600)
    (c : Context) (civil : c.civilStop ≤ 315537897600)
    (k n quota w : Nat) (init : List Int)
    (stop : horizonKey c ≤ max 0 (bounds s base.seed stride n).1) :
    preload c (suffix s base stride k n) quota init [] w =
      preload c (suffix s base stride k (Horizon.count s.freq)) quota init [] w := by
  rcases Nat.le_total n (Horizon.count s.freq) with le|le
  · exact (suffix_preload s base stride pos c quota w init k _ _ le stop).symm
  have last := Horizon.after s base.seed stride (Horizon.count s.freq) seed pos (Nat.le_refl _)
  exact suffix_preload s base stride pos c quota w init k _ _ le (by unfold horizonKey; omega)

end Occura.Seek
