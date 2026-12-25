//! The hand-derived cases for zones from a VTIMEZONE against the independent model.
//!
//! The cases, `vtimezone_cases.rs`, and the model, `vtimezone_reference.rs`, have
//! different authors, and this comparison a third. Nothing here uses Occura yet.
//! A case that differs is reported and decided by the profile. Never change an
//! expected value, the model or a pinned count only to make this pass.
//!
//! [`compare`] looks at everything that a case states: the rows with their object, kind,
//! UID, METHOD and line, their items in the window, each fault with its class, reason and
//! line, and each zone that a row takes from the file. A case is compared whole or fails.
//!
//! To compare another implementation, write one [`Runner`] beside [`model`]. It gets the
//! octets and the case, of which it uses the mode and the setting alone, and returns an
//! [`Answer`]. Then give it to [`every_case`] in a test.
#[allow(dead_code)]
#[path = "corpus/written/cases.rs"]
mod cases;
#[allow(dead_code)]
mod vtimezone_cases;
#[allow(dead_code)]
#[path = "vtimezone_reference.rs"]
mod vtimezone_reference;

use cases::{Expect, Gives, Kind, Part, Setting, Source};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::panic::resume_unwind;
use std::sync::atomic::{AtomicUsize, Ordering};
use vtimezone_cases::{Case, Defined, Mode, Rest, ALL};
use vtimezone_reference::{self as reference, ical_reference as ical};

// ---------------------------------------------------------------- notation

const FORM: &str = "%Y%m%dT%H%M%SZ";
const FIRST: &str = "00010101T000000Z";

fn instant(text: &str) -> i64 {
    let time = chrono::NaiveDateTime::parse_from_str(text, FORM);
    time.expect(text).and_utc().timestamp()
}

/// The file of a case.
fn octets(case: &Case) -> Vec<u8> {
    let name = case.case.name;
    let Source::Described(parts, length) = case.case.source else {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/corpus/written/zones");
        return std::fs::read(format!("{folder}/{name}.ics")).expect(name);
    };
    let mut octets = Vec::with_capacity(length);
    for part in parts {
        match *part {
            Part::Once(text) => octets.extend_from_slice(text.as_bytes()),
            Part::Times(count, text) => octets.extend_from_slice(text.repeat(count).as_bytes()),
            Part::Ff(count) => octets.resize(octets.len() + count, 0xff),
        }
    }
    assert_eq!(octets.len(), length, "{name}: the number of octets");
    octets
}

// ---------------------------------------------------------------- an answer

/// A fault as `Class(Reason)`, or the class alone, and its line.
type Place = (String, usize);

/// Key, start and end.
type Item = (i64, i64, i64);

/// The rows of a stream, or its fault.
type Answer = Result<Vec<Row>, Place>;

type Runner = fn(&[u8], &Case) -> Answer;

struct Row {
    /// The place of the VCALENDAR in the stream, from 1.
    object: usize,
    kind: Kind,
    uid: Option<String>,
    method: Option<String>,
    line: usize,
    /// The items that meet the window, in the order (start, key).
    gives: Result<Vec<Item>, Place>,
    /// The zone that a row without a fault takes from the file. Two would be two bases.
    zone: Option<Zone>,
}

struct Zone {
    name: String,
    /// The offset at the first supported instant.
    first: i64,
    /// Every change through year 9999, each with its new offset.
    changes: Vec<(i64, i64)>,
    version: String,
    /// What the zone answers for an instant, beside its table.
    offset: Box<dyn Fn(i64) -> i64>,
}

// ---------------------------------------------------------------- comparing

/// What was compared, in the order of the columns of [`COUNTS`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Counts {
    cases: usize,
    stream_faults: usize,
    rows: usize,
    row_faults: usize,
    items: usize,
    zones: usize,
    /// Of the zones, those with every change and the version.
    whole: usize,
    changes: usize,
    /// Offsets after the listed changes of the other zones.
    later: usize,
}

impl Counts {
    fn columns(self) -> [usize; 9] {
        [
            self.cases,
            self.stream_faults,
            self.rows,
            self.row_faults,
            self.items,
            self.zones,
            self.whole,
            self.changes,
            self.later,
        ]
    }
}

#[derive(Default)]
struct Comparison {
    counts: Counts,
    differences: Vec<String>,
}

impl Comparison {
    fn same<T: PartialEq<U> + std::fmt::Debug, U: std::fmt::Debug>(
        &mut self,
        what: &str,
        found: T,
        stated: U,
    ) {
        if found != stated {
            let difference = format!("{what}: {found:?} and not {stated:?}");
            self.differences.push(difference);
        }
    }

    fn row(&mut self, found: &Row, stated: &cases::Row) {
        self.counts.rows += 1;
        self.same("line", found.line, stated.line);
        self.same("object", found.object, stated.object);
        self.same("kind", found.kind, stated.kind);
        self.same("UID", found.uid.as_deref(), stated.uid);
        self.same("METHOD", found.method.as_deref(), stated.method);
        let gives = match stated.gives {
            Gives::Items(items) => {
                self.counts.items += items.len();
                let item =
                    |&(key, start, end): &cases::Item| (instant(key), instant(start), instant(end));
                Ok(items.iter().map(item).collect())
            }
            Gives::Fails(fault) => {
                self.counts.row_faults += 1;
                Err(place(fault))
            }
            Gives::KnownEmpty => panic!("no zone case has a row without a rule or date"),
        };
        self.same("row", &found.gives, &gives);
    }

    fn zone(&mut self, found: &Zone, stated: &Defined) {
        let first = i64::from(stated.first);
        let read = |&(at, offset): &(&str, i32)| (instant(at), i64::from(offset));
        let changes: Vec<_> = stated.changes.iter().map(read).collect();
        self.same("first offset", found.first, first);
        // The offsets that the zone itself answers: at both sides of each change, and later.
        let mut asked = vec![(instant(FIRST), first)];
        let mut before = first;
        for &(at, offset) in &changes {
            asked.extend([(at - 1, before), (at, offset)]);
            before = offset;
        }
        match stated.rest {
            Rest::Nothing(version) => {
                self.same("changes", &found.changes, &changes);
                self.same("version", found.version.as_str(), version);
            }
            Rest::Continues(later) => {
                let most = changes.len().min(found.changes.len());
                let (listed, rest) = found.changes.split_at(most);
                self.same("changes", listed, &changes[..]);
                self.same("no other change", rest.is_empty(), false);
                asked.extend(later.iter().map(read));
            }
        }
        for (at, offset) in asked {
            self.same(&format!("offset at {at}"), (found.offset)(at), offset);
        }
    }

    fn zones(&mut self, found: &[Row], stated: &[Defined]) {
        let of = |row: &Row| row.zone.as_ref().map(|z| (row.object, z.name.clone()));
        let taken: BTreeSet<_> = found.iter().filter_map(of).collect();
        let named = |zone: &Defined| (zone.object, zone.name.to_string());
        self.same(
            "zones",
            taken,
            stated.iter().map(named).collect::<BTreeSet<_>>(),
        );
        for zone in stated {
            self.counts.zones += 1;
            self.counts.changes += zone.changes.len();
            match zone.rest {
                Rest::Nothing(_) => self.counts.whole += 1,
                Rest::Continues(later) => self.counts.later += later.len(),
            }
            // Each row has its own copy.
            for row in found.iter().filter(|&row| of(row) == Some(named(zone))) {
                self.zone(row.zone.as_ref().expect("it has a name"), zone);
            }
        }
    }
}

fn place((fault, line, _): cases::Place) -> Place {
    use cases::Fault::{Invalid, Unsupported};
    let name = match fault {
        Invalid(reason) => format!("Invalid({reason})"),
        Unsupported(reason) => format!("Unsupported({reason})"),
        other => format!("{other:?}"),
    };
    (name, line)
}

/// Everything that a case states against an answer.
fn compare(case: &Case, answer: &Answer) -> Comparison {
    let mut out = Comparison::default();
    out.counts.cases = 1;
    let stated = match case.case.expect {
        Expect::Rows(stated) => stated,
        Expect::Stream(fault) => {
            out.counts.stream_faults = 1;
            let found = answer.as_ref().map(Vec::len);
            out.same("stream", found, Err::<usize, _>(&place(fault)));
            return out;
        }
        Expect::WithoutUid { .. } => panic!("no zone case has rows without a UID"),
    };
    let rows = match answer {
        Ok(rows) => rows,
        Err(fault) => {
            out.same(
                "stream",
                Err::<usize, _>(fault),
                Ok::<_, &Place>(stated.len()),
            );
            return out;
        }
    };
    out.same("number of rows", rows.len(), stated.len());
    for (found, stated) in rows.iter().zip(stated) {
        out.row(found, stated);
    }
    out.zones(rows, case.zones);
    out
}

/// Each group of `ALL`, in its order, with what is compared in it. A case that is added
/// changes them. Look at what moved.
const COUNTS: [(&str, [usize; 9]); 11] = [
    ("USE", [28, 2, 30, 14, 28, 8, 8, 14, 0]),
    ("NAMES", [18, 0, 20, 12, 16, 8, 8, 16, 0]),
    ("READING", [18, 0, 112, 98, 19, 14, 14, 9, 0]),
    ("EQUAL", [12, 0, 20, 16, 8, 4, 4, 10, 0]),
    ("ONSETS", [17, 0, 20, 1, 39, 17, 14, 33, 18]),
    ("OFFSETS", [12, 0, 15, 0, 21, 13, 13, 26, 0]),
    ("YEARS", [8, 0, 8, 2, 12, 6, 6, 6, 0]),
    ("FAULTS", [7, 0, 7, 5, 4, 2, 2, 4, 0]),
    ("GAPS", [17, 0, 24, 1, 48, 16, 15, 30, 3]),
    ("PERIODS", [50, 0, 51, 27, 48, 24, 23, 42, 5]),
    ("SIZES", [18, 0, 18, 8, 20, 10, 10, 20, 0]),
];

/// The cases that are refused by the limit on the days of the periods alone, in
/// order. They wait for the model of #194, which removes them here.
const MODEL_WAITS: &[&str] = &[
    "count-does-not-bound-the-days",
    "days-before-a-conflict",
    "days-of-a-weekly-rule-one-more",
    "days-of-an-hourly-rule-one-more",
    "days-of-monthly-rules-one-more",
    "days-of-yearly-rules-one-more",
];

/// Runs every case, in its own mode and on every core. No case may differ but those
/// that wait, and each of them must.
fn every_case(run: Runner, waiting: &[&str]) {
    let groups = ALL.iter().enumerate();
    let cases: Vec<(usize, &Case)> = groups
        .flat_map(|(group, cases)| cases.iter().map(move |case| (group, case)))
        .collect();
    let next = AtomicUsize::new(0);
    let work = || {
        let mut done = Vec::new();
        while let Some((_, case)) = cases.get(next.fetch_add(1, Ordering::Relaxed)) {
            done.push((case.case.name, compare(case, &run(&octets(case), case))));
        }
        done
    };
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let done: BTreeMap<&str, Comparison> = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..threads).map(|_| scope.spawn(work)).collect();
        let done = threads.into_iter().map(|thread| thread.join());
        done.flat_map(|done| done.unwrap_or_else(|panic| resume_unwind(panic)))
            .collect()
    });
    assert_eq!(done.len(), cases.len());

    let mut differences = Vec::new();
    let mut waited = Vec::new();
    assert_eq!(ALL.len(), COUNTS.len());
    let mut counts = COUNTS.map(|(name, _)| (name, [0; 9]));
    for (group, case) in cases {
        let name = case.case.name;
        let found = &done[name];
        if waiting.contains(&name) && !found.differences.is_empty() {
            waited.push(name);
        } else {
            let texts = found.differences.iter();
            differences.extend(texts.map(|text| format!("{name}: {text}")));
        }
        let sums = counts[group].1.iter_mut();
        sums.zip(found.counts.columns())
            .for_each(|(sum, n)| *sum += n);
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
    waited.sort_unstable();
    assert_eq!(waited, waiting, "a case waits for nothing");
    assert_eq!(counts, COUNTS);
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
fn model(octets: &[u8], case: &Case) -> Answer {
    let setting = &case.case.setting;
    let mode = match case.mode {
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
        // The names for which the resolver gave the zone.
        let resolved = RefCell::new(BTreeSet::new());
        let zones = |name: &str| {
            let zone = resolve(setting, name)?;
            resolved.borrow_mut().insert(name.to_string());
            Ok(zone)
        };
        let context = ical::Context {
            zones: &zones,
            projection: projection.as_ref(),
            policy: policy(setting),
        };
        let series = file.compile(row, mode, context).map_err(said)?;
        // The fault of a query names no line, and no case states one.
        let items = series.items(window.1 - 1);
        let mut items = items.map_err(|fault| (name_of(fault), 0))?;
        items.retain(|i| i.start < window.1 && (i.start >= window.0 || i.end > window.0));
        let items = items.iter().map(|i| (i.key, i.start, i.end)).collect();
        // A zoned series has asked for its zone. If not the resolver, the file gave it.
        let zone = match &series.basis {
            Some(ical::Basis::Zoned(name)) if !resolved.borrow().contains(name) => {
                let defined = file.definition(row, name).expect("a definition");
                Some(taken(defined.map_err(said)?))
            }
            _ => None,
        };
        Ok((items, zone))
    };
    let row = |row: &ical::Row| {
        let (gives, zone) = match build(row) {
            Ok((items, zone)) => (Ok(items), zone),
            Err(fault) => (Err(fault), None),
        };
        Row {
            object: objects.iter().filter(|&&begin| begin < row.line).count(),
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

// ---------------------------------------------------------------- the tests

#[test]
fn the_model_gives_every_case() {
    every_case(model, MODEL_WAITS);
}

fn case(name: &str) -> Case {
    let mut cases = ALL.iter().flat_map(|group| group.iter());
    *cases.find(|case| case.case.name == name).expect(name)
}

/// The differences of the model from a case.
fn differences(case: &Case) -> Vec<String> {
    compare(case, &model(&octets(case), case)).differences
}

/// The file and the resolver are the same in both cases, and the mode alone decides.
#[test]
fn a_wrong_mode_is_found() {
    use Mode::*;
    let used = case("definition-of-a-known-name-that-always-counts");
    let unused = case("definition-of-a-known-name");
    assert_eq!(octets(&used), octets(&unused));
    for (case, wrong) in [
        (used, UnknownNames),
        (used, ResolverOnly),
        (unused, Always),
        (case("definition-of-an-unknown-name"), ResolverOnly),
        (case("definition-with-the-resolver-only"), UnknownNames),
    ] {
        assert_eq!(differences(&case), [""; 0]);
        let found = differences(&Case {
            mode: wrong,
            ..case
        });
        assert!(found.iter().any(|text| text.starts_with("row: ")));
        assert!(found.iter().any(|text| text.starts_with("zones: ")));
    }
}

/// One changed value of a case gives a difference that begins with these words. The
/// answer is that of the model to the unchanged case.
#[test]
fn a_wrong_value_is_found() {
    use cases::Fault::{Invalid, Unsupported};
    fn leak<T>(value: T) -> &'static [T] {
        Box::leak(Box::new([value]))
    }
    fn expecting(good: Case, expect: Expect) -> Case {
        let case = cases::Case {
            expect,
            ..good.case
        };
        Case { case, ..good }
    }
    let found = |good: &Case, wrong: &[(&str, Case)]| {
        let answer = model(&octets(good), good);
        assert_eq!(compare(good, &answer).differences, [""; 0]);
        for (place, (words, case)) in wrong.iter().enumerate() {
            let found = compare(case, &answer).differences;
            let named = found.iter().any(|text| text.starts_with(words));
            assert!(named, "{place}, {words}: {found:?}");
        }
    };

    let good = case("definition-of-an-unknown-name");
    let stream = case("not-utf-8-in-an-observance");
    let (stated, depot) = (*only_row(&good), good.zones[0]);
    let row = |row: cases::Row| expecting(good, Expect::Rows(leak(row)));
    let zone = |zone: Defined| Case {
        zones: leak(zone),
        ..good
    };
    const LATE: &[(&str, i32)] = &[("20241027T010000Z", 3600), ("20250330T010001Z", 7200)];
    const OTHER: Rest = Rest::Nothing("vtimezone-f48638118d93b95e");
    #[rustfmt::skip]
    found(&good, &[
        ("line: ", row(cases::Row { line: 18, ..stated })),
        ("object: ", row(cases::Row { object: 2, ..stated })),
        ("kind: ", row(cases::Row { kind: Kind::Todo, ..stated })),
        ("UID: ", row(cases::Row { uid: None, ..stated })),
        ("METHOD: ", row(cases::Row { method: Some("PUBLISH"), ..stated })),
        ("row: ", row(cases::Row { gives: Gives::Items(&[]), ..stated })),
        ("number of rows: ", expecting(good, Expect::Rows(&[]))),
        ("stream: ", expecting(good, stream.case.expect)),
        ("zones: ", Case { zones: &[], ..good }),
        ("zones: ", zone(Defined { name: "depot", ..depot })),
        ("zones: ", zone(Defined { object: 2, ..depot })),
        ("first offset: ", zone(Defined { first: 7201, ..depot })),
        ("changes: ", zone(Defined { changes: LATE, ..depot })),
        ("changes: ", zone(Defined { changes: &depot.changes[..1], ..depot })),
        ("version: ", zone(Defined { rest: OTHER, ..depot })),
        ("no other change: ", zone(Defined { rest: Rest::Continues(&[]), ..depot })),
    ]);

    let begins = case("definition-as-exchange-writes-it");
    let zone = |rest| Case {
        zones: leak(Defined {
            rest,
            ..begins.zones[0]
        }),
        ..begins
    };
    #[rustfmt::skip]
    found(&begins, &[
        ("changes: ", zone(Rest::Nothing(""))),
        ("offset at ", zone(Rest::Continues(&[("20250330T005959Z", 7200)]))),
    ]);

    let failing = case("faulty-definition-is-not-replaced");
    let fails = |fault, line| {
        let gives = Gives::Fails((fault, line, ""));
        let row = cases::Row {
            gives,
            ..*only_row(&failing)
        };
        expecting(failing, Expect::Rows(leak(row)))
    };
    #[rustfmt::skip]
    found(&failing, &[
        ("row: ", fails(Unsupported("IcalOffset"), 8)),
        ("row: ", fails(Invalid("IcalOnset"), 8)),
        ("row: ", fails(Invalid(""), 8)),
        ("row: ", fails(Invalid("IcalOffset"), 17)),
    ]);

    let later = Expect::Stream((Invalid("ContentLine"), 9, ""));
    #[rustfmt::skip]
    found(&stream, &[
        ("stream: ", expecting(stream, good.case.expect)),
        ("stream: ", expecting(stream, later)),
    ]);
}

fn only_row(case: &Case) -> &'static cases::Row {
    match case.case.expect {
        Expect::Rows([row]) => row,
        _ => panic!("one row"),
    }
}
