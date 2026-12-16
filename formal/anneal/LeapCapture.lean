import Captured
import Anneal.MirWp.Execution

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp

namespace Occura.Capture

/-- Evaluate the extracted signed i32 body using Anneal's trusted step relation. -/
def agrees (y : Int) : Prop :=
  Runs Captured.body_0 100 [.scalar ⟨.i32, true, BitVec.ofNat 128 (y % 4294967296).toNat⟩]
    (.bool (decide (400 ∣ y ∨ (4 ∣ y ∧ ¬ 100 ∣ y))))

set_option maxHeartbeats 4000000
set_option maxRecDepth 8192

theorem century : agrees 1900 := by rfl
theorem fourthCentury : agrees 2000 := by rfl
theorem negative : agrees (-4) := by rfl
theorem ordinary : agrees 2025 := by rfl
theorem minimum : agrees (-2147483648) := by rfl
theorem maximum : agrees 2147483647 := by rfl

end Occura.Capture
