#![cfg(feature = "recurrence")]
//! Quotes in parameters, the case of names, and lists in the lines of an event and its
//! overrides. Every expected value is derived by hand from docs/rfc5545.md: "Reading DTEND
//! and DURATION", "Several values on one line" and "Building a series".
use occura::recurrence::{
    Error, Instant, Limits, Plan, Reason, Schedule, Series, Zone, PRE_TRANSITION,
};
use Error::{Invalid, Unsupported};

const JUNE: &str = "DTSTART;TZID=America/New_York:20240603T120000\n\
    DTEND;TZID=America/New_York:20240603T130000\n\
    RRULE:FREQ=DAILY;COUNT=5";
const KEY: &str = "RECURRENCE-ID;TZID=America/New_York:20240604T120000";

/// June 3 to 7 at 12:00 for an hour. New York has the offset -04:00 all the time.
fn june() -> Plan {
    let zone = Zone::new("America/New_York", "June", -4 * 3_600, &[]).unwrap();
    let schedule = Schedule::parse(JUNE).unwrap();
    schedule.compile_in(zone, PRE_TRANSITION).unwrap()
}

fn t(text: &str) -> Instant {
    text.parse().unwrap()
}

/// The June series with one override: the start and end of each occurrence.
fn with(properties: &str) -> Result<Vec<(Instant, Instant)>, Error> {
    let series = Series::builder(june()).with_override(properties).build()?;
    let window = t("20240601T000000Z")..t("20240701T000000Z");
    let page = series.overlapping(window, Limits::default())?;
    assert_eq!(page.more(), None);
    let items = page.items().iter();
    Ok(items.map(|item| (item.start(), item.end())).collect())
}

/// June 3, 5, 6 and 7 at 16:00Z for an hour, and `more`.
fn june_but_the_4th(more: &[(&str, &str)]) -> Vec<(Instant, Instant)> {
    let left = [3, 5, 6, 7].map(|day| {
        let at = |hour| t(&format!("202406{day:02}T{hour}0000Z"));
        (at(16), at(17))
    });
    let more = more.iter().map(|(start, end)| (t(start), t(end)));
    let mut all: Vec<_> = left.into_iter().chain(more).collect();
    all.sort_unstable();
    all
}

/// The parameters on each dated line of an override, and on a line of a fragment.
#[track_caller]
fn each_dated_line(parameters: &str, want: Error) {
    let line = format!(";{parameters}:20240604T120000");
    let key = format!("RECURRENCE-ID{line}");
    assert_eq!(with(&key), Err(want.clone()), "{key}");
    for name in ["DTSTART", "DTEND", "DTSTAMP"] {
        let text = format!("{KEY}\n{name}{line}");
        assert_eq!(with(&text), Err(want.clone()), "{text}");
    }
    for name in ["DTEND", "RDATE", "EXDATE"] {
        let text = format!("DTSTART;TZID=America/New_York:20240603T120000\n{name}{line}");
        assert_eq!(Schedule::parse(&text).unwrap_err(), want, "{text}");
    }
}

/// "A line is malformed, `Invalid(Reason::ContentLine)`, if it has no `:` outside quotes or
/// nothing before the first `:` or `;`".
#[test]
fn an_open_quote() {
    for parameters in [
        "TZID=\"America/New_York",
        "X-A=a\"b",
        "X-A=\"a\"\"",
        "VALUE=TIME;TZID=\"America/New_York",
    ] {
        each_dated_line(parameters, Invalid(Reason::ContentLine));
    }
}

/// "A TZID with a quote other than the two around it is `Invalid(ParameterQuotes)`. Quotes
/// in another parameter are not judged." Each parameter "has its own fault where it is
/// read", from left to right.
#[test]
fn quotes_in_other_places() {
    for tzid in [
        "\"America\"/New_York",
        "America\"/New\"_York",
        "\"\"America/New_York\"\"",
        "\"\"\"\"",
    ] {
        let quotes = Invalid(Reason::ParameterQuotes);
        each_dated_line(&format!("TZID={tzid}"), quotes.clone());
        each_dated_line(&format!("TZID={tzid};X-A=1"), quotes);
        let line = format!("X-A=1;TZID={tzid}");
        each_dated_line(&line, Unsupported(Reason::Parameter));
    }
    for quoted in ["a\"b\"", "a\"b:c;d\"", "\"a\"b"] {
        each_dated_line(&format!("X-A={quoted}"), Unsupported(Reason::Parameter));
    }
}

/// "The names of properties and the value `CANCELLED` compare without regard to case."
#[test]
fn case_in_an_override() {
    let key = "recurrence-id;TZID=America/New_York:20240604T120000";
    let text = format!("{key}\ndtstart:20240604T190000Z\nDtEnd:20240604T203000Z");
    let moved = june_but_the_4th(&[("20240604T190000Z", "20240604T203000Z")]);
    assert_eq!(with(&text), Ok(moved));
    for (line, want) in [
        ("dtstart:x", Invalid(Reason::DateTimeSyntax)),
        ("Dtstart;X-A=1:x", Unsupported(Reason::Parameter)),
        ("dtend:x", Invalid(Reason::DateTimeSyntax)),
        ("dtstamp:20240601T000000", Unsupported(Reason::ExpectedUtc)),
        ("rrule:FREQ=DAILY", Unsupported(Reason::Property)),
        (
            "status:CONFIRMED\nSTATUS:CONFIRMED",
            Invalid(Reason::Property),
        ),
    ] {
        assert_eq!(with(&format!("{KEY}\n{line}")), Err(want), "{line}");
    }
    for status in [
        "STATUS:cancelled",
        "status:CANCELLED",
        "Status;X-A=1:Cancelled",
    ] {
        let text = format!("{KEY}\n{status}");
        assert_eq!(with(&text), Ok(june_but_the_4th(&[])), "{status}");
    }
    let kept = june_but_the_4th(&[("20240604T160000Z", "20240604T170000Z")]);
    assert_eq!(with(&format!("{KEY}\nSTATUS:canceled")), Ok(kept));
}

/// "A malformed line is `Invalid(Reason::ContentLine)`, whatever its property", in line order
/// in a fragment, and in an override before its other faults.
#[test]
fn malformed_lines() {
    let malformed = Invalid(Reason::ContentLine);
    let parameter = Unsupported(Reason::Parameter);
    for line in [
        "DTSTART",
        "DTSTART;TZID=\"America/New_York:20240604T120000",
        ":x",
        ";A=1:x",
        "SUMMARY",
        "SUMMARY;X-A=\"a:b",
        "STATUS",
    ] {
        // A fragment.
        let parsed = |text: &str| Schedule::parse(text).unwrap_err();
        assert_eq!(parsed(line), malformed, "{line}");
        assert_eq!(parsed(&format!("{JUNE}\n{line}")), malformed, "{line}");
        let after = parsed(&format!("DTSTART:x\n{line}"));
        assert_eq!(after, Invalid(Reason::DateTimeSyntax), "{line}");
        // An override: before a fault of its key, and if it is cancelled or dropped.
        for text in [
            line.to_string(),
            format!("{KEY}\n{line}"),
            format!("{line}\n{KEY}\nSTATUS:CANCELLED"),
            format!("RECURRENCE-ID;X-A=1:x\n{line}"),
            format!("{KEY}\nRRULE:FREQ=DAILY\n{line}"),
        ] {
            assert_eq!(with(&text), Err(malformed.clone()), "{text}");
        }
        let two = |first: &str, second: &str| {
            let builder = Series::builder(june()).with_override(first);
            builder.with_override(second).build().unwrap_err()
        };
        let own = format!("{KEY}\n{line}");
        let kept = format!("{KEY}\nSEQUENCE:1");
        assert_eq!(two(&own, &kept), malformed, "{line}");
        // After the faults of an earlier override in the same step.
        let key = "RECURRENCE-ID;X-A=1:x";
        assert_eq!(two(key, &own), parameter, "{line}");
        assert_eq!(two(&own, key), malformed, "{line}");
    }
}

/// "A quoted value of VALUE names no value type and is `Unsupported(Reason::ValueType)`."
#[test]
fn a_quoted_value_of_value() {
    for line in [
        "DTSTART;VALUE=\"DATE\":20240604",
        "DTSTART:20240603T160000Z\nDTEND;VALUE=\"DATE-TIME\":20240604T160000Z",
        "DTSTART:20240603T160000Z\nRDATE;VALUE=\"PERIOD\":20240604T160000Z/PT1H",
    ] {
        let error = Schedule::parse(line).unwrap_err();
        assert_eq!(error, Unsupported(Reason::ValueType), "{line}");
    }
    let error = Schedule::parse("DTSTART;VALUE=\"\":20240604").unwrap_err();
    assert_eq!(error, Invalid(Reason::EmptyParameter));
}

/// "The values of a list in DTSTART or DTEND are read from left to right, each finished
/// before the next: its form, its basis, and then whether it is a repetition."
#[test]
fn a_list_in_the_start_or_end() {
    let (utc, date) = ("DTSTART:20240603T160000Z", "DTSTART;VALUE=DATE:20240603");
    for (lines, want) in [
        (
            vec!["DTSTART;VALUE=DATE:20240604,20240605"],
            Invalid(Reason::DuplicateStart),
        ),
        (
            vec!["DTSTART:20240603T160000Z,20240604T160000Z"],
            Invalid(Reason::DuplicateStart),
        ),
        (
            vec![date, "DTEND;VALUE=DATE:20240604,20240605"],
            Invalid(Reason::DuplicateEnd),
        ),
        (
            vec![utc, "DTEND:20240603T170000Z,20240603T180000Z"],
            Invalid(Reason::DuplicateEnd),
        ),
        // The form of each value, then its basis, then the next one.
        (
            vec!["DTSTART:20240604T160000Z,20240604T120000,x"],
            Unsupported(Reason::MixedTimeBases),
        ),
        (
            vec!["DTSTART;VALUE=DATE:20240604,x"],
            Invalid(Reason::DateSyntax),
        ),
        (
            vec![utc, "DTEND:20240604T160000Z,20240605T160060Z"],
            Unsupported(Reason::LeapSecond),
        ),
        // The repetition is "the last one read", on whichever line it stands.
        (
            vec!["DTSTART:20240604T160000Z,20240605T160000Z,20240605T160000"],
            Invalid(Reason::DuplicateStart),
        ),
        (
            vec![utc, "DTEND:20240604T160000Z,20240605T160000Z,x"],
            Invalid(Reason::DuplicateEnd),
        ),
        (
            vec![
                utc,
                "DTEND:20240604T170000Z",
                "DTEND:20240604T160000Z,20240605T160000",
            ],
            Invalid(Reason::DuplicateEnd),
        ),
        (
            vec![
                utc,
                "DTEND:20240604T170000Z",
                "DTEND:20240604T160000,20240605T160000Z",
            ],
            Unsupported(Reason::MixedTimeBases),
        ),
    ] {
        let text = lines.join("\n");
        assert_eq!(Schedule::parse(&text).unwrap_err(), want, "{text}");
        #[cfg(all(feature = "iana", feature = "ical"))]
        assert_eq!(in_a_file(&text), (want, 4), "{text}");
    }
    // In an override a list is a fault of the form.
    let text = format!("{KEY}\nDTSTART:20240604T190000Z,20240604T200000Z");
    assert_eq!(with(&text), Err(Invalid(Reason::DateTimeSyntax)));
}

/// The fault of the only event of a file with these lines, and its line. The event begins on
/// line 4.
#[cfg(all(feature = "iana", feature = "ical"))]
fn in_a_file(lines: &str) -> (Error, usize) {
    use occura::recurrence::{ical::Stream, IanaZones};
    let text = format!(
        "BEGIN:VCALENDAR\nVERSION:2.0\nPRODID:-//Example//EN\nBEGIN:VEVENT\n\
         UID:a@example.com\nDTSTAMP:20240601T000000Z\n{lines}\nEND:VEVENT\nEND:VCALENDAR\n"
    );
    let text = text.replace('\n', "\r\n");
    let stream = Stream::read(text.as_bytes()).unwrap();
    let event = stream.events().next().unwrap();
    let fault = event.compile(&IanaZones, None, PRE_TRANSITION).unwrap_err();
    (fault.error().clone(), fault.line())
}
