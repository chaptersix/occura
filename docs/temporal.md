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

* `end < start` means `end = start`, so an unset `end` selects one value.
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
than 200 bytes is `Invalid`. More than 1,024 ranges in a field, or more
than 1,024 calendars, intervals or exclusions in a spec, is `InputLimit`.
That limit is Occura's.

A local civil label matches a calendar when every field matches.

```
second ∈ S ∧ minute ∈ M ∧ hour ∈ H ∧ day ∈ D ∧ month ∈ Mo ∧ weekday ∈ W ∧ year ∈ Y
```

Day of month and day of week are conjoined. A day of month beyond the
length of a month never matches in that month.

An **empty year list selects every year**. Any other empty field selects
nothing, so the calendar never matches. This is what the server does with
the message as sent. The defaults that Temporal SDKs and the string form
apply (second, minute and hour 0; every day, month and weekday) are
available as `Calendar::daily()`.

As an inclusion, a calendar matches no label in a local year after 2100,
whatever its year field. The server's search stops there. As an exclusion
it has no such limit.

### Intervals

An interval has a period `every` and a `phase`, both in whole seconds, with
`every ≥ 1` and `0 ≤ phase < every`. Otherwise it is `Invalid`. It matches
the instants

```
unix_seconds = n × every + phase      for every integer n
```

Intervals ignore the zone.

The server takes durations with nanoseconds, requires an interval of at
least one second and a phase below the interval, and then truncates both
to whole seconds. An adapter truncates first and reduces the phase modulo
the period.

### Bounds

`lower` is `start_time`, or 1970-01-01T00:00:00Z when it is absent.
`upper` is the earlier of `end_time` and 2100-12-31T23:59:59Z. Both bounds
are inclusive. The server compares at whole seconds, so an adapter rounds
a fractional `start_time` and `end_time` down.

### Exclusions

An occurrence is removed when its instant matches any exclusion calendar.
Intervals cannot be excluded by an interval, only by a calendar.

## Zones and daylight saving time

Calendars are matched against the wall clock of the spec's zone. The
[API](https://pkg.go.dev/go.temporal.io/api@v1.64.6/schedule/v1#ScheduleSpec)
describes this as literal matching with no special handling of daylight
saving time. A 02:30 calendar does not fire on the day that has no 02:30,
and a 01:30 calendar fires twice on the day that has two.

That is Occura's `LITERAL_CLOCK` policy: gap Skip, overlap Both. It is the
default of `Spec::compile_in`. Labels become instants through the same
zone and policy layer as RRULE and cron labels. A caller policy replaces
the default for inclusions and exclusions alike.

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

`Next::KnownEmpty` is returned for a spec with no calendar and no
interval. `Next::Exhausted` means nothing later is in the set.

## Differences from the server

Occura follows the documented meaning. Server v1.33.0 departs from it in
three places. Its membership test (`compiledCalendar.matches`, used for
exclusions) is literal everywhere; only its search differs.

* **Irregular zone changes.** The server's search assumes that a gap is a
  whole number of hours and that an overlap is exactly one hour starting
  on the hour. In zones with other changes it can return a time whose
  wall clock does not match the calendar, or miss the second copy of a
  repeated time. Australia/Lord_Howe (30 minutes) and the 2011 date-line
  change of Pacific/Apia (a skipped day) are examples. Occura matches
  literally there.
* **Intervals before the first period.** The server divides with
  truncation toward zero. For a cursor earlier than `phase` seconds after
  1970-01-01T00:00:00Z it skips the occurrence at `phase`, and with a
  `start_time` before 1970 it can skip one period. Occura uses the
  mathematical set on the whole range.
* **Unbounded exclusion search.** See [Queries and work](#queries-and-work).

## Not covered

No Lean theorem and no Kani harness covers this module. Its evidence is
the [independent model](../design/temporal_reference.rs), properties, and
recorded results from the server. See [testing](testing.md).
