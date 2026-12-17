import Periods

namespace Occura.Product

/-- Axis lengths after selection, before BYSETPOS. -/
structure Shape where
  days : Nat
  hours : Nat
  minutes : Nat
  seconds : Nat

structure Slot where
  day : Nat
  hour : Nat
  minute : Nat
  second : Nat

def size (p : Shape) := p.days * p.hours * p.minutes * p.seconds

def valid (p : Shape) (x : Slot) :=
  x.day < p.days ∧ x.hour < p.hours ∧ x.minute < p.minutes ∧ x.second < p.seconds

def rank (p : Shape) (x : Slot) :=
  ((x.day * p.hours + x.hour) * p.minutes + x.minute) * p.seconds + x.second

def decode (p : Shape) (i : Nat) : Slot :=
  ⟨i / p.seconds / p.minutes / p.hours, i / p.seconds / p.minutes % p.hours,
   i / p.seconds % p.minutes, i % p.seconds⟩

theorem rank_decode (p : Shape) (i : Nat) : rank p (decode p i) = i := by
  simp only [rank, decode, Nat.div_add_mod']

theorem decode_valid (p : Shape) (i : Nat) (hi : i < size p) :
    valid p (decode p i) := by
  have hs : 0 < p.seconds := by
    apply Nat.pos_of_ne_zero
    intro h
    simp [size,h] at hi
  have hm : 0 < p.minutes := by
    apply Nat.pos_of_ne_zero
    intro h
    simp [size,h] at hi
  have hh : 0 < p.hours := by
    apply Nat.pos_of_ne_zero
    intro h
    simp [size,h] at hi
  exact ⟨(Nat.div_lt_iff_lt_mul hh).mpr ((Nat.div_lt_iff_lt_mul hm).mpr
    ((Nat.div_lt_iff_lt_mul hs).mpr hi)), Nat.mod_lt _ hh, Nat.mod_lt _ hm, Nat.mod_lt _ hs⟩

theorem rank_valid (p : Shape) (x : Slot) (hx : valid p x) : rank p x < size p := by
  have step (a b w n : Nat) (ha : a < n) (hb : b < w) : a*w+b < n*w := by
    have h := Nat.mul_le_mul_right w (show a+1 ≤ n from ha)
    rw [Nat.succ_mul] at h
    omega
  obtain ⟨hd,hh,hm,hs⟩ := hx
  exact step _ _ _ _ (step _ _ _ _ (step _ _ _ _ hd hh) hm) hs

def earlier (x y : Slot) :=
  x.day < y.day ∨ (x.day = y.day ∧ (x.hour < y.hour ∨ (x.hour = y.hour ∧
    (x.minute < y.minute ∨ (x.minute = y.minute ∧ x.second < y.second)))))

theorem rank_order (p : Shape) (x y : Slot) (hx : valid p x) (hy : valid p y) :
    rank p x < rank p y ↔ earlier x y := by
  obtain ⟨_,xh,xm,xs⟩ := hx
  obtain ⟨_,yh,ym,ys⟩ := hy
  unfold rank earlier
  rw [Periods.rank_order _ _ _ _ _ xs ys, Periods.rank_order _ _ _ _ _ xm ym,
      Periods.rank_order _ _ _ _ _ xh yh]
  have eq (a b c d w : Nat) (hb : b < w) (hd : d < w) :
      a*w+b = c*w+d ↔ a = c ∧ b = d := by
    have := Periods.rank_order a b c d w hb hd
    have := Periods.rank_order c d a b w hd hb
    omega
  rw [eq _ _ _ _ _ xm ym, eq _ _ _ _ _ xh yh]
  simp only [and_or_left, and_assoc, or_assoc]

theorem decode_rank (p : Shape) (x : Slot) (hx : valid p x) :
    decode p (rank p x) = x := by
  let y := decode p (rank p x)
  have hy := decode_valid p _ (rank_valid p x hx)
  have h : rank p y = rank p x := rank_decode p _
  have h₁ := rank_order p x y hx hy
  have h₂ := rank_order p y x hy hx
  unfold earlier at h₁ h₂
  change y = x
  generalize y = z at h h₁ h₂ ⊢
  cases z
  cases x
  congr 1 <;> simp only at h₁ h₂ <;> omega

theorem capacity (p : Shape) (d : p.days ≤ 366) (h : p.hours ≤ 24)
    (m : p.minutes ≤ 60) (s : p.seconds ≤ 60) :
    size p ≤ 31622400 ∧ size p + size p < 2^32 := by
  have bound : size p ≤ 31622400 := Nat.mul_le_mul
    (Nat.mul_le_mul (Nat.mul_le_mul d h) m) s
  omega

end Occura.Product
