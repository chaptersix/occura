# Verification report

With [Elan](https://github.com/leanprover/elan) on PATH, enter `formal/` and run
`lean -DwarningAsError=true Gregorian.lean` and
`lean -DwarningAsError=true Occurrences.lean` followed by
`lean -DwarningAsError=true Series.lean`. Only the pinned Lean 4.35.0 standard
library is required. Warnings (including unfinished proofs) fail the check.
Run `cargo test --locked` separately for the Rust implementation.

## What the proofs establish

[Gregorian.lean](../formal/Gregorian.lean) uses integer divisibility as the
reference definition. The separate Boolean expression uses truncating
remainder. For example, −1 rem 4 is −1 while the Euclidean remainder is 3.
Only the zero tests must agree. The proofs cover all mathematical integers,
including year zero, and show 400-year periodicity and that the three divisors
cannot trigger zero-divisor or signed remainder overflow checks. Adding 400
in the proof does not license adding 400 to a machine integer near its maximum.

[Occurrences.lean](../formal/Occurrences.lean) assumes an already resolved
membership predicate on integer ticks. A later witness guarantees a least
eligible tick by descent on the distance to that witness. Two such minima
agree. Excluding other ticks preserves a surviving minimum. Empty schedules
are exhausted and exhaustion precludes a next result. Splitting a half-open
range at any in-range boundary preserves membership without overlap.

These are logical properties. The existence proof uses classical case analysis
on whether a smaller witness exists. It supplies neither a practical search
procedure nor a way to decide exhaustion within a budget. A finite machine
domain, timezone mapping, actual RRULE expansion and output list ordering
remain separate obligations.

[Series.lean](../formal/Series.lean) proves year lengths from the integer
January index, the exact 400-year day and weekday cycle, bounds on grouped
COUNT and inclusive UNTIL, skipping empty groups, the least strict successor
on a regular grid, and isolated gap and overlap identities. The grid lemma
is over integer indices. The caller must separately enforce a nonnegative
index and finite schedule bounds. No proof yet links the entire selector,
timezone provider or pagination implementation to those definitions.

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
In a scratch copy of Anneal's trusted/lean directory, place Captured.lean
alongside Trusted and declare Lake libraries Trusted and Captured.
`lake build Captured` succeeded with Lean 4.35.0. This checks that the
extracted data type-checks. There is no verification receipt. The remaining
obligation is to prove normal return and agreement with leapTest on every
i32 input under the captured MIR semantics. The Result payload used by
days_in_month needs a separate [Profile v2 assessment](https://github.com/google/anneal/blob/30f745ebcf00f95a8ec8d326aa1d91b1209aca99/docs/semantics/PROFILE_CARD.md).

## Trust boundary

The checked mathematics relies on the Lean kernel, its standard logical
axioms, the toolchain and execution environment. Human review connects the
definitions to calendar conventions. The Rust expression was transcribed by
hand. The compiler, MIR extraction, Anneal semantics, target execution and
timezone data have no end-to-end proof here. Rust cycle tests exercise a
finite sample. No bounded model checker was run. Neither testing nor the
Lean model establishes Rust implementation correspondence.
