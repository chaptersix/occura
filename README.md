# Occura

*Time, formally defined.*

Occura provides deterministic Gregorian calendar arithmetic in Rust. This
calendar API works without the standard library, allocation or dependencies.

```rust
use occura::{days_in_month, is_leap_year, is_valid_date, CalendarError};

assert!(is_leap_year(2000));
assert_eq!(days_in_month(1900, 2), Ok(28));
assert!(!is_valid_date(2025, 2, 29));
assert!(is_valid_date(2024, 2, 29));
assert_eq!(days_in_month(2024, 13), Err(CalendarError::InvalidMonth(13)));
```

The proleptic Gregorian calendar applies today's leap-year rule even before
1582. Years span the full signed 32-bit range, with year 0 representing
1 BCE and year −1 representing 2 BCE. Months and days start at 1.

## Recurrence preview

The development branch adds an experimental RFC 5545 subset. The published
0.1.0-alpha.1 release contains only the Gregorian utilities above.

```rust
# #[cfg(feature = "recurrence")]
# {
use occura::recurrence::{Instant, Limits, Next, RRule, Schedule};

let jan = Instant::utc(2025, 1, 31, 9, 0, 0)?;
let feb = Instant::utc(2025, 2, 28, 9, 0, 0)?;
let rule = RRule::parse("FREQ=MONTHLY;BYDAY=-1FR;COUNT=3")?;
let schedule = Schedule::from_rule(jan, rule)?;

let plan = schedule.compile()?;
let limits = Limits::default();
assert_eq!(plan.next(jan, limits.work)?, Next::At(feb));
assert!(plan.matches(feb, limits.work)?);
assert_eq!(plan.between(jan..feb, limits)?.items, [jan]);
# }
# Ok::<(), Box<dyn std::error::Error>>(())
```

By default, sub-daily rules in a zone step through local clock labels, so a
DST change can merge or omit occurrences. In New York on 10 March 2024,
"every 30 minutes, six times" from 01:00 yields four instants under the
default RFC policy. Compile with `PRE_TRANSITION.elapsed()` to step in real
time instead, which yields six. The `Schedule::compile_in` documentation has
worked examples.

The default recurrence feature requires an allocator. Use
`--no-default-features` for just the Gregorian functions. Enable `iana`
for an embedded timezone database and `std` for direct `SystemTime` queries. See [the engine contract](docs/engine.md)
for limitations, [the conformance matrix](docs/conformance.md) for coverage,
[testing](docs/testing.md) for model and fuzz tests, and
[verification](docs/verification.md) for the exact scope of the proofs.
The core Lean models run in CI. So does a
[Verus](https://github.com/verus-lang/verus) proof of one Rust function,
the successor across a single offset change. An earlier Anneal experiment, which checked
selected Rust functions on a pinned compiler, is archived on the
`archive/anneal-experiment` branch. End-to-end verification of the recurrence
engine remains open.
Cron expressions are evaluated under six versioned dialect profiles
(POSIX, Vixie, Quartz, EventBridge, Kubernetes and Temporal), described in
[cron profiles](docs/cron.md). `RecurrenceSet` combines RRULE and cron
plans by instant. The nominal times of a Temporal `ScheduleSpec` (calendars,
intervals, cron strings, exclusions and bounds) are evaluated as described in
[Temporal schedule specs](docs/temporal.md). See
[the architecture](docs/architecture.md) for what the formats share.
Bindings to other languages share [the host API](docs/host.md), an
unpublished crate with one entry point and flat status codes. Two of them are
[a WebAssembly module](docs/wasm.md) with a TypeScript wrapper and
[a Python package](bindings/python/README.md), which is unpublished as well.
A scheduler that stores the next time of each schedule can follow
[the stored index recipe](docs/stored-index.md).
See [performance measurements](docs/performance.md) for query latency,
allocation checks and the million-schedule workload.

## Stability

Occura is alpha software. The API and recurrence behaviour may change
between releases. The [changelog](CHANGELOG.md) lists changes, including
those to observable behaviour. The minimum supported Rust version is 1.85.

Licensed under Apache-2.0.
