# Occura development

Use Rust for implementation, prototypes, tests and tooling. Bindings may use
their host language (`bindings/python`, `bindings/wasm`); recurrence logic stays
in Rust. Other languages are permitted only for external-library comparisons.

Run `mise run check` before every commit and `mise run verify` for everything CI
runs. [mise.toml](mise.toml) pins every external tool. Keep commits on the
GitHub noreply identity. Do not publish a crate release without explicit
authorization.

## Workflow & PR Discipline

* **One issue = one bounded PR.** Never expand scope beyond the issue.
* **Require explicit human approval** before adding a new `Cargo.toml`, CI
  workflow, custom `cfg` flag, external dependency, or meta-linter.
* **No squirming on deletions.** When asked to remove code or tooling, delete it
  completely — never comment it out, `#[ignore]` it, or keep shims "for later".
* **Test-first, oracle-first.** Start recurrence fixes with a minimal failing
  test/counterexample. Extend the independent model (`design/*_reference.rs`)
  before the evaluator. Never read `src/recurrence/<format>` while writing its
  model, never call Occura inside `*_reference.rs`, and derive expected values
  by hand. Follow the RFC/profile, not an upstream bug.
* **Diff-scoped mutation testing.** For changes to evaluator/collector loops in
  `src/`, run `mise run mutants -- --in-diff <diff>` to verify tests kill
  off-by-ones.

## Verification Policy (Tool-to-Layer)

Use the right tool for each layer. Do not add Kani harnesses.

| Layer | Required tool | Do NOT use |
|---|---|---|
| Algorithmic / mathematical laws (seek, cutoffs, DST, pagination, week-year, overlap bounds, cron cycles) | **Lean** (`formal/*.lean`) | Generated trace-replay certificates (`*Certificate`, `*Replay.lean`) |
| Pure integer-heavy Rust kernels | **Verus** (`formal/verus/`, `--no-cheating`) | Kani, fake collections, or `#[cfg(...)]` harnesses inside `src/` |
| Parsers, `Series`, `ical`, `BTreeSet` collector loops | **Brute-force reference models + proptest + libFuzzer + cross-library diffs + `cargo mutants`** | Verus, Kani, Lean mirrors |

### Verus

Keep all Verus specs/proofs isolated under `formal/verus/` behind
`#[cfg(verus_keep_ghost)]`. Keep `--no-cheating` on, never weaken a contract to
make a proof pass, and keep ordinary tests. Approved Verus kernels (#264):

* `transition.rs`: `Lattice::successor` and helpers (`tick`, `index`, `least`,
  `earlier`, `consumes_every_label`, `first_index`)
* `calendar.rs`: `jan`, `date`, civil↔ordinal conversion, `days_in_month`,
  `is_valid_date`, `is_leap_year`
* `resolution.rs` & `zone.rs`: DST `classify`/`resolve`, table lookup & validation
* `period.rs`: `Grid::seek`, `Grid::period`, `Grid::counted_next`, `Product` rank/decode,
  `month`, `month_start`, `Grid::dense_hit`, `Field::take`, `Field::len`,
  `position_rank`
* `spans.rs`: overlap search lower-bound arithmetic
* `rule.rs`: `RRule::selects`, `week_numbers`, `week_start`, `first_week` and
  the `sorted_contains` search helper (#304)

Adding any other function to Verus requires explicit user approval.
