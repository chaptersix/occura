import BudgetQuery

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

end Occura.Ranked
