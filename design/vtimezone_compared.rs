//! The hand-derived cases for zones from a VTIMEZONE against the independent model, and
//! the model against the evaluator on those cases and on generated files.
//!
//! The cases, `vtimezone_cases.rs`, the model, `vtimezone_reference.rs`, and the evaluator
//! have different authors, and this comparison a fourth. A difference is reported and
//! decided by the profile. Never change an expected value, a side, the generator or a
//! pinned count only to make this pass.
//!
//! [`compare`] looks at everything that a case states: the rows with their object, kind,
//! UID, METHOD and line, their items in the window, each fault with its class, reason and
//! line, and each zone that a row takes from the file. A case is compared whole or fails.
//!
//! `vtimezone_sides.rs` runs the two sides. `vtimezone_evaluator.rs` compares the
//! evaluator with the cases. [`generated`] holds the comparison on generated files.
#[path = "vtimezone_generated.rs"]
mod generated;
#[allow(dead_code)]
#[path = "kit.rs"]
mod kit;
#[allow(dead_code)]
#[path = "vtimezone_sides.rs"]
mod sides;

use sides::cases::{self, Expect, Gives, Kind, Part, Source};
use sides::vtimezone_cases::{Case, Defined, Mode, Rest, ALL};
use sides::{evaluator, instant, names, on_every_core, Definitions, Place, Row, Same, Zone, FIRST};
use std::collections::BTreeSet;
use std::sync::OnceLock;

type Answer = sides::Answer<Zone>;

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

    fn row(&mut self, found: &Row<Zone>, stated: &cases::Row) {
        self.counts.rows += 1;
        self.same("line", found.line, stated.line);
        self.same("object", found.object, Some(stated.object));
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

    fn zones(&mut self, found: &[Row<Zone>], stated: &[Defined]) {
        let of = |row: &Row<Zone>| {
            let zones = row.zones.iter();
            let named = zones.map(|zone| (row.object, zone.name.clone()));
            named.collect::<Vec<_>>()
        };
        let taken: BTreeSet<_> = found.iter().flat_map(of).collect();
        let named = |zone: &Defined| (Some(zone.object), zone.name.to_string());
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
            for row in found.iter().filter(|row| row.object == Some(zone.object)) {
                for found in row.zones.iter().filter(|found| found.name == zone.name) {
                    self.zone(found, zone);
                }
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
    ("GAPS", [20, 0, 27, 1, 53, 20, 19, 38, 3]),
    ("PERIODS", [50, 0, 51, 27, 48, 24, 23, 42, 5]),
    ("SIZES", [18, 0, 18, 8, 20, 10, 10, 20, 0]),
];

/// The answer of the model to a case.
fn model(case: &Case) -> Answer {
    sides::model(&octets(case), case.mode, &case.case.setting)
}

/// The answers of the model to all cases, computed once for the tests that need them.
fn answers() -> &'static [Answer] {
    static ANSWERS: OnceLock<Vec<Answer>> = OnceLock::new();
    ANSWERS.get_or_init(|| on_every_core(&cases(), |(_, case)| model(case)))
}

/// Every case with the place of its group, in the order of `ALL`.
fn cases() -> Vec<(usize, &'static Case)> {
    let groups = ALL.iter().enumerate();
    groups
        .flat_map(|(group, cases)| cases.iter().map(move |case| (group, case)))
        .collect()
}

// ---------------------------------------------------------------- the tests

#[test]
fn the_model_gives_every_case() {
    let cases = cases();
    let answered: Vec<_> = cases.iter().zip(answers()).collect();
    let done = on_every_core(&answered, |((_, case), answer)| compare(case, answer));
    let mut differences = Vec::new();
    assert_eq!(ALL.len(), COUNTS.len());
    let mut counts = COUNTS.map(|(name, _)| (name, [0; 9]));
    for ((group, case), found) in cases.iter().zip(done) {
        let name = case.case.name;
        let texts = found.differences.iter();
        differences.extend(texts.map(|text| format!("{name}: {text}")));
        let sums = counts[*group].1.iter_mut();
        sums.zip(found.counts.columns())
            .for_each(|(sum, n)| *sum += n);
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
    assert_eq!(counts, COUNTS);
}

// ---------------------------------------------------------------- both sides

/// The rows whose items are not compared, by the file and the line of the row. The
/// cases run them through the reader of events in `vtimezone_evaluator.rs`.
const WAITING: [(&str, usize, &str); 9] = [
    (
        "end-across-a-change-of-a-definition",
        35,
        "DUE is no property of a fragment",
    ),
    (
        "end-in-a-faulty-definition",
        17,
        "a fragment takes one zone here",
    ),
    (
        "end-in-the-zone-of-a-definition",
        17,
        "a fragment takes one zone here",
    ),
    (
        "fault-of-an-override-before-the-definition",
        12,
        "has an override",
    ),
    (
        "faulty-definition-that-an-override-asks-for",
        12,
        "has an override",
    ),
    ("override-in-a-zone-of-a-definition", 17, "has an override"),
    (
        "override-in-the-zone-of-a-definition",
        17,
        "has an override",
    ),
    (
        "override-that-asks-for-the-definition",
        17,
        "has an override",
    ),
    (
        "two-definitions-of-one-zone-are-two-bases",
        30,
        "a fragment takes one zone here",
    ),
];

/// What both sides were compared on in a case.
#[derive(Debug, Default, PartialEq, Eq)]
struct Both {
    stream_faults: usize,
    /// Rows with items, with a fault, and those that wait.
    rows: [usize; 3],
    items: usize,
    /// Rows that take their zone from the file.
    taken: usize,
    /// Names asked for, in each row: with a zone, with a fault, and undefined.
    names: [usize; 3],
    waiting: Vec<(usize, &'static str)>,
    differences: Vec<String>,
}

/// The model and the evaluator on one case, without its expected values.
fn both(case: &Case, model: &Answer) -> Both {
    let mut out = Both::default();
    let octets = octets(case);
    let evaluator = evaluator(&octets, case.mode, &case.case.setting);
    let (model, evaluator) = match (model, evaluator) {
        (Ok(model), Ok(evaluator)) => (model, evaluator),
        (model, evaluator) => {
            out.stream_faults = 1;
            let (model, evaluator) = (model.as_ref().err(), evaluator.as_ref().err());
            if model != evaluator {
                let text = format!("stream: model {model:?}, evaluator {evaluator:?}");
                out.differences.push(text);
            }
            return out;
        }
    };
    if model.len() != evaluator.len() {
        let numbers = (model.len(), evaluator.len());
        out.differences.push(format!("number of rows: {numbers:?}"));
    }
    for (model, evaluator) in model.iter().zip(&evaluator) {
        let head = |line, kind, uid: &Option<String>, method: &Option<String>| {
            (line, kind, uid.clone(), method.clone())
        };
        let ours = head(model.line, model.kind, &model.uid, &model.method);
        let theirs = head(
            evaluator.line,
            evaluator.kind,
            &evaluator.uid,
            &evaluator.method,
        );
        if ours != theirs {
            let text = format!("row: model {ours:?}, evaluator {theirs:?}");
            out.differences.push(text);
        }
        if let Some(reason) = evaluator.waits {
            out.rows[2] += 1;
            out.waiting.push((model.line, reason));
            continue;
        }
        if model.gives != evaluator.gives {
            let sides = (&model.gives, &evaluator.gives);
            out.differences
                .push(format!("line {}: {sides:?}", model.line));
        }
        match &model.gives {
            Ok(items) => {
                out.rows[0] += 1;
                out.items += items.len();
            }
            Err(_) => out.rows[1] += 1,
        }
        let ours = model.zones.iter();
        let ours: Vec<_> = ours.map(|zone| (&*zone.name, &*zone.version)).collect();
        let theirs = evaluator.zones.iter();
        let theirs: Vec<_> = theirs.map(|zone| (zone.name(), zone.version())).collect();
        out.taken += ours.len();
        if ours != theirs {
            let text = format!("zone of line {}: {ours:?} and {theirs:?}", model.line);
            out.differences.push(text);
        }
    }
    // Every name in the file, in every row, whether the row asks for it or not. The zone
    // that a row took has been compared above, by its version. `every_zone_that_a_row_takes`
    // asks for its offsets.
    let definitions = Definitions::read(&octets).expect("the same rows");
    let definitions = definitions.expect("no fault of the stream");
    for row in 0..definitions.rows().len() {
        for name in names(&octets) {
            let mut taken = model[row].zones.iter();
            if evaluator[row].waits.is_none() && taken.any(|zone| zone.name == name) {
                out.names[0] += 1;
                continue;
            }
            match definitions.zone(row, &name) {
                Ok(Same::Zone(_)) => out.names[0] += 1,
                Ok(Same::Fault(_)) => out.names[1] += 1,
                Ok(Same::Nothing) => out.names[2] += 1,
                Err(text) => out.differences.push(text),
            }
        }
    }
    out
}

/// The zones that the rows of the cases take from the file, with the offsets around each
/// change. `both` compares them by the version alone.
#[test]
#[ignore = "the zones are computed again, run by mise run fresh-properties"]
fn every_zone_that_a_row_takes() {
    let cases = cases();
    let answered: Vec<_> = cases.iter().zip(answers()).collect();
    let taken = on_every_core(&answered, |((_, case), answer)| {
        let Ok(rows) = answer else {
            return 0;
        };
        let octets = octets(case);
        let definitions = Definitions::read(&octets).expect("the same rows");
        let definitions = definitions.expect("no fault of the stream");
        let zones = rows.iter().enumerate();
        let zones =
            zones.flat_map(|(row, answer)| answer.zones.iter().map(move |zone| (row, zone)));
        let compared = zones.map(|(row, zone)| {
            let same = definitions.zone(row, &zone.name);
            let same = same.unwrap_or_else(|text| panic!("{}: {text}", case.case.name));
            assert!(matches!(same, Same::Zone(_)), "{}", case.case.name);
        });
        compared.count()
    });
    // The 130 of the test below, and those of the rows that wait: three with one zone, and
    // three where an end or an override adds one of the definitions, two of them beside a
    // zone of the resolver.
    assert_eq!(taken.iter().sum::<usize>(), 137);
}

/// Every case through both sides, with each name of a definition or a date. A case that is
/// added changes the numbers. Look at what moved.
#[test]
#[ignore = "every name of every row of every case, run by mise run fresh-properties"]
fn both_sides_agree_on_every_case() {
    let cases = cases();
    let answered: Vec<_> = cases.iter().zip(answers()).collect();
    let done = on_every_core(&answered, |((_, case), answer)| both(case, answer));
    let mut sum = Both::default();
    let mut waiting = Vec::new();
    for ((_, case), found) in cases.iter().zip(done) {
        let name = case.case.name;
        let rows = found.waiting.iter();
        waiting.extend(rows.map(|&(line, reason)| (name, line, reason)));
        let texts = found.differences.iter();
        sum.differences
            .extend(texts.map(|text| format!("{name}: {text}")));
        sum.stream_faults += found.stream_faults;
        sum.items += found.items;
        sum.taken += found.taken;
        for place in 0..3 {
            sum.rows[place] += found.rows[place];
            sum.names[place] += found.names[place];
        }
    }
    assert_eq!(cases.len(), 208);
    waiting.sort_unstable();
    assert_eq!(waiting, WAITING);
    let expected = Both {
        stream_faults: 2,
        rows: [138, 181, 9],
        items: 258,
        taken: 130,
        names: [231, 1_466, 83],
        waiting: vec![],
        differences: vec![],
    };
    assert_eq!(sum, expected);
}

// ---------------------------------------------------------------- generated files

#[test]
#[ignore = "500 files and their pinned counts, run by mise run fresh-properties"]
fn every_generated_definition() {
    generated::every_file();
}

fn case(name: &str) -> Case {
    let mut cases = ALL.iter().flat_map(|group| group.iter());
    *cases.find(|case| case.case.name == name).expect(name)
}

/// The differences of the model from a case.
fn differences(case: &Case) -> Vec<String> {
    compare(case, &model(case)).differences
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
        let answer = model(good);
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
