# Research record for the calendar plan

The evidence behind [the plan](calendar.md), gathered on 2026-12-24. It says
what was read, what was installed and run, and what was observed. Nothing
here is a claim about Occura. Statements about products come from documents
and were not tested against a product.

## Method

* RFC texts and errata were fetched from rfc-editor.org and drafts from
  datatracker.ietf.org. Sections quoted in the plan were read in the source.
  [What was not read](#not-read-or-not-verified) is listed at the end.
* Libraries were installed from their package registries at the latest
  release and run on small `.ics` files and API calls, one process per case
  with a 20-second limit. Expected values were derived by hand from the
  RFCs. Cases without one defensible answer have no verdict.
* Lineage was judged from dependency lists, file headers, comments and a
  search for the names of dateutil's mask tables. It was not a comparison of
  whole sources.
* Licences were read in each archive. That is a reading and not legal advice.

## Standards

### What updates RFC 5545

RFC 5546, 6868, 7529, 7953, 7986, 9073, 9074, 9253 and 10051. Only RFC 7529
changes RRULE. RFC 10051 ("Task Extensions to iCalendar", October 2026) has
no text on recurrence. Its §11.1 lets a VTODO have DURATION without DTSTART.
RFC 7809 updates RFC 4791 and allows a TZID without a VTIMEZONE only over
CalDAV with a negotiated capability.

### Errata on RFC 5545

39 records: 22 verified, 4 held, 2 reported, 11 rejected. None touches
RECURRENCE-ID (§3.8.4.4), RANGE (§3.2.13), DURATION (§3.3.6), DTEND
(§3.8.2.2), §5 or the alarm rules. Those that matter here:

| Erratum | Status | Effect |
|---|---|---|
| 4271 | Verified | A nonexistent local time is not dropped. It is resolved by §3.3.5 |
| 1913, 3779, 3747, 4414 | Verified | Corrections to the BYDAY and UNTIL text of §3.3.10 |
| 3740 | Verified | An example VTIMEZONE was replaced because it did not cover the event |
| 2527 | Verified | An RDATE example lost a comma at a fold. A fold never implies a separator |
| 6109 | Verified | Rewords a remark on all-day events over several dates |
| 5505 | Held | A TZID parameter should be allowed to be quoted |
| 4626 | Held | DUE must be later than DTSTART |
| 6316 | Reported | EXDATE should have the value type of DTSTART. It asks whether a DATE EXDATE removes every instance of that day |
| 8398 | Reported | EXDATE belongs in STANDARD and DAYLIGHT |
| 5920 | Rejected | The "Friday the 13th" example of §3.8.5.3 has an unsynchronized start. The verifier agrees |

RFC 7529 and RFC 7809 have no errata. RFC 4791 has verified errata 4162 and
4163 on the free/busy example of §7.10.1, and rejected erratum 4152, which
confirms that a time-range match selects the whole resource.

### Where RFC 5545 is silent

* It never says that an override replaces its instance, what the override
  inherits, or what a RECURRENCE-ID that matches no instance means. The key
  (UID, RECURRENCE-ID, then SEQUENCE, then DTSTAMP) is in RFC 5546 §2.1.5.
  "Master" and "overridden" components, overrides without a master and the
  rule for a window are in RFC 4791 §4.1, §7.6, §9.6.6 and §9.9.
* RANGE=THISANDFUTURE: later instances move "by the same time difference"
  and take "this same duration". Later instances "defined in separate
  components are not impacted". Not stated: whether the difference is exact
  or in wall-clock time across an offset change, two overlapping ranges, and
  EXDATE or RDATE inside a range.
* RECURRENCE-ID must have the value type of DTSTART and be local if and only
  if DTSTART is. A UTC key against a zoned start satisfies both.
* No rule requires RDATE or EXDATE to have the value type of DTSTART.
* STATUS:CANCELLED has no meaning for the recurrence set. RFC 4791 §7.10
  maps it to free time.
* A PERIOD RDATE's own length wins by §5 item 2, a recommended practice with
  a lower-case "should".
* VTIMEZONE: the offset is that of the observance with "the last onset
  before the time in question". Nothing is said about times before the first
  onset, or about a TZOFFSETFROM that disagrees with the previous
  TZOFFSETTO. §3.2.19 makes the embedded definition the authority. RFC 7809
  §3.1.3 records that clients ignore it.
* Alarms: no sentence says that a relative trigger fires for each instance.
  A DATE event triggers at midnight in "the user's configured time zone".

### RFC 4791 §9.9

The conditions for VEVENT, with `start` and `end` for the window:

| DTEND | DURATION | Condition |
|---|---|---|
| yes | | `start < DTEND AND end > DTSTART` |
| | longer than zero | `start < DTSTART+DURATION AND end > DTSTART` |
| | zero | `start <= DTSTART AND end > DTSTART` |
| | none, timed | `start <= DTSTART AND end > DTSTART` |
| | none, DATE | `start < DTSTART+P1D AND end > DTSTART` |

The boundaries are not uniform across components: VFREEBUSY uses
`start <= DTEND`, a VTODO with only DUE matches after `start` up to and
including `end`, and an undated VTODO matches every window. `expand`
(§9.6.5) returns instances "whose scheduled time intersect" the window, by
their current time. `limit-recurrence-set` (§9.6.6) also counts the original
time. §7.10: events without TRANSP or with OPAQUE count; CANCELLED is free,
TENTATIVE is busy-tentative; periods of one type "SHOULD" be merged, and
periods of different types "MAY overlap".

### RFC 7529

The order is BYMONTH, the month skip, BYWEEKNO, BYYEARDAY, BYMONTHDAY, the
day skip, BYDAY, the clock parts, BYSETPOS, COUNT, UNTIL. SKIP needs RSCALE,
and `RSCALE=GREGORIAN` is how a Gregorian rule gets it. The expansion
procedure is not normative. The RFC has four example tables. One is
Gregorian: `DTSTART;VALUE=DATE:20120229` with
`RSCALE=GREGORIAN;FREQ=YEARLY;SKIP=FORWARD` gives 20120229, 20130301,
20140301, 20150301, 20160229, 20170301. None covers BACKWARD, a negative
BYMONTHDAY, BYSETPOS or a time of day.

### RFC 7953

"Monday, 6th November 2011" in its examples is a Sunday. The meeting of
Appendix B is dated 6 November while the request is for 24 October. Every
AVAILABLE start is a Sunday under `BYDAY=MO,TU,WE,TH,FR`. §4 and §5 give
different results for partial overlaps. §5 calls itself "an example
procedure". There are no errata for any of this.

### JSCalendar

RFC 8984 is in force. draft-ietf-calext-jscalendarbis-25 of 2026-12-01
("JSCalendar 2.0") obsoletes it and waits for approval. It replaces the
`recurrenceRules` list with one `recurrenceRule` and drops
`excludedRecurrenceRules`. RFC 8984 §4.3.3.1 reads an ordinal `byDay` under
`yearly` as within the year even with `byMonth`, so a second Sunday of March
matches nothing; the draft corrects it. Both say of durations that they
"match the iCalendar DURATION value type". Neither has an equivalent of
RANGE: the draft and JMAP Calendars split the series instead.
draft-ietf-jmap-calendars-36 uses a window that is open at both ends in a
local zone, so a zero-length event at the window's start matches in CalDAV
and not in JMAP.

## Implementations tried

Versions are those installed. *Kind*: R for a rule expander, E for an event
expander with lengths and overrides, P for a parser.

| Library | Version | Licence | Kind | Rule engine |
|---|---|---|---|---|
| python-dateutil | 4.0.0 | Apache-2.0 or BSD-3-Clause | R | Own |
| recurring-ical-events | 3.10.3 | LGPL-3.0-or-later | E | dateutil |
| ical (PyPI) | 14.4.0 | Apache-2.0 | E | dateutil |
| icalevents | 0.3.2 | MIT | E | dateutil |
| khal | 0.14.1 | MIT | E | dateutil |
| icalendar (PyPI) | 7.3.3 | BSD-2-Clause | P | dateutil for VTIMEZONE |
| ical.js | 2.2.1 | MPL-2.0 | E | Own |
| ical-expander, @gjsify/recurrence | 3.2.0, 0.64.74 | MIT | E | ical.js |
| rrule (npm) | 2.8.1 | BSD-3-Clause | R | Own, dateutil's masks |
| rrule-temporal | 2.3.2 | MIT | R with RSCALE | Own |
| node-ical, @zoobzio/time | 0.27.7, 0.1.19 | Apache-2.0, MIT | E, JSCalendar | rrule-temporal |
| @sdxc/icalendar, @sdxc/jscalendar | 2026.12.22 | MIT | E, JSCalendar | Own |
| icalendar-events, @procedures/ics, @rrulenet/recurrence, rrule-ts, rschedule | 1.3.1, 0.75.1, 0.2.5, 0.3.0, 1.5.0 | MIT, Unlicense | E or R | Own |
| rrule (crate), rrule2, recurrence, rrule-rust | 0.14.0, 0.15.0, 3.1.3 | MIT or Apache-2.0 | R | rrule crate, "inspired by" dateutil and rrule.js |
| icalendar (crate), calcard, calcard-next, caldata | 0.17.18, 0.3.14, 4.0.0, 0.19.1 | MIT or Apache-2.0 | P or E | rrule crate, by dependency or copied source |
| ical-rs | 0.7.3 | MIT or Apache-2.0 | E | Own |
| kernoid-pim, icalkit, occur, davbay, ical_rust | 0.9.1, 0.1.0, 0.2.1, 0.1.0, 0.8.12 | MIT or Apache-2.0 | E or R | Own |
| laravel-rust-vobject-core | 0.3.0 | MIT and BSD-3-Clause | E, free/busy | A port of sabre/vobject |
| ical4j | 4.5.2 | BSD-3-Clause | E, free/busy | Own |
| biweekly, google-rfc-2445 | 0.6.8, 20110304 | BSD-2-Clause, Apache-2.0 | R | google-rfc-2445 |
| lib-recur | 0.17.1 | Apache-2.0 | R with RSCALE | Own |
| rrule-go, go-ical, php-rrule, recurr | 1.8.2, a50ced66, 3.0.0, 5.0.3 | MIT | R | Ports of dateutil or rrule.js |
| gocal | 0.9.1 | MIT | E | Own |
| libical | 3.0.20 and 4.0.9 | LGPL-2.1-only or MPL-2.0 | R with lengths and RSCALE | Own |
| sabre/vobject | 5.0.0 | BSD-3-Clause | E, free/busy | Own |
| Ical.Net | 5.2.4 | MIT | E, free/busy | Own |
| ice_cube, icalendar (Ruby) | 0.18.0, 2.14.0 | MIT, BSD-2-Clause | R, P | Own |
| shipmonk/rrule, jscalendar (Ruby) | 1.0.0, 0.2.1 | MIT | R with SKIP, JSCalendar | Own |

### Observed results

Times are UTC. The zone is America/New_York.

**A length from DTEND.** `DTSTART` 2024-03-08 12:00, daily, DTEND one day
later at 12:00. By §3.8.5.3 the instance of March 9 lasts 24 exact hours and
ends on March 10 at 17:00.

| Result | Libraries |
|---|---|
| 17:00, as the RFC says | ical4j, Ical.Net, libical 3 and 4, ice_cube, node-ical, @sdxc/icalendar, icalendar-events, calcard-next, ical-rs, kernoid-pim |
| 16:00 | recurring-ical-events, ical, icalevents, ical.js, ical-expander, @gjsify/recurrence, rschedule, sabre/vobject, gocal |

**A length from `DURATION:P1D`.** The same instance ends at 16:00.

| Result | Libraries |
|---|---|
| 16:00, as the RFC says | ical4j, Ical.Net, libical 4, gocal, sabre/vobject's iterator, node-ical, @sdxc/icalendar, icalendar-events, calcard-next, ical-rs, kernoid-pim |
| 17:00 | libical 3, sabre/vobject `expand()`, khal, calcard, caldata, laravel-rust-vobject-core, davbay, ical_rust |

**A start in a gap.** `DTSTART` 2024-03-10 02:30, daily. By §3.3.5 and
erratum 4271 the instant is 07:30.

| Result | Libraries |
|---|---|
| 07:30 | khal, @sdxc/icalendar, calcard-next, kernoid-pim, dateutil, rrule.js, the rrule crate, occur, libical 4, lib-recur, Ical.Net |
| Skipped, and COUNT refilled | node-ical, rrule-temporal, icalkit, @zoobzio/time |
| 07:30 for DTSTART, without spending COUNT. Generated starts in a gap are skipped. Found by a later check: the trial listed it as skipped | ical-rs |
| 06:30 | ical.js and what is built on it, icalevents, rrule-go, google-rfc-2445, biweekly |
| 07:30, and 03:30 kept on the next day | ical4j, sabre/vobject, libical 3, ice_cube |

**RANGE=THISANDFUTURE**, with a shift of one hour, a new length and a later
single override.

| Result | Libraries |
|---|---|
| Later instances shifted, new length, later override untouched | recurring-ical-events, ical.js, ical-expander, @gjsify/recurrence, calcard-next, ical-rs |
| Read as one instance | ical4j, sabre/vobject, gocal, ical, icalevents, node-ical, @sdxc/icalendar, icalendar-events, kernoid-pim, caldata, davbay, ical_rust, laravel-rust-vobject-core |
| Both the original and the moved instance returned | Ical.Net |
| Not applied at all | libical, which has no overrides |

**Other override cases.**

* An override with STATUS:CANCELLED is still returned by most libraries
  that apply overrides. gjsify, icalendar-events, davbay and occur remove
  it.
* A RECURRENCE-ID that matches no instance is added as an extra instance by
  most, hidden by ical.js, ical-expander and icalkit, and an error in occur.
* An EXDATE on the original time of an overridden instance: of 25 libraries
  tried, 19 keep the override. The others drop it or fail.
* Ical.Net and `ical` do not match a UTC RECURRENCE-ID to a zoned start and
  return the instance twice.

**Zones.** For a TZID that is an IANA name with a different definition in
the file, the file wins in ical4j, libical, biweekly, ical.js,
@gjsify/recurrence and @sdxc/icalendar. The IANA data wins in the others. A
TZID with its own definition and no IANA name is read as UTC or floating,
without an error, by sabre/vobject, gocal, ice_cube, icalevents,
ical-expander, node-ical, calcard, calcard-next and caldata.

**Rules.** `FREQ=YEARLY;BYWEEKNO=20` without BYDAY gives one day a year in
ical4j, Ical.Net, libical 4, lib-recur, sabre/vobject, shipmonk, node-ical,
rrule-temporal and @rrulenet, and all seven days in the dateutil,
google-rfc-2445 and rrule-crate lineages, @sdxc/icalendar, ical-rs,
kernoid-pim and occur. RSCALE and SKIP: libical 4 matched every example of
RFC 7529 that was tried. ical4j ignores SKIP on monthly rules and returns
wrong dates for Chinese, Hebrew and Ethiopic rules without an error.

**Robustness.**

* `FREQ=SECONDLY;COUNT=1000000000` with a window decades later: past 20
  seconds in 23 libraries, among them dateutil, ical.js, the rrule crate,
  ical4j, Ical.Net and libical. gocal, davbay, ical-expander and
  @procedures/ics returned nothing without an error. @rrulenet answered in
  0.06 seconds and lib-recur in 7.8.
* 100,000 nested components: the Rust `icalendar` crate aborts with a stack
  overflow.
* A line of 10 MB takes libical 17 seconds.
* With the host zone set to Asia/Tokyo, rrule.js changed 35 of 48 answers.
* Two Rust libraries built into one binary read the system's zone files
  after Cargo unified their features. Built alone they use bundled data.

## Corpora

Archives were fetched from codeload.github.com at these commits.

| Repository | Commit | Licence | Contents |
|---|---|---|---|
| apple/ccs-caldavtester | bed21e5924275552c1561febc8203a9f194cf737 | Apache-2.0 | 1,975 `.ics` files |
| apple/ccs-calendarserver | 13c706b985fb728b9aab42dc0fef85aae21921c3 | Apache-2.0 | Override and free/busy tests with expected values |
| sabre-io/vobject | tag 4.2.2 | BSD-3-Clause | 107 recurrence tests, 27 free/busy |
| dateutil/dateutil | b06a4e661a5439e7214497413363c81686d8e1e0 | BSD-3-Clause | 570 rule tests |
| ical-org/ical.net | b165f8b9d121be5a5588bacbe04ecf63a5933dbf | MIT, except `contrib/libical` | 92 rule vectors |
| dmfs/lib-recur | 5ba0c83529d47e8020fa3b6411689841edca6242 | Apache-2.0 | 566 rule cases, 16 with Gregorian SKIP |
| libical/libical | 65c91dfccac4fe4cd3812809d88a56dc2e81a645 | LGPL-2.1-only or MPL-2.0. `zoneinfo/` is CC0-1.0 | 170 rule and 57 RSCALE vectors, 597 VTIMEZONE files |
| kewisch/ical.js | e6b2e61930d819ff72a7e5b399d52c8b92131106 | MPL-2.0 | 157 rule cases, 21 files with jCal |
| niccokunzmann/python-recurring-ical-events | 122bb847344698afd961c89462f936e0d0b0853e | LGPL-3.0-or-later | 106 calendars with override scenarios |
| jens-maus/node-ical | b6fc8624a85442491072685269a85d751d9e7300 | Apache-2.0 | 57 files from real products |

The OSS-Fuzz corpus of libical has 8,218 inputs and states no licence. KDE's
kcalendarcore has 145 files with expected results and no licence tag on the
data. Radicale and DAVx5 are GPL-3.0 and Nextcloud is AGPL-3.0. No corpus of
whole-event interoperability from CalConnect was found.

## Product documents

* Microsoft, [MS-STANOICAL] "Outlook iCalendar Standards Support", version
  of 2024-08-20, and [MS-OXCICAL] "iCalendar to Appointment Object
  Conversion Algorithm", version of 2025-05-20. The sections cited in the
  plan were read. The two documents disagree on BYHOUR and BYMINUTE, a
  missing DTEND, the TZID of RECURRENCE-ID and DATE-TIME alarm triggers.
  MS-OXCICAL attributes the month-end rule to MS-OXOCAL, where the sentence
  was not found.
* Google: the Calendar API guide to recurring events, the Events reference
  and the CalDAV guide. No statement was found on RANGE, RSCALE or
  unsupported rule parts, and none on how an edit of "this and following"
  is stored.
* Apple: the EventKit reference for `EKRecurrenceRule`. No document was
  found on how Calendar imports a file.

## Not read or not verified

* RFC 9073: headings and a search only. RFC 5546 §3.4 and §3.5. RFC 6047 and
  RFC 6638 beyond the sections on identity and transparency. RFC 6321, RFC
  7265 and RFC 7986 beyond their relation to the model. ISO 8601-2 was not
  obtained.
* RFC 5545 §3.3.10 beyond the paragraphs on UNTIL, COUNT and invalid
  instances, which the existing profile already covers.
* Whether each erratum's page agrees with the errata list as fetched.
* Free/busy generation was run in sabre/vobject, ical4j and Ical.Net only.
  libical's was read and not run.
* ical4android was not on Maven Central and was not examined. Ical.Net 6
  is a prerelease and was not tried.
* The robustness cases were run once.
