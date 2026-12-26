//! The evaluator of a series against the cases derived by hand in
//! `series_cases.rs`.
//!
//! No model has a part here. If a case and the evaluator differ, "Overrides" in
//! docs/rfc5545.md and "A series and its overrides" in docs/engine.md decide.
//! Report it, and change neither. See "Series" in docs/testing.md.
#[allow(dead_code)]
mod series_cases;

use occura::recurrence::{
    Error, Gap, IanaZone, Instant, Length, Limits, Next, Overlap, Page, Plan, Policy, Reason,
    RecurrenceSet, Schedule, Series, SeriesBuilder, Spans, Zone, PRE_TRANSITION,
};
use series_cases::{Ask, Case, Expect, Fault, Item, Overrides, Position, ALL, AMPLE};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ops::Range;

fn at(text: &str) -> Instant {
    text.parse().expect(text)
}
fn window(from: &str, to: &str) -> Range<Instant> {
    at(from)..at(to)
}
fn pair((start, key): Position) -> (Instant, Instant) {
    (at(start), at(key))
}

fn policy(of: series_cases::Policy) -> Policy {
    Policy {
        gap: match of.gap {
            series_cases::Gap::ShiftForward => Gap::ShiftForward,
            series_cases::Gap::ShiftBackward => Gap::ShiftBackward,
            series_cases::Gap::Transition => Gap::Transition,
            series_cases::Gap::Skip => Gap::Skip,
            series_cases::Gap::Error => Gap::Error,
        },
        overlap: match of.overlap {
            series_cases::Overlap::Earlier => Overlap::Earlier,
            series_cases::Overlap::Later => Overlap::Later,
            series_cases::Overlap::Both => Overlap::Both,
            series_cases::Overlap::Skip => Overlap::Skip,
            series_cases::Overlap::Error => Overlap::Error,
        },
        ..PRE_TRANSITION
    }
}

/// The zone of a case, or none for `UTC`.
fn zone(name: &str) -> Option<Zone> {
    thread_local!(static LOADED: RefCell<BTreeMap<String, Zone>> = RefCell::default());
    let load = || IanaZone::load(name).unwrap().as_zone();
    LOADED.with_borrow_mut(|loaded| {
        (name != "UTC").then(|| loaded.entry(name.into()).or_insert_with(load).clone())
    })
}

/// The texts of the overrides, the generated ones as `Overrides::Generated` says.
fn texts(overrides: Overrides) -> Vec<String> {
    match overrides {
        Overrides::Listed(texts) => texts.iter().map(|text| text.to_string()).collect(),
        Overrides::Generated {
            count,
            first,
            step,
            rest,
            last,
        } => (0..count)
            .map(|i| {
                if i + 1 == count && !last.is_empty() {
                    return last.to_string();
                }
                let key = at(first).unix_seconds() + i as i64 * step;
                format!("RECURRENCE-ID:{}\n{rest}", Instant::from_unix(key).unwrap())
            })
            .collect(),
    }
}

fn master(of: series_cases::Master, series: &series_cases::Series) -> Result<Plan, Error> {
    let schedule = Schedule::parse(of.text)?;
    let plan = match schedule.compile() {
        // Zoned, floating and DATE.
        Err(Error::MissingZone) => {
            let zone = zone(series.zone).ok_or(Error::MissingZone)?;
            schedule.compile_in(zone, policy(series.policy))?
        }
        utc => utc?,
    };
    match of.attached {
        Some((days, seconds)) => plan.lasting(Length::nominal(days as u64, seconds as u64)),
        None => Ok(plan),
    }
}

fn build(of: &series_cases::Series) -> Result<Series, Error> {
    let builder = match of.master {
        Some(master_of) => {
            let builder = Series::builder(master(master_of, of)?);
            if master_of.cancelled {
                builder.cancelled()
            } else {
                builder
            }
        }
        None => Series::without_master(zone(of.zone), policy(of.policy)),
    };
    let add = |builder: SeriesBuilder, text: &String| builder.with_override(text);
    texts(of.overrides).iter().fold(builder, add).build()
}

/// Whether an error is the fault of a case, as far as a case names it.
fn is(fault: Fault, error: &Error) -> bool {
    match fault {
        Fault::Invalid => matches!(error, Error::Invalid(_)),
        Fault::Cursor => *error == Error::Invalid(Reason::Cursor),
        Fault::RangeOrPageSize => *error == Error::Invalid(Reason::RangeOrPageSize),
        Fault::InvalidParameter => *error == Error::Invalid(Reason::Parameter),
        Fault::UnsupportedProperty => *error == Error::Unsupported(Reason::Property),
        Fault::UnsupportedParameter => *error == Error::Unsupported(Reason::Parameter),
        Fault::MixedTimeBases => *error == Error::Unsupported(Reason::MixedTimeBases),
        Fault::ExpectedUtc => *error == Error::Unsupported(Reason::ExpectedUtc),
        Fault::MissingZone => *error == Error::MissingZone,
        Fault::Unsynchronized => *error == Error::Unsynchronized,
        Fault::InputLimit => *error == Error::InputLimit,
        Fault::MissingTime => *error == Error::MissingTime,
        Fault::RepeatedTime => *error == Error::RepeatedTime,
        Fault::OutOfRange => *error == Error::OutOfRange,
        Fault::BudgetExceeded => *error == Error::BudgetExceeded,
    }
}

/// An answer in the form of the expectations.
#[derive(Debug, PartialEq)]
enum Answer {
    Built,
    Page(Vec<(Instant, Instant, Instant)>, Option<(Instant, Instant)>),
    Starts(Vec<Instant>, Option<Instant>),
    Next(Next),
    Is(bool),
    Keys(Vec<Instant>),
}

fn spans(page: Spans) -> Answer {
    let items = page.items().iter().map(|o| (o.key(), o.start(), o.end()));
    Answer::Page(items.collect(), page.more())
}
fn starts(page: Page) -> Answer {
    Answer::Starts(page.items, page.more)
}

fn ask(series: &Series, question: &Ask, work: usize) -> Result<Answer, Error> {
    let limits = |items| Limits { items, work };
    Ok(match *question {
        Ask::Build => Answer::Built,
        Ask::Items => {
            let all = window("00010101T000000Z", "99991231T235959Z");
            spans(series.overlapping(all, limits(65_536))?)
        }
        Ask::Overlap(from, to, items, None) => {
            spans(series.overlapping(window(from, to), limits(items))?)
        }
        Ask::Overlap(from, to, items, Some(last)) => {
            spans(series.resume_overlapping(window(from, to), pair(last), limits(items))?)
        }
        Ask::Starts(from, to, items, None) => {
            starts(series.between(window(from, to), limits(items))?)
        }
        Ask::Starts(from, to, items, Some(last)) => {
            starts(series.resume(window(from, to), at(last), limits(items))?)
        }
        Ask::Next(after) => Answer::Next(series.next(at(after), work)?),
        Ask::Matches(t) => Answer::Is(series.matches(at(t), work)?),
        Ask::Unmatched => Answer::Keys(series.unmatched(work)?),
        Ask::InSet {
            included,
            others,
            from,
            to,
            page,
            cursor,
        } => {
            let mut set = RecurrenceSet::new();
            set = if included {
                set.include(series.clone())
            } else {
                set.exclude(series.clone())
            };
            for member in others {
                let plan = Schedule::parse(member.text)?.compile()?;
                set = if member.included {
                    set.include(plan)
                } else {
                    set.exclude(plan)
                };
            }
            let window = window(from, to);
            spans(match cursor {
                None => set.overlapping(window, limits(page))?,
                Some(last) => set.resume_overlapping(window, pair(last), limits(page))?,
            })
        }
        Ask::Within(work, question) => ask(series, question, work)?,
    })
}

fn items(of: &[Item]) -> Vec<(Instant, Instant, Instant)> {
    let read = |&(key, start, end): &Item| (at(key), at(start), at(end));
    of.iter().map(read).collect()
}
fn instants(of: &[&str]) -> Vec<Instant> {
    of.iter().map(|text| at(text)).collect()
}

/// The difference between the evaluator and a case, if there is one.
fn difference(case: &Case) -> Option<String> {
    let series = match (build(&case.series), case.expect) {
        (Err(error), Expect::BuildFails(fault)) if is(fault, &error) => return None,
        (Err(error), _) => return Some(format!("building fails with {error:?}")),
        (Ok(_), Expect::BuildFails(_)) => return Some("the series is built".into()),
        (Ok(series), _) => series,
    };
    let answer = ask(&series, &case.ask, AMPLE);
    let expected = match case.expect {
        Expect::Fails(fault) => match &answer {
            Err(error) if is(fault, error) => return None,
            _ => return Some(format!("{answer:?}")),
        },
        Expect::Are(all) => Answer::Page(items(all), None),
        Expect::Page(all, more) => Answer::Page(items(all), more.map(pair)),
        Expect::StartsAre(all, more) => Answer::Starts(instants(all), more.map(at)),
        Expect::Found(t) => Answer::Next(Next::At(at(t))),
        Expect::Exhausted => Answer::Next(Next::Exhausted),
        Expect::KnownEmpty => Answer::Next(Next::KnownEmpty),
        Expect::Is(is) => Answer::Is(is),
        Expect::Keys(all) => Answer::Keys(instants(all)),
        Expect::BuildFails(_) => unreachable!(),
    };
    (answer.as_ref() != Ok(&expected)).then(|| format!("{answer:?}"))
}

fn cases() -> impl Iterator<Item = &'static Case> {
    ALL.iter().flat_map(|part| part.iter())
}

/// The cases that wait for step 2 of #241: the profile, the cases and the model have the new
/// answer, and the evaluator still refuses the series with the fault given here. The list is
/// strict: a case in it that agrees fails the test, and so does one that differs and is not
/// in it. Step 2 removes it.
const WAITS_FOR_STEP_2_OF_241: &[(&str, Fault)] = &[
    ("end-at-the-key", Fault::Invalid),
    ("date-end-at-the-key", Fault::Invalid),
    ("date-of-zero-days", Fault::Invalid),
    ("duration-of-zero", Fault::Invalid),
    ("duration-with-a-t-at-its-end", Fault::Invalid),
    ("utc-start-zoned-end", Fault::MixedTimeBases),
    ("zoned-start-utc-end", Fault::MixedTimeBases),
    ("range-with-a-utc-end", Fault::MixedTimeBases),
    ("range-without-a-length", Fault::Invalid),
    ("start-in-another-zone", Fault::MixedTimeBases),
    ("end-in-another-zone", Fault::MixedTimeBases),
    ("no-master-utc-and-zoned-dates", Fault::MixedTimeBases),
    ("sequence-twice-with-one-value", Fault::Invalid),
    ("sequence-with-two-values-alone", Fault::Invalid),
    ("empty-dtstamp-alone", Fault::ExpectedUtc),
    (
        "empty-dtstamp-after-a-sequence-that-decides",
        Fault::ExpectedUtc,
    ),
    ("status-twice-with-one-value", Fault::Invalid),
    ("rule-that-ends-before-the-start", Fault::Invalid),
];

#[test]
fn the_evaluator_agrees_with_every_case() {
    let mut different = vec![];
    let mut run = 0;
    let mut waits = 0;
    for case in cases() {
        run += 1;
        let name = case.name;
        let entry = WAITS_FOR_STEP_2_OF_241.iter().find(|entry| entry.0 == name);
        if let Some(&(_, old)) = entry {
            let refused = build(&case.series).map(|_| ());
            let agrees = difference(case).is_none();
            assert!(!agrees, "{name} no longer waits for step 2 of #241");
            assert!(
                refused.is_err_and(|error| is(old, &error)),
                "{name}: {old:?}"
            );
            waits += 1;
            continue;
        }
        if let Some(got) = difference(case) {
            different.push(format!("{}: {got}, not {:?}", case.name, case.expect));
        }
    }
    assert!(different.is_empty(), "{}", different.join("\n"));
    assert_eq!((run, waits), (363, WAITS_FOR_STEP_2_OF_241.len()));
}
