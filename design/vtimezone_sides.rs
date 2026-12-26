//! The two sides of the comparison of zones from a VTIMEZONE: the independent model,
//! `vtimezone_reference.rs`, and the evaluator, `Event::defined_zone`.
//!
//! `vtimezone_compared.rs` and `vtimezone_recorded.rs` share this file. [`model`] and
//! [`evaluator`] give the rows of a file, and [`Definitions`] compares the answers of both
//! to the question which zone a name has. A difference is reported and decided by the
//! profile. Change neither side to make a comparison pass.
//!
//! The evaluator doesn't build a series from a row yet. [`evaluator`] chooses the zone by
//! the mode, compiles the lines of a row's one component and queries them. A row that
//! needs more than that [waits](Row::waits), with the reason.
#[path = "corpus/written/cases.rs"]
pub mod cases;
#[path = "vtimezone_cases.rs"]
pub mod vtimezone_cases;
#[path = "vtimezone_reference.rs"]
pub mod vtimezone_reference;

use cases::{Kind, Setting};
use occura::recurrence::ical::{self as reader, Event, Stream};
use occura::recurrence::{
    self as engine, Error, IanaZone, Instant, Limits, LocalDateTime, LocalMapping, Profile,
    Schedule,
};
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::panic::resume_unwind;
use std::sync::atomic::{AtomicUsize, Ordering};
use vtimezone_cases::Mode;
use vtimezone_reference::{self as reference, ical_reference as ical};

// ---------------------------------------------------------------- notation

const FORM: &str = "%Y%m%dT%H%M%SZ";
pub const FIRST: &str = "00010101T000000Z";

pub fn instant(text: &str) -> i64 {
    let time = chrono::NaiveDateTime::parse_from_str(text, FORM);
    time.expect(text).and_utc().timestamp()
}

// ---------------------------------------------------------------- an answer

/// A fault as `Class(Reason)`, or the class alone, and its line.
pub type Place = (String, usize);

/// Key, start and end.
pub type Item = (i64, i64, i64);

/// The rows of a stream, or its fault. `Z` is what a side says of a zone.
pub type Answer<Z> = Result<Vec<Row<Z>>, Place>;

pub struct Row<Z> {
    /// The place of the VCALENDAR in the stream, from 1. The evaluator has no accessor for it.
    pub object: Option<usize>,
    pub kind: Kind,
    pub uid: Option<String>,
    pub method: Option<String>,
    pub line: usize,
    /// The items that meet the window, in the order (start, key).
    pub gives: Result<Vec<Item>, Place>,
    /// The zones that a row without a fault takes from the file, by name: that of the series,
    /// and that of each end or override in another one.
    pub zones: Vec<Z>,
    /// Why this side can't run the row. `gives` then says nothing.
    pub waits: Option<&'static str>,
}

/// A zone of the model.
pub struct Zone {
    pub name: String,
    /// The offset at the first supported instant.
    pub first: i64,
    /// Every change through year 9999, each with its new offset.
    pub changes: Vec<(i64, i64)>,
    pub version: String,
    /// What the zone answers for an instant, beside its table.
    pub offset: Box<dyn Fn(i64) -> i64 + Send + Sync>,
}

// ---------------------------------------------------------------- the model

fn said(error: ical::Error) -> Place {
    (name_of(error.fault), error.line)
}

/// A class without a reason is written like that of a case.
fn name_of(fault: ical::Fault) -> String {
    use ical::Fault::{Invalid, Unsupported};
    match fault {
        Invalid(reason) => format!("Invalid({})", reason.unwrap_or_default()),
        Unsupported(reason) => format!("Unsupported({})", reason.unwrap_or_default()),
        other => format!("{other:?}"),
    }
}

/// The resolver of a setting.
fn resolve(setting: &Setting, name: &str) -> Result<ical::Zone, ical::Fault> {
    use cases::{Answer, Fault};
    let given = setting.names.iter().find(|given| given.0 == name);
    match given.map(|given| given.1) {
        None => ical::iana(name),
        Some(Answer::Zone(name)) => ical::iana(name),
        Some(Answer::Fails(Fault::OutOfRange)) => Err(ical::Fault::OutOfRange),
        Some(Answer::Fails(fault)) => panic!("no zone case has a resolver with {fault:?}"),
    }
}

fn policy(setting: &Setting) -> ical::Policy {
    ical::Policy {
        gap: match setting.gap {
            cases::Gap::Default => ical::PRE_TRANSITION.gap,
            cases::Gap::Skip => ical::Gap::Skip,
            cases::Gap::Error => ical::Gap::Reject,
        },
        fold: match setting.overlap {
            cases::Overlap::Default => ical::PRE_TRANSITION.fold,
            cases::Overlap::Later => ical::Fold::Later,
            cases::Overlap::Both => ical::Fold::Both,
        },
    }
}

/// The answer of the model.
pub fn model(octets: &[u8], mode: Mode, setting: &Setting) -> Answer<Zone> {
    let mode = match mode {
        Mode::ResolverOnly => reference::Mode::ResolverOnly,
        Mode::UnknownNames => reference::Mode::UnknownNames,
        Mode::Always => reference::Mode::Always,
    };
    let projection = setting.projection.map(|name| ical::iana(name).unwrap());
    let window = (instant(setting.window.0), instant(setting.window.1));
    let file = reference::File::read(octets).map_err(said)?;
    let lines = ical::unfold(octets);
    let (nodes, _) = ical::nest(&lines);
    let objects = nodes.iter().filter(|node| node.parent.is_none());
    let objects: Vec<usize> = objects.map(|node| lines[node.begin].number).collect();

    let build = |row: &ical::Row| {
        // The names whose zone the file gave.
        let defined = RefCell::new(BTreeSet::new());
        let zones = |name: &str| resolve(setting, name);
        let context = ical::Context {
            zones: &zones,
            projection: projection.as_ref(),
            policy: policy(setting),
        };
        let tell = |name: &str| {
            defined.borrow_mut().insert(name.to_string());
        };
        let series = file.compile_and_tell(row, mode, context, &tell);
        let series = series.map_err(said)?;
        // The fault of a query names no line, and no case states one.
        let items = series.items(window.1 - 1);
        let mut items = items.map_err(|fault| (name_of(fault), 0))?;
        items.retain(|i| i.start < window.1 && (i.start >= window.0 || i.end > window.0));
        let items = items.iter().map(|i| (i.key, i.start, i.end)).collect();
        let names = defined.into_inner();
        let names = names.iter();
        let zones = names.map(|name| {
            let defined = file.definition(row, name).expect("a definition");
            defined.map(taken).map_err(said)
        });
        Ok((items, zones.collect::<Result<Vec<_>, _>>()?))
    };
    let row = |row: &ical::Row| {
        let (gives, zones) = match build(row) {
            Ok((items, zones)) => (Ok(items), zones),
            Err(fault) => (Err(fault), vec![]),
        };
        Row {
            object: Some(objects.iter().filter(|&&begin| begin < row.line).count()),
            kind: match row.kind {
                ical::Kind::Event => Kind::Event,
                ical::Kind::ToDo => Kind::Todo,
                ical::Kind::Journal => Kind::Journal,
            },
            uid: row.uid.clone(),
            method: row.method.clone(),
            line: row.line,
            gives,
            zones,
            waits: None,
        }
    };
    Ok(file.rows.iter().map(row).collect())
}

fn taken(defined: reference::Defined) -> Zone {
    let zone = defined.zone;
    Zone {
        name: zone.name.clone(),
        first: defined.initial,
        changes: defined.changes,
        version: defined.version,
        offset: Box::new(move |at| zone.offset(at)),
    }
}

// ---------------------------------------------------------------- the evaluator

/// `Invalid(IcalOffset)`, or the class alone.
fn place_of(fault: &reader::Fault) -> Place {
    (format!("{:?}", fault.error()), fault.line())
}

/// The answer of the evaluator.
pub fn evaluator(octets: &[u8], mode: Mode, setting: &Setting) -> Answer<engine::Zone> {
    let stream = Stream::read(octets).map_err(|fault| place_of(&fault))?;
    let row = |event: Event| {
        let mut waits = None;
        let (gives, zones) = match evaluate(&event, mode, setting) {
            Ok((items, zone)) => (Ok(items), zone.into_iter().collect()),
            Err(Stop::Fault(fault)) => (Err(fault), vec![]),
            Err(Stop::Waits(reason)) => {
                waits = Some(reason);
                (Ok(vec![]), vec![])
            }
        };
        Row {
            object: None,
            kind: match event.kind() {
                reader::Kind::Event => Kind::Event,
                reader::Kind::Todo => Kind::Todo,
                reader::Kind::Journal => Kind::Journal,
                other => panic!("{other:?}"),
            },
            uid: event.uid().map(String::from),
            method: event.method().map(String::from),
            line: event.line(),
            gives,
            zones,
            waits,
        }
    };
    Ok(stream.events().map(row).collect())
}

enum Stop {
    Fault(Place),
    Waits(&'static str),
}

/// The properties that a fragment has.
const DATED: [&str; 6] = ["DTSTART", "DTEND", "DURATION", "RRULE", "RDATE", "EXDATE"];

/// The items of an event with one component in the window, and the zone that it takes
/// from the file.
fn evaluate(
    event: &Event,
    mode: Mode,
    setting: &Setting,
) -> Result<(Vec<Item>, Option<engine::Zone>), Stop> {
    if let Some(fault) = event.fault() {
        return Err(Stop::Fault(place_of(fault)));
    }
    let mut components = event.components();
    let master = components.next().expect("a row has a component");
    if components.next().is_some() {
        return Err(Stop::Waits("has an override"));
    }
    let mut fragment = String::new();
    let mut open = 0;
    for line in master.lines().expect("a row without a fault is UTF-8") {
        let text = line.text();
        let name = text.split([':', ';']).next().expect("a first part");
        match name.to_uppercase().as_str() {
            "BEGIN" => open += 1,
            "END" => open -= 1,
            _ if open != 1 => {}
            // `^^` is the one escape in a TZID of these files.
            name if DATED.contains(&name) => fragment += &(text.replace("^^", "^") + "\r\n"),
            "RECURRENCE-ID" => return Err(Stop::Waits("has an override")),
            "DUE" => return Err(Stop::Waits("DUE is no property of a fragment")),
            "EXRULE" => return Err(Stop::Waits("EXRULE is no property of a fragment")),
            "STATUS" if text.to_uppercase().contains("CANCELLED") => {
                return Err(Stop::Waits("is cancelled"))
            }
            _ => {}
        }
    }
    let here = |error: Error| Stop::Fault((format!("{error:?}"), event.line()));
    // The zones of the ends of the event, by the text of the TZID.
    let zone_of = |name: &str| {
        let line = fragment.lines().find(|line| line.starts_with(name))?;
        let parameter = line.split_once(";TZID=")?.1;
        Some(parameter.split([';', ':']).next()?.to_string())
    };
    if zone_of("DTEND").is_some() && zone_of("DTEND") != zone_of("DTSTART") {
        return Err(Stop::Waits("a fragment takes one zone here"));
    }
    if !fragment.contains("DTSTART") {
        return Err(Stop::Waits("has no DTSTART"));
    }
    let schedule = Schedule::parse(&fragment).map_err(here)?;
    let mut taken = None;
    let zone = match schedule.basis() {
        engine::Basis::Utc => None,
        engine::Basis::Zoned(name) => {
            let (zone, defined) = choose(event, name, mode, setting)?;
            taken = defined.then(|| zone.clone());
            Some(zone)
        }
        engine::Basis::Floating | engine::Basis::Date => match setting.projection {
            Some(name) => Some(IanaZone::load(name).map_err(here)?.as_zone()),
            None => return Err(here(Error::MissingZone)),
        },
    };
    let plan = match zone {
        None => schedule.compile(),
        Some(zone) => {
            let mut context = engine::Context::new(zone, Profile::Rfc5545V1);
            context = match setting.gap {
                cases::Gap::Default => context,
                cases::Gap::Skip => context.with_gap(engine::Gap::Skip),
                cases::Gap::Error => context.with_gap(engine::Gap::Error),
            };
            context = match setting.overlap {
                cases::Overlap::Default => context,
                cases::Overlap::Later => context.with_overlap(engine::Overlap::Later),
                cases::Overlap::Both => context.with_overlap(engine::Overlap::Both),
            };
            context.compile(&schedule)
        }
    };
    let window = at(instant(setting.window.0))..at(instant(setting.window.1));
    let limits = Limits {
        items: 65_536,
        ..Limits::default()
    };
    let page = plan.and_then(|plan| plan.overlapping(window, limits));
    let page = page.map_err(here)?;
    assert_eq!(page.more(), None, "a window for one page");
    let second = |instant: Instant| instant.unix_seconds();
    let items = page.items().iter();
    let items = items.map(|item| (second(item.key()), second(item.start()), second(item.end())));
    Ok((items.collect(), taken))
}

/// The zone of a name by the mode, and whether the file gave it.
fn choose(
    event: &Event,
    name: &str,
    mode: Mode,
    setting: &Setting,
) -> Result<(engine::Zone, bool), Stop> {
    let given = setting.names.iter().find(|given| given.0 == name);
    let resolved = || match given.map(|given| given.1) {
        None => IanaZone::load(name).map(|zone| zone.as_zone()),
        // The engine wants a zone of the name that was asked for. No window of a case
        // reaches the years in which Tokyo had another offset.
        Some(cases::Answer::Zone(other)) => {
            assert_eq!(other, "Asia/Tokyo");
            engine::Zone::new(name, "resolver", 32_400, &[])
        }
        Some(cases::Answer::Fails(cases::Fault::OutOfRange)) => Err(Error::OutOfRange),
        Some(cases::Answer::Fails(fault)) => panic!("no zone case has a resolver with {fault:?}"),
    };
    let here = |error: Error| Stop::Fault((format!("{error:?}"), event.line()));
    let defined = || match event.defined_zone(name) {
        Err(fault) => Err(Stop::Fault(place_of(&fault))),
        Ok(zone) => Ok(zone.map(|zone| (zone, true))),
    };
    match mode {
        Mode::ResolverOnly => resolved().map(|zone| (zone, false)).map_err(here),
        Mode::UnknownNames => match resolved() {
            Err(Error::MissingZone) => defined()?.ok_or_else(|| here(Error::MissingZone)),
            answer => answer.map(|zone| (zone, false)).map_err(here),
        },
        Mode::Always => match defined()? {
            Some(taken) => Ok(taken),
            None => resolved().map(|zone| (zone, false)).map_err(here),
        },
    }
}

fn at(second: i64) -> Instant {
    Instant::from_unix(second).expect("a supported instant")
}

/// Whether an offset holds at an instant: whether the reading that it gives there has the
/// instant as an image. `None` if that reading is outside the supported years.
pub fn holds(zone: &engine::Zone, at: i64, offset: i64) -> Option<bool> {
    let reading = Instant::from_unix(at + offset).ok()?.to_string();
    let reading: LocalDateTime = reading.trim_end_matches('Z').parse().expect("a reading");
    let is = |other: i32| i64::from(other) == offset;
    Some(match zone.preview(reading).expect("a mapping").mapping() {
        LocalMapping::Unique { offset } => is(offset),
        LocalMapping::Overlap(change) if at < change.at.unix_seconds() => is(change.before),
        LocalMapping::Overlap(change) => is(change.after),
        LocalMapping::Gap(_) => false,
    })
}

// ---------------------------------------------------------------- the zone of a name

/// What both sides say of a name.
pub enum Same {
    /// Nothing defines it.
    Nothing,
    Zone(reference::Defined),
    Fault(Place),
}

/// The same faults. Where the profile gives a class alone the model has no reason, and
/// the classes are compared.
fn same_fault(model: &Place, evaluator: &Place) -> bool {
    let class = |fault: &str| fault.split('(').next().map(String::from);
    let bare = model.0.ends_with("()") && class(&model.0) == class(&evaluator.0);
    model.1 == evaluator.1 && (bare || model.0 == evaluator.0)
}

/// The rows of a file for both sides.
pub struct Definitions<'a> {
    file: reference::File,
    stream: Stream<'a>,
}

impl<'a> Definitions<'a> {
    /// `Ok(Err(_))` is a fault of the stream that both sides give, and the outer error a
    /// difference.
    pub fn read(octets: &'a [u8]) -> Result<Result<Definitions<'a>, Place>, String> {
        let model = reference::File::read(octets).map_err(said);
        let evaluator = Stream::read(octets).map_err(|fault| place_of(&fault));
        match (model, evaluator) {
            (Ok(file), Ok(stream)) => {
                let model: Vec<usize> = file.rows.iter().map(|row| row.line).collect();
                let evaluator: Vec<usize> = stream.events().map(|event| event.line()).collect();
                match model == evaluator {
                    true => Ok(Ok(Definitions { file, stream })),
                    false => Err(format!("rows: model {model:?}, evaluator {evaluator:?}")),
                }
            }
            (Err(model), Err(evaluator)) if same_fault(&model, &evaluator) => Ok(Err(evaluator)),
            (model, evaluator) => Err(format!(
                "stream: model {:?}, evaluator {:?}",
                model.err(),
                evaluator.err()
            )),
        }
    }

    /// The lines of the rows.
    pub fn rows(&self) -> Vec<usize> {
        self.file.rows.iter().map(|row| row.line).collect()
    }

    /// The zone of a name in the object of a row, by its place. An error is a difference.
    pub fn zone(&self, row: usize, name: &str) -> Result<Same, String> {
        self.zone_in(row, name, &[(ical::FIRST, ical::LAST + 1)])
    }

    /// What the model alone says.
    pub fn model(&self, row: usize, name: &str) -> Same {
        let answer = self.file.definition(&self.file.rows[row], name);
        match answer.map(|answer| answer.map_err(said)) {
            None => Same::Nothing,
            Some(Ok(zone)) => Same::Zone(zone),
            Some(Err(fault)) => Same::Fault(fault),
        }
    }

    /// The same with the offsets of the evaluator asked for in some ranges alone. The
    /// version still is that of the whole table.
    pub fn zone_in(&self, row: usize, name: &str, at: &[(i64, i64)]) -> Result<Same, String> {
        let model = self.file.definition(&self.file.rows[row], name);
        let model = model.map(|answer| answer.map_err(said)).transpose();
        let event = self.stream.events().nth(row).expect("the same rows");
        let evaluator = event.defined_zone(name).map_err(|fault| place_of(&fault));
        match (model, evaluator) {
            (Ok(None), Ok(None)) => Ok(Same::Nothing),
            (Err(model), Err(evaluator)) if same_fault(&model, &evaluator) => {
                Ok(Same::Fault(evaluator))
            }
            (Ok(Some(model)), Ok(Some(evaluator))) => {
                let found = differs(&model, &evaluator, name, at);
                found.map_or(Ok(Same::Zone(model)), |text| Err(format!("{name}: {text}")))
            }
            (model, evaluator) => {
                let model = model.map(|zone| zone.map(|zone| zone.version));
                let evaluator = evaluator.map(|zone| zone.map(|zone| zone.version().to_string()));
                Err(format!("{name}: model {model:?}, evaluator {evaluator:?}"))
            }
        }
    }
}

/// The instants at which two zones are asked: the ends of the supported years, both sides
/// of each change of the model and halfway to the next.
fn asked(model: &reference::Defined) -> Vec<i64> {
    // The nearest instants to the ends that have a reading.
    let last = model
        .changes
        .last()
        .map_or(model.initial, |change| change.1);
    let first = ical::FIRST + (-model.initial).max(0);
    let end = ical::LAST - last.max(0);
    let mut asked = vec![first, end];
    let next = model.changes.iter().skip(1).map(|change| change.0);
    for (&(at, _), next) in model.changes.iter().zip(next.chain([end])) {
        asked.extend([at - 1, at, at + (next - at) / 2]);
    }
    asked
}

/// The first difference of two zones.
fn differs(
    model: &reference::Defined,
    evaluator: &engine::Zone,
    name: &str,
    ranges: &[(i64, i64)],
) -> Option<String> {
    if (model.zone.name.as_str(), evaluator.name()) != (name, name) {
        let names = (&model.zone.name, evaluator.name());
        return Some(format!("the names {names:?}"));
    }
    let inside = |at: &i64| ranges.iter().any(|range| (range.0..range.1).contains(at));
    for at in asked(model).into_iter().filter(inside) {
        let offset = model.zone.offset(at);
        if holds(evaluator, at, offset) == Some(false) {
            return Some(format!("the model has {offset} at {at}, the evaluator not"));
        }
    }
    let versions = (model.version.as_str(), evaluator.version());
    (versions.0 != versions.1).then(|| format!("model and evaluator have {versions:?}"))
}

// ---------------------------------------------------------------- helpers

/// The texts that a file has as the TZID of a definition or a date, as written and
/// decoded. A text that no definition has is asked for all the same: nothing defines it.
pub fn names(octets: &[u8]) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for line in ical::unfold(octets) {
        let Ok(text) = String::from_utf8(line.octets) else {
            continue;
        };
        for (at, _) in text.to_uppercase().match_indices("TZID") {
            let Some(rest) = text.get(at + 4..) else {
                continue;
            };
            let end = match rest.as_bytes() {
                [b'=', b'"', ..] => rest[2..].find('"').map(|end| end + 2),
                [b'=', ..] => rest.find([':', ';']),
                _ => None,
            };
            let raw = rest[..end.unwrap_or(rest.len())].trim_start_matches([':', '=', '"']);
            names.insert(ical::unescape_text(raw));
            names.insert(raw.replace("^^", "^"));
            names.insert(raw.to_string());
        }
    }
    names
}

/// `run` for each input, on every core, in the order of the inputs.
pub fn on_every_core<I: Sync, T: Send>(inputs: &[I], run: impl Fn(&I) -> T + Sync) -> Vec<T> {
    let next = AtomicUsize::new(0);
    let work = || {
        let mut done = Vec::new();
        loop {
            let place = next.fetch_add(1, Ordering::Relaxed);
            match inputs.get(place) {
                Some(input) => done.push((place, run(input))),
                None => return done,
            }
        }
    };
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let mut done: Vec<(usize, T)> = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..threads).map(|_| scope.spawn(work)).collect();
        let done = threads.into_iter().map(|thread| thread.join());
        done.flat_map(|done| done.unwrap_or_else(|panic| resume_unwind(panic)))
            .collect()
    });
    done.sort_by_key(|(place, _)| *place);
    done.into_iter().map(|(_, value)| value).collect()
}
