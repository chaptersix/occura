import FloorSeek
import CalendarSeek

open Trusted.MirAst Trusted.MirSemantics
namespace Occura.CalendarBridge
noncomputable section
open FloorSeek Anneal.MirWp Anneal.Framework.StepWp
open Wide (val fits)
set_option maxRecDepth 16384
set_option maxHeartbeats 1500000

/-- Pin the path from the calendar branch to the shared quotient.
    The Rust driver separately checks the external body's identity. -/
def calendarPath : Prop :=
  fixedPath ∧ Captured.body_1.isExternal = true ∧
  block 1 = some ⟨[.storageLive 5,.storageLive 6,.storageLive 7,set 7 (.use (read 2)),
    .storageLive 8,set 9 (.binaryOp .subWithOverflow (lit 315537897600) (lit 1))],
    .assert (.move ⟨9,[.field 1 .bool]⟩) false (.overflow .sub) 2 .continue_,false⟩ ∧
  block 2 = some ⟨[set 8 (.use (.move ⟨9,[.field 0 ty]⟩))],
    .coreCall (.cmpClamp .i64 true) [take 7,lit 0,take 8] ⟨6,[]⟩ (some 3) .continue_,false⟩ ∧
  block 3 = some ⟨[.storageDead 8,.storageDead 7,set 10 (.binaryOp .eq (lit 86400) (lit 0))],
    .assert (take 10) false .divByZero 4 .continue_,false⟩ ∧
  block 4 = some ⟨[set 11 (.binaryOp .eq (lit 86400) (lit 18446744073709551615)),
    set 12 (.binaryOp .eq (read 6) (lit 9223372036854775808)),
    set 13 (.binaryOp .bitAnd (take 11) (take 12))],
    .assert (take 13) false (.overflow .div) 5 .continue_,false⟩ ∧
  block 5 = some ⟨[set 5 (.binaryOp .div (take 6) (lit 86400)),.storageDead 6],
    .call 1 [take 5] ⟨3,[]⟩ (some 6) .continue_,false⟩ ∧
  block 6 = some ⟨[.storageDead 5],.goto 8,false⟩

theorem pinned : calendarPath := ⟨path,rfl,rfl,rfl,rfl,rfl,rfl,rfl⟩

def limit (m : MemoryState) (x high : Val) :=
  match block 2 with
  | some ⟨_,.coreCall op _ _ _ _,_⟩ =>
    execCoreContractOpOutcome m op [(ty,x),(ty,val 0),(ty,high)] ty
  | _ => CoreCallOutcome.fault .unsupported

theorem bounded (m : MemoryState) (x : Int) (hx : fits x) :
    limit m (val x) (val 315537897599) =
      .ok (val (max 0 (min x 315537897599))) m := by
  change execCoreContractOpOutcome m (.cmpClamp .i64 true)
    [(ty,val x),(ty,val 0),(ty,val 315537897599)] ty = _
  unfold val
  delta execCoreContractOpOutcome
  dsimp only
  rw [ite_bool_false (by rfl),Wide.decode 0 (by decide),Wide.decode 315537897599 (by decide),
    Wide.decode x hx]
  simp only [decide_eq_true_eq]
  split
  · omega
  split
  · rw [show max 0 (min x 315537897599) = 0 by omega]
  split
  · rw [show max 0 (min x 315537897599) = 315537897599 by omega]
  · rw [show max 0 (min x 315537897599) = x by omega]

/-- The scalar result passed to the external month conversion. -/
def dayArg (m : MemoryState) (lower : Int) : Except FaultKind Val :=
  match binary 1 5 (val 315537897600) (val 1) with
  | .ok (.tuple [hi,.bool false]) =>
    match limit m (val lower) hi with
    | .ok x _ =>
      match binary 3 2 (val 86400) (val 0),
          binary 4 0 (val 86400) (val (-1)), binary 4 1 x (val (-9223372036854775808)) with
      | .ok (.bool false), .ok a, .ok b =>
        match binary 4 2 a b with
        | .ok (.bool false) => binary 5 0 x (val 86400)
        | _ => .error .unsupported
      | _,_,_ => .error .unsupported
    | _ => .error .unsupported
  | _ => .error .unsupported

theorem day (m : MemoryState) (lower : Int) (hl : fits lower) :
    dayArg m lower = .ok (val (max 0 (min lower 315537897599) / 86400)) := by
  let x := max 0 (min lower 315537897599)
  have hx : fits x := by unfold x fits; omega
  have test : binary 4 1 (val x) (val (-9223372036854775808)) = .ok (.bool false) :=
    unequal _ _ hx (by decide) (by unfold x; omega)
  have div : binary 5 0 (val x) (val 86400) = .ok (val (x.tdiv 86400)) :=
    Wide.divide _ _ hx (by decide) (by decide)
  rw [Int.tdiv_eq_ediv_of_nonneg (show 0 ≤ x by unfold x; omega)] at div
  unfold dayArg
  rw [show binary 1 5 (val 315537897600) (val 1) =
    .ok (.tuple [val 315537897599,.bool false]) by rfl]
  dsimp only
  rw [bounded m lower hl]
  dsimp only
  rw [test]
  exact div

/-- The converter supplies a containing interval for the requested civil day.
    Frame operations, field loads and control flow remain assumptions. -/
theorem calendar_index (m : MemoryState) (annual : Bool) (seed interval lower : Int)
    (hs : 0 ≤ seed ∧ seed < 315537897600) (hi : 1 ≤ interval ∧ interval ≤ 2147483647)
    (hl : fits lower) (convert : Val → Int)
    (monthOK : let day := max 0 (min lower 315537897599) / 86400;
               CalendarSeek.containsDay day (convert (val day))) :
    calendarPath ∧ ∃ arg, dayArg m lower = .ok arg ∧
      compute m (CalendarSeek.origin annual (Seek.month seed)) (convert arg)
        (CalendarSeek.span annual * interval) =
        .ok (val (CalendarSeek.quotient annual seed interval lower)) := by
  refine ⟨pinned,_,day m lower hl,?_⟩
  rw [CalendarSeek.unique_key lower _ monthOK]
  obtain ⟨_,_,kl,ku,bl,bu,dl,du,_⟩ := CalendarSeek.grid_domain annual seed interval lower hs hi
  exact quotient _ _ _ _ (by omega) (by omega) (by omega)

open StartRule PreparedVisits BudgetQuery

theorem calendar_suffix (m : MemoryState) (annual : Bool) (seed lower : Int)
    (hs : 0 ≤ seed ∧ seed < 315537897600) (hl : fits lower) (convert : Val → Int)
    (monthOK : let day := max 0 (min lower 315537897599) / 86400;
               CalendarSeek.containsDay day (convert (val day)))
    (b : RuleShape.Basis) (text : RawRule.Bytes) (r : Input) (h : ready b seed text r)
    (freq : r.fields.freq = if annual then .yearly else .monthly)
    (ps : List Int) (same : Normalization.same ps r.positions)
    (sort : List Nat → List Nat) (std : Sorted sort) (ctx : ParsedEvaluation.Context)
    (n : Nat) :
    calendarPath ∧ ∃ arg k, dayArg m lower = .ok arg ∧
      compute m (CalendarSeek.origin annual (Seek.month seed)) (convert arg)
        (CalendarSeek.span annual * r.interval) = .ok (val (k : Nat)) ∧
      let ss := stream r ps sort ((List.range n).drop k)
      guards ss ∧ ∃ past, Horizon.nominal (ParsedEvaluation.reference r ctx n) = past ++ ticks ss ∧
        ∀ x ∈ past, x < lower := by
  have hi := interval _ _ _ _ h
  obtain ⟨pathOK,arg,dayOK,eq⟩ :=
    calendar_index m annual seed r.interval lower hs hi hl convert monthOK
  obtain ⟨_,_,_,_,_,_,_,_,probe,_⟩ := CalendarSeek.grid_domain annual seed r.interval lower hs hi
  refine ⟨pathOK,arg,(CalendarSeek.quotient annual seed r.interval lower).toNat,dayOK,?_,
    CalendarSeek.prepared_suffix b seed text r h hs annual freq ps same sort std ctx lower n⟩
  rw [Int.toNat_of_nonneg probe.1]
  exact eq

end
end Occura.CalendarBridge
#print axioms Occura.CalendarBridge.calendar_suffix
