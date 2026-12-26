//! The reader of calendar files against the cases derived by hand in
//! `corpus/written/cases.rs`: every file there but those in `zones`, from its octets
//! to the items of its rows.
//!
//! No model has a part here. If a case and the reader differ, docs/icalendar.md
//! decides. Report it, and change neither. See "Calendar files" in
//! docs/testing.md.
//!
//! The examples of the profile are read from its tables and run too, so that none is
//! left out. The two tables of limits are in `tests/ical_lines.rs`, `tests/ical.rs`
//! and `tests/ical_zones.rs`.
// The derivations and the rules that a case tests are for its readers.
#[allow(dead_code)]
#[path = "corpus/written/cases.rs"]
mod cases;
#[path = "../tests/support/file.rs"]
mod file;

use cases::{Answer, Case, Expect, Gives, Kind, Part, Row, Setting, Source, ALL, READ, WHOLE};
use file::File;
use occura::recurrence::ical::{self, Event, FileZones, Mode, Stream};
use occura::recurrence::{
    Error, Gap, IanaZones, Instant, Limits, Next, Overlap, Policy, Series, Zone, Zones,
    LITERAL_CLOCK, PRE_TRANSITION,
};
use std::collections::BTreeSet;
use std::panic::catch_unwind;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

// ---------------------------------------------------------------- waits for step 2 of #241

/// The cases whose expected answer follows #241, while the reader still gives a refusal of
/// before: the BEGIN line of the first such row, and the fault with its line. The list is
/// strict. A case in it that agrees fails [`every_case`], and so does one that differs and
/// is not in it. Step 2 removes this list, [`EXAMPLES_THAT_WAIT`] and [`waits`].
#[rustfmt::skip]
const WAITS_FOR_STEP_2_OF_241: &[(&str, usize, &str, usize)] = &[
    ("utc-end-of-a-zoned-start", 4, "Unsupported(MixedTimeBases)", 4),
    ("zoned-end-of-a-utc-start", 4, "Unsupported(MixedTimeBases)", 4),
    ("end-in-another-zone-across-a-change", 4, "Unsupported(MixedTimeBases)", 4),
    ("end-with-an-earlier-reading-in-another-zone", 4, "Unsupported(MixedTimeBases)", 4),
    ("end-with-a-later-reading-before-the-start", 4, "Unsupported(MixedTimeBases)", 4),
    ("end-that-is-missing-in-its-own-zone", 4, "Unsupported(MixedTimeBases)", 4),
    ("end-that-is-missing-in-its-own-zone-is-an-error", 4, "Unsupported(MixedTimeBases)", 4),
    ("end-in-an-unknown-zone", 4, "Unsupported(MixedTimeBases)", 4),
    ("zone-of-the-start-before-that-of-the-end", 4, "Unsupported(MixedTimeBases)", 4),
    ("due-in-another-zone", 4, "Unsupported(MixedTimeBases)", 4),
    ("two-names-of-one-zone", 4, "Unsupported(MixedTimeBases)", 4),
    ("zone-names-in-two-cases", 4, "Unsupported(MixedTimeBases)", 4),
    ("fragment-faults-in-the-order-of-lines", 4, "Unsupported(MixedTimeBases)", 4),
    ("utc-start-and-zoned-end-without-a-master", 4, "Unsupported(MixedTimeBases)", 4),
    ("utc-start-and-an-end-in-an-unknown-zone", 4, "Unsupported(MixedTimeBases)", 4),
    ("key-names-the-zone-before-a-start", 4, "Unsupported(MixedTimeBases)", 4),
    ("utc-start-and-zoned-end", 4, "Unsupported(MixedTimeBases)", 11),
    ("basis-of-the-end-before-a-second-end", 4, "Unsupported(MixedTimeBases)", 11),
    ("override-in-another-zone", 4, "Unsupported(MixedTimeBases)", 11),
    ("days-of-an-override-in-its-own-zone", 4, "Unsupported(MixedTimeBases)", 11),
    ("override-in-an-unknown-zone", 4, "Unsupported(MixedTimeBases)", 11),
    ("range-with-an-end-in-another-zone", 4, "Unsupported(MixedTimeBases)", 11),
    ("end-equal-to-the-start", 4, "Invalid(EndNotLater)", 4),
    ("to-do-due-when-it-starts", 4, "Invalid(EndNotLater)", 4),
    ("day-that-ends-when-it-starts", 4, "Invalid(EndNotLater)", 4),
    ("day-to-do-due-when-it-starts", 4, "Invalid(EndNotLater)", 4),
    ("master-before-the-overrides", 4, "Invalid(EndNotLater)", 4),
    ("override-that-ends-when-it-starts", 4, "Invalid(EndNotLater)", 11),
    ("range-that-ends-when-it-starts", 4, "Invalid(EndNotLater)", 11),
    ("override-of-a-day-that-ends-when-it-starts", 4, "Invalid(EndNotLater)", 10),
    ("zero-duration", 4, "Invalid(ZeroLength)", 4),
    ("day-with-a-zero-duration", 4, "Invalid(ZeroLength)", 4),
    ("zero-duration-in-an-override", 4, "Invalid(ZeroLength)", 15),
    ("one-bad-event-of-three", 11, "Invalid(ZeroLength)", 11),
    ("duration-with-a-t-and-no-time", 4, "Invalid(DurationSyntax)", 4),
    ("day-with-a-t-and-no-time", 4, "Invalid(DurationSyntax)", 4),
    ("override-with-a-t-and-no-time", 4, "Invalid(DurationSyntax)", 16),
    ("until-before-the-start", 4, "Invalid(UntilBeforeStart)", 4),
    ("until-a-second-before-a-utc-start", 4, "Invalid(UntilBeforeStart)", 4),
    ("until-a-second-before-a-floating-start", 4, "Invalid(UntilBeforeStart)", 4),
    ("until-a-second-before-a-zoned-start", 4, "Invalid(UntilBeforeStart)", 4),
    ("until-between-the-instants-of-a-start-that-is-the-later", 4, "Invalid(UntilBeforeStart)", 4),
    ("until-before-both-instants-of-a-start", 4, "Invalid(UntilBeforeStart)", 4),
    ("until-before-the-label-of-the-end", 4, "Invalid(UntilBeforeStart)", 4),
    ("until-before-the-start-with-an-extra-date", 4, "Invalid(UntilBeforeStart)", 4),
    ("until-before-the-start-with-an-override", 4, "Invalid(UntilBeforeStart)", 4),
    ("until-before-the-start-with-a-range", 4, "Invalid(UntilBeforeStart)", 4),
    ("local-until-on-a-date", 4, "Invalid(UntilType)", 4),
    ("rule-that-ends-with-a-semicolon", 4, "Invalid(RulePart)", 4),
    ("no-uid", 4, "Invalid(IcalUid)", 4),
    ("two-events-without-a-uid", 4, "Invalid(IcalUid)", 4),
    ("rows-at-the-limit", 4, "Invalid(IcalUid)", 4),
    ("components-that-start-no-row", 4, "Invalid(IcalUid)", 4),
    ("empty-uid", 4, "Invalid(IcalUid)", 5),
    ("empty-uid-before-another", 4, "Invalid(IcalUid)", 5),
    ("uid-twice", 4, "Invalid(IcalRepeated)", 7),
    ("uid-twice-in-an-override", 11, "Invalid(IcalRepeated)", 17),
    ("repeated-status-before-a-bad-rule", 4, "Invalid(IcalRepeated)", 11),
    ("cancelled-twice", 4, "Invalid(IcalRepeated)", 16),
    ("sequence-twice", 4, "Invalid(IcalRepeated)", 15),
    ("two-sequences-that-decide", 4, "Invalid(IcalRepeated)", 15),
    ("two-sequences-that-decide-nothing", 4, "Invalid(IcalRepeated)", 15),
    ("empty-stamp", 4, "Unsupported(ExpectedUtc)", 13),
    ("empty-stamp-that-a-sequence-replaces", 4, "Unsupported(ExpectedUtc)", 13),
];

/// Whether a case waits and the reader still refuses it as before.
fn waits(case: &Case) -> bool {
    let mut list = WAITS_FOR_STEP_2_OF_241.iter();
    let Some(&(name, line, old, at)) = list.find(|entry| entry.0 == case.name) else {
        return false;
    };
    let octets = octets(case);
    let stream = Stream::read(&octets).unwrap();
    let event = stream.events().find(|event| event.line() == line).unwrap();
    let fault = compile(&event, &case.setting).unwrap_err();
    let found = (format!("{:?}", fault.error()), fault.line());
    assert_eq!(found, (old.into(), at), "{name} waits for step 2 of #241");
    let agrees = catch_unwind(|| check(case)).is_ok();
    assert!(!agrees, "{name} no longer waits for step 2 of #241");
    true
}

fn octets(case: &Case) -> Vec<u8> {
    let Source::Described(parts, length) = case.source else {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/corpus/written");
        return std::fs::read(format!("{folder}/{}.ics", case.name)).unwrap();
    };
    let mut octets = Vec::new();
    for part in parts {
        match *part {
            Part::Once(text) => octets.extend(text.bytes()),
            Part::Times(count, text) => octets.extend(text.repeat(count).bytes()),
            Part::Ff(count) => octets.resize(octets.len() + count, 0xff),
        }
    }
    assert_eq!(octets.len(), length);
    octets
}

/// The error, its class alone if the case gives no reason, and the line.
fn same(found: &ical::Fault, (fault, line, _): cases::Place) {
    let class = match (fault, found.error()) {
        (cases::Fault::Invalid(""), Error::Invalid(_)) => "Invalid()".into(),
        (_, error) => format!("{error:?}"),
    };
    let expected = match fault {
        cases::Fault::Invalid(reason) => format!("Invalid({reason})"),
        cases::Fault::Unsupported(reason) => format!("Unsupported({reason})"),
        class => format!("{class:?}"),
    };
    assert_eq!((class, found.line()), (expected, line));
}

fn compile(event: &Event<'_>, setting: &Setting) -> Result<Series, ical::Fault> {
    let zones = |name: &str| -> Result<Zone, Error> {
        match setting.names.iter().find(|known| known.0 == name) {
            Some((_, Answer::Zone(other))) => IanaZones.zone(other),
            Some((_, Answer::Fails(cases::Fault::OutOfRange))) => Err(Error::OutOfRange),
            Some((_, Answer::Fails(other))) => panic!("no case has {other:?} here"),
            None => IanaZones.zone(name),
        }
    };
    let projection = setting.projection.map(|name| IanaZones.zone(name).unwrap());
    let policy = Policy {
        gap: match setting.gap {
            cases::Gap::Default => PRE_TRANSITION.gap,
            cases::Gap::Skip => Gap::Skip,
            cases::Gap::Error => Gap::Error,
        },
        overlap: match setting.overlap {
            cases::Overlap::Default => PRE_TRANSITION.overlap,
            cases::Overlap::Later => Overlap::Later,
            cases::Overlap::Both => Overlap::Both,
        },
        ..PRE_TRANSITION
    };
    event.compile(&zones, projection.as_ref(), policy)
}

fn instant(text: &str) -> Instant {
    text.parse().unwrap()
}

fn items(series: &Series, setting: &Setting, expected: &[cases::Item]) {
    let window = instant(setting.window.0)..instant(setting.window.1);
    let page = series
        .overlapping(window.clone(), Limits::default())
        .unwrap();
    assert_eq!(page.more(), None);
    let found: Vec<_> = page
        .items()
        .iter()
        .map(|item| [item.key(), item.start(), item.end()].map(|t| t.to_string()))
        .collect();
    let items = expected.iter();
    let items: Vec<_> = items
        .map(|&(k, s, e)| [k, s, e].map(String::from))
        .collect();
    assert_eq!(found, items);
    // Each start once. In a window, an item can start before it.
    if setting.window == WHOLE {
        let page = series.between(window, Limits::default()).unwrap();
        assert_eq!(page.more, None);
        let found: Vec<_> = page.items.iter().map(Instant::to_string).collect();
        let mut starts: Vec<_> = items.into_iter().map(|[_, start, _]| start).collect();
        starts.dedup();
        assert_eq!(found, starts);
    }
}

fn check_row(event: &Event<'_>, row: &Row, setting: &Setting, counts: &mut [usize; 3]) {
    let kind = match row.kind {
        Kind::Event => ical::Kind::Event,
        Kind::Todo => ical::Kind::Todo,
        Kind::Journal => ical::Kind::Journal,
    };
    assert_eq!(
        (event.kind(), event.uid(), event.method(), event.line()),
        (kind, row.uid, row.method, row.line)
    );
    let found = compile(event, setting);
    match row.gives {
        Gives::Items(expected) => {
            items(&found.unwrap(), setting, expected);
            counts[0] += 1;
        }
        Gives::KnownEmpty => {
            let series = found.unwrap();
            items(&series, setting, &[]);
            let next = series.next_at_or_after(instant(WHOLE.0), 1_000);
            assert_eq!(next, Ok(Next::KnownEmpty));
            counts[1] += 1;
        }
        Gives::Fails(place) => {
            same(&found.unwrap_err(), place);
            counts[2] += 1;
        }
    }
}

/// How many rows have items, have none and have a fault.
fn check(case: &Case) -> [usize; 3] {
    let mut counts = [0; 3];
    let octets = octets(case);
    let stream = Stream::read(&octets);
    let (missing, first, rows) = match case.expect {
        Expect::Stream(place) => {
            same(&stream.unwrap_err(), place);
            return counts;
        }
        Expect::Rows(rows) => (0, 0, rows),
        Expect::WithoutUid { count, first, then } => (count, first, then),
    };
    let stream = stream.unwrap();
    let mut events = stream.events();
    assert_eq!(events.len(), missing + rows.len());
    for (k, event) in events.by_ref().take(missing).enumerate() {
        let line = first + 2 * k;
        let gives = Gives::Fails((cases::Fault::Invalid("MissingStart"), line, ""));
        let row = Row {
            object: 1,
            kind: Kind::Event,
            uid: None,
            method: None,
            line,
            gives,
        };
        check_row(&event, &row, &case.setting, &mut counts);
    }
    for (event, row) in events.zip(rows) {
        check_row(&event, row, &case.setting, &mut counts);
    }
    counts
}

#[test]
fn every_case() {
    let all: Vec<&Case> = ALL.iter().copied().flatten().collect();
    let next = AtomicUsize::new(0);
    let total = Mutex::new((Vec::new(), [0; 3], 0));
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                while let Some(case) = all.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let result = catch_unwind(|| match waits(case) {
                        true => None,
                        false => Some(check(case)),
                    });
                    let mut total = total.lock().unwrap();
                    match result {
                        Ok(None) => total.2 += 1,
                        Ok(Some(counts)) => (0..3).for_each(|i| total.1[i] += counts[i]),
                        Err(_) => total.0.push(case.name),
                    }
                }
            });
        }
    });
    let (mut failed, compared, waiting) = total.into_inner().unwrap();
    failed.sort_unstable();
    assert!(failed.is_empty(), "{} differ: {failed:#?}", failed.len());
    // Every file of the folder is a case, which design/ical_table.rs checks.
    assert_eq!(all.len(), CASES);
    assert_eq!(waiting, WAITS_FOR_STEP_2_OF_241.len());
    assert_eq!(compared, ROWS);
}
const CASES: usize = 472;
/// Rows with items, without any and with a fault, without the cases that wait. Two of these
/// have 131,071 rows without a UID.
const ROWS: [usize; 3] = [137, 8, 221];

#[test]
fn the_lines_that_a_caller_reads() {
    for &(name, begin, expected) in READ {
        let case = ALL.iter().copied().flatten().find(|case| case.name == name);
        let octets = octets(case.unwrap());
        let stream = Stream::read(&octets).unwrap();
        let mut components = stream.events().flat_map(|event| event.components());
        let component = components.find(|component| component.line() == begin);
        let lines = component.unwrap().lines();
        let lines: Option<Vec<_>> = lines.map(Iterator::collect);
        let lines = lines.as_ref().map(|lines| {
            let lines = lines.iter();
            lines.map(|l| (l.number(), l.text())).collect::<Vec<_>>()
        });
        assert_eq!(lines.as_deref(), expected, "{name}, line {begin}");
    }
}

// ------------------------------------------------- the examples of the profile

const PROFILE: &str = include_str!("../docs/icalendar.md");
const A: [&str; 11] = [
    "BEGIN:VCALENDAR",
    "VERSION:2.0",
    "PRODID:-//Example//EN",
    "BEGIN:VEVENT",
    "UID:a@example.com",
    "DTSTAMP:20240601T000000Z",
    "DTSTART;TZID=America/New_York:20240603T120000",
    "DTEND;TZID=America/New_York:20240603T130000",
    "RRULE:FREQ=DAILY;COUNT=5",
    "END:VEVENT",
    "END:VCALENDAR",
];
const OVERRIDE: [&str; 7] = [
    "BEGIN:VEVENT",
    "UID:a@example.com",
    "RECURRENCE-ID;TZID=America/New_York:20240604T120000",
    "DTSTART;TZID=America/New_York:20240604T150000",
    "DTEND;TZID=America/New_York:20240604T163000",
    "END:VEVENT",
    "END:VCALENDAR",
];

const C: [&str; 25] = [
    "BEGIN:VCALENDAR",
    "VERSION:2.0",
    "PRODID:-//Example//EN",
    "BEGIN:VTIMEZONE",
    "TZID:Depot",
    "BEGIN:DAYLIGHT",
    "DTSTART:20230312T020000",
    "RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=2SU",
    "TZOFFSETFROM:-0500",
    "TZOFFSETTO:-0400",
    "END:DAYLIGHT",
    "BEGIN:STANDARD",
    "DTSTART:20231105T020000",
    "RRULE:FREQ=YEARLY;BYMONTH=11;BYDAY=1SU",
    "TZOFFSETFROM:-0400",
    "TZOFFSETTO:-0500",
    "END:STANDARD",
    "END:VTIMEZONE",
    "BEGIN:VEVENT",
    "UID:a@example.com",
    "DTSTART;TZID=Depot:20240309T120000",
    "DURATION:PT1H",
    "RRULE:FREQ=DAILY;COUNT=3",
    "END:VEVENT",
    "END:VCALENDAR",
];

/// The start and end of each item in 2024, or a fault, for the row on a line. The
/// line is 0 where the example does not state it.
type Given = (usize, Result<&'static [&'static str], &'static str>);

const JUNE: &[&str] = &[
    "0603T1600 0603T1700",
    "0604T1600 0604T1700",
    "0605T1600 0605T1700",
    "0606T1600 0606T1700",
    "0607T1600 0607T1700",
];
const MOVED: &[&str] = &[
    "0603T1600 0603T1700",
    "0604T1900 0604T2030",
    "0605T1600 0605T1700",
    "0606T1600 0606T1700",
    "0607T1600 0607T1700",
];
const WITHOUT_4: &[&str] = &[
    "0603T1600 0603T1700",
    "0605T1600 0605T1700",
    "0606T1600 0606T1700",
    "0607T1600 0607T1700",
];
const WITHOUT_5: &[&str] = &[
    "0603T1600 0603T1700",
    "0604T1600 0604T1700",
    "0606T1600 0606T1700",
    "0607T1600 0607T1700",
];
/// File C, with the first day at another hour.
const DEPOT: &[&str] = &[
    "0309T1700 0309T1800",
    "0310T1600 0310T1700",
    "0311T1600 0311T1700",
];
const ALONE: &[&str] = &["0604T1900 0604T2030"];
const POINT: &[&str] = &["0603T1600 0603T1600"];

/// What the words of an outcome without a single fault mean. The first entry that
/// begins the outcome counts.
const OUTCOMES: [(&str, &[Given]); 35] = [
    ("The depot series, and the zone has the version of file C", &[(0, Ok(DEPOT))]),
    ("The depot series", &[(0, Ok(DEPOT))]),
    ("Two rows. `Invalid(IcalOffset)`, line 9, and one item, June 3 at 16:00Z with zero length, line 25", &[(19, Err("Invalid(IcalOffset) 9")), (25, Ok(POINT))]),
    ("March 9, 10 and 11 from 11:00Z to 12:00Z", &[(0, Ok(&["0309T1100 0309T1200", "0310T1100 0310T1200", "0311T1100 0311T1200"]))]),
    ("March 9, 10 and 11 from 16:00Z to 17:00Z", &[(0, Ok(&["0309T1600 0309T1700", "0310T1600 0310T1700", "0311T1600 0311T1700"]))]),
    ("March 9, 10 and 11 from 17:00Z to 18:00Z", &[(0, Ok(&["0309T1700 0309T1800", "0310T1700 0310T1800", "0311T1700 0311T1800"]))]),
    ("March 9 and 10 from 07:30Z to 08:30Z, and March 11 from 06:30Z to 07:30Z", &[(0, Ok(&["0309T0730 0309T0830", "0310T0730 0310T0830", "0311T0630 0311T0730"]))]),
    ("March 9 from 07:30Z to 08:30Z, and March 11 and 12 from 06:30Z to 07:30Z", &[(0, Ok(&["0309T0730 0309T0830", "0311T0630 0311T0730", "0312T0630 0312T0730"]))]),
    ("November 2 and 3 from 05:30Z to 06:30Z, and November 4 from 06:30Z to 07:30Z", &[(0, Ok(&["1102T0530 1102T0630", "1103T0530 1103T0630", "1104T0630 1104T0730"]))]),
    ("One item, November 3 from 07:30Z to 08:30Z", &[(0, Ok(&["1103T0730 1103T0830"]))]),
    ("One item, November 3 from 06:30Z to 07:30Z", &[(0, Ok(&["1103T0630 1103T0730"]))]),
    ("One item, March 10 from 07:00Z to 08:00Z", &[(0, Ok(&["0310T0700 0310T0800"]))]),
    ("March 9 from 16:56:02Z to 17:56:02Z, and March 10 and 11 from 16:00Z to 17:00Z", &[(0, Ok(&["0309T165602 0309T175602", "0310T1600 0310T1700", "0311T1600 0311T1700"]))]),
    ("March 9 from 15:00Z to 16:00Z, and March 10 and 11 from 16:00Z to 17:00Z", &[(0, Ok(&["0309T1500 0309T1600", "0310T1600 0310T1700", "0311T1600 0311T1700"]))]),
    ("January 2, 3 and 4, 2023, from 17:00Z to 18:00Z", &[(0, Ok(&["20230102T1700 20230102T1800", "20230103T1700 20230103T1800", "20230104T1700 20230104T1800"]))]),

    ("The June series", &[(0, Ok(JUNE))]),
    ("The moved series", &[(0, Ok(MOVED))]),
    ("No rows", &[]),
    ("Two rows. The June series, line 4, and one item on June 4 from 19:00Z to 20:30Z, line 11", &[(4, Ok(JUNE)), (11, Ok(ALONE))]),
    ("Two rows. The June series, line 4, and `Invalid(IcalUid)`, line 11", &[(4, Ok(JUNE)), (11, Err("Invalid(IcalUid) 11"))]),
    ("Two rows. The June series, line 4, and `Invalid(IcalUid)`, line 12", &[(4, Ok(JUNE)), (11, Err("Invalid(IcalUid) 12"))]),
    ("Two rows. The June series, and one item on June 4 from 19:00Z to 20:30Z", &[(0, Ok(JUNE)), (0, Ok(ALONE))]),
    ("Two rows, as in the row above", &[(0, Ok(JUNE)), (0, Ok(ALONE))]),
    ("The same two rows", &[(4, Ok(JUNE)), (11, Ok(ALONE))]),
    ("Two rows. June 3, 4, 6 and 7 from 16:00Z to 17:00Z, line 4, and one item on June 4 from 19:00Z to 20:30Z, line 11", &[(4, Ok(WITHOUT_5)), (11, Ok(ALONE))]),
    ("Two rows. `MissingZone`, line 4, and one item, June 3 at 16:00Z with zero length", &[(4, Err("MissingZone 4")), (0, Ok(POINT))]),
    ("Two rows. `Invalid(ContentLine)`, line 10, and one item, June 3 at 16:00Z with zero length", &[(4, Err("Invalid(ContentLine) 10")), (0, Ok(POINT))]),
    ("One row without occurrences", &[(0, Ok(&[]))]),
    ("One item on June 4 from 19:00Z to 20:30Z, line 4", &[(4, Ok(ALONE))]),
    ("One item on June 4 from 19:00Z to 20:30Z", &[(0, Ok(ALONE))]),
    ("June 3 04:00Z to June 4 04:00Z", &[(0, Ok(&["0603T0400 0604T0400"]))]),
    ("June 3 to 7 at 16:00Z with zero length", &[(0, Ok(&[
        "0603T1600 0603T1600",
        "0604T1600 0604T1600",
        "0605T1600 0605T1600",
        "0606T1600 0606T1600",
        "0607T1600 0607T1600",
    ]))]),
    ("June 3 to 7 from 16:00Z to 17:00Z, and June 10 from 16:00Z to 18:00Z", &[(0, Ok(&[
        "0603T1600 0603T1700",
        "0604T1600 0604T1700",
        "0605T1600 0605T1700",
        "0606T1600 0606T1700",
        "0607T1600 0607T1700",
        "0610T1600 0610T1800",
    ]))]),
    ("June 3 to 7 from 16:00Z to 17:00Z, but June 4 to 18:00Z", &[(0, Ok(&[
        "0603T1600 0603T1700",
        "0604T1600 0604T1800",
        "0605T1600 0605T1700",
        "0606T1600 0606T1700",
        "0607T1600 0607T1700",
    ]))]),
    ("June 3, 5, 6 and 7 from 16:00Z to 17:00Z", &[(0, Ok(WITHOUT_4))]),
];

/// The examples that wait as [`WAITS_FOR_STEP_2_OF_241`] does, with the fault and the line
/// that the reader gives until then.
#[rustfmt::skip]
const EXAMPLES_THAT_WAIT: &[(&str, &str)] = &[
    ("A: 5 −", "Invalid(IcalUid) 4"),
    ("B: 13 + `SEQUENCE:1`, `SEQUENCE:2`", "Invalid(IcalRepeated) 15"),
    ("A: 5 + `UID:a@example.com`", "Invalid(IcalRepeated) 6"),
    ("A: 5 = `UID:`", "Invalid(IcalUid) 5"),
    ("A: 8 = `DTEND:20240603T170000Z`", "Unsupported(MixedTimeBases) 4"),
    ("A: 8 = `DTEND;TZID=America/New_York:20240603T120000`", "Invalid(EndNotLater) 4"),
    ("A: 8 = `DTEND;TZID=Europe/London:20240603T180000`", "Unsupported(MixedTimeBases) 4"),
    ("A: 8 = `DTEND;TZID=Nowhere/Town:20240603T180000`", "Unsupported(MixedTimeBases) 4"),
    ("A: 8 = `DURATION:PT0S`", "Invalid(ZeroLength) 4"),
    ("A: 9 = `RRULE:FREQ=DAILY;COUNT=5;`", "Invalid(RulePart) 4"),
    ("A: 9 = `RRULE:FREQ=DAILY;UNTIL=20240602T160000Z`", "Invalid(UntilBeforeStart) 4"),
    ("B: 13 + `DTSTAMP:`", "Unsupported(ExpectedUtc) 14"),
    ("B: 13 + `SEQUENCE:1`, `SEQUENCE:1`", "Invalid(IcalRepeated) 15"),
    ("B: 14 = `DTSTART;TZID=Europe/London:20240604T200000`", "Unsupported(MixedTimeBases) 11"),
    ("B: 4 − and 5 − and 6 − and 7 − and 8 − and 9 − and 10 − and 13 = `RECURRENCE-ID:20240604T160000Z` and 14 = `DTSTART:20240604T190000Z` and 15 = `DTEND;TZID=Nowhere/Town:20240604T163000`", "Unsupported(MixedTimeBases) 4"),
    ("B: 4 − and 5 − and 6 − and 7 − and 8 − and 9 − and 10 − and 13 = `RECURRENCE-ID:20240604T160000Z` and 14 = `DTSTART:20240604T190000Z`", "Unsupported(MixedTimeBases) 4"),
];

/// Whether an example waits and the reader still refuses its first component or series.
fn example_waits(input: &str) -> bool {
    let mut list = EXAMPLES_THAT_WAIT.iter();
    let Some((_, old)) = list.find(|entry| entry.0 == input) else {
        return false;
    };
    let (error, line) = old.split_once(' ').unwrap();
    check_example(input, false, &format!("Row `{error}`, line {line}"));
    true
}

/// `a<0D>b` with the octets that it names.
fn unescaped(text: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let mut rest = text.as_bytes();
    while let Some((&first, tail)) = rest.split_first() {
        rest = tail;
        if let (b'<', [a, b, b'>', after @ ..]) = (first, tail) {
            let pair = std::str::from_utf8(&[*a, *b]).unwrap().to_string();
            out.push(u8::from_str_radix(&pair, 16).unwrap());
            rest = after;
        } else {
            out.push(first);
        }
    }
    out
}

/// The octets of an example, by the notation of the profile.
fn example(input: &str) -> Vec<u8> {
    let mut file = match input.as_bytes()[0] {
        b'A' => File::new(&A),
        b'B' => File::new(A[..10].iter().chain(&OVERRIDE)),
        b'C' => File::new(&C),
        _ => panic!("{input}"),
    };
    match &input[1..] {
        "" => return file.octets(),
        " with LF in the place of each CRLF" => return file.ending(b"\n"),
        " without the last CRLF" => {
            let mut octets = file.octets();
            octets.truncate(octets.len() - 2);
            return octets;
        }
        _ => {}
    }
    let mut changes = input[1..].strip_prefix(": ").unwrap();
    // A copy of the definition of file C, before any change of the lines.
    for copy in ["lines 4 to 18", "the unchanged lines 4 to 18"] {
        if let Some(rest) = changes.strip_prefix(&format!("18 + a copy of {copy}")) {
            file = file.after(18, &C[3..18]);
            if rest.is_empty() {
                return file.octets();
            }
            changes = rest.strip_prefix(" and ").unwrap();
        }
    }
    // The texts in backquotes are the odd parts. One can hold any words.
    let mut parts = changes.split('`');
    let mut words = parts.next().unwrap();
    loop {
        let mut cuts = words.split(" and ").peekable();
        let mut last = "";
        while let Some(cut) = cuts.next() {
            if cuts.peek().is_none() && !cut.ends_with('−') {
                last = cut;
                break;
            }
            let cut = cut.trim_end_matches('−').trim();
            if !cut.is_empty() {
                file = file.cut([cut.parse::<usize>().unwrap()]);
            }
        }
        if last.is_empty() {
            break;
        }
        let (n, change) = last.trim().split_once(' ').unwrap();
        let n = n.parse().unwrap();
        if change == "+ one empty line" {
            file = file.after(n, [""]);
            break;
        }
        let mut lines = vec![unescaped(parts.next().unwrap())];
        words = parts.next().unwrap_or("");
        while words == ", " {
            lines.push(unescaped(parts.next().unwrap()));
            words = parts.next().unwrap_or("");
        }
        file = match change {
            "=" => file.set(n, lines.join(&b"\r\n"[..])),
            "+" => file.after(n, lines),
            many => {
                let count = many.strip_prefix("+ ").unwrap();
                let count = count.strip_suffix(" lines").unwrap().replace(',', "");
                let line = &lines[0];
                file.after(n, std::iter::repeat_n(line, count.parse().unwrap()))
            }
        };
        if words.is_empty() || words == " with a blank at the end" {
            break;
        }
    }
    file.octets()
}

fn short(item: &occura::recurrence::Occurrence) -> String {
    let texts = [item.start(), item.end()].map(|t| t.to_string());
    let shown = texts.map(|t| {
        // Neither the year 2024 nor seconds of 00 are written.
        let t = t.trim_end_matches('Z');
        let t = if t.len() == 15 {
            t.strip_suffix("00").unwrap_or(t)
        } else {
            t
        };
        t.strip_prefix("2024").unwrap_or(t).to_string()
    });
    shown.join(" ")
}

/// Without the lines where the example states none.
fn check_example(input: &str, projected: bool, outcome: &str) {
    let eastern = ", with a resolver that answers that name with the zone `America/New_York`";
    let (input, mapped) = match input.strip_suffix(eastern) {
        Some(input) => (input, true),
        None => (input, false),
    };
    let (input, literal) = match input.strip_suffix(", with the policy LITERAL_CLOCK") {
        Some(input) => (input, true),
        None => (input, false),
    };
    let fails = ", with a resolver that answers `Depot` with `OutOfRange`";
    let (input, failing) = match input.strip_suffix(fails) {
        Some(input) => (input, true),
        None => (input, false),
    };
    let modes = [
        (", in the mode *resolver only*", Mode::ResolverOnly),
        (", in the mode *always*", Mode::Always),
        (", unchanged", Mode::UnknownNames),
    ];
    let named = modes
        .iter()
        .find_map(|(words, mode)| Some((input.strip_suffix(words)?, *mode)));
    let (input, mode) = named.unwrap_or(match input.starts_with('C') {
        true => (input, Mode::UnknownNames),
        false => (input, Mode::ResolverOnly),
    });
    let octets = example(input);
    let stream = Stream::read(&octets);
    let quoted = |text: &str| {
        let (error, rest) = text.split_once('`').unwrap();
        let line = rest.strip_prefix(", line ").unwrap();
        let digits = line.split(|c: char| !c.is_ascii_digit() && c != ',').next();
        let line = digits.unwrap().trim_end_matches(',').replace(',', "");
        format!("{error} {line}")
    };
    let at = |fault: &ical::Fault| format!("{:?} {}", fault.error(), fault.line());
    if let Some(expected) = outcome.strip_prefix("Stream `") {
        return assert_eq!(at(&stream.unwrap_err()), quoted(expected));
    }
    let stream = stream.unwrap();
    let zones = |name: &str| match name {
        "Eastern Standard Time" if mapped => IanaZones.zone("America/New_York"),
        "Depot" if failing => Err(Error::OutOfRange),
        name => IanaZones.zone(name),
    };
    let projection = projected.then(|| IanaZones.zone("America/New_York").unwrap());
    let policy = if literal {
        LITERAL_CLOCK
    } else {
        PRE_TRANSITION
    };
    let mut zones = FileZones::new(mode, &zones);
    let found: Vec<_> = stream
        .events()
        .map(|event| {
            let series = event.compile_with(&mut zones, projection.as_ref(), policy);
            let items = series.map(|series| {
                let window = instant(WHOLE.0)..instant(WHOLE.1);
                let page = series.overlapping(window, Limits::default()).unwrap();
                page.items().iter().map(short).collect::<Vec<_>>()
            });
            (event.line(), items.map_err(|fault| at(&fault)))
        })
        .collect();
    if let Some(expected) = outcome.strip_prefix("Row `") {
        let [(_, Err(fault))] = &found[..] else {
            panic!("{found:?}")
        };
        let expected = quoted(expected);
        // The profile can give the class alone.
        let class = |text: &str| {
            let (error, line) = text.split_once(' ').unwrap();
            format!("{} {line}", error.split('(').next().unwrap())
        };
        match expected.starts_with("Invalid ") {
            true => assert_eq!(class(fault), expected),
            false => assert_eq!(fault, &expected),
        }
        return;
    }
    let known = OUTCOMES.iter().find(|known| outcome.starts_with(known.0));
    let (_, expected) = known.unwrap_or_else(|| panic!("unknown words: {outcome}"));
    assert_eq!(found.len(), expected.len());
    for ((line, found), (stated, expected)) in found.iter().zip(*expected) {
        assert!(line == stated || *stated == 0, "a row on line {line}");
        let found = found.as_ref().map(|items| items.iter().map(String::as_str));
        let expected = expected.as_ref().map(|items| items.to_vec());
        let found = found.map(Iterator::collect::<Vec<_>>);
        assert_eq!(found.map_err(String::as_str), expected.map_err(|e| *e));
    }
}

#[test]
fn every_example_of_the_profile() {
    let mut run = 0;
    let mut failed = Vec::new();
    let waiting = Mutex::new(BTreeSet::new());
    let mut before = "";
    // Without the two tables of limits.
    let at = |heading: &str| PROFILE.find(&format!("\n{heading}\n")).unwrap();
    let rows = PROFILE[..at("### Limits of a definition")].lines();
    let rows = rows.chain(PROFILE[at("### Derivations")..at("## Limits")].lines());
    let rows = rows.chain(PROFILE[at("## Queries and work")..].lines());
    for row in rows {
        let Some(row) = row.strip_prefix("| ") else {
            continue;
        };
        let mut cells = row.trim_end_matches(" |").split(" | ");
        let first = cells.next().unwrap();
        let input = match first.parse::<u8>() {
            Ok(_) => cells.next().unwrap(),
            Err(_) => first,
        };
        let own = ["A", "B"].contains(&input)
            || input.starts_with("C, ")
            || ["A:", "A with LF", "A without the last CRLF", "B:", "C:"]
                .iter()
                .any(|s| input.starts_with(s));
        let same = input == "The same, projected to New York";
        if !own && !same {
            continue;
        }
        let input = if same { before } else { input };
        before = input;
        let (input, projected) = match input.strip_suffix(", projected to New York") {
            Some(input) => (input, true),
            None => (input, same),
        };
        let outcome = cells.next().unwrap();
        run += 1;
        let result = catch_unwind(|| match example_waits(input) {
            true => {
                let agrees = catch_unwind(|| check_example(input, projected, outcome)).is_ok();
                assert!(!agrees, "{input} no longer waits for step 2 of #241");
                waiting.lock().unwrap().insert(input.to_string());
            }
            false => check_example(input, projected, outcome),
        });
        if result.is_err() {
            failed.push(row);
        }
    }
    assert!(failed.is_empty(), "{} differ: {failed:#?}", failed.len());
    assert_eq!(
        waiting.into_inner().unwrap().len(),
        EXAMPLES_THAT_WAIT.len()
    );
    assert_eq!(run, EXAMPLES);
}
/// 189 of files A and B and 93 of file C.
const EXAMPLES: usize = 296;
