import Ranked

namespace Occura.Filtered
open Candidates Denotation Debit BudgetQuery Work

def selectors : Selectors := { Ranked.simple .secondly 0 with seconds := [0,2] }

def rule (count : Nat) (exclude add : Bool) : Rule :=
  ⟨0,[],[],.count count,fun x => [x],if add then [3] else [],if exclude then [2] else []⟩

/-- Counted UTC traversal from the first period. The observer preserves
    quota for every pre-window hit, including an excluded one. -/
def utc (base : Rule) (lo hi : Int) (cap : Nat) : Context :=
  ⟨base.seed,315537897600,0,lo,hi,cap,base.exclusions,
    fun upper x => .ok (true, if x < upper then [x] else [])⟩

theorem utc_counted (s : Selectors) (base : Rule) (stride : Int) (pos : 0 < stride)
    (count n w cap : Nat) (lo hi : Int) (quota : base.bound = .count count)
    (identity : ∀ x, base.resolve x = [x]) :
    let c := utc base lo hi cap
    let r := expand s base stride n
    let ss := visits s base stride (List.range n)
    let init := extras c hi base.additions
    preload c ss count init [] w =
      if w < init.length + (trace c ss count init).length then .budget
      else .done (Query.collect r (Query.window lo hi) cap) := by
  intro c r ss init
  rw [Query.bounded,preload_cost,List.nil_append]
  split
  · rw [ite_eq_left (by omega)]
  have obs (x : Int) (_ : x ∈ Horizon.nominal r) (after : c.seed ≤ x)
      (_ : x < c.civilStop) (upper : Int) : observes c upper x (image base x) := by
    change base.seed ≤ x at after
    rw [image,ite_eq_right (Int.not_lt.mpr after),quota,identity,observes]
    by_cases h : x < upper
    · exact ⟨[x],by simp [utc,c,h],.inl rfl⟩
    exact ⟨[],by simp [utc,c,h],.inr ⟨rfl,by simp; omega⟩⟩
  have full := expanded s base stride pos n (w-init.length) c rfl rfl rfl obs
    (by simp [identity,c,utc])
  have q : machineQuota r = count := by simp [machineQuota,r,expand,quota]
  have initial : init =
      (materialize [] (r.additions.filter (Query.window c.lo c.stop)) r.exclusions).take c.cap :=
    extras_exact _ _ _
  rw [show loop c ss count init (w-init.length) =
      (if w-init.length < (trace c ss count init).length then .budget
       else .done (((evaluate r).filter (Query.window lo hi)).take cap)) from by
        generalize w-init.length = remaining at full ⊢
        rw [initial,← q]
        exact full]
  repeat' first | rfl | omega | split

theorem utc_point (s : Selectors) (base : Rule) (stride : Int) (pos : 0 < stride)
    (count n w : Nat) (t : Int) (quota : base.bound = .count count)
    (identity : ∀ x, base.resolve x = [x]) :
    let c := utc base t (t+1) 1
    let r := expand s base stride n
    let ss := visits s base stride (List.range n)
    let init := extras c (t+1) base.additions
    let answer := preload c ss count init [] w
    (answer = .budget ↔ w < init.length + (trace c ss count init).length) ∧
      (∀ hits, answer = .done hits → (hits ≠ [] ↔ denotes r t)) := by
  intro c r ss init answer
  refine ⟨full_threshold _ _ _ _ _,?_⟩
  unfold answer
  rw [utc_counted s base stride pos count n w 1 t (t+1) quota identity]
  split
  · simp
  intro hits eq
  cases eq
  exact Query.matches_tick r t

/-- A successful capped traversal includes one lookahead. The cursor
    cuts the denotation exactly where a subsequent traversal starts. -/
theorem utc_page (s : Selectors) (base : Rule) (stride : Int) (pos : 0 < stride)
    (count n w size : Nat) (lo hi : Int) (quota : base.bound = .count count)
    (identity : ∀ x, base.resolve x = [x]) :
    let c := utc base lo hi (size+1)
    let r := expand s base stride n
    let ss := visits s base stride (List.range n)
    let init := extras c hi base.additions
    let answer := preload c ss count init [] w
    let xs := (evaluate r).filter (Query.window lo hi)
    (answer = .budget ↔ w < init.length + (trace c ss count init).length) ∧
      (∀ hits, answer = .done hits →
        Page.page size hits = Page.page size xs ∧
        ∀ cursor, (Page.page size hits).2 = some cursor →
          (evaluate r).filter (Query.window (cursor+1) hi) = xs.drop size ∧
          xs.drop size ≠ []) := by
  intro c r ss init answer xs
  refine ⟨full_threshold _ _ _ _ _,?_⟩
  unfold answer
  rw [utc_counted s base stride pos count n w (size+1) lo hi quota identity]
  split
  · simp
  intro hits eq
  cases eq
  exact ⟨Query.page r lo hi size,fun cursor => Query.resume r lo hi cursor size⟩

def context (point : Bool) (r : Rule) : Context :=
  utc r (if point then 2 else 1) (if point then 3 else 315537897600) 1

def oracle (minuteMode : Bool) (count : Nat) (exclude add : Bool) (w : Nat) : Outcome :=
  if w < (if add then 1 else 0) + (if count = 1 then 1 else if minuteMode then 2 else 3) then .budget
  else if count = 2 ∧ exclude = false then .done [2]
  else if add then .done [3]
  else .done []

/-- Occura checks the anchor against the first selected period before
    applying explicit inclusions or exclusions. The filtered fixture uses
    second zero as its valid seed and second one as its negative case. -/
theorem synchronized (seed : Int) (low : 0 ≤ seed) (high : seed < 60) :
    seed ∈ select [] (Candidates.period selectors seed 1 0) ↔ seed = 0 ∨ seed = 2 := by
  have b : bounds selectors seed 1 0 = (seed,seed+1) := by
    unfold bounds
    cases Civil.civil (seed / 86400) with
    | mk y date =>
      obtain ⟨m,d⟩ := date
      simp [selectors,Ranked.simple]
  have accept : accepts selectors seed seed ↔ seed = 0 ∨ seed = 2 := by
    unfold accepts dates
    cases Civil.civil (seed / 86400) with
    | mk y date =>
      obtain ⟨m,d⟩ := date
      simp [selectors,Ranked.simple,field,signed,byDay,inheritDay]
      omega
  rw [Candidates.period,b]
  have size : seed+1-seed = 1 := by omega
  have yes : seed < 315537897600 := by omega
  by_cases h : seed = 0 ∨ seed = 2
  · have hit : Candidates.slots selectors seed seed (seed+1) = [seed] := by
      simp [Candidates.slots,size]
      simp [low,yes,accept.mpr h]
    rw [hit]
    exact iff_of_true (by change seed ∈ [seed]; simp) h
  · have miss : Candidates.slots selectors seed seed (seed+1) = [] := by
      simp [Candidates.slots,size]
      simp [mt accept.mp h]
    rw [miss]
    exact iff_of_false (by change seed ∉ ([] : List Int); simp) h

theorem first_periods (i : Nat) (small : i < 3) :
    Candidates.period selectors 0 1 i = if i = 1 then [] else [(i:Int)] := by
  have b : bounds selectors 0 1 i = ((i:Int),(i:Int)+1) := by
    unfold bounds
    cases Civil.civil (0 / 86400) with
    | mk y date =>
      obtain ⟨m,d⟩ := date
      simp [selectors,Ranked.simple]
  have accepted : accepts selectors 0 i ↔ i ≠ 1 := by
    unfold accepts dates
    rw [show (i:Int) / 86400 = 0 / 86400 by omega]
    cases Civil.civil (0 / 86400) with
    | mk y date =>
      obtain ⟨m,d⟩ := date
      simp [selectors,Ranked.simple,field,signed,byDay,inheritDay]
      omega
  rw [Candidates.period,b]
  simp [Candidates.slots,show (i:Int)+1-i = 1 by omega]
  split <;> simp_all <;> omega

theorem stream_prefix (count n : Nat) (exclude add : Bool) (more : 3 ≤ n) :
    ∃ tail, visits selectors (rule count exclude add) 1 (List.range n) =
      ⟨0,some 0⟩ :: ⟨1,none⟩ :: ⟨2,some 2⟩ :: tail := by
  have splitAt := List.take_append_drop 3 (List.range n)
  rw [List.take_range,Nat.min_eq_left more] at splitAt
  rw [← splitAt,visits,List.flatMap_append]
  refine ⟨visits selectors (rule count exclude add) 1 ((List.range n).drop 3),?_⟩
  simp only [show List.range 3 = [0,1,2] from rfl,List.flatMap_cons,List.flatMap_nil,
    rule,first_periods 0 (by decide),first_periods 1 (by decide),first_periods 2 (by decide)]
  rfl

def minute : Selectors := { selectors with freq := .minutely }

def choice (minuteMode : Bool) := if minuteMode then minute else selectors

theorem first_minute (seed : Int) (low : 0 ≤ seed) (high : seed < 60) : Candidates.period minute seed 1 0 = [0,2] := by
  have b : bounds minute seed 1 0 = (0,60) := by
    unfold bounds
    cases Civil.civil (seed / 86400) with
    | mk y date =>
      obtain ⟨m,d⟩ := date
      simp [minute,selectors,Ranked.simple,show seed / 60 = 0 by omega]
  rw [Candidates.period,b]
  change Candidates.slots minute seed 0 60 = [0,2]
  have a := Candidates.strict minute seed 0 60
  have b' : ([0,2]: List Int).Pairwise (· < ·) := by simp
  apply List.Perm.eq_of_pairwise (fun _ _ _ _ _ _ => by omega) a b'
  apply (List.perm_ext_iff_of_nodup (a.imp (fun l => Int.ne_of_lt l))
    (b'.imp (fun l => Int.ne_of_lt l))).mpr
  intro x
  rw [membership]
  by_cases range : 0 ≤ x ∧ x < 60
  · unfold accepts dates
    rw [show x / 86400 = seed / 86400 by omega]
    cases Civil.civil (seed / 86400) with
    | mk y date =>
      obtain ⟨m,d⟩ := date
      simp [minute,selectors,Ranked.simple,field,signed,byDay,inheritDay]
      omega
  · simp
    omega

theorem minute_synchronized (seed : Int) (low : 0 ≤ seed) (high : seed < 60) :
    seed ∈ select [] (Candidates.period minute seed 1 0) ↔ seed = 0 ∨ seed = 2 := by
  rw [first_minute seed low high]
  change seed ∈ [0,2] ↔ _
  simp

theorem minute_prefix (count n : Nat) (exclude add : Bool) (more : 1 ≤ n) :
    ∃ tail, visits minute (rule count exclude add) 1 (List.range n) =
      ⟨0,some 0⟩ :: ⟨2,some 2⟩ :: tail := by
  have splitAt := List.take_append_drop 1 (List.range n)
  rw [List.take_range,Nat.min_eq_left more] at splitAt
  rw [← splitAt,visits,List.flatMap_append]
  refine ⟨visits minute (rule count exclude add) 1 ((List.range n).drop 1),?_⟩
  simp only [show List.range 1 = [0] from rfl,List.flatMap_cons,List.flatMap_nil,rule,first_minute 0 (by decide) (by decide)]
  rfl

theorem work_difference (exclude add : Bool) (w : Nat) :
    oracle true 2 exclude add w = oracle false 2 exclude add (w+1) := by
  cases add <;> simp [oracle] <;> grind

theorem common_prefix (minuteMode : Bool) (count n : Nat) (exclude add : Bool)
    (more : (if minuteMode then 1 else 3) ≤ n) :
    ∃ tail, visits (choice minuteMode) (rule count exclude add) 1 (List.range n) =
      ⟨0,some 0⟩ :: ((if minuteMode then [] else [⟨1,none⟩]) ++ (⟨2,some 2⟩ :: tail)) := by
  cases minuteMode
  · exact stream_prefix count n exclude add more
  · exact minute_prefix count n exclude add more

theorem exact_work (minuteMode point : Bool) (count n w : Nat) (exclude add : Bool) (more : (if minuteMode then 1 else 3) ≤ n)
    (quota : count = 1 ∨ count = 2) :
    let r := rule count exclude add
    let c := context point r
    let ss := visits (choice minuteMode) r 1 (List.range n)
    preload c ss count (extras c c.stop r.additions) [] w =
      oracle minuteMode count exclude (add && !point) w := by
  intro r c ss
  obtain ⟨tail,eq⟩ := common_prefix minuteMode count n exclude add more
  have exhausted (d : Context) (kept : List Int) (work : Nat) : loop d tail 0 kept work = .done kept := by
    cases tail <;> simp [loop]
  have init : extras c c.stop r.additions = if add && !point then [3] else [] := by
    cases point <;> cases add <;> cases exclude <;> simp [extras,c,context,utc,r,rule,materialize,distinct,Query.window]
  change ss = _ at eq
  rw [eq,init]
  have keep : Collector.insert 1 [] [3] 2 = [2] := civil_insert 2 3 (by decide)
  rcases quota with rfl | rfl <;> cases minuteMode <;> cases point <;> cases add <;> cases exclude <;>
    match w with
    | 0 | 1 | 2 | 3 | _+4 =>
      simp [exhausted,keep,show min (315537897600:Int) 3 = 3 by decide,
        oracle,preload,loop,active,cutoff,context,utc,r,c,rule,insertBatch,Query.window] <;>
        (try simp [Collector.insert,materialize,distinct]) <;> split <;> first | rfl | omega

/-- For any expansion covering the first two hits, the finite
    decision table returns the first eligible instant or the exact error. -/
theorem denotation (minuteMode point : Bool) (count n w : Nat) (exclude add : Bool) (more : (if minuteMode then 1 else 3) ≤ n)
    (quota : count = 1 ∨ count = 2) :
    let base := rule count exclude add
    let c := context point base
    let r := expand (choice minuteMode) base 1 n
    let ss := visits (choice minuteMode) base 1 (List.range n)
    let init := extras c c.stop base.additions
    oracle minuteMode count exclude (add && !point) w =
      if w < init.length + (trace c ss count init).length then .budget
      else .done (((evaluate r).filter (Query.window c.lo c.stop)).take 1) := by
  intro base c r ss init
  rw [← exact_work minuteMode point count n w exclude add more quota,← Query.bounded]
  exact utc_counted (choice minuteMode) base 1 (by decide) count n w 1 c.lo c.stop rfl (fun _ => rfl)

/-- The addition at second three lies exactly on the exclusive upper
    bound of the point query. It affects neither membership nor work. -/
theorem matches_second (minuteMode : Bool) (count n w : Nat) (exclude add : Bool)
    (more : (if minuteMode then 1 else 3) ≤ n) (quota : count = 1 ∨ count = 2) :
    let base := rule count exclude add
    let c := context true base
    let r := expand (choice minuteMode) base 1 n
    let ss := visits (choice minuteMode) base 1 (List.range n)
    let answer := oracle minuteMode count exclude false w
    (answer = .budget ↔ w < (trace c ss count []).length) ∧
      (∀ hits, answer = .done hits → (hits ≠ [] ↔ denotes r 2)) := by
  intro base c r ss answer
  have empty : extras c c.stop base.additions = [] := by
    cases add <;> cases exclude <;> simp [extras,c,context,utc,base,rule,materialize,distinct,Query.window]
  have result := utc_point (choice minuteMode) base 1 (by decide) count n w 2 rfl (fun _ => rfl)
  have work := exact_work minuteMode true count n w exclude add more quota
  simp only [Bool.not_true,Bool.and_false] at work
  change (preload c ss count (extras c c.stop base.additions) [] w = .budget ↔
    (extras c c.stop base.additions).length + (trace c ss count (extras c c.stop base.additions)).length > w) ∧
    (∀ hits, preload c ss count (extras c c.stop base.additions) [] w = .done hits →
      (hits ≠ [] ↔ denotes r 2)) at result
  rw [work,empty,List.length_nil,Nat.zero_add] at result
  exact result

/-- Recover the one-item page from the certified first-hit table. The
    sole possible lookahead after second two is the addition at three. -/
def lookahead (add : Bool) : Outcome → Outcome
  | .done [2] => .done (if add then [2,3] else [2])
  | other => other

def pageOracle (minuteMode past : Bool) (count : Nat) (exclude add : Bool) (w : Nat) :=
  lookahead add (oracle minuteMode count (exclude || past) add w)

/-- The Rust page check reads the first hit and independently checks the
    cursor. These observations determine the entire one-item page. -/
theorem page_fields (minuteMode past : Bool) (count w : Nat) (exclude add : Bool) :
    let first := oracle minuteMode count (exclude || past) add w
    let answer := pageOracle minuteMode past count exclude add w
    (answer = .budget ↔ first = .budget) ∧
      (∀ hits, first = .done hits → ∃ kept, answer = .done kept ∧
        Page.page 1 kept = (hits, if add ∧ hits = [2] then some 2 else none)) := by
  intro first answer
  cases add <;> unfold answer pageOracle first oracle <;>
    repeat' first | split | simp [lookahead,Page.page]

theorem page_work (minuteMode past : Bool) (count n w : Nat) (exclude add : Bool)
    (more : (if minuteMode then 1 else 3) ≤ n) (quota : count = 1 ∨ count = 2) :
    let r := rule count exclude add
    let c := utc r (if past then 3 else 1) 4 2
    let ss := visits (choice minuteMode) r 1 (List.range n)
    preload c ss count (extras c c.stop r.additions) [] w =
      pageOracle minuteMode past count exclude add w := by
  intro r c ss
  obtain ⟨tail,eq⟩ := common_prefix minuteMode count n exclude add more
  have exhausted (d : Context) (kept : List Int) (work : Nat) : loop d tail 0 kept work = .done kept := by
    cases tail <;> simp [loop]
  have init : extras c c.stop r.additions = if add then [3] else [] := by
    cases past <;> cases add <;> cases exclude <;> simp [extras,c,utc,r,rule,materialize,distinct,Query.window]
  change ss = _ at eq
  rw [eq,init]
  have keep : Collector.insert 2 [] [3] 2 = [2,3] := by
    have a := materialize_strict [2] [3] []
    have b : ([2,3] : List Int).Pairwise (· < ·) := by simp
    have eq : materialize [2] [3] [] = [2,3] := by
      apply List.Perm.eq_of_pairwise (fun _ _ _ _ _ _ => by omega) a b
      apply (List.perm_ext_iff_of_nodup (a.imp (fun l => Int.ne_of_lt l))
        (b.imp (fun l => Int.ne_of_lt l))).mpr
      simp [materialize_exact]
    rw [Collector.insert,eq]
    rfl
  rcases quota with rfl | rfl <;> cases minuteMode <;> cases past <;> cases add <;> cases exclude <;>
    match w with
    | 0 | 1 | 2 | 3 | _+4 =>
      simp [exhausted,keep,pageOracle,lookahead,oracle,preload,loop,active,cutoff,utc,r,c,rule,
        insertBatch,Query.window] <;> (try simp [Collector.insert,materialize,distinct]) <;>
        first | rfl | (split <;> first | rfl | omega)

theorem filtered_page (minuteMode past : Bool) (count n w : Nat) (exclude add : Bool)
    (more : (if minuteMode then 1 else 3) ≤ n) (quota : count = 1 ∨ count = 2) :
    let base := rule count exclude add
    let lo : Int := if past then 3 else 1
    let c := utc base lo 4 2
    let r := expand (choice minuteMode) base 1 n
    let ss := visits (choice minuteMode) base 1 (List.range n)
    let init := extras c 4 base.additions
    let answer := pageOracle minuteMode past count exclude add w
    let xs := (evaluate r).filter (Query.window lo 4)
    (answer = .budget ↔ w < init.length + (trace c ss count init).length) ∧
      (∀ hits, answer = .done hits →
        Page.page 1 hits = Page.page 1 xs ∧
        ∀ cursor, (Page.page 1 hits).2 = some cursor →
          (evaluate r).filter (Query.window (cursor+1) 4) = xs.drop 1 ∧
          xs.drop 1 ≠ []) := by
  intro base lo c r ss init answer xs
  unfold answer
  rw [← page_work minuteMode past count n w exclude add more quota]
  exact utc_page (choice minuteMode) base 1 (by decide) count n w 1 lo 4 rfl (fun _ => rfl)

end Occura.Filtered
