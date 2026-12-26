//! A tree of calendar components, written as a file, read by the reader and by
//! the independent model, design/ical_reference.rs: the fault of the stream,
//! the rows and their lines, the items of each series or its fault, and the zone
//! of each definition, design/vtimezone_reference.rs.
//!
//! The model is slow and needs much memory for rules in seconds or minutes, so
//! the tree has none: see [`RULES`].
//!
//! Rows are compiled in one of the three modes for the zones of a file, and
//! each definition is also compared alone.
//!
//! `OCCURA_PRINT=1` prints the file of each input, to replay a failure.
#![no_main]

use libfuzzer_sys::fuzz_target;
use occura::recurrence::ical::{self, FileZones, Mode};
use occura::recurrence::{
    Error, Gap, Instant, Limits, Overlap, Policy, Transition, Zone, PRE_TRANSITION,
};
use std::sync::OnceLock;

#[allow(dead_code, unused_imports)]
#[path = "../../design/vtimezone_reference.rs"]
mod vtimezone_reference;

use vtimezone_reference::{self as reference, ical_reference, ical_reference as model};

#[path = "../../design/ical_waits.rs"]
mod ical_waits;

// ---------------------------------------------------------------- choices

/// The choices of the input. After its end every choice is the first.
struct Choices<'a>(std::slice::Iter<'a, u8>);

impl Choices<'_> {
    fn below(&mut self, n: usize) -> usize {
        usize::from(self.0.next().copied().unwrap_or(0)) % n
    }
    fn of<'a>(&mut self, all: &[&'a str]) -> &'a str {
        all[self.below(all.len())]
    }
    /// Nothing for seven choices in eight.
    fn rarely<'a>(&mut self, all: &[&'a str]) -> Option<&'a str> {
        (self.below(8) == 7).then(|| self.of(all))
    }
}

// ---------------------------------------------------------------- the tree

#[derive(Clone, Copy, PartialEq)]
enum Time {
    Zoned,
    Utc,
    Floating,
    Date,
    /// A name of the resolver for a zone of another name.
    Alias,
    Unknown,
}

const TIMES: [Time; 6] = [
    Time::Zoned,
    Time::Utc,
    Time::Floating,
    Time::Date,
    Time::Alias,
    Time::Unknown,
];

/// Days near the changes of the zone, and the first and last of months.
const DAYS: [&str; 8] = [
    "20240603", "20240604", "20240310", "20241103", "20240131", "20240229", "20240701", "20240309",
];
const CLOCKS: [&str; 6] = ["120000", "023000", "013000", "000000", "235959", "150000"];

/// No rule is in seconds or minutes, and one in hours has a COUNT.
const RULES: [&str; 18] = [
    "FREQ=DAILY;COUNT=5",
    "FREQ=DAILY",
    "FREQ=WEEKLY;BYDAY=MO,FR;COUNT=4",
    "FREQ=MONTHLY;BYMONTHDAY=-1;COUNT=3",
    "FREQ=MONTHLY;BYDAY=-1FR",
    "FREQ=YEARLY;COUNT=3",
    "FREQ=HOURLY;COUNT=30",
    "FREQ=DAILY;UNTIL=20240610T120000",
    "FREQ=DAILY;UNTIL=20240610T160000Z",
    "FREQ=DAILY;UNTIL=20240610",
    "FREQ=DAILY;UNTIL=20240101T000000Z",
    "FREQ=DAILY;INTERVAL=2;BYHOUR=1,2;COUNT=6",
    "freq=daily;count=2",
    "FREQ=DAILY;COUNT=0",
    "FREQ=DAILY;INTERVAL=0",
    "FREQ=NEVER",
    "COUNT=2",
    "FREQ=MONTHLY;BYSETPOS=-1;BYDAY=MO,TU;COUNT=2",
];

const DURATIONS: [&str; 9] = [
    "PT1H",
    "P1D",
    "P1DT1H",
    "P1W",
    "PT0S",
    "-PT1H",
    "PT25H",
    "P",
    "P999999999999D",
];

/// Parameters before the value, most of them with a fault or without effect.
const PARAMETERS: [&str; 10] = [
    ";X-A=1",
    ";X-A=\"a;b:c\",d",
    ";X-A",
    ";VALUE=TIME",
    ";TZID=\"\"",
    ";TZID=Test/Zone;TZID=Test/Zone",
    ";X-A=\"a",
    ";value=date-time",
    ";TZID=a^^b",
    ";X-A=a\"b",
];

/// Lines for places that the tree has none for. None of them begins with a
/// blank, which would add to the line before it, or writes a time.
const LINES: [&str; 20] = [
    "X-A:1",
    "SUMMARY:a,b;c",
    "",
    "BEGIN:VALARM",
    "END:VALARM",
    "BEGIN:X-A",
    "END:X-A",
    "BEGIN:VEVENT",
    "END:VEVENT",
    "END:VCALENDAR",
    "BEGIN VEVENT",
    "END",
    ":x",
    "X_A:1",
    "UID:a@example.com",
    "RRULE:FREQ=DAILY;COUNT=2",
    "STATUS:CANCELLED",
    "DURATION:PT1H",
    "METHOD:REQUEST",
    "TZID:Depot",
];

fn zone_of(time: Time) -> Option<&'static str> {
    match time {
        Time::Zoned => Some("Test/Zone"),
        Time::Alias => Some("Alias/Zone"),
        Time::Unknown => Some("No/Zone"),
        _ => None,
    }
}

/// A line with one date or time, or with a list of them for RDATE and EXDATE.
fn dated(input: &mut Choices, name: &str, time: Time, day: usize, clock: usize) -> String {
    let mut line = name.to_string();
    if let Some(extra) = input.rarely(&PARAMETERS).filter(|_| input.below(2) == 1) {
        // A second VALUE=DATE-TIME beside a DATE would leave no DATE to read.
        if !(time == Time::Date && extra.contains("date-time")) {
            line += extra;
        }
    }
    let list = match matches!(name, "RDATE" | "EXDATE") {
        true => input.below(4) == 3,
        false => input.below(32) == 31,
    };
    let value = |day: usize, clock: usize| match time {
        Time::Date => DAYS[day].to_string(),
        Time::Utc => format!("{}T{}Z", DAYS[day], CLOCKS[clock]),
        _ => format!("{}T{}", DAYS[day], CLOCKS[clock]),
    };
    let mut text = value(day, clock);
    if list {
        text = format!("{text},{}", value((day + 1) % DAYS.len(), clock));
    }
    match time {
        Time::Date => line += ";VALUE=DATE",
        _ => {
            if let Some(zone) = zone_of(time) {
                line += &format!(";TZID={zone}");
            }
        }
    }
    match input.below(24) {
        19 if time == Time::Date => text = text[..7].to_string(),
        20 if time == Time::Date => text += "0",
        // A day that no month has.
        21 if time == Time::Date => text = "20240631".into(),
        21 => text = "20240603T120060".into(),
        22 if time != Time::Date => text = text.to_lowercase(),
        23 if time != Time::Date => text = text[..text.len() - 1].to_string(),
        _ => {}
    }
    format!("{line}:{text}")
}

/// The properties of a master, or of an override.
fn component(input: &mut Choices, lines: &mut Vec<String>, series: Time, kind: &str, place: usize) {
    // One kind for a series, so that the components of a UID make one row.
    let kind = match input.below(16) {
        15 => input.of(&["VEVENT", "VTODO", "VJOURNAL"]),
        _ => kind,
    };
    // The first is most often a master, and the others its overrides.
    let overriding = input.below(4) >= if place == 0 { 3 } else { 1 };
    lines.push(format!("BEGIN:{kind}"));
    match input.below(16) {
        0..=6 | 12..=15 => lines.push("UID:a@example.com".into()),
        7 => lines.push("UID:b@example.com".into()),
        8 => lines.push("UID:A@example.com".into()),
        9 => lines.push("UID:a\\,b\\\\c\\nd".into()),
        10 => lines.push("UID:".into()),
        _ => {}
    }
    let own = |input: &mut Choices| match input.below(8) {
        7 => TIMES[input.below(TIMES.len())],
        6 if series != Time::Date => Time::Utc,
        _ => series,
    };
    let (mut day, mut clock) = (input.below(DAYS.len()), input.below(CLOCKS.len()));
    // Keys are few, so that two overrides can have one.
    if overriding && input.below(8) != 7 {
        (day, clock) = (input.below(2), 0);
    }
    if overriding {
        let range = match input.below(16) {
            10..=13 => ";RANGE=THISANDFUTURE",
            14 => ";RANGE=THISANDPRIOR",
            15 => ";RANGE=LATER",
            _ => "",
        };
        let time = own(input);
        let name = format!("RECURRENCE-ID{range}");
        lines.push(dated(input, &name, time, day, clock));
    }
    // A component without any time, which in a message is undated.
    let bare = !overriding && input.below(6) == 5;
    if !bare && input.below(16) != 15 {
        let time = own(input);
        let day = if overriding {
            input.below(DAYS.len())
        } else {
            day
        };
        lines.push(dated(input, "DTSTART", time, day, clock));
    }
    let end = if kind == "VTODO" { "DUE" } else { "DTEND" };
    match if bare { 0 } else { input.below(8) } {
        0 | 1 => {}
        2..=4 => {
            let time = own(input);
            let later = [1, 1, 0, 6, 7, 2, 3, 5][day];
            let clock = input.below(CLOCKS.len());
            let name = match input.below(16) {
                14 => "DTEND",
                15 => "DUE",
                _ => end,
            };
            lines.push(dated(input, name, time, later, clock));
        }
        // Half of them are lengths that every component with a time takes.
        _ => {
            let good = input.below(2) == 0;
            let lengths = if good { &DURATIONS[..2] } else { &DURATIONS };
            lines.push(format!("DURATION:{}", input.of(lengths)));
        }
    }
    // In an override, a rule is one fault for the whole component.
    let recurring = !bare && (!overriding || input.below(8) == 7);
    if recurring && input.below(4) != 0 {
        lines.push(format!("RRULE:{}", input.of(&RULES)));
    }
    for name in ["RDATE", "EXDATE"] {
        if !recurring || input.below(4) != 3 {
            continue;
        }
        let time = own(input);
        let (day, clock) = (input.below(DAYS.len()), input.below(CLOCKS.len()));
        if name == "RDATE" && time != Time::Date && input.below(4) == 3 {
            let until = input.of(&["PT2H", "20240605T000000", "20240101T000000Z", "P1D"]);
            let zone = zone_of(time).map_or(String::new(), |zone| format!(";TZID={zone}"));
            let z = if time == Time::Utc { "Z" } else { "" };
            let start = format!("{}T{}{z}", DAYS[day], CLOCKS[clock]);
            lines.push(format!("RDATE;VALUE=PERIOD{zone}:{start}/{until}"));
        } else {
            lines.push(dated(input, name, time, day, clock));
        }
    }
    if let Some(rule) = input.rarely(&["EXRULE:FREQ=DAILY", "GEO:1;2", "EXRULE:"]) {
        lines.push(rule.into());
    }
    if let Some(status) = input.rarely(&["CANCELLED", "cancelled", "CONFIRMED"]) {
        lines.push(format!("STATUS:{status}"));
    }
    let sequence = match input.below(16) {
        0..=9 => None,
        10 => Some("0"),
        11..=12 => Some("1"),
        13 => Some("+2"),
        14 => Some("-0"),
        _ => Some(input.of(&["-1", "x", "2147483648", "2147483647"])),
    };
    if let Some(n) = sequence {
        lines.push(format!("SEQUENCE:{n}"));
    }
    let stamps = [
        "20240101T000000Z",
        "20240201T000000Z",
        "20240101T000000",
        "x",
    ];
    if let Some(stamp) = input.rarely(&stamps) {
        lines.push(format!("DTSTAMP:{stamp}"));
    }
    if let Some(line) = input.rarely(&LINES).filter(|_| input.below(4) == 3) {
        // A component inside is skipped whole.
        match line.strip_prefix("BEGIN:") {
            Some(name) => lines.extend([line.into(), format!("END:{name}")]),
            None => lines.push(line.into()),
        }
    }
    lines.push(format!("END:{kind}"));
}

/// A definition. Its rules end, so that the model, which finds every label of a
/// period one after the other, stays fast. One in 64 observances has a yearly
/// rule through year 9999.
fn definition(input: &mut Choices, lines: &mut Vec<String>) {
    lines.push("BEGIN:VTIMEZONE".into());
    lines.push(format!(
        "TZID:{}",
        input.of(&["Depot", "No/Zone", "Test/Zone", "a^b"])
    ));
    for _ in 0..1 + input.below(3) {
        let kind = input.of(&["STANDARD", "DAYLIGHT"]);
        lines.push(format!("BEGIN:{kind}"));
        let starts = [
            "20240310T020000",
            "20241103T020000",
            "20200101T000000",
            "20240101T000000Z",
            "99991231T000000",
        ];
        if input.below(12) != 11 {
            lines.push(format!("DTSTART:{}", input.of(&starts)));
        }
        let offsets = ["-0500", "-0400", "+0000", "+1400", "-050030", "+2400", "1"];
        for name in ["TZOFFSETFROM", "TZOFFSETTO"] {
            // Most offsets are good, so that most definitions give a zone.
            let kind = input.below(32);
            let count = if kind < 28 { 3 } else { offsets.len() };
            let offset = offsets[input.below(count)];
            if kind != 31 {
                lines.push(format!("{name}:{offset}"));
            }
        }
        let rules = [
            "FREQ=YEARLY;BYMONTH=3;BYDAY=2SU;UNTIL=20301101T060000Z",
            "FREQ=YEARLY;BYMONTH=11;BYDAY=1SU;COUNT=9",
            "FREQ=YEARLY;COUNT=3",
            "FREQ=YEARLY;UNTIL=20261101T060000Z",
            "FREQ=MONTHLY;COUNT=5",
            "FREQ=DAILY;COUNT=10",
            "FREQ=SECONDLY",
            "FREQ=YEARLY;UNTIL=20261101T060000",
        ];
        match input.below(64) {
            0..=20 => {}
            63 => lines.push("RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=2SU".into()),
            _ => lines.push(format!("RRULE:{}", input.of(&rules))),
        }
        if input.below(4) == 3 {
            let dates = [
                "20240601T020000",
                "20250601T020000,20260601T020000",
                "20240310T020000",
                "x",
            ];
            lines.push(format!("RDATE:{}", input.of(&dates)));
        }
        lines.push(format!("END:{kind}"));
    }
    lines.push("END:VTIMEZONE".into());
}

fn file(input: &mut Choices) -> Vec<u8> {
    // How the lines are written is chosen first, so that short inputs reach it.
    let end = input.of(&["\r\n", "\r\n", "\n"]);
    let mark = input.below(8) == 7;
    let fold = [0, 0, 0, 1, 7, 20][input.below(6)];
    let blank = [b' ', b' ', b'\t'][input.below(3)];
    let lower = input.below(8) == 7;
    let broken = input.below(32);
    let mut lines = Vec::new();
    for _ in 0..1 + usize::from(input.below(8) == 7) {
        lines.push("BEGIN:VCALENDAR".to_string());
        match input.below(32) {
            29 => {}
            30 => lines.push("VERSION:1.0".into()),
            31 => lines.extend(["VERSION:2.0".into(), "VERSION:2.0".into()]),
            _ => lines.push("VERSION:2.0".into()),
        }
        match input.below(16) {
            9..=13 => lines.push("METHOD:REQUEST".into()),
            14 => lines.push("CALSCALE:gregorian".into()),
            15 => lines.push("CALSCALE:JULIAN".into()),
            _ => {}
        }
        for _ in 0..[0, 0, 1, 2][input.below(4)] {
            definition(input, &mut lines);
        }
        let series = TIMES[input.below(TIMES.len())];
        let kind = input.of(&["VEVENT", "VEVENT", "VTODO", "VJOURNAL"]);
        for place in 0..[1, 2, 3, 4, 0][input.below(5)] {
            component(input, &mut lines, series, kind, place);
        }
        lines.push("END:VCALENDAR".into());
    }
    // Damage to the text as a whole.
    for _ in 0..[0, 0, 0, 0, 0, 1, 1, 2][input.below(8)] {
        let at = input.below(lines.len() + 1);
        match input.below(4) {
            0 if at < lines.len() => drop(lines.remove(at)),
            1 if at < lines.len() => lines.insert(at, lines[at].clone()),
            2 => lines.truncate(at),
            _ => lines.insert(at, input.of(&LINES).to_string()),
        }
    }

    let mut octets = Vec::new();
    if mark {
        octets.extend(b"\xEF\xBB\xBF");
    }
    for (number, line) in lines.iter().enumerate() {
        let mut line = line.clone();
        if lower {
            let name = line.find([':', ';']).unwrap_or(line.len());
            line = line[..name].to_ascii_lowercase() + &line[name..];
        }
        for (place, octet) in line.bytes().enumerate() {
            if fold > 0 && place > 0 && place % fold == 0 {
                octets.extend(end.bytes());
                octets.push(blank);
            }
            octets.push(octet);
        }
        // One octet that is no UTF-8, or a control character.
        if broken >= 30 && number == input.below(lines.len()) {
            octets.push(if broken == 30 { 0xE9 } else { 0x0B });
        }
        octets.extend(end.bytes());
    }
    octets
}

// ---------------------------------------------------------------- the two sides

/// A fault as `Class(Reason)`, or the class alone, and its line.
type Place = (String, usize);

fn said(error: model::Error) -> Place {
    use model::Fault::{Invalid, Unsupported};
    let name = match error.fault {
        Invalid(reason) => format!("Invalid({})", reason.unwrap_or_default()),
        Unsupported(reason) => format!("Unsupported({})", reason.unwrap_or_default()),
        other => format!("{other:?}"),
    };
    (name, error.line)
}

/// The model has no reason where the profile gives the class alone.
fn same_fault(model: &Place, reader: &ical::Fault) -> bool {
    let name = format!("{:?}", reader.error());
    let class = match model.0.strip_suffix("()") {
        Some(class) => name.starts_with(&format!("{class}(")),
        None => name == model.0,
    };
    class && model.1 == reader.line()
}

const CHANGES: [(&str, i64); 2] = [("20240310T070000Z", -14_400), ("20241103T060000Z", -18_000)];

/// The two zones of the resolver, which have the same changes.
struct Clocks {
    model: model::Zone,
    projected: model::Zone,
    reader: Zone,
    projecting: Zone,
}

fn clocks() -> &'static Clocks {
    static ZONES: OnceLock<Clocks> = OnceLock::new();
    ZONES.get_or_init(|| {
        let changes: Vec<Transition> = CHANGES
            .map(|(at, offset)| Transition {
                at: at.parse().unwrap(),
                offset: offset as i32,
            })
            .into();
        let table =
            CHANGES.map(|(at, offset)| (at.parse::<Instant>().unwrap().unix_seconds(), offset));
        let model = |name: &str| model::Zone::table(name, -18_000, &table);
        let reader = |name: &str| Zone::new(name, "v", -18_000, &changes).unwrap();
        Clocks {
            model: model("Test/Zone"),
            projected: model("Projected/Zone"),
            reader: reader("Test/Zone"),
            projecting: reader("Projected/Zone"),
        }
    })
}

const WINDOW: (&str, &str) = ("20240301T000000Z", "20241201T000000Z");

/// The reader's side of the resolver.
fn resolver(name: &str) -> Result<Zone, Error> {
    match name {
        "Test/Zone" | "Alias/Zone" => Ok(clocks().reader.clone()),
        _ => Err(Error::MissingZone),
    }
}

/// Compares the series of a row. A row [waits](ical_waits) for step 2 of #241 if the reader
/// refuses a form in it that the model accepts.
#[allow(clippy::too_many_arguments)]
fn compare_series<'a>(
    octets: &[u8],
    file: &reference::File,
    row: &model::Row,
    event: &ical::Event<'a>,
    project: bool,
    variant: usize,
    mode: Mode,
    file_zones: &mut FileZones<'a>,
) {
    let zones = clocks();
    let (model_gap, model_fold, gap, overlap) = [
        (
            model::PRE_TRANSITION.gap,
            model::PRE_TRANSITION.fold,
            PRE_TRANSITION.gap,
            PRE_TRANSITION.overlap,
        ),
        (
            model::Gap::Skip,
            model::Fold::Later,
            Gap::Skip,
            Overlap::Later,
        ),
        (
            model::PRE_TRANSITION.gap,
            model::Fold::Both,
            PRE_TRANSITION.gap,
            Overlap::Both,
        ),
    ][variant];
    let resolve = |name: &str| match name {
        "Test/Zone" | "Alias/Zone" => Ok(zones.model.clone()),
        _ => Err(model::Fault::MissingZone),
    };
    let context = model::Context {
        zones: &resolve,
        projection: project.then_some(&zones.projected),
        policy: model::Policy {
            gap: model_gap,
            fold: model_fold,
        },
    };
    let policy = Policy {
        gap,
        overlap,
        ..PRE_TRANSITION
    };
    let model_mode = match mode {
        Mode::ResolverOnly => reference::Mode::ResolverOnly,
        Mode::UnknownNames => reference::Mode::UnknownNames,
        Mode::Always => reference::Mode::Always,
        _ => unreachable!("a fourth mode"),
    };
    let expected = file.compile(row, model_mode, context);
    let found = event.compile_with(file_zones, project.then_some(&zones.projecting), policy);
    let waits = |model: Option<&Place>, reader: &ical::Fault| {
        let same = model.is_some_and(|model| same_fault(model, reader));
        let place = (format!("{:?}", reader.error()), reader.line());
        !same && ical_waits::waits_in(octets, &place)
    };
    let (series, found) = match (expected, found) {
        (Ok(series), Ok(found)) => (series, found),
        (Err(model), Err(reader)) => {
            let model = said(model);
            if waits(Some(&model), &reader) {
                return;
            }
            return assert!(
                same_fault(&model, &reader),
                "row {}: {model:?}, {reader:?}",
                row.line
            );
        }
        (Ok(_), Err(reader)) if waits(None, &reader) => return,
        (model, reader) => panic!(
            "row {}: model {:?}, reader {:?}",
            row.line,
            model.map(|_| "series").map_err(said),
            reader.map(|_| "series")
        ),
    };

    let (a, b): (Instant, Instant) = (WINDOW.0.parse().unwrap(), WINDOW.1.parse().unwrap());
    let limits = Limits {
        work: 1_000_000,
        items: 4_000,
    };
    let page = found.overlapping(a..b, limits);
    let starts = found.between(a..b, limits);
    // A range moves instances both ways, by less than a year in such a tree, so
    // the model looks further than the window.
    let items = series
        .items(b.unix_seconds() + 400 * 86_400)
        .unwrap_or_else(|fault| panic!("row {}: model {fault:?}", row.line));
    let page = page.unwrap_or_else(|error| panic!("row {}: {error:?}", row.line));
    assert!(page.more().is_none());
    let expected: Vec<_> = items
        .iter()
        .filter(|item| {
            item.start < b.unix_seconds()
                && (item.end > a.unix_seconds() || item.start >= a.unix_seconds())
        })
        .map(|item| (item.key, item.start, item.end))
        .collect();
    let got: Vec<_> = page
        .items()
        .iter()
        .map(|item| {
            (
                item.key().unix_seconds(),
                item.start().unix_seconds(),
                item.end().unix_seconds(),
            )
        })
        .collect();
    assert_eq!(expected, got, "row {}: (key, start, end)", row.line);

    let mut expected: Vec<_> = items
        .iter()
        .map(|item| item.start)
        .filter(|&start| (a.unix_seconds()..b.unix_seconds()).contains(&start))
        .collect();
    expected.dedup();
    let got = starts.unwrap_or_else(|error| panic!("row {}: {error:?}", row.line));
    let got: Vec<_> = got.items.iter().map(|start| start.unix_seconds()).collect();
    assert_eq!(expected, got, "row {}: starts", row.line);
}

fn compare_zone(file: &reference::File, row: &model::Row, event: &ical::Event, name: &str) {
    let expected = file.definition(row, name).map(|zone| zone.map_err(said));
    let found = event.defined_zone(name);
    match (expected.transpose(), found) {
        (Ok(None), Ok(None)) => {}
        (Err(model), Err(reader)) => {
            assert!(same_fault(&model, &reader), "{name}: {model:?}, {reader:?}")
        }
        // The version is a hash of the table, so equal versions are equal zones.
        (Ok(Some(model)), Ok(Some(reader))) => {
            assert_eq!(model.version, reader.version(), "{name}");
            assert_eq!(name, reader.name());
        }
        (model, reader) => panic!(
            "{name}: model {:?}, reader {:?}",
            model.map(|zone| zone.map(|zone| zone.version)),
            reader.map(|zone| zone.map(|zone| zone.version().to_string()))
        ),
    }
}

fn check(octets: &[u8], project: bool, variant: usize, mode: Mode) {
    let expected = reference::File::read(octets).map_err(said);
    let found = ical::Stream::read(octets);
    let (file, stream) = match (expected, found) {
        (Ok(file), Ok(stream)) => (file, stream),
        (Err(model), Err(reader)) => {
            return assert!(same_fault(&model, &reader), "{model:?}, {reader:?}")
        }
        (model, reader) => panic!("stream: model {:?}, reader {:?}", model.err(), reader.err()),
    };
    let lines: Vec<_> = stream.events().map(|event| event.line()).collect();
    let rows: Vec<_> = file.rows.iter().map(|row| row.line).collect();
    let same_uids = file.rows.iter().map(|row| row.uid.as_deref());
    let same_uids = same_uids.eq(stream.events().map(|event| event.uid()));
    // The reader still refuses two equal UID lines, as a row without a UID.
    if (rows != lines || !same_uids) && ical_waits::repeats_its_uid(&ical_waits::components(octets))
    {
        return;
    }
    assert_eq!(rows, lines, "the lines of the rows");
    let mut defined = false;
    let mut file_zones = FileZones::new(mode, &resolver);
    for (row, event) in file.rows.iter().zip(stream.events()) {
        let kind = match row.kind {
            model::Kind::Event => ical::Kind::Event,
            model::Kind::ToDo => ical::Kind::Todo,
            model::Kind::Journal => ical::Kind::Journal,
        };
        assert_eq!(kind, event.kind(), "row {}", row.line);
        assert_eq!(row.uid.as_deref(), event.uid(), "row {}", row.line);
        assert_eq!(row.method.as_deref(), event.method(), "row {}", row.line);
        assert_eq!(row.components.len(), event.components().len());
        for (model, reader) in row.components.iter().zip(event.components()) {
            let model = model.lines.as_ref().map(|lines| {
                let lines = lines.iter().filter(|line| !line.octets.is_empty());
                let lines = lines.map(|line| (line.number, line.octets.clone()));
                lines.collect::<Vec<_>>()
            });
            let reader = reader.lines().map(|lines| {
                let lines = lines.map(|line| (line.number(), line.text().as_bytes().to_vec()));
                lines.collect::<Vec<_>>()
            });
            assert_eq!(model, reader, "row {}: its lines", row.line);
        }
        compare_series(
            octets,
            &file,
            row,
            &event,
            project,
            variant,
            mode,
            &mut file_zones,
        );
        // The definitions of an object are the same for all its rows.
        if !defined {
            defined = true;
            for name in ["Depot", "No/Zone", "Test/Zone", "a^b"] {
                compare_zone(&file, row, &event, name);
            }
        }
    }
}

fuzz_target!(|input: &[u8]| {
    let mut choices = Choices(input.iter());
    let project = choices.below(4) != 3;
    // One choice for the policy and the mode.
    let both = choices.below(12);
    let variant = [0, 0, 1, 2][both % 4];
    let mode = [Mode::ResolverOnly, Mode::UnknownNames, Mode::Always][both / 4];
    let octets = file(&mut choices);
    static PRINT: OnceLock<bool> = OnceLock::new();
    if *PRINT.get_or_init(|| std::env::var_os("OCCURA_PRINT").is_some()) {
        eprintln!(
            "project {project}, policy {variant}, mode {mode:?}\n{}",
            String::from_utf8_lossy(&octets)
        );
    }
    check(&octets, project, variant, mode);
});
