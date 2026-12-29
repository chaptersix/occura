# Reading calendar files

**Specified and implemented.** The feature `ical` of the development version
reads the octets of a file with `Stream::read` and builds the series of a row with
`Event::compile`, or with `Event::compile_with` in [the zones that the file
defines](#zones-from-a-vtimezone). No released version reads a calendar file.

This is the profile of the format `ical`, which `versions()` of the [host
API](host.md#versions) reports as `icalendar-v1`: which text is
read, which components form a series, and which error each fault gives. It was
written from RFC 5545 and its errata, RFC 4791, 5546, 6868, 7986, 9073, 9074,
9253 and 10051, as read on 2026-12-24.

The reader adds no meaning of its own. What a component denotes is defined
elsewhere, and this page refers to it:

* rules, RDATE, EXDATE and time bases: [the fragment profile](rfc5545.md#what-does-the-fragment-parser-accept),
* DTEND, DURATION and lengths: [event ends and durations](rfc5545.md#event-ends-and-durations),
* RECURRENCE-ID and what an override does: [overrides](rfc5545.md#overrides),
* queries: [the engine contract](engine.md#a-series-and-its-overrides).

Where one of those changes what it accepts, the reader follows it.

Each rule has a basis: **RFC** with a section, of RFC 5545 unless another is
named, or **Choice**. The RFC says what a file must look like. It seldom says
what a reader does with a file that does not. A Choice has a number, an
alternative and [an example where the two differ](#choices).

## Scope

*Read* means that the value is used. *Skipped* means that it has no effect on
any answer. *Refused* means an error.

### Productions

| Production | Section | Status |
|---|---|---|
| `contentline`, `name`, `iana-token`, `x-name`, `vendorid` | §3.1 | Read. `vendorid` is not told apart from the rest of a name, since both have the same characters |
| `param`, `param-name`, `param-value`, `paramtext`, `quoted-string`, `SAFE-CHAR`, `QSAFE-CHAR` | §3.1 | Read on a property that is read. Not examined on one that is skipped |
| `value`, `VALUE-CHAR` | §3.1 | The same |
| `NON-US-ASCII`, `CONTROL` | §3.1 | Read, see [content lines](#content-lines) |
| Folding | §3.1 | Read, on octets |
| Lists and structured values | §3.1.1, §3.1.2 | Commas are read in RDATE and EXDATE. Semicolons only in RRULE |
| Binary content | §3.1.3 | Skipped with its property |
| Character set | §3.1.4, §6 | UTF-8 only |
| `icalparameter` | §3.2 | See [parameters](#parameters-by-name) |
| `^` escapes | RFC 6868 §3 | Read in TZID, VALUE and RANGE |
| `icalstream`, `icalobject` | §3.4 | Read. Several objects in one stream are allowed |
| `icalbody`, `calprops` | §3.6 | Read. See [calendar properties](#calendar-properties) |
| `component`, `iana-comp`, `x-comp` | §3.6 | See [components](#components-by-name) |

### Value types

| Type | Section | Status |
|---|---|---|
| DATE, DATE-TIME | §3.3.4, §3.3.5 | Read |
| DURATION | §3.3.6 | Read |
| RECUR | §3.3.10 | Read |
| INTEGER | §3.3.8 | Read in SEQUENCE |
| TEXT, with its escapes | §3.3.11 | Read in UID. STATUS, VERSION, CALSCALE and METHOD are compared or given without decoding, since their values have no escapes |
| PERIOD | §3.3.9 | Handed to the fragment profile, by [its rules for periods](rfc5545.md#rdate-with-periods) |
| BINARY, BOOLEAN, CAL-ADDRESS, FLOAT, TIME, URI, UTC-OFFSET | §3.3.1 to §3.3.3, §3.3.7, §3.3.12 to §3.3.14 | Skipped with their properties. No property that is read has one, except [in a VTIMEZONE](#reading-a-definition): UTC-OFFSET in TZOFFSETFROM and TZOFFSETTO |

### Parameters by name

| Parameter | Status |
|---|---|
| VALUE | Read on every property that is read. §3.2.20 |
| TZID | Read on DTSTART, DTEND, DUE, RECURRENCE-ID, RDATE and EXDATE. §3.2.19 |
| RANGE | Read on RECURRENCE-ID. §3.2.13 |
| ALTREP, CN, CUTYPE, DELEGATED-FROM, DELEGATED-TO, DIR, ENCODING, FMTTYPE, FBTYPE, LANGUAGE, MEMBER, PARTSTAT, RELATED, RELTYPE, ROLE, RSVP, SENT-BY | Skipped |
| Any other, X- parameters included | Skipped. RFC, §3.2: "Applications MUST ignore x-param and iana-param values they don't recognize" |
| TZID or RANGE on any other property that is read | Skipped |

A skipped parameter must still have [the syntax of one](#parameters), because
the value of the property comes after it.

### Components by name

| Component | Status |
|---|---|
| VCALENDAR | Read. §3.4 |
| VEVENT, VTODO, VJOURNAL directly in a VCALENDAR | Read. §3.6.1 to §3.6.3 |
| VTIMEZONE, with STANDARD and DAYLIGHT | Skipped in the default mode. A TZID is resolved [by its name](#zones-and-daylight-saving-time). In [the two other modes](#zones-from-a-vtimezone) it can define a zone. §3.6.5 |
| VFREEBUSY | Skipped. It holds periods and no rule. §3.6.4 |
| VALARM | Skipped. The RFC does not say that a trigger fires for each instance. §3.6.6 |
| VAVAILABILITY, PARTICIPANT, VLOCATION, VRESOURCE, VSTATUS and any other name | Skipped. RFC, §3.6: "Applications MUST ignore x-comp and iana-comp values they don't recognize" |

§3.6 also says that an application that imports objects "SHOULD NOT silently drop
any components". Skipping VFREEBUSY and VALARM departs from that. (Choice 18)

### Calendar properties

| Property | Status |
|---|---|
| VERSION | Read. Must be `2.0` if present. §3.7.4 |
| CALSCALE | Read. Must be `GREGORIAN` if present. §3.7.1 |
| METHOD | Read, given to the caller, and [not acted on](#method). §3.7.2 |
| PRODID | Skipped, also when it is missing. §3.7.3 |
| NAME, DESCRIPTION, UID, LAST-MODIFIED, URL, CATEGORIES, REFRESH-INTERVAL, SOURCE, COLOR, IMAGE (RFC 7986 §4) | Skipped. This UID names the object and no event |
| X-WR-TIMEZONE, X-WR-CALNAME and every other name | Skipped. No RFC defines X-WR-TIMEZONE, and no zone is taken from it |

### Component properties

E is VEVENT, T is VTODO and J is VJOURNAL. "Handed on" means that the property is
part of [the fragment](#the-fragment-of-a-master) or of an override.

| Property | E | T | J | Allowed VALUE | Status |
|---|---|---|---|---|---|
| UID | yes | yes | yes | TEXT | Read. Names the series. §3.8.4.7 |
| DTSTART | yes | yes | yes | DATE-TIME, DATE | Handed on. §3.8.2.4 |
| DTEND | yes | refused | refused | DATE-TIME, DATE | Handed on. §3.8.2.2 |
| DUE | refused | yes | refused | DATE-TIME, DATE | Handed on as DTEND. §3.8.2.3 |
| DURATION | yes | yes | refused | DURATION | Handed on. §3.8.2.5 |
| RRULE | yes | yes | yes | RECUR | Handed on. Refused in an override. §3.8.5.3 |
| RDATE | yes | yes | yes | DATE-TIME, DATE, PERIOD | The same. §3.8.5.2 |
| EXDATE | yes | yes | yes | DATE-TIME, DATE | The same. §3.8.5.1 |
| EXRULE | refused | refused | refused | | Refused. RFC 5545 A.3: it "can no longer be specified". (Choice 36) |
| RECURRENCE-ID | yes | yes | yes | DATE-TIME, DATE | Read. Makes the component an override. §3.8.4.4 |
| STATUS | yes | yes | yes | TEXT | Read for CANCELLED. Any other value has no effect. §3.8.1.11 |
| SEQUENCE, DTSTAMP | override | override | override | INTEGER, DATE-TIME | Read in an override, for [the order of two with one key](rfc5545.md#two-overrides-with-one-key). Skipped in a master, also when missing. §3.8.7.4, §3.8.7.2 |
| ATTACH, ATTENDEE, CATEGORIES, CLASS, COMMENT, CONTACT, CREATED, DESCRIPTION, LAST-MODIFIED, ORGANIZER, RELATED-TO, REQUEST-STATUS, SUMMARY, URL | skipped | skipped | skipped | | They say nothing about time |
| GEO, LOCATION, PRIORITY, RESOURCES | skipped | skipped | skipped | | The same |
| TRANSP | skipped | skipped | skipped | | For busy time, which is not part of this profile. §3.8.2.7 |
| COMPLETED, PERCENT-COMPLETE | skipped | skipped | skipped | | The state of a to-do is not represented |
| COLOR, CONFERENCE, IMAGE (RFC 7986), LINK, CONCEPT, REFID (RFC 9253), STRUCTURED-DATA, STYLED-DESCRIPTION (RFC 9073), ESTIMATED-DURATION, TASK-MODE (RFC 10051) | skipped | skipped | skipped | | Like any name that is not listed |
| Any other name, X- names included | skipped | skipped | skipped | | §3.8.8.1 and §3.8.8.2: applications "can ignore them". (Choice 10) |

### Not read

* **vCalendar 1.0** is `Unsupported`, by its VERSION. It is another format. A file of it without that
  line cannot be told apart, and is read like any other.
* **Writing a file, scheduling messages, alarms, free-busy, availability, jCal and
  xCal** are out of scope. [The plan](../design/calendar.md#3-scope) gives the
  reasons.
* **A file, a socket or a URL.** The caller supplies the octets.

A caller can read all content lines of a component that is read, as text, unfolded and in
their order, each with its number. They run from its BEGIN line to its END line, both
included, with the lines of the components skipped inside it. Empty lines are not among
them. Nothing in them is decoded. A component with a line that is not UTF-8, also in a
component skipped inside it, gives no lines. (Choice 43) Its row has a fault in any case. The
other components of that row give theirs. File A below gives the lines 4 to 10. With an empty
line after line 9 it gives 4 to 9 and 11.

## Notation of the examples

Every example is a complete input: one of three files with a stated change. Lines end with CRLF.
**File A** has one event:

```text
 1  BEGIN:VCALENDAR
 2  VERSION:2.0
 3  PRODID:-//Example//EN
 4  BEGIN:VEVENT
 5  UID:a@example.com
 6  DTSTAMP:20240601T000000Z
 7  DTSTART;TZID=America/New_York:20240603T120000
 8  DTEND;TZID=America/New_York:20240603T130000
 9  RRULE:FREQ=DAILY;COUNT=5
10  END:VEVENT
11  END:VCALENDAR
```

It has one row, **the June series**: June 3 to 7, 2024, each from 16:00Z to 17:00Z.
**File B** is file A with an override of June 4 in front of its last line:

```text
11  BEGIN:VEVENT
12  UID:a@example.com
13  RECURRENCE-ID;TZID=America/New_York:20240604T120000
14  DTSTART;TZID=America/New_York:20240604T150000
15  DTEND;TZID=America/New_York:20240604T163000
16  END:VEVENT
17  END:VCALENDAR
```

It has one row, **the moved series**: June 3, 5, 6 and 7 from 16:00Z to 17:00Z, and
June 4 from 19:00Z to 20:30Z.

**File C** defines a zone that no zone data knows, for [the use of a
VTIMEZONE](#zones-from-a-vtimezone):

```text
 1  BEGIN:VCALENDAR
 2  VERSION:2.0
 3  PRODID:-//Example//EN
 4  BEGIN:VTIMEZONE
 5  TZID:Depot
 6  BEGIN:DAYLIGHT
 7  DTSTART:20230312T020000
 8  RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=2SU
 9  TZOFFSETFROM:-0500
10  TZOFFSETTO:-0400
11  END:DAYLIGHT
12  BEGIN:STANDARD
13  DTSTART:20231105T020000
14  RRULE:FREQ=YEARLY;BYMONTH=11;BYDAY=1SU
15  TZOFFSETFROM:-0400
16  TZOFFSETTO:-0500
17  END:STANDARD
18  END:VTIMEZONE
19  BEGIN:VEVENT
20  UID:a@example.com
21  DTSTART;TZID=Depot:20240309T120000
22  DURATION:PT1H
23  RRULE:FREQ=DAILY;COUNT=3
24  END:VEVENT
25  END:VCALENDAR
```

In the mode *unknown names* it has one row, **the depot series**: March 9, 2024 from 17:00Z to
18:00Z, and March 10 and 11 from 16:00Z to 17:00Z. Every example of file C is in that mode unless
it names another.

A change is written with the line numbers of the unchanged file. Several changes
are separated by "and".

| Written | Meaning |
|---|---|
| 7 = `X` | Line 7 is replaced by X |
| 9 + `X`, `Y` | X and Y are inserted as lines after line 9 |
| 3 − | Line 3 is deleted |
| `<0D>` | One octet, in hexadecimal |

Line numbers in an outcome are those of the changed file. "Stream" is a fault of
the stream and "Row" one of a series. Zones are the bundled IANA data, and no
projection zone is given, unless the text says otherwise.

## Choices

The second table has, for each Choice, an input with its outcome under this profile and
under the alternative.

| # | Question | Answer | Alternative |
|---|---|---|---|
| 1 | What the input is | Octets | Text that is already UTF-8 |
| 2 | Octets that are not UTF-8 | A fault of the line, once unfolded | A fault of the whole stream |
| 3 | Line ends | CRLF or LF alone | CRLF only |
| 4 | The last line without a line end | Accepted | A fault |
| 5 | U+FEFF as the first character of the stream | Ignored | A fault |
| 6 | An empty line | Skipped | A malformed line |
| 7 | Blanks around a value | Part of the value | Trimmed |
| 8 | A malformed line in a component | Its series fails | The line is skipped |
| 9 | Parameters and value of a skipped property | Not examined | Checked against the grammar |
| 10 | An unknown property | Skipped | `Unsupported` |
| 11 | Lines in a skipped component | Their UTF-8 is checked, and BEGIN and END are looked at | Checked against the grammar |
| 12 | A quoted TZID, VALUE or RANGE | Equal to the unquoted one | `Invalid` for all but TZID |
| 13 | A TZID with `"` or a control character, by `^` escapes | `Invalid` | Handed to the resolver |
| 14 | A property that its component cannot have: DUE in an event, DTEND in a to-do, any end in a journal | `Invalid` | Skipped |
| 15 | A repeated property that may occur once | `Invalid`. For UID and STATUS only if the values differ | The last one counts |
| 16 | An event inside an event | The stream fails | The outer event fails |
| 17 | A fault in the nesting | The stream fails | The components that were complete are kept |
| 18 | VFREEBUSY and VALARM | Skipped without a notice | A list of what was skipped |
| 19 | An object without components | No rows | `Invalid`, as §3.6 requires one |
| 20 | No VERSION | Read as 2.0 | `Invalid`, as §3.6 requires one. Or read as 2.0 only with a PRODID. Or read as 2.0 with a notice to the caller |
| 21 | A VERSION that is a range | `Unsupported` | Read if 2.0 is in it |
| 22 | No PRODID | Accepted | `Invalid` |
| 23 | A fault in a calendar property | The stream fails | The rows of that object fail |
| 24 | METHOD | Changes no occurrence | CANCEL empties its series |
| 25 | One UID in two objects | Two series | One series |
| 26 | One UID on an event and a to-do | Two series | One series, or a fault |
| 27 | No UID, or an empty one, in a component without RECURRENCE-ID | A series of its own | `Invalid`, as a row of its own |
| 28 | A UID that breaks the TEXT grammar | Read, see [UID](#uid) | `Invalid` |
| 29 | Two components with one UID and no RECURRENCE-ID | `Invalid` | The later revision, as for [overrides](rfc5545.md#two-overrides-with-one-key) |
| 30 | A to-do without DTSTART and without a property that makes it recur | No occurrences | One at DUE |
| 31 | A to-do with a DATE as DTSTART and no end | One day | Zero length, from RFC 4791 §9.9 |
| 32 | Several faults in one series | Lines that cannot be read first, then each value [where it is used](#faults-of-a-row) | All in the order of the lines |
| 33 | The line of a fault of meaning | The BEGIN of the component | The property |
| 34 | A bad SEQUENCE or DTSTAMP in an override | The series fails | It counts as missing |
| 35 | A TZID without a VTIMEZONE in the file | Accepted | `Invalid`, as §3.2.19 requires one |
| 36 | EXRULE | `Unsupported` | Skipped, like an unknown property |
| 37 | A TZID that begins with `/` | Handed to the resolver as it is | Without the `/` |
| 38 | A zone whose name is not the TZID | Used | `MissingZone` |
| 39 | A limit on one component or series | That series fails | The stream fails |
| 40 | The number of RDATE and EXDATE values | Bounded by the size of the fragment alone | A limit of its own, 65,536 |
| 41 | Octets that are not UTF-8 in a skipped component | A fault, as everywhere | Ignored with the component |
| 42 | A component without DTSTAMP | Accepted | `Invalid`, as §3.6.1 to §3.6.3 require one |
| 43 | The lines given to the caller for a component with a line that is not UTF-8 | None | All lines but that one |
| 44 | Which zone a TZID names, when both the file and the caller know it | What the mode says: *resolver only*, *unknown names* or *always*. The first is the default | The definition of the file always, by §3.2.19 |
| 45 | An error of the resolver other than `MissingZone`, in the mode *unknown names* | The error of the row | The definition is used |
| 46 | A fault in a definition that no row asks for | No effect | A fault of the stream |
| 47 | The line of a fault in a definition | That of the definition | The BEGIN of the component that asks |
| 48 | A VTIMEZONE without exactly one TZID that can be read | It defines nothing | A fault of the stream |
| 49 | How the TZID of a definition is compared | Decoded as TEXT, with the decoded parameter | As written |
| 50 | Two definitions of one TZID in an object | One, if they are [equal as read](#reading-a-definition), else `Invalid` | The first one counts |
| 51 | A time before the first onset | The TZOFFSETFROM of the first onset | A fault, since the definition does not cover it |
| 52 | A DTSTART that the RRULE of its observance does not generate | It is no onset | It is an onset beside those of the rule. Or `Unsynchronized`, as for an event |
| 53 | A TZOFFSETFROM that is not the offset in force | It dates the onset and does nothing else | `Invalid` |
| 54 | Two onsets at one instant with different offsets | `Invalid` | The last one in the file counts |
| 55 | An onset that repeats the offset in force | No change of the zone | A change like any other |
| 56 | Two changes less than 48 hours apart | `Unsupported` | Accepted |
| 57 | EXDATE or EXRULE in an observance | `Invalid` | Skipped, like an unknown property |
| 58 | TZNAME, and whether an observance is STANDARD or DAYLIGHT | No effect | Given to the caller with each time |
| 59 | A second RRULE in an observance | `Unsupported` | The onsets of both |
| 60 | The work of finding onsets | At most 1,000,000 [weighted periods](#periods-of-a-definition), and at most 16,000,000 days of the periods. The file alone decides both numbers | A budget as an argument of compiling, and `BudgetExceeded` |
| 61 | An onset outside the supported years | One before them counts for the offset at their start. One after them is dropped | `OutOfRange` |
| 62 | Observances without any onset | `Invalid` | The TZOFFSETFROM of the first one holds at all times |
| 63 | The version of the zone | A hash of its offsets | A hash of the text of the definition |
| 64 | The offset at the instant of an onset | The new one | The old one, by the words "the last onset date and time before the time in question" |
| 65 | No UID, or an empty one, in an override | `Invalid`, as a row of its own | A series of its own, without a master |
| 66 | Several SEQUENCE values, or an empty DTSTAMP, in an override | No effect, unless the value has to decide between two overrides with one key | The series fails |

| # | File and change | Outcome | With the alternative |
|---|---|---|---|
| 1 | A: 9 + `SUMMARY:Caf<C3>`, `<20><A9>` | The June series | The file cannot be given to the reader |
| 2 | A: 9 + `SUMMARY:Caf<E9>` | Row `Invalid(ContentLine)`, line 10 | No rows |
| 3 | A with LF in the place of each CRLF | The June series | Stream fault |
| 4 | A without the last CRLF | The June series | Stream fault |
| 5 | A: 1 = `<EF><BB><BF>BEGIN:VCALENDAR` | The June series | Stream `Invalid(IcalStructure)` on line 1 |
| 6 | A: 9 + one empty line | The June series | `Invalid(ContentLine)` on line 10 |
| 7 | A: 7 = `DTSTART;TZID=America/New_York: 20240603T120000` | Row `Invalid(DateTimeSyntax)`, line 4 | The June series |
| 8 | A: 9 + `SUMMARY:Lunch`, `Room 4` | Row `Invalid(ContentLine)`, line 11 | The June series |
| 9 | A: 9 + `SUMMARY;X-A="x:Lunch` | The June series | `Invalid(ParameterQuotes)` on line 10 |
| 10 | A: 9 + `DRESSCODE:CASUAL` | The June series | `Unsupported(Property)` |
| 11 | A: 9 + `BEGIN:VALARM`, `Room 4`, `END:VALARM` | The June series | `Invalid(ContentLine)` on line 11 |
| 12 | B: 13 = `RECURRENCE-ID;VALUE="DATE-TIME";TZID="America/New_York":20240604T120000` | The moved series | `Invalid` on line 13 |
| 13 | A: 7 = `DTSTART;TZID=New^'York:20240603T120000` | Row `Invalid(Tzid)`, line 7 | `MissingZone` |
| 14 | A: 8 = `DUE;TZID=America/New_York:20240603T130000` | Row `Invalid(Property)`, line 8 | June 3 to 7 at 16:00Z with zero length |
| 15 | A: 9 + `STATUS:CONFIRMED`, `STATUS:CANCELLED` | Row `Invalid(IcalRepeated)`, line 11 | One row without occurrences |
| 16 | A: 9 + `BEGIN:VEVENT`, `END:VEVENT` | Stream `Invalid(IcalStructure)`, line 10 | A fault of the row |
| 17 | A: 11 − | Stream `Invalid(IcalStructure)`, line 1 | The June series |
| 18 | A: 10 + `BEGIN:VFREEBUSY`, `UID:b`, `END:VFREEBUSY` | The June series | The same, with a notice of line 11 |
| 19 | A: 4 − and 5 − and 6 − and 7 − and 8 − and 9 − and 10 − | No rows | A stream fault |
| 20 | A: 2 − | The June series | Stream `Invalid(IcalVersion)`, line 1. By the second alternative only with 3 − as well. By the third the June series and a notice |
| 21 | A: 2 = `VERSION:2.0;2.0` | Stream `Unsupported(IcalVersion)`, line 2 | The June series |
| 22 | A: 3 − | The June series | A stream fault |
| 23 | A: 11 + `BEGIN:VCALENDAR`, `VERSION:1.0`, `END:VCALENDAR` | Stream `Unsupported(IcalVersion)`, line 13 | The June series |
| 24 | A: 3 + `METHOD:CANCEL` | The June series | One row without occurrences |
| 25 | B: 10 + `END:VCALENDAR`, `BEGIN:VCALENDAR`, `VERSION:2.0` | Two rows. The June series, and one item on June 4 from 19:00Z to 20:30Z | The moved series |
| 26 | B: 11 = `BEGIN:VTODO` and 15 = `DUE;TZID=America/New_York:20240604T163000` and 16 = `END:VTODO` | Two rows, as in the row above | One row |
| 27 | A: 5 − | The June series | Row `Invalid(IcalUid)`, line 4 |
| 28 | B: 5 = `UID:a\,b` and 12 = `UID:a,b` | The moved series | Two rows, of which the second is `Invalid` |
| 29 | A: 10 + `BEGIN:VEVENT`, `UID:a@example.com`, `DTSTART:20240610T160000Z`, `END:VEVENT` | Row `Invalid(IcalMaster)`, line 11 | One item, June 10 at 16:00Z, or the June series |
| 30 | A: 4 = `BEGIN:VTODO` and 7 − and 8 = `DUE:20240603T170000Z` and 9 − and 10 = `END:VTODO` | One row without occurrences | One item at June 3 17:00Z |
| 31 | A: 4 = `BEGIN:VTODO` and 7 = `DTSTART;VALUE=DATE:20240603` and 8 − and 9 − and 10 = `END:VTODO`, projected to New York | June 3 04:00Z to June 4 04:00Z | June 3 04:00Z to 04:00Z |
| 32 | A: 7 = `DTSTART;TZID=America/New_York:2024` and 9 + `Room 4` | Row `Invalid(ContentLine)`, line 10 | `Invalid(DateTimeSyntax)` |
| 33 | A: 7 = `DTSTART;TZID=America/New_York:2024` | Row `Invalid(DateTimeSyntax)`, line 4 | The same, line 7 |
| 34 | B: 13 + `SEQUENCE:one` | Row `Invalid(IcalSequence)`, line 14 | The moved series |
| 35 | A | The June series | `Invalid` |
| 36 | A: 9 + `EXRULE:FREQ=DAILY;INTERVAL=2` | Row `Unsupported(Property)`, line 4 | The June series, although the file excludes June 3, 5 and 7 |
| 37 | A: 7 = `DTSTART;TZID=/America/New_York:20240603T120000` and 8 = `DURATION:PT1H` | Row `MissingZone`, line 4 | The June series |
| 38 | A: 7 = `DTSTART;TZID=Eastern Standard Time:20240603T120000` and 8 = `DURATION:PT1H`, with a resolver that answers that name with the zone `America/New_York` | The June series | `MissingZone` |
| 39 | A: 9 + 4,092 lines `COMMENT:x` | Row `InputLimit`, line 4,101 | Stream `InputLimit` on that line |
| 40 | [Below](#limits) | | |
| 41 | A: 9 + `BEGIN:VALARM`, `X-A:<E9>`, `END:VALARM` | Row `Invalid(ContentLine)`, line 11 | The June series |
| 42 | A: 6 − | The June series | `Invalid` |
| 43 | A: 9 + `SUMMARY:Caf<E9>` | Row `Invalid(ContentLine)`, line 10. The component gives no lines | The same row, and the lines 4 to 9 and 11 |
| 44 | C: 5 = `TZID:America/New_York` and 10 = `TZOFFSETTO:-0300` and 21 = `DTSTART;TZID=America/New_York:20240309T120000` | The depot series | March 9 from 17:00Z to 18:00Z, and March 10 and 11 from 15:00Z to 16:00Z |
| 45 | C, with a resolver that answers `Depot` with `OutOfRange` | Row `OutOfRange`, line 19 | The depot series |
| 46 | C: 9 = `TZOFFSETFROM:0500` and 21 = `DTSTART;TZID=America/New_York:20240309T120000` | The depot series | Stream `Invalid(IcalOffset)`, line 9 |
| 47 | C: 9 = `TZOFFSETFROM:0500` | Row `Invalid(IcalOffset)`, line 9 | The same, line 19 |
| 48 | C: 5 + `TZID:Annex` | Row `MissingZone`, line 20 | Stream `Invalid(IcalRepeated)`, line 6 |
| 49 | C: 5 = `TZID:Depot\, North` and 21 = `DTSTART;TZID="Depot, North":20240309T120000` | The depot series | Row `MissingZone`, line 19 |
| 50 | C: 18 + `BEGIN:VTIMEZONE`, `TZID:Depot`, `BEGIN:STANDARD`, `DTSTART:19700101T000000`, `TZOFFSETFROM:+0900`, `TZOFFSETTO:+0900`, `END:STANDARD`, `END:VTIMEZONE` | Row `Invalid(IcalConflict)`, line 19 | The depot series |
| 51 | C: 21 = `DTSTART;TZID=Depot:20230102T120000` | January 2, 3 and 4, 2023, from 17:00Z to 18:00Z | A fault of the row |
| 52 | C: 7 = `DTSTART:16010101T020000` and 13 = `DTSTART:16010101T020000` | The depot series | Row `Unsupported(TransitionSpacing)`, line 4. Or `Unsynchronized` |
| 53 | C: 15 = `TZOFFSETFROM:-0500` | The depot series | A fault of the row |
| 54 | C: 17 + `BEGIN:STANDARD`, `DTSTART:20231105T020000`, `TZOFFSETFROM:-0400`, `TZOFFSETTO:-0600`, `END:STANDARD` | Row `Invalid(IcalConflict)`, line 4 | March 9 from 18:00Z to 19:00Z, and March 10 and 11 from 16:00Z to 17:00Z |
| 55 | C: 17 + `BEGIN:STANDARD`, `DTSTART:20231106T000000`, `TZOFFSETFROM:-0500`, `TZOFFSETTO:-0500`, `END:STANDARD` | The depot series | Row `Unsupported(TransitionSpacing)`, line 4 |
| 56 | C: 17 + `BEGIN:STANDARD`, `DTSTART:20231106T000000`, `TZOFFSETFROM:-0500`, `TZOFFSETTO:-0600`, `END:STANDARD` | Row `Unsupported(TransitionSpacing)`, line 4 | March 9 from 18:00Z to 19:00Z, and March 10 and 11 from 16:00Z to 17:00Z |
| 57 | C: 14 + `EXDATE:20241103T020000` | Row `Invalid(Property)`, line 15 | The depot series |
| 58 | C: 6 = `BEGIN:STANDARD` and 10 + `TZNAME:Summer` and 11 = `END:STANDARD` | The depot series | The same, with the name Summer on March 10 and 11 |
| 59 | C: 8 + `RRULE:FREQ=YEARLY;BYMONTH=9;BYDAY=1SU` | Row `Unsupported(MultipleRules)`, line 9 | The depot series |
| 60 | C: 8 = `RRULE:FREQ=HOURLY;BYMONTH=2;BYMONTHDAY=30` | Row `InputLimit`, line 4 | `BudgetExceeded`, or with enough work March 9, 10 and 11 from 17:00Z to 18:00Z |
| 61 | C: 7 = `DTSTART:00010101T000000` and 8 = `TZNAME:X` and 9 = `TZOFFSETFROM:+0100` and 10 = `TZOFFSETTO:+0100` and 12 − and 13 − and 14 − and 15 − and 16 − and 17 − | March 9, 10 and 11 from 11:00Z to 12:00Z | Row `OutOfRange` |
| 62 | C: 8 = `RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=2SU;UNTIL=20230101T000000Z` and 12 − and 13 − and 14 − and 15 − and 16 − and 17 − | Row `Invalid(IcalObservance)`, line 4 | March 9, 10 and 11 from 17:00Z to 18:00Z |
| 63 | C: 10 + `TZNAME:EDT` | The depot series, and the zone has the version of file C | The same, with another version |
| 64 | C: 21 = `DTSTART;TZID=Depot:20240310T030000` and 23 − | One item, March 10 from 07:00Z to 08:00Z | One item, March 10 from 08:00Z to 09:00Z |
| 65 | B: 12 − | Two rows. The June series, line 4, and `Invalid(IcalUid)`, line 11 | Two rows. The June series, and one item on June 4 from 19:00Z to 20:30Z |
| 66 | B: 13 + `SEQUENCE:1`, `SEQUENCE:2` | The moved series | Row `Invalid(IcalRepeated)`, line 15 |

Close calls are 7, 25, 27, 29, 50, 51, 52, 54, 56 and 60.

* **7.** A blank after `END:VCALENDAR` makes that line a fault of the nesting, so one invisible
  character fails the whole stream. The alternative for this case alone is to ignore blanks
  at the end of a BEGIN or END line. It is left to the owner to decide.
* **25.** A UID is meant to be unique everywhere, which speaks for one series. But a
  TZID has the scope of an object (§3.8.3.1), so two halves of a series could mean
  different zones by one name. RFC 4791 §4.1 keeps the components of one UID in one
  object. A stream that holds the same calendar twice would fail in every row, by
  rule 29. The two rows show the same UID, so a caller can see the case.
* **27.** The RFC makes the property required. But the times of such an event are clear, and the
  UID only connects components. Without one the event is connected with nothing, so two of them
  are two series, also if they are alike. An override without a UID stays a fault (Choice 65):
  it changes an instance of a series that nobody can name.
* **29.** The rule for overrides takes the later revision. A program that writes one
  UID on every event also exists, and there the same rule would lose all but one
  of its events without an error. The file does not say which case it is.
* **50.** Files joined from several calendars repeat a definition, mostly without a change. Two
  that differ give one name two meanings, and §3.6.5 says that each "MUST represent a unique time
  zone definition". The values are compared as they are read, before any rule is expanded.
* **51.** §3.6.5 says that a definition "MUST provide valid time zone information for all
  recurrence instances", and not what a reader does if it does not. [Verified erratum
  3740](https://www.rfc-editor.org/errata/eid3740) replaced an example of the RFC for that reason:
  its event of March 12, 1998 comes before both onsets, of October 25, 1998 and April 4, 1999. For
  the old example this Choice gives −04:00, the TZOFFSETFROM of the first onset, although New York
  had −05:00. With the definition as it is now the offset is −05:00. Before the first change that
  the rules give, the offset is a guess, and for a zone with summer time it is wrong for about half
  of each year. The vendored files have a definition of `US/Eastern` whose summer rule, for the
  first Sunday of April, has the start April 4, 2000, a Tuesday, and whose winter rule, for the last
  Sunday of October, has the start October 26, 2000, a Thursday. By Choice 52 the first onset is that
  of October 29, 2000, so −04:00 holds before it. New York had that in July 1999, and −05:00 in
  January 2000. With the starts as onsets −05:00 holds before April 4, 2000, which is right in
  January 2000 and wrong in July 1999.
* **52.** In public files, definitions from Exchange Server have `DTSTART:16010101T020000` with a
  rule for a Sunday of another month. If that start is an onset, it is one in each observance of
  the file, less than 48 hours apart, or it gives a wrong offset until the first onset of a rule.
  By the rule for events every such file is refused. Outlook since 2007 uses the year 1601 too
  (MS-OXCICAL 2.1.3.1.1.19.2.1, note 57), with a start that its rule generates, so this Choice
  does not concern it. The RFC calls DTSTART "the effective onset date", which speaks for the
  alternative.
* **54.** No sentence of the RFC orders two onsets at one instant. The order of the file is a
  guess.
* **56.** The RFC sets no distance. [The contract of a zone](engine.md#resolution-and-sets) in the
  engine asks for at least 48 hours between two changes, and [its
  proofs](verification.md#zone-provider-contract) use it. The closest two in the bundled IANA data
  are [5 days and 2 hours](verification.md#zone-provider-contract) apart.
* **60.** A budget would let a caller allow more work. But it has no unit that this page could
  define for all readers, and reading and compiling have none so far.

## Content lines

The input is a sequence of octets. (Choice 1) §3.1 notes that a fold can fall
inside a UTF-8 sequence and that a reader has to "properly restore the original
sequence". Text that must be valid before unfolding cannot carry such a file. A
caller with text passes its octets.

1. If the stream begins with EF BB BF, these three octets are ignored. (Choice 5) RFC 5545 does
   not mention a byte order mark. RFC 3629 §6 lets a receiver take U+FEFF at the start as a
   signature, and only there. The trial has no such file, so no behaviour was observed.
2. The stream is cut into **physical lines** after each LF. A CR directly in front of
   the LF is part of the line end. (RFC §3.1 for CRLF. LF alone is Choice 3) Any
   other CR is a control character in its line. A last line without LF is a line.
   (Choice 4) A stream that ends with LF has no further line after it.
3. A physical line that begins with SPACE or HTAB, other than the first, continues
   the line before it. That one octet is removed and the rest is appended. (RFC §3.1)
   This is one pass from the start, on octets, before any decoding.
4. The result is a sequence of **content lines**. The **number** of a content line is
   the number of the physical line where it begins, counted from 1.
5. A content line of no octets is skipped, wherever it is. (Choice 6) It is no property and does
   not count for any limit but the size of the text. A physical line that holds only
   one SPACE is a fold and not an empty line.

A content line has a **name**: its longest prefix of letters, digits and `-` in ASCII.
It is **well formed** if

* the whole line is UTF-8 (§3.1.4 and §6),
* the name has at least one character, and
* the character after the name is `;` or `:`.

Any other line is malformed, `Invalid(ContentLine)`. A line is **structure** if it is well formed
and its name is BEGIN or END. A line `END` or `BEGIN VEVENT` is so malformed, and opens and closes
nothing. Names are compared without
regard to ASCII case. (RFC §3.5) Nothing is trimmed anywhere. (Choice 7)

What else is examined depends on the place of the line.

| Place | What is examined |
|---|---|
| Outside every object | It must be `BEGIN:VCALENDAR`, in any case. Anything else is `Invalid(IcalStructure)` |
| Directly in a VCALENDAR, VEVENT, VTODO or VJOURNAL | It must be well formed. It can be [structure](#components-and-nesting). If it is a property that is read, its parameters and value are examined. Otherwise nothing more |
| In a skipped component, at any depth | It must be UTF-8. It can be structure. Otherwise the line is ignored, malformed or not |

Every line inside an object is checked as UTF-8, so whether a file is refused for its encoding
does not depend on what the reader skips. (Choice 41) A line that is not UTF-8 is never
structure. In a VEVENT, VTODO or VJOURNAL that is read, at any depth, it is a [fault of the
row](#faults-of-a-row). Anywhere else in an object, for example in a VTIMEZONE, it is a [fault
of the stream](#faults-of-the-stream).

On a property that is read, a control character anywhere in the line is
`Invalid(ContentLine)`. Those are 00 to 08, 0A to 1F and 7F. HTAB is none of them.
(RFC §3.1)

| Input | Outcome |
|---|---|
| A: 7 = `DTSTART;TZID=America/New_`, `<20>York:20240603T120000` | The June series |
| A: 7 = `DTSTART;TZID=America/New_York:2024`, `<09>0603T12`, `<20>0000` | The June series |
| A: 7 = `dtstart;tzid=America/New_York:20240603T120000` | The June series |
| A: 9 + `SUMMARY:one`, `<20>` and 10 = `end:vevent` | The June series |
| A: 9 + `SUMMARY:one`, `<20><20>two`, `X_A:1` | Row `Invalid(ContentLine)`, line 12 |
| A: 9 + `:x` | Row `Invalid(ContentLine)`, line 10 |
| A: 9 + `SUMMARY` | Row `Invalid(ContentLine)`, line 10 |
| A: 9 + `END` | Row `Invalid(ContentLine)`, line 10 |
| A: 3 + `END` | Stream `Invalid(ContentLine)`, line 4 |
| A: 4 = `BEGIN VEVENT` | Stream `Invalid(ContentLine)`, line 4 |
| A: 9 + `BEGIN:VALARM`, `END`, `END:VALARM` | The June series |
| A: 10 = `END:VEVENT<E9>` | Stream `Invalid(IcalStructure)`, line 11. Line 10 closes nothing |
| A: 9 + `SUMMARY:a<0B>b` | The June series |
| A: 5 = `UID:a<0D>b` | Row `Invalid(ContentLine)`, line 5 |
| A: 5 = `UID:a<09>b` | The June series |
| A: 3 + `BEGIN:VFREEBUSY`, `COMMENT:<E9>`, `END:VFREEBUSY` | Stream `Invalid(ContentLine)`, line 5 |
| A: 7 = `DTSTART:x` and 9 + `BEGIN:VALARM`, `BEGIN:X-A`, `END:X-A<FF>`, `END:X-A`, `END:VALARM` | Row `Invalid(ContentLine)`, line 12 |
| A: 1 = `<20>BEGIN:VCALENDAR` | Stream `Invalid(IcalStructure)`, line 1 |

## Parameters

After the name of a property that is read, the line is cut as `param` in §3.1 says:

```
rest   = *( ";" name "=" one *( "," one ) ) ":" value
one    = quoted / plain
quoted = DQUOTE *( any character but DQUOTE ) DQUOTE
plain  = *( any character but DQUOTE ";" ":" "," )
```

The cut goes from left to right and the first fault ends it. The value is
everything after the first `:` that is not in quotes. It may contain any of these
characters.

| Fault | Error |
|---|---|
| The 65th parameter begins | `InputLimit` |
| No name or no `=` after a `;` | `Invalid(Parameter)` |
| A quote that is not closed, a `"` in a plain value, or a closing quote that is not followed by `,`, `;`, `:` or the end of the line | `Invalid(ParameterQuotes)` |
| A second VALUE, TZID or RANGE, where the property reads it | `Invalid(DuplicateParameter)` |
| Two or more values of such a parameter | `Invalid(Parameter)` |
| An empty value of such a parameter, `""` included | `Invalid(EmptyParameter)` |
| A TZID that contains `"` or a control character once decoded | `Invalid(Tzid)` (Choice 13) |
| A VALUE that is not [allowed](#component-properties) for the property | `Unsupported(ValueType)` |
| No `:` | `Invalid(ContentLine)` |

One parameter is cut to its end, then checked in the order of the rows. The
properties of a calendar allow the VALUE of TEXT.

The value of a parameter that is read is what stands between the quotes, or the
plain value, with the escapes of RFC 6868 decoded: `^n` is a line feed, `^^` is `^`,
`^'` is `"`. A `^` in front of anything else stays, with what follows. (RFC 6868 §3)
Decoding is one pass from the left, so `^^n` is `^n`. VALUE and RANGE are compared
without regard to ASCII case. A TZID is compared exactly, once decoded. §3.2 calls
plain values case-insensitive, and [the fragment profile](rfc5545.md#what-does-the-fragment-parser-accept)
compares the text.

§3.2.19 gives TZID only a plain value. Held erratum
[5505](https://www.rfc-editor.org/errata/eid5505) corrects that, since a zone name
can contain a colon. (Choice 12)

| Input | Outcome |
|---|---|
| A: 7 = `DTSTART;X-A="1;2:3",4;TZID="America/New_York";X-A=:20240603T120000` | The June series |
| A: 7 = `DTSTART;value=date-time;TZID=America/New_York:20240603T120000` | The June series |
| A: 7 = `DTSTART;X-A;TZID=America/New_York:20240603T120000` | Row `Invalid(Parameter)`, line 7 |
| A: 7 = `DTSTART;:20240603T160000Z` | Row `Invalid(Parameter)`, line 7 |
| A: 7 = `DTSTART;TZID=America/New_York,UTC:20240603T120000` | Row `Invalid(Parameter)`, line 7 |
| A: 7 = `DTSTART;TZID="America/New_York:20240603T120000` | Row `Invalid(ParameterQuotes)`, line 7 |
| A: 7 = `DTSTART;TZID="America"/New_York:20240603T120000` | Row `Invalid(ParameterQuotes)`, line 7 |
| A: 7 = `DTSTART;TZID=America/New_York;TZID=America/New_York:20240603T120000` | Row `Invalid(DuplicateParameter)`, line 7 |
| A: 7 = `DTSTART;TZID=:20240603T120000` | Row `Invalid(EmptyParameter)`, line 7 |
| A: 7 = `DTSTART;VALUE=TIME;TZID=America/New_York:120000` | Row `Unsupported(ValueType)`, line 7 |
| A: 9 = `RRULE;VALUE=TEXT:FREQ=DAILY;COUNT=5` | Row `Unsupported(ValueType)`, line 9 |
| A: 9 = `RRULE;X-A=1;TZID=UTC:FREQ=DAILY;COUNT=5` | The June series |
| A: 5 = `UID;X-A=1` | Row `Invalid(ContentLine)`, line 5 |
| A: 7 = `DTSTART;TZID=GMT-05:00:20240603T120000` and 8 − | Row `Invalid(DateTimeSyntax)`, line 4. The TZID ends at the colon |
| A: 7 = `DTSTART;TZID=a^^b:20240603T120000` and 8 − | Row `MissingZone`, line 4. The name is `a^b` |

## Components and nesting

A line that is [structure](#content-lines) must have no parameter, and its value must be a name of one or more letters, digits or `-`. Otherwise it is
`Invalid(IcalStructure)`. (RFC §3.6)

* `BEGIN:X` opens the component X inside the innermost open one. `END:X` closes the
  innermost open component, whose name must be X in any case.
* VCALENDAR opens only outside every other component. (RFC §3.4) `BEGIN:VCALENDAR` inside a
  skipped component is a fault too.
* VEVENT, VTODO, VJOURNAL, VFREEBUSY and VTIMEZONE do not open directly in a VEVENT,
  VTODO or VJOURNAL that is read. §3.6.1 to §3.6.4 say of each that it "cannot be nested within
  another calendar component", and §3.6.5 says the same in other words. (RFC. That the
  stream fails is Choice 16)
* Any other component there, and any component other than VEVENT, VTODO and VJOURNAL in
  a VCALENDAR, is skipped with all that it contains. Inside it these are checked and nothing else:
  the encoding, the form of BEGIN and END lines, that END matches, the depth, and
  `BEGIN:VCALENDAR`. A VEVENT in an `X-` component is so skipped too, and can hold another VEVENT.
* At the end of the stream no component is open.

A fault here fails the stream, because the lines after it cannot be assigned to
an event with certainty. (Choice 17) The components of a stream over
[a limit of the stream](#limits) are not given either.

| Input | Outcome |
|---|---|
| Nothing, or empty lines only | Stream `Invalid(IcalStructure)`, line 1 |
| A: 1 − | Stream `Invalid(IcalStructure)`, line 1 |
| A: 11 + `X-A:1` | Stream `Invalid(IcalStructure)`, line 12 |
| A: 11 + `END:VCALENDAR` | Stream `Invalid(IcalStructure)`, line 12 |
| A: 4 = `BEGIN;X-A=1:VEVENT` | Stream `Invalid(IcalStructure)`, line 4 |
| A: 4 = `BEGIN:VEVENT ` with a blank at the end | Stream `Invalid(IcalStructure)`, line 4 |
| A: 10 − | Stream `Invalid(IcalStructure)`, line 10. END:VCALENDAR meets an open VEVENT |
| A: 10 = `END:VTODO` | Stream `Invalid(IcalStructure)`, line 10 |
| A: 9 + `END:VALARM` | Stream `Invalid(IcalStructure)`, line 10 |
| A: 10 − and 11 − | Stream `Invalid(IcalStructure)`, line 4 |
| A: 3 + `BEGIN:VCALENDAR` | Stream `Invalid(IcalStructure)`, line 4 |
| A: 3 + `BEGIN:X-A`, `BEGIN:VCALENDAR`, `END:VCALENDAR`, `END:X-A` | Stream `Invalid(IcalStructure)`, line 5 |
| A: 11 = `END:VCALENDAR<20>` | Stream `Invalid(IcalStructure)`, line 11 |
| A: 3 + `BEGIN:X-A`, `BEGIN:VEVENT`, `END:VEVENT`, `END:X-A` | The June series |
| A: 3 + `BEGIN:X-A`, `BEGIN:VEVENT`, `BEGIN:VEVENT`, `END:VEVENT`, `END:VEVENT`, `END:X-A` | The June series |
| A: 3 + `BEGIN:X-A`, `BEGIN;X-B=1:VEVENT`, `END:VEVENT`, `END:X-A` | Stream `Invalid(IcalStructure)`, line 5 |
| A: 9 + `BEGIN:PARTICIPANT`, `UID:p`, `DTSTART:x`, `BEGIN:VLOCATION`, `END:VLOCATION`, `END:PARTICIPANT` | The June series |

## Calendar objects

A stream holds one or more objects. (RFC §3.4) Each has its own properties, zones and
series. The properties of a calendar may stand anywhere directly in the object. §3.7
only recommends the front.

* VERSION may be missing. The object is then read as version 2.0. (Choice 20) If it is there, it
  must occur once and its value must be `2.0`. These are three characters, and any other value is
  `Unsupported(IcalVersion)`. (Choice 21) §3.6 requires the line, as it requires PRODID, which may be
  missing too. (Choice 22) No answer depends on either.
* CALSCALE may occur once. Its value must be `GREGORIAN` in any case. Another one is
  `Unsupported(IcalScale)`. (RFC §3.7.1, the only `calvalue`)
* METHOD may occur once. Its value is not checked.
* A second VERSION, CALSCALE or METHOD is `Invalid(IcalRepeated)`. (RFC §3.6 for the
  requirement)

A fault in one of these, a malformed line directly in the object, or a line that is not UTF-8 in
a component that is skipped there, fails the
stream. (Choice 23) An object without components has no row that could carry the fault, so the
alternative would have to lose it.

| Input | Outcome |
|---|---|
| A: 2 = `VERSION:1.0` | Stream `Unsupported(IcalVersion)`, line 2 |
| A: 2 = `VERSION;X-A=1:2.0` | The June series |
| A: 2 = `VERSION;X-A:2.0` | Stream `Invalid(Parameter)`, line 2 |
| A: 2 = `VERSION;VALUE=FLOAT:2.0` | Stream `Unsupported(ValueType)`, line 2 |
| A: 3 + `VERSION:2.0` | Stream `Invalid(IcalRepeated)`, line 4 |
| A: 3 + `CALSCALE:gregorian`, `X-WR-TIMEZONE:Asia/Tokyo` | The June series |
| A: 3 + `CALSCALE:JULIAN` | Stream `Unsupported(IcalScale)`, line 4 |
| A: 3 + `METHOD:REQUEST`, `METHOD:REQUEST` | Stream `Invalid(IcalRepeated)`, line 5 |
| A: 3 + `X_A:1` | Stream `Invalid(ContentLine)`, line 4 |
| A: 2 − and 10 + `VERSION:2.0` | The June series |
| A: 2 − and 3 + `CALSCALE:JULIAN` | Stream `Unsupported(IcalScale)`, line 3 |
| A: 11 + `BEGIN:VCALENDAR`, `END:VCALENDAR` | The June series |

### METHOD

METHOD says that an object is a message. RFC 5546 defines what a recipient does with
it to an event that is already stored. The reader has no store. It gives the text of
METHOD, as written, with each row of the object, and reads the components as it reads
any others. (Choice 24)

* A file with METHOD:CANCEL and without STATUS:CANCELLED has its occurrences. RFC 5546
  §3.2.5 uses that form to remove an attendee from an event that takes place. A caller
  who shows a message as an event must look at METHOD.
* The components of METHOD:ADD have the UID of a stored event and no RECURRENCE-ID.
  Two of them in one message are `Invalid(IcalMaster)`.
* METHOD has one effect. §3.6.1 requires DTSTART in a VEVENT only if the object has no
  METHOD. (RFC) With METHOD, a VEVENT without it is [undated](#undated-components).

## Model

A stream without a fault of its own gives a list of **rows**. Each has a component type, a
UID, the METHOD of its object, a line, and either a series or a fault, which is
an error with a line.

```
key(c)    = (the object of c, the type of c, the UID of c)
rows      = one for each key, holding every component with that key,
            and one for each component whose UID is not known
line(row) = the number of the BEGIN line of its first component
order     = by line(row)
series(row) = the items of the profile of overrides, for
                master     the component without RECURRENCE-ID
                overrides  the components with RECURRENCE-ID, in the order of the stream
```

A component **has a RECURRENCE-ID** if a line directly in it has that name, faulty or not.
The object and the type are part of the key by Choices 25 and 26. The items are those of
[the definition](rfc5545.md#the-items-of-a-series).

### UID

The UID of a component is **known** if at least one line directly in it has the name UID, no such
line has a fault, and all of them have one value that is not empty. (RFC §3.6.1 to §3.6.3 ask for
one line. That equal ones are one is Choice 15) Otherwise the component is a row of its own,
without a UID. If it has no RECURRENCE-ID, and no UID line or only empty ones, it is a series like
any other. (Choice 27) It is never joined with another component. An override without a UID has a
fault. (Choice 65)

The value is TEXT. `\\` stands for `\`, `\;` for `;`, `\,` for `,`, and `\n` and `\N` for a
line feed. (RFC §3.3.11) A `\` in front of anything else, or at the end, stands for itself.
A `;` or `,` without `\` stands for itself. (Choice 28) Two UIDs are equal if the decoded
texts have the same octets. (RFC §3.1: values are case-sensitive)

### The fragment of a master

The master becomes one text for [the fragment profile](rfc5545.md#what-does-the-fragment-parser-accept).
It has one line for each DTSTART, DTEND, DUE, DURATION, RRULE, RDATE, EXDATE and EXRULE
of the component, in their order. A line ends with one LF and is

```
DTSTART, DTEND, DUE, RDATE, EXDATE    name [;VALUE=v] [;TZID="z"] : value
DURATION, RRULE                       name : value
EXRULE                                EXRULE:
```

*name* is in capitals, and DTEND in the place of DUE. *v* and *z* are decoded, so a
quoted VALUE reaches the fragment without its quotes (Choice 12), although the fragment
profile refuses one. Each parameter is there if the line has it. The value is unchanged.

The faults of a master are those of this text, in the order that the fragment profile
and [its rules for ends](rfc5545.md#reading-dtend-and-duration) give. That includes the
limit of 65,536 bytes, which is checked first. The reader repairs nothing, so the points
that the fragment profile leaves to a caller are answered like this:

| The fragment profile asks the caller to | The reader |
|---|---|
| Extract the properties and drop the rest | Does it |
| Remove other parameters | Does it. §3.2 says to ignore them |
| Correct an UNTIL whose type does not match | Does not. The row is `Invalid(UntilType)`. RFC §3.3.10: the types MUST match. On a DATE start a local time [gives its date](rfc5545.md#the-faults-of-a-rule) |
| Supply the zone of a DTEND [in another zone](rfc5545.md#an-end-in-another-zone) than DTSTART | Asks the resolver for each name |
| Decide on a second RRULE or EXRULE | Hands them on, and they are refused |
| Decide on an RDATE with periods | Hands it on. [Periods](rfc5545.md#rdate-with-periods) and [UTC dates on a zoned start](rfc5545.md#utc-values-on-a-zoned-start) are accepted as that profile specifies |
| Handle `Unsynchronized` | Does not. The row has that error. RFC §3.8.5.3 calls the set undefined |

### Ends

| Component | End | Basis |
|---|---|---|
| VEVENT | DTEND or DURATION. Neither: zero for a time, one day for a DATE | RFC §3.6.1 |
| VTODO | DUE or DURATION, with the rules of DTEND and DURATION. A DUE that equals DTSTART is zero length, or one day for a DATE | RFC §3.6.2 and §3.8.2.3. An equal DUE is [a Choice there](rfc5545.md#an-end-equal-to-the-start) |
| VTODO with neither | Zero for a time, as in RFC 4791 §9.9. One day for a DATE | Choice 31 |
| VJOURNAL | Zero for a time, one day for a DATE | RFC 4791 §9.9 |

RFC 4791 §9.9 also accepts a DUE that equals DTSTART, and so does the reader. RFC 5545 is
stricter for a writer, §3.8.2.3 "MUST be later", and held erratum
[4626](https://www.rfc-editor.org/errata/eid4626) stresses it.

### Undated components

A component without RECURRENCE-ID is **undated** if it has no DTSTART, RRULE, RDATE, EXDATE
or EXRULE, and it is a VTODO, a VJOURNAL, or a VEVENT in an object with METHOD. An undated
component has no occurrences, and its DTEND, DUE and DURATION are not used, beyond
[the faults of their lines](#faults). RFC 4791 §9.9 gives a VJOURNAL without DTSTART no
time. For a VTODO this is Choice 30: §3.6.2 associates one with neither DTSTART nor DUE
with "each successive calendar date", and one with only DUE has a point at which it is
due and no time that it takes. RFC 10051 §11.1 allows a DURATION alone.

A to-do or journal without DTSTART but with RRULE, RDATE, EXDATE or EXRULE is not undated. It is
built from its fragment, and so has a fault. §3.8.2.4 says that DTSTART is REQUIRED with an
RRULE. For the other three properties this is part of Choice 30: without a start they define no
set.

Any other master without DTSTART has the fault of its fragment. Without an earlier one that is
`Invalid(MissingStart)`, also if the fragment is empty. The fragment profile reads an empty
text as an empty schedule, and an event is none. (RFC §3.6.1: DTSTART is REQUIRED)

A row with an undated master is built as a series [without a
master](rfc5545.md#a-key-that-is-no-instance): its overrides stand. If the undated
component is cancelled, the series is that of a cancelled master and has no occurrences.
RFC 5546 §4.4.4 cancels a whole event in this form. `unmatched` returns the key of every override
there, since the master has no instances. That it's cancelled doesn't matter.

### Overrides

RECURRENCE-ID, RANGE, DTSTART, DTEND or DUE, DURATION, STATUS, SEQUENCE and DTSTAMP are
handed to [the profile of overrides](rfc5545.md#overrides). DUE has the place of DTEND.
An override is cancelled if its STATUS is `CANCELLED` in any case, and so is a master.

The value of RECURRENCE-ID, DTSTART, DTEND, DUE and DTSTAMP is one date or time, as in DTSTART of
a fragment. `T` and `Z` can be lowercase. Its faults have the errors that they have in a fragment,
except a list: a fragment reads a list value by value, and here a comma is a fault of the form,
so a leap second is `Unsupported` in each of the five. They are, in this order:

| Fault | Error |
|---|---|
| A DTSTAMP that does not end in `Z` or `z`, with the wrong form included | `Unsupported(ExpectedUtc)`. An empty one has it only [where it has to decide](rfc5545.md#two-overrides-with-one-key) (Choice 66) |
| Two of these three together: a TZID, `VALUE=DATE`, a value that ends in `Z` or `z` | `Invalid(DateParameters)`. Not for DTSTAMP, whose TZID is [skipped](#parameters-by-name) and which cannot have `VALUE=DATE` |
| Another form than eight digits for a DATE, or eight digits, `T`, six digits and an optional `Z` or `z` for a DATE-TIME. A list with a comma is such a form | `Invalid(DateSyntax)` for a DATE, else `Invalid(DateTimeSyntax)` |
| The seconds are 60 | `Unsupported(LeapSecond)` |
| No such date or time, or the year 0000 | `Invalid(DateOrTime)` |

A TZID on DTSTAMP is not handed on. So it is no fault here, although [the profile of
overrides](rfc5545.md#building-a-series) refuses it from a caller who does hand it on.

SEQUENCE is an optional sign and one or more digits (RFC §3.3.8) with a value from 0 to
2,147,483,647. Anything else is `Invalid(IcalSequence)`. `+1` is 1 and `-0` is 0. A negative one is
[a fault by the profile of overrides](rfc5545.md#building-a-series). Several SEQUENCE lines with
one value are one. Different values are `Invalid(IcalRepeated)` only [where they have to
decide](rfc5545.md#two-overrides-with-one-key), and the fault names the first line that differs
from the ones before it. (Choice 66) A missing SEQUENCE is 0. A missing DTSTAMP is accepted (Choice 42) and [comes before any
other](rfc5545.md#two-overrides-with-one-key).

### Examples of rows

| Input | Outcome |
|---|---|
| A: 4 = `BEGIN:VTODO` and 8 = `DUE;TZID=America/New_York:20240603T130000` and 10 = `END:VTODO` | The June series |
| A: 4 = `BEGIN:VJOURNAL` and 8 − and 10 = `END:VJOURNAL` | June 3 to 7 at 16:00Z with zero length |
| A: 4 = `BEGIN:VJOURNAL` and 10 = `END:VJOURNAL` | Row `Invalid(Property)`, line 8 |
| B: 4 = `BEGIN:VTODO` and 8 = `DUE;TZID=America/New_York:20240603T130000` and 10 = `END:VTODO` | Two rows. The June series, line 4, and one item on June 4 from 19:00Z to 20:30Z, line 11 |
| B: 5 = `UID:A@example.com` | The same two rows |
| B: 12 = `UID:b` and 16 + `BEGIN:VEVENT`, `UID:a@example.com`, `RECURRENCE-ID:20240605T160000Z`, `STATUS:cancelled`, `END:VEVENT` | Two rows. June 3, 4, 6 and 7 from 16:00Z to 17:00Z, line 4, and one item on June 4 from 19:00Z to 20:30Z, line 11 |
| B: 4 − and 5 − and 6 − and 7 − and 8 − and 9 − and 10 − | One item on June 4 from 19:00Z to 20:30Z, line 4 |
| A: 3 + `METHOD:REPLY` and 7 − and 8 − and 9 − | One row without occurrences |
| A: 3 + `METHOD:CANCEL` and 7 − and 8 − and 9 = `STATUS:CANCELLED` | One row without occurrences |
| B: 3 + `METHOD:REQUEST` and 7 − and 8 − and 9 − | One item on June 4 from 19:00Z to 20:30Z |
| B: 3 + `METHOD:CANCEL` and 7 − and 8 − and 9 = `STATUS:CANCELLED` | One row without occurrences |
| A: 7 − | Row `Invalid(MissingStart)`, line 4 |
| A: 7 − and 8 − and 9 − | Row `Invalid(MissingStart)`, line 4 |
| A: 4 = `BEGIN:VTODO` and 7 − and 8 − and 10 = `END:VTODO` | Row `Invalid(MissingStart)`, line 4 |
| B: 13 + `SEQUENCE:+1` and 16 + `BEGIN:VEVENT`, `UID:a@example.com`, `RECURRENCE-ID:20240604T160000Z`, `STATUS:CANCELLED`, `END:VEVENT` | The moved series, since the cancelled override has the sequence 0 |

## Zones and daylight saving time

Compiling a row takes a **resolver**, from a name to a zone, an optional **projection
zone** for floating and DATE values, and a policy. The default policy is PRE_TRANSITION, the
rule of §3.3.5, as [for a fragment](rfc5545.md#which-clock-reading-counts). A policy of the
caller applies to every label of the row. Gaps and overlaps are treated as those profiles
say, and nothing here changes them.

The resolver has one operation, `zone(name)`, which returns a zone or an error. A caller can
supply a closure. `IanaZones` answers the names of the bundled data, spelled exactly.

* The name is the decoded TZID. A `/` in front is part of it. (Choice 37)
* An unknown name is `MissingZone`. It is never read as UTC, as floating or as the
  projection zone. Any other error of the resolver is the error of the row.
* The zone is used whatever its own name is, so a closure can map names of Windows zones.
  (Choice 38) The fragment is then also written with the name of the zone, or of each zone if
  DTEND or DUE has another TZID than DTSTART. Its limit
  applies to that text too, [after the zone is known](#faults-of-a-row).
* A zone from the resolver whose name contains `"` or a control character is `Invalid(Tzid)`, at
  the place of a `MissingZone`, because its name is written into the fragment and the overrides.
  HTAB is allowed. The projection zone's name is never written and isn't checked. No RFC says this:
  it is Occura's own rule. The alternative is `MissingZone`, as if the resolver had no such zone.
* Two TZIDs of one row whose zones have the same own name but different versions are
  `Invalid(Tzid)`, at the place where the second zone would be a `MissingZone`, because the
  fragment and the overrides tell zones apart by name. A closure
  that maps names can cause it beside a definition of the file. The alternative is to take one
  of the two zones, which can give a wrong time.
* A VTIMEZONE is not consulted, whether the name is known or not. That is the default mode, and
  [two others](#zones-from-a-vtimezone) use definitions. §3.2.19 says that one
  "MUST be specified" for each TZID. Its absence is no fault. (Choice 35)
* TZIDs are compared as they are written, once decoded. Two names are two time bases, also
  if the resolver gives one zone for both. So an EXDATE has to have the TZID of DTSTART. DTEND
  and DUE can have another one, and so can DTSTART in an override of one instance, [by the
  profile of overrides](rfc5545.md#time-bases). Each name is asked for by itself.
* Values without a TZID and without `Z`, and DATE values, use the projection zone. Without
  one the row is `MissingZone`.

**Which zone a row uses.** This is the zone of the series. A DTSTART or DTEND in another zone uses
its own for its label alone. With a master it is that of the master's basis. A UTC master uses
none. Without a master, or with an undated one:

1. The first override, in order, whose RECURRENCE-ID has a TZID gives the name.
2. Else, if one of the keys is floating or a DATE, it is the projection zone.
3. Else every key is in UTC. The kept overrides that are not cancelled are then taken in
   order, and the DTSTART and the DTEND or DUE of each. The first TZID gives the name.
4. Else there is no zone.

The zone is asked for when the basis of that value is checked, just after it is compared with the
values before it. That holds for the zone of the series and for one that a DTSTART or DTEND of an
override has for itself. A master asks for the zone of its DTSTART and then for that of its DTEND
or DUE. A missing zone is so a fault of the override that needs it first, and faults
before that value come first. This is the order of [the overrides](rfc5545.md#building-a-series).
A zone that the resolver returns stands for the given zone there, so an override's TZID is never
`MissingZone` because of the zone's own name.

| Input | Outcome |
|---|---|
| A: 7 = `DTSTART;TZID=Nowhere/Town:20240603T120000` and 8 − | Row `MissingZone`, line 4 |
| A: 7 = `DTSTART;TZID=Nowhere/Town:20240603T120000` and 8 − and 10 + `BEGIN:VEVENT`, `UID:b`, `DTSTART:20240603T160000Z`, `END:VEVENT` | Two rows. `MissingZone`, line 4, and one item, June 3 at 16:00Z with zero length |
| A: 7 = `DTSTART:20240603T120000` and 8 = `DURATION:PT1H` | Row `MissingZone`, line 4 |
| The same, projected to New York | The June series |
| A: 7 = `DTSTART:20240603T160000Z` and 8 = `DTEND:20240603T170000Z` | The June series |
| A: 7 = `DTSTART;TZID=America/New_York:20240603T160000Z` and 8 − | Row `Invalid(DateParameters)`, line 4 |
| A: 8 = `DTEND;TZID=Europe/London:20240603T180000` | The June series. 18:00 in London is 17:00Z |
| A: 8 = `DTEND:20240603T170000Z` | The June series |
| A: 8 = `DTEND:20240603T180000` | Row `Unsupported(MixedTimeBases)`, line 4 |
| A: 8 = `DTEND;TZID=Nowhere/Town:20240603T180000` | Row `MissingZone`, line 4 |
| B: 14 = `DTSTART;TZID=Europe/London:20240604T200000` | The moved series. 20:00 in London is 19:00Z |
| B: 13 = `RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=America/New_York:20240604T120000` and 14 = `DTSTART;TZID=Europe/London:20240604T200000` | Row `Unsupported(MixedTimeBases)`, line 11 |
| B: 4 − and 5 − and 6 − and 7 − and 8 − and 9 − and 10 − and 13 = `RECURRENCE-ID:20240604T160000Z` | One item on June 4 from 19:00Z to 20:30Z, by step 3 |

## Zones from a VTIMEZONE

A definition is a VTIMEZONE directly in a calendar object. This
section says when one is used, which faults it has and which zone it gives. The examples are [file
C](#notation-of-the-examples) in the mode *unknown names*, unless they name another mode.

### When a definition is used

The caller selects one of three modes for a stream. (Choice 44) In all three, let N be the name
that a row asks for at [the place where a zone is asked for](#zones-and-daylight-saving-time), and
O the object of the row.

| Mode | The zone for N |
|---|---|
| *resolver only*, the default | That of the resolver. No definition is examined |
| *unknown names* | That of the resolver. If its answer is `MissingZone`, that of the definition of N in O. If O has none, the error stays `MissingZone` |
| *always* | That of the definition of N in O. If O has none, that of the resolver |

* A row can ask for several names, one for DTSTART and one for DTEND for example. The mode applies
  to each by itself, so one can come from the resolver and the other from its definition.
* Any other error of the resolver is the error of the row, in the mode *unknown names* too.
  (Choice 45)
* A definition with a fault is still the definition of N. Its fault is the fault of the row, and
  the resolver is not asked in its place.
* A definition that no row asks for is not examined, and a fault in it has no effect. (Choice 46)
  [The nesting and the encoding](#content-lines) of every VTIMEZONE are checked in all modes, as
  faults of the stream.
* Definitions serve only the TZIDs of their own object. (RFC §3.8.3.1: "in the scope of an
  iCalendar object")
* A floating or DATE value uses the projection zone, never a definition. (RFC §3.2.19: floating
  "regardless of the existence of "VTIMEZONE" calendar components")
* The mode changes nothing else. A TZID without a definition is no fault by itself in any mode.
  (Choice 35)

**The name of a definition** is the value of its TZID property. A VTIMEZONE has a name if exactly
one well-formed line directly in it has the name TZID, that line has no control character and no
fault in [its parameters](#parameters), and the value is not empty. Otherwise it defines nothing
and is never examined. (Choice 48) The allowed VALUE is TEXT.

The value is TEXT, decoded [like a UID](#uid). It equals the TZID of a date if the two decoded
texts have the same octets. (Choice 49) A `/` in front is part of both.

| Input | Outcome |
|---|---|
| C, unchanged | The depot series |
| C, in the mode *resolver only* | Row `MissingZone`, line 19 |
| C, in the mode *always* | The depot series |
| C: 21 = `DTSTART;TZID=Annex:20240309T120000` | Row `MissingZone`, line 19 |
| C: 21 = `DTSTART;TZID=depot:20240309T120000` | Row `MissingZone`, line 19 |
| C: 21 = `DTSTART:20240309T120000` | Row `MissingZone`, line 19. No projection zone is given |
| C: 18 + `END:VCALENDAR`, `BEGIN:VCALENDAR`, `VERSION:2.0` | Row `MissingZone`, line 22. The definition is in the first object |
| C: 5 = `TZID:/example.org/Depot` and 21 = `DTSTART;TZID=/example.org/Depot:20240309T120000` | The depot series |
| C: 5 = `TZID;VALUE=TEXT;X-A=1:Depot` | The depot series |
| C: 5 = `TZID;X-A:Depot` | Row `MissingZone`, line 19 |
| C: 5 = `TZID:` | Row `MissingZone`, line 19 |
| C: 5 − | Row `MissingZone`, line 18 |
| C: 5 = `TZID:America/New_York` and 9 = `TZOFFSETFROM:x` and 21 = `DTSTART;TZID=America/New_York:20240309T120000`, in the mode *always* | Row `Invalid(IcalOffset)`, line 9 |

### Reading a definition

A definition is read when a row first asks for its name. Its lines are those directly in the
VTIMEZONE and those directly in its **observances**, the components STANDARD and DAYLIGHT directly
in it, in any case. Any other component in it, and any component in an observance, is skipped as
[everywhere](#components-and-nesting).

| Property | Where | Allowed VALUE | Status |
|---|---|---|---|
| TZID | VTIMEZONE | TEXT | Read, for the name. §3.8.3.1 |
| DTSTART | Observance | DATE-TIME | Read. Required, once. §3.6.5 |
| TZOFFSETFROM, TZOFFSETTO | Observance | UTC-OFFSET | Read. Each is required, once. §3.8.3.3, §3.8.3.4 |
| RRULE | Observance | RECUR | Read. At most one. §3.6.5 |
| RDATE | Observance | DATE-TIME | Read. Any number. §3.6.5 |
| EXDATE, EXRULE | Observance | | Refused. They are not in `tzprop` of §3.6.5. (Choice 57) |
| TZNAME, COMMENT, LAST-MODIFIED, TZURL and any other name, also a name of this table in another place | Both | | Skipped |

**An offset** is `+` or `-`, two digits of hours from 00 to 23, two of minutes from 00 to 59, and
optionally two of seconds from 00 to 59. `-0000` and `-000000` are not allowed. Anything else is
`Invalid(IcalOffset)`. (RFC §3.3.14) Seconds of 60 fit the grammar, which borrows `time-second`
from §3.3.12, but the text of §3.3.14 says that they "MUST NOT be 60".

**DTSTART and RDATE** hold clock readings without a zone. §3.8.2.4 asks for "a date with local
time without the "TZID" property parameter", and §3.6.5 for an RDATE "with local time value".
DTSTART holds one value. RDATE holds one or more, separated by commas. A line with a TZID is
`Invalid(IcalOnset)`. That is the first fault of the value, so a fault of any parameter comes
before it, that of VALUE included. Then each value is read from left to right, with the first of
these faults:

1. it ends in `Z` or `z`: `Invalid(IcalOnset)`,
2. it is not eight digits, `T` or `t` and six digits: `Invalid(DateTimeSyntax)`,
3. its seconds are 60: `Unsupported(LeapSecond)`,
4. there is no such date or time, or its year is 0000: `Invalid(DateOrTime)`.

**The RRULE** has [the faults of a rule](rfc5545.md#the-faults-of-a-rule) in steps 1 to 4 there,
for a start that is not a DATE. After them an UNTIL that is not in UTC is `Invalid(UntilType)`.
(RFC §3.3.10: in an observance it "MUST always be specified as a date with UTC time") The other
faults of step 5 there do not exist here.

**The faults of a definition** are found line by line, and the first one ends the reading. One
line has them in this order:

1. it comes after the 4,096th property directly in its VTIMEZONE or observance: `InputLimit`,
   counted as in [faults of one line](#faults-of-one-line),
2. it is malformed, or has a control character and is a property that is read:
   `Invalid(ContentLine)`,
3. it is an EXDATE or EXRULE in an observance: `Invalid(Property)`. Its parameters are not
   examined, and a control character in it is no fault,
4. it is a second DTSTART, TZOFFSETFROM or TZOFFSETTO in its observance: `Invalid(IcalRepeated)`.
   A second RRULE is `Unsupported(MultipleRules)`, (Choice 59)
5. it has a fault in [its parameters](#parameters),
6. it has a fault in its value.

Four faults come from a BEGIN or END line, at its place among the other lines:

| Found at | Fault | Error | Line |
|---|---|---|---|
| BEGIN of an observance | It is the 1,025th of the VTIMEZONE | `InputLimit` | That line |
| END of an observance | It has no DTSTART | `Invalid(MissingStart)` | The BEGIN line of the observance |
| END of an observance, after that | It has no TZOFFSETFROM or no TZOFFSETTO | `Invalid(IcalOffset)` | The BEGIN line of the observance |
| END of the VTIMEZONE | It has no observance | `Invalid(IcalObservance)` | The BEGIN line of the VTIMEZONE |

A malformed line fails the definition for the reason of Choice 8: it may be a broken RRULE.

**Several definitions of one name** in an object are read in the order of the file, each to its
end. Each after the first is compared with the first as soon as it is read. If the two are not
**equal as read**, the fault is `Invalid(IcalConflict)` and names the BEGIN line of the later one.
If all are equal, the first is used. (Choice 50)

Two definitions are equal as read if they have the same number of observances, and the first of
one equals the first of the other, the second the second and so on. Two observances are equal if
these are, whatever their names and the order of their lines:

* DTSTART, as a clock reading,
* TZOFFSETFROM and TZOFFSETTO, each as a number of seconds,
* RDATE, as the set of the clock readings of all its lines,
* RRULE: both have none, or both have the same parts with equal values. Case and the order of the
  parts do not count. INTERVAL is 1 and WKST is MO if it is missing. No other missing part is
  filled in, so a part that repeats what DTSTART implies makes a difference. A number is compared
  by its value, UNTIL as an instant, and a list as a set. In BYDAY an item is a number or none,
  and a day.

**The line of a fault** of a definition is a line of the definition, so it can come before the
line of the row. (Choice 47) Every row that asks for the name has the fault. It has the place of a
`MissingZone` in [the order of the faults of a row](#faults-of-a-row). The faults of [the
zone](#the-zone-of-a-definition) come after all of these.

| Input | Outcome |
|---|---|
| C: 6 = `begin:daylight` and 9 = `tzoffsetfrom;x-a=1;value=utc-offset:-050000` | The depot series |
| C: 10 + `BEGIN:X-A`, `Room 4`, `END:X-A` | The depot series |
| C: 10 + `BEGIN:X-A`, `X-B:<E9>`, `END:X-A` | Stream `Invalid(ContentLine)`, line 12 |
| C: 5 + `DTSTART:x` | The depot series. The line is not in an observance |
| C: 5 + `X_A:1` | Row `Invalid(ContentLine)`, line 6 |
| C: 8 + `Room 4` | Row `Invalid(ContentLine)`, line 9 |
| C: 9 = `TZOFFSETFROM:-05<01>00` | Row `Invalid(ContentLine)`, line 9 |
| C: 9 = `TZOFFSETFROM:-05` | Row `Invalid(IcalOffset)`, line 9 |
| C: 9 = `TZOFFSETFROM:-05:00` | Row `Invalid(IcalOffset)`, line 9 |
| C: 9 = `TZOFFSETFROM:-0000` | Row `Invalid(IcalOffset)`, line 9 |
| C: 9 = `TZOFFSETFROM:-2400` | Row `Invalid(IcalOffset)`, line 9 |
| C: 9 = `TZOFFSETFROM:-050060` | Row `Invalid(IcalOffset)`, line 9 |
| C: 9 = `TZOFFSETFROM;VALUE=TEXT:-0500` | Row `Unsupported(ValueType)`, line 9 |
| C: 9 = `TZOFFSETFROM:x` and 10 = `TZOFFSETTO:y` | Row `Invalid(IcalOffset)`, line 9 |
| C: 10 + `TZOFFSETTO:-0400` | Row `Invalid(IcalRepeated)`, line 11 |
| C: 9 − | Row `Invalid(IcalOffset)`, line 6 |
| C: 7 − and 9 − | Row `Invalid(MissingStart)`, line 6 |
| C: 7 − and 8 = `RRULE:FREQ=FORTNIGHTLY` | Row `Invalid(Frequency)`, line 7. The rule is read before the observance ends |
| C: 7 = `DTSTART;TZID=Depot:20230312T020000` | Row `Invalid(IcalOnset)`, line 7 |
| C: 7 = `DTSTART;TZID=:20230312T020000` | Row `Invalid(EmptyParameter)`, line 7 |
| C: 7 = `DTSTART:20230312T070000Z` | Row `Invalid(IcalOnset)`, line 7 |
| C: 7 = `DTSTART:20230312` | Row `Invalid(DateTimeSyntax)`, line 7 |
| C: 7 = `DTSTART;VALUE=DATE:20230312` | Row `Unsupported(ValueType)`, line 7 |
| C: 7 = `DTSTART;TZID=Depot;VALUE=DATE:20230312` | Row `Unsupported(ValueType)`, line 7. The parameters come before the value |
| C: 7 = `DTSTART:20230312T020060` | Row `Unsupported(LeapSecond)`, line 7 |
| C: 7 = `DTSTART:00000312T020000` | Row `Invalid(DateOrTime)`, line 7 |
| C: 8 = `RDATE:20240310T020000,20240310T070000Z` | Row `Invalid(IcalOnset)`, line 8 |
| C: 8 = `RDATE:20240310T020000,` | Row `Invalid(DateTimeSyntax)`, line 8 |
| C: 8 = `RDATE;VALUE=PERIOD:20240310T020000/PT1H` | Row `Unsupported(ValueType)`, line 8 |
| C: 8 = `RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=2SU;UNTIL=20300310T020000` | Row `Invalid(UntilType)`, line 8 |
| C: 8 = `RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=2SU;UNTIL=20300310` | Row `Invalid(UntilType)`, line 8 |
| C: 8 + `EXRULE;X-A:<01>` | Row `Invalid(Property)`, line 9 |
| C: 6 − and 7 − and 8 − and 9 − and 10 − and 11 − and 12 − and 13 − and 14 − and 15 − and 16 − and 17 − | Row `Invalid(IcalObservance)`, line 4 |
| C: 9 = `TZOFFSETFROM:x` and 23 = `RRULE:FREQ=FORTNIGHTLY` | Row `Invalid(Frequency)`, line 19. The fragment comes before its zone |
| C: 9 = `TZOFFSETFROM:x` and 24 + `BEGIN:VEVENT`, `UID:b`, `DTSTART:20240603T160000Z`, `END:VEVENT` | Two rows. `Invalid(IcalOffset)`, line 9, and one item, June 3 at 16:00Z with zero length, line 25 |
| C: 18 + a copy of lines 4 to 18 | The depot series |
| C: 18 + a copy of the unchanged lines 4 to 18 and 8 = `RRULE:FREQ=YEARLY;BYDAY=2SU;BYMONTH=3` | The depot series. The order of the parts does not count |
| C: 18 + a copy of the unchanged lines 4 to 18 and 7 = `DTSTART:20230312t020000` and 8 = `rrule:wkst=mo;byday=+2su;bymonth=03;interval=1;freq=yearly` and 9 = `TZOFFSETFROM:-050000` | The depot series |
| C: 18 + a copy of the unchanged lines 4 to 18 and 8 = `RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=2SU;BYHOUR=2` | Row `Invalid(IcalConflict)`, line 19. The two rules mean the same, and only one has BYHOUR |
| C: 18 + `BEGIN:VTIMEZONE`, `TZID:Depot`, `END:VTIMEZONE` | Row `Invalid(IcalObservance)`, line 19. The second is read to its end before it is compared |

### The zone of a definition

For an observance o let *from(o)* and *to(o)* be its two offsets in seconds east of UTC, and
*start(o)* its DTSTART. A clock reading is counted in seconds as if it were UTC, so a reading l
with the offset f is the instant l − f. *First* is 0001-01-01T00:00:00Z and *last* is
9999-12-31T23:59:59Z.

```
labels(o) = {start(o)} ∪ dates(o)          if o has no RRULE
            rule(o) ∪ dates(o)             if o has one
onsets(o) = {l − from(o) : l in labels(o), l − from(o) ≤ last}
```

* *dates(o)* are the values of its RDATE lines, also those before *start(o)*. (RFC §3.6.5)
* *rule(o)* are the labels that [the rule](rfc5545.md#development-branch-interpretations)
  generates from *start(o)* as a floating start, apart from its UNTIL: in years 1 to 9999, not
  before *start(o)*. With COUNT they are the first COUNT of these. With UNTIL they are those with
  l − *from(o)* ≤ UNTIL, inclusive. (RFC §3.6.5: "The "DTSTART" and the "TZOFFSETFROM" properties
  MUST be used when generating the onset") Days outside years 1 to 9999 take no position in a
  BYSETPOS, as [the engine contract](engine.md) says of every rule.
* A start that its rule does not generate is no onset and does not spend COUNT. (Choice 52) The
  rule still takes from it what its parts leave out, and its INTERVAL counts from the period that
  holds it. §3.8.5.3 leaves the set of such a rule undefined.
* No gap or overlap policy applies to an onset, because it is read with one fixed offset.

An onset x of o has the offset *to(o)*. The onsets of all observances are taken together, in the
order of time:

```
offset(t) = to(o)      for the last onset x ≤ t, where x is an onset of o
            from(o)    if no onset is ≤ t, where o has the earliest onset
```

* The offset changes at the onset itself. (Choice 64) §3.6.5 takes the last onset "before the time
  in question", which by the letter keeps the old offset for the instant of the onset. But its
  example gives rules "since April 30, 1967 at 03:00:00 EDT", which is the onset at 02:00 EST with
  the new offset.
* Before the first onset the TZOFFSETFROM of that onset holds. (Choice 51) If several observances
  have the earliest onset, the first of them in the file gives it.
* After the last onset its TZOFFSETTO holds without end. (RFC §3.6.5)
* TZOFFSETFROM has no other use. It need not equal the offset in force before the onset. (Choice
  53)
* Observances overlap freely. Each onset ends the observance before it, whichever component that
  came from.
* STANDARD, DAYLIGHT and TZNAME have no effect on any answer. A zone has offsets and no names, so
  an onset that repeats the offset in force changes nothing, also if its TZNAME is new. (Choice
  58)

The zone is a table: the offset at *first*, and a change at each t after *first* with offset(t) ≠
offset(t − 1), to offset(t). An onset that does not change the offset is not in it. (Choice 55) An
onset at or before *first* counts for the offset at *first*. (Choice 61)

The name of the zone is the name of the definition. Its version is `vtimezone-` and 16 lowercase
hexadecimal digits. They are the 64-bit FNV-1a hash (offset basis cbf29ce484222325, prime
100000001b3) of an ASCII text: the offset at *first* in seconds, and for each change `;`, its Unix
time, `,` and its new offset. All numbers are decimal, with `-` if negative and no other sign or
zeros in front. Two definitions with the same offsets at all times so have one version. (Choice
63)

**The faults of the zone** are looked for in this order, after the faults of reading. Each names
the BEGIN line of the VTIMEZONE:

1. [the weighted periods](#periods-of-a-definition) are more than 1,000,000: `InputLimit`,
2. [the days of its periods](#periods-of-a-definition) are more than 16,000,000: `InputLimit`,
3. the sum over all o of the size of *onsets(o)* is more than 65,536: `InputLimit`. An onset at or
   before *first* counts, and so does one that does not change the offset,
4. there is no onset at all: `Invalid(IcalObservance)`, (Choice 62)
5. two observances have an onset at one instant, with different TZOFFSETTO:
   `Invalid(IcalConflict)`. An onset at or before *first* counts here too, (Choice 54)
6. two neighbouring changes of the table are less than 172,800 seconds, 48 hours, apart:
   `Unsupported(TransitionSpacing)`. (Choice 56)

**Gaps and overlaps** of such a zone are those of its table. At a change from a to b seconds at
the instant x, the readings from x + a up to but without x + b do not occur if b > a, and those
from x + b up to but without x + a occur twice if b < a. [The
policies](engine.md#resolution-and-sets) treat them as in any other zone.

| Input | Outcome |
|---|---|
| C: 21 = `DTSTART;TZID=Depot:20240309T023000` | March 9 and 10 from 07:30Z to 08:30Z, and March 11 from 06:30Z to 07:30Z. The reading of March 10 is in the gap |
| C: 21 = `DTSTART;TZID=Depot:20240309T023000`, with the policy LITERAL_CLOCK | March 9 from 07:30Z to 08:30Z, and March 11 and 12 from 06:30Z to 07:30Z. The skipped reading spends no COUNT |
| C: 21 = `DTSTART;TZID=Depot:20241102T013000` | November 2 and 3 from 05:30Z to 06:30Z, and November 4 from 06:30Z to 07:30Z. The first of the two readings of November 3 counts |
| C: 21 = `DTSTART;TZID=Depot:20241103T023000` and 23 − | One item, November 3 from 07:30Z to 08:30Z |
| C: 15 = `TZOFFSETFROM:-0500` and 21 = `DTSTART;TZID=Depot:20241103T023000` and 23 − | One item, November 3 from 06:30Z to 07:30Z. The onset is at 07:00Z, and 02:30 occurs twice |
| C: 8 − and 14 − | March 9, 10 and 11 from 17:00Z to 18:00Z. The last onset is that of November 5, 2023 |
| C: 8 = `RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=2SU;UNTIL=20240310T070000Z` | The depot series |
| C: 8 = `RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=2SU;UNTIL=20240310T065959Z` | March 9, 10 and 11 from 17:00Z to 18:00Z |
| C: 7 = `DTSTART:16010101T020000` and 8 = `RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=2SU;COUNT=424` | The depot series. The 424th instance is that of 2024 |
| C: 7 = `DTSTART:16010101T020000` and 8 = `RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=2SU;COUNT=423` | March 9, 10 and 11 from 17:00Z to 18:00Z |
| C: 7 = `DTSTART:16010311T020000` and 8 = `RRULE:FREQ=YEARLY;BYDAY=SU;BYMONTH=3;BYSETPOS=2` and 13 = `DTSTART:16011104T020000` and 14 = `RRULE:FREQ=YEARLY;BYDAY=SU;BYMONTH=11;BYSETPOS=1` | The depot series. The two rules have 520,738 weighted periods |
| C: 8 = `RRULE:FREQ=YEARLY;BYHOUR=0,6,12,18;BYSETPOS=-1` | Row `InputLimit`, line 4. Its 7,977 periods have the weight 1,464 |
| C: 7 = `DTSTART:00010101T000000` and 8 = `RRULE:FREQ=WEEKLY;WKST=SU;BYDAY=SU,MO;BYSETPOS=1;UNTIL=00010102T000000Z` and 12 − and 13 − and 14 − and 15 − and 16 − and 17 − | March 9, 10 and 11 from 16:00Z to 17:00Z. The only onset is that of January 1 of year 1, a Monday |
| C: 7 = `DTSTART:99991227T000000` and 8 = `RRULE:FREQ=WEEKLY;BYDAY=FR,SA;BYSETPOS=-1` and 12 − and 13 − and 14 − and 15 − and 16 − and 17 − | March 9, 10 and 11 from 17:00Z to 18:00Z. The only onset is that of December 31, 9999, a Friday |
| C: 8 = `RDATE:20240310T020000,20250309T020000` | The depot series |
| C: 7 = `DTSTART:20240310T020000` and 8 = `RDATE:20230312T020000` | The depot series |
| C: 16 = `TZOFFSETTO:-045602` | March 9 from 16:56:02Z to 17:56:02Z, and March 10 and 11 from 16:00Z to 17:00Z |
| C: 17 + `BEGIN:DAYLIGHT`, `DTSTART:20240201T000000`, `TZOFFSETFROM:-0500`, `TZOFFSETTO:-0300`, `END:DAYLIGHT` | March 9 from 15:00Z to 16:00Z, and March 10 and 11 from 16:00Z to 17:00Z |
| C: 17 + `BEGIN:STANDARD`, `DTSTART:20231105T010000`, `TZOFFSETFROM:-0500`, `TZOFFSETTO:-0500`, `END:STANDARD` | The depot series. Two observances have the onset 2023-11-05T06:00Z, with one offset |

### Periods of a definition

Two limits bound the work of finding onsets. Without BYSETPOS every label of a rule from its start
on is an onset, so [the limit on onsets](#limits-of-a-definition) ends the search. What is left
are periods without a label, which this limit counts. With BYSETPOS the whole set of a period has
to be known for a single onset, so each period counts as often as its set can have labels. (Choice
60)

The number is found by arithmetic, from *start(o)* and the parts of the rule. COUNT has no effect
on it, and no rule is expanded for it.

```
end(o)     = 9999-12-31T23:59:59                              without UNTIL
             min(UNTIL + from(o), 9999-12-31T23:59:59)        with UNTIL
periods(o) = 0                                                if end(o) < start(o)
             ⌊(p(end(o)) − p(start(o))) / INTERVAL⌋ + 1       otherwise
weight(o)  = 1                                                without BYSETPOS
             days(o) × n(BYHOUR) × n(BYMINUTE) × n(BYSECOND)  with BYSETPOS
```

Both ends are clock readings and both are inclusive. For a reading in the year y, the month m, on
the day d counted from 0001-01-01 as day 0, a Monday, and s seconds after that day began at 00:00:

| FREQ | p |
|---|---|
| YEARLY | y |
| MONTHLY | 12 y + m |
| WEEKLY | ⌊(d − w) / 7⌋, with w from 0 for WKST=MO to 6 for WKST=SU. Without WKST, w is 0 |
| DAILY | d |
| HOURLY | ⌊(86,400 d + s) / 3,600⌋ |
| MINUTELY | ⌊(86,400 d + s) / 60⌋ |
| SECONDLY | 86,400 d + s |

For each FREQ, *days(o)* is 366 for YEARLY without BYMONTH, 31 × n(BYMONTH) for YEARLY with it, 31
for MONTHLY, 7 for WEEKLY and 1 for the others. n(X) is the number of different values of the part
X, and 1 if the rule has no such part. Other parts have no effect. The weight is never less than
the largest set of a period, and can be more.

The **weighted periods** of a definition are the sum of *periods(o)* × *weight(o)* over its
observances with an RRULE. The sum is at most 1,000,000. In file C each rule has 9,999 − 2,023 + 1
= 7,977 periods of the weight 1.

* A yearly rule for the last Sunday of October in the form
  `FREQ=YEARLY;BYDAY=SU;BYMONTH=10;BYSETPOS=-1`, from 1601, has 8,399 periods of the weight 31,
  260,369 in all. A definition with two such rules has 520,738.
* A daily rule from January 1, 1970 without an end has 2,932,897 periods and is refused.
* `FREQ=YEARLY;BYDAY=SU,MO,TU,WE,TH,FR,SA;BYSETPOS=-1` from 2023, with BYHOUR from 0 to 23,
  BYMINUTE from 0 to 59 and BYSECOND from 0 to 59, has 7,977 periods of the weight 366 × 86,400 =
  31,622,400 and is refused.

A further limit bounds the time. A period is searched day by day, with or without a label, so
each period counts with its days, whatever the other parts of the rule. (Choice 60)

```
searched(o) = periods(o) × 366     for YEARLY
              periods(o) × 31      for MONTHLY
              periods(o) × 7       for WEEKLY
              periods(o)           for the others
```

*periods(o)* is the number defined above, before any weight, so INTERVAL, UNTIL and WKST count as
they do there. No other part has an effect: COUNT has none, and neither has BYSETPOS or a list. Each
period counts whole, also a year of 365 days, a shorter month, and one that the rule or the supported
years begin or end in.

The **days of the periods** of a definition are this second sum, that of *searched(o)* over its
observances with an RRULE. The sum is at most 16,000,000. Like the first sum, it is that of one
definition: a definition of another name does not count, and of several equal ones of one name only
the first does. On one machine a day took 50 to 80 nanoseconds.

* A definition as Outlook writes it, with one yearly rule for each of its two observances, both from
  1601 without an end, has 2 × 8,399 × 366 = 6,148,068 days. File C has 2 × 7,977 × 366 = 5,839,164.
* Five yearly rules from 1601 without an end have 15,370,170 days. Six have 18,444,204 and are
  refused.

### Limits of a definition

These are inclusive, like [the others](#limits), and one past each is `InputLimit` of the row. A
limit on properties or parameters holds here as in an event.

| Limit | Number | What counts |
|---|---|---|
| Observances of a definition | 1,024 | STANDARD and DAYLIGHT together |
| Weighted periods of a definition | 1,000,000 | [The first sum](#periods-of-a-definition) |
| Days of the periods of a definition | 16,000,000 | [The second sum](#periods-of-a-definition) |
| Onsets of a definition | 65,536 | The sum of step 3 of [the faults of the zone](#the-zone-of-a-definition) |

| Input | At the limit | One past it |
|---|---|---|
| C: 17 + *n* times `BEGIN:STANDARD`, `DTSTART:20231105T020000`, `TZOFFSETFROM:-0400`, `TZOFFSETTO:-0500`, `END:STANDARD` | 1,022: the depot series | 1,023: Row `InputLimit`, line 5,128 |
| C: 10 + *n* lines `COMMENT:x` | 4,092: the depot series | 4,093: Row `InputLimit`, line 4,103 |
| C: 7 = `DTSTART:19700101T000000` and 8 = `RRULE:FREQ=DAILY;BYMONTH=1;BYMONTHDAY=1;UNTIL=`*d*`T000000Z` and 9 = `TZOFFSETFROM:+0000` and 10 = `TZOFFSETTO:+0000` and 12 − and 13 − and 14 − and 15 − and 16 − and 17 − | *d* = 47071128: March 9, 10 and 11 from 12:00Z to 13:00Z | *d* = 47071129: Row `InputLimit`, line 4 |
| C: 7 = `DTSTART:19700101T000000` and 8 = `RRULE:FREQ=DAILY;BYMONTH=1;BYMONTHDAY=1;BYHOUR=0,12;BYSETPOS=1;UNTIL=`*d*`T000000Z` and 9 = `TZOFFSETFROM:+0000` and 10 = `TZOFFSETTO:+0000` and 12 − and 13 − and 14 − and 15 − and 16 − and 17 − | *d* = 33381214: March 9, 10 and 11 from 12:00Z to 13:00Z | *d* = 33381215: Row `InputLimit`, line 4 |
| C: 7 = `DTSTART:19700101T000000` and 8 = `RRULE:FREQ=DAILY;UNTIL=`*d*`T000000Z` and 9 = `TZOFFSETFROM:+0000` and 10 = `TZOFFSETTO:+0000` and 12 − and 13 − and 14 − and 15 − and 16 − and 17 − | *d* = 21490606: March 9, 10 and 11 from 12:00Z to 13:00Z | *d* = 21490607: Row `InputLimit`, line 4 |

In the third row the rule has a period for each day. From January 1, 1970 to January 1, 4370 are
six cycles of 146,097 days, 876,582 days. From there to January 1, 4707 are 337 years with 81 leap
days, 123,086 days. November 28 is 331 days later. That makes 999,999 days and 1,000,000 periods.
In the fourth each day has the weight 2, for two hours. From January 1, 1970 to January 1, 3170
are three cycles, 438,291 days. From there to January 1, 3338 are 168 years with 41 leap days,
61,361 days. December 14 is 347 days later. That makes 499,999 days, 500,000 periods and the sum
1,000,000. One day more makes 1,000,002. In the last row, from January 1, 1970 to January 1, 2149
are 179 years with 44 leap days, 65,379 days, and June 6 is 156 days later. That makes 65,535 days
and 65,536 onsets, one a day. None of the three has a change of offset.

### Derivations

These are the instants of file C and of the examples that are harder to follow.

* **The depot series.** March 2024 began on a Friday, so its second Sunday is March 10. The onset
  is 02:00 with −05:00, 07:00Z. Noon on March 9 has the offset −05:00 and is 17:00Z. Noon on March
  10 and 11 has −04:00 and is 16:00Z.
* **The other onset.** November 2024 began on a Friday, so its first Sunday is November 3. The
  onset is 02:00 with −04:00, 06:00Z. The readings from 01:00 to 01:59:59 occur twice.
* **A TZOFFSETFROM that disagrees.** With −05:00 that onset is 07:00Z. The offset in force before
  it is still −04:00, from the DAYLIGHT observance. The readings from 02:00 to 02:59:59 occur
  twice, and 02:30 is first 06:30Z.
* **An overlapping observance.** The onset of February 1, 2024 is 00:00 with −05:00, 05:00Z. Its
  −03:00 holds until March 10 at 07:00Z, so noon on March 9 is 15:00Z.
* **A start in 1601.** January 1, 1601 was a Monday and no Sunday in March or November, so
  `DTSTART:16010101T020000` with either rule of file C is no onset. If it were, the two
  observances would have onsets at 06:00Z and 07:00Z on that day, less than 48 hours apart.
* **The count.** From 1601 to 2024 are 424 years, and the rule gives one onset in each.
* **A version.** A definition with a single observance from +0100 to +0100 has the text `3600` and
  the version `vtimezone-738d78024b6d673c`. One with −05:00, a change to −04:00 at
  2023-03-12T07:00:00Z and one to −05:00 at 2023-11-05T06:00:00Z has the text
  `-18000;1678604400,-14400;1699164000,-18000` and the version `vtimezone-7fe0f7086ebc9de3`.

## Faults

A fault is an error and a line. Existing reasons keep their meaning. These are new. The
packages that add the reader add them, and may change the names but not the error class:

| Reason | Meaning |
|---|---|
| `IcalStructure` | BEGIN and END do not nest, or a line is outside every object |
| `IcalVersion` | VERSION is not 2.0 |
| `IcalScale` | CALSCALE is not GREGORIAN |
| `IcalRepeated` | A property occurs twice that may occur once |
| `IcalUid` | The UID of an override is missing or empty |
| `IcalSequence` | SEQUENCE is no integer in its range |
| `IcalMaster` | Two components of one series have no RECURRENCE-ID |
| `IcalOffset` | TZOFFSETFROM or TZOFFSETTO is missing or is no UTC offset |
| `IcalOnset` | DTSTART or RDATE of an observance is not a local time without a TZID |
| `IcalObservance` | A VTIMEZONE has no observance, or no onset |
| `IcalConflict` | Two definitions of one TZID differ, or two observances give one onset different offsets |

### Faults of one line

A property that is read can have these faults, reported in this order:

1. it is not among the first 4,096 properties directly in its component: `InputLimit`. Every
   content line that is not structure counts, whether read, skipped or malformed, also one that
   is not UTF-8,
2. the line is malformed, or has a control character: `Invalid(ContentLine)`,
3. its component cannot have it: `Invalid(Property)`. (Choice 14) That is DTEND in a VTODO,
   DUE in a VEVENT, and DTEND, DUE and DURATION in a VJOURNAL,
4. it occurs a second time: `Invalid(IcalRepeated)`. (Choice 15) This concerns VERSION,
   CALSCALE, METHOD and RECURRENCE-ID, and in an override also
   DTSTAMP, DTSTART, DTEND, DUE and DURATION. In a master the fragment profile has its own
   errors for the time properties,
5. [its parameters](#parameters), and a missing `:`,
6. its value: an empty UID of an override is `Invalid(IcalUid)`. SEQUENCE and DTSTAMP are
   [above](#overrides),
7. for UID and STATUS, another value than on an earlier line of that name: `Invalid(IcalRepeated)`.
   (Choice 15) UIDs are compared once decoded, and the values of STATUS without regard to case.

The first two also hold for a property that is skipped, except for the control character.
EXRULE is examined like a skipped property, and so are RRULE, RDATE and EXDATE in an override: no
control character, parameter or value in them is a fault. All of these name the line itself. The value of
a time property or of RECURRENCE-ID comes after these. Where in the order of the row
all of them are reported is said [below](#faults-of-a-row).

### Faults of the stream

The first one ends the reading, and the stream gives no rows. The size is checked before
anything is read. After that the order is that of the place where a fault is *found*,
line by line.

| Fault | Error | Line | Found |
|---|---|---|---|
| The stream is too large | `InputLimit` | 1 | First |
| No object at all | `Invalid(IcalStructure)` | 1 | At the end |
| A line outside every object | `Invalid(IcalStructure)` | The line | There |
| [A fault in the nesting](#components-and-nesting) | `Invalid(IcalStructure)` | The BEGIN or END line | There |
| A component is still open | `Invalid(IcalStructure)` | The BEGIN line of the innermost open one | At the end |
| Nesting too deep | `InputLimit` | The BEGIN line | There |
| A fault of one line directly in an object | As above | The line | There |
| A line that is not UTF-8 in a skipped component outside a VEVENT, VTODO or VJOURNAL that is read | `Invalid(ContentLine)` | The line | There |
| VERSION or CALSCALE with another value | `Unsupported` | The line | There |
| Too many rows | `InputLimit` | The BEGIN line of the component that starts the row | At its END line |

Of two faults on one BEGIN line the nesting comes before the depth.

### Faults of a row

A row does not affect the others. (RFC does not say. [Overrides](rfc5545.md#building-a-series)
decide that one faulty component fails its whole series) The first fault in these steps is
the one reported.

1. **The lines.** The components are taken in order, and in each its lines in their order:
   * the first two faults of one line, for every property, but without the control character in
     an override's RECURRENCE-ID, SEQUENCE, DTSTAMP, DTSTART, DTEND, DUE and DURATION,
   * a line that is not UTF-8 in a component skipped inside it,
   * the other faults of one line, for UID and STATUS, and in a master also for the time
     properties. In an override those of the seven properties above wait for step 4.

   After the lines of an override comes its missing UID, `Invalid(IcalUid)`, which names the BEGIN
   line.
2. **A second master.** `Invalid(IcalMaster)`, naming the BEGIN line of the second component
   without RECURRENCE-ID.
3. **The master**, unless it is undated: the faults of [its fragment](#the-fragment-of-a-master),
   then those of its zones, then `InputLimit` for the fragment with the zones' own names, then those
   of compiling it. They name the BEGIN line of the master. (Choice 33)
4. **The overrides**, by steps 2 to 5 of [building a series](rfc5545.md#building-a-series), in the
   order given there. Too many name the BEGIN line of the first one beyond the limit.

Steps 3 and 5 there each take one override after the other, and finish one before the next. Read
from lines, they are:

* **Step 3 there**, for every override, a cancelled or dropped one included:
  1. the faults of one line of the first RECURRENCE-ID. The parameters have to be read before RANGE,
  2. a bad RANGE value,
  3. an RRULE, RDATE, EXDATE or EXRULE, `Unsupported(Property)`,
  4. the value of the key, its basis, and its zone if this value names it,
  5. a second RECURRENCE-ID, with its faults of one line in their order: a control character in
     it is `Invalid(ContentLine)`, and otherwise it is `Invalid(IcalRepeated)`. Its parameters and
     value are not read,
  6. the label of the key,
  7. SEQUENCE, then DTSTAMP. For each, the lines in their order, with their faults of one line and
     of the value.
* **Step 4 there**, once every override has been through step 3: a SEQUENCE with several values
  that has to decide, and then an empty DTSTAMP that has to. Each names its line.
* **Step 5 there**, for every override that is kept and not cancelled:
  1. the lines of DTSTART, then those of DTEND and DUE together, then those of DURATION. For each
     line, in their order: its faults of one line, its value, its basis, and its zone if this value
     names it or has a zone of its own,
  2. the comparisons and labels that are listed there after the faults of the three properties.

A fault of one line, a repeated property included, and a fault of a value name the line of the
property. Every other fault of an override, with that of its RANGE, basis or zone, names its BEGIN
line. A negative DURATION is a fault of its value. A dropped or a cancelled
override reports nothing of step 5 there, also no control character in its DTSTART.

Step 1 lets a reader refuse a component that it cannot read before it compiles anything. (Choice 32)

| Input | Outcome |
|---|---|
| B: 13 = `RECURRENCE-ID;TZID=:20240604T120000` | Row `Invalid(EmptyParameter)`, line 13 |
| B: 7 = `DTSTART;TZID=America/New_York:2024` and 13 = `RECURRENCE-ID;TZID=:20240604T120000` | Row `Invalid(DateTimeSyntax)`, line 4. The master comes before the overrides |
| B: 7 = `DTSTART;TZID=America/New_York:2024` and 15 + `Room 4` | Row `Invalid(ContentLine)`, line 16 |
| A: 8 = `DTEND;TZID=America/New_York:20240603T120000` | June 3 to 7 at 16:00Z with zero length |
| A: 8 = `DTEND;TZID=America/New_York:20240603T115959` | Row `Invalid`, line 4 |
| A: 8 = `DURATION:PT0S` | June 3 to 7 at 16:00Z with zero length |
| A: 9 = `RRULE:FREQ=DAILY;COUNT=5;` | The June series |
| A: 9 = `RRULE:FREQ=DAILY;UNTIL=20240602T160000Z` | One row without occurrences |
| A: 5 = `UID:` | The June series |
| A: 5 + `UID:a@example.com` | The June series |
| B: 12 = `UID:` | Two rows. The June series, line 4, and `Invalid(IcalUid)`, line 12 |
| A: 5 + `UID:b` | Row `Invalid(IcalRepeated)`, line 6 |
| B: 13 + `RECURRENCE-ID:20240604T160000Z` | Row `Invalid(IcalRepeated)`, line 14 |
| A: 9 + `DTSTART:20240603T160000Z` | Row `Unsupported(MixedTimeBases)`, line 4 |
| A: 9 + `DTSTART;TZID=America/New_York:20240604T120000` | Row `Invalid(DuplicateStart)`, line 4. The basis is compared first |
| A: 9 + `RRULE:FREQ=WEEKLY` | Row `Unsupported(MultipleRules)`, line 4 |
| A: 9 = `RRULE:FREQ=DAILY;UNTIL=20240607` | Row `Invalid(UntilType)`, line 4 |
| A: 9 = `RRULE:FREQ=WEEKLY;BYDAY=TU;COUNT=5` | Row `Unsynchronized`, line 4 |
| A: 9 = `RRULE:FREQ=DAILY;X-A=1` | Row `Unsupported(RulePart)`, line 4, by [the faults of a rule](rfc5545.md#the-faults-of-a-rule) |
| A: 9 + `RDATE;VALUE=PERIOD:20240610T160000Z/PT2H` | June 3 to 7 from 16:00Z to 17:00Z, and June 10 from 16:00Z to 18:00Z |
| A: 9 + `RDATE;VALUE=PERIOD:20240604T160060Z/PT0S` | Row `Unsupported(LeapSecond)`, line 4. The start of a period is read before its end |
| A: 9 + `RDATE;VALUE=PERIOD:20240604T160060Z` | Row `Invalid`, line 4. Without a `/` it is no period, whatever its second |
| A: 9 + `EXDATE;VALUE=PERIOD:20240604T160000Z/PT2H` | Row `Unsupported(ValueType)`, line 10 |
| A: 9 + `EXDATE:20240604T160000Z` | June 3, 5, 6 and 7 from 16:00Z to 17:00Z |
| B: 13 + `DTSTAMP:20240601T000000` | Row `Unsupported(ExpectedUtc)`, line 14 |
| B: 13 + `DTSTAMP:` | The moved series |
| B: 13 + `DTSTAMP:2024` | Row `Unsupported(ExpectedUtc)`, line 14 |
| B: 13 + `DTSTAMP:2024Z` | Row `Invalid(DateTimeSyntax)`, line 14 |
| B: 13 + `DTSTAMP:20240630T235960Z` | Row `Unsupported(LeapSecond)`, line 14 |
| B: 13 + `DTSTAMP:20240230T000000Z` | Row `Invalid(DateOrTime)`, line 14 |
| B: 13 + `DTSTAMP:20240601t000000z` | The moved series |
| B: 13 + `DTSTAMP;TZID=America/New_York:20240601T000000Z` | The moved series |
| B: 13 + `SEQUENCE:-1` | Row `Invalid(IcalSequence)`, line 14 |
| B: 13 + `SEQUENCE:1`, `SEQUENCE:1` | The moved series |
| B: 13 + `SEQUENCE:-0` | The moved series |
| B: 13 + `SEQUENCE:2147483647` | The moved series |
| B: 13 + `SEQUENCE:2147483648` | Row `Invalid(IcalSequence)`, line 14 |
| B: 13 = `RECURRENCE-ID;TZID=America/New_York:2024` | Row `Invalid(DateTimeSyntax)`, line 13 |
| B: 13 = `RECURRENCE-ID:20240604T160000Z,20240605T160000Z` | Row `Invalid(DateTimeSyntax)`, line 13 |
| B: 13 = `RECURRENCE-ID;TZID=America/New_York:2024` and 15 + `RRULE:FREQ=DAILY` | Row `Unsupported(Property)`, line 11 |
| B: 13 + `RECURRENCE-ID:20240604T160000Z`, `SEQUENCE:one` | Row `Invalid(IcalRepeated)`, line 14 |
| B: 13 + `RECURRENCE-ID:2024<01>` | Row `Invalid(ContentLine)`, line 14 |
| B: 13 + `RECURRENCE-ID;TZID=:2024` | Row `Invalid(IcalRepeated)`, line 14 |
| B: 13 = `RECURRENCE-ID;RANGE=THISANDPRIOR;TZID=America/New_York:20240604T120000` | Row `Unsupported(Parameter)`, line 11 |
| B: 13 = `RECURRENCE-ID;RANGE=ALL;TZID=America/New_York:20240604T120000` | Row `Invalid(Parameter)`, line 11 |
| B: 13 = `RECURRENCE-ID;VALUE=DATE:20240604` | Row `Unsupported(MixedTimeBases)`, line 11 |
| B: 15 + `RRULE:FREQ=DAILY` | Row `Unsupported(Property)`, line 11 |
| B: 15 + `RRULE:FREQ=DAILY<01>` | Row `Unsupported(Property)`, line 11 |
| B: 15 + `RDATE;VALUE=TIME;X-A:1` | Row `Unsupported(Property)`, line 11 |
| B: 13 = `RECURRENCE-ID;RANGE=ALL;VALUE=TIME:120000` | Row `Unsupported(ValueType)`, line 13. The parameters are read before RANGE is judged |
| B: 13 = `RECURRENCE-ID;TZID=America/New_York:20240604T160000Z` | Row `Invalid(DateParameters)`, line 13 |
| B: 14 − and 15 = `DTEND:20240604T180000Z` | June 3 to 7 from 16:00Z to 17:00Z, but June 4 to 18:00Z |
| B: 4 − and 5 − and 6 − and 7 − and 8 − and 9 − and 10 − and 13 = `RECURRENCE-ID:20240604T120000` and 14 − and 15 − and 16 + `BEGIN:VEVENT`, `UID:a@example.com`, `RECURRENCE-ID;TZID=Nowhere/Town:20240605T120000`, `END:VEVENT`, projected to New York | Row `Unsupported(MixedTimeBases)`, line 8, and not `MissingZone` |
| B: 13 = `RECURRENCE-ID;VALUE=DATE:20240604Z` | Row `Invalid(DateParameters)`, line 13 |
| B: 4 − and 5 − and 6 − and 7 − and 8 − and 9 − and 10 − and 13 = `RECURRENCE-ID:20240604T160000Z` and 14 = `DTSTART:20240604T190000Z` | One item on June 4 from 19:00Z to 20:30Z |
| B: 4 − and 5 − and 6 − and 7 − and 8 − and 9 − and 10 − and 13 = `RECURRENCE-ID:20240604T160000Z` and 14 = `DTSTART:20240604T190000Z` and 15 = `DTEND;TZID=Nowhere/Town:20240604T163000` | Row `MissingZone`, line 4 |
| B: 14 = `DTSTART;TZID=America/New_York:20240604T150060` | Row `Unsupported(LeapSecond)`, line 14 |
| B: 15 + `EXRULE:FREQ=DAILY`, `STATUS:CANCELLED` | Row `Unsupported(Property)`, line 11 |
| B: 14 = `DTSTART;TZID=America/New_York:2024` | Row `Invalid(DateTimeSyntax)`, line 14 |
| B: 14 = `DTSTART;TZID=America/New_York:2024` and 15 + `STATUS:CANCELLED` | June 3, 5, 6 and 7 from 16:00Z to 17:00Z |
| B: 14 = `DTSTART:2024<01>` and 15 + `STATUS:CANCELLED` | June 3, 5, 6 and 7 from 16:00Z to 17:00Z |
| B: 14 = `DTSTART:20240604T150000` and 15 = `DTEND:2024` | Row `Unsupported(MixedTimeBases)`, line 11. DTSTART comes before DTEND |
| B: 14 = `DTSTART:20240604T150000` and 16 + `BEGIN:VEVENT`, `UID:a@example.com`, `RECURRENCE-ID:20240605T160000Z`, `DTSTART:2024`, `END:VEVENT` | Row `Unsupported(MixedTimeBases)`, line 11. The first override comes before the second |
| B: 14 = `DTEND:2024` and 15 = `DTSTART;TZID=America/New_York:2024` | Row `Invalid(DateTimeSyntax)`, line 15. DTSTART comes first, whatever the order of the lines |
| B: 15 + `DTEND;TZID=America/New_York:20240604T170000` | Row `Invalid(IcalRepeated)`, line 16 |
| B: 15 = `DTEND;TZID=America/New_York:20240604T140000` | Row `Invalid`, line 11 |
| B: 15 = `DUE;TZID=America/New_York:20240604T163000` | Row `Invalid(Property)`, line 15 |
| B: 4 − and 5 − and 6 − and 7 − and 8 − and 9 − and 10 − and 13 = `RECURRENCE-ID;TZID=Nowhere/Town:20240604T120000` | Row `MissingZone`, line 4 |
| B: 4 − and 5 − and 6 − and 7 − and 8 − and 9 − and 10 − and 13 = `RECURRENCE-ID;TZID=Nowhere/Town:20240604T120000` and 15 + `RDATE:20240604T160000Z` | Row `Unsupported(Property)`, line 4. The zone is needed later |
| B: 9 + `Room 4` and 10 + `BEGIN:VEVENT`, `UID:b`, `DTSTART:20240603T160000Z`, `END:VEVENT` | Two rows. `Invalid(ContentLine)`, line 10, and one item, June 3 at 16:00Z with zero length |

## Limits

All limits are inclusive: the number itself is accepted and one more is `InputLimit`. They are
Choices of Occura. The alternative to each is no limit, or another number. RFC 5545 gives
none.

| Limit | Number | What counts | Fails |
|---|---|---|---|
| Text of one stream | 16,777,216 octets | Every octet, line ends and a U+FEFF included | The stream |
| Nesting | 8 open components | VCALENDAR is the first. Skipped components count | The stream |
| Rows of one stream | 65,536 | Those with a fault, too | The stream |
| Properties directly in one component | 4,096 | See [faults of one line](#faults-of-one-line). Not in a skipped component | The row, or the stream for a VCALENDAR |
| Parameters of one property | 64 | Skipped ones included. Only on a property that is read | The same |
| Overrides of one series | 65,536 | [Every one that is given](rfc5545.md#building-a-series) | The row |
| Fragment of a master | 65,536 octets | [The text above](#the-fragment-of-a-master) | The row |
| Observances in one VTIMEZONE | 1,024 | See [the limits of a definition](#limits-of-a-definition). In the default mode a VTIMEZONE is skipped, so nothing reaches it | The row |
| Onsets of one VTIMEZONE | 65,536, that of a zone | The same | The row |
| Weighted periods of the rules of one VTIMEZONE | 1,000,000 | The same | The row |
| Days of the periods of the rules of one VTIMEZONE | 16,000,000 | The same | The row |

A limit on one component fails its row and not the stream, so one odd event does not hide the
rest. In no case is a part of a series given. (Choice 39)

The reader hands each override on as text with the zone's own name, and
[the limit of 65,536 bytes for one override](rfc5545.md#building-a-series) holds for that text.
It's `InputLimit` of the row, names the BEGIN line of the override, and comes after the faults of
the override's own lines. If the key alone is over the limit, a dropped override reports the
faults of its DTSTART, DTEND and DURATION too, since without a label nobody can tell that it is
dropped. A file meets the limit only if the zone's name has more than about 21,800 octets.

A line that is not UTF-8 counts like any other. A: 9 + 4,091 lines `COMMENT:x` and then
`X-A:<E9>` is Row `InputLimit`, line 4,101, and not `Invalid(ContentLine)`.

**RDATE and EXDATE** have no limit of their own. (Choice 40) They are part of the fragment,
whose limit they reach first: a DATE takes 9 octets with its comma and a UTC time 17. One event
can have at most 7,276 excluded DATE values, or 3,853 excluded UTC times, each in one
line beside its DTSTART. A limit of 65,536 dates could never be reached.

There is no limit on one content line, which the text bounds.

| Input | At the limit | One past it |
|---|---|---|
| A, with LF appended until the stream has *n* octets | 16,777,216: the June series | 16,777,217: Stream `InputLimit`, line 1 |
| A: 9 + *n* lines `BEGIN:X-N` and then *n* lines `END:X-N` | 6: the June series | 7: Stream `InputLimit`, line 16 |
| A: lines 4 to 10 replaced by *n* times `BEGIN:VTODO`, `UID:`*k*, `END:VTODO` for *k* from 1 | 65,536: as many rows without occurrences | 65,537: Stream `InputLimit`, line 196,612 |
| A: 9 + *n* lines `COMMENT:x` | 4,091: the June series | 4,092: Row `InputLimit`, line 4,101 |
| A: 3 + *n* lines `X-A:1` | 4,094: the June series | 4,095: Stream `InputLimit`, line 4,098 |
| A: 7 = `DTSTART`, *n* times `;X-A=1`, `;TZID=America/New_York:20240603T120000` in one line | 63: the June series | 64: Row `InputLimit`, line 7 |
| B: lines 11 to 16 replaced by *n* times `BEGIN:VEVENT`, `UID:a@example.com`, `RECURRENCE-ID:20240604T160000Z`, `STATUS:CANCELLED`, `END:VEVENT` | 65,536: June 3, 5, 6 and 7 from 16:00Z to 17:00Z | 65,537: Row `InputLimit`, line 327,691 |
| A: 7 = `DTSTART:20240603T160000Z` and 8 − and 9 = `RRULE:FREQ=DAILY;COUNT=`, *n* times `0`, `5` in one line | 65,486: June 3 to 7 at 16:00Z with zero length | 65,487: Row `InputLimit`, line 4 |
| A: 7 = `DTSTART;VALUE=DATE:20240603` and 8 − and 9 = `EXDATE;VALUE=DATE:` with *n* times `20240604`, separated by commas, in one line, projected to New York | 7,276: June 3 04:00Z to June 4 04:00Z | 7,277: Row `InputLimit`, line 4 |

In the row before the last, the lines of the fragment have 25 octets each, without the zeros and
with their line ends: 25 + 25 + 65,486 = 65,536. In the last one they have 28 octets and
18 + 9 × 7,276 = 65,502, 65,530 in all, and one more date makes 65,539.

## Queries and work

Reading does no recurrence work and spends no budget. It is linear: the reader examines at most
four octets for each octet of the input, also for one line of 16 MiB, for 100,000 nested BEGIN
lines and for a stream one over a limit. It keeps its own stack and does not recurse.

Compiling a row does what [building a series](rfc5545.md#building-a-series) does. It does not
enumerate the master. For a master with a rule it also searches the one period that holds DTSTART.
A caller bounds the time by the number of events it compiles, one call for each. Compiling is
linear too: it examines, or hands to the constructors of a plan and of a series, at most twelve
octets for each octet of the components, as long as the zone has a name of usual length. The
resolver is asked at most once for each TZID of a row. The queries, their budget and their errors
are those of [a series](engine.md#a-series-and-its-overrides).

With a definition it also reads the lines of the definitions, which count like those of the
components, and expands the rules of the observances, which the limits on [weighted periods,
their days and onsets](#limits-of-a-definition) bound. A `FileZones` keeps the zone or the fault
of each name of each object, so rows that share one also share that work: the names are read when
the object first needs one, and a definition when its name is first asked for. No answer depends
on it. A definition with the same octets as one that is built, in another object, takes its zone,
unless its object has a second definition of the name. The search for it compares octets, which the
count above does not have.

The limits are those of one definition. Those of a file add up, in time and in the memory
for their zones, and one call builds at most one zone for each TZID that its row names. A row names
more than one only if an end or an override has another zone. A caller who has to bound one call
bounds the octets of the file, and one who takes a new `FileZones` now and then bounds the memory.
The other way is [an allowance](#the-allowance-of-a-file).

* A row without occurrences because it is undated or cancelled is `KnownEmpty`, as
  [there](engine.md#queries-for-starts). An undated master with overrides that stand is a
  series without a master.
* `BudgetExceeded` comes only from a query, and never from reading or compiling.

An undated component without overrides is [a series without a master and without
overrides](rfc5545.md#time-bases).

A to-do is found by [the overlap query](engine.md#meaning) like an event. RFC 4791 §9.9 has a
wider rule for one with DTSTART and DURATION: it also matches a window that begins exactly at its
end. Here it does not. A caller who needs that match can ask for a window that begins one second
earlier and keep the items that end at or after the wanted start.

### The allowance of a file

`FileZones::with_allowance` bounds the work of all definitions together. `FileZones::new` sets no
bound, and [the host API](host.md#calendars) always sets one. The work is counted in units that take
about 10 nanoseconds each in a release build on one machine, and no clock is read:

| Work | Units |
|---|---|
| A definition | 40, and 1 for each 4 octets examined |
| An observance | 40 |
| A clock reading, from a rule or an RDATE | 5 |
| A change of offset in the zone | 14 |
| A period of a rule that BYHOUR, BYMINUTE or BYSECOND leaves out | 1 |
| Any other period, for the search of its days | 6 in a rule below WEEKLY, 32 in a weekly one, and from 7 on in a month or a year, more with long lists. There a day that is tested takes 2, or 4 with BYWEEKNO |

An ordinary definition, with two yearly rules from 1601 without an end, takes some 470,000 units.
The table says what is counted and is no promise: the units can change in any version.

* A definition that needs more than is left has no zone. The attempt ends where nothing is left, and
  every row that asks for it is `InputLimit`, at the BEGIN line of the definition, or of the first one
  if the object has several of that name.
* Nothing is left then. Each definition that is first asked for later has the same fault and is not
  read, also a small one.
* A definition whose zone is built, or is that of the same octets, goes on serving its rows. So do the
  zones of the resolver. A row that asks for no definition is not affected.
* A fault in the lines of a definition comes before this one, if it was read.
* The count is the same every time, so events that are compiled in the same order have the same
  answers. But whether one has this fault depends on the definitions that those before it asked for.

## Observed product behaviour

Nothing here is a rule. There is no reference implementation to deviate from: RFC 5545 is the
specification. The library results are from [the trial](../design/comparisons/ical/trial/README.md)
of 2026-12-24, with the versions in [the research
record](../design/calendar-research.md#implementations-tried). Only the libraries that read whole
files are named. The last row is from [the recorded
zones](../design/comparisons/ical/README.md#files-with-their-own-zones) of the vendored files, for
four libraries. Overrides are in [their own table](rfc5545.md#observed-product-behaviour).

| Case | As in this profile | Otherwise |
|---|---|---|
| The stream ends inside a VEVENT | An error in recurring-ical-events, ical, khal, icalevents, ical.js, ical-expander, @gjsify/recurrence, @sdxc/icalendar, ical-rs, laravel-rust-vobject-core, davbay, caldata, ical_rust, icalkit, the Rust `icalendar` crate, ical4j, sabre/vobject, Ical.Net, go-ical, golang-ical and libical | ics, calcard, calcard-next, kernoid-pim, occur, ice_cube and the Ruby icalendar library return the event. node-ical, icalendar-events, @procedures/ics and gocal return nothing, without an error |
| 100,000 nested components | A limit in ical-rs, kernoid-pim, laravel-rust-vobject-core, davbay, icalkit, ical4j, go-ical, golang-ical and the Ruby icalendar library. An error of another kind in libical 4 and caldata | ical, ics and @sdxc/icalendar run out of stack and report it. The Rust `icalendar` crate aborts the process. The others read the file |
| A line of 10 MB | Read by nearly all. libical takes 17 seconds | laravel-rust-vobject-core and icalkit refuse it. gocal returns nothing, without an error |
| A TZID that nobody knows | An error in ical, @sdxc/icalendar, @procedures/ics, caldata, ical_rust, icalkit, the Rust `icalendar` crate, occur, ical4j, Ical.Net, go-ical and golang-ical | UTC or floating time, without an error, in recurring-ical-events, khal, icalevents, ics, ical.js, ical-expander, node-ical, calcard, calcard-next, ical-rs, kernoid-pim, laravel-rust-vobject-core, davbay, sabre/vobject, gocal, ice_cube and libical. Floating, with a list of such zones, in @gjsify/recurrence. icalendar-events returns nothing |
| `TZID=Eastern Standard Time` without a definition | An error in ical, @sdxc/icalendar, @procedures/ics, caldata, ical_rust, icalkit, the Rust `icalendar` crate, occur, go-ical and golang-ical | Mapped to New York by recurring-ical-events, khal, icalevents, ical-expander, node-ical, calcard, calcard-next, ical-rs, kernoid-pim, laravel-rust-vobject-core, davbay, ical4j, sabre/vobject, Ical.Net and the Ruby icalendar library. UTC or floating in ics, ical.js, @gjsify/recurrence, gocal, ice_cube and libical. icalendar-events returns nothing |
| DTEND before DTSTART | An error in khal, ics, Ical.Net, icalkit and golang-ical | Most return an item that ends before it starts. recurring-ical-events and ical-rs swap the two, kernoid-pim and davbay give zero length, and ice_cube returns nothing |
| DTEND in another zone than DTSTART | None of those tried refuses it | ical4j, sabre/vobject, Ical.Net, ice_cube and libical take the length between the two instants. gocal keeps the written clock time for each instance |
| A start of an observance that its rule does not generate: `US/Eastern` with the starts 2000-04-04 and 2000-10-26, as in [Choice 51](#choices) | No onset in ical.js, whose first change is that of October 29, 2000. Before it ical.js gives the offset 0, and not −04:00 as here | An onset in ical-rs, ical4j and libical, beside those of the rule. All three change to −05:00 on October 26, 2000. ical4j and libical change to −04:00 on April 4, 2000 and give −05:00 before that. ical-rs has the offsets of its own zone data before the definition begins, and so −04:00 since April 2, 2000 |

| Product | Document | Behaviour |
|---|---|---|
| Outlook | MS-STANOICAL v20240820, 2.1.4 | An event without DTEND and DURATION lasts one hour |
| Outlook | The same, 2.2.24 | An unknown TZID becomes the local zone |
| Outlook | The same, 2.2.36 | A rule that it cannot approximate drops the whole event |
| Outlook | The same, 2.2.47 | A VTIMEZONE is reduced to one yearly pair |
| Outlook | The same, 2.2.86 | RDATE is read only as a moved instance paired with an EXDATE |
| Exchange and Outlook | MS-OXCICAL v20250520, note 156 | Some versions read only the last EXDATE line |
| Google Calendar | [x-wr-timezone](https://pypi.org/project/x-wr-timezone/), a package that converts such files | Writes X-WR-TIMEZONE. No document of Google's was found on it, and no other writer of it was looked for |

The statements on the two Microsoft documents are those of [the research
record](../design/calendar-research.md#product-documents) and [the
plan](../design/calendar.md#published-behaviour-of-products). They were not tested against a
product.

## Not covered

* How often real files have the faults that this profile refuses in a definition, such as an UNTIL that
  is not in UTC or two different definitions of one name.
* The time that a definition takes. The limits on the periods and their days bound the units of
  work, one for each period and one for each day that is tested. Of a month or a year only the days
  that lists of up to 31 values can select are tested, so a rule such as `BYMONTH=3;BYDAY=2SU` costs
  two units a year. A release build on one machine took 0.005 seconds for the definition of file C,
  whose rules run to the year 9999, and 0.4 for the slowest one found, five yearly rules with
  BYWEEKNO=53 and all seven days in BYDAY, in 904 octets with the event. 10,000 events in the zone of file C took 0.02 seconds together with one
  `FileZones`. This is a measurement and no promise.
* A limit on all definitions of a file without [an allowance](#the-allowance-of-a-file). 16 MiB hold
  about 20,000 of the slowest ones, more than two hours together. The caller has to stop.
* TZURL is never fetched, and the names in TZNAME are not given to a caller.
* How often real files have the faults that this profile refuses, such as a DATE
  as UNTIL on a zoned start, or a range whose DTSTART is in another zone. The vendored files of
  the plan show some of it.
* No outside result supports the Choices that have no row in the table above. Only the examples
  here do.
* Busy time, TRANSP and the state of a to-do.
* A notice of skipped components, see Choice 18.
* Text that is not UTF-8. The caller converts it.
* A caller that holds text and not octets. A file with a fold inside a UTF-8 sequence cannot be
  given to it as text, and its document has to say so.
* No proof exists for this page yet. Its [fuzz targets](testing.md#fuzzing) sample inputs.
