# Plan for iCalendar and calendar support

**Status: a plan. Nothing here is implemented.** It was written on
2026-12-24 for [issue 40](https://github.com/chaptersix/occura/issues/40),
after the owner asked for iCalendar and calendar support in general. It
decides how the work is verified, how it is structured, what is in scope and
in which pieces it is built. The owner delegated the decisions and reviews
them later, so [each one is listed](#5-decisions-risks-and-what-stops-the-work)
with its reasons, the options that lost and how to reverse it.

Occura today evaluates the start instants of an RRULE fragment, a cron
expression or a Temporal spec. [The profile for event ends](../docs/rfc5545.md#event-ends-and-durations)
and [the overlap query](../docs/engine.md#occurrences-that-overlap-a-window)
are written and not implemented. [The research record](calendar-research.md)
holds the evidence behind this page: what was read, what was installed and
run, and what each outside implementation returned.

The order of this page is the order of the decisions. Verification comes
first because it limits the rest: a feature that cannot be checked
independently is out of scope or waits.

## 1. How it is verified

### What stays as it is

[The format playbook](../docs/formats.md) applies to every package below
without change: the profile is the authority, expected values are derived by
hand, the model is independent, a disagreement is a finding, upstream bugs
are not ported, and every check is shown to fail on a planted fault. The
[format gate](../docs/testing.md#format-gate) and the
[limits gate](../docs/testing.md#limits) list what a package still lacks.
The reader of calendar files is a new format, `ical`, and gets every
artifact in the manifest without a waiver.

### What the research changes

Four findings shape the rules that are new.

1. **Outside implementations cannot arbitrate.** More than 50 libraries in nine
   languages were installed and run on 48 to 96 hard cases. None was right on
   all of them. The errors are shared: python-dateutil, the Rust `rrule`
   crate, rrule.js and everything built on them are one lineage on rules,
   and nine libraries from five lineages treat a DTEND length as wall-clock
   time. Agreement between implementations is therefore weak evidence, and
   the count of agreeing libraries is no evidence at all.
2. **RFC 5545 does not define overrides.** It never says that a component
   with RECURRENCE-ID replaces the generated instance, what that component
   inherits, or what happens when the instance does not exist. Those rules
   come only from RFC 4791 (CalDAV) and RFC 5546 (iTIP). Most rules of the
   overrides profile are therefore *Choices*, in the sense of
   [the durations profile](../docs/rfc5545.md#event-ends-and-durations), and
   each needs its alternative written down.
3. **Every tested library can be made to hang or to lose data silently.**
   `FREQ=SECONDLY;COUNT=1000000000` with a far window ran past 20 seconds in
   23 libraries. Four returned nothing without an error. One aborted on
   100,000 nested components. A reader of untrusted files needs limits and
   budgets as part of its meaning, as the engine already has.
4. **Products document their deviations.** Microsoft lists Outlook's and
   Exchange's rule by rule. They are recorded as observed behaviour. There is
   no compatibility mode, as [rule 6](../docs/formats.md#rules) says.

### Rules added for this work

* **A reference is named per feature, with its lineage and its excluded
  cases.** A recorded result counts only for the features listed for that
  reference below. Two references of one lineage count once.
* **A Choice needs two things before code:** the alternative, and a
  hand-derived example where the two differ. A judge confirms each Choice in
  the profile before stage B starts, as was done for
  [issue 55](https://github.com/chaptersix/occura/issues/55).
* **Hand-derived cases come before recorded ones.** The author of the cases
  writes them from the profile and a calendar, and commits them before the
  recorder's output exists in the branch.
* **A vendored file keeps its licence notice and its source commit**, in
  `design/corpus/NOTICE.md`. A file whose licence does not allow vendoring is
  fetched by a pinned task and never committed.
* **Robustness is a tested property.** Each entry point that takes untrusted
  text has a fuzz target, an entry in `design/limits.toml` for every limit,
  and a test that its time is linear in the input for the inputs that broke
  other libraries.

### Who may not see what

| Role | Reads | Must not read |
|---|---|---|
| Profile author | The RFCs and errata, the research record, the engine documents | Nothing is closed |
| Model author | The profile, other `*_reference.rs` files, chrono and jiff | The evaluator's source and tests, git history that contains them, recorded results, hand-derived cases |
| Evaluator author | The profile, the architecture, the shared layers in `src/` | The model, the recorded results |
| Case author | The profile and a calendar | The model, the evaluator and any recorded result, until the cases are committed |
| Recorder | The profile's scope, the reference's own source | Occura's evaluator and the model |
| Comparison author | Everything. Edits neither the model nor the evaluator | |
| Judge (a Fable session, never the author) | Everything, at the exact commit | |

Model and evaluator are written by different sessions. The model file does
not import `occura` or `design/kit.rs`. A judge checks that from the
`use` lines and the manifest of `design/Cargo.toml`.

### Feature by feature

Sections are those of RFC 5545 unless another document is named. *Model* is
the independent model. *Cases* are hand-derived. *Refs* are the outside
implementations whose recorded results count, by the
[table below](#outside-implementations).

| Feature | Authority | Model | Cases and properties | Fuzzing and limits | Proof | Refs |
|---|---|---|---|---|---|---|
| Lengths: DTEND, DURATION, attached lengths | §3.3.6, §3.6.1, §3.8.2.2, §3.8.2.5, §3.8.5.3. [The profile](../docs/rfc5545.md#event-ends-and-durations) is confirmed | `design/duration_reference.rs`, in progress | The profile's example tables. For generated plans, the end from the evaluator equals the end from the model, for all 25 policy pairs around real offset changes | The `model` fuzz target gains lengths. The limit of 315,537,897,599 seconds | Lean: days first and then seconds, the end never precedes the start | ical4j, libical 4, ical-rs |
| Overlap query | [The engine contract](../docs/engine.md#occurrences-that-overlap-a-window). RFC 4791 §9.9 for the zero-length rows | The same file: filter a wide list of starts with their ends | The window table of the contract. Overlap equals the filter. Pages joined by `resume` equal one call. A larger budget never changes an answer. A planted fault in the lower bound is caught | A new `overlap` fuzz target. Page and work limits | Lean: an occurrence in progress at a starts at a − N − V + 1 or later, so the search loses nothing | ical4j and ical-rs for the window test only |
| Overrides: one instance replaced or cancelled | §3.8.4.4 for the key. RFC 4791 §4.1, §9.6.5 and RFC 5546 §2.1.5 for the meaning. Mostly Choices | `design/series_reference.rs`: enumerate the master, then apply a map from original start to instance | Each Choice with its alternative. The series equals the master where no override applies. An override outside the window that moves an instance into it is returned. Pages equal one call | A structured `series` fuzz target against the model. Limit on the number of overrides | Lean: the instances of a series are the master's, minus the replaced keys, plus the replacements, each once | ical4j, ical-rs, ical.js |
| Overrides: RANGE=THISANDFUTURE | §3.2.13, §3.8.4.4. Exact or nominal shift is not stated: Choice | The same model: a piecewise shift by original start | A later single override is not shifted. A later range replaces the earlier one from its key. Shift across an offset change, both readings shown | The same target | Lean: the ranges split the original starts into segments, and each start is in exactly one | ical-rs, ical.js. Nothing on the JVM, in Go, C, PHP or .NET implements it |
| Content lines, parameters, components | §3.1, §3.2, §3.4 to §3.6, RFC 6868, verified errata 2527 and 5505 (held) | `design/ical_reference.rs`: a second reader, slow and by the grammar | The ABNF row by row. Unfold on octets before decoding. Round trip: reading what the model writes gives the same tree | An `ical` byte target: no panic, the limits hold, time linear in the input. Seeds from the vendored malformed files | None. Kani is not planned here: [its harnesses already exceed memory](https://github.com/chaptersix/occura/issues/76) | ical4j and ical.js, for the class of the answer only: read or refused |
| VEVENT, VTODO and VJOURNAL to a series | §3.6.1 to §3.6.3, §3.8.2, §3.8.5, RFC 4791 §9.9 for effective times, RFC 10051 §11.1 | The same file: from a component tree to master, overrides and lengths | One file per rule of the profile, hand-written. The series from the reader equals the series built by hand through the typed API | An `ical_events` structured target: generate a tree, write it, read it, compare with the model | None | ical4j, ical-rs |
| VTIMEZONE to a zone table | §3.6.5, §3.8.3, verified erratum 3740 | `design/vtimezone_reference.rs`: onsets as a plain list | Offsets before the first onset, at an onset, after the last. For the vendored IANA-derived files, the table equals jiff's offsets in the years both cover, and every difference is classified | The `ical` targets. Limits on observances and onsets | The existing [ZoneTable](../formal/ZoneTable.lean) proofs apply to the table once built | ical4j, libical 4, ical.js |
| Busy time over many plans | RFC 4791 §7.10 for which events count and for merging. The merge itself is set arithmetic | `design/busy_reference.rs`: mark every second of small windows | The §7.10.1 example after verified errata 4162 and 4163. Merged periods are disjoint, ordered and cover exactly the union. The batch form equals the single call row by row | The `batch` target gains the call | Lean: the merge returns disjoint ordered periods with the same union | CalendarServer's free/busy tests as data. sabre/vobject for periods that do not touch the window edge |
| PERIOD-valued RDATE | §3.3.9, §3.8.5.2, §5 item 2 (a lower-case "should") | The durations model, extended | The period's length wins over the plan's for that start. EXDATE matches its start | The `model` target | None | ical4j, ical-rs |
| RSCALE=GREGORIAN with SKIP | RFC 7529 §4. Its expansion procedure is not normative | An extension of `design/enumeration.rs` | The Gregorian example of §4.3.4, the only one the RFC has. Negative BYMONTHDAY under SKIP is not stated: Choice | The `parse` and `model` targets | Lean: with SKIP=OMIT the rule denotes what it denotes today | libical 4, lib-recur, rrule-temporal |

### Outside implementations

Each was installed and run. The versions are those tried. *Counts for* lists
the only features for which its recorded results are evidence. *Excluded*
lists inputs where it was seen to depart from the RFC, which the recorder
leaves out or the comparison classifies as a named deviation.

| Reference | Lineage | Zone data | Counts for | Excluded, as observed |
|---|---|---|---|---|
| ical4j 4.5.2 (JVM, BSD-3-Clause) | Own | Bundled, 2026e. The file's VTIMEZONE wins | Lengths, single overrides, PERIOD RDATE, VTIMEZONE | DTSTART in a gap (03:30 sticks on the next day). `YEARLY;BYMONTHDAY` without BYMONTH. Every RSCALE and SKIP. Its VFREEBUSY with overrides. THISANDFUTURE, which it reads as one instance |
| ical-rs 0.7.3 (Rust, MIT or Apache-2.0) | Own | jiff's bundled data, 2026f | Lengths, single overrides, THISANDFUTURE, PERIOD RDATE | Starts in a gap, which it skips. A VTIMEZONE that does not recur without end, which it fills from IANA. BYWEEKNO without BYDAY. Negative durations, which it swaps |
| ical.js 2.2.1 (JavaScript, MPL-2.0) | Own | None. VTIMEZONE only | THISANDFUTURE, single overrides, VTIMEZONE | Every length from DTEND across an offset change. Gaps and overlaps. PERIOD RDATE, which throws. RDATE without RRULE. BYWEEKNO without BYDAY |
| libical 4.0.9 (C, LGPL-2.1 or MPL-2.0) | Own | The file's VTIMEZONE, else a directory that the task sets | Lengths, RSCALE and SKIP, VTIMEZONE | Overrides, which it does not apply. TZID on RDATE, which it ignores. A zero-length result in an overlap |
| lib-recur 0.17.1 (JVM, Apache-2.0) | Own | The JDK's | Gregorian SKIP | SKIP with BYMONTHDAY and BYDAY together, which crashes. The second 01:30 in an overlap |
| rrule-temporal 2.3.2 (JavaScript, MIT) | Own | Node's ICU | RSCALE and SKIP | Starts in a gap, which it skips |
| python-dateutil and rrule.js | One lineage with the Rust `rrule` crate | | Rules only, [as today](../docs/testing.md#local-commands) | Unchanged |

Rejected as references, with the observation: recurring-ical-events, `ical`,
icalevents and khal (dateutil below, and DTEND read as wall-clock time).
sabre/vobject (DTEND nominal, RRULE lost when an RDATE is present). Ical.Net
(a UTC RECURRENCE-ID does not match a zoned start, and an hourly rule stops
in an overlap). node-ical, calcard and calcard-next (a custom TZID is read as
UTC without an error). gocal (silent empty answers). The .NET, PHP and Ruby
runtimes also cost more to pin than they add.

How they are run: one recorder per reference under `design/comparisons/ical/`,
each a small program that calls the library's own code and prints one JSON
case per line, as [stage B](../docs/formats.md#stage-b-three-authors-in-parallel)
describes. A `record-ical-<name>` task in `mise.toml` pins the toolchain and
the library. Each Rust reference is its own binary with its own lock file:
in one binary, Cargo unified features and two libraries read the system's
zone files. Every recorder runs with `TZ=UTC`: with another host zone
rrule.js changed 35 of 48 answers. Recorders run by hand and their output is
committed. CI reads the committed lines and installs none of this.

A reference's zone data can differ from Occura's 2026f. Recorded cases
therefore use instants from 2000 through 2025 in zones without a change of
rules since 2025a, or carry their own VTIMEZONE.

### Public corpora

Licences are as read in each archive on 2026-12-24. This is a reading by the
planner and not legal advice. The owner should confirm it before the first
vendored file merges.

| Corpus | Licence | Use |
|---|---|---|
| RFC 5545, 4791, 7529 and 7953 examples | IETF Trust. JSON examples are code components under BSD-3-Clause. iCalendar examples are not named in the Trust's list | Rewrite as cases with the section cited. RFC 4791 §7.8 and §7.10 give expected expansion and free/busy results. Skip the "Friday the 13th" example of §3.8.5.3, whose start is unsynchronized, and the RFC 7953 examples, which contain date errors and have no errata |
| CalDAVTester, 1,975 files: 481 with RECURRENCE-ID, 62 VFREEBUSY, 19 RSCALE, a set of bad files | Apache-2.0 | Vendor a reviewed selection as reader inputs and fuzz seeds. Its expected results are in XML scripts and are not used |
| CalendarServer `test_icalendar.py` and `test_freebusyquery.py` | Apache-2.0 | Vendor the inputs. Derive the expected values again by hand |
| sabre/vobject 4.2.2 tests | BSD-3-Clause | Inputs for override edge cases |
| python-dateutil `test_rrule.py`, Ical.Net `RecurrenceTestCases.txt` | BSD-3-Clause, MIT | Rule vectors, as the dateutil comparison already does. The `contrib/libical` copy in Ical.Net is not MIT |
| libical `zoneinfo/`, 597 VTIMEZONE files | CC0-1.0 | Vendor about 40 that cover each kind of rule. Fetch the rest in a sweep |
| lib-recur `RScaleTest` | Apache-2.0 | Gregorian SKIP inputs |
| libical rule and RSCALE vectors, ical.js tests, recurring-ical-events calendars, Thunderbird `test_recur.js` | LGPL or MPL | Never committed. Fetched by a pinned sweep task where useful. recurring-ical-events is the best catalogue of override scenarios and is read as a checklist |
| OSS-Fuzz corpus of libical, 8,218 inputs | None stated | Local fuzz seeds only. Never committed |
| Radicale, DAVx5, Nextcloud | GPL-3.0, AGPL-3.0 | Not used |

No public corpus was found for interoperability of whole events, and none for
JSCalendar that runs without a live server.

### Published behaviour of products

These are read from documents and were not tested against a product. Each
becomes a row of a table "Observed product behaviour" in the profile it
concerns, with the document, its version and section. None changes what
Occura computes.

| Product | Document | Behaviour that differs from RFC 5545 |
|---|---|---|
| Outlook | MS-STANOICAL v20240820 | No DTEND and no DURATION means one hour (2.1.4). EXDATE and RECURRENCE-ID match by day, not by time (2.2.81, 2.2.85). RANGE=THISANDFUTURE is ignored on import (2.2.18). RDATE is read only as a moved instance paired with an EXDATE (2.2.86). A rule that it cannot approximate drops the whole event (2.2.36). A VTIMEZONE is reduced to one yearly pair (2.2.47). An unknown TZID becomes the local zone (2.2.24) |
| Exchange and Outlook | MS-OXCICAL v20250520 | A monthly rule on day 29 to 31 uses the last day of a short month (2.1.3.2.3). A missing WKST means Sunday (2.1.3.2.1.9). A moved instance may not pass or share a day with its neighbours (2.1.3.1.1.20.18). Only the last EXDATE line is read by some versions (note 156). No sub-daily rule, BYWEEKNO or BYYEARDAY. COUNT at most 999 |
| Google Calendar | API guides and reference | A recurring event needs one IANA zone. A removed instance is an exception with the status cancelled. Its CalDAV has no VTODO, VJOURNAL or free-busy report. EXRULE is still accepted |
| Apple EventKit | `EKRecurrenceRule` | One rule, no sub-daily frequency, rule parts that do not apply are ignored without an error |

The two Microsoft documents contradict each other on BYHOUR and BYMINUTE, on
a missing DTEND, on the TZID of RECURRENCE-ID and on alarm triggers.

### What cannot be verified, and why

* **How Google, Apple and Outlook behave today.** Only their documents were
  read. Testing needs accounts and would send data to them.
* **That a Choice is right.** Where the RFCs are silent there is no
  authority. A Choice is checked for consistency with the rest of the
  profile and against what references do. It can still be the reading that
  users do not expect.
* **Errors that the model and Occura share through jiff.** Both read the
  same bundled zone data. [The zone data check](../docs/testing.md#zone-data)
  covers jiff's reading of it and not the data.
* **VTIMEZONE definitions in the wild.** The vendored set is derived from the
  IANA data. Hand-written and product-generated definitions are covered only
  by the few in the Apache-licensed corpora.
* **That the references are independent.** Lineage was judged from
  dependencies, file headers and comments, not from a full comparison of
  source.
* **JSCalendar 2.0.** It is a draft, so nothing can be pinned.
* **RFC 7953 availability.** Its worked examples are wrong and its procedure
  is "an example procedure", so there is nothing to derive expected values
  from.

## 2. Structure

### What is added, by layer

```
 files          [.ics text]  ──────────────►  ical reader      (feature `ical`)
                                                   │ master, overrides, lengths, TZIDs
 events         Series: a plan, its overrides and ranges        (core)
                   │
 lengths        Length on any plan, end of an occurrence        (core, issue 55)
                   │
 plans          Plan, CronPlan, SpecPlan, RecurrenceSet         (as today)
 queries        next / matches / between / resume               (as today)
                overlapping / busy                              (new, core)
```

Two properties decide where a thing goes:

* **Meaning that does not depend on a file format is core.** A length, an
  override and a busy period are defined on instants and plans. JSCalendar
  and a typed builder need them as much as a `.ics` file does. They live in
  `occura::recurrence`, under the `recurrence` feature, without a new
  dependency, in `no_std` with `alloc`.
* **Reading untrusted text is a format.** The reader lowers a file to the
  core types and adds no meaning of its own. It is
  `src/recurrence/ical/`, behind a feature `ical` that is off by default.

### Three structures compared

**A. One crate, the reader behind a feature.** Chosen.

```rust
use occura::recurrence::{ical, IanaZones, Limits, Series};

// Lengths and overlap need no file. Feature `recurrence`.
let plan = Schedule::parse(
    "DTSTART;TZID=America/New_York:20240308T220000\n\
     DTEND;TZID=America/New_York:20240309T080000\n\
     RRULE:FREQ=DAILY",
)?
.compile_in(new_york, PRE_TRANSITION)?;
let page = plan.overlapping(a..b, Limits::default())?; // start and end of each

// An override, built by hand. The key is the original start.
let series = Series::new(plan)
    .replace(march_9, Span::new(march_9_at_23, march_10_at_9)?)?
    .cancel(march_12)?;
let page = series.overlapping(a..b, Limits::default())?; // key, start, end

// A file. Feature `ical`. The text comes from the caller.
let calendar = ical::Calendar::read(text, ical::ReadLimits::default())?;
for event in calendar.events() {
    match event.compile(&IanaZones, None) {
        Ok(series) => show(event.uid(), series.overlapping(a..b, Limits::default())?),
        Err(error) => report(event.uid(), event.line(), error),
    }
}
```

**B. A second crate, `occura-ical`, in this repository.**

```rust
use occura::recurrence::{Limits, Series};
use occura_ical::{Calendar, ReadLimits};

let calendar = Calendar::read(text, ReadLimits::default())?;
let series: Series = calendar.events().next().unwrap().compile(&zones, None)?;
```

The calling code is almost the same. The differences are elsewhere. The
compiler would enforce that the reader uses only the public API, which
proves that API sufficient for an editor or another reader. Against it: a
second crate to publish and version in step, which only the owner can do; a
second lock file and set of tasks for every check; the format gate, the
limits gate and the proof audit all expect `src/recurrence/<format>`; and
the fragment parser and the reader share the value readers for DATE-TIME,
DURATION and RECUR, which would have to become public API first.

**C. No reader in Rust: the host turns a component into fragment text.**

```rust
let fragments = occura_host::split_calendar(text)?; // one fragment per VEVENT
let handle = occura_host::open(Format::RruleFragment, &fragments[0].text, None, zone, None)?;
```

This is the least code, and [the fragment profile](../docs/rfc5545.md#what-does-the-fragment-parser-accept)
already lists the steps as the caller's work. It fails on overrides: a
fragment is one component, and a series is several components that share a
UID. It would also put parsing of untrusted input in the crate that
"contains no recurrence logic", and give Rust callers nothing.

**Decision: A**, with one rule taken from B. The reader builds its results
through the public constructors of `Schedule`, `Length` and `Series`, and a
test in `design/formats.rs` fails if a file under `src/recurrence/ical/`
names a private item of another module. Moving the directory to a crate
later is then a mechanical change.

### The core additions

Names are decided here so that parallel packages agree. A package may change
a name with a reason in its pull request.

| Item | Shape | Notes |
|---|---|---|
| `Length` | Exact seconds, or nominal days and seconds. `#[non_exhaustive]`, built by `Length::exact`, `Length::nominal` and by parsing a DURATION value | [The profile](../docs/rfc5545.md#the-length-of-a-plan) |
| `Plan::lasting(Length)`, and the same on `CronPlan` and `SpecPlan` | Returns the plan with a length. `Invalid` if it has one | "A caller may attach a length to a compiled plan of any format" |
| `Span` | `start` and `end`, with `end ≥ start` | |
| `Spans` | The page of an overlap query: items and `more` | `#[non_exhaustive]`, read through accessors |
| `overlapping(window, limits)` and `resume_overlapping(window, last, limits)` | On every plan type, `RecurrenceSet` and `Series` | [The contract](../docs/engine.md#occurrences-that-overlap-a-window) |
| `Lasting`, a trait beside `Occurrences` | `end_of(start, work)` and the search reach N + V | A set needs it from its members. `Occurrences` is not changed, so no implementor breaks |
| `Series` | A plan with a length, single overrides and ranges. Implements `Occurrences` and `Lasting` | Its items carry the key: the original start |
| `busy(window, limits)` | Merged periods of one or many plans | Batch form in the host |
| `Zones`, a trait | From a name to a `Zone` | The reader and the host need it. The host already passes a loader function |

New code goes into new files: `length.rs`, `overlap.rs`, `series.rs`,
`busy.rs`. `query.rs` is changed by issues 12 and 17 and by the engine work
of issue 55, so a package here touches it only where it lists that.

### What this asks of issue 17

Issue 17 is open and changes the same types. Three points, in order of
weight:

1. **Keep `Occurrences` and one plan per format as the seam, and drop its
   option 3**, the private candidate-source trait. Lengths, overrides and
   sets compose above compiled plans and never need the RRULE grid.
2. **Mark `Limits`, `Page`, `Next`, `Policy`, `Gap`, `Overlap` and
   `Transition` as extensible before the engine work of issue 55**, with
   constructors where fields are public. That work adds result types beside
   them, and they should start out the same way.
3. **Give its zone provider (option 4) a resolver from a name to a zone.**
   That is the `Zones` trait above. If issue 17 does not take it, package
   R3 adds it.

### Reading files

No crate here opens a file, a socket or a URL. `ical::Calendar::read` takes
`&str`. A caller with bytes validates UTF-8 first, which RFC 5545 §3.1.4
makes the only charset to accept besides ASCII. The same holds for the host
and the bindings: they take the text. Reasons: the core is `no_std`, a path
API adds an error class per platform, and a caller that reads from a
database or a network already holds the bytes.

A reader of untrusted text needs limits that are part of its contract. The
profile fixes them. The starting values are 16 MiB of text, 65,536 bytes for
an unfolded line as in the fragment, a nesting depth of 8, and 65,536
overrides for one series. The reader keeps an explicit stack and does not
recurse. A file over a limit is `InputLimit` and never a partial result.

**Strict where meaning is at stake, tolerant where the RFC says to ignore.**
An unknown property, parameter or component is skipped, because §3.2 and
§3.6 say "MUST ignore". A structural fault, such as END without BEGIN, fails
the whole file. A fault inside one event fails that event with its line
number and leaves the others usable. Nothing is guessed: an unknown TZID is
`MissingZone` for that event and never UTC.

### Feature flags

| Crate | Feature | Default | Adds |
|---|---|---|---|
| `occura` | `recurrence` | on | Lengths, overlap, `Series`, busy |
| `occura` | `ical` | off | The reader. Needs `recurrence`, adds no dependency |
| `occura-host` | `ical` | on | Calendar calls. The crate is not published |
| `occura-wasm` | `calendar` | off | The calendar exports |

### Host API

[The host API](../docs/host.md) grows by one argument and two groups of
calls. No existing call changes its meaning.

```
open(format, text, start, zone, policy, length)        length: a DURATION value or none
overlapping(start, end, max_items, effort)             → items (key, start, end), cursor
resume_overlapping(start, end, last, max_items, effort)
end_of(start, effort)

open_calendar(text, zone, policy)                      → a batch: one row per event
uid(row), line(row)                                    which event a row is
```

* `length` is text in the `dur-value` grammar, which every binding can pass.
  It attaches a length as `lasting` does. A fragment with DTEND or DURATION
  takes none.
* A calendar is a [batch](../docs/host.md#batches) whose rows come from one
  file, in the order of first appearance of each UID. A row that does not
  compile keeps its status, as a batch row does today. The existing batch
  calls work on it, and `get(row)` gives a handle.
* Batches gain `overlap`, the batch form of `overlapping` with
  (row, key, start, end) entries, and `busy`.
* `zone` in `open_calendar` is the projection zone for floating and DATE
  events. A TZID is resolved by name against the bundled data.
* New status codes: none. New reason codes are appended with the next free
  numbers, as [the rule](../docs/testing.md#host-api) says.

### conformance.json

[The file](../docs/testing.md#conformance-cases) gets two new top-level
lists and keeps `version` 1, since "new cases and new members leave it as it
is".

* `spans`: single calls of `overlapping`, `resume_overlapping` and `end_of`.
  `open` has the new member `length`, which is `null` in every existing case.
* `calendars`: a text, the expected status and UID of each row, and calls
  over the rows as in `batches`.

A binding runs every list that it has calls for and says which it lacks, as
the rule for `batches` already allows. Cases with a new call do not go into
`cases` or `batches`, where a binding must fail on a call that it does not
know.

### Python

`Schedule.overlapping()`, `Schedule.resume_overlapping()` and
`Schedule.end_of()` beside the present methods, a `length=` argument to
`occura.open`, and `occura.open_calendar(text, zone=None, policy=None)`
returning the present batch type with `uid` and `line` columns. Items are
tuples of integers, and columns in the batch form, as today.

### WebAssembly

The module is 214,084 bytes after gzip, against a limit of 220,000: 5,916
bytes are left. Code is 128,432 of them and zone data 84,411.

* **Lengths, overlap, series and busy go into the present module.** They are
  core and small. Each package states the size before and after. The limit
  is raised by the measured amount in the commit that needs it, with the
  reason, as [mise.toml](../mise.toml) requires.
* **The reader goes into a second module**, `occura_calendar.wasm`, built
  from the same crate with the feature `calendar`. It holds everything the
  first does and has its own limit, set from its first build. A page that
  needs rules only keeps loading the small module.

The alternative is one module with a higher limit. It is simpler to build
and test. It makes every user of a cron line download a reader of calendar
files. The feature gate keeps that reversible in one line.

### Documents and gates

* `docs/icalendar.md` is the profile of the format `ical`, with the six
  required headings. `design/formats.toml` gets `[ical]` in the first reader
  package, so that `mise run formats` lists the remaining work from then on.
* Overrides and busy time are core semantics. Their profile is a section of
  `docs/rfc5545.md` for the meaning and of `docs/engine.md` for the queries,
  as for lengths.
* `docs/conformance.md` loses an item of its unsupported list in the package
  that implements it, and not before.

## 3. Scope

Issue 40 recommended against some of these. The owner's request is broader
than that issue. Each item was looked at again on the evidence above, and
the earlier reasons were kept where they still hold.

| Item | Decision | Reason |
|---|---|---|
| Lengths and the overlap query, issue 55 | **In, first** | Decided by the owner, profile confirmed, model in progress |
| Overrides: RECURRENCE-ID, one instance replaced | **In, second** | Every reader of real calendars needs it, and a key by original start is what the durations profile already prepared. Mostly Choices, so the profile is the hard part |
| Overrides: STATUS:CANCELLED | **In.** A cancelled instance does not occur | RFC 5545 gives CANCELLED no meaning for the set. RFC 4791 §7.10 makes it free time, and iTIP cancels an instance this way. The alternative is to list it with a status, which makes every caller filter. All tested libraries do that, and none says so |
| Overrides: RANGE=THISANDFUTURE | **In, as its own package after single overrides** | The text is five sentences and two libraries of independent lineage agree on the cases tried. RANGE=THISANDPRIOR is `Unsupported`: §3.2.13 says it "MUST NOT be generated" |
| Reading VEVENT from a `.ics` file | **In, third** | This is the request. Issue 40 listed it as possible later |
| VTODO and VJOURNAL | **In, in the reader, for their times only** | They share DTSTART, DUE or DURATION, RRULE and overrides with VEVENT, so the cost is a table of which property gives the end. A VTODO without DTSTART has no occurrences. Status, completion and RFC 10051's task states are not represented: its text does not mention recurrence, as issue 40 noted |
| VTIMEZONE | **In, opt-in, after the reader.** A name that the bundled data knows still resolves to the bundled data | Issue 40's reason was that per-file rules conflict with one pinned snapshot. That holds when the file silently overrides the snapshot, so it does not. But an event whose TZID is not an IANA name cannot be evaluated at all without its VTIMEZONE, and those are common: Outlook writes its own names. The definition is part of the input, so the answer is still a function of the input alone. The reader offers the table built from the definition, and the caller's `Zones` decides when to use it |
| Writing `.ics` | **Out, except the time properties.** `Schedule::source` and the builders already write those | Occura does not hold SUMMARY, ATTENDEE or any other property. A writer would lose them silently, or the crate would have to keep and escape everything. Writing the time properties back is needed for round-trip tests and stays |
| Alarms | **Out.** VALARM is parsed and skipped | The RFC does not say that a relative trigger fires for each instance, whether `P1D` before is nominal, or what an override inherits. A DATE event triggers in "the user's configured time zone", which a library does not have. A caller can add an offset to a start or an end |
| Busy time from events | **In, fourth** | It is what "operations on a million calendars" means, and the merge is exact set arithmetic with a short authority |
| VFREEBUSY components | **Out for now** | A reply holds explicit periods and no rule. Reading them is small and can follow a request |
| RFC 7953 availability | **Out** | Its examples contain date errors without errata, and two sections give different results for partial overlaps |
| Scheduling messages, RFC 5546 | **Out.** The reader exposes METHOD and does not act on it | Applying a message to a stored object needs the store, SEQUENCE and DTSTAMP ordering and a reply. That is a calendar client. The pure part is small and can be added on a request |
| CalDAV | **Out as a server and as XML.** Its tables are used as an authority | The §9.9 conditions and §7.10 are functions of calendar data and are what `overlapping` and `busy` compute. Collections, access control and reports are a server |
| JSCalendar | **Out until version 2.0 is an RFC** | RFC 8984 is about to be obsoleted by a draft that replaces the rule list with one rule and drops excluded rules. RFC 8984 also has a known fault in yearly ordinal BYDAY. The core types are chosen so that it fits later: its duration rule "match[es] the iCalendar DURATION value type", and its overrides are keyed by the original start |
| RSCALE=GREGORIAN with SKIP | **In, last, independent of the rest** | It is the only published change to RRULE itself, three references of separate lineage handle it, and JSCalendar needs the same rule |
| Non-Gregorian calendars | **Out** | Issue 40's reason holds: they need data the core does not have. The Chinese, Dangi and Islamic calendars need tables or astronomy and are not reproducible between libraries. ical4j returns wrong dates for them without an error |
| PERIOD-valued RDATE | **In, with the reader** | The durations profile already kept room for it |
| A second RRULE, EXRULE | **Stay `Unsupported`** | §3.8.5.3 calls a second rule undefined, and EXRULE was removed from RFC 5545. `RecurrenceSet` could express both later |
| EXDATE as DATE on a timed event | **Stays `Unsupported`** | Reported erratum 6316 asks what it means and has no answer. Tested libraries split evenly |
| A UTC EXDATE, RDATE or RECURRENCE-ID with a zoned DTSTART | **In, with the reader.** Matched by instant | The RFC allows it, and it is common in real files. This relaxes "all dates share a time basis" for that one pair of bases |
| Windows zone names | **Out.** A caller's `Zones` can map them | The mapping is CLDR data, which the core does not carry |
| jCal and xCal | **Out** | The same model in another syntax. No request |
| A calendar server, network access | **Out** | No reason was found |

Issue 40 said to stop and reassess after overrides. The owner has now asked
for the reader, so the order through the reader is fixed. The reassessment
stays, [as a report](#the-checkpoint) after the reader and before the fourth
phase.

### Choices the overrides profile starts from

The profile author confirms or changes these with examples, and a judge
decides, before any model or evaluator is written.

| Question | Start from | Alternative |
|---|---|---|
| What an override does | It replaces the instance whose original start equals its RECURRENCE-ID | None in practice. Stated because RFC 5545 does not |
| How the key is matched | By instant for UTC and zoned values, by date for DATE, by local reading for floating | By written text, which fails for a UTC key on a zoned start |
| An override with DTSTART and without DTEND or DURATION | It has the length of §3.6.1: zero, or one day for DATE | It inherits the master's length. Not stated anywhere |
| An override without DTSTART | It keeps the computed start and end | `Invalid` |
| A key that is no instance of the master | `Invalid` for that event, with a reason. One named option admits it as an added occurrence, which is what RFC 5546 §3.2.4 says of ADD | Add it silently, as most libraries do. Drop it silently, as ical.js does |
| Overrides without a master | Each is a single occurrence, as RFC 4791 §4.1 allows | `Invalid` |
| EXDATE on an overridden instance | The instance is gone and the override with it: the set is formed before overrides | The override stands. Of 21 libraries tried, 5 drop the override, 15 keep it and 1 fails |
| Two overrides with one key | The higher SEQUENCE, then the later DTSTAMP, from RFC 5546 §2.1.5 | `Invalid` |
| Two instances at one start after a move | Two items with different keys. The cursor is the pair of start and key | One item, as a set does for equal starts |
| The shift of THISANDFUTURE | The difference of the two local readings, in days and seconds, applied to each later local reading. Exact seconds in UTC | Exact seconds always, which moves later instances by an hour after an offset change |
| The length under THISANDFUTURE | The override's own: exact from DTEND, nominal from DURATION | The master's kind of length |
| A later range | It replaces the earlier one from its key on, measured from the unshifted instance | Shifts add up |

## 4. Work packages

### Rules for every package

* An author is an Opus session for engine code, models, profiles and
  comparisons, or a Sonnet session for mechanical work that the package
  specifies fully. A judge is a Fable session that did not write it.
* One package, one session, one branch, one pull request. A session edits
  only the files its package lists. If another file must change, it says so
  in its report.
* A failing example or property is committed before the code that makes it
  pass.
* When an author pushes a finished commit, its judge starts at once, beside
  CI and the long local checks. If a test or the review leads to a change,
  the judge reads the difference. A merge needs both an approval that covers
  the exact commit and green CI on it.
* No session posts on GitHub, uses another branch, force-pushes, skips or
  weakens a test, or puts personal data, model names or private notes in the
  repository.
* At most four author sessions run at once.

Every issue below ends with the acceptance line "`mise run verify` passes,
and the pull request uses the template's sections". It is not repeated.

### Phase 1: lengths and overlap (issue 55)

| # | Package | Depends on | Model | Files |
|---|---|---|---|---|
| D1 | Independent model of lengths and overlap. Running now | The profile | Opus | `design/duration_reference.rs`, `design/duration_cases.rs`, `design/Cargo.toml` |
| D2 | Lengths in the engine | Issues 12 and 17 merged | Opus | `src/recurrence/length.rs` (new), `mod.rs` (DTEND and DURATION lines), `reason.rs`, `tests/durations.rs`, the reason rows of `host/src/status.rs` and `docs/host.md` |
| D3 | The overlap query in the engine | D2 | Opus | `src/recurrence/overlap.rs` (new), a hook each in `query.rs`, `cron/mod.rs`, `temporal/mod.rs` and `set.rs`, `tests/overlap.rs` |
| D4 | Recorders for ical4j, libical 4 and ical-rs | The profile | Sonnet | `design/comparisons/ical/`, `design/results/ical-*.jsonl`, three tasks in `mise.toml` |
| D5 | Comparison: vectors, properties, recorded results, planted faults | D1, D3, D4 | Opus | `design/durations.rs`, `design/durations_recorded.rs`, `design/kit.rs`, `design/Cargo.toml` |
| D6 | Fuzz target, limits, benchmark rows | D3 | Sonnet | `fuzz/fuzz_targets/overlap.rs`, `fuzz/seeds/overlap/`, `fuzz/Cargo.toml`, `design/limits.toml`, `tests/limits.rs`, `design/performance.rs`, the Fuzzing and performance sections |
| D7 | Lean: the end of an occurrence and the search bound | The profile | Opus | `formal/Overlap.lean`, `design/proof_audit.rs`, its section of `docs/verification.md` |
| D8 | Host API: `length`, `overlapping`, `end_of`, batch `overlap`, the `spans` list | D3 | Sonnet | `host/src/`, `host/tests/`, `host/conformance.json`, `docs/host.md`, the host sections of `docs/testing.md` |
| D9 | Python and WebAssembly | D8 | Sonnet | `bindings/python/`, `bindings/wasm/`, `docs/wasm.md`, the limit in `mise.toml` |

**D2. Read DTEND and DURATION and give a plan a length.**
Problem: `Schedule::parse` refuses DTEND and DURATION, and no plan has a
length. Scope: the reading rules, fault order and compilation rules of
[the profile](../docs/rfc5545.md#reading-dtend-and-duration); `Length`;
`lasting` on the three plan types; the end of one occurrence from its start.
Out of scope: the overlap query, sets, the host. Acceptance: every row of
the profile's example tables is a test that fails before the change; a query
for starts gives the same answers and the benchmark rows for starts are not
slower; each new `Reason` has a number in the host tables.

**D3. Query the occurrences that overlap a window.**
Problem: a caller must add lengths and search before the window by hand.
Scope: `overlapping` and `resume_overlapping` on `Plan`, `CronPlan`,
`SpecPlan` and `RecurrenceSet` as [the contract](../docs/engine.md#occurrences-that-overlap-a-window)
defines them, with the `Lasting` trait. Acceptance: the window table and the
five examples of the contract are tests; pages joined equal one call; a
query stays within `work` for a length of the whole time axis; a planted
fault in the lower bound is caught by a test and restored.

**D4. Record what three implementations return for lengths.**
Scope: one program per reference that calls its own code, as stage B says;
inputs generated with fixed seeds from the profile's scope, instants from
2000 through 2025; one file of ordinary cases and one aimed at the
exclusions listed in [the table](#outside-implementations). Acceptance: two
runs give identical files; each task pins its toolchain and library; the
report lists every result that contradicts the profile, with the upstream
code responsible.

**D5. Compare the model, Occura and the recorded results.**
Scope: as [stage C](../docs/formats.md#stage-c-compare). Acceptance: every
recorded difference is a named deviation or a finding; a deliberate fault in
the evaluator fails a vector, a property and a recorded case.

**D6, D7, D8, D9** follow stage D and the host documents. D7 lists what it
does not prove. D9 states the module size before and after.

### Phase 2: overrides

| # | Package | Depends on | Model | Files |
|---|---|---|---|---|
| O1 | Profile: overrides and the series queries | D2 merged, for the terms | Opus | A section "Overrides" in `docs/rfc5545.md`, a section "A series and its overrides" in `docs/engine.md` |
| O2 | Independent model of a series | O1 confirmed | Opus | `design/series_reference.rs`, `design/Cargo.toml` |
| O3 | Hand-derived cases | O1 confirmed | Opus, not the author of O2 or O4 | `design/series_cases.rs` |
| O4 | `Series` with single overrides and cancellation | O1 confirmed, D3 | Opus | `src/recurrence/series.rs` (new), its lines in `mod.rs` and `set.rs`, `tests/series.rs` |
| O5 | RANGE=THISANDFUTURE in the series | O4 | Opus | `src/recurrence/series.rs`, `tests/series.rs` |
| O6 | Recorders extended to overrides, and ical.js added | O1 | Sonnet | `design/comparisons/ical/`, `design/results/ical-*.jsonl`, `mise.toml` |
| O7 | Comparison | O2, O3, O5, O6 | Opus | `design/series.rs`, `design/series_recorded.rs`, `design/kit.rs` |
| O8 | Fuzz target, limits, benchmarks, Lean | O5 | Opus for Lean, Sonnet for the rest, as two pull requests | `fuzz/fuzz_targets/series.rs`, `design/limits.toml`, `design/performance.rs`, `formal/Series.lean`, `design/proof_audit.rs` |

**O1. Write the profile for overrides.**
Problem: RFC 5545 defines the key of an override and not its effect.
Scope: every row of [the starting Choices](#choices-the-overrides-profile-starts-from),
marked RFC or Choice with the alternative and an example where the two
differ; the query on a series: items, order, the cursor, the search before
the window, work; a table of observed product behaviour. Out of scope: the
file syntax. Acceptance: a reader could write the model or the evaluator
without a question; a judge has decided each Choice in a comment like the
one on issue 55.

**O4. Add a series: a plan with replaced and cancelled instances.**
Scope: `Series`, its builder, `next`, `matches`, `between`, `overlapping`
and their resume forms. Acceptance: a series without overrides answers every
query as its plan does, at the same cost plus a constant; an override whose
original start is outside the window and whose new time is inside is
returned, and the reverse is not; work does not grow with the number of
overrides outside the window by more than a search for them.

**O5. Apply an override to this and all later instances.**
Scope: ranges as the profile defines them. Acceptance: the profile's
examples, including a later single override that is not shifted and a later
range that replaces an earlier one; the shift across the March and November
2024 changes in New York under both readings, with the chosen one asserted.

### Phase 3: the reader

| # | Package | Depends on | Model | Files |
|---|---|---|---|---|
| R1 | Profile of the format `ical`, its manifest entry and its input limits | O1 confirmed | Opus | `docs/icalendar.md`, `design/formats.toml`, the pending entries of `design/limits.toml` |
| R2 | Independent model: lines, components, events | R1 | Opus | `design/ical_reference.rs` |
| R3 | Evaluator, part 1: content lines, parameters, the component tree, limits. The `Zones` trait if issue 17 did not add it | R1 | Opus | `src/recurrence/ical/lines.rs`, `component.rs`, `mod.rs`, the feature in `Cargo.toml`, the tasks in `mise.toml` that list features |
| R4 | Evaluator, part 2: VEVENT, VTODO and VJOURNAL to a series, PERIOD RDATE, UTC values on a zoned start | R3, O5 | Opus | `src/recurrence/ical/event.rs`, the PERIOD lines of `length.rs` and `mod.rs`, `tests/ical.rs` |
| R5 | Corpus: reviewed files with their notices, and hand-written files for each rule | R1 | Sonnet for the selection, Opus for the expected values | `design/corpus/`, `design/corpus/NOTICE.md` |
| R6 | Comparison and recorded results | R2, R4, R5 | Opus | `design/ical.rs`, `design/ical_server.rs`, `design/Cargo.toml` |
| R7 | Fuzz targets `ical` and `ical_events`, and the linear-time tests | R4 | Sonnet | `fuzz/`, `tests/limits.rs`, the Fuzzing section |
| R8 | Adversarial audit: one reviewer for the reader, one for the engine code it reaches | R6 | Two audit-reviewer agents | Regression tests only |
| R9 | Host API: `open_calendar`, the `calendars` list | R4 | Sonnet | `host/`, `docs/host.md` |
| R10 | Python and the second WebAssembly module | R9 | Sonnet | `bindings/`, `docs/wasm.md`, `mise.toml` |
| R11 | Documents: architecture, testing, README, the conformance matrix | R6 | Sonnet | `docs/architecture.md`, `docs/testing.md`, `README.md`, `docs/conformance.md` |

**R1. Write the profile for reading calendar files.**
Scope: every production of RFC 5545 §3.1 to §3.6 and every property of
VEVENT, VTODO, VJOURNAL and VTIMEZONE as read, skipped or refused, and why;
which components form one series; the limits; the error for each fault and
its line; what `METHOD` means for a reader that does not act on it; the
observed product behaviour. Acceptance: `mise run formats` lists no
`profile` or `headings` line for `ical`.

**R3. Read content lines and components.**
Scope: unfolding on octets, the content-line grammar, parameter quoting and
RFC 6868, the component tree with an explicit stack, the limits.
Acceptance: the ABNF cases of the profile; a 16 MiB line, 100,000 nested
BEGIN lines and a file one byte over each limit are refused in time linear
in the input; no file under `src/recurrence/ical/` names a private item of
another module.

**R4. Turn the components of an event into a series.**
Scope: grouping by UID, the master and its overrides, lengths, the end of a
VTODO from DUE, the relaxation for UTC values, an error per event.
Acceptance: for each hand-written file, the series equals the one built
through the typed API; an unknown TZID is `MissingZone` for its event and
the other events of the file still compile.

### Phase 4: after the checkpoint

| # | Package | Depends on | Model | Files |
|---|---|---|---|---|
| B1 | Busy time: profile and model | D3 | Opus | A section of `docs/engine.md`, `design/busy_reference.rs` |
| B2 | Busy time: engine, batch call, Lean | B1 | Opus | `src/recurrence/busy.rs`, `host/src/batch/`, `formal/Busy.lean` |
| B3 | Busy time classes from TRANSP and STATUS in the reader, bindings | B2, R4 | Sonnet | `src/recurrence/ical/event.rs`, `host/`, `bindings/` |
| Z1 | VTIMEZONE: profile and model | R1 | Opus | A section of `docs/icalendar.md`, `design/vtimezone_reference.rs` |
| Z2 | VTIMEZONE to a zone table, with the vendored definitions | Z1, R3 | Opus | `src/recurrence/ical/vtimezone.rs`, `design/corpus/vtimezone/`, `design/vtimezone.rs` |
| S1 | RSCALE=GREGORIAN and SKIP: profile, model, evaluator, recorders | None | Opus, as three pull requests | `docs/rfc5545.md`, `design/enumeration.rs`, `src/recurrence/rule.rs`, `period.rs` |

Their issue texts are written at the checkpoint, from what the first three
phases taught.

### Waves and the merge queue

Files decide what can run together. Within a wave no two packages share a
file, except `design/Cargo.toml` and `mise.toml`, where each adds lines and
the later merge resolves them.

| Wave | Runs together | Merge order |
|---|---|---|
| 1, now | D1 (running), D4, D7, O1 | D1, D7, D4, O1 |
| 2, after issues 12 and 17 | D2, O2, O3, O6 | D2, then the rest in any order |
| 3 | D3, R1 | D3, R1 |
| 4 | D5, D6, D8, O4 | D5, D6, D8, O4 |
| 5 | D9, O5, R2, R3 | O5, R3, D9, R2 |
| 6 | O7, O8, R4, R5 | O7, O8, R5, R4 |
| 7 | R6, R7, R9 | R6, R7, R9 |
| 8 | R8, R10, R11 | R8, R10, R11 |

D3 and O4 are the only packages that add hooks to files of other formats,
and D2 and R4 the only ones that change the fragment parser. They are never
in one wave.

### The checkpoint

After wave 8 the lead writes a report on issue 40: what was built, what the
audits found, the sizes and times, which Choices were contested, and whether
anyone has used it. It proposes the order of phase 4 or says to stop. That
report is the reassessment issue 40 asked for.

## 5. Decisions, risks and what stops the work

### Decisions for the owner to review

| # | Decision | Reason | Rejected | To reverse |
|---|---|---|---|---|
| 1 | One crate. The reader is `src/recurrence/ical/` behind the feature `ical`, off by default | The gates, the proofs and the release stay as they are. No second crate to publish | A crate `occura-ical`. A reader in the host | Move the directory. The reader uses public API only, and a test keeps it so |
| 2 | Lengths, series and busy time are core | They do not depend on a file format, and JSCalendar would need them | Putting them behind `ical` | Add a feature around four files |
| 3 | No API opens a file | `no_std`, and callers hold the bytes | A `read_path` under `std` | Add it. Nothing depends on its absence |
| 4 | The reader skips what the RFC says to ignore and refuses the rest, per event | The RFC's "MUST ignore". A file with one bad event stays usable | Refuse the whole file. Guess, as most libraries do | A strict option is an addition |
| 5 | A cancelled instance does not occur | RFC 4791 §7.10, iTIP practice | An item with a status | Add the status to the item. `#[non_exhaustive]` types allow it |
| 6 | A key that is no instance is refused unless the caller opts in | Nothing defines it, and silence hides broken data | Add silently. Drop silently | Change the default of one option |
| 7 | VTIMEZONE is in scope, opt-in, and never overrides a known name by default | Events with other names cannot be read without it. The definition is input | Out, as issue 40 said. File always wins, as RFC 5545 §3.2.19 says by the letter | The default is one implementation of `Zones` |
| 8 | VTODO and VJOURNAL are read for their times | Nearly free once VEVENT is read | VEVENT only | Remove two rows of a table |
| 9 | Alarms, availability, scheduling messages, VFREEBUSY, jCal and non-Gregorian calendars are out | See [the scope table](#3-scope) | | Each can be added without changing what exists |
| 10 | JSCalendar waits for version 2.0 as an RFC | The current RFC is being obsoleted incompatibly | Implement RFC 8984 now | Open the format when the RFC is published |
| 11 | No general writer of `.ics` | It would lose every property that Occura does not hold | A writer that keeps unknown properties as text | A larger design: the reader would have to keep the tree |
| 12 | Two WebAssembly modules, and the limit of the first raised only by measured amounts | A page with a cron line does not pay for a calendar reader | One module with a higher limit | Remove a feature gate |
| 13 | A calendar in the host API is a batch | Rows with their own status already exist, with their tests and fuzz target | A new kind of handle | The calls are new and can be replaced before a release |
| 14 | New conformance cases go in new lists, `spans` and `calendars` | A binding must fail on an unknown call in the old lists | A second file. A new `version` | Merge the lists when every binding has the calls |
| 15 | Four named references, each for listed features only | Lineages and observed errors, see [the table](#outside-implementations) | The most popular libraries. More references of the same lineage | Edit the table and record again |
| 16 | Licensed corpora: Apache, BSD, MIT and CC0 files may be vendored with notices. LGPL and MPL files are fetched and never committed | The crate is Apache-2.0 | Vendor everything. Vendor nothing | Delete `design/corpus/` |
| 17 | No Verus and no Kani for this work. Lean for four small arithmetic facts | The Verus list is the owner's. Kani harnesses already do not fit in memory. The reader is parsing, where fuzzing finds more | Verus on the end computation | Ask the owner to extend the list |
| 18 | Issue 17 keeps `Occurrences` as the seam, marks the result types extensible first, and adds a resolver of zone names | See [above](#what-this-asks-of-issue-17) | A candidate-source trait | Package R3 adds the resolver if needed |
| 19 | The reassessment of issue 40 moves from after overrides to after the reader, and becomes a report | The owner asked for the reader | Stop after overrides | The lead stops opening packages |

Not decided here, because they are the owner's alone: publishing any crate
or package, the name and release of a second WebAssembly artifact, vendoring
the first third-party file, and any addition to the Verus list.

### Risks

| Risk | Sign | Response |
|---|---|---|
| The overrides profile hides a contradiction between Choices | The model author reports two readings, or the cursor cannot give pages that join | Fix the profile first. O2 and O4 wait |
| The engine work of issue 55 collides with issues 12 and 17 in `query.rs` | D2 or D3 cannot merge | They wait for those issues. New code is in new files to keep the conflict small |
| A model author sees the evaluator through a shared checkout or history | A model that repeats an evaluator's bug | Separate sessions and branches. The judge checks the imports. The case author is a third session |
| References share an error that the plan did not find | All four agree and the hand-derived value differs | The hand-derived value stands until the profile is shown wrong |
| The reader grows into a calendar application | Requests for SUMMARY, attendees, a writer | They are out of scope. The reader exposes the raw text of a property and no more |
| Vendored files hold personal data | Names, addresses or meeting titles in a corpus file | R5 reviews every file and rewrites those texts. Recorded results hold instants only |
| The base WebAssembly module outgrows its limit by small steps | Several raises in a row | Each raise states its bytes. At 240,000 the lead reports to the owner before the next |
| CI time grows with every target | The check job passes 30 minutes | New sweeps are ignored tests in the sweeps task. Recorders never run in CI |
| The Choices do not match what users expect from their calendar application | Reports of "wrong" instances that follow the profile | The observed-behaviour tables say where products differ. A Choice changes only through the profile, with its version |

### Rejected alternatives

* **Wrap an existing library.** None is right on the hard cases, none has a
  work budget, and the two best are a new dependency in another language or
  a second engine in the same crate.
* **Lower every event to fragment text.** It cannot express overrides, see
  structure C.
* **Represent an override as RDATE plus EXDATE.** That is how Outlook reads
  RDATE. It loses the key, so a later change to the master cannot find the
  instance, and it cannot express a range.
* **Let a set carry lengths and overrides.** A `RecurrenceSet` unions
  instants across zones. A series has one master, one zone and keys. Mixing
  them would give the set a second meaning.
* **Expand eagerly at read time.** It is what most libraries do and why they
  hang on a dense rule. A series stays a plan with a table and answers
  within a budget.
* **A compatibility mode for Outlook or Google.** [Rule 6](../docs/formats.md#rules).

### What would make us stop

* The overrides profile cannot be made consistent: no cursor gives pages
  that join for every series the profile admits. Then overrides stop at
  single instances without ranges, and the owner hears why.
* Two audits in a row find a fault in engine code that the calendar work
  reached and that the existing checks missed. Then the next package waits
  for the cause.
* The reader cannot hold its linear-time promise without recursion or an
  unbounded buffer.
* A reference used for recorded results turns out to share code with another
  after results were pinned. Then those results are recorded again without
  it before anything else merges.
* The checkpoint finds that nobody uses lengths or overrides. Then phase 4
  does not start, as issue 40 said.
