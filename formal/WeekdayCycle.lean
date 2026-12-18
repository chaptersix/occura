import Filtered

namespace Occura.WeekdayCycle
open Debit Denotation

/-- Daily intervals return to the same weekday after seven periods,
    including intervals divisible by seven. -/
theorem repeat_day (seed step i : Int) :
    (seed + (i+7)*step) % 7 = (seed + i*step) % 7 := by
  rw [Int.add_mul]
  omega

def cycles (seek count hits : Nat) := min (seek / 7) ((count-1) / hits)

theorem limits (seek count hits : Nat) (positive : 0 < count) (live : 0 < hits) :
    let n := cycles seek count hits
    n * 7 ≤ seek ∧ n * hits < count ∧
      (seek < n * 7 + 7 ∨ count ≤ n * hits + hits) := by
  intro n
  have a : n ≤ seek / 7 := Nat.min_le_left _ _
  have b : n ≤ (count-1) / hits := Nat.min_le_right _ _
  have paid := (Nat.le_div_iff_mul_le live).mp b
  have tight : n = seek / 7 ∨ n = (count-1) / hits := by unfold n cycles; omega
  refine ⟨by omega,by omega,?_⟩
  rcases tight with h|h
  · left; omega
  right
  have := (Nat.div_lt_iff_lt_mul live).mp (show (count-1)/hits < n+1 by omega)
  rw [Nat.add_mul,Nat.one_mul] at this
  omega

def hits (ss : List Slot) := (ss.filter fun s => s.candidate.isSome).length

/-- Before the lower bound, each visited period costs one. Each selected
    label consumes one COUNT slot, including excluded labels. -/
theorem skip (base : Rule) (lo hi : Int) (cap : Nat) (kept : List Int)
    (domain : lo ≤ 315537897600) (upper : lo ≤ cutoff (Filtered.utc base lo hi cap) kept)
    (past rest : List Slot) (prior : ∀ s ∈ past, s.guardTick < lo ∧
      ∀ t ∈ s.candidate, base.seed ≤ t ∧ t < lo)
    (count work : Nat) (left : hits past < count) :
    let c := Filtered.utc base lo hi cap
    loop c (past ++ rest) count kept work =
      if work < past.length then .budget else loop c rest (count-hits past) kept (work-past.length) := by
  induction past generalizing count work with
  | nil => simp [hits]
  | cons s ss ih =>
    have h := prior s (by simp)
    have tail := fun x hx => prior x (List.mem_cons_of_mem s hx)
    have pos : count ≠ 0 := by omega
    let c := Filtered.utc base lo hi cap
    have activeAt (x : Int) (early : x < lo) : active c (cutoff c kept) x = true := by
      change lo ≤ cutoff c kept at upper
      simp [active,show c.maxOffset = 0 from rfl,show c.civilStop = 315537897600 from rfl]
      omega
    intro ctx
    rw [List.cons_append,loop.eq_def]
    have guard := activeAt s.guardTick h.1
    change active ctx (cutoff ctx kept) s.guardTick = true at guard
    simp only [pos,guard,Bool.not_true,Bool.false_eq_true,or_self,↓reduceIte,List.length_cons]
    cases work with
    | zero => simp
    | succ w =>
      cases eq : s.candidate with
      | none =>
        simp [hits,eq] at left ⊢
        exact ih tail count w left
      | some t =>
        obtain ⟨seed,early⟩ := h.2 t eq
        have live := activeAt t early
        have before : t < cutoff c kept := by change lo ≤ cutoff c kept at upper; omega
        have obs : c.observe (cutoff c kept) t = .ok (true,[t]) := by
          simp [c,Filtered.utc] at before ⊢
          exact before
        have notSeen : Query.window c.lo c.stop t = false := by
          simp [Query.window,c,Filtered.utc,Int.not_le.mpr early]
        simp [hits,eq] at left
        simp [ctx,← show c = Filtered.utc base lo hi cap from rfl,live,obs,
          show ¬ t < c.seed from Int.not_lt.mpr seed,notSeen,insertBatch,hits,eq]
        have eqn := ih tail (count-1) w (by unfold hits; omega)
        rw [show count - 1 - hits ss = count - (hits ss + 1) by omega] at eqn
        exact eqn

theorem blocks (chunks : List (List Slot)) (per : Nat)
    (regular : ∀ xs ∈ chunks, xs.length = 7 ∧ hits xs = per) :
    chunks.flatten.length = chunks.length * 7 ∧ hits chunks.flatten = chunks.length * per := by
  induction chunks with
  | nil => simp [hits]
  | cons xs xss ih =>
    obtain ⟨size,n⟩ := regular xs (by simp)
    obtain ⟨length,total⟩ := ih (fun ys h => regular ys (by simp [h]))
    simp only [List.flatten_cons,List.length_append,size,length,List.length_cons,
      Nat.succ_mul,hits,List.filter_append] at *
    omega

end Occura.WeekdayCycle
