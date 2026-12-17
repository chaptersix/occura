import PositionRank
import Positions

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.PositionUnit
noncomputable section
open PositionRank
open ParserFrame (put empty dead advance assign)
set_option maxRecDepth 12288
set_option maxHeartbeats 1200000

abbrev ut := MirTy.int .isize false
abbrev st := MirTy.int .i16 true
def sizeBits (n : Int) : ScalarVal := ⟨.isize,false,truncateBits .isize (bvOfInt 128 n)⟩
def posBits (p : Int) : ScalarVal := ⟨.i16,true,truncateBits .i16 (bvOfInt 128 p)⟩
abbrev size (n : Int) := Val.scalar (sizeBits n)
abbrev pos (p : Int) := Val.scalar (posBits p)
abbrev query (n p : Int) : Query := {args := [size n,pos p]}
abbrev base (n p : Int) := initLocalsLoop body [size n,pos p] 0 body.locals

theorem sizeOk (n : Int) : checkValV2 (size n) ut = true :=
  checkValV2_int_iff.mpr ⟨_,rfl,truncateBits_idem _ _⟩

theorem posOk (p : Int) : checkValV2 (pos p) st = true :=
  checkValV2_int_iff.mpr ⟨_,rfl,truncateBits_idem _ _⟩

theorem entry (n p : Int) :
    initStateV2 prog (query n p) = .ok (pc 0 0 (base n p)) := by
  have hc : checkArgsMatchV2 [size n,pos p] [ut,st] = true :=
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,sizeOk _,
    checkArgsMatchV2_cons_iff.mpr ⟨_,_,rfl,posOk _,rfl⟩⟩
  exact initStateV2_ok_of (p := prog) (q := query n p)
    (body := body) rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl rfl hc rfl rfl

theorem decodeSize (x : Int) (hx : 0 ≤ x ∧ x ≤ 31622400) : decodeScalar (sizeBits x) = x := by
  unfold sizeBits
  cases x with
  | ofNat n =>
    change 0 ≤ (n : Int) ∧ (n : Int) ≤ 31622400 at hx
    rw [decodeScalar_unsigned,truncateBits_bvOfInt_ofNat_toNat]
    change (((n % 18446744073709551616) % 18446744073709551616 : Nat) : Int) = (n : Int)
    omega
  | negSucc n => omega

theorem decodePos (x : Int) (hx : -366 ≤ x ∧ x ≤ 366) : decodeScalar (posBits x) = x := by
  unfold posBits
  cases x with
  | ofNat n =>
    change -366 ≤ (n : Int) ∧ (n : Int) ≤ 366 at hx
    rw [decodeScalar_signed_of_lt_half, truncateBits_bvOfInt_ofNat_toNat]
    · change ((n % 65536 : Nat) : Int) = (n : Int)
      omega
    · rw [truncateBits_bvOfInt_ofNat_toNat]
      change n % 65536 < 32768
      omega
  | negSucc n =>
    rw [decodeScalar_signed_of_ge_half, truncateBits_bvOfInt_negSucc_toNat]
    · change Int.negSucc (65536 - (65536 - (n % 65536 + 1)) - 1) = _
      omega
    · rw [truncateBits_bvOfInt_negSucc_toNat]
      change 32768 ≤ 65536 - (n % 65536 + 1)
      omega
    · rw [truncateBits_bvOfInt_negSucc_toNat]
      change 65536 - (n % 65536 + 1) < 65536
      omega

theorem widen (n p : Int) (hn : 0 ≤ n ∧ n ≤ 31622400) (hp : -366 ≤ p ∧ p ≤ 366) :
    To (pc 0 0 (base n p)) (pc 0 13 (start (size n) (pos p) n p)) := by
  let t := ((base n p).set 3 empty).set 4 empty
  let u := ((((t.set 3 (slot n)).set 4 dead).set 5 empty).set 6 empty)
  refine advance 2 (pc 0 2 t) rfl ?_
  refine assign (body := body) (old := none) (ty := ut) (dst := 4) (mid := t)
    (final := t.set 4 (put (size n))) rfl (.use (copy 1)) (size n) (sizeOk _) rfl rfl rfl rfl rfl rfl ?_
  refine assign (body := body) (old := none) (ty := ty) (dst := 3) (mid := t)
    (final := t.set 3 (slot n)) rfl (.cast .intToInt (.move ⟨4,[]⟩) ty)
    (Wide.val n) (valid _) rfl rfl ?_ rfl rfl rfl ?_
  · have eq : BitVec.ofNat 128 (truncateBits .isize (sizeBits n).bits).toNat = bvOfInt 128 n := by
      unfold sizeBits
      rw [truncateBits_idem,BitVec.ofNat_toNat]
      apply truncateBits_of_toNat_lt
      cases n with
      | negSucc m => omega
      | ofNat m =>
        change 0 ≤ (m : Int) ∧ (m : Int) ≤ 31622400 at hn
        rw [bvOfInt_ofNat_toNat]
        change m % 2^128 < 2^64
        omega
    unfold Wide.val Wide.scalar
    rw [← eq]
    rfl
  refine advance 3 (pc 0 7 u) rfl ?_
  refine assign (body := body) (old := none) (ty := st) (dst := 6) (mid := u)
    (final := u.set 6 (put (pos p))) rfl (.use (copy 2)) (pos p) (posOk _) rfl rfl rfl rfl rfl rfl ?_
  refine assign (body := body) (old := none) (ty := ty) (dst := 5) (mid := u)
    (final := u.set 5 (slot p)) rfl (.cast .intToInt (.move ⟨6,[]⟩) ty)
    (Wide.val p) (valid _) rfl rfl ?_ rfl rfl rfl ?_
  · have eq : BitVec.ofNat 128 (bvOfInt 128 (decodeScalar (posBits p))).toNat = bvOfInt 128 p := by
      rw [decodePos p hp,BitVec.ofNat_toNat]
      rfl
    unfold Wide.val Wide.scalar
    rw [← eq]
    rfl
  exact advance 4 _ rfl (.refl _)

abbrev done (n p : Int) (v : Val) := pc 11 5 ((base n p).set 0 (put v))

theorem emit (n p j : Int) (hj : Wide.fits j) :
    To (pc 7 0 ((upper (size n) (pos p) n p j true).set 17 empty))
       (done n p (.optionVal (some (size j)))) := by
  let t := ((tested (size n) (pos p) n p j).set 17 empty).set 20 empty
  let u := t.set 21 empty
  refine advance 4 (pc 7 4 u) rfl ?_
  refine assign (body := body) (old := none) (ty := ty) (dst := 21) (mid := u)
    (final := u.set 21 (slot j)) rfl (.use (copy 7)) (Wide.val j) (valid _) rfl rfl rfl rfl rfl rfl ?_
  refine assign (body := body) (old := none) (ty := ut) (dst := 20) (mid := u)
    (final := u.set 20 (put (size j))) rfl (.cast .intToInt (.move ⟨21,[]⟩) ut)
    (size j) (sizeOk _) rfl rfl ?_ rfl rfl rfl ?_
  · have eq : BitVec.ofNat 128 (bvOfInt 128 (decodeScalar (Wide.scalar j))).toNat = bvOfInt 128 j := by
      rw [Wide.decode j hj,BitVec.ofNat_toNat]
      rfl
    unfold size sizeBits
    rw [← eq]
    rfl
  refine advance 1 (pc 7 7 (t.set 20 (put (size j)))) rfl ?_
  refine assign (body := body) (old := none) (ty := .option ut) (dst := 0) (mid := t)
    (final := t.set 0 (put (.optionVal (some (size j))))) rfl
    (.aggregateOption 1 ut (some (.move ⟨20,[]⟩))) (.optionVal (some (size j))) (sizeOk _)
    rfl rfl ?_ rfl rfl rfl ?_
  · change (if false || !checkValV2 (size j) ut then
      Except.error FaultKind.unsupported else .ok (Val.optionVal (some (size j)),t,entryMemory)) = _
    rw [sizeOk]
    rfl
  exact advance 7 _ rfl (.refl _)

theorem reject (n p j : Int) :
    let t := tested (size n) (pos p) n p j
    To (pc 10 0 (if 0 ≤ j then t.set 17 empty else t))
       (done n p (.optionVal none)) := by
  dsimp only
  split <;> exact advance 7 _ rfl (.refl _)

def result (n p : Int) := if p ≠ 0 ∧ -n ≤ p ∧ p ≤ n then
  Val.optionVal (some (size (Periods.index p n))) else Val.optionVal none

theorem execution (n p : Int) (hn : 0 ≤ n ∧ n ≤ 31622400) (hp : -366 ≤ p ∧ p ≤ 366) :
    WellFormedV2 prog (query n p) ∧ ∀ o, BehaviorV2 prog (query n p) o ↔
      o = .returned ⟨result n p,⟨[]⟩⟩ := by
  have path : To (pc 0 0 (base n p)) (done n p (result n p)) := by
    apply runsToV2_trans (widen n p hn hp)
    apply runsToV2_trans (decision _ _ n p hn hp)
    unfold result
    split
    · exact emit _ _ _ (by unfold Wide.fits Periods.index; split <;> omega)
    · exact reject _ _ _
  have run : RunsV2 prog (fun o => o = .returned ⟨result n p,⟨[]⟩⟩)
      (pc 0 0 (base n p)) := by
    apply runsToV2_runsV2 path
    exact runsV2_done (out := .returned ⟨result n p,⟨[]⟩⟩)
      (evalStepV2_return_entry_ok (p := prog) (body := body)
        (bb := body.basicBlocks.get ⟨11,by decide⟩) (defId := 0) (b := 11) (i := 5)
        (l := (base n p).set 0 (put (result n p))) (retTy := .option ut)
        rfl rfl rfl rfl rfl rfl rfl rfl rfl (by unfold result; split <;> rfl) (by unfold result; split <;> rfl) (by unfold result; split <;> rfl)) rfl
  obtain ⟨safe,ret⟩ := wellFormed_and_behaviorV2_of_runsV2 (entry n p) run
  refine ⟨safe,fun _ => ⟨behaviorV2_eq_of_runsV2 (entry n p) run,?_⟩⟩
  rintro rfl
  exact ret

def decode : Val → Option Nat
  | .optionVal (some (.scalar s)) => some (decodeScalar s).toNat
  | _ => none

theorem membership (n : Nat) (p : Int) (hn : n ≤ 31622400) (i : Nat) :
    decode (result n p) = some i ↔
      i < n ∧ Periods.selects p i ((n : Int)-1-i) := by
  unfold result
  split
  · rename_i h
    have bound := (Periods.in_bounds p n (by omega)).mpr h
    simp only [decode,decodeSize _ ⟨bound.1,by omega⟩,Option.some.injEq]
    unfold Periods.index Periods.selects at *
    split at * <;> omega
  · simp [decode]
    unfold Periods.selects
    omega

/-- Replace each call with its observed return, without assuming that
    the caller invokes the helper correctly or normalizes its vector. -/
theorem assembled (n : Nat) (hn : n ≤ 31622400) (ps : List Int)
    (domain : ∀ p ∈ ps, -366 ≤ p ∧ p ≤ 366)
    (outputs : Int → Val)
    (calls : ∀ p ∈ ps, BehaviorV2 prog (query n p) (.returned ⟨outputs p,⟨[]⟩⟩))
    (stored : List Nat) (strict : stored.Pairwise (· < ·))
    (preserve : ∀ i, i ∈ stored ↔ i ∈ ps.filterMap (fun p => decode (outputs p))) :
    Positions.ranks n ps stored = Periods.enumerate n ps 0 n (fun _ => false) := by
  refine Positions.assembled n ps (fun p => decode (outputs p)) ?_ stored strict preserve
  intro p hp
  have obs := ((execution n p (by omega) (domain p hp)).2 _).mp (calls p hp)
  have eq : outputs p = result n p := by injection obs with e; injection e
  rw [eq]
  exact ⟨fun i h => ((membership n p hn i).mp h).1,
    fun i hi => (membership n p hn i).trans (and_iff_right hi)⟩

/-- Abstract only the standard library's sort and deduplication contracts.
    Each filterMap result is the unique outcome of the captured helper. -/
theorem collection (n : Nat) (hn : n ≤ 31622400) (ps : List Int)
    (domain : ∀ p ∈ ps, -366 ≤ p ∧ p ≤ 366)
    (normalize : List Nat → List Nat)
    (strict : ∀ xs, (normalize xs).Pairwise (· < ·))
    (preserve : ∀ xs i, i ∈ normalize xs ↔ i ∈ xs) :
    let stored := if ps = [] then [] else
      normalize (ps.filterMap (fun p => decode (result n p)))
    Positions.ranks n ps stored = Periods.enumerate n ps 0 n (fun _ => false) := by
  dsimp only
  apply assembled n hn ps domain (result n)
  · intro p hp
    exact ((execution n p (by omega) (domain p hp)).2 _).mpr rfl
  · split
    · exact List.Pairwise.nil
    · exact strict _
  · intro i
    split
    · rename_i h
      simp [h]
    · exact preserve _ _

/-- The complete positioned civil list, before resolution or clipping to
    the query. The day predicate and sort contract are supplied separately. -/
theorem civil (r : Candidates.Selectors) (seed step : Int) (k : Nat)
    (hs : 0 ≤ seed) (hp : 0 < step)
    (hours : Fields.clean r.hours 24) (minutes : Fields.clean r.minutes 60)
    (seconds : Fields.clean r.seconds 60)
    (hn : (Clipping.indexed r seed step k).length ≤ 31622400)
    (ps : List Int) (domain : ∀ p ∈ ps, -366 ≤ p ∧ p ≤ 366)
    (normalize : List Nat → List Nat)
    (strict : ∀ xs, (normalize xs).Pairwise (· < ·))
    (preserve : ∀ xs i, i ∈ normalize xs ↔ i ∈ xs) :
    let xs := Clipping.indexed r seed step k
    let stored := if ps = [] then [] else
      normalize (ps.filterMap (fun p => decode (result xs.length p)))
    (Positions.ranks xs.length ps stored).filterMap (fun j => xs[j]?) =
      Denotation.select ps (Candidates.period r seed step k) := by
  dsimp only
  rw [collection _ hn ps domain normalize strict preserve,
      Clipping.exact r seed step k hs hp hours minutes seconds]
  rfl

end
end Occura.PositionUnit

#print axioms Occura.PositionUnit.execution
#print axioms Occura.PositionUnit.membership
#print axioms Occura.PositionUnit.assembled
#print axioms Occura.PositionUnit.collection
#print axioms Occura.PositionUnit.civil
