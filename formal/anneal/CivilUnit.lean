import DateReturn

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Conversion
noncomputable section
set_option maxRecDepth 16384

theorem byteExact (n : Nat) (hn : n < 256) :
    decodeScalar ⟨.i8,false,BitVec.ofNat 128 n⟩ = n := by
  rw [decodeScalar_unsigned, BitVec.toNat_ofNat]
  change (((n % 2^128) % 256 : Nat) : Int) = n
  omega

/-- The decoded fields are mathematical values, without modular aliasing.
    Caller memory is empty at both entry and normal return. -/
def exactDate (day y : Int) (m d : Nat) :=
  let q : Query := {args := [Wide.val day]}
  WellFormedV2 prog q ∧
  (∀ o, BehaviorV2 prog q o ↔ o = .returned ⟨dateVal day y m d,⟨[]⟩⟩) ∧
  decodeScalar (Mir.scalar y) = y ∧
  decodeScalar ⟨.i8,false,BitVec.ofNat 128 m⟩ = m ∧
  decodeScalar ⟨.i8,false,BitVec.ofNat 128 d⟩ = d ∧
  decodeScalar (Wide.scalar day) = day ∧
  Civil.supported y m d ∧ Civil.ordinal y m d = day

/-- Coverage of every day index from 0001-01-01 through 9999-12-31. -/
theorem date (day : Int) (lo : 0 ≤ day) (hi : day < 3652059) :
    let (y,m,d) := Civil.civil day
    exactDate day y m d := by
  obtain ⟨start, loop⟩ := monthLoop day lo hi
  have dec := Civil.decode_day day lo hi
  cases eq : Civil.civil day with
  | mk y md =>
    obtain ⟨m,d⟩ := md
    rw [eq] at loop dec
    dsimp only at loop dec
    obtain ⟨supported, index⟩ := dec
    obtain ⟨lower, upper, hm, last, first, len⟩ := supported
    have h := possible y m ⟨hm,last⟩
    unfold isLength at h
    have mb : m < 256 := by omega
    have db : d < 256 := by omega
    have run := runsToV2_runsV2 loop (returnDate day y m d mb db)
    obtain ⟨safe, ret⟩ := wellFormed_and_behaviorV2_of_runsV2 start run
    refine ⟨safe, fun _ => ⟨behaviorV2_eq_of_runsV2 start run, ?_⟩,
      Mir.decode y (by unfold Mir.fits; omega), byteExact m mb, byteExact d db,
      Wide.decode day (by unfold Wide.fits; omega),
      ⟨lower,upper,hm,last,first,len⟩, index⟩
    rintro rfl
    exact ret

/-- Encoding with the independent ordinal function and decoding in the
    captured Rust entry returns every supported date exactly. -/
theorem ordinalToDate (y : Int) (m d : Nat) (valid : Civil.supported y m d) :
    exactDate (Civil.ordinal y m d) y m d := by
  obtain ⟨lo,hi,eq⟩ := Civil.encode_date valid
  have result := date _ lo hi
  rw [eq] at result
  exact result

#print axioms date
#print axioms ordinalToDate
end
end Occura.Conversion
