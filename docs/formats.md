# Adding or extending a format

This is the process for a new schedule format, and for a new input or
semantic in an existing one. It can be followed by one person or by a
coordinator who hands the stages to agents. The
[architecture](architecture.md) explains what formats share and why.

A format is finished when `mise run verify` passes, which includes the
[format gate](testing.md#format-gate), and the pull request states what
remains unimplemented. A new format meets every requirement in the gate.
The waivers of RRULE and cron exist because those formats are older than
the gate, and are not a precedent.

## Rules

1. **The profile document is the authority.** Every expected result follows
   from it. If it is silent or wrong, fix the document first and then every
   side that read it.
2. **Expected values are derived by hand** from the profile and a calendar.
   Never paste what an implementation printed.
3. **The model is independent.** Its author does not read the evaluator, and
   it does not use Occura or the test kit.
4. **Each file has one owner per stage.** Nobody edits another's file to
   make a test pass.
5. **A disagreement is a finding.** Report the smallest input, what each
   side says and what the profile says. Do not change a generator, a
   tolerance or a count to make it go away.
6. **Upstream bugs are not ported.** Where an implementation departs from
   its documented meaning, Occura follows the document. Record the
   deviation with evidence and add the cases reported upstream as tests.
   There is no bug-compatible mode.
7. **Prove that a check works.** Break the thing it protects, watch it
   fail, and restore it. Delete the `*.proptest-regressions` file that a
   planted fault leaves behind.

## Start with the gate

Append this to [formats.toml](../design/formats.toml), replace the
placeholders and run `mise run formats`. The output is the list of work:
one line for each file, target, row, module and section that does not exist
yet. Run it again after every stage.

```toml
[<format>]
source = "src/recurrence/<format>"
profile = "docs/<format>.md"
model = "design/<format>_reference.rs"
tests = "<format>"
sweep = "<format>"
upstream = "<format>_server"
fuzz = "<format>"
bench = "<format>_"
proofs = "<Format>"
testing = "<Format>"
verification = "<Format>"
performance = "<Format>"
architecture = "Formats keep their semantics"

[<format>.headings]
scope = "Scope"
model = "Model"
zones = "Zones and daylight saving time"
queries = "Queries and work"
differences = "Differences from the implementation"
not_covered = "Not covered"
```

A key that cannot apply takes `{ missing = "reason" }`, for example
`upstream` for a standard with no reference implementation. The reviewer
judges the reason. The gate sees that evidence exists and is wired in, not
that it is good.

While a format is built in several packages, a waiver may name the package
that will remove it. That package replaces the waiver with the artifact. A
finished format has no such waiver.

To extend a format, change its profile first and then go through the same
stages for the new part. The manifest changes only if there are new files.

## Stage A: pin and write the profile

One author. Owns `docs/<format>.md` and the manifest entry.

Pin exact versions of the specification and of each implementation, with
the date they were read. Run the implementation wherever its text is
unclear, and mark such behaviour *observed*. Required sections:

| Section | Contents |
|---|---|
| Scope | Every upstream field or production: supported, rejected as `Unsupported`, or not represented, and why |
| Model | The set of instants an input denotes, as a formula. Validation, with the error class and precedence of each fault. Limits. Defaults |
| Zones and daylight saving time | The default policy for a gap and an overlap, where upstream documents it, and what a caller policy changes |
| Queries and work | What is charged, and when a query is `KnownEmpty`, `Exhausted` or `BudgetExceeded` |
| Differences from the implementation | Each deviation: the documented meaning, what the implementation does, the version it was observed in, and the upstream issue if there is one |
| Not covered | What no test, model or proof covers |

Look for open upstream issues about time zones, daylight saving time and
boundaries before stage B. They become test cases.

Done when a reader could write either the evaluator or the model without
asking a question, and the gate has no `profile` or `headings` line.

## Stage B: three authors in parallel

The files are disjoint, so the authors can work at the same time from the
committed profile.

| | Evaluator | Independent model | Upstream recorder |
|---|---|---|---|
| Owns | `src/recurrence/<format>/`, its lines in `src/recurrence/mod.rs` and `set.rs` | `design/<format>_reference.rs` | `design/comparisons/<format>/`, `design/results/<format>-*.jsonl`, the `record-<format>` task |
| Reads | The profile, the architecture, the shared layers in `src/` | The profile, another `*_reference.rs`, chrono and jiff | The profile's scope, the upstream source |
| Must not read | The model | `src/recurrence/<format>/`, its tests, the recorded results | Occura's evaluator and the model |
| Done | `mise run test`, `mise run clippy` | The model's own tests, which check its parts against each other | Two runs give identical files |

The **evaluator** lowers the format to local labels and reuses zone
resolution, the query types and `Occurrences`. It starts from failing unit
tests, and includes the cases reported upstream.

The **model** is slow and obvious: plain sets of values, a walk over days,
offsets straight from jiff. Where it can, it computes an answer in two ways
and compares them.

The **recorder** calls the implementation's own code and reimplements none
of it. It uses fixed seeds and a pinned zone database, and writes one JSON
case per line. It has one file of ordinary cases and one aimed at suspected
deviations.

Declare the recorder's toolchain on its task in
[mise.toml](../mise.toml).

## Stage C: compare

One author. Owns `design/<format>.rs`, `design/<format>_server.rs` and
their targets in `design/Cargo.toml`. Reads everything. Edits neither the
evaluator nor the model.

* **Vectors.** Hand-derived expectations that run through both the model
  and Occura, with an environment variable that runs the model alone.
  Cover each field, each bound and its neighbours, every policy, and real
  gaps and overlaps, including Australia/Lord_Howe and Pacific/Apia.
* **Properties.** Generated inputs, compared through pages with `resume`,
  walks over `next`, `matches`, local matching and `KnownEmpty`. Place
  windows around real offset changes and the edges of the domain. Add an
  ignored sweep with wider windows and list it in a task that `sweeps` runs.
* **Recorded results.** Implement `recorded::Case` for one line and pin a
  count for each group and class. `classify` names a deviation from the
  profile or returns None, which fails the test.

[The kit](testing.md#shared-test-kit) has the helpers for all three. Add
the format's plan type to `paged!` in `design/kit.rs`.
[temporal.rs](../design/temporal.rs) and
[temporal_server.rs](../design/temporal_server.rs) are the examples to
follow.

A recorded difference that no documented deviation explains is a bug in
Occura, a gap in the profile or a new upstream deviation. Find out which.

Done when `mise run design` and `mise run sweeps` pass and a deliberate
fault in the evaluator fails a vector, a property and a recorded case.

## Stage D: fuzzing, proofs and benchmarks

Three independent pieces that can run in parallel.

| | Owns | Contents | Done |
|---|---|---|---|
| Fuzz target | `fuzz/fuzz_targets/<format>.rs`, `fuzz/seeds/<format>/`, a `[[bin]]`, two lines in the fuzz task, a row in `fuzz-scheduled.yml` | Arbitrary bytes to an input. Assert no panic, strict successors that are members, pages equal to walks. A target that no single format owns goes under `fuzz` in `[shared]` of the manifest, with the same wiring | `mise run fuzz` |
| Lean model | `formal/<Format>.lean`, its entry in `design/proof_audit.rs`, its section of `docs/verification.md` | The arithmetic and set algebra that is new. List what is not proved | `mise run proofs` |
| Benchmarks | Rows in `design/performance.rs`, `design/results/*-time.csv` and `*-mem.csv`, its section of `docs/performance.md` | Hand-derived answers asserted for each row, and an allocation-free assertion for `next` and `matches` | `mise run bench`, then `mise run bench-time` on an idle host |

The audit pins the number of theorems. Raise it and never lower it.

## Stage E: adversarial audit

Two reviewers with disjoint scope, after the comparison passes: one takes the
format's front end and one the engine code that the format changed or newly
reaches. Each follows
[the audit procedure](testing.md#adversarial-audit) and can be started as the
[audit-reviewer](../.claude/agents/audit-reviewer.md) agent. A reviewer who
reads the evaluator does not edit the model, and a reviewer of the model does
not edit the evaluator. The evaluator's author fixes a confirmed finding,
after its failing regression test.

Also run `mise run mutants -- --file 'src/**' --in-diff <diff>` over the
branch and account for each miss. See
[mutation testing](testing.md#mutation-testing).

Done when every finding has a regression test and a fix, or is recorded in
the profile under Not covered.

## Stage F: documents and pull request

Write the format's sections of `docs/testing.md` and
`docs/architecture.md`, update the README, give a format with a text form
its name in [the host API](host.md), and run `mise run verify`. Use
the sections of the pull request template. Say what each check covers,
which differences are pinned by tests, and what remains unimplemented.

Do not open the pull request with a gate failure or an unexplained
difference.

## Briefs

Each stage is handed over with a brief. The roles that depend on isolation
have agent definitions in [.claude/agents](../.claude/agents). All briefs
end with this:

```text
Rules: docs/formats.md, section "Rules".
You own only: <files>. Do not edit anything else. If another file must
change, say what and why in your report.
Report: what you built; the commands you ran and their real result lines;
every place where the profile was silent, ambiguous or wrong, with the
reading you chose; every disagreement with its smallest input; what is not
covered. Do not claim a check that you did not run.
```

Evaluator:

```text
Implement the profile docs/<format>.md in src/recurrence/<format>/.
The document is the specification. Do not read design/<format>_reference.rs
or anything that uses it. Lower the format to local labels and reuse the
zone and query layers described in docs/architecture.md. Do not add a
dependency or change a public signature of another format.
Start with failing unit tests whose expected values you derive by hand.
Include these cases reported upstream, with the documented result, not
the implementation's: <issue links and cases>.
Done: mise run test, mise run clippy.
```

Independent model:

```text
Write design/<format>_reference.rs, an independent model of
docs/<format>.md, from that document alone. Do not open
src/recurrence/<format>/, its tests, git history that contains them, or
recorded results. Do not use occura or design/kit.rs. Use chrono for dates
and jiff for offsets. Prefer the obvious slow way.
Provide validation, local matching, membership of an instant and the list
of occurrences in a window, for the default and for explicit policies.
If the document allows two readings, report both. Do not guess what the
evaluator does.
```

Upstream recorder:

```text
Record what <implementation> <exact version> returns for generated inputs.
Call its own code and reimplement nothing. Write one JSON object per line
to design/results/<format>-<version>.jsonl (ordinary cases) and
design/results/<format>-<version>-irregular.jsonl (suspected deviations:
<list>). Each line holds the input, the cursor, up to 12 successive times
as Unix seconds, and whether the set ran out. Fix all seeds and the zone
database version, and print the versions used. Two runs must be identical.
Add a record-<format> task to mise.toml that pins the toolchain.
Report each result that contradicts docs/<format>.md with the upstream
code responsible. Do not decide that the document is wrong.
```

Comparison:

```text
Wire design/<format>_reference.rs, Occura and the recorded results
together in design/<format>.rs and design/<format>_server.rs, using
design/kit.rs. Derive each vector's expected instants by hand from
docs/<format>.md and show the arithmetic in a comment when it is not
obvious. Do not edit the model or the evaluator. When they disagree, or
when a recorded case has no documented explanation, stop and report it.
Before you finish, plant one fault in the evaluator, record which tests
catch it, and restore it.
Done: mise run design, mise run sweeps.
```

Fuzz target, Lean model or benchmarks:

```text
Add <the fuzz target | the Lean model | the benchmark rows> for <format>
as described in docs/formats.md, stage D. Follow the existing one for
<cron or temporal>. Derive asserted answers by hand. State in
docs/<testing, verification or performance>.md what the result does not
establish.
Done: mise run <fuzz | proofs | bench>, and mise run formats no longer
lists it.
```
