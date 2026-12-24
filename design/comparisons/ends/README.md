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
| libical 4.0.5, `icalcomponent_foreach_recurrence` | its own, both in C | tzdata 2026c, built in |
| ical4j 4.5.2, `calculateRecurrenceSet` | its own, zones from VTIMEZONE definitions | 2026e, bundled. The JDK's data is not used |
| recurring-ical-events 3.10.3, `between` | python-dateutil 2.9.0.post0, zones by `zoneinfo` | tzdata 2026.6, the Python package |

The compared cases lie between 2011 and 2024. No answer differs because of the
zone data.

No two of them share a recurrence or time zone library. Occura and its model are
not used by any of the programs here.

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
allows both and the profile documents ours. No difference points to a fault in
the profile. Times are in New York unless stated.

**libical**

| Smallest input | Profile | libical | Kind |
|---|---|---|---|
| DTSTART or DTEND March 10, 2024 02:30 | 07:30Z | 06:30Z, by the offset after the gap | Bug, §3.3.5 |
| DTSTART November 3 01:30 | 05:30Z, the first | 06:30Z, the second | Bug, §3.3.5 |
| March 9 02:30, P1D: the end is computed and falls in the gap. Also London March 30 01:30 and Lord Howe October 5 02:15 | 07:30Z | 06:30Z, by the offset after the gap | Choice: §3.3.5 speaks of written values |
| November 2 01:30, P1D: the end is computed and repeated. Also London October 26 01:30 and Lord Howe April 6 01:45 | 05:30Z, the first | 06:30Z, the second | Choice, as above |
| Apia, December 29, 2011 23:00, P1D | ends December 31 09:00Z | ends at its start, by the offset after the gap | Choice, as above |
| RDATE;TZID=America/New_York:20240601T120000 | starts 16:00Z | 12:00Z. `icalproperty_get_rdate` ignores TZID | Bug, §3.3.5 form 3 |
| Daily at 12:00, P1D, window November 3 16:30Z to 16:40Z | the occurrence from November 2 16:00Z to November 3 17:00Z | nothing. It searches from 24 hours before the window and the day has 25 | Bug, RFC 4791 §9.9 |
| Start 09:00Z without an end, window 09:00Z to 10:00Z | included | nothing | Bug, RFC 4791 §9.9 |
| The same, window 09:00Z to 09:00Z | nothing | included | Choice |

**ical4j**

| Smallest input | Profile | ical4j | Kind |
|---|---|---|---|
| March 9 12:00, P1DT2H | March 10 18:00Z: noon the next day and two hours | 19:00Z. A length with hours counts as 26 elapsed hours | Bug, §3.3.6 |
| Window 09:00Z to 09:00Z, event 09:00Z with or without a length | nothing | the event | Choice |

**recurring-ical-events** adds every length on the wall clock.

| Smallest input | Profile | recurring-ical-events | Kind |
|---|---|---|---|
| March 9 12:00, PT24H | March 10 17:00Z | 16:00Z, 23 elapsed hours | Bug, §3.3.6 |
| Daily from March 8 12:00, DTEND March 9 12:00: the second one | 24 hours | 23 hours | Bug, §3.8.5.3 |
| November 3 00:30, PT2H | 06:30Z | 07:30Z, three elapsed hours | Bug, §3.3.6 |
| Daily at 12:00, P1D, window November 3 16:30Z to 16:40Z | the occurrence in progress | nothing | Bug, RFC 4791 §9.9 |
| Start March 10 02:30, P1D | March 11 03:30, 07:30Z | March 11 02:30, 06:30Z | Choice: it adds the day to the written label |
| Window 09:00Z to 09:00Z, event 09:00Z with or without a length | nothing | the event | Choice |

All three give three occurrences for the DATE event of December 29, 2011 in Apia
with `FREQ=DAILY;COUNT=3`, one of them on December 30, which did not occur there.
They keep dates and never project them. The profile projects dates to instants,
where December 29 and 30 start at the same one. This is a Choice.

## Not compared

* Windows for DATE events other than wide ones, floating times, DST policies
  other than the default, made-up zones, and years outside the 2000s. The
  programs take UTC windows and have one policy.
* Hourly rules in a zone. The programs disagree about their starts at a change.
  libical also loses the phase of an `INTERVAL` without COUNT when it seeks to a
  late window: hourly with `INTERVAL=7` from February 29, 2024 12:00Z has an
  occurrence on March 9 at 02:00Z there, 206 hours later. Starts are the subject
  of the [other comparisons](../../../docs/testing.md).
* Paging, limits and fault names, which are ours alone.
* Google Calendar, Outlook and Apple Calendar. They are hosted or closed and were
  not checked.
