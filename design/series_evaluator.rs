//! The evaluator of a series against the cases derived by hand in
//! `series_cases.rs`.
//!
//! No model has a part here. If a case and the evaluator differ, "Overrides" in
//! docs/rfc5545.md and "A series and its overrides" in docs/engine.md decide.
//! Report it, and change neither. See "Series" in docs/testing.md.
//!
//! The evaluator does not have RANGE=THISANDFUTURE yet. [`WAITING`] names the
//! cases that need it.
#[allow(dead_code)]
mod series_cases;

use occura::recurrence::{
    Error, Gap, IanaZone, Instant, Length, Limits, Next, Overlap, Page, Plan, Policy, Reason,
    RecurrenceSet, Schedule, Series, SeriesBuilder, Spans, Zone, PRE_TRANSITION,
};
use series_cases::{Ask, Case, Expect, Fault, Item, Overrides, Position, ALL, AMPLE};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

/// The cases with a range, for the package that adds them (O5 of
/// design/calendar.md).
const WAITING: [&str; 106] = [
    "no-master-range",
    "single-makes-a-range-obsolete",
    "range-makes-a-single-obsolete",
    "cancelled-range",
    "single-in-a-cancelled-range",
    "earlier-instance-moved-into-a-cancelled-range",
    "cancelled-range-until-the-next",
    "cancelled-range-between-two-instances",
    "cancelled-inside-a-range",
    "shifts-later-instances",
    "single-inside-a-range",
    "single-without-dates-inside-a-range",
    "earlier-key-moved-behind-a-range",
    "march-25-hours",
    "march-into-the-change",
    "november-into-the-change",
    "november-back-over-the-change",
    "berlin-march",
    "berlin-october",
    "lord-howe-half-hour",
    "floating-november",
    "utc-seconds",
    "date-days",
    "date-key-on-a-merged-day",
    "date-shift-onto-a-missing-midnight",
    "date-shift-under-backward",
    "date-shift-from-a-midnight-the-policy-skips",
    "date-shift-of-both-passes",
    "no-shift-keeps-both-passes",
    "range-from-the-second-pass",
    "both-passes-shifted-to-one-start",
    "starts-out-of-the-order-of-keys",
    "shifted-into-a-gap",
    "shifted-into-a-gap-error",
    "shifted-into-a-gap-skip",
    "shifted-into-a-gap-backward",
    "shifted-into-a-gap-transition",
    "shifted-into-an-overlap",
    "shifted-into-an-overlap-later",
    "shifted-into-an-overlap-both",
    "shifted-into-an-overlap-skip",
    "shifted-into-an-overlap-error",
    "key-in-a-gap",
    "new-start-in-a-gap",
    "past-the-last-year",
    "next-past-the-last-year",
    "shifted-label-after-year-9999",
    "range-nominal-over-exact",
    "range-exact-over-nominal",
    "range-without-an-end",
    "range-with-a-length-only",
    "second-range-replaces-the-first",
    "later-key-not-later-revision",
    "second-range-without-dates",
    "rdate-and-exdate-in-a-range",
    "exdate-at-a-shifted-start",
    "exdate-on-the-key-of-a-range",
    "range-between-two-instances",
    "utc-range-shifts-in-the-zone",
    "all-in-a-cancelled-range",
    "page-out-of-the-order-of-keys",
    "resumed-out-of-the-order-of-keys",
    "long-range-in-progress",
    "range-a-year-away",
    "range-a-year-away-original-time",
    "between-two-range-keys",
    "nominal-day-of-a-range-found-through-v",
    "shifted-start-found-through-w-before",
    "shifted-start-found-through-w-after",
    "every-range-is-examined",
    "work-for-each-range",
    "cancelled-master-costs-nothing",
    "work-of-the-master-and-a-range",
    "missing-label-under-a-range",
    "later-window-under-a-range",
    "later-window-with-count",
    "page-before-the-missing-label",
    "master-ends-at-the-first-range",
    "range-ends-at-the-next-range",
    "cursor-just-behind-the-missing-label",
    "cursor-just-before-it",
    "next-is-an-override-before-the-missing-label",
    "next-is-an-override-under-skip",
    "matches-an-override-before-the-missing-label",
    "set-stops-before-the-missing-label",
    "lookahead-behind-the-missing-label",
    "next-behind-the-missing-label",
    "matches-away-from-the-missing-label",
    "matches-at-the-missing-label",
    "range-next-at-the-first-projection",
    "range-next-after-the-first-projection",
    "range-lookahead-at-the-first-projection",
    "range-window-ends-at-the-first-projection",
    "range-window-ends-after-the-first-projection",
    "range-matches-at-the-first-projection",
    "range-matches-before-the-first-projection",
    "range-matches-after-the-first-projection",
    "range-matches-one-second-after-the-first-projection",
    "range-matches-at-the-last-projection",
    "range-next-from-the-last-projection",
    "cancelled-range-at-the-first-projection",
    "range-count-at-the-first-projection",
    "range-count-reaches-the-label",
    "range-count-ends-before-the-label",
    "unmatched-each-once",
    "unmatched-ignores-a-range",
];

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

fn has_a_range(case: &Case) -> bool {
    let range = |text: &String| text.contains("RANGE=THISANDFUTURE");
    match case.series.overrides {
        Overrides::Generated { rest, last, .. } => {
            assert!(!format!("{rest}{last}").contains("RANGE"));
            false
        }
        overrides => texts(overrides).iter().any(range),
    }
}
fn cases() -> impl Iterator<Item = &'static Case> {
    ALL.iter().flat_map(|part| part.iter())
}

#[test]
fn the_evaluator_agrees_with_every_case_without_a_range() {
    let mut different = vec![];
    let mut run = 0;
    for case in cases().filter(|case| !WAITING.contains(&case.name)) {
        run += 1;
        if let Some(got) = difference(case) {
            different.push(format!("{}: {got}, not {:?}", case.name, case.expect));
        }
    }
    assert!(different.is_empty(), "{}", different.join("\n"));
    assert_eq!((run, run + WAITING.len()), (236, 342));
}

/// The list is exactly the cases with a range that the evaluator cannot run. One
/// that it can is a case whose own fault comes first.
#[test]
fn the_waiting_cases_are_those_that_need_a_range() {
    let mut need = BTreeSet::new();
    for case in cases().filter(|case| has_a_range(case)) {
        if difference(case).is_some() {
            need.insert(case.name);
            // It says so, and gives no answer as if the range were a single one.
            let refused = Error::Unsupported(Reason::Parameter);
            assert_eq!(
                build(&case.series).map(|_| ()),
                Err(refused),
                "{}",
                case.name
            );
        }
    }
    let waiting: BTreeSet<_> = WAITING.iter().copied().collect();
    assert_eq!(waiting.len(), WAITING.len());
    assert_eq!(waiting, need);
}
