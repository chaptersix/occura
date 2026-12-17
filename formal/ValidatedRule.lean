import RuleDecoder

namespace Occura.ValidatedRule
open RawRule PartScan RuleDecoder Candidates RuleShape

abbrev Parts := List (Tag × Payload)

inductive Error where
  | token (index : Nat) (issue : Problem Issue)
  | missingFrequency
  | incompatible (reason : Reason)

def frequency (ps : Parts) : Option Frequency :=
  match ps.lookup Tag.freq with
  | some (.frequency f) => some f
  | _ => none

def shape (ps : Parts) (f : Frequency) : Shape :=
  let has := fun tag => (ps.map Prod.fst).contains tag
  let numbered := match ps.lookup Tag.day with
    | some (.weekdays ws) => ws.any (fun w => w.1.isSome)
    | _ => false
  ⟨f,has .count,has .untilPart,has .month,has .monthDay,has .yearDay,
    has .week,has .day,numbered,has .hour,has .minute,has .second,has .position⟩

def validate (ps : Parts) : Except Error Parts :=
  match frequency ps with
  | none => .error .missingFrequency
  | some f =>
    match diagnose (shape ps f) with
    | some reason => .error (.incompatible reason)
    | none => .ok ps

def parse (date : Bool) (text : Bytes) : Except Error Parts :=
  match parseRaw (decode date) text with
  | .error (i,e) => .error (.token i e)
  | .ok ps => validate ps

theorem exact (date : Bool) (text : Bytes) (ps : Parts) :
    parse date text = .ok ps ↔ parseRaw (decode date) text = .ok ps ∧
      ∃ f, frequency ps = some f ∧ allowed (shape ps f) := by
  unfold parse
  cases h : parseRaw (decode date) text with
  | error e => cases e; simp
  | ok qs =>
    simp only [Except.ok.injEq,← RuleShape.acceptance]
    unfold validate
    cases hf : frequency qs with
    | none => simp; grind
    | some f =>
      cases hd : diagnose (shape qs f) <;> simp <;> grind

theorem distinct (date : Bool) (text : Bytes) (ps : Parts)
    (ok : parseRaw (decode date) text = .ok ps) : (ps.map Prod.fst).Nodup := by
  unfold parseRaw at ok
  split at ok
  · contradiction
  split at ok
  · contradiction
  have h := correspondence (decode date) [] 0 (tokens text)
  rw [ok] at h
  have mapped := congrArg (List.map (fun x => x.toOption.map Prod.fst))
    (payloads _ _ _ _ _ ok)
  have eq : (tokens text).map (tagOf (decode date)) = (ps.map Prod.fst).map some := by
    simp only [List.map_map] at mapped ⊢
    exact mapped
  rw [eq] at h
  obtain ⟨tags,e,nd⟩ := (success [] (by simp) 0 _).mp h.symm
  have same := congrArg (List.filterMap id) e
  simp at same nd
  rwa [same]

theorem bounded (date : Bool) (text : Bytes) (ps : Parts)
    (ok : parse date text = .ok ps) : ps.length ≤ 13 := by
  obtain ⟨raw,f,hf,good⟩ := (exact date text ps).mp ok
  have present : Tag.freq ∈ ps.map Prod.fst := by
    apply Classical.byContradiction
    intro absent
    have miss : ps.lookup Tag.freq = none := by
      clear hf raw good ok
      induction ps with
      | nil => rfl
      | cons p ps ih =>
        simp only [List.map_cons,List.mem_cons,not_or] at absent
        simp only [List.lookup,show (Tag.freq == p.1) = false from beq_eq_false_iff_ne.mpr absent.1,
          ih absent.2]
    simp [frequency,miss] at hf
  have accepted := (PartScan.acceptance ((ps.map Prod.fst).map some) (shape ps f)).mpr
    ⟨_,rfl,distinct date text ps raw,present,good⟩
  simpa using capacity _ _ (by simp [shape]) (by simp [shape]) accepted

end Occura.ValidatedRule
