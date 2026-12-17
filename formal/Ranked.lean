import Seek

namespace Occura.Ranked
open Denotation Debit BudgetQuery Optimization Work

def tick (seed stride : Int) (i : Nat) := seed + i * stride

def slots (start : Nat → Int) (seed stride : Int) (indices : List Nat) :=
  indices.map fun i => Slot.mk (start i) (some (tick seed stride i))

theorem candidates (start : Nat → Int) (seed stride : Int) (is : List Nat) :
    ticks (slots start seed stride is) = is.map (tick seed stride) := by
  simp [ticks,slots,List.filterMap_map,Function.comp_def]

theorem ordered (seed stride : Int) (is : List Nat) (pos : 0 < stride)
    (sorted : is.Pairwise (· < ·)) :
    (is.map (tick seed stride)).Pairwise (· < ·) := by
  rw [List.pairwise_map]
  apply sorted.imp
  intro i j lt
  have := Int.mul_lt_mul_of_pos_right (show (i : Int) < j by omega) pos
  unfold tick
  omega

theorem aligned (start : Nat → Int) (seed stride : Int) (is : List Nat)
    (pos : 0 < stride) (sorted : is.Pairwise (· < ·))
    (begins : ∀ i ∈ is, start i ≤ tick seed stride i) :
    guards (slots start seed stride is) := by
  induction is with
  | nil => exact True.intro
  | cons i is ih =>
    obtain ⟨head,tail⟩ := List.forall_mem_cons.mp begins
    have h := (List.pairwise_cons.mp (show (tick seed stride i :: is.map (tick seed stride)).Pairwise
      (· < ·) from ordered _ _ _ pos sorted)).1
    constructor
    · intro x mem
      change x ∈ ticks (slots start seed stride (i::is)) at mem
      rw [candidates,List.map_cons] at mem
      rcases List.mem_cons.mp mem with rfl | m
      · exact head
      exact Int.le_trans head (Int.le_of_lt (h x m))
    · exact ih (List.pairwise_cons.mp sorted).2 tail

/-- When the computed rank exceeds the finite grid, both the
    exhausted suffix and the full filtered scan are empty. -/
theorem skip (seed stride lower upper : Int) (n count : Nat) (pos : 0 < stride) :
    let k := (firstIndex seed lower stride).toNat
    let gs := fun is : List Nat => is.map fun i => [tick seed stride i]
    Series.scan (Query.window lower upper) (gs ((List.range n).drop k)) (count-k) =
      Series.scan (Query.window lower upper) (gs (List.range n)) count := by
  intro k gs
  have silent (g : List Int) (hg : g ∈ gs ((List.range n).take k)) (t : Int) (ht : t ∈ g) :
      Query.window lower upper t = false := by
    obtain ⟨i,hi,rfl⟩ := List.mem_map.mp hg
    rw [List.take_range,List.mem_range] at hi
    have lt := (grid_prefix seed lower stride i pos (by omega)).mp
      (show (i : Int) < firstIndex seed lower stride by unfold k at hi; omega)
    simp [Query.window,tick,List.mem_singleton.mp ht]
    omega
  have rankEq : min k n = rank (gs ((List.range n).take k)) := by
    simp [gs,rank,List.filter_map,Function.comp_def]
    rw [List.filter_eq_self.mpr (by simp),List.length_range]
  have eq := skip_counted (Query.window lower upper) _ (gs ((List.range n).drop k))
    count _ silent rankEq
  unfold gs at eq ⊢
  rw [← List.map_append,List.take_append_drop] at eq
  rw [eq]
  by_cases small : k ≤ n
  · rw [Nat.min_eq_left small]
  rw [List.drop_eq_nil_of_le (by simp; omega : (List.range n).length ≤ k)]
  rfl

/-- A final period can still start in the civil domain when its
    inherited weekday falls beyond year 9999. It costs one visit if
    reached, with no candidate and no quota consumption. -/
def terminal (start : Nat → Int) (n : Nat) : List Slot :=
  if start n < 315537897600 then [⟨start n,none⟩] else []

theorem trailing (ss : List Slot) (start : Nat → Int) (n : Nat) (guard : guards ss) :
    ticks (ss ++ terminal start n) = ticks ss ∧ guards (ss ++ terminal start n) := by
  have empty : ticks (terminal start n) = [] := by
    unfold terminal
    split <;> rfl
  have eq (xs : List Slot) : ticks (xs ++ terminal start n) = ticks xs := by
    unfold ticks at *
    rw [List.filterMap_append,empty,List.append_nil]
  refine ⟨eq ss,?_⟩
  induction ss with
  | nil =>
    rw [List.nil_append,terminal]
    split
    · simp [guards,ticks]
    · exact True.intro
  | cons s ss ih =>
    rw [guards] at guard
    rw [List.cons_append,guards]
    exact ⟨by rw [← List.cons_append,eq]; exact guard.1,ih guard.2⟩

/-- Period starts may precede their candidates. Retaining them as guards
    keeps the last charged visit distinct from a quota stop. -/
theorem query (r : Rule) (c : Context) (start : Nat → Int) (stride : Int)
    (n count w : Nat) (pos : 0 < stride) (kind : r.bound = .count count)
    (seed : c.seed = r.seed) (excluded : c.excluded = r.exclusions)
    (fixed : c.maxOffset = 0)
    (plain : Horizon.nominal r = (List.range n).map (tick r.seed stride))
    (begins : ∀ i < n, start i ≤ tick r.seed stride i)
    (civil : ∀ i < n, tick r.seed stride i < c.civilStop)
    (utc : ∀ x, r.resolve x = [x])
    (observer : ∀ upper x, c.observe upper x = .ok (true,if x < upper then [x] else [])) :
    let k := (firstIndex r.seed c.lo stride).toNat
    let ss := slots start r.seed stride ((List.range n).drop k) ++ terminal start n
    let keep := Query.window c.lo c.stop
    let init := (materialize [] (r.additions.filter keep) r.exclusions).take c.cap
    loop c ss (count-k) init w =
      if w < (trace c ss (count-k) init).length then .budget
      else .done (((evaluate r).filter keep).take c.cap) := by
  intro k ss keep init
  have one (i : Nat) : image r (tick r.seed stride i) = [tick r.seed stride i] := by
    have := Int.mul_nonneg (show (0:Int) ≤ i by omega) (Int.le_of_lt pos)
    simp [image,kind,utc,tick,show ¬ r.seed + i*stride < r.seed by omega]
  have ⟨eqTicks,guard⟩ := trailing (slots start r.seed stride ((List.range n).drop k)) start n (aligned _ _ _ _ pos List.pairwise_lt_range.drop
    (fun i h => begins _ (List.mem_range.mp (List.mem_of_mem_drop h))))
  apply suffix_query c r ss w (count-k) seed excluded guard
  · intro x hx
    unfold ss at hx
    rw [eqTicks,candidates] at hx
    obtain ⟨i,h,rfl⟩ := List.mem_map.mp hx
    have := civil i (List.mem_range.mp (List.mem_of_mem_drop h))
    omega
  · intro x hx _ _ upper
    unfold ss at hx
    rw [eqTicks,candidates] at hx
    obtain ⟨i,_,rfl⟩ := List.mem_map.mp hx
    rw [one,observes,observer]
    split
    · exact ⟨_,rfl,.inl rfl⟩
    · refine ⟨[],rfl,.inr ⟨rfl,?_⟩⟩
      simp; omega
  · have eq : groups r = (List.range n).map (fun i => [tick r.seed stride i]) := by
      change (Horizon.nominal r).map _ = _
      simp [plain,List.map_map,Function.comp_def,one]
    unfold ss
    rw [eqTicks,candidates,eq,limit,kind]
    simp only [List.map_map,Function.comp_def,one]
    exact skip r.seed stride c.lo c.stop n count pos
  · unfold ss
    rw [eqTicks,candidates]
    exact ordered _ _ _ pos List.pairwise_lt_range.drop
  · simp [utc,fixed]

open Candidates

def simple (f : Frequency) (wk : Int) : Selectors :=
  ⟨f,wk,[],[],[],[],[],[],[],[]⟩

def width : Frequency → Int
  | .secondly => 1
  | .minutely => 60
  | .hourly => 3600
  | .daily => 86400
  | .weekly => 604800
  | _ => 0

theorem unique (f : Frequency) (wk seed step x : Int) (i : Nat)
    (fixed : 0 < width f) :
    x ∈ Candidates.period (simple f wk) seed step i ↔
      x = tick seed (width f * step) i ∧ 0 ≤ x ∧ x < 315537897600 := by
  rw [Candidates.period,membership]
  unfold bounds accepts dates
  cases Civil.civil (seed / 86400) with
  | mk y date =>
    obtain ⟨m,d⟩ := date
    cases Civil.civil (x / 86400) with
    | mk z other =>
      obtain ⟨u,v⟩ := other
      have mul : (i : Int)*step = step*i := Int.mul_comm _ _
      cases f <;> simp [simple,field,signed,byDay,inheritDay,Series.weekday,Periods.start,
        width,tick,Int.mul_left_comm (i : Int),mul] at fixed ⊢ <;> omega

theorem singleton (f : Frequency) (wk seed step : Int) (i : Nat)
    (fixed : 0 < width f)
    (inside : 0 ≤ tick seed (width f * step) i ∧ tick seed (width f * step) i < 315537897600) :
    select [] (Candidates.period (simple f wk) seed step i) = [tick seed (width f * step) i] := by
  let xs := Candidates.period (simple f wk) seed step i
  let t := tick seed (width f * step) i
  have mem : t ∈ xs := (unique f wk seed step t i fixed).mpr ⟨rfl,inside⟩
  have all (x : Int) (h : x ∈ xs) : x = t := ((unique f wk seed step x i fixed).mp h).1
  have strict : xs.Pairwise (· < ·) := Candidates.strict _ _ _ _
  change select [] xs = [t]
  cases h : xs with
  | nil => simp [h] at mem
  | cons x rest =>
    rw [h] at all strict
    have eq := all x (by simp)
    cases rest with
    | nil => rw [eq]; rfl
    | cons y ys =>
      have := all y (by simp)
      have := (List.pairwise_cons.mp strict).1 y (by simp)
      omega

theorem plain_grid (f : Frequency) (wk step : Int) (base : Rule) (n : Nat)
    (fixed : 0 < width f) (positions : base.positions = [])
    (inside : ∀ i < n, 0 ≤ tick base.seed (width f * step) i ∧
      tick base.seed (width f * step) i < 315537897600) :
    Horizon.nominal (expand (simple f wk) base step n) =
      (List.range n).map (tick base.seed (width f * step)) := by
  induction n with
  | zero => rfl
  | succ n ih =>
    have prev := ih (fun i h => inside i (by omega))
    simp only [Horizon.nominal,expand,positions] at prev ⊢
    rw [List.range_succ,List.map_append,List.flatMap_append,prev,List.map_append]
    simp [singleton f wk base.seed step n fixed (inside n (by omega))]

def horizon (seed stride : Int) : Nat := (firstIndex seed 315537897600 stride).toNat

theorem live (seed stride : Int) (pos : 0 < stride) (i : Nat) :
    i < horizon seed stride ↔ tick seed stride i < 315537897600 := by
  have := grid_prefix seed 315537897600 stride i pos (by omega)
  unfold horizon tick
  omega

theorem clipped (f : Frequency) (wk step : Int) (base : Rule)
    (fixed : 0 < width f) (pos : 0 < step) (positions : base.positions = [])
    (lo : 0 ≤ base.seed) (m : Nat) (more : horizon base.seed (width f * step) ≤ m) :
    let stride := width f * step
    Horizon.nominal (expand (simple f wk) base step m) =
      (List.range (horizon base.seed stride)).map (tick base.seed stride) := by
  intro stride
  have positive := Int.mul_pos fixed pos
  induction more with
  | refl =>
    apply plain_grid _ _ _ _ _ fixed positions
    intro i h
    have := Int.mul_nonneg (show (0:Int) ≤ i by omega) (Int.le_of_lt positive)
    exact ⟨by unfold tick; omega,(live _ _ positive i).mp h⟩
  | @step i le ih =>
    have late := mt (live base.seed _ positive i).mpr (Nat.not_lt_of_le le)
    have empty : Candidates.period (simple f wk) base.seed step i = [] := by
      apply List.eq_nil_iff_forall_not_mem.mpr
      intro x hx
      obtain ⟨rfl,_,h⟩ := (unique _ _ _ _ _ _ fixed).mp hx
      exact late h
    simp only [Horizon.nominal,expand,positions] at ih ⊢
    rw [List.range_succ,List.map_append,List.flatMap_append,ih]
    simp [empty,select,Periods.enumerate]

theorem final_start (f : Frequency) (wk step seed : Int) (i : Nat)
    (fixed : 0 < width f) (pos : 0 < step)
    (late : 315537897600 ≤ tick seed (width f * step) i) :
    315537897600 ≤ (bounds (simple f wk) seed step (i+1)).1 := by
  unfold bounds
  cases Civil.civil (seed/86400) with
  | mk y date =>
    obtain ⟨m,d⟩ := date
    have mul : (i : Int)*step = step*i := Int.mul_comm _ _
    cases f <;> simp [simple,width,tick,Periods.start,Int.mul_left_comm (i : Int),
      mul,Int.mul_add] at fixed late ⊢ <;> omega

theorem slot_visits (f : Frequency) (wk step : Int) (base : Rule)
    (fixed : 0 < width f) (pos : 0 < step) (positions : base.positions = [])
    (lo : 0 ≤ base.seed) (is : List Nat)
    (valid : ∀ i ∈ is, i < horizon base.seed (width f * step)) :
    visits (simple f wk) base step is =
      slots (fun i => max 0 (bounds (simple f wk) base.seed step i).1)
        base.seed (width f * step) is := by
  induction is with
  | nil => rfl
  | cons i rest ih =>
    have positive := Int.mul_pos fixed pos
    have nonneg := Int.mul_nonneg (show (0:Int) ≤ i by omega) (Int.le_of_lt positive)
    have inside := (live _ _ positive i).mp (valid i (by simp))
    have tail := ih (fun j h => valid j (List.mem_cons_of_mem _ h))
    simp only [visits,slots,List.flatMap_cons,List.map_cons] at tail ⊢
    rw [tail, positions, singleton f wk base.seed step i fixed ⟨by unfold tick; omega,inside⟩]
    rfl

/-- Retain the guard of a final partial period even when its tick is out of range. -/
theorem ranked_visits (f : Frequency) (wk step : Int) (base : Rule)
    (fixed : 0 < width f) (pos : 0 < step) (positions : base.positions = [])
    (lo : 0 ≤ base.seed) (k : Nat) (le : k ≤ horizon base.seed (width f * step)) :
    let stride := width f * step
    let n := horizon base.seed stride
    let start := fun i => max 0 (bounds (simple f wk) base.seed step i).1
    let stop := if start n < 315537897600 then n+1 else n
    Seek.suffix (simple f wk) base step k stop =
      slots start base.seed stride ((List.range n).drop k) ++ terminal start n := by
  intro stride n start stop
  have core := slot_visits f wk step base fixed pos positions lo ((List.range n).drop k)
    (fun _ h => List.mem_range.mp (List.mem_of_mem_drop h))
  unfold stop terminal Seek.suffix
  split
  · have late := mt (live base.seed _ (Int.mul_pos fixed pos) n).mpr (Nat.lt_irrefl n)
    have empty : Candidates.period (simple f wk) base.seed step n = [] := by
      apply List.eq_nil_iff_forall_not_mem.mpr
      intro x hx
      obtain ⟨rfl,_,h⟩ := (unique _ _ _ _ _ _ fixed).mp hx
      exact late h
    rw [List.range_succ,List.drop_append_of_le_length (by simpa using le : k ≤ (List.range n).length)]
    unfold visits at core ⊢
    rw [List.flatMap_append,core]
    simp [empty,positions,select,Periods.enumerate,Debit.period,start,stride]
  · rw [List.append_nil]
    exact core

/-- The ordinary period traversal after the same seek has identical debits
    and outcomes for every budget, even with a longer enumeration horizon. -/
theorem ranked_horizon (f : Frequency) (wk step : Int) (base : Rule)
    (fixed : 0 < width f) (pos : 0 < step) (positions : base.positions = [])
    (lo : 0 ≤ base.seed) (k m : Nat) (le : k ≤ horizon base.seed (width f * step))
    (more : horizon base.seed (width f * step) < m)
    (c : Context) (civil : c.civilStop ≤ 315537897600) (quota w : Nat) (init : List Int) :
    let stride := width f * step
    let n := horizon base.seed stride
    let start := fun i => max 0 (bounds (simple f wk) base.seed step i).1
    let ss := slots start base.seed stride ((List.range n).drop k) ++ terminal start n
    let ordinary := Seek.suffix (simple f wk) base step k m
    trace c ordinary quota init = trace c ss quota init ∧
      preload c ordinary quota init [] w = preload c ss quota init [] w := by
  intro stride n start ss ordinary
  let stop := if start n < 315537897600 then n+1 else n
  change n < m at more
  have within : stop ≤ m := by unfold stop; split <;> omega
  have late := mt (live base.seed _ (Int.mul_pos fixed pos) n).mpr (Nat.lt_irrefl n)
  have final := final_start f wk step base.seed n fixed pos (by omega)
  have guard : Seek.horizonKey c ≤ start stop := by
    unfold Seek.horizonKey stop
    split
    · unfold start; omega
    · omega
  have eq : Seek.suffix (simple f wk) base step k stop = ss :=
    ranked_visits f wk step base fixed pos positions lo k le
  rw [← eq]
  exact ⟨Seek.suffix_trace _ _ _ pos c quota init k stop m within guard,
    Seek.suffix_preload _ _ _ pos c quota w init k stop m within guard⟩

theorem seek_within (seed stride lower : Int) (pos : 0 < stride)
    (hi : lower ≤ 315537897600) :
    (firstIndex seed lower stride).toNat ≤ horizon seed stride := by
  let n := horizon seed stride
  have late := mt (live seed stride pos n).mpr (Nat.lt_irrefl n)
  have prior := grid_prefix seed lower stride n pos (by omega)
  unfold tick at late
  change _ ≤ n
  omega

/-- The complete grid ends at the first unsupported candidate. Include
    the visit to its period exactly when the period itself starts in range. -/
theorem expanded_query (f : Frequency) (wk step : Int) (base : Rule) (count w : Nat)
    (fixed : 0 < width f) (pos : 0 < step) (positions : base.positions = [])
    (kind : base.bound = .count count) (utc : ∀ x, base.resolve x = [x])
    (lo : 0 ≤ base.seed) (hi : base.seed < 315537897600)
    (c : Context) (seed : c.seed = base.seed) (excluded : c.excluded = base.exclusions)
    (offset : c.maxOffset = 0) (civil : c.civilStop = 315537897600)
    (lower : c.lo ≤ 315537897600)
    (observer : ∀ upper x, c.observe upper x = .ok (true,if x < upper then [x] else [])) :
    let stride := width f * step
    let n := horizon base.seed stride
    let r := expand (simple f wk) base step (n+1)
    let start := fun i => max 0 (bounds (simple f wk) base.seed step i).1
    let k := (firstIndex base.seed c.lo stride).toNat
    let ss := slots start base.seed stride ((List.range n).drop k) ++ terminal start n
    let keep := Query.window c.lo c.stop
    let init := extras c c.stop base.additions
    k ≤ n ∧ 0 < n ∧ 315537897600 ≤ start (n+1) ∧
    preload c ss (count-k) init [] w =
      if w < init.length + (trace c ss (count-k) init).length then .budget
      else .done (((evaluate r).filter keep).take c.cap) := by
  intro stride n r start k ss keep init
  have positive := Int.mul_pos fixed pos
  have inside (i : Nat) (h : i < n) : 0 ≤ tick base.seed stride i ∧
      tick base.seed stride i < 315537897600 := by
    have := Int.mul_nonneg (show (0:Int) ≤ i by omega) (Int.le_of_lt positive)
    exact ⟨by unfold tick stride; omega,(live _ _ positive i).mp h⟩
  have begins (i : Nat) (h : i < n) : start i ≤ tick base.seed stride i := by
    have mem := (unique f wk base.seed step _ i fixed).mpr ⟨rfl,inside i h⟩
    have b := (complete_period _ _ _ _ _).mp mem
    unfold start stride
    omega
  have late := mt (live base.seed _ positive n).mpr (Nat.lt_irrefl n)
  have final := final_start f wk step base.seed n fixed pos (by omega)
  refine ⟨seek_within _ _ _ positive lower,(live _ _ positive 0).mpr (by simpa [tick] using hi),
    by unfold start; omega,?_⟩
  rw [preload_cost,List.nil_append]
  split
  · rw [ite_eq_left (by omega)]
  have eq := query r c start stride n count (w-init.length) positive kind seed excluded offset
    (clipped f wk step base fixed pos positions lo (n+1) (Nat.le_succ n)) begins
    (fun i h => civil.symm ▸ (inside i h).2) utc observer

  have initial : init = (materialize [] (base.additions.filter keep) base.exclusions).take c.cap := by
    unfold init
    rw [extras_exact,excluded]
  rw [show loop c ss (count-k) init (w-init.length) =
    (if w-init.length < (trace c ss (count-k) init).length then .budget
      else .done (((evaluate r).filter keep).take c.cap)) from by
        generalize w - init.length = u at eq ⊢
        rw [initial]
        exact eq]
  repeat' first | rfl | omega | split

open Series

/-- A ranked UTC query deducts the skipped rank even with the machine
    sentinel for no COUNT. UNTIL clips only generated hits. -/
theorem ranked_until (f : Frequency) (wk step last hi : Int) (base : Rule) (w : Nat)
    (fixed : 0 < width f) (pos : 0 < step) (positions : base.positions = [])
    (kind : base.bound = .utc last) (utc : ∀ x, base.resolve x = [x])
    (lo : 0 ≤ base.seed) (c : Context) (seed : c.seed = base.seed)
    (excluded : c.excluded = base.exclusions) (offset : c.maxOffset = 0)
    (civil : c.civilStop = 315537897600) (stop : c.stop = min hi (last+1))
    (lower : c.lo ≤ 315537897600)
    (observer : ∀ upper x, c.lo ≤ x → c.observe upper x = .ok (true,if x < upper then [x] else [])) :
    let stride := width f * step
    let n := horizon base.seed stride
    let r := expand (simple f wk) base step (n+1)
    let start := fun i => max 0 (bounds (simple f wk) base.seed step i).1
    let k := (firstIndex base.seed c.lo stride).toNat
    let ss := if c.lo < c.stop then
      slots start base.seed stride ((List.range n).drop k) ++ terminal start n else []
    let quota := machineQuota r - k
    let init := extras c hi r.additions
    preload c ss quota init [] w =
      if w < init.length + (trace c ss quota init).length then .budget
      else .done (((evaluate r).filter (Query.window c.lo hi)).take c.cap) := by
  intro stride n r start k ss quota init
  split
  · exact (full_threshold _ _ _ _ _).mpr (by assumption)
  rename_i enough
  have paid := (not_congr (full_threshold c ss quota init w)).mpr enough
  rw [preload_cost,List.nil_append] at paid ⊢
  split at paid
  · contradiction
  rename_i funded
  rw [ite_eq_right funded]
  have ending : r.bound = .utc last := kind
  have initial : init = (materialize [] (r.additions.filter (Query.window c.lo hi))
      r.exclusions).take c.cap := by
    unfold init
    rw [extras_exact,excluded]
    rfl
  unfold ss at paid ⊢
  split at paid
  case isFalse late =>
    rw [ite_eq_right late,loop,initial]
    rw [stop] at late
    rw [Seek.after_until r c.lo hi last ending late]
  rename_i active
  rw [ite_eq_left active]
  have positive : 0 < stride := Int.mul_pos fixed pos
  have le : k ≤ n := seek_within _ _ _ positive lower
  let is := (List.range n).drop k
  let suffix := slots start base.seed stride is ++ terminal start n
  let past := ((List.range n).take k).map (tick base.seed stride)
  let raw := {r with bound := Bound.unbounded}
  have begins (i : Nat) (h : i ∈ is) : start i ≤ tick base.seed stride i := by
    have inside := (live _ _ positive i).mp (List.mem_range.mp (List.mem_of_mem_drop h))
    have nonneg := Int.mul_nonneg (show (0:Int) ≤ i by omega) (Int.le_of_lt positive)
    have mem := (unique f wk base.seed step _ i fixed).mpr
      (show tick base.seed stride i = _ ∧ _ from ⟨rfl,by unfold tick; omega,inside⟩)
    have b := (complete_period _ _ _ _ _).mp mem
    unfold start
    omega
  obtain ⟨eqTicks,guard⟩ := trailing _ start n
    (aligned _ _ _ is positive List.pairwise_lt_range.drop begins)
  have post : ticks suffix = is.map (tick base.seed stride) := eqTicks.trans (candidates ..)
  have plain : Horizon.nominal r = (List.range n).map (tick base.seed stride) :=
    clipped f wk step base fixed pos positions lo (n+1) (Nat.le_succ n)
  have parts : Horizon.nominal r = past ++ ticks suffix := by
    rw [plain,post]
    unfold past is
    rw [← List.map_append,List.take_append_drop]
  have sorted : (ticks suffix).Pairwise (· < ·) := by
    rw [post]
    exact Ranked.ordered _ _ _ positive List.pairwise_lt_range.drop
  have range (x : Int) (h : x ∈ ticks suffix) : c.lo ≤ x ∧ x < c.civilStop := by
    rw [post] at h
    obtain ⟨i,hi,rfl⟩ := List.mem_map.mp h
    have lt := (live _ _ positive i).mp (List.mem_range.mp (List.mem_of_mem_drop hi))
    have lowerIndex : k ≤ i := by
      simp [is,List.range_eq_range',List.drop_range',List.mem_range'] at hi
      omega
    have bound := grid_prefix base.seed c.lo stride i positive (by omega)
    unfold k at lowerIndex
    unfold tick at *
    omega
  have large : (ticks suffix).length ≤ quota := by
    have bound : (groups r).length ≤ 315537897600 := group_bound (simple f wk) base step pos (n+1)
    change ((Horizon.nominal r).map _).length ≤ _ at bound
    rw [List.length_map,plain,List.length_map,List.length_range] at bound
    rw [post,List.length_map]
    simp only [quota,machineQuota,ending,is,List.length_drop,List.length_range]
    omega
  have silent (x : Int) (hx : x ∈ past) (u : Int) (hu : u ∈ r.resolve x) : u < c.lo := by
    obtain ⟨i,h,rfl⟩ := List.mem_map.mp hx
    rw [List.take_range,List.mem_range] at h
    have lt := (grid_prefix base.seed c.lo stride i positive (by omega)).mp
      (show (i : Int) < firstIndex base.seed c.lo stride by unfold k at h; omega)
    change u ∈ base.resolve _ at hu
    rw [utc,List.mem_singleton] at hu
    exact hu ▸ lt
  rw [complete c raw suffix _ _ _ seed excluded guard sorted
    (fun x hx late => False.elim (Int.not_lt_of_ge late (range x hx).2))
    (fun x hx after _ upper => by
      have one : image raw x = [x] := by
        rw [image,ite_eq_right (show ¬ x < raw.seed by change ¬ x < base.seed; omega)]
        exact utc x
      rw [one,observes,observer upper x (range x hx).1]
      split
      · exact ⟨_,rfl,.inl rfl⟩
      · refine ⟨[],rfl,.inr ⟨rfl,?_⟩⟩
        simp; omega) ⟨[],r.additions.filter (Query.window c.lo hi),extras_exact _ _ _⟩ paid]
  unfold stream
  change init = (materialize [] _ raw.exclusions).take _ at initial
  unfold init at initial
  rw [initial,Streaming.exact_run raw _ _ _ _ _ (by change ∀ x ∈ _, ∀ t ∈ base.resolve x, _; simp [utc,offset])
    sorted,List.nil_append,stop]
  exact congrArg (fun xs => Outcome.done (xs.take c.cap))
    (Seek.utc_materialize r last c.lo hi ending past (ticks suffix) parts silent _ large)

/-- The finite query window suffices to apply the ranked UTC proof to
    an open-ended rule, without altering the submitted specification. -/
theorem ranked_unbounded (f : Frequency) (wk step hi : Int) (base : Rule) (w : Nat)
    (fixed : 0 < width f) (pos : 0 < step) (positions : base.positions = [])
    (kind : base.bound = .unbounded) (utc : ∀ x, base.resolve x = [x])
    (lo : 0 ≤ base.seed) (c : Context) (seed : c.seed = base.seed)
    (excluded : c.excluded = base.exclusions) (offset : c.maxOffset = 0)
    (civil : c.civilStop = 315537897600) (stop : c.stop = hi)
    (lower : c.lo ≤ 315537897600)
    (observer : ∀ upper x, c.lo ≤ x → c.observe upper x = .ok (true,if x < upper then [x] else [])) :
    let stride := width f * step
    let n := horizon base.seed stride
    let r := expand (simple f wk) base step (n+1)
    let start := fun i => max 0 (bounds (simple f wk) base.seed step i).1
    let k := (firstIndex base.seed c.lo stride).toNat
    let ss := if c.lo < c.stop then
      slots start base.seed stride ((List.range n).drop k) ++ terminal start n else []
    let quota := machineQuota r - k
    let init := extras c hi r.additions
    preload c ss quota init [] w =
      if w < init.length + (trace c ss quota init).length then .budget
      else .done (((evaluate r).filter (Query.window c.lo hi)).take c.cap) := by
  intro stride n r start k ss quota init
  let capped := {base with bound := Bound.utc (hi-1)}
  have eq := ranked_until f wk step (hi-1) hi capped w fixed pos positions rfl utc lo
    c seed excluded offset civil (by omega) lower observer
  have size : machineQuota (expand (simple f wk) capped step (n+1)) = machineQuota r := by
    simp [machineQuota,r,expand,capped,kind]
  have same : (evaluate (expand (simple f wk) capped step (n+1))).filter (Query.window c.lo hi) =
      (evaluate r).filter (Query.window c.lo hi) := Seek.unbounded_window r c.lo hi kind
  dsimp only at eq
  rw [size,same] at eq
  exact eq

/-- The Rust grid check admits every rank through the probe after
    the first unsupported nominal tick. It bounds the widened product
    before asking whether the machine multiplication is safe. -/
theorem probe_domain (seed stride : Int) (i : Nat)
    (s : 0 ≤ seed ∧ seed < 315537897600)
    (d : 0 < stride ∧ stride ≤ 2147483647 * 604800)
    (probe : i ≤ horizon seed stride + 1) :
    (i : Int) ≤ 315537897601 ∧ (i : Int) * stride ≤ 315537897600 + 2 * stride := by
  have h := grid_bounds seed 315537897600 stride s (by omega) d
  let k := firstIndex seed 315537897600 stride
  have hi : k * stride ≤ max (315537897600 - seed) 0 + stride - 1 :=
    (Int.le_ediv_iff_mul_le d.1).mp (Int.le_refl k)
  change i ≤ k.toNat + 1 at probe
  have idx : (i : Int) ≤ k + 1 := by unfold k at *; omega
  have offset := Int.mul_le_mul_of_nonneg_right idx (by omega : 0 ≤ stride)
  rw [Int.add_mul, Int.one_mul] at offset
  unfold k at *
  omega

/-- The seed lies in exactly one aligned period. WKST fixes the
    alignment for weekly grids, even if the first start is negative. -/
def origin (f : Frequency) (wk : Int) : Int :=
  match f with
  | .weekly => wk * 86400
  | _ => 0

theorem grid_bounds_exact (f : Frequency) (wk seed step base : Int) (i : Nat)
    (fixed : 0 < width f) (contains : base ≤ seed ∧ seed < base + width f)
    (alignedBase : (base - origin f wk) % width f = 0) :
    let start := base + (i : Int) * (width f * step)
    bounds (simple f wk) seed step i = (start, start + width f) := by
  unfold bounds
  cases Civil.civil (seed / 86400) with
  | mk y date =>
    obtain ⟨m,d⟩ := date
    have mul : (i : Int)*step = step*i := Int.mul_comm _ _
    cases f <;> simp [simple,width,origin,Periods.start,Int.mul_left_comm (i : Int),
      mul] at fixed contains alignedBase ⊢ <;> omega

/-- Clipping both ends of a fixed period before date selection preserves
    the complete ordered list. In particular, positional selection sees
    exactly the same ranks in a partial first or last week. -/
theorem clipped_slots (r : Selectors) (seed lo hi : Int) :
    Candidates.slots r seed (max 0 lo) (min hi 315537897600) = Candidates.slots r seed lo hi := by
  have a := Candidates.strict r seed (max 0 lo) (min hi 315537897600)
  have b := Candidates.strict r seed lo hi
  apply List.Perm.eq_of_pairwise (fun _ _ _ _ _ _ => by omega) a b
  apply (List.perm_ext_iff_of_nodup (a.imp (fun lt => Int.ne_of_lt lt))
    (b.imp (fun lt => Int.ne_of_lt lt))).mpr
  intro t
  rw [membership,membership]
  constructor <;> rintro ⟨h,k,l,m,ok⟩ <;> exact ⟨by omega,by omega,l,m,ok⟩

theorem grid_candidates (r : Selectors) (seed step base : Int) (i : Nat)
    (fixed : 0 < width r.freq) (contains : base ≤ seed ∧ seed < base + width r.freq)
    (alignedBase : (base - origin r.freq r.wkst) % width r.freq = 0) :
    let start := base + (i : Int) * (width r.freq * step)
    (if start < 315537897600 then
      Candidates.slots r seed (max 0 start) (min (start + width r.freq) 315537897600)
     else []) = Candidates.period r seed step i := by
  intro start
  have bound : bounds r seed step i = (start,start + width r.freq) :=
    grid_bounds_exact r.freq r.wkst seed step base i fixed contains alignedBase
  rw [Candidates.period,bound]
  split
  · exact clipped_slots _ _ _ _
  · symm
    apply List.eq_nil_iff_forall_not_mem.mpr
    intro t ht
    have h := (membership _ _ _ _ _).mp ht
    simp only at h
    omega

/-- Connect the constructor's direct origin formula to the alignment
    premise and the machine ranges of the period check. -/
theorem constructor_domain (f : Frequency) (wk seed step : Int)
    (fixed : 0 < width f) (civil : 0 ≤ seed ∧ seed < 315537897600)
    (interval : 1 ≤ step ∧ step ≤ 2147483647) :
    let base := if f = .weekly then Periods.start wk (seed/86400) * 86400
                else seed / width f * width f
    (-518400 : Int) ≤ base ∧ base < 315537897600 ∧ base ≤ seed ∧ seed < base + width f ∧
    (base - origin f wk) % width f = 0 ∧
    width f ≤ 604800 ∧ width f ≤ width f * step ∧ width f * step ≤ 604800 * 2147483647 := by
  cases f <;> simp [width,origin,Periods.start] at fixed ⊢ <;> omega

/-- Connect the SECONDLY product's integer clock projections to the
    unique mathematical candidate, without a machine division model. -/
theorem secondly_product (wk seed step : Int) (i : Nat)
    (inside : 0 ≤ tick seed step i ∧ tick seed step i < 315537897600) :
    let t := tick seed step i
    let day := t / 86400
    let h := t / 3600 % 24
    let m := t / 60 % 60
    let s := t % 60
    0 ≤ day ∧ day < 3652059 ∧
    select [] (Candidates.period (simple .secondly wk) seed step i) =
      [day * 86400 + h * 3600 + m * 60 + s] := by
  have one := singleton .secondly wk seed step i (by decide)
  simp only [width, Int.one_mul] at one
  rw [one inside]
  simp only [List.cons.injEq]
  exact ⟨by omega, by omega, by omega, trivial⟩

/-- Contract for RRule::selects when no BY parts are specified.
    The candidate and seed are day indices, not seconds. -/
theorem plain_date_selection (f : Frequency) (wk seed day : Int) :
    dates (simple f wk) seed day ↔
      match f with
      | .weekly => seed % 7 = day % 7
      | .monthly => (Civil.civil seed).2.2 = (Civil.civil day).2.2
      | .yearly => (Civil.civil seed).2 = (Civil.civil day).2
      | _ => True := by
  unfold dates
  cases a : Civil.civil seed with
  | mk sy sd =>
    obtain ⟨sm,s⟩ := sd
    cases b : Civil.civil day with
    | mk y md =>
      obtain ⟨m,d⟩ := md
      cases f <;> simp [simple,signed,byDay,inheritDay,Series.weekday,a,eq_comm,and_comm]

/-- Even when a period is supplied independently of DTSTART and the
    interval, only the clock suffix below the frequency is inherited. -/
theorem subday_product (f : Frequency) (wk seed t : Int)
    (sub : 0 < width f ∧ width f ≤ 86400) (civil : 0 ≤ t ∧ t < 315537897600) :
    let start := t / width f * width f
    Candidates.slots (simple f wk) seed start (start + width f) =
      [start + seed % width f] := by
  intro start
  apply List.Perm.eq_of_pairwise (fun _ _ _ _ _ _ => by omega)
    (Candidates.strict _ _ _ _) (by simp)
  apply (List.perm_ext_iff_of_nodup
    ((Candidates.strict _ _ _ _).imp (fun lt => Int.ne_of_lt lt)) (by simp)).mpr
  intro x
  rw [membership, List.mem_singleton, accepts, plain_date_selection]
  unfold start
  cases f <;> simp [width,field,simple] at sub ⊢ <;> omega

/-- The arithmetic premises used by the Rust SECONDLY product check
    cover every supported tick and seed, including the exclusive end. -/
theorem secondly_domain (t seed : Int)
    (ht : 0 ≤ t ∧ t < 315537897600) (hs : 0 ≤ seed ∧ seed < 315537897600) :
    1 ≤ t + 1 ∧ t + 1 ≤ 315537897600 ∧ t + 1 < 2^39 ∧ seed < 2^39 ∧
    0 ≤ t / 86400 ∧ t / 86400 < 3652059 ∧
    0 ≤ seed / 86400 ∧ seed / 86400 < 3652059 ∧
    0 ≤ t / 3600 % 24 ∧ t / 3600 % 24 < 24 ∧
    0 ≤ t / 60 % 60 ∧ t / 60 % 60 < 60 ∧
    0 ≤ t % 60 ∧ t % 60 < 60 ∧
    t / 86400 * 86400 + t / 3600 % 24 * 3600 + t / 60 % 60 * 60 + t % 60 = t := by
  omega

/-- A single-day clock template retains clock selectors, but the
    original day predicate must be applied separately. -/
def clockOnly (r : Selectors) : Selectors :=
  {simple r.freq r.wkst with hours := r.hours, minutes := r.minutes, seconds := r.seconds}

theorem clock_template (r : Selectors) (seed day x : Int)
    (sub : 0 < width r.freq ∧ width r.freq ≤ 86400) (inside : 0 ≤ x ∧ x < 86400) :
    accepts r seed (day * 86400 + x) ↔
      dates r (seed / 86400) day ∧ accepts (clockOnly r) (seed % 86400) x := by
  have yes : dates (clockOnly r) (seed % 86400 / 86400) (x / 86400) := by
    change dates (simple r.freq r.wkst) _ _
    rw [plain_date_selection]
    cases e : r.freq <;> simp [e,width] at sub ⊢
  rw [accepts, accepts, show (day * 86400 + x) / 86400 = day by omega]
  simp only [yes, true_and]
  simp only [clockOnly,simple,
    show (day * 86400 + x) / 3600 % 24 = x / 3600 % 24 by omega,
    show (day * 86400 + x) / 60 % 60 = x / 60 % 60 by omega,
    show (day * 86400 + x) % 60 = x % 60 by omega,
    show seed % 86400 / 3600 % 24 = seed / 3600 % 24 by omega,
    show seed % 86400 / 60 % 60 = seed / 60 % 60 by omega,
    show seed % 86400 % 60 = seed % 60 by omega]

theorem position_map (ps xs : List Int) (f : Int → Int) :
    select ps (xs.map f) = (select ps xs).map f := by
  simp [select,List.map_filterMap]

open scoped Classical
/-- Apply the date filter on the original civil day. The clock product
    and BYSETPOS may then be computed entirely on day zero. -/
theorem relocate (r : Selectors) (seed day lo hi : Int) (ps : List Int)
    (sub : 0 < width r.freq ∧ width r.freq ≤ 86400)
    (civil : 0 ≤ day ∧ day < 3652059) (span : 0 ≤ lo ∧ hi ≤ 86400) :
    let offset := day * 86400
    let xs := Candidates.slots (clockOnly r) (seed % 86400) lo hi
    select ps (Candidates.slots r seed (offset + lo) (offset + hi)) =
      if dates r (seed / 86400) day then
        (select ps xs).map (offset + ·) else [] := by
  classical
  intro offset xs
  have left := Candidates.strict r seed (offset + lo) (offset + hi)
  have right : (xs.map (offset + ·)).Pairwise (· < ·) := by
    rw [List.pairwise_map]
    exact (Candidates.strict _ _ _ _).imp (by intro a b h; omega)
  split
  · rename_i ok
    rw [← position_map]
    congr 1
    apply List.Perm.eq_of_pairwise (fun _ _ _ _ _ _ => by omega) left right
    apply (List.perm_ext_iff_of_nodup (left.imp (fun h => Int.ne_of_lt h))
      (right.imp (fun h => Int.ne_of_lt h))).mpr
    intro t
    rw [membership, List.mem_map]
    unfold xs offset
    constructor
    · rintro ⟨a,b,_,_,accept⟩
      refine ⟨t - day * 86400, (membership _ _ _ _ _).mpr ⟨by omega,by omega,by omega,by omega,?_⟩,by omega⟩
      apply ((clock_template r seed day _ sub (by omega)).mp _).2
      simpa only [show day * 86400 + (t - day * 86400) = t by omega] using accept
    · rintro ⟨x,h,rfl⟩
      obtain ⟨a,b,_,_,accept⟩ := (membership _ _ _ _ _).mp h
      exact ⟨by omega,by omega,by omega,by omega,
        (clock_template r seed day x sub (by omega)).mpr ⟨ok,accept⟩⟩
  · rename_i bad
    apply List.eq_nil_iff_forall_not_mem.mpr
    intro t h
    obtain ⟨i,hit,_⟩ := (selected _ _ _).mp h
    obtain ⟨a,b,_,_,accept⟩ := (membership _ _ _ _ _).mp (List.mem_of_getElem? hit)
    unfold offset at a b
    apply bad
    apply ((clock_template r seed day (t - day * 86400) sub (by omega)).mp _).1
    simpa only [show day * 86400 + (t - day * 86400) = t by omega] using accept

/-- Fixed periods through DAILY never cross a midnight internally. -/
theorem one_day (r : Selectors) (seed step : Int) (i : Nat)
    (sub : 0 < width r.freq ∧ width r.freq ≤ 86400)
    (hs : 0 ≤ seed) (pos : 0 < step) :
    let b := bounds r seed step i
    0 ≤ b.1 ∧ b.2 = b.1 + width r.freq ∧
      b.1 % 86400 + width r.freq ≤ 86400 := by
  have progress := Int.mul_nonneg (Int.le_of_lt pos) (Int.natCast_nonneg i)
  unfold bounds
  cases Civil.civil (seed / 86400) with
  | mk y md =>
    obtain ⟨m,d⟩ := md
    cases e : r.freq <;> simp [e,width] at sub ⊢ <;> omega

/-- Reuse one positioned clock list for any period with the same
    time of day. Reject unsupported days before inspecting their dates. -/
noncomputable def clockPeriod (r : Selectors) (seed start : Int) (ps : List Int) :=
  let day := start / 86400
  let lo := start % 86400
  if start < 315537897600 then
    if dates r (seed / 86400) day then
      (select ps (Candidates.slots (clockOnly r) (seed % 86400) lo
        (lo + width r.freq))).map (day * 86400 + ·)
    else []
  else []

theorem clockPeriod_exact (r : Selectors) (seed step : Int) (i : Nat) (ps : List Int)
    (sub : 0 < width r.freq ∧ width r.freq ≤ 86400)
    (hs : 0 ≤ seed) (pos : 0 < step) :
    clockPeriod r seed (bounds r seed step i).1 ps =
      select ps (Candidates.period r seed step i) := by
  obtain ⟨lo,hi,span⟩ := one_day r seed step i sub hs pos
  let start := (bounds r seed step i).1
  unfold clockPeriod Candidates.period
  dsimp only
  split
  · have eq := relocate r seed (start / 86400) (start % 86400)
      (start % 86400 + width r.freq) ps sub (by unfold start; omega)
      ⟨by omega,span⟩
    dsimp only at eq
    rw [show start / 86400 * 86400 + start % 86400 = start by omega,
        show start / 86400 * 86400 + (start % 86400 + width r.freq) =
          (bounds r seed step i).2 by unfold start; omega] at eq
    exact eq.symm
  · symm
    apply List.eq_nil_iff_forall_not_mem.mpr
    intro t h
    obtain ⟨j,hj,_⟩ := (selected _ _ _).mp h
    have := (membership _ _ _ _ _).mp (List.mem_of_getElem? hj)
    omega

/-- Retain a period visit even when a date filter removes every slot.
    This preserves the work charge and the guard used for early exit. -/
noncomputable def clockVisits (s : Selectors) (base : Rule) (step : Int) (is : List Nat) :=
  is.flatMap fun i =>
    let start := (bounds s base.seed step i).1
    Debit.period start (clockPeriod s base.seed start base.positions)

theorem clockVisits_exact (s : Selectors) (base : Rule) (step : Int) (is : List Nat)
    (sub : 0 < width s.freq ∧ width s.freq ≤ 86400)
    (hs : 0 ≤ base.seed) (pos : 0 < step) :
    clockVisits s base step is = visits s base step is := by
  have clipped (i : Nat) : max 0 (bounds s base.seed step i).1 = (bounds s base.seed step i).1 := by
    have := (one_day s base.seed step i sub hs pos).1
    omega
  simp only [clockVisits,visits,clipped,clockPeriod_exact s base.seed step _ base.positions sub hs pos]

/-- Equality before resolution preserves the entire budgeted outcome,
    including failures, even when the index list starts after a seek. -/
theorem clock_loop (s : Selectors) (base : Rule) (step : Int) (is : List Nat)
    (sub : 0 < width s.freq ∧ width s.freq ≤ 86400)
    (hs : 0 ≤ base.seed) (pos : 0 < step)
    (c : Context) (quota w : Nat) (init : List Int) :
    loop c (clockVisits s base step is) quota init w =
      loop c (visits s base step is) quota init w := by
  rw [clockVisits_exact s base step is sub hs pos]

theorem clock_query (s : Selectors) (base : Rule) (stride : Int) (pos : 0 < stride)
    (sub : 0 < width s.freq ∧ width s.freq ≤ 86400) (hs : 0 ≤ base.seed)
    (periods w : Nat) (c : Context) (seed : c.seed = base.seed)
    (excluded : c.excluded = base.exclusions) (civil : c.civilStop = 315537897600)
    (obs : ∀ x ∈ Horizon.nominal (expand s base stride periods), c.seed ≤ x → x < c.civilStop → ∀ upper,
      observes c upper x (image base x))
    (bound : ∀ l ∈ Horizon.nominal (expand s base stride periods),
      ∀ t ∈ base.resolve l, l-c.maxOffset ≤ t) :
    let r := expand s base stride periods
    let ss := clockVisits s base stride (List.range periods)
    let keep := Query.window c.lo c.stop
    let init := extras c c.stop r.additions
    preload c ss (machineQuota r) init [] w =
      if w < init.length + (trace c ss (machineQuota r) init).length then .budget
      else .done (((evaluate r).filter keep).take c.cap) := by
  intro r ss keep init
  rw [preload_cost,List.nil_append]
  split
  · rw [ite_eq_left (by omega)]
  have eq := expanded s base stride pos periods (w-init.length) c seed excluded civil obs bound
  have initial : init = (materialize [] (r.additions.filter keep) r.exclusions).take c.cap := by
    unfold init
    rw [extras_exact,excluded]
    rfl
  rw [show loop c ss (machineQuota r) init (w-init.length) =
    (if w-init.length < (trace c ss (machineQuota r) init).length then .budget
      else .done (((evaluate r).filter keep).take c.cap)) from by
        generalize w - init.length = u at eq ⊢
        rw [initial]
        unfold ss
        rw [clockVisits_exact s base stride _ sub hs pos]
        exact eq]
  repeat' first | rfl | omega | split

/-- Unit SECONDLY seek starts exactly at the lower bound, and every
    subsequent visit is guarded by a strictly later label. -/
theorem secondly_suffix (base : Rule) (wk x : Int) (positions : base.positions = [])
    (lo : 0 ≤ base.seed) (after : base.seed ≤ x) (high : x < 315537897600) :
    let s := simple .secondly wk
    let k := Seek.index s base.seed 1 x
    let n := horizon base.seed 1
    ∃ tail, Seek.suffix s base 1 k n = ⟨x,some x⟩ :: tail ∧
      ∀ v ∈ tail, x < v.guardTick := by
  intro s k n
  have hit : base.seed + k = x := by
    simp [k,Seek.index,s,simple]
    omega
  have liveK : k < n := (live _ _ (by decide : (0 : Int) < 1) _).mpr (by simp [tick,hit,high])
  let rest := List.range' (k+1) (n-k-1)
  have indices : (List.range n).drop k = k :: rest := by
    rw [List.range_eq_range',List.drop_range']
    simp only [Nat.mul_one,Nat.zero_add]
    rw [show n-k = (n-k-1)+1 by omega,List.range'_succ]
  have starts (i : Nat) : max 0 (bounds s base.seed 1 i).1 = base.seed + i := by
    unfold bounds
    cases Civil.civil (base.seed/86400) with
    | mk y date =>
      obtain ⟨m,d⟩ := date
      simp [s,simple]
      omega
  unfold Seek.suffix
  have eq := slot_visits .secondly wk 1 base (by decide) (by decide) positions lo ((List.range n).drop k)
    (fun _ h => List.mem_range.mp (List.mem_of_mem_drop h))
  change visits s base 1 _ = _ at eq
  rw [eq,indices]
  simp only [slots,List.map_cons,width,tick,Int.mul_one]
  simp only [show simple .secondly wk = s from rfl,starts,hit]
  refine ⟨_,rfl,?_⟩
  · intro v hv
    obtain ⟨i,hi,rfl⟩ := List.mem_map.mp hv
    obtain ⟨j,_,rfl⟩ := List.mem_range'.mp hi
    simp only
    omega

open ZoneTable

/-- Compile the explicit local addition, compute the offset extrema and
    derive the post-seek input of the floating SECONDLY oracle. -/
theorem floating_query (fold included : Bool) (mode w : Nat) (seed t delta x : Int)
    (valid : mode ≤ 4) (start : delta ≤ seed) (prior : seed < t)
    (inside : t ≤ x) (before : x < t+delta) (small : delta < 86400)
    (high : t+delta+delta < 315537897600) :
    let p := civilMode mode
    let a := if fold then delta else 0
    let b := if fold then 0 else delta
    let cs : List Change := [⟨t,b⟩]
    let images := policyImages p.1 p.2 a cs
    let last := if included then x else x-1
    let base : Rule := ⟨seed,[],[],.civil last,images,images (t+delta+b),[]⟩
    let s := simple .secondly 0
    let idx := fun l => if t ≤ l-86400 then 1 else 0
    let c := { policyContext p.1 p.2 base a cs idx x 315537897600 1 with
      civilStop := last+1
      observe := fun hi l => civilCheck (indexedObserve p.1 p.2 x hi l a cs (idx l)) }
    let k := Seek.index s seed 1 (x + (extrema a a cs).1)
    let ss := Seek.suffix s base 1 k (horizon seed 1)
    accepted true a cs ∧ (∀ l, partition cs l (idx l)) ∧
      0 ≤ seed-a ∧ seed-a < 315537897600 ∧
      localScan p.1 p.2 seed a cs = .ok [seed-a] ∧
      localScan p.1 p.2 (t+delta+b) a cs = .ok [t+delta] ∧
      preload c ss (machineQuota base) (extras c c.stop base.additions) [] w =
        civilOracle fold included mode w t delta x := by
  intro p a b cs images last base s idx c k ss
  have pos : 0 < delta := by omega
  have old : 0 ≤ a ∧ a ≤ delta := by unfold a; split <;> omega
  have new : 0 ≤ b ∧ b ≤ delta := by unfold b; split <;> omega
  have ext : extrema a a cs = (0,delta) := by
    cases fold <;> simp [a,b,cs,extrema] <;> omega
  have begin : localScan p.1 p.2 seed a cs = .ok [seed-a] := by
    simp [cs,localScan,Resolution.resolve,show ¬ t + max a b ≤ seed by omega,
      show seed-a < t by omega,show seed-b < t by omega]
  have add : localScan p.1 p.2 (t+delta+b) a cs = .ok [t+delta] := by
    simp [cs,localScan,show t + max a b ≤ t+delta+b by omega]
  have part (l : Int) : partition cs l (idx l) := by
    constructor
    · simp [cs,idx]; split <;> omega
    intro j d h
    cases j with
    | zero => simp [cs] at h; subst d; simp [idx]; split <;> omega
    | succ j => simp [cs] at h
  refine ⟨by simp [accepted,cs,separated,extrema]; omega,part,by omega,by omega,begin,add,?_⟩
  have initial : extras c c.stop base.additions = [t+delta] := by
    have single : base.additions = [t+delta] := by
      change policyImages p.1 p.2 a cs _ = _
      rw [policyImages,add]
    rw [single]
    change ((materialize [] [t+delta] []).filter (Query.window x 315537897600)).take 1 = _
    rw [show materialize [] [t+delta] [] = [t+delta] by simp [materialize,distinct]]
    simp [Query.window,show x ≤ t+delta by omega,show t+delta < 315537897600 by omega]
  have bound : last+1 = if included then x+1 else x := by unfold last; split <;> omega
  have key : k = Seek.index s seed 1 x := by simp [k,ext]
  have low : 0 ≤ base.seed := by change 0 ≤ seed; omega
  have after : base.seed ≤ x := by change seed ≤ x; omega
  obtain ⟨tail,head,later⟩ := secondly_suffix base 0 x rfl low after (by omega)
  have stream : ss = ⟨x,some x⟩ :: tail := by unfold ss; rw [key]; exact head
  rw [initial,stream]
  have known := civil_oracle fold included mode w seed t delta x tail later valid start prior
    inside before (by omega)
  have obs (hi : Int) : indexedObserve p.1 p.2 x hi x a cs (idx x) =
      Relevance.observe p.1 p.2 x hi t a b x := by
    rw [indexed_table _ _ _ _ _ _ _ _ (part x)]
    simp [table,cs,show ¬ t ≤ x-86400 by omega]
  dsimp only at known
  change preload c _ 9223372036854775807 _ _ _ = _
  rw [← known]
  unfold c policyContext literalContext
  rw [bound,ext]
  cases w with
  | zero => rfl
  | succ w =>
    have stop (d : Context) (n u : Nat) (kept : List Int)
        (h : d.civilStop = if included then x+1 else x) :
        loop d tail n kept u = .done kept := by
      apply civil_tail
      intro v hv
      have := later v hv
      rw [h]; split <;> omega
    simp only [preload,List.nil_append,loop,obs,stop,active,cutoff]
    all_goals rfl

/-- Connect the finite decision table to full expansion and first-error
    search for the same one-transition schedule and strict successor. -/
theorem floating_denotation (fold included : Bool) (mode w : Nat) (seed t delta x : Int)
    (valid : mode ≤ 4) (start : delta ≤ seed) (prior : seed < t)
    (inside : t ≤ x) (before : x < t+delta) (small : delta < 86400)
    (high : t+delta+delta < 315537897600) :
    let p := civilMode mode
    let a := if fold then delta else 0
    let b := if fold then 0 else delta
    let cs : List Change := [⟨t,b⟩]
    let images := policyImages p.1 p.2 a cs
    let last := if included then x else x-1
    let base : Rule := ⟨seed,[],[],.civil last,images,images (t+delta+b),[]⟩
    let s := simple .secondly 0
    let idx := fun l => if t ≤ l-86400 then 1 else 0
    let c := { policyContext p.1 p.2 base a cs idx x 315537897600 1 with
      civilStop := last+1
      observe := fun hi l => civilCheck (indexedObserve p.1 p.2 x hi l a cs (idx l)) }
    let k := Seek.index s seed 1 (x + (extrema a a cs).1)
    let ss := Seek.suffix s base 1 k (horizon seed 1)
    let r := expand s base 1 (horizon seed 1)
    let init := extras c 315537897600 r.additions
    let fault := FirstError.search c (r.additions.filter (Query.window x 315537897600))
      ss (machineQuota r) [] 0
    civilOracle fold included mode w t delta x =
      if w < init.length + (trace c ss (machineQuota r) init).length then .budget
      else match fault with
        | some (_,e) => .failure e
        | none => .done (((evaluate r).filter (Query.window x 315537897600)).take 1) := by
  intro p a b cs images last base s idx c k ss r init fault
  obtain ⟨built,part,_,_,_,_,eq⟩ :=
    floating_query fold included mode w seed t delta x valid start prior inside before small high
  have low : 0 ≤ base.seed := by change 0 ≤ seed; omega
  have upper : base.seed < 315537897600 := by change seed < 315537897600; omega
  rw [← eq]
  exact Seek.civil_policy s base 1 last (horizon seed 1) w low upper (by decide) rfl
    p.1 p.2 a cs idx built part rfl x 315537897600 1 (by decide)

end Occura.Ranked
