# Changelog

## Unreleased

### Engine

- `Plan::zone_versions` and `Series::zone_versions` give the name and version of
  every time zone that the plan or series used, the zone of a DTEND and those of
  overrides included (#261).
- A sub-daily rule in local time in an IANA zone is bounded by the least and
  greatest offsets of that zone, not by a day on either side. No occurrence
  changes. A query can charge less work, so one that returned
  `BudgetExceeded` can now succeed, or report the error of a label that it
  now reaches. A `Cursor` of such a rule with COUNT can name a later restart,
  so its text differs. Cursors saved before are still accepted. An earlier
  release can reject one saved now (#303).

### Python package

- `Batch.row(row)` returns the `Schedule` of one row, also of a calendar file
  (#261).
- `open_temporal_spec` and `TemporalCalendar` open a Temporal spec, and
  `versions()` reports `temporal_spec` (#279).
- The batch calls take `cancel`, an `occura.Cancel` (#279).
- `status_message`, `Schedule.unmatched` and `Calendar.zone_versions` (#279).
- `Rows` keeps loaded time zones between calls (#279).

### WebAssembly module

- A third module, `occura_temporal.wasm`, opens Temporal specs from typed arrays
  (#279).
- `statusMessage`, and in `occura_calendar.wasm` `zoneVersions` and
  `unmatched` (#279).
- A batch that keeps its text keeps loaded time zones between calls (#279).
- The gzip limits are 230,000 bytes for `occura_wasm.wasm` and 330,000 for
  `occura_calendar.wasm`, for these calls (#279).

### Host API

- `Calendar::zone_versions` gives them for a row of a calendar file (#261).
- `Handle::unmatched` gives the keys of the changed instances that no rule
  contains, for a row of a calendar file (#261).
- `versions()` reports the profile by which calendar files are read, as
  `icalendar`, `icalendar-v1`. It is in the Python package and in
  `occura_calendar.wasm` (#261).
- `Rows::until` and `Batch::until` take an `AtomicBool` that cancels a batch
  call before its next row. The call returns the row to continue from, as when
  its effort runs out (#276).
- `Status::from_code`, `Detail::from_code` and `status_message` turn the codes
  of a batch row back into a status, a reason and their text (#275).

### Packaging

- The `jiff-tzdb` requirement is `1.0.0` and no longer exactly `=1.0.0`, so an
  application can resolve a later compatible release, with its zone data.
- The published crate no longer holds the `tests/` directory, `docs/` or the
  Lean proofs. Unit tests under `src/` still ship.

### Observable behaviour changes

List here any change to results, errors, defaults or the work budget at
which a query returns `BudgetExceeded`.

- `open` of the host API takes a sixth argument, the length, and `Rows::new`
  a sixth column. Pass `None` and a column of `None` for the former behaviour
  (#151).
- The new default feature `recurrence` requires an allocator. Use
  `default-features = false` to keep the allocation-free calendar API of
  0.1.0-alpha.1. The results of that API are unchanged.
- `Error::Invalid` and `Error::Unsupported` carry a `Reason` enum instead
  of a string. Match on the variant. The displayed text can change (#13).
- A DTSTART that is not an instance of its RRULE returns
  `Error::Unsynchronized` instead of `Error::Invalid` (#6).
- An unknown property name is reported as an unsupported property before
  its parameters and value are parsed (#13).
- Whitespace that makes an RRULE value invalid is reported as whitespace
  (#13).
- An RRULE with any parameter is `Unsupported`. A misplaced quote in a TZID
  is `Invalid` instead of `Unsupported` (#7, #13).
- `Schedule::parse` accepts a quoted TZID, blank lines and lines folded with
  a bare LF. It remains a strict fragment parser, not an iCalendar reader
  (#7).
- `Policy` has a new public field, `sub_daily`. Struct literals must set it,
  for example with `..PRE_TRANSITION`. The named policies keep their
  behaviour (#5).
- Bundled IANA zones cover the whole documented range. Labels and instants
  after 9999-12-30T22:00:00Z returned `OutOfRange`, and an RDATE or EXDATE on
  99991231 made the whole schedule fail to compile.
- Cron and Temporal queries in a bundled zone find every label of a day that
  the zone left out, such as December 30, 2011 in Pacific/Apia. A search that
  started more than four days before the change and ended less than a day before
  it could miss them. `Gap::Error` then gave no `MissingTime`, and
  `Gap::ShiftBackward` lost occurrences. Such a query can need more work.
- A value with `VALUE=DATE` that has eight characters but not eight digits, such
  as `2024060x`, is `Invalid(DateSyntax)` instead of `Invalid(DateTimeSyntax)`,
  as one of any other length. The reason code of the host API for it is 112
  instead of 111. An UNTIL keeps `DateTimeSyntax` (#199).
- `Schedule::from_rule` returns `InputLimit` when its source would exceed
  65,536 bytes. It used to return a schedule whose `source()` did not parse.
- Quartz and EventBridge cron report an out-of-range or malformed operand
  beside an `L`, `W` or multi-ended special form as `Invalid`. They used to
  report `Unsupported`.
- Quartz and EventBridge cron classify more refused inputs by the new rules in
  [the profile](docs/cron.md#dialectquartz). Words that only contain `L` or
  `W`, such as `XL` or `0LL`, and steps such as `*/JUL` are `Invalid` instead
  of `Unsupported`, and so is a descending Quartz year range with an end
  outside 1970-2199. `2-L-2`, `?#` and weekday `W#0` are `Unsupported`
  instead of `Invalid`. No accepted input changes (#29).
- EventBridge cron reports a year outside 1970-2199 with
  `Reason::CronYearRange`, as Quartz does, instead of `Reason::CronValueRange`.
  It is still `Invalid` (#58).
- A Temporal page holds heap in proportion to the page, not to the page
  times the number of intervals or calendars. Results and work charges are
  unchanged.
- `work` is an upper bound only. A query on a plan never does more than `work`
  units of effort, and an answer under one budget is the answer under any
  larger one. The least budget that suffices is no longer specified. Queries
  that skip a prefix by arithmetic no longer charge for it, so counted rules
  and plain rules in an IANA zone answer for far less. A counted rule whose
  second period is evaluated only to size a skip is charged one unit for it,
  which it was not before (#9).
- `between`, `resume`, `matches`, `first_page`, `next_page` and `next` read far
  fewer periods of SECONDLY, MINUTELY and HOURLY rules in an IANA zone, so they
  answer for less `work`. The batch call `due` of the host API gains too.
  Results, errors and cursors are unchanged (#56).
- In America/Nuuk and America/Godthab, local times from 23:00 to 23:59:59 on
  2023-10-28 resolve to one instant, at offset -02. They were read as
  repeated, because jiff 1.1.1 applies the zone's rule for later years too
  early. `between`, `resume`, `window`, `matches`, cursor pages, `preview` and
  `compare_zone` gave an instant one hour early, or two, or `RepeatedTime`
  under `Overlap::Error`. `next` could disagree with them. Cron and Temporal
  plans were affected when a search started more than three days before.
  Applications that also enable jiff's default feature `tz-fat` were not
  affected.
- `Schedule::parse` reads one DTEND or DURATION. Both were
  `Unsupported(Reason::Property)`. They change no start and no work (#89).
- `Schedule::parse` accepts `RDATE;VALUE=PERIOD`, and RDATE and EXDATE in UTC when
  DTSTART has a TZID. They were `Unsupported(ValueType)` and
  `Unsupported(MixedTimeBases)`. A value in UTC before a DTSTART with another basis
  can move the fault to a later line (#153).
- The answer, the fault and the least budget of a query on a `RecurrenceSet` do not
  depend on the order in which its members were added
  ([the rules](docs/engine.md#when-a-member-of-a-set-fails)). The same holds for the
  lists of a Temporal spec (#156). Where it depended on the order before:

  | Query | Before, in one order or the other | Now |
  |---|---|---|
  | `matches` where an included member fails beside one with the start | `true` or `MissingTime` | `MissingTime` |
  | Any query where an excluded member fails beside one that excludes the start | `MissingTime` or excluded | Excluded |
  | `matches` where the first included member asked has the start | The others were not asked | Every included member is asked and charged for |

  A `true` from `matches` now costs what a `false` did: on a set of 8 daily rules about
  2.3 µs, against 0.3 µs before where the first member had the start.

  A step of a set charges a unit for each member it asks before it asks the first, and
  each member then has the same budget. If several members fail in one step, the
  fault is the first of `BudgetExceeded`, `MissingTime`, `RepeatedTime` and `OutOfRange`.
- With `Gap::Error` or `Overlap::Error`, `next` on a Temporal spec fails with `MissingTime`
  or `RepeatedTime` for a label that the policy rejects and that projects first to an
  excluded start in the last second of the bounds. It gave `Exhausted`. A `RecurrenceSet` with such a spec fails too, also where that second is the
  last of the window. After an excluded start there, a spec with an error policy asks each
  calendar and cron string once more, so such a query can need more work (#215).
- Cron and Temporal queries in a zone can need less work. A search no longer
  goes through every label between the offsets on the two sides of a change, or
  through a day of labels after an answer that is days away. No answer or error
  changes, apart from `BudgetExceeded` under a budget that is now enough.

- `Schedule::parse`, `Series` and the reader of calendar files accept forms that other
  programs write (#241). The new answers are in [the profile](docs/rfc5545.md) and
  [that of the reader](docs/icalendar.md):

  | Form | Before | Now |
  |---|---|---|
  | DTSTART and DTEND in two zones, or one of them in UTC | `Unsupported(MixedTimeBases)` | The exact time between them |
  | An override in another zone than the series, or in UTC | `Unsupported(MixedTimeBases)` | Moves the instance |
  | DTEND equal to DTSTART | `Invalid(EndNotLater)` | Length zero, or one day for a DATE |
  | `DURATION:PT0S` | `Invalid(ZeroLength)` | The same. `lasting` still refuses it |
  | `DURATION:P1DT` | `Invalid(DurationSyntax)` | `P1D` |
  | UNTIL before DTSTART | `Invalid(UntilBeforeStart)`, which nothing gives any more | The rule has no occurrence |
  | UNTIL as a local time for a DATE | `Invalid(UntilType)` | Its date |
  | One `;` at the end of an RRULE | `Invalid(RulePart)` | Ignored |
  | An event without a UID | `Invalid(IcalUid)` | An event of its own |
  | Two equal UID or STATUS lines | `Invalid(IcalRepeated)` | One of them |
  | An empty DTSTAMP, or several SEQUENCE values, where they decide nothing | A fault | Ignored |

  A DTEND with another TZID needs `Schedule::compile_zones`. `compile` and
  `compile_in` give `MissingZone` for it, and so does `open` of the host API.

### API changes to the unreleased recurrence module

- `Plan`, `CronPlan`, `SpecPlan`, `Zone`, `Context` and `Preview` have no
  lifetime parameter. A plan owns its schedule and zone, is `Send` and
  `Sync`, and can outlive the values it was compiled from. Compilation copies
  the schedule or expression. Results and work are unchanged (#17).
- `Zone`, `Context` and `CronPlan` are `Clone` but no longer `Copy`. Clones of a
  `Zone::new` zone share its transitions, except on a target without atomic
  pointers, where each has a copy. `Plan` is now `Clone` (#17).
- `Context::zone` returns `&Zone`, `Zone::preview` takes `&self` and
  `Preview::zone` is removed: a preview does not hold its zone (#17).

- `RecurrenceSet` has no lifetime parameter. `include` and `exclude` take a
  member by value instead of a `&dyn Occurrences`, and the set owns it, so a
  set can be returned, stored and moved to another thread. Members must be
  `Send + Sync + 'static`. To use a plan in two sets, clone it or share it in an
  `Arc`. `Box<T>` and, on targets with atomic pointers, `Arc<T>` implement
  `Occurrences` where `T` does. Results and work are unchanged
  (#33).
  With `Occurrences` in scope, `plan.next(t, work)` and
  `plan.matches(t, work)` on an `Arc<Plan>` or a `Box<Plan>` are the methods
  of the trait and accept only an `Instant`. For any other boundary write
  `(*plan).next(t, work)` and `(*plan).matches(t, work)` (#17).
- Each query of a `Plan` has one name. `next`, `matches`, `between` and
  `resume` accept any `IntoQueryTime`, so also fractional boundaries, and
  `next_at_or_after` takes a work budget. Calls of the first four with an
  `Instant` compile unchanged, unless they relied on the signature to infer
  the type: write `text.parse::<Instant>()`. Results and work are unchanged (#17). Removed:

  | Removed from `Plan` | Use |
  | --- | --- |
  | `next_after(t)`, `next_after_with(t, work)` | `next(t, work)` |
  | `next_at_or_after_with(t, work)` | `next_at_or_after(t, work)` |
  | `contains(t)`, `contains_with(t, work)` | `matches(t, work)` |
  | `window(range)`, `window_with(range, limits)` | `between(range, limits)` |
  | `resume_window(range, last, limits)` | `resume(range, last, limits)` |

  For the former defaults pass `Limits::default()` or
  `Limits::default().work`. `next_after`, `next_at_or_after`, `contains` and
  `window` of `Schedule` and `Context` compiled on every call and are also
  removed. Compile a plan and query it.

### Added

- `ZoneCache` and `Rows::with_cache` in the host API keep loaded zones from one
  batch call to the next, without changing a result or its effort (#274).
- `Length`, the length of an occurrence in days and seconds. A plan takes it
  from DTEND or DURATION, or from `lasting` on `Plan`, `CronPlan` and
  `SpecPlan`, and `end_of` on them gives the end of the occurrence at a start.
  The host API takes one as the last argument of `open` and as a column of
  `Rows::new`, and has `Handle::end_of` (#151).
- `overlapping` and `resume_overlapping` on `Plan`, `CronPlan`, `SpecPlan` and
  `RecurrenceSet` give a page of the occurrences that overlap a window, with
  their ends, as `Spans` of `Occurrence`. `Occurrences` has the provided method
  `spans`. A member that does not implement it has occurrences of length zero.
  The host API has them as `Handle::overlapping` and
  `Handle::resume_overlapping`, and as `spans` of a batch (#151).
- `Schedule::compile_zones` and `Schedule::end_zone`, for a DTEND in another zone than
  DTSTART, and `SeriesBuilder::with_zone` for overrides in other zones (#241).
- `Series`, a plan of which some instances are replaced or cancelled. Each
  override is the text of a component with a RECURRENCE-ID. A series has
  `next`, `next_at_or_after`, `matches`, `between`, `resume`, `overlapping` and
  `resume_overlapping`, can be a member of a `RecurrenceSet`, and lists the keys
  that name no instance with `unmatched`. `Occurrence::key` gives the key of an
  item (#152). A RECURRENCE-ID with `RANGE=THISANDFUTURE` moves, changes or
  cancels the later instances too (#198).
- `SubDaily::Elapsed`, selected with `Policy::elapsed` or
  `Context::with_sub_daily`, steps SECONDLY, MINUTELY and HOURLY rules in
  real time, so a DST change neither merges nor omits occurrences.
  `Reason::ElapsedSelector` and `Reason::ElapsedInstant` report the
  combinations it refuses (#5).
- Experimental RFC 5545 recurrence queries with work budgets, explicit
  gap and overlap policies and caller-supplied zones (#1).
- Shortcuts for distant and counted recurrence queries, intended to keep
  the same results and work debits (#2, #15, #16).
- Local-time previews, zone snapshot comparison and queries from Rust time
  types (#4).
- Cron profiles for POSIX, Vixie, Quartz, EventBridge and Kubernetes, and
  `RecurrenceSet` for combining RRULE and cron plans (#16).
- The nominal times of a Temporal `ScheduleSpec`: structured calendars,
  intervals, exclusions and bounds, usable in a `RecurrenceSet`. String
  calendars and jitter are not covered. Results follow
  literal clock matching where the Temporal server deviates from it (#22).
- Temporal `cron_string` members. `temporal::CronString` keeps the text
  and a `Spec` holds it beside the calendars, evaluated by the new
  `cron::Dialect::Temporal`, which conjoins day of month and day of week.
  `@every` gives an interval. A `CRON_TZ=` or `TZ=` prefix names the zone
  of the whole spec: `Spec::compile` is then `MissingZone` and
  `Spec::compile_in` requires a zone of that name. A weekday item `1-7`
  includes Sunday, which Temporal server 1.33.0 drops (#27).
- Optional `iana` and `std` features.
- `open_temporal_spec` in the host API compiles a Temporal `ScheduleSpec` from
  `TemporalSpec`, flat lists of integers and cron strings, without JSON or
  Protobuf. `versions()` reports its profile as `temporal_spec`
  ([the contract](docs/host.md#temporal-specs), #277).
- `open_calendar` in the host API opens a calendar file as a batch with one row for
  each event, with its type, UID, METHOD, line and the line of its fault. Rows can be moved instances, so
  the key of an item can differ from its start. It is behind the default feature
  `ical` of the host crate. New reason codes are 7 and 249 to 259
  ([the contract](docs/host.md#calendars), #204).
- `occura.open_calendar` in the Python package reads a calendar file, as `bytes` or
  `str`, and returns a `Calendar`: a `Batch` with the columns `kind`, `uid`, `method`,
  `line` and `fault_line`. Exceptions have the attribute `line`, which is None
  for all but a fault of a calendar file (#205).
- A second WebAssembly module, `occura_calendar.wasm`, has every call of the first
  and `openCalendar`, which opens a calendar file as a batch with a row for each event.
  Its wrapper is `calendar.js`. The first module is unchanged
  ([the contract](docs/wasm.md#calendar-files), #207).
- `open_calendar` in the host API and in both bindings takes `zones`: `bundled`, the default
  and the former behaviour, `unknown` or `file`. The last two use the VTIMEZONE components of the
  file. In Rust it is a fourth argument, `None` for the default, and the export
  `occura_calendar_open` takes two more numbers. The work of all definitions of a file is bounded,
  for the engine by the new `FileZones::with_allowance`
  ([the contract](docs/host.md#where-zones-come-from), #209).
- Optional feature `ical`, a reader of calendar files.
  `ical::Stream::read` takes the octets of a file and returns its events,
  to-dos and journal entries with their overrides, the lines of each, and the
  first fault that shows in those lines. `ical::Event::compile` gives the
  `Series` of an event, or its first fault with the line.
  `ical::Event::compile_with` takes the zones that the VTIMEZONE components of the
  file define, for the names that the resolver does not know or for all, as the
  `ical::Mode` of its `ical::FileZones` says. The default uses none (#208).
  `ical::Event::defined_zone` gives the zone of one name. A definition whose
  periods have more than 16,000,000 days is refused. `Zones` resolves a TZID to a zone, with an
  implementation for closures and, with `iana`, for `IanaZones`. An object
  without a VERSION line is read as version 2.0 (#220). See
  [the profile](docs/icalendar.md).
- `Plan::snapshot` returns the version of the zone snapshot a plan was
  compiled with, or `None` without a zone (#19).
- `Plan::first_page` and `Plan::next_page` page with a `Cursor` that keeps the
  COUNT used before a restart period, so later pages of a counted rule are not
  charged from DTSTART. Filtered elapsed-time rules with COUNT still are. The
  cursor is bound to its schedule, zone version,
  policy and window, and can be saved as text. `Page`, `resume` and their
  work are unchanged (#10).
- A declared minimum supported Rust version of 1.85.
- Accessors for the validated parts of `RRule`, `Schedule` and `Cron`, with
  the public types `Frequency`, `Weekday`, `ByDay`, `Until` and
  `cron::DayRule` (#17).
- `RRule::builder` and `Schedule::builder`, which accept what the parsers
  accept (#17).
- `CronPlan::previous` returns the greatest occurrence strictly before an
  instant, for every cron dialect, zone and policy, under a work budget and
  without allocating. The host API has it as `Handle::previous`, which is
  `unsupported` with reason 6 for an RRULE format. RRULE plans, Temporal
  specs and `RecurrenceSet` do not have it (#38).
- `Eq` and `Hash` on `RRule`, `Schedule`, `Cron` and `Basis`. They compare
  the validated parts, not the source text (#17).
- `Schedule::periods` with the types `Period` and `PeriodEnd`, `utc_additions` and
  `utc_exceptions`. `additions` and `exceptions` still return the values that are
  read as the basis says, and no others (#153).

## 0.1.0-alpha.1

- Proleptic Gregorian calendar utilities.
