# Phase 1 verification report

With [Elan](https://github.com/leanprover/elan) on PATH, enter `formal/` and run
`lean -DwarningAsError=true Gregorian.lean` and
`lean -DwarningAsError=true Occurrences.lean`. Only the pinned Lean 4.35.0 standard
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

## Anneal feasibility

Reviewed [Anneal at 30f745e](https://github.com/google/anneal/tree/30f745ebcf00f95a8ec8d326aa1d91b1209aca99)
and its [profile card](https://github.com/google/anneal/blob/30f745ebcf00f95a8ec8d326aa1d91b1209aca99/docs/semantics/PROFILE_CARD.md).
The checkout pins Lean 4.35.0 and lists Rust 1.100.0 and nightly-2026-09-30
in `ci/pins/rust-toolchains.toml`. The following is a feasibility review,
without an Anneal verification run or receipt.

With rustc 1.100.1, run `cargo rustc --locked --lib -- --emit=mir` and inspect
the generated `*.mir` below target/debug. The is_leap_year body uses i32,
Boolean comparisons, branches, three Rem operations and panic guards. These
are promising for scalar Profile v1. The profile lists the necessary operations,
but successful lowering of this const function still needs demonstration.
days_in_month returns a Result with a payload error, and is_valid_date calls
it. These need a separate assessment under experimental Profile v2, where
the upstream correspondence claims are more limited. Preserve the public API.

Next experiment: use the pinned extractor on the actual is_leap_year body,
relate its signed input to the integer model, prove normal return and equality
to leapTest for every i32, and inspect the receipt for unsupported paths or
assumptions. Reject a result that assumes away negative years or panic paths.
Keep Anneal outside required CI until that experiment is reproducible.

## Trust boundary

The checked mathematics relies on the Lean kernel, its standard logical
axioms, the toolchain and execution environment. Human review connects the
definitions to calendar conventions. The Rust expression was transcribed by
hand. The compiler, MIR extraction, Anneal semantics, target execution and
timezone data have no end-to-end proof here. Rust cycle tests exercise a
finite sample. No bounded model checker was run. Neither testing nor the
Lean model establishes Rust implementation correspondence.
