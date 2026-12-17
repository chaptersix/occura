import TickOps

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.Tick
noncomputable section
open ParserFrame (put empty dead assign advance)
open Wide (val fits)
set_option maxRecDepth 16384
set_option maxHeartbeats 1400000

/-- The parser's arithmetic only needs nonnegative day components and
    an in-domain sum. The final theorem supplies them from Gregorian dates. -/
def bounds (x : Input) :=
  0 ≤ x.jan ∧ 0 ≤ x.prior ∧ 1 ≤ x.day ∧ days x < 3652059 ∧ Clock.validTime x.h x.m x.s

abbrev first (x : Input) := inputs x ++
  [empty,empty,empty,empty,empty,empty,dead,empty,empty] ++ tail x
abbrev second (x : Input) := inputs x ++
  [empty,empty,slot (x.jan+x.prior),dead,dead,empty,empty,empty,empty] ++ tail x
abbrev third (x : Input) := inputs x ++
  [empty,slot (x.jan+x.prior+x.day),dead,dead,dead,empty,dead,empty,empty] ++ tail x
abbrev dateSlots (x : Input) := inputs x ++
  [slot (days x),dead,dead,dead,dead,empty,dead,empty,empty]
abbrev daySlots (x : Input) := dateSlots x ++
  [empty,empty,empty,empty,empty,dead,dead,empty,empty,dead,dead,empty,empty,dead,empty]

local macro "copyArg" c:ident source:num "toSlot" dest:num "inSlots" ls:term:max "valueOf" x:term:max : tactic =>
  `(tactic| refine assign (body := body) (old := none) (ty := ty) (dst := $dest) (mid := $ls)
    (final := List.set $ls $dest (slot $x)) (by cases ($c:ident) <;> rfl) (.use (copy $source)) (val $x) (valid _)
    rfl rfl rfl rfl rfl rfl ?_)

local macro "checkedOp" c:ident op:term:max a:term:max b:term:max "on" x:term:max y:term:max
    "giving" z:term:max "viaSlot" tmp:num "toSlot" dst:num "inSlots" ls:term:max : tactic =>
  `(tactic| refine operation (ctx := $c) (temp := $tmp) (dst := $dst) (x := $x) (y := $y) (z := $z)
    (final := List.set $ls $dst (slot $z)) $a $b $op (by simp)
    (by unfold fits; omega) (by unfold fits; omega) (by unfold fits; omega)
    rfl rfl rfl rfl rfl rfl rfl (by cases ($c:ident) <;> rfl) rfl rfl rfl rfl rfl rfl ?_)

theorem ordinal (ctx : Option FrameState) (x : Input) (ok : bounds x) :
    To ctx (state ctx 0 0 (initial x)) (state ctx 3 6 (daySlots x)) := by
  unfold bounds days at ok
  refine advance 4 (state ctx 0 4 ((first x).set 11 dead)) (by cases ctx <;> rfl) ?_
  copyArg ctx 1 toSlot 10 inSlots ((first x).set 11 dead) valueOf x.jan
  refine advance 1 (state ctx 0 6 ((first x).set 10 (slot x.jan))) (by cases ctx <;> rfl) ?_
  copyArg ctx 2 toSlot 11 inSlots ((first x).set 10 (slot x.jan)) valueOf x.prior
  let a := ((first x).set 10 (slot x.jan)).set 11 (slot x.prior)
  checkedOp ctx .addWithOverflow (copy 10) (copy 11) on x.jan x.prior
    giving (x.jan+x.prior) viaSlot 12 toSlot 9 inSlots a
  refine advance 3 (state ctx 1 4 (second x)) (by cases ctx <;> rfl) ?_
  copyArg ctx 3 toSlot 13 inSlots (second x) valueOf x.day
  checkedOp ctx .addWithOverflow (copy 9) (copy 13) on (x.jan+x.prior) x.day
    giving (x.jan+x.prior+x.day) viaSlot 14 toSlot 8 inSlots ((second x).set 13 (slot x.day))
  refine advance 2 (state ctx 2 3 (third x)) (by cases ctx <;> rfl) ?_
  checkedOp ctx .subWithOverflow (copy 8) (lit 1) on (x.jan+x.prior+x.day) 1
    giving (x.jan+x.prior+x.day-1) viaSlot 15 toSlot 7 inSlots (third x)
  exact advance 5 (state ctx 3 6 (daySlots x)) (by cases ctx <;> rfl) (.refl _)

abbrev midnight (x : Input) := days x * 86400
abbrev hours (x : Input) := midnight x + x.h * 3600
abbrev minutes (x : Input) := hours x + x.m * 60
abbrev hourSlots (x : Input) := dateSlots x ++
  [empty,empty,slot (midnight x),dead,empty,empty,empty,empty,empty,dead,dead,empty,empty,dead,empty]
abbrev plusHour (x : Input) := dateSlots x ++
  [empty,empty,slot (midnight x),dead,empty,slot (x.h*3600),dead,empty,empty,dead,dead,empty,empty,dead,empty]
abbrev minSlots (x : Input) := dateSlots x ++
  [empty,slot (hours x),dead,dead,empty,dead,dead,empty,empty,empty,empty,empty,empty,dead,empty]
abbrev plusMin (x : Input) := dateSlots x ++
  [empty,slot (hours x),dead,dead,empty,dead,dead,empty,empty,slot (x.m*60),dead,empty,empty,dead,empty]
abbrev secSlots (x : Input) := dateSlots x ++
  [slot (minutes x),dead,dead,dead,empty,dead,dead,empty,empty,dead,dead,empty,empty,empty,empty]
abbrev done (x : Input) := ((secSlots x).set 29 (slot x.s)).set 0 (slot (tick x))

theorem seconds (ctx : Option FrameState) (x : Input) (ok : bounds x) :
    To ctx (state ctx 3 6 (daySlots x)) (state ctx 9 1 (done x)) := by
  have low : 0 ≤ days x := by unfold bounds days at *; omega
  unfold bounds Clock.validTime at ok
  copyArg ctx 7 toSlot 19 inSlots (daySlots x) valueOf (days x)
  checkedOp ctx .mulWithOverflow (copy 19) (lit 86400) on (days x) 86400
    giving (days x * 86400) viaSlot 20 toSlot 18 inSlots ((daySlots x).set 19 (slot (days x)))
  refine advance 3 (state ctx 4 4 (hourSlots x)) (by cases ctx <;> rfl) ?_
  copyArg ctx 4 toSlot 22 inSlots (hourSlots x) valueOf x.h
  checkedOp ctx .mulWithOverflow (copy 22) (lit 3600) on x.h 3600
    giving (x.h * 3600) viaSlot 23 toSlot 21 inSlots ((hourSlots x).set 22 (slot x.h))
  refine advance 1 (state ctx 5 2 (plusHour x)) (by cases ctx <;> rfl) ?_
  checkedOp ctx .addWithOverflow (copy 18) (copy 21) on (days x * 86400) (x.h * 3600)
    giving (days x * 86400 + x.h * 3600) viaSlot 24 toSlot 17 inSlots (plusHour x)
  refine advance 4 (state ctx 6 5 (minSlots x)) (by cases ctx <;> rfl) ?_
  copyArg ctx 5 toSlot 26 inSlots (minSlots x) valueOf x.m
  checkedOp ctx .mulWithOverflow (copy 26) (lit 60) on x.m 60
    giving (x.m * 60) viaSlot 27 toSlot 25 inSlots ((minSlots x).set 26 (slot x.m))
  refine advance 1 (state ctx 7 2 (plusMin x)) (by cases ctx <;> rfl) ?_
  checkedOp ctx .addWithOverflow (copy 17) (copy 25) on (days x * 86400 + x.h * 3600) (x.m * 60)
    giving (days x * 86400 + x.h * 3600 + x.m * 60) viaSlot 28 toSlot 16 inSlots (plusMin x)
  refine advance 3 (state ctx 8 4 (secSlots x)) (by cases ctx <;> rfl) ?_
  copyArg ctx 6 toSlot 29 inSlots (secSlots x) valueOf x.s
  checkedOp ctx .addWithOverflow (copy 16) (copy 29) on (days x * 86400 + x.h * 3600 + x.m * 60) x.s
    giving (days x * 86400 + x.h * 3600 + x.m * 60 + x.s) viaSlot 30 toSlot 0
    inSlots ((secSlots x).set 29 (slot x.s))
  exact .refl _

abbrev calendar (y : Int) (month d : Nat) (h m s : Int) : Input :=
  ⟨Series.jan y,Civil.before y month,d,h,m,s⟩

/-- For a supported civil date and time, supply the mathematical January
    and month offsets, then check the complete captured arithmetic body. -/
theorem civilTick (y : Int) (month d : Nat) (h m s : Int)
    (date : Civil.supported y month d) (time : Clock.validTime h m s) :
    let q := query (calendar y month d h m s)
    let t := Clock.tick (Civil.ordinal y month d) h m s
    WellFormedV2 prog q ∧ Clock.domain t ∧
      Clock.parts t = ((y,month,d),h,m,s) ∧ decodeScalar (Wide.scalar t) = t ∧
      ∀ o, BehaviorV2 prog q o ↔ o = .returned ⟨val t,⟨[]⟩⟩ := by
  let x := calendar y month d h m s
  have ok : bounds x := ⟨Civil.jan_mono 1 y date.1,Int.natCast_nonneg _,
    by change 1 ≤ (d : Int); exact_mod_cast date.2.2.2.2.1,(Civil.encode_date date).2.1,time⟩
  have run : RunsV2 prog (fun o => o = .returned ⟨val (tick x),⟨[]⟩⟩)
      (state none 0 0 (initial x)) :=
    runsToV2_runsV2 (ordinal none x ok) (runsToV2_runsV2 (seconds none x ok) ⟨4,rfl⟩)
  have model := Clock.encode date time
  have limit := Clock.unix_safe _ model.1
  obtain ⟨safe,ret⟩ := wellFormed_and_behaviorV2_of_runsV2 (entry x) run
  refine ⟨safe,model.1,model.2,Wide.decode _ ⟨limit.2.2.1,limit.2.2.2.1⟩,
    fun _ => ⟨behaviorV2_eq_of_runsV2 (entry x) run,?_⟩⟩
  rintro rfl
  exact ret

/-- Each supported tick has a canonical set of civil fields. All six
    inputs are exactly representable, and re-encoding returns that tick. -/
theorem roundTrip (t : Int) (ht : Clock.domain t) :
    let ((y,month,d),h,m,s) := Clock.parts t
    let x := calendar y month d h m s
    (∀ a ∈ [x.jan,x.prior,x.day,x.h,x.m,x.s], decodeScalar (Wide.scalar a) = a) ∧
    WellFormedV2 prog (query x) ∧
    ∀ o, BehaviorV2 prog (query x) o ↔ o = .returned ⟨val t,⟨[]⟩⟩ := by
  have dec := Clock.decode t ht
  cases e : Clock.parts t with
  | mk date time =>
    obtain ⟨y,month,d⟩ := date
    obtain ⟨h,m,s⟩ := time
    rw [e] at dec
    dsimp only at dec ⊢
    obtain ⟨good,validTime,eq⟩ := dec
    have checked := civilTick y month d h m s good validTime
    dsimp only at checked
    rw [eq] at checked
    refine ⟨?_,checked.1,checked.2.2.2.2⟩
    intro a mem
    have lo : 0 ≤ Series.jan y := Civil.jan_mono 1 y good.1
    have hi := (Civil.encode_date good).2.1
    unfold Civil.ordinal at hi
    unfold Clock.validTime at validTime
    apply Wide.decode
    unfold fits
    change a ∈ [Series.jan y,↑(Civil.before y month),↑d,h,m,s] at mem
    simp only [List.mem_cons,List.not_mem_nil] at mem
    rcases mem with rfl | rfl | rfl | rfl | rfl | rfl | absurdCase <;> first | contradiction | omega

#print axioms civilTick
#print axioms roundTrip
end
end Occura.Tick
