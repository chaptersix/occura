# Temporal schedule specs

Occura evaluates the time-selection part of a Temporal
[`ScheduleSpec`](https://pkg.go.dev/go.temporal.io/api@v1.64.6/schedule/v1#ScheduleSpec)
under `occura::recurrence::temporal`. The profile is `temporal-calendar-v1`.
It gives the **nominal** times of a spec: the times a schedule matches
before jitter, catchup or overlap handling.

Sources were read on 2026-12-21: `go.temporal.io/api` v1.64.6
(`schedule/v1/message.proto`) and `go.temporal.io/server` v1.33.0
(`service/worker/scheduler/spec.go` and `calendar.go`). Behaviour marked
*observed* was executed against that server release.

## Scope

| `ScheduleSpec` field | Status |
|---|---|
| `structured_calendar` | `Calendar` |
| `interval` | `Interval` |
| `exclude_structured_calendar` | `Spec::exclude` |
| `start_time`, `end_time` | `Spec::starting`, `Spec::ending` |
| `timezone_name` | the `Zone` given to `Spec::compile_in` |
| `timezone_data` | not yet: build a `Zone` from the transitions |
| `cron_string`, `calendar`, `exclude_calendar` | not yet: text forms that the server compiles to the fields above |
| `jitter` | not represented: it moves the execution, not the nominal time |

The input is typed Rust values. Occura does not decode protobuf. An
adapter maps a message to these values and must reject what it cannot
carry.

## Model

A spec denotes a set of UTC instants at whole seconds.

```
occurrences = ((⋃ calendars ∪ ⋃ intervals) ∩ [lower, upper]) ∖ ⋃ exclusions
```

A spec without a calendar or an interval is empty.

### Calendars

A calendar has seven fields. Each field is a list of ranges. A range has
`start`, `end` and `step`, as in the protobuf message.

* An `end` of zero below `start` is unset and means `end = start`, so
  the range selects one value.
* `step = 0` means `step = 1`.
* A range selects `start`, `start + step`, … up to `end`.

| Field | Values |
|---|---|
| second | 0–59 |
| minute | 0–59 |
| hour | 0–23 |
| day of month | 1–31 |
| month | 1–12 |
| year | 2000–2100 |
| day of week | 0–6, 0 = Sunday |

Validation follows the server. A range is `Invalid` when `start` is
outside the field's values, when `end` is not zero and is below `start`
or above the field's maximum, or when `step` is negative. A comment longer
than 200 bytes is `Invalid`. More than 1,024 ranges in one field, or more
than 1,024 calendars, 1,024 intervals or 1,024 exclusions in a spec, is
`InputLimit`. Those limits are Occura's. An input with both faults reports
whichever is reached first.

A local civil label matches a calendar when every field matches.

```
second ∈ S ∧ minute ∈ M ∧ hour ∈ H ∧ day ∈ D ∧ month ∈ Mo ∧ weekday ∈ W ∧ year ∈ Y
```

Day of month and day of week are conjoined. A day of month beyond the
length of a month never matches in that month.

An **empty year list selects every year**, including years before 2000
when `start_time` allows them. Any other empty field selects
nothing, so the calendar never matches. This is what the server does with
the message as sent. The defaults that Temporal SDKs and the string form
apply (second, minute and hour 0; every day, month and weekday) are
available as `Calendar::daily()`.

As an inclusion, a calendar matches no label in a local year after 2100,
whatever its year field. The server's search stops there. As an exclusion
it has no such limit. The limit applies to the label, before any policy
moves it.

### Intervals

An interval has a period `every` and a `phase`, both in whole seconds, with
`every ≥ 1` and `0 ≤ phase < every`. Otherwise it is `Invalid`. It matches
the instants

```
unix_seconds = n × every + phase      for every integer n
```

Intervals ignore the zone. A period longer than Occura's time axis, years
0001 through 9999, is `OutOfRange`.

The server takes durations with nanoseconds, requires an interval of at
least one second and a phase below the interval, and then truncates both
to whole seconds. An adapter truncates first and reduces the phase modulo
the period.

### Bounds

`lower` is `start_time`, or 1970-01-01T00:00:00Z when it is absent.
`upper` is the earlier of `end_time` and 2100-12-31T23:59:59Z. Both bounds
are inclusive. The server compares at whole seconds, so an adapter rounds
a fractional `start_time` and `end_time` down. A spec whose end precedes
its start is empty.

### Exclusions

An occurrence is removed when its instant matches any exclusion calendar:
when some label of that calendar resolves to the instant. Under the
default policy that is the instant's own wall clock. An interval cannot
be an exclusion.

## Zones and daylight saving time

Calendars are matched against the wall clock of the spec's zone. The
[API](https://pkg.go.dev/go.temporal.io/api@v1.64.6/schedule/v1#ScheduleSpec)
describes this as literal matching with no special handling of daylight
saving time. A 02:30 calendar does not fire on the day that has no 02:30,
and a 01:30 calendar fires twice on the day that has two.

That is Occura's `LITERAL_CLOCK` policy: gap Skip, overlap Both. It is the
default of `Spec::compile_in`. Labels become instants through the same
zone and policy layer as RRULE and cron labels. A caller policy replaces
the default for inclusions and exclusions alike. With `Gap::Error` or
`Overlap::Error`, a query fails with `MissingTime` or `RepeatedTime` when
such a label could resolve inside the queried window, as for cron.

Without a zone, labels are UTC, as for a spec with no `timezone_name`.

## Queries and work

`SpecPlan` answers the same queries as the other plans: strict successor,
membership, and pages over half-open UTC windows with `resume`. It
implements `Occurrences`, so it can be a member of a `RecurrenceSet`.

Work follows `RecurrenceSet`. The plan charges one unit for each query it
makes of a calendar, interval or exclusion, and passes its remaining
budget to that query. A spec whose exclusions remove a long run of
candidates pays for each candidate and ends with `BudgetExceeded`, where
the server would keep searching up to its configured iteration limit.

The heap that a page query uses is proportional to the page size, plus a
few words for each interval. It does not grow with the page size times the
number of members. A spec with both calendars and exclusions can also hold
calendar candidates that an exclusion may remove, at most in proportion to
the remaining work.

`Next::KnownEmpty` is returned for a spec with no calendar and no
interval. `Next::Exhausted` means nothing later is in the set.

## Differences from the server

Occura follows the documented meaning. The server's membership test
(`compiledCalendar.matches`, which it uses for exclusions) is literal
everywhere. Its search (`compiledCalendar.next`) is not, and neither is its
interval arithmetic. Each difference below was *observed* in the
[recorded results](testing.md#temporal), and in every recorded case that
differs the independent model agrees with Occura.

* **Repeated hours at or east of Greenwich.** The search assumes that
  Go's `time.Date` resolves a repeated wall-clock time to its earlier
  instant. Go does that only where the offset after the change is
  negative. In Europe/London and Australia/Sydney the server can skip one
  of the two copies or return a time one hour late. 28 of 834 recorded
  cases in those two zones differ. America/New_York and America/Sao_Paulo
  overlaps agree.
* **Gaps that cover local midnight.** The search reads the weekday from
  the missing midnight label, which Go places on the previous day. A
  calendar restricted to Saturdays fired on Sunday 2018-11-04 in
  America/Sao_Paulo, where the clock went from 00:00 to 01:00.
* **Other irregular changes.** The search assumes that a gap is a whole
  number of hours and that an overlap is exactly one hour starting on the
  hour. Around the 30-minute changes of Australia/Lord_Howe, the 15-minute
  change of Asia/Kathmandu in 1986 and the day that Pacific/Apia skipped
  in 2011, it returns times whose wall clock does not match the calendar.
  Near Apia's skipped day its results can also repeat or move backwards.
* **Intervals before the first period.** The server divides with
  truncation toward zero. For a cursor earlier than `phase` seconds after
  1970-01-01T00:00:00Z it skips the occurrence at `phase`, and with a
  `start_time` before 1970 it can skip one period.
* **Unbounded exclusion search.** See [Queries and work](#queries-and-work).
* **Exclusion ranges.** The server validates the ranges of inclusion
  calendars only. Occura validates exclusion calendars the same way and
  rejects one the server would accept with out-of-range values.

The search and the interval arithmetic are unchanged in the release
candidate v1.34.0-171.0-rc.20261217112302, read on the same day. The
repeated-hour and midnight-gap behaviour is reported upstream as
[temporalio/temporal#13024](https://github.com/temporalio/temporal/issues/13024),
which was open with fixes in review on that day. Occura does not reproduce
any of these, and its tests include the cases reported there.

Elsewhere the two agree: all 1,250 recorded cases in UTC, America/New_York
and Asia/Kolkata, and 2,471 of the 2,500 recorded regular cases.

## Not covered

[Temporal.lean](../formal/Temporal.lean) proves the interval arithmetic,
range normalization and the successor search over inclusions, bounds and
exclusions, given exact calendar searches. See
[verification](verification.md#temporal-specs) for its scope. The
correspondence between the Rust code and that model is not proved, and
paging, membership and work accounting are not modelled. No Kani harness
covers this module.

The other evidence is the
[independent model](../design/temporal_reference.rs), properties, a fuzz
target and recorded results from the server. See
[testing](testing.md#temporal).

The recorded results use Go 1.27.5 with IANA 2026c, and Occura's bundled
zones are 2026f. A rule that differed between the two would appear as an
unexplained difference, and the comparison finds none.
