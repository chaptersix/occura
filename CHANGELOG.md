# Changelog

## Unreleased

### Observable behaviour changes

List here any change to results, errors, defaults or the work budget at
which a query returns `BudgetExceeded`.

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

### Added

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
  includes Sunday, which Temporal server 1.33.0 drops (#26).
- Optional `iana` and `std` features.
- `Plan::snapshot` returns the version of the zone snapshot a plan was
  compiled with, or `None` without a zone (#19).
- `Plan::first_page` and `Plan::next_page` page with a `Cursor` that keeps the
  COUNT used before a restart period, so later pages of a counted rule are not
  charged from DTSTART. Filtered elapsed-time rules with COUNT still are. The
  cursor is bound to its schedule, zone version,
  policy and window, and can be saved as text. `Page`, `resume` and their
  work are unchanged (#10).
- A declared minimum supported Rust version of 1.85.

## 0.1.0-alpha.1

- Proleptic Gregorian calendar utilities.
