//! Calendar files through the host API. Expected values are derived by hand from
//! docs/host.md, docs/icalendar.md and docs/engine.md. The files are file A or
//! file B of docs/icalendar.md with changes by line number.
#![cfg(feature = "ical")]
#[path = "../../tests/support/file.rs"]
mod file;

use file::File;
use occura::recurrence::{Instant, Reason};
use occura_host::{
    open_calendar, Calendar, CalendarStop, Detail, NamedPolicy, Occurrence, Status, Stop,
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
    open_calendar(&file.octets(), None, None).map_err(|e| e.stop)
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
        codes(open_calendar(&file.octets(), Some(zone), None).map_err(|e| e.stop))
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
    assert_eq!(codes(batch.get(1).unwrap()), invalid(Reason::IcalUid));
}

/// The lines that docs/icalendar.md gives for these inputs.
#[test]
fn where_a_fault_is() {
    let file = |file: &File, zone| {
        let stop = open_calendar(&file.octets(), zone, None).unwrap_err();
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
    assert_eq!(row(a().set(5, "UID:")), Some(5));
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
        open_calendar(&file.octets(), zone, None).unwrap_err()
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
        let calendar = open_calendar(&file.octets(), zone, None).unwrap();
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

/// `VTIMEZONE` is not used, whether the bundled data has the name or not.
#[test]
fn zones_are_those_of_the_bundled_data() {
    let defines = |name: &str| {
        let id = format!("TZID:{name}");
        let start = format!("DTSTART;TZID={name}:20240603T120000");
        let zone = [
            "BEGIN:VTIMEZONE",
            &id,
            "BEGIN:STANDARD",
            "DTSTART:20240101T000000",
            "TZOFFSETFROM:+0100",
            "TZOFFSETTO:+0100",
            "END:STANDARD",
            "END:VTIMEZONE",
        ];
        a().after(3, zone).set(7, start).cut([8, 9])
    };
    assert_eq!(only(&defines("Depot")), NO_ZONE);
    let calendar = read(&defines("America/New_York")).unwrap();
    let handle = calendar.batch().get(0).unwrap().unwrap();
    let next = handle.next(at("20240601T000000Z"), EFFORT);
    assert_eq!(next, Ok(at("20240603T160000Z")));
}

/// The reasons that only a calendar file has and that a file can give while
/// zones come from the bundled data. The other four are those of a VTIMEZONE.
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
    assert_eq!(only(&a().cut([5])), invalid(Reason::IcalUid));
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
        let calendar = open_calendar(&file, None, policy).unwrap();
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
        shared(open_calendar(&text, None, None).unwrap())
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
    let calendar = open_calendar(&padded(16_777_216), None, None).unwrap();
    assert_eq!(codes(calendar.batch().get(0).unwrap()), OPENED);
}
#[test]
fn text_past() {
    let calendar = open_calendar(&padded(16_777_217), None, None);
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
