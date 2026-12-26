//! The two sides of the comparison of whole calendar files: the independent model,
//! `ical_reference.rs`, and the reader, `Stream::read` with `Event::compile`.
//!
//! `ical.rs` and `ical_recorded.rs` share this file, and `vtimezone_sides.rs` its resolver,
//! policy and queries. [`model`] and [`reader`] give everything that a caller can see of a
//! file in one form, and [`differences`] compares the two. A difference is reported and
//! decided by the profile, `docs/icalendar.md`. Change neither side to make a comparison pass.
#[path = "corpus/written/cases.rs"]
pub mod cases;

use super::ical_reference as ical;
use cases::{Case, Kind, Part, Setting, Source};
use occura::recurrence::ical::{self as engine, Event, Stream};
use occura::recurrence::{
    Error, Gap, IanaZones, Instant, Limits, Next, Overlap, Policy, Series, Zone, Zones,
    PRE_TRANSITION,
};
use std::cell::{LazyCell, RefCell};
use std::collections::BTreeMap;
use std::panic::resume_unwind;
use std::sync::atomic::{AtomicUsize, Ordering};

const FOLDER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/corpus");

// ---------------------------------------------------------------- the files

/// A file below `design/corpus`.
pub fn stored(path: &str) -> Vec<u8> {
    let path = format!("{FOLDER}/{path}");
    std::fs::read(&path).expect(&path)
}

/// The octets of a case.
pub fn octets(case: &Case) -> Vec<u8> {
    let Source::Described(parts, length) = case.source else {
        return stored(&format!("written/{}.ics", case.name));
    };
    let mut octets = Vec::with_capacity(length);
    for part in parts {
        match *part {
            Part::Once(text) => octets.extend_from_slice(text.as_bytes()),
            Part::Times(count, text) => octets.extend_from_slice(text.repeat(count).as_bytes()),
            Part::Ff(count) => octets.resize(octets.len() + count, 0xff),
        }
    }
    assert_eq!(octets.len(), length, "{}", case.name);
    octets
}

/// The paths below `design/corpus` of every file in a folder there, with those of the
/// folders in it.
pub fn paths(folder: &str) -> Vec<String> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(format!("{FOLDER}/{folder}")).expect(folder) {
        let entry = entry.expect(folder);
        let path = format!("{folder}/{}", entry.file_name().to_str().expect("UTF-8"));
        match entry.file_type().expect(&path).is_dir() {
            true => out.extend(paths(&path)),
            false if path.ends_with(".ics") => out.push(path),
            false => {}
        }
    }
    out.sort_unstable();
    out
}

// ---------------------------------------------------------------- what a caller gives

/// What the caller gives beside the octets.
#[derive(Clone, Copy)]
pub struct Given {
    /// The names, projection zone and policy. Its window is not used.
    pub setting: Setting,
    /// The zone of each name that neither the setting nor the bundled data knows.
    pub other: Option<&'static str>,
    /// Whether the definition of a zone in the file comes before all these names. Only the
    /// reader takes this: the zones of a file have models and tests of their own.
    pub defined: bool,
    /// The items of a row are those that meet it: from, and up to.
    pub window: (i64, i64),
}

impl Given {
    pub fn case(case: &Case) -> Given {
        let window = case.setting.window;
        Given {
            setting: case.setting,
            other: None,
            defined: false,
            window: (instant(window.0), instant(window.1)),
        }
    }

    /// The name of the bundled zone for a TZID, or the error of the resolver.
    fn zone<'a>(&self, name: &'a str) -> Result<&'a str, cases::Fault> {
        match self.setting.names.iter().find(|known| known.0 == name) {
            Some((_, cases::Answer::Zone(zone))) => return Ok(zone),
            Some((_, cases::Answer::Fails(fault))) => return Err(*fault),
            None => {}
        }
        let bundled = jiff_tzdb::get(name).is_some_and(|(exact, _)| exact == name);
        match (bundled, self.other) {
            (true, _) => Ok(name),
            (false, Some(other)) => Ok(other),
            (false, None) => Err(cases::Fault::MissingZone),
        }
    }

    /// The answer of the resolver to the model.
    pub fn model_zone(&self, name: &str) -> Result<ical::Zone, ical::Fault> {
        match self.zone(name) {
            Ok(name) => Ok(bundled(name)),
            Err(cases::Fault::MissingZone) => Err(ical::Fault::MissingZone),
            Err(cases::Fault::OutOfRange) => Err(ical::Fault::OutOfRange),
            Err(fault) => panic!("no case has a resolver with {fault:?}"),
        }
    }

    /// The answer of the resolver to the reader.
    pub fn reader_zone(&self, name: &str) -> Result<Zone, Error> {
        match self.zone(name) {
            Ok(name) => IanaZones.zone(name),
            Err(cases::Fault::MissingZone) => Err(Error::MissingZone),
            Err(cases::Fault::OutOfRange) => Err(Error::OutOfRange),
            Err(fault) => panic!("no case has a resolver with {fault:?}"),
        }
    }

    pub fn model_policy(&self) -> ical::Policy {
        ical::Policy {
            gap: match self.setting.gap {
                cases::Gap::Default => ical::PRE_TRANSITION.gap,
                cases::Gap::Skip => ical::Gap::Skip,
                cases::Gap::Error => ical::Gap::Reject,
            },
            fold: match self.setting.overlap {
                cases::Overlap::Default => ical::PRE_TRANSITION.fold,
                cases::Overlap::Later => ical::Fold::Later,
                cases::Overlap::Both => ical::Fold::Both,
            },
        }
    }

    pub fn reader_policy(&self) -> Policy {
        Policy {
            gap: match self.setting.gap {
                cases::Gap::Default => PRE_TRANSITION.gap,
                cases::Gap::Skip => Gap::Skip,
                cases::Gap::Error => Gap::Error,
            },
            overlap: match self.setting.overlap {
                cases::Overlap::Default => PRE_TRANSITION.overlap,
                cases::Overlap::Later => Overlap::Later,
                cases::Overlap::Both => Overlap::Both,
            },
            ..PRE_TRANSITION
        }
    }
}

pub fn instant(text: &str) -> i64 {
    let time = chrono::NaiveDateTime::parse_from_str(text, "%Y%m%dT%H%M%SZ");
    time.expect(text).and_utc().timestamp()
}

/// From the first supported instant to some time after the dates of a file, so that a rule
/// without an end has more than one item and not too many.
pub fn window(octets: &[u8]) -> (i64, i64) {
    const DAY: i64 = 86_400;
    let text = String::from_utf8_lossy(octets).to_ascii_uppercase();
    // How far the dates may be apart, and how long after them the window ends.
    let (apart, after) = match ["SECONDLY", "MINUTELY", "HOURLY"].map(|f| text.contains(f)) {
        [true, ..] => (0, 3_600),
        [_, true, _] => (0, 2 * DAY),
        [.., true] => (30 * DAY, 20 * DAY),
        _ => (2_000 * DAY, 800 * DAY),
    };
    let day = |digits: &str| {
        let day = chrono::NaiveDate::parse_from_str(digits, "%Y%m%d").ok()?;
        let end = day.and_hms_opt(23, 59, 59)?.and_utc().timestamp();
        // The year 0 is no date of the profile.
        (end > instant(cases::WHOLE.0)).then_some(end)
    };
    let dates = |line: &str| {
        let runs = line.split(|c: char| !c.is_ascii_digit());
        let runs = runs.filter(|run| run.len() == 8);
        runs.filter_map(day).collect::<Vec<_>>()
    };
    let named = ["DTSTART", "DTEND", "DUE", "RECURRENCE-ID", "RDATE"];
    let lines = text
        .lines()
        .filter(|line| named.iter().any(|name| line.starts_with(name)));
    let all: Vec<i64> = lines.flat_map(dates).collect();
    let first = all.first().copied().unwrap_or(1_700_000_000);
    let near = all
        .iter()
        .filter(|&&date| (0..=apart).contains(&(date - first)));
    let last = near.max().copied().unwrap_or(first);
    (
        instant(cases::WHOLE.0),
        (last + after).min(instant(cases::WHOLE.1)),
    )
}

// ---------------------------------------------------------------- an answer

/// A fault as `Class(Reason)`, or `Class()` where the profile gives the class alone, and its
/// line. The fault of a query has the line 0.
pub type Place = (String, usize);

/// Key, start and end.
pub type Item = (i64, i64, i64);

/// The number and the text of a content line.
pub type Lines = Vec<(usize, String)>;

/// The rows of a stream, or its fault.
pub type Answer = Result<Vec<Row>, Place>;

#[derive(Clone, Debug)]
pub struct Row {
    pub kind: Kind,
    pub uid: Option<String>,
    pub method: Option<String>,
    pub line: usize,
    /// What a caller reads of each component.
    pub lines: Vec<Option<Lines>>,
    /// The first fault that needs no zone and no policy: steps 1 and 2 of "Faults of a row".
    /// The reader can know a later one too.
    pub early: Option<Place>,
    /// The items that meet the window, in the order (start, key).
    pub gives: Result<Vec<Item>, Place>,
}

// ---------------------------------------------------------------- the model

pub fn name_of(fault: ical::Fault) -> String {
    use ical::Fault::{Invalid, Unsupported};
    match fault {
        Invalid(reason) => format!("Invalid({})", reason.unwrap_or_default()),
        Unsupported(reason) => format!("Unsupported({})", reason.unwrap_or_default()),
        other => format!("{other:?}"),
    }
}

pub fn said(error: ical::Error) -> Place {
    (name_of(error.fault), error.line)
}

/// A bundled zone. Each thread decodes one once.
pub fn bundled(name: &str) -> ical::Zone {
    thread_local!(static LOADED: RefCell<BTreeMap<String, ical::Zone>> = RefCell::default());
    let load = || ical::iana(name).expect("a bundled name");
    LOADED.with_borrow_mut(|loaded| loaded.entry(name.into()).or_insert_with(load).clone())
}

/// The items of a series of the model that meet a window, or the fault of the query.
pub fn listed(series: &ical::Series, (from, to): (i64, i64)) -> Result<Vec<Item>, Place> {
    // The model leaves the ends to its caller. `docs/engine.md`: "An item whose end is
    // outside the supported years fails the page with `OutOfRange`", unless a DST error
    // comes before the start of the item.
    let last = instant(cases::WHOLE.1);
    // The model searches the keys, and a range can move an instance before its key. So the
    // search goes on by the longest such way, and two days for the changes of the offset.
    // The overrides are items of every search.
    let listed = series.items(instant(cases::WHOLE.0)).unwrap_or_default();
    let back = listed.iter().map(|i| i.key - i.start).max();
    let back = back
        .filter(|&back| back > 0)
        .map_or(0, |back| back + 2 * 86_400);
    // The items that start up to an instant and meet the window.
    let met = |through: i64| -> Result<Vec<ical::Item>, ical::Fault> {
        let mut items = series.items(through + back)?;
        items.retain(|i| i.start <= through && (i.start >= from || i.end > from));
        Ok(items)
    };
    let beyond = |items: &[ical::Item]| items.iter().any(|i| i.end > last);
    let items = met(to - 1).map_err(|fault| {
        // The latest instant through which the model answers.
        let (mut good, mut bad) = (from - 1, to - 1);
        while bad - good > 1 {
            let middle = good + (bad - good) / 2;
            match met(middle) {
                Ok(_) => good = middle,
                Err(_) => bad = middle,
            }
        }
        match met(good) {
            Ok(items) if beyond(&items) => (name_of(ical::Fault::OutOfRange), 0),
            _ => (name_of(fault), 0),
        }
    })?;
    if beyond(&items) {
        return Err((name_of(ical::Fault::OutOfRange), 0));
    }
    Ok(items.iter().map(|i| (i.key, i.start, i.end)).collect())
}

pub fn model(octets: &[u8], given: &Given) -> Answer {
    let zones = |name: &str| given.model_zone(name);
    let projection = given.setting.projection.map(bundled);
    let context = ical::Context {
        zones: &zones,
        projection: projection.as_ref(),
        policy: given.model_policy(),
    };
    let items = |row: &ical::Row| listed(&row.compile(context).map_err(said)?, given.window);
    let row = |row: &ical::Row| Row {
        kind: match row.kind {
            ical::Kind::Event => Kind::Event,
            ical::Kind::ToDo => Kind::Todo,
            ical::Kind::Journal => Kind::Journal,
        },
        uid: row.uid.clone(),
        method: row.method.clone(),
        line: row.line,
        lines: row
            .components
            .iter()
            .map(|component| {
                let text = |line: &ical::Line| String::from_utf8(line.octets.clone()).unwrap();
                let lines = component.lines.as_ref()?.iter();
                Some(lines.map(|line| (line.number, text(line))).collect())
            })
            .collect(),
        early: row.check().err().map(said),
        gives: items(row),
    };
    let rows = ical::read_stream(octets).map_err(said)?;
    Ok(rows.iter().map(row).collect())
}

// ---------------------------------------------------------------- the reader

pub fn place_of(fault: &engine::Fault) -> Place {
    (format!("{:?}", fault.error()), fault.line())
}

fn at(second: i64) -> Instant {
    Instant::from_unix(second).expect("a supported instant")
}

/// The items of a series of the reader that meet a window, or the fault of the query.
pub fn found(series: &Series, window: (i64, i64)) -> Result<Vec<Item>, Place> {
    let asked = |error: Error| (format!("{error:?}"), 0);
    let limits = Limits {
        items: 65_536,
        work: 20_000_000,
    };
    let range = at(window.0)..at(window.1);
    let item = |t: Instant| t.unix_seconds();
    let mut items: Vec<Item> = Vec::new();
    let mut page = series.overlapping(range.clone(), limits).map_err(asked)?;
    loop {
        let found = page.items().iter();
        items.extend(found.map(|i| (item(i.key()), item(i.start()), item(i.end()))));
        let Some(last) = page.more() else { break };
        page = series
            .resume_overlapping(range.clone(), last, limits)
            .map_err(asked)?;
    }
    // Two more queries have to agree with this one.
    let mut starts: Vec<i64> = items.iter().map(|i| i.1).collect();
    starts.retain(|&start| start >= window.0);
    starts.dedup();
    let page = series.between(range, limits).map_err(asked)?;
    let found: Vec<i64> = page.items.iter().map(|&t| item(t)).collect();
    let all = starts.len().min(limits.items);
    assert_eq!(found, starts[..all], "starts");
    let next = series.next_at_or_after(at(window.0), limits.work);
    match (next, starts.first()) {
        (Ok(Next::At(next)), Some(&first)) => assert_eq!(item(next), first, "next"),
        (Ok(Next::At(next)), None) => assert!(next >= at(window.1), "next"),
        (Ok(_), None) => {}
        // Searched beyond the window.
        (Err(Error::MissingTime | Error::RepeatedTime | Error::BudgetExceeded), None) => {}
        (next, first) => panic!("next: {next:?} and not {first:?}"),
    }
    Ok(items)
}

pub fn reader(octets: &[u8], given: &Given) -> Answer {
    let zones = |event: &Event, name: &str| -> Result<Zone, Error> {
        if given.defined {
            let zone = event
                .defined_zone(name)
                .map_err(|fault| fault.error().clone())?;
            if let Some(zone) = zone {
                return Ok(zone);
            }
        }
        given.reader_zone(name)
    };
    let projection = given.setting.projection;
    let projection = projection.map(|name| IanaZones.zone(name).unwrap());
    let policy = given.reader_policy();
    let items = |event: &Event| {
        let zones = |name: &str| zones(event, name);
        let series = event.compile(&zones, projection.as_ref(), policy);
        found(&series.map_err(|fault| place_of(&fault))?, given.window)
    };
    let row = |event: Event| Row {
        kind: match event.kind() {
            engine::Kind::Event => Kind::Event,
            engine::Kind::Todo => Kind::Todo,
            engine::Kind::Journal => Kind::Journal,
            other => panic!("{other:?}"),
        },
        uid: event.uid().map(String::from),
        method: event.method().map(String::from),
        line: event.line(),
        lines: event
            .components()
            .map(|component| {
                let lines = component.lines()?;
                Some(
                    lines
                        .map(|line| (line.number(), line.text().into()))
                        .collect(),
                )
            })
            .collect(),
        early: event.fault().map(place_of),
        gives: items(&event),
    };
    let stream = Stream::read(octets).map_err(|fault| place_of(&fault))?;
    Ok(stream.events().map(row).collect())
}

// ---------------------------------------------------------------- comparing

/// Whether a fault of the reader is that of the model, which can have the class alone.
pub fn agrees(model: &Place, reader: &Place) -> bool {
    let class = |text: &str| text.split('(').next().map(String::from);
    let error = match model.0.ends_with("()") {
        true => class(&model.0) == class(&reader.0),
        false => model.0 == reader.0,
    };
    error && model.1 == reader.1
}

/// A difference that is known and decided. The class goes when the side at fault is
/// corrected, and its test in `ical.rs` fails then.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Known {
    /// `BYSECOND=60` in a master without DTSTART whose first date is a DATE. The rule is
    /// refused "except on a DATE start", and there is no start. The reader passes the rule.
    LeapWithoutStart,
    /// The reader still refuses a form that #241 accepts. Step 2 of it changes the reader
    /// and removes this with [`waits`]. The counts of these differences are pinned.
    WaitsForStep2Of241,
}

/// The property lines of every component of a row, by their number. The lines of the
/// components in it are left out.
fn components(octets: &[u8]) -> Vec<BTreeMap<usize, String>> {
    let mut out: Vec<BTreeMap<usize, String>> = Vec::new();
    let (mut depth, mut row) = (0, false);
    for line in ical::unfold(octets) {
        let text = String::from_utf8_lossy(&line.octets).to_string();
        // A line that is no UTF-8 is malformed, and neither begins nor ends a component.
        let upper = match std::str::from_utf8(&line.octets) {
            Ok(text) => text.to_ascii_uppercase(),
            Err(_) => String::new(),
        };
        if let Some(name) = upper.strip_prefix("BEGIN:") {
            if depth == 1 {
                row = ["VEVENT", "VTODO", "VJOURNAL"].contains(&name);
                if row {
                    out.push(BTreeMap::from([(line.number, String::new())]));
                }
            }
            depth += 1;
        } else if upper.starts_with("END:") {
            depth -= 1;
        } else if depth == 2 && row {
            let last = out.last_mut().expect("the component of the row");
            last.insert(line.number, text);
        }
    }
    out
}

/// Whether a component has its UID more than once and with one value. The reader makes it a
/// row of its own, so that the rows of the two sides differ.
fn repeats_its_uid(all: &[BTreeMap<usize, String>]) -> bool {
    all.iter().any(|lines| {
        let named = |line: &&String| {
            let name = line.split([':', ';']).next().unwrap_or_default();
            name.eq_ignore_ascii_case("UID")
        };
        let uids = lines.values().filter(named);
        let values = uids.filter_map(|line| line.split_once(':'));
        let values: Vec<_> = values.map(|value| ical::unescape_text(value.1)).collect();
        values.len() > 1 && values.iter().all(|value| *value == values[0])
    })
}

/// [`waits`] for the comparison of files with their own zones, by the octets of the file.
pub fn waits_in(octets: &[u8], fault: &Place) -> bool {
    waits(&components(octets), fault)
}

/// Whether a fault of the reader is one that #241 takes away, and the component has a form
/// that had it. What the model gives instead is not judged here: that is the work of the
/// written cases, which `ical.rs` gives to the model alone.
fn waits(all: &[BTreeMap<usize, String>], (fault, at): &Place) -> bool {
    let after = all.partition_point(|lines| lines.keys().next() <= Some(at));
    let Some(lines) = after.checked_sub(1).map(|place| &all[place]) else {
        return false;
    };
    let upper = |line: &String| line.to_ascii_uppercase();
    let named = |names: &[&str]| -> Vec<String> {
        let found = lines.values().map(upper);
        let named = |line: &String| names.contains(&line.split([':', ';']).next().unwrap());
        found.filter(named).collect()
    };
    let value = |line: &str| line.rsplit(':').next().unwrap_or_default().to_string();
    let own = lines.get(at).map(upper).unwrap_or_default();
    let own_name = own.split([':', ';']).next().unwrap_or_default();
    let ends = ["DTSTART", "DTEND", "DUE"];
    let until = |line: &String| line.contains("UNTIL=");
    match fault.as_str() {
        "Unsupported(MixedTimeBases)" => {
            let zoned = |line: &String| line.contains("TZID=") || line.ends_with('Z');
            named(&ends).iter().any(zoned)
        }
        "Invalid(EndNotLater)" => !named(&ends[1..]).is_empty(),
        "Invalid(ZeroLength)" => {
            let zero = |line: &String| !value(line).contains(|c: char| ('1'..='9').contains(&c));
            named(&["DURATION"]).iter().any(zero)
        }
        "Invalid(DurationSyntax)" => {
            let empty = |line: &String| line.split([',', ':']).any(|part| part.ends_with("DT"));
            named(&["DURATION", "RDATE"]).iter().any(empty)
        }
        "Invalid(UntilBeforeStart)" => named(&["RRULE"]).iter().any(until),
        "Invalid(UntilType)" => {
            let date = |line: &String| line.contains("DATE");
            named(&["RRULE"]).iter().any(until) && named(&["DTSTART"]).iter().any(date)
        }
        "Invalid(RulePart)" => named(&["RRULE"]).iter().any(|line| line.ends_with(';')),
        "Invalid(IcalUid)" => named(&["RECURRENCE-ID"]).is_empty(),
        "Invalid(IcalRepeated)" => ["UID", "STATUS", "SEQUENCE"].contains(&own_name),
        "Unsupported(ExpectedUtc)" => own_name == "DTSTAMP" && value(&own).is_empty(),
        _ => false,
    }
}

/// The content lines of the component that begins at a line, up to its end, without those of
/// the components in it.
fn component(octets: &[u8], begin: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0;
    for line in ical::unfold(octets) {
        let text = String::from_utf8_lossy(&line.octets).to_ascii_uppercase();
        match () {
            () if line.number < begin => {}
            () if text.starts_with("BEGIN:") => depth += 1,
            () if text.starts_with("END:") => depth -= 1,
            () if depth == 1 => out.push(text),
            () => {}
        }
        if line.number >= begin && depth == 0 {
            break;
        }
    }
    out
}

/// The class of the difference between two answers of one row, if both faults fit one.
fn known(
    octets: &[u8],
    all: &[BTreeMap<usize, String>],
    model: &Result<Vec<Item>, Place>,
    reader: &Place,
) -> Option<Known> {
    if waits(all, reader) {
        return Some(Known::WaitsForStep2Of241);
    }
    let lines = component(octets, reader.1);
    let any = |names: &[&str], has: &dyn Fn(&str) -> bool| {
        let named = |line: &&String| names.iter().any(|name| line.starts_with(name));
        lines.iter().filter(named).any(|line| has(line))
    };
    let model = model.as_ref().err().filter(|model| model.1 == reader.1)?;
    let date = any(&["DTSTART", "DTEND", "DUE", "RDATE", "EXDATE"], &|line| {
        line.contains("VALUE=DATE") || line.contains("VALUE=\"DATE\"")
    });
    match (model.0.as_str(), reader.0.as_str()) {
        ("Unsupported(LeapSecond)", "Invalid(MissingStart)")
            if date && !any(&["DTSTART"], &|_| true) =>
        {
            Some(Known::LeapWithoutStart)
        }
        _ => None,
    }
}

/// One difference of two answers.
#[derive(Clone, Debug)]
pub struct Difference {
    /// The BEGIN line of the row, or 0 for the stream.
    pub row: usize,
    pub known: Option<Known>,
    pub text: String,
}

/// Each difference of the two answers for a file. A row has one at most.
pub fn differences(octets: &[u8], model: &Answer, reader: &Answer) -> Vec<Difference> {
    let stream = |text: String| Difference {
        row: 0,
        known: None,
        text,
    };
    let (model, reader) = match (model, reader) {
        (Ok(model), Ok(reader)) => (model, reader),
        (Err(model), Err(reader)) if agrees(model, reader) => return vec![],
        (model, reader) => {
            let count = |answer: &Answer| answer.as_ref().map(Vec::len).map_err(Clone::clone);
            let (model, reader) = (count(model), count(reader));
            return vec![stream(format!("model {model:?}, reader {reader:?}"))];
        }
    };
    let mut out = Vec::new();
    // Read once for all rows, and only if two answers differ.
    let all = LazyCell::new(|| components(octets));
    let line = |rows: &[Row]| {
        rows.iter()
            .map(|r| (r.uid.clone(), r.line))
            .collect::<Vec<_>>()
    };
    if line(model) != line(reader) && repeats_its_uid(&all) {
        let known = Some(Known::WaitsForStep2Of241);
        let text = "a UID that is written twice".into();
        return vec![Difference {
            row: 0,
            known,
            text,
        }];
    }
    if model.len() != reader.len() {
        let (model, reader) = (model.len(), reader.len());
        out.push(stream(format!("model {model} rows, reader {reader}")));
    }
    for (model, reader) in model.iter().zip(reader) {
        let head = |row: &Row| (row.kind, row.uid.clone(), row.method.clone(), row.line);
        let mut differ = |known, sides: &dyn std::fmt::Debug| {
            out.push(Difference {
                row: model.line,
                known,
                text: format!("model and reader {sides:?}"),
            });
        };
        if head(model) != head(reader) {
            differ(None, &(head(model), head(reader)));
            continue;
        }
        if model.lines != reader.lines {
            differ(None, &(&model.lines, &reader.lines));
            continue;
        }
        let gives = match (&model.gives, &reader.gives) {
            (Err(model), Err(reader)) => agrees(model, reader),
            (model, reader) => model == reader,
        };
        if !gives {
            let fault = reader.gives.as_ref().err();
            let known = fault.and_then(|fault| known(octets, &all, &model.gives, fault));
            differ(known, &(&model.gives, &reader.gives));
            continue;
        }
        let early = match (&model.early, &reader.early) {
            (Some(model), Some(reader)) => agrees(model, reader),
            (Some(_), None) => false,
            (None, early) => early.is_none() || reader.gives.as_ref().err() == early.as_ref(),
        };
        if !early {
            differ(None, &("early", &model.early, &reader.early));
        }
    }
    out
}

/// Runs each input on some core, and returns the results in the order of the inputs.
pub fn on_every_core<I: Sync, T: Send>(inputs: &[I], run: impl Fn(&I) -> T + Sync) -> Vec<T> {
    let next = AtomicUsize::new(0);
    let work = || {
        let mut done = Vec::new();
        while let Some((place, input)) = {
            let place = next.fetch_add(1, Ordering::Relaxed);
            inputs.get(place).map(|input| (place, input))
        } {
            done.push((place, run(input)));
        }
        done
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
