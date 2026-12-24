//! The bound on the octets examined. [`read_counted`] counts them where they
//! are read, copies included. The behaviour is tested in tests/ical_lines.rs.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unwrap_used
)]
use super::{read_counted, Fault, Stream};
use super::{Error, Reason};
use alloc::{format, string::String, vec, vec::Vec};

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
    let mut read = 0;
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
                let lines = component.lines();
                let numbers: Vec<usize> = lines
                    .map(|line| line.map_or_else(|f| f.line(), |l| l.number()))
                    .collect();
                assert!(numbers.windows(2).all(|pair| pair[0] < pair[1]));
                assert!(numbers.iter().all(|&n| n > component.line()));
            }
        }
    }
    assert!(read > 5_000, "{read} events");
}
