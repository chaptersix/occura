# Phase 6 proposal — timezone and DST experience

**Recommendation.** Start Phase 6 with the Rust API for scheduling in
local time. Then use that contract to assess native integration. Defer
Phase 7's additional languages and business calendars until a second
format can reuse the resolution interface without inheriting RRULE rules.

Go's standard time package is a usability reference. A caller who already
has an instant should be able to query a schedule directly. A caller who
means “09:00 every weekday in New York” must also be able to express that
intent before a time library silently picks an offset. Keep the work in
Rust, with Lean for proofs. No Go package or new wire format is required
to design this interface.

## What already works

The [preview contract](engine.md) supports UTC, named local times,
floating times and dates. Local compilation accepts a versioned zone and
independent gap and overlap policies. The IANA feature bundles a snapshot.
The [RFC interpretation](rfc5545.md#which-clock-reading-counts) follows
verified erratum 4271. PRE_TRANSITION shifts gaps forward and takes the
earlier overlap. LITERAL_CLOCK skips gaps and emits both overlap instants.

A caller can already query the resulting instants. An editor also needs to
show which local time was requested, what the zone did, and what the
selected policy would do before the user saves the schedule.

## First deliverable — preview one local time

Design a pure operation that accepts a civil date and clock reading plus
a zone snapshot. Classify the label as unique, missing or repeated before
applying a policy. Expose the transition instant and before/after offsets
when relevant. A separate resolution step returns a skip, one or two
ordered instants, or a typed error. Preserve the requested label even if
a shift changes the local date. Provide enough data for applications to
render their own explanations without parsing an error string.

Use the same resolver for preview and evaluation. Keep explanations
opt-in so ordinary queries can still return just instants. Distinguish
resolution from final inclusion. A resolved candidate can still be
excluded, deduplicated, outside the window or beyond a rule bound.

### Acceptance examples for America/New_York

| Requested local time | Choice | Result |
|---|---|---|
| 2025-03-09 02:30 | Skip | No instant |
| 2025-03-09 02:30 | Shift forward by the gap | 03:30 EDT, 07:30Z |
| 2025-03-09 02:30 | Shift backward by the gap | 01:30 EST, 06:30Z |
| 2025-03-09 02:30 | Transition boundary | 03:00 EDT, 07:00Z |
| 2025-03-09 02:30 | Error | MissingTime |
| 2025-11-02 01:30 | Earlier | 01:30 EDT, 05:30Z |
| 2025-11-02 01:30 | Later | 01:30 EST, 06:30Z |
| 2025-11-02 01:30 | Both | 05:30Z then 06:30Z |
| 2025-11-02 01:30 | Skip or error | No instant or RepeatedTime, respectively |

A daily 02:30 rule resumes at 02:30 the next day after a spring shift.
With both overlap branches enabled, a strict next query after 05:30Z
must still find 06:30Z on November 2 if both remain eligible. Paging
between the two must neither drop nor repeat an instant.

## Public API decisions to test

1. **Use existing time types at the boundary.** Start with checked UTC
   and civil constructors and optional Rust standard-library SystemTime
   conversions. Preserve the allocator-only core. Specify subsecond query
   semantics before exposing a conversion that could lose precision.
   For whole-second output, a query at 09:00:00.5 cannot match 09:00:00.
   Test negative Unix times and range edges. Keep wire parsing separate.
2. **Make the scheduling zone explicit.** A display zone changes presentation.
   Changing the schedule zone reinterprets civil labels and requires a new
   plan. Preserve submitted TZID, exact data version, profile and overrides.
   Reject missing or mismatched zones. Keep existing plans reproducible
   across data upgrades and let callers compare future hits under two
   snapshots over a bounded window.
3. **Give each format named, versioned defaults.** Share local mapping and
   independent policy choices. Each adapter owns defaults, COUNT, UNTIL,
   inclusions and exclusions. Show effective policy and identify custom
   overrides. Reject unsupported combinations. Preserve the existing
   [RRULE contract](engine.md#resolution-and-sets) and keep Temporal
   compatibility separately versioned.
4. **Make ordinary queries simple.** Offer strict and inclusive next,
   membership and bounded ranges with documented defaults. Keep explicit
   budgets, reusable immutable plans and cursor-based pagination. Preserve
   known empty, exhausted and budget errors. For builders and
   [editors](../design/editors.md), support a local anchor without
   constructing an iCalendar string.

## Evidence before Phase 7

- Start with executable Rust examples and failing contract tests. Cover all
  25 policy pairs, ordinary dates, Lord Howe's half-hour transitions,
  Apia's skipped date, midnight changes and dates near the supported limits.
  Compare preview and query output against the independent model. Test
  COUNT, inclusive UNTIL, explicit dates, collisions and page boundaries.
- Require one-shot and compiled calls to agree under the same context
  and limits. Repeat under changed host timezone settings and two explicit
  data versions. Document which differences a data upgrade can cause.
- Recheck [Phase 5 measurements](performance.md) on ordinary and
  transition-heavy inputs. Record the separate cost of explanations.
  Preserve the zero-allocation common query path and budget behavior.
- Assess C ABI ownership, error mapping, batching, packaging and overhead
  with a Rust prototype. Document how a future Go caller supplies an
  absolute time or unresolved local fields and a zone ID. A pre-resolved
  time.Time alone cannot recover a missing local label. Keep any binding
  decision separate from the Rust API.
- Walk through a second format such as cron using the same local mapping
  and different policy defaults. Record any assumptions that leak from
  RRULE before implementing the Phase 7 adapter. Keep the outstanding
  [verification obligations](conformance.md) visible throughout.

## Implementation record

The [engine contract](engine.md#authoring-and-querying-in-rust) describes
the Rust preview API. The public Rust docs include executable examples
for Zone::preview and Context. The optional std feature adds SystemTime
interoperability. The default core still uses alloc without std.
Context selects versioned local resolution defaults. Full external
compatibility profiles require independent conformance work.

The [reference suite](../design/reference.rs) checks 1,250 combinations
of transition, label, provider and policy against independent segment
inversion and explicit schedule evaluation. [Boundary tests](../tests/preview.rs)
cover midnight rollover, paging through a fold and civil range failures.
[Precise query tests](../tests/query_time.rs) use integer nanoseconds
around 1970 to independently check strict and inclusive successors,
membership and 441 half-open ranges. [Context tests](../tests/context.rs)
compare synthetic v1 and v2 snapshots and exercise incomplete comparisons.
The new Rust suites ran with America/New_York and Pacific/Apia as host
zones. Preview comparisons also ran under UTC and Pacific/Auckland.

Run the locked Rust suites from AGENTS.md, plus
`cargo test --locked --all-features` and
`cargo test --locked --no-default-features`.
The [measurements](performance.md#phase-6-preview-and-native-call-costs)
include the expensive minutely spring fallback. These are executable
checks. The Rust conversions, preview metadata and ABI experiment have
no new machine-checked correspondence proofs. See the ongoing
[verification report](verification.md).

### Native integration assessment

The [Rust-only experiment](../design/native.rs) passes fixed-layout
requests and replies by value. A private synchronous wrapper lends
an opaque pointer to a shared plan. Its owner keeps the schedule and
zone alive. A status accompanies each result, distinguishing an instant
(including Unix zero), known empty, exhaustion, budget, range, gap,
overlap and other failures. The test mixes statuses in one batch.
The experiment catches unwinding panics at the call boundary. Abort
builds and invalid pointers cannot be recovered this way.

For a future binding, keep unsafe code outside the core. Prefer an
owned immutable compiled representation before offering long-lived
handles. A borrowed Rust plan cannot outlive its inputs. Use independent
ownership per handle, explicit close, and a reference held through every
in-flight call. Validate handle lifetime and buffer sizes. Define a
versioned ABI with fixed-width fields, documented error numbers and
caller-owned output storage. Give batches both per-item and overall
limits. The experiment uses 16 independent per-item limits only.

A Go client should be able to query with time.Time via signed Unix
seconds and nanoseconds and receive a UTC result plus explicit status.
Use separate civil fields and a named snapshot for local authoring.
Go's time.Date can select an offset before Occura sees a gap or fold.
A location name alone cannot authenticate the underlying rules.
A Go wrapper would need cgo measurements on realistic workloads before
choosing batch sizes. Test Linux, macOS and Windows target builds,
architecture-specific alignment, static linking and shared-library
distribution before committing to packaging. Keep generated headers,
target artifacts and optional bindings separate from the Rust crate.

### Phase 7 walkthrough

Consider a five-field cron dialect with minute precision and explicit
skip-gap and both-overlap defaults. Its parser owns the field grammar,
weekday numbering, and day-of-month versus weekday combination rule.
For `30 2 * * *` it supplies March 9, 2025 at 02:30 in New York to
Zone::preview. The gap classification is identical to RRULE's. The
dialect selects skip, so the next daily label is March 10 at 02:30.
An explicit shift-forward override instead produces March 9 at 03:30.
For `30 1 * * *`, November 2 yields 05:30Z and 06:30Z under both.
A cursor at 05:30Z must retain the second hit.

The reusable pieces are LocalDateTime, Zone, Preview, Policy and
Resolution. The adapter must define its own versioned defaults,
candidate generation, search bounds and error semantics. The current
Context compiles Gregorian Schedule values and carries RRULE-specific
profile names. Keep that layer separate from the resolver. Cron gains
no implicit DTSTART, COUNT, UNTIL or BYSETPOS. No cron parser, Go
binding, or stable external ABI ships with this work.
