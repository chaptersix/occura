//! The evaluator's event ends against the hand-derived cases and against the
//! independent model.
//!
//! Neither side is adjusted to the other here. A case agrees, or it is in a class with
//! a name, or it is counted as not comparable with the reason. Every count is
//! asserted. See "Event ends and overlap" in docs/testing.md, also for how to replay
//! a failure.
#[allow(dead_code)]
#[path = "kit.rs"]
mod kit;

use super::duration_cases::{self, Ask, Case, Expect, Input, Member};
use super::duration_reference::{
    self as model, Answer, Fault, Fold, Plan as ModelPlan, Side, Source, DAY, LAST,
};
use super::{bound, generated, instant, neighbours, offsets, shown, zone, Generated, NEAR};
use kit::instant as at;
use occura::recurrence::cron::{Cron, CronPlan, Dialect};
use occura::recurrence::temporal::{Interval, Spec, SpecPlan};
use occura::recurrence::{
    Error, Gap, IanaZone, Instant, Length, Limits, Next, Occurrences, Overlap, Page, Plan, Policy,
    QueryTime, Reason, RecurrenceSet, Schedule, Spans, Transition, Zone, PRE_TRANSITION,
};
use proptest::prelude::*;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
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
const INTERVALS: Range<i64> = 0..4_133_980_800;

/// A plan of another format in which every second is a start. An interval
/// ignores the zone for its starts, and the days of a length use it. Starts lie in
/// [`INTERVALS`].
fn every_second(zone: &str, of: model::Policy) -> SpecPlan {
    let spec = Spec::new().interval(Interval::new(1, 0).unwrap()).unwrap();
    let plan = spec.compile_in(engine_zone(zone), Some(policy(of)));
    plan.unwrap()
}

type Ended = Result<Option<i64>, Fault>;

fn ended(end: Result<Option<Instant>, Error>) -> Ended {
    end.map(|end| end.map(|t| t.unix_seconds())).map_err(fault)
}

fn end_of(plan: &Plan, t: i64) -> Ended {
    ended(plan.end_of(at(t), WORK))
}

// ---------------------------------------------------------------- the overlap query

/// The bounds of a window, as whole seconds and nanoseconds, for both sides.
#[derive(Clone, Copy, Debug)]
struct Bounds {
    from: (i64, u32),
    to: (i64, u32),
}

impl Bounds {
    fn model(self) -> model::Window {
        let [from, to] = [self.from, self.to].map(|(s, nanos)| model::Bounded::at(s, nanos));
        model::Window { from, to }
    }
    fn engine(self) -> Range<QueryTime> {
        let [from, to] = [self.from, self.to].map(|(s, n)| QueryTime::from_unix(s, n).unwrap());
        from..to
    }
    /// The last second that can hold a start.
    fn last(self) -> i64 {
        self.model().to.ceil() - 1
    }
}

/// Start and end of each item and the cursor, or the fault.
type Found = Result<model::Page, Fault>;

/// The query of each type that has one.
trait Overlapping {
    fn first(&self, window: Range<QueryTime>, limits: Limits) -> Result<Spans, Error>;
    fn rest(&self, w: Range<QueryTime>, last: Instant, limits: Limits) -> Result<Spans, Error>;

    fn page(&self, window: Bounds, after: Option<i64>, items: usize) -> Found {
        let limits = Limits { work: WORK, items };
        let found = match after {
            None => self.first(window.engine(), limits),
            Some(last) => self.rest(window.engine(), at(last), limits),
        };
        let found = found.map_err(fault)?;
        let more = found.more().map(|(start, key)| {
            assert_eq!(start, key);
            start.unix_seconds()
        });
        let items = found.items().iter().map(|item| {
            assert_eq!(item.key(), item.start());
            (item.start().unix_seconds(), item.end().unix_seconds())
        });
        let items = items.collect();
        Ok(model::Page { items, more })
    }
}

macro_rules! overlapping {
    ($($plan:ty),+) => {$(impl Overlapping for $plan {
        fn first(&self, window: Range<QueryTime>, limits: Limits) -> Result<Spans, Error> {
            self.overlapping(window, limits)
        }
        fn rest(&self, w: Range<QueryTime>, last: Instant, limits: Limits) -> Result<Spans, Error> {
            self.resume_overlapping(w, (last, last), limits)
        }
    })+};
}
overlapping!(Plan, CronPlan, SpecPlan, RecurrenceSet);

/// Given starts as a member of a set. "A member of a set that does not override
/// `Occurrences::spans` has only occurrences of length zero."
struct Listed(BTreeSet<Instant>);

impl Occurrences for Listed {
    fn next(&self, after: Instant, _: usize) -> Result<Next, Error> {
        let next = self.0.iter().find(|&&t| t > after);
        Ok(next.map_or(Next::Exhausted, |&t| Next::At(t)))
    }
    fn matches(&self, t: Instant, _: usize) -> Result<bool, Error> {
        Ok(self.0.contains(&t))
    }
    fn first_in(&self, window: Range<Instant>, _: usize) -> Result<Option<Instant>, Error> {
        Ok(self.0.range(window).next().copied())
    }
}

// ---------------------------------------------------------------- hand-derived cases

/// What the evaluator can be asked in a hand-derived case.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Scope {
    /// The whole answer.
    Whole,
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

/// Every occurrence of a set with its end. A set has no query for one end, so each
/// is asked for as the page of one second. A page of all fails if one end is
/// `OutOfRange`, and this tells which.
fn occurrences_of_a_set(set: &RecurrenceSet) -> Vec<(i64, Ended)> {
    let mut out = Vec::new();
    // No case has a start at the first second.
    let mut next = set.next(at(model::FIRST), WORK);
    while let Next::At(t) = next.unwrap() {
        let s = t.unix_seconds();
        let second = Bounds {
            from: (s, 0),
            to: (s, 1),
        };
        let page = set.page(second, Some(s - 1), 1);
        out.push((
            s,
            page.map(|page| {
                assert_eq!((page.items.len(), page.items[0].0, page.more), (1, s, None));
                Some(page.items[0].1)
            }),
        ));
        assert!(out.len() < 100, "a case that lists all has few");
        next = set.next(t, WORK);
    }
    out
}

fn compile_input(input: Input, zone: &str, of: model::Policy) -> Result<Plan, Error> {
    match input {
        Input::Text(text) => compile(text, zone, of),
        Input::Attached(text, days, seconds) => {
            compile(text, zone, of).and_then(|plan| plan.lasting(length((days, seconds))))
        }
        Input::Starts(..) => unreachable!("not a fragment"),
    }
}

fn compile_set(members: &[Member]) -> RecurrenceSet {
    members.iter().fold(RecurrenceSet::new(), |set, m| {
        let member: Box<dyn Occurrences + Send + Sync> = match m.input {
            Input::Starts(starts, days, seconds) => {
                assert_eq!((days, seconds), (0, 0));
                Box::new(Listed(starts.iter().map(|t| at(instant(t))).collect()))
            }
            input => Box::new(compile_input(input, m.zone, m.policy).unwrap()),
        };
        match m.included {
            true => set.include(member),
            false => set.exclude(member),
        }
    })
}

/// A page by hand and by the evaluator.
fn compare_page(plan: &dyn Overlapping, case: &Case) -> Result<Scope, String> {
    let Ask::Window(from, to, items, after) = case.ask else {
        unreachable!()
    };
    let part = |text: &str| {
        let fraction = text.trim_end_matches('Z').split_once('.');
        let nanos = fraction.map_or(0, |(_, digits)| format!("{digits:0<9}").parse().unwrap());
        assert_eq!(bound(text), model::Bounded::at(instant(text), nanos));
        (instant(text), nanos)
    };
    let window = Bounds {
        from: part(from),
        to: part(to),
    };
    let got = plan.page(window, after.map(instant), items);
    let right = match case.expect {
        Expect::Page(items, more) => {
            let item = |&(s, e): &(&str, &str)| (instant(s), instant(e));
            let items = items.iter().map(item).collect();
            let more = more.map(instant);
            got == Ok(model::Page { items, more })
        }
        Expect::Fails(fault) => got == Err(fault),
        Expect::FailsWithOneOf(faults) => got.as_ref().is_err_and(|got| faults.contains(got)),
        _ => panic!("{}", case.name),
    };
    let (name, why, want) = (case.name, case.why, case.expect);
    match right {
        true => Ok(Scope::Whole),
        false => Err(format!(
            "{name}: {why}\n  by hand   {want:?}\n  evaluator {got:?}"
        )),
    }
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
        return compare_set(case);
    };
    let same = |got: String, want: String| match got == want {
        true => Ok(Scope::Whole),
        false => Err(format!(
            "{}: {}\n  by hand   {want}\n  evaluator {got}",
            case.name, case.why
        )),
    };
    let plan = match input {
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
        input => compile_input(input, zone, of),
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
        (Ask::Window(..), _) => compare_page(&plan, case),
    }
}

fn compare_set(case: &Case) -> Result<Scope, String> {
    let set = compile_set(case.members);
    match (case.ask, case.expect) {
        (Ask::Window(..), _) => compare_page(&set, case),
        (Ask::All, Expect::Ends(items)) => {
            let (got, want) = (occurrences_of_a_set(&set), by_hand(items));
            match got == want {
                true => Ok(Scope::Whole),
                false => Err(format!(
                    "{}: {}\n  by hand   {want:?}\n  evaluator {got:?}",
                    case.name, case.why
                )),
            }
        }
        _ => panic!("{}", case.name),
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
        ("outside", Scope::Whole, 10),
        ("profile", Scope::Whole, 58),
        ("queries", Scope::Whole, 100),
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

/// Raw numbers for one window, a page size and a cursor.
#[derive(Clone, Copy, Debug)]
struct Shape {
    from: (i64, u32),
    to: (i64, u32),
    /// Move a bound beside an end or a start of an occurrence.
    beside: Option<(prop::sample::Index, i64)>,
    until: Option<prop::sample::Index>,
    items: usize,
    after: Option<(i64, u32)>,
}

fn shape() -> impl Strategy<Value = Shape> {
    let index = any::<prop::sample::Index>;
    (
        offsets(),
        offsets(),
        prop::option::weighted(0.4, (index(), -1..=1i64)),
        prop::option::weighted(0.3, index()),
        1..=6usize,
        prop::option::weighted(0.4, offsets()),
    )
        .prop_map(|(from, to, beside, until, items, after)| Shape {
            from,
            to,
            beside,
            until,
            items,
            after,
        })
}

impl Shape {
    /// The window near a change. Some begin within a second of an end, and some
    /// end just after a start, so that it is the last second of the window.
    fn window(self, near: i64, all: &BTreeMap<i64, i64>) -> Bounds {
        let clamp = |(s, nanos): (i64, u32)| ((near + s).clamp(model::FIRST, LAST), nanos);
        let (mut from, mut to) = (clamp(self.from), clamp(self.to));
        let close = |t: &i64| (t - near).abs() <= 6 * DAY && (model::FIRST + 1..LAST).contains(t);
        let ends: Vec<i64> = all.values().copied().filter(close).collect();
        let starts: Vec<i64> = all.keys().copied().filter(close).collect();
        if let (Some((index, beside)), false) = (self.beside, ends.is_empty()) {
            from.0 = index.get(&ends) + beside;
        }
        if let (Some(index), false) = (self.until, starts.is_empty()) {
            to = (index.get(&starts) + 1, 0);
        }
        Bounds {
            from: from.min(to),
            to: from.max(to),
        }
    }
}

/// How the answers to one query compare.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Compared {
    Equal,
    /// A known class, by name.
    Class(&'static str),
}

/// "Where one member fails and another of the same kind has a start at t, whether it
/// fails is unspecified." The model answers `Open` for more than that, and
/// [`outcomes`] gives what the text settles. When a rule replaces this, change
/// [`outcomes`] and delete the constant with its uses.
const SET_MEMBER_ORDER: &str = "set member order, unspecified";
/// A page of a set that this file cannot settle, because it does not know whether an
/// included member fails. It accepts a fault of a label or the page.
const NOT_SETTLED: &str = "set with a member that fails, not settled here";
/// "A set asks each member again from the instant after each start it finds", and
/// after a start in the last second of the window nothing is left to ask about. So
/// a label that projects first to that second fails a plan and not a set of it. The
/// model reads a member as the plan alone.
const LAST_SECOND: &str = "label at a start in the last second, plan and set";

fn label_fault(answer: &Answer) -> bool {
    match answer {
        Answer::Fails(fault) => matches!(fault, Fault::MissingTime | Fault::RepeatedTime),
        Answer::FailsWithOneOf(_) | Answer::Open(_) => true,
        Answer::Page(_) => false,
    }
}

fn of_side(source: &Source, side: Side) -> Vec<&Source> {
    match source {
        Source::Plan(_) => vec![],
        Source::Set(members) => {
            let of = members.iter().filter(|m| m.0 == side);
            of.map(|m| &m.1).collect()
        }
    }
}

/// What `matches` at `t` can answer. One outcome, or several faults, is settled. With
/// an answer beside a fault it is unspecified.
type Outcomes = BTreeSet<Result<bool, Fault>>;

/// `matches` at `t` by the paragraph on sets in "When a DST error affects a query",
/// from what the model says about each plan.
fn outcomes(source: &Source, t: i64) -> Outcomes {
    if let Source::Plan(_) = source {
        return BTreeSet::from([match source.end_of(t) {
            Ok(end) => Ok(end.is_some()),
            Err(Answer::Fails(Fault::OutOfRange)) => Ok(true),
            Err(Answer::Fails(fault)) => Err(fault),
            Err(other) => panic!("a plan leaves nothing open: {other:?}"),
        }]);
    }
    // One of the outcomes of each member, in every combination.
    let choices = |side| {
        let mut all: BTreeSet<Vec<_>> = BTreeSet::from([vec![]]);
        for member in of_side(source, side) {
            let member = outcomes(member, t);
            let longer = |one: &Vec<_>| {
                let more = |&outcome| [&one[..], &[outcome]].concat();
                member.iter().map(more).collect::<Vec<_>>()
            };
            all = all.iter().flat_map(longer).collect();
        }
        all
    };
    let faults = |members: &[Result<bool, Fault>]| -> Outcomes {
        members.iter().copied().filter(|m| m.is_err()).collect()
    };
    let mut out = Outcomes::new();
    let excluded = choices(Side::Exclude);
    for included in choices(Side::Include) {
        out.extend(faults(&included));
        if !included.contains(&Ok(true)) {
            // "It fails if an included member fails and no included member has a
            // start at t." "An excluded member does not fail it" then.
            if faults(&included).is_empty() {
                out.insert(Ok(false));
            }
            continue;
        }
        for excluded in &excluded {
            out.extend(faults(excluded));
            // "It fails if an included member has a start at t, an excluded member
            // fails and no excluded member has a start at t."
            let has = excluded.contains(&Ok(true));
            if has || faults(excluded).is_empty() {
                out.insert(Ok(!has));
            }
        }
    }
    out
}

/// What the excluded members of a set do to a page.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Excluded {
    Answer,
    /// At a start that the merge tests one fails and none has it.
    Fail,
    /// The same, but another one has the start, and no other tested start settles it.
    Unspecified,
}

/// The occurrences of `source` that a page can hold.
fn hits(source: &Source, window: model::Window, after: Option<i64>) -> Vec<(i64, i64)> {
    let hits = source.occurrences(window.to.ceil()).into_iter();
    hits.filter(|&(s, e)| after.is_none_or(|t| s > t) && window.meets(s, e))
        .collect()
}

/// Where the search of a set ends: "at its lookahead, at the first item whose end is
/// outside the supported years, or at b".
fn set_stops(source: &Source, window: model::Window, after: Option<i64>, items: usize) -> i64 {
    let hits = hits(source, window, after).into_iter().enumerate();
    let mut stop = hits.filter(|&(place, hit)| place == items || hit.1 > LAST);
    stop.next().map_or(window.to.ceil(), |(_, hit)| hit.0)
}

/// Whether a label fails an included member. "Each included member is searched as a
/// plan [...] up to its own first occurrence at or after that point that meets the
/// window [...] or up to b." None if that is not a query on a plan.
fn included_members_fail(
    source: &Source,
    window: model::Window,
    after: Option<i64>,
    items: usize,
) -> Option<bool> {
    let stop = set_stops(source, window, after, items);
    let mut fail = false;
    for member in of_side(source, Side::Include) {
        let own = hits(member, window, after);
        if matches!(member, Source::Set(_)) || own.iter().any(|hit| hit.1 > LAST) {
            return None;
        }
        // The member's own page with that occurrence as the lookahead.
        let before = own.iter().filter(|hit| hit.0 < stop).count();
        let answer = match before {
            _ if before == own.len() => member.query(window, after, MANY),
            0 => {
                let to = model::Bounded::at(own[0].0, 0);
                if window.from >= to {
                    return None;
                }
                member.query(model::Window { to, ..window }, after, MANY)
            }
            before => member.query(window, after, before),
        };
        fail |= label_fault(&answer);
    }
    Some(fail)
}

fn excluded_members(
    source: &Source,
    window: model::Window,
    after: Option<i64>,
    items: usize,
) -> Excluded {
    let stop = set_stops(source, window, after, items);
    let tested = of_side(source, Side::Include).into_iter();
    let tested = tested.flat_map(|member| hits(member, window, after));
    let tested: BTreeSet<i64> = tested.map(|hit| hit.0).filter(|&s| s <= stop).collect();
    let mut all = Excluded::Answer;
    for s in tested {
        let members = of_side(source, Side::Exclude);
        let members: Vec<_> = members.into_iter().map(|m| outcomes(m, s)).collect();
        let fails = |m: &Outcomes| m.iter().all(|outcome| outcome.is_err());
        let may_fail = |m: &Outcomes| m.iter().any(|outcome| outcome.is_err());
        let may_have = |m: &Outcomes| m.contains(&Ok(true));
        if !members.iter().any(may_have) && members.iter().any(fails) {
            return Excluded::Fail;
        }
        if members.iter().any(may_fail) {
            all = Excluded::Unspecified;
        }
    }
    all
}

/// The plans that a set includes, at any depth, and what it excludes there.
fn parts<'a>(source: &'a Source, plans: &mut Vec<&'a Source>, excluded: &mut Vec<&'a Source>) {
    if let Source::Plan(_) = source {
        return plans.push(source);
    }
    excluded.extend(of_side(source, Side::Exclude));
    for member in of_side(source, Side::Include) {
        parts(member, plans, excluded);
    }
}

/// Whether only labels of the class [`LAST_SECOND`] fail the query: a plan in the
/// set has a start and a rejected label's first projection in the last second, and
/// up to there nothing fails.
fn only_the_last_second(source: &Source, window: Bounds, after: Option<i64>, items: usize) -> bool {
    let last = window.last();
    let (mut included, mut excluded) = (Vec::new(), Vec::new());
    parts(source, &mut included, &mut excluded);
    let second = model::Window::whole(last, last + 1);
    let fails = |answer| label_fault(&answer);
    // The cutoff of `end_of` at a start is the start, and that of the window its end.
    let class = |plan: &&Source| {
        plan.end_of(last).is_ok_and(|end| end.is_some())
            && fails(plan.query(second, Some(last - 1), 1))
    };
    let begins = window.model().from < model::Bounded::at(last, 0);
    let before = Bounds {
        to: (last, 0),
        ..window
    };
    let before_fails = begins
        && after.is_none_or(|t| t < last)
        && fails(source.query(before.model(), after, items));
    // The other plans do not fail in the last second.
    let others = included.iter().filter(|plan| !class(plan));
    let mut others = others.map(|plan| plan.query(second, Some(last - 1), 1));
    included.iter().any(class)
        && !before_fails
        && !others.any(fails)
        && !excluded
            .iter()
            .any(|m| outcomes(m, last).iter().any(|outcome| outcome.is_err()))
}

/// Fails unless the evaluator gives the model's page, or the difference is in a
/// class. Returns the model's page to go on with.
fn check_page(
    plan: &dyn Overlapping,
    source: &Source,
    window: Bounds,
    after: Option<i64>,
    items: usize,
) -> (Compared, Found) {
    let got = plan.page(window, after, items);
    let want = source.query(window.model(), after, items);
    let set = matches!(source, Source::Set(_));
    // Without its error policies the set has this page.
    let definition = || source.filtered(window.model(), after, items);
    let label = matches!(got, Err(Fault::MissingTime | Fault::RepeatedTime));
    let class = if !set || !label_fault(&want) {
        None
    } else if only_the_last_second(source, window, after, items) {
        assert_eq!(answer(&got), definition(), "evaluator, then the page");
        Some(LAST_SECOND)
    } else {
        let window = window.model();
        let open = matches!(want, Answer::Open(_));
        let excluded = excluded_members(source, window, after, items);
        let included = included_members_fail(source, window, after, items);
        match (excluded, included) {
            // Settled, and also where the model answers `Open`.
            (Excluded::Fail, _) | (_, Some(true)) if open => {
                assert!(label, "a member fails: {got:?}");
                return (Compared::Equal, got);
            }
            (Excluded::Answer, Some(false)) if open => {
                assert_eq!(answer(&got), definition(), "evaluator, then the page");
                return (Compared::Equal, got);
            }
            // Any order gives a fault of a label or the page.
            (Excluded::Unspecified, Some(false)) => {
                assert!(label || answer(&got) == definition(), "{got:?}");
                Some(SET_MEMBER_ORDER)
            }
            (Excluded::Unspecified, None) => {
                assert!(label || answer(&got) == definition(), "{got:?}");
                Some(NOT_SETTLED)
            }
            (_, None) if open => {
                assert!(label || answer(&got) == definition(), "{got:?}");
                Some(NOT_SETTLED)
            }
            _ => None,
        }
    };
    if let Some(class) = class {
        return (Compared::Class(class), got);
    }
    match (&got, &want) {
        (Err(got), Answer::FailsWithOneOf(faults)) if faults.contains(got) => {}
        _ => assert_eq!(
            answer(&got),
            want,
            "evaluator, then model: {items} items of {window:?} after {after:?}"
        ),
    }
    (Compared::Equal, got)
}

/// Whether a set has a start. A set has no `end_of`, and its pages give the ends.
fn check_match(set: &RecurrenceSet, source: &Source, t: i64) -> (Compared, Result<bool, Fault>) {
    let got = set.matches(at(t), WORK).map_err(fault);
    let allowed = outcomes(source, t);
    match source.end_of(t) {
        Err(Answer::Open(_)) => {}
        // It is a start.
        Err(Answer::Fails(Fault::OutOfRange)) => assert_eq!(allowed, [Ok(true)].into()),
        Ok(end) => assert_eq!(allowed, [Ok(end.is_some())].into()),
        Err(other) => panic!("{other:?}"),
    }
    let time = shown(t);
    assert!(allowed.contains(&got), "{got:?}, not {allowed:?} at {time}");
    let answers = allowed.iter().any(|outcome| outcome.is_ok());
    let fails = allowed.iter().any(|outcome| outcome.is_err());
    match answers && fails {
        true => (Compared::Class(SET_MEMBER_ORDER), got),
        false => (Compared::Equal, got),
    }
}

fn answer(found: &Found) -> Answer {
    match found {
        Ok(page) => Answer::Page(page.clone()),
        Err(fault) => Answer::Fails(*fault),
    }
}

/// The first pages of a window, one page of all, and one after a cursor that need not
/// come from a page. Counts each query.
fn check_window(plan: &dyn Overlapping, source: &Source, shape: Shape, near: i64, tally: &Tally) {
    let all = source.occurrences((near + 6 * DAY).min(LAST + 1));
    let window = shape.window(near, &all);
    let count = |(compared, found): (Compared, Found)| {
        let more = found.as_ref().ok().and_then(|page| page.more);
        tally.add("page queries", 1);
        match (compared, found) {
            (Compared::Class(class), _) => tally.add(class, 1),
            (_, Ok(page)) if page.items.is_empty() => tally.add("empty pages that agree", 1),
            (_, Ok(_)) => tally.add("pages with items that agree", 1),
            (_, Err(Fault::OutOfRange)) => tally.add("ends out of range that agree", 1),
            (_, Err(Fault::Cursor)) => tally.add("refused cursors that agree", 1),
            (_, Err(Fault::MissingTime | Fault::RepeatedTime)) => {
                tally.add("rejected labels that agree", 1)
            }
            (_, Err(other)) => panic!("{other:?}"),
        }
        more
    };
    let mut after = None;
    for _ in 0..PAGES {
        after = count(check_page(plan, source, window, after, shape.items));
        if after.is_none() {
            break;
        }
    }
    count(check_page(plan, source, window, None, MANY));
    if let Some((offset, _)) = shape.after {
        let after = Some((near + offset).clamp(model::FIRST, LAST));
        count(check_page(plan, source, window, after, shape.items));
    }
}

/// Pages read of one window, and the size of a page that holds all.
const PAGES: usize = 6;
const MANY: usize = 65_536;

/// The rule of an event with an UNTIL in place of its COUNT, near the change. The
/// generator of the events has none.
fn with_until(g: &mut Generated, (offset, _): (i64, u32)) {
    let start = g.text.lines().next().unwrap();
    let until = shown((g.near + offset).clamp(model::FIRST, LAST));
    let until = if start.contains("VALUE=DATE") {
        &until[..8]
    } else if start.contains("TZID") || start.ends_with('Z') {
        &until[..]
    } else {
        &until[..15]
    };
    let line = |line: &str| match line.strip_prefix("RRULE:") {
        None => line.to_string(),
        Some(rule) => {
            let rule = rule.split(";COUNT=").next().unwrap();
            format!("RRULE:{rule};UNTIL={until}")
        }
    };
    g.text = g.text.lines().map(line).collect::<Vec<_>>().join("\n");
}

/// The model reads an UNTIL before the start, which docs/rfc5545.md refuses under
/// "The faults of a rule": `Invalid(UntilBeforeStart)`. The evaluator is right. When the
/// model refuses it, delete the constant with its uses and [`until_before_start`].
const EARLY_UNTIL: &str = "UNTIL before the start, not refused by the model";

/// "For a start in UTC, floating or a DATE, UNTIL and the start are compared as
/// written. For a start with a TZID, UNTIL is compared with the first instant that
/// the policy selects for the start [...] Where the policy selects none, there is no
/// comparison."
fn until_before_start(g: &Generated) -> bool {
    let Some((_, until)) = g.text.split_once(";UNTIL=") else {
        return false;
    };
    let until = until.lines().next().unwrap();
    let line = g.text.lines().next().unwrap();
    let (name, start) = line.rsplit_once(':').unwrap();
    if !name.contains("TZID") {
        return until < start;
    }
    let first = zone(g.zone).resolve(instant(start), g.policy);
    let first = first.ok().and_then(|instants| instants.into_iter().min());
    first.is_some_and(|first| instant(until) < first)
}

/// Both sides of an event, if it compiles. A length is attached where both take it.
fn both(g: &Generated, more: Option<(i64, i64)>, tally: &Tally) -> Option<(ModelPlan, Plan)> {
    let one = || {
        let ours = modelled(&g.text, g.zone, g.policy);
        let theirs = compile(&g.text, g.zone, g.policy);
        let early = Error::Invalid(Reason::UntilBeforeStart);
        if until_before_start(g) {
            // Otherwise a fault that comes before this one, which both report.
            let error = theirs
                .as_ref()
                .map(|_| ())
                .expect_err("an UNTIL before the start");
            if *error == early {
                tally.add(EARLY_UNTIL, 1);
                return None;
            }
        }
        let refused = (
            ours.as_ref().map(|_| ()).map_err(|f| *f),
            theirs.as_ref().map(|_| ()).map_err(|e| fault(e.clone())),
        );
        assert_eq!(refused.0, refused.1, "model, then evaluator");
        Some((ours.ok()?, theirs.ok()?))
    };
    let (ours, theirs) = one()?;
    let Some((days, seconds)) = more else {
        return Some((ours, theirs));
    };
    let longer = ours.attach(model::Length::new(days, seconds));
    let attached = theirs.lasting(length((days, seconds)));
    match (longer, attached) {
        (Ok(ours), Ok(theirs)) => Some((ours, theirs)),
        (Err(ours), Err(theirs)) => {
            assert_eq!(ours, fault(theirs), "attaching");
            one()
        }
        (ours, theirs) => panic!("attaching: {ours:?}, {:?}", theirs.map(|_| ())),
    }
}

fn strict_new_york(text: &str) -> (Source, Plan) {
    let text = format!("DTSTART;TZID=America/New_York:{text}");
    let ours = modelled(&text, NEW_YORK, MISSING).unwrap();
    (ours.into(), compile(&text, NEW_YORK, MISSING).unwrap())
}

/// The smallest case of [`EARLY_UNTIL`]: one second before the start. At the start it
/// is no fault.
#[test]
fn an_until_before_the_start() {
    let of = "DTSTART:20240310T070000Z\nRRULE:FREQ=DAILY;UNTIL=20240310T";
    let read = |until: &str| {
        let text = format!("{of}{until}Z");
        let ours = modelled(&text, "UTC", MISSING).map(|_| ());
        (ours, compile(&text, "UTC", MISSING).map(|_| ()))
    };
    let early = Error::Invalid(Reason::UntilBeforeStart);
    assert_eq!(read("065959"), (Ok(()), Err(early)));
    assert_eq!(read("070000"), (Ok(()), Ok(())));
}

/// The smallest case of [`LAST_SECOND`]. 01:15 EST is 06:15Z, and the missing 02:15
/// projects first to it.
#[test]
fn a_label_at_a_start_in_the_last_second() {
    let text = "20240310T011500\nRRULE:FREQ=HOURLY";
    let window = |to| Bounds {
        from: (instant("20240310T060000Z"), 0),
        to: (instant(to), 0),
    };
    let (alone, plan) = strict_new_york(text);
    let (member, theirs) = strict_new_york(text);
    let source = Source::Set(vec![(Side::Include, member)]);
    let set = RecurrenceSet::new().include(theirs);
    let start = instant("20240310T061500Z");
    let missing = Err(Fault::MissingTime);

    // The cutoff of the plan is the end of the window, after the label.
    let last = window("20240310T061501Z");
    let (compared, found) = check_page(&plan, &alone, last, None, 9);
    assert!(compared == Compared::Equal && found == missing);
    // The set finds the start, with that as the cutoff, and has nothing left to ask.
    let (compared, found) = check_page(&set, &source, last, None, 9);
    assert!(compared == Compared::Class(LAST_SECOND));
    let items = vec![(start, start)];
    assert_eq!(found, Ok(model::Page { items, more: None }));
    // With one second more it asks again from 06:15:01Z.
    let (compared, found) = check_page(&set, &source, window("20240310T061502Z"), None, 9);
    assert!(compared == Compared::Equal && found == missing);
}

/// The smallest cases of [`SET_MEMBER_ORDER`]. 07:00Z is inside the span of the
/// missing 02:30, and the other member has a start there. The evaluator's answers
/// depend on the order, and neither is pinned.
#[test]
fn members_that_fail_and_have_the_start() {
    let t = instant("20240310T070000Z");
    let window = Bounds {
        from: (t, 0),
        to: (t + 60, 0),
    };
    let fails = || strict_new_york("20240308T023000\nRRULE:FREQ=DAILY");
    let has = || {
        let text = "DTSTART:20240310T070000Z";
        let ours = modelled(text, "UTC", MISSING).unwrap();
        (Source::from(ours), compile(text, "UTC", MISSING).unwrap())
    };
    for swapped in [false, true] {
        let pair = || match swapped {
            false => [fails(), has()],
            true => [has(), fails()],
        };
        let [a, b] = pair();
        let (ours, theirs) = has();
        let of = Side::Exclude;
        let source = Source::Set(vec![(Side::Include, ours), (of, a.0), (of, b.0)]);
        let set = RecurrenceSet::new().include(theirs);
        let set = set.exclude(a.1).exclude(b.1);
        let (compared, _) = check_page(&set, &source, window, None, 9);
        assert!(compared == Compared::Class(SET_MEMBER_ORDER));

        let [a, b] = pair();
        let source = Source::Set(vec![(Side::Include, a.0), (Side::Include, b.0)]);
        let set = RecurrenceSet::new().include(a.1).include(b.1);
        let (compared, _) = check_match(&set, &source, t);
        assert!(compared == Compared::Class(SET_MEMBER_ORDER));
        assert_eq!(outcomes(&source, t), missing_or(true));
    }
}

fn missing_or(answer: bool) -> Outcomes {
    BTreeSet::from([Err(Fault::MissingTime), Ok(answer)])
}

/// Every sentence on `matches` for a set. F fails at 07:00Z, H has a start there and N
/// has none and does not fail.
#[test]
fn matches_on_a_set_with_a_member_that_fails() {
    let t = instant("20240310T070000Z");
    let member = |kind| match kind {
        'F' => strict_new_york("20240308T023000\nRRULE:FREQ=DAILY"),
        kind => {
            let text = match kind {
                'H' => "DTSTART:20240310T070000Z",
                _ => "DTSTART:20240310T080000Z",
            };
            let ours = modelled(text, "UTC", MISSING).unwrap();
            (Source::from(ours), compile(text, "UTC", MISSING).unwrap())
        }
    };
    let fails = || Outcomes::from([Err(Fault::MissingTime)]);
    let is = |answer| Outcomes::from([Ok(answer)]);
    for (included, excluded, want) in [
        // "It fails if an included member fails and no included member has a start".
        ("F", "", fails()),
        ("FN", "", fails()),
        ("NF", "H", fails()),
        // "It fails if an included member has a start at t, an excluded member fails
        // and no excluded member has a start at t."
        ("H", "F", fails()),
        ("H", "NF", fails()),
        ("FH", "F", fails()),
        // "An excluded member does not fail it when no included member has a start".
        ("N", "F", is(false)),
        ("N", "FH", is(false)),
        // Unspecified.
        ("FH", "", missing_or(true)),
        ("HNF", "N", missing_or(true)),
        ("H", "FH", missing_or(false)),
        ("H", "HF", missing_or(false)),
        // Nothing fails.
        ("HN", "N", is(true)),
        ("HN", "H", is(false)),
    ] {
        let mut set = RecurrenceSet::new();
        let mut members = Vec::new();
        for (kinds, side) in [(included, Side::Include), (excluded, Side::Exclude)] {
            for kind in kinds.chars() {
                let (ours, theirs) = member(kind);
                members.push((side, ours));
                set = match side {
                    Side::Include => set.include(theirs),
                    Side::Exclude => set.exclude(theirs),
                };
            }
        }
        let source = Source::Set(members);
        assert_eq!(outcomes(&source, t), want, "{included} less {excluded}");
        let (_, got) = check_match(&set, &source, t);
        assert!(want.contains(&got), "{included} less {excluded}");
    }
}

/// Pages of windows near the changes, for generated events with every kind of end.
#[test]
fn generated_pages_equal_the_model() {
    let tally = Tally::default();
    kit::on_every_core(
        kit::config(6_000, SEED),
        file!(),
        || {
            let until = prop::option::weighted(0.2, offsets());
            let shapes = prop::collection::vec(shape(), 8);
            (generated(), attached(), until, shapes)
        },
        |(mut g, more, until, shapes)| {
            if let Some(until) = until {
                with_until(&mut g, until);
            }
            let Some((ours, theirs)) = both(&g, more, &tally) else {
                return tally.add("events not compiled", 1);
            };
            let source = Source::from(ours);
            for shape in shapes {
                check_window(&theirs, &source, shape, g.near, &tally);
            }
            tally.add("events", 1);
        },
    );
    tally.check(&[
        (EARLY_UNTIL, 272),
        ("empty pages that agree", 14_847),
        ("ends out of range that agree", 2_571),
        ("events", 5_351),
        ("events not compiled", 649),
        ("page queries", 163_367),
        ("pages with items that agree", 138_543),
        ("refused cursors that agree", 5_342),
        ("rejected labels that agree", 2_064),
    ]);
}

/// Three neighbours in a set. The first is included, and each other one is included
/// or excluded, or the last two are a set of their own.
#[test]
fn generated_sets_equal_the_model() {
    let tally = Tally::default();
    kit::on_every_core(
        kit::config(2_000, SEED),
        file!(),
        || {
            let untils = prop::collection::vec(prop::option::weighted(0.1, offsets()), 3);
            let lengths = prop::collection::vec(attached(), 3);
            let shapes = prop::collection::vec(shape(), 3);
            let sides = (any::<[bool; 2]>(), prop::bool::weighted(0.2), any::<bool>());
            (neighbours(), untils, lengths, sides, shapes)
        },
        |(mut three, untils, lengths, (included, nested, first), shapes)| {
            for (g, until) in three.iter_mut().zip(untils) {
                if let Some(until) = until {
                    with_until(g, until);
                }
            }
            let [Some(p), Some(q), Some(r)] =
                [0, 1, 2].map(|i| both(&three[i], lengths[i], &tally))
            else {
                return tally.add("sets with a member not compiled", 1);
            };
            let side = |included| match included {
                true => Side::Include,
                false => Side::Exclude,
            };
            let put = |set: RecurrenceSet, plan: Plan, included| match included {
                true => set.include(plan),
                false => set.exclude(plan),
            };
            let (source, set) = if nested {
                let inner = put(RecurrenceSet::new().include(q.1), r.1, included[1]);
                let members = vec![(Side::Include, q.0.into()), (side(included[1]), r.0.into())];
                let members = vec![
                    (Side::Include, p.0.into()),
                    (side(included[0]), Source::Set(members)),
                ];
                let set = RecurrenceSet::new().include(p.1);
                let set = match included[0] {
                    true => set.include(inner),
                    false => set.exclude(inner),
                };
                (Source::Set(members), set)
            } else {
                // A set of one plan now and then.
                let mut set = RecurrenceSet::new().include(p.1);
                let mut members = vec![(Side::Include, Source::from(p.0))];
                let keep = if first && included == [true, true] {
                    0
                } else {
                    2
                };
                for ((ours, theirs), included) in [q, r].into_iter().zip(included).take(keep) {
                    set = put(set, theirs, included);
                    members.push((side(included), ours.into()));
                }
                (Source::Set(members), set)
            };
            let near = three[0].near;
            let g = &three[0];
            for shape in shapes {
                check_window(&set, &source, shape, near, &tally);
            }
            for t in probes(g, &source).into_iter().step_by(2) {
                tally.add("instants", 1);
                match check_match(&set, &source, t) {
                    (Compared::Class(_), _) => {
                        tally.add("instants, set member order, unspecified", 1)
                    }
                    (_, Err(_)) => tally.add("instants, rejected labels that agree", 1),
                    (_, Ok(true)) => tally.add("instants, starts that agree", 1),
                    (_, Ok(false)) => {}
                }
            }
            tally.add(if nested { "sets in a set" } else { "sets" }, 1);
        },
    );
    tally.check(&[
        (EARLY_UNTIL, 145),
        ("empty pages that agree", 1_282),
        ("ends out of range that agree", 312),
        ("instants", 21_092),
        ("instants, rejected labels that agree", 575),
        ("instants, set member order, unspecified", 89),
        ("instants, starts that agree", 5_833),
        ("page queries", 20_373),
        ("pages with items that agree", 17_630),
        ("refused cursors that agree", 540),
        ("rejected labels that agree", 605),
        (SET_MEMBER_ORDER, 4),
        ("sets", 1_234),
        ("sets in a set", 298),
        ("sets with a member not compiled", 468),
    ]);
}

/// The query of the other two formats: an interval, whose starts are arithmetic,
/// and a cron expression, which has the starts of a rule from long before.
#[test]
fn pages_of_other_formats_equal_the_model() {
    let tally = Tally::default();
    kit::on_every_core(
        kit::config(1_500, SEED),
        file!(),
        || {
            let zones = prop::sample::select(NEAR.to_vec());
            let step = prop::sample::select(vec![3_600i64, 5_400, 7_200, 86_400, 100_000]);
            let days = prop::sample::select(vec![0i64, 0, 1, 1, 2]);
            let seconds = prop::sample::select(vec![0i64, 1, 3_600, 5_400, 86_399, 108_000]);
            let given = (days, seconds);
            let cron = prop::option::of((prop::option::of(0..24i64), 0..60i64));
            let of = (super::gaps(), super::folds());
            let shapes = prop::collection::vec(shape(), 6);
            (zones, of, (step, 0..100_000i64), given, cron, shapes)
        },
        |((name, near), (gap, fold), (step, phase), (days, seconds), cron, shapes)| {
            let near = instant(near);
            let of = model::Policy { gap, fold };
            let from = near - 10 * DAY;
            let ours_and_theirs: (ModelPlan, Box<dyn Overlapping>, &'static str) = match cron {
                None => {
                    let starts = near - 10 * DAY..near + 6 * DAY;
                    if !INTERVALS.contains(&starts.start) || !INTERVALS.contains(&starts.end) {
                        return tally.add("starts outside 1970 to 2100", 1);
                    }
                    let phase = phase % step;
                    let starts = starts.filter(|t| t.rem_euclid(step) == phase);
                    let ours = ModelPlan::from_starts(starts, &zone(name), of);
                    let interval = Interval::new(step as u64, phase as u64).unwrap();
                    let spec = Spec::new().interval(interval).unwrap();
                    let plan = spec
                        .compile_in(engine_zone(name), Some(policy(of)))
                        .unwrap();
                    let plan = match (days, seconds) {
                        (0, 0) => plan,
                        given => plan.lasting(length(given)).unwrap(),
                    };
                    (ours, Box::new(plan), "intervals")
                }
                Some((hour, minute)) => {
                    if from < model::FIRST + 2 * DAY {
                        return tally.add("starts before year 1", 1);
                    }
                    let day = shown(from);
                    let (hours, start, freq) = match hour {
                        None => ("*".into(), 0, "HOURLY"),
                        Some(hour) => (hour.to_string(), hour, "DAILY"),
                    };
                    let text = format!(
                        "DTSTART:{}T{start:02}{minute:02}00\nRRULE:FREQ={freq}",
                        &day[..8]
                    );
                    let ours = match modelled(&text, name, of) {
                        Ok(ours) => ours,
                        Err(other) => panic!("{other:?}: {text}"),
                    };
                    let cron = format!("{minute} {hours} * * *");
                    let cron = Cron::parse(Dialect::Posix2017, &cron).unwrap();
                    let plan = cron
                        .compile_in(engine_zone(name), Some(policy(of)))
                        .unwrap();
                    let plan = match (days, seconds) {
                        (0, 0) => plan,
                        given => plan.lasting(length(given)).unwrap(),
                    };
                    (ours, Box::new(plan), "cron expressions")
                }
            };
            let (mut ours, theirs, kind) = ours_and_theirs;
            if (days, seconds) != (0, 0) {
                ours = ours.attach(model::Length::new(days, seconds)).unwrap();
            }
            let source = Source::from(ours);
            for shape in shapes {
                check_window(&*theirs, &source, shape, near, &tally);
            }
            tally.add(kind, 1);
        },
    );
    tally.check(&[
        ("cron expressions", 713),
        ("empty pages that agree", 258),
        ("ends out of range that agree", 213),
        ("intervals", 552),
        ("page queries", 41_508),
        ("pages with items that agree", 39_509),
        ("refused cursors that agree", 1_030),
        ("rejected labels that agree", 498),
        ("starts before year 1", 45),
        ("starts outside 1970 to 2100", 190),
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
