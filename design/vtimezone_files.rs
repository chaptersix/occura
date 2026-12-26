//! Generated calendar files with definitions and events, through the model and the evaluator
//! in the three modes.
//!
//! [`batch`] draws one to three files from their parts, so that proptest can shrink them.
//! Every object has definitions as Outlook, Google, Apple and libical write them, and events
//! that ask for these names, for names of the resolver or for none. The names come from a
//! small pool, so several objects define one name with different offsets. All the files of a
//! batch are evaluated with one `FileZones`. The text is invented.
//!
//! The comparison is [`sides::differences`]. A difference is reported with the shrunk files
//! and decided by the profile. Do not change the generator to avoid it.
//!
//! [`stand_in`] does what the profile asks of a `FileZones` with the zones of
//! `Event::defined_zone`, and can be given a fault. `planted_faults_are_found` shows that
//! the comparison catches each.
use super::kit;
use super::sides::cases::{Answer as Resolved, Fault, Gap, Overlap, Setting, IANA};
use super::sides::vtimezone_cases::Mode::{self, *};
use super::sides::{self, compiled, evaluator, instant, model, Answer, Given, Zone};
use chrono::{Datelike, NaiveDate, NaiveDateTime, TimeDelta};
use occura::recurrence::ical::{Event, Stream};
use occura::recurrence::{self as engine, Error, IanaZones, Zones};
use proptest::prelude::*;
use proptest::sample::{select, Index};
use proptest::test_runner::{Config, RngSeed};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::sync::Mutex;

const SEED: u64 = 0x0172_2026_1226;
/// The batches of a full run, of the default one, and those that show the planted faults.
const CASES: u32 = 1_000;
const SAMPLED: u32 = 25;
const PLANTED: u32 = 25;
const MODES: [Mode; 3] = [ResolverOnly, UnknownNames, Always];

// ---------------------------------------------------------------- what is drawn

/// A name as the TZID of a definition and as the parameter of a date.
type Name = (&'static str, &'static str);

const NAMES: &[Name] = &[
    ("Depot", "Depot"),
    ("Depot Standard Time", "Depot Standard Time"),
    ("depot", "depot"),
    ("Depot\\, North", "\"Depot, North\""),
    ("(UTC+01:00) Depot", "\"(UTC+01:00) Depot\""),
    (
        "/example.com/Zones/Europe/Berlin",
        "/example.com/Zones/Europe/Berlin",
    ),
    (
        "/example.com/20240101_1/Depot",
        "\"/example.com/20240101_1/Depot\"",
    ),
    // The resolver knows these three.
    ("Europe/Berlin", "Europe/Berlin"),
    ("America/New_York", "America/New_York"),
    ("UTC", "UTC"),
    // It gives a zone of another name for the first, and another error for the second.
    ("Tokyo Standard Time", "Tokyo Standard Time"),
    ("Failing", "Failing"),
];
const RESOLVER: &[(&str, Resolved)] = &[
    ("Tokyo Standard Time", Resolved::Zone("Asia/Tokyo")),
    ("Failing", Resolved::Fails(Fault::OutOfRange)),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Writer {
    /// One rule each from January 1, 1601, which is no onset, or from the first onset.
    Outlook(bool),
    /// From 1970, with an X- line.
    Google,
    /// The present rules alone, or with those before 2007.
    Apple(bool),
    /// A mean time, the years up to 2006 as RDATE values, and rules.
    Libical,
}

/// When a zone changes to summer time and back: month, week and hour of a Sunday.
#[derive(Clone, Copy, Debug)]
struct Region([(u32, i32, u32); 2]);

const REGIONS: [Region; 3] = [
    Region([(3, 2, 2), (11, 1, 2)]),
    Region([(3, -1, 2), (10, -1, 3)]),
    Region([(10, 1, 2), (4, 1, 3)]),
];

/// What is wrong with a definition.
#[derive(Clone, Copy, Debug)]
enum Flaw {
    /// The first line that begins so becomes another, or goes if that is empty.
    Line(&'static str, &'static str),
    NoObservance,
    /// A second definition of the name with another offset.
    Conflict,
}

#[derive(Clone, Debug)]
struct Definition {
    writer: Writer,
    region: Option<Region>,
    /// Of standard time, in half hours.
    offset: i64,
    /// A second one that is equal.
    twice: bool,
    flaw: Option<Flaw>,
}

#[derive(Clone, Copy, Debug)]
enum Clock {
    /// A place in the names of the batch.
    Zone(Index),
    Utc,
    Floating,
    Date,
}

/// On which clock a value of a row is written.
#[derive(Clone, Copy, Debug)]
enum On {
    Own,
    /// In UTC, in winter or in summer by the definition of the row's own zone.
    Utc(bool),
    Other(Clock),
}

#[derive(Clone, Debug)]
enum End {
    /// So many hours after the start.
    At(On, i64),
    Duration(&'static str),
}

#[derive(Clone, Debug)]
struct List {
    name: &'static str,
    on: On,
    /// Days after the start.
    days: Vec<i64>,
    period: bool,
}

#[derive(Clone, Debug)]
struct Override {
    /// Days after the start of the row.
    day: i64,
    on: On,
    range: bool,
    /// Hours after the key.
    start: Option<(On, i64)>,
    end: Option<End>,
    more: Option<&'static str>,
}

#[derive(Clone, Debug)]
struct Row {
    kind: &'static str,
    clock: Clock,
    start: NaiveDateTime,
    master: Option<(Option<End>, Option<&'static str>, Vec<List>)>,
    overrides: Vec<Override>,
}

#[derive(Clone, Debug)]
struct Object {
    method: bool,
    /// The place of the name of the first definition in the names of the batch. The others
    /// have the next names, and the first one again after the last.
    first: Index,
    definitions: Vec<Definition>,
    /// Whether the definitions stand behind the events.
    behind: bool,
    rows: Vec<Row>,
}

#[derive(Clone, Debug)]
struct Batch {
    names: Vec<Name>,
    files: Vec<Vec<Object>>,
    projection: Option<&'static str>,
    gap: Gap,
    overlap: Overlap,
}

fn definition() -> impl Strategy<Value = Definition> {
    let writer = select(vec![
        Writer::Outlook(true),
        Writer::Outlook(false),
        Writer::Google,
        Writer::Apple(true),
        Writer::Apple(false),
        Writer::Libical,
    ]);
    let flaw = select(vec![
        Flaw::Line("TZOFFSETFROM", ""),
        Flaw::Line("TZOFFSETTO", "TZOFFSETTO:+01:00"),
        Flaw::Line(
            "RRULE",
            "RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=-1SU;UNTIL=20301231T235959",
        ),
        Flaw::Line("DTSTART", "DTSTART:20240101T000000Z"),
        Flaw::Line(
            "DTSTART",
            "DTSTART:20240101T000000\r\nDTSTART:20240101T000000",
        ),
        Flaw::Line("TZOFFSETTO", "Room 4"),
        // These two define nothing.
        Flaw::Line("TZID", ""),
        Flaw::Line("TZID", "TZID:Depot\r\nTZID:Depot"),
        Flaw::NoObservance,
        Flaw::Conflict,
    ]);
    (
        writer,
        prop::option::weighted(0.8, select(&REGIONS[..])),
        prop_oneof![6 => (-10..12_i64).prop_map(|n| 2 * n), 1 => select(vec![-7, 11, 19])],
        prop::bool::weighted(0.1),
        prop::option::weighted(0.2, flaw),
    )
        .prop_map(|(writer, region, offset, twice, flaw)| Definition {
            writer,
            region,
            offset,
            twice,
            flaw,
        })
}

fn clock() -> impl Strategy<Value = Clock> {
    prop_oneof![
        8 => any::<Index>().prop_map(Clock::Zone),
        1 => Just(Clock::Utc),
        1 => Just(Clock::Floating),
        1 => Just(Clock::Date),
    ]
}

/// `other` in twenty on another clock.
fn on(other: u32) -> impl Strategy<Value = On> {
    prop_oneof![
        17 - other => Just(On::Own),
        3 => any::<bool>().prop_map(On::Utc),
        other => clock().prop_map(On::Other),
    ]
}

fn end() -> impl Strategy<Value = Option<End>> {
    prop_oneof![
        2 => Just(None),
        // Whole days too, so that a DATE has an end.
        5 => (on(3), select(vec![1, 2, 24, 48])).prop_map(|(on, hours)| Some(End::At(on, hours))),
        2 => select(vec!["PT1H", "P1D", "P1DT2H"]).prop_map(|text| Some(End::Duration(text))),
    ]
}

fn row() -> impl Strategy<Value = Row> {
    // The days before the changes of the three regions, and one in June.
    let day = select(vec![
        "20240309", "20240330", "20240406", "20241005", "20241026", "20241102", "20240603",
    ]);
    let time = select(vec![
        "003000", "013000", "020000", "023000", "030000", "120000", "233000",
    ]);
    let start = (day, time).prop_map(|(day, time)| {
        NaiveDateTime::parse_from_str(&format!("{day}{time}"), "%Y%m%d%H%M%S").unwrap()
    });
    // `%` is the last day in the type of the start.
    let rule = select(vec![
        "FREQ=DAILY;COUNT=4",
        "FREQ=DAILY;UNTIL=%",
        "FREQ=DAILY;INTERVAL=2;COUNT=5",
        "FREQ=WEEKLY;COUNT=3",
        "FREQ=WEEKLY",
        "FREQ=MONTHLY",
        "FREQ=YEARLY",
    ]);
    let list = (
        select(vec!["RDATE", "EXDATE"]),
        on(1),
        prop::collection::vec(prop_oneof![3 => 0..5_i64, 1 => 5..200_i64], 1..4),
        prop::bool::weighted(0.2),
    )
        .prop_map(|(name, on, days, period)| List {
            name,
            on,
            days,
            period: period && name == "RDATE",
        });
    let master = (
        end(),
        prop::option::weighted(0.8, rule),
        prop::collection::vec(list, 0..2),
    );
    let more = select(vec![
        "STATUS:CANCELLED",
        "SEQUENCE:1",
        "DTSTAMP:20240102T000000Z",
    ]);
    let overriding = (
        0..5_i64,
        on(1),
        prop::bool::weighted(0.4),
        prop::option::weighted(0.8, (on(3), select(vec![-24, -1, 1, 2, 24, 50]))),
        end(),
        prop::option::weighted(0.3, more),
    )
        .prop_map(|(day, on, range, start, end, more)| Override {
            day,
            on,
            range,
            start,
            end,
            more,
        });
    (
        prop_oneof![8 => Just("VEVENT"), 2 => Just("VTODO"), 1 => Just("VJOURNAL")],
        clock(),
        start,
        prop::option::weighted(0.9, master),
        prop_oneof![1 => Just(vec![]), 1 => prop::collection::vec(overriding, 1..3)],
    )
        .prop_map(|(kind, clock, start, master, overrides)| Row {
            kind,
            clock,
            start,
            // Without both it would be no row.
            master: master.or_else(|| overrides.is_empty().then_some((None, None, vec![]))),
            overrides,
        })
}

fn batch() -> impl Strategy<Value = Batch> {
    let object = (
        prop::bool::weighted(0.1),
        any::<Index>(),
        prop_oneof![
            1 => Just(vec![]),
            6 => prop::collection::vec(definition(), 1..3),
        ],
        prop::bool::weighted(0.2),
        prop::collection::vec(row(), 1..4),
    )
        .prop_map(|(method, first, definitions, behind, rows)| Object {
            method,
            first,
            definitions,
            behind,
            rows,
        });
    let file = prop::collection::vec(object, 1..4);
    let gap = prop_oneof![4 => Just(Gap::Default), 1 => Just(Gap::Skip), 1 => Just(Gap::Error)];
    let overlap = prop_oneof![
        4 => Just(Overlap::Default),
        1 => Just(Overlap::Later),
        1 => Just(Overlap::Both),
    ];
    let projection = prop::option::weighted(0.9, select(vec!["America/New_York", "Europe/Berlin"]));
    (
        prop::collection::vec(select(NAMES), 1..4),
        prop::collection::vec(file, 1..4),
        projection,
        gap,
        overlap,
    )
        .prop_map(|(names, files, projection, gap, overlap)| Batch {
            names,
            files,
            projection,
            gap,
            overlap,
        })
}

// ---------------------------------------------------------------- the text

const LOCAL: &str = "%Y%m%dT%H%M%S";

fn offset(seconds: i64) -> String {
    let sign = if seconds < 0 { '-' } else { '+' };
    let n = seconds.abs();
    let text = format!("{sign}{:02}{:02}", n / 3_600, n / 60 % 60);
    match n % 60 {
        0 => text,
        n => format!("{text}{n:02}"),
    }
}

/// The nth Sunday of a month, or the last one for -1.
fn sunday(year: i32, (month, nth, hour): (u32, i32, u32)) -> NaiveDateTime {
    let first = NaiveDate::from_ymd_opt(year, month, 1).unwrap();
    let mut day =
        first + TimeDelta::days((7 - i64::from(first.weekday().num_days_from_sunday())) % 7);
    if nth > 0 {
        day += TimeDelta::weeks(i64::from(nth) - 1);
    } else {
        while (day + TimeDelta::weeks(1)).month() == month {
            day += TimeDelta::weeks(1);
        }
    }
    day.and_hms_opt(hour, 0, 0).unwrap()
}

/// An observance, with its lines in the order of the writer.
fn observance(
    writer: Writer,
    summer: bool,
    start: NaiveDateTime,
    from: i64,
    to: i64,
    more: &[String],
) -> Vec<String> {
    let start = format!("DTSTART:{}", start.format(LOCAL));
    let offsets = [
        format!("TZOFFSETFROM:{}", offset(from)),
        format!("TZOFFSETTO:{}", offset(to)),
    ];
    let name = format!("TZNAME:{}", if summer { "GMT-S" } else { "GMT" });
    let [from, to] = offsets;
    let mut lines = vec![];
    match writer {
        Writer::Outlook(_) => {
            lines.push(start);
            lines.extend_from_slice(more);
            lines.extend([from, to]);
        }
        Writer::Google => {
            lines.extend([from, to, name, start]);
            lines.extend_from_slice(more);
        }
        Writer::Apple(_) => {
            lines.push(from);
            lines.extend_from_slice(more);
            lines.extend([start, name, to]);
        }
        Writer::Libical => {
            lines.extend([name, start, from, to]);
            lines.extend_from_slice(more);
        }
    }
    let kind = if summer { "DAYLIGHT" } else { "STANDARD" };
    lines.insert(0, format!("BEGIN:{kind}"));
    lines.push(format!("END:{kind}"));
    lines
}

impl Definition {
    fn observances(&self, standard: i64) -> Vec<String> {
        let writer = self.writer;
        let year = match writer {
            Writer::Outlook(_) => 1601,
            Writer::Google => 1970,
            Writer::Apple(_) | Writer::Libical => 2007,
        };
        let mut lines = Vec::new();
        let long_ago = NaiveDate::from_ymd_opt(1883, 11, 18).unwrap();
        let long_ago = long_ago.and_hms_opt(12, 3, 58).unwrap();
        if writer == Writer::Libical {
            lines.extend(observance(
                writer,
                false,
                long_ago,
                standard + 238,
                standard,
                &[],
            ));
        }
        let Some(Region(changes)) = self.region else {
            let start = NaiveDate::from_ymd_opt(year, 1, 1)
                .unwrap()
                .and_hms_opt(0, 0, 0);
            lines.extend(observance(
                writer,
                false,
                start.unwrap(),
                standard,
                standard,
                &[],
            ));
            return lines;
        };
        // Outlook writes standard time first, the others summer time.
        let mut both = [(true, changes[0]), (false, changes[1])];
        if matches!(writer, Writer::Outlook(_)) {
            both.reverse();
        }
        for (summer, change) in both {
            let (month, nth, _) = change;
            let (from, to) = match summer {
                true => (standard, standard + 3_600),
                false => (standard + 3_600, standard),
            };
            let rule = match writer {
                Writer::Outlook(_) => format!("RRULE:FREQ=YEARLY;BYDAY={nth}SU;BYMONTH={month}"),
                _ => format!("RRULE:FREQ=YEARLY;BYMONTH={month};BYDAY={nth}SU"),
            };
            let mut start = sunday(year, change);
            if writer == Writer::Outlook(true) {
                start = start.with_month(1).unwrap().with_day(1).unwrap();
            }
            // Before 2007 the change was a week later.
            let earlier = |year: i32| sunday(year, change) + TimeDelta::weeks(1);
            match writer {
                Writer::Apple(true) => {
                    let last = sunday(2006, change) - TimeDelta::seconds(from);
                    let ended = format!("{rule};UNTIL={}Z", last.format(LOCAL));
                    let first = sunday(1987, change);
                    lines.extend(observance(writer, summer, first, from, to, &[ended]));
                }
                Writer::Libical => {
                    let dates =
                        (1991..2007).map(|year| format!("RDATE:{}", earlier(year).format(LOCAL)));
                    let dates: Vec<_> = dates.collect();
                    lines.extend(observance(writer, summer, earlier(1990), from, to, &dates));
                }
                _ => {}
            }
            lines.extend(observance(writer, summer, start, from, to, &[rule]));
        }
        lines
    }

    fn lines(&self, name: &str) -> Vec<String> {
        let one = |standard: i64| {
            let mut lines = vec!["BEGIN:VTIMEZONE".to_string(), format!("TZID:{name}")];
            match self.writer {
                Writer::Google => lines.push("X-LIC-LOCATION:Depot".into()),
                Writer::Libical => lines.push("TZURL:http://example.com/Depot".into()),
                _ => {}
            }
            if !matches!(self.flaw, Some(Flaw::NoObservance)) {
                lines.extend(self.observances(standard));
            }
            lines.push("END:VTIMEZONE".into());
            if let Some(Flaw::Line(begins, new)) = self.flaw {
                if let Some(at) = lines.iter().position(|line| line.starts_with(begins)) {
                    lines.splice(
                        at..=at,
                        new.split("\r\n")
                            .filter(|new| !new.is_empty())
                            .map(String::from),
                    );
                }
            }
            lines
        };
        let mut lines = one(self.standard());
        if self.twice {
            lines.extend(one(self.standard()));
        }
        if let Some(Flaw::Conflict) = self.flaw {
            lines.extend(one(self.standard() + 3_600));
        }
        lines
    }

    fn standard(&self) -> i64 {
        self.offset * 1_800
    }
}

impl Row {
    fn dated(&self) -> bool {
        matches!(self.clock, Clock::Date)
    }

    /// The parameters and the value of a time. `offset` is that of the row's zone in winter.
    fn value(&self, names: &[Name], on: On, time: NaiveDateTime, offset: i64) -> (String, String) {
        let clock = match (on, self.clock) {
            (On::Other(clock), _) => clock,
            (On::Utc(summer), Clock::Zone(_)) => {
                let offset = offset + if summer { 3_600 } else { 0 };
                let time = time - TimeDelta::seconds(offset);
                return (String::new(), format!("{}Z", time.format(LOCAL)));
            }
            (_, own) => own,
        };
        let local = time.format(LOCAL).to_string();
        match clock {
            Clock::Zone(name) => (format!(";TZID={}", name.get(names).1), local),
            Clock::Utc => (String::new(), local + "Z"),
            Clock::Floating => (String::new(), local),
            Clock::Date => (";VALUE=DATE".into(), local[..8].into()),
        }
    }

    fn lines(&self, names: &[Name], uid: &str, offset: i64) -> Vec<String> {
        let date = |name: &str, on: On, time: NaiveDateTime| {
            let (parameters, value) = self.value(names, on, time, offset);
            format!("{name}{parameters}:{value}")
        };
        let end = |end: &Option<End>, start: NaiveDateTime| {
            let name = match self.kind {
                "VTODO" => "DUE",
                "VJOURNAL" => return None,
                _ => "DTEND",
            };
            Some(match end.as_ref()? {
                End::At(on, hours) => {
                    // A DATE ends a day later at least.
                    let hours = if self.dated() { hours.max(&24) } else { hours };
                    date(name, *on, start + TimeDelta::hours(*hours))
                }
                End::Duration(_) if self.dated() => "DURATION:P2D".into(),
                End::Duration(text) => format!("DURATION:{text}"),
            })
        };
        let mut components = Vec::new();
        if let Some((ends, rule, lists)) = &self.master {
            let mut lines = vec![date("DTSTART", On::Own, self.start)];
            lines.extend(end(ends, self.start));
            lines.extend(rule.map(|rule| {
                let last = self.start + TimeDelta::days(4);
                let last = match self.clock {
                    Clock::Zone(_) | Clock::Utc => format!("{}Z", last.format(LOCAL)),
                    Clock::Floating => last.format(LOCAL).to_string(),
                    Clock::Date => last.format("%Y%m%d").to_string(),
                };
                format!("RRULE:{}", rule.replace('%', &last))
            }));
            for list in lists {
                let on = list.on;
                let period = list.period && !self.dated();
                let times = list
                    .days
                    .iter()
                    .map(|day| self.start + TimeDelta::days(*day));
                let values: Vec<_> = times
                    .map(|time| self.value(names, on, time, offset))
                    .collect();
                let tail = if period { "/PT2H" } else { "" };
                let texts: Vec<_> = values
                    .iter()
                    .map(|(_, value)| format!("{value}{tail}"))
                    .collect();
                let kind = if period { ";VALUE=PERIOD" } else { "" };
                lines.push(format!(
                    "{}{kind}{}:{}",
                    list.name,
                    values[0].0,
                    texts.join(",")
                ));
            }
            components.push(lines);
        }
        for o in &self.overrides {
            let key = self.start + TimeDelta::days(o.day);
            let range = if o.range { ";RANGE=THISANDFUTURE" } else { "" };
            let mut lines = vec![date(&format!("RECURRENCE-ID{range}"), o.on, key)];
            let mut start = key;
            if let Some((on, hours)) = o.start {
                start += TimeDelta::hours(hours);
                lines.push(date("DTSTART", on, start));
            }
            lines.extend(end(&o.end, start));
            lines.extend(o.more.map(String::from));
            components.push(lines);
        }
        let mut out = Vec::new();
        for lines in components {
            out.push(format!("BEGIN:{}", self.kind));
            out.push(format!("UID:{uid}@example.com"));
            out.extend(lines);
            out.push(format!("END:{}", self.kind));
        }
        out
    }
}

impl Object {
    /// The definitions with their names.
    fn named<'a>(&'a self, names: &'a [Name]) -> impl Iterator<Item = (Name, &'a Definition)> {
        let first = self.first.index(names.len());
        let place = move |place: usize| names[(first + place) % names.len()];
        let definitions = self.definitions.iter().enumerate();
        definitions.map(move |(at, definition)| (place(at), definition))
    }

    /// The first definition that a clock asks for, a faulty one included.
    fn defines<'a>(&'a self, names: &'a [Name], clock: Clock) -> Option<&'a Definition> {
        let Clock::Zone(asked) = clock else {
            return None;
        };
        let mut named = self.named(names);
        named
            .find(|(name, _)| name == asked.get(names))
            .map(|(_, definition)| definition)
    }

    fn lines(&self, names: &[Name]) -> Vec<String> {
        let mut lines = vec!["BEGIN:VCALENDAR".to_string(), "VERSION:2.0".into()];
        lines.push("PRODID:-//Example//Generated//EN".into());
        lines.extend(self.method.then(|| "METHOD:REQUEST".to_string()));
        let rows = self.rows.iter().enumerate().flat_map(|(place, row)| {
            let defined = self.defines(names, row.clock);
            row.lines(
                names,
                &place.to_string(),
                defined.map_or(0, Definition::standard),
            )
        });
        let mut parts: [Vec<String>; 2] = [
            self.named(names)
                .flat_map(|(name, d)| d.lines(name.0))
                .collect(),
            rows.collect(),
        ];
        if self.behind {
            parts.reverse();
        }
        lines.extend(parts.into_iter().flatten());
        lines.push("END:VCALENDAR".into());
        lines
    }
}

fn text(lines: &[String]) -> String {
    lines.iter().map(|line| format!("{line}\r\n")).collect()
}

impl Batch {
    fn texts(&self) -> Vec<String> {
        let object = |object: &Object| text(&object.lines(&self.names));
        self.files
            .iter()
            .map(|file| file.iter().map(object).collect())
            .collect()
    }

    fn given(&self) -> Given {
        Given {
            setting: Setting {
                names: RESOLVER,
                projection: self.projection,
                gap: self.gap,
                overlap: self.overlap,
                ..IANA
            },
            other: None,
            defined: false,
            // Every start of a master and every key is later than the first instant.
            window: (instant("20240101T000000Z"), instant("20260101T000000Z")),
        }
    }
}

// ---------------------------------------------------------------- comparing

type Tally = BTreeMap<String, usize>;

fn octets(texts: &[String]) -> Vec<&[u8]> {
    texts.iter().map(String::as_bytes).collect()
}

fn models(texts: &[String], mode: Mode, given: &Given) -> Vec<Answer<Zone>> {
    octets(texts)
        .iter()
        .map(|octets| model(octets, mode, given))
        .collect()
}

/// The differences for the files of a batch, each with the place of its file, and the number of
/// rows that differ and wait for step 2 of #241.
fn differences(
    texts: &[String],
    models: &[Answer<Zone>],
    evaluated: &[Answer<String>],
) -> (Vec<(usize, String)>, usize) {
    assert_eq!(models.len(), evaluated.len());
    let (mut out, mut waiting) = (Vec::new(), 0);
    for (file, (model, evaluated)) in models.iter().zip(evaluated).enumerate() {
        let found = sides::differences(texts[file].as_bytes(), model, evaluated);
        out.extend(found.texts.into_iter().map(|text| (file + 1, text)));
        waiting += found.waiting.len();
    }
    (out, waiting)
}

/// What the rows of a batch give, and what of the parts of a batch comes into the items of a
/// row in a zone of its file.
fn count(batch: &Batch, mode: Mode, models: &[Answer<Zone>], tally: &mut Tally) {
    let mut add = |what: String| *tally.entry(what).or_default() += 1;
    // The offset of each name that an earlier object defined.
    let mut before: BTreeMap<&str, i64> = BTreeMap::new();
    for (objects, answers) in batch.files.iter().zip(models) {
        let mut answers = answers.as_ref().expect("no fault of the stream").iter();
        for object in objects {
            for row in &object.rows {
                let answer = answers.next().expect("a row for each that was drawn");
                add(match &answer.gives {
                    Err((fault, 0)) => format!("{mode:?}: {fault} of the query"),
                    Err((fault, _)) => format!("{mode:?}: {fault}"),
                    Ok(items) if items.is_empty() => format!("{mode:?}: no item"),
                    Ok(_) if answer.zone.is_some() => {
                        format!("{mode:?}: items in a zone of the file")
                    }
                    Ok(_) => format!("{mode:?}: items without one"),
                });
                let items = answer.gives.as_ref().map_or(0, Vec::len);
                let used = object.defines(&batch.names, row.clock);
                let (Some(zone), Some(used), true) = (&answer.zone, used, items > 0) else {
                    continue;
                };
                add(format!("used: {:?}", used.writer));
                let known = [
                    "Europe/Berlin",
                    "America/New_York",
                    "UTC",
                    "Tokyo Standard Time",
                ];
                let facts = [
                    ("a name with a path", zone.name.starts_with('/')),
                    (
                        "a name of the resolver",
                        known.contains(&zone.name.as_str()),
                    ),
                    ("a name that the resolver fails", zone.name == "Failing"),
                    (
                        "a name with another offset before",
                        before
                            .get(zone.name.as_str())
                            .is_some_and(|&offset| offset != used.offset),
                    ),
                    ("a second definition", used.twice),
                    ("behind the events", object.behind),
                    ("an override", !row.overrides.is_empty()),
                    ("a range", row.overrides.iter().any(|o| o.range)),
                    ("no master", row.master.is_none()),
                ];
                for (what, _) in facts.iter().filter(|fact| fact.1) {
                    add(format!("used: {what}"));
                }
            }
            for (name, definition) in object.named(&batch.names) {
                before.insert(name.0, definition.offset);
            }
        }
    }
}

/// A saved failure would be replayed on top of the cases and counted. The failure prints the
/// shrunk files: add them to the written files or to a test here.
fn compared(config: Config) -> Tally {
    let found: Mutex<Tally> = Mutex::default();
    let config = Config {
        failure_persistence: None,
        ..config
    };
    kit::on_every_core(config, file!(), batch, |batch| {
        let (texts, given) = (batch.texts(), batch.given());
        let mut tally = Tally::new();
        for mode in MODES {
            let models = models(&texts, mode, &given);
            let evaluated = evaluator(&octets(&texts), mode, &given);
            let (differ, waiting) = differences(&texts, &models, &evaluated);
            assert!(
                differ.is_empty(),
                "{mode:?}, {:?}: {differ:#?}\n{}",
                given.setting,
                texts.join("---- the next file\n")
            );
            count(&batch, mode, &models, &mut tally);
            let what = format!("{mode:?}: waits for step 2 of #241");
            *tally.entry(what).or_default() += waiting;
        }
        let mut found = found.lock().unwrap();
        for (what, n) in tally {
            *found.entry(what).or_default() += n;
        }
    });
    found.into_inner().unwrap()
}

fn sample(cases: u32) -> Config {
    Config {
        cases,
        rng_seed: RngSeed::Fixed(SEED),
        failure_persistence: None,
        ..Config::default()
    }
}

/// The first batches of the fixed seed. `PROPTEST_CASES` and `PROPTEST_RNG_SEED` don't change
/// them: `every_generated_file` in `vtimezone_compared.rs` takes both.
#[test]
fn generated_files_sample() {
    let found = compared(sample(SAMPLED));
    for (what, _) in FOUND.iter().filter(|(what, _)| what.starts_with("used: ")) {
        assert!(found.contains_key(*what), "{what}: {found:#?}");
    }
}

/// What the batches of the fixed seed give. If a side or the generator changes, look at what
/// moved and why.
const FOUND: &[(&str, usize)] = &[
    ("Always: Invalid()", 36),
    ("Always: Invalid(ContentLine)", 63),
    ("Always: Invalid(DuplicateParameter)", 1),
    ("Always: Invalid(IcalConflict)", 677),
    ("Always: Invalid(IcalObservance)", 72),
    ("Always: Invalid(IcalOffset)", 210),
    ("Always: Invalid(IcalOnset)", 100),
    ("Always: Invalid(IcalRepeated)", 83),
    ("Always: Invalid(UntilType)", 67),
    ("Always: MissingTime", 11),
    ("Always: MissingTime of the query", 9),
    ("Always: MissingZone", 1_355),
    ("Always: OutOfRange", 242),
    ("Always: Unsupported(MixedTimeBases)", 631),
    ("Always: items in a zone of the file", 2_288),
    ("Always: items without one", 2_359),
    ("Always: no item", 70),
    ("Always: waits for step 2 of #241", 819),
    ("ResolverOnly: Invalid()", 57),
    ("ResolverOnly: Invalid(DuplicateParameter)", 1),
    ("ResolverOnly: MissingTime", 6),
    ("ResolverOnly: MissingTime of the query", 5),
    ("ResolverOnly: MissingZone", 3_653),
    ("ResolverOnly: OutOfRange", 496),
    ("ResolverOnly: Unsupported(MixedTimeBases)", 569),
    ("ResolverOnly: items without one", 3_433),
    ("ResolverOnly: no item", 54),
    ("ResolverOnly: waits for step 2 of #241", 739),
    ("UnknownNames: Invalid()", 71),
    ("UnknownNames: Invalid(ContentLine)", 42),
    ("UnknownNames: Invalid(DuplicateParameter)", 1),
    ("UnknownNames: Invalid(IcalConflict)", 403),
    ("UnknownNames: Invalid(IcalObservance)", 47),
    ("UnknownNames: Invalid(IcalOffset)", 136),
    ("UnknownNames: Invalid(IcalOnset)", 54),
    ("UnknownNames: Invalid(IcalRepeated)", 54),
    ("UnknownNames: Invalid(UntilType)", 43),
    ("UnknownNames: MissingTime", 11),
    ("UnknownNames: MissingTime of the query", 8),
    ("UnknownNames: MissingZone", 1_357),
    ("UnknownNames: OutOfRange", 502),
    ("UnknownNames: Unsupported(MixedTimeBases)", 641),
    ("UnknownNames: items in a zone of the file", 1_381),
    ("UnknownNames: items without one", 3_453),
    ("UnknownNames: no item", 70),
    ("UnknownNames: waits for step 2 of #241", 839),
    ("used: Apple(false)", 674),
    ("used: Apple(true)", 525),
    ("used: Google", 602),
    ("used: Libical", 643),
    ("used: Outlook(false)", 604),
    ("used: Outlook(true)", 616),
    ("used: a name of the resolver", 744),
    ("used: a name that the resolver fails", 159),
    ("used: a name with a path", 728),
    ("used: a name with another offset before", 2_016),
    ("used: a range", 936),
    ("used: a second definition", 304),
    ("used: an override", 1_813),
    ("used: behind the events", 651),
    ("used: no master", 164),
];

/// All [`CASES`] batches, and with the fixed seed their counts.
pub fn every_file() {
    let found = compared(kit::config(CASES, SEED));
    let ours = ["PROPTEST_CASES", "PROPTEST_RNG_SEED"].map(std::env::var_os);
    if ours == [None, None] {
        let found: Vec<(&str, usize)> = found.iter().map(|(k, n)| (k.as_str(), *n)).collect();
        assert_eq!(found, FOUND);
    }
}

/// Two files with one `FileZones`, derived by hand. Noon of June 3 in Depot is 11:00Z with
/// +01:00 in the first file and 17:00Z with -05:00 in the second. In Berlin it is 10:00Z by
/// the resolver, and 07:00Z with the +05:00 of the first file.
#[test]
fn one_name_in_two_files() {
    let file = |zones: &[(&str, &str)]| {
        let mut lines = vec!["BEGIN:VCALENDAR".to_string(), "VERSION:2.0".into()];
        for (name, offset) in zones {
            let body = format!(
                "BEGIN:VTIMEZONE|TZID:{name}|BEGIN:STANDARD|DTSTART:19700101T000000\
                 |TZOFFSETFROM:{offset}|TZOFFSETTO:{offset}|END:STANDARD|END:VTIMEZONE"
            );
            lines.extend(body.split('|').map(String::from));
        }
        for name in ["Depot", "Europe/Berlin"] {
            let body =
                format!("BEGIN:VEVENT|UID:{name}|DTSTART;TZID={name}:20240603T120000|END:VEVENT");
            lines.extend(body.split('|').map(String::from));
        }
        lines.push("END:VCALENDAR".into());
        text(&lines)
    };
    // The events of the first file begin at lines 19 and 23, those of the second at 11 and 15.
    let texts = [
        file(&[("Depot", "+0100"), ("Europe/Berlin", "+0500")]),
        file(&[("Depot", "-0500")]),
    ];
    let given = Given {
        setting: IANA,
        other: None,
        defined: false,
        window: (instant("20240101T000000Z"), instant("20250101T000000Z")),
    };
    let hour = |hour: i64| {
        let start = instant("20240603T000000Z") + hour * 3_600;
        Ok(vec![(start, start, start)])
    };
    let missing = |line: usize| Err(("MissingZone".to_string(), line));
    for (mode, expected) in [
        (
            ResolverOnly,
            [[missing(19), hour(10)], [missing(11), hour(10)]],
        ),
        (UnknownNames, [[hour(11), hour(10)], [hour(17), hour(10)]]),
        (Always, [[hour(11), hour(7)], [hour(17), hour(10)]]),
    ] {
        let evaluated = evaluator(&octets(&texts), mode, &given);
        let models = models(&texts, mode, &given);
        for ((evaluated, model), expected) in evaluated.iter().zip(&models).zip(expected) {
            let evaluated = evaluated
                .as_ref()
                .unwrap()
                .iter()
                .map(|row| row.gives.clone());
            let model = model.as_ref().unwrap().iter().map(|row| row.gives.clone());
            assert_eq!(evaluated.collect::<Vec<_>>(), expected, "{mode:?}");
            assert_eq!(model.collect::<Vec<_>>(), expected, "{mode:?}");
        }
    }
}

// ---------------------------------------------------------------- planted faults

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Plant {
    /// A definition of the name in an earlier object serves the later ones, in this file or
    /// at the same place of a later file.
    AnotherObject,
    AnotherFile,
    /// From the second object of a file on, the mode is the default one.
    ModeOfTheFirstObject,
    /// *always* asks the resolver first.
    ResolverPreferred,
    /// The first row that asks for a faulty definition has the fault. For the next ones the
    /// object defines nothing.
    FaultNotKept,
    /// The resolver is asked in the place of a faulty definition.
    FaultReplaced,
    /// *unknown names* takes any error of the resolver for an unknown name.
    AnyError,
    /// A fault of a definition names the line of the row.
    LineOfTheRow,
    /// Floating times and dates are in the first zone of the file that was used.
    Projected,
}

const PLANTS: [Plant; 9] = [
    Plant::AnotherObject,
    Plant::AnotherFile,
    Plant::ModeOfTheFirstObject,
    Plant::ResolverPreferred,
    Plant::FaultNotKept,
    Plant::FaultReplaced,
    Plant::AnyError,
    Plant::LineOfTheRow,
    Plant::Projected,
];

type Built = Result<Option<engine::Zone>, engine::ical::Fault>;

/// The place of a file, that of an object in it, and a name.
type Asked = (usize, usize, String);

/// What the profile asks of `FileZones`, from `Event::compile` and `Event::defined_zone`.
/// `all` has the answers of the latter for the files, so that the next call finds them.
fn stand_in(
    files: &[&[u8]],
    mode: Mode,
    given: &Given,
    plant: Option<Plant>,
    all: &RefCell<BTreeMap<Asked, Built>>,
) -> Vec<Answer<String>> {
    let has = |fault: Plant| plant == Some(fault);
    let projection = given.setting.projection;
    let mut projection = projection.map(|name| IanaZones.zone(name).unwrap());
    let kept: RefCell<BTreeMap<Asked, Built>> = RefCell::default();
    let mut out = Vec::new();
    for (file, octets) in files.iter().enumerate() {
        let objects = sides::objects(octets);
        let stream = Stream::read(octets).expect("no fault of the stream");
        let mut rows = Vec::new();
        for event in stream.events() {
            let object = objects
                .iter()
                .filter(|&&begin| begin < event.line())
                .count();
            let mode = match mode {
                _ if has(Plant::ModeOfTheFirstObject) && object > 1 => ResolverOnly,
                Always if has(Plant::ResolverPreferred) => UnknownNames,
                mode => mode,
            };
            let failed = Cell::new(None);
            let used = RefCell::new(None);
            let defined = |event: &Event, name: &str| -> Result<Option<engine::Zone>, Error> {
                let place = match plant {
                    Some(Plant::AnotherObject) => (file, 0, name.to_string()),
                    Some(Plant::AnotherFile) => (0, object, name.to_string()),
                    _ => (file, object, name.to_string()),
                };
                let own = || {
                    let mut all = all.borrow_mut();
                    let built = all.entry((file, object, name.to_string()));
                    built.or_insert_with(|| event.defined_zone(name)).clone()
                };
                let mut kept = kept.borrow_mut();
                let built = match kept.get(&place) {
                    // Another object is asked if this one defined nothing.
                    Some(Ok(None)) if has(Plant::AnotherObject) || has(Plant::AnotherFile) => own(),
                    Some(built) => built.clone(),
                    None => own(),
                };
                let next = match &built {
                    Err(_) if has(Plant::FaultNotKept) => Ok(None),
                    built => built.clone(),
                };
                kept.insert(place, next);
                match built {
                    Err(_) if has(Plant::FaultReplaced) => Ok(None),
                    Err(fault) => {
                        let error = fault.error().clone();
                        if !has(Plant::LineOfTheRow) {
                            failed.set(Some(sides::ical_sides::place_of(&fault)));
                        }
                        Err(error)
                    }
                    Ok(zone) => {
                        used.borrow_mut().clone_from(&zone);
                        Ok(zone)
                    }
                }
            };
            let zones = |name: &str| -> Result<engine::Zone, Error> {
                let resolved = || given.reader_zone(name);
                match mode {
                    ResolverOnly => resolved(),
                    UnknownNames => match resolved() {
                        Err(error) if error == Error::MissingZone || has(Plant::AnyError) => {
                            defined(&event, name)?.ok_or(error)
                        }
                        answer => answer,
                    },
                    Always => match defined(&event, name)? {
                        Some(zone) => Ok(zone),
                        None => resolved(),
                    },
                }
            };
            let series = event.compile(&zones, projection.as_ref(), given.reader_policy());
            let mut row = compiled(&event, series, given);
            // The first fault ends the compiling, so it is the one of the row.
            if let Some(place) = failed.take() {
                row.gives = Err(place);
            }
            if has(Plant::Projected) && used.borrow().is_some() {
                projection = used.take();
            }
            rows.push(row);
        }
        out.push(Ok(rows));
    }
    out
}

/// Without a fault the stand-in agrees with the model as the evaluator does. With one it
/// differs from the model on some of the first batches, in the modes that the fault concerns.
#[test]
fn planted_faults_are_found() {
    let plants: Vec<_> = [None].into_iter().chain(PLANTS.map(Some)).collect();
    let found = Mutex::new(vec![[0; 3]; plants.len()]);
    kit::on_every_core(sample(PLANTED), file!(), batch, |batch| {
        let (texts, given) = (batch.texts(), batch.given());
        let all = RefCell::default();
        for (place, mode) in MODES.into_iter().enumerate() {
            let models = models(&texts, mode, &given);
            for (at, &plant) in plants.iter().enumerate() {
                let faulty = stand_in(&octets(&texts), mode, &given, plant, &all);
                let differ = !differences(&texts, &models, &faulty).0.is_empty();
                found.lock().unwrap()[at][place] += usize::from(differ);
            }
        }
    });
    let found = found.into_inner().unwrap();
    for (plant, found) in plants.iter().zip(found) {
        println!("{found:?} {plant:?}");
        let concerned = match plant {
            None => [false; 3],
            Some(Plant::ResolverPreferred) => [false, false, true],
            Some(Plant::AnyError) => [false, true, false],
            Some(_) => [false, true, true],
        };
        assert_eq!(found.map(|n| n > 0), concerned, "{plant:?}: {found:?}");
    }
}
