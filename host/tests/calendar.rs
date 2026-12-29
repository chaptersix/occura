//! Calendar files through the host API. Expected values are derived by hand from
//! docs/host.md, docs/icalendar.md and docs/engine.md. The files are file A or
//! file B of docs/icalendar.md with changes by line number.
#![cfg(feature = "ical")]
#[path = "../../tests/support/file.rs"]
mod file;

use file::File;
use occura::recurrence::{Instant, Reason};
use occura_host::{
    open, open_calendar, Calendar, CalendarStop, Detail, Format, NamedPolicy, Occurrence, Status,
    Stop, ZoneSource,
};

const EFFORT: u32 = 100_000;
const NEW_YORK: Option<&str> = Some("America/New_York");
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
const OVERRIDE: [&str; 6] = [
    "BEGIN:VEVENT",
    "UID:a@example.com",
    "RECURRENCE-ID;TZID=America/New_York:20240604T120000",
    "DTSTART;TZID=America/New_York:20240604T150000",
    "DTEND;TZID=America/New_York:20240604T163000",
    "END:VEVENT",
];

fn a() -> File {
    File::new(&A)
}
fn b() -> File {
    a().after(10, OVERRIDE)
}
fn read(file: &File) -> Result<Calendar, Stop> {
    open_calendar(&file.octets(), None, None, None).map_err(|e| e.stop)
}
fn at(text: &str) -> i64 {
    text.parse::<Instant>().unwrap().unix_seconds()
}
fn codes<T>(result: Result<T, Stop>) -> (Status, Detail) {
    match result {
        Ok(_) => (Status::Ok, Detail::None),
        Err(stop) => (stop.status, stop.detail),
    }
}
/// Whether the only row of a file opened.
fn only(file: &File) -> (Status, Detail) {
    let calendar = read(file).unwrap();
    assert_eq!(calendar.batch().len(), 1);
    codes(calendar.batch().get(0).unwrap())
}

const OPENED: (Status, Detail) = (Status::Ok, Detail::None);
const LIMIT: (Status, Detail) = (Status::InputLimit, Detail::None);
const NO_ZONE: (Status, Detail) = (Status::MissingZone, Detail::None);
const fn invalid(reason: Reason) -> (Status, Detail) {
    (Status::Invalid, Detail::Engine(reason))
}
const fn unsupported(reason: Reason) -> (Status, Detail) {
    (Status::Unsupported, Detail::Engine(reason))
}

/// Every call of a handle on the moved series: June 3, 5, 6 and 7 from 16:00Z to
/// 17:00Z, and June 4 from 19:00Z to 20:30Z.
#[test]
fn a_handle_of_a_row() {
    let calendar = read(&b()).unwrap();
    let handle = calendar.batch().get(0).unwrap().unwrap();
    let june = |day, time| at(&format!("202406{day:02}T{time}Z"));
    let (from, to) = (june(1, "000000"), june(30, "000000"));

    assert_eq!(handle.next(from, EFFORT), Ok(june(3, "160000")));
    assert_eq!(
        handle.next(june(3, "160000"), EFFORT),
        Ok(june(4, "190000"))
    );
    let after = handle.next(june(7, "160000"), EFFORT);
    assert_eq!(codes(after), (Status::Exhausted, Detail::None));
    assert_eq!(handle.matches(june(4, "160000"), EFFORT), Ok(false));
    assert_eq!(handle.matches(june(4, "190000"), EFFORT), Ok(true));

    let page = handle.between(from, to, 2, EFFORT).unwrap();
    assert_eq!(page.items, [june(3, "160000"), june(4, "190000")]);
    let page = handle.resume(from, to, page.more.unwrap(), 9, EFFORT);
    let rest = [5, 6, 7].map(|day| june(day, "160000"));
    assert_eq!(page.unwrap().items, rest);

    let page = handle.overlapping(from, to, 2, EFFORT).unwrap();
    let item = |day| Occurrence {
        key: june(day, "160000"),
        start: june(day, "160000"),
        end: june(day, "170000"),
    };
    let moved = Occurrence {
        key: june(4, "160000"),
        start: june(4, "190000"),
        end: june(4, "203000"),
    };
    assert_eq!(page.items, [item(3), moved]);
    // The cursor is the start and the key, which differ.
    assert_eq!(page.more, Some((moved.start, moved.key)));
    let page = handle
        .resume_overlapping(from, to, moved.start, moved.key, 9, EFFORT)
        .unwrap();
    assert_eq!(page.items, [5, 6, 7].map(item));
    assert_eq!(page.more, None);
    let page = handle.resume_overlapping(from, to, to, from, 9, EFFORT);
    assert_eq!(codes(page), invalid(Reason::Cursor));
}

#[test]
fn the_keys_that_no_rule_contains() {
    let none = read(&b()).unwrap();
    let handle = none.batch().get(0).unwrap().unwrap();
    assert_eq!(handle.unmatched(EFFORT), Ok(vec![]));
    // The rule ends on June 7.
    let stray = [
        "BEGIN:VEVENT",
        "UID:a@example.com",
        "RECURRENCE-ID;TZID=America/New_York:20240610T120000",
        "DTSTART;TZID=America/New_York:20240610T150000",
        "END:VEVENT",
    ];
    let calendar = read(&b().after(10, stray)).unwrap();
    let handle = calendar.batch().get(0).unwrap().unwrap();
    assert_eq!(handle.unmatched(EFFORT), Ok(vec![at("20240610T160000Z")]));
    let short = (Status::BudgetExceeded, Detail::None);
    assert_eq!(codes(handle.unmatched(0)), short);
    // No other handle has changed instances.
    let daily = open(Format::CronKubernetes, "0 9 * * *", None, None, None, None);
    assert_eq!(daily.unwrap().unmatched(0), Ok(vec![]));
}

#[test]
fn calls_that_a_series_does_not_have() {
    let calendar = read(&a()).unwrap();
    let handle = calendar.batch().get(0).unwrap().unwrap();
    let start = at("20240603T160000Z");
    let previous = (Status::Unsupported, Detail::PreviousQuery);
    let end = (Status::Unsupported, Detail::EndQuery);
    assert_eq!(codes(handle.previous(start, EFFORT)), previous);
    assert_eq!(codes(handle.end_of(start, EFFORT)), end);
    assert_eq!(Detail::EndQuery.code(), 7);
    // An instant out of range comes before that.
    let out = (Status::OutOfRange, Detail::None);
    assert_eq!(codes(handle.previous(i64::MAX, EFFORT)), out);
    assert_eq!(codes(handle.end_of(i64::MAX, EFFORT)), out);
}

#[test]
fn which_component_a_row_is() {
    let file = b()
        .after(3, ["METHOD:REQUEST"])
        .after(11, ["BEGIN:VCALENDAR", "BEGIN:VTODO", "END:VTODO"])
        .after(11, ["BEGIN:VJOURNAL", "UID:j", "END:VJOURNAL"])
        .after(11, ["END:VCALENDAR"]);
    let calendar = read(&file).unwrap();
    let row = |i| {
        (
            calendar.kind(i),
            calendar.uid(i),
            calendar.method(i),
            calendar.line(i),
        )
    };
    let uid = Some("a@example.com");
    let first = (Some("VEVENT"), uid, Some("REQUEST"), Some(5));
    assert_eq!(calendar.batch().len(), 3);
    assert_eq!(row(0), first);
    assert_eq!(row(1), (Some("VTODO"), None, None, Some(20)));
    assert_eq!(row(2), (Some("VJOURNAL"), Some("j"), None, Some(22)));
    // There is no fourth row.
    assert_eq!(row(3), (None, None, None, None));
    assert!(calendar.batch().get(3).is_none());
}

/// The text comes first, then the zone, and then the rows, which do not fail
/// the call.
#[test]
fn order_of_the_faults() {
    let open = |file: &File, zone| {
        codes(open_calendar(&file.octets(), Some(zone), None, None).map_err(|e| e.stop))
    };
    let cut = invalid(Reason::IcalStructure);
    assert_eq!(open(&a().cut([11]), "Mars/Olympus"), cut);
    let bad = a().set(9, "RRULE:FREQ=OFTEN");
    assert_eq!(open(&bad, "Mars/Olympus"), NO_ZONE);
    assert_eq!(open(&bad, "UTC"), OPENED);
    // The names are exact.
    for zone in ["", "america/new_york", "EASTERN"] {
        assert_eq!(open(&a(), zone), NO_ZONE, "{zone}");
    }
}

/// A file with an encoding other than UTF-8 loses only the events that have such
/// a line, and a fold can lie inside a character.
#[test]
fn octets_that_are_no_text() {
    let latin = b().after(5, [b"SUMMARY:Caf\xe9"]);
    let latin = latin.after(10, ["BEGIN:VEVENT", "UID:b", "DTSTART:20240603T160000Z"]);
    let calendar = read(&latin.after(10, ["END:VEVENT"])).unwrap();
    let first = codes(calendar.batch().get(0).unwrap());
    assert_eq!(first, invalid(Reason::ContentLine));
    assert_eq!(calendar.fault_line(0), Some(6));
    assert_eq!(codes(calendar.batch().get(1).unwrap()), OPENED);

    let folded = a().set(5, b"UID:caf\xc3\r\n \xa9");
    let calendar = read(&folded).unwrap();
    assert_eq!(calendar.uid(0), Some("caf\u{e9}"));
    assert_eq!(codes(calendar.batch().get(0).unwrap()), OPENED);
}

#[test]
fn the_rows_without_the_calendar() {
    let calendar = read(&a().after(10, ["BEGIN:VEVENT", "UID:", "END:VEVENT"])).unwrap();
    let batch = calendar.into_batch();
    assert_eq!(batch.len(), 2);
    let next = batch.get(0).unwrap().unwrap();
    let next = next.next(at("20240601T000000Z"), EFFORT);
    assert_eq!(next, Ok(at("20240603T160000Z")));
    assert_eq!(codes(batch.get(1).unwrap()), invalid(Reason::MissingStart));
}

/// The lines that docs/icalendar.md gives for these inputs.
#[test]
fn where_a_fault_is() {
    let file = |file: &File, zone| {
        let stop = open_calendar(&file.octets(), zone, None, None).unwrap_err();
        (stop.stop.status, stop.line)
    };
    assert_eq!(file(&nested(7), None), (Status::InputLimit, Some(16)));
    let cut = a().cut([11]);
    assert_eq!(file(&cut, None), (Status::Invalid, Some(1)));
    // No line of the file has this zone.
    let zone = Some("Mars/Olympus");
    assert_eq!(file(&a(), zone), (Status::MissingZone, None));

    let row = |file: File| read(&file).unwrap().fault_line(0);
    assert_eq!(row(a()), None);
    // Without a UID it is a series, and an override without one has a fault.
    assert_eq!(row(a().set(5, "UID:")), None);
    let key = ["RECURRENCE-ID:20240604T160000Z"];
    assert_eq!(row(a().set(5, "UID:").after(4, key)), Some(6));
    assert_eq!(
        row(a().set(9, "RRULE:FREQ=WEEKLY;BYDAY=TU;COUNT=5")),
        Some(4)
    );
    // The override has lines 11 to 16.
    let mut ruled = OVERRIDE.to_vec();
    ruled.insert(5, "RRULE:FREQ=DAILY");
    assert_eq!(row(a().after(10, ruled)), Some(11));
    let mut short = OVERRIDE;
    short[3] = "DTSTART;TZID=America/New_York:2024";
    assert_eq!(row(a().after(10, short)), Some(14));
    assert_eq!(read(&a()).unwrap().fault_line(1), None);
}

#[test]
fn a_stop_of_a_file_as_text() {
    let stop = |file: &File, zone| -> CalendarStop {
        open_calendar(&file.octets(), zone, None, None).unwrap_err()
    };
    let version = stop(&a().set(2, "VERSION:1.0"), None);
    assert_eq!(version.to_string(), "line 2: unsupported: VERSION");
    let zone = stop(&a(), Some("Mars/Olympus"));
    assert_eq!(zone.to_string(), "missing-zone");
}

/// Unlike `open`, whose zone has to be that of the text.
#[test]
fn the_zone_is_for_events_without_one() {
    let start = |file: &File, zone| {
        let calendar = open_calendar(&file.octets(), zone, None, None).unwrap();
        let handle = calendar.batch().get(0).unwrap();
        handle.and_then(|h| h.next(at("20240601T000000Z"), EFFORT))
    };
    let single = |line: &str| a().set(7, line).cut([8, 9]);
    let floating = single("DTSTART:20240603T120000");
    assert_eq!(codes(start(&floating, None)), NO_ZONE);
    assert_eq!(start(&floating, NEW_YORK), Ok(at("20240603T160000Z")));
    let day = single("DTSTART;VALUE=DATE:20240603");
    assert_eq!(codes(start(&day, None)), NO_ZONE);
    assert_eq!(start(&day, NEW_YORK), Ok(at("20240603T040000Z")));
    // Tokyo is nine hours before UTC, and has no part in these.
    let tokyo = Some("Asia/Tokyo");
    assert_eq!(start(&floating, tokyo), Ok(at("20240603T030000Z")));
    let utc = single("DTSTART:20240603T160000Z");
    for zone in [None, tokyo] {
        assert_eq!(start(&utc, zone), Ok(at("20240603T160000Z")));
        assert_eq!(start(&a(), zone), Ok(at("20240603T160000Z")));
    }
}

/// A definition with one observance from 2024 on, lines 1 to 8.
fn defines(name: &str, offset: &str) -> [String; 8] {
    [
        "BEGIN:VTIMEZONE".into(),
        format!("TZID:{name}"),
        "BEGIN:STANDARD".into(),
        "DTSTART:20240101T000000".into(),
        "TZOFFSETFROM:+0100".into(),
        format!("TZOFFSETTO:{offset}"),
        "END:STANDARD".into(),
        "END:VTIMEZONE".into(),
    ]
}
/// File A with these lines from line 4 on, and one event in the zone, at noon on
/// June 3.
fn asks(name: &str, definitions: &[String]) -> File {
    let start = format!("DTSTART;TZID={name}:20240603T120000");
    let file = a().set(7, start).cut([8, 9]);
    file.after(3, definitions)
}
fn defined(name: &str, offset: &str) -> File {
    asks(name, &defines(name, offset))
}
fn with_zones(file: &File, zones: Option<ZoneSource>) -> Calendar {
    open_calendar(&file.octets(), None, None, zones).unwrap()
}

/// America/New_York is four hours before UTC in June, and one after it by the file.
#[test]
fn where_the_zone_of_a_name_comes_from() {
    let start = |name: &str, zones| {
        let calendar = with_zones(&defined(name, "+0100"), zones);
        let handle = calendar.batch().get(0).unwrap();
        handle.and_then(|h| h.next(at("20240601T000000Z"), EFFORT))
    };
    let (new_york, file) = (at("20240603T160000Z"), at("20240603T110000Z"));
    let known = |zones| start("America/New_York", zones);
    let depot = |zones| start("Depot", zones);
    for zones in [None, Some(ZoneSource::Bundled)] {
        assert_eq!(known(zones), Ok(new_york));
        assert_eq!(codes(depot(zones)), NO_ZONE);
    }
    assert_eq!(known(Some(ZoneSource::Unknown)), Ok(new_york));
    assert_eq!(depot(Some(ZoneSource::Unknown)), Ok(file));
    assert_eq!(known(Some(ZoneSource::File)), Ok(file));
    assert_eq!(depot(Some(ZoneSource::File)), Ok(file));
    // Without a definition the bundled zone is used in every case.
    let calendar = with_zones(&a(), Some(ZoneSource::File));
    let handle = calendar.batch().get(0).unwrap().unwrap();
    assert_eq!(handle.next(at("20240601T000000Z"), EFFORT), Ok(new_york));
}

#[test]
fn names_of_the_choices() {
    let names: Vec<_> = ZoneSource::ALL.iter().map(|zones| zones.name()).collect();
    assert_eq!(names, ["bundled", "unknown", "file"]);
    for &zones in ZoneSource::ALL {
        assert_eq!(ZoneSource::from_name(zones.name()), Ok(zones));
    }
    assert_eq!(ZoneSource::default(), ZoneSource::Bundled);
    for wrong in ["", "Bundled", "always", " file"] {
        let stop = ZoneSource::from_name(wrong).unwrap_err();
        assert_eq!(
            (stop.status, stop.detail),
            (Status::Unsupported, Detail::UnknownZones)
        );
    }
}

/// A floating time takes the zone of the call, and the zone of the call is always
/// a bundled one.
#[test]
fn a_definition_is_no_projection_zone() {
    let definition = defines("America/New_York", "+0100");
    let floating = a().set(7, "DTSTART:20240603T120000").cut([8, 9]);
    let floating = floating.after(3, &definition);
    for &zones in ZoneSource::ALL {
        let calendar = open_calendar(&floating.octets(), NEW_YORK, None, Some(zones)).unwrap();
        let handle = calendar.batch().get(0).unwrap().unwrap();
        let next = handle.next(at("20240601T000000Z"), EFFORT);
        assert_eq!(next, Ok(at("20240603T160000Z")));
        let depot = defined("Depot", "+0100").octets();
        let stop = open_calendar(&depot, Some("Depot"), None, Some(zones)).unwrap_err();
        assert_eq!((stop.stop.status, stop.line), (Status::MissingZone, None));
    }
}

/// Of a definition, and every row that asks for it has it.
#[test]
fn faults_of_a_definition() {
    let row = |file: File, zones| {
        let calendar = with_zones(&file, Some(zones));
        let row = codes(calendar.batch().get(0).unwrap());
        (row, calendar.fault_line(0))
    };
    let bad = || defined("Depot", "+01");
    // The event begins in line 12, and TZOFFSETTO is line 9.
    let offset = (invalid(Reason::IcalOffset), Some(9));
    assert_eq!(row(bad(), ZoneSource::Unknown), offset);
    assert_eq!(row(bad(), ZoneSource::File), offset);
    assert_eq!(row(bad(), ZoneSource::Bundled), (NO_ZONE, Some(12)));
    let good = defines("Depot", "+0100");
    let mut late = good.clone();
    late[3] += "Z";
    let onset = (invalid(Reason::IcalOnset), Some(7));
    assert_eq!(row(asks("Depot", &late), ZoneSource::File), onset);
    let empty = [&good[..2], &good[7..]].concat();
    let observance = (invalid(Reason::IcalObservance), Some(4));
    assert_eq!(row(asks("Depot", &empty), ZoneSource::File), observance);
    let twice = [good, defines("Depot", "+0200")].concat();
    let conflict = (invalid(Reason::IcalConflict), Some(12));
    assert_eq!(row(asks("Depot", &twice), ZoneSource::File), conflict);
}

/// Each object with the same definition first. An object has 9 lines without
/// definitions, and so object 2 begins in line 18.
#[test]
fn a_definition_in_two_objects() {
    let rows = |objects: [File; 2]| {
        let text = objects.map(|object| object.octets()).concat();
        let calendar = open_calendar(&text, None, None, Some(ZoneSource::File)).unwrap();
        assert_eq!(calendar.batch().len(), 2);
        [0, 1].map(|row| {
            let state = codes(calendar.batch().get(row).unwrap());
            (state, calendar.fault_line(row))
        })
    };
    // TZOFFSETTO is line 9 of each object.
    let bad = || defined("Depot", "+02");
    let offset = |line| (invalid(Reason::IcalOffset), Some(line));
    assert_eq!(rows([bad(), bad()]), [offset(9), offset(17 + 9)]);
    // The other definition of object 2 begins in its line 12.
    let good = defines("Depot", "+0100");
    let two = [good.clone(), defines("Depot", "+0200")].concat();
    let conflict = (invalid(Reason::IcalConflict), Some(17 + 12));
    let objects = [asks("Depot", &good), asks("Depot", &two)];
    assert_eq!(rows(objects), [(OPENED, None), conflict]);
}

// The limits of one definition, by its lines, and only if definitions are used.

/// An observance that changes no offset, from 1970 on.
fn from_1970(rule: &str) -> Vec<String> {
    let mut lines = defines("Depot", "+0100").to_vec();
    lines[3] = "DTSTART:19700101T000000".into();
    lines.insert(6, rule.into());
    lines
}
/// At the BEGIN line of the definition, if it is past the limit.
#[track_caller]
fn definition(lines: &[String], status: (Status, Detail), line: Option<usize>) {
    let file = asks("Depot", lines);
    let calendar = with_zones(&file, Some(ZoneSource::Unknown));
    let found = codes(calendar.batch().get(0).unwrap());
    assert_eq!((found, calendar.fault_line(0)), (status, line));
    assert_eq!(only(&file), NO_ZONE);
}

fn observances(n: usize) -> Vec<String> {
    let lines = defines("Depot", "+0100");
    let all = (0..n).flat_map(|_| lines[2..7].to_vec());
    let head = lines[..2].iter().cloned();
    head.chain(all).chain([lines[7].clone()]).collect()
}
#[test]
fn observances_at() {
    definition(&observances(1024), OPENED, None);
}
/// The line is that of the last observance: 5 for each of the 1,024 before it, and 5
/// before the first.
#[test]
fn observances_past() {
    definition(&observances(1025), LIMIT, Some(5 * 1024 + 6));
}

/// docs/icalendar.md counts the days of these rules from January 1, 1970.
fn daily(parts: &str, until: u32) -> Vec<String> {
    from_1970(&format!("RRULE:FREQ=DAILY;{parts}UNTIL={until}T000000Z"))
}
#[test]
fn periods_at() {
    definition(&daily("BYMONTH=1;BYMONTHDAY=1;", 47_071_128), OPENED, None);
}
#[test]
fn periods_past() {
    let past = daily("BYMONTH=1;BYMONTHDAY=1;", 47_071_129);
    definition(&past, LIMIT, Some(4));
}
#[test]
fn onsets_at() {
    definition(&daily("", 21_490_606), OPENED, None);
}
#[test]
fn onsets_past() {
    definition(&daily("", 21_490_607), LIMIT, Some(4));
}

/// Yearly rules from January 1, 1601: five through 9999, of 8,399 years, and one
/// through 3320, of 1,720. That makes 43,715 years, each counted as 366 days, which
/// are 15,999,690. A daily one takes the other 310, through November 6.
fn period_days(until: u32) -> Vec<String> {
    let forever = ["FREQ=YEARLY"; 5].map(String::from);
    let ends = [
        "FREQ=YEARLY;UNTIL=33200101T000000Z".into(),
        format!("FREQ=DAILY;UNTIL={until}T000000Z"),
    ];
    let lines = defines("Depot", "+0100");
    let observance = |rule: &String| {
        let mut lines = lines[2..7].to_vec();
        lines[1] = "DTSTART:16010101T000000".into();
        lines.insert(4, format!("RRULE:{rule}"));
        lines
    };
    let rules = forever.iter().chain(&ends).flat_map(observance);
    let head = lines[..2].iter().cloned();
    head.chain(rules).chain([lines[7].clone()]).collect()
}
#[test]
fn period_days_at() {
    definition(&period_days(16_011_106), OPENED, None);
}
#[test]
fn period_days_past() {
    definition(&period_days(16_011_107), LIMIT, Some(4));
}

// The work of all definitions of a file. docs/host.md promises that 100 of the
// ordinary kind fit.

/// `n` objects, each with an event and a definition with two yearly rules from
/// 1601 on, as Outlook writes them. Their names differ, or are all the same. Then
/// one with an event in UTC. A definition has 14 lines from the third line of its
/// object, which has 22.
fn ordinary(n: usize, same: bool) -> Vec<u8> {
    let observance = |kind: &str, month, day, from, to| {
        format!(
            "BEGIN:{kind}\nDTSTART:1601{month:02}01T020000\nTZOFFSETFROM:{from}\n\
             TZOFFSETTO:{to}\nRRULE:FREQ=YEARLY;BYMONTH={month};BYDAY={day}\nEND:{kind}\n"
        )
    };
    let rules = observance("STANDARD", 11, "1SU", "-0400", "-0500")
        + &observance("DAYLIGHT", 3, "2SU", "-0500", "-0400");
    let object = |i: usize| {
        let name = if same { 0 } else { i };
        format!(
            "BEGIN:VCALENDAR\nVERSION:2.0\nBEGIN:VTIMEZONE\nTZID:Zone {name}\n{rules}\
             END:VTIMEZONE\nBEGIN:VEVENT\nUID:{i}\nDTSTART;TZID=Zone {name}:20240603T120000\n\
             END:VEVENT\nEND:VCALENDAR\n"
        )
    };
    let utc = "BEGIN:VCALENDAR\nVERSION:2.0\nBEGIN:VEVENT\nUID:utc\n\
               DTSTART:20240603T160000Z\nEND:VEVENT\nEND:VCALENDAR\n";
    ((0..n).map(object).collect::<String>() + utc).into()
}

#[test]
fn definitions_at() {
    let file = ordinary(100, false);
    let calendar = open_calendar(&file, None, None, Some(ZoneSource::File)).unwrap();
    assert_eq!(calendar.batch().len(), 101);
    for row in 0..101 {
        let handle = calendar.batch().get(row).unwrap().unwrap();
        let next = handle.next(at("20240601T000000Z"), EFFORT);
        assert_eq!(next, Ok(at("20240603T160000Z")));
    }
}

/// The first rows are open, all after them have the limit with the line of their
/// own definition, and the event in UTC is not affected.
#[test]
fn definitions_past() {
    let open = |n, same| {
        let file = ordinary(n, same);
        open_calendar(&file, None, None, Some(ZoneSource::Unknown)).unwrap()
    };
    let calendar = open(1000, false);
    let state = |row| codes(calendar.batch().get(row).unwrap());
    let good = (0..1000).take_while(|&row| state(row) == OPENED).count();
    assert!((100..1000).contains(&good), "{good}");
    for row in good..1000 {
        assert_eq!(
            (state(row), calendar.fault_line(row)),
            (LIMIT, Some(22 * row + 3))
        );
    }
    assert_eq!(state(1000), OPENED);
    // The same definition in each object is built once.
    let calendar = open(1000, true);
    let all = (0..1001).map(|row| codes(calendar.batch().get(row).unwrap()));
    assert!(all.eq([OPENED; 1001]));
}

/// The reasons that only a calendar file has, but for the four of a VTIMEZONE,
/// which `faults_of_a_definition` has.
#[test]
fn reasons_of_the_reader() {
    let stream = |file: File| codes(read(&file));
    let structure = invalid(Reason::IcalStructure);
    assert_eq!(stream(a().cut([11])), structure);
    let version = stream(a().set(2, "VERSION:1.0"));
    assert_eq!(version, unsupported(Reason::IcalVersion));
    let scale = stream(a().after(3, ["CALSCALE:JULIAN"]));
    assert_eq!(scale, unsupported(Reason::IcalScale));
    let twice = stream(a().after(3, ["VERSION:2.0"]));
    assert_eq!(twice, invalid(Reason::IcalRepeated));
    let alone = a().set(5, "RECURRENCE-ID:20240604T160000Z");
    assert_eq!(only(&alone), invalid(Reason::IcalUid));
    let sequence = b().set(10, "END:VEVENT").after(10, ["BEGIN:VEVENT"]);
    let sequence = sequence.after(10, [OVERRIDE[1], OVERRIDE[2], "SEQUENCE:x", "END:VEVENT"]);
    assert_eq!(only(&sequence), invalid(Reason::IcalSequence));
    let master = a().after(10, A[3..10].iter());
    assert_eq!(only(&master), invalid(Reason::IcalMaster));
    let codes: Vec<u32> = [
        Reason::IcalStructure,
        Reason::IcalVersion,
        Reason::IcalScale,
        Reason::IcalRepeated,
        Reason::IcalUid,
        Reason::IcalSequence,
        Reason::IcalMaster,
        Reason::IcalOffset,
        Reason::IcalOnset,
        Reason::IcalObservance,
        Reason::IcalConflict,
    ]
    .map(|reason| Detail::Engine(reason).code())
    .into();
    assert_eq!(codes, (249..=259).collect::<Vec<_>>());
}

#[test]
fn a_policy_is_for_every_row() {
    // 02:30 on March 10 does not exist in New York.
    let gap = "DTSTART;TZID=America/New_York:20240310T023000";
    let events = |uid| ["BEGIN:VEVENT", uid, gap, "END:VEVENT"];
    let file = a().cut(4..=10).after(3, events("UID:a").iter());
    let file = file.after(3, events("UID:b").iter()).octets();
    let first = |policy, row| {
        let calendar = open_calendar(&file, None, policy, None).unwrap();
        let handle = calendar.batch().get(row).unwrap();
        codes(handle.and_then(|h| h.next(at("20240310T072959Z"), EFFORT)))
    };
    for row in [0, 1] {
        assert_eq!(first(None, row), OPENED);
        let skipped = first(Some(NamedPolicy::LiteralClock), row);
        assert_eq!(skipped, (Status::KnownEmpty, Detail::None));
        let rejected = first(Some(NamedPolicy::Reject), row);
        assert_eq!(rejected, (Status::MissingTime, Detail::None));
    }
}

#[test]
fn a_calendar_outlives_its_text_and_crosses_threads() {
    fn shared<T: Send + Sync + 'static>(value: T) -> T {
        value
    }
    let calendar = {
        let text = a().octets();
        shared(open_calendar(&text, None, None, None).unwrap())
    };
    let start = std::thread::spawn(move || {
        let handle = calendar.batch().get(0).unwrap().unwrap();
        handle.next(at("20240601T000000Z"), EFFORT)
    });
    assert_eq!(start.join().unwrap(), Ok(at("20240603T160000Z")));
}

// ------------------------------------------------------------------- limits
//
// The rows of the table "Limits" in docs/icalendar.md that a file can reach here,
// with the same files.

/// Line ends up to so many octets.
fn padded(octets: usize) -> Vec<u8> {
    let mut text = a().octets();
    text.resize(octets, b'\n');
    text
}
#[test]
fn text_at() {
    let calendar = open_calendar(&padded(16_777_216), None, None, None).unwrap();
    assert_eq!(codes(calendar.batch().get(0).unwrap()), OPENED);
}
#[test]
fn text_past() {
    let calendar = open_calendar(&padded(16_777_217), None, None, None);
    assert_eq!(codes(calendar.map_err(|e| e.stop)), LIMIT);
}

fn nested(n: usize) -> File {
    let begins = (1..=n).map(|i| format!("BEGIN:X-{i}"));
    let ends = (1..=n).rev().map(|i| format!("END:X-{i}"));
    a().after(9, begins.chain(ends))
}
#[test]
fn nesting_at() {
    assert_eq!(only(&nested(6)), OPENED);
}
#[test]
fn nesting_past() {
    assert_eq!(codes(read(&nested(7))), LIMIT);
}

fn todos(n: usize) -> File {
    let lines = |k| ["BEGIN:VTODO".into(), format!("UID:{k}"), "END:VTODO".into()];
    a().cut(4..=10).after(3, (1..=n).flat_map(lines))
}
#[test]
fn rows_at() {
    let calendar = read(&todos(65_536)).unwrap();
    assert_eq!(calendar.batch().len(), 65_536);
    assert_eq!(calendar.uid(65_535), Some("65536"));
    assert_eq!(calendar.line(65_535), Some(196_609));
    assert_eq!(codes(calendar.batch().get(65_535).unwrap()), OPENED);
}
#[test]
fn rows_past() {
    assert_eq!(codes(read(&todos(65_537))), LIMIT);
}

fn comments(n: usize) -> File {
    a().after(9, (0..n).map(|_| "COMMENT:x"))
}
#[test]
fn properties_at() {
    assert_eq!(only(&comments(4_091)), OPENED);
}
#[test]
fn properties_past() {
    assert_eq!(only(&comments(4_092)), LIMIT);
}

fn calendar_properties(n: usize) -> File {
    a().after(3, (0..n).map(|_| "X-A:1"))
}
#[test]
fn calendar_properties_at() {
    assert_eq!(only(&calendar_properties(4_094)), OPENED);
}
#[test]
fn calendar_properties_past() {
    assert_eq!(codes(read(&calendar_properties(4_095))), LIMIT);
}

fn parameters(n: usize) -> File {
    let more = ";X-A=1".repeat(n);
    let line = format!("DTSTART{more};TZID=America/New_York:20240603T120000");
    a().set(7, line)
}
#[test]
fn parameters_at() {
    assert_eq!(only(&parameters(63)), OPENED);
}
#[test]
fn parameters_past() {
    assert_eq!(only(&parameters(64)), LIMIT);
}

fn overrides(n: usize) -> File {
    let lines = [
        "BEGIN:VEVENT",
        "UID:a@example.com",
        "RECURRENCE-ID:20240604T160000Z",
        "STATUS:CANCELLED",
        "END:VEVENT",
    ];
    a().after(10, lines.iter().cycle().take(n * lines.len()))
}
#[test]
fn overrides_at() {
    let calendar = read(&overrides(65_536)).unwrap();
    let handle = calendar.batch().get(0).unwrap().unwrap();
    let next = handle.next(at("20240603T160000Z"), EFFORT);
    assert_eq!(next, Ok(at("20240605T160000Z")));
}
#[test]
fn overrides_past() {
    assert_eq!(only(&overrides(65_537)), LIMIT);
}

/// Three lines of 25 octets, without the zeros and with their line ends.
fn zeros(n: usize) -> File {
    let rule = format!("RRULE:FREQ=DAILY;COUNT={}5", "0".repeat(n));
    a().set(7, "DTSTART:20240603T160000Z").set(9, rule).cut([8])
}
#[test]
fn fragment_at() {
    assert_eq!(only(&zeros(65_486)), OPENED);
}
#[test]
fn fragment_past() {
    assert_eq!(only(&zeros(65_487)), LIMIT);
}
