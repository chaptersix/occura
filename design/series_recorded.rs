//! What ical-rs, ical4j, ical.js and libical returned for a series, against the items that
//! `docs/rfc5545.md` gives it.
//!
//! The items are those of the model, and the evaluator is asked for them too. Each
//! library's answer then is that list, or the list that a few [habits](Habit) of the
//! library make of the same input, to the second. An answer that no habits give is pinned
//! by its name. Find its cause in the lines and in the library, and what the profile says
//! of it. Don't give a habit a wider meaning.
//!
//! The recorders and the form of a line are described in `comparisons/ical/README.md`.
//! Of ical.js only the lines with zones are compared: without them a time with a TZID is a
//! reading and no instant.
#[allow(dead_code)]
mod series_reference;

use serde_json::Value;
use series_reference::{self as model, Asked, Fault, Length, Zone, DAY};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

const ROOT: &str = env!("CARGO_MANIFEST_DIR");
const SETS: [&str; 3] = ["cases", "generated", "irregular"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Library {
    IcalRs,
    Ical4j,
    IcalJs,
    Libical,
}
use Library::*;

const LIBRARIES: [(&str, Library); 4] = [
    ("ical-rs-0.7.3", IcalRs),
    ("ical4j-4.5.2", Ical4j),
    ("icaljs-2.2.1", IcalJs),
    ("libical-4.0.9", Libical),
];

const FORM: &str = "%Y%m%dT%H%M%S";

/// A value without a zone as seconds of its reading, or an instant.
fn seconds(text: &str) -> i64 {
    let text = text.trim_start_matches('+').trim_end_matches('Z');
    let time = match text.len() {
        8 => format!("{text}T000000"),
        _ => text.to_string(),
    };
    let time = chrono::NaiveDateTime::parse_from_str(&time, FORM);
    // A year of five digits.
    time.map_or(i64::MAX, |time| time.and_utc().timestamp())
}

fn shown(t: i64) -> String {
    let time = chrono::DateTime::from_timestamp(t, 0).unwrap();
    time.format("%Y%m%dT%H%M%SZ").to_string()
}

fn zone(name: &str) -> Rc<Zone> {
    thread_local!(static LOADED: RefCell<BTreeMap<String, Rc<Zone>>> = RefCell::default());
    LOADED.with_borrow_mut(|loaded| {
        let zone = loaded.entry(name.into());
        zone.or_insert_with(|| Rc::new(Zone::load(name))).clone()
    })
}

// ---------------------------------------------------------------- the input

/// A series as the recorders were given it.
#[derive(Clone, Debug, Default, PartialEq)]
struct Input {
    master: Option<String>,
    cancelled: bool,
    overrides: Vec<String>,
}

struct Line {
    name: String,
    zone: String,
    input: Input,
    /// The zones that a DTSTART or DTEND names besides.
    others: Vec<Zone>,
    attached: Option<(i64, i64)>,
    window: (i64, i64),
    value: Value,
}

fn lines(library: &str, set: &str) -> Vec<Line> {
    let path = format!("{ROOT}/results/ical-series-{library}-{set}.jsonl");
    let text = std::fs::read_to_string(&path).expect(&path);
    let line = |line: &str| {
        let value: Value = serde_json::from_str(line).expect("a line of JSON");
        let text = |name: &str| value[name].as_str().map(String::from);
        let mut master = text("master");
        let mut cancelled = false;
        if let Some(own) = &mut master {
            if let Some(kept) = own.strip_suffix("\nSTATUS:CANCELLED") {
                (cancelled, *own) = (true, kept.to_string());
            }
        }
        let listed = value["overrides"].as_array();
        let overrides = match listed {
            Some(all) => all.iter().map(|o| o.as_str().unwrap().into()).collect(),
            // Made by a rule, and more than are compared.
            None => {
                let count = value["generated_overrides"]["count"].as_u64();
                assert!(count.unwrap() > FEW as u64);
                vec![String::new(); FEW + 1]
            }
        };
        let window = &value["window"];
        let window = [0, 1].map(|at| seconds(window[at].as_str().unwrap()));
        let attached = value["attached"].as_array();
        let named = overrides
            .iter()
            .flat_map(|text| text.split("TZID=").skip(1));
        let named: BTreeSet<&str> = named
            .filter_map(|rest| rest.split([':', ';']).next())
            .collect();
        let named = named
            .into_iter()
            .filter(|name| jiff_tzdb::get(name).is_some());
        let others = named.map(|name| (*zone(name)).clone()).collect();
        Line {
            others,
            name: text("case").unwrap(),
            zone: text("zone").unwrap(),
            input: Input {
                master,
                cancelled,
                overrides,
            },
            attached: attached.map(|of| (of[0].as_i64().unwrap(), of[1].as_i64().unwrap())),
            window: (window[0], window[1]),
            value,
        }
    };
    let lines = text.lines().map(line);
    let used = |line: &Line| !(library.starts_with("icaljs") && line.value["zone_data"] == "none");
    lines.filter(used).collect()
}

// ---------------------------------------------------------------- answers

/// A key, if the library gives one, a start and an end.
type Item = (Option<i64>, i64, i64);
/// The start that ical.js leaves out.
const NONE: i64 = i64::MIN;
/// As many as a recorder writes.
const MOST: usize = 100;
/// Series with more overrides are not compared: the habits take them one by one.
const FEW: usize = 50;

impl Line {
    fn series(
        &self,
        input: &Input,
        zone: &Zone,
        policy: model::Policy,
    ) -> Result<model::Series, Fault> {
        let master = input.master.as_ref().map(|text| model::Master {
            fragment: text.clone(),
            attached: self.attached.map(|(days, secs)| Length::new(days, secs)),
            cancelled: input.cancelled,
        });
        let read = |text: &String| model::Override::read(text);
        let overrides: Result<Vec<_>, _> = input.overrides.iter().map(read).collect();
        model::Series::build_with(master, &overrides?, zone, &self.others, policy)
    }

    /// The items of an input in the window.
    fn items(&self, input: &Input, zone: &Zone, policy: model::Policy) -> Asked<Vec<Item>> {
        self.within(input, zone, policy, self.window, MOST)
    }

    fn within(
        &self,
        input: &Input,
        zone: &Zone,
        policy: model::Policy,
        (from, to): (i64, i64),
        most: usize,
    ) -> Asked<Vec<Item>> {
        let series = self
            .series(input, zone, policy)
            .map_err(|fault| vec![fault])?;
        let page = series.overlapping(model::Window::whole(from, to), None, most)?;
        let item = |i: &model::Item| (Some(i.key), i.start, i.end);
        Ok(page.items.iter().map(item).collect())
    }

    /// What the library returned, or the word for having no answer.
    fn theirs(&self) -> Result<Vec<Item>, String> {
        let status = self.value["status"].as_str().unwrap();
        if status != "answered" {
            return Err(status.into());
        }
        let time = |value: &Value| {
            let text = value.as_str()?;
            Some(match text.ends_with('Z') {
                true => seconds(text),
                false => zone(&self.zone).one(seconds(text), model::PRE_TRANSITION),
            })
        };
        let all = self.value["occurrences"].as_array().unwrap().iter();
        let item = |of: &Value| {
            let (start, end) = (time(&of[1]), time(&of[2]));
            (time(&of[0]), start.unwrap_or(NONE), end.unwrap_or(NONE))
        };
        Ok(all.map(item).collect())
    }
}

/// What each of two lists has and the other has not. An item without a key is every item
/// with its start and end.
fn apart(theirs: &[Item], ours: &[Item]) -> (Vec<Item>, Vec<Item>) {
    let (mut left, mut rest) = (Vec::new(), ours.to_vec());
    let mut sorted = theirs.to_vec();
    sorted.sort_by_key(|item| item.0.is_none());
    for item in sorted {
        let same = |one: &Item| {
            (one.1, one.2) == (item.1, item.2) && (item.0.is_none() || item.0 == one.0)
        };
        match rest.iter().position(same) {
            Some(at) => drop(rest.remove(at)),
            None => left.push(item),
        }
    }
    (left, rest)
}

fn same(theirs: &[Item], ours: &[Item]) -> bool {
    theirs.len() == ours.len() && apart(theirs, ours).0.is_empty()
}

// ---------------------------------------------------------------- habits

/// What a library does in another way than the profile. The numbers are the rows of the
/// table "Decisions on overrides" of `docs/rfc5545.md` that it departs from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Habit {
    /// STATUS:CANCELLED has no effect (14, 15, 16).
    CancelledStands,
    /// An override without a DTSTART is ignored (4).
    StartlessIgnored,
    /// An override without a DTSTART removes its instance and stands nowhere (4).
    StartlessRemoves,
    /// An override with a DTEND and no DTSTART has no start (4).
    StartMissing,
    /// An override whose key an EXDATE removes does not stand (8). A range still applies.
    ExdateWins,
    /// An override whose key is no instance does not stand (5). A range still applies.
    /// The way in which the recorder walks through ical.js.
    UnmatchedDropped,
    /// Of two overrides with one key the last given counts (9).
    LastGiven,
    /// The overrides are taken one after the other. Each removes what starts at its key
    /// then, a moved override too, and stands itself (2, 9).
    OneByOne,
    /// A range is a single override (11, 12, 13, 16).
    RangeOfOne,
    /// If a range has a DTSTART in UTC, the shift is added to the reading of a later
    /// instance, and the sum is taken for UTC (11).
    UtcShift,
    /// No override is applied. The lines hold the instances of the master.
    NoOverrides,
    /// Without a master the reading of a key is taken for UTC.
    KeyAsUtc,
    /// An instance in a gap is left out and not counted.
    GapsSkipped,
    /// Dates and floating times are never instants, so a missing one stands. In ical.js
    /// zoned times aren't either: a length is added to the reading, and a reading in a
    /// gap or an overlap has the offset after the change.
    Readings,
    /// The end is taken as a reading again, so that one in an overlap is in the first
    /// pass.
    EndAsReading,
    /// The TZID of an RDATE is lost, and its value is in UTC.
    DatesInUtc,
}
use Habit::*;

impl Library {
    fn habits(self) -> &'static [Habit] {
        match self {
            IcalRs => &[
                CancelledStands,
                StartlessIgnored,
                ExdateWins,
                KeyAsUtc,
                GapsSkipped,
                Readings,
            ],
            Ical4j => &[
                CancelledStands,
                StartlessRemoves,
                RangeOfOne,
                OneByOne,
                GapsSkipped,
                Readings,
            ],
            IcalJs => &[
                CancelledStands,
                StartMissing,
                ExdateWins,
                UnmatchedDropped,
                LastGiven,
                UtcShift,
                Readings,
            ],
            Libical => &[
                CancelledStands,
                NoOverrides,
                Readings,
                EndAsReading,
                DatesInUtc,
            ],
        }
    }
}

/// The policy of §3.3.5. No library has another, so the policy of a case has no part.
const DEFAULT: model::Policy = model::PRE_TRANSITION;
const CANCELLED: &str = "STATUS:CANCELLED";
const UTC_FORM: usize = "20240101T000000Z".len();

fn without(text: &str, gone: impl Fn(&str) -> bool) -> String {
    let kept: Vec<&str> = text.lines().filter(|line| !gone(line)).collect();
    kept.join("\n")
}

/// Whether a line is of a property.
fn of(line: &str, name: &str) -> bool {
    line.split([':', ';']).next() == Some(name)
}

fn has_property(text: &str, name: &str) -> bool {
    text.lines().any(|line| of(line, name))
}

fn in_utc(value: &str) -> bool {
    value.len() == UTC_FORM && value.ends_with('Z')
}

fn reading(label: i64) -> String {
    shown(label).trim_end_matches('Z').into()
}

/// Every TZID gone, and every value in UTC as a reading of the zone.
fn readings(text: &str, zone: &Zone) -> String {
    let local = |value: &str| {
        let at = seconds(value);
        reading(at + zone.offset(at))
    };
    let part = |part: &str| match part.split_once('=') {
        Some(("UNTIL", value)) if in_utc(value) => format!("UNTIL={}", local(value)),
        _ if in_utc(part) => local(part),
        _ => part.to_string(),
    };
    let line = |line: &str| {
        let (head, value) = line.split_once(':').expect("a value");
        let head = head.split(';').filter(|part| !part.starts_with("TZID="));
        let between = if of(line, "RRULE") { ';' } else { ',' };
        let values: Vec<String> = value.split(between).map(part).collect();
        let head: Vec<&str> = head.collect();
        format!("{}:{}", head.join(";"), values.join(&between.to_string()))
    };
    let lines: Vec<String> = text.lines().map(line).collect();
    lines.join("\n")
}

impl Line {
    /// The instant that an override names.
    fn key(&self, text: &str) -> Asked<i64> {
        let own = without(text, |line| !of(line, "RECURRENCE-ID"));
        let input = Input {
            overrides: vec![own],
            ..Input::default()
        };
        let series = self.series(&input, &zone(&self.zone), DEFAULT);
        Ok(series.map_err(|fault| vec![fault])?.items(model::LAST)[0].key)
    }

    /// Whether the master has an instance at an instant, and whether it has one without
    /// its EXDATE.
    fn named(&self, input: &Input, key: i64) -> Asked<[bool; 2]> {
        let has = |master| {
            let input = Input {
                master,
                ..Input::default()
            };
            let series = self.series(&input, &zone(&self.zone), DEFAULT);
            series.map_err(|fault| vec![fault])?.matches(key)
        };
        let all = |text: &String| without(text, |line| of(line, "EXDATE"));
        Ok([
            has(input.master.clone())?,
            has(input.master.as_ref().map(all))?,
        ])
    }

    /// What a library with these habits returns.
    fn answer(&self, library: Library, habits: &[Habit]) -> Asked<Vec<Item>> {
        let has = |habit| habits.contains(&habit);
        let own = zone(&self.zone);
        let mut input = self.input.clone();
        if has(NoOverrides) {
            input.overrides.clear();
        }
        if has(StartlessIgnored) {
            input.overrides.retain(|text| has_property(text, "DTSTART"));
        }
        if has(CancelledStands) {
            input.cancelled = false;
        }
        for text in &mut input.overrides {
            if has(CancelledStands) {
                *text = without(text, |line| line == CANCELLED);
            }
            if has(RangeOfOne) {
                *text = text.replace(";RANGE=THISANDFUTURE", "");
            }
            if has(StartlessRemoves) && !has_property(text, "DTSTART") {
                *text = format!("{}\n{CANCELLED}", without(text, |line| line == CANCELLED));
            }
            if has(LastGiven) {
                *text = without(text, |line| of(line, "SEQUENCE") || of(line, "DTSTAMP"));
            }
        }
        if let Some(master) = &mut input.master {
            if has(DatesInUtc) {
                let zoned = format!("RDATE;TZID={}:", self.zone);
                let local = |value: &str| {
                    let at = seconds(value);
                    reading(at + own.offset(at))
                };
                let line = |line: &str| match line.strip_prefix(&zoned) {
                    Some(values) => {
                        let values: Vec<String> = values.split(',').map(local).collect();
                        format!("{zoned}{}", values.join(","))
                    }
                    None => line.to_string(),
                };
                *master = master.lines().map(line).collect::<Vec<_>>().join("\n");
            }
        }
        if has(GapsSkipped) && self.zoned() {
            self.skip_gaps(&mut input)?;
        }
        let read = |input: &Input| match library == IcalJs || !self.zoned() {
            true if has(Readings) => self.by_readings(library, input),
            _ => self.items(input, &own, DEFAULT),
        };
        /// Only the item that an override itself is.
        fn itself(items: Vec<Item>, key: i64) -> impl Iterator<Item = Item> {
            items.into_iter().filter(move |item| item.0 == Some(key))
        }
        let mut items = Vec::new();
        if has(OneByOne) {
            let with = |overrides| Input {
                overrides,
                ..input.clone()
            };
            items = read(&with(vec![]))?;
            for text in &input.overrides {
                let key = self.key(text)?;
                items.retain(|item| item.1 != key);
                items.extend(itself(read(&with(vec![text.clone()]))?, key));
            }
        } else if has(UtcShift) {
            let wide = (self.window.0 - 2 * DAY, self.window.1 + 2 * DAY);
            items = self.within(&input, &own, DEFAULT, wide, 2 * MOST)?;
            for text in &input.overrides {
                let key = self.key(text)?;
                let utc = |line: &str| of(line, "DTSTART") && line.ends_with('Z');
                if !text.contains("RANGE=") || !text.lines().any(utc) {
                    continue;
                }
                let start = seconds(
                    text.lines()
                        .find(|line| utc(line))
                        .unwrap()
                        .split_once(':')
                        .unwrap()
                        .1,
                );
                for item in &mut items {
                    // No case has an override after such a range.
                    let at = item.0.unwrap();
                    if at > key {
                        let moved = at + own.offset(at) + start - key;
                        (item.1, item.2) = (moved, moved + item.2 - item.1);
                    }
                }
            }
            items.retain(|item| self.meets(item));
        } else {
            items.extend(read(&input)?);
        }
        for text in &input.overrides {
            let key = self.key(text)?;
            if has(ExdateWins) || has(UnmatchedDropped) {
                let [now, before] = self.named(&input, key)?;
                if has(ExdateWins) && before && !now || has(UnmatchedDropped) && !before {
                    items.retain(|item| item.0 != Some(key));
                }
            }
            if has(StartMissing) && has_property(text, "DTEND") && !has_property(text, "DTSTART") {
                for item in items.iter_mut().filter(|item| item.0 == Some(key)) {
                    item.1 = NONE;
                }
            }
        }
        for item in &mut items {
            if has(KeyAsUtc) && input.master.is_none() {
                item.0 = item.0.map(|key| key + own.offset(key));
            }
            if has(EndAsReading) && self.zoned() {
                item.2 = own.one(item.2 + own.offset(item.2), DEFAULT);
            }
        }
        items.sort_by_key(|item| (item.1, item.0));
        items.truncate(MOST);
        Ok(items)
    }

    /// Leave out each label of the rule that is in a gap, and count one more for it.
    fn skip_gaps(&self, input: &mut Input) -> Asked<()> {
        let own = zone(&self.zone);
        let Some(master) = &mut input.master else {
            return Ok(());
        };
        let rule = |line: &str| of(line, "DTSTART") || of(line, "RRULE");
        let mut skipped: Vec<i64> = Vec::new();
        loop {
            let alone = Input {
                master: Some(readings(&without(master, |line| !rule(line)), &own)),
                ..Input::default()
            };
            let series = self.series(&alone, &Zone::utc(), DEFAULT);
            let series = series.map_err(|fault| vec![fault])?;
            let labels = series.items(self.window.1 + DAY).into_iter();
            let gone = |&label: &i64| {
                let at = own.one(label, DEFAULT);
                at + own.offset(at) != label && !skipped.contains(&label)
            };
            // A DTSTART in a gap stays.
            let Some(new) = labels.skip(1).map(|item| item.start).find(gone) else {
                break;
            };
            skipped.push(new);
            let count = master.split_once("COUNT=").map(|(_, rest)| rest);
            let count = count.and_then(|rest| rest.split([';', '\n']).next());
            if let Some(n) = count.and_then(|n| n.parse::<usize>().ok()) {
                *master = master.replace(&format!("COUNT={n}"), &format!("COUNT={}", n + 1));
            }
        }
        for label in skipped {
            // By the hour, the instant is also that of the next label. An override with
            // this key takes the place of the instance.
            let hourly = ["HOURLY", "MINUTELY"].iter().any(|by| master.contains(by));
            let key = own.one(label, DEFAULT);
            let named = input.overrides.iter().any(|text| self.key(text) == Ok(key));
            if !hourly && !named {
                let line = format!("\nEXDATE;TZID={}:{}", self.zone, reading(label));
                master.push_str(&line);
            }
        }
        Ok(())
    }

    fn zoned(&self) -> bool {
        let first = self.input.master.as_ref().or(self.input.overrides.first());
        let line = first.and_then(|text| text.lines().next()).unwrap_or("");
        line.contains("TZID=") || line.ends_with('Z')
    }

    /// The items of the series of clock readings, each then an instant of the zone.
    fn by_readings(&self, library: Library, input: &Input) -> Asked<Vec<Item>> {
        let own = zone(&self.zone);
        let read = |text: &String| readings(text, &own);
        let local = Input {
            master: input.master.as_ref().map(read),
            cancelled: input.cancelled,
            overrides: input.overrides.iter().map(read).collect(),
        };
        let after = model::Policy {
            gap: model::Gap::Backward,
            fold: model::Fold::Later,
        };
        let policy = if library == IcalJs { after } else { DEFAULT };
        let series = self.series(&local, &Zone::utc(), DEFAULT);
        let window = model::Window::whole(self.window.0 - 2 * DAY, self.window.1 + 2 * DAY);
        let series = series.map_err(|fault| vec![fault])?;
        let page = series.overlapping(window, None, 2 * MOST)?;
        let at = |label| own.one(label, policy);
        let items = page
            .items
            .iter()
            .map(|i| (Some(at(i.key)), at(i.start), at(i.end)));
        Ok(items.filter(|item| self.meets(item)).collect())
    }

    /// Whether an item is in the window.
    fn meets(&self, &(_, start, end): &Item) -> bool {
        let (from, to) = self.window;
        start < to && (end > from || start == end && start >= from)
    }

    /// The fewest habits of a library that give its answer.
    fn explained(&self, library: Library, theirs: &[Item]) -> Option<Vec<Habit>> {
        let all = library.habits();
        let mut sets: Vec<u32> = (0..1 << all.len()).collect();
        sets.sort_by_key(|set| set.count_ones());
        sets.into_iter().find_map(|set| {
            let habits = all.iter().enumerate().filter(|(at, _)| set >> at & 1 == 1);
            let habits: Vec<Habit> = habits.map(|(_, habit)| *habit).collect();
            let ours = self.answer(library, &habits).ok()?;
            same(theirs, &ours).then_some(habits)
        })
    }
}

// ---------------------------------------------------------------- the comparison

fn written(items: &[Item]) -> String {
    let short = |t: i64| match t {
        NONE => "none".into(),
        // A year of five digits.
        i64::MAX => "late".into(),
        t => reading(t).replace('T', "/"),
    };
    let item = |i: &Item| {
        let key = i.0.map_or("-".into(), short);
        format!("{key} {} {}", short(i.1), short(i.2))
    };
    let items: Vec<String> = items.iter().map(item).collect();
    items.join(", ")
}

/// What became of a line.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Class {
    By(Vec<Habit>),
    /// No habits give the answer. Its test pins both.
    Otherwise,
    /// Not compared.
    Not(String),
}

impl Line {
    /// What the profile gives for the input of a line.
    fn ours(&self) -> Result<Vec<Item>, String> {
        let items = self.items(&self.input, &zone(&self.zone), DEFAULT);
        items.map_err(|faults| format!("{:?}", faults[0]))
    }

    fn class(&self, library: Library) -> Class {
        if self.input.overrides.len() > FEW {
            return Class::Not("many overrides".into());
        }
        let theirs = match self.theirs() {
            Ok(theirs) => theirs,
            Err(word) => return Class::Not(word),
        };
        if let Err(fault) = self.ours() {
            return Class::Not(fault);
        }
        match self.explained(library, &theirs) {
            Some(habits) => Class::By(habits),
            None => Class::Otherwise,
        }
    }
}

impl std::fmt::Display for Class {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Class::By(habits) if habits.is_empty() => write!(f, "as the profile"),
            Class::By(habits) => {
                let names: Vec<String> = habits.iter().map(|h| format!("{h:?}")).collect();
                write!(f, "{}", names.join(" + "))
            }
            Class::Otherwise => write!(f, "otherwise"),
            Class::Not(why) => write!(f, "not compared: {why}"),
        }
    }
}

/// Compare with a pinned text, line by line. A line that starts with `#` is a comment.
fn pinned(what: &str, found: &[String], expected: &str) {
    let words = |line: &str| line.split_whitespace().collect::<Vec<_>>().join(" ");
    let expected = expected.lines().map(words);
    let expected = expected.filter(|line| !line.is_empty() && !line.starts_with('#'));
    let expected: Vec<String> = expected.collect();
    let found: Vec<String> = found.iter().map(|line| words(line)).collect();
    let new = found.iter().filter(|line| !expected.contains(line));
    let gone = expected.iter().filter(|line| !found.contains(line));
    let (new, gone): (Vec<_>, Vec<_>) = (new.collect(), gone.collect());
    if new.is_empty() && gone.is_empty() && found.len() == expected.len() {
        return;
    }
    let list = |lines: &[&String]| {
        lines
            .iter()
            .map(|l| format!("\n    {l}"))
            .collect::<String>()
    };
    panic!(
        "{what}\n  found and not pinned:{}\n  pinned and not found:{}",
        list(&new),
        list(&gone)
    );
}

/// An answer with a planted fault is not the one that the habits of its class give, so the
/// pinned counts notice it.
fn planted_faults_are_found(line: &Line, library: Library, habits: &[Habit]) {
    let theirs = line.theirs().unwrap();
    let explained = line.answer(library, habits).unwrap();
    assert!(same(&theirs, &explained));
    let Some(&first) = theirs.first() else { return };
    let (key, start, end) = first;
    let mut planted = [theirs.clone(), theirs.clone(), theirs.clone(), theirs];
    planted[0].remove(0);
    planted[1].push(first);
    planted[2][0] = (key, start, end + 1);
    planted[3][0] = (Some(key.unwrap_or(start) + 1), start, end);
    for (at, planted) in planted.iter().enumerate() {
        let found = !same(planted, &explained);
        assert!(found, "{library:?} {} fault {at}", line.name);
    }
}

/// Every line of a library: how many there are of each class, and what the profile and the
/// library have that the other has not, in one example of each habit and in every line that
/// no habits explain.
fn compare(library: Library, counts: &str, both: &str) {
    let name = LIBRARIES.iter().find(|(_, l)| *l == library).unwrap().0;
    let (mut found, mut rest) = (Vec::new(), Vec::new());
    let mut seen: Vec<Habit> = Vec::new();
    for set in SETS {
        let mut classes: BTreeMap<Class, usize> = BTreeMap::new();
        for line in lines(name, set) {
            let class = line.class(library);
            let label = match &class {
                Class::Otherwise => Some("otherwise".into()),
                Class::By(habits) => {
                    let new = habits.iter().any(|habit| !seen.contains(habit));
                    seen.extend(habits);
                    new.then(|| class.to_string())
                }
                Class::Not(_) => None,
            };
            if let Some(label) = label {
                let (theirs, ours) = apart(&line.theirs().unwrap(), &line.ours().unwrap());
                let short = |items: Vec<Item>| match items.len() {
                    0 => "nothing".into(),
                    1..=4 => written(&items),
                    n => format!("{} and {} more", written(&items[..2]), n - 2),
                };
                let (ours, theirs) = (short(ours), short(theirs));
                rest.push(format!("{label}, {}: {ours} | {theirs}", line.name));
            }
            if let (Class::By(habits), false) = (&class, classes.contains_key(&class)) {
                planted_faults_are_found(&line, library, habits);
            }
            *classes.entry(class).or_default() += 1;
        }
        found.extend(
            classes
                .iter()
                .map(|(class, n)| format!("{set} {n} {class}")),
        );
    }
    assert!(library.habits().iter().all(|habit| seen.contains(habit)));
    pinned(&format!("{name}, the counts"), &found, counts);
    pinned(&format!("{name}, the answers"), &rest, both);
}

#[test]
fn ical_rs() {
    compare(
        IcalRs,
        "
        cases 172 as the profile
        cases 38 CancelledStands
        cases 1 CancelledStands + StartlessIgnored
        cases 1 CancelledStands + StartlessIgnored + GapsSkipped
        cases 1 CancelledStands + StartlessIgnored + KeyAsUtc
        cases 2 CancelledStands + GapsSkipped
        cases 1 CancelledStands + Readings
        cases 26 StartlessIgnored
        cases 1 StartlessIgnored + GapsSkipped
        cases 3 ExdateWins
        cases 2 KeyAsUtc
        cases 19 GapsSkipped
        cases 1 Readings
        cases 9 otherwise
        cases 21 not compared: Invalid
        cases 1 not compared: Master(Unsynchronized)
        cases 2 not compared: MissingZone
        cases 12 not compared: MixedTimeBases
        cases 1 not compared: NotModelled
        cases 9 not compared: OutOfRange
        cases 3 not compared: Parameter
        cases 6 not compared: Property
        cases 2 not compared: RangeOrPageSize
        cases 1 not compared: inexpressible
        cases 7 not compared: many overrides
        generated 200 as the profile
        irregular 256 as the profile
        irregular 60 CancelledStands
        irregular 20 ExdateWins
        irregular 15 KeyAsUtc
        irregular 8 GapsSkipped
        irregular 1 otherwise
    ",
        "
        CancelledStands + Readings, date-key-of-a-missing-date: nothing | 19930821/120000 \
          19930821/120000 19930821/120000, 19930821/120000 19930821/120000 19930822/120000
        GapsSkipped, key-missing-skip: nothing | 20240402/001500 20240402/001500 \
          20240402/003500
        StartlessIgnored, end-alone: 20240309/220000 20240309/220000 20240310/000000 | \
          20240309/220000 20240309/220000 20240309/224000
        ExdateWins, exdate-leaves-the-override: 20240813/070000 20240813/121000 \
          20240813/130000 | nothing
        KeyAsUtc, no-master: 20240815/070000 20240812/060000 20240812/061500, 20240813/070000 \
          20240813/121000 20240813/130000 | 20240813/090000 20240813/121000 20240813/130000, \
          20240815/090000 20240812/060000 20240812/061500
        # The key in UTC is taken for the one instance of that reading.
        otherwise, utc-key-names-the-second-pass: 20241027/002000 20241027/002000 \
          20241027/003500, 20241027/012000 20241027/040000 20241027/041500 | 20241027/002000 \
          20241027/040000 20241027/041500
        # The window is one of the case's zone, and the library reads a date in UTC.
        otherwise, end-alone-on-a-missing-date: 19930821/120000 19930821/120000 \
          19930824/120000 | 19930821/120000 19930821/120000 19930821/120000
        # Without SEQUENCE and with equal stamps the first override counts.
        otherwise, last-one-given: 20240212/140000 20240212/170000 20240212/180000 | \
          20240212/140000 20240212/160000 20240212/170000
        # The key in UTC is taken for the one instance of that reading.
        otherwise, range-from-the-second-pass: 20241027/002000 20241027/002000 \
          20241027/003500, 20241027/012000 20241027/032000 20241027/033500 | 20241027/002000 \
          20241027/032000 20241027/033500
        # The shift is measured from the written key and not from the instance.
        otherwise, key-in-a-gap: 20240401/001500 20240401/020000 20240401/022000 | \
          20240401/001500 20240401/030000 20240401/032000, 20240402/001500 20240402/030000 \
          20240402/032000
        # The shift is measured to the written start and not to its instant.
        otherwise, new-start-in-a-gap: 20240401/070000 20240401/011500 20240401/013500 | \
          20240401/070000 20240401/001500 20240401/003500
        # The days of a length from a start in UTC are 24 hours each.
        otherwise, utc-start-counts-days-in-the-zone: 20240309/220000 20240309/233000 \
          20240310/223000 | 20240309/220000 20240309/233000 20240310/233000
        # The override without a start is ignored. No other value names Berlin, so the profile has
        # no zone for the rest, and the habit has no answer.
        otherwise, no-master-key-before-start: 20240406/080000 20240406/080000 \
          20240406/080000 | nothing
        # The dates of a cancelled override are read.
        otherwise, cancelled-dates-are-not-read: nothing | 20240813/070000 20240812/230000 \
          20240813/130000
        # As for `key-in-a-gap`.
        otherwise, irregular-range-across-change-010: 20080331/003000 20080331/013000 \
          20080331/033000, 20080401/003000 20080401/013000 20080401/033000 | 20080331/003000 \
          20080331/023000 20080331/043000, 20080401/003000 20080401/023000 20080401/043000, \
          20080402/003000 20080402/023000 20080402/043000
    ",
    );
}

#[test]
fn ical4j() {
    compare(
        Ical4j,
        "
        cases 131 as the profile
        cases 5 CancelledStands
        cases 3 CancelledStands + StartlessRemoves
        cases 1 CancelledStands + StartlessRemoves + RangeOfOne
        cases 22 StartlessRemoves
        cases 3 StartlessRemoves + RangeOfOne
        cases 11 OneByOne
        cases 92 RangeOfOne
        cases 2 RangeOfOne + GapsSkipped
        cases 1 RangeOfOne + Readings
        cases 1 GapsSkipped
        cases 4 otherwise
        cases 14 not compared: Invalid
        cases 2 not compared: MissingZone
        cases 12 not compared: MixedTimeBases
        cases 1 not compared: NotModelled
        cases 9 not compared: OutOfRange
        cases 3 not compared: Parameter
        cases 6 not compared: Property
        cases 2 not compared: RangeOrPageSize
        cases 1 not compared: inexpressible
        cases 7 not compared: many overrides
        cases 9 not compared: refused
        generated 138 as the profile
        generated 12 OneByOne
        generated 50 RangeOfOne
        irregular 171 as the profile
        irregular 20 CancelledStands
        irregular 20 StartlessRemoves
        irregular 20 OneByOne
        irregular 129 RangeOfOne
    ",
        "
        CancelledStands, date-key-of-a-missing-date: nothing | - 19930821/120000 \
          19930822/120000
        OneByOne, key-is-the-original-start: 20240813/070000 20240813/121000 20240813/130000 | \
          nothing
        StartlessRemoves, end-alone: 20240309/220000 20240309/220000 20240310/000000 | nothing
        RangeOfOne, cancelled-range: nothing | - 20240814/070000 20240814/074500, - \
          20240815/070000 20240815/074500
        RangeOfOne + Readings, date-key-on-a-merged-day: 19930822/120000 19930823/120000 \
          19930824/120000 | - 19930821/120000 19930822/120000, - 19930822/120000 19930823/120000
        GapsSkipped, count-reaches-the-label-before-a-start: nothing | - 20240310/121500 \
          20240310/121500
        # The days of a length from a start in UTC are 24 hours each.
        otherwise, utc-start-counts-days-in-the-zone: 20240309/220000 20240309/233000 \
          20240310/223000 | 20240309/220000 20240309/233000 20240310/233000
        # The dates of an override that gives way are read, and it stands.
        otherwise, dropped-dates-are-not-read: nothing | 20240813/070000 20240813/130000 \
          20240813/140000
        # The dates of a cancelled override are read.
        otherwise, cancelled-dates-are-not-read: nothing | 20240813/070000 20240813/130000 \
          20240813/140000
        # An empty window has what touches it.
        otherwise, empty-window: nothing | 20240820/070000 20240814/070000 20240814/070000, \
          20240812/070000 20240814/070000 20240814/090000, - 20240814/070000 20240814/074500
    ",
    );
}

#[test]
fn ical_js() {
    compare(
        IcalJs,
        "
        cases 81 as the profile
        cases 4 CancelledStands
        cases 1 CancelledStands + UnmatchedDropped + Readings
        cases 1 CancelledStands + Readings
        cases 4 StartMissing
        cases 2 ExdateWins
        cases 1 ExdateWins + UnmatchedDropped
        cases 26 UnmatchedDropped
        cases 7 LastGiven
        cases 14 UtcShift
        cases 51 Readings
        cases 8 otherwise
        cases 13 not compared: Invalid
        cases 1 not compared: Master(Unsynchronized)
        cases 7 not compared: MixedTimeBases
        cases 1 not compared: NotModelled
        cases 7 not compared: OutOfRange
        cases 1 not compared: Parameter
        cases 5 not compared: Property
        cases 2 not compared: RangeOrPageSize
        cases 72 not compared: failed
        cases 26 not compared: inexpressible
        cases 7 not compared: many overrides
        generated 200 as the profile
        irregular 191 as the profile
        irregular 20 CancelledStands
        irregular 20 ExdateWins
        irregular 20 UnmatchedDropped
        irregular 11 LastGiven
        irregular 18 Readings
        irregular 60 not compared: failed
        irregular 20 not compared: inexpressible
    ",
        "
        CancelledStands, floating-key-by-instant: nothing | 20240331/011500 20240331/011500 \
          20240331/013500
        Readings, utc-key-names-the-second-pass: 20241027/002000 20241027/002000 \
          20241027/003500 | nothing
        UnmatchedDropped, key-is-the-original-start: 20240813/121000 20240813/160000 \
          20240813/163000 | nothing
        StartMissing, end-alone: 20240309/220000 20240309/220000 20240310/000000 | \
          20240309/220000 none 20240310/000000
        ExdateWins, exdate-leaves-the-override: 20240813/070000 20240813/121000 \
          20240813/130000 | nothing
        LastGiven, higher-sequence: 20240212/140000 20240212/160000 20240212/170000 | \
          20240212/140000 20240212/180000 20240212/190000
        UtcShift, utc-range-shifts-in-the-zone: 20240310/210000 20240312/130000 \
          20240312/131000, 20240311/210000 20240313/130000 20240313/131000 | 20240310/210000 \
          20240312/080000 20240312/081000, 20240311/210000 20240313/080000 20240313/081000
        # The window is one of the case's zone, and the library reads a date in UTC.
        otherwise, end-alone-on-a-missing-date: 19930821/120000 19930821/120000 \
          19930824/120000 | nothing
        # The range stays a range when a single override of the same key comes after it.
        otherwise, single-makes-a-range-obsolete: 20240219/140000 20240219/140000 \
          20240219/153000, 20240226/140000 20240226/140000 20240226/153000 | 20240219/140000 \
          20240219/170000 20240219/180000, 20240226/140000 20240226/170000 20240226/180000
        # The missing date stands, and the key names it.
        otherwise, date-key-on-a-merged-day: 19930822/120000 19930823/120000 19930824/120000 | \
          19930821/120000 19930823/120000 19930824/120000, 19930822/120000 19930824/120000 \
          19930825/120000
        # The key in UTC is taken for the one instance of that reading.
        otherwise, range-from-the-second-pass: 20241027/002000 20241027/002000 \
          20241027/003500, 20241028/012000 20241028/032000 20241028/033500 | 20241028/012000 \
          20241028/042000 20241028/043500
        # With RDATEs and no RRULE the DTSTART is no instance.
        otherwise, starts-out-of-the-order-of-keys: 20241026/001000 20241027/041000 \
          20241027/041500, 20241027/001000 20241028/041000 20241028/041500, 20241027/005000 \
          20241028/045000 20241028/045500 | 20241027/011000 20241028/041000 20241028/041500, \
          20241027/015000 20241028/045000 20241028/045500
        # The days of a length from a start in UTC are 24 hours each.
        otherwise, utc-start-counts-days-in-the-zone: 20240309/220000 20240309/233000 \
          20240310/223000 | 20240309/220000 20240309/233000 20240310/233000
        # An EXDATE for the only start has no effect without an RRULE or RDATE.
        otherwise, known-empty-master: nothing | 20240205/140000 20240205/140000 \
          20240205/140000
        # Labels of a missing hour stand beside those an hour later, so a page ends earlier.
        otherwise, range-matches-one-second-after-the-first-projection: 20240310/021501 \
          20240310/024501 20240310/024501, 20240310/031500 20240310/034500 20240310/034500 and \
          95 more | 20240310/021501 20240309/214501 20240309/214501, 20240310/031500 \
          20240309/224500 20240309/224500 and 95 more
    ",
    );
}

#[test]
fn libical() {
    compare(
        Libical,
        "
        cases 20 as the profile
        cases 34 CancelledStands
        cases 4 CancelledStands + NoOverrides
        cases 1 CancelledStands + Readings
        cases 186 NoOverrides
        cases 1 NoOverrides + Readings
        cases 2 NoOverrides + DatesInUtc
        cases 9 otherwise
        cases 21 not compared: Invalid
        cases 1 not compared: Master(Unsynchronized)
        cases 9 not compared: MixedTimeBases
        cases 1 not compared: NotModelled
        cases 9 not compared: OutOfRange
        cases 3 not compared: Parameter
        cases 6 not compared: Property
        cases 2 not compared: RangeOrPageSize
        cases 26 not compared: inexpressible
        cases 7 not compared: many overrides
        generated 1 as the profile
        generated 199 NoOverrides
        irregular 20 as the profile
        irregular 40 CancelledStands
        irregular 20 CancelledStands + NoOverrides
        irregular 239 NoOverrides
        irregular 6 NoOverrides + EndAsReading
        irregular 15 NoOverrides + DatesInUtc
        irregular 20 not compared: inexpressible
    ",
        "
        NoOverrides, replaces-its-instance: 20240813/070000 20240813/121000 20240813/130000 | \
          - 20240813/070000 20240813/074500
        CancelledStands + Readings, date-key-of-a-missing-date: nothing | - 19930821/120000 \
          19930821/120000, - 19930821/120000 19930822/120000
        NoOverrides + DatesInUtc, starts-out-of-the-order-of-keys: 20241026/001000 \
          20241027/041000 20241027/041500, 20241027/001000 20241028/041000 20241028/041500, \
          20241027/005000 20241028/045000 20241028/045500 | - 20241026/001000 20241026/001500, - \
          20241027/021000 20241027/021500, - 20241027/025000 20241027/025500
        NoOverrides + EndAsReading, irregular-range-across-change-006: 20231029/003000 \
          20231029/000000 20231029/023000, 20231030/013000 20231030/010000 20231030/033000, \
          20231031/013000 20231031/010000 20231031/033000 | - 20231029/003000 20231029/001500, - \
          20231030/013000 20231030/021500, - 20231031/013000 20231031/021500
        # The window is one of the case's zone, and the library reads a date in UTC.
        otherwise, end-alone-on-a-missing-date: 19930821/120000 19930821/120000 \
          19930824/120000 | - 19930821/120000 19930821/120000
        # Nothing is found in December 9999.
        otherwise, past-the-last-year: 99991210/060000 99991210/060000 99991210/070000, \
          99991217/060000 99991225/050000 99991225/060000 | nothing
        otherwise, next-past-the-last-year: 99991210/060000 99991210/060000 99991210/070000, \
          99991217/060000 99991225/050000 99991225/060000 | nothing
        otherwise, shifted-label-after-year-9999: 99991228/210000 99991228/210000 \
          99991228/220000, 99991229/210000 99991230/200000 99991230/210000, 99991230/210000 \
          99991231/200000 99991231/210000 | nothing
        otherwise, matches-the-last-second: 99991228/220000 99991228/220000 99991228/230000, \
          99991230/220000 99991230/220000 99991230/230000 | nothing
        otherwise, end-out-of-range-is-built: 99991228/220000 99991228/220000 99991228/230000 \
          | nothing
        # Labels of a missing hour stand beside those an hour later, so a page ends earlier.
        otherwise, next-one-second-after-the-first-projection: 20240312/021500 20240312/021500 \
          20240312/021500, 20240312/021501 20240312/021501 20240312/021501, 20240312/031500 \
          20240312/031500 20240312/031500 | - 20240310/021500 20240310/021500, - 20240310/071500 \
          20240310/071500, - 20240310/071501 20240310/071501
        otherwise, matches-one-second-after-the-first-projection: 20240312/021500 \
          20240312/021500 20240312/021500, 20240312/021501 20240312/021501 20240312/021501, \
          20240312/031500 20240312/031500 20240312/031500 | - 20240310/021500 20240310/021500, - \
          20240310/071500 20240310/071500, - 20240310/071501 20240310/071501
        otherwise, range-matches-one-second-after-the-first-projection: 20240310/021500 \
          20240310/024500 20240310/024500, 20240310/021501 20240310/024501 20240310/024501 and \
          96 more | - 20240310/021500 20240310/021500, - 20240310/021501 20240310/021501 and 96 \
          more
    ",
    );
}

/// The answers of the libraries to each input of a set, without libical if there are
/// overrides, since it applies none.
type Answers = BTreeMap<Library, Result<Vec<Item>, String>>;
fn answers(set: &str) -> BTreeMap<String, (Line, Answers)> {
    let mut all: BTreeMap<String, (Line, Answers)> = BTreeMap::new();
    for (name, library) in LIBRARIES {
        for line in lines(name, set) {
            let theirs = line.theirs();
            let one = all.entry(line.name.clone());
            let one = one.or_insert_with(|| (line, Answers::new()));
            if library != Libical || one.0.input.overrides.is_empty() {
                one.1.insert(library, theirs);
            }
        }
    }
    all
}

fn bare(items: &[Item]) -> Vec<Item> {
    let mut bare: Vec<Item> = items.iter().map(|item| (None, item.1, item.2)).collect();
    bare.sort_unstable();
    bare
}

/// The cases that a library is not compared on, by the reason.
#[test]
fn every_case_that_is_not_compared() {
    let mut found: BTreeMap<(String, Option<Library>), Vec<String>> = BTreeMap::new();
    for (name, library) in LIBRARIES {
        for line in lines(name, "cases") {
            let why = if line.input.overrides.len() > FEW {
                "many overrides".into()
            } else if let Err(fault) = line.ours() {
                fault
            } else if let Err(word) = line.theirs() {
                found
                    .entry((word, Some(library)))
                    .or_default()
                    .push(line.name);
                continue;
            } else {
                continue;
            };
            let names = found.entry((why, None)).or_default();
            if !names.contains(&line.name) {
                names.push(line.name);
            }
        }
    }
    let line = |((why, library), names): (&(String, Option<Library>), &Vec<String>)| {
        let library = library.map_or(String::new(), |library| format!(" {library:?}"));
        format!("{why}{library}: {}", names.join(" "))
    };
    let found: Vec<String> = found.iter().map(line).collect();
    pinned(
        "not compared",
        &found,
        "
        Invalid: end-before-the-start unknown-range range-value-before-property \
          range-value-before-basis malformed-key-before-start basis-before-repetition \
          repeated-start negative-sequence malformed-dtstamp-of-a-dropped-override \
          step-3-goes-by-override step-3-before-step-5 step-5-goes-by-override \
          basis-before-end-and-duration end-and-duration end-and-duration-before-label \
          timed-duration-on-a-date timed-duration-before-label end-label-after-start-label \
          label-before-order one-fault-fails-the-series cancelled-master-with-a-fault
        Master(Unsynchronized): master-fault-first
        MissingZone: no-master-another-zone no-master-first-key-in-another-zone
        MixedTimeBases: key-in-another-zone key-in-a-zone-of-another-name \
          floating-key-on-a-zoned-master date-key-on-a-zoned-master \
          utc-key-on-a-floating-master utc-start-on-a-date-master timed-start-on-a-date-master \
          zoned-key-on-a-utc-master no-master-two-zones no-master-utc-and-floating \
          no-master-cancelled-key-counts key-basis-before-key-label
        NotModelled: older-than-the-master
        OutOfRange: key-before-year-1 end-after-year-9999 longest-length length-over-the-limit \
          end-out-of-range-is-reported end-out-of-range-in-the-lookahead end-out-of-range-start \
          dst-error-before-an-end-out-of-range end-out-of-range-behind-the-dst-error
        Parameter: this-and-prior forbidden-parameter dropped-range-value-is-read
        Property: rrule-in-an-override rdate-in-an-override exdate-in-an-override \
          exrule-in-an-override property-before-label property-before-basis
        RangeOrPageSize: cursor-checked-first reversed-window
        failed IcalJs: date-key-of-a-missing-date key-names-the-first-pass \
          floating-key-names-the-first-pass key-under-later duration-alone nothing-written \
          cancelled-one-is-obsolete cancelled-override cancelled-range \
          single-in-a-cancelled-range earlier-instance-moved-into-a-cancelled-range \
          cancelled-range-until-the-next cancelled-range-between-two-instances \
          cancelled-inside-a-range single-without-dates-inside-a-range range-with-a-length-only \
          second-range-without-dates only-start-cancelled all-in-a-cancelled-range \
          nominal-day-found-through-v cancelled-master-costs-nothing \
          master-ends-at-the-first-range range-ends-at-the-next-range \
          next-at-the-first-projection next-after-the-first-projection \
          next-just-before-the-last-projection next-from-the-last-projection \
          lookahead-at-the-first-projection lookahead-after-the-first-projection \
          overlap-lookahead-at-the-first-projection window-ends-at-the-first-projection \
          window-ends-after-the-first-projection matches-at-the-first-projection \
          matches-before-the-first-projection matches-after-the-first-projection \
          matches-at-the-last-projection matches-behind-the-missing-label \
          next-one-second-after-the-first-projection \
          matches-one-second-after-the-first-projection cancelled-range-at-the-first-projection \
          override-in-place-at-the-first-projection removed-start-at-the-first-projection \
          next-behind-a-removed-start count-reaches-the-label-at-the-start \
          count-reaches-the-label-after-the-start count-reaches-the-label-long-before \
          count-reaches-the-label-before-a-start count-window-ends-at-the-first-projection \
          count-ends-before-the-label count-ends-long-before \
          set-lookahead-before-the-first-projection set-lookahead-after-the-first-projection \
          unmatched-each-once unmatched-ignores-a-range unmatched-cancelled-master \
          unmatched-at-the-first-projection unmatched-at-the-last-projection
        inexpressible IcalRs: attached-length-is-the-masters
        inexpressible Ical4j: attached-length-is-the-masters
        inexpressible IcalJs: attached-length-is-the-masters nothing-written-no-master \
          nothing-written-no-master-date no-master no-master-range no-master-utc-and-a-zone \
          no-master-zone-from-a-start no-master-utc-only no-master-key-before-start \
          no-master-no-overrides no-master-no-overrides-unmatched \
          no-master-no-overrides-in-a-set no-master-cancelled-start-does-not-count \
          no-master-all-cancelled no-master-exhausted work-for-each-override \
          too-little-work-for-the-overrides every-range-is-examined work-for-each-range \
          unmatched-without-a-master unmatched-needs-work
        inexpressible Libical: attached-length-is-the-masters nothing-written-no-master \
          nothing-written-no-master-date no-master no-master-range no-master-utc-and-a-zone \
          no-master-zone-from-a-start no-master-utc-only no-master-key-before-start \
          no-master-no-overrides no-master-no-overrides-unmatched \
          no-master-no-overrides-in-a-set no-master-cancelled-start-does-not-count \
          no-master-all-cancelled no-master-exhausted work-for-each-override \
          too-little-work-for-the-overrides every-range-is-examined work-for-each-range \
          unmatched-without-a-master unmatched-needs-work
        many overrides: master-fault-before-the-limit as-many-overrides-as-allowed \
          one-override-too-many limit-counts-equal-keys limit-before-each-override \
          only-overrides-in-reach-are-examined a-long-override-puts-others-in-reach
        refused Ical4j: start-basis-before-duration-value
    ",
    );
}

/// Inputs to which every library that answers gives the same starts and ends, and the
/// profile others or none.
#[test]
fn every_library_against_the_profile() {
    let mut found: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for set in SETS {
        for (name, (line, theirs)) in answers(set) {
            let theirs: Vec<_> = theirs.values().flatten().map(|items| bare(items)).collect();
            let alike = theirs.len() > 1 && theirs.iter().all(|one| *one == theirs[0]);
            if !alike || line.input.overrides.len() > FEW {
                continue;
            }
            let how = match line.ours() {
                Ok(ours) if bare(&ours) == theirs[0] => continue,
                Ok(_) => "other items".into(),
                Err(fault) => fault,
            };
            // Those of a kind that differ only in their number are one.
            let digits = |c: char| c.is_ascii_digit() || c == '-';
            let name = if set == "cases" {
                &name[..]
            } else {
                name.trim_end_matches(digits)
            };
            let names = found.entry(format!("{how}, {} libraries", theirs.len()));
            names.or_default().push(name.into());
        }
    }
    let line = |(how, names): (&String, &Vec<String>)| {
        let mut names = names.clone();
        names.dedup();
        format!("{how}: {}", names.join(" "))
    };
    let found: Vec<String> = found.iter().map(line).collect();
    pinned(
        "every library",
        &found,
        "
        Invalid, 2 libraries: unknown-range
        Invalid, 3 libraries: basis-before-end-and-duration basis-before-repetition \
          end-and-duration repeated-start
        MissingZone, 2 libraries: no-master-another-zone no-master-first-key-in-another-zone
        MixedTimeBases, 2 libraries: floating-key-on-a-zoned-master \
          no-master-cancelled-key-counts no-master-two-zones no-master-utc-and-floating
        MixedTimeBases, 3 libraries: date-key-on-a-zoned-master key-basis-before-key-label \
          timed-start-on-a-date-master utc-key-on-a-floating-master utc-start-on-a-date-master
        NotModelled, 3 libraries: older-than-the-master
        OutOfRange, 3 libraries: end-after-year-9999 end-out-of-range-in-the-lookahead \
          end-out-of-range-is-reported end-out-of-range-start
        Parameter, 3 libraries: this-and-prior
        Property, 2 libraries: property-before-basis
        Property, 3 libraries: exdate-in-an-override exrule-in-an-override \
          property-before-label rdate-in-an-override rrule-in-an-override
        RangeOrPageSize, 3 libraries: cursor-checked-first reversed-window
        other items, 2 libraries: cancelled-range-between-two-instances \
          no-master-cancelled-start-does-not-count no-master-exhausted \
          no-master-key-before-start no-master-utc-and-a-zone no-master-utc-only \
          no-master-zone-from-a-start nothing-written-no-master nothing-written-no-master-date \
          too-little-work-for-the-overrides unmatched-each-once unmatched-needs-work \
          unmatched-without-a-master work-for-each-override
        other items, 3 libraries: cancelled-master cancelled-master-known-empty \
          cancelled-one-counts cancelled-override-with-dates floating-key-by-instant \
          unmatched-in-order unmatched-key-without-dates utc-start-counts-days-in-the-zone \
          irregular-cancelled-master
    ",
    );
}

/// A recorded case for each Choice in "Decisions on overrides" of `docs/rfc5545.md`, by
/// its number there. The answers are those of the profile, ical-rs, ical4j and ical.js,
/// without the items that all of them have.
#[test]
fn each_choice_has_a_recorded_case() {
    let all: BTreeMap<_, _> = SETS.into_iter().flat_map(answers).collect();
    let mut found = Vec::new();
    for (choice, case) in CHOICES {
        let (line, theirs) = &all[case];
        let mut sides = vec![line.ours()];
        sides.extend(theirs.values().cloned());
        let lists: Vec<Vec<Item>> = sides.iter().flatten().map(|items| bare(items)).collect();
        let own = |side: Result<Vec<Item>, String>| {
            let items = side.map(|items| bare(&items));
            let shared = |item: &Item| lists.iter().all(|list| list.contains(item));
            let own = |items: Vec<Item>| {
                let own: Vec<Item> = items.into_iter().filter(|item| !shared(item)).collect();
                if own.is_empty() {
                    "-".into()
                } else {
                    written(&own).replace("- ", "")
                }
            };
            items.map_or_else(|word| word, own)
        };
        let sides: Vec<String> = sides.into_iter().map(own).collect();
        found.push(format!("{choice} {case} | {}", sides.join(" | ")));
    }
    pinned(
        "the Choices",
        &found,
        "
        2 utc-key-names-the-second-pass | 20241027/002000 20241027/003500 | - | \
          20241027/002000 20241027/003500 | -
        3 start-alone-is-zero | - | - | - | -
        4 end-alone | 20240309/220000 20240310/000000 | 20240309/220000 20240309/224000 | - | \
          none 20240310/000000
        5 unmatched-key-stands | 20240820/080000 20240820/090000 | 20240820/080000 \
          20240820/090000 | 20240820/080000 20240820/090000 | -
        7 no-master | - | - | - | inexpressible
        8 exdate-leaves-the-override | 20240813/121000 20240813/130000 | - | 20240813/121000 \
          20240813/130000 | -
        9 higher-sequence | 20240212/160000 20240212/170000 | 20240212/160000 20240212/170000 \
          | 20240212/160000 20240212/170000, 20240212/180000 20240212/190000 | 20240212/180000 \
          20240212/190000
        9 single-makes-a-range-obsolete | 20240219/140000 20240219/153000, 20240226/140000 \
          20240226/153000 | 20240219/140000 20240219/153000, 20240226/140000 20240226/153000 | \
          20240212/150000 20240212/160000, 20240219/140000 20240219/153000, 20240226/140000 \
          20240226/153000 | 20240219/170000 20240219/180000, 20240226/170000 20240226/180000
        10 three-items-at-one-start | 20240814/070000 20240814/070000 | 20240814/070000 \
          20240814/070000 | 20240814/070000 20240814/070000 | -
        11 utc-range-shifts-in-the-zone | 20240312/130000 20240312/131000, 20240313/130000 \
          20240313/131000 | 20240312/130000 20240312/131000, 20240313/130000 20240313/131000 | \
          20240310/210000 20240310/214000, 20240311/210000 20240311/214000 | 20240312/080000 \
          20240312/081000, 20240313/080000 20240313/081000
        11 key-in-a-gap | 20240401/020000 20240401/022000 | 20240401/030000 20240401/032000, \
          20240402/030000 20240402/032000 | 20240401/001500 20240401/003500 | 20240401/030000 \
          20240401/032000
        12 irregular-range-across-change-006 | 20231029/000000 20231029/023000, \
          20231030/010000 20231030/033000, 20231031/010000 20231031/033000 | 20231029/000000 \
          20231029/023000, 20231030/010000 20231030/033000, 20231031/010000 20231031/033000 | \
          20231029/000000 20231029/023000, 20231030/013000 20231030/021500, 20231031/013000 \
          20231031/021500 | 20231029/010000 20231029/023000, 20231030/010000 20231030/023000, \
          20231031/010000 20231031/023000
        13 irregular-two-ranges-000 | 20110609/113000 20110609/123000, 20110611/083000 \
          20110611/090000 | 20110609/113000 20110609/123000, 20110611/083000 20110611/090000 | \
          20110609/143000 20110609/150000, 20110611/143000 20110611/150000 | 20110609/113000 \
          20110609/123000, 20110611/083000 20110611/090000
        14 cancelled-override | - | 20240814/070000 20240814/074500 | - | failed
        15 cancelled-master | - | 20240812/070000 20240812/074500, 20240813/121000 \
          20240813/130000, 20240814/070000 20240814/074500, 20240815/070000 20240815/074500 | \
          20240812/070000 20240812/074500, 20240813/121000 20240813/130000, 20240814/070000 \
          20240814/074500, 20240815/070000 20240815/074500 | 20240812/070000 20240812/074500, \
          20240813/121000 20240813/130000, 20240814/070000 20240814/074500, 20240815/070000 \
          20240815/074500
        16 cancelled-range | - | 20240813/070000 20240813/074500, 20240814/070000 \
          20240814/074500, 20240815/070000 20240815/074500 | 20240814/070000 20240814/074500, \
          20240815/070000 20240815/074500 | failed
        17 this-and-prior | Parameter | - | - | -
        18 key-in-another-zone | MixedTimeBases | 20240814/070000 20240814/074500 | - | \
          20240814/070000 20240814/074500
        19 new-start-missing-default | 20240331/014000 20240331/021000 | 20240331/014000 \
          20240331/021000 | 20240331/014000 20240331/021000 | 20240331/004000 20240331/011000
        20 new-start-in-a-gap | 20240331/011500 20240331/013500, 20240401/011500 \
          20240401/013500 | 20240331/011500 20240331/013500, 20240401/001500 20240401/003500 | \
          20240331/011500 20240331/013500, 20240401/070000 20240401/072000 | 20240331/001500 \
          20240331/003500, 20240401/001500 20240401/003500
        20 shifted-into-an-overlap-later | 20241027/001000 20241027/002000 | 20241027/001000 \
          20241027/002000 | - | 20241027/011000 20241027/012000
        21 past-the-last-year | - | - | 99991224/060000 99991224/070000, 99991231/060000 \
          99991231/070000 | -
        22 rrule-in-an-override | Property | - | - | -
    ",
    );
}

/// The libraries split on all but these:
///
/// * 3 and 7: those that can be asked answer as the profile does.
/// * 10: too, but ical.js drops one of the items for its key, which is no instance.
/// * 13 and 21: ical-rs and ical.js answer as the profile does. ical4j applies a range to
///   one instance, so it cannot disagree on this alone.
/// * 15, 17 and 22: all three answer alike, and the profile otherwise. 15 is a close call.
/// * 6 has no line, since no library lists the keys that are no instance. It is not here.
/// * 1 is no Choice.
///
/// The other two close calls are `single-makes-a-range-obsolete` and `key-in-a-gap`.
const CHOICES: [(u32, &str); 23] = [
    (2, "utc-key-names-the-second-pass"),
    (3, "start-alone-is-zero"),
    (4, "end-alone"),
    (5, "unmatched-key-stands"),
    (7, "no-master"),
    (8, "exdate-leaves-the-override"),
    (9, "higher-sequence"),
    (9, "single-makes-a-range-obsolete"),
    (10, "three-items-at-one-start"),
    (11, "utc-range-shifts-in-the-zone"),
    (11, "key-in-a-gap"),
    (12, "irregular-range-across-change-006"),
    (13, "irregular-two-ranges-000"),
    (14, "cancelled-override"),
    (15, "cancelled-master"),
    (16, "cancelled-range"),
    (17, "this-and-prior"),
    (18, "key-in-another-zone"),
    (19, "new-start-missing-default"),
    (20, "new-start-in-a-gap"),
    (20, "shifted-into-an-overlap-later"),
    (21, "past-the-last-year"),
    (22, "rrule-in-an-override"),
];

/// The recorded inputs that the evaluator refuses until step 2 of #241. The model has items for
/// them. The list is strict in both directions, and step 2 removes it.
const WAITS_FOR_STEP_2_OF_241: [&str; 5] = [
    "duration-of-zero",
    "duration-value-before-label",
    "end-at-the-key",
    "utc-start-zoned-end",
    "zoned-start-utc-end",
];

/// The evaluator gives the items of the model for each recorded input, in its window. It is
/// given one zone here, and so is the model.
#[test]
fn the_evaluator_equals_the_model() {
    use occura::recurrence as engine;
    let (mut compared, mut zones) = (0, BTreeMap::new());
    let mut waiting = Vec::new();
    for set in SETS {
        for mut line in lines("ical-rs-0.7.3", set) {
            line.others.clear();
            if line.input.overrides.len() > FEW || line.attached.is_some() {
                continue;
            }
            let own = zones.entry(line.zone.clone());
            let own = own.or_insert_with(|| engine::IanaZone::load(&line.zone).unwrap().as_zone());
            let own = own.clone();
            let build = || {
                let builder = match &line.input.master {
                    None => {
                        let own = (line.zone != "UTC").then_some(own);
                        engine::Series::without_master(own, engine::PRE_TRANSITION)
                    }
                    Some(text) => {
                        let schedule = engine::Schedule::parse(text)?;
                        let plan = match (schedule.compile(), own) {
                            (Err(engine::Error::MissingZone), own) => {
                                schedule.compile_in(own, engine::PRE_TRANSITION)?
                            }
                            (plan, _) => plan?,
                        };
                        match line.input.cancelled {
                            true => engine::Series::builder(plan).cancelled(),
                            false => engine::Series::builder(plan),
                        }
                    }
                };
                let all = line.input.overrides.iter();
                let series = all
                    .fold(builder, |all, text| all.with_override(text))
                    .build()?;
                let at = |t: i64| engine::Instant::from_unix(t).unwrap();
                let window = at(line.window.0)..at(line.window.1);
                series.overlapping(
                    window,
                    engine::Limits {
                        items: MOST,
                        work: 10_000_000,
                    },
                )
            };
            let theirs = build().map(|page| {
                let item = |item: &engine::Occurrence| {
                    let of = |t: engine::Instant| t.unix_seconds();
                    (Some(of(item.key())), of(item.start()), of(item.end()))
                };
                page.items().iter().map(item).collect::<Vec<Item>>()
            });
            match (theirs, line.ours()) {
                (Ok(theirs), Ok(ours)) => assert_eq!(theirs, ours, "{}", line.name),
                // The model reads less of a master than the evaluator.
                (_, Err(fault)) if fault == "NotModelled" => continue,
                // `series_compared.rs` compares the faults.
                (Err(_), Ok(_)) if WAITS_FOR_STEP_2_OF_241.contains(&&line.name[..]) => {
                    waiting.push(line.name);
                }
                (theirs, ours) => assert!(theirs.is_err() && ours.is_err(), "{}", line.name),
            }
            compared += 1;
        }
    }
    assert_eq!(compared, 893);
    waiting.sort_unstable();
    assert_eq!(waiting, WAITS_FOR_STEP_2_OF_241);
}
