import Clock
import January
import MonthSum

namespace Occura.Assembly
open Civil Clock January Series

/-- Range of every signed arithmetic intermediate in the parser's final
    expression. Year, month, day and time validation are preconditions. -/
theorem safe {y h m s : Int} {month d : Nat}
    (date : supported y month d) (time : validTime h m s) :
    let start := index y + before y month
    let day := start + d - 1
    fits start ∧ fits (start + d) ∧ fits day ∧ fits (day * 86400) ∧
    fits (h * 3600) ∧ fits (day * 86400 + h * 3600) ∧ fits (m * 60) ∧
    fits (day * 86400 + h * 3600 + m * 60) ∧ fits (tick day h m s) := by
  have lo := jan_mono 1 y date.1
  change 0 ≤ jan y at lo
  obtain ⟨_,hi,_⟩ := encode_date date
  unfold ordinal at hi
  unfold validTime at time
  simp only [exact_index, fits, tick]
  omega

/-- Compose the January formula with the forward month scan. -/
def assemble (y : Int) (month d : Nat) (h m s : Int) : Option Int :=
  (MonthSum.scan y month 11 1 0).map fun n => tick (index y + n + d - 1) h m s

theorem correspondence {y h m s : Int} {month d : Nat}
    (date : supported y month d) (time : validTime h m s) (t : Int) :
    assemble y month d h m s = some t ↔
      domain t ∧ parts t = ((y,month,d),h,m,s) := by
  rw [assemble, (MonthSum.ordinalSum date).1, exact_index]
  change some (tick (ordinal y month d) h m s) = some t ↔ _
  rw [Option.some.injEq]
  constructor
  · rintro rfl
    exact encode date time
  · rintro ⟨ht,hp⟩
    have eq := decode t ht
    rw [hp] at eq
    exact eq.2.2

end Occura.Assembly
