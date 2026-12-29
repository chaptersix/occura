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
| `cron_string` | `CronString`, kept as text and evaluated by the cron engine |
| `calendar`, `exclude_calendar` | not yet: text forms that the server compiles to the fields above |
| `jitter` | not represented: it moves the execution, not the nominal time |

The input is typed Rust values. Occura does not decode protobuf. An
adapter maps a message to these values and must reject what it cannot
carry.

## Model

A spec denotes a set of UTC instants at whole seconds.

```
occurrences = ((⋃ calendars ∪ ⋃ intervals ∪ ⋃ cron strings) ∩ [lower, upper]) ∖ ⋃ exclusions
```

A spec without a calendar, an interval or a cron string is empty.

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
than 1,024 calendars, 1,024 intervals, 1,024 cron strings or 1,024
exclusions in a spec, is `InputLimit`. Those limits are Occura's. An input with both faults reports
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

### Cron strings

A cron string is a member of the spec beside its calendars and intervals.
Occura keeps the text. `CronString::source` returns it unchanged, and the
string is never rewritten into `Calendar` ranges. It is parsed as
`cron::Dialect::Temporal` and its labels are found by the cron engine.
The server instead compiles each string to a structured calendar or an
interval and discards the text. The two must select the same times, apart
from the [differences](#differences-from-the-server) listed below.

A string is at most 1,024 bytes as supplied, before any trimming
(`InputLimit`, Occura's limit, checked first). It is read in this order.

1. **Trim.** Unicode whitespace (the `White_Space` property) is removed
   from both ends.
2. **Zone prefix.** If the text now begins with `TZ=` or `CRON_TZ=`, the
   prefix runs to the first space (U+0020). A prefix with no space after
   it is `Invalid`. The zone name is the text between the first `=` and
   that space. An empty name is `Unsupported`: the server reads it as no
   prefix. The rest of the text continues at step 3. Only a space ends
   the prefix, and the name is not examined: `TZ=a#b 0 0 * * *` names the
   zone `a#b`, and a tab after the name becomes part of it.
3. **Comment.** The text is cut at its first `#`. What follows is the
   comment. Both parts are trimmed as in step 1.
4. **Interval form.** If the text begins with `@every`, it is an
   [interval](#every). Otherwise it is the field form.
5. **Names.** A text that is exactly one of these, in lower case, stands
   for the fields beside it.

   | Text | Fields |
   |---|---|
   | `@yearly`, `@annually` | `0 0 1 1 *` |
   | `@monthly` | `0 0 1 * *` |
   | `@weekly` | `0 0 * * 0` |
   | `@daily`, `@midnight` | `0 0 * * *` |
   | `@hourly` | `0 * * * *` |

6. **Fields.** The text is split on runs of Unicode whitespace. There must
   be five, six or seven fields, otherwise the string is `Invalid`.

   | Count | Fields |
   |---|---|
   | 5 | minute, hour, day of month, month, day of week |
   | 6 | minute, hour, day of month, month, day of week, year |
   | 7 | second, minute, hour, day of month, month, day of week, year |

   A missing second field is `0`. A missing year field is `*`. Note that
   the sixth field is the year, not the second.
7. **Comment length.** In the field form, names included, a comment
   longer than 200 bytes after trimming is `Invalid`.

If a string has an `Invalid` part the result is `Invalid`, even when
another part is `Unsupported`.

#### Field grammar

A field is a list of items separated by `,`. An empty item is `Invalid`.
A year field that is exactly `*` selects every year, as an empty year list
does in a calendar. Every other field selects the union of its items.

```
item  = body [ "/" step ]
body  = "*" | value | value "-" value
```

| Item | Selects |
|---|---|
| `*` | `min`, `min + 1`, … `max` |
| `a` | `a` |
| `a-b` | `a`, `a + 1`, … `b` |
| `*/n` | `min`, `min + n`, … up to `max` |
| `a/n` | `a`, `a + n`, … up to `max` |
| `a-b/n` | `a`, `a + n`, … up to `b` |

| Field | `min`–`max` | Names |
|---|---|---|
| second, minute | 0–59 | |
| hour | 0–23 | |
| day of month | 1–31 | |
| month | 1–12 | `january` … `december` |
| day of week | 0–7 | `sunday` … `saturday` = 0 … 6 |
| year | 2000–2100 | |

* A **number** is one or more ASCII digits with an optional leading `+`.
  Leading zeros are allowed. This is Go's `strconv.Atoi` without the `-`
  sign, which the grammar reads as a range.
* A **name** is any prefix of a month name of at least three letters
  (`jan`, `sept`, `december`), or any prefix of a weekday name of at
  least two letters (`mo`, `thurs`, `sunday`), in any ASCII case. Names
  can be the ends of a range and can carry a step.
* A value must lie in `min`–`max`. In `a-b`, `b` must also be at least
  `a`. Anything else is `Invalid`: `60` for a minute, `fri-mon`, `5-`,
  `-5`, a third value (`1-5-7`).
* A step is a number from 1 through 2^63 − 1. A step of zero, a second
  `/` and a missing step are `Invalid`.
* Any other text is `Invalid`. That includes `?`, `L`, `W`, `*5`, names
  in the other fields and names shorter than the minimum.
* A `#` never reaches a field, because it starts the comment. `0 0 * * 5#3`
  is `0 0 * * 5` with the comment `3`.
* A name that is valid only once U+0130 (İ) is read as `i` is
  `Unsupported`. The server lower-cases with Unicode rules and accepts
  `FRİ`. Every other rule still applies to the value so read, so
  `FRİ-mon` is `Invalid`.

**Day of week 7 is Sunday.** After the values of an item are selected, 7
becomes 0. So `5-7` is Friday, Saturday and Sunday, `1-7` is every day,
and `7/2` is Sunday. An item `a/n` runs to 7, so `fri/2` is Friday and
Sunday. A range must still ascend as written: `fri-sun` is `Invalid`,
because `sun` is 0, and `fri-7` is the way to write it.

A label matches when every field matches, exactly as for a calendar:

```
second ∈ S ∧ minute ∈ M ∧ hour ∈ H ∧ day ∈ D ∧ month ∈ Mo ∧ weekday ∈ W ∧ year ∈ Y
```

**Day of month and day of week are conjoined.** `0 0 13 * fri` fires on
Friday the 13th only. This is a rule of the Temporal dialect, stated in
the API documentation of `cron_string`. `cron::Dialect::Vixie` reads the
same text as the 13th of every month and every Friday, because classic
cron takes the union when neither day field starts with `*`.

Like a calendar, a field-form string matches no label in a local year
after 2100 as an inclusion.

#### `@every`

```
"@every" SP interval [ "/" [ phase ] ]
```

The word before the first space must be `@every`, and what follows that
space, up to the end of the text, is cut at its first `/` into an interval
and a phase. Nothing is trimmed, so a second space or a space beside the
`/` is `Invalid`. A text with no space at all is `Invalid`, whatever its
first word. A longer first word that begins with `@every` and is followed
by a space, such as `@everything 90m`, is `Unsupported`: the server
accepts any such word. An empty phase means no phase.

```
duration  = [ "+" | "-" ] ( "0" | 1*( digits unit ) )
unit      = "ns" | "us" | "µs" | "μs" | "ms" | "s" | "m" | "h" | "d"
```

`µ` is U+00B5 and `μ` is U+03BC. A day is 24 hours. The value is the sum
of the components, in nanoseconds. A duration that does not fit the
grammar, or whose value exceeds 2^63 − 1 nanoseconds, is `Invalid`. So is
a duration with a `-` sign and a value other than zero.

A component may also carry a decimal fraction with at least one digit:
`1.5h`, `.5d`, `1.h`. A duration that fits the grammar once fractions are
allowed is `Unsupported`, and its value is not examined, nor its sign. The
API documents decimal integers only, and the server's result depends on
Go's floating-point rounding.

With both values known, the interval must be at least one second and the
phase must be less than the interval, otherwise the string is `Invalid`.
Neither is checked when either duration has a fraction, so
`@every 500ms/1.5s` is `Unsupported`.
The comparison uses nanoseconds. Then both are truncated to whole seconds
and the phase is reduced modulo the interval, which gives an
[interval](#intervals). `@every 1500ms/1200ms` is every second.

A zone prefix before `@every` is `Unsupported`. The server discards it,
which then conflicts with the same prefix on a field-form string in the
same spec. The comment of an `@every` string has no length limit.

`CronString::interval` returns the interval. The text remains available
from `CronString::source`.

#### The zone prefix

On the server a prefix names the zone of the whole spec, not of one
string. The rule there is:

* Every cron string of a spec must carry the same zone name, or none may
  carry one. `@every` counts as carrying none.
* If they carry one and the spec has a `timezone_name`, the two must be
  equal as text. `timezone_data` must be absent.
* If they carry one and the spec has no `timezone_name`, the name becomes
  the spec's `timezone_name`.

Occura follows this. `CronString::zone_name` reports the name and
`Spec::zone_name` reports the name its cron strings agree on. Cron strings
are added one at a time. Adding one whose name differs from the others,
one with a name when the others have none, or one without a name when the
others have one, is `Invalid`. The first fault in the order of the
strings is the one reported. Occura does not load zones, so the
caller resolves the name and passes the zone:

* `Spec::compile_in(zone, …)` is `Invalid` unless `zone.name()` equals the
  name.
* `Spec::compile()` is `MissingZone` for a spec whose cron strings name a
  zone.

The zone is never applied to one member. An adapter that receives
`timezone_data` with a prefixed cron string must reject the spec.

`cron::Cron::parse(Dialect::Temporal, …)` gives the label set of a
field-form string by itself, with the same two checks in `Cron::compile`
and `Cron::compile_in`. The bounds of a spec, 1970 and 2100, do not apply
there. An `@every` string has no fields and is `Unsupported` as a `Cron`.

### Bounds

`lower` is `start_time`, or 1970-01-01T00:00:00Z when it is absent.
`upper` is the earlier of `end_time` and 2100-12-31T23:59:59Z. Both bounds
are inclusive. The server compares at whole seconds, so an adapter rounds
a fractional `start_time` and `end_time` down. A spec whose end precedes
its start is empty.

A rejected label counts if its span, from its first to its last projection, meets the
bounds. Both ends count: a bound equal to the first or the last projection meets the span,
and so do bounds that both lie strictly between the two. If the whole span lies before
`lower` or after `upper`, the label fails no query.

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
makes of a calendar, interval, cron string or exclusion. A cron string costs
what the calendar or interval with the same values costs. A spec whose exclusions remove a long run of
candidates pays for each candidate and ends with `BudgetExceeded`, where
the server would keep searching up to its configured iteration limit.

Under an error policy one member can fail where another has a start. The rules are
[those of a set](engine.md#when-a-member-of-a-set-fails), with the calendars, intervals
and cron strings as the included members and the exclusion calendars as the excluded
ones. An error wins among the first and an answer among the second. The order in which a
spec lists its members does not change the answer, the fault or the budget that a query
needs. How the budget is divided among the members is not specified beyond that.

A spec is still one plan with one length, not a set. In `matches` and the overlap query
an included calendar fails only for a label that counts by the starts of the whole spec,
as [the rule for a plan](engine.md#when-a-dst-error-affects-a-query) says:

* `matches` at a start of one calendar does not fail for a rejected label of another
  included calendar whose first projection is that start.
  The same holds if an exclusion calendar removes that start: `matches` is then false, as in
  a set of this plan and its exclusions. A plan of an RRULE with an EXDATE there fails.
  A set of two plans fails there, unless the plan of that label has the start too.
* A page of the overlap query does not fail for a label after its lookahead, although the
  calendar of that label has no earlier start. If the page meets several rejected labels,
  the one with the earliest first projection gives the fault, [as for every
  plan](engine.md#result), whatever its kind.

`between` and `resume` fail, as the overlap query does, for a rejected label that
projects first to a start in the last second that they search and that the page returns.
That second is the one before the end of the window, which is exclusive, or the second
`upper` itself, which is inclusive, if that is earlier. A spec is one plan, whose cutoff
there is the end of that second, and a set would search nothing after that start. In
Pacific/Apia, which left out December 30, 2011, daily 23:00 has a start at
2011-12-30T09:00:00Z, and the missing 23:00 projects first to it. With both errors the
window from there to 09:00:01Z fails with `MissingTime`, and so does the window to
12:00Z if `end_time` is 09:00:00Z.

An exclusion calendar is asked alone, so it fails at a start of the spec that is the first
projection of its rejected label. The label could resolve to that start and remove it. If
another exclusion calendar has the start, it is excluded all the same.

`next`, `between` and `resume` can read a calendar beyond the start that they return or
their lookahead, and fail for a label there. In every query `BudgetExceeded` comes before
the other faults, and the order of a set decides between faults at one instant.

If `next` returns no start, its cutoff is the end of the bounds, also after an excluded
start in their last second. In Pacific/Apia, with both errors, let a spec have daily 23:00
without December 29 at 23:00, and `end_time` 2011-12-30T09:00:00Z. `next` after
2011-12-30T08:59:59Z finds the start 09:00:00Z, which is excluded and is the last second of
the bounds. The missing 23:00 of December 30 projects first to 09:00:00Z, before the end of
that second, and last to 09:00:00Z on December 31. So `next` fails with `MissingTime`.

To find such a label, `next` asks each calendar and cron string once more after an excluded
start in that second, if the policy has an `Error`. So does the search that a set makes of
a spec, for the last second of its window too. Each of these queries costs work as any other.

The heap that a page query uses is proportional to the page size, plus a
few words for each interval. It does not grow with the page size times the
number of members. A spec with both calendars and exclusions can also hold
calendar candidates that an exclusion may remove, at most in proportion to
the remaining work.

`Next::KnownEmpty` is returned for a spec with no calendar, no interval
and no cron string. `Next::Exhausted` means nothing later is in the set.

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

The next differences concern [cron strings](#cron-strings). The server
compiles a string with `parseCronString` and `makeRange`
(`service/worker/scheduler/calendar.go`). Occura evaluates the text
directly, and the comparison evaluates the server's compiled form with
Occura as well, so a difference here is one of reading, not of search.

* **A weekday item from 1 through 7 loses Sunday.** `makeRange` turns a
  weekday item that ends at 7 into a range ending at 6 and adds a separate
  0 for Sunday, except where it takes the range to start at Sunday
  already. Its comment says that `0-7` or `1-7` "can turn into 0-6", but
  the code keeps the start, so an item with start 1, end 7 and step 1
  (`1-7`, `1/1`, `1-7/1`, `mon-7`) is compiled to 1–6. `0 0 * * 1-7` then
  never fires on a Sunday. `0-7`, `2-7` and `1-7/2` keep Sunday. Occura
  selects every day. 133 of the 2,000 recorded specs that mix cron strings
  with other members differ this way, and 42 of the 3,528 recorded text
  cases. With Sunday put back into the compiled form, every one of them
  agrees.
* **Steps of 2^31 or more.** The server reads a step as a Go `int` and
  stores it as an `int32`, which keeps the low 32 bits. `*/4294967296`
  becomes step 0, which it treats as 1 and so selects every value, where
  the documented meaning selects the first value only. A step whose low
  32 bits read as negative is rejected ("has invalid Step"). Occura
  accepts steps up to 2^63 − 1 with their written value. 102 recorded
  strings are accepted with other times and 98 are rejected by the
  server.
* **Text that Occura declines.** These are `Unsupported`, because the
  server accepts them and the API documentation gives them no meaning:
  a name that needs U+0130 read as `i` (6 recorded cases, all accepted by
  the server), a first word that only begins with `@every` (10), a
  decimal fraction in a duration (45, of which the server accepts 27), a
  zone prefix before `@every` (58, accepts 23) and an empty zone name
  (59, accepts 21). The server rejects the remainder for another fault
  that Occura does not reach.
* **Length.** Occura rejects a string longer than 1,024 bytes with
  `InputLimit`. The server has no such limit and accepted all 3 recorded
  strings of that length.

In the recorded text cases Occura and the server otherwise agree: 1,404
are accepted with the same times, 1,565 are rejected by both, 102 are
rejected by both for conflicting zone names, and 34 name a zone that
neither side can load. No recorded string that the profile calls
`Invalid` is accepted by the server. The model classes every one of the
3,528 as Occura does. No upstream report of the Sunday or step behaviour
was found in a search on 2026-12-22.

The search and the interval arithmetic are unchanged in the release
candidate v1.34.0-171.0-rc.20261217112302, read on the same day. The
repeated-hour and midnight-gap behaviour is reported upstream as
[temporalio/temporal#13024](https://github.com/temporalio/temporal/issues/13024),
which was open with fixes in review on that day. Occura does not reproduce
any of these, and its tests include the cases reported there.

Elsewhere the two agree: all 1,250 recorded cases in UTC, America/New_York
and Asia/Kolkata, and 2,471 of the 2,500 recorded regular cases.
Of the 2,000 recorded specs with cron strings, 1,867 have the same times
from the text and from the compiled form, and the server's own search of
its compiled form differs in 26, all in the two search classes above.

## Not covered

[Temporal.lean](../formal/Temporal.lean) proves the interval arithmetic,
range normalization and the successor search over inclusions, bounds and
exclusions, given exact calendar searches. See
[verification](verification.md#temporal-specs) for its scope. The
correspondence between the Rust code and that model is not proved, and
paging, membership and work accounting are not modelled. No Verus contract
covers this module.

[TemporalCron.lean](../formal/TemporalCron.lean) proves that the field
items select the documented values, that a weekday item from 1 through 7
is the whole week while the server's range is not, and that `@every`
gives the documented interval. The parser itself (trimming, the prefix,
the comment, names and durations as text) is not modelled.

The other evidence is the
[independent model](../design/temporal_reference.rs), properties, a fuzz
target and recorded results from the server. See
[testing](testing.md#temporal).

The recorded results use Go 1.27.5 with IANA 2026c, and Occura's bundled
zones are 2026f. A rule that differed between the two would appear as an
unexplained difference, and the comparison finds none.
