# Host API

`occura-host`, in [host](../host), is the layer that bindings to other
languages share. It has one entry point for every text format, an owned
handle and flat status codes. It contains no recurrence logic and no unsafe
code, and is not part of the published `occura` crate. Each format keeps
[its own semantics](architecture.md#formats-keep-their-semantics): the crate
selects the parser and translates the result.

| Call | Value |
|---|---|
| `open(format, text, start, zone, policy, length)` | A handle |
| `next(after, effort)` | The least occurrence strictly after `after` |
| `previous(before, effort)` | The greatest occurrence strictly before `before`. [Cron formats only](#previous-occurrence) |
| `matches(at, effort)` | Whether `at` is an occurrence |
| `between(start, end, max_items, effort)` | A page: the first occurrences in `[start, end)` and a cursor if there are more |
| `resume(start, end, last, max_items, effort)` | The page after the cursor `last` of the same window |
| `overlapping(start, end, max_items, effort)` | A page of the [occurrences that overlap](#overlapping-occurrences) `[start, end)`, with their ends |
| `resume_overlapping(start, end, last_start, last_key, max_items, effort)` | The page after the cursor `(last_start, last_key)` of the same window |
| `end_of(start, effort)` | The end of the occurrence at `start`, or nothing if none starts there |
| `unmatched(effort)` | The keys of the [changed instances that no rule contains](#calls-on-rows) |
| `versions()` | The [versions](#versions). It cannot fail |
| `open_temporal_spec(spec, zone, policy, length)` | A handle of [a Temporal spec](#temporal-specs) |
| `open_calendar(text, zone, policy, zones)` | The events of [a calendar file](#calendars), one per row |

The same schedules can be queried [many at a time](#batches).

Every result is a [status code](#status-codes) and, for status 0 alone, a
value. In Rust that is `Result<T, Stop>`, where `Ok` is status 0 and `Stop`
holds the status and a [reason code](#reason-codes). `Status::of` gives the
status of either.

A batch gives the two codes as numbers. `Status::from_code` and
`Detail::from_code` turn them back, with nothing for a number that they do not
know, and `status_message(status, reason)` gives the displayed `Stop` of both,
or `ok`. No row has to be asked again for its message. The
[Python package](../bindings/python/README.md) has `status_message`.

Instants are signed Unix seconds, without leap seconds, in years 1 through
9999. Any other number is `out-of-range`. The end of a window is an instant
too, so no window contains the last second of year 9999. `next` and `matches`
do reach it.

Columnar engines share [`occura-arrow`](../arrow/README.md), which gives the
batch calls over Arrow arrays.

## Opening a schedule

A handle owns copies of what it needs, so the arguments can be freed. It is
immutable and can be shared between threads. It keeps the compiled plan, so
a query neither parses nor compiles.

`open` works in these steps and reports the first problem:

1. A start with a format that takes none.
2. The text, with the start of `rrule-value`.
3. The syntax and sign of the length, and whether it is zero.
4. Loading the zone.
5. Compiling the text with the zone and policy.
6. With the text compiled, then the length attached: a second length, then hours, minutes or seconds for a
   DATE schedule, then the limit.

Without a length, steps 3 and 6 do nothing.

| Format | Text | Default policy | Profile |
|---|---|---|---|
| `rrule-fragment` | [DTSTART, RRULE, RDATE and EXDATE lines](engine.md#supported-input) | `pre-transition` | `rfc5545-v1` |
| `rrule-value` | The value of an RRULE | `pre-transition` | `rfc5545-v1` |
| `cron-posix-2017` | [POSIX](cron.md#dialectposix2017) | `pre-transition` | `cron-posix-2017-v1` |
| `cron-vixie` | [Vixie](cron.md#dialectvixie) | The daemon's rule, which depends on the job and the change | `cron-vixie-v1` |
| `cron-quartz` | [Quartz](cron.md#dialectquartz) | `skip-later` | `cron-quartz-v1` |
| `cron-eventbridge` | [EventBridge](cron.md#dialecteventbridge) | None. A zone needs an explicit policy | `cron-eventbridge-v1` |
| `cron-kubernetes` | [Kubernetes](cron.md#dialectkubernetes) | `literal-clock` | `cron-kubernetes-v1` |
| `cron-temporal` | [A Temporal `cron_string`](temporal.md#cron-strings) in its field form. `@every` is `unsupported` | `literal-clock` | `cron-temporal-v1` |

**Start.** Only `rrule-value` takes a start, and requires it. It is
`YYYYMMDDTHHMMSSZ` in UTC, or `YYYYMMDDTHHMMSS` as local time in `zone`,
which then has the meaning of a TZID. Use a fragment for DATE or floating
starts.

**Zone.** An exact, case-sensitive IANA name, or none for UTC. The status is
`missing-zone` for an unknown name, for local or DATE input without a zone,
for a TZID that differs from the zone, and for RRULE input in UTC with a
zone. A TZID does not supply the zone by itself. A DTEND with another TZID
than DTSTART is `missing-zone` too, as this call takes one zone. [A calendar
file](#calendars) can have it.
A `CRON_TZ=` or `TZ=` prefix of `cron-temporal` does not either: without a
zone it is `missing-zone`, and with a different zone `invalid`.

**Policy.** One of these names, or none for the default of the format. It
has no effect without a zone. [The engine contract](engine.md#resolution-and-sets)
defines the choices.

| Policy | Gap | Overlap |
|---|---|---|
| `pre-transition` | Forward by its length | Earlier |
| `literal-clock` | Skip | Both |
| `skip-later` | Skip | Later |
| `reject` | `missing-time` | `repeated-time` |
| `pre-transition-elapsed` | As `pre-transition` | As `pre-transition` |
| `literal-clock-elapsed` | As `literal-clock` | As `literal-clock` |

The last two step SECONDLY, MINUTELY and HOURLY rules
[in elapsed time](engine.md#sub-daily-rules-in-elapsed-time). Cron ignores
that part.

An unknown format or policy name is `unsupported`.

**Length.** The value of a DURATION property, such as `P1DT2H`, or none. It
gives every occurrence that [length](rfc5545.md#event-ends-and-durations):
days move the date and keep the clock reading, and hours, minutes and seconds
are elapsed time. A fragment with DTEND or DURATION has a length of its own.
Every format takes this argument. It changes no start. Without any length an
occurrence ends where it starts.

| Length | Status and reason |
|---|---|
| Not a `dur-value` | `invalid`, `DurationSyntax` |
| Negative | `invalid`, `NegativeDuration` |
| Zero | `invalid`, `ZeroLength` |
| Hours, minutes or seconds other than zero, for a DATE schedule | `invalid`, `DateLength` |
| The text has DTEND or DURATION | `invalid`, `ExistingLength` |
| Over 315,537,897,599 seconds, with 86,400 for each day | `out-of-range` |

The last three belong to step 6 above and the others to step 3.

This table is about the argument. In the text of a fragment, a DURATION of zero and
[a DTEND equal to DTSTART](rfc5545.md#an-end-equal-to-the-start) are valid: an occurrence
then ends when it starts, or after one day for a DATE.

## Temporal specs

`open_temporal_spec(spec, zone, policy, length)` compiles the time selection of
a [Temporal `ScheduleSpec`](temporal.md) from flat values, so no JSON or
Protobuf is read. A `TemporalSpec` holds:

| Member | `ScheduleSpec` field | Value |
|---|---|---|
| `calendars` | `structured_calendar` | A list of `TemporalCalendar` |
| `intervals` | `interval` | A list of `[every, phase]` in seconds |
| `cron_strings` | `cron_string` | A list of [strings](temporal.md#cron-strings), `@every` included |
| `exclusions` | `exclude_structured_calendar` | A list of `TemporalCalendar` |
| `start`, `end` | `start_time`, `end_time` | Inclusive instants, or none |

A `TemporalCalendar` has the lists `second`, `minute`, `hour`, `day_of_month`,
`month`, `year` and `day_of_week` of ranges `[start, end, step]`, and a
`comment`. No default is filled in: an empty `year` is every year and any other
empty field selects nothing.

The zone is that of [`open`](#opening-a-schedule), and stands for
`timezone_name`. A cron string that names a zone needs it: without one the
status is `missing-zone`, and another one is `invalid` with the reason
`TemporalZoneConflict`. No policy is `literal-clock`. The length is that of
`open`.

The call reports the first problem of these steps: the members of the spec in
the order of the table, the syntax of the length, loading the zone, compiling,
and attaching the length.

The handle answers as the plan of the engine does. It has every query of a
handle but `previous`, which is `unsupported` with the reason `PreviousQuery`.
The call is not in [the batches](#batches). The
[WebAssembly module](wasm.md#temporal-specs) `occura_temporal.wasm` has it, and [the conformance file](testing.md#conformance-cases) has
no case for it. The [tests](../host/tests/temporal_spec.rs) compare it with the
engine.

## Effort

`effort` is an upper bound on the work of one query, from 0 through 2³² − 1.
A query that would need more returns `budget-exceeded` and no partial answer.

The bound is the whole promise. A larger limit never loses or changes an
answer. The least limit that suffices is not specified: it depends on how
the engine evaluates a rule and can change in any version
([the promises](engine.md#what-work-promises)). Do not tune a limit
to the least value that works. Reading the text and compiling are not
charged. The input limits bound them.

## Pages

`max_items` is 1 through 65,536. Zero is `invalid` and more is
`input-limit`. A window whose end is before its start is `invalid`, and one
whose end equals its start has no items. The reason for either `invalid` is
`RangeOrPageSize`. A page is `ok` even if it has no items. Its cursor is its
last item, and is present only if another occurrence follows in the window.

The cursor is a plain instant and does not record where it came from.
Resume with the same schedule, zone, policy and window. A rule with COUNT is
generally charged from DTSTART for every page, so prefer large pages for it.

## Overlapping occurrences

`overlapping`, `resume_overlapping` and `end_of` are the queries of
[the engine contract](engine.md#occurrences-that-overlap-a-window), for every
format. A page holds items of key, start and end, in the order of their starts.
The answer is every occurrence that starts in the window and every one that is
in progress at its start, so an item can start before the window. An end is
exclusive, equals the start for a length of zero and can be out of order. The
key names an occurrence within its schedule and equals the start for every
format here. In a row of [a calendar](#calendars) it can differ.

`max_items` and the window are as for [pages](#pages). A page is `ok` even if
it has no items. Its cursor is the start and the key of its last item, and is
present only if another occurrence overlaps the window. The cursor can lie
before the window. One whose start is at or after `end`, or whose two values
differ, is `invalid` with the reason `Cursor`. In a row of a calendar the two can
differ.

An item that ends after year 9999 fails the page with `out-of-range`.

For an instant at which no occurrence starts, `end_of` succeeds with no value:
status 0 and a null end, as `matches` there gives `false`. It is not a fault.
An occurrence that ends after year 9999 has a start and no end that can be
reported, so `end_of` at that start is `out-of-range` instead.

Under a policy that rejects a local time these
queries can return `missing-time` or `repeated-time`, as
[the contract](engine.md#search-and-work) says.

## Previous occurrence

`previous` is defined for the cron formats, `cron-temporal` included, by
[their profile](cron.md#previous-occurrence). It is `exhausted` if nothing
occurs before the cursor, back to year 1, and never `known-empty`. The last
second of year 9999 is an occurrence that `next` reaches and `previous` does
not.

With an RRULE format or [a Temporal spec](#temporal-specs) it is `unsupported`
with the reason `PreviousQuery`,
even if the schedule is empty. A cursor that is not an instant is
`out-of-range` before that. Batches have no `previous`.

Both cursors are strict. To ask about a time with a fraction of a second, round
it down for `next` and up for `previous`. Rounded down, `previous` leaves out an
occurrence at that second.

[Python](../bindings/python/README.md) and [WebAssembly](wasm.md) have
`previous` too, with the same statuses and reasons.

## Batches

A batch takes columns: parallel slices of format name, text, start, zone,
policy name and length, one row per schedule. A row means what `open` means
with its values. Two values accept the same calls:

* `Rows::new(format, text, start, zone, policy, length)` holds the columns. A call
  opens the schedules in chunks, answers and discards them. Its memory does
  not grow with the number of rows, apart from the caller's own slices and,
  for `earliest`, a copy of `best`.
* `Rows::open()` opens every row and returns a `Batch`, which owns the
  compiled plans for repeated calls. It cannot fail: a row that does not open
  keeps its status. `Batch::get(row)` gives the handle of one row. That is
  `batch.row(row)` in [Python](../bindings/python/README.md) and `batch.row(row)`
  in [WebAssembly](wasm.md).

A caller that reads many sets of rows, such as one chunk of a column at a time,
can keep the loaded zones between them. `rows.with_cache(&mut cache)` is a
`CachedRows` with the calls of `Rows` and `open`, over a `ZoneCache` that
starts as `ZoneCache::new()`. Each call loads only the zones that the cache does
not have, and leaves them there. Only bundled names enter, so it cannot grow
past the number of those. It changes no result, status, reason or effort. A
call borrows it mutably, so threads that run at the same time need one each.

| Call | Value |
|---|---|
| `next(range, after, effort, out)` | `next` of each row, after one cursor or a cursor per row |
| `due(range, start..end, max_items, effort, out, pairs)` | `between` of each row, as (row, instant) pairs in the order of rows and then instants |
| `spans(range, start..end, max_items, effort, out, entries)` | `overlapping` of each row, as (row, key, start, end) entries in the order of rows and then starts |
| `earliest(range, after, effort, out, best)` | `next`, and the least results with their rows, as many as `best` holds |
| `least(range, group, after, effort, out, best)` | `next`, and the least result of each group with its row |

**Results.** The caller owns every output slice. `out` has one entry for each
row of `range`: a status code, a reason code and, for `next`, an instant that
is 0 unless the status is 0. For `due` and `spans` it says instead whether the
window holds more than the items written. No row can fail the call, and every
row has the status that the single call would have if the call succeeds. That
includes a bad cursor, window or `max_items`.

The [conformance file](testing.md#conformance-cases) has cases for `spans` of a
batch in its list `calendars` alone. Its `batches` list is for calls that every
binding makes, and a binding fails on a call there that it does not know, while
its `spans` list holds single calls. The [batch tests](../host/tests/batch.rs)
compare `spans` with `overlapping` row by row.

**Shape.** A call fails only if its arguments do not fit together. It is then
`invalid` with the reason `BatchShape` and has written nothing. That covers
columns of different lengths, a range that is reversed or beyond the rows, a
group or a `len` beyond the columns of `best`, and pairs or entries with less
room than `max_items`, even if `max_items` is itself over its limit.

**Effort.** `effort` has two limits. `row` is the limit of each query. `call`
is from 0 through 2⁶⁴ − 1, and every row that is attempted takes `row` from it,
whatever its query needs or its status is. A call therefore attempts at most
`call / row` rows, and none if `call` is less than `row`. With a `row` of 0,
`call` has no effect. The engine does not report what a query used, so `call`
is a bound and not a measurement.

**Continuing.** If `call` runs out, the items of a row do not fit in the
room that is left, or the call is [cancelled](#cancellation), the call returns
the row to continue from. That row and those after it are `not-attempted`, and no item belongs to them. Call again
with a range from that row and the matching part of each slice. The outputs
together equal those of one call without the limit. A row whose pairs did not
fit is evaluated again. `Rows` also opens the rest of its chunk again: at most
16 rows, or as many as the call had passed.

`due` and `spans` write at most `max_items` for a row in all. For a row with
more, pass its last instant to `resume` of its handle after `due`, and the
start and key of its last entry to `resume_overlapping` after `spans`.

### Cancellation

`rows.until(&flag)` and `batch.until(&flag)` take an `AtomicBool` and have the
five calls above. So does `rows.until(&flag).with_cache(&mut cache)`. A call
reads the flag before each row, and `Rows` also before it opens a chunk. Once
the flag is true, the call returns as when `effort.call` runs out, with the row
to continue from. That row and those after it are `not-attempted` and have no
items. The rows before it are answered in full. A flag that is already true
gives the first row of the range. A range without rows, or one whose rows are all answered,
returns no row whatever the flag says. A call that does not fit together fails
as it does without one.

This is cooperative. A query that has started ends by itself, within
`effort.row`, and so does opening a chunk, of at most 4,096 rows. `open` takes
no flag. The call only reads it, so clear it before the call that resumes. The
load is relaxed and orders no other memory. The result does not say why a call
stopped, so read the flag to tell. In [Python](../bindings/python/README.md)
the flag is `occura.Cancel`.

**Reductions.** `best` keeps what it holds, so it can be passed on to the next
call. For `earliest`, start with `len` 0. For `least`, start with every row
`NO_ROW`, which is 2⁶⁴ − 1 and also marks a group without a result. A group is
an index, so number the group keys from 0 first. The results of
`earliest` are in ascending order of instant and then row. Of equal instants
the lower row wins. Do not pass a row twice. Neither reduction reports rows that failed:
read their statuses before relying on a least time.

**Ranges.** Rows are numbered from the first of the batch, in the results too.
Any division into ranges gives the same results, so threads can share a
`Batch`, each with its own range, slices and `best`. The crate starts none.

**Sharing.** Equal rows are opened once, and equal rows with an equal cursor
are answered once in a call. Each zone is loaded once. For `Rows` this holds
within a chunk of at most 4,096 rows, which ends early once its text has 1
MiB, and zones are kept for the whole call, or in a `ZoneCache` for later ones. The first chunks of a call are
smaller: 16 rows, then as many as the call has passed. Rows with text over
65,536 bytes or a name or start over 255 are refused one by one. A length over
255 bytes can be valid and is opened by itself. A `Batch` call with repeated
rows needs working memory in proportion to its range. Sharing never changes a
result or what is taken from `call`.

[Measurements](performance.md#batches) at a million rows compare the two.

## Calendars

`open_calendar(text, zone, policy, zones)` reads a calendar file by
[its profile](icalendar.md). Its value is a `Calendar`: a [batch](#batches) with one
row for each calendar object, component type and UID, in the order in which the
first component of each begins. A row is an event with its changed and cancelled
instances. A component without a UID has a row of its own, and is
[a series](icalendar.md#uid) if it is no changed instance.

| Call | Value |
|---|---|
| `batch()` | The rows as a `Batch`, for every call that one has |
| `into_batch()` | The same `Batch`, taken from the `Calendar` without a copy |
| `kind(row)` | `VEVENT`, `VTODO` or `VJOURNAL` |
| `uid(row)` | The decoded UID, or nothing for a row without one that can be read |
| `method(row)` | The METHOD of the row's calendar object as written, or nothing |
| `line(row)` | The line where the first component of the row begins, from 1 |
| `fault_line(row)` | The line that [the fault](icalendar.md#faults-of-a-row) of the row names, or nothing for a row that opened |
| `zone_versions(row)` | The name and version of every [time zone that the row used](engine.md#zone-snapshots-and-stored-results), or nothing for a row that did not open |

The last six have no value past the last row. `zone_versions` is in Rust alone. A row with a METHOD is
[a message](icalendar.md#method) about an event and not a stored event. It is
opened as any other.

The arguments differ from those of [`open`](#opening-a-schedule):

* **Text.** The octets of a stream of one or more calendar objects. Pass a file as it
  is, without decoding it: a [fold can lie inside a
  character](icalendar.md#content-lines), and a line that is not UTF-8 is mostly a
  fault of one row. A binding that has a string passes its UTF-8.
* **Zone.** The zone of times without a TZID and of dates, or none. It has no part
  in any other event, so it can be given for every file. It is always a bundled one,
  and never one that the file defines.
* **Policy.** One for every row. None is `pre-transition`.
* **Zones.** [Where the zone of a TZID comes from](#where-zones-come-from): `bundled`,
  `unknown` or `file`. None is `bundled`. Another name is `unsupported` with the reason
  `UnknownZones`.
* There is no format and no length. The length of an event comes from its file.

`open_calendar` works in these steps:

1. The faults [of the stream](icalendar.md#faults-of-the-stream) and its
   [limits](icalendar.md#limits) fail the call.
2. The zone is loaded. An unknown name is `missing-zone` for the call, even if no
   event needs a zone.
3. Each event is opened. [A fault of a row](icalendar.md#faults-of-a-row) is the
   status of that row and never fails the call or another row.

If the call fails, it gives the line of the fault beside the status and the reason.
There is none if the fault is not in the file: an unknown zone, or a name of a policy
or of a choice of zones that does not exist. In Rust that is `CalendarStop`.

A file without events has no rows, which is not a fault. Each zone is loaded once.

One call opens every row. It takes no `effort`, since [compiling is not
charged](#effort). For a rule it [searches the one period that holds
DTSTART](icalendar.md#queries-and-work), so many short events with yearly rules take
the longest for their size. To bound the time, limit the size of the text.

### Where zones come from

A TZID is resolved by its exact name, which `open` never does by itself. A calendar
object can define names of its own, each by a [VTIMEZONE](icalendar.md#zones-from-a-vtimezone).
`zones` says when such a definition is used. It serves the events of its own object only.

| Zones | The zone of a TZID | Choose it for |
|---|---|---|
| `bundled` | The bundled one. No definition is used | Files whose names are IANA names. A row with any other name is `missing-zone` |
| `unknown` | The bundled one. For a name that the bundled data does not have, the definition | Files that also have names of their own, such as those of Windows zones |
| `file` | The definition. For a name without one, the bundled one | Files whose offsets you trust more than the bundled data. A definition often covers only the years of its file, and its last offset or rule goes on after them |

* A fault in a definition is the status of each row that asks for it, and `fault_line`
  is a line of the definition, not of the event. It can come before `line`. A definition
  that no row asks for has no effect, whatever is in it.
* `versions()` does not describe an answer that used a definition. The version of the IANA
  data can change without a change of that answer, and the file can change without a
  change of the version. `zone_versions` of the row names the definition, by a hash of
  its offsets. Elsewhere than in Rust, keep the file, or a hash of it, beside such an
  answer.
* All definitions of one call can take at most 100,000,000
  [units of work](icalendar.md#the-allowance-of-a-file), about a second. That is enough
  for at least 100 different definitions with two yearly rules each, and in fact for some
  200. Equal ones of several objects, with the same octets, count once if they have no
  fault and are the only ones of their name in their object. A row whose
  definition needs more than is left is `input-limit`, with the BEGIN line of the
  definition as its `fault_line`, and so is each later row that asks for a definition that was
  not used before. Whether a row has this fault depends on the rows before it. Split such a
  file by its calendar objects. The limit is not an argument.

### Calls on rows

**Calls.** A handle of a row, from `Batch::get`, and the calls of a batch follow
[the queries on a series](engine.md#queries-for-starts). They differ from those on a
schedule in these points:

* An item of `overlapping` or `spans` whose instance was moved has the start before
  the move as its key. The key and the start of a cursor can differ too, so pass on
  both. Two items can have one start.
* `end_of` is `unsupported` with the reason `EndQuery`, since two items with one
  start can have different ends. `overlapping` gives them.
* `previous` is `unsupported` with the reason `PreviousQuery`, as for RRULE.

For both, an instant out of range comes first.

`unmatched(effort)` on the handle of a row gives the keys of the changed
instances that no rule contains, in ascending order. Each stands as an
occurrence at its own time. A handle of any other kind has no changed instances
and gives none. The [engine contract](engine.md#queries-for-starts) says what a
key that names no instance is, and `effort` is for all keys together. The call
is in Rust alone. The batches, the Python package and the WebAssembly module do
not have it.

## Versions

`versions()` returns the version of the engine, the version of the bundled
IANA data, the profile of each format, as `temporal_spec` that of
[a Temporal spec](#temporal-specs) and, as `icalendar`, that by which
[calendar files](#calendars) are read. A profile changes when the
documented meaning of an input that it accepts changes. `icalendar` is the
[profile of calendar files](icalendar.md), and exists only with the feature
`ical`. The [WebAssembly module](wasm.md) without calendar files does not
report it. Store the versions
beside instants or cursors that you keep, and compute them again when one
changes.

## Status codes

A number never changes its meaning. New numbers can be added, so a binding
must pass on a number that it does not know. Names are stable as well.

| Code | Name | Meaning |
|---|---|---|
| 0 | `ok` | The call has a value: a handle, an instant, a truth value or a page |
| 1 | `known-empty` | `next` only. The schedule has no rule and holds no dates at all, whatever the cursor in range: none were given, or each was excluded or skipped in a gap. For a row of a calendar, [the contract](engine.md#queries-for-starts) says when |
| 2 | `exhausted` | `next` and `previous` only. For `next`, no later occurrence through year 9999, and not `known-empty`. This is the answer after the last date of a schedule without a rule. For `previous`, no earlier occurrence from year 1 |
| 3 | `invalid` | The input breaks the grammar or a range. See the reason |
| 4 | `unsupported` | The input, or `previous` or `end_of` for its format, is outside the supported subset. See the reason |
| 5 | `missing-zone` | The zone is absent, unknown or not the one that the text needs |
| 6 | `out-of-range` | An instant or local time is outside years 1 through 9999 |
| 7 | `input-limit` | The text, a part of a calendar file or `max_items` is over its limit |
| 8 | `budget-exceeded` | The effort limit ran out |
| 9 | `unsynchronized` | DTSTART is not an instance of its rule |
| 10 | `missing-time` | A local time falls in a gap and the policy rejects it |
| 11 | `repeated-time` | A local time falls in an overlap and the policy rejects it |
| 12 | `not-attempted` | [Batches](#batches) only. The call stopped before this row |

`missing-time` and `repeated-time` come from `open` for a DTSTART, an RDATE
or an EXDATE, and otherwise from a query. The engine contract
says [which queries they affect](engine.md#when-a-dst-error-affects-a-query).

A binding needs its own number for a panic that it catches or a handle that
it finds closed. Those conditions do not exist here.

## Reason codes

The secondary code says why an input is `invalid` or `unsupported`, and is 0
for every other status. The same rules apply to these numbers. `Display`
gives the text, which can change.

A year outside 1970–2199 has the reason `CronYearRange` in both formats with
that range. The status differs: `unsupported` for `cron-quartz` and `invalid`
for `cron-eventbridge`. The other fields of these formats use `CronValueRange`,
and so does the year of `cron-temporal`, whose range is 2000–2100.

`EndQuery`, `UnknownZones` and the reasons that start with `Ical`, but for
`IcalRepeated`, exist only with the feature
`ical` of the crate, which is on by default and adds `open_calendar`. Of the
[WebAssembly modules](wasm.md), only `occura_calendar.wasm` is built with it. Numbers 256 to 259 are for a
VTIMEZONE, so no call gives them with the zones `bundled`.

| Code | Reason | Text |
|---|---|---|
| 0 | `None` | |
| 1 | `Unlisted` | unlisted engine error |
| 2 | `UnknownFormat` | unknown format name |
| 3 | `UnknownPolicy` | unknown policy name |
| 4 | `UnexpectedStart` | start with a format that takes none |
| 5 | `BatchShape` | batch columns, outputs or row range do not fit |
| 6 | `PreviousQuery` | previous occurrence of an RRULE format |
| 7 | `EndQuery` | end of an occurrence of a calendar file by its start |
| 8 | `UnknownZones` | unknown name for the choice of zones |
| 100 | `Cursor` | cursor |
| 101 | `CursorVersion` | cursor format version |
| 102 | `CursorSchedule` | cursor from another schedule |
| 103 | `CursorZone` | cursor from another zone or zone version |
| 104 | `CursorPolicy` | cursor from another policy |
| 105 | `CursorWindow` | cursor from another window |
| 106 | `RangeOrPageSize` | range or page size |
| 107 | `Nanosecond` | nanosecond |
| 108 | `FractionalInstant` | fractional instant |
| 109 | `ClockPrecision` | system clock precision |
| 110 | `ExpectedUtc` | expected UTC |
| 111 | `DateTimeSyntax` | expected YYYYMMDDTHHMMSS |
| 112 | `DateSyntax` | expected YYYYMMDD |
| 113 | `DateOrTime` | date or time |
| 114 | `LeapSecond` | leap second |
| 115 | `ZoneIdentity` | zone identity |
| 116 | `ZoneOffset` | zone offset |
| 117 | `TransitionOrder` | transition order |
| 118 | `TransitionSpacing` | closely spaced transitions |
| 119 | `Tzif` | TZif |
| 120 | `Tzid` | TZID |
| 121 | `ContentLine` | content line |
| 122 | `Property` | property |
| 123 | `MultipleRules` | multiple RRULEs |
| 124 | `Parameter` | parameter |
| 125 | `EmptyParameter` | empty parameter |
| 126 | `DuplicateParameter` | duplicate parameter |
| 127 | `ParameterQuotes` | parameter quotes |
| 128 | `ValueType` | value type |
| 129 | `DateParameters` | date parameters |
| 130 | `MixedTimeBases` | mixed time bases |
| 131 | `DuplicateStart` | duplicate DTSTART |
| 132 | `MissingStart` | missing DTSTART |
| 133 | `NonAsciiRule` | non-ASCII RECUR |
| 134 | `RuleWhitespace` | whitespace in RECUR |
| 135 | `RulePart` | rule part |
| 136 | `EmptyRulePart` | empty part |
| 137 | `DuplicateRulePart` | duplicate part |
| 138 | `Frequency` | frequency |
| 139 | `MissingFrequency` | missing FREQ |
| 140 | `PositiveInteger` | positive integer |
| 141 | `SelectorSyntax` | selector syntax |
| 142 | `SelectorRange` | selector range |
| 143 | `Weekday` | weekday |
| 144 | `WeekStart` | week start |
| 145 | `OrdinalSyntax` | ordinal syntax |
| 146 | `OrdinalRange` | ordinal range |
| 147 | `ClockSyntax` | clock selector syntax |
| 148 | `ClockRange` | clock selector range |
| 149 | `CountWithUntil` | COUNT with UNTIL |
| 150 | `WeeklyMonthDay` | weekly BYMONTHDAY |
| 151 | `OrdinalWeekday` | ordinal BYDAY |
| 152 | `WeekNumberFrequency` | BYWEEKNO requires YEARLY |
| 153 | `YearDayFrequency` | BYYEARDAY frequency |
| 154 | `PositionAlone` | BYSETPOS requires another BY part |
| 155 | `PositionWithoutDate` | BYSETPOS without date selector |
| 156 | `UntilType` | UNTIL type does not match DTSTART |
| 157 | `UntilBeforeStart` | UNTIL before DTSTART. No longer given: [such a rule](rfc5545.md#the-faults-of-a-rule) has no occurrence |
| 158 | `SubdailyDate` | subdaily DATE |
| 159 | `ElapsedSelector` | BY part finer than FREQ in elapsed time |
| 160 | `ElapsedInstant` | DTSTART or UNTIL without a single instant in elapsed time |
| 161 | `CronPolicy` | EventBridge needs an explicit policy |
| 162 | `CronBackwardChange` | three-hour backward change |
| 163 | `CronReboot` | @reboot |
| 164 | `CronEvery` | @every |
| 165 | `CronLowercase` | lowercase letters |
| 166 | `CronFiveFields` | expected five fields |
| 167 | `CronSixFields` | expected six fields |
| 168 | `CronSixOrSevenFields` | expected six or seven fields |
| 169 | `CronExtraFields` | more than seven fields |
| 170 | `CronPosixItem` | POSIX item |
| 171 | `CronValueRange` | value out of range |
| 172 | `CronDescendingRange` | descending range |
| 173 | `CronDescendingYears` | descending year range |
| 174 | `CronToken` | token |
| 175 | `CronLongToken` | long token |
| 176 | `CronMissingToken` | missing token |
| 177 | `CronRandomItem` | random item |
| 178 | `CronMissingRangeEnd` | missing range end |
| 179 | `CronStepOnValue` | step on a single value |
| 180 | `CronMissingStep` | missing step |
| 181 | `CronZeroStep` | zero step |
| 182 | `CronStep` | step |
| 183 | `CronStepTooLarge` | step too large |
| 184 | `CronStepExceedsRange` | step exceeds range |
| 185 | `CronStepOnName` | step on a name |
| 186 | `CronStepOnWrap` | step on a wrapping range |
| 187 | `CronWeekdayStep` | day-of-week step |
| 188 | `CronTrailingCharacters` | characters after an item |
| 189 | `CronDollarDay` | $ day of month |
| 190 | `CronMacro` | macro |
| 191 | `CronDescriptor` | descriptor |
| 192 | `CronCharacter` | character |
| 193 | `CronParenthesis` | cron( without ) |
| 194 | `CronZoneInSchedule` | TZ in schedule |
| 195 | `CronNumber` | number |
| 196 | `CronNumberRange` | number out of range |
| 197 | `CronRange` | range |
| 198 | `CronWrappingRange` | wrapping range |
| 199 | `CronMixedRange` | mixed named and numeric range |
| 200 | `CronHyphens` | too many hyphens |
| 201 | `CronSlashes` | too many slashes |
| 202 | `CronStarRange` | * followed by - |
| 203 | `CronNoItems` | field without items |
| 204 | `CronEmptyItem` | empty item |
| 205 | `CronQuestionMark` | ? outside a day field |
| 206 | `CronOneQuestionMark` | one day field must be ? |
| 207 | `CronBothQuestionMarks` | both day fields are ? |
| 208 | `CronLongName` | long name |
| 209 | `CronYearRange` | year outside 1970-2199 |
| 210 | `CronSpecialForm` | L, W or # |
| 211 | `CronLastWeekday` | LW |
| 212 | `CronLastOffset` | L-n |
| 213 | `CronLastOffsetSmall` | L-n outside 1-27 |
| 214 | `CronLastOffsetLarge` | L-n beyond 30 |
| 215 | `CronNearestDay` | nW day |
| 216 | `CronNearestLarge` | nW beyond 28 |
| 217 | `CronNthWeekday` | nth weekday |
| 218 | `TemporalRangeStart` | range start outside the field |
| 219 | `TemporalRangeEnd` | range end outside the field |
| 220 | `TemporalRangeStep` | range step |
| 221 | `TemporalComment` | comment too long |
| 222 | `TemporalZeroInterval` | zero interval |
| 223 | `TemporalIntervalPhase` | interval phase at or beyond the period |
| 224 | `CronDottedI` | U+0130 in a name |
| 225 | `CronFiveToSevenFields` | expected five to seven fields |
| 226 | `CronComment` | comment too long |
| 227 | `CronZonePrefix` | zone prefix without fields |
| 228 | `CronEmptyZone` | empty zone name |
| 229 | `CronZoneOnEvery` | zone prefix on @every |
| 230 | `CronZoneConflict` | zone other than the one the prefix names |
| 231 | `CronEveryWord` | word beginning with @every |
| 232 | `CronEveryInterval` | @every without an interval |
| 233 | `CronDuration` | duration |
| 234 | `CronDurationUnit` | duration unit |
| 235 | `CronDurationRange` | duration out of range |
| 236 | `CronFractionalDuration` | fractional duration |
| 237 | `CronShortInterval` | interval below one second |
| 238 | `CronIntervalPhase` | phase at or beyond the interval |
| 239 | `TemporalZoneConflict` | conflicting time zone names |
| 240 | `DuplicateEnd` | duplicate DTEND |
| 241 | `DuplicateDuration` | duplicate DURATION |
| 242 | `EndWithDuration` | DTEND with DURATION |
| 243 | `EndNotLater` | DTEND before DTSTART, or a period that does not end after its start |
| 244 | `DurationSyntax` | duration syntax |
| 245 | `NegativeDuration` | negative duration |
| 246 | `ZeroLength` | length of zero |
| 247 | `DateLength` | DATE with a length in hours, minutes or seconds |
| 248 | `ExistingLength` | plan with a length already |
| 249 | `IcalStructure` | BEGIN and END do not nest, or a line outside every calendar |
| 250 | `IcalVersion` | VERSION |
| 251 | `IcalScale` | CALSCALE |
| 252 | `IcalRepeated` | repeated property |
| 253 | `IcalUid` | UID |
| 254 | `IcalSequence` | SEQUENCE |
| 255 | `IcalMaster` | two components without RECURRENCE-ID |
| 256 | `IcalOffset` | UTC offset of a time zone definition |
| 257 | `IcalOnset` | local time of a time zone definition |
| 258 | `IcalObservance` | time zone definition without an observance or an onset |
| 259 | `IcalConflict` | time zone definitions that contradict each other |
