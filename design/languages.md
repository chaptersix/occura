# Source languages and lowering

Draft adapter contracts. These identifiers describe proposed inputs, not
implemented parsers. The linked standards define the full languages. Examples
below identify the subset to prototype and the traps to test.

Keep the submitted UTF-8 text unchanged. Store positions as half-open byte
ranges into it. When unfolding iCalendar lines, map logical tokens back to
the original ranges. A syntax tree retains ordering, duplicates, explicit
defaults and unknown fields until validation. For structured inputs use a
typed decoder with field paths and retain the original payload separately.
No requirement to convert every input to RRULE. Share only operators whose
semantics agree, such as union of resolved instants.

## ical-fragment-v1 and the RECUR value

A fragment is a sequence of complete content lines ending in CRLF, with
exactly one DTSTART, at most one RRULE and zero or more RDATE and EXDATE
lines. The first prototype can support UTC DATE-TIME only. Report an unsupported
feature for other otherwise valid forms. A full VCALENDAR, VTIMEZONE, EXRULE
and period-valued RDATE are outside this fragment subset. A bare RECUR parser
accepts the value after `RRULE:` and requires a separate start for evaluation.
See [content lines](https://www.rfc-editor.org/rfc/rfc5545#section-3.1),
[RECUR](https://www.rfc-editor.org/rfc/rfc5545#section-3.3.10) and the
[worked cases and erratum](../docs/rfc5545.md).

Structural grammar, with each value lexed by its part name under RFC 5545.

```text
recur     = part (";" part)*
part      = name "=" value
frequency = SECONDLY | MINUTELY | HOURLY | DAILY | WEEKLY | MONTHLY | YEARLY
weekday   = MO | TU | WE | TH | FR | SA | SU
byday     = [ ["+" | "-"] ordinal ] weekday
list(T)   = T ("," T)*
```

| Part | Domain and checks |
|---|---|
| FREQ | Exactly once, any position. Accept case-insensitive keywords. |
| COUNT, INTERVAL | Positive decimal integers. INTERVAL defaults to 1. |
| UNTIL | Inclusive, exclusive of COUNT as a rule part. Type follows DTSTART, zoned starts need UTC bounds. |
| WKST | One weekday, default MO. |
| BYSECOND, BYMINUTE, BYHOUR | Lists of 0–60, 0–59, 0–23 respectively. Reject second 60 as unsupported in the proposed instant model. Disallow these parts with DATE starts in the strict builder. |
| BYDAY | List of weekdays, optional signed ordinal with magnitude 1–53 only for monthly or yearly, never yearly with BYWEEKNO. |
| BYMONTHDAY | Signed nonzero list, magnitude ≤31. No weekly frequency. |
| BYYEARDAY | Signed nonzero list, magnitude ≤366. No daily, weekly or monthly frequency. |
| BYWEEKNO | Signed nonzero list, magnitude ≤53. Yearly only. |
| BYMONTH | List of months 1–12. |
| BYSETPOS | Signed nonzero list, magnitude ≤366. Requires another BY part. |

Reject duplicate parts before lowering to fields. Check digit lengths against
the RFC grammar and parse without overflow. Distinguish unknown extensions
from malformed values. Follow the frequency-dependent expand/limit table in
§3.3.10. For example, the last weekday of each month has this tree shape.

```text
FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1
Recur [
  Freq(Monthly)                       @0..12
  ByDay([MO, TU, WE, TH, FR])         @13..33
  BySetPos([-1])                      @34..45
]
```

Select −1 from each month's ordered weekday candidates before applying
COUNT. Filtering after a global union would pick a different day. Retain
the seed when seeking. Reject an unsynchronized seed in the proposed profile.

## Other proposed adapter contracts

| Language and source | Shape and example | Validation and meaning |
|---|---|---|
| [rscale-v1](https://www.rfc-editor.org/rfc/rfc7529#section-4) | Extend RECUR with RSCALE, SKIP and leap-month suffix L. `RSCALE=HEBREW;FREQ=YEARLY;BYMONTH=5L;BYMONTHDAY=8;SKIP=FORWARD` | Require RSCALE for SKIP. Validate against that calendar. Apply OMIT, BACKWARD or FORWARD at the specified month and day stages. This is separate from DST resolution. |
| [jscalendar-v1](https://www.rfc-editor.org/rfc/rfc8984#section-4.3) | Structured recurrenceRules entries such as `{"@type":"RecurrenceRule","frequency":"weekly"}` plus excludedRecurrenceRules and recurrenceOverrides | Preserve recurrence ID before moving a start. An override can add an instance or exclude one. A patch is not generally a set difference. |
| [cronie-five-v1](https://github.com/cronie-crond/cronie/blob/master/man/crontab.5) | minute hour day-of-month month weekday. `0 9 1 * MON` | Match the first **or** Monday. Retain wildcard intent, lists, ranges and steps. Sunday 0 or 7. No command, randomization or environment directives. |
| [quartz-v1](https://github.com/quartz-scheduler/quartz/blob/main/quartz/src/main/java/org/quartz/CronExpression.java) | second minute hour day-of-month month weekday [year]. `0 0 9 ? * MON#2` | Second Monday at 09:00. Preserve ?, L, W and # as field-specific operators. Sunday 1. Require one day field unspecified in this subset. |
| [temporal-cron-v1](https://pkg.go.dev/go.temporal.io/api@v1.64.6/schedule/v1#ScheduleSpec) | Five fields, optional trailing year, leading seconds only with seven fields. `0 9 1 * MON 2030` | First **and** Monday in 2030. Seconds default to zero. Keep @every intervals separate. Never autodetect six fields. |
| [systemd-calendar-v1](https://www.freedesktop.org/software/systemd/man/latest/systemd.time.html#Calendar%20Events) | [weekday] date time [zone], e.g. `Mon *-05~07/1 09:00:00 UTC` | Last Monday in May. Retain end-relative day, steps and ranges. Require a supplied zone if omitted. |
| [iso-repeat-v1](https://www.iso.org/standard/70907.html) | Proposed restricted `R[n]/start/duration`, e.g. `R3/2025-01-01T00:00:00Z/PT1H` | Preserve repeat count separately from RRULE COUNT. Distinguish calendar months from elapsed seconds. Defer count-to-instant mapping and other forms until reviewed against the chosen edition. |
| Business calendars | Typed `Adjust(date, convention, calendarRef)` and `Shift(date, n, calendarRef)` | Bind immutable holiday data. Define open-day union/intersection explicitly. Keep sessions and logical dates distinct. |

For Control-M, AutoSys and IBM Workload Scheduler, collect versioned public
examples and review licensing before writing grammars. Reject unsupported
identifiers. Guessing a vendor's syntax from cron would silently change dates.
