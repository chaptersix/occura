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

The development branch adds experimental recurrence support. The published
0.1.0-alpha.1 release contains only the Gregorian utilities above. The crate
reads:

* rules: DTSTART, RRULE, RDATE and EXDATE lines of an [RFC 5545
  subset](docs/engine.md),
* cron expressions under six versioned dialect profiles (POSIX, Vixie, Quartz,
  EventBridge, Kubernetes and Temporal), described in [cron
  profiles](docs/cron.md),
* the nominal times of a Temporal `ScheduleSpec` (calendars, intervals, cron
  strings, exclusions and bounds), as [Temporal schedule
  specs](docs/temporal.md) describes,
* [calendar files](docs/icalendar.md), with the feature `ical`: events, to-dos
  and journal entries with their changed and cancelled instances.

What is refused is in [the conformance matrix](docs/conformance.md).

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

A calendar file is read from its octets, with one series for each event. This
one has a daily meeting of which the second is moved. `IanaZones` needs the
feature `iana`.

```rust
# #[cfg(all(feature = "ical", feature = "iana"))]
# {
use occura::recurrence::ical::Stream;
use occura::recurrence::{IanaZones, Instant, Limits, PRE_TRANSITION};

let file = b"BEGIN:VCALENDAR\r\n\
    VERSION:2.0\r\n\
    BEGIN:VEVENT\r\n\
    UID:standup@example.com\r\n\
    DTSTART;TZID=America/New_York:20240603T090000\r\n\
    DURATION:PT15M\r\n\
    RRULE:FREQ=DAILY;COUNT=3\r\n\
    END:VEVENT\r\n\
    BEGIN:VEVENT\r\n\
    UID:standup@example.com\r\n\
    RECURRENCE-ID;TZID=America/New_York:20240604T090000\r\n\
    DTSTART;TZID=America/New_York:20240604T100000\r\n\
    END:VEVENT\r\n\
    END:VCALENDAR\r\n";

let start: Instant = "20240601T000000Z".parse()?;
let end: Instant = "20240701T000000Z".parse()?;
let stream = Stream::read(file)?;
let mut events = Vec::new();
for event in stream.events() {
    let series = event.compile(&IanaZones, None, PRE_TRANSITION)?;
    let page = series.overlapping(start..end, Limits::default())?;
    let starts: Vec<_> = page.items().iter().map(|item| item.start().to_string()).collect();
    events.push((event.uid(), starts));
}
let starts = ["20240603T130000Z", "20240604T140000Z", "20240605T130000Z"];
assert_eq!(events, [(Some("standup@example.com"), starts.map(String::from).to_vec())]);
# }
# Ok::<(), Box<dyn std::error::Error>>(())
```

A VTIMEZONE of the file is used only through `Event::compile_with`, see [zones
from a VTIMEZONE](docs/icalendar.md#zones-from-a-vtimezone).

The default recurrence feature requires an allocator. Use
`--no-default-features` for just the Gregorian functions. Enable `iana`
for an embedded timezone database and `std` for direct `SystemTime` queries. See [the engine contract](docs/engine.md)
for limitations, [testing](docs/testing.md) for model and fuzz tests, and
[verification](docs/verification.md) for the exact scope of the proofs.
CI checks three things. Lean proves laws of mathematical models of the
algorithms. [Verus](https://github.com/verus-lang/verus) proves stated
contracts of selected Rust functions: the Gregorian calendar, the arithmetic
of period selection, the successor across a single offset change, DST resolution of a local label, the validation and lookup of a
transition table, and the lower bound of the overlap search. Independent reference models, property tests and fuzzers
test the rest. An earlier Anneal experiment, which checked
selected Rust functions on a pinned compiler, is archived on the
`archive/anneal-experiment` branch. End-to-end verification of the recurrence
engine remains open.
`RecurrenceSet` combines RRULE and cron plans by instant. See
[the architecture](docs/architecture.md) for what the formats share.
Bindings to other languages share [the host API](docs/host.md), an
unpublished crate with one entry point for every text format, another for
calendar files and flat status codes. Among the bindings are
[three WebAssembly modules](docs/wasm.md) with a TypeScript wrapper, the second
of which also opens calendar files and the third Temporal specs,
[a Python package](bindings/python/README.md) and
[a Go package](bindings/go/README.md). None is published.
A scheduler that stores the next time of each schedule can follow
[the stored index recipe](docs/stored-index.md).
See [performance measurements](docs/performance.md) for query latency,
allocation checks and the million-schedule workload.

## Stability

Occura is alpha software. The API and recurrence behaviour may change
between releases. The [changelog](CHANGELOG.md) lists changes, including
those to observable behaviour. The minimum supported Rust version is 1.85.

Licensed under Apache-2.0.
