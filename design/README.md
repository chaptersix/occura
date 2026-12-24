# Occura API proposal 1

**Decision for review.** Give Rust callers a typed schedule and immutable query
plan. Use an optional versioned JSON document to exchange original schedules.
Consume Temporal's existing protobuf messages in an adapter. No new protobuf
schema, RPC service, global clock, or runtime dependency is required.

The [editor and DST proposal](editors.md) covers visual authoring, lossless edits and shared clock policies.

The [calendar plan](calendar.md) covers event lengths, overrides and reading iCalendar files. Nothing in it is implemented.

The [survey](survey.md) explains why. The [language contracts](languages.md)
describe what each adapter must preserve. The [wire proposal](wire.md)
defines a small interchange experiment. This is design work outside the
published crate. The runnable experiments cover explicit instants, wire structure and isolated zone transitions.

## Caller experience

Proposed Rust spelling for text input, with caller-supplied immutable context
and limits. The input is an iCalendar recurrence fragment, not a complete event.

```rust,ignore
let source = Source::ical(
    "DTSTART:20250101T090000Z\r\nRRULE:FREQ=DAILY;COUNT=3\r\nEXDATE:20250102T090000Z\r\n"
);
let schedule = Schedule::include(source);
let plan = schedule.compile(&context, limits.compile)?;
let hit = plan.next(jan_1_at_09_utc, limits.work)?; // Jan 3 at 09:00 UTC
let page = plan.between(jan_1_at_09_utc..jan_3_at_09_utc, limits.page)?; // Jan 1
let present = plan.matches(jan_2_at_09_utc, limits.work)?; // false
```

A builder can also take an explicitly typed rule and start without parsing
text. A bare RECUR value needs a separate typed anchor. Never infer today.
A validated schedule can be evaluated once with the same arguments as
compile plus query. The convenience call must be equivalent to compiling
and immediately querying. Reuse a plan for repeated queries. A plan may
simply borrow validated inputs. No persistence, mutable cursor or cache is
required. Keep the current calendar utilities usable without allocation.

| Proposed operation | Result and contract |
|---|---|
| parse(source, syntax_limits) | Language-specific syntax with original bytes and locations. No clock or zone lookup. |
| validate(schedule, context, limits) | Validated schedule or located diagnostics. Resolve policy compatibility, required anchors and external data. |
| compile(schedule, context, limits) | Immutable plan, including validation. Bind exact data versions. |
| next(after, work) | Earliest instant strictly greater than after, KnownEmpty, Exhausted or error. |
| between(start..end, limits) | Increasing unique instants in [start,end). Equal bounds succeed with no items. Reversed bounds fail. |
| matches(at, work) | Exact membership, including exclusions. Never infer it by subtracting a tick at the minimum instant. |

Use a signed Unix second and a nonnegative nanosecond fraction below 10⁹,
ordered lexicographically. For −0.25 seconds use (−1, 750000000). Keep
civil dates, floating times, zoned local times and instants distinct. Require
an explicit projection for date-only or floating input before instant queries.
Until leap seconds have a specified representation, report unsupported input.
Calendar arithmetic outside the representable domain returns OutOfRange.

**Outcomes.** An empty inclusion list is KnownEmpty. A plan can also certify
emptiness, for example after subtracting all explicit dates. Exhausted asserts
no later hit, without claiming global emptiness. A page can be empty even if
the schedule has future hits. A boolean false is conclusive. Invalid input,
unsupported features, missing context, policy resolution errors, numeric
overflow and budget exhaustion are errors. Diagnostics carry a stable code,
source index and side, plus an original UTF-8 byte span or structured field
path when applicable. Keep prose separate from machine-readable codes.

**Bounds.** Cap input bytes, unfolded line size, node/list counts and nesting
before expansion. Charge deterministic units for candidate generation, zone
lookups and set operations. Define a versioned accounting schedule per engine
before promising budget portability. A work failure returns an error without
a partial page. A positive output cap is separate. Return More(last) only
after proving another hit in range, otherwise Complete. Resume strictly after
last with the same plan and end. Never add a tick to a maximal timestamp.
Seek by calendar period where possible. COUNT needs a proven rank or bounded
fallback. An arbitrary search horizon cannot establish exhaustion.

## Executable interface experiment

[prototype.rs](prototype.rs) exercises callers against already resolved finite
sets. It uses the standard library in isolation, counts one unit per inspected
item, and deliberately does no parsing. It chooses no production data structure.
Compare with [the predicate model](../formal/Occurrences.lean).

```sh
cargo test --locked --manifest-path design/Cargo.toml
```

## Cross-language boundary

Start with Rust values in-process. A Go binding could pass a length-delimited
document once, then issue typed queries with caller-owned buffers and explicit
status codes. An optional immutable handle would need explicit release,
concurrency rules, ABI versioning, panic containment and no retained Go
pointers. Compare that with a stateless batched call before choosing an FFI
framework. Benchmark decoding, allocation, crossing cost and historical seeks
separately. Keep execution policy, persistence and jitter outside nominal time
selection. Do not decode or reparse a schedule for every hit in a page.
