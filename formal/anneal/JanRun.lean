import Captured
import Anneal.MirWp.Execution
import Series

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp
namespace Occura.JanRun
noncomputable section
set_option maxHeartbeats 2500000
set_option maxRecDepth 12288
def agrees (y : Int) :=
  execProgV2 (entryProgForBody Captured.program 2) 110
    { args := [.scalar ⟨.i32,true,BitVec.ofNat 128 (y % 4294967296).toNat⟩] }
    (fun o => o = .returned
      ⟨.scalar ⟨.i64,true,BitVec.ofNat 128 (Series.jan y % 18446744073709551616).toNat⟩,⟨[]⟩⟩)

theorem samples : agrees (-2147483648) ∧ agrees 0 ∧ agrees 1970 ∧
    agrees 10000 ∧ agrees 2147483647 :=
  ⟨by rfl, by rfl, by rfl, by rfl, by rfl⟩

#print axioms samples
end
end Occura.JanRun
