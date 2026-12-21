# Occura development

Use Rust for implementation, prototypes, tests and tooling. Use Lean only
for formal proofs and the definitions they require. Other languages are
permitted for comparisons against external implementations. Keep those
comparisons separate from the engine.

Run `cargo test --locked` for the library and
`cargo test --locked --manifest-path design/Cargo.toml` for the API experiments.
See [verification](docs/verification.md) for the Lean checks.

Submit engine changes separately from verification and documentation changes.
Keep each engine diff small enough to read in one sitting.

Keep commits on the GitHub noreply identity. Do not publish a crate release
without explicit authorization for that release.

For recurrence changes, start with an example or property that fails on the
current implementation. Check the expected result against the relevant profile.
Keep the smallest counterexample as a regression. Extend the independent
model for new semantics before updating the evaluator. See docs/testing.md
for shrink, replay, differential and fuzz commands.
