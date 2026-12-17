import Captured
import Anneal.MirWp.Execution
import Std
import Civil
open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Date
noncomputable section
set_option maxHeartbeats 5000000
set_option maxRecDepth 8192
def byte (n : Nat) := Val.scalar ⟨.i8,false,BitVec.ofNat 128 n⟩
/-- Profile v2 represents the public Result and CalendarError payloads
    as nested enum variants with single-field tuple payloads. -/
def ok (n : Nat) := Val.adtVal 0 (.tuple [byte n])
def err (n : Nat) := Val.adtVal 1 (.tuple [.adtVal 0 (.tuple [byte n])])
def entry (y : Val) (m : Nat) :=
  mkState 0 0 (initLocalsLoop Captured.body_1 [y, byte m] 0 Captured.body_1.locals) 1
def fromEntry (y : Val) (m : Nat) (v : Val) :=
  execStateV2 (entryProgForBody Captured.program 1) 12 (entry y m)
    (fun o => o = .returned ⟨v,⟨[]⟩⟩)

def expected (y : Int) (m : Nat) : Val :=
  if 1 ≤ m ∧ m ≤ 12 then ok (Civil.length y m) else err m

/-- Check every possible byte by reduction on the captured MIR. February
    has a separate symbolic proof because it calls is_leap_year. -/
def covers (yr : Int) (y : Val) (m : Nat) :=
  if m = 2 then True else fromEntry y m (expected yr m)
def batch (yr : Int) (y : Val) : Nat → Prop
  | 0 => True
  | k+1 => batch yr y k ∧ covers yr y k

theorem allBytes (yr : Int) (y : Val) : batch yr y 256 := by
  simp only [batch]
  repeat' first | constructor | rfl

theorem nonFebruary (yr : Int) (y : Val) (m : Nat) (hm : m < 256) (hne : m ≠ 2) :
    fromEntry y m (expected yr m) := by
  have get (k : Nat) (h : batch yr y k) (lt : m < k) : covers yr y m := by
    induction k with
    | zero => omega
    | succ k ih =>
      rw [batch] at h
      by_cases hmk : m = k
      · exact hmk.symm ▸ h.2
      · exact ih h.1 (by omega)
  simpa only [covers, hne, ↓reduceIte] using get 256 (allBytes yr y) hm

def febResume (y : Val) (leap : Bool) :=
  mkState 5 0 [.immediate none, .immediate (some y), .immediate (some (byte 2)),
    .immediate none, .immediate (some (.bool leap)), .immediate none, .dead, .dead] 1

/-- Continuation at the return address of the nested leap-year call. -/
theorem februaryTail (yr : Int) (y : Val) :
    execStateV2 (entryProgForBody Captured.program 1) 8
      (febResume y (Gregorian.leapTest yr))
      (fun o => o = .returned ⟨expected yr 2,⟨[]⟩⟩) := by
  unfold expected Civil.length
  cases Gregorian.leapTest yr <;> rfl

end
end Occura.Date
