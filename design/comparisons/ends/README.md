# Event ends and overlap in other implementations

`mise run compare-ends` gives the same events and windows to three calendar
libraries and compares their occurrences with the hand-derived cases in
[duration_cases.rs](../../duration_cases.rs) and with generated events. The RFC
and [the profile](../../../docs/rfc5545.md#event-ends-and-durations) decide what
is right, not the majority. `DIFFERENCES` in `duration_cases.rs` pins every
answer that differs, so a new version of a library or of its zone data has to be
looked at again.

| Implementation | Its recurrence rules and zones | Zone data |
|---|---|---|
| ical-rs 0.7.3, `IcalRecurTimeline::expand` | its own rules in Rust, zones from jiff's transitions | 2026f, bundled |
| ical4j 4.5.2, `calculateRecurrenceSet` | its own, zones from VTIMEZONE definitions | 2026e, bundled. The JDK's data is not used |
| libical 4.0.9, `icalcomponent_foreach_recurrence` | its own, both in C | 2026f, built in |

The programs run by hand. CI checks only the formatting of the ical-rs program and
compiles none of them.

The compared cases lie between 2011 and 2025. No answer differs because of the
zone data.

No two of them share a recurrence or time zone library. ical-rs takes the
transitions of a zone from jiff, which Occura uses too, so its agreement on
those is no independent evidence. The other two do not use jiff. Neither Occura
nor its model is used by any of the programs here.

Each program reads one case per line of standard input: `START STOP|LINES`, with
the window in Unix seconds and `\n` between the lines of the event. It prints its
versions on the first line, then for each case the start and end of each
occurrence in Unix seconds, or as dates after a `D`. An answer that begins with
`!` is a refusal.

## Sources of the rules

| Rule of the profile | Source | Kind |
|---|---|---|
| A missing label takes the offset before the gap, a repeated one is its first occurrence | RFC 5545 §3.3.5 | RFC for written values |
| The same for a computed end, unless the policy of the plan names one instant | §3.3.5 speaks of DATE-TIME values only | Choice |
| Weeks and days are nominal, hours, minutes and seconds are exact, and days are added first | §3.3.6 | RFC |
| Days are added to the clock reading of the start, also after a gap | §3.3.5: 02:30 "indicates" 03:30 EDT | Choice |
| Leap seconds do not count | §3.3.6 | RFC |
| DTEND is not part of the event | §3.6.1 | RFC |
| No DTEND or DURATION: one day for a DATE, zero for a DATE-TIME | §3.6.1 | RFC |
| DTEND and DURATION exclude each other | §3.6.1 | RFC |
| DTEND has the value type of DTSTART and is later | §3.8.2.2 | RFC |
| DURATION is positive, and only days or weeks for a DATE | §3.8.2.5, §3.6.1 | RFC |
| DTEND gives every member the same exact duration, DURATION the same nominal one, RDATE members included | §3.8.5.3 | RFC |
| DTEND of a DATE event is a number of days | §3.8.5.3 says "exact" without mentioning DATE | Choice |
| Equal starts are one occurrence | §3.8.5.3 | RFC for a fragment |
| DATE events become instants, and two dates with one midnight instant are one occurrence | none | Choice |

The errata were read on 2026-12-24. No verified erratum changes §3.3.5, §3.3.6,
§3.8.2.2 or §3.8.2.5. [6109](https://www.rfc-editor.org/errata/eid6109) rewords a
remark about long all-day events in §3.6.1, and
[3883](https://www.rfc-editor.org/errata/eid3883) corrects an example in
§3.8.5.3. Neither changes a rule in the table.

RFC 5545 has no overlap query. RFC 4791 §9.9 has one for VEVENT, for a range from
`start` up to but not including `end`. Nothing else of CalDAV is used.

| Row of RFC 4791 §9.9 | Condition | Profile, window a to b |
|---|---|---|
| DTEND | `start < DTEND AND end > DTSTART` | the same: e > a and s < b |
| DURATION above zero | `start < DTSTART+DURATION AND end > DTSTART` | the same |
| DURATION of zero | `start <= DTSTART AND end > DTSTART` | the same: s ≥ a and s < b. A written zero is refused, but the maximum can give a zero length |
| Neither, DATE-TIME | `start <= DTSTART AND end > DTSTART` | the same |
| Neither, DATE | `start < DTSTART+P1D AND end > DTSTART` | the same, with midnight in the projection zone |

`end` must be later than `start` there. The profile accepts an empty window and
answers that nothing intersects it, which is a Choice.

## Differences

*Bug* means that the answer contradicts the RFC. *Choice* means that the RFC
allows both and the profile documents ours. *Accepts invalid input* means that
the RFC forbids the event and the profile refuses it. No difference points to a fault in
the profile. Times are in New York unless stated.

**ical-rs**

| Smallest input | Profile | ical-rs | Kind |
|---|---|---|---|
| Daily from March 9 02:30, COUNT=3 | March 9, 10 and 11 | March 9, 11 and 12. It skips a generated start in a gap, and COUNT goes on to the next. DTSTART itself is kept, but it spends no COUNT if it is in the gap | Bug, by verified erratum 4271. §3.3.10 contradicts itself without it. See [the profile](../../../docs/rfc5545.md#which-clock-reading-counts) |
| May 17, 2024 09:00Z, `FREQ=YEARLY;BYWEEKNO=20;COUNT=2` | May 17, 2024 and May 16, 2025 | May 17 and 18, 2024: each day of the week | Choice, [as documented](../../../docs/rfc5545.md#which-day-does-a-week-number-select) |
| Start 12:00Z with `DURATION:-PT1H`, or with DTEND 11:00Z | refused | 11:00Z to 12:00Z. It swaps start and end | Accepts invalid input, §3.8.2.5 and §3.8.2.2 |

**ical4j**

| Smallest input | Profile | ical4j | Kind |
|---|---|---|---|
| March 9 12:00, P1DT2H | March 10 18:00Z: noon the next day and two hours | 19:00Z. If a time part follows the days, even `T0H`, the whole length counts as elapsed: 26 hours here. P2D, P1W and PT24H are right | Bug, §3.3.6 |
| Daily from March 10 02:30, COUNT=2: the second one | March 11 02:30, 06:30Z | 03:30, 07:30Z. It keeps the clock reading that DTSTART moved to | Bug, §3.3.5 and §3.3.10 |
| Window 09:00Z to 09:00Z, event 09:00Z with or without a length | nothing | the event | Choice |
| Start 12:00Z with `DURATION:-PT1H`, or with DTEND 11:00Z | refused | an end before the start | Accepts invalid input, §3.8.2.5 and §3.8.2.2 |

**libical**

| Smallest input | Profile | libical | Kind |
|---|---|---|---|
| November 3 00:30, PT2H | 06:30Z, the second 01:30 | 05:30Z, the first, after one elapsed hour | Bug, §3.3.6 |
| The same through a day: November 2 00:30, P1DT2H | November 3 06:30Z | 05:30Z | The same bug |
| The same from the first 01:30 on November 3, PT1H | ends 06:30Z | ends 05:30Z, at its start | The same bug |
| RDATE;TZID=America/New_York:20240601T120000 | starts 16:00Z | 12:00Z. `icalproperty_get_rdate` ignores TZID | Bug, §3.3.5 form 3 |
| Daily at 12:00, P1D, window November 3 16:30Z to 16:40Z | the occurrence from November 2 16:00Z to November 3 17:00Z | nothing. It searches from 24 hours before the window and the day has 25 | Bug, RFC 4791 §9.9 |
| Start 09:00Z without an end, window 09:00Z to 10:00Z | included | nothing | Bug, RFC 4791 §9.9 |
| The same, window 09:00Z to 09:00Z | nothing | included | Choice |
| January 15 12:00Z, `FREQ=YEARLY;BYMONTHDAY=15` | the 15th of each month | January 15 of each year | Bug, table of §3.3.10: BYMONTHDAY expands a yearly rule. libical takes the month from DTSTART |
| Start 12:00Z with `DURATION:-PT1H`, or with DTEND 11:00Z | refused | an end before the start | Accepts invalid input, §3.8.2.5 and §3.8.2.2 |

libical 4.0.5 also resolved labels in a gap and an overlap by the other offset.
4.0.9 no longer does.

**ical-rs and libical**

| Smallest input | Profile | Both | Kind |
|---|---|---|---|
| Start March 10 02:30, P1D | March 11 03:30, 07:30Z | March 11 02:30, 06:30Z | Choice: they add the day to the written label |

All three give three occurrences for the DATE event of December 29, 2011 in Apia
with `FREQ=DAILY;COUNT=3`, one of them on December 30, which did not occur there.
They keep dates and never project them. The profile projects dates to instants,
where December 30 and 31 start at the same one. This is a Choice.

## A dense rule with COUNT

`DTSTART:20000101T000000Z` with `FREQ=SECONDLY;COUNT=1000000000`, a length of one
second and a window of two seconds on June 3, 2024. This was run by hand on
December 24, 2026, one program at a time, on a Linux machine with 4 cores of a
2.1 GHz Xeon and 15 GiB of memory. It is not part of the task, because the result
depends on the machine.

| Implementation | Result |
|---|---|
| ical-rs | the right answer after 45 seconds |
| libical | the right answer after 184 seconds |
| ical4j | no answer. It ends with `OutOfMemoryError` after 30 seconds, with the default heap |

Without COUNT each of them answers at once: `dense-rule-in-progress` in
`COMPARED`.

## Not compared

* Windows for DATE events other than wide ones, floating times, DST policies
  other than the default, made-up zones, and years outside the 2000s. The
  programs take UTC windows and have one policy.
* Hourly rules in a zone. The programs disagree about their starts at a change.
  Starts are the subject of the [other comparisons](../../../docs/testing.md).
* Deviations that [the plan](../../calendar.md#outside-implementations) records
  for these libraries on input that has no place in a fragment: overrides
  (libical applies none, ical4j reads THISANDFUTURE as one instance), free/busy
  components, RSCALE and SKIP, and a VTIMEZONE in the file.
* Paging, limits and fault names, which are ours alone.
* Google Calendar, Outlook and Apple Calendar. They are hosted or closed and were
  not checked.
