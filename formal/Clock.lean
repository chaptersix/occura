import Civil

namespace Occura.Clock
open Occura.Civil Occura.Series

/-- RFC 5545 §3.3.5 UTC subset at whole-second precision. This model
    excludes leap seconds and represents January 1 of year 1 by tick 0. -/
def validTime (h m s : Int) :=
  0 ≤ h ∧ h < 24 ∧ 0 ≤ m ∧ m < 60 ∧ 0 ≤ s ∧ s < 60

def tick (day h m s : Int) := day * 86400 + h * 3600 + m * 60 + s
def parts (t : Int) := (civil (t / 86400), t % 86400 / 3600, t % 3600 / 60, t % 60)
def domain (t : Int) := 0 ≤ t ∧ t < jan 10000 * 86400

theorem encode {y : Int} {month d : Nat} {h m s : Int}
    (date : supported y month d) (time : validTime h m s) :
    let t := tick (ordinal y month d) h m s
    domain t ∧ parts t = ((y, month, d), h, m, s) := by
  obtain ⟨lo,hi,inv⟩ := encode_date date
  unfold validTime at time
  simp only [domain, parts, tick, show jan 10000 = 3652059 by rfl, Prod.mk.injEq]
  rw [show (ordinal y month d * 86400 + h * 3600 + m * 60 + s) / 86400 =
        ordinal y month d by omega, inv]
  exact ⟨by omega, rfl, by omega⟩

theorem decode (t : Int) (ht : domain t) :
    let ((y,month,d),h,m,s) := parts t
    supported y month d ∧ validTime h m s ∧ tick (ordinal y month d) h m s = t := by
  change 0 ≤ t ∧ t < 315537897600 at ht
  have dec := decode_day (t / 86400) (by omega) (by omega)
  unfold parts
  cases he : civil (t / 86400) with
  | mk y md =>
    obtain ⟨month,d⟩ := md
    rw [he] at dec
    simp only at dec
    simp only [tick, validTime, dec.2]
    exact ⟨dec.1, by omega⟩

def epoch := jan 1970 * 86400

theorem unix_domain (seconds : Int) :
    domain (seconds + epoch) ↔ -62135596800 ≤ seconds ∧ seconds ≤ 253402300799 := by
  change 0 ≤ seconds + 62135596800 ∧ seconds + 62135596800 < 315537897600 ↔ _
  omega

/-- Every accepted sum and its inverse fit i64. Arbitrary external inputs
    still require checked addition before testing the calendar bounds. -/
theorem unix_safe (t : Int) (ht : domain t) :
    -2^63 ≤ t - epoch ∧ t - epoch < 2^63 ∧
    -2^63 ≤ t ∧ t < 2^63 ∧ t - epoch + epoch = t := by
  change 0 ≤ t ∧ t < 315537897600 at ht
  rw [show epoch = 62135596800 by rfl]
  omega

end Occura.Clock
