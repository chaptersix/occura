## Issue & Scope

Closes / Part of: #

## What changed

## Verification

<!-- Exact commands run and their results (e.g. `mise run check`, `mise run verus`, `mise run proofs`, `mise run mutants -- --in-diff ...`). -->

## Adversarial Review Checklist

- [ ] Matches the issue scope only — no unrequested `Cargo.toml`, CI workflow, `cfg` flag, abstraction, or meta-linter added.
- [ ] Every requested deletion is actually deleted (nothing commented out, `#[ignore]`d, or shimmed).
- [ ] No existing behavioral test, independent model, fuzzer, or `conformance.json` case was weakened or removed.
- [ ] Tool-to-layer policy respected (Lean = math laws, Verus = approved pure kernels only, oracles/proptest/fuzz/mutants = parsers & loops).
- [ ] Net LOC / complexity delta makes sense for the change.

## Not covered / Deviations

<!-- Any gaps in evidence, upstream deviations, or assumptions a reviewer should know. -->
