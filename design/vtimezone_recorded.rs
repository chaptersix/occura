//! The recorded offsets of the zones of a file, from ical-rs, ical4j, ical.js and libical,
//! against the zone that `docs/icalendar.md` gives its definitions.
//!
//! The zone is that of the model, and the evaluator is asked for it too: the names, the
//! versions and the offsets in the recorded ranges are the same. Each library's answer then
//! is that zone, or that zone with a few [habits](libraries::Habit) of the library, to the
//! second. An answer that no habits give fails the test. Find its cause in the lines and in
//! the library, and what the profile says of it. Don't give a habit a wider meaning.
//!
//! The recorders and the form of a line are described in `comparisons/ical/README.md`. Rows
//! of the lines, the occurrences of a series, are not compared here.
#[path = "vtimezone_libraries.rs"]
mod libraries;
#[allow(dead_code)]
#[path = "vtimezone_sides.rs"]
mod sides;

use libraries::{as_readings, Definition, Habit, Library, Offsets};
use serde_json::Value;
use sides::vtimezone_reference::{ical_reference as ical, Defined};
use sides::{instant, on_every_core, Definitions, Place, Same};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

const ROOT: &str = env!("CARGO_MANIFEST_DIR");
const SETS: [&str; 3] = ["written", "generated", "vendored"];
const LIBRARIES: [(&str, Library); 4] = [
    ("ical-rs-0.7.3", Library::IcalRs),
    ("ical4j-4.5.2", Library::Ical4j),
    ("icaljs-2.2.1", Library::IcalJs),
    ("libical-4.0.9", Library::Libical),
];

// ---------------------------------------------------------------- the files

/// A component with no zone, for a VCALENDAR without one: the sides are asked by a row.
const PROBE: &[u8] = b"BEGIN:VEVENT\r\nUID:probe\r\nDTSTART:20240101T000000Z\r\nEND:VEVENT\r\n";

fn with_rows(octets: &[u8]) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    let mut rows = false;
    for line in octets.split_inclusive(|&octet| octet == b'\n') {
        let text = String::from_utf8_lossy(line).trim_end().to_uppercase();
        rows |= ["BEGIN:VEVENT", "BEGIN:VTODO", "BEGIN:VJOURNAL"].contains(&text.as_str());
        if text == "END:VCALENDAR" {
            if !rows {
                out.extend(PROBE);
            }
            rows = false;
        }
        out.extend(line);
    }
    out
}

fn octets(line: &Value) -> Vec<u8> {
    if let Some(text) = line["input"].as_str() {
        return text.as_bytes().to_vec();
    }
    let file = line["file"].as_str().expect("a file or an input");
    let paths = ["corpus/written", "corpus/vendored"];
    let mut paths = paths.iter().map(|path| format!("{ROOT}/{path}/{file}"));
    let found = paths.find_map(|path| std::fs::read(path).ok());
    found.unwrap_or_else(|| panic!("{file}"))
}

fn lines(library: &str, set: &str) -> Vec<Value> {
    let path = format!("{ROOT}/results/ical-zones-{library}-{set}.jsonl");
    let text = std::fs::read_to_string(&path).expect(&path);
    let lines = text.lines().map(serde_json::from_str);
    lines.map(|line| line.expect("a line of JSON")).collect()
}

fn id(line: &Value) -> &str {
    let id = line["file"].as_str().or(line["case"].as_str());
    id.expect("a file or a case")
}

// ---------------------------------------------------------------- both sides

enum Ours {
    Zone(Box<(Defined, Definition)>),
    Fault(Place),
}

/// What both sides say of each name that an object of a file defines.
struct File {
    id: String,
    ranges: Vec<(i64, i64)>,
    objects: usize,
    /// By the place of the object and the name. None if the stream has a fault.
    zones: Option<BTreeMap<(usize, String), Ours>>,
}

/// The lines of a set, and whether the evaluator is asked for the zones of the file when a
/// test other than `every_recorded_file` reads it. A zone without an end takes it about 0.3
/// seconds. The files of `written/zones/`
/// are those that `vtimezone_compared.rs` gives both sides, name by name. Of the 12
/// generated files of a kind it reads one. Of the vendored files it reads each fourth that
/// has definitions which no earlier one has. `every_recorded_file` has the others.
fn asked(set: &str) -> Vec<(Value, bool)> {
    let mut read = BTreeSet::new();
    let ask = |line: Value| {
        let number = line["case"]
            .as_str()
            .and_then(|case| case.rsplit('-').next());
        let ask = match number {
            Some(number) => number.parse::<usize>().expect("a number") % 12 == 0,
            None if set == "vendored" => {
                read.insert(definitions(&octets(&line))) && read.len() % 4 == 1
            }
            None => !id(&line).starts_with("zones/"),
        };
        (line, ask)
    };
    lines(LIBRARIES[0].0, set).into_iter().map(ask).collect()
}

/// The lines of the file from each BEGIN:VTIMEZONE to its END.
fn definitions(octets: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(octets);
    let mut inside = false;
    let mut kept = Vec::new();
    for line in text.lines() {
        inside |= line.eq_ignore_ascii_case("BEGIN:VTIMEZONE");
        if inside {
            kept.push(line.to_string());
        }
        inside &= !line.eq_ignore_ascii_case("END:VTIMEZONE");
    }
    kept
}

fn file(line: &Value, evaluated: bool) -> File {
    let octets = with_rows(&octets(line));
    let ranges = line["ranges"].as_array().expect("ranges").iter();
    let end = |value: &Value| instant(value.as_str().expect("an instant"));
    let ranges: Vec<_> = ranges
        .map(|range| (end(&range[0]), end(&range[1])))
        .collect();
    let read = ical::unfold(&octets);
    let (nodes, _) = ical::nest(&read);
    let begins = nodes.iter().filter(|node| node.parent.is_none());
    let begins: Vec<usize> = begins.map(|node| read[node.begin].number).collect();
    let place = |row: usize| begins.iter().filter(|&&begin| begin < row).count() - 1;
    let id = id(line).to_string();
    let differ = |text: String| -> ! { panic!("{id}: model and evaluator: {text}") };
    let zones = Definitions::read(&octets).unwrap_or_else(|text| differ(text));
    let zones = zones.ok().map(|definitions| {
        let mut zones = BTreeMap::new();
        for (row, line) in definitions.rows().into_iter().enumerate() {
            for name in sides::names(&octets) {
                let key = (place(line), name);
                if zones.contains_key(&key) {
                    continue;
                }
                let zone = match evaluated {
                    true => definitions.zone_in(row, &key.1, &ranges),
                    false => Ok(definitions.model(row, &key.1)),
                };
                match zone.unwrap_or_else(|text| differ(text)) {
                    Same::Nothing => None,
                    Same::Zone(zone) => {
                        let end = ranges.last().expect("a range").1 + 2 * 86_400;
                        let definition = Definition::read(&octets, key.0, &key.1, end);
                        let plain = definition.answer(Library::IcalRs, &[], &ranges);
                        assert_eq!(plain, view(&zone, &ranges), "{id}: the base of the habits");
                        zones.insert(key, Ours::Zone(Box::new((zone, definition))))
                    }
                    Same::Fault(fault) => zones.insert(key, Ours::Fault(fault)),
                };
            }
        }
        zones
    });
    File {
        id,
        ranges,
        objects: begins.len(),
        zones,
    }
}

/// The offsets of a zone of the model, as the recorder of ical-rs writes them.
fn view(zone: &Defined, ranges: &[(i64, i64)]) -> Offsets {
    let range = |&(from, to): &(i64, i64)| {
        let changes = zone.changes.iter().copied();
        let inside = changes.filter(|change| change.0 > from && change.0 < to);
        (zone.zone.offset(from), inside.collect())
    };
    ranges.iter().map(range).collect()
}

/// The lines of the first library for a set and, once a test needs it, each file.
struct Set {
    asked: Vec<(Value, bool)>,
    files: Vec<OnceLock<File>>,
}

fn set_of(name: &str) -> &'static Set {
    static FILES: [OnceLock<Set>; 3] = [const { OnceLock::new() }; 3];
    let place = SETS.iter().position(|set| *set == name).expect("a set");
    FILES[place].get_or_init(|| {
        let asked = asked(name);
        let files = asked.iter().map(|_| OnceLock::new()).collect();
        Set { asked, files }
    })
}

/// A file of a set, read once.
fn file_at(set: &str, place: usize) -> &'static File {
    let set = set_of(set);
    let (line, ask) = &set.asked[place];
    set.files[place].get_or_init(|| file(line, *ask))
}

/// The places of all files of a set.
fn every_place(set: &str) -> Vec<usize> {
    (0..set_of(set).asked.len()).collect()
}

/// The files at these places of a set.
fn files(set: &str, places: &[usize]) -> Vec<&'static File> {
    on_every_core(places, |&place| file_at(set, place))
}

// ---------------------------------------------------------------- a library

/// The lines of a library for the files at these places. ical.js has three for each, one for each way of
/// giving it zones. They have the same offsets for a definition, so the first is used.
fn answers(name: &str, library: Library, set: &str, places: &[usize]) -> Vec<Value> {
    let lines = lines(name, set);
    let ways = if library == Library::IcalJs { 3 } else { 1 };
    assert_eq!(lines.len(), ways * set_of(set).asked.len(), "{name} {set}");
    let chunks: Vec<_> = lines.chunks(ways).collect();
    for (&place, file) in places.iter().zip(files(set, places)) {
        let lines = chunks[place];
        assert!(lines.iter().all(|line| id(line) == file.id), "{}", file.id);
        for key in file.zones.iter().flat_map(BTreeMap::keys) {
            let mut answers = lines.iter().map(|line| theirs(line, file, library, key));
            let first = answers.next().expect("a line");
            assert!(answers.all(|answer| answer == first), "{} {key:?}", file.id);
        }
    }
    places
        .iter()
        .map(|&place| chunks[place][0].clone())
        .collect()
}

/// The offsets that a library has for a definition, or the word for having none.
fn theirs(
    line: &Value,
    file: &File,
    library: Library,
    key: &(usize, String),
) -> Result<Offsets, &'static str> {
    if line["status"] != "read" {
        assert_eq!(line["status"], "refused", "{}", file.id);
        return Err("file refused");
    }
    // ical4j returns one calendar, the last.
    let (mut object, name) = (key.0, key.1.as_str());
    if library == Library::Ical4j {
        if object + 1 != file.objects {
            return Err("another object kept");
        }
        object = 0;
    }
    let mut zones = line["zones"].as_array().expect("zones").iter();
    let zone = zones.find(|zone| zone["object"] == object && zone["tzid"] == name);
    let Some(zone) = zone else {
        return Err("name not there");
    };
    match zone["status"].as_str() {
        Some("answered") => {}
        Some("failed") => return Err("failed"),
        Some("stopped") => return Err("stopped"),
        other => panic!("{other:?}"),
    }
    let Some(offsets) = zone["offsets"].as_array() else {
        return Err("no zone");
    };
    assert_eq!(zone["more"], false, "{}", file.id);
    let number = |value: &Value| value.as_i64().expect("an offset");
    let time = |value: &Value| instant(value.as_str().expect("an instant"));
    let change = |change: &Value| (time(&change[0]), number(&change[1]));
    let range = |range: &Value| {
        let changes = range[1].as_array().expect("changes").iter();
        (number(&range[0]), changes.map(change).collect())
    };
    Ok(offsets.iter().map(range).collect())
}

/// The fewest habits with which a library gives an answer.
fn habits(
    definition: &Definition,
    library: Library,
    ranges: &[(i64, i64)],
    theirs: &Offsets,
) -> Option<Vec<Habit>> {
    let all = library.habits();
    let set = |bits: u32| (0..all.len()).filter(move |place| bits >> place & 1 == 1);
    let mut sets: Vec<u32> = (0..1 << all.len()).collect();
    sets.sort_by_key(|bits| bits.count_ones());
    let sets = sets
        .into_iter()
        .map(|bits| set(bits).map(|place| all[place]).collect());
    let mut sets =
        sets.filter(|set: &Vec<Habit>| definition.answer(library, set, ranges) == *theirs);
    sets.next()
}

// ---------------------------------------------------------------- the counts

/// The classes of a set: how many zones of each library agree, differ by some habits or
/// have no answer, and what a library says of a definition that the profile refuses.
fn classes(set: &str, places: &[usize]) -> Vec<String> {
    let files = files(set, places);
    let faults = files.iter().filter(|file| file.zones.is_none()).count();
    let mut classes = vec![format!("{faults} files with a fault of the stream")];
    // By the reason of the profile, the outcomes of each library.
    let mut refused: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for (name, library) in LIBRARIES {
        let lines = answers(name, library, set, places);
        let zones = |place: usize| files[place].zones.iter().flatten().map(move |z| (place, z));
        let zones: Vec<_> = (0..files.len()).flat_map(zones).collect();
        let class = |&(place, (key, ours)): &(usize, (&(usize, String), &Ours))| {
            let file = files[place];
            let theirs = theirs(&lines[place], file, library, key);
            match (ours, theirs) {
                (Ours::Fault(_), Ok(_)) => "answers".into(),
                (_, Err(word)) => word.to_string(),
                (Ours::Zone(zone), Ok(theirs)) => {
                    let habits = habits(&zone.1, library, &file.ranges, &theirs);
                    let habits = habits.unwrap_or_else(|| {
                        let model = view(&zone.0, &file.ranges);
                        let at = format!("{name}, {} {key:?}", file.id);
                        panic!("{at}: not explained\nlibrary {theirs:?}\nmodel {model:?}")
                    });
                    let names = habits.iter().map(|habit| format!("{habit:?}"));
                    let names = names.collect::<Vec<_>>().join(" ");
                    if names.is_empty() {
                        "agrees".into()
                    } else {
                        names
                    }
                }
            }
        };
        let mut zoned: BTreeMap<String, usize> = BTreeMap::new();
        let mut faulty: BTreeMap<(&str, String), usize> = BTreeMap::new();
        for ((_, (_, ours)), class) in zones.iter().zip(on_every_core(&zones, class)) {
            match ours {
                Ours::Zone(_) => *zoned.entry(class).or_default() += 1,
                Ours::Fault((fault, _)) => *faulty.entry((fault, class)).or_default() += 1,
            }
        }
        classes.extend(
            zoned
                .iter()
                .map(|(class, count)| format!("{name}: {count} {class}")),
        );
        let name = name.rsplit_once('-').expect("a version").0;
        for fault in faulty.keys().map(|key| key.0).collect::<BTreeSet<_>>() {
            let own = faulty.iter().filter(|((other, _), _)| *other == fault);
            let own = own.map(|((_, class), count)| format!("{count} {class}"));
            let own = own.collect::<Vec<_>>().join(", ");
            refused
                .entry(fault)
                .or_default()
                .push(format!("{name} {own}"));
        }
    }
    let refused = refused
        .iter()
        .map(|(fault, own)| format!("{fault}: {}", own.join("; ")));
    classes.extend(refused);
    classes
}

#[track_caller]
fn pinned(found: &[String], pinned: &[&str]) {
    let text = found.iter().map(|line| format!("    {line:?},\n"));
    assert_eq!(found, pinned, "found:\n{}", text.collect::<String>());
}

#[test]
#[ignore = "every written file, run by mise run fresh-properties"]
fn written_zones() {
    pinned(&classes("written", &every_place("written")), WRITTEN);
}

#[test]
#[ignore = "every generated file, run by mise run fresh-properties"]
fn generated_zones() {
    pinned(&classes("generated", &every_place("generated")), GENERATED);
}

#[test]
fn vendored_zones() {
    pinned(&classes("vendored", &every_place("vendored")), VENDORED);
}

/// The written and generated files that are compared by default: together they have each
/// class of [`WRITTEN`] and [`GENERATED`], every file of [`AGAINST`] and the files of
/// [`EXAMPLES`] in these sets.
const SAMPLE: &[&str] = &[
    "change-of-rules-0",
    "change-of-rules-1",
    "dates-1",
    "dates-8",
    "known-name-of-some-years-0",
    "known-name-of-some-years-1",
    "not-utf-8-in-a-zone-definition.ics",
    "one-offset-2",
    "two-objects-one-name-1",
    "zone-definition-in-a-to-do.ics",
    "zone-definition-that-disagrees.ics",
    "zones/change-of-an-odd-number-of-seconds.ics",
    "zones/changes-a-second-closer.ics",
    "zones/changes-too-close-in-a-later-year.ics",
    "zones/components-in-a-definition.ics",
    "zones/count-does-not-bound-the-periods.ics",
    "zones/count-of-424-from-1601.ics",
    "zones/definition-in-another-object.ics",
    "zones/definitions-that-differ-as-read.ics",
    "zones/definitions-without-an-observance.ics",
    "zones/every-second-of-a-year-before-the-start.ics",
    "zones/excluded-onset.ics",
    "zones/extra-onset-before-the-start.ics",
    "zones/extra-onsets-at-fault.ics",
    "zones/fault-in-a-first-definition.ics",
    "zones/fault-in-a-third-definition.ics",
    "zones/first-onset-is-the-first-instant.ics",
    "zones/forms-that-are-accepted.ics",
    "zones/name-with-a-blank-at-the-end.ics",
    "zones/name-with-another-backslash.ics",
    "zones/nameless-definition-with-a-fault.ics",
    "zones/not-utf-8-in-an-observance.ics",
    "zones/observances-that-lack-a-property.ics",
    "zones/offsets-at-their-bounds.ics",
    "zones/one-definition-in-two-forms.ics",
    "zones/one-observance-without-an-onset.ics",
    "zones/one-until-in-two-forms.ics",
    "zones/onset-at-the-second-second.ics",
    "zones/onsets-before-the-first-year-over-the-limit.ics",
    "zones/order-of-the-faults-of-one-line.ics",
    "zones/parameters-of-a-start-at-fault.ics",
    "zones/periods-before-a-conflict.ics",
    "zones/periods-of-a-yearly-rule.ics",
    "zones/position-in-the-last-week.ics",
    "zones/position-that-the-last-week-lacks.ics",
    "zones/properties-that-occur-twice.ics",
    "zones/rules-of-an-observance-at-fault.ics",
    "zones/second-rule-of-an-observance.ics",
    "zones/start-that-spends-no-count.ics",
    "zones/starts-of-an-observance-at-fault.ics",
    "zones/until-after-the-last-year.ics",
];

/// The classes of the pinned lines without their numbers.
fn kinds<S: AsRef<str>>(lines: &[S]) -> BTreeSet<String> {
    let word = |counted: &str| {
        let (count, word) = counted.split_once(' ').expect("a number and a class");
        (count.parse::<usize>().expect("a number") > 0).then(|| word.to_string())
    };
    let mut kinds = BTreeSet::new();
    for line in lines {
        let line = line.as_ref();
        let Some((head, rest)) = line.split_once(": ") else {
            let faults = word(line);
            kinds.extend(faults);
            continue;
        };
        if LIBRARIES.iter().any(|(name, _)| *name == head) {
            kinds.extend(word(rest).map(|word| format!("{head}: {word}")));
            continue;
        }
        for own in rest.split("; ") {
            let (library, outcomes) = own.split_once(' ').expect("a library");
            let outcomes = outcomes.split(", ").filter_map(word);
            kinds.extend(outcomes.map(|word| format!("{head}: {library} {word}")));
        }
    }
    kinds
}

fn place_in(set: &str, file: &str) -> Option<usize> {
    let asked = &set_of(set).asked;
    asked.iter().position(|(line, _)| id(line) == file)
}

/// [`SAMPLE`] has every class of the written and the generated files.
#[test]
fn a_sample_of_the_written_and_generated_files() {
    let mut found = 0;
    for (set, pinned) in [("written", WRITTEN), ("generated", GENERATED)] {
        let places: Vec<_> = SAMPLE
            .iter()
            .filter_map(|file| place_in(set, file))
            .collect();
        found += places.len();
        let sample = kinds(&classes(set, &places));
        let all = kinds(pinned);
        let missing: Vec<_> = all.difference(&sample).collect();
        let other: Vec<_> = sample.difference(&all).collect();
        assert!(
            missing.is_empty() && other.is_empty(),
            "{set}: missing {missing:?}, other {other:?}"
        );
    }
    assert_eq!(found, SAMPLE.len(), "a file of the sample is not there");
}

/// The files that the evaluator doesn't read in a test of a whole set.
#[test]
#[ignore = "two minutes of work without optimization, run by mise run fresh-properties"]
fn every_recorded_file() {
    let mut all: Vec<_> = SETS.iter().flat_map(|set| asked(set)).collect();
    all.retain(|(_, ask)| !ask);
    assert_eq!(all.len(), 381);
    on_every_core(&all, |(line, _)| file(line, true));
}

// ---------------------------------------------------------------- the habits

/// One place where a habit shows, and the sentence of `docs/icalendar.md` that decides it.
struct Example {
    habit: Habit,
    library: Library,
    file: &'static str,
    name: &'static str,
    at: &'static str,
    /// The offsets there of the profile and of the library.
    offsets: (i64, i64),
    decides: &'static str,
}

fn at(offsets: &Offsets, ranges: &[(i64, i64)], at: i64) -> i64 {
    let range = ranges
        .iter()
        .position(|range| (range.0..range.1).contains(&at));
    let (first, changes) = &offsets[range.expect("an instant of a range")];
    let last = changes.iter().rev().find(|change| change.0 <= at);
    last.map_or(*first, |change| change.1)
}

/// The recorded offsets of a file and a name, and the file.
fn recorded(library: Library, id: &str, name: &str) -> (&'static File, usize, Offsets) {
    let mut found = SETS
        .iter()
        .filter_map(|set| Some((*set, place_in(set, id)?)));
    let (set, place) = found.next().unwrap_or_else(|| panic!("{id}"));
    let file = file_at(set, place);
    let (version, _) = LIBRARIES
        .iter()
        .find(|own| own.1 == library)
        .expect("a library");
    let ways = if library == Library::IcalJs { 3 } else { 1 };
    let line = &lines(version, set)[place * ways];
    let mut objects = (0..file.objects).map(|object| (object, (object, name.to_string())));
    let zones = file.zones.as_ref().expect("a stream without a fault");
    let (object, key) = objects
        .rfind(|(_, key)| zones.contains_key(key))
        .expect("a definition");
    let theirs = theirs(line, file, library, &key).expect("an answer");
    (file, object, theirs)
}

/// Each habit is needed for the offset of the library at the instant of its example: without
/// it the prediction there is another one. The offset differs from that of the profile, but
/// for `FirstOfATie`. That one hides another habit: DTSTART counts as an onset, of the same
/// instant as the onset of another observance, and libical takes the first of the two. So
/// its offset there is that of the profile.
#[test]
fn an_example_of_each_habit() {
    let text = std::fs::read_to_string(format!("{ROOT}/../docs/icalendar.md")).unwrap();
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut shown = Vec::new();
    for example in EXAMPLES {
        let (habit, library, place) = (example.habit, example.library, instant(example.at));
        let (file, object, theirs) = recorded(library, example.file, example.name);
        let zones = file.zones.as_ref().expect("zones");
        let Ours::Zone(zone) = &zones[&(object, example.name.to_string())] else {
            panic!("{}: no zone", example.file);
        };
        let found = (zone.0.zone.offset(place), at(&theirs, &file.ranges, place));
        assert_eq!(found, example.offsets, "{habit:?}");
        let mut habits = habits(&zone.1, library, &file.ranges, &theirs).expect("habits");
        habits.retain(|other| *other != habit);
        let without = zone.1.answer(library, &habits, &file.ranges);
        assert_ne!(
            at(&without, &file.ranges, place),
            found.1,
            "{habit:?}: needed"
        );
        assert!(
            text.contains(example.decides),
            "{habit:?}: {}",
            example.decides
        );
        shown.push((library, habit));
    }
    let all = LIBRARIES
        .iter()
        .flat_map(|(_, library)| library.habits().iter().map(|habit| (*library, *habit)));
    assert_eq!(shown, all.collect::<Vec<_>>());
}

// ---------------------------------------------------------------- all against the profile

/// The definitions of these files for which every library has the same offsets, and Occura
/// others or none, and the files that every library reads and Occura refuses.
fn against(set: &str, places: &[usize]) -> Vec<String> {
    let mut found = Vec::new();
    let files = files(set, places);
    let all = LIBRARIES.map(|(name, library)| (library, answers(name, library, set, places)));
    for (place, file) in files.iter().enumerate() {
        let read = all
            .iter()
            .all(|(_, lines)| lines[place]["status"] == "read");
        if file.zones.is_none() && read {
            found.push(format!("{}: a fault of the stream", file.id));
        }
        for (key, ours) in file.zones.iter().flatten() {
            let answers = all
                .each_ref()
                .map(|(library, lines)| theirs(&lines[place], file, *library, key));
            let zone = matches!(ours, Ours::Zone(_));
            let silent = answers.iter().all(Result::is_err);
            assert!(!(zone && silent), "{}: every library refuses it", file.id);
            let [Ok(first), Ok(second), Ok(js), Ok(fourth)] = &answers else {
                continue;
            };
            let ranges = 0..file.ranges.len();
            let ways = [Some(false), Some(true), None].map(|zero| match zero {
                Some(zero) => as_readings(first, &file.ranges, zero),
                None => first.clone(),
            });
            let same = |place: usize| ways.iter().any(|way| way[place] == js[place]);
            if first != second || second != fourth || !ranges.clone().all(same) {
                continue;
            }
            let word = match ours {
                Ours::Zone(zone) if view(&zone.0, &file.ranges) == *first => continue,
                Ours::Zone(_) => "another zone",
                Ours::Fault((fault, _)) => fault,
            };
            found.push(format!("{} {}: {word}", file.id, key.1));
        }
    }
    found
}

/// The list of [`against`] for every file. Three of the libraries give the offsets. Those of
/// ical.js are what its way of asking makes of the same offsets.
#[test]
#[ignore = "every file, run by mise run fresh-properties"]
fn all_libraries_against_the_profile() {
    let found = SETS.iter().flat_map(|set| against(set, &every_place(set)));
    pinned(&found.collect::<Vec<_>>(), AGAINST);
}

/// The same list from the vendored files and [`SAMPLE`].
#[test]
fn all_libraries_against_the_profile_in_the_sample() {
    let found = SETS.iter().flat_map(|set| {
        let places = match *set {
            "vendored" => every_place(set),
            _ => SAMPLE
                .iter()
                .filter_map(|file| place_in(set, file))
                .collect(),
        };
        let mut places = places;
        places.sort_unstable();
        against(set, &places)
    });
    pinned(&found.collect::<Vec<_>>(), AGAINST);
}

// ---------------------------------------------------------------- the bundled data

/// The offsets from 2000 through 2025 of each vendored definition whose name is one of the
/// bundled zone data, without the prefix of libical, against that data.
#[test]
fn vendored_definitions_of_bundled_names() {
    const PREFIX: &str = "/citadel.org/20261107_1/";
    let range = (instant("20000101T000000Z"), instant("20260101T000000Z"));
    let mut same = 0;
    let mut found: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    for file in files("vendored", &every_place("vendored")) {
        for (key, ours) in file.zones.iter().flatten() {
            let bundled = ical::iana(key.1.strip_prefix(PREFIX).unwrap_or(&key.1));
            let (zone, bundled) = match (ours, &bundled) {
                (Ours::Zone(zone), Ok(bundled)) => (zone, bundled),
                (Ours::Zone(_), Err(_)) => {
                    let class = found.entry("no such name".into());
                    class.or_default().push(&file.id);
                    continue;
                }
                (Ours::Fault((fault, _)), _) => {
                    let class = found.entry(format!("{} refused, {fault}", key.1));
                    class.or_default().push(&file.id);
                    continue;
                }
            };
            let zone = &zone.0.zone;
            let edges = [zone, bundled].map(|zone| zone.changes().into_iter().map(|c| c.0));
            let mut edges: Vec<i64> = edges.into_iter().flatten().collect();
            edges.retain(|&at| range.0 < at && at < range.1);
            edges.push(range.0);
            edges.sort_unstable();
            let differ = |at: &i64| zone.offset(*at) != bundled.offset(*at);
            let differ: Vec<i64> = edges.into_iter().filter(differ).collect();
            let (Some(first), Some(last)) = (differ.first(), differ.last()) else {
                same += 1;
                continue;
            };
            let day = |at: &i64| {
                chrono::DateTime::from_timestamp(*at, 0)
                    .unwrap()
                    .date_naive()
            };
            let class = format!("{} from {}, last {}", key.1, day(first), day(last));
            found.entry(class).or_default().push(&file.id);
        }
    }
    let mut lines = vec![format!("{same} the same")];
    lines.extend(
        found
            .iter()
            .map(|(class, ids)| format!("{class}: {}", ids.len())),
    );
    pinned(&lines, &BUNDLED.map(|(line, _)| line));
}

// ---------------------------------------------------------------- what is pinned

/// The files whose stream has a fault are not compared. For a zone of the profile a line has
/// the habits of a library, or why it has no answer. For a fault of the profile it has what
/// each library does, whose answer then has nothing to be compared with.
const WRITTEN: &[&str] = &[
    "4 files with a fault of the stream",
    "ical-rs-0.7.3: 5 DatabaseAround",
    "ical-rs-0.7.3: 2 ReadingOrder",
    "ical-rs-0.7.3: 25 StartCounts",
    "ical-rs-0.7.3: 2 UntilAsReading",
    "ical-rs-0.7.3: 91 agrees",
    "ical-rs-0.7.3: 2 file refused",
    "ical-rs-0.7.3: 1 name not there",
    "ical4j-4.5.2: 1 EarlyDatesDropped",
    "ical4j-4.5.2: 10 StartCounts",
    "ical4j-4.5.2: 2 StartCounts YearlyFromNow",
    "ical4j-4.5.2: 94 agrees",
    "ical4j-4.5.2: 2 another object kept",
    "ical4j-4.5.2: 18 file refused",
    "ical4j-4.5.2: 1 name not there",
    "icaljs-2.2.1: 3 InstantAsReading",
    "icaljs-2.2.1: 83 InstantAsReading ZeroBefore",
    "icaljs-2.2.1: 1 InstantAsReading ZeroBefore MissingDayRolled",
    "icaljs-2.2.1: 2 InstantAsReading ZeroBefore OffsetsWrapped",
    "icaljs-2.2.1: 3 InstantAsReading ZeroBefore SecondsLost OffsetsWrapped",
    "icaljs-2.2.1: 3 InstantAsReading ZeroBefore StartDropped",
    "icaljs-2.2.1: 1 InstantAsReading ZeroBefore TimesGivenUp",
    "icaljs-2.2.1: 1 PositionUnread",
    "icaljs-2.2.1: 1 SecondsLost",
    "icaljs-2.2.1: 2 ZeroBefore",
    "icaljs-2.2.1: 4 agrees",
    "icaljs-2.2.1: 1 failed",
    "icaljs-2.2.1: 4 file refused",
    "icaljs-2.2.1: 19 stopped",
    "libical-4.0.9: 1 LowercaseUnread",
    "libical-4.0.9: 2 LowercaseUnread LastDefinition",
    "libical-4.0.9: 1 SearchGivenUp",
    "libical-4.0.9: 23 StartCounts",
    "libical-4.0.9: 2 StartCounts FirstOfATie",
    "libical-4.0.9: 97 agrees",
    "libical-4.0.9: 1 no zone",
    "libical-4.0.9: 1 stopped",
    "InputLimit: ical-rs 24 answers; ical4j 23 answers, 1 file refused; icaljs 8 answers, 16 stopped; libical 24 answers",
    "Invalid(ContentLine): ical-rs 7 file refused; ical4j 7 file refused; icaljs 7 file refused; libical 7 answers",
    "Invalid(CountWithUntil): ical-rs 1 answers; ical4j 1 file refused; icaljs 1 file refused; libical 1 answers",
    "Invalid(DateOrTime): ical-rs 7 answers; ical4j 7 file refused; icaljs 6 answers, 1 file refused; libical 7 answers",
    "Invalid(DateTimeSyntax): ical-rs 12 answers; ical4j 12 file refused; icaljs 7 answers, 4 failed, 1 file refused; libical 12 answers",
    "Invalid(DuplicateParameter): ical-rs 1 file refused; ical4j 1 file refused; icaljs 1 file refused; libical 1 answers",
    "Invalid(DuplicateRulePart): ical-rs 1 answers; ical4j 1 file refused; icaljs 1 file refused; libical 1 answers",
    "Invalid(EmptyParameter): ical-rs 1 file refused; ical4j 1 file refused; icaljs 1 file refused; libical 1 answers",
    "Invalid(EmptyRulePart): ical-rs 1 answers; ical4j 1 file refused; icaljs 1 file refused; libical 1 answers",
    "Invalid(Frequency): ical-rs 1 answers; ical4j 1 file refused; icaljs 1 file refused; libical 1 answers",
    "Invalid(IcalConflict): ical-rs 16 answers; ical4j 15 answers, 1 file refused; icaljs 16 answers; libical 16 answers",
    "Invalid(IcalObservance): ical-rs 4 answers, 2 file refused; ical4j 4 answers, 2 file refused; icaljs 4 answers, 2 file refused; libical 6 answers",
    "Invalid(IcalOffset): ical-rs 31 answers; ical4j 31 file refused; icaljs 17 answers, 14 failed; libical 31 answers",
    "Invalid(IcalOnset): ical-rs 8 answers; ical4j 8 file refused; icaljs 6 answers, 2 failed; libical 8 answers",
    "Invalid(IcalRepeated): ical-rs 3 answers, 1 file refused; ical4j 3 answers, 1 file refused; icaljs 3 answers, 1 file refused; libical 4 answers",
    "Invalid(MissingFrequency): ical-rs 1 answers; ical4j 1 file refused; icaljs 1 file refused; libical 1 answers",
    "Invalid(MissingStart): ical-rs 3 answers; ical4j 3 file refused; icaljs 3 answers; libical 3 answers",
    "Invalid(NonAsciiRule): ical-rs 1 answers; ical4j 1 file refused; icaljs 1 file refused; libical 1 answers",
    "Invalid(Parameter): ical-rs 1 file refused; ical4j 1 file refused; icaljs 1 file refused; libical 1 answers",
    "Invalid(ParameterQuotes): ical-rs 1 file refused; ical4j 1 file refused; icaljs 1 file refused; libical 1 answers",
    "Invalid(PositionAlone): ical-rs 1 answers; ical4j 1 file refused; icaljs 1 file refused; libical 1 answers",
    "Invalid(PositiveInteger): ical-rs 1 answers; ical4j 1 file refused; icaljs 1 file refused; libical 1 answers",
    "Invalid(Property): ical-rs 1 answers, 3 file refused; ical4j 1 answers, 3 file refused; icaljs 1 answers, 3 file refused; libical 4 answers",
    "Invalid(RulePart): ical-rs 1 answers; ical4j 1 file refused; icaljs 1 file refused; libical 1 answers",
    "Invalid(RuleWhitespace): ical-rs 1 answers; ical4j 1 file refused; icaljs 1 file refused; libical 1 answers",
    "Invalid(SelectorRange): ical-rs 1 answers; ical4j 1 file refused; icaljs 1 file refused; libical 1 answers",
    "Invalid(UntilType): ical-rs 2 answers; ical4j 2 file refused; icaljs 2 file refused; libical 2 answers",
    "Invalid(WeeklyMonthDay): ical-rs 1 answers; ical4j 1 file refused; icaljs 1 file refused; libical 1 answers",
    "Unsupported(LeapSecond): ical-rs 5 answers; ical4j 5 file refused; icaljs 3 answers, 2 file refused; libical 5 answers",
    "Unsupported(MultipleRules): ical-rs 1 answers, 1 file refused; ical4j 1 answers, 1 file refused; icaljs 1 answers, 1 file refused; libical 2 answers",
    "Unsupported(RulePart): ical-rs 1 answers; ical4j 1 file refused; icaljs 1 file refused; libical 1 answers",
    "Unsupported(TransitionSpacing): ical-rs 2 answers; ical4j 2 answers; icaljs 2 answers; libical 2 answers",
    "Unsupported(ValueType): ical-rs 3 answers, 3 file refused; ical4j 6 file refused; icaljs 2 answers, 4 file refused; libical 6 answers",
];

const GENERATED: &[&str] = &[
    "0 files with a fault of the stream",
    "ical-rs-0.7.3: 44 DatabaseAround",
    "ical-rs-0.7.3: 7 UntilAsReading",
    "ical-rs-0.7.3: 117 agrees",
    "ical4j-4.5.2: 5 YearlyFromNow",
    "ical4j-4.5.2: 151 agrees",
    "ical4j-4.5.2: 12 another object kept",
    "icaljs-2.2.1: 136 InstantAsReading ZeroBefore",
    "icaljs-2.2.1: 5 InstantAsReading ZeroBefore StartDropped",
    "icaljs-2.2.1: 11 InstantAsReading ZeroBefore StartDropped FirstDateOnly",
    "icaljs-2.2.1: 7 StartDropped",
    "icaljs-2.2.1: 1 StartDropped FirstDateOnly",
    "icaljs-2.2.1: 8 agrees",
    "libical-4.0.9: 168 agrees",
];

const VENDORED: &[&str] = &[
    "4 files with a fault of the stream",
    "ical-rs-0.7.3: 9 DatabaseAround",
    "ical-rs-0.7.3: 3 StartCounts",
    "ical-rs-0.7.3: 21 StartCounts DatabaseAround",
    "ical-rs-0.7.3: 18 UntilAsReading",
    "ical-rs-0.7.3: 25 agrees",
    "ical-rs-0.7.3: 1 file refused",
    "ical4j-4.5.2: 21 StartCounts",
    "ical4j-4.5.2: 2 YearlyFromNow",
    "ical4j-4.5.2: 48 agrees",
    "ical4j-4.5.2: 6 file refused",
    "icaljs-2.2.1: 40 InstantAsReading ZeroBefore",
    "icaljs-2.2.1: 5 InstantAsReading ZeroBefore SecondsLost",
    "icaljs-2.2.1: 7 InstantAsReading ZeroBefore StartDropped",
    "icaljs-2.2.1: 20 InstantAsReading ZeroBefore StartDropped SecondsLost",
    "icaljs-2.2.1: 1 InstantAsReading ZeroBefore StartDropped SecondsLost OffsetsWrapped",
    "icaljs-2.2.1: 1 ZeroBefore",
    "icaljs-2.2.1: 1 agrees",
    "icaljs-2.2.1: 2 file refused",
    "libical-4.0.9: 24 StartCounts",
    "libical-4.0.9: 53 agrees",
    "Invalid(IcalOffset): ical-rs 1 answers; ical4j 1 file refused; icaljs 1 answers; libical 1 answers",
];

/// The one zone of these is in the last week of the year 9999. Three libraries count its
/// start, and ical.js every day of the week.
const AGAINST: &[&str] = &[
    "not-utf-8-in-a-zone-definition.ics: a fault of the stream",
    "zone-definition-in-a-to-do.ics: a fault of the stream",
    "zones/changes-a-second-closer.ics Depot: Unsupported(TransitionSpacing)",
    "zones/changes-too-close-in-a-later-year.ics Depot: Unsupported(TransitionSpacing)",
    "zones/count-does-not-bound-the-periods.ics Depot: InputLimit",
    "zones/definitions-that-differ-as-read.ics D1: Invalid(IcalConflict)",
    "zones/definitions-that-differ-as-read.ics D2: Invalid(IcalConflict)",
    "zones/definitions-that-differ-as-read.ics D3: Invalid(IcalConflict)",
    "zones/definitions-that-differ-as-read.ics D5: Invalid(IcalConflict)",
    "zones/definitions-that-differ-as-read.ics D6: Invalid(IcalConflict)",
    "zones/definitions-that-differ-as-read.ics D7: Invalid(IcalConflict)",
    "zones/definitions-that-differ-as-read.ics D8: Invalid(IcalConflict)",
    "zones/definitions-that-differ-as-read.ics D9: Invalid(IcalConflict)",
    "zones/excluded-onset.ics Depot: Invalid(Property)",
    "zones/not-utf-8-in-an-observance.ics: a fault of the stream",
    "zones/position-in-the-last-week.ics Depot: another zone",
    "zones/position-that-the-last-week-lacks.ics Depot: Invalid(IcalObservance)",
    "zones/properties-that-occur-twice.ics D2: Invalid(IcalRepeated)",
    "zones/properties-that-occur-twice.ics D3: Invalid(IcalRepeated)",
    "zones/second-rule-of-an-observance.ics Depot: Unsupported(MultipleRules)",
];

const MODERN: &str =
    "Its rules are those from 2007 on. Before the first onset its winter offset holds.";
const OLD: &str =
    "Its rules are those before 2007, without an end. Its two starts are not in their \
     rules, so the first onset is that of October 2000, and the summer offset holds before it.";

/// The name, the first and the last day with a change at which the two differ, the number of
/// files, and why.
const BUNDLED: [(&str, &str); 13] = [
    ("39 the same", ""),
    (
        "America/Los_Angeles from 2000-04-02, last 2006-04-02: 3",
        MODERN,
    ),
    ("America/Montreal from 2000-01-01, last 2025-10-26: 1", OLD),
    (
        "America/St_Johns from 2000-04-02, last 2025-11-02: 1",
        "Its winter rule ends in 2006 and its summer rule begins in 2007.",
    ),
    (
        "Brazil/East from 2000-01-01, last 2018-11-04: 1",
        "It has a few onsets as RDATE values and no rule.",
    ),
    (
        "Europe/Berlin from 2000-03-26, last 2025-03-30: 1",
        "Its one observance is the winter time.",
    ),
    (
        "Europe/Prague refused, Invalid(IcalOffset): 1",
        "Its offset has 57 hours.",
    ),
    (
        "GMT from 2000-01-01, last 2025-04-06: 1",
        "The rules are those of London, with summer time.",
    ),
    ("US/Eastern from 2000-01-01, last 2025-10-26: 18", OLD),
    ("US/Mountain from 2000-01-01, last 2025-10-26: 1", OLD),
    ("US/Pacific from 2000-01-01, last 2025-10-26: 1", OLD),
    ("US/Pacific from 2000-04-02, last 2006-04-02: 3", MODERN),
    (
        "no such name: 7",
        "Names of Windows, of the writer or with another prefix.",
    ),
];

const EXAMPLES: &[Example] = &[
    Example {
        habit: Habit::StartCounts,
        library: Library::IcalRs,
        file: "zones/count-of-424-from-1601.ics",
        name: "Depot",
        at: "16010101T010000Z",
        offsets: (3_600, 7_200),
        decides: "A start that its rule does not generate is no onset and does not spend COUNT.",
    },
    Example {
        habit: Habit::DatabaseAround,
        library: Library::IcalRs,
        file: "zone-definition-that-disagrees.ics",
        name: "Asia/Tokyo",
        at: "19980101T000000Z",
        offsets: (-18_000, 32_400),
        decides: "Before the first onset the TZOFFSETFROM of that onset holds.",
    },
    Example {
        habit: Habit::UntilAsReading,
        library: Library::IcalRs,
        file: "zones/one-until-in-two-forms.ics",
        name: "Depot",
        at: "20250330T010000Z",
        offsets: (7_200, 3_600),
        decides: "With UNTIL they are those with l − *from(o)* ≤ UNTIL, inclusive.",
    },
    Example {
        habit: Habit::ReadingOrder,
        library: Library::IcalRs,
        file: "zones/first-onset-is-the-first-instant.ics",
        name: "Depot",
        at: "20230101T000000Z",
        offsets: (46_800, -39_600),
        decides: "The onsets of all observances are taken together, in the order of time",
    },
    Example {
        habit: Habit::StartCounts,
        library: Library::Ical4j,
        file: "zones/count-of-424-from-1601.ics",
        name: "Depot",
        at: "16010101T010000Z",
        offsets: (3_600, 7_200),
        decides: "A start that its rule does not generate is no onset and does not spend COUNT.",
    },
    Example {
        habit: Habit::YearlyFromNow,
        library: Library::Ical4j,
        file: "change-of-rules-0",
        name: "Annex/East",
        at: "20270328T090000Z",
        offsets: (-21_600, -25_200),
        decides: "With UNTIL they are those with l − *from(o)* ≤ UNTIL, inclusive.",
    },
    Example {
        habit: Habit::EarlyDatesDropped,
        library: Library::Ical4j,
        file: "zones/extra-onset-before-the-start.ics",
        name: "Depot",
        at: "20220101T000000Z",
        offsets: (3_600, 7_200),
        decides: "*dates(o)* are the values of its RDATE lines, also those before *start(o)*.",
    },
    Example {
        habit: Habit::InstantAsReading,
        library: Library::IcalJs,
        file: "zones/onset-at-the-second-second.ics",
        name: "Depot",
        at: "00010101T000000Z",
        offsets: (-1, 7_200),
        decides: "to(o) for the last onset x ≤ t, where x is an onset of o",
    },
    Example {
        habit: Habit::ZeroBefore,
        library: Library::IcalJs,
        file: "zones/change-of-an-odd-number-of-seconds.ics",
        name: "Depot",
        at: "18980101T000000Z",
        offsets: (561, 0),
        decides: "Before the first onset the TZOFFSETFROM of that onset holds.",
    },
    Example {
        habit: Habit::StartDropped,
        library: Library::IcalJs,
        file: "known-name-of-some-years-1",
        name: "Europe/London",
        at: "20100328T010000Z",
        offsets: (3_600, 0),
        decides: "labels(o) = {start(o)} ∪ dates(o) if o has no RRULE",
    },
    Example {
        habit: Habit::SecondsLost,
        library: Library::IcalJs,
        file: "zones/offsets-at-their-bounds.ics",
        name: "D7",
        at: "20220101T000000Z",
        offsets: (-1, 0),
        decides: "optionally two of seconds from 00 to 59",
    },
    Example {
        habit: Habit::FirstDateOnly,
        library: Library::IcalJs,
        file: "dates-8",
        name: "Depot",
        at: "20100328T020000Z",
        offsets: (3_600, 0),
        decides: "RDATE holds one or more, separated by commas.",
    },
    Example {
        habit: Habit::OffsetsWrapped,
        library: Library::IcalJs,
        file: "zones/offsets-at-their-bounds.ics",
        name: "D9",
        at: "20240101T000000Z",
        offsets: (82_800, -14_400),
        decides: "two digits of hours from 00 to 23",
    },
    Example {
        habit: Habit::MissingDayRolled,
        library: Library::IcalJs,
        file: "zones/one-observance-without-an-onset.ics",
        name: "Depot",
        at: "19000302T000000Z",
        offsets: (7_200, 21_600),
        decides: "generates from *start(o)* as a floating start",
    },
    Example {
        habit: Habit::PositionUnread,
        library: Library::IcalJs,
        file: "zones/position-in-the-last-week.ics",
        name: "Depot",
        at: "99991227T000000Z",
        offsets: (0, 3_600),
        decides: "Days outside years 1 to 9999 take no position in a BYSETPOS",
    },
    Example {
        habit: Habit::TimesGivenUp,
        library: Library::IcalJs,
        file: "zones/every-second-of-a-year-before-the-start.ics",
        name: "Depot",
        at: "20250330T020000Z",
        offsets: (7_200, 3_600),
        decides: "With COUNT they are the first COUNT of these.",
    },
    Example {
        habit: Habit::StartCounts,
        library: Library::Libical,
        file: "zones/count-of-424-from-1601.ics",
        name: "Depot",
        at: "16010101T010000Z",
        offsets: (3_600, 7_200),
        decides: "A start that its rule does not generate is no onset and does not spend COUNT.",
    },
    Example {
        habit: Habit::LowercaseUnread,
        library: Library::Libical,
        file: "zones/forms-that-are-accepted.ics",
        name: "Depot",
        at: "20220101T000000Z",
        offsets: (7_200, 3_600),
        decides: "it is not eight digits, `T` or `t` and six digits",
    },
    Example {
        habit: Habit::LastDefinition,
        library: Library::Libical,
        file: "zones/one-definition-in-two-forms.ics",
        name: "Depot",
        at: "20250330T010000Z",
        offsets: (7_200, 3_600),
        decides: "If all are equal, the first is used.",
    },
    // The start that counts has the offset 3,600 at the instant of an onset with 7,200.
    Example {
        habit: Habit::FirstOfATie,
        library: Library::Libical,
        file: "zones/periods-of-a-yearly-rule.ics",
        name: "Depot",
        at: "20250330T010000Z",
        offsets: (7_200, 7_200),
        decides: "A start that its rule does not generate is no onset and does not spend COUNT.",
    },
    Example {
        habit: Habit::SearchGivenUp,
        library: Library::Libical,
        file: "zones/every-second-of-a-year-before-the-start.ics",
        name: "Depot",
        at: "20250102T024641Z",
        offsets: (3_600, 7_200),
        decides: "With COUNT they are the first COUNT of these.",
    },
];
