//! The reader of calendar files against the cases derived by hand in
//! `corpus/written/cases.rs`: every file there but those in `zones`, from its octets
//! to the items of its rows.
//!
//! No model has a part here. If a case and the reader differ, docs/icalendar.md
//! decides. Report it, and change neither. See "Calendar files" in
//! docs/testing.md. [`WAITING`] lists the rows that the reader cannot give yet.
//!
//! The examples of the profile for its files A and B are read from its tables and
//! run too, so that none is left out. Those of file C need the modes for zones from
//! a VTIMEZONE. The table of limits is in `tests/ical_lines.rs` and `tests/ical.rs`.
// The derivations and the rules that a case tests are for its readers.
#[allow(dead_code)]
#[path = "corpus/written/cases.rs"]
mod cases;
#[path = "../tests/support/file.rs"]
mod file;

use cases::{Answer, Case, Expect, Gives, Kind, Part, Row, Setting, Source, ALL, READ, WHOLE};
use file::File;
use occura::recurrence::ical::{self, Event, Stream};
use occura::recurrence::{
    Error, Gap, IanaZones, Instant, Limits, Next, Overlap, Policy, Reason, Series, Zone, Zones,
    PRE_TRANSITION,
};
use std::panic::catch_unwind;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

/// The rows with RANGE=THISANDFUTURE, by the file and the line of the row. A
/// series does not take such an override yet, which package O5 adds. Each has to
/// fail with that error, so a row that works has to leave this list.
const WAITING: [(&str, usize); 2] = [("quoted-parameters", 4), ("range-this-and-future", 4)];
const WAITS: Error = Error::Unsupported(Reason::Parameter);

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

fn check_row(name: &str, event: &Event<'_>, row: &Row, setting: &Setting, counts: &mut [usize; 4]) {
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
    if WAITING.contains(&(name, row.line)) {
        let fault = found.expect_err("this row works: take it out of WAITING");
        assert_eq!((fault.error(), fault.line()), (&WAITS, 11));
        counts[3] += 1;
        return;
    }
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

/// How many rows have items, have none, have a fault and wait.
fn check(case: &Case) -> [usize; 4] {
    let mut counts = [0; 4];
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
        let gives = Gives::Fails((cases::Fault::Invalid("IcalUid"), line, ""));
        let row = Row {
            object: 1,
            kind: Kind::Event,
            uid: None,
            method: None,
            line,
            gives,
        };
        check_row(case.name, &event, &row, &case.setting, &mut counts);
    }
    for (event, row) in events.zip(rows) {
        check_row(case.name, &event, row, &case.setting, &mut counts);
    }
    counts
}

#[test]
fn every_case() {
    let all: Vec<&Case> = ALL.iter().copied().flatten().collect();
    let next = AtomicUsize::new(0);
    let total = Mutex::new((Vec::new(), [0; 4]));
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                while let Some(case) = all.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let result = catch_unwind(|| check(case));
                    let mut total = total.lock().unwrap();
                    match result {
                        Ok(counts) => (0..4).for_each(|i| total.1[i] += counts[i]),
                        Err(_) => total.0.push(case.name),
                    }
                }
            });
        }
    });
    let (mut failed, compared) = total.into_inner().unwrap();
    failed.sort_unstable();
    assert!(failed.is_empty(), "{} differ: {failed:#?}", failed.len());
    // Every file of the folder is a case, which design/ical_table.rs checks.
    assert_eq!(all.len(), CASES);
    assert_eq!(compared, ROWS);
}
const CASES: usize = 412;
/// Rows with items, without any, with a fault and those of [`WAITING`].
const ROWS: [usize; 4] = [135, 8, 131_296, WAITING.len()];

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
const ALONE: &[&str] = &["0604T1900 0604T2030"];
const POINT: &[&str] = &["0603T1600 0603T1600"];

/// What the words of an outcome without a single fault mean. The first entry that
/// begins the outcome counts.
const OUTCOMES: [(&str, &[Given]); 18] = [
    ("The June series", &[(0, Ok(JUNE))]),
    ("The moved series", &[(0, Ok(MOVED))]),
    ("No rows", &[]),
    ("Two rows. The June series, line 4, and one item on June 4 from 19:00Z to 20:30Z, line 11", &[(4, Ok(JUNE)), (11, Ok(ALONE))]),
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
    // The texts in backquotes are the odd parts. One can hold any words.
    let mut parts = input[1..].strip_prefix(": ").unwrap().split('`');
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
        assert!(t.starts_with("2024") && t.ends_with("00Z"));
        t[4..13].to_string()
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
        name => IanaZones.zone(name),
    };
    let projection = projected.then(|| IanaZones.zone("America/New_York").unwrap());
    let found: Vec<_> = stream
        .events()
        .map(|event| {
            let series = event.compile(&zones, projection.as_ref(), PRE_TRANSITION);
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
    let mut before = "";
    let limits = PROFILE.find("\n## Limits\n").unwrap();
    let queries = PROFILE.find("\n## Queries and work\n").unwrap();
    let rows = PROFILE[..limits].lines().chain(PROFILE[queries..].lines());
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
            || ["A:", "A with LF", "A without the last CRLF", "B:"]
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
        if catch_unwind(|| check_example(input, projected, outcome)).is_err() {
            failed.push(row);
        }
    }
    assert!(failed.is_empty(), "{} differ: {failed:#?}", failed.len());
    assert_eq!(run, EXAMPLES);
}
const EXAMPLES: usize = 189;
