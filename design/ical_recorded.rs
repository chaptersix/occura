//! What ical-rs, ical4j, ical.js and libical return for the files of the corpus and for
//! generated files, recorded in `results/`, against what `docs/icalendar.md` gives.
//!
//! The answer of the profile is that of the model, and the reader has to give the same. A
//! library's answer then is that answer, or the answer for the file as the library's
//! [habits](Habit) change it: the reader gets the changed file, and every start and end has
//! to be the recorded one. What no habits give is in [`OTHER`], by the name of the file and
//! with the reason. A difference that has no reason fails the test. Find its cause in the
//! line, the file and the profile. Don't give a habit a wider meaning, and don't take the
//! number of libraries that agree for a reason.
//!
//! `comparisons/ical/README.md` describes the recorders and the form of a line. Of the two
//! lines of ical.js for each file the one with zone data is compared, since a time with a
//! TZID is no instant in the other. Keys are not compared, as only two libraries give them.
#[allow(dead_code)]
mod ical_reference;
#[allow(dead_code)]
#[path = "ical_sides.rs"]
mod sides;

use serde_json::Value;
use sides::*;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

const RESULTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/results");
const SETS: [&str; 4] = ["written", "vendored", "generated", "irregular"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Library {
    IcalRs,
    Ical4j,
    IcalJs,
    Libical,
}
use Library::*;

const LIBRARIES: [(Library, &str); 4] = [
    (IcalRs, "ical-rs-0.7.3"),
    (Ical4j, "ical4j-4.5.2"),
    (IcalJs, "icaljs-2.2.1"),
    (Libical, "libical-4.0.9"),
];

// ---------------------------------------------------------------- the recorded lines

/// The place of the VCALENDAR in the stream, and the UID. The lines of a vendored file have
/// no UID, but the place of the first component of the row in its object.
type Key = (usize, String);
/// A start and an end, `None` if the library wrote no time.
type Pair = (Option<i64>, Option<i64>);

#[derive(Clone, Debug)]
enum Row {
    /// The occurrences, and whether there were more than the recorder wrote.
    Answered(Vec<Pair>, bool),
    /// The error of the library.
    Failed,
    /// The recorder could not ask for it.
    NotAsked,
}

#[derive(Clone, Debug)]
enum Told {
    Refused,
    Read(Vec<(Key, Row)>),
}

struct Input {
    set: &'static str,
    name: String,
    octets: Vec<u8>,
    given: Given,
    told: BTreeMap<Library, Told>,
}

/// A date is its midnight and a time without a zone is read in UTC, the projection zone of
/// the profile here.
fn time(value: &Value) -> Option<i64> {
    let text = value.as_str()?;
    let text = match text.len() {
        8 => format!("{text}T000000Z"),
        15 => format!("{text}Z"),
        _ => text.into(),
    };
    let time = chrono::NaiveDateTime::parse_from_str(&text, "%Y%m%dT%H%M%SZ").ok()?;
    Some(time.and_utc().timestamp())
}

/// Two recorders write a control character of a UID as a blank.
fn plain(uid: &str) -> String {
    uid.replace(|c: char| c.is_control(), " ")
}

fn told(line: &Value) -> Told {
    if line["status"] != "read" {
        return Told::Refused;
    }
    let row = |row: &Value| {
        let object = row["object"].as_u64().unwrap() as usize;
        let key = match row["first"].as_u64() {
            Some(first) => first.to_string(),
            None => plain(row["uid"].as_str().unwrap_or_default()),
        };
        let gives = match row["status"].as_str().unwrap() {
            "answered" => {
                let all = row["occurrences"].as_array().unwrap().iter();
                let all = all.map(|item| (time(&item[1]), time(&item[2])));
                Row::Answered(all.collect(), row["more"] == true)
            }
            "inexpressible" => Row::NotAsked,
            _ => Row::Failed,
        };
        ((object, key), gives)
    };
    Told::Read(line["rows"].as_array().unwrap().iter().map(row).collect())
}

fn inputs(sets: &[&'static str]) -> Vec<Input> {
    let mut inputs: BTreeMap<(usize, String), Input> = BTreeMap::new();
    for (place, &set) in sets.iter().enumerate() {
        for (library, file) in LIBRARIES {
            let path = match set {
                "vendored" => format!("ical-vendored-{file}"),
                _ => format!("ical-files-{file}-{set}"),
            };
            let text = std::fs::read_to_string(format!("{RESULTS}/{path}.jsonl")).expect(&path);
            for line in text.lines() {
                let line: Value = serde_json::from_str(line).expect(&path);
                if line["zone_data"] == "none" {
                    continue;
                }
                let name = line["file"].as_str().or(line["case"].as_str()).unwrap();
                let octets = match line["input"].as_str() {
                    Some(text) if line["crlf"] == true => text.replace('\n', "\r\n").into_bytes(),
                    Some(text) => text.as_bytes().to_vec(),
                    None => stored(&format!("{set}/{name}")),
                };
                let edge = |k: usize| instant(line["window"][k].as_str().unwrap());
                let given = Given {
                    setting: cases::Setting {
                        projection: Some("UTC"),
                        ..cases::IANA
                    },
                    other: None,
                    defined: false,
                    window: (edge(0), edge(1)),
                };
                let new = || Input {
                    set,
                    name: name.to_string(),
                    octets: octets.clone(),
                    given,
                    told: BTreeMap::new(),
                };
                let input = inputs.entry((place, name.to_string())).or_insert_with(new);
                assert_eq!((&input.octets, input.given.window), (&octets, given.window));
                input.told.insert(library, told(&line));
            }
        }
    }
    inputs.into_values().collect()
}

// ---------------------------------------------------------------- the answer of the profile

/// The rows of the profile, by their key. Rows of one UID and of several kinds are one here,
/// and one with a fault is a fault.
type Ours = Result<BTreeMap<Key, Result<Vec<Item>, Place>>, Place>;

/// The object of each component that can begin a row and its place there, by its BEGIN line.
fn places(octets: &[u8]) -> BTreeMap<usize, (usize, usize)> {
    let mut out = BTreeMap::new();
    let (mut objects, mut place, mut depth) = (0, 0, 0);
    for line in ical_reference::unfold(octets) {
        let text = String::from_utf8_lossy(&line.octets).to_ascii_uppercase();
        if let Some(name) = text.strip_prefix("BEGIN:") {
            if depth == 0 {
                (objects, place) = (objects + 1, 0);
            }
            if depth == 1 && ROWS.contains(&name) {
                out.insert(line.number, (objects - 1, place));
                place += 1;
            }
            depth += 1;
        } else if text.starts_with("END:") {
            depth -= 1;
        }
    }
    out
}

fn by_key(answer: Answer, octets: &[u8], set: &str) -> Ours {
    let places = places(octets);
    let mut out: BTreeMap<Key, Result<Vec<Item>, Place>> = BTreeMap::new();
    for row in answer? {
        let begins = row.lines.iter().flatten().map(|lines| lines[0].0);
        let found = begins
            .chain([row.line])
            .filter_map(|line| places.get(&line));
        let &(object, first) = found.min().expect("a component");
        let key = match set {
            "vendored" => first.to_string(),
            _ => plain(&row.uid.unwrap_or_default()),
        };
        let all = out.entry((object, key)).or_insert_with(|| Ok(vec![]));
        match (all, row.gives) {
            (Ok(all), Ok(items)) => all.extend(items),
            (all @ Ok(_), fault) => *all = fault,
            (Err(_), _) => {}
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------- the habits

/// A file as its content lines, for a habit to change.
#[derive(Clone)]
struct File {
    lines: Vec<String>,
    given: Given,
}

const ROWS: [&str; 3] = ["VEVENT", "VTODO", "VJOURNAL"];

fn name(line: &str) -> &str {
    line.split([':', ';']).next().unwrap()
}

fn has(lines: &[String], property: &str) -> bool {
    lines.iter().any(|line| name(line) == property)
}

impl File {
    fn octets(&self) -> Vec<u8> {
        let lines = self.lines.iter();
        lines
            .flat_map(|line| [line.as_bytes(), b"\r\n"].concat())
            .collect()
    }

    fn answer(&self) -> Answer {
        reader(&self.octets(), &self.given)
    }

    /// Every component that can begin a row, as the range of its lines.
    fn components(&self) -> Vec<Range<usize>> {
        let mut out = vec![];
        let (mut depth, mut from) = (0, None);
        for (at, line) in self.lines.iter().enumerate() {
            let line = line.to_ascii_uppercase();
            if let Some(name) = line.strip_prefix("BEGIN:") {
                if depth == 1 && ROWS.contains(&name) {
                    from = Some(at);
                }
                depth += 1;
            } else if line.starts_with("END:") {
                depth -= 1;
                if depth == 1 {
                    out.extend(from.take().map(|from| from..at + 1));
                }
            }
        }
        out
    }

    /// Changes each component by its kind and its lines, without those of a component in it.
    /// One that is left without a line is dropped.
    fn each(&mut self, change: impl Fn(&str, &mut Vec<String>)) {
        for range in self.components().into_iter().rev() {
            let (mut own, mut inner, mut depth) = (vec![], vec![], 0);
            for line in &self.lines[range.start + 1..range.end - 1] {
                let upper = line.to_ascii_uppercase();
                depth += usize::from(upper.starts_with("BEGIN:"));
                match depth {
                    0 => own.push(line.clone()),
                    _ => inner.push(line.clone()),
                }
                depth -= usize::from(upper.starts_with("END:"));
            }
            let kind = self.lines[range.start]["BEGIN:".len()..].to_ascii_uppercase();
            change(&kind, &mut own);
            if own.is_empty() {
                self.lines.drain(range);
                continue;
            }
            own.extend(inner);
            self.lines.splice(range.start + 1..range.end - 1, own);
        }
    }

    /// Changes each line of a property.
    fn lines(&mut self, property: &str, change: impl Fn(&mut String)) {
        self.each(|_, lines| {
            let lines = lines.iter_mut().filter(|line| name(line) == property);
            lines.for_each(&change);
        });
    }

    /// The keys of each master up to the end of the window.
    fn keys(&self) -> BTreeMap<String, BTreeSet<i64>> {
        let mut alone = self.clone();
        MasterAlone.change(&mut alone);
        alone.given.window.0 = instant(cases::WHOLE.0);
        let mut out: BTreeMap<String, BTreeSet<i64>> = BTreeMap::new();
        for row in alone.answer().into_iter().flatten() {
            let keys = row.gives.into_iter().flatten().map(|item| item.0);
            out.entry(row.uid.unwrap_or_default())
                .or_default()
                .extend(keys);
        }
        out
    }

    /// Drops each override with a master whose key is in the set for its UID, or is not.
    fn drop_overrides(&mut self, keys: &BTreeMap<String, BTreeSet<i64>>, within: bool) {
        let mut given = self.given;
        given.window = (instant(cases::WHOLE.0), instant(cases::WHOLE.1));
        self.each(|_, lines| {
            if !has(lines, "RECURRENCE-ID") {
                return;
            }
            let own = lines
                .iter()
                .filter(|line| ["UID", "RECURRENCE-ID"].contains(&name(line)));
            let mut all = vec!["BEGIN:VCALENDAR".to_string(), "BEGIN:VEVENT".into()];
            all.extend(own.cloned());
            all.extend(["END:VEVENT".into(), "END:VCALENDAR".into()]);
            // The key as the start of an event of its own.
            let rows = File { lines: all, given }.answer().unwrap_or_default();
            let [sides::Row {
                uid,
                gives: Ok(items),
                ..
            }] = &rows[..]
            else {
                return;
            };
            let Some(keys) = keys.get(uid.as_deref().unwrap_or_default()) else {
                return;
            };
            if items.iter().any(|item| keys.contains(&item.0) == within) {
                lines.clear();
            }
        });
    }
}

/// What a library does in another way than the profile. Each text names the sentence of the
/// profile, or the Choice by its number, that the habit departs from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Habit {
    /// A component with STATUS:CANCELLED has its occurrences. "An override is cancelled if
    /// its STATUS is `CANCELLED` in any case, and so is a master."
    CancelledStands,
    /// No override is applied. The recorder could give libical none: this is what it was
    /// asked, and no property of the library.
    MasterAlone,
    /// The builder returns the last object of a stream. The profile reads "a list of rows"
    /// of every object.
    LastObject,
    /// The VTIMEZONE of the file defines a zone whose name the caller knows (44).
    FileDefinition,
    /// A zone that nobody knows is UTC. The profile: `MissingZone`.
    UnknownIsUtc,
    /// The TZID of an RDATE is lost, and its reading is one in UTC. A defect: RFC 5545
    /// §3.2.19 gives the reading in the zone.
    LocalDates,
    /// The same for the periods of an RDATE alone.
    LocalPeriods,
    /// A to-do or a journal on a DATE without an end is no day long (31).
    NoDay,
    /// A to-do without DTSTART is at its DUE (30).
    DueIsStart,
    /// A DUE of an event, or a DTEND of a to-do, is not read (14).
    OtherEnd,
    /// No end is given where the component has none, or it is a to-do or a journal. The
    /// recorder's value is the year 1970.
    NoEnd,
    /// A start in a gap is left out, and COUNT goes on without it. "a nonexistent local time
    /// using the offset before the gap".
    SkipsGap,
    /// A repeated time is the later one. RFC 5545 §3.3.5: "the first occurrence".
    Later,
    /// The days of a DURATION with a time are 24 hours. "Days come first and move the clock
    /// reading. The rest is elapsed time."
    ExactDays,
    /// With an RDATE and no RRULE, DTSTART is no occurrence. RFC 5545 §3.8.5.2: "The \"DTSTART\"
    /// property defines the first instance in the recurrence set."
    StartDropped,
    /// An override whose key names no instance is left out. The profile keeps it, and so
    /// does the recorder of ical.js not ask for it.
    UnmatchedDropped,
    /// An EXDATE drops the override of its key too. The profile: EXDATE removes an instance
    /// and no override.
    ExcludedDropped,
    /// An override without DTSTART removes its instance. The profile: it starts at its key.
    BareCancels,
    /// An override without DTSTART is not read.
    BareIgnored,
    /// RANGE=THISANDFUTURE changes one instance.
    OneOfRange,
    /// A yearly rule with BYMONTHDAY alone stays in the month of DTSTART. The table of RFC
    /// 5545 §3.3.10 expands BYMONTHDAY for YEARLY over every month.
    StartMonth,
}
use Habit::*;

const HABITS: [(Library, &[Habit]); 4] = [
    (
        IcalRs,
        &[
            CancelledStands,
            FileDefinition,
            NoDay,
            DueIsStart,
            SkipsGap,
            ExcludedDropped,
            BareIgnored,
            UnknownIsUtc,
            OtherEnd,
        ],
    ),
    (
        Ical4j,
        &[
            LastObject,
            CancelledStands,
            FileDefinition,
            LocalPeriods,
            ExactDays,
            BareCancels,
            OneOfRange,
        ],
    ),
    (
        IcalJs,
        &[
            CancelledStands,
            FileDefinition,
            Later,
            StartDropped,
            UnmatchedDropped,
            OneOfRange,
            StartMonth,
            OtherEnd,
        ],
    ),
    (
        Libical,
        &[
            MasterAlone,
            NoEnd,
            NoDay,
            CancelledStands,
            FileDefinition,
            LocalDates,
            StartMonth,
            DueIsStart,
        ],
    ),
];

/// The values of a line without its TZID, each in UTC.
fn in_utc(line: &mut String) {
    let (head, values) = line.split_once(':').unwrap();
    let head = head.split(';').filter(|part| !part.starts_with("TZID="));
    let part = |part: &str| match part.starts_with(|c: char| c.is_ascii_digit()) {
        true => format!("{}Z", part.trim_end_matches('Z')),
        false => part.to_string(),
    };
    let value = |value: &str| value.split('/').map(part).collect::<Vec<_>>().join("/");
    let values: Vec<String> = values.split(',').map(value).collect();
    *line = format!(
        "{}:{}",
        head.collect::<Vec<_>>().join(";"),
        values.join(",")
    );
}

impl Habit {
    fn change(self, file: &mut File) {
        match self {
            CancelledStands => file.each(|_, lines| lines.retain(|line| name(line) != "STATUS")),
            MasterAlone => file.each(|_, lines| {
                if has(lines, "RECURRENCE-ID") {
                    lines.clear();
                }
            }),
            LastObject => {
                let mut begins = file.lines.iter();
                let last = begins.rposition(|line| line.eq_ignore_ascii_case("BEGIN:VCALENDAR"));
                file.lines.drain(..last.unwrap_or(0));
            }
            FileDefinition => file.given.defined = true,
            UnknownIsUtc => file.given.other = Some("UTC"),
            LocalDates | LocalPeriods => file.lines("RDATE", |line| {
                if line.contains("TZID=") && (self == LocalDates || line.contains("PERIOD")) {
                    in_utc(line);
                }
            }),
            NoDay => file.each(|kind, lines| {
                // A time at midnight has no length of its own, and one between two dates is
                // as long as between the two midnights.
                for line in lines.iter_mut().filter(|_| kind != "VEVENT") {
                    if line.contains(";VALUE=DATE:") {
                        *line = line.replace(";VALUE=DATE:", ":");
                        let (name, dates) = line.split_once(':').unwrap();
                        let dates = dates.split(',').map(|date| format!("{date}T000000Z"));
                        *line = format!("{name}:{}", dates.collect::<Vec<_>>().join(","));
                    }
                }
            }),
            OtherEnd => file.each(|kind, lines| {
                let other = if kind == "VTODO" { "DTEND" } else { "DUE" };
                lines.retain(|line| name(line) != other);
            }),
            DueIsStart => file.each(|_, lines| {
                if !has(lines, "DTSTART") {
                    for line in lines.iter_mut().filter(|line| name(line) == "DUE") {
                        *line = line.replacen("DUE", "DTSTART", 1);
                    }
                }
            }),
            // It is no change of the file: see `same`.
            NoEnd => {}
            SkipsGap => file.given.setting.gap = cases::Gap::Skip,
            Later => file.given.setting.overlap = cases::Overlap::Later,
            ExactDays => file.lines("DURATION", |line| {
                let parts = line.strip_prefix("DURATION:P");
                let parts = parts.and_then(|rest| {
                    rest.split_once("DT")?
                        .0
                        .parse::<u32>()
                        .ok()
                        .zip(rest.split_once("DT")?.1.split_once('H'))
                });
                if let Some((days, (hours, rest))) = parts {
                    let hours = days * 24 + hours.parse::<u32>().unwrap();
                    *line = format!("DURATION:PT{hours}H{rest}");
                }
            }),
            StartDropped => file.each(|_, lines| {
                let start = lines.iter().find(|line| name(line) == "DTSTART");
                if let Some(start) = start.filter(|_| has(lines, "RDATE") && !has(lines, "RRULE")) {
                    let start = start.replacen("DTSTART", "EXDATE", 1);
                    lines.push(start);
                }
            }),
            UnmatchedDropped => {
                let keys = file.keys();
                file.drop_overrides(&keys, false);
            }
            ExcludedDropped => {
                let kept = file.keys();
                let mut all = file.clone();
                all.each(|_, lines| lines.retain(|line| name(line) != "EXDATE"));
                let mut gone = all.keys();
                for (uid, keys) in &mut gone {
                    let kept = kept.get(uid);
                    keys.retain(|key| kept.is_some_and(|kept| !kept.contains(key)));
                }
                file.drop_overrides(&gone, true);
            }
            BareCancels | BareIgnored => file.each(|_, lines| {
                if has(lines, "RECURRENCE-ID") && !has(lines, "DTSTART") {
                    match self {
                        BareIgnored => lines.clear(),
                        _ => {
                            lines.retain(|line| name(line) != "STATUS");
                            lines.push("STATUS:CANCELLED".into());
                        }
                    }
                }
            }),
            OneOfRange => file.lines("RECURRENCE-ID", |line| {
                let parts = line.split(';');
                let kept = parts.filter(|part| !part.to_ascii_uppercase().starts_with("RANGE="));
                let kept: Vec<&str> = kept.collect();
                // The range can be the last parameter, before the value.
                *line = match (kept.len() < line.split(';').count(), line.rsplit_once(':')) {
                    (true, Some((_, value))) if !kept.join(";").contains(':') => {
                        format!("{}:{value}", kept.join(";"))
                    }
                    (true, _) => kept.join(";"),
                    (false, _) => return,
                };
            }),
            StartMonth => file.each(|_, lines| {
                let start = lines.iter().find(|line| name(line) == "DTSTART");
                let start = start.and_then(|line| line.rsplit(':').next()?.get(4..6));
                let Some(month) = start.map(String::from) else {
                    return;
                };
                for line in lines.iter_mut().filter(|line| name(line) == "RRULE") {
                    let yearly = line.contains("FREQ=YEARLY") && line.contains("BYMONTHDAY=");
                    if yearly && !line.contains("BYMONTH=") {
                        *line += &format!(";BYMONTH={month}");
                    }
                }
            }),
        }
    }

    /// Whether the habit can change the answer for a file. The four that change nothing in
    /// its lines are told by its text.
    fn fits(self, file: &File) -> bool {
        let any = |text: &str| file.lines.iter().any(|line| line.contains(text));
        match self {
            FileDefinition => any("BEGIN:VTIMEZONE"),
            UnknownIsUtc | SkipsGap | Later => any("TZID="),
            NoEnd => true,
            _ => {
                let mut changed = file.clone();
                self.change(&mut changed);
                changed.lines != file.lines
            }
        }
    }
}

// ---------------------------------------------------------------- comparing

/// Whether the rows of a library are those of the profile. A row that the profile refuses, or
/// that the library was not asked for, is no difference here: see [`refusals`].
fn same(ours: &Ours, rows: &[(Key, Row)], library: Library, habits: &[Habit]) -> bool {
    let Ok(ours) = ours else { return false };
    // ical4j has one object, the last.
    let last = ours.keys().map(|key| key.0).max().unwrap_or(0);
    let shift = if library == Ical4j { last } else { 0 };
    let mut theirs: BTreeMap<Key, Vec<&Row>> = BTreeMap::new();
    for ((object, key), row) in rows {
        theirs
            .entry((object + shift, key.clone()))
            .or_default()
            .push(row);
    }
    // A row whose UID the profile refuses can have one with the library.
    let mut refused = ours.iter().filter(|(_, row)| row.is_err());
    let refused = refused.any(|(key, _)| !theirs.contains_key(key));
    // A row without a component of the profile has no occurrence.
    let nothing = |rows: &Vec<&Row>| {
        let nothing = |row: &&Row| matches!(row, Row::Answered(all, _) if all.is_empty());
        rows.iter().all(nothing)
    };
    let missing = theirs
        .iter()
        .any(|(key, rows)| !ours.contains_key(key) && !nothing(rows));
    if missing && !refused {
        return false;
    }
    ours.iter().all(|(key, items)| {
        let (Ok(items), found) = (items, theirs.get(key)) else {
            return true;
        };
        let Some(found) = found else { return false };
        let (mut pairs, mut more) = (vec![], false);
        for row in found {
            match row {
                Row::Answered(all, others) => {
                    pairs.extend(all.iter().copied());
                    more |= others;
                }
                Row::Failed => return false,
                Row::NotAsked => return true,
            }
        }
        let mut items: Vec<Pair> = items.iter().map(|i| (Some(i.1), Some(i.2))).collect();
        items.sort_unstable();
        if habits.contains(&NoEnd) {
            for pair in pairs.iter_mut().filter(|pair| pair.1 == Some(0)) {
                let item = items.iter().find(|item| item.0 == pair.0);
                pair.1 = item.and_then(|item| item.1);
            }
        }
        pairs.sort_unstable();
        if more {
            items.truncate(pairs.len());
        }
        items == pairs
    })
}

/// The fewest habits with which the profile gives what a library returned.
fn habits(input: &Input, ours: &Ours, library: Library, rows: &[(Key, Row)]) -> Option<Vec<Habit>> {
    let lines = ical_reference::unfold(&input.octets).into_iter();
    let file = File {
        lines: lines
            .map(|line| String::from_utf8_lossy(&line.octets).into_owned())
            .collect(),
        given: input.given,
    };
    let own = HABITS.iter().find(|habits| habits.0 == library).unwrap().1;
    let own: Vec<Habit> = own
        .iter()
        .copied()
        .filter(|habit| habit.fits(&file))
        .collect();
    let mut sets: Vec<Vec<Habit>> = (1_u32..1 << own.len())
        .map(|bits| {
            let chosen = own.iter().enumerate().filter(|(n, _)| bits >> n & 1 == 1);
            chosen.map(|(_, habit)| *habit).collect()
        })
        .collect();
    sets.sort_by_key(Vec::len);
    sets.into_iter().find(|set| {
        let mut file = file.clone();
        for habit in set {
            habit.change(&mut file);
        }
        let changed = by_key(file.answer(), &file.octets(), input.set);
        // A habit explains nothing by making the reader refuse a row.
        let faults = |ours: &Ours| {
            ours.iter()
                .flat_map(|o| o.values())
                .filter(|row| row.is_err())
                .count()
        };
        faults(&changed) <= faults(ours) && same(&changed, rows, library, set)
    })
}

// ---------------------------------------------------------------- the outcome for a file

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Outcome {
    /// Every row is that of the profile, and what the profile refuses is refused.
    Same,
    /// The profile refuses the stream or a row, and the library answers.
    Reads,
    /// The profile answers a row at least, and the library refuses the file.
    Refuses,
    /// A row has other occurrences.
    Differs,
    /// The recorder could not ask for a row, and the others are the same.
    NotAsked,
}
use Outcome::*;

struct Found {
    outcome: Outcome,
    /// The faults of the profile where the library answers.
    reads: Vec<String>,
    /// For a difference, the habits that give the library's answer.
    habits: Option<Vec<Habit>>,
}

fn found(input: &Input, library: Library, ours: &Ours, search: bool) -> Found {
    let only = |outcome| Found {
        outcome,
        reads: vec![],
        habits: None,
    };
    let Told::Read(rows) = &input.told[&library] else {
        let answers =
            |ours: &BTreeMap<_, Result<_, _>>| ours.is_empty() || ours.values().any(Result::is_ok);
        return only(match ours {
            Ok(ours) if answers(ours) => Refuses,
            _ => Same,
        });
    };
    let ours_by_key = match ours {
        Ok(ours) => ours,
        Err(fault) => {
            return Found {
                reads: vec![format!("stream {}", fault.0)],
                ..only(Reads)
            }
        }
    };
    let last = ours_by_key.keys().map(|key| key.0).max().unwrap_or(0);
    let shift = if library == Ical4j { last } else { 0 };
    let key = |row: &(Key, Row)| (row.0 .0 + shift, row.0 .1.clone());
    let answered = |row: &&(Key, Row)| matches!(row.1, Row::Answered(..));
    // A row that the library has under another key.
    let others = rows.iter().filter(answered);
    let others = others
        .filter(|row| !ours_by_key.contains_key(&key(row)))
        .count();
    let mut reads = vec![];
    for (own, fault) in ours_by_key {
        let Err(fault) = fault else { continue };
        let mut theirs = rows.iter().filter(|row| key(row) == *own).peekable();
        if theirs.peek().is_none() && others > 0 || theirs.any(|row| answered(&row)) {
            reads.push(fault.0.clone());
        }
    }
    if !same(ours, rows, library, &[]) {
        return Found {
            outcome: Differs,
            reads,
            habits: match search {
                true => habits(input, ours, library, rows),
                false => None,
            },
        };
    }
    let unasked = rows.iter().any(|row| matches!(row.1, Row::NotAsked));
    let outcome = match (reads.is_empty(), unasked) {
        (false, _) => Reads,
        (true, true) => NotAsked,
        (true, false) => Same,
    };
    Found {
        reads,
        ..only(outcome)
    }
}

/// The answer of the profile: that of the model, and the reader gives the same. The faults
/// have the reader's names, as the model can give the class alone.
fn profile(input: &Input) -> Ours {
    let (model, reader) = (
        model(&input.octets, &input.given),
        reader(&input.octets, &input.given),
    );
    for difference in differences(&input.octets, &model, &reader) {
        assert_eq!(
            difference.known,
            Some(Known::Range),
            "{}: {}",
            input.name,
            difference.text
        );
    }
    let mut ours = by_key(model, &input.octets, input.set);
    let theirs = by_key(reader, &input.octets, input.set);
    if let (Ok(ours), Ok(theirs)) = (&mut ours, theirs) {
        for (own, reader) in ours.values_mut().zip(theirs.into_values()) {
            if let (Err(own), Err(reader)) = (own, reader) {
                *own = reader;
            }
        }
    }
    ours
}

/// Whether all the libraries that were asked agree with each other and not with the
/// profile. Then what the profile says instead: its fault, or "answers".
fn against(input: &Input, ours: &Ours, found: &BTreeMap<Library, Found>) -> Option<String> {
    let asked = |library: &Library| match &input.told[library] {
        Told::Refused => true,
        Told::Read(rows) => {
            let text = String::from_utf8_lossy(&input.octets).to_ascii_uppercase();
            // libical was given no override.
            !(*library == Libical && text.contains("RECURRENCE-ID"))
                && !rows.iter().any(|row| matches!(row.1, Row::NotAsked))
        }
    };
    let asked: Vec<Library> = input.told.keys().copied().filter(asked).collect();
    let answer = |library: Library| {
        let Told::Read(rows) = &input.told[&library] else {
            return None;
        };
        let mut all: BTreeMap<&str, Vec<Pair>> = BTreeMap::new();
        for ((_, key), row) in rows {
            let Row::Answered(pairs, _) = row else {
                return None;
            };
            // libical has no end here: see `NoEnd`.
            let pairs = pairs
                .iter()
                .map(|p| if p.1 == Some(0) { (p.0, p.0) } else { *p });
            all.entry(key).or_default().extend(pairs);
        }
        all.values_mut().for_each(|pairs| pairs.sort_unstable());
        Some(all)
    };
    let (&first, others) = asked.split_first()?;
    let apart = asked
        .iter()
        .all(|library| [Reads, Refuses, Differs].contains(&found[library].outcome));
    if others.is_empty() || !apart || others.iter().any(|&other| answer(other) != answer(first)) {
        return None;
    }
    Some(match ours {
        Err(fault) => format!("stream {}", fault.0),
        Ok(rows) => {
            let fault = rows.values().find_map(|row| row.as_ref().err());
            fault.map_or("answers".into(), |fault| fault.0.clone())
        }
    })
}

/// Everything that the tables below pin, for one set of files.
#[derive(Default)]
struct Tally {
    outcomes: BTreeMap<(Library, Outcome), usize>,
    habits: BTreeMap<(Library, Vec<Habit>), usize>,
    reads: BTreeMap<String, [usize; 4]>,
    /// What needs a reason in `OTHER`.
    open: BTreeSet<(Library, Outcome, String)>,
    /// By what the profile says: see [`against`].
    against: BTreeMap<String, BTreeSet<String>>,
    by_file: BTreeMap<String, [Outcome; 4]>,
}

/// The irregular inputs are twelve of each kind, and stand for one.
fn kind(name: &str) -> &str {
    match name.starts_with("irregular-") {
        true => name.trim_end_matches(|c: char| c.is_ascii_digit()),
        false => name,
    }
}

fn reason(library: Library, outcome: Outcome, name: &str) -> Option<usize> {
    let named = |names: &[&str]| names.contains(&name) || names.contains(&kind(name));
    OTHER
        .iter()
        .position(|other| (other.0, other.1) == (library, outcome) && named(other.2))
}

/// The outcomes for a set. `search` looks for habits in the rows of [`OTHER`] too.
fn tally(set: &'static str, wanted: impl Fn(&str) -> bool, search: bool) -> Tally {
    let mut inputs = inputs(&[set]);
    inputs.retain(|input| wanted(&input.name));
    let all = on_every_core(&inputs, |input| {
        let ours = profile(input);
        let of = |library| {
            let search = search || reason(library, Differs, &input.name).is_none();
            (library, found(input, library, &ours, search))
        };
        let found: BTreeMap<Library, Found> = input.told.keys().copied().map(of).collect();
        let against = against(input, &ours, &found);
        (input.name.clone(), found, against)
    });
    let mut out = Tally::default();
    for (name, found, against) in all {
        if let Some(against) = against {
            let kind = kind(&name).to_string();
            out.against.entry(against).or_default().insert(kind);
        }
        let mut outcomes = [NotAsked; 4];
        for (library, found) in found {
            outcomes[library as usize] = found.outcome;
            *out.outcomes.entry((library, found.outcome)).or_default() += 1;
            for fault in found.reads {
                out.reads.entry(fault).or_default()[library as usize] += 1;
            }
            match (found.outcome, found.habits) {
                (Differs, Some(habits)) => *out.habits.entry((library, habits)).or_default() += 1,
                (Differs | Refuses, _) => {
                    out.open.insert((library, found.outcome, name.clone()));
                }
                _ => {}
            }
        }
        out.by_file.insert(name, outcomes);
    }
    out
}

/// The outcomes in the order of [`Outcome`], for each library and set.
const OUTCOMES: [(Library, [[usize; 5]; 4]); 4] = [
    (
        IcalRs,
        [
            [124, 230, 4, 21, 0],
            [144, 55, 1, 5, 0],
            [171, 0, 0, 29, 0],
            [156, 107, 0, 25, 0],
        ],
    ),
    (
        Ical4j,
        [
            [215, 127, 18, 19, 0],
            [186, 11, 6, 2, 0],
            [200, 0, 0, 0, 0],
            [121, 95, 12, 60, 0],
        ],
    ),
    (
        IcalJs,
        [
            [154, 155, 7, 19, 44],
            [134, 46, 1, 7, 17],
            [79, 0, 0, 0, 121],
            [72, 107, 0, 109, 0],
        ],
    ),
    (
        Libical,
        [
            [75, 249, 1, 39, 15],
            [122, 56, 0, 19, 8],
            [59, 0, 0, 141, 0],
            [133, 107, 0, 48, 0],
        ],
    ),
];

/// How many answers a set of habits gives in each set of files, without those in [`LONG`].
#[rustfmt::skip]
const REPRODUCED: &[(Library, &[Habit], [usize; 4])] = &[
    (IcalRs, &[CancelledStands], [4, 0, 0, 0]),
    (IcalRs, &[CancelledStands, OtherEnd], [1, 0, 0, 0]),
    (IcalRs, &[CancelledStands, BareIgnored, UnknownIsUtc], [1, 0, 0, 0]),
    (IcalRs, &[NoDay], [2, 0, 29, 0]),
    (IcalRs, &[DueIsStart], [2, 2, 0, 0]),
    (IcalRs, &[SkipsGap], [2, 0, 0, 12]),
    (IcalRs, &[ExcludedDropped], [0, 1, 0, 0]),
    (IcalRs, &[BareIgnored], [2, 0, 0, 0]),
    (Ical4j, &[CancelledStands], [3, 0, 0, 0]),
    (Ical4j, &[LastObject], [3, 0, 0, 12]),
    (Ical4j, &[LocalPeriods], [0, 0, 0, 24]),
    (Ical4j, &[ExactDays], [0, 0, 0, 12]),
    (Ical4j, &[BareCancels], [4, 0, 0, 0]),
    (Ical4j, &[OneOfRange], [2, 1, 0, 0]),
    (IcalJs, &[CancelledStands], [2, 0, 0, 0]),
    (IcalJs, &[CancelledStands, OtherEnd], [1, 0, 0, 0]),
    (IcalJs, &[Later], [0, 0, 0, 12]),
    (IcalJs, &[StartDropped], [0, 1, 0, 12]),
    (IcalJs, &[UnmatchedDropped], [0, 4, 0, 0]),
    (IcalJs, &[OneOfRange], [1, 0, 0, 0]),
    (IcalJs, &[StartMonth], [0, 0, 0, 12]),
    (Libical, &[MasterAlone], [20, 14, 39, 0]),
    (Libical, &[MasterAlone, CancelledStands], [1, 0, 0, 0]),
    (Libical, &[MasterAlone, LocalDates], [1, 0, 8, 0]),
    (Libical, &[MasterAlone, NoDay], [0, 0, 2, 0]),
    (Libical, &[MasterAlone, NoDay, LocalDates], [0, 0, 1, 0]),
    (Libical, &[MasterAlone, NoEnd], [0, 0, 14, 0]),
    (Libical, &[MasterAlone, NoEnd, LocalDates], [1, 0, 11, 0]),
    (Libical, &[MasterAlone, NoEnd, NoDay], [0, 0, 2, 0]),
    (Libical, &[MasterAlone, NoEnd, NoDay, LocalDates], [0, 0, 1, 0]),
    (Libical, &[LocalDates], [1, 0, 12, 36]),
    (Libical, &[NoDay], [0, 0, 3, 0]),
    (Libical, &[NoDay, LocalDates], [0, 0, 1, 0]),
    (Libical, &[NoEnd], [8, 2, 32, 0]),
    (Libical, &[NoEnd, LocalDates], [0, 0, 12, 0]),
    (Libical, &[NoEnd, NoDay], [0, 0, 3, 0]),
    (Libical, &[NoEnd, DueIsStart], [1, 2, 0, 0]),
    (Libical, &[StartMonth], [0, 0, 0, 12]),
];

/// The answers that no habits give, and the files with an answer of the profile that a
/// library refuses.
const OTHER: &[(Library, Outcome, &[&str], &str)] = &[
    (IcalRs, Refuses, &["byte-order-mark.ics", "icalendar/calendars-bom_calendar.ics"], "It wants the caller to remove U+FEFF (5)."),
    (IcalRs, Refuses, &["lines-that-a-caller-reads.ics", "one-bad-event-of-three.ics"], "A malformed line fails the whole stream. The profile fails its series alone (8)."),
    (IcalRs, Refuses, &["malformed-lines-in-an-alarm.ics"], "The grammar holds in an alarm too (11)."),
    (IcalRs, Differs, &["last-of-equal-overrides.ics"], "The first of two equal overrides stands. The profile takes the later revision, and the later line if they are equal."),
    (IcalRs, Differs, &["leap-second-on-a-date.ics"], "BYSECOND=60 on a DATE start gives January 14 twice. A defect: a set has each instance once."),
    (IcalRs, Differs, &["one-uid-on-three-types.ics", "properties-that-are-skipped.ics", "vobject/Component-VCalendarTest-33.ics"], "One series for each UID, whatever the components are (26)."),
    (IcalRs, Differs, &["uid-with-a-faulty-parameter.ics"], "It reads the override whose UID line the profile refuses, and applies it to the other event."),
    (IcalRs, Differs, &["uid-with-escapes.ics", "uids-equal-once-decoded.ics"], "It drops the backslash before a letter that needs none, and compares the UIDs as they are written (28)."),
    (IcalRs, Differs, &["caldavtester/sharing-peruser-data-inject-1.ics"], "A component with an unknown name and the same UID hides the event. A defect: RFC 5545 §3.6: \"Applications MUST ignore x-comp and iana-comp values they don't recognize\"."),
    (IcalRs, Differs, &["irregular-start-in-gap-"], "DTSTART in the gap stands and isn't counted, so that COUNT gives one more. The profile: DTSTART is the first of the count."),
    (IcalRs, Differs, &["irregular-week-number-without-day-"], "BYWEEKNO without a day gives a second day, June 2, 2013. A defect: the profile inherits the weekday of DTSTART, a Saturday."),
    (Ical4j, Refuses, &["broken-parameters-of-a-skipped-property.ics", "cr-in-a-skipped-property.ics", "skipped-parameters.ics", "parameters-that-the-property-does-not-read.ics"], "It checks the parameters of every property (9)."),
    (Ical4j, Refuses, &["calendar-properties-that-are-skipped.ics", "sequence-and-stamp-of-a-master.ics", "stamp-in-an-unknown-zone.ics", "stamp-with-a-zone.ics", "undated-due-is-not-read.ics", "dates-of-a-dropped-override.ics", "leap-second-on-a-date.ics"], "It reads the value of every property that it knows, also where nothing uses it. The profile: a value counts where it is used."),
    (Ical4j, Refuses, &["empty-lines.ics"], "An empty line is a malformed one (6)."),
    (Ical4j, Refuses, &["lines-that-a-caller-reads.ics", "malformed-lines-in-an-alarm.ics", "one-bad-event-of-three.ics", "uid-with-a-faulty-parameter.ics"], "A malformed line fails the whole stream (8 and 11)."),
    (Ical4j, Refuses, &["names-in-any-case.ics", "lowercase-letters-in-dates.ics", "irregular-names-in-lower-case-"], "It wants BEGIN in capitals, and T and Z of a date. The profile reads them in any case."),
    (Ical4j, Refuses, &["caldavtester/privatecomments-38.ics", "caldavtester/timezoneservice-GB.ics", "caldavtester/timezoneservice-London.ics", "caldavtester/vtodos-5.ics", "icalendar/calendars-empty_RDATE.ics", "icalendar/calendars-parsing_error_in_UTC_offset.ics"], "Its parser ends the stream at a value or a component that the rows don't need. The result file holds no more than the class of the error."),
    (Ical4j, Differs, &["cancelled-start-names-no-zone.ics"], "It asks for the zone of a cancelled override. The profile: nothing uses its DTSTART."),
    (Ical4j, Differs, &["due-in-a-cancelled-override.ics"], "The cancelled override stands, and its DUE is the end of the event (14)."),
    (Ical4j, Differs, &["fold-inside-a-character.ics"], "It decodes each physical line before it unfolds them (1)."),
    (Ical4j, Differs, &["last-of-equal-overrides.ics"], "Both of two equal overrides stand. The profile takes the later line."),
    (Ical4j, Differs, &["one-uid-on-three-types.ics", "properties-that-are-skipped.ics", "vobject/Component-VCalendarTest-33.ics"], "One series for each UID, whatever the components are (26)."),
    (Ical4j, Differs, &["value-types-written-out.ics"], "With the default types written out the master gives nothing. A defect: RFC 5545 §3.2.20 allows VALUE with the default type."),
    (Ical4j, Differs, &["irregular-start-in-gap-"], "DTSTART in the gap moves, and every later day has the moved reading. The profile: the reading of a day comes from the reading that is written."),
    (IcalJs, Refuses, &["broken-parameters-of-a-skipped-property.ics", "sequence-and-stamp-of-a-master.ics"], "It checks the parameters of every property (9)."),
    (IcalJs, Refuses, &["byte-order-mark.ics", "icalendar/calendars-bom_calendar.ics"], "It wants the caller to remove U+FEFF (5)."),
    (IcalJs, Refuses, &["lines-that-a-caller-reads.ics", "malformed-lines-in-an-alarm.ics", "one-bad-event-of-three.ics", "uid-with-a-faulty-parameter.ics"], "A malformed line fails the whole stream (8 and 11)."),
    (IcalJs, Differs, &["added-period.ics", "irregular-rdate-period-duration-", "irregular-rdate-period-end-"], "A period of an RDATE ends the iteration with a TypeError, as its value is no time. This can be the recorder's call: see the README of the recorders."),
    (IcalJs, Differs, &["cancelled-undated-master.ics", "every-instance-cancelled.ics", "irregular-method-undated-", "override-without-times.ics"], "A component without DTSTART ends the call with a TypeError. RFC 5545 §3.6.1 lets a file with METHOD leave it out, and an override starts at its key."),
    (IcalJs, Differs, &["date-end-on-a-missing-midnight.ics"], "An override with DTEND and without DTSTART has no start. The profile: it starts at its key."),
    (IcalJs, Differs, &["dates-of-a-dropped-override.ics"], "It reads the dates of an override that a later revision replaces."),
    (IcalJs, Differs, &["endless-rule.ics"], "The cancelled override has no DTSTART, and ends the call with a TypeError after 30 items."),
    (IcalJs, Differs, &["fold-inside-a-character.ics"], "The recorder decodes the octets before the library unfolds them, which takes text (1)."),
    (IcalJs, Differs, &["last-of-equal-overrides.ics"], "The first of two equal overrides stands. The profile takes the later line."),
    (IcalJs, Differs, &["lowercase-letters-in-dates.ics"], "It compares the text of a key, so that `t` and `z` in lower case name no instance."),
    (IcalJs, Differs, &["quoted-delimiters.ics"], "It ends a parameter at a delimiter in quotes. A defect: RFC 5545 §3.2 allows `;`, `:` and `,` there."),
    (IcalJs, Differs, &["start-in-a-gap-that-is-skipped.ics", "start-in-a-gap.ics", "irregular-rule-through-gap-", "irregular-start-in-gap-"], "A reading in a gap has the offset after it, an hour too early. RFC 5545 §3.3.5: \"using the UTC offset before the gap\"."),
    (IcalJs, Differs, &["until-between-the-instants-of-a-start-that-is-both.ics", "until-between-the-instants-of-a-start-that-is-the-later.ics", "until-between-the-instants-of-a-start.ics"], "A repeated DTSTART is the later instant, which is after UNTIL here. RFC 5545 §3.3.5: \"the first occurrence\"."),
    (IcalJs, Differs, &["calendarserver/test_icalendar-238.ics", "calendarserver/test_icalendar-241.ics", "irregular-end-across-change-"], "The length between DTSTART and DTEND is added to the clock reading, so that an end after a change is an hour off. The profile keeps the exact length."),
    (IcalJs, Differs, &["irregular-week-number-without-day-"], "BYWEEKNO without a day gives nothing at all. The profile gives the weekday of DTSTART."),
    (Libical, Refuses, &["controls-in-skipped-properties.ics"], "NUL ends its text. The profile doesn't look at the value of a skipped property (9)."),
    (Libical, Differs, &["endless-rule.ics"], "An occurrence without a length at the first instant of the window is not in it. The profile has it. The recorder gave no override."),
    (Libical, Differs, &["uid-with-escapes.ics", "uids-equal-once-decoded.ics"], "It drops a backslash with the letter after it that needs none (28)."),
    (Libical, Differs, &["undated-due-is-not-read.ics"], "A second DUE is the start of a to-do without DTSTART (30)."),
    (Libical, Differs, &["until-between-the-instants-of-a-start-that-is-both.ics", "until-between-the-instants-of-a-start-that-is-the-later.ics", "until-between-the-instants-of-a-start.ics"], "The end comes before the start, as it is read in the second pass of the clock and an hour off. A defect."),
    (Libical, Differs, &["vobject/Component-VCalendarTest-33.ics"], "One series for each UID (26)."),
];

/// Where the profile refuses and a library answers: how many files for ical-rs, ical4j,
/// ical.js and libical. The reason is the sentence for the fault in `docs/icalendar.md`, or
/// in `docs/rfc5545.md` for a fault of a rule or of its dates. The profile never drops what
/// it cannot read. These libraries drop it, or read it in some way.
#[rustfmt::skip]
const READS: &[(&str, [usize; 4])] = &[
    ("InputLimit", [2, 1, 1, 2]),
    ("Invalid(ClockRange)", [1, 1, 0, 1]),
    ("Invalid(ClockSyntax)", [3, 1, 1, 3]),
    ("Invalid(ContentLine)", [14, 13, 16, 28]),
    ("Invalid(CountWithUntil)", [1, 1, 0, 1]),
    ("Invalid(DateLength)", [1, 1, 0, 1]),
    ("Invalid(DateOrTime)", [4, 2, 4, 4]),
    ("Invalid(DateParameters)", [4, 0, 3, 4]),
    ("Invalid(DateSyntax)", [1, 1, 1, 1]),
    ("Invalid(DateTimeSyntax)", [14, 3, 5, 14]),
    ("Invalid(DuplicateParameter)", [3, 3, 3, 3]),
    ("Invalid(DuplicateRulePart)", [1, 1, 1, 1]),
    ("Invalid(DuplicateStart)", [2, 2, 2, 2]),
    ("Invalid(DurationSyntax)", [25, 0, 24, 25]),
    ("Invalid(EmptyParameter)", [4, 0, 3, 4]),
    ("Invalid(EmptyRulePart)", [1, 0, 0, 1]),
    ("Invalid(EndNotLater)", [16, 15, 14, 16]),
    ("Invalid(EndWithDuration)", [1, 1, 1, 1]),
    ("Invalid(Frequency)", [3, 0, 0, 3]),
    ("Invalid(IcalMaster)", [16, 16, 15, 16]),
    ("Invalid(IcalRepeated)", [7, 5, 5, 7]),
    ("Invalid(IcalSequence)", [9, 1, 7, 9]),
    ("Invalid(IcalUid)", [17, 16, 16, 16]),
    ("Invalid(MissingFrequency)", [1, 0, 0, 1]),
    ("Invalid(MissingStart)", [6, 6, 2, 6]),
    ("Invalid(NegativeDuration)", [13, 13, 13, 13]),
    ("Invalid(NonAsciiRule)", [1, 0, 0, 1]),
    ("Invalid(OrdinalRange)", [3, 1, 0, 3]),
    ("Invalid(OrdinalSyntax)", [1, 0, 0, 1]),
    ("Invalid(OrdinalWeekday)", [1, 1, 0, 1]),
    ("Invalid(Parameter)", [8, 2, 4, 8]),
    ("Invalid(ParameterQuotes)", [4, 0, 3, 4]),
    ("Invalid(PositionAlone)", [1, 1, 1, 1]),
    ("Invalid(PositionWithoutDate)", [1, 0, 1, 1]),
    ("Invalid(PositiveInteger)", [4, 3, 3, 4]),
    ("Invalid(Property)", [6, 6, 2, 6]),
    ("Invalid(RulePart)", [2, 1, 1, 2]),
    ("Invalid(RuleWhitespace)", [1, 0, 0, 1]),
    ("Invalid(SelectorRange)", [6, 1, 1, 6]),
    ("Invalid(SelectorSyntax)", [4, 1, 1, 4]),
    ("Invalid(Tzid)", [1, 0, 1, 1]),
    ("Invalid(UntilBeforeStart)", [8, 7, 8, 8]),
    ("Invalid(UntilType)", [6, 5, 6, 6]),
    ("Invalid(ValueType)", [1, 0, 1, 1]),
    ("Invalid(WeekNumberFrequency)", [1, 1, 0, 1]),
    ("Invalid(WeekStart)", [1, 0, 0, 1]),
    ("Invalid(Weekday)", [5, 1, 0, 5]),
    ("Invalid(WeeklyMonthDay)", [1, 1, 0, 1]),
    ("Invalid(YearDayFrequency)", [1, 1, 0, 1]),
    ("Invalid(ZeroLength)", [1, 1, 1, 2]),
    ("MissingZone", [45, 19, 44, 44]),
    ("OutOfRange", [2, 1, 1, 2]),
    ("Unsupported(ExpectedUtc)", [3, 1, 3, 3]),
    ("Unsupported(LeapSecond)", [6, 0, 4, 6]),
    ("Unsupported(MixedTimeBases)", [23, 20, 19, 19]),
    ("Unsupported(MultipleRules)", [1, 1, 1, 1]),
    ("Unsupported(Parameter)", [1, 1, 1, 1]),
    ("Unsupported(Property)", [17, 17, 14, 18]),
    ("Unsupported(RulePart)", [2, 0, 1, 2]),
    ("Unsupported(SubdailyDate)", [1, 0, 0, 1]),
    ("Unsupported(ValueType)", [5, 1, 3, 5]),
    ("Unsynchronized", [13, 13, 13, 13]),
    ("stream InputLimit", [3, 3, 3, 3]),
    ("stream Invalid(ContentLine)", [0, 0, 0, 3]),
    ("stream Invalid(IcalRepeated)", [3, 3, 3, 3]),
    ("stream Invalid(IcalStructure)", [27, 14, 27, 35]),
    ("stream Invalid(Parameter)", [1, 0, 0, 1]),
    ("stream Unsupported(IcalScale)", [1, 1, 1, 1]),
    ("stream Unsupported(IcalVersion)", [3, 3, 3, 3]),
    ("stream Unsupported(ValueType)", [1, 1, 1, 1]),
];

/// Every file for which all the libraries that were asked give one answer and the profile
/// another, or none, by what the profile gives. The owner of the profile decides whether to
/// follow them. The text decides until then, and not their number.
const AGAINST: &[(&str, &[&str])] = &[
    ("InputLimit", &["65-parameters.ics"]),
    ("Invalid(ClockSyntax)", &["second-with-a-sign.ics"]),
    (
        "Invalid(ContentLine)",
        &[
            "byte-order-mark-in-an-event.ics",
            "component-that-gives-no-lines.ics",
            "control-in-a-second-key.ics",
            "control-in-a-skipped-parameter.ics",
            "delete-in-a-status.ics",
            "name-with-an-underscore.ics",
            "not-utf-8-in-an-alarm.ics",
            "not-utf-8-in-the-uid.ics",
            "not-utf-8.ics",
            "surrogate-in-utf-8.ics",
        ],
    ),
    ("Invalid(DateOrTime)", &["until-on-no-date.ics"]),
    ("Invalid(DuplicateParameter)", &["value-twice.ics"]),
    (
        "Invalid(DuplicateStart)",
        &["icalendar/calendars-pacific_fiji.ics", "second-start.ics"],
    ),
    (
        "Invalid(EndNotLater)",
        &[
            "end-equal-to-the-start.ics",
            "override-that-ends-when-it-starts.ics",
            "to-do-due-when-it-starts.ics",
        ],
    ),
    (
        "Invalid(EndWithDuration)",
        &["end-and-duration-in-an-override.ics"],
    ),
    ("Invalid(IcalMaster)", &["two-undated-to-dos.ics"]),
    (
        "Invalid(IcalRepeated)",
        &[
            "repeated-status-before-a-bad-rule.ics",
            "second-key-before-the-label.ics",
            "sequence-twice.ics",
            "start-twice.ics",
            "uid-twice.ics",
        ],
    ),
    ("Invalid(IcalSequence)", &["negative-sequence.ics"]),
    (
        "Invalid(IcalUid)",
        &[
            "irregular-no-uid-",
            "no-uid.ics",
            "override-without-a-uid.ics",
            "vobject/Component-VCalendarTest-16.ics",
        ],
    ),
    (
        "Invalid(MissingStart)",
        &[
            "event-without-a-start.ics",
            "journal-with-exdate-and-no-start.ics",
        ],
    ),
    (
        "Invalid(Parameter)",
        &["parameter-name-with-an-underscore.ics"],
    ),
    ("Invalid(PositionAlone)", &["position-alone.ics"]),
    (
        "Invalid(PositiveInteger)",
        &["count-with-a-sign.ics", "interval-with-a-sign.ics"],
    ),
    (
        "Invalid(RulePart)",
        &["rule-that-ends-with-a-semicolon.ics"],
    ),
    ("Invalid(SelectorSyntax)", &["month-with-a-sign.ics"]),
    (
        "Invalid(UntilBeforeStart)",
        &[
            "excluded-label-before-until.ics",
            "until-before-a-start-that-is-skipped.ics",
            "until-before-the-label-of-the-end.ics",
        ],
    ),
    (
        "Invalid(UntilType)",
        &[
            "caldavtester/floating-7.ics",
            "calendarserver/test_icalendar-233.ics",
            "calendarserver/test_icalendar-8.ics",
            "until-of-another-type.ics",
            "vobject/Recur-EventIterator-ExpandFloatingTimesTest-1.ics",
        ],
    ),
    ("Invalid(ZeroLength)", &["zero-duration.ics"]),
    (
        "MissingZone",
        &[
            "icalendar/calendars-america_new_york.ics",
            "icalendar/calendars-issue_722_timezone_transition_ambiguity.ics",
            "second-key-in-an-unknown-zone.ics",
        ],
    ),
    ("Unsupported(ExpectedUtc)", &["empty-stamp.ics"]),
    (
        "Unsupported(MixedTimeBases)",
        &[
            "basis-of-the-end-before-a-second-end.ics",
            "basis-of-the-key-before-a-second-key.ics",
            "date-key-and-a-key-in-an-unknown-zone.ics",
            "key-names-the-zone-before-a-start.ics",
            "utc-start-and-zoned-end-without-a-master.ics",
            "utc-start-and-zoned-end.ics",
        ],
    ),
    ("Unsupported(Parameter)", &["range-this-and-prior.ics"]),
    (
        "Unsupported(Property)",
        &[
            "exdate-in-a-cancelled-override.ics",
            "exrule-in-a-journal.ics",
            "to-do-with-exrule-and-no-start.ics",
        ],
    ),
    ("Unsupported(ValueType)", &["status-as-a-uri.ics"]),
    ("Unsynchronized", &["unsynchronized-start-after-until.ics"]),
    (
        "answers",
        &[
            "cancelled-master.ics",
            "cancelled-override.ics",
            "end-names-the-zone.ics",
            "vobject/Component-VCalendarTest-33.ics",
        ],
    ),
    (
        "stream InputLimit",
        &[
            "65-parameters-of-a-calendar-property.ics",
            "9-open-components-in-an-event.ics",
            "9-open-components.ics",
        ],
    ),
    (
        "stream Invalid(IcalRepeated)",
        &[
            "calscale-twice.ics",
            "method-twice.ics",
            "version-twice.ics",
        ],
    ),
    (
        "stream Invalid(IcalStructure)",
        &[
            "bad-name-in-a-skipped-component.ics",
            "cr-at-the-end-of-the-stream.ics",
            "end-with-a-blank.ics",
            "event-in-an-event.ics",
            "free-busy-in-an-event.ics",
            "ninth-component-is-an-object.ics",
            "object-in-an-alarm.ics",
            "object-in-an-object.ics",
            "to-do-in-a-journal.ics",
        ],
    ),
    ("stream Unsupported(IcalScale)", &["calscale-other.ics"]),
    (
        "stream Unsupported(IcalVersion)",
        &[
            "vcalendar-1.ics",
            "version-range.ics",
            "version-with-a-blank.ics",
        ],
    ),
    (
        "stream Unsupported(ValueType)",
        &["value-type-of-calscale.ics"],
    ),
];

/// The recorded files of each Choice of the profile, with the outcome for ical-rs, ical4j,
/// ical.js and libical. `Same` is the profile's side of the Choice.
///
/// Two Choices have no recorded file, as their inputs are described and not stored: 39 and
/// 40, the limits. No library has a limit of this kind. For 38 no library takes a resolver
/// from its caller, so the name of its file is an unknown one to them.
#[rustfmt::skip]
const CHOICES: &[(u8, &str, [Outcome; 4])] = &[
    (1, "fold-inside-a-character", [Same, Differs, Differs, Same]),
    (2, "not-utf-8", [Reads, Reads, Reads, Reads]),
    (3, "bare-lf", [Same, Same, Same, Same]),
    (4, "last-line-without-end", [Same, Same, Same, Same]),
    (5, "byte-order-mark", [Refuses, Same, Refuses, Same]),
    (6, "empty-lines", [Same, Refuses, Same, Same]),
    (7, "status-with-a-blank", [Same, Same, Same, Same]),
    (7, "version-with-a-blank", [Reads, Reads, Reads, Reads]),
    (8, "prose-in-an-event", [Same, Same, Same, Reads]),
    (9, "broken-parameters-of-a-skipped-property", [Same, Refuses, Refuses, Same]),
    (10, "unknown-property", [Same, Same, Same, Same]),
    (11, "malformed-lines-in-an-alarm", [Refuses, Refuses, Refuses, Same]),
    (12, "caret-escapes", [Reads, Same, Reads, Reads]),
    (12, "quoted-parameters", [Same, Differs, Differs, Differs]),
    (13, "line-feed-in-a-zone-name", [Reads, Same, Reads, Reads]),
    (14, "dtend-in-a-journal", [Reads, Reads, NotAsked, Reads]),
    (14, "dtend-in-a-to-do", [Reads, Reads, NotAsked, Reads]),
    (14, "due-in-a-journal", [Reads, Reads, NotAsked, Reads]),
    (14, "due-in-an-event", [Reads, Reads, Reads, Reads]),
    (14, "due-in-an-override", [Reads, Reads, Reads, Reads]),
    (14, "duration-in-a-journal", [Reads, Reads, NotAsked, Reads]),
    (15, "repeated-status-before-a-bad-rule", [Reads, Reads, Reads, Reads]),
    (15, "sequence-twice", [Reads, Reads, Reads, Reads]),
    (15, "start-twice", [Reads, Reads, Reads, Reads]),
    (15, "two-keys", [Reads, Same, Same, Reads]),
    (15, "uid-twice", [Reads, Reads, Reads, Reads]),
    (15, "version-twice", [Reads, Reads, Reads, Reads]),
    (16, "event-in-an-event", [Reads, Reads, Reads, Reads]),
    (17, "object-not-closed", [Same, Same, Same, Same]),
    (17, "second-object-not-closed", [Same, Same, Same, Reads]),
    (18, "free-busy-and-alarm", [Same, Same, Same, Same]),
    (19, "object-without-components", [Same, Same, Same, Same]),
    (20, "version-missing", [Same, Same, Same, Same]),
    (21, "version-range", [Reads, Reads, Reads, Reads]),
    (22, "no-prodid", [Same, Same, Same, Same]),
    (23, "method-with-a-faulty-parameter", [Reads, Same, Same, Reads]),
    (23, "prose-in-an-object", [Same, Same, Same, Reads]),
    (24, "method-cancel", [Same, Same, Same, Same]),
    (25, "one-uid-in-two-objects", [Same, Differs, NotAsked, NotAsked]),
    (26, "one-uid-on-three-types", [Differs, Differs, NotAsked, Differs]),
    (27, "empty-uid", [Reads, Reads, Reads, Reads]),
    (27, "no-uid", [Reads, Reads, Reads, Reads]),
    (27, "override-without-a-uid", [Reads, Reads, NotAsked, NotAsked]),
    (28, "delimiters-in-a-value", [Same, Same, Same, Same]),
    (28, "uid-with-escapes", [Differs, Same, Same, Differs]),
    (28, "uids-equal-once-decoded", [Differs, Same, Same, Differs]),
    (29, "method-add-with-two-components", [Reads, Reads, Reads, Reads]),
    (29, "two-masters", [Reads, Reads, Reads, Reads]),
    (30, "journal-with-exdate-and-no-start", [Reads, Reads, NotAsked, Reads]),
    (30, "to-do-with-due-alone", [Differs, Same, NotAsked, Differs]),
    (30, "to-do-with-duration-alone", [Same, Same, NotAsked, Same]),
    (30, "to-do-with-rdate-and-no-start", [Reads, Reads, NotAsked, Reads]),
    (31, "to-do-on-a-date", [Differs, Same, NotAsked, Differs]),
    (31, "to-do-without-an-end", [Same, Same, NotAsked, Differs]),
    (32, "override-line-before-the-master", [Reads, Same, Same, Reads]),
    (32, "repeated-status-before-a-bad-rule", [Reads, Reads, Reads, Reads]),
    (33, "fold-removes-one-blank", [Reads, Same, Same, Reads]),
    (34, "sequence-that-is-no-integer", [Reads, Same, Reads, Reads]),
    (34, "stamp-not-in-utc", [Reads, Same, Reads, Reads]),
    (35, "quoted-delimiters", [Same, Same, Differs, Same]),
    (36, "exrule", [Reads, Reads, Reads, Reads]),
    (37, "zone-with-a-slash", [Reads, Same, Reads, Reads]),
    (38, "zone-of-another-name", [Reads, Reads, Reads, Reads]),
    (41, "not-utf-8-in-an-alarm", [Reads, Reads, Reads, Reads]),
    (42, "missing-stamp-is-the-earliest", [Same, Same, Same, Differs]),
    (42, "no-dtstamp", [Same, Same, Same, Same]),
    (43, "component-that-gives-no-lines", [Reads, Reads, Reads, Reads]),
];

const WITHOUT_A_RECORD: [u8; 2] = [39, 40];

/// Each of these files takes a second or more, for the definition of a zone in the file or a
/// rule of every second. The default run leaves them out.
type Habits = &'static [(Library, &'static [Habit])];
#[rustfmt::skip]
const LONG: &[(&str, &str, [Outcome; 4], Habits)] = &[
    ("written", "endless-rule.ics", [Differs, Same, Differs, Differs], &[(IcalRs, &[CancelledStands])]),
    ("vendored", "caldavtester/implicit-recur1-rrule-1.ics", [Differs; 4],
        &[(IcalRs, &[FileDefinition]), (Ical4j, &[FileDefinition]), (IcalJs, &[FileDefinition]), (Libical, &[FileDefinition])]),
    ("vendored", "caldavtester/recurrenceput-22.ics", [Differs; 4],
        &[(IcalRs, &[FileDefinition]), (Ical4j, &[FileDefinition]), (IcalJs, &[FileDefinition]), (Libical, &[FileDefinition])]),
    ("vendored", "caldavtester/errors-40.ics", [Differs; 4],
        &[(IcalRs, &[FileDefinition]), (Ical4j, &[FileDefinition]), (IcalJs, &[FileDefinition, UnmatchedDropped]), (Libical, &[MasterAlone, FileDefinition])]),
];

fn long(name: &str) -> bool {
    LONG.iter().any(|long| long.1 == name)
}

/// Every answer of a library is the profile's, or given by its habits, or has a reason.
#[test]
fn every_recorded_answer_has_its_reason() {
    let all = SETS.map(|set| tally(set, |name| !long(name), false));
    for (library, expected) in OUTCOMES {
        let outcomes = [Same, Reads, Refuses, Differs, NotAsked];
        let count = |set: usize, outcome| all[set].outcomes.get(&(library, outcome)).copied();
        let found = [0, 1, 2, 3].map(|set| outcomes.map(|o| count(set, o).unwrap_or(0)));
        assert_eq!(found, expected, "{library:?}");
    }
    let mut habits: BTreeMap<(Library, &[Habit]), [usize; 4]> = BTreeMap::new();
    let mut reads: BTreeMap<&str, [usize; 4]> = BTreeMap::new();
    let mut against: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    let mut used = BTreeSet::new();
    for (set, tally) in all.iter().enumerate() {
        for ((library, own), count) in &tally.habits {
            habits.entry((*library, own)).or_default()[set] += count;
        }
        for (fault, counts) in &tally.reads {
            let all = reads.entry(fault).or_default();
            (0..4).for_each(|library| all[library] += counts[library]);
        }
        for (what, names) in &tally.against {
            against
                .entry(what)
                .or_default()
                .extend(names.iter().map(String::as_str));
        }
        for (library, outcome, name) in &tally.open {
            let place = reason(*library, *outcome, name);
            let place =
                place.unwrap_or_else(|| panic!("{library:?} {outcome:?} {name}: no reason"));
            used.extend([(place, name.clone()), (place, kind(name).into())]);
        }
    }
    let expected = REPRODUCED
        .iter()
        .map(|&(library, own, counts)| ((library, own), counts));
    assert_eq!(habits, expected.collect());
    assert_eq!(reads, READS.iter().copied().collect());
    let expected = AGAINST
        .iter()
        .map(|(what, names)| (*what, names.iter().copied().collect()));
    assert_eq!(against, expected.collect());
    for (place, (library, _, names, _)) in OTHER.iter().enumerate() {
        for name in names.iter().filter(|name| !long(name)) {
            assert!(
                used.contains(&(place, name.to_string())),
                "{library:?} {name}: no such row"
            );
        }
    }
    for (library, own) in HABITS {
        for habit in own {
            let pinned = REPRODUCED.iter().map(|row| (row.0, row.1));
            let mut all = pinned.chain(LONG.iter().flat_map(|long| long.3.iter().copied()));
            let used = all.any(|row| row.0 == library && row.1.contains(habit));
            assert!(used, "{library:?} {habit:?} is not used");
        }
    }

    // The Choices.
    let written = &all[0].by_file;
    let mut expected = BTreeMap::new();
    for case in sides::cases::ALL.iter().copied().flatten() {
        for &choice in case.choices {
            if let Some(outcomes) = written.get(&format!("{}.ics", case.name)) {
                expected.insert((choice, case.name), *outcomes);
            }
        }
    }
    assert_eq!(
        expected,
        CHOICES.iter().map(|row| ((row.0, row.1), row.2)).collect()
    );
    for choice in 1..=43 {
        let recorded = CHOICES.iter().any(|row| row.0 == choice);
        assert_ne!(
            recorded,
            WITHOUT_A_RECORD.contains(&choice),
            "Choice {choice}"
        );
    }
}

/// The files that take long, and a search for habits in the rows that have a reason of their
/// own. A row that habits give belongs in [`REPRODUCED`].
#[test]
#[ignore = "about 10 seconds"]
fn every_long_file_and_every_search() {
    let others = || OTHER.iter().filter(|other| other.1 == Differs);
    let mut rows = 0;
    for set in SETS {
        let named =
            |names: &[&str], name: &str| names.contains(&name) || names.contains(&kind(name));
        let wanted = |name: &str| others().any(|other| named(other.2, name)) && !long(name);
        let all = tally(set, wanted, true);
        for (library, _, names, _) in others() {
            for name in all.by_file.keys().filter(|name| named(names, name)) {
                let open = all.open.contains(&(*library, Differs, name.clone()));
                // The second row of a kind can be an answer of the profile.
                let same = all.by_file[name][*library as usize] != Differs;
                assert!(open || same, "{library:?} {name}: habits give it");
                rows += usize::from(open);
            }
        }
        for long in LONG.iter().filter(|long| long.0 == set) {
            let all = tally(set, |name| name == long.1, true);
            assert_eq!(all.by_file[long.1], long.2, "{}", long.1);
            let habits: Vec<(Library, &[Habit])> = all
                .habits
                .keys()
                .map(|(library, own)| (*library, &own[..]))
                .collect();
            assert_eq!(habits, long.3, "{}", long.1);
            for (library, outcome, name) in &all.open {
                assert!(
                    reason(*library, *outcome, name).is_some(),
                    "{library:?} {name}"
                );
            }
        }
    }
    assert_eq!(rows, 139, "rows with a reason of their own");
}
