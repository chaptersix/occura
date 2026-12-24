import Civil

/-! Shared guarantees behind cron search and cross-format sets.

* The Gregorian calendar repeats every 400 years: month lengths are
  equal, ordinals shift by 146,097 days and weekdays are preserved.
* A label predicate invariant under that shift matches somewhere at or
  after a cursor only if it matches within one cycle of the cursor. This
  justifies stopping a search without a year field after one cycle. The
  same holds for a search that goes back.
* Taking the greatest member below and the least member above undo each
  other at a member, and otherwise give the neighbours of the instant.
* The successor of a union minus an exclusion, computed by repeatedly
  taking the union's successor and skipping excluded instants, is exactly
  the least element of the difference, and reports none only when none
  exists. -/

namespace Occura.CronCycle
open Occura.Civil Occura.Series

theorem leapTest_period (y : Int) :
    Gregorian.leapTest (y + 400) = Gregorian.leapTest y := by
  cases h : Gregorian.leapTest y <;> cases k : Gregorian.leapTest (y + 400)
  · rfl
  · have := (Gregorian.leapTest_correct _).1 k
    rw [Gregorian.leap_period] at this
    rw [(Gregorian.leapTest_correct y).2 this] at h
    cases h
  · have := (Gregorian.leapTest_correct _).1 h
    rw [← Gregorian.leap_period] at this
    rw [(Gregorian.leapTest_correct _).2 this] at k
    cases k
  · rfl

theorem length_period (y : Int) (m : Nat) : length (y + 400) m = length y m := by
  unfold length
  rw [leapTest_period]

theorem before_period (y : Int) (m : Nat) : before (y + 400) m = before y m := by
  induction m with
  | zero => rfl
  | succ m ih => simp only [before, ih, length_period]

theorem ordinal_period (y : Int) (m d : Nat) :
    ordinal (y + 400) m d = ordinal y m d + 146097 := by
  unfold ordinal
  rw [cycle, before_period]
  omega

theorem valid_period (y : Int) (m d : Nat) : valid (y + 400) m d ↔ valid y m d := by
  unfold valid
  rw [length_period]

theorem weekday_period (d : Int) : weekday (d + 146097) = weekday d := by
  unfold weekday
  omega

/-- Seconds in one Gregorian cycle. -/
def cycleSeconds : Int := 146097 * 86400

theorem shift_iter (P : Int → Prop) (C : Int) (per : ∀ t, P (t + C) ↔ P t) :
    ∀ (k : Nat) (u : Int), P (u + C * k) ↔ P u := by
  intro k
  induction k with
  | zero => intro u; simp
  | succ k ih =>
    intro u
    have e : u + C * ((k + 1 : Nat) : Int) = (u + C * (k : Int)) + C := by
      rw [show ((k + 1 : Nat) : Int) = (k : Int) + 1 by omega, Int.mul_add, Int.mul_one,
        Int.add_assoc]
    rw [e, per, ih]

/-- A cycle-invariant predicate that holds at or after `start` holds within
    one cycle of `start`. -/
theorem horizon (P : Int → Prop) (C : Int) (pos : 0 < C)
    (per : ∀ t, P (t + C) ↔ P t) (start t : Int) (ht : start ≤ t) (pt : P t) :
    ∃ u, start ≤ u ∧ u < start + C ∧ P u := by
  have r0 := Int.emod_nonneg (t - start) (by omega : C ≠ 0)
  have r1 := Int.emod_lt_of_pos (t - start) pos
  have q0 : 0 ≤ (t - start) / C := Int.ediv_nonneg (by omega) (by omega)
  have split := Int.emod_add_mul_ediv (t - start) C
  refine ⟨start + (t - start) % C, by omega, by omega, ?_⟩
  have e : t = start + (t - start) % C + C * (((t - start) / C).toNat : Int) := by
    rw [Int.toNat_of_nonneg q0]
    generalize C * ((t - start) / C) = m at *
    omega
  rw [e, shift_iter P C per] at pt
  exact pt

/-- The mirror for a search that goes back. If such a predicate holds
    before `stop`, it holds within one cycle before it. -/
theorem horizon_back (P : Int → Prop) (C : Int) (pos : 0 < C)
    (per : ∀ t, P (t + C) ↔ P t) (stop t : Int) (ht : t < stop) (pt : P t) :
    ∃ u, stop - C ≤ u ∧ u < stop ∧ P u := by
  have r0 := Int.emod_nonneg (stop - 1 - t) (by omega : C ≠ 0)
  have r1 := Int.emod_lt_of_pos (stop - 1 - t) pos
  have q0 : 0 ≤ (stop - 1 - t) / C := Int.ediv_nonneg (by omega) (by omega)
  have split := Int.emod_add_mul_ediv (stop - 1 - t) C
  refine ⟨stop - 1 - (stop - 1 - t) % C, by omega, by omega, ?_⟩
  have e : stop - 1 - (stop - 1 - t) % C = t + C * (((stop - 1 - t) / C).toNat : Int) := by
    rw [Int.toNat_of_nonneg q0]
    generalize C * ((stop - 1 - t) / C) = m at *
    omega
  rw [e, shift_iter P C per]
  exact pt

/-- `t` is the least element of `S` strictly above `a`. -/
def least (S : Int → Prop) (a t : Int) : Prop :=
  S t ∧ a < t ∧ ∀ u, S u → a < u → t ≤ u

/-- `t` is the greatest element of `S` strictly below `a`. -/
def greatest (S : Int → Prop) (a t : Int) : Prop :=
  S t ∧ t < a ∧ ∀ u, S u → u < a → u ≤ t

/-- The successor of the predecessor of a member is that member. -/
theorem least_greatest (S : Int → Prop) (a p : Int) (h : greatest S a p) (sa : S a) :
    least S p a := by
  refine ⟨sa, h.2.1, fun u su pu => ?_⟩
  by_cases c : a ≤ u
  · exact c
  · have := h.2.2 u su (by omega)
    omega

/-- From any other instant it is the successor of that instant. -/
theorem least_greatest_gap (S : Int → Prop) (a p n : Int) (h : greatest S a p)
    (sa : ¬ S a) (hn : least S a n) : least S p n := by
  refine ⟨hn.1, by have := h.2.1; have := hn.2.1; omega, fun u su pu => ?_⟩
  by_cases c : u < a
  · have := h.2.2 u su c
    omega
  · have ne : u ≠ a := fun e => sa (e ▸ su)
    exact hn.2.2 u su (by omega)

/-- The predecessor of the successor of a member is that member. -/
theorem greatest_least (S : Int → Prop) (a n : Int) (h : least S a n) (sa : S a) :
    greatest S n a := by
  refine ⟨sa, h.2.1, fun u su un => ?_⟩
  by_cases c : u ≤ a
  · exact c
  · have := h.2.2 u su (by omega)
    omega

/-- From any other instant it is the predecessor of that instant. -/
theorem greatest_least_gap (S : Int → Prop) (a p n : Int) (h : least S a n)
    (sa : ¬ S a) (hp : greatest S a p) : greatest S n p := by
  refine ⟨hp.1, by have := h.2.1; have := hp.2.1; omega, fun u su un => ?_⟩
  by_cases c : a < u
  · have := h.2.2 u su c
    omega
  · have ne : u ≠ a := fun e => sa (e ▸ su)
    exact hp.2.2 u su (by omega)

/-- An exact successor oracle for `S`. -/
def oracle (S : Int → Prop) (n : Int → Option Int) : Prop :=
  ∀ a, (∀ t, n a = some t → least S a t) ∧ (n a = none → ∀ u, S u → u ≤ a)

/-- The least of two optional successors. -/
def minOpt : Option Int → Option Int → Option Int
  | none, y => y
  | x, none => x
  | some x, some y => some (min x y)

theorem union (A B : Int → Prop) (na nb : Int → Option Int)
    (ha : oracle A na) (hb : oracle B nb) :
    oracle (fun u => A u ∨ B u) (fun a => minOpt (na a) (nb a)) := by
  intro a
  obtain ⟨sa, za⟩ := ha a
  obtain ⟨sb, zb⟩ := hb a
  show (∀ t, minOpt (na a) (nb a) = some t → least (fun u => A u ∨ B u) a t) ∧
    (minOpt (na a) (nb a) = none → ∀ u, (A u ∨ B u) → u ≤ a)
  match hx : na a, hy : nb a with
  | none, none =>
    refine ⟨fun t h => by simp [minOpt] at h, fun _ u hu => ?_⟩
    cases hu with
    | inl h' => exact za hx u h'
    | inr h' => exact zb hy u h'
  | none, some y =>
    refine ⟨fun t h => ?_, fun h => by simp [minOpt] at h⟩
    simp only [minOpt, Option.some.injEq] at h
    subst h
    obtain ⟨s1, s2, s3⟩ := sb y hy
    refine ⟨Or.inr s1, s2, fun u hu au => ?_⟩
    cases hu with
    | inl h' => have := za hx u h'; omega
    | inr h' => exact s3 u h' au
  | some x, none =>
    refine ⟨fun t h => ?_, fun h => by simp [minOpt] at h⟩
    simp only [minOpt, Option.some.injEq] at h
    subst h
    obtain ⟨s1, s2, s3⟩ := sa x hx
    refine ⟨Or.inl s1, s2, fun u hu au => ?_⟩
    cases hu with
    | inl h' => exact s3 u h' au
    | inr h' => have := zb hy u h'; omega
  | some x, some y =>
    refine ⟨fun t h => ?_, fun h => by simp [minOpt] at h⟩
    simp only [minOpt, Option.some.injEq] at h
    subst h
    obtain ⟨a1, a2, a3⟩ := sa x hx
    obtain ⟨b1, b2, b3⟩ := sb y hy
    refine ⟨?_, by omega, fun u hu au => ?_⟩
    · by_cases c : x ≤ y
      · rw [Int.min_eq_left c]; exact Or.inl a1
      · rw [Int.min_eq_right (by omega)]; exact Or.inr b1
    · cases hu with
      | inl h' => have := a3 u h' au; omega
      | inr h' => have := b3 u h' au; omega

/-- Successor of the union minus exclusions. `none` is an exhausted
    budget; `some none` means no element remains. -/
def loop (n : Int → Option Int) (E : Int → Bool) : Nat → Int → Option (Option Int)
  | 0, _ => none
  | k+1, a =>
    match n a with
    | none => some none
    | some t => if E t then loop n E k t else some (some t)

def diff (U : Int → Prop) (E : Int → Bool) (u : Int) : Prop := U u ∧ E u = false

theorem loop_found (U : Int → Prop) (n : Int → Option Int) (E : Int → Bool)
    (h : oracle U n) : ∀ k a t, loop n E k a = some (some t) → least (diff U E) a t := by
  intro k
  induction k with
  | zero => intro a t r; simp [loop] at r
  | succ k ih =>
    intro a t r
    obtain ⟨s, _⟩ := h a
    cases hn : n a with
    | none => simp [loop, hn] at r
    | some t0 =>
      obtain ⟨u1, u2, u3⟩ := s t0 hn
      by_cases e : E t0 = true
      · simp only [loop, hn, e, ↓reduceIte] at r
        obtain ⟨d1, d2, d3⟩ := ih t0 t r
        refine ⟨d1, by omega, ?_⟩
        intro u du au
        have := u3 u du.1 au
        have ne : u ≠ t0 := by
          intro q; subst q; rw [du.2] at e; cases e
        exact d3 u du (by omega)
      · simp only [loop, hn, e, ↓reduceIte, Bool.false_eq_true] at r
        cases r
        refine ⟨⟨u1, by simpa using e⟩, u2, ?_⟩
        intro u du au
        exact u3 u du.1 au

theorem loop_none (U : Int → Prop) (n : Int → Option Int) (E : Int → Bool)
    (h : oracle U n) : ∀ k a, loop n E k a = some none → ∀ u, diff U E u → u ≤ a := by
  intro k
  induction k with
  | zero => intro a r; simp [loop] at r
  | succ k ih =>
    intro a r u du
    obtain ⟨s, z⟩ := h a
    cases hn : n a with
    | none => exact z hn u du.1
    | some t0 =>
      obtain ⟨_, _, u3⟩ := s t0 hn
      by_cases e : E t0 = true
      · simp only [loop, hn, e, ↓reduceIte] at r
        have below := ih t0 r u du
        by_cases c : u ≤ a
        · exact c
        · have := u3 u du.1 (by omega)
          have : u = t0 := by omega
          subst this
          rw [du.2] at e
          cases e
      · simp [loop, hn, e] at r

end Occura.CronCycle
