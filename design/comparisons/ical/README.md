# What iCalendar libraries return for series and files

The recorders of [the plan](../../calendar.md#outside-implementations) for
overrides and of files. Each gives the same input to one library, calls the library's own
code and writes one JSON object per line to `design/results/`. Nothing here
reads Occura or its model, and no line holds an expected value. The comparison
is a later step. CI checks the formatting of the Rust programs and compiles and
runs nothing here.

The inputs, programs and results of [the trial](trial/README.md) that chose the
libraries are separate and stay as they were.

| Task | Library | Version and pin | Zone data |
|---|---|---|---|
| `mise run record-ical-rs` | [ical-rs](ical-rs/src/main.rs), `IcalRecurTimeline` | 0.7.3, `ical-rs/Cargo.lock` | 2026f, bundled |
| `mise run record-ical4j` | [ical4j](ical4j/Record.java), `ComponentGroup.calculateRecurrenceSet` | 4.5.2, `ical4j/pom.xml`, the five jars checked against `ical4j/jars.sha256`. Java and Maven on the task | 2026e, bundled |
| `mise run record-icaljs` | [ical.js](icaljs/record.mjs), `ICAL.Event` | 2.2.1, `icaljs/package-lock.json`. Node on the task | none of its own |
| `mise run record-libical` | [libical](libical/record.c), `icalcomponent_foreach_recurrence` | 4.0.9, the source of the release, checked against its checksum in [mise.toml](../../../mise.toml). CMake and Ninja on the task | 2026f, built in |

The versions are those the plan names. Each of the first three was still the
newest release of its package on December 25, 2026. libical is pinned as
[compare-ends](../ends/README.md) pins it.

The libical task builds the library from the pinned source and links the
recorder, a C program, with it. The C compiler is the one of the machine: mise
installs none. The build leaves out ICU, so this libical has no RSCALE, and
Berkeley DB. libical is under LGPL-2.1 or MPL-2.0, at the user's choice.
Nothing of its source is in this repository.

ical.js takes its zones from the caller, so each of its inputs has two lines,
told apart by `zone_data`. With `none` the input goes in as it is, and a time
with a TZID is read as a time without a zone. With `timezones-ical-library
3.2.0` (tzdata 2026f, pinned in the same lock file) the recorder registers that
package's VTIMEZONE for each TZID first.

Each task runs with `TZ=UTC`, and two runs from an empty target, in two
directories, give the same bytes.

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

* **A policy** for a gap or an overlap. None of the four has one. The input of
  a case with another policy is recorded as it is.
* **A length attached to a compiled plan.** It is part of no component. The one
  such case is `inexpressible`.
* **A set, the other queries and a page.** Every line is one expansion over a
  window. `ask` names the case's question.
* **The projection zone** of dates and floating times. ical-rs reads them as
  UTC. A case in another zone has its window in instants of that zone.
* **An override**, for libical. [See above](#libical).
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

## libical

`icalcomponent_foreach_recurrence` expands one component, and libical has no
call that applies an override to a series. So the recorder gives it each
component without a RECURRENCE-ID, and no override. The line of a series holds
the instances of the master alone, as though it had no overrides. A series
without a master is `inexpressible`, and so is a UID of a file that has
overrides only. It gives no key, so every key is `null`. It takes a window and
gives the occurrences that overlap it, as instants. The recorder writes them as
dates if the DTSTART is a DATE, and without a `Z` if the DTSTART has no zone.

Each parser call, walk and zone has a process of its own and 10 seconds, so that
a call that does not return is `stopped`, and one that ends the process is
`failed`. A process may take 2 GiB of memory. The bound is of time: the one
`stopped` answer of these lines is the zone of `zones/until-after-the-last-year.ics`,
and every other question took under 2 seconds when they were recorded.

libical's parser drops what it cannot read and returns the rest, so a line of
libical has three members that the others do not need:

| Member | Meaning |
|---|---|
| `parse_errors` | The number of errors that the parser put in the components |
| `library_error` | The error that the library had set when it returned from a walk or a zone |
| `cut_at_nul` | The file has a NUL byte. The parser takes a C string, so it saw the bytes before it |

A line is `refused` only if the parser returned no component.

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

libical is not in the table: it is given no override.

All four also return answers for many series that the profile refuses, such as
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
recorded here: a later package takes them. Three files on a missing VERSION
(#220), `version-and-prodid-missing.ics`,
`version-missing-and-another-scale.ics` and
`version-missing-before-another-version.ics`, are newer than the results and not
recorded.

| Set | Inputs |
|---|---|
| `written` | Every `.ics` file of `design/corpus/written/` without a VTIMEZONE of its own. The five with one are [recorded with their zones](#files-with-their-own-zones) |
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
* **libical**: `icalparser_parse_string` on the bytes. Several calendar objects
  come back as the components of one, and each is an `object`. Rows are one per
  VEVENT, VTODO or VJOURNAL without a RECURRENCE-ID, in the order of the object.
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
  is `panic`. The errors of libical are its own fixed texts, which name a class.
  The messages that the recorders write themselves are whole.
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

In `icalendar/calendars-invalid_duration.ics`, whose DURATION is
`P999999999999999999W`, `next()` and `getOccurrenceDetails` return, and
`endDate.toUnixTime()` on the end that `getOccurrenceDetails` gives does not. The recorder ends a series of a vendored file after 20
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
| libical | 205 | 3 | 151 | 0 | 10 | 0 |

## Files with their own zones

The same tasks give each library the files that define their own time zones,
and also ask it for the offsets of those zones. A result file is named
`ical-zones-<library>-<version>-<set>.jsonl`. The programs that write the inputs
are [zones.rs](inputs/src/zones.rs) and
[zones/generate.rs](inputs/src/zones/generate.rs).

| Set | Inputs |
|---|---|
| `written` | Every `.ics` file of `design/corpus/written/zones/`, and the five files beside that directory that have a VTIMEZONE |
| `generated` | 12 files of each of 12 kinds from a fixed seed: yearly rules from 2007 and from 1601, onsets written one by one, a change of rules, names of the zone data with a definition that agrees, disagrees or covers two years, a single offset, offsets of parts of an hour, an end in a second zone, one name in two objects and a Windows name |
| `vendored` | The 81 [vendored files](#vendored-files) that have a VTIMEZONE. Their lines hold what a line of a vendored file may hold, the ranges and the offsets |

Nothing under `design/corpus/` changes, and no expected answer is read. The
cases that `cases.rs` describes by parts have no file and are not recorded. The
eleven files of the limit on the days of a definition (#194), `days-*.ics` and
`count-does-not-bound-the-days.ics`, are newer than the results and not
recorded.

### The window and the ranges

A line has one `window` for its occurrences. It reaches from 40 days before the
first date that a VEVENT, VTODO or VJOURNAL writes in DTSTART, DTEND, DUE,
RDATE, EXDATE or RECURRENCE-ID to five years after the last such date, at
03:07:13. A file without one has its window from January 1, 2024.

`ranges` are the spans of time in which the offsets of the zones are read. Every
year that the file writes in one of those properties, in a definition or
outside it, or in the UNTIL of a rule, gives the span from January 1 of two
years before it to January 1 of three years after it. Spans that touch are one.
Both stay inside the years 1 to 9999.

For a vendored file one more year counts: a yearly rule of a definition with a
COUNT gives the year of its DTSTART and COUNT − 1 intervals, the year of its
last onset if every year has one. Such a rule can end far from every written
year.

### A line

A line is like [a line of a file](#files), with two differences.

An occurrence is `[key, start, end, start offset, end offset]`. An offset is in
seconds east of UTC, and `null` where the library gives none: ical-rs and
libical give none, ical4j and ical.js give none for a date or a time without a
zone.

A line that was read also has `zones`. Each has `object`, `tzid`, `status`,
and `error` or `offsets` and `more`. `offsets` follows `ranges`: each entry is
the offset at the start of the range and the changes in it, each as
`[instant, offset]`. At most 200 changes of a range are written, and `more`
says that others were left out.

| Library | The zones of a line | How an offset is read |
|---|---|---|
| ical-rs | Those of `tzdb::zones` for each object: every VTIMEZONE, then the bundled zone of each other TZID that it knows | `IcalTz::local` at the start of a range, then the zone's own transitions, which is what `local` reads |
| ical4j | Every TZID that the returned calendar names or defines, with the zone of `TzId.toZoneId` on the parser's registry. `object` is always 0 | `ZoneRules.getOffset`, sampled every six hours and narrowed to the second |
| ical.js | Every TZID that an object names or defines, with `getTimeZoneByID` of its calendar, else the registered zone. `offsets` is `null` if there is neither | `convertToZone`, sampled and narrowed the same way |
| libical | Every TZID that an object names or defines, with `icalcomponent_get_timezone` of the object, else a built-in zone, as for a date of the file. `offsets` is `null` if there is neither | `icaltimezone_get_utc_offset_of_utc_time`, sampled and narrowed the same way |

For ical4j, ical.js and libical, two changes less than six hours apart that undo each
other are not seen.

The ical4j recorder clears the parser's registry after each file. ical4j takes
the ids of its zones from a pool of the process.

ical.js has three lines for each input, told apart by `zone_data`: `none`, with
nothing registered; `file`, with each VTIMEZONE of the file registered in
`ICAL.TimezoneService` under its TZID; and the zone package, as for the files.

For ical.js, `convertToZone` looks the offset of an instant up with the UTC
reading as though it were a reading of the zone. So an instant in its `offsets`
is the reading at which the offset changes, written with a `Z`, and not the
instant of the change. Before the first onset of a definition it gives 0.

ical.js bounds no work, and did not return from some rules that give no date or
very many. So in this mode each walk over a series and each zone has 10 seconds,
and is `stopped` after that. The lines with `stopped` are of 34 files of
`zones/`: definitions with a rule by the second on February 30, and
`labels-after-the-last-year-are-not-counted`, with a rule by the second from
December 31, 9999. The bound is of time, so a machine many times slower could
stop a question that this one answered. Every question that ended took under one
second when these lines were recorded. [libical](#libical) has its own bound of
10 seconds.

### The vendored definitions

The ranges of each vendored file reach the last onset of each of its
definitions:

* One definition has a rule with a COUNT, `posix/Europe/Vaduz` in
  `icalendar/calendars-timezone_rdate.ics`: 15 yearly onsets from 1981. The last
  is in 1995. libical puts it on September 24, 1995, inside a range. The other
  three refuse the file.
* Every other bounded rule of a definition ends with an UNTIL, whose year is
  written. The other onsets are written one by one, or their rule has no end.

No range of a vendored file has more than 200 changes.

### How each uses a VTIMEZONE

This is what was seen. The files named are in `design/corpus/written/zones/`,
and the others are generated.

| Library | When a definition in the file is used | A name without a definition |
|---|---|---|
| ical-rs | Always, known names included. For a name that the zone data knows, the data fills in what the definition does not cover | The bundled zone. A name that neither knows is read as a time without a zone |
| ical4j | Always, known names included, and nothing is filled in | The bundled zone. A name that neither knows fails the row with `ZoneRulesException` |
| ical.js | Always for a definition in the same calendar object, known names included, also with the zone package registered | With nothing registered, a time without a zone. A registered zone of the name is used |
| libical | Always for a definition in the same calendar object, known names included, and nothing is filled in | The built-in zone. A name that neither knows is read as a time without a zone |

The evidence:

* `definition-of-a-known-name` defines `Asia/Tokyo` with offsets of +01:00 and
  +02:00. All three put 12:00 on March 29, 2025 at 11:00Z. The offsets of
  ical-rs for that zone begin at +09:00, from the zone data, and change to those
  of the file at its first onset. The generated files
  `known-name-that-disagrees-*` show the same with other names.
* In the generated file `known-name-of-some-years-0`, New York is written for 2016
  and 2017 only and the series is in 2020. ical-rs reads it in summer time, from
  the zone data. ical4j keeps the last offset of the file, and so does ical.js.
  In `known-name-of-some-years-3` the series is before the written years and the
  file is three hours from New York: ical-rs reads New York, ical4j the offset
  that the file says came before its first onset, and ical.js offset 0.
* `known-name-without-a-definition` has `Asia/Tokyo` without one. ical-rs and
  ical4j read it at +09:00, ical.js only with the zone package.
* `unknown-name-without-a-definition` and `name-in-another-case`: ical-rs gives
  a time without a zone, ical4j fails.
* `definition-in-another-object` has the definition in the first calendar object
  and a second event without one in the second. ical-rs and ical.js give the
  second a time without a zone. ical4j returns one calendar, the second, and
  reads its event by the definition of the first. ical.js does that too when the
  definitions are registered, which the `file` lines show.
* `definition-in-a-skipped-component`: a VTIMEZONE inside another component
  defines nothing for ical.js, and ical4j fails.

libical shows the same with the same files. It puts
`definition-of-a-known-name` at 11:00Z. In `known-name-of-some-years-0` it keeps
the last offset of the file, and in `known-name-of-some-years-3` it reads the
series before the written years at the offset that the file says came before its
first onset, both as ical4j does. It reads `known-name-without-a-definition` at
+09:00. It gives a time without a zone for `unknown-name-without-a-definition`,
`name-in-another-case`, the second object of `definition-in-another-object` and
`definition-in-a-skipped-component`. A VTIMEZONE without a VCALENDAR around it
gives libical no zone, as in the vendored
`icalendar/timezones-issue_237_brazilia_standard.ics`.
