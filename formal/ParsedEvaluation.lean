import StartRule
import Horizon

namespace Occura.ParsedEvaluation
open StartRule RawRule PartScan Candidates Normalization

def axis (p : ClockSelector.Part) : Tag :=
  match p with
  | .hour => .hour
  | .minute => .minute
  | .second => .second

def radix (p : ClockSelector.Part) : Int := if p = .hour then 24 else 60

theorem item_range (p : ClockSelector.Part) (tokens : List Bytes) (ns : List Nat)
    (ok : tokens.mapM (RuleDecoder.clockItem false p) = Except.ok ns) :
    ∀ n ∈ ns, (n : Int) < radix p := by
  induction tokens generalizing ns with
  | nil => change Except.ok [] = (Except.ok ns : Except RuleDecoder.Issue _) at ok; cases ok; simp
  | cons t ts ih =>
    rw [List.mapM_cons] at ok
    cases h : RuleDecoder.clockItem false p t with
    | error e => rw [h] at ok; cases ok
    | ok n =>
      cases ht : ts.mapM (RuleDecoder.clockItem false p) with
      | error e => rw [h,ht] at ok; cases ok
      | ok rest =>
        rw [h,ht] at ok
        change Except.ok (n :: rest) = (Except.ok ns : Except RuleDecoder.Issue _) at ok
        cases ok
        refine List.forall_mem_cons.mpr ⟨?_,ih rest ht⟩
        have spec := (RuleDecoder.clock_exact _ _ _ _).mp h
        cases p <;> simp [ClockSelector.limit,radix] at spec ⊢ <;> omega

theorem valid_axis (b : RuleShape.Basis) (seed : Int) (text : Bytes) (r : Input)
    (h : ready b seed text r) (p : ClockSelector.Part) :
    ∀ x ∈ (match p with
      | .hour => r.fields.hours
      | .minute => r.fields.minutes
      | .second => r.fields.seconds), 0 ≤ x ∧ x < radix p := by
  by_cases date : b = .date
  · subst b
    obtain ⟨a,c,d⟩ := date_fields _ _ _ h
    cases p <;> simp [a,c,d]
  obtain ⟨bound,f,ok,_,rfl⟩ := h
  have eq : (match p with
      | .hour => (selectors bound.parts f).hours
      | .minute => (selectors bound.parts f).minutes
      | .second => (selectors bound.parts f).seconds) = numbers bound.parts (axis p) := by
    cases p <;> rfl
  simp only [prepare,eq,numbers]
  cases e : bound.parts.lookup (axis p) with
  | none => simp
  | some v =>
    obtain ⟨bs,hv⟩ := supplied _ _ _ _ ok _ _ e
    have decode : RuleDecoder.clockList false p bs = .ok v := by
      cases p <;> simpa [axis,RuleDecoder.value,beq_eq_false_iff_ne.mpr date] using hv
    unfold RuleDecoder.clockList at decode
    cases hm : (bs.splitOn 44).mapM (RuleDecoder.clockItem false p) with
    | error err => simp [hm,Except.map] at decode
    | ok ns =>
      simp [hm,Except.map] at decode
      subst v
      intro x mem
      obtain ⟨n,hn,rfl⟩ := List.mem_map.mp mem
      exact ⟨Int.natCast_nonneg _,item_range _ _ _ hm n hn⟩

/-- Independent normalization by finite domain enumeration. -/
def normalize (xs : List Int) (n : Nat) :=
  ((List.range n).map Int.ofNat).filter (fun x => xs.contains x)

theorem clean (xs : List Int) (n : Nat) :
    Fields.clean (normalize xs n) n := by
  constructor
  · apply List.Pairwise.filter
    rw [List.pairwise_map]
    exact List.pairwise_lt_range.imp (by intro x y h; exact Int.ofNat_lt.mpr h)
  · intro x hx
    obtain ⟨i,hi,rfl⟩ := List.mem_map.mp (List.mem_filter.mp hx).1
    exact ⟨Int.natCast_nonneg _,Int.ofNat_lt.mpr (List.mem_range.mp hi)⟩

theorem unchanged (xs : List Int) (n : Nat) (ok : ∀ x ∈ xs, 0 ≤ x ∧ x < n) :
    same xs (normalize xs n) := by
  intro x
  simp only [normalize,List.mem_filter,List.mem_map,List.mem_range,List.contains_iff_mem]
  exact ⟨fun hx => ⟨⟨x.toNat,by have := ok x hx; omega,Int.toNat_of_nonneg (ok x hx).1⟩,hx⟩,And.right⟩

def indexedFields (r : Input) : Selectors :=
  { r.fields with
    hours := normalize r.fields.hours 24
    minutes := normalize r.fields.minutes 60
    seconds := normalize r.fields.seconds 60 }

theorem equivalent (b : RuleShape.Basis) (seed : Int) (text : Bytes) (r : Input)
    (h : ready b seed text r) : Equivalent r.fields (indexedFields r) :=
  ⟨rfl,rfl,fun _ => Iff.rfl,fun _ => Iff.rfl,fun _ => Iff.rfl,fun _ => Iff.rfl,
    fun _ => Iff.rfl,unchanged _ 24 (valid_axis _ _ _ _ h .hour),
    unchanged _ 60 (valid_axis _ _ _ _ h .minute),unchanged _ 60 (valid_axis _ _ _ _ h .second)⟩

structure Context where
  resolve : Int → List Int
  additions : List Int
  exclusions : List Int

noncomputable def reference (r : Input) (c : Context) (n : Nat) :=
  expand r.fields (base r c.resolve c.additions c.exclusions) r.interval n

noncomputable def indexed (r : Input) (c : Context) (n : Nat) :=
  Clipping.expandIndexed (indexedFields r) (base r c.resolve c.additions c.exclusions) r.interval n

theorem replacement (b : RuleShape.Basis) (seed : Int) (text : Bytes) (r : Input)
    (h : ready b seed text r) (hs : 0 ≤ seed) (c : Context) (n : Nat) :
    indexed r c n = reference r c n := by
  have low : 0 ≤ r.seed := by
    obtain ⟨_,_,_,_,rfl⟩ := h
    exact hs
  unfold indexed reference
  rw [Clipping.replacement _ _ _ _ low (interval _ _ _ _ h).1
    (clean _ 24) (clean _ 60) (clean _ 60)]
  have eq := funext (period_same (equivalent _ _ _ _ h) r.seed r.interval)
  simp only [expand,base,eq]

/-- A stable reference set over all supported civil years. This is a
    mathematical bound, not a proposed search strategy. -/
noncomputable def full (r : Input) (c : Context) :=
  reference r c (Horizon.count r.fields.freq)

theorem complete (b : RuleShape.Basis) (seed : Int) (text : Bytes) (r : Input)
    (h : accepted b seed text r) (hs : 0 ≤ seed ∧ seed < 315537897600)
    (c : Context) (n : Nat) (late : Horizon.count r.fields.freq ≤ n) :
    Denotation.evaluate (indexed r c n) = Denotation.evaluate (full r c) := by
  rw [replacement _ _ _ _ h.1 hs.1]
  have domain : 0 ≤ r.seed ∧ r.seed < 315537897600 := by
    obtain ⟨_,_,_,_,rfl⟩ := h.1
    exact hs
  exact Horizon.results _ _ _ domain (interval _ _ _ _ h.1).1 _ _ (Nat.le_refl _) late

theorem queries (b : RuleShape.Basis) (seed : Int) (text : Bytes) (r : Input)
    (h : accepted b seed text r) (hs : 0 ≤ seed ∧ seed < 315537897600)
    (c : Context) (n : Nat) (late : Horizon.count r.fields.freq ≤ n)
    (lo hi cursor : Int) (size : Nat) :
    let plan := indexed r c n
    let spec := full r c
    (Denotation.evaluate plan).Pairwise (· < ·) ∧
    (Query.collect plan (Query.window cursor (cursor+1)) 1 ≠ [] ↔ Denotation.denotes spec cursor) ∧
    Optimization.answers (Denotation.denotes spec) cursor
      (Query.collect plan (fun x => decide (cursor < x)) 1).head? ∧
    Query.query plan lo hi size =
      Page.page size ((Denotation.evaluate spec).filter (Query.window lo hi)) := by
  intro plan spec
  have eq : Denotation.evaluate plan = Denotation.evaluate spec :=
    complete _ _ _ _ h hs c n late
  have den : Denotation.denotes plan = Denotation.denotes spec := by
    funext t
    exact propext (by rw [← Denotation.exact_set,← Denotation.exact_set,eq])
  rw [← den,Query.page,eq]
  exact ⟨Denotation.ordered _,Query.matches_tick _ _,Query.next _ _,rfl⟩

end Occura.ParsedEvaluation
