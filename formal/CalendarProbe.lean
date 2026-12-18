import CalendarSeek

namespace Occura.CalendarProbe
open Candidates CalendarSeek Seek Debit

def code (annual : Bool) (seed interval : Int) (i : Nat) :=
  origin annual (month seed) + i * (span annual * interval)

theorem live_end (annual : Bool) (seed interval : Int) (i : Nat)
    (live : code annual seed interval i < 119988) :
    code annual seed interval i + span annual ≤ 119988 := by
  cases annual
  · change code false seed interval i + 1 ≤ 119988
    omega
  · simp only [code,origin,span,↓reduceIte,Int.mul_left_comm (i : Int) 12] at live ⊢
    omega

theorem boundaries (s : Selectors) (annual : Bool) (seed interval : Int) (i : Nat)
    (freq : s.freq = if annual then .yearly else .monthly)
    (hs : 0 ≤ seed ∧ seed < 315537897600) :
    let x := code annual seed interval i
    bounds s seed interval i = (monthStart x, monthStart (x + span annual)) := by
  have dec := Civil.decode_day (seed/86400) (by omega) (by omega)
  unfold code month bounds
  cases e : Civil.civil (seed/86400) with
  | mk y date =>
    obtain ⟨m,d⟩ := date
    rw [e] at dec
    simp only [Civil.supported,Civil.valid] at dec
    cases annual <;> simp only [freq,origin,span,↓reduceIte,Bool.false_eq_true,Int.one_mul]
    · rw [Int.mul_comm (i : Int) interval]
    · rw [show ((y-1)*12 + (m : Int) - 1)/12 = y-1 by omega,
        Int.mul_left_comm (i : Int) 12, Int.mul_comm (i : Int) interval]
      rw [show (y-1)*12 + 12*(interval*i) = (y+interval*i-1)*12 by omega,
        show (y+interval*i-1)*12 + 12 = (y+interval*i+1-1)*12 by omega,
        january,january]

/-- The first missing period exists and all probes through it fit the
    bounded Rust harness. No edge beyond the era needs conversion. -/
theorem terminal (annual : Bool) (seed interval : Int)
    (hs : 0 ≤ seed ∧ seed < 315537897600)
    (valid : 1 ≤ interval ∧ interval ≤ 2147483647) :
    ∃ n ≤ 119988, (∀ i, i < n ↔ code annual seed interval i < 119988) ∧
      ∀ i ≤ n, i ≤ 119988 ∧ 0 ≤ code annual seed interval i ∧
        code annual seed interval i + span annual < 9223372036854775808 := by
  obtain ⟨_,_,_,_,lo,hi,pos,top,_⟩ := grid_domain annual seed interval 0 hs valid
  let d := span annual * interval
  have progress (i : Nat) : (i : Int) ≤ i*d := by
    simpa using Int.mul_le_mul_of_nonneg_left pos (Int.natCast_nonneg i)
  have last : 119988 ≤ code annual seed interval 119988 := by
    unfold code
    have := progress 119988
    unfold d at this
    omega
  obtain ⟨n,lim,stop,before⟩ := least_stop (fun i => 119988 ≤ code annual seed interval i) 119988 last
  refine ⟨n,lim,?_,?_⟩
  · intro i
    refine ⟨fun lt => Int.lt_of_not_ge (before i lt),fun live => ?_⟩
    apply Nat.lt_of_not_ge
    intro ge
    have le := Int.mul_le_mul_of_nonneg_right (show (n : Int) ≤ i by omega) (show 0 ≤ span annual * interval by omega)
    unfold code at stop live
    omega
  · intro i le
    have prod := Int.mul_le_mul_of_nonneg_left top (Int.natCast_nonneg i)
    have ge := progress i
    unfold d at ge
    have width : span annual ≤ 12 := by cases annual <;> decide
    unfold code
    omega

/-- Replacing the conservative horizon with the first failed Grid::period
    probe preserves the budgeted outcome, even after seek or explicit dates. -/
theorem stop_exact (s : Selectors) (annual : Bool) (r : Denotation.Rule)
    (freq : s.freq = if annual then .yearly else .monthly)
    (hs : 0 ≤ r.seed ∧ r.seed < 315537897600) (interval : Int) (pos : 0 < interval)
    (n : Nat) (stop : 119988 ≤ code annual r.seed interval n)
    (c : Context) (civil : c.civilStop ≤ 315537897600)
    (k quota work : Nat) (init : List Int) :
    preload c (suffix s r interval k n) quota init [] work =
      preload c (suffix s r interval k (Horizon.count s.freq)) quota init [] work := by
  apply full_horizon s r interval pos hs c civil
  rw [boundaries s annual r.seed interval n freq hs]
  have late := Window.months _ _ stop
  rw [show monthStart 119988 = 315537897600 by decide] at late
  unfold horizonKey
  dsimp only
  omega

theorem seek_live (annual : Bool) (seed interval lower : Int)
    (hs : 0 ≤ seed ∧ seed < 315537897600)
    (valid : 1 ≤ interval ∧ interval ≤ 2147483647) :
    code annual seed interval (quotient annual seed interval lower).toNat < 119988 := by
  obtain ⟨_,_,_,_,_,_,_,_,probe,_,last⟩ := grid_domain annual seed interval lower hs valid
  unfold code
  rw [Int.toNat_of_nonneg probe.1]
  have : 0 < span annual := by cases annual <;> decide
  omega

end Occura.CalendarProbe
