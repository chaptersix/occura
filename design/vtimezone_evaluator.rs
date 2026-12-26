//! The zones that the evaluator makes of VTIMEZONE components, against the cases
//! derived by hand in `vtimezone_cases.rs`, and properties over generated
//! definitions.
//!
//! No model has a part here. If a case and the evaluator differ, "Zones from a
//! VTIMEZONE" of docs/icalendar.md decides. Report it, and change neither. See
//! "Calendar files" in docs/testing.md.
//!
//! Every row is compiled by `Event::compile_with` in the mode of its case, with one
//! `FileZones` for the rows of a file. The zones that a case states are those of
//! `Event::defined_zone`.
#[allow(dead_code)]
#[path = "corpus/written/cases.rs"]
mod cases;
#[allow(dead_code)]
#[path = "kit.rs"]
mod kit;
#[allow(dead_code)]
mod vtimezone_cases;

use cases::{Answer, Expect, Gives, Kind, Part, Row, Setting, Source};
use occura::recurrence::ical::{self, Event, FileZones, Stream};
use occura::recurrence::{
    Error, Gap, IanaZones, Instant, Limits, LocalDateTime, LocalMapping, Overlap, Policy, RRule,
    Zone, Zones, PRE_TRANSITION,
};
use proptest::prelude::*;
use proptest::string::string_regex;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use vtimezone_cases::{Case, Defined, Mode, Rest, ALL};

const FIRST: i64 = -62_135_596_800;
const LAST: i64 = 253_402_300_799;

// ---------------------------------------------------------------- the cases

fn octets(case: &cases::Case) -> Vec<u8> {
    let Source::Described(parts, length) = case.source else {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/corpus/written/zones");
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
    assert_eq!(octets.len(), length, "{}", case.name);
    octets
}

/// A fault as a case writes it.
type Fault = (String, usize);

/// `Invalid(IcalOffset)`, or the class alone.
fn named(error: &Error) -> String {
    format!("{error:?}")
}
fn expected(fault: cases::Fault) -> String {
    match fault {
        cases::Fault::Invalid(reason) => format!("Invalid({reason})"),
        cases::Fault::Unsupported(reason) => format!("Unsupported({reason})"),
        class => format!("{class:?}"),
    }
}
fn at(fault: &ical::Fault) -> Fault {
    (named(fault.error()), fault.line())
}

/// What the resolver of a case answers.
fn resolve(setting: &Setting, name: &str) -> Result<Zone, Error> {
    match setting.names.iter().find(|known| known.0 == name) {
        // A resolver may answer a name with the zone of another name.
        Some(&(_, Answer::Zone(other))) => {
            assert_eq!(other, "Asia/Tokyo");
            Zone::new(name, "resolver", 32_400, &[])
        }
        Some(&(_, Answer::Fails(cases::Fault::OutOfRange))) => Err(Error::OutOfRange),
        Some(&(_, Answer::Fails(other))) => panic!("no case has {other:?} here"),
        None => IanaZones.zone(name),
    }
}

/// The items of an event in the window of the case, or its fault.
fn gives<'a>(
    event: &Event<'a>,
    zones: &mut FileZones<'a>,
    setting: &Setting,
) -> Result<Vec<Item3>, Fault> {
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
    let series = event.compile_with(zones, projection.as_ref(), policy);
    let series = series.map_err(|fault| at(&fault))?;
    let window = instant(setting.window.0)..instant(setting.window.1);
    let page = series.overlapping(window, Limits::default()).unwrap();
    assert_eq!(page.more(), None);
    let items = page.items().iter();
    Ok(items
        .map(|item| {
            let texts = [item.key(), item.start(), item.end()];
            texts.map(|instant| instant.to_string())
        })
        .collect())
}
/// Key, start and end.
type Item3 = [String; 3];

fn instant(text: &str) -> Instant {
    text.parse().unwrap()
}

fn event<'a>(stream: &'a Stream<'_>, row: &Row) -> Event<'a> {
    let kind = match row.kind {
        Kind::Event => ical::Kind::Event,
        Kind::Todo => ical::Kind::Todo,
        Kind::Journal => ical::Kind::Journal,
    };
    let event = stream.events().find(|event| event.line() == row.line);
    let event = event.unwrap_or_else(|| panic!("no row on line {}", row.line));
    assert_eq!(event.kind(), kind);
    assert_eq!(event.uid(), row.uid);
    assert_eq!(event.method(), row.method);
    event
}

/// Whether an offset holds at an instant: the reading that it gives there has
/// that offset, or has it on the side of a change where the instant is. No answer
/// where that reading is outside the supported years.
fn holds(zone: &Zone, at: i64, offset: i32) -> Option<bool> {
    let reading = Instant::from_unix(at + i64::from(offset)).ok()?.to_string();
    let reading = reading.trim_end_matches('Z').parse().unwrap();
    Some(match zone.preview(reading).unwrap().mapping() {
        LocalMapping::Unique { offset: only } => only == offset,
        LocalMapping::Overlap(change) if at < change.at.unix_seconds() => change.before == offset,
        LocalMapping::Overlap(change) => change.after == offset,
        LocalMapping::Gap(_) => false,
    })
}

fn check_zone(zone: &Zone, defined: &Defined) {
    assert_eq!(zone.name(), defined.name);
    let look = |at, expected| {
        assert_ne!(holds(zone, at, expected), Some(false), "{expected} at {at}");
    };
    look(FIRST, defined.first);
    let mut before = defined.first;
    for &(at, after) in defined.changes {
        let at = instant(at).unix_seconds();
        look(at - 1, before);
        look(at, after);
        before = after;
    }
    match defined.rest {
        // The version is the hash of the whole table.
        Rest::Nothing(version) => {
            assert_eq!(zone.version(), version);
            look(LAST, before);
        }
        Rest::Continues(later) => {
            for &(at, expected) in later {
                look(instant(at).unix_seconds(), expected);
            }
        }
    }
}

/// The cases whose expected answer follows #241, while the reader still refuses an end or an
/// override in another zone: the row and the line of `Unsupported(MixedTimeBases)`. The list
/// is strict: a case in it that agrees fails [`every_case`], as does one that differs and is
/// not in it. Step 2 removes it and [`waits`].
const WAITS_FOR_STEP_2_OF_241: [(&str, usize, usize); 4] = [
    ("end-in-a-faulty-definition", 17, 17),
    ("end-in-the-zone-of-a-definition", 17, 17),
    ("override-in-the-zone-of-a-definition", 17, 24),
    ("two-definitions-of-one-zone-are-two-bases", 30, 30),
];

/// Whether a case waits and the reader still refuses it as before.
fn waits(case: &Case) -> bool {
    let mut list = WAITS_FOR_STEP_2_OF_241.iter();
    let name = case.case.name;
    let Some(&(_, line, at_line)) = list.find(|entry| entry.0 == name) else {
        return false;
    };
    let octets = octets(&case.case);
    let stream = Stream::read(&octets).unwrap();
    let event = stream.events().find(|event| event.line() == line).unwrap();
    let resolver = |name: &str| resolve(&case.case.setting, name);
    let mut zones = FileZones::new(ical::Mode::Always, &resolver);
    let old = Err(("Unsupported(MixedTimeBases)".into(), at_line));
    let found = gives(&event, &mut zones, &case.case.setting);
    assert_eq!(found, old, "{name} waits for step 2 of #241");
    let agrees = std::panic::catch_unwind(|| check(case)).is_ok();
    assert!(!agrees, "{name} no longer waits for step 2 of #241");
    true
}

/// How many rows and zones a case has compared.
fn check(case: &Case) -> [usize; 3] {
    let octets = octets(&case.case);
    let stream = Stream::read(&octets);
    let rows = match case.case.expect {
        Expect::Stream((fault, line, _)) => {
            assert_eq!(at(&stream.unwrap_err()), (expected(fault), line));
            return [0; 3];
        }
        Expect::Rows(rows) => rows,
        Expect::WithoutUid { .. } => panic!("no such case is expected here"),
    };
    let stream = stream.unwrap();
    assert_eq!(stream.events().len(), rows.len());
    let mut compared = [0; 3];
    let mode = match case.mode {
        Mode::ResolverOnly => ical::Mode::ResolverOnly,
        Mode::UnknownNames => ical::Mode::UnknownNames,
        Mode::Always => ical::Mode::Always,
    };
    let resolver = |name: &str| resolve(&case.case.setting, name);
    let mut zones = FileZones::new(mode, &resolver);
    for row in rows {
        let event = event(&stream, row);
        let found = gives(&event, &mut zones, &case.case.setting);
        match row.gives {
            Gives::Items(items) => {
                let items = items
                    .iter()
                    .map(|&(key, start, end)| [key, start, end].map(String::from));
                assert_eq!(found, Ok(items.collect()), "line {}", row.line);
                compared[0] += 1;
            }
            Gives::Fails((fault, line, _)) => {
                assert_eq!(found, Err((expected(fault), line)));
                compared[1] += 1;
            }
            Gives::KnownEmpty => panic!("no such case is expected here"),
        }
    }
    for defined in case.zones {
        let row = rows.iter().find(|row| row.object == defined.object);
        let event = event(&stream, row.unwrap());
        let zone = event.defined_zone(defined.name).unwrap().unwrap();
        check_zone(&zone, defined);
        compared[2] += 1;
    }
    compared
}

#[test]
fn every_case() {
    let all: Vec<&Case> = ALL.iter().copied().flatten().collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let total = std::sync::Mutex::new((Vec::new(), [0; 3], 0));
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                while let Some(case) =
                    all.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
                {
                    let result = std::panic::catch_unwind(|| match waits(case) {
                        true => None,
                        false => Some(check(case)),
                    });
                    let mut total = total.lock().unwrap();
                    match result {
                        Ok(None) => total.2 += 1,
                        Ok(Some(counts)) => (0..3).for_each(|i| total.1[i] += counts[i]),
                        Err(_) => total.0.push(case.case.name),
                    }
                }
            });
        }
    });
    let (mut failed, compared, waiting) = total.into_inner().unwrap();
    failed.sort_unstable();
    assert!(failed.is_empty(), "{} differ: {failed:#?}", failed.len());
    assert_eq!(all.len(), 208);
    assert_eq!(waiting, WAITS_FOR_STEP_2_OF_241.len());
    // Rows with items, rows with a fault, and zones, without the cases that wait.
    assert_eq!(compared, [141, 183, 122]);
}

// ---------------------------------------------------------------- properties

const SEED: u64 = 0x0245_5455;

#[derive(Debug, Clone)]
struct Observance {
    start: LocalDateTime,
    from: i32,
    to: i32,
    rule: Option<String>,
    dates: Vec<LocalDateTime>,
}

fn offset_text(offset: i32) -> String {
    let (sign, n) = (if offset < 0 { '-' } else { '+' }, offset.abs());
    let (h, m, s) = (n / 3600, n / 60 % 60, n % 60);
    match s {
        0 => format!("{sign}{h:02}{m:02}"),
        _ => format!("{sign}{h:02}{m:02}{s:02}"),
    }
}

/// A file with one definition of Depot. `folded` is another spelling of it.
fn file(observances: &[Observance], folded: bool) -> Vec<u8> {
    let mut text =
        String::from("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VTIMEZONE\r\nTZID:Depot\r\n");
    for o in observances {
        let kind = if folded { "daylight" } else { "STANDARD" };
        write!(text, "BEGIN:{kind}\r\n").unwrap();
        let mut lines = vec![
            format!("DTSTART:{}", o.start),
            format!("TZOFFSETFROM:{}", offset_text(o.from)),
            format!("TZOFFSETTO:{}", offset_text(o.to)),
        ];
        lines.extend(o.rule.iter().map(|rule| format!("RRULE:{rule}")));
        lines.extend(o.dates.iter().map(|date| format!("RDATE:{date}")));
        if folded {
            lines.reverse();
            lines.push("TZNAME:X".into());
        }
        for line in lines {
            match folded {
                true => write!(text, "{}\r\n {}\r\n", &line[..4], &line[4..]).unwrap(),
                false => write!(text, "{line}\r\n").unwrap(),
            }
        }
        write!(text, "END:{kind}\r\n").unwrap();
    }
    text += "END:VTIMEZONE\r\nBEGIN:VEVENT\r\nUID:a\r\nDTSTART:20240101T000000Z\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
    text.into_bytes()
}

fn read(observances: &[Observance], folded: bool) -> Result<Zone, Fault> {
    let octets = file(observances, folded);
    let stream = Stream::read(&octets).unwrap();
    let event = stream.events().next().unwrap();
    let zone = event.defined_zone("Depot");
    zone.map(Option::unwrap).map_err(|fault| at(&fault))
}

fn seconds(reading: LocalDateTime) -> i64 {
    format!("{reading}Z")
        .parse::<Instant>()
        .unwrap()
        .unix_seconds()
}

/// Every onset with its observance, by reading each rule to its COUNT or UNTIL.
/// The labels of a rule are those of the engine: what is checked is their use.
fn onsets(observances: &[Observance]) -> BTreeMap<i64, Vec<usize>> {
    let mut onsets: BTreeMap<i64, Vec<usize>> = BTreeMap::new();
    let end = LocalDateTime::new(9999, 12, 31, 23, 59, 59).unwrap();
    for (place, o) in observances.iter().enumerate() {
        let mut labels: BTreeSet<_> = o.dates.iter().copied().map(seconds).collect();
        match &o.rule {
            None => {
                labels.insert(seconds(o.start));
            }
            Some(rule) => {
                let rule = RRule::parse(rule).unwrap();
                let count = rule.count().map_or(usize::MAX, |count| count as usize);
                labels.extend(rule.readings(o.start, end).take(count).map(seconds));
            }
        }
        for label in labels {
            let at = label - i64::from(o.from);
            if at <= LAST {
                onsets.entry(at).or_default().push(place);
            }
        }
    }
    onsets
}

/// The offset at the first second, and each change with its new offset.
type Table = (i32, Vec<(i64, i32)>);

/// What the profile says of a definition within the limits: the offset at the
/// first second and the changes, or a fault.
fn table(observances: &[Observance]) -> Result<Table, &'static str> {
    let onsets = onsets(observances);
    let Some((_, first)) = onsets.first_key_value() else {
        return Err("Invalid(IcalObservance)");
    };
    let mut initial = observances[first[0]].from;
    let mut table: Vec<(i64, i32)> = Vec::new();
    for (&at, places) in &onsets {
        let to = observances[places[0]].to;
        if places.iter().any(|&place| observances[place].to != to) {
            return Err("Invalid(IcalConflict)");
        }
        if at <= FIRST {
            initial = to;
        } else if table.last().map_or(initial, |last| last.1) != to {
            table.push((at, to));
        }
    }
    match table.windows(2).any(|pair| pair[1].0 - pair[0].0 < 172_800) {
        true => Err("Unsupported(TransitionSpacing)"),
        false => Ok((initial, table)),
    }
}

/// `vtimezone-` and the FNV-1a hash of the table, by the section on the version.
fn version((initial, changes): &Table) -> String {
    let mut text = initial.to_string();
    for (at, offset) in changes {
        write!(text, ";{at},{offset}").unwrap();
    }
    let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325u64, |hash, octet| {
        (hash ^ u64::from(octet)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("vtimezone-{hash:016x}")
}

fn reading() -> impl Strategy<Value = LocalDateTime> {
    // Some are close together, for onsets at one instant and for close changes.
    let near = (30..=31u8, 1..=3u8).prop_map(|(day, hour)| (2024, 3, day, hour, 0));
    let year = prop_oneof![8 => 1990..2040i32, 1 => Just(1), 1 => Just(9999)];
    let minute = prop_oneof![3 => Just(0u8), 1 => 0..=59u8];
    let any = (year, 1..=12u8, 1..=28u8, 0..=23u8, minute);
    prop_oneof![1 => near, 4 => any].prop_map(|(year, month, day, hour, minute)| {
        LocalDateTime::new(year, month, day, hour, minute, 0).unwrap()
    })
}
fn offsets() -> impl Strategy<Value = i32> {
    prop_oneof![
        4 => (1..=2i32).prop_map(|hours| hours * 3600),
        4 => (-12..=14i32).prop_map(|hours| hours * 3600),
        2 => (-1439..=1439i32).prop_map(|minutes| minutes * 60),
        1 => -86_399..=86_399i32,
    ]
}
fn rules() -> impl Strategy<Value = String> {
    let day = prop::sample::select(vec!["SU", "1SU", "-1SU", "2MO", "5FR"]);
    let base = prop_oneof![
        5 => (1..=12u8, day.clone()).prop_map(|(month, day)| format!("FREQ=YEARLY;BYMONTH={month};BYDAY={day}")),
        1 => Just("FREQ=YEARLY".to_string()),
        1 => (1..=12u8, 1..=31u8).prop_map(|(month, day)| format!("FREQ=YEARLY;BYMONTH={month};BYMONTHDAY={day}")),
        1 => (1..=12u8, 1..=5i8).prop_map(|(month, n)| format!("FREQ=YEARLY;BYMONTH={month};BYDAY=SU;BYSETPOS=-{n}")),
        2 => day.prop_map(|day| format!("FREQ=MONTHLY;BYDAY={day}")),
    ];
    // Every rule has an end, so that a definition takes little time.
    (base, 1..=3u8, 1..=12u8)
        .prop_map(|(base, interval, count)| format!("{base};INTERVAL={interval};COUNT={count}"))
}
fn observance() -> impl Strategy<Value = Observance> {
    let dates = prop::collection::vec(reading(), 0..4);
    let rule = prop::option::weighted(0.6, rules());
    (reading(), offsets(), offsets(), rule, dates).prop_map(|(start, from, to, rule, dates)| {
        Observance {
            start,
            from,
            to,
            rule,
            dates,
        }
    })
}

/// The zone has the offsets, the version and the fault that the profile states.
fn check_definition((observances, probes): (Vec<Observance>, Vec<i64>)) {
    let zone = read(&observances, false);
    let expected = table(&observances);
    let table = match expected {
        // Only this order of the faults is stated for a definition within limits.
        Err(fault) => {
            assert_eq!(zone.unwrap_err(), (fault.to_string(), 3));
            return;
        }
        Ok(table) => table,
    };
    let zone = zone.unwrap();
    // Constant between two changes, both ends and any instant between them.
    let (initial, changes) = &table;
    let expect = |at: i64| {
        let before = changes.iter().take_while(|change| change.0 <= at);
        before.last().map_or(*initial, |change| change.1)
    };
    let edges = changes.iter().flat_map(|&(at, _)| [at - 1, at]);
    for at in edges.chain(probes).chain([FIRST, LAST]) {
        let offset = expect(at);
        assert_ne!(holds(&zone, at, offset), Some(false), "{offset} at {at}");
    }
    // One history, one version.
    assert_eq!(zone.version(), version(&table));
    assert_eq!(read(&observances, true).unwrap().version(), zone.version());
    // Another offset of one observance, another version if that offset ever holds.
    for place in 0..observances.len() {
        let mut other = observances.clone();
        other[place].to += if other[place].to > 0 { -1 } else { 1 };
        if let Ok(changed) = self::table(&other) {
            let changed_zone = read(&other, false).unwrap();
            assert_eq!(changed == table, changed_zone.version() == zone.version());
        }
    }
}

#[test]
fn generated_definitions() {
    let cases = || {
        let probes = prop::collection::vec(FIRST..=LAST, 4);
        (prop::collection::vec(observance(), 1..5), probes)
    };
    kit::on_every_core(kit::config(2_000, SEED), file!(), cases, check_definition);
}

#[derive(Debug, Clone)]
struct Wild(Vec<String>);

/// Lines of an observance with any values, also bad ones and rules without an end.
fn wild() -> impl Strategy<Value = Wild> {
    let freq = "(YEARLY|MONTHLY|WEEKLY|DAILY|HOURLY|MINUTELY|SECONDLY)";
    let part = "(;INTERVAL=[1-9][0-9]{0,8}|;COUNT=[0-9]{1,10}|;UNTIL=[0-9]{8}T000000Z|;BYDAY=-?[0-9]?SU|;BYMONTH=(1|3|12|13)|;BYHOUR=(0|23|24)|;BYSECOND=1,2,3|;BYSETPOS=-?[1-9]|;BYYEARDAY=-1){0,3}";
    let date = "(0001|1601|2024|9999)(01|03|12)(01|29|31)T(00|02|23)(00|59)(00|59)";
    let rule = string_regex(&format!("RRULE:FREQ={freq}{part}")).unwrap();
    let dates = string_regex(&format!("RDATE:{date}(,{date}){{0,3}}")).unwrap();
    let offset = "[+-](01|12|23)(00|30|59)(00|59)?";
    let extra = prop_oneof![6 => rule, 3 => dates, 1 => "[A-Z]{1,8}[;:=,\"]?[ -~]{0,12}"];
    let start = prop::option::weighted(0.98, date);
    let extras = prop::collection::vec(extra, 0..3);
    (start, offset, offset, extras).prop_map(|(start, from, to, mut lines)| {
        lines.extend(start.map(|start| format!("DTSTART:{start}")));
        lines.push(format!("TZOFFSETFROM:{from}"));
        lines.push(format!("TZOFFSETTO:{to}"));
        Wild(lines)
    })
}

/// No panic and no work past the limits, whatever a definition says.
fn check_wild(observances: Vec<Wild>) {
    let mut text =
        String::from("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VTIMEZONE\r\nTZID:Depot\r\n");
    for Wild(lines) in observances {
        write!(
            text,
            "BEGIN:STANDARD\r\n{}\r\nEND:STANDARD\r\n",
            lines.join("\r\n")
        )
        .unwrap();
    }
    text += "END:VTIMEZONE\r\nBEGIN:VEVENT\r\nUID:a\r\nDTSTART:20240101T000000Z\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
    // A random line can begin or end a component.
    let Ok(stream) = Stream::read(text.as_bytes()) else {
        return;
    };
    let event = stream.events().next().unwrap();
    if let Ok(Some(zone)) = event.defined_zone("Depot") {
        assert_eq!(zone.name(), "Depot");
        assert!(zone.version().starts_with("vtimezone-"));
        for at in [FIRST + 86_400, 0, LAST - 86_400] {
            let of = |offset: &i32| holds(&zone, at, *offset) == Some(true);
            assert_eq!((-86_399..=86_399).filter(of).count(), 1);
        }
    }
}

#[test]
fn any_definition() {
    let cases = || prop::collection::vec(wild(), 1..4);
    kit::on_every_core(kit::config(400, SEED), file!(), cases, check_wild);
}
