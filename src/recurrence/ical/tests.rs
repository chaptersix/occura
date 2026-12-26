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
use super::{event::compile, read_counted, Fault, Stream};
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
        let (series, octets) = compile(&event, &zones, Some(&zone), PRE_TRANSITION);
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
    let (series, octets) = compile(&event, &zones, None, PRE_TRANSITION);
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
            let (series, octets) = compile(&event, &zones, projection, policy);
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
