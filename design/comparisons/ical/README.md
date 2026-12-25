# What iCalendar libraries return for series and files

The recorders of [the plan](../../calendar.md#outside-implementations) for
overrides and of files. Each gives the same input to one library, calls the library's own
code and writes one JSON object per line to `design/results/`. Nothing here
reads Occura or its model, and no line holds an expected value. The comparison
is a later step. CI checks the formatting of the Rust programs and runs
nothing here.

The inputs, programs and results of [the trial](trial/README.md) that chose the
libraries are separate and stay as they were.

| Task | Library | Version and pin | Zone data |
|---|---|---|---|
| `mise run record-ical-rs` | [ical-rs](ical-rs/src/main.rs), `IcalRecurTimeline` | 0.7.3, `ical-rs/Cargo.lock` | 2026f, bundled |
| `mise run record-ical4j` | [ical4j](ical4j/Record.java), `ComponentGroup.calculateRecurrenceSet` | 4.5.2, `ical4j/pom.xml`, the five jars checked against `ical4j/jars.sha256`. Java and Maven on the task | 2026e, bundled |
| `mise run record-icaljs` | [ical.js](icaljs/record.mjs), `ICAL.Event` | 2.2.1, `icaljs/package-lock.json`. Node on the task | none of its own |

The versions are those the plan names. Each was still the newest release of its
package on December 25, 2026.

ical.js takes its zones from the caller, so each of its inputs has two lines,
told apart by `zone_data`. With `none` the input goes in as it is, and a time
with a TZID is read as a time without a zone. With `timezones-ical-library
3.2.0` (tzdata 2026f, pinned in the same lock file) the recorder registers that
package's VTIMEZONE for each TZID first.

Each task runs with `TZ=UTC`, and two runs give the same bytes.

The ical-rs recorder asks for zone data up to the year 9999. The library
completes no zone past 1 January 9999, so in that year the last offset before it
holds. In `dst-error-before-an-end-out-of-range` and
`end-out-of-range-behind-the-dst-error`, Berlin has no change to summer time in
March 9999 for ical-rs, and it has one for the other two libraries.

## Inputs

[inputs](inputs/src/main.rs) writes three sets. A result file is named
`ical-series-<library>-<version>-<set>.jsonl`.

| Set | Inputs |
|---|---|
| `cases` | The series of each case in [series_cases.rs](../../series_cases.rs). The expected answers are not read |
| `generated` | 200 series from a fixed seed, in June: one to three single overrides, or one range |
| `irregular` | 20 series of each of 18 kinds from a fixed seed: offset changes, two ranges, cancellations, unmatched keys, EXDATE, repeated keys and the others in [generate.rs](inputs/src/generate.rs) |

A series becomes a VCALENDAR with one VEVENT for the master and one for each
override, in the order of the case. Each gets `UID:series@example.com` and, if
it has none, `DTSTAMP:19700101T000000Z`, which is earlier than any that a case
writes. A cancelled master gets `STATUS:CANCELLED`.

The window of a line of `cases` is that of the case's question, if it has one of
at most 400 days. Otherwise it reaches from 40 days before the first date written
in the input to 40 days after the last one. If those are more than 400 days
apart, it is 40 days on each side of the first.

The window of a generated or irregular series reaches from 10 days before its
first start to 10 days after the start of its last instance by the rule. For
`moved-into-window` and `moved-out-of-window` it is 12 hours on each side of the
new start or of the key, taken as an instant by the zone's offset in June. No
instance of another day reaches it.

## A line

`case`, `library`, `zone_data`, `zone`, `master` and `overrides` describe the
input. Cases of `series_cases.rs` also have `ask` and `policy`. A case with many
made overrides has `generated_overrides` in place of `overrides`. `window` holds
two instants.

| `status` | Meaning | Then |
|---|---|---|
| `answered` | The library returned | `occurrences`, at most 100 in the library's order, and `more` if there were others |
| `refused` | Its parser rejected the input | `error` |
| `failed` | It raised an error or panicked while expanding | `error`. For ical.js also `occurrences`, those found before the error |
| `inexpressible` | The library was not called | `error` says why |

An occurrence is `[key, start, end]`. A value with `Z` is an instant. One
without is a date, or a time without a zone, as the library returned it. `null`
is a value that the library did not give. ical4j gives a key only for an
occurrence that an override placed. It writes a year above 9999 with a `+`, as
in `+100000101T000000Z`.

## What the libraries could not be asked

* **A policy** for a gap or an overlap. None of the three has one. The input of
  a case with another policy is recorded as it is.
* **A length attached to a compiled plan.** It is part of no component. The one
  such case is `inexpressible`.
* **A set, the other queries and a page.** Every line is one expansion over a
  window. `ask` names the case's question.
* **The projection zone** of dates and floating times. ical-rs reads them as
  UTC. A case in another zone has its window in instants of that zone.
* **A series without a master**, for ical.js. `ICAL.Event` expands a series from
  a component without RECURRENCE-ID, so these lines are `inexpressible`.
* **A window**, for ical.js, which only iterates. The recorder keeps the
  occurrences that start before the end and end after the start, or have no
  length and start inside, and one without a start or an end if its key lies
  inside. It follows the iterator to 40 days after the window and the latest
  key. This filter is the recorder's and not the library's.
* **An unmatched key**, for ical.js. The recorder walks `series.iterator()`,
  which visits the instances of the master only, and asks
  `getOccurrenceDetails` for each. An override whose key is none of them is
  never asked for, so "leaves it out" below follows from this way of walking.
* **The rest of a series after an error**, for ical.js. One `TypeError` from
  `getOccurrenceDetails` ends the walk and marks the line `failed`. Its
  `occurrences` hold what was found before, and no later instance.

## Observed

Each row names a case of `series_cases.rs`. Its lines hold the input and the
answer. [The profile](../../../docs/rfc5545.md#overrides) decides what is right.
This is not the comparison: it is what was noticed while recording.

| Case | ical-rs | ical4j | ical.js |
|---|---|---|---|
| `shifts-later-instances`, a range | shifts the later instances | moves the one instance of the key | shifts the later instances |
| `higher-sequence`, two overrides of one key | the higher SEQUENCE | both | the one given last |
| `exdate-leaves-the-override` | drops the override | keeps it | drops it |
| `unmatched-key-stands`, a key that names no instance | keeps the override | keeps it | leaves it out |
| `cancelled-master`, with one override | all four instances | all four | all four |
| `cancelled-override-with-dates` | returns the cancelled occurrence | the same | the same |
| `nothing-written`, an override with a key and SEQUENCE only | ignores it | removes the instance | fails with a `TypeError` |
| `end-alone`, an override without DTSTART | ignores it | removes the instance | returns a start of `null` |
| `utc-key-on-a-zoned-master` | replaces the instance | replaces it | replaces it, with registered zones |

All three also return answers for many series that the profile refuses, such as
a `RECURRENCE-ID` whose basis is not the master's.

## Files

The same tasks give each library whole files: the hand-written `.ics` files of
[the corpus](../../corpus/written/) and two generated sets. The expected answers
are not read. A result file is named
`ical-files-<library>-<version>-<set>.jsonl`.

`cases.rs` describes 24 of its cases by parts. They have no file, so nothing is
recorded for them. The [vendored files](#vendored-files) have their own result
files.
The files of `written/zones/` are for the use of a VTIMEZONE and are not
recorded here: a later package takes them.

| Set | Inputs |
|---|---|
| `written` | Every `.ics` file of `design/corpus/written/` without a VTIMEZONE of its own. The five with one are left for a later package |
| `generated` | 200 files from a fixed seed, each in June of one year: one to three events, to-dos or journals, with rules, EXDATE, RDATE, ends, durations, alarms and single overrides |
| `irregular` | 12 files of each of 24 kinds from a fixed seed: periods, gaps and overlaps, negative lengths, names and zones the profile treats apart, folding, line ends and the others in [files/generate.rs](inputs/src/files/generate.rs) |

The bytes of a file go to a recorder as they are. The window reaches from 40
days before the first date that the file writes in DTSTART, DTEND, DUE,
RECURRENCE-ID, RDATE or EXDATE, at 03:07:13, to 40 days after the last, at the
same time. Only years 1970 to 2100 count. If the two dates are more than 400
days apart, it is 40 days on each side of the first written. A file without
such a date has its window around January 1, 2024. A file with a rule by the
second has 30 seconds on each side of its last written date: there every second
is an instance, both edges fall on one, and the libraries differ by one line at
the edges.

A line has `file`, or `case`, `input` and `crlf` for a generated file, then
`window` and `status`.

| `status` | Meaning | Then |
|---|---|---|
| `read` | The library's parser returned | `rows` |
| `refused` | The parser rejected the file | `error` |
| `failed` | The recorder's call ended in an error outside a series | `error` |

A row has `object`, the number of the calendar in the file, `uid` or `null`,
and a `status`, `occurrences`, `more` and `error` as for a series. A row can be
`stopped`: ical.js was followed for 5,000,000 instances. No line holds that
now. An `error` for an exhausted Java heap is the class name alone.

How each recorder divides a file into rows is its own choice:

* **ical-rs**: `IcalCst::parse_many`. An error in any object makes the whole
  file `refused`, and the rows of the objects before it are dropped. In each
  object there is one row per UID among its VEVENT, VTODO and VJOURNAL
  components (`of_uid`), then one per component without a UID
  (`of_component`).
* **ical4j**: `CalendarBuilder.build` on the bytes with its defaults.
  `validate()` is not called. The builder returns one calendar, so `object` is
  always 0, and of a file with two objects only the second is in the rows. Rows
  are one per UID among VEVENT, VTODO and VJOURNAL (`ComponentGroup` over all
  three), then one per component without a UID. It runs with `-Xmx1g`.
* **ical.js**: `ICAL.parse`. It takes a string, so the recorder decodes the
  bytes as UTF-8, keeping a byte order mark. A line with `replaced_bytes` had
  bytes that are not UTF-8, and U+FFFD went in for them. A line with `kept_bom`
  is of a file that begins with a byte order mark, which `ICAL.parse` got. That
  decides two refusals: without its first mark `ICAL.parse` reads
  `byte-order-mark.ics` and `byte-order-mark-and-blank.ics`. It still refuses
  `byte-order-mark-twice.ics`, and the mark of
  `byte-order-mark-of-a-second-file.ics` is not at the start. There is one row per
  VEVENT without a RECURRENCE-ID, each with every override of its UID. A UID
  with overrides only is `inexpressible`, and so is each VTODO and VJOURNAL,
  which also has `type`: `ICAL.Event` is the class for a VEVENT. Both ways of
  giving zones are recorded, and the recorder registers each TZID written in
  the file that the zone package knows. The window filter of the series applies.

ical.js returns some values that are not times, such as the string `11:30:00`
for a `DTEND;VALUE=TIME`. Such a value is written as it is, and an occurrence
without a start or an end instant is kept by its key.

The iterator of ical.js returns an `ICAL.Period` for an RDATE of a period. The
recorder hands it to `getOccurrenceDetails` like any other value, which raises a
`TypeError`, so that row is `failed`.

## Vendored files

The same tasks give each library the 208 files of
[corpus/vendored](../../corpus/vendored/), as they are, with their own
VTIMEZONE or without. They have no expected values. A result file is named
`ical-vendored-<library>-<version>.jsonl`.

### What a line holds

A line may hold nothing of a file but its path, how many components it has of
each kind, the names of its zones, and dates and times. So it differs from a
line of the other files:

* `file` is the path below `corpus/vendored/`, and there is no input.
* `components` counts the BEGIN lines by name. A name that is not one of RFC
  5545, VAVAILABILITY or AVAILABLE is counted as `other`.
* `tzids` has every TZID parameter and TZID property, as written.
* A row has no `uid`. `first` is the place of its first component among the
  VEVENT, VTODO and VJOURNAL components of the object, from 0.
* An `error` is the class alone: the name of the variant for ical-rs, the class
  and that of its cause for ical4j, the name of the error for ical.js. A panic
  is `panic`. The messages that the recorders write themselves are whole.
* A value of ical.js that is no time is `other`.

`object`, `status`, `occurrences`, `more`, `window`, `kept_bom` and
`replaced_bytes` are as above.

### Windows

No seed takes part. The window of a file reaches from 40 days before its first
DTSTART to 400 days after it, at 03:07:13, so that a yearly rule shows a second
instance. The first DTSTART is the first one written in a VEVENT, VTODO or
VJOURNAL, not one of a VTIMEZONE. Without one the first DUE there counts, and
without either January 1, 2024, also for a file with no such component. A file
with a rule by the second has 30 seconds on each side of that time. An instance
or an override outside the window is not recorded, so an empty `occurrences`
does not say that a series is empty.

### A series that does not end

`ICAL.Event` does not return from the series of
`icalendar/calendars-invalid_duration.ics`, whose DURATION is
`P999999999999999999W`. The recorder ends a series of a vendored file after 20
seconds. That row is `stopped`, and its `occurrences` are empty. The limit is
the recorder's and not the library's.

### Zones of a file

In a probe with a VTIMEZONE at +03:00, named `America/New_York` or `MyZone`, all
three libraries used the definition of the file and not their own zone data.

* **ical-rs**: `tzdb::zones` takes each VTIMEZONE of the object, and its own
  zone for a name that the file does not define. A name that neither has is read
  as a time without a zone, which the library gives as UTC.
* **ical4j**: `CalendarBuilder` registers the definitions of the file. A name
  that neither has raises a `ZoneRulesException`.
* **ical.js**: a property takes the definition of its calendar. With
  `timezones-ical-library` the package's zones stand in for the names that the
  file does not define. With `none` such a time has no zone.

### Counts

| Library | Files read | Refused | Rows answered | Failed | Inexpressible | Stopped |
|---|---|---|---|---|---|---|
| ical-rs | 203 | 5 | 160 | 0 | 0 | 0 |
| ical4j | 159 | 49 | 119 | 7 | 0 | 0 |
| ical.js, each way of giving zones | 200 | 8 | 132 | 5 | 20 | 1 |
