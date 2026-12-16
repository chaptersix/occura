# Verification report

With [Elan](https://github.com/leanprover/elan) on PATH, run this from the repository root.

```sh
cargo test --locked --manifest-path design/Cargo.toml --test proof_audit -- --ignored --nocapture
```

The [Rust audit](../design/proof_audit.rs) compiles five core modules with
Lean 4.35.0 and warnings as errors, replays them with leanchecker and sends
46 named theorems and their dependencies through leanexport to con-ron
in verified mode. It checks each name occurs as a theorem in the export.
Only propext, Classical.choice and Quot.sound are permitted as exported
axioms. Keep top-level `theorem NAME` headers and fully qualified namespaces
for discovery. This check excludes the separate Anneal experiment.
Both checkers consume definitions supplied by the same toolchain.

Run `cargo test --locked` separately for the Rust implementation.

## What the proofs establish

[Gregorian.lean](../formal/Gregorian.lean) uses integer divisibility as the
reference definition. The separate Boolean expression uses truncating
remainder. For example, −1 rem 4 is −1 while the Euclidean remainder is 3.
Only the zero tests must agree. The proofs cover all mathematical integers,
including year zero, and show 400-year periodicity and that the three divisors
cannot trigger zero-divisor or signed remainder overflow checks. Adding 400
in the proof does not license adding 400 to a machine integer near its maximum.
The machineLeap_correct theorem additionally proves the Boolean expression
using Lean Int32 remainder for every signed 32-bit input. This is a model
of the Rust expression. The compiled program has separate evidence below.

[Occurrences.lean](../formal/Occurrences.lean) assumes an already resolved
membership predicate on integer ticks. A later witness guarantees a least
eligible tick by descent on the distance to that witness. Two such minima
agree. Excluding other ticks preserves a surviving minimum. Empty schedules
are exhausted and exhaustion precludes a next result. Splitting a half-open
range at any in-range boundary preserves membership without overlap.

These are logical properties. The existence proof uses classical case analysis
on whether a smaller witness exists. It supplies neither a practical search
procedure nor a way to decide exhaustion within a budget. A finite machine
domain and actual RRULE expansion remain separate obligations.

For finite input lists, materialize_exact and materialize_strict prove
membership after union and subtraction, strict order and uniqueness.
first_next connects that list to IsNext. resume_exact proves that filtering
strictly past a delivered cursor returns the entire suffix of a strictly
ordered list. These results assume the input occurrences were generated
correctly. They leave the Rust bounded collector and lookahead to be verified.

[Series.lean](../formal/Series.lean) proves year lengths from the integer
January index, the exact 400-year day and weekday cycle, bounds on grouped
COUNT and inclusive UNTIL, skipping empty groups, the least strict successor
on a regular grid, and isolated gap and overlap identities. The grid lemma
is over integer indices. The caller must separately enforce a nonnegative
index and finite schedule bounds. No proof yet links the entire selector,
timezone provider or pagination implementation to those definitions.

scan_exact proves that observing only selected hits during a counted scan
agrees with counting nonempty groups first, then filtering. The proof permits
unordered instants and duplicate hits. clipping_counterexample shows why a
query cutoff cannot discard groups before they consume COUNT. The generalized
model can compose UNTIL and COUNT for reasoning. RFC input rejects that pair.

[Transitions.lean](../formal/Transitions.lean) inverts a piecewise clock over
integer seconds with one offset change. It proves the half-open gap and
overlap intervals, both shift identities and a safe upper cutoff for each
possible image, including the transition itself. Two transitions separated by
at least two days cannot both be inside an open two-day search window.
Selecting the right transition from a table and reading IANA data are separate
implementation obligations.

[Periods.lean](../formal/Periods.lean) proves the partition of integer days
into weeks, week-year lengths, signed rank and product indexing laws, plus
soundness, completeness and strict ordering for a finite enumeration of
position-filtered slots. The [matrix](conformance.md) records the premises
and unverified implementation boundaries.

## Anneal capture experiment

At [30f745e](https://github.com/google/anneal/tree/30f745ebcf00f95a8ec8d326aa1d91b1209aca99),
the alpha setup command reported no pinned omnibus archive. Building the
extractor against the general CI nightly failed. The actual compiler pin in
`trusted/toolchain-epoch-lock.json` is nightly-2026-05-31, rustc f8a08b688.
Using this toolchain with rustc-dev and llvm-tools-preview, building
`cargo +nightly-2026-05-31 build --locked -p anneal-rustc-capture` succeeded.

On Linux x86-64, put that binary on PATH, set SYSROOT to the output of
`rustc +nightly-2026-05-31 --print sysroot`, and include its lib directory
in LD_LIBRARY_PATH. Run in Occura with a new output directory.

```sh
anneal-rustc-capture capture --crate-root src/lib.rs --crate-name occura \
  --target x86_64-unknown-linux-gnu --sysroot "$SYSROOT" --out-dir ../leap-mir \
  --source-file src/lib.rs --source-file README.md --select is_leap_year \
  --edition 2021 --overflow-checks
```

The run produced capture.json and Captured.lean for scalar Profile v1.
Re-extracting the body produced identical Captured.lean bytes, SHA-256
`14745c07b33bd3c2b190fcbd35c561e79d0ce8ceaac259caf51cbe76e19f824b`.

In a scratch copy of Anneal's trusted/lean directory, place Captured.lean
next to Trusted. Copy Anneal's theory/Anneal directory alongside Trusted.
Use a lakefile.toml with the following library declarations.

```toml
name = "checkCapture"
[[lean_lib]]
name = "Trusted"
[[lean_lib]]
name = "Captured"
[[lean_lib]]
name = "Anneal"
```

Run `lake build Captured Anneal.MirWp.Execution` there, followed by
`lake env lean -DwarningAsError=true /path/to/occura/formal/anneal/LeapCapture.lean`.
These optional checks require Anneal and are separate from the standard CI job.

[LeapCapture.lean](../formal/anneal/LeapCapture.lean) proved Anneal's Runs
predicate for six concrete inputs using the captured body with 100 steps of
fuel. They include the two i32 extremes, −4, 1900, 2000 and 2025. The
expected Boolean is defined by mathematical divisibility. The remaining
obligation is verification over every valid input and the complete Anneal
safety contract. There is no universal receipt. The Result payload used by
days_in_month needs a separate [Profile v2 assessment](https://github.com/google/anneal/blob/30f745ebcf00f95a8ec8d326aa1d91b1209aca99/docs/semantics/PROFILE_CARD.md).

## Trust boundary

The checked mathematics relies on the Lean kernel, its standard logical
axioms, the toolchain and execution environment. Human review connects the
definitions to calendar conventions. The Rust expression was transcribed by
hand. The compiler, MIR extraction, Anneal semantics, target execution and
timezone data have no end-to-end proof here. Rust cycle tests exercise a
finite sample. No bounded model checker was run. Neither testing nor the
Lean model establishes Rust implementation correspondence.
