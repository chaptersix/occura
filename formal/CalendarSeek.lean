import Seek
import PreparedVisits

namespace Occura.CalendarSeek
open Candidates Seek PreparedVisits StartRule ParsedEvaluation BudgetQuery

/-- Calendar grid parameters and quotient at the Rust month-conversion boundary. -/
def origin (annual : Bool) (m : Int) := if annual then m / 12 * 12 else m
def span (annual : Bool) : Int := if annual then 12 else 1
def quotient (annual : Bool) (seed interval lower : Int) :=
  max 0 (key lower - origin annual (month seed)) / (span annual * interval)

theorem key_day (lower : Int) :
    max 0 (min lower 315537897599) / 86400 =
      if lower < 0 then 0 else if lower ≥ 315537897600 then 3652058 else lower / 86400 := by
  split <;> first | omega | split <;> omega

theorem grid_domain (annual : Bool) (seed interval lower : Int)
    (hs : 0 ≤ seed ∧ seed < 315537897600) (valid : 1 ≤ interval ∧ interval ≤ 2147483647) :
    let b := origin annual (month seed)
    let d := span annual * interval
    let i := quotient annual seed interval lower
    0 ≤ month seed ∧ month seed < 119988 ∧ 0 ≤ key lower ∧ key lower < 119988 ∧
    0 ≤ b ∧ b < 119988 ∧ 1 ≤ d ∧ d ≤ 25769803764 ∧
    safeProbe b d i ∧ 0 ≤ b+i*d ∧ b+i*d+span annual ≤ 119988 := by
  intro b d i
  have m := containing seed hs.1 hs.2
  have k : 0 ≤ key lower ∧ key lower < 119988 := by
    have h := containing (max 0 (min lower 315537897599)) (by omega) (by omega)
    exact ⟨h.1,h.2.1⟩
  have bd : 0 ≤ b ∧ b < 119988 ∧ 1 ≤ d ∧ d ≤ 25769803764 := by
    cases annual <;> simp [b,d,origin,span] <;> omega
  have probe : safeProbe b d i := (first_probe b (key lower) d
    (by omega) (by omega) (by omega)).2.2
  have q : i*d ≤ max 0 (key lower-b) :=
    (Int.le_ediv_iff_mul_le (show 0 < d by omega)).mp (Int.le_refl i)
  refine ⟨m.1,m.2.1,k.1,k.2,bd.1,bd.2.1,bd.2.2.1,bd.2.2.2,probe,?_,?_⟩
  · have := probe.2.2.1
    omega
  · cases annual
    · change b+i*d+1 ≤ 119988
      omega
    · change month seed / 12 * 12 + i*(12*interval)+12 ≤ 119988
      change i*(12*interval) ≤ max 0 (key lower - month seed / 12 * 12) at q
      rw [Int.mul_left_comm] at q ⊢
      omega

theorem start_index (s : Selectors) (annual : Bool) (seed interval lower : Int)
    (freq : s.freq = if annual then .yearly else .monthly) :
    (quotient annual seed interval lower).toNat = index s seed interval lower := by
  cases annual <;> simp [quotient,origin,span,index,freq]

/-- Prepared iteration after calendar seek is a guarded suffix of the
    complete local expansion. Skipped labels are strictly before the key.
    COUNT needs separate prefix accounting. -/
theorem prepared_suffix (b : RuleShape.Basis) (seed : Int) (text : RawRule.Bytes)
    (r : Input) (h : ready b seed text r) (hs : 0 ≤ seed ∧ seed < 315537897600)
    (annual : Bool) (freq : r.fields.freq = if annual then .yearly else .monthly)
    (ps : List Int) (same : Normalization.same ps r.positions)
    (sort : List Nat → List Nat) (std : Sorted sort) (ctx : ParsedEvaluation.Context)
    (lower : Int) (n : Nat) :
    let k := (quotient annual seed r.interval lower).toNat
    let ss := stream r ps sort ((List.range n).drop k)
    guards ss ∧ ∃ past, Horizon.nominal (reference r ctx n) = past ++ ticks ss ∧
      ∀ x ∈ past, x < lower := by
  have eq : r.seed = seed := by
    obtain ⟨_,_,_,_,rfl⟩ := h
    rfl
  intro k ss
  unfold ss k
  rw [slots_exact b seed text r h hs.1 ps same sort std _ ctx,
    start_index r.fields annual seed r.interval lower freq]
  have suffix := split_visits r.fields (base r ctx.resolve ctx.additions ctx.exclusions)
    r.interval lower n (by simpa [base,eq] using hs.1) (by simpa [base,eq] using hs.2)
    (interval _ _ _ _ h).1
  simpa only [base,reference,eq] using suffix

/-- Contract for the calendar converter at the day boundary. -/
def containsDay (day code : Int) :=
  monthStart code ≤ day * 86400 ∧ day * 86400 < monthStart (code + 1)

theorem decoded_month (day y : Int) (m d : Nat) (valid : Civil.supported y m d)
    (atDay : Civil.ordinal y m d = day) :
    containsDay day (12 * (y - 1) + (m - 1 : Int)) := by
  obtain ⟨_,_,hm,hi,hd,len⟩ := valid
  unfold Civil.ordinal at atDay
  let code := 12 * (y - 1) + (m - 1 : Int)
  have start : monthStart code = (Series.jan y + Civil.before y m) * 86400 := by
    unfold monthStart
    rw [show code / 12 + 1 = y by unfold code; omega,
      show (code % 12).toNat + 1 = m by unfold code; omega]
  change monthStart code ≤ day * 86400 ∧ day * 86400 < monthStart (code + 1)
  rw [start]
  refine ⟨by omega,?_⟩
  by_cases dec : m = 12
  · subst m
    rw [show code + 1 = (y+1-1)*12 by unfold code; omega, january]
    have total := Civil.total y
    rw [show 13 = 12+1 by rfl, Civil.before] at total
    omega
  · unfold monthStart
    rw [show (code + 1) / 12 + 1 = y by unfold code; omega,
      show ((code + 1) % 12).toNat + 1 = m + 1 by unfold code; omega]
    dsimp only
    rw [Civil.before]
    omega

theorem unique_key (lower code : Int)
    (inside : containsDay (max 0 (min lower 315537897599) / 86400) code) :
    code = key lower := by
  let day := max 0 (min lower 315537897599) / 86400
  have h := Civil.decode_day day (by unfold day; omega) (by unfold day; omega)
  have other : containsDay day (key lower) := by
    unfold key month
    cases e : Civil.civil day with
    | mk y md =>
      obtain ⟨m,d⟩ := md
      rw [e] at h
      dsimp only
      simpa only [show (y-1)*12 + (m : Int) - 1 = 12*(y-1) + (m-1 : Int) by omega]
        using decoded_month day y m d h.1 h.2
  change containsDay day code at inside
  unfold containsDay at inside other
  by_cases lt : code < key lower
  · have := Window.months (code+1) (key lower) (by omega)
    omega
  by_cases gt : key lower < code
  · have := Window.months (key lower+1) code (by omega)
    omega
  omega

end Occura.CalendarSeek
