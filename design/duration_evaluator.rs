//! The evaluator's event ends against the hand-derived cases and against the
//! independent model.
//!
//! Neither side is adjusted to the other here. A case agrees, or it is counted as
//! not comparable with the reason. Every count is asserted. See "Event ends and overlap" in
//! docs/testing.md, also for how to replay a failure.
#[allow(dead_code)]
#[path = "kit.rs"]
mod kit;

use super::duration_cases::{self, Ask, Case, Expect, Input, Member};
use super::duration_reference::{self as model, Fault, Fold, Plan as ModelPlan, Source, DAY, LAST};
use super::{generated, instant, offsets, shown, zone, Generated, NEAR};
use kit::instant as at;
use occura::recurrence::cron::{Cron, Dialect};
use occura::recurrence::temporal::{Interval, Spec, SpecPlan};
use occura::recurrence::{
    Error, Gap, IanaZone, Length, Limits, Next, Overlap, Page, Plan, Policy, Reason, Schedule,
    Transition, Zone, PRE_TRANSITION,
};
use proptest::prelude::*;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::Mutex;

const WORK: usize = 10_000_000;
const SEED: u64 = 0x124_2026_1224;

// ---------------------------------------------------------------- translation

fn policy(of: model::Policy) -> Policy {
    Policy {
        gap: match of.gap {
            model::Gap::Skip => Gap::Skip,
            model::Gap::Forward => Gap::ShiftForward,
            model::Gap::Backward => Gap::ShiftBackward,
            model::Gap::Boundary => Gap::Transition,
            model::Gap::Reject => Gap::Error,
        },
        overlap: match of.fold {
            Fold::Earlier => Overlap::Earlier,
            Fold::Later => Overlap::Later,
            Fold::Both => Overlap::Both,
            Fold::Skip => Overlap::Skip,
            Fold::Reject => Overlap::Error,
        },
        ..PRE_TRANSITION
    }
}

/// The evaluator's zone of a name, from its own reader or the made-up table.
fn engine_zone(name: &str) -> Zone {
    thread_local!(static LOADED: RefCell<BTreeMap<String, Zone>> = RefCell::default());
    let make = || match duration_cases::MADE_UP.iter().find(|z| z.0 == name) {
        Some(&(name, first, changes)) => {
            let change = |&(t, offset): &(&str, i64)| Transition {
                at: at(instant(t)),
                offset: offset as i32,
            };
            let changes: Vec<_> = changes.iter().map(change).collect();
            Zone::new(name, "made up", first as i32, &changes).unwrap()
        }
        None => IanaZone::load(name).unwrap().as_zone(),
    };
    LOADED.with_borrow_mut(|loaded| loaded.entry(name.into()).or_insert_with(make).clone())
}

/// The evaluator's error in the terms of the model.
fn fault(error: Error) -> Fault {
    match error {
        Error::Invalid(Reason::Cursor) => Fault::Cursor,
        Error::Invalid(Reason::RangeOrPageSize) => Fault::RangeOrPageSize,
        Error::Invalid(_) => Fault::Invalid,
        Error::Unsupported(Reason::MixedTimeBases) => Fault::MixedTimeBases,
        Error::Unsupported(Reason::Parameter) => Fault::Parameter,
        Error::Unsynchronized => Fault::Unsynchronized,
        Error::MissingTime => Fault::MissingTime,
        Error::RepeatedTime => Fault::RepeatedTime,
        Error::OutOfRange => Fault::OutOfRange,
        Error::InputLimit => Fault::InputLimit,
        other => panic!("no fault of the model is {other:?}"),
    }
}

fn length((days, seconds): (i64, i64)) -> Length {
    Length::nominal(days as u64, seconds as u64)
}

fn compile(text: &str, zone: &str, of: model::Policy) -> Result<Plan, Error> {
    let schedule = Schedule::parse(text)?;
    match schedule.compile() {
        // Zoned, floating and DATE.
        Err(Error::MissingZone) => schedule.compile_in(engine_zone(zone), policy(of)),
        utc => utc,
    }
}

/// 1970 through 2100, the years in which a Temporal spec has starts.
const INTERVALS: std::ops::Range<i64> = 0..4_133_980_800;

/// A plan of another format in which every second is a start. An interval
/// ignores the zone for its starts, and the days of a length use it. Starts lie in
/// [`INTERVALS`].
fn every_second(zone: &str, of: model::Policy) -> SpecPlan {
    let spec = Spec::new().interval(Interval::new(1, 0).unwrap()).unwrap();
    let plan = spec.compile_in(engine_zone(zone), Some(policy(of)));
    plan.unwrap()
}

type Ended = Result<Option<i64>, Fault>;

fn ended(end: Result<Option<occura::recurrence::Instant>, Error>) -> Ended {
    end.map(|end| end.map(|t| t.unix_seconds())).map_err(fault)
}

fn end_of(plan: &Plan, t: i64) -> Ended {
    ended(plan.end_of(at(t), WORK))
}

// ---------------------------------------------------------------- hand-derived cases

/// What the evaluator can be asked in a hand-derived case.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Scope {
    /// The whole answer.
    Whole,
    /// The ends of the items of a page, but not which items it has.
    EndsOfAPage,
    /// A page without items, or a fault of the query.
    NoOverlapQuery,
    /// Ends of a `RecurrenceSet`.
    NoEndsOfSets,
    /// Given starts before 1970, where an interval has none.
    BeforeIntervals,
}

/// Every occurrence of a plan, by its queries for starts, with its end.
fn occurrences(plan: &Plan) -> Vec<(i64, Ended)> {
    let mut out = Vec::new();
    let mut next = plan.next_at_or_after(at(model::FIRST), WORK);
    while let Next::At(t) = next.unwrap() {
        out.push((t.unix_seconds(), end_of(plan, t.unix_seconds())));
        assert!(out.len() < 100, "a case that lists all has few");
        next = plan.next(t, WORK);
    }
    out
}

fn by_hand(items: &[(&str, &str)]) -> Vec<(i64, Ended)> {
    let end = |end: &str| match end {
        "-" => Err(Fault::OutOfRange),
        end => Ok(Some(instant(end))),
    };
    items.iter().map(|&(s, e)| (instant(s), end(e))).collect()
}

/// The part of a case that was compared, or how the two answers differ.
fn compare(case: &Case) -> Result<Scope, String> {
    let &[Member {
        input,
        zone,
        policy: of,
        ..
    }] = case.members
    else {
        return Ok(Scope::NoEndsOfSets);
    };
    let same = |got: String, want: String| match got == want {
        true => Ok(Scope::Whole),
        false => Err(format!(
            "{}: {}\n  by hand   {want}\n  evaluator {got}",
            case.name, case.why
        )),
    };
    let plan = match input {
        Input::Text(text) => compile(text, zone, of),
        Input::Attached(text, days, seconds) => {
            compile(text, zone, of).and_then(|plan| plan.lasting(length((days, seconds))))
        }
        Input::Starts(starts, days, seconds) => {
            let Expect::Ends(items) = case.expect else {
                panic!("{}", case.name)
            };
            if !starts.iter().all(|t| INTERVALS.contains(&instant(t))) {
                return Ok(Scope::BeforeIntervals);
            }
            let mut plan = every_second(zone, of);
            if (days, seconds) != (0, 0) {
                plan = plan.lasting(length((days, seconds))).unwrap();
            }
            let end = |t: &&str| (instant(t), ended(plan.end_of(at(instant(t)), WORK)));
            let got: Vec<_> = starts.iter().map(end).collect();
            return same(format!("{got:?}"), format!("{:?}", by_hand(items)));
        }
    };
    let plan = match (plan, case.ask, case.expect) {
        // A query can fail with the same fault, and then the plan compiles.
        (Err(error), _, expect) => {
            return same(
                format!("{:?}", Expect::Fails(fault(error))),
                format!("{expect:?}"),
            )
        }
        (Ok(plan), ..) => plan,
    };
    match (case.ask, case.expect) {
        (Ask::All, Expect::Ends(items)) => same(
            format!("{:?}", occurrences(&plan)),
            format!("{:?}", by_hand(items)),
        ),
        (Ask::All, expect) => Err(format!("{}: compiles, not {expect:?}", case.name)),
        (Ask::EndOf(start), expect) => {
            let want = match expect {
                Expect::End(end) => Ok(end.map(instant)),
                Expect::Fails(fault) => Err(fault),
                _ => panic!("{}", case.name),
            };
            let got = end_of(&plan, instant(start));
            same(format!("{got:?}"), format!("{want:?}"))
        }
        (Ask::Window(..), Expect::Page(items @ [_, ..], _)) => {
            let want = by_hand(items);
            let got: Vec<_> = want.iter().map(|&(s, _)| (s, end_of(&plan, s))).collect();
            same(format!("{got:?}"), format!("{want:?}")).map(|_| Scope::EndsOfAPage)
        }
        (Ask::Window(..), _) => Ok(Scope::NoOverlapQuery),
    }
}

#[test]
fn hand_derived_cases_in_the_evaluator() {
    let tables = [
        ("profile", duration_cases::PROFILE),
        ("ends", duration_cases::ENDS),
        ("queries", duration_cases::QUERIES),
        ("outside", duration_cases::OUTSIDE),
    ];
    let mut counts: BTreeMap<(&str, Scope), usize> = BTreeMap::new();
    let mut wrong = Vec::new();
    for (table, cases) in tables {
        for case in cases {
            match compare(case) {
                Ok(scope) => *counts.entry((table, scope)).or_default() += 1,
                Err(difference) => wrong.push(difference),
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    let counts: Vec<_> = counts.into_iter().map(|((t, s), n)| (t, s, n)).collect();
    let want = [
        ("ends", Scope::Whole, 86),
        ("ends", Scope::BeforeIntervals, 1),
        ("outside", Scope::Whole, 7),
        ("outside", Scope::EndsOfAPage, 2),
        ("outside", Scope::NoOverlapQuery, 1),
        ("profile", Scope::Whole, 48),
        ("profile", Scope::EndsOfAPage, 6),
        ("profile", Scope::NoOverlapQuery, 3),
        ("profile", Scope::NoEndsOfSets, 1),
        ("queries", Scope::Whole, 20),
        ("queries", Scope::EndsOfAPage, 21),
        ("queries", Scope::NoOverlapQuery, 38),
        ("queries", Scope::NoEndsOfSets, 21),
    ];
    assert_eq!(counts, want);
}

/// Each fragment as text, and each DURATION alone through `Length`.
#[test]
fn reading_table_in_the_evaluator() {
    let mut values = 0;
    for &(name, text, want) in duration_cases::READING {
        let zone = text.split_once("TZID=").map_or("UTC", |t| {
            let (zone, _) = t.1.split_once(':').unwrap();
            zone
        });
        let plan = compile(text, zone, duration_cases::READING_POLICY);
        let (days, seconds) = match (&plan, want) {
            (Ok(_), Ok(length)) => length,
            (got, want) => {
                let got = got
                    .as_ref()
                    .map(|_| "compiles")
                    .map_err(|e| fault(e.clone()));
                assert_eq!(got.err(), want.err(), "{name}: {text}");
                continue;
            }
        };
        let plan = plan.unwrap();
        // All of these are in UTC, where a day has 86,400 seconds.
        assert_eq!(zone, "UTC", "{name}");
        let line = |of: &str| {
            let line = text.lines().find(|line| line.starts_with(of))?;
            Some(line.split_once(':').unwrap().1)
        };
        let start = line("DTSTART").unwrap();
        let start = match start.len() {
            8 => instant(&format!("{start}T000000Z")),
            _ => instant(start),
        };
        let end = start + days * DAY + seconds;
        let end = if end > LAST {
            Err(Fault::OutOfRange)
        } else {
            Ok(Some(end))
        };
        assert_eq!(end_of(&plan, start), end, "{name}: {text}");
        if let Some(value) = line("DURATION") {
            assert_eq!(
                value.parse(),
                Ok(length((days, seconds))),
                "{name}: {value}"
            );
            values += 1;
        }
        // "A plan that already has a length, written or attached, refuses
        // another." One without an end has only a default.
        let given = line("DURATION").or(line("DTEND")).is_some();
        let again = plan.lasting(Length::nominal(1, 0)).map(|_| ());
        let refused = Err(Error::Invalid(Reason::ExistingLength));
        assert_eq!(again, if given { refused } else { Ok(()) }, "{name}");
    }
    assert_eq!((duration_cases::READING.len(), values), (61, 13));
}

/// The first fault of each line with dates, with its reason where the profile
/// names one. A period and a UTC value on a zoned start are refused so far, so the
/// rows that need one are not compared.
#[test]
fn date_lines_in_the_evaluator() {
    let (mut wrong, mut refused) = (Vec::new(), Vec::new());
    let compile = |text: &str| compile(text, "America/New_York", duration_cases::READING_POLICY);
    for &(name, _, why, text, want) in duration_cases::DATE_LINES {
        let got = compile(text);
        let value_type = Error::Unsupported(Reason::ValueType);
        let period = |line: &str| {
            let line = line.to_ascii_uppercase();
            line.starts_with("RDATE;VALUE=PERIOD;")
        };
        let period = text.lines().any(period) && got.as_ref().err() == Some(&value_type);
        // The first value of the list alone has no fault in the profile.
        let utc = text.contains("\nRDATE:20240604T160000Z,") && {
            let (alone, _) = text.split_once(',').unwrap();
            compile(alone).err() == Some(Error::Unsupported(Reason::MixedTimeBases))
        };
        if period || utc {
            refused.push(name);
            continue;
        }
        let same = match (&got, want) {
            (Ok(plan), Ok(items)) => occurrences(plan) == by_hand(items),
            (Err(Error::Invalid(_)), Err("Invalid")) => true,
            (Err(error), Err(fault)) => format!("{error:?}") == fault,
            _ => false,
        };
        if !same {
            let got = got.map(|plan| occurrences(&plan));
            wrong.push(format!(
                "{name}: {why}\n  {text:?}\n  by hand   {want:?}\n  evaluator {got:?}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    let names = [
        "Z and a leap second in the start of a period",
        "Z and a leap second in the end of a period",
        "a floating value after one in UTC",
        "PERIOD in lowercase",
        "a period repeated, then an RDATE missing",
        "an RDATE missing, then a period repeated",
        "two periods, repeated first",
    ];
    assert_eq!(refused, names);
    assert_eq!(duration_cases::DATE_LINES.len(), 75);
}

/// The cases that `duration_cases` keeps for other implementations. Each window
/// has every item that starts in it, so `between` lists them.
#[test]
fn compared_cases_in_the_evaluator() {
    let mut refused = 0;
    for &(name, _, text, [from, to], expect) in duration_cases::COMPARED {
        let plan = compile(text, "UTC", model::PRE_TRANSITION);
        let Some(items) = expect else {
            assert_eq!(
                plan.map(|_| ()).map_err(fault),
                Err(Fault::Invalid),
                "{name}"
            );
            refused += 1;
            continue;
        };
        let plan = plan.unwrap();
        let window = at(instant(from))..at(instant(to));
        let page = plan
            .between(
                window,
                Limits {
                    work: WORK,
                    items: 9,
                },
            )
            .unwrap();
        let starts = page.items.iter().map(|t| t.unix_seconds());
        let got: Vec<_> = starts.map(|t| (t, end_of(&plan, t))).collect();
        assert_eq!(got, by_hand(items), "{name}");
    }
    assert_eq!((duration_cases::COMPARED.len(), refused), (4, 2));
}

// ---------------------------------------------------------------- the model

/// The model's reading of a fragment.
fn modelled(text: &str, name: &str, of: model::Policy) -> Result<ModelPlan, Fault> {
    model::read(text)?.compile(&zone(name), of)
}

fn model_end(source: &Source, t: i64) -> Ended {
    source.end_of(t).map_err(|answer| match answer {
        model::Answer::Fails(fault) => fault,
        other => panic!("a plan leaves nothing open: {other:?}"),
    })
}

/// Fails unless the two agree. Returns their answer.
fn check_end(plan: &Plan, source: &Source, t: i64) -> Ended {
    let want = model_end(source, t);
    assert_eq!(
        end_of(plan, t),
        want,
        "evaluator, then model, at {}",
        shown(t)
    );
    want
}

// ---------------------------------------------------------------- settled differences

/// "For DATE, validate clock selectors and ignore them": docs/engine.md,
/// "Supported input". The model once applied BYHOUR to the midnight of the date.
#[test]
fn a_clock_selector_on_a_date_is_ignored() {
    let text = "DTSTART;VALUE=DATE:20240309\nRRULE:FREQ=DAILY;BYHOUR=9";
    let plan = compile(text, "UTC", MISSING).unwrap();
    let source = Source::from(modelled(text, "UTC", MISSING).unwrap());
    let start = instant("20240309T000000Z");
    assert_eq!(check_end(&plan, &source, start), Ok(Some(start + DAY)));
}

/// "Only the empty string is the empty schedule." The model once missed DTSTART.
#[test]
fn the_empty_string_has_no_ends() {
    let plan = compile("", NEW_YORK, MISSING).unwrap();
    let source = Source::from(modelled("", NEW_YORK, MISSING).unwrap());
    for t in [model::FIRST, instant("20240310T060000Z"), LAST] {
        assert_eq!(check_end(&plan, &source, t), Ok(None));
    }
    for (name, of) in [("a line break", "\n"), ("two", "\n\n")] {
        assert_eq!(
            compile(of, NEW_YORK, MISSING).map(|_| ()).map_err(fault),
            Err(Fault::Invalid),
            "{name}"
        );
    }
}

/// Issue 124, the smallest case. "For `matches` at t on a plan the cutoff is t if t
/// is a start of that plan: a rejected label whose first projection is t does not
/// fail it." The model once failed there. New York skips from 02:00 to 03:00 on March
/// 10, 2024, at 07:00Z. The labels are 01:00, which is 06:00Z, and the missing
/// 02:00, which projects to 06:00Z by −04:00 and to 07:00Z by −05:00.
const SMALLEST: &str = "DTSTART;TZID=America/New_York:20240310T010000\nRRULE:FREQ=HOURLY;COUNT=2";
const NEW_YORK: &str = "America/New_York";
const MISSING: model::Policy = model::Policy {
    gap: model::Gap::Reject,
    fold: Fold::Earlier,
};

#[test]
fn a_label_that_projects_first_to_a_start() {
    let plan = compile(SMALLEST, NEW_YORK, MISSING).unwrap();
    let source = Source::from(modelled(SMALLEST, NEW_YORK, MISSING).unwrap());
    let t = instant("20240310T060000Z");
    assert_eq!(check_end(&plan, &source, t), Ok(Some(t)));
    // Around it: the span is closed, and it begins at `t`.
    let missing = Err(Fault::MissingTime);
    for (text, want) in [
        ("20240310T055959Z", Ok(None)),
        ("20240310T060001Z", missing),
        ("20240310T070000Z", missing),
    ] {
        assert_eq!(check_end(&plan, &source, instant(text)), want, "{text}");
    }
    // Alone the missing label fails there.
    let alone = SMALLEST
        .replace("0310T010000", "0309T020000")
        .replace("HOURLY", "DAILY");
    let plan = compile(&alone, NEW_YORK, MISSING).unwrap();
    assert_eq!(end_of(&plan, t), missing);
}

fn fails<T>() -> Result<T, Error> {
    Err(Error::MissingTime)
}

/// The same label in the queries for starts, which `end_of` rests on. Expected values
/// are from "When a DST error affects a query" in docs/engine.md and, for
/// `previous`, from its rule in docs/cron.md. Hourly at a quarter past from 00:15
/// EST: 05:15Z, 06:15Z, the missing 02:15 with 06:15Z and 07:15Z, then 03:15 EDT,
/// which is 07:15Z.
#[test]
fn the_same_label_in_queries_for_starts() {
    let text = "DTSTART;TZID=America/New_York:20240310T001500\nRRULE:FREQ=HOURLY";
    let plan = compile(text, NEW_YORK, MISSING).unwrap();
    let cron = Cron::parse(Dialect::Posix2017, "15 * * * *").unwrap();
    let cron = cron
        .compile_in(engine_zone(NEW_YORK), Some(policy(MISSING)))
        .unwrap();
    let time = |text: &str| at(instant(&format!("20240310T{text}Z")));
    let found = |text: &str| Ok(Next::At(time(text)));
    for (after, want) in [
        // The answer is known, and the label projects first to it, not before.
        ("061459", found("061500")),
        ("061500", fails()),
        ("071459", fails()),
        ("071500", found("081500")),
    ] {
        assert_eq!(plan.next(time(after), WORK), want, "{after}");
        assert_eq!(cron.next(time(after), WORK), want, "{after}");
    }
    assert_eq!(plan.next_at_or_after(time("061500"), WORK), found("061500"));
    assert_eq!(plan.next_at_or_after(time("061501"), WORK), fails());
    for (second, want) in [
        ("061459", Ok(false)),
        // The cutoff of `matches` is the start itself.
        ("061500", Ok(true)),
        ("061501", fails()),
        ("071500", fails()),
        ("071501", Ok(false)),
    ] {
        assert_eq!(plan.matches(time(second), WORK), want, "{second}");
        assert_eq!(cron.matches(time(second), WORK), want, "{second}");
    }
    let limits = |items| Limits { work: WORK, items };
    let page = |item: &str| Page {
        items: vec![time(item)],
        more: Some(time(item)),
    };
    let day = time("050000")..time("120000");
    // 06:15Z is the lookahead of a page of one, and the label is not before it.
    assert_eq!(plan.between(day.clone(), limits(1)), Ok(page("051500")));
    assert_eq!(cron.between(day.clone(), limits(1)), Ok(page("051500")));
    assert_eq!(
        plan.resume(day.clone(), time("050000"), limits(1)),
        Ok(page("051500"))
    );
    // With 06:15Z as an item the page needs a lookahead after it.
    assert_eq!(plan.between(day.clone(), limits(2)), fails());
    assert_eq!(plan.resume(day, time("051500"), limits(1)), fails());
    // A page of the one second has no lookahead, so the whole second counts.
    let second = time("061500")..time("061501");
    assert_eq!(plan.between(second.clone(), limits(1)), fails());
    assert_eq!(cron.between(second, limits(1)), fails());
    // The mirror, with e = 06:15Z and l = 07:15Z: it fails if e < t and l > r.
    assert_eq!(cron.previous(time("061500"), WORK), found("051500"));
    assert_eq!(cron.previous(time("061501"), WORK), fails());
    assert_eq!(cron.previous(time("071500"), WORK), fails());
    assert_eq!(cron.previous(time("071501"), WORK), found("071500"));
}

// ---------------------------------------------------------------- generated events

/// Counts by what was compared. A property fails before it counts a difference.
#[derive(Default)]
struct Tally(Mutex<BTreeMap<&'static str, usize>>);

impl Tally {
    fn add(&self, what: &'static str, n: usize) {
        *self.0.lock().unwrap().entry(what).or_default() += n;
    }
    /// The counts hold for the fixed seed and number of cases only.
    fn check(self, want: &[(&str, usize)]) {
        let got: Vec<_> = self.0.into_inner().unwrap().into_iter().collect();
        println!("{got:?}");
        let set = |name| std::env::var_os(name).is_some();
        if !set("PROPTEST_CASES") && !set("PROPTEST_RNG_SEED") {
            assert_eq!(got, want);
        }
    }
}

/// Instants to ask about: the starts closest to the change, a second beside each,
/// and each change nearby with the ends of the spans at its edges.
fn probes(g: &Generated, source: &Source) -> Vec<i64> {
    let mut starts: Vec<i64> = source
        .occurrences((g.near + 6 * DAY).min(LAST + 1))
        .into_keys()
        .collect();
    starts.sort_by_key(|&s| (s - g.near).abs());
    starts.truncate(12);
    let mut out: Vec<i64> = starts.iter().flat_map(|&s| [s - 1, s, s + 1]).collect();
    for (t, before, after) in zone(g.zone).changes() {
        if (t - g.near).abs() <= 6 * DAY {
            let width = after - before;
            out.extend([t - width, t - 1, t, t + 1, t + width]);
        }
    }
    out.retain(|t| (model::FIRST + 1..=LAST).contains(t));
    out.sort_unstable();
    out.dedup();
    out
}

/// A length to attach, as in `lasting`: also zero, past the limit, and to a plan
/// that has one or that counts dates.
fn attached() -> impl Strategy<Value = Option<(i64, i64)>> {
    let days = prop::sample::select(vec![0, 0, 1, 1, 2, 7, 3_652_058, 3_652_059]);
    let seconds = prop::sample::select(vec![0, 0, 1, 3_600, 5_400, 86_399, 86_400, 108_000]);
    prop::option::weighted(0.25, (days, seconds))
}

/// Generated events under all 25 policies near the changes of `NEAR`.
#[test]
fn generated_ends_equal_the_model() {
    let tally = Tally::default();
    kit::on_every_core(
        kit::config(4_000, SEED),
        file!(),
        || (generated(), attached(), prop::collection::vec(offsets(), 4)),
        |(g, more, others)| {
            let ours = modelled(&g.text, g.zone, g.policy);
            let theirs = compile(&g.text, g.zone, g.policy);
            let (ours, theirs) = match (ours, theirs) {
                (Ok(ours), Ok(theirs)) => (ours, theirs),
                (ours, theirs) => {
                    let (ours, theirs) = (ours.map(|_| ()), theirs.map(|_| ()));
                    assert_eq!(theirs.map_err(fault), ours, "compiling");
                    return tally.add("events refused by both", 1);
                }
            };
            let (ours, theirs) = match more {
                None => (ours, theirs),
                Some((days, seconds)) => {
                    let longer = ours.attach(model::Length::new(days, seconds));
                    let attached = theirs.clone().lasting(length((days, seconds)));
                    match (longer, attached) {
                        (Ok(ours), Ok(theirs)) => (ours, theirs),
                        (longer, attached) => {
                            let (longer, attached) = (longer.map(|_| ()), attached.map(|_| ()));
                            assert_eq!(attached.map_err(fault), longer, "attaching");
                            tally.add("lengths refused by both", 1);
                            // Go on with the event as it was.
                            let ours = modelled(&g.text, g.zone, g.policy);
                            (ours.unwrap(), theirs)
                        }
                    }
                }
            };
            let source = Source::from(ours);
            let mut asked = probes(&g, &source);
            let other = |&(offset, _): &(i64, u32)| (g.near + offset).clamp(model::FIRST + 1, LAST);
            asked.extend(others.iter().map(other));
            let (mut ends, mut failed) = (0, 0);
            for &t in &asked {
                match check_end(&theirs, &source, t) {
                    Ok(Some(_)) => ends += 1,
                    Err(_) => failed += 1,
                    Ok(None) => {}
                }
            }
            tally.add("events that agree", 1);
            tally.add("instants", asked.len());
            tally.add("instants with an end", ends);
            tally.add("instants with a fault", failed);
        },
    );
    tally.check(&[
        ("events refused by both", 265),
        ("events that agree", 3_735),
        ("instants", 98_363),
        ("instants with a fault", 2_719),
        ("instants with an end", 23_366),
        ("lengths refused by both", 809),
    ]);
}

/// The end as a function of the start alone, for a plan of another format. Any
/// second can be a start, also in the second pass of a repeated hour.
#[test]
fn ends_of_any_start_equal_the_model() {
    let tally = Tally::default();
    kit::on_every_core(
        kit::config(4_000, SEED),
        file!(),
        || {
            let zones = prop::sample::select(NEAR.to_vec());
            let start = (offsets(), 0..900i64).prop_map(|((quarter, _), second)| quarter + second);
            (zones, super::gaps(), super::folds(), start, attached())
        },
        |((name, near), gap, fold, start, given)| {
            let of = model::Policy { gap, fold };
            let start = (instant(near) + start).clamp(model::FIRST, LAST);
            if !INTERVALS.contains(&start) {
                return tally.add("starts outside 1970 to 2100", 1);
            }
            let ours = ModelPlan::from_starts([start], &zone(name), of);
            let theirs = every_second(name, of);
            let (ours, theirs) = match given {
                None => (Ok(ours), Ok(theirs)),
                Some((days, seconds)) => (
                    ours.attach(model::Length::new(days, seconds)),
                    theirs.lasting(length((days, seconds))),
                ),
            };
            match (ours, theirs) {
                (Ok(ours), Ok(theirs)) => {
                    let got = ended(theirs.end_of(at(start), WORK));
                    assert_eq!(got, model_end(&ours.into(), start), "evaluator, then model");
                    tally.add(
                        if got.is_ok() {
                            "ends"
                        } else {
                            "ends out of range"
                        },
                        1,
                    );
                }
                (ours, theirs) => {
                    let (ours, theirs) = (ours.map(|_| ()), theirs.map(|_| ()));
                    assert_eq!(theirs.map_err(fault), ours, "attaching");
                    tally.add("lengths refused by both", 1);
                }
            }
        },
    );
    tally.check(&[
        ("ends", 2_780),
        ("ends out of range", 61),
        ("lengths refused by both", 176),
        ("starts outside 1970 to 2100", 983),
    ]);
}

/// Lines with and without faults in any order: which fault is reported.
#[test]
fn generated_faults_equal_the_model() {
    let tally = Tally::default();
    kit::on_every_core(
        kit::config(4_000, SEED),
        file!(),
        || {
            // DTSTART and DTEND in one basis for each index, and most lines of an
            // event in the same one.
            const ZONED: &str = ";TZID=America/New_York:";
            let form =
                |basis: usize| [":", ":", ";VALUE=DATE:", ZONED, ";TZID=Europe/London:"][basis];
            let start = |basis| match basis {
                0 => "20240309T120000Z",
                2 => "20240309",
                _ => "20240309T120000",
            };
            let end = |basis, late: usize| match basis {
                0 => ["20240309T120000Z", "20240310T023000Z", "20240310T120000Z"][late],
                2 => ["20240309", "20240310", "20240312"][late],
                // 02:30 is missing in New York.
                _ => ["20240309T110000", "20240310T023000", "20240310T120000"][late],
            };
            let duration = [
                ":P1D",
                ":PT1H",
                ":p2w",
                ":-PT1H",
                ":PT0S",
                ":P0D",
                ":P1DT",
                ":P1W1D",
                ":P3652059D",
                ":P3652058DT24H",
                ":PT99999999999999999999H",
                ";X=Y:PT1H",
            ];
            let rule = [
                "FREQ=DAILY",
                "FREQ=DAILY;BYHOUR=9",
                "FREQ=DAILY;INTERVAL=0",
                "FREQ=WEEKLY;COUNT=3",
            ];
            let line = || {
                let other = prop::option::weighted(0.1, 0..5usize);
                (
                    0..9u8,
                    other,
                    0..3usize,
                    prop::sample::select(duration.to_vec()),
                )
            };
            let rule = prop::option::of(prop::sample::select(rule.to_vec()));
            let lines = prop::collection::vec(line(), 0..=2);
            (0..4usize, 0..12u8, lines, rule)
                .prop_map(move |(basis, starts, lines, rule)| {
                    // No DTSTART in one of 12 and two in another.
                    let starts = match starts {
                        0 => 0,
                        1 => 2,
                        _ => 1,
                    };
                    let mut out = vec![format!("DTSTART{}{}", form(basis), start(basis)); starts];
                    out.extend(lines.into_iter().map(|(kind, other, late, duration)| {
                        let basis = other.unwrap_or(basis);
                        match kind {
                            0..=4 => format!("DTEND{}{}", form(basis), end(basis, late)),
                            _ => format!("DURATION{duration}"),
                        }
                    }));
                    out.extend(rule.map(|rule| format!("RRULE:{rule}")));
                    out
                })
                .prop_shuffle()
                .prop_map(|lines| lines.join("\n"))
        },
        |text| {
            let of = MISSING;
            // The model takes one zone, which is UTC for a fragment in UTC.
            let read = |text: &str| {
                let plan = match modelled(text, NEW_YORK, of) {
                    Err(Fault::NotModelled) => modelled(text, "UTC", of),
                    plan => plan,
                };
                plan.map(|_| ())
            };
            let ours = read(&text);
            if ours == Err(Fault::NotModelled) {
                return tally.add("not modelled", 1);
            }
            let theirs = compile(&text, NEW_YORK, of).map(|_| ()).map_err(fault);
            assert_eq!(theirs, ours, "evaluator, then model: {text:?}");
            let kind = match ours {
                Ok(()) => "read by both",
                Err(Fault::Invalid) => "Invalid",
                Err(Fault::MixedTimeBases) => "MixedTimeBases",
                Err(Fault::Parameter) => "Parameter",
                Err(Fault::OutOfRange) => "OutOfRange",
                Err(Fault::Unsynchronized) => "Unsynchronized",
                Err(Fault::MissingTime) => "MissingTime",
                Err(other) => panic!("{other:?}: {text:?}"),
            };
            tally.add(kind, 1);
        },
    );
    tally.check(&[
        ("Invalid", 2_230),
        ("MissingTime", 55),
        ("MixedTimeBases", 141),
        ("OutOfRange", 83),
        ("Parameter", 130),
        ("Unsynchronized", 152),
        ("read by both", 1_209),
    ]);
}
