# Occura development

Use Rust for implementation, prototypes, tests and tooling. Use Lean only
for formal proofs and the definitions they require. Other languages are
permitted for comparisons against external implementations. Keep those
comparisons separate from the engine.

Run `cargo test --locked` for the library and
`cargo test --locked --manifest-path design/Cargo.toml` for the API experiments.
See [verification](docs/verification.md) for the Lean checks.

Keep commits on the GitHub noreply identity. Do not publish a crate release
without explicit authorization for that release.
