//! The two sides of the comparison of zones from a VTIMEZONE: the independent model,
//! `vtimezone_reference.rs`, and the evaluator, `Event::compile_with` and
//! `Event::defined_zone`.
//!
//! `vtimezone_compared.rs` and `vtimezone_recorded.rs` share this file. [`model`] and
//! [`evaluator`] give the rows of a file, and [`differences`] compares them. [`Definitions`]
//! compares the answers of both to the question which zone a name has. A difference is reported and decided by the
//! profile. Change neither side to make a comparison pass.
//!
//! [`ical_sides`] has what this shares with the comparison of whole files without the zones
//! that they define: the resolver, the policy and the queries of both sides.
#[path = "ical_sides.rs"]
pub mod ical_sides;
#[path = "vtimezone_cases.rs"]
pub mod vtimezone_cases;
#[path = "vtimezone_reference.rs"]
pub mod vtimezone_reference;

pub use ical_sides::{cases, instant, on_every_core, Given, Item, Place};

use cases::Kind;
use ical_sides::ical_waits::waits_in;
use ical_sides::{agrees, bundled, found, listed, place_of, said};
use occura::recurrence::ical::{self as reader, Event, FileZones, Stream};
use occura::recurrence::{self as engine, IanaZones, Instant, LocalDateTime, LocalMapping, Zones};
use std::cell::RefCell;
use std::collections::BTreeSet;
use vtimezone_cases::Mode;
use vtimezone_reference::{self as reference, ical_reference, ical_reference as ical};

pub const FIRST: &str = "00010101T000000Z";

// ---------------------------------------------------------------- an answer

/// The rows of a stream, or its fault. `Z` is what a side says of a zone.
pub type Answer<Z> = Result<Vec<Row<Z>>, Place>;

#[derive(Clone, Debug)]
pub struct Row<Z> {
    /// The place of the VCALENDAR in the stream, from 1. The evaluator has no accessor for it.
    pub object: Option<usize>,
    pub kind: Kind,
    pub uid: Option<String>,
    pub method: Option<String>,
    pub line: usize,
    /// The items that meet the window, in the order (start, key).
    pub gives: Result<Vec<Item>, Place>,
    /// The zone of the series, if a row without a fault takes it from the file.
    pub zone: Option<Z>,
    /// Those that an end or an override takes from the file besides, by name. The evaluator has
    /// no accessor for them.
    pub others: Vec<Z>,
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

/// The line at which each calendar object of a file begins.
pub fn objects(octets: &[u8]) -> Vec<usize> {
    let lines = ical::unfold(octets);
    let (nodes, _) = ical::nest(&lines);
    let objects = nodes.iter().filter(|node| node.parent.is_none());
    objects.map(|node| lines[node.begin].number).collect()
}

/// The answer of the model.
pub fn model(octets: &[u8], mode: Mode, given: &Given) -> Answer<Zone> {
    let mode = match mode {
        Mode::ResolverOnly => reference::Mode::ResolverOnly,
        Mode::UnknownNames => reference::Mode::UnknownNames,
        Mode::Always => reference::Mode::Always,
    };
    let projection = given.setting.projection.map(bundled);
    let file = reference::File::read(octets).map_err(said)?;
    let objects = objects(octets);

    let build = |row: &ical::Row| {
        // The names whose zone the file gave.
        let defined = RefCell::new(BTreeSet::new());
        let zones = |name: &str| given.model_zone(name);
        let context = ical::Context {
            zones: &zones,
            projection: projection.as_ref(),
            policy: given.model_policy(),
        };
        let tell = |name: &str| {
            defined.borrow_mut().insert(name.to_string());
        };
        let series = file.compile_and_tell(row, mode, context, &tell);
        let series = series.map_err(said)?;
        let items = listed(&series, given.window)?;
        let mut defined = defined.into_inner();
        let zone_of = |name: &String| {
            let defined = file.definition(row, name).expect("a definition");
            defined.map(taken).map_err(said)
        };
        let zone = match &series.basis {
            Some(ical::Basis::Zoned(name)) if defined.remove(name) => Some(zone_of(name)?),
            _ => None,
        };
        let others = defined.iter().map(zone_of).collect::<Result<Vec<_>, _>>()?;
        Ok((items, zone, others))
    };
    let row = |row: &ical::Row| {
        let (gives, zone, others) = match build(row) {
            Ok((items, zone, others)) => (Ok(items), zone, others),
            Err(fault) => (Err(fault), None, vec![]),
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
            zone,
            others,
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

/// The answer of the evaluator to each file, with one `FileZones` for all their events. Of a
/// zone it is the version.
pub fn evaluator(files: &[&[u8]], mode: Mode, given: &Given) -> Vec<Answer<String>> {
    let resolver = |name: &str| given.reader_zone(name);
    let projection = given.setting.projection;
    let projection = projection.map(|name| IanaZones.zone(name).expect(name));
    let streams: Vec<_> = files.iter().map(|octets| Stream::read(octets)).collect();
    let mode = match mode {
        Mode::ResolverOnly => reader::Mode::ResolverOnly,
        Mode::UnknownNames => reader::Mode::UnknownNames,
        Mode::Always => reader::Mode::Always,
    };
    let mut zones = FileZones::new(mode, &resolver);
    let mut rows = Vec::new();
    for stream in &streams {
        rows.push(match stream {
            Ok(stream) => {
                let mut of_file = Vec::new();
                for event in stream.events() {
                    let series =
                        event.compile_with(&mut zones, projection.as_ref(), given.reader_policy());
                    of_file.push(compiled(&event, series, given));
                }
                Ok(of_file)
            }
            Err(fault) => Err(place_of(fault)),
        });
    }
    rows
}

/// The row of an event, from its series or its fault.
pub fn compiled(
    event: &Event,
    series: Result<engine::Series, reader::Fault>,
    given: &Given,
) -> Row<String> {
    let series = series.map_err(|fault| place_of(&fault));
    // The version of a zone of the file, and of no other, begins like this.
    let version = series.as_ref().ok().and_then(engine::Series::snapshot);
    let version = version.filter(|version| version.starts_with("vtimezone-"));
    let version = version.map(String::from);
    let gives = series.and_then(|series| found(&series, given.window));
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
        zone: version.filter(|_| gives.is_ok()),
        others: vec![],
        gives,
    }
}

// ---------------------------------------------------------------- comparing rows

/// What differs in the answers of both sides to one file.
#[derive(Default)]
pub struct Differences {
    pub texts: Vec<String>,
    /// The lines of the rows that differ and [wait for step 2 of #241](waits_in). They are in no
    /// text. Step 2 removes this.
    pub waiting: Vec<usize>,
}

impl From<String> for Differences {
    fn from(text: String) -> Differences {
        Differences {
            texts: vec![text],
            waiting: vec![],
        }
    }
}

/// Each difference of the answers of both sides to one file. The zone of a series is compared by
/// its version, the hash of its table.
pub fn differences(octets: &[u8], model: &Answer<Zone>, evaluator: &Answer<String>) -> Differences {
    let (model, evaluator) = match (model, evaluator) {
        (Ok(model), Ok(evaluator)) => (model, evaluator),
        (Err(model), Err(evaluator)) if agrees(model, evaluator) => return Differences::default(),
        (model, evaluator) => {
            let sides = (model.as_ref().err(), evaluator.as_ref().err());
            return format!("stream: model and evaluator {sides:?}").into();
        }
    };
    let mut out = Vec::new();
    let mut waiting = Vec::new();
    if model.len() != evaluator.len() {
        let numbers = (model.len(), evaluator.len());
        out.push(format!("number of rows: {numbers:?}"));
    }
    for (model, evaluator) in model.iter().zip(evaluator) {
        let mut differ = |what: &str, sides: &dyn std::fmt::Debug| {
            let line = model.line;
            out.push(format!(
                "{what} of line {line}: model and evaluator {sides:?}"
            ));
        };
        let ours = (model.line, model.kind, &model.uid, &model.method);
        let theirs = (
            evaluator.line,
            evaluator.kind,
            &evaluator.uid,
            &evaluator.method,
        );
        if ours != theirs {
            differ("head", &(ours, theirs));
        }
        let gives = match (&model.gives, &evaluator.gives) {
            (Err(model), Err(evaluator)) => agrees(model, evaluator),
            (model, evaluator) => model == evaluator,
        };
        if let (false, Err(fault)) = (gives, &evaluator.gives) {
            if waits_in(octets, fault) {
                waiting.push(model.line);
                continue;
            }
        }
        if !gives {
            differ("row", &(&model.gives, &evaluator.gives));
        }
        let ours = model.zone.as_ref().map(|zone| &zone.version);
        if ours != evaluator.zone.as_ref() {
            differ("zone", &(ours, &evaluator.zone));
        }
    }
    Differences {
        texts: out,
        waiting,
    }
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
            (Err(model), Err(evaluator)) if agrees(&model, &evaluator) => Ok(Err(evaluator)),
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
            (Err(model), Err(evaluator)) if agrees(&model, &evaluator) => {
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
