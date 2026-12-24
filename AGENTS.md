# Occura development

Use Rust for implementation, prototypes, tests and tooling. Use Lean only
for formal proofs and the definitions they require, except as listed under
[Verus](#verus). Other languages are
permitted for comparisons against external implementations. Keep those
comparisons separate from the engine.

A binding may use the language it serves for its wrapper, types, tests,
benchmarks and demo: Python in `bindings/python`, TypeScript and JavaScript in
`bindings/wasm`. Recurrence logic stays in Rust.

Run `mise run check` before every commit and `mise run verify` for
everything CI runs. [mise.toml](mise.toml) defines the tasks and pins every
external tool. Add new tools and CI commands there. See
[verification](docs/verification.md) for the Lean and Verus checks.

Keep commits on the GitHub noreply identity. Do not publish a crate release
without explicit authorization for that release.

For recurrence changes, start with an example or property that fails on the
current implementation. Check the expected result against the relevant profile.
Keep the smallest counterexample as a regression. Extend the independent
model for new semantics before updating the evaluator. See docs/testing.md
for shrink, replay, differential and fuzz commands.

## Verus

Lean stays the tool for models and mathematics. Use Verus only to prove the
production functions listed here:

* `Lattice::successor`, with its helpers `tick`, `index`, `least`, `earlier`,
  `consumes_every_label`, `first_index` and `jan`.

Adding a function needs the user's agreement. Keep `--no-cheating` on. Do not
weaken a contract to make a proof pass. Keep the ordinary tests. See
[the Verus checks](docs/verification.md#verus-proof-of-the-one-change-successor).

## Limits

* A new documented limit gets an entry in `design/limits.toml`, with a test at
  it and one past it for each entry point. `mise run limits` lists what is
  missing.

## Formats

To add or extend a schedule format, follow [docs/formats.md](docs/formats.md).
`mise run formats` lists what a format in `design/formats.toml` still lacks.

* The profile document is the authority. Follow the documented meaning,
  not an upstream bug. Record each deviation with evidence.
* Never read `src/recurrence/<format>` while writing its model, and never
  use Occura in a `*_reference.rs`.
* Derive expected values by hand. Report disagreements. Do not edit the
  other side, a generator or a pinned count to make a test pass.
* A new format has every artifact in the manifest. A waiver needs a reason.
