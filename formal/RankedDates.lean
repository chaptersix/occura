import ParsedRank

namespace Occura.RankedDates
open RawRule ParsedRank ParsedEvaluation Denotation Pagination

/-- Values of already unfolded UTC properties, after parameter checking.
    Keep all occurrences of each property in source order. -/
def items (lines : List Bytes) := lines.flatMap (fun line => line.splitOn 44)

def readTick (bs : Bytes) : Option Int :=
  match BasicUTC.parse bs with
  | some (.accepted t) => some t
  | _ => none

def spells (bs : Bytes) (t : Int) :=
  Clock.domain t ∧ ∃ a z, BasicUTC.letters a z ∧ bs = BasicUTC.spelling (Clock.parts t) a z

theorem tick_exact (bs : Bytes) (t : Int) : readTick bs = some t ↔ spells bs t := by
  unfold spells
  rw [← BasicUTC.exactUTC]
  unfold readTick
  cases BasicUTC.parse bs with
  | none => simp
  | some o => cases o <;> simp

/-- Pair the source spellings with their ticks before any set operations. -/
inductive Reads : List Bytes → List Int → Prop
  | nil : Reads [] []
  | cons {b bs t ts} : spells b t → Reads bs ts → Reads (b :: bs) (t :: ts)

theorem read_exact (bs : List Bytes) (ts : List Int) :
    bs.mapM readTick = some ts ↔ Reads bs ts := by
  induction bs generalizing ts with
  | nil =>
    cases ts <;> constructor <;> intro h <;> first | constructor | cases h
  | cons b bs ih =>
    rw [List.mapM_cons]
    constructor
    · intro h
      cases e : readTick b <;> cases f : bs.mapM readTick <;>
        simp [e,f,Option.bind] at h
      subst ts
      exact .cons ((tick_exact _ _).mp e) ((ih _).mp f)
    · intro h
      cases h with
      | cons head tail => simp [(tick_exact _ _).mpr head,(ih _).mpr tail]

/-- Insert into two ordered sets, then retain only surviving additions. -/
def removed (drop : List Int) := materialize [] drop []
def extra (add drop : List Int) :=
  (materialize [] add []).filter (fun t => !(removed drop).contains t)

theorem retained (add drop : List Int) :
    extra add drop = materialize [] add drop := by
  have l : (extra add drop).Pairwise (· < ·) := (materialize_strict _ _ _).filter _
  have r := materialize_strict [] add drop
  apply List.Perm.eq_of_pairwise (fun _ _ _ _ _ _ => by omega) l r
  apply (List.perm_ext_iff_of_nodup (l.imp (fun h => Int.ne_of_lt h))
    (r.imp (fun h => Int.ne_of_lt h))).mpr
  intro t
  simp [extra,removed,materialize_exact]

theorem merged (r : StartRule.Input) (add drop : List Int) :
    evaluate (full r (utc (extra add drop) (removed drop))) =
      evaluate (full r (utc add drop)) := by
  rw [retained]
  have l := ordered (full r (utc (materialize [] add drop) (removed drop)))
  have u := ordered (full r (utc add drop))
  apply List.Perm.eq_of_pairwise (fun _ _ _ _ _ _ => by omega) l u
  apply (List.perm_ext_iff_of_nodup (l.imp (fun h => Int.ne_of_lt h))
    (u.imp (fun h => Int.ne_of_lt h))).mpr
  intro t
  rw [exact_set,exact_set,denotes,denotes]
  change (generated (groups (full r (utc add drop))) (limit (full r (utc add drop))) t ∨
    t ∈ materialize [] add drop) ∧ t ∉ removed drop ↔
    (generated (groups (full r (utc add drop))) (limit (full r (utc add drop))) t ∨
    t ∈ add) ∧ t ∉ drop
  simp only [removed,materialize_exact,List.not_mem_nil]
  grind

structure Source where
  start : Bytes
  rule : Bytes
  rdates : List Bytes
  exdates : List Bytes

def decode (s : Source) := do
  let seed ← readTick s.start
  let add ← (items s.rdates).mapM readTick
  let drop ← (items s.exdates).mapM readTick
  return (seed,add,drop)

theorem decode_exact (s : Source) (seed : Int) (add drop : List Int) :
    decode s = some (seed,add,drop) ↔
      spells s.start seed ∧ Reads (items s.rdates) add ∧ Reads (items s.exdates) drop := by
  rw [← tick_exact,← read_exact,← read_exact]
  simp [decode,Option.bind_eq_some_iff]
  grind

noncomputable def compiled (r : StartRule.Input) (add drop : List Int) (hi lo : Int) (size : Nat) :=
  visit r (extra add drop) (removed drop) hi lo size

/-- Each preloaded date costs exactly one debit. Neither duplicates nor
    excluded dates take a slot. RRULE UNTIL does not truncate this range. -/
theorem preload_exact (r : StartRule.Input) (add drop : List Int) (hi lo : Int) (size : Nat) :
    (compiled r add drop hi lo size).initial =
      ((extra add drop).filter (Query.window lo hi)).take (size+1) := by
  change ((materialize [] (extra add drop) (removed drop)).filter
    (Query.window lo hi)).take (size+1) = _
  have idem : materialize [] (extra add drop) (removed drop) = extra add drop := by
    rw [retained]
    have l := materialize_strict [] (materialize [] add drop) (removed drop)
    have u := materialize_strict [] add drop
    apply List.Perm.eq_of_pairwise (fun _ _ _ _ _ _ => by omega) l u
    apply (List.perm_ext_iff_of_nodup (l.imp (fun h => Int.ne_of_lt h))
      (u.imp (fun h => Int.ne_of_lt h))).mpr
    intro t
    simp [removed,materialize_exact]
  rw [idem]

/-- Keep duplicate explicit dates in the reference. Only the traversal
    sees the compiled sets. A failed request never advances the cursor. -/
theorem pages (s : Source) (seed : Int) (add drop : List Int) (r : StartRule.Input)
    (decoded : decode s = some (seed,add,drop))
    (parsed : StartRule.accepted .utc seed s.rule r)
    (fixed : 0 < Ranked.width r.fields.freq) (dispatch : plain (indexedFields r) = true)
    (hi lo : Int) (endOk : hi ≤ 315537897600) (calls : List Request)
    (valid : ∀ q ∈ calls, 0 < q.size) (ys : List Int) :
    let xs := (evaluate (full r (utc add drop))).filter (Query.window lo hi)
    run (fun lower q => (compiled r add drop hi lower q.size).fetch q.work) lo calls = some ys ↔
      covers (fun lower size => (compiled r add drop hi lower size).cost) lo xs calls ∧ ys = xs := by
  have domain := ((decode_exact _ _ _ _).mp decoded).1.1
  have p : Plan r := ⟨seed,s.rule,parsed,domain,fixed,dispatch⟩
  have h := parsed_pages p (extra add drop) (removed drop) hi lo endOk calls valid ys
  rw [merged] at h
  exact h

/-- The work threshold includes only the surviving prefix of RDATEs
    plus visits made with that prefix already in the accumulator. -/
theorem budget (p : Plan r) (add drop : List Int) (hi lo : Int) (endOk : hi ≤ 315537897600)
    (q : Request) :
    let t := compiled r add drop hi lo q.size
    let init := ((extra add drop).filter (Query.window lo hi)).take (q.size+1)
    let cost := init.length + (Debit.trace t.context t.stream t.remaining init).length
    t.fetch q.work = if q.work < cost then .budget
      else .done (((evaluate (full r (utc add drop))).filter (Query.window lo hi)).take (q.size+1)) := by
  intro t init cost
  have eq : t.initial = init := preload_exact r add drop hi lo q.size
  have threshold : t.cost = cost := by
    unfold Traversal.cost
    rw [eq]
  have h := parsed_contract p (extra add drop) (removed drop) hi endOk lo q
  rw [Query.bounded,merged] at h
  rw [← threshold]
  exact h

end Occura.RankedDates
