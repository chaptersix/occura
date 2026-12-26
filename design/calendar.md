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
The reader of calendar files is a new format, `ical`. It ends with every
artifact in the manifest; while it is built, each missing artifact has a
waiver that names the package to remove it (decision 20).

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
3. **Most libraries hang or lose data silently on hostile input.**
   `FREQ=SECONDLY;COUNT=1000000000` with a far window ran past 20 seconds in
   23 libraries. Four returned nothing without an error. A few refused with
   an error, and two answered. One aborted on 100,000 nested components. A
   reader of untrusted files needs limits and budgets as part of its
   meaning, as the engine already has.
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
  writes them from the profile and a calendar, and commits them before
  opening any file under `design/results/`. The package of the cases merges
  before the package of the recorded results where both are new.
* **A vendored file keeps its licence notice and its source commit**, in
  `design/corpus/NOTICE.md`. A file whose licence does not allow vendoring is
  fetched by a pinned task and never committed.
* **Robustness is a tested property.** Each entry point that takes untrusted
  text, the host's included, has a fuzz target and an entry in
  `design/limits.toml` for every limit. The reader counts the bytes it
  examines, and a test bounds that count by a constant times the input for
  the inputs that broke other libraries. Wall-clock time is not asserted.

### Who may not see what

| Role | Reads | Must not read |
|---|---|---|
| Profile author | The RFCs and errata, the research record, the engine documents | Nothing is closed |
| Model author | The profile, chrono and jiff, and the existing models in `design/` that do not use Occura: the `*_reference.rs` files, `enumeration.rs` and `projection.rs`. A model of a series takes its master's starts from those | The evaluator's source and tests, git history that contains them, recorded results, hand-derived cases |
| Evaluator author | The profile, the architecture, the shared layers in `src/` | The model, the recorded results |
| Case author | The profile and a calendar | The model, the evaluator and any recorded result, until the cases are committed |
| Recorder | The profile's scope, the reference's own source | Occura's evaluator and the model |
| Comparison author | Everything. Edits neither the model nor the evaluator | |
| Judge (never the author) | Everything, at the exact commit | |

Model and evaluator are written by different sessions. The model file does
not import `occura` or `design/kit.rs`. The format gate already checks
that, and a judge checks the session's branch.

The model of lengths was started before this plan, with a file of cases
beside it that its own author wrote. Those cases test the model. The
vectors of record are the profile's tables, which a judge recomputed, and
those of package D5.

### Feature by feature

Sections are those of RFC 5545 unless another document is named. *Model* is
the independent model. *Cases* are hand-derived. *Refs* are the outside
implementations whose recorded results count, by the
[table below](#outside-implementations).

| Feature | Authority | Model | Cases and properties | Fuzzing and limits | Proof | Refs |
|---|---|---|---|---|---|---|
| Lengths: DTEND, DURATION, attached lengths | §3.3.6, §3.6.1, §3.8.2.2, §3.8.2.5, §3.8.5.3. [The profile](../docs/rfc5545.md#event-ends-and-durations) is confirmed | `design/duration_reference.rs`, on its branch | The profile's example tables. For generated plans, the end from the evaluator equals the end from the model, for all 25 policy pairs around real offset changes | The `model` fuzz target gains lengths. The limit of 315,537,897,599 seconds | Lean: in UTC the end is s + 86,400 d + t, and in a zone it differs from that by at most the zone's offset range V | ical4j, libical 4, ical-rs |
| Overlap query | [The engine contract](../docs/engine.md#occurrences-that-overlap-a-window). RFC 4791 §9.9 for the zero-length rows | The same file: filter a wide list of starts with their ends | The window table of the contract. Overlap equals the filter. Pages joined by `resume` equal one call. A larger budget never changes an answer. A planted fault in the lower bound is caught | A new `spans` fuzz target. Page and work limits | Lean: an occurrence in progress at a starts at a − N − V + 1 or later, so the search loses nothing | ical4j and ical-rs for the window test only |
| Overrides: one instance replaced or cancelled | §3.8.4.4 for the key. RFC 4791 §4.1, §9.6.5 and RFC 5546 §2.1.5 for the meaning. Mostly Choices | `design/series_reference.rs`: enumerate the master, then apply a map from original start to instance | Each Choice with its alternative. The series equals the master where no override applies. An override outside the window that moves an instance into it is returned. Pages equal one call | A structured `series` fuzz target against the model. Limit on the number of overrides | Postponed by the owner (package O9). Planned: the instances of a series are the master's, minus the replaced keys, plus the overrides, each once, and the search before the window loses none of them | ical4j, ical-rs and ical.js, for the uncontested rule that an override replaces its instance. They split on every contested Choice, so there the hand-derived cases stand alone |
| Overrides: RANGE=THISANDFUTURE | §3.2.13, §3.8.4.4. Exact or nominal shift is not stated: Choice | The same model: a piecewise shift by original start | A later single override is not shifted. A later range replaces the earlier one from its key. Shift across an offset change, both readings shown | The same target | Postponed with package O9. Planned: the ranges split the original starts into segments, and each start is in exactly one | ical-rs and ical.js, on the three cases tried: five daily instances in June, without an offset change, a second range, or RDATE and EXDATE inside the range. Near an offset change ical.js is excluded, so ical-rs is the only reference there. Nothing on the JVM, in Go, C, PHP or .NET implements it |
| Content lines, parameters, components | §3.1, §3.2, §3.4 to §3.6, RFC 6868, verified errata 2527 and 5505 (held) | `design/ical_reference.rs`: a second reader, slow and by the grammar | The ABNF row by row. Unfold on octets before decoding. Round trip: reading what the model writes gives the same tree | An `ical` byte target: no panic, the limits hold, the count of bytes examined is linear in the input. Seeds from the vendored malformed files | Lean: unfolding undoes any folding, and a content line splits in one way into name, parameters and value. Kani is not planned: [three of its harnesses already exceed memory](https://github.com/chaptersix/occura/issues/76) | ical4j and ical.js, for the class of the answer only: read or refused |
| VEVENT, VTODO and VJOURNAL to a series | §3.6.1 to §3.6.3, §3.8.2, §3.8.5, RFC 4791 §9.9 for effective times, RFC 10051 §11.1 | The same file: from a component tree to master, overrides and lengths | One file per rule of the profile, hand-written. The series from the reader equals the series built by hand through the typed API | An `ical_events` structured target: generate a tree, write it, read it, compare with the model | None beyond the two above. The reader adds no arithmetic | ical4j, ical-rs |
| VTIMEZONE to a zone table | §3.6.5, §3.8.3, verified erratum 3740 | `design/vtimezone_reference.rs`: onsets as a plain list | Offsets before the first onset, at an onset, after the last. For the vendored IANA-derived files, the table equals jiff's offsets in the years both cover, and every difference is classified | The `ical` targets. Limits on observances and onsets | The existing [ZoneTable](../formal/ZoneTable.lean) proofs apply to the table once built | ical4j, libical 4, ical.js. Their recorded cases carry the definition in the file |
| Busy time over many plans | RFC 4791 §7.10 for which events count and for merging. The merge itself is set arithmetic | `design/busy_reference.rs`: mark every second of small windows | The §7.10.1 example after verified errata 4162 and 4163. Merged periods are disjoint, ordered and cover exactly the union. The batch form equals the single call row by row | The `batch` target gains the call | Lean: the merge returns disjoint ordered periods with the same union | None that can be run: ical4j's free/busy is wrong with overrides and sabre/vobject emits empty periods at the window's edges. CalendarServer's tests serve as inputs |
| PERIOD-valued RDATE | §3.3.9, §3.8.5.2, §5 item 2 (a lower-case "should") | The durations model, extended | The period's length wins over the plan's for that start. EXDATE matches its start | The `model` target | None | ical4j, ical-rs |
| RSCALE=GREGORIAN with SKIP | RFC 7529 §4. Its expansion procedure is not normative | An extension of `design/enumeration.rs` | The Gregorian example of §4.3.4, the only one the RFC has. Negative BYMONTHDAY under SKIP is not stated: Choice | The `parse` and `model` targets | None planned | libical 4, lib-recur, rrule-temporal |

### Outside implementations

Each was installed and run. The versions are those tried. *Counts for* lists
the only features for which its recorded results are evidence. *Excluded*
lists inputs where it was seen to depart from the RFC, which the recorder
leaves out or the comparison classifies as a named deviation.

| Reference | Lineage | Zone data | Counts for | Excluded, as observed |
|---|---|---|---|---|
| ical4j 4.5.2 (JVM, BSD-3-Clause) | Own | Bundled, 2026e. The file's VTIMEZONE wins | Lengths, single overrides, PERIOD RDATE, VTIMEZONE | DTSTART in a gap (03:30 sticks on the next day). A DURATION with days and a time part, which it counts as elapsed time. Negative lengths, which it accepts. Every RSCALE and SKIP. Its VFREEBUSY with overrides. THISANDFUTURE, which it reads as one instance |
| ical-rs 0.7.3 (Rust, MIT or Apache-2.0) | Own | jiff's bundled data, 2026f | Lengths, single overrides, THISANDFUTURE, PERIOD RDATE | Generated starts in a gap, which it skips. A DTSTART in a gap, which it keeps without spending COUNT. A VTIMEZONE that does not recur without end, which it fills from IANA. BYWEEKNO without BYDAY. Negative durations, which it swaps. Its zone transitions come from jiff, which Occura also uses, so agreement on them is not independent |
| ical.js 2.2.1 (JavaScript, MPL-2.0) | Own | None. VTIMEZONE only | THISANDFUTURE, single overrides, VTIMEZONE | Every length from DTEND across an offset change. Gaps and overlaps. PERIOD RDATE, which throws. RDATE without RRULE. BYWEEKNO without BYDAY |
| libical 4.0.9 (C, LGPL-2.1 or MPL-2.0) | Own | The file's VTIMEZONE, else a directory that the task sets | Lengths, RSCALE and SKIP, VTIMEZONE | Overrides, which it does not apply. TZID on RDATE, which it ignores. Exact hours into an overlap, which lose an hour. `YEARLY;BYMONTHDAY` without BYMONTH, where it takes the month from DTSTART. Negative lengths, which it accepts |
| lib-recur 0.17.1 (JVM, Apache-2.0) | Own | The JDK's | Gregorian SKIP | SKIP with BYMONTHDAY and BYDAY together, which crashes. The second 01:30 in an overlap |
| rrule-temporal 2.3.2 (JavaScript, MIT) | Own | Node's ICU | Rules, [as today](../docs/testing.md#zoned-javascript-comparison). RSCALE and SKIP | Starts in a gap, which it skips |
| python-dateutil 2.9.0 | One lineage with rrule.js and the Rust `rrule` crate | | Rules only, [as today](../docs/testing.md#local-commands) | Unchanged |

A later run of ical4j, ical-rs and libical for package D4 corrected their
three rows against the trial: the entries on `YEARLY;BYMONTHDAY`, on a
DURATION with a time part, on negative lengths, on exact hours into an
overlap and on a DTSTART in a gap. D4 records the evidence in
`design/comparisons/ends/` when it merges. A dense rule with a count of
10⁹ and a far window takes ical-rs and libical from most of a minute to
several, and exhausts the memory of ical4j, so it is in no recorded
comparison.

Rejected as references, with the observation: recurring-ical-events, `ical`
and icalevents (dateutil below, and DTEND read as wall-clock time). khal
(dateutil below, and `P1D` read as 24 hours).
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

The inputs, programs and raw results of the trial that chose these
references are in [design/comparisons/ical/trial](comparisons/ical/trial/README.md),
so that a judge can repeat a case. The recorders replace them.

A reference's zone data can differ from Occura's 2026f. Recorded cases
therefore use IANA names and instants from 2000 through 2025 in zones
without a change of rules since 2025a. Cases that carry their own VTIMEZONE
begin with the VTIMEZONE packages.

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
JSCalendar that runs without a live server. A task of package R13,
outside `verify`, fetches the corpora that are not committed.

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
use occura::recurrence::{ical, IanaZones, Limits, Schedule, Series};

// Lengths and overlap need no file. Feature `recurrence`.
let plan = Schedule::parse(
    "DTSTART;TZID=America/New_York:20240308T220000\n\
     DTEND;TZID=America/New_York:20240309T080000\n\
     RRULE:FREQ=DAILY",
)?
.compile_in(new_york, PRE_TRANSITION)?;
let page = plan.overlapping(a..b, Limits::default())?; // start and end of each

// Overrides, each as the text of its component. The key is the original start.
let series = Series::builder(plan)
    .with_override("RECURRENCE-ID:20240310T030000Z\nDTSTART:20240310T040000Z\nDURATION:PT10H")
    .with_override("RECURRENCE-ID:20240313T020000Z\nSTATUS:CANCELLED")
    .build()?;
let page = series.overlapping(a..b, Limits::default())?; // key, start, end

// A file. Feature `ical`. The octets come from the caller.
let stream = ical::Stream::read(bytes)?;
for event in stream.events() {
    match event.compile(&IanaZones, None, PRE_TRANSITION) {
        Ok(series) => show(event.uid(), series.overlapping(a..b, Limits::default())?),
        Err(error) => report(event.uid(), event.line(), error),
    }
}
```

A series takes its overrides as text, because the profile orders the faults of text and
checks the overrides that it drops too. Methods with typed values can be added beside
`with_override`.

**B. A second crate, `occura-ical`, in this repository.**

```rust
use occura::recurrence::{IanaZones, Limits, Series};
use occura_ical::Stream;

let stream = Stream::read(bytes)?;
let series: Series = stream.events().next().unwrap().compile(&IanaZones, None, PRE_TRANSITION)?;
```

The calling code is almost the same. B has one real advantage: the compiler
enforces that the reader uses only the public API, which proves that API
sufficient for an editor or another reader. The repository already holds
crates that are not published, `occura-host` and the bindings, so a second
crate is not new as such. What B costs:

* The format gate, the limits gate, the proof audit and the tasks of
  `mise.toml` all expect a format at `src/recurrence/<format>`. Each would
  need a second root.
* A user who wants the reader needs a second published crate, versioned in
  step with the first. Publishing is the owner's alone, and the request
  says not to plan around releases.

An earlier draft also held that B would force the value readers for
DATE-TIME, DURATION and RECUR into the public API. That argument is void:
under either structure the reader goes through `Schedule::parse`, `Length`
and `Series`, and the fragment parser reads those values.

**C. No reader in Rust: the host turns a component into fragment text.**

```rust
let fragments = occura_host::split_calendar(text)?; // one fragment per VEVENT
let handle = occura_host::open(Format::RruleFragment, &fragments[0].text, None, zone, None, None)?;
```

This is the least code, and [the fragment profile](../docs/rfc5545.md#what-does-the-fragment-parser-accept)
already lists the steps as the caller's work. It fails on overrides: a
fragment is one component, and a series is several components that share a
UID. It would also put parsing of untrusted input in the crate that
"contains no recurrence logic", and give Rust callers nothing.

**Decision: A, with B's advantage kept by a test.** A test target in
`design/` compiles the files of `src/recurrence/ical/` a second time as a
crate of their own that depends on `occura`, the way `design/zone_data.rs`
compiles `zone.rs`. It fails to build as soon as the reader names a private
item. Moving the directory to a crate later is then a mechanical change.

### The core additions

Names are decided here so that parallel packages agree. A package may change
a name with a reason in its pull request. `Overlap` is already the name of
a daylight-saving policy, so the query's files and targets are called
`spans`.

| Item | Shape | Notes |
|---|---|---|
| `Length` | Exact seconds, or nominal days and seconds. `#[non_exhaustive]`, built by `Length::exact`, `Length::nominal` and by parsing a DURATION value | [The profile](../docs/rfc5545.md#the-length-of-a-plan) |
| `Plan::lasting(Length)`, and the same on `CronPlan` and `SpecPlan` | Returns the plan with a length. `Invalid` if it has one | "A caller may attach a length to a compiled plan of any format" |
| `end_of(start, work)` on the three plan types | The end of the occurrence that starts at `start` | Not on a series, where two occurrences can share a start. There the item carries the end |
| `Spans` | The page of an overlap query. An item is (key, start, end). `more` is the cursor: the pair (start, key) of the last item | `#[non_exhaustive]`, read through accessors. For a plan and a set the key equals the start |
| `overlapping(window, limits)` and `resume_overlapping(window, last, limits)` | On every plan type, `RecurrenceSet` and `Series` | [The contract](../docs/engine.md#occurrences-that-overlap-a-window) |
| `Occurrences::spans`, a provided method | The spans that overlap a window after a cursor. The default treats every occurrence as of length zero | Each member searches before the window by its own bound. A provided method breaks no implementor |
| `Series` | A plan compiled from a fragment, with or without a length, and its single overrides and ranges. The master may be absent. Not a cron plan, a Temporal plan or a set. Implements `Occurrences` | See below |
| `busy(window, limits)` | Merged periods of one or many plans | Phase 4 |
| `Zones`, a trait | From a name to a `Zone` | The reader and the host need it. The host already passes a loader function |

**How a series meets the confirmed contract.** The contract of issue 55
gives one occurrence per start, and a cursor that is a start. A series can
hold two occurrences at one start, when an override moves an instance onto
another. Three rules settle it, and package O1 confirms them before the
shapes of D3 and D8 are frozen:

* Queried directly, a series returns both, ordered by (start, key). Its
  cursor is that pair. `Spans` and the host calls carry the pair from the
  start, so nothing changes shape when series arrive.
* Through `Occurrences`, and so as a member of a set, a series has one
  occurrence per start with the latest end. That is the rule the contract
  already has for a set.
* Work: a series spends what its master spends, plus what
  [the profile](../docs/engine.md#a-series-and-its-overrides) charges for
  overrides and ranges. Single overrides are indexed by key and by new
  start, so a query examines those in reach of the window. Every query that
  searches anything examines every range.

A series has no `end_of`. `Series::unmatched(work)` lists the keys that are
no instance of the master, within a budget. Building a series never
enumerates the master.

New code goes into new files: `length.rs`, `spans.rs`, `series.rs`,
`busy.rs`. They are listed under `[shared]` in `design/formats.toml`, and
their models and proofs under `[rrule]`, whose profile documents define
them. The model of lengths does that on its branch.

### What this asks of issue 17

Issue 17 is open and changes the same types. Three points, in order of
weight:

1. **Keep `Occurrences` and one plan per format as the seam, and drop its
   option 3**, the private candidate-source trait. Lengths, overrides and
   sets compose above compiled plans and never need the RRULE grid.
2. **Mark `Limits`, `Page`, `Next`, `Policy`, `Gap`, `Overlap` and
   `Transition` as extensible**, with constructors where fields are public.
   Package D2 marks its own new types so whether or not that has happened.
3. **Give its zone provider (option 4) a resolver from a name to a zone.**
   That is the `Zones` trait above. If issue 17 does not take it, package
   R3 adds it.

Issues 12 and 17 are in the head's queue and not in this plan's. D2 starts
on main. If they merge first, D2 takes the rebase.

**What issue 17 decided.** `Occurrences` and one plan per format stay as
the seam. `Limits`, `Page`, `Next`, `Policy`, `Gap` and `Overlap` stay
closed, because the models match their enums exhaustively; the new types `Length`, `Spans`
and `Series` are extensible from the start. `Plan` is a forwarder with one
name per query. The resolver was left to its first user:

```rust
pub trait Zones {
    fn zone(&self, name: &str) -> Result<Zone, Error>;
}
```

with an implementation for closures and for `IanaZones`. An unknown name is
`Error::MissingZone`. Package R3 adds it.

### Reading files

No crate here opens a file, a socket or a URL. `ical::Stream::read` takes
the octets, `&[u8]`, because lines are unfolded on octets and a fold may
split a UTF-8 sequence (RFC 5545 §3.1). Each unfolded line is then checked
as UTF-8, the charset of §6. A host language whose strings are not octets
passes the UTF-8 encoding of its text. The host and the bindings take text
in that way, so a file with a fold inside a UTF-8 sequence cannot be given
to them, and their documents say so. Reasons for no file API: the core is `no_std`, a path API adds an error class
per platform, and a caller that reads from a database or a network already
holds the bytes.

A stream may hold several VCALENDAR objects. Each is read, and a TZID is
resolved within its own object.

A reader of untrusted text needs limits that are part of its contract. The
profile fixes them. The starting values:

| Limit | Start from |
|---|---|
| Text of one stream | 16 MiB |
| Nesting depth | 8 |
| Rows of one stream | 65,536 |
| Properties in one component | 4,096 |
| Parameters of one property | 64 |
| Overrides of one series | 65,536 |
| Observances in one VTIMEZONE | 1,024 |
| Onsets of one VTIMEZONE, after its rules and RDATE lines are expanded | 65,536, the limit of `Zone` |
| The fragment of one component | 65,536 bytes, the fragment parser's present limit |

There is no limit on one line: the text limit bounds it, and the fragment
limit bounds what reaches the rule parser, and with it the dates in the
RDATE and EXDATE lines of one series, which have no limit of their own. The
reader keeps an explicit stack and does not recurse. A stream over a limit
of the stream is `InputLimit` and never a partial result. A limit on one
component or one series fails its row and leaves the other rows, as
[the profile](../docs/icalendar.md) decides. A fault in a property of the
calendar object itself fails the stream.

**Strict where meaning is at stake, tolerant where the RFC says to ignore.**
An unknown parameter or component is skipped, because §3.2 and §3.6 say
"MUST ignore". An unknown property is skipped too. For that the RFC says
only that applications "can ignore" it (§3.8.8), so it is a Choice. A
structural fault, such as END without BEGIN, fails the whole stream. A fault
inside one event fails that event with its line number and leaves the others
usable. Nothing is guessed: an unknown TZID is `MissingZone` for that event
and never UTC.

### Feature flags

| Crate | Feature | Default | Adds |
|---|---|---|---|
| `occura` | `recurrence` | on | Lengths, spans, `Series`, busy |
| `occura` | `ical` | off | The reader. Needs `recurrence`, adds no dependency |
| `occura-host` | `ical` | on | Calendar calls. The crate is not published |
| `occura-wasm` | `calendar` | off | The calendar exports |

The WebAssembly crate then depends on the host with
`default-features = false`, and its `calendar` feature turns the host's
`ical` on.

### Host API

[The host API](../docs/host.md) grows by one argument and two groups of
calls. No existing call changes its meaning.

```
open(format, text, start, zone, policy, length)        length: a DURATION value or none
overlapping(start, end, max_items, effort)             → items (key, start, end), cursor
resume_overlapping(start, end, last_start, last_key, max_items, effort)
end_of(start, effort)

open_calendar(text, zone, policy, zones)               → a batch: one row per series
type(row), uid(row), method(row), line(row)            which component a row is
```

* `length` is text in the `dur-value` grammar, which every binding can pass.
  It attaches a length as `lasting` does. A fragment with DTEND or DURATION
  takes none. The Rust signature of `open` changes, so the package that adds
  the argument also changes the call sites in both bindings.
* The cursor of an overlap call is the pair (start, key). For a plan and a
  set the two are equal, and a pair that differs is `Invalid`.
* A calendar is a [batch](../docs/host.md#batches) whose rows come from one
  stream, one per object, component type and UID, in the order of first
  appearance. A component without a UID has a row of its own, so `uid(row)`
  can be absent and two rows of different objects can share one. A row that does not
  compile keeps its status, as a batch row does today. The existing batch
  calls work on it, and `get(row)` gives a handle. `end_of` on the handle of
  a series is `Unsupported`.
* Batches gain `spans`, the batch form of `overlapping` with
  (row, key, start, end) entries.
* `open_calendar` differs from `open` in two ways, and the document says so.
  `zone` is the projection zone for floating and DATE events only, and a
  TZID is resolved by name. One `policy` applies to every row.
* `zones` selects where a TZID is resolved: the bundled data only, which is
  the default; the stream's VTIMEZONE for names that the bundled data does
  not know; or the stream's VTIMEZONE always. Until the VTIMEZONE packages
  merge, only the first value exists.
* One stream gives one batch. Calls across the series of many streams wait
  for the busy-time profile of phase 4.
* A series can be built in the host only by `open_calendar`. Typed override
  calls are not planned.
* New status codes: none. New reason codes are appended with the next free
  numbers, as [the rule](../docs/testing.md#host-api) says, by the package
  that adds the reason.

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
`occura.open`, and `occura.open_calendar(text, zone=None, policy=None,
zones="bundled")` returning the present batch type with `uid` and `line`
columns. Results take the form of the arguments, as today.

### WebAssembly

The module was 215,193 bytes after gzip when this plan was written, against
a limit of 220,000. Roughly 130,000 of them were code and 84,000 zone data.
It was 218,068 before the overlap query, 220,787 after it and 221,538 after
the host calls for lengths.

* **Lengths, spans and series go into the present module.** They are core
  and small. Each package that changes the module states its size before
  and after, raw and after gzip, what the growth is for, and the running
  total. It sets the default of `OCCURA_GZIP_LIMIT` in
  [mise.toml](../mise.toml) to the measured size plus less than 1,000
  bytes. Growth that is not new behaviour is removed, not paid for. Of two
  such packages, the one that merges second measures again.
* **The reader goes into a second module**, `occura_calendar.wasm`, built
  from the same crate with the feature `calendar`. It holds everything the
  first does and has its own limit, set from its first build. A page that
  needs rules only keeps loading the small module.

The alternative is one module with a higher limit. It is simpler to build
and test. It makes every user of a cron line download a reader of calendar
files. The feature gate keeps that reversible in one line.

### Documents and gates

* `docs/icalendar.md` is the profile of the format `ical`, with the six
  required headings. Package R1 adds `[ical]` to `design/formats.toml` with
  the profile and its headings. Every other key starts as
  `{ missing = "package R… adds …" }`, which the gate accepts: this was
  tried against the gate as it is. Each later package replaces its own
  waiver. `mise run formats` stays green on main throughout, and the
  [checkpoint](#the-checkpoint) requires that no waiver names a package.
* `design/limits.toml` has no such waiver: a `pending` entry fails. A
  package that adds a public method to a scanned type, or a documented
  limit, adds the entry and its tests in the same pull request.
* Overrides and busy time are core semantics. Their profile is a section of
  `docs/rfc5545.md` for the meaning and of `docs/engine.md` for the queries,
  as for lengths.
* A package that makes a sentence untrue changes it: the two "Specified, not
  implemented" notes, the unsupported list of `docs/conformance.md` and
  `CHANGELOG.md`. The issue texts name them.
* `design/formats.toml`, `design/limits.toml`, `tests/limits.rs`,
  `mise.toml`, `design/Cargo.toml`, `fuzz/Cargo.toml`,
  `.github/workflows/fuzz-scheduled.yml`, `.github/workflows/ci.yml`, which
  a gate compares with `mise.toml`, and `CHANGELOG.md` are lists. A
  package adds its own lines to them, and the later merge resolves the
  conflict. `docs/testing.md`, `docs/verification.md` and
  `docs/performance.md` get one section per package.

## 3. Scope

Issue 40 recommended against some of these. The owner's request is broader
than that issue. Each item was looked at again on the evidence above, and
the earlier reasons were kept where they still hold.

| Item | Decision | Reason |
|---|---|---|
| Lengths and the overlap query, issue 55 | **In, first** | Decided by the owner, profile confirmed, model written |
| Overrides: RECURRENCE-ID, one instance replaced | **In, second** | Every reader of real calendars needs it, and a key by original start is what the durations profile already prepared. Mostly Choices, so the profile is the hard part |
| Overrides: STATUS:CANCELLED | **In.** A cancelled instance does not occur | RFC 5545 gives CANCELLED no meaning for the set. RFC 4791 §7.10 makes it free time, and iTIP cancels an instance this way. The alternative is to list it with a status, which makes every caller filter. Libraries split: most list it, four of those tried remove it |
| STATUS:CANCELLED on a master | **The series has no occurrences** | The same rule, applied to the whole |
| Overrides: RANGE=THISANDFUTURE | **In, as its own package after single overrides** | Real files contain it. The text is five sentences. The outside evidence is thin: two libraries on three simple cases, and one of them is excluded near offset changes. So the hand-derived cases and the model carry it, and it is the first candidate to cut. RANGE=THISANDPRIOR is `Unsupported`: §3.2.13 says it "MUST NOT be generated" |
| An override in another time basis than its master | **`Unsupported`, except UTC on a zoned master**: the key, and DTSTART and DTEND, which are both in UTC or both in the zone | Programs that write the key in UTC write the start in UTC too, and one faulty override fails its series. A floating override of a zoned master has no defined instant |
| Reading VEVENT from a `.ics` file | **In, third** | This is the request. Issue 40 listed it as possible later |
| Several VCALENDAR objects in one stream | **In** | §3.4 allows it. TZIDs are scoped to their object |
| vCalendar 1.0 | **Refused as `Unsupported`**, by its VERSION | Another format with other rules |
| X-WR-TIMEZONE and other X- properties | **Ignored** | Not in any RFC. Guessing a zone from one is what [rule 6](../docs/formats.md#rules) forbids. The profile's table of product behaviour records who writes it |
| VTODO and VJOURNAL | **In, in the reader, for their times only** | They share DTSTART, DUE or DURATION, RRULE and overrides with VEVENT, so the cost is a table of which property gives the end. A VTODO without DTSTART and without RRULE, RDATE, EXDATE and EXRULE has no occurrences. Status, completion and RFC 10051's task states are not represented: its text does not mention recurrence, as issue 40 noted |
| VTIMEZONE | **In, opt-in, with the reader.** A name that the bundled data knows still resolves to the bundled data | Issue 40's reason was that per-file rules conflict with one pinned snapshot. That holds when the file silently overrides the snapshot, so it does not. But an event whose TZID is not an IANA name cannot be evaluated at all without its VTIMEZONE, and those are common: Outlook writes its own names. The definition is part of the input, so the answer is still a function of the input alone |
| Writing `.ics` | **Out, except the time properties.** `Schedule::source` and the builders already write those | Occura does not hold SUMMARY, ATTENDEE or any other property. A writer would lose them silently, or the crate would have to keep and escape everything. Writing the time properties back is needed for round-trip tests and stays |
| Alarms | **Out.** VALARM is parsed and skipped | The RFC does not say that a relative trigger fires for each instance, whether `P1D` before is nominal, or what an override inherits. A DATE event triggers in "the user's configured time zone", which a library does not have. A caller can add an offset to a start or an end |
| Busy time from events | **In, fourth, after the checkpoint** | It is what "operations on a million calendars" needs, and the merge is exact set arithmetic. Its profile must still decide what the core does not carry today: the classes from TRANSP and STATUS, and a call across many streams. No library can serve as a reference |
| VFREEBUSY components | **Out for now** | A reply holds explicit periods and no rule. Reading them is small and can follow a request |
| RFC 7953 availability | **Out** | Its examples contain date errors without errata, and two sections give different results for partial overlaps |
| Scheduling messages, RFC 5546 | **Out.** The reader exposes METHOD and does not act on it | Applying a message to a stored object needs the store, SEQUENCE and DTSTAMP ordering and a reply. That is a calendar client. The pure part is small and can be added on a request |
| CalDAV | **Out as a server and as XML.** Its tables are used as an authority | The §9.9 conditions and §7.10 are functions of calendar data and are what `overlapping` and `busy` compute. Collections, access control and reports are a server |
| JSCalendar | **Out until version 2.0 is an RFC** | RFC 8984 is about to be obsoleted by a draft that replaces the rule list with one rule and drops excluded rules. RFC 8984 also has a known fault in yearly ordinal BYDAY. The core types are chosen so that it fits later: its duration rule "match[es] the iCalendar DURATION value type", and its overrides are keyed by the original start |
| RSCALE=GREGORIAN with SKIP | **In, last, independent of the rest** | It is the only published change to RRULE itself, three references of separate lineage handle it, and JSCalendar needs the same rule |
| Non-Gregorian calendars | **Out** | Issue 40's reason holds: they need data the core does not have. The Chinese, Dangi and Islamic calendars need tables or astronomy and are not reproducible between libraries. ical4j returns wrong dates for them without an error |
| PERIOD-valued RDATE | **In, before the reader, with its own profile and model** | The durations profile already kept room for it |
| A second RRULE, EXRULE | **Stay `Unsupported`** | §3.8.5.3 calls a second rule undefined, and EXRULE was removed from RFC 5545. `RecurrenceSet` could express both later |
| EXDATE as DATE on a timed event | **Stays `Unsupported`** | Reported erratum 6316 asks what it means and has no answer. Tested libraries split evenly |
| A UTC EXDATE, RDATE or RECURRENCE-ID with a zoned DTSTART | **In, before the reader.** EXDATE and RDATE in `Schedule::parse` itself, RECURRENCE-ID in the key of a series. Matched by instant | The RFC allows it, and it is common in real files. This relaxes "all dates share a time basis" for that one pair of bases |
| DTEND in another zone than DTSTART | **Stays `Unsupported`** | The durations profile refuses it, and the reader does not widen the profile. A flight written this way fails as one event, with its line. Lifting it is a change to that profile |
| Windows zone names | **Out.** A caller's `Zones` can map them | The mapping is CLDR data, which the core does not carry |
| jCal and xCal | **Out** | The same model in another syntax. No request |
| A calendar server, network access | **Out** | No reason was found |

Issue 40 said to stop and reassess after overrides. The owner has now asked
for the reader, so the order through the reader is fixed. The reassessment
stays, [as a report](#the-checkpoint) after the reader and before the fourth
phase.

### Choices the overrides profile starts from

Package O1 confirmed or changed these, and a judge decided each. The
authority is now [the profile](../docs/rfc5545.md#overrides). The table
keeps the starting point, and says where the profile changed it.

| Question | Start from | Basis | Alternative |
|---|---|---|---|
| What an override does | It replaces the instance whose original start equals its RECURRENCE-ID | RFC 4791 §4.1, §9.9. RFC 5545 §3.8.5.3 says only that an instance "may be modified in an exception component" | None in practice |
| How the key is matched | By instant for UTC and zoned values, by date for DATE, by local reading for floating. Changed: by instant in every basis | Choice. RFC 5545 §3.8.4.4 fixes the value type only | By written text, which fails for a UTC key on a zoned start |
| An override with DTSTART and without DTEND or DURATION | It has the length of §3.6.1: zero, or one day for DATE | Choice, from RFC 5545 §3.6.1 read per component | It inherits the master's length. Not stated anywhere |
| An override without DTSTART | It keeps the computed start and end. Confirmed: it starts at its key, with its own length or else the master's. Changed under a range: it returns to the original time and takes the master's length, not the range's | Choice. RFC 5546 §4.4.3 uses the form | `Invalid` |
| A key that is no instance of the master | The override stands as an occurrence at its own time, with that key | Choice. It agrees with RFC 4791 §4.1, which stores overrides without their master. No RFC speaks of an unmatched key | `Invalid`, which needs an unbounded check when the series is built. Drop it silently, as ical.js does |
| How a caller learns of such a key | `Series::unmatched(work)` lists them within a budget | Choice | A check when the series is built |
| Overrides without a master | Each is a single occurrence | RFC 4791 §4.1 allows the form. Changed: the meaning is a Choice | `Invalid` |
| EXDATE on an overridden instance | The override stands. EXDATE removes the generated instance only | Choice. It follows from the row on unmatched keys: after EXDATE the key is no instance. Of 25 libraries tried, 19 keep the override | The override goes with the instance, by the order of RFC 5545 §3.8.5. Then an unmatched key and an excluded key would behave differently |
| Two overrides with one key | The higher SEQUENCE, then the later DTSTAMP. Confirmed, and completed: then the last given | Choice. The order is borrowed from RFC 5546 §2.1.5, which is about messages and not about a stored file | `Invalid` |
| Two instances at one start after a move | Queried directly: two items with different keys, and the cursor is the pair (start, key). As a member of a set: one occurrence with the latest end | Choice, and the set rule of issue 55 | One item everywhere, which loses a meeting |
| The shift of THISANDFUTURE | The difference of the two local readings, in days and seconds, applied to each later local reading. Exact seconds in UTC | Choice. RFC 5545 §3.8.4.4 says "the same time difference" | Exact seconds always, which moves later instances by an hour after an offset change |
| The length under THISANDFUTURE | The override's own: exact from DTEND, nominal from DURATION | Choice. §3.8.4.4 gives the length to the override when it changes | The master's kind of length |
| A later range | It replaces the earlier one from its key on, measured from the unshifted instance | Choice. RFC 5545 §3.8.4.4 protects only later components | Shifts add up |

## 4. Work packages

### Rules for every package

* An author is of one of two tiers. A **semantics author** writes engine
  code, models, profiles, proofs and expected values. A **mechanical
  author** does work that the package specifies to the point where no
  judgment about meaning is left: bindings, documents, and the selection of
  files. A **judge** did not write what it reviews. The lead assigns models
  to the tiers and reports the assignment outside the repository.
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
* At most eight author sessions run at once, and at most two push at the
  same time, because a CI run has nine jobs at once and the account allows
  20.
* Cost is asserted in counted units: the work counter that `measure` in
  `query.rs` reads, and for the reader a count of bytes examined. No
  acceptance line depends on wall-clock time.

Every issue below ends with the acceptance line "`mise run verify` passes,
and the pull request uses the template's sections". It is not repeated.
"Lists" in a file column means the list files named under
[Documents and gates](#documents-and-gates), each for the package's own
lines. `docs/testing.md`, `docs/verification.md` and `docs/performance.md`
count as lists too: a package adds or edits its own section.

### Phase 1: lengths and spans (issue 55)

| # | Package | Depends on | Tier | Files |
|---|---|---|---|---|
| D1 | Independent model of lengths and overlap, its cases and its comparison with libraries | The profile | Semantics | `design/duration_reference.rs`, `design/duration_cases.rs`, `design/durations.rs`, `design/comparisons/ends/`, a section of `docs/testing.md`, lists |
| D2 | Lengths in the engine | None. Rebases on issues 12 and 17 if they merge first | Semantics | `src/recurrence/length.rs` (new), `mod.rs`, `query.rs`, `cron/mod.rs`, `temporal/mod.rs`, `reason.rs`, `tests/durations.rs`, `fuzz/fuzz_targets/parse.rs` and its seeds, the reason rows of `host/src/status.rs` and `docs/host.md`, the note at "Event ends and durations" in `docs/rfc5545.md`, `docs/conformance.md`, lists |
| D3 | The overlap query in the engine | D2, O1 confirmed | Semantics | `src/recurrence/spans.rs` (new), `set.rs`, a hook each in `query.rs`, `cron/mod.rs` and `temporal/mod.rs`, `tests/spans.rs`, the note in `docs/engine.md`, lists |
| D4 | The comparison of ends uses the references of this plan | D1 | Semantics | `design/comparisons/ends/`, the pinned differences in `design/duration_cases.rs`, its task in `mise.toml` |
| D5 | Comparison of model and evaluator | D1, D3 | Semantics, not the author of D1, D2 or D3 | `design/durations.rs`, `design/kit.rs`, the section of `docs/testing.md` |
| D6 | Fuzz target and benchmark rows | D3 | Mechanical | `fuzz/fuzz_targets/spans.rs`, `fuzz/seeds/spans/`, `fuzz/fuzz_targets/model.rs`, `design/performance.rs`, `design/results/`, the Fuzzing section, a section of `docs/performance.md`, lists |
| D7 | Lean: the end of an occurrence and the search bound | The profile | Semantics | `formal/Spans.lean`, `design/proof_audit.rs`, a section of `docs/verification.md`, lists |
| D8 | Host API for lengths and spans | D3 | Mechanical | `host/src/`, `host/tests/`, `host/conformance.json`, `docs/host.md`, the host sections of `docs/testing.md`, `fuzz/fuzz_targets/batch.rs`, the call sites of `open` in `bindings/`, lists |
| D9 | Python | D8 | Mechanical | `bindings/python/` |
| D10 | WebAssembly | D8 | Mechanical | `bindings/wasm/`, `docs/wasm.md`, the limit in `mise.toml` |

**D1. Model event ends and the overlap query independently.**
Problem: nothing checks an evaluator of lengths that does not exist yet.
Scope: a model written from the profile alone, hand-derived cases, the
properties of the model, a live comparison with calendar libraries. This
package was started before the plan.
Acceptance: the model imports neither `occura` nor `kit.rs`; every case
names the profile rule it follows; each difference from a library is pinned
with the reason.

**D2. Read DTEND and DURATION and give a plan a length.**
Problem: `Schedule::parse` refuses DTEND and DURATION, and no plan has a
length. Scope: the reading rules, fault order and compilation rules of
[the profile](../docs/rfc5545.md#reading-dtend-and-duration); `Length`;
`lasting` and `end_of` on the three plan types; new types marked
extensible. Out of scope: the overlap query, sets, the host calls.
Acceptance: every row of the profile's example tables is a test that fails
before the change; for every existing test of `next`, `between` and
`resume`, the work counter is unchanged; each new `Reason` has a number in
the host tables; each new public method has its entry in
`design/limits.toml` with a test at the limit and one past it; the `parse`
fuzz target's seeds include DTEND and DURATION lines; the "Specified, not
implemented" note of `docs/rfc5545.md` and the matching item of
`docs/conformance.md` are changed.

**D3. Query the occurrences that overlap a window.**
Problem: a caller must add lengths and search before the window by hand.
Scope: `overlapping` and `resume_overlapping` on `Plan`, `CronPlan`,
`SpecPlan` and `RecurrenceSet` as [the contract](../docs/engine.md#occurrences-that-overlap-a-window)
defines them; `Spans` with the cursor pair; `Occurrences::spans`.
Acceptance: the window table and the five examples of the contract are
tests; pages joined equal one call, as a property; a query with a length of
the whole time axis returns `Exhausted` or an answer within `work`, never
more; a set with a member that does not override `spans` treats it as of
length zero; a planted fault in the lower bound fails a test and is
restored; the forwarding implementation of `Occurrences` for `Box<T>`
forwards `spans`, and so does the one for `Arc<T>` if issue 17 has added
it, with a test through each; limits entries as
in D2; the note in `docs/engine.md` is changed.

**D4. Compare ends with the references this plan chose.**
Problem: the comparison of D1 uses recurring-ical-events, which reads DTEND
as wall-clock time through dateutil, and it pins libical 4.0.5. Scope: add
ical-rs 0.7.3, keep ical4j, move libical to the version of
[the table](#outside-implementations), remove recurring-ical-events, pin
every difference again.
Acceptance: `mise run compare-ends` passes with pinned versions; each
exclusion of [the table](#outside-implementations) has a case that shows
it; no pinned difference lacks a reason.

**D5. Compare the model with the evaluator.**
Scope: as [stage C](../docs/formats.md#stage-c-compare): the cases of D1
and the profile's tables against Occura, and model against Occura on
generated plans with fixed seeds. Acceptance: every difference is a named
deviation or a reported finding, and none is fixed in this package; a
deliberate fault in the evaluator fails a vector and a property, and the
report names both.

**D6. Fuzz the overlap query and measure it.**
Scope: a `spans` target that compares one call with joined pages and with
the model on small plans; lengths in the `model` target; benchmark rows
`spans_` with their time and memory results, one of them asserted free of
allocation as the gate requires. Acceptance: the target
runs in `mise run fuzz` and in the scheduled workflow; `[rrule]` in
`design/formats.toml` lists the target and the rows; the Fuzzing section
names the target.

**D7. Prove the end of an occurrence and the search bound.**
Scope: in UTC the end is s + 86,400 d + t; in a zone it differs from that
by at most V; an occurrence that overlaps a window from a starts at
min(⌈a⌉, ⌊a⌋ − N − V + 1) or later. The shorter form without the minimum is
false for a zero-length occurrence at a. Acceptance: no `sorry` and no new axiom, which the proof
audit checks; the section of `docs/verification.md` says in words what is
proved and what is not, the link from the theorem to the Rust code included.

**D8. Offer lengths and spans through the host API.**
Scope: the `length` argument of `open`, and a column of lengths in
`Rows::new`; `overlapping`, `resume_overlapping`, `end_of`; batch `spans`; the `spans` list of
`conformance.json`; the one-line change at each call of `open` in both
bindings, with `None`. Acceptance: every existing case of `cases` and
`batches` passes unchanged with `length` null; each new call has a case for
each status it can return; the `batch` fuzz target passes a length text;
limits entries for the new methods of `Handle` and `Batch`; both bindings
build and run their conformance lists.

**D9. Offer lengths and spans in Python.**
Scope: the methods and the argument of [Python](#python). Acceptance: the
binding runs the `spans` list and fails on an unknown call in it.

**D10. Offer lengths and spans in WebAssembly.**
Scope: the same exports. Acceptance: the binding runs the `spans` list; the
pull request states the module size before and after; the limit is raised
by at most the measured growth plus 1,000 bytes, in the same commit.

### Phase 2: overrides

| # | Package | Depends on | Tier | Files |
|---|---|---|---|---|
| O1 | Profile: overrides and the series queries | None | Semantics | A section "Overrides" in `docs/rfc5545.md`, a section "A series and its overrides" and the Result paragraph of the overlap contract in `docs/engine.md` |
| O2 | Independent model of a series | O1 confirmed | Semantics | `design/series_reference.rs`, `design/series.rs` with the model's own tests, the section "Local commands" of `docs/testing.md`, lists |
| O3 | Hand-derived cases | O1 confirmed | Semantics, not the author of O2, O4 or O5 | `design/series_cases.rs`, `design/series_table.rs`, lists |
| O4 | `Series` with single overrides and cancellation | O1 confirmed, D3 | Semantics | `src/recurrence/series.rs` (new), `mod.rs`, `set.rs`, `reason.rs`, `tests/series.rs`, the reason rows of the host, lists |
| O5 | RANGE=THISANDFUTURE in the series | O4 | Semantics | `src/recurrence/series.rs`, `tests/series.rs`, `docs/conformance.md` |
| O6 | Recorders for overrides | O3 merged | Mechanical | `design/comparisons/ical/` outside `trial/`, `design/results/ical-series-*.jsonl`, lists |
| O7 | Comparison | O2, O3, O5, O6 | Semantics, not the author of O2, O4 or O5 | `design/series.rs`, `design/series_recorded.rs`, `design/kit.rs`, the section of `docs/testing.md` |
| O8 | Fuzz target and benchmark rows | O5 | Mechanical | `fuzz/fuzz_targets/series.rs`, `fuzz/seeds/series/`, `design/performance.rs`, `design/results/`, the Fuzzing section, lists |
| O9 | Lean: the instances of a series. Postponed by the owner, [issue 101](https://github.com/chaptersix/occura/issues/101) | O1 confirmed | Semantics | `formal/Overrides.lean`, `design/proof_audit.rs`, a section of `docs/verification.md`, lists |

**O1. Write the profile for overrides.**
Problem: RFC 5545 defines the key of an override and not its effect.
Scope: every row of [the starting Choices](#choices-the-overrides-profile-starts-from);
the three rules of [the series contract](#the-core-additions); the query on
a series: items, order, the cursor, the search before the window, work; a
table of observed product behaviour; the Result paragraph of the confirmed
overlap contract, amended to items of (key, start, end) and a cursor pair,
with `Invalid` for a resumed call on a plan or a set whose two cursor
values differ. Each rule is marked with its basis, as
`docs/rfc5545.md` does for lengths: **RFC 5545**, **RFC 4791**, **RFC 5546**
or **Choice**, with the section. A rule from CalDAV or iTIP is not RFC 5545
and says so. A Choice has its alternative and an example where the two
differ. Out of scope: the file syntax. Acceptance: every rule has a basis
and an example with instants; every row of the starting Choices is
confirmed or changed with a reason; a judge has decided each Choice in a
comment like the one on issue 55; a second judge derives the answers to ten
queries from the text alone and they match the author's.

**O2. Model a series independently.**
Scope: the instances of a series and its queries, from the profile. The
master's starts come from the existing models in `design/`. Acceptance: no
import of `occura` or `kit.rs`; the model's own tests cover each rule of
the profile once, and each test names its rule. The model's author does
not read the hand-derived cases. A third author commits the test that runs
every case of O3 against the model, before O7 adds the evaluator to it, and
adds the target `series` to the task `fresh-properties`.

**O3. Derive cases for overrides by hand.**
Scope: at least one case per rule and per Choice, each with the derivation
in a comment; the March and November 2024 changes in New York for shifts;
`series_table.rs` is a test that checks the table's form. The author does
not open `design/results/`. Acceptance: every case names its rule; a judge
recomputes ten of them.

**O4. Add a series: a plan with replaced and cancelled instances.**
Scope: `Series`, its builder, `next`, `matches`, `between`, `overlapping`,
their resume forms, `unmatched`, the `Occurrences` implementation.
Acceptance: a series without overrides returns what its plan returns for
every query of the existing tests, and spends exactly the work its plan
spends; an override whose original
start is outside the window and whose new time is inside is returned, and
the reverse is not; with n overrides of which k are in reach of the window,
the work counter exceeds the plan's by at most k + 2 ⌈log₂ n⌉ + 2,
shown for n = 65,536; building a series spends no rule work; limits entries
and reason rows as in D2.

**O5. Apply an override to this and all later instances.**
Scope: ranges as the profile defines them. Acceptance: the profile's
examples, including a later single override that is not shifted and a later
range that replaces an earlier one; the shift across the March and November
2024 changes in New York under both readings, with the chosen one asserted;
RANGE leaves the unsupported list of `docs/conformance.md`.

**O6. Record what three implementations return for overrides.**
Scope: one program each for ical4j, ical-rs and ical.js that calls its own
code; inputs generated with fixed seeds from the profile's scope, with IANA
names and instants from 2000 through 2025; one file of ordinary cases and
one aimed at the exclusions. Acceptance: two runs give identical files;
each task pins its toolchain and library; the report lists every result
that contradicts the profile.

**O7. Compare model, evaluator, cases and recorded results for a series.**
Acceptance: as D5, and every contested Choice has a recorded case where the
references split, named as such.

**O8. Fuzz a series and measure it.**
Scope: a `series` target that builds a series from bytes and compares
paging with one call and with the model; rows `series_`. Acceptance: as D6.

**O9. Prove what the instances of a series are.**
Scope: the instances are the master's, minus the replaced keys, plus the
overrides, each once; ranges split the original starts into segments, each
start in exactly one; the search before the window loses no override.
Acceptance: as D7.

### Phase 3: the reader

| # | Package | Depends on | Tier | Files |
|---|---|---|---|---|
| F1 | Profile: PERIOD-valued RDATE, and UTC values on a zoned start | None | Semantics | Two sections of `docs/rfc5545.md` |
| F2 | Model for F1 | F1 confirmed, D1 | Semantics | `design/duration_reference.rs`, `design/enumeration.rs` |
| F3 | Evaluator for F1 | F1 confirmed, D3 | Semantics | `src/recurrence/mod.rs`, `length.rs`, `spans.rs`, `query.rs`, `tests/durations.rs`, `docs/conformance.md` |
| F4 | Comparison for F1 | F2, F3 | Semantics, not the author of F2 or F3 | `design/durations.rs`, `design/duration_cases.rs` |
| R1 | Profile of the format `ical`, its manifest entry with waivers | O1 confirmed | Semantics | `docs/icalendar.md`, `design/formats.toml`, the sentence on waivers in `docs/formats.md` |
| R2 | Independent model: lines, components, events | R1 confirmed | Semantics | `design/ical_reference.rs`, `design/ical.rs` with the model's own tests, a section of `docs/testing.md`, lists |
| R3 | Evaluator, part 1: content lines, parameters, components, limits | R1 confirmed | Semantics | `src/recurrence/ical/` (`mod.rs`, `lines.rs`, `component.rs`), the module line and exports in `src/recurrence/mod.rs`, `Zones` in `zone.rs`, the feature in `Cargo.toml`, `design/ical_outside.rs`, `tests/ical_lines.rs`, lists |
| R4 | Evaluator, part 2: events to series | R3, R5, O4, F3. The files with a range are connected after O5 | Semantics | `src/recurrence/ical/event.rs`, `tests/ical.rs`, lists |
| R5 | Hand-written files with expected values | R1 | Semantics, not the author of R2, R3 or R4 | `design/corpus/written/` |
| R6 | Vendored corpus | R1 | Mechanical | `design/corpus/vendored/`, `design/corpus/NOTICE.md`, `design/corpus/vendored.json`, `design/corpus/vendored.sha256`, `design/vendor.rs`, the task `vendor`, the section of `docs/testing.md`, lists |
| R7 | Recorders for whole files | R5 merged | Mechanical | `design/comparisons/ical/` outside `trial/`, `design/results/ical-files-*.jsonl`, lists |
| R8 | Comparison | R2, R4, R6, R7 | Semantics, not the author of R2, R3 or R4 | `design/ical.rs`, `design/ical_recorded.rs`, the section of `docs/testing.md`, lists |
| R9 | Fuzz targets and the byte-count tests | R4 | Mechanical | `fuzz/fuzz_targets/ical.rs`, `ical_events.rs`, their seeds, `tests/limits.rs`, the Fuzzing section, lists |
| R10 | Host API: `open_calendar` | R4, D8 | Mechanical | `host/`, `docs/host.md`, `fuzz/fuzz_targets/calendar.rs`, the Fuzzing section, the host dependency line of `bindings/wasm/Cargo.toml`, lists |
| R11 | Python | R10 | Mechanical | `bindings/python/` |
| R12 | Lean: content lines | R1 | Semantics | `formal/ContentLines.lean`, `design/proof_audit.rs`, a section of `docs/verification.md`, lists |
| R13 | Benchmarks and the corpus sweep | R4, R6 | Mechanical | `design/performance.rs`, `design/results/`, `design/ical_sweep.rs`, a section of `docs/performance.md`, lists |
| R14 | The second WebAssembly module | R10 | Mechanical | `bindings/wasm/`, `docs/wasm.md`, `mise.toml` |
| R15 | Documents | R8, Z6 | Mechanical | `docs/architecture.md`, `README.md`, `docs/conformance.md` |
| R16 | Adversarial audit | R8, R9, Z4 | Two audit reviewers: the reader, and the engine code it reaches | Regression tests only |
| Z1 | VTIMEZONE: profile | R1 confirmed | Semantics | A section of `docs/icalendar.md` |
| Z2 | VTIMEZONE: independent model | Z1 confirmed | Semantics | `design/vtimezone_reference.rs`, `design/vtimezone.rs` with the model's own tests, the reader's section of `docs/testing.md`, lists |
| Z3 | VTIMEZONE: hand-derived cases | Z1 confirmed | Semantics, not the author of Z2 or Z4 | `design/vtimezone_cases.rs`, `design/corpus/written/zones/` |
| Z4 | VTIMEZONE to a zone, in two parts | Part 1: Z1 confirmed, Z3 merged. Part 2: R4 | Semantics | `src/recurrence/ical/vtimezone.rs`, `tests/ical_zones.rs`, lists |
| Z5 | VTIMEZONE: comparison | Z2, Z3, Z4, Z7 | Semantics, not the author of Z2 or Z4 | `design/vtimezone.rs`, `design/vtimezone_recorded.rs`, lists |
| Z7 | VTIMEZONE: recorded results | Z3 merged, R7 | Mechanical | `design/comparisons/ical/` outside `trial/`, `design/results/ical-zones-*.jsonl`, lists |
| Z6 | Host: the `zones` argument | Z4, R10, R11, R14 | Mechanical | `host/`, `host/conformance.json`, `docs/host.md`, the call sites in `bindings/` |

**F1. Specify PERIOD-valued RDATE and UTC values on a zoned start.**
Problem: real files contain both, and the fragment profile refuses them.
Scope: a period gives its member a length of its own; a UTC EXDATE, RDATE
or RECURRENCE-ID on a zoned DTSTART is matched by instant; nothing else of
the time-basis rule changes. Acceptance: each rule has a basis and an
example; the document says that DTEND in another zone stays `Unsupported`.

**F2, F3, F4. Model, implement and compare F1.**
The vectors are the examples of F1, which a judge recomputed. F2 writes no
cases. Acceptance for F2: as O2. For F3: each example of F1 is a test that
fails before the change; an input that the profile still refuses returns
the error that the profile of F1 gives it, which for some differs from the
error before, and the pull request lists those; the search before a window uses the largest
length of any member, and the pull request says whether the statement of
`formal/Spans.lean` covers a length per start or names what is unproved.
For F4: as D5, with the examples of F1 entered in `duration_cases.rs`.
F3 also decides, in its pull request, what `Schedule::additions` and
`exceptions` return for a period and for a value in UTC on a zoned start,
since both accessors give labels today, and it corrects the sentences of
`docs/engine.md` and `docs/conformance.md` that still call these inputs
unsupported. R4 names the event that has no time property at all as
`MissingStart`, which the reader and not the fragment parser reports.

**R1. Write the profile for reading calendar files.**
Scope: every production of RFC 5545 §3.1 to §3.6 and every property of
VEVENT, VTODO and VJOURNAL as read, skipped or refused, and why; which
components form one series; several objects in one stream; the limits of
[Reading files](#reading-files); the error for each fault and its line;
what `METHOD` means for a reader that does not act on it; the rows of
[the scope table](#3-scope) that concern syntax; the observed product
behaviour. Acceptance: `mise run formats` passes with `[ical]` present;
every waiver names the package that removes it; each limit has a number
and each fault an error and a line rule; `docs/formats.md` says that a
waiver may name the package that will remove it.

**R2. Model the reader independently.**
Scope: from text to the list of series with their keys, starts and lengths,
or the error. Acceptance: as O2; the model replaces its waiver.

**R3. Read content lines and components.**
Scope: unfolding on octets, the content-line grammar, parameter quoting and
RFC 6868, the component tree with an explicit stack, the limits, `Stream`
and its event type in the scan list of the limits gate. Acceptance: the grammar cases of the
profile are tests; for a 16 MiB line, 100,000 nested BEGIN lines and a text
one byte over each limit, the count of bytes examined is at most four times
the length of the input; each limit has a test at it and one past it;
`design/ical_outside.rs` builds; the crate's tests pass with and without
the feature.

**R4. Turn the components of an event into a series.**
R4 starts when O4 is merged and runs beside O5, since the two share no file.
Until O5 is merged the hand-written files with a range are named as waiting.
Scope: grouping by UID, the master and its overrides, lengths, the end of a
VTODO from DUE, an error per event. Acceptance: for each file of R5, the
series returns the expected instants; an unknown TZID is `MissingZone` for
its event and the other events of the stream still compile; the reader
calls only public constructors.

**R5. Write one calendar file per rule, with expected values.**
Scope: for each rule of the profile a smallest file and, in a table beside
it, the expected series or error, derived by hand. Acceptance: every rule
of R1 has a file; a judge recomputes ten.

**R6. Select public files for the corpus.**
Scope: files under Apache-2.0, BSD, MIT or CC0 from the sources of
[the list](#public-corpora), each with its origin, commit and licence in
`NOTICE.md`; texts that name people are replaced. LGPL and MPL sources get
a fetch script and no file. Acceptance: every file has a notice row; a
search for `@` finds only `example.com` addresses; the published crate
contains none of it.

**R7. Record what three implementations return for whole files.**
Scope and acceptance: as O6, on the files of R5 and R6. They include files
with PERIOD-valued RDATE. Files that carry their own VTIMEZONE are recorded
in Z7, after the cases of Z3.

**R8. Compare the reader with its model and the recorded results.**
Acceptance: as D5; the model and the reader agree on every file of the
corpus, error class included.

**R9. Fuzz the reader.**
Scope: `ical` on raw bytes; `ical_events`, which generates a tree, writes
it, reads it and compares with the model. Acceptance: as D6; the inputs
that broke other libraries are seeds.

**R10. Open a calendar through the host API.**
Scope: `open_calendar` with `zones` fixed to the bundled data, `uid`,
`line`, the `calendars` list, a `calendar` fuzz target on the host call.
Acceptance: each status has a case; every reason of the reader, the `Ical`
reasons of [the profile](../docs/icalendar.md), has a code in the host's
table; a stream with one bad event gives a
batch whose other rows work; limits entries for the new methods; the
WebAssembly crate takes the host without its default features, and its
module is unchanged to the byte.

**R11, R14. Python, and the second WebAssembly module.**
Acceptance: each runs the `calendars` list. R14: the present module's size
is unchanged to the byte; the new module has its own limit, set to its
first measured size plus 2,000 bytes.

**R12. Prove that content lines are read in one way.**
Scope: unfolding undoes any folding; a content line splits in one way into
name, parameters and value. Acceptance: as D7.

**R13. Measure the reader and sweep the corpora.**
Scope: rows `ical_` for reading, compiling and a query on a compiled
series, with their time and memory results; an ignored test in the sweeps
task that reads every vendored file and classes the result; a task outside
`verify` that fetches the LGPL and MPL corpora and runs the same test on
them. Acceptance: the query row is asserted free of allocation, as the gate
requires of one row; no file makes the reader exceed its byte bound; the
classes of the vendored files are pinned; CI fetches nothing.

**R15. Bring the documents up to date.**
Acceptance: `[ical]` has no waiver for `architecture`; the conformance
matrix lists what the reader refuses, with the reason.

**R16. Audit.**
Acceptance: each finding is a failing regression test or a written reason
why it is none. Fixes are packages of their own.

**Z1. Specify VTIMEZONE.**
Scope: from the observances of a definition to offsets. Before the first
onset the first TZOFFSETFROM holds. After the last onset the last offset
holds. An observance contributes its offset and no name. Two definitions
with equal observances are the same zone: the version text that `Zone`
needs is a hash of the offsets it gives, so definitions with the same
offsets at all times are one zone. A definition with two changes
less than 48 hours apart is `Unsupported`, because `Zone` requires that
distance. When the definition is used: never by default; for unknown names;
or always. The limits of a definition: its properties, its observances
and its onsets by count, and the weighted periods of its rules by a formula
that needs no evaluation. Acceptance: as O1.

**Z2, Z3. Model VTIMEZONE, and derive cases by hand.**
Acceptance: as O2 and O3. Z3 includes definitions as Outlook writes them
and one with a change of rules.

**Z4. Build a zone from a VTIMEZONE.**
Acceptance: the cases of Z3 are tests that fail before the change; the
weighted periods are checked by their formula before a rule is expanded,
and a rule gives no onset before the start of its observance; each limit
has a test at it and one past it. Part 1 builds the zone of a definition and
needs no event, so it started before R4. Part 2 adds the three modes and the
events evaluated in a zone of their file. It keeps zones by object and name,
so a definition is built once. A second limit bounds the time to build a
zone, the days that the periods of a definition search
([issue 194](https://github.com/chaptersix/occura/issues/194)).

**Z5. Compare zones built from definitions.**
Scope: model against evaluator, and the results of Z7. Acceptance: as D5; for each vendored definition of an
IANA zone, the offsets from 2000 through 2025 equal the bundled data's or
the difference is pinned with its reason.

**Z7. Record what three implementations return for zone definitions.**
Scope: the recorders of R7 run on the files of Z3 and on the vendored
definitions, for ical4j and ical.js, and a new recorder for libical.
Acceptance: as O6.

**Z6. Let a host caller choose where zones come from.**
Acceptance: the three values of `zones` each have a case in `calendars`;
the default returns what R10 returned; both bindings pass the argument.

### Phase 4: after the checkpoint

These are outlines. At the checkpoint each is split by role as above:
profile, model, cases, evaluator, comparison, proofs, bindings.

| Outline | Content |
|---|---|
| B | Busy time. A profile that decides the classes from TRANSP and STATUS, where they are carried, and a call across the series of many streams. A model, since no library is a usable reference. The merge in the engine and in batches. Lean: the merge returns disjoint ordered periods with the same union |
| S | RSCALE=GREGORIAN and SKIP. Profile in `docs/rfc5545.md`, model in `design/enumeration.rs`, evaluator in `rule.rs` and `period.rs`, recorders for libical, lib-recur and rrule-temporal |

### Waves and the merge queue

A package starts when its dependencies are merged and a place is free.
D7 is the only Lean package approved so far. O9 is postponed and in no
wave, and nothing depends on it. R12 starts only when the owner agrees. The table gives the intended grouping. Within a wave no two
packages share a file other than the list files.

| Wave | Runs together | Merge order |
|---|---|---|
| 1 | D1, D2, D7, O1 | D1, D7, O1, D2 |
| 2 | D3, D4, O2, O3 | D3, D4, O3, O2 |
| 3 | D5, D6, D8, F1 | D5, D6, D8, F1 |
| 4 | O4, O6, D9 | O4, O6, D9 |
| 5 | O5, D10, R1, F2 | O5, D10, R1, F2 |
| 6 | O7, O8, F3, R2 | F3, O7, O8, R2 |
| 7 | R3, R5, R6, R12 | R3, R5, R6, R12 |
| 8 | R4, Z1, F4, R7 | R4, F4, R7, Z1 |
| 9 | R8, R9, Z2, Z3 | R8, R9, Z3, Z2 |
| 10 | R10, R13, Z4 | R10, Z4, R13 |
| 11 | R11, R14, R16, Z7 | R11, R14, Z7, R16 |
| 12 | Z5, Z6 | Z5, Z6 |
| 13 | R15 | R15 |

D2, D3, O4, F3 and R3 are the packages that change files of the existing
engine. No two of them are in one wave. The merge queue is the head's: the
lead gives the order and the head merges one at a time.

### The checkpoint

After wave 13 the lead writes a report on issue 40: what was built, what
the audits found, the sizes and work counts, which Choices were contested,
and any use or request that is known. `design/formats.toml` holds no waiver
that names a package by then. The report proposes the order of phase 4. The
owner decides whether phase 4 starts. That report is the reassessment issue
40 asked for.

## 5. Decisions, risks and what stops the work

### Decisions for the owner to review

| # | Decision | Reason | Rejected | To reverse |
|---|---|---|---|---|
| 1 | One crate. The reader is `src/recurrence/ical/` behind the feature `ical`, off by default | The gates and tasks stay as they are, and a user needs one published crate | A crate `occura-ical`. A reader in the host | Move the directory. A test compiles the reader as an outside crate |
| 2 | Lengths, series and busy time are core | They do not depend on a file format, and JSCalendar would need them | Putting them behind `ical` | Add a feature around four files |
| 3 | No API opens a file | `no_std`, and callers hold the bytes | A `read_path` under `std` | Add it. Nothing depends on its absence |
| 4 | The reader skips what the RFC says to ignore and unknown properties, and refuses the rest, per event | "MUST ignore" for parameters and components, "can ignore" for properties. A stream with one bad event stays usable | Refuse the whole stream. Guess, as most libraries do | A strict option is an addition |
| 5 | A cancelled instance does not occur | RFC 4791 §7.10, iTIP practice | An item with a status | Add the status to the item. `#[non_exhaustive]` types allow it |
| 6 | An override whose key is no instance stands as an occurrence, also after EXDATE. A budgeted call lists such keys | RFC 4791 stores overrides without a master, most libraries keep them, and a check while building would be unbounded work | Refuse the event. Drop silently | Package O1 can change it before anything is built on it |
| 7 | VTIMEZONE is in scope before the checkpoint, opt-in, and never overrides a known name by default | Events with other names cannot be read without it. The definition is input | Out, as issue 40 said. The file always wins, as RFC 5545 §3.2.19 says by the letter | The default is one value of an argument |
| 8 | VTODO and VJOURNAL are read for their times | Nearly free once VEVENT is read | VEVENT only | Remove two rows of a table |
| 9 | Alarms, availability, scheduling messages, VFREEBUSY, jCal and non-Gregorian calendars are out | See [the scope table](#3-scope) | | Each can be added without changing what exists |
| 10 | JSCalendar waits for version 2.0 as an RFC | The current RFC is being obsoleted incompatibly | Implement RFC 8984 now | Open the format when the RFC is published |
| 11 | No general writer of `.ics` | It would lose every property that Occura does not hold | A writer that keeps unknown properties as text | A larger design: the reader would have to keep the tree |
| 12 | Two WebAssembly modules, and the limit of the first raised only by measured amounts | A page with a cron line does not pay for a calendar reader | One module with a higher limit | Remove a feature gate |
| 13 | A calendar in the host API is a batch | Rows with their own status exist already. The calendar calls still need their own tests and fuzz target | A new kind of handle | The calls are new and can be replaced before a release |
| 14 | New conformance cases go in new lists, `spans` and `calendars` | A binding must fail on an unknown call in the old lists | A second file. A new `version` | Merge the lists when every binding has the calls |
| 15 | Six named references, each for listed features only | Lineages and observed errors, see [the table](#outside-implementations) | The most popular libraries. More references of the same lineage | Edit the table and record again |
| 16 | Licensed corpora: Apache, BSD, MIT and CC0 files are vendored with notices. LGPL and MPL files are fetched and never committed | The crate is Apache-2.0, and `design/` is not in the published crate | Vendor everything. Vendor nothing | Delete `design/corpus/vendored/` |
| 17 | No Verus and no Kani for this work. Lean for the module `Spans`. `Overrides` is postponed by the owner, and `ContentLines` needs the owner's agreement | The Verus list is the owner's. Three Kani harnesses already do not fit in memory. The reader is parsing, where fuzzing finds more | Verus on the end computation | Ask the owner to extend the list |
| 18 | Issue 17 is asked to keep `Occurrences` as the seam, mark the result types extensible, and add a resolver of zone names | See [above](#what-this-asks-of-issue-17) | A candidate-source trait | Decided by issue 17: the seam stays, the types named above stay closed, new types are extensible, and package R3 adds the resolver |
| 19 | The reassessment of issue 40 moves from after overrides to after the reader, and the owner decides on phase 4 from a report | The owner asked for the reader | Stop after overrides | The lead stops opening packages |
| 20 | No change to the gates. A new format starts with waivers that name the package to remove each | The format gate accepts a waiver with a reason, so main stays green and the manifest lists the open work | A `pending` value in the gate | Add the value to `formats.rs` |
| 21 | A series queried directly can return two items at one start. As a member of a set it gives one | A moved meeting must not vanish, and the set rule of issue 55 stays | One item everywhere | Package O1 decides before D3 and D8 freeze the shapes |
| 22 | The relevance rule is exclusive at its cutoff in every query, the overlap query and a series included: a rejected label whose earliest projection is at or beyond the cutoff cannot change the answer. The cutoff of `matches` is t where t is a start. Issue 124 | The evaluator and two Lean theorems already say so, and `docs/engine.md` contradicted itself. An inclusive cutoff would make a real start unreachable | An inclusive rule for all queries | Five sentences of `docs/engine.md`, one hand-derived case and two models. An inclusive rule would also change the evaluator and the proofs |
| 23 | [The answer of a set](../docs/engine.md#when-a-member-of-a-set-fails) does not depend on the order of its members: an error wins among included members and an answer among excluded ones, with one budget per step, and the earliest failing step gives its fault in the order budget, missing time, repeated time, out of range. Issue 156, decided by the owner; the order of the last three is the lead's | The same members must give the same answer however they were listed | First member wins | Change the rank in `set.rs` and the two models |

Not decided here, because they are the owner's alone: publishing any crate
or package, the release of a second WebAssembly artifact, and any addition
to the Verus list.

### Risks

| Risk | Sign | Response |
|---|---|---|
| The overrides profile hides a contradiction between Choices | The model author reports two readings, or the cursor cannot give pages that join | Fix the profile first. O2 and O4 wait |
| D3 or D8 freeze a shape that the series contract then changes | O1 is confirmed with another cursor or item | D3 waits for O1. That is why O1 is in the first wave |
| The engine work collides with issues 12 and 17 in `query.rs` | D2 or D3 cannot merge | The later one rebases. New code is in new files to keep the conflict small |
| A model author sees the evaluator through a shared checkout or history | A model that repeats an evaluator's bug | Separate sessions and branches. The gate checks the imports. The case author is a third session |
| References share an error that the plan did not find | All six agree and the hand-derived value differs | The hand-derived value stands until the profile is shown wrong |
| THISANDFUTURE rests on hand-derived cases almost alone | The model and the evaluator agree and both are wrong | A second judge recomputes the cases of O3 for ranges. If the profile cannot be made unambiguous, ranges are cut |
| The reader grows into a calendar application | Requests for SUMMARY, attendees, a writer | They are out of scope. The reader exposes the raw text of a property and no more |
| Vendored files hold personal data, or a licence is read wrongly | Names, addresses or meeting titles in a corpus file. A notice that does not match the source | R6 reviews every file and rewrites those texts. Its judge checks each licence at the pinned commit. The owner can delete the directory without loss: hand-written files carry the rules |
| The base WebAssembly module outgrows its limit by small steps | Several raises in a row | Each raise states its bytes. At 240,000 the lead reports to the owner before the next |
| CI time grows with every target | The check job grows by more than a minute from one package | New sweeps are ignored tests in the sweeps task. Recorders never run in CI |
| The Choices do not match what users expect from their calendar application | Reports of "wrong" instances that follow the profile | The observed-behaviour tables say where products differ. A Choice changes only through the profile |
| Waivers outlive their package | `[ical]` still names a merged package | The judge of each package checks that its waiver is gone. The checkpoint requires none |

### Rejected alternatives

* **Wrap an existing library.** None is right on the hard cases, none has a
  work budget, and the two best are a new dependency in another language or
  a second engine in the same crate.
* **Lower every event to fragment text.** It cannot express overrides, see
  structure C.
* **Represent an override as RDATE plus EXDATE.** That is how Outlook reads
  RDATE. It loses the key, so a later change to the master cannot find the
  instance, and it cannot express a range.
* **Let a set carry overrides.** A `RecurrenceSet` unions instants across
  zones. A series has one master, one zone and keys. Mixing them would give
  the set a second meaning. A set does carry lengths, by the confirmed
  contract.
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
* The reader cannot hold its byte bound without recursion or an unbounded
  buffer.
* A reference used for recorded results turns out to share code with another
  after results were pinned. Then those results are recorded again without
  it before anything else merges.
* The owner decides at the checkpoint that phase 4 does not start.
