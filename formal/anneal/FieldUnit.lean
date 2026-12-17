import FieldChain
import FieldReturn

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Field
noncomputable section
variable [mode : Mode]
set_option maxRecDepth 16384
set_option maxHeartbeats 1400000

abbrev outcome (f : Bytes) (v : Val) := Result v (state f 0 0)

abbrev noneFields := Val.adtVal 0 (.tuple [])
abbrev reached (f : Bytes) (p : Part) := To (state f 0 0) (readPair f p)
abbrev yearDigits (f : Bytes) := digits (f 0) (f 1) ∧ digits (f 2) (f 3)

theorem failed (f : Bytes) (p : Part) (steps : reached f p) (bad : ¬ numeric f p) :
    outcome f noneFields := by
  unfold reached readPair Decimal.result at steps
  rw [ite_eq_right bad] at steps
  exact (prepend steps (reject f p))

theorem progressPair (f : Bytes) (k : Link) (steps : reached f (src k))
    (ok : numeric f (src k)) : reached f (dest k) :=
  runsToV2_trans steps (runsToV2_trans (storePair f _ ok) (chain f k))

abbrev shape (f : Bytes) := separator (f 8) ∧ yearDigits f ∧ ∀ p, numeric f p

theorem evaluate (f : Bytes) :
    (shape f ∧ outcome f (someFields f)) ∨ (¬ shape f ∧ outcome f noneFields) := by
  by_cases h : separator (f 8)
  · by_cases y : yearDigits f
    · have m : reached f .month := thirdPair f h y
      by_cases hm : numeric f .month
      · have d := progressPair f .day m hm
        by_cases hd : numeric f .day
        · have hr := progressPair f .hour d hd
          by_cases hh : numeric f .hour
          · have mi := progressPair f .minute hr hh
            by_cases hi : numeric f .minute
            · have s := progressPair f .second mi hi
              by_cases hs : numeric f .second
              · have ok : ∀ p, numeric f p := by
                  intro p
                  cases p <;> assumption
                exact .inl ⟨⟨h,y,ok⟩,(prepend s
                  (prepend (storePair f .second hs) (assemble f ok)))⟩
              · exact .inr ⟨fun a => hs (a.2.2 _),failed f .second s hs⟩
            · exact .inr ⟨fun a => hi (a.2.2 _),failed f .minute mi hi⟩
          · exact .inr ⟨fun a => hh (a.2.2 _),failed f .hour hr hh⟩
        · exact .inr ⟨fun a => hd (a.2.2 _),failed f .day d hd⟩
      · exact .inr ⟨fun a => hm (a.2.2 _),failed f .month m hm⟩
    · exact .inr ⟨fun a => y a.2.1,badYear f y⟩
  · exact .inr ⟨fun a => h a.1,badSeparator f h⟩

/-- Append an uppercase Z only to reuse the UTC grammar's lexical part.
    This does not resolve the local date-time as UTC. -/
abbrev reference (f : Bytes) := BasicUTC.lexical ((List.ofFn f).map Fin.val ++ [90])

def encode : Option DateTime.Fields → Val
  | none => noneFields
  | some ((y,m,d),h,i,s) => .adtVal 1 (.tuple [.tuple [Mir.val y,Decimal.byte m,
      Decimal.byte d,Decimal.byte h.toNat,Decimal.byte i.toNat,Decimal.byte s.toNat]])

theorem executeFields (f : Bytes) : outcome f (encode (reference f)) := by
  let test := fun (i : Fin 15) => BasicUTC.digit (f i)
  let ok := test 0 ∧ test 1 ∧ test 2 ∧ test 3 ∧ test 4 ∧ test 5 ∧ test 6 ∧ test 7 ∧
    separator (f 8) ∧ test 9 ∧ test 10 ∧ test 11 ∧ test 12 ∧ test 13 ∧ test 14 ∧
    ((90 : Nat) = 90 ∨ 90 = 122)
  have iff : shape f ↔ ok := by
    constructor
    · rintro ⟨h,⟨a,b⟩,r⟩
      exact ⟨a.1,a.2,b.1,b.2,(r .month).1,(r .month).2,(r .day).1,(r .day).2,h,
        (r .hour).1,(r .hour).2,(r .minute).1,(r .minute).2,(r .second).1,(r .second).2,.inl rfl⟩
    · rintro ⟨a,b,c,d,e,g,i,j,h,k,l,m,n,p,q,_⟩
      refine ⟨h,⟨⟨a,b⟩,⟨c,d⟩⟩,?_⟩
      intro part
      cases part
      · exact ⟨e,g⟩
      · exact ⟨i,j⟩
      · exact ⟨k,l⟩
      · exact ⟨m,n⟩
      · exact ⟨p,q⟩
  change outcome f (encode (BasicUTC.lexical [(f 0).val,(f 1).val,(f 2).val,(f 3).val,
    (f 4).val,(f 5).val,(f 6).val,(f 7).val,(f 8).val,(f 9).val,(f 10).val,(f 11).val,
    (f 12).val,(f 13).val,(f 14).val,90]))
  rw [BasicUTC.lexical.eq_1]
  rcases evaluate f with ⟨yes,run⟩ | ⟨no,run⟩
  · split
    · exact run
    · rename_i bad
      exact False.elim (bad (iff.mp yes))
  · split
    · rename_i good
      exact False.elim (no (iff.mpr good))
    · exact run

omit mode in
theorem localFields (f : Bytes) :
    WellFormedV2 (@prog .direct) (query f) ∧
    ∀ o, BehaviorV2 (@prog .direct) (query f) o ↔
      o = .returned ⟨encode (reference f),⟨[]⟩⟩ := by
  have run : RunsV2 (@prog .direct) (fun o => o = .returned ⟨encode (reference f),⟨[]⟩⟩)
      (@state .direct f 0 0) := @executeFields .direct f
  obtain ⟨safe,ret⟩ := wellFormed_and_behaviorV2_of_runsV2 (entry f) run
  refine ⟨safe, fun _ => ⟨behaviorV2_eq_of_runsV2 (entry f) run,?_⟩⟩
  rintro rfl
  exact ret

#print axioms localFields
#print axioms executeFields
end
end Occura.Field
