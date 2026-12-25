//! The zones that the evaluator makes of VTIMEZONE components, against the cases
//! derived by hand in `vtimezone_cases.rs`, and properties over generated
//! definitions.
//!
//! No model has a part here. If a case and the evaluator differ, "Zones from a
//! VTIMEZONE" of docs/icalendar.md decides. Report it, and change neither. See
//! "Calendar files" in docs/testing.md.
//!
//! The evaluator does not compile events yet. [`Row`]s are run by [`gives`], which
//! chooses between a definition and the resolver by the mode, compiles the one
//! component of the event and queries it. [`WAITING`] lists the rows it cannot run.
#[allow(dead_code)]
#[path = "corpus/written/cases.rs"]
mod cases;
#[allow(dead_code)]
#[path = "kit.rs"]
mod kit;
#[allow(dead_code)]
mod vtimezone_cases;

use cases::{Answer, Expect, Gives, Kind, Part, Row, Setting, Source};
use occura::recurrence::ical::{self, Event, Stream};
use occura::recurrence::{
    Basis, Context, Error, Gap, IanaZone, Instant, Limits, LocalDateTime, LocalMapping, Overlap,
    Profile, RRule, Schedule, Zone,
};
use proptest::prelude::*;
use proptest::string::string_regex;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use vtimezone_cases::{Case, Defined, Mode, Rest, ALL};

const FIRST: i64 = -62_135_596_800;
const LAST: i64 = 253_402_300_799;

/// The rows that need the events of package Z4 part 2, by the file and the line of
/// the row, with the reason. Their definitions are compared all the same.
const WAITING: [(&str, usize, &str); 5] = [
    (
        "end-across-a-change-of-a-definition",
        35,
        "DUE is no property of a fragment",
    ),
    (
        "fault-of-an-override-before-the-definition",
        12,
        "has an override",
    ),
    (
        "faulty-definition-that-an-override-asks-for",
        12,
        "has overrides",
    ),
    ("override-in-a-zone-of-a-definition", 17, "has an override"),
    (
        "override-that-asks-for-the-definition",
        17,
        "has an override",
    ),
];

/// The cases that are refused by the limit on the days of the periods alone, in
/// order. They wait for the evaluator package of #194, which removes them here.
/// [`every_case`] requires that each still differs.
const WAITING_FOR_DAYS: [&str; 6] = [
    "count-does-not-bound-the-days",
    "days-before-a-conflict",
    "days-of-a-weekly-rule-one-more",
    "days-of-an-hourly-rule-one-more",
    "days-of-monthly-rules-one-more",
    "days-of-yearly-rules-one-more",
];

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

/// The zone of a name for a row, by the mode and the setting of its case.
fn zone(event: &Event<'_>, name: &str, mode: Mode, setting: &Setting) -> Result<Zone, Fault> {
    let here = |error: String| (error, event.line());
    let resolve = || match setting.names.iter().find(|known| known.0 == name) {
        // A resolver may answer a name with the zone of another name.
        Some(&(_, Answer::Zone(other))) => {
            assert_eq!(other, "Asia/Tokyo");
            Ok(Zone::new(name, "resolver", 32_400, &[]).unwrap())
        }
        Some(&(_, Answer::Fails(fault))) => Err(expected(fault)),
        None => IanaZone::load(name)
            .map(|zone| zone.as_zone())
            .map_err(|error| named(&error)),
    };
    let defined = || event.defined_zone(name).map_err(|fault| at(&fault));
    match mode {
        Mode::ResolverOnly => resolve().map_err(here),
        Mode::UnknownNames => match resolve() {
            Err(error) if error == "MissingZone" => defined()?.ok_or_else(|| here(error)),
            answer => answer.map_err(here),
        },
        Mode::Always => match defined()? {
            Some(zone) => Ok(zone),
            None => resolve().map_err(here),
        },
    }
}

/// The items of an event in the window of the case, or its fault. The event has one
/// component, which is a master.
fn gives(event: &Event<'_>, mode: Mode, setting: &Setting) -> Result<Vec<Item3>, Fault> {
    if let Some(fault) = event.fault() {
        return Err(at(fault));
    }
    let mut components = event.components();
    let master = components.next().unwrap();
    assert!(components.next().is_none(), "an override");
    let mut fragment = String::new();
    let mut open = 0;
    for line in master.lines().unwrap() {
        let name = line.text().split([':', ';']).next().unwrap().to_uppercase();
        match name.as_str() {
            "BEGIN" => open += 1,
            "END" => open -= 1,
            "DTSTART" | "DTEND" | "DURATION" | "RRULE" | "RDATE" | "EXDATE" if open == 1 => {
                // `^^` is the one escape that a TZID of these files has.
                fragment += &line.text().replace("^^", "^");
                fragment += "\r\n";
            }
            "RECURRENCE-ID" | "DUE" | "EXRULE" if open == 1 => panic!("{name}"),
            _ => {}
        }
    }
    let here = |error: Error| (named(&error), event.line());
    let schedule = Schedule::parse(&fragment).map_err(here)?;
    let zone = match schedule.basis() {
        Basis::Utc => None,
        Basis::Zoned(name) => Some(zone(event, name, mode, setting)?),
        Basis::Floating | Basis::Date => {
            let name = setting.projection.expect("a projection zone");
            Some(IanaZone::load(name).unwrap().as_zone())
        }
    };
    let plan = match zone {
        None => schedule.compile(),
        Some(zone) => {
            let mut context = Context::new(zone, Profile::Rfc5545V1);
            context = match setting.gap {
                cases::Gap::Default => context,
                cases::Gap::Skip => context.with_gap(Gap::Skip),
                cases::Gap::Error => context.with_gap(Gap::Error),
            };
            context = match setting.overlap {
                cases::Overlap::Default => context,
                cases::Overlap::Later => context.with_overlap(Overlap::Later),
                cases::Overlap::Both => context.with_overlap(Overlap::Both),
            };
            context.compile(&schedule)
        }
    };
    let window = instant(setting.window.0)..instant(setting.window.1);
    let page = plan
        .and_then(|plan| plan.overlapping(window, Limits::default()))
        .map_err(here)?;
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
    for row in rows {
        let event = event(&stream, row);
        let waiting =
            |entry: &&(&str, usize, &str)| (entry.0, entry.1) == (case.case.name, row.line);
        if WAITING.iter().any(|entry| waiting(&entry)) {
            // Of a fault in a definition the zone alone can tell.
            if let Gives::Fails((fault, line, _)) = row.gives {
                if line < row.line {
                    let found = event.defined_zone("Depot").unwrap_err();
                    assert_eq!(at(&found), (expected(fault), line));
                }
            }
            continue;
        }
        let found = gives(&event, case.mode, &case.case.setting);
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
    let total = std::sync::Mutex::new((Vec::new(), [0; 3]));
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                while let Some(case) =
                    all.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
                {
                    let result = std::panic::catch_unwind(|| check(case));
                    let mut total = total.lock().unwrap();
                    match result {
                        Ok(counts) => (0..3).for_each(|i| total.1[i] += counts[i]),
                        Err(_) => total.0.push(case.case.name),
                    }
                }
            });
        }
    });
    let (mut failed, compared) = total.into_inner().unwrap();
    failed.sort_unstable();
    assert_eq!(failed, WAITING_FOR_DAYS, "the cases that differ");
    assert_eq!(all.len(), 205);
    // Rows with items, rows with a fault, and zones, without the cases that wait.
    assert_eq!(compared, [138, 176, 122]);
}

/// Each waiting row is in the table, and needs what its reason says.
#[test]
fn the_waiting_rows_exist() {
    for (name, line, _) in WAITING {
        let mut cases = ALL.iter().copied().flatten();
        let case = cases.find(|case| case.case.name == name).unwrap();
        let Expect::Rows(rows) = case.case.expect else {
            panic!("{name} has no rows")
        };
        assert!(rows.iter().any(|row| row.line == line), "{name}");
        let octets = octets(&case.case);
        let text = String::from_utf8(octets).unwrap();
        assert!(text.contains("\nRECURRENCE-ID") || text.contains("\nDUE"));
    }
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
