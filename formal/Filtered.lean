import Ranked

namespace Occura.Filtered
open Candidates Denotation Debit BudgetQuery Work

def selectors : Selectors := { Ranked.simple .secondly 0 with seconds := [0,2] }

def rule (count : Nat) (exclude add : Bool) : Rule :=
  ⟨0,[],[],.count count,fun x => [x],if add then [3] else [],if exclude then [2] else []⟩

def context (r : Rule) : Context :=
  ⟨0,315537897600,0,1,315537897600,1,r.exclusions,
    fun upper x => .ok (true, if x < upper then [x] else [])⟩

def oracle (count : Nat) (exclude add : Bool) (w : Nat) : Outcome :=
  if w < (if add then 1 else 0) + (if count = 1 then 1 else 3) then .budget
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

theorem exact_work (count n w : Nat) (exclude add : Bool) (more : 3 ≤ n)
    (quota : count = 1 ∨ count = 2) :
    let r := rule count exclude add
    let c := context r
    let ss := visits selectors r 1 (List.range n)
    preload c ss count (extras c c.stop r.additions) [] w =
      oracle count exclude add w := by
  intro r c ss
  obtain ⟨tail,eq⟩ := stream_prefix count n exclude add more
  have exhausted (d : Context) (kept : List Int) (work : Nat) : loop d tail 0 kept work = .done kept := by
    cases tail <;> simp [loop]
  have init : extras c c.stop r.additions = if add then [3] else [] := by
    cases add <;> cases exclude <;> simp [extras,c,context,r,rule,materialize,distinct,Query.window]
  unfold ss
  rw [eq,init]
  have keep : Collector.insert 1 [] [3] 2 = [2] := civil_insert 2 3 (by decide)
  rcases quota with rfl | rfl <;> cases add <;> cases exclude <;>
    match w with
    | 0 | 1 | 2 | 3 | _+4 =>
      simp [exhausted,keep,show min (315537897600:Int) 3 = 3 by decide,
        oracle,preload,loop,active,cutoff,context,r,c,rule,insertBatch,Query.window] <;>
        simp [Collector.insert,materialize,distinct] <;> split <;> first | rfl | omega

/-- For any expansion covering the first three periods, the finite
    decision table returns the first eligible instant or the exact error. -/
theorem denotation (count n w : Nat) (exclude add : Bool) (more : 3 ≤ n)
    (quota : count = 1 ∨ count = 2) :
    let base := rule count exclude add
    let c := context base
    let r := expand selectors base 1 n
    let ss := visits selectors base 1 (List.range n)
    let init := extras c c.stop base.additions
    oracle count exclude add w =
      if w < init.length + (trace c ss count init).length then .budget
      else .done (((evaluate r).filter (Query.window 1 315537897600)).take 1) := by
  intro base c r ss init
  have result : preload c ss count init [] w = oracle count exclude add w :=
    exact_work count n w exclude add more quota
  rw [← result]
  split
  · exact (full_threshold _ _ _ _ _).mpr (by assumption)
  rename_i enough
  have paid := (not_congr (full_threshold c ss count init w)).mpr enough
  rw [preload_cost,List.nil_append] at paid ⊢
  split at paid
  · contradiction
  rename_i funded
  rw [ite_eq_right funded]
  have obs (x : Int) (_ : x ∈ Horizon.nominal r) (after : c.seed ≤ x)
      (_ : x < c.civilStop) (upper : Int) : observes c upper x (image base x) := by
    change 0 ≤ x at after
    have one : image base x = [x] := by simp [base,rule,image,Int.not_lt.mpr after]
    rw [one,observes]
    by_cases h : x < upper
    · exact ⟨[x],by simp [context,c,h],.inl rfl⟩
    exact ⟨[],by simp [context,c,h],.inr ⟨rfl,by simp; omega⟩⟩
  have full := expanded selectors base 1 (by decide) n (w-init.length) c rfl rfl rfl obs
    (by simp [base,c,context,rule])
  generalize w-init.length = remaining at full paid ⊢
  have initial : init =
      (materialize [] (r.additions.filter (Query.window c.lo c.stop)) r.exclusions).take c.cap :=
    extras_exact _ _ _
  rw [initial] at paid ⊢
  dsimp only at full
  split at full
  · exact False.elim (paid full)
  exact full

end Occura.Filtered
