//! The bound on the octets examined. [`read_counted`] counts them where they
//! are read, copies included. The behaviour is tested in tests/ical_lines.rs.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unwrap_used
)]
use super::super::{Gap, Overlap, Policy, PRE_TRANSITION};
use super::{event::compile, read_counted, Fault, FileZones, Mode, Stream};
use super::{Error, Reason, Zone};
use alloc::{borrow::ToOwned, format, string::String, vec, vec::Vec};

const LIMIT: usize = 16_777_216;

/// Reads the input and checks the bound of the profile: four octets for each.
#[track_caller]
fn bounded(input: &[u8]) -> Result<Stream<'_>, Fault> {
    let (stream, examined) = read_counted(input);
    let most = 4 * input.len();
    assert!(examined <= most, "{examined} octets of {}", input.len());
    stream
}

/// A calendar with one event that holds these lines.
fn event(lines: &[u8]) -> Vec<u8> {
    let head = b"BEGIN:VCALENDAR\nVERSION:2.0\nBEGIN:VEVENT\n";
    [head, lines, b"\nEND:VEVENT\nEND:VCALENDAR\n"].concat()
}

/// One line that fills the text to its limit: `head`, `fill` repeated, `tail`.
fn long(head: &str, fill: &str, tail: &str) -> Vec<u8> {
    let room = LIMIT - event(b"").len() - head.len() - tail.len();
    let line = [head, &fill.repeat(room / fill.len()), tail].concat();
    event(line.as_bytes())
}

/// The error of the only event.
#[track_caller]
fn fault(input: &[u8]) -> Option<Error> {
    let stream = bounded(input).unwrap();
    assert_eq!(stream.events().len(), 1);
    let fault = stream.events().next().unwrap().fault().cloned();
    fault.map(|fault| fault.error().clone())
}

/// The bound would also hold for a count that is too low.
#[test]
fn counts_by_hand() {
    // Each line is: its octets with the line end, the first octet of the next
    // line (is it a blank?), the text as UTF-8, the name with the octet after
    // it, and what is read behind that.
    let begin = 16 + 1 + 15 + 6 + 9;
    let version = 12 + 1 + 11 + 8 + 3;
    // END compares its value with the name that is open. No line follows.
    let end = 14 + 13 + 4 + 2 * 9;
    // Three octets are compared with the byte order mark.
    let empty = b"BEGIN:VCALENDAR\nVERSION:2.0\nEND:VCALENDAR\n";
    assert_eq!(read_counted(empty).1, 3 + begin + version + end);

    let file = b"BEGIN:VCALENDAR\nVERSION:2.0\nMETHOD:ab\n\
        BEGIN:VEVENT\nUID:ab\nDTSTART;TZID=a^^b:x\nRRULE;VALUE=\"RECUR\":x\nEND:VEVENT\n\
        BEGIN:VEVENT\nUID:ab\nRECURRENCE-ID:x\nRDATE;TZID=ab:x\nEND:VEVENT\nEND:VCALENDAR\n";
    // The value of METHOD is copied.
    let method = 10 + 1 + 9 + 7 + 2;
    let (open, close) = (13 + 1 + 12 + 6 + 6, 11 + 1 + 10 + 4 + 2 * 6);
    let uid = 7 + 1 + 6 + 4 + 2;
    // `TZID=a^^b:` is read, and the four octets of the value again.
    let start = 20 + 1 + 19 + 8 + 10 + 4;
    // `VALUE="RECUR":` is read, and its value again to compare it.
    let rule = 22 + 1 + 21 + 6 + 14 + 5;
    // Without an escape the value is read once.
    let zone = 16 + 1 + 15 + 6 + 8;
    // A new UID adds one octet. Of a known one the first octet selects the edge,
    // and the other is compared with the edge's.
    let first = open + uid + start + rule + close + 1;
    let second = open + uid + 1 + (16 + 1 + 15 + 14) + zone + close;
    let all = 3 + begin + version + method + first + second + end;
    assert_eq!(read_counted(file).1, all);
}

#[test]
fn a_line_of_sixteen_mebibytes() {
    let uid = Some(Error::Invalid(Reason::IcalUid));
    let content = Some(Error::Invalid(Reason::ContentLine));
    assert_eq!(fault(&long("UID:a\nX-A:", "x", "")), None);
    assert_eq!(fault(&long("X-A:", "\u{E9}", "")), uid);
    assert_eq!(fault(&long("", "X", "")), content);
    assert_eq!(fault(&long("UID:", "x", "")), None);
    assert_eq!(fault(&long("UID:", "\\n", "")), None);
    assert_eq!(fault(&long("UID;X-A=\"", ",", "\":x")), None);
    assert_eq!(fault(&long("UID;X-A=", ",", ":x")), None);
    assert_eq!(fault(&long("UID;", "X", "=1:x")), None);
    assert_eq!(
        fault(&long("DTSTART;TZID=", "^n", ":x")),
        Some(Error::Invalid(Reason::Tzid))
    );
    assert_eq!(
        fault(&long("UID:a\nDTSTART;TZID=", "^^", ":x")),
        Some(Error::InputLimit)
    );
}

#[test]
fn a_folded_line_of_sixteen_mebibytes() {
    // One octet in each physical line, and long physical lines.
    assert_eq!(fault(&long("UID:", "\n x", "")), None);
    assert_eq!(fault(&long("UID:", "\r\n\tx", "")), None);
    let line = format!("\n {}", "x".repeat(998));
    assert_eq!(fault(&long("UID:", &line, "")), None);
}

#[test]
fn many_short_lines() {
    let uid = Some(Error::Invalid(Reason::IcalUid));
    let content = Some(Error::Invalid(Reason::ContentLine));
    assert_eq!(fault(&long("", "\n", "")), uid);
    assert_eq!(fault(&long("", "A\n", "")), content);
    assert_eq!(fault(&long("", "A:\n", "")), Some(Error::InputLimit));
    assert_eq!(fault(&long("BEGIN:A\n", "A:\n", "END:A")), uid);
}

#[test]
fn long_names_of_components() {
    let half = "x".repeat(LIMIT / 2 - 100);
    let uid = Some(Error::Invalid(Reason::IcalUid));
    let nested = format!("BEGIN:{half}\nEND:{half}");
    assert_eq!(fault(&event(nested.as_bytes())), uid);
}

#[test]
fn a_hundred_thousand_open_components() {
    for name in ["VCALENDAR", "X-A", "VALARM"] {
        let line = format!("BEGIN:{name}\n");
        let input = ["BEGIN:VCALENDAR\n", &line.repeat(100_000)].concat();
        let fault = bounded(input.as_bytes()).unwrap_err();
        // A second calendar cannot open. The ninth component is too deep.
        let expected = match name {
            "VCALENDAR" => (Error::Invalid(Reason::IcalStructure), 2),
            _ => (Error::InputLimit, 9),
        };
        assert_eq!((fault.error().clone(), fault.line()), expected);
    }
}

/// `components` between the first two lines of a calendar and its last.
fn calendar(components: &str) -> String {
    let head = "BEGIN:VCALENDAR\nVERSION:2.0\n";
    [head, components, "END:VCALENDAR\n"].concat()
}

#[test]
fn one_past_each_limit() {
    let size = vec![b'\n'; LIMIT + 1];
    assert_eq!(bounded(&size).unwrap_err().error(), &Error::InputLimit);
    assert_eq!(read_counted(&size).1, 0);

    let rows: String = (0..65_537)
        .map(|k| format!("BEGIN:VTODO\nUID:{k}\nEND:VTODO\n"))
        .collect();
    let rows = calendar(&rows);
    let fault_of_rows = bounded(rows.as_bytes()).unwrap_err();
    assert_eq!(fault_of_rows.error(), &Error::InputLimit);

    let limit = Some(Error::InputLimit);
    let properties = format!("UID:a{}", "\nA:".repeat(4_096));
    assert_eq!(fault(&event(properties.as_bytes())), limit);
    let parameters = format!("UID:a\nDTSTART{}:x", ";A=".repeat(65));
    assert_eq!(fault(&event(parameters.as_bytes())), limit);
    // `RRULE:` and a line end take 7 octets.
    let fragment = format!("UID:a\nRRULE:{}", "x".repeat(65_530));
    assert_eq!(fault(&event(fragment.as_bytes())), limit);
}

#[test]
fn many_parameters() {
    // Each parameter is as short as it can be, and 64 fill every line.
    let line = format!("RDATE{}:\n", ";A=".repeat(64));
    let quoted = format!("RDATE{}:\n", ";A=\"\"".repeat(64));
    let types = "RDATE;VALUE=DATE-TIME:\n";
    let zones = "RDATE;TZID=^^^^^^^^:\n";
    for line in [&line, &quoted, types, zones] {
        let lines = ["UID:a\n", &line.repeat(4_000)].concat();
        // 4,000 lines of `RDATE;TZID="^^^^":` exceed one fragment.
        let _ = fault(&event(lines.as_bytes()));
    }
}

#[test]
fn uids_with_a_long_common_beginning() {
    // The shared octets are compared with a copy for every component.
    let shared = "x".repeat(1_000);
    let one = |k: usize| format!("BEGIN:VEVENT\nUID:{shared}{k}\nEND:VEVENT\n");
    let events: String = (0..16_000).map(|k| one(k % 8_000)).collect();
    let events = calendar(&events);
    let stream = bounded(events.as_bytes()).unwrap();
    assert_eq!(stream.events().len(), 8_000);
    // Each beginning of one text, so that every edge is split.
    let all: String = (1..5_000)
        .rev()
        .map(|n| format!("BEGIN:VEVENT\nUID:{}\nEND:VEVENT\n", "x".repeat(n)))
        .collect();
    let all = calendar(&all);
    assert_eq!(bounded(all.as_bytes()).unwrap().events().len(), 4_999);
}

#[test]
fn a_uid_that_branches_at_every_octet() {
    let one = |uid: &str| format!("BEGIN:VEVENT\nUID:{uid}\nEND:VEVENT\n");
    let long = "x".repeat(1_000);
    let mut events: String = (0..1_000)
        .map(|n| one(&[&long[..n], "y"].concat()))
        .collect();
    events += &one(&long).repeat(8_000);
    let events = calendar(&events);
    assert_eq!(bounded(events.as_bytes()).unwrap().events().len(), 1_001);
}

#[test]
fn altered_files_are_bounded_and_read_twice_alike() {
    // Files of fragments that mean something to the reader, in random order.
    const PARTS: [&str; 34] = [
        "BEGIN:VCALENDAR\n",
        "END:VCALENDAR\r\n",
        "VERSION:2.0\n",
        "METHOD:x\n",
        "BEGIN:VEVENT\n",
        "END:VEVENT\n",
        "BEGIN:VTODO\r\n",
        "END:VTODO\n",
        "BEGIN:A\n",
        "END:A\n",
        "UID:",
        "RECURRENCE-ID:",
        "DTSTART",
        "DUE",
        "RRULE",
        "STATUS",
        "BEGIN",
        "END",
        ";TZID=",
        ";VALUE=",
        "DATE",
        "\"",
        "^n",
        "\\",
        ",",
        ";",
        ":",
        "\n",
        "\r",
        "\n ",
        " ",
        "a",
        "ab",
        "\u{E9}",
    ];
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    let mut draw = |n: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % n as u64) as usize
    };
    let (mut read, mut unread) = (0, 0);
    for _ in 0..60_000 {
        let mut text = String::from("BEGIN:VCALENDAR\nVERSION:2.0\nBEGIN:VEVENT\n");
        for _ in 0..draw(24) {
            text += PARTS[draw(PARTS.len())];
        }
        if draw(4) > 0 {
            text += "\nEND:VEVENT\nEND:VCALENDAR\n";
        }
        let mut octets = text.into_bytes();
        if draw(4) == 0 {
            let at = draw(octets.len());
            octets[at] = draw(256) as u8;
        }
        let Ok(stream) = bounded(&octets) else {
            continue;
        };
        for event in stream.events() {
            read += 1;
            let fault = event.fault();
            assert!(fault.is_some() || event.uid().is_some());
            for component in event.components() {
                let Some(lines) = component.lines() else {
                    assert!(fault.is_some());
                    unread += 1;
                    continue;
                };
                let lines: Vec<_> = lines.collect();
                assert!(lines
                    .windows(2)
                    .all(|pair| pair[0].number() < pair[1].number()));
                assert_eq!(lines[0].number(), component.line());
                let last = lines.last().unwrap().text();
                assert!(last.to_ascii_uppercase().starts_with("END:V"));
            }
        }
    }
    assert!(read > 5_000, "{read} events");
    assert!(unread > 50, "{unread} components are not UTF-8");
}

// ---- compiling ----

/// Compiles every row in zones of these names and checks the bound: the octets
/// examined and those handed to another constructor, together at most twelve for
/// each of the input. How many rows have a series.
#[track_caller]
fn compiled(input: &str, zone: &str) -> usize {
    let stream = Stream::read(input.as_bytes()).unwrap();
    let zone = Zone::new(zone, "1", 0, &[]).unwrap();
    let zones = |_: &str| Ok(zone.clone());
    let (mut all, mut good) = (0, 0);
    for event in stream.events() {
        let (series, octets) = compile(
            &event,
            &mut FileZones::new(Mode::ResolverOnly, &zones),
            Some(&zone),
            PRE_TRANSITION,
        );
        good += usize::from(series.is_ok());
        all += octets;
    }
    let most = 12 * input.len();
    assert!(all <= most, "{all} octets for {}", input.len());
    good
}
fn component(lines: &str) -> String {
    ["BEGIN:VEVENT\nUID:a\n", lines, "\nEND:VEVENT\n"].concat()
}

#[test]
fn compiling_counts_by_hand() {
    let input = calendar(&component("DTSTART:20240603T160000Z"));
    let stream = Stream::read(input.as_bytes()).unwrap();
    let event = stream.events().next().unwrap();
    let zones = |_: &str| Err(Error::MissingZone);
    let (series, octets) = compile(
        &event,
        &mut FileZones::new(Mode::ResolverOnly, &zones),
        None,
        PRE_TRANSITION,
    );
    assert!(series.is_ok());
    // As in `counts_by_hand`, but no value of BEGIN or END is read. No line
    // follows the END.
    let begin = 13 + 1 + 12 + 6;
    let uid = 6 + 1 + 5 + 4;
    // The value is read again, and the fragment is as long as the line.
    let start = 25 + 1 + 24 + 8 + 16 + 25;
    let end = 11 + 10 + 4;
    assert_eq!(octets, begin + uid + start + end);
}

#[test]
fn compiling_many_overrides() {
    let start = component("DTSTART;TZID=Z:20240603T120000\nRRULE:FREQ=DAILY");
    for (key, zone) in [
        ("RECURRENCE-ID:20240604T120000Z", "Z"),
        ("RECURRENCE-ID;TZID=Z:20240604T120000", "Z"),
        ("RECURRENCE-ID;TZID=Z:20240604T120000", "America/New_York"),
        ("RECURRENCE-ID;TZID=Z:20240604T120000\nDTSTART;TZID=Z:20240604T130000\nDTEND;TZID=Z:20240604T140000", "America/New_York"),
        ("RECURRENCE-ID;TZID=Z:20240604T120000\nSTATUS:CANCELLED", "America/New_York"),
    ] {
        let one = component(key);
        assert_eq!(compiled(&calendar(&[&start, &*one.repeat(20_000)].concat()), zone), 1);
        assert_eq!(compiled(&calendar(&one.repeat(20_000)), zone), 1);
        // Each with a key of its own, so that none is dropped.
        let many: String = (0..5_000)
            .map(|k| one.replace("20240604T12", &format!("{:04}0604T12", 2_000 + k)))
            .collect();
        assert_eq!(compiled(&calendar(&many), zone), 1);
    }
}

#[test]
fn compiling_many_rows() {
    let row = |k: usize| {
        format!("BEGIN:VEVENT\nUID:{k}\nDTSTART;TZID=Z{k}:20240603T120000\nEND:VEVENT\n")
    };
    let rows: String = (0..20_000).map(row).collect();
    assert_eq!(compiled(&calendar(&rows), "America/New_York"), 20_000);
}

#[test]
fn compiling_repeated_and_long_lines() {
    let good = "RECURRENCE-ID:20240604T120000Z\n";
    let fill = |line: &str| line.repeat(4_000).trim_end().to_owned();
    let long = "0".repeat(1_000_000);
    for lines in [
        [good, &fill("DTSTART:20240604T120000Z\n")].concat(),
        [good, &fill("DTSTAMP;TZID=a:x\n")].concat(),
        [good, &fill("X-A:1\n")].concat(),
        [good, "SEQUENCE:", &long].concat(),
        [good, "DURATION:PT", &long, "1S"].concat(),
        [good, "DTSTART:", &long].concat(),
        [good, "DTSTART;VALUE=DATE:", &long].concat(),
        [good, "STATUS:", &long].concat(),
        [
            good,
            "DTSTART;TZID=\"",
            &"^^".repeat(500_000),
            "\":20240604T120000",
        ]
        .concat(),
        fill(good),
    ] {
        compiled(&calendar(&component(&lines)), "Z");
    }
    // A fragment at its limit, with one value and with many lines.
    let dates = ["20240604T120000"; 4_000].join(",");
    let dates = component(&["DTSTART;TZID=Z:20240603T120000\nEXDATE;TZID=Z:", &dates].concat());
    assert_eq!(compiled(&calendar(&dates), "America/New_York"), 1);
    let lines = "\nEXDATE;TZID=Z:20240604T120000".repeat(1_000);
    let lines = component(&["DTSTART;TZID=Z:20240603T120000", &lines].concat());
    assert_eq!(compiled(&calendar(&lines), "America/New_York"), 1);
}

/// Random properties of an event and of its overrides, good and bad.
#[test]
fn compiling_altered_events() {
    const NAMES: [&str; 14] = [
        "RECURRENCE-ID",
        "RECURRENCE-ID",
        "RECURRENCE-ID",
        "DTSTART",
        "DTSTART",
        "DTEND",
        "DUE",
        "DURATION",
        "STATUS",
        "SEQUENCE",
        "DTSTAMP",
        "RRULE",
        "EXDATE",
        "X-A",
    ];
    const PARAMETERS: [&str; 7] = [
        "",
        "",
        ";TZID=Z",
        ";TZID=Z",
        ";TZID=Y",
        ";VALUE=DATE",
        ";RANGE=ALL",
    ];
    const VALUES: [&str; 14] = [
        "20240310T023000",
        "20240310T073000Z",
        "20241103T013000",
        "20241103T053000Z",
        "20240310",
        "20241103",
        "00010101T000000",
        "99991231T235959",
        "P1D",
        "PT1H",
        "CANCELLED",
        "2",
        "FREQ=DAILY;COUNT=3",
        "x",
    ];
    const LINES: [&str; 12] = [
        "RECURRENCE-ID;TZID=Z:20240310T023000\n",
        "RECURRENCE-ID;TZID=Z:20240311T120000\n",
        "RECURRENCE-ID:20240310T073000Z\n",
        "RECURRENCE-ID;VALUE=DATE:20240310\n",
        "RECURRENCE-ID:20241103T013000\n",
        "DTSTART;TZID=Z:20240310T120000\n",
        "DTSTART;TZID=Z:20241103T013000\n",
        "DTSTART:20240310T073000Z\n",
        "DURATION:P1D\n",
        "DTEND;TZID=Z:20241104T120000\n",
        "STATUS:CANCELLED\n",
        "SEQUENCE:1\n",
    ];
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    let mut draw = |n: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % n as u64) as usize
    };
    // New York in 2024.
    let changes = [(1_710_054_000, -14_400), (1_730_613_600, -18_000)];
    let changes = changes.map(|(at, offset)| super::super::Transition {
        at: super::Instant::from_unix(at).unwrap(),
        offset,
    });
    let zone = Zone::new("Z", "1", -18_000, &changes).unwrap();
    let zones = |name: &str| match name {
        "Z" => Ok(zone.clone()),
        _ => Err(Error::MissingZone),
    };
    let strict = Policy {
        gap: Gap::Error,
        overlap: Overlap::Error,
        ..PRE_TRANSITION
    };
    let (mut good, mut faults) = (0, alloc::collections::BTreeSet::new());
    for _ in 0..100_000 {
        let mut text = String::from("BEGIN:VCALENDAR\nVERSION:2.0\n");
        for _ in 0..=draw(3) {
            text += "BEGIN:VEVENT\nUID:a\n";
            for _ in 0..=draw(4) {
                if draw(4) > 0 {
                    text += LINES[draw(LINES.len())];
                    continue;
                }
                text += NAMES[draw(NAMES.len())];
                text += PARAMETERS[draw(PARAMETERS.len())];
                text += &format!(":{}\n", VALUES[draw(VALUES.len())]);
            }
            text += "END:VEVENT\n";
        }
        text += "END:VCALENDAR\n";
        let stream = Stream::read(text.as_bytes()).unwrap();
        for event in stream.events() {
            let policy = [PRE_TRANSITION, strict][draw(2)];
            let projection = [None, Some(&zone)][draw(2)];
            let (series, octets) = compile(
                &event,
                &mut FileZones::new(Mode::ResolverOnly, &zones),
                projection,
                policy,
            );
            assert!(octets <= 12 * text.len(), "{octets} octets for {text}");
            let Err(fault) = series else {
                assert!(event.fault().is_none());
                good += 1;
                continue;
            };
            let mut lines = text.lines().skip(fault.line() - 1);
            let line = lines.next().unwrap();
            // The line of a property is one that the fault can be about.
            assert!(
                !line.starts_with("END") && !line.starts_with("X-A"),
                "{text}"
            );
            faults.insert(format!("{:?}", fault.error()));
        }
    }
    assert!(good > 5_000, "{good} events");
    assert!(faults.len() > 20, "{faults:?}");
}

/// Compiles every row in the mode, with one [`FileZones`] for them all. How many
/// rows have a series, the octets examined and handed on, together at most twelve
/// for each of the input, and the days of the periods that were expanded.
#[track_caller]
fn compiled_with(input: &str, mode: Mode) -> (usize, usize, i64) {
    let stream = Stream::read(input.as_bytes()).unwrap();
    let nothing = |_: &str| Err(Error::MissingZone);
    let mut zones = FileZones::new(mode, &nothing);
    let (mut all, mut good) = (0, 0);
    for event in stream.events() {
        let (series, octets) = compile(&event, &mut zones, None, PRE_TRANSITION);
        good += usize::from(series.is_ok());
        all += octets;
    }
    let most = 12 * input.len();
    assert!(all <= most, "{all} octets for {}", input.len());
    (good, all, zones.work.days)
}
/// A definition with one onset, and this line in its observance if it isn't empty.
fn definition(name: &str, line: &str) -> String {
    let line = format!("DTSTART:19700101T000000\n{line}");
    let line = line.trim_end();
    format!(
        "BEGIN:VTIMEZONE\nTZID:{name}\nBEGIN:STANDARD\n{line}\n\
         TZOFFSETFROM:+0000\nTZOFFSETTO:+0000\nEND:STANDARD\nEND:VTIMEZONE\n"
    )
}
fn asks(name: &str) -> String {
    component(&format!("DTSTART;TZID={name}:20240603T160000"))
}
/// 731 days, from January 1, 1970 to January 1, 1972.
const TWO_YEARS: &str = "RRULE:FREQ=DAILY;UNTIL=19720101T000000Z";

/// In both modes that use definitions.
#[track_caller]
fn compiled_twice(input: &str) -> (usize, usize, i64) {
    let found = compiled_with(input, Mode::UnknownNames);
    assert_eq!(found, compiled_with(input, Mode::Always));
    found
}

#[test]
fn a_definition_counts_by_hand() {
    let input = calendar(&(definition("D", "") + &asks("D")));
    let stream = Stream::read(input.as_bytes()).unwrap();
    let nothing = |_: &str| Err(Error::MissingZone);
    let mut zones = FileZones::new(Mode::Always, &nothing);
    let event = stream.events().next().unwrap();
    assert!(compile(&event, &mut zones, None, PRE_TRANSITION).0.is_ok());
    // Each line as in `compiling_counts_by_hand`, and the name of an observance.
    let head = (16 + 1 + 15 + 6) + (7 + 1 + 6 + 5) + (15 + 1 + 14 + 6 + 8);
    let inside = (24 + 1 + 23 + 8) + (19 + 1 + 18 + 13) + (17 + 1 + 16 + 11);
    let lines = head + inside + (13 + 1 + 12 + 4) + (14 + 13 + 4);
    // The name is decoded, and looked up before it is kept.
    let name = lines + 1 + 1;
    // The first octet of a branch of the tree is not compared, but looked up.
    let asked = 1;
    let read = lines + 15 + 5 + 5;
    assert_eq!(zones.work.octets, name + asked + read);
}

#[test]
fn a_definition_is_built_once() {
    let events = |n: usize, line: &str| {
        // Rows of their own, so each has another UID.
        let rows = (0..n).map(|i| asks("Depot").replace("UID:a", &format!("UID:{i:04}")));
        calendar(&(definition("Depot", line) + &rows.collect::<String>()))
    };
    let of = |n, line: &str| compiled_twice(&events(n, line));
    let (one, two, many) = (of(1, TWO_YEARS), of(2, TWO_YEARS), of(1000, TWO_YEARS));
    assert_eq!((one.0, two.0, many.0), (1, 2, 1000));
    assert_eq!((one.2, two.2, many.2), (731, 731, 731));
    // Each further event costs its own octets and nothing of the definition. The
    // first line of an event is examined for a blank by the event before it.
    let next = two.1 - one.1;
    assert_eq!(many.1, one.1 + 999 * next);
    assert!(next <= 12 * asks("Depot").len());
    // One with a fault is read once too, and its rule isn't expanded. Another
    // length of the definition changes nothing for a further event.
    let forever = "RRULE:FREQ=SECONDLY";
    for line in ["RRULE:FREQ=X", forever, "TZOFFSETTO:+0100"] {
        let long = format!("COMMENT:{}\n{line}", "x".repeat(500));
        let next = [line, &long].map(|line| {
            let (one, two, many) = (of(1, line), of(2, line), of(1000, line));
            assert_eq!((one.0, two.0, many.0), (0, 0, 0));
            assert_eq!((one.2, two.2, many.2), (0, 0, 0));
            assert_eq!(many.1, one.1 + 999 * (two.1 - one.1));
            two.1 - one.1
        });
        assert_eq!(next[0], next[1]);
    }
}

/// A definition that no event asks for is not read, and not even its name in the
/// default mode.
#[test]
fn definitions_that_are_not_needed() {
    let events = component("DTSTART:20240603T160000Z");
    let alone = compiled_twice(&calendar(&events));
    let with = compiled_twice(&calendar(&(definition("Depot", TWO_YEARS) + &events)));
    assert_eq!(with, alone);
    let alone = compiled_with(&calendar(&asks("Depot")), Mode::ResolverOnly);
    let with = calendar(&(definition("Depot", TWO_YEARS) + &asks("Depot")));
    assert_eq!(compiled_with(&with, Mode::ResolverOnly), alone);
}

/// Many objects, each with many definitions and an event for each. Reading the
/// names again for each event would be quadratic.
#[test]
fn many_definitions_in_many_objects() {
    // Names with a long common beginning, which a sorted map would compare again
    // and again, in an order that is not sorted.
    let head = "x".repeat(200);
    let object = |n: usize| {
        let names = (0..n).map(|i| format!("{head}{:04}", i * 7 % n));
        let zones: String = names
            .clone()
            .map(|name| definition(&name, TWO_YEARS))
            .collect();
        let events = names
            .enumerate()
            .map(|(i, name)| asks(&name).replace("UID:a", &format!("UID:{i}")));
        calendar(&(zones + &events.collect::<String>()))
    };
    let found = compiled_twice(&object(2003));
    assert_eq!((found.0, found.2), (2003, 2003 * 731));
    // The objects repeat three definitions, and each is built once.
    let found = compiled_twice(&object(3).repeat(500));
    assert_eq!((found.0, found.2), (1500, 3 * 731));
}

/// Many definitions of one name. All are read, and one zone is built.
#[test]
fn many_definitions_of_one_name() {
    let zones = definition("Depot", TWO_YEARS).repeat(5000);
    let found = compiled_twice(&calendar(&(zones.clone() + &asks("Depot"))));
    assert_eq!((found.0, found.2), (1, 731));
    // The last one differs, and so none is built.
    let zones = zones + &definition("Depot", "");
    let found = compiled_twice(&calendar(&(zones + &asks("Depot"))));
    assert_eq!((found.0, found.2), (0, 0));
}

/// The parts of a definition that are read more than once.
#[test]
fn definitions_of_long_and_repeated_lines() {
    let rule = format!("RRULE:FREQ=DAILY;COUNT={}2", "0".repeat(60_000));
    let days = format!("RDATE:{}", ["19700101T000000"; 60_000].join(","));
    let parameters = format!("COMMENT{}:x", ";a=\"b\"".repeat(60));
    for line in [
        rule,
        days,
        parameters.clone(),
        vec![parameters; 4000].join("\n"),
    ] {
        let input = calendar(&(definition("Depot", &line) + &asks("Depot")));
        compiled_twice(&input);
    }
    let observance = "END:STANDARD\nBEGIN:STANDARD\nTZOFFSETTO:+0000\nTZOFFSETFROM:+0000\n\
                      DTSTART:19700101T000000\n";
    let many = observance.repeat(1023);
    let input =
        definition("Depot", TWO_YEARS).replace("END:STANDARD\n", &(many + "END:STANDARD\n"));
    let found = compiled_twice(&calendar(&(input + &asks("Depot"))));
    assert_eq!(found.0, 1);
    // A name of 1 MiB.
    let name = "\\;".repeat(500_000);
    let input = calendar(&(definition(&name, TWO_YEARS) + &asks("Depot")));
    assert_eq!(compiled_twice(&input).0, 0);
}

/// The limit on the days holds for one definition. Those of a file add up, one
/// definition for each call at most.
#[test]
fn days_of_several_definitions_add_up() {
    let line = "RRULE:FREQ=DAILY;UNTIL=21000101T000000Z";
    let input: String = (0..3)
        .map(|i| {
            definition(&format!("Z{i}"), line)
                + &asks(&format!("Z{i}")).replace("UID:a", &format!("UID:{i}"))
        })
        .collect();
    let found = compiled_twice(&calendar(&input));
    // 130 years with 32 leap days, and the last day itself.
    assert_eq!((found.0, found.2), (3, 3 * (130 * 365 + 32 + 1)));
}

// The work of all definitions of a file.

/// The fault of each row, if any, with this allowance, and what is left of it.
fn bounded_rows(input: &str, units: u64) -> (Vec<Option<(Error, usize)>>, i64) {
    let stream = Stream::read(input.as_bytes()).unwrap();
    let nothing = |_: &str| Err(Error::MissingZone);
    let mut zones = FileZones::with_allowance(Mode::Always, &nothing, units);
    let rows = stream.events().map(|event| {
        let series = event.compile_with(&mut zones, None, PRE_TRANSITION);
        let fault = series.err();
        fault.map(|fault| (fault.error().clone(), fault.line()))
    });
    (rows.collect(), zones.work.left)
}
/// The units that a file takes if they suffice.
fn units(input: &str) -> u64 {
    let (_, left) = bounded_rows(input, 1 << 40);
    (1 << 40) - u64::try_from(left).unwrap()
}

#[test]
fn units_by_hand() {
    let of = |line: &str| units(&calendar(&(definition("D", line) + &asks("D"))));
    // The octets of `a_definition_counts_by_hand` that are read when it is asked
    // for: those of the lines and 25 of the values. 40 for the definition and 40 for
    // its observance.
    let head = (16 + 1 + 15 + 6) + (7 + 1 + 6 + 5) + (15 + 1 + 14 + 6 + 8);
    let inside = (24 + 1 + 23 + 8) + (19 + 1 + 18 + 13) + (17 + 1 + 16 + 11);
    let read = head + inside + (13 + 1 + 12 + 4) + (14 + 13 + 4) + 15 + 5 + 5;
    assert_eq!(of(""), read / 4 + 80);
    // Each of 731 days is a period of 6 and a reading of 5. The rule's line has 39
    // octets, 40 with its end: that, the next octet, the text, `RRULE:` and the
    // value of 33.
    let rule = 40 + 1 + 39 + 6 + 33;
    assert_eq!(TWO_YEARS.len(), 39);
    assert_eq!(of(TWO_YEARS), (read + rule) / 4 + 80 + 731 * 11);
    // The two events of an object share the work, and so do two objects.
    let other = asks("D").replace("UID:a", "UID:b");
    let object = calendar(&(definition("D", TWO_YEARS) + &asks("D") + &other));
    assert_eq!(units(&object), of(TWO_YEARS));
    assert_eq!(units(&object.repeat(2)), of(TWO_YEARS));
    // A change of offset takes 14 more: `+0100` has as many octets as `+0000`.
    let input = calendar(&(definition("D", "") + &asks("D")));
    let input = input.replace("TZOFFSETTO:+0000", "TZOFFSETTO:+0100");
    assert_eq!(units(&input), of("") + 14);
}

/// Three definitions, of which the second takes what is left. The third would
/// have fitted. Lines 3 to 10, 11 to 19 and 20 to 27, or one more for each
/// with a rule.
#[test]
fn a_definition_past_the_allowance() {
    let zones = [("A", ""), ("B", TWO_YEARS), ("C", "")];
    let zones: String = zones.iter().map(|(n, line)| definition(n, line)).collect();
    let events = asks("A") + &asks("B") + &asks("C") + &asks("B") + &asks("A");
    let events: String = events
        .split_inclusive("END:VEVENT\n")
        .chain([component("DTSTART:20240603T160000Z").as_str()])
        .enumerate()
        .map(|(i, event)| event.replace("UID:a", &format!("UID:{i}")))
        .collect();
    let input = calendar(&(zones + &events));
    let all = units(&input);
    assert_eq!(bounded_rows(&input, all), (vec![None; 6], 0));
    let line = |name: &str| {
        let at = input.find(&format!("TZID:{name}\n")).unwrap();
        input[..at].lines().count()
    };
    let limit = |name: &str| Some((Error::InputLimit, line(name)));
    // One less, and only the last one doesn't fit.
    let (rows, _) = bounded_rows(&input, all - 1);
    assert_eq!(rows, [None, None, limit("C"), None, None, None]);
    // Too little for the second.
    let one = units(&calendar(&(definition("A", "") + &asks("A"))));
    let (rows, _) = bounded_rows(&input, one + 1000);
    let spent = [None, limit("B"), limit("C"), limit("B"), None, None];
    assert_eq!(rows, spent);
    let (rows, _) = bounded_rows(&input, 0);
    let none = [
        limit("A"),
        limit("B"),
        limit("C"),
        limit("B"),
        limit("A"),
        None,
    ];
    assert_eq!(rows, none);
}

/// Another object with the same octets has the zone, also when nothing is left. A
/// definition with other octets has not, even if it is equal as read.
#[test]
fn a_repeated_definition_after_the_allowance() {
    let object = |line: &str| calendar(&(definition("D", line) + &asks("D")));
    let input = object("") + &object(TWO_YEARS) + &object("") + &object("X-A:1");
    let (rows, _) = bounded_rows(&input, units(&object("")) + 500);
    let open: Vec<_> = rows.iter().map(Option::is_none).collect();
    assert_eq!(open, [true, false, true, false]);
}

/// An attempt stops when nothing is left. The next one is not read.
#[test]
fn an_attempt_past_the_allowance_stops() {
    let object = |i: usize, line: &str| {
        calendar(&(definition(&format!("D{i}"), line) + &asks(&format!("D{i}"))))
    };
    // A million days without a reading, and 65,536 of them with one.
    let none = "RRULE:FREQ=DAILY;BYMONTH=2;BYMONTHDAY=30;UNTIL=47000101T000000Z";
    let many = "RRULE:FREQ=DAILY;UNTIL=21490606T000000Z";
    for line in [none, many] {
        assert!(units(&object(0, line)) > 500_000);
        let input: String = (0..50).map(|i| object(i, line)).collect();
        let (rows, left) = bounded_rows(&input, 10_000);
        assert!(rows
            .iter()
            .flatten()
            .all(|fault| fault.0 == Error::InputLimit));
        assert_eq!(rows.iter().flatten().count(), 50);
        // The period or the reading that was one too many.
        assert!((-20..0).contains(&left), "{left}");
    }
}

/// A fault in the lines comes before the allowance, unless nothing is left.
#[test]
fn a_fault_and_the_allowance() {
    let input = calendar(&(definition("D", "RRULE:FREQ=X") + &asks("D")));
    let (rows, _) = bounded_rows(&input, 1);
    assert_eq!(rows, [Some((Error::Invalid(Reason::Frequency), 7))]);
    let (rows, _) = bounded_rows(&input, 0);
    assert_eq!(rows, [Some((Error::InputLimit, 3))]);
}
