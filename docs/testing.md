# Testing a recurrence change

1. State the input domain, profile and expected result. Add a test before
   editing the evaluator. Reproduce the failure on the old code.
2. Extend the independent model if the feature is in its domain. Keep it
   simple. For example, increment by calendar months in the model while the
   production selector filters days by period index.
3. Check a disagreement against the RFC, errata and versioned policy. Either
   side can be wrong. A minimized case starting on Saturday 1974-09-07
   exposed an oracle bug. A Friday at UNTIL still belongs to the last week,
   even when that week's Saturday is beyond the bound.
4. Fix one cause and keep the test. Retain proptest regression seeds in
   design/properties.proptest-regressions and turn fuzz crashes into named
   Rust tests. Recheck the same seed and broader suite after refactoring.

## Local commands

Run at the repo root. The main crate has no property or fuzz dependencies.

```sh
cargo test --locked --no-default-features
cargo test --locked --all-features
cargo test --locked --manifest-path design/Cargo.toml
PROPTEST_CASES=4096 cargo test --locked --manifest-path design/Cargo.toml --test properties
cargo test --locked --manifest-path design/Cargo.toml --test differential -- --ignored
```

The last command requires python-dateutil solely as a comparison target.
It checks 105 UTC rules with 20 occurrences each. CI runs Rust properties
with automatic shrinking and replay. To repeat an exploratory run, set
PROPTEST_RNG_SEED to a fixed unsigned integer before invoking Cargo.

[model.rs](../design/model.rs) generates complete UTC result sets from a
12-byte input using Chrono dates. It advances weeks, months and years,
handles last weekdays, count or inclusive end, additional dates, exclusions
and duplicates, then compares membership, strict successor and every page
of a generated range. Its seven pattern families are a sample of the
supported grammar. It never calls Occura for the reference expansion.
A separate property inverts a synthetic clock by checking candidate offsets
against their UTC intervals. It covers literal matching for isolated gaps
and folds. Additional properties exercise Unicode parsing, source retention and signed monthly positions. A separate test compares ISO week numbers over a full Gregorian cycle.

## Fuzzing

```sh
rustup toolchain install nightly-2026-09-30 --profile minimal --component rust-src
cargo install cargo-fuzz --version 0.13.2 --locked
mkdir -p fuzz/corpus/parse fuzz/corpus/model
cargo +nightly-2026-09-30 fuzz run parse fuzz/corpus/parse fuzz/seeds/parse -- -runs=20000 -max_len=1024
cargo +nightly-2026-09-30 fuzz run model fuzz/corpus/model fuzz/seeds/model -- -runs=10000 -max_len=12
```

The first directory receives mutations. The second contains reviewed seeds.
The parser target checks UTF-8 input, round trips and bounded queries. The
structured target drives the same independent oracle as proptest, avoiding
the low acceptance rate of randomly generated RRULE strings. The workflow
uses AddressSanitizer and bounded smoke runs. Its failure artifacts can be
replayed with `cargo +nightly-2026-09-30 fuzz run TARGET PATH` and minimized
with `cargo +nightly-2026-09-30 fuzz tmin TARGET PATH`. Fuzzing samples
inputs and does not establish correctness over the full domain.
