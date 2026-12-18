import ValidatedRule

namespace Occura.BoundRule
open RawRule PartScan Candidates RuleShape ValidatedRule

def ending (ps : Parts) : Option Ending :=
  match ps.lookup Tag.untilPart with
  | some (.untilValue .utc t) => some (.utc t)
  | some (.untilValue .floating t) => some (.floating t)
  | some (.untilValue .date t) => some (.date t)
  | _ => none

def keep (t : Tag) : Bool :=
  match t with
  | .hour | .minute | .second => false
  | _ => true

def effective (b : Basis) (ps : Parts) :=
  if b = .date then ps.filter (fun p => keep p.1) else ps

theorem retained (b : Basis) (ps : Parts) (p : Tag × RuleDecoder.Payload) :
    p ∈ effective b ps ↔ p ∈ ps ∧ (b = .date → keep p.1 = true) := by
  unfold effective
  split <;> simp_all

theorem lookup (ps : Parts) (t : Tag) :
    (effective .date ps).lookup t = if keep t then ps.lookup t else none := by
  induction ps with
  | nil => simp [effective]
  | cons p ps ih =>
    simp only [effective,ite_true,List.filter_cons] at *
    by_cases eq : t = p.1
    · subst t
      cases e : keep p.1 <;> simp only [e,beq_self_eq_true,List.lookup,ih,ite_true,Bool.false_eq_true,ite_false]
    · have ne := beq_eq_false_iff_ne.mpr eq
      cases e : keep p.1 <;> simp only [ne,List.lookup,ih,ite_true,Bool.false_eq_true,ite_false]

theorem flags (ps : Parts) (t : Tag) :
    ((effective .date ps).map Prod.fst).contains t =
      (keep t && (ps.map Prod.fst).contains t) := by
  apply Bool.eq_iff_iff.mpr
  simp [retained,and_comm]

theorem effective_shape (b : Basis) (ps : Parts) (f : Frequency) :
    shape (effective b ps) f =
      if b = .date then erase (shape ps f) else shape ps f := by
  by_cases h : b = .date
  · subst b
    simp [shape,erase,retained,lookup,keep]
  · simp [effective,h]

inductive Failure where
  | invalid (e : ValidatedRule.Error)
  | anchor (e : BindError)

structure Bound where
  source : Bytes
  parts : Parts

/-- A fresh RRULE and an already decoded DTSTART. Synchronization and
    zoned instant comparison occur after this step. -/
def bind (b : Basis) (start : Int) (text : Bytes) : Except Failure Bound :=
  match ValidatedRule.parse (b == .date) text with
  | .error e => .error (.invalid e)
  | .ok ps =>
    match frequency ps with
    | none => .error (.invalid .missingFrequency)
    | some f =>
      match binding (shape ps f) b start (ending ps) with
      | some e => .error (.anchor e)
      | none => .ok ⟨text,effective b ps⟩

theorem success (b : Basis) (start : Int) (text : Bytes) (r : Bound) :
    bind b start text = .ok r ↔
      ∃ ps f, parseRaw (RuleDecoder.decode (b == .date)) text = .ok ps ∧
        frequency ps = some f ∧ allowed (shape ps f) ∧
        compatible b start (ending ps) ∧
        (b = .date → (f = .daily ∨ f = .weekly ∨ f = .monthly ∨ f = .yearly) ∧
          ((shape ps f).positions → anyBy (erase (shape ps f)))) ∧
        r = ⟨text,effective b ps⟩ := by
  constructor
  · unfold bind
    split
    · simp
    · rename_i ps parsed
      obtain ⟨raw,f,hf,valid⟩ := (ValidatedRule.exact _ _ _).mp parsed
      rw [hf]
      simp only
      split
      · simp
      · rename_i ok
        intro h
        cases h
        obtain ⟨c,a⟩ := (bind_acceptance _ _ _ _).mp ok
        exact ⟨ps,f,raw,hf,valid,c,a,rfl⟩
  · rintro ⟨ps,f,raw,hf,valid,c,a,rfl⟩
    have parsed := (ValidatedRule.exact _ _ _).mpr ⟨raw,f,hf,valid⟩
    have ok := (bind_acceptance (shape ps f) b start (ending ps)).mpr ⟨c,a⟩
    simp [bind,parsed,hf,ok]

theorem valid_output (b : Basis) (start : Int) (text : Bytes) (r : Bound)
    (ok : bind b start text = .ok r) :
    r.source = text ∧ ∃ f, frequency r.parts = some f ∧ allowed (shape r.parts f) := by
  obtain ⟨ps,f,_,hf,valid,c,a,rfl⟩ := (success _ _ _ _).mp ok
  refine ⟨rfl,f,?_,?_⟩
  · change frequency (effective b ps) = some f
    by_cases h : b = .date
    · simpa [h,frequency,lookup,keep] using hf
    · simpa [effective,h] using hf
  · rw [show (Bound.mk text (effective b ps)).parts = effective b ps from rfl,effective_shape]
    exact preserves_allowed _ _ _ _ valid ((bind_acceptance _ _ _ _).mpr ⟨c,a⟩)

end Occura.BoundRule
