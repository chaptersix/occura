#![cfg(feature = "ical")]
//! Content lines, parameters, components and limits of calendar files.
//!
//! Every expected value is derived by hand from docs/icalendar.md, and the
//! files are the examples there: file A or file B with changes by line number.
//! Reading does not evaluate dates, rules or zones, which tests/ical.rs does. An example whose fault
//! or occurrences come from those is here only to show that its lines have no
//! fault, and says so with `clean`.
#[path = "support/file.rs"]
mod file;

use file::File;
use occura::recurrence::ical::{Event, Fault, Kind, Lines, Stream};
use occura::recurrence::{Error, Reason, Zone, Zones};
use Error::{InputLimit, Invalid, Unsupported};
use Kind::{Journal, Todo};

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
const UID: Option<&str> = Some("a@example.com");

fn a() -> File {
    File::new(&A)
}
fn b() -> File {
    File::new(A[..10].iter().chain(&OVERRIDE))
}

type Row = (Kind, Option<String>, usize, Option<(Error, usize)>);

fn pair(fault: &Fault) -> (Error, usize) {
    (fault.error().clone(), fault.line())
}
fn read(octets: &[u8]) -> Result<Vec<Row>, (Error, usize)> {
    let stream = Stream::read(octets).map_err(|fault| pair(&fault))?;
    let row = |event: Event<'_>| {
        let uid = event.uid().map(String::from);
        (event.kind(), uid, event.line(), event.fault().map(pair))
    };
    Ok(stream.events().map(row).collect())
}
fn rows(file: &File) -> Vec<Row> {
    read(&file.octets()).unwrap()
}
fn event(uid: Option<&str>, line: usize, fault: Option<(Error, usize)>) -> Row {
    (Kind::Event, uid.map(String::from), line, fault)
}

/// One event, that of file A, without a fault in its lines.
#[track_caller]
fn clean(file: File) {
    clean_at(file, 4);
}
/// The same, where a change moves its BEGIN line.
#[track_caller]
fn clean_at(file: File, line: usize) {
    assert_eq!(rows(&file), [event(UID, line, None)]);
}
/// The same with a fault.
#[track_caller]
fn faulty(file: File, error: Error, line: usize) {
    assert_eq!(rows(&file), [event(UID, 4, Some((error, line)))]);
}
/// One event whose UID is not known.
#[track_caller]
fn nameless(file: File, error: Error, line: usize) {
    assert_eq!(rows(&file), [event(None, 4, Some((error, line)))]);
}
#[track_caller]
fn refused(file: File, error: Error, line: usize) {
    assert_eq!(read(&file.octets()), Err((error, line)));
}

const CONTENT: Error = Invalid(Reason::ContentLine);
const STRUCTURE: Error = Invalid(Reason::IcalStructure);

// ---- content lines ----

#[test]
fn unchanged_files() {
    clean(a());
    clean(b());
}

#[test]
fn line_ends() {
    // LF alone, also mixed with CRLF, and no line end at all after the last.
    let one = Ok(vec![event(UID, 4, None)]);
    assert_eq!(read(&a().ending(b"\n")), one);
    let mut mixed = a().octets();
    mixed.remove(15);
    assert!(mixed.starts_with(b"BEGIN:VCALENDAR\nVERSION:2.0\r\n"));
    assert_eq!(read(&mixed), one);
    let mut open = a().octets();
    open.truncate(open.len() - 2);
    assert_eq!(read(&open), one);
    // A CR that no LF follows belongs to its line.
    open.push(b'\r');
    assert_eq!(read(&open), Err((STRUCTURE, 11)));
    faulty(a().after(9, ["\r"]), CONTENT, 10);
}

#[test]
fn byte_order_mark() {
    clean(a().set(1, b"\xEF\xBB\xBFBEGIN:VCALENDAR"));
    // Only at the start of the stream, and only once.
    refused(
        a().set(1, b"\xEF\xBB\xBF\xEF\xBB\xBFBEGIN:VCALENDAR"),
        STRUCTURE,
        1,
    );
    faulty(a().after(9, [b"\xEF\xBB\xBFX-A:1"]), CONTENT, 10);
    // It takes no line, so a blank after it begins the first one.
    refused(a().set(1, b"\xEF\xBB\xBF BEGIN:VCALENDAR"), STRUCTURE, 1);
}

#[test]
fn folds() {
    clean(a().set(7, "DTSTART;TZID=America/New_\r\n York:20240603T120000"));
    clean(a().set(
        7,
        "DTSTART;TZID=America/New_York:2024\r\n\t0603T12\r\n 0000",
    ));
    // A line of one SPACE is a fold and not an empty line.
    clean(a().after(9, ["SUMMARY:one", " "]).set(10, "end:vevent"));
    faulty(a().after(9, ["SUMMARY:one", "  two", "X_A:1"]), CONTENT, 12);
    // Structure can be folded, and has the number of its first line.
    clean(
        a().set(4, "BEG\r\n IN:VEV\r\n ENT")
            .set(10, "END\r\n\t:VEVENT"),
    );
    refused(a().set(10, "END:VEV\r\n X"), STRUCTURE, 10);
    // The first line of the stream continues nothing.
    refused(a().set(1, " BEGIN:VCALENDAR"), STRUCTURE, 1);
}

#[test]
fn a_fold_inside_a_character() {
    let folded: [&[u8]; 2] = [b"SUMMARY:Caf\xC3", b" \xA9"];
    let file = a().after(9, folded).octets();
    let stream = Stream::read(&file).unwrap();
    let event = stream.events().next().unwrap();
    assert!(event.fault().is_none());
    let lines = event.components().next().unwrap().lines().unwrap();
    let texts: Vec<_> = lines.map(|line| line.text().to_string()).collect();
    assert_eq!(texts[6], "SUMMARY:Caf\u{E9}");
}

#[test]
fn empty_lines() {
    clean(a().after(9, [""]));
    clean_at(a().after(4, ["", "", ""]).after(1, [""]).after(11, [""]), 5);
    let mut file = b"\r\n\n".to_vec();
    file.extend(a().octets());
    assert_eq!(read(&file), Ok(vec![event(UID, 6, None)]));
    // A fold continues an empty line too. The line begins there.
    faulty(a().after(9, ["", " Room 4"]), CONTENT, 10);
}

#[test]
fn malformed_lines() {
    faulty(a().after(9, ["SUMMARY:Lunch", "Room 4"]), CONTENT, 11);
    faulty(a().after(9, [":x"]), CONTENT, 10);
    faulty(a().after(9, [";x:y"]), CONTENT, 10);
    faulty(a().after(9, ["SUMMARY"]), CONTENT, 10);
    faulty(a().after(9, ["SUMMARY :x"]), CONTENT, 10);
    faulty(a().after(9, ["R\u{E9}SUM\u{E9}:x"]), CONTENT, 10);
    faulty(a().after(9, [b"SUMMARY:Caf\xE9"]), CONTENT, 10);
    // BEGIN and END without `:` or `;` are no structure.
    faulty(a().after(9, ["BEGIN", "END"]), CONTENT, 10);
    faulty(a().after(9, ["END"]), CONTENT, 10);
    refused(a().after(3, ["END"]), CONTENT, 4);
    refused(a().set(4, "BEGIN VEVENT"), CONTENT, 4);
    clean(a().after(9, ["BEGIN:VALARM", "END", "END:VALARM"]));
    // Nor are they if the line is not UTF-8. Line 10 closes nothing.
    faulty(a().after(9, [b"END:VEVENT\xFF"]), CONTENT, 10);
    refused(a().set(10, b"END:VEVENT\xE9"), STRUCTURE, 11);
    // The first of two faults.
    faulty(a().after(5, ["Room 4"]).after(9, ["Room 5"]), CONTENT, 6);
}

#[test]
fn names_have_no_case() {
    clean(a().set(7, "dtstart;tzid=America/New_York:20240603T120000"));
    clean(a().set(1, "begin:VCalendar").set(2, "Version:2.0"));
    clean(a().set(5, "uid:a@example.com"));
}

#[test]
fn control_characters() {
    // Anywhere in a property that is read, and nowhere else.
    nameless(a().set(5, b"UID:a\rb"), CONTENT, 5);
    for octet in (0u8..=8).chain(11..=12).chain(14..=31).chain([127]) {
        nameless(a().set(5, [b"UID:a", &[octet][..]].concat()), CONTENT, 5);
        clean(a().after(9, [[b"SUMMARY:a", &[octet][..], b"b"].concat()]));
    }
    let tab = rows(&a().set(5, "UID:a\tb"));
    assert_eq!(tab, [event(Some("a\tb"), 4, None)]);
    // In any part of a folded line.
    nameless(a().set(5, "UID:a\u{1}\r\n b"), CONTENT, 5);
    nameless(a().set(5, "UID:a\r\n b\u{1}"), CONTENT, 5);
    // U+0085 is a control character of Unicode and not of the RFC.
    let next = rows(&a().set(5, "UID:a\u{85}"));
    assert_eq!(next, [event(Some("a\u{85}"), 4, None)]);
    faulty(a().set(7, "DTSTART;X-A=\u{1}:20240603T160000Z"), CONTENT, 7);
    faulty(a().after(9, ["STATUS:\u{1}"]), CONTENT, 10);
    // In a master SEQUENCE and DTSTAMP are skipped, and EXRULE always.
    clean(a().after(9, ["SEQUENCE:\u{1}", "DTSTAMP:\u{1}", "EXRULE:\u{1}"]));
    // In an override the time properties wait until the master is compiled.
    clean(
        b().set(13, "RECURRENCE-ID:\u{1}")
            .set(14, "DTSTART:2024\u{1}"),
    );
    clean(b().after(15, ["RRULE:FREQ=DAILY\u{1}"]));
    faulty(b().after(15, ["STATUS:\u{1}"]), CONTENT, 16);
    // On a property of the calendar object it fails the stream.
    refused(a().after(3, ["METHOD:\u{1}"]), CONTENT, 4);
    clean_at(a().after(3, ["X-A:\u{1}"]), 5);
}

#[test]
fn encoding_of_skipped_components() {
    let alarm: [&[u8]; 3] = [b"BEGIN:VALARM", b"X-A:\xE9", b"END:VALARM"];
    faulty(a().after(9, alarm), CONTENT, 11);
    let busy: [&[u8]; 3] = [b"BEGIN:VFREEBUSY", b"COMMENT:\xE9", b"END:VFREEBUSY"];
    refused(a().after(3, busy), CONTENT, 5);
    // A line that is not UTF-8 closes nothing.
    let deep: [&[u8]; 5] = [
        b"BEGIN:VALARM",
        b"BEGIN:X-A",
        b"END:X-A\xFF",
        b"END:X-A",
        b"END:VALARM",
    ];
    faulty(a().set(7, "DTSTART:x").after(9, deep), CONTENT, 12);
    // Outside every object it is a line outside every object.
    refused(a().after(11, [b"\xE9"]), STRUCTURE, 12);
}

#[test]
fn blanks_are_part_of_the_value() {
    // The value is ` 20240603T120000`, whose fault comes from its date.
    clean(a().set(7, "DTSTART;TZID=America/New_York: 20240603T120000"));
    refused(a().set(11, "END:VCALENDAR "), STRUCTURE, 11);
    refused(
        a().set(2, "VERSION: 2.0"),
        Unsupported(Reason::IcalVersion),
        2,
    );
    let blank = rows(&a().set(5, "UID: "));
    assert_eq!(blank, [event(Some(" "), 4, None)]);
}

// ---- parameters ----

#[test]
fn accepted_parameters() {
    for line in [
        "DTSTART;X-A=\"1;2:3\",4;TZID=\"America/New_York\";X-A=:20240603T120000",
        "DTSTART;value=date-time;TZID=America/New_York:20240603T120000",
        "DTSTART;VALUE=\"DATE-TIME\";TZID=America/New_York:20240603T120000",
        // A repeat, several values and an empty one, where nothing reads them.
        "DTSTART;RANGE=;RANGE=\"\",:20240603T160000Z",
        // The first colon outside quotes ends the parameters.
        "DTSTART;TZID=GMT-05:00:20240603T120000",
        "DTSTART;TZID=a^^b:20240603T120000",
        "DTSTART;TZID=a^b^:20240603T120000",
        // Only `^` begins an escape.
        "DTSTART;TZID=an'n^^:20240603T120000",
    ] {
        clean(a().set(7, line));
    }
    clean(a().set(9, "RRULE;X-A=1;TZID=UTC:FREQ=DAILY;COUNT=5"));
    clean(a().set(9, "RRULE;value=recur;TZID=:FREQ=DAILY;COUNT=5"));
    clean(a().after(9, ["RDATE;VALUE=PERIOD:20240610T160000Z/PT2H"]));
    clean(a().after(9, ["STATUS;VALUE=TEXT;LANGUAGE=en:CONFIRMED"]));
    clean(a().set(8, "DURATION;VALUE=DURATION:PT1H"));
    let uid = rows(&a().set(5, "UID;X-A=\":\";VALUE=text:b:c;d"));
    assert_eq!(uid, [event(Some("b:c;d"), 4, None)]);
}

#[test]
fn faults_of_parameters() {
    let start = |parameters: &str, reason: Reason| {
        let line = format!("DTSTART{parameters}:20240603T120000");
        faulty(a().set(7, line), Invalid(reason), 7);
    };
    start(";X-A;TZID=America/New_York", Reason::Parameter);
    start(";", Reason::Parameter);
    start(";=1", Reason::Parameter);
    start(";X_A=1", Reason::Parameter);
    start(";TZID =UTC", Reason::Parameter);
    start(";TZID=America/New_York,UTC", Reason::Parameter);
    start(";TZID=,", Reason::Parameter);
    start(";TZID=\"America/New_York", Reason::ParameterQuotes);
    start(";TZID=\"America\"/New_York", Reason::ParameterQuotes);
    start(";TZID=America\"", Reason::ParameterQuotes);
    start(";X-A=1,\"2\"3", Reason::ParameterQuotes);
    start(";TZID=UTC;TZID=UTC", Reason::DuplicateParameter);
    start(";VALUE=DATE-TIME;value=DATE", Reason::DuplicateParameter);
    start(";TZID=UTC;TZID=", Reason::DuplicateParameter);
    start(";TZID=", Reason::EmptyParameter);
    start(";TZID=\"\"", Reason::EmptyParameter);
    start(";VALUE=", Reason::EmptyParameter);
    start(";TZID=New^'York", Reason::Tzid);
    start(";TZID=\"New^nYork\"", Reason::Tzid);
    // The first fault from the left, and one parameter is cut before its
    // meaning is looked at.
    start(";TZID=;X-A", Reason::EmptyParameter);
    start(";TZID=,\"", Reason::ParameterQuotes);
}

#[test]
fn faults_of_value_types() {
    let types = Unsupported(Reason::ValueType);
    let start = "DTSTART;VALUE=TIME;TZID=America/New_York:120000";
    faulty(a().set(7, start), types.clone(), 7);
    faulty(a().set(7, "DTSTART;VALUE=DATE^n:2024"), types.clone(), 7);
    let rule = "RRULE;VALUE=TEXT:FREQ=DAILY;COUNT=5";
    faulty(a().set(9, rule), types.clone(), 9);
    for line in [
        "EXDATE;VALUE=PERIOD:20240604T160000Z/PT2H",
        "RDATE;VALUE=TIME:120000",
        "DTEND;VALUE=PERIOD:20240604T160000Z/PT2H",
        "DURATION;VALUE=DATE:PT1H",
        "STATUS;VALUE=DATE:CONFIRMED",
    ] {
        faulty(a().after(9, [line]), types.clone(), 10);
    }
    nameless(a().set(5, "UID;VALUE=URI:a"), types.clone(), 5);
    refused(a().set(2, "VERSION;VALUE=FLOAT:2.0"), types, 2);
}

#[test]
fn a_property_without_a_value() {
    nameless(a().set(5, "UID;X-A=1"), CONTENT, 5);
    nameless(a().set(5, "UID;X-A=\"1\""), CONTENT, 5);
    // The parameter is checked before the missing colon.
    let empty = Invalid(Reason::EmptyParameter);
    faulty(a().set(7, "DTSTART;TZID="), empty, 7);
}

#[test]
fn skipped_properties_are_not_examined() {
    clean(a().after(9, ["SUMMARY;X-A=\"x:Lunch", "DRESSCODE:CASUAL"]));
    clean(a().after(9, ["SUMMARY;;", "SEQUENCE;=:one", "EXRULE;\":x"]));
    clean(b().after(15, ["RRULE;=", "RDATE;VALUE=TIME;X-A:1", "EXDATE;\""]));
    clean_at(a().after(3, ["X-WR-TIMEZONE;=:Asia/Tokyo"]), 5);
}

// ---- components ----

#[test]
fn nothing_to_read() {
    for empty in ["", "\n", "\r\n\r\n", "\u{FEFF}", "\u{FEFF}\n"] {
        assert_eq!(read(empty.as_bytes()), Err((STRUCTURE, 1)), "{empty:?}");
    }
}

#[test]
fn faults_of_the_nesting() {
    refused(a().cut([1]), STRUCTURE, 1);
    refused(a().after(11, ["X-A:1"]), STRUCTURE, 12);
    refused(a().after(11, ["END:VCALENDAR"]), STRUCTURE, 12);
    refused(a().after(11, ["BEGIN:VEVENT"]), STRUCTURE, 12);
    refused(a().set(1, "BEGIN;X-A=1:VCALENDAR"), STRUCTURE, 1);
    refused(a().set(4, "BEGIN;X-A=1:VEVENT"), STRUCTURE, 4);
    refused(a().set(4, "BEGIN:VEVENT "), STRUCTURE, 4);
    refused(a().set(4, "BEGIN:"), STRUCTURE, 4);
    refused(a().set(4, "BEGIN:X_A"), STRUCTURE, 4);
    refused(a().set(10, "END;:VEVENT"), STRUCTURE, 10);
    refused(a().cut([10]), STRUCTURE, 10);
    refused(a().set(10, "END:VTODO"), STRUCTURE, 10);
    refused(a().after(9, ["END:VALARM"]), STRUCTURE, 10);
    // Names of more than 16 letters are compared to their end.
    let (one, two) = ("X-ABCDEFGHIJKLMNOPQ", "X-ABCDEFGHIJKLMNOPR");
    let long = |end: &str| a().after(9, [format!("BEGIN:{one}"), format!("END:{end}")]);
    clean(long(&one.to_lowercase()));
    refused(long(two), STRUCTURE, 11);
    // Left open: the innermost one.
    refused(a().cut([11]), STRUCTURE, 1);
    refused(a().cut([10, 11]), STRUCTURE, 4);
    refused(a().after(9, ["BEGIN:VALARM"]).cut([10, 11]), STRUCTURE, 10);
}

#[test]
fn components_that_open_only_in_their_place() {
    refused(a().after(3, ["BEGIN:VCALENDAR"]), STRUCTURE, 4);
    refused(a().after(9, ["BEGIN:VCALENDAR"]), STRUCTURE, 10);
    let inside = ["BEGIN:X-A", "BEGIN:VCALENDAR", "END:VCALENDAR", "END:X-A"];
    refused(a().after(3, inside), STRUCTURE, 5);
    let parameter = ["BEGIN:X-A", "BEGIN;X-B=1:VEVENT", "END:VEVENT", "END:X-A"];
    refused(a().after(3, parameter), STRUCTURE, 5);
    for name in ["VEVENT", "VTODO", "VJOURNAL", "VFREEBUSY", "vtimezone"] {
        let nested = [format!("BEGIN:{name}"), format!("END:{name}")];
        refused(a().after(9, nested.clone()), STRUCTURE, 10);
        // Deeper than that they are skipped with the rest.
        clean(
            a().after(9, ["BEGIN:X-A"])
                .after(9, nested)
                .after(9, ["END:X-A"]),
        );
    }
}

#[test]
fn skipped_components() {
    clean(a().after(9, ["BEGIN:VALARM", "Room 4", "END", "END:VALARM"]));
    let nested = [
        "BEGIN:X-A",
        "BEGIN:VEVENT",
        "BEGIN:VEVENT",
        "END:VEVENT",
        "END:VEVENT",
        "END:X-A",
    ];
    clean_at(a().after(3, nested), 10);
    clean_at(
        a().after(3, ["BEGIN:X-A", "BEGIN:VEVENT", "END:VEVENT", "END:X-A"]),
        8,
    );
    clean_at(
        a().after(3, ["BEGIN:VTIMEZONE", "TZID:x", "END:VTIMEZONE"]),
        7,
    );
    // Its lines are no properties of the calendar and need no grammar.
    let zone = ["BEGIN:VTIMEZONE", "Room 4", "VERSION:1", "END:VTIMEZONE"];
    clean_at(a().after(3, zone), 8);
    clean(a().after(10, ["BEGIN:VFREEBUSY", "UID:b", "END:VFREEBUSY"]));
    let person = [
        "BEGIN:PARTICIPANT",
        "UID:p",
        "DTSTART:x",
        "BEGIN:VLOCATION",
        "END:VLOCATION",
        "END:PARTICIPANT",
    ];
    clean(a().after(9, person));
    // Its RECURRENCE-ID is not that of the event around it.
    clean(b().after(9, ["BEGIN:X-A", "RECURRENCE-ID:x", "END:X-A"]));
}

// ---- calendar objects ----

#[test]
fn version_and_scale() {
    let version = Unsupported(Reason::IcalVersion);
    refused(a().set(2, "VERSION:1.0"), version.clone(), 2);
    refused(a().set(2, "VERSION:2.0;2.0"), version.clone(), 2);
    refused(a().set(2, "VERSION:"), version.clone(), 2);
    clean(a().set(2, "VERSION;X-A=1:2.0"));
    let parameter = Invalid(Reason::Parameter);
    refused(a().set(2, "VERSION;X-A:2.0"), parameter, 2);
    clean_at(a().cut([2]).after(10, ["VERSION:2.0"]), 3);
    clean_at(a().cut([3]), 3);
    clean_at(
        a().after(3, ["CALSCALE:gregorian", "X-WR-TIMEZONE:Asia/Tokyo"]),
        6,
    );
    let scale = Unsupported(Reason::IcalScale);
    refused(a().after(3, ["CALSCALE:JULIAN"]), scale.clone(), 4);
    refused(a().after(3, ["CALSCALE:"]), scale, 4);
    // Each object has its own, and a fault in one fails the stream.
    let second = ["BEGIN:VCALENDAR", "VERSION:1.0", "END:VCALENDAR"];
    refused(a().after(11, second), version, 13);
}

#[test]
fn an_object_without_a_version() {
    let no_version = a().cut([2]);
    clean_at(no_version.clone(), 3);
    // Nor is PRODID needed.
    clean_at(a().cut([2, 3]), 2);
    // The second object has no components and so no rows.
    let second = ["BEGIN:VCALENDAR", "END:VCALENDAR"];
    clean(a().after(11, second));
    // The rest of the object is checked as always.
    let scale = no_version.clone().after(3, ["CALSCALE:JULIAN"]);
    refused(scale, Unsupported(Reason::IcalScale), 3);
    // The object ends on line 10.
    refused(no_version.clone().after(11, ["X-A:1"]), STRUCTURE, 11);
    // END:VTODO on line 9 meets the open VEVENT.
    refused(no_version.clone().set(10, "END:VTODO"), STRUCTURE, 9);
    // The first object has 10 lines, so the VERSION is on line 12.
    let other = ["BEGIN:VCALENDAR", "VERSION:1.0", "END:VCALENDAR"];
    let version = Unsupported(Reason::IcalVersion);
    refused(no_version.after(11, other), version, 12);
}

#[test]
fn repeated_calendar_properties() {
    let repeated = Invalid(Reason::IcalRepeated);
    refused(a().after(3, ["VERSION:2.0"]), repeated.clone(), 4);
    let methods = ["METHOD:REQUEST", "METHOD:REQUEST"];
    refused(a().after(3, methods), repeated.clone(), 5);
    let scales = ["CALSCALE:GREGORIAN", "calscale:GREGORIAN"];
    refused(a().after(3, scales), repeated, 5);
    clean_at(a().after(3, ["X-A:1", "X-A:1"]), 6);
    refused(a().after(3, ["X_A:1"]), CONTENT, 4);
}

#[test]
fn method_is_given_with_each_row() {
    let methods = |file: File| -> Vec<Option<String>> {
        let octets = file.octets();
        let stream = Stream::read(&octets).unwrap();
        let methods = stream
            .events()
            .map(|event| event.method().map(String::from));
        methods.collect()
    };
    let other = ["BEGIN:VCALENDAR", "VERSION:2.0", "BEGIN:VTODO", "UID:b"];
    let ends = ["END:VTODO", "END:VCALENDAR"];
    let file = a().after(11, other).after(11, ends);
    assert_eq!(methods(file.clone()), [None, None]);
    // As written, and also after the event.
    let file = file.after(10, ["method:Cancel, or not"]);
    assert_eq!(methods(file), [Some("Cancel, or not".into()), None]);
}

#[test]
fn an_object_without_components() {
    assert_eq!(rows(&a().cut(4..=10)), []);
}

// ---- rows ----

#[test]
fn rows_by_object_type_and_uid() {
    // Two objects.
    let split = ["END:VCALENDAR", "BEGIN:VCALENDAR", "VERSION:2.0"];
    let two = [event(UID, 4, None), event(UID, 14, None)];
    assert_eq!(rows(&b().after(10, split)), two);
    // Two types.
    let todo = b()
        .set(11, "BEGIN:VTODO")
        .set(15, "DUE;TZID=America/New_York:20240604T163000")
        .set(16, "END:VTODO");
    let uid = UID.map(String::from);
    let two = [event(UID, 4, None), (Todo, uid, 11, None)];
    assert_eq!(rows(&todo), two);
    // Case counts in a UID.
    let two = [event(Some("A@example.com"), 4, None), event(UID, 11, None)];
    assert_eq!(rows(&b().set(5, "UID:A@example.com")), two);
    // A row holds its components in the order of the stream.
    let third = ["BEGIN:VEVENT", UID_LINE, "RECURRENCE-ID:x", "END:VEVENT"];
    let file = b().set(12, "UID:b").after(16, third).octets();
    let stream = Stream::read(&file).unwrap();
    let begins = stream.events().map(|event| {
        let lines = event.components().map(|component| component.line());
        lines.collect::<Vec<_>>()
    });
    assert_eq!(begins.collect::<Vec<_>>(), [vec![4, 17], vec![11]]);
}
const UID_LINE: &str = "UID:a@example.com";

#[test]
fn uids_are_compared_decoded() {
    // `\,` and `,` are the same.
    let one = |first: &str, second: &str, uid: &str| {
        let file = b().set(5, first).set(12, second);
        assert_eq!(rows(&file), [event(Some(uid), 4, None)], "{first}");
    };
    one("UID:a\\,b", "UID:a,b", "a,b");
    one("UID:a\\;b\\\\", "UID;X-A=1:a;b\\", "a;b\\");
    one("UID:a\\nb", "UID:a\\Nb", "a\nb");
    one("UID:\\a", "UID:\\\\a", "\\a");
    one("UID:a\\", "UID:a\\\\", "a\\");
    // Only a backslash begins an escape.
    one("UID:an,N;", "UID:an\\,N\\;", "an,N;");
    // `\\n` is a backslash and an n.
    let two = [event(Some("a\\n"), 4, None), event(Some("a\n"), 11, None)];
    assert_eq!(rows(&b().set(5, "UID:a\\\\n").set(12, "UID:a\\n")), two);
}

#[test]
fn uids_that_share_their_beginning() {
    // Each occurs in a second component that belongs to its row.
    let uids = [
        "ab", "abcd", "a", "abce", "abcdef", "b", "\u{E9}", "\u{E8}", "abc", "\t", "\u{4E00}",
        "\u{100}", "\u{101}", "a\u{E9}",
    ];
    let mut file = a().cut(4..=10);
    for key in ["X-A", "RECURRENCE-ID"] {
        for uid in uids {
            let uid = format!("UID:{uid}");
            let key = format!("{key}:x");
            file = file.after(3, ["BEGIN:VJOURNAL", &uid, &key, "END:VJOURNAL"]);
        }
    }
    let expected: Vec<Row> = (uids.iter().enumerate())
        .map(|(i, uid)| (Journal, Some(uid.to_string()), 4 + 4 * i, None))
        .collect();
    assert_eq!(rows(&file), expected);
}

#[test]
fn a_uid_that_is_not_known() {
    let missing = Invalid(Reason::IcalUid);
    // An event without one is a series of its own.
    for file in [
        a().cut([5]),
        a().set(5, "UID:"),
        a().set(5, "UID:").after(5, ["UID:"]),
    ] {
        assert_eq!(rows(&file), [event(None, 4, None)]);
    }
    let repeated = Invalid(Reason::IcalRepeated);
    nameless(a().after(5, ["UID:"]), repeated.clone(), 6);
    nameless(a().set(5, "UID:").after(5, ["UID:b"]), repeated, 6);
    nameless(a().after(5, ["UID:b"]), Invalid(Reason::IcalRepeated), 6);
    nameless(a().set(5, "UID").after(5, ["UID:b"]), CONTENT, 5);
    // The faults of the lines come before a UID that is missing.
    nameless(a().cut([5]).after(9, ["Room 4"]), CONTENT, 9);
    // Each is a row of its own.
    let two = |line| {
        [
            event(None, 4, None),
            event(None, 10, Some((missing.clone(), line))),
        ]
    };
    assert_eq!(rows(&b().cut([5, 12])), two(10));
    assert_eq!(rows(&b().cut([5]).set(12, "UID:")), two(11));
    // The empty value of an override is found before it is compared.
    let file = b().cut([5]).after(12, ["UID:"]);
    assert_eq!(rows(&file), two(12));
}

/// Equal lines are one, once decoded, or in any case for STATUS.
#[test]
fn lines_that_say_the_same_twice() {
    let uid = "a,b";
    let file = a()
        .set(5, "UID:a\\,b")
        .after(5, ["UID:a,b", "UID;X-A=1:a\\,b"]);
    assert_eq!(rows(&file), [event(Some(uid), 4, None)]);
    let status = ["STATUS:Confirmed", "STATUS:CONFIRMED"];
    let file = a().after(5, status);
    assert_eq!(rows(&file), [event(Some("a@example.com"), 4, None)]);
}

#[test]
fn a_second_master() {
    let master = Invalid(Reason::IcalMaster);
    let second = [
        "BEGIN:VEVENT",
        UID_LINE,
        "DTSTART:20240610T160000Z",
        "END:VEVENT",
    ];
    faulty(a().after(10, second), master.clone(), 11);
    faulty(b().after(10, second), master.clone(), 11);
    // The faults of all lines come first.
    faulty(b().after(10, second).after(15, ["Room 4"]), CONTENT, 20);
    // A faulty line still names the property.
    faulty(b().set(13, "RECURRENCE-ID"), CONTENT, 13);
    // With METHOD:ADD the two components of a message are two masters.
    let add = a().after(3, ["METHOD:ADD"]).after(10, second);
    assert_eq!(rows(&add), [event(UID, 5, Some((master, 12)))]);
}

#[test]
fn one_faulty_row_among_others() {
    let other = [
        "BEGIN:VEVENT",
        "UID:b",
        "DTSTART:20240603T160000Z",
        "END:VEVENT",
    ];
    let file = b().after(9, ["Room 4"]).after(10, other);
    let two = [
        event(UID, 4, Some((CONTENT, 10))),
        event(Some("b"), 12, None),
    ];
    assert_eq!(rows(&file), two);
}

// ---- faults of one line ----

#[test]
fn properties_that_a_component_cannot_have() {
    let property = Invalid(Reason::Property);
    let due = "DUE;TZID=America/New_York:20240603T130000";
    faulty(a().set(8, due), property.clone(), 8);
    let kind = |name: &str, file: File| {
        let begin = format!("BEGIN:{name}");
        rows(&file.set(4, begin).set(10, format!("END:{name}"))).remove(0)
    };
    let row = |kind, fault| (kind, UID.map(String::from), 4, fault);
    let fault = Some((property, 8));
    assert_eq!(kind("VTODO", a()), row(Todo, fault.clone()));
    assert_eq!(kind("VTODO", a().set(8, due)), row(Todo, None));
    assert_eq!(kind("VJOURNAL", a()), row(Journal, fault.clone()));
    assert_eq!(
        kind("VJOURNAL", a().set(8, due)),
        row(Journal, fault.clone())
    );
    let length = a().set(8, "DURATION:PT1H");
    assert_eq!(kind("VJOURNAL", length.clone()), row(Journal, fault));
    assert_eq!(kind("VTODO", length), row(Todo, None));
    assert_eq!(kind("VJOURNAL", a().cut([8])), row(Journal, None));
    // It comes before the parameters, and after a control character.
    faulty(a().set(8, "DUE;=:x"), Invalid(Reason::Property), 8);
    faulty(a().set(8, "DUE;=:\u{1}"), CONTENT, 8);
    // An override waits for its master.
    clean(b().set(15, due));
}

#[test]
fn repeated_properties() {
    let repeated = Invalid(Reason::IcalRepeated);
    let status = ["STATUS:CONFIRMED", "STATUS:CANCELLED"];
    faulty(a().after(9, status), repeated.clone(), 11);
    faulty(b().after(15, status), repeated, 17);
    // In a master the fragment has its own errors for these.
    clean(a().after(9, ["DTSTART:20240603T160000Z", "RRULE:FREQ=WEEKLY"]));
    // In an override these wait for the master.
    clean(b().after(13, ["RECURRENCE-ID:20240604T160000Z"]));
    clean(b().after(15, ["DTEND:x", "SEQUENCE:one", "SEQUENCE:two"]));
}

#[test]
fn faults_of_an_override_that_wait() {
    // Each is found after the master is compiled.
    clean(b().set(13, "RECURRENCE-ID;TZID=:20240604T120000"));
    clean(b().set(14, "DTSTART;TZID"));
    // A line that is malformed does not wait.
    faulty(b().set(14, "DTSTART"), CONTENT, 14);
    // The name decides, wherever the line is in the component.
    clean(b().set(13, "DTEND;=:x").set(15, "RECURRENCE-ID:x"));
}

// ---- lines ----

/// The number and text of each line of each component of the only event.
fn lines(file: &File) -> Vec<Option<Vec<(usize, String)>>> {
    let octets = file.octets();
    let stream = Stream::read(&octets).unwrap();
    let mut events = stream.events();
    let event = events.next().unwrap();
    assert!(events.next().is_none());
    let numbered = |lines: Lines<'_>| lines.map(|l| (l.number(), l.text().into())).collect();
    let components = event.components();
    components.map(|c| c.lines().map(numbered)).collect()
}
fn numbered<'a>(lines: impl IntoIterator<Item = (usize, &'a str)>) -> Option<Vec<(usize, String)>> {
    let owned = |(n, text): (usize, &str)| (n, text.to_string());
    Some(lines.into_iter().map(owned).collect())
}

#[test]
fn the_lines_of_a_component() {
    // From BEGIN to END, without empty lines.
    assert_eq!(
        lines(&a()),
        [numbered((4..=10).zip(A[3..10].iter().copied()))]
    );
    let numbers = [4, 5, 6, 7, 8, 9, 11];
    let spaced = numbered(numbers.into_iter().zip(A[3..10].iter().copied()));
    assert_eq!(lines(&a().after(9, [""])), [spaced]);
}

#[test]
fn the_lines_of_each_component() {
    let alarm = [
        "BEGIN:VALARM",
        "TRIGGER:x",
        "END:VALARM",
        "",
        "X-B;A=^n:\\n",
    ];
    let file = b()
        .after(5, ["SUMMARY:one", "\t two"])
        .after(9, alarm)
        .set(16, "end:v\r\n EVENT");
    let first = numbered([
        (4, A[3]),
        (5, A[4]),
        (6, "SUMMARY:one two"),
        (8, A[5]),
        (9, A[6]),
        (10, A[7]),
        (11, A[8]),
        (12, "BEGIN:VALARM"),
        (13, "TRIGGER:x"),
        (14, "END:VALARM"),
        (16, "X-B;A=^n:\\n"),
        (17, A[9]),
    ]);
    let second = numbered([
        (18, OVERRIDE[0]),
        (19, OVERRIDE[1]),
        (20, OVERRIDE[2]),
        (21, OVERRIDE[3]),
        (22, OVERRIDE[4]),
        (23, "end:vEVENT"),
    ]);
    assert_eq!(lines(&file), [first, second]);
}

#[test]
fn a_component_with_a_line_that_is_no_text_gives_none() {
    let file = a().after(9, [b"SUMMARY:Caf\xE9"]);
    assert_eq!(lines(&file), [None]);
    faulty(file, CONTENT, 10);
    // Also in a component skipped inside it.
    let alarm: [&[u8]; 3] = [b"BEGIN:VALARM", b"X-A:\xE9", b"END:VALARM"];
    let file = a().after(9, alarm);
    assert_eq!(lines(&file), [None]);
    faulty(file, CONTENT, 11);
    // Whatever the first fault is.
    assert_eq!(lines(&a().after(5, ["Room 4"]).after(9, [b"\xE9"])), [None]);
    // The other component of the row gives its own.
    let file = b().after(9, [b"X-A:\xE9"]);
    let second = numbered((12..=17).zip(OVERRIDE[..6].iter().copied()));
    assert_eq!(lines(&file), [None, second]);
    // One past the limit of properties.
    let file = comments(4_091).after(9, [b"X-A:\xE9"]);
    assert_eq!(lines(&file), [None]);
    faulty(file, InputLimit, 4_101);
}

// ---- limits ----

fn padded(len: usize) -> Vec<u8> {
    let mut file = a().octets();
    file.resize(len, b'\n');
    file
}

#[test]
fn text_at() {
    let one = Ok(vec![event(UID, 4, None)]);
    assert_eq!(read(&padded(16_777_216)), one);
}

#[test]
fn text_past() {
    assert_eq!(read(&padded(16_777_217)), Err((InputLimit, 1)));
    // Every octet counts, those of a byte order mark included.
    let mut marked = b"\xEF\xBB\xBF".to_vec();
    marked.extend(padded(16_777_214));
    assert_eq!(read(&marked), Err((InputLimit, 1)));
}

fn nested(n: usize) -> File {
    let begins = (1..=n).map(|i| format!("BEGIN:X-{i}"));
    let ends = (1..=n).rev().map(|i| format!("END:X-{i}"));
    a().after(9, begins.chain(ends))
}

#[test]
fn nesting_at() {
    clean(nested(6));
}

#[test]
fn nesting_past() {
    refused(nested(7), InputLimit, 16);
    // The place of a component is checked before its depth.
    let file = a().after(9, (0..6).map(|_| "BEGIN:X-A"));
    refused(file.after(9, ["BEGIN:VCALENDAR"]), STRUCTURE, 16);
}

fn todos(n: usize) -> File {
    let lines = |k| ["BEGIN:VTODO".into(), format!("UID:{k}"), "END:VTODO".into()];
    a().cut(4..=10).after(3, (1..=n).flat_map(lines))
}

#[test]
fn rows_at() {
    let rows = rows(&todos(65_536));
    assert_eq!(rows.len(), 65_536);
    assert_eq!(rows[65_535], (Todo, Some("65536".into()), 196_609, None));
    assert!(rows.iter().all(|row| row.3.is_none()));
}

#[test]
fn rows_past() {
    refused(todos(65_537), InputLimit, 196_612);
    // A component of a known row is no row more. One without a UID is.
    let more = |uid: &str| todos(65_536).after(3, ["BEGIN:VTODO", uid, "END:VTODO"]);
    assert_eq!(rows(&more("UID:7")).len(), 65_536);
    refused(more("X-A:7"), InputLimit, 196_612);
    // Rows of all objects count, and the fault is found at the END line.
    let other = ["BEGIN:VCALENDAR", "VERSION:2.0", "BEGIN:VTODO", "END;:"];
    refused(todos(65_536).after(11, other), STRUCTURE, 196_616);
}

fn comments(n: usize) -> File {
    a().after(9, (0..n).map(|_| "COMMENT:x"))
}

#[test]
fn properties_at() {
    clean(comments(4_091));
    // Empty lines and the lines of other components do not count.
    let more = ["", "BEGIN:VALARM", "X-A:1", "X-A:2", "END:VALARM"];
    clean(comments(4_091).after(9, more));
}

#[test]
fn properties_past() {
    faulty(comments(4_092), InputLimit, 4_101);
    // The count comes before the grammar, and malformed lines count.
    faulty(comments(4_091).after(9, ["Room 4"]), InputLimit, 4_101);
    // A UID beyond the limit is not known.
    let late = comments(4_092).cut([5]).after(9, [UID_LINE]);
    nameless(late, InputLimit, 4_101);
}

#[test]
fn calendar_properties_at() {
    let file = a().after(3, (0..4_094).map(|_| "X-A:1"));
    assert_eq!(rows(&file), [event(UID, 4_098, None)]);
}

#[test]
fn calendar_properties_past() {
    let file = a().after(3, (0..4_095).map(|_| "X-A:1"));
    refused(file, InputLimit, 4_098);
}

fn parameters(n: usize) -> File {
    let more = ";X-A=1".repeat(n);
    let line = format!("DTSTART{more};TZID=America/New_York:20240603T120000");
    a().set(7, line)
}

#[test]
fn parameters_at() {
    clean(parameters(63));
    // Not on a property that is skipped.
    clean(a().after(9, [format!("SUMMARY{}:x", ";X-A=1".repeat(100))]));
    let version = format!("VERSION{}:2.0", ";X-A=1".repeat(64));
    clean(a().set(2, version));
}

#[test]
fn parameters_past() {
    faulty(parameters(64), InputLimit, 7);
    // The 65th begins with its semicolon.
    let line = format!("DTSTART{};:x", ";X-A=1".repeat(64));
    faulty(a().set(7, line), InputLimit, 7);
    let version = format!("VERSION{}:2.0", ";X-A=1".repeat(65));
    refused(a().set(2, version), InputLimit, 2);
}

/// Lines of 25 octets each, without the zeros and with their line ends.
fn zeros(n: usize) -> File {
    let rule = format!("RRULE:FREQ=DAILY;COUNT={}5", "0".repeat(n));
    a().set(7, "DTSTART:20240603T160000Z").set(9, rule).cut([8])
}

/// 28 octets, and 18 with 9 for each date.
fn dates(n: usize) -> File {
    let dates = vec!["20240604"; n].join(",");
    a().set(7, "DTSTART;VALUE=DATE:20240603")
        .set(9, format!("EXDATE;VALUE=DATE:{dates}"))
        .cut([8])
}

#[test]
fn fragment_at() {
    clean(zeros(65_486));
    clean(dates(7_276));
    // Skipped parameters are not in the fragment.
    let start = "DTSTART;X-A=1:20240603T160000Z";
    clean(zeros(65_486).set(7, start));
}

#[test]
fn fragment_past() {
    faulty(zeros(65_487), InputLimit, 4);
    faulty(dates(7_277), InputLimit, 4);
    // `EXRULE:` and a line end take 8 octets, whatever the line holds.
    clean(zeros(65_478).after(9, ["EXRULE:FREQ=DAILY"]));
    faulty(zeros(65_479).after(9, ["EXRULE:"]), InputLimit, 4);
    // `;TZID="a^b"` takes 11, once decoded, and the time has no Z: 10 more
    // than 25. DUE is written as DTEND, which makes a line of 8.
    let zoned = "DTSTART;tzid=a^^b:20240603T160000";
    clean(zeros(65_476).set(7, zoned));
    faulty(zeros(65_477).set(7, zoned), InputLimit, 4);
    let todo = |n| {
        let file = zeros(n).after(9, ["DUE:x"]);
        rows(&file.set(4, "BEGIN:VTODO").set(10, "END:VTODO"))
    };
    assert_eq!(todo(65_478)[0].3, None);
    assert_eq!(todo(65_479)[0].3, Some((InputLimit, 4)));
    // The lines and a second master come first.
    faulty(zeros(65_487).after(9, ["Room 4"]), CONTENT, 9);
}

#[test]
fn fragments_that_are_not_used() {
    let long = format!("DURATION:PT{}1H", "0".repeat(65_536));
    let undated = |begin: &str, end: &str| a().set(4, begin).cut([7, 8]).set(9, &long).set(10, end);
    let fault = |file: File| rows(&file).remove(0).3;
    // An undated component uses no length, and an override has no fragment.
    assert_eq!(fault(undated("BEGIN:VTODO", "END:VTODO")), None);
    let event = undated("BEGIN:VEVENT", "END:VEVENT");
    assert_eq!(fault(event.clone()), Some((InputLimit, 4)));
    assert_eq!(fault(event.clone().after(10, ["METHOD:REPLY"])), None);
    assert_eq!(fault(event.after(6, ["RECURRENCE-ID:x"])), None);
    // Any of these makes it dated.
    for line in ["RRULE:x", "RDATE:x", "EXDATE:x", "EXRULE:x"] {
        let file = undated("BEGIN:VTODO", "END:VTODO").after(6, [line]);
        assert_eq!(fault(file), Some((InputLimit, 4)), "{line}");
    }
}

// ---- zones ----

#[test]
fn a_closure_resolves_zones() {
    let zones = |name: &str| match name {
        "Eastern Standard Time" => Zone::new("America/New_York", "1", -18_000, &[]),
        _ => Err(Error::MissingZone),
    };
    fn name(zones: &impl Zones, name: &str) -> Result<String, Error> {
        zones.zone(name).map(|zone| zone.name().into())
    }
    let eastern = name(&zones, "Eastern Standard Time");
    assert_eq!(eastern.as_deref(), Ok("America/New_York"));
    assert_eq!(name(&zones, "America/New_York"), Err(Error::MissingZone));
}

#[cfg(feature = "iana")]
#[test]
fn bundled_zones_by_their_exact_names() {
    use occura::recurrence::IanaZones;
    let found = IanaZones.zone("America/New_York").unwrap();
    assert_eq!(found.name(), "America/New_York");
    for name in ["america/new_york", "/America/New_York", "Nowhere/Town", ""] {
        assert_eq!(IanaZones.zone(name).err(), Some(Error::MissingZone));
    }
}
